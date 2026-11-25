//! Rust: `cargo` inside a Cargo project, plain `rustc` for a single file.
use super::exec::{Exec, Mode};
use super::{tools, Job, Kind, Level, Runner};
use crate::settings;
use std::path::{Path, PathBuf};
use std::process::Command;

fn cargo_root(file: &Path) -> Option<PathBuf> {
    let start = if file.file_name().map(|n| n == "Cargo.toml").unwrap_or(false) { file.parent()? } else { file.parent()? };
    start.ancestors().find(|d| d.join("Cargo.toml").is_file()).map(|d| d.to_path_buf())
}

/// `src/bin/foo.rs` -> Some("foo")
fn bin_target(file: &Path, root: &Path) -> Option<String> {
    let rel = file.strip_prefix(root).ok()?;
    let parts: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect();
    if parts.len() == 3 && parts[0] == "src" && parts[1] == "bin" && parts[2].ends_with(".rs") {
        return Some(parts[2].trim_end_matches(".rs").to_string());
    }
    None
}

fn pick_exe(res: &Exec, file: &Path) -> Option<String> {
    res.exes.iter().find(|(src, _)| Path::new(src) == file).or_else(|| res.exes.last()).map(|(_, e)| e.clone())
}

pub fn run(job: &Job, r: &Runner) -> (bool, Option<i32>) {
    let s = &job.s;
    let project = cargo_root(&job.file);
    let tmp = settings::temp_dir().join("out");
    let _ = std::fs::create_dir_all(&tmp);
    let stem = job.file.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_else(|| "out".into());
    let exe_name = if cfg!(windows) { format!("{stem}.exe") } else { stem.clone() };
    // Windows' GNU toolchain links through gcc, which may not be on PATH yet.
    let gcc_dir = if cfg!(windows) { tools::find_c(&s.c_compiler).and_then(|c| c.bin_dir) } else { None };

    let mut built: Option<String> = None;
    let res = if let Some(proj) = &project {
        let mut c = Command::new(tools::rust_tool("cargo", &s.cargo));
        c.current_dir(proj).arg(if job.kind == Kind::Check { "check" } else { "build" }).arg("--message-format=json");
        if s.release {
            c.arg("--release");
        }
        if let Some(b) = bin_target(&job.file, proj) {
            c.arg("--bin").arg(b);
        }
        if let Some(d) = &gcc_dir {
            c.env("PATH", tools::path_with(d));
        }
        r.exec(c, Mode::CargoJson)
    } else {
        let out_exe = if job.kind == Kind::Build { job.file.with_file_name(&exe_name) } else { tmp.join(&exe_name) };
        let mut c = Command::new(tools::rust_tool("rustc", &s.rustc));
        c.arg("--edition").arg(&s.edition).arg("--error-format=json").arg("--color=never");
        if job.kind == Kind::Check {
            c.arg("--emit=metadata").arg("-o").arg(tmp.join(format!("{stem}.rmeta")));
        } else {
            c.arg("-o").arg(&out_exe);
        }
        if s.release {
            c.args(["-C", "opt-level=3"]);
        }
        c.args(tools::split_args(&s.rust_flags)).arg(&job.file);
        if let Some(d) = &gcc_dir {
            c.env("PATH", tools::path_with(d));
        }
        built = Some(out_exe.to_string_lossy().to_string());
        r.exec(c, Mode::RustcJson)
    };

    if res.spawn_failed {
        r.say(Level::Info, "Rust is not installed. Use Tools > Install missing toolchains, or visit https://rustup.rs");
    }
    if res.code != Some(0) {
        return (false, res.code);
    }
    let exe = match (&built, pick_exe(&res, &job.file)) {
        (Some(b), _) => Some(b.clone()),
        (None, e) => e,
    };
    match job.kind {
        Kind::Check => return (true, Some(0)),
        Kind::Build => {
            if let Some(e) = &exe {
                r.say(Level::Ok, format!("Built {e}"));
            }
            return (true, Some(0));
        }
        _ => {}
    }
    let Some(bin) = exe else {
        r.say(Level::Err, "No executable was produced (is this a library crate?)");
        return (false, None);
    };
    let dir = project.clone().or_else(|| job.file.parent().map(|p| p.to_path_buf())).unwrap_or_else(|| PathBuf::from("."));
    let mut c = Command::new(&bin);
    c.args(tools::split_args(&s.args)).current_dir(dir);
    let run = r.exec(c, Mode::Interactive);
    (run.code == Some(0), run.code)
}
