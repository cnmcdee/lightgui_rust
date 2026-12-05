//! XStackBar — minimal complete XFrame example.
//!
//! Run it from the workspace root:
//!     cargo run -p xframe-demo --example XStackBar
//! It opens an 800x600 window showing one XStackBar widget (press Esc
//! or `q`, or close the window, to quit). The widget is the real
//! `xframe-widgets` implementation for this registry kind, created by
//! `xframe_widgets::create("XStackBar")` inside `xframe_demo::run_widget`
//! — the same code path the `xframe-demo` binary uses.
//!
//! The demo seeds used/cached/buffers/free segments; a host app
//! replaces them with `MonitorWidget::set_segments`.

use std::process::ExitCode;

fn main() -> ExitCode {
    match xframe_demo::run_widget("XStackBar", false, None, None) {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("XStackBar example: {}", e);
            ExitCode::from(1)
        }
    }
}
