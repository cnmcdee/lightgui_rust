//! Getter/setter pass: defaults match the pre-pass hardcoded values,
//! setters round-trip, and a changed colour changes the rendering
//! (while the defaults render exactly as before — see the pixel-hash
//! harness used during the pass).

use xframe_core::{Canvas, Srgb, StyleManager};
use xframe_widgets::indicators::IndicatorWidget as IndInner;
use xframe_widgets::{
    ButtonWidget, ChartWidget, ContainerWidget, DialogWidget, DisplayWidget, EntryWidget,
    InstrumentWidget, ListSelWidget, RangeWidget, ToggleWidget, Widget, XGraph, XSpreadsheet,
};

fn hash_canvas(target: &Canvas) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for y in 0..300 {
        for x in 0..400 {
            h ^= target.get_pixel(x, y) as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
    }
    h
}

fn draw_hash(w: &dyn Widget) -> u64 {
    let (mut target, mut styles) = (Canvas::new(400, 300), StyleManager::new());
    w.draw(&mut target, &mut styles);
    hash_canvas(&target)
}

#[test]
fn button_disabled_text_and_on() {
    let mut b = ButtonWidget::new("GtkButton", "Button", 0, 0, 200, 90);
    assert_eq!(b.get_disabled_text_color(), Srgb::new(140, 140, 140));
    assert!(!b.get_on());
    b.set_disabled_text_color(Srgb::new(255, 0, 0));
    assert_eq!(b.get_disabled_text_color(), Srgb::new(255, 0, 0));
    b.set_on(true);
    assert!(b.get_on());
    // A disabled button draws without panicking with a custom colour.
    // (No render-difference assertion here: the headless Canvas style
    // has no font metrics, so draw_text_centered is a no-op in tests;
    // the colour is honoured on a live target with fonts.)
    let mut b1 = ButtonWidget::new("GtkButton", "Button", 0, 0, 200, 90);
    b1.set_text("Hi");
    b1.set_enabled(false);
    b1.set_disabled_text_color(Srgb::new(255, 0, 0));
    let _ = draw_hash(&b1);
    // Toggle shares the helper.
    let mut t = ToggleWidget::new("GtkToggleButton", "Toggle", 0, 0, 200, 90);
    assert_eq!(t.get_disabled_text_color(), Srgb::new(140, 140, 140));
    t.set_disabled_text_color(Srgb::new(0, 255, 0));
    assert_eq!(t.get_disabled_text_color(), Srgb::new(0, 255, 0));
}

#[test]
fn entry_range_listsel_state() {
    let mut e = EntryWidget::new("GtkEntry", "Entry", 0, 0, 200, 90);
    assert!(e.get_editable() && !e.get_password() && !e.get_multiline());
    e.set_password(true);
    e.set_multiline(true);
    e.set_editable(false);
    assert!(!e.get_editable() && e.get_password() && e.get_multiline());
    let mut r = RangeWidget::new("GtkScale", "Scale", 0, 0, 200, 90);
    assert_eq!(r.get_orientation(), "horizontal");
    assert!(r.get_show_value());
    assert_eq!(r.get_digits(), 0);
    r.set_orientation("vertical");
    r.set_show_value(false);
    r.set_digits(2);
    assert_eq!(r.get_orientation(), "vertical");
    assert!(!r.get_show_value() && r.get_digits() == 2);
    assert_eq!(r.step(), 1.0);
    r.set_step(0.5);
    assert_eq!(r.step(), 0.5);
    let mut l = ListSelWidget::new("GtkListBox", "List", 0, 0, 200, 90);
    assert_eq!(l.get_selected_fill(), Srgb::new(198, 220, 245));
    assert_eq!(l.get_row_height(), 20);
    assert!(!l.get_multi_select());
    l.set_selected_fill(Srgb::new(1, 2, 3));
    l.set_row_height(30);
    l.set_multi_select(true);
    assert_eq!(l.get_selected_fill(), Srgb::new(1, 2, 3));
    assert_eq!(l.get_row_height(), 30);
    assert!(l.get_multi_select());
}

#[test]
fn container_dialog_display_chart() {
    let mut c = ContainerWidget::new("GtkBox", "Box", 0, 0, 200, 90);
    assert_eq!(c.active_page(), 0);
    c.set_active_page(2);
    assert_eq!(c.active_page(), 2);
    let mut d = DialogWidget::new("GtkDialog", "Dialog", 0, 0, 200, 90);
    assert!(!d.get_modal() && d.get_result() == 0);
    d.set_modal(true);
    d.set_result(42);
    assert!(d.get_modal() && d.get_result() == 42);
    let mut p = DisplayWidget::new("GtkProgressBar", "Progress", 0, 0, 200, 90);
    assert_eq!(p.get_progress(), 0.0);
    p.set_progress(0.5);
    assert_eq!(p.get_progress(), 0.5);
    let ch = ChartWidget::new("StockParallelChannel", "ParallelChannel", 0, 0, 200, 90);
    assert_eq!(ch.get_overlay(), Some("ParallelChannel"));
    let plain = ChartWidget::new("StockLineChart", "LineChart", 0, 0, 200, 90);
    assert_eq!(plain.get_overlay(), None);
}

#[test]
fn instrument_defaults_follow_cpp() {
    // Tank palette (C++ InstHorizontalTankLevel).
    let t = InstrumentWidget::new("InstHorizontalTankLevel", "HorizontalTankLevel", 0, 0, 200, 90);
    assert_eq!(t.get_white_color(), Srgb::new(255, 255, 255));
    assert_eq!(t.get_ink_color(), Srgb::new(60, 60, 60));
    assert_eq!(t.get_pale_color(), Srgb::new(235, 242, 248));
    assert_eq!(t.get_fill_color(), Srgb::new(40, 120, 200));
    assert_eq!(t.get_grid_color(), Srgb::new(210, 210, 210));
    assert_eq!(t.get_amber_color(), Srgb::new(220, 150, 0));
    assert_eq!(t.get_red_color(), Srgb::new(200, 30, 30));
    assert_eq!(t.get_hover_color(), Srgb::new(255, 170, 0));
    // Dial gauge (C++ InstAnalogGauge).
    let g = InstrumentWidget::new("InstAnalogGauge", "AnalogGauge", 0, 0, 200, 90);
    assert_eq!(g.get_face_color(), Srgb::new(245, 245, 240));
    assert_eq!(g.get_ink_color(), Srgb::new(40, 40, 40));
    assert_eq!(g.get_needle_line_width(), 3);
    // Needle faces differ per kind.
    let vu = InstrumentWidget::new("InstNeedleVu", "NeedleVu", 0, 0, 200, 90);
    assert_eq!(vu.get_face_color(), Srgb::new(248, 238, 205));
    assert_eq!(vu.get_panel_color(), Srgb::new(226, 226, 226));
    let eg = InstrumentWidget::new("InstNeedleEdgewise", "NeedleEdgewise", 0, 0, 200, 90);
    assert_eq!(eg.get_face_color(), Srgb::new(250, 250, 248));
    assert_eq!(eg.get_panel_color(), Srgb::new(232, 232, 232));
    // Segment displays (C++ InstLedDigits1 / InstSeg14Display1).
    let d1 = InstrumentWidget::new("InstLedDigits1", "LedDigits1", 0, 0, 200, 90);
    assert_eq!(d1.get_seg7_lit_color(), Srgb::new(255, 60, 35));
    assert_eq!(d1.get_seg7_dim_color(), Srgb::new(24, 15, 13));  // audit G5 Dec 2026: ghost segments dimmed
    assert_eq!(d1.get_seg_bg_color(), Srgb::new(12, 12, 14));
    let s14 = InstrumentWidget::new("InstSeg14Display1", "Seg14Display1", 0, 0, 200, 90);
    assert_eq!(s14.get_seg14_lit_color(), Srgb::new(255, 176, 0));
    assert_eq!(s14.get_seg14_dim_color(), Srgb::new(26, 20, 10));  // audit G5 Dec 2026: ghost segments dimmed
    // LED / lamp per-kind colours + on state.
    let led = InstrumentWidget::new("InstLedRed", "LedRed", 0, 0, 200, 90);
    assert_eq!(led.get_led_color(), Srgb::new(220, 30, 30));
    assert!(led.get_on());
    let lamp = InstrumentWidget::new("InstPanelLampWhite", "PanelLampWhite", 0, 0, 200, 90);
    assert_eq!(lamp.get_lamp_color(), Srgb::new(235, 235, 235));
    // Stack light tiers + RGB channels.
    let st = InstrumentWidget::new("InstStackLight", "StackLight", 0, 0, 200, 90);
    assert!(st.get_stack_red_on() && !st.get_stack_amber_on() && st.get_stack_green_on());
    let rgb = InstrumentWidget::new("InstRgbStatusLed", "RgbStatusLed", 0, 0, 200, 90);
    assert!(rgb.get_red_on() && rgb.get_green_on() && !rgb.get_blue_on());
    assert_eq!(rgb.get_blue_channel_color(), Srgb::new(40, 120, 230));
    // Bar meter marker width (C++ InstBarMeter::marker_line_width_, 3).
    let bm = InstrumentWidget::new("InstBarMeter", "BarMeter", 0, 0, 200, 90);
    assert_eq!(bm.get_marker_line_width(), 3);
    assert_eq!(bm.get_green_color(), Srgb::new(0, 150, 0));
}

#[test]
fn instrument_setter_changes_rendering() {
    let t0 = InstrumentWidget::new("InstHorizontalTankLevel", "HorizontalTankLevel", 0, 0, 200, 90);
    let h0 = draw_hash(&t0);
    let mut t1 = InstrumentWidget::new("InstHorizontalTankLevel", "HorizontalTankLevel", 0, 0, 200, 90);
    t1.set_fill_color(Srgb::new(255, 0, 0));
    assert_ne!(draw_hash(&t1), h0);
    let mut t2 = InstrumentWidget::new("InstHorizontalTankLevel", "HorizontalTankLevel", 0, 0, 200, 90);
    t2.set_fill_color(Srgb::new(40, 120, 200));
    assert_eq!(draw_hash(&t2), h0);
    // Turning the LED off dims it.
    let l0 = InstrumentWidget::new("InstLedRed", "LedRed", 0, 0, 200, 90);
    let lh0 = draw_hash(&l0);
    let mut l1 = InstrumentWidget::new("InstLedRed", "LedRed", 0, 0, 200, 90);
    l1.set_on(false);
    assert_ne!(draw_hash(&l1), lh0);
}

#[test]
fn graph_and_spreadsheet_colours() {
    let mut g = XGraph::new("XGraph", 0, 0, 200, 90);
    assert_eq!(g.get_grid_color(), Srgb::new(225, 225, 225));
    g.set_grid_color(Srgb::new(1, 2, 3));
    assert_eq!(g.get_grid_color(), Srgb::new(1, 2, 3));
    g.add_line_series("s", Srgb::new(10, 20, 30), vec![1.0, 2.0, 3.0]);
    assert_eq!(g.get_series_color(0), Some(Srgb::new(10, 20, 30)));
    g.set_series_color(0, Srgb::new(200, 0, 0));
    assert_eq!(g.get_series_color(0), Some(Srgb::new(200, 0, 0)));
    assert_eq!(g.get_series_color(9), None);
    let mut ss = XSpreadsheet::new("XSpreadsheet", 0, 0, 200, 90);
    assert_eq!(ss.get_background_color(), Srgb::new(255, 255, 255));
    assert_eq!(ss.get_grid_color(), Srgb::new(205, 205, 205));
    assert_eq!(ss.get_header_fill_color(), Srgb::new(232, 232, 232));
    assert_eq!(ss.get_active_fill_color(), Srgb::new(198, 220, 245));
    assert_eq!(ss.get_selection_fill_color(), Srgb::new(220, 235, 250));
    assert_eq!(ss.get_row_height(), 20);
    assert_eq!(ss.get_frozen_rows(), 0);
    assert_eq!(ss.get_frozen_cols(), 1);
    assert_eq!(ss.get_active_cell(), (0, 0));
    ss.set_background_color(Srgb::new(1, 1, 1));
    ss.set_row_height(25);
    assert_eq!(ss.get_background_color(), Srgb::new(1, 1, 1));
    assert_eq!(ss.get_row_height(), 25);
}

#[test]
fn indicator_widget_colours_and_view() {
    let mut w = IndInner::new("IndSMA", "SMA", 0, 0, 200, 90);
    assert_eq!(w.get_background_color(), Srgb::new(255, 255, 255));
    assert_eq!(w.get_grid_color(), Srgb::new(225, 225, 225));
    // IndSMA is a Muted-candle widget.
    assert_eq!(w.get_candle_up_color(), Srgb::new(150, 190, 150));
    assert_eq!(w.get_candle_down_color(), Srgb::new(210, 130, 130));
    assert!(w.get_candle_wicks());
    assert_eq!(w.get_line_index(), None);
    // Line colour: SMA def colour, overridable.
    let def_color = w.get_line_color().unwrap();
    w.set_line_color(3);
    assert_eq!(w.get_line_color(), Some(3));
    w.set_line_color(def_color);
    assert_eq!(w.get_line_color(), Some(def_color));
    // Params: SMA(20) default period 20.
    assert_eq!(w.get_param(0), Some(20.0));
    w.set_param(0, 50.0);
    assert_eq!(w.get_param(0), Some(50.0));
    assert_eq!(w.get_param(99), None);
    // View accessors.
    w.set_y_range(0.0, 10.0);
    assert!(!w.view.auto_y);
    w.set_auto_y(true);
    assert!(w.view.auto_y);
    assert_eq!(w.view_first(), 0.0);
    w.reset_view();
    // Setter changes rendering: red candles.
    let draw_inner = |w: &IndInner| {
        let (mut target, mut styles) = (Canvas::new(400, 300), StyleManager::new());
        w.draw(&mut target, &mut styles);
        hash_canvas(&target)
    };
    let h0 = draw_inner(&w);
    let mut w2 = IndInner::new("IndSMA", "SMA", 0, 0, 200, 90);
    w2.set_candle_up_color(Srgb::new(255, 0, 0));
    w2.set_candle_down_color(Srgb::new(255, 0, 0));
    assert_ne!(draw_inner(&w2), h0);
}

#[test]
fn range_degenerate_min_max_does_not_panic() {
    // Phase 3 regression: the Inspector lets the user cross minimum/maximum
    // (e.g. minimum 80 with maximum 0); f64::clamp panics when min > max,
    // which aborted the designer from inside a GTK callback. A degenerate
    // range pins the value to min and reports fraction 0.0 (C++ behaviour).
    let mut r = RangeWidget::new("GtkProgressBar", "ProgressBar", 0, 0, 200, 30);
    r.set_min(80.0);
    r.set_max(0.0);
    assert_eq!(r.get_position(), 80.0);
    assert_eq!(r.get_fraction(), 0.0);
    r.set_position(45.0);
    assert_eq!(r.get_position(), 80.0);
    r.set_fraction(0.5);
    assert_eq!(r.get_position(), 80.0);
    // Trait set_range with crossed bounds must not panic either.
    r.set_range(80.0, 0.0);
    assert_eq!(r.get_position(), 80.0);
    assert_eq!(r.get_fraction(), 0.0);
    // Un-crossing the bounds restores normal clamping.
    r.set_min(0.0);
    r.set_max(100.0);
    r.set_position(60.0);
    assert_eq!(r.get_position(), 60.0);
    assert_eq!(r.get_fraction(), 0.6);
}
