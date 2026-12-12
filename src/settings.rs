//! Persistent settings and the folders Rupnow uses.
use crate::theme::MAUVE;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Settings {
    // look
    pub flavor: usize,
    pub accent: usize,
    pub custom_accent: Option<[u8; 3]>,
    pub editor_bg: usize,
    pub font_choice: usize, // 0 JetBrains Mono, 1 egui built-in mono, 2 custom file
    pub custom_font: String,
    pub font_size: f32,
    pub ui_font_size: f32,
    pub ui_mono: bool,
    pub line_height: f32,
    pub ui_scale: f32,
    pub rounding: f32,
    // editor
    pub show_console: bool,
    pub show_gutter: bool,
    pub show_explorer: bool,
    pub highlight_line: bool,
    pub tab_width: usize,
    pub auto_indent: bool,
    pub autofill: bool, // auto-close brackets/quotes + Tab snippets
    pub vim_mode: bool, // Vim/Neovim keybindings
    pub syn: BTreeMap<String, [u8; 3]>,
    /// per-part interface colour overrides (see theme::UI_PARTS)
    pub ui: BTreeMap<String, [u8; 3]>,
    pub ui_spacing: f32,
    pub border_width: f32,
    pub bg_image: String,
    pub bg_opacity: f32,
    pub panel_alpha: f32,
    pub bg_fit: usize, // 0 cover, 1 contain, 2 stretch
    pub app_icon: String,
    // running
    pub args: String,
    pub auto_stdin_file: bool, // feed <name>.in / input.txt to the program's stdin
    // toolchains
    pub auto_toolchains: bool, // install a missing compiler/interpreter when you press Run
    pub ask_setup: bool,       // offer to install missing tools at startup
    // rust
    pub edition: String,
    pub release: bool,
    pub rust_flags: String,
    pub rustc: String,
    pub cargo: String,
    // c
    pub c_std: String,
    pub c_opt: usize,
    pub c_debug: bool,
    pub c_flags: String,
    pub c_compiler: String,
    pub c_unbuffered: bool,
    // c++
    pub cpp_std: String,
    pub cpp_compiler: String,
    // holyc
    pub holyc_compiler: String,
    pub holyc_flags: String,
    // python
    pub py_auto_install: bool,
    pub py_shared_env: bool,
    pub py_interpreter: String,
    // session
    pub workspace: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            flavor: 0,
            accent: MAUVE,
            custom_accent: None,
            editor_bg: 0,
            font_choice: 0,
            custom_font: String::new(),
            font_size: 15.0,
            ui_font_size: 14.0,
            ui_mono: true,
            line_height: 1.35,
            ui_scale: 1.0,
            rounding: 6.0,
            show_console: true,
            show_gutter: true,
            show_explorer: true,
            highlight_line: true,
            tab_width: 4,
            auto_indent: true,
            autofill: true,
            vim_mode: false,
            syn: BTreeMap::new(),
            ui: BTreeMap::new(),
            ui_spacing: 1.0,
            border_width: 1.0,
            bg_image: String::new(),
            bg_opacity: 0.35,
            panel_alpha: 0.82,
            bg_fit: 0,
            app_icon: String::new(),
            args: String::new(),
            auto_stdin_file: true,
            auto_toolchains: true,
            ask_setup: true,
            edition: "2021".into(),
            release: false,
            rust_flags: String::new(),
            rustc: String::new(),
            cargo: String::new(),
            c_std: "gnu11".into(),
            c_opt: 0,
            c_debug: true,
            c_flags: String::new(),
            c_compiler: String::new(),
            c_unbuffered: true,
            cpp_std: "gnu++17".into(),
            cpp_compiler: String::new(),
            holyc_compiler: String::new(),
            holyc_flags: String::new(),
            py_auto_install: true,
            py_shared_env: false,
            py_interpreter: String::new(),
            workspace: String::new(),
        }
    }
}

fn env_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|s| !s.is_empty()).map(PathBuf::from)
}

pub fn config_dir() -> PathBuf {
    let base = if cfg!(windows) {
        env_dir("APPDATA")
    } else {
        env_dir("XDG_CONFIG_HOME").or_else(|| env_dir("HOME").map(|h| h.join(".config")))
    };
    base.unwrap_or_else(std::env::temp_dir).join("Rupnow")
}

/// Shared python env and downloaded toolchains live here.
pub fn data_dir() -> PathBuf {
    let base = if cfg!(windows) {
        env_dir("LOCALAPPDATA").or_else(|| env_dir("APPDATA"))
    } else {
        env_dir("XDG_DATA_HOME").or_else(|| env_dir("HOME").map(|h| h.join(".local").join("share")))
    };
    base.unwrap_or_else(std::env::temp_dir).join("Rupnow")
}

/// Scratch files and build output for unsaved/single-file runs.
pub fn temp_dir() -> PathBuf {
    std::env::temp_dir().join("rupnow")
}

fn path() -> PathBuf {
    config_dir().join("settings.json")
}

pub fn load() -> Settings {
    std::fs::read_to_string(path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn save(s: &Settings) {
    let p = path();
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if let Ok(j) = serde_json::to_string_pretty(s) {
        let _ = std::fs::write(p, j);
    }
}
