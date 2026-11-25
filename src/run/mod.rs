//! The one-button run engine: build / check / run for Rust, C and Python, plus toolchain setup.
use crate::settings::Settings;
use crate::syntax::Lang;
use std::path::PathBuf;

mod c;
mod exec;
mod pyenv;
mod python;
mod rust;
pub mod toolchain;
pub mod tools;

pub use exec::{Mode, Runner, Slot, StdinSlot};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Check,
    Build,
    Run,
    /// install whatever toolchain is missing
    Install,
    /// update every toolchain
    Update,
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
            let ok = toolchain::provision(r, &job.s, &[toolchain::Want::C, toolchain::Want::Python, toolchain::Want::Rust], true);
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
    match job.lang {
        Lang::Rust => rust::run(job, r),
        Lang::C => c::run(job, r),
        Lang::Python => python::run(job, r),
        Lang::Text => {
            r.say(Level::Err, "Nothing to run: open a .rs, .c or .py file.");
            (false, None)
        }
    }
}
