//! Palette --selftest under Xvfb on display :93 (kept clear of the
//! demo :98, layout :92 and runner :91 tests).
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

fn palette_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_xframe-palette"))
}

fn start_xvfb(display: &str) -> Option<Child> {
    // A SIGKILLed Xvfb leaves its socket behind; a stale socket makes
    // the wait below return at once and the X client then fails to
    // connect. Remove it when no server for this display is alive.
    let sock_path = format!("/tmp/.X11-unix/X{}", display.trim_start_matches(':'));
    let server_running = Command::new("pgrep")
        .args(["-f", &format!("Xvfb {}", display)])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !server_running && PathBuf::from(&sock_path).exists() {
        let _ = std::fs::remove_file(&sock_path);
    }
    let child = Command::new("Xvfb")
        .args([display, "-screen", "0", "1280x1024x24"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let sock = format!("/tmp/.X11-unix/X{}", display.trim_start_matches(':'));
    let t0 = Instant::now();
    while !PathBuf::from(&sock).exists() {
        if t0.elapsed() > Duration::from_secs(10) {
            return None;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Some(child)
}

#[test]
fn palette_selftest_selects_all_562() {
    let mut xvfb = match start_xvfb(":93") {
        Some(c) => c,
        None => {
            eprintln!("Xvfb unavailable; skipping X test");
            return;
        }
    };
    let sel = std::env::temp_dir().join("xframe-palette-selftest-selection.txt");
    let _ = std::fs::remove_file(&sel);
    let out = Command::new(palette_bin())
        .arg("--selftest")
        .env("DISPLAY", ":93")
        .env("LIGHTGUI_SELECTION", &sel)
        .output()
        .expect("run palette --selftest");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let _ = xvfb.kill();
    let _ = xvfb.wait();
    assert!(
        out.status.success(),
        "palette selftest failed: {}",
        stdout.lines().rev().take(5).collect::<Vec<_>>().join("\n")
    );
    assert!(
        stdout.contains("SELFTEST 562/562 selections OK"),
        "last lines: {}",
        stdout.lines().rev().take(3).collect::<Vec<_>>().join("\n")
    );
    // The selection file must hold the last widget (index 561).
    let sel_text = std::fs::read_to_string(&sel).expect("selection file");
    assert!(sel_text.contains("561"), "selection file: {}", sel_text);
    let _ = std::fs::remove_file(&sel);
}
