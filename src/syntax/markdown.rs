//! Markdown tokenizer (stateless): headings, emphasis, code, links, lists, quotes, fences.
use super::{at_line_start, is_id, line_end, K_ATTR, K_COMMENT, K_FN, K_KEYWORD, K_MACRO, K_OP, K_STRING, K_TYPE, PLAIN};

/// Find `pat` on the same line after position `from`; returns the index just after it.
fn find_on_line(b: &[u8], from: usize, pat: &[u8]) -> Option<usize> {
    let end = line_end(b, from);
    let mut j = from;
    while j + pat.len() <= end {
        if &b[j..j + pat.len()] == pat {
            return Some(j + pat.len());
        }
        j += 1;
    }
    None
}

fn starts(b: &[u8], i: usize, pat: &[u8]) -> bool {
    i + pat.len() <= b.len() && &b[i..i + pat.len()] == pat
}

pub fn token_at(b: &[u8], i: usize) -> Option<(usize, usize)> {
    let n = b.len();
    let c = b[i];
    if c == b'\\' && i + 1 < n {
        // an escaped character is plain text
        return Some((PLAIN, if b[i + 1] < 0x80 { i + 2 } else { i + 1 }));
    }
    if at_line_start(b, i) {
        // fenced code block: everything up to and including the closing fence
        if starts(b, i, b"```") || starts(b, i, b"~~~") {
            let fence = &b[i..i + 3];
            let mut j = line_end(b, i);
            while j < n {
                let ls = j + 1;
                let le = line_end(b, ls.min(n));
                let mut k = ls;
                while k < le && (b[k] == b' ' || b[k] == b'\t') {
                    k += 1;
                }
                if ls <= n && starts(b, k, fence) {
                    return Some((K_STRING, le));
                }
                if le >= n {
                    break;
                }
                j = le;
            }
            return Some((K_STRING, n));
        }
        // heading
        if c == b'#' {
            let mut j = i;
            while j < n && b[j] == b'#' {
                j += 1;
            }
            if j - i <= 6 && j < n && (b[j] == b' ' || b[j] == b'\n') {
                return Some((K_KEYWORD, line_end(b, i)));
            }
        }
        // block quote
        if c == b'>' {
            return Some((K_COMMENT, line_end(b, i)));
        }
        // horizontal rule
        if (c == b'-' || c == b'*' || c == b'_') && {
            let e = line_end(b, i);
            e - i >= 3 && b[i..e].iter().all(|x| *x == c || *x == b' ')
        } {
            return Some((K_OP, line_end(b, i)));
        }
        // list markers
        if (c == b'-' || c == b'*' || c == b'+') && i + 1 < n && b[i + 1] == b' ' {
            return Some((K_OP, i + 1));
        }
        if c.is_ascii_digit() {
            let mut j = i;
            while j < n && b[j].is_ascii_digit() {
                j += 1;
            }
            if j < n && (b[j] == b'.' || b[j] == b')') && j + 1 < n && b[j + 1] == b' ' {
                return Some((K_OP, j + 1));
            }
        }
    }
    if starts(b, i, b"<!--") {
        let mut j = i + 4;
        while j < n && !starts(b, j, b"-->") {
            j += 1;
        }
        return Some((K_COMMENT, (j + 3).min(n)));
    }
    if c == b'`' {
        return find_on_line(b, i + 1, b"`").map(|e| (K_STRING, e));
    }
    if starts(b, i, b"**") || starts(b, i, b"__") {
        return find_on_line(b, i + 2, &b[i..i + 2]).map(|e| (K_TYPE, e));
    }
    if c == b'*' && i + 1 < n && b[i + 1] != b' ' && b[i + 1] != b'*' {
        return find_on_line(b, i + 1, b"*").filter(|e| b[*e - 2] != b' ').map(|e| (K_ATTR, e));
    }
    if c == b'_' && (i == 0 || !is_id(b[i - 1])) && i + 1 < n && b[i + 1] != b' ' && b[i + 1] != b'_' {
        return find_on_line(b, i + 1, b"_").filter(|e| b[*e - 2] != b' ' && (*e >= n || !is_id(b[*e]))).map(|e| (K_ATTR, e));
    }
    if c == b'[' {
        if let Some(e) = find_on_line(b, i + 1, b"]") {
            return Some((K_FN, e));
        }
    }
    if c == b'(' && i > 0 && b[i - 1] == b']' {
        return find_on_line(b, i + 1, b")").map(|e| (K_MACRO, e));
    }
    None
}
