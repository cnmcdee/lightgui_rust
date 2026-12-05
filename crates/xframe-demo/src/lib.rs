//! Shared demo runner for `xframe-demo` and its per-widget examples.
//!
//! The binary (`src/main.rs`) parses argv and calls [`run_widget`];
//! each `examples/<WidgetName>.rs` is a minimal complete program that
//! calls [`run_widget`] with its own widget name. One code path renders
//! every widget, so a screenshot of the binary is a screenshot of the
//! example's behaviour.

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
pub fn register_styles(styles: &mut StyleManager) {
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

/// Open an 800x600 window, create the named registry widget (the REAL
/// widget, one of the 15 archetypes, via `xframe_widgets::create`),
/// draw it, and run the event loop until Esc / `q` / window-close, or
/// until `hold` seconds elapse when given. Returns the process exit
/// code (0 normally, 2 for an unknown widget name).
pub fn run_widget(
    name: &str,
    dark: bool,
    hold: Option<u64>,
    geometry: Option<(i16, i16, u16, u16)>,
) -> Result<i32, Box<dyn std::error::Error>> {
    run_widget_with_csv(name, dark, hold, geometry, None)
}

/// Like [`run_widget`], but when `csv` holds OHLCV CSV text
/// (`date,open,high,low,close[,volume]`) it is loaded into the widget
/// first (`Widget::load_csv_data` — chart widgets plot it, other
/// widgets report an error and the demo exits 2). This is how the stock
/// chart widgets are shown with real data: see
/// `docs/stock-charts-csv.md` and the `--csv` flag of the binary.
pub fn run_widget_with_csv(
    name: &str,
    dark: bool,
    hold: Option<u64>,
    geometry: Option<(i16, i16, u16, u16)>,
    csv: Option<String>,
) -> Result<i32, Box<dyn std::error::Error>> {
    let meta: &'static WidgetMeta = match registry::by_name(name) {
        Some(m) => m,
        None => {
            eprintln!("xframe-demo: unknown widget '{}'", name);
            eprintln!("run `xframe-demo --list` for the 562 registry names");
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
    if dark {
        styles.set_active_style_by_name("dark");
    }
    let (gx, gy, gw, gh) = geometry.unwrap_or_else(|| registry::demo_geometry(meta));
    let mut widget: Box<dyn Widget> = match create(meta.name) {
        Some(w) => w,
        None => {
            eprintln!("xframe-demo: no widget for '{}'", meta.name);
            return Ok(2);
        }
    };
    widget.set_bounds(gx as i32, gy as i32, gw as i32, gh as i32);
    // Label text: the registry `kind` approximates the C++ constructor's
    // default text (see the module docs of the binary) -- but only when
    // the widget did not seed its own text (e.g. the monitor demos seed
    // a value name such as "CPU" / "Disk"; overwriting it with the kind
    // would show the class name instead of the value name).
    if widget.state().text.is_empty() {
        let kind = widget.kind().to_string();
        widget.set_text(&kind);
    }
    if let Some(text) = &csv {
        if let Err(e) = widget.load_csv_data(text) {
            eprintln!("xframe-demo: --csv: {}", e);
            return Ok(2);
        }
    }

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

    let deadline = hold.map(|s| Instant::now() + Duration::from_secs(s));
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
