//! IndRangeExpansionIndex — minimal complete XFrame example.
//!
//! Run it from the workspace root:
//!     cargo run -p xframe-demo --example IndRangeExpansionIndex
//! It opens an 800x600 window showing one IndRangeExpansionIndex widget (press Esc
//! or `q`, or close the window, to quit). The widget is the real
//! `xframe-widgets` implementation for this registry kind, created by
//! `xframe_widgets::create("IndRangeExpansionIndex")` inside `xframe_demo::run_widget`
//! — the same code path the `xframe-demo` binary uses.

use std::process::ExitCode;

fn main() -> ExitCode {
    match xframe_demo::run_widget("IndRangeExpansionIndex", false, None, None) {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("IndRangeExpansionIndex example: {}", e);
            ExitCode::from(1)
        }
    }
}
