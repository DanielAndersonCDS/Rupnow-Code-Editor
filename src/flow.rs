//! Code -> flowchart. Parses each function into a small structured tree (steps, if/else, loops),
//! lays it out top-to-bottom, and exports to SVG or Mermaid. No external tools needed.
//!
//! Brace languages (C, C++, HolyC, Rust) and Python are supported. The parser is a heuristic
//! reader, not a compiler: it aims for a readable chart of control flow, not perfection.
use crate::syntax::Lang;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NK {
    Start,
    End,
    Step,
    Return,
    Cond,
    Loop,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub id: usize,
    pub kind: NK,
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub line: usize,
}

#[derive(Clone, Debug)]
pub struct Edge {
    pub from: usize,
    pub to: usize,
    pub pts: Vec<(f32, f32)>,
    pub label: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Chart {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Debug)]
pub struct FuncChart {
    pub name: String,
    pub line: usize,
    pub chart: Chart,
}

#[derive(Clone, Debug)]
enum Item {
    Step { text: String, ret: bool, line: usize },
    If { cond: String, then: Vec<Item>, els: Vec<Item>, line: usize },
    Loop { head: String, body: Vec<Item>, line: usize },
}

// ───────────── text helpers ─────────────
fn clean(s: &str) -> String {
    let t = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let t = t.trim().trim_end_matches('{').trim().to_string();
    if t.chars().count() > 38 {
        let mut c: String = t.chars().take(35).collect();
        c.push_str("...");
        c
    } else {
        t
    }
}

fn first_word(h: &str) -> &str {
    h.trim_start().split(|c: char| !(c.is_alphanumeric() || c == '_')).next().unwrap_or("")
}

fn step(text: &str, line: usize) -> Item {
    let kw = first_word(text);
    Item::Step { text: clean(text), ret: matches!(kw, "return" | "throw" | "raise"), line }
}

/// `(cond) rest` -> ("cond", "rest"); anything not starting with `(` is all condition.
fn split_cond(rest: &str) -> (String, String) {
    let rest = rest.trim();
    if rest.starts_with('(') {
        let mut depth = 0i32;
        for (i, c) in rest.char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        return (rest[1..i].trim().to_string(), rest[i + 1..].trim().to_string());
                    }
                }
                _ => {}
            }
        }
    }
    (rest.to_string(), String::new())
}

// ───────────── brace languages ─────────────
enum Piece {
    Stmt(String, usize),
    Open,
    Close,
}

fn flush(out: &mut Vec<Piece>, buf: &mut String, line: usize) {
    let t = buf.trim();
    if !t.is_empty() && t != ";" {
        out.push(Piece::Stmt(t.to_string(), line));
    }
    buf.clear();
}

/// Cut the source into statements and `{` / `}` markers, skipping comments and preprocessor lines.
fn pieces(src: &str, rust: bool) -> Vec<Piece> {
    let ch: Vec<char> = src.chars().collect();
    let n = ch.len();
    let mut out = Vec::new();
    let mut buf = String::new();
    let (mut buf_line, mut line) = (1usize, 1usize);
    let mut paren = 0i32;
    let mut sol = true; // only whitespace so far on this line
    let mut i = 0;
    while i < n {
        let c = ch[i];
        if c == '\n' {
            line += 1;
            sol = true;
            buf.push(' ');
            i += 1;
            continue;
        }
        if sol && c == '#' && paren == 0 && (!rust || (i + 1 < n && (ch[i + 1] == '[' || ch[i + 1] == '!'))) {
            while i < n && ch[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if !c.is_whitespace() {
            sol = false;
        }
        if c == '/' && i + 1 < n && ch[i + 1] == '/' {
            while i < n && ch[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '/' && i + 1 < n && ch[i + 1] == '*' {
            i += 2;
            while i + 1 < n && !(ch[i] == '*' && ch[i + 1] == '/') {
                if ch[i] == '\n' {
                    line += 1;
                }
                i += 1;
            }
            i += 2;
            continue;
        }
        if !c.is_whitespace() && buf.trim().is_empty() && !matches!(c, ';' | '{' | '}') {
            buf_line = line;
        }
        if c == '"' {
            buf.push(c);
            i += 1;
            while i < n {
                let d = ch[i];
                buf.push(d);
                if d == '\\' && i + 1 < n {
                    buf.push(ch[i + 1]);
                    i += 2;
                    continue;
                }
                if d == '\n' {
                    line += 1;
                }
                i += 1;
                if d == '"' {
                    break;
                }
            }
            continue;
        }
        if c == '\'' {
            if i + 2 < n && ch[i + 1] != '\\' && ch[i + 2] == '\'' {
                buf.extend([c, ch[i + 1], ch[i + 2]]);
                i += 3;
                continue;
            }
            if i + 3 < n && ch[i + 1] == '\\' && ch[i + 3] == '\'' {
                buf.extend([c, ch[i + 1], ch[i + 2], ch[i + 3]]);
                i += 4;
                continue;
            }
        }
        match c {
            '(' | '[' => {
                paren += 1;
                buf.push(c);
            }
            ')' | ']' => {
                paren -= 1;
                buf.push(c);
            }
            ';' if paren <= 0 => flush(&mut out, &mut buf, buf_line),
            '{' if paren <= 0 => {
                let t = buf.trim_end();
                if t.ends_with('=') || t.ends_with("return") {
                    // an initializer list belongs to the statement
                    let mut depth = 0;
                    while i < n {
                        let d = ch[i];
                        buf.push(d);
                        if d == '{' {
                            depth += 1;
                        } else if d == '}' {
                            depth -= 1;
                            if depth == 0 {
                                i += 1;
                                break;
                            }
                        } else if d == '\n' {
                            line += 1;
                        }
                        i += 1;
                    }
                    continue;
                }
                flush(&mut out, &mut buf, buf_line);
                out.push(Piece::Open);
            }
            '}' if paren <= 0 => {
                flush(&mut out, &mut buf, buf_line);
                out.push(Piece::Close);
            }
            _ => buf.push(c),
        }
        i += 1;
    }
    flush(&mut out, &mut buf, buf_line);
    out
}

/// Function name if this header defines a function.
fn fn_name(h: &str, rust: bool) -> Option<String> {
    if rust {
        let words: Vec<&str> = h.split_whitespace().collect();
        let k = words.iter().position(|w| *w == "fn")?;
        let name: String = words.get(k + 1)?.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
        return if name.is_empty() { None } else { Some(name) };
    }
    let open = h.find('(')?;
    let before = h[..open].trim_end();
    let name: String = before.chars().rev().take_while(|c| c.is_alphanumeric() || matches!(*c, '_' | ':' | '~')).collect::<Vec<_>>().into_iter().rev().collect();
    if name.is_empty() || matches!(name.as_str(), "if" | "for" | "while" | "switch" | "return" | "catch" | "sizeof" | "else" | "do" | "defined") {
        return None;
    }
    let lead = before[..before.len() - name.len()].trim();
    if lead.is_empty() && !name.contains("::") && name != "main" {
        return None; // a call or macro, not a definition
    }
    if lead.contains('=') || matches!(first_word(lead), "return" | "typedef" | "else" | "case") {
        return None;
    }
    Some(name)
}

struct Parser<'a> {
    p: &'a [Piece],
    i: usize,
    rust: bool,
}

impl<'a> Parser<'a> {
    /// Statements up to the matching `}` (which is consumed).
    fn block(&mut self) -> Vec<Item> {
        let p = self.p;
        let mut items = Vec::new();
        while self.i < p.len() {
            match &p[self.i] {
                Piece::Close => {
                    self.i += 1;
                    return items;
                }
                Piece::Open => {
                    self.i += 1;
                    let inner = self.block();
                    items.extend(inner);
                }
                Piece::Stmt(t, ln) => {
                    let (t, ln) = (t.clone(), *ln);
                    self.i += 1;
                    let has_block = matches!(p.get(self.i), Some(Piece::Open));
                    self.statement(&t, ln, has_block, &mut items);
                }
            }
        }
        items
    }

    fn body_or_inline(&mut self, has_block: bool, inline: &str, ln: usize) -> Vec<Item> {
        if has_block {
            self.i += 1;
            self.block()
        } else if !inline.is_empty() {
            vec![step(inline, ln)]
        } else {
            Vec::new()
        }
    }

    fn parse_if(&mut self, h: &str, ln: usize, has_block: bool) -> Item {
        let rest = h.trim_start().strip_prefix("else").unwrap_or(h).trim_start();
        let rest = rest.strip_prefix("if").unwrap_or(rest);
        let (cond, inline) = split_cond(rest);
        let then = self.body_or_inline(has_block, &inline, ln);
        let els = self.parse_else();
        Item::If { cond: clean(&cond), then, els, line: ln }
    }

    fn parse_else(&mut self) -> Vec<Item> {
        let p = self.p;
        if let Some(Piece::Stmt(t, ln)) = p.get(self.i) {
            let tl = t.trim();
            if tl == "else" && matches!(p.get(self.i + 1), Some(Piece::Open)) {
                self.i += 2;
                return self.block();
            }
            if tl.starts_with("else if") {
                let (t, ln) = (t.clone(), *ln);
                self.i += 1;
                let hb = matches!(p.get(self.i), Some(Piece::Open));
                return vec![self.parse_if(&t, ln, hb)];
            }
            if let Some(rest) = tl.strip_prefix("else ") {
                let (rest, ln) = (rest.to_string(), *ln);
                self.i += 1;
                return vec![step(&rest, ln)];
            }
        }
        Vec::new()
    }

    fn statement(&mut self, h: &str, ln: usize, has_block: bool, items: &mut Vec<Item>) {
        let kw = first_word(h).to_string();
        match kw.as_str() {
            "if" => items.push(self.parse_if(h, ln, has_block)),
            "for" | "while" | "loop" | "foreach" => {
                let after = h.trim_start()[kw.len()..].trim().to_string();
                let (cond, inline) = split_cond(&after);
                let head = clean(&format!("{kw} {cond}"));
                let body = self.body_or_inline(has_block, &inline, ln);
                items.push(Item::Loop { head, body, line: ln });
            }
            "do" if has_block => {
                self.i += 1;
                let body = self.block();
                let mut head = "do ... while".to_string();
                if let Some(Piece::Stmt(t, _)) = self.p.get(self.i) {
                    if first_word(t) == "while" {
                        let (cond, _) = split_cond(t.trim_start()["while".len()..].trim());
                        head = clean(&format!("do-while {cond}"));
                        self.i += 1;
                    }
                }
                items.push(Item::Loop { head, body, line: ln });
            }
            "switch" | "match" | "try" | "catch" | "finally" | "unsafe" | "else" | "case" | "default" => {
                items.push(step(h, ln));
                if has_block {
                    self.i += 1;
                    let inner = self.block();
                    items.extend(inner);
                }
            }
            _ => {
                items.push(step(h, ln));
                if has_block {
                    // some other braced construct (lambda, closure...): show its contents inline
                    self.i += 1;
                    let inner = self.block();
                    items.extend(inner);
                }
            }
        }
    }

    /// Walk containers (classes, namespaces, impls...) looking for function definitions.
    fn scan(&mut self, funcs: &mut Vec<(String, usize, Vec<Item>)>) {
        let p = self.p;
        while self.i < p.len() {
            match &p[self.i] {
                Piece::Close => {
                    self.i += 1;
                    return;
                }
                Piece::Open => {
                    self.i += 1;
                    self.scan(funcs);
                }
                Piece::Stmt(h, ln) => {
                    let (h, ln) = (h.clone(), *ln);
                    self.i += 1;
                    if !matches!(p.get(self.i), Some(Piece::Open)) {
                        continue;
                    }
                    self.i += 1;
                    match fn_name(&h, self.rust) {
                        Some(name) => {
                            let body = self.block();
                            funcs.push((name, ln, body));
                        }
                        None => self.scan(funcs),
                    }
                }
            }
        }
    }
}

// ───────────── Python ─────────────
struct PyLine {
    indent: usize,
    text: String,
    line: usize,
}

fn strip_comment(s: &str) -> String {
    let mut q: Option<char> = None;
    for (i, c) in s.char_indices() {
        match q {
            Some(qc) => {
                if c == qc {
                    q = None;
                }
            }
            None => {
                if c == '"' || c == '\'' {
                    q = Some(c);
                } else if c == '#' {
                    return s[..i].trim_end().to_string();
                }
            }
        }
    }
    s.trim_end().to_string()
}

fn py_lines(src: &str) -> Vec<PyLine> {
    let mut out = Vec::new();
    let mut in_doc: Option<&str> = None;
    for (i, raw) in src.lines().enumerate() {
        let t = raw.trim_end();
        let tr = t.trim_start();
        if let Some(q) = in_doc {
            if tr.contains(q) {
                in_doc = None;
            }
            continue;
        }
        if tr.is_empty() || tr.starts_with('#') || tr.starts_with('@') {
            continue;
        }
        for q in ["\"\"\"", "'''"] {
            if tr.starts_with(q) {
                if !tr[3..].contains(q) {
                    in_doc = Some(q);
                }
                break;
            }
        }
        if tr.starts_with("\"\"\"") || tr.starts_with("'''") {
            continue;
        }
        let indent: usize = t.chars().take_while(|c| *c == ' ' || *c == '\t').map(|c| if c == '\t' { 4 } else { 1 }).sum();
        out.push(PyLine { indent, text: strip_comment(tr), line: i + 1 });
    }
    out
}

/// `if x > 1: return` -> ("if x > 1", "return")
fn py_split(t: &str) -> (String, String) {
    let mut depth = 0i32;
    let mut q: Option<char> = None;
    for (idx, c) in t.char_indices() {
        match q {
            Some(qc) => {
                if c == qc {
                    q = None;
                }
            }
            None => match c {
                '"' | '\'' => q = Some(c),
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth -= 1,
                ':' if depth == 0 => return (t[..idx].trim().to_string(), t[idx + 1..].trim().to_string()),
                _ => {}
            },
        }
    }
    (t.trim().to_string(), String::new())
}

fn py_body(l: &[PyLine], i: &mut usize, indent: usize, inline: &str, ln: usize) -> Vec<Item> {
    if !inline.is_empty() {
        vec![step(inline, ln)]
    } else if *i < l.len() && l[*i].indent > indent {
        let bi = l[*i].indent;
        py_block(l, i, bi)
    } else {
        Vec::new()
    }
}

fn py_if(l: &[PyLine], i: &mut usize, indent: usize, head: &str, inline: &str, ln: usize) -> Item {
    let cond = head.strip_prefix("if").or_else(|| head.strip_prefix("elif")).unwrap_or(head).trim().to_string();
    let then = py_body(l, i, indent, inline, ln);
    let mut els = Vec::new();
    if *i < l.len() && l[*i].indent == indent {
        let nt = l[*i].text.clone();
        let nln = l[*i].line;
        match first_word(&nt) {
            "elif" => {
                *i += 1;
                let (h2, in2) = py_split(&nt);
                els = vec![py_if(l, i, indent, &h2, &in2, nln)];
            }
            "else" => {
                *i += 1;
                let (_, in2) = py_split(&nt);
                els = py_body(l, i, indent, &in2, nln);
            }
            _ => {}
        }
    }
    Item::If { cond: clean(&cond), then, els, line: ln }
}

fn py_block(l: &[PyLine], i: &mut usize, indent: usize) -> Vec<Item> {
    let mut items = Vec::new();
    while *i < l.len() {
        if l[*i].indent < indent {
            break;
        }
        if l[*i].indent > indent {
            *i += 1;
            continue;
        }
        let t = l[*i].text.clone();
        let ln = l[*i].line;
        let kw = first_word(&t).to_string();
        *i += 1;
        match kw.as_str() {
            "if" => {
                let (head, inline) = py_split(&t);
                items.push(py_if(l, i, indent, &head, &inline, ln));
            }
            "for" | "while" => {
                let (head, inline) = py_split(&t);
                let body = py_body(l, i, indent, &inline, ln);
                items.push(Item::Loop { head: clean(&head), body, line: ln });
            }
            "try" | "except" | "finally" | "with" | "else" | "elif" | "async" => {
                let (head, inline) = py_split(&t);
                items.push(step(&head, ln));
                let inner = py_body(l, i, indent, &inline, ln);
                items.extend(inner);
            }
            "def" | "class" => {
                let (head, _) = py_split(&t);
                items.push(step(&head, ln));
                while *i < l.len() && l[*i].indent > indent {
                    *i += 1; // nested definitions are charted on their own
                }
            }
            _ => items.push(step(&t, ln)),
        }
    }
    items
}

fn py_functions(l: &[PyLine]) -> Vec<(String, usize, Vec<Item>)> {
    let mut out = Vec::new();
    for (idx, line) in l.iter().enumerate() {
        let rest = line.text.strip_prefix("async def ").or_else(|| line.text.strip_prefix("def "));
        if let Some(r) = rest {
            let name: String = r.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            let mut i = idx + 1;
            let body = if i < l.len() && l[i].indent > line.indent {
                let bi = l[i].indent;
                py_block(l, &mut i, bi)
            } else {
                Vec::new()
            };
            out.push((name, line.line, body));
        }
    }
    // top-level script statements, if any
    let mut i = 0;
    let top: Vec<Item> = py_block(l, &mut i, 0)
        .into_iter()
        .filter(|it| match it {
            Item::Step { text, .. } => !(text.starts_with("def ") || text.starts_with("class ") || text.starts_with("async def ")),
            _ => true,
        })
        .collect();
    if !top.is_empty() {
        out.insert(0, ("(script)".to_string(), 1, top));
    }
    out
}

// ───────────── layout ─────────────
const VG: f32 = 28.0;
const HG: f32 = 36.0;
const CH: f32 = 7.2;

struct Exit {
    id: usize,
    path: Vec<(f32, f32)>,
    label: Option<String>,
}

struct Lay {
    w: f32,
    h: f32,
    axis: f32,
    entry: Option<usize>,
    nodes: Vec<Node>,
    edges: Vec<Edge>,
    exits: Vec<Exit>,
}

impl Lay {
    fn empty() -> Lay {
        Lay { w: 0.0, h: 0.0, axis: 0.0, entry: None, nodes: Vec::new(), edges: Vec::new(), exits: Vec::new() }
    }
    fn shift(&mut self, dx: f32, dy: f32) {
        for n in &mut self.nodes {
            n.x += dx;
            n.y += dy;
        }
        for e in &mut self.edges {
            for p in &mut e.pts {
                p.0 += dx;
                p.1 += dy;
            }
        }
        for x in &mut self.exits {
            for p in &mut x.path {
                p.0 += dx;
                p.1 += dy;
            }
        }
    }
}

struct Ctx {
    next: usize,
}

fn step_lay(cx: &mut Ctx, kind: NK, text: &str, line: usize) -> Lay {
    let tw = text.chars().count() as f32 * CH;
    let (w, h) = match kind {
        NK::Start | NK::End => ((tw + 36.0).max(80.0), 30.0),
        _ => ((tw + 28.0).max(70.0), 34.0),
    };
    let id = cx.next;
    cx.next += 1;
    let node = Node { id, kind, text: text.to_string(), x: 0.0, y: 0.0, w, h, line };
    let exits = if matches!(kind, NK::Return | NK::End) { Vec::new() } else { vec![Exit { id, path: vec![(w / 2.0, h)], label: None }] };
    Lay { w, h, axis: w / 2.0, entry: Some(id), nodes: vec![node], edges: Vec::new(), exits }
}

fn connect(ex: Exit, to: usize, ax: f32, yn: f32) -> Edge {
    let mut pts = ex.path.clone();
    let (lx, ly) = *pts.last().unwrap_or(&(ax, 0.0));
    if (lx - ax).abs() < 0.5 {
        pts.push((ax, yn));
    } else {
        let ym = ((ly + yn) / 2.0).max(ly);
        pts.push((lx, ym));
        pts.push((ax, ym));
        pts.push((ax, yn));
    }
    Edge { from: ex.id, to, pts, label: ex.label }
}

fn stack_lays(parts: Vec<Lay>) -> Lay {
    if parts.is_empty() {
        return Lay::empty();
    }
    let lext = parts.iter().map(|l| l.axis).fold(0.0f32, f32::max);
    let rext = parts.iter().map(|l| l.w - l.axis).fold(0.0f32, f32::max);
    let mut out = Lay { w: lext + rext, h: 0.0, axis: lext, entry: None, nodes: Vec::new(), edges: Vec::new(), exits: Vec::new() };
    let mut y = 0.0f32;
    let mut pending: Vec<Exit> = Vec::new();
    for (k, mut l) in parts.into_iter().enumerate() {
        let top = if k == 0 { 0.0 } else { y + VG };
        let dx = lext - l.axis;
        l.shift(dx, top);
        if k == 0 {
            out.entry = l.entry;
        } else if let Some(eid) = l.entry {
            for ex in pending.drain(..) {
                out.edges.push(connect(ex, eid, lext, top));
            }
        }
        y = top + l.h;
        let Lay { nodes, edges, exits, .. } = l;
        out.nodes.extend(nodes);
        out.edges.extend(edges);
        pending = exits;
        if pending.is_empty() {
            break; // the flow ended (return): later items are unreachable
        }
    }
    out.h = y;
    out.exits = pending;
    out
}

fn stack(cx: &mut Ctx, items: &[Item]) -> Lay {
    let parts: Vec<Lay> = items.iter().map(|it| item_lay(cx, it)).collect();
    stack_lays(parts)
}

fn diamond(cx: &mut Ctx, kind: NK, text: &str, line: usize) -> (usize, f32, f32, Node) {
    let id = cx.next;
    cx.next += 1;
    let tw = text.chars().count() as f32 * CH;
    let (dw, dh) = ((tw * 1.25 + 44.0).max(96.0), 56.0);
    let node = Node { id, kind, text: text.to_string(), x: 0.0, y: 0.0, w: dw, h: dh, line };
    (id, dw, dh, node)
}

fn if_lay(cx: &mut Ctx, cond: &str, then: &[Item], els: &[Item], line: usize) -> Lay {
    let (id, dw, dh, mut node) = diamond(cx, NK::Cond, cond, line);
    let mut t = stack(cx, then);
    let mut e = stack(cx, els);
    let tw_col = if t.entry.is_some() { t.w } else { 40.0 };
    let ew_col = if e.entry.is_some() { e.w } else { 40.0 };
    let colsw = tw_col + HG + ew_col;
    let a = tw_col + HG / 2.0;
    let lext = a.max(dw / 2.0);
    let rext = (colsw - a).max(dw / 2.0);
    let dx = lext - a;
    let axis = lext;
    let yb = dh + VG;
    node.x = axis - dw / 2.0;
    let mut nodes = vec![node];
    let mut edges = Vec::new();
    let mut exits = Vec::new();
    let (th, eh) = (t.h, e.h);
    let (lc, rc, ym) = (axis - dw / 2.0, axis + dw / 2.0, dh / 2.0);

    match t.entry {
        Some(eid) => {
            t.shift(dx, yb);
            let xt = dx + t.axis;
            edges.push(Edge { from: id, to: eid, pts: vec![(lc, ym), (xt, ym), (xt, yb)], label: Some("yes".to_string()) });
            let Lay { nodes: n2, edges: e2, exits: x2, .. } = t;
            nodes.extend(n2);
            edges.extend(e2);
            exits.extend(x2);
        }
        None => {
            let xc = dx + tw_col / 2.0;
            exits.push(Exit { id, path: vec![(lc, ym), (xc, ym), (xc, yb)], label: Some("yes".to_string()) });
        }
    }
    let rx0 = dx + tw_col + HG;
    match e.entry {
        Some(eid) => {
            e.shift(rx0, yb);
            let xe = rx0 + e.axis;
            edges.push(Edge { from: id, to: eid, pts: vec![(rc, ym), (xe, ym), (xe, yb)], label: Some("no".to_string()) });
            let Lay { nodes: n2, edges: e2, exits: x2, .. } = e;
            nodes.extend(n2);
            edges.extend(e2);
            exits.extend(x2);
        }
        None => {
            let xc = rx0 + ew_col / 2.0;
            exits.push(Exit { id, path: vec![(rc, ym), (xc, ym), (xc, yb)], label: Some("no".to_string()) });
        }
    }
    Lay { w: lext + rext, h: yb + th.max(eh), axis, entry: Some(id), nodes, edges, exits }
}

fn loop_lay(cx: &mut Ctx, head: &str, body: &[Item], line: usize) -> Lay {
    let (id, dw, dh, mut node) = diamond(cx, NK::Loop, head, line);
    let mut b = stack(cx, body);
    let marg = 34.0;
    let (bl, br) = if b.entry.is_some() { (b.axis, b.w - b.axis) } else { (0.0, 0.0) };
    let lext = bl.max(dw / 2.0) + marg;
    let rext = br.max(dw / 2.0) + marg;
    let axis = lext;
    let yb = dh + VG;
    node.x = axis - dw / 2.0;
    let mut nodes = vec![node];
    let mut edges = Vec::new();
    let mut bh = 0.0;
    if let Some(eid) = b.entry {
        let dx = axis - b.axis;
        b.shift(dx, yb);
        bh = b.h;
        edges.push(Edge { from: id, to: eid, pts: vec![(axis, dh), (axis, yb)], label: Some("yes".to_string()) });
        let xl = marg / 2.0;
        let body_exits = std::mem::take(&mut b.exits);
        for ex in body_exits {
            let mut pts = ex.path.clone();
            let (lx, ly) = *pts.last().unwrap_or(&(axis, yb));
            pts.push((lx, ly + VG / 2.0));
            pts.push((xl, ly + VG / 2.0));
            pts.push((xl, dh / 2.0));
            pts.push((axis - dw / 2.0, dh / 2.0));
            edges.push(Edge { from: ex.id, to: id, pts, label: None });
        }
        let Lay { nodes: n2, edges: e2, .. } = b;
        nodes.extend(n2);
        edges.extend(e2);
    }
    let h = yb + bh + VG;
    let xr = axis + rext - marg / 2.0;
    let exit = Exit { id, path: vec![(axis + dw / 2.0, dh / 2.0), (xr, dh / 2.0), (xr, h)], label: Some("no".to_string()) };
    Lay { w: lext + rext, h, axis, entry: Some(id), nodes, edges, exits: vec![exit] }
}

fn item_lay(cx: &mut Ctx, it: &Item) -> Lay {
    match it {
        Item::Step { text, ret, line } => step_lay(cx, if *ret { NK::Return } else { NK::Step }, text, *line),
        Item::If { cond, then, els, line } => if_lay(cx, cond, then, els, *line),
        Item::Loop { head, body, line } => loop_lay(cx, head, body, *line),
    }
}

fn build_chart(name: &str, line: usize, items: &[Item]) -> Chart {
    let mut cx = Ctx { next: 0 };
    let mut parts = vec![step_lay(&mut cx, NK::Start, name, line)];
    for it in items {
        parts.push(item_lay(&mut cx, it));
    }
    parts.push(step_lay(&mut cx, NK::End, "End", line));
    let mut lay = stack_lays(parts);
    lay.shift(24.0, 24.0);
    Chart { nodes: lay.nodes, edges: lay.edges, w: lay.w + 48.0, h: lay.h + 48.0 }
}

/// Charts for every function in the source (plus a "(script)" chart for top-level Python code).
pub fn analyze(src: &str, lang: Lang) -> Result<Vec<FuncChart>, String> {
    let funcs: Vec<(String, usize, Vec<Item>)> = match lang {
        Lang::C | Lang::Cpp | Lang::HolyC | Lang::Rust => {
            let pcs = pieces(src, lang == Lang::Rust);
            let mut funcs = Vec::new();
            let mut parser = Parser { p: &pcs, i: 0, rust: lang == Lang::Rust };
            parser.scan(&mut funcs);
            funcs
        }
        Lang::Python => py_functions(&py_lines(src)),
        _ => return Err("Flowcharts work for Rust, C, C++, HolyC and Python files.".to_string()),
    };
    if funcs.is_empty() {
        return Err("No functions found in this file.".to_string());
    }
    Ok(funcs.into_iter().take(80).map(|(name, line, items)| FuncChart { chart: build_chart(&name, line, &items), name, line }).collect())
}

// ───────────── export ─────────────
fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn to_svg(c: &Chart) -> String {
    let mut s = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\" font-family=\"monospace\" font-size=\"12\">\n<rect width=\"100%\" height=\"100%\" fill=\"#1e1e2e\"/>\n<defs><marker id=\"a\" markerWidth=\"8\" markerHeight=\"8\" refX=\"7\" refY=\"4\" orient=\"auto\"><path d=\"M0,0 L8,4 L0,8 z\" fill=\"#a6adc8\"/></marker></defs>\n",
        w = c.w.ceil(),
        h = c.h.ceil()
    );
    for e in &c.edges {
        let pts: Vec<String> = e.pts.iter().map(|(x, y)| format!("{x:.1},{y:.1}")).collect();
        s.push_str(&format!("<polyline points=\"{}\" fill=\"none\" stroke=\"#a6adc8\" stroke-width=\"1.5\" marker-end=\"url(#a)\"/>\n", pts.join(" ")));
        if let (Some(l), Some(a), Some(b)) = (&e.label, e.pts.first(), e.pts.get(1)) {
            s.push_str(&format!("<text x=\"{:.1}\" y=\"{:.1}\" fill=\"#f9e2af\" font-size=\"10\" text-anchor=\"middle\">{}</text>\n", (a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0 - 4.0, esc(l)));
        }
    }
    for n in &c.nodes {
        let (stroke, fill) = match n.kind {
            NK::Start => ("#a6e3a1", "#313244"),
            NK::End => ("#f38ba8", "#313244"),
            NK::Step => ("#89b4fa", "#313244"),
            NK::Return => ("#fab387", "#313244"),
            NK::Cond => ("#f9e2af", "#313244"),
            NK::Loop => ("#cba6f7", "#313244"),
        };
        match n.kind {
            NK::Cond | NK::Loop => {
                let (cx, cy) = (n.x + n.w / 2.0, n.y + n.h / 2.0);
                s.push_str(&format!(
                    "<polygon points=\"{:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1}\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"1.5\"/>\n",
                    cx, n.y, n.x + n.w, cy, cx, n.y + n.h, n.x, cy
                ));
            }
            _ => {
                let r = if matches!(n.kind, NK::Step) { 4.0 } else { n.h / 2.0 };
                s.push_str(&format!("<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{r}\" fill=\"{fill}\" stroke=\"{stroke}\" stroke-width=\"1.5\"/>\n", n.x, n.y, n.w, n.h));
            }
        }
        s.push_str(&format!("<text x=\"{:.1}\" y=\"{:.1}\" fill=\"#cdd6f4\" text-anchor=\"middle\" dominant-baseline=\"central\">{}</text>\n", n.x + n.w / 2.0, n.y + n.h / 2.0, esc(&n.text)));
    }
    s.push_str("</svg>\n");
    s
}

pub fn to_mermaid(c: &Chart) -> String {
    let mut s = String::from("flowchart TD\n");
    for n in &c.nodes {
        let t = n.text.replace('"', "'");
        let line = match n.kind {
            NK::Start | NK::End => format!("    n{}([\"{}\"])\n", n.id, t),
            NK::Return => format!("    n{}(\"{}\")\n", n.id, t),
            NK::Step => format!("    n{}[\"{}\"]\n", n.id, t),
            NK::Cond | NK::Loop => format!("    n{}{{\"{}\"}}\n", n.id, t),
        };
        s.push_str(&line);
    }
    for e in &c.edges {
        match &e.label {
            Some(l) => s.push_str(&format!("    n{} -->|{}| n{}\n", e.from, l, e.to)),
            None => s.push_str(&format!("    n{} --> n{}\n", e.from, e.to)),
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c_function() {
        let src = "#include <stdio.h>\nint add(int a, int b) {\n    if (a > b) {\n        return a;\n    }\n    return b;\n}\n";
        let f = analyze(src, Lang::C).unwrap();
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].name, "add");
        let c = &f[0].chart;
        assert_eq!(c.nodes.len(), 4); // start, if, return a, return b (End is unreachable)
        assert_eq!(c.edges.len(), 3);
        assert!(to_mermaid(c).starts_with("flowchart TD"));
        assert!(to_svg(c).contains("<svg"));
    }

    #[test]
    fn rust_loop() {
        let src = "fn main() {\n    let mut i = 0;\n    while i < 3 {\n        i += 1;\n    }\n    println!(\"{}\", i);\n}\n";
        let f = analyze(src, Lang::Rust).unwrap();
        assert_eq!(f[0].name, "main");
        let kinds: Vec<NK> = f[0].chart.nodes.iter().map(|n| n.kind).collect();
        assert!(kinds.contains(&NK::Loop) && kinds.contains(&NK::End));
    }

    #[test]
    fn python_function() {
        let src = "def f(x):\n    if x > 1:\n        return 1\n    for i in range(3):\n        print(i)\n    return 0\n";
        let f = analyze(src, Lang::Python).unwrap();
        assert_eq!(f[0].name, "f");
        assert_eq!(f[0].line, 1);
        assert_eq!(f[0].chart.nodes.len(), 6);
    }

    #[test]
    fn rejects_markdown() {
        assert!(analyze("# hi", Lang::Markdown).is_err());
    }
}
