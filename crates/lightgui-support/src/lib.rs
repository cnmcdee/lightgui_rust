//! LightGUI support modules — port of the non-debugger support sources
//! from lightgui (`eb0b5fc`):
//!
//! * `theme` — code-view color themes + C++ tokenizer (`src/theme.cpp`)
//! * `preferences` — global font settings (`src/preferences.cpp`)
//! * `codeview` — code view widget + fold scanner (`src/codeview.cpp`)
//! * `cmake` — CMakeLists.txt emitter + configure/build runner
//!   (`src/cmake_build.cpp`)
//!
//! The GTK-dependent parts need `gtk::init()` (and a display, e.g.
//! under `xvfb-run`) before use; the pure parts (tokenizer, fold
//! scanner, settings parsing, CMakeLists text) do not.

pub mod cmake;
pub mod codeview;
pub mod preferences;
pub mod theme;

pub use cmake::{
    cmake_build_project, cmake_exe_path, cmake_lists_text, cmake_project_exists, cmake_shell_quote,
    CMakeBuildResult, CMakeSettings,
};
pub use codeview::{
    codeview_find_regions, codeview_line_hidden, codeview_split_lines, codeview_visible_lines,
    CodeView, CodeViewInspectState, FoldRegion,
};
pub use preferences::{
    preferences_applied_font, preferences_apply, preferences_apply_to_text_view,
    preferences_current, preferences_open, FontSettings,
};
pub use theme::{
    theme_current, theme_highlight_buffer, theme_picker_open, theme_set_current, theme_tokenize,
    CodeTheme, HlSpan,
};
