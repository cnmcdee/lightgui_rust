// LightGUI global font settings — port of src/preferences.cpp /
// src/preferences.h (Edit -> Preferences...).
//
// One interface font and one code/text-view font, chosen with
// GtkFontButton widgets. Persisted in ~/.config/lightgui/settings.conf
// (key=value, the same pattern as the debugger's debugger.conf);
// LIGHTGUI_SETTINGS_CONF overrides the path (used by tests).
//
// Application is live and visible: the interface font is installed as
// a screen-wide CSS provider ("* { font-family...; font-size... }")
// and the code font as a "textview" CSS rule. Sizes are clamped to
// 6-48 pt; an empty or unparseable description falls back to the
// default instead of breaking the UI.

use std::cell::RefCell;
use std::io::Write;
use std::sync::{Mutex, OnceLock};

use gtk::prelude::*;

fn home_dir() -> String {
    std::env::var("HOME").unwrap_or_default()
}

fn trim_s(s: &str) -> &str {
    s.trim_matches(|c| c == ' ' || c == '\t' || c == '\r' || c == '\n')
}

fn ensure_parent_dir(path: &str) {
    if let Some(slash) = path.rfind('/') {
        let dir = &path[..slash];
        if !dir.is_empty() {
            let _ = std::fs::create_dir_all(dir);
        }
    }
}

/// Escape a font family for a quoted CSS string value.
fn css_quote(family: &str) -> String {
    let mut out = String::new();
    for c in family.chars() {
        if c == '"' || c == '\\' {
            out.push('\\');
        }
        out.push(c);
    }
    format!("\"{}\"", out)
}

#[derive(Debug, Clone, PartialEq)]
pub struct FontSettings {
    /// Interface font (Pango description).
    pub font: String,
    /// Code / text-view font.
    pub code_font: String,
}

impl Default for FontSettings {
    fn default() -> Self {
        FontSettings {
            font: "Sans 10".to_string(),
            code_font: "Monospace 11".to_string(),
        }
    }
}

impl FontSettings {
    pub fn default_path() -> String {
        match std::env::var("LIGHTGUI_SETTINGS_CONF") {
            Ok(e) if !e.is_empty() => e,
            _ => format!("{}/.config/lightgui/settings.conf", home_dir()),
        }
    }

    /// Parse desc as a Pango font description; fall back to `fallback`
    /// when it is empty/unparseable, and clamp the size to 6-48 pt.
    pub fn sanitized(desc: &str, fallback: &str) -> String {
        let d = pango::FontDescription::from_string(desc);
        let family = d.family();
        if family.is_none() || family.map(|f| f.is_empty()).unwrap_or(true) {
            if desc == fallback {
                return "Sans 10".to_string(); // fallback itself is bad
            }
            return Self::sanitized(fallback, fallback);
        }
        let mut d = d;
        let size = d.size(); // Pango units, 0 = unset
        let fallback_size = Self::size_of(fallback);
        let size = if size <= 0 {
            (if fallback_size > 0 { fallback_size } else { 10 }) * pango::SCALE
        } else {
            size.clamp(6 * pango::SCALE, 48 * pango::SCALE)
        };
        d.set_size(size);
        d.to_string()
    }

    /// "" if none.
    pub fn family_of(desc: &str) -> String {
        let d = pango::FontDescription::from_string(desc);
        d.family().map(|f| f.to_string()).unwrap_or_default()
    }

    /// pt, 0 if none.
    pub fn size_of(desc: &str) -> i32 {
        let d = pango::FontDescription::from_string(desc);
        let size = d.size();
        if size > 0 {
            size / pango::SCALE
        } else {
            0
        }
    }

    /// "* { font-family...; font-size... }"
    pub fn ui_css(&self) -> String {
        format!(
            "* {{ font-family: {}; font-size: {}pt; }}",
            css_quote(&Self::family_of(&self.font)),
            Self::size_of(&self.font)
        )
    }

    /// "textview { font-family...; ... }"
    pub fn code_css(&self) -> String {
        format!(
            "textview {{ font-family: {}; font-size: {}pt; }}",
            css_quote(&Self::family_of(&self.code_font)),
            Self::size_of(&self.code_font)
        )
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
            "# LightGUI settings\nfont={}\ncode_font={}\n",
            Self::sanitized(&self.font, "Sans 10"),
            Self::sanitized(&self.code_font, "Monospace 11"),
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
        for line in text.lines() {
            let t = trim_s(line);
            if t.is_empty() || t.starts_with('#') {
                continue;
            }
            let Some(eq) = t.find('=') else { continue };
            let key = trim_s(&t[..eq]);
            let value = trim_s(&t[eq + 1..]);
            if key == "font" {
                let cur = self.font.clone();
                self.font = Self::sanitized(value, &cur);
            } else if key == "code_font" {
                let cur = self.code_font.clone();
                self.code_font = Self::sanitized(value, &cur);
            }
        }
        true
    }
}

struct CurrentFonts {
    settings: FontSettings,
    loaded: bool,
}

static CURRENT: OnceLock<Mutex<CurrentFonts>> = OnceLock::new();

fn current_lock() -> &'static Mutex<CurrentFonts> {
    CURRENT.get_or_init(|| {
        Mutex::new(CurrentFonts {
            settings: FontSettings::default(),
            loaded: false,
        })
    })
}

/// Settings currently in effect (loaded from disk on first call).
pub fn preferences_current() -> FontSettings {
    let mut g = current_lock().lock().unwrap();
    if !g.loaded {
        g.settings.load(""); // keeps defaults when no file exists
        g.loaded = true;
    }
    g.settings.clone()
}

fn load_css(provider: &gtk::CssProvider, css: &str) {
    if let Err(e) = provider.load_from_data(css.as_bytes()) {
        eprintln!("lightgui: font CSS failed: {}", e);
    }
}

struct ScreenProviders {
    ui: gtk::CssProvider,
    code: gtk::CssProvider,
    added: bool,
}

thread_local! {
    // GTK objects are not Send/Sync, so the screen-wide providers live
    // in thread-local storage (the GUI is single-threaded anyway).
    static SCREEN: RefCell<ScreenProviders> = RefCell::new(ScreenProviders {
        ui: gtk::CssProvider::new(),
        code: gtk::CssProvider::new(),
        added: false,
    });
}

/// Install the fonts as screen-wide CSS providers (re-appliable).
pub fn preferences_apply(s: &FontSettings) {
    SCREEN.with(|cell| {
        let mut g = cell.borrow_mut();
        load_css(&g.ui, &s.ui_css());
        load_css(&g.code, &s.code_css());
        if !g.added {
            if let Some(screen) = gdk::Screen::default() {
                gtk::StyleContext::add_provider_for_screen(
                    &screen,
                    &g.ui,
                    gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
                );
                gtk::StyleContext::add_provider_for_screen(
                    &screen,
                    &g.code,
                    gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
                );
                g.added = true;
            }
        }
    });
}

/// Apply the code font to one text view (e.g. a code display).
pub fn preferences_apply_to_text_view(view: &gtk::Widget, s: &FontSettings) {
    let provider = gtk::CssProvider::new();
    load_css(
        &provider,
        &format!(
            "* {{ font-family: {}; font-size: {}pt; }}",
            css_quote(&FontSettings::family_of(&s.code_font)),
            FontSettings::size_of(&s.code_font)
        ),
    );
    view.style_context()
        .add_provider(&provider, gtk::STYLE_PROVIDER_PRIORITY_USER);
    // Style context holds its own reference; the Rust wrapper drops here.
}

/// Pango description of the font a widget is currently showing
/// ("" if it cannot be determined). Test helper.
pub fn preferences_applied_font(widget: &gtk::Widget) -> String {
    let ctx = widget.pango_context();
    match ctx.font_description() {
        Some(d) => d.to_string(),
        None => String::new(),
    }
}

/// Open the Preferences dialog; on Accept saves the choice, applies it
/// live, and returns true. On Cancel returns false.
pub fn preferences_open(parent: Option<&gtk::Window>) -> bool {
    const RESET_RESPONSE: gtk::ResponseType = gtk::ResponseType::Other(100);
    let mut s = preferences_current();
    let dlg = gtk::Dialog::with_buttons(
        Some("Preferences"),
        parent,
        gtk::DialogFlags::MODAL,
        &[
            ("_Cancel", gtk::ResponseType::Cancel),
            ("_Apply", gtk::ResponseType::Accept),
        ],
    );
    dlg.add_button("_Reset to Defaults", RESET_RESPONSE);
    let content = dlg.content_area();
    let grid = gtk::Grid::new();
    grid.set_row_spacing(6);
    grid.set_column_spacing(8);
    grid.set_margin_top(10);
    grid.set_margin_bottom(10);
    grid.set_margin_start(10);
    grid.set_margin_end(10);
    content.add(&grid);

    let ui_btn = gtk::FontButton::with_font(&s.font);
    ui_btn.set_use_font(true);
    ui_btn.set_hexpand(true);
    grid.attach(&gtk::Label::new(Some("Interface font:")), 0, 0, 1, 1);
    grid.attach(&ui_btn, 1, 0, 1, 1);

    let code_btn = gtk::FontButton::with_font(&s.code_font);
    code_btn.set_use_font(true);
    code_btn.set_hexpand(true);
    grid.attach(&gtk::Label::new(Some("Code / text-view font:")), 0, 1, 1, 1);
    grid.attach(&code_btn, 1, 1, 1, 1);

    let note_text = format!(
        "Fonts apply immediately to the designer interface and to\ncode / text views, and are saved to {}.",
        FontSettings::default_path()
    );
    let note = gtk::Label::new(Some(&note_text));
    note.set_xalign(0.0);
    grid.attach(&note, 0, 2, 2, 1);

    dlg.show_all();
    let mut resp;
    loop {
        resp = dlg.run();
        if resp != RESET_RESPONSE {
            break;
        }
        ui_btn.set_font("Sans 10");
        code_btn.set_font("Monospace 11");
    }
    if resp == gtk::ResponseType::Accept {
        let ui_font = ui_btn
            .font()
            .map(|f| f.as_str().to_owned())
            .unwrap_or_default();
        let code_font = code_btn
            .font()
            .map(|f| f.as_str().to_owned())
            .unwrap_or_default();
        let cur_font = s.font.clone();
        let cur_code = s.code_font.clone();
        s.font = FontSettings::sanitized(&ui_font, &cur_font);
        s.code_font = FontSettings::sanitized(&code_font, &cur_code);
        s.save("");
        {
            let mut g = current_lock().lock().unwrap();
            g.settings = s.clone();
            g.loaded = true;
        }
        preferences_apply(&s);
        dlg.close();
        return true;
    }
    dlg.close();
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults() {
        let def = FontSettings::default();
        assert_eq!(def.font, "Sans 10");
        assert_eq!(def.code_font, "Monospace 11");
    }

    #[test]
    fn save_load_roundtrip() {
        let dir = std::env::temp_dir().join("lightgui_font_unit");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("settings.conf");
        let fs = FontSettings {
            font: "DejaVu Sans 14".to_string(),
            code_font: "DejaVu Sans Mono 13".to_string(),
        };
        assert!(fs.save(path.to_str().unwrap()));
        let mut fs2 = FontSettings::default();
        assert!(fs2.load(path.to_str().unwrap()));
        assert_eq!(fs2.font, "DejaVu Sans 14");
        assert_eq!(fs2.code_font, "DejaVu Sans Mono 13");
        // Missing file: load fails, defaults kept.
        let mut fs3 = FontSettings::default();
        assert!(!fs3.load("/tmp/lightgui_font_no_such_unit.conf"));
        assert_eq!(fs3.font, "Sans 10");
        // Garbage in the file does not break loading.
        let g = dir.join("garbage.conf");
        std::fs::write(&g, "# comment\nnot-a-kv-line\nfont=\ncode_font=\n").unwrap();
        let mut fs4 = FontSettings::default();
        assert!(fs4.load(g.to_str().unwrap()));
        assert_eq!(fs4.font, "Sans 10");
        assert_eq!(fs4.code_font, "Monospace 11");
    }

    #[test]
    fn sanitize_rules() {
        assert_eq!(FontSettings::sanitized("", "Sans 10"), "Sans 10");
        assert_eq!(
            FontSettings::size_of(&FontSettings::sanitized("Sans 99", "Sans 10")),
            48
        );
        assert_eq!(
            FontSettings::size_of(&FontSettings::sanitized("Sans 2", "Sans 10")),
            6
        );
        assert_eq!(
            FontSettings::family_of(&FontSettings::sanitized("DejaVu Sans Mono 13", "Sans 10")),
            "DejaVu Sans Mono"
        );
    }

    #[test]
    fn css_content() {
        let fs = FontSettings {
            font: "DejaVu Sans 14".to_string(),
            code_font: "DejaVu Sans Mono 13".to_string(),
        };
        assert!(fs.ui_css().contains("DejaVu Sans"));
        assert!(fs.ui_css().contains("14pt"));
        assert!(fs.code_css().contains("textview"));
        assert!(fs.code_css().contains("DejaVu Sans Mono"));
        assert!(fs.code_css().contains("13pt"));
    }
}
