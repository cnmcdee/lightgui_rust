//! xframe-demo — ONE generic demo binary for all 547 XFrame widgets.
//!
//! Replaces the 547 identical ~40-line C++ demo mains
//! (`widgets/components/*/main_*.cpp`): an 800x600 window, the
//! `default` + `dark` styles registered (default active), and an event
//! loop dispatching expose / button / motion / key / WM_DELETE_WINDOW
//! to the widget, redrawing when the widget reports the event handled.
//!
//! Usage:
//!
//! ```text
//! xframe-demo <WidgetName> [--dark] [--hold SECS] [--geometry X,Y,W,H] [--list]
//! ```
//!
//! The widget comes from `xframe_widgets::create` — the REAL widget
//! (one of the 14 archetypes), not a stub. It draws through
//! `xframe_core::DrawTarget`, bridged onto this binary's `DrawCtx`
//! window by `xframe_common::CtxTarget` (text via PolyText8).
//!
//! Label text: the C++ mains construct the widget and draw it; each
//! C++ constructor sets its own default text (`"Button"`, `"Label"`,
//! `"Sample text"`, an indicator name, ...). The Rust factory leaves
//! `text` empty, so the demo sets it to the widget's registry `kind`
//! (`"Button"`, `"Label"`, `"Bollinger Bands"`, ...), which matches the
//! C++ default for the plain Gtk widgets and the indicators.
//!
//! The run logic lives in `xframe_demo::run_widget` (src/lib.rs) so the
//! per-widget cargo examples (`examples/<WidgetName>.rs`) share exactly
//! this code path.

use std::process::ExitCode;
use xframe_common::registry;

fn usage() -> &'static str {
    "usage: xframe-demo <WidgetName> [--dark] [--hold SECS] [--geometry X,Y,W,H] [--csv FILE] [--list]\n       xframe-demo --list   # print all 547 registry widget names"
}

struct Args {
    name: Option<String>,
    dark: bool,
    list: bool,
    hold: Option<u64>,
    geometry: Option<(i16, i16, u16, u16)>,
    csv: Option<String>,
}

fn parse_args(argv: &[String]) -> Result<Args, String> {
    let mut args = Args {
        name: None,
        dark: false,
        list: false,
        hold: None,
        geometry: None,
        csv: None,
    };
    let mut i = 1;
    while i < argv.len() {
        match argv[i].as_str() {
            "--dark" => args.dark = true,
            "--list" => args.list = true,
            "--hold" => {
                i += 1;
                args.hold = Some(
                    argv.get(i)
                        .and_then(|v| v.parse().ok())
                        .ok_or("--hold needs SECS")?,
                );
            }
            "--csv" => {
                i += 1;
                args.csv = Some(argv.get(i).ok_or("--csv needs a file path")?.to_string());
            }
            "--geometry" => {
                i += 1;
                let v = argv.get(i).ok_or("--geometry needs X,Y,W,H")?;
                let parts: Vec<&str> = v.split(',').collect();
                if parts.len() != 4 {
                    return Err("--geometry needs X,Y,W,H".to_string());
                }
                let nums: Vec<i32> = parts
                    .iter()
                    .map(|p| {
                        p.parse::<i32>()
                            .map_err(|_| "--geometry needs integers".to_string())
                    })
                    .collect::<Result<_, _>>()?;
                args.geometry = Some((
                    nums[0] as i16,
                    nums[1] as i16,
                    nums[2].max(1) as u16,
                    nums[3].max(1) as u16,
                ));
            }
            "--help" | "-h" => {
                print!("{}", usage());
                std::process::exit(0);
            }
            other if other.starts_with('-') => return Err(format!("unknown flag: {}", other)),
            other => {
                if args.name.is_some() {
                    return Err("only one widget name".to_string());
                }
                args.name = Some(other.to_string());
            }
        }
        i += 1;
    }
    Ok(args)
}

fn run() -> Result<i32, Box<dyn std::error::Error>> {
    let argv: Vec<String> = std::env::args().collect();
    let args = parse_args(&argv).map_err(|e| format!("{}\n{}", e, usage()))?;

    if args.list {
        for w in registry::WIDGETS.iter() {
            println!("{}", w.name);
        }
        return Ok(0);
    }
    let name = match &args.name {
        Some(n) => n.clone(),
        None => return Err(format!("no widget name\n{}", usage()).into()),
    };
    let csv = match &args.csv {
        Some(path) => {
            Some(std::fs::read_to_string(path).map_err(|e| format!("--csv {}: {}", path, e))?)
        }
        None => None,
    };
    xframe_demo::run_widget_with_csv(&name, args.dark, args.hold, args.geometry, csv)
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("xframe-demo: {}", e);
            ExitCode::from(1)
        }
    }
}
