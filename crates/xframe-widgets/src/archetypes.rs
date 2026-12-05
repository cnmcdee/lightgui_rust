//! The 12 archetype widget implementations.
//!
//! Every one of the 562 widgets in `data/registry.json` is built from
//! one of these archetypes (plus `XGraph` in `graph.rs`,
//! `XSpreadsheet` in `spreadsheet.rs`, and the monitor widgets in
//! `monitor.rs` for the outliers). An
//! archetype is a state machine: bounds, visible/enabled/focused/
//! pressed/hover, value/min/max, on_click, and the draw / button-press /
//! release / motion / key handlers, following the C++ semantics surveyed
//! in `widgets/common/` (see `widget.rs` for the shared helpers).

use xframe_core::draw::{draw_checkmark, draw_polished, draw_text_at, draw_text_at_cap, draw_text_centered, draw_text_centered_cap, draw_text_left, draw_text_right_cap, draw_triangle_down, draw_triangle_left, draw_triangle_right, draw_triangle_up, text_width, text_width_cap};
use xframe_core::{DrawTarget, Srgb, Style, StyleManager};

use crate::graph::{SeriesKind, XGraph};
use crate::icons::load_icon;
use crate::state::{button, Key, Rect, WidgetState};
use crate::widget::{button_press, button_release_click, draw_button_body, key_activates, resolve_style, Archetype, Widget};

/// The single `Widget` impl for an archetype struct: the boilerplate
/// (name / archetype / kind / state / bounds / click_count / on_click)
/// plus the archetype-specific methods passed in `$extra`.
macro_rules! archetype_impl {
    ($ty:ty, $arch:expr, $($extra:tt)*) => {
        impl Widget for $ty {
            fn name(&self) -> &str {
                &self.state.name
            }
            fn archetype(&self) -> Archetype {
                $arch
            }
            fn kind(&self) -> &str {
                &self.kind
            }
            fn state(&self) -> &WidgetState {
                &self.state
            }
            fn state_mut(&mut self) -> &mut WidgetState {
                &mut self.state
            }
            fn set_bounds(&mut self, x: i32, y: i32, w: i32, h: i32) {
                self.state.bounds = Rect::new(x, y, w, h);
                self.sync_bounds();
            }
            fn click_count(&self) -> u32 {
                self.click_count
            }
            fn on_click(&mut self) {
                self.click_count += 1;
                if let Some(cb) = self.on_click_cb.as_mut() {
                    cb();
                }
            }
            $($extra)*
        }
    };
}

fn new_state(name: &str, x: i32, y: i32, w: i32, h: i32) -> WidgetState {
    WidgetState::new(name, x, y, w, h)
}

// ---------------------------------------------------------------- Button

/// GtkButton semantics (surveyed from the C++): press sets pressed +
/// focused (button 1, inside, enabled); release clears pressed and
/// fires on_click if still inside; Return/space fires on_click when
/// focused + enabled; draw is polished + centred text, disabled text
/// grey, pressed swaps fill/outline, focused draws an inner rect.
pub struct ButtonWidget {
    pub state: WidgetState,
    pub kind: String,
    pub click_count: u32,
    pub on_click_cb: Option<Box<dyn FnMut()>>,
    /// Disabled text colour (was hardcoded (140,140,140) in `draw_button_body`).
    pub disabled_text_color: Srgb,
    /// Latched/on state (C++ `InstEmergencyStop` / `InstPushButton` `set_on`).
    pub on: bool,
    /// Colour picker style (0 = Standard, 1 = Extended, 2 = System, 3 = Custom).
    pub style_val: i32,
    /// Colour picker default / "none" colours (C++ `GtkColorButton`).
    pub default_color: Srgb,
    pub none_color: Srgb,
    /// Default button (draws an extra outer ring, C++ `default_`).
    pub default_button: bool,
    /// Cancel button (Esc closes the dialog; no visual effect).
    pub cancel: bool,
    /// Dialog result (Lazarus ModalResult; set by Kind).
    pub modal_result: i32,
    /// Button kind (0=None, 1=OK, 2=Cancel, 3=Yes, 4=No, 5=Close,
    /// 6=Help, 7=Retry, 8=Ignore, 9=Abort).
    pub kind_val: i32,
    /// Glyph/text layout (0=Left, 1=Right, 2=Top, 3=Bottom; no visual
    /// effect until glyph support exists).
    pub layout: i32,
    /// MenuButton popup direction (C++ `GtkMenuButton::direction_`,
    /// kArrowValues: 0=Up 1=Down 2=Left 3=Right 4=None; default Down).
    pub direction: i32,
}

impl ButtonWidget {
    pub fn new(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> ButtonWidget {
        ButtonWidget {
            state: new_state(name, x, y, w, h),
            kind: kind.to_string(),
            click_count: 0,
            on_click_cb: None,
            disabled_text_color: Srgb::new(140, 140, 140),
            on: false,
            style_val: 0,
            default_color: Srgb::new(255, 255, 255),
            none_color: Srgb::new(0, 0, 0),
            direction: 1,
            default_button: false,
            cancel: false,
            modal_result: 0,
            kind_val: 0,
            layout: 0,
        }
    }

    /// Disabled text colour (default (140,140,140), as before).
    pub fn get_disabled_text_color(&self) -> Srgb {
        self.disabled_text_color
    }
    pub fn set_disabled_text_color(&mut self, c: Srgb) {
        self.disabled_text_color = c;
    }
    /// Latched/on state (default off, as in C++ `latched_ = false`).
    pub fn get_on(&self) -> bool {
        self.on
    }
    pub fn set_on(&mut self, on: bool) {
        self.on = on;
    }
    pub fn get_default(&self) -> bool {
        self.default_button
    }
    pub fn set_default(&mut self, v: bool) {
        self.default_button = v;
    }
    pub fn get_cancel(&self) -> bool {
        self.cancel
    }
    pub fn set_cancel(&mut self, v: bool) {
        self.cancel = v;
    }
    pub fn get_modal_result(&self) -> i32 {
        self.modal_result
    }
    pub fn set_modal_result(&mut self, v: i32) {
        self.modal_result = v;
    }
    pub fn get_kind(&self) -> i32 {
        self.kind_val
    }
    pub fn set_kind(&mut self, v: i32) {
        self.kind_val = v;
        const TEXTS: [&str; 10] = ["", "OK", "Cancel", "Yes", "No", "Close", "Help", "Retry", "Ignore", "Abort"];
        const RESULTS: [i32; 10] = [0, 1, 2, 6, 7, 8, 9, 4, 5, 3];
        if (1..=9).contains(&v) {
            self.state.text = TEXTS[v as usize].to_string();
            self.modal_result = RESULTS[v as usize];
        }
    }
    pub fn get_layout(&self) -> i32 {
        self.layout
    }
    pub fn set_layout(&mut self, v: i32) {
        self.layout = v;
    }
    pub fn get_style(&self) -> i32 {
        self.style_val
    }
    pub fn set_style(&mut self, v: i32) {
        self.style_val = v;
    }
    pub fn get_default_color(&self) -> Srgb {
        self.default_color
    }
    pub fn set_default_color(&mut self, c: Srgb) {
        self.default_color = c;
    }
    pub fn get_none_color(&self) -> Srgb {
        self.none_color
    }
    pub fn set_none_color(&mut self, c: Srgb) {
        self.none_color = c;
    }
    /// MenuButton direction (0=Up 1=Down 2=Left 3=Right 4=None).
    pub fn get_direction(&self) -> i32 {
        self.direction
    }
    pub fn set_direction(&mut self, d: i32) {
        self.direction = d.clamp(0, 4);
    }
    pub fn new_widget(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> ButtonWidget {
        ButtonWidget::new(name, kind, x, y, w, h)
    }
}

archetype_impl!(ButtonWidget, Archetype::Button,
    // Phase 4: "on" sets the latched state (stored; the Rust Button
    // draw shows no latched visual). Button colours have no Rust field
    // (the draw is style-driven) and stay model-only.
    fn set_named_bool(&mut self, name: &str, v: bool) -> bool {
        match name {
            "on" => {
                self.on = v;
                true
            }
            _ => false,
        }
    }
    fn set_direction(&mut self, d: i32) {
        self.direction = d.clamp(0, 4);
    }
    fn set_default(&mut self, v: bool) {
        self.default_button = v;
    }
    fn set_cancel(&mut self, v: bool) {
        self.cancel = v;
    }
    fn set_modal_result(&mut self, v: i32) {
        self.modal_result = v;
    }
    fn set_kind(&mut self, v: i32) {
        self.set_kind(v);
    }
    fn set_layout(&mut self, v: i32) {
        self.layout = v;
    }
    fn set_style(&mut self, v: i32) {
        self.set_style(v);
    }
    fn set_default_color_rgb(&mut self, r: u8, g: u8, b: u8) {
        self.set_default_color(Srgb::new(r as i32, g as i32, b as i32));
    }
    fn set_none_color_rgb(&mut self, r: u8, g: u8, b: u8) {
        self.set_none_color(Srgb::new(r as i32, g as i32, b as i32));
    }
    fn draw(&self, target: &mut dyn DrawTarget, styles: &mut StyleManager) {
        if !self.state.visible {
            return;
        }
        let style = resolve_style(styles, &self.state.style_name);
        draw_button_body(target, &style, &self.state, self.disabled_text_color.to_pixel());
        if self.default_button {
            let b = self.state.bounds;
            target.set_foreground(style.line_color);
            target.draw_rect(b.x + 1, b.y + 1, (b.w - 2).max(0), (b.h - 2).max(0));
        }
        // MenuButton: arrow triangle on the side the popup opens toward
        // (Left on the left, otherwise on the right; None hides it).
        if self.kind == "MenuButton" {
            let b = self.state.bounds;
            match self.direction {
                0 => draw_triangle_up(target, style.text_color, b.x + b.w - 12, b.y + b.h / 2, 8),
                2 => draw_triangle_left(target, style.text_color, b.x + 12, b.y + b.h / 2, 8),
                3 => draw_triangle_right(target, style.text_color, b.x + b.w - 12, b.y + b.h / 2, 8),
                4 => {}
                _ => draw_triangle_down(target, style.text_color, b.x + b.w - 12, b.y + b.h / 2, 8),
            }
        }
    }
    fn on_button_press(&mut self, x: i32, y: i32, button: u32) -> bool {
        button_press(&mut self.state, x, y, button)
    }
    fn on_button_release(&mut self, x: i32, y: i32, button: u32) -> bool {
        if button_release_click(&mut self.state, x, y, button) {
            self.on_click();
            true
        } else {
            false
        }
    }
    fn on_key(&mut self, key: Key, _text: Option<char>) -> bool {
        if key_activates(&self.state, key) {
            self.on_click();
            true
        } else {
            false
        }
    }
);

// ---------------------------------------------------------------- Toggle

/// Toggle button / switch / check: a Button that keeps a `checked`
/// state, flips it on click, and draws a checkmark when checked.
pub struct ToggleWidget {
    pub state: WidgetState,
    pub kind: String,
    pub click_count: u32,
    pub on_click_cb: Option<Box<dyn FnMut()>>,
    pub checked: bool,
    /// Greyed (mixed) state; only settable when `allow_grayed`.
    pub inconsistent: bool,
    /// Allow the greyed state (C++ `allow_grayed_`).
    pub allow_grayed: bool,
    /// Box position (0 = left, 1 = right).
    pub alignment: i32,
    /// Stored values for the checked / unchecked states (Lazarus
    /// ValueChecked / ValueUnchecked; model only).
    pub value_checked: String,
    pub value_unchecked: String,
    /// Radio group id (stored; the generator wires same-id buttons
    /// into one shared group vector).
    pub group_id: i32,
    /// Disabled text colour (was hardcoded (140,140,140) in `draw_button_body`).
    pub disabled_text_color: Srgb,
    /// ToggleButton group index (stored; no cross-widget group yet).
    pub group_index: i32,
    /// ToggleButton: allow all buttons up.
    pub allow_all_up: bool,
    /// ToggleButton: flat (no polished frame unless active/pressed).
    pub flat: bool,
}

impl ToggleWidget {
    pub fn new(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> ToggleWidget {
        ToggleWidget {
            state: new_state(name, x, y, w, h),
            kind: kind.to_string(),
            click_count: 0,
            on_click_cb: None,
            checked: false,
            inconsistent: false,
            allow_grayed: false,
            alignment: 0,
            value_checked: String::new(),
            value_unchecked: String::new(),
            group_id: 0,
            disabled_text_color: Srgb::new(140, 140, 140),
            group_index: 0,
            allow_all_up: false,
            flat: false,
        }
    }

    /// Disabled text colour (default (140,140,140), as before).
    pub fn get_disabled_text_color(&self) -> Srgb {
        self.disabled_text_color
    }
    pub fn set_disabled_text_color(&mut self, c: Srgb) {
        self.disabled_text_color = c;
    }
    pub fn new_widget(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> ToggleWidget {
        ToggleWidget::new(name, kind, x, y, w, h)
    }
    pub fn get_inconsistent(&self) -> bool {
        self.inconsistent
    }
    pub fn set_inconsistent(&mut self, v: bool) {
        if v && !self.allow_grayed {
            return;
        }
        self.inconsistent = v;
    }
    pub fn get_allow_grayed(&self) -> bool {
        self.allow_grayed
    }
    pub fn set_allow_grayed(&mut self, v: bool) {
        self.allow_grayed = v;
    }
    pub fn get_alignment(&self) -> i32 {
        self.alignment
    }
    pub fn set_alignment(&mut self, v: i32) {
        self.alignment = v;
    }
    pub fn get_value_checked(&self) -> &str {
        &self.value_checked
    }
    pub fn set_value_checked(&mut self, v: &str) {
        self.value_checked = v.to_string();
    }
    pub fn get_value_unchecked(&self) -> &str {
        &self.value_unchecked
    }
    pub fn set_value_unchecked(&mut self, v: &str) {
        self.value_unchecked = v.to_string();
    }
    pub fn get_group_id(&self) -> i32 {
        self.group_id
    }
    pub fn set_group_id(&mut self, v: i32) {
        self.group_id = v;
    }
    pub fn get_group_index(&self) -> i32 {
        self.group_index
    }
    pub fn set_group_index(&mut self, v: i32) {
        self.group_index = v;
    }
    pub fn get_allow_all_up(&self) -> bool {
        self.allow_all_up
    }
    pub fn set_allow_all_up(&mut self, v: bool) {
        self.allow_all_up = v;
    }
    pub fn get_flat(&self) -> bool {
        self.flat
    }
    pub fn set_flat(&mut self, v: bool) {
        self.flat = v;
    }
}

archetype_impl!(ToggleWidget, Archetype::Toggle,
    // Phase 4: "on" flips the checkmark (live). Switch colours, key-in,
    // lever/pointer line-widths and position/positions have no Rust
    // field (the Toggle draw is a generic button + checkmark) and stay
    // model-only.
    fn set_named_bool(&mut self, name: &str, v: bool) -> bool {
        match name {
            "on" => {
                self.set_checked(v);
                true
            }
            _ => false,
        }
    }
    fn checked(&self) -> bool {
        self.checked
    }
    fn set_checked(&mut self, v: bool) {
        self.checked = v;
    }
    fn set_inconsistent(&mut self, v: bool) {
        self.set_inconsistent(v);
    }
    fn set_allow_grayed(&mut self, v: bool) {
        self.allow_grayed = v;
    }
    fn set_alignment(&mut self, v: i32) {
        self.alignment = v;
    }
    fn set_value_checked(&mut self, v: &str) {
        self.value_checked = v.to_string();
    }
    fn set_value_unchecked(&mut self, v: &str) {
        self.value_unchecked = v.to_string();
    }
    fn set_group_id(&mut self, v: i32) {
        self.group_id = v;
    }
    fn set_group_index(&mut self, v: i32) {
        self.set_group_index(v);
    }
    fn set_allow_all_up(&mut self, v: bool) {
        self.set_allow_all_up(v);
    }
    fn set_flat(&mut self, v: bool) {
        self.set_flat(v);
    }
    fn draw(&self, target: &mut dyn DrawTarget, styles: &mut StyleManager) {
        if !self.state.visible {
            return;
        }
        let style = resolve_style(styles, &self.state.style_name);
        draw_button_body(target, &style, &self.state, self.disabled_text_color.to_pixel());
        let b = self.state.bounds;
        let s = (b.h - 10).max(6);
        let cx = if self.alignment == 1 {
            b.x + b.w - 6 - s / 2
        } else {
            b.x + 6 + s / 2
        };
        if self.inconsistent {
            target.set_foreground(style.line_color);
            target.draw_line(cx - s / 2 + 2, b.y + b.h / 2, cx + s / 2 - 2, b.y + b.h / 2);
        } else if self.checked {
            draw_checkmark(target, style.line_color, cx, b.y + b.h / 2, s);
        }
    }
    fn on_button_press(&mut self, x: i32, y: i32, button: u32) -> bool {
        button_press(&mut self.state, x, y, button)
    }
    fn on_button_release(&mut self, x: i32, y: i32, button: u32) -> bool {
        if button_release_click(&mut self.state, x, y, button) {
            self.checked = !self.checked;
            self.on_click();
            true
        } else {
            false
        }
    }
    fn on_key(&mut self, key: Key, _text: Option<char>) -> bool {
        if key_activates(&self.state, key) {
            self.checked = !self.checked;
            self.on_click();
            true
        } else {
            false
        }
    }
);

// ---------------------------------------------------------------- Label

/// Static text (optionally with an icon from `assets/icons/`).
pub struct LabelWidget {
    /// Horizontal alignment (0 = left, 0.5 = centre, 1 = right).
    pub xalign: f64,
    /// Vertical alignment (0 = top, 0.5 = middle, 1 = bottom).
    pub yalign: f64,
    /// Transparent background (labels never fill; stored for the model).
    pub transparent: bool,
    /// Strip single '&' accelerator markers from the displayed text.
    pub show_accel_char: bool,
    /// Focus target name (Lazarus FocusControl; model only).
    pub focus_control: String,
    pub state: WidgetState,
    pub kind: String,
    pub click_count: u32,
    pub on_click_cb: Option<Box<dyn FnMut()>>,
}

impl LabelWidget {
    pub fn new(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> LabelWidget {
        LabelWidget {
            state: new_state(name, x, y, w, h),
            kind: kind.to_string(),
            click_count: 0,
            on_click_cb: None,
            xalign: 0.0,
            yalign: 0.5,
            transparent: false,
            show_accel_char: true,
            focus_control: String::new(),
        }
    }
    pub fn new_widget(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> LabelWidget {
        LabelWidget::new(name, kind, x, y, w, h)
    }
    /// Display text: single '&' accelerator markers stripped when
    /// `show_accel_char` (Lazarus: '&' marks the accelerator, '&&' is
    /// a literal '&').
    pub fn display_text(&self) -> String {
        if !self.show_accel_char {
            return self.state.text.clone();
        }
        let mut out = String::new();
        let mut chars = self.state.text.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '&' {
                if chars.peek() == Some(&'&') {
                    out.push('&');
                    chars.next();
                }
            } else {
                out.push(c);
            }
        }
        out
    }
    pub fn get_xalign(&self) -> f64 {
        self.xalign
    }
    pub fn set_xalign(&mut self, v: f64) {
        self.xalign = v.clamp(0.0, 1.0);
    }
    pub fn get_yalign(&self) -> f64 {
        self.yalign
    }
    pub fn set_yalign(&mut self, v: f64) {
        self.yalign = v.clamp(0.0, 1.0);
    }
    pub fn get_transparent(&self) -> bool {
        self.transparent
    }
    pub fn set_transparent(&mut self, v: bool) {
        self.transparent = v;
    }
    pub fn get_show_accel_char(&self) -> bool {
        self.show_accel_char
    }
    pub fn set_show_accel_char(&mut self, v: bool) {
        self.show_accel_char = v;
    }
    pub fn get_focus_control(&self) -> &str {
        &self.focus_control
    }
    pub fn set_focus_control(&mut self, v: &str) {
        self.focus_control = v.to_string();
    }
}

archetype_impl!(LabelWidget, Archetype::Label,
    fn set_xalign(&mut self, v: f64) {
        self.xalign = v.clamp(0.0, 1.0);
    }
    fn set_yalign(&mut self, v: f64) {
        self.yalign = v.clamp(0.0, 1.0);
    }
    fn set_transparent(&mut self, v: bool) {
        self.transparent = v;
    }
    fn set_show_accel_char(&mut self, v: bool) {
        self.show_accel_char = v;
    }
    fn set_focus_control(&mut self, v: &str) {
        self.focus_control = v.to_string();
    }
    fn draw(&self, target: &mut dyn DrawTarget, styles: &mut StyleManager) {
        if !self.state.visible {
            return;
        }
        let style = resolve_style(styles, &self.state.style_name);
        let b = self.state.bounds;
        let text = self.display_text();
        let tw = text_width(&style, &text);
        // Vertical window for draw_text_left: the text block placed
        // by yalign (default 0.5 = centred, as before).
        let (ty1, ty2) = match style.font_metrics {
            Some(m) => {
                let th = m.ascent + m.descent;
                let top = b.y + ((b.h - th) as f64 * self.yalign) as i32;
                (top, top + th)
            }
            None => (b.y, b.y + b.h),
        };
        // Icon on the left (16x16) when the widget has one, text after it.
        if let Some(ico) = load_icon(&self.state.name) {
            if ico.width == 16 && ico.height == 16 {
                let mut rgba = Vec::with_capacity(ico.rgba.len());
                for px in ico.rgba.chunks_exact(4) {
                    rgba.push(((px[0] as u32) << 16) | ((px[1] as u32) << 8) | (px[2] as u32));
                }
                target.put_image(b.x + 2, b.y + (b.h - 16) / 2, 16, 16, &rgba);
                let tx = b.x + 22 + (((b.w - 22 - tw).max(0)) as f64 * self.xalign) as i32;
                draw_text_left(target, &style, tx, ty1, ty2, &text);
                return;
            }
        }
        let tx = b.x + (((b.w - tw).max(0)) as f64 * self.xalign) as i32;
        draw_text_left(target, &style, tx, ty1, ty2, &text);
    }
    fn on_button_press(&mut self, x: i32, y: i32, button: u32) -> bool {
        button_press(&mut self.state, x, y, button)
    }
    fn on_button_release(&mut self, x: i32, y: i32, button: u32) -> bool {
        if button_release_click(&mut self.state, x, y, button) {
            self.on_click();
            true
        } else {
            false
        }
    }
    fn on_key(&mut self, key: Key, _text: Option<char>) -> bool {
        if key_activates(&self.state, key) {
            self.on_click();
            true
        } else {
            false
        }
    }
);

// ---------------------------------------------------------------- Entry

/// Single/multi-line text entry with a cursor and selection.
pub struct EntryWidget {
    pub state: WidgetState,
    pub kind: String,
    pub click_count: u32,
    pub on_click_cb: Option<Box<dyn FnMut()>>,
    pub cursor: usize,
    pub sel_start: Option<usize>,
    pub editable: bool,
    pub password: bool,
    pub show_password: bool,
    pub cursor_visible: bool,
    /// Text alignment (0 = left, 1 = center, 2 = right).
    pub alignment: i32,
    /// Character case (0 = normal, 1 = upper, 2 = lower).
    pub char_case: i32,
    /// Only digits may be typed / set.
    pub numbers_only: bool,
    /// Keep the selection highlighted when unfocused (no selection is
    /// drawn by this renderer; stored for the model).
    pub hide_selection: bool,
    /// Select all text when the widget gains focus by click.
    pub auto_select: bool,
    /// Maximum text length (0 = unlimited).
    pub max_length: i32,
    pub multiline: bool,
}

impl EntryWidget {
    pub fn new(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> EntryWidget {
        EntryWidget {
            state: new_state(name, x, y, w, h),
            kind: kind.to_string(),
            click_count: 0,
            on_click_cb: None,
            cursor: 0,
            sel_start: None,
            editable: true,
            password: false,
            show_password: false,
            cursor_visible: true,
            multiline: false,
            alignment: 0,
            char_case: 0,
            numbers_only: false,
            hide_selection: false,
            auto_select: false,
            max_length: 0,
        }
    }
    pub fn new_widget(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> EntryWidget {
        EntryWidget::new(name, kind, x, y, w, h)
    }

    /// Apply char-case / numbers-only filtering to a candidate text.
    pub fn filter_text(&self, t: &str) -> String {
        t.chars()
            .filter_map(|c| {
                if self.numbers_only && !c.is_ascii_digit() {
                    return None;
                }
                Some(match self.char_case {
                    1 => c.to_ascii_uppercase(),
                    2 => c.to_ascii_lowercase(),
                    _ => c,
                })
            })
            .collect()
    }
    pub fn get_alignment(&self) -> i32 {
        self.alignment
    }
    pub fn set_alignment(&mut self, v: i32) {
        self.alignment = v;
    }
    pub fn get_char_case(&self) -> i32 {
        self.char_case
    }
    pub fn set_char_case(&mut self, v: i32) {
        self.char_case = v;
    }
    pub fn get_numbers_only(&self) -> bool {
        self.numbers_only
    }
    pub fn set_numbers_only(&mut self, v: bool) {
        self.numbers_only = v;
    }
    pub fn get_hide_selection(&self) -> bool {
        self.hide_selection
    }
    pub fn set_hide_selection(&mut self, v: bool) {
        self.hide_selection = v;
    }
    pub fn get_auto_select(&self) -> bool {
        self.auto_select
    }
    pub fn set_auto_select(&mut self, v: bool) {
        self.auto_select = v;
    }
    pub fn get_max_length(&self) -> i32 {
        self.max_length
    }
    pub fn set_max_length(&mut self, v: i32) {
        self.max_length = v.max(0);
    }

    pub fn get_editable(&self) -> bool {
        self.editable
    }
    pub fn set_editable(&mut self, v: bool) {
        self.editable = v;
    }
    pub fn get_password(&self) -> bool {
        self.password
    }
    pub fn set_password(&mut self, v: bool) {
        self.password = v;
    }
    pub fn get_show_password(&self) -> bool {
        self.show_password
    }
    pub fn set_show_password(&mut self, v: bool) {
        self.show_password = v;
    }
    pub fn get_cursor_visible(&self) -> bool {
        self.cursor_visible
    }
    pub fn set_cursor_visible(&mut self, v: bool) {
        self.cursor_visible = v;
    }
    pub fn get_multiline(&self) -> bool {
        self.multiline
    }
    pub fn set_multiline(&mut self, v: bool) {
        self.multiline = v;
    }
}

archetype_impl!(EntryWidget, Archetype::Entry,
    fn set_text(&mut self, t: &str) {
        let filtered = self.filter_text(t);
        let text: String = if self.max_length > 0 {
            filtered.chars().take(self.max_length as usize).collect()
        } else {
            filtered
        };
        self.state.text = text;
        self.cursor = self.state.text.len();
        self.sel_start = None;
    }
    fn set_alignment(&mut self, v: i32) {
        self.alignment = v;
    }
    fn set_char_case(&mut self, v: i32) {
        self.char_case = v;
    }
    fn set_numbers_only(&mut self, v: bool) {
        self.numbers_only = v;
    }
    fn set_hide_selection(&mut self, v: bool) {
        self.hide_selection = v;
    }
    fn set_auto_select(&mut self, v: bool) {
        self.auto_select = v;
    }
    fn set_max_length(&mut self, v: i32) {
        self.max_length = v.max(0);
    }
    fn set_password(&mut self, v: bool) {
        self.password = v;
    }
    fn set_show_password(&mut self, v: bool) {
        self.show_password = v;
    }
    fn set_cursor_visible(&mut self, v: bool) {
        self.cursor_visible = v;
    }
    fn set_editable(&mut self, v: bool) {
        self.set_editable(v);
    }
    fn draw(&self, target: &mut dyn DrawTarget, styles: &mut StyleManager) {
        if !self.state.visible {
            return;
        }
        let style = resolve_style(styles, &self.state.style_name);
        let b = self.state.bounds;
        draw_polished(target, &style, b.x, b.y, b.x + b.w, b.y + b.h);
        let shown = if self.password && !self.show_password {
            "*".repeat(self.state.text.chars().count())
        } else {
            self.state.text.clone()
        };
        let tw = style.text_width(&shown);
        let tx = b.x + 4 + (((b.w - 8 - tw).max(0)) as f64 * self.alignment as f64 / 2.0) as i32;
        draw_text_left(target, &style, tx, b.y, b.y + b.h, &shown);
        if self.state.focused && self.cursor_visible {
            let tw = style.text_width(&shown[..self.cursor.min(shown.len())]);
            target.set_foreground(style.text_color);
            target.draw_line(tx + tw, b.y + 3, tx + tw, b.y + b.h - 3);
        }
    }
    fn on_button_press(&mut self, x: i32, y: i32, button: u32) -> bool {
        if button != button::LEFT || !self.state.contains(x, y) || !self.state.enabled {
            return false;
        }
        self.state.focused = true;
        self.state.pressed = true;
        // Place the cursor by character width (8px/char fallback).
        let rel = (x - self.state.bounds.x - 4).max(0);
        self.cursor = ((rel / 8) as usize).min(self.state.text.len());
        self.sel_start = None;
        if self.auto_select {
            self.sel_start = Some(0);
            self.cursor = self.state.text.len();
        }
        true
    }
    fn on_button_release(&mut self, x: i32, y: i32, button: u32) -> bool {
        if button != button::LEFT {
            return false;
        }
        let was = self.state.pressed;
        self.state.pressed = false;
        was && self.state.contains(x, y)
    }
    fn on_key(&mut self, key: Key, text: Option<char>) -> bool {
        if !self.state.focused || !self.state.enabled || !self.editable {
            return false;
        }
        match key {
            Key::Left => {
                self.cursor = self.cursor.saturating_sub(1);
                true
            }
            Key::Right => {
                self.cursor = self.state.text.len().min(self.cursor + 1);
                true
            }
            Key::Home => {
                self.cursor = 0;
                true
            }
            Key::End => {
                self.cursor = self.state.text.len();
                true
            }
            Key::BackSpace => {
                if self.cursor > 0 {
                    self.state.text.remove(self.cursor - 1);
                    self.cursor -= 1;
                }
                true
            }
            Key::Delete => {
                if self.cursor < self.state.text.len() {
                    self.state.text.remove(self.cursor);
                }
                true
            }
            _ => {
                if let Some(c) = text {
                    if (32..127).contains(&(c as u32)) || (self.multiline && c == '\n') {
                        let c = match self.char_case {
                            1 => c.to_ascii_uppercase(),
                            2 => c.to_ascii_lowercase(),
                            _ => c,
                        };
                        if self.numbers_only && !c.is_ascii_digit() && c != '\n' {
                            return false;
                        }
                        if self.max_length > 0 && self.state.text.len() >= self.max_length as usize {
                            return true;
                        }
                        self.state.text.insert(self.cursor, c);
                        self.cursor += 1;
                        return true;
                    }
                }
                false
            }
        }
    }
);

// ---------------------------------------------------------------- Range

/// Slider / scale / spin / scrollbar: a value in [min, max] with a
/// step, drawn as a track + thumb; drag and arrow keys move it.
pub struct RangeWidget {
    pub state: WidgetState,
    pub kind: String,
    pub click_count: u32,
    pub on_click_cb: Option<Box<dyn FnMut()>>,
    pub orientation: String,
    pub show_value: bool,
    pub digits: i32,
    pub dragging: bool,
    /// Scrollbar page size (C++ `GtkScrollbar::page_size_`, default 25).
    pub page_size: f64,
    /// Scale / TrackBar page step (C++ `GtkScale::page_step_`,
    /// default 10): the PgUp/PgDn step for scales.
    pub page_step: f64,
    /// Tick-mark positions (C++ `GtkScale::marks_`), set from the
    /// tick-marks / frequency props.
    pub marks: Vec<f64>,
    /// Show the selection range between `sel_start` and `sel_end`.
    pub show_sel_range: bool,
    pub sel_start: f64,
    pub sel_end: f64,
    /// Scrollbar page increment (C++ `GtkScrollbar::page_increment_`,
    /// default 10): the PgUp/PgDn step.
    pub page_increment: f64,
    /// ProgressBar text / pulse / direction (C++ `GtkProgressBar`).
    pub show_text: bool,
    pub pulsing: bool,
    pub inverted: bool,
    /// ProgressBar bar / trough colours.
    pub bar_color: Srgb,
    pub trough_color: Srgb,
    /// SpinButton typing enabled (C++ `GtkSpinButton::editable_`).
    pub editable: bool,
}

impl RangeWidget {
    pub fn new(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> RangeWidget {
        RangeWidget {
            state: new_state(name, x, y, w, h),
            kind: kind.to_string(),
            click_count: 0,
            on_click_cb: None,
            orientation: "horizontal".to_string(),
            show_value: true,
            digits: 0,
            dragging: false,
            page_size: 25.0,
            page_increment: 10.0,
            show_text: false,
            pulsing: false,
            inverted: false,
            bar_color: Srgb::new(52, 101, 164),
            trough_color: Srgb::new(225, 225, 225),
            editable: true,
            page_step: 10.0,
            marks: Vec::new(),
            show_sel_range: false,
            sel_start: 0.0,
            sel_end: 0.0,
        }
    }
    pub fn new_widget(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> RangeWidget {
        RangeWidget::new(name, kind, x, y, w, h)
    }

    pub fn get_orientation(&self) -> &str {
        &self.orientation
    }
    pub fn set_orientation(&mut self, o: &str) {
        self.orientation = o.to_string();
    }
    pub fn get_show_value(&self) -> bool {
        self.show_value
    }
    pub fn set_show_value(&mut self, v: bool) {
        self.show_value = v;
    }
    pub fn get_digits(&self) -> i32 {
        self.digits
    }
    pub fn set_digits(&mut self, d: i32) {
        self.digits = d;
    }
    pub fn get_page_size(&self) -> f64 {
        self.page_size
    }
    pub fn set_page_size(&mut self, v: f64) {
        self.page_size = v;
    }
    pub fn get_page_increment(&self) -> f64 {
        self.page_increment
    }
    pub fn get_page_step(&self) -> f64 {
        self.page_step
    }
    pub fn set_page_step(&mut self, v: f64) {
        self.page_step = v;
    }
    pub fn get_marks(&self) -> &[f64] {
        &self.marks
    }
    pub fn set_marks(&mut self, v: &[f64]) {
        self.marks = v.to_vec();
    }
    pub fn get_show_sel_range(&self) -> bool {
        self.show_sel_range
    }
    pub fn set_show_sel_range(&mut self, v: bool) {
        self.show_sel_range = v;
    }
    pub fn get_sel_start(&self) -> f64 {
        self.sel_start
    }
    pub fn set_sel_start(&mut self, v: f64) {
        self.sel_start = v;
    }
    pub fn get_sel_end(&self) -> f64 {
        self.sel_end
    }
    pub fn set_sel_end(&mut self, v: f64) {
        self.sel_end = v;
    }
    pub fn set_page_increment(&mut self, v: f64) {
        self.page_increment = v;
    }
    pub fn get_show_text(&self) -> bool {
        self.show_text
    }
    pub fn set_show_text(&mut self, v: bool) {
        self.show_text = v;
    }
    pub fn get_pulsing(&self) -> bool {
        self.pulsing
    }
    pub fn set_pulsing(&mut self, v: bool) {
        self.pulsing = v;
    }
    pub fn get_inverted(&self) -> bool {
        self.inverted
    }
    pub fn set_inverted(&mut self, v: bool) {
        self.inverted = v;
    }
    pub fn get_bar_color(&self) -> Srgb {
        self.bar_color
    }
    pub fn set_bar_color(&mut self, c: Srgb) {
        self.bar_color = c;
    }
    pub fn get_trough_color(&self) -> Srgb {
        self.trough_color
    }
    pub fn set_trough_color(&mut self, c: Srgb) {
        self.trough_color = c;
    }
    pub fn get_editable(&self) -> bool {
        self.editable
    }
    pub fn set_editable(&mut self, v: bool) {
        self.editable = v;
    }
    pub fn get_position(&self) -> f64 {
        self.state.value
    }
    pub fn set_position(&mut self, v: f64) {
        self.state.value = self.state.clamp_value(v);
    }
    pub fn get_min(&self) -> f64 {
        self.state.min
    }
    pub fn set_min(&mut self, v: f64) {
        self.state.min = v;
        self.state.value = self.state.clamp_value(self.state.value);
    }
    pub fn get_max(&self) -> f64 {
        self.state.max
    }
    pub fn set_max(&mut self, v: f64) {
        self.state.max = v;
        self.state.value = self.state.clamp_value(self.state.value);
    }
    pub fn get_fraction(&self) -> f64 {
        self.frac()
    }
    pub fn set_fraction(&mut self, f: f64) {
        let (mn, mx) = (self.state.min, self.state.max);
        self.state.value = self.state.clamp_value(mn + f.clamp(0.0, 1.0) * (mx - mn));
    }

    fn frac(&self) -> f64 {
        let (mn, mx) = (self.state.min, self.state.max);
        if mx <= mn {
            0.0
        } else {
            (self.state.value - mn) / (mx - mn)
        }
    }

    fn set_from_pos(&mut self, x: i32, y: i32) {
        let b = self.state.bounds;
        let f = if self.orientation == "vertical" {
            if b.h <= 0 {
                0.0
            } else {
                1.0 - ((y - b.y) as f64 / b.h as f64)
            }
        } else if b.w <= 0 {
            0.0
        } else {
            (x - b.x) as f64 / b.w as f64
        };
        let f = f.clamp(0.0, 1.0);
        let v = self.state.min + f * (self.state.max - self.state.min);
        self.state.value = self.state.clamp_value(v);
    }
}

archetype_impl!(RangeWidget, Archetype::Range,
    fn set_page_size(&mut self, v: f64) {
        self.page_size = v;
    }
    fn set_page_increment(&mut self, v: f64) {
        self.page_increment = v;
    }
    fn set_page_step(&mut self, v: f64) {
        self.page_step = v;
    }
    fn set_orientation_vertical(&mut self, v: bool) {
        self.set_orientation(if v { "vertical" } else { "horizontal" });
    }
    fn set_marks(&mut self, v: &[f64]) {
        self.marks = v.to_vec();
    }
    fn set_show_sel_range(&mut self, v: bool) {
        self.show_sel_range = v;
    }
    fn set_sel_start(&mut self, v: f64) {
        self.sel_start = v;
    }
    fn set_sel_end(&mut self, v: f64) {
        self.sel_end = v;
    }
    fn set_show_text(&mut self, v: bool) {
        self.set_show_text(v);
    }
    fn set_pulsing(&mut self, v: bool) {
        self.set_pulsing(v);
    }
    fn set_inverted(&mut self, v: bool) {
        self.set_inverted(v);
    }
    fn set_position(&mut self, v: f64) {
        self.set_position(v);
    }
    fn set_min(&mut self, v: f64) {
        self.set_min(v);
    }
    fn set_max(&mut self, v: f64) {
        self.set_max(v);
    }
    fn set_fraction(&mut self, v: f64) {
        self.set_fraction(v);
    }
    fn set_digits(&mut self, d: i32) {
        self.set_digits(d);
    }
    fn set_editable(&mut self, v: bool) {
        self.set_editable(v);
    }
    fn set_bar_color_rgb(&mut self, r: u8, g: u8, b: u8) {
        self.set_bar_color(Srgb::new(r as i32, g as i32, b as i32));
    }
    fn set_trough_color_rgb(&mut self, r: u8, g: u8, b: u8) {
        self.set_trough_color(Srgb::new(r as i32, g as i32, b as i32));
    }
    fn draw(&self, target: &mut dyn DrawTarget, styles: &mut StyleManager) {
        if !self.state.visible {
            return;
        }
        let style = resolve_style(styles, &self.state.style_name);
        let b = self.state.bounds;
        draw_polished(target, &style, b.x, b.y, b.x + b.w, b.y + b.h);
        let f = self.frac();
        // Selection range (under the handle) and tick marks.
        if self.show_sel_range {
            let (mn, mx) = (self.state.min, self.state.max);
            let frac = |v: f64| if mx > mn { (v - mn) / (mx - mn) } else { 0.0 };
            target.set_foreground(style.line_color);
            if self.orientation == "vertical" {
                let y1 = b.y + ((1.0 - frac(self.sel_end)) * b.h as f64) as i32;
                let y2 = b.y + ((1.0 - frac(self.sel_start)) * b.h as f64) as i32;
                target.fill_rect(b.x + 2, y1, b.w - 4, (y2 - y1).max(1));
            } else {
                let x1 = b.x + (frac(self.sel_start) * b.w as f64) as i32;
                let x2 = b.x + (frac(self.sel_end) * b.w as f64) as i32;
                target.fill_rect(x1, b.y + 2, (x2 - x1).max(1), b.h - 4);
            }
        }
        if !self.marks.is_empty() {
            target.set_foreground(style.line_color);
            for &m in &self.marks {
                let mf = if self.state.max > self.state.min {
                    (m - self.state.min) / (self.state.max - self.state.min)
                } else {
                    0.0
                };
                if self.orientation == "vertical" {
                    let my = b.y + b.h - (mf * b.h as f64) as i32;
                    target.draw_line(b.x + b.w - 8, my, b.x + b.w - 3, my);
                } else {
                    let mx = b.x + (mf * b.w as f64) as i32;
                    target.draw_line(mx, b.y + b.h - 8, mx, b.y + b.h - 3);
                }
            }
        }
        if self.orientation == "vertical" {
            let th = 12.max(b.h / 8);
            let ty = b.y + ((1.0 - f) * (b.h - th) as f64) as i32;
            target.set_foreground(style.fill_color);
            target.fill_rect(b.x + 2, ty, b.w - 4, th);
            target.set_foreground(style.outline_color);
            target.draw_rect(b.x + 2, ty, b.w - 4, th);
        } else {
            let tw = 12.max(b.w / 8);
            let tx = b.x + (f * (b.w - tw) as f64) as i32;
            target.set_foreground(style.fill_color);
            target.fill_rect(tx, b.y + 2, tw, b.h - 4);
            target.set_foreground(style.outline_color);
            target.draw_rect(tx, b.y + 2, tw, b.h - 4);
        }
        if self.show_value {
            let label = if self.digits > 0 {
                format!("{:.*}", self.digits as usize, self.state.value)
            } else {
                format!("{}", self.state.value.round() as i64)
            };
            draw_text_centered(target, &style, b.x, b.y, b.x + b.w, b.y + b.h, &label);
        }
    }
    fn on_button_press(&mut self, x: i32, y: i32, button: u32) -> bool {
        if button != button::LEFT || !self.state.contains(x, y) || !self.state.enabled {
            return false;
        }
        self.state.focused = true;
        self.dragging = true;
        self.set_from_pos(x, y);
        true
    }
    fn on_button_release(&mut self, _x: i32, _y: i32, button: u32) -> bool {
        if button != button::LEFT {
            return false;
        }
        let was = self.dragging;
        self.dragging = false;
        was
    }
    fn on_motion(&mut self, x: i32, y: i32) -> bool {
        if !self.dragging {
            return false;
        }
        self.set_from_pos(x, y);
        true
    }
    fn on_key(&mut self, key: Key, _text: Option<char>) -> bool {
        if !self.state.focused || !self.state.enabled {
            return false;
        }
        match key {
            Key::Left | Key::Down => {
                self.state.value = self.state.clamp_value(self.state.value - self.state.step);
                true
            }
            Key::Right | Key::Up => {
                self.state.value = self.state.clamp_value(self.state.value + self.state.step);
                true
            }
            Key::Home => {
                self.state.value = self.state.min;
                true
            }
            Key::End => {
                self.state.value = self.state.max;
                true
            }
            Key::PageUp => {
                self.state.value = self.state.clamp_value(self.state.value + self.page_increment);
                true
            }
            Key::PageDown => {
                self.state.value = self.state.clamp_value(self.state.value - self.page_increment);
                true
            }
            _ => false,
        }
    }
);

// --------------------------------------------------------------- ListSel

/// List / combo / tree / notebook page selector: a list of items with
/// a selected index (and a multi-select set), drawn as rows.
pub struct ListSelWidget {
    pub state: WidgetState,
    pub kind: String,
    pub click_count: u32,
    pub on_click_cb: Option<Box<dyn FnMut()>>,
    pub items: Vec<String>,
    pub selected: Option<usize>,
    pub multi: bool,
    pub selected_set: Vec<usize>,
    pub row_h: i32,
    /// Per-item checked state (CheckListBox only, parallel to `items`).
    pub checked: Vec<bool>,
    /// Sort items on set (ComboBox / ListBox / CheckListBox).
    pub sorted: bool,
    /// ComboBox style (0 = DropDown, 1 = Simple, 2 = DropDownList).
    pub style_val: i32,
    /// ComboBox drop-down row count (default 8; the canvas shows only
    /// the selected row, so this is stored for the generator).
    pub drop_down_count: i32,
    /// ComboBox drop-down width in pixels (0 = widget width; stored).
    pub drop_down_width: i32,
    /// Stored ComboBox props (the widget has no text editing).
    pub read_only: bool,
    pub max_length: i32,
    pub auto_complete: bool,
    pub char_case: i32,
    pub open: bool,
    /// Selected-row fill (was hardcoded 0xc6dcf5 in `draw`).
    pub selected_fill: Srgb,
    /// ListView view style (0 = report, 1 = icon, 2 = small icon, 3 = list).
    pub view_style: i32,
    /// ListView/TreeView grid lines.
    pub grid_lines: bool,
    /// ListView/TreeView full-row select (false = first column only).
    pub row_select: bool,
    /// ListView/TreeView sort (0 = none, 1 = ascending, 2 = descending).
    pub sort_type: i32,
    /// TreeView header height / visibility.
    pub header_height: i32,
    pub headers_visible: bool,
    /// TreeView indent (pixels per level) and guides.
    pub indent: i32,
    pub show_buttons: bool,
    pub show_lines: bool,
    pub show_root: bool,
    /// ToolBar captions / flat / fixed button size (0 = auto).
    pub show_captions: bool,
    pub flat: bool,
    pub button_width: i32,
    pub button_height: i32,
}

impl ListSelWidget {
    pub fn new(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> ListSelWidget {
        ListSelWidget {
            state: new_state(name, x, y, w, h),
            kind: kind.to_string(),
            click_count: 0,
            on_click_cb: None,
            items: Vec::new(),
            selected: None,
            multi: false,
            selected_set: Vec::new(),
            row_h: 20,
            open: false,
            selected_fill: Srgb::new(198, 220, 245),
            view_style: 0,
            grid_lines: false,
            row_select: true,
            sort_type: 0,
            header_height: 22,
            headers_visible: true,
            indent: 16,
            show_buttons: true,
            show_lines: true,
            show_root: true,
            show_captions: true,
            flat: false,
            button_width: 0,
            button_height: 0,
            checked: Vec::new(),
            sorted: false,
            style_val: 0,
            drop_down_count: 8,
            drop_down_width: 0,
            read_only: false,
            max_length: 0,
            auto_complete: false,
            char_case: 0,
        }
    }
    pub fn new_widget(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> ListSelWidget {
        ListSelWidget::new(name, kind, x, y, w, h)
    }

    /// Selected-row fill (default (198,220,245), as before).
    pub fn get_selected_fill(&self) -> Srgb {
        self.selected_fill
    }
    pub fn set_selected_fill(&mut self, c: Srgb) {
        self.selected_fill = c;
    }
    pub fn get_row_height(&self) -> i32 {
        self.row_h
    }
    pub fn set_row_height(&mut self, h: i32) {
        self.row_h = h.max(1);
    }
    pub fn get_view_style(&self) -> i32 {
        self.view_style
    }
    pub fn set_view_style(&mut self, v: i32) {
        self.view_style = v;
    }
    pub fn get_grid_lines(&self) -> bool {
        self.grid_lines
    }
    pub fn set_grid_lines(&mut self, v: bool) {
        self.grid_lines = v;
    }
    pub fn get_row_select(&self) -> bool {
        self.row_select
    }
    pub fn set_row_select(&mut self, v: bool) {
        self.row_select = v;
    }
    pub fn get_sort_type(&self) -> i32 {
        self.sort_type
    }
    pub fn set_sort_type(&mut self, v: i32) {
        self.sort_type = v;
        if v == 1 {
            self.sort_items();
        } else if v == 2 {
            self.sort_items();
            self.items.reverse();
            self.checked.reverse();
        }
    }
    pub fn get_header_height(&self) -> i32 {
        self.header_height
    }
    pub fn set_header_height(&mut self, v: i32) {
        self.header_height = v.max(1);
    }
    pub fn get_headers_visible(&self) -> bool {
        self.headers_visible
    }
    pub fn set_headers_visible(&mut self, v: bool) {
        self.headers_visible = v;
    }
    pub fn get_indent(&self) -> i32 {
        self.indent
    }
    pub fn set_indent(&mut self, v: i32) {
        self.indent = v.max(0);
    }
    pub fn get_show_buttons(&self) -> bool {
        self.show_buttons
    }
    pub fn set_show_buttons(&mut self, v: bool) {
        self.show_buttons = v;
    }
    pub fn get_show_lines(&self) -> bool {
        self.show_lines
    }
    pub fn set_show_lines(&mut self, v: bool) {
        self.show_lines = v;
    }
    pub fn get_show_root(&self) -> bool {
        self.show_root
    }
    pub fn set_show_root(&mut self, v: bool) {
        self.show_root = v;
    }
    pub fn get_show_captions(&self) -> bool {
        self.show_captions
    }
    pub fn set_show_captions(&mut self, v: bool) {
        self.show_captions = v;
    }
    pub fn get_flat(&self) -> bool {
        self.flat
    }
    pub fn set_flat(&mut self, v: bool) {
        self.flat = v;
    }
    pub fn get_button_width(&self) -> i32 {
        self.button_width
    }
    pub fn set_button_width(&mut self, v: i32) {
        self.button_width = v.max(0);
    }
    pub fn get_button_height(&self) -> i32 {
        self.button_height
    }
    pub fn set_button_height(&mut self, v: i32) {
        self.button_height = v.max(0);
    }
    pub fn get_multi_select(&self) -> bool {
        self.multi
    }
    pub fn set_multi_select(&mut self, v: bool) {
        self.multi = v;
    }

    fn is_combo(&self) -> bool {

        self.kind.contains("Combo") || self.kind.contains("combo")
    }
    fn is_checklist(&self) -> bool {
        self.kind == "CheckListBox"
    }

    fn sort_items(&mut self) {
        let mut pairs: Vec<(String, bool)> = self
            .items
            .iter()
            .cloned()
            .zip(self.checked.iter().copied().chain(std::iter::repeat(false)))
            .collect();
        pairs.sort_by(|a, b| a.0.cmp(&b.0));
        self.items = pairs.iter().map(|p| p.0.clone()).collect();
        self.checked = pairs.iter().map(|p| p.1).collect();
        self.checked.resize(self.items.len(), false);
    }

    /// Checked-item indices as a comma-separated string (model form).
    pub fn checked_items_csv(&self) -> String {
        self.checked
            .iter()
            .enumerate()
            .filter(|(_, c)| **c)
            .map(|(i, _)| i.to_string())
            .collect::<Vec<_>>()
            .join(",")
    }
}

archetype_impl!(ListSelWidget, Archetype::ListSel,
    fn set_items(&mut self, items: &[String]) {
        self.items = items.to_vec();
        self.checked.resize(self.items.len(), false);
        if self.sorted {
            self.sort_items();
        }
        if let Some(sel) = self.selected {
            if sel >= self.items.len() {
                self.selected = None;
            }
        }
        self.selected_set.retain(|i| *i < self.items.len());
    }
    fn set_multi_select(&mut self, v: bool) {
        self.multi = v;
    }
    fn set_sorted(&mut self, v: bool) {
        self.sorted = v;
        if v {
            self.sort_items();
            self.selected = None;
            self.selected_set.clear();
        }
    }
    fn set_checked_items(&mut self, csv: &str) {
        for c in self.checked.iter_mut() {
            *c = false;
        }
        for part in csv.split(',') {
            if let Ok(i) = part.trim().parse::<usize>() {
                if i < self.checked.len() {
                    self.checked[i] = true;
                }
            }
        }
    }
    fn set_selected_row(&mut self, v: i32) {
        if v < 0 {
            self.selected = None;
        } else if (v as usize) < self.items.len() {
            self.select(v as usize);
        }
    }
    fn set_row_height(&mut self, v: i32) {
        self.row_h = v.max(1);
    }
    fn set_style(&mut self, v: i32) {
        self.style_val = v;
    }
    fn set_drop_down_count(&mut self, v: i32) {
        self.drop_down_count = v.max(1);
    }
    fn set_drop_down_width(&mut self, v: i32) {
        self.drop_down_width = v.max(0);
    }
    fn set_read_only(&mut self, v: bool) {
        self.read_only = v;
    }
    fn set_max_length(&mut self, v: i32) {
        self.max_length = v.max(0);
    }
    fn set_auto_complete(&mut self, v: bool) {
        self.auto_complete = v;
    }
    fn set_char_case(&mut self, v: i32) {
        self.char_case = v;
    }
    fn set_view_style(&mut self, v: i32) {
        self.set_view_style(v);
    }
    fn set_grid_lines(&mut self, v: bool) {
        self.set_grid_lines(v);
    }
    fn set_row_select(&mut self, v: bool) {
        self.set_row_select(v);
    }
    fn set_sort_type(&mut self, v: i32) {
        self.set_sort_type(v);
    }
    fn set_header_height(&mut self, v: i32) {
        self.set_header_height(v);
    }
    fn set_headers_visible(&mut self, v: bool) {
        self.set_headers_visible(v);
    }
    fn set_indent(&mut self, v: i32) {
        self.set_indent(v);
    }
    fn set_show_buttons(&mut self, v: bool) {
        self.set_show_buttons(v);
    }
    fn set_show_lines(&mut self, v: bool) {
        self.set_show_lines(v);
    }
    fn set_show_root(&mut self, v: bool) {
        self.set_show_root(v);
    }
    fn set_show_captions(&mut self, v: bool) {
        self.set_show_captions(v);
    }
    fn set_flat(&mut self, v: bool) {
        self.set_flat(v);
    }
    fn set_button_width(&mut self, v: i32) {
        self.set_button_width(v);
    }
    fn set_button_height(&mut self, v: i32) {
        self.set_button_height(v);
    }
    fn items(&self) -> &[String] {
        &self.items
    }
    fn selected(&self) -> Option<usize> {
        self.selected
    }
    // A ComboBox's text is its selected row's text (the widget has no
    // text editing); a ListBox/CheckListBox keeps the stored text.
    fn text(&self) -> &str {
        if self.is_combo() {
            match self.selected {
                Some(i) => &self.items[i],
                None => "",
            }
        } else {
            &self.state.text
        }
    }
    fn select(&mut self, i: usize) {
        if i < self.items.len() {
            self.selected = Some(i);
            if self.multi && !self.selected_set.contains(&i) {
                self.selected_set.push(i);
            }
        }
    }
    fn draw(&self, target: &mut dyn DrawTarget, styles: &mut StyleManager) {
        if !self.state.visible {
            return;
        }
        let style = resolve_style(styles, &self.state.style_name);
        let b = self.state.bounds;
        draw_polished(target, &style, b.x, b.y, b.x + b.w, b.y + b.h);
        // Rows: the selected row is highlighted; combos show only the
        // selected row plus a dropdown arrow.
        let rows: Vec<(usize, &String)> = if self.is_combo() {
            match self.selected {
                Some(i) => vec![(i, &self.items[i])],
                None => vec![],
            }
        } else {
            self.items.iter().enumerate().collect()
        };
        for (i, item) in rows {
            let ry = b.y + (i as i32) * self.row_h;
            if ry + self.row_h > b.y + b.h {
                break;
            }
            let sel = self.selected == Some(i) || self.selected_set.contains(&i);
            if sel {
                target.set_foreground(self.selected_fill.to_pixel());
                target.fill_rect(b.x + 1, ry, b.w - 2, self.row_h);
            }
            let mut tx = b.x + 4;
            if self.is_checklist() {
                let bs = 12;
                let by = ry + (self.row_h - bs) / 2;
                target.set_foreground(style.outline_color);
                target.draw_rect(b.x + 2, by, bs, bs);
                if self.checked.get(i).copied().unwrap_or(false) {
                    draw_checkmark(target, style.line_color, b.x + 2 + bs / 2, by + bs / 2, bs - 2);
                }
                tx = b.x + 18;
            }
            draw_text_left(target, &style, tx, ry, ry + self.row_h, item);
        }
        if self.is_combo() {
            draw_triangle_down(target, style.text_color, b.x + b.w - 12, b.y + b.h / 2, 8);
        }
    }
    fn on_button_press(&mut self, x: i32, y: i32, button: u32) -> bool {
        if button != button::LEFT || !self.state.contains(x, y) || !self.state.enabled {
            return false;
        }
        self.state.focused = true;
        let rel = y - self.state.bounds.y;
        let i = (rel / self.row_h.max(1)) as usize;
        if i < self.items.len() {
            if self.is_checklist() && x - self.state.bounds.x < 18 {
                // Click on the checkbox square toggles the check.
                let cur = self.checked.get(i).copied().unwrap_or(false);
                if self.checked.len() <= i {
                    self.checked.resize(i + 1, false);
                }
                self.checked[i] = !cur;
                self.select(i);
                self.on_click();
                return true;
            }
            self.select(i);
            self.on_click();
            true
        } else {
            self.open = !self.open;
            false
        }
    }
    fn on_button_release(&mut self, x: i32, y: i32, button: u32) -> bool {
        if button != button::LEFT {
            return false;
        }
        let was = self.state.pressed;
        self.state.pressed = false;
        was && self.state.contains(x, y)
    }
    fn on_key(&mut self, key: Key, _text: Option<char>) -> bool {
        if !self.state.focused || !self.state.enabled || self.items.is_empty() {
            return false;
        }
        match key {
            Key::Up => {
                let cur = self.selected.unwrap_or(0);
                self.select(cur.saturating_sub(1));
                true
            }
            Key::Down => {
                let cur = self.selected.unwrap_or(0);
                self.select((self.items.len() - 1).min(cur + 1));
                true
            }
            Key::Home => {
                self.select(0);
                true
            }
            Key::End => {
                self.select(self.items.len() - 1);
                true
            }
            Key::Return => {
                self.on_click();
                true
            }
            _ => false,
        }
    }
);

// -------------------------------------------------------------- Container

/// Box / frame / pane / notebook: holds children and (for notebooks)
/// an active page index.
pub struct ContainerWidget {
    pub state: WidgetState,
    pub kind: String,
    pub click_count: u32,
    pub on_click_cb: Option<Box<dyn FnMut()>>,
    pub children: Vec<Box<dyn Widget>>,
    pub active_page: usize,
    /// Frame label x-align (0.0..=1.0; C++ `GtkFrame::set_label_xalign`).
    pub label_xalign: f64,
    /// Frame inner padding (C++ `GtkFrame::inset_` / `top_inset_`).
    pub inset: i32,
    pub top_inset: i32,
    /// Calendar: show ISO week numbers in the gutter.
    pub show_week_numbers: bool,
    /// Calendar selected date (year, month, day).
    pub date: (i32, i32, i32),
    /// Calendar colours (C++ `GtkCalendar` defaults).
    pub grid_color: Srgb,
    pub selected_fill_color: Srgb,
    pub selected_text_color: Srgb,
    pub today_color: Srgb,
    pub dim_text_color: Srgb,
    pub weekends_color: Srgb,
    pub disabled_color: Srgb,
    /// Notebook tab geometry (tab_width 0 = auto).
    pub tab_height: i32,
    pub tab_position: i32,
    pub tab_width: i32,
    /// Splitter position / minimum size / resize style / auto-snap.
    pub position: i32,
    pub min_size: i32,
    pub resize_style: i32,
    pub auto_snap: bool,
    /// Splitter orientation (0 = horizontal, 1 = vertical).
    pub orientation: i32,
    /// StatusBar size grip.
    pub size_grip: bool,
    /// Notebook pages / StatusBar panels / MenuBar menus (model).
    pub items: Vec<String>,
    /// StringGrid header visibility (headers always drawn in Rust).
    pub headers_visible: bool,
    /// StringGrid frozen columns / rows.
    pub frozen_cols: i32,
    pub frozen_rows: i32,
    /// StringGrid default column width / row height / grid line width.
    pub default_col_width: i32,
    pub default_row_height: i32,
    pub grid_line_width: i32,
    /// StringGrid grid size (columns, rows).
    pub grid_cols: i32,
    pub grid_rows: i32,
    /// TreeView header height.
    pub header_height: i32,
}

impl ContainerWidget {
    pub fn new(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> ContainerWidget {
        ContainerWidget {
            state: new_state(name, x, y, w, h),
            kind: kind.to_string(),
            click_count: 0,
            on_click_cb: None,
            children: Vec::new(),
            active_page: 0,
            label_xalign: 0.0,
            inset: 8,
            top_inset: 14,
            show_week_numbers: false,
            date: (0, 0, 0),
            grid_color: Srgb::new(205, 205, 205),
            selected_fill_color: Srgb::new(52, 101, 164),
            selected_text_color: Srgb::new(255, 255, 255),
            today_color: Srgb::new(200, 50, 50),
            dim_text_color: Srgb::new(110, 110, 110),
            weekends_color: Srgb::new(170, 60, 60),
            disabled_color: Srgb::new(150, 150, 150),
            tab_height: 26,
            tab_position: 0,
            tab_width: 0,
            position: 100,
            min_size: 0,
            resize_style: 0,
            auto_snap: false,
            orientation: 0,
            size_grip: true,
            items: Vec::new(),
            headers_visible: true,
            frozen_cols: 0,
            frozen_rows: 0,
            default_col_width: 84,
            default_row_height: 20,
            grid_line_width: 1,
            grid_cols: 4,
            grid_rows: 5,
            header_height: 22,
        }
    }
    pub fn new_widget(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> ContainerWidget {
        ContainerWidget::new(name, kind, x, y, w, h)
    }
    pub fn add_child(&mut self, child: Box<dyn Widget>) {
        self.children.push(child);
    }

    pub fn set_active_page(&mut self, page: usize) {
        self.active_page = page;
    }
    pub fn get_label_xalign(&self) -> f64 {
        self.label_xalign
    }
    pub fn set_label_xalign(&mut self, v: f64) {
        self.label_xalign = v.clamp(0.0, 1.0);
    }
    pub fn get_inset(&self) -> i32 {
        self.inset
    }
    pub fn set_inset(&mut self, v: i32) {
        self.inset = v;
    }
    pub fn get_top_inset(&self) -> i32 {
        self.top_inset
    }
    pub fn set_top_inset(&mut self, v: i32) {
        self.top_inset = v;
    }
    pub fn get_show_week_numbers(&self) -> bool {
        self.show_week_numbers
    }
    pub fn set_show_week_numbers(&mut self, v: bool) {
        self.show_week_numbers = v;
    }
    pub fn get_date(&self) -> (i32, i32, i32) {
        self.date
    }
    pub fn set_date(&mut self, y: i32, m: i32, d: i32) {
        self.date = (y, m, d);
    }
    pub fn get_grid_color(&self) -> Srgb {
        self.grid_color
    }
    pub fn set_grid_color(&mut self, c: Srgb) {
        self.grid_color = c;
    }
    pub fn get_selected_fill_color(&self) -> Srgb {
        self.selected_fill_color
    }
    pub fn set_selected_fill_color(&mut self, c: Srgb) {
        self.selected_fill_color = c;
    }
    pub fn get_selected_text_color(&self) -> Srgb {
        self.selected_text_color
    }
    pub fn set_selected_text_color(&mut self, c: Srgb) {
        self.selected_text_color = c;
    }
    pub fn get_today_color(&self) -> Srgb {
        self.today_color
    }
    pub fn set_today_color(&mut self, c: Srgb) {
        self.today_color = c;
    }
    pub fn get_dim_text_color(&self) -> Srgb {
        self.dim_text_color
    }
    pub fn set_dim_text_color(&mut self, c: Srgb) {
        self.dim_text_color = c;
    }
    pub fn get_weekends_color(&self) -> Srgb {
        self.weekends_color
    }
    pub fn set_weekends_color(&mut self, c: Srgb) {
        self.weekends_color = c;
    }
    pub fn get_disabled_color(&self) -> Srgb {
        self.disabled_color
    }
    pub fn set_disabled_color(&mut self, c: Srgb) {
        self.disabled_color = c;
    }
    pub fn get_tab_height(&self) -> i32 {
        self.tab_height
    }
    pub fn set_tab_height(&mut self, v: i32) {
        self.tab_height = v.max(1);
    }
    pub fn get_tab_position(&self) -> i32 {
        self.tab_position
    }
    pub fn set_tab_position(&mut self, v: i32) {
        self.tab_position = v;
    }
    pub fn get_tab_width(&self) -> i32 {
        self.tab_width
    }
    pub fn set_tab_width(&mut self, v: i32) {
        self.tab_width = v.max(0);
    }
    pub fn get_position(&self) -> i32 {
        self.position
    }
    pub fn set_position(&mut self, v: i32) {
        self.position = v;
    }
    pub fn get_min_size(&self) -> i32 {
        self.min_size
    }
    pub fn set_min_size(&mut self, v: i32) {
        self.min_size = v.max(0);
    }
    pub fn get_resize_style(&self) -> i32 {
        self.resize_style
    }
    pub fn set_resize_style(&mut self, v: i32) {
        self.resize_style = v;
    }
    pub fn get_auto_snap(&self) -> bool {
        self.auto_snap
    }
    pub fn set_auto_snap(&mut self, v: bool) {
        self.auto_snap = v;
    }
    pub fn get_orientation(&self) -> i32 {
        self.orientation
    }
    pub fn set_orientation(&mut self, v: i32) {
        self.orientation = v;
    }
    pub fn get_size_grip(&self) -> bool {
        self.size_grip
    }
    pub fn set_size_grip(&mut self, v: bool) {
        self.size_grip = v;
    }
    pub fn get_items(&self) -> &[String] {
        &self.items
    }
    pub fn set_items(&mut self, items: &[String]) {
        self.items = items.to_vec();
    }
    pub fn get_headers_visible(&self) -> bool {
        self.headers_visible
    }
    pub fn set_headers_visible(&mut self, v: bool) {
        self.headers_visible = v;
    }
    pub fn get_frozen_cols(&self) -> i32 {
        self.frozen_cols
    }
    pub fn set_frozen_cols(&mut self, v: i32) {
        self.frozen_cols = v.max(0);
    }
    pub fn get_frozen_rows(&self) -> i32 {
        self.frozen_rows
    }
    pub fn set_frozen_rows(&mut self, v: i32) {
        self.frozen_rows = v.max(0);
    }
    pub fn get_default_col_width(&self) -> i32 {
        self.default_col_width
    }
    pub fn set_default_col_width(&mut self, v: i32) {
        self.default_col_width = v.max(1);
    }
    pub fn get_default_row_height(&self) -> i32 {
        self.default_row_height
    }
    pub fn set_default_row_height(&mut self, v: i32) {
        self.default_row_height = v.max(1);
    }
    pub fn get_grid_line_width(&self) -> i32 {
        self.grid_line_width
    }
    pub fn set_grid_line_width(&mut self, v: i32) {
        self.grid_line_width = v.max(1);
    }
    pub fn get_grid_size(&self) -> (i32, i32) {
        (self.grid_cols, self.grid_rows)
    }
    pub fn set_grid_size(&mut self, cols: i32, rows: i32) {
        self.grid_cols = cols.max(1);
        self.grid_rows = rows.max(1);
    }
    pub fn get_header_height(&self) -> i32 {
        self.header_height
    }
    pub fn set_header_height(&mut self, v: i32) {
        self.header_height = v.max(1);
    }
}

archetype_impl!(ContainerWidget, Archetype::Container,
    fn children_count(&self) -> usize {
        self.children.len()
    }
    fn active_page(&self) -> usize {
        self.active_page
    }
    fn set_xalign(&mut self, v: f64) {
        self.set_label_xalign(v);
    }
    fn set_inset(&mut self, v: i32) {
        self.set_inset(v);
    }
    fn set_top_inset(&mut self, v: i32) {
        self.set_top_inset(v);
    }
    fn set_show_week_numbers(&mut self, v: bool) {
        self.set_show_week_numbers(v);
    }
    fn set_date(&mut self, y: i32, m: i32, d: i32) {
        self.set_date(y, m, d);
    }
    fn set_grid_color_rgb(&mut self, r: u8, g: u8, b: u8) {
        self.set_grid_color(Srgb::new(r as i32, g as i32, b as i32));
    }
    fn set_selected_fill_color_rgb(&mut self, r: u8, g: u8, b: u8) {
        self.set_selected_fill_color(Srgb::new(r as i32, g as i32, b as i32));
    }
    fn set_selected_text_color_rgb(&mut self, r: u8, g: u8, b: u8) {
        self.set_selected_text_color(Srgb::new(r as i32, g as i32, b as i32));
    }
    fn set_today_color_rgb(&mut self, r: u8, g: u8, b: u8) {
        self.set_today_color(Srgb::new(r as i32, g as i32, b as i32));
    }
    fn set_dim_text_color_rgb(&mut self, r: u8, g: u8, b: u8) {
        self.set_dim_text_color(Srgb::new(r as i32, g as i32, b as i32));
    }
    fn set_weekends_color_rgb(&mut self, r: u8, g: u8, b: u8) {
        self.set_weekends_color(Srgb::new(r as i32, g as i32, b as i32));
    }
    fn set_disabled_color_rgb(&mut self, r: u8, g: u8, b: u8) {
        self.set_disabled_color(Srgb::new(r as i32, g as i32, b as i32));
    }
    fn set_tab_height(&mut self, v: i32) {
        self.set_tab_height(v);
    }
    fn set_tab_position(&mut self, v: i32) {
        self.set_tab_position(v);
    }
    fn set_tab_width(&mut self, v: i32) {
        self.set_tab_width(v);
    }
    fn set_current_page(&mut self, v: i32) {
        self.set_active_page(v.max(0) as usize);
    }
    fn set_position_int(&mut self, v: i32) {
        self.set_position(v);
    }
    fn set_orientation(&mut self, v: i32) {
        self.set_orientation(v);
    }
    fn set_min_size(&mut self, v: i32) {
        self.set_min_size(v);
    }
    fn set_resize_style(&mut self, v: i32) {
        self.set_resize_style(v);
    }
    fn set_auto_snap(&mut self, v: bool) {
        self.set_auto_snap(v);
    }
    fn set_size_grip(&mut self, v: bool) {
        self.set_size_grip(v);
    }
    fn set_items(&mut self, items: &[String]) {
        self.set_items(items);
    }
    fn set_grid_size(&mut self, cols: i32, rows: i32) {
        self.set_grid_size(cols, rows);
    }
    fn set_frozen_cols(&mut self, v: i32) {
        self.set_frozen_cols(v);
    }
    fn set_frozen_rows(&mut self, v: i32) {
        self.set_frozen_rows(v);
    }
    fn set_default_col_width(&mut self, v: i32) {
        self.set_default_col_width(v);
    }
    fn set_row_height(&mut self, v: i32) {
        self.set_default_row_height(v);
    }
    fn set_grid_line_width(&mut self, v: i32) {
        self.set_grid_line_width(v);
    }
    fn set_headers_visible(&mut self, v: bool) {
        self.set_headers_visible(v);
    }
    fn set_header_height(&mut self, v: i32) {
        self.set_header_height(v);
    }
    fn draw(&self, target: &mut dyn DrawTarget, styles: &mut StyleManager) {
        if !self.state.visible {
            return;
        }
        let style = resolve_style(styles, &self.state.style_name);
        let b = self.state.bounds;
        draw_polished(target, &style, b.x, b.y, b.x + b.w, b.y + b.h);
        if !self.state.text.is_empty() {
            draw_text_left(target, &style, b.x + 6, b.y + 2, b.y + 18, &self.state.text);
        }
        for child in &self.children {
            child.draw(target, styles);
        }
    }
    fn on_button_press(&mut self, x: i32, y: i32, button: u32) -> bool {
        if !self.state.contains(x, y) || !self.state.enabled {
            return false;
        }
        self.state.focused = true;
        for child in self.children.iter_mut() {
            if child.on_button_press(x, y, button) {
                return true;
            }
        }
        button_press(&mut self.state, x, y, button)
    }
    fn on_button_release(&mut self, x: i32, y: i32, button: u32) -> bool {
        for child in self.children.iter_mut() {
            if child.on_button_release(x, y, button) {
                return true;
            }
        }
        if button_release_click(&mut self.state, x, y, button) {
            self.on_click();
            true
        } else {
            false
        }
    }
    fn on_motion(&mut self, x: i32, y: i32) -> bool {
        for child in self.children.iter_mut() {
            if child.on_motion(x, y) {
                return true;
            }
        }
        false
    }
    fn on_key(&mut self, key: Key, text: Option<char>) -> bool {
        for child in self.children.iter_mut() {
            if child.on_key(key, text) {
                return true;
            }
        }
        if key_activates(&self.state, key) {
            self.on_click();
            true
        } else {
            false
        }
    }
);

// ----------------------------------------------------------------- Chart

/// Stock chart widget: wraps an `XGraph` (series + plot view) and
/// delegates draw/events to it. The `kind` is the chart kind (the
/// widget name minus the "Stock" prefix, e.g. "CandlestickChart").
pub struct ChartWidget {
    pub state: WidgetState,
    pub kind: String,
    pub click_count: u32,
    pub on_click_cb: Option<Box<dyn FnMut()>>,
    pub graph: XGraph,
    /// Annotation overlay kind (Arrow, Trendline, FibRetracement, ...).
    pub overlay: Option<String>,
    /// Annotation anchor points (bar, price); C++ `set_anchors` /
    /// `set_anchor`. Stored — the Rust chart draws no overlays yet.
    pub anchors: [(f64, f64); 3],
    /// Annotation overlay colour (C++ `set_color`); stored — the Rust
    /// chart draws no overlays yet.
    pub color: Srgb,
}

impl ChartWidget {
    pub fn new(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> ChartWidget {
        let overlay = match kind {
            "Arrow" | "Brush" | "Ellipse" | "FibExtension" | "FibRetracement"
            | "HorizontalLine" | "MeasureTool" | "ParallelChannel" | "Pitchfork"
            | "Rectangle" | "TextAnnotation" | "Trendline" | "VerticalLine" => {
                Some(kind.to_string())
            }
            _ => None,
        };
        ChartWidget {
            state: new_state(name, x, y, w, h),
            kind: kind.to_string(),
            click_count: 0,
            on_click_cb: None,
            graph: XGraph::new_widget(name, kind, x, y, w, h),
            anchors: [(0.0, 100.0), (10.0, 100.0), (20.0, 100.0)],
            color: match kind {
            "Arrow" => Srgb::new(200, 30, 30),
            "Brush" => Srgb::new(200, 30, 200),
            "Ellipse" => Srgb::new(0, 140, 120),
            "FibExtension" => Srgb::new(180, 80, 0),
            "FibRetracement" => Srgb::new(180, 120, 0),
            "HorizontalLine" => Srgb::new(0, 120, 200),
            "MeasureTool" => Srgb::new(0, 140, 120),
            "ParallelChannel" => Srgb::new(0, 120, 200),
            "Pitchfork" => Srgb::new(120, 60, 180),
            "PriceLabel" => Srgb::new(0, 120, 200),
            "Rectangle" => Srgb::new(0, 120, 200),
            "TextAnnotation" => Srgb::new(160, 90, 0),
            "Trendline" => Srgb::new(200, 30, 30),
            "VerticalLine" => Srgb::new(120, 60, 180),
                _ => Srgb::new(0, 120, 200),
            },
            overlay,
        }
    }
    pub fn new_widget(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> ChartWidget {
        ChartWidget::new(name, kind, x, y, w, h)
    }

    /// Annotation overlay kind, if this chart is an annotation widget
    /// (read-only: derived from `kind` at construction).
    pub fn get_overlay(&self) -> Option<&str> {
        self.overlay.as_deref()
    }

    /// Load OHLCV CSV text into this chart, plotting the series this
    /// kind stands for — see `docs/stock-charts-csv.md` for the per-kind
    /// table. Candles for `CandlestickChart` / `HollowCandles`, plain
    /// OHLC bars for `OHLCBarChart`, Heikin-Ashi candles, Renko bricks
    /// (brick = 1% of the first close), the close line for the line
    /// kinds, closes indexed to 100 for the comparison kinds, candles
    /// plus the VWAP line for `VWAP`, the OBV / money-flow /
    /// accumulation-distribution lines, volume bars / volume candles /
    /// the 10-bin volume profile. Returns the number of CSV rows
    /// loaded. Drawing/annotation kinds (Arrow, Trendline, ...) plot no
    /// data series and return an error.
    pub fn populate_from_csv(&mut self, text: &str) -> Result<usize, String> {
        let name = self.state.name.clone();
        match self.kind.as_str() {
            "CandlestickChart" | "HollowCandles" => {
                self.graph.load_ohlcv_csv(&name, text, true)
            }
            "OHLCBarChart" => self.graph.load_ohlcv_csv(&name, text, false),
            "HeikinAshi" => self.graph.load_heikin_ashi_csv(&name, text),
            "Renko" => self.graph.load_renko_csv(&name, text, None),
            "LineChart" | "AreaChart" | "BaselineChart" | "CorrelationView"
            | "MultiSymbolChart" | "OverlayChart" | "RatioChart" | "SpreadChart" => {
                self.graph.load_close_line_csv(&name, text)
            }
            "IndexedComparison" | "RelativePerformance" | "SectorComparison" => {
                self.graph.load_indexed_close_csv(&name, text)
            }
            "VWAP" => self.graph.load_vwap_csv(&name, text),
            "OBVChart" => self.graph.load_obv_csv(&name, text),
            "MoneyFlowChart" => self.graph.load_money_flow_csv(&name, text),
            "AccumulationDistribution" => self.graph.load_accum_dist_csv(&name, text),
            "VolumeBars" => self.graph.load_volume_csv(&name, text),
            "VolumeCandles" => self.graph.load_volume_candles_csv(&name, text),
            "VolumeProfile" => self.graph.load_volume_profile_csv(&name, text, 10),
            _ => Err(format!(
                "{} is a drawing/annotation overlay: it plots no data series, so CSV data cannot be loaded into it. Position it with set_anchor(bar, price) instead.",
                self.state.name
            )),
        }
    }

    /// Drop every plotted series and every x label.
    pub fn clear_data(&mut self) {
        self.graph.clear_data();
    }
}

archetype_impl!(ChartWidget, Archetype::Chart,
    // Phase 4 named dispatch (§2.22): colours go to the inner XGraph
    // (and to any series already present, so they repaint); view and
    // axis props go to the PlotView; anchors are stored. Props with no
    // Rust counterpart (symbol, labels, annotation-text, base-value,
    // baseline, bins, brick-size, window, the per-indicator colours)
    // stay model-only (false).
    fn set_named_color(&mut self, name: &str, c: Srgb) -> bool {
        match name {
            "grid-color" => {
                self.graph.grid_color = c;
                true
            }
            "axis-color" => {
                self.graph.axis_color = c;
                true
            }
            "line-color" => {
                self.graph.line_color = c;
                for s in &mut self.graph.series {
                    if s.kind == SeriesKind::Line {
                        s.color = c;
                    }
                }
                true
            }
            "up-color" => {
                self.graph.up_color = c;
                for s in &mut self.graph.series {
                    if matches!(s.kind, SeriesKind::OhlcBars | SeriesKind::Candlesticks) {
                        s.up_color = c;
                    }
                }
                true
            }
            "down-color" => {
                self.graph.down_color = c;
                for s in &mut self.graph.series {
                    if matches!(s.kind, SeriesKind::OhlcBars | SeriesKind::Candlesticks) {
                        s.down_color = c;
                    }
                }
                true
            }
            "candle-up-color" => {
                self.graph.candle_up_color = c;
                for s in &mut self.graph.series {
                    if s.kind == SeriesKind::Candlesticks {
                        s.up_color = c;
                    }
                }
                true
            }
            "candle-down-color" => {
                self.graph.candle_down_color = c;
                for s in &mut self.graph.series {
                    if s.kind == SeriesKind::Candlesticks {
                        s.down_color = c;
                    }
                }
                true
            }
            "annotation-color" => {
                self.graph.annotation_color = c;
                true
            }
            "text-color" => {
                self.graph.text_color = c;
                true
            }
            "color" => {
                self.color = c;
                true
            }
            _ => false,
        }
    }
    fn set_named_double(&mut self, name: &str, v: f64) -> bool {
        match name {
            "view-first" => {
                self.graph.view.first = v;
                true
            }
            "view-count" => {
                self.graph.view.count = v;
                true
            }
            _ => false,
        }
    }
    fn set_named_int(&mut self, name: &str, v: i32) -> bool {
        match name {
            "axis-width" => {
                self.graph.view.axis_w = v.max(0);
                true
            }
            "axis-height" => {
                self.graph.view.axis_h = v.max(0);
                true
            }
            "line-width" => {
                self.graph.line_width = v.max(0);
                true
            }
            _ => false,
        }
    }
    fn set_named_bool(&mut self, name: &str, v: bool) -> bool {
        match name {
            "auto-y" => {
                self.graph.view.auto_y = v;
                true
            }
            _ => false,
        }
    }
    fn set_y_range(&mut self, min: f64, max: f64) -> bool {
        self.graph.view.y_min = min;
        self.graph.view.y_max = max;
        true
    }
    fn set_anchor(&mut self, i: usize, bar: f64, price: f64) -> bool {
        if i < 3 {
            self.anchors[i] = (bar, price);
            true
        } else {
            false
        }
    }
    fn sync_bounds(&mut self) {
        let b = self.state.bounds;
        self.graph.state.bounds = b;
        self.graph.view.bounds = b;
    }
    fn load_csv_data(&mut self, csv: &str) -> Result<usize, String> {
        self.populate_from_csv(csv)
    }
    fn draw(&self, target: &mut dyn DrawTarget, styles: &mut StyleManager) {
        if !self.state.visible {
            return;
        }
        self.graph.draw(target, styles);
    }
    fn on_button_press(&mut self, x: i32, y: i32, button: u32) -> bool {
        if self.graph.on_button_press(x, y, button) {
            self.on_click();
            true
        } else {
            false
        }
    }
    fn on_button_release(&mut self, x: i32, y: i32, button: u32) -> bool {
        self.graph.on_button_release(x, y, button)
    }
    fn on_motion(&mut self, x: i32, y: i32) -> bool {
        self.graph.on_motion(x, y)
    }
    fn on_key(&mut self, key: Key, text: Option<char>) -> bool {
        self.graph.on_key(key, text)
    }
);

// ------------------------------------------------------------- Indicator

/// One indicator widget: the OHLCV series + one `fdi` def (or, for
/// the 50 widgets with no def, its own computed lines) drawn as a
/// chart with a legend and crosshair. See `indicators.rs`.
pub struct IndicatorWidget {
    pub state: WidgetState,
    pub kind: String,
    pub click_count: u32,
    pub on_click_cb: Option<Box<dyn FnMut()>>,
    pub inner: crate::indicators::IndicatorWidget,
}

impl IndicatorWidget {
    pub fn new(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> IndicatorWidget {
        IndicatorWidget {
            state: new_state(name, x, y, w, h),
            kind: kind.to_string(),
            click_count: 0,
            on_click_cb: None,
            inner: crate::indicators::IndicatorWidget::new(name, kind, x, y, w, h),
        }
    }
    pub fn new_widget(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> IndicatorWidget {
        IndicatorWidget::new(name, kind, x, y, w, h)
    }

    /// Load OHLCV CSV text into this indicator — see
    /// `crate::indicators::IndicatorWidget::populate_from_csv`.
    /// Returns the number of rows loaded.
    pub fn populate_from_csv(&mut self, text: &str) -> Result<usize, String> {
        self.inner.populate_from_csv(text)
    }

    /// Drop loaded bars and go back to the built-in demo series.
    pub fn reset_to_demo(&mut self) {
        self.inner.reset_to_demo();
    }
}

archetype_impl!(IndicatorWidget, Archetype::Indicator,
    fn sync_bounds(&mut self) {
        let b = self.state.bounds;
        self.inner.state.bounds = b;
        self.inner.view.bounds = b;
    }
    fn draw(&self, target: &mut dyn DrawTarget, styles: &mut StyleManager) {
        if !self.state.visible {
            return;
        }
        self.inner.draw(target, styles);
    }
    fn load_csv_data(&mut self, csv: &str) -> Result<usize, String> {
        self.populate_from_csv(csv)
    }
    fn on_button_press(&mut self, x: i32, y: i32, button: u32) -> bool {
        if self.inner.on_button_press(x, y, button) {
            self.on_click();
            true
        } else {
            false
        }
    }
    fn on_button_release(&mut self, x: i32, y: i32, button: u32) -> bool {
        self.inner.on_button_release(x, y, button)
    }
    fn on_motion(&mut self, x: i32, y: i32) -> bool {
        self.inner.on_motion(x, y)
    }
    fn on_key(&mut self, key: Key, text: Option<char>) -> bool {
        self.inner.on_key(key, text)
    }
);

// ------------------------------------------------------------- Instrument
//
// The Instrument archetype is really several C++ widget families that
// share one state shape (value/min/max + text) but draw completely
// differently. The old code drew the same dial + needle for all of
// them, which is why the segment displays differed ~99.9% from the
// C++ screenshots: a 7-segment LED panel is not a dial.
//
// Each branch below ports the matching C++ `widgets/components/Inst*`
// `draw()` (lightgui eb0b5fc). Two porting rules, applied throughout:
//
// * Relative geometry ports directly (e.g. the gauge face
//   `r = min(w,h)/2 - 10`, the LED `r = min(w,h)/4`). Absolute pixel
//   constants tuned for the C++ mains' canvas (720x480 for most,
//   560x280 / 420x380 / 480x380 for the needles) are scaled by
//   `sx = w / canvas_w`, `sy = h / canvas_h`, so the *relative*
//   layout survives the registry 200x90 demo geometry that
//   `pixel_diff.py` resizes to the C++ crop.
// * Demo content mirrors the C++ demo mains: values passed as
//   constructor arguments or `set_*` calls in `main_<Name>.cpp`
//   (gauges use `inst_demo_value(..., 7)`, tanks use
//   `inst_demo_level(seed)`, LED displays use their `set_value`
//   strings). The constructor defaults in the headers (e.g. the
//   AnalogGauge's 62.0) are NOT what the screenshots show.
//
// The per-kind label is the C++ constructor's `text_` default. The
// demo sets `state.text` to the registry kind, so when the text still
// equals the kind the table below applies; a designer-set text (one
// that differs from the kind) is honoured as-is.

/// C++ `xframe::inst_demo_level(seed)`: deterministic level in [5, 95].
fn inst_demo_level(seed: u32) -> f64 {
    let mut x: u64 = 0x9E3779B97F4A7C15u64 ^ (seed as u64).wrapping_mul(0xBF58476D1CE4E5B9);
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    let v = x.wrapping_mul(0x2545F4914F6CDD1D);
    (v % 9001) as f64 / 100.0 + 5.0
}

/// C++ `xframe::inst_demo_value(min, max, seed)`.
fn inst_demo_value(min: f64, max: f64, seed: u32) -> f64 {
    if max <= min {
        return min;
    }
    min + inst_demo_level(seed) / 100.0 * (max - min)
}

/// C++ `fmt(v, prec)`: fixed decimals.
fn inst_fmt(v: f64, prec: usize) -> String {
    match prec {
        0 => format!("{v:.0}"),
        1 => format!("{v:.1}"),
        _ => format!("{v:.2}"),
    }
}

/// C++ constructor default label (`text_`) for an Instrument kind.
/// `text` is the widget's current text; when the demo left it at the
/// registry kind, the C++ default applies.
fn inst_label(kind: &str, text: &str) -> String {
    if text != kind {
        return text.to_string();
    }
    match kind {
        "AnalogGauge" => "Analog".to_string(),
        "BarMeter" => "Level".to_string(),
        "Beacon" => "BEACON".to_string(),
        "DigitalReadout" => "Readout".to_string(),
        "FlowMeter" => "Flow".to_string(),
        "LedBlue" => "BLUE".to_string(),
        "LedGreen" => "GREEN".to_string(),
        "LedRed" => "RED".to_string(),
        "Manometer" => "Manometer".to_string(),
        "PanelLampAmber" => "AMBER".to_string(),
        "PanelLampBlue" => "BLUE".to_string(),
        "PanelLampGreen" => "GREEN".to_string(),
        "PanelLampRed" => "RED".to_string(),
        "PanelLampWhite" => "WHITE".to_string(),
        "PressureGauge" => "Pressure".to_string(),
        "RgbStatusLed" => "RGB".to_string(),
        "StackLight" => "STACK".to_string(),
        "TemperatureGauge" => "Temperature".to_string(),
        "VuMeter" => "VU".to_string(),
        _ => String::new(),
    }
}

/// 7-segment map, C++ `InstLedDigits*::segment_on`.
fn seg7_on(digit: u8, seg: char) -> bool {
    const SEGS: [&str; 10] = [
        "abcdef", "bc", "abdeg", "abcdg", "bcfg", "acdfg", "acdefg", "abc", "abcdefg", "abcdfg",
    ];
    if digit > 9 {
        return false;
    }
    SEGS[digit as usize].contains(seg)
}

/// One 7-segment digit, C++ `InstLedDigits*::draw_digit`.
#[allow(clippy::too_many_arguments)]
fn draw_seg7_digit(
    target: &mut dyn DrawTarget,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    t: i32,
    digit: u8,
    lit: u32,
    dim: u32,
) {
    let segs: [(char, i32, i32, i32, i32); 7] = [
        ('a', x + t, y, w - 2 * t, t),
        ('b', x + w - t, y + t, t, h / 2 - t),
        ('c', x + w - t, y + h / 2, t, h / 2 - t),
        ('d', x + t, y + h - t, w - 2 * t, t),
        ('e', x, y + h / 2, t, h / 2 - t),
        ('f', x, y + t, t, h / 2 - t),
        ('g', x + t, y + h / 2 - t / 2, w - 2 * t, t),
    ];
    for (id, sx, sy, sw, sh) in segs {
        target.set_foreground(if seg7_on(digit, id) { lit } else { dim });
        target.fill_rect(sx, sy, sw.max(1), sh.max(1));
    }
}

/// 14-segment map, C++ `InstSeg14Display*::segment_map`.
fn seg14_on(ch: char, seg: &str) -> bool {
    let segs = match ch.to_ascii_uppercase() {
        ' ' => "",
        '"' => "h j",
        '\'' => "j",
        '+' => "g1 g2 i l",
        '-' => "g1 g2",
        '/' => "j k",
        '0' => "a b c d e f",
        '1' => "b c",
        '2' => "a b d e g1 g2",
        '3' => "a b c d g1 g2",
        '4' => "b c f g1 g2",
        '5' => "a c d f g1 g2",
        '6' => "a c d e f g1 g2",
        '7' => "a b c",
        '8' => "a b c d e f g1 g2",
        '9' => "a b c d f g1 g2",
        '=' => "d g1 g2",
        'A' => "a b c e f g1 g2",
        'B' => "a b c d g1 g2 i l",
        'C' => "a d e f",
        'D' => "a b c d i l",
        'E' => "a d e f g1 g2",
        'F' => "a e f g1 g2",
        'G' => "a c d e f g1 g2",
        'H' => "b c e f g1 g2",
        'I' => "i l",
        'J' => "b c d e",
        'K' => "e f g1 j k",
        'L' => "d e f",
        'M' => "b c e f h j",
        'N' => "b c e f h m",
        'O' => "a b c d e f",
        'P' => "a b e f g1 g2",
        'Q' => "a b c d e f m",
        'R' => "a b e f g1 g2 m",
        'S' => "a c d f g1 g2",
        'T' => "a i l",
        'U' => "b c d e",
        'V' => "c e j k",
        'W' => "b c e f k m",
        'X' => "h j k m",
        'Y' => "b c f g1 g2 l",
        'Z' => "a d j k",
        '_' => "d",
        _ => return false,
    };
    segs.split(' ').any(|s| s == seg)
}

/// 16-segment map, C++ `InstSeg16Display*::segment_map`. Identical to
/// the 14-segment map except the top and bottom bars split in two
/// (`a1`/`a2`, `d1`/`d2`) and `M`/`W` gain the centre verticals.
fn seg16_on(ch: char, seg: &str) -> bool {
    let segs = match ch.to_ascii_uppercase() {
        ' ' => "",
        '"' => "h j",
        '\'' => "j",
        '+' => "g1 g2 i l",
        '-' => "g1 g2",
        '/' => "j k",
        '0' => "a1 a2 b c d1 d2 e f",
        '1' => "b c",
        '2' => "a1 a2 b d1 d2 e g1 g2",
        '3' => "a1 a2 b c d1 d2 g1 g2",
        '4' => "b c f g1 g2",
        '5' => "a1 a2 c d1 d2 f g1 g2",
        '6' => "a1 a2 c d1 d2 e f g1 g2",
        '7' => "a1 a2 b c",
        '8' => "a1 a2 b c d1 d2 e f g1 g2",
        '9' => "a1 a2 b c d1 d2 f g1 g2",
        '=' => "d1 d2 g1 g2",
        'A' => "a1 a2 b c e f g1 g2",
        'B' => "a1 a2 b c d1 d2 g1 g2 i l",
        'C' => "a1 a2 d1 d2 e f",
        'D' => "a1 a2 b c d1 d2 i l",
        'E' => "a1 a2 d1 d2 e f g1 g2",
        'F' => "a1 a2 e f g1 g2",
        'G' => "a1 a2 c d1 d2 e f g1 g2",
        'H' => "b c e f g1 g2",
        'I' => "i l",
        'J' => "b c d1 d2 e",
        'K' => "e f g1 j k",
        'L' => "d1 d2 e f",
        'M' => "b c e f h i j",
        'N' => "b c e f h m",
        'O' => "a1 a2 b c d1 d2 e f",
        'P' => "a1 a2 b e f g1 g2",
        'Q' => "a1 a2 b c d1 d2 e f m",
        'R' => "a1 a2 b e f g1 g2 m",
        'S' => "a1 a2 c d1 d2 f g1 g2",
        'T' => "a1 a2 i l",
        'U' => "b c d1 d2 e",
        'V' => "c e j k",
        'W' => "b c e f k l m",
        'X' => "h j k m",
        'Y' => "b c f g1 g2 l",
        'Z' => "a1 a2 d1 d2 j k",
        '_' => "d1 d2",
        _ => return false,
    };
    segs.split(' ').any(|s| s == seg)
}

/// One 14/16-segment character, C++ `InstSeg14Display*::draw_segment`.
/// Straight segments are filled rects; the diagonals (`h`/`j`/`k`/`m`)
/// are thick lines (the C++ draws them as polygons; `DrawTarget` has
/// no polygon fill, and a line of width `t` is the same shape).
#[allow(clippy::too_many_arguments)]
fn draw_seg_char(
    target: &mut dyn DrawTarget,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    t: i32,
    ch: char,
    seg16: bool,
    lit: u32,
    dim: u32,
) {
    const SEGS14: [&str; 14] = [
        "a", "b", "c", "d", "e", "f", "g1", "g2", "h", "i", "j", "k", "l", "m",
    ];
    const SEGS16: [&str; 16] = [
        "a1", "a2", "b", "c", "d1", "d2", "e", "f", "g1", "g2", "h", "i", "j", "k", "l", "m",
    ];
    let midx = x + w / 2;
    let midy = y + h / 2;
    let hh = (h / 2 - t).max(1);
    let hw = (w / 2 - t).max(1);
    let ids: &[&str] = if seg16 { &SEGS16 } else { &SEGS14 };
    for seg in ids {
        let on = if seg16 { seg16_on(ch, seg) } else { seg14_on(ch, seg) };
        target.set_foreground(if on { lit } else { dim });
        match *seg {
            "a" => target.fill_rect(x + t, y, (w - 2 * t).max(1), t),
            "a1" => target.fill_rect(x + t, y, hw, t),
            "a2" => target.fill_rect(midx, y, hw, t),
            "b" => target.fill_rect(x + w - t, y + t, t, hh),
            "c" => target.fill_rect(x + w - t, midy, t, hh),
            "d" => target.fill_rect(x + t, y + h - t, (w - 2 * t).max(1), t),
            "d1" => target.fill_rect(x + t, y + h - t, hw, t),
            "d2" => target.fill_rect(midx, y + h - t, hw, t),
            "e" => target.fill_rect(x, midy, t, hh),
            "f" => target.fill_rect(x, y + t, t, hh),
            "g1" => target.fill_rect(x + t, midy - t / 2, hw, t),
            "g2" => target.fill_rect(midx, midy - t / 2, hw, t),
            "i" => target.fill_rect(midx - t / 2, y + t, t, (h / 2 - 2 * t).max(1)),
            "l" => target.fill_rect(midx - t / 2, midy + t, t, (h / 2 - 2 * t).max(1)),
            "h" | "j" | "k" | "m" => {
                let (x1, y1, x2, y2) = match *seg {
                    "h" => (x + t, y + t, midx, midy - t),
                    "j" => (x + w - t, y + t, midx, midy - t),
                    "k" => (x + t, y + h - t, midx, midy + t),
                    _ => (x + w - t, y + h - t, midx, midy + t),
                };
                // Audit G5: diagonals thinner than the straight segments.
                target.set_line_width((t * 2 / 3).max(2) as u32);
                target.draw_line(x1, y1, x2, y2);
                target.set_line_width(1);
            }
            _ => {}
        }
    }
}

/// Segment-display panel, C++ `InstLedDigits*` / `InstSeg14Display*` /
/// `InstSeg16Display*::draw`: dark bezel, label, then the digit cells.
/// `cells` are the shown characters; `dp_after` is the cell index
/// after which a decimal-point dot is drawn, or -1. The segment
/// thickness follows the C++ `max(2, cell_w / 6)` but uses the smaller
/// cell dimension, so wide cells (the 200x90 registry geometry vs the
/// C++ 90..340x110 mains) keep usable vertical segments; for the
/// portrait cells the C++ mains use, `min` is `cell_w` and the
/// formula is exact.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SegKind {
    Seven,
    Fourteen,
    Sixteen,
}

#[allow(clippy::too_many_arguments)]
fn draw_segment_display(
    target: &mut dyn DrawTarget,
    _style: &Style,
    b: Rect,
    label: &str,
    cells: &[char],
    dp_after: i32,
    seg: SegKind,
    lit: u32,
    dim: u32,
    bg: u32,
    bezel: u32,
    label_col: u32,
) {
    target.set_foreground(bg);
    target.fill_rect(b.x, b.y, b.w, b.h);
    target.set_foreground(bezel);
    target.draw_rect(b.x, b.y, b.w - 1, b.h - 1);
    target.draw_rect(b.x + 2, b.y + 2, b.w - 5, b.h - 5);
    // Audit G2/G4: no label band (the label was the class name); the
    // digit cells fill 78% of the widget height, vertically centred.
    let _ = (label, label_col);
    let n = cells.len().max(1) as i32;
    let ax = b.x + 6;
    let ah = b.h * 78 / 100;
    let ay = b.y + (b.h - ah) / 2;
    let aw = b.w - 12;
    if aw >= 10 && ah >= 10 {
        let gap = 4;
        let dp_w = if dp_after >= 0 { 8 } else { 0 };
        let cell_w = (aw - gap * (n - 1) - dp_w) / n;
        let cell_h = ah;
        let t = (cell_w.min(cell_h) / 6).max(2);
        let mut cx = ax;
        for (i, ch) in cells.iter().enumerate() {
            match seg {
                SegKind::Seven => draw_seg7_digit(
                    target,
                    cx,
                    ay,
                    cell_w,
                    cell_h,
                    t,
                    ch.to_digit(10).unwrap_or(0) as u8,
                    lit,
                    dim,
                ),
                SegKind::Fourteen => {
                    draw_seg_char(target, cx, ay, cell_w, cell_h, t, *ch, false, lit, dim)
                }
                SegKind::Sixteen => {
                    draw_seg_char(target, cx, ay, cell_w, cell_h, t, *ch, true, lit, dim)
                }
            }
            cx += cell_w + gap;
            if i as i32 == dp_after {
                target.set_foreground(lit);
                target.fill_rect(cx - gap + 1, ay + cell_h - t - 1, t + 1, t + 1);
                cx += dp_w;
            }
        }
    }
}

/// C++ `InstLedDigits*::shown_digits`: the value clamped to the digit
/// range, scaled by the decimal places, zero-padded to `digits`.
/// (The C++ mains set values above the range — e.g. 42.5 on the
/// 2-digit display — and `set_value` clamps them, so the screenshots
/// show "9.9", not "42.5".)
fn led_shown_digits(value: f64, digits: u32, dp: u32) -> String {
    let mut scale = 1.0;
    for _ in 0..dp {
        scale *= 10.0;
    }
    let mut max = 1.0;
    for _ in 0..digits {
        max *= 10.0;
    }
    max -= 1.0;
    let max_v = max / scale;
    let v = value.clamp(0.0, max_v);
    let mut scaled = (v * scale).round() as i64;
    let mut cap = 1i64;
    for _ in 0..digits {
        cap *= 10;
    }
    cap -= 1;
    if scaled > cap {
        scaled = cap;
    }
    if scaled < 0 {
        scaled = 0;
    }
    let mut s = scaled.to_string();
    while s.len() < digits as usize {
        s.insert(0, '0');
    }
    s
}

/// Dial gauge, C++ `InstAnalogGauge` (shared by PressureGauge,
/// TemperatureGauge and VuMeter with their own red-tick fraction and
/// unit suffix): white background, cream face, 11 ticks with labels
/// at even ticks, red needle, hub, value + unit, label on top.
/// Absolute insets (tick length, label radius, needle length) are
/// scaled by `r / 230`, the face radius of the 720x480 C++ mains, so
/// the relative layout survives the 200x90 registry geometry.
#[allow(clippy::too_many_arguments)]
fn draw_dial_gauge(
    target: &mut dyn DrawTarget,
    style: &Style,
    b: Rect,
    label: &str,
    min: f64,
    max: f64,
    value: f64,
    red_frac: f64,
    unit: &str,
    white: u32,
    face: u32,
    ink: u32,
    red: u32,
    needle_width: i32,
) {
    target.set_foreground(white);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let cx = (b.x + b.x + b.w) / 2;
    let cy = (b.y + b.y + b.h) / 2;
    let r = (b.w.min(b.h) / 2 - 10).max(6);
    target.set_foreground(face);
    target.fill_arc(cx - r, cy - r, 2 * r, 2 * r, 0, 360 * 64);
    target.set_foreground(ink);
    target.draw_arc(cx - r, cy - r, 2 * r, 2 * r, 0, 360 * 64);
    let s = r as f64 / 230.0;
    let frac = if max > min {
        ((value - min) / (max - min)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    for i in 0..=10 {
        let f = i as f64 / 10.0;
        let ang = (225.0 - 270.0 * f).to_radians();
        let (ca, sa) = (ang.cos(), ang.sin());
        let o = (r as f64 - 4.0 * s) as i32;
        let n = (r as f64 - 12.0 * s) as i32;
        target.set_foreground(if f >= red_frac { red } else { ink });
        target.draw_line(
            cx + (o as f64 * ca) as i32,
            cy - (o as f64 * sa) as i32,
            cx + (n as f64 * ca) as i32,
            cy - (n as f64 * sa) as i32,
        );
        if i % 2 == 0 {
            let lab = inst_fmt(min + f * (max - min), 0);
            let num_cap = (r / 7).max(14);
            let num_asc = num_cap * 9 / 8;
            let lr = r as f64 - num_cap as f64 - 14.0;
            let tw = text_width_cap(target, &lab, num_cap, false);
            draw_text_at_cap(
                target,
                style,
                cx + (lr * ca) as i32 - tw / 2,
                cy - (lr * sa) as i32 + num_asc / 2,
                &lab,
                num_cap,
                false,
            );
        }
    }
    let nang = (225.0 - 270.0 * frac).to_radians();
    let (ca, sa) = (nang.cos(), nang.sin());
    let nl = (r as f64 - 14.0 * s) as i32;
    target.set_line_width((needle_width as f64 * s).round().max(1.0) as u32);
    target.set_foreground(red);
    target.draw_line(
        cx,
        cy,
        cx + (nl as f64 * ca) as i32,
        cy - (nl as f64 * sa) as i32,
    );
    target.set_line_width(1);
    target.set_foreground(ink);
    let hd = ((10.0 * s).round() as i32).max(2);
    target.fill_arc(cx - hd / 2, cy - hd / 2, hd, hd, 0, 360 * 64);
    let val = format!("{}{}", inst_fmt(value, 0), unit);
    let vw = text_width_cap(target, &val, 18, false);
    draw_text_at_cap(
        target,
        style,
        cx - vw / 2,
        cy + r - 18,
        &val,
        18,
        false,
    );
    // Audit G3: title inside the dial, below the top numerals.
    let tw = text_width_cap(target, label, 17, true);
    draw_text_at_cap(
        target,
        style,
        cx - tw / 2,
        cy - (r as f64 * 0.43) as i32,
        label,
        17,
        true,
    );
    target.set_foreground(style.line_color);
    target.draw_rect(b.x, b.y, b.w, b.h);
}

/// Vertical bar meter, C++ `InstBarMeter::draw` (default orientation
/// is vertical, `horizontal_ = false`): face, green/amber/red fill by
/// fraction, marker line, scale labels at the right (they fall
/// outside the 200x90 crop — the C++ mains are 720 wide), value
/// text on top.
fn draw_bar_meter(
    target: &mut dyn DrawTarget,
    style: &Style,
    b: Rect,
    label: &str,
    min: f64,
    max: f64,
    value: f64,
    white: u32,
    face: u32,
    ink: u32,
    green: u32,
    amber: u32,
    red: u32,
    marker_width: i32,
) {
    target.set_foreground(white);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let sx = b.w as f64 / 720.0;
    let sy = b.h as f64 / 480.0;
    let bx = b.x + (24.0 * sx) as i32;
    let by = b.y + (40.0 * sy) as i32;
    let bw = (b.w as f64 - 48.0 * sx) as i32;
    let bh = (b.h as f64 - 64.0 * sy) as i32;
    target.set_foreground(face);
    target.fill_rect(bx, by, bw, bh);
    target.set_foreground(ink);
    target.draw_rect(bx, by, bw, bh);
    let frac = if max > min {
        ((value - min) / (max - min)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let fill = (bh as f64 * frac) as i32;
    let bc = if frac < 0.7 {
        green
    } else if frac < 0.9 {
        amber
    } else {
        red
    };
    target.set_foreground(bc);
    if fill > 0 {
        target.fill_rect(bx, by + bh - fill, bw, fill);
    }
    target.set_line_width((marker_width as f64 * sx).round().max(1.0) as u32);
    target.set_foreground(ink);
    let my = by + bh - fill;
    target.draw_line(bx, my, bx + bw, my);
    target.set_line_width(1);
    for i in (0..=10).step_by(2) {
        let lab = inst_fmt(min + (i as f64 / 10.0) * (max - min), 0);
        draw_text_at_cap(
            target,
            style,
            bx + bw + 6,
            by + bh - ((i as f64 / 10.0) * bh as f64) as i32 + 9,
            &lab,
            17,
            false,
        );
    }
    let val = format!("{label}  {}", inst_fmt(value, 0));
    let vw = text_width_cap(target, &val, 19, true);
    draw_text_at_cap(target, style, b.x + (b.w - vw) / 2, b.y + (26.0 * sy) as i32, &val, 19, true);
    target.set_foreground(style.line_color);
    target.draw_rect(b.x, b.y, b.w, b.h);
}

/// Flow meter, C++ `InstFlowMeter::draw`: trapezoid funnel, scale
/// ticks + labels at the right, red ball at the fraction, value
/// text on top. The trapezoid has no polygon fill on `DrawTarget`,
/// so it is filled with horizontal scanlines (same shape).
fn draw_flow_meter(
    target: &mut dyn DrawTarget,
    style: &Style,
    b: Rect,
    label: &str,
    min: f64,
    max: f64,
    value: f64,
    white: u32,
    face: u32,
    ink: u32,
    red: u32,
) {
    target.set_foreground(white);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let sx = b.w as f64 / 720.0;
    let sy = b.h as f64 / 480.0;
    let cx = (b.x + b.x + b.w) / 2;
    let top = b.y + (34.0 * sy) as i32;
    let bot = b.y + b.h - (34.0 * sy) as i32;
    let topw = (90.0 * sx) as i32;
    let botw = (34.0 * sx) as i32;
    target.set_foreground(face);
    for y in top..=bot {
        let f = if bot > top {
            (bot - y) as f64 / (bot - top) as f64
        } else {
            0.0
        };
        let hw = (botw / 2) as f64 + f * ((topw - botw) as f64 / 2.0);
        let hw = hw as i32;
        target.fill_rect(cx - hw, y, 2 * hw, 1);
    }
    target.set_foreground(ink);
    target.draw_line(cx - topw / 2, top, cx + topw / 2, top);
    target.draw_line(cx + topw / 2, top, cx + botw / 2, bot);
    target.draw_line(cx + botw / 2, bot, cx - botw / 2, bot);
    target.draw_line(cx - botw / 2, bot, cx - topw / 2, top);
    let frac = if max > min {
        ((value - min) / (max - min)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    for i in 0..=10 {
        let f = i as f64 / 10.0;
        let gy = bot - (f * (bot - top) as f64) as i32;
        let hw = (botw / 2) as f64 + f * ((topw - botw) as f64 / 2.0);
        let hw = hw as i32;
        target.draw_line(cx + hw, gy, cx + hw + (8.0 * sx) as i32, gy);
        if i % 2 == 0 {
            let lab = inst_fmt(f * 100.0, 0);
            draw_text_at_cap(
                target,
                style,
                cx + hw + (12.0 * sx) as i32,
                gy + 9,
                &lab,
                16,
                false,
            );
        }
    }
    let fy = bot - (frac * (bot - top) as f64) as i32;
    let rx = (11.0 * sx) as i32;
    let ry = (11.0 * sy) as i32;
    target.set_foreground(red);
    target.fill_arc(cx - rx, fy - ry, 2 * rx, 2 * ry, 0, 360 * 64);
    target.set_foreground(ink);
    target.draw_arc(cx - rx, fy - ry, 2 * rx, 2 * ry, 0, 360 * 64);
    let val = format!("{label}  {} L/min", inst_fmt(value, 0));
    let vw = text_width_cap(target, &val, 18, true);
    draw_text_at_cap(target, style, b.x + (b.w - vw) / 2, b.y + (26.0 * sy) as i32, &val, 18, true);
    target.set_foreground(style.line_color);
    target.draw_rect(b.x, b.y, b.w, b.h);
}

/// U-tube manometer, C++ `InstManometer::draw`: two face columns
/// joined at the bottom, blue liquid displaced by the value, scale
/// labels at the left, value text on top.
fn draw_manometer(
    target: &mut dyn DrawTarget,
    style: &Style,
    b: Rect,
    label: &str,
    value: f64,
    white: u32,
    face: u32,
    ink: u32,
    blue: u32,
) {
    target.set_foreground(white);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let sx = b.w as f64 / 720.0;
    let sy = b.h as f64 / 480.0;
    let cx = (b.x + b.x + b.w) / 2;
    let top = b.y + (34.0 * sy) as i32;
    let bot = b.y + b.h - (34.0 * sy) as i32;
    let colw = (36.0 * sx) as i32;
    let gap = (30.0 * sx) as i32;
    let lx = cx - gap / 2 - colw;
    let rx = cx + gap / 2;
    let base_h = (18.0 * sy) as i32;
    target.set_foreground(face);
    target.fill_rect(lx, top, colw, bot - top);
    target.fill_rect(rx, top, colw, bot - top);
    target.fill_rect(lx, bot - base_h, (rx + colw) - lx, base_h);
    let mid = (top + bot) / 2;
    let dh = ((value / 50.0) * ((bot - top) as f64 / 4.0)) as i32;
    let ltop = mid + dh;
    let rtop = mid - dh;
    target.set_foreground(blue);
    target.fill_rect(lx, ltop, colw, (bot - ltop).max(0));
    target.fill_rect(rx, rtop, colw, (bot - rtop).max(0));
    target.fill_rect(lx, bot - base_h, (rx + colw) - lx, base_h);
    target.set_foreground(ink);
    target.draw_rect(lx, top, colw, bot - top);
    target.draw_rect(rx, top, colw, bot - top);
    target.draw_line(lx, bot, rx + colw, bot);
    for i in 0..=10 {
        let gy = top + ((i as f64 / 10.0) * (bot - top) as f64) as i32;
        target.draw_line(lx - (8.0 * sx) as i32, gy, lx, gy);
        if i % 2 == 0 {
            let lab = inst_fmt(50.0 - (i as f64 / 10.0) * 100.0, 0);
            draw_text_right_cap(
                target,
                style,
                lx - (12.0 * sx) as i32,
                gy + 9,
                &lab,
                16,
                false,
            );
        }
    }
    let val = format!("{label}  {} mm", inst_fmt(value, 0));
    let vw = text_width_cap(target, &val, 18, true);
    draw_text_at_cap(target, style, b.x + (b.w - vw) / 2, b.y + (26.0 * sy) as i32, &val, 18, true);
    target.set_foreground(style.line_color);
    target.draw_rect(b.x, b.y, b.w, b.h);
}

/// Digital readout, C++ `InstDigitalReadout::draw`: label on top, a
/// dark panel, and amber 7-segment digits (45x85 at the C++ size,
/// scaled to fit the panel here).
fn draw_digital_readout(
    target: &mut dyn DrawTarget,
    style: &Style,
    b: Rect,
    label: &str,
    value: f64,
    white: u32,
    dark: u32,
    ink: u32,
    amber: u32,
    amber_dim: u32,
) {
    target.set_foreground(white);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let sx = b.w as f64 / 720.0;
    let sy = b.h as f64 / 480.0;
    let tw0 = text_width_cap(target, label, 16, true);
    draw_text_at_cap(
        target,
        style,
        b.x + (b.w - tw0) / 2,
        b.y + (24.0 * sy) as i32,
        label,
        16,
        true,
    );
    let dx = b.x + (12.0 * sx) as i32;
    let dy = b.y + (30.0 * sy) as i32;
    let dw = (b.w as f64 - 24.0 * sx) as i32;
    let dh = (b.h as f64 - 42.0 * sy) as i32;
    target.set_foreground(dark);
    target.fill_rect(dx, dy, dw, dh);
    target.set_foreground(ink);
    target.draw_rect(dx, dy, dw, dh);
    let s = inst_fmt(value, 1);
    let (mut totalw, digw, digh, gap) = (0i32, 45i32, 85i32, 11i32);
    for c in s.chars() {
        totalw += match c {
            '.' => 16,
            '-' => 27,
            _ => digw + gap,
        };
    }
    totalw -= gap;
    // Audit G4: digits fill the display (C: digh = 42% of display
    // height). The old .min(1.0) cap froze them at 45x85 in a 696x438 panel.
    let scale = (dw as f64 / totalw.max(1) as f64).min(dh as f64 / digh as f64);
    let scale = scale.min(dh as f64 * 0.42 / digh as f64);
    let digw = ((digw as f64 * scale) as i32).max(2);
    let digh = ((digh as f64 * scale) as i32).max(2);
    let gap = ((gap as f64 * scale) as i32).max(1);
    let totalw = ((totalw as f64 * scale) as i32).max(1);
    let t = (digh / 10).max(6);
    let mut tx = dx + (dw - totalw) / 2;
    let ty = dy + (dh - digh) / 2;
    for c in s.chars() {
        match c {
            '.' => {
                target.set_foreground(amber);
                let d = ((11.0 * scale) as i32).max(1);
                target.fill_rect(tx, ty + digh - d, d, d);
                tx += ((16.0 * scale) as i32).max(1);
            }
            '-' => {
                target.set_foreground(amber);
                target.fill_rect(
                    tx,
                    ty + digh / 2 - ((4.0 * scale) as i32).max(1),
                    ((21.0 * scale) as i32).max(1),
                    ((8.0 * scale) as i32).max(1),
                );
                tx += ((27.0 * scale) as i32).max(1);
            }
            '0'..='9' => {
                draw_seg7_digit(
                    target,
                    tx,
                    ty,
                    digw,
                    digh,
                    t,
                    c.to_digit(10).unwrap_or(0) as u8,
                    amber,
                    amber_dim,
                );
                tx += digw + gap;
            }
            _ => {}
        }
    }
    target.set_foreground(style.line_color);
    target.draw_rect(b.x, b.y, b.w, b.h);
}

/// Round LED, C++ `InstLedRed/Green/Blue::draw`: white background,
/// dark bezel square, two grey leads, lit lens with a white
/// highlight and a halo ring, label at the bottom. `on` is the
/// demo state (the mains call `set_on(true)`).
fn draw_led(
    target: &mut dyn DrawTarget,
    style: &Style,
    b: Rect,
    label: &str,
    rgb: (u8, u8, u8),
    on: bool,
    bright: i32,
    white: u32,
    dark: u32,
    lead: u32,
) {
    let sy = b.h as f64 / 480.0;
    target.set_foreground(white);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let cx = (b.x + b.x + b.w) / 2;
    let cy = (b.y + b.y + b.h) / 2 - (16.0 * sy) as i32;
    let r = (b.w.min(b.h) / 4).max(8);
    target.set_foreground(dark);
    target.fill_rect(cx - r - 8, cy - r - 8, 2 * r + 16, 2 * r + 16);
    let lead_top = cy + r + 8;
    let lead_h = (b.y + b.h - (44.0 * sy) as i32 - lead_top).max(1);
    target.set_foreground(lead);
    target.fill_rect(cx - 10, lead_top, 4, lead_h);
    target.fill_rect(cx + 6, lead_top, 4, lead_h);
    // C lamp factor: on scales with brightness, off is 0.10.
    let f = if on {
        0.08 + 0.92 * (bright.clamp(0, 100) as f64 / 100.0)
    } else {
        0.10
    };
    let col = (((rgb.0 as f64 * f) as u32) << 16)
        | (((rgb.1 as f64 * f) as u32) << 8)
        | ((rgb.2 as f64 * f) as u32);
    target.set_foreground(col);
    target.fill_arc(cx - r, cy - r, 2 * r, 2 * r, 0, 360 * 64);
    if on {
        let hr = (r / 4).max(2);
        target.set_foreground(white);
        target.fill_arc(cx - r / 2 - hr, cy - r / 2 - hr, 2 * hr, 2 * hr, 0, 360 * 64);
        target.set_foreground(col);
        target.draw_arc(cx - r - 4, cy - r - 4, 2 * (r + 4), 2 * (r + 4), 0, 360 * 64);
    }
    let tw = text_width_cap(target, label, 28, true);
    draw_text_at_cap(target, style, cx - tw / 2, b.y + b.h - (8.0 * sy) as i32, label, 28, true);
    target.set_foreground(style.line_color);
    target.draw_rect(b.x, b.y, b.w, b.h);
}

/// Round bezel panel lamp, C++ `InstPanelLamp*::draw`: white
/// background, bezel + ring + lens circles, highlight and halo when
/// on, label at the bottom.
fn draw_panel_lamp(
    target: &mut dyn DrawTarget,
    style: &Style,
    b: Rect,
    label: &str,
    rgb: (u8, u8, u8),
    on: bool,
    bright: i32,
    white: u32,
    bezel: u32,
    ring: u32,
) {
    let sy = b.h as f64 / 480.0;
    target.set_foreground(white);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let cx = (b.x + b.x + b.w) / 2;
    let cy = (b.y + b.y + b.h) / 2 - (8.0 * sy) as i32;
    let r = (b.w.min(b.h) / 2 - 30).max(6);
    let lr = (r - 8).max(4);
    target.set_foreground(bezel);
    target.fill_arc(cx - r, cy - r, 2 * r, 2 * r, 0, 360 * 64);
    target.set_foreground(ring);
    target.fill_arc(cx - r + 3, cy - r + 3, 2 * (r - 3), 2 * (r - 3), 0, 360 * 64);
    // C lamp factor: on scales with brightness, off is 0.10.
    let f = if on {
        0.08 + 0.92 * (bright.clamp(0, 100) as f64 / 100.0)
    } else {
        0.10
    };
    let col = (((rgb.0 as f64 * f) as u32) << 16)
        | (((rgb.1 as f64 * f) as u32) << 8)
        | ((rgb.2 as f64 * f) as u32);
    target.set_foreground(col);
    target.fill_arc(cx - lr, cy - lr, 2 * lr, 2 * lr, 0, 360 * 64);
    if on {
        let hr = (lr / 4).max(2);
        target.set_foreground(white);
        target.fill_arc(cx - lr / 2 - hr, cy - lr / 2 - hr, 2 * hr, 2 * hr, 0, 360 * 64);
        target.set_foreground(col);
        target.draw_arc(cx - lr - 4, cy - lr - 4, 2 * (lr + 4), 2 * (lr + 4), 0, 360 * 64);
    }
    let tw = text_width_cap(target, label, 17, true);
    draw_text_at_cap(target, style, cx - tw / 2, b.y + b.h - (10.0 * sy) as i32, label, 17, true);
    target.set_foreground(style.line_color);
    target.draw_rect(b.x, b.y, b.w, b.h);
}

/// Beacon, C++ `InstBeacon::draw`, lit phase (as in the screenshot):
/// amber dome with highlight and rays, dark base plate carrying the
/// flash rate, label at the bottom.
fn draw_beacon(target: &mut dyn DrawTarget, style: &Style, b: Rect, label: &str,    white: u32,
    dark: u32,
    amber: u32,
    on: bool,
    bright: i32,
) {
    let sx = b.w as f64 / 720.0;
    let sy = b.h as f64 / 480.0;
    // C lamp factor: on scales with brightness, off is 0.10.
    let f = if on {
        0.08 + 0.92 * (bright.clamp(0, 100) as f64 / 100.0)
    } else {
        0.10
    };
    let amber = ((((amber >> 16) & 0xff) as f64 * f) as u32) << 16
        | ((((amber >> 8) & 0xff) as f64 * f) as u32) << 8
        | (((amber & 0xff) as f64 * f) as u32);
    target.set_foreground(white);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let cx = (b.x + b.x + b.w) / 2;
    let base_y = b.y + b.h - (72.0 * sy) as i32;
    let r = (b.w.min(b.h) / 3).max(10);
    let cy = base_y - r - (6.0 * sy) as i32;
    target.set_foreground(dark);
    target.fill_rect(
        cx - (70.0 * sx) as i32,
        base_y,
        (140.0 * sx) as i32,
        (28.0 * sy) as i32,
    );
    target.set_foreground(amber);
    target.fill_arc(cx - r, cy - r, 2 * r, 2 * r, 0, 360 * 64);
    let hr = (r / 4).max(2);
    target.set_foreground(white);
    target.fill_arc(cx - r / 2 - hr, cy - r / 2 - hr, 2 * hr, 2 * hr, 0, 360 * 64);
    target.set_foreground(amber);
    target.draw_line(
        cx + r / 2,
        cy - r / 2,
        cx + r + (40.0 * sx) as i32,
        cy - r - (30.0 * sy) as i32,
    );
    target.draw_line(
        cx + r / 2,
        cy - r / 2 + 6,
        cx + r + (40.0 * sx) as i32,
        cy - r - (24.0 * sy) as i32,
    );
    target.draw_line(
        cx + r / 2,
        cy - r / 2 - 6,
        cx + r + (40.0 * sx) as i32,
        cy - r - (36.0 * sy) as i32,
    );
    let rate = "FLASH 2 Hz";
    let twr = text_width_cap(target, rate, 16, true);
    let mut rst = style.clone();
    rst.text_color = white;
    draw_text_at_cap(target, &rst, cx - twr / 2, base_y + (21.0 * sy) as i32, rate, 16, true);
    let tw = text_width_cap(target, label, 16, true);
    draw_text_at_cap(target, style, cx - tw / 2, b.y + b.h - (8.0 * sy) as i32, label, 16, true);
    target.set_foreground(style.line_color);
    target.draw_rect(b.x, b.y, b.w, b.h);
}

/// Stack light, C++ `InstStackLight::draw`: three tiers (red lit,
/// amber off, green lit — the demo main sets red + green on), pole,
/// base, label at the bottom.
fn draw_stack_light(target: &mut dyn DrawTarget, style: &Style, b: Rect, label: &str,    white: u32,
    dark: u32,
    outline: u32,
    red: u32,
    amber: u32,
    green: u32,
    red_on: bool,
    amber_on: bool,
    green_on: bool,
    red_bright: i32,
    amber_bright: i32,
    green_bright: i32,
) {
    let sx = b.w as f64 / 720.0;
    let sy = b.h as f64 / 480.0;
    target.set_foreground(white);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let cx = (b.x + b.x + b.w) / 2;
    let tw2 = (70.0 * sx) as i32;
    let th = ((b.h - 80) / 3).max(20);
    let tier_rgb = |c: u32| -> (i32, i32, i32) {
        ((c >> 16 & 0xff) as i32, (c >> 8 & 0xff) as i32, (c & 0xff) as i32)
    };
    let (rr, rg, rb) = tier_rgb(red);
    let (ar, ag, ab) = tier_rgb(amber);
    let (gr, gg, gb) = tier_rgb(green);
    let tiers: [(i32, i32, i32, bool, i32, &str); 3] = [
        (rr, rg, rb, red_on, red_bright, "R"),
        (ar, ag, ab, amber_on, amber_bright, "A"),
        (gr, gg, gb, green_on, green_bright, "G"),
    ];
    for (i, (r, g, bl, on, bright, lab)) in tiers.iter().enumerate() {
        let y = b.y + 8 + (i as i32) * (th + 4);
        // C lamp factor per tier: on scales with that tier's brightness.
        let f = if *on {
            0.08 + 0.92 * ((*bright).clamp(0, 100) as f64 / 100.0)
        } else {
            0.10
        };
        let col = (((*r as f64 * f) as u32) << 16)
            | (((*g as f64 * f) as u32) << 8)
            | ((*bl as f64 * f) as u32);
        target.set_foreground(col);
        target.fill_rect(cx - tw2 / 2, y, tw2, th);
        target.set_foreground(outline);
        target.draw_rect(cx - tw2 / 2, y, tw2, th);
        // Audit G6: tier letter white when lit, light grey when unlit.
        let mut lst = style.clone();
        lst.text_color = if *on { white } else { 0xC8C8C8 };
        let tw = text_width_cap(target, lab, 24, false);
        draw_text_at_cap(
            target,
            &lst,
            cx - tw2 / 2 + (tw2 - tw) / 2,
            y + th / 2 + 8,
            lab,
            24,
            false,
        );
    }
    let pole_top = b.y + 8 + 2 * (th + 4) + th + 4;
    // Audit G7: base raised so the 16 px STACK title clears it.
    let pole_bot = (pole_top + 1).max(b.y + b.h - (48.0 * sy) as i32);
    target.set_foreground(dark);
    target.fill_rect(cx - 4, pole_top, 8, (pole_bot - pole_top).max(1));
    target.fill_rect(
        cx - (50.0 * sx) as i32,
        b.y + b.h - (48.0 * sy) as i32,
        (100.0 * sx) as i32,
        (12.0 * sy) as i32,
    );
    let tw = text_width_cap(target, label, 16, true);
    draw_text_at_cap(target, style, cx - tw / 2, b.y + b.h - (8.0 * sy) as i32, label, 16, true);
    target.set_foreground(style.line_color);
    target.draw_rect(b.x, b.y, b.w, b.h);
}

/// RGB status LED, C++ `InstRgbStatusLed::draw`: the demo main sets
/// red + green on, so the lens is yellow; the R/G channel squares
/// are lit, B is dark.
fn draw_rgb_led(target: &mut dyn DrawTarget, style: &Style, b: Rect, label: &str,    white: u32,
    dark: u32,
    outline: u32,
    red_ch: u32,
    green_ch: u32,
    blue_ch: u32,
    red_on: bool,
    green_on: bool,
    blue_on: bool,
    bright: i32,
) {
    let sx = b.w as f64 / 720.0;
    let sy = b.h as f64 / 480.0;
    target.set_foreground(white);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let cx = (b.x + b.x + b.w) / 2;
    let cy = (b.y + b.y + b.h) / 2 - (20.0 * sy) as i32;
    let r = (b.w.min(b.h) / 4).max(8);
    target.set_foreground(dark);
    target.fill_rect(cx - r - 8, cy - r - 8, 2 * r + 16, 2 * r + 16);
    // Lens brightness: the C factor applied to the lit lens when any
    // channel is on (off is the dark plate colour, as before).
    let lf = if red_on || green_on || blue_on {
        0.08 + 0.92 * (bright.clamp(0, 100) as f64 / 100.0)
    } else {
        0.10
    };
    let lens = (((0xff as f64 * lf) as u32) << 16) | (((0xff as f64 * lf) as u32) << 8);
    target.set_foreground(lens);
    target.fill_arc(cx - r, cy - r, 2 * r, 2 * r, 0, 360 * 64);
    let hr = (r / 4).max(2);
    target.set_foreground(white);
    target.fill_arc(cx - r / 2 - hr, cy - r / 2 - hr, 2 * hr, 2 * hr, 0, 360 * 64);
    let labs = ["R", "G", "B"];
    let on = [red_on, green_on, blue_on];
    let cols: [u32; 3] = [red_ch, green_ch, blue_ch];
    let sq = (24.0 * sx) as i32;
    let syy = b.y + b.h - (52.0 * sy) as i32;
    let cf = 0.08 + 0.92 * (bright.clamp(0, 100) as f64 / 100.0);
    for i in 0..3 {
        let sxx = cx - (39.0 * sx) as i32 + (i as i32) * (28.0 * sx) as i32;
        let ch = if on[i] {
            let c = cols[i];
            ((((c >> 16 & 0xff) as f64 * cf) as u32) << 16)
                | ((((c >> 8 & 0xff) as f64 * cf) as u32) << 8)
                | (((c & 0xff) as f64 * cf) as u32)
        } else {
            dark
        };
        target.set_foreground(ch);
        target.fill_rect(sxx, syy, sq, sq);
        target.set_foreground(outline);
        target.draw_rect(sxx, syy, sq, sq);
        let mut lst = style.clone();
        lst.text_color = white;
        draw_text_centered_cap(target, &lst, sxx, syy, sxx + sq, syy + sq, labs[i], 14, true);
    }
    let tw = text_width_cap(target, label, 16, true);
    draw_text_at_cap(target, style, cx - tw / 2, b.y + b.h - (8.0 * sy) as i32, label, 16, true);
    target.set_foreground(style.line_color);
    target.draw_rect(b.x, b.y, b.w, b.h);
}

// --- Tanks: shared palette (C++ `Inst*TankLevel*` / `InstLevel*`). ---


/// Alarm-band marker: a horizontal (or vertical) line plus its label.
#[allow(clippy::too_many_arguments)]
fn tank_mark_h(
    target: &mut dyn DrawTarget,
    style: &Style,
    x1: i32,
    x2: i32,
    gy: i32,
    col: u32,
    lab: &str,
    lab_x: i32,
) {
    target.set_foreground(col);
    target.draw_line(x1, gy, x2, gy);
    draw_text_at_cap(target, style, lab_x, gy + 9, lab, 14, true);
}

/// Vertical tank, C++ `InstVerticalTankLevel::draw`: pale tank with a
/// blue fill to the level, domed top, grid ticks + % labels at the
/// right, HI-HI/HI/LO/LO-LO alarm lines, % below, name at top-left.
fn draw_vertical_tank(
    target: &mut dyn DrawTarget,
    style: &Style,
    b: Rect,
    label: &str,
    level: f64,
    hovered: bool,
    white: u32,
    ink: u32,
    pale: u32,
    fill: u32,
    grid: u32,
    amber: u32,
    red: u32,
    hover: u32,
) {
    let sx = b.w as f64 / 720.0;
    let sy = b.h as f64 / 480.0;
    target.set_foreground(white);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let tx = b.x + (60.0 * sx) as i32;
    let ty = b.y + (30.0 * sy) as i32;
    let tw = (220.0 * sx) as i32;
    let th = ((b.h as f64 - 90.0 * sy) as i32).max(10);
    target.set_foreground(pale);
    target.fill_rect(tx, ty, tw, th);
    let fh = (th as f64 * level / 100.0) as i32;
    if fh > 0 {
        target.set_foreground(fill);
        target.fill_rect(tx, ty + th - fh, tw, fh);
    }
    target.set_foreground(ink);
    target.draw_rect(tx, ty, tw, th);
    target.draw_arc(tx, ty - (12.0 * sy) as i32, tw, (24.0 * sy) as i32, 0, 180 * 64);
    for v in (0..=100).step_by(25) {
        let gy = ty + th - (th * v / 100);
        target.set_foreground(grid);
        target.draw_line(tx + tw + 4, gy, tx + tw + (14.0 * sx) as i32, gy);
        draw_text_at_cap(
            target,
            style,
            tx + tw + (18.0 * sx) as i32,
            gy + 9,
            &v.to_string(),
            16,
            false,
        );
    }
    for (pct, col, lab) in [
        (95.0, red, "HI-HI"),
        (80.0, amber, "HI"),
        (20.0, amber, "LO"),
        (5.0, red, "LO-LO"),
    ] {
        let gy = ty + th - (th as f64 * pct / 100.0) as i32;
        tank_mark_h(
            target,
            style,
            tx,
            tx + tw,
            gy,
            col,
            lab,
            tx + tw + (52.0 * sx) as i32,
        );
    }
    let pct = format!("{}%", inst_fmt(level, 0));
    let pw2 = text_width_cap(target, &pct, 18, false);
    draw_text_at_cap(
        target,
        style,
        tx + (tw - pw2) / 2,
        ty + th + (26.0 * sy) as i32,
        &pct,
        18,
        false,
    );
    draw_text_at(target, style, b.x + 8, b.y + (16.0 * sy) as i32, label);
    target.set_foreground(if hovered { hover } else { style.line_color });
    target.draw_rect(b.x, b.y, b.w, b.h);
}

/// Horizontal tank, C++ `InstHorizontalTankLevel::draw`: pale
/// capsule with a blue fill from the left, grid ticks below, alarm
/// lines, % at the right, name at top-left.
fn draw_horizontal_tank(
    target: &mut dyn DrawTarget,
    style: &Style,
    b: Rect,
    label: &str,
    level: f64,
    hovered: bool,
    white: u32,
    ink: u32,
    pale: u32,
    fill: u32,
    grid: u32,
    amber: u32,
    red: u32,
    hover: u32,
) {
    let _sx = b.w as f64 / 720.0;
    let sy = b.h as f64 / 480.0;
    target.set_foreground(white);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let th = (150.0 * sy) as i32;
    let tx = b.x + th / 2 + 12;
    let ty = b.y + (90.0 * sy) as i32;
    let tw = (b.w - th - 24).max(10);
    // Pale capsule: body rect + two half-disc fills (audit G7: the
    // left cap no longer sticks out past the widget edge).
    target.set_foreground(pale);
    target.fill_rect(tx, ty, tw, th);
    target.fill_arc(tx - th / 2, ty, th, th, 90 * 64, 180 * 64);
    target.fill_arc(tx + tw - th / 2, ty, th, th, 270 * 64, 180 * 64);
    let fw = (tw as f64 * level / 100.0) as i32;
    if fw > 0 {
        target.set_foreground(fill);
        target.fill_rect(tx, ty, fw, th);
    }
    target.set_foreground(ink);
    target.draw_line(tx, ty, tx + tw, ty);
    target.draw_line(tx, ty + th, tx + tw, ty + th);
    target.draw_arc(tx - th / 2, ty, th, th, 90 * 64, 180 * 64);
    target.draw_arc(tx + tw - th / 2, ty, th, th, 270 * 64, 180 * 64);
    for v in (0..=100).step_by(25) {
        let gx = tx + (tw * v / 100);
        target.set_foreground(grid);
        target.draw_line(gx, ty + th + (4.0 * sy) as i32, gx, ty + th + (14.0 * sy) as i32);
        let lab = v.to_string();
        let lw = text_width_cap(target, &lab, 16, false);
        draw_text_at_cap(target, style, gx - lw / 2, ty + th + (32.0 * sy) as i32, &lab, 16, false);
    }
    for (pct, col, lab) in [
        (95.0, red, "HI-HI"),
        (80.0, amber, "HI"),
        (20.0, amber, "LO"),
        (5.0, red, "LO-LO"),
    ] {
        let gx = tx + (tw as f64 * pct / 100.0) as i32;
        target.set_foreground(col);
        target.draw_line(gx, ty, gx, ty + th);
        draw_text_at_cap(target, style, gx + 4, ty - (10.0 * sy) as i32, lab, 14, true);
    }
    let pct = format!("{}%", inst_fmt(level, 0));
    let pw = text_width_cap(target, &pct, 18, false);
    draw_text_at_cap(
        target,
        style,
        tx + (tw - pw) / 2,
        ty + th + (58.0 * sy) as i32,
        &pct,
        18,
        false,
    );
    draw_text_at(target, style, b.x + 8, b.y + (16.0 * sy) as i32, label);
    target.set_foreground(if hovered { hover } else { style.line_color });
    target.draw_rect(b.x, b.y, b.w, b.h);
}

/// Spherical tank, C++ `InstSphericalTankLevel::draw`: pale disc,
/// blue fill drawn as horizontal slices (the C++ draws 1 px lines
/// every 2 px), legs, grid ticks + alarm lines, % above, name at
/// top-left.
fn draw_spherical_tank(
    target: &mut dyn DrawTarget,
    style: &Style,
    b: Rect,
    label: &str,
    level: f64,
    hovered: bool,
    white: u32,
    ink: u32,
    pale: u32,
    fill: u32,
    grid: u32,
    amber: u32,
    red: u32,
    hover: u32,
) {
    let sx = b.w as f64 / 720.0;
    let sy = b.h as f64 / 480.0;
    target.set_foreground(white);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let cx = b.x + b.w / 2 - (30.0 * sx) as i32;
    let cy = b.y + b.h / 2 + (10.0 * sy) as i32;
    let r = (b.w.min(b.h) / 2 - (50.0 * sy) as i32).max(8);
    target.set_foreground(pale);
    target.fill_arc(cx - r, cy - r, 2 * r, 2 * r, 0, 360 * 64);
    let fill_top = cy + r - (2.0 * r as f64 * level / 100.0) as i32;
    target.set_foreground(fill);
    let mut yy = fill_top;
    while yy <= cy + r {
        let dy = (yy - cy) as f64;
        let hw = ((r as f64 * r as f64 - dy * dy).max(0.0).sqrt()) as i32;
        target.draw_line(cx - hw, yy, cx + hw, yy);
        yy += 2;
    }
    target.set_foreground(ink);
    target.draw_arc(cx - r, cy - r, 2 * r, 2 * r, 0, 360 * 64);
    target.draw_line(cx - r / 2, cy + r - 6, cx - r / 2 - (14.0 * sx) as i32, cy + r + (34.0 * sy) as i32);
    target.draw_line(cx + r / 2, cy + r - 6, cx + r / 2 + (14.0 * sx) as i32, cy + r + (34.0 * sy) as i32);
    target.draw_line(
        cx - r / 2 - (20.0 * sx) as i32,
        cy + r + (34.0 * sy) as i32,
        cx + r / 2 + (20.0 * sx) as i32,
        cy + r + (34.0 * sy) as i32,
    );
    for v in (0..=100).step_by(25) {
        let gy = cy + r - (2.0 * r as f64 * v as f64 / 100.0) as i32;
        target.set_foreground(grid);
        target.draw_line(cx + r + (4.0 * sx) as i32, gy, cx + r + (14.0 * sx) as i32, gy);
        draw_text_at_cap(
            target,
            style,
            cx + r + (18.0 * sx) as i32,
            gy + 9,
            &v.to_string(),
            16,
            false,
        );
    }
    for (pct, col, lab) in [
        (95.0, red, "HI-HI"),
        (80.0, amber, "HI"),
        (20.0, amber, "LO"),
        (5.0, red, "LO-LO"),
    ] {
        let gy = cy + r - (2.0 * r as f64 * pct / 100.0) as i32;
        target.set_foreground(col);
        target.draw_line(cx - r, gy, cx + r, gy);
        draw_text_right_cap(target, style, cx - r - (8.0 * sx) as i32, gy + 9, lab, 14, true);
    }
    let pct = format!("{}%", inst_fmt(level, 0));
    let pw2 = text_width_cap(target, &pct, 18, false);
    draw_text_at_cap(
        target,
        style,
        cx - pw2 / 2,
        cy - r - (18.0 * sy) as i32,
        &pct,
        18,
        false,
    );
    draw_text_at(target, style, b.x + 8, b.y + (16.0 * sy) as i32, label);
    target.set_foreground(if hovered { hover } else { style.line_color });
    target.draw_rect(b.x, b.y, b.w, b.h);
}

/// Narrow level column, C++ `InstLevelColumnGauge::draw`: pale
/// column with a blue fill, 10% ticks (labels at 25% steps), alarm
/// marks at the left, a red level line + marker, % below.
fn draw_level_column(
    target: &mut dyn DrawTarget,
    style: &Style,
    b: Rect,
    label: &str,
    level: f64,
    hovered: bool,
    white: u32,
    ink: u32,
    pale: u32,
    fill: u32,
    grid: u32,
    amber: u32,
    red: u32,
    hover: u32,
) {
    let sx = b.w as f64 / 720.0;
    let sy = b.h as f64 / 480.0;
    target.set_foreground(white);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let tx = b.x + (90.0 * sx) as i32;
    let ty = b.y + (40.0 * sy) as i32;
    let tw = (54.0 * sx) as i32;
    let th = (370.0 * sy) as i32;
    target.set_foreground(pale);
    target.fill_rect(tx, ty, tw, th);
    let fh = (th as f64 * level / 100.0) as i32;
    if fh > 0 {
        target.set_foreground(fill);
        target.fill_rect(tx, ty + th - fh, tw, fh);
    }
    target.set_foreground(ink);
    target.draw_rect(tx, ty, tw, th);
    for v in (0..=100).step_by(10) {
        let gy = ty + th - (th * v / 100);
        let len = if v % 25 == 0 { 14.0 } else { 7.0 };
        target.set_foreground(grid);
        target.draw_line(
            tx + tw + (4.0 * sx) as i32,
            gy,
            tx + tw + (4.0 * sx) as i32 + (len * sx) as i32,
            gy,
        );
        if v % 25 == 0 {
            draw_text_at_cap(
                target,
                style,
                tx + tw + (24.0 * sx) as i32,
                gy + 9,
                &v.to_string(),
                16,
                false,
            );
        }
    }
    for (pct, col, lab) in [
        (95.0, red, "HI-HI"),
        (80.0, amber, "HI"),
        (20.0, amber, "LO"),
        (5.0, red, "LO-LO"),
    ] {
        let gy = ty + th - (th as f64 * pct / 100.0) as i32;
        target.set_foreground(col);
        target.draw_line(tx - (6.0 * sx) as i32, gy, tx, gy);
        draw_text_right_cap(target, style, tx - (10.0 * sx) as i32, gy + 9, lab, 14, true);
    }
    let fy = ty + th - (th as f64 * level / 100.0) as i32;
    target.set_foreground(red);
    target.draw_line(tx - 2, fy, tx + tw + 2, fy);
    target.fill_rect(
        tx + tw + 2,
        fy - (5.0 * sy) as i32,
        (10.0 * sx) as i32,
        (10.0 * sy) as i32,
    );
    let pct = format!("{}%", inst_fmt(level, 0));
    let pw2 = text_width_cap(target, &pct, 18, false);
    draw_text_at_cap(
        target,
        style,
        tx + (tw - pw2) / 2,
        ty + th + (26.0 * sy) as i32,
        &pct,
        18,
        false,
    );
    draw_text_at(target, style, b.x + 8, b.y + (16.0 * sy) as i32, label);
    target.set_foreground(if hovered { hover } else { style.line_color });
    target.draw_rect(b.x, b.y, b.w, b.h);
}

/// Sight glass, C++ `InstSightGlassLevel::draw`: steel flanges top
/// and bottom, a narrow glass tube with a blue fill and a white
/// highlight stripe, scale at the left, alarm marks at the right.
fn draw_sight_glass(
    target: &mut dyn DrawTarget,
    style: &Style,
    b: Rect,
    label: &str,
    level: f64,
    hovered: bool,
    white: u32,
    ink: u32,
    pale: u32,
    fill: u32,
    grid: u32,
    amber: u32,
    red: u32,
    hover: u32,
    steel: u32,
) {
    let sx = b.w as f64 / 720.0;
    let sy = b.h as f64 / 480.0;
    target.set_foreground(white);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let tx = b.x + (120.0 * sx) as i32;
    let ty = b.y + (40.0 * sy) as i32;
    let tw = (64.0 * sx) as i32;
    let th = (360.0 * sy) as i32;
    target.set_foreground(steel);
    target.fill_rect(
        tx - (60.0 * sx) as i32,
        ty - (16.0 * sy) as i32,
        tw + (120.0 * sx) as i32,
        (12.0 * sy) as i32,
    );
    target.fill_rect(
        tx - (60.0 * sx) as i32,
        ty + th + (4.0 * sy) as i32,
        tw + (120.0 * sx) as i32,
        (12.0 * sy) as i32,
    );
    target.set_foreground(pale);
    target.fill_rect(tx, ty, tw, th);
    let fh = (th as f64 * level / 100.0) as i32;
    if fh > 0 {
        target.set_foreground(fill);
        target.fill_rect(tx, ty + th - fh, tw, fh);
    }
    target.set_foreground(white);
    target.fill_rect(tx + 6, ty + 4, 5, (th - 8).max(1));
    target.set_foreground(ink);
    target.draw_rect(tx, ty, tw, th);
    for v in (0..=100).step_by(25) {
        let gy = ty + th - (th * v / 100);
        let len = if v % 25 == 0 { 14.0 } else { 7.0 };
        target.set_foreground(grid);
        target.draw_line(
            tx - (4.0 * sx) as i32 - (len * sx) as i32,
            gy,
            tx - (4.0 * sx) as i32,
            gy,
        );
        if v % 25 == 0 {
            let lab = v.to_string();
            draw_text_right_cap(target, style, tx - (8.0 * sx) as i32, gy + 9, &lab, 16, false);
        }
    }
    for (pct, col, lab) in [
        (95.0, red, "HI-HI"),
        (80.0, amber, "HI"),
        (20.0, amber, "LO"),
        (5.0, red, "LO-LO"),
    ] {
        let gy = ty + th - (th as f64 * pct / 100.0) as i32;
        target.set_foreground(col);
        target.draw_line(tx, gy, tx + tw, gy);
        draw_text_at_cap(target, style, tx + tw + (10.0 * sx) as i32, gy + 9, lab, 14, true);
    }
    let pct = format!("{}%", inst_fmt(level, 0));
    draw_text_at_cap(
        target,
        style,
        tx + tw + (10.0 * sx) as i32,
        ty + th + (40.0 * sy) as i32,
        &pct,
        18,
        false,
    );
    draw_text_at(target, style, b.x + 8, b.y + (16.0 * sy) as i32, label);
    target.set_foreground(if hovered { hover } else { style.line_color });
    target.draw_rect(b.x, b.y, b.w, b.h);
}

/// Level transmitter, C++ `InstLevelTransmitter::draw`: a narrow
/// tank like the vertical one, plus the readout block at the right
/// (%, 4-20 mA loop value, terminals).
fn draw_level_transmitter(
    target: &mut dyn DrawTarget,
    style: &Style,
    b: Rect,
    label: &str,
    level: f64,
    hovered: bool,
    white: u32,
    ink: u32,
    pale: u32,
    fill: u32,
    grid: u32,
    amber: u32,
    red: u32,
    hover: u32,
) {
    let sx = b.w as f64 / 720.0;
    let sy = b.h as f64 / 480.0;
    target.set_foreground(white);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let tx = b.x + (80.0 * sx) as i32;
    let ty = b.y + (50.0 * sy) as i32;
    let tw = (60.0 * sx) as i32;
    let th = (320.0 * sy) as i32;
    target.set_foreground(pale);
    target.fill_rect(tx, ty, tw, th);
    let fh = (th as f64 * level / 100.0) as i32;
    if fh > 0 {
        target.set_foreground(fill);
        target.fill_rect(tx, ty + th - fh, tw, fh);
    }
    target.set_foreground(ink);
    target.draw_rect(tx, ty, tw, th);
    for v in (0..=100).step_by(25) {
        let gy = ty + th - (th * v / 100);
        target.set_foreground(grid);
        target.draw_line(tx + tw + 4, gy, tx + tw + (14.0 * sx) as i32, gy);
        draw_text_at_cap(
            target,
            style,
            tx + tw + (18.0 * sx) as i32,
            gy + 9,
            &v.to_string(),
            16,
            false,
        );
    }
    for (pct, col, lab) in [
        (95.0, red, "HI-HI"),
        (80.0, amber, "HI"),
        (20.0, amber, "LO"),
        (5.0, red, "LO-LO"),
    ] {
        let gy = ty + th - (th as f64 * pct / 100.0) as i32;
        tank_mark_h(
            target,
            style,
            tx,
            tx + tw,
            gy,
            col,
            lab,
            tx + tw + (52.0 * sx) as i32,
        );
    }
    let rx = tx + tw + (120.0 * sx) as i32;
    let pct = format!("{}%", inst_fmt(level, 0));
    draw_text_at_cap(target, style, rx, ty + (44.0 * sy) as i32, &pct, 16, true);
    // The 4-20 mA loop current tracks the level linearly.
    let ma = format!("{} mA", inst_fmt(4.0 + level / 100.0 * 16.0, 1));
    draw_text_at_cap(target, style, rx, ty + (68.0 * sy) as i32, &ma, 16, true);
    draw_text_at_cap(target, style, rx, ty + (92.0 * sy) as i32, "4-20 mA loop", 16, true);
    target.set_foreground(ink);
    target.draw_arc(rx, ty + (104.0 * sy) as i32, (24.0 * sx) as i32, (24.0 * sy) as i32, 0, 360 * 64);
    target.draw_arc(
        rx + (32.0 * sx) as i32,
        ty + (104.0 * sy) as i32,
        (24.0 * sx) as i32,
        (24.0 * sy) as i32,
        0,
        360 * 64,
    );
    draw_text_centered_cap(target, style, rx, ty + (104.0 * sy) as i32, rx + (24.0 * sx) as i32, ty + (128.0 * sy) as i32, "+", 16, true);
    draw_text_centered_cap(target, style, rx + (32.0 * sx) as i32, ty + (104.0 * sy) as i32, rx + (56.0 * sx) as i32, ty + (128.0 * sy) as i32, "-", 16, true);
    draw_text_at(target, style, b.x + 8, b.y + (16.0 * sy) as i32, label);
    target.set_foreground(if hovered { hover } else { style.line_color });
    target.draw_rect(b.x, b.y, b.w, b.h);
}

/// Open channel, C++ `InstOpenChannelLevel::draw`: a trapezoid
/// basin (pale) with blue water up to the level, a dark-blue
/// surface line, scale ticks at both sides. The trapezoid has no
/// polygon fill on `DrawTarget`, so basin and water are filled with
/// horizontal scanlines (same shape).
fn draw_open_channel(
    target: &mut dyn DrawTarget,
    style: &Style,
    b: Rect,
    label: &str,
    level: f64,
    hovered: bool,
    white: u32,
    ink: u32,
    pale: u32,
    fill: u32,
    grid: u32,
    _amber: u32,
    _red: u32,
    hover: u32,
    surface: u32,
) {
    let sx = b.w as f64 / 720.0;
    let sy = b.h as f64 / 480.0;
    target.set_foreground(white);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let tx = b.x + (60.0 * sx) as i32;
    let ty = b.y + (60.0 * sy) as i32;
    let tw = (b.w as f64 - 200.0 * sx) as i32;
    let th = (340.0 * sy) as i32;
    let inset_bot = (40.0 * sx) as i32;
    // Basin: top width tw, bottom inset 40 each side.
    target.set_foreground(pale);
    for y in ty..=(ty + th) {
        let f = if th > 0 { (y - ty) as f64 / th as f64 } else { 0.0 };
        let inset = (inset_bot as f64 * f) as i32;
        target.fill_rect(tx + inset, y, (tw - 2 * inset).max(1), 1);
    }
    let f = level / 100.0;
    let syy = ty + (th as f64 * (1.0 - f)) as i32;
    let inset = (inset_bot as f64 * (syy - ty) as f64 / th.max(1) as f64) as i32;
    if level > 0.0 {
        target.set_foreground(fill);
        for y in syy..=(ty + th) {
            let ff = if th > 0 { (y - ty) as f64 / th as f64 } else { 0.0 };
            let ins = (inset_bot as f64 * ff) as i32;
            target.fill_rect(tx + ins, y, (tw - 2 * ins).max(1), 1);
        }
    }
    target.set_foreground(ink);
    target.draw_line(tx, ty, tx + tw, ty);
    target.draw_line(tx, ty, tx + inset_bot, ty + th);
    target.draw_line(tx + tw, ty, tx + tw - inset_bot, ty + th);
    target.draw_line(tx + inset_bot, ty + th, tx + tw - inset_bot, ty + th);
    target.set_foreground(surface);
    target.draw_line(tx + inset, syy, tx + tw - inset, syy);
    for v in (0..=100).step_by(25) {
        let gy = ty + th - (th * v / 100);
        target.set_foreground(grid);
        target.draw_line(tx - (14.0 * sx) as i32, gy, tx - (4.0 * sx) as i32, gy);
        let lab = v.to_string();
        draw_text_right_cap(target, style, tx - (18.0 * sx) as i32, gy + 9, &lab, 16, false);
        target.draw_line(tx + tw + 4, gy, tx + tw + (14.0 * sx) as i32, gy);
        draw_text_at_cap(target, style, tx + tw + (18.0 * sx) as i32, gy + 9, &lab, 16, false);
    }
    let pct = format!("{}% depth", inst_fmt(level, 0));
    let pw = text_width_cap(target, &pct, 18, false);
    draw_text_at_cap(
        target,
        style,
        tx + (tw - pw) / 2,
        ty + th + (30.0 * sy) as i32,
        &pct,
        18,
        false,
    );
    draw_text_at(target, style, b.x + 8, b.y + (16.0 * sy) as i32, label);
    target.set_foreground(if hovered { hover } else { style.line_color });
    target.draw_rect(b.x, b.y, b.w, b.h);
}

/// Tank with alarm lamps, C++ `InstTankLevelAlarms::draw`: a
/// vertical tank plus one lamp per alarm band at the right (filled
/// when the band is active, outline when not).
fn draw_tank_alarms(
    target: &mut dyn DrawTarget,
    style: &Style,
    b: Rect,
    label: &str,
    level: f64,
    hovered: bool,
    white: u32,
    ink: u32,
    pale: u32,
    fill: u32,
    grid: u32,
    amber: u32,
    red: u32,
    hover: u32,
) {
    let sx = b.w as f64 / 720.0;
    let sy = b.h as f64 / 480.0;
    target.set_foreground(white);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let tx = b.x + (60.0 * sx) as i32;
    let ty = b.y + (30.0 * sy) as i32;
    let tw = (180.0 * sx) as i32;
    let th = (390.0 * sy) as i32;
    target.set_foreground(pale);
    target.fill_rect(tx, ty, tw, th);
    let fh = (th as f64 * level / 100.0) as i32;
    if fh > 0 {
        target.set_foreground(fill);
        target.fill_rect(tx, ty + th - fh, tw, fh);
    }
    target.set_foreground(ink);
    target.draw_rect(tx, ty, tw, th);
    for v in (0..=100).step_by(25) {
        let gy = ty + th - (th * v / 100);
        target.set_foreground(grid);
        target.draw_line(tx + tw + 4, gy, tx + tw + (14.0 * sx) as i32, gy);
        draw_text_at_cap(
            target,
            style,
            tx + tw + (18.0 * sx) as i32,
            gy + 9,
            &v.to_string(),
            16,
            false,
        );
    }
    for (pct, col, lab, active) in [
        (95.0, red, "HI-HI", level >= 95.0),
        (80.0, amber, "HI", level >= 80.0),
        (20.0, amber, "LO", level <= 20.0),
        (5.0, red, "LO-LO", level <= 5.0),
    ] {
        let gy = ty + th - (th as f64 * pct / 100.0) as i32;
        target.set_foreground(col);
        target.draw_line(tx, gy, tx + tw, gy);
        let lx = tx + tw + (64.0 * sx) as i32;
        let ls = (16.0 * sx) as i32;
        if active {
            target.fill_arc(lx, gy - (7.0 * sy) as i32, ls, ls, 0, 360 * 64);
        } else {
            target.draw_arc(lx, gy - (7.0 * sy) as i32, ls, ls, 0, 360 * 64);
        }
        draw_text_at_cap(target, style, lx + (20.0 * sx) as i32, gy + 9, lab, 14, true);
    }
    let pct = format!("{}%", inst_fmt(level, 0));
    let pw2 = text_width_cap(target, &pct, 18, false);
    draw_text_at_cap(
        target,
        style,
        tx + (tw - pw2) / 2,
        ty + th + (26.0 * sy) as i32,
        &pct,
        18,
        false,
    );
    draw_text_at(target, style, b.x + 8, b.y + (16.0 * sy) as i32, label);
    target.set_foreground(if hovered { hover } else { style.line_color });
    target.draw_rect(b.x, b.y, b.w, b.h);
}

// --- Needles: pivot gauges with a dB / linear scale arc. ---

/// VU meter needle gauge, C++ `InstNeedleVu::draw`: grey panel,
/// cream face, a -45..+45 deg dB scale arc (black to 0 VU, red
/// above), ticks + labels, a thin black needle with a short tail,
/// hub, "VU" + name. The needle polygon is a thick line here
/// (`DrawTarget` has no polygon fill).
fn draw_needle_vu(
    target: &mut dyn DrawTarget,
    style: &Style,
    b: Rect,
    label: &str,
    value: f64,
    panel: u32,
    face: u32,
    bezel: u32,
    tick: u32,
    red: u32,
    needle: u32,
) {
    target.set_foreground(panel);
    target.fill_rect(b.x, b.y, b.w, b.h);
    target.set_foreground(face);
    target.fill_rect(b.x + 6, b.y + 6, b.w - 12, b.h - 12);
    target.set_foreground(bezel);
    target.draw_rect(b.x + 6, b.y + 6, b.w - 13, b.h - 13);
    let px = b.x + b.w / 2;
    let py = b.y + b.h - 14;
    let r = ((b.w.min(b.h) as f64 * 0.72) as i32).max(10);
    let s = r as f64 / 273.0;
    const KDB: [f64; 10] = [-20.0, -10.0, -7.0, -5.0, -3.0, -1.0, 0.0, 1.0, 2.0, 3.0];
    const KFR: [f64; 10] = [0.00, 0.28, 0.38, 0.47, 0.56, 0.68, 0.78, 0.86, 0.93, 1.00];
    let vu_fraction = |v: f64| -> f64 {
        if v <= KDB[0] {
            return KFR[0];
        }
        if v >= KDB[9] {
            return KFR[9];
        }
        for i in 0..9 {
            if v >= KDB[i] && v <= KDB[i + 1] {
                let f = (v - KDB[i]) / (KDB[i + 1] - KDB[i]);
                return KFR[i] + f * (KFR[i + 1] - KFR[i]);
            }
        }
        KFR[9]
    };
    for i in 0..10 {
        let f0 = vu_fraction(KDB[i]);
        let f1 = if i == 9 { f0 } else { vu_fraction(KDB[i + 1]) };
        let col = if KDB[i] >= 0.0 { red } else { tick };
        let mut prev: Option<(i32, i32)> = None;
        for step in 0..=8 {
            let f = f0 + (f1 - f0) * step as f64 / 8.0;
            let a = (-45.0 + 90.0 * f).to_radians();
            let x = px + (r as f64 * a.sin()) as i32;
            let y = py - (r as f64 * a.cos()) as i32;
            if let Some((px0, py0)) = prev {
                target.set_foreground(col);
                target.draw_line(px0, py0, x, y);
            }
            prev = Some((x, y));
        }
        let a = (-45.0 + 90.0 * f0).to_radians();
        let (sa, ca) = (a.sin(), a.cos());
        let tx0 = px + ((r as f64 - 10.0 * s) * sa) as i32;
        let ty0 = py + ((r as f64 - 10.0 * s) * -ca) as i32;
        let tx1 = px + (r as f64 * sa) as i32;
        let ty1 = py + (r as f64 * -ca) as i32;
        target.set_foreground(col);
        target.draw_line(tx0, ty0, tx1, ty1);
        let lab = if KDB[i] > 0.0 {
            format!("+{}", KDB[i] as i32)
        } else {
            format!("{}", KDB[i] as i32)
        };
        let mut nst = style.clone();
        if KDB[i] >= 0.0 {
            nst.text_color = red;
        }
        let tw = text_width_cap(target, &lab, 17, false);
        draw_text_at_cap(
            target,
            &nst,
            px + ((r as f64 - 38.0 * s) * sa) as i32 - tw / 2,
            py + ((r as f64 - 38.0 * s) * -ca) as i32 + 9,
            &lab,
            17,
            false,
        );
    }
    let frac = vu_fraction(value);
    let a = (-45.0 + 90.0 * frac).to_radians();
    let (dx, dy) = (a.sin(), -a.cos());
    let tip_x = px + ((r as f64 - 4.0 * s) * dx) as i32;
    let tip_y = py + ((r as f64 - 4.0 * s) * dy) as i32;
    let tail_x = px - (12.0 * s * dx) as i32;
    let tail_y = py - (12.0 * s * dy) as i32;
    target.set_line_width(2);
    target.set_foreground(needle);
    target.draw_line(tail_x, tail_y, tip_x, tip_y);
    target.set_line_width(1);
    target.set_foreground(bezel);
    let hd = ((14.0 * s).round() as i32).max(3);
    target.fill_arc(px - hd / 2, py - hd / 2, hd, hd, 0, 360 * 64);
    let tw = text_width_cap(target, "VU", 20, true);
    draw_text_at_cap(target, style, px - tw / 2, py - r + (96.0 * s) as i32, "VU", 20, true);
    // Audit G2: the class-name caption is removed from the scale area
    // (the `label` draw is deleted outright, as in C++).
    let _ = label;
}

/// Generic pivot needle gauge for Edgewise (-50..+50 deg),
/// KnifeEdge (-120..+120) and Tapered (-135..+135): the C++ heads
/// share the panel/face/bezel structure with `NeedleVu` but each
/// has its own scale geometry; this draws the same composition —
/// panel, face, scale arc with 0/25/50/75/100 ticks and labels, thin
/// needle + hub — with the kind's own sweep and value.
#[allow(clippy::too_many_arguments)]
fn draw_needle_generic(
    target: &mut dyn DrawTarget,
    style: &Style,
    b: Rect,
    label: &str,
    min: f64,
    max: f64,
    value: f64,
    sweep: f64,
    panel: u32,
    face: u32,
    bezel: u32,
    tick: u32,
    red: u32,
    needle: u32,
) {
    target.set_foreground(panel);
    target.fill_rect(b.x, b.y, b.w, b.h);
    target.set_foreground(face);
    target.fill_rect(b.x + 6, b.y + 6, b.w - 12, b.h - 12);
    target.set_foreground(bezel);
    target.draw_rect(b.x + 6, b.y + 6, b.w - 13, b.h - 13);
    // Audit: KnifeEdge (240 deg) and Tapered (270 deg) cannot use the
    // bottom pivot — their +/-120 deg / +/-135 deg numerals fall below
    // the widget. Like C++ they use a centre pivot, r = min(w,h)/2 - 14.
    // Edgewise (100 deg) keeps the bottom pivot.
    let (px, py, r) = if sweep > 180.0 {
        let cx = b.x + b.w / 2;
        let cy = b.y + b.h / 2 + 6;
        (cx, cy, ((b.w.min(b.h) / 2) - 14).max(10))
    } else {
        (
            b.x + b.w / 2,
            b.y + b.h - 14,
            ((b.w.min(b.h) as f64 * 0.72) as i32).max(10),
        )
    };
    let s = r as f64 / 273.0;
    let frac = if max > min {
        ((value - min) / (max - min)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let half = sweep / 2.0;
    // Scale arc + ticks.
    let mut prev: Option<(i32, i32)> = None;
    for step in 0..=40 {
        let f = step as f64 / 40.0;
        let a = (-half + sweep * f).to_radians();
        let x = px + (r as f64 * a.sin()) as i32;
        let y = py - (r as f64 * a.cos()) as i32;
        if let Some((px0, py0)) = prev {
            target.set_foreground(tick);
            target.draw_line(px0, py0, x, y);
        }
        prev = Some((x, y));
    }
    for i in 0..=4 {
        let f = i as f64 / 4.0;
        let a = (-half + sweep * f).to_radians();
        let (sa, ca) = (a.sin(), a.cos());
        let tx0 = px + ((r as f64 - 10.0 * s) * sa) as i32;
        let ty0 = py + ((r as f64 - 10.0 * s) * -ca) as i32;
        let tx1 = px + (r as f64 * sa) as i32;
        let ty1 = py + (r as f64 * -ca) as i32;
        target.set_foreground(if f >= 0.99 { red } else { tick });
        target.draw_line(tx0, ty0, tx1, ty1);
        let lab = inst_fmt(min + f * (max - min), 0);
        let num_cap = (r / 7).max(14);
        let num_asc = num_cap * 9 / 8;
        let tw = text_width_cap(target, &lab, num_cap, false);
        draw_text_at_cap(
            target,
            style,
            px + ((r as f64 - num_cap as f64 - 12.0 * s) * sa) as i32 - tw / 2,
            py + ((r as f64 - num_cap as f64 - 12.0 * s) * -ca) as i32 + num_asc / 2,
            &lab,
            num_cap,
            false,
        );
    }
    let a = (-half + sweep * frac).to_radians();
    let (dx, dy) = (a.sin(), -a.cos());
    let tip_x = px + ((r as f64 - 4.0 * s) * dx) as i32;
    let tip_y = py + ((r as f64 - 4.0 * s) * dy) as i32;
    let tail_x = px - (12.0 * s * dx) as i32;
    let tail_y = py - (12.0 * s * dy) as i32;
    target.set_line_width(2);
    target.set_foreground(needle);
    target.draw_line(tail_x, tail_y, tip_x, tip_y);
    target.set_line_width(1);
    target.set_foreground(bezel);
    let hd = ((14.0 * s).round() as i32).max(3);
    target.fill_arc(px - hd / 2, py - hd / 2, hd, hd, 0, 360 * 64);
    if !label.is_empty() {
        let tw2 = text_width_cap(target, label, 16, true);
        draw_text_at_cap(target, style, px - tw2 / 2, py - r + (34.0 * s) as i32, label, 16, true);
    }
}

/// Instrumentation widget (gauge, meter, lamp, valve, ...).
/// The value/min/max and the segment-display string mirror the
/// C++ demo mains (see the module docs above); `display_text` holds
/// the Seg14/Seg16 string value.
pub struct InstrumentWidget {
    pub state: WidgetState,
    pub kind: String,
    pub click_count: u32,
    pub on_click_cb: Option<Box<dyn FnMut()>>,
    pub unit: String,
    pub display_text: String,
    // -- Colours (Srgb, C++ `*_color_` members; defaults are the values
    //    the draw functions hardcoded before this pass). Fields whose
    //    default varies by kind are set in `new()` below.
    pub white_color: Srgb,
    pub face_color: Srgb,
    pub ink_color: Srgb,
    pub red_color: Srgb,
    pub amber_color: Srgb,
    pub green_color: Srgb,
    pub blue_color: Srgb,
    pub dark_color: Srgb,
    pub lead_color: Srgb,
    pub bezel_color: Srgb,
    pub ring_color: Srgb,
    pub outline_color: Srgb,
    pub panel_color: Srgb,
    pub tick_color: Srgb,
    pub needle_color: Srgb,
    pub pale_color: Srgb,
    pub fill_color: Srgb,
    pub grid_color: Srgb,
    pub hover_color: Srgb,
    pub beacon_color: Srgb,
    pub steel_color: Srgb,
    pub surface_color: Srgb,
    pub seg_bg_color: Srgb,
    pub seg_bezel_color: Srgb,
    pub seg_label_color: Srgb,
    pub seg7_lit_color: Srgb,
    pub seg7_dim_color: Srgb,
    pub seg14_lit_color: Srgb,
    pub seg14_dim_color: Srgb,
    pub seg16_lit_color: Srgb,
    pub seg16_dim_color: Srgb,
    pub segment_on_color: Srgb,
    pub segment_off_color: Srgb,
    pub led_color: Srgb,
    pub lamp_color: Srgb,
    pub stack_red_color: Srgb,
    pub stack_amber_color: Srgb,
    pub stack_green_color: Srgb,
    pub red_channel_color: Srgb,
    pub green_channel_color: Srgb,
    pub blue_channel_color: Srgb,
    /// Lamp on/off (Led / PanelLamp / Beacon; C++ `set_on`).
    pub on: bool,
    /// Stack-light tier on/off (C++ `set_red` / `set_amber` / `set_green`).
    pub stack_red_on: bool,
    pub stack_amber_on: bool,
    pub stack_green_on: bool,
    /// RGB-LED channel on/off (C++ `set_red` / `set_green` / `set_blue`).
    pub red_on: bool,
    pub green_on: bool,
    pub blue_on: bool,
    /// Dial needle width (C++ `InstAnalogGauge::needle_line_width_`, 3;
    /// the Rust draw scales it by the gauge radius factor).
    pub needle_line_width: i32,
    /// Bar-meter marker width (C++ `InstBarMeter::marker_line_width_`, 3;
    /// the Rust draw scales it by the horizontal factor).
    pub marker_line_width: i32,
    /// Lamp brightness 0..=100 (C++ `set_brightness`; Led / PanelLamp /
    /// Beacon / RgbStatusLed). The draws scale the lit colour by
    /// `0.08 + 0.92 * brightness / 100` when on, 0.10 when off.
    pub brightness: i32,
    /// LedDigits decimal places (C++ `set_decimal_places`; LedDigits1 = 0,
    /// LedDigits2-6 = 1).
    pub decimal_places: i32,
    /// Stack-light per-tier brightness 0..=100 (C++
    /// `set_red/amber/green_brightness`).
    pub stack_red_brightness: i32,
    pub stack_amber_brightness: i32,
    pub stack_green_brightness: i32,
}

impl InstrumentWidget {
    pub fn new(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> InstrumentWidget {
        let mut state = new_state(name, x, y, w, h);
        let mut display_text = String::new();
        // (min, max, value) from the C++ demo mains.
        let (min, max, value) = match kind {
            "AnalogGauge" | "BarMeter" | "FlowMeter" => {
                (0.0, 100.0, inst_demo_value(0.0, 100.0, 7))
            }
            "DigitalReadout" => (0.0, 999.9, inst_demo_value(0.0, 999.9, 7)),
            "Manometer" => (-50.0, 50.0, inst_demo_value(-50.0, 50.0, 7)),
            "PressureGauge" => (0.0, 300.0, inst_demo_value(0.0, 300.0, 7)),
            "TemperatureGauge" => (-20.0, 200.0, inst_demo_value(-20.0, 200.0, 7)),
            "VuMeter" => (-20.0, 3.0, inst_demo_value(-20.0, 3.0, 7)),
            "NeedleEdgewise" | "NeedleKnifeEdge" | "NeedleTapered" => {
                (0.0, 100.0, inst_demo_value(0.0, 100.0, 42))
            }
            "NeedleVu" => (-20.0, 3.0, inst_demo_value(-20.0, 3.0, 42)),
            "HorizontalTankLevel" => (0.0, 100.0, inst_demo_level(43)),
            "VerticalTankLevel" => (0.0, 100.0, inst_demo_level(42)),
            "SphericalTankLevel" => (0.0, 100.0, inst_demo_level(44)),
            "SightGlassLevel" => (0.0, 100.0, inst_demo_level(45)),
            "LevelColumnGauge" => (0.0, 100.0, inst_demo_level(46)),
            "TankLevelAlarms" => (0.0, 100.0, inst_demo_level(47)),
            "OpenChannelLevel" => (0.0, 100.0, inst_demo_level(48)),
            "LevelTransmitter" => (0.0, 100.0, inst_demo_level(49)),
            "LedDigits1" => (0.0, 9.0, 7.0),
            "LedDigits2" => (0.0, 9.9, 42.5),
            "LedDigits3" => (0.0, 99.9, 123.4),
            "LedDigits4" => (0.0, 999.9, 123.4),
            "LedDigits5" => (0.0, 9999.9, 1234.5),
            "LedDigits6" => (0.0, 99999.9, 12345.6),
            _ => (0.0, 100.0, 0.0),
        };
        if let Some(n) = kind
            .strip_prefix("Seg14Display")
            .or_else(|| kind.strip_prefix("Seg16Display"))
        {
            display_text = match n {
                "1" => {
                    if kind.starts_with("Seg14") {
                        "A".to_string()
                    } else {
                        "M".to_string()
                    }
                }
                "2" => {
                    if kind.starts_with("Seg14") {
                        "42".to_string()
                    } else {
                        "MW".to_string()
                    }
                }
                "3" => {
                    if kind.starts_with("Seg14") {
                        "ABC".to_string()
                    } else {
                        "MWM".to_string()
                    }
                }
                "4" => {
                    if kind.starts_with("Seg14") {
                        "HELL".to_string()
                    } else {
                        "MWMW".to_string()
                    }
                }
                "5" => {
                    if kind.starts_with("Seg14") {
                        "HELLO".to_string()
                    } else {
                        "MWMWM".to_string()
                    }
                }
                _ => {
                    if kind.starts_with("Seg14") {
                        "ABC123".to_string()
                    } else {
                        "MWMWMW".to_string()
                    }
                }
            };
        }
        state.min = min;
        state.max = max;
        state.value = value;
        // Per-kind colour defaults (the values the draw code hardcoded).
        let is_tank = matches!(
            kind,
            "VerticalTankLevel"
                | "HorizontalTankLevel"
                | "SphericalTankLevel"
                | "LevelColumnGauge"
                | "SightGlassLevel"
                | "LevelTransmitter"
                | "OpenChannelLevel"
                | "TankLevelAlarms"
        );
        let is_needle_vu = kind == "NeedleVu";
        let is_needle_generic = matches!(
            kind,
            "NeedleEdgewise" | "NeedleKnifeEdge" | "NeedleTapered"
        );
        let face_color = if is_needle_vu {
            Srgb::new(248, 238, 205)
        } else if is_needle_generic {
            Srgb::new(250, 250, 248)
        } else {
            Srgb::new(245, 245, 240)
        };
        let panel_color = if is_needle_generic {
            Srgb::new(232, 232, 232)
        } else {
            Srgb::new(226, 226, 226)
        };
        let bezel_color = if is_needle_vu || is_needle_generic {
            Srgb::new(50, 50, 50)
        } else {
            Srgb::new(70, 70, 70)
        };
        let ink_color = if is_tank {
            Srgb::new(60, 60, 60)
        } else {
            Srgb::new(40, 40, 40)
        };
        let amber_color = if is_tank {
            Srgb::new(220, 150, 0)
        } else {
            Srgb::new(255, 176, 0)
        };
        let dark_color = if kind == "DigitalReadout" {
            Srgb::new(30, 30, 30)
        } else {
            Srgb::new(40, 40, 40)
        };
        let led_color = match kind {
            "LedGreen" => Srgb::new(30, 200, 60),
            "LedBlue" => Srgb::new(40, 120, 230),
            _ => Srgb::new(220, 30, 30),
        };
        let lamp_color = match kind {
            "PanelLampBlue" => Srgb::new(40, 120, 230),
            "PanelLampGreen" => Srgb::new(30, 200, 60),
            "PanelLampRed" => Srgb::new(220, 30, 30),
            "PanelLampWhite" => Srgb::new(235, 235, 235),
            _ => Srgb::new(230, 160, 20),
        };
        InstrumentWidget {
            state,
            kind: kind.to_string(),
            click_count: 0,
            on_click_cb: None,
            unit: String::new(),
            display_text,
            white_color: Srgb::new(255, 255, 255),
            face_color,
            ink_color,
            red_color: Srgb::new(200, 30, 30),
            amber_color,
            green_color: Srgb::new(0, 150, 0),
            blue_color: Srgb::new(30, 120, 200),
            dark_color,
            lead_color: Srgb::new(120, 120, 120),
            bezel_color,
            ring_color: Srgb::new(160, 160, 160),
            outline_color: Srgb::new(60, 60, 60),
            panel_color,
            tick_color: Srgb::new(20, 20, 20),
            needle_color: Srgb::new(15, 15, 15),
            pale_color: Srgb::new(235, 242, 248),
            fill_color: Srgb::new(40, 120, 200),
            grid_color: Srgb::new(210, 210, 210),
            hover_color: Srgb::new(255, 170, 0),
            beacon_color: Srgb::new(230, 160, 20),
            steel_color: Srgb::new(150, 150, 150),
            surface_color: Srgb::new(20, 80, 160),
            seg_bg_color: Srgb::new(12, 12, 14),
            seg_bezel_color: Srgb::new(58, 58, 62),
            seg_label_color: Srgb::new(170, 170, 170),
            seg7_lit_color: Srgb::new(255, 60, 35),
            seg7_dim_color: Srgb::new(24, 15, 13),
            seg14_lit_color: Srgb::new(255, 176, 0),
            seg14_dim_color: Srgb::new(26, 20, 10),
            seg16_lit_color: Srgb::new(255, 176, 0),
            seg16_dim_color: Srgb::new(26, 20, 10),
            segment_on_color: Srgb::new(255, 176, 0),
            segment_off_color: Srgb::new(56, 48, 20),
            led_color,
            lamp_color,
            stack_red_color: Srgb::new(220, 30, 30),
            stack_amber_color: Srgb::new(230, 160, 20),
            stack_green_color: Srgb::new(30, 200, 60),
            red_channel_color: Srgb::new(220, 30, 30),
            green_channel_color: Srgb::new(30, 200, 60),
            blue_channel_color: Srgb::new(40, 120, 230),
            on: true,
            stack_red_on: true,
            stack_amber_on: false,
            stack_green_on: true,
            red_on: true,
            green_on: true,
            blue_on: false,
            needle_line_width: 3,
            marker_line_width: 3,
            brightness: 100,
            decimal_places: if kind == "LedDigits1" {
                0
            } else if kind.starts_with("LedDigits") {
                1
            } else {
                0
            },
            stack_red_brightness: 100,
            stack_amber_brightness: 100,
            stack_green_brightness: 100,
        }
    }
    pub fn new_widget(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> InstrumentWidget {
        InstrumentWidget::new(name, kind, x, y, w, h)
    }

    fn led_rgb(&self) -> (u8, u8, u8) {
        (self.led_color.r as u8, self.led_color.g as u8, self.led_color.b as u8)
    }
    fn lamp_rgb(&self) -> (u8, u8, u8) {
        (self.lamp_color.r as u8, self.lamp_color.g as u8, self.lamp_color.b as u8)
    }

    pub fn get_white_color(&self) -> Srgb {
        self.white_color
    }
    pub fn set_white_color(&mut self, c: Srgb) {
        self.white_color = c;
    }
    pub fn get_face_color(&self) -> Srgb {
        self.face_color
    }
    pub fn set_face_color(&mut self, c: Srgb) {
        self.face_color = c;
    }
    pub fn get_ink_color(&self) -> Srgb {
        self.ink_color
    }
    pub fn set_ink_color(&mut self, c: Srgb) {
        self.ink_color = c;
    }
    pub fn get_red_color(&self) -> Srgb {
        self.red_color
    }
    pub fn set_red_color(&mut self, c: Srgb) {
        self.red_color = c;
    }
    pub fn get_amber_color(&self) -> Srgb {
        self.amber_color
    }
    pub fn set_amber_color(&mut self, c: Srgb) {
        self.amber_color = c;
    }
    pub fn get_green_color(&self) -> Srgb {
        self.green_color
    }
    pub fn set_green_color(&mut self, c: Srgb) {
        self.green_color = c;
    }
    pub fn get_blue_color(&self) -> Srgb {
        self.blue_color
    }
    pub fn set_blue_color(&mut self, c: Srgb) {
        self.blue_color = c;
    }
    pub fn get_dark_color(&self) -> Srgb {
        self.dark_color
    }
    pub fn set_dark_color(&mut self, c: Srgb) {
        self.dark_color = c;
    }
    pub fn get_lead_color(&self) -> Srgb {
        self.lead_color
    }
    pub fn set_lead_color(&mut self, c: Srgb) {
        self.lead_color = c;
    }
    pub fn get_bezel_color(&self) -> Srgb {
        self.bezel_color
    }
    pub fn set_bezel_color(&mut self, c: Srgb) {
        self.bezel_color = c;
    }
    pub fn get_ring_color(&self) -> Srgb {
        self.ring_color
    }
    pub fn set_ring_color(&mut self, c: Srgb) {
        self.ring_color = c;
    }
    pub fn get_outline_color(&self) -> Srgb {
        self.outline_color
    }
    pub fn set_outline_color(&mut self, c: Srgb) {
        self.outline_color = c;
    }
    pub fn get_panel_color(&self) -> Srgb {
        self.panel_color
    }
    pub fn set_panel_color(&mut self, c: Srgb) {
        self.panel_color = c;
    }
    pub fn get_tick_color(&self) -> Srgb {
        self.tick_color
    }
    pub fn set_tick_color(&mut self, c: Srgb) {
        self.tick_color = c;
    }
    pub fn get_needle_color(&self) -> Srgb {
        self.needle_color
    }
    pub fn set_needle_color(&mut self, c: Srgb) {
        self.needle_color = c;
    }
    pub fn get_pale_color(&self) -> Srgb {
        self.pale_color
    }
    pub fn set_pale_color(&mut self, c: Srgb) {
        self.pale_color = c;
    }
    pub fn get_fill_color(&self) -> Srgb {
        self.fill_color
    }
    pub fn set_fill_color(&mut self, c: Srgb) {
        self.fill_color = c;
    }
    pub fn get_grid_color(&self) -> Srgb {
        self.grid_color
    }
    pub fn set_grid_color(&mut self, c: Srgb) {
        self.grid_color = c;
    }
    pub fn get_hover_color(&self) -> Srgb {
        self.hover_color
    }
    pub fn set_hover_color(&mut self, c: Srgb) {
        self.hover_color = c;
    }
    pub fn get_beacon_color(&self) -> Srgb {
        self.beacon_color
    }
    pub fn set_beacon_color(&mut self, c: Srgb) {
        self.beacon_color = c;
    }
    pub fn get_steel_color(&self) -> Srgb {
        self.steel_color
    }
    pub fn set_steel_color(&mut self, c: Srgb) {
        self.steel_color = c;
    }
    pub fn get_surface_color(&self) -> Srgb {
        self.surface_color
    }
    pub fn set_surface_color(&mut self, c: Srgb) {
        self.surface_color = c;
    }
    pub fn get_seg_bg_color(&self) -> Srgb {
        self.seg_bg_color
    }
    pub fn set_seg_bg_color(&mut self, c: Srgb) {
        self.seg_bg_color = c;
    }
    pub fn get_seg_bezel_color(&self) -> Srgb {
        self.seg_bezel_color
    }
    pub fn set_seg_bezel_color(&mut self, c: Srgb) {
        self.seg_bezel_color = c;
    }
    pub fn get_seg_label_color(&self) -> Srgb {
        self.seg_label_color
    }
    pub fn set_seg_label_color(&mut self, c: Srgb) {
        self.seg_label_color = c;
    }
    pub fn get_seg7_lit_color(&self) -> Srgb {
        self.seg7_lit_color
    }
    pub fn set_seg7_lit_color(&mut self, c: Srgb) {
        self.seg7_lit_color = c;
    }
    pub fn get_seg7_dim_color(&self) -> Srgb {
        self.seg7_dim_color
    }
    pub fn set_seg7_dim_color(&mut self, c: Srgb) {
        self.seg7_dim_color = c;
    }
    pub fn get_seg14_lit_color(&self) -> Srgb {
        self.seg14_lit_color
    }
    pub fn set_seg14_lit_color(&mut self, c: Srgb) {
        self.seg14_lit_color = c;
    }
    pub fn get_seg14_dim_color(&self) -> Srgb {
        self.seg14_dim_color
    }
    pub fn set_seg14_dim_color(&mut self, c: Srgb) {
        self.seg14_dim_color = c;
    }
    pub fn get_seg16_lit_color(&self) -> Srgb {
        self.seg16_lit_color
    }
    pub fn set_seg16_lit_color(&mut self, c: Srgb) {
        self.seg16_lit_color = c;
    }
    pub fn get_seg16_dim_color(&self) -> Srgb {
        self.seg16_dim_color
    }
    pub fn set_seg16_dim_color(&mut self, c: Srgb) {
        self.seg16_dim_color = c;
    }
    pub fn get_segment_on_color(&self) -> Srgb {
        self.segment_on_color
    }
    pub fn set_segment_on_color(&mut self, c: Srgb) {
        self.segment_on_color = c;
    }
    pub fn get_segment_off_color(&self) -> Srgb {
        self.segment_off_color
    }
    pub fn set_segment_off_color(&mut self, c: Srgb) {
        self.segment_off_color = c;
    }
    pub fn get_led_color(&self) -> Srgb {
        self.led_color
    }
    pub fn set_led_color(&mut self, c: Srgb) {
        self.led_color = c;
    }
    pub fn get_lamp_color(&self) -> Srgb {
        self.lamp_color
    }
    pub fn set_lamp_color(&mut self, c: Srgb) {
        self.lamp_color = c;
    }
    pub fn get_stack_red_color(&self) -> Srgb {
        self.stack_red_color
    }
    pub fn set_stack_red_color(&mut self, c: Srgb) {
        self.stack_red_color = c;
    }
    pub fn get_stack_amber_color(&self) -> Srgb {
        self.stack_amber_color
    }
    pub fn set_stack_amber_color(&mut self, c: Srgb) {
        self.stack_amber_color = c;
    }
    pub fn get_stack_green_color(&self) -> Srgb {
        self.stack_green_color
    }
    pub fn set_stack_green_color(&mut self, c: Srgb) {
        self.stack_green_color = c;
    }
    pub fn get_red_channel_color(&self) -> Srgb {
        self.red_channel_color
    }
    pub fn set_red_channel_color(&mut self, c: Srgb) {
        self.red_channel_color = c;
    }
    pub fn get_green_channel_color(&self) -> Srgb {
        self.green_channel_color
    }
    pub fn set_green_channel_color(&mut self, c: Srgb) {
        self.green_channel_color = c;
    }
    pub fn get_blue_channel_color(&self) -> Srgb {
        self.blue_channel_color
    }
    pub fn set_blue_channel_color(&mut self, c: Srgb) {
        self.blue_channel_color = c;
    }
    pub fn get_on(&self) -> bool {
        self.on
    }
    pub fn set_on(&mut self, v: bool) {
        self.on = v;
    }
    pub fn get_stack_red_on(&self) -> bool {
        self.stack_red_on
    }
    pub fn set_stack_red_on(&mut self, v: bool) {
        self.stack_red_on = v;
    }
    pub fn get_stack_amber_on(&self) -> bool {
        self.stack_amber_on
    }
    pub fn set_stack_amber_on(&mut self, v: bool) {
        self.stack_amber_on = v;
    }
    pub fn get_stack_green_on(&self) -> bool {
        self.stack_green_on
    }
    pub fn set_stack_green_on(&mut self, v: bool) {
        self.stack_green_on = v;
    }
    pub fn get_red_on(&self) -> bool {
        self.red_on
    }
    pub fn set_red_on(&mut self, v: bool) {
        self.red_on = v;
    }
    pub fn get_green_on(&self) -> bool {
        self.green_on
    }
    pub fn set_green_on(&mut self, v: bool) {
        self.green_on = v;
    }
    pub fn get_blue_on(&self) -> bool {
        self.blue_on
    }
    pub fn set_blue_on(&mut self, v: bool) {
        self.blue_on = v;
    }
    pub fn get_needle_line_width(&self) -> i32 {
        self.needle_line_width
    }
    pub fn set_needle_line_width(&mut self, w: i32) {
        self.needle_line_width = w;
    }
    pub fn get_marker_line_width(&self) -> i32 {
        self.marker_line_width
    }
    pub fn set_marker_line_width(&mut self, w: i32) {
        self.marker_line_width = w;
    }
    pub fn get_unit(&self) -> &str {
        &self.unit
    }
    pub fn set_unit(&mut self, u: &str) {
        self.unit = u.to_string();
    }
    pub fn get_display_text(&self) -> &str {
        &self.display_text
    }
    pub fn set_display_text(&mut self, t: &str) {
        self.display_text = t.to_string();
    }
}

archetype_impl!(InstrumentWidget, Archetype::Instrument,
    // Phase 4 named dispatch (§2.22): colours route to the matching
    // field (lens/lit/dim are per-kind: Led -> led_color, PanelLamp ->
    // lamp_color, LedDigits -> seg7_*, Seg14/16 -> seg14/16_*); levels
    // and values are the state value; on/brightness/line-widths are
    // live fields. Alarm bands, flash-rate/phase and the BarMeter
    // horizontal flag have no Rust field and stay model-only (false).
    fn set_named_color(&mut self, name: &str, c: Srgb) -> bool {
        match name {
            "white-color" => self.white_color = c,
            "face-color" => self.face_color = c,
            "ink-color" => self.ink_color = c,
            "red-color" => self.red_color = c,
            "amber-color" => self.amber_color = c,
            "green-color" => self.green_color = c,
            "blue-color" => self.blue_color = c,
            "dark-color" => self.dark_color = c,
            "lead-color" => self.lead_color = c,
            "bezel-color" => self.bezel_color = c,
            "ring-color" => self.ring_color = c,
            "outline-color" => self.outline_color = c,
            "panel-color" => self.panel_color = c,
            "tick-color" => self.tick_color = c,
            "needle-color" => self.needle_color = c,
            "pale-color" => self.pale_color = c,
            "fill-color" => self.fill_color = c,
            "grid-color" => self.grid_color = c,
            "hover-color" => self.hover_color = c,
            "beacon-color" => self.beacon_color = c,
            "steel-color" => self.steel_color = c,
            "surface-color" => self.surface_color = c,
            "seg-bg-color" => self.seg_bg_color = c,
            "seg-bezel-color" => self.seg_bezel_color = c,
            "seg-label-color" => self.seg_label_color = c,
            "segment-on-color" => self.segment_on_color = c,
            "segment-off-color" => self.segment_off_color = c,
            "stack-red-color" => self.stack_red_color = c,
            "stack-amber-color" => self.stack_amber_color = c,
            "stack-green-color" => self.stack_green_color = c,
            "red-channel-color" => self.red_channel_color = c,
            "green-channel-color" => self.green_channel_color = c,
            "blue-channel-color" => self.blue_channel_color = c,
            "lens-color" => {
                if self.kind.starts_with("Led") {
                    self.led_color = c;
                } else {
                    self.lamp_color = c;
                }
            }
            "lit-color" => {
                if self.kind.starts_with("Seg14") {
                    self.seg14_lit_color = c;
                } else if self.kind.starts_with("Seg16") {
                    self.seg16_lit_color = c;
                } else {
                    self.seg7_lit_color = c;
                }
            }
            "dim-color" => {
                if self.kind.starts_with("Seg14") {
                    self.seg14_dim_color = c;
                } else if self.kind.starts_with("Seg16") {
                    self.seg16_dim_color = c;
                } else {
                    self.seg7_dim_color = c;
                }
            }
            "label-color" => self.seg_label_color = c,
            "tier-outline-color" | "swatch-outline-color" => self.outline_color = c,
            _ => return false,
        }
        true
    }
    fn set_named_double(&mut self, name: &str, v: f64) -> bool {
        match name {
            "value" | "level" => {
                self.set_value(v);
                true
            }
            _ => false,
        }
    }
    fn set_named_int(&mut self, name: &str, v: i32) -> bool {
        match name {
            "brightness" => {
                self.brightness = v.clamp(0, 100);
                true
            }
            "decimal-places" => {
                self.decimal_places = v.clamp(0, 2);
                true
            }
            "needle-line-width" => {
                self.needle_line_width = v.max(0);
                true
            }
            "marker-line-width" => {
                self.marker_line_width = v.max(0);
                true
            }
            "red-brightness" => {
                self.stack_red_brightness = v.clamp(0, 100);
                true
            }
            "amber-brightness" => {
                self.stack_amber_brightness = v.clamp(0, 100);
                true
            }
            "green-brightness" => {
                self.stack_green_brightness = v.clamp(0, 100);
                true
            }
            _ => false,
        }
    }
    fn set_named_bool(&mut self, name: &str, v: bool) -> bool {
        match name {
            "on" => {
                self.on = v;
                true
            }
            "all-on" => {
                if self.kind == "StackLight" {
                    self.stack_red_on = v;
                    self.stack_amber_on = v;
                    self.stack_green_on = v;
                } else {
                    self.red_on = v;
                    self.green_on = v;
                    self.blue_on = v;
                }
                true
            }
            "red-on" => {
                if self.kind == "StackLight" {
                    self.stack_red_on = v;
                } else {
                    self.red_on = v;
                }
                true
            }
            "green-on" => {
                if self.kind == "StackLight" {
                    self.stack_green_on = v;
                } else {
                    self.green_on = v;
                }
                true
            }
            "amber-on" => {
                self.stack_amber_on = v;
                true
            }
            "blue-on" => {
                self.blue_on = v;
                true
            }
            _ => false,
        }
    }
    fn set_value_str(&mut self, v: &str) -> bool {
        if self.kind.starts_with("Seg14Display") || self.kind.starts_with("Seg16Display") {
            self.display_text = v.to_string();
            true
        } else {
            false
        }
    }
    fn draw(&self, target: &mut dyn DrawTarget, styles: &mut StyleManager) {
        if !self.state.visible {
            return;
        }
        let style = resolve_style(styles, &self.state.style_name);
        let b = self.state.bounds;
        let label = inst_label(&self.kind, &self.state.text);
        let k = self.kind.as_str();
        let (mn, mx, value) = (self.state.min, self.state.max, self.state.value);
        if let Some(n) = k.strip_prefix("LedDigits") {
            let digits: u32 = n.parse().unwrap_or(1);
            let dp: u32 = self.decimal_places.max(0) as u32;
            let shown = led_shown_digits(value, digits, dp);
            let cells: Vec<char> = shown.chars().collect();
            let dp_after = if dp > 0 {
                digits as i32 - dp as i32 - 1
            } else {
                -1
            };
            draw_segment_display(
                target, &style, b, &label, &cells, dp_after,
                SegKind::Seven,
                self.seg7_lit_color.to_pixel(),
                self.seg7_dim_color.to_pixel(),
                self.seg_bg_color.to_pixel(),
                self.seg_bezel_color.to_pixel(),
                self.seg_label_color.to_pixel(),
            );
            return;
        }
        if let Some(n) = k.strip_prefix("Seg14Display") {
            let digits: u32 = n.parse().unwrap_or(1);
            let mut cells: Vec<char> = self.display_text.chars().collect();
            while cells.len() < digits as usize {
                cells.push(' ');
            }
            cells.truncate(digits as usize);
            draw_segment_display(
                target, &style, b, &label, &cells, -1,
                SegKind::Fourteen,
                self.seg14_lit_color.to_pixel(),
                self.seg14_dim_color.to_pixel(),
                self.seg_bg_color.to_pixel(),
                self.seg_bezel_color.to_pixel(),
                self.seg_label_color.to_pixel(),
            );
            return;
        }
        if let Some(n) = k.strip_prefix("Seg16Display") {
            let digits: u32 = n.parse().unwrap_or(1);
            let mut cells: Vec<char> = self.display_text.chars().collect();
            while cells.len() < digits as usize {
                cells.push(' ');
            }
            cells.truncate(digits as usize);
            draw_segment_display(
                target, &style, b, &label, &cells, -1,
                SegKind::Sixteen,
                self.seg16_lit_color.to_pixel(),
                self.seg16_dim_color.to_pixel(),
                self.seg_bg_color.to_pixel(),
                self.seg_bezel_color.to_pixel(),
                self.seg_label_color.to_pixel(),
            );
            return;
        }
        match k {
            "LedRed" => draw_led(target, &style, b, &label, self.led_rgb(), self.on, self.brightness, self.white_color.to_pixel(), self.dark_color.to_pixel(), self.lead_color.to_pixel()),
            "LedGreen" => draw_led(target, &style, b, &label, self.led_rgb(), self.on, self.brightness, self.white_color.to_pixel(), self.dark_color.to_pixel(), self.lead_color.to_pixel()),
            "LedBlue" => draw_led(target, &style, b, &label, self.led_rgb(), self.on, self.brightness, self.white_color.to_pixel(), self.dark_color.to_pixel(), self.lead_color.to_pixel()),
            "PanelLampAmber" => draw_panel_lamp(target, &style, b, &label, self.lamp_rgb(), self.on, self.brightness, self.white_color.to_pixel(), self.bezel_color.to_pixel(), self.ring_color.to_pixel()),
            "PanelLampBlue" => draw_panel_lamp(target, &style, b, &label, self.lamp_rgb(), self.on, self.brightness, self.white_color.to_pixel(), self.bezel_color.to_pixel(), self.ring_color.to_pixel()),
            "PanelLampGreen" => draw_panel_lamp(target, &style, b, &label, self.lamp_rgb(), self.on, self.brightness, self.white_color.to_pixel(), self.bezel_color.to_pixel(), self.ring_color.to_pixel()),
            "PanelLampRed" => draw_panel_lamp(target, &style, b, &label, self.lamp_rgb(), self.on, self.brightness, self.white_color.to_pixel(), self.bezel_color.to_pixel(), self.ring_color.to_pixel()),
            "PanelLampWhite" => draw_panel_lamp(target, &style, b, &label, self.lamp_rgb(), self.on, self.brightness, self.white_color.to_pixel(), self.bezel_color.to_pixel(), self.ring_color.to_pixel()),
            "Beacon" => draw_beacon(target, &style, b, &label, self.white_color.to_pixel(), self.dark_color.to_pixel(), self.beacon_color.to_pixel(), self.on, self.brightness),
            "StackLight" => draw_stack_light(target, &style, b, &label, self.white_color.to_pixel(), self.dark_color.to_pixel(), self.outline_color.to_pixel(), self.stack_red_color.to_pixel(), self.stack_amber_color.to_pixel(), self.stack_green_color.to_pixel(), self.stack_red_on, self.stack_amber_on, self.stack_green_on, self.stack_red_brightness, self.stack_amber_brightness, self.stack_green_brightness),
            "RgbStatusLed" => draw_rgb_led(target, &style, b, &label, self.white_color.to_pixel(), self.dark_color.to_pixel(), self.outline_color.to_pixel(), self.red_channel_color.to_pixel(), self.green_channel_color.to_pixel(), self.blue_channel_color.to_pixel(), self.red_on, self.green_on, self.blue_on, self.brightness),
            "AnalogGauge" => draw_dial_gauge(target, &style, b, &label, mn, mx, value, 1.01, "", self.white_color.to_pixel(), self.face_color.to_pixel(), self.ink_color.to_pixel(), self.red_color.to_pixel(), self.needle_line_width),
            "PressureGauge" => draw_dial_gauge(target, &style, b, &label, mn, mx, value, 0.8, " psi", self.white_color.to_pixel(), self.face_color.to_pixel(), self.ink_color.to_pixel(), self.red_color.to_pixel(), self.needle_line_width),
            "TemperatureGauge" => draw_dial_gauge(target, &style, b, &label, mn, mx, value, 0.7727, " C", self.white_color.to_pixel(), self.face_color.to_pixel(), self.ink_color.to_pixel(), self.red_color.to_pixel(), self.needle_line_width),
            "VuMeter" => draw_dial_gauge(target, &style, b, &label, mn, mx, value, 0.8696, " VU", self.white_color.to_pixel(), self.face_color.to_pixel(), self.ink_color.to_pixel(), self.red_color.to_pixel(), self.needle_line_width),
            "BarMeter" => draw_bar_meter(target, &style, b, &label, mn, mx, value, self.white_color.to_pixel(), self.face_color.to_pixel(), self.ink_color.to_pixel(), self.green_color.to_pixel(), self.amber_color.to_pixel(), self.red_color.to_pixel(), self.marker_line_width),
            "FlowMeter" => draw_flow_meter(target, &style, b, &label, mn, mx, value, self.white_color.to_pixel(), self.face_color.to_pixel(), self.ink_color.to_pixel(), self.red_color.to_pixel()),
            "Manometer" => draw_manometer(target, &style, b, &label, value, self.white_color.to_pixel(), self.face_color.to_pixel(), self.ink_color.to_pixel(), self.blue_color.to_pixel()),
            "DigitalReadout" => draw_digital_readout(target, &style, b, &label, value, self.white_color.to_pixel(), self.dark_color.to_pixel(), self.ink_color.to_pixel(), self.segment_on_color.to_pixel(), self.segment_off_color.to_pixel()),
            "VerticalTankLevel" => draw_vertical_tank(target, &style, b, &label, value, self.state.hover, self.white_color.to_pixel(), self.ink_color.to_pixel(), self.pale_color.to_pixel(), self.fill_color.to_pixel(), self.grid_color.to_pixel(), self.amber_color.to_pixel(), self.red_color.to_pixel(), self.hover_color.to_pixel()),
            "HorizontalTankLevel" => draw_horizontal_tank(target, &style, b, &label, value, self.state.hover, self.white_color.to_pixel(), self.ink_color.to_pixel(), self.pale_color.to_pixel(), self.fill_color.to_pixel(), self.grid_color.to_pixel(), self.amber_color.to_pixel(), self.red_color.to_pixel(), self.hover_color.to_pixel()),
            "SphericalTankLevel" => draw_spherical_tank(target, &style, b, &label, value, self.state.hover, self.white_color.to_pixel(), self.ink_color.to_pixel(), self.pale_color.to_pixel(), self.fill_color.to_pixel(), self.grid_color.to_pixel(), self.amber_color.to_pixel(), self.red_color.to_pixel(), self.hover_color.to_pixel()),
            "LevelColumnGauge" => draw_level_column(target, &style, b, &label, value, self.state.hover, self.white_color.to_pixel(), self.ink_color.to_pixel(), self.pale_color.to_pixel(), self.fill_color.to_pixel(), self.grid_color.to_pixel(), self.amber_color.to_pixel(), self.red_color.to_pixel(), self.hover_color.to_pixel()),
            "SightGlassLevel" => draw_sight_glass(target, &style, b, &label, value, self.state.hover, self.white_color.to_pixel(), self.ink_color.to_pixel(), self.pale_color.to_pixel(), self.fill_color.to_pixel(), self.grid_color.to_pixel(), self.amber_color.to_pixel(), self.red_color.to_pixel(), self.hover_color.to_pixel(), self.steel_color.to_pixel()),
            "LevelTransmitter" => draw_level_transmitter(target, &style, b, &label, value, self.state.hover, self.white_color.to_pixel(), self.ink_color.to_pixel(), self.pale_color.to_pixel(), self.fill_color.to_pixel(), self.grid_color.to_pixel(), self.amber_color.to_pixel(), self.red_color.to_pixel(), self.hover_color.to_pixel()),
            "OpenChannelLevel" => draw_open_channel(target, &style, b, &label, value, self.state.hover, self.white_color.to_pixel(), self.ink_color.to_pixel(), self.pale_color.to_pixel(), self.fill_color.to_pixel(), self.grid_color.to_pixel(), self.amber_color.to_pixel(), self.red_color.to_pixel(), self.hover_color.to_pixel(), self.surface_color.to_pixel()),
            "TankLevelAlarms" => draw_tank_alarms(target, &style, b, &label, value, self.state.hover, self.white_color.to_pixel(), self.ink_color.to_pixel(), self.pale_color.to_pixel(), self.fill_color.to_pixel(), self.grid_color.to_pixel(), self.amber_color.to_pixel(), self.red_color.to_pixel(), self.hover_color.to_pixel()),
            "NeedleVu" => draw_needle_vu(target, &style, b, &label, value, self.panel_color.to_pixel(), self.face_color.to_pixel(), self.bezel_color.to_pixel(), self.tick_color.to_pixel(), self.red_color.to_pixel(), self.needle_color.to_pixel()),
            "NeedleEdgewise" => draw_needle_generic(target, &style, b, &label, mn, mx, value, 100.0, self.panel_color.to_pixel(), self.face_color.to_pixel(), self.bezel_color.to_pixel(), self.tick_color.to_pixel(), self.red_color.to_pixel(), self.needle_color.to_pixel()),
            "NeedleKnifeEdge" => draw_needle_generic(target, &style, b, &label, mn, mx, value, 240.0, self.panel_color.to_pixel(), self.face_color.to_pixel(), self.bezel_color.to_pixel(), self.tick_color.to_pixel(), self.red_color.to_pixel(), self.needle_color.to_pixel()),
            "NeedleTapered" => draw_needle_generic(target, &style, b, &label, mn, mx, value, 270.0, self.panel_color.to_pixel(), self.face_color.to_pixel(), self.bezel_color.to_pixel(), self.tick_color.to_pixel(), self.red_color.to_pixel(), self.needle_color.to_pixel()),
            _ => {
                // Anything else keeps the old generic dial + needle.
                let style2 = style;
                draw_polished(target, &style2, b.x, b.y, b.x + b.w, b.y + b.h);
                let cx = b.x + b.w / 2;
                let cy = b.y + b.h / 2 + 6;
                let r = ((b.w.min(b.h) / 2) - 6).max(6);
                target.set_foreground(style2.outline_color);
                target.draw_arc(cx - r, cy - r, 2 * r, 2 * r, 180 * 64, 180 * 64);
                let f = if mx <= mn {
                    0.0
                } else {
                    ((value - mn) / (mx - mn)).clamp(0.0, 1.0)
                };
                let ang = std::f64::consts::PI * (1.0 - f);
                let nx = cx + (r as f64 * ang.cos()) as i32;
                let ny = cy - (r as f64 * ang.sin()) as i32;
                target.set_foreground(style2.line_color);
                target.draw_line(cx, cy, nx, ny);
                let vlabel = if self.unit.is_empty() {
                    format!("{value}")
                } else {
                    format!("{value} {}", self.unit)
                };
                draw_text_centered(target, &style2, b.x, b.y + b.h - 18, b.x + b.w, b.y + b.h - 2, &vlabel);
                if !self.state.text.is_empty() {
                    draw_text_centered(target, &style2, b.x, b.y + 2, b.x + b.w, b.y + 16, &self.state.text);
                }
            }
        }
    }
    fn on_button_press(&mut self, x: i32, y: i32, button: u32) -> bool {
        button_press(&mut self.state, x, y, button)
    }
    fn on_button_release(&mut self, x: i32, y: i32, button: u32) -> bool {
        if button_release_click(&mut self.state, x, y, button) {
            self.on_click();
            true
        } else {
            false
        }
    }
    fn on_key(&mut self, key: Key, _text: Option<char>) -> bool {
        if key_activates(&self.state, key) {
            self.on_click();
            true
        } else {
            false
        }
    }
);

// ---------------------------------------------------------------- Dialog

/// Window / dialog: a titled frame holding children, with a modal
/// flag and a result code.
pub struct DialogWidget {
    pub state: WidgetState,
    pub kind: String,
    pub click_count: u32,
    pub on_click_cb: Option<Box<dyn FnMut()>>,
    pub children: Vec<Box<dyn Widget>>,
    pub modal: bool,
    pub result: i32,
}

impl DialogWidget {
    pub fn new(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> DialogWidget {
        DialogWidget {
            state: new_state(name, x, y, w, h),
            kind: kind.to_string(),
            click_count: 0,
            on_click_cb: None,
            children: Vec::new(),
            modal: false,
            result: 0,
        }
    }
    pub fn new_widget(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> DialogWidget {
        DialogWidget::new(name, kind, x, y, w, h)
    }
    pub fn add_child(&mut self, child: Box<dyn Widget>) {
        self.children.push(child);
    }

    pub fn get_modal(&self) -> bool {
        self.modal
    }
    pub fn set_modal(&mut self, v: bool) {
        self.modal = v;
    }
    pub fn get_result(&self) -> i32 {
        self.result
    }
    pub fn set_result(&mut self, v: i32) {
        self.result = v;
    }
}

archetype_impl!(DialogWidget, Archetype::Dialog,
    fn children_count(&self) -> usize {
        self.children.len()
    }
    fn draw(&self, target: &mut dyn DrawTarget, styles: &mut StyleManager) {
        if !self.state.visible {
            return;
        }
        let style = resolve_style(styles, &self.state.style_name);
        let b = self.state.bounds;
        draw_polished(target, &style, b.x, b.y, b.x + b.w, b.y + b.h);
        // Title bar.
        target.set_foreground(style.fill_color);
        target.fill_rect(b.x + 1, b.y + 1, b.w - 2, 20);
        target.set_foreground(style.outline_color);
        target.draw_line(b.x, b.y + 21, b.x + b.w, b.y + 21);
        draw_text_left(target, &style, b.x + 6, b.y + 2, b.y + 18, &self.state.text);
        for child in &self.children {
            child.draw(target, styles);
        }
    }
    fn on_button_press(&mut self, x: i32, y: i32, button: u32) -> bool {
        if !self.state.contains(x, y) || !self.state.enabled {
            return false;
        }
        self.state.focused = true;
        for child in self.children.iter_mut() {
            if child.on_button_press(x, y, button) {
                return true;
            }
        }
        button_press(&mut self.state, x, y, button)
    }
    fn on_button_release(&mut self, x: i32, y: i32, button: u32) -> bool {
        for child in self.children.iter_mut() {
            if child.on_button_release(x, y, button) {
                return true;
            }
        }
        if button_release_click(&mut self.state, x, y, button) {
            self.on_click();
            true
        } else {
            false
        }
    }
    fn on_motion(&mut self, x: i32, y: i32) -> bool {
        for child in self.children.iter_mut() {
            if child.on_motion(x, y) {
                return true;
            }
        }
        false
    }
    fn on_key(&mut self, key: Key, text: Option<char>) -> bool {
        for child in self.children.iter_mut() {
            if child.on_key(key, text) {
                return true;
            }
        }
        if key_activates(&self.state, key) {
            self.on_click();
            true
        } else {
            false
        }
    }
);

// --------------------------------------------------------------- Display

/// Icon / image / separator / progress display: draws its icon (or a
/// progress fill for progress kinds) and any text.
pub struct DisplayWidget {
    pub state: WidgetState,
    pub kind: String,
    pub click_count: u32,
    pub on_click_cb: Option<Box<dyn FnMut()>>,
    pub progress: f64,
    /// Image scaling (C++ `GtkImage`).
    pub stretch: bool,
    pub proportional: bool,
    pub center: bool,
    pub transparent: bool,
    /// Image pixel size (-1 = bounds) and file name.
    pub pixel_size: i32,
    pub filename: String,
    /// Shape type (0..=9, C++ `TShapeType`) and colours.
    pub shape: i32,
    pub fill_color: Srgb,
    pub pen_color: Srgb,
    pub pen_width: i32,
}

impl DisplayWidget {
    pub fn new(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> DisplayWidget {
        DisplayWidget {
            state: new_state(name, x, y, w, h),
            kind: kind.to_string(),
            click_count: 0,
            on_click_cb: None,
            progress: 0.0,
            stretch: false,
            proportional: true,
            center: true,
            transparent: false,
            pixel_size: -1,
            filename: String::new(),
            shape: 0,
            fill_color: Srgb::new(70, 130, 200),
            pen_color: Srgb::new(20, 40, 80),
            pen_width: 2,
        }
    }
    pub fn new_widget(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> DisplayWidget {
        DisplayWidget::new(name, kind, x, y, w, h)
    }

    /// Progress fraction 0..1 (progress kinds only; default 0).
    pub fn get_progress(&self) -> f64 {
        self.progress
    }
    pub fn set_progress(&mut self, v: f64) {
        self.progress = v;
    }
    pub fn get_stretch(&self) -> bool {
        self.stretch
    }
    pub fn set_stretch(&mut self, v: bool) {
        self.stretch = v;
    }
    pub fn get_proportional(&self) -> bool {
        self.proportional
    }
    pub fn set_proportional(&mut self, v: bool) {
        self.proportional = v;
    }
    pub fn get_center(&self) -> bool {
        self.center
    }
    pub fn set_center(&mut self, v: bool) {
        self.center = v;
    }
    pub fn get_transparent(&self) -> bool {
        self.transparent
    }
    pub fn set_transparent(&mut self, v: bool) {
        self.transparent = v;
    }
    pub fn get_pixel_size(&self) -> i32 {
        self.pixel_size
    }
    pub fn set_pixel_size(&mut self, v: i32) {
        self.pixel_size = v;
    }
    pub fn get_filename(&self) -> &str {
        &self.filename
    }
    pub fn set_filename(&mut self, v: &str) {
        self.filename = v.to_string();
    }
    pub fn get_shape(&self) -> i32 {
        self.shape
    }
    pub fn set_shape(&mut self, v: i32) {
        self.shape = v.clamp(0, 9);
    }
    pub fn get_fill_color(&self) -> Srgb {
        self.fill_color
    }
    pub fn set_fill_color(&mut self, c: Srgb) {
        self.fill_color = c;
    }
    pub fn get_pen_color(&self) -> Srgb {
        self.pen_color
    }
    pub fn set_pen_color(&mut self, c: Srgb) {
        self.pen_color = c;
    }
    pub fn get_pen_width(&self) -> i32 {
        self.pen_width
    }
    pub fn set_pen_width(&mut self, v: i32) {
        self.pen_width = v.max(1);
    }
}

archetype_impl!(DisplayWidget, Archetype::Display,
    fn set_stretch(&mut self, v: bool) {
        self.set_stretch(v);
    }
    fn set_proportional(&mut self, v: bool) {
        self.set_proportional(v);
    }
    fn set_center(&mut self, v: bool) {
        self.set_center(v);
    }
    fn set_transparent(&mut self, v: bool) {
        self.set_transparent(v);
    }
    fn set_pixel_size(&mut self, v: i32) {
        self.set_pixel_size(v);
    }
    fn set_filename(&mut self, v: &str) {
        self.set_filename(v);
    }
    fn set_shape(&mut self, v: i32) {
        self.set_shape(v);
    }
    fn set_fill_color(&mut self, c: Srgb) {
        self.set_fill_color(c);
    }
    fn set_pen_color(&mut self, c: Srgb) {
        self.set_pen_color(c);
    }
    fn set_pen_width(&mut self, v: i32) {
        self.set_pen_width(v);
    }
    fn draw(&self, target: &mut dyn DrawTarget, styles: &mut StyleManager) {
        if !self.state.visible {
            return;
        }
        // GtkInvisible is a non-visual component: the C++ draw()
        // intentionally does nothing, not even a design-time glyph.
        if self.kind == "Invisible" {
            return;
        }
        let style = resolve_style(styles, &self.state.style_name);
        let b = self.state.bounds;
        if self.kind.contains("Progress") || self.kind.contains("progress") {
            draw_polished(target, &style, b.x, b.y, b.x + b.w, b.y + b.h);
            let f = self.progress.clamp(0.0, 1.0);
            target.set_foreground(style.fill_color);
            target.fill_rect(b.x + 2, b.y + 2, ((b.w - 4) as f64 * f) as i32, b.h - 4);
            return;
        }
        if self.kind.contains("Separator") || self.kind.contains("separator") {
            target.set_foreground(style.line_color);
            target.draw_line(b.x, b.y + b.h / 2, b.x + b.w, b.y + b.h / 2);
            return;
        }
        if let Some(ico) = load_icon(&self.state.name) {
            if ico.width == 16 && ico.height == 16 {
                let mut rgba = Vec::with_capacity(ico.rgba.len());
                for px in ico.rgba.chunks_exact(4) {
                    rgba.push(((px[0] as u32) << 16) | ((px[1] as u32) << 8) | (px[2] as u32));
                }
                let scale = ((b.w / 16).max(1)).min((b.h / 16).max(1));
                let iw = 16 * scale;
                let ih = 16 * scale;
                // Nearest-neighbour upscale of the 16x16 icon.
                let mut big = vec![0u32; (iw * ih) as usize];
                for y in 0..ih {
                    for x in 0..iw {
                        big[(y * iw + x) as usize] = rgba[((y / scale) * 16 + (x / scale)) as usize];
                    }
                }
                target.put_image(b.x + (b.w - iw) / 2, b.y + (b.h - ih) / 2, iw, ih, &big);
            }
        }
        if !self.state.text.is_empty() {
            draw_text_left(target, &style, b.x + 2, b.y, b.y + b.h, &self.state.text);
        }
    }
    fn on_button_press(&mut self, x: i32, y: i32, button: u32) -> bool {
        // Non-visual component: C++ ignores all input, too.
        if self.kind == "Invisible" {
            return false;
        }
        button_press(&mut self.state, x, y, button)
    }
    fn on_button_release(&mut self, x: i32, y: i32, button: u32) -> bool {
        if self.kind == "Invisible" {
            return false;
        }
        if button_release_click(&mut self.state, x, y, button) {
            self.on_click();
            true
        } else {
            false
        }
    }
    fn on_key(&mut self, key: Key, _text: Option<char>) -> bool {
        if self.kind == "Invisible" {
            return false;
        }
        if key_activates(&self.state, key) {
            self.on_click();
            true
        } else {
            false
        }
    }
);

#[cfg(test)]
mod instrument_tests {
    use super::*;

    #[test]
    fn demo_level_matches_cpp_screenshots() {
        // C++ AnalogGauge screenshot shows "51": inst_demo_level(7) = 51.35.
        assert!((inst_demo_level(7) - 51.35).abs() < 0.01);
        assert!((inst_demo_value(0.0, 100.0, 7) - 51.35).abs() < 0.01);
        assert!((inst_demo_value(-50.0, 50.0, 7) - 1.35).abs() < 0.01);
        assert!(inst_demo_level(42) > 5.0 && inst_demo_level(42) < 95.0);
    }

    #[test]
    fn led_digits_clamp_like_cpp() {
        // C++ mains set values above the range; set_value clamps them.
        assert_eq!(led_shown_digits(42.5, 2, 1), "99");
        assert_eq!(led_shown_digits(123.4, 3, 1), "999");
        assert_eq!(led_shown_digits(7.0, 1, 0), "7");
        assert_eq!(led_shown_digits(12345.6, 6, 1), "123456");
        assert_eq!(led_shown_digits(0.0, 2, 1), "00");
    }

    #[test]
    fn segment_maps_cover_digits() {
        assert!(seg7_on(8, 'g') && !seg7_on(1, 'a') && seg7_on(0, 'f'));
        assert!(seg14_on('A', "g1") && seg14_on('M', "h") && !seg14_on('M', "g1"));
        assert!(seg16_on('M', "i") && seg16_on('W', "l") && !seg16_on('A', "i"));
    }

    #[test]
    fn instrument_new_carries_demo_values() {
        let g = InstrumentWidget::new("AnalogGauge", "AnalogGauge", 0, 0, 200, 90);
        assert!((g.state.value - 51.35).abs() < 0.01);
        let d = InstrumentWidget::new("LedDigits2", "LedDigits2", 0, 0, 200, 90);
        assert_eq!(led_shown_digits(d.state.value, 2, 1), "99");
        let s = InstrumentWidget::new("Seg14Display5", "Seg14Display5", 0, 0, 200, 90);
        assert_eq!(s.display_text, "HELLO");
        let t = InstrumentWidget::new("VerticalTankLevel", "VerticalTankLevel", 0, 0, 200, 90);
        assert!((t.state.value - inst_demo_level(42)).abs() < 1e-9);
    }
}
