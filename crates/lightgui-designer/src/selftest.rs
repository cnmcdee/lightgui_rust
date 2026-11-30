//! Designer self-tests — ports of the `LIGHTGUI_SELFTEST` and
//! `LIGHTGUI_PALETTE_SELFTEST` hooks in `src/main.cpp` (lightgui
//! eb0b5fc).
//!
//! * `LIGHTGUI_SELFTEST=1` — exercises the designer through the same
//!   functions the UI calls (add / select / move / resize / delete,
//!   property set, save/load round-trip, code generation, palette
//!   counts, window sizes), prints `SELFTEST PASS/FAIL`, and exits with
//!   the result as the process exit code.
//! * `LIGHTGUI_PALETTE_SELFTEST=<logpath>` — drives every palette
//!   button through its real clicked handler: the 547 XFrame buttons
//!   must each arm their name + index for canvas placement; one
//!   `PASS`/`FAIL` line per entry plus a `SUMMARY` line, exit code 0
//!   only when every entry passes (547/547).
//! * `LIGHTGUI_PALETTE_DUMP=<path>` — writes the palette position dump
//!   and keeps running.

use crate::canvas::{
    add_widget, canvas_button_press, canvas_button_release, canvas_motion, clear_canvas,
    delete_item, move_item, resize_item, select_item, set_prop,
};
use crate::palette_ui::palette_write_dump;
use crate::state::Shared;
use gtk::prelude::*;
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
    let btn = add_widget(app, "GtkButton");
    let lbl = add_widget(app, "GtkLabel");
    check(btn.is_some() && lbl.is_some(), "add GtkButton + GtkLabel");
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
            check(m.name == "GtkButton_001", "first name is GtkButton_001");
        } else {
            check(false, "GtkButton_001 still present");
        }
    }

    // Phase 1b: handle drag through the real press/motion/release
    // path (regression: the handle branch used to borrow_mut() while
    // the handle_at() borrow was alive, panicking inside the GTK
    // trampoline and aborting the designer). The Button is at
    // (120,90,140,40); its bottom-right handle centre is (260,130).
    {
        let mut a = app.borrow_mut();
        a.backend.handles_on = true;
    }
    canvas_button_press(app, 260, 130, 1);
    canvas_motion(app, 280, 145);
    canvas_button_release(app, 280, 145, 1);
    {
        let a = app.borrow();
        if let Some(i) = a.find_index(btn_id) {
            let m = &a.items[i].model;
            check(
                m.width == 160 && m.height == 55,
                "handle drag grows the widget (+20,+15)",
            );
        } else {
            check(false, "Button still present after handle drag");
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
            check(
                a.items[i].wdg.text() == "Hello",
                "label live on Button",
            );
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
                check(back.widgets[0].name == "GtkButton_001", "round-trip name");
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
            res.files.iter().any(|f| f.ends_with("main.cpp")),
            "generate writes main.cpp",
        );
        check(
            res.files.iter().any(|f| f.ends_with("CMakeLists.txt")),
            "generate writes CMakeLists.txt",
        );
    }

    // Bulk ops: set a parameter on all widgets, then clear it.
    {
        let second = add_widget(app, "GtkLabel");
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

    // Palette counts (the XFrame-only 547-entry palette).
    {
        let a = app.borrow();
        check(a.xframe_buttons.len() == 547, "547 XFrame palette buttons");
        check(
            a.xframe_icons_attached == 547,
            "547 XFrame palette icons attached",
        );
    }

    // Palette scrolling: no horizontal scroll.
    {
        let a = app.borrow();
        let hadj = a.palette_scroll.hadjustment();
        check(
            hadj.page_size() >= hadj.upper(),
            "palette has no horizontal scroll",
        );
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

/// `LIGHTGUI_PALETTE_SELFTEST=<logpath>` step. Runs once from the idle
/// loop; drives every XFrame palette button through its real clicked
/// handler and verifies the canvas arms that widget for placement.
pub fn palette_test_step(app: &Shared, logpath: &str) {
    while gtk::events_pending() {
        gtk::main_iteration();
    }
    let (buttons, entries) = {
        let a = app.borrow();
        (a.xframe_buttons.clone(), a.xframe_entries.clone())
    };
    let mut ok = true;
    let mut f = std::fs::File::create(logpath)
        .unwrap_or_else(|e| panic!("palette selftest cannot open {logpath}: {e}"));
    let mut passed = 0;
    for (i, b) in buttons.iter().enumerate() {
        let e = &entries[i];
        b.clicked();
        while gtk::events_pending() {
            gtk::main_iteration();
        }
        let armed = {
            let a = app.borrow();
            a.backend.sel_type == e.registry_index && a.backend.sel_name == e.name
        };
        if armed {
            passed += 1;
            let _ = writeln!(f, "PASS {} {}", e.name, e.registry_index);
        } else {
            ok = false;
            let _ = writeln!(f, "FAIL {} {}", e.name, e.registry_index);
        }
    }
    let _ = writeln!(
        f,
        "SUMMARY {}/{} {}",
        passed,
        buttons.len(),
        if ok { "PASS" } else { "FAIL" }
    );
    let _ = f.flush();
    app.borrow_mut().palette_selftest_rc = if ok { 0 } else { 1 };
    gtk::main_quit();
}

/// `LIGHTGUI_PALETTE_DUMP=<path>` — write the palette position dump.
pub fn palette_dump_step(app: &Shared, path: &str) {
    palette_write_dump(app, path);
    clear_canvas(app);
}
