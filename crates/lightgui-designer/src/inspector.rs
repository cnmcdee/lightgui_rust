//! Object Inspector — the property editor in its own top-level window.
//!
//! Port of `refresh_props()` / `make_prop_editor()` / `clear_props()`
//! in `src/main.cpp` (lightgui eb0b5fc). When nothing is selected the
//! pane edits the window/root properties; otherwise it shows geometry
//! spins, one editor per property definition (per-type tables +
//! common props, from `lightgui-core`), and the connectable events
//! with their checkbuttons.

use crate::bulk::set_project_background;
use crate::canvas::{delete_item, move_item, resize_item, set_prop};
use crate::state::Shared;
use gtk::prelude::*;
use lightgui_core::props::{PropDef, PropKind};
use lightgui_core::{
    common_props, events_for, no_events_note, props_for, raw_events_for, set_widget_signal,
};

fn add_row(grid: &gtk::Grid, row: i32, label: &str, control: &gtk::Widget) {
    let lab = gtk::Label::new(Some(label));
    lab.set_halign(gtk::Align::Start);
    grid.attach(&lab, 0, row, 1, 1);
    // The control column expands to fill the panel width (like the
    // Bulk parameter fields below the grid): without hexpand the
    // controls sat at their natural width and the rest of the panel
    // was wasted space.
    control.set_hexpand(true);
    grid.attach(control, 1, row, 1, 1);
}

fn geo_spin(app: &Shared, name: &str, value: i32, which: &'static str) -> gtk::SpinButton {
    let (lo, hi) = match which {
        "x" | "y" => (-100.0, 5000.0),
        _ => (10.0, 5000.0),
    };
    let s = gtk::SpinButton::with_range(lo, hi, 1.0);
    s.set_value(value as f64);
    let app2 = app.clone();
    let name = name.to_string();
    s.connect_value_changed(move |spin| {
        if app2.borrow().syncing_props {
            return;
        }
        let v = spin.value() as i32;
        let id = {
            let a = app2.borrow();
            a.find_by_name(&name).map(|i| a.items[i].id)
        };
        let Some(id) = id else { return };
        match which {
            "x" => {
                let y = app2
                    .borrow()
                    .items
                    .iter()
                    .find(|it| it.id == id)
                    .map(|it| it.model.y)
                    .unwrap_or(0);
                move_item(&app2, id, v, y);
            }
            "y" => {
                let x = app2
                    .borrow()
                    .items
                    .iter()
                    .find(|it| it.id == id)
                    .map(|it| it.model.x)
                    .unwrap_or(0);
                move_item(&app2, id, x, v);
            }
            "width" => {
                let h = app2
                    .borrow()
                    .items
                    .iter()
                    .find(|it| it.id == id)
                    .map(|it| it.model.height)
                    .unwrap_or(0);
                resize_item(&app2, id, v, h);
            }
            "height" => {
                let w = app2
                    .borrow()
                    .items
                    .iter()
                    .find(|it| it.id == id)
                    .map(|it| it.model.width)
                    .unwrap_or(0);
                resize_item(&app2, id, w, v);
            }
            _ => {}
        }
    });
    s
}

/// One editor widget for a property definition, bound to an item.
/// Mirrors C++ `make_prop_editor()`.
fn make_prop_editor(app: &Shared, name: &str, def: PropDef) -> gtk::Widget {
    let cur = {
        let a = app.borrow();
        a.find_by_name(name)
            .and_then(|i| a.items[i].model.props.get(def.name).cloned())
            .unwrap_or_else(|| def.def.to_string())
    };
    let name = name.to_string();
    match def.kind {
        PropKind::Str => {
            let e = gtk::Entry::new();
            e.set_text(&cur);
            let app2 = app.clone();
            let name2 = name.clone();
            e.connect_changed(move |entry| {
                if app2.borrow().syncing_props {
                    return;
                }
                let id = {
                    let a = app2.borrow();
                    a.find_by_name(&name2).map(|i| a.items[i].id)
                };
                if let Some(id) = id {
                    let text = entry.text().to_string();
                    let _ = set_prop(&app2, id, def.name, &text);
                }
            });
            // The font-name property gets a picker button beside the
            // entry (same pattern as the Color "Pick…" button): the
            // user picks from the available system fonts instead of
            // having to know a family name. Only the family is stored.
            if def.name == "font-name" {
                let bx = gtk::Box::new(gtk::Orientation::Horizontal, 4);
                let pick = gtk::Button::with_label("Pick…");
                let app3 = app.clone();
                let entry_clone = e.clone();
                let cur2 = cur.clone();
                pick.connect_clicked(move |_| {
                    let parent = app3.borrow().main_window.clone();
                    let dlg = gtk::FontChooserDialog::new(
                        Some("Pick a font"),
                        Some(&parent),
                    );
                    if !cur2.is_empty() {
                        dlg.set_font(&cur2);
                    }
                    if dlg.run() == gtk::ResponseType::Ok {
                        if let Some(desc) = dlg.font_desc() {
                            if let Some(fam) = desc.family() {
                                // Fires "changed" -> set_prop, so the
                                // pick live-applies like typing.
                                entry_clone.set_text(&fam);
                            }
                        }
                    }
                    // hide(), not close(): close() leaves the dialog
                    // mapped in this gtk-rs build (see Install
                    // Libraries).
                    dlg.hide();
                });
                bx.pack_start(&e, true, true, 0);
                bx.pack_start(&pick, false, false, 0);
                return bx.upcast();
            }
            e.upcast()
        }
        PropKind::Color => {
            let bx = gtk::Box::new(gtk::Orientation::Horizontal, 4);
            let e = gtk::Entry::new();
            e.set_text(&cur);
            let app2 = app.clone();
            let name2 = name.clone();
            e.connect_changed(move |entry| {
                if app2.borrow().syncing_props {
                    return;
                }
                let id = {
                    let a = app2.borrow();
                    a.find_by_name(&name2).map(|i| a.items[i].id)
                };
                if let Some(id) = id {
                    let text = entry.text().to_string();
                    let _ = set_prop(&app2, id, def.name, &text);
                }
            });
            let pick = gtk::Button::with_label("Pick…");
            let app3 = app.clone();
            let entry_clone = e.clone();
            pick.connect_clicked(move |_| {
                let parent = app3.borrow().main_window.clone();
                let dlg = gtk::ColorChooserDialog::new(Some("Pick colour"), Some(&parent));
                if dlg.run() == gtk::ResponseType::Ok {
                    let rgba = dlg.rgba();
                    let hex = format!(
                        "#{:02x}{:02x}{:02x}",
                        (rgba.red() * 255.0) as u8,
                        (rgba.green() * 255.0) as u8,
                        (rgba.blue() * 255.0) as u8
                    );
                    entry_clone.set_text(&hex);
                }
                dlg.close();
            });
            bx.pack_start(&e, true, true, 0);
            bx.pack_start(&pick, false, false, 0);
            bx.upcast()
        }
        PropKind::Bool => {
            let c = gtk::CheckButton::new();
            c.set_active(cur == "true");
            let app2 = app.clone();
            c.connect_toggled(move |btn| {
                if app2.borrow().syncing_props {
                    return;
                }
                let id = {
                    let a = app2.borrow();
                    a.find_by_name(&name).map(|i| a.items[i].id)
                };
                if let Some(id) = id {
                    let _ = set_prop(
                        &app2,
                        id,
                        def.name,
                        if btn.is_active() { "true" } else { "false" },
                    );
                }
            });
            c.upcast()
        }
        PropKind::Int => {
            let s = gtk::SpinButton::with_range(def.lo, def.hi, 1.0);
            s.set_value(cur.parse::<f64>().unwrap_or(0.0));
            let app2 = app.clone();
            s.connect_value_changed(move |spin| {
                if app2.borrow().syncing_props {
                    return;
                }
                let id = {
                    let a = app2.borrow();
                    a.find_by_name(&name).map(|i| a.items[i].id)
                };
                if let Some(id) = id {
                    let _ = set_prop(&app2, id, def.name, &format!("{}", spin.value() as i64));
                }
            });
            s.upcast()
        }
        PropKind::Double => {
            let step = if def.hi <= 1.0 { 0.05 } else { 1.0 };
            let s = gtk::SpinButton::with_range(def.lo, def.hi, step);
            s.set_digits(2);
            s.set_value(cur.parse::<f64>().unwrap_or(0.0));
            let app2 = app.clone();
            s.connect_value_changed(move |spin| {
                if app2.borrow().syncing_props {
                    return;
                }
                let id = {
                    let a = app2.borrow();
                    a.find_by_name(&name).map(|i| a.items[i].id)
                };
                if let Some(id) = id {
                    let _ = set_prop(
                        &app2,
                        id,
                        def.name,
                        &lightgui_core::cnum::fmt_g(spin.value()),
                    );
                }
            });
            s.upcast()
        }
        PropKind::Enum => {
            let c = gtk::ComboBoxText::new();
            let labels: Vec<&str> = def.enum_labels.unwrap_or("").split('|').collect();
            let mut active = 0usize;
            for (idx, one) in labels.iter().enumerate() {
                c.append_text(one);
                if !cur.is_empty() {
                    if let Some(vals) = def.enum_values {
                        if idx < vals.len() && vals[idx] == cur.parse::<i32>().unwrap_or(i32::MIN) {
                            active = idx;
                        }
                    }
                }
            }
            c.set_active(Some(active as u32));
            let app2 = app.clone();
            c.connect_changed(move |combo| {
                if app2.borrow().syncing_props {
                    return;
                }
                let id = {
                    let a = app2.borrow();
                    a.find_by_name(&name).map(|i| a.items[i].id)
                };
                let Some(id) = id else { return };
                let Some(active) = combo.active() else { return };
                if let Some(vals) = def.enum_values {
                    if (active as usize) < vals.len() {
                        let _ = set_prop(&app2, id, def.name, &vals[active as usize].to_string());
                    }
                }
            });
            c.upcast()
        }
    }
}

/// Rebuild the property pane: window properties when nothing is
/// selected, geometry + property editors for the selected widget
/// otherwise. Mirrors C++ `refresh_props()`.
pub fn refresh_props(app: &Shared) {
    let (grid, selected_label) = {
        let a = app.borrow();
        (a.props_grid.clone(), a.selected_label.clone())
    };
    for child in grid.children() {
        grid.remove(&child);
    }
    app.borrow_mut().syncing_props = true;
    let mut row = 0;
    let sel = {
        let a = app.borrow();
        a.selected.and_then(|id| a.find_index(id)).map(|i| {
            let it = &a.items[i];
            (
                it.id,
                it.model.name.clone(),
                it.model.widget_type.clone(),
                it.model.x,
                it.model.y,
                it.model.width,
                it.model.height,
                it.model.signals.clone(),
            )
        })
    };
    match sel {
        None => {
            selected_label.set_text("Window (Root)");
            let (title, class_name, w, h, bg, menubar, border_style, icon, position, window_state) = {
                let a = app.borrow();
                (
                    a.project.title.clone(),
                    a.project.class_name.clone(),
                    a.project.win_width,
                    a.project.win_height,
                    a.project.background.clone(),
                    a.project.menubar.clone(),
                    a.project.border_style,
                    a.project.icon.clone(),
                    a.project.position,
                    a.project.window_state,
                )
            };
            let mk_entry = |app: &Shared, text: &str, which: &'static str| {
                let e = gtk::Entry::new();
                e.set_text(text);
                let app2 = app.clone();
                e.connect_changed(move |entry| {
                    if app2.borrow().syncing_props {
                        return;
                    }
                    let text = entry.text().to_string();
                    let mut a = app2.borrow_mut();
                    match which {
                        "title" => a.project.title = text,
                        "class_name" => a.project.class_name = text,
                        // "background" is handled by its own changed
                        // handler (set_project_background, validated).
                        "menubar" => a.project.menubar = text,
                        "icon" => a.project.icon = text,
                        _ => {}
                    }
                });
                e
            };
            add_row(
                &grid,
                row,
                "title",
                &mk_entry(app, &title, "title").upcast(),
            );
            row += 1;
            add_row(
                &grid,
                row,
                "class name",
                &mk_entry(app, &class_name, "class_name").upcast(),
            );
            row += 1;
            let mk_win_spin = |app: &Shared, value: i32, which: &'static str| {
                let s = gtk::SpinButton::with_range(200.0, 5000.0, 1.0);
                s.set_value(value as f64);
                let app2 = app.clone();
                s.connect_value_changed(move |spin| {
                    if app2.borrow().syncing_props {
                        return;
                    }
                    let v = spin.value() as i32;
                    let mut a = app2.borrow_mut();
                    let (w, h) = match which {
                        "width" => {
                            a.project.win_width = v;
                            (v, a.project.win_height)
                        }
                        "height" => {
                            a.project.win_height = v;
                            (a.project.win_width, v)
                        }
                        _ => (a.project.win_width, a.project.win_height),
                    };
                    drop(a);
                    crate::canvas::set_canvas_size(&app2, w, h);
                });
                s
            };
            add_row(&grid, row, "width", &mk_win_spin(app, w, "width").upcast());
            row += 1;
            add_row(
                &grid,
                row,
                "height",
                &mk_win_spin(app, h, "height").upcast(),
            );
            row += 1;
            // Background: entry + Pick button (mirrors C++).
            let bg_box = gtk::Box::new(gtk::Orientation::Horizontal, 4);
            let bg_entry = mk_entry(app, &bg, "background");
            let app_bg = app.clone();
            bg_entry.connect_changed(move |entry| {
                if app_bg.borrow().syncing_props {
                    return;
                }
                let text = entry.text().to_string();
                set_project_background(&app_bg, &text);
            });
            let bg_pick = gtk::Button::with_label("Pick…");
            let app_pick = app.clone();
            let bg_entry_clone = bg_entry.clone();
            bg_pick.connect_clicked(move |_| {
                let parent = app_pick.borrow().main_window.clone();
                let dlg = gtk::ColorChooserDialog::new(Some("Pick colour"), Some(&parent));
                if dlg.run() == gtk::ResponseType::Ok {
                    let rgba = dlg.rgba();
                    bg_entry_clone.set_text(&format!(
                        "#{:02x}{:02x}{:02x}",
                        (rgba.red() * 255.0) as u8,
                        (rgba.green() * 255.0) as u8,
                        (rgba.blue() * 255.0) as u8
                    ));
                }
                dlg.close();
            });
            bg_box.pack_start(&bg_entry, true, true, 0);
            bg_box.pack_start(&bg_pick, false, false, 0);
            add_row(&grid, row, "background", &bg_box.upcast());
            row += 1;
            // Menu bar: "Edit menus…" opens the menu designer dialog
            // (mirrors C++ on_edit_menus_clicked).
            let menus_btn = gtk::Button::with_label("Edit menus…");
            let app_menus = app.clone();
            let menubar_text = menubar.clone();
            menus_btn.connect_clicked(move |_| {
                edit_menus_dialog(&app_menus, &menubar_text);
            });
            add_row(&grid, row, "menu bar", &menus_btn.upcast());
            row += 1;
            // Window-level props (§2.20): border style, icon, position,
            // window state — mirrors the C++ root Inspector.
            let mk_win_combo = |app: &Shared, labels: &[&str], active: i32, which: &'static str| {
                let c = gtk::ComboBoxText::new();
                for l in labels {
                    c.append_text(l);
                }
                c.set_active(Some(active as u32));
                let app2 = app.clone();
                c.connect_changed(move |combo| {
                    if app2.borrow().syncing_props {
                        return;
                    }
                    let Some(active) = combo.active() else { return };
                    let mut a = app2.borrow_mut();
                    match which {
                        "border-style" => a.project.border_style = active as i32,
                        "position" => a.project.position = active as i32,
                        "window-state" => a.project.window_state = active as i32,
                        _ => {}
                    }
                });
                c
            };
            add_row(
                &grid,
                row,
                "border-style",
                &mk_win_combo(app, &["Default", "None", "Single", "Dialog"], border_style, "border-style").upcast(),
            );
            row += 1;
            add_row(
                &grid,
                row,
                "icon",
                &mk_entry(app, &icon, "icon").upcast(),
            );
            row += 1;
            add_row(
                &grid,
                row,
                "position",
                &mk_win_combo(app, &["Default", "Center", "ScreenCenter", "MainFormCenter", "Designed"], position, "position").upcast(),
            );
            row += 1;
            add_row(
                &grid,
                row,
                "window-state",
                &mk_win_combo(app, &["Normal", "Minimized", "Maximized", "Fullscreen"], window_state, "window-state").upcast(),
            );
        }
        Some((id, name, wtype, x, y, w, h, signals)) => {
            selected_label.set_text(&format!("{name}  ({wtype})"));
            add_row(&grid, row, "X", &geo_spin(app, &name, x, "x").upcast());
            row += 1;
            add_row(&grid, row, "Y", &geo_spin(app, &name, y, "y").upcast());
            row += 1;
            add_row(
                &grid,
                row,
                "Width",
                &geo_spin(app, &name, w, "width").upcast(),
            );
            row += 1;
            add_row(
                &grid,
                row,
                "Height",
                &geo_spin(app, &name, h, "height").upcast(),
            );
            row += 1;
            // Properties: per-type table + common props.
            let mut defs: Vec<PropDef> = props_for(&wtype).to_vec();
            defs.extend_from_slice(common_props());
            if !defs.is_empty() {
                let ph = gtk::Label::new(Some("<b>Widget properties</b>"));
                ph.set_use_markup(true);
                ph.set_halign(gtk::Align::Start);
                grid.attach(&ph, 0, row, 2, 1);
                row += 1;
                for def in defs {
                    let editor = make_prop_editor(app, &name, def);
                    add_row(&grid, row, def.name, &editor);
                    row += 1;
                }
            }
            // Events: one checkbutton per connectable signal.
            // Flag 10: the Lazarus name leads; the stored GTK signal and
            // handler stay visible so the generated stub is identifiable.
            let events = events_for(&wtype);
            let raw_events = raw_events_for(&wtype);
            let eh = gtk::Label::new(Some("<b>Events</b>"));
            eh.set_use_markup(true);
            eh.set_halign(gtk::Align::Start);
            grid.attach(&eh, 0, row, 2, 1);
            row += 1;
            if events.is_empty() && raw_events.is_empty() {
                let note = gtk::Label::new(Some(no_events_note(&wtype)));
                note.set_halign(gtk::Align::Start);
                note.set_line_wrap(true);
                grid.attach(&note, 0, row, 2, 1);
                row += 1;
            } else {
                for ev in events.iter().chain(raw_events.iter()) {
                    let mut text = format!(
                        "{}  ({}  \u{2192}  {}())",
                        ev.lazarus, ev.signal, ev.handler
                    );
                    if ev.builtin {
                        text.push_str("  (always connected)");
                    }
                    let cb = gtk::CheckButton::with_label(&text);
                    cb.set_active(ev.builtin || signals.iter().any(|s| s == ev.signal));
                    cb.set_sensitive(!ev.builtin);
                    if !ev.builtin {
                        let app2 = app.clone();
                        let name2 = name.clone();
                        let signal = ev.signal.to_string();
                        cb.connect_toggled(move |btn| {
                            let mut a = app2.borrow_mut();
                            if let Some(i) = a.find_by_name(&name2) {
                                set_widget_signal(&mut a.items[i].model, &signal, btn.is_active());
                            }
                        });
                    }
                    cb.set_halign(gtk::Align::Start);
                    grid.attach(&cb, 0, row, 2, 1);
                    row += 1;
                }
            }
            // Delete button.
            let del = gtk::Button::with_label("Delete widget");
            let app2 = app.clone();
            del.connect_clicked(move |_| {
                delete_item(&app2, id);
            });
            grid.attach(&del, 0, row, 2, 1);
        }
    }
    grid.show_all();
    app.borrow_mut().syncing_props = false;
}

/// Menu designer dialog: one menu per line (`File: New | Open | - |
/// Quit`, `-` is a separator). Mirrors C++
/// `on_edit_menus_clicked()`.
fn edit_menus_dialog(app: &Shared, current: &str) {
    let parent = app.borrow().main_window.clone();
    let dlg = gtk::Dialog::builder()
        .title("Menu bar")
        .transient_for(&parent)
        .modal(true)
        .build();
    dlg.add_button("Cancel", gtk::ResponseType::Cancel);
    dlg.add_button("OK", gtk::ResponseType::Ok);
    dlg.set_default_size(440, 260);
    let content = dlg.content_area();
    let help = gtk::Label::new(Some(
        "One menu per line:   File: New | Open | - | Quit\n\"-\" is a separator. Leave empty for no menu bar.\nThe menu bar appears in generated projects.",
    ));
    help.set_xalign(0.0);
    content.pack_start(&help, false, false, 4);
    let sw = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
    sw.set_shadow_type(gtk::ShadowType::In);
    let tv = gtk::TextView::new();
    if let Some(buf) = tv.buffer() {
        buf.set_text(current);
    }
    sw.add(&tv);
    content.pack_start(&sw, true, true, 4);
    content.show_all();
    if dlg.run() == gtk::ResponseType::Ok {
        if let Some(buf) = tv.buffer() {
            let (start, end) = (buf.start_iter(), buf.end_iter());
            let txt = buf
                .text(&start, &end, false)
                .unwrap_or_default()
                .to_string();
            let trimmed = txt.trim_end().to_string();
            app.borrow_mut().project.menubar = trimmed.clone();
            app.borrow().status(if trimmed.is_empty() {
                "Menu bar cleared"
            } else {
                "Menu bar updated — see it in generated projects"
            });
        }
    }
    dlg.close();
}
