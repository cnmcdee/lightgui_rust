//! Byte-identity fixture test for the generator.
//!
//! Ports `tests/gen_matrix.cpp` from lightgui (f2effa0): builds the same
//! 16 designs through the Rust generator and diffs every emitted file
//! byte-for-byte against the C++ generator's output in `tests/fixtures/`
//! (regenerated from the C++ `gen_matrix` harness into /tmp and copied
//! here — the 4 generated files per case: `main.cpp`, `CMakeLists.txt`,
//! `Makefile`, `README.md`).
//!
//! The StockChart cases embed absolute CSV paths (recorded in `main.cpp`
//! as `//   data-file: "..."` / `//   compare-files: "..."` NOTE lines).
//! Those paths are read back out of the expected fixture file and fed in
//! as the input props, so the comparison is independent of where the C++
//! fixtures were generated.

use lightgui_core::cnum::fmt_g;
use lightgui_core::{
    common_props, find_prop, find_type, props_for, Project, PropKind, Widget, KTYPES,
};
use lightgui_gen::generate_project;
use std::path::{Path, PathBuf};

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
}

/// Mirror of `mk()` in gen_matrix.cpp: default size + default props.
fn mk(type_: &str, name: &str, x: i32, y: i32) -> Widget {
    let mut w = Widget::new(name, type_, x, y);
    if let Some(t) = find_type(type_) {
        w.width = t.def_width;
        w.height = t.def_height;
    }
    for d in props_for(type_) {
        if !d.def.is_empty() {
            w.props.insert(d.name.to_string(), d.def.to_string());
        }
    }
    for d in common_props() {
        if !d.def.is_empty() {
            w.props.insert(d.name.to_string(), d.def.to_string());
        }
    }
    if find_prop(type_, "label").is_some() {
        w.props.insert("label".to_string(), name.to_string());
    }
    w
}

/// Extract the quoted value of a `//   <key>: "..."` NOTE line from an
/// expected fixture `main.cpp` (StockChart data-file / compare-files).
fn extract_note_arg(text: &str, key: &str) -> String {
    let pat = format!("//   {key}: \"");
    let start = text
        .find(&pat)
        .unwrap_or_else(|| panic!("{key} not in fixture"));
    let rest = &text[start + pat.len()..];
    let end = rest.find('"').unwrap();
    rest[..end].to_string()
}

fn build_cases() -> Vec<(String, Project)> {
    let mut cases: Vec<(String, Project)> = Vec::new();

    // 1. Empty design.
    cases.push(("01_empty".to_string(), Project::default()));

    // 2. One of every widget type, default properties.
    {
        let mut p = Project::default();
        for (i, t) in KTYPES.iter().enumerate() {
            let name = format!("{}_001", t.key);
            p.widgets.push(mk(
                t.key,
                &name,
                10 + (i % 4) as i32 * 190,
                10 + (i / 4) as i32 * 130,
            ));
        }
        cases.push(("02_all_types".to_string(), p));
    }

    // 3. Every property of every type set to a non-default test value.
    {
        let mut p = Project::default();
        for (i, t) in KTYPES.iter().enumerate() {
            let mut w = mk(
                t.key,
                &format!("{}_001", t.key),
                10 + (i % 4) as i32 * 190,
                10 + (i / 4) as i32 * 130,
            );
            let mut defs: Vec<&lightgui_core::PropDef> = props_for(t.key).iter().collect();
            defs.extend(common_props().iter());
            for d in defs {
                let v = match d.kind {
                    PropKind::Str => "Test value".to_string(),
                    PropKind::Bool => {
                        if d.def == "true" {
                            "false".to_string()
                        } else {
                            "true".to_string()
                        }
                    }
                    PropKind::Int => d.def.to_string(),
                    PropKind::Double => {
                        // 42.5, clamped into the property's valid range.
                        let mut v = 42.5f64;
                        if d.hi > d.lo {
                            if v < d.lo {
                                v = d.lo;
                            }
                            if v > d.hi {
                                v = d.hi;
                            }
                        }
                        fmt_g(v)
                    }
                    // Last value in the table (the values array is
                    // not 0-terminated; every table starts at 0).
                    PropKind::Enum => d
                        .enum_values
                        .and_then(|v| v.last())
                        .map(|v| v.to_string())
                        .unwrap_or_else(|| "0".to_string()),
                    PropKind::Color => "#336699".to_string(),
                };
                w.props.insert(d.name.to_string(), v);
            }
            if find_prop(t.key, "label").is_some() {
                w.props
                    .insert("label".to_string(), "Test value".to_string());
            }
            w.props
                .insert("background".to_string(), "#336699".to_string());
            w.props
                .insert("foreground".to_string(), "white".to_string());
            w.props.insert(
                "tooltip-text".to_string(),
                "tip with \"quotes\" and \\ slash".to_string(),
            );
            p.widgets.push(w);
        }
        cases.push(("03_all_props".to_string(), p));
    }

    // 4. Every enum property at every value.
    {
        let mut p = Project::default();
        let mut x = 10;
        let mut add = |p: &mut Project, type_: &str, name: String, prop: &str, val: &str| {
            let mut w = mk(type_, &name, x, 10);
            w.props.insert(prop.to_string(), val.to_string());
            p.widgets.push(w);
            x += 130;
        };
        for v in 0..=2 {
            add(
                &mut p,
                "Button",
                format!("Btn_relief_{v}"),
                "relief",
                &v.to_string(),
            );
        }
        for v in 0..=4 {
            add(
                &mut p,
                "Frame",
                format!("Frm_shadow_{v}"),
                "shadow-type",
                &v.to_string(),
            );
        }
        for v in 0..=3 {
            add(
                &mut p,
                "Listbox",
                format!("Lst_sel_{v}"),
                "selection-mode",
                &v.to_string(),
            );
        }
        for v in 0..=4 {
            add(
                &mut p,
                "Menubutton",
                format!("Mnu_dir_{v}"),
                "direction",
                &v.to_string(),
            );
        }
        for v in 0..=3 {
            add(
                &mut p,
                "Text",
                format!("Txt_wrap_{v}"),
                "wrap-mode",
                &v.to_string(),
            );
        }
        // Phase 2 enums: every value of every new enum prop.
        for v in 0..=9 {
            add(&mut p, "Button", format!("Btn_kind_{v}"), "kind", &v.to_string());
        }
        for v in 0..=3 {
            add(
                &mut p,
                "Button",
                format!("Btn_layout_{v}"),
                "layout",
                &v.to_string(),
            );
        }
        for v in 0..=2 {
            add(
                &mut p,
                "Entry",
                format!("Ent_align_{v}"),
                "alignment",
                &v.to_string(),
            );
        }
        for v in 0..=2 {
            add(
                &mut p,
                "Entry",
                format!("Ent_case_{v}"),
                "char-case",
                &v.to_string(),
            );
        }
        for v in 0..=1 {
            add(
                &mut p,
                "Checkbutton",
                format!("Chk_align_{v}"),
                "alignment",
                &v.to_string(),
            );
        }
        for v in 0..=2 {
            add(
                &mut p,
                "Combobox",
                format!("Cmb_style_{v}"),
                "style",
                &v.to_string(),
            );
        }
        for v in 0..=3 {
            add(
                &mut p,
                "Scale",
                format!("Scl_ticks_{v}"),
                "tick-marks",
                &v.to_string(),
            );
        }
        for v in 0..=1 {
            add(
                &mut p,
                "Scrollbar",
                format!("Scr_orient_{v}"),
                "orientation",
                &v.to_string(),
            );
        }
        for v in 0..=3 {
            add(
                &mut p,
                "Text",
                format!("Txt_scroll_{v}"),
                "scroll-bars",
                &v.to_string(),
            );
        }
        for v in 0..=3 {
            add(
                &mut p,
                "Memo",
                format!("Mem_scroll_{v}"),
                "scroll-bars",
                &v.to_string(),
            );
        }
        for v in 0..=3 {
            add(
                &mut p,
                "TrackBar",
                format!("Trk_ticks_{v}"),
                "tick-marks",
                &v.to_string(),
            );
        }
        // Phase 3 enums: every value of every new enum prop.
        for v in 0..=3 {
            add(
                &mut p,
                "ListView",
                format!("Lst_view_{v}"),
                "view-style",
                &v.to_string(),
            );
        }
        for v in 0..=2 {
            add(
                &mut p,
                "ListView",
                format!("Lst_sort_{v}"),
                "sort-type",
                &v.to_string(),
            );
        }
        for v in 0..=2 {
            add(
                &mut p,
                "TreeView",
                format!("Tre_sort_{v}"),
                "sort-type",
                &v.to_string(),
            );
        }
        for v in 0..=3 {
            add(
                &mut p,
                "Notebook",
                format!("Nbk_pos_{v}"),
                "tab-position",
                &v.to_string(),
            );
        }
        for v in 0..=1 {
            add(
                &mut p,
                "Splitter",
                format!("Spl_rs_{v}"),
                "resize-style",
                &v.to_string(),
            );
        }
        for v in 0..=3 {
            add(
                &mut p,
                "ColorBox",
                format!("Clr_style_{v}"),
                "style",
                &v.to_string(),
            );
        }
        for v in 0..=9 {
            add(
                &mut p,
                "Shape",
                format!("Shp_shape_{v}"),
                "shape",
                &v.to_string(),
            );
        }
        for v in 0..=3 {
            add(
                &mut p,
                "Toplevel",
                format!("Top_border_{v}"),
                "border-style",
                &v.to_string(),
            );
        }
        for v in 0..=4 {
            add(
                &mut p,
                "Toplevel",
                format!("Top_pos_{v}"),
                "position",
                &v.to_string(),
            );
        }
        for v in 0..=3 {
            add(
                &mut p,
                "Toplevel",
                format!("Top_state_{v}"),
                "window-state",
                &v.to_string(),
            );
        }
        cases.push(("04_enum_values".to_string(), p));
    }

    // 5. Menus: several menus, separators, spaces and symbols in labels,
    //    plus junk lines that must be ignored.
    {
        let mut p = Project {
            menubar: "File: New | Open | Save As | - | Quit\n\
                      Edit: Cut | Copy & Paste | Select All\n\
                      this line has no colon and is ignored\n\
                      : empty menu label ignored\n\
                      Help: About LightGUI\n"
                .to_string(),
            ..Project::default()
        };
        p.widgets.push(mk("Button", "Button_001", 10, 10));
        cases.push(("05_menus".to_string(), p));
    }

    // 6. Hostile strings: quotes, backslashes, newline, tab, UTF-8,
    //    format-specifier lookalikes.
    {
        let mut p = Project {
            title: "My \"Quoted\" \\ App\nSecond line".to_string(),
            background: "#102030".to_string(),
            ..Project::default()
        };
        let mut b = mk("Button", "Button_001", 10, 10);
        b.props.insert(
            "label".to_string(),
            "Click \"me\" \\ 100% %s %d".to_string(),
        );
        p.widgets.push(b);
        let mut l = mk("Label", "Label_001", 10, 60);
        l.props
            .insert("label".to_string(), "café — ☕\t tabbed".to_string());
        p.widgets.push(l);
        let mut e = mk("Entry", "Entry_001", 10, 110);
        e.props.insert("text".to_string(), "a\"b\\c\nd".to_string());
        e.props
            .insert("placeholder-text".to_string(), "type \"here\"".to_string());
        p.widgets.push(e);
        cases.push(("06_hostile_strings".to_string(), p));
    }

    // 7. Class-name sanitization: spaces/punctuation, leading digit,
    //    empty (falls back to MyWindow).
    {
        let mut p = Project {
            class_name: "my cool app!".to_string(),
            ..Project::default()
        };
        p.widgets.push(mk("Button", "Button_001", 10, 10));
        cases.push(("07_class_spaces".to_string(), p));
    }
    {
        let mut p = Project {
            class_name: "9lives".to_string(),
            ..Project::default()
        };
        p.widgets.push(mk("Label", "Label_001", 10, 10));
        cases.push(("08_class_digit".to_string(), p));
    }
    {
        let mut p = Project {
            class_name: String::new(),
            ..Project::default()
        };
        p.widgets.push(mk("Entry", "Entry_001", 10, 10));
        cases.push(("09_class_empty".to_string(), p));
    }

    // 8. Spreadsheet extremes + several toplevels.
    {
        let mut p = Project::default();
        let mut big = mk("Spreadsheet", "Spreadsheet_001", 10, 10);
        big.props.insert("rows".to_string(), "50".to_string());
        big.props.insert("columns".to_string(), "26".to_string());
        big.width = 900;
        big.height = 500;
        p.widgets.push(big);
        let mut tiny = mk("Spreadsheet", "Spreadsheet_002", 10, 520);
        tiny.props.insert("rows".to_string(), "1".to_string());
        tiny.props.insert("columns".to_string(), "1".to_string());
        p.widgets.push(tiny);
        for i in 1..=3 {
            let mut t = mk("Toplevel", &format!("Toplevel_00{i}"), 100 * i, 100 * i);
            t.props.insert("title".to_string(), format!("Window {i}"));
            t.props.insert(
                "resizable".to_string(),
                if i == 2 { "false" } else { "true" }.to_string(),
            );
            p.widgets.push(t);
        }
        cases.push(("10_spreadsheet_toplevels".to_string(), p));
    }

    // 9. Forty mixed widgets.
    {
        let mut p = Project::default();
        let types = [
            "Button",
            "Label",
            "Entry",
            "Checkbutton",
            "Frame",
            "Combobox",
            "Scale",
            "Text",
        ];
        for i in 0..40 {
            let type_ = types[i % 8];
            let name = format!("{}_{:03}", type_, i + 1);
            p.widgets.push(mk(
                type_,
                &name,
                10 + (i % 5) as i32 * 170,
                10 + (i / 5) as i32 * 70,
            ));
        }
        cases.push(("11_forty_widgets".to_string(), p));
    }

    // 10. Window variations: no background, huge size, tiny size.
    {
        let mut p = Project {
            win_width: 3840,
            win_height: 2160,
            ..Project::default()
        };
        p.widgets.push(mk("Label", "Label_001", 10, 10));
        cases.push(("12_window_huge".to_string(), p));
    }
    {
        let p = Project {
            win_width: 50,
            win_height: 50,
            background: "red".to_string(),
            ..Project::default()
        };
        cases.push(("13_window_tiny".to_string(), p));
    }

    // 11-13. StockChart cases: CSV paths come from the fixtures so the
    // generated NOTE lines match byte-for-byte.
    let fx = fixtures_dir();
    let csv14 = extract_note_arg(
        &std::fs::read_to_string(fx.join("14_stockchart/main.cpp")).unwrap(),
        "data-file",
    );
    {
        let mut p = Project::default();
        let mut chart = mk("StockChart", "StockChart_001", 10, 10);
        chart.width = 640;
        chart.height = 320;
        chart.props.insert("data-file".to_string(), csv14);
        p.widgets.push(chart);
        p.widgets.push(mk("Label", "Label_001", 10, 340));
        cases.push(("14_stockchart".to_string(), p));
    }
    let csv15 = extract_note_arg(
        &std::fs::read_to_string(fx.join("15_stockchart_indicators/main.cpp")).unwrap(),
        "data-file",
    );
    {
        let mut p = Project::default();
        let mut chart = mk("StockChart", "StockChart_001", 10, 10);
        chart.width = 900;
        chart.height = 500;
        chart.props.insert("data-file".to_string(), csv15);
        chart
            .props
            .insert("max-candles".to_string(), "400".to_string());
        chart.props.insert(
            "indicators".to_string(),
            "SMA(20), EMA(50), Bollinger Bands, RSI, MACD, Engulfing".to_string(),
        );
        p.widgets.push(chart);
        cases.push(("15_stockchart_indicators".to_string(), p));
    }
    let chart16 = std::fs::read_to_string(fx.join("16_stockchart_pro/main.cpp")).unwrap();
    let csv16 = extract_note_arg(&chart16, "data-file");
    let qqq16 = extract_note_arg(&chart16, "compare-files");
    {
        let mut p = Project {
            win_width: 1024,
            win_height: 768,
            ..Project::default()
        };
        let mut chart = mk("StockChart", "StockChart_001", 10, 10);
        chart.width = 1004;
        chart.height = 748;
        chart.props.insert("data-file".to_string(), csv16);
        chart
            .props
            .insert("max-candles".to_string(), "400".to_string());
        chart
            .props
            .insert("indicators".to_string(), "SMA(20), RSI".to_string());
        chart
            .props
            .insert("scale-mode".to_string(), "1".to_string());
        chart.props.insert("compare-files".to_string(), qqq16);
        chart.props.insert(
            "drawings".to_string(),
            "trend 790 676 1150 690 red; hline 688 blue; \
             fib 800 674 1000 692 purple; \
             text 830 691 orange Resistance zone; \
             rect 860 678 960 684 teal; \
             arrow 920 690 1090 680 magenta; \
             measure 840 677 1010 689 black"
                .to_string(),
        );
        p.widgets.push(chart);
        cases.push(("16_stockchart_pro".to_string(), p));
    }

    cases
}

fn compare_case(out_base: &Path, name: &str, project: &Project) {
    let fx_case = fixtures_dir().join(name);
    let out_case = out_base.join(name);
    let widgets = project.widgets.clone();
    let r = generate_project(project, &widgets, &out_case);
    assert!(r.ok, "case {name}: generation failed: {}", r.error);

    // Every fixture file must be reproduced byte-for-byte, and no extra
    // files may appear.
    let mut expected: Vec<String> = std::fs::read_dir(&fx_case)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    expected.sort();
    let mut got: Vec<String> = std::fs::read_dir(&out_case)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    got.sort();
    assert_eq!(got, expected, "case {name}: file set differs");

    for f in &expected {
        let want = std::fs::read(fx_case.join(f)).unwrap();
        let have = std::fs::read(out_case.join(f)).unwrap();
        assert_eq!(have, want, "case {name}: file {f} differs");
    }
}

/// Blank-lines guard: generated source must not have a blank line after
/// every line (double-spaced output). Clean output uses blank lines
/// only as section separators (measured ratio 0.01-0.06 across the 16
/// cases); double-spaced output scores ~1.0. Threshold 0.20.
/// The symptom was investigated Nov 29, 2026 and does not reproduce
/// in the current generator; this test pins the clean output.
fn blank_after_ratio(text: &str) -> f64 {
    let mut lines: Vec<&str> = text.split('\n').collect();
    if let Some(last) = lines.last() {
        if last.is_empty() {
            lines.pop();
        }
    }
    let mut content = 0usize;
    let mut blank_after = 0usize;
    for (i, line) in lines.iter().enumerate() {
        if !line.trim().is_empty() {
            content += 1;
            if i + 1 < lines.len() && lines[i + 1].trim().is_empty() {
                blank_after += 1;
            }
        }
    }
    if content == 0 {
        return 0.0;
    }
    blank_after as f64 / content as f64
}

#[test]
fn generated_source_has_no_blank_lines() {
    let out_base = std::env::temp_dir().join("lightgui-gen-blank-guard");
    let _ = std::fs::remove_dir_all(&out_base);
    std::fs::create_dir_all(&out_base).unwrap();
    let cases = build_cases();
    assert_eq!(cases.len(), 16);
    for (name, project) in &cases {
        let out_case = out_base.join(name);
        let widgets = project.widgets.clone();
        let r = generate_project(project, &widgets, &out_case);
        assert!(r.ok, "case {name}: generation failed: {}", r.error);
        let main_cpp = std::fs::read_to_string(out_case.join("main.cpp"))
            .unwrap_or_else(|_| panic!("case {name}: no main.cpp"));
        let ratio = blank_after_ratio(&main_cpp);
        assert!(
            ratio < 0.20,
            "case {name}: main.cpp blank-after-content ratio {ratio:.2} (>= 0.20)"
        );
    }
}

#[test]
fn generator_matches_cpp_fixtures() {
    let out_base = std::env::temp_dir().join("lightgui-gen-fixture-test");
    let _ = std::fs::remove_dir_all(&out_base);
    std::fs::create_dir_all(&out_base).unwrap();
    let cases = build_cases();
    assert_eq!(cases.len(), 16);
    for (name, project) in &cases {
        compare_case(&out_base, name, project);
    }
}
