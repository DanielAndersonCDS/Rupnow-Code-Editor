//! One open file (a tab).
use crate::syntax::Lang;
use eframe::egui;
use std::path::PathBuf;

pub struct Doc {
    pub id: u64,
    pub path: Option<PathBuf>,
    /// Temp copy written when an unsaved doc is run (so diagnostics can point back to it).
    pub scratch: Option<PathBuf>,
    pub text: String,
    pub dirty: bool,
    pub crlf: bool,
    pub lang: Lang,
    /// cursor (line, column), 1-based
    pub cur: (usize, usize),
    pub untitled: usize,
    /// pending snippet tab stops: (characters after the stop, length)
    pub stops: Vec<(usize, usize)>,
}

const RUST_T: &str = "// Press F5. Rupnow compiles with rustc (or cargo, inside a Cargo project) and runs it.\n\nfn main() {\n    let name = \"Rupnow\";\n    println!(\"Hello from {name}!\");\n}\n";
const C_T: &str = "// Press F5. Rupnow compiles with gcc and runs it. (-lm is added for you.)\n#include <stdio.h>\n#include <math.h>\n\nint main(void) {\n    printf(\"Hello from Rupnow!\\n\");\n    printf(\"sqrt(2) = %f\\n\", sqrt(2.0));\n    return 0;\n}\n";
const PY_T: &str = "# Press F5. Rupnow makes a .venv and pip-installs whatever you import.\nfrom rich import print  # not in the standard library: installed automatically\n\nprint(\"[bold magenta]Hello from Rupnow![/]\")\n";

impl Doc {
    pub fn new_untitled(id: u64, n: usize, lang: Lang) -> Doc {
        let text = match lang {
            Lang::Rust => RUST_T,
            Lang::C => C_T,
            Lang::Python => PY_T,
            Lang::Text => "",
        };
        Doc { id, path: None, scratch: None, text: text.to_string(), dirty: false, crlf: false, lang, cur: (1, 1), untitled: n, stops: Vec::new() }
    }

    pub fn open(id: u64, path: PathBuf) -> Result<Doc, String> {
        let meta = std::fs::metadata(&path).map_err(|e| e.to_string())?;
        if meta.len() > 8 * 1024 * 1024 {
            return Err("file is larger than 8 MB".into());
        }
        let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
        let raw = String::from_utf8(bytes).map_err(|_| "not a UTF-8 text file".to_string())?;
        let crlf = raw.contains("\r\n");
        let text = if crlf { raw.replace("\r\n", "\n") } else { raw };
        let lang = Lang::from_path(&path);
        Ok(Doc { id, path: Some(path), scratch: None, text, dirty: false, crlf, lang, cur: (1, 1), untitled: 0, stops: Vec::new() })
    }

    /// File name, or `untitled_N.ext` (underscore so rustc accepts it as a crate name).
    pub fn title(&self) -> String {
        match &self.path {
            Some(p) => p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "file".into()),
            None => format!("untitled_{}.{}", self.untitled, self.lang.ext()),
        }
    }

    pub fn is_cargo_toml(&self) -> bool {
        self.path.as_ref().and_then(|p| p.file_name()).map(|n| n == "Cargo.toml").unwrap_or(false)
    }

    pub fn editor_id(&self) -> egui::Id {
        egui::Id::new(("rupnow_editor", self.id))
    }
}
