//! XTempHistory — minimal complete XFrame example.
//!
//! Run it from the workspace root:
//!     cargo run -p xframe-demo --example XTempHistory
//! It opens an 800x600 window showing one XTempHistory widget (press Esc
//! or `q`, or close the window, to quit). The widget is the real
//! `xframe-widgets` implementation for this registry kind, created by
//! `xframe_widgets::create("XTempHistory")` inside `xframe_demo::run_widget`
//! — the same code path the `xframe-demo` binary uses.
//!
//! The demo seeds a temperature series with an 80 °C threshold
//! line; a host app feeds live readings with
//! `MonitorWidget::push_value` (over-threshold readings colour red).

use std::process::ExitCode;

fn main() -> ExitCode {
    match xframe_demo::run_widget("XTempHistory", false, None, None) {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("XTempHistory example: {}", e);
            ExitCode::from(1)
        }
    }
}
