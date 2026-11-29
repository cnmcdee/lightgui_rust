//! The shared style manager, a port of `widgets/core/xframe_core.h`
//! `SStyle` / `SStyle_Manager`. Every demo registers the same two styles:
//! `default` and `dark`, with the exact Srgb values from the C++ mains.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Srgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Srgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Srgb { r, g, b }
    }
    /// Mix toward white by `t` (0.0..1.0) — hover highlight.
    pub fn lighten(self, t: f32) -> Srgb {
        let m = |c: u8| (c as f32 + (255.0 - c as f32) * t).round() as u8;
        Srgb::new(m(self.r), m(self.g), m(self.b))
    }
    /// Mix toward black by `t` (0.0..1.0) — pressed shade.
    pub fn darken(self, t: f32) -> Srgb {
        let m = |c: u8| (c as f32 * (1.0 - t)).round() as u8;
        Srgb::new(m(self.r), m(self.g), m(self.b))
    }
}

#[derive(Debug, Clone)]
pub struct Style {
    pub name: &'static str,
    pub fill: Srgb,
    pub outline: Srgb,
    pub text: Srgb,
    pub line: Srgb,
    pub radius: u16,
    pub line_width: u16,
    pub font: &'static str,
}

pub const FONT_DEFAULT: &str = "-misc-fixed-medium-r-normal--13-*";

/// `default` style, exactly as registered by every C++ demo main.
pub const STYLE_DEFAULT: Style = Style {
    name: "default",
    fill: Srgb::new(225, 225, 225),
    outline: Srgb::new(120, 120, 120),
    text: Srgb::new(60, 60, 60),
    line: Srgb::new(20, 20, 20),
    radius: 6,
    line_width: 1,
    font: FONT_DEFAULT,
};

/// `dark` style, exactly as registered by every C++ demo main.
pub const STYLE_DARK: Style = Style {
    name: "dark",
    fill: Srgb::new(45, 45, 48),
    outline: Srgb::new(20, 20, 22),
    text: Srgb::new(200, 200, 200),
    line: Srgb::new(240, 240, 240),
    radius: 6,
    line_width: 1,
    font: FONT_DEFAULT,
};

#[derive(Debug, Clone)]
pub struct StyleManager {
    styles: Vec<Style>,
    active: usize,
}

impl Default for StyleManager {
    fn default() -> Self {
        Self::new()
    }
}

impl StyleManager {
    pub fn new() -> Self {
        StyleManager {
            styles: vec![STYLE_DEFAULT, STYLE_DARK],
            active: 0,
        }
    }

    pub fn set_active_by_name(&mut self, name: &str) -> bool {
        if let Some(i) = self.styles.iter().position(|s| s.name == name) {
            self.active = i;
            true
        } else {
            false
        }
    }

    pub fn active(&self) -> &Style {
        &self.styles[self.active]
    }

    pub fn resolve(&self, name: &str) -> Option<&Style> {
        self.styles.iter().find(|s| s.name == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_and_dark() {
        let mut m = StyleManager::new();
        assert_eq!(m.active().name, "default");
        assert_eq!(m.active().fill, Srgb::new(225, 225, 225));
        assert!(m.set_active_by_name("dark"));
        assert_eq!(m.active().fill, Srgb::new(45, 45, 48));
        assert!(!m.set_active_by_name("nope"));
        assert_eq!(m.resolve("default").unwrap().text, Srgb::new(60, 60, 60));
        assert_eq!(
            Srgb::new(100, 100, 100).lighten(0.5),
            Srgb::new(178, 178, 178)
        );
        assert_eq!(Srgb::new(100, 100, 100).darken(0.5), Srgb::new(50, 50, 50));
    }
}
