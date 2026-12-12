//! Finding compilers and interpreters on this machine.
use super::exec::quiet;
use crate::settings::{self, Settings};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

/// First non-empty line printed by a command, if it succeeds.
pub fn first_line(mut cmd: Command) -> Option<String> {
    quiet(&mut cmd);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let pick = |b: &[u8]| String::from_utf8_lossy(b).lines().map(|l| l.trim().to_string()).find(|l| !l.is_empty());
    pick(&out.stdout).or_else(|| pick(&out.stderr))
}

/// "gcc (Ubuntu 13.3.0-6ubuntu2) 13.3.0" -> "13.3.0"
pub fn short_version(line: &str) -> String {
    for tok in line.split_whitespace() {
        if tok.starts_with(|c: char| c.is_ascii_digit()) && tok.contains('.') {
            return tok.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect::<String>().trim_end_matches('.').to_string();
        }
    }
    line.to_string()
}

/// Split "-O2 -DNAME=\"a b\"" into arguments (understands simple quotes).
pub fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut has = false;
    for ch in s.chars() {
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => cur.push(ch),
            None if ch == '"' || ch == '\'' => {
                quote = Some(ch);
                has = true;
            }
            None if ch.is_whitespace() => {
                if has || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                    has = false;
                }
            }
            None => cur.push(ch),
        }
    }
    if has || !cur.is_empty() {
        out.push(cur);
    }
    out
}

pub fn path_with(dir: &Path) -> OsString {
    let mut v = vec![dir.to_path_buf()];
    if let Some(e) = std::env::var_os("PATH") {
        v.extend(std::env::split_paths(&e));
    }
    std::env::join_paths(v).unwrap_or_default()
}

fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from)
}

// ───────────── Rust ─────────────
/// Path of rustc/cargo/rustup: setting, then ~/.cargo/bin, then PATH.
pub fn rust_tool(name: &str, over: &str) -> PathBuf {
    if !over.trim().is_empty() {
        return PathBuf::from(over.trim());
    }
    if let Some(h) = home() {
        let exe = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
        let p = h.join(".cargo").join("bin").join(exe);
        if p.exists() {
            return p;
        }
    }
    PathBuf::from(name)
}

pub fn rust_version(over: &str) -> Option<String> {
    let mut c = Command::new(rust_tool("rustc", over));
    c.arg("--version");
    first_line(c).map(|l| format!("rustc {}", short_version(&l)))
}

pub fn rustup_path() -> Option<PathBuf> {
    let p = rust_tool("rustup", "");
    let mut c = Command::new(&p);
    c.arg("--version");
    first_line(c).map(|_| p)
}

// ───────────── C ─────────────
pub struct Cc {
    pub exe: PathBuf,
    pub bin_dir: Option<PathBuf>,
    pub version: String,
}

fn gcc_in_root(root: &Path, base: &str) -> Option<PathBuf> {
    let name = if cfg!(windows) { format!("{base}.exe") } else { base.to_string() };
    for sub in ["", "bin", "MinGW64/bin", "MinGW32/bin", "MinGW/bin", "mingw64/bin"] {
        let p = if sub.is_empty() { root.join(&name) } else { root.join(sub).join(&name) };
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// Where Windows GCC distributions usually end up (Dev-C++, MSYS2, WinLibs from winget, or Rupnow's own download).
fn windows_roots() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    v.push(settings::data_dir().join("toolchains").join("winlibs").join("mingw64"));
    if let Some(l) = std::env::var_os("LOCALAPPDATA") {
        let l = PathBuf::from(l);
        if let Ok(rd) = std::fs::read_dir(l.join("Microsoft").join("WinGet").join("Packages")) {
            for e in rd.flatten() {
                if e.file_name().to_string_lossy().contains("WinLibs") {
                    v.push(e.path().join("mingw64"));
                }
            }
        }
        v.push(l.join("Microsoft").join("WinGet").join("Links"));
    }
    for var in ["ProgramFiles(x86)", "ProgramFiles", "ProgramW6432"] {
        if let Some(p) = std::env::var_os(var) {
            v.push(PathBuf::from(p).join("Dev-Cpp"));
        }
    }
    for r in [r"C:\Dev-Cpp", r"D:\Dev-Cpp", r"C:\msys64\ucrt64", r"C:\msys64\mingw64", r"C:\mingw64", r"C:\TDM-GCC-64"] {
        v.push(PathBuf::from(r));
    }
    v
}

pub fn find_c(over: &str) -> Option<Cc> {
    find_cc(over, false)
}

/// The C compiler (gcc / cc / clang) or, with `cpp`, the C++ compiler (g++ / c++ / clang++).
pub fn find_cc(over: &str, cpp: bool) -> Option<Cc> {
    let base = if cpp { "g++" } else { "gcc" };
    let names: [&str; 3] = if cpp { ["g++", "c++", "clang++"] } else { ["gcc", "cc", "clang"] };
    let mut cands: Vec<PathBuf> = Vec::new();
    let over = over.trim();
    if !over.is_empty() {
        let p = PathBuf::from(over);
        if p.is_dir() {
            if let Some(g) = gcc_in_root(&p, base) {
                cands.push(g);
            }
        } else {
            cands.push(p);
        }
    }
    for n in names {
        cands.push(PathBuf::from(n));
    }
    if cfg!(windows) {
        for r in windows_roots() {
            if let Some(g) = gcc_in_root(&r, base) {
                cands.push(g);
            }
        }
    }
    for c in cands {
        if c.is_absolute() && !c.exists() {
            continue;
        }
        let mut cmd = Command::new(&c);
        cmd.arg("--version");
        if let Some(v) = first_line(cmd) {
            let bin_dir = if c.is_absolute() { c.parent().map(|p| p.to_path_buf()) } else { None };
            return Some(Cc { exe: c, bin_dir, version: v });
        }
    }
    None
}

// ───────────── Git ─────────────
pub fn find_git() -> Option<(PathBuf, String)> {
    let mut cands: Vec<PathBuf> = vec![PathBuf::from("git")];
    if cfg!(windows) {
        for var in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            if let Some(p) = std::env::var_os(var) {
                let base = PathBuf::from(p);
                cands.push(base.join("Git").join("cmd").join("git.exe"));
                cands.push(base.join("Programs").join("Git").join("cmd").join("git.exe"));
            }
        }
    }
    for c in cands {
        if c.is_absolute() && !c.exists() {
            continue;
        }
        let mut cmd = Command::new(&c);
        cmd.arg("--version");
        if let Some(v) = first_line(cmd) {
            return Some((c, v));
        }
    }
    None
}

// ───────────── HolyC ─────────────
pub fn find_holyc(over: &str) -> Option<PathBuf> {
    let over = over.trim();
    if !over.is_empty() {
        let p = PathBuf::from(over);
        if p.is_file() {
            return Some(p);
        }
    }
    let name = if cfg!(windows) { "hcc.exe" } else { "hcc" };
    if let Some(paths) = std::env::var_os("PATH") {
        for d in std::env::split_paths(&paths) {
            let p = d.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    // built by Tools > Install HolyC compiler
    let root = settings::data_dir().join("toolchains").join("holyc-lang");
    let mut stack = vec![(root, 0usize)];
    while let Some((d, depth)) = stack.pop() {
        if let Ok(rd) = std::fs::read_dir(&d) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    if depth < 3 && e.file_name() != ".git" {
                        stack.push((p, depth + 1));
                    }
                } else if p.file_name().map(|n| n == name).unwrap_or(false) {
                    return Some(p);
                }
            }
        }
    }
    None
}

// ───────────── Python ─────────────
pub struct Py {
    pub prog: PathBuf,
    pub pre: Vec<String>,
    pub version: String,
}

impl Py {
    pub fn command(&self) -> Command {
        let mut c = Command::new(&self.prog);
        c.args(&self.pre);
        c
    }
}

pub fn find_python(over: &str) -> Option<Py> {
    let mut cands: Vec<(PathBuf, Vec<String>)> = Vec::new();
    let over = over.trim();
    if !over.is_empty() {
        cands.push((PathBuf::from(over), vec![]));
    }
    if cfg!(windows) {
        cands.push((PathBuf::from("python"), vec![]));
        cands.push((PathBuf::from("py"), vec!["-3".to_string()]));
        // per-user and system installs that are not on PATH yet (e.g. just installed by winget)
        let mut roots: Vec<PathBuf> = Vec::new();
        if let Some(l) = std::env::var_os("LOCALAPPDATA") {
            roots.push(PathBuf::from(l).join("Programs").join("Python"));
        }
        if let Some(p) = std::env::var_os("ProgramFiles") {
            roots.push(PathBuf::from(p));
        }
        roots.push(PathBuf::from(r"C:\"));
        for root in roots {
            if let Ok(rd) = std::fs::read_dir(&root) {
                for e in rd.flatten() {
                    if e.file_name().to_string_lossy().starts_with("Python3") {
                        let exe = e.path().join("python.exe");
                        if exe.is_file() {
                            cands.push((exe, vec![]));
                        }
                    }
                }
            }
        }
    } else {
        cands.push((PathBuf::from("python3"), vec![]));
        cands.push((PathBuf::from("python"), vec![]));
    }
    for (prog, pre) in cands {
        let mut c = Command::new(&prog);
        c.args(&pre).arg("--version");
        if let Some(v) = first_line(c) {
            if v.starts_with("Python 3") {
                return Some(Py { prog, pre, version: v });
            }
        }
    }
    None
}

// ───────────── overview for the status bar ─────────────
#[derive(Clone, Default)]
pub struct ToolInfo {
    pub rust: Option<String>,
    pub c: Option<String>,
    pub cpp: Option<String>,
    pub py: Option<String>,
    pub git: Option<String>,
}

impl ToolInfo {
    pub fn any_missing(&self) -> bool {
        self.rust.is_none() || self.c.is_none() || self.cpp.is_none() || self.py.is_none() || self.git.is_none()
    }
}

pub fn survey(s: &Settings) -> ToolInfo {
    ToolInfo {
        rust: rust_version(&s.rustc),
        c: find_c(&s.c_compiler).map(|c| {
            let name = c.exe.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "cc".into());
            format!("{} {}", name, short_version(&c.version))
        }),
        cpp: find_cc(&s.cpp_compiler, true).map(|c| {
            let name = c.exe.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "c++".into());
            format!("{} {}", name, short_version(&c.version))
        }),
        git: find_git().map(|(_, v)| format!("git {}", short_version(&v))),
        py: find_python(&s.py_interpreter).map(|p| format!("Python {}", short_version(&p.version))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(short_version("gcc (Ubuntu 13.3.0-6ubuntu2~24.04.1) 13.3.0"), "13.3.0");
        assert_eq!(short_version("rustc 1.82.0 (f6e511eec 2024-10-15)"), "1.82.0");
        assert_eq!(short_version("Python 3.12.3"), "3.12.3");
    }

    #[test]
    fn args() {
        assert_eq!(split_args("-O2 -DX=\"a b\" 'c d'"), vec!["-O2", "-DX=a b", "c d"]);
        assert!(split_args("   ").is_empty());
    }
}
