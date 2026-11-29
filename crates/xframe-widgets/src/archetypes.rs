//! The 12 archetype widget implementations.
//!
//! Every one of the 547 widgets in `data/registry.json` is built from
//! one of these archetypes (plus `XGraph` in `graph.rs` and
//! `XSpreadsheet` in `spreadsheet.rs` for the two outliers). An
//! archetype is a state machine: bounds, visible/enabled/focused/
//! pressed/hover, value/min/max, on_click, and the draw / button-press /
//! release / motion / key handlers, following the C++ semantics surveyed
//! in `widgets/common/` (see `widget.rs` for the shared helpers).

use xframe_core::draw::{draw_checkmark, draw_polished, draw_text_at, draw_text_centered, draw_text_left, draw_triangle_down, text_width};
use xframe_core::{DrawTarget, Style, StyleManager};

use crate::graph::XGraph;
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
}

impl ButtonWidget {
    pub fn new(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> ButtonWidget {
        ButtonWidget {
            state: new_state(name, x, y, w, h),
            kind: kind.to_string(),
            click_count: 0,
            on_click_cb: None,
        }
    }
    pub fn new_widget(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> ButtonWidget {
        ButtonWidget::new(name, kind, x, y, w, h)
    }
}

archetype_impl!(ButtonWidget, Archetype::Button,
    fn draw(&self, target: &mut dyn DrawTarget, styles: &mut StyleManager) {
        if !self.state.visible {
            return;
        }
        let style = resolve_style(styles, &self.state.style_name);
        draw_button_body(target, &style, &self.state);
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
}

impl ToggleWidget {
    pub fn new(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> ToggleWidget {
        ToggleWidget {
            state: new_state(name, x, y, w, h),
            kind: kind.to_string(),
            click_count: 0,
            on_click_cb: None,
            checked: false,
        }
    }
    pub fn new_widget(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> ToggleWidget {
        ToggleWidget::new(name, kind, x, y, w, h)
    }
}

archetype_impl!(ToggleWidget, Archetype::Toggle,
    fn checked(&self) -> bool {
        self.checked
    }
    fn set_checked(&mut self, v: bool) {
        self.checked = v;
    }
    fn draw(&self, target: &mut dyn DrawTarget, styles: &mut StyleManager) {
        if !self.state.visible {
            return;
        }
        let style = resolve_style(styles, &self.state.style_name);
        draw_button_body(target, &style, &self.state);
        if self.checked {
            let b = self.state.bounds;
            let s = (b.h - 10).max(6);
            draw_checkmark(target, style.line_color, b.x + 6 + s / 2, b.y + b.h / 2, s);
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
        }
    }
    pub fn new_widget(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> LabelWidget {
        LabelWidget::new(name, kind, x, y, w, h)
    }
}

archetype_impl!(LabelWidget, Archetype::Label,
    fn draw(&self, target: &mut dyn DrawTarget, styles: &mut StyleManager) {
        if !self.state.visible {
            return;
        }
        let style = resolve_style(styles, &self.state.style_name);
        let b = self.state.bounds;
        // Icon on the left (16x16) when the widget has one, text after it.
        if let Some(ico) = load_icon(&self.state.name) {
            if ico.width == 16 && ico.height == 16 {
                let mut rgba = Vec::with_capacity(ico.rgba.len());
                for px in ico.rgba.chunks_exact(4) {
                    rgba.push(((px[0] as u32) << 16) | ((px[1] as u32) << 8) | (px[2] as u32));
                }
                target.put_image(b.x + 2, b.y + (b.h - 16) / 2, 16, 16, &rgba);
                draw_text_left(target, &style, b.x + 22, b.y, b.y + b.h, &self.state.text);
                return;
            }
        }
        draw_text_left(target, &style, b.x, b.y, b.y + b.h, &self.state.text);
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
            multiline: false,
        }
    }
    pub fn new_widget(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> EntryWidget {
        EntryWidget::new(name, kind, x, y, w, h)
    }
}

archetype_impl!(EntryWidget, Archetype::Entry,
    fn draw(&self, target: &mut dyn DrawTarget, styles: &mut StyleManager) {
        if !self.state.visible {
            return;
        }
        let style = resolve_style(styles, &self.state.style_name);
        let b = self.state.bounds;
        draw_polished(target, &style, b.x, b.y, b.x + b.w, b.y + b.h);
        let shown = if self.password {
            "*".repeat(self.state.text.chars().count())
        } else {
            self.state.text.clone()
        };
        draw_text_left(target, &style, b.x + 4, b.y, b.y + b.h, &shown);
        if self.state.focused {
            let tw = style.text_width(&shown[..self.cursor.min(shown.len())]);
            target.set_foreground(style.text_color);
            target.draw_line(b.x + 4 + tw, b.y + 3, b.x + 4 + tw, b.y + b.h - 3);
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
        }
    }
    pub fn new_widget(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> RangeWidget {
        RangeWidget::new(name, kind, x, y, w, h)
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
    fn draw(&self, target: &mut dyn DrawTarget, styles: &mut StyleManager) {
        if !self.state.visible {
            return;
        }
        let style = resolve_style(styles, &self.state.style_name);
        let b = self.state.bounds;
        draw_polished(target, &style, b.x, b.y, b.x + b.w, b.y + b.h);
        let f = self.frac();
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
    pub open: bool,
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
        }
    }
    pub fn new_widget(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> ListSelWidget {
        ListSelWidget::new(name, kind, x, y, w, h)
    }

    fn is_combo(&self) -> bool {
        self.kind.contains("Combo") || self.kind.contains("combo")
    }
}

archetype_impl!(ListSelWidget, Archetype::ListSel,
    fn items(&self) -> &[String] {
        &self.items
    }
    fn selected(&self) -> Option<usize> {
        self.selected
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
                target.set_foreground(0xc6dcf5);
                target.fill_rect(b.x + 1, ry, b.w - 2, self.row_h);
            }
            draw_text_left(target, &style, b.x + 4, ry, ry + self.row_h, item);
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
        }
    }
    pub fn new_widget(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> ContainerWidget {
        ContainerWidget::new(name, kind, x, y, w, h)
    }
    pub fn add_child(&mut self, child: Box<dyn Widget>) {
        self.children.push(child);
    }
}

archetype_impl!(ContainerWidget, Archetype::Container,
    fn children_count(&self) -> usize {
        self.children.len()
    }
    fn active_page(&self) -> usize {
        self.active_page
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
            overlay,
        }
    }
    pub fn new_widget(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> ChartWidget {
        ChartWidget::new(name, kind, x, y, w, h)
    }
}

archetype_impl!(ChartWidget, Archetype::Chart,
    fn sync_bounds(&mut self) {
        let b = self.state.bounds;
        self.graph.state.bounds = b;
        self.graph.view.bounds = b;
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
        "LedDigits1" => "LedDigits".to_string(),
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
        _ => format!("Inst{kind}"),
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
                target.set_line_width(t.max(1) as u32);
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
    style: &Style,
    b: Rect,
    label: &str,
    cells: &[char],
    dp_after: i32,
    seg: SegKind,
    lit: u32,
    dim: u32,
) {
    const BG: u32 = 0x0c0c0e;
    const BEZEL: u32 = 0x3a3a3e;
    const LABEL_COL: u32 = 0xaaaaaa;
    target.set_foreground(BG);
    target.fill_rect(b.x, b.y, b.w, b.h);
    target.set_foreground(BEZEL);
    target.draw_rect(b.x, b.y, b.w - 1, b.h - 1);
    target.draw_rect(b.x + 2, b.y + 2, b.w - 5, b.h - 5);
    let mut lst = style.clone();
    lst.text_color = LABEL_COL;
    draw_text_at(target, &lst, b.x + 6, b.y + 12, label);
    let n = cells.len().max(1) as i32;
    let ax = b.x + 6;
    let ay = b.y + 16 + 4;
    let aw = b.w - 12;
    let ah = b.h - 16 - 10;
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
) {
    const WHITE: u32 = 0xffffff;
    const FACE: u32 = 0xf5f5f0;
    const INK: u32 = 0x282828;
    const RED: u32 = 0xc81e1e;
    target.set_foreground(WHITE);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let cx = (b.x + b.x + b.w) / 2;
    let cy = (b.y + b.y + b.h) / 2;
    let r = (b.w.min(b.h) / 2 - 10).max(6);
    target.set_foreground(FACE);
    target.fill_arc(cx - r, cy - r, 2 * r, 2 * r, 0, 360 * 64);
    target.set_foreground(INK);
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
        target.set_foreground(if f >= red_frac { RED } else { INK });
        target.draw_line(
            cx + (o as f64 * ca) as i32,
            cy - (o as f64 * sa) as i32,
            cx + (n as f64 * ca) as i32,
            cy - (n as f64 * sa) as i32,
        );
        if i % 2 == 0 {
            let lab = inst_fmt(min + f * (max - min), 0);
            let tw = text_width(style, &lab);
            let lr = r as f64 - 26.0 * s;
            draw_text_at(
                target,
                style,
                cx + (lr * ca) as i32 - tw / 2,
                cy - (lr * sa) as i32 + 4,
                &lab,
            );
        }
    }
    let nang = (225.0 - 270.0 * frac).to_radians();
    let (ca, sa) = (nang.cos(), nang.sin());
    let nl = (r as f64 - 14.0 * s) as i32;
    target.set_line_width((3.0 * s).round().max(1.0) as u32);
    target.set_foreground(RED);
    target.draw_line(
        cx,
        cy,
        cx + (nl as f64 * ca) as i32,
        cy - (nl as f64 * sa) as i32,
    );
    target.set_line_width(1);
    target.set_foreground(INK);
    let hd = ((10.0 * s).round() as i32).max(2);
    target.fill_arc(cx - hd / 2, cy - hd / 2, hd, hd, 0, 360 * 64);
    let val = format!("{}{}", inst_fmt(value, 0), unit);
    let vw = text_width(style, &val);
    draw_text_at(
        target,
        style,
        cx - vw / 2,
        cy + r - (16.0 * s).round() as i32,
        &val,
    );
    let tw = text_width(style, label);
    draw_text_at(
        target,
        style,
        cx - tw / 2,
        b.y + (16.0 * s).round() as i32,
        label,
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
) {
    const WHITE: u32 = 0xffffff;
    const FACE: u32 = 0xf5f5f0;
    const INK: u32 = 0x282828;
    const GREEN: u32 = 0x009600;
    const AMBER: u32 = 0xffb000;
    const RED: u32 = 0xc81e1e;
    target.set_foreground(WHITE);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let sx = b.w as f64 / 720.0;
    let sy = b.h as f64 / 480.0;
    let bx = b.x + (24.0 * sx) as i32;
    let by = b.y + (24.0 * sy) as i32;
    let bw = (b.w as f64 - 48.0 * sx) as i32;
    let bh = (b.h as f64 - 48.0 * sy) as i32;
    target.set_foreground(FACE);
    target.fill_rect(bx, by, bw, bh);
    target.set_foreground(INK);
    target.draw_rect(bx, by, bw, bh);
    let frac = if max > min {
        ((value - min) / (max - min)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let fill = (bh as f64 * frac) as i32;
    let bc = if frac < 0.7 {
        GREEN
    } else if frac < 0.9 {
        AMBER
    } else {
        RED
    };
    target.set_foreground(bc);
    if fill > 0 {
        target.fill_rect(bx, by + bh - fill, bw, fill);
    }
    target.set_line_width((3.0 * sx).round().max(1.0) as u32);
    target.set_foreground(INK);
    let my = by + bh - fill;
    target.draw_line(bx, my, bx + bw, my);
    target.set_line_width(1);
    for i in (0..=10).step_by(2) {
        let lab = inst_fmt(min + (i as f64 / 10.0) * (max - min), 0);
        draw_text_at(
            target,
            style,
            bx + bw + 6,
            by + bh - ((i as f64 / 10.0) * bh as f64) as i32 + 4,
            &lab,
        );
    }
    let val = format!("{label}  {}", inst_fmt(value, 0));
    let vw = text_width(style, &val);
    draw_text_at(target, style, b.x + (b.w - vw) / 2, b.y + (16.0 * sy) as i32, &val);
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
) {
    const WHITE: u32 = 0xffffff;
    const FACE: u32 = 0xf5f5f0;
    const INK: u32 = 0x282828;
    const RED: u32 = 0xc81e1e;
    target.set_foreground(WHITE);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let sx = b.w as f64 / 720.0;
    let sy = b.h as f64 / 480.0;
    let cx = (b.x + b.x + b.w) / 2;
    let top = b.y + (34.0 * sy) as i32;
    let bot = b.y + b.h - (34.0 * sy) as i32;
    let topw = (90.0 * sx) as i32;
    let botw = (34.0 * sx) as i32;
    target.set_foreground(FACE);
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
    target.set_foreground(INK);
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
            draw_text_at(
                target,
                style,
                cx + hw + (12.0 * sx) as i32,
                gy + 4,
                &lab,
            );
        }
    }
    let fy = bot - (frac * (bot - top) as f64) as i32;
    let rx = (11.0 * sx) as i32;
    let ry = (11.0 * sy) as i32;
    target.set_foreground(RED);
    target.fill_arc(cx - rx, fy - ry, 2 * rx, 2 * ry, 0, 360 * 64);
    target.set_foreground(INK);
    target.draw_arc(cx - rx, fy - ry, 2 * rx, 2 * ry, 0, 360 * 64);
    let val = format!("{label}  {} L/min", inst_fmt(value, 0));
    let vw = text_width(style, &val);
    draw_text_at(target, style, b.x + (b.w - vw) / 2, b.y + (18.0 * sy) as i32, &val);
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
) {
    const WHITE: u32 = 0xffffff;
    const FACE: u32 = 0xf5f5f0;
    const INK: u32 = 0x282828;
    const BLUE: u32 = 0x1e78c8;
    target.set_foreground(WHITE);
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
    target.set_foreground(FACE);
    target.fill_rect(lx, top, colw, bot - top);
    target.fill_rect(rx, top, colw, bot - top);
    target.fill_rect(lx, bot - base_h, (rx + colw) - lx, base_h);
    let mid = (top + bot) / 2;
    let dh = ((value / 50.0) * ((bot - top) as f64 / 4.0)) as i32;
    let ltop = mid + dh;
    let rtop = mid - dh;
    target.set_foreground(BLUE);
    target.fill_rect(lx, ltop, colw, (bot - ltop).max(0));
    target.fill_rect(rx, rtop, colw, (bot - rtop).max(0));
    target.fill_rect(lx, bot - base_h, (rx + colw) - lx, base_h);
    target.set_foreground(INK);
    target.draw_rect(lx, top, colw, bot - top);
    target.draw_rect(rx, top, colw, bot - top);
    target.draw_line(lx, bot, rx + colw, bot);
    for i in 0..=10 {
        let gy = top + ((i as f64 / 10.0) * (bot - top) as f64) as i32;
        target.draw_line(lx - (8.0 * sx) as i32, gy, lx, gy);
        if i % 2 == 0 {
            let lab = inst_fmt(50.0 - (i as f64 / 10.0) * 100.0, 0);
            let tw = text_width(style, &lab);
            draw_text_at(
                target,
                style,
                lx - (12.0 * sx) as i32 - tw,
                gy + 4,
                &lab,
            );
        }
    }
    let val = format!("{label}  {} mm", inst_fmt(value, 0));
    let vw = text_width(style, &val);
    draw_text_at(target, style, b.x + (b.w - vw) / 2, b.y + (18.0 * sy) as i32, &val);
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
) {
    const WHITE: u32 = 0xffffff;
    const DARK: u32 = 0x1e1e1e;
    const INK: u32 = 0x282828;
    const AMBER: u32 = 0xffb000;
    const AMBER_DIM: u32 = 0x322d14;
    target.set_foreground(WHITE);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let sx = b.w as f64 / 720.0;
    let sy = b.h as f64 / 480.0;
    let tw0 = text_width(style, label);
    draw_text_at(
        target,
        style,
        b.x + (b.w - tw0) / 2,
        b.y + (18.0 * sy) as i32,
        label,
    );
    let dx = b.x + (12.0 * sx) as i32;
    let dy = b.y + (30.0 * sy) as i32;
    let dw = (b.w as f64 - 24.0 * sx) as i32;
    let dh = (b.h as f64 - 42.0 * sy) as i32;
    target.set_foreground(DARK);
    target.fill_rect(dx, dy, dw, dh);
    target.set_foreground(INK);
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
    let scale = ((dw as f64 / totalw.max(1) as f64).min(dh as f64 / digh as f64)).min(1.0);
    let digw = ((digw as f64 * scale) as i32).max(2);
    let digh = ((digh as f64 * scale) as i32).max(2);
    let gap = ((gap as f64 * scale) as i32).max(1);
    let totalw = ((totalw as f64 * scale) as i32).max(1);
    let t = ((8.0 * scale) as i32).max(1);
    let mut tx = dx + (dw - totalw) / 2;
    let ty = dy + (dh - digh) / 2;
    for c in s.chars() {
        match c {
            '.' => {
                target.set_foreground(AMBER);
                let d = ((11.0 * scale) as i32).max(1);
                target.fill_rect(tx, ty + digh - d, d, d);
                tx += ((16.0 * scale) as i32).max(1);
            }
            '-' => {
                target.set_foreground(AMBER);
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
                    AMBER,
                    AMBER_DIM,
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
) {
    const WHITE: u32 = 0xffffff;
    const DARK: u32 = 0x282828;
    const LEAD: u32 = 0x787878;
    let sy = b.h as f64 / 480.0;
    target.set_foreground(WHITE);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let cx = (b.x + b.x + b.w) / 2;
    let cy = (b.y + b.y + b.h) / 2 - (16.0 * sy) as i32;
    let r = (b.w.min(b.h) / 4).max(8);
    target.set_foreground(DARK);
    target.fill_rect(cx - r - 8, cy - r - 8, 2 * r + 16, 2 * r + 16);
    let lead_top = cy + r + 8;
    let lead_h = (b.y + b.h - (16.0 * sy) as i32 - lead_top).max(1);
    target.set_foreground(LEAD);
    target.fill_rect(cx - 10, lead_top, 4, lead_h);
    target.fill_rect(cx + 6, lead_top, 4, lead_h);
    let f = if on { 1.0 } else { 0.10 };
    let col = (((rgb.0 as f64 * f) as u32) << 16)
        | (((rgb.1 as f64 * f) as u32) << 8)
        | ((rgb.2 as f64 * f) as u32);
    target.set_foreground(col);
    target.fill_arc(cx - r, cy - r, 2 * r, 2 * r, 0, 360 * 64);
    if on {
        let hr = (r / 4).max(2);
        target.set_foreground(WHITE);
        target.fill_arc(cx - r / 2 - hr, cy - r / 2 - hr, 2 * hr, 2 * hr, 0, 360 * 64);
        target.set_foreground(col);
        target.draw_arc(cx - r - 4, cy - r - 4, 2 * (r + 4), 2 * (r + 4), 0, 360 * 64);
    }
    let tw = text_width(style, label);
    draw_text_at(target, style, cx - tw / 2, b.y + b.h - (6.0 * sy) as i32, label);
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
) {
    const WHITE: u32 = 0xffffff;
    const BEZEL: u32 = 0x464646;
    const RING: u32 = 0xa0a0a0;
    let sy = b.h as f64 / 480.0;
    target.set_foreground(WHITE);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let cx = (b.x + b.x + b.w) / 2;
    let cy = (b.y + b.y + b.h) / 2 - (8.0 * sy) as i32;
    let r = (b.w.min(b.h) / 2 - 10).max(6);
    let lr = (r - 8).max(4);
    target.set_foreground(BEZEL);
    target.fill_arc(cx - r, cy - r, 2 * r, 2 * r, 0, 360 * 64);
    target.set_foreground(RING);
    target.fill_arc(cx - r + 3, cy - r + 3, 2 * (r - 3), 2 * (r - 3), 0, 360 * 64);
    let f = if on { 1.0 } else { 0.10 };
    let col = (((rgb.0 as f64 * f) as u32) << 16)
        | (((rgb.1 as f64 * f) as u32) << 8)
        | ((rgb.2 as f64 * f) as u32);
    target.set_foreground(col);
    target.fill_arc(cx - lr, cy - lr, 2 * lr, 2 * lr, 0, 360 * 64);
    if on {
        let hr = (lr / 4).max(2);
        target.set_foreground(WHITE);
        target.fill_arc(cx - lr / 2 - hr, cy - lr / 2 - hr, 2 * hr, 2 * hr, 0, 360 * 64);
        target.set_foreground(col);
        target.draw_arc(cx - lr - 4, cy - lr - 4, 2 * (lr + 4), 2 * (lr + 4), 0, 360 * 64);
    }
    let tw = text_width(style, label);
    draw_text_at(target, style, cx - tw / 2, b.y + b.h - (8.0 * sy) as i32, label);
    target.set_foreground(style.line_color);
    target.draw_rect(b.x, b.y, b.w, b.h);
}

/// Beacon, C++ `InstBeacon::draw`, lit phase (as in the screenshot):
/// amber dome with highlight and rays, dark base plate carrying the
/// flash rate, label at the bottom.
fn draw_beacon(target: &mut dyn DrawTarget, style: &Style, b: Rect, label: &str) {
    const WHITE: u32 = 0xffffff;
    const DARK: u32 = 0x282828;
    const AMBER: u32 = 0xe6a014;
    let sx = b.w as f64 / 720.0;
    let sy = b.h as f64 / 480.0;
    target.set_foreground(WHITE);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let cx = (b.x + b.x + b.w) / 2;
    let base_y = b.y + b.h - (44.0 * sy) as i32;
    let r = (b.w.min(b.h) / 3).max(10);
    let cy = base_y - r + (10.0 * sy) as i32;
    target.set_foreground(DARK);
    target.fill_rect(
        cx - (70.0 * sx) as i32,
        base_y,
        (140.0 * sx) as i32,
        (22.0 * sy) as i32,
    );
    target.set_foreground(AMBER);
    target.fill_arc(cx - r, cy - r, 2 * r, 2 * r, 0, 360 * 64);
    let hr = (r / 4).max(2);
    target.set_foreground(WHITE);
    target.fill_arc(cx - r / 2 - hr, cy - r / 2 - hr, 2 * hr, 2 * hr, 0, 360 * 64);
    target.set_foreground(AMBER);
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
    let twr = text_width(style, rate);
    let mut rst = style.clone();
    rst.text_color = WHITE;
    draw_text_at(target, &rst, cx - twr / 2, base_y + (17.0 * sy) as i32, rate);
    let tw = text_width(style, label);
    draw_text_at(target, style, cx - tw / 2, b.y + b.h - (4.0 * sy) as i32, label);
    target.set_foreground(style.line_color);
    target.draw_rect(b.x, b.y, b.w, b.h);
}

/// Stack light, C++ `InstStackLight::draw`: three tiers (red lit,
/// amber off, green lit — the demo main sets red + green on), pole,
/// base, label at the bottom.
fn draw_stack_light(target: &mut dyn DrawTarget, style: &Style, b: Rect, label: &str) {
    const WHITE: u32 = 0xffffff;
    const DARK: u32 = 0x282828;
    const OUTLINE: u32 = 0x3c3c3c;
    let sx = b.w as f64 / 720.0;
    let sy = b.h as f64 / 480.0;
    target.set_foreground(WHITE);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let cx = (b.x + b.x + b.w) / 2;
    let tw2 = (70.0 * sx) as i32;
    let th = ((b.h - 80) / 3).max(20);
    let tiers: [(i32, i32, i32, bool, &str); 3] = [
        (220, 30, 30, true, "R"),
        (230, 160, 20, false, "A"),
        (30, 200, 60, true, "G"),
    ];
    for (i, (r, g, bl, on, lab)) in tiers.iter().enumerate() {
        let y = b.y + 8 + (i as i32) * (th + 4);
        let f = if *on { 1.0 } else { 0.10 };
        let col = (((*r as f64 * f) as u32) << 16)
            | (((*g as f64 * f) as u32) << 8)
            | ((*bl as f64 * f) as u32);
        target.set_foreground(col);
        target.fill_rect(cx - tw2 / 2, y, tw2, th);
        target.set_foreground(OUTLINE);
        target.draw_rect(cx - tw2 / 2, y, tw2, th);
        let tw = text_width(style, lab);
        draw_text_at(
            target,
            style,
            cx - tw2 / 2 + (tw2 - tw) / 2,
            y + th / 2 + (5.0 * sy) as i32,
            lab,
        );
    }
    let pole_top = b.y + 8 + 2 * (th + 4) + th + 4;
    let pole_bot = (pole_top + 1).max(b.y + b.h - (30.0 * sy) as i32);
    target.set_foreground(DARK);
    target.fill_rect(cx - 4, pole_top, 8, (pole_bot - pole_top).max(1));
    target.fill_rect(
        cx - (50.0 * sx) as i32,
        b.y + b.h - (30.0 * sy) as i32,
        (100.0 * sx) as i32,
        (12.0 * sy) as i32,
    );
    let tw = text_width(style, label);
    draw_text_at(target, style, cx - tw / 2, b.y + b.h - (6.0 * sy) as i32, label);
    target.set_foreground(style.line_color);
    target.draw_rect(b.x, b.y, b.w, b.h);
}

/// RGB status LED, C++ `InstRgbStatusLed::draw`: the demo main sets
/// red + green on, so the lens is yellow; the R/G channel squares
/// are lit, B is dark.
fn draw_rgb_led(target: &mut dyn DrawTarget, style: &Style, b: Rect, label: &str) {
    const WHITE: u32 = 0xffffff;
    const DARK: u32 = 0x282828;
    const OUTLINE: u32 = 0x3c3c3c;
    let sx = b.w as f64 / 720.0;
    let sy = b.h as f64 / 480.0;
    target.set_foreground(WHITE);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let cx = (b.x + b.x + b.w) / 2;
    let cy = (b.y + b.y + b.h) / 2 - (20.0 * sy) as i32;
    let r = (b.w.min(b.h) / 4).max(8);
    target.set_foreground(DARK);
    target.fill_rect(cx - r - 8, cy - r - 8, 2 * r + 16, 2 * r + 16);
    target.set_foreground(0xffff00);
    target.fill_arc(cx - r, cy - r, 2 * r, 2 * r, 0, 360 * 64);
    let hr = (r / 4).max(2);
    target.set_foreground(WHITE);
    target.fill_arc(cx - r / 2 - hr, cy - r / 2 - hr, 2 * hr, 2 * hr, 0, 360 * 64);
    let labs = ["R", "G", "B"];
    let on = [true, true, false];
    let cols: [u32; 3] = [0xdc1e1e, 0x1ec83c, 0x2878e6];
    let sq = (20.0 * sx) as i32;
    let syy = b.y + b.h - (40.0 * sy) as i32;
    for i in 0..3 {
        let sxx = cx - (33.0 * sx) as i32 + (i as i32) * (24.0 * sx) as i32;
        target.set_foreground(if on[i] { cols[i] } else { DARK });
        target.fill_rect(sxx, syy, sq, sq);
        target.set_foreground(OUTLINE);
        target.draw_rect(sxx, syy, sq, sq);
        let twl = text_width(style, labs[i]);
        draw_text_at(
            target,
            style,
            sxx + (sq - twl) / 2,
            syy + (15.0 * sy) as i32,
            labs[i],
        );
    }
    let tw = text_width(style, label);
    draw_text_at(target, style, cx - tw / 2, b.y + b.h - (6.0 * sy) as i32, label);
    target.set_foreground(style.line_color);
    target.draw_rect(b.x, b.y, b.w, b.h);
}

// --- Tanks: shared palette (C++ `Inst*TankLevel*` / `InstLevel*`). ---

const TANK_INK: u32 = 0x3c3c3c;
const TANK_PALE: u32 = 0xebf2f8;
const TANK_FILL: u32 = 0x2878c8;
const TANK_GRID: u32 = 0xd2d2d2;
const TANK_AMBER: u32 = 0xdc9600;
const TANK_RED: u32 = 0xc81e1e;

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
    draw_text_at(target, style, lab_x, gy + 4, lab);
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
) {
    const WHITE: u32 = 0xffffff;
    let sx = b.w as f64 / 720.0;
    let sy = b.h as f64 / 480.0;
    target.set_foreground(WHITE);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let tx = b.x + (60.0 * sx) as i32;
    let ty = b.y + (30.0 * sy) as i32;
    let tw = (220.0 * sx) as i32;
    let th = ((b.h as f64 - 90.0 * sy) as i32).max(10);
    target.set_foreground(TANK_PALE);
    target.fill_rect(tx, ty, tw, th);
    let fh = (th as f64 * level / 100.0) as i32;
    if fh > 0 {
        target.set_foreground(TANK_FILL);
        target.fill_rect(tx, ty + th - fh, tw, fh);
    }
    target.set_foreground(TANK_INK);
    target.draw_rect(tx, ty, tw, th);
    target.draw_arc(tx, ty - (12.0 * sy) as i32, tw, (24.0 * sy) as i32, 0, 180 * 64);
    for v in (0..=100).step_by(25) {
        let gy = ty + th - (th * v / 100);
        target.set_foreground(TANK_GRID);
        target.draw_line(tx + tw + 4, gy, tx + tw + (14.0 * sx) as i32, gy);
        draw_text_at(
            target,
            style,
            tx + tw + (18.0 * sx) as i32,
            gy + 4,
            &v.to_string(),
        );
    }
    for (pct, col, lab) in [
        (95.0, TANK_RED, "HI-HI"),
        (80.0, TANK_AMBER, "HI"),
        (20.0, TANK_AMBER, "LO"),
        (5.0, TANK_RED, "LO-LO"),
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
    let pw2 = text_width(style, &pct);
    draw_text_at(
        target,
        style,
        tx + (tw - pw2) / 2,
        ty + th + (18.0 * sy) as i32,
        &pct,
    );
    draw_text_at(target, style, b.x + 8, b.y + (16.0 * sy) as i32, label);
    target.set_foreground(if hovered { 0xffaa00 } else { style.line_color });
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
) {
    const WHITE: u32 = 0xffffff;
    let sx = b.w as f64 / 720.0;
    let sy = b.h as f64 / 480.0;
    target.set_foreground(WHITE);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let tx = b.x + (40.0 * sx) as i32;
    let ty = b.y + (90.0 * sy) as i32;
    let tw = (b.w as f64 - 180.0 * sx) as i32;
    let th = (150.0 * sy) as i32;
    target.set_foreground(TANK_PALE);
    target.fill_rect(tx, ty, tw, th);
    let fw = (tw as f64 * level / 100.0) as i32;
    if fw > 0 {
        target.set_foreground(TANK_FILL);
        target.fill_rect(tx, ty, fw, th);
    }
    target.set_foreground(TANK_INK);
    target.draw_line(tx, ty, tx + tw, ty);
    target.draw_line(tx, ty + th, tx + tw, ty + th);
    target.draw_arc(tx - th / 2, ty, th, th, 90 * 64, 180 * 64);
    target.draw_arc(tx + tw - th / 2, ty, th, th, 270 * 64, 180 * 64);
    for v in (0..=100).step_by(25) {
        let gx = tx + (tw * v / 100);
        target.set_foreground(TANK_GRID);
        target.draw_line(gx, ty + th + (4.0 * sy) as i32, gx, ty + th + (14.0 * sy) as i32);
        let lab = v.to_string();
        let lw = text_width(style, &lab);
        draw_text_at(target, style, gx - lw / 2, ty + th + (28.0 * sy) as i32, &lab);
    }
    for (pct, col, lab) in [
        (95.0, TANK_RED, "HI-HI"),
        (80.0, TANK_AMBER, "HI"),
        (20.0, TANK_AMBER, "LO"),
        (5.0, TANK_RED, "LO-LO"),
    ] {
        let gx = tx + (tw as f64 * pct / 100.0) as i32;
        target.set_foreground(col);
        target.draw_line(gx, ty, gx, ty + th);
        draw_text_at(target, style, gx + 4, ty - (8.0 * sy) as i32, lab);
    }
    let pct = format!("{}%", inst_fmt(level, 0));
    draw_text_at(
        target,
        style,
        tx + tw + (12.0 * sx) as i32,
        ty + th / 2 + 4,
        &pct,
    );
    draw_text_at(target, style, b.x + 8, b.y + (16.0 * sy) as i32, label);
    target.set_foreground(if hovered { 0xffaa00 } else { style.line_color });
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
) {
    const WHITE: u32 = 0xffffff;
    let sx = b.w as f64 / 720.0;
    let sy = b.h as f64 / 480.0;
    target.set_foreground(WHITE);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let cx = b.x + b.w / 2 - (30.0 * sx) as i32;
    let cy = b.y + b.h / 2 + (10.0 * sy) as i32;
    let r = (b.w.min(b.h) / 2 - (50.0 * sy) as i32).max(8);
    target.set_foreground(TANK_PALE);
    target.fill_arc(cx - r, cy - r, 2 * r, 2 * r, 0, 360 * 64);
    let fill_top = cy + r - (2.0 * r as f64 * level / 100.0) as i32;
    target.set_foreground(TANK_FILL);
    let mut yy = fill_top;
    while yy <= cy + r {
        let dy = (yy - cy) as f64;
        let hw = ((r as f64 * r as f64 - dy * dy).max(0.0).sqrt()) as i32;
        target.draw_line(cx - hw, yy, cx + hw, yy);
        yy += 2;
    }
    target.set_foreground(TANK_INK);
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
        target.set_foreground(TANK_GRID);
        target.draw_line(cx + r + (4.0 * sx) as i32, gy, cx + r + (14.0 * sx) as i32, gy);
        draw_text_at(
            target,
            style,
            cx + r + (18.0 * sx) as i32,
            gy + 4,
            &v.to_string(),
        );
    }
    for (pct, col, lab) in [
        (95.0, TANK_RED, "HI-HI"),
        (80.0, TANK_AMBER, "HI"),
        (20.0, TANK_AMBER, "LO"),
        (5.0, TANK_RED, "LO-LO"),
    ] {
        let gy = cy + r - (2.0 * r as f64 * pct / 100.0) as i32;
        tank_mark_h(target, style, cx - r, cx + r, gy, col, lab, cx - r - (52.0 * sx) as i32);
    }
    let pct = format!("{}%", inst_fmt(level, 0));
    let pw2 = text_width(style, &pct);
    draw_text_at(
        target,
        style,
        cx - pw2 / 2,
        cy - r - (16.0 * sy) as i32,
        &pct,
    );
    draw_text_at(target, style, b.x + 8, b.y + (16.0 * sy) as i32, label);
    target.set_foreground(if hovered { 0xffaa00 } else { style.line_color });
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
) {
    const WHITE: u32 = 0xffffff;
    let sx = b.w as f64 / 720.0;
    let sy = b.h as f64 / 480.0;
    target.set_foreground(WHITE);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let tx = b.x + (90.0 * sx) as i32;
    let ty = b.y + (40.0 * sy) as i32;
    let tw = (54.0 * sx) as i32;
    let th = (370.0 * sy) as i32;
    target.set_foreground(TANK_PALE);
    target.fill_rect(tx, ty, tw, th);
    let fh = (th as f64 * level / 100.0) as i32;
    if fh > 0 {
        target.set_foreground(TANK_FILL);
        target.fill_rect(tx, ty + th - fh, tw, fh);
    }
    target.set_foreground(TANK_INK);
    target.draw_rect(tx, ty, tw, th);
    for v in (0..=100).step_by(10) {
        let gy = ty + th - (th * v / 100);
        let len = if v % 25 == 0 { 14.0 } else { 7.0 };
        target.set_foreground(TANK_GRID);
        target.draw_line(
            tx + tw + (4.0 * sx) as i32,
            gy,
            tx + tw + (4.0 * sx) as i32 + (len * sx) as i32,
            gy,
        );
        if v % 25 == 0 {
            draw_text_at(
                target,
                style,
                tx + tw + (24.0 * sx) as i32,
                gy + 4,
                &v.to_string(),
            );
        }
    }
    for (pct, col, lab) in [
        (95.0, TANK_RED, "HI-HI"),
        (80.0, TANK_AMBER, "HI"),
        (20.0, TANK_AMBER, "LO"),
        (5.0, TANK_RED, "LO-LO"),
    ] {
        let gy = ty + th - (th as f64 * pct / 100.0) as i32;
        target.set_foreground(col);
        target.draw_line(tx - (6.0 * sx) as i32, gy, tx, gy);
        draw_text_at(target, style, tx - (52.0 * sx) as i32, gy + 4, lab);
    }
    let fy = ty + th - (th as f64 * level / 100.0) as i32;
    target.set_foreground(TANK_RED);
    target.draw_line(tx - 2, fy, tx + tw + 2, fy);
    target.fill_rect(
        tx + tw + 2,
        fy - (5.0 * sy) as i32,
        (10.0 * sx) as i32,
        (10.0 * sy) as i32,
    );
    let pct = format!("{}%", inst_fmt(level, 0));
    let pw2 = text_width(style, &pct);
    draw_text_at(
        target,
        style,
        tx + (tw - pw2) / 2,
        ty + th + (18.0 * sy) as i32,
        &pct,
    );
    draw_text_at(target, style, b.x + 8, b.y + (16.0 * sy) as i32, label);
    target.set_foreground(if hovered { 0xffaa00 } else { style.line_color });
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
) {
    const WHITE: u32 = 0xffffff;
    const STEEL: u32 = 0x969696;
    let sx = b.w as f64 / 720.0;
    let sy = b.h as f64 / 480.0;
    target.set_foreground(WHITE);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let tx = b.x + (120.0 * sx) as i32;
    let ty = b.y + (40.0 * sy) as i32;
    let tw = (40.0 * sx) as i32;
    let th = (360.0 * sy) as i32;
    target.set_foreground(STEEL);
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
    target.set_foreground(TANK_PALE);
    target.fill_rect(tx, ty, tw, th);
    let fh = (th as f64 * level / 100.0) as i32;
    if fh > 0 {
        target.set_foreground(TANK_FILL);
        target.fill_rect(tx, ty + th - fh, tw, fh);
    }
    target.set_foreground(WHITE);
    target.fill_rect(tx + 6, ty + 4, 5, (th - 8).max(1));
    target.set_foreground(TANK_INK);
    target.draw_rect(tx, ty, tw, th);
    for v in (0..=100).step_by(25) {
        let gy = ty + th - (th * v / 100);
        let len = if v % 25 == 0 { 14.0 } else { 7.0 };
        target.set_foreground(TANK_GRID);
        target.draw_line(
            tx - (4.0 * sx) as i32 - (len * sx) as i32,
            gy,
            tx - (4.0 * sx) as i32,
            gy,
        );
        if v % 25 == 0 {
            let lab = v.to_string();
            let lw = text_width(style, &lab);
            draw_text_at(target, style, tx - (52.0 * sx) as i32 - lw + 24, gy + 4, &lab);
        }
    }
    for (pct, col, lab) in [
        (95.0, TANK_RED, "HI-HI"),
        (80.0, TANK_AMBER, "HI"),
        (20.0, TANK_AMBER, "LO"),
        (5.0, TANK_RED, "LO-LO"),
    ] {
        let gy = ty + th - (th as f64 * pct / 100.0) as i32;
        target.set_foreground(col);
        target.draw_line(tx, gy, tx + tw, gy);
        draw_text_at(target, style, tx + tw + (10.0 * sx) as i32, gy + 4, lab);
    }
    let pct = format!("{}%", inst_fmt(level, 0));
    draw_text_at(
        target,
        style,
        tx + tw + (10.0 * sx) as i32,
        ty + th + (34.0 * sy) as i32,
        &pct,
    );
    draw_text_at(target, style, b.x + 8, b.y + (16.0 * sy) as i32, label);
    target.set_foreground(if hovered { 0xffaa00 } else { style.line_color });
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
) {
    const WHITE: u32 = 0xffffff;
    let sx = b.w as f64 / 720.0;
    let sy = b.h as f64 / 480.0;
    target.set_foreground(WHITE);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let tx = b.x + (80.0 * sx) as i32;
    let ty = b.y + (50.0 * sy) as i32;
    let tw = (60.0 * sx) as i32;
    let th = (320.0 * sy) as i32;
    target.set_foreground(TANK_PALE);
    target.fill_rect(tx, ty, tw, th);
    let fh = (th as f64 * level / 100.0) as i32;
    if fh > 0 {
        target.set_foreground(TANK_FILL);
        target.fill_rect(tx, ty + th - fh, tw, fh);
    }
    target.set_foreground(TANK_INK);
    target.draw_rect(tx, ty, tw, th);
    for v in (0..=100).step_by(25) {
        let gy = ty + th - (th * v / 100);
        target.set_foreground(TANK_GRID);
        target.draw_line(tx + tw + 4, gy, tx + tw + (14.0 * sx) as i32, gy);
        draw_text_at(
            target,
            style,
            tx + tw + (18.0 * sx) as i32,
            gy + 4,
            &v.to_string(),
        );
    }
    for (pct, col, lab) in [
        (95.0, TANK_RED, "HI-HI"),
        (80.0, TANK_AMBER, "HI"),
        (20.0, TANK_AMBER, "LO"),
        (5.0, TANK_RED, "LO-LO"),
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
    draw_text_at(target, style, rx, ty + (40.0 * sy) as i32, &pct);
    // The 4-20 mA loop current tracks the level linearly.
    let ma = format!("{} mA", inst_fmt(4.0 + level / 100.0 * 16.0, 1));
    draw_text_at(target, style, rx, ty + (60.0 * sy) as i32, &ma);
    draw_text_at(target, style, rx, ty + (80.0 * sy) as i32, "4-20 mA loop");
    target.set_foreground(TANK_INK);
    target.draw_arc(rx, ty + (100.0 * sy) as i32, (16.0 * sx) as i32, (16.0 * sy) as i32, 0, 360 * 64);
    target.draw_arc(
        rx + (26.0 * sx) as i32,
        ty + (100.0 * sy) as i32,
        (16.0 * sx) as i32,
        (16.0 * sy) as i32,
        0,
        360 * 64,
    );
    draw_text_at(target, style, rx + 5, ty + (112.0 * sy) as i32, "+");
    draw_text_at(target, style, rx + (31.0 * sx) as i32, ty + (112.0 * sy) as i32, "-");
    draw_text_at(target, style, b.x + 8, b.y + (16.0 * sy) as i32, label);
    target.set_foreground(if hovered { 0xffaa00 } else { style.line_color });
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
) {
    const WHITE: u32 = 0xffffff;
    const SURFACE: u32 = 0x1450a0;
    let sx = b.w as f64 / 720.0;
    let sy = b.h as f64 / 480.0;
    target.set_foreground(WHITE);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let tx = b.x + (60.0 * sx) as i32;
    let ty = b.y + (60.0 * sy) as i32;
    let tw = (b.w as f64 - 200.0 * sx) as i32;
    let th = (340.0 * sy) as i32;
    let inset_bot = (40.0 * sx) as i32;
    // Basin: top width tw, bottom inset 40 each side.
    target.set_foreground(TANK_PALE);
    for y in ty..=(ty + th) {
        let f = if th > 0 { (y - ty) as f64 / th as f64 } else { 0.0 };
        let inset = (inset_bot as f64 * f) as i32;
        target.fill_rect(tx + inset, y, (tw - 2 * inset).max(1), 1);
    }
    let f = level / 100.0;
    let syy = ty + (th as f64 * (1.0 - f)) as i32;
    let inset = (inset_bot as f64 * (syy - ty) as f64 / th.max(1) as f64) as i32;
    if level > 0.0 {
        target.set_foreground(TANK_FILL);
        for y in syy..=(ty + th) {
            let ff = if th > 0 { (y - ty) as f64 / th as f64 } else { 0.0 };
            let ins = (inset_bot as f64 * ff) as i32;
            target.fill_rect(tx + ins, y, (tw - 2 * ins).max(1), 1);
        }
    }
    target.set_foreground(TANK_INK);
    target.draw_line(tx, ty, tx + tw, ty);
    target.draw_line(tx, ty, tx + inset_bot, ty + th);
    target.draw_line(tx + tw, ty, tx + tw - inset_bot, ty + th);
    target.draw_line(tx + inset_bot, ty + th, tx + tw - inset_bot, ty + th);
    target.set_foreground(SURFACE);
    target.draw_line(tx + inset, syy, tx + tw - inset, syy);
    for v in (0..=100).step_by(25) {
        let gy = ty + th - (th * v / 100);
        target.set_foreground(TANK_GRID);
        target.draw_line(tx - (14.0 * sx) as i32, gy, tx - (4.0 * sx) as i32, gy);
        let lab = v.to_string();
        let lw = text_width(style, &lab);
        draw_text_at(target, style, tx - (18.0 * sx) as i32 - lw, gy + 4, &lab);
        target.draw_line(tx + tw + 4, gy, tx + tw + (14.0 * sx) as i32, gy);
        draw_text_at(
            target,
            style,
            tx + tw + (18.0 * sx) as i32,
            gy + 4,
            &lab,
        );
    }
    let pct = format!("{}%", inst_fmt(level, 0));
    draw_text_at(
        target,
        style,
        tx + tw + (18.0 * sx) as i32,
        ty + 4,
        &pct,
    );
    draw_text_at(target, style, b.x + 8, b.y + (16.0 * sy) as i32, label);
    target.set_foreground(if hovered { 0xffaa00 } else { style.line_color });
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
) {
    const WHITE: u32 = 0xffffff;
    let sx = b.w as f64 / 720.0;
    let sy = b.h as f64 / 480.0;
    target.set_foreground(WHITE);
    target.fill_rect(b.x, b.y, b.w, b.h);
    let tx = b.x + (60.0 * sx) as i32;
    let ty = b.y + (30.0 * sy) as i32;
    let tw = (180.0 * sx) as i32;
    let th = (390.0 * sy) as i32;
    target.set_foreground(TANK_PALE);
    target.fill_rect(tx, ty, tw, th);
    let fh = (th as f64 * level / 100.0) as i32;
    if fh > 0 {
        target.set_foreground(TANK_FILL);
        target.fill_rect(tx, ty + th - fh, tw, fh);
    }
    target.set_foreground(TANK_INK);
    target.draw_rect(tx, ty, tw, th);
    for v in (0..=100).step_by(25) {
        let gy = ty + th - (th * v / 100);
        target.set_foreground(TANK_GRID);
        target.draw_line(tx + tw + 4, gy, tx + tw + (14.0 * sx) as i32, gy);
        draw_text_at(
            target,
            style,
            tx + tw + (18.0 * sx) as i32,
            gy + 4,
            &v.to_string(),
        );
    }
    for (pct, col, lab, active) in [
        (95.0, TANK_RED, "HI-HI", level >= 95.0),
        (80.0, TANK_AMBER, "HI", level >= 80.0),
        (20.0, TANK_AMBER, "LO", level <= 20.0),
        (5.0, TANK_RED, "LO-LO", level <= 5.0),
    ] {
        let gy = ty + th - (th as f64 * pct / 100.0) as i32;
        target.set_foreground(col);
        target.draw_line(tx, gy, tx + tw, gy);
        let lx = tx + tw + (64.0 * sx) as i32;
        let ls = (14.0 * sx) as i32;
        if active {
            target.fill_arc(lx, gy - (7.0 * sy) as i32, ls, ls, 0, 360 * 64);
        } else {
            target.draw_arc(lx, gy - (7.0 * sy) as i32, ls, ls, 0, 360 * 64);
        }
        draw_text_at(target, style, lx + (20.0 * sx) as i32, gy + 4, lab);
    }
    let pct = format!("{}%", inst_fmt(level, 0));
    let pw2 = text_width(style, &pct);
    draw_text_at(
        target,
        style,
        tx + (tw - pw2) / 2,
        ty + th + (18.0 * sy) as i32,
        &pct,
    );
    draw_text_at(target, style, b.x + 8, b.y + (16.0 * sy) as i32, label);
    target.set_foreground(if hovered { 0xffaa00 } else { style.line_color });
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
) {
    const PANEL: u32 = 0xe2e2e2;
    const FACE: u32 = 0xf8eecd;
    const BEZEL: u32 = 0x323232;
    const TICK: u32 = 0x141414;
    const RED: u32 = 0xc81e1e;
    const NEEDLE: u32 = 0x0f0f0f;
    target.set_foreground(PANEL);
    target.fill_rect(b.x, b.y, b.w, b.h);
    target.set_foreground(FACE);
    target.fill_rect(b.x + 6, b.y + 6, b.w - 12, b.h - 12);
    target.set_foreground(BEZEL);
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
        let col = if KDB[i] >= 0.0 { RED } else { TICK };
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
        let tw = text_width(style, &lab);
        draw_text_at(
            target,
            style,
            px + ((r as f64 - 26.0 * s) * sa) as i32 - tw / 2,
            py + ((r as f64 - 26.0 * s) * -ca) as i32 + 4,
            &lab,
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
    target.set_foreground(NEEDLE);
    target.draw_line(tail_x, tail_y, tip_x, tip_y);
    target.set_line_width(1);
    target.set_foreground(BEZEL);
    let hd = ((14.0 * s).round() as i32).max(3);
    target.fill_arc(px - hd / 2, py - hd / 2, hd, hd, 0, 360 * 64);
    let tw = text_width(style, "VU");
    draw_text_at(target, style, px - tw / 2, py - r + (34.0 * s) as i32, "VU");
    let tw2 = text_width(style, label);
    draw_text_at(
        target,
        style,
        px - tw2 / 2,
        py - r + (50.0 * s) as i32,
        label,
    );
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
) {
    const PANEL: u32 = 0xe8e8e8;
    const FACE: u32 = 0xfafaf8;
    const BEZEL: u32 = 0x323232;
    const TICK: u32 = 0x141414;
    const RED: u32 = 0xc81e1e;
    const NEEDLE: u32 = 0x0f0f0f;
    target.set_foreground(PANEL);
    target.fill_rect(b.x, b.y, b.w, b.h);
    target.set_foreground(FACE);
    target.fill_rect(b.x + 6, b.y + 6, b.w - 12, b.h - 12);
    target.set_foreground(BEZEL);
    target.draw_rect(b.x + 6, b.y + 6, b.w - 13, b.h - 13);
    let px = b.x + b.w / 2;
    let py = b.y + b.h - 14;
    let r = ((b.w.min(b.h) as f64 * 0.72) as i32).max(10);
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
            target.set_foreground(TICK);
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
        target.set_foreground(if f >= 0.99 { RED } else { TICK });
        target.draw_line(tx0, ty0, tx1, ty1);
        let lab = inst_fmt(min + f * (max - min), 0);
        let tw = text_width(style, &lab);
        draw_text_at(
            target,
            style,
            px + ((r as f64 - 26.0 * s) * sa) as i32 - tw / 2,
            py + ((r as f64 - 26.0 * s) * -ca) as i32 + 4,
            &lab,
        );
    }
    let a = (-half + sweep * frac).to_radians();
    let (dx, dy) = (a.sin(), -a.cos());
    let tip_x = px + ((r as f64 - 4.0 * s) * dx) as i32;
    let tip_y = py + ((r as f64 - 4.0 * s) * dy) as i32;
    let tail_x = px - (12.0 * s * dx) as i32;
    let tail_y = py - (12.0 * s * dy) as i32;
    target.set_line_width(2);
    target.set_foreground(NEEDLE);
    target.draw_line(tail_x, tail_y, tip_x, tip_y);
    target.set_line_width(1);
    target.set_foreground(BEZEL);
    let hd = ((14.0 * s).round() as i32).max(3);
    target.fill_arc(px - hd / 2, py - hd / 2, hd, hd, 0, 360 * 64);
    let tw2 = text_width(style, label);
    draw_text_at(
        target,
        style,
        px - tw2 / 2,
        py - r + (34.0 * s) as i32,
        label,
    );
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
        InstrumentWidget {
            state,
            kind: kind.to_string(),
            click_count: 0,
            on_click_cb: None,
            unit: String::new(),
            display_text,
        }
    }
    pub fn new_widget(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> InstrumentWidget {
        InstrumentWidget::new(name, kind, x, y, w, h)
    }
}

archetype_impl!(InstrumentWidget, Archetype::Instrument,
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
            let dp: u32 = if digits <= 1 { 0 } else { 1 };
            let shown = led_shown_digits(value, digits, dp);
            let cells: Vec<char> = shown.chars().collect();
            let dp_after = if dp > 0 {
                digits as i32 - dp as i32 - 1
            } else {
                -1
            };
            draw_segment_display(
                target, &style, b, &label, &cells, dp_after,
                SegKind::Seven, 0xff3c23, 0x340e0b,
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
                SegKind::Fourteen, 0xffb000, 0x3c2a08,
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
                SegKind::Sixteen, 0xffb000, 0x3c2a08,
            );
            return;
        }
        match k {
            "LedRed" => draw_led(target, &style, b, &label, (220, 30, 30), true),
            "LedGreen" => draw_led(target, &style, b, &label, (30, 200, 60), true),
            "LedBlue" => draw_led(target, &style, b, &label, (40, 120, 230), true),
            "PanelLampAmber" => draw_panel_lamp(target, &style, b, &label, (230, 160, 20), true),
            "PanelLampBlue" => draw_panel_lamp(target, &style, b, &label, (40, 120, 230), true),
            "PanelLampGreen" => draw_panel_lamp(target, &style, b, &label, (30, 200, 60), true),
            "PanelLampRed" => draw_panel_lamp(target, &style, b, &label, (220, 30, 30), true),
            "PanelLampWhite" => draw_panel_lamp(target, &style, b, &label, (235, 235, 235), true),
            "Beacon" => draw_beacon(target, &style, b, &label),
            "StackLight" => draw_stack_light(target, &style, b, &label),
            "RgbStatusLed" => draw_rgb_led(target, &style, b, &label),
            "AnalogGauge" => draw_dial_gauge(target, &style, b, &label, mn, mx, value, 1.01, ""),
            "PressureGauge" => draw_dial_gauge(target, &style, b, &label, mn, mx, value, 0.8, " psi"),
            "TemperatureGauge" => draw_dial_gauge(target, &style, b, &label, mn, mx, value, 0.7727, " C"),
            "VuMeter" => draw_dial_gauge(target, &style, b, &label, mn, mx, value, 0.8696, " VU"),
            "BarMeter" => draw_bar_meter(target, &style, b, &label, mn, mx, value),
            "FlowMeter" => draw_flow_meter(target, &style, b, &label, mn, mx, value),
            "Manometer" => draw_manometer(target, &style, b, &label, value),
            "DigitalReadout" => draw_digital_readout(target, &style, b, &label, value),
            "VerticalTankLevel" => draw_vertical_tank(target, &style, b, &label, value, self.state.hover),
            "HorizontalTankLevel" => draw_horizontal_tank(target, &style, b, &label, value, self.state.hover),
            "SphericalTankLevel" => draw_spherical_tank(target, &style, b, &label, value, self.state.hover),
            "LevelColumnGauge" => draw_level_column(target, &style, b, &label, value, self.state.hover),
            "SightGlassLevel" => draw_sight_glass(target, &style, b, &label, value, self.state.hover),
            "LevelTransmitter" => draw_level_transmitter(target, &style, b, &label, value, self.state.hover),
            "OpenChannelLevel" => draw_open_channel(target, &style, b, &label, value, self.state.hover),
            "TankLevelAlarms" => draw_tank_alarms(target, &style, b, &label, value, self.state.hover),
            "NeedleVu" => draw_needle_vu(target, &style, b, &label, value),
            "NeedleEdgewise" => draw_needle_generic(target, &style, b, &label, mn, mx, value, 100.0),
            "NeedleKnifeEdge" => draw_needle_generic(target, &style, b, &label, mn, mx, value, 240.0),
            "NeedleTapered" => draw_needle_generic(target, &style, b, &label, mn, mx, value, 270.0),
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
}

impl DisplayWidget {
    pub fn new(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> DisplayWidget {
        DisplayWidget {
            state: new_state(name, x, y, w, h),
            kind: kind.to_string(),
            click_count: 0,
            on_click_cb: None,
            progress: 0.0,
        }
    }
    pub fn new_widget(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> DisplayWidget {
        DisplayWidget::new(name, kind, x, y, w, h)
    }
}

archetype_impl!(DisplayWidget, Archetype::Display,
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
