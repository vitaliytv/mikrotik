mod routeros;

#[tauri::command]
fn is_dev_build() -> bool {
    cfg!(debug_assertions)
}

use routeros::{connect_and_login, load_config, read_traffic, ApiRos};
use regex::Regex;
use serde::Serialize;
use std::sync::LazyLock;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

const MONITOR_INTERVAL: Duration = Duration::from_secs(15);
const WAN_SPEED_TEST_URL: &str = "https://speed.cloudflare.com/__down?bytes=50000000";
/// Єдиний WAN-інтерфейс (LMT, DHCP-клієнт).
const WAN_INTERFACE: &str = "ether3";

#[derive(Serialize, Clone)]
struct WanSample {
    ts: String,
    rx_bps: Option<i64>,
    tx_bps: Option<i64>,
}

fn now_iso() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

fn traffic_sample(api: &mut ApiRos, ts: String) -> WanSample {
    let (rx_bps, tx_bps) = read_traffic(api);
    WanSample { ts, rx_bps, tx_bps }
}

fn traffic_sample_reuse(api_slot: &mut Option<ApiRos>) -> Option<WanSample> {
    let ts = now_iso();
    let alive = api_slot
        .as_mut()
        .map(|api| api.talk(&["/system/identity/print"]).is_ok())
        .unwrap_or(false);
    if !alive {
        *api_slot = connect_and_login(Duration::from_secs(8)).ok();
    }
    api_slot.as_mut().map(|api| traffic_sample(api, ts))
}

fn start_monitor_thread(app: AppHandle) {
    std::thread::spawn(move || {
        let mut api: Option<ApiRos> = None;
        loop {
            let start = std::time::Instant::now();
            if let Some(sample) = traffic_sample_reuse(&mut api) {
                let _ = app.emit("wan-sample", &sample);
            }
            let elapsed = start.elapsed();
            if elapsed < MONITOR_INTERVAL {
                std::thread::sleep(MONITOR_INTERVAL - elapsed);
            }
        }
    });
}

// `#[tauri::command]` doesn't tolerate a `pub fn` (duplicate macro-namespace
// item errors), so each command is a thin private wrapper around a plain
// `pub fn ..._impl` that src/bin/wan_cli.rs (the headless CLI/MCP entrypoint)
// calls directly via the `wan_monitor_app_lib` rlib.

pub fn read_wan_speed_impl() -> Result<String, String> {
    let mut api = connect_and_login(Duration::from_secs(10))?;
    let (rx, tx) = read_traffic(&mut api);
    let mut obj = serde_json::json!({ "ts": now_iso() });
    if let (Some(rx), Some(tx)) = (rx, tx) {
        obj["lmt"] = serde_json::json!({ "rx_bps": rx, "tx_bps": tx });
    }
    Ok(obj.to_string())
}


#[tauri::command]
fn read_wan_speed() -> Result<String, String> {
    read_wan_speed_impl()
}

#[derive(Serialize)]
struct WanSpeedMeasurement {
    channel: String,
    interface: String,
    megabits_per_second: f64,
    downloaded_bytes: u64,
    duration_ms: u128,
}

#[derive(Serialize)]
struct WanSpeedTestResult {
    tested_at: String,
    measurements: Vec<WanSpeedMeasurement>,
}

fn routeros_value<'a>(
    rows: &'a [(String, std::collections::HashMap<String, String>)],
    key: &str,
) -> Option<&'a str> {
    rows.iter()
        .rev()
        .find_map(|(_, attrs)| attrs.get(key).map(String::as_str))
}

fn wan_interface_address(api: &mut ApiRos, interface: &str) -> Result<String, String> {
    let rows = api
        .talk(&[
            "/ip/address/print",
            "=detail=",
            &format!("?interface={interface}"),
        ])
        .map_err(|error| error.to_string())?;
    rows.into_iter()
        .find_map(|(reply, attrs)| {
            (reply == "!re")
                .then(|| attrs.get("=address"))
                .flatten()
                .and_then(|address| {
                    address
                        .split_once('/')
                        .map(|(address, _)| address.to_string())
                })
        })
        .ok_or_else(|| format!("RouterOS не має IPv4-адреси на {interface}"))
}

fn remove_router_file(api: &mut ApiRos, file_name: &str) {
    let Ok(rows) = api.talk(&["/file/print", "=detail="]) else {
        return;
    };
    for (reply, attrs) in rows {
        if reply == "!re" && attrs.get("=name").map(String::as_str) == Some(file_name) {
            if let Some(id) = attrs.get("=.id") {
                let _ = api.talk(&["/file/remove", &format!("=numbers={id}")]);
            }
        }
    }
}

fn run_wan_speed_measurement(
    api: &mut ApiRos,
    channel: &str,
    interface: &str,
) -> Result<WanSpeedMeasurement, String> {
    let source_address = wan_interface_address(api, interface)?;
    let file_name = format!(
        "mymikrotik-speed-{channel}-{}.tmp",
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
    );
    let started = std::time::Instant::now();
    let result = api.talk(&[
        "/tool/fetch",
        &format!("=url={WAN_SPEED_TEST_URL}"),
        &format!("=src-address={source_address}"),
        "=output=file",
        &format!("=dst-path={file_name}"),
    ]);
    let duration = started.elapsed();
    let result = result.map_err(|error| error.to_string());
    remove_router_file(api, &file_name);
    let rows = result?;
    if let Some(message) = routeros_value(&rows, "=message") {
        return Err(format!("{channel}: {message}"));
    }
    let downloaded_kib = routeros_value(&rows, "=downloaded")
        .ok_or_else(|| format!("{channel}: RouterOS не повернув обсяг завантаження"))?
        .parse::<u64>()
        .map_err(|error| format!("{channel}: некоректний лічильник завантаження: {error}"))?;
    let downloaded_bytes = downloaded_kib * 1024;
    if downloaded_bytes == 0 || duration.is_zero() {
        return Err(format!("{channel}: тест не передав дані"));
    }
    Ok(WanSpeedMeasurement {
        channel: channel.to_string(),
        interface: interface.to_string(),
        megabits_per_second: downloaded_bytes as f64 * 8.0 / duration.as_secs_f64() / 1_000_000.0,
        downloaded_bytes,
        duration_ms: duration.as_millis(),
    })
}

pub fn run_wan_speed_test_impl() -> Result<String, String> {
    let mut api = connect_and_login(Duration::from_secs(120))?;
    let device_mode = api
        .talk(&["/system/device-mode/print"])
        .map_err(|error| error.to_string())?;
    if routeros_value(&device_mode, "=fetch") != Some("true") {
        return Err("RouterOS Device Mode вимикає fetch; увімкніть fetch перед тестом".to_string());
    }
    let measurements = vec![run_wan_speed_measurement(&mut api, "LMT", WAN_INTERFACE)?];
    serde_json::to_string(&WanSpeedTestResult {
        tested_at: now_iso(),
        measurements,
    })
    .map_err(|error| error.to_string())
}

#[tauri::command]
fn run_wan_speed_test() -> Result<String, String> {
    run_wan_speed_test_impl()
}

// ---------- швидка діагностика доступності RouterOS ----------

#[derive(Serialize)]
struct DiagnosticSnapshot {
    checked_at: String,
    endpoint: String,
    api_reachable: bool,
    latency_ms: Option<u128>,
    error: String,
    identity: String,
    /// Статус DHCP-клієнта на WAN-інтерфейсі (`bound`, `searching`, ...) або `unknown`.
    wan_status: String,
    wan_address: String,
}

impl DiagnosticSnapshot {
    fn unreachable(checked_at: String, endpoint: String, latency_ms: Option<u128>, error: String) -> Self {
        Self {
            checked_at,
            endpoint,
            api_reachable: false,
            latency_ms,
            error,
            identity: String::new(),
            wan_status: "unknown".to_string(),
            wan_address: String::new(),
        }
    }
}

pub fn read_router_diagnostic_impl() -> Result<String, String> {
    let checked_at = now_iso();
    let config = match load_config() {
        Ok(config) => config,
        Err(error) => {
            return serde_json::to_string(&DiagnosticSnapshot::unreachable(
                checked_at,
                "192.168.88.1:8728".to_string(),
                None,
                error,
            ))
            .map_err(|e| e.to_string());
        }
    };
    let endpoint = format!("{}:8728", config.host);
    let started = std::time::Instant::now();
    let mut api = match connect_and_login(Duration::from_secs(3)) {
        Ok(api) => api,
        Err(error) => {
            return serde_json::to_string(&DiagnosticSnapshot::unreachable(
                checked_at,
                endpoint,
                Some(started.elapsed().as_millis()),
                error,
            ))
            .map_err(|e| e.to_string());
        }
    };

    let identity = api
        .talk(&["/system/identity/print"])
        .ok()
        .into_iter()
        .flatten()
        .find_map(|(reply, attrs)| (reply == "!re").then(|| attrs.get("=name").cloned()).flatten())
        .unwrap_or_default();
    let dhcp = wan_dhcp_info(&mut api);
    let snapshot = DiagnosticSnapshot {
        checked_at,
        endpoint,
        api_reachable: true,
        latency_ms: Some(started.elapsed().as_millis()),
        error: String::new(),
        identity,
        wan_status: dhcp.as_ref().map(|d| d.status.clone()).filter(|s| !s.is_empty()).unwrap_or_else(|| "unknown".to_string()),
        wan_address: dhcp.map(|d| d.address).unwrap_or_default(),
    };
    serde_json::to_string(&snapshot).map_err(|e| e.to_string())
}

#[tauri::command]
fn read_router_diagnostic() -> Result<String, String> {
    read_router_diagnostic_impl()
}

// ---------- стан WAN (DHCP, маршрут) і журнал RouterOS ----------

#[derive(Serialize)]
struct RouteInfo {
    table: String,
    distance: String,
    active: String,
    gateway: String,
}

#[derive(Serialize)]
struct DhcpInfo {
    status: String,
    address: String,
    gateway: String,
}

#[derive(Serialize)]
struct RawLogLine {
    time: String,
    topics: String,
    message: String,
}

#[derive(Serialize)]
struct RouterLogResult {
    dhcp: Option<DhcpInfo>,
    routes: Vec<RouteInfo>,
    raw_log: Vec<RawLogLine>,
    log_total_lines: usize,
}

#[derive(Debug, Serialize, PartialEq)]
struct WanQualitySample {
    time: String,
    kind: String,
    target: String,
    status: Option<String>,
    sent: Option<u32>,
    received: Option<u32>,
    loss_percent: Option<f64>,
    min_rtt_ms: Option<f64>,
    avg_rtt_ms: Option<f64>,
    max_rtt_ms: Option<f64>,
    jitter_ms: Option<f64>,
    stdev_rtt_ms: Option<f64>,
    tcp_connect_ms: Option<f64>,
    dns_server: Option<String>,
    dns_answer: Option<String>,
    interface: Option<String>,
    running: Option<bool>,
    tx_queue_drop: Option<u64>,
    link_downs: Option<u64>,
    rx_fcs_error: Option<u64>,
    rx_align_error: Option<u64>,
    tx_collision: Option<u64>,
}

#[derive(Serialize)]
struct WanQualityResult {
    samples: Vec<WanQualitySample>,
    history_file_count: usize,
}

/// DHCP-клієнт на WAN-інтерфейсі (LMT).
fn wan_dhcp_info(api: &mut ApiRos) -> Option<DhcpInfo> {
    let rows = api.talk(&["/ip/dhcp-client/print"]).ok()?;
    rows.into_iter().find_map(|(reply, attrs)| {
        (reply == "!re" && attrs.get("=interface").map(String::as_str) == Some(WAN_INTERFACE)).then(|| DhcpInfo {
            status: attrs.get("=status").cloned().unwrap_or_default(),
            address: attrs.get("=address").cloned().unwrap_or_default(),
            gateway: attrs.get("=gateway").cloned().unwrap_or_default(),
        })
    })
}

fn disk_log_time(time: &str) -> Option<String> {
    chrono::NaiveDateTime::parse_from_str(time, "%b/%d/%Y %H:%M:%S")
        .ok()
        .map(|parsed| parsed.format("%Y-%m-%d %H:%M:%S").to_string())
}

fn router_file_contents(api: &mut ApiRos, name: &str, size: usize) -> Result<String, String> {
    let mut contents = String::with_capacity(size);
    let mut offset = 0;
    while offset < size {
        let chunk_size = (size - offset).min(32_768);
        let rows = api
            .talk(&[
                "/file/read",
                &format!("=file={name}"),
                &format!("=offset={offset}"),
                &format!("=chunk-size={chunk_size}"),
            ])
            .map_err(|error| error.to_string())?;
        let chunk = rows
            .iter()
            .find(|(reply, _)| reply == "!re")
            .and_then(|(_, attrs)| attrs.get("=data"))
            .cloned()
            .unwrap_or_default();
        if chunk.is_empty() {
            return Err(format!("RouterOS returned an empty chunk for {name} at offset {offset}"));
        }
        offset += chunk.len();
        contents.push_str(&chunk);
    }
    Ok(contents)
}

fn routeros_duration_ms(value: &str) -> Option<f64> {
    static CLOCK_DURATION: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(\d+):(\d+):(\d+(?:\.\d+)?)$").expect("valid RouterOS clock duration regex")
    });
    static DURATION: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(\d+(?:\.\d+)?)(ms|us|ns|h|m|s)").expect("valid RouterOS duration regex")
    });
    if value == "4294967295" {
        return None;
    }
    if value.bytes().all(|byte| byte.is_ascii_digit()) {
        let microseconds: f64 = value.parse().ok()?;
        return Some(microseconds / 1_000.0);
    }
    if let Some(captures) = CLOCK_DURATION.captures(value) {
        let hours: f64 = captures.get(1)?.as_str().parse().ok()?;
        let minutes: f64 = captures.get(2)?.as_str().parse().ok()?;
        let seconds: f64 = captures.get(3)?.as_str().parse().ok()?;
        return Some((hours * 3_600.0 + minutes * 60.0 + seconds) * 1_000.0);
    }
    let mut total = 0.0;
    let mut matched_bytes = 0;
    for captures in DURATION.captures_iter(value) {
        let whole = captures.get(0)?;
        let amount: f64 = captures.get(1)?.as_str().parse().ok()?;
        let multiplier = match captures.get(2)?.as_str() {
            "h" => 3_600_000.0,
            "m" => 60_000.0,
            "s" => 1_000.0,
            "ms" => 1.0,
            "us" => 0.001,
            "ns" => 0.000_001,
            _ => return None,
        };
        total += amount * multiplier;
        matched_bytes += whole.as_str().len();
    }
    (matched_bytes == value.len() && matched_bytes > 0).then_some(total)
}

fn wan_quality_sample(time: String, message: &str) -> Option<WanQualitySample> {
    let fields: std::collections::HashMap<&str, &str> = message
        .strip_prefix("WANQUALITY ")?
        .split_whitespace()
        .filter_map(|field| field.split_once('='))
        .collect();
    // Стара історія на диску може містити рядки інших каналів (wan=bite) та
    // `type=decision` без `wan=` — вони мовчки ігноруються.
    if !fields.get("wan")?.eq_ignore_ascii_case("lmt") {
        return None;
    }
    let kind = fields.get("type").copied().unwrap_or("icmp").to_lowercase();
    let mut sample = WanQualitySample {
        time,
        kind: kind.clone(),
        target: fields
            .get("target")
            .or_else(|| fields.get("interface"))
            .copied()
            .unwrap_or_default()
            .to_string(),
        status: fields.get("status").map(|value| value.to_lowercase()),
        sent: None,
        received: None,
        loss_percent: None,
        min_rtt_ms: None,
        avg_rtt_ms: None,
        max_rtt_ms: None,
        jitter_ms: None,
        stdev_rtt_ms: None,
        tcp_connect_ms: None,
        dns_server: fields.get("server").map(|value| value.to_string()),
        dns_answer: fields.get("answer").map(|value| value.to_string()),
        interface: fields.get("interface").map(|value| value.to_string()),
        running: fields.get("running").and_then(|value| value.parse().ok()),
        tx_queue_drop: fields.get("tx_queue_drop").and_then(|value| value.parse().ok()),
        link_downs: fields.get("link_downs").and_then(|value| value.parse().ok()),
        rx_fcs_error: fields.get("rx_fcs_error").and_then(|value| value.parse().ok()),
        rx_align_error: fields.get("rx_align_error").and_then(|value| value.parse().ok()),
        tx_collision: fields.get("tx_collision").and_then(|value| value.parse().ok()),
    };

    match kind.as_str() {
        "icmp" => {
            let sent = fields.get("sent")?.parse::<u32>().ok()?;
            let received = fields.get("received")?.parse::<u32>().ok()?;
            sample.sent = Some(sent);
            sample.received = Some(received);
            sample.loss_percent = (sent > 0).then(|| {
                f64::from(sent.saturating_sub(received)) * 100.0 / f64::from(sent)
            });
            if received > 0 {
                sample.min_rtt_ms = fields.get("min").and_then(|value| routeros_duration_ms(value));
                sample.avg_rtt_ms = fields.get("avg").and_then(|value| routeros_duration_ms(value));
                sample.max_rtt_ms = fields.get("max").and_then(|value| routeros_duration_ms(value));
                sample.jitter_ms = fields
                    .get("jitter")
                    .and_then(|value| routeros_duration_ms(value));
                sample.stdev_rtt_ms = fields
                    .get("stdev")
                    .and_then(|value| routeros_duration_ms(value));
            }
        }
        "tcp" => {
            sample.tcp_connect_ms = Some(routeros_duration_ms(fields.get("connect")?)?);
        }
        "dns" => {}
        "interface" => {
            sample.interface.as_ref()?;
            sample.running?;
            sample.tx_queue_drop?;
            sample.link_downs?;
        }
        _ => return None,
    }
    Some(sample)
}

fn normalize_wan_quality_samples(samples: &mut Vec<WanQualitySample>) {
    samples.sort_by(|left, right| {
        (&left.time, &left.kind, &left.target, &left.dns_server).cmp(&(
            &right.time,
            &right.kind,
            &right.target,
            &right.dns_server,
        ))
    });
    samples.dedup_by(|left, right| {
        left.time == right.time
            && left.kind == right.kind
            && left.target == right.target
            && left.dns_server == right.dns_server
    });
}

fn disk_wan_quality_samples(api: &mut ApiRos) -> Result<WanQualityResult, String> {
    let rows = api.talk(&["/file/print"]).map_err(|error| error.to_string())?;
    let mut samples = Vec::new();
    let mut history_file_count = 0;

    for (reply, attrs) in rows {
        if reply != "!re" {
            continue;
        }
        let name = attrs.get("=name").map(String::as_str).unwrap_or_default();
        if !name.starts_with("wan-quality.") || !name.ends_with(".txt") {
            continue;
        }
        history_file_count += 1;
        let size = attrs.get("=size").and_then(|value| value.parse().ok()).unwrap_or(0);
        let contents = router_file_contents(api, name, size)?;
        for line in contents.lines() {
            let Some((logged_at, message)) = line.split_once(" script,info ") else {
                continue;
            };
            let Some(time) = disk_log_time(logged_at) else {
                continue;
            };
            samples.extend(wan_quality_sample(time, message));
        }
    }

    normalize_wan_quality_samples(&mut samples);
    Ok(WanQualityResult {
        samples,
        history_file_count,
    })
}


#[cfg(test)]
mod disk_history_tests {
    use super::{
        disk_log_time, normalize_wan_quality_samples, routeros_duration_ms, wan_quality_sample,
    };

    #[test]
    fn parses_disk_log_time() {
        assert_eq!(
            disk_log_time("Aug/17/2026 09:57:13").as_deref(),
            Some("2026-08-17 09:57:13")
        );
        assert_eq!(disk_log_time("not a time"), None);
    }

    #[test]
    fn parses_routeros_duration_with_submilliseconds() {
        assert_eq!(routeros_duration_ms("26ms506us"), Some(26.506));
        assert_eq!(routeros_duration_ms("26506"), Some(26.506));
        assert_eq!(routeros_duration_ms("1s25ms"), Some(1_025.0));
        assert_eq!(routeros_duration_ms("00:00:01.025"), Some(1_025.0));
        assert_eq!(routeros_duration_ms("4294967295"), None);
        assert_eq!(routeros_duration_ms("invalid"), None);
    }

    #[test]
    fn parses_disk_wan_quality_record() {
        let sample = wan_quality_sample(
            "2026-08-18 10:11:52".to_string(),
            "WANQUALITY wan=lmt target=1.1.1.1 sent=5 received=5 loss=0 min=21ms88us avg=26ms506us max=37ms739us jitter=16ms651us",
        )
        .expect("WANQUALITY sample");

        assert_eq!(sample.target, "1.1.1.1");
        assert_eq!(sample.kind, "icmp");
        assert_eq!(sample.sent, Some(5));
        assert_eq!(sample.received, Some(5));
        assert_eq!(sample.loss_percent, Some(0.0));
        assert_eq!(sample.avg_rtt_ms, Some(26.506));
        assert_eq!(sample.jitter_ms, Some(16.651));
        assert_eq!(sample.stdev_rtt_ms, None);
    }

    #[test]
    fn parses_extended_wan_quality_records() {
        let tcp = wan_quality_sample(
            "2026-08-18 13:00:00".to_string(),
            "WANQUALITY type=tcp wan=lmt target=1.1.1.1:443 status=up connect=40ms899us",
        )
        .expect("TCP sample");
        assert_eq!(tcp.tcp_connect_ms, Some(40.899));
        assert_eq!(tcp.status.as_deref(), Some("up"));

        let dns = wan_quality_sample(
            "2026-08-18 13:00:00".to_string(),
            "WANQUALITY type=dns wan=lmt target=cloudflare.com server=1.1.1.1 status=up answer=104.16.132.229",
        )
        .expect("DNS sample");
        assert_eq!(dns.dns_server.as_deref(), Some("1.1.1.1"));
        assert_eq!(dns.dns_answer.as_deref(), Some("104.16.132.229"));

        let interface = wan_quality_sample(
            "2026-08-18 13:00:00".to_string(),
            "WANQUALITY type=interface wan=lmt interface=ether3 running=true tx_queue_drop=2696 link_downs=3 rx_fcs_error=0 rx_align_error=0 tx_collision=0",
        )
        .expect("interface sample");
        assert_eq!(interface.running, Some(true));
        assert_eq!(interface.tx_queue_drop, Some(2696));
        assert_eq!(interface.link_downs, Some(3));
    }

    #[test]
    fn preserves_dns_samples_from_distinct_resolvers() {
        let primary = wan_quality_sample(
            "2026-08-20 15:00:00".to_string(),
            "WANQUALITY type=dns wan=lmt target=cloudflare.com server=8.8.8.8 status=up answer=104.16.132.229",
        )
        .expect("primary DNS sample");
        let secondary = wan_quality_sample(
            "2026-08-20 15:00:00".to_string(),
            "WANQUALITY type=dns wan=lmt target=cloudflare.com server=8.8.4.4 status=up answer=104.16.133.229",
        )
        .expect("secondary DNS sample");
        let duplicate = wan_quality_sample(
            "2026-08-20 15:00:00".to_string(),
            "WANQUALITY type=dns wan=lmt target=cloudflare.com server=8.8.8.8 status=up answer=104.16.132.229",
        )
        .expect("duplicate primary DNS sample");
        let mut samples = vec![primary, secondary, duplicate];

        normalize_wan_quality_samples(&mut samples);

        assert_eq!(samples.len(), 2);
        assert_eq!(samples[0].dns_server.as_deref(), Some("8.8.4.4"));
        assert_eq!(samples[1].dns_server.as_deref(), Some("8.8.8.8"));
    }

    #[test]
    fn normalizes_icmp_loss_and_timeout_sentinel() {
        let partial = wan_quality_sample(
            "2026-08-21 12:01:43".to_string(),
            "WANQUALITY type=icmp wan=lmt target=8.8.8.8 sent=5 received=4 loss=200 min=33721 avg=53895 max=80115 jitter=46394 stdev=17030",
        )
        .expect("partial-loss ICMP sample");
        assert_eq!(partial.loss_percent, Some(20.0));
        assert_eq!(partial.avg_rtt_ms, Some(53.895));

        let timeout = wan_quality_sample(
            "2026-08-21 12:01:43".to_string(),
            "WANQUALITY type=icmp wan=lmt target=8.8.8.8 sent=5 received=0 loss=1000 min=4294967295 avg=4294967295 max=4294967295 jitter=4294967295 stdev=4294967295",
        )
        .expect("timeout ICMP sample");
        assert_eq!(timeout.loss_percent, Some(100.0));
        assert_eq!(timeout.avg_rtt_ms, None);
        assert_eq!(timeout.jitter_ms, None);
        assert_eq!(timeout.stdev_rtt_ms, None);
    }

    #[test]
    fn ignores_legacy_history_lines() {
        // Старі файли історії на роутері можуть містити рядки неіснуючого вже каналу
        // та decision-записи старого контролера: парсер має мовчки їх пропускати.
        let legacy = [
            "WANQUALITY type=icmp wan=bite target=8.8.8.8 sent=5 received=5 loss=0 min=1ms avg=2ms max=3ms jitter=1ms stdev=1ms",
            "WANQUALITY type=tcp wan=bite target=1.1.1.1:443 status=up connect=40ms",
            "WANQUALITY type=decision active=bite hard_bad=1 lmt_sent=3 lmt_received=3 bite_sent=3 bite_received=3",
            "DUALWAN state=lmt reason=disk-history-start",
            "login failure",
        ];
        for message in legacy {
            assert!(wan_quality_sample("2026-08-24 10:20:00".to_string(), message).is_none(), "{message}");
        }
    }

    #[test]
    fn ignores_unknown_aqm_fields_on_lmt_lines() {
        // Старі рядки LMT можуть нести поля CAKE-телеметрії — вони просто ігноруються.
        let sample = wan_quality_sample(
            "2026-08-24 10:20:00".to_string(),
            "WANQUALITY type=tcp wan=lmt target=1.1.1.1:443 status=up connect=35ms tx_bps=1250000 aqm=cake-wan-lmt capacity_bps=7000000",
        )
        .expect("LMT sample with legacy fields");
        assert_eq!(sample.tcp_connect_ms, Some(35.0));
    }
}

/// Читає постійну історію якості LMT із `wan-quality.*.txt` на диску RouterOS.
pub fn read_wan_quality_impl() -> Result<String, String> {
    let mut api = connect_and_login(Duration::from_secs(5))?;
    let result = disk_wan_quality_samples(&mut api)?;
    serde_json::to_string(&result).map_err(|error| error.to_string())
}

#[tauri::command]
fn read_wan_quality() -> Result<String, String> {
    read_wan_quality_impl()
}

pub fn read_router_log_impl() -> Result<String, String> {
    // The UI retries unavailable RouterOS endpoints. Keep each attempt short
    // so an offline router cannot make startup appear frozen.
    let mut api = connect_and_login(Duration::from_secs(5))?;

    let dhcp = wan_dhcp_info(&mut api);

    let mut routes = Vec::new();
    if let Ok(rows) = api.talk(&["/ip/route/print"]) {
        for (r, attrs) in rows {
            if r != "!re" {
                continue;
            }
            if attrs.get("=dynamic").map(String::as_str) == Some("true")
                && attrs.get("=dhcp").map(String::as_str) == Some("true")
                && attrs.get("=dst-address").map(String::as_str) == Some("0.0.0.0/0") {
                routes.push(RouteInfo {
                    table: attrs.get("=routing-table").cloned().unwrap_or_else(|| "main".to_string()),
                    distance: attrs.get("=distance").cloned().unwrap_or_default(),
                    active: attrs.get("=active").cloned().unwrap_or_default(),
                    gateway: attrs.get("=gateway").cloned().unwrap_or_default(),
                });
            }
        }
    }

    let log_rows = api.talk(&["/log/print"]).map_err(|e| e.to_string())?;
    let log_rows: Vec<_> = log_rows.into_iter().filter(|(r, _)| r == "!re").collect();

    let log_total_lines = log_rows.len();
    let raw_log: Vec<RawLogLine> = log_rows
        .iter()
        .map(|(_, attrs)| RawLogLine {
            time: attrs.get("=time").cloned().unwrap_or_default(),
            topics: attrs.get("=topics").cloned().unwrap_or_default(),
            message: attrs.get("=message").cloned().unwrap_or_default(),
        })
        .collect();
    let raw_log_len = raw_log.len();
    let raw_log: Vec<RawLogLine> = raw_log
        .into_iter()
        .skip(raw_log_len.saturating_sub(300))
        .collect();
    let result = RouterLogResult {
        dhcp,
        routes,
        raw_log,
        log_total_lines,
    };
    serde_json::to_string(&result).map_err(|e| e.to_string())
}

#[tauri::command]
fn read_router_log() -> Result<String, String> {
    read_router_log_impl()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_http::init())
        .plugin(tauri_plugin_agent::init());

    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_updater::Builder::new().build());

    // relaunch() after installing the update, so the app restarts into the
    // new version on its own instead of waiting for a manual restart.
    let builder = builder.plugin(tauri_plugin_process::init());

    #[cfg(debug_assertions)]
    let builder = builder.plugin(tauri_plugin_mcp_bridge::init());

    builder
        .setup(|app| {
            start_monitor_thread(app.handle().clone());
            if let Some(window) = app.get_webview_window("main") {
                let base_title = window.title().unwrap_or_default();
                let version = &app.package_info().version;
                let _ = window.set_title(&format!("{base_title} v{version}"));
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            is_dev_build,
            read_wan_speed,
            run_wan_speed_test,
            read_wan_quality,
            read_router_log,
            read_router_diagnostic
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
