//! `lightgui-gen` — the LightGUI code generator.
//!
//! Transliteration of `src/generator.cpp` / `src/generator.h` (lightgui
//! f2effa0, step 4 of the unified XFrame-native canvas). Turns the
//! designed window (`Project` + widgets) into a compilable C++/XFrame
//! project: one `main.cpp`, a `CMakeLists.txt`, a `Makefile`, and a
//! `README.md`. No GTK, no `.ui` file.
//!
//! The generator keeps emitting C++ (it does not emit Rust); the
//! acceptance test is byte-identical output against the C++ generator's
//! fixtures (`tests/fixtures/`, regenerated from the C++ `gen_matrix`
//! harness).

mod gen;
mod ns_classes;

pub use gen::{generate_project, GenResult};
