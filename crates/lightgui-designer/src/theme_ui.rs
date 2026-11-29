//! Apply the UI theme (lightgui-support `CodeTheme`) to the designer:
//! the code view's colours/highlighting and the canvas background.
//!
//! The theme is the one saved in `~/.config/lightgui/theme.conf` and
//! edited from View -> Color Theme (the picker in lightgui-support).
//! The canvas follows the theme only when the project has no window
//! background of its own; a project background always wins (mirrors the
//! C++ `apply_canvas_background()` in src/main.cpp).

use crate::codeview::apply_code_theme;
use crate::state::Shared;
use gtk::prelude::*;
use lightgui_support::theme::CodeTheme;

/// Apply `theme` to the open code view (if any) and the canvas.
pub fn apply_theme(app: &Shared, theme: &CodeTheme) {
    apply_code_theme(app);
    apply_theme_to_canvas(app, theme);
}

/// Recolour the canvas background from `theme`, unless the project has
/// its own window background (which wins).
pub fn apply_theme_to_canvas(app: &Shared, theme: &CodeTheme) {
    let (bg, css) = {
        let a = app.borrow();
        let bg = if a.project.background.is_empty() {
            theme.background.clone()
        } else {
            a.project.background.clone()
        };
        (bg, a.canvas_css.clone())
    };
    let _ = css.load_from_data(format!("* {{ background: {bg}; }}").as_bytes());
}
