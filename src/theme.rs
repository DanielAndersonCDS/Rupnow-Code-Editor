//! Catppuccin palettes, fonts and egui styling.
#![allow(dead_code)]
use crate::settings::Settings;
use eframe::egui::{self, Color32, FontId, Stroke};

static JBM: &[u8] = include_bytes!("../assets/JetBrainsMono-Regular.ttf");
pub type Pal = [Color32; 26];

// ───────────────────────── Catppuccin palettes ─────────────────────────
// order: 14 accents, then text, subtext1, subtext0, overlay2, overlay1, overlay0,
// surface2, surface1, surface0, base, mantle, crust
pub const NAMES: [&str; 14] = [
    "Rosewater", "Flamingo", "Pink", "Mauve", "Red", "Maroon", "Peach", "Yellow", "Green", "Teal",
    "Sky", "Sapphire", "Blue", "Lavender",
];
pub const FLAVORS: [&str; 4] = ["Mocha", "Macchiato", "Frappé", "Latte"];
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
pub const OV0: usize = 19;
pub const S2: usize = 20;
pub const S1: usize = 21;
pub const S0: usize = 22;
pub const BASE: usize = 23;
pub const MANTLE: usize = 24;
pub const CRUST: usize = 25;

pub const PALS: [[u32; 26]; 4] = [
    [0xf5e0dc, 0xf2cdcd, 0xf5c2e7, 0xcba6f7, 0xf38ba8, 0xeba0ac, 0xfab387, 0xf9e2af, 0xa6e3a1, 0x94e2d5, 0x89dceb, 0x74c7ec, 0x89b4fa, 0xb4befe,
     0xcdd6f4, 0xbac2de, 0xa6adc8, 0x9399b2, 0x7f849c, 0x6c7086, 0x585b70, 0x45475a, 0x313244, 0x1e1e2e, 0x181825, 0x11111b],
    [0xf4dbd6, 0xf0c6c6, 0xf5bde6, 0xc6a0f6, 0xed8796, 0xee99a0, 0xf5a97f, 0xeed49f, 0xa6da95, 0x8bd5ca, 0x91d7e3, 0x7dc4e4, 0x8aadf4, 0xb7bdf8,
     0xcad3f5, 0xb8c0e0, 0xa5adcb, 0x939ab7, 0x8087a2, 0x6e738d, 0x5b6078, 0x494d64, 0x363a4f, 0x24273a, 0x1e2030, 0x181926],
    [0xf2d5cf, 0xeebebe, 0xf4b8e4, 0xca9ee6, 0xe78284, 0xea999c, 0xef9f76, 0xe5c890, 0xa6d189, 0x81c8be, 0x99d1db, 0x85c1dc, 0x8caaee, 0xbabbf1,
     0xc6d0f5, 0xb5bfe2, 0xa5adce, 0x949cbb, 0x838ba7, 0x737994, 0x626880, 0x51576d, 0x414559, 0x303446, 0x292c3c, 0x232634],
    [0xdc8a78, 0xdd7878, 0xea76cb, 0x8839ef, 0xd20f39, 0xe64553, 0xfe640b, 0xdf8e1d, 0x40a02b, 0x179299, 0x04a5e5, 0x209fb5, 0x1e66f5, 0x7287fd,
     0x4c4f69, 0x5c5f77, 0x6c6f85, 0x7c7f93, 0x8c8fa1, 0x9ca0b0, 0xacb0be, 0xbcc0cc, 0xccd0da, 0xeff1f5, 0xe6e9ef, 0xdce0e8],
];

pub fn hex(h: u32) -> Color32 {
    Color32::from_rgb((h >> 16) as u8, (h >> 8) as u8, h as u8)
}
pub fn pal(flavor: usize) -> Pal {
    let mut out = [Color32::BLACK; 26];
    for (i, h) in PALS[flavor.min(3)].iter().enumerate() {
        out[i] = hex(*h);
    }
    out
}


// syntax token slots: name, default palette index (order must match syntax::K_*)
pub const TOKS: [(&str, usize); 11] = [
    ("Comment", OV0), ("String", GREEN), ("Number", PEACH), ("Keyword", MAUVE), ("Type", YELLOW),
    ("Function", BLUE), ("Macro", SAPPHIRE), ("Lifetime", MAROON), ("Attribute", PINK), ("Operator", SKY),
    ("Self", RED),
];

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
        for (i, (name, idx)) in TOKS.iter().enumerate() {
            out[i] = match self.syn.get(*name) {
                Some([r, g, b]) => Color32::from_rgb(*r, *g, *b),
                None => p[*idx],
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
    let mut v = if s.flavor == 3 { egui::Visuals::light() } else { egui::Visuals::dark() };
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

