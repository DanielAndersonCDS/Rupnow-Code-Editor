//! Python tokenizer.
use super::{
    at_line_start, is_id, is_id_start, line_end, number_end, word_before, K_ATTR, K_COMMENT, K_FN, K_KEYWORD, K_NUMBER, K_OP, K_SELF,
    K_STRING, K_TYPE, PLAIN,
};

const KEYWORDS: &[&str] = &[
    "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif", "else", "except", "finally", "for",
    "from", "global", "if", "import", "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while", "with",
    "yield",
];
const TYPES: &[&str] = &["int", "float", "str", "bool", "list", "dict", "set", "tuple", "bytes", "bytearray", "object", "complex", "frozenset", "type"];

/// End of a string literal. `q` is the index of the opening quote.
fn string_end(b: &[u8], q: usize) -> usize {
    let n = b.len();
    let quote = b[q];
    if q + 2 < n && b[q + 1] == quote && b[q + 2] == quote {
        let mut j = q + 3;
        while j < n {
            if b[j] == b'\\' {
                j += 2;
            } else if b[j] == quote && j + 2 < n && b[j + 1] == quote && b[j + 2] == quote {
                return j + 3;
            } else {
                j += 1;
            }
        }
        return n;
    }
    let mut j = q + 1;
    while j < n {
        if b[j] == b'\\' {
            j += 2;
        } else if b[j] == quote {
            return j + 1;
        } else if b[j] == b'\n' {
            return j;
        } else {
            j += 1;
        }
    }
    n
}

fn is_str_prefix(w: &[u8]) -> bool {
    w.len() <= 2 && !w.is_empty() && w.iter().all(|c| matches!(c.to_ascii_lowercase(), b'r' | b'u' | b'b' | b'f'))
}

pub fn token_at(b: &[u8], i: usize) -> Option<(usize, usize)> {
    let n = b.len();
    let c = b[i];
    if c == b'#' {
        return Some((K_COMMENT, line_end(b, i)));
    }
    if c == b'"' || c == b'\'' {
        return Some((K_STRING, string_end(b, i)));
    }
    if c == b'@' && at_line_start(b, i) {
        let mut j = i + 1;
        while j < n && (is_id(b[j]) || b[j] == b'.') {
            j += 1;
        }
        return Some((K_ATTR, j));
    }
    if c.is_ascii_digit() || (c == b'.' && i + 1 < n && b[i + 1].is_ascii_digit() && !(i > 0 && is_id(b[i - 1]))) {
        let s = if c == b'.' { i + 1 } else { i };
        return Some((K_NUMBER, number_end(b, s)));
    }
    if is_id_start(c) {
        let mut j = i;
        while j < n && is_id(b[j]) {
            j += 1;
        }
        if j < n && (b[j] == b'"' || b[j] == b'\'') && is_str_prefix(&b[i..j]) {
            return Some((K_STRING, string_end(b, j)));
        }
        let w = std::str::from_utf8(&b[i..j]).unwrap_or("");
        if KEYWORDS.contains(&w) {
            return Some((K_KEYWORD, j));
        }
        if w == "True" || w == "False" || w == "None" {
            return Some((K_NUMBER, j));
        }
        if w == "self" || w == "cls" {
            return Some((K_SELF, j));
        }
        let prev = word_before(b, i);
        if prev == b"def" {
            return Some((K_FN, j));
        }
        if prev == b"class" || TYPES.contains(&w) || b[i].is_ascii_uppercase() {
            return Some((K_TYPE, j));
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
    if b"+-*/%=<>!&|^~".contains(&c) {
        let mut j = i;
        while j < n && b"+-*/%=<>!&|^~".contains(&b[j]) {
            j += 1;
        }
        return Some((K_OP, j));
    }
    None
}
