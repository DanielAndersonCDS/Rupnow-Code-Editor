//! Syntax highlighting: one stateless tokenizer per language, shared token kinds.
use eframe::egui::{self, Color32, FontId};
use std::path::Path;

mod c;
mod cpp;
mod data;
mod holyc;
mod markdown;
mod python;
mod rust;

pub const K_COMMENT: usize = 0;
pub const K_STRING: usize = 1;
pub const K_NUMBER: usize = 2;
pub const K_KEYWORD: usize = 3;
pub const K_TYPE: usize = 4;
pub const K_FN: usize = 5;
pub const K_MACRO: usize = 6;
pub const K_LIFETIME: usize = 7;
pub const K_ATTR: usize = 8;
pub const K_OP: usize = 9;
pub const K_SELF: usize = 10;
pub const NKINDS: usize = 11;
/// "no colour": an ordinary identifier.
pub const PLAIN: usize = usize::MAX;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Rust,
    C,
    Cpp,
    Python,
    Markdown,
    HolyC,
    Data,
    Text,
}

impl Lang {
    pub fn from_path(p: &Path) -> Lang {
        match p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref() {
            Some("rs") => Lang::Rust,
            Some("c") | Some("h") => Lang::C,
            Some("cpp") | Some("cc") | Some("cxx") | Some("c++") | Some("hpp") | Some("hh") | Some("hxx") => Lang::Cpp,
            Some("md") | Some("markdown") => Lang::Markdown,
            Some("hc") | Some("zc") => Lang::HolyC,
            Some("in") | Some("out") | Some("ans") | Some("json") | Some("toml") | Some("yaml") | Some("yml") | Some("ini") | Some("cfg")
            | Some("conf") | Some("csv") | Some("tsv") | Some("log") => Lang::Data,
            Some("py") | Some("pyw") => Lang::Python,
            _ => Lang::Text,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Lang::Rust => "Rust",
            Lang::C => "C",
            Lang::Cpp => "C++",
            Lang::Markdown => "Markdown",
            Lang::HolyC => "HolyC",
            Lang::Data => "Data",
            Lang::Python => "Python",
            Lang::Text => "Text",
        }
    }
    pub fn ext(self) -> &'static str {
        match self {
            Lang::Rust => "rs",
            Lang::C => "c",
            Lang::Cpp => "cpp",
            Lang::Markdown => "md",
            Lang::HolyC => "HC",
            Lang::Data => "in",
            Lang::Python => "py",
            Lang::Text => "txt",
        }
    }
    /// Line-comment prefix (empty for plain text).
    pub fn comment(self) -> &'static str {
        match self {
            Lang::Rust | Lang::C | Lang::Cpp | Lang::HolyC => "//",
            Lang::Data => "#",
            Lang::Python => "#",
            Lang::Text | Lang::Markdown => "",
        }
    }
    pub fn is_c_family(self) -> bool {
        matches!(self, Lang::C | Lang::Cpp | Lang::HolyC)
    }
}

pub fn is_id_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}
pub fn is_id(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}
/// True if only spaces/tabs precede position i on its line.
pub fn at_line_start(b: &[u8], i: usize) -> bool {
    let mut k = i;
    while k > 0 && (b[k - 1] == b' ' || b[k - 1] == b'\t') {
        k -= 1;
    }
    k == 0 || b[k - 1] == b'\n'
}
pub fn line_end(b: &[u8], i: usize) -> usize {
    let mut j = i;
    while j < b.len() && b[j] != b'\n' {
        j += 1;
    }
    j
}
/// The identifier that ends just before position i (spaces skipped).
pub fn word_before(b: &[u8], i: usize) -> &[u8] {
    let mut e = i;
    while e > 0 && (b[e - 1] == b' ' || b[e - 1] == b'\t') {
        e -= 1;
    }
    let mut s = e;
    while s > 0 && is_id(b[s - 1]) {
        s -= 1;
    }
    &b[s..e]
}
/// End of a numeric literal starting at i (handles 1_000, 0xFF, 3.14, 1e-5, suffixes).
pub fn number_end(b: &[u8], i: usize) -> usize {
    let n = b.len();
    let hex = b[i] == b'0' && i + 1 < n && (b[i + 1] == b'x' || b[i + 1] == b'X');
    let mut j = i;
    while j < n {
        let c = b[j];
        let dot = c == b'.' && j + 1 < n && b[j + 1].is_ascii_digit();
        let sign = (c == b'+' || c == b'-')
            && !hex
            && j > i
            && (b[j - 1] == b'e' || b[j - 1] == b'E')
            && j + 1 < n
            && b[j + 1].is_ascii_digit();
        if is_id(c) || dot || sign {
            j += 1;
        } else {
            break;
        }
    }
    j
}

type TokFn = fn(&[u8], usize) -> Option<(usize, usize)>;

fn tok_for(lang: Lang) -> Option<TokFn> {
    match lang {
        Lang::Rust => Some(rust::token_at),
        Lang::C => Some(c::token_at),
        Lang::Cpp => Some(cpp::token_at),
        Lang::Python => Some(python::token_at),
        Lang::Markdown => Some(markdown::token_at),
        Lang::HolyC => Some(holyc::token_at),
        Lang::Data => Some(data::token_at),
        Lang::Text => None,
    }
}

/// Build the coloured layout for the whole text.
pub fn highlight(lang: Lang, text: &str, font: &FontId, lh: f32, cols: &[Color32; NKINDS], plain: Color32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    let fmt = |color: Color32| egui::TextFormat { font_id: font.clone(), color, line_height: Some(lh), ..Default::default() };
    let Some(tok) = tok_for(lang) else {
        if !text.is_empty() {
            job.append(text, 0.0, fmt(plain));
        }
        return job;
    };
    let b = text.as_bytes();
    let n = b.len();
    let mut i = 0;
    let mut plain_from = 0;
    while i < n {
        match tok(b, i) {
            Some((kind, end)) => {
                let end = end.max(i + 1).min(n);
                if kind == PLAIN {
                    i = end; // stays part of the pending plain run
                    continue;
                }
                if plain_from < i {
                    if let Some(t) = text.get(plain_from..i) {
                        job.append(t, 0.0, fmt(plain));
                    }
                }
                if let Some(t) = text.get(i..end) {
                    job.append(t, 0.0, fmt(cols[kind.min(NKINDS - 1)]));
                }
                i = end;
                plain_from = end;
            }
            None => i += 1,
        }
    }
    if plain_from < n {
        if let Some(t) = text.get(plain_from..n) {
            job.append(t, 0.0, fmt(plain));
        }
    }
    job
}

/// Which token kind (K_*) is at this character index? Used by the right-click colour menu.
pub fn kind_at(lang: Lang, text: &str, char_idx: usize) -> Option<usize> {
    let tok = tok_for(lang)?;
    let b = text.as_bytes();
    let n = b.len();
    let target = text.char_indices().nth(char_idx).map(|(bi, _)| bi).unwrap_or(n);
    let mut i = 0;
    while i < n && i <= target {
        match tok(b, i) {
            Some((kind, end)) => {
                let end = end.max(i + 1).min(n);
                if target < end {
                    return if kind == PLAIN { None } else { Some(kind) };
                }
                i = end;
            }
            None => i += 1,
        }
    }
    None
}
