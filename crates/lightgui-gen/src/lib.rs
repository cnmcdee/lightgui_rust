//! `lightgui-gen` — the LightGUI code generator.
//!
//! Port of `src/generator.cpp` / `src/generator.h` (lightgui eb0b5fc).
//! Turns the designed window (`Project` + widgets) into a compilable
//! C++/GTK project. The output is ALL CODE — no `.ui` file — and every
//! widget is a STANDALONE CLASS in its own `.h`/`.cpp` pair, mirroring
//! the Python generator's boilerplate: the class creates and configures
//! its widget in its constructor and carries the same nine mouse-event
//! stub handlers (buttonPress1-3, dblbuttonPress1-3, buttonRelease1-3)
//! plus a `util_error_print` helper.
//!
//! The generator keeps emitting C++/GTK (it does not emit Rust); the
//! acceptance test is byte-identical output against the C++ generator's
//! fixtures (`tests/fixtures/`, from `tests/out/`).

mod chart_template;
mod cmake;
mod gen;

pub use chart_template::chart_methods;
pub use cmake::cmake_lists_text;
pub use gen::{generate_project, GenResult};
