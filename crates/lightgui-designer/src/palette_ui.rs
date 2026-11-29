//! Combined palette: the 36 LightGUI buttons (from `designer.ui`,
//! with 16x16 glyphs) plus all 547 XFrame widgets in their 11 section
//! groups, built in code below the LightGUI grid.
//!
//! Port of `palette_attach_icons()`, `palette_build_xframe_sections()`,
//! `xframe_icons_dir()`, `xframe_selection_path()`,
//! `on_xframe_palette_clicked()` and `palette_write_dump()` in
//! `src/main.cpp` (lightgui eb0b5fc). Selecting an XFrame entry writes
//! the shared selection file — exactly what the standalone XFrame
//! palette writes (`widgets/common/ipc.h`) — so the layout window
//! places the real XFrame widget class on click.

use crate::state::Shared;
use gtk::prelude::*;
use lightgui_core::model::KTYPES;
use lightgui_designer::palette::{palette_sections, xframe_entries};
use std::io::Write;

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
        "/opt/lightgui/widgets/icons",
    ] {
        if std::path::Path::new(&format!("{cand}/GtkButton.ico")).is_file() {
            return cand.to_string();
        }
    }
    "/opt/lightgui/widgets/icons".to_string()
}

/// The palette -> layout selection file (same path rule as `ipc.h`).
pub fn xframe_selection_path() -> String {
    std::env::var("LIGHTGUI_SELECTION")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "/tmp/lightgui-selection.txt".to_string())
}

/// Attach the 16x16 glyph (`icons/<Key>.png`) to the left of each
/// LightGUI palette button's label. A missing or unreadable icon leaves
/// the button text-only. Returns the number of buttons that got one
/// (36 expected). Mirrors C++ `palette_attach_icons()`.
pub fn palette_attach_icons(app: &Shared, builder: &gtk::Builder) -> usize {
    let mut attached = 0;
    for t in KTYPES {
        let Some(b) = builder.object::<gtk::Button>(t.palette_id) else {
            continue;
        };
        let mut path: Option<String> = None;
        for cand in [
            format!("icons/{}.png", t.key),
            format!("../icons/{}.png", t.key),
            format!("/opt/lightgui/icons/{}.png", t.key),
        ] {
            if std::path::Path::new(&cand).is_file() {
                path = Some(cand);
                break;
            }
        }
        let Some(path) = path else { continue };
        let Ok(px) = gdk_pixbuf::Pixbuf::from_file(&path) else {
            continue;
        };
        let Some(label) = b.child().and_then(|w| w.downcast::<gtk::Label>().ok()) else {
            continue;
        };
        b.remove(&label);
        let bx = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        bx.add(&gtk::Image::from_pixbuf(Some(&px)));
        bx.add(&label);
        b.add(&bx);
        bx.show_all();
        attached += 1;
    }
    app.borrow_mut().palette_icons_attached = attached;
    attached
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

/// Build the XFrame sections below the LightGUI grid: one bold header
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
                let sel = xframe_selection_path();
                if let Ok(mut f) = std::fs::File::create(&sel) {
                    let _ = writeln!(f, "{name}\n{index}");
                }
                app2.borrow().status(&format!(
                    "XFrame selected: {name} — click in the layout window to place it"
                ));
            });
            let mut a = app.borrow_mut();
            a.xframe_buttons.push(b);
            a.xframe_entries.push(e.clone());
        }
    }
    app.borrow_mut().xframe_icons_attached = icons_attached;
}

/// Test dump: every palette entry with its window-relative position.
/// Mirrors C++ `palette_write_dump()`.
pub fn palette_write_dump(app: &Shared, path: &str) -> bool {
    let (fd_buttons, xf_buttons, xf_entries, palette_window) = {
        let a = app.borrow();
        (
            a.palette_fd_buttons.clone(),
            a.xframe_buttons.clone(),
            a.xframe_entries.clone(),
            a.palette_window.clone(),
        )
    };
    let mut out = String::new();
    out.push_str(&format!(
        "# combined palette: {} LightGUI + {} XFrame entries\n",
        fd_buttons.len(),
        xf_buttons.len()
    ));
    for (i, b) in fd_buttons.iter().enumerate() {
        let (x, y) = b
            .translate_coordinates(&palette_window, 0, 0)
            .unwrap_or((0, 0));
        out.push_str(&format!("LIGHTGUI {} {x} {y}\n", KTYPES[i].key));
    }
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
