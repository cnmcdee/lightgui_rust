//! Memory Monitor — monitor (Stage 2, btop-widget project).
//!
//! One 1024x768 window of live memory data from `/proc/meminfo`,
//! refreshed every 500 ms. Every visible element is one of the new
//! XFrame monitor widgets: `XSysBox` (big used %), `XDonutGauge` x2
//! (memory / swap used), `XStackBar` (used / cached / buffers / free),
//! `XHistoryGraph` (used % and cached % over the last 60 s),
//! `XUsageBar` x3 (memory used / cached / swap used). No raw x11rb
//! drawing for UI elements: the shell only opens the window, clears it
//! and calls each widget's `draw()`.
//!
//! Run it from the workspace root:
//!     cargo run -p xframe-demo --example monitor_memory_monitor
//! Quit with Esc / `q` or the window close button.

use std::fs;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::protocol::Event;
use xframe_common::style::FONT_DEFAULT;
use xframe_common::target::CtxTarget;
use xframe_common::x11::{DrawCtx, X11};
use xframe_core::{Srgb, StyleManager};
use xframe_demo::register_styles;
use xframe_widgets::{MonitorWidget, Segment, Widget};

const WIN_W: u16 = 1024;
const WIN_H: u16 = 768;
const KEY_ESCAPE: u32 = 0xff1b;

const GREEN: Srgb = Srgb::new(34, 197, 94);
const BLUE: Srgb = Srgb::new(59, 130, 246);
const CYAN: Srgb = Srgb::new(34, 211, 238);
const GREY_DIM: Srgb = Srgb::new(200, 200, 200);

/// Live memory figures from /proc/meminfo. "Used" follows the `free`
/// convention: total - free - buffers - cached.
#[derive(Default, Clone, Copy)]
struct MemInfo {
    free_gib: f64,
    avail_gib: f64,
    cached_gib: f64,
    buffers_gib: f64,
    used_gib: f64,
    used_pct: f64,
    cached_pct: f64,
    swap_pct: f64,
}

fn read_meminfo() -> Option<MemInfo> {
    let text = fs::read_to_string("/proc/meminfo").ok()?;
    let mut total = 0f64;
    let mut free_kb = 0f64;
    let mut avail = 0f64;
    let mut cached = 0f64;
    let mut buffers = 0f64;
    let mut swap_total = 0f64;
    let mut swap_free = 0f64;
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let key = parts.next().unwrap_or("");
        let val: f64 = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
        match key {
            "MemTotal:" => total = val,
            "MemFree:" => free_kb = val,
            "MemAvailable:" => avail = val,
            "Cached:" => cached = val,
            "Buffers:" => buffers = val,
            "SwapTotal:" => swap_total = val,
            "SwapFree:" => swap_free = val,
            _ => {}
        }
    }
    if total <= 0.0 {
        return None;
    }
    let gib = 1024.0 * 1024.0;
    let used_gib = ((total - free_kb - buffers - cached) / gib).max(0.0);
    let total_gib = total / gib;
    let swap_used_gib = ((swap_total - swap_free) / gib).max(0.0);
    Some(MemInfo {
        free_gib: free_kb / gib,
        avail_gib: avail / gib,
        cached_gib: cached / gib,
        buffers_gib: buffers / gib,
        used_gib,
        used_pct: used_gib / total_gib * 100.0,
        cached_pct: cached / gib / total_gib * 100.0,
        swap_pct: if swap_total > 0.0 {
            swap_used_gib / (swap_total / gib) * 100.0
        } else {
            0.0
        },
    })
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("monitor_memory_monitor: {}", e);
            ExitCode::from(1)
        }
    }
}

fn run() -> Result<i32, Box<dyn std::error::Error>> {
    let x = X11::connect()?;
    let font = x.open_font(&[FONT_DEFAULT, "fixed"])?;
    let title = "Memory Monitor - monitor";
    let event_mask = EventMask::EXPOSURE
        | EventMask::KEY_PRESS
        | EventMask::STRUCTURE_NOTIFY
        | EventMask::BUTTON_PRESS
        | EventMask::BUTTON_RELEASE
        | EventMask::POINTER_MOTION;
    let (win, gc) = x.create_window(100, 100, WIN_W, WIN_H, title, event_mask)?;

    let mut styles = StyleManager::new();
    register_styles(&mut styles);

    // -- widgets (live setters only; seeded demo data is replaced) --
    let mut sysbox = MonitorWidget::new("MEMORY", "SysBox", 16, 16, 500, 190);
    sysbox.title = "MEMORY".to_string();
    sysbox.unit = "%".to_string();
    sysbox.set_range(0.0, 100.0);
    sysbox.series.clear();
    sysbox.add_series("Memory %");

    let mut donut_mem = MonitorWidget::new("Memory used", "DonutGauge", 532, 16, 230, 190);
    donut_mem.set_range(0.0, 100.0);
    let mut donut_swap = MonitorWidget::new("Swap used", "DonutGauge", 778, 16, 230, 190);
    donut_swap.set_range(0.0, 100.0);

    let mut stack = MonitorWidget::new("Memory", "StackBar", 16, 222, 992, 170);

    let mut history = MonitorWidget::new("Memory history", "HistoryGraph", 16, 408, 992, 200);
    history.set_range(0.0, 100.0);
    history.series.clear();
    history.add_series("Used %");
    history.add_series("Cached %");

    let mut bar_mem = MonitorWidget::new("Memory used", "UsageBar", 16, 624, 992, 36);
    bar_mem.set_text("Memory used");
    bar_mem.set_range(0.0, 100.0);
    let mut bar_cached = MonitorWidget::new("Cached", "UsageBar", 16, 664, 992, 36);
    bar_cached.set_text("Cached");
    bar_cached.set_range(0.0, 100.0);
    let mut bar_swap = MonitorWidget::new("Swap used", "UsageBar", 16, 704, 992, 36);
    bar_swap.set_text("Swap used");
    bar_swap.set_range(0.0, 100.0);

    let ctx = DrawCtx::new(&x, win, gc, font);
    ctx.bind_font();
    let mut target = CtxTarget::new(&ctx);
    if !styles.resolve_font("default", &mut target) && !styles.resolve_font("dark", &mut target)
    {
        eprintln!("monitor_memory_monitor: warning: no font resolved, labels will be blank");
    }

    // -- live tick: feed /proc/meminfo into every widget, then redraw --
    let tick = |sysbox: &mut MonitorWidget,
                    donut_mem: &mut MonitorWidget,
                    donut_swap: &mut MonitorWidget,
                    stack: &mut MonitorWidget,
                    history: &mut MonitorWidget,
                    bar_mem: &mut MonitorWidget,
                    bar_cached: &mut MonitorWidget,
                    bar_swap: &mut MonitorWidget,
                    ctx: &DrawCtx,
                    target: &mut CtxTarget,
                    styles: &mut StyleManager| {
        let Some(m) = read_meminfo() else {
            return;
        };
        sysbox.set_value(m.used_pct);
        sysbox.push_value(m.used_pct);
        donut_mem.set_value(m.used_pct);
        donut_swap.set_value(m.swap_pct);
        stack.set_segments(vec![
            Segment { label: "used", value: m.used_gib, color: GREEN },
            Segment { label: "cached", value: m.cached_gib, color: BLUE },
            Segment { label: "buffers", value: m.buffers_gib, color: CYAN },
            Segment { label: "free", value: m.free_gib, color: GREY_DIM },
        ]);
        stack.state.name = format!("Memory - avail {:.1} GiB", m.avail_gib);
        history.push_sample(0, m.used_pct);
        history.push_sample(1, m.cached_pct);
        bar_mem.set_value(m.used_pct);
        bar_cached.set_value(m.cached_pct);
        bar_swap.set_value(m.swap_pct);
        ctx.clear(255, 255, 255, WIN_W, WIN_H);
        sysbox.draw(target, styles);
        donut_mem.draw(target, styles);
        donut_swap.draw(target, styles);
        stack.draw(target, styles);
        history.draw(target, styles);
        bar_mem.draw(target, styles);
        bar_cached.draw(target, styles);
        bar_swap.draw(target, styles);
        ctx.flush();
    };

    // First live sample, then flush the SysBox's seeded demo history
    // (60 samples) with the live value so the mini-graph is real data
    // from the first paint, not the demo sine wave.
    if let Some(m) = read_meminfo() {
        for _ in 0..60 {
            sysbox.set_value(m.used_pct);
            sysbox.push_value(m.used_pct);
        }
    }
    tick(
        &mut sysbox,
        &mut donut_mem,
        &mut donut_swap,
        &mut stack,
        &mut history,
        &mut bar_mem,
        &mut bar_cached,
        &mut bar_swap,
        &ctx,
        &mut target,
        &mut styles,
    );

    let mut last_tick = Instant::now();
    loop {
        if last_tick.elapsed() >= Duration::from_millis(500) {
            tick(
                &mut sysbox,
                &mut donut_mem,
                &mut donut_swap,
                &mut stack,
                &mut history,
                &mut bar_mem,
                &mut bar_cached,
                &mut bar_swap,
                &ctx,
                &mut target,
                &mut styles,
            );
            last_tick = Instant::now();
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
                ctx.clear(255, 255, 255, WIN_W, WIN_H);
                sysbox.draw(&mut target, &mut styles);
                donut_mem.draw(&mut target, &mut styles);
                donut_swap.draw(&mut target, &mut styles);
                stack.draw(&mut target, &mut styles);
                history.draw(&mut target, &mut styles);
                bar_mem.draw(&mut target, &mut styles);
                bar_cached.draw(&mut target, &mut styles);
                bar_swap.draw(&mut target, &mut styles);
                ctx.flush();
            }
            Event::ButtonPress(ev) => {
                handled = sysbox.on_button_press(ev.event_x as i32, ev.event_y as i32, ev.detail as u32)
                    || donut_mem.on_button_press(ev.event_x as i32, ev.event_y as i32, ev.detail as u32)
                    || donut_swap.on_button_press(ev.event_x as i32, ev.event_y as i32, ev.detail as u32)
                    || stack.on_button_press(ev.event_x as i32, ev.event_y as i32, ev.detail as u32)
                    || history.on_button_press(ev.event_x as i32, ev.event_y as i32, ev.detail as u32)
                    || bar_mem.on_button_press(ev.event_x as i32, ev.event_y as i32, ev.detail as u32)
                    || bar_cached.on_button_press(ev.event_x as i32, ev.event_y as i32, ev.detail as u32)
                    || bar_swap.on_button_press(ev.event_x as i32, ev.event_y as i32, ev.detail as u32);
            }
            Event::ButtonRelease(ev) => {
                handled = sysbox.on_button_release(ev.event_x as i32, ev.event_y as i32, ev.detail as u32)
                    || donut_mem.on_button_release(ev.event_x as i32, ev.event_y as i32, ev.detail as u32)
                    || donut_swap.on_button_release(ev.event_x as i32, ev.event_y as i32, ev.detail as u32)
                    || stack.on_button_release(ev.event_x as i32, ev.event_y as i32, ev.detail as u32)
                    || history.on_button_release(ev.event_x as i32, ev.event_y as i32, ev.detail as u32)
                    || bar_mem.on_button_release(ev.event_x as i32, ev.event_y as i32, ev.detail as u32)
                    || bar_cached.on_button_release(ev.event_x as i32, ev.event_y as i32, ev.detail as u32)
                    || bar_swap.on_button_release(ev.event_x as i32, ev.event_y as i32, ev.detail as u32);
            }
            Event::MotionNotify(ev) => {
                handled = sysbox.on_motion(ev.event_x as i32, ev.event_y as i32)
                    || donut_mem.on_motion(ev.event_x as i32, ev.event_y as i32)
                    || donut_swap.on_motion(ev.event_x as i32, ev.event_y as i32)
                    || stack.on_motion(ev.event_x as i32, ev.event_y as i32)
                    || history.on_motion(ev.event_x as i32, ev.event_y as i32)
                    || bar_mem.on_motion(ev.event_x as i32, ev.event_y as i32)
                    || bar_cached.on_motion(ev.event_x as i32, ev.event_y as i32)
                    || bar_swap.on_motion(ev.event_x as i32, ev.event_y as i32);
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
                handled = sysbox.on_key(xframe_widgets::Key::from_keysym(keysym, text), text)
                    || donut_mem.on_key(xframe_widgets::Key::from_keysym(keysym, text), text)
                    || donut_swap.on_key(xframe_widgets::Key::from_keysym(keysym, text), text)
                    || stack.on_key(xframe_widgets::Key::from_keysym(keysym, text), text)
                    || history.on_key(xframe_widgets::Key::from_keysym(keysym, text), text)
                    || bar_mem.on_key(xframe_widgets::Key::from_keysym(keysym, text), text)
                    || bar_cached.on_key(xframe_widgets::Key::from_keysym(keysym, text), text)
                    || bar_swap.on_key(xframe_widgets::Key::from_keysym(keysym, text), text);
            }
            Event::ClientMessage(ev)
                if ev.type_ == x.wm_protocols && ev.data.as_data32()[0] == x.wm_delete =>
            {
                break;
            }
            _ => {}
        }
        if handled {
            ctx.clear(255, 255, 255, WIN_W, WIN_H);
            sysbox.draw(&mut target, &mut styles);
            donut_mem.draw(&mut target, &mut styles);
            donut_swap.draw(&mut target, &mut styles);
            stack.draw(&mut target, &mut styles);
            history.draw(&mut target, &mut styles);
            bar_mem.draw(&mut target, &mut styles);
            bar_cached.draw(&mut target, &mut styles);
            bar_swap.draw(&mut target, &mut styles);
            ctx.flush();
        }
    }
    Ok(0)
}
