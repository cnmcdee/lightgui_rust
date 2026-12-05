//! XCoreGrid — minimal complete XFrame example.
//!
//! Run it from the workspace root:
//!     cargo run -p xframe-demo --example XCoreGrid
//! It opens an 800x600 window showing one XCoreGrid widget (press Esc
//! or `q`, or close the window, to quit). The widget is the real
//! `xframe-widgets` implementation for this registry kind, created by
//! `xframe_widgets::create("XCoreGrid")` inside `xframe_demo::run_widget`
//! — the same code path the `xframe-demo` binary uses.
//!
//! The demo seeds one mini history graph per CPU core; a host app
//! feeds live per-core samples with `MonitorWidget::push_samples`
//! on its own timer.

use std::process::ExitCode;

fn main() -> ExitCode {
    match xframe_demo::run_widget("XCoreGrid", false, None, None) {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("XCoreGrid example: {}", e);
            ExitCode::from(1)
        }
    }
}
