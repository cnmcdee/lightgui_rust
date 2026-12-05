//! xframe-widgets tests: state machine, the 562-widget factory,
//! ICO decoding, XGraph view math, XSpreadsheet formulas, and the
//! indicator widget passthrough. Draw tests render into an
//! `xframe_core::Canvas` (headless framebuffer).

use xframe_core::{Canvas, StyleManager};
use xframe_widgets::indicators::{demo_bars, IndicatorWidget as IndInner};
use xframe_widgets::state::button;
use xframe_widgets::{
    count_by_archetype, create, find, names, Archetype, Key, Widget, XGraph, XSpreadsheet,
};
use xframe_widgets::{by_family, by_section, REGISTRY};

fn canvas(w: i32, h: i32) -> (Canvas, StyleManager) {
    (Canvas::new(w, h), StyleManager::new())
}

// ---------------------------------------------------------------- state machine

#[test]
fn button_press_release_click() {
    let mut w = create("GtkButton").unwrap();
    assert_eq!(w.name(), "GtkButton");
    assert_eq!(w.archetype(), Archetype::Button);
    assert_eq!(w.click_count(), 0);
    // Press inside: pressed + focused.
    assert!(w.on_button_press(10, 10, button::LEFT));
    assert!(w.pressed());
    assert!(w.focused());
    // Release inside: click fires.
    assert!(w.on_button_release(10, 10, button::LEFT));
    assert_eq!(w.click_count(), 1);
    assert!(!w.pressed());
    // Press then release outside: no click.
    assert!(w.on_button_press(10, 10, button::LEFT));
    assert!(!w.on_button_release(500, 500, button::LEFT));
    assert_eq!(w.click_count(), 1);
}

#[test]
fn button_disabled_never_clicks() {
    let mut w = create("GtkButton").unwrap();
    w.set_enabled(false);
    assert!(!w.on_button_press(10, 10, button::LEFT));
    assert!(!w.on_button_release(10, 10, button::LEFT));
    assert_eq!(w.click_count(), 0);
    // Key activation needs focus + enabled.
    assert!(!w.on_key(Key::Return, None));
}

#[test]
fn button_key_activates_when_focused() {
    let mut w = create("GtkButton").unwrap();
    assert!(w.on_button_press(10, 10, button::LEFT));
    assert!(w.on_button_release(10, 10, button::LEFT));
    assert_eq!(w.click_count(), 1);
    assert!(w.on_key(Key::Return, None));
    assert_eq!(w.click_count(), 2);
    assert!(w.on_key(Key::Char(' '), Some(' ')));
    assert_eq!(w.click_count(), 3);
    // Other keys do nothing.
    assert!(!w.on_key(Key::Left, None));
    assert_eq!(w.click_count(), 3);
}

#[test]
fn toggle_flips_on_click() {
    let mut w = create("GtkCheckButton").unwrap();
    assert_eq!(w.archetype(), Archetype::Toggle);
    assert!(!w.checked());
    assert!(w.on_button_press(10, 10, button::LEFT));
    assert!(w.on_button_release(10, 10, button::LEFT));
    assert!(w.checked());
    assert_eq!(w.click_count(), 1);
    w.set_checked(false);
    assert!(!w.checked());
}

#[test]
fn entry_editing() {
    let mut w = create("GtkEntry").unwrap();
    assert_eq!(w.archetype(), Archetype::Entry);
    w.set_text("hello");
    assert!(w.on_button_press(10, 10, button::LEFT));
    assert!(w.focused());
    assert!(w.on_key(Key::End, None));
    assert!(w.on_key(Key::Char('!'), Some('!')));
    assert_eq!(w.text(), "hello!");
    assert!(w.on_key(Key::BackSpace, None));
    assert_eq!(w.text(), "hello");
    assert!(w.on_key(Key::Home, None));
    assert!(w.on_key(Key::Char('H'), Some('H')));
    assert_eq!(w.text(), "Hhello");
}

#[test]
fn range_drag_and_keys() {
    let mut w = create("GtkScale").unwrap();
    assert_eq!(w.archetype(), Archetype::Range);
    w.set_range(0.0, 100.0);
    w.set_value(50.0);
    assert_eq!(w.value(), 50.0);
    // Drag to the left edge -> min.
    assert!(w.on_button_press(5, 5, button::LEFT));
    assert!(w.on_motion(5, 5));
    assert!(w.on_button_release(5, 5, button::LEFT));
    assert!(w.value() < 10.0);
    // Arrow keys step by 1.
    w.set_value(50.0);
    assert!(w.on_key(Key::Right, None));
    assert_eq!(w.value(), 51.0);
    assert!(w.on_key(Key::Home, None));
    assert_eq!(w.value(), 0.0);
    assert!(w.on_key(Key::End, None));
    assert_eq!(w.value(), 100.0);
    // Clamping.
    w.set_value(1000.0);
    assert_eq!(w.value(), 100.0);
}

#[test]
fn list_select_and_keys() {
    let w = create("GtkListBox").unwrap();
    assert_eq!(w.archetype(), Archetype::ListSel);
    // Items are populated by the app; the factory starts empty.
    assert!(w.items().is_empty());
    assert_eq!(w.selected(), None);
}

// ---------------------------------------------------------------- factory / registry

#[test]
fn factory_creates_all_562() {
    assert_eq!(REGISTRY.len(), 562);
    assert_eq!(names().len(), 562);
    for e in REGISTRY {
        let w = create(e.name)
            .unwrap_or_else(|| panic!("factory failed for {}", e.name));
        assert_eq!(w.name(), e.name);
        assert_eq!(w.archetype(), e.archetype);
        assert_eq!(w.kind(), e.kind);
        assert_eq!(w.width(), e.default_w);
        assert_eq!(w.height(), e.default_h);
        assert!(w.visible());
        assert!(w.enabled());
    }
    assert!(create("NoSuchWidget").is_none());
    assert!(find("GtkButton").is_some());
    assert!(find("NoSuchWidget").is_none());
}

#[test]
fn archetype_counts() {
    assert_eq!(count_by_archetype(Archetype::Button), 21);
    assert_eq!(count_by_archetype(Archetype::Toggle), 18);
    assert_eq!(count_by_archetype(Archetype::Label), 7);
    assert_eq!(count_by_archetype(Archetype::Entry), 14);
    assert_eq!(count_by_archetype(Archetype::Range), 13);
    assert_eq!(count_by_archetype(Archetype::ListSel), 37);
    assert_eq!(count_by_archetype(Archetype::Container), 53);
    assert_eq!(count_by_archetype(Archetype::Chart), 36);
    assert_eq!(count_by_archetype(Archetype::Indicator), 250);
    assert_eq!(count_by_archetype(Archetype::Instrument), 49);
    assert_eq!(count_by_archetype(Archetype::Dialog), 25);
    assert_eq!(count_by_archetype(Archetype::Display), 22);
    assert_eq!(count_by_archetype(Archetype::Graph), 1);
    assert_eq!(count_by_archetype(Archetype::Spreadsheet), 1);
    assert_eq!(count_by_archetype(Archetype::Monitor), 15);
}

#[test]
fn family_and_section_counts() {
    assert_eq!(by_family("Gtk").len(), 102);
    assert_eq!(by_family("Ind").len(), 250);
    assert_eq!(by_family("Inst").len(), 66);
    assert_eq!(by_family("Stock").len(), 37);
    assert_eq!(by_family("T").len(), 90);
    assert_eq!(by_family("X").len(), 17);
    assert_eq!(by_section("Misc / X").len(), 19);
    assert_eq!(by_section("Stock Market").len(), 287);
    assert_eq!(by_section("Instrumentation").len(), 66);
}

#[test]
fn every_widget_draws_without_panicking() {
    let (mut target, mut styles) = canvas(400, 300);
    for e in REGISTRY {
        let w = create(e.name).unwrap();
        // Draw at the registry default size (may exceed the canvas;
        // Canvas clips).
        w.draw(&mut target, &mut styles);
    }
}

/// Regression: `set_bounds` must move the widget to its rect.
/// Chart/Indicator widgets draw through an inner `XGraph` /
/// `IndicatorWidget` (with its own `state` + `PlotView`); those used
/// to keep their construction bounds (0, 0) after a move, so the
/// demo/layout showed them at the top-left corner instead of where
/// they were placed. Place every widget at (40, 40) — the demo
/// geometry — and check it paints inside its rect and nothing paints
/// in the (0, 0, 40, 40) corner it used to occupy. (Canvas starts
/// cleared to 0x202020, so "painted" is any other pixel.)
#[test]
fn set_bounds_moves_widgets_to_their_rect() {
    fn painted(target: &Canvas, x: i32, y: i32, w: i32, h: i32) -> usize {
        let mut n = 0;
        for yy in y..y + h {
            for xx in x..x + w {
                if target.get_pixel(xx, yy) != 0x202020 {
                    n += 1;
                }
            }
        }
        n
    }
    for e in REGISTRY {
        let mut w = create(e.name).unwrap();
        let (rw, rh) = (e.default_w.min(720), e.default_h.min(520));
        w.set_bounds(40, 40, rw, rh);
        let (mut target, mut styles) = canvas(800, 600);
        w.draw(&mut target, &mut styles);
        let inside = painted(&target, 40, 40, rw, rh);
        let at_origin = painted(&target, 0, 0, 40, 40);
        if e.name == "GtkInvisible" {
            assert_eq!(inside, 0, "GtkInvisible must draw nothing");
            assert_eq!(at_origin, 0, "GtkInvisible must draw nothing");
        } else {
            assert!(
                inside > 0,
                "{} paints nothing inside its rect after set_bounds",
                e.name
            );
            assert_eq!(
                at_origin, 0,
                "{} still paints at the origin after set_bounds",
                e.name
            );
        }
    }
}

// ---------------------------------------------------------------- icons

#[test]
fn all_562_icons_decode() {
    use xframe_widgets::icons::load_icon;
    let mut decoded = 0;
    let mut opaque_any = 0;
    for e in REGISTRY {
        let ico = load_icon(e.name)
            .unwrap_or_else(|| panic!("missing/undecodable icon for {}", e.name));
        assert_eq!(ico.width, 16);
        assert_eq!(ico.height, 16);
        assert_eq!(ico.rgba.len(), 16 * 16 * 4);
        decoded += 1;
        if ico.opaque_count() > 0 {
            opaque_any += 1;
        }
    }
    assert_eq!(decoded, 562);
    assert!(opaque_any > 500, "most icons should have opaque pixels");
}

#[test]
fn ico_decoder_rejects_garbage() {
    use xframe_widgets::icons::decode_ico;
    assert!(decode_ico(&[]).is_none());
    assert!(decode_ico(b"not an ico at all, just text........").is_none());
}

// ---------------------------------------------------------------- XGraph

#[test]
fn graph_view_math() {
    use xframe_widgets::graph::PlotView;
    assert_eq!(PlotView::fmt(12.0), "12");
    assert_eq!(PlotView::fmt(12.5), "12.5");
    assert_eq!(PlotView::fmt(12.25), "12.25");
    assert_eq!(PlotView::fmt(0.0), "0");
    assert!((PlotView::nice_step(100.0, 5) - 20.0).abs() < 1e-9);
    assert!((PlotView::nice_step(10.0, 5) - 2.0).abs() < 1e-9);
    assert!((PlotView::nice_step(7.0, 5) - 1.0).abs() < 1e-9);

    let mut g = XGraph::new("XGraph", 0, 0, 400, 300);
    g.add_line_series("s", xframe_core::Srgb::new(0, 0, 255), (0..100).map(|i| i as f64).collect());
    assert_eq!(g.item_count(), 100);
    assert_eq!(g.view_count(), 100.0);
    let (lo, hi) = g.y_range();
    assert!(lo < 0.0 && hi > 99.0); // 6% pad
    g.zoom_at(0.5, 0.5);
    assert!(g.view_count() < 100.0);
    assert!(g.view_count() >= 5.0); // at least 5 visible
    g.reset_view();
    assert_eq!(g.view_count(), 100.0);
    assert_eq!(g.view_first(), 0.0);
}

#[test]
fn graph_draws_and_pans() {
    let (mut target, mut styles) = canvas(400, 300);
    let mut g = XGraph::new("XGraph", 0, 0, 400, 300);
    g.add_line_series("s", xframe_core::Srgb::new(0, 0, 255), (0..100).map(|i| (i as f64).sin()).collect());
    g.draw(&mut target, &mut styles);
    assert!(target.count_pixels(0x0000ff) > 0 || target.count_pixels(0xffffff) > 0);
    // Zoom in first (a fully zoomed-out view has nothing to pan),
    // then drag pans the view.
    g.zoom_at(0.5, 0.5);
    assert!(g.view_count() < 100.0);
    assert!(g.on_button_press(200, 100, button::LEFT));
    assert!(g.on_motion(150, 100));
    assert!(g.on_button_release(150, 100, button::LEFT));
    assert!(g.view_first() > 0.0);
    // Wheel zooms.
    let before = g.view_count();
    assert!(g.on_button_press(200, 100, button::WHEEL_UP));
    assert!(g.view_count() < before);
    // Keys.
    assert!(g.on_key(Key::Home, None));
    assert_eq!(g.view_first(), 0.0);
}

// ---------------------------------------------------------------- XSpreadsheet

#[test]
fn spreadsheet_demo_data_and_formulas() {
    let ss = XSpreadsheet::new("XSpreadsheet", 0, 0, 800, 400);
    // Demo data: Widget 12 x 9.50 = 114.
    assert_eq!(ss.get_cell_text(0, 1), "Widget");
    assert_eq!(ss.get_cell_display(3, 1), "114");
    // Grand total = SUM(D2:D6) = 114+120+150+121.6+149.97.
    let total: f64 = ss.get_cell_display(3, 6).parse().unwrap();
    assert!((total - 655.57).abs() < 0.01, "grand total {total}");
    // Average line = AVG(D2:D6).
    let avg: f64 = ss.get_cell_display(3, 7).parse().unwrap();
    assert!((avg - 131.114).abs() < 0.01, "average {avg}");
    assert_eq!(XSpreadsheet::col_name(0), "A");
    assert_eq!(XSpreadsheet::col_name(25), "Z");
    assert_eq!(XSpreadsheet::col_name(26), "AA");
    assert_eq!(XSpreadsheet::format_number(12.0), "12");
    assert_eq!(XSpreadsheet::format_number(12.5), "12.5");
    assert_eq!(XSpreadsheet::format_number(1.0 / 3.0), "0.333333");
}

#[test]
fn spreadsheet_editing_and_refs() {
    let mut ss = XSpreadsheet::new("XSpreadsheet", 0, 0, 800, 400);
    ss.set_cell_text(0, 0, "=B1+C1");
    ss.set_cell_text(1, 0, "2");
    ss.set_cell_text(2, 0, "3");
    ss.recalculate();
    assert_eq!(ss.get_cell_display(0, 0), "5");
    // Out-of-range ref -> 0.
    ss.set_cell_text(0, 1, "=Z99+1");
    ss.recalculate();
    assert_eq!(ss.get_cell_display(0, 1), "1");
    // Cycle: A3 refers to A4 and A4 refers back to A3. The C++ (and
    // this port) evaluate a pure cycle to 0: the inner detection sets
    // the error flag, but the outer eval overwrites it with `!ok`.
    ss.set_cell_text(0, 2, "=A4");
    ss.set_cell_text(0, 3, "=A3");
    ss.recalculate();
    assert_eq!(ss.get_cell_display(0, 2), "0");
    assert_eq!(ss.get_cell_display(0, 3), "0");
    // Divide by zero -> #ERR, and a SUM over an errored cell -> #ERR.
    ss.set_cell_text(0, 4, "=1/0");
    ss.set_cell_text(0, 5, "=SUM(A5:A5)");
    ss.recalculate();
    assert_eq!(ss.get_cell_display(0, 4), "#ERR");
    assert_eq!(ss.get_cell_display(0, 5), "#ERR");
    // parse_ref.
    let mut p = 0;
    assert_eq!(XSpreadsheet::parse_ref("B12", &mut p), Some((1, 11)));
    assert_eq!(p, 3);
    // Copy as TSV.
    ss.set_active_cell(0, 0);
    let tsv = ss.copy_selection();
    assert!(tsv.contains("5"));
    // Sort by column 0 (text).
    ss.sort_by_column(0, true);
    assert_eq!(ss.get_cell_text(0, 0), "");
}

#[test]
fn spreadsheet_draws() {
    let (mut target, mut styles) = canvas(800, 400);
    let ss = XSpreadsheet::new("XSpreadsheet", 0, 0, 800, 400);
    ss.draw(&mut target, &mut styles);
    assert!(target.count_pixels(0xffffff) > 0);
}

// ---------------------------------------------------------------- indicators

#[test]
fn indicator_widget_has_def() {
    let w = IndInner::new("IndSMA", "SMA", 0, 0, 400, 300);
    assert!(w.indicator.is_some());
    let lines = w.indicator.as_ref().unwrap().compute(&w.bars);
    assert_eq!(lines.len(), 1);
    // SMA(20) warm-up: first 19 NaN, then finite. The IndSMA C++
    // main uses make_seeded_series(120, 42), so 120 bars here.
    assert_eq!(lines[0].len(), 120);
    assert!(lines[0][..19].iter().all(|v| v.is_nan()));
    assert!(lines[0][19..].iter().all(|v| v.is_finite()));
    assert_eq!(w.bars.len(), 120);
}

#[test]
fn indicator_widget_no_def() {
    // IndAutocorrelation has no fdi equivalent: bars + view only.
    let w = IndInner::new("IndAutocorrelation", "autocorrelation", 0, 0, 400, 300);
    assert!(w.indicator.is_none());
    assert_eq!(w.bars.len(), 250);
}

#[test]
fn indicator_line_index_from_registry() {
    // Donchian Channels splits into three widgets, one line each.
    for (name, line) in [
        ("IndDonchianUpper", Some(0usize)),
        ("IndDonchianMiddle", Some(1usize)),
        ("IndDonchianLower", Some(2usize)),
    ] {
        let e = find(name).unwrap();
        assert_eq!(e.line, line, "{name}");
        let w = create(name).unwrap();
        assert_eq!(w.archetype(), Archetype::Indicator);
    }
    // Most indicators show all lines.
    assert_eq!(find("IndSMA").unwrap().line, None);
    assert_eq!(find("IndRSI").unwrap().line, None);
}

#[test]
fn indicator_widget_draws_and_pans() {
    let (mut target, mut styles) = canvas(400, 300);
    let mut w = IndInner::new("IndBollingerBands", "Bollinger Bands", 0, 0, 400, 300);
    assert!(w.indicator.is_some());
    w.draw(&mut target, &mut styles);
    assert!(target.count_pixels(0xffffff) > 0);
    // Zoom in first (a fully zoomed-out view has nothing to pan).
    w.view.zoom_at(w.bars.len(), 0.5, 0.5);
    assert!(w.on_button_press(200, 100, button::LEFT));
    assert!(w.on_motion(150, 100));
    assert!(w.on_button_release(150, 100, button::LEFT));
    assert!(w.view.first > 0.0);
    assert!(w.on_key(Key::Home, None));
    assert_eq!(w.view.first, 0.0);
    // Demo series is deterministic.
    assert_eq!(demo_bars(250), demo_bars(250));
}

// ---------------------------------------------------------------- props / events

#[test]
fn props_and_events_spot_checks() {
    use xframe_widgets::events::{signals_for, EventKind};
    use xframe_widgets::props::{common_props, prop_for, props_for};
    assert_eq!(EventKind::ALL.len(), 10);
    assert!(EventKind::from_name("Draw").is_some());
    assert!(EventKind::from_name("Nope").is_none());
    assert!(!common_props().is_empty());
    assert!(prop_for("Button", "background").is_some()
        || common_props().iter().any(|p| p.name == "background"));
    assert!(!props_for("Button").is_empty());
    assert!(props_for("Canvas").is_empty());
    let sigs = signals_for("Button");
    assert!(sigs.iter().any(|s| s.signal == "clicked"));
    let ss = signals_for("Spreadsheet");
    assert!(ss.iter().any(|s| s.kind == EventKind::CellChanged));
}
