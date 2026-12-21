//! One open file (a tab).
use crate::notebook::Notebook;
use crate::syntax::Lang;
use crate::vim::Vim;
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
    /// Set for Jupyter notebooks: `text` is the editable view, this is the JSON model.
    pub notebook: Option<Notebook>,
    /// cursor (line, column), 1-based
    pub cur: (usize, usize),
    pub untitled: usize,
    /// pending snippet tab stops: (characters after the stop, length)
    pub stops: Vec<(usize, usize)>,
    /// Vim state for this tab
    pub vim: Vim,
    /// last scroll offset of the editor, and a pending auto-scroll (drag-selecting past the edge)
    pub scroll: (f32, f32),
    pub auto: (f32, f32),
}

const RUST_T: &str = "// Press F5. Rupnow compiles with rustc (or cargo, inside a Cargo project) and runs it.\n\nfn main() {\n    let name = \"Rupnow\";\n    println!(\"Hello from {name}!\");\n}\n";
const C_T: &str = "// Press F5. Rupnow compiles with gcc and runs it. (-lm is added for you.)\n#include <stdio.h>\n#include <math.h>\n\nint main(void) {\n    printf(\"Hello from Rupnow!\\n\");\n    printf(\"sqrt(2) = %f\\n\", sqrt(2.0));\n    return 0;\n}\n";
const CPP_T: &str = "// Press F5. Rupnow compiles with g++ and runs it.\n#include <iostream>\n#include <vector>\n\nint main() {\n    std::vector<int> v{1, 2, 3};\n    int sum = 0;\n    for (int x : v) sum += x;\n    std::cout << \"Hello from Rupnow! sum = \" << sum << '\\n';\n    return 0;\n}\n";
const MD_T: &str = "# Notes\n\nPress **F5** to toggle the live preview on the right.\n\n- [x] headings, lists and quotes\n- [ ] `inline code`, *italics* and [links](https://example.com)\n\n> Right-click the editor to change the colors.\n\n```c\nint main(void) { return 0; }\n```\n";
const HOLYC_T: &str = "// Press F5. Needs the HolyC compiler (hcc): Tools > Install HolyC compiler.\nU0 Main()\n{\n  \"Hello from HolyC!\\n\";\n}\nMain;\n";
const PY_T: &str = "# Press F5. Rupnow makes a .venv and pip-installs whatever you import.\nfrom rich import print  # not in the standard library: installed automatically\n\nprint(\"[bold magenta]Hello from Rupnow![/]\")\n";

impl Doc {
    pub fn new_untitled(id: u64, n: usize, lang: Lang) -> Doc {
        let text = match lang {
            Lang::Rust => RUST_T,
            Lang::C => C_T,
            Lang::Python => PY_T,
            Lang::Cpp => CPP_T,
            Lang::Markdown => MD_T,
            Lang::HolyC => HOLYC_T,
            Lang::Data => "",
            Lang::Text => "",
        };
        Doc { id, path: None, scratch: None, text: text.to_string(), dirty: false, crlf: false, lang, notebook: None, cur: (1, 1), untitled: n, stops: Vec::new(), vim: Vim::default(), scroll: (0.0, 0.0), auto: (0.0, 0.0) }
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
        let mut doc = Doc { id, path: Some(path.clone()), scratch: None, text, dirty: false, crlf, lang, notebook: None, cur: (1, 1), untitled: 0, stops: Vec::new(), vim: Vim::default(), scroll: (0.0, 0.0), auto: (0.0, 0.0) };
        if path.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("ipynb")).unwrap_or(false) {
            let nb = Notebook::parse(&doc.text).map_err(|e| format!("{}: {e}", path.display()))?;
            doc.text = nb.to_text();
            doc.lang = Lang::Python; // the view is valid Python (markdown cells are comments)
            doc.notebook = Some(nb);
        }
        Ok(doc)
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
