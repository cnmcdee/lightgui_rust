//! XNetGraph — minimal complete XFrame example.
//!
//! Run it from the workspace root:
//!     cargo run -p xframe-demo --example XNetGraph
//! It opens an 800x600 window showing one XNetGraph widget (press Esc
//! or `q`, or close the window, to quit). The widget is the real
//! `xframe-widgets` implementation for this registry kind, created by
//! `xframe_widgets::create("XNetGraph")` inside `xframe_demo::run_widget`
//! — the same code path the `xframe-demo` binary uses.
//!
//! The demo seeds down/up series (KB/s) plus byte totals; a host
//! app feeds live rates with `MonitorWidget::push_samples` and
//! updates `totals` as bytes flow.

use std::process::ExitCode;

fn main() -> ExitCode {
    match xframe_demo::run_widget("XNetGraph", false, None, None) {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("XNetGraph example: {}", e);
            ExitCode::from(1)
        }
    }
}
