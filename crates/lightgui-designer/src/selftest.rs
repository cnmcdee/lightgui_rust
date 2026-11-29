//! Designer self-tests — ports of the `LIGHTGUI_SELFTEST` and
//! `LIGHTGUI_PALETTE_SELFTEST` hooks in `src/main.cpp` (lightgui
//! eb0b5fc).
//!
//! * `LIGHTGUI_SELFTEST=1` — exercises both designer phases through
//!   the same functions the UI calls (add / select / move / resize /
//!   delete, property set, save/load round-trip, code generation,
//!   palette counts, window sizes), prints `SELFTEST PASS/FAIL`, and
//!   exits with the result as the process exit code.
//! * `LIGHTGUI_PALETTE_SELFTEST=<logpath>` — drives every palette
//!   button through its real clicked handler: the 36 LightGUI buttons
//!   must each add one widget to the canvas, the 547 XFrame buttons
//!   must each write their name + index to the selection file; one
//!   `PASS`/`FAIL` line per entry plus a `SUMMARY` line, exit code 0
//!   only when every entry passes (583/583).
//! * `LIGHTGUI_PALETTE_DUMP=<path>` — writes the palette position dump
//!   and keeps running.

use crate::canvas::{
    add_widget, clear_canvas, delete_item, move_item, resize_item, select_item, set_prop,
};
use crate::palette_ui::{palette_write_dump, xframe_selection_path};
use crate::state::Shared;
use gtk::prelude::*;
use lightgui_core::model::KTYPES;
use lightgui_core::{load_from_str, load_project_file, save_project_file, save_to_string};
use std::io::Write;

/// `LIGHTGUI_SELFTEST=1` step. Runs once from the idle loop, after the
/// windows are shown and allocated.
pub fn selftest_step(app: &Shared) {
    while gtk::events_pending() {
        gtk::main_iteration();
    }
    let mut ok = true;
    let mut check = |cond: bool, what: &str| {
        if !cond {
            eprintln!("SELFTEST FAIL: {what}");
            ok = false;
        }
    };

    // Phase 1: add / select / move / resize / delete.
    let btn = add_widget(app, "Button");
    let lbl = add_widget(app, "Label");
    check(btn.is_some() && lbl.is_some(), "add Button + Label");
    check(app.borrow().items.len() == 2, "2 items on canvas");
    let btn_id = btn.unwrap();
    let lbl_id = lbl.unwrap();
    select_item(app, Some(btn_id));
    move_item(app, btn_id, 120, 90);
    resize_item(app, btn_id, 140, 40);
    delete_item(app, lbl_id);
    {
        let a = app.borrow();
        check(a.items.len() == 1, "1 item after delete");
        check(a.selected == Some(btn_id), "Button still selected");
        if let Some(i) = a.find_index(btn_id) {
            let m = &a.items[i].model;
            check(
                m.x == 120 && m.y == 90 && m.width == 140 && m.height == 40,
                "move/resize geometry",
            );
            check(m.name == "Button_001", "first name is Button_001");
        } else {
            check(false, "Button_001 still present");
        }
    }

    // Phase 2: single-property set, live on the widget.
    check(
        set_prop(app, btn_id, "label", "Hello").is_ok(),
        "set label prop",
    );
    {
        let a = app.borrow();
        if let Some(i) = a.find_index(btn_id) {
            check(
                a.items[i].model.props.get("label").map(String::as_str) == Some("Hello"),
                "label stored in model",
            );
            if let Ok(b) = a.items[i].target.clone().downcast::<gtk::Button>() {
                check(
                    b.label().as_deref() == Some("Hello"),
                    "label live on Button",
                );
            } else {
                check(false, "Button target is a GtkButton");
            }
        }
    }

    // Save / load round-trip (string + file), through lightgui-core.
    let tmp =
        std::env::temp_dir().join(format!("lightgui-designer-selftest-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&tmp);
    {
        let (project, widgets) = {
            let a = app.borrow();
            (a.project.clone(), a.model_widgets())
        };
        let mut project = project;
        project.widgets = widgets;
        let s = save_to_string(&project);
        match load_from_str(&s, "<selftest>") {
            Ok(back) => {
                check(back.widgets.len() == 1, "string round-trip keeps 1 widget");
                check(back.widgets[0].name == "Button_001", "round-trip name");
            }
            Err(e) => check(false, &format!("string round-trip load: {e}")),
        }
        let path = tmp.join("selftest.fdj");
        match save_project_file(&path, &project) {
            Ok(()) => match load_project_file(&path) {
                Ok(back) => check(back.widgets.len() == 1, "file round-trip keeps 1 widget"),
                Err(e) => check(false, &format!("file round-trip load: {e}")),
            },
            Err(e) => check(false, &format!("file round-trip save: {e}")),
        }
        // Generate the project with lightgui-gen.
        let gen_dir = tmp.join("gen");
        let res = lightgui_gen::generate_project(&project, &project.widgets, &gen_dir);
        check(res.ok, &format!("generate ok ({})", res.error));
        check(!res.files.is_empty(), "generate writes files");
        check(
            res.files.iter().any(|f| f.ends_with("CMakeLists.txt")),
            "generate writes CMakeLists.txt",
        );
    }

    // Bulk ops: set a parameter on all widgets, then clear it.
    {
        let second = add_widget(app, "Label");
        check(second.is_some(), "add second widget for bulk test");
        match crate::bulk::bulk_set(app, "label", "Bulk", crate::bulk::BulkMode::All, "") {
            Ok(n) => check(n == 2, "bulk set touches 2 widgets"),
            Err(e) => check(false, &format!("bulk set: {e}")),
        }
        {
            let a = app.borrow();
            check(
                a.items
                    .iter()
                    .all(|it| it.model.props.get("label").map(String::as_str) == Some("Bulk")),
                "bulk set stored on all widgets",
            );
        }
        let cleared = crate::bulk::bulk_clear(app, "label");
        check(cleared == 2, "bulk clear touches 2 widgets");
        {
            let a = app.borrow();
            check(
                a.items
                    .iter()
                    .all(|it| !it.model.props.contains_key("label")),
                "bulk clear removes the property",
            );
        }
        // Leave the canvas as the later checks expect it: one Button.
        if let Some(id) = second {
            delete_item(app, id);
        }
        check(app.borrow().items.len() == 1, "canvas back to 1 widget");
    }

    // Palette counts + icons (the combined 583-entry palette).
    {
        let a = app.borrow();
        check(
            a.palette_fd_buttons.len() == 36,
            "36 LightGUI palette buttons",
        );
        check(a.xframe_buttons.len() == 547, "547 XFrame palette buttons");
        check(
            a.palette_icons_attached == 36,
            "36 LightGUI palette icons attached",
        );
        check(
            a.xframe_icons_attached == 547,
            "547 XFrame palette icons attached",
        );
    }

    // Palette scrolling (from the C++ self-test): no horizontal
    // scroll, and the LightGUI section (first 36 buttons) ends within
    // one vertical page at scroll-top; the XFrame sections below may
    // scroll.
    {
        let a = app.borrow();
        let hadj = a.palette_scroll.hadjustment();
        let vadj = a.palette_scroll.vadjustment();
        check(
            hadj.page_size() >= hadj.upper(),
            "palette has no horizontal scroll",
        );
        match a.palette_fd_buttons.last() {
            Some(last) => {
                let alloc = last.allocation();
                check(
                    (alloc.y() + alloc.height()) as f64 <= vadj.page_size(),
                    "LightGUI palette section fits one vertical page",
                );
            }
            None => check(false, "palette has FD buttons"),
        }
    }

    // Window sizes (from designer.ui defaults + code window default).
    let check_size =
        |win: &gtk::Window, w: i32, h: i32, what: &str, check: &mut dyn FnMut(bool, &str)| {
            let (gw, gh) = win.size();
            check(
                gw == w && gh == h,
                &format!("{what} size {gw}x{gh} != {w}x{h}"),
            );
        };
    {
        let a = app.borrow();
        check_size(&a.main_window, 1150, 720, "main window", &mut check);
        check_size(&a.palette_window, 250, 780, "palette window", &mut check);
        check_size(
            &a.inspector_window,
            340,
            700,
            "inspector window",
            &mut check,
        );
        match &a.code_window {
            Some(w) => check_size(w, 1000, 700, "code window", &mut check),
            None => check(false, "code window exists"),
        }
    }

    let n = app.borrow().items.len();
    println!("SELFTEST {} items={n}", if ok { "PASS" } else { "FAIL" });
    app.borrow_mut().selftest_rc = if ok { 0 } else { 1 };
    gtk::main_quit();
}

/// `LIGHTGUI_PALETTE_DUMP` / `LIGHTGUI_PALETTE_SELFTEST` step. Runs
/// once from the idle loop.
pub fn palette_test_step(app: &Shared) {
    while gtk::events_pending() {
        gtk::main_iteration();
    }
    let mut ok = true;
    if let Ok(dump_path) = std::env::var("LIGHTGUI_PALETTE_DUMP") {
        if !dump_path.is_empty() && !palette_write_dump(app, &dump_path) {
            ok = false;
        }
    }
    let st_path = match std::env::var("LIGHTGUI_PALETTE_SELFTEST") {
        Ok(p) if !p.is_empty() => Some(p),
        _ => None,
    };
    if let Some(st_path) = st_path {
        let mut log = match std::fs::File::create(&st_path) {
            Ok(f) => f,
            Err(_) => {
                app.borrow_mut().palette_selftest_rc = 1;
                gtk::main_quit();
                return;
            }
        };
        let mut pass = 0usize;
        let mut fail = 0usize;
        // Fresh canvas so the per-button counts are deterministic.
        clear_canvas(app);
        {
            let a = app.borrow();
            if a.palette_fd_buttons.len() != 36
                || a.xframe_buttons.len() != 547
                || a.xframe_icons_attached != 547
            {
                let _ = writeln!(
                    log,
                    "FAIL counts fd={} xf={} icons={}",
                    a.palette_fd_buttons.len(),
                    a.xframe_buttons.len(),
                    a.xframe_icons_attached
                );
                fail += 1;
            }
        }
        let fd_buttons = app.borrow().palette_fd_buttons.clone();
        for (i, b) in fd_buttons.iter().enumerate() {
            let before = app.borrow().items.len();
            b.clicked();
            let (after, last_type) = {
                let a = app.borrow();
                (
                    a.items.len(),
                    a.items.last().map(|it| it.model.widget_type.clone()),
                )
            };
            if after == before + 1 && last_type.as_deref() == Some(KTYPES[i].key) {
                let _ = writeln!(log, "PASS FD {}", KTYPES[i].key);
                pass += 1;
            } else {
                let _ = writeln!(
                    log,
                    "FAIL FD {} (canvas {before} -> {after})",
                    KTYPES[i].key
                );
                fail += 1;
            }
        }
        let sel = xframe_selection_path();
        let xf_buttons = app.borrow().xframe_buttons.clone();
        let xf_entries = app.borrow().xframe_entries.clone();
        for (i, b) in xf_buttons.iter().enumerate() {
            let e = &xf_entries[i];
            b.clicked();
            let (name, idx) = match std::fs::read_to_string(&sel) {
                Ok(text) => {
                    let mut lines = text.lines();
                    (
                        lines.next().unwrap_or("").to_string(),
                        lines
                            .next()
                            .and_then(|l| l.trim().parse::<i32>().ok())
                            .unwrap_or(-1),
                    )
                }
                Err(_) => (String::new(), -1),
            };
            if name == e.name && idx == e.registry_index {
                let _ = writeln!(log, "PASS XF {}", e.name);
                pass += 1;
            } else {
                let _ = writeln!(log, "FAIL XF {} (selection {name}/{idx})", e.name);
                fail += 1;
            }
        }
        let _ = writeln!(log, "SUMMARY pass={pass} fail={fail}");
        app.borrow_mut().palette_selftest_rc = if fail == 0 && ok { 0 } else { 1 };
        gtk::main_quit();
    }
}
