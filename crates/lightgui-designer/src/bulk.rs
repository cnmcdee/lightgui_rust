//! Bulk parameter operations + colour palette, packed into the Object
//! Inspector's box below the property grid.
//!
//! Port of `build_bulk_ui()`, `build_colour_ui()`, `bulk_set()`,
//! `bulk_clear()`, `clear_prop()`, `bulk_match()`, `apply_colour()`
//! and `set_project_background()` in `src/main.cpp` (lightgui
//! eb0b5fc). These sections are also why the C inspector measures
//! 340x700 at startup despite the `.ui` default of 300: the bulk
//! combo-with-entry and the colour grid widen the inspector's box
//! past the default.

use crate::canvas::{apply_prop, set_prop};
use crate::inspector::refresh_props;
use crate::state::Shared;
use gtk::prelude::*;
use lightgui_core::model::KTYPES;
use lightgui_core::{common_props, find_prop, props_for};
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BulkMode {
    All,
    Selected,
    Filtered,
}

fn bulk_match(app: &Shared, id: u64, mode: BulkMode, filter: &str) -> bool {
    match mode {
        BulkMode::All => true,
        BulkMode::Selected => app.borrow().selected == Some(id),
        BulkMode::Filtered => {
            let f = filter.to_lowercase();
            let a = app.borrow();
            let Some(i) = a.find_index(id) else {
                return false;
            };
            a.items[i].model.widget_type.to_lowercase().contains(&f)
                || a.items[i].model.name.to_lowercase().contains(&f)
        }
    }
}

/// Set one parameter on every matching widget that supports it.
/// Returns the number of widgets changed, or an error on the first
/// invalid value. Mirrors C++ `bulk_set()`.
pub fn bulk_set(
    app: &Shared,
    param: &str,
    value: &str,
    mode: BulkMode,
    filter: &str,
) -> Result<usize, String> {
    let ids: Vec<u64> = {
        let a = app.borrow();
        a.items
            .iter()
            .filter(|it| bulk_match(app, it.id, mode, filter))
            .map(|it| it.id)
            .collect()
    };
    let mut n = 0;
    for id in ids {
        let supports = {
            let a = app.borrow();
            a.find_index(id)
                .map(|i| find_prop(&a.items[i].model.widget_type, param).is_some())
                .unwrap_or(false)
        };
        if !supports {
            continue;
        }
        set_prop(app, id, param, value)?;
        n += 1;
    }
    Ok(n)
}

/// Remove a property: drop it from the model and restore the default
/// live. Mirrors C++ `clear_prop()`. Returns false when the widget
/// has no such property.
pub fn clear_prop(app: &Shared, id: u64, name: &str) -> bool {
    let (def, had) = {
        let mut a = app.borrow_mut();
        let Some(i) = a.find_index(id) else {
            return false;
        };
        let Some(def) = find_prop(&a.items[i].model.widget_type, name).copied() else {
            return false;
        };
        let had = a.items[i].model.props.remove(name).is_some();
        (def, had)
    };
    if !had {
        // C++ erases unconditionally and returns true when the def
        // exists; a missing entry still restores the default live.
        // Keep the simpler contract: only report a change when the
        // property was actually stored.
        return false;
    }
    if name == "background" || name == "foreground" {
        // refresh_item_css runs through apply_prop for bg/fg.
        apply_prop(app, id, name, "");
    } else if !def.def.is_empty() {
        apply_prop(app, id, name, def.def);
    } else if def.kind == lightgui_core::props::PropKind::Str {
        apply_prop(app, id, name, "");
    }
    true
}

/// Clear one parameter everywhere. Mirrors C++ `bulk_clear()`.
pub fn bulk_clear(app: &Shared, param: &str) -> usize {
    let ids: Vec<u64> = app.borrow().items.iter().map(|it| it.id).collect();
    ids.iter().filter(|id| clear_prop(app, **id, param)).count()
}

/// Set the window background colour: invalid non-empty values are
/// ignored, valid ones update the project and the canvas CSS.
/// Mirrors C++ `set_project_background()`.
pub fn set_project_background(app: &Shared, raw: &str) {
    if !raw.is_empty() && gdk::RGBA::parse(raw).is_err() {
        return;
    }
    let mut a = app.borrow_mut();
    a.project.background = raw.to_string();
    // Clearing the project background reveals the UI theme background
    // (mirrors C++ apply_canvas_background()).
    let bg = if raw.is_empty() {
        lightgui_support::theme::theme_current().background
    } else {
        raw.to_string()
    };
    let css = format!("* {{ background: {bg}; }}");
    let _ = a.canvas_css.load_from_data(css.as_bytes());
}

/// Apply a colour from the palette: to the selected widget, or to the
/// window background when nothing is selected (background only).
/// Mirrors C++ `apply_colour()`.
fn apply_colour(app: &Shared, hex: &str, which: &str) {
    let sel = app.borrow().selected;
    if let Some(id) = sel {
        match set_prop(app, id, which, hex) {
            Ok(()) => {
                let name = app
                    .borrow()
                    .find_index(id)
                    .map(|i| app.borrow().items[i].model.name.clone())
                    .unwrap_or_default();
                app.borrow()
                    .status(&format!("{which} of {name} set to {hex}"));
            }
            Err(e) => app.borrow().status(&format!("Colour: {e}")),
        }
    } else if which == "background" {
        set_project_background(app, hex);
        if app.borrow().project.background == hex {
            app.borrow()
                .status(&format!("Window background set to {hex}"));
        } else {
            app.borrow()
                .status(&format!("Colour: '{hex}' is not a colour"));
        }
    } else {
        app.borrow()
            .status("Select a widget first to set its foreground");
    }
}

fn bulk_param_text(combo: &gtk::ComboBoxText) -> String {
    combo
        .active_text()
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

/// Build the "Bulk parameter" section in the inspector box. Mirrors
/// C++ `build_bulk_ui()`.
pub fn build_bulk_ui(app: &Shared, props_box: &gtk::Box) {
    let sep = gtk::Separator::new(gtk::Orientation::Horizontal);
    props_box.pack_start(&sep, false, false, 6);
    let hdr = gtk::Label::new(Some("<b>Bulk parameter</b>"));
    hdr.set_use_markup(true);
    hdr.set_halign(gtk::Align::Start);
    props_box.pack_start(&hdr, false, false, 0);

    let param = gtk::ComboBoxText::with_entry();
    let mut names = BTreeSet::new();
    for t in KTYPES {
        for d in props_for(t.key) {
            names.insert(d.name);
        }
    }
    for d in common_props() {
        names.insert(d.name);
    }
    for n in names {
        param.append_text(n);
    }
    props_box.pack_start(&param, false, false, 0);

    let value = gtk::Entry::new();
    value.set_placeholder_text(Some("value"));
    props_box.pack_start(&value, false, false, 0);

    let filter = gtk::Entry::new();
    filter.set_placeholder_text(Some("filter: type or name contains…"));
    props_box.pack_start(&filter, false, false, 0);

    let grid = gtk::Grid::new();
    grid.set_row_spacing(4);
    grid.set_column_spacing(4);
    let modes = [
        ("Set all", BulkMode::All),
        ("Set selected", BulkMode::Selected),
        ("Set filtered", BulkMode::Filtered),
    ];
    for (i, (label, mode)) in modes.into_iter().enumerate() {
        let b = gtk::Button::with_label(label);
        let app2 = app.clone();
        let param2 = param.clone();
        let value2 = value.clone();
        let filter2 = filter.clone();
        b.connect_clicked(move |_| {
            let p = bulk_param_text(&param2);
            let v = value2.text().to_string();
            let f = filter2.text().to_string();
            if p.is_empty() {
                app2.borrow().status("Bulk: type a parameter name first");
                return;
            }
            if mode == BulkMode::Selected && app2.borrow().selected.is_none() {
                app2.borrow().status("Bulk: nothing selected");
                return;
            }
            match bulk_set(&app2, &p, &v, mode, &f) {
                Ok(n) => {
                    app2.borrow()
                        .status(&format!("Bulk: set {p} on {n} widget(s)"));
                    if app2.borrow().selected.is_some() {
                        refresh_props(&app2);
                    }
                }
                Err(e) => app2.borrow().status(&format!("Bulk not applied — {e}")),
            }
        });
        grid.attach(&b, (i % 2) as i32, (i / 2) as i32, 1, 1);
    }
    let clr = gtk::Button::with_label("Clear param");
    {
        let app2 = app.clone();
        let param2 = param.clone();
        clr.connect_clicked(move |_| {
            let p = bulk_param_text(&param2);
            if p.is_empty() {
                app2.borrow().status("Bulk: type a parameter name first");
                return;
            }
            let n = bulk_clear(&app2, &p);
            app2.borrow()
                .status(&format!("Bulk: cleared {p} on {n} widget(s)"));
            if app2.borrow().selected.is_some() {
                refresh_props(&app2);
            }
        });
    }
    grid.attach(&clr, 1, 1, 1, 1);
    props_box.pack_start(&grid, false, false, 0);
}

/// Build the "Colour palette" section in the inspector box. Mirrors
/// C++ `build_colour_ui()`.
pub fn build_colour_ui(app: &Shared, props_box: &gtk::Box) {
    let sep = gtk::Separator::new(gtk::Orientation::Horizontal);
    props_box.pack_start(&sep, false, false, 6);
    let hdr = gtk::Label::new(Some("<b>Colour palette</b>"));
    hdr.set_use_markup(true);
    hdr.set_halign(gtk::Align::Start);
    props_box.pack_start(&hdr, false, false, 0);

    let target = gtk::ComboBoxText::new();
    target.append(Some("background"), "Background");
    target.append(Some("foreground"), "Foreground");
    target.set_active_id(Some("background"));
    props_box.pack_start(&target, false, false, 0);

    const COLOURS: [&str; 16] = [
        "#000000", "#ffffff", "#c0c0c0", "#808080", "#ff0000", "#ff8000", "#ffff00", "#00ff00",
        "#00ffff", "#0000ff", "#ff00ff", "#800080", "#008080", "#000080", "#808000", "#800000",
    ];
    let grid = gtk::Grid::new();
    grid.set_row_spacing(3);
    grid.set_column_spacing(3);
    for (i, hex) in COLOURS.iter().enumerate() {
        let b = gtk::Button::new();
        b.set_size_request(24, 24);
        let css = gtk::CssProvider::new();
        let _ = css.load_from_data(format!("button {{ background: {hex}; }}").as_bytes());
        b.style_context()
            .add_provider(&css, gtk::STYLE_PROVIDER_PRIORITY_USER);
        let app2 = app.clone();
        let target2 = target.clone();
        let hex = hex.to_string();
        b.connect_clicked(move |_| {
            let which = target2
                .active_id()
                .map(|s| s.to_string())
                .unwrap_or_else(|| "background".to_string());
            apply_colour(&app2, &hex, &which);
        });
        grid.attach(&b, (i % 8) as i32, (i / 8) as i32, 1, 1);
    }
    props_box.pack_start(&grid, false, false, 0);
    let hint = gtk::Label::new(Some(
        "Applies to the selected widget,\nor the window background if none.",
    ));
    hint.set_xalign(0.0);
    props_box.pack_start(&hint, false, false, 0);
}
