//! IndChandeMomentumOscillator — minimal complete XFrame example.
//!
//! Run it from the workspace root:
//!     cargo run -p xframe-demo --example IndChandeMomentumOscillator
//! It opens an 800x600 window showing one IndChandeMomentumOscillator widget (press Esc
//! or `q`, or close the window, to quit). The widget is the real
//! `xframe-widgets` implementation for this registry kind, created by
//! `xframe_widgets::create("IndChandeMomentumOscillator")` inside `xframe_demo::run_widget`
//! — the same code path the `xframe-demo` binary uses.

use std::process::ExitCode;

fn main() -> ExitCode {
    match xframe_demo::run_widget("IndChandeMomentumOscillator", false, None, None) {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("IndChandeMomentumOscillator example: {}", e);
            ExitCode::from(1)
        }
    }
}
