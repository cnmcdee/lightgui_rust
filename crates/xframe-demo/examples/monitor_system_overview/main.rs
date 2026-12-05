//! System Overview - monitor app (Stage 2, btop-widget project).
//!
//! One 1024x768 window: four `XSysBox` composites (CPU / MEM / NET /
//! DISK), one `XLoadBadge` (live load averages + uptime), two
//! `XDonutGauge`s (CPU, Disk) and three `XUsageBar`s (Memory, Disk,
//! Network). All values are read live from `/proc` (`stat`, `meminfo`,
//! `net/dev`, `loadavg`, `uptime`) and `df -k /`, refreshed every
//! 500 ms. The seeded demo history is cleared at startup, so the
//! SysBox graphs show live ticks only.
//!
//! Run it from the workspace root:
//!     cargo run -p xframe-demo --example monitor_system_overview
//! Press Esc or `q`, or close the window, to quit.

use std::fs;
use std::process::{Command, ExitCode};
use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::protocol::Event;
use xframe_common::style::FONT_DEFAULT;
use xframe_common::target::CtxTarget;
use xframe_common::x11::{DrawCtx, X11};
use xframe_core::StyleManager;
use xframe_demo::register_styles;
use xframe_widgets::{MonitorWidget, Widget};

const WIN_W: u16 = 1024;
const WIN_H: u16 = 768;
const KEY_ESCAPE: u32 = 0xff1b;

// ---------------------------------------------------------------------------
// Live data from /proc
// ---------------------------------------------------------------------------

#[derive(Default)]
struct LiveData {
    cpu_pct: f64,
    mem_pct: f64,
    net_kbps: f64,
    disk_pct: f64,
    load1: f64,
    load5: f64,
    load15: f64,
    uptime_secs: u64,
}

#[derive(Default)]
struct Sampler {
    prev_idle: u64,
    prev_total: u64,
    prev_rx: u64,
    prev_instant: Option<Instant>,
}

fn read_cpu(s: &mut Sampler) -> Option<f64> {
    let stat = fs::read_to_string("/proc/stat").ok()?;
    let line = stat.lines().next()?;
    let mut it = line.split_whitespace().skip(1).map(|v| v.parse::<u64>().ok());
    let nums: Vec<u64> = (0..8).map(|_| it.next().flatten()).collect::<Option<Vec<_>>>()?;
    let idle_now = nums[3] + nums[4];
    let total_now: u64 = nums.iter().sum();
    if s.prev_total == 0 {
        s.prev_idle = idle_now;
        s.prev_total = total_now;
        return None;
    }
    let d_total = total_now.saturating_sub(s.prev_total);
    let d_idle = idle_now.saturating_sub(s.prev_idle);
    s.prev_idle = idle_now;
    s.prev_total = total_now;
    if d_total == 0 {
        return None;
    }
    Some(100.0 * (1.0 - d_idle as f64 / d_total as f64))
}

fn read_mem() -> Option<f64> {
    let meminfo = fs::read_to_string("/proc/meminfo").ok()?;
    let mut total = 0u64;
    let mut avail = 0u64;
    for line in meminfo.lines() {
        let mut parts = line.split_whitespace();
        match parts.next() {
            Some("MemTotal:") => total = parts.next()?.parse().ok()?,
            Some("MemAvailable:") => avail = parts.next()?.parse().ok()?,
            _ => {}
        }
    }
    if total == 0 {
        return None;
    }
    Some(100.0 * (1.0 - avail as f64 / total as f64))
}

fn read_net(s: &mut Sampler) -> Option<f64> {
    let dev = fs::read_to_string("/proc/net/dev").ok()?;
    let mut rx_total = 0u64;
    for line in dev.lines().skip(2) {
        let mut parts = line.split(':');
        let iface = parts.next()?.trim();
        if iface == "lo" {
            continue;
        }
        let fields: Vec<&str> = parts.next()?.split_whitespace().collect();
        rx_total += fields.first()?.parse::<u64>().ok()?;
    }
    let now = Instant::now();
    let prev = s.prev_instant.replace(now)?;
    let dt = now.duration_since(prev).as_secs_f64();
    if dt <= 0.0 {
        return None;
    }
    let out = (rx_total.saturating_sub(s.prev_rx)) as f64 / dt / 1024.0;
    s.prev_rx = rx_total;
    Some(out)
}

fn read_disk() -> Option<f64> {
    // `df -k /`: second line is `fs 1K-blocks Used Available Use% /`.
    let out = Command::new("df").arg("-k").arg("/").output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().nth(1)?;
    let fields: Vec<&str> = line.split_whitespace().collect();
    let pct = fields.get(4)?.trim_end_matches('%').parse::<f64>().ok()?;
    Some(pct)
}

fn read_load(d: &mut LiveData) {
    if let Ok(s) = fs::read_to_string("/proc/loadavg") {
        let mut it = s.split_whitespace();
        d.load1 = it.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
        d.load5 = it.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
        d.load15 = it.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
    }
    if let Ok(s) = fs::read_to_string("/proc/uptime") {
        d.uptime_secs = s
            .split_whitespace()
            .next()
            .and_then(|v| v.parse::<f64>().ok())
            .map(|v| v as u64)
            .unwrap_or(0);
    }
}

fn sample(s: &mut Sampler, d: &mut LiveData) {
    if let Some(v) = read_cpu(s) {
        d.cpu_pct = v;
    }
    if let Some(v) = read_mem() {
        d.mem_pct = v;
    }
    if let Some(v) = read_net(s) {
        d.net_kbps = v;
    }
    if let Some(v) = read_disk() {
        d.disk_pct = v;
    }
    read_load(d);
}

/// A SysBox with its seeded demo history replaced by an empty live series.
fn sysbox(name: &str, title: &str, unit: &str, max: f64, x: i32, y: i32, w: i32, h: i32) -> MonitorWidget {
    let mut m = MonitorWidget::new(name, "SysBox", x, y, w, h);
    m.title = title.to_string();
    m.unit = unit.to_string();
    m.state.max = max;
    m.series.clear();
    m.add_series(title);
    m
}

fn main() -> ExitCode {
    let x = match X11::connect() {
        Ok(x) => x,
        Err(e) => {
            eprintln!("monitor_system_overview: {}", e);
            return ExitCode::from(1);
        }
    };
    let font = match x.open_font(&[FONT_DEFAULT, "fixed"]) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("monitor_system_overview: {}", e);
            return ExitCode::from(1);
        }
    };
    let event_mask = EventMask::EXPOSURE
        | EventMask::KEY_PRESS
        | EventMask::STRUCTURE_NOTIFY
        | EventMask::BUTTON_PRESS
        | EventMask::BUTTON_RELEASE
        | EventMask::POINTER_MOTION;
    let (win, gc) = match x.create_window(100, 100, WIN_W, WIN_H, "System Overview - monitor", event_mask) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("monitor_system_overview: {}", e);
            return ExitCode::from(1);
        }
    };

    let mut styles = StyleManager::new();
    register_styles(&mut styles);

    // Row 0: load badge across the top (84px: loads / labels / uptime rows).
    let mut badge = MonitorWidget::new("badge", "LoadBadge", 16, 12, 992, 84);
    // Rows 1-2: 2x2 grid of system boxes.
    let mut cpu = sysbox("cpu", "CPU", "%", 100.0, 16, 108, 488, 200);
    let mut mem = sysbox("mem", "MEM", "%", 100.0, 520, 108, 488, 200);
    let mut net = sysbox("net", "NET", " KB/s", 1000.0, 16, 320, 488, 200);
    let mut disk = sysbox("disk", "DISK /", "%", 100.0, 520, 320, 488, 200);
    // Row 3: donut gauges + usage bars.
    let mut donut_cpu = MonitorWidget::new("CPU", "DonutGauge", 16, 532, 180, 180);
    let mut donut_disk = MonitorWidget::new("Disk /", "DonutGauge", 212, 532, 180, 180);
    let mut bar_mem = MonitorWidget::new("bar_mem", "UsageBar", 408, 532, 600, 44);
    bar_mem.set_text("Memory");
    let mut bar_disk = MonitorWidget::new("bar_disk", "UsageBar", 408, 596, 600, 44);
    bar_disk.set_text("Disk /");
    let mut bar_net = MonitorWidget::new("bar_net", "UsageBar", 408, 660, 600, 44);
    bar_net.set_text("Network KB/s");
    bar_net.set_range(0.0, 1000.0);

    let ctx = DrawCtx::new(&x, win, gc, font);
    ctx.bind_font();
    let mut target = CtxTarget::new(&ctx);
    if !styles.resolve_font("default", &mut target) && !styles.resolve_font("dark", &mut target) {
        eprintln!("monitor_system_overview: warning: no font resolved, labels will be blank");
    }

    let mut sampler = Sampler::default();
    let mut data = LiveData::default();
    sample(&mut sampler, &mut data);

    // `push` = one live tick: value + history sample for the SysBoxes.
    let push = |cpu: &mut MonitorWidget,
                mem: &mut MonitorWidget,
                net: &mut MonitorWidget,
                disk: &mut MonitorWidget,
                badge: &mut MonitorWidget,
                donut_cpu: &mut MonitorWidget,
                donut_disk: &mut MonitorWidget,
                bar_mem: &mut MonitorWidget,
                bar_disk: &mut MonitorWidget,
                bar_net: &mut MonitorWidget,
                d: &LiveData| {
        cpu.push_value(d.cpu_pct);
        cpu.set_value(d.cpu_pct);
        mem.push_value(d.mem_pct);
        mem.set_value(d.mem_pct);
        net.push_value(d.net_kbps);
        net.set_value(d.net_kbps);
        disk.push_value(d.disk_pct);
        disk.set_value(d.disk_pct);
        badge.set_loads([d.load1, d.load5, d.load15], d.uptime_secs);
        donut_cpu.set_value(d.cpu_pct);
        donut_disk.set_value(d.disk_pct);
        bar_mem.set_value(d.mem_pct);
        bar_disk.set_value(d.disk_pct);
        bar_net.set_value(d.net_kbps);
    };
    push(
        &mut cpu, &mut mem, &mut net, &mut disk, &mut badge, &mut donut_cpu, &mut donut_disk,
        &mut bar_mem, &mut bar_disk, &mut bar_net, &data,
    );

    let redraw = |cpu: &MonitorWidget,
                  mem: &MonitorWidget,
                  net: &MonitorWidget,
                  disk: &MonitorWidget,
                  badge: &MonitorWidget,
                  donut_cpu: &MonitorWidget,
                  donut_disk: &MonitorWidget,
                  bar_mem: &MonitorWidget,
                  bar_disk: &MonitorWidget,
                  bar_net: &MonitorWidget,
                  ctx: &DrawCtx,
                  target: &mut CtxTarget,
                  styles: &mut StyleManager| {
        ctx.clear(255, 255, 255, WIN_W, WIN_H);
        badge.draw(target, styles);
        cpu.draw(target, styles);
        mem.draw(target, styles);
        net.draw(target, styles);
        disk.draw(target, styles);
        donut_cpu.draw(target, styles);
        donut_disk.draw(target, styles);
        bar_mem.draw(target, styles);
        bar_disk.draw(target, styles);
        bar_net.draw(target, styles);
        ctx.flush();
    };
    redraw(
        &cpu, &mem, &net, &disk, &badge, &donut_cpu, &donut_disk, &bar_mem, &bar_disk, &bar_net,
        &ctx, &mut target, &mut styles,
    );

    let mut last_tick = Instant::now();
    loop {
        if last_tick.elapsed() >= Duration::from_millis(500) {
            last_tick = Instant::now();
            sample(&mut sampler, &mut data);
            push(
                &mut cpu, &mut mem, &mut net, &mut disk, &mut badge, &mut donut_cpu,
                &mut donut_disk, &mut bar_mem, &mut bar_disk, &mut bar_net, &data,
            );
            redraw(
                &cpu, &mem, &net, &disk, &badge, &donut_cpu, &donut_disk, &bar_mem, &bar_disk,
                &mut bar_net, &ctx, &mut target, &mut styles,
            );
        }
        let ev = match x.conn.poll_for_event() {
            Ok(ev) => ev,
            Err(e) => {
                eprintln!("monitor_system_overview: {}", e);
                break;
            }
        };
        let Some(ev) = ev else {
            std::thread::sleep(Duration::from_millis(10));
            continue;
        };
        let mut handled = false;
        match ev {
            Event::Expose(_) => {
                redraw(
                    &cpu, &mem, &net, &disk, &badge, &donut_cpu, &donut_disk, &bar_mem,
                    &bar_disk, &bar_net, &ctx, &mut target, &mut styles,
                );
            }
            Event::ButtonPress(ev) => {
                handled = badge.on_button_press(ev.event_x as i32, ev.event_y as i32, ev.detail as u32)
                    || cpu.on_button_press(ev.event_x as i32, ev.event_y as i32, ev.detail as u32)
                    || mem.on_button_press(ev.event_x as i32, ev.event_y as i32, ev.detail as u32)
                    || net.on_button_press(ev.event_x as i32, ev.event_y as i32, ev.detail as u32)
                    || disk.on_button_press(ev.event_x as i32, ev.event_y as i32, ev.detail as u32);
            }
            Event::ButtonRelease(ev) => {
                handled = badge.on_button_release(ev.event_x as i32, ev.event_y as i32, ev.detail as u32)
                    || cpu.on_button_release(ev.event_x as i32, ev.event_y as i32, ev.detail as u32);
            }
            Event::MotionNotify(ev) => {
                handled = badge.on_motion(ev.event_x as i32, ev.event_y as i32)
                    || cpu.on_motion(ev.event_x as i32, ev.event_y as i32);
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
        if handled {
            redraw(
                &cpu, &mem, &net, &disk, &badge, &donut_cpu, &donut_disk, &bar_mem, &bar_disk,
                &mut bar_net, &ctx, &mut target, &mut styles,
            );
        }
    }
    ExitCode::from(0)
}
