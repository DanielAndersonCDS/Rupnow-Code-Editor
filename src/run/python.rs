//! Python: private virtualenv, automatic `pip install` of whatever you import, then run.
use super::exec::{quiet, Mode};
use super::pyenv::{self, missing_from_error, not_on_pypi, pip_name, traceback_diag};
use super::{toolchain, tools, Job, Kind, Level, Msg, Runner};
use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;

const PROBE: &str = "import importlib.util,sys\nfor n in sys.argv[1:]:\n    try:\n        ok = importlib.util.find_spec(n) is not None\n    except Exception:\n        ok = False\n    if not ok:\n        print(n)";
const PIP_BASE: [&str; 6] = ["-m", "pip", "install", "--disable-pip-version-check", "--progress-bar", "off"];

fn run_pip(r: &Runner, vpy: &Path, pkgs: &[String]) -> bool {
    let mut c = Command::new(vpy);
    c.args(PIP_BASE).args(pkgs);
    r.exec(c, Mode::Plain).code == Some(0)
}

/// Install packages; if the batch fails, retry one by one to find the culprit.
fn pip_install(r: &Runner, vpy: &Path, pkgs: &[String]) -> bool {
    if pkgs.is_empty() {
        return true;
    }
    r.say(Level::Info, format!("Installing: {}", pkgs.join(", ")));
    if run_pip(r, vpy, pkgs) {
        return true;
    }
    if pkgs.len() == 1 {
        return false;
    }
    let mut all = true;
    for p in pkgs {
        if r.cancelled() {
            return false;
        }
        if !run_pip(r, vpy, std::slice::from_ref(p)) {
            r.say(Level::Warn, format!("Could not install '{p}'"));
            all = false;
        }
    }
    all
}

fn ensure_pip(r: &Runner, vpy: &Path) -> bool {
    let mut c = Command::new(vpy);
    c.args(["-m", "pip", "--version"]);
    quiet(&mut c);
    if c.output().map(|o| o.status.success()).unwrap_or(false) {
        return true;
    }
    r.say(Level::Info, "Bootstrapping pip...");
    let mut c = Command::new(vpy);
    c.args(["-m", "ensurepip", "--upgrade"]);
    r.exec(c, Mode::Plain).code == Some(0)
}

fn probe_missing(vpy: &Path, mods: &[String], cwd: &Path, pypath: &Option<std::ffi::OsString>) -> Vec<String> {
    if mods.is_empty() {
        return vec![];
    }
    let mut c = Command::new(vpy);
    c.arg("-c").arg(PROBE).args(mods).current_dir(cwd);
    if let Some(pp) = pypath {
        c.env("PYTHONPATH", pp);
    }
    quiet(&mut c);
    match c.output() {
        Ok(o) => String::from_utf8_lossy(&o.stdout).lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect(),
        Err(_) => vec![],
    }
}

fn install_requirements(r: &Runner, vpy: &Path, venv: &Path, dirs: &[PathBuf]) {
    for d in dirs {
        let req = d.join("requirements.txt");
        if !req.is_file() {
            continue;
        }
        let content = std::fs::read_to_string(&req).unwrap_or_default();
        let mut h = std::collections::hash_map::DefaultHasher::new();
        content.hash(&mut h);
        let stamp = format!("{:x}", h.finish());
        let stamp_file = venv.join(".rupnow-requirements");
        if std::fs::read_to_string(&stamp_file).ok().as_deref() == Some(stamp.as_str()) {
            return;
        }
        r.say(Level::Info, "Installing requirements.txt");
        let mut c = Command::new(vpy);
        c.args(PIP_BASE).arg("-r").arg(&req);
        if r.exec(c, Mode::Plain).code == Some(0) {
            let _ = std::fs::write(&stamp_file, &stamp);
        } else {
            r.say(Level::Warn, "requirements.txt could not be fully installed (continuing)");
        }
        return;
    }
}

fn local_module(name: &str, dirs: &[PathBuf]) -> bool {
    dirs.iter().any(|d| d.join(format!("{name}.py")).is_file() || d.join(name).is_dir())
}

fn check(job: &Job, r: &Runner, py: &tools::Py) -> (bool, Option<i32>) {
    let dir = job.file.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
    let code = "import ast,sys\nsrc=open(sys.argv[1],encoding='utf-8').read()\nast.parse(src,sys.argv[1])";
    let mut c = py.command();
    c.arg("-c").arg(code).arg(&job.file).current_dir(&dir);
    let res = r.exec(c, Mode::Plain);
    if res.code != Some(0) {
        if let Some(d) = traceback_diag(&res.stderr, &[dir]) {
            r.send(Msg::Diag(d));
        }
    }
    (res.code == Some(0), res.code)
}

pub fn run(job: &Job, r: &Runner) -> (bool, Option<i32>) {
    let s = &job.s;
    let Some(py) = tools::find_python(&s.py_interpreter) else {
        r.say(Level::Fail, "Python 3 was not found. Use Tools > Install missing toolchains.");
        return (false, None);
    };
    if job.kind == Kind::Check {
        return check(job, r, &py);
    }
    let file = &job.file;
    let script_dir = file.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
    let root = pyenv::project_root(file, job.workspace.as_deref());
    let venv = pyenv::venv_dir(root.as_deref(), s.py_shared_env);
    let vpy = pyenv::venv_python(&venv);
    let cwd = root.clone().unwrap_or_else(|| script_dir.clone());
    let search_dirs = vec![script_dir.clone(), cwd.clone()];
    let pypath = std::env::join_paths(search_dirs.iter()).ok();

    let use_venv = s.py_auto_install || vpy.exists();
    if use_venv && !vpy.exists() {
        let existed = venv.exists();
        for attempt in 0..2 {
            r.say(Level::Info, format!("Creating Python environment at {}", venv.display()));
            if let Some(parent) = venv.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let mut c = py.command();
            c.arg("-m").arg("venv").arg(&venv);
            let res = r.exec(c, Mode::Plain);
            if res.code == Some(0) && vpy.exists() {
                break;
            }
            if !existed {
                let _ = std::fs::remove_dir_all(&venv);
            }
            // Debian/Ubuntu ship venv as a separate package: install it and try once more.
            if attempt == 0 && cfg!(target_os = "linux") && s.auto_toolchains {
                r.say(Level::Info, "venv is not available; installing python3-venv...");
                if toolchain::provision(r, s, &[toolchain::Want::Python], false) {
                    continue;
                }
            }
            r.say(Level::Fail, "Could not create the Python environment. On Debian/Ubuntu: sudo apt install python3-venv");
            return (false, res.code);
        }
    }
    let run_py = if use_venv { tools::Py { prog: vpy.clone(), pre: vec![], version: String::new() } } else { py };

    let mut tried: HashSet<String> = HashSet::new();
    if s.py_auto_install {
        if !ensure_pip(r, &vpy) {
            r.say(Level::Warn, "pip is not available in the environment; skipping automatic installs.");
        } else {
            install_requirements(r, &vpy, &venv, &search_dirs);
            let src = std::fs::read_to_string(file).unwrap_or_default();
            let mods = pyenv::parse_imports(&src);
            let mut pkgs: Vec<String> = Vec::new();
            for m in probe_missing(&vpy, &mods, &cwd, &pypath) {
                if let Some(hint) = not_on_pypi(&m) {
                    r.say(Level::Warn, format!("'{m}': {hint}"));
                    continue;
                }
                tried.insert(m.clone());
                let p = pip_name(&m);
                if !pkgs.contains(&p) {
                    pkgs.push(p);
                }
            }
            if !pkgs.is_empty() && !pip_install(r, &vpy, &pkgs) {
                r.say(Level::Warn, "Some packages failed to install; running anyway.");
            }
        }
    }
    if r.cancelled() {
        return (false, None);
    }

    for _ in 0..6 {
        let mut c = run_py.command();
        c.arg("-u").arg(file).args(tools::split_args(&s.args)).current_dir(&cwd);
        c.env("PYTHONUNBUFFERED", "1").env("PYTHONIOENCODING", "utf-8").env("PYTHONUTF8", "1");
        if let Some(pp) = &pypath {
            c.env("PYTHONPATH", pp);
        }
        let res = r.exec(c, Mode::Interactive);
        if res.code == Some(0) {
            return (true, Some(0));
        }
        // A missing import we did not predict (e.g. imported dynamically): install it and retry.
        if s.py_auto_install && use_venv && !r.cancelled() {
            if let Some(m) = missing_from_error(&res.stderr) {
                if !tried.contains(&m) && !local_module(&m, &search_dirs) {
                    tried.insert(m.clone());
                    if let Some(hint) = not_on_pypi(&m) {
                        r.say(Level::Warn, format!("'{m}': {hint}"));
                    } else {
                        r.say(Level::Info, format!("Missing module '{m}': installing it and running again."));
                        if pip_install(r, &vpy, &[pip_name(&m)]) {
                            continue;
                        }
                    }
                }
            }
        }
        if let Some(d) = traceback_diag(&res.stderr, &search_dirs) {
            r.send(Msg::Diag(d));
        }
        return (false, res.code);
    }
    (false, None)
}
