//! XFrame-only palette: all 547 XFrame widgets in their 11 section
//! groups, built in code (the `.ui` carries no palette buttons any
//! more).
//!
//! Port of `palette_build_xframe_sections()`, `xframe_icons_dir()`,
//! `on_xframe_palette_clicked()` and `palette_write_dump()` in
//! `src/main.cpp` (lightgui eb0b5fc). Selecting an XFrame entry arms it
//! for placement in-process (canvas `backend.sel_type`) — no selection
//! file, no separate layout window any more.

use crate::state::Shared;
use gtk::prelude::*;
use lightgui_designer::palette::{palette_sections, xframe_entries};

/// Where the 16x16 XFrame `.ico` files live: `$LIGHTGUI_ICONS` first,
/// then the repo layouts, then the installed default.
pub fn xframe_icons_dir() -> String {
    if let Ok(env) = std::env::var("LIGHTGUI_ICONS") {
        if !env.is_empty() {
            return env;
        }
    }
    for cand in [
        "widgets/icons",
        "../widgets/icons",
        "/usr/local/share/lightgui/icons",
        "/opt/lightgui/widgets/icons",
    ] {
        if std::path::Path::new(&format!("{cand}/GtkButton.ico")).is_file() {
            return cand.to_string();
        }
    }
    "/opt/lightgui/widgets/icons".to_string()
}

fn palette_grid_next_row(grid: &gtk::Grid) -> i32 {
    let mut next = 0;
    for child in grid.children() {
        let top: i32 = grid.child_property(&child, "top-attach");
        let h: i32 = grid.child_property(&child, "height");
        if top + h > next {
            next = top + h;
        }
    }
    next
}

/// Build the XFrame sections in the palette grid: one bold header
/// label per section, then one full-width button per widget (16x16
/// `.ico` icon + name, left-aligned). Mirrors C++
/// `palette_build_xframe_sections()`.
pub fn palette_build_xframe_sections(app: &Shared, grid: &gtk::Grid) {
    let idir = xframe_icons_dir();
    let entries = xframe_entries();
    let mut row = palette_grid_next_row(grid);
    let mut icons_attached = 0usize;
    for section in palette_sections() {
        let count = entries.iter().filter(|e| e.section == section.name).count();
        // Section names contain '&' ("Windows & Dialogs") — escape
        // it for Pango markup, as the C++ code does with
        // g_markup_printf_escaped().
        let esc = section
            .name
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        let label = gtk::Label::new(None);
        label.set_markup(&format!(
            "<span size='9216'><b>XFrame — {esc} ({count})</b></span>"
        ));
        label.set_xalign(0.0);
        label.set_ellipsize(pango::EllipsizeMode::End);
        label.show();
        grid.attach(&label, 0, row, 2, 1);
        row += 1;
        for e in entries.iter().filter(|e| e.section == section.name) {
            let b = gtk::Button::new();
            let bx = gtk::Box::new(gtk::Orientation::Horizontal, 2);
            bx.set_halign(gtk::Align::Start);
            let ipath = format!("{idir}/{}.ico", e.name);
            if std::path::Path::new(&ipath).is_file() {
                if let Ok(px) = gdk_pixbuf::Pixbuf::from_file(&ipath) {
                    bx.add(&gtk::Image::from_pixbuf(Some(&px)));
                    icons_attached += 1;
                }
            }
            let lab = gtk::Label::new(Some(&e.name));
            lab.set_xalign(0.0);
            bx.add(&lab);
            b.add(&bx);
            b.show_all();
            grid.attach(&b, 0, row, 2, 1);
            row += 1;
            let name = e.name.clone();
            let index = e.registry_index;
            let app2 = app.clone();
            b.connect_clicked(move |_| {
                // Clicking the already-selected entry again cancels
                // placement.
                let armed = {
                    let mut a = app2.borrow_mut();
                    if a.backend.sel_type == index {
                        a.backend.sel_type = -1;
                        a.backend.sel_name.clear();
                        false
                    } else {
                        // In-process placement: arm the canvas to place
                        // this widget on the next canvas click (no
                        // selection file).
                        a.backend.sel_type = index;
                        a.backend.sel_name = name.clone();
                        true
                    }
                };
                let msg = if armed {
                    format!(
                        "XFrame selected: {name} — click in the canvas to place it"
                    )
                } else {
                    "Placement cancelled".to_string()
                };
                app2.borrow().status(&msg);
            });
            let mut a = app.borrow_mut();
            a.xframe_buttons.push(b);
            a.xframe_entries.push(e.clone());
        }
    }
    app.borrow_mut().xframe_icons_attached = icons_attached;
}

/// Test dump: every palette entry with its window-relative position.
/// Mirrors C++ `palette_write_dump()` (XFrame entries only now).
pub fn palette_write_dump(app: &Shared, path: &str) -> bool {
    let (xf_buttons, xf_entries, palette_window) = {
        let a = app.borrow();
        (
            a.xframe_buttons.clone(),
            a.xframe_entries.clone(),
            a.palette_window.clone(),
        )
    };
    let mut out = String::new();
    out.push_str(&format!("# XFrame palette: {} entries\n", xf_buttons.len()));
    for (i, b) in xf_buttons.iter().enumerate() {
        let e = &xf_entries[i];
        let (x, y) = b
            .translate_coordinates(&palette_window, 0, 0)
            .unwrap_or((0, 0));
        out.push_str(&format!(
            "XFRAME {} {} {} {x} {y}\n",
            e.section, e.name, e.registry_index
        ));
    }
    std::fs::write(path, out).is_ok()
}
