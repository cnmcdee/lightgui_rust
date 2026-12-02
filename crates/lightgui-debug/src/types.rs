// Shared types for the GDB/MI backend — port of the data types and
// pure helpers in src/debugger.h / src/debugger.cpp:
// DebuggerSettings (+ key=value persistence), BpKind, Breakpoint,
// Variable, StackFrame, StopInfo, DbgState, parse_breakpoint_location,
// logpoint_to_printf, breakpoint-file escape helpers.

use std::io::Write;

// ---------------------------------------------------------------- helpers

pub fn home_dir() -> String {
    std::env::var("HOME").unwrap_or_default()
}

pub fn trim_s(s: &str) -> &str {
    s.trim_matches(|c| c == ' ' || c == '\t' || c == '\r' || c == '\n')
}

pub fn ensure_parent_dir(path: &str) {
    if let Some(slash) = path.rfind('/') {
        let dir = &path[..slash];
        if !dir.is_empty() {
            let _ = std::fs::create_dir_all(dir);
        }
    }
}

// ---------------------------------------------------------------- settings

#[derive(Debug, Clone, PartialEq)]
pub struct DebuggerSettings {
    pub gdb_path: String,
    /// Insert a breakpoint at main before run.
    pub break_on_main: bool,
    /// Stop at main on entry (temp bp at main).
    pub stop_on_entry: bool,
    /// -enable-pretty-printing on session start.
    pub pretty_print: bool,
    /// Refresh locals on every stop.
    pub print_all_locals: bool,
    /// Args passed to the target by default.
    pub default_args: String,
    /// How long to wait for a stop event.
    pub stop_timeout_ms: i64,
    /// How long to wait for a ^done/^error.
    pub cmd_timeout_ms: i64,
}

impl Default for DebuggerSettings {
    fn default() -> Self {
        DebuggerSettings {
            gdb_path: "/usr/bin/gdb".to_string(),
            break_on_main: false,
            stop_on_entry: false,
            pretty_print: true,
            print_all_locals: true,
            default_args: String::new(),
            stop_timeout_ms: 10_000,
            cmd_timeout_ms: 5_000,
        }
    }
}

impl DebuggerSettings {
    /// ~/.config/lightgui/debugger.conf; LIGHTGUI_DEBUGGER_CONF overrides.
    pub fn default_path() -> String {
        match std::env::var("LIGHTGUI_DEBUGGER_CONF") {
            Ok(e) if !e.is_empty() => e,
            _ => format!("{}/.config/lightgui/debugger.conf", home_dir()),
        }
    }

    pub fn save(&self, path: &str) -> bool {
        let p = if path.is_empty() {
            Self::default_path()
        } else {
            path.to_string()
        };
        ensure_parent_dir(&p);
        let mut f = match std::fs::File::create(&p) {
            Ok(f) => f,
            Err(_) => return false,
        };
        let body = format!(
            "# LightGUI debugger settings\n\
             gdb_path={}\n\
             break_on_main={}\n\
             stop_on_entry={}\n\
             pretty_print={}\n\
             print_all_locals={}\n\
             default_args={}\n\
             stop_timeout_ms={}\n\
             cmd_timeout_ms={}\n",
            self.gdb_path,
            if self.break_on_main { "1" } else { "0" },
            if self.stop_on_entry { "1" } else { "0" },
            if self.pretty_print { "1" } else { "0" },
            if self.print_all_locals { "1" } else { "0" },
            self.default_args,
            self.stop_timeout_ms,
            self.cmd_timeout_ms,
        );
        f.write_all(body.as_bytes()).is_ok()
    }

    pub fn load(&mut self, path: &str) -> bool {
        let p = if path.is_empty() {
            Self::default_path()
        } else {
            path.to_string()
        };
        let text = match std::fs::read_to_string(&p) {
            Ok(t) => t,
            Err(_) => return false,
        };
        let boolean = |v: &str| v == "1" || v == "true" || v == "yes" || v == "on";
        for line in text.lines() {
            let t = trim_s(line);
            if t.is_empty() || t.starts_with('#') {
                continue;
            }
            let Some(eq) = t.find('=') else { continue };
            let k = trim_s(&t[..eq]);
            let v = trim_s(&t[eq + 1..]);
            match k {
                "gdb_path" if !v.is_empty() => self.gdb_path = v.to_string(),
                "break_on_main" => self.break_on_main = boolean(v),
                "stop_on_entry" => self.stop_on_entry = boolean(v),
                "pretty_print" => self.pretty_print = boolean(v),
                "print_all_locals" => self.print_all_locals = boolean(v),
                "default_args" => self.default_args = v.to_string(),
                "stop_timeout_ms" => {
                    if let Ok(n) = v.parse::<i64>() {
                        self.stop_timeout_ms = n;
                    }
                }
                "cmd_timeout_ms" => {
                    if let Ok(n) = v.parse::<i64>() {
                        self.cmd_timeout_ms = n;
                    }
                }
                _ => {}
            }
        }
        if self.stop_timeout_ms <= 0 {
            self.stop_timeout_ms = 10_000;
        }
        if self.cmd_timeout_ms <= 0 {
            self.cmd_timeout_ms = 5_000;
        }
        true
    }
}

// ---------------------------------------------------------------- breakpoints

/// What a breakpoint does when its location is reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BpKind {
    Plain,
    Conditional,
    Logpoint,
}

/// Display name for a breakpoint kind ("plain"/"conditional"/"logpoint").
pub fn bp_kind_name(kind: BpKind) -> &'static str {
    match kind {
        BpKind::Plain => "plain",
        BpKind::Conditional => "conditional",
        BpKind::Logpoint => "logpoint",
    }
}

/// Parse a kind name; accepts "plain", "conditional"/"cond",
/// "logpoint"/"log"/"dprintf". Returns false for anything else.
pub fn bp_kind_from_name(name: &str) -> Option<BpKind> {
    match name {
        "plain" => Some(BpKind::Plain),
        "conditional" | "cond" => Some(BpKind::Conditional),
        "logpoint" | "log" | "dprintf" => Some(BpKind::Logpoint),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Breakpoint {
    /// gdb breakpoint number (0 = staged, not yet in gdb).
    pub id: i32,
    /// As requested: "file:line" or "func".
    pub location: String,
    /// Resolved file (may be empty).
    pub file: String,
    /// Resolved line (0 if by function).
    pub line: i32,
    /// Resolved function (may be empty).
    pub function: String,
    pub enabled: bool,
    /// gdb `times`: reaches (conditional: stops).
    pub hits: i32,
    pub kind: BpKind,
    /// Conditional: gdb expression, e.g. "i == 5".
    pub condition: String,
    /// Skip the first N hits (-break-after).
    pub ignore_count: i32,
    /// Logpoint template, e.g. "i={i} sum={sum}".
    pub log_message: String,
    /// Optional group label (organisation only).
    pub group: String,
    /// Break-on-main / stop-on-entry breakpoint: lives only for this
    /// run, is never persisted, and is skipped when breakpoints are
    /// re-applied on the next start (C bug 6: a persisted temp `main`
    /// breakpoint comes back as a duplicate row next session).
    pub temporary: bool,
}

impl Default for Breakpoint {
    fn default() -> Self {
        Breakpoint {
            id: 0,
            location: String::new(),
            file: String::new(),
            line: 0,
            function: String::new(),
            enabled: true,
            hits: 0,
            kind: BpKind::Plain,
            condition: String::new(),
            ignore_count: 0,
            log_message: String::new(),
            group: String::new(),
            temporary: false,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Variable {
    pub name: String,
    pub typ: String,
    pub value: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct StackFrame {
    pub level: i32,
    pub function: String,
    pub file: String,
    pub line: i32,
    pub address: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct StopInfo {
    /// breakpoint-hit, end-stepping-range, exited-normally, ...
    pub reason: String,
    pub breakpoint_id: i32,
    pub frame: StackFrame,
    /// >= 0 once the target has exited.
    pub exit_code: i32,
    pub exited: bool,
}

impl StopInfo {
    pub fn new() -> Self {
        StopInfo {
            exit_code: -1,
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DbgState {
    Idle,
    Starting,
    Running,
    Stopped,
    Exited,
    Error,
}

// ---------------------------------------------------------------- locations

/// Parse a "file:line" or "function" breakpoint location. Returns false
/// if the text is not a plausible location (empty, no colon/function
/// chars). On success fills exactly one of (file, line) / function.
pub fn parse_breakpoint_location(
    text: &str,
    file: &mut String,
    line: &mut i32,
    function: &mut String,
) -> bool {
    file.clear();
    *line = 0;
    function.clear();
    let t: String = text
        .chars()
        .filter(|c| *c != ' ' && *c != '\t' && *c != '\r' && *c != '\n')
        .collect();
    if t.is_empty() {
        return false;
    }
    if let Some(colon) = t.rfind(':') {
        if colon + 1 < t.len() {
            let num = &t[colon + 1..];
            if !num.is_empty() && num.chars().all(|c| c.is_ascii_digit()) {
                *file = t[..colon].to_string();
                *line = num.parse().unwrap_or(0);
                return !file.is_empty() && *line > 0;
            }
        }
    }
    // Function name: identifier-ish (letters, digits, _, :, <>, ~).
    let first = t.chars().next().unwrap();
    let mut ok = first.is_ascii_alphabetic() || first == '_' || first == '~';
    for c in t.chars() {
        if !(c.is_ascii_alphanumeric() || c == '_' || c == ':' || c == '<' || c == '>' || c == '~')
        {
            ok = false;
        }
    }
    if ok {
        *function = t;
        return true;
    }
    false
}

/// Quote one argument as an MI C-string: "s" with \ and " escaped.
pub fn mi_quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        if c == '\\' || c == '"' {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

/// Convert a logpoint message template ("reached loop, i={i} name={s:name}")
/// to a gdb printf format string plus the argument expressions, in order.
/// {expr} prints as %d; {s:expr} %s, {f:expr} %f, {x:expr} %#x, {p:expr} %p.
/// Literal % in the template is escaped to %%. Returns false on an
/// unbalanced brace or an empty placeholder.
pub fn logpoint_to_printf(tmpl: &str, fmt: &mut String, args: &mut Vec<String>) -> bool {
    fmt.clear();
    args.clear();
    let chars: Vec<char> = tmpl.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '%' {
            fmt.push_str("%%");
            i += 1;
            continue;
        }
        if c != '{' {
            fmt.push(c);
            i += 1;
            continue;
        }
        let rest: String = chars[i + 1..].iter().collect();
        let Some(close) = rest.find('}') else {
            return false; // unbalanced {
        };
        let close = i + 1 + close;
        let inner: String = chars[i + 1..close].iter().collect();
        if trim_s(&inner).is_empty() {
            return false; // empty {}
        }
        // Optional one-letter format prefix before the first colon:
        // {s:name} -> %s. Anything else (including a:b ternaries and
        // a::b qualified names) is the whole expression, printed %d.
        let mut spec = "%d";
        let mut expr = inner.clone();
        let inner_chars: Vec<char> = inner.chars().collect();
        if inner_chars.len() >= 2 && inner_chars[1] == ':' {
            let m = match inner_chars[0] {
                'd' => Some("%d"),
                's' => Some("%s"),
                'f' => Some("%f"),
                'x' => Some("%#x"),
                'p' => Some("%p"),
                _ => None,
            };
            if let Some(m) = m {
                spec = m;
                expr = inner_chars[2..].iter().collect();
            }
        }
        let expr = trim_s(&expr).to_string();
        if expr.is_empty() {
            return false;
        }
        fmt.push_str(spec);
        args.push(expr);
        i = close + 1;
    }
    // dprintf output without a trailing newline would run into gdb's own
    // console output; terminate the message (fmt holds a literal \n as
    // backslash+n, which gdb's console parser turns into a newline).
    if fmt.len() < 2 || !fmt.ends_with("\\n") {
        fmt.push_str("\\n");
    }
    true
}

// ---------------------------------------------------------------- bps file

/// Escape one persistence field: \ -> \\, | -> \|, newline -> \n, CR -> \r.
pub fn bps_escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '|' => out.push_str("\\|"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ => out.push(c),
        }
    }
    out
}

pub fn bps_unescape(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\\' {
            if let Some(n) = it.next() {
                match n {
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    _ => out.push(n), // \\ and \| (and anything else)
                }
            } else {
                out.push(c);
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Split a persistence line on unescaped '|' (escapes stay in the parts
/// for bps_unescape to handle).
pub fn bps_split(line: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut it = line.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\\' {
            if let Some(n) = it.next() {
                cur.push(c);
                cur.push(n);
                continue;
            }
        }
        if c == '|' {
            parts.push(std::mem::take(&mut cur));
            continue;
        }
        cur.push(c);
    }
    parts.push(cur);
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_save_load_roundtrip() {
        let dir = std::env::temp_dir().join("lightgui_dbg_settings_test");
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("debugger.conf");
        let s = DebuggerSettings {
            gdb_path: "/usr/bin/gdb".to_string(),
            break_on_main: true,
            stop_on_entry: false,
            pretty_print: false,
            default_args: "a b".to_string(),
            ..Default::default()
        };
        assert!(s.save(p.to_str().unwrap()));
        let mut s2 = DebuggerSettings::default();
        assert!(s2.load(p.to_str().unwrap()));
        assert_eq!(s2.gdb_path, "/usr/bin/gdb");
        assert!(s2.break_on_main);
        assert!(!s2.pretty_print);
        assert_eq!(s2.default_args, "a b");
    }

    #[test]
    fn settings_load_missing_keeps_defaults() {
        let mut s = DebuggerSettings::default();
        assert!(!s.load("/tmp/lightgui_dbg_no_such_conf_12345"));
        assert_eq!(s.gdb_path, "/usr/bin/gdb");
    }

    #[test]
    fn parse_location_file_line() {
        let (mut f, mut l, mut fn_) = (String::new(), 0, String::new());
        assert!(parse_breakpoint_location(
            "/tmp/console.cpp:27",
            &mut f,
            &mut l,
            &mut fn_
        ));
        assert_eq!(f, "/tmp/console.cpp");
        assert_eq!(l, 27);
        assert!(fn_.is_empty());
    }

    #[test]
    fn parse_location_function() {
        let (mut f, mut l, mut fn_) = (String::new(), 0, String::new());
        assert!(parse_breakpoint_location(
            "compute", &mut f, &mut l, &mut fn_
        ));
        assert_eq!(fn_, "compute");
        assert!(parse_breakpoint_location(
            "ns::foo<int>",
            &mut f,
            &mut l,
            &mut fn_
        ));
        assert!(!parse_breakpoint_location("", &mut f, &mut l, &mut fn_));
        assert!(!parse_breakpoint_location(
            "not a location!!!",
            &mut f,
            &mut l,
            &mut fn_
        ));
        assert!(!parse_breakpoint_location(
            "file.cpp:0",
            &mut f,
            &mut l,
            &mut fn_
        ));
    }

    #[test]
    fn logpoint_templates() {
        let (mut fmt, mut args) = (String::new(), Vec::new());
        assert!(logpoint_to_printf(
            "i={i} s={s:name} x={x:v}",
            &mut fmt,
            &mut args
        ));
        assert_eq!(fmt, "i=%d s=%s x=%#x\\n");
        assert_eq!(args, vec!["i", "name", "v"]);
        assert!(logpoint_to_printf("100% done", &mut fmt, &mut args));
        assert_eq!(fmt, "100%% done\\n");
        assert!(args.is_empty());
        assert!(!logpoint_to_printf("oops {i", &mut fmt, &mut args));
        assert!(!logpoint_to_printf("oops {}", &mut fmt, &mut args));
        assert!(logpoint_to_printf("a::b", &mut fmt, &mut args));
        assert_eq!(fmt, "a::b\\n"); // qualified name: no prefix split
    }

    #[test]
    fn bp_kind_names() {
        assert_eq!(bp_kind_name(BpKind::Plain), "plain");
        assert_eq!(bp_kind_name(BpKind::Conditional), "conditional");
        assert_eq!(bp_kind_name(BpKind::Logpoint), "logpoint");
        assert_eq!(bp_kind_from_name("cond"), Some(BpKind::Conditional));
        assert_eq!(bp_kind_from_name("dprintf"), Some(BpKind::Logpoint));
        assert_eq!(bp_kind_from_name("bogus"), None);
    }

    #[test]
    fn bps_escape_roundtrip() {
        let s = "a|b\\c\nd";
        assert_eq!(bps_unescape(&bps_escape(s)), s);
        let parts = bps_split("a\\|b|1|cond");
        assert_eq!(parts.len(), 3);
        assert_eq!(bps_unescape(&parts[0]), "a|b");
    }
}
