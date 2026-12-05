# Process Manager — monitor (Rust)

A btop-style process manager in one 1024x768 window, built only from
LightGUI XFrame widgets: `XProcessList` (live `/proc` table, sortable
columns, click a row to select it), `GtkEntry` (filter by name or pid),
and three `GtkButton`s — **Terminate**, **Kill**, **Refresh**.

## What it shows

- **Processes** — pid, program, CPU% and memory for the live
  processes on this machine (top 12 by CPU), refreshed every 2 seconds.
  Click a column header to sort by it (click again to reverse); click a
  body row to select it (highlighted).
- **Filter** — type a name or pid substring; the list re-scans `/proc`
  and shows only matching rows.
- **Terminate** — sends `SIGTERM` to the selected process.
- **Kill** — sends `SIGKILL` to the selected process.
- **Refresh** — re-scans `/proc` immediately.

Safety: Terminate/Kill act on the selected row's pid only, and refuse
pid ≤ 1 and the manager's own pid.

## Build and run

```sh
cargo run -p xframe-demo --example monitor_process_manager
# Esc or close the window to quit
```

## Source

- App: `crates/xframe-demo/examples/monitor_process_manager.rs` in
  [lightgui_rust](https://github.com/cnmcdee/lightgui_rust)
- Widgets: `XProcessList` (`MonitorWidget`), `GtkButton`
  (`ButtonWidget`), `GtkEntry` (`EntryWidget`) — this app adds a
  name/pid filter to `MonitorWidget` (additive only; the widget demo
  and `XMonitorGrid` behaviour are unchanged)

The same app exists in
[C](https://github.com/cnmcdee/lightgui) and
[Python](https://github.com/cnmcdee/lightgui_python) — see the
[walkthrough](https://www.lightgui.com/monitor-process-manager/).
