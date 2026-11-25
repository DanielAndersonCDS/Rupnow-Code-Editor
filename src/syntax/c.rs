//! C tokenizer.
use super::{
    at_line_start, is_id, is_id_start, line_end, number_end, word_before, K_ATTR, K_COMMENT, K_FN, K_KEYWORD, K_MACRO, K_NUMBER, K_OP,
    K_STRING, K_TYPE, PLAIN,
};

const KEYWORDS: &[&str] = &[
    "auto", "break", "case", "const", "continue", "default", "do", "else", "enum", "extern", "for", "goto", "if", "inline", "register",
    "restrict", "return", "sizeof", "static", "struct", "switch", "typedef", "union", "volatile", "while", "_Alignas", "_Alignof",
    "_Atomic", "_Complex", "_Generic", "_Noreturn", "_Static_assert", "_Thread_local", "true", "false",
];
const TYPES: &[&str] = &[
    "int", "char", "short", "long", "float", "double", "void", "signed", "unsigned", "bool", "_Bool", "size_t", "ssize_t", "FILE",
    "va_list", "ptrdiff_t", "wchar_t",
];

fn is_include_line(b: &[u8], i: usize) -> bool {
    let mut k = i;
    while k > 0 && b[k - 1] != b'\n' {
        k -= 1;
    }
    let s = std::str::from_utf8(&b[k..i]).unwrap_or("");
    s.trim_start().strip_prefix('#').map(|r| r.trim_start().starts_with("include")).unwrap_or(false)
}

pub fn token_at(b: &[u8], i: usize) -> Option<(usize, usize)> {
    let n = b.len();
    let c = b[i];
    if c == b'/' && i + 1 < n && b[i + 1] == b'/' {
        return Some((K_COMMENT, line_end(b, i)));
    }
    if c == b'/' && i + 1 < n && b[i + 1] == b'*' {
        let mut j = i + 2;
        while j < n && !(b[j] == b'*' && j + 1 < n && b[j + 1] == b'/') {
            j += 1;
        }
        return Some((K_COMMENT, (j + 2).min(n)));
    }
    if c == b'#' && at_line_start(b, i) {
        let mut j = i + 1;
        while j < n && (b[j] == b' ' || b[j] == b'\t') {
            j += 1;
        }
        while j < n && is_id(b[j]) {
            j += 1;
        }
        return Some((K_ATTR, j));
    }
    if c == b'<' && is_include_line(b, i) {
        let mut j = i + 1;
        while j < n && b[j] != b'>' && b[j] != b'\n' {
            j += 1;
        }
        if j < n && b[j] == b'>' {
            return Some((K_STRING, j + 1));
        }
    }
    if c == b'"' || c == b'\'' {
        let mut j = i + 1;
        while j < n {
            if b[j] == b'\\' {
                j += 2;
            } else if b[j] == c {
                j += 1;
                break;
            } else if b[j] == b'\n' {
                break;
            } else {
                j += 1;
            }
        }
        return Some((K_STRING, j.min(n)));
    }
    if c.is_ascii_digit() {
        return Some((K_NUMBER, number_end(b, i)));
    }
    if is_id_start(c) {
        let mut j = i;
        while j < n && is_id(b[j]) {
            j += 1;
        }
        let w = std::str::from_utf8(&b[i..j]).unwrap_or("");
        if KEYWORDS.contains(&w) {
            return Some((K_KEYWORD, j));
        }
        if TYPES.contains(&w) || w.ends_with("_t") {
            return Some((K_TYPE, j));
        }
        let prev = word_before(b, i);
        if prev == b"struct" || prev == b"enum" || prev == b"union" {
            return Some((K_TYPE, j));
        }
        let upper = w.bytes().all(|x| x.is_ascii_uppercase() || x.is_ascii_digit() || x == b'_') && w.len() >= 2;
        if upper {
            return Some((K_MACRO, j));
        }
        let mut k = j;
        while k < n && (b[k] == b' ' || b[k] == b'\t') {
            k += 1;
        }
        if k < n && b[k] == b'(' {
            return Some((K_FN, j));
        }
        return Some((PLAIN, j));
    }
    if b"+-*/%=<>!&|^~?".contains(&c) {
        let mut j = i;
        while j < n && b"+-*/%=<>!&|^~?".contains(&b[j]) && !(j > i && b[j] == b'/' && j + 1 < n && (b[j + 1] == b'/' || b[j + 1] == b'*')) {
            j += 1;
        }
        return Some((K_OP, j));
    }
    None
}
