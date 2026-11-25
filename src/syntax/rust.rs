//! Rust tokenizer (from DevRust).
use super::{is_id, is_id_start, K_ATTR, K_COMMENT, K_FN, K_KEYWORD, K_LIFETIME, K_MACRO, K_NUMBER, K_OP, K_STRING, K_TYPE, PLAIN};

const KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false", "fn", "for", "if",
    "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct",
    "super", "trait", "true", "type", "unsafe", "use", "where", "while",
];
const PRIMS: &[&str] = &[
    "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "u128", "usize", "f32", "f64", "bool", "char", "str",
];


/// Returns (token kind or None for plain, end byte) for the token starting at i, if any.
pub fn token_at(b: &[u8], i: usize) -> Option<(usize, usize)> {
    let n = b.len();
    let c = b[i];
    if c == b'/' && i + 1 < n && b[i + 1] == b'/' {
        let mut j = i;
        while j < n && b[j] != b'\n' {
            j += 1;
        }
        return Some((K_COMMENT, j));
    }
    if c == b'/' && i + 1 < n && b[i + 1] == b'*' {
        let (mut j, mut depth) = (i + 2, 1);
        while j < n && depth > 0 {
            if b[j] == b'/' && j + 1 < n && b[j + 1] == b'*' {
                depth += 1;
                j += 2;
            } else if b[j] == b'*' && j + 1 < n && b[j + 1] == b'/' {
                depth -= 1;
                j += 2;
            } else {
                j += 1;
            }
        }
        return Some((K_COMMENT, j));
    }
    if c == b'"' {
        let mut j = i + 1;
        while j < n {
            if b[j] == b'\\' {
                j += 2;
            } else if b[j] == b'"' {
                j += 1;
                break;
            } else {
                j += 1;
            }
        }
        return Some((K_STRING, j.min(n)));
    }
    if c == b'\'' {
        if i + 1 < n && is_id_start(b[i + 1]) {
            let mut j = i + 1;
            while j < n && is_id(b[j]) {
                j += 1;
            }
            if !(j < n && b[j] == b'\'') {
                return Some((K_LIFETIME, j));
            }
        }
        let mut j = i + 1;
        let lim = (i + 12).min(n);
        while j < lim {
            if b[j] == b'\\' {
                j += 2;
            } else if b[j] == b'\'' {
                return Some((K_STRING, j + 1));
            } else if b[j] == b'\n' {
                break;
            } else {
                j += 1;
            }
        }
        return None;
    }
    if c.is_ascii_digit() {
        let mut j = i;
        while j < n && (is_id(b[j]) || (b[j] == b'.' && j + 1 < n && b[j + 1].is_ascii_digit())) {
            j += 1;
        }
        return Some((K_NUMBER, j));
    }
    if c == b'#' {
        let mut j = i + 1;
        if j < n && b[j] == b'!' {
            j += 1;
        }
        if j < n && b[j] == b'[' {
            while j < n && b[j] != b']' && b[j] != b'\n' {
                j += 1;
            }
            return Some((K_ATTR, (j + 1).min(n)));
        }
        return None;
    }
    if is_id_start(c) {
        let mut j = i;
        while j < n && is_id(b[j]) {
            j += 1;
        }
        let w = std::str::from_utf8(&b[i..j]).unwrap_or("");
        // raw strings r"..", r#".."#, br".."
        if (w == "r" || w == "br") && j < n && (b[j] == b'"' || b[j] == b'#') {
            let mut k = j;
            let mut hashes = 0;
            while k < n && b[k] == b'#' {
                hashes += 1;
                k += 1;
            }
            if k < n && b[k] == b'"' {
                k += 1;
                while k < n {
                    if b[k] == b'"' && (0..hashes).all(|h| k + 1 + h < n && b[k + 1 + h] == b'#') {
                        return Some((K_STRING, k + 1 + hashes));
                    }
                    k += 1;
                }
                return Some((K_STRING, n));
            }
        }
        if KEYWORDS.contains(&w) {
            return Some((K_KEYWORD, j));
        }
        if j < n && b[j] == b'!' && !(j + 1 < n && b[j + 1] == b'=') {
            return Some((K_MACRO, j + 1));
        }
        if PRIMS.contains(&w) || b[i].is_ascii_uppercase() {
            return Some((K_TYPE, j));
        }
        let mut k = j;
        while k < n && (b[k] == b' ' || b[k] == b'\t') {
            k += 1;
        }
        if k < n && (b[k] == b'(' || (b[k] == b':' && k + 2 < n && b[k + 1] == b':' && b[k + 2] == b'<')) {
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
