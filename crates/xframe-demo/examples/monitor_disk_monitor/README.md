# Disk Monitor — Rust (XFrame)

A live disk monitor in one 1024x768 window: per-mount usage bars,
a Used / Free stack bar for the largest mount, and a read/write
throughput history graph. All data is live — `/proc/mounts` +
`statvfs` for usage, `/proc/diskstats` (sectors differenced once a
second) for MB/s. Refreshes every second; Esc / `q` / window-close
quits.

## Widgets used

| Widget | Role |
| --- | --- |
| XUsageBar (`MonitorWidget`, kind `UsageBar`) | One per disk mount: usage % with total size |
| XStackBar (kind `StackBar`) | Largest mount split into Used / Free (GiB) |
| XHistoryGraph (kind `HistoryGraph`) | Read MB/s + Write MB/s history, 60 s window |

Seeded demo series/segments are cleared on construction
(`series.clear()`, `set_segments(...)`) so only live data is shown.

**Why no XSysBox:** it has no clear-history API and its
constructor seeds 60 demo samples, so it cannot show live disk data
without the seeded demo leaking into the history.

## Build & run

```sh
bash -lc "cargo run -p xframe-demo --example monitor_disk_monitor"
```

## Screenshot

![Disk Monitor (Rust)](screenshot.png)

## Source

- App: `crates/xframe-demo/examples/monitor_disk_monitor/main.rs`
- Repo: https://github.com/cnmcdee/lightgui_rust
- C port: `examples/monitor/disk-monitor/main.cpp`
  in https://github.com/cnmcdee/lightgui
- Python port: `examples/monitor_disk_monitor/main.py`
  in https://github.com/cnmcdee/lightgui_python
