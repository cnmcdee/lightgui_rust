# CPU Dashboard — monitor (Rust)

A btop-style CPU dashboard in one 1024x768 window, built only from
LightGUI XFrame monitor widgets:

- **XCoreGrid** — per-core mini history graphs
- **XTachometer** — big total-CPU % gauge (redline 80%)
- **XHistoryGraph** — total CPU % over the last 60 s
- **XLoadBadge** — load average 1/5/15 min + uptime
- **XUsageBar** — total CPU % bar

Live data comes from `/proc/stat` (per-core busy %) and
`/proc/loadavg`, sampled every 500 ms. The seeded demo series each
widget preloads are cleared at startup and primed with the first
live sample.

## Run

```sh
cargo run -p xframe-demo --example monitor_cpu_dashboard
```

Pass a hold time in seconds to exit on its own (screenshots):

```sh
cargo run -p xframe-demo --example monitor_cpu_dashboard -- 8
```

Esc, `q`, or closing the window quits.

## Source

- App: `crates/xframe-demo/examples/monitor_cpu_dashboard.rs`
- Widgets: `crates/xframe-widgets/src/monitor.rs`
- Repo: https://github.com/cnmcdee/lightgui_rust
