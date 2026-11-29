//! LightGUI stepping debugger — GDB/MI backend (no GTK dependency).
//!
//! Port of `src/debugger.h` / `src/debugger.cpp` from lightgui
//! (`eb0b5fc`). Drives a real gdb process over the machine interface
//! (`gdb -q -i=mi2`): launch target, breakpoints, step over/into/out,
//! continue, kill, restart, locals / watches / stack frames, target
//! stdout/stderr capture.
//!
//! Target output: in MI mode gdb forwards the inferior's stdout/stderr
//! as bare lines on gdb's stdout (not `@"..."` records); the parser
//! treats any line with no MI prefix as target output. Breakpoints may
//! resolve to several locations; the breakpoint id reported is the
//! parent number.
//!
//! Breakpoint handlers: every breakpoint carries a kind — plain,
//! conditional (stops only when a gdb expression is true, via
//! `-break-condition`) or logpoint (a gdb dprintf: prints a message and
//! never stops). Any kind may also carry an ignore count and a group
//! label. See `Breakpoint` for the full contract.

pub mod mi;
pub mod session;
pub mod types;

pub use mi::{mi_parse_value, mi_unescape, MiValue};
pub use session::GdbSession;
pub use types::{
    bp_kind_from_name, bp_kind_name, logpoint_to_printf, parse_breakpoint_location, BpKind,
    Breakpoint, DbgState, DebuggerSettings, StackFrame, StopInfo, Variable,
};
