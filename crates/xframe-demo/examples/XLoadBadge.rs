//! XLoadBadge — minimal complete XFrame example.
//!
//! Run it from the workspace root:
//!     cargo run -p xframe-demo --example XLoadBadge
//! It opens an 800x600 window showing one XLoadBadge widget (press Esc
//! or `q`, or close the window, to quit). The widget is the real
//! `xframe-widgets` implementation for this registry kind, created by
//! `xframe_widgets::create("XLoadBadge")` inside `xframe_demo::run_widget`
//! — the same code path the `xframe-demo` binary uses.
//!
//! The widget reads live load averages + uptime from
//! `/proc/loadavg` and `/proc/uptime` when it is constructed.

use std::process::ExitCode;

fn main() -> ExitCode {
    match xframe_demo::run_widget("XLoadBadge", false, None, None) {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("XLoadBadge example: {}", e);
            ExitCode::from(1)
        }
    }
}
