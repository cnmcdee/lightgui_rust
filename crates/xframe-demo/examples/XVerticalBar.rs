//! XVerticalBar — minimal complete XFrame example.
//!
//! Run it from the workspace root:
//!     cargo run -p xframe-demo --example XVerticalBar
//! It opens an 800x600 window showing one XVerticalBar widget (press Esc
//! or `q`, or close the window, to quit). The widget is the real
//! `xframe-widgets` implementation for this registry kind, created by
//! `xframe_widgets::create("XVerticalBar")` inside `xframe_demo::run_widget`
//! — the same code path the `xframe-demo` binary uses.
//!
//! The demo seeds 73 with an 88 peak-hold marker; a host app
//! drives the value with `MonitorWidget::set_value` (the peak
//! follows upward until `reset_peak`).

use std::process::ExitCode;

fn main() -> ExitCode {
    match xframe_demo::run_widget("XVerticalBar", false, None, None) {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("XVerticalBar example: {}", e);
            ExitCode::from(1)
        }
    }
}
