//! XMonitorButton — minimal complete XFrame example.
//!
//! Run it from the workspace root:
//!     cargo run -p xframe-demo --example XMonitorButton
//! It opens an 800x600 window showing one XMonitorButton widget (press Esc
//! or `q`, or close the window, to quit). The widget is the real
//! `xframe-widgets` implementation for this registry kind, created by
//! `xframe_widgets::create("XMonitorButton")` inside `xframe_demo::run_widget`
//! — the same code path the `xframe-demo` binary uses.
//!
//! The widget polls its target (the `sshd` process) when it is
//! constructed and glows green/red by the result; a host app
//! re-polls with `MonitorWidget::poll` / `update` on its timer,
//! and clicking the button re-polls immediately.

use std::process::ExitCode;

fn main() -> ExitCode {
    match xframe_demo::run_widget("XMonitorButton", false, None, None) {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("XMonitorButton example: {}", e);
            ExitCode::from(1)
        }
    }
}
