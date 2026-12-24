//! Built-in palettes (Catppuccin, Bloomberg, NASA, TradingView), fonts and egui styling.
#![allow(dead_code)]
use crate::settings::Settings;
use eframe::egui::{self, Color32, FontId, Stroke};

static JBM: &[u8] = include_bytes!("../assets/JetBrainsMono-Regular.ttf");
pub type Pal = [Color32; 26];

// ───────────────────────── built-in palettes ─────────────────────────
// order: 14 accents, then text, subtext1, subtext0, overlay2, overlay1, overlay0,
// surface2, surface1, surface0, base, mantle, crust
pub const NAMES: [&str; 14] = [
    "Rosewater", "Flamingo", "Pink", "Mauve", "Red", "Maroon", "Peach", "Yellow", "Green", "Teal",
    "Sky", "Sapphire", "Blue", "Lavender",
];
pub const FLAVORS: [&str; 10] = ["Mocha", "Macchiato", "Frappé", "Latte", "Bloomberg", "NASA", "TradingView", "SpaceX", "Old Money", "Matrix"];
pub const PINK: usize = 2;
pub const MAUVE: usize = 3;
pub const RED: usize = 4;
pub const MAROON: usize = 5;
pub const PEACH: usize = 6;
pub const YELLOW: usize = 7;
pub const GREEN: usize = 8;
pub const TEAL: usize = 9;
pub const SKY: usize = 10;
pub const SAPPHIRE: usize = 11;
pub const BLUE: usize = 12;
pub const TEXT: usize = 14;
pub const SUB1: usize = 15;
pub const SUB0: usize = 16;
pub const OV2: usize = 17;
pub const OV1: usize = 18;
pub const OV0: usize = 19;
pub const S2: usize = 20;
pub const S1: usize = 21;
pub const S0: usize = 22;
pub const BASE: usize = 23;
pub const MANTLE: usize = 24;
pub const CRUST: usize = 25;

pub const PALS: [[u32; 26]; 10] = [
    [0xf5e0dc, 0xf2cdcd, 0xf5c2e7, 0xcba6f7, 0xf38ba8, 0xeba0ac, 0xfab387, 0xf9e2af, 0xa6e3a1, 0x94e2d5, 0x89dceb, 0x74c7ec, 0x89b4fa, 0xb4befe,
     0xcdd6f4, 0xbac2de, 0xa6adc8, 0x9399b2, 0x7f849c, 0x6c7086, 0x585b70, 0x45475a, 0x313244, 0x1e1e2e, 0x181825, 0x11111b],
    [0xf4dbd6, 0xf0c6c6, 0xf5bde6, 0xc6a0f6, 0xed8796, 0xee99a0, 0xf5a97f, 0xeed49f, 0xa6da95, 0x8bd5ca, 0x91d7e3, 0x7dc4e4, 0x8aadf4, 0xb7bdf8,
     0xcad3f5, 0xb8c0e0, 0xa5adcb, 0x939ab7, 0x8087a2, 0x6e738d, 0x5b6078, 0x494d64, 0x363a4f, 0x24273a, 0x1e2030, 0x181926],
    [0xf2d5cf, 0xeebebe, 0xf4b8e4, 0xca9ee6, 0xe78284, 0xea999c, 0xef9f76, 0xe5c890, 0xa6d189, 0x81c8be, 0x99d1db, 0x85c1dc, 0x8caaee, 0xbabbf1,
     0xc6d0f5, 0xb5bfe2, 0xa5adce, 0x949cbb, 0x838ba7, 0x737994, 0x626880, 0x51576d, 0x414559, 0x303446, 0x292c3c, 0x232634],
    [0xdc8a78, 0xdd7878, 0xea76cb, 0x8839ef, 0xd20f39, 0xe64553, 0xfe640b, 0xdf8e1d, 0x40a02b, 0x179299, 0x04a5e5, 0x209fb5, 0x1e66f5, 0x7287fd,
     0x4c4f69, 0x5c5f77, 0x6c6f85, 0x7c7f93, 0x8c8fa1, 0x9ca0b0, 0xacb0be, 0xbcc0cc, 0xccd0da, 0xeff1f5, 0xe6e9ef, 0xdce0e8],
    // Bloomberg: black terminal, amber text, market red/green.
    [0xffd0a8, 0xff9e8a, 0xff6ac1, 0xff9d00, 0xff3b30, 0xb3241c, 0xff8c00, 0xffd400, 0x00c853, 0x00bfa5, 0x40c4ff, 0x2979ff, 0x448aff, 0xb388ff,
     0xffb000, 0xe09a00, 0xc08400, 0x8a6a2e, 0x6e5424, 0x523e1b, 0x3a3120, 0x2a2317, 0x1c1810, 0x0a0a0a, 0x000000, 0x050505],
    // NASA: deep space navy, starlight text, NASA red and blue.
    [0xffd9d0, 0xff8a75, 0xff6b9d, 0x4f7dff, 0xfc3d21, 0xb32a17, 0xff9a4d, 0xffd166, 0x6ee7a8, 0x4dd8c8, 0x4dd8ff, 0x2f7bff, 0x6ea8ff, 0x9d8cff,
     0xe8eeff, 0xc3cbe6, 0xa3adcc, 0x7a86ab, 0x5c678a, 0x414b6b, 0x2c3659, 0x1e2748, 0x141b36, 0x0b1026, 0x060a18, 0x03050e],
    // TradingView: its dark chart palette, signature blue, bullish green and bearish red.
    [0xff9fb2, 0xff7f8a, 0xe91e63, 0x2962ff, 0xf23645, 0xb22833, 0xff9800, 0xffb74d, 0x089981, 0x00bcd4, 0x4dd0e1, 0x1976d2, 0x42a5f5, 0x7c4dff,
     0xd1d4dc, 0xb2b5be, 0x9598a1, 0x787b86, 0x5d606b, 0x434651, 0x363a45, 0x2a2e39, 0x22262f, 0x131722, 0x1e222d, 0x0f1219],
    // SpaceX: stainless-steel monochrome on near-black, electric blue and rocket-flame accents.
    [0xe8dcc8, 0xff8a7a, 0xff5c8a, 0x3b82f6, 0xff453a, 0xc0271f, 0xff7a1a, 0xffd23f, 0x32d74b, 0x30d5c8, 0x64d2ff, 0x0a84ff, 0x5ac8fa, 0xa78bfa,
     0xf5f7fa, 0xc7ccd4, 0x9aa1ac, 0x8a93a3, 0x6e7683, 0x555c68, 0x2a2f37, 0x1e2229, 0x15181d, 0x0b0d10, 0x060708, 0x000000],
    // Old Money: ivory paper, forest-green ink, burgundy, gold and navy (light theme).
    [0xd9a5a0, 0xc77b6e, 0xa64d6b, 0x2e5a44, 0x7a1f2b, 0x5c1620, 0xb5652d, 0xb08d57, 0x3e5f44, 0x2f5d62, 0x5a7d8c, 0x2c3e5c, 0x1f3a5f, 0x6b5b73,
     0x23301f, 0x4a4636, 0x6b6350, 0x7a7059, 0x92876d, 0xa79b80, 0xddd2bc, 0xcfc2a8, 0xc0b196, 0xf7f2e7, 0xefe8d8, 0xe5dcc8],
    // Matrix: black terminal, phosphor-green code, the red pill for errors.
    [0xb8ffb8, 0x7dff7d, 0x39ff88, 0x00ff41, 0xff3b3b, 0x8f0011, 0x7dff7d, 0xb8ff00, 0x00b33c, 0x00ffaa, 0x66ffcc, 0x00cc66, 0x00ffd5, 0x99ff99,
     0xb8ffb8, 0x00cc33, 0x00a62a, 0x00a62a, 0x007a1f, 0x005c17, 0x0f3d18, 0x0a2a10, 0x061a0a, 0x030803, 0x000000, 0x010401],
];

pub fn hex(h: u32) -> Color32 {
    Color32::from_rgb((h >> 16) as u8, (h >> 8) as u8, h as u8)
}
pub fn pal(flavor: usize) -> Pal {
    let mut out = [Color32::BLACK; 26];
    for (i, h) in PALS[flavor.min(PALS.len() - 1)].iter().enumerate() {
        out[i] = hex(*h);
    }
    out
}

/// Latte and Old Money are the light themes.
pub fn is_light(flavor: usize) -> bool {
    matches!(flavor, 3 | 8)
}

/// Label for an accent swatch (Catppuccin names only make sense for the first four themes).
pub fn accent_name(flavor: usize, i: usize) -> String {
    if flavor < 4 {
        NAMES[i.min(NAMES.len() - 1)].to_string()
    } else {
        format!("Accent {}", i + 1)
    }
}


// syntax token slots: name, default palette index (order must match syntax::K_*)
pub const TOKS: [(&str, usize); 11] = [
    ("Comment", OV0), ("String", GREEN), ("Number", PEACH), ("Keyword", MAUVE), ("Type", YELLOW),
    ("Function", BLUE), ("Macro", SAPPHIRE), ("Lifetime", MAROON), ("Attribute", PINK), ("Operator", SKY),
    ("Self", RED),
];

/// Palette slot for syntax token `i` in a theme. TradingView follows its Pine editor
/// (blue keywords, orange strings/numbers, muted operators); SpaceX stays monochrome;
/// Old Money uses navy ink, burgundy strings and gold types.
pub fn tok_slot(flavor: usize, i: usize) -> usize {
    let i = i.min(TOKS.len() - 1);
    match flavor {
        6 => [OV2, PEACH, PEACH, MAUVE, TEAL, BLUE, YELLOW, MAROON, PINK, SUB0, RED][i],
        7 => [OV0, SUB1, PEACH, MAUVE, SKY, BLUE, YELLOW, MAROON, PINK, SUB0, RED][i],
        8 => [OV0, RED, PEACH, BLUE, YELLOW, SAPPHIRE, TEAL, MAROON, PINK, SUB0, RED][i],
        9 => [OV1, GREEN, PEACH, MAUVE, YELLOW, BLUE, SAPPHIRE, MAROON, PINK, SKY, RED][i],
        _ => TOKS[i].1,
    }
}

/// Parts of the interface whose colour can be overridden: (key, label, default palette slot).
pub const UI_PARTS: [(&str, &str, usize); 11] = [
    ("window", "Window, menu bar and status bar", MANTLE),
    ("sidebar", "Side panels (files, git, console, preview)", MANTLE),
    ("editor", "Editor background", BASE),
    ("text", "Interface text", TEXT),
    ("button", "Buttons", S0),
    ("button_hover", "Buttons when hovered", S1),
    ("button_active", "Buttons when pressed", S2),
    ("border", "Borders and separators", S1),
    ("run", "Run button", GREEN),
    ("stop", "Stop button", RED),
    ("gutter", "Line numbers", S2),
];

impl Settings {
    pub fn accent_color(&self, p: &Pal) -> Color32 {
        match self.custom_accent {
            Some([r, g, b]) => Color32::from_rgb(r, g, b),
            None => p[self.accent.min(13)],
        }
    }
    pub fn tok_colors(&self, p: &Pal) -> [Color32; 11] {
        let mut out = [Color32::WHITE; 11];
        for (i, (name, _)) in TOKS.iter().enumerate() {
            out[i] = match self.syn.get(*name) {
                Some([r, g, b]) => Color32::from_rgb(*r, *g, *b),
                None => p[tok_slot(self.flavor, i)],
            };
        }
        out
    }
    pub fn editor_bg_color(&self, p: &Pal) -> Color32 {
        self.uc("editor", p[[BASE, MANTLE, CRUST][self.editor_bg.min(2)]])
    }
    /// A per-part colour override, or the default.
    pub fn uc(&self, key: &str, default: Color32) -> Color32 {
        match self.ui.get(key) {
            Some([r, g, b]) => Color32::from_rgb(*r, *g, *b),
            None => default,
        }
    }
    pub fn has_bg(&self) -> bool {
        !self.bg_image.trim().is_empty()
    }
    /// Panel fills become translucent when a background image is set, so the image shows through.
    pub fn fill(&self, c: Color32) -> Color32 {
        if self.has_bg() {
            Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (self.panel_alpha.clamp(0.0, 1.0) * 255.0) as u8)
        } else {
            c
        }
    }
}

pub fn apply_fonts(ctx: &egui::Context, s: &Settings) {
    let mut fd = egui::FontDefinitions::default();
    fd.font_data.insert("jbm".to_owned(), egui::FontData::from_static(JBM).into());
    let mut mono_first = Some("jbm".to_owned());
    match s.font_choice {
        1 => mono_first = None,
        2 => {
            if let Ok(bytes) = std::fs::read(&s.custom_font) {
                fd.font_data.insert("custom".to_owned(), egui::FontData::from_owned(bytes).into());
                mono_first = Some("custom".to_owned());
            }
        }
        _ => {}
    }
    if let Some(n) = mono_first {
        fd.families.get_mut(&egui::FontFamily::Monospace).unwrap().insert(0, n);
    }
    if s.ui_mono {
        fd.families.get_mut(&egui::FontFamily::Proportional).unwrap().insert(0, "jbm".to_owned());
    }
    ctx.set_fonts(fd);
}

pub fn apply_theme(ctx: &egui::Context, s: &Settings) {
    let p = pal(s.flavor);
    let acc = s.accent_color(&p);
    let r = egui::Rounding::same(s.rounding);
    let mut v = if is_light(s.flavor) { egui::Visuals::light() } else { egui::Visuals::dark() };
    v.override_text_color = None;
    let win = s.uc("window", p[MANTLE]);
    let text = s.uc("text", p[TEXT]);
    let btn = s.uc("button", p[S0]);
    v.panel_fill = s.fill(win);
    v.window_fill = win;
    v.extreme_bg_color = s.editor_bg_color(&p);
    v.faint_bg_color = p[S0];
    v.code_bg_color = p[S0];
    v.window_stroke = Stroke::new(s.border_width, s.uc("border", p[S1]));
    v.window_rounding = r;
    v.menu_rounding = r;
    v.hyperlink_color = acc;
    v.warn_fg_color = p[YELLOW];
    v.error_fg_color = p[RED];
    v.selection.bg_fill = Color32::from_rgba_unmultiplied(acc.r(), acc.g(), acc.b(), 90);
    v.selection.stroke = Stroke::new(1.0, acc);
    let w = &mut v.widgets;
    let hover = s.uc("button_hover", p[S1]);
    let press = s.uc("button_active", p[S2]);
    w.noninteractive.bg_fill = win;
    w.noninteractive.weak_bg_fill = win;
    w.noninteractive.bg_stroke = Stroke::new(s.border_width, s.uc("border", p[S0]));
    w.noninteractive.fg_stroke = Stroke::new(1.0, s.uc("text", p[SUB1]));
    w.inactive.bg_fill = btn;
    w.inactive.weak_bg_fill = btn;
    w.inactive.bg_stroke = Stroke::NONE;
    w.inactive.fg_stroke = Stroke::new(1.0, text);
    w.hovered.bg_fill = hover;
    w.hovered.weak_bg_fill = hover;
    w.hovered.bg_stroke = Stroke::new(1.0, p[S2]);
    w.hovered.fg_stroke = Stroke::new(1.0, text);
    w.active.bg_fill = press;
    w.active.weak_bg_fill = press;
    w.active.bg_stroke = Stroke::new(1.0, acc);
    w.active.fg_stroke = Stroke::new(1.0, text);
    w.open.bg_fill = btn;
    w.open.weak_bg_fill = btn;
    w.open.fg_stroke = Stroke::new(1.0, text);
    for x in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        x.rounding = r;
    }
    ctx.style_mut(|st| {
        st.visuals = v;
        let sp = s.ui_spacing.clamp(0.5, 2.5);
        st.spacing.item_spacing = egui::vec2(8.0 * sp, 5.0 * sp);
        st.spacing.button_padding = egui::vec2(9.0 * sp, 4.0 * sp);
        use egui::{FontFamily as FF, TextStyle as TS};
        let u = s.ui_font_size;
        st.text_styles.insert(TS::Heading, FontId::new(u * 1.3, FF::Proportional));
        st.text_styles.insert(TS::Body, FontId::new(u, FF::Proportional));
        st.text_styles.insert(TS::Button, FontId::new(u, FF::Proportional));
        st.text_styles.insert(TS::Small, FontId::new(u * 0.8, FF::Proportional));
        st.text_styles.insert(TS::Monospace, FontId::new(s.font_size, FF::Monospace));
    });
    ctx.set_zoom_factor(s.ui_scale);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tradingview_token_slots() {
        assert_eq!(tok_slot(6, 1), PEACH); // strings are orange, like the Pine editor
        assert_eq!(tok_slot(6, 3), MAUVE); // keywords use the signature blue
        assert_eq!(tok_slot(0, 1), GREEN); // Catppuccin keeps its green strings
    }

    #[test]
    fn light_themes() {
        assert!(is_light(3)); // Latte
        assert!(is_light(8)); // Old Money
        assert!(!is_light(7)); // SpaceX
        assert_eq!(FLAVORS.len(), PALS.len());
    }

    #[test]
    fn new_theme_token_slots() {
        assert_eq!(tok_slot(7, 1), SUB1); // SpaceX: stainless strings
        assert_eq!(tok_slot(8, 3), BLUE); // Old Money: navy keywords
        assert_eq!(tok_slot(8, 1), RED); // Old Money: burgundy strings
        assert_eq!(tok_slot(9, 3), MAUVE); // Matrix: phosphor-green keywords
        assert!(!is_light(9));
    }
}

