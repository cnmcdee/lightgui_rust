//! Port of the C++ core's observable behaviour: style manager semantics,
//! `xf` draw-geometry maths, and the `Canvas` framebuffer.

use xframe_core::draw::{
    draw_checkmark, draw_polished, draw_rounded_outline, draw_text_centered, draw_text_left,
    draw_triangle_down, draw_triangle_right, draw_triangle_up, fill_rounded_rect, text_width,
};
use xframe_core::font::{FontMetrics, FontSource, NullFontSource};
use xframe_core::{Canvas, DrawTarget, Srgb, Style, StyleManager};

// ---------------------------------------------------------------- style

#[test]
fn style_manager_add_count_delete() {
    let mut m = StyleManager::new();
    assert_eq!(m.style_count(), 0);
    assert_eq!(
        m.add_style("btn", Srgb::new(200, 200, 200), Srgb::new(0, 0, 0), 4, 1, "fixed"),
        0
    );
    assert_eq!(m.style_count(), 1);
    assert_eq!(m.delete_style("nope"), -1);
    assert_eq!(m.delete_style("btn"), 0);
    assert_eq!(m.style_count(), 0);
    // Deleting keeps the active index in range.
    m.add_style("a", Srgb::new(1, 2, 3), Srgb::new(4, 5, 6), 0, 1, "");
    m.add_style("b", Srgb::new(1, 2, 3), Srgb::new(4, 5, 6), 0, 1, "");
    assert_eq!(m.set_active_style_by_name("b"), 1);
    assert_eq!(m.delete_style("b"), 0);
    assert_eq!(m.active_index(), 0);
}

#[test]
fn style_manager_colours_and_resolve() {
    let mut m = StyleManager::new();
    // add_style: line colour = outline, text colour black.
    m.add_style("s", Srgb::new(10, 20, 30), Srgb::new(40, 50, 60), 3, 2, "fixed");
    let st = m.get_active_style();
    assert_eq!(st.fill_color, 0x0a141e);
    assert_eq!(st.outline_color, 0x28323c);
    assert_eq!(st.line_color, 0x28323c);
    assert_eq!(st.text_color, 0x000000);
    assert_eq!(st.radius, 3);
    assert_eq!(st.line_width, 2);
    assert_eq!(m.get_color_rgb(140, 140, 140), 0x8c8c8c);
    // Unknown name resolves to the active style; known name wins.
    m.add_style_ex(
        "alt",
        Srgb::new(255, 0, 0),
        Srgb::new(0, 255, 0),
        Srgb::new(0, 0, 255),
        Srgb::new(9, 9, 9),
        0,
        1,
        "",
    );
    assert_eq!(m.resolve("alt").fill_color, 0xff0000);
    assert_eq!(m.resolve("alt").line_color, 0x0000ff);
    assert_eq!(m.resolve("alt").text_color, 0x090909);
    assert_eq!(m.resolve("missing").fill_color, 0x0a141e);
    assert_eq!(m.resolve("").fill_color, 0x0a141e);
    assert_eq!(m.set_active_style_by_name("missing"), -1);
    assert_eq!(m.get_index_style(99).fill_color, 0x0a141e);
    assert_eq!(m.get_index_style(1).fill_color, 0xff0000);
    // Empty manager yields a default style.
    let mut empty = StyleManager::new();
    assert_eq!(empty.get_active_style().line_width, 1);
}

struct FixedFont;
impl FontSource for FixedFont {
    fn load_font(&mut self, name: &str) -> Option<FontMetrics> {
        if name == "fixed" {
            Some(FontMetrics { ascent: 11, descent: 3, char_width: 7 })
        } else {
            None
        }
    }
}

#[test]
fn style_manager_font_fallback_chain() {
    let mut m = StyleManager::new();
    m.add_style("s", Srgb::new(0, 0, 0), Srgb::new(0, 0, 0), 0, 1, "nosuchfont");
    // Null source resolves nothing.
    assert!(!m.resolve_font("s", &mut NullFontSource));
    assert!(m.get_active_style().font_metrics.is_none());
    // A source that only knows "fixed" resolves via the fallback chain.
    assert!(m.resolve_font("s", &mut FixedFont));
    assert_eq!(
        m.get_active_style().font_metrics,
        Some(FontMetrics { ascent: 11, descent: 3, char_width: 7 })
    );
    assert!(!m.resolve_font("missing", &mut FixedFont));
}

// ---------------------------------------------------------------- canvas

#[test]
fn canvas_basics() {
    let mut c = Canvas::new(10, 8);
    assert_eq!((c.get_width(), c.get_height()), (10, 8));
    assert!(c.data().iter().all(|&p| p == 0x202020));
    c.set_pixel(3, 2, 0xff0000);
    assert_eq!(c.get_pixel(3, 2), 0xff0000);
    // Clipped writes/reads.
    c.set_pixel(-1, 0, 0xffffff);
    c.set_pixel(10, 0, 0xffffff);
    assert_eq!(c.get_pixel(-1, 0), 0);
    assert_eq!(c.get_pixel(10, 0), 0);
    c.clear(0x112233);
    assert!(c.data().iter().all(|&p| p == 0x112233));
    c.fill_rect_rgb(2, 2, 3, 3, 0x00ff00);
    assert_eq!(c.get_pixel(2, 2), 0x00ff00);
    assert_eq!(c.get_pixel(4, 4), 0x00ff00);
    assert_eq!(c.get_pixel(5, 5), 0x112233);
    // Resize clamps to >= 1 and clears.
    c.resize(0, -5);
    assert_eq!((c.get_width(), c.get_height()), (1, 1));
    assert_eq!(c.get_pixel(0, 0), 0x202020);
}

#[test]
fn canvas_gradient_corners() {
    let mut c = Canvas::new(5, 5);
    c.draw_gradient();
    // (0,0): r=0 g=0 b=100; (4,4): r=255 g=255 b=100.
    assert_eq!(c.get_pixel(0, 0), 100);
    assert_eq!(c.get_pixel(4, 4), 0xffff64);
    assert_eq!(c.get_pixel(4, 0), 0xff0064);
    assert_eq!(c.get_pixel(0, 4), 0x00ff64);
}

// ------------------------------------------------------- draw primitives

fn styled(fill: u32, line: u32, radius: u32) -> Style {
    Style {
        fill_color: fill,
        outline_color: line,
        line_color: line,
        text_color: 0x000000,
        radius,
        line_width: 1,
        font_name: String::new(),
        font_metrics: Some(FontMetrics::FALLBACK),
        style_name: "t".to_string(),
    }
}

#[test]
fn rounded_rect_geometry() {
    let mut c = Canvas::new(40, 30);
    c.clear(0x000000);
    let st = styled(0xff0000, 0x00ff00, 6);
    fill_rounded_rect(&mut c, &st, 5, 5, 35, 25);
    // Centre is filled.
    assert_eq!(c.get_pixel(20, 15), 0xff0000);
    // The extreme corner (outside the corner arc) stays background.
    assert_eq!(c.get_pixel(5, 5), 0x000000);
    // Just inside the top-left arc is filled.
    assert_eq!(c.get_pixel(10, 6), 0xff0000);
    // Radius 0 degenerates to a plain rectangle, corners included.
    let st0 = styled(0x0000ff, 0x00ff00, 0);
    fill_rounded_rect(&mut c, &st0, 5, 5, 35, 25);
    assert_eq!(c.get_pixel(5, 5), 0x0000ff);
    assert_eq!(c.get_pixel(34, 24), 0x0000ff);
}

#[test]
fn rounded_outline_and_polished() {
    let mut c = Canvas::new(40, 30);
    c.clear(0x000000);
    let st = styled(0xff0000, 0x00ff00, 6);
    draw_rounded_outline(&mut c, &st, 5, 5, 35, 25);
    // Top edge bar is drawn; interior is untouched.
    assert_eq!(c.get_pixel(20, 5), 0x00ff00);
    assert_eq!(c.get_pixel(20, 15), 0x000000);
    // Zero radius draws a plain rectangle outline.
    let st0 = styled(0xff0000, 0x0000ff, 0);
    draw_rounded_outline(&mut c, &st0, 2, 2, 10, 10);
    assert_eq!(c.get_pixel(2, 2), 0x0000ff);
    assert_eq!(c.get_pixel(6, 6), 0x000000);
    // Polished = fill + outline.
    let mut c2 = Canvas::new(40, 30);
    c2.clear(0x000000);
    draw_polished(&mut c2, &st, 5, 5, 35, 25);
    assert_eq!(c2.get_pixel(20, 15), 0xff0000);
    assert_eq!(c2.get_pixel(20, 5), 0x00ff00);
}

#[test]
fn checkmark_and_triangles_paint() {
    let mut c = Canvas::new(30, 30);
    c.clear(0);
    draw_checkmark(&mut c, 0xffffff, 15, 15, 10);
    assert!(c.count_pixels(0xffffff) > 5);
    let mut c2 = Canvas::new(30, 30);
    c2.clear(0);
    draw_triangle_down(&mut c2, 0xffffff, 15, 10, 6);
    draw_triangle_up(&mut c2, 0xffffff, 15, 25, 6);
    draw_triangle_right(&mut c2, 0xffffff, 25, 15, 6);
    assert!(c2.count_pixels(0xffffff) > 20);
}

// ------------------------------------------------------------- text maths

/// Recording target: captures the calls the `draw_text_*` helpers make,
/// so the centring arithmetic can be asserted exactly.
#[derive(Default)]
struct Rec {
    calls: Vec<String>,
    font: Option<FontMetrics>,
}

impl DrawTarget for Rec {
    fn set_foreground(&mut self, pixel: u32) {
        self.calls.push(format!("fg:{pixel:06x}"));
    }
    fn set_line_width(&mut self, width: u32) {
        self.calls.push(format!("lw:{width}"));
    }
    fn set_font(&mut self, metrics: FontMetrics) {
        self.font = Some(metrics);
        self.calls.push("font".to_string());
    }
    fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.calls.push(format!("fill_rect:{x},{y},{w},{h}"));
    }
    fn draw_rect(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.calls.push(format!("draw_rect:{x},{y},{w},{h}"));
    }
    fn fill_arc(&mut self, x: i32, y: i32, w: i32, h: i32, a1: i32, a2: i32) {
        self.calls.push(format!("fill_arc:{x},{y},{w},{h},{a1},{a2}"));
    }
    fn draw_arc(&mut self, x: i32, y: i32, w: i32, h: i32, a1: i32, a2: i32) {
        self.calls.push(format!("draw_arc:{x},{y},{w},{h},{a1},{a2}"));
    }
    fn draw_line(&mut self, x1: i32, y1: i32, x2: i32, y2: i32) {
        self.calls.push(format!("line:{x1},{y1},{x2},{y2}"));
    }
    fn draw_string(&mut self, x: i32, y: i32, text: &str) {
        self.calls.push(format!("string:{x},{y},{text}"));
    }
    fn text_width(&self, text: &str) -> i32 {
        match self.font {
            Some(m) => text.chars().count() as i32 * m.char_width,
            None => text.chars().count() as i32 * 8,
        }
    }
    fn font_metrics(&self) -> Option<FontMetrics> {
        self.font
    }
}

#[test]
fn text_width_fallback_is_8px_per_char() {
    let no_font = Style::default();
    assert_eq!(text_width(&no_font, "Button"), 48);
    assert_eq!(text_width(&no_font, ""), 0);
    let with_font = styled(0, 0, 0);
    assert_eq!(text_width(&with_font, "Button"), 48); // FALLBACK char_width 8
    let narrow = Style {
        font_metrics: Some(FontMetrics { ascent: 10, descent: 2, char_width: 6 }),
        ..Style::default()
    };
    assert_eq!(text_width(&narrow, "Button"), 36);
}

#[test]
fn draw_text_centered_maths() {
    // Box 10..110 x 20..40, text "Hi" (2 chars x 8 = 16px), ascent 11,
    // descent 3: x = 10 + ((100) - 16)/2 = 52; y = 20 + ((20) + 11 - 3)/2 = 34.
    let st = styled(0, 0, 0);
    let mut rec = Rec::default();
    draw_text_centered(&mut rec, &st, 10, 20, 110, 40, "Hi");
    assert!(rec.calls.contains(&"string:52,34,Hi".to_string()), "{:?}", rec.calls);
    // No font metrics -> no draw at all.
    let mut rec2 = Rec::default();
    draw_text_centered(&mut rec2, &Style::default(), 10, 20, 110, 40, "Hi");
    assert!(rec2.calls.is_empty());
    // Empty text -> no draw.
    let mut rec3 = Rec::default();
    draw_text_centered(&mut rec3, &st, 10, 20, 110, 40, "");
    assert!(rec3.calls.is_empty());
    // Left-aligned: same y, x as given.
    let mut rec4 = Rec::default();
    draw_text_left(&mut rec4, &st, 12, 20, 40, "Hi");
    assert!(rec4.calls.contains(&"string:12,34,Hi".to_string()), "{:?}", rec4.calls);
}
