//! Data / config files: .in .out .json .toml .yaml .ini .cfg .csv .log
use super::{at_line_start, is_id, is_id_start, line_end, number_end, K_COMMENT, K_FN, K_KEYWORD, K_NUMBER, K_STRING, K_TYPE, PLAIN};

fn key_follows(b: &[u8], mut j: usize) -> bool {
    let n = b.len();
    while j < n && (b[j] == b' ' || b[j] == b'\t') {
        j += 1;
    }
    j < n && (b[j] == b':' || b[j] == b'=')
}

pub fn token_at(b: &[u8], i: usize) -> Option<(usize, usize)> {
    let n = b.len();
    let c = b[i];
    if c == b'#' || (c == b';' && at_line_start(b, i)) {
        return Some((K_COMMENT, line_end(b, i)));
    }
    if c == b'[' && at_line_start(b, i) {
        let e = line_end(b, i);
        let mut j = i + 1;
        while j < e && b[j] != b']' {
            j += 1;
        }
        if j < e {
            return Some((K_TYPE, j + 1)); // [section]
        }
        return None;
    }
    if c == b'"' || c == b'\'' {
        let mut j = i + 1;
        let mut closed = false;
        while j < n {
            if b[j] == b'\\' {
                j += 2;
            } else if b[j] == c {
                j += 1;
                closed = true;
                break;
            } else if b[j] == b'\n' {
                break;
            } else {
                j += 1;
            }
        }
        let j = j.min(n);
        if c == b'\'' && !closed {
            return None; // an apostrophe in plain text
        }
        return Some((if key_follows(b, j) { K_FN } else { K_STRING }, j));
    }
    if c.is_ascii_digit() {
        return Some((K_NUMBER, number_end(b, i)));
    }
    if (c == b'-' || c == b'+') && i + 1 < n && b[i + 1].is_ascii_digit() && (i == 0 || !is_id(b[i - 1])) {
        return Some((K_NUMBER, number_end(b, i + 1)));
    }
    if is_id_start(c) {
        let mut j = i;
        while j < n && (is_id(b[j]) || b[j] == b'-' || b[j] == b'.') {
            j += 1;
        }
        let w = std::str::from_utf8(&b[i..j]).unwrap_or("");
        if matches!(w, "true" | "false" | "null" | "yes" | "no" | "on" | "off" | "True" | "False" | "None") {
            return Some((K_KEYWORD, j));
        }
        if key_follows(b, j) {
            return Some((K_FN, j));
        }
        return Some((PLAIN, j));
    }
    None
}
