//! The [`Widget`] trait and the shared state machine — the common
//! interface all 562 C++ widget classes share (`set_bounds`, `contains`,
//! `get/set_text`, `get/set_visible`, `get/set_enabled`,
//! `get/set_style_name`, `width`/`height`, `draw`, `on_button_press` /
//! `on_button_release` / `on_key` / `on_motion`), plus the per-family
//! extras (`value`/`min`/`max`, `on_click`) the header survey found.
//!
//! The state machine follows the C++ semantics exactly where they were
//! established (GtkButton, from the survey):
//! * press (button 1, inside, enabled) sets `pressed` + `focused`;
//! * release clears `pressed` and fires `on_click` only when still inside;
//! * Return / space fires `on_click` when focused + enabled;
//! * draw is polished + centred text; disabled text is grey
//!   (140,140,140); pressed swaps fill/outline; focused draws an inner
//!   rect inset 3.

use xframe_core::draw::{draw_polished, draw_text_centered};
use xframe_core::{DrawTarget, Srgb, Style, StyleManager};

use crate::state::{Key, Rect, WidgetState};

/// One implementation per archetype (not 562 hand files). The registry
/// maps each of the 562 widgets to one of these + a `kind` string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Archetype {
    Button,
    Toggle,
    Label,
    Entry,
    Range,
    ListSel,
    Container,
    Chart,
    Indicator,
    Instrument,
    Dialog,
    Display,
    /// XGraph (own module).
    Graph,
    /// XSpreadsheet (own module).
    Spreadsheet,
    /// Monitor widgets (own module: `monitor`).
    Monitor,
}

impl Archetype {
    /// All 15 archetypes, in registry order.
    pub const ALL: [Archetype; 15] = [
        Archetype::Button,
        Archetype::Toggle,
        Archetype::Label,
        Archetype::Entry,
        Archetype::Range,
        Archetype::ListSel,
        Archetype::Container,
        Archetype::Chart,
        Archetype::Indicator,
        Archetype::Instrument,
        Archetype::Dialog,
        Archetype::Display,
        Archetype::Graph,
        Archetype::Spreadsheet,
        Archetype::Monitor,
    ];

    pub fn name(&self) -> &'static str {
        match self {
            Archetype::Button => "Button",
            Archetype::Toggle => "Toggle",
            Archetype::Label => "Label",
            Archetype::Entry => "Entry",
            Archetype::Range => "Range",
            Archetype::ListSel => "ListSel",
            Archetype::Container => "Container",
            Archetype::Chart => "Chart",
            Archetype::Indicator => "Indicator",
            Archetype::Instrument => "Instrument",
            Archetype::Dialog => "Dialog",
            Archetype::Display => "Display",
            Archetype::Graph => "Graph",
            Archetype::Spreadsheet => "Spreadsheet",
            Archetype::Monitor => "Monitor",
        }
    }
}

/// The widget interface. `&mut dyn Widget` is the Rust equivalent of a
/// C++ widget pointer: the container / palette / layout code holds widgets
/// this way and drives them through these methods.
pub trait Widget {
    /// Registry name, e.g. `"GtkButton"`.
    fn name(&self) -> &str;
    fn archetype(&self) -> Archetype;
    /// The archetype's specialisation tag, e.g. `"Button"` or, for an
    /// Indicator widget, the fdi def name (`"Bollinger Bands"`).
    fn kind(&self) -> &str;

    fn state(&self) -> &WidgetState;
    fn state_mut(&mut self) -> &mut WidgetState;

    // -- shared accessors (defaulted; every C++ class has these) --
    fn set_bounds(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.state_mut().bounds = Rect::new(x, y, w, h);
        self.sync_bounds();
    }
    /// Hook run after `set_bounds` updates the widget's own bounds:
    /// archetypes that draw through an inner widget / view (Chart
    /// delegates to an `XGraph`, Indicator to an inner
    /// `IndicatorWidget`, both with their own `state` + `PlotView`)
    /// propagate the new bounds there. Default: nothing to sync.
    /// (Without this the inner keeps its construction bounds and the
    /// widget draws at (0, 0) after a move — the demo, palette and
    /// layout all call `set_bounds` after `create`.)
    fn sync_bounds(&mut self) {}
    fn bounds(&self) -> Rect {
        self.state().bounds
    }
    fn contains(&self, x: i32, y: i32) -> bool {
        self.state().contains(x, y)
    }
    fn width(&self) -> i32 {
        self.state().width()
    }
    fn height(&self) -> i32 {
        self.state().height()
    }
    fn set_visible(&mut self, v: bool) {
        self.state_mut().visible = v;
    }
    fn visible(&self) -> bool {
        self.state().visible
    }
    fn set_enabled(&mut self, e: bool) {
        self.state_mut().enabled = e;
    }
    fn enabled(&self) -> bool {
        self.state().enabled
    }
    fn set_focused(&mut self, f: bool) {
        self.state_mut().focused = f;
    }
    fn focused(&self) -> bool {
        self.state().focused
    }
    fn pressed(&self) -> bool {
        self.state().pressed
    }
    fn hover(&self) -> bool {
        self.state().hover
    }
    fn set_text(&mut self, t: &str) {
        self.state_mut().text = t.to_string();
    }
    fn text(&self) -> &str {
        &self.state().text
    }
    fn set_style_name(&mut self, s: &str) {
        self.state_mut().style_name = s.to_string();
    }
    fn style_name(&self) -> &str {
        &self.state().style_name
    }

    // -- valued widgets (Range / Instrument / SpinButton; default: the
    //    state value, clamped on set) --
    fn value(&self) -> f64 {
        self.state().value
    }
    fn set_value(&mut self, v: f64) {
        let c = self.state().clamp_value(v);
        self.state_mut().value = c;
    }
    fn min(&self) -> f64 {
        self.state().min
    }
    fn max(&self) -> f64 {
        self.state().max
    }
    fn set_range(&mut self, min: f64, max: f64) {
        let s = self.state_mut();
        s.min = min;
        s.max = max;
        let v = s.value;
        s.value = s.clamp_value(v);
    }
    fn step(&self) -> f64 {
        self.state().step
    }
    fn set_step(&mut self, step: f64) {
        self.state_mut().step = step;
    }

    // -- toggle widgets (default: unchecked, no-op set) --
    fn checked(&self) -> bool {
        false
    }
    fn set_checked(&mut self, _checked: bool) {}
    fn set_inconsistent(&mut self, _v: bool) {}

    // -- list / selection widgets (default: no items) --
    fn items(&self) -> &[String] {
        &[]
    }
    fn selected(&self) -> Option<usize> {
        None
    }
    fn select(&mut self, _index: usize) {}

    // -- Phase 1 generic setters (default: no-op; archetypes override
    //    the ones their class supports) --
    fn set_password(&mut self, _v: bool) {}
    fn set_show_password(&mut self, _v: bool) {}
    fn set_cursor_visible(&mut self, _v: bool) {}
    fn set_direction(&mut self, _v: i32) {}
    fn set_page_increment(&mut self, _v: f64) {}
    fn set_page_size(&mut self, _v: f64) {}
    fn set_multi_select(&mut self, _v: bool) {}
    fn set_items(&mut self, _items: &[String]) {}
    // -- Phase 2 per-widget setters (proposal §2.1–§2.10 + CheckListBox;
    //    default: no-op; archetypes override the ones their class supports) --
    fn set_default(&mut self, _v: bool) {}
    fn set_cancel(&mut self, _v: bool) {}
    fn set_modal_result(&mut self, _v: i32) {}
    fn set_kind(&mut self, _v: i32) {}
    fn set_layout(&mut self, _v: i32) {}
    fn set_alignment(&mut self, _v: i32) {}
    fn set_char_case(&mut self, _v: i32) {}
    fn set_numbers_only(&mut self, _v: bool) {}
    fn set_hide_selection(&mut self, _v: bool) {}
    fn set_auto_select(&mut self, _v: bool) {}
    fn set_transparent(&mut self, _v: bool) {}
    fn set_show_accel_char(&mut self, _v: bool) {}
    fn set_focus_control(&mut self, _v: &str) {}
    fn set_allow_grayed(&mut self, _v: bool) {}
    fn set_value_checked(&mut self, _v: &str) {}
    fn set_value_unchecked(&mut self, _v: &str) {}
    fn set_group_id(&mut self, _v: i32) {}
    fn set_style(&mut self, _v: i32) {}
    fn set_drop_down_count(&mut self, _v: i32) {}
    fn set_drop_down_width(&mut self, _v: i32) {}
    fn set_sorted(&mut self, _v: bool) {}
    fn set_read_only(&mut self, _v: bool) {}
    fn set_auto_complete(&mut self, _v: bool) {}
    fn set_selected_row(&mut self, _v: i32) {}
    fn set_row_height(&mut self, _v: i32) {}
    fn set_page_step(&mut self, _v: f64) {}
    fn set_orientation_vertical(&mut self, _v: bool) {}
    fn set_marks(&mut self, _v: &[f64]) {}
    fn set_show_sel_range(&mut self, _v: bool) {}
    fn set_sel_start(&mut self, _v: f64) {}
    fn set_sel_end(&mut self, _v: f64) {}
    fn set_scroll_bars(&mut self, _v: i32) {}
    fn set_want_tabs(&mut self, _v: bool) {}
    fn set_want_returns(&mut self, _v: bool) {}
    fn set_yalign(&mut self, _v: f64) {}
    fn set_checked_items(&mut self, _csv: &str) {}
    /// Load OHLCV CSV text into this widget (`csv::parse_ohlcv_csv`
    /// format: `date,open,high,low,close[,volume]`). Returns the number
    /// of rows loaded. Default: this widget plots no data series.
    /// Chart widgets override it (`ChartWidget` picks the series for
    /// its kind; `XGraph` loads candles).
    fn load_csv_data(&mut self, _csv: &str) -> Result<usize, String> {
        Err(format!(
            "{} plots no data series, so CSV data cannot be loaded into it",
            self.name()
        ))
    }
    // --- Phase 3 (Inspector properties §2.11-§2.22) ---
    fn set_show_text(&mut self, _v: bool) {}
    fn set_pulsing(&mut self, _v: bool) {}
    fn set_inverted(&mut self, _v: bool) {}
    fn set_position(&mut self, _v: f64) {}
    fn set_position_int(&mut self, _v: i32) {}
    fn set_min(&mut self, _v: f64) {}
    fn set_max(&mut self, _v: f64) {}
    fn set_fraction(&mut self, _v: f64) {}
    fn set_digits(&mut self, _d: i32) {}
    fn set_editable(&mut self, _v: bool) {}
    fn set_show_week_numbers(&mut self, _v: bool) {}
    fn set_stretch(&mut self, _v: bool) {}
    fn set_proportional(&mut self, _v: bool) {}
    fn set_center(&mut self, _v: bool) {}
    fn set_tab_width(&mut self, _v: i32) {}
    fn set_tab_position(&mut self, _v: i32) {}
    fn set_group_index(&mut self, _v: i32) {}
    fn set_allow_all_up(&mut self, _v: bool) {}
    fn set_flat(&mut self, _v: bool) {}
    fn set_view_style(&mut self, _v: i32) {}
    fn set_grid_lines(&mut self, _v: bool) {}
    fn set_row_select(&mut self, _v: bool) {}
    fn set_sort_type(&mut self, _v: i32) {}
    fn set_indent(&mut self, _v: i32) {}
    fn set_show_buttons(&mut self, _v: bool) {}
    fn set_show_lines(&mut self, _v: bool) {}
    fn set_show_root(&mut self, _v: bool) {}
    fn set_min_size(&mut self, _v: i32) {}
    fn set_resize_style(&mut self, _v: i32) {}
    fn set_auto_snap(&mut self, _v: bool) {}
    fn set_size_grip(&mut self, _v: bool) {}
    fn set_show_captions(&mut self, _v: bool) {}
    fn set_button_width(&mut self, _v: i32) {}
    fn set_button_height(&mut self, _v: i32) {}
    fn set_shape(&mut self, _v: i32) {}
    fn set_pen_color(&mut self, _c: Srgb) {}
    fn set_pen_width(&mut self, _v: i32) {}
    fn set_frozen_cols(&mut self, _v: i32) {}
    fn set_frozen_rows(&mut self, _v: i32) {}
    fn set_default_col_width(&mut self, _v: i32) {}
    fn set_grid_line_width(&mut self, _v: i32) {}
    fn set_grid_size(&mut self, _cols: i32, _rows: i32) {}
    fn set_inset(&mut self, _v: i32) {}
    fn set_top_inset(&mut self, _v: i32) {}
    fn set_header_height(&mut self, _v: i32) {}
    fn set_headers_visible(&mut self, _v: bool) {}
    fn set_current_page(&mut self, _v: i32) {}
    fn set_tab_height(&mut self, _v: i32) {}
    fn set_pixel_size(&mut self, _v: i32) {}
    fn set_filename(&mut self, _v: &str) {}
    fn set_date(&mut self, _y: i32, _m: i32, _d: i32) {}
    fn set_orientation(&mut self, _v: i32) {}
    fn set_bar_color_rgb(&mut self, _r: u8, _g: u8, _b: u8) {}
    fn set_trough_color_rgb(&mut self, _r: u8, _g: u8, _b: u8) {}
    fn set_grid_color_rgb(&mut self, _r: u8, _g: u8, _b: u8) {}
    fn set_selected_fill_color_rgb(&mut self, _r: u8, _g: u8, _b: u8) {}
    fn set_selected_text_color_rgb(&mut self, _r: u8, _g: u8, _b: u8) {}
    fn set_today_color_rgb(&mut self, _r: u8, _g: u8, _b: u8) {}
    fn set_dim_text_color_rgb(&mut self, _r: u8, _g: u8, _b: u8) {}
    fn set_weekends_color_rgb(&mut self, _r: u8, _g: u8, _b: u8) {}
    fn set_disabled_color_rgb(&mut self, _r: u8, _g: u8, _b: u8) {}
    fn set_default_color_rgb(&mut self, _r: u8, _g: u8, _b: u8) {}
    fn set_none_color_rgb(&mut self, _r: u8, _g: u8, _b: u8) {}
    fn set_fill_color(&mut self, _c: Srgb) {}
    fn set_max_length(&mut self, _v: i32) {}
    fn set_xalign(&mut self, _v: f64) {}

    // --- Phase 4 (Inspector properties §2.22 Stock/Instrumentation) ---
    // Generic named dispatch: the designer canvas routes Phase 4 table
    // props here by kind; archetypes override the ones their class
    // supports and return true when the prop changed live state, false
    // when the prop is model-only for that archetype (the model still
    // holds the value and the generator emits it).
    fn set_named_color(&mut self, _name: &str, _c: Srgb) -> bool {
        false
    }
    fn set_named_double(&mut self, _name: &str, _v: f64) -> bool {
        false
    }
    fn set_named_int(&mut self, _name: &str, _v: i32) -> bool {
        false
    }
    fn set_named_bool(&mut self, _name: &str, _v: bool) -> bool {
        false
    }
    fn set_named_string(&mut self, _name: &str, _v: &str) -> bool {
        false
    }
    fn set_y_range(&mut self, _min: f64, _max: f64) -> bool {
        false
    }
    fn set_anchor(&mut self, _i: usize, _bar: f64, _price: f64) -> bool {
        false
    }
    fn set_value_str(&mut self, _v: &str) -> bool {
        false
    }

    // -- containers (default: no children) --
    fn children_count(&self) -> usize {
        0
    }
    fn active_page(&self) -> usize {
        0
    }

    // -- activation: how many times the widget's primary action fired
    //    (button click, toggle, entry Return, dialog response). --
    fn click_count(&self) -> u32 {
        0
    }

    /// Fire the primary action (increments the click count and runs the
    /// archetype's own effect). The default is a no-op.
    fn on_click(&mut self) {}

    // -- drawing and events --
    fn draw(&self, target: &mut dyn DrawTarget, styles: &mut StyleManager);
    fn on_button_press(&mut self, x: i32, y: i32, button: u32) -> bool;
    fn on_button_release(&mut self, x: i32, y: i32, button: u32) -> bool;
    fn on_motion(&mut self, _x: i32, _y: i32) -> bool {
        false
    }
    fn on_key(&mut self, key: Key, text: Option<char>) -> bool;
}

// ---------------------------------------------------------------------------
// Shared state-machine helpers (the GtkButton semantics, reused by the
// button-like archetypes).
// ---------------------------------------------------------------------------

/// Press (button 1, inside, enabled): set `pressed` + `focused`.
/// Returns true when the press was taken.
pub fn button_press(state: &mut WidgetState, x: i32, y: i32, button: u32) -> bool {
    if !state.contains(x, y) || !state.enabled {
        return false;
    }
    if button == crate::state::button::LEFT {
        state.pressed = true;
        state.focused = true;
        return true;
    }
    false
}

/// Release: clear `pressed`; return true when the release completes a
/// click (button 1, was pressed, still inside, enabled).
pub fn button_release_click(state: &mut WidgetState, x: i32, y: i32, button: u32) -> bool {
    if button != crate::state::button::LEFT {
        return false;
    }
    let was_pressed = state.pressed;
    state.pressed = false;
    was_pressed && state.enabled && state.bounds.contains(x, y)
}

/// Return / space activates a focused, enabled widget (C++ `on_key`).
pub fn key_activates(state: &WidgetState, key: Key) -> bool {
    if !state.focused || !state.enabled {
        return false;
    }
    matches!(key, Key::Return | Key::Char(' ') | Key::Other(32))
}

/// The C++ button draw: polished + centred text; disabled text grey
/// (140,140,140); pressed swaps fill/outline; focused draws an inner
/// rect inset 3. `style` is the widget's resolved style.
pub fn draw_button_body(
    target: &mut dyn DrawTarget,
    style: &Style,
    state: &WidgetState,
    disabled_text_color: u32,
) {
    let mut st = style.clone();
    if state.pressed {
        std::mem::swap(&mut st.fill_color, &mut st.outline_color);
    }
    if !state.enabled {
        st.text_color = disabled_text_color;
    }
    let b = state.bounds;
    draw_polished(target, &st, b.x, b.y, b.right(), b.bottom());
    if state.focused {
        target.set_foreground(st.outline_color);
        target.draw_rect(b.x + 3, b.y + 3, b.w - 6, b.h - 6);
    }
    if !state.text.is_empty() {
        draw_text_centered(target, &st, b.x, b.y, b.right(), b.bottom(), &state.text);
    }
}

/// Resolve a widget's style: its own `style_name`, else the manager's
/// active style (C++ `SStyle_Manager::resolve`).
pub fn resolve_style(styles: &mut StyleManager, style_name: &str) -> Style {
    styles.resolve(style_name)
}
