//! Runner smoke test: --limit 3 on display :91 (kept clear of the
//! demo :98, palette :93, layout :92 tests). The three widgets are
//! stubs, so this checks the harness end-to-end, not C++ parity.
use std::path::PathBuf;
use std::process::Command;

fn runner_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_xframe-test-runner"))
}

#[test]
fn runner_limit_3_all_pass() {
    let dir = std::env::temp_dir().join("xframe-runner-smoke");
    let _ = std::fs::create_dir_all(&dir);
    let out = dir.join("results.csv");
    let shots = dir.join("screenshots");
    let _ = std::fs::remove_file(&out);
    let status = Command::new(runner_bin())
        .args(["--limit", "3", "--display", ":91"])
        .arg("--out")
        .arg(&out)
        .arg("--shots")
        .arg(&shots)
        .output()
        .expect("run runner --limit 3");
    let stdout = String::from_utf8_lossy(&status.stdout);
    let stderr = String::from_utf8_lossy(&status.stderr);
    assert!(
        status.status.success(),
        "runner rc={:?}\nstdout:\n{}\nstderr:\n{}",
        status.status.code(),
        stdout,
        stderr
    );
    let csv = std::fs::read_to_string(&out).expect("results.csv");
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines.len(), 4, "header + 3 rows:\n{}", csv);
    assert!(lines[0].starts_with("name,build,draw,hover,click,key,exit,notes,"));
    for line in &lines[1..] {
        let fields: Vec<&str> = line.split(',').collect();
        assert_eq!(fields[1], "PASS", "build: {}", line);
        assert_eq!(fields[2], "PASS", "draw: {}", line);
        assert_eq!(fields[6], "PASS", "exit: {}", line);
    }
    assert!(stdout.contains("DONE 3 in"), "stdout:\n{}", stdout);
    assert!(
        stdout.contains("build+draw+exit PASS: 3/3"),
        "stdout:\n{}",
        stdout
    );
}
