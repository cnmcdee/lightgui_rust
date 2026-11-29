//! Canvas: create the real GTK widget for a palette type, place it on
//! the `GtkFixed`, drag/select/delete, and apply properties live.
//!
//! Port of the matching part of `src/main.cpp` (lightgui eb0b5fc):
//! `create_inner`, `prop_target`, `create_item`, `add_widget`,
//! `add_widget_loaded`, `clear_canvas`, `load_into_canvas`,
//! `recompute_counters`, `move_item`, `resize_item`, `select_item`,
//! `delete_item`, `apply_prop`, `set_prop`, plus the StockChart CSV
//! preview (`parse_candles_csv`) and the design-time `draw` handlers
//! for StockChart / Shape / Plot.

use crate::inspector::refresh_props;
use crate::state::{App, DragState, Placed, Shared};
use gdk::EventMask;
use gtk::prelude::*;
use lightgui_core::model::{Project, TypeInfo, Widget as ModelWidget};
use lightgui_core::{common_props, find_prop, find_type, props_for};
use std::collections::BTreeMap;

// ------------------------------------------------------------ create_inner

/// Build the 5x4 design-time spreadsheet grid.
fn build_spreadsheet_grid(grid: &gtk::Grid, rows: i32, columns: i32) {
    for c in 0..columns {
        let h = gtk::Label::new(Some(&format!("{}", (b'A' + c as u8) as char)));
        grid.attach(&h, c + 1, 0, 1, 1);
    }
    for r in 0..rows {
        let h = gtk::Label::new(Some(&format!("{}", r + 1)));
        grid.attach(&h, 0, r + 1, 1, 1);
        for c in 0..columns {
            let e = gtk::Entry::new();
            e.set_width_chars(8);
            grid.attach(&e, c + 1, r + 1, 1, 1);
        }
    }
    grid.show_all();
}

fn scrolled(child: &gtk::Widget) -> gtk::ScrolledWindow {
    let sw = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
    sw.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
    sw.set_shadow_type(gtk::ShadowType::In);
    sw.add(child);
    sw
}

/// Create the real GTK widget for a palette type, in its design-time
/// dress. Mirrors C++ `create_inner()`. Returns `(inner, target)`.
fn create_inner(key: &str, name: &str) -> (gtk::Widget, gtk::Widget) {
    let inner: gtk::Widget = match key {
        "Button" => gtk::Button::with_label(name).upcast(),
        "Label" => gtk::Label::new(Some(name)).upcast(),
        "Entry" => {
            let e = gtk::Entry::new();
            e.set_placeholder_text(Some("Entry"));
            e.upcast()
        }
        "Checkbutton" => gtk::CheckButton::with_label(name).upcast(),
        "Radiobutton" => gtk::RadioButton::with_label(name).upcast(),
        "Frame" | "GroupBox" => gtk::Frame::new(Some(name)).upcast(),
        "Combobox" => {
            let c = gtk::ComboBoxText::new();
            for item in ["Item 1", "Item 2", "Item 3"] {
                c.append_text(item);
            }
            c.set_active(Some(0));
            c.upcast()
        }
        "Listbox" => {
            let lb = gtk::ListBox::new();
            for i in 1..=3 {
                lb.insert(&gtk::Label::new(Some(&format!("Item {i}"))), -1);
            }
            scrolled(&lb.upcast()).upcast()
        }
        "Menubutton" => {
            let b = gtk::MenuButton::new();
            b.set_label(name);
            b.upcast()
        }
        "Canvas" | "StockChart" | "Shape" | "Plot" => {
            let f = gtk::Frame::new(None);
            f.set_shadow_type(gtk::ShadowType::In);
            f.add(&gtk::DrawingArea::new());
            f.upcast()
        }
        "Scale" | "TrackBar" => {
            gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 1.0).upcast()
        }
        "Scrollbar" => gtk::Scrollbar::new(
            gtk::Orientation::Horizontal,
            Some(&gtk::Adjustment::new(0.0, 0.0, 100.0, 1.0, 10.0, 10.0)),
        )
        .upcast(),
        "Text" | "Memo" => {
            let tv = gtk::TextView::new();
            if let Some(buf) = tv.buffer() {
                buf.set_text(name);
            }
            scrolled(&tv.upcast()).upcast()
        }
        "Toplevel" => {
            let frame = gtk::Frame::new(None);
            frame.set_shadow_type(gtk::ShadowType::Out);
            let bx = gtk::Box::new(gtk::Orientation::Vertical, 0);
            bx.pack_start(&gtk::Label::new(Some(name)), false, false, 2);
            bx.pack_start(&gtk::Label::new(Some("(secondary window)")), true, true, 0);
            frame.add(&bx);
            frame.upcast()
        }
        "Spreadsheet" => {
            let grid = gtk::Grid::new();
            build_spreadsheet_grid(&grid, 5, 4);
            scrolled(&grid.upcast()).upcast()
        }
        "Panel" => gtk::Frame::new(None).upcast(),
        "Image" => {
            gtk::Image::from_icon_name(Some("image-missing"), gtk::IconSize::Dialog).upcast()
        }
        "Notebook" => {
            let nb = gtk::Notebook::new();
            nb.append_page(
                &gtk::Label::new(Some("Page 1")),
                Some(&gtk::Label::new(Some("Page 1"))),
            );
            nb.append_page(
                &gtk::Label::new(Some("Page 2")),
                Some(&gtk::Label::new(Some("Page 2"))),
            );
            nb.upcast()
        }
        "ScrollBox" => scrolled(&gtk::Label::new(Some("ScrollBox content")).upcast()).upcast(),
        "Splitter" => {
            let p = gtk::Paned::new(gtk::Orientation::Horizontal);
            p.pack1(&gtk::Label::new(Some("Pane 1")), true, false);
            p.pack2(&gtk::Label::new(Some("Pane 2")), true, false);
            p.upcast()
        }
        "StatusBar" => {
            let s = gtk::Statusbar::new();
            s.push(0, "Ready");
            s.upcast()
        }
        "ToolBar" => {
            let tb = gtk::Toolbar::new();
            for n in ["New", "Open", "Save"] {
                let ti = gtk::ToolButton::new(None::<&gtk::Widget>, Some(n));
                tb.insert(&ti, -1);
            }
            tb.upcast()
        }
        "MenuBar" => {
            let bar = gtk::MenuBar::new();
            for n in ["File", "Edit", "Help"] {
                bar.append(&gtk::MenuItem::with_label(n));
            }
            bar.upcast()
        }
        "SpinEdit" => gtk::SpinButton::with_range(0.0, 100.0, 1.0).upcast(),
        "ProgressBar" => gtk::ProgressBar::new().upcast(),
        "DateTimePicker" => {
            let bx = gtk::Box::new(gtk::Orientation::Vertical, 0);
            bx.pack_start(&gtk::Calendar::new(), true, true, 0);
            let e = gtk::Entry::new();
            e.set_placeholder_text(Some("YYYY-MM-DD"));
            bx.pack_start(&e, false, false, 0);
            bx.upcast()
        }
        "ColorBox" => gtk::ColorButton::with_rgba(&gdk::RGBA::new(0.21, 0.51, 0.89, 1.0)).upcast(),
        "ListView" | "TreeView" | "StringGrid" => scrolled(&gtk::TreeView::new().upcast()).upcast(),
        _ => gtk::Label::new(Some(name)).upcast(),
    };
    let target = prop_target(key, &inner);
    (inner, target)
}

/// The widget that receives properties: unwrap scrolled wrappers.
/// Mirrors C++ `prop_target()`.
fn prop_target(type_key: &str, inner: &gtk::Widget) -> gtk::Widget {
    match type_key {
        "Listbox" | "Text" | "Memo" | "ListView" | "TreeView" | "StringGrid" => {
            if let Ok(sw) = inner.clone().downcast::<gtk::ScrolledWindow>() {
                if let Some(child) = sw.child() {
                    if let Ok(vp) = child.clone().downcast::<gtk::Viewport>() {
                        if let Some(gc) = vp.child() {
                            return gc;
                        }
                    }
                    return child;
                }
            }
            inner.clone()
        }
        "Canvas" | "StockChart" | "Shape" | "Plot" => {
            if let Ok(f) = inner.clone().downcast::<gtk::Frame>() {
                if let Some(c) = f.child() {
                    return c;
                }
            }
            inner.clone()
        }
        "DateTimePicker" => {
            if let Ok(b) = inner.clone().downcast::<gtk::Box>() {
                if let Some(first) = b.children().into_iter().next() {
                    return first;
                }
            }
            inner.clone()
        }
        _ => inner.clone(),
    }
}

// ------------------------------------------------------------ CSV preview

/// Parse a Massive-format aggregates CSV (columns matched by header
/// name). Mirrors C++ `parse_candles_csv()`; returns (open, high, low,
/// close) bars.
pub fn parse_candles_csv(path: &str) -> Vec<[f64; 4]> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(_) => return Vec::new(),
    };
    let mut lines = text.lines();
    let Some(header) = lines.next() else {
        return Vec::new();
    };
    let cols: Vec<&str> = header.split(',').map(|c| c.trim()).collect();
    let idx = |name: &str| cols.iter().position(|c| *c == name);
    let (Some(io), Some(ih), Some(il), Some(ic)) =
        (idx("open"), idx("high"), idx("low"), idx("close"))
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        let f: Vec<&str> = line.split(',').map(|c| c.trim()).collect();
        let need = *[io, ih, il, ic].iter().max().unwrap();
        if f.len() <= need {
            continue;
        }
        let parse = |i: usize| f[i].parse::<f64>().unwrap_or(0.0);
        let (o, h, l, c) = (parse(io), parse(ih), parse(il), parse(ic));
        if h == 0.0 && l == 0.0 && c == 0.0 {
            continue;
        }
        out.push([o, h, l, c]);
    }
    out
}

/// Deterministic fake candles until a data file loads (seeded walk
/// from 100.0, mirroring the C++ `fake_candles()` preview).
fn fake_candles() -> Vec<[f64; 4]> {
    let mut state: u64 = 42;
    let mut price = 100.0f64;
    let mut out = Vec::new();
    for _ in 0..30 {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        let r = ((state >> 33) as f64) / (1u64 << 31) as f64 - 0.5;
        let o = price;
        price = (price + r * 4.0).max(1.0);
        let c = price;
        out.push([o, o.max(c) + 0.8, o.min(c) - 0.8, c]);
    }
    out
}

// ------------------------------------------------------------ draw handlers

fn on_chart_draw(
    app: &Shared,
    id: u64,
    area: &gtk::DrawingArea,
    cr: &cairo::Context,
) -> glib::Propagation {
    let candles = {
        let a = app.borrow();
        a.find_index(id)
            .map(|i| a.items[i].candles.clone())
            .unwrap_or_default()
    };
    let (w, h) = (
        area.allocated_width() as f64,
        area.allocated_height() as f64,
    );
    cr.set_source_rgb(1.0, 1.0, 1.0);
    cr.paint().ok();
    if candles.is_empty() {
        return glib::Propagation::Proceed;
    }
    let mut lo = f64::MAX;
    let mut hi = f64::MIN;
    for c in &candles {
        lo = lo.min(c[2]);
        hi = hi.max(c[1]);
    }
    if hi <= lo {
        hi = lo + 1.0;
    }
    let bw = w / candles.len() as f64;
    for (i, c) in candles.iter().enumerate() {
        let x = i as f64 * bw + bw * 0.2;
        let y = |v: f64| 4.0 + (hi - v) / (hi - lo) * (h - 8.0);
        let up = c[3] >= c[0];
        if up {
            cr.set_source_rgb(0.16, 0.65, 0.27);
        } else {
            cr.set_source_rgb(0.85, 0.2, 0.2);
        }
        cr.set_line_width(1.0);
        cr.move_to(x + bw * 0.3, y(c[1]));
        cr.line_to(x + bw * 0.3, y(c[2]));
        cr.stroke().ok();
        cr.rectangle(
            x,
            y(c[0].max(c[3])),
            bw * 0.6,
            (y(c[0].min(c[3])) - y(c[0].max(c[3]))).abs().max(1.0),
        );
        cr.fill().ok();
    }
    glib::Propagation::Proceed
}

fn on_shape_draw(
    app: &Shared,
    id: u64,
    area: &gtk::DrawingArea,
    cr: &cairo::Context,
) -> glib::Propagation {
    let shape = {
        let a = app.borrow();
        a.find_index(id)
            .and_then(|i| a.items[i].model.props.get("shape").cloned())
            .unwrap_or_else(|| "0".to_string())
    };
    let (w, h) = (
        area.allocated_width() as f64,
        area.allocated_height() as f64,
    );
    cr.set_source_rgb(1.0, 1.0, 1.0);
    cr.paint().ok();
    cr.set_source_rgb(0.21, 0.51, 0.89);
    cr.set_line_width(2.0);
    match shape.as_str() {
        "1" => {
            cr.save().ok();
            cr.translate(w / 2.0, h / 2.0);
            cr.scale(w / 2.0 - 4.0, h / 2.0 - 4.0);
            cr.arc(0.0, 0.0, 1.0, 0.0, 2.0 * std::f64::consts::PI);
            cr.restore().ok();
            cr.stroke().ok();
        }
        "2" => {
            cr.move_to(4.0, h - 4.0);
            cr.line_to(w - 4.0, 4.0);
            cr.stroke().ok();
        }
        "3" => {
            cr.move_to(w / 2.0, 4.0);
            cr.line_to(w - 4.0, h - 4.0);
            cr.line_to(4.0, h - 4.0);
            cr.close_path();
            cr.stroke().ok();
        }
        _ => {
            cr.rectangle(4.0, 4.0, w - 8.0, h - 8.0);
            cr.stroke().ok();
        }
    }
    glib::Propagation::Proceed
}

fn on_plot_draw(
    _app: &Shared,
    _id: u64,
    area: &gtk::DrawingArea,
    cr: &cairo::Context,
) -> glib::Propagation {
    let (w, h) = (
        area.allocated_width() as f64,
        area.allocated_height() as f64,
    );
    cr.set_source_rgb(1.0, 1.0, 1.0);
    cr.paint().ok();
    cr.set_source_rgb(0.21, 0.51, 0.89);
    cr.set_line_width(1.5);
    for i in 0..=100 {
        let x = i as f64 / 100.0 * w;
        let y = h / 2.0 - (i as f64 / 100.0 * 4.0 * std::f64::consts::PI).sin() * (h / 3.0);
        if i == 0 {
            cr.move_to(x, y);
        } else {
            cr.line_to(x, y);
        }
    }
    cr.stroke().ok();
    glib::Propagation::Proceed
}

// ------------------------------------------------------------ item ops

/// Create + place one widget. Mirrors C++ `create_item()`. Returns the
/// new item id.
pub fn create_item(
    app: &Shared,
    t: &TypeInfo,
    name: String,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
) -> u64 {
    let (inner, target) = create_inner(t.key, &name);
    let css = gtk::CssProvider::new();
    inner
        .style_context()
        .add_provider(&css, gtk::STYLE_PROVIDER_PRIORITY_USER);
    let eventbox = gtk::EventBox::new();
    eventbox.set_above_child(true);
    eventbox.add_events(
        EventMask::BUTTON_PRESS_MASK
            | EventMask::BUTTON_RELEASE_MASK
            | EventMask::POINTER_MOTION_MASK,
    );
    eventbox.add(&inner);
    eventbox.set_size_request(w, h);

    let id = {
        let mut a = app.borrow_mut();
        let id = a.next_id;
        a.next_id += 1;
        id
    };

    // Drag / select: press records the drag origin, motion moves the
    // item on the Fixed, release ends the drag and refreshes the pane.
    {
        let app2 = app.clone();
        eventbox.connect_button_press_event(move |_, ev| {
            if ev.button() == 1 {
                let drag = {
                    let a = app2.borrow();
                    a.find_index(id).map(|i| DragState {
                        id,
                        start_x: ev.position().0,
                        start_y: ev.position().1,
                        orig_x: a.items[i].model.x,
                        orig_y: a.items[i].model.y,
                    })
                };
                if let Some(d) = drag {
                    app2.borrow_mut().drag = Some(d);
                }
                select_item(&app2, Some(id));
            }
            glib::Propagation::Proceed
        });
    }
    {
        let app2 = app.clone();
        eventbox.connect_motion_notify_event(move |_, ev| {
            let drag = {
                let a = app2.borrow();
                a.drag
                    .as_ref()
                    .filter(|d| d.id == id)
                    .map(|d| (d.start_x, d.start_y, d.orig_x, d.orig_y))
            };
            if let Some((sx, sy, ox, oy)) = drag {
                let (dx, dy) = (ev.position().0 - sx, ev.position().1 - sy);
                move_item(&app2, id, ox + dx as i32, oy + dy as i32);
            }
            glib::Propagation::Proceed
        });
    }
    {
        let app2 = app.clone();
        eventbox.connect_button_release_event(move |_, _| {
            let was_drag = {
                let mut a = app2.borrow_mut();
                let was = a.drag.as_ref().map(|d| d.id == id).unwrap_or(false);
                if was {
                    a.drag = None;
                }
                was
            };
            if was_drag {
                refresh_props(&app2);
            }
            glib::Propagation::Proceed
        });
    }

    let candles = if t.key == "StockChart" {
        fake_candles()
    } else {
        Vec::new()
    };
    if t.key == "StockChart" {
        if let Ok(area) = target.clone().downcast::<gtk::DrawingArea>() {
            let app2 = app.clone();
            area.connect_draw(move |a, cr| on_chart_draw(&app2, id, a, cr));
        }
    }
    if t.key == "Shape" {
        if let Ok(area) = target.clone().downcast::<gtk::DrawingArea>() {
            let app2 = app.clone();
            area.connect_draw(move |a, cr| on_shape_draw(&app2, id, a, cr));
        }
    }
    if t.key == "Plot" {
        if let Ok(area) = target.clone().downcast::<gtk::DrawingArea>() {
            let app2 = app.clone();
            area.connect_draw(move |a, cr| on_plot_draw(&app2, id, a, cr));
        }
    }

    {
        let mut a = app.borrow_mut();
        a.canvas.put(&eventbox, x, y);
        eventbox.show_all();
        a.items.push(Placed {
            id,
            model: ModelWidget {
                name,
                widget_type: t.key.to_string(),
                x,
                y,
                width: w,
                height: h,
                props: BTreeMap::new(),
                signals: Vec::new(),
            },
            eventbox,
            inner,
            target,
            css,
            candles,
        });
    }
    id
}

/// Add a widget of the given palette type to the canvas. Mirrors C++
/// `add_widget()`: cascade offset, name, seeded property defaults,
/// select + status.
pub fn add_widget(app: &Shared, type_key: &str) -> Option<u64> {
    let t = find_type(type_key)?;
    if !t.phase1 {
        let msg = format!("{type_key} arrives in Phase 5 — not placed");
        app.borrow().status(&msg);
        return None;
    }
    let (name, off) = {
        let mut a = app.borrow_mut();
        let off = 20 + (a.cascade % 8) * 24;
        a.cascade += 1;
        (a.next_name(type_key), off)
    };
    let id = create_item(app, t, name.clone(), off, off, t.def_width, t.def_height);
    // Seed the model's property defaults (the label-ish types were
    // created showing their name, which is their label default).
    let defs: Vec<lightgui_core::props::PropDef> = props_for(type_key)
        .iter()
        .copied()
        .chain(common_props().iter().copied())
        .collect();
    for def in defs {
        if def.name == "label" {
            {
                let mut a = app.borrow_mut();
                if let Some(i) = a.find_index(id) {
                    a.items[i]
                        .model
                        .props
                        .insert("label".to_string(), name.clone());
                }
            }
            apply_prop(app, id, "label", &name);
        } else if !def.def.is_empty() {
            let value = def.def.to_string();
            {
                let mut a = app.borrow_mut();
                if let Some(i) = a.find_index(id) {
                    a.items[i]
                        .model
                        .props
                        .insert(def.name.to_string(), value.clone());
                }
            }
            apply_prop(app, id, def.name, &value);
        }
    }
    select_item(app, Some(id));
    let n = app.borrow().items.len();
    app.borrow()
        .status(&format!("{name} placed — {n} widget(s) on canvas"));
    Some(id)
}

/// Recreate one widget from a loaded project: same name and geometry,
/// with every stored property re-validated through `set_prop` as it is
/// applied. Mirrors C++ `add_widget_loaded()`.
pub fn add_widget_loaded(app: &Shared, m: &ModelWidget) -> Option<u64> {
    let t = find_type(&m.widget_type)?;
    if !t.phase1 {
        return None;
    }
    let id = create_item(app, t, m.name.clone(), m.x, m.y, m.width, m.height);
    let props_copy = m.props.clone();
    {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i].model = m.clone();
            a.items[i].model.props.clear();
        }
    }
    if find_prop(&m.widget_type, "label").is_some() && !props_copy.contains_key("label") {
        let mut a = app.borrow_mut();
        if let Some(i) = a.find_index(id) {
            a.items[i]
                .model
                .props
                .insert("label".to_string(), m.name.clone());
        }
    }
    for (k, v) in &props_copy {
        if set_prop(app, id, k, v).is_err() {
            // Keep the stored value in the model even when it fails
            // validation, so a save round-trips the project unchanged.
            let mut a = app.borrow_mut();
            if let Some(i) = a.find_index(id) {
                a.items[i].model.props.insert(k.clone(), v.clone());
            }
        }
    }
    Some(id)
}

/// Remove every widget from the canvas. Mirrors C++ `clear_canvas()`.
pub fn clear_canvas(app: &Shared) {
    let boxes: Vec<gtk::EventBox> = {
        let mut a = app.borrow_mut();
        let boxes: Vec<gtk::EventBox> = a.items.iter().map(|it| it.eventbox.clone()).collect();
        let canvas = a.canvas.clone();
        for eb in &boxes {
            canvas.remove(eb);
        }
        a.items.clear();
        a.counters.clear();
        a.cascade = 0;
        a.selected = None;
        a.drag = None;
        boxes
    };
    drop(boxes);
    refresh_props(app);
}

/// After a load, name counters must continue past the loaded names so
/// new widgets don't collide. Mirrors C++ `recompute_counters()`.
pub fn recompute_counters(app: &Shared) {
    let pairs: Vec<(String, i32)> = {
        let a = app.borrow();
        a.items
            .iter()
            .filter_map(|it| {
                let n = &it.model.name;
                let us = n.rfind('_')?;
                let num = &n[us + 1..];
                if num.is_empty() || !num.bytes().all(|c| c.is_ascii_digit()) {
                    return None;
                }
                Some((n[..us].to_string(), num.parse().unwrap_or(0)))
            })
            .collect()
    };
    let mut a = app.borrow_mut();
    a.counters.clear();
    for (ty, v) in pairs {
        let e = a.counters.entry(ty).or_insert(0);
        if v > *e {
            *e = v;
        }
    }
}

/// Replace the whole canvas + window state with a loaded project.
/// Mirrors C++ `load_into_canvas()`.
pub fn load_into_canvas(app: &Shared, p: &Project) {
    clear_canvas(app);
    {
        let mut a = app.borrow_mut();
        a.project.title = p.title.clone();
        a.project.class_name = p.class_name.clone();
        a.project.background = p.background.clone();
        a.project.menubar = p.menubar.clone();
        a.project.win_width = p.win_width;
        a.project.win_height = p.win_height;
        a.canvas.set_size_request(p.win_width, p.win_height);
    }
    let mut skipped = 0;
    for w in &p.widgets {
        if add_widget_loaded(app, w).is_none() {
            skipped += 1;
        }
    }
    recompute_counters(app);
    select_item(app, None);
    let n = app.borrow().items.len();
    app.borrow().status(&format!(
        "Loaded {n} widget(s){}",
        if skipped > 0 {
            format!(" — {skipped} skipped")
        } else {
            String::new()
        }
    ));
}

pub fn move_item(app: &Shared, id: u64, x: i32, y: i32) {
    let eb = {
        let mut a = app.borrow_mut();
        let Some(i) = a.find_index(id) else { return };
        a.items[i].model.x = x;
        a.items[i].model.y = y;
        a.items[i].eventbox.clone()
    };
    app.borrow().canvas.move_(&eb, x, y);
}

pub fn resize_item(app: &Shared, id: u64, w: i32, h: i32) {
    let eb = {
        let mut a = app.borrow_mut();
        let Some(i) = a.find_index(id) else { return };
        a.items[i].model.width = w;
        a.items[i].model.height = h;
        a.items[i].eventbox.clone()
    };
    eb.set_size_request(w, h);
}

/// Select an item (or nothing): outline class + inspector refresh.
/// Mirrors C++ `select_item()`.
pub fn select_item(app: &Shared, sel: Option<u64>) {
    {
        let mut a = app.borrow_mut();
        a.selected = sel;
        for it in &a.items {
            let ctx = it.eventbox.style_context();
            if Some(it.id) == sel {
                ctx.add_class("sel");
            } else {
                ctx.remove_class("sel");
            }
        }
    }
    refresh_props(app);
}

pub fn delete_item(app: &Shared, id: u64) {
    let eb = {
        let mut a = app.borrow_mut();
        let Some(i) = a.find_index(id) else { return };
        let eb = a.items[i].eventbox.clone();
        let name = a.items[i].model.name.clone();
        a.items.remove(i);
        if a.selected == Some(id) {
            a.selected = None;
        }
        a.canvas.remove(&eb);
        app_status_name(&a, &name);
        eb
    };
    drop(eb);
    refresh_props(app);
}

fn app_status_name(a: &App, name: &str) {
    a.status(&format!("Deleted {name}"));
}

// ------------------------------------------------------------ properties

/// Rebuild the per-widget CSS from its background/foreground props.
/// Mirrors C++ `refresh_item_css()`.
fn refresh_item_css(app: &Shared, id: u64) {
    let (css, bg, fg, bw, bc, br) = {
        let a = app.borrow();
        let Some(i) = a.find_index(id) else { return };
        let get = |name: &str| {
            a.items[i]
                .model
                .props
                .get(name)
                .cloned()
                .unwrap_or_default()
        };
        (
            a.items[i].css.clone(),
            get("background"),
            get("foreground"),
            get("border-width"),
            get("border-color"),
            get("border-radius"),
        )
    };
    let mut text = String::new();
    if !bg.is_empty() {
        text.push_str(&format!("* {{ background-color: {bg}; }}"));
    }
    if !fg.is_empty() {
        text.push_str(&format!("* {{ color: {fg}; }}"));
    }
    let bwidth: i32 = bw.parse().unwrap_or(0);
    let bradius: i32 = br.parse().unwrap_or(0);
    if bwidth > 0 && !bc.is_empty() {
        text.push_str(&format!("* {{ border: {bwidth}px solid {bc}; }}"));
    }
    if bradius > 0 {
        text.push_str(&format!("* {{ border-radius: {bradius}px; }}"));
    }
    let _ = css.load_from_data(text.as_bytes());
}


/// Rebuild a ComboBoxText's items from its "items" prop (pipe-separated)
/// and restore the "active" index. Mirrors C++ `rebuild_combobox()`.
fn rebuild_combobox(app: &Shared, id: u64) {
    let (target, items, active) = {
        let a = app.borrow();
        let Some(i) = a.find_index(id) else { return };
        (
            a.items[i].target.clone(),
            a.items[i]
                .model
                .props
                .get("items")
                .cloned()
                .unwrap_or_else(|| "Item 1|Item 2|Item 3".to_string()),
            a.items[i]
                .model
                .props
                .get("active")
                .and_then(|v| v.parse::<i32>().ok())
                .unwrap_or(0),
        )
    };
    if let Ok(c) = target.downcast::<gtk::ComboBoxText>() {
        c.remove_all();
        let mut n = 0i32;
        for item in items.split('|') {
            let item = item.trim();
            if !item.is_empty() {
                c.append_text(item);
                n += 1;
            }
        }
        let active = active.clamp(-1, n - 1);
        if active >= 0 {
            c.set_active(Some(active as u32));
        } else {
            c.set_active(None);
        }
    }
}

/// Rebuild a ListBox's rows from its "items" prop (pipe-separated).
/// Mirrors C++ `rebuild_listbox()`.
fn rebuild_listbox(app: &Shared, id: u64) {
    let (target, items) = {
        let a = app.borrow();
        let Some(i) = a.find_index(id) else { return };
        (
            a.items[i].target.clone(),
            a.items[i]
                .model
                .props
                .get("items")
                .cloned()
                .unwrap_or_else(|| "Item 1|Item 2|Item 3".to_string()),
        )
    };
    if let Ok(lb) = target.downcast::<gtk::ListBox>() {
        for child in lb.children() {
            lb.remove(&child);
        }
        for item in items.split('|') {
            let item = item.trim();
            if !item.is_empty() {
                lb.insert(&gtk::Label::new(Some(item)), -1);
            }
        }
        lb.show_all();
    }
}

/// Reconfigure a Scrollbar's adjustment from its props. Mirrors C++
/// `rebuild_scrollbar()`.
fn rebuild_scrollbar(app: &Shared, id: u64) {
    let (target, vals) = {
        let a = app.borrow();
        let Some(i) = a.find_index(id) else { return };
        let get = |name: &str, dflt: f64| {
            a.items[i]
                .model
                .props
                .get(name)
                .and_then(|v| v.parse::<f64>().ok())
                .unwrap_or(dflt)
        };
        (
            a.items[i].target.clone(),
            (
                get("value", 0.0),
                get("lower", 0.0),
                get("upper", 100.0),
                get("step-increment", 1.0),
                get("page-increment", 10.0),
                get("page-size", 10.0),
            ),
        )
    };
    if let Ok(r) = target.downcast::<gtk::Range>() {
        let adj = r.adjustment();
        let (value, lower, upper, step, page, psize) = vals;
        adj.configure(value, lower, upper, step, page, psize);
    }
}

/// Apply one validated property value to the live widget. Mirrors C++
/// `apply_prop()`. Properties with no live effect (layout-only, or
/// consumed by the generator) stay model-only — the generator still
/// emits them.
pub fn apply_prop(app: &Shared, id: u64, name: &str, value: &str) {
    if name == "background"
        || name == "foreground"
        || name == "border-width"
        || name == "border-color"
        || name == "border-radius"
    {
        refresh_item_css(app, id);
        return;
    }
    let (wtype, mname, inner, target, eventbox) = {
        let a = app.borrow();
        let Some(i) = a.find_index(id) else { return };
        (
            a.items[i].model.widget_type.clone(),
            a.items[i].model.name.clone(),
            a.items[i].inner.clone(),
            a.items[i].target.clone(),
            a.items[i].eventbox.clone(),
        )
    };
    // GtkRange has no "value" GObject property in GTK 3 — the value
    // lives in its adjustment.
    if name == "value" {
        if let Ok(r) = target.clone().downcast::<gtk::Range>() {
            r.set_value(value.parse::<f64>().unwrap_or(0.0));
            return;
        }
        if let Ok(pb) = target.clone().downcast::<gtk::ProgressBar>() {
            pb.set_fraction(value.parse::<f64>().unwrap_or(0.0).clamp(0.0, 1.0));
            return;
        }
    }
    // ComboBox / Listbox items and the Scrollbar adjustment rebuild
    // the live widget from the props (same as ToolBar/MenuBar/TreeView).
    if wtype == "Combobox" && (name == "items" || name == "active") {
        rebuild_combobox(app, id);
        return;
    }
    if wtype == "Listbox" && name == "items" {
        rebuild_listbox(app, id);
        return;
    }
    if wtype == "Scrollbar"
        && (name == "lower"
            || name == "upper"
            || name == "step-increment"
            || name == "page-increment"
            || name == "page-size")
    {
        rebuild_scrollbar(app, id);
        return;
    }
    // Toplevel is a window, not a child widget: its title goes to the
    // design-time header label.
    if wtype == "Toplevel" && name == "title" {
        if let Ok(frame) = inner.clone().downcast::<gtk::Frame>() {
            if let Some(bx) = frame.child().and_then(|w| w.downcast::<gtk::Box>().ok()) {
                if let Some(first) = bx.children().into_iter().next() {
                    if let Ok(l) = first.downcast::<gtk::Label>() {
                        l.set_text(if value.is_empty() { &mname } else { value });
                    }
                }
            }
        }
        return;
    }
    // StockChart: a data-file (re)loads the candles; everything redraws.
    if wtype == "StockChart" && name == "data-file" && !value.is_empty() {
        let candles = parse_candles_csv(value);
        if !candles.is_empty() {
            let mut a = app.borrow_mut();
            if let Some(i) = a.find_index(id) {
                a.items[i].candles = candles;
            }
        }
        target.queue_draw();
        return;
    }
    if name == "label" {
        if let Ok(b) = target.clone().downcast::<gtk::Button>() {
            b.set_label(value);
            return;
        }
        if let Ok(l) = target.clone().downcast::<gtk::Label>() {
            l.set_text(value);
            return;
        }
        if let Ok(f) = target.clone().downcast::<gtk::Frame>() {
            f.set_label(Some(value));
            return;
        }
    }
    if name == "text" {
        if let Ok(e) = target.clone().downcast::<gtk::Entry>() {
            e.set_text(value);
            return;
        }
        if let Ok(tv) = target.clone().downcast::<gtk::TextView>() {
            if let Some(buf) = tv.buffer() {
                // Text/Memo: empty text falls back to the widget name.
                let text = if value.is_empty() && (wtype == "Text" || wtype == "Memo") {
                    mname.as_str()
                } else {
                    value
                };
                buf.set_text(text);
            }
            return;
        }
        if let Ok(l) = target.clone().downcast::<gtk::Label>() {
            l.set_text(value);
            return;
        }
        if let Ok(b) = target.clone().downcast::<gtk::Button>() {
            b.set_label(value);
            return;
        }
    }
    if name == "sensitive" {
        eventbox.set_sensitive(value == "true");
        return;
    }
    if name == "visible" {
        eventbox.set_visible(value != "false");
        return;
    }
    if name == "tooltip" {
        eventbox.set_tooltip_text(Some(value));
        return;
    }
    // Spreadsheet rows/columns, Shape/Plot draw params and the rest are
    // model-only at design time; the generator emits them.
    if wtype == "Shape" || wtype == "Plot" {
        target.queue_draw();
    }
}

/// Validate + store + apply one property. Mirrors C++ `set_prop()`.
pub fn set_prop(app: &Shared, id: u64, name: &str, value: &str) -> Result<(), String> {
    let wtype = {
        let a = app.borrow();
        let Some(i) = a.find_index(id) else {
            return Err("no such widget".to_string());
        };
        a.items[i].model.widget_type.clone()
    };
    let def = find_prop(&wtype, name)
        .or_else(|| common_props().iter().find(|d| d.name == name))
        .copied()
        .ok_or_else(|| format!("unknown property {name} for {wtype}"))?;
    let canon = lightgui_core::canonicalize(&def, value)
        .ok_or_else(|| format!("invalid value {value:?} for property {name}"))?;
    {
        let mut a = app.borrow_mut();
        let Some(i) = a.find_index(id) else {
            return Err("no such widget".to_string());
        };
        a.items[i]
            .model
            .props
            .insert(name.to_string(), canon.clone());
    }
    apply_prop(app, id, name, &canon);
    Ok(())
}
