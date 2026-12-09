// The viewer has read-only tools only.

export const TOOLS = [
  {
    tier: "read",
    name: "read_router_diagnostic",
    summary:
      "Check RouterOS API reachability, endpoint, response latency, router identity, and the LMT WAN DHCP status and address.",
    input: {},
    tauri: "read_router_diagnostic",
  },
  {
    tier: "read",
    name: "read_router_events",
    summary: "Read the LMT DHCP client state, default route, and recent RouterOS log lines.",
    input: {},
    tauri: "read_router_log",
  },
  {
    tier: "read",
    name: "read_wan_speed",
    summary: "Read the current instantaneous rx/tx bits-per-second of the LMT WAN interface.",
    input: {},
    tauri: "read_wan_speed",
  },
  {
    tier: "read",
    name: "read_wan_quality",
    summary:
      "Read persistent RouterOS disk history of scheduled LMT ICMP, TCP, DNS, and physical interface quality samples.",
    input: {},
    tauri: "read_wan_quality",
  },
  {
    tier: "read",
    name: "run_wan_speed_test",
    summary:
      "Measure LMT download throughput from the router with a 50 MB Cloudflare download. Requires RouterOS fetch enabled and removes temporary test files.",
    input: {},
    tauri: "run_wan_speed_test",
  },
];
