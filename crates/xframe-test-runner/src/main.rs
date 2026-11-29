//! xframe-test-runner — port of `widgets/test-driver/run_tests.py`.
//!
//! Runs every registry widget through `xframe-demo` under Xvfb,
//! screenshots each, exercises hover/click/key/exit, and writes the
//! same CSV the Python driver wrote (`name,build,draw,hover,click,
//! key,exit,notes,modal_pct,distinct,hover_diff,pressed_diff,
//! released_diff,key_diff`).
//!
//! Differences from the Python driver (documented, not silent):
//! * Screenshots come from x11rb `GetImage` on the demo window
//!   (no `import` subprocess); the saved `screenshots/<name>.png`
//!   files are produced by converting a PPM via ImageMagick
//!   `convert` when available, else kept as `.ppm`.
//! * Mouse/key input still goes through `xdotool`, exactly like the
//!   Python driver (same sweep, same keys, same thresholds).
//! * The WM_DELETE_WINDOW close still uses the `send_delete.c`
//!   logic, via `X11::send_wm_delete`.
//! * Geometry comes from `registry::demo_geometry` (the same function
//!   the demo binary uses), not from parsing C++ mains — demo and
//!   runner can never disagree about where the widget is.
//! * Pixel thresholds are identical: draw PASS needs > 20 non-bg
//!   pixels (luminance > 10 from modal); hover PASS needs a
//!   luminance diff > 50 px; click PASS needs pressed diff > 10 or
//!   released diff > 50; otherwise NORESP (the widget drew but did
//!   not visibly respond).
//!
//! Honesty note: the widgets under test are the REAL `xframe-widgets`
//! implementations (one of the 14 archetypes per widget), wired into
//! `xframe-demo` via `xframe_common::CtxTarget`. The counts therefore
//! measure the real widgets (launch/draw/respond/exit for every registry
//! name). Two caveats, both deliberate and documented in the demo:
//! geometry is the registry default size, not the per-widget geometry
//! of the C++ mains, and the label text is the registry `kind`, not
//! each C++ constructor's own default text — so the screenshots are
//! not pixel-identical to the C++ ones; compare them with the
//! pixel-diff step (see `tools/pixel_diff.py`) and read the diffs,
//! don't expect zero.
//!
//! Usage:
//!   xframe-test-runner [--demo PATH] [--display :99] [--limit N]
//!                      [--only NAME] [--out results.csv]
//!                      [--shots DIR] [--no-shots]
//! The runner spawns its own Xvfb on --display unless one is
//! already answering there (then it reuses it and does not kill it).

use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use xframe_common::registry::{self, WidgetMeta};
use xframe_common::x11::{Image, X11};

const COLUMNS: [&str; 14] = [
    "name",
    "build",
    "draw",
    "hover",
    "click",
    "key",
    "exit",
    "notes",
    "modal_pct",
    "distinct",
    "hover_diff",
    "pressed_diff",
    "released_diff",
    "key_diff",
];

#[derive(Default, Clone)]
struct Row {
    name: String,
    build: String,
    draw: String,
    hover: String,
    click: String,
    key: String,
    exit: String,
    notes: String,
    modal_pct: String,
    distinct: String,
    hover_diff: String,
    pressed_diff: String,
    released_diff: String,
    key_diff: String,
}

impl Row {
    fn new(name: &str) -> Self {
        Row {
            name: name.to_string(),
            ..Default::default()
        }
    }
    fn to_csv(&self) -> String {
        let fields = [
            &self.name,
            &self.build,
            &self.draw,
            &self.hover,
            &self.click,
            &self.key,
            &self.exit,
            &self.notes,
            &self.modal_pct,
            &self.distinct,
            &self.hover_diff,
            &self.pressed_diff,
            &self.released_diff,
            &self.key_diff,
        ];
        fields
            .iter()
            .map(|f| {
                if f.contains(',') || f.contains('"') || f.contains('\n') {
                    format!("\"{}\"", f.replace('"', "\"\""))
                } else {
                    f.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join(",")
    }
}

struct Cfg {
    demo: PathBuf,
    display: String,
    limit: Option<usize>,
    only: Option<String>,
    out: PathBuf,
    shots: PathBuf,
    no_shots: bool,
}

fn parse_args(argv: &[String]) -> Result<Cfg, String> {
    let mut cfg = Cfg {
        demo: PathBuf::new(),
        display: ":99".to_string(),
        limit: None,
        only: None,
        out: PathBuf::from("test-results/results.csv"),
        shots: PathBuf::from("screenshots"),
        no_shots: false,
    };
    let mut i = 1;
    while i < argv.len() {
        match argv[i].as_str() {
            "--demo" => {
                i += 1;
                cfg.demo = PathBuf::from(argv.get(i).ok_or("--demo needs PATH")?);
            }
            "--display" => {
                i += 1;
                cfg.display = argv.get(i).ok_or("--display needs :N")?.clone();
            }
            "--limit" => {
                i += 1;
                cfg.limit = Some(
                    argv.get(i)
                        .and_then(|v| v.parse().ok())
                        .ok_or("--limit needs N")?,
                );
            }
            "--only" => {
                i += 1;
                cfg.only = Some(argv.get(i).ok_or("--only needs NAME")?.clone());
            }
            "--out" => {
                i += 1;
                cfg.out = PathBuf::from(argv.get(i).ok_or("--out needs PATH")?);
            }
            "--shots" => {
                i += 1;
                cfg.shots = PathBuf::from(argv.get(i).ok_or("--shots needs DIR")?);
            }
            "--no-shots" => cfg.no_shots = true,
            "--help" | "-h" => {
                println!("usage: xframe-test-runner [--demo PATH] [--display :99] [--limit N] [--only NAME] [--out results.csv] [--shots DIR] [--no-shots]");
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument: {}", other)),
        }
        i += 1;
    }
    if cfg.demo.as_os_str().is_empty() {
        // Prefer a demo next to this binary (cargo target dir), else PATH.
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let cand = dir.join("xframe-demo");
                if cand.exists() {
                    cfg.demo = cand;
                }
            }
        }
        if cfg.demo.as_os_str().is_empty() {
            cfg.demo = PathBuf::from("xframe-demo");
        }
    }
    Ok(cfg)
}

/// Is an X server answering on this display right now?
fn display_alive(display: &str) -> bool {
    let old = std::env::var("DISPLAY").ok();
    std::env::set_var("DISPLAY", display);
    let ok = X11::connect().is_ok();
    match old {
        Some(v) => std::env::set_var("DISPLAY", v),
        None => std::env::remove_var("DISPLAY"),
    }
    ok
}

fn start_xvfb(display: &str) -> Option<Child> {
    let num = display.trim_start_matches(':');
    let sock = format!("/tmp/.X11-unix/X{}", num);
    let server_running = Command::new("pgrep")
        .args(["-f", &format!("Xvfb {}", display)])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !server_running && PathBuf::from(&sock).exists() {
        let _ = std::fs::remove_file(&sock);
    }
    let child = Command::new("Xvfb")
        .args([display, "-screen", "0", "1280x1024x24"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let t0 = Instant::now();
    while !PathBuf::from(&sock).exists() {
        if t0.elapsed() > Duration::from_secs(10) {
            return None;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    // Wait until the server actually answers.
    while t0.elapsed() < Duration::from_secs(15) {
        if display_alive(display) {
            return Some(child);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    None
}

fn run_xdotool(display: &str, args: &[&str]) -> Option<String> {
    let out = Command::new("xdotool")
        .args(args)
        .env("DISPLAY", display)
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn shot(x: &X11, win: u32, w: u16, h: u16) -> Option<Image> {
    x.get_image_rgb(win, 0, 0, w, h).ok()
}

fn save_shot_ppm(img: &Image, ppm_path: &Path) -> std::io::Result<()> {
    let mut f = std::fs::File::create(ppm_path)?;
    writeln!(f, "P6\n{} {}\n255", img.width, img.height)?;
    f.write_all(&img.rgb)?;
    Ok(())
}

fn save_shot(img: &Image, shots_dir: &Path, name: &str) {
    if let Err(e) = std::fs::create_dir_all(shots_dir) {
        eprintln!("runner: cannot create shots dir: {}", e);
        return;
    }
    let ppm = shots_dir.join(format!("{}.ppm", name));
    if save_shot_ppm(img, &ppm).is_err() {
        return;
    }
    let png = shots_dir.join(format!("{}.png", name));
    let converted = Command::new("convert")
        .arg(&ppm)
        .arg(&png)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if converted {
        let _ = std::fs::remove_file(&ppm);
    }
}

fn write_csv(path: &Path, rows: &[Row]) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut text = String::new();
    text.push_str(&COLUMNS.join(","));
    text.push('\n');
    for r in rows {
        text.push_str(&r.to_csv());
        text.push('\n');
    }
    if let Err(e) = std::fs::write(path, text) {
        eprintln!("runner: cannot write {}: {}", path.display(), e);
    }
}

/// Make sure the X server on `cfg.display` is alive before a widget
/// runs. If the Xvfb we spawned died (its child exited) or the reused
/// server stopped answering, start a fresh Xvfb and reconnect.
/// Returns true when the server was (re)started and `x` replaced.
fn ensure_x_server(cfg: &Cfg, xvfb: &mut Option<Child>, x: &mut X11) -> bool {
    let child_dead = match xvfb.as_mut() {
        Some(child) => matches!(child.try_wait(), Ok(Some(_))),
        None => false,
    };
    if !child_dead && xvfb.is_some() && display_alive(&cfg.display) {
        return false;
    }
    if xvfb.is_none() && display_alive(&cfg.display) {
        return false;
    }
    eprintln!("runner: X server on {} died; restarting Xvfb", cfg.display);
    if let Some(mut old) = xvfb.take() {
        let _ = old.kill();
        let _ = old.wait();
    }
    match start_xvfb(&cfg.display) {
        Some(child) => {
            *xvfb = Some(child);
            match X11::connect() {
                Ok(new_x) => {
                    *x = new_x;
                    true
                }
                Err(e) => {
                    eprintln!("runner: cannot reconnect to {}: {}", cfg.display, e);
                    false
                }
            }
        }
        None => {
            eprintln!("runner: cannot restart Xvfb on {}", cfg.display);
            false
        }
    }
}

fn run_one(
    cfg: &Cfg,
    x: &X11,
    meta: &'static WidgetMeta,
    tmp: &Path,
    demo_names: &HashSet<String>,
) -> Row {
    let name = meta.name;
    let mut row = Row::new(name);
    let mut notes: Vec<String> = Vec::new();
    let demo = &cfg.demo;
    if !demo.exists() || !demo_names.contains(name) {
        row.build = "FAIL".to_string();
        notes.push("demo binary missing or widget not in --list".to_string());
        for c in ["draw", "hover", "click", "key", "exit"] {
            match c {
                "draw" => row.draw = "FAIL".to_string(),
                "hover" => row.hover = "FAIL".to_string(),
                "click" => row.click = "FAIL".to_string(),
                "key" => row.key = "FAIL".to_string(),
                _ => row.exit = "FAIL".to_string(),
            }
        }
        row.notes = notes.join("; ");
        return row;
    }
    row.build = "PASS".to_string();
    let log_path = tmp.join(format!("{}.stderr", name));
    let logf = std::fs::File::create(&log_path).ok();
    let mut child = match Command::new(demo)
        .arg(name)
        .env("DISPLAY", &cfg.display)
        .stdout(Stdio::null())
        .stderr(logf.map(Stdio::from).unwrap_or_else(Stdio::null))
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            row.notes = format!("launch failed: {}", e);
            for (slot, val) in [
                (&mut row.draw, "FAIL"),
                (&mut row.hover, "FAIL"),
                (&mut row.click, "FAIL"),
                (&mut row.key, "FAIL"),
                (&mut row.exit, "FAIL"),
            ] {
                *slot = val.to_string();
            }
            return row;
        }
    };
    let title = format!("{} - XFrame demo", name);
    let mut wid: Option<u32> = None;
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(10) {
        if child.try_wait().ok().flatten().is_some() {
            break;
        }
        if let Some(w) = x.find_window_by_title(&title) {
            wid = Some(w);
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let wid = match wid {
        Some(w) => w,
        None => {
            match child.try_wait().ok().flatten() {
                Some(rc) => notes.push(format!("no window; exited rc={} at startup", rc)),
                None => {
                    notes.push("no window within 10s; process alive, killed".to_string());
                    let _ = child.kill();
                }
            }
            for (slot, val) in [
                (&mut row.draw, "FAIL"),
                (&mut row.hover, "FAIL"),
                (&mut row.click, "FAIL"),
                (&mut row.key, "FAIL"),
                (&mut row.exit, "FAIL"),
            ] {
                *slot = val.to_string();
            }
            row.notes = notes.join("; ");
            let _ = child.wait();
            return row;
        }
    };
    let (wx, wy, ww, wh) = match x.window_abs_geometry(wid) {
        Some(g) => g,
        None => {
            notes.push("window geometry failed".to_string());
            (100, 100, 800, 600)
        }
    };
    let (gx, gy, gw, gh) = registry::demo_geometry(meta);
    let (cx, cy) = (
        wx as i32 + gx as i32 + gw as i32 / 2,
        wy as i32 + gy as i32 + gh as i32 / 2,
    );
    std::thread::sleep(Duration::from_millis(300));
    // DRAW: default screenshot, non-bg pixel count.
    let mut default_img: Option<Image> = None;
    match shot(x, wid, ww, wh) {
        Some(img) => {
            let (nb, _total, modal_pct) = img.nonbg_count();
            row.modal_pct = format!("{:.1}", modal_pct);
            row.distinct = img.distinct_count().to_string();
            if !cfg.no_shots {
                save_shot(&img, &cfg.shots, name);
            }
            if nb > 20 {
                row.draw = "PASS".to_string();
            } else {
                row.draw = "FAIL".to_string();
                notes.push(format!(
                    "blank window: only {} non-bg px, modal {:.1}%",
                    nb, modal_pct
                ));
            }
            default_img = Some(img);
        }
        None => {
            notes.push("default screenshot failed".to_string());
            row.draw = "FAIL".to_string();
        }
    }
    // HOVER: sweep mouse in steps across the widget, end at centre.
    if let Some(base) = &default_img {
        let steps = 8;
        for i in 1..=steps {
            let mx = wx as i32 + gx as i32 + gw as i32 * i / (steps + 1);
            let my = wy as i32 + gy as i32 + gh as i32 * i / (steps + 1);
            run_xdotool(
                &cfg.display,
                &["mousemove", &mx.to_string(), &my.to_string()],
            );
            std::thread::sleep(Duration::from_millis(30));
        }
        run_xdotool(
            &cfg.display,
            &["mousemove", &cx.to_string(), &cy.to_string()],
        );
        std::thread::sleep(Duration::from_millis(250));
        match shot(x, wid, ww, wh) {
            Some(hov) => {
                let hd = hov.diff_count(base);
                row.hover_diff = hd.to_string();
                if hd > 50 {
                    row.hover = "PASS".to_string();
                } else {
                    row.hover = "NORESP".to_string();
                    notes.push("no visible hover response (on_motion no-op)".to_string());
                }
            }
            None => {
                row.hover = "FAIL".to_string();
                notes.push("hover screenshot failed".to_string());
            }
        }
    } else {
        row.hover = "FAIL".to_string();
    }
    // CLICK: press, shot, release, shot.
    let mut pd: i64 = -1;
    let mut rd: i64 = -1;
    if let Some(base) = &default_img {
        run_xdotool(
            &cfg.display,
            &["mousemove", &cx.to_string(), &cy.to_string()],
        );
        run_xdotool(&cfg.display, &["mousedown", "1"]);
        std::thread::sleep(Duration::from_millis(250));
        if let Some(prs) = shot(x, wid, ww, wh) {
            pd = prs.diff_count(base) as i64;
            row.pressed_diff = pd.to_string();
        }
        run_xdotool(&cfg.display, &["mouseup", "1"]);
        std::thread::sleep(Duration::from_millis(250));
        if let Some(rel) = shot(x, wid, ww, wh) {
            rd = rel.diff_count(base) as i64;
            row.released_diff = rd.to_string();
        }
        if pd > 10 {
            row.click = "PASS".to_string();
            if pd <= 50 {
                notes.push(format!("minimal but real click response ({} px)", pd));
            }
        } else if rd > 50 {
            row.click = "PASS".to_string();
            notes.push(
                "click response visible only after release (focus ring/state change)".to_string(),
            );
        } else if pd >= 0 {
            row.click = "NORESP".to_string();
            notes.push(
                "no observable click response (no pressed/focus visual, no on_click in demo)"
                    .to_string(),
            );
        } else {
            row.click = "FAIL".to_string();
            notes.push("click screenshots failed".to_string());
        }
    } else {
        row.click = "FAIL".to_string();
    }
    // KEY: Tab then a letter; process must survive.
    if child.try_wait().ok().flatten().is_none() {
        run_xdotool(&cfg.display, &["key", "--window", &wid.to_string(), "Tab"]);
        std::thread::sleep(Duration::from_millis(150));
        run_xdotool(&cfg.display, &["key", "--window", &wid.to_string(), "a"]);
        std::thread::sleep(Duration::from_millis(200));
        if let Some(key_img) = shot(x, wid, ww, wh) {
            if let Some(base) = &default_img {
                row.key_diff = key_img.diff_count(base).to_string();
            }
        }
        match child.try_wait().ok().flatten() {
            None => row.key = "PASS".to_string(),
            Some(rc) => {
                row.key = "FAIL".to_string();
                notes.push(format!("crashed on keypress rc={}", rc));
            }
        }
    } else {
        row.key = "FAIL".to_string();
        notes.push(format!(
            "process died before key test rc={:?}",
            child.try_wait().ok().flatten()
        ));
    }
    // CLEAN EXIT via WM_DELETE_WINDOW.
    if child.try_wait().ok().flatten().is_none() {
        if x.send_wm_delete(wid).is_err() {
            notes.push("send WM_DELETE failed".to_string());
        }
        let t0 = Instant::now();
        let mut rc_opt = None;
        while t0.elapsed() < Duration::from_secs(5) {
            if let Some(rc) = child.try_wait().ok().flatten() {
                rc_opt = Some(rc);
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        match rc_opt {
            Some(rc) => {
                if rc.success() {
                    row.exit = "PASS".to_string();
                } else {
                    row.exit = "FAIL".to_string();
                    notes.push(format!("exit rc={}", rc));
                }
            }
            None => {
                row.exit = "FAIL".to_string();
                notes.push("hang on WM_DELETE_WINDOW; killed".to_string());
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    } else {
        row.exit = "FAIL".to_string();
        notes.push(format!(
            "already dead before close rc={:?}",
            child.try_wait().ok().flatten()
        ));
    }
    let _ = child.wait();
    row.notes = notes.join("; ");
    row
}

fn main() -> std::process::ExitCode {
    let argv: Vec<String> = std::env::args().collect();
    let cfg = match parse_args(&argv) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("xframe-test-runner: {}", e);
            return std::process::ExitCode::from(2);
        }
    };
    // X server: reuse one already answering on --display, else spawn Xvfb.
    std::env::set_var("DISPLAY", &cfg.display);
    let mut xvfb: Option<Child> = None;
    if !display_alive(&cfg.display) {
        match start_xvfb(&cfg.display) {
            Some(c) => xvfb = Some(c),
            None => {
                eprintln!("xframe-test-runner: cannot start Xvfb on {}", cfg.display);
                return std::process::ExitCode::from(1);
            }
        }
    }
    let mut x = match X11::connect() {
        Ok(x) => x,
        Err(e) => {
            eprintln!(
                "xframe-test-runner: cannot connect to {}: {}",
                cfg.display, e
            );
            return std::process::ExitCode::from(1);
        }
    };
    // Demo --list: the set of names the demo binary accepts.
    let list_out = Command::new(&cfg.demo)
        .arg("--list")
        .env("DISPLAY", &cfg.display)
        .output();
    let demo_names: HashSet<String> = match list_out {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout)
            .lines()
            .map(|s| s.to_string())
            .collect(),
        _ => {
            eprintln!(
                "xframe-test-runner: demo binary {} failed --list",
                cfg.demo.display()
            );
            HashSet::new()
        }
    };
    let mut names: Vec<&'static WidgetMeta> = registry::WIDGETS.iter().collect();
    if let Some(only) = &cfg.only {
        names.retain(|w| w.name == only.as_str());
        if names.is_empty() {
            eprintln!("xframe-test-runner: unknown widget '{}'", only);
            return std::process::ExitCode::from(2);
        }
    }
    if let Some(n) = cfg.limit {
        names.truncate(n);
    }
    println!("components: {}", registry::WIDGET_COUNT);
    let tmp = std::env::temp_dir().join("xframe-runner-shots");
    let _ = std::fs::create_dir_all(&tmp);
    let mut rows: Vec<Row> = Vec::new();
    let t0 = Instant::now();
    let total = names.len();
    for (idx, meta) in names.iter().enumerate() {
        // If our Xvfb was killed out from under us (or the reused
        // server died), restart it before the widget runs.
        ensure_x_server(&cfg, &mut xvfb, &mut x);
        let mut row = run_one(&cfg, &x, meta, &tmp, &demo_names);
        // If the server died mid-widget, the failure is environmental,
        // not a widget failure: restart and retry the widget once.
        if !display_alive(&cfg.display) {
            eprintln!(
                "runner: X server died during {}; restarting and retrying once",
                meta.name
            );
            if ensure_x_server(&cfg, &mut xvfb, &mut x) {
                row = run_one(&cfg, &x, meta, &tmp, &demo_names);
            }
        }
        rows.push(row);
        write_csv(&cfg.out, &rows);
        if (idx + 1) % 25 == 0 || idx + 1 == total {
            let npass = rows
                .iter()
                .filter(|r| r.build == "PASS" && r.draw == "PASS" && r.exit == "PASS")
                .count();
            println!(
                "[{}/{}] {:.0}s elapsed; build+draw+exit PASS so far: {}",
                idx + 1,
                total,
                t0.elapsed().as_secs_f64(),
                npass
            );
        }
    }
    let el = t0.elapsed().as_secs_f64();
    let count = |f: &dyn Fn(&Row) -> bool| rows.iter().filter(|r| f(r)).count();
    let full = count(&|r| r.build == "PASS" && r.draw == "PASS" && r.exit == "PASS");
    let hover_pass = count(&|r| r.hover == "PASS");
    let click_pass = count(&|r| r.click == "PASS");
    let key_pass = count(&|r| r.key == "PASS");
    println!("DONE {} in {:.0}s", total, el);
    println!(
        "build+draw+exit PASS: {}/{}  hover PASS: {}  click PASS: {}  key PASS: {}",
        full, total, hover_pass, click_pass, key_pass
    );
    let failing: Vec<&str> = rows
        .iter()
        .filter(|r| !(r.build == "PASS" && r.draw == "PASS" && r.exit == "PASS"))
        .map(|r| r.name.as_str())
        .collect();
    if !failing.is_empty() {
        println!("failing build/draw/exit: {}", failing.join(", "));
    }
    println!("results: {}", cfg.out.display());
    let run_result = if full == total { 0 } else { 1 };
    if let Some(mut c) = xvfb {
        let _ = c.kill();
        let _ = c.wait();
    }
    std::process::ExitCode::from(run_result as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use xframe_common::x11::Image;

    fn img(w: u32, h: u32, fill: (u8, u8, u8)) -> Image {
        let mut rgb = Vec::new();
        for _ in 0..(w * h) {
            rgb.extend_from_slice(&[fill.0, fill.1, fill.2]);
        }
        Image {
            width: w,
            height: h,
            rgb,
        }
    }

    #[test]
    fn pixel_metrics_match_python_semantics() {
        // All white: 0 non-bg, modal 100%.
        let white = img(10, 10, (255, 255, 255));
        assert_eq!(white.nonbg_count(), (0, 100, 100.0));
        assert_eq!(white.distinct_count(), 1);
        // One dark pixel: 1 non-bg.
        let mut mixed = img(10, 10, (255, 255, 255));
        mixed.rgb[0] = 0;
        mixed.rgb[1] = 0;
        mixed.rgb[2] = 0;
        assert_eq!(mixed.nonbg_count().0, 1);
        assert_eq!(mixed.distinct_count(), 2);
        // Identical images: diff 0. Fully different: all pixels differ.
        assert_eq!(white.diff_count(&white), 0);
        let black = img(10, 10, (0, 0, 0));
        assert_eq!(white.diff_count(&black), 100);
        // count_nonwhite: white 0, black 100.
        assert_eq!(white.count_nonwhite(), 0);
        assert_eq!(black.count_nonwhite(), 100);
    }

    #[test]
    fn csv_escaping() {
        let mut r = Row::new("GtkButton");
        r.build = "PASS".to_string();
        r.notes = "a, b \"quoted\"".to_string();
        let line = r.to_csv();
        assert!(line.starts_with("GtkButton,PASS,,,,,,\"a, b \"\"quoted\"\"\""));
    }
}
