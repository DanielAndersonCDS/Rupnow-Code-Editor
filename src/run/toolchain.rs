//! Installing and updating compilers/interpreters.
//!
//! Linux : one privileged package-manager call through pkexec (apt, dnf, pacman, zypper) for gcc + python3-venv,
//!         rustup (no root needed) for Rust.
//! Windows: winget for WinLibs (GCC) and Python, direct WinLibs download as a fallback, rustup for Rust
//!         (GNU host, so no Visual Studio is needed).
use super::exec::Mode;
use super::{tools, Level, Runner};
use crate::settings::{self, Settings};
use crate::syntax::Lang;
use std::path::Path;
use std::process::Command;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Want {
    Rust,
    C,
    Python,
    Git,
}

pub fn missing(s: &Settings) -> Vec<Want> {
    let mut v = Vec::new();
    if tools::rust_version(&s.rustc).is_none() {
        v.push(Want::Rust);
    }
    if tools::find_c(&s.c_compiler).is_none() || tools::find_cc(&s.cpp_compiler, true).is_none() {
        v.push(Want::C);
    }
    if tools::find_python(&s.py_interpreter).is_none() {
        v.push(Want::Python);
    }
    if tools::find_git().is_none() {
        v.push(Want::Git);
    }
    v
}

pub fn needed_for(lang: Lang, s: &Settings) -> Vec<Want> {
    match lang {
        Lang::Rust if tools::rust_version(&s.rustc).is_none() => vec![Want::Rust],
        Lang::C if tools::find_c(&s.c_compiler).is_none() => vec![Want::C],
        Lang::Cpp if tools::find_cc(&s.cpp_compiler, true).is_none() => vec![Want::C],
        Lang::Python if tools::find_python(&s.py_interpreter).is_none() => vec![Want::Python],
        _ => vec![],
    }
}

/// Install (or with `update`, upgrade) the requested toolchains.
pub fn provision(r: &Runner, s: &Settings, want: &[Want], update: bool) -> bool {
    let mut ok = true;
    if cfg!(windows) {
        let need_cc = want.contains(&Want::C) || (want.contains(&Want::Rust) && tools::find_c(&s.c_compiler).is_none());
        if need_cc {
            ok &= windows_c(r, update);
        }
        if want.contains(&Want::Python) {
            ok &= winget(r, "Python.Python.3.12", update) || update;
        }
        if want.contains(&Want::Git) {
            ok &= winget(r, "Git.Git", update) || update;
        }
    } else {
        let mut list: Vec<Want> = want.iter().copied().filter(|w| *w != Want::Rust).collect();
        // rustc links through `cc`, so Rust needs a C toolchain too
        if want.contains(&Want::Rust) && !list.contains(&Want::C) && (update || tools::find_c(&s.c_compiler).is_none()) {
            list.push(Want::C);
        }
        let curl_needed = want.contains(&Want::Rust) && tools::rustup_path().is_none() && !have("curl") && !have("wget");
        if !list.is_empty() || curl_needed {
            ok &= linux_packages(r, &list, curl_needed, update, want.contains(&Want::Rust) && tools::rustup_path().is_none());
        }
    }
    if want.contains(&Want::Rust) && !r.cancelled() {
        ok &= rust(r, s, update);
    }
    if r.cancelled() {
        return false;
    }
    if ok {
        r.say(Level::Ok, if update { "Toolchains updated." } else { "Toolchains installed." });
    } else {
        r.say(Level::Warn, "Some steps did not finish. Details are above.");
    }
    ok
}

fn have(tool: &str) -> bool {
    let mut c = Command::new(tool);
    c.arg("--version");
    tools::first_line(c).is_some()
}

// ───────────── Linux ─────────────
fn package_manager() -> Option<&'static str> {
    ["apt-get", "dnf", "pacman", "zypper"].into_iter().find(|pm| have(pm))
}

fn linux_packages(r: &Runner, list: &[Want], curl: bool, update: bool, apt_rust: bool) -> bool {
    let Some(pm) = package_manager() else {
        r.say(Level::Fail, "No supported package manager found (apt, dnf, pacman, zypper). Install gcc and python3 yourself.");
        return false;
    };
    let mut pk: Vec<&str> = Vec::new();
    for w in list.iter().copied() {
        match (pm, w) {
            ("apt-get", Want::C) => pk.push("build-essential"),
            ("apt-get", Want::Python) => pk.extend(["python3", "python3-venv", "python3-pip"]),
            ("dnf", Want::C) | ("zypper", Want::C) => pk.extend(["gcc", "gcc-c++", "make"]),
            ("dnf", Want::Python) | ("zypper", Want::Python) => pk.extend(["python3", "python3-pip"]),
            ("pacman", Want::C) => pk.push("base-devel"),
            ("pacman", Want::Python) => pk.extend(["python", "python-pip"]),
            (_, Want::Git) => pk.push("git"),
            _ => {}
        }
    }
    if curl {
        pk.push("curl");
        if pm == "apt-get" {
            pk.push("ca-certificates");
        }
    }
    let _ = apt_rust;
    if pk.is_empty() {
        return true;
    }
    let l = pk.join(" ");
    let script = match pm {
        "apt-get" => format!("DEBIAN_FRONTEND=noninteractive apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y {l}"),
        "dnf" if update => format!("dnf install -y {l} && dnf upgrade -y {l}"),
        "dnf" => format!("dnf install -y {l}"),
        "pacman" if update => format!("pacman -S --noconfirm {l}"),
        "pacman" => format!("pacman -S --noconfirm --needed {l}"),
        "zypper" if update => format!("zypper --non-interactive install {l} && zypper --non-interactive update {l}"),
        _ => format!("zypper --non-interactive install {l}"),
    };
    r.say(Level::Info, format!("Installing system packages ({l}). A password prompt will appear."));
    let mut c = Command::new("pkexec");
    c.arg("sh").arg("-c").arg(&script);
    let res = r.exec(c, Mode::Plain);
    if res.spawn_failed {
        r.say(Level::Warn, "pkexec is not available. Run this in a terminal, then press Run again:");
        r.say(Level::Out, format!("  sudo sh -c '{script}'"));
        return false;
    }
    if res.code == Some(126) || res.code == Some(127) {
        r.say(Level::Warn, "The password prompt was cancelled or not authorised.");
    }
    res.code == Some(0)
}

// ───────────── Windows ─────────────
fn winget(r: &Runner, id: &str, update: bool) -> bool {
    if !have("winget") {
        r.say(Level::Info, "winget is not available on this PC.");
        return false;
    }
    let mut c = Command::new("winget");
    c.arg(if update { "upgrade" } else { "install" }).args(["--id", id, "-e", "--silent", "--accept-package-agreements", "--accept-source-agreements"]);
    let res = r.exec(c, Mode::Plain);
    if update && res.code != Some(0) {
        r.say(Level::Info, "winget made no changes (already up to date, or not installed through winget).");
        return true;
    }
    res.code == Some(0)
}

fn windows_c(r: &Runner, update: bool) -> bool {
    if winget(r, "BrechtSanders.WinLibs.POSIX.UCRT", update) {
        return true;
    }
    if update && tools::find_c("").is_some() {
        return true;
    }
    winlibs_download(r)
}

fn winlibs_download(r: &Runner) -> bool {
    let tc = settings::data_dir().join("toolchains");
    let tmp = settings::temp_dir();
    let _ = std::fs::create_dir_all(&tmp);
    let api = tmp.join("winlibs.json");
    r.say(Level::Info, "Looking up the latest GCC for Windows (WinLibs)...");
    if !download(r, "https://api.github.com/repos/brechtsanders/winlibs_mingw/releases/latest", &api) {
        return false;
    }
    let json = std::fs::read_to_string(&api).unwrap_or_default();
    let v: serde_json::Value = serde_json::from_str(&json).unwrap_or(serde_json::Value::Null);
    let url: Option<String> = v["assets"].as_array().and_then(|a| {
        a.iter()
            .filter_map(|x| x["browser_download_url"].as_str())
            .find(|u| {
                let n = u.rsplit('/').next().unwrap_or("");
                n.starts_with("winlibs-x86_64-posix-seh-gcc-") && n.contains("ucrt") && n.ends_with(".zip") && !n.contains("llvm")
            })
            .map(|s| s.to_string())
    });
    let Some(url) = url else {
        r.say(Level::Fail, "Could not find a WinLibs download. Install MinGW-w64 yourself and set its path in Customize > C.");
        return false;
    };
    let zip = tmp.join("winlibs.zip");
    r.say(Level::Info, "Downloading GCC (this is a large file, a few minutes)...");
    if !download(r, &url, &zip) {
        return false;
    }
    let dest = tc.join("winlibs");
    let _ = std::fs::remove_dir_all(&dest);
    let _ = std::fs::create_dir_all(&dest);
    let mut c = Command::new("tar");
    c.arg("-xf").arg(&zip).arg("-C").arg(&dest);
    let res = r.exec(c, Mode::Plain);
    let _ = std::fs::remove_file(&zip);
    res.code == Some(0) && tools::find_c("").is_some()
}

// ───────────── shared ─────────────
fn download(r: &Runner, url: &str, dest: &Path) -> bool {
    let _ = std::fs::remove_file(dest);
    let mut c = Command::new("curl");
    c.args(["-fsSL", "--retry", "2", "-o"]).arg(dest).arg(url);
    let res = r.exec(c, Mode::Plain);
    if res.code == Some(0) && dest.exists() {
        return true;
    }
    if !res.spawn_failed {
        r.say(Level::Fail, "Download failed (no internet connection?).");
        return false;
    }
    let mut c = Command::new("wget");
    c.arg("-q").arg("-O").arg(dest).arg(url);
    let res = r.exec(c, Mode::Plain);
    if res.code == Some(0) && dest.exists() {
        return true;
    }
    r.say(Level::Fail, "Download failed (no internet connection, or neither curl nor wget is installed).");
    false
}

fn rust(r: &Runner, s: &Settings, update: bool) -> bool {
    if let Some(ru) = tools::rustup_path() {
        let mut c = Command::new(&ru);
        if update {
            c.arg("update");
        } else {
            c.args(["toolchain", "install", "stable", "--profile", "minimal"]);
        }
        let ok = r.exec(c, Mode::Plain).code == Some(0);
        if ok && !update {
            let mut c = Command::new(&ru);
            c.args(["default", "stable"]);
            r.exec(c, Mode::Plain);
        }
        return ok;
    }
    if tools::rust_version(&s.rustc).is_some() {
        if update {
            r.say(Level::Info, "Rust here is managed by your system package manager; update it with that (for example: sudo apt upgrade).");
        }
        return true;
    }
    let dir = settings::temp_dir();
    let _ = std::fs::create_dir_all(&dir);
    r.say(Level::Info, "Downloading the Rust installer (rustup)...");
    let mut c;
    if cfg!(windows) {
        let f = dir.join("rustup-init.exe");
        if !download(r, "https://win.rustup.rs/x86_64", &f) {
            return false;
        }
        c = Command::new(&f);
        c.args(["-y", "--profile", "minimal", "--default-host", "x86_64-pc-windows-gnu"]);
    } else {
        let f = dir.join("rustup-init.sh");
        if !download(r, "https://sh.rustup.rs", &f) {
            return false;
        }
        c = Command::new("sh");
        c.arg(&f).args(["-y", "--profile", "minimal"]);
    }
    r.exec(c, Mode::Plain).code == Some(0)
}

/// Download and build holyc-lang (https://github.com/Jamesbarford/holyc-lang). Experimental: Linux/macOS only.
pub fn install_holyc(r: &Runner, s: &Settings) -> bool {
    if cfg!(windows) {
        r.say(Level::Warn, "The HolyC compiler (holyc-lang) supports Linux and macOS. On Windows, use WSL.");
        return false;
    }
    let Some((git, _)) = tools::find_git() else {
        r.say(Level::Fail, "Git is needed to download the HolyC compiler. Use Tools > Install missing toolchains first.");
        return false;
    };
    let dir = settings::data_dir().join("toolchains").join("holyc-lang");
    if dir.join(".git").exists() {
        let mut c = Command::new(&git);
        c.arg("-C").arg(&dir).args(["pull", "--ff-only"]);
        r.exec(c, Mode::Plain);
    } else {
        if let Some(parent) = dir.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let mut c = Command::new(&git);
        c.args(["clone", "--depth", "1", "https://github.com/Jamesbarford/holyc-lang.git"]).arg(&dir);
        if r.exec(c, Mode::Plain).code != Some(0) {
            return false;
        }
    }
    r.say(Level::Info, "Building the HolyC compiler (needs make or cmake, and a C compiler)...");
    if dir.join("Makefile").is_file() {
        let mut c = Command::new("make");
        c.current_dir(&dir);
        r.exec(c, Mode::Plain);
    } else if dir.join("CMakeLists.txt").is_file() {
        let mut c = Command::new("cmake");
        c.current_dir(&dir).args(["-S", ".", "-B", "build"]);
        if r.exec(c, Mode::Plain).code == Some(0) {
            let mut c = Command::new("cmake");
            c.current_dir(&dir).args(["--build", "build"]);
            r.exec(c, Mode::Plain);
        }
    }
    match tools::find_holyc(&s.holyc_compiler) {
        Some(p) => {
            r.say(Level::Ok, format!("HolyC compiler ready: {}", p.display()));
            true
        }
        None => {
            r.say(Level::Fail, "The build finished but no `hcc` binary was found. Build holyc-lang by hand and set its path in Customize > HolyC.");
            false
        }
    }
}
