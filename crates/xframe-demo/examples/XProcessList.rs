//! XProcessList — minimal complete XFrame example.
//!
//! Run it from the workspace root:
//!     cargo run -p xframe-demo --example XProcessList
//! It opens an 800x600 window showing one XProcessList widget (press Esc
//! or `q`, or close the window, to quit). The widget is the real
//! `xframe-widgets` implementation for this registry kind, created by
//! `xframe_widgets::create("XProcessList")` inside `xframe_demo::run_widget`
//! — the same code path the `xframe-demo` binary uses.
//!
//! The widget reads the live process table from `/proc` when it
//! is constructed (`refresh_processes`); click a column header to
//! sort, click a row to select it.

use std::process::ExitCode;

fn main() -> ExitCode {
    match xframe_demo::run_widget("XProcessList", false, None, None) {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("XProcessList example: {}", e);
            ExitCode::from(1)
        }
    }
}
