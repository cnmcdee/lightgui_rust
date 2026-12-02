// GdbSession — drives `gdb -q -i=mi2` over pipes with the hand-written
// MI parser in mi.rs. Direct port of src/debugger.cpp / debugger.h.
//
// Rust shape: std::process::Command spawns gdb with piped stdin/stdout/
// stderr; a dedicated reader thread polls both output fds (libc::poll),
// splits lines, and feeds handle_line() under a Mutex; synchronous
// commands wait on a Condvar for their token's ^done/^error reply.
// Target stdout/stderr arrive as bare lines on gdb's stdout in MI mode
// and are treated as target output, exactly as in the C++ version.

use std::collections::HashMap;
use std::io::Write;
use std::os::unix::io::AsRawFd;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::mi::{mi_parse_fields, mi_unescape, MiValue};
use crate::types::{
    bp_kind_from_name, bp_kind_name, bps_escape, bps_split, bps_unescape, ensure_parent_dir,
    home_dir, logpoint_to_printf, mi_quote, parse_breakpoint_location, trim_s, BpKind, Breakpoint,
    DbgState, DebuggerSettings, StackFrame, StopInfo, Variable,
};

const POLLIN: i16 = 0x1;
const POLLHUP: i16 = 0x10;
const POLLERR: i16 = 0x8;

struct Inner {
    settings: DebuggerSettings,
    stop_seq: u64,
    line_seq: u64,
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    stdout: Option<ChildStdout>,
    stderr: Option<std::process::ChildStderr>,
    next_token: i32,
    state: DbgState,
    executable: String,
    args: String,
    target_output: String,
    gdb_log: String,
    last_error: String,
    last_stop: StopInfo,
    bps: Vec<Breakpoint>,
    watch_exprs: Vec<String>,
    watches: Vec<Variable>,
    locals: Vec<Variable>,
    frames: Vec<StackFrame>,
    pending_results: HashMap<i32, (bool, MiValue)>,
    pending_error: String,
    inferior_pid: i32,
    reader_done: bool,
}

impl Inner {
    fn new(settings: DebuggerSettings) -> Self {
        Inner {
            settings,
            stop_seq: 0,
            line_seq: 0,
            child: None,
            stdin: None,
            stdout: None,
            stderr: None,
            next_token: 1,
            state: DbgState::Idle,
            executable: String::new(),
            args: String::new(),
            target_output: String::new(),
            gdb_log: String::new(),
            last_error: String::new(),
            last_stop: StopInfo::new(),
            bps: Vec::new(),
            watch_exprs: Vec::new(),
            watches: Vec::new(),
            locals: Vec::new(),
            frames: Vec::new(),
            pending_results: HashMap::new(),
            pending_error: String::new(),
            inferior_pid: -1,
            reader_done: false,
        }
    }

    /// Non-blocking try_wait on the gdb child. Caller must hold the lock.
    fn is_alive_locked(&mut self) -> bool {
        match self.child.as_mut() {
            Some(c) => matches!(c.try_wait(), Ok(None)),
            None => false,
        }
    }
}

struct Shared {
    inner: Mutex<Inner>,
    cond: Condvar,
}

impl Shared {
    fn handle_line(&self, line: &str) {
        if line.is_empty() || line == "(gdb)" {
            return;
        }
        let mut g = self.inner.lock().unwrap();
        let c0 = line.as_bytes()[0] as char;
        // Result record: [token]^done/^error/^running/^exit[,fields]
        if c0 == '^' || c0.is_ascii_digit() {
            if let Some(caret) = line.find('^') {
                let token: i32 = if caret > 0 {
                    line[..caret].parse().unwrap_or(0)
                } else {
                    0
                };
                let rest = &line[caret + 1..];
                let (kind, fields) = match rest.find(',') {
                    Some(comma) => (&rest[..comma], mi_parse_fields(&rest[comma + 1..])),
                    None => (rest, MiValue::default()),
                };
                if matches!(kind, "done" | "error" | "running" | "exit") {
                    if token > 0 {
                        g.pending_results
                            .insert(token, (kind != "error", fields.clone()));
                        if kind == "error" {
                            g.pending_error = fields
                                .get("msg")
                                .map(|m| m.str_.clone())
                                .unwrap_or_else(|| "gdb error".to_string());
                        }
                    }
                    if kind == "running" {
                        g.state = DbgState::Running;
                    }
                    if kind == "exit" {
                        g.state = DbgState::Exited;
                    }
                    g.line_seq += 1;
                    self.cond.notify_all();
                    return;
                }
            }
        }
        if c0 == '*' {
            // Async exec record: *stopped / *running
            let comma = line.find(',');
            let kind = match comma {
                Some(c) => &line[1..c],
                None => &line[1..],
            };
            let fields = match comma {
                Some(c) => mi_parse_fields(&line[c + 1..]),
                None => MiValue::default(),
            };
            if kind == "stopped" {
                g.stop_seq += 1;
                let mut si = StopInfo::new();
                si.reason = fields.get_str("reason").to_string();
                si.breakpoint_id = fields.get_str_or("bkptno", "0").parse().unwrap_or(0);
                if let Some(fr) = fields.get("frame") {
                    si.frame.function = fr.get_str("func").to_string();
                    si.frame.file = fr.get_str("fullname").to_string();
                    if si.frame.file.is_empty() {
                        si.frame.file = fr.get_str("file").to_string();
                    }
                    si.frame.line = fr.get_str_or("line", "0").parse().unwrap_or(0);
                    si.frame.address = fr.get_str("addr").to_string();
                    si.frame.level = fr.get_str_or("level", "0").parse().unwrap_or(0);
                }
                if matches!(
                    si.reason.as_str(),
                    "exited-normally" | "exited" | "exited-signalled"
                ) {
                    si.exited = true;
                    si.exit_code = fields.get_str_or("exit-code", "0").parse().unwrap_or(0);
                    if si.reason == "exited-signalled" {
                        si.exit_code = -1;
                    }
                    g.state = DbgState::Exited;
                } else {
                    g.state = DbgState::Stopped;
                }
                if si.breakpoint_id > 0 {
                    for b in g.bps.iter_mut() {
                        if b.id == si.breakpoint_id {
                            b.hits += 1;
                        }
                    }
                }
                g.last_stop = si;
            } else if kind == "running" {
                g.state = DbgState::Running;
            }
            g.line_seq += 1;
            self.cond.notify_all();
            return;
        }
        if c0 == '=' {
            // Notify records (thread/breakpoint/library). Track the
            // inferior pid from =thread-group-started so kill_target()
            // can SIGKILL it directly: gdb 13's MI has no -exec-kill.
            if let Some(rest) = line.strip_prefix("=thread-group-started,") {
                let f = mi_parse_fields(rest);
                g.inferior_pid = f.get_str_or("pid", "0").parse().unwrap_or(0);
            } else if line.starts_with("=thread-group-exited,") {
                g.inferior_pid = -1;
            }
            g.line_seq += 1;
            self.cond.notify_all();
            return;
        }
        if c0 == '~' || c0 == '&' {
            // Console / log stream: "~\"...\"" — decode the quoted body.
            if let (Some(q1), Some(q2)) = (line.find('"'), line.rfind('"')) {
                if q2 > q1 {
                    let body = mi_unescape(&line[q1 + 1..q2]);
                    g.gdb_log.push_str(&body);
                }
            }
            g.line_seq += 1;
            self.cond.notify_all();
            return;
        }
        if c0 == '@' {
            if let (Some(q1), Some(q2)) = (line.find('"'), line.rfind('"')) {
                if q2 > q1 {
                    let body = mi_unescape(&line[q1 + 1..q2]);
                    g.target_output.push_str(&body);
                }
            }
            g.line_seq += 1;
            self.cond.notify_all();
            return;
        }
        // Anything else is the inferior's own stdout/stderr, forwarded
        // raw by gdb in MI mode (plain "i=0 x=1 ..." lines).
        g.target_output.push_str(line);
        g.target_output.push('\n');
        g.line_seq += 1;
        self.cond.notify_all();
    }

    fn set_error(&self) {
        let mut g = self.inner.lock().unwrap();
        g.state = DbgState::Error;
        g.reader_done = true;
        self.cond.notify_all();
    }
}

pub struct GdbSession {
    shared: Arc<Shared>,
}

impl Default for GdbSession {
    fn default() -> Self {
        Self::new(DebuggerSettings::default())
    }
}

impl GdbSession {
    pub fn new(settings: DebuggerSettings) -> Self {
        GdbSession {
            shared: Arc::new(Shared {
                inner: Mutex::new(Inner::new(settings)),
                cond: Condvar::new(),
            }),
        }
    }

    pub fn settings(&self) -> DebuggerSettings {
        self.shared.inner.lock().unwrap().settings.clone()
    }

    pub fn set_settings(&mut self, s: DebuggerSettings) {
        self.shared.inner.lock().unwrap().settings = s;
    }

    pub fn is_alive(&self) -> bool {
        self.shared.inner.lock().unwrap().is_alive_locked()
    }

    pub fn target_running(&self) -> bool {
        self.shared.inner.lock().unwrap().state == DbgState::Running
    }

    pub fn state(&self) -> DbgState {
        self.shared.inner.lock().unwrap().state
    }

    pub fn executable(&self) -> String {
        self.shared.inner.lock().unwrap().executable.clone()
    }

    pub fn exit_code(&self) -> i32 {
        self.shared.inner.lock().unwrap().last_stop.exit_code
    }

    pub fn last_stop(&self) -> StopInfo {
        self.shared.inner.lock().unwrap().last_stop.clone()
    }

    pub fn stop_seq(&self) -> u64 {
        self.shared.inner.lock().unwrap().stop_seq
    }

    pub fn breakpoints(&self) -> Vec<Breakpoint> {
        self.shared.inner.lock().unwrap().bps.clone()
    }

    pub fn watches(&self) -> Vec<Variable> {
        self.shared.inner.lock().unwrap().watches.clone()
    }

    pub fn locals(&self) -> Vec<Variable> {
        self.shared.inner.lock().unwrap().locals.clone()
    }

    pub fn frames(&self) -> Vec<StackFrame> {
        self.shared.inner.lock().unwrap().frames.clone()
    }

    pub fn target_output(&self) -> String {
        self.shared.inner.lock().unwrap().target_output.clone()
    }

    pub fn gdb_log(&self) -> String {
        self.shared.inner.lock().unwrap().gdb_log.clone()
    }

    pub fn last_error(&self) -> String {
        self.shared.inner.lock().unwrap().last_error.clone()
    }

    pub fn clear_output(&mut self) {
        let mut g = self.shared.inner.lock().unwrap();
        g.target_output.clear();
        g.gdb_log.clear();
    }

    /// ~/.config/lightgui/debugger_bps.conf
    pub fn default_bps_path() -> String {
        format!("{}/.config/lightgui/debugger_bps.conf", home_dir())
    }

    // ------------------------------------------------------------ internals

    fn send_raw(&self, text: &str) -> bool {
        let mut g = self.shared.inner.lock().unwrap();
        match g.stdin.as_mut() {
            Some(stdin) => stdin.write_all(text.as_bytes()).is_ok(),
            None => false,
        }
    }

    /// Wait until a line arrives (or the deadline passes). Used for the
    /// initial drain and the kill_target settle waits.
    fn pump(&self, timeout_ms: i64) -> bool {
        let deadline = Instant::now() + Duration::from_millis(timeout_ms.max(0) as u64);
        let mut g = self.shared.inner.lock().unwrap();
        let start_seq = g.line_seq;
        loop {
            if g.line_seq != start_seq {
                return true;
            }
            let now = Instant::now();
            if now >= deadline {
                return false;
            }
            let remain = deadline - now;
            let (ng, _t) = self
                .shared
                .cond
                .wait_timeout(g, std::cmp::min(remain, Duration::from_millis(100)))
                .unwrap();
            g = ng;
        }
    }

    fn wait_result(&self, token: i32, timeout_ms: i64) -> Result<MiValue, String> {
        let timeout = if timeout_ms < 0 {
            self.shared.inner.lock().unwrap().settings.cmd_timeout_ms
        } else {
            timeout_ms
        };
        let deadline = Instant::now() + Duration::from_millis(timeout.max(0) as u64);
        let mut g = self.shared.inner.lock().unwrap();
        loop {
            if let Some((ok, result)) = g.pending_results.remove(&token) {
                if !ok {
                    let err = if g.pending_error.is_empty() {
                        "gdb reported an error".to_string()
                    } else {
                        g.pending_error.clone()
                    };
                    g.last_error = err.clone();
                    return Err(err);
                }
                return Ok(result);
            }
            if !g.is_alive_locked() {
                let err = "gdb process died".to_string();
                g.last_error = err.clone();
                return Err(err);
            }
            let now = Instant::now();
            if now >= deadline {
                let err = "timed out waiting for gdb reply".to_string();
                g.last_error = err.clone();
                return Err(err);
            }
            let (ng, _t) = self
                .shared
                .cond
                .wait_timeout(g, Duration::from_millis(100))
                .unwrap();
            g = ng;
        }
    }

    /// Send one MI command, wait for its ^done/^error. Public so the
    /// GUI/tests can run extra MI commands.
    pub fn command(&mut self, mi_cmd: &str, timeout_ms: i64) -> Result<MiValue, String> {
        {
            let g = self.shared.inner.lock().unwrap();
            if g.child.is_none() {
                return Err("gdb is not running".to_string());
            }
        }
        let token = {
            let mut g = self.shared.inner.lock().unwrap();
            let t = g.next_token;
            g.next_token += 1;
            g.pending_results.remove(&t);
            t
        };
        let line = format!("{}{}\n", token, mi_cmd);
        if !self.send_raw(&line) {
            return Err("failed to write to gdb".to_string());
        }
        self.wait_result(token, timeout_ms)
    }

    fn spawn_gdb(&mut self) -> Result<(), String> {
        {
            let g = self.shared.inner.lock().unwrap();
            if g.child.is_some() {
                return Ok(());
            }
        }
        let gdb_path = self.settings().gdb_path;
        // access(X_OK) check, as in the C++ version.
        let cpath = std::ffi::CString::new(gdb_path.clone()).unwrap();
        let accessible = unsafe { libc::access(cpath.as_ptr(), libc::X_OK) } == 0;
        if !accessible {
            let mut g = self.shared.inner.lock().unwrap();
            g.state = DbgState::Error;
            return Err(format!("gdb not executable: {}", gdb_path));
        }
        let mut child = Command::new(&gdb_path)
            .args(["-q", "-i=mi2"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("failed to spawn gdb: {}", e))?;
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let stderr = child.stderr.take().unwrap();
        // Non-blocking reads so the reader thread can poll.
        for f in [stdout.as_raw_fd(), stderr.as_raw_fd()] {
            unsafe {
                let flags = libc::fcntl(f, libc::F_GETFL, 0);
                libc::fcntl(f, libc::F_SETFL, flags | libc::O_NONBLOCK);
            }
        }
        let out_fd = stdout.as_raw_fd();
        let err_fd = stderr.as_raw_fd();
        {
            let mut g = self.shared.inner.lock().unwrap();
            g.stdin = Some(stdin);
            g.stdout = Some(stdout);
            g.stderr = Some(stderr);
            g.child = Some(child);
            g.state = DbgState::Starting;
        }
        // Reader thread: poll both fds, split lines, feed handle_line.
        let shared = Arc::clone(&self.shared);
        std::thread::spawn(move || {
            reader_loop(shared, out_fd, err_fd);
        });
        // Wait for the initial "(gdb)" prompt / thread-group-added notice.
        self.pump(2000);
        if !self.is_alive() {
            let mut g = self.shared.inner.lock().unwrap();
            g.state = DbgState::Error;
            return Err("gdb exited immediately".to_string());
        }
        // Async mode: without it gdb runs synchronously and never reads
        // a new MI command while the inferior runs, so -exec-interrupt
        // sits unread in gdb's stdin until the target stops or exits
        // on its own — Stop then times out on anything that keeps
        // running (a GUI app in gtk_main, a busy loop). With mi-async
        // on, gdb answers -exec-interrupt with ^done + *stopped at
        // once. Best effort: old gdb without mi-async keeps working
        // through interrupt()'s direct-signal fallbacks.
        let _ = self.command("-gdb-set mi-async on", 2000);
        if self.settings().pretty_print {
            let _ = self.command("-enable-pretty-printing", 2000);
        }
        Ok(())
    }

    pub fn shutdown(&mut self) {
        // Send -gdb-exit, give gdb a moment, then SIGKILL it if it
        // lingers (C++ kills at 0.5s, gives up waiting at 1s).
        {
            let mut g = self.shared.inner.lock().unwrap();
            if let Some(stdin) = g.stdin.as_mut() {
                let _ = stdin.write_all(b"-gdb-exit\n");
                let _ = stdin.flush();
            }
        }
        let start = Instant::now();
        let mut killed = false;
        loop {
            let exited = {
                let mut g = self.shared.inner.lock().unwrap();
                match g.child.as_mut() {
                    Some(c) => matches!(c.try_wait(), Ok(Some(_))),
                    None => true,
                }
            };
            if exited {
                break;
            }
            let elapsed = start.elapsed();
            if !killed && elapsed >= Duration::from_millis(500) {
                let mut g = self.shared.inner.lock().unwrap();
                if let Some(c) = g.child.as_mut() {
                    let _ = c.kill();
                }
                killed = true;
            }
            if elapsed >= Duration::from_secs(1) {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let mut g = self.shared.inner.lock().unwrap();
        if let Some(c) = g.child.as_mut() {
            let _ = c.try_wait();
        }
        g.stdin = None;
        g.stdout = None;
        g.stderr = None;
        g.child = None;
        g.state = DbgState::Idle;
        g.bps.clear();
    }

    pub fn start_gdb_only(&mut self) -> Result<(), String> {
        if self.shared.inner.lock().unwrap().child.is_some() {
            return Ok(());
        }
        self.spawn_gdb()
    }

    pub fn load_executable(&mut self, executable: &str) -> Result<(), String> {
        let cpath = std::ffi::CString::new(executable).unwrap();
        if unsafe { libc::access(cpath.as_ptr(), libc::X_OK) } != 0 {
            return Err(format!("target not executable: {}", executable));
        }
        self.start_gdb_only()?;
        let cmd = format!("-file-exec-and-symbols \"{}\"", executable);
        self.command(&cmd, -1)?;
        self.shared.inner.lock().unwrap().executable = executable.to_string();
        Ok(())
    }

    pub fn start(&mut self, executable: &str, args: &str) -> Result<(), String> {
        self.load_executable(executable)?;
        {
            let mut g = self.shared.inner.lock().unwrap();
            g.args = args.to_string();
        }
        if !args.is_empty() {
            self.command(&format!("-exec-arguments {}", args), -1)?;
        }
        // Re-apply saved breakpoints (restart keeps them), with their
        // full handler options. Best effort: a stale location must not
        // abort the run. Temporary breakpoints (break-on-main) are
        // skipped: they are re-created below when the setting is on,
        // and must not accumulate.
        let old: Vec<Breakpoint> = {
            let mut g = self.shared.inner.lock().unwrap();
            let old = g.bps.clone();
            g.bps.clear();
            old
        };
        for b in old {
            if b.temporary {
                continue;
            }
            let _ = self.add_breakpoint_opts(&b.location, &b);
        }
        if self.settings().break_on_main || self.settings().stop_on_entry {
            // The break-on-main breakpoint is temporary: it lives only
            // for this run and is never persisted (see
            // save_breakpoints), so a fresh session cannot show a
            // duplicate `main` row for it. Do not add a second one
            // when a `main` breakpoint is already there (e.g. loaded
            // from an older bps file, or added by hand).
            let have_main = self
                .shared
                .inner
                .lock()
                .unwrap()
                .bps
                .iter()
                .any(|b| b.location == "main" || b.function == "main");
            if !have_main {
                if let Ok(bp) = self.add_breakpoint("main") {
                    let mut g = self.shared.inner.lock().unwrap();
                    for b in g.bps.iter_mut() {
                        if b.id == bp.id {
                            b.temporary = true;
                        }
                    }
                }
            }
            // best effort; main may not exist
        }
        self.run()
    }

    fn issue_exec(&mut self, mi_cmd: &str) -> Result<(), String> {
        // A stop event for this very command can arrive while command()
        // is still draining the ^running reply (e.g. a breakpoint on the
        // first line, or a one-line step). Only move to Running when no
        // new stop arrived.
        let gen = self.stop_seq();
        self.command(mi_cmd, -1)?;
        let mut g = self.shared.inner.lock().unwrap();
        if g.stop_seq == gen {
            g.state = DbgState::Running;
        }
        Ok(())
    }

    pub fn run(&mut self) -> Result<(), String> {
        let (has_child, exe_empty) = {
            let g = self.shared.inner.lock().unwrap();
            (g.child.is_some(), g.executable.is_empty())
        };
        if !has_child || exe_empty {
            return Err("no target loaded".to_string());
        }
        self.issue_exec("-exec-run")
    }

    pub fn cont(&mut self) -> Result<(), String> {
        self.issue_exec("-exec-continue")
    }

    pub fn step_over(&mut self) -> Result<(), String> {
        self.issue_exec("-exec-next")
    }

    pub fn step_into(&mut self) -> Result<(), String> {
        self.issue_exec("-exec-step")
    }

    pub fn step_out(&mut self) -> Result<(), String> {
        // In the outermost frame (main) gdb rejects -exec-finish with
        // `"finish" not meaningful in the outermost frame.` — the C
        // bug (c) modal. There is no caller to return to, so run on
        // like Continue (which still stops at breakpoints) instead of
        // failing; other errors propagate unchanged.
        match self.issue_exec("-exec-finish") {
            Ok(()) => Ok(()),
            Err(e) if e.contains("not meaningful in the outermost frame") => {
                self.issue_exec("-exec-continue")
            }
            Err(e) => Err(e),
        }
    }

    pub fn kill_target(&mut self) -> Result<(), String> {
        let inferior_pid = self.shared.inner.lock().unwrap().inferior_pid;
        if inferior_pid > 0 {
            // gdb 13 MI has no -exec-kill: SIGKILL the inferior directly.
            let rc = unsafe { libc::kill(inferior_pid, libc::SIGKILL) };
            if rc != 0 {
                let e = std::io::Error::last_os_error();
                if e.raw_os_error() != Some(libc::ESRCH) {
                    return Err("failed to kill target process".to_string());
                }
            }
            self.pump(500);
            if self.state() == DbgState::Running {
                self.pump(500);
            }
            // A stopped inferior killed from outside leaves gdb
            // holding a dead thread: it never reports the exit, and
            // -file-exec-and-symbols then fails with "Couldn't get
            // registers: No such process." Tell gdb to drop the
            // inferior via the console `kill` command so a later
            // load can proceed (best effort; the inferior is dead
            // either way). Without this, restart_or_start() cannot
            // switch targets after a same-target restart.
            if self.state() == DbgState::Stopped {
                let _ = self.command("-interpreter-exec console \"kill\"", 2000);
                self.pump(500);
            }
            return Ok(());
        }
        // No inferior pid known: fall back to interrupting, then the
        // console "kill" command.
        self.command("-exec-interrupt", -1)?;
        self.pump(300);
        self.command("-interpreter-exec console \"kill\"", -1)?;
        self.pump(500);
        Ok(())
    }

    pub fn interrupt(&mut self) -> Result<(), String> {
        // Stop a running target (the Stop action). A bare
        // -exec-interrupt times out on anything that keeps running —
        // gdb in synchronous mode never reads the command while the
        // inferior runs — so this falls back the way the C version
        // does: MI interrupt, then SIGINT straight to the inferior
        // pid, then SIGSTOP, which cannot be blocked or ignored.
        // (mi-async, enabled in spawn_gdb, makes stage 1 answer at
        // once on modern gdb; the fallbacks cover old gdb and
        // stubborn targets.) C bug (d): Stop must never time out on
        // a GUI app sitting in gtk_main.
        if self.state() == DbgState::Stopped {
            return Ok(());
        }
        if self.state() != DbgState::Running {
            return Err("target is not running".to_string());
        }
        // 1. The MI interrupt. Works when gdb runs in async mode.
        if self.command("-exec-interrupt", 2000).is_ok()
            && self.wait_for_stop(2000)
        {
            return Ok(());
        }
        self.pump(100);
        if self.state() == DbgState::Stopped {
            return Ok(());
        }
        let inferior_pid = self.shared.inner.lock().unwrap().inferior_pid;
        // 2. SIGINT straight to the inferior pid. gdb is blocked in
        // waitpid while the target runs, so the signal wakes it up
        // and gdb reports the stop even in synchronous mode.
        if inferior_pid > 0 {
            unsafe { libc::kill(inferior_pid, libc::SIGINT) };
            if self.wait_for_stop(2000) {
                return Ok(());
            }
        }
        // 3. SIGSTOP cannot be blocked or ignored: gdb reports the stop.
        if inferior_pid > 0 {
            unsafe { libc::kill(inferior_pid, libc::SIGSTOP) };
            if self.wait_for_stop(2000) {
                return Ok(());
            }
        }
        Err("could not interrupt the target (still running); use Restart \
             to kill it"
            .to_string())
    }

    pub fn restart(&mut self) -> Result<(), String> {
        if self.state() == DbgState::Running {
            self.kill_target()?;
            self.pump(300);
        }
        self.shared.inner.lock().unwrap().last_stop = StopInfo::new();
        self.run()
    }

    /// Run from Stopped/Exited, honouring the Target field: when the
    /// executable/args match the loaded target this is a plain
    /// restart, otherwise the new target is loaded and run (C bug
    /// (e): Run silently re-ran the old program after the Target
    /// entry changed, with no UI path to switch targets without
    /// restarting LightGUI). The future debugger UI calls this for
    /// its Run button instead of run().
    pub fn restart_or_start(
        &mut self,
        executable: &str,
        args: &str,
    ) -> Result<(), String> {
        let (cur_exe, cur_args) = {
            let g = self.shared.inner.lock().unwrap();
            (g.executable.clone(), g.args.clone())
        };
        if (self.state() == DbgState::Stopped || self.state() == DbgState::Exited)
            && executable == cur_exe
            && args == cur_args
        {
            return self.restart();
        }
        // Different target (or a fresh session): kill a stopped
        // inferior first so -file-exec-and-symbols does not have to
        // displace a live one, then load and run the new executable.
        if self.state() == DbgState::Stopped || self.state() == DbgState::Running {
            self.kill_target()?;
            self.pump(300);
        }
        self.start(executable, args)
    }

    pub fn poll_events(&mut self) {
        if self.shared.inner.lock().unwrap().child.is_some() {
            self.pump(20);
        }
    }

    pub fn wait_for_stop(&mut self, timeout_ms: i64) -> bool {
        let timeout = if timeout_ms < 0 {
            self.shared.inner.lock().unwrap().settings.stop_timeout_ms
        } else {
            timeout_ms
        };
        let deadline = Instant::now() + Duration::from_millis(timeout.max(0) as u64);
        let mut g = self.shared.inner.lock().unwrap();
        loop {
            if g.state == DbgState::Stopped || g.state == DbgState::Exited {
                return true;
            }
            if g.state == DbgState::Error {
                return false;
            }
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            let (ng, _t) = self
                .shared
                .cond
                .wait_timeout(g, Duration::from_millis(100))
                .unwrap();
            g = ng;
        }
        g.state == DbgState::Stopped || g.state == DbgState::Exited
    }

    // ------------------------------------------------------------ breakpoints

    pub fn stage_breakpoint(&mut self, location: &str) -> bool {
        self.stage_breakpoint_opts(location, &Breakpoint::default())
    }

    pub fn stage_breakpoint_opts(&mut self, location: &str, opts: &Breakpoint) -> bool {
        let mut file = String::new();
        let mut line = 0;
        let mut func = String::new();
        if !parse_breakpoint_location(location, &mut file, &mut line, &mut func) {
            return false;
        }
        let mut b = opts.clone();
        b.location = location.to_string();
        b.file = file;
        b.line = line;
        b.function = func;
        b.id = 0; // not in gdb yet
                  // A condition without an explicit kind is a conditional breakpoint.
        if b.kind == BpKind::Plain && !b.condition.is_empty() {
            b.kind = BpKind::Conditional;
        }
        let mut g = self.shared.inner.lock().unwrap();
        for old in g.bps.iter_mut() {
            if old.location != location {
                continue;
            }
            if old.id == 0 {
                *old = b; // re-stage: replace the staged entry's options
                return true;
            }
            return true; // live breakpoint at this location: leave it alone
        }
        g.bps.push(b);
        true
    }

    fn apply_bp_options(&mut self, id: i32, opts: &Breakpoint) -> Result<(), String> {
        if !opts.condition.is_empty() {
            self.command(
                &format!("-break-condition {} {}", id, mi_quote(&opts.condition)),
                -1,
            )?;
        }
        if opts.ignore_count > 0 {
            self.command(&format!("-break-after {} {}", id, opts.ignore_count), -1)?;
        }
        Ok(())
    }

    pub fn add_breakpoint(&mut self, location: &str) -> Result<Breakpoint, String> {
        self.add_breakpoint_opts(location, &Breakpoint::default())
    }

    #[allow(clippy::field_reassign_with_default)]
    pub fn add_breakpoint_opts(
        &mut self,
        location: &str,
        opts: &Breakpoint,
    ) -> Result<Breakpoint, String> {
        let mut file = String::new();
        let mut line = 0;
        let mut func = String::new();
        if !parse_breakpoint_location(location, &mut file, &mut line, &mut func) {
            return Err(format!(
                "not a breakpoint location (need file:line or function): {}",
                location
            ));
        }
        let mut want = opts.clone();
        want.location = location.to_string();
        if want.kind == BpKind::Plain && !want.condition.is_empty() {
            want.kind = BpKind::Conditional;
        }
        if want.kind == BpKind::Conditional && trim_s(&want.condition).is_empty() {
            return Err("conditional breakpoint needs a condition".to_string());
        }
        if want.kind == BpKind::Logpoint && trim_s(&want.log_message).is_empty() {
            return Err("logpoint needs a log message".to_string());
        }
        if want.ignore_count < 0 {
            want.ignore_count = 0;
        }

        if want.kind == BpKind::Logpoint {
            // Logpoint = gdb dprintf via the console interpreter. The
            // ^done reply carries no breakpoint number, so find the new
            // dprintf entry with a re-list.
            let mut fmt = String::new();
            let mut args = Vec::new();
            if !logpoint_to_printf(&want.log_message, &mut fmt, &mut args) {
                return Err(format!(
                    "bad log message template (unbalanced {{braces}} or empty {{}}) : {}",
                    want.log_message
                ));
            }
            let mut console_cmd = format!("dprintf {},\"{}\"", location, fmt);
            for a in &args {
                console_cmd.push_str(", ");
                console_cmd.push_str(a);
            }
            let before: Vec<i32> = self
                .shared
                .inner
                .lock()
                .unwrap()
                .bps
                .iter()
                .map(|b| b.id)
                .collect();
            self.command(
                &format!("-interpreter-exec console {}", mi_quote(&console_cmd)),
                -1,
            )?;
            self.refresh_breakpoints()?;
            let found: Option<Breakpoint> = {
                let g = self.shared.inner.lock().unwrap();
                let mut best: Option<Breakpoint> = None;
                for cand in g.bps.iter() {
                    if cand.kind != BpKind::Logpoint {
                        continue;
                    }
                    if before.contains(&cand.id) {
                        continue;
                    }
                    if best.as_ref().map(|b| cand.id > b.id).unwrap_or(true) {
                        best = Some(cand.clone());
                    }
                }
                best
            };
            let mut found = match found {
                Some(f) => f,
                None => return Err("logpoint was created but gdb did not list it".to_string()),
            };
            // Condition / ignore count also apply to dprintf breakpoints.
            if let Err(e) = self.apply_bp_options(found.id, &want) {
                let _ = self.remove_breakpoint(found.id);
                return Err(e);
            }
            found.condition = want.condition.clone();
            found.ignore_count = want.ignore_count;
            found.log_message = want.log_message.clone();
            found.group = want.group.clone();
            if !want.enabled {
                let _ = self.enable_breakpoint(found.id, false);
                found.enabled = false;
            }
            {
                let mut g = self.shared.inner.lock().unwrap();
                for old in g.bps.iter_mut() {
                    if old.id == found.id {
                        *old = found.clone();
                    }
                }
            }
            return Ok(found);
        }

        let r = self.command(&format!("-break-insert {}", location), -1)?;
        let mut b = Breakpoint::default();
        b.location = location.to_string();
        b.enabled = true;
        if let Some(bk) = r.get("bkpt") {
            b.id = bk.get_str_or("number", "0").parse().unwrap_or(0);
            b.file = bk.get_str("fullname").to_string();
            if b.file.is_empty() {
                b.file = bk.get_str("file").to_string();
            }
            b.line = bk.get_str_or("line", "0").parse().unwrap_or(0);
            b.function = bk.get_str("func").to_string();
            // Multi-location breakpoints report number "1" with
            // sub-entries; keep the parent id, file/line from the first
            // sub-entry if needed.
            if b.line == 0 && !bk.list.is_empty() {
                let first = &bk.list[0];
                b.line = first.get_str_or("line", "0").parse().unwrap_or(0);
                b.file = first.get_str("fullname").to_string();
                b.function = first.get_str("func").to_string();
            }
        }
        if b.id <= 0 {
            return Err("gdb did not return a breakpoint number".to_string());
        }
        b.kind = want.kind;
        b.condition = want.condition.clone();
        b.ignore_count = want.ignore_count;
        b.log_message = want.log_message.clone();
        b.group = want.group.clone();
        {
            let mut g = self.shared.inner.lock().unwrap();
            let mut replaced = false;
            for old in g.bps.iter_mut() {
                if old.id == b.id {
                    // A re-insert keeps the entry's temporary flag: a
                    // break-on-main breakpoint stays temporary even
                    // when re-applied.
                    b.temporary = old.temporary;
                    *old = b.clone();
                    replaced = true;
                }
            }
            if !replaced {
                g.bps.push(b.clone());
            }
        }
        // gdb validates the condition here (unknown variable -> ^error);
        // roll the breakpoint back so a bad condition leaves nothing.
        if let Err(e) = self.apply_bp_options(b.id, &want) {
            let _ = self.remove_breakpoint(b.id);
            return Err(e);
        }
        if !want.enabled {
            let _ = self.enable_breakpoint(b.id, false);
            b.enabled = false;
            let mut g = self.shared.inner.lock().unwrap();
            for old in g.bps.iter_mut() {
                if old.id == b.id {
                    old.enabled = false;
                }
            }
        }
        Ok(b)
    }

    pub fn update_breakpoint(&mut self, id: i32, opts: &Breakpoint) -> Result<Breakpoint, String> {
        let cur: Option<Breakpoint> = self
            .shared
            .inner
            .lock()
            .unwrap()
            .bps
            .iter()
            .find(|b| b.id == id)
            .cloned();
        let cur = match cur {
            Some(c) => c,
            None => {
                // Staged entry (id 0): match by location, update in place.
                let staged: Option<Breakpoint> = self
                    .shared
                    .inner
                    .lock()
                    .unwrap()
                    .bps
                    .iter()
                    .find(|b| b.id == 0 && b.location == opts.location)
                    .cloned();
                let staged = match staged {
                    Some(s) => s,
                    None => {
                        return Err(format!("no breakpoint with id {}", id));
                    }
                };
                let mut want = opts.clone();
                want.location = staged.location.clone(); // not editable here
                want.id = 0;
                want.file = staged.file.clone();
                want.line = staged.line;
                want.function = staged.function.clone();
                want.hits = staged.hits;
                if want.kind == BpKind::Plain && !want.condition.is_empty() {
                    want.kind = BpKind::Conditional;
                }
                let mut g = self.shared.inner.lock().unwrap();
                for old in g.bps.iter_mut() {
                    if old.id == 0 && old.location == staged.location {
                        *old = want.clone();
                    }
                }
                return Ok(want);
            }
        };
        if !self.is_alive() {
            // gdb is down: keep the entry, options included, for start().
            let mut want = opts.clone();
            want.location = cur.location.clone();
            want.id = cur.id;
            want.temporary = cur.temporary;
            want.file = cur.file.clone();
            want.line = cur.line;
            want.function = cur.function.clone();
            want.hits = cur.hits;
            if want.kind == BpKind::Plain && !want.condition.is_empty() {
                want.kind = BpKind::Conditional;
            }
            let mut g = self.shared.inner.lock().unwrap();
            for old in g.bps.iter_mut() {
                if old.id == cur.id {
                    *old = want.clone();
                }
            }
            return Ok(want);
        }
        // Live: a kind change needs a new breakpoint (a plain breakpoint
        // cannot become a dprintf in place), so delete + re-insert at the
        // same location. The gdb id may change.
        let loc = cur.location.clone();
        let mut want = opts.clone();
        want.location = loc.clone();
        want.temporary = cur.temporary;
        self.remove_breakpoint(id)?;
        self.add_breakpoint_opts(&loc, &want)
    }

    pub fn remove_staged_breakpoint(&mut self, location: &str) -> bool {
        let mut g = self.shared.inner.lock().unwrap();
        let before = g.bps.len();
        g.bps.retain(|b| !(b.location == location && b.id == 0));
        g.bps.len() != before
    }

    pub fn remove_breakpoint(&mut self, id: i32) -> Result<(), String> {
        self.command(&format!("-break-delete {}", id), -1)?;
        self.shared.inner.lock().unwrap().bps.retain(|b| b.id != id);
        Ok(())
    }

    pub fn enable_breakpoint(&mut self, id: i32, enable: bool) -> Result<(), String> {
        let cmd = if enable {
            "-break-enable "
        } else {
            "-break-disable "
        };
        self.command(&format!("{}{}", cmd, id), -1)?;
        let mut g = self.shared.inner.lock().unwrap();
        for b in g.bps.iter_mut() {
            if b.id == id {
                b.enabled = enable;
            }
        }
        Ok(())
    }

    #[allow(clippy::field_reassign_with_default)]
    pub fn refresh_breakpoints(&mut self) -> Result<(), String> {
        let r = self.command("-break-list", -1)?;
        let mut fresh: Vec<Breakpoint> = Vec::new();
        if let Some(list) = r.get("BreakpointTable") {
            if let Some(body) = list.get("body") {
                for item in &body.list {
                    let bk: Option<&MiValue> = if item.tuple.contains_key("bkpt") {
                        item.tuple.get("bkpt")
                    } else if item.is_tuple {
                        Some(item)
                    } else {
                        None
                    };
                    let Some(bk) = bk else { continue };
                    let mut b = Breakpoint::default();
                    b.id = bk.get_str_or("number", "0").parse().unwrap_or(0);
                    if b.id <= 0 {
                        continue;
                    }
                    b.file = bk.get_str("fullname").to_string();
                    if b.file.is_empty() {
                        b.file = bk.get_str("file").to_string();
                    }
                    b.line = bk.get_str_or("line", "0").parse().unwrap_or(0);
                    b.function = bk.get_str("func").to_string();
                    b.enabled = bk.get_str_or("enabled", "y") == "y";
                    b.location = bk.get_str("original-location").to_string();
                    if b.location.is_empty() {
                        b.location = if b.file.is_empty() {
                            b.function.clone()
                        } else {
                            format!("{}:{}", b.file, b.line)
                        };
                    }
                    b.hits = bk.get_str_or("times", "0").parse().unwrap_or(0);
                    // Handler fields straight from gdb: dprintf
                    // breakpoints report type="dprintf"; conditions and
                    // the remaining ignore count come back as cond= /
                    // ignore=. (gdb drops `ignore` once the count is
                    // spent, so a missing field means 0 remaining. The
                    // log template itself is not reported — it is merged
                    // back from our own record below.)
                    let typ = bk.get_str("type");
                    b.condition = bk.get_str("cond").to_string();
                    b.ignore_count = bk.get_str_or("ignore", "0").parse().unwrap_or(0);
                    if typ == "dprintf" {
                        b.kind = BpKind::Logpoint;
                    } else if !b.condition.is_empty() {
                        b.kind = BpKind::Conditional;
                    }
                    fresh.push(b);
                }
            }
        }
        // Merge: gdb is authoritative for kind/condition/ignore/hits,
        // but our own records keep the log template, group and
        // temporary flag (gdb cannot report them). Staged entries (id
        // 0) are kept.
        let mut merged: Vec<Breakpoint> = Vec::new();
        {
            let g = self.shared.inner.lock().unwrap();
            for mut f in fresh {
                for old in g.bps.iter() {
                    if old.id != f.id {
                        continue;
                    }
                    f.log_message = old.log_message.clone();
                    f.group = old.group.clone();
                    f.temporary = old.temporary;
                    if f.condition.is_empty() {
                        f.condition = old.condition.clone();
                    }
                    break;
                }
                merged.push(f);
            }
            for old in g.bps.iter() {
                if old.id == 0 {
                    merged.push(old.clone());
                }
            }
        }
        self.shared.inner.lock().unwrap().bps = merged;
        Ok(())
    }

    pub fn save_breakpoints(&self, path: &str) -> bool {
        let p = if path.is_empty() {
            Self::default_bps_path()
        } else {
            path.to_string()
        };
        ensure_parent_dir(&p);
        let mut f = match std::fs::File::create(&p) {
            Ok(f) => f,
            Err(_) => return false,
        };
        let mut body = String::from("# location|enabled|kind|condition|ignore|log_message|group\n");
        let g = self.shared.inner.lock().unwrap();
        for b in g.bps.iter() {
            if b.temporary {
                continue; // break-on-main temp bp: live only, never
                // persisted (a saved copy would come back as a
                // duplicate `main` row next session, alongside the
                // fresh temp one)
            }
            body.push_str(&format!(
                "{}|{}|{}|{}|{}|{}|{}\n",
                bps_escape(&b.location),
                if b.enabled { "1" } else { "0" },
                bp_kind_name(b.kind),
                bps_escape(&b.condition),
                b.ignore_count,
                bps_escape(&b.log_message),
                bps_escape(&b.group),
            ));
        }
        f.write_all(body.as_bytes()).is_ok()
    }

    #[allow(clippy::field_reassign_with_default)]
    pub fn load_breakpoints(&mut self, path: &str) -> bool {
        let p = if path.is_empty() {
            Self::default_bps_path()
        } else {
            path.to_string()
        };
        let text = match std::fs::read_to_string(&p) {
            Ok(t) => t,
            Err(_) => return false,
        };
        let mut bps = Vec::new();
        for line in text.lines() {
            let t = trim_s(line);
            if t.is_empty() || t.starts_with('#') {
                continue;
            }
            let parts = bps_split(t);
            let mut b = Breakpoint::default();
            b.location = bps_unescape(&parts[0]);
            b.enabled = parts.len() < 2 || parts[1] != "0";
            if parts.len() >= 3 && !parts[2].is_empty() {
                if let Some(k) = bp_kind_from_name(&parts[2]) {
                    b.kind = k;
                }
            }
            if parts.len() >= 4 {
                b.condition = bps_unescape(&parts[3]);
            }
            if parts.len() >= 5 {
                b.ignore_count = parts[4].parse().unwrap_or(0);
            }
            if parts.len() >= 6 {
                b.log_message = bps_unescape(&parts[5]);
            }
            if parts.len() >= 7 {
                b.group = bps_unescape(&parts[6]);
            }
            // Split "file:line" into file/line so the code-view gutter
            // can show persisted breakpoints. Function-only locations
            // ("compute") have neither.
            if let Some(colon) = b.location.rfind(':') {
                if colon + 1 < b.location.len() {
                    let tail = &b.location[colon + 1..];
                    if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) {
                        b.file = b.location[..colon].to_string();
                        b.line = tail.parse().unwrap_or(0);
                    }
                }
            }
            // A condition without an explicit kind is a conditional
            // breakpoint (also covers hand-edited files).
            if b.kind == BpKind::Plain && !b.condition.is_empty() {
                b.kind = BpKind::Conditional;
            }
            bps.push(b);
        }
        self.shared.inner.lock().unwrap().bps = bps;
        true
    }

    // ------------------------------------------------------------ inspection

    #[allow(clippy::field_reassign_with_default)]
    pub fn list_locals(&mut self) -> Result<Vec<Variable>, String> {
        let r = self.command("-stack-list-variables --simple-values", -1)?;
        let mut out: Vec<Variable> = Vec::new();
        if let Some(vars) = r.get("variables") {
            for item in &vars.list {
                let mut var = Variable::default();
                var.name = item.get_str("name").to_string();
                var.typ = item.get_str("type").to_string();
                var.value = item.get_str("value").to_string();
                if !var.name.is_empty() {
                    out.push(var);
                }
            }
        }
        self.shared.inner.lock().unwrap().locals = out.clone();
        Ok(out)
    }

    #[allow(clippy::field_reassign_with_default)]
    pub fn list_frames(&mut self) -> Result<Vec<StackFrame>, String> {
        let r = self.command("-stack-list-frames", -1)?;
        let mut out: Vec<StackFrame> = Vec::new();
        if let Some(stack) = r.get("stack") {
            for item in &stack.list {
                let fr: Option<&MiValue> = if item.tuple.contains_key("frame") {
                    item.tuple.get("frame")
                } else if item.is_tuple {
                    Some(item)
                } else {
                    None
                };
                let Some(fr) = fr else { continue };
                let mut f = StackFrame::default();
                f.level = fr.get_str_or("level", "0").parse().unwrap_or(0);
                f.function = fr.get_str("func").to_string();
                f.file = fr.get_str("fullname").to_string();
                if f.file.is_empty() {
                    f.file = fr.get_str("file").to_string();
                }
                f.line = fr.get_str_or("line", "0").parse().unwrap_or(0);
                f.address = fr.get_str("addr").to_string();
                out.push(f);
            }
        }
        self.shared.inner.lock().unwrap().frames = out.clone();
        Ok(out)
    }

    pub fn evaluate(&mut self, expr: &str) -> Result<String, String> {
        let r = self.command(&format!("-data-evaluate-expression \"{}\"", expr), -1)?;
        Ok(r.get_str("value").to_string())
    }

    pub fn add_watch(&mut self, expr: &str) -> Result<(), String> {
        let t = trim_s(expr).to_string();
        if t.is_empty() {
            return Err("empty watch expression".to_string());
        }
        {
            let mut g = self.shared.inner.lock().unwrap();
            if g.watch_exprs.contains(&t) {
                return Ok(());
            }
            g.watch_exprs.push(t);
        }
        self.refresh_watches();
        Ok(())
    }

    pub fn remove_watch(&mut self, expr: &str) -> bool {
        let mut g = self.shared.inner.lock().unwrap();
        g.watch_exprs.retain(|w| w != expr);
        g.watches.retain(|v| v.name != expr);
        true
    }

    #[allow(clippy::field_reassign_with_default)]
    pub fn refresh_watches(&mut self) -> bool {
        let exprs: Vec<String> = self.shared.inner.lock().unwrap().watch_exprs.clone();
        let mut watches = Vec::new();
        for expr in exprs {
            let mut v = Variable::default();
            v.name = expr.clone();
            match self.evaluate(&expr) {
                Ok(value) => {
                    v.value = value;
                    // Type via a second query is expensive; leave blank
                    // unless the expression is a plain variable name
                    // (locals carry it).
                    let locals = self.shared.inner.lock().unwrap().locals.clone();
                    for l in locals {
                        if l.name == expr {
                            v.typ = l.typ.clone();
                        }
                    }
                }
                Err(e) => {
                    v.value = format!("<error: {}>", e);
                }
            }
            watches.push(v);
        }
        self.shared.inner.lock().unwrap().watches = watches;
        true
    }

    /// Refresh locals+frames+watches after a stop (best effort).
    pub fn refresh_on_stop(&mut self) {
        if self.state() != DbgState::Stopped {
            return;
        }
        if self.settings().print_all_locals {
            let _ = self.list_locals();
        }
        let _ = self.list_frames();
        self.refresh_watches();
    }
}

impl Drop for GdbSession {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Reader thread: poll gdb's stdout/stderr fds, split into lines, feed
/// Shared::handle_line. Exits on stdout EOF (gdb died) or when both fds
/// are closed.
fn reader_loop(shared: Arc<Shared>, out_fd: i32, err_fd: i32) {
    let mut out_buf: Vec<u8> = Vec::new();
    let mut err_buf: Vec<u8> = Vec::new();
    let mut out_open = true;
    let mut err_open = err_fd >= 0;
    let mut tmp = [0u8; 8192];
    while out_open || err_open {
        let mut fds = [
            libc::pollfd {
                fd: if out_open { out_fd } else { -1 },
                events: POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: if err_open { err_fd } else { -1 },
                events: POLLIN,
                revents: 0,
            },
        ];
        let r = unsafe { libc::poll(fds.as_mut_ptr(), 2, 50) };
        if r < 0 {
            let e = std::io::Error::last_os_error();
            if e.raw_os_error() == Some(libc::EINTR) {
                continue;
            }
            break;
        }
        if r == 0 {
            continue;
        }
        for (idx, is_out) in [(0, true), (1, false)] {
            if fds[idx].revents & (POLLIN | POLLHUP | POLLERR) == 0 {
                continue;
            }
            let fd = if is_out { out_fd } else { err_fd };
            let n = unsafe { libc::read(fd, tmp.as_mut_ptr() as *mut libc::c_void, tmp.len()) };
            if n > 0 {
                let buf = if is_out { &mut out_buf } else { &mut err_buf };
                buf.extend_from_slice(&tmp[..n as usize]);
                let mut pos = 0;
                while let Some(nl) = buf[pos..].iter().position(|&c| c == b'\n') {
                    let end = pos + nl;
                    let raw = String::from_utf8_lossy(&buf[pos..end]).to_string();
                    let line = raw.trim_end_matches(['\r', ' ', '\t']).to_string();
                    shared.handle_line(&line);
                    pos = end + 1;
                }
                buf.drain(..pos);
            } else if n == 0 {
                // EOF.
                if is_out {
                    out_open = false;
                    shared.set_error();
                } else {
                    err_open = false;
                }
            } else {
                let e = std::io::Error::last_os_error();
                if e.raw_os_error() != Some(libc::EAGAIN)
                    && e.raw_os_error() != Some(libc::EWOULDBLOCK)
                {
                    if is_out {
                        out_open = false;
                        shared.set_error();
                    } else {
                        err_open = false;
                    }
                }
            }
        }
    }
}
