// LightGUI code view — port of src/codeview.cpp / src/codeview.h.
// GtkTextView showing generated code, with a gutter (line numbers,
// red-dot breakpoints, fold toggles) and syntax highlighting from a
// CodeTheme (theme.rs).
//
// Folding covers every natural foldable unit the scanner can find:
//   * #region / #endregion blocks (nested) — bare, as
//     `// #region` / `// #endregion`, and as C++-style
//     `//region` / `//endregion`
//   * every matched-brace span: functions, if/else, loops, classes,
//     structs, namespaces, initializer blocks, any other {} block
//   * multi-line /* */ comments
//   * preprocessor #if / #ifdef / #ifndef ... #endif blocks
// Braces inside strings, character literals, raw strings and comments
// are ignored. Unbalanced input fails gracefully: an unmatched '}' is
// ignored and an unclosed '{' / #region / #if at end of file simply
// produces no fold.
//
// Foldable regions are found by the pure function
// codeview_find_regions(); the widget hides folded lines with an
// invisible text tag, so file line numbers stay exact and breakpoint
// lines keep their meaning.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use gtk::prelude::*;
use lightgui_debug::Variable;

use crate::theme::{theme_apply_to_view, theme_current, theme_highlight_buffer, CodeTheme};

// ------------------------------------------------------------ pure logic

fn trim2(s: &str) -> &str {
    s.trim_matches(|c| c == ' ' || c == '\t' || c == '\r')
}

pub fn codeview_split_lines(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut start = 0usize;
    while start <= text.len() {
        match text[start..].find('\n') {
            None => {
                if start < text.len() {
                    out.push(text[start..].to_string());
                }
                break;
            }
            Some(rel) => {
                let nl = start + rel;
                let mut ln = &text[start..nl];
                if ln.ends_with('\r') {
                    ln = &ln[..ln.len() - 1];
                }
                out.push(ln.to_string());
                start = nl + 1;
                if start == text.len() {
                    break; // trailing \n: no phantom line
                }
            }
        }
    }
    out
}

/// One foldable span. Lines are 0-based, inclusive at both ends; only
/// spans longer than one line are reported. kind is "region", "brace",
/// "comment" or "preproc". depth is the nesting depth (0 = outermost).
/// label is a short human hint (region name, "#if ...", or the trimmed
/// first line).
#[derive(Debug, Clone, PartialEq)]
pub struct FoldRegion {
    pub start_line: i32,
    pub end_line: i32,
    pub kind: &'static str,
    pub depth: i32,
    pub label: String,
}

pub fn codeview_find_regions(lines: &[String]) -> Vec<FoldRegion> {
    // Rejoin for a single character stream so strings/comments/braces
    // are tracked across line boundaries with exact line numbers.
    let mut text = String::new();
    for l in lines {
        text.push_str(l);
        text.push('\n');
    }
    let b = text.as_bytes();
    let n = b.len();
    let mut out: Vec<FoldRegion> = Vec::new();
    let mut brace_stack: Vec<i32> = Vec::new();
    let mut region_stack: Vec<(i32, String)> = Vec::new(); // start, label
    let mut if_stack: Vec<i32> = Vec::new();
    let open_count =
        |brace_stack: &Vec<i32>, region_stack: &Vec<(i32, String)>, if_stack: &Vec<i32>| -> i32 {
            (brace_stack.len() + region_stack.len() + if_stack.len()) as i32
        };
    let mut i = 0usize;
    let mut line: i32 = 0; // 0-based line of text[i]
    let mut line_start = true;
    let mut in_block_comment = false;
    let mut in_line_comment = false;
    let mut in_string = false;
    let mut in_char = false;
    let mut comment_start: i32 = -1;
    let mut slash_region: bool; // `//region` directive on this line
    while i < n {
        slash_region = false;
        let mut c = b[i];
        if c == b'\n' {
            in_line_comment = false;
            in_string = false; // unterminated string ends at EOL
            in_char = false;
            line += 1;
            line_start = true;
            i += 1;
            continue;
        }
        if in_line_comment {
            i += 1;
            continue;
        }
        if in_block_comment {
            if c == b'*' && i + 1 < n && b[i + 1] == b'/' {
                in_block_comment = false;
                if line > comment_start {
                    out.push(FoldRegion {
                        start_line: comment_start,
                        end_line: line,
                        kind: "comment",
                        depth: open_count(&brace_stack, &region_stack, &if_stack),
                        label: "/* ... */".to_string(),
                    });
                }
                i += 2;
                line_start = false;
                continue;
            }
            i += 1;
            continue;
        }
        if in_string {
            if c == b'\\' && i + 1 < n {
                i += 2;
                continue;
            }
            if c == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if in_char {
            if c == b'\\' && i + 1 < n {
                i += 2;
                continue;
            }
            if c == b'\'' {
                in_char = false;
            }
            i += 1;
            continue;
        }
        if line_start && (c == b' ' || c == b'\t' || c == b'\r') {
            i += 1;
            continue;
        }
        if line_start && c == b'/' && i + 1 < n && b[i + 1] == b'/' {
            // Comment-style directive (`// #region` / `// #endregion`,
            // the form the generator emits, and `//region` /
            // `//endregion`, the C++ comment style): parse it as a
            // directive.
            let mut j = i + 2;
            while j < n && (b[j] == b' ' || b[j] == b'\t') {
                j += 1;
            }
            if j < n && b[j] == b'#' {
                i = j;
                c = b'#';
            } else if j < n
                && (text[j..].starts_with("region") || text[j..].starts_with("endregion"))
            {
                // Bare `//region` / `//endregion` (no '#'): the word
                // itself starts the directive.
                i = j;
                slash_region = true;
            }
        }
        if line_start && (c == b'#' || slash_region) {
            // Preprocessor directive: parse the word, handle the
            // foldable ones, then skip the whole line (no braces counted
            // inside a directive line).
            let mut j = if slash_region { i } else { i + 1 };
            while j < n && (b[j] == b' ' || b[j] == b'\t') {
                j += 1;
            }
            let ws = j;
            while j < n && b[j].is_ascii_alphabetic() {
                j += 1;
            }
            let word = &text[ws..j];
            let mut rest = String::new();
            if word == "region" || word == "if" || word == "ifdef" || word == "ifndef" {
                let eol = text[j..].find('\n').map(|r| j + r).unwrap_or(n);
                rest = trim2(&text[j..eol]).to_string();
                if rest.len() > 48 {
                    rest.truncate(48);
                }
            }
            if word == "region" {
                let marker = if slash_region { "//region" } else { "#region" };
                region_stack.push((
                    line,
                    if rest.is_empty() {
                        marker.to_string()
                    } else {
                        format!("{} {}", marker, rest)
                    },
                ));
            } else if word == "endregion" {
                if let Some(st) = region_stack.pop() {
                    if line > st.0 {
                        out.push(FoldRegion {
                            start_line: st.0,
                            end_line: line,
                            kind: "region",
                            depth: open_count(&brace_stack, &region_stack, &if_stack),
                            label: st.1,
                        });
                    }
                }
            } else if word == "if" || word == "ifdef" || word == "ifndef" {
                if_stack.push(line);
            } else if word == "endif" {
                if let Some(st) = if_stack.pop() {
                    if line > st {
                        out.push(FoldRegion {
                            start_line: st,
                            end_line: line,
                            kind: "preproc",
                            depth: open_count(&brace_stack, &region_stack, &if_stack),
                            label: format!("#{} {}", word, rest),
                        });
                    }
                }
            }
            // Skip to end of line.
            while i < n && b[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        line_start = false;
        if c == b'/' && i + 1 < n && b[i + 1] == b'/' {
            in_line_comment = true;
            i += 2;
            continue;
        }
        if c == b'/' && i + 1 < n && b[i + 1] == b'*' {
            in_block_comment = true;
            comment_start = line;
            i += 2;
            continue;
        }
        if c == b'"' {
            // Raw string? R"delim( ... )delim" — also u8R/uR/UR/LR.
            let mut raw = false;
            let mut delim = String::new();
            if i >= 1
                && b[i - 1] == b'R'
                && (i < 2
                    || !b[i - 2].is_ascii_alphanumeric()
                    || b[i - 2] == b'u'
                    || b[i - 2] == b'U'
                    || b[i - 2] == b'L')
            {
                let mut p = i + 1;
                while p < n && b[p] != b'(' && b[p] != b'\n' && b[p] != b' ' && b[p] != b'\t' {
                    p += 1;
                }
                if p < n && b[p] == b'(' {
                    raw = true;
                    delim = text[i + 1..p].to_string();
                }
            }
            if raw {
                let close = format!("){}\"", delim);
                match text[i + 1..].find(&close) {
                    None => {
                        // unterminated raw string: rest is string
                        break;
                    }
                    Some(f) => {
                        let f_abs = i + 1 + f;
                        for &ch in &b[i..f_abs + close.len()] {
                            if ch == b'\n' {
                                line += 1;
                            }
                        }
                        i = f_abs + close.len();
                        continue;
                    }
                }
            }
            in_string = true;
            i += 1;
            continue;
        }
        if c == b'\'' {
            // Digit separator (1'000) is not a character literal.
            let sep = i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_');
            if !sep {
                in_char = true;
            }
            i += 1;
            continue;
        }
        if c == b'{' {
            brace_stack.push(line);
            i += 1;
            continue;
        }
        if c == b'}' {
            if let Some(st) = brace_stack.pop() {
                if line > st {
                    let mut label = trim2(&lines[st as usize]).to_string();
                    if label.len() > 48 {
                        label.truncate(48);
                    }
                    out.push(FoldRegion {
                        start_line: st,
                        end_line: line,
                        kind: "brace",
                        depth: open_count(&brace_stack, &region_stack, &if_stack),
                        label,
                    });
                }
            }
            // Unmatched '}': ignored — graceful, no fold, no crash.
            i += 1;
            continue;
        }
        i += 1;
    }
    // Unclosed '{', #region, #if, /* at EOF: dropped, no wrong fold.
    // Depths: recompute properly — a region's depth is the number of
    // other regions strictly containing it.
    let count = out.len();
    for a in 0..count {
        let mut d = 0;
        for o in 0..count {
            if o != a && out[o].start_line < out[a].start_line && out[o].end_line > out[a].end_line
            {
                d += 1;
            }
        }
        out[a].depth = d;
    }
    out.sort_by(|a, b| {
        if a.start_line != b.start_line {
            a.start_line.cmp(&b.start_line)
        } else {
            b.end_line.cmp(&a.end_line) // outermost first at same start
        }
    });
    out
}

/// True when 0-based `line` is strictly inside any region whose start
/// line is in `folded_starts` (start/end lines themselves stay visible).
pub fn codeview_line_hidden(
    line: i32,
    regions: &[FoldRegion],
    folded_starts: &BTreeSet<i32>,
) -> bool {
    regions
        .iter()
        .any(|r| folded_starts.contains(&r.start_line) && line > r.start_line && line < r.end_line)
}

/// 0-based lines that stay visible given the folded start lines.
pub fn codeview_visible_lines(lines: &[String], folded_starts: &BTreeSet<i32>) -> Vec<i32> {
    let regions = codeview_find_regions(lines);
    (0..lines.len() as i32)
        .filter(|l| !codeview_line_hidden(*l, &regions, folded_starts))
        .collect()
}

// ------------------------------------------------------------ widget

/// Automatic variable inspection pane state (see codeview.h).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeViewInspectState {
    NoTarget,
    Running,
    Stopped,
    Exited,
}

/// Breakpoint-toggle callback: (file, 1-based line) -> handled.
pub type BpCallback = Rc<dyn Fn(&str, i32) -> bool>;

struct CodeViewState {
    view: gtk::TextView,
    gutter: gtk::DrawingArea,
    scope_label: gtk::Label,
    vars_store: gtk::ListStore,
    paned: gtk::Paned,
    split_positioned: bool,
    file_path: String,
    lines: Vec<String>,
    regions: Vec<FoldRegion>,
    folded: BTreeSet<i32>,      // 0-based region start lines
    breakpoints: BTreeSet<i32>, // 1-based file lines
    current_line: i32,          // 1-based, 0 = none
    paused_line: i32,           // 1-based, 0 = none (debugger paused here)
    theme: CodeTheme,
    bp_cb: Option<BpCallback>,
    fold_tag: Option<gtk::TextTag>,
    cur_tag: Option<gtk::TextTag>,
    paused_tag: Option<gtk::TextTag>,
    inspect_state: CodeViewInspectState,
    inspect_scope: String,
    inspect_vars: Vec<Variable>,
}

fn parse_hex(s: &str) -> Option<(f64, f64, f64)> {
    let b = s.as_bytes();
    if b.len() != 7 || b[0] != b'#' {
        return None;
    }
    let v = |k: usize| u8::from_str_radix(&s[k..k + 2], 16).ok();
    Some((
        v(1)? as f64 / 255.0,
        v(3)? as f64 / 255.0,
        v(5)? as f64 / 255.0,
    ))
}

fn is_dark_theme(t: &CodeTheme) -> bool {
    match parse_hex(&t.background) {
        Some((r, g, b)) => (0.299 * r + 0.587 * g + 0.114 * b) < 0.5,
        None => false,
    }
}

/// A GtkBox holding a GtkPaned: the code area (gutter + scrolled text
/// view) on top, the inspection pane below the splitter.
/// All line numbers in the widget API are 1-based file lines.
pub struct CodeView {
    state: Rc<RefCell<CodeViewState>>,
    outer: gtk::Box,
}

impl CodeView {
    pub fn new() -> CodeView {
        let outer = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let code_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);

        let gutter = gtk::DrawingArea::new();
        gutter.set_size_request(76, 100);
        gutter.add_events(gdk::EventMask::BUTTON_PRESS_MASK);

        let view = gtk::TextView::new();
        view.set_editable(false);
        view.set_cursor_visible(false);
        view.set_monospace(true);
        view.set_wrap_mode(gtk::WrapMode::None);
        view.set_left_margin(8);

        let scroll = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
        scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
        let inner = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        inner.pack_start(&gutter, false, false, 0);
        inner.pack_start(&view, true, true, 0);
        scroll.add(&inner);
        code_box.pack_start(&scroll, true, true, 0);

        // Inspection pane: scope label + name/type/value list.
        let inspect_frame =
            gtk::Frame::new(Some("Variables in scope \u{2014} automatic inspection"));
        let ivbox = gtk::Box::new(gtk::Orientation::Vertical, 4);
        ivbox.set_margin_top(6);
        ivbox.set_margin_bottom(6);
        ivbox.set_margin_start(6);
        ivbox.set_margin_end(6);
        let scope_label = gtk::Label::new(Some(
            "No target running \u{2014} start the debugger to inspect variables.",
        ));
        scope_label.set_xalign(0.0);
        scope_label.set_ellipsize(pango::EllipsizeMode::End);
        ivbox.pack_start(&scope_label, false, false, 0);
        let vars_store =
            gtk::ListStore::new(&[glib::Type::STRING, glib::Type::STRING, glib::Type::STRING]);
        let vars_view = gtk::TreeView::with_model(&vars_store);
        for (title, col, expand) in [("Name", 0, false), ("Type", 1, false), ("Value", 2, true)] {
            let renderer = gtk::CellRendererText::new();
            let column = gtk::TreeViewColumn::new();
            column.set_title(title);
            gtk::prelude::TreeViewColumnExt::pack_start(&column, &renderer, expand);
            gtk::prelude::TreeViewColumnExt::add_attribute(&column, &renderer, "text", col);
            column.set_expand(expand);
            vars_view.append_column(&column);
        }
        let vscroll = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
        vscroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
        vscroll.set_size_request(-1, 140);
        vscroll.add(&vars_view);
        ivbox.pack_start(&vscroll, true, true, 0);
        inspect_frame.add(&ivbox);
        // Horizontal splitter between the code area and the Variables
        // pane: a GtkPaned (vertical orientation = top/bottom split,
        // horizontal divider bar) the user drags up/down to resize the
        // pane height. The pane keeps its ~140 px initial height.
        let paned = gtk::Paned::new(gtk::Orientation::Vertical);
        paned.pack1(&code_box, true, false);
        paned.pack2(&inspect_frame, false, false);
        outer.pack_start(&paned, true, true, 0);

        let state = Rc::new(RefCell::new(CodeViewState {
            view: view.clone(),
            gutter: gutter.clone(),
            scope_label: scope_label.clone(),
            vars_store: vars_store.clone(),
            paned: paned.clone(),
            split_positioned: false,
            file_path: String::new(),
            lines: Vec::new(),
            regions: Vec::new(),
            folded: BTreeSet::new(),
            breakpoints: BTreeSet::new(),
            current_line: 0,
            paused_line: 0,
            theme: theme_current(),
            bp_cb: None,
            fold_tag: None,
            cur_tag: None,
            paused_tag: None,
            inspect_state: CodeViewInspectState::NoTarget,
            inspect_scope: String::new(),
            inspect_vars: Vec::new(),
        }));

        // Initial split position: once the paned knows its height, put
        // the divider ~160 px from the bottom (the pane's old fixed
        // height); after that the user's drag owns the position.
        {
            let st = Rc::clone(&state);
            paned.connect_size_allocate(move |paned, alloc| {
                let mut s = st.borrow_mut();
                if !s.split_positioned && alloc.height() > 320 {
                    paned.set_position(alloc.height() - 160);
                    s.split_positioned = true;
                }
            });
        }

        // Gutter drawing + clicks.
        {
            let st = Rc::clone(&state);
            gutter.connect_draw(move |gutter, cr| {
                on_gutter_draw(gutter, cr, &st);
                glib::Propagation::Proceed
            });
        }
        {
            let st = Rc::clone(&state);
            gutter.connect_button_press_event(move |_, ev| {
                if ev.button() != 1 {
                    return glib::Propagation::Proceed;
                }
                let (x, y) = ev.position();
                let ln = gutter_line_at_y(&st, y);
                if ln < 0 {
                    return glib::Propagation::Proceed;
                }
                if x < 18.0 {
                    if region_starts_at(&st, ln) {
                        toggle_fold_line(&st, ln);
                    }
                } else {
                    toggle_bp_line(&st, ln + 1);
                }
                glib::Propagation::Stop
            });
        }
        {
            let g = gutter.clone();
            view.connect_size_allocate(move |_, alloc| {
                g.set_size_request(76, alloc.height());
            });
        }
        {
            let g = gutter.clone();
            scroll
                .vadjustment()
                .connect_value_changed(move |_| g.queue_draw());
        }

        CodeView { state, outer }
    }

    pub fn widget(&self) -> gtk::Box {
        self.outer.clone()
    }

    pub fn text_view(&self) -> gtk::TextView {
        self.state.borrow().view.clone()
    }

    pub fn set_text(&self, text: &str, file_path: &str) {
        let theme = {
            let mut st = self.state.borrow_mut();
            st.file_path = file_path.to_string();
            st.lines = codeview_split_lines(text);
            st.regions = codeview_find_regions(&st.lines);
            st.folded.clear();
            st.breakpoints.clear();
            st.current_line = 0;
            st.paused_line = 0; // new file: no paused line until the next stop
            st.theme.clone()
        };
        let buf = self.state.borrow().view.buffer().expect("text buffer");
        buf.set_text(text);
        let table = buf.tag_table().expect("tag table");
        {
            let mut st = self.state.borrow_mut();
            st.fold_tag = Some(match table.lookup("theme-fold-hidden") {
                Some(t) => t,
                None => {
                    let tag = gtk::TextTag::new(Some("theme-fold-hidden"));
                    tag.set_property("invisible", true);
                    table.add(&tag);
                    tag
                }
            });
            st.cur_tag = Some(match table.lookup("theme-current-line") {
                Some(t) => {
                    t.set_property("background", theme.current_line.as_str());
                    t
                }
                None => {
                    let tag = gtk::TextTag::new(Some("theme-current-line"));
                    tag.set_property("background", theme.current_line.as_str());
                    table.add(&tag);
                    tag
                }
            });
            ensure_paused_tag(&mut st, &buf);
        }
        theme_highlight_buffer(&buf, &theme);
        theme_apply_to_view(self.state.borrow().view.upcast_ref(), &theme);
        apply_folds(&self.state);
        queue_redraw(&self.state);
    }

    pub fn file_path(&self) -> String {
        self.state.borrow().file_path.clone()
    }

    pub fn line_count(&self) -> i32 {
        // File lines, not the buffer count: a trailing newline makes the
        // buffer report one extra empty line.
        self.state.borrow().lines.len() as i32
    }

    pub fn set_theme(&self, theme: &CodeTheme) {
        let buf = self.state.borrow().view.buffer().expect("text buffer");
        {
            let mut st = self.state.borrow_mut();
            st.theme = theme.clone();
            if let Some(tag) = &st.cur_tag {
                tag.set_property("background", &theme.current_line);
            }
            ensure_paused_tag(&mut st, &buf);
        }
        apply_line_marks(&self.state);
        theme_highlight_buffer(&buf, theme);
        theme_apply_to_view(self.state.borrow().view.upcast_ref(), theme);
        queue_redraw(&self.state);
    }

    pub fn theme(&self) -> CodeTheme {
        self.state.borrow().theme.clone()
    }

    pub fn set_current_line(&self, line_1based: i32) {
        self.state.borrow_mut().current_line = line_1based;
        apply_line_marks(&self.state);
        queue_redraw(&self.state);
    }

    pub fn current_line(&self) -> i32 {
        self.state.borrow().current_line
    }

    pub fn set_paused_line(&self, line_1based: i32) {
        self.state.borrow_mut().paused_line = line_1based;
        apply_line_marks(&self.state);
        queue_redraw(&self.state);
        if line_1based >= 1 {
            let st = self.state.borrow();
            let buf = st.view.buffer().expect("text buffer");
            if line_1based <= buf.line_count() {
                let mut it = buf.iter_at_line(line_1based - 1);
                st.view.scroll_to_iter(&mut it, 0.0, true, 0.0, 0.5);
            }
        }
    }

    pub fn paused_line(&self) -> i32 {
        self.state.borrow().paused_line
    }

    pub fn set_inspection(
        &self,
        state: CodeViewInspectState,
        scope_label: &str,
        vars: &[Variable],
    ) {
        {
            let mut st = self.state.borrow_mut();
            st.inspect_state = state;
            st.inspect_scope = scope_label.to_string();
            st.inspect_vars = vars.to_vec();
        }
        refresh_inspection_ui(&self.state);
    }

    pub fn inspection_state(&self) -> CodeViewInspectState {
        self.state.borrow().inspect_state
    }

    /// Current divider position of the code / Variables-in-scope
    /// splitter (pixels from the top of the code view).
    pub fn inspection_split_position(&self) -> i32 {
        self.state.borrow().paned.position()
    }

    /// Move the code / Variables-in-scope splitter.
    pub fn set_inspection_split_position(&self, pos: i32) {
        self.state.borrow().paned.set_position(pos);
    }

    pub fn inspection_scope(&self) -> String {
        self.state.borrow().inspect_scope.clone()
    }

    pub fn inspection_vars(&self) -> Vec<Variable> {
        self.state.borrow().inspect_vars.clone()
    }

    pub fn set_breakpoint_callback(&self, cb: BpCallback) {
        self.state.borrow_mut().bp_cb = Some(cb);
    }

    pub fn set_breakpoint_lines(&self, lines_1based: &BTreeSet<i32>) {
        self.state.borrow_mut().breakpoints = lines_1based.clone();
        queue_redraw(&self.state);
    }

    pub fn breakpoint_lines(&self) -> BTreeSet<i32> {
        self.state.borrow().breakpoints.clone()
    }

    pub fn regions(&self) -> Vec<FoldRegion> {
        self.state.borrow().regions.clone()
    }

    pub fn toggle_fold_at(&self, line_1based: i32) -> bool {
        let line0 = line_1based - 1;
        if !region_starts_at(&self.state, line0) {
            return false;
        }
        toggle_fold_line(&self.state, line0);
        true
    }

    pub fn is_folded(&self, line_1based: i32) -> bool {
        self.state.borrow().folded.contains(&(line_1based - 1))
    }

    /// Test helper: simulate a gutter click at a file line. `in_fold_zone`
    /// mimics clicking the [-]/[+] marker column.
    pub fn gutter_click(&self, line_1based: i32, in_fold_zone: bool) {
        let line0 = line_1based - 1;
        if in_fold_zone && region_starts_at(&self.state, line0) {
            toggle_fold_line(&self.state, line0);
        } else if !in_fold_zone {
            toggle_bp_line(&self.state, line_1based);
        }
    }

    pub fn toggle_breakpoint_at(&self, line_1based: i32) {
        toggle_bp_line(&self.state, line_1based);
    }
}

impl Default for CodeView {
    fn default() -> Self {
        Self::new()
    }
}

fn region_starts_at(state: &Rc<RefCell<CodeViewState>>, line0: i32) -> bool {
    state.borrow().regions.iter().any(|r| r.start_line == line0)
}

/// Buffer line (0-based) at a gutter y in widget coordinates; -1 if none.
fn gutter_line_at_y(state: &Rc<RefCell<CodeViewState>>, y: f64) -> i32 {
    let st = state.borrow();
    let buf = match st.view.buffer() {
        Some(b) => b,
        None => return -1,
    };
    let count = buf.line_count();
    for ln in 0..count {
        let it = buf.iter_at_line(ln);
        let (ly, lh) = st.view.line_yrange(&it);
        if lh > 0 && (y as i32) >= ly && (y as i32) < ly + lh {
            return ln;
        }
    }
    -1
}

fn toggle_fold_line(state: &Rc<RefCell<CodeViewState>>, line0: i32) {
    if !region_starts_at(state, line0) {
        return;
    }
    {
        let mut st = state.borrow_mut();
        if st.folded.contains(&line0) {
            st.folded.remove(&line0);
        } else {
            st.folded.insert(line0);
        }
    }
    apply_folds(state);
    queue_redraw(state);
}

fn toggle_bp_line(state: &Rc<RefCell<CodeViewState>>, line1: i32) {
    let now_set = {
        let st = state.borrow();
        match &st.bp_cb {
            Some(cb) => cb(&st.file_path, line1),
            None => !st.breakpoints.contains(&line1),
        }
    };
    {
        let mut st = state.borrow_mut();
        if now_set {
            st.breakpoints.insert(line1);
        } else {
            st.breakpoints.remove(&line1);
        }
    }
    queue_redraw(state);
}

fn queue_redraw(state: &Rc<RefCell<CodeViewState>>) {
    let st = state.borrow();
    st.gutter.queue_draw();
    st.view.queue_draw();
}

fn apply_folds(state: &Rc<RefCell<CodeViewState>>) {
    let st = state.borrow();
    let Some(buf) = st.view.buffer() else { return };
    let Some(fold_tag) = st.fold_tag.clone() else {
        return;
    };
    let (a, b) = buf.bounds();
    buf.remove_tag(&fold_tag, &a, &b);
    for start in st.folded.iter() {
        for r in st.regions.iter() {
            if r.start_line != *start {
                continue;
            }
            if r.end_line <= r.start_line + 1 {
                continue; // nothing to hide
            }
            let sa = buf.iter_at_line(r.start_line + 1);
            let sb = buf.iter_at_line(r.end_line);
            buf.apply_tag(&fold_tag, &sa, &sb);
        }
    }
}

// (Re)apply the current-line and paused-line tags. The paused tag has
// higher priority than the current-line tag, so when both mark the same
// line the red paused background wins.
fn apply_line_marks(state: &Rc<RefCell<CodeViewState>>) {
    let st = state.borrow();
    let Some(buf) = st.view.buffer() else { return };
    let (a, b) = buf.bounds();
    if let Some(tag) = &st.cur_tag {
        buf.remove_tag(tag, &a, &b);
    }
    if let Some(tag) = &st.paused_tag {
        buf.remove_tag(tag, &a, &b);
    }
    let apply_one = |tag: &Option<gtk::TextTag>, line1: i32| {
        let Some(tag) = tag else { return };
        if line1 < 1 || line1 > buf.line_count() {
            return;
        }
        let sa = buf.iter_at_line(line1 - 1);
        let sb = if line1 < buf.line_count() {
            buf.iter_at_line(line1)
        } else {
            buf.end_iter()
        };
        buf.apply_tag(tag, &sa, &sb);
    };
    apply_one(&st.cur_tag, st.current_line);
    if let Some(tag) = &st.paused_tag {
        if st.paused_line >= 1 {
            let table = buf.tag_table().expect("tag table");
            tag.set_priority(table.size() - 1);
        }
    }
    apply_one(&st.paused_tag, st.paused_line);
}

/// The paused-line tag: solid red background, white text — readable on
/// any theme. Created (or re-pointed) whenever the buffer's tags are
/// (re)built.
fn ensure_paused_tag(st: &mut CodeViewState, buf: &gtk::TextBuffer) {
    let table = buf.tag_table().expect("tag table");
    let tag = match table.lookup("theme-paused-line") {
        Some(t) => {
            t.set_property("background", "#c00000");
            t.set_property("foreground", "white");
            t
        }
        None => {
            let tag = gtk::TextTag::new(Some("theme-paused-line"));
            tag.set_property("background", "#c00000");
            tag.set_property("foreground", "white");
            table.add(&tag);
            tag
        }
    };
    // Outrank every other tag on the line: top priority in the table is
    // always valid.
    tag.set_priority(table.size() - 1);
    st.paused_tag = Some(tag);
}

// Repaint the inspection pane from the stored snapshot. While the
// target runs the pane shows the running state and NO values, so stale
// locals are never presented as current.
fn refresh_inspection_ui(state: &Rc<RefCell<CodeViewState>>) {
    let st = state.borrow();
    let scope = match st.inspect_state {
        CodeViewInspectState::NoTarget => {
            "No target running \u{2014} start the debugger to inspect variables.".to_string()
        }
        CodeViewInspectState::Running => {
            "Running \u{2014} variables will appear when the target stops.".to_string()
        }
        CodeViewInspectState::Stopped => {
            if st.inspect_scope.is_empty() {
                "Stopped.".to_string()
            } else {
                st.inspect_scope.clone()
            }
        }
        CodeViewInspectState::Exited => {
            if st.inspect_scope.is_empty() {
                "Target exited.".to_string()
            } else {
                st.inspect_scope.clone()
            }
        }
    };
    st.scope_label.set_text(&scope);
    st.vars_store.clear();
    if st.inspect_state == CodeViewInspectState::Stopped {
        if st.inspect_vars.is_empty() {
            let it = st.vars_store.append();
            st.vars_store
                .set_value(&it, 0, &glib::ToValue::to_value("(no locals in scope)"));
            st.vars_store
                .set_value(&it, 1, &glib::ToValue::to_value(""));
            st.vars_store
                .set_value(&it, 2, &glib::ToValue::to_value(""));
        } else {
            for v in st.inspect_vars.iter() {
                let it = st.vars_store.append();
                st.vars_store
                    .set_value(&it, 0, &glib::ToValue::to_value(&v.name));
                st.vars_store
                    .set_value(&it, 1, &glib::ToValue::to_value(&v.typ));
                st.vars_store
                    .set_value(&it, 2, &glib::ToValue::to_value(&v.value));
            }
        }
    }
}

fn on_gutter_draw(
    gutter: &gtk::DrawingArea,
    cr: &cairo::Context,
    state: &Rc<RefCell<CodeViewState>>,
) {
    let st = state.borrow();
    let alloc = gutter.allocation();
    let dark = is_dark_theme(&st.theme);
    if dark {
        cr.set_source_rgb(0.17, 0.17, 0.17);
    } else {
        cr.set_source_rgb(0.93, 0.93, 0.93);
    }
    cr.rectangle(0.0, 0.0, alloc.width() as f64, alloc.height() as f64);
    let _ = cr.fill();
    // Divider between gutter and code.
    let dv = if dark { 0.35 } else { 0.75 };
    cr.set_source_rgb(dv, dv, dv);
    cr.rectangle((alloc.width() - 1) as f64, 0.0, 1.0, alloc.height() as f64);
    let _ = cr.fill();

    let (fr, fg, fb) = parse_hex(&st.theme.foreground).unwrap_or((0.2, 0.2, 0.2));
    let (cr_, cg, cb) = parse_hex(&st.theme.current_line).unwrap_or((0.9, 0.9, 0.9));

    let Some(buf) = st.view.buffer() else { return };
    let count = buf.line_count();
    cr.select_font_face(
        "monospace",
        cairo::FontSlant::Normal,
        cairo::FontWeight::Normal,
    );
    cr.set_font_size(11.0);
    for ln in 0..count {
        let it = buf.iter_at_line(ln);
        let (y, h) = st.view.line_yrange(&it);
        if h <= 0 {
            continue; // folded away
        }
        let paused = st.paused_line == ln + 1;
        if paused {
            // Red gutter strip to match the red paused-line background.
            cr.set_source_rgb(0.75, 0.0, 0.0);
            cr.rectangle(0.0, y as f64, alloc.width() as f64, h as f64);
            let _ = cr.fill();
            // White right-pointing execution arrow (Lazarus-style).
            let yc = y as f64 + h as f64 / 2.0;
            cr.set_source_rgb(1.0, 1.0, 1.0);
            cr.move_to(14.0, yc - 5.0);
            cr.line_to(14.0, yc + 5.0);
            cr.line_to(22.0, yc);
            cr.close_path();
            let _ = cr.fill();
        } else if st.current_line == ln + 1 {
            cr.set_source_rgb(cr_, cg, cb);
            cr.rectangle(0.0, y as f64, alloc.width() as f64, h as f64);
            let _ = cr.fill();
        }
        let is_start = st.regions.iter().any(|r| r.start_line == ln);
        if is_start {
            let folded = st.folded.contains(&ln);
            let gv = if dark { 0.75 } else { 0.4 };
            cr.set_source_rgb(gv, gv, gv);
            cr.rectangle(3.0, y as f64 + (h as f64 - 12.0) / 2.0, 12.0, 12.0);
            let _ = cr.stroke();
            cr.move_to(6.0, y as f64 + (h as f64 - 12.0) / 2.0 + 9.0);
            let _ = cr.show_text(if folded { "+" } else { "-" });
        }
        if st.breakpoints.contains(&(ln + 1)) {
            cr.set_source_rgb(0.88, 0.11, 0.14);
            cr.arc(
                26.0,
                y as f64 + h as f64 / 2.0,
                5.0,
                0.0,
                2.0 * std::f64::consts::PI,
            );
            let _ = cr.fill();
        }
        let num = format!("{}", ln + 1);
        let ext = cr
            .text_extents(&num)
            .unwrap_or_else(|_| cairo::TextExtents::new(0.0, 0.0, 0.0, 0.0, 0.0, 0.0));
        if paused {
            cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
        } else {
            cr.set_source_rgba(fr, fg, fb, 0.65);
        }
        cr.move_to(
            alloc.width() as f64 - 6.0 - ext.width(),
            y as f64 + h as f64 - 4.0,
        );
        let _ = cr.show_text(&num);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fold_lines() -> Vec<String> {
        vec![
            "#region Outer".to_string(),
            "class Foo {".to_string(),
            "  void bar() {".to_string(),
            "    if (x) {".to_string(),
            "      work();".to_string(),
            "    }".to_string(),
            "    /* multi".to_string(),
            "       line */".to_string(),
            "  }".to_string(),
            "};".to_string(),
            "#endregion".to_string(),
            "#if DEBUG".to_string(),
            "int d = 1;".to_string(),
            "#endif".to_string(),
            "}".to_string(),
            "int leftover() {".to_string(),
            "  return 1;".to_string(),
        ]
    }

    #[test]
    fn split_lines_cases() {
        assert_eq!(codeview_split_lines(""), Vec::<String>::new());
        assert_eq!(codeview_split_lines("a\nb\n"), vec!["a", "b"]);
        assert_eq!(codeview_split_lines("a\nb"), vec!["a", "b"]);
        assert_eq!(codeview_split_lines("a\r\nb\r\n"), vec!["a", "b"]);
        assert_eq!(codeview_split_lines("a\n"), vec!["a"]);
    }

    #[test]
    fn regions_sample() {
        let flines = fold_lines();
        let regs = codeview_find_regions(&flines);
        assert_eq!(regs.len(), 6, "regs: {:?}", regs);
        let has_region = |st: i32, en: i32, kind: &str| {
            regs.iter()
                .any(|r| r.start_line == st && r.end_line == en && r.kind == kind)
        };
        assert!(has_region(0, 10, "region"));
        assert!(has_region(1, 9, "brace"));
        assert!(has_region(2, 8, "brace"));
        assert!(has_region(3, 5, "brace"));
        assert!(has_region(6, 7, "comment"));
        assert!(has_region(11, 13, "preproc"));
        let mut depth_of = [-1i32; 17];
        for r in &regs {
            depth_of[r.start_line as usize] = r.depth;
        }
        assert_eq!(depth_of[0], 0);
        assert_eq!(depth_of[1], 1);
        assert_eq!(depth_of[2], 2);
        assert_eq!(depth_of[3], 3);
        assert_eq!(depth_of[6], 3);
        assert_eq!(depth_of[11], 0);
        // No region starts at the extra close (14) or the unclosed brace (15).
        assert!(!regs
            .iter()
            .any(|r| r.start_line == 14 || r.start_line == 15));
        // A brace inside a string / comment opens no fold.
        let trick = vec![
            "const char* s = \"{\";".to_string(),
            "/* { */".to_string(),
            "int ok() {".to_string(),
            "  return 0;".to_string(),
            "}".to_string(),
        ];
        let tregs = codeview_find_regions(&trick);
        assert_eq!(tregs.len(), 1);
        assert_eq!(tregs[0].start_line, 2);
        assert_eq!(tregs[0].end_line, 4);
        // Single-line block: nothing to fold.
        assert!(codeview_find_regions(&["int f() { return 0; }".to_string()]).is_empty());
        // Comment-style region markers fold like bare #region.
        let clines = vec![
            "    // #region Widget".to_string(),
            "    int x = 1;".to_string(),
            "    // #endregion".to_string(),
            "    // #region Open".to_string(),
            "    int y = 2;".to_string(),
            "const char* s = \"// #region nope\";".to_string(),
        ];
        let cregs = codeview_find_regions(&clines);
        assert_eq!(cregs.len(), 1);
        assert_eq!(cregs[0].start_line, 0);
        assert_eq!(cregs[0].end_line, 2);
        assert_eq!(cregs[0].kind, "region");
    }

    #[test]
    fn visible_lines_sample() {
        let flines = fold_lines();
        let mut folded = BTreeSet::new();
        folded.insert(0);
        let vis = codeview_visible_lines(&flines, &folded);
        assert_eq!(vis.len(), 8);
        assert_eq!(vis[0], 0);
        assert_eq!(vis[1], 10);
        let mut folded = BTreeSet::new();
        folded.insert(2);
        assert_eq!(codeview_visible_lines(&flines, &folded).len(), 12);
        let mut folded = BTreeSet::new();
        folded.insert(0);
        folded.insert(2);
        assert_eq!(codeview_visible_lines(&flines, &folded).len(), 8);
        let mut folded = BTreeSet::new();
        folded.insert(3);
        let vis = codeview_visible_lines(&flines, &folded);
        assert_eq!(vis.len(), 16);
        assert_eq!(vis[3], 3);
        assert_eq!(vis[4], 5);
    }
}
