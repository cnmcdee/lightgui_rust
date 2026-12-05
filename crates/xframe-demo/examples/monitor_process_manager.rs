//! Process Manager — monitor (Rust / XFrame).
//!
//! Run it from the workspace root:
//!     cargo run -p xframe-demo --example monitor_process_manager
//! It opens a 1024x768 window ("Process Manager - monitor") with a live
//! `XProcessList` (/proc, sortable columns, click a row to select it),
//! a `GtkEntry` filter (name or pid substring), and `GtkButton`
//! Terminate / Kill / Refresh. Terminate sends SIGTERM and Kill sends
//! SIGKILL to the SELECTED row's pid only (pid <= 1 and our own pid are
//! refused). Press Esc or close the window to quit.
//!
//! The widgets are the real `xframe-widgets` implementations, created
//! directly (`MonitorWidget::new`, `ButtonWidget::new`,
//! `EntryWidget::new`) — the same code path the `xframe-demo` binary
//! uses for single-widget examples, with a multi-widget event loop
//! modelled on `xframe_demo::run_widget`.

use std::process::ExitCode;
use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::protocol::Event;
use xframe_common::style::FONT_DEFAULT;
use xframe_common::target::CtxTarget;
use xframe_common::x11::{DrawCtx, X11};
use xframe_core::StyleManager;
use xframe_widgets::{ButtonWidget, EntryWidget, Key, MonitorWidget, Widget};

const WIN_W: u16 = 1024;
const WIN_H: u16 = 768;
const KEY_ESCAPE: u32 = 0xff1b;

/// Send `sig` to `pid`; false (and no signal) for pid <= 1 or our own pid.
fn signal_pid(pid: u32, sig: libc::c_int) -> bool {
    if pid <= 1 || pid == std::process::id() {
        return false;
    }
    unsafe { libc::kill(pid as libc::pid_t, sig) == 0 }
}

fn redraw(
    list: &MonitorWidget,
    entry: &EntryWidget,
    buttons: &[&ButtonWidget; 3],
    ctx: &DrawCtx,
    target: &mut CtxTarget,
    styles: &mut StyleManager,
) {
    ctx.clear(255, 255, 255, WIN_W, WIN_H);
    list.draw(target, styles);
    entry.draw(target, styles);
    for b in buttons {
        b.draw(target, styles);
    }
    ctx.flush();
}

fn run() -> Result<i32, Box<dyn std::error::Error>> {
    let x = X11::connect()?;
    let font = x.open_font(&[FONT_DEFAULT, "fixed"])?;
    let title = "Process Manager - monitor";
    let event_mask = EventMask::EXPOSURE
        | EventMask::KEY_PRESS
        | EventMask::STRUCTURE_NOTIFY
        | EventMask::BUTTON_PRESS
        | EventMask::BUTTON_RELEASE
        | EventMask::POINTER_MOTION;
    let (win, gc) = x.create_window(100, 100, WIN_W, WIN_H, title, event_mask)?;

    let mut styles = StyleManager::new();
    xframe_demo::register_styles(&mut styles);

    let mut list = MonitorWidget::new("Processes", "ProcessList", 16, 58, 992, 694);
    list.refresh_processes();
    let mut entry = EntryWidget::new("Filter", "Entry", 16, 16, 300, 30);
    entry.set_text("");
    let mut btn_term = ButtonWidget::new("Terminate", "Button", 336, 16, 120, 30);
    btn_term.set_text("Terminate");
    let mut btn_kill = ButtonWidget::new("Kill", "Button", 466, 16, 120, 30);
    btn_kill.set_text("Kill");
    let mut btn_refresh = ButtonWidget::new("Refresh", "Button", 596, 16, 120, 30);
    btn_refresh.set_text("Refresh");

    let ctx = DrawCtx::new(&x, win, gc, font);
    ctx.bind_font();
    let mut target = CtxTarget::new(&ctx);
    if !styles.resolve_font("default", &mut target) && !styles.resolve_font("dark", &mut target) {
        eprintln!("monitor_process_manager: warning: no font resolved, labels will be blank");
    }

    redraw(&list, &entry, &[&btn_term, &btn_kill, &btn_refresh], &ctx, &mut target, &mut styles);

    let mut last_poll = Instant::now();
    let mut last_filter = String::new();
    loop {
        let ev = match x.conn.poll_for_event()? {
            Some(ev) => ev,
            None => {
                std::thread::sleep(Duration::from_millis(10));
                if last_poll.elapsed() >= Duration::from_secs(2) {
                    last_poll = Instant::now();
                    list.refresh_processes();
                    redraw(&list, &entry, &[&btn_term, &btn_kill, &btn_refresh], &ctx, &mut target, &mut styles);
                }
                continue;
            }
        };
        let mut handled = false;
        match ev {
            Event::Expose(_) => {
                redraw(&list, &entry, &[&btn_term, &btn_kill, &btn_refresh], &ctx, &mut target, &mut styles);
            }
            Event::ButtonPress(ev) => {
                let (px, py) = (ev.event_x as i32, ev.event_y as i32);
                if entry.on_button_press(px, py, ev.detail as u32) {
                    handled = true;
                } else {
                    entry.set_focused(false);
                    handled = btn_term.on_button_press(px, py, ev.detail as u32)
                        || btn_kill.on_button_press(px, py, ev.detail as u32)
                        || btn_refresh.on_button_press(px, py, ev.detail as u32)
                        || list.on_button_press(px, py, ev.detail as u32);
                }
            }
            Event::ButtonRelease(ev) => {
                let (px, py) = (ev.event_x as i32, ev.event_y as i32);
                let (c_term, c_kill, c_ref) =
                    (btn_term.click_count(), btn_kill.click_count(), btn_refresh.click_count());
                handled = btn_term.on_button_release(px, py, ev.detail as u32)
                    || btn_kill.on_button_release(px, py, ev.detail as u32)
                    || btn_refresh.on_button_release(px, py, ev.detail as u32)
                    || list.on_button_release(px, py, ev.detail as u32);
                if btn_term.click_count() != c_term {
                    if let Some(pid) = list.selected_pid() {
                        if signal_pid(pid, libc::SIGTERM) {
                            list.refresh_processes();
                        }
                    }
                } else if btn_kill.click_count() != c_kill {
                    if let Some(pid) = list.selected_pid() {
                        if signal_pid(pid, libc::SIGKILL) {
                            list.refresh_processes();
                        }
                    }
                } else if btn_refresh.click_count() != c_ref {
                    list.refresh_processes();
                }
            }
            Event::MotionNotify(ev) => {
                handled = entry.on_motion(ev.event_x as i32, ev.event_y as i32)
                    || btn_term.on_motion(ev.event_x as i32, ev.event_y as i32)
                    || btn_kill.on_motion(ev.event_x as i32, ev.event_y as i32)
                    || btn_refresh.on_motion(ev.event_x as i32, ev.event_y as i32)
                    || list.on_motion(ev.event_x as i32, ev.event_y as i32);
            }
            Event::KeyPress(ev) => {
                let keysym = x.keysym_for_keycode(ev.detail);
                if keysym == KEY_ESCAPE {
                    break;
                }
                let text = if (0x20..0x7f).contains(&keysym) {
                    Some(keysym as u8 as char)
                } else {
                    None
                };
                handled = entry.on_key(Key::from_keysym(keysym, text), text);
                if handled {
                    let f = entry.text().to_string();
                    if f != last_filter {
                        last_filter = f.clone();
                        list.set_filter(&f);
                        list.refresh_processes();
                    }
                }
            }
            Event::ClientMessage(ev)
                if ev.type_ == x.wm_protocols && ev.data.as_data32()[0] == x.wm_delete =>
            {
                break;
            }
            _ => {}
        }
        if handled {
            redraw(&list, &entry, &[&btn_term, &btn_kill, &btn_refresh], &ctx, &mut target, &mut styles);
        }
        if last_poll.elapsed() >= Duration::from_secs(2) {
            last_poll = Instant::now();
            list.refresh_processes();
            redraw(&list, &entry, &[&btn_term, &btn_kill, &btn_refresh], &ctx, &mut target, &mut styles);
        }
    }
    Ok(0)
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("monitor_process_manager: {}", e);
            ExitCode::from(1)
        }
    }
}
