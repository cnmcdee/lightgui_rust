//! XArcGauge — minimal complete XFrame example.
//!
//! Run it from the workspace root:
//!     cargo run -p xframe-demo --example XArcGauge
//! It opens an 800x600 window showing one XArcGauge widget (press Esc
//! or `q`, or close the window, to quit). The widget is the real
//! `xframe-widgets` implementation for this registry kind, created by
//! `xframe_widgets::create("XArcGauge")` inside `xframe_demo::run_widget`
//! — the same code path the `xframe-demo` binary uses.
//!
//! The demo seeds 68%; a host app drives the value with
//! `MonitorWidget::set_value`.

use std::process::ExitCode;

fn main() -> ExitCode {
    match xframe_demo::run_widget("XArcGauge", false, None, None) {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("XArcGauge example: {}", e);
            ExitCode::from(1)
        }
    }
}
