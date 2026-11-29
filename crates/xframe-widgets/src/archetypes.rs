//! The 12 archetype widget implementations.
//!
//! Every one of the 547 widgets in `data/registry.json` is built from
//! one of these archetypes (plus `XGraph` in `graph.rs` and
//! `XSpreadsheet` in `spreadsheet.rs` for the two outliers). An
//! archetype is a state machine: bounds, visible/enabled/focused/
//! pressed/hover, value/min/max, on_click, and the draw / button-press /
//! release / motion / key handlers, following the C++ semantics surveyed
//! in `widgets/common/` (see `widget.rs` for the shared helpers).

use xframe_core::draw::{draw_checkmark, draw_polished, draw_text_centered, draw_text_left, draw_triangle_down};
use xframe_core::{DrawTarget, StyleManager};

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

/// Instrumentation widget (gauge, meter, lamp, valve, ...): a value
/// in [min, max] with a unit, drawn as a dial/needle + label.
pub struct InstrumentWidget {
    pub state: WidgetState,
    pub kind: String,
    pub click_count: u32,
    pub on_click_cb: Option<Box<dyn FnMut()>>,
    pub unit: String,
}

impl InstrumentWidget {
    pub fn new(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> InstrumentWidget {
        InstrumentWidget {
            state: new_state(name, x, y, w, h),
            kind: kind.to_string(),
            click_count: 0,
            on_click_cb: None,
            unit: String::new(),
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
        draw_polished(target, &style, b.x, b.y, b.x + b.w, b.y + b.h);
        // Dial: an arc + a needle at the value's angle.
        let cx = b.x + b.w / 2;
        let cy = b.y + b.h / 2 + 6;
        let r = ((b.w.min(b.h) / 2) - 6).max(6);
        target.set_foreground(style.outline_color);
        target.draw_arc(cx - r, cy - r, 2 * r, 2 * r, 180 * 64, 180 * 64);
        let (mn, mx) = (self.state.min, self.state.max);
        let f = if mx <= mn {
            0.0
        } else {
            ((self.state.value - mn) / (mx - mn)).clamp(0.0, 1.0)
        };
        let ang = std::f64::consts::PI * (1.0 - f);
        let nx = cx + (r as f64 * ang.cos()) as i32;
        let ny = cy - (r as f64 * ang.sin()) as i32;
        target.set_foreground(style.line_color);
        target.draw_line(cx, cy, nx, ny);
        let label = if self.unit.is_empty() {
            format!("{}", self.state.value)
        } else {
            format!("{} {}", self.state.value, self.unit)
        };
        draw_text_centered(target, &style, b.x, b.y + b.h - 18, b.x + b.w, b.y + b.h - 2, &label);
        if !self.state.text.is_empty() {
            draw_text_centered(target, &style, b.x, b.y + 2, b.x + b.w, b.y + 16, &self.state.text);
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
