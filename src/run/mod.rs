//! The one-button run engine: build / check / run for Rust, C and Python, plus toolchain setup.
use crate::settings::Settings;
use crate::syntax::Lang;
use std::path::PathBuf;

mod c;
mod exec;
mod holyc;
mod pyenv;
mod python;
mod rust;
pub mod toolchain;
pub mod tools;

pub use exec::{quiet, Mode, Runner, Slot, StdinSlot};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Check,
    Build,
    Run,
    /// install whatever toolchain is missing
    Install,
    /// update every toolchain
    Update,
    /// download and build the HolyC compiler (experimental)
    InstallHolyC,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    Out,
    Err,
    Info,
    Warn,
    Note,
    Ok,
    Fail,
}

#[derive(Clone, Debug)]
pub struct Diag {
    pub level: String,
    pub msg: String,
    pub file: String,
    pub line: usize,
    pub col: usize,
}

pub enum Msg {
    /// raw process output chunk (may end mid-line)
    Text(Level, String),
    /// complete line(s)
    Line(Level, String),
    Diag(Diag),
    Done(bool, Option<i32>),
}

pub struct Job {
    pub kind: Kind,
    pub lang: Lang,
    pub file: PathBuf,
    pub workspace: Option<PathBuf>,
    pub s: Settings,
}

pub fn run_job(job: Job, r: Runner) {
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| dispatch(&job, &r)));
    let (ok, code) = match res {
        Ok(v) => v,
        Err(_) => {
            r.say(Level::Fail, "Internal error while running the job.");
            (false, None)
        }
    };
    r.send(Msg::Done(ok, code));
}

fn dispatch(job: &Job, r: &Runner) -> (bool, Option<i32>) {
    match job.kind {
        Kind::Install => {
            let want = toolchain::missing(&job.s);
            if want.is_empty() {
                r.say(Level::Ok, "All toolchains are already installed.");
                return (true, Some(0));
            }
            let ok = toolchain::provision(r, &job.s, &want, false);
            return (ok, if ok { Some(0) } else { None });
        }
        Kind::Update => {
            let all = [toolchain::Want::C, toolchain::Want::Python, toolchain::Want::Rust, toolchain::Want::Git];
            let ok = toolchain::provision(r, &job.s, &all, true);
            return (ok, if ok { Some(0) } else { None });
        }
        Kind::InstallHolyC => {
            let ok = toolchain::install_holyc(r, &job.s);
            return (ok, if ok { Some(0) } else { None });
        }
        _ => {}
    }
    // Make sure the tool for this language exists; install it first if allowed.
    if job.s.auto_toolchains {
        let need = toolchain::needed_for(job.lang, &job.s);
        if !need.is_empty() {
            r.say(Level::Info, "A required tool is missing; setting it up first...");
            if !toolchain::provision(r, &job.s, &need, false) {
                return (false, None);
            }
        }
    }
    // `name.in` / `input.txt` next to the source is fed to the program's stdin
    let with_input;
    let mut r = r;
    if job.kind == Kind::Run && job.s.auto_stdin_file {
        if let Some((p, data)) = find_input(&job.file).and_then(|p| std::fs::read(&p).ok().map(|d| (p, d))) {
            if data.len() <= 64 * 1024 * 1024 {
                r.say(Level::Info, format!("stdin <- {}", p.display()));
                with_input = Runner { input: Some(std::sync::Arc::new(data)), ..r.clone() };
                r = &with_input;
            }
        }
    }
    match job.lang {
        Lang::Rust => rust::run(job, r),
        Lang::C | Lang::Cpp => c::run(job, r),
        Lang::Python => python::run(job, r),
        Lang::HolyC => holyc::run(job, r),
        Lang::Markdown => {
            r.say(Level::Info, "Markdown has nothing to run. F5 toggles the live preview.");
            (true, Some(0))
        }
        Lang::Data => {
            r.say(Level::Info, "Data files have nothing to run. Open the program and press F5: this file is used as its input when it is named <program>.in or input.txt.");
            (true, Some(0))
        }
        Lang::Text => {
            r.say(Level::Err, "Nothing to run: open a .rs, .c, .cpp or .py file.");
            (false, None)
        }
    }
}

/// An input file for the program: `<name>.in`, `input.txt`, `input.in`, `in.txt`, `stdin.txt` beside the source.
fn find_input(file: &std::path::Path) -> Option<PathBuf> {
    let dir = file.parent()?;
    let stem = file.file_stem()?.to_string_lossy().to_string();
    for name in [format!("{stem}.in"), "input.txt".to_string(), "input.in".to_string(), "in.txt".to_string(), "stdin.txt".to_string()] {
        let p = dir.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}
