//! Project data-flow diagrams (DFD): scan the workspace for functions and the data
//! they exchange (calls, console, files, environment, network, processes), build a
//! decomposition tree (Context -> Level 0..3), lay each level out and export it.
//!
//! Like the flowchart, this is a heuristic reader, not a compiler: functions are
//! found by their definitions and calls are matched by name.
use crate::explorer::all_files;
use crate::syntax::Lang;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Level names shown in the DFD window. "Context" is the whole system as one process.
pub const LEVELS: [&str; 5] = ["Context", "Level 0", "Level 1", "Level 2", "Level 3"];
pub const MAX_LEVEL: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DK {
    Process,
    Entity,
    Store,
}

#[derive(Clone, Debug)]
pub struct DNode {
    pub id: usize,
    pub kind: DK,
    pub label: String,
    pub number: String,
    /// Decomposition parent (process nodes only).
    pub parent: Option<usize>,
    /// 0 = context system, 1 = modules, 2 = functions, 3.. = call levels.
    pub depth: u8,
    pub file: Option<PathBuf>,
    pub line: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DFlow {
    pub from: usize,
    pub to: usize,
    pub label: String,
}

#[derive(Clone, Debug, Default)]
struct Fn {
    name: String,
    module: String,
    file: PathBuf,
    line: usize,
    calls: Vec<String>,
    callees: Vec<usize>,
    input: bool,
    output: bool,
    env: bool,
    net: bool,
    exec: bool,
    git: bool,
    reads: Vec<String>,
    writes: Vec<String>,
}

pub struct Dfd {
    pub project: String,
    pub nodes: Vec<DNode>,
    pub root: usize,
    funcs: Vec<Fn>,
    node_func: HashMap<usize, usize>,
    module_funcs: HashMap<usize, Vec<usize>>,
    entities: HashMap<&'static str, usize>,
    stores: Vec<(String, usize)>,
}

impl Dfd {
    pub fn node(&self, id: usize) -> Option<&DNode> {
        self.nodes.get(id)
    }

    fn children(&self, parent: usize) -> Vec<usize> {
        let mut v: Vec<usize> = self.nodes.iter().filter(|n| n.kind == DK::Process && n.parent == Some(parent)).map(|n| n.id).collect();
        v.sort_unstable();
        v
    }

    /// Process boxes that can be decomposed at `level` (0 = context, 1 = level 0 ...).
    pub fn parents_for_level(&self, level: usize) -> Vec<usize> {
        if level == 0 {
            return vec![self.root];
        }
        if level > MAX_LEVEL {
            return Vec::new();
        }
        self.nodes
            .iter()
            .filter(|n| n.kind == DK::Process && n.depth as usize + 1 == level && (level == 1 || !self.children(n.id).is_empty()))
            .map(|n| n.id)
            .collect()
    }

    fn funcs_of(&self, node: usize) -> Vec<usize> {
        if node == self.root {
            return (0..self.funcs.len()).collect();
        }
        if let Some(f) = self.node_func.get(&node) {
            return vec![*f];
        }
        self.module_funcs.get(&node).cloned().unwrap_or_default()
    }

    fn store_id(&self, name: &str) -> Option<usize> {
        self.stores.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, id)| *id)
    }

    fn entity(&self, key: &str) -> Option<usize> {
        self.entities.get(key).copied()
    }

    /// The diagram of one level: the children of `parent` plus the entities, stores and
    /// flows that touch them.
    pub fn view(&self, level: usize, parent: usize) -> View {
        let level = level.min(MAX_LEVEL);
        let (procs, title) = if level == 0 {
            (vec![self.root], format!("Context - {}", self.project))
        } else {
            if self.node(parent).is_none() {
                return View { title: String::new(), procs: Vec::new(), entities: Vec::new(), stores: Vec::new(), flows: Vec::new() };
            }
            let procs = self.children(parent);
            let title = format!("{} - {}", LEVELS[level], self.node(parent).map(|n| n.label.as_str()).unwrap_or(""));
            (procs, title)
        };

        let mut func_to_proc: HashMap<usize, usize> = HashMap::new();
        for &pid in &procs {
            for f in self.funcs_of(pid) {
                func_to_proc.insert(f, pid);
            }
        }

        // Calls between the visible processes (aggregated per pair).
        let mut calls: HashMap<(usize, usize), usize> = HashMap::new();
        for &pid in &procs {
            for f in self.funcs_of(pid) {
                for &g in &self.funcs[f].callees {
                    if let Some(&t) = func_to_proc.get(&g) {
                        if t != pid {
                            *calls.entry((pid, t)).or_insert(0) += 1;
                        }
                    }
                }
            }
        }
        let mut flows = Vec::new();
        let mut seen: HashSet<(usize, usize, String)> = HashSet::new();
        let mut pairs: Vec<((usize, usize), usize)> = calls.into_iter().collect();
        pairs.sort();
        for ((a, b), n) in pairs {
            let label = if n > 1 { format!("calls ×{n}") } else { "calls".to_string() };
            push_unique(&mut flows, &mut seen, a, b, label);
        }

        // Data exchanged with the outside world and with stores.
        for &pid in &procs {
            for f in self.funcs_of(pid) {
                let fi = &self.funcs[f];
                let to = |from: usize, to: usize, label: &str, flows: &mut Vec<DFlow>, seen: &mut HashSet<_>| {
                    push_unique(flows, seen, from, to, label)
                };
                if let Some(user) = self.entity("user") {
                    if fi.input {
                        to(user, pid, "input data", &mut flows, &mut seen);
                    }
                    if fi.output {
                        to(pid, user, "display data", &mut flows, &mut seen);
                    }
                }
                if let Some(os) = self.entity("os") {
                    if fi.env {
                        to(os, pid, "configuration", &mut flows, &mut seen);
                    }
                    if fi.exec {
                        to(pid, os, "commands", &mut flows, &mut seen);
                    }
                }
                if let Some(net) = self.entity("net") {
                    if fi.net {
                        to(pid, net, "requests", &mut flows, &mut seen);
                        to(net, pid, "responses", &mut flows, &mut seen);
                    }
                }
                if let Some(git) = self.entity("git") {
                    if fi.git {
                        to(pid, git, "git commands", &mut flows, &mut seen);
                        to(git, pid, "git status", &mut flows, &mut seen);
                    }
                }
                if let Some(tool) = self.entity("tool") {
                    if fi.exec {
                        to(pid, tool, "build / run", &mut flows, &mut seen);
                    }
                }
                if level > 0 {
                    for s in &fi.reads {
                        if let Some(sid) = self.store_id(s) {
                            to(sid, pid, "read", &mut flows, &mut seen);
                        }
                    }
                    for s in &fi.writes {
                        if let Some(sid) = self.store_id(s) {
                            to(pid, sid, "write", &mut flows, &mut seen);
                        }
                    }
                }
            }
        }

        let mut entities = Vec::new();
        let mut stores = Vec::new();
        for f in &flows {
            for id in [f.from, f.to] {
                match self.nodes[id].kind {
                    DK::Entity if !entities.contains(&id) => entities.push(id),
                    DK::Store if !stores.contains(&id) => stores.push(id),
                    _ => {}
                }
            }
        }
        entities.sort_unstable();
        stores.sort_unstable();
        View { title, procs, entities, stores, flows }
    }

    /// Labels from the context system down to `parent`, for the breadcrumb.
    pub fn ancestry(&self, parent: usize) -> Vec<String> {
        let mut out = Vec::new();
        let mut cur = Some(parent);
        while let Some(id) = cur {
            let Some(n) = self.node(id) else { break };
            out.push(n.label.clone());
            cur = n.parent;
        }
        out.reverse();
        out
    }
}

#[derive(Clone, Debug)]
pub struct View {
    pub title: String,
    pub procs: Vec<usize>,
    pub entities: Vec<usize>,
    pub stores: Vec<usize>,
    pub flows: Vec<DFlow>,
}

fn push_unique(flows: &mut Vec<DFlow>, seen: &mut HashSet<(usize, usize, String)>, from: usize, to: usize, label: impl Into<String>) {
    let label = label.into();
    if seen.insert((from, to, label.clone())) {
        flows.push(DFlow { from, to, label });
    }
}

// ───────────── source scanning ─────────────

fn trunc(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        let mut o: String = s.chars().take(n.saturating_sub(1)).collect();
        o.push('…');
        o
    }
}

#[derive(Clone, Copy, PartialEq)]
enum MState {
    Normal,
    Block,
    Str(char, bool),
    Triple(char),
}

/// Replace comments and string contents with spaces (one per char, same line count)
/// so structure detection is not fooled by text inside them.
fn mask(src: &str, lang: Lang) -> Vec<String> {
    let hash = lang == Lang::Python;
    let mut out = Vec::new();
    let mut st = MState::Normal;
    for raw in src.lines() {
        let mut line = String::new();
        let mut it = raw.chars().peekable();
        while let Some(c) = it.next() {
            match st {
                MState::Normal => {
                    if c == '/' && it.peek() == Some(&'/') && !hash {
                        line.push(' ');
                        line.push(' ');
                        it.next();
                        for _ in it.by_ref() {
                            line.push(' ');
                        }
                    } else if c == '#' && hash {
                        line.push(' ');
                        for _ in it.by_ref() {
                            line.push(' ');
                        }
                    } else if c == '/' && it.peek() == Some(&'*') {
                        line.push(' ');
                        line.push(' ');
                        it.next();
                        st = MState::Block;
                    } else if c == '"' {
                        let mut look = it.clone();
                        if look.next() == Some('"') && look.next() == Some('"') {
                            line.push('"');
                            line.push('"');
                            line.push('"');
                            it.next();
                            it.next();
                            st = MState::Triple('"');
                        } else {
                            line.push('"');
                            st = MState::Str('"', false);
                        }
                    } else if c == '\'' {
                        let mut look = it.clone();
                        if hash && look.next() == Some('\'') && look.next() == Some('\'') {
                            line.push('\'');
                            line.push('\'');
                            line.push('\'');
                            it.next();
                            it.next();
                            st = MState::Triple('\'');
                            continue;
                        }
                        let closed = match (look.next(), look.next()) {
                            (Some('\\'), Some(_)) => look.next() == Some('\''),
                            (Some(_), Some('\'')) => true,
                            _ => false,
                        };
                        if closed {
                            line.push('\'');
                            st = MState::Str('\'', false);
                        } else {
                            line.push(c);
                        }
                    } else {
                        line.push(c);
                    }
                }
                MState::Block => {
                    if c == '*' && it.peek() == Some(&'/') {
                        line.push(' ');
                        line.push(' ');
                        it.next();
                        st = MState::Normal;
                    } else {
                        line.push(' ');
                    }
                }
                MState::Str(q, esc) => {
                    if esc {
                        line.push(' ');
                        st = MState::Str(q, false);
                    } else if c == '\\' {
                        line.push(' ');
                        st = MState::Str(q, true);
                    } else if c == q {
                        line.push(q);
                        st = MState::Normal;
                    } else {
                        line.push(' ');
                    }
                }
                MState::Triple(q) => {
                    if c == q {
                        let mut look = it.clone();
                        if look.next() == Some(q) && look.next() == Some(q) {
                            line.push(q);
                            line.push(q);
                            line.push(q);
                            it.next();
                            it.next();
                            st = MState::Normal;
                        } else {
                            line.push(' ');
                        }
                    } else {
                        line.push(' ');
                    }
                }
            }
        }
        if matches!(st, MState::Str(..)) {
            st = MState::Normal;
        }
        out.push(line);
    }
    out
}

fn string_literals(s: &str) -> Vec<String> {
    let ch: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < ch.len() {
        if ch[i] == '"' || ch[i] == '\'' {
            let q = ch[i];
            i += 1;
            let mut cur = String::new();
            while i < ch.len() {
                let c = ch[i];
                if c == '\\' && i + 1 < ch.len() {
                    cur.push(ch[i + 1]);
                    i += 2;
                    continue;
                }
                if c == q {
                    i += 1;
                    break;
                }
                cur.push(c);
                i += 1;
            }
            if !cur.trim().is_empty() {
                out.push(cur);
            }
        } else {
            i += 1;
        }
    }
    out
}

fn is_kw(s: &str) -> bool {
    matches!(
        s,
        "if" | "for" | "while" | "switch" | "return" | "match" | "sizeof" | "catch" | "else" | "do" | "case" | "new" | "delete" | "typeof" | "defined" | "assert" | "in"
    )
}

fn calls_in(line: &str) -> Vec<String> {
    let ch: Vec<char> = line.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < ch.len() {
        if ch[i].is_alphabetic() || ch[i] == '_' {
            let st = i;
            while i < ch.len() && (ch[i].is_alphanumeric() || ch[i] == '_') {
                i += 1;
            }
            let name: String = ch[st..i].iter().collect();
            let mut j = i;
            while j < ch.len() && ch[j].is_whitespace() {
                j += 1;
            }
            if j < ch.len() && ch[j] == '!' {
                j += 1;
                while j < ch.len() && ch[j].is_whitespace() {
                    j += 1;
                }
            }
            if j < ch.len() && ch[j] == '(' && !is_kw(&name) {
                out.push(name);
            }
        } else {
            i += 1;
        }
    }
    out
}

fn contains_any(hay: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| hay.contains(n))
}

const OUT_IO: &[&str] = &[
    "println!", "print!", "eprintln!", "printf(", "puts(", "putchar(", "fprintf(stdout", "writeln!(stdout", "write!(stdout", "std::cout", "cout <<", "ui.label", "ui.heading", "ui.button",
    "ui.monospace", "console.log", "msgbox",
];
const IN_IO: &[&str] = &["read_line", "stdin(", "input(", "scanf(", "fgets(", "getchar(", "env::args", "args()", "argv"];
const ENV_IO: &[&str] = &["env::var", "std::env", "getenv(", "os.environ", "process::env"];
const NET_IO: &[&str] = &["tcpstream", "tcplistener", "reqwest", "hyper::", "socket(", "http::", "ureq", "curl"];
const EXEC_IO: &[&str] = &["command::new", "process::command", "subprocess.", "os.system", "system(", "popen(", "execv", "exec("];
const READ_IO: &[&str] = &["fs::read", "read_to_string", "file::open", "openoptions::new().read", "fopen(", "readlines", "std::fs::read", "from_reader"];
const WRITE_IO: &[&str] = &["fs::write", "file::create", "openoptions::new().write", "fwrite", "fputs", "serde_json::to_writer", "save(", "write_all", "std::fs::write", "create_dir", "remove_file", "rename("];

fn path_like(s: &str) -> bool {
    let t = s.trim();
    if t.is_empty() || t.len() > 80 || t.contains('\n') {
        return false;
    }
    if t.contains('/') || t.contains('\\') {
        return true;
    }
    match t.rsplit_once('.') {
        Some((_, ext)) => !ext.is_empty() && ext.len() <= 5 && ext.chars().all(|c| c.is_ascii_alphanumeric()),
        None => matches!(t, "notes" | "target" | ".git"),
    }
}

fn store_name(s: &str) -> String {
    let mut t = s.trim().replace('\\', "/");
    if let Some(i) = t.find('{') {
        t.truncate(i);
        t.push('*');
    }
    let parts: Vec<&str> = t.split('/').filter(|p| !p.is_empty()).collect();
    let short = match parts.len() {
        0 => t.clone(),
        1 => parts[0].to_string(),
        _ => format!("{}/{}", parts[parts.len() - 2], parts[parts.len() - 1]),
    };
    trunc(&short, 40)
}

fn rust_fn_name(line: &str) -> Option<String> {
    let idx = line.find("fn ")?;
    if idx > 0 {
        let prev = line[..idx].chars().last()?;
        if prev.is_alphanumeric() || prev == '_' {
            return None;
        }
    }
    let after = line[idx + 3..].trim_start();
    let name: String = after.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

fn c_fn_name(line: &str) -> Option<String> {
    if line.trim_start().starts_with('#') {
        return None;
    }
    let open = line.find('(')?;
    let before = line[..open].trim_end();
    let name: String = before.chars().rev().take_while(|c| c.is_alphanumeric() || matches!(*c, '_' | ':' | '~')).collect::<Vec<_>>().into_iter().rev().collect();
    if name.is_empty() {
        return None;
    }
    let simple = name.rsplit("::").next().unwrap_or(&name);
    if is_kw(simple) || matches!(simple, "main_loop" | "else" | "catch") {
        return None;
    }
    let lead = before[..before.len() - name.len()].trim();
    if lead.contains('=') || matches!(lead.split_whitespace().next().unwrap_or(""), "return" | "typedef" | "else" | "case") {
        return None;
    }
    if lead.is_empty() && !name.contains("::") && simple != "main" && !name.starts_with('~') {
        return None; // a call or macro, not a definition
    }
    Some(simple.to_string())
}

fn fn_header(line: &str, lang: Lang) -> Option<String> {
    if lang == Lang::Rust {
        rust_fn_name(line)
    } else {
        c_fn_name(line)
    }
}

/// Find the `{` that opens a function body, stopping at a `;` (a declaration).
fn body_open(masked: &[String], from: usize) -> Option<usize> {
    for k in from..masked.len().min(from + 4) {
        for c in masked[k].chars() {
            if c == '{' {
                return Some(k);
            }
            if c == ';' {
                return None;
            }
        }
    }
    None
}

fn body_close(masked: &[String], from: usize) -> usize {
    let mut depth = 0i32;
    for k in from..masked.len() {
        for c in masked[k].chars() {
            if c == '{' {
                depth += 1;
            } else if c == '}' {
                depth -= 1;
                if depth == 0 {
                    return k;
                }
            }
        }
    }
    masked.len()
}

fn collect_facts(f: &mut Fn, masked: &str, original: &str, literals: &mut HashMap<String, usize>) {
    for l in string_literals(original) {
        *literals.entry(l).or_insert(0) += 1;
    }
    for c in calls_in(masked) {
        f.calls.push(c);
    }
    let low = masked.to_lowercase();
    if contains_any(&low, OUT_IO) {
        f.output = true;
    }
    if contains_any(&low, IN_IO) {
        f.input = true;
    }
    if contains_any(&low, ENV_IO) {
        f.env = true;
    }
    if contains_any(&low, NET_IO) {
        f.net = true;
    }
    if contains_any(&low, EXEC_IO) {
        f.exec = true;
    }
    if f.module.contains("git") || low.contains("git_") {
        f.git = true;
    }
    let reading = contains_any(&low, READ_IO) && !low.contains("stdin");
    let writing = contains_any(&low, WRITE_IO) && !low.contains("stdout");
    if reading || writing {
        let mut named = false;
        for s in string_literals(original) {
            if path_like(&s) {
                let n = store_name(&s);
                if reading {
                    f.reads.push(n.clone());
                }
                if writing {
                    f.writes.push(n.clone());
                }
                named = true;
            }
        }
        if !named {
            if reading {
                f.reads.push("File system".into());
            }
            if writing {
                f.writes.push("File system".into());
            }
        }
    }
}

fn make_fn(name: String, start: usize, end: usize, masked: &[String], original: &[String], file: &Path, module: &str, literals: &mut HashMap<String, usize>) -> Fn {
    let mut f = Fn { name, module: module.to_string(), file: file.to_path_buf(), line: start + 1, ..Default::default() };
    for k in start + 1..end.min(masked.len()) {
        collect_facts(&mut f, &masked[k], original.get(k).map(|s| s.as_str()).unwrap_or(""), literals);
    }
    f.calls.sort();
    f.calls.dedup();
    f.reads.sort();
    f.reads.dedup();
    f.writes.sort();
    f.writes.dedup();
    f
}

fn parse_functions(src: &str, lang: Lang, file: &Path, module: &str, literals: &mut HashMap<String, usize>) -> Vec<Fn> {
    let masked = mask(src, lang);
    let original: Vec<String> = src.lines().map(|l| l.to_string()).collect();
    let mut out = Vec::new();
    if lang == Lang::Python {
        let mut i = 0;
        while i < masked.len() {
            let t = masked[i].trim_start();
            let rest = t.strip_prefix("async def ").or_else(|| t.strip_prefix("def "));
            let Some(rest) = rest else {
                i += 1;
                continue;
            };
            let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            if name.is_empty() {
                i += 1;
                continue;
            }
            let indent = masked[i].chars().take_while(|c| *c == ' ' || *c == '\t').count();
            let mut end = i + 1;
            while end < masked.len() {
                let l = &masked[end];
                if l.trim().is_empty() {
                    end += 1;
                    continue;
                }
                let ind = l.chars().take_while(|c| *c == ' ' || *c == '\t').count();
                if ind <= indent {
                    break;
                }
                end += 1;
            }
            out.push(make_fn(name, i, end, &masked, &original, file, module, literals));
            i = end.max(i + 1);
        }
    } else {
        let mut i = 0;
        while i < masked.len() {
            let Some(name) = fn_header(&masked[i], lang) else {
                i += 1;
                continue;
            };
            let Some(open) = body_open(&masked, i) else {
                i += 1;
                continue;
            };
            let close = body_close(&masked, open);
            out.push(make_fn(name, i, close + 1, &masked, &original, file, module, literals));
            i = close + 1;
        }
    }
    out
}

// ───────────── the project model ─────────────

fn add_node(nodes: &mut Vec<DNode>, kind: DK, label: &str, number: &str, parent: Option<usize>, depth: u8, file: Option<PathBuf>, line: usize) -> usize {
    let id = nodes.len();
    nodes.push(DNode { id, kind, label: label.to_string(), number: number.to_string(), parent, depth, file, line });
    id
}

pub fn analyze(root: &Path) -> Result<Dfd, String> {
    let files = all_files(root, 3000);
    let mut literals: HashMap<String, usize> = HashMap::new();
    let mut funcs: Vec<Fn> = Vec::new();
    for f in &files {
        if funcs.len() >= 2500 {
            break;
        }
        let lang = Lang::from_path(f);
        if !matches!(lang, Lang::Rust | Lang::C | Lang::Cpp | Lang::Python | Lang::HolyC) {
            continue;
        }
        let Ok(meta) = std::fs::metadata(f) else { continue };
        if meta.len() > 1_500_000 {
            continue;
        }
        let Ok(src) = std::fs::read_to_string(f) else { continue };
        let rel = f.strip_prefix(root).unwrap_or(f).to_string_lossy().replace('\\', "/");
        funcs.extend(parse_functions(&src, lang, f, &rel, &mut literals));
    }
    if funcs.is_empty() {
        return Err("No functions found in this project's source files.".to_string());
    }
    funcs.truncate(2500);

    // Resolve calls to functions defined in the project (same module first).
    let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, f) in funcs.iter().enumerate() {
        by_name.entry(f.name.clone()).or_default().push(i);
    }
    let mut resolved: Vec<Vec<usize>> = vec![Vec::new(); funcs.len()];
    for i in 0..funcs.len() {
        let mut seen = HashSet::new();
        for c in &funcs[i].calls {
            if let Some(v) = by_name.get(c) {
                let pick = v.iter().copied().find(|j| funcs[*j].module == funcs[i].module).or_else(|| v.first().copied());
                if let Some(j) = pick {
                    if j != i && seen.insert(j) {
                        resolved[i].push(j);
                    }
                }
            }
        }
        resolved[i].truncate(16);
    }
    for (i, r) in resolved.into_iter().enumerate() {
        funcs[i].callees = r;
    }

    // Stores: files the code touches, plus literal file names that look like documents.
    let mut store_counts: HashMap<String, usize> = HashMap::new();
    for f in &funcs {
        for s in f.reads.iter().chain(f.writes.iter()) {
            *store_counts.entry(s.clone()).or_insert(0) += 1;
        }
    }
    for (lit, n) in &literals {
        let t = lit.trim();
        if t.len() > 60 || t.contains(' ') {
            continue;
        }
        let ext = t.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        if matches!(ext.as_str(), "json" | "md" | "toml" | "txt" | "log" | "csv" | "db" | "lock" | "ini" | "yaml" | "yml" | "cfg" | "in" | "out") {
            let name = store_name(t);
            *store_counts.entry(name).or_insert(0) += *n;
        }
    }
    let mut stores_v: Vec<(String, usize)> = store_counts.into_iter().collect();
    stores_v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    stores_v.truncate(12);

    let project = root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "Project".to_string());
    let mut nodes = Vec::new();
    let root_id = add_node(&mut nodes, DK::Process, &project, "0", None, 0, None, 0);

    let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, f) in funcs.iter().enumerate() {
        groups.entry(f.module.clone()).or_default().push(i);
    }
    for v in groups.values_mut() {
        v.sort_by_key(|i| funcs[*i].line);
    }

    let mut module_nodes: HashMap<String, usize> = HashMap::new();
    for (mi, (m, ids)) in groups.iter().enumerate() {
        let file = funcs[ids[0]].file.clone();
        let line = funcs[ids[0]].line;
        let id = add_node(&mut nodes, DK::Process, m, &format!("{}", mi + 1), Some(root_id), 1, Some(file), line);
        module_nodes.insert(m.clone(), id);
    }

    let mut node_func: HashMap<usize, usize> = HashMap::new();
    let mut module_funcs: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut func_nodes: HashMap<usize, usize> = HashMap::new();
    for (m, ids) in &groups {
        let mid = module_nodes[m];
        module_funcs.insert(mid, ids.clone());
        for (k, &fi) in ids.iter().enumerate() {
            let f = &funcs[fi];
            let num = format!("{}.{}", nodes[mid].number, k + 1);
            let id = add_node(&mut nodes, DK::Process, &f.name, &num, Some(mid), 2, Some(f.file.clone()), f.line);
            func_nodes.insert(fi, id);
            node_func.insert(id, fi);
        }
    }

    // Level 2: callees of each function.
    let mut level3: Vec<(usize, usize)> = Vec::new();
    for fi in 0..funcs.len() {
        let Some(&pid) = func_nodes.get(&fi) else { continue };
        for (k, &cj) in funcs[fi].callees.iter().take(10).enumerate() {
            if nodes.len() >= 5000 {
                break;
            }
            let num = format!("{}.{}", nodes[pid].number, k + 1);
            let id = add_node(&mut nodes, DK::Process, &funcs[cj].name, &num, Some(pid), 3, Some(funcs[cj].file.clone()), funcs[cj].line);
            node_func.insert(id, cj);
            level3.push((id, cj));
        }
    }
    // Level 3: callees of the level-2 processes.
    for (pid, fi) in level3 {
        for (k, &cj) in funcs[fi].callees.iter().take(6).enumerate() {
            if nodes.len() >= 6000 {
                break;
            }
            let num = format!("{}.{}", nodes[pid].number, k + 1);
            let id = add_node(&mut nodes, DK::Process, &funcs[cj].name, &num, Some(pid), 4, Some(funcs[cj].file.clone()), funcs[cj].line);
            node_func.insert(id, cj);
        }
    }

    let mut entities = HashMap::new();
    for (i, (key, label)) in [("user", "User"), ("os", "Operating System"), ("net", "Network"), ("git", "Git"), ("tool", "Toolchain")].into_iter().enumerate() {
        let id = add_node(&mut nodes, DK::Entity, label, &format!("E{}", i + 1), None, 0, None, 0);
        entities.insert(key, id);
    }
    let mut store_nodes = Vec::new();
    for (i, (name, _)) in stores_v.iter().enumerate() {
        let id = add_node(&mut nodes, DK::Store, name, &format!("D{}", i + 1), None, 0, None, 0);
        store_nodes.push((name.clone(), id));
    }

    Ok(Dfd { project, nodes, root: root_id, funcs, node_func, module_funcs, entities, stores: store_nodes })
}

// ───────────── layout ─────────────

#[derive(Clone, Debug)]
pub struct Box {
    pub id: usize,
    pub kind: DK,
    pub number: String,
    pub lines: Vec<String>,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Debug)]
pub struct Edge {
    pub from: usize,
    pub to: usize,
    pub pts: Vec<(f32, f32)>,
    pub label: String,
    pub label_at: (f32, f32),
}

#[derive(Clone, Debug)]
pub struct Chart {
    pub nodes: Vec<Box>,
    pub edges: Vec<Edge>,
    pub w: f32,
    pub h: f32,
}

const CH: f32 = 7.0;

fn wrap(s: &str, max: usize, max_lines: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut line = String::new();
    for word in s.split_whitespace() {
        let wl = word.chars().count();
        if line.is_empty() {
            line = word.to_string();
        } else if line.chars().count() + 1 + wl <= max {
            line.push(' ');
            line.push_str(word);
        } else {
            out.push(line);
            line = word.to_string();
            if out.len() >= max_lines {
                break;
            }
        }
        while line.chars().count() > max {
            let head: String = line.chars().take(max).collect();
            out.push(head);
            line = line.chars().skip(max).collect();
            if out.len() >= max_lines {
                break;
            }
        }
        if out.len() >= max_lines {
            break;
        }
    }
    if !line.is_empty() && out.len() < max_lines {
        out.push(line);
    }
    if out.is_empty() {
        out.push(String::new());
    }
    if out.len() == max_lines && s.chars().count() > out.iter().map(|l| l.chars().count()).sum::<usize>() {
        if let Some(last) = out.last_mut() {
            while last.chars().count() >= max {
                last.pop();
            }
            last.push('…');
        }
    }
    out
}

fn make_box(n: &DNode) -> Box {
    let (max_chars, max_lines, min_w, pad, lh, vpad) = match n.kind {
        DK::Process => (24, 3, 120.0, 30.0, 15.0, 22.0),
        DK::Entity => (22, 2, 100.0, 26.0, 15.0, 18.0),
        DK::Store => (22, 3, 110.0, 48.0, 15.0, 16.0),
    };
    let text = if n.kind == DK::Process && !n.number.is_empty() {
        format!("{} {}", n.number, n.label)
    } else {
        n.label.clone()
    };
    let lines = wrap(&text, max_chars, max_lines);
    let tw = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as f32 * CH;
    let w = (tw + pad).max(min_w);
    let h = (lines.len() as f32 * lh + vpad).max(if n.kind == DK::Process { 52.0 } else { 38.0 });
    Box { id: n.id, kind: n.kind, number: n.number.clone(), lines, x: 0.0, y: 0.0, w, h }
}

pub fn layout(dfd: &Dfd, view: &View) -> Chart {
    let mut boxes: Vec<Box> = Vec::new();
    for id in view.procs.iter().chain(view.entities.iter()).chain(view.stores.iter()) {
        if let Some(n) = dfd.node(*id) {
            boxes.push(make_box(n));
        }
    }
    let idx: HashMap<usize, usize> = boxes.iter().enumerate().map(|(i, b)| (b.id, i)).collect();
    let procs: Vec<usize> = view.procs.iter().filter_map(|id| idx.get(id).copied()).collect();
    let ents: Vec<usize> = view.entities.iter().filter_map(|id| idx.get(id).copied()).collect();
    let stores: Vec<usize> = view.stores.iter().filter_map(|id| idx.get(id).copied()).collect();
    let maxw = |v: &[usize]| v.iter().map(|i| boxes[*i].w).fold(0.0f32, f32::max);
    let maxh = |v: &[usize]| v.iter().map(|i| boxes[*i].h).fold(0.0f32, f32::max);
    let (ew, eh) = (maxw(&ents), maxh(&ents));
    let (sw, sh) = (maxw(&stores), maxh(&stores));
    let (pw, ph) = (maxw(&procs), maxh(&procs));
    let n = procs.len().max(1);
    let cols = ((n as f64).sqrt().ceil() as usize).clamp(1, 4);
    let rows = (n + cols - 1) / cols;
    let cell = ((pw + 46.0).max(160.0), (ph + 40.0).max(86.0));
    let gap = 84.0;
    let m = 26.0;
    let ent_block = if ents.is_empty() { 0.0 } else { ew };
    let store_block = if stores.is_empty() { 0.0 } else { sw };
    let proc_w = cols as f32 * cell.0;
    let proc_h = rows as f32 * cell.1;
    let ent_h = if ents.is_empty() { 0.0 } else { ents.len() as f32 * (eh + 14.0) - 14.0 };
    let store_h = if stores.is_empty() { 0.0 } else { stores.len() as f32 * (sh + 14.0) - 14.0 };
    let content_h = proc_h.max(ent_h).max(store_h);
    let w = m * 2.0 + ent_block + (if ents.is_empty() { 0.0 } else { gap }) + proc_w + (if stores.is_empty() { 0.0 } else { gap }) + store_block;
    let h = m * 2.0 + content_h;
    let px = m + ent_block + if ents.is_empty() { 0.0 } else { gap };
    let py = m + (content_h - proc_h) / 2.0;

    for (k, &bi) in procs.iter().enumerate() {
        let (col, row) = (k % cols, k / cols);
        let b = &mut boxes[bi];
        b.x = px + col as f32 * cell.0 + (cell.0 - b.w) / 2.0;
        b.y = py + row as f32 * cell.1 + (cell.1 - b.h) / 2.0;
    }
    for (k, &bi) in ents.iter().enumerate() {
        let b = &mut boxes[bi];
        b.x = m;
        b.y = m + (content_h - ent_h) / 2.0 + k as f32 * (eh + 14.0);
    }
    let sx = px + proc_w + gap;
    for (k, &bi) in stores.iter().enumerate() {
        let b = &mut boxes[bi];
        b.x = sx;
        b.y = m + (content_h - store_h) / 2.0 + k as f32 * (sh + 14.0);
    }

    let pos: HashMap<usize, (f32, f32, f32, f32)> = boxes.iter().map(|b| (b.id, (b.x, b.y, b.w, b.h))).collect();
    let mut edges = Vec::new();
    let mut pair_off: HashMap<(usize, usize), i32> = HashMap::new();
    for f in &view.flows {
        let (Some(a), Some(b)) = (pos.get(&f.from), pos.get(&f.to)) else { continue };
        let ac = (a.0 + a.2 / 2.0, a.1 + a.3 / 2.0);
        let bc = (b.0 + b.2 / 2.0, b.1 + b.3 / 2.0);
        let anchor = |r: &(f32, f32, f32, f32), tx: f32, ty: f32| -> (f32, f32) {
            let (cx, cy) = (r.0 + r.2 / 2.0, r.1 + r.3 / 2.0);
            let (ddx, ddy) = (tx - cx, ty - cy);
            if ddx.abs() >= ddy.abs() {
                if ddx >= 0.0 {
                    (r.0 + r.2, cy)
                } else {
                    (r.0, cy)
                }
            } else if ddy >= 0.0 {
                (cx, r.1 + r.3)
            } else {
                (cx, r.1)
            }
        };
        let s = anchor(a, bc.0, bc.1);
        let e = anchor(b, ac.0, ac.1);
        let key = if f.from <= f.to { (f.from, f.to) } else { (f.to, f.from) };
        let k = pair_off.entry(key).or_insert(0);
        let off = *k as f32 * 9.0;
        *k += 1;
        let pts = if (e.0 - s.0).abs() >= (e.1 - s.1).abs() {
            let mx = (s.0 + e.0) / 2.0 + off;
            vec![s, (mx, s.1), (mx, e.1), e]
        } else {
            let my = (s.1 + e.1) / 2.0 + off;
            vec![s, (s.0, my), (e.0, my), e]
        };
        let mid = ((pts[1].0 + pts[2].0) / 2.0, (pts[1].1 + pts[2].1) / 2.0);
        edges.push(Edge { from: f.from, to: f.to, pts, label: f.label.clone(), label_at: (mid.0 + 4.0, mid.1 - 6.0) });
    }

    Chart { nodes: boxes, edges, w: w.max(120.0), h: h.max(80.0) }
}

// ───────────── export ─────────────

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn mermaid_text(b: &Box) -> String {
    let t = if b.kind == DK::Store && !b.number.is_empty() {
        format!("{} {}", b.number, b.lines.join(" "))
    } else {
        b.lines.join(" ")
    };
    t.replace('"', "'").replace('[', "(").replace(']', ")").replace('{', "(").replace('}', ")")
}

pub fn to_mermaid(chart: &Chart) -> String {
    let mut s = String::from("flowchart LR\n");
    for b in &chart.nodes {
        let t = mermaid_text(b);
        let line = match b.kind {
            DK::Process => format!("    n{}(\"{}\")\n", b.id, t),
            DK::Entity => format!("    n{}[\"{}\"]\n", b.id, t),
            DK::Store => format!("    n{}[(\"{}\")]\n", b.id, t),
        };
        s.push_str(&line);
    }
    for e in &chart.edges {
        let l = e.label.replace('|', "/");
        if l.is_empty() {
            s.push_str(&format!("    n{} --> n{}\n", e.from, e.to));
        } else {
            s.push_str(&format!("    n{} -->|{}| n{}\n", e.from, l, e.to));
        }
    }
    s
}

pub fn to_svg(chart: &Chart) -> String {
    let mut s = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\" font-family=\"monospace\" font-size=\"12\">\n<rect width=\"100%\" height=\"100%\" fill=\"#1e1e2e\"/>\n<defs><marker id=\"a\" markerWidth=\"8\" markerHeight=\"8\" refX=\"7\" refY=\"4\" orient=\"auto\"><path d=\"M0,0 L8,4 L0,8 z\" fill=\"#a6adc8\"/></marker></defs>\n",
        w = chart.w.ceil(),
        h = chart.h.ceil()
    );
    for e in &chart.edges {
        let pts: Vec<String> = e.pts.iter().map(|(x, y)| format!("{x:.1},{y:.1}")).collect();
        s.push_str(&format!("<polyline points=\"{}\" fill=\"none\" stroke=\"#a6adc8\" stroke-width=\"1.5\" marker-end=\"url(#a)\"/>\n", pts.join(" ")));
        if !e.label.is_empty() {
            s.push_str(&format!(
                "<text x=\"{:.1}\" y=\"{:.1}\" fill=\"#f9e2af\" font-size=\"10\" text-anchor=\"middle\">{}</text>\n",
                e.label_at.0,
                e.label_at.1,
                esc(&e.label)
            ));
        }
    }
    for b in &chart.nodes {
        match b.kind {
            DK::Process => {
                s.push_str(&format!(
                    "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"14\" fill=\"#313244\" stroke=\"#89b4fa\" stroke-width=\"1.5\"/>\n",
                    b.x, b.y, b.w, b.h
                ));
                text_lines(&mut s, b, b.x + b.w / 2.0, b.y + b.h / 2.0, "#cdd6f4", "middle");
            }
            DK::Entity => {
                s.push_str(&format!(
                    "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"#313244\" stroke=\"#a6e3a1\" stroke-width=\"1.5\"/>\n",
                    b.x, b.y, b.w, b.h
                ));
                text_lines(&mut s, b, b.x + b.w / 2.0, b.y + b.h / 2.0, "#cdd6f4", "middle");
            }
            DK::Store => {
                s.push_str(&format!(
                    "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" fill=\"#313244\" stroke=\"#cba6f7\" stroke-width=\"1.5\"/>\n",
                    b.x, b.y, b.w, b.h
                ));
                s.push_str(&format!("<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"#cba6f7\" stroke-width=\"1.5\"/>\n", b.x + 30.0, b.y, b.x + 30.0, b.y + b.h));
                s.push_str(&format!(
                    "<text x=\"{:.1}\" y=\"{:.1}\" fill=\"#cba6f7\" text-anchor=\"middle\" dominant-baseline=\"central\">{}</text>\n",
                    b.x + 15.0,
                    b.y + b.h / 2.0,
                    esc(&b.number)
                ));
                text_lines(&mut s, b, b.x + 36.0, b.y + b.h / 2.0, "#cdd6f4", "start");
            }
        }
    }
    s.push_str("</svg>\n");
    s
}

fn text_lines(s: &mut String, b: &Box, x: f32, cy: f32, color: &str, anchor: &str) {
    let n = b.lines.len() as f32;
    for (i, l) in b.lines.iter().enumerate() {
        let y = cy + (i as f32 - (n - 1.0) / 2.0) * 15.0;
        s.push_str(&format!(
            "<text x=\"{x:.1}\" y=\"{y:.1}\" fill=\"{color}\" text-anchor=\"{anchor}\" dominant-baseline=\"central\">{}</text>\n",
            esc(l)
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(d: &Dfd, label: &str, depth: u8) -> usize {
        d.nodes.iter().find(|n| n.kind == DK::Process && n.label == label && n.depth == depth).unwrap_or_else(|| panic!("no {label} at {depth}")).id
    }

    #[test]
    fn parses_functions_and_facts() {
        let src = "fn main() {\n    let s = load();\n    println!(\"{}\", s);\n    helper();\n}\nfn helper() {\n    std::fs::write(\"out.txt\", \"x\").unwrap();\n}\n";
        let mut lits = HashMap::new();
        let f = parse_functions(src, Lang::Rust, Path::new("src/main.rs"), "src/main.rs", &mut lits);
        assert_eq!(f.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), vec!["main", "helper"]);
        assert!(f[0].output && f[0].calls.contains(&"load".to_string()) && f[0].calls.contains(&"helper".to_string()));
        assert!(f[1].writes.iter().any(|s| s == "out.txt"));
    }

    #[test]
    fn project_levels() {
        let dir = std::env::temp_dir().join(format!("rupnow_dfd_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(
            dir.join("src/main.rs"),
            "fn main() {\n    let cfg = load();\n    println!(\"cfg: {cfg}\");\n    helper();\n}\nfn helper() {\n    std::fs::write(\"out.txt\", \"x\").unwrap();\n}\n",
        )
        .unwrap();
        std::fs::write(dir.join("src/lib.rs"), "fn load() -> String {\n    std::fs::read_to_string(\"settings.json\").unwrap_or_default()\n}\n").unwrap();
        let d = analyze(&dir).unwrap();

        let ctx = d.view(0, d.root);
        assert_eq!(ctx.procs, vec![d.root]);
        assert!(ctx.entities.iter().any(|id| d.node(*id).unwrap().label == "User"));

        let l0 = d.view(1, d.root);
        assert_eq!(l0.procs.len(), 2);
        assert!(!l0.flows.is_empty());

        let main_mod = find(&d, "src/main.rs", 1);
        let l1 = d.view(2, main_mod);
        assert_eq!(l1.procs.len(), 2);
        assert!(l1.flows.iter().any(|f| f.label == "calls"));

        let main_fn = find(&d, "main", 2);
        let l2 = d.view(3, main_fn);
        assert!(l2.procs.iter().any(|id| d.node(*id).unwrap().label == "helper"));
        assert!(l2.stores.iter().any(|id| d.node(*id).unwrap().label.contains("out.txt")));

        let l3 = d.view(4, l2.procs.iter().copied().find(|id| d.node(*id).unwrap().label == "helper").unwrap());
        assert!(l3.procs.is_empty()); // helper does not call anything

        let chart = layout(&d, &l0);
        assert!(!chart.nodes.is_empty() && !chart.edges.is_empty());
        assert!(to_mermaid(&chart).starts_with("flowchart LR"));
        assert!(to_svg(&chart).contains("<svg"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn this_project_has_all_levels() {
        let d = analyze(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap();
        for level in 0..=MAX_LEVEL {
            let parents = d.parents_for_level(level);
            if level > 0 && parents.is_empty() {
                continue;
            }
            let v = d.view(level, parents[0]);
            let c = layout(&d, &v);
            assert!(!c.nodes.is_empty(), "level {level} has no boxes");
            assert!(to_svg(&c).contains("<svg"));
        }
    }

    #[test]
    fn empty_project_is_an_error() {
        let dir = std::env::temp_dir().join(format!("rupnow_dfd_empty_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(analyze(&dir).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
