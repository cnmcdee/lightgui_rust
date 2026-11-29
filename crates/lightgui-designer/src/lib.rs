//! `lightgui-designer` — library half: pure, display-free logic.
//!
//! The GTK application itself lives in `main.rs` (binary). This library
//! holds what can be tested without an X display:
//! * `palette` — the embedded combined palette (`data/palette.json`:
//!   36 LightGUI + 547 XFrame entries, 11 sections) and the widget
//!   registry (`data/registry.json`).
//! * `seam` — the layout → LightGUI seam converter, a port of
//!   `widgets/tools/layout_to_lightgui.py` (lightgui eb0b5fc): an XFrame
//!   layout text file becomes a `.fdj` project the designer opens.

pub mod palette;
pub mod seam;
