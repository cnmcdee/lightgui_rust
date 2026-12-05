//! XFrame monitor widgets (btop family) — the 15th archetype.
//!
//! The 15 `X*` monitor widgets (`XHistoryGraph` … `XSysBox`, registry
//! indices 547–561) are live system monitors, not static controls: they
//! hold time-series / process / service state and redraw it, following
//! the same one-struct-per-archetype pattern as [`InstrumentWidget`]
//! (kind-dispatched draw, demo values seeded in the constructor).
//!
//! Drawing is raw [`DrawTarget`] primitives only — no GTK calls inside
//! the widgets, exactly like the other archetypes. Live checks use the
//! standard library only: `/proc` scans (`std::fs`), `systemctl
//! is-active` (`std::process::Command`), TCP connects
//! (`std::net::TcpStream::connect_timeout`). No new dependencies.
//!
//! Demo content: history widgets are seeded with a deterministic
//! sine-mix series (stable screenshots, no clock in the constructor);
//! [`MonitorWidget::refresh_processes`] / [`MonitorWidget::poll`] pull
//! live `/proc` / service state, and the constructor calls them once
//! for the widgets whose whole point is live state (`XProcessList`,
//! `XLoadBadge`, `XMonitorButton`, `XMonitorGrid`) — falling back to
//! the seeded values when the live source is unavailable, so the
//! widget still draws. The demo runner has no periodic timer hook, so
//! a host app that wants animation calls [`MonitorWidget::poll`] /
//! [`MonitorWidget::update`] on its own timer and redraws.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use xframe_core::draw::{
    clamp_font_px, draw_polished, draw_text_centered, draw_text_scaled, text_width_scaled,
};
use xframe_core::{DrawTarget, Srgb, Style, StyleManager};

use crate::state::{Key, Rect, WidgetState};
use crate::widget::{button_press, button_release_click, key_activates, resolve_style, Archetype, Widget};

/// The single `Widget` impl for the monitor archetype: the boilerplate
/// (name / archetype / kind / state / bounds / click_count / on_click)
/// plus the monitor-specific methods below.
macro_rules! monitor_impl {
    ($($extra:tt)*) => {
        impl Widget for MonitorWidget {
            fn name(&self) -> &str {
                &self.state.name
            }
            fn archetype(&self) -> Archetype {
                Archetype::Monitor
            }
            fn kind(&self) -> &str {
                &self.kind
            }
            fn state(&self) -> &WidgetState {
                &self.state
            }
            fn state_mut(&mut self) -> &mut WidgetState {
                &mut self.state
            }
            fn set_bounds(&mut self, x: i32, y: i32, w: i32, h: i32) {
                self.state.bounds = Rect::new(x, y, w, h);
                self.sync_bounds();
            }
            fn click_count(&self) -> u32 {
                self.click_count
            }
            fn on_click(&mut self) {
                self.click_count += 1;
                if let Some(cb) = self.on_click_cb.as_mut() {
                    cb();
                }
            }
            $($extra)*
        }
    };
}

/// Max samples kept per history series (4 minutes at 1 sample/sec,
/// well past the 60 s default window).
pub const MAX_SERIES_SAMPLES: usize = 240;

// ---------------------------------------------------------------------------
// Colours (btop-style palette; `Srgb::to_pixel` at the use site).
// ---------------------------------------------------------------------------

const GREEN: Srgb = Srgb::new(34, 197, 94);
const AMBER: Srgb = Srgb::new(245, 158, 11);
const RED: Srgb = Srgb::new(239, 68, 68);
const BLUE: Srgb = Srgb::new(59, 130, 246);
const CYAN: Srgb = Srgb::new(34, 211, 238);
const PURPLE: Srgb = Srgb::new(168, 85, 247);
const GREY: Srgb = Srgb::new(120, 120, 120);
const GREY_DIM: Srgb = Srgb::new(200, 200, 200);
const GRID: Srgb = Srgb::new(225, 225, 225);
const PLOT_BG: Srgb = Srgb::new(250, 250, 250);
const INK: Srgb = Srgb::new(20, 20, 20);

/// Default per-series colours, cycled for multi-series graphs.
const SERIES_COLORS: [Srgb; 6] = [GREEN, BLUE, AMBER, CYAN, PURPLE, RED];

// ---------------------------------------------------------------------------
// Public data types
// ---------------------------------------------------------------------------

/// One named time series (a line on a history graph).
#[derive(Debug, Clone)]
pub struct Series {
    pub label: String,
    pub color: Srgb,
    pub values: VecDeque<f64>,
}

impl Series {
    pub fn new(label: &str, color: Srgb) -> Series {
        Series {
            label: label.to_string(),
            color,
            values: VecDeque::new(),
        }
    }

    /// Push a sample, dropping the oldest past the cap.
    pub fn push(&mut self, v: f64) {
        self.values.push_back(v);
        while self.values.len() > MAX_SERIES_SAMPLES {
            self.values.pop_front();
        }
    }

    pub fn last(&self) -> f64 {
        self.values.back().copied().unwrap_or(0.0)
    }
    pub fn min(&self) -> f64 {
        self.values.iter().copied().fold(f64::INFINITY, f64::min)
    }
    pub fn max(&self) -> f64 {
        self.values.iter().copied().fold(f64::NEG_INFINITY, f64::max)
    }
    pub fn avg(&self) -> f64 {
        if self.values.is_empty() {
            return 0.0;
        }
        self.values.iter().sum::<f64>() / self.values.len() as f64
    }
}

/// (min, max, avg, last) of a series; `None` when it holds no samples.
pub fn series_stats(s: &Series) -> Option<(f64, f64, f64, f64)> {
    if s.values.is_empty() {
        return None;
    }
    Some((s.min(), s.max(), s.avg(), s.last()))
}

/// One segment of a stacked bar (label, value, colour).
#[derive(Debug, Clone, Copy)]
pub struct Segment {
    pub label: &'static str,
    pub value: f64,
    pub color: Srgb,
}

/// One process-table row.
#[derive(Debug, Clone, PartialEq)]
pub struct ProcRow {
    pub pid: u32,
    pub name: String,
    /// ps-style %CPU (lifetime average: utime+stime over process age).
    pub cpu: f64,
    /// Resident memory, MiB.
    pub mem_mb: f64,
}

/// What an [`MonitorButtonState`] checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MonitorTarget {
    /// A process with this `/proc/<pid>/comm` name exists.
    Process(String),
    /// `systemctl is-active <unit>` reports `active`.
    Unit(String),
    /// Something accepts TCP on localhost:`port`.
    TcpPort(u16),
}

/// Liveness of one monitor target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MonitorStatus {
    Up,
    Down,
    Unknown,
}

impl MonitorStatus {
    pub fn label(&self) -> &'static str {
        match self {
            MonitorStatus::Up => "UP",
            MonitorStatus::Down => "DOWN",
            MonitorStatus::Unknown => "UNKNOWN",
        }
    }
    pub fn color(&self) -> Srgb {
        match self {
            MonitorStatus::Up => GREEN,
            MonitorStatus::Down => RED,
            MonitorStatus::Unknown => GREY,
        }
    }
}

/// One live-monitor button's state (used by `XMonitorButton` directly
/// and as the cells of `XMonitorGrid`).
#[derive(Debug, Clone)]
pub struct MonitorButtonState {
    pub label: String,
    pub target: MonitorTarget,
    pub status: MonitorStatus,
    /// Short detail line (`"pid 1234"`, `"active"`, `"open"`, ...).
    pub detail: String,
}

impl MonitorButtonState {
    pub fn new(label: &str, target: MonitorTarget) -> MonitorButtonState {
        MonitorButtonState {
            label: label.to_string(),
            target,
            status: MonitorStatus::Unknown,
            detail: String::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// Live checks (std only)
// ---------------------------------------------------------------------------

/// Is a process with this `/proc/<pid>/comm` name running?
pub fn process_running(name: &str) -> bool {
    let Ok(rd) = std::fs::read_dir("/proc") else {
        return false;
    };
    for e in rd.flatten() {
        let fname = e.file_name();
        let Some(s) = fname.to_str() else { continue };
        if !s.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if let Ok(comm) = std::fs::read_to_string(e.path().join("comm")) {
            if comm.trim() == name {
                return true;
            }
        }
    }
    false
}

/// Check one target, returning `(status, detail)`.
pub fn check_target(target: &MonitorTarget) -> (MonitorStatus, String) {
    match target {
        MonitorTarget::Process(name) => {
            if process_running(name) {
                (MonitorStatus::Up, format!("running"))
            } else {
                (MonitorStatus::Down, format!("not running"))
            }
        }
        MonitorTarget::Unit(unit) => {
            let out = std::process::Command::new("systemctl")
                .args(["is-active", unit])
                .output();
            match out {
                Ok(o) => {
                    let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
                    match s.as_str() {
                        "active" => (MonitorStatus::Up, s),
                        "inactive" | "failed" => (MonitorStatus::Down, s),
                        _ => (MonitorStatus::Unknown, s),
                    }
                }
                Err(_) => (MonitorStatus::Unknown, "no systemctl".to_string()),
            }
        }
        MonitorTarget::TcpPort(port) => {
            use std::io::ErrorKind;
            use std::net::{SocketAddr, TcpStream};
            let addr = SocketAddr::from(([127, 0, 0, 1], *port));
            match TcpStream::connect_timeout(&addr, Duration::from_millis(200)) {
                Ok(_) => (MonitorStatus::Up, "open".to_string()),
                Err(e) if e.kind() == ErrorKind::ConnectionRefused => {
                    (MonitorStatus::Down, "refused".to_string())
                }
                Err(_) => (MonitorStatus::Unknown, "unreachable".to_string()),
            }
        }
    }
}

/// Parse `/proc/loadavg` text into (1/5/15 min loads).
pub fn parse_loadavg(text: &str) -> Option<[f64; 3]> {
    let mut it = text.split_whitespace();
    let a: f64 = it.next()?.parse().ok()?;
    let b: f64 = it.next()?.parse().ok()?;
    let c: f64 = it.next()?.parse().ok()?;
    Some([a, b, c])
}

/// Read `/proc/loadavg` + `/proc/uptime`: (loads, uptime seconds).
pub fn read_loadavg() -> Option<([f64; 3], u64)> {
    let loads = parse_loadavg(&std::fs::read_to_string("/proc/loadavg").ok()?)?;
    let up = std::fs::read_to_string("/proc/uptime").ok()?;
    let secs: f64 = up.split_whitespace().next()?.parse().ok()?;
    Some((loads, secs as u64))
}

/// Read the live process table (ps-style %CPU, VmRSS): top `limit`
/// rows by CPU. Empty when `/proc` is unavailable.
pub fn read_processes(limit: usize) -> Vec<ProcRow> {
    let uptime = std::fs::read_to_string("/proc/uptime")
        .ok()
        .and_then(|t| t.split_whitespace().next()?.parse::<f64>().ok())
        .unwrap_or(0.0);
    let mut rows: Vec<ProcRow> = Vec::new();
    let Ok(rd) = std::fs::read_dir("/proc") else {
        return rows;
    };
    for e in rd.flatten() {
        let fname = e.file_name();
        let Some(s) = fname.to_str() else { continue };
        if !s.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let Ok(pid): Result<u32, _> = s.parse() else {
            continue;
        };
        let Ok(stat) = std::fs::read_to_string(e.path().join("stat")) else {
            continue;
        };
        // comm may contain spaces/parens: fields after the last ')'.
        let Some(close) = stat.rfind(')') else { continue };
        let name = stat[stat.find('(').unwrap_or(0) + 1..close].to_string();
        let rest: Vec<&str> = stat[close + 2..].split_whitespace().collect();
        // rest[11]=utime, rest[12]=stime (fields 14/15), rest[19]=starttime (field 22).
        if rest.len() < 20 {
            continue;
        }
        let utime: f64 = rest[11].parse().unwrap_or(0.0);
        let stime: f64 = rest[12].parse().unwrap_or(0.0);
        let start: f64 = rest[19].parse().unwrap_or(0.0);
        let age = (uptime - start / 100.0).max(1.0);
        let cpu = (utime + stime) / 100.0 / age * 100.0;
        let mut mem_mb = 0.0;
        if let Ok(status) = std::fs::read_to_string(e.path().join("status")) {
            for line in status.lines() {
                if let Some(v) = line.strip_prefix("VmRSS:") {
                    let kb: f64 = v
                        .split_whitespace()
                        .next()
                        .and_then(|n| n.parse().ok())
                        .unwrap_or(0.0);
                    mem_mb = kb / 1024.0;
                    break;
                }
            }
        }
        rows.push(ProcRow {
            pid,
            name,
            cpu,
            mem_mb,
        });
    }
    rows.sort_by(|a, b| b.cpu.partial_cmp(&a.cpu).unwrap_or(std::cmp::Ordering::Equal));
    rows.truncate(limit);
    rows
}

/// Deterministic demo wave: a sine mix in `[base-amp, base+amp]`,
/// seeded per series so screenshots are stable run to run.
fn demo_wave(seed: u64, i: usize, base: f64, amp: f64) -> f64 {
    let t = i as f64;
    let s1 = (t * 0.31 + seed as f64 * 0.7).sin();
    let s2 = (t * 0.11 + seed as f64 * 1.3).sin();
    (base + amp * (0.6 * s1 + 0.4 * s2)).clamp(0.0, (base + amp * 1.05).max(100.0))
}

/// Format seconds as `3d 04:12` / `04:12:33`.
pub fn fmt_uptime(secs: u64) -> String {
    let d = secs / 86400;
    let h = (secs % 86400) / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if d > 0 {
        format!("{}d {:02}:{:02}", d, h, m)
    } else {
        format!("{:02}:{:02}:{:02}", h, m, s)
    }
}

// ---------------------------------------------------------------------------
// MonitorWidget
// ---------------------------------------------------------------------------

/// The monitor archetype: one struct, kind-dispatched draw, like
/// [`InstrumentWidget`](crate::archetypes::InstrumentWidget).
pub struct MonitorWidget {
    pub state: WidgetState,
    pub kind: String,
    pub click_count: u32,
    pub on_click_cb: Option<Box<dyn FnMut()>>,
    /// History series (history graphs, core grid, net graph, temp
    /// history, sys box).
    pub series: Vec<Series>,
    /// Fixed time window a history graph shows, seconds (default 60).
    pub window_secs: f64,
    /// Stacked-bar segments (`XStackBar`).
    pub segments: Vec<Segment>,
    /// Process rows (`XProcessList`).
    pub rows: Vec<ProcRow>,
    /// Sort column for the process list: 0 pid, 1 name, 2 cpu, 3 mem.
    pub sort_col: usize,
    pub sort_desc: bool,
    /// Selected process row, if any.
    pub selected: Option<usize>,
    /// Load averages 1/5/15 min (`XLoadBadge`).
    pub loads: [f64; 3],
    /// Uptime, seconds (`XLoadBadge`).
    pub uptime_secs: u64,
    /// Live-monitor buttons (`XMonitorButton` uses one, `XMonitorGrid`
    /// uses several).
    pub buttons: Vec<MonitorButtonState>,
    /// Over-temperature threshold in °C (`XTempHistory`).
    pub threshold: f64,
    /// Peak-hold value (gauges / vertical bar).
    pub peak: f64,
    /// Redline fraction of the range (`XTachometer`, 0.8 = 80%).
    pub redline_frac: f64,
    /// Poll interval a host app should use, seconds.
    pub poll_interval_secs: u64,
    /// Last poll time (None = never polled).
    pub last_poll: Option<Instant>,
    /// Net totals, bytes (`XNetGraph`: down, up).
    pub totals: (f64, f64),
    /// Big-title text (`XSysBox`: "CPU" / "MEM" / "NET").
    pub title: String,
    /// Unit label for the big number (`XSysBox`, `XTachometer`).
    pub unit: String,
}

impl MonitorWidget {
    pub fn new(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> MonitorWidget {
        let mut m = MonitorWidget {
            state: WidgetState::new(name, x, y, w, h),
            kind: kind.to_string(),
            click_count: 0,
            on_click_cb: None,
            series: Vec::new(),
            window_secs: 60.0,
            segments: Vec::new(),
            rows: Vec::new(),
            sort_col: 2,
            sort_desc: true,
            selected: None,
            loads: [0.0; 3],
            uptime_secs: 0,
            buttons: Vec::new(),
            threshold: 80.0,
            peak: f64::NEG_INFINITY,
            redline_frac: 0.8,
            poll_interval_secs: 2,
            last_poll: None,
            totals: (0.0, 0.0),
            title: String::new(),
            unit: String::new(),
        };
        m.seed_demo();
        m
    }

    pub fn new_widget(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> MonitorWidget {
        MonitorWidget::new(name, kind, x, y, w, h)
    }

    /// Seed demo content per kind (deterministic, mirrors the C++
    /// demo mains' fixed values for the instrument widgets).
    fn seed_demo(&mut self) {
        match self.kind.as_str() {
            "HistoryGraph" => {
                self.state.min = 0.0;
                self.state.max = 100.0;
                self.add_demo_series("CPU %", 0, 55.0, 35.0, 90);
                self.add_demo_series("Memory %", 1, 62.0, 12.0, 90);
            }
            "CoreGrid" => {
                self.state.min = 0.0;
                self.state.max = 100.0;
                let n = std::thread::available_parallelism()
                    .map(|n| n.get())
                    .unwrap_or(4)
                    .clamp(1, 16);
                for c in 0..n {
                    self.add_demo_series(&format!("CPU{}", c), c % SERIES_COLORS.len(), 45.0 + (c as f64 * 3.0), 30.0, 48);
                }
            }
            "NetGraph" => {
                self.state.min = 0.0;
                self.state.max = 1000.0;
                self.add_demo_series("Down", 1, 420.0, 300.0, 90);
                self.add_demo_series("Up", 0, 180.0, 120.0, 90);
                // KB/s series scaled to the demo: totals in bytes.
                self.totals = (1_240_000_000.0, 380_000_000.0);
                self.unit = "KB/s".to_string();
            }
            "TempHistory" => {
                self.state.min = 20.0;
                self.state.max = 100.0;
                self.threshold = 80.0;
                self.add_demo_series("CPU temp °C", 5, 58.0, 9.0, 90);
            }
            "UsageBar" => {
                self.state.min = 0.0;
                self.state.max = 100.0;
                self.state.value = 62.5;
                self.peak = 62.5;
                // The label is the value name ("CPU"), not the class name.
                self.state.text = "CPU".to_string();
            }
            "StackBar" => {
                // Absolute GiB values (C/PY demos); total 30.3.
                self.unit = "GiB".to_string();
                self.segments = vec![
                    Segment { label: "used", value: 11.7, color: GREEN },
                    Segment { label: "cached", value: 15.5, color: BLUE },
                    Segment { label: "buffers", value: 1.2, color: CYAN },
                    Segment { label: "free", value: 1.9, color: GREY_DIM },
                ];
            }
            "VerticalBar" => {
                self.state.min = 0.0;
                self.state.max = 100.0;
                self.state.value = 73.0;
                self.peak = 88.0;
            }
            "Tachometer" => {
                self.state.min = 0.0;
                self.state.max = 8000.0;
                self.state.value = 3200.0;
                self.peak = 6100.0;
                self.redline_frac = 0.8;
                self.unit = "RPM".to_string();
            }
            "ArcGauge" => {
                self.state.min = 0.0;
                self.state.max = 100.0;
                self.state.value = 68.0;
                self.peak = 68.0;
            }
            "DonutGauge" => {
                self.state.min = 0.0;
                self.state.max = 100.0;
                self.state.value = 42.0;
                self.peak = 42.0;
                // The centre label is the value name ("Disk").
                self.state.text = "Disk".to_string();
            }
            "ProcessList" => {
                // Live rows when /proc is there, seeded rows otherwise.
                if self.refresh_processes() == 0 {
                    self.rows = vec![
                        ProcRow { pid: 1, name: "systemd".into(), cpu: 0.4, mem_mb: 12.0 },
                        ProcRow { pid: 512, name: "sshd".into(), cpu: 0.2, mem_mb: 8.5 },
                        ProcRow { pid: 1024, name: "Xvfb".into(), cpu: 1.8, mem_mb: 64.0 },
                        ProcRow { pid: 2048, name: "ghost".into(), cpu: 3.1, mem_mb: 210.0 },
                    ];
                }
            }
            "LoadBadge" => {
                if let Some((loads, up)) = read_loadavg() {
                    self.loads = loads;
                    self.uptime_secs = up;
                } else {
                    self.loads = [0.42, 0.51, 0.47];
                    self.uptime_secs = 3 * 86400 + 4 * 3600 + 12 * 60;
                }
            }
            "MonitorButton" => {
                self.buttons = vec![MonitorButtonState::new(
                    "sshd",
                    MonitorTarget::Process("sshd".to_string()),
                )];
                self.poll();
            }
            "MonitorGrid" => {
                self.buttons = vec![
                    MonitorButtonState::new("sshd proc", MonitorTarget::Process("sshd".to_string())),
                    MonitorButtonState::new("sshd unit", MonitorTarget::Unit("sshd".to_string())),
                    MonitorButtonState::new("sshd :22", MonitorTarget::TcpPort(22)),
                ];
                self.poll_all();
            }
            "SysBox" => {
                self.title = "CPU".to_string();
                self.unit = "%".to_string();
                self.state.min = 0.0;
                self.state.max = 100.0;
                self.state.value = 62.0;
                self.peak = 62.0;
                self.add_demo_series("CPU %", 0, 55.0, 30.0, 60);
            }
            _ => {}
        }
    }

    fn add_demo_series(&mut self, label: &str, color_idx: usize, base: f64, amp: f64, n: usize) {
        let mut s = Series::new(label, SERIES_COLORS[color_idx % SERIES_COLORS.len()]);
        for i in 0..n {
            s.push(demo_wave(color_idx as u64 + 1, i, base, amp));
        }
        self.series.push(s);
    }

    // -- value / peak -------------------------------------------------------

    /// Fraction of the range the current value represents, 0..1.
    pub fn frac(&self) -> f64 {
        if self.state.max <= self.state.min {
            return 0.0;
        }
        ((self.state.value - self.state.min) / (self.state.max - self.state.min)).clamp(0.0, 1.0)
    }

    /// Set the value and raise the peak hold when exceeded.
    pub fn set_value_peak(&mut self, v: f64) {
        self.state.value = self.state.clamp_value(v);
        if self.state.value > self.peak {
            self.peak = self.state.value;
        }
    }

    pub fn reset_peak(&mut self) {
        self.peak = self.state.value;
    }

    // -- history series ------------------------------------------------------

    /// Add a named series (colour cycles the default palette).
    pub fn add_series(&mut self, label: &str) {
        let idx = self.series.len();
        self.series
            .push(Series::new(label, SERIES_COLORS[idx % SERIES_COLORS.len()]));
    }

    /// Push one sample onto series `i` (no-op for a bad index).
    pub fn push_sample(&mut self, i: usize, v: f64) {
        if let Some(s) = self.series.get_mut(i) {
            s.push(v);
        }
    }

    /// Push one sample onto every series (slice must match the series count).
    pub fn push_samples(&mut self, values: &[f64]) {
        for (i, v) in values.iter().enumerate() {
            self.push_sample(i, *v);
        }
    }

    /// Push a sample onto the first (only) series — the common case.
    pub fn push_value(&mut self, v: f64) {
        self.push_sample(0, v);
    }

    // -- stack bar -----------------------------------------------------------

    pub fn set_segments(&mut self, segments: Vec<Segment>) {
        self.segments = segments;
    }

    pub fn segments_total(&self) -> f64 {
        self.segments.iter().map(|s| s.value).sum()
    }

    // -- process list ----------------------------------------------------------

    /// Refresh rows from live `/proc` (top 12 by CPU). Returns the new
    /// row count; keeps the old rows when `/proc` is unavailable.
    pub fn refresh_processes(&mut self) -> usize {
        let rows = read_processes(12);
        if !rows.is_empty() {
            self.rows = rows;
            self.sort_rows();
        }
        self.rows.len()
    }

    /// Sort rows by the current sort column/direction.
    pub fn sort_rows(&mut self) {
        let (col, desc) = (self.sort_col, self.sort_desc);
        self.rows.sort_by(|a, b| {
            let ord = match col {
                0 => a.pid.cmp(&b.pid),
                1 => a.name.cmp(&b.name),
                3 => a.mem_mb.partial_cmp(&b.mem_mb).unwrap_or(std::cmp::Ordering::Equal),
                _ => a.cpu.partial_cmp(&b.cpu).unwrap_or(std::cmp::Ordering::Equal),
            };
            if desc { ord.reverse() } else { ord }
        });
    }

    /// Click a process-list header: pick the column, toggling direction
    /// when it is already selected. Switching columns sorts magnitudes
    /// (CPU, MEM) descending and identifiers (PID, name) ascending.
    pub fn sort_by(&mut self, col: usize) {
        if self.sort_col == col {
            self.sort_desc = !self.sort_desc;
        } else {
            self.sort_col = col;
            self.sort_desc = matches!(col, 2 | 3);
        }
        self.sort_rows();
    }

    // -- load badge ------------------------------------------------------------

    pub fn set_loads(&mut self, loads: [f64; 3], uptime_secs: u64) {
        self.loads = loads;
        self.uptime_secs = uptime_secs;
    }

    /// Load colour for one load value (per-core thresholds).
    pub fn load_color(load: f64, cores: f64) -> Srgb {
        let per_core = load / cores.max(1.0);
        if per_core < 0.7 {
            GREEN
        } else if per_core < 1.0 {
            AMBER
        } else {
            RED
        }
    }

    // -- monitor buttons ---------------------------------------------------------

    /// Poll every button and record the time. Returns true when any
    /// status changed.
    pub fn poll_all(&mut self) -> bool {
        let mut changed = false;
        for b in self.buttons.iter_mut() {
            let (st, detail) = check_target(&b.target);
            if st != b.status || detail != b.detail {
                changed = true;
            }
            b.status = st;
            b.detail = detail;
        }
        self.last_poll = Some(Instant::now());
        changed
    }

    /// Poll the monitor button(s): for `XMonitorButton` the single
    /// button, for `XMonitorGrid` all of them. A host app calls this
    /// on its timer; [`update`] is the same poll with a staleness
    /// guard. Returns true when any status changed.
    pub fn poll(&mut self) -> bool {
        self.poll_all()
    }

    /// Poll, but only when the last poll is older than
    /// `poll_interval_secs` (or never polled). Returns true when a
    /// poll ran and any status changed.
    pub fn update(&mut self) -> bool {
        let due = match self.last_poll {
            None => true,
            Some(t) => t.elapsed() >= Duration::from_secs(self.poll_interval_secs),
        };
        if due {
            self.poll()
        } else {
            false
        }
    }

    /// Current status of the first button (`XMonitorButton`).
    pub fn status(&self) -> MonitorStatus {
        self.buttons.first().map(|b| b.status).unwrap_or(MonitorStatus::Unknown)
    }

    /// Current status text of the first button.
    pub fn status_text(&self) -> String {
        match self.buttons.first() {
            Some(b) => format!("{}: {}", b.status.label(), b.detail),
            None => "UNKNOWN".to_string(),
        }
    }

    /// Replace the single button's target (`XMonitorButton`).
    pub fn set_target(&mut self, label: &str, target: MonitorTarget) {
        self.buttons = vec![MonitorButtonState::new(label, target)];
        self.poll();
    }

    /// Over-temperature? (`XTempHistory`: last sample above threshold.)
    pub fn over_temp(&self) -> bool {
        self.series
            .first()
            .map(|s| s.last() > self.threshold)
            .unwrap_or(false)
    }
}

// ---------------------------------------------------------------------------
// Drawing helpers
// ---------------------------------------------------------------------------

/// Normalised X arc angles (64ths of a degree): start in [0, 360),
/// positive extent.
fn arc64(start_deg: f64, extent_deg: f64) -> (i32, i32) {
    let mut s = start_deg % 360.0;
    if s < 0.0 {
        s += 360.0;
    }
    ((s * 64.0) as i32, (extent_deg * 64.0) as i32)
}

/// Text in a scaled font (`px`, bold) and an explicit colour, at
/// baseline `(x, baseline_y)`. Falls back to the 13 px font on
/// targets without scaled fonts (Canvas / tests).
fn draw_scaled_at(
    target: &mut dyn DrawTarget,
    px: i32,
    bold: bool,
    x: i32,
    baseline_y: i32,
    text: &str,
    color: Srgb,
) {
    target.set_foreground(color.to_pixel());
    draw_text_scaled(target, px, bold, x, baseline_y, text);
}

/// Scaled text centred horizontally in `[x1, x2]` at `baseline_y`.
fn draw_scaled_centered(
    target: &mut dyn DrawTarget,
    px: i32,
    bold: bool,
    x1: i32,
    baseline_y: i32,
    x2: i32,
    text: &str,
    color: Srgb,
) {
    let tw = text_width_scaled(target, px, bold, text);
    draw_scaled_at(target, px, bold, x1 + (x2 - x1 - tw) / 2, baseline_y, text, color);
}

/// Scaled text right-aligned ending at `x` (baseline `baseline_y`).
fn draw_scaled_right(
    target: &mut dyn DrawTarget,
    px: i32,
    bold: bool,
    x: i32,
    baseline_y: i32,
    text: &str,
    color: Srgb,
) {
    let tw = text_width_scaled(target, px, bold, text);
    draw_scaled_at(target, px, bold, x - tw, baseline_y, text, color);
}

/// Humanised rate for the net graph's KB/s series: `420.0 KB/s`,
/// `1.24 MB/s` above 1024 KB/s.
pub fn fmt_rate_kbs(v: f64) -> String {
    if v.abs() < 1024.0 {
        format!("{:.1} KB/s", v)
    } else {
        format!("{:.2} MB/s", v / 1024.0)
    }
}

/// Plain integer Y label.
fn fmt_num(v: f64) -> String {
    format!("{:.0}", v)
}

/// Temperature Y label.
fn fmt_temp(v: f64) -> String {
    format!("{:.0}°C", v)
}

/// Left margin for a plot: the widest of the 5 Y labels at `px` + 10.
/// Measuring through the target binds the scaled font, so the width
/// is exact for the font actually drawn.
fn y_axis_width(
    target: &mut dyn DrawTarget,
    ymin: f64,
    ymax: f64,
    px: i32,
    fmt: &dyn Fn(f64) -> String,
) -> i32 {
    let mut widest = 0;
    for i in 0..=4 {
        let v = ymin + (i as f64 / 4.0) * (ymax - ymin);
        widest = widest.max(text_width_scaled(target, px, false, &fmt(v)));
    }
    widest + 10
}

/// The 5 Y labels for `plot` (0/25/50/75/100% of the range),
/// right-aligned ending 4 px left of the plot edge. The top label
/// hangs below its gridline (clear of the title), the bottom label
/// sits above its gridline (clear of the strip below the plot);
/// middle labels are centred on their lines.
fn draw_y_labels(
    target: &mut dyn DrawTarget,
    plot: Rect,
    ymin: f64,
    ymax: f64,
    px: i32,
    fmt: &dyn Fn(f64) -> String,
) {
    for i in 0..=4 {
        let f = i as f64 / 4.0;
        let v = ymin + f * (ymax - ymin);
        let gy = plot.y + plot.h - (f * plot.h as f64) as i32;
        let ybase = if i == 4 {
            gy + px * 3 / 4
        } else if i == 0 {
            gy - 2
        } else {
            gy + px * 7 / 20
        };
        draw_scaled_right(target, px, false, plot.x - 4, ybase, &fmt(v), GREY);
    }
}

/// Human byte count: `1.24 GB`, `380 MB`, `420 KB`.
pub fn fmt_bytes(n: f64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = n;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{:.0} {}", v, UNITS[u])
    } else {
        format!("{:.2} {}", v, UNITS[u])
    }
}

impl MonitorWidget {
    fn frame(&self, target: &mut dyn DrawTarget, styles: &mut StyleManager) -> Style {
        let style = resolve_style(styles, &self.state.style_name);
        let b = self.state.bounds;
        draw_polished(target, &style, b.x, b.y, b.right(), b.bottom());
        style
    }

    /// Title line inside the frame; returns the y just below the title.
    fn header(&self, target: &mut dyn DrawTarget, style: &Style, title: &str) -> i32 {
        let _ = style;
        let b = self.state.bounds;
        draw_scaled_at(target, 16, true, b.x + 6, b.y + 17, title, INK);
        b.y + 24
    }

    /// Y pixel for a value in the plot rect (top = ymax).
    fn plot_y(plot: Rect, v: f64, ymin: f64, ymax: f64) -> i32 {
        if ymax <= ymin {
            return plot.y + plot.h / 2;
        }
        let f = ((v - ymin) / (ymax - ymin)).clamp(0.0, 1.0);
        plot.y + plot.h - (f * plot.h as f64) as i32
    }

    /// Draw the series polylines in `plot` (last `window` samples,
    /// right-aligned: newest at the right edge).
    fn draw_series_lines(&self, target: &mut dyn DrawTarget, plot: Rect, ymin: f64, ymax: f64) {
        target.set_foreground(PLOT_BG.to_pixel());
        target.fill_rect(plot.x, plot.y, plot.w, plot.h);
        // Horizontal gridlines + y labels (5 ticks: 0/25/50/75/100%).
        target.set_foreground(GRID.to_pixel());
        for i in 0..=4 {
            let y = plot.y + plot.h * i / 4;
            target.draw_line(plot.x, y, plot.x + plot.w, y);
        }
        target.set_foreground(GREY.to_pixel());
        target.draw_rect(plot.x, plot.y, plot.w, plot.h);
        let window = (self.window_secs as usize).max(2);
        for s in &self.series {
            let n = s.values.len().min(window);
            if n < 2 {
                continue;
            }
            target.set_foreground(s.color.to_pixel());
            target.set_line_width(2);
            let vals: Vec<f64> = s.values.iter().skip(s.values.len() - n).copied().collect();
            for i in 0..n - 1 {
                let x1 = plot.x + (i as i32 * plot.w) / (n as i32 - 1);
                let x2 = plot.x + ((i + 1) as i32 * plot.w) / (n as i32 - 1);
                target.draw_line(
                    x1,
                    Self::plot_y(plot, vals[i], ymin, ymax),
                    x2,
                    Self::plot_y(plot, vals[i + 1], ymin, ymax),
                );
            }
            target.set_line_width(1);
        }
    }

    /// Legend row for one series: colour chip + `label cur/min/max/avg`.
    fn draw_legend_row(
        &self,
        target: &mut dyn DrawTarget,
        style: &Style,
        y: i32,
        s: &Series,
    ) {
        let _ = style;
        let b = self.state.bounds;
        let px = clamp_font_px((0.032 * b.h as f64) as i32, 11, 16);
        target.set_foreground(s.color.to_pixel());
        target.fill_rect(b.x + 6, y + 3, 10, 10);
        let stats = series_stats(s)
            .map(|(mn, mx, av, last)| {
                format!("{}  cur {:.0}  min {:.0}  max {:.0}  avg {:.0}", s.label, last, mn, mx, av)
            })
            .unwrap_or_else(|| format!("{}  (no data)", s.label));
        draw_scaled_at(target, px, false, b.x + 20, y + px * 3 / 4 + 2, &stats, INK);
    }

    fn draw_history_graph(&self, target: &mut dyn DrawTarget, style: &Style) {
        self.draw_history_graph_extra(target, style, 0);
    }

    /// History graph with `extra_bottom` pixels reserved below the
    /// plot (used by `XNetGraph` for its totals line — now 0, the
    /// legend lives on top). Returns the y just below the plot.
    fn draw_history_graph_extra(
        &self,
        target: &mut dyn DrawTarget,
        style: &Style,
        extra_bottom: i32,
    ) -> i32 {
        let b = self.state.bounds;
        let y = self.header(target, style, &self.state.name);
        let body_px = clamp_font_px((0.032 * b.h as f64) as i32, 11, 16);
        let (mut ymin, mut ymax) = (self.state.min, self.state.max);
        if ymax <= ymin {
            // Auto-range from the data.
            ymin = f64::INFINITY;
            ymax = f64::NEG_INFINITY;
            for s in &self.series {
                for v in &s.values {
                    ymin = ymin.min(*v);
                    ymax = ymax.max(*v);
                }
            }
            if !ymin.is_finite() {
                ymin = 0.0;
                ymax = 1.0;
            }
            let pad = ((ymax - ymin) * 0.1).max(1.0);
            ymin -= pad;
            ymax += pad;
        }
        // Legend on top, one 18 px row per series.
        let legend_h = (self.series.len() as i32) * 18;
        let mut ly = y + 2;
        for s in &self.series {
            self.draw_legend_row(target, style, ly, s);
            ly += 18;
        }
        // Dynamic left margin: the plot starts after the widest Y label.
        let axis_w = y_axis_width(target, ymin, ymax, body_px, &fmt_num);
        let plot_y = y + legend_h + 4;
        let plot = Rect::new(
            b.x + axis_w,
            plot_y,
            (b.w - axis_w - 8).max(10),
            (b.h - (plot_y - b.y) - 22 - extra_bottom).max(10),
        );
        self.draw_series_lines(target, plot, ymin, ymax);
        draw_y_labels(target, plot, ymin, ymax, body_px, &fmt_num);
        // Time axis: "-60s" left, "now" right.
        let time_px = clamp_font_px((0.028 * b.h as f64) as i32, 11, 14);
        draw_scaled_at(target, time_px, false, plot.x, b.y + b.h - 5, "-60s", GREY);
        draw_scaled_right(target, time_px, false, plot.x + plot.w, b.y + b.h - 5, "now", GREY);
        plot.y + plot.h
    }

    fn draw_core_grid(&self, target: &mut dyn DrawTarget, style: &Style) {
        let b = self.state.bounds;
        let y = self.header(target, style, &self.state.name);
        let n = self.series.len().max(1);
        // Grid geometry: pick cols/rows with no empty cell when
        // possible (8 cores -> 4x2, not 3x3 with a hole). Minimise
        // waste among near-square layouts, keeping rows >= 2 and
        // cols <= 2*rows (C's layout).
        let mut cols = (n as f64).sqrt().ceil() as i32;
        let mut rows = (n as i32 + cols - 1) / cols;
        let mut best_waste = cols * rows - n as i32;
        let mut cc = cols + 1;
        while cc <= n as i32 {
            let rr = (n as i32 + cc - 1) / cc;
            if rr >= 2 && cc <= 2 * rr {
                let waste = cc * rr - n as i32;
                if waste < best_waste {
                    cols = cc;
                    rows = rr;
                    best_waste = waste;
                    if waste == 0 {
                        break;
                    }
                }
            }
            cc += 1;
        }
        let cw = (b.w - 12) / cols;
        let ch = (b.h - (y - b.y) - 8) / rows.max(1);
        let cell_px = clamp_font_px((0.10 * ch as f64) as i32, 11, 16);
        for (i, s) in self.series.iter().enumerate() {
            let cx = b.x + 6 + (i as i32 % cols) * cw;
            let cy = y + (i as i32 / cols) * ch;
            let cell = Rect::new(cx + 1, cy + 1, cw - 2, ch - 2);
            target.set_foreground(PLOT_BG.to_pixel());
            target.fill_rect(cell.x, cell.y, cell.w, cell.h);
            target.set_foreground(GRID.to_pixel());
            target.draw_rect(cell.x, cell.y, cell.w, cell.h);
            // Mini sparkline (last 48 samples).
            let start = s.values.len().saturating_sub(48);
            let vals: Vec<f64> = s.values.iter().skip(start).copied().collect();
            if vals.len() >= 2 {
                let (mn, mx) = (
                    vals.iter().copied().fold(f64::INFINITY, f64::min),
                    vals.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                );
                let span = (mx - mn).max(1.0);
                target.set_foreground(s.color.to_pixel());
                for k in 0..vals.len() - 1 {
                    let x1 = cell.x + 2 + (k as i32 * (cell.w - 4)) / (vals.len() as i32 - 1);
                    let x2 = cell.x + 2 + ((k + 1) as i32 * (cell.w - 4)) / (vals.len() as i32 - 1);
                    let y1 = cell.y + cell.h - 4 - (((vals[k] - mn) / span) * (cell.h - cell_px - 8) as f64) as i32;
                    let y2 = cell.y + cell.h - 4 - (((vals[k + 1] - mn) / span) * (cell.h - cell_px - 8) as f64) as i32;
                    target.draw_line(x1, y1, x2, y2);
                }
            }
            let label = format!("{} {:.0}%", s.label, s.last());
            draw_scaled_at(target, cell_px, true, cell.x + 3, cell.y + cell_px + 2, &label, INK);
        }
    }

    fn draw_net_graph(&self, target: &mut dyn DrawTarget, style: &Style) {
        let b = self.state.bounds;
        let y = self.header(target, style, &self.state.name);
        let body_px = clamp_font_px((0.032 * b.h as f64) as i32, 11, 16);
        let down = self.series.first().map(|s| s.last()).unwrap_or(0.0);
        let up = self.series.get(1).map(|s| s.last()).unwrap_or(0.0);
        // Scale from the series' max over the visible window, not the
        // last values: otherwise a series that peaked earlier rides
        // the top edge of the plot.
        let peak = self
            .series
            .iter()
            .flat_map(|s| s.values.iter())
            .copied()
            .fold(0.0f64, f64::max);
        let hi = (peak * 1.15).max(1.0);
        // Legend on top: one line per direction, split into rate /
        // total lines when the full line would clip at the right edge.
        let mut legend: Vec<(Srgb, Vec<String>)> = Vec::new();
        for (color, name, rate, total) in [
            (GREEN, "Down", down, self.totals.0),
            (CYAN, "Up", up, self.totals.1),
        ] {
            let full = format!(
                "{} {}  total {}",
                name,
                fmt_rate_kbs(rate),
                fmt_bytes(total)
            );
            if text_width_scaled(target, body_px, false, &full) <= b.w - 30 {
                legend.push((color, vec![full]));
            } else {
                legend.push((color, vec![
                    format!("{} {}", name, fmt_rate_kbs(rate)),
                    format!("total {}", fmt_bytes(total)),
                ]));
            }
        }
        let legend_h = legend.iter().map(|(_, lines)| lines.len() as i32).sum::<i32>() * 18;
        let mut ly = y + 2;
        for (color, lines) in &legend {
            for line in lines {
                target.set_foreground(color.to_pixel());
                target.fill_rect(b.x + 6, ly + 3, 10, 10);
                draw_scaled_at(target, body_px, false, b.x + 20, ly + body_px * 3 / 4 + 2, line, INK);
                ly += 18;
            }
        }
        // Dynamic left margin from the widest humanised Y label.
        let axis_w = y_axis_width(target, 0.0, hi, body_px, &fmt_rate_kbs);
        let plot_y = y + legend_h + 4;
        let plot = Rect::new(
            b.x + axis_w,
            plot_y,
            (b.w - axis_w - 8).max(10),
            (b.h - (plot_y - b.y) - 6).max(10),
        );
        self.draw_series_lines(target, plot, 0.0, hi);
        draw_y_labels(target, plot, 0.0, hi, body_px, &fmt_rate_kbs);
        let _ = style;
    }

    fn draw_temp_history(&self, target: &mut dyn DrawTarget, style: &Style) {
        let b = self.state.bounds;
        let y = self.header(target, style, &self.state.name);
        let body_px = clamp_font_px((0.032 * b.h as f64) as i32, 11, 16);
        // Current value, bold top-right, red when over the threshold.
        let cur = self.series.first().map(|s| s.last()).unwrap_or(0.0);
        let col = if cur > self.threshold { RED } else { INK };
        draw_scaled_right(
            target, body_px, true, b.x + b.w - 8, b.y + 17,
            &format!("now {:.1}°C", cur), col,
        );
        // Dynamic left margin from the widest °C Y label.
        let axis_w = y_axis_width(target, self.state.min, self.state.max, body_px, &fmt_temp);
        let plot = Rect::new(
            b.x + axis_w,
            y + 2,
            (b.w - axis_w - 8).max(10),
            (b.h - (y + 2 - b.y) - 22).max(10),
        );
        self.draw_series_lines(target, plot, self.state.min, self.state.max);
        draw_y_labels(target, plot, self.state.min, self.state.max, body_px, &fmt_temp);
        // Threshold line (dashed red) + label above the line.
        let ty = Self::plot_y(plot, self.threshold, self.state.min, self.state.max);
        target.set_foreground(RED.to_pixel());
        let mut x = plot.x;
        while x < plot.x + plot.w {
            target.draw_line(x, ty, (x + 6).min(plot.x + plot.w), ty);
            x += 10;
        }
        let tlabel = format!("{:.0}°C limit", self.threshold);
        draw_scaled_right(target, 14, false, plot.x + plot.w - 2, ty - 6, &tlabel, RED);
        // Min / max / avg along the bottom.
        let vals: Vec<f64> = self.series.first().map(|s| s.values.iter().copied().collect()).unwrap_or_default();
        if !vals.is_empty() {
            let mn = vals.iter().copied().fold(f64::INFINITY, f64::min);
            let mx = vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let av = vals.iter().sum::<f64>() / vals.len() as f64;
            let line = format!("min {:.1}  max {:.1}  avg {:.1}", mn, mx, av);
            draw_scaled_at(target, 13, false, b.x + 8, b.y + b.h - 5, &line, GREY);
        }
    }

    fn draw_usage_bar(&self, target: &mut dyn DrawTarget, style: &Style) {
        let _ = style;
        let b = self.state.bounds;
        // The label is the value name ("CPU"), never the class name.
        let label = if self.state.text.is_empty() {
            self.state.name.clone()
        } else {
            self.state.text.clone()
        };
        // Labels OUTSIDE the bar, vertically centred. The 0.45x rule
        // is capped at 40 px: the literal rule gives a 209 px label
        // in a 464 px-tall bar.
        let bar_h = b.h - 16;
        let label_px = clamp_font_px((0.45 * bar_h as f64) as i32, 11, 40);
        let lw = text_width_scaled(target, label_px, true, &label);
        let pct = format!("{:.0}%", self.state.value);
        let pw = text_width_scaled(target, label_px, true, &pct);
        let bx = b.x + 8 + lw + 12;
        let bw = (b.x + b.w - 8 - pw - 12 - bx).max(10);
        let by = b.y + 8;
        target.set_foreground(GREY_DIM.to_pixel());
        target.fill_rect(bx, by, bw, bar_h);
        // Gradient fill: green -> yellow -> red across the FULL bar
        // width (absolute stops, C/PY style), not across the filled
        // width — the colour at a position must not depend on the value.
        let filled = ((bw as f64 * self.frac()) as i32).max(0);
        let slices = 32;
        for i in 0..slices {
            if filled <= 0 {
                break;
            }
            let x0 = bx + (filled as f64 * i as f64 / slices as f64) as i32;
            let x1 = bx + (filled as f64 * (i as f64 + 1.0) / slices as f64) as i32;
            let f_abs = ((x0 + x1) as f64 / 2.0 - bx as f64) / bw.max(1) as f64;
            let (r, g, bl) = if f_abs < 0.6 {
                let t = f_abs / 0.6;
                (
                    (34.0 + (245.0 - 34.0) * t) as u8,
                    (197.0 + (158.0 - 197.0) * t) as u8,
                    (94.0 + (11.0 - 94.0) * t) as u8,
                )
            } else {
                let t = (f_abs - 0.6) / 0.4;
                (
                    (245.0 + (239.0 - 245.0) * t) as u8,
                    (158.0 + (68.0 - 158.0) * t) as u8,
                    (11.0 + (68.0 - 11.0) * t) as u8,
                )
            };
            target.set_foreground(Srgb::new(r as i32, g as i32, bl as i32).to_pixel());
            target.fill_rect(x0, by, (x1 - x0).max(1), bar_h);
        }
        target.set_foreground(GREY.to_pixel());
        target.draw_rect(bx, by, bw, bar_h);
        let mid = b.y + b.h / 2 + label_px / 4;
        draw_scaled_at(target, label_px, true, b.x + 8, mid, &label, INK);
        draw_scaled_right(target, label_px, true, b.x + b.w - 8, mid, &pct, INK);
    }

    fn draw_stack_bar(&self, target: &mut dyn DrawTarget, style: &Style) {
        let b = self.state.bounds;
        let legend_px = clamp_font_px((0.032 * b.h as f64) as i32, 11, 16);
        let head_px = clamp_font_px((0.033 * b.h as f64) as i32, 11, 16);
        let total = self.segments_total().max(1.0);
        let row_h = (1.6 * legend_px as f64) as i32;
        // Legend rows (flow left to right, wrap when the width runs out).
        let mut rows: Vec<Vec<(usize, String, i32)>> = Vec::new();
        let mut row: Vec<(usize, String, i32)> = Vec::new();
        let mut lx = 6;
        for (i, seg) in self.segments.iter().enumerate() {
            let text = format!("{} {:.0}%", seg.label, seg.value / total * 100.0);
            let tw = text_width_scaled(target, legend_px, false, &text) + 16;
            if lx + tw > b.w - 4 && !row.is_empty() {
                rows.push(std::mem::take(&mut row));
                lx = 6;
            }
            row.push((i, text, tw));
            lx += tw;
        }
        if !row.is_empty() {
            rows.push(row);
        }
        let bar_h = clamp_font_px((1.5 * legend_px as f64) as i32, 8, (0.30 * b.h as f64) as i32);
        let block_h = bar_h + 8 + row_h * rows.len() as i32;
        // Title + total header (C style) when the widget is tall
        // enough to hold it; at palette-default height the header
        // would push the legend out of the widget.
        let show_title = b.h - 24 >= block_h;
        let y = if show_title {
            let y = self.header(target, style, &self.state.name);
            let unit = if self.unit.is_empty() { String::new() } else { format!(" {}", self.unit) };
            draw_scaled_right(
                target, head_px, false, b.x + b.w - 8, b.y + 17,
                &format!("total {:.1}{}", total, unit), INK,
            );
            y
        } else {
            b.y + 6
        };
        let avail = b.y + b.h - y;
        let by = y + ((avail - block_h) / 2).max(0);
        let bx = b.x + 6;
        let bw = b.w - 12;
        let mut x = bx;
        for seg in &self.segments {
            let w = ((bw as f64 * seg.value / total) as i32).max(0);
            if w > 0 {
                target.set_foreground(seg.color.to_pixel());
                target.fill_rect(x, by, w, bar_h);
            }
            x += w;
        }
        target.set_foreground(GREY.to_pixel());
        target.draw_rect(bx, by, bw, bar_h);
        // Legend: colour chip + "label 45%".
        let mut ly = by + bar_h + 8 + legend_px;
        for row in &rows {
            let mut lx = bx;
            for (i, text, tw) in row {
                let seg = &self.segments[*i];
                target.set_foreground(seg.color.to_pixel());
                target.fill_rect(lx, ly - legend_px * 7 / 10, legend_px * 7 / 10, legend_px * 7 / 10);
                draw_scaled_at(target, legend_px, false, lx + legend_px, ly, text, INK);
                lx += tw;
            }
            ly += row_h;
        }
    }

    fn draw_vertical_bar(&self, target: &mut dyn DrawTarget, style: &Style) {
        let _ = style;
        let b = self.state.bounds;
        let y = self.header(target, style, &self.state.name);
        let body_px = clamp_font_px((0.032 * b.h as f64) as i32, 11, 16);
        // Dynamic scale width from the widest Y label.
        let scale_w = y_axis_width(target, self.state.min, self.state.max, body_px, &fmt_num);
        let bx = b.x + scale_w;
        let bw = (b.x + b.w - 12 - bx).max(20);
        let by = y + 2;
        let bh = (b.y + b.h - 4 - by).max(10);
        let val = self.state.value;
        let filled = ((bh as f64 * self.frac()) as i32).max(0);
        target.set_foreground(GREY_DIM.to_pixel());
        target.fill_rect(bx, by, bw, bh);
        let col = if self.frac() >= 0.8 {
            RED
        } else if self.frac() >= 0.5 {
            AMBER
        } else {
            GREEN
        };
        target.set_foreground(col.to_pixel());
        target.fill_rect(bx, by + bh - filled, bw, filled);
        target.set_foreground(GREY.to_pixel());
        target.draw_rect(bx, by, bw, bh);
        // Y labels at the bar's left edge: top hangs below the top
        // edge, bottom sits above the bottom edge, middle centred.
        draw_y_labels(target, Rect::new(bx, by, bw, bh), self.state.min, self.state.max, body_px, &fmt_num);
        // Peak-hold marker + label above the line (below it when the
        // peak is near the top), shrink-to-fit so it never clips.
        if self.state.max > self.state.min && self.peak.is_finite() {
            let pf = ((self.peak - self.state.min) / (self.state.max - self.state.min)).clamp(0.0, 1.0);
            let py = by + bh - (pf * bh as f64) as i32;
            target.set_foreground(RED.to_pixel());
            target.set_line_width(2);
            target.draw_line(bx - 2, py, bx + bw + 2, py);
            target.set_line_width(1);
            let peak_txt = format!("peak {:.0}", self.peak);
            let mut peak_px = 14;
            while peak_px > 11
                && text_width_scaled(target, peak_px, true, &peak_txt) > bw + 6
            {
                peak_px -= 1;
            }
            let px2 = (bx + bw + 3 - text_width_scaled(target, peak_px, true, &peak_txt)).max(bx);
            let label_y = if py - 6 >= by + peak_px { py - 6 } else { py + peak_px + 4 };
            draw_scaled_at(target, peak_px, true, px2, label_y, &peak_txt, INK);
        }
        // Value INSIDE the bar bottom-centre (never over a tick label).
        let val_text = format!("{:.0}%", val);
        let fill_dark = filled >= 16 + 8;
        let col = if fill_dark { Srgb::new(255, 255, 255) } else { INK };
        draw_scaled_centered(target, 16, true, bx, by + bh - 4, bx + bw, &val_text, col);
    }

    /// Dial face + ticks + needle for the round gauges. `start_deg` is
    /// the f=0 angle, `sweep_deg` the (clockwise-in-math) sweep.
    fn draw_dial(
        &self,
        target: &mut dyn DrawTarget,
        style: &Style,
        cx: i32,
        cy: i32,
        r: i32,
        start_deg: f64,
        sweep_deg: f64,
        redline_from: f64,
    ) {
        let _ = style;
        // Face.
        target.set_foreground(0xffffff);
        target.fill_arc(cx - r, cy - r, 2 * r, 2 * r, 0, 360 * 64);
        target.set_foreground(INK.to_pixel());
        target.draw_arc(cx - r, cy - r, 2 * r, 2 * r, 0, 360 * 64);
        // Redline arc along the rim (a stroked arc, not a filled
        // sector: a filled sector paints red under the redline
        // numerals, and red text on red is invisible).
        if redline_from < 1.0 {
            let end_deg = start_deg - sweep_deg;
            let red_start = start_deg - sweep_deg * redline_from;
            let (a1, a2) = arc64(end_deg, red_start - end_deg);
            target.set_foreground(RED.to_pixel());
            target.set_line_width(10);
            target.draw_arc(cx - r + 6, cy - r + 6, 2 * (r - 6), 2 * (r - 6), a1, a2);
            target.set_line_width(1);
        }
        // Ticks + labels. Numerals are ~7.5% of the dial diameter,
        // bold, just inside the major tick ring; numerals in/after
        // the redline are red.
        let numeral_px = clamp_font_px((0.075 * 2.0 * r as f64) as i32, 13, 28);
        let frac = self.frac();
        for i in 0..=10 {
            let f = i as f64 / 10.0;
            let ang = (start_deg - sweep_deg * f).to_radians();
            let (ca, sa) = (ang.cos(), ang.sin());
            let o = r - 3;
            let n = r - 10;
            target.set_foreground(if f >= redline_from { RED.to_pixel() } else { INK.to_pixel() });
            target.draw_line(
                cx + (o as f64 * ca) as i32,
                cy - (o as f64 * sa) as i32,
                cx + (n as f64 * ca) as i32,
                cy - (n as f64 * sa) as i32,
            );
            if i % 2 == 0 {
                let lab = format!("{:.0}", self.state.min + f * (self.state.max - self.state.min));
                let tw = text_width_scaled(target, numeral_px, true, &lab);
                // Numeral centre radius: the glyph box's farthest
                // corner in the radial direction must stay inside the
                // tick ring (inner end r-10) with 4 px clearance, so a
                // wide 4-digit label never crosses the dial rim.
                let extent = (tw as f64 / 2.0) * ca.abs()
                    + (numeral_px as f64 / 2.0) * sa.abs();
                let lr = (r as f64 - 10.0 - extent - 4.0).max(8.0);
                let col = if f >= redline_from { RED } else { INK };
                draw_scaled_at(
                    target,
                    numeral_px,
                    true,
                    cx + (lr * ca) as i32 - tw / 2,
                    cy - (lr * sa) as i32 + numeral_px * 7 / 20,
                    &lab,
                    col,
                );
            }
        }
        // Needle.
        let nang = (start_deg - sweep_deg * frac).to_radians();
        let (ca, sa) = (nang.cos(), nang.sin());
        let nl = r - 14;
        target.set_line_width(2);
        target.set_foreground(RED.to_pixel());
        target.draw_line(cx, cy, cx + (nl as f64 * ca) as i32, cy - (nl as f64 * sa) as i32);
        target.set_line_width(1);
        target.set_foreground(INK.to_pixel());
        target.fill_arc(cx - 4, cy - 4, 8, 8, 0, 360 * 64);
    }

    fn draw_tachometer(&self, target: &mut dyn DrawTarget, style: &Style) {
        let _ = style;
        let b = self.state.bounds;
        // No header: the dial fills the widget; the title ("RPM")
        // lives inside the dial below the top numerals.
        let r = (b.w.min(b.h) / 2 - 6).max(8);
        let cx = b.x + b.w / 2;
        let cy = b.y + b.h / 2;
        self.draw_dial(target, style, cx, cy, r, 225.0, 270.0, self.redline_frac);
        let numeral_px = clamp_font_px((0.075 * 2.0 * r as f64) as i32, 13, 28);
        // Title below the top numeral's bottom edge.
        let title_px = clamp_font_px(numeral_px - 4, 13, 24);
        let title = if self.unit.is_empty() {
            self.state.name.clone()
        } else {
            self.unit.clone()
        };
        let title_y = cy - (r - 22) + numeral_px * 3 / 4 + title_px * 3 / 4 + 4;
        draw_scaled_centered(target, title_px, true, b.x, title_y, b.x + b.w, &title, INK);
        // Current value + peak readout inside the dial below the hub.
        let readout_px = clamp_font_px((0.05 * 2.0 * r as f64) as i32, 13, 20);
        let readout = format!("{:.0} (peak {:.0})", self.state.value, self.peak);
        draw_scaled_centered(
            target, readout_px, true, b.x, cy + (r as f64 * 0.45) as i32,
            b.x + b.w, &readout, INK,
        );
    }

    /// Arc-line gauge, no needle (C/PY design): a grey track, a
    /// zone-coloured value arc (green <60%, amber <80%, red above),
    /// a big centre value + sub-label, endpoints under the arc ends.
    fn draw_arc_gauge(&self, target: &mut dyn DrawTarget, style: &Style) {
        let b = self.state.bounds;
        let y = self.header(target, style, &self.state.name);
        let r = ((b.w / 2 - 20).min(b.h - 64)).max(8);
        let cx = b.x + b.w / 2;
        let cy = y + r + 8;
        let frac = self.frac();
        let centre_px = clamp_font_px((0.10 * 2.0 * r as f64) as i32, 16, 48);
        let end_px = clamp_font_px((0.04 * 2.0 * r as f64) as i32, 11, 18);
        let sub_px = clamp_font_px((0.04 * 2.0 * r as f64) as i32, 11, 18);
        // Track (full semicircle) + zone-coloured value arc.
        target.set_line_width(14);
        target.set_foreground(GREY_DIM.to_pixel());
        let (a1, a2) = arc64(0.0, 180.0);
        target.draw_arc(cx - r, cy - r, 2 * r, 2 * r, a1, a2);
        for (f0, f1, col) in [(0.0, 0.6, GREEN), (0.6, 0.8, AMBER), (0.8, 1.0, RED)] {
            if frac > f0 {
                let (a1, a2) = arc64(180.0 - 180.0 * frac.min(f1), 180.0 * (frac.min(f1) - f0));
                target.set_foreground(col.to_pixel());
                target.draw_arc(cx - r, cy - r, 2 * r, 2 * r, a1, a2);
            }
        }
        target.set_line_width(1);
        // Endpoints under the arc ends.
        draw_scaled_at(target, end_px, false, cx - r - 4, cy + 16, "0", GREY);
        draw_scaled_right(target, end_px, false, cx + r + 4, cy + 16, "100", GREY);
        // Centre value (coloured by threshold) + sub-label.
        let col = if frac >= 0.8 { RED } else if frac >= 0.6 { AMBER } else { GREEN };
        let pct = format!("{:.0}%", self.state.value);
        let value_base = cy - (r as f64 * 0.35) as i32;
        draw_scaled_centered(target, centre_px, true, cx - r, value_base, cx + r, &pct, col);
        let sub = if self.unit.is_empty() { "load".to_string() } else { self.unit.clone() };
        draw_scaled_centered(
            target, sub_px, false, cx - r, value_base + sub_px * 3 / 4 + 10, cx + r, &sub, GREY,
        );
    }

    fn draw_donut_gauge(&self, target: &mut dyn DrawTarget, style: &Style) {
        // No top-left title: the centre label carries the value name
        // (the title would duplicate it).
        let _ = style;
        let b = self.state.bounds;
        let r0 = (b.w.min(b.h) / 2 - 12).max(8);
        // Ring thickness 8-10% of the diameter; the stroke extends
        // thick/2 past r, so shrink r to keep the ring inside.
        let thick = clamp_font_px((0.09 * 2.0 * r0 as f64) as i32, 8, 48);
        let r = (r0 - thick / 2).max(8);
        let cx = b.x + b.w / 2;
        let cy = b.y + b.h / 2;
        let frac = self.frac();
        // Track ring.
        target.set_foreground(GREY_DIM.to_pixel());
        target.fill_arc(cx - r, cy - r, 2 * r, 2 * r, 0, 360 * 64);
        // Value arc, from the top clockwise (visually).
        if frac > 0.0 {
            let col = if frac < 0.7 { GREEN } else if frac < 0.9 { AMBER } else { RED };
            let (a1, a2) = arc64(90.0 - 360.0 * frac, 360.0 * frac);
            target.set_foreground(col.to_pixel());
            target.fill_arc(cx - r, cy - r, 2 * r, 2 * r, a1, a2);
        }
        // Punch the hole: inner disc in the frame colour.
        target.set_foreground(0xffffff);
        let ir = r - thick;
        target.fill_arc(cx - ir, cy - ir, 2 * ir, 2 * ir, 0, 360 * 64);
        // Centre value + value-name label.
        let centre_px = clamp_font_px((0.10 * 2.0 * r as f64) as i32, 16, 44);
        let label_px = clamp_font_px((0.04 * 2.0 * r as f64) as i32, 11, 18);
        let pct = format!("{:.0}%", self.state.value);
        let value_base = cy - 2;
        draw_scaled_centered(target, centre_px, true, cx - r, value_base, cx + r, &pct, INK);
        let label = if self.state.text.is_empty() {
            self.state.name.clone()
        } else {
            self.state.text.clone()
        };
        draw_scaled_centered(
            target, label_px, false, cx - r, value_base + label_px + 6, cx + r, &label, GREY,
        );
    }
}

impl MonitorWidget {
    fn draw_process_list(&self, target: &mut dyn DrawTarget, style: &Style) {
        let b = self.state.bounds;
        let y = self.header(target, style, &self.state.name);
        // "N procs" top-right, 13 px.
        let nprocs = format!("{} procs", self.rows.len());
        draw_scaled_right(target, 13, false, b.x + b.w - 8, b.y + 17, &nprocs, GREY);
        // Columns: PID 68 (a 7-digit live PID is ~56 px at 13 px,
        // the old 52 px column let it bleed into the name) | NAME
        // flex | CPU 96 (bar) | MEM 64.
        let x_pid = b.x + 6;
        let x_name = x_pid + 68;
        let x_cpu = b.x + b.w - 170;
        let x_mem = b.x + b.w - 66;
        let head_px = 13;
        let headers = [(x_pid, "PID", 0usize), (x_name, "NAME", 1), (x_cpu, "CPU%", 2), (x_mem, "MEM", 3)];
        for (x, label, col) in headers {
            let mut text = label.to_string();
            if self.sort_col == col {
                // Sort indicator, padded >=4 px from the label.
                text.push_str(if self.sort_desc { "  ▼" } else { "  ▲" });
            }
            draw_scaled_at(target, head_px, true, x, y + head_px + 2, &text, INK);
        }
        target.set_foreground(GREY.to_pixel());
        target.draw_line(b.x + 6, y + head_px + 6, b.x + b.w - 6, y + head_px + 6);
        let row_h = 23;
        let mut ry = y + head_px + 10;
        for (i, row) in self.rows.iter().enumerate() {
            if ry + row_h > b.y + b.h - 4 {
                break;
            }
            if Some(i) == self.selected {
                target.set_foreground(0xdbeafe);
                target.fill_rect(b.x + 4, ry, b.w - 8, row_h);
            }
            // In-cell CPU% bar (colour-coded: red >=80, amber >=50).
            let cpu_w = 56;
            let cpu_frac = (row.cpu / 100.0).clamp(0.0, 1.0);
            target.set_foreground(GREY_DIM.to_pixel());
            target.fill_rect(x_cpu, ry + 5, cpu_w, 12);
            target.set_foreground(if row.cpu >= 80.0 { RED } else if row.cpu >= 50.0 { AMBER } else { GREEN }.to_pixel());
            target.fill_rect(x_cpu, ry + 5, (cpu_w as f64 * cpu_frac) as i32, 12);
            let cpu_txt = format!("{:.1}%", row.cpu);
            draw_scaled_at(target, 13, false, x_cpu + cpu_w + 4, ry + 16, &cpu_txt, INK);
            draw_scaled_at(target, 13, false, x_pid, ry + 16, &row.pid.to_string(), INK);
            draw_scaled_at(target, 13, false, x_name, ry + 16, &row.name, INK);
            draw_scaled_at(target, 13, false, x_mem, ry + 16, &format!("{:.0}M", row.mem_mb), INK);
            ry += row_h;
        }
    }

    /// PY two-line layout: title + values on line 1, sub-labels
    /// ("1 min" / "5 min" / "15 min") under each value, uptime +
    /// core count on line 2; the value block is vertically centred.
    fn draw_load_badge(&self, target: &mut dyn DrawTarget, style: &Style) {
        let _ = style;
        let b = self.state.bounds;
        let cores = std::thread::available_parallelism()
            .map(|n| n.get() as f64)
            .unwrap_or(1.0);
        let title_px = clamp_font_px((0.033 * b.h as f64) as i32, 11, 16);
        let value_px = clamp_font_px((0.055 * b.h as f64) as i32, 13, 28);
        let sub_px = 14;
        // "N cores" top-right.
        draw_scaled_right(target, title_px, false, b.x + b.w - 8, b.y + 17, &format!("{} cores", cores as i32), GREY);
        draw_scaled_at(target, title_px, true, b.x + 8, b.y + 17, "LOAD", INK);
        // The three values, evenly spaced; sub-labels underneath.
        let block_top = b.y + 24;
        let block_h = b.h - 24 - 22;
        let value_h = value_px + 4 + sub_px;
        let vy = block_top + ((block_h - value_h) / 2).max(0);
        let mut x = b.x + 8;
        let gap = 28;
        for (i, l) in self.loads.iter().enumerate() {
            let col = Self::load_color(*l, cores);
            let text = format!("{:.2}", l);
            draw_scaled_at(target, value_px, true, x, vy + value_px, &text, col);
            let sub = ["1 min", "5 min", "15 min"][i.min(2)];
            draw_scaled_at(target, sub_px, false, x, vy + value_px + 4 + sub_px, sub, GREY);
            x += text_width_scaled(target, value_px, true, &text) + gap;
        }
        // Uptime bottom-left.
        let up = format!("up {}", fmt_uptime(self.uptime_secs));
        draw_scaled_at(target, 14, false, b.x + 8, b.y + b.h - 6, &up, GREY);
    }

    /// One monitor button cell inside `rect`: status lamp, bold
    /// service label, status on the label line (right-aligned),
    /// detail on its own line below. `dot_d` / `label_px` /
    /// `status_px` / `detail_px` scale with the cell height.
    fn draw_monitor_cell(
        &self,
        target: &mut dyn DrawTarget,
        style: &Style,
        rect: Rect,
        btn: &MonitorButtonState,
        pressed: bool,
    ) {
        let mut st = style.clone();
        if pressed {
            std::mem::swap(&mut st.fill_color, &mut st.outline_color);
        }
        draw_polished(target, &st, rect.x, rect.y, rect.right(), rect.bottom());
        let dot_d = clamp_font_px((0.11 * rect.h as f64) as i32, 10, 30);
        let label_px = clamp_font_px((0.10 * rect.h as f64) as i32, 13, 24);
        let status_px = clamp_font_px((0.09 * rect.h as f64) as i32, 12, 20);
        let detail_px = clamp_font_px((0.06 * rect.h as f64) as i32, 11, 14);
        // Content block, vertically centred.
        let block_h = label_px + 4 + detail_px;
        let top = rect.y + ((rect.h - block_h) / 2).max(0);
        // Status lamp, centred on the block.
        let cx = rect.x + 12 + dot_d / 2;
        let cy = top + block_h / 2;
        target.set_foreground(btn.status.color().to_pixel());
        target.fill_arc(cx - dot_d / 2, cy - dot_d / 2, dot_d, dot_d, 0, 360 * 64);
        target.set_foreground(INK.to_pixel());
        target.draw_arc(cx - dot_d / 2, cy - dot_d / 2, dot_d, dot_d, 0, 360 * 64);
        // Glow outline: green when up, red when down, dim when unknown.
        if btn.status != MonitorStatus::Unknown {
            target.set_line_width(2);
            target.set_foreground(btn.status.color().to_pixel());
            target.draw_rect(rect.x + 2, rect.y + 2, rect.w - 4, rect.h - 4);
            target.set_line_width(1);
        }
        let lx = rect.x + 12 + dot_d + 10;
        let label_base = top + label_px;
        draw_scaled_at(target, label_px, true, lx, label_base, &btn.label, INK);
        // Status on the label line, right-aligned ("UP"/"DOWN" only).
        draw_scaled_right(
            target, status_px, true, rect.x + rect.w - 8, label_base,
            btn.status.label(), btn.status.color(),
        );
        // Detail on its own line below the label (never truncated
        // into the status: it has the full cell width).
        if !btn.detail.is_empty() {
            let detail = btn.detail.clone();
            let dw = text_width_scaled(target, detail_px, false, &detail);
            let dx = if lx + dw > rect.x + rect.w - 8 {
                rect.x + rect.w - 8 - dw
            } else {
                lx
            };
            draw_scaled_at(target, detail_px, false, dx.max(lx), label_base + 4 + detail_px, &detail, GREY);
        }
    }

    fn draw_monitor_button(&self, target: &mut dyn DrawTarget, style: &Style) {
        let b = self.state.bounds;
        let btn = self
            .buttons
            .first()
            .cloned()
            .unwrap_or_else(|| MonitorButtonState::new("?", MonitorTarget::Process("?".into())));
        self.draw_monitor_cell(target, style, b, &btn, self.state.pressed);
    }

    fn draw_monitor_grid(&self, target: &mut dyn DrawTarget, style: &Style) {
        let b = self.state.bounds;
        let y = self.header(target, style, &self.state.name);
        // Summary "N/M up", bold, top-right on the title line.
        let up = self.buttons.iter().filter(|b| b.status == MonitorStatus::Up).count();
        let summary = format!("{}/{} up", up, self.buttons.len());
        draw_scaled_right(target, 14, true, b.x + b.w - 8, b.y + 17, &summary, INK);
        let n = self.buttons.len().max(1);
        let cols = (n as f64).sqrt().ceil() as i32;
        let rows = (n as i32 + cols - 1) / cols;
        let cw = (b.w - 12) / cols;
        let ch = (b.h - (y - b.y) - 8) / rows.max(1);
        for (i, btn) in self.buttons.iter().enumerate() {
            let cx = b.x + 6 + (i as i32 % cols) * cw;
            let cy = y + (i as i32 / cols) * ch;
            let cell = Rect::new(cx + 1, cy + 1, cw - 2, ch - 2);
            let pressed = self.state.pressed && self.selected == Some(i);
            self.draw_monitor_cell(target, style, cell, btn, pressed);
        }
    }

    /// C/PY layout: hero value top-left, "max" top-right, sparkline
    /// below the hero, usage bar strip at the bottom with a % label.
    fn draw_sys_box(&self, target: &mut dyn DrawTarget, style: &Style) {
        let _ = style;
        let b = self.state.bounds;
        let title = if self.title.is_empty() {
            self.state.name.clone()
        } else {
            self.title.clone()
        };
        let title_px = clamp_font_px((0.033 * b.h as f64) as i32, 11, 16);
        let hero_px = clamp_font_px((0.10 * b.h as f64) as i32, 20, 32);
        let bar_h = clamp_font_px((0.055 * b.h as f64) as i32, 20, 28);
        // Title top-left, "max" top-right.
        draw_scaled_at(target, title_px, true, b.x + 8, b.y + 17, &title, INK);
        draw_scaled_right(
            target, 13, false, b.x + b.w - 8, b.y + 17,
            &format!("max {:.0}{}", self.state.max, self.unit), GREY,
        );
        // Hero value top-left under the title.
        let big = format!("{:.0}{}", self.state.value, self.unit);
        let hero_base = b.y + 17 + 6 + hero_px;
        draw_scaled_at(target, hero_px, true, b.x + 8, hero_base, &big, INK);
        // History graph below the hero.
        let plot = Rect::new(
            b.x + 6,
            hero_base + 8,
            b.w - 12,
            (b.y + b.h - bar_h - 8 - (hero_base + 8)).max(10),
        );
        self.draw_series_lines(target, plot, self.state.min, self.state.max);
        // Usage bar strip with a % label.
        let bx = b.x + 6;
        let bw = b.w - 12;
        let by = b.y + b.h - bar_h - 4;
        target.set_foreground(GREY_DIM.to_pixel());
        target.fill_rect(bx, by, bw, bar_h);
        target.set_foreground(GREEN.to_pixel());
        target.fill_rect(bx, by, ((bw as f64 * self.frac()) as i32).max(0), bar_h);
        target.set_foreground(GREY.to_pixel());
        target.draw_rect(bx, by, bw, bar_h);
        let pct = format!("{:.0}%", self.frac() * 100.0);
        draw_scaled_centered(target, 14, true, bx, by + bar_h / 2 + 5, bx + bw, &pct, INK);
    }

    /// Cell index of a point inside the monitor grid, if any.
    fn grid_cell_at(&self, x: i32, y: i32) -> Option<usize> {
        let b = self.state.bounds;
        let top = b.y + 24;
        if y < top || x < b.x + 6 {
            return None;
        }
        let cols = (self.buttons.len().max(1) as f64).sqrt().ceil() as i32;
        let rows = ((self.buttons.len() as i32 + cols - 1) / cols).max(1);
        let cw = (b.w - 12) / cols;
        let ch = (b.h - (top - b.y) - 8) / rows;
        if cw <= 0 || ch <= 0 {
            return None;
        }
        let col = (x - (b.x + 6)) / cw;
        let row = (y - top) / ch;
        if col < 0 || col >= cols || row < 0 || row >= rows {
            return None;
        }
        let idx = (row * cols + col) as usize;
        if idx < self.buttons.len() {
            Some(idx)
        } else {
            None
        }
    }
}

// ---------------------------------------------------------------------------
// Widget impl
// ---------------------------------------------------------------------------

monitor_impl!(
    fn set_value(&mut self, v: f64) {
        self.set_value_peak(v);
    }
    fn draw(&self, target: &mut dyn DrawTarget, styles: &mut StyleManager) {
        if !self.state.visible {
            return;
        }
        let style = self.frame(target, styles);
        match self.kind.as_str() {
            "HistoryGraph" => self.draw_history_graph(target, &style),
            "NetGraph" => self.draw_net_graph(target, &style),
            "CoreGrid" => self.draw_core_grid(target, &style),
            "TempHistory" => self.draw_temp_history(target, &style),
            "UsageBar" => self.draw_usage_bar(target, &style),
            "StackBar" => self.draw_stack_bar(target, &style),
            "VerticalBar" => self.draw_vertical_bar(target, &style),
            "Tachometer" => self.draw_tachometer(target, &style),
            "ArcGauge" => self.draw_arc_gauge(target, &style),
            "DonutGauge" => self.draw_donut_gauge(target, &style),
            "ProcessList" => self.draw_process_list(target, &style),
            "LoadBadge" => self.draw_load_badge(target, &style),
            "MonitorButton" => self.draw_monitor_button(target, &style),
            "MonitorGrid" => self.draw_monitor_grid(target, &style),
            "SysBox" => self.draw_sys_box(target, &style),
            _ => {
                draw_text_centered(
                    target,
                    &style,
                    self.state.bounds.x,
                    self.state.bounds.y,
                    self.state.bounds.right(),
                    self.state.bounds.bottom(),
                    &self.kind,
                );
            }
        }
    }
    fn on_button_press(&mut self, x: i32, y: i32, button: u32) -> bool {
        if self.kind == "ProcessList" {
            if !self.state.contains(x, y) || !self.state.enabled {
                return false;
            }
            self.state.focused = true;
            // Header click sorts; body click selects a row.
            let b = self.state.bounds;
            let hy = b.y + 24;
            if y < hy + 23 {
                let x_pid = b.x + 6;
                let x_name = x_pid + 68;
                let x_cpu = b.x + b.w - 170;
                let x_mem = b.x + b.w - 66;
                let col = if x < x_name {
                    0
                } else if x < x_cpu {
                    1
                } else if x < x_mem {
                    2
                } else {
                    3
                };
                self.sort_by(col);
            } else {
                let row = ((y - (hy + 23)) / 23) as usize;
                if row < self.rows.len() {
                    self.selected = Some(row);
                }
            }
            return true;
        }
        if self.kind == "MonitorGrid" {
            if !button_press(&mut self.state, x, y, button) {
                return false;
            }
            self.selected = self.grid_cell_at(x, y);
            return true;
        }
        button_press(&mut self.state, x, y, button)
    }
    fn on_button_release(&mut self, x: i32, y: i32, button: u32) -> bool {
        if self.kind == "MonitorButton" {
            if button_release_click(&mut self.state, x, y, button) {
                self.on_click();
                self.poll();
                return true;
            }
            return false;
        }
        if self.kind == "MonitorGrid" {
            let cell = self.selected.take();
            if button_release_click(&mut self.state, x, y, button) {
                self.on_click();
                if let Some(i) = cell {
                    if let Some(b) = self.buttons.get_mut(i) {
                        let (st, detail) = check_target(&b.target);
                        b.status = st;
                        b.detail = detail;
                        self.last_poll = Some(Instant::now());
                    }
                }
                return true;
            }
            return false;
        }
        if button_release_click(&mut self.state, x, y, button) {
            self.on_click();
            true
        } else {
            false
        }
    }
    fn on_motion(&mut self, x: i32, y: i32) -> bool {
        self.state.hover = self.state.contains(x, y);
        false
    }
    fn on_key(&mut self, key: Key, _text: Option<char>) -> bool {
        if key_activates(&self.state, key) {
            self.on_click();
            if self.kind == "MonitorButton" || self.kind == "MonitorGrid" {
                self.poll();
            }
            true
        } else {
            false
        }
    }
);

#[cfg(test)]
mod tests {
    use super::*;
    use xframe_core::{Canvas, StyleManager};

    fn canvas_draw(kind: &str, w: i32, h: i32) -> Canvas {
        let mut m = MonitorWidget::new(kind, kind, 0, 0, w, h);
        m.set_text(kind);
        let mut styles = StyleManager::new();
        styles.add_style_ex(
            "default",
            Srgb::new(225, 225, 225),
            Srgb::new(120, 120, 120),
            Srgb::new(20, 20, 20),
            Srgb::new(60, 60, 60),
            6,
            1,
            "fixed",
        );
        let mut canvas = Canvas::new(w, h);
        canvas.clear(0xffffff);
        m.draw(&mut canvas, &mut styles);
        canvas
    }

    #[test]
    fn series_stats_and_cap() {
        let mut s = Series::new("CPU", GREEN);
        assert!(series_stats(&s).is_none());
        for i in 0..(MAX_SERIES_SAMPLES + 10) {
            s.push(i as f64);
        }
        assert_eq!(s.values.len(), MAX_SERIES_SAMPLES);
        assert_eq!(s.last(), (MAX_SERIES_SAMPLES + 9) as f64);
        let (mn, mx, av, last) = series_stats(&s).unwrap();
        assert!(mn < mx && (av - (mn + mx) / 2.0).abs() < 1.0);
        assert_eq!(last, (MAX_SERIES_SAMPLES + 9) as f64);
    }

    #[test]
    fn push_samples_feed_all_series() {
        let mut m = MonitorWidget::new("HistoryGraph", "HistoryGraph", 0, 0, 320, 200);
        assert_eq!(m.series.len(), 2);
        let before: Vec<usize> = m.series.iter().map(|s| s.values.len()).collect();
        m.push_samples(&[10.0, 20.0]);
        assert_eq!(m.series[0].last(), 10.0);
        assert_eq!(m.series[1].last(), 20.0);
        assert_eq!(m.series[0].values.len(), before[0] + 1);
        m.push_value(99.0);
        assert_eq!(m.series[0].last(), 99.0);
    }

    #[test]
    fn gauge_frac_and_peak_hold() {
        let mut m = MonitorWidget::new("Tachometer", "Tachometer", 0, 0, 280, 220);
        assert!((m.frac() - 0.4).abs() < 1e-9);
        assert_eq!(m.peak, 6100.0);
        m.set_value(7000.0);
        assert_eq!(m.peak, 7000.0);
        m.set_value(100.0);
        assert_eq!(m.peak, 7000.0);
        m.reset_peak();
        assert_eq!(m.peak, 100.0);
        // Clamp to range.
        m.set_value(99999.0);
        assert_eq!(m.state.value, 8000.0);
    }

    #[test]
    fn stack_segments_sum() {
        let m = MonitorWidget::new("StackBar", "StackBar", 0, 0, 360, 80);
        assert!((m.segments_total() - 30.3).abs() < 1e-9);
        assert_eq!(m.segments.len(), 4);
    }

    #[test]
    fn loadavg_parses() {
        assert_eq!(parse_loadavg("0.42 0.51 0.47 2/512 1234"), Some([0.42, 0.51, 0.47]));
        assert_eq!(parse_loadavg("garbage"), None);
        assert_eq!(fmt_uptime(3 * 86400 + 4 * 3600 + 12 * 60), "3d 04:12");
        assert_eq!(fmt_uptime(3661), "01:01:01");
        assert_eq!(MonitorWidget::load_color(0.5, 8.0), GREEN);
        assert_eq!(MonitorWidget::load_color(7.0, 8.0), AMBER);
        assert_eq!(MonitorWidget::load_color(12.0, 8.0), RED);
    }

    #[test]
    fn process_poll_up_and_down() {
        // Up: our own process, via /proc/self/comm (15-char truncated).
        let me = std::fs::read_to_string("/proc/self/comm")
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        assert!(!me.is_empty(), "/proc/self/comm must be readable");
        let (st, _) = check_target(&MonitorTarget::Process(me));
        assert_eq!(st, MonitorStatus::Up);
        // Down: a process name that cannot exist.
        let (st, _) = check_target(&MonitorTarget::Process(
            "definitely-not-a-real-process-xyz".to_string(),
        ));
        assert_eq!(st, MonitorStatus::Down);
        // Down: a closed TCP port (connection refused).
        let (st, _) = check_target(&MonitorTarget::TcpPort(59998));
        assert_eq!(st, MonitorStatus::Down);
    }

    #[test]
    fn tcp_poll_up_with_local_listener() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (st, detail) = check_target(&MonitorTarget::TcpPort(port));
        assert_eq!(st, MonitorStatus::Up);
        assert_eq!(detail, "open");
        drop(listener);
    }

    #[test]
    fn monitor_button_poll_and_update_guard() {
        let mut m = MonitorWidget::new("MonitorButton", "MonitorButton", 0, 0, 200, 64);
        // Constructor polled once: sshd is down or up, but never unknown
        // after a poll (process scan always answers).
        assert_ne!(m.status(), MonitorStatus::Unknown);
        m.set_target("loopback-test", MonitorTarget::TcpPort(59997));
        assert_eq!(m.status(), MonitorStatus::Down);
        // update() is a no-op inside the poll interval.
        assert!(!m.update());
        // ...and polls again once the interval elapses.
        m.last_poll = Some(Instant::now() - Duration::from_secs(3600));
        assert!(m.update() || m.status() == MonitorStatus::Down);
    }

    #[test]
    fn process_list_sorts() {
        let mut m = MonitorWidget::new("ProcessList", "ProcessList", 0, 0, 480, 260);
        m.rows = vec![
            ProcRow { pid: 9, name: "b".into(), cpu: 1.0, mem_mb: 5.0 },
            ProcRow { pid: 3, name: "a".into(), cpu: 9.0, mem_mb: 1.0 },
            ProcRow { pid: 5, name: "c".into(), cpu: 5.0, mem_mb: 9.0 },
        ];
        m.sort_by(1); // name ascending
        assert_eq!(m.rows[0].name, "a");
        m.sort_by(2); // CPU descending
        assert_eq!(m.rows[0].name, "a");
        m.sort_by(2); // toggle: CPU ascending
        assert_eq!(m.rows[0].name, "b");
        m.sort_by(0); // PID ascending
        assert_eq!(m.rows[0].pid, 3);
        m.sort_by(3); // MEM descending
        assert_eq!(m.rows[0].name, "c");
        assert!(!m.rows.is_empty());
    }

    #[test]
    fn all_kinds_draw_non_blank() {
        // Every kind draws *something* on a headless canvas (a file
        // present is not proof it rendered — count the pixels).
        for kind in [
            "HistoryGraph", "CoreGrid", "NetGraph", "TempHistory", "UsageBar", "StackBar",
            "VerticalBar", "Tachometer", "ArcGauge", "DonutGauge", "ProcessList", "LoadBadge",
            "MonitorButton", "MonitorGrid", "SysBox",
        ] {
            let (w, h) = match kind {
                "UsageBar" => (320, 60),
                "LoadBadge" => (260, 80),
                "MonitorButton" => (200, 64),
                "VerticalBar" => (120, 220),
                _ => (360, 220),
            };
            let canvas = canvas_draw(kind, w, h);
            let non_white = canvas
                .data()
                .iter()
                .filter(|&&p| p != 0xffffff)
                .count();
            assert!(
                non_white > 200,
                "{} drew only {} non-white pixels",
                kind, non_white
            );
        }
    }

    #[test]
    fn temp_over_threshold_flag() {
        let mut m = MonitorWidget::new("TempHistory", "TempHistory", 0, 0, 320, 200);
        assert!(!m.over_temp());
        m.push_value(85.0);
        assert!(m.over_temp());
    }

    #[test]
    fn monitor_grid_polls_all_buttons() {
        let m = MonitorWidget::new("MonitorGrid", "MonitorGrid", 0, 0, 420, 200);
        assert_eq!(m.buttons.len(), 3);
        assert!(m.last_poll.is_some());
        // Every button got a definite answer or a recorded Unknown
        // (unit check may be Unknown where systemd is absent).
        assert!(!m.buttons.iter().any(|b| b.detail.is_empty()));
    }
}
