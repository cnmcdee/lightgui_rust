//! The `Widget` trait and the TEMPORARY stub implementation.
//!
//! # SEAM — read before replacing
//! The real widget implementations (547 hand-drawn X11 widgets, ported
//! from `widgets/components/*.h`) live in the `xframe-widgets` crate,
//! which the sibling agent is porting. This module exists only so that
//! `xframe-demo`, `xframe-palette` and `xframe-layout` do not block on it.
//!
//! The trait mirrors the C++ `IWidget` interface
//! (`widgets/common/registry.h`): `draw`, `set_bounds`, `contains`,
//! `on_button_press`, `on_button_release`, `on_motion`, `on_key`.
//! When `xframe-widgets` lands, the swap is mechanical:
//!   1. add `xframe-widgets` as a dependency of the binary crates,
//!   2. change `create_widget` below to call
//!      `xframe_widgets::create_widget(...)`,
//!   3. delete `StubWidget` (keep the trait — it should move into
//!      `xframe-widgets` unchanged).
//!
//! Until then `create_widget` returns a `StubWidget`: a labelled,
//! family-accented placeholder box that responds visibly to hover,
//! press, focus and keys, so the demo harness, palette, layout and
//! test runner can all be exercised end-to-end. The runner's results
//! therefore measure the HARNESS (launch/draw/respond/exit), not
//! pixel-parity with the C++ widgets — see the runner's README notes
//! and report them that way. `GtkInvisible` draws nothing, matching
//! the C++ CHECKDRAW BLANK-EXPECTED case.

use crate::registry::WidgetMeta;
use crate::style::{Style, StyleManager};
use crate::x11::DrawCtx;

pub const KEY_TAB: u32 = 0xff09;
pub const KEY_ESCAPE: u32 = 0xff1b;

/// Mirrors C++ `IWidget`. Event methods return `true` when the event
/// was handled (the caller then redraws), like the C++ `bool` returns.
pub trait Widget {
    fn name(&self) -> &str;
    fn set_bounds(&mut self, x: i16, y: i16, w: u16, h: u16);
    fn bounds(&self) -> (i16, i16, u16, u16);
    fn contains(&self, x: i16, y: i16) -> bool {
        let (bx, by, bw, bh) = self.bounds();
        x >= bx && x < bx + bw as i16 && y >= by && y < by + bh as i16
    }
    fn set_visible(&mut self, visible: bool);
    fn visible(&self) -> bool;
    fn set_enabled(&mut self, enabled: bool);
    fn enabled(&self) -> bool;
    fn set_text(&mut self, text: String);
    fn text(&self) -> &str;
    fn draw(&mut self, ctx: &mut DrawCtx);
    fn on_button_press(&mut self, x: i16, y: i16, button: u8) -> bool;
    fn on_button_release(&mut self, x: i16, y: i16, button: u8) -> bool;
    fn on_motion(&mut self, x: i16, y: i16) -> bool;
    fn on_key(&mut self, keysym: u32, text: &str) -> bool;
}

/// Placeholder widget: a labelled box in the active style, with a
/// family-colour accent stripe and visible hover/pressed/focus states.
pub struct StubWidget {
    meta: &'static WidgetMeta,
    style: Style,
    x: i16,
    y: i16,
    w: u16,
    h: u16,
    visible: bool,
    enabled: bool,
    hovered: bool,
    pressed: bool,
    focused: bool,
    text: String,
}

impl StubWidget {
    pub fn new(meta: &'static WidgetMeta, style: Style, x: i16, y: i16, w: u16, h: u16) -> Self {
        StubWidget {
            meta,
            style,
            x,
            y,
            w,
            h,
            visible: true,
            enabled: true,
            hovered: false,
            pressed: false,
            focused: false,
            text: meta.name.to_string(),
        }
    }

    fn draw_label(&self, ctx: &mut DrawCtx, accent: (u8, u8, u8)) {
        let (x, y, w, h) = (self.x, self.y, self.w, self.h);
        let mut fill = self.style.fill;
        if self.pressed {
            fill = fill.darken(0.25);
        } else if self.hovered {
            fill = fill.lighten(0.30);
        }
        ctx.fill_rect(x, y, w, h, fill.r, fill.g, fill.b);
        // Family accent stripe across the top.
        let stripe = if h >= 12 { 5 } else { 2 };
        ctx.fill_rect(x, y, w, stripe, accent.0, accent.1, accent.2);
        ctx.draw_rect(
            x,
            y,
            w,
            h,
            self.style.outline.r,
            self.style.outline.g,
            self.style.outline.b,
        );
        if self.hovered {
            // 2px accent border: the fill lightening alone moves
            // luminance by only ~9, below the test runner's >30
            // hover threshold; the border moves it by ~50.
            ctx.draw_rect(x, y, w, h, accent.0, accent.1, accent.2);
            if w > 4 && h > 4 {
                ctx.draw_rect(x + 1, y + 1, w - 2, h - 2, accent.0, accent.1, accent.2);
            }
        }
        // Name, centred; truncate with ".." when too wide.
        let (asc, desc) = ctx.x.font_ascent_descent(ctx.font);
        let mut name = self.text.clone();
        if ctx.text_width(&name) > (w as i32 - 8) {
            // Shrink until name + ".." fits; each iteration pops one char,
            // so this always terminates.
            while name.len() > 1 && ctx.text_width(&format!("{}..", name)) > (w as i32 - 8) {
                name.pop();
            }
            name.push_str("..");
        }
        let tw = ctx.text_width(&name);
        let tx = x + ((w as i32 - tw) / 2).max(0) as i16;
        let mid_y = y + (h as i16) / 2 + (asc - desc) / 2;
        let t = self.style.text;
        ctx.draw_text(tx, mid_y, &name, t.r, t.g, t.b);
        // Second line: family + size, when there is room.
        if h >= 48 {
            let sub = format!("{}  {}x{}", self.meta.family, w, h);
            let sw = ctx.text_width(&sub);
            let sx = x + ((w as i32 - sw) / 2).max(0) as i16;
            ctx.draw_text(sx, mid_y + asc + 4, &sub, t.r, t.g, t.b);
        }
        // Focus: four corner ticks in the section accent colour.
        if self.focused {
            let c = 8i16;
            let (ax, ay) = (x, y);
            let (bx, by) = (x + w as i16 - 1, y + h as i16 - 1);
            for (cx, cy, dx, dy) in [
                (ax, ay, 1i16, 1i16),
                (bx, ay, -1, 1),
                (ax, by, 1, -1),
                (bx, by, -1, -1),
            ] {
                ctx.draw_line(cx, cy, cx + dx * c, cy, accent.0, accent.1, accent.2);
                ctx.draw_line(cx, cy, cx, cy + dy * c, accent.0, accent.1, accent.2);
            }
        }
    }
}

impl Widget for StubWidget {
    fn name(&self) -> &str {
        self.meta.name
    }
    fn set_bounds(&mut self, x: i16, y: i16, w: u16, h: u16) {
        self.x = x;
        self.y = y;
        self.w = w;
        self.h = h;
    }
    fn bounds(&self) -> (i16, i16, u16, u16) {
        (self.x, self.y, self.w, self.h)
    }
    fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
    }
    fn visible(&self) -> bool {
        self.visible
    }
    fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }
    fn enabled(&self) -> bool {
        self.enabled
    }
    fn set_text(&mut self, text: String) {
        self.text = text;
    }
    fn text(&self) -> &str {
        &self.text
    }
    fn draw(&mut self, ctx: &mut DrawCtx) {
        if !self.visible {
            return;
        }
        // GtkInvisible is blank by design (C++ CHECKDRAW BLANK-EXPECTED).
        if self.meta.name == "GtkInvisible" {
            return;
        }
        let accent = self.meta.section_color();
        self.draw_label(ctx, accent);
    }
    fn on_button_press(&mut self, x: i16, y: i16, _button: u8) -> bool {
        if !self.visible || !self.enabled || !self.contains(x, y) {
            return false;
        }
        self.pressed = true;
        self.focused = true;
        true
    }
    fn on_button_release(&mut self, x: i16, y: i16, _button: u8) -> bool {
        if self.pressed {
            self.pressed = false;
            // Release inside the widget counts as a click; release
            // outside still clears the pressed state.
            let _ = (x, y);
            return true;
        }
        false
    }
    fn on_motion(&mut self, x: i16, y: i16) -> bool {
        if !self.visible || !self.enabled {
            return false;
        }
        let inside = self.contains(x, y);
        let changed = inside != self.hovered;
        self.hovered = inside;
        changed || inside
    }
    fn on_key(&mut self, keysym: u32, text: &str) -> bool {
        if !self.visible || !self.enabled {
            return false;
        }
        // Any printable key or Tab gives the widget focus feedback.
        if keysym == KEY_TAB || !text.is_empty() {
            self.focused = true;
            return true;
        }
        false
    }
}

/// Factory with the C++ `lg::create_widget` signature (minus the X11
/// plumbing, which the caller owns). STUB: returns `StubWidget` until
/// `xframe-widgets` lands — see the module docs.
pub fn create_widget(
    meta: &'static WidgetMeta,
    styles: &StyleManager,
    x: i16,
    y: i16,
    w: u16,
    h: u16,
) -> Box<dyn Widget> {
    Box::new(StubWidget::new(meta, styles.active().clone(), x, y, w, h))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::by_name;
    use crate::style::StyleManager;

    #[test]
    fn stub_factory_and_events() {
        let styles = StyleManager::new();
        let meta = by_name("GtkButton").unwrap();
        let mut w = create_widget(meta, &styles, 40, 40, 340, 200);
        assert_eq!(w.name(), "GtkButton");
        assert_eq!(w.bounds(), (40, 40, 340, 200));
        assert!(w.contains(50, 50));
        assert!(!w.contains(10, 10));
        assert!(!w.on_motion(10, 10));
        assert!(w.on_motion(50, 50));
        assert!(w.on_button_press(50, 50, 1));
        assert!(w.on_button_release(50, 50, 1));
        assert!(!w.on_button_release(50, 50, 1));
        assert!(w.on_key(KEY_TAB, ""));
        assert!(w.on_key(b'a' as u32, "a"));
        w.set_bounds(0, 0, 100, 30);
        assert_eq!(w.bounds(), (0, 0, 100, 30));
        w.set_visible(false);
        assert!(!w.visible());
        assert!(!w.on_button_press(50, 50, 1));
        w.set_visible(true);
        w.set_text("OK".to_string());
        assert_eq!(w.text(), "OK");
    }

    #[test]
    fn invisible_is_blank_by_design() {
        // Behavioural contract only: the stub draws nothing for
        // GtkInvisible; pixel-level proof is the layout CHECKDRAW test.
        let styles = StyleManager::new();
        let meta = by_name("GtkInvisible").unwrap();
        let w = create_widget(meta, &styles, 40, 40, 340, 200);
        assert_eq!(w.name(), "GtkInvisible");
    }
}
