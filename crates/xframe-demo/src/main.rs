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
//! (one of the 14 archetypes), not the stub placeholder this binary used
//! to carry. It draws through `xframe_core::DrawTarget`, bridged onto
//! this binary's `DrawCtx` window by `xframe_common::CtxTarget`
//! (text via PolyText8 — the black-bars fix stays intact).
//!
//! Label text: the C++ mains construct the widget and draw it; each
//! C++ constructor sets its own default text (`"Button"`, `"Label"`,
//! `"Sample text"`, an indicator name, ...). The Rust factory leaves
//! `text` empty, so the demo sets it to the widget's registry `kind`
//! (`"Button"`, `"Label"`, `"Bollinger Bands"`, ...), which matches the
//! C++ default for the plain Gtk widgets and the indicators. Where the
//! C++ text was something else the pixels differ by the label glyphs
//! only; see the test runner's pixel-diff notes.

use std::process::ExitCode;
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::protocol::Event;
use xframe_common::registry::{self, WidgetMeta};
use xframe_common::style::FONT_DEFAULT;
use xframe_common::target::CtxTarget;
use xframe_common::x11::{DrawCtx, X11};
use xframe_core::{Srgb, StyleManager};
use xframe_widgets::{create, Key, Widget};

const WIN_W: u16 = 800;
const WIN_H: u16 = 600;
const KEY_ESCAPE: u32 = 0xff1b;

/// `default` / `dark` styles, exactly as registered by every C++ demo
/// main (`add_style_ex`, C++ arg order fill/outline/text/line).
fn register_styles(styles: &mut StyleManager) {
    styles.add_style_ex(
        "default",
        Srgb::new(225, 225, 225),
        Srgb::new(120, 120, 120),
        Srgb::new(20, 20, 20),
        Srgb::new(60, 60, 60),
        6,
        1,
        FONT_DEFAULT,
    );
    styles.add_style_ex(
        "dark",
        Srgb::new(45, 45, 48),
        Srgb::new(20, 20, 22),
        Srgb::new(240, 240, 240),
        Srgb::new(200, 200, 200),
        6,
        1,
        FONT_DEFAULT,
    );
}

fn usage() -> &'static str {
    "usage: xframe-demo <WidgetName> [--dark] [--hold SECS] [--geometry X,Y,W,H] [--list]\n       xframe-demo --list   # print all 547 registry widget names"
}

struct Args {
    name: Option<String>,
    dark: bool,
    list: bool,
    hold: Option<u64>,
    geometry: Option<(i16, i16, u16, u16)>,
}

fn parse_args(argv: &[String]) -> Result<Args, String> {
    let mut args = Args {
        name: None,
        dark: false,
        list: false,
        hold: None,
        geometry: None,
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
    let meta: &'static WidgetMeta = match registry::by_name(&name) {
        Some(m) => m,
        None => {
            eprintln!("xframe-demo: unknown widget '{}'", name);
            eprintln!("run `xframe-demo --list` for the 547 registry names");
            return Ok(2);
        }
    };

    let x = X11::connect()?;
    let font = x.open_font(&[FONT_DEFAULT, "fixed"])?;
    let title = format!("{} - XFrame demo", meta.name);
    let event_mask = EventMask::EXPOSURE
        | EventMask::KEY_PRESS
        | EventMask::STRUCTURE_NOTIFY
        | EventMask::BUTTON_PRESS
        | EventMask::BUTTON_RELEASE
        | EventMask::POINTER_MOTION;
    let (win, gc) = x.create_window(100, 100, WIN_W, WIN_H, &title, event_mask)?;

    let mut styles = StyleManager::new();
    register_styles(&mut styles);
    if args.dark {
        styles.set_active_style_by_name("dark");
    }
    let (gx, gy, gw, gh) = args
        .geometry
        .unwrap_or_else(|| registry::demo_geometry(meta));
    let mut widget: Box<dyn Widget> = match create(meta.name) {
        Some(w) => w,
        None => {
            eprintln!("xframe-demo: no widget for '{}'", meta.name);
            return Ok(2);
        }
    };
    widget.set_bounds(gx as i32, gy as i32, gw as i32, gh as i32);
    // Label text: the registry `kind` approximates the C++ constructor's
    // default text (see the module docs).
    let kind = widget.kind().to_string();
    widget.set_text(&kind);

    let ctx = DrawCtx::new(&x, win, gc, font);
    ctx.bind_font();
    let mut target = CtxTarget::new(&ctx);
    // Font metrics for the styles: without them `draw_text_*` draws no
    // text at all (same as the C++ `font_ == null` path). Resolving
    // binds the font into the GC via the target.
    if !styles.resolve_font("default", &mut target) && !styles.resolve_font("dark", &mut target) {
        eprintln!("xframe-demo: warning: no font resolved, labels will be blank");
    }

    let redraw = |widget: &mut Box<dyn Widget>,
                  ctx: &DrawCtx,
                  target: &mut CtxTarget,
                  styles: &mut StyleManager| {
        ctx.clear(255, 255, 255, WIN_W, WIN_H);
        widget.draw(target, styles);
        ctx.flush();
    };
    redraw(&mut widget, &ctx, &mut target, &mut styles);

    let deadline = args.hold.map(|s| Instant::now() + Duration::from_secs(s));
    loop {
        if let Some(d) = deadline {
            if Instant::now() >= d {
                break;
            }
        }
        let ev = match x.conn.poll_for_event()? {
            Some(ev) => ev,
            None => {
                std::thread::sleep(Duration::from_millis(10));
                continue;
            }
        };
        let mut handled = false;
        match ev {
            Event::Expose(_) => {
                redraw(&mut widget, &ctx, &mut target, &mut styles);
            }
            Event::ButtonPress(ev) => {
                handled =
                    widget.on_button_press(ev.event_x as i32, ev.event_y as i32, ev.detail as u32);
            }
            Event::ButtonRelease(ev) => {
                handled = widget.on_button_release(
                    ev.event_x as i32,
                    ev.event_y as i32,
                    ev.detail as u32,
                );
            }
            Event::MotionNotify(ev) => {
                handled = widget.on_motion(ev.event_x as i32, ev.event_y as i32);
            }
            Event::KeyPress(ev) => {
                let keysym = x.keysym_for_keycode(ev.detail);
                if keysym == KEY_ESCAPE || keysym == b'q' as u32 {
                    break;
                }
                let text = if (0x20..0x7f).contains(&keysym) {
                    Some(keysym as u8 as char)
                } else {
                    None
                };
                handled = widget.on_key(Key::from_keysym(keysym, text), text);
            }
            Event::ClientMessage(ev)
                if ev.type_ == x.wm_protocols && ev.data.as_data32()[0] == x.wm_delete =>
            {
                break;
            }
            _ => {}
        }
        if handled {
            redraw(&mut widget, &ctx, &mut target, &mut styles);
        }
    }
    Ok(0)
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
