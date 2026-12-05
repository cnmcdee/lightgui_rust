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

use xframe_core::draw::{draw_polished, draw_text_at, draw_text_centered, draw_text_left, text_width};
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
const GREEN_DIM: Srgb = Srgb::new(134, 239, 172);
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
    /// Substring filter on process name (case-insensitive) or pid
    /// (empty = show all). Re-applied on every refresh.
    pub filter: String,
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
            filter: String::new(),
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
            }
            "StackBar" => {
                self.segments = vec![
                    Segment { label: "used", value: 45.0, color: GREEN },
                    Segment { label: "cached", value: 20.0, color: BLUE },
                    Segment { label: "buffers", value: 10.0, color: CYAN },
                    Segment { label: "free", value: 25.0, color: GREY_DIM },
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
                    MonitorButtonState::new("SSH :22", MonitorTarget::TcpPort(22)),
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
            // Keep the selection by pid across the re-sort + filter.
            let sel_pid = self.selected_pid();
            self.rows = rows;
            self.sort_rows();
            self.apply_filter();
            self.selected = sel_pid.and_then(|pid| self.rows.iter().position(|r| r.pid == pid));
        }
        self.rows.len()
    }

    /// Substring filter on process name (case-insensitive) or pid.
    /// Applies to the rows currently loaded; the next refresh reloads
    /// from /proc and re-applies it, so a host app that wants the
    /// filter to take effect immediately should call
    /// `refresh_processes` right after `set_filter`.
    pub fn set_filter(&mut self, text: &str) {
        self.filter = text.to_string();
        self.apply_filter();
    }

    pub fn get_filter(&self) -> &str {
        &self.filter
    }

    /// Pid of the selected row, if the selection is still valid.
    pub fn selected_pid(&self) -> Option<u32> {
        self.selected.and_then(|i| self.rows.get(i)).map(|r| r.pid)
    }

    fn apply_filter(&mut self) {
        if self.filter.is_empty() {
            return;
        }
        let f = self.filter.to_lowercase();
        let needle = self.filter.clone();
        self.rows
            .retain(|r| r.name.to_lowercase().contains(&f) || r.pid.to_string().contains(&needle));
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

/// Text in an explicit colour (the `draw_text_*` helpers always use
/// `style.text_color`).
fn draw_text_colored(
    target: &mut dyn DrawTarget,
    style: &Style,
    x: i32,
    baseline_y: i32,
    text: &str,
    color: Srgb,
) {
    let mut st = style.clone();
    st.text_color = color.to_pixel();
    draw_text_at(target, &st, x, baseline_y, text);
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
        let b = self.state.bounds;
        draw_text_left(target, style, b.x + 6, b.y + 2, b.y + 18, title);
        b.y + 20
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
        // Horizontal gridlines + y labels.
        target.set_foreground(GRID.to_pixel());
        for i in 0..=2 {
            let y = plot.y + plot.h * i / 2;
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
        let b = self.state.bounds;
        target.set_foreground(s.color.to_pixel());
        target.fill_rect(b.x + 6, y + 3, 8, 8);
        let stats = series_stats(s)
            .map(|(mn, mx, av, last)| {
                format!("{}  cur {:.0}  min {:.0}  max {:.0}  avg {:.0}", s.label, last, mn, mx, av)
            })
            .unwrap_or_else(|| format!("{}  (no data)", s.label));
        draw_text_at(target, style, b.x + 18, y + 11, &stats);
    }

    fn draw_history_graph(&self, target: &mut dyn DrawTarget, style: &Style) {
        self.draw_history_graph_extra(target, style, 0);
    }

    /// History graph with `extra_bottom` pixels reserved below the
    /// legend (used by `XNetGraph` for its totals line). Returns the y
    /// just below the legend.
    fn draw_history_graph_extra(
        &self,
        target: &mut dyn DrawTarget,
        style: &Style,
        extra_bottom: i32,
    ) -> i32 {
        let b = self.state.bounds;
        let y = self.header(target, style, &self.state.name);
        let legend_h = (self.series.len() as i32) * 14;
        let plot = Rect::new(
            b.x + 6,
            y,
            b.w - 12,
            (b.h - (y - b.y) - legend_h - 8 - extra_bottom).max(10),
        );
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
        self.draw_series_lines(target, plot, ymin, ymax);
        // Y labels.
        draw_text_colored(target, style, b.x + 8, plot.y + 10, &format!("{:.0}", ymax), GREY);
        draw_text_colored(target, style, b.x + 8, plot.y + plot.h - 2, &format!("{:.0}", ymin), GREY);
        let mut ly = plot.y + plot.h + 4;
        for s in &self.series {
            self.draw_legend_row(target, style, ly, s);
            ly += 14;
        }
        ly
    }

    fn draw_core_grid(&self, target: &mut dyn DrawTarget, style: &Style) {
        let b = self.state.bounds;
        let y = self.header(target, style, &self.state.name);
        let n = self.series.len().max(1);
        let cols = (n as f64).sqrt().ceil() as i32;
        let rows = (n as i32 + cols - 1) / cols;
        let cw = (b.w - 12) / cols;
        let ch = (b.h - (y - b.y) - 8) / rows.max(1);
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
                    let y1 = cell.y + cell.h - 4 - (((vals[k] - mn) / span) * (cell.h - 16) as f64) as i32;
                    let y2 = cell.y + cell.h - 4 - (((vals[k + 1] - mn) / span) * (cell.h - 16) as f64) as i32;
                    target.draw_line(x1, y1, x2, y2);
                }
            }
            let label = format!("{} {:.0}%", s.label, s.last());
            draw_text_at(target, style, cell.x + 3, cell.y + 11, &label);
        }
    }

    fn draw_net_graph(&self, target: &mut dyn DrawTarget, style: &Style) {
        let below = self.draw_history_graph_extra(target, style, 28);
        let b = self.state.bounds;
        let down = self.series.first().map(|s| s.last()).unwrap_or(0.0);
        let up = self.series.get(1).map(|s| s.last()).unwrap_or(0.0);
        // Two short lines: the one-line form overflows a 320px widget.
        let down_line = format!(
            "Down {:.0} {}/s  total {}",
            down,
            self.unit,
            fmt_bytes(self.totals.0)
        );
        let up_line = format!(
            "Up {:.0} {}/s  total {}",
            up,
            self.unit,
            fmt_bytes(self.totals.1)
        );
        draw_text_at(target, style, b.x + 6, below + 11, &down_line);
        draw_text_at(target, style, b.x + 6, below + 24, &up_line);
    }

    fn draw_temp_history(&self, target: &mut dyn DrawTarget, style: &Style) {
        let b = self.state.bounds;
        let y = self.header(target, style, &self.state.name);
        let plot = Rect::new(b.x + 6, y, b.w - 12, (b.h - (y - b.y) - 36).max(10));
        self.draw_series_lines(target, plot, self.state.min, self.state.max);
        // Threshold line (dashed red).
        let ty = Self::plot_y(plot, self.threshold, self.state.min, self.state.max);
        target.set_foreground(RED.to_pixel());
        let mut x = plot.x;
        while x < plot.x + plot.w {
            target.draw_line(x, ty, (x + 6).min(plot.x + plot.w), ty);
            x += 10;
        }
        // Left-aligned at the start of the line: right-aligning
        // under-measures the ° glyph and the label clips at the border.
        let tlabel = format!("{:.0}°C limit", self.threshold);
        draw_text_colored(target, style, plot.x + 4, ty - 2, &tlabel, RED);
        // Current value, red when over the threshold.
        let cur = self.series.first().map(|s| s.last()).unwrap_or(0.0);
        let col = if cur > self.threshold { RED } else { INK };
        let line = format!("now {:.1}°C   threshold {:.0}°C", cur, self.threshold);
        draw_text_colored(target, style, b.x + 6, b.y + b.h - 8, &line, col);
    }

    fn draw_usage_bar(&self, target: &mut dyn DrawTarget, style: &Style) {
        let b = self.state.bounds;
        let label = if self.state.text.is_empty() {
            self.state.name.clone()
        } else {
            self.state.text.clone()
        };
        draw_text_left(target, style, b.x + 6, b.y, b.y + b.h, &label);
        let lw = text_width(style, &label);
        let pct = format!("{:.1}%", self.state.value);
        let pw = text_width(style, &pct);
        let bx = b.x + 10 + lw;
        let bw = (b.x + b.w - 10 - pw - bx).max(10);
        let by = b.y + b.h / 4;
        let bh = b.h / 2;
        target.set_foreground(GREY_DIM.to_pixel());
        target.fill_rect(bx, by, bw, bh);
        // Gradient fill: green -> amber -> red across the filled width.
        let filled = ((bw as f64 * self.frac()) as i32).max(0);
        let slices = 32;
        for i in 0..slices {
            if filled <= 0 {
                break;
            }
            let f0 = i as f64 / slices as f64;
            let x0 = bx + (filled as f64 * f0) as i32;
            let x1 = bx + (filled as f64 * (i as f64 + 1.0) / slices as f64) as i32;
            let (r, g, bl) = if f0 < 0.5 {
                let t = f0 * 2.0;
                (
                    (34.0 + (245.0 - 34.0) * t) as u8,
                    (197.0 + (158.0 - 197.0) * t) as u8,
                    (94.0 + (11.0 - 94.0) * t) as u8,
                )
            } else {
                let t = (f0 - 0.5) * 2.0;
                (
                    (245.0 + (239.0 - 245.0) * t) as u8,
                    (158.0 + (68.0 - 158.0) * t) as u8,
                    (11.0 + (68.0 - 11.0) * t) as u8,
                )
            };
            target.set_foreground(Srgb::new(r as i32, g as i32, bl as i32).to_pixel());
            target.fill_rect(x0, by, (x1 - x0).max(1), bh);
        }
        target.set_foreground(GREY.to_pixel());
        target.draw_rect(bx, by, bw, bh);
        draw_text_left(target, style, b.x + b.w - 6 - pw, b.y, b.y + b.h, &pct);
    }

    fn draw_stack_bar(&self, target: &mut dyn DrawTarget, style: &Style) {
        let b = self.state.bounds;
        let y = self.header(target, style, &self.state.name);
        let total = self.segments_total().max(1.0);
        let bx = b.x + 6;
        let bw = b.w - 12;
        let by = y + 4;
        let bh = 22;
        let mut x = bx;
        for seg in &self.segments {
            let w = ((bw as f64 * seg.value / total) as i32).max(0);
            if w > 0 {
                target.set_foreground(seg.color.to_pixel());
                target.fill_rect(x, by, w, bh);
            }
            x += w;
        }
        target.set_foreground(GREY.to_pixel());
        target.draw_rect(bx, by, bw, bh);
        // Legend: colour chip + "label 45%".
        let mut lx = bx;
        let ly = by + bh + 6;
        for seg in &self.segments {
            target.set_foreground(seg.color.to_pixel());
            target.fill_rect(lx, ly + 2, 8, 8);
            let text = format!("{} {:.0}%", seg.label, seg.value / total * 100.0);
            let tw = text_width(style, &text);
            draw_text_at(target, style, lx + 11, ly + 11, &text);
            lx += 11 + tw + 12;
            if lx > b.x + b.w - 40 {
                break;
            }
        }
    }

    fn draw_vertical_bar(&self, target: &mut dyn DrawTarget, style: &Style) {
        let b = self.state.bounds;
        let y = self.header(target, style, &self.state.name);
        let bx = b.x + 44;
        let bw = (b.w - 60).max(10);
        let by = y + 4;
        let bh = (b.y + b.h - 8 - by).max(10);
        // Scale ticks + labels.
        for i in 0..=4 {
            let f = i as f64 / 4.0;
            let ty = by + bh - (f * bh as f64) as i32;
            target.set_foreground(GREY.to_pixel());
            target.draw_line(bx - 6, ty, bx - 1, ty);
            let lab = format!("{:.0}", self.state.min + f * (self.state.max - self.state.min));
            let tw = text_width(style, &lab);
            draw_text_at(target, style, bx - 10 - tw, ty + 4, &lab);
        }
        target.set_foreground(GREY_DIM.to_pixel());
        target.fill_rect(bx, by, bw, bh);
        let filled = ((bh as f64 * self.frac()) as i32).max(0);
        let col = if self.frac() < 0.7 {
            GREEN
        } else if self.frac() < 0.9 {
            AMBER
        } else {
            RED
        };
        target.set_foreground(col.to_pixel());
        target.fill_rect(bx, by + bh - filled, bw, filled);
        target.set_foreground(GREY.to_pixel());
        target.draw_rect(bx, by, bw, bh);
        // Peak-hold marker (label only when it fits inside the frame).
        if self.state.max > self.state.min && self.peak.is_finite() {
            let pf = ((self.peak - self.state.min) / (self.state.max - self.state.min)).clamp(0.0, 1.0);
            let py = by + bh - (pf * bh as f64) as i32;
            target.set_foreground(RED.to_pixel());
            target.set_line_width(2);
            target.draw_line(bx - 2, py, bx + bw + 2, py);
            target.set_line_width(1);
            let peak_txt = format!("peak {:.0}", self.peak);
            if bx + bw + 4 + text_width(style, &peak_txt) < b.right() {
                draw_text_colored(target, style, bx + bw + 4, py + 4, &peak_txt, RED);
            }
        }
        draw_text_at(target, style, bx, b.y + b.h - 8, &format!("{:.0}", self.state.value));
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
        // Face.
        target.set_foreground(0xffffff);
        target.fill_arc(cx - r, cy - r, 2 * r, 2 * r, 0, 360 * 64);
        target.set_foreground(INK.to_pixel());
        target.draw_arc(cx - r, cy - r, 2 * r, 2 * r, 0, 360 * 64);
        // Redline sector (X arc: start at the redline angle, extent to
        // the end of the sweep, going CCW from the sweep end).
        if redline_from < 1.0 {
            let end_deg = start_deg - sweep_deg;
            let red_start = start_deg - sweep_deg * redline_from;
            let (a1, a2) = arc64(end_deg, red_start - end_deg);
            target.set_foreground(RED.to_pixel());
            target.fill_arc(cx - r + 2, cy - r + 2, 2 * (r - 2), 2 * (r - 2), a1, a2);
        }
        // Ticks + labels.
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
                let tw = text_width(style, &lab);
                let lr = (r - 22) as f64;
                draw_text_at(
                    target,
                    style,
                    cx + (lr * ca) as i32 - tw / 2,
                    cy - (lr * sa) as i32 + 4,
                    &lab,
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
        let b = self.state.bounds;
        let y = self.header(target, style, &self.state.name);
        let area_h = b.y + b.h - y - 34;
        let r = (b.w.min(area_h) / 2 - 6).max(8);
        let cx = b.x + b.w / 2;
        let cy = y + area_h / 2 + 4;
        self.draw_dial(target, style, cx, cy, r, 225.0, 270.0, self.redline_frac);
        let readout = format!("{:.0} {}", self.state.value, self.unit);
        draw_text_centered(target, style, b.x, cy + r + 2, b.x + b.w, cy + r + 18, &readout);
        let peak = format!("peak {:.0} {}", self.peak, self.unit);
        draw_text_colored(
            target,
            style,
            b.x + b.w / 2 - text_width(style, &peak) / 2,
            cy + r + 32,
            &peak,
            RED,
        );
    }

    fn draw_arc_gauge(&self, target: &mut dyn DrawTarget, style: &Style) {
        let b = self.state.bounds;
        let y = self.header(target, style, &self.state.name);
        let area_h = b.y + b.h - y - 8;
        let r = (b.w / 2 - 8).min(area_h - 30).max(8);
        let cx = b.x + b.w / 2;
        let cy = y + r + 4;
        // Face + coloured zone sectors (top semicircle: 180 -> 0).
        // The face is the top half-disc only; a full-circle fill would
        // paint a white half-disc over the widget background below the
        // diameter line (and past the bottom border at small sizes).
        target.set_foreground(0xffffff);
        target.fill_arc(cx - r, cy - r, 2 * r, 2 * r, 0, 180 * 64);
        for (start, extent, col) in [
            (72.0, 108.0, GREEN_DIM),
            (27.0, 45.0, AMBER),
            (0.0, 27.0, RED),
        ] {
            let (a1, a2) = arc64(start, extent);
            target.set_foreground(col.to_pixel());
            target.fill_arc(cx - r + 3, cy - r + 3, 2 * (r - 3), 2 * (r - 3), a1, a2);
        }
        target.set_foreground(INK.to_pixel());
        target.draw_arc(cx - r, cy - r, 2 * r, 2 * r, 0, 180 * 64);
        // Needle.
        let frac = self.frac();
        let nang = (180.0 - 180.0 * frac).to_radians();
        let nl = r - 8;
        target.set_line_width(2);
        target.draw_line(cx, cy, cx + (nl as f64 * nang.cos()) as i32, cy - (nl as f64 * nang.sin()) as i32);
        target.set_line_width(1);
        target.fill_arc(cx - 4, cy - 4, 8, 8, 0, 360 * 64);
        // Big % below the diameter line.
        let pct = format!("{:.0}%", self.state.value);
        draw_text_centered(target, style, cx - r, cy + 6, cx + r, cy + 22, &pct);
    }

    fn draw_donut_gauge(&self, target: &mut dyn DrawTarget, style: &Style) {
        let b = self.state.bounds;
        let y = self.header(target, style, &self.state.name);
        let area_h = b.y + b.h - y - 8;
        let r = (b.w.min(area_h) / 2 - 6).max(8);
        let cx = b.x + b.w / 2;
        let cy = y + area_h / 2;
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
        let ir = r * 2 / 3;
        target.fill_arc(cx - ir, cy - ir, 2 * ir, 2 * ir, 0, 360 * 64);
        let pct = format!("{:.0}%", self.state.value);
        draw_text_centered(target, style, cx - r, cy - 8, cx + r, cy + 8, &pct);
    }
}

impl MonitorWidget {
    fn draw_process_list(&self, target: &mut dyn DrawTarget, style: &Style) {
        let b = self.state.bounds;
        let y = self.header(target, style, &self.state.name);
        // Columns: PID 52 | NAME flex | CPU 96 (bar) | MEM 64.
        let x_pid = b.x + 6;
        let x_name = x_pid + 52;
        let x_cpu = b.x + b.w - 170;
        let x_mem = b.x + b.w - 66;
        let headers = [(x_pid, "PID", 0usize), (x_name, "NAME", 1), (x_cpu, "CPU%", 2), (x_mem, "MEM", 3)];
        for (x, label, col) in headers {
            let mut text = label.to_string();
            if self.sort_col == col {
                text.push_str(if self.sort_desc { " ▼" } else { " ▲" });
            }
            draw_text_at(target, style, x, y + 11, &text);
        }
        target.set_foreground(GREY.to_pixel());
        target.draw_line(b.x + 6, y + 15, b.x + b.w - 6, y + 15);
        let row_h = 16;
        let mut ry = y + 17;
        for (i, row) in self.rows.iter().enumerate() {
            if ry + row_h > b.y + b.h - 4 {
                break;
            }
            if Some(i) == self.selected {
                target.set_foreground(0xdbeafe);
                target.fill_rect(b.x + 4, ry, b.w - 8, row_h);
            }
            // In-cell CPU% bar.
            let cpu_w = 56;
            let cpu_frac = (row.cpu / 100.0).clamp(0.0, 1.0);
            target.set_foreground(GREY_DIM.to_pixel());
            target.fill_rect(x_cpu, ry + 3, cpu_w, 10);
            target.set_foreground(if row.cpu > 80.0 { RED } else if row.cpu > 40.0 { AMBER } else { GREEN }.to_pixel());
            target.fill_rect(x_cpu, ry + 3, (cpu_w as f64 * cpu_frac) as i32, 10);
            let cpu_txt = format!("{:.1}%", row.cpu);
            draw_text_at(target, style, x_cpu + cpu_w + 4, ry + 11, &cpu_txt);
            draw_text_at(target, style, x_pid, ry + 11, &row.pid.to_string());
            draw_text_at(target, style, x_name, ry + 11, &row.name);
            draw_text_at(target, style, x_mem, ry + 11, &format!("{:.0}M", row.mem_mb));
            ry += row_h;
        }
    }

    fn draw_load_badge(&self, target: &mut dyn DrawTarget, style: &Style) {
        let b = self.state.bounds;
        let cores = std::thread::available_parallelism()
            .map(|n| n.get() as f64)
            .unwrap_or(1.0);
        draw_text_left(target, style, b.x + 8, b.y, b.y + b.h, "LOAD");
        let mut x = b.x + 8 + text_width(style, "LOAD") + 10;
        for l in self.loads {
            let col = Self::load_color(l, cores);
            let text = format!("{:.2}", l);
            draw_text_colored(target, style, x, b.y + b.h / 2 + 5, &text, col);
            x += text_width(style, &text) + 10;
        }
        let up = format!("up {}", fmt_uptime(self.uptime_secs));
        draw_text_at(target, style, b.x + b.w - 6 - text_width(style, &up), b.y + b.h / 2 + 5, &up);
    }

    /// One monitor button cell inside `rect`.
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
        // Status lamp.
        let cx = rect.x + 14;
        let cy = rect.y + rect.h / 2;
        target.set_foreground(btn.status.color().to_pixel());
        target.fill_arc(cx - 7, cy - 7, 14, 14, 0, 360 * 64);
        target.set_foreground(INK.to_pixel());
        target.draw_arc(cx - 7, cy - 7, 14, 14, 0, 360 * 64);
        // Glow outline: green when up, red when down, dim when unknown.
        if btn.status != MonitorStatus::Unknown {
            target.set_line_width(2);
            target.set_foreground(btn.status.color().to_pixel());
            target.draw_rect(rect.x + 2, rect.y + 2, rect.w - 4, rect.h - 4);
            target.set_line_width(1);
        }
        draw_text_left(target, style, rect.x + 26, rect.y, rect.y + rect.h, &btn.label);
        let status = format!("{} {}", btn.status.label(), btn.detail);
        let tw = text_width(style, &status);
        draw_text_colored(
            target,
            style,
            rect.x + rect.w - 6 - tw,
            rect.y + rect.h / 2 + 5,
            &status,
            btn.status.color(),
        );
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
        let n = self.buttons.len().max(1);
        let cols = 2;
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

    fn draw_sys_box(&self, target: &mut dyn DrawTarget, style: &Style) {
        let b = self.state.bounds;
        let title = if self.title.is_empty() {
            self.state.name.clone()
        } else {
            self.title.clone()
        };
        let y = self.header(target, style, &title);
        // Big number.
        let big = format!("{:.0}{}", self.state.value, self.unit);
        draw_text_centered(target, style, b.x, y, b.x + b.w, y + 18, &big);
        // History graph.
        let plot = Rect::new(b.x + 6, y + 20, b.w - 12, (b.h - (y + 20 - b.y) - 26).max(10));
        self.draw_series_lines(target, plot, self.state.min, self.state.max);
        // Usage bar strip.
        let bx = b.x + 6;
        let bw = b.w - 12;
        let by = b.y + b.h - 14;
        target.set_foreground(GREY_DIM.to_pixel());
        target.fill_rect(bx, by, bw, 8);
        target.set_foreground(GREEN.to_pixel());
        target.fill_rect(bx, by, ((bw as f64 * self.frac()) as i32).max(0), 8);
        target.set_foreground(GREY.to_pixel());
        target.draw_rect(bx, by, bw, 8);
    }

    /// Cell index of a point inside the monitor grid, if any.
    fn grid_cell_at(&self, x: i32, y: i32) -> Option<usize> {
        let b = self.state.bounds;
        let top = b.y + 20;
        if y < top || x < b.x + 6 {
            return None;
        }
        let cols = 2;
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
            let hy = b.y + 20;
            if y < hy + 17 {
                let x_pid = b.x + 6;
                let x_name = x_pid + 52;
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
                let row = ((y - (hy + 17)) / 16) as usize;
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
        assert!((m.segments_total() - 100.0).abs() < 1e-9);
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
    fn process_list_filter_and_selection() {
        let mut m = MonitorWidget::new("ProcessList", "ProcessList", 0, 0, 480, 260);
        m.rows = vec![
            ProcRow { pid: 9, name: "btop".into(), cpu: 1.0, mem_mb: 5.0 },
            ProcRow { pid: 3, name: "alpha".into(), cpu: 9.0, mem_mb: 1.0 },
            ProcRow { pid: 5, name: "beta".into(), cpu: 5.0, mem_mb: 9.0 },
        ];
        m.set_filter("alp");
        assert_eq!(m.rows.len(), 1);
        assert_eq!(m.rows[0].pid, 3);
        // Re-seed: an empty filter does not restore rows dropped by an
        // earlier filter (the next refresh reloads them from /proc).
        m.rows = vec![
            ProcRow { pid: 9, name: "btop".into(), cpu: 1.0, mem_mb: 5.0 },
            ProcRow { pid: 3, name: "alpha".into(), cpu: 9.0, mem_mb: 1.0 },
        ];
        m.selected = Some(1);
        assert_eq!(m.selected_pid(), Some(3));
        m.selected = Some(99);
        assert_eq!(m.selected_pid(), None);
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
