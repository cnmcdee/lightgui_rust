//! Layout script-mode test under Xvfb on display :92 (kept clear of
//! the demo :98, palette :93 and runner :91 tests). Exercises the
//! full script command set, including PLACE_ALL (547 stubs) and the
//! GtkInvisible BLANK-EXPECTED CHECKDRAW path.
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

fn layout_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_xframe-layout"))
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
fn layout_script_full_command_set() {
    let mut xvfb = match start_xvfb(":92") {
        Some(c) => c,
        None => {
            eprintln!("Xvfb unavailable; skipping X test");
            return;
        }
    };
    let dir = std::env::temp_dir().join("xframe-layout-test");
    let _ = std::fs::create_dir_all(&dir);
    let script = dir.join("cmds.txt");
    let log = dir.join("out.log");
    let saved = dir.join("saved.txt");
    let state = dir.join("layout-state.txt");
    let _ = std::fs::remove_file(&log);
    std::fs::write(
        &script,
        format!(
            "# layout script test\nPLACE GtkButton 40 40 340 200\nPLACE GtkInvisible 11 11 10 10\nCHECKDRAW 1\nCHECKDRAW 2\nMOVE 1 10 5\nRESIZE 1 400 220\nSELECT 1\nDBLCLICK 1\nHANDLE se 20 10\nSAVE {}\nDELETE 2\nLOAD {}\nCOUNT\nLIST\nPLACE_ALL\nCOUNT\nQUIT\n",
            saved.display(),
            saved.display()
        ),
    )
    .unwrap();
    let out = Command::new(layout_bin())
        .args(["--script"])
        .arg(&script)
        .args(["--log"])
        .arg(&log)
        .env("DISPLAY", ":92")
        .env("LIGHTGUI_LAYOUT_STATE", &state)
        .output()
        .expect("run layout --script");
    let log_text = std::fs::read_to_string(&log).unwrap_or_default();
    let _ = xvfb.kill();
    let _ = xvfb.wait();
    assert!(
        out.status.success(),
        "layout script rc={:?}\nlog:\n{}",
        out.status.code(),
        log_text
    );
    assert!(
        log_text.contains("OK CHECKDRAW 1 GtkButton nonwhite="),
        "log:\n{}",
        log_text
    );
    assert!(
        log_text.contains("BLANK-EXPECTED"),
        "GtkInvisible should be BLANK-EXPECTED\nlog:\n{}",
        log_text
    );
    assert!(
        log_text.contains("OK PLACE_ALL 547/547"),
        "log:\n{}",
        log_text
    );
    assert!(
        log_text.contains("SCRIPT 17 commands, 0 failures"),
        "log:\n{}",
        log_text
    );
    // State file must hold 2 loaded + 547 PLACE_ALL widgets.
    let state_text = std::fs::read_to_string(&state).unwrap_or_default();
    assert_eq!(state_text.lines().count(), 549, "state lines");
    let _ = std::fs::remove_file(&script);
    let _ = std::fs::remove_file(&log);
    let _ = std::fs::remove_file(&saved);
    let _ = std::fs::remove_file(&state);
}
