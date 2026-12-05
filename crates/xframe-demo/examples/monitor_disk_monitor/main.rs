//! Disk Monitor — monitor (Rust / XFrame, `xframe-demo` example).
//!
//! Run it from the workspace root:
//!     cargo run -p xframe-demo --example monitor_disk_monitor
//!
//! One 1024x768 window: a live `MonitorWidget` UsageBar per disk
//! mount (`/proc/mounts` + `statvfs`), a StackBar splitting the
//! largest mount into Used / Free (GiB), and a HistoryGraph of disk
//! read/write throughput in MB/s (`/proc/diskstats`, sectors
//! differenced once a second). Refreshes every second; Esc / `q` /
//! window-close quits. Seeded demo series/segments are cleared on
//! construction so only live data is shown.
//!
//! XSysBox is deliberately NOT used: it has no clear-history API and
//! its constructor seeds 60 demo samples, so it cannot show live
//! disk data without the seeded demo leaking into the history.

use std::collections::HashSet;
use std::ffi::CString;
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

struct Mount {
    point: String,
    base: String,
    total_gib: f64,
    used_gib: f64,
    free_gib: f64,
    pct: f64,
}

/// Strip a partition suffix: sda2 -> sda, nvme0n1p2 -> nvme0n1.
fn base_device(dev: &str) -> String {
    let mut name = dev.rsplit('/').next().unwrap_or(dev).to_string();
    while name.ends_with(|c: char| c.is_ascii_digit()) {
        name.pop();
    }
    if name.ends_with('p')
        && name.len() >= 2
        && name.as_bytes()[name.len() - 2].is_ascii_digit()
    {
        name.pop();
    }
    name
}

fn real_fs(fs: &str) -> bool {
    matches!(fs, "ext4" | "xfs" | "btrfs")
}

fn statvfs_gib(point: &str) -> Option<(f64, f64, f64)> {
    let c = CString::new(point).ok()?;
    let mut sv: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut sv) } != 0 {
        return None;
    }
    let total = sv.f_blocks as f64 * sv.f_frsize as f64;
    let free = sv.f_bfree as f64 * sv.f_frsize as f64;
    let gib = 1_073_741_824.0;
    Some((total / gib, (total - free) / gib, free / gib))
}

/// Live mounts (real on-disk filesystems, max 4), with statvfs sizes.
fn read_mounts() -> Vec<Mount> {
    let mut mounts = Vec::new();
    let Ok(text) = fs::read_to_string("/proc/mounts") else {
        return mounts;
    };
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 3 || !real_fs(f[2]) {
            continue;
        }
        if mounts.iter().any(|m: &Mount| m.point == f[1]) {
            continue;
        }
        let Some((total, used, free)) = statvfs_gib(f[1]) else {
            continue;
        };
        mounts.push(Mount {
            point: f[1].to_string(),
            base: base_device(f[0]),
            total_gib: total,
            used_gib: used,
            free_gib: free,
            pct: if total > 0.0 { used / total * 100.0 } else { 0.0 },
        });
        if mounts.len() >= 4 {
            break;
        }
    }
    mounts
}

/// (read_sectors, write_sectors) summed over the backing disks.
fn read_io(mounts: &[Mount]) -> Option<(u64, u64)> {
    let text = fs::read_to_string("/proc/diskstats").ok()?;
    let bases: HashSet<&str> = mounts.iter().map(|m| m.base.as_str()).collect();
    let (mut rd, mut wr) = (0u64, 0u64);
    let mut ok = false;
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 10 || !bases.contains(f[2]) {
            continue;
        }
        rd += f[5].parse::<u64>().unwrap_or(0);
        wr += f[9].parse::<u64>().unwrap_or(0);
        ok = true;
    }
    if ok {
        Some((rd, wr))
    } else {
        None
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("monitor_disk_monitor: {}", e);
            ExitCode::from(1)
        }
    }
}

fn run() -> Result<i32, Box<dyn std::error::Error>> {
    let x = X11::connect()?;
    let font = x.open_font(&[FONT_DEFAULT, "fixed"])?;
    let title = "Disk Monitor - monitor";
    let event_mask = EventMask::EXPOSURE
        | EventMask::KEY_PRESS
        | EventMask::STRUCTURE_NOTIFY
        | EventMask::BUTTON_PRESS
        | EventMask::BUTTON_RELEASE
        | EventMask::POINTER_MOTION;
    let (win, gc) = x.create_window(100, 100, WIN_W, WIN_H, title, event_mask)?;

    let mut styles = StyleManager::new();
    register_styles(&mut styles);

    // Live mount list (fixed at startup; mounts rarely change).
    let mut mounts = read_mounts();
    if mounts.is_empty() {
        mounts.push(Mount {
            point: "/".into(),
            base: String::new(),
            total_gib: 0.0,
            used_gib: 0.0,
            free_gib: 0.0,
            pct: 0.0,
        });
    }
    let n = mounts.len();

    // Layout: usage bars on top, stack bar, history graph fills the rest.
    let margin = 16i32;
    let bar_h = 44i32;
    let bar_gap = 8i32;
    let stack_h = 170i32;
    let stack_y = margin + n as i32 * (bar_h + bar_gap) + 8;
    let hist_y = stack_y + stack_h + 8;
    let hist_h = WIN_H as i32 - margin - hist_y;
    let col_w = WIN_W as i32 - 2 * margin;

    let mut bars: Vec<MonitorWidget> = Vec::new();
    for (i, m) in mounts.iter().enumerate() {
        let mut b = MonitorWidget::new(
            &format!("UsageBar_{}", i),
            "UsageBar",
            margin,
            margin + i as i32 * (bar_h + bar_gap),
            col_w,
            bar_h,
        );
        b.set_text(&format!("{}  {:.0} GiB", m.point, m.total_gib));
        b.set_value(m.pct);
        bars.push(b);
    }

    // NOTE: HistoryGraph/StackBar headers draw state.name (not
    // state.text — only UsageBar prefers text), so the title goes in
    // the construction name. state.max == state.min selects the
    // history graph's auto-range from the data (the seed is 0..100,
    // which would clip IO spikes above 100 MB/s).
    let mut stack = MonitorWidget::new("/ disk usage", "StackBar", margin, stack_y, col_w, stack_h);
    stack.set_segments(vec![
        Segment {
            label: "Used",
            value: mounts[0].used_gib,
            color: Srgb::new(0, 150, 60),
        },
        Segment {
            label: "Free",
            value: mounts[0].free_gib,
            color: Srgb::new(200, 200, 200),
        },
    ]);

    let mut hist = MonitorWidget::new(
        "Disk IO - MB/s (read / write)",
        "HistoryGraph",
        margin,
        hist_y,
        col_w,
        hist_h,
    );
    hist.state.min = 0.0;
    hist.state.max = 0.0; // auto-range from the data
    hist.series.clear(); // drop the constructor's seeded demo series
    hist.add_series("Read MB/s");
    hist.add_series("Write MB/s");

    let ctx = DrawCtx::new(&x, win, gc, font);
    ctx.bind_font();
    let mut target = CtxTarget::new(&ctx);
    if !styles.resolve_font("default", &mut target) && !styles.resolve_font("dark", &mut target) {
        eprintln!("monitor_disk_monitor: warning: no font resolved, labels will be blank");
    }

    let redraw = |bars: &mut [MonitorWidget],
                      stack: &MonitorWidget,
                      hist: &MonitorWidget,
                      ctx: &DrawCtx,
                      target: &mut CtxTarget,
                      styles: &mut StyleManager| {
        ctx.clear(255, 255, 255, WIN_W, WIN_H);
        for b in bars.iter() {
            b.draw(target, styles);
        }
        stack.draw(target, styles);
        hist.draw(target, styles);
        ctx.flush();
    };

    let mut prev_io = read_io(&mounts);
    let refresh = |bars: &mut [MonitorWidget],
                       stack: &mut MonitorWidget,
                       hist: &mut MonitorWidget,
                       mounts: &mut [Mount],
                       prev_io: &mut Option<(u64, u64)>| {
        let live = read_mounts();
        for (i, m) in mounts.iter_mut().enumerate() {
            if i >= live.len() {
                break;
            }
            m.total_gib = live[i].total_gib;
            m.used_gib = live[i].used_gib;
            m.free_gib = live[i].free_gib;
            m.pct = live[i].pct;
            bars[i].set_value(m.pct);
        }
        stack.set_segments(vec![
            Segment {
                label: "Used",
                value: mounts[0].used_gib,
                color: Srgb::new(0, 150, 60),
            },
            Segment {
                label: "Free",
                value: mounts[0].free_gib,
                color: Srgb::new(200, 200, 200),
            },
        ]);
        // 1 s tick, 512-byte sectors -> MB/s.
        if let Some((rd, wr)) = read_io(mounts) {
            if let Some((prd, pwr)) = *prev_io {
                hist.push_sample(0, (rd.wrapping_sub(prd)) as f64 * 512.0 / 1e6);
                hist.push_sample(1, (wr.wrapping_sub(pwr)) as f64 * 512.0 / 1e6);
            }
            *prev_io = Some((rd, wr));
        }
    };

    refresh(&mut bars, &mut stack, &mut hist, &mut mounts, &mut prev_io);
    redraw(&mut bars, &stack, &hist, &ctx, &mut target, &mut styles);

    let mut last_tick = Instant::now();
    loop {
        let ev = match x.conn.poll_for_event()? {
            Some(ev) => ev,
            None => {
                std::thread::sleep(Duration::from_millis(10));
                if last_tick.elapsed() >= Duration::from_secs(1) {
                    last_tick = Instant::now();
                    refresh(&mut bars, &mut stack, &mut hist, &mut mounts, &mut prev_io);
                    redraw(&mut bars, &stack, &hist, &ctx, &mut target, &mut styles);
                }
                continue;
            }
        };
        match ev {
            Event::Expose(_) => {
                redraw(&mut bars, &stack, &hist, &ctx, &mut target, &mut styles);
            }
            Event::KeyPress(ev) => {
                let keysym = x.keysym_for_keycode(ev.detail);
                if keysym == KEY_ESCAPE || keysym == b'q' as u32 {
                    break;
                }
            }
            Event::ClientMessage(ev)
                if ev.type_ == x.wm_protocols && ev.data.as_data32()[0] == x.wm_delete =>
            {
                break;
            }
            _ => {}
        }
    }
    Ok(0)
}
