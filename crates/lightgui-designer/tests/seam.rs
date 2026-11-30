//! Seam test: XFrame layout file -> .fdj -> real LightGUI load +
//! codegen. Rust port of `widgets/tests/test_layout_to_lightgui.py`
//! (lightgui eb0b5fc), steps 1–3; step 4 (CMake-build the generated
//! project) runs when `LIGHTGUI_SEAM_CMAKE_BUILD=1` is set, step 5
//! (launch the generated app under X) is not run here — the designer
//! binary's own Xvfb check covers live windows.
//!
//! XFrame-only now: the layout name IS the .fdj widget type, so every
//! registry name maps (identity) and only names outside the registry
//! are reported unmapped. No display is needed for the default run.

use lightgui_core::{load_from_str, save_to_string};
use lightgui_designer::palette::registry_names;
use lightgui_designer::seam::{convert, mapping_len, parse_layout};

fn all_widgets_layout() -> String {
    let names = registry_names();
    assert_eq!(names.len(), 547, "registry holds 547 widgets");
    let mut text = String::new();
    for (i, n) in names.iter().enumerate() {
        text.push_str(&format!(
            "{n} {} {} 120 40\n",
            (i % 10) * 130,
            (i / 10) * 90
        ));
    }
    // Plus a comment, a blank line, and one malformed line (must warn,
    // not die) — as in the Python test.
    text.push_str("# comment line\n\nGtkButton broken\n");
    text
}

#[test]
fn seam_convert_all_widgets() {
    let layout = all_widgets_layout();
    let (entries, errors) = parse_layout(&layout);
    assert_eq!(entries.len(), 547, "all 547 registry names parse");
    assert_eq!(errors.len(), 1, "the malformed line warns once: {errors:?}");

    let res = convert(&entries, "XFrameLayout", "XFrame Layout");
    assert_eq!(mapping_len(), 547, "identity mapping covers 547");
    assert_eq!(
        res.mapped.len(),
        547,
        "every registry name maps (identity)"
    );
    assert!(res.unmapped.is_empty(), "nothing unmapped");
    assert!(res.approx.is_empty(), "no approximations in identity mapping");
    assert_eq!(
        res.project.widgets.len(),
        547,
        "one designer widget per mapped entry"
    );

    // Every widget type is a real registry (XFrame class) name, and
    // names are unique.
    let registry: std::collections::HashSet<String> = registry_names().into_iter().collect();
    let mut seen = std::collections::HashSet::new();
    for w in &res.project.widgets {
        assert!(
            registry.contains(&w.widget_type),
            "widget {} has unknown XFrame type {}",
            w.name,
            w.widget_type
        );
        assert!(
            seen.insert(w.name.clone()),
            "duplicate widget name {}",
            w.name
        );
    }

    // Geometry preserved: find the GtkButton entry (first layout line
    // for that name) and compare against its layout position.
    let names = registry_names();
    let i = names.iter().position(|n| n == "GtkButton").unwrap();
    let btn = res
        .project
        .widgets
        .iter()
        .find(|w| w.props.get("label").map(String::as_str) == Some("GtkButton"))
        .expect("one GtkButton widget");
    assert_eq!(
        (btn.x, btn.y, btn.width, btn.height),
        ((i % 10) as i32 * 130, (i / 10) as i32 * 90, 120, 40),
        "GtkButton geometry preserved"
    );

    // The .fdj round-trips through the real project_io.
    let fdj = save_to_string(&res.project);
    let back = load_from_str(&fdj, "<seam>").expect(".fdj loads");
    assert_eq!(back.widgets.len(), res.project.widgets.len());
    assert_eq!(back.title, "XFrame Layout");
    assert_eq!(back.class_name, "XFrameLayout");

    // Real load + generate with lightgui-gen.
    let tmp = std::env::temp_dir().join(format!("lightgui-designer-seam-{}", std::process::id()));
    let gen_dir = tmp.join("generated");
    let _ = std::fs::create_dir_all(&gen_dir);
    let gen = lightgui_gen::generate_project(&back, &back.widgets, &gen_dir);
    assert!(gen.ok, "generate ok: {}", gen.error);
    assert!(!gen.files.is_empty(), "generate writes files");
    assert!(
        gen_dir.join("CMakeLists.txt").exists(),
        "no CMakeLists.txt generated"
    );
    assert!(gen_dir.join("Makefile").exists(), "no Makefile generated");

    // Step 4 (opt-in): CMake-build the generated project.
    if std::env::var_os("LIGHTGUI_SEAM_CMAKE_BUILD").is_some() {
        let build_dir = gen_dir.join("build");
        let status = std::process::Command::new("cmake")
            .args([
                "-S",
                gen_dir.to_str().unwrap(),
                "-B",
                build_dir.to_str().unwrap(),
            ])
            .status()
            .expect("cmake configure runs");
        assert!(
            status.success(),
            "cmake configure of generated project failed"
        );
        let status = std::process::Command::new("cmake")
            .args(["--build", build_dir.to_str().unwrap(), "-j4"])
            .status()
            .expect("cmake build runs");
        assert!(status.success(), "cmake build of generated project failed");
        assert!(
            build_dir.join("app").exists(),
            "generated app binary missing"
        );
    }
}

#[test]
fn seam_parse_errors_do_not_abort() {
    let (entries, errors) = parse_layout("GtkButton 10 20 30 40\nBadLine\nNope x y w h\n\n# c\n");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].name, "GtkButton");
    assert_eq!(errors.len(), 2);
    let res = convert(&entries, "X", "X");
    assert_eq!(res.mapped.len(), 1);
    assert!(res.unmapped.is_empty());
}

#[test]
fn seam_unmapped_are_reported_not_forced() {
    // NotAWidget is outside the registry: reported, never forced.
    // (IndRSI maps now — identity mapping covers every registry name.)
    let (entries, _) = parse_layout("NotAWidget 0 0 120 40\nGtkButton 0 50 120 30\n");
    let res = convert(&entries, "X", "X");
    assert_eq!(res.mapped, vec!["GtkButton".to_string()]);
    assert_eq!(res.unmapped, vec!["NotAWidget".to_string()]);
    assert_eq!(res.project.widgets.len(), 1);
}

#[test]
fn seam_empty_layout_maps_nothing() {
    let (entries, _) = parse_layout("# only a comment\n\n");
    let res = convert(&entries, "X", "X");
    assert!(res.mapped.is_empty());
    assert!(res.project.widgets.is_empty());
}
