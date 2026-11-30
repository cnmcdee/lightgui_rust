//! XSpreadsheet — port of `widgets/components/XSpreadsheet/XSpreadsheet.h`
//! (2,428 lines).
//!
//! A spreadsheet grid: cells with text / number / formula (`=...`),
//! a recursive-descent formula engine (`SUM` / `AVG` / `MIN` / `MAX` /
//! `COUNT` over ranges, cell references, circular-reference detection),
//! frozen rows/columns, scrolling, column resize, selection ranges,
//! copy as TSV, sort by column, and in-cell editing. The demo data is
//! the C++ constructor's (Part/Qty/Price/Total, 5 rows, `=SUM(D2:D6)`
//! grand total and `=AVG(D2:D6)` average line).

use std::collections::HashSet;

use xframe_core::draw::draw_text_at;
use xframe_core::{DrawTarget, Srgb, StyleManager};

use crate::state::{button, Key, Rect, WidgetState};
use crate::widget::{resolve_style, Archetype, Widget};

/// One cell (C++ `XSpreadsheet::Cell`).
#[derive(Debug, Clone)]
pub struct Cell {
    /// What the user typed.
    pub text: String,
    /// Computed value (number or formula).
    pub value: f64,
    /// Text parses as a number.
    pub is_number: bool,
    /// Text starts with '='.
    pub is_formula: bool,
    /// Formula failed (bad ref / cycle / parse).
    pub error: bool,
}

impl Default for Cell {
    fn default() -> Cell {
        Cell {
            text: String::new(),
            value: 0.0,
            is_number: false,
            is_formula: false,
            error: false,
        }
    }
}

/// The spreadsheet widget.
pub struct XSpreadsheet {
    pub state: WidgetState,
    pub kind: String,
    pub cols: i32,
    pub rows: i32,
    pub cells: Vec<Vec<Cell>>,
    pub col_widths: Vec<i32>,
    pub row_height: i32,
    pub header_w: i32,
    pub header_h: i32,
    pub active_col: i32,
    pub active_row: i32,
    pub sel_col: i32,
    pub sel_row: i32,
    pub selecting: bool,
    pub scroll_col: i32,
    pub scroll_row: i32,
    pub frozen_cols: i32,
    pub frozen_rows: i32,
    pub editing: bool,
    pub edit_text: String,
    pub edit_cursor: usize,
    pub resizing_col: i32,
    pub resize_start_x: i32,
    pub resize_start_w: i32,
    pub clipboard: String,
    pub on_cell_change: Option<Box<dyn FnMut(i32, i32)>>,
    pub on_select_cell: Option<Box<dyn FnMut(i32, i32)>>,
    /// Grid colours (were hardcoded literals in `draw`).
    pub background_color: Srgb,
    pub grid_color: Srgb,
    pub header_fill_color: Srgb,
    pub active_fill_color: Srgb,
    pub selection_fill_color: Srgb,
    /// Default column width for new columns (C++ `XSpreadsheet`).
    pub default_col_width: i32,
    /// Grid line width in pixels.
    pub grid_line_width: i32,
}

impl XSpreadsheet {
    pub fn new(name: &str, x: i32, y: i32, w: i32, h: i32) -> XSpreadsheet {
        XSpreadsheet::new_widget(name, "XSpreadsheet", x, y, w, h)
    }

    /// Factory signature (name, kind, bounds), as the registry calls it.
    pub fn new_widget(name: &str, kind: &str, x: i32, y: i32, w: i32, h: i32) -> XSpreadsheet {
        let mut state = WidgetState::new(name, x, y, w, h);
        state.text = "Spreadsheet".to_string();
        let cols = 12;
        let rows = 40;
        let mut ss = XSpreadsheet {
            state,
            kind: kind.to_string(),
            cols,
            rows,
            cells: vec![vec![Cell::default(); rows as usize]; cols as usize],
            col_widths: vec![84; cols as usize],
            row_height: 20,
            header_w: 46,
            header_h: 22,
            active_col: 0,
            active_row: 0,
            sel_col: 0,
            sel_row: 0,
            selecting: false,
            scroll_col: 0,
            scroll_row: 0,
            frozen_cols: 1,
            frozen_rows: 0,
            editing: false,
            edit_text: String::new(),
            edit_cursor: 0,
            resizing_col: -1,
            resize_start_x: 0,
            resize_start_w: 0,
            clipboard: String::new(),
            on_cell_change: None,
            on_select_cell: None,
            background_color: Srgb::new(255, 255, 255),
            grid_color: Srgb::new(205, 205, 205),
            header_fill_color: Srgb::new(232, 232, 232),
            active_fill_color: Srgb::new(198, 220, 245),
            selection_fill_color: Srgb::new(220, 235, 250),
            default_col_width: 84,
            grid_line_width: 1,
        };
        // Demo data (C++ constructor).
        ss.set_cell_text(0, 0, "Part");
        ss.set_cell_text(1, 0, "Qty");
        ss.set_cell_text(2, 0, "Price");
        ss.set_cell_text(3, 0, "Total");
        let parts = ["Widget", "Gadget", "Sprocket", "Gizmo", "Doohickey"];
        let qty = ["12", "5", "40", "8", "3"];
        let price = ["9.50", "24.00", "3.75", "15.20", "49.99"];
        for i in 0..5 {
            ss.set_cell_text(0, i + 1, parts[i as usize]);
            ss.set_cell_text(1, i + 1, qty[i as usize]);
            ss.set_cell_text(2, i + 1, price[i as usize]);
            ss.set_cell_text(3, i + 1, &format!("=B{}*C{}", i + 2, i + 2));
        }
        ss.set_cell_text(0, 6, "Grand total");
        ss.set_cell_text(3, 6, "=SUM(D2:D6)");
        ss.set_cell_text(0, 7, "Average line");
        ss.set_cell_text(3, 7, "=AVG(D2:D6)");
        ss.recalculate();
        ss
    }

    fn in_bounds(&self, col: i32, row: i32) -> bool {
        col >= 0 && col < self.cols && row >= 0 && row < self.rows
    }

    pub fn set_size(&mut self, cols: i32, rows: i32) {
        if cols <= 0 || rows <= 0 {
            return;
        }
        self.cols = cols;
        self.rows = rows;
        self.cells = vec![vec![Cell::default(); rows as usize]; cols as usize];
        self.col_widths = vec![84; cols as usize];
        self.active_col = 0;
        self.active_row = 0;
        self.sel_col = 0;
        self.sel_row = 0;
    }

    pub fn set_col_width(&mut self, col: i32, w: i32) {
        if col >= 0 && (col as usize) < self.col_widths.len() {
            self.col_widths[col as usize] = w.max(24);
        }
    }

    pub fn get_col_width(&self, col: i32) -> i32 {
        if col >= 0 && (col as usize) < self.col_widths.len() {
            self.col_widths[col as usize]
        } else {
            0
        }
    }

    pub fn set_frozen_rows(&mut self, n: i32) {
        self.frozen_rows = n.max(0);
    }

    pub fn set_frozen_cols(&mut self, n: i32) {
        self.frozen_cols = n.max(0);
    }

    /// Grid colours (defaults are the values `draw` hardcoded before).
    pub fn get_background_color(&self) -> Srgb {
        self.background_color
    }
    pub fn set_background_color(&mut self, c: Srgb) {
        self.background_color = c;
    }
    pub fn get_grid_color(&self) -> Srgb {
        self.grid_color
    }
    pub fn set_grid_color(&mut self, c: Srgb) {
        self.grid_color = c;
    }
    pub fn get_header_fill_color(&self) -> Srgb {
        self.header_fill_color
    }
    pub fn set_header_fill_color(&mut self, c: Srgb) {
        self.header_fill_color = c;
    }
    pub fn get_active_fill_color(&self) -> Srgb {
        self.active_fill_color
    }
    pub fn set_active_fill_color(&mut self, c: Srgb) {
        self.active_fill_color = c;
    }
    pub fn get_selection_fill_color(&self) -> Srgb {
        self.selection_fill_color
    }
    pub fn set_selection_fill_color(&mut self, c: Srgb) {
        self.selection_fill_color = c;
    }
    pub fn get_row_height(&self) -> i32 {
        self.row_height
    }
    pub fn set_row_height(&mut self, h: i32) {
        self.row_height = h.max(1);
    }
    pub fn get_default_col_width(&self) -> i32 {
        self.default_col_width
    }
    pub fn set_default_col_width(&mut self, w: i32) {
        self.default_col_width = w.max(1);
        self.col_widths = vec![self.default_col_width; self.cols as usize];
    }
    pub fn get_grid_line_width(&self) -> i32 {
        self.grid_line_width
    }
    pub fn set_grid_line_width(&mut self, w: i32) {
        self.grid_line_width = w.max(1);
    }
    pub fn get_frozen_rows(&self) -> i32 {
        self.frozen_rows
    }
    pub fn get_frozen_cols(&self) -> i32 {
        self.frozen_cols
    }
    pub fn get_active_cell(&self) -> (i32, i32) {
        (self.active_col, self.active_row)
    }

    /// C++ `col_name`: 0 -> "A", 25 -> "Z", 26 -> "AA".
    pub fn col_name(col: i32) -> String {
        let mut s = String::new();
        let mut c = col;
        loop {
            s.insert(0, (b'A' + (c % 26) as u8) as char);
            c = c / 26 - 1;
            if c < 0 {
                break;
            }
        }
        s
    }

    /// C++ `parse_ref`: parse `A1` at `pos`, advancing `pos` past it.
    pub fn parse_ref(s: &str, pos: &mut usize) -> Option<(i32, i32)> {
        let b = s.as_bytes();
        let mut i = *pos;
        let mut col: i32 = 0;
        let mut any_letter = false;
        while i < b.len() && b[i].is_ascii_alphabetic() {
            col = col * 26 + (b[i].to_ascii_uppercase() - b'A' + 1) as i32;
            i += 1;
            any_letter = true;
        }
        if !any_letter {
            return None;
        }
        col -= 1;
        let mut row: i32 = 0;
        let mut any_digit = false;
        while i < b.len() && b[i].is_ascii_digit() {
            row = row * 10 + (b[i] - b'0') as i32;
            i += 1;
            any_digit = true;
        }
        if !any_digit {
            return None;
        }
        row -= 1;
        *pos = i;
        Some((col, row))
    }

    pub fn set_cell_text(&mut self, col: i32, row: i32, text: &str) {
        if !self.in_bounds(col, row) {
            return;
        }
        let c = &mut self.cells[col as usize][row as usize];
        c.text = text.to_string();
        c.is_formula = !text.is_empty() && text.starts_with('=');
        c.error = false;
        if !c.is_formula {
            // C++ strtod: a number iff the whole text parses.
            match text.parse::<f64>() {
                Ok(v) if !text.trim().is_empty() => {
                    c.value = v;
                    c.is_number = true;
                }
                _ => {
                    c.value = 0.0;
                    c.is_number = false;
                }
            }
        }
    }

    pub fn get_cell_text(&self, col: i32, row: i32) -> &str {
        if !self.in_bounds(col, row) {
            return "";
        }
        &self.cells[col as usize][row as usize].text
    }

    pub fn get_cell_value(&self, col: i32, row: i32) -> f64 {
        if !self.in_bounds(col, row) {
            return 0.0;
        }
        self.cells[col as usize][row as usize].value
    }

    /// C++ `get_cell_display`: "" for empty, "#ERR" for a failed formula,
    /// else the formatted number, else the text.
    pub fn get_cell_display(&self, col: i32, row: i32) -> String {
        if !self.in_bounds(col, row) {
            return String::new();
        }
        let c = &self.cells[col as usize][row as usize];
        if c.text.is_empty() {
            return String::new();
        }
        if c.is_formula {
            if c.error {
                return "#ERR".to_string();
            }
            return Self::format_number(c.value);
        }
        if c.is_number {
            return Self::format_number(c.value);
        }
        c.text.clone()
    }

    /// C++ `format_number`: integers print as integers (when |v| < 1e15),
    /// else fixed 6 decimals with trailing zeros stripped.
    pub fn format_number(v: f64) -> String {
        if (v - v.round()).abs() < 1e-9 && v.abs() < 1e15 {
            return format!("{}", v.round() as i64);
        }
        let s = format!("{v:.6}");
        let s = s.trim_end_matches('0').trim_end_matches('.');
        if s.is_empty() || s == "-" {
            "0".to_string()
        } else {
            s.to_string()
        }
    }

    pub fn set_active_cell(&mut self, col: i32, row: i32) {
        self.active_col = col.clamp(0, self.cols - 1);
        self.active_row = row.clamp(0, self.rows - 1);
        self.sel_col = self.active_col;
        self.sel_row = self.active_row;
        self.ensure_visible(self.active_col, self.active_row);
    }

    /// C++ `sort_by_column`: stable sort of all rows by one column
    /// (numbers numerically, else lexicographically), then recalculate.
    pub fn sort_by_column(&mut self, col: i32, ascending: bool) {
        if col < 0 || col >= self.cols || self.rows < 2 {
            return;
        }
        let mut order: Vec<i32> = (0..self.rows).collect();
        order.sort_by(|&a, &b| {
            let ca = &self.cells[col as usize][a as usize];
            let cb = &self.cells[col as usize][b as usize];
            let cmp = if ca.is_number && cb.is_number {
                ca.value.partial_cmp(&cb.value).unwrap_or(std::cmp::Ordering::Equal)
            } else {
                ca.text.cmp(&cb.text)
            };
            if ascending {
                cmp
            } else {
                cmp.reverse()
            }
        });
        let mut next = self.cells.clone();
        for c in 0..self.cols as usize {
            for r in 0..self.rows as usize {
                next[c][r] = self.cells[c][order[r] as usize].clone();
            }
        }
        self.cells = next;
        self.recalculate();
    }

    /// C++ `copy_selection`: the selection as TSV (display values).
    pub fn copy_selection(&mut self) -> String {
        let c0 = self.active_col.min(self.sel_col);
        let c1 = self.active_col.max(self.sel_col);
        let r0 = self.active_row.min(self.sel_row);
        let r1 = self.active_row.max(self.sel_row);
        let mut out = String::new();
        for r in r0..=r1 {
            for c in c0..=c1 {
                if c > c0 {
                    out.push('\t');
                }
                out.push_str(&self.get_cell_display(c, r));
            }
            if r < r1 {
                out.push('\n');
            }
        }
        self.clipboard = out.clone();
        out
    }

    pub fn get_clipboard(&self) -> &str {
        &self.clipboard
    }

    // -- formula engine --

    pub fn recalculate(&mut self) {
        let mut visiting = HashSet::new();
        let mut done = HashSet::new();
        for c in 0..self.cols {
            for r in 0..self.rows {
                if self.cells[c as usize][r as usize].is_formula {
                    self.eval_cell(c, r, &mut visiting, &mut done);
                }
            }
        }
    }

    fn cell_key(col: i32, row: i32) -> i64 {
        col as i64 * 1_000_000 + row as i64
    }

    pub fn eval_cell(
        &mut self,
        col: i32,
        row: i32,
        visiting: &mut HashSet<i64>,
        done: &mut HashSet<i64>,
    ) -> f64 {
        if !self.in_bounds(col, row) {
            return 0.0;
        }
        let is_formula = self.cells[col as usize][row as usize].is_formula;
        if !is_formula {
            let c = &self.cells[col as usize][row as usize];
            return if c.is_number { c.value } else { 0.0 };
        }
        let key = Self::cell_key(col, row);
        if done.contains(&key) {
            return self.cells[col as usize][row as usize].value;
        }
        if visiting.contains(&key) {
            // Circular reference.
            self.cells[col as usize][row as usize].error = true;
            return 0.0;
        }
        visiting.insert(key);
        let text = self.cells[col as usize][row as usize].text.clone();
        let mut p = Parser {
            text: &text,
            pos: 1, // skip '='
        };
        let mut ok = true;
        let v = p.parse_expr(self, visiting, done, &mut ok);
        if p.pos < text.len() {
            ok = false; // trailing junk
        }
        let c = &mut self.cells[col as usize][row as usize];
        c.error = !ok;
        c.value = if ok { v } else { 0.0 };
        visiting.remove(&key);
        done.insert(key);
        c.value
    }

    fn apply_function(
        &mut self,
        fname: &str,
        c0: i32,
        r0: i32,
        c1: i32,
        r1: i32,
        visiting: &mut HashSet<i64>,
        done: &mut HashSet<i64>,
        ok: &mut bool,
    ) -> f64 {
        let (ca, cb) = (c0.min(c1), c0.max(c1));
        let (ra, rb) = (r0.min(r1), r0.max(r1));
        let mut sum = 0.0;
        let mut mn = 0.0;
        let mut mx = 0.0;
        let mut count = 0i32;
        for c in ca..=cb {
            for r in ra..=rb {
                if !self.in_bounds(c, r) {
                    continue;
                }
                let cell = &self.cells[c as usize][r as usize];
                let numeric = cell.is_number || cell.is_formula;
                if !numeric || cell.text.is_empty() {
                    continue;
                }
                let v = self.eval_cell(c, r, visiting, done);
                if self.cells[c as usize][r as usize].error {
                    *ok = false;
                    return 0.0;
                }
                sum += v;
                if count == 0 || v < mn {
                    mn = v;
                }
                if count == 0 || v > mx {
                    mx = v;
                }
                count += 1;
            }
        }
        if fname == "SUM" || fname == "COUNT" {
            return if fname == "SUM" { sum } else { count as f64 };
        }
        if count == 0 {
            *ok = false;
            return 0.0;
        }
        match fname {
            "AVG" => sum / count as f64,
            "MIN" => mn,
            _ => mx, // MAX
        }
    }

    // -- geometry --

    pub fn col_left(&self, col: i32) -> i32 {
        let x1 = self.state.bounds.x;
        if col < self.frozen_cols {
            let mut x = x1 + self.header_w;
            for c in 0..col {
                x += self.col_widths[c as usize];
            }
            return x;
        }
        let mut x = x1 + self.header_w;
        for c in 0..self.frozen_cols {
            x += self.col_widths[c as usize];
        }
        for c in (self.scroll_col + self.frozen_cols)..col {
            x += self.col_widths[c as usize];
        }
        x
    }

    pub fn row_top(&self, row: i32) -> i32 {
        let y1 = self.state.bounds.y;
        if row < self.frozen_rows {
            return y1 + self.header_h + row * self.row_height;
        }
        y1 + self.header_h + self.frozen_rows * self.row_height
            + (row - self.scroll_row - self.frozen_rows) * self.row_height
    }

    pub fn visible_cols(&self) -> (i32, i32) {
        let first = self.scroll_col + self.frozen_cols;
        let mut last = first;
        let mut x = self.col_left(first);
        let x2 = self.state.bounds.right();
        while last < self.cols && x < x2 {
            x += self.col_widths[last as usize];
            last += 1;
        }
        (first, last)
    }

    pub fn visible_rows(&self) -> (i32, i32) {
        let first = self.scroll_row + self.frozen_rows;
        let mut last = first;
        let mut y = self.row_top(first);
        let y2 = self.state.bounds.bottom();
        while last < self.rows && y < y2 {
            y += self.row_height;
            last += 1;
        }
        (first, last)
    }

    /// C++ `cell_at`: which cell is at pixel (x, y), if any.
    pub fn cell_at(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        let b = self.state.bounds;
        if x < b.x + self.header_w || y < b.y + self.header_h {
            return None;
        }
        // Frozen columns.
        let mut cx = b.x + self.header_w;
        for c in 0..self.frozen_cols {
            if x < cx + self.col_widths[c as usize] {
                return self.row_at(y).map(|r| (c, r));
            }
            cx += self.col_widths[c as usize];
        }
        for c in (self.scroll_col + self.frozen_cols)..self.cols {
            if x < cx + self.col_widths[c as usize] {
                return self.row_at(y).map(|r| (c, r));
            }
            cx += self.col_widths[c as usize];
        }
        None
    }

    fn row_at(&self, y: i32) -> Option<i32> {
        let b = self.state.bounds;
        let mut cy = b.y + self.header_h;
        for r in 0..self.frozen_rows {
            if y < cy + self.row_height {
                return Some(r);
            }
            cy += self.row_height;
        }
        for r in (self.scroll_row + self.frozen_rows)..self.rows {
            if y < cy + self.row_height {
                return Some(r);
            }
            cy += self.row_height;
        }
        None
    }

    pub fn ensure_visible(&mut self, col: i32, row: i32) {
        if col >= self.frozen_cols {
            if col < self.scroll_col + self.frozen_cols {
                self.scroll_col = col - self.frozen_cols;
            }
            let (_, mut last) = self.visible_cols();
            while col >= last && self.scroll_col < self.cols {
                self.scroll_col += 1;
                (_, last) = self.visible_cols();
            }
        }
        if row >= self.frozen_rows {
            if row < self.scroll_row + self.frozen_rows {
                self.scroll_row = row - self.frozen_rows;
            }
            let (_, mut last) = self.visible_rows();
            while row >= last && self.scroll_row < self.rows {
                self.scroll_row += 1;
                (_, last) = self.visible_rows();
            }
        }
    }

    pub fn begin_edit(&mut self, replace: bool) {
        self.editing = true;
        self.state.focused = true;
        self.edit_text = if replace {
            String::new()
        } else {
            self.cells[self.active_col as usize][self.active_row as usize]
                .text
                .clone()
        };
        self.edit_cursor = self.edit_text.len();
    }

    pub fn commit_edit(&mut self) {
        if !self.editing {
            return;
        }
        self.editing = false;
        let (c, r) = (self.active_col, self.active_row);
        let text = self.edit_text.clone();
        self.set_cell_text(c, r, &text);
        self.recalculate();
        if let Some(cb) = self.on_cell_change.as_mut() {
            cb(c, r);
        }
    }

    pub fn cancel_edit(&mut self) {
        self.editing = false;
    }
}

/// Recursive-descent formula parser (C++ `parse_expr` / `parse_term` /
/// `parse_factor`). Operates on the formula text (including the leading
/// '='); `pos` is a byte index. `ok` goes false on any parse error,
/// division by zero, bad reference, or a failed function argument.
struct Parser<'a> {
    text: &'a str,
    pos: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.pos).copied()
    }

    fn skip_spaces(&mut self) {
        while self.peek() == Some(b' ') {
            self.pos += 1;
        }
    }

    fn parse_expr(
        &mut self,
        ss: &mut XSpreadsheet,
        visiting: &mut HashSet<i64>,
        done: &mut HashSet<i64>,
        ok: &mut bool,
    ) -> f64 {
        let mut v = self.parse_term(ss, visiting, done, ok);
        while *ok {
            self.skip_spaces();
            match self.peek() {
                Some(b'+') | Some(b'-') => {
                    let op = self.peek().unwrap();
                    self.pos += 1;
                    let rhs = self.parse_term(ss, visiting, done, ok);
                    v = if op == b'+' { v + rhs } else { v - rhs };
                }
                _ => break,
            }
        }
        v
    }

    fn parse_term(
        &mut self,
        ss: &mut XSpreadsheet,
        visiting: &mut HashSet<i64>,
        done: &mut HashSet<i64>,
        ok: &mut bool,
    ) -> f64 {
        let mut v = self.parse_factor(ss, visiting, done, ok);
        while *ok {
            self.skip_spaces();
            match self.peek() {
                Some(b'*') | Some(b'/') => {
                    let op = self.peek().unwrap();
                    self.pos += 1;
                    let rhs = self.parse_factor(ss, visiting, done, ok);
                    if op == b'*' {
                        v *= rhs;
                    } else {
                        if rhs == 0.0 {
                            *ok = false;
                            return 0.0;
                        }
                        v /= rhs;
                    }
                }
                _ => break,
            }
        }
        v
    }

    fn parse_factor(
        &mut self,
        ss: &mut XSpreadsheet,
        visiting: &mut HashSet<i64>,
        done: &mut HashSet<i64>,
        ok: &mut bool,
    ) -> f64 {
        self.skip_spaces();
        let Some(ch) = self.peek() else {
            *ok = false;
            return 0.0;
        };
        if ch == b'(' {
            self.pos += 1;
            let v = self.parse_expr(ss, visiting, done, ok);
            self.skip_spaces();
            if self.peek() != Some(b')') {
                *ok = false;
                return 0.0;
            }
            self.pos += 1;
            return v;
        }
        if ch == b'-' {
            self.pos += 1;
            return -self.parse_factor(ss, visiting, done, ok);
        }
        if ch.is_ascii_digit() || ch == b'.' {
            let start = self.pos;
            let mut end = self.pos;
            let b = self.text.as_bytes();
            while end < b.len()
                && (b[end].is_ascii_digit()
                    || b[end] == b'.'
                    || b[end] == b'e'
                    || b[end] == b'E'
                    || ((b[end] == b'-' || b[end] == b'+')
                        && end > start
                        && (b[end - 1] == b'e' || b[end - 1] == b'E')))
            {
                end += 1;
            }
            let v: f64 = self.text[start..end].parse().unwrap_or(0.0);
            self.pos = end;
            return v;
        }
        if ch.is_ascii_alphabetic() {
            // Function name? letters followed by '('.
            let save = self.pos;
            let mut fname = String::new();
            while let Some(c) = self.peek() {
                if c.is_ascii_alphabetic() {
                    fname.push((c as char).to_ascii_uppercase());
                    self.pos += 1;
                } else {
                    break;
                }
            }
            self.skip_spaces();
            if self.peek() == Some(b'(')
                && matches!(fname.as_str(), "SUM" | "AVG" | "MIN" | "MAX" | "COUNT")
            {
                self.pos += 1;
                self.skip_spaces();
                let mut p = self.pos;
                let Some((c0, r0)) = XSpreadsheet::parse_ref(self.text, &mut p) else {
                    *ok = false;
                    return 0.0;
                };
                self.pos = p;
                self.skip_spaces();
                let (c1, r1) = if self.peek() == Some(b':') {
                    self.pos += 1;
                    self.skip_spaces();
                    let mut p = self.pos;
                    let Some((c1, r1)) = XSpreadsheet::parse_ref(self.text, &mut p) else {
                        *ok = false;
                        return 0.0;
                    };
                    self.pos = p;
                    (c1, r1)
                } else {
                    (c0, r0)
                };
                self.skip_spaces();
                if self.peek() != Some(b')') {
                    *ok = false;
                    return 0.0;
                }
                self.pos += 1;
                return ss.apply_function(&fname, c0, r0, c1, r1, visiting, done, ok);
            }
            // Plain cell reference.
            self.pos = save;
            let mut p = self.pos;
            let Some((col, row)) = XSpreadsheet::parse_ref(self.text, &mut p) else {
                *ok = false;
                return 0.0;
            };
            self.pos = p;
            return ss.eval_cell(col, row, visiting, done);
        }
        *ok = false;
        0.0
    }
}

impl Widget for XSpreadsheet {
    fn name(&self) -> &str {
        &self.state.name
    }
    fn archetype(&self) -> Archetype {
        Archetype::Spreadsheet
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
    }
    fn set_grid_size(&mut self, cols: i32, rows: i32) {
        self.set_size(cols, rows);
    }
    fn set_frozen_cols(&mut self, v: i32) {
        self.set_frozen_cols(v);
    }
    fn set_frozen_rows(&mut self, v: i32) {
        self.set_frozen_rows(v);
    }
    fn set_default_col_width(&mut self, v: i32) {
        self.set_default_col_width(v);
    }
    fn set_row_height(&mut self, v: i32) {
        self.set_row_height(v);
    }
    fn set_grid_line_width(&mut self, v: i32) {
        self.set_grid_line_width(v);
    }

    fn draw(&self, target: &mut dyn DrawTarget, styles: &mut StyleManager) {
        if !self.state.visible {
            return;
        }
        let style = resolve_style(styles, &self.state.style_name);
        let b = self.state.bounds;
        target.set_foreground(self.background_color.to_pixel());
        target.fill_rect(b.x, b.y, b.w, b.h);
        let (fc0, lc0) = self.visible_cols();
        let (fr0, lr0) = self.visible_rows();
        let in_sel = |c: i32, r: i32| {
            c >= self.active_col.min(self.sel_col)
                && c <= self.active_col.max(self.sel_col)
                && r >= self.active_row.min(self.sel_row)
                && r <= self.active_row.max(self.sel_row)
        };
        let draw_cell = |target: &mut dyn DrawTarget, c: i32, r: i32| {
            let cx = self.col_left(c);
            let cy = self.row_top(r);
            let cw = self.col_widths[c as usize];
            if in_sel(c, r) && !(c == self.active_col && r == self.active_row) {
                target.set_foreground(self.selection_fill_color.to_pixel());
                target.fill_rect(cx, cy, cw, self.row_height);
            }
            target.set_foreground(self.grid_color.to_pixel());
            target.draw_rect(cx, cy, cw, self.row_height);
            let disp = self.get_cell_display(c, r);
            if !disp.is_empty() && !(self.editing && c == self.active_col && r == self.active_row)
            {
                let cell = &self.cells[c as usize][r as usize];
                let numeric = cell.is_number || cell.is_formula;
                if numeric {
                    let tw = style.text_width(&disp);
                    draw_text_at(target, &style, cx + cw - tw - 4, cy + self.row_height - 5, &disp);
                } else {
                    draw_text_at(target, &style, cx + 4, cy + self.row_height - 5, &disp);
                }
            }
        };
        for c in 0..self.frozen_cols {
            for r in 0..self.frozen_rows {
                draw_cell(target, c, r);
            }
            for r in fr0..lr0 {
                draw_cell(target, c, r);
            }
        }
        for c in fc0..lc0 {
            for r in 0..self.frozen_rows {
                draw_cell(target, c, r);
            }
            for r in fr0..lr0 {
                draw_cell(target, c, r);
            }
        }
        // Column headers.
        target.set_foreground(self.header_fill_color.to_pixel());
        target.fill_rect(b.x, b.y, b.w, self.header_h);
        let draw_col_header = |target: &mut dyn DrawTarget, c: i32| {
            let cx = self.col_left(c);
            let cw = self.col_widths[c as usize];
            if c >= self.active_col.min(self.sel_col) && c <= self.active_col.max(self.sel_col) {
                target.set_foreground(self.active_fill_color.to_pixel());
                target.fill_rect(cx, b.y, cw, self.header_h);
            }
            target.set_foreground(self.grid_color.to_pixel());
            target.draw_rect(cx, b.y, cw, self.header_h);
            let nm = Self::col_name(c);
            let tw = style.text_width(&nm);
            draw_text_at(target, &style, cx + (cw - tw) / 2, b.y + self.header_h - 6, &nm);
        };
        for c in 0..self.frozen_cols {
            draw_col_header(target, c);
        }
        for c in fc0..lc0 {
            draw_col_header(target, c);
        }
        // Row headers.
        target.set_foreground(self.header_fill_color.to_pixel());
        target.fill_rect(b.x, b.y + self.header_h, self.header_w, b.h - self.header_h);
        let draw_row_header = |target: &mut dyn DrawTarget, r: i32| {
            let cy = self.row_top(r);
            if r >= self.active_row.min(self.sel_row) && r <= self.active_row.max(self.sel_row) {
                target.set_foreground(self.active_fill_color.to_pixel());
                target.fill_rect(b.x, cy, self.header_w, self.row_height);
            }
            target.set_foreground(self.grid_color.to_pixel());
            target.draw_rect(b.x, cy, self.header_w, self.row_height);
            let nm = format!("{}", r + 1);
            let tw = style.text_width(&nm);
            draw_text_at(
                target,
                &style,
                b.x + (self.header_w - tw) / 2,
                cy + self.row_height - 5,
                &nm,
            );
        };
        for r in 0..self.frozen_rows {
            draw_row_header(target, r);
        }
        for r in fr0..lr0 {
            draw_row_header(target, r);
        }
        // Corner box.
        target.set_foreground(self.header_fill_color.to_pixel());
        target.fill_rect(b.x, b.y, self.header_w, self.header_h);
        target.set_foreground(self.grid_color.to_pixel());
        target.draw_rect(b.x, b.y, self.header_w, self.header_h);
        // Frozen separator.
        if self.frozen_rows > 0 {
            let fy = b.y + self.header_h + self.frozen_rows * self.row_height;
            target.set_foreground(style.line_color);
            target.set_line_width(2);
            target.draw_line(b.x, fy, b.right(), fy);
            target.set_line_width(1);
        }
        // Active cell outline + editor.
        {
            let cx = self.col_left(self.active_col);
            let cy = self.row_top(self.active_row);
            let cw = self.col_widths[self.active_col as usize];
            target.set_foreground(style.line_color);
            target.set_line_width(2);
            target.draw_rect(cx, cy, cw, self.row_height);
            target.set_line_width(1);
            if self.editing {
                target.set_foreground(self.background_color.to_pixel());
                target.fill_rect(cx + 1, cy + 1, cw - 2, self.row_height - 2);
                draw_text_at(
                    target,
                    &style,
                    cx + 4,
                    cy + self.row_height - 5,
                    &self.edit_text,
                );
                let tw = style.text_width(&self.edit_text[..self.edit_cursor.min(self.edit_text.len())]);
                target.set_foreground(style.text_color);
                target.draw_line(cx + 4 + tw, cy + 3, cx + 4 + tw, cy + self.row_height - 3);
            }
        }
        // Outer frame.
        target.set_foreground(style.line_color);
        target.draw_rect(b.x, b.y, b.w, b.h);
    }

    fn on_button_press(&mut self, x: i32, y: i32, button: u32) -> bool {
        if !self.state.contains(x, y) || !self.state.enabled {
            return false;
        }
        self.state.focused = true;
        let b = self.state.bounds;
        match button {
            button::WHEEL_UP => {
                self.scroll_row = 0.max(self.scroll_row - 3);
                return true;
            }
            button::WHEEL_DOWN => {
                self.scroll_row = (0.max(self.rows - 1)).min(self.scroll_row + 3);
                return true;
            }
            _ => {}
        }
        if button != button::LEFT {
            return false;
        }
        // Column resize: within 3px of a header border.
        if y >= b.y && y < b.y + self.header_h && x >= b.x + self.header_w {
            for c in 0..self.cols {
                let edge = self.col_left(c) + self.col_widths[c as usize];
                if (x - edge).abs() <= 3 {
                    self.resizing_col = c;
                    self.resize_start_x = x;
                    self.resize_start_w = self.col_widths[c as usize];
                    return true;
                }
            }
        }
        if let Some((c, r)) = self.cell_at(x, y) {
            if self.editing && !(c == self.active_col && r == self.active_row) {
                self.commit_edit();
            }
            if c == self.active_col && r == self.active_row && !self.editing {
                // Second press on the active cell begins editing.
                self.begin_edit(false);
                return true;
            }
            self.active_col = c;
            self.active_row = r;
            self.sel_col = c;
            self.sel_row = r;
            self.selecting = true;
            if let Some(cb) = self.on_select_cell.as_mut() {
                cb(c, r);
            }
            return true;
        }
        // Header clicks select a whole column / row.
        if y >= b.y && y < b.y + self.header_h && x >= b.x + self.header_w {
            for c in 0..self.cols {
                if x >= self.col_left(c) && x < self.col_left(c) + self.col_widths[c as usize] {
                    self.active_col = c;
                    self.sel_col = c;
                    self.active_row = 0;
                    self.sel_row = self.rows - 1;
                    return true;
                }
            }
        }
        if x >= b.x && x < b.x + self.header_w && y >= b.y + self.header_h {
            if let Some((_, r)) = self.cell_at(b.x + self.header_w + 1, y) {
                self.active_row = r;
                self.sel_row = r;
                self.active_col = 0;
                self.sel_col = self.cols - 1;
                return true;
            }
        }
        true
    }

    fn on_button_release(&mut self, _x: i32, _y: i32, button: u32) -> bool {
        if button != button::LEFT {
            return false;
        }
        let was = self.selecting || self.resizing_col >= 0;
        self.selecting = false;
        self.resizing_col = -1;
        was
    }

    fn on_motion(&mut self, x: i32, y: i32) -> bool {
        if self.resizing_col >= 0 {
            let c = self.resizing_col;
            self.col_widths[c as usize] =
                24.max(self.resize_start_w + (x - self.resize_start_x));
            return true;
        }
        if self.selecting {
            if let Some((c, r)) = self.cell_at(x, y) {
                self.sel_col = c;
                self.sel_row = r;
                self.ensure_visible(c, r);
                return true;
            }
        }
        false
    }

    fn on_key(&mut self, key: Key, text: Option<char>) -> bool {
        if !self.state.focused || !self.state.enabled {
            return false;
        }
        if self.editing {
            match key {
                Key::Return => {
                    self.commit_edit();
                    self.set_active_cell(
                        self.active_col,
                        (self.rows - 1).min(self.active_row + 1),
                    );
                    return true;
                }
                Key::Escape => {
                    self.cancel_edit();
                    return true;
                }
                Key::Tab => {
                    self.commit_edit();
                    self.set_active_cell(
                        (self.cols - 1).min(self.active_col + 1),
                        self.active_row,
                    );
                    return true;
                }
                Key::BackSpace => {
                    if self.edit_cursor > 0 {
                        self.edit_text.remove(self.edit_cursor - 1);
                        self.edit_cursor -= 1;
                    }
                    return true;
                }
                Key::Delete => {
                    if self.edit_cursor < self.edit_text.len() {
                        self.edit_text.remove(self.edit_cursor);
                    }
                    return true;
                }
                Key::Left => {
                    self.edit_cursor = self.edit_cursor.saturating_sub(1);
                    return true;
                }
                Key::Right => {
                    self.edit_cursor = self.edit_text.len().min(self.edit_cursor + 1);
                    return true;
                }
                Key::Home => {
                    self.edit_cursor = 0;
                    return true;
                }
                Key::End => {
                    self.edit_cursor = self.edit_text.len();
                    return true;
                }
                _ => {}
            }
            if let Some(c) = text {
                if (32..127).contains(&(c as u32)) {
                    self.edit_text.insert(self.edit_cursor, c);
                    self.edit_cursor += 1;
                    return true;
                }
            }
            return false;
        }
        // Not editing: navigation + start typing to edit.
        let (mut c, mut r) = (self.active_col, self.active_row);
        match key {
            Key::Left => c = 0.max(c - 1),
            Key::Right => c = (self.cols - 1).min(c + 1),
            Key::Up => r = 0.max(r - 1),
            Key::Down => r = (self.rows - 1).min(r + 1),
            Key::PageUp => r = 0.max(r - 10),
            Key::PageDown => r = (self.rows - 1).min(r + 10),
            Key::Home => c = 0,
            Key::End => c = self.cols - 1,
            Key::Return | Key::F2 => {
                self.begin_edit(false);
                return true;
            }
            Key::Delete | Key::BackSpace => {
                self.set_cell_text(c, r, "");
                self.recalculate();
                if let Some(cb) = self.on_cell_change.as_mut() {
                    cb(c, r);
                }
                return true;
            }
            _ => {
                if let Some(ch) = text {
                    if (32..127).contains(&(ch as u32)) {
                        self.begin_edit(true);
                        self.edit_text = ch.to_string();
                        self.edit_cursor = 1;
                        return true;
                    }
                }
                return false;
            }
        }
        self.set_active_cell(c, r);
        if let Some(cb) = self.on_select_cell.as_mut() {
            cb(c, r);
        }
        true
    }
}
