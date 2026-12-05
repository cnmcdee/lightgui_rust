//! XSysBox — minimal complete XFrame example.
//!
//! Run it from the workspace root:
//!     cargo run -p xframe-demo --example XSysBox
//! It opens an 800x600 window showing one XSysBox widget (press Esc
//! or `q`, or close the window, to quit). The widget is the real
//! `xframe-widgets` implementation for this registry kind, created by
//! `xframe_widgets::create("XSysBox")` inside `xframe_demo::run_widget`
//! — the same code path the `xframe-demo` binary uses.
//!
//! The demo seeds a CPU box (62%, history + usage bar); a host
//! app feeds live samples with `MonitorWidget::push_value` and
//! sets the value with `set_value`.

use std::process::ExitCode;

fn main() -> ExitCode {
    match xframe_demo::run_widget("XSysBox", false, None, None) {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("XSysBox example: {}", e);
            ExitCode::from(1)
        }
    }
}
