# Network Monitor — monitor (Rust)

A live network monitor in one 1024x768 window, built only from the
LightGUI XFrame monitor widgets (Stage 2 of the btop-widget project).

## What it shows

Live traffic for the main interface (`enp3s0` on hot_dallas, otherwise
the first non-loopback interface with traffic), read from
`/proc/net/dev` and differenced every 500 ms:

- **XNetGraph** (top) — up/down graph in KB/s, current rates plus
  session totals in the legend.
- **XSysBox** (middle, x2) — Download / Upload big-number boxes in
  KB/s, each with its own history sparkline and usage bar. The range
  tracks the session peak (x1.15, floor 100 KB/s).
- **XHistoryGraph** — down/up rate history in KB/s, 60 s window.
- **XUsageBar** (bottom) — total throughput as a percentage of the
  link speed (from `/sys/class/net/<iface>/speed`, 1 Gb/s fallback).

## Live data, not demo data

The widgets seed deterministic demo series in the constructor. The
app clears them (`series.clear()` + `add_series`) before the first
draw, so everything on screen is measured traffic.

## Build and run

```sh
bash -lc "cargo run -p xframe-demo --example monitor_network_monitor"
# quit with q, Escape, or window close
```

## Source

- C: `examples/monitor/network-monitor/main.cpp` in
  [lightgui](https://github.com/cnmcdee/lightgui)
- Rust: `crates/xframe-demo/examples/monitor_network_monitor/main.rs` in
  [lightgui_rust](https://github.com/cnmcdee/lightgui_rust)
- Python: `examples/monitor_network_monitor/main.py` in
  [lightgui_python](https://github.com/cnmcdee/lightgui_python)
