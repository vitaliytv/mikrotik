<template>
  <nav class="top-nav" aria-label="Розділи MyMikroTik">
    <div class="top-nav-brand">
      <strong>MyMikroTik</strong>
      <span :class="['api-status', diagnosticLevel]">{{ overviewStatus }}</span>
    </div>
    <div class="top-nav-tabs" role="tablist">
      <q-btn v-for="tab in navigationTabs" :key="tab.id" flat dense no-caps :class="{ active: activeTab === tab.id }" :label="tab.label" @click="activeTab = tab.id" />
    </div>
    <div class="agent-toolbar">
      <q-btn flat dense round icon="sym_o_smart_toy" title="Агент" @click="agentOpen = true" />
      <q-btn flat dense round icon="sym_o_history" title="Журнал запитів агента" @click="auditOpen = true" />
    </div>
  </nav>

  <section v-if="activeTab === 'overview'" class="page" aria-label="Огляд">
    <PageGuide title="Огляд" purpose="Швидко показує, чи доступний роутер і чи піднятий WAN-канал LMT." readings="Статус WAN — стан DHCP-клієнта на ether3; API latency — час відповіді RouterOS." actions="Кнопка оновлення повторює read-only перевірку, а «Зібрати звіт» формує автономний звіт для чату; обидві дії не змінюють конфігурацію." when="Відкривайте першою, коли інтернет працює не так, як очікується." />
    <header>
      <div>
        <h1>Стан мережі</h1>
        <div class="controls"><span>{{ diagnosticStatus }}</span></div>
      </div>
      <div class="diagnostic-actions">
        <q-btn flat dense round icon="sym_o_refresh" title="Перевірити зараз" @click="pollDiagnostic" />
        <q-btn dense outline icon="sym_o_summarize" label="Зібрати звіт" :loading="reportBusy" @click="captureDiagnosticReport()" />
      </div>
    </header>
    <div class="diagnostic-grid">
      <div :class="['diagnostic-cell', diagnosticLevel]">
        <span class="diagnostic-label">RouterOS API</span>
        <strong>{{ diagnosticSnapshot?.api_reachable ? 'Доступний' : 'Недоступний' }}</strong>
        <small>{{ diagnosticSnapshot?.endpoint || 'Очікую перевірку' }}</small>
      </div>
      <div class="diagnostic-cell">
        <span class="diagnostic-label">WAN (LMT)</span>
        <strong>{{ diagnosticWanLabel }}</strong>
        <small>{{ diagnosticWanDetail }}</small>
      </div>
      <div class="diagnostic-cell">
        <span class="diagnostic-label">Остання перевірка</span>
        <strong>{{ diagnosticLastChecked }}</strong>
        <small>{{ diagnosticLatencyLabel }}</small>
      </div>
    </div>
    <div v-if="diagnosticError" class="diagnostic-error">{{ diagnosticError }}</div>
    <div class="box overview-cards">
      <div v-for="card in wanCards" :key="card.title" :class="['nw-card', card.status]">
        <div class="title">{{ card.title }}</div>
        <div class="detail">{{ card.detail1 }}</div>
        <div class="detail">{{ card.detail2 }}</div>
      </div>
    </div>
    <table class="events diagnostic-history">
      <thead>
        <tr><th>Час</th><th>Подія</th><th>Деталі</th></tr>
      </thead>
      <tbody>
        <tr v-for="entry in recentDiagnosticHistory" :key="entry.id" :class="entry.level">
          <td>{{ entry.time }}</td><td>{{ entry.label }}</td><td>{{ entry.detail }}</td>
        </tr>
        <tr v-if="!recentDiagnosticHistory.length"><td colspan="3">Подій ще немає.</td></tr>
      </tbody>
    </table>
    <div v-if="diagnosticReport" class="diagnostic-report">
      <div class="diagnostic-report-toolbar"><span>Автономний звіт для чату</span><q-btn flat dense icon="sym_o_content_copy" label="Скопіювати" @click="copyDiagnosticReport" /></div>
      <textarea ref="diagnosticReportEl" readonly :value="diagnosticReport" aria-label="Автономний звіт діагностики"></textarea>
    </div>
  </section>

  <section v-if="activeTab === 'channels'" class="page" aria-label="Канали">
    <PageGuide title="Канали" purpose="Показує поточне використання LMT (ether3) без створення тестового трафіку." readings="↓ — download, ↑ — upload; графік згладжений за одну хвилину. Нуль не означає несправність — можливо, зараз немає трафіку." actions="Дій на цій сторінці немає: дані оновлюються автоматично кожні 15 секунд." when="Використовуйте, щоб побачити поточне навантаження каналу." />
    <header><h1>Трафік на WAN-інтерфейсі (LMT)</h1><div class="controls"><span>{{ speedStatus }}</span></div></header>
    <div class="charts"><div class="box"><canvas ref="speedCanvasEl"></canvas></div></div>
  </section>

  <section v-if="activeTab === 'quality'" class="page" aria-label="Якість каналів">
    <PageGuide title="Якість" purpose="Показує якість LMT на рівнях ICMP, TCP, DNS та фізичного інтерфейсу." readings="RTT, jitter, stdev і loss описують ICMP; TCP показує connect time, DNS — успішність резолвінгу; counters фіксують drops і link-downs." actions="Оновити перечитує постійну історію без зміни конфігурації." when="Використовуйте для пошуку нестабільності каналу та визначення рівня проблеми: маршрут, сервіс або інтерфейс." />
    <header>
      <div><h1>Якість WAN за розкладом</h1><div class="controls"><span>{{ qualityStatus }}</span></div></div>
      <q-btn flat dense round icon="sym_o_refresh" title="Оновити якість" :loading="qualityBusy" @click="loadWanQuality" />
    </header>
    <div class="box overview-cards">
      <div v-for="card in qualityCards" :key="card.title" :class="['nw-card', card.status]">
        <div class="title">{{ card.title }}</div>
        <div class="detail">{{ card.detail1 }}</div>
        <div class="detail">{{ card.detail2 }}</div>
      </div>
    </div>
    <div class="charts quality-charts">
      <div class="box"><canvas ref="qualityLatencyCanvasEl"></canvas></div>
      <div class="box"><canvas ref="qualityLossCanvasEl"></canvas></div>
    </div>
    <div class="box">
      <h2>TCP і DNS checks</h2>
      <table class="events">
        <thead><tr><th>Час</th><th>Тип</th><th>Target</th><th>Стан</th><th>Результат</th></tr></thead>
        <tbody>
          <tr v-for="row in recentServiceRows" :key="row.key" :class="row.statusClass">
            <td>{{ row.time }}</td><td>{{ row.kind }}</td><td>{{ row.target }}</td><td>{{ row.status }}</td><td>{{ row.result }}</td>
          </tr>
          <tr v-if="!recentServiceRows.length"><td colspan="5">Очікую перші TCP і DNS checks.</td></tr>
        </tbody>
      </table>
    </div>
    <div class="box">
      <h2>Лічильники інтерфейсу ether3</h2>
      <div class="overview-cards">
        <div v-for="card in interfaceQualityCards" :key="card.title" :class="['nw-card', card.status]">
          <div class="title">{{ card.title }}</div>
          <div class="detail">{{ card.detail1 }}</div>
          <div class="detail">{{ card.detail2 }}</div>
        </div>
      </div>
    </div>
    <div class="box">
      <h2>ICMP history</h2>
      <table class="events">
        <thead><tr><th>Час</th><th>Target</th><th>Відповіді</th><th>Loss</th><th>Avg RTT</th><th>Max RTT</th><th>Jitter</th><th>Stdev</th></tr></thead>
        <tbody>
          <tr v-for="row in recentQualityRows" :key="row.key" :class="row.status">
            <td>{{ row.time }}</td><td>{{ row.target }}</td><td>{{ row.responses }}</td><td>{{ row.loss }}</td><td>{{ row.avg }}</td><td>{{ row.max }}</td><td>{{ row.jitter }}</td><td>{{ row.stdev }}</td>
          </tr>
          <tr v-if="!recentQualityRows.length"><td colspan="8">На диску RouterOS ще немає ICMP-вимірювань.</td></tr>
        </tbody>
      </table>
    </div>
  </section>

  <section v-if="activeTab === 'speed-test'" class="page speed-test" aria-label="Тест швидкості WAN">
    <PageGuide title="Тест швидкості" purpose="Вимірює практичну download-швидкість LMT з самого роутера." readings="Mbps — швидкість завантаження до Cloudflare; тривалість та обсяг пояснюють результат." actions="Тест завантажує 50 MB через LMT, не змінює маршрути та видаляє тимчасові файли." when="Запускайте рідко: для перевірки скарги на повільний інтернет." />
    <header>
      <div>
        <h1>Тест швидкості WAN з роутера</h1>
        <div class="controls"><span>Завантажує 50 MB з Cloudflare через LMT.</span></div>
      </div>
      <q-btn
        color="primary"
        icon="sym_o_speed"
        :loading="wanSpeedTestBusy"
        :disable="wanSpeedTestBusy"
        :label="wanSpeedTestBusy ? 'Тестування…' : 'Запустити тест'"
        @click="runWanSpeedTest"
      />
    </header>
    <div v-if="wanSpeedTestResult" class="speed-test-result box">
      <div v-for="measurement in wanSpeedTestResult.measurements" :key="measurement.channel" class="speed-test-measurement">
        <strong>{{ measurement.channel }}: {{ measurement.megabits_per_second.toFixed(1) }} Mbps</strong>
        <small>{{ formatMegabytes(measurement.downloaded_bytes) }} MB за {{ formatSeconds(measurement.duration_ms) }} с через {{ measurement.interface }}</small>
      </div>
      <small class="speed-test-time">Останній тест: {{ formatTestTime(wanSpeedTestResult.tested_at) }}</small>
    </div>
    <div v-if="wanSpeedTestError" class="diagnostic-error">{{ wanSpeedTestError }}</div>
  </section>

  <section v-if="activeTab === 'log'" class="page" aria-label="Лог">
    <PageGuide title="Лог" purpose="Дає повні RouterOS записи для глибокої діагностики." readings="Кожен рядок містить час, тему та текст RouterOS. Фільтр звужує список лише у вікні." actions="Оновити запитує останні записи з роутера; показати/сховати керує лише їх відображенням." when="Відкривайте, якщо `Огляд` або `Якість` не пояснили проблему." />
    <div class="box raw-log">
    <div class="raw-log-toolbar">
      <span>Сирий лог MikroTik (останні <span>{{ filteredRawLog.length }}</span> рядків)</span>
      <button @click="loadRouterLog">Оновити лог</button>
      <button @click="toggleRawLog">{{ rawLogVisible ? "Сховати лог MikroTik" : "Показати лог MikroTik" }}</button>
      <input type="text" v-model="rawLogFilter" placeholder="Фільтр по тексту…" autocomplete="off" />
    </div>
    <pre class="raw-log-view" v-show="rawLogVisible">{{ rawLogText }}</pre>
    </div>
  </section>

  <AgentDialog v-model="agentOpen" @ran="loadRouterLog" :agent="agent" prompt-hint="наприклад: чи є зараз проблеми зі швидкістю?" />
  <AuditDialog v-model="auditOpen" :agent="agent" />
</template>

<script setup>
import { computed, defineComponent, h, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { useQuasar } from "quasar";
import { AgentDialog, AuditDialog } from "@7n/tauri-components/components";
import { useChangelogUpdater } from "@7n/tauri-updater/vue";
import { useAcpAgent } from "./composables/use-acp-agent.js";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $q = useQuasar();

const PageGuide = defineComponent({
  name: "PageGuide",
  props: {
    title: { type: String, required: true },
    purpose: { type: String, required: true },
    readings: { type: String, required: true },
    actions: { type: String, required: true },
    when: { type: String, required: true },
  },
  setup(props) {
    const rows = [
      ["Навіщо", props.purpose],
      ["Показники", props.readings],
      ["Дії", props.actions],
      ["Коли", props.when],
    ];
    return () => h("aside", { class: "page-guide", "aria-label": `Довідка: ${props.title}` }, [
      h("strong", "Що тут"),
      h("dl", rows.map(([label, text]) => h("div", [h("dt", label), h("dd", text)]))),
    ]);
  },
});

useChangelogUpdater({ changelogUrl: "https://github.com/vitaliytv/mikrotik/releases/latest/download/changelog.json" });

Chart.register(window["chartjs-plugin-annotation"]);

const LIVE_MAX_POINTS = 240; // 240 * 15с ≈ 1 година в пам'яті, поки застосунок відкритий
const TRAFFIC_AVERAGE_WINDOW = 4; // 4 * 15с = 1 хвилина

const speedCanvasEl = ref(null);
const qualityLatencyCanvasEl = ref(null);
const qualityLossCanvasEl = ref(null);
let speedChart, qualityLatencyChart, qualityLossChart;

let liveSamples = []; // Passive interface counters only; history lives in memory while the viewer is open.
const speedStatus = ref("—");
const wanCards = ref([]);
const rawLogCache = ref([]); // {time, topics, message}
const rawLogFilter = ref("");
const rawLogVisible = ref(false);
const qualitySamples = ref([]);
const qualityStatus = ref("Очікую історію з диска RouterOS...");
const qualityBusy = ref(false);

const agent = useAcpAgent();
const agentOpen = ref(false);
const auditOpen = ref(false);
const activeTab = ref("overview");
const navigationTabs = [
  { id: "overview", label: "Огляд" },
  { id: "channels", label: "Канали" },
  { id: "quality", label: "Якість" },
  { id: "speed-test", label: "Тест швидкості" },
  { id: "log", label: "Лог" },
];

const filteredRawLog = computed(() => {
  const filter = rawLogFilter.value.trim().toLowerCase();
  return filter
    ? rawLogCache.value.filter((r) => `${r.time} ${r.topics} ${r.message}`.toLowerCase().includes(filter))
    : rawLogCache.value;
});

const rawLogText = computed(() =>
  filteredRawLog.value
    .slice()
    .reverse()
    .map((r) => `${r.time}  [${r.topics}]  ${r.message}`)
    .join("\n"),
);

const recentDiagnosticHistory = computed(() => diagnosticHistory.value.slice(0, 5));
const qualityCards = computed(() => [qualityCard("LMT")]);
const recentQualityRows = computed(() => qualitySamples.value.filter((sample) => sample.kind === "icmp").slice(-80).reverse().map((sample) => ({
  key: `${sample.time}-${sample.target}`,
  time: sample.time,
  target: sample.target,
  responses: `${sample.received}/${sample.sent}`,
  loss: `${formatQualityNumber(sample.loss_percent)}%`,
  avg: formatQualityMilliseconds(sample.avg_rtt_ms),
  max: formatQualityMilliseconds(sample.max_rtt_ms),
  jitter: formatQualityMilliseconds(sample.jitter_ms),
  stdev: formatQualityMilliseconds(sample.stdev_rtt_ms),
  status: sample.loss_percent > 0 ? "down" : "up",
})));
const recentServiceRows = computed(() => qualitySamples.value
  .filter((sample) => ["tcp", "dns"].includes(sample.kind))
  .slice(-40)
  .reverse()
  .map((sample) => ({
    key: `${sample.time}-${sample.kind}-${sample.target}-${sample.dns_server || ""}`,
    time: sample.time,
    kind: sample.kind.toUpperCase(),
    target: sample.kind === "dns" ? `${sample.target} @ ${sample.dns_server}` : sample.target,
    status: sample.status?.toUpperCase() || "—",
    statusClass: sample.status === "up" ? "up" : "down",
    result: sample.kind === "tcp"
      ? formatQualityMilliseconds(sample.tcp_connect_ms)
      : sample.dns_answer || "немає відповіді",
  })));
const interfaceQualityCards = computed(() => [interfaceQualityCard("LMT · ether3")]);

let refreshTimer = null;
let diagnosticTimer = null;
let reconnectTimer = null;
let diagnosticBusy = false;
let routerLogBusy = false;
const DIAGNOSTIC_INTERVAL_MS = 5000;
const ROUTER_RECONNECT_INTERVAL_MS = 5000;
const DIAGNOSTIC_HISTORY_KEY = "mymikrotik.diagnostic-history.v1";
const DIAGNOSTIC_ACTIVE_KEY = "mymikrotik.diagnostic-active.v1";

const diagnosticRunning = ref(localStorage.getItem(DIAGNOSTIC_ACTIVE_KEY) === "true");
const diagnosticSnapshot = ref(null);
const diagnosticError = ref("");
const reconnecting = ref(false);
const diagnosticHistory = ref(loadDiagnosticHistory());
const diagnosticReportEl = ref(null);
const diagnosticReport = ref(localStorage.getItem("mymikrotik.diagnostic-report.v1") || "");
const reportBusy = ref(false);
const wanSpeedTestBusy = ref(false);
const wanSpeedTestResult = ref(null);
const wanSpeedTestError = ref("");

function loadDiagnosticHistory() {
  try {
    const value = JSON.parse(localStorage.getItem(DIAGNOSTIC_HISTORY_KEY) || "[]");
    return Array.isArray(value) ? value.slice(0, 80) : [];
  } catch {
    return [];
  }
}

const diagnosticLevel = computed(() => {
  if (!diagnosticSnapshot.value) return "unknown";
  return diagnosticSnapshot.value.api_reachable ? "healthy" : "failed";
});

const overviewStatus = computed(() => {
  const snapshot = diagnosticSnapshot.value;
  if (!snapshot) return "Перевіряю RouterOS";
  if (!snapshot.api_reachable) return "RouterOS недоступний";
  return `RouterOS доступний · LMT ${snapshot.wan_status || "невідомий"}`;
});

const diagnosticStatus = computed(() => {
  if (diagnosticRunning.value) return "Очікування активне: перевірка RouterOS кожні 5 секунд";
  if (reconnecting.value) return "RouterOS недоступний: повторне підключення кожні 5 секунд";
  return "Режим очікування зупинений";
});

const diagnosticWanLabel = computed(() => {
  const snapshot = diagnosticSnapshot.value;
  if (!snapshot?.api_reachable) return "—";
  return snapshot.wan_status === "bound" ? "Підключений" : `Стан: ${snapshot.wan_status || "невідомий"}`;
});

const diagnosticWanDetail = computed(() => {
  const snapshot = diagnosticSnapshot.value;
  if (!snapshot?.api_reachable) return "Немає з'єднання з RouterOS";
  return snapshot.wan_address ? `DHCP ether3: ${snapshot.wan_address}` : "DHCP ether3: адреси немає";
});

const diagnosticLastChecked = computed(() => {
  const checkedAt = diagnosticSnapshot.value?.checked_at;
  return checkedAt ? fmtClock(new Date(checkedAt)) : "—";
});

const diagnosticLatencyLabel = computed(() => {
  const latency = diagnosticSnapshot.value?.latency_ms;
  return latency == null ? "—" : `API ${latency} ms`;
});

function addDiagnosticEvent(level, label, detail) {
  const entry = { id: `${Date.now()}-${Math.random()}`, time: nowIsoLabel(), level, label, detail };
  diagnosticHistory.value = [entry, ...diagnosticHistory.value].slice(0, 80);
  localStorage.setItem(DIAGNOSTIC_HISTORY_KEY, JSON.stringify(diagnosticHistory.value));
}

function nowIsoLabel() {
  const now = new Date();
  return `${now.toLocaleDateString("sv-SE")} ${fmtClock(now)}`;
}

function snapshotKey(snapshot) {
  if (!snapshot.api_reachable) return `failed:${snapshot.error}`;
  return `ok:${snapshot.wan_status}`;
}

function clearReconnectTimer() {
  if (reconnectTimer) clearTimeout(reconnectTimer);
  reconnectTimer = null;
  reconnecting.value = false;
}

function scheduleReconnect() {
  if (reconnectTimer || diagnosticRunning.value) return;
  reconnecting.value = true;
  reconnectTimer = setTimeout(async () => {
    reconnectTimer = null;
    await pollDiagnostic();
  }, ROUTER_RECONNECT_INTERVAL_MS);
}

async function pollDiagnostic() {
  if (diagnosticBusy) return;
  diagnosticBusy = true;
  const previous = diagnosticSnapshot.value;
  try {
    const snapshot = JSON.parse(await invoke("read_router_diagnostic"));
    diagnosticSnapshot.value = snapshot;
    diagnosticError.value = snapshot.error || "";
    if (snapshot.api_reachable) clearReconnectTimer();
    else scheduleReconnect();
    if (snapshotKey(previous || {}) !== snapshotKey(snapshot)) {
      if (snapshot.api_reachable) {
        addDiagnosticEvent("up", "RouterOS доступний", `${snapshot.identity || snapshot.endpoint}; LMT ${snapshot.wan_status || "?"}`);
        if (previous && !previous.api_reachable) {
          $q.notify({ type: "positive", message: "RouterOS API відновився", position: "top" });
          loadRouterLog();
          await captureDiagnosticReport(true);
        }
      } else {
        addDiagnosticEvent("down", "RouterOS недоступний", `${snapshot.endpoint}: ${snapshot.error || "невідома помилка"}`);
        $q.notify({ type: "negative", message: "Втрачено доступ до RouterOS API", position: "top", timeout: 7000 });
      }
    }
  } catch (error) {
    const snapshot = { api_reachable: false, endpoint: "RouterOS API", error: String(error), checked_at: new Date().toISOString() };
    diagnosticSnapshot.value = snapshot;
    diagnosticError.value = snapshot.error;
    scheduleReconnect();
    if (!previous || previous.api_reachable) {
      addDiagnosticEvent("down", "Помилка діагностики", snapshot.error);
      $q.notify({ type: "negative", message: "Не вдалося виконати діагностику RouterOS", position: "top", timeout: 7000 });
    }
  } finally {
    diagnosticBusy = false;
  }
}

function reportLines(snapshot, routerData, routerError) {
  const lines = [
    "# MyMikroTik diagnostic report",
    `Generated: ${nowIsoLabel()}`,
    "",
    "## RouterOS API",
    `- Endpoint: ${snapshot.endpoint || "?"}`,
    `- Reachable: ${snapshot.api_reachable ? "yes" : "no"}`,
    `- Latency: ${snapshot.latency_ms == null ? "?" : `${snapshot.latency_ms} ms`}`,
    `- Identity: ${snapshot.identity || "?"}`,
    `- Error: ${snapshot.error || "none"}`,
    "",
    "## WAN (LMT, ether3)",
    `- DHCP status: ${snapshot.wan_status || "unknown"}`,
    `- Address: ${snapshot.wan_address || "none"}`,
  ];
  if (routerError) {
    lines.push("", "## Router data", `- Unavailable: ${routerError}`);
  } else if (routerData) {
    lines.push("", "## DHCP client");
    const lease = routerData.dhcp;
    lines.push(lease ? `- ether3: ${lease.status || "?"}; ${lease.address || "no address"}; gw ${lease.gateway || "?"}` : "- ether3: no DHCP client");
    lines.push("", "## Default routes");
    for (const route of routerData.routes || []) {
      lines.push(`- ${route.table}: distance ${route.distance || "?"}; active ${route.active || "false"}; gw ${route.gateway || "?"}`);
    }
    const important = (routerData.raw_log || [])
      .filter((entry) => /WANQUALITY.*(down|fail)|scheduler.*failed|syntax error|bad parameter|dhcp.*error/i.test(entry.message || ""))
      .slice(-30);
    lines.push("", "## Relevant RouterOS log");
    lines.push(...(important.length ? important.map((entry) => `- ${entry.time} [${entry.topics}] ${entry.message}`) : ["- No matching records"]));
  }
  lines.push("", "## Local diagnostic history");
  lines.push(...(diagnosticHistory.value.slice(0, 20).map((entry) => `- ${entry.time}: ${entry.label}; ${entry.detail}`) || ["- No local events"]));
  return lines.join("\n");
}

async function captureDiagnosticReport(quiet = false) {
  if (reportBusy.value) return;
  reportBusy.value = true;
  try {
    const snapshot = diagnosticSnapshot.value || JSON.parse(await invoke("read_router_diagnostic"));
    let routerData = null;
    let routerError = "";
    if (snapshot.api_reachable) {
      try {
        routerData = JSON.parse(await invoke("read_router_log"));
        if (routerData.error) routerError = routerData.error;
      } catch (error) {
        routerError = String(error);
      }
    } else {
      routerError = snapshot.error || "RouterOS API недоступний";
    }
    diagnosticReport.value = reportLines(snapshot, routerData, routerError);
    localStorage.setItem("mymikrotik.diagnostic-report.v1", diagnosticReport.value);
    if (!quiet) $q.notify({ type: "positive", message: "Діагностичний звіт збережено локально", position: "top" });
  } catch (error) {
    if (!quiet) $q.notify({ type: "negative", message: `Не вдалося зібрати звіт: ${error}`, position: "top" });
  } finally {
    reportBusy.value = false;
  }
}

async function copyDiagnosticReport() {
  if (!diagnosticReport.value) return;
  try {
    await navigator.clipboard.writeText(diagnosticReport.value);
  } catch {
    diagnosticReportEl.value?.focus();
    diagnosticReportEl.value?.select();
    document.execCommand("copy");
  }
  $q.notify({ type: "positive", message: "Звіт скопійовано в буфер", position: "top" });
}

function startDiagnostic() {
  if (diagnosticTimer) clearInterval(diagnosticTimer);
  diagnosticRunning.value = true;
  localStorage.setItem(DIAGNOSTIC_ACTIVE_KEY, "true");
  pollDiagnostic();
  diagnosticTimer = setInterval(pollDiagnostic, DIAGNOSTIC_INTERVAL_MS);
}

function stopDiagnostic() {
  if (diagnosticTimer) clearInterval(diagnosticTimer);
  diagnosticTimer = null;
  diagnosticRunning.value = false;
  localStorage.setItem(DIAGNOSTIC_ACTIVE_KEY, "false");
}

function toggleDiagnostic() {
  if (diagnosticRunning.value) stopDiagnostic();
  else startDiagnostic();
}

function formatMegabytes(bytes) {
  return (bytes / 1_000_000).toFixed(1);
}

function formatSeconds(milliseconds) {
  return (milliseconds / 1000).toFixed(2);
}

function formatTestTime(value) {
  return value ? new Date(value).toLocaleString("sv-SE") : "—";
}

async function runWanSpeedTest() {
  if (wanSpeedTestBusy.value) return;
  wanSpeedTestBusy.value = true;
  wanSpeedTestError.value = "";
  try {
    wanSpeedTestResult.value = JSON.parse(await invoke("run_wan_speed_test"));
    const summary = wanSpeedTestResult.value.measurements.map((measurement) => `${measurement.channel} ${measurement.megabits_per_second.toFixed(1)} Mbps`).join("; ");
    $q.notify({ type: "positive", message: `Тест швидкості завершено: ${summary}`, position: "top", timeout: 7000 });
  } catch (error) {
    wanSpeedTestError.value = String(error);
    $q.notify({ type: "negative", message: "Тест швидкості WAN не виконався", position: "top", timeout: 7000 });
  } finally {
    wanSpeedTestBusy.value = false;
  }
}

// ---------- пасивний моніторинг трафіку (кожні 15с, поки застосунок відкритий) ----------

function fmtClock(d) {
  const pad = (x) => String(x).padStart(2, "0");
  return `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}

function toMbps(bps) {
  return bps == null ? null : Math.round((bps / 1e6) * 100) / 100;
}

function onWanSample(sample) {
  liveSamples.push({
    ts: new Date(sample.ts),
    rx: toMbps(sample.rx_bps),
    tx: toMbps(sample.tx_bps),
  });
  if (liveSamples.length > LIVE_MAX_POINTS) liveSamples.shift();
  renderSpeedChart();
}

// ---------- фактичний трафік інтерфейсів ----------

function fmtMbps(v) {
  if (v == null) return "?";
  return v >= 100 ? Math.round(v) : v.toFixed(1);
}

function movingAverage(values, windowSize = TRAFFIC_AVERAGE_WINDOW) {
  return values.map((_, index) => {
    const window = values.slice(Math.max(0, index - windowSize + 1), index + 1).filter((value) => value != null);
    if (!window.length) return null;
    return window.reduce((sum, value) => sum + value, 0) / window.length;
  });
}

function speedDatasets() {
  return [
    { key: "rx", label: "LMT ↓ (реальний)", borderColor: "#60a5fa", backgroundColor: "#60a5fa22", fill: true },
    { key: "tx", label: "LMT ↑ (реальний)", borderColor: "#60a5fa", borderDash: [5, 4], fill: false },
  ];
}

function renderSpeedChart() {
  if (!speedCanvasEl.value) return;

  const labels = liveSamples.map((s) => fmtClock(s.ts));
  const n = liveSamples.length;

  const datasets = speedDatasets().map((d) => ({
    label: d.label,
    data: movingAverage(liveSamples.map((s) => s[d.key])),
    borderColor: d.borderColor,
    backgroundColor: d.backgroundColor,
    borderDash: d.borderDash,
    fill: d.fill,
    tension: 0.3,
    borderWidth: 1.5,
    spanGaps: true,
  }));

  if (speedChart) {
    speedChart.data.labels = labels;
    speedChart.data.datasets = datasets;
    speedChart.options.elements.point.radius = n > 100 ? 0 : 2;
    speedChart.update("none");
  } else {
    speedChart = new Chart(speedCanvasEl.value, {
      type: "line",
      data: { labels, datasets },
      options: {
        animation: false,
        plugins: {
          title: { display: true, text: "Середній трафік інтерфейсів за 1 хв, Mbps", color: "#7dd3fc", font: { size: 14 } },
          legend: { labels: { color: "#ccc" } },
        },
        scales: {
          x: { ticks: { color: "#888", maxTicksLimit: 12, maxRotation: 0 }, grid: { color: "#2a2a3e" } },
          y: {
            beginAtZero: true,
            ticks: { color: "#ccc" },
            grid: { color: "#2a2a3e" },
            title: { display: true, text: "Mbps", color: "#aaa" },
          },
        },
        elements: { point: { radius: n > 100 ? 0 : 2 } },
      },
    });
  }

  const last = liveSamples[liveSamples.length - 1];
  if (last) {
    const average = (key) => movingAverage(liveSamples.map((sample) => sample[key])).at(-1);
    speedStatus.value =
      `LMT ↓${fmtMbps(average("rx"))} ↑${fmtMbps(average("tx"))} Mbps (середнє за 1 хв)`;
  } else {
    speedStatus.value = "Очікую перший вимір (до 15с)...";
  }
}

// ---------- постійна історія якості WAN із диска RouterOS ----------

function formatQualityNumber(value) {
  if (value == null || Number.isNaN(Number(value))) return "—";
  const number = Number(value);
  return number >= 100 ? number.toFixed(0) : number.toFixed(1);
}

function formatQualityMilliseconds(value) {
  const formatted = formatQualityNumber(value);
  return formatted === "—" ? formatted : `${formatted} ms`;
}

function qualityCard(title) {
  const icmpSamples = qualitySamples.value.filter((sample) => sample.kind === "icmp");
  const latestTime = icmpSamples.at(-1)?.time;
  const latest = icmpSamples.filter((sample) => sample.time === latestTime);
  if (!latest.length) {
    return { title, status: "unknown", detail1: "Ще немає disk-вимірювань", detail2: "Очікую перший Netwatch cycle" };
  }
  const sum = (field) => latest.reduce((total, sample) => total + Number(sample[field] || 0), 0);
  const average = (field) => {
    const values = latest.map((sample) => sample[field]).filter((value) => value != null && Number.isFinite(Number(value)));
    return values.length ? values.reduce((total, value) => total + Number(value), 0) / values.length : null;
  };
  const sent = sum("sent");
  const received = sum("received");
  const loss = sent > 0 ? ((sent - received) / sent) * 100 : 100;
  return {
    title,
    status: loss > 0 ? "down" : "up",
    detail1: `RTT ${formatQualityMilliseconds(average("avg_rtt_ms"))} · jitter ${formatQualityMilliseconds(average("jitter_ms"))}`,
    detail2: `loss ${formatQualityNumber(loss)}% · ${received}/${sent} · ${latestTime}`,
  };
}

function counterDelta(latest, previous, field) {
  if (!previous || latest[field] == null || previous[field] == null) return 0;
  return latest[field] >= previous[field] ? latest[field] - previous[field] : latest[field];
}

function interfaceQualityCard(title) {
  const samples = qualitySamples.value.filter((sample) => sample.kind === "interface");
  const latest = samples.at(-1);
  const previous = samples.at(-2);
  if (!latest) {
    return { title, status: "unknown", detail1: "Ще немає interface counters", detail2: "Очікую hourly sample" };
  }
  const queueDelta = counterDelta(latest, previous, "tx_queue_drop");
  const linkDelta = counterDelta(latest, previous, "link_downs");
  const l2Errors = Number(latest.rx_fcs_error || 0) + Number(latest.rx_align_error || 0) + Number(latest.tx_collision || 0);
  const previousL2Errors = previous
    ? Number(previous.rx_fcs_error || 0) + Number(previous.rx_align_error || 0) + Number(previous.tx_collision || 0)
    : l2Errors;
  const l2Delta = l2Errors >= previousL2Errors ? l2Errors - previousL2Errors : l2Errors;
  const healthy = latest.running && queueDelta === 0 && linkDelta === 0 && l2Delta === 0;
  return {
    title,
    status: healthy ? "up" : "down",
    detail1: `running ${latest.running ? "yes" : "no"} · queue drops ${latest.tx_queue_drop} (+${queueDelta})`,
    detail2: `link-downs ${latest.link_downs} (+${linkDelta}) · L2 errors ${l2Errors} (+${l2Delta}) · ${latest.time}`,
  };
}

function qualityBuckets() {
  const buckets = new Map();
  for (const sample of qualitySamples.value.filter((entry) => entry.kind === "icmp")) {
    const minute = sample.time.slice(0, 16);
    const bucket = buckets.get(minute) || { time: minute, avg: 0, avgCount: 0, jitter: 0, jitterCount: 0, stdev: 0, stdevCount: 0, loss: 0, lossCount: 0 };
    if (sample.avg_rtt_ms != null) {
      bucket.avg += sample.avg_rtt_ms;
      bucket.avgCount += 1;
    }
    if (sample.jitter_ms != null) {
      bucket.jitter += sample.jitter_ms;
      bucket.jitterCount += 1;
    }
    if (sample.stdev_rtt_ms != null) {
      bucket.stdev += sample.stdev_rtt_ms;
      bucket.stdevCount += 1;
    }
    if (sample.loss_percent != null) {
      bucket.loss += sample.loss_percent;
      bucket.lossCount += 1;
    }
    buckets.set(minute, bucket);
  }
  return [...buckets.values()]
    .map((bucket) => ({
      time: bucket.time,
      avg: bucket.avgCount ? bucket.avg / bucket.avgCount : null,
      jitter: bucket.jitterCount ? bucket.jitter / bucket.jitterCount : null,
      stdev: bucket.stdevCount ? bucket.stdev / bucket.stdevCount : null,
      loss: bucket.lossCount ? bucket.loss / bucket.lossCount : null,
    }))
    .sort((left, right) => left.time.localeCompare(right.time));
}

function qualityDataset(buckets, field) {
  return buckets.map((bucket) => bucket[field]);
}

function renderQualityCharts() {
  if (!qualityLatencyCanvasEl.value || !qualityLossCanvasEl.value) return;
  const buckets = qualityBuckets();
  const labels = buckets.map((bucket) => bucket.time);
  const latencyDatasets = [
    { label: "LMT avg RTT", data: qualityDataset(buckets, "avg"), borderColor: "#60a5fa" },
    { label: "LMT jitter", data: qualityDataset(buckets, "jitter"), borderColor: "#60a5fa", borderDash: [5, 4] },
    { label: "LMT stdev", data: qualityDataset(buckets, "stdev"), borderColor: "#93c5fd", borderDash: [2, 3] },
  ].map((dataset) => ({ ...dataset, tension: 0.25, borderWidth: 1.5, spanGaps: false, pointRadius: labels.length > 100 ? 0 : 2 }));
  qualityLatencyChart?.destroy();
  qualityLatencyChart = new Chart(qualityLatencyCanvasEl.value, {
    type: "line",
    data: { labels, datasets: latencyDatasets },
    options: {
      animation: false,
      plugins: { title: { display: true, text: "RTT, jitter та stdev, ms", color: "#7dd3fc" }, legend: { labels: { color: "#ccc" } } },
      scales: {
        x: { ticks: { color: "#888", maxTicksLimit: 10, maxRotation: 0 }, grid: { color: "#2a2a3e" } },
        y: { beginAtZero: true, ticks: { color: "#ccc" }, grid: { color: "#2a2a3e" }, title: { display: true, text: "ms", color: "#aaa" } },
      },
    },
  });

  const lossDatasets = [
    { label: "LMT loss", data: qualityDataset(buckets, "loss"), borderColor: "#60a5fa", backgroundColor: "#60a5fa33" },
  ].map((dataset) => ({ ...dataset, tension: 0.2, borderWidth: 1.5, fill: true, spanGaps: true, pointRadius: labels.length > 100 ? 0 : 2 }));
  qualityLossChart?.destroy();
  qualityLossChart = new Chart(qualityLossCanvasEl.value, {
    type: "line",
    data: { labels, datasets: lossDatasets },
    options: {
      animation: false,
      plugins: { title: { display: true, text: "Packet loss, %", color: "#7dd3fc" }, legend: { labels: { color: "#ccc" } } },
      scales: {
        x: { ticks: { color: "#888", maxTicksLimit: 10, maxRotation: 0 }, grid: { color: "#2a2a3e" } },
        y: { beginAtZero: true, suggestedMax: 5, ticks: { color: "#ccc" }, grid: { color: "#2a2a3e" }, title: { display: true, text: "%", color: "#aaa" } },
      },
    },
  });
}

async function loadWanQuality() {
  if (qualityBusy.value) return;
  qualityBusy.value = true;
  try {
    const result = JSON.parse(await invoke("read_wan_quality"));
    qualitySamples.value = result.samples || [];
    const count = qualitySamples.value.length;
    const period = count ? `${qualitySamples.value[0].time} — ${qualitySamples.value.at(-1).time}` : "очікую перший запис";
    qualityStatus.value = `${count} вимірювань · disk-файлів: ${result.history_file_count || 0} · ${period}`;
    renderQualityCharts();
  } catch (error) {
    qualityStatus.value = `Не вдалося прочитати WAN quality: ${error}`;
  } finally {
    qualityBusy.value = false;
  }
}

// ---------- лог роутера ----------

function buildWanCards(data) {
  const lease = data.dhcp || {};
  const mainRoute = (data.routes || []).find((route) => route.table === "main") || {};
  return [{
    status: lease.status === "bound" ? "up" : "down",
    title: "LMT (ether3)",
    detail1: `DHCP ${lease.status || "?"}, ${lease.address || "адреси немає"}`,
    detail2: `main distance ${mainRoute.distance || "?"}, gw ${lease.gateway || mainRoute.gateway || "?"}`,
  }];
}

async function loadRouterLog() {
  if (routerLogBusy) return;
  routerLogBusy = true;
  try {
    const raw = await invoke("read_router_log");
    const data = JSON.parse(raw);
    if (data.error) return;
    rawLogCache.value = data.raw_log || [];
    wanCards.value = buildWanCards(data);
  } catch {
    // RouterOS недоступний: діагностика на сторінці «Огляд» сама повторює підключення.
  } finally {
    routerLogBusy = false;
  }
}

function toggleRawLog() {
  rawLogVisible.value = !rawLogVisible.value;
  // Force a fresh fetch on open instead of showing whatever's cached — otherwise
  // opening it right after launch (before the first 60s tick) shows a stale/empty state.
  if (rawLogVisible.value) loadRouterLog();
}

// ---------- init ----------

onMounted(() => {
  renderSpeedChart();
  listen("wan-sample", (event) => onWanSample(event.payload));
  loadRouterLog();
  loadWanQuality();
  refreshTimer = setInterval(() => {
    loadRouterLog();
    loadWanQuality();
  }, 60000);
  pollDiagnostic();
  if (diagnosticRunning.value) startDiagnostic();
});

watch(activeTab, async (tab, previousTab) => {
  if (previousTab === "channels" && speedChart) {
    speedChart.destroy();
    speedChart = null;
  }
  if (previousTab === "quality") {
    qualityLatencyChart?.destroy();
    qualityLossChart?.destroy();
    qualityLatencyChart = null;
    qualityLossChart = null;
  }

  await nextTick();
  if (tab === "channels") renderSpeedChart();
  if (tab === "quality") renderQualityCharts();
});

onUnmounted(() => {
  if (refreshTimer) clearInterval(refreshTimer);
  if (diagnosticTimer) clearInterval(diagnosticTimer);
  if (reconnectTimer) clearTimeout(reconnectTimer);
  speedChart?.destroy();
  qualityLatencyChart?.destroy();
  qualityLossChart?.destroy();
});
</script>
