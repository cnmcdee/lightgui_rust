//! Shared designer state.
//!
//! One `Rc<RefCell<App>>` is handed to every signal closure, mirroring
//! the C++ file-scope globals in `src/main.cpp` (`g_window`, `g_items`,
//! `g_selected`, `g_palette_*`, ...). GTK widgets are held as strong refs
//! so the `GtkBuilder` can be dropped after startup.
//!
//! The canvas is XFrame-native now (see `canvas.rs`): a placed widget is
//! the model plus its live XFrame widget — there are no per-widget GTK
//! widgets any more.

use crate::canvas::CanvasBackend;
use gtk::prelude::*;
use lightgui_core::model::{Project, Widget as ModelWidget};
use lightgui_designer::palette::XFrameEntry;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// One widget placed on the canvas: the model plus its live XFrame
/// widget. Mirrors the C++ `XFrameCanvasCore::Placed` (the `wdg` is the
/// real widget class, drawn by the canvas core).
pub struct Placed {
    pub id: u64,
    pub model: ModelWidget,
    /// The live XFrame widget (`xframe_widgets::create`).
    pub wdg: Box<dyn xframe_widgets::Widget>,
    /// Per-widget style-clone name in the canvas `StyleManager`
    /// (`""` = none — the widget uses the active style).
    pub style_name: String,
    /// Inspector border props (drive the style clone; also written to
    /// the canvas state file, mirroring the C++ core).
    pub border_width: i32,
    pub border_color: String,
    pub border_radius: i32,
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
    /// The XFrame canvas: a `GtkDrawingArea` (double-buffered FALSE),
    /// drawn on with x11rb by the canvas core.
    pub canvas_area: gtk::DrawingArea,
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
    /// just the canvas + statusbar.
    pub menubar: Option<gtk::MenuBar>,
    pub xframe_buttons: Vec<gtk::Button>,
    pub xframe_entries: Vec<XFrameEntry>,
    pub xframe_icons_attached: usize,
    pub selftest_rc: i32,
    pub palette_selftest_rc: i32,
    /// The XFrame canvas backend: X11 connection, styles, pending
    /// palette selection, drag state (see `canvas.rs`).
    pub backend: CanvasBackend,
    /// Scratch dir for generated code shown in the code window.
    pub gen_dir: std::path::PathBuf,
    /// Folder of the last generated project (set by Generate and by
    /// Open CMake Project), so File → Build with CMake… rebuilds it
    /// without asking again. Mirrors C++ `g_last_generated_dir`.
    /// Empty = none yet.
    pub last_cmake_dir: String,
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
