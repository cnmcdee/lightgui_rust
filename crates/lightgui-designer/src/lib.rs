//! `lightgui-designer` — library half: pure, display-free logic.
//!
//! The GTK application itself lives in `main.rs` (binary). This library
//! holds what can be tested without an X display:
//! * `palette` — the embedded XFrame-only palette (`data/palette.json`:
//!   562 XFrame entries, 11 sections) and the widget registry
//!   (`data/registry.json`).
//! * `seam` — the layout → LightGUI seam converter: an XFrame layout
//!   text file becomes a `.fdj` project the designer opens. Identity
//!   mapping — the layout name IS the `.fdj` widget type — so every
//!   registry name maps; names outside the registry are reported
//!   unmapped, never forced.

pub mod palette;
pub mod seam;
