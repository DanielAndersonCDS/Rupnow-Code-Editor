//! HolyC via the holyc-lang compiler (`hcc`).
use super::exec::Mode;
use super::{tools, Job, Kind, Level, Runner};
use crate::settings;
use std::path::PathBuf;
use std::process::Command;

pub fn run(job: &Job, r: &Runner) -> (bool, Option<i32>) {
    let s = &job.s;
    let Some(hcc) = tools::find_holyc(&s.holyc_compiler) else {
        r.say(Level::Fail, "The HolyC compiler (hcc) was not found.");
        r.say(Level::Info, "Install it with Tools > Install HolyC compiler (experimental), or build https://github.com/Jamesbarford/holyc-lang and set its path in Customize > HolyC.");
        return (false, None);
    };
    let out_dir = settings::temp_dir().join("out");
    let _ = std::fs::create_dir_all(&out_dir);
    let stem = job.file.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_else(|| "out".into());
    let name = if cfg!(windows) { format!("{stem}.exe") } else { stem };
    let exe = if job.kind == Kind::Run { out_dir.join(&name) } else { job.file.with_file_name(&name) };
    let dir = job.file.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
    let mut c = Command::new(&hcc);
    c.args(tools::split_args(&s.holyc_flags)).arg("-o").arg(&exe).arg(&job.file).current_dir(&dir);
    let res = r.exec(c, Mode::Plain);
    if res.code != Some(0) {
        return (false, res.code);
    }
    match job.kind {
        Kind::Check => return (true, Some(0)),
        Kind::Build => {
            r.say(Level::Ok, format!("Built {}", exe.display()));
            return (true, Some(0));
        }
        _ => {}
    }
    let mut c = Command::new(&exe);
    c.args(tools::split_args(&s.args)).current_dir(&dir);
    let run = r.exec(c, Mode::Interactive);
    (run.code == Some(0), run.code)
}
