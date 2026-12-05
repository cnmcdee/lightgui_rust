//! XTachometer — minimal complete XFrame example.
//!
//! Run it from the workspace root:
//!     cargo run -p xframe-demo --example XTachometer
//! It opens an 800x600 window showing one XTachometer widget (press Esc
//! or `q`, or close the window, to quit). The widget is the real
//! `xframe-widgets` implementation for this registry kind, created by
//! `xframe_widgets::create("XTachometer")` inside `xframe_demo::run_widget`
//! — the same code path the `xframe-demo` binary uses.
//!
//! The demo seeds 3200 RPM (max 8000, redline 80%, peak 6100);
//! a host app drives the value with `MonitorWidget::set_value`.

use std::process::ExitCode;

fn main() -> ExitCode {
    match xframe_demo::run_widget("XTachometer", false, None, None) {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("XTachometer example: {}", e);
            ExitCode::from(1)
        }
    }
}
