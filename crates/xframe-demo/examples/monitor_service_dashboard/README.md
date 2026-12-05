# Service Dashboard — monitor app (Rust)

A service/port dashboard in one window (1024×768): a single
`MonitorWidget` (`XMonitorGrid`) of illuminator buttons for the
services that actually run on this host (hot_dallas). Each button
polls its live check every 2 seconds and glows green when up, red
when down, dim when unknown. Click a button to re-check it now.

## What it monitors

| Button | Kind | Check |
| --- | --- | --- |
| SSH :22 | Port | TCP connect to localhost:22 |
| HTTP :80 | Port | TCP connect to localhost:80 (nginx) |
| HTTPS :443 | Port | TCP connect to localhost:443 (nginx) |
| NPM admin :81 | Port | TCP connect to localhost:81 |
| ThinkMelt :2368 | Port | TCP connect to localhost:2368 |
| Ghost :5000 | Port | TCP connect to localhost:5000 |
| lightgui.com :5009 | Port | TCP connect to localhost:5009 |
| Traffic stats :7888 | Port | TCP connect to localhost:7888 (GoAccess) |
| dockerd | Process | `/proc/<pid>/comm` == `dockerd` |
| containerd | Process | `/proc/<pid>/comm` == `containerd` |
| docker.service | Unit | `systemctl is-active docker.service` == `active` |
| ssh.service | Unit | `systemctl is-active ssh.service` == `active` |

No mock or static data: every cell is a live `MonitorButtonState`
check (`poll_all()` on a 2 s timer).

## Widgets used

- `XMonitorGrid` (`MonitorWidget`) — the panel; one shared
  `poll_all()` timer.
- `XMonitorButton` (`MonitorButtonState`) — one cell per service
  (kinds `TcpPort` / `Process` / `Unit`).

## Build and run

```sh
# from the lightgui_rust checkout
cargo run -p xframe-demo --example monitor_service_dashboard
```

Close the window (or press Esc / `q`) to quit.

## Source

- Rust: `crates/xframe-demo/examples/monitor_service_dashboard/main.rs`
  in [lightgui_rust](https://github.com/cnmcdee/lightgui_rust)
- C++: `examples/monitor/service-dashboard/main.cpp` in
  [lightgui](https://github.com/cnmcdee/lightgui)
- Python: `examples/monitor_service_dashboard/main.py` in
  [lightgui_python](https://github.com/cnmcdee/lightgui_python)
