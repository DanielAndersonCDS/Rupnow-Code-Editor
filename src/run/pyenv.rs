//! Python environment helpers (pure logic): import scanning, import-name -> PyPI-name mapping,
//! where the virtualenv lives, and reading error output.
use super::Diag;
use std::path::{Path, PathBuf};

/// Track whether a line starts inside a triple-quoted string.
fn update_triple(line: &str, state: &mut Option<&'static str>) {
    let mut rest = line;
    loop {
        match *state {
            Some(q) => match rest.find(q) {
                Some(p) => {
                    *state = None;
                    rest = &rest[p + 3..];
                }
                None => break,
            },
            None => {
                let a = rest.find("\"\"\"");
                let b = rest.find("'''");
                let (p, q) = match (a, b) {
                    (Some(x), Some(y)) => {
                        if x < y {
                            (x, "\"\"\"")
                        } else {
                            (y, "'''")
                        }
                    }
                    (Some(x), None) => (x, "\"\"\""),
                    (None, Some(y)) => (y, "'''"),
                    (None, None) => break,
                };
                *state = Some(q);
                rest = &rest[p + 3..];
            }
        }
    }
}

fn valid_name(n: &str) -> bool {
    !n.is_empty() && n.chars().all(|c| c.is_alphanumeric() || c == '_')
}

/// Top-level module names imported by a Python source, in order of first appearance.
pub fn parse_imports(src: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut triple: Option<&'static str> = None;
    let mut add = |name: &str, out: &mut Vec<String>| {
        let top = name.split('.').next().unwrap_or("");
        if valid_name(top) && !out.iter().any(|x| x == top) {
            out.push(top.to_string());
        }
    };
    for raw in src.lines() {
        let inside = triple.is_some();
        update_triple(raw, &mut triple);
        if inside {
            continue;
        }
        let code = raw.split('#').next().unwrap_or("");
        for stmt in code.split(';') {
            let t = stmt.trim_start();
            if let Some(rest) = t.strip_prefix("import ") {
                for item in rest.split(',') {
                    if let Some(first) = item.split_whitespace().next() {
                        add(first, &mut out);
                    }
                }
            } else if let Some(rest) = t.strip_prefix("from ") {
                if rest.contains(" import ") || rest.trim_end().ends_with(" import") {
                    if let Some(m) = rest.split_whitespace().next() {
                        if !m.starts_with('.') {
                            add(m, &mut out);
                        }
                    }
                }
            }
        }
    }
    out
}

/// PyPI distribution name for an import name (they often differ).
pub fn pip_name(module: &str) -> String {
    let n = match module {
        "cv2" => "opencv-python",
        "PIL" => "Pillow",
        "sklearn" => "scikit-learn",
        "skimage" => "scikit-image",
        "yaml" => "PyYAML",
        "bs4" => "beautifulsoup4",
        "dateutil" => "python-dateutil",
        "dotenv" => "python-dotenv",
        "serial" => "pyserial",
        "usb" => "pyusb",
        "Crypto" => "pycryptodome",
        "OpenSSL" => "pyOpenSSL",
        "jwt" => "PyJWT",
        "git" => "GitPython",
        "magic" => "python-magic",
        "docx" => "python-docx",
        "pptx" => "python-pptx",
        "fitz" => "PyMuPDF",
        "attr" => "attrs",
        "MySQLdb" => "mysqlclient",
        "psycopg2" => "psycopg2-binary",
        "wx" => "wxPython",
        "cairo" => "pycairo",
        "zmq" => "pyzmq",
        "Xlib" => "python-xlib",
        "mpl_toolkits" => "matplotlib",
        "pkg_resources" => "setuptools",
        "speech_recognition" => "SpeechRecognition",
        "telegram" => "python-telegram-bot",
        "slugify" => "python-slugify",
        "ruamel" => "ruamel.yaml",
        "Bio" => "biopython",
        "pyaudio" => "PyAudio",
        "jose" => "python-jose",
        "socks" => "PySocks",
        "nacl" => "PyNaCl",
        "OpenGL" => "PyOpenGL",
        "win32api" | "win32con" | "win32gui" | "win32com" | "win32file" | "pythoncom" | "pywintypes" => "pywin32",
        "curses" if cfg!(windows) => "windows-curses",
        other => other,
    };
    n.to_string()
}

/// Modules that must not be pip-installed; the hint explains what to do instead.
pub fn not_on_pypi(module: &str) -> Option<&'static str> {
    match module {
        "tkinter" | "_tkinter" => Some("tkinter ships with Python. On Debian/Ubuntu: sudo apt install python3-tk"),
        "gi" => Some("PyGObject needs system packages. On Debian/Ubuntu: sudo apt install python3-gi"),
        "apt_pkg" | "apt" | "dbus" => Some("this module comes from a system package, not from pip"),
        _ => None,
    }
}

/// `ModuleNotFoundError: No module named 'x.y'` -> "x"
pub fn missing_from_error(err: &str) -> Option<String> {
    let key = "No module named ";
    let pos = err.rfind(key)?;
    let rest = err[pos + key.len()..].trim_start_matches(|c: char| c == '\'' || c == '"');
    let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '.').collect();
    let top = name.split('.').next().unwrap_or("").to_string();
    if top.is_empty() {
        None
    } else {
        Some(top)
    }
}

/// Last traceback frame that lives inside one of `roots` -> a clickable problem.
pub fn traceback_diag(err: &str, roots: &[PathBuf]) -> Option<Diag> {
    let mut found: Option<(String, usize)> = None;
    for line in err.lines() {
        let Some(rest) = line.trim_start().strip_prefix("File \"") else { continue };
        let Some(q) = rest.find('"') else { continue };
        let file = &rest[..q];
        let Some(num) = rest[q + 1..].strip_prefix(", line ") else { continue };
        let digits: String = num.chars().take_while(|c| c.is_ascii_digit()).collect();
        let Ok(n) = digits.parse::<usize>() else { continue };
        let p = Path::new(file);
        if file.starts_with('<') || file.contains("site-packages") || !roots.iter().any(|r| p.starts_with(r)) {
            continue;
        }
        found = Some((file.to_string(), n));
    }
    let (file, line) = found?;
    let msg = err.lines().rev().map(|l| l.trim()).find(|l| !l.is_empty()).unwrap_or("error").to_string();
    Some(Diag { level: "error".into(), msg, file, line, col: 1 })
}

pub fn venv_python(venv: &Path) -> PathBuf {
    if cfg!(windows) {
        venv.join("Scripts").join("python.exe")
    } else {
        venv.join("bin").join("python")
    }
}

const MARKERS: &[&str] = &[".venv", "venv", "requirements.txt", "pyproject.toml", "setup.py", "Pipfile", ".git"];

/// Nearest folder above `file` that looks like a project (never the home folder itself).
pub fn project_root(file: &Path, workspace: Option<&Path>) -> Option<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from);
    let mut dir = file.parent()?.to_path_buf();
    loop {
        if home.as_ref() == Some(&dir) {
            break;
        }
        if MARKERS.iter().any(|m| dir.join(m).exists()) {
            return Some(dir);
        }
        if workspace == Some(dir.as_path()) {
            return Some(dir);
        }
        if !dir.pop() {
            break;
        }
    }
    None
}

pub fn venv_dir(root: Option<&Path>, shared: bool) -> PathBuf {
    match root {
        Some(r) if !shared => {
            let dot = r.join(".venv");
            let plain = r.join("venv");
            if !dot.exists() && venv_python(&plain).exists() {
                plain
            } else {
                dot
            }
        }
        _ => crate::settings::data_dir().join("pyenv"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports() {
        let src = "import os, sys\nimport numpy as np\nfrom PIL import Image\nfrom . import local\nfrom .x import y\n\"\"\"\nimport fake\n\"\"\"\ndef f():\n    import requests.adapters  # c\nx = 1; import yaml\n";
        assert_eq!(parse_imports(src), vec!["os", "sys", "numpy", "PIL", "requests", "yaml"]);
    }

    #[test]
    fn names() {
        assert_eq!(pip_name("cv2"), "opencv-python");
        assert_eq!(pip_name("numpy"), "numpy");
        assert!(not_on_pypi("tkinter").is_some());
    }

    #[test]
    fn errors() {
        assert_eq!(missing_from_error("ModuleNotFoundError: No module named 'foo.bar'").as_deref(), Some("foo"));
        let tb = "Traceback (most recent call last):\n  File \"/p/a.py\", line 7, in <module>\n    1/0\nZeroDivisionError: division by zero\n";
        let d = traceback_diag(tb, &[PathBuf::from("/p")]).unwrap();
        assert_eq!((d.file.as_str(), d.line), ("/p/a.py", 7));
        assert_eq!(d.msg, "ZeroDivisionError: division by zero");
    }
}
