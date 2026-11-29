//! `.fdj` round-trip tests against files written by the C++ saver.
//!
//! Fixtures in `fixtures/` were produced on hot_newyork by a small C++
//! program linking the real `src/project_io.cpp` (lightgui eb0b5fc):
//! `empty.fdj` (defaults), `hostile.fdj` (quotes, backslashes, newlines,
//! tabs, UTF-8, empty prop value, signals), `control.fdj` (control
//! bytes incl. \x01 \x08 \x0c \x1f). The Rust loader must read them into
//! the expected projects, and the Rust saver must reproduce them
//! byte-for-byte.

use lightgui_core::{load_from_str, load_project_file, save_to_string, Project, Widget};
use std::path::PathBuf;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
}

fn read_fixture(name: &str) -> String {
    std::fs::read_to_string(fixtures().join(name)).unwrap()
}

#[test]
fn empty_fixture_round_trips() {
    let text = read_fixture("empty.fdj");
    let p = load_project_file(&fixtures().join("empty.fdj")).unwrap();
    assert_eq!(p, Project::default());
    assert_eq!(save_to_string(&p), text);
}

#[test]
fn hostile_fixture_round_trips() {
    let text = read_fixture("hostile.fdj");
    let p = load_project_file(&fixtures().join("hostile.fdj")).unwrap();
    let mut want = Project {
        title: "My \"Quoted\" \\ App\nSecond line".to_string(),
        class_name: "my cool app!".to_string(),
        win_width: 1024,
        win_height: 768,
        background: "#102030".to_string(),
        menubar: "File: New | Open | - | Quit\nHelp: About".to_string(),
        ..Project::default()
    };
    let mut b = Widget::new("Button_001", "Button", 10, 10);
    b.props
        .insert("label".into(), "Click \"me\" \\ 100% %s %d".into());
    b.props.insert("background".into(), "#336699".into());
    b.props.insert(
        "tooltip-text".into(),
        "tip with \"quotes\" and \\ slash".into(),
    );
    b.signals = vec!["clicked".to_string()];
    want.widgets.push(b);
    let mut l = Widget::new("Label_001", "Label", 10, 60);
    l.width = 100;
    l.height = 24;
    l.props.insert("label".into(), "café — ☕\t tabbed".into());
    l.props.insert("xalign".into(), "0.25".into());
    l.props.insert("empty-prop".into(), "".into());
    want.widgets.push(l);
    let mut e = Widget::new("Entry_001", "Entry", 10, 110);
    e.width = 160;
    e.height = 28;
    e.props.insert("text".into(), "a\"b\\c\nd".into());
    e.props
        .insert("placeholder-text".into(), "type \"here\"".into());
    e.signals = vec!["changed".to_string(), "activate".to_string()];
    want.widgets.push(e);
    assert_eq!(p, want);
    assert_eq!(save_to_string(&p), text);
}

#[test]
fn control_fixture_round_trips() {
    let text = read_fixture("control.fdj");
    let p = load_project_file(&fixtures().join("control.fdj")).unwrap();
    let mut want = Project {
        title: "ctrl\u{1}\u{8}\u{c}\u{1f}".to_string(),
        ..Project::default()
    };
    let mut w = Widget::new("Canvas_001", "Canvas", 0, 0);
    w.width = 200;
    w.height = 140;
    want.widgets.push(w);
    assert_eq!(p, want);
    assert_eq!(save_to_string(&p), text);
}

#[test]
fn save_then_load_is_identity() {
    // A project built in Rust survives a save/load cycle unchanged,
    // including a widget with no props/signals and odd geometry.
    let mut p = Project {
        background: "red".to_string(),
        ..Project::default()
    };
    let w = Widget::new("Scale_001", "Scale", -5, 7);
    p.widgets.push(w);
    let dir = std::env::temp_dir().join("lightgui-core-test");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("roundtrip.fdj");
    lightgui_core::save_project_file(&path, &p).unwrap();
    let back = load_project_file(&path).unwrap();
    assert_eq!(back, p);
    // And the saved text loads through the string entry point too.
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(load_from_str(&text, "roundtrip.fdj").unwrap(), p);
}

#[test]
fn load_errors() {
    assert!(load_project_file(&fixtures().join("does-not-exist.fdj")).is_err());
    assert!(load_from_str("{\"format\":\"x\",\"version\":1}", "f").is_err());
    assert!(load_from_str("{\"format\":\"lightgui\",\"version\":99}", "f").is_err());
}
