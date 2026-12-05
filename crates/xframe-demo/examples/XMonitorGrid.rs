//! XMonitorGrid — minimal complete XFrame example.
//!
//! Run it from the workspace root:
//!     cargo run -p xframe-demo --example XMonitorGrid
//! It opens an 800x600 window showing one XMonitorGrid widget (press Esc
//! or `q`, or close the window, to quit). The widget is the real
//! `xframe-widgets` implementation for this registry kind, created by
//! `xframe_widgets::create("XMonitorGrid")` inside `xframe_demo::run_widget`
//! — the same code path the `xframe-demo` binary uses.
//!
//! The widget polls its three targets (`sshd` process, `sshd`
//! systemd unit, TCP :22) when it is constructed; a host app
//! re-polls them all at once with `MonitorWidget::poll_all` on
//! one shared timer.

use std::process::ExitCode;

fn main() -> ExitCode {
    match xframe_demo::run_widget("XMonitorGrid", false, None, None) {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("XMonitorGrid example: {}", e);
            ExitCode::from(1)
        }
    }
}
