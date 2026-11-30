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
use lightgui_core::{
    load_from_str, load_project_file, save_project_file, save_to_string, set_widget_signal,
};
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
            check(a.items[i].wdg.text() == "Hello", "label live on Button");
        }
    }

    // Phase 2 (§2.1–§2.10 + CheckListBox): per-widget custom props,
    // live on the widget through the same set_prop the Inspector uses,
    // plus generator emission of the new setters and event stubs.
    {
        // Read helpers: widget state / model storage for one id.
        let wtext = |id: u64| -> String {
            let a = app.borrow();
            a.find_index(id)
                .map(|i| a.items[i].wdg.text().to_string())
                .unwrap_or_default()
        };
        let wval = |id: u64| -> f64 {
            let a = app.borrow();
            a.find_index(id).map(|i| a.items[i].wdg.value()).unwrap_or(-1.0)
        };
        let wmin = |id: u64| -> f64 {
            let a = app.borrow();
            a.find_index(id).map(|i| a.items[i].wdg.min()).unwrap_or(-1.0)
        };
        let wmax = |id: u64| -> f64 {
            let a = app.borrow();
            a.find_index(id).map(|i| a.items[i].wdg.max()).unwrap_or(-1.0)
        };
        let wchecked = |id: u64| -> bool {
            let a = app.borrow();
            a.find_index(id)
                .map(|i| a.items[i].wdg.checked())
                .unwrap_or(false)
        };
        let witems = |id: u64| -> Vec<String> {
            let a = app.borrow();
            a.find_index(id)
                .map(|i| a.items[i].wdg.items().to_vec())
                .unwrap_or_default()
        };
        let wsel = |id: u64| -> Option<usize> {
            let a = app.borrow();
            a.find_index(id).and_then(|i| a.items[i].wdg.selected())
        };
        let mprop = |id: u64, name: &str| -> Option<String> {
            let a = app.borrow();
            a.find_index(id)
                .and_then(|i| a.items[i].model.props.get(name).cloned())
        };

        // Button (§2.1): kind applies caption + modal result.
        check(set_prop(app, btn_id, "kind", "1").is_ok(), "Button kind set");
        check(wtext(btn_id) == "OK", "Button kind=OK live caption");
        check(
            mprop(btn_id, "label").as_deref() == Some("OK"),
            "Button kind syncs model label",
        );
        check(
            mprop(btn_id, "modal-result").as_deref() == Some("1"),
            "Button kind syncs modal-result",
        );
        check(
            set_prop(app, btn_id, "default", "true").is_ok(),
            "Button default set",
        );

        let mut p2: Vec<u64> = Vec::new();
        macro_rules! add {
            ($what:expr) => {{
                let id = add_widget(app, $what);
                check(id.is_some(), &format!("add {} (Phase 2)", $what));
                id
            }};
        }

        // Entry (§2.2).
        let entry_id = add!("GtkEntry").unwrap();
        p2.push(entry_id);
        check(
            set_prop(app, entry_id, "text", "hello").is_ok(),
            "Entry text set",
        );
        check(wtext(entry_id) == "hello", "Entry text live");
        check(
            set_prop(app, entry_id, "alignment", "1").is_ok(),
            "Entry alignment set",
        );
        check(
            mprop(entry_id, "alignment").as_deref() == Some("1"),
            "Entry alignment stored",
        );
        check(
            set_prop(app, entry_id, "numbers-only", "true").is_ok(),
            "Entry numbers-only set",
        );

        // Label (§2.3).
        let label_id = add!("GtkLabel").unwrap();
        p2.push(label_id);
        check(
            set_prop(app, label_id, "yalign", "0.25").is_ok(),
            "Label yalign set",
        );
        check(
            mprop(label_id, "yalign").as_deref() == Some("0.25"),
            "Label yalign stored",
        );
        check(
            set_prop(app, label_id, "transparent", "true").is_ok(),
            "Label transparent set",
        );
        check(
            set_prop(app, label_id, "show-accel-char", "false").is_ok(),
            "Label show-accel-char set",
        );

        // CheckBox (§2.4).
        let cb_id = add!("GtkCheckButton").unwrap();
        p2.push(cb_id);
        check(
            set_prop(app, cb_id, "allow-grayed", "true").is_ok(),
            "CheckBox allow-grayed set",
        );
        check(
            set_prop(app, cb_id, "active", "true").is_ok(),
            "CheckBox active set",
        );
        check(wchecked(cb_id), "CheckBox checked live");
        check(
            set_prop(app, cb_id, "value-checked", "yes").is_ok(),
            "CheckBox value-checked set",
        );
        check(
            mprop(cb_id, "value-checked").as_deref() == Some("yes"),
            "CheckBox value-checked stored",
        );

        // RadioButton (§2.5): two buttons, same group id.
        let rb1 = add!("GtkRadioButton").unwrap();
        let rb2 = add!("GtkRadioButton").unwrap();
        p2.push(rb1);
        p2.push(rb2);
        check(
            set_prop(app, rb1, "group", "3").is_ok()
                && set_prop(app, rb2, "group", "3").is_ok(),
            "RadioButton group set",
        );
        check(
            mprop(rb1, "group").as_deref() == Some("3"),
            "RadioButton group stored",
        );
        check(
            set_prop(app, rb1, "active", "true").is_ok(),
            "RadioButton active set",
        );
        check(wchecked(rb1), "RadioButton checked live");

        // ComboBox (§2.6).
        let combo_id = add!("GtkComboBoxText").unwrap();
        p2.push(combo_id);
        check(
            set_prop(app, combo_id, "items", "C|A|B").is_ok(),
            "ComboBox items set",
        );
        check(witems(combo_id).len() == 3, "ComboBox items live");
        check(
            set_prop(app, combo_id, "sorted", "true").is_ok(),
            "ComboBox sorted set",
        );
        check(
            witems(combo_id) == vec!["A".to_string(), "B".to_string(), "C".to_string()],
            "ComboBox sorted live",
        );
        check(
            set_prop(app, combo_id, "active", "1").is_ok(),
            "ComboBox active set",
        );
        check(wsel(combo_id) == Some(1), "ComboBox selection live");
        check(wtext(combo_id) == "B", "ComboBox text follows selection");
        check(
            set_prop(app, combo_id, "drop-down-count", "5").is_ok(),
            "ComboBox drop-down-count set",
        );

        // ListBox (§2.7).
        let list_id = add!("GtkListBox").unwrap();
        p2.push(list_id);
        check(
            set_prop(app, list_id, "items", "One|Two|Three").is_ok(),
            "ListBox items set",
        );
        check(witems(list_id).len() == 3, "ListBox items live");
        check(
            set_prop(app, list_id, "item-index", "2").is_ok(),
            "ListBox item-index set",
        );
        check(wsel(list_id) == Some(2), "ListBox selection live");
        check(
            set_prop(app, list_id, "item-height", "30").is_ok(),
            "ListBox item-height set",
        );

        // ScrollBar (§2.8).
        let scroll_id = add!("GtkScrollbar").unwrap();
        p2.push(scroll_id);
        check(
            set_prop(app, scroll_id, "lower", "10").is_ok(),
            "ScrollBar lower set",
        );
        check(
            set_prop(app, scroll_id, "upper", "90").is_ok(),
            "ScrollBar upper set",
        );
        check(wmin(scroll_id) == 10.0, "ScrollBar lower live");
        check(wmax(scroll_id) == 90.0, "ScrollBar upper live");
        check(
            set_prop(app, scroll_id, "value", "50").is_ok(),
            "ScrollBar value set",
        );
        check(wval(scroll_id) == 50.0, "ScrollBar value live");
        check(
            set_prop(app, scroll_id, "orientation", "1").is_ok(),
            "ScrollBar orientation set",
        );
        check(
            set_prop(app, scroll_id, "large-change", "20").is_ok(),
            "ScrollBar large-change set",
        );

        // Scale / TrackBar (§2.9).
        let scale_id = add!("GtkScale").unwrap();
        p2.push(scale_id);
        check(
            set_prop(app, scale_id, "minimum", "10").is_ok(),
            "Scale minimum set",
        );
        check(
            set_prop(app, scale_id, "maximum", "90").is_ok(),
            "Scale maximum set",
        );
        check(wmin(scale_id) == 10.0, "Scale minimum live");
        check(wmax(scale_id) == 90.0, "Scale maximum live");
        check(
            set_prop(app, scale_id, "value", "42").is_ok(),
            "Scale value set",
        );
        check(wval(scale_id) == 42.0, "Scale value live");
        check(
            set_prop(app, scale_id, "tick-marks", "3").is_ok(),
            "Scale tick-marks set",
        );
        check(
            set_prop(app, scale_id, "frequency", "20").is_ok(),
            "Scale frequency set",
        );
        check(
            set_prop(app, scale_id, "page-step", "5").is_ok(),
            "Scale page-step set",
        );
        check(
            mprop(scale_id, "page-step").as_deref() == Some("5"),
            "Scale page-step stored",
        );

        // Text (§2.10).
        let text_id = add!("GtkTextView").unwrap();
        p2.push(text_id);
        check(
            set_prop(app, text_id, "text", "Hello").is_ok(),
            "Text text set",
        );
        check(wtext(text_id) == "Hello", "Text text live");
        check(
            set_prop(app, text_id, "max-length", "10").is_ok(),
            "Text max-length set",
        );
        check(
            set_prop(app, text_id, "want-tabs", "false").is_ok(),
            "Text want-tabs set",
        );

        // Memo (§2.10).
        let memo_id = add!("TMemo").unwrap();
        p2.push(memo_id);
        check(
            set_prop(app, memo_id, "text", "Memo text").is_ok(),
            "Memo text set",
        );
        check(wtext(memo_id) == "Memo text", "Memo text live");
        check(
            set_prop(app, memo_id, "cursor-visible", "false").is_ok(),
            "Memo cursor-visible set",
        );
        check(
            set_prop(app, memo_id, "scroll-bars", "1").is_ok(),
            "Memo scroll-bars set",
        );

        // CheckListBox (Flag 8): per-item checked state.
        let clb_id = add!("TCheckListBox").unwrap();
        p2.push(clb_id);
        check(
            set_prop(app, clb_id, "items", "Red|Green|Blue").is_ok(),
            "CheckListBox items set",
        );
        check(witems(clb_id).len() == 3, "CheckListBox items live");
        check(
            set_prop(app, clb_id, "checked-items", "0,2").is_ok(),
            "CheckListBox checked-items set",
        );
        check(
            mprop(clb_id, "checked-items").as_deref() == Some("0,2"),
            "CheckListBox checked-items stored",
        );
        check(
            set_prop(app, clb_id, "item-index", "1").is_ok(),
            "CheckListBox item-index set",
        );
        check(wsel(clb_id) == Some(1), "CheckListBox selection live");

        // Events (Flag 10): Lazarus names, stub + connection in output.
        {
            let mut a = app.borrow_mut();
            if let Some(i) = a.find_index(btn_id) {
                check(
                    set_widget_signal(&mut a.items[i].model, "clicked", true),
                    "Button clicked signal set",
                );
                check(
                    set_widget_signal(&mut a.items[i].model, "button-press", true),
                    "Button button-press signal set",
                );
            } else {
                check(false, "Button still present for event test");
            }
        }
        let tmp2 = std::env::temp_dir()
            .join(format!("lightgui-designer-selftest-p2-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp2);
        {
            let (project, widgets) = {
                let a = app.borrow();
                (a.project.clone(), a.model_widgets())
            };
            let mut project = project;
            project.widgets = widgets;
            let gen_dir = tmp2.join("gen");
            let res = lightgui_gen::generate_project(&project, &project.widgets, &gen_dir);
            check(res.ok, &format!("Phase 2 generate ok ({})", res.error));
            match std::fs::read_to_string(gen_dir.join("main.cpp")) {
                Ok(main) => {
                    for want in [
                        "set_kind(1)",
                        "set_checked_items(\"0,2\")",
                        "set_group(&radio_group_3)",
                        "set_orientation_vertical(true)",
                        "set_marks({10.0, 30.0, 50.0, 70.0, 90.0})",
                        "set_value_checked(\"yes\")",
                        "add_item(\"Red\")",
                        "set_drop_down_count(5)",
                        "on_GtkButton_001_clicked",
                        "GtkButton_001.w.on_click",
                        "GtkButton_001.on_mouse_down",
                    ] {
                        check(main.contains(want), &format!("generated main.cpp has {want}"));
                    }
                }
                Err(e) => check(false, &format!("read generated main.cpp: {e}")),
            }
        }

        // Leave the canvas as the later checks expect it: one Button.
        for id in p2 {
            delete_item(app, id);
        }
        check(app.borrow().items.len() == 1, "canvas back to 1 widget (Phase 2)");
    }

    // Phase 3 (§2.11–§2.22 + Flag 9 inventory): containers and the
    // remaining families — one widget of each type, live-apply through
    // the same set_prop the Inspector uses, then generator emission of
    // the new setters and the window-level project fields.
    {
        let mprop = |id: u64, name: &str| -> Option<String> {
            let a = app.borrow();
            a.find_index(id)
                .and_then(|i| a.items[i].model.props.get(name).cloned())
        };
        let wval = |id: u64| -> f64 {
            let a = app.borrow();
            a.find_index(id).map(|i| a.items[i].wdg.value()).unwrap_or(-1.0)
        };
        let wmin = |id: u64| -> f64 {
            let a = app.borrow();
            a.find_index(id).map(|i| a.items[i].wdg.min()).unwrap_or(-1.0)
        };
        let wmax = |id: u64| -> f64 {
            let a = app.borrow();
            a.find_index(id).map(|i| a.items[i].wdg.max()).unwrap_or(-1.0)
        };
        macro_rules! add3 {
            ($what:expr) => {{
                let id = add_widget(app, $what);
                check(id.is_some(), &format!("add {} (Phase 3)", $what));
                id
            }};
        }
        let mut p3: Vec<u64> = Vec::new();

        // Frame / GroupBox / Panel (§2.11).
        let frame_id = add3!("GtkFrame").unwrap();
        p3.push(frame_id);
        check(set_prop(app, frame_id, "label-xalign", "0.5").is_ok(), "Frame label-xalign set");
        check(mprop(frame_id, "label-xalign").as_deref() == Some("0.5"), "Frame label-xalign stored");
        check(set_prop(app, frame_id, "inset", "12").is_ok(), "Frame inset set");
        check(mprop(frame_id, "inset").as_deref() == Some("12"), "Frame inset stored");

        // Image (§2.12).
        let image_id = add3!("GtkImage").unwrap();
        p3.push(image_id);
        check(set_prop(app, image_id, "stretch", "true").is_ok(), "Image stretch set");
        check(mprop(image_id, "stretch").as_deref() == Some("true"), "Image stretch stored");
        check(set_prop(app, image_id, "pixel-size", "64").is_ok(), "Image pixel-size set");
        check(mprop(image_id, "pixel-size").as_deref() == Some("64"), "Image pixel-size stored");

        // ProgressBar (§2.13).
        let pb_id = add3!("GtkProgressBar").unwrap();
        p3.push(pb_id);
        check(set_prop(app, pb_id, "minimum", "10").is_ok(), "ProgressBar minimum set");
        check(set_prop(app, pb_id, "maximum", "100").is_ok(), "ProgressBar maximum set");
        check(set_prop(app, pb_id, "position", "60").is_ok(), "ProgressBar position set");
        check(wmin(pb_id) == 10.0, "ProgressBar minimum live");
        check(wmax(pb_id) == 100.0, "ProgressBar maximum live");
        check(wval(pb_id) == 60.0, "ProgressBar position live");
        check(set_prop(app, pb_id, "pulsing", "true").is_ok(), "ProgressBar pulsing set");
        check(mprop(pb_id, "pulsing").as_deref() == Some("true"), "ProgressBar pulsing stored");

        // SpinEdit (§2.14).
        let spin_id = add3!("GtkSpinButton").unwrap();
        p3.push(spin_id);
        check(set_prop(app, spin_id, "editor-enabled", "false").is_ok(), "SpinEdit editor-enabled set");
        check(mprop(spin_id, "editor-enabled").as_deref() == Some("false"), "SpinEdit editor-enabled stored");

        // Calendar / DateTimePicker (§2.15).
        let cal_id = add3!("GtkCalendar").unwrap();
        p3.push(cal_id);
        check(set_prop(app, cal_id, "date", "2026-11-30").is_ok(), "Calendar date set");
        check(mprop(cal_id, "date").as_deref() == Some("2026-11-30"), "Calendar date stored");
        check(set_prop(app, cal_id, "show-week-numbers", "true").is_ok(), "Calendar show-week-numbers set");
        check(mprop(cal_id, "show-week-numbers").as_deref() == Some("true"), "Calendar show-week-numbers stored");

        // Colour picker (§2.16).
        let col_id = add3!("GtkColorButton").unwrap();
        p3.push(col_id);
        check(set_prop(app, col_id, "style", "2").is_ok(), "ColorBox style set");
        check(mprop(col_id, "style").as_deref() == Some("2"), "ColorBox style stored");
        check(set_prop(app, col_id, "default-color", "#112233").is_ok(), "ColorBox default-color set");

        // ListView / TreeView (§2.17).
        let lv_id = add3!("GtkListView").unwrap();
        p3.push(lv_id);
        check(set_prop(app, lv_id, "view-style", "1").is_ok(), "ListView view-style set");
        check(mprop(lv_id, "view-style").as_deref() == Some("1"), "ListView view-style stored");
        check(set_prop(app, lv_id, "sort-type", "2").is_ok(), "ListView sort-type set");
        check(mprop(lv_id, "sort-type").as_deref() == Some("2"), "ListView sort-type stored");
        let tv_id = add3!("GtkTreeView").unwrap();
        p3.push(tv_id);
        check(set_prop(app, tv_id, "indent", "24").is_ok(), "TreeView indent set");
        check(mprop(tv_id, "indent").as_deref() == Some("24"), "TreeView indent stored");
        check(set_prop(app, tv_id, "show-root", "false").is_ok(), "TreeView show-root set");
        check(mprop(tv_id, "show-root").as_deref() == Some("false"), "TreeView show-root stored");

        // Notebook (§2.18).
        let nb_id = add3!("GtkNotebook").unwrap();
        p3.push(nb_id);
        check(set_prop(app, nb_id, "tab-position", "1").is_ok(), "Notebook tab-position set");
        check(mprop(nb_id, "tab-position").as_deref() == Some("1"), "Notebook tab-position stored");
        check(set_prop(app, nb_id, "tab-width", "80").is_ok(), "Notebook tab-width set");
        check(mprop(nb_id, "tab-width").as_deref() == Some("80"), "Notebook tab-width stored");

        // ToggleButton / SpeedButton (§2.21).
        let tog_id = add3!("GtkToggleButton").unwrap();
        p3.push(tog_id);
        check(set_prop(app, tog_id, "group-index", "3").is_ok(), "ToggleButton group-index set");
        check(mprop(tog_id, "group-index").as_deref() == Some("3"), "ToggleButton group-index stored");
        check(set_prop(app, tog_id, "flat", "true").is_ok(), "ToggleButton flat set");
        check(mprop(tog_id, "flat").as_deref() == Some("true"), "ToggleButton flat stored");

        // Splitter (§2.19).
        let paned_id = add3!("GtkPaned").unwrap();
        p3.push(paned_id);
        check(set_prop(app, paned_id, "position", "150").is_ok(), "Splitter position set");
        check(mprop(paned_id, "position").as_deref() == Some("150"), "Splitter position stored");
        check(set_prop(app, paned_id, "min-size", "60").is_ok(), "Splitter min-size set");
        check(mprop(paned_id, "min-size").as_deref() == Some("60"), "Splitter min-size stored");

        // StatusBar (§2.19).
        let sb_id = add3!("GtkStatusbar").unwrap();
        p3.push(sb_id);
        check(set_prop(app, sb_id, "panels", "One|Two").is_ok(), "StatusBar panels set");
        check(mprop(sb_id, "panels").as_deref() == Some("One|Two"), "StatusBar panels stored");
        check(set_prop(app, sb_id, "size-grip", "false").is_ok(), "StatusBar size-grip set");
        check(mprop(sb_id, "size-grip").as_deref() == Some("false"), "StatusBar size-grip stored");

        // ToolBar (§2.19).
        let tb_id = add3!("GtkToolbar").unwrap();
        p3.push(tb_id);
        check(set_prop(app, tb_id, "show-captions", "false").is_ok(), "ToolBar show-captions set");
        check(mprop(tb_id, "show-captions").as_deref() == Some("false"), "ToolBar show-captions stored");
        check(set_prop(app, tb_id, "button-width", "48").is_ok(), "ToolBar button-width set");
        check(mprop(tb_id, "button-width").as_deref() == Some("48"), "ToolBar button-width stored");

        // MenuBar (§2.19).
        let mb_id = add3!("GtkMenuBar").unwrap();
        p3.push(mb_id);
        check(set_prop(app, mb_id, "menus", "File|Edit").is_ok(), "MenuBar menus set");
        check(mprop(mb_id, "menus").as_deref() == Some("File|Edit"), "MenuBar menus stored");

        // Shape (§2.19).
        let shape_id = add3!("TShape").unwrap();
        p3.push(shape_id);
        check(set_prop(app, shape_id, "shape", "6").is_ok(), "Shape shape set");
        check(mprop(shape_id, "shape").as_deref() == Some("6"), "Shape shape stored");
        check(set_prop(app, shape_id, "fill-color", "#336699").is_ok(), "Shape fill-color set");
        check(set_prop(app, shape_id, "pen-width", "3").is_ok(), "Shape pen-width set");
        check(mprop(shape_id, "pen-width").as_deref() == Some("3"), "Shape pen-width stored");

        // StringGrid / Spreadsheet (§2.19).
        let grid_id = add3!("XSpreadsheet").unwrap();
        p3.push(grid_id);
        check(set_prop(app, grid_id, "columns", "2").is_ok(), "Spreadsheet columns set");
        check(set_prop(app, grid_id, "rows", "3").is_ok(), "Spreadsheet rows set");
        check(set_prop(app, grid_id, "grid-line-width", "2").is_ok(), "Spreadsheet grid-line-width set");
        check(mprop(grid_id, "grid-line-width").as_deref() == Some("2"), "Spreadsheet grid-line-width stored");

        // Window-level project fields (§2.20).
        {
            let mut a = app.borrow_mut();
            a.project.border_style = 1;
            a.project.position = 1;
            a.project.window_state = 3;
        }
        let tmp3 = std::env::temp_dir()
            .join(format!("lightgui-designer-selftest-p3-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp3);
        {
            let (project, widgets) = {
                let a = app.borrow();
                (a.project.clone(), a.model_widgets())
            };
            let mut project = project;
            project.widgets = widgets;
            let gen_dir = tmp3.join("gen");
            let res = lightgui_gen::generate_project(&project, &project.widgets, &gen_dir);
            check(res.ok, &format!("Phase 3 generate ok ({})", res.error));
            match std::fs::read_to_string(gen_dir.join("main.cpp")) {
                Ok(main) => {
                    for want in [
                        "set_label_xalign(0.5)",
                        "set_min(10",
                        "set_position(60",
                        "set_date(2026, 11, 30)",
                        "set_shape(6)",
                        "set_fill_color(Srgb{51, 102, 153})",
                        "set_size(2, 3)",
                        "set_grid_line_width(2)",
                        "set_view_style(1)",
                        "set_sort_type(2)",
                        "set_indent(24)",
                        "set_tab_position(1)",
                        "set_tab_width(80)",
                        "set_group_index(3)",
                        "set_min_size(60)",
                        "set_size_grip(false)",
                        "set_show_captions(false)",
                        "set_button_width(48)",
                        "set_items({\"File\", \"Edit\"})",
                        "win_x, win_y",
                        "override_redirect",
                        "_NET_WM_STATE_FULLSCREEN",
                    ] {
                        check(main.contains(want), &format!("generated main.cpp has {want}"));
                    }
                }
                Err(e) => check(false, &format!("read generated main.cpp: {e}")),
            }
        }
        {
            let mut a = app.borrow_mut();
            a.project.border_style = 0;
            a.project.position = 0;
            a.project.window_state = 0;
        }

        // Leave the canvas as the later checks expect it: one Button.
        for id in p3 {
            delete_item(app, id);
        }
        check(app.borrow().items.len() == 1, "canvas back to 1 widget (Phase 3)");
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
