//! Shared designer state.
//!
//! One `Rc<RefCell<App>>` is handed to every signal closure, mirroring
//! the C++ file-scope globals in `src/main.cpp` (`g_window`, `g_items`,
//! `g_selected`, `g_palette_*`, …). GTK widgets are held as strong refs
//! so the `GtkBuilder` can be dropped after startup.

use gtk::prelude::*;
use lightgui_core::model::{Project, Widget as ModelWidget};
use lightgui_designer::palette::XFrameEntry;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// One widget placed on the canvas: the model plus its live GTK widgets.
/// Mirrors C++ `Item` (`inner` = the real GTK widget, `target` = the
/// widget that receives properties — unwrapped from scrolled wrappers).
pub struct Placed {
    pub id: u64,
    pub model: ModelWidget,
    pub eventbox: gtk::EventBox,
    pub inner: gtk::Widget,
    pub target: gtk::Widget,
    /// Per-widget CSS provider (background/foreground props).
    pub css: gtk::CssProvider,
    /// StockChart preview candles (open, high, low, close).
    pub candles: Vec<[f64; 4]>,
}

/// In-progress drag of a placed widget.
pub struct DragState {
    pub id: u64,
    pub start_x: f64,
    pub start_y: f64,
    pub orig_x: i32,
    pub orig_y: i32,
}

pub struct App {
    pub project: Project,
    pub items: Vec<Placed>,
    pub next_id: u64,
    pub selected: Option<u64>,
    pub counters: HashMap<String, i32>,
    pub cascade: i32,
    pub syncing_props: bool,
    pub main_window: gtk::Window,
    pub canvas: gtk::Fixed,
    pub statusbar: gtk::Statusbar,
    pub status_ctx: u32,
    pub props_grid: gtk::Grid,
    pub selected_label: gtk::Label,
    pub palette_window: gtk::Window,
    pub inspector_window: gtk::Window,
    pub palette_scroll: gtk::ScrolledWindow,
    pub palette_menu_item: Option<gtk::CheckMenuItem>,
    pub inspector_menu_item: Option<gtk::CheckMenuItem>,
    pub code_window: Option<gtk::Window>,
    /// The tabbed code editor: one tab per open file (see
    /// `codeview::CodeTab`). The old single-view fields
    /// (`code_view` / `code_file` / `code_dirty`) were replaced by
    /// this when the code window gained tabs.
    pub code_notebook: Option<gtk::Notebook>,
    pub code_tabs: Vec<crate::codeview::CodeTab>,
    /// The menu bar, moved out of the main window into the code
    /// window (see `codeview::open_code_view`): the main window is
    /// just the canvas + statusbar now.
    pub menubar: Option<gtk::MenuBar>,
    pub palette_fd_buttons: Vec<gtk::Button>,
    pub xframe_buttons: Vec<gtk::Button>,
    pub xframe_entries: Vec<XFrameEntry>,
    pub palette_icons_attached: usize,
    pub xframe_icons_attached: usize,
    pub selftest_rc: i32,
    pub palette_selftest_rc: i32,
    pub drag: Option<DragState>,
    /// Canvas CSS provider (window background colour).
    pub canvas_css: gtk::CssProvider,
    /// Scratch dir for generated code shown in the code window.
    pub gen_dir: std::path::PathBuf,
}

pub type Shared = Rc<RefCell<App>>;

impl App {
    /// Push a message to the statusbar (replacing the previous one),
    /// mirroring C++ `status()`.
    pub fn status(&self, text: &str) {
        self.statusbar.remove_all(self.status_ctx);
        self.statusbar.push(self.status_ctx, text);
    }

    pub fn find_index(&self, id: u64) -> Option<usize> {
        self.items.iter().position(|it| it.id == id)
    }

    pub fn find_by_name(&self, name: &str) -> Option<usize> {
        self.items.iter().position(|it| it.model.name == name)
    }

    /// Next `Type_001`-style name, mirroring C++ `next_name()`.
    pub fn next_name(&mut self, type_key: &str) -> String {
        let n = self.counters.entry(type_key.to_string()).or_insert(0);
        *n += 1;
        format!("{type_key}_{n:03}")
    }

    /// The canvas as a plain model (for save/generate).
    pub fn model_widgets(&self) -> Vec<ModelWidget> {
        self.items.iter().map(|it| it.model.clone()).collect()
    }
}
