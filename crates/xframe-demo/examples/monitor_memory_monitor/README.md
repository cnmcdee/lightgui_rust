# Memory Monitor — Rust

A btop-style memory monitor in one 1024x768 window, built from the new
XFrame monitor widgets (Stage 2 of the btop-widget project). All data is
live from `/proc/meminfo`, refreshed every 500 ms.

## What it shows

- **XSysBox "MEMORY"** — big used-% number, mini history graph, usage bar
- **XDonutGauge "Memory used" / "Swap used"** — ring gauges (swap is 0%
  on machines with no swap configured)
- **XStackBar** — used / cached / buffers / free in GiB, with legend;
  the header carries the live available figure
- **XHistoryGraph** — used % and cached % over the last 60 seconds
- **XUsageBar x3** — Memory used, Cached, Swap used

"Used" follows the `free` convention: total − free − buffers − cached.

## Build and run

```sh
cargo run -p xframe-demo --example monitor_memory_monitor
```

Quit with `q`, `Esc`, or the window close button.

## Widgets used

XSysBox, XDonutGauge, XStackBar, XHistoryGraph, XUsageBar — all from the
LightGUI registry (562 widgets: 547 + 15 monitor widgets), driven through
`MonitorWidget` (`set_value` / `push_value` / `push_sample` /
`set_segments`).
