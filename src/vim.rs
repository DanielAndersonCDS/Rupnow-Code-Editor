//! Vim/Neovim-style modal editing (pure logic, no UI). All positions are char indices.
//!
//! Supported: Normal / Insert / Visual / Visual-line / `:` and `/` command line.
//! Motions  h j k l w W b B e E 0 ^ $ gg G { } % f F t T ; , n N   (with counts)
//! Operators d c y > <  (dd cc yy >> <<, dw, d$, ciw, di(, ya", 3dd ...)
//! Others   x X D C s S Y r ~ J p P u Ctrl-r o O i a I A v V   and  :w :q :wq :x :q! :N  /search
//! Not (yet): `.` repeat, macros, named registers, marks, `:s`.
use std::cell::RefCell;

thread_local! {
    /// The unnamed register, shared by all tabs on this thread: (text, linewise).
    /// Thread-local so tests running in parallel don't share one register.
    static REG: RefCell<(String, bool)> = const { RefCell::new((String::new(), false)) };
}

fn set_reg(s: String, line: bool) {
    REG.with(|g| *g.borrow_mut() = (s, line));
}
fn get_reg() -> (String, bool) {
    REG.with(|g| g.borrow().clone())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Normal,
    Insert,
    Visual,
    VisualLine,
    Command,
}

#[derive(Default)]
pub struct Outcome {
    pub changed: bool,
    pub save: bool,
    pub quit: bool,
    pub force_quit: bool,
    pub copy: Option<String>,
}

impl Outcome {
    pub fn merge(&mut self, o: Outcome) {
        self.changed |= o.changed;
        self.save |= o.save;
        self.quit |= o.quit;
        self.force_quit |= o.force_quit;
        if o.copy.is_some() {
            self.copy = o.copy;
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum K {
    Excl,
    Incl,
    Line,
}

struct Cmd {
    count: usize,
    given: bool,
    op: Option<char>,
    key: String,
}

enum P {
    More,
    Bad,
    Do(Cmd),
}

pub struct Vim {
    pub mode: Mode,
    pub cur: usize,
    pub anchor: usize,
    pub pending: String,
    pub cmdline: String,
    pub cmd_prefix: char,
    pub want_col: usize,
    /// the (secondary, primary) caret range we last wrote to the text widget
    pub last_range: (usize, usize),
    last_find: Option<(char, bool, bool)>,
    search: String,
    undo: Vec<(String, usize)>,
    redo: Vec<(String, usize)>,
}

impl Default for Vim {
    fn default() -> Self {
        Vim {
            mode: Mode::Normal,
            cur: 0,
            anchor: 0,
            pending: String::new(),
            cmdline: String::new(),
            cmd_prefix: ':',
            want_col: 0,
            last_range: (usize::MAX, usize::MAX),
            last_find: None,
            search: String::new(),
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }
}

// ───────────── text helpers ─────────────
fn ls(b: &[char], i: usize) -> usize {
    let mut k = i.min(b.len());
    while k > 0 && b[k - 1] != '\n' {
        k -= 1;
    }
    k
}
fn le(b: &[char], i: usize) -> usize {
    let mut k = i.min(b.len());
    while k < b.len() && b[k] != '\n' {
        k += 1;
    }
    k
}
fn first_nb(b: &[char], i: usize) -> usize {
    let s = ls(b, i);
    let e = le(b, i);
    let mut k = s;
    while k < e && (b[k] == ' ' || b[k] == '\t') {
        k += 1;
    }
    if k >= e && e > s {
        e - 1
    } else {
        k
    }
}
fn last_in_line(b: &[char], i: usize) -> usize {
    let s = ls(b, i);
    let e = le(b, i);
    if e > s {
        e - 1
    } else {
        s
    }
}
fn clamp_normal(b: &[char], i: usize) -> usize {
    if b.is_empty() {
        return 0;
    }
    let i = i.min(b.len() - 1);
    if b[i] == '\n' && i > 0 && b[i - 1] != '\n' {
        i - 1
    } else {
        i
    }
}
fn line_starts(b: &[char]) -> Vec<usize> {
    let mut v = vec![0];
    for (i, c) in b.iter().enumerate() {
        if *c == '\n' {
            v.push(i + 1);
        }
    }
    v
}
fn line_index(starts: &[usize], i: usize) -> usize {
    starts.partition_point(|s| *s <= i).saturating_sub(1)
}
/// Whole lines (with their newline) touching positions a..=c.
fn lines_between(b: &[char], a: usize, c: usize) -> (usize, usize, bool) {
    let l = ls(b, a);
    let mut h = le(b, c);
    if h < b.len() {
        h += 1;
    }
    (l, h, true)
}
fn line_range(b: &[char], cur: usize, count: usize) -> (usize, usize, bool) {
    let mut c = cur.min(b.len());
    for _ in 1..count {
        let e = le(b, c);
        if e >= b.len() {
            break;
        }
        c = e + 1;
    }
    lines_between(b, cur, c)
}
fn class(c: char, big: bool) -> u8 {
    if c.is_whitespace() {
        0
    } else if big || c.is_alphanumeric() || c == '_' {
        1
    } else {
        2
    }
}
fn w_fwd(b: &[char], mut i: usize, big: bool) -> usize {
    let n = b.len();
    if i >= n {
        return n;
    }
    let c0 = class(b[i], big);
    if c0 != 0 {
        while i < n && class(b[i], big) == c0 {
            i += 1;
        }
    }
    while i < n && class(b[i], big) == 0 {
        i += 1;
    }
    i
}
fn w_back(b: &[char], i: usize, big: bool) -> usize {
    if i == 0 {
        return 0;
    }
    let mut k = i - 1;
    while k > 0 && class(b[k], big) == 0 {
        k -= 1;
    }
    let c = class(b[k], big);
    while k > 0 && class(b[k - 1], big) == c {
        k -= 1;
    }
    k
}
fn w_end(b: &[char], i: usize, big: bool) -> usize {
    let n = b.len();
    let mut k = i + 1;
    if k >= n {
        return n.saturating_sub(1);
    }
    while k < n && class(b[k], big) == 0 {
        k += 1;
    }
    if k >= n {
        return n - 1;
    }
    let c = class(b[k], big);
    while k + 1 < n && class(b[k + 1], big) == c {
        k += 1;
    }
    k
}
/// `cw` changes to the end of the current word (not to the start of the next one).
fn cw_end(b: &[char], i: usize, big: bool) -> usize {
    let c = class(b[i], big);
    let mut k = i;
    while k + 1 < b.len() && class(b[k + 1], big) == c {
        k += 1;
    }
    k
}
fn para(b: &[char], cur: usize, fwd: bool) -> usize {
    let starts = line_starts(b);
    let n = b.len();
    let l = line_index(&starts, cur);
    let blank = |i: usize| -> bool {
        let s = starts[i];
        let e = if i + 1 < starts.len() { starts[i + 1] - 1 } else { n };
        e == s
    };
    if fwd {
        let mut i = l;
        while i < starts.len() && blank(i) {
            i += 1;
        }
        while i < starts.len() && !blank(i) {
            i += 1;
        }
        if i >= starts.len() {
            n
        } else {
            starts[i]
        }
    } else {
        let mut i = l as isize;
        while i >= 0 && blank(i as usize) {
            i -= 1;
        }
        while i >= 0 && !blank(i as usize) {
            i -= 1;
        }
        if i < 0 {
            0
        } else {
            starts[i as usize]
        }
    }
}
fn vertical(b: &[char], cur: usize, delta: isize, want: usize) -> Option<usize> {
    let starts = line_starts(b);
    let l = line_index(&starts, cur);
    let t = (l as isize + delta).clamp(0, starts.len() as isize - 1) as usize;
    if t == l {
        return None;
    }
    let s = starts[t];
    let e = if t + 1 < starts.len() { starts[t + 1] - 1 } else { b.len() };
    let len = e - s;
    let col = if len == 0 { 0 } else { want.min(len - 1) };
    Some(s + col)
}
fn match_bracket(b: &[char], cur: usize) -> Option<usize> {
    let e = le(b, cur);
    let mut p = cur;
    while p < e && !"()[]{}".contains(b[p]) {
        p += 1;
    }
    if p >= e {
        return None;
    }
    let (open, close, fwd) = match b[p] {
        '(' => ('(', ')', true),
        ')' => ('(', ')', false),
        '[' => ('[', ']', true),
        ']' => ('[', ']', false),
        '{' => ('{', '}', true),
        _ => ('{', '}', false),
    };
    let mut depth = 0i32;
    if fwd {
        for j in p + 1..b.len() {
            if b[j] == open {
                depth += 1;
            } else if b[j] == close {
                if depth == 0 {
                    return Some(j);
                }
                depth -= 1;
            }
        }
    } else {
        let mut j = p;
        while j > 0 {
            j -= 1;
            if b[j] == close {
                depth += 1;
            } else if b[j] == open {
                if depth == 0 {
                    return Some(j);
                }
                depth -= 1;
            }
        }
    }
    None
}
fn find_char(b: &[char], cur: usize, ch: char, kind: char, count: usize) -> Option<(usize, K)> {
    let s = ls(b, cur);
    let e = le(b, cur);
    let (mut c, mut pos) = (0usize, cur);
    if kind == 'f' || kind == 't' {
        let mut i = cur + 1;
        while i < e {
            if b[i] == ch {
                c += 1;
                pos = i;
                if c == count {
                    break;
                }
            }
            i += 1;
        }
        if c < count {
            return None;
        }
        Some((if kind == 't' { pos - 1 } else { pos }, K::Incl))
    } else {
        let mut i = cur;
        while i > s {
            i -= 1;
            if b[i] == ch {
                c += 1;
                pos = i;
                if c == count {
                    break;
                }
            }
        }
        if c < count {
            return None;
        }
        Some((if kind == 'T' { pos + 1 } else { pos }, K::Excl))
    }
}
fn search_pos(b: &[char], from: usize, pat: &[char], fwd: bool) -> Option<usize> {
    let (n, m) = (b.len(), pat.len());
    if m == 0 || n < m {
        return None;
    }
    for off in 1..=n {
        let i = if fwd { (from + off) % n } else { (from + n - off % n) % n };
        if i + m <= n && &b[i..i + m] == pat {
            return Some(i);
        }
    }
    None
}
fn bracket_obj(b: &[char], cur: usize, open: char, close: char, around: bool) -> Option<(usize, usize)> {
    if b.is_empty() {
        return None;
    }
    let cur = cur.min(b.len() - 1);
    let mut depth = 0i32;
    let mut start: Option<usize> = None;
    let mut i = cur as isize;
    while i >= 0 {
        let c = b[i as usize];
        if c == open {
            if depth == 0 {
                start = Some(i as usize);
                break;
            }
            depth -= 1;
        } else if c == close && i as usize != cur {
            depth += 1;
        }
        i -= 1;
    }
    let start = start?;
    let mut depth = 0i32;
    let mut end: Option<usize> = None;
    for j in start + 1..b.len() {
        if b[j] == open {
            depth += 1;
        } else if b[j] == close {
            if depth == 0 {
                end = Some(j);
                break;
            }
            depth -= 1;
        }
    }
    let end = end?;
    Some(if around { (start, end + 1) } else { (start + 1, end) })
}
fn text_object(b: &[char], cur: usize, around: bool, obj: char) -> Option<(usize, usize)> {
    match obj {
        'w' | 'W' => {
            if cur >= b.len() {
                return None;
            }
            let big = obj == 'W';
            let c = class(b[cur], big);
            let mut l = cur;
            while l > 0 && b[l - 1] != '\n' && class(b[l - 1], big) == c {
                l -= 1;
            }
            let mut h = cur + 1;
            while h < b.len() && b[h] != '\n' && class(b[h], big) == c {
                h += 1;
            }
            if around && c != 0 {
                let mut h2 = h;
                while h2 < b.len() && (b[h2] == ' ' || b[h2] == '\t') {
                    h2 += 1;
                }
                if h2 > h {
                    h = h2;
                } else {
                    while l > 0 && (b[l - 1] == ' ' || b[l - 1] == '\t') {
                        l -= 1;
                    }
                }
            }
            Some((l, h))
        }
        '"' | '\'' | '`' => {
            let (s, e) = (ls(b, cur), le(b, cur));
            let qs: Vec<usize> = (s..e).filter(|i| b[*i] == obj).collect();
            let mut k = 0;
            while k + 1 < qs.len() {
                if qs[k] <= cur && cur <= qs[k + 1] {
                    return Some(if around { (qs[k], qs[k + 1] + 1) } else { (qs[k] + 1, qs[k + 1]) });
                }
                k += 2;
            }
            None
        }
        '(' | ')' | 'b' => bracket_obj(b, cur, '(', ')', around),
        '{' | '}' | 'B' => bracket_obj(b, cur, '{', '}', around),
        '[' | ']' => bracket_obj(b, cur, '[', ']', around),
        '<' | '>' => bracket_obj(b, cur, '<', '>', around),
        _ => None,
    }
}
fn toggle_case(c: char) -> char {
    if c.is_lowercase() {
        c.to_uppercase().next().unwrap_or(c)
    } else {
        c.to_lowercase().next().unwrap_or(c)
    }
}
fn commit(text: &mut String, b: &[char], out: &mut Outcome) {
    *text = b.iter().collect();
    out.changed = true;
}

// ───────────── command parsing ─────────────
fn digits(c: &[char], i: &mut usize) -> Option<usize> {
    let mut n: Option<usize> = None;
    while *i < c.len() && c[*i].is_ascii_digit() && (c[*i] != '0' || n.is_some()) {
        n = Some(n.unwrap_or(0).saturating_mul(10).saturating_add(c[*i].to_digit(10).unwrap_or(0) as usize));
        *i += 1;
    }
    n
}

fn parse(p: &str, visual: bool) -> P {
    let c: Vec<char> = p.chars().collect();
    let mut i = 0;
    let n1 = digits(&c, &mut i);
    if i >= c.len() {
        return P::More;
    }
    let mut op: Option<char> = None;
    let mut n2: Option<usize> = None;
    let count = |n1: Option<usize>, n2: Option<usize>| n1.unwrap_or(1).saturating_mul(n2.unwrap_or(1)).max(1);
    if !visual && matches!(c[i], 'd' | 'c' | 'y' | '>' | '<') {
        let o = c[i];
        op = Some(o);
        i += 1;
        if i >= c.len() {
            return P::More;
        }
        n2 = digits(&c, &mut i);
        if i >= c.len() {
            return P::More;
        }
        if c[i] == o {
            return if i + 1 == c.len() {
                P::Do(Cmd { count: count(n1, n2), given: n1.is_some() || n2.is_some(), op, key: "line".to_string() })
            } else {
                P::Bad
            };
        }
    }
    let k0 = c[i];
    let need = match k0 {
        'g' | 'f' | 'F' | 't' | 'T' | 'r' => 2,
        'i' | 'a' if op.is_some() => 2,
        _ => 1,
    };
    let rest = c.len() - i;
    if rest < need {
        return P::More;
    }
    if rest > need {
        return P::Bad;
    }
    if k0 == 'g' && c[i + 1] != 'g' {
        return P::Bad;
    }
    let key: String = c[i..].iter().collect();
    P::Do(Cmd { count: count(n1, n2), given: n1.is_some() || n2.is_some(), op, key })
}

impl Vim {
    pub fn status(&self) -> String {
        match self.mode {
            Mode::Normal => format!("NORMAL {}", self.pending),
            Mode::Insert => "INSERT".to_string(),
            Mode::Visual => "VISUAL".to_string(),
            Mode::VisualLine => "V-LINE".to_string(),
            Mode::Command => format!("{}{}", self.cmd_prefix, self.cmdline),
        }
    }

    /// The caret was moved by the mouse or arrow keys.
    pub fn sync_external(&mut self, primary: usize) {
        self.cur = primary;
        self.pending.clear();
        if self.mode == Mode::Command {
            self.mode = Mode::Normal;
        }
    }

    /// Esc in insert mode; `caret` is where the text cursor currently is.
    pub fn leave_insert(&mut self, text: &str, caret: usize) {
        self.mode = Mode::Normal;
        self.pending.clear();
        let b: Vec<char> = text.chars().collect();
        let c = caret.min(b.len());
        let c = if c > 0 && c > ls(&b, c) { c - 1 } else { c };
        self.cur = clamp_normal(&b, c);
        self.want_col = self.cur - ls(&b, self.cur);
    }

    /// (secondary, primary) caret range to show for the current mode: a block for Normal mode.
    pub fn display(&self, text: &str) -> (usize, usize) {
        let b: Vec<char> = text.chars().collect();
        let cur = self.cur.min(b.len());
        match self.mode {
            Mode::Insert => (cur, cur),
            Mode::Normal | Mode::Command => {
                if cur < b.len() && b[cur] != '\n' {
                    (cur, cur + 1)
                } else {
                    (cur, cur)
                }
            }
            Mode::Visual => {
                let a = self.anchor.min(b.len());
                if cur >= a {
                    (a, (cur + 1).min(b.len()))
                } else {
                    ((a + 1).min(b.len()), cur)
                }
            }
            Mode::VisualLine => {
                let (lo, hi, _) = self.visual_range(&b);
                if cur >= self.anchor {
                    (lo, hi)
                } else {
                    (hi, lo)
                }
            }
        }
    }

    fn visual_range(&self, b: &[char]) -> (usize, usize, bool) {
        let (a, c) = (self.anchor.min(b.len()), self.cur.min(b.len()));
        let (lo, hi) = (a.min(c), a.max(c));
        if self.mode == Mode::VisualLine {
            lines_between(b, lo, hi)
        } else {
            (lo, (hi + 1).min(b.len()), false)
        }
    }

    // ───────── undo ─────────
    fn snap(&mut self, text: &str) {
        self.undo.push((text.to_string(), self.cur));
        self.redo.clear();
        let cap = if text.len() > 200_000 { 20 } else { 300 };
        while self.undo.len() > cap {
            self.undo.remove(0);
        }
    }
    fn do_undo(&mut self, text: &mut String, out: &mut Outcome) {
        if let Some((t, c)) = self.undo.pop() {
            self.redo.push((text.clone(), self.cur));
            *text = t;
            let b: Vec<char> = text.chars().collect();
            self.cur = clamp_normal(&b, c);
            out.changed = true;
        }
    }
    fn do_redo(&mut self, text: &mut String, out: &mut Outcome) {
        if let Some((t, c)) = self.redo.pop() {
            self.undo.push((text.clone(), self.cur));
            *text = t;
            let b: Vec<char> = text.chars().collect();
            self.cur = clamp_normal(&b, c);
            out.changed = true;
        }
    }

    // ───────── input ─────────
    /// Feed one key: a single character, or "Esc", "Enter", "BS", "C-r", "C-d", "C-u".
    pub fn feed(&mut self, text: &mut String, key: &str, tab: usize) -> Outcome {
        let mut out = Outcome::default();
        match self.mode {
            Mode::Insert => return out,
            Mode::Command => {
                self.feed_command(text, key, &mut out);
                return out;
            }
            _ => {}
        }
        let add: String = match key {
            "Esc" => {
                self.pending.clear();
                if self.mode != Mode::Normal {
                    self.mode = Mode::Normal;
                }
                return out;
            }
            "C-r" => {
                self.pending.clear();
                self.do_redo(text, &mut out);
                return out;
            }
            "BS" => "h".to_string(),
            "Enter" => "j".to_string(),
            "C-d" => "15j".to_string(),
            "C-u" => "15k".to_string(),
            k if k.chars().count() == 1 => k.to_string(),
            _ => return out,
        };
        self.pending.push_str(&add);
        let visual = matches!(self.mode, Mode::Visual | Mode::VisualLine);
        match parse(&self.pending, visual) {
            P::More => {}
            P::Bad => self.pending.clear(),
            P::Do(cmd) => {
                self.pending.clear();
                self.exec(text, cmd, tab, &mut out);
            }
        }
        out
    }

    fn feed_command(&mut self, text: &mut String, key: &str, out: &mut Outcome) {
        match key {
            "Esc" => {
                self.mode = Mode::Normal;
                self.cmdline.clear();
            }
            "BS" => {
                if self.cmdline.pop().is_none() {
                    self.mode = Mode::Normal;
                }
            }
            "Enter" => {
                let c = std::mem::take(&mut self.cmdline);
                self.mode = Mode::Normal;
                self.run_ex(text, &c, out);
            }
            k if k.chars().count() == 1 => self.cmdline.push_str(k),
            _ => {}
        }
    }

    fn run_ex(&mut self, text: &mut String, cmd: &str, out: &mut Outcome) {
        let c = cmd.trim();
        let b: Vec<char> = text.chars().collect();
        if self.cmd_prefix == '/' {
            self.search = c.to_string();
            let pat: Vec<char> = c.chars().collect();
            if let Some(p) = search_pos(&b, self.cur, &pat, true) {
                self.cur = p;
            }
            return;
        }
        match c {
            "w" => out.save = true,
            "q" => out.quit = true,
            "q!" => {
                out.quit = true;
                out.force_quit = true;
            }
            "wq" | "x" => {
                out.save = true;
                out.quit = true;
            }
            _ => {
                if let Ok(n) = c.parse::<usize>() {
                    let starts = line_starts(&b);
                    let l = n.saturating_sub(1).min(starts.len() - 1);
                    self.cur = first_nb(&b, starts[l]);
                }
            }
        }
    }

    fn note_find(&mut self, key: &str) {
        let kc: Vec<char> = key.chars().collect();
        if kc.len() == 2 && matches!(kc[0], 'f' | 'F' | 't' | 'T') {
            self.last_find = Some((kc[1], kc[0] == 'f' || kc[0] == 't', kc[0] == 't' || kc[0] == 'T'));
        }
    }

    fn exec(&mut self, text: &mut String, mut cmd: Cmd, tab: usize, out: &mut Outcome) {
        let b: Vec<char> = text.chars().collect();
        self.cur = self.cur.min(b.len());
        if matches!(self.mode, Mode::Visual | Mode::VisualLine) {
            self.exec_visual(text, &b, &cmd, tab, out);
            return;
        }
        if cmd.op.is_none() {
            let (op, key) = match cmd.key.as_str() {
                "x" => (Some('d'), "l"),
                "X" => (Some('d'), "h"),
                "D" => (Some('d'), "$"),
                "C" => (Some('c'), "$"),
                "s" => (Some('c'), "l"),
                "S" => (Some('c'), "line"),
                "Y" => (Some('y'), "line"),
                _ => (None, ""),
            };
            if op.is_some() {
                cmd.op = op;
                cmd.key = key.to_string();
            }
        }
        self.note_find(&cmd.key);
        match cmd.op {
            Some(op) => {
                let cur = self.cur;
                if let Some((lo, hi, line)) = self.range_for(&b, cur, op, &cmd) {
                    self.apply_op(text, &b, op, lo, hi, line, tab, out);
                }
            }
            None => self.exec_simple(text, &b, &cmd, tab, out),
        }
    }

    fn range_for(&self, b: &[char], cur: usize, op: char, cmd: &Cmd) -> Option<(usize, usize, bool)> {
        if cmd.key == "line" {
            return Some(line_range(b, cur, cmd.count));
        }
        let kc: Vec<char> = cmd.key.chars().collect();
        if kc.len() == 2 && (kc[0] == 'i' || kc[0] == 'a') {
            return text_object(b, cur, kc[0] == 'a', kc[1]).map(|(l, h)| (l, h, false));
        }
        if op == 'c' && (cmd.key == "w" || cmd.key == "W") && cur < b.len() && !b[cur].is_whitespace() {
            let big = cmd.key == "W";
            let mut to = cw_end(b, cur, big);
            for _ in 1..cmd.count {
                to = w_end(b, to, big);
            }
            return Some((cur, (to + 1).min(b.len()), false));
        }
        let (to, kind) = self.motion(b, cur, &cmd.key, cmd.count, cmd.given, true)?;
        Some(match kind {
            K::Line => {
                let (l, h, _) = lines_between(b, cur.min(to), cur.max(to));
                (l, h, true)
            }
            K::Excl => (cur.min(to), cur.max(to), false),
            K::Incl => (cur.min(to), (cur.max(to) + 1).min(b.len()), false),
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_op(&mut self, text: &mut String, b: &[char], op: char, lo: usize, hi: usize, linewise: bool, tab: usize, out: &mut Outcome) {
        let lo = lo.min(b.len());
        let hi = hi.min(b.len()).max(lo);
        let mut slice: String = b[lo..hi].iter().collect();
        if linewise && !slice.ends_with('\n') {
            slice.push('\n');
        }
        match op {
            'y' => {
                set_reg(slice.clone(), linewise);
                out.copy = Some(slice);
                if !linewise {
                    self.cur = lo;
                }
            }
            'd' | 'c' => {
                if lo == hi && op == 'd' {
                    return;
                }
                self.snap(text);
                set_reg(slice.clone(), linewise);
                out.copy = Some(slice);
                let mut nb: Vec<char> = b.to_vec();
                if op == 'c' && linewise {
                    // keep one empty line (with the old indent) to type on
                    let end = if hi > lo && b[hi - 1] == '\n' { hi - 1 } else { hi };
                    let indent: Vec<char> = b[lo..end].iter().take_while(|c| **c == ' ' || **c == '\t').cloned().collect();
                    let n_indent = indent.len();
                    nb.splice(lo..end, indent).for_each(drop);
                    self.cur = lo + n_indent;
                    self.mode = Mode::Insert;
                } else {
                    let mut dlo = lo;
                    if linewise && hi == b.len() && dlo > 0 && b[dlo - 1] == '\n' {
                        dlo -= 1; // last line: remove the newline before it instead
                    }
                    nb.drain(dlo..hi);
                    if op == 'c' {
                        self.cur = dlo;
                        self.mode = Mode::Insert;
                    } else if linewise {
                        self.cur = first_nb(&nb, dlo.min(nb.len()));
                    } else {
                        self.cur = clamp_normal(&nb, lo);
                    }
                }
                commit(text, &nb, out);
            }
            '>' | '<' => {
                let (l, h) = if linewise {
                    (lo, hi)
                } else {
                    let (l, h, _) = lines_between(b, lo, hi.saturating_sub(1).max(lo));
                    (l, h)
                };
                self.snap(text);
                let seg: String = b[l..h].iter().collect();
                let had_nl = seg.ends_with('\n');
                let body = seg.strip_suffix('\n').unwrap_or(&seg);
                let pad = " ".repeat(tab.max(1));
                let lines: Vec<String> = body
                    .split('\n')
                    .map(|ln| {
                        if op == '>' {
                            if ln.is_empty() {
                                String::new()
                            } else {
                                format!("{pad}{ln}")
                            }
                        } else if let Some(r) = ln.strip_prefix('\t') {
                            r.to_string()
                        } else {
                            let k = ln.chars().take(tab.max(1)).take_while(|c| *c == ' ').count();
                            ln[k..].to_string()
                        }
                    })
                    .collect();
                let mut joined = lines.join("\n");
                if had_nl {
                    joined.push('\n');
                }
                let mut nb: Vec<char> = b.to_vec();
                nb.splice(l..h, joined.chars().collect::<Vec<char>>()).for_each(drop);
                self.cur = first_nb(&nb, l);
                commit(text, &nb, out);
            }
            _ => {}
        }
    }

    fn motion(&self, b: &[char], cur: usize, key: &str, count: usize, given: bool, op: bool) -> Option<(usize, K)> {
        let kc: Vec<char> = key.chars().collect();
        let n = b.len();
        match *kc.first()? {
            'h' => Some((cur.saturating_sub(count).max(ls(b, cur)), K::Excl)),
            'l' | ' ' => {
                let lim = if op { le(b, cur) } else { last_in_line(b, cur) };
                Some(((cur + count).min(lim), K::Excl))
            }
            'j' => vertical(b, cur, count as isize, self.want_col).map(|t| (t, K::Line)),
            'k' => vertical(b, cur, -(count as isize), self.want_col).map(|t| (t, K::Line)),
            '0' => Some((ls(b, cur), K::Excl)),
            '^' => Some((first_nb(b, cur), K::Excl)),
            '$' => {
                let mut c = cur;
                for _ in 1..count {
                    let e = le(b, c);
                    if e >= n {
                        break;
                    }
                    c = e + 1;
                }
                let (s, e) = (ls(b, c), le(b, c));
                Some((if e > s { e - 1 } else { s }, K::Incl))
            }
            'w' | 'W' => {
                let big = kc[0] == 'W';
                let mut t = cur;
                for _ in 0..count {
                    t = w_fwd(b, t, big);
                }
                if op && count == 1 {
                    t = t.min(le(b, cur));
                }
                Some((t, K::Excl))
            }
            'b' | 'B' => {
                let mut t = cur;
                for _ in 0..count {
                    t = w_back(b, t, kc[0] == 'B');
                }
                Some((t, K::Excl))
            }
            'e' | 'E' => {
                let mut t = cur;
                for _ in 0..count {
                    t = w_end(b, t, kc[0] == 'E');
                }
                Some((t, K::Incl))
            }
            'G' | 'g' => {
                let starts = line_starts(b);
                let total = starts.len();
                let line = if given { count.min(total).max(1) - 1 } else if kc[0] == 'G' { total - 1 } else { 0 };
                Some((first_nb(b, starts[line]), K::Line))
            }
            '}' | '{' => {
                let mut t = cur;
                for _ in 0..count {
                    t = para(b, t, kc[0] == '}');
                }
                Some((t, K::Excl))
            }
            '%' => match_bracket(b, cur).map(|t| (t, K::Incl)),
            'f' | 't' | 'F' | 'T' => find_char(b, cur, *kc.get(1)?, kc[0], count),
            ';' | ',' => {
                let (ch, fwd, till) = self.last_find?;
                let fwd = if kc[0] == ',' { !fwd } else { fwd };
                let kind = match (fwd, till) {
                    (true, false) => 'f',
                    (true, true) => 't',
                    (false, false) => 'F',
                    (false, true) => 'T',
                };
                find_char(b, cur, ch, kind, count)
            }
            'n' | 'N' => {
                let pat: Vec<char> = self.search.chars().collect();
                search_pos(b, cur, &pat, kc[0] == 'n').map(|t| (t, K::Excl))
            }
            _ => None,
        }
    }

    fn exec_simple(&mut self, text: &mut String, b: &[char], cmd: &Cmd, tab: usize, out: &mut Outcome) {
        let n = cmd.count;
        let cur = self.cur.min(b.len());
        let key = cmd.key.as_str();
        let kc: Vec<char> = key.chars().collect();
        match kc[0] {
            'i' => {
                self.snap(text);
                self.mode = Mode::Insert;
            }
            'a' => {
                self.snap(text);
                if cur < b.len() && b[cur] != '\n' {
                    self.cur = cur + 1;
                }
                self.mode = Mode::Insert;
            }
            'I' => {
                self.snap(text);
                self.cur = first_nb(b, cur);
                self.mode = Mode::Insert;
            }
            'A' => {
                self.snap(text);
                self.cur = le(b, cur);
                self.mode = Mode::Insert;
            }
            'o' | 'O' => {
                self.snap(text);
                let (s, e) = (ls(b, cur), le(b, cur));
                let indent: String = b[s..e].iter().take_while(|c| **c == ' ' || **c == '\t').collect();
                let mut nb: Vec<char> = b.to_vec();
                if kc[0] == 'o' {
                    let last = b[s..e].iter().rev().find(|c| !c.is_whitespace()).copied();
                    let extra = if matches!(last, Some('{') | Some('(') | Some('[') | Some(':')) { " ".repeat(tab.max(1)) } else { String::new() };
                    let ins: Vec<char> = format!("\n{indent}{extra}").chars().collect();
                    let len = ins.len();
                    nb.splice(e..e, ins).for_each(drop);
                    self.cur = e + len;
                } else {
                    let ins: Vec<char> = format!("{indent}\n").chars().collect();
                    nb.splice(s..s, ins).for_each(drop);
                    self.cur = s + indent.chars().count();
                }
                self.mode = Mode::Insert;
                commit(text, &nb, out);
            }
            'v' => {
                self.mode = Mode::Visual;
                self.anchor = cur;
            }
            'V' => {
                self.mode = Mode::VisualLine;
                self.anchor = cur;
            }
            ':' | '/' => {
                self.mode = Mode::Command;
                self.cmd_prefix = kc[0];
                self.cmdline.clear();
            }
            'p' | 'P' => self.paste(text, b, kc[0] == 'p', n, out),
            'u' => self.do_undo(text, out),
            'J' => {
                self.snap(text);
                let mut nb: Vec<char> = b.to_vec();
                let mut at = cur;
                for _ in 0..n.max(2) - 1 {
                    let e = le(&nb, at);
                    if e >= nb.len() {
                        break;
                    }
                    let mut k = e + 1;
                    while k < nb.len() && (nb[k] == ' ' || nb[k] == '\t') {
                        k += 1;
                    }
                    let next_empty = k >= nb.len() || nb[k] == '\n';
                    let need_space = !next_empty && e > ls(&nb, e) && nb[e - 1] != ' ' && nb[e - 1] != '\t';
                    nb.drain(e..k);
                    if need_space {
                        nb.insert(e, ' ');
                    }
                    at = e;
                }
                self.cur = at;
                commit(text, &nb, out);
            }
            'r' => {
                let ch = match kc.get(1) {
                    Some(c) => *c,
                    None => return,
                };
                let e = le(b, cur);
                if cur + n > e {
                    return;
                }
                self.snap(text);
                let mut nb: Vec<char> = b.to_vec();
                for i in 0..n {
                    nb[cur + i] = ch;
                }
                self.cur = cur + n - 1;
                commit(text, &nb, out);
            }
            '~' => {
                let e = le(b, cur);
                let m = (cur + n).min(e);
                if m > cur {
                    self.snap(text);
                    let mut nb: Vec<char> = b.to_vec();
                    for c in nb.iter_mut().take(m).skip(cur) {
                        *c = toggle_case(*c);
                    }
                    self.cur = clamp_normal(&nb, m);
                    commit(text, &nb, out);
                }
            }
            _ => {
                if let Some((to, _)) = self.motion(b, cur, key, n, cmd.given, false) {
                    self.cur = clamp_normal(b, to);
                    if key == "$" {
                        self.want_col = usize::MAX;
                    } else if key != "j" && key != "k" {
                        self.want_col = self.cur - ls(b, self.cur);
                    }
                }
            }
        }
    }

    fn exec_visual(&mut self, text: &mut String, b: &[char], cmd: &Cmd, tab: usize, out: &mut Outcome) {
        let cur = self.cur.min(b.len());
        let key = cmd.key.as_str();
        let k0 = key.chars().next().unwrap_or(' ');
        let (lo, hi, linewise) = self.visual_range(b);
        match k0 {
            'v' => self.mode = if self.mode == Mode::Visual { Mode::Normal } else { Mode::Visual },
            'V' => self.mode = if self.mode == Mode::VisualLine { Mode::Normal } else { Mode::VisualLine },
            'o' => std::mem::swap(&mut self.anchor, &mut self.cur),
            'd' | 'x' | 'X' | 'D' => {
                self.mode = Mode::Normal;
                self.apply_op(text, b, 'd', lo, hi, linewise, tab, out);
            }
            'y' | 'Y' => {
                self.mode = Mode::Normal;
                self.apply_op(text, b, 'y', lo, hi, linewise, tab, out);
                self.cur = lo;
            }
            'c' | 's' | 'S' | 'C' => {
                self.mode = Mode::Normal;
                self.apply_op(text, b, 'c', lo, hi, linewise, tab, out);
            }
            '>' | '<' => {
                self.mode = Mode::Normal;
                self.apply_op(text, b, k0, lo, hi, linewise, tab, out);
            }
            '~' => {
                self.mode = Mode::Normal;
                self.snap(text);
                let mut nb: Vec<char> = b.to_vec();
                for c in nb.iter_mut().take(hi).skip(lo) {
                    *c = toggle_case(*c);
                }
                self.cur = lo;
                commit(text, &nb, out);
            }
            'p' | 'P' => {
                let saved = get_reg();
                self.mode = Mode::Normal;
                self.apply_op(text, b, 'd', lo, hi, linewise, tab, out);
                set_reg(saved.0, saved.1);
                let nb: Vec<char> = text.chars().collect();
                self.paste(text, &nb, false, 1, out);
            }
            ':' => {
                self.mode = Mode::Command;
                self.cmd_prefix = ':';
                self.cmdline.clear();
            }
            _ => {
                self.note_find(key);
                if let Some((to, _)) = self.motion(b, cur, key, cmd.count, cmd.given, false) {
                    self.cur = to.min(b.len().saturating_sub(1));
                    if key == "$" {
                        self.want_col = usize::MAX;
                    } else if key != "j" && key != "k" {
                        self.want_col = self.cur - ls(b, self.cur);
                    }
                }
            }
        }
    }

    fn paste(&mut self, text: &mut String, b: &[char], after: bool, count: usize, out: &mut Outcome) {
        let (reg, line) = get_reg();
        if reg.is_empty() {
            return;
        }
        self.snap(text);
        let cur = self.cur.min(b.len());
        let mut nb: Vec<char> = b.to_vec();
        if line {
            let mut r = reg.clone();
            if !r.ends_with('\n') {
                r.push('\n');
            }
            let r = r.repeat(count);
            if after {
                let e = le(b, cur);
                if e >= b.len() {
                    // last line without a trailing newline
                    let ins: Vec<char> = format!("\n{}", r.trim_end_matches('\n')).chars().collect();
                    nb.splice(e..e, ins).for_each(drop);
                    self.cur = first_nb(&nb, e + 1);
                } else {
                    nb.splice(e + 1..e + 1, r.chars().collect::<Vec<char>>()).for_each(drop);
                    self.cur = first_nb(&nb, e + 1);
                }
            } else {
                let s = ls(b, cur);
                nb.splice(s..s, r.chars().collect::<Vec<char>>()).for_each(drop);
                self.cur = first_nb(&nb, s);
            }
        } else {
            let ins: Vec<char> = reg.repeat(count).chars().collect();
            let len = ins.len();
            let pos = if after && cur < b.len() && b[cur] != '\n' { cur + 1 } else { cur };
            nb.splice(pos..pos, ins).for_each(drop);
            self.cur = pos + len.saturating_sub(1);
        }
        commit(text, &nb, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str, cur: usize, keys: &str) -> (String, usize, Mode) {
        let mut v = Vim::default();
        v.cur = cur;
        let mut t = text.to_string();
        for ch in keys.chars() {
            v.feed(&mut t, &ch.to_string(), 4);
        }
        (t, v.cur, v.mode)
    }

    #[test]
    fn deletes() {
        assert_eq!(run("a\nb\nc\n", 2, "dd").0, "a\nc\n");
        assert_eq!(run("foo bar", 0, "dw").0, "bar");
        assert_eq!(run("hello", 0, "2x").0, "llo");
        assert_eq!(run("a\nb", 2, "dd").0, "a");
        assert_eq!(run("f(abc)", 3, "di(").0, "f()");
    }

    #[test]
    fn yank_put_change() {
        assert_eq!(run("a\nb\n", 0, "yyp").0, "a\na\nb\n");
        let (t, _, m) = run("foo bar", 0, "cw");
        assert_eq!(t, " bar");
        assert_eq!(m, Mode::Insert);
    }

    #[test]
    fn motions_and_undo() {
        assert_eq!(run("one two three", 0, "w").1, 4);
        assert_eq!(run("a\nbcd\ne", 0, "G").1, 6);
        let mut v = Vim::default();
        let mut t = "abc".to_string();
        v.feed(&mut t, "x", 4);
        assert_eq!(t, "bc");
        v.feed(&mut t, "u", 4);
        assert_eq!(t, "abc");
    }

    #[test]
    fn ex_commands() {
        let mut v = Vim::default();
        let mut t = "abc".to_string();
        v.feed(&mut t, ":", 4);
        v.feed(&mut t, "w", 4);
        v.feed(&mut t, "q", 4);
        let o = v.feed(&mut t, "Enter", 4);
        assert!(o.save && o.quit);
    }
}
