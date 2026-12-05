//! XHistoryGraph — minimal complete XFrame example.
//!
//! Run it from the workspace root:
//!     cargo run -p xframe-demo --example XHistoryGraph
//! It opens an 800x600 window showing one XHistoryGraph widget (press Esc
//! or `q`, or close the window, to quit). The widget is the real
//! `xframe-widgets` implementation for this registry kind, created by
//! `xframe_widgets::create("XHistoryGraph")` inside `xframe_demo::run_widget`
//! — the same code path the `xframe-demo` binary uses.
//!
//! The demo seeds the widget with sample data (two series:
//! CPU % / Memory % over a 60 s window); a host app feeds live
//! samples with `MonitorWidget::push_samples` on its own timer.

use std::process::ExitCode;

fn main() -> ExitCode {
    match xframe_demo::run_widget("XHistoryGraph", false, None, None) {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("XHistoryGraph example: {}", e);
            ExitCode::from(1)
        }
    }
}
