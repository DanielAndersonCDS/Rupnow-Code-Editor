//! C: compile with gcc/clang, then run.
use super::exec::Mode;
use super::{tools, Diag, Job, Kind, Level, Runner};
use crate::settings;
use crate::syntax::Lang;
use std::path::PathBuf;
use std::process::Command;

/// `path:line:col: error: msg` -> (path, line, col). Handles Windows `C:\x.c:3:5`.
fn split_loc(head: &str) -> Option<(String, usize, usize)> {
    let (rest, last) = head.rsplit_once(':')?;
    let last_n: usize = last.parse().ok()?;
    if let Some((rest2, mid)) = rest.rsplit_once(':') {
        if let Ok(mid_n) = mid.parse::<usize>() {
            return Some((rest2.to_string(), mid_n, last_n));
        }
    }
    Some((rest.to_string(), last_n, 1))
}

pub fn parse_gcc_line(line: &str) -> Option<Diag> {
    for (marker, level) in [(": fatal error: ", "error"), (": error: ", "error"), (": warning: ", "warning"), (": note: ", "note")] {
        if let Some(pos) = line.find(marker) {
            let (file, ln, col) = split_loc(&line[..pos])?;
            return Some(Diag { level: level.to_string(), msg: line[pos + marker.len()..].to_string(), file, line: ln, col });
        }
    }
    None
}

/// Colour + problem entry for one line of compiler output.
pub fn classify_gcc(line: &str, last: Level) -> (Level, Option<Diag>) {
    if let Some(d) = parse_gcc_line(line) {
        let lvl = match d.level.as_str() {
            "error" => Level::Err,
            "warning" => Level::Warn,
            _ => Level::Note,
        };
        let keep = d.level == "error" || d.level == "warning";
        return (lvl, if keep { Some(d) } else { None });
    }
    let t = line.trim_start();
    if line.starts_with(' ') || line.starts_with('\t') || t.starts_with('^') || t.starts_with('|') {
        return (last, None);
    }
    if line.contains("undefined reference") || line.contains("ld returned") {
        return (Level::Err, None);
    }
    (Level::Info, None)
}

fn unbuf_header() -> Option<PathBuf> {
    let p = settings::temp_dir().join("rupnow_unbuf.h");
    let body = "#include <stdio.h>\n__attribute__((constructor)) static void rupnow_unbuf(void) { setvbuf(stdout, NULL, _IONBF, 0); setvbuf(stderr, NULL, _IONBF, 0); }\n";
    std::fs::create_dir_all(p.parent()?).ok()?;
    std::fs::write(&p, body).ok()?;
    Some(p)
}

pub fn run(job: &Job, r: &Runner) -> (bool, Option<i32>) {
    let s = &job.s;
    let cpp = job.lang == Lang::Cpp;
    if matches!(job.file.extension().and_then(|e| e.to_str()), Some("h") | Some("hpp") | Some("hh") | Some("hxx")) {
        r.say(Level::Err, "A header can't be compiled on its own: open a source file (.c / .cpp).");
        return (false, None);
    }
    let Some(cc) = tools::find_cc(if cpp { &s.cpp_compiler } else { &s.c_compiler }, cpp) else {
        r.say(Level::Fail, if cpp { "No C++ compiler (g++) found. Use Tools > Install missing toolchains." } else { "No C compiler found. Use Tools > Install missing toolchains." });
        r.say(Level::Info, "Linux: sudo apt install build-essential   Windows: install MinGW-w64/Dev-C++ or set the path in Customize > C");
        return (false, None);
    };
    let out_dir = settings::temp_dir().join("out");
    let _ = std::fs::create_dir_all(&out_dir);
    let stem = job.file.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_else(|| "out".into());
    let exe_name = if cfg!(windows) { format!("{stem}.exe") } else { stem };
    let exe = if job.kind == Kind::Run { out_dir.join(&exe_name) } else { job.file.with_file_name(&exe_name) };
    let dir = job.file.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
    let file_name = job.file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();

    let mut args: Vec<String> = vec![format!("-std={}", if cpp { &s.cpp_std } else { &s.c_std }), "-Wall".into(), "-Wextra".into(), "-fdiagnostics-color=never".into()];
    if s.c_debug {
        args.push("-g".into());
    }
    args.push(format!("-O{}", s.c_opt.min(3)));
    args.extend(tools::split_args(&s.c_flags));
    if job.kind == Kind::Run && s.c_unbuffered {
        // makes prompts without a trailing newline show up immediately in the console
        if let Some(h) = unbuf_header() {
            args.push("-include".into());
            args.push(h.to_string_lossy().to_string());
        }
    }
    if job.kind == Kind::Check {
        args.push("-fsyntax-only".into());
    } else {
        args.push("-o".into());
        args.push(exe.to_string_lossy().to_string());
    }
    args.push(file_name);
    if job.kind != Kind::Check {
        args.push("-lm".into()); // Linux needs this for math.h; harmless elsewhere
        let uses_threads = std::fs::read_to_string(&job.file).map(|t| t.contains("pthread.h")).unwrap_or(false);
        if uses_threads && !cfg!(windows) {
            args.push("-pthread".into());
        }
        if cfg!(windows) {
            args.push("-static-libgcc".into());
            if cpp {
                args.push("-static-libstdc++".into());
            }
        }
    }

    let mut c = Command::new(&cc.exe);
    c.args(&args).current_dir(&dir);
    if let Some(b) = &cc.bin_dir {
        c.env("PATH", tools::path_with(b));
    }
    let res = r.exec(c, Mode::Gcc);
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
    if let Some(b) = &cc.bin_dir {
        c.env("PATH", tools::path_with(b));
    }
    let run = r.exec(c, Mode::Interactive);
    (run.code == Some(0), run.code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gcc_lines() {
        let d = parse_gcc_line("main.c:3:5: error: expected ';' before 'return'").unwrap();
        assert_eq!((d.file.as_str(), d.line, d.col, d.level.as_str()), ("main.c", 3, 5, "error"));
        let d = parse_gcc_line(r"C:\src\a.c:10:1: warning: unused variable 'x'").unwrap();
        assert_eq!((d.file.as_str(), d.line), (r"C:\src\a.c", 10));
        assert!(parse_gcc_line("main.c: In function 'main':").is_none());
    }
}
