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
//!
//! The eight documented C debugger bugs
//! (`docs/step-debugger-guide.md` in lightgui), and how this port
//! stands on each:
//!
//! * (a) Breakpoint pane too narrow, (b) list selection doesn't
//!   stick, (g) watch clicks open a search popup, (h) checkbox
//!   toggles ignored — UI bugs. There is no debugger UI in the Rust
//!   designer yet (the Debug menu entries only report that the
//!   debugger lives here), so none of these can occur; whoever builds
//!   the UI must carry the C lessons (wide pane, in-place list
//!   updates, search disabled on the trees, session-first toggles).
//! * (c) Step Out in `main()`: `step_out()` degrades to Continue
//!   instead of failing with `"finish" not meaningful in the
//!   outermost frame.`.
//! * (d) Stop times out on a GUI app in `gtk_main`: `spawn_gdb`
//!   enables `-gdb-set mi-async on`, and `interrupt()` falls back
//!   through MI interrupt, SIGINT and SIGSTOP to the inferior pid.
//!   `kill_target()` additionally tells gdb to drop a stopped
//!   inferior it never reported dead (console `kill`), or
//!   `-file-exec-and-symbols` fails with "Couldn't get registers".
//! * (e) Run ignores the Target field: `restart_or_start()` re-runs
//!   the loaded target when executable/args match, otherwise kills
//!   the stopped inferior and starts the new target. The future
//!   debugger UI's Run button should call this, not `run()`.
//! * (f) break-on-main's temp breakpoint persists as a duplicate:
//!   the breakpoint is marked `Breakpoint::temporary` — skipped when
//!   breakpoints are re-applied, never written by
//!   `save_breakpoints()`, and never added twice (a `main`
//!   breakpoint already present wins).

pub mod mi;
pub mod session;
pub mod types;

pub use mi::{mi_parse_value, mi_unescape, MiValue};
pub use session::GdbSession;
pub use types::{
    bp_kind_from_name, bp_kind_name, logpoint_to_printf, parse_breakpoint_location, BpKind,
    Breakpoint, DbgState, DebuggerSettings, StackFrame, StopInfo, Variable,
};
