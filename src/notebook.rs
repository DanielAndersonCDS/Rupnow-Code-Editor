//! Jupyter notebooks (.ipynb): open as an editable text view (percent format, so the
//! editor can highlight and run it as Python), and save back to JSON while keeping the
//! outputs and metadata of cells whose source did not change.
use serde_json::{json, Map, Value};

#[derive(Clone, Debug)]
pub struct Notebook {
    raw: Value,
    /// The file as it was read, so an untouched notebook is saved byte-for-byte.
    raw_json: String,
    cells: Vec<Cell>,
    outputs: Vec<Vec<Output>>,
}

/// A saved output of a code cell (read-only in the editor).
#[derive(Clone, Debug, PartialEq)]
pub enum Output {
    /// stdout / stderr text.
    Stream { name: String, text: String },
    /// execute_result / display_data text.
    Text(String),
    Html(String),
    Error(String),
    /// An image output: MIME type and base64 payload.
    Image { mime: String, data: String },
}

/// One notebook cell as shown in the editor: `kind` is code / markdown / raw.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub kind: String,
    /// Source with \n line endings and no trailing newline (for comparisons).
    pub source: String,
}

fn norm(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n").trim_end_matches('\n').to_string()
}

fn source_string(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_str()).collect(),
        _ => String::new(),
    }
}

fn outputs_of(cell: &Value) -> Vec<Output> {
    let mut out = Vec::new();
    let Some(arr) = cell.get("outputs").and_then(|o| o.as_array()) else { return out };
    for o in arr {
        match o.get("output_type").and_then(|t| t.as_str()).unwrap_or("") {
            "stream" => out.push(Output::Stream {
                name: o.get("name").and_then(|n| n.as_str()).unwrap_or("stdout").to_string(),
                text: source_string(o.get("text")),
            }),
            "error" => {
                let tb = strip_ansi(&source_string(o.get("traceback")));
                let text = if tb.trim().is_empty() {
                    format!(
                        "{}: {}",
                        o.get("ename").and_then(|x| x.as_str()).unwrap_or("Error"),
                        o.get("evalue").and_then(|x| x.as_str()).unwrap_or("")
                    )
                } else {
                    tb
                };
                out.push(Output::Error(text));
            }
            "execute_result" | "display_data" => {
                let Some(data) = o.get("data") else { continue };
                if let Some(t) = data.get("text/plain") {
                    out.push(Output::Text(source_string(Some(t))));
                } else if let Some(t) = data.get("text/markdown") {
                    out.push(Output::Text(source_string(Some(t))));
                } else if let Some(t) = data.get("text/html") {
                    out.push(Output::Html(source_string(Some(t))));
                } else {
                    for mime in ["image/png", "image/jpeg", "image/svg+xml"] {
                        if let Some(img) = data.get(mime) {
                            out.push(Output::Image { mime: mime.to_string(), data: source_string(Some(img)) });
                            break;
                        }
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\u{1b}' {
            for x in it.by_ref() {
                if x.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn marker(line: &str) -> Option<&'static str> {
    match line.trim_end() {
        "# %%" | "# %% [code]" => Some("code"),
        "# %% [markdown]" => Some("markdown"),
        "# %% [raw]" => Some("raw"),
        _ => None,
    }
}

impl Notebook {
    /// Parse a .ipynb (nbformat 4) file.
    pub fn parse(json: &str) -> Result<Notebook, String> {
        let raw: Value = serde_json::from_str(json).map_err(|e| format!("invalid notebook JSON: {e}"))?;
        if !raw.is_object() {
            return Err("not a Jupyter notebook".to_string());
        }
        let arr = raw.get("cells").and_then(|c| c.as_array()).ok_or_else(|| "not a Jupyter notebook (no cells; nbformat 4 is needed)".to_string())?;
        let mut cells = Vec::new();
        let mut outputs = Vec::new();
        for c in arr {
            let kind = c.get("cell_type").and_then(|k| k.as_str()).unwrap_or("code").to_string();
            let source = norm(&source_string(c.get("source")));
            cells.push(Cell { kind, source });
            outputs.push(outputs_of(c));
        }
        Ok(Notebook { raw, raw_json: json.to_string(), cells, outputs })
    }

    /// Saved outputs of the cell that still has this type and source (empty if edited).
    pub fn outputs_for(&self, kind: &str, source: &str) -> &[Output] {
        let src = norm(source);
        self.cells.iter().position(|c| c.kind == kind && c.source == src).and_then(|i| self.outputs.get(i)).map(|v| v.as_slice()).unwrap_or(&[])
    }

    /// Outputs of the cell with this type and source (empty if it was edited).
    pub fn outputs_matching(&self, kind: &str, source: &str) -> &[Output] {
        self.cells.iter().position(|c| c.kind == kind && c.source == source).and_then(|i| self.outputs.get(i)).map(|v| v.as_slice()).unwrap_or(&[])
    }

    pub fn cell_count(&self) -> usize {
        self.cells.len()
    }

    /// The JSON exactly as it was read (used when nothing changed).
    pub fn raw_json(&self) -> &str {
        &self.raw_json
    }

    /// The editable text view: `# %% [markdown]` / `# %% [code]` cells.
    pub fn to_text(&self) -> String {
        render_text(&self.cells)
    }
}

/// Cells of the text view, for the cell-based notebook UI.
pub fn cells(text: &str) -> Vec<Cell> {
    parse_text(text)
}

/// The text view for a list of cells (the inverse of [`cells`]).
pub fn render_text(cells: &[Cell]) -> String {
    let mut out = String::new();
    for c in cells {
        let tag = match c.kind.as_str() {
            "markdown" => "markdown",
            "raw" => "raw",
            _ => "code",
        };
        out.push_str(&format!("# %% [{tag}]\n"));
        if tag == "code" {
            out.push_str(&c.source);
            out.push('\n');
        } else {
            for l in c.source.split('\n') {
                if l.is_empty() {
                    out.push_str("#\n");
                } else {
                    out.push_str("# ");
                    out.push_str(l);
                    out.push('\n');
                }
            }
        }
    }
    out
}

fn finish(kind: &str, lines: Vec<String>) -> Cell {
    let source = if kind == "code" {
        lines.join("\n")
    } else {
        lines
            .iter()
            .map(|l| {
                if l == "#" {
                    ""
                } else if let Some(r) = l.strip_prefix("# ") {
                    r
                } else if let Some(r) = l.strip_prefix('#') {
                    r
                } else {
                    l.as_str()
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    Cell { kind: kind.to_string(), source: norm(&source) }
}

/// Split the text view into cells. Text before the first marker is a code cell.
fn parse_text(text: &str) -> Vec<Cell> {
    let mut out = Vec::new();
    let mut cur: Option<(&'static str, Vec<String>)> = None;
    for line in text.lines() {
        if let Some(kind) = marker(line) {
            if let Some((k, lines)) = cur.take() {
                out.push(finish(k, lines));
            }
            cur = Some((kind, Vec::new()));
        } else if let Some((_, lines)) = cur.as_mut() {
            lines.push(line.to_string());
        } else {
            cur = Some(("code", vec![line.to_string()]));
        }
    }
    if let Some((k, lines)) = cur {
        out.push(finish(k, lines));
    }
    out
}

fn source_json(s: &str) -> Value {
    if s.is_empty() {
        return json!([]);
    }
    let mut lines: Vec<String> = s.split('\n').map(|l| format!("{l}\n")).collect();
    if let Some(last) = lines.last_mut() {
        last.pop();
    }
    json!(lines)
}

/// Turn the edited text back into .ipynb JSON. Cells whose type and source still match
/// an original cell keep their outputs, execution count and metadata (even if moved).
pub fn to_ipynb(text: &str, nb: &Notebook) -> String {
    let parsed = parse_text(text);
    let original = nb.raw.get("cells").and_then(|c| c.as_array());
    let mut used = vec![false; nb.cells.len()];
    let mut cells: Vec<Value> = Vec::new();
    for (i, c) in parsed.iter().enumerate() {
        let keep = (0..nb.cells.len()).find(|&j| !used[j] && nb.cells[j].kind == c.kind && nb.cells[j].source == c.source).and_then(|j| {
            used[j] = true;
            original.and_then(|a| a.get(j)).cloned()
        });
        if let Some(orig) = keep {
            cells.push(orig);
        } else {
            let mut o = Map::new();
            o.insert("cell_type".to_string(), json!(c.kind));
            o.insert("metadata".to_string(), json!({}));
            o.insert("source".to_string(), source_json(&c.source));
            o.insert("id".to_string(), json!(format!("rupnow-{i}")));
            if c.kind == "code" {
                o.insert("execution_count".to_string(), Value::Null);
                o.insert("outputs".to_string(), json!([]));
            }
            cells.push(Value::Object(o));
        }
    }
    let mut raw = nb.raw.clone();
    if let Some(o) = raw.as_object_mut() {
        o.insert("cells".to_string(), Value::Array(cells));
    }
    let mut s = serde_json::to_string_pretty(&raw).unwrap_or_else(|_| "{}".to_string());
    s.push('\n');
    s
}

/// Make a fresh notebook out of plain/percent-format Python text.
pub fn wrap_text(text: &str) -> String {
    let raw = json!({"cells": [], "metadata": {}, "nbformat": 4, "nbformat_minor": 5});
    let nb = Notebook { raw_json: raw.to_string(), raw, cells: Vec::new(), outputs: Vec::new() };
    to_ipynb(text, &nb)
}

fn cell_code(c: &Cell) -> Option<String> {
    if c.kind != "code" || c.source.trim().is_empty() {
        return None;
    }
    let mut lines: Vec<&str> = c.source.lines().collect();
    if let Some(first) = lines.iter().position(|l| !l.trim().is_empty()) {
        let t = lines[first].trim();
        if let Some(m) = t.strip_prefix("%%") {
            let name = m.split_whitespace().next().unwrap_or("");
            if matches!(name, "time" | "timeit" | "capture" | "prun") {
                lines.remove(first);
            } else {
                return None; // %%bash, %%html, %%sql... are not Python
            }
        }
    }
    let body = lines
        .into_iter()
        .filter(|l| {
            let t = l.trim_start();
            !(t.starts_with('%') || t.starts_with('!'))
        })
        .collect::<Vec<_>>()
        .join("\n");
    if body.trim().is_empty() {
        None
    } else {
        Some(body)
    }
}

fn join_code(cells: &[Cell], until: Option<usize>) -> String {
    let mut out = String::new();
    for (i, c) in cells.iter().enumerate() {
        if until.map(|u| i > u).unwrap_or(false) {
            break;
        }
        if let Some(code) = cell_code(c) {
            out.push_str(&code);
            out.push_str("\n\n");
        }
    }
    if out.is_empty() {
        out.push_str("# (the notebook has no runnable code cells)\n");
    }
    out
}

/// Just the code cells, joined, for running the notebook as a Python script.
/// IPython magics and `!shell` lines are dropped; non-Python cell magics are skipped.
pub fn code_cells(text: &str) -> String {
    join_code(&parse_text(text), None)
}

/// Code cells up to and including cell `until` (so a cell sees the state of the ones above it).
pub fn code_cells_until(text: &str, until: usize) -> String {
    join_code(&parse_text(text), Some(until))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NB: &str = r##"{
 "cells": [
  {"cell_type": "markdown", "metadata": {}, "source": ["# Title\n", "some text"]},
  {"cell_type": "code", "execution_count": 2, "metadata": {"tags": ["keep"]},
   "outputs": [{"output_type": "stream", "name": "stdout", "text": ["hi\n"]}],
   "source": ["print(\"hi\")\n"]}
 ],
 "metadata": {"kernelspec": {"name": "python3"}},
 "nbformat": 4, "nbformat_minor": 5
}"##;

    #[test]
    fn text_view_roundtrip_keeps_outputs() {
        let nb = Notebook::parse(NB).unwrap();
        let text = nb.to_text();
        assert!(text.contains("# %% [markdown]"));
        assert!(text.contains("# # Title"));
        assert!(text.contains("print(\"hi\")"));
        assert_eq!(
            nb.outputs_for("code", "print(\"hi\")"),
            &[Output::Stream { name: "stdout".to_string(), text: "hi\n".to_string() }]
        );
        assert!(nb.outputs_for("code", "print(\"bye\")").is_empty());
        let out = to_ipynb(&text, &nb);
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["cells"][1]["outputs"][0]["text"][0], "hi\n");
        assert_eq!(v["cells"][1]["metadata"]["tags"][0], "keep");
        assert_eq!(v["metadata"]["kernelspec"]["name"], "python3");
    }

    #[test]
    fn edited_cell_loses_outputs_and_moved_cell_keeps_them() {
        let nb = Notebook::parse(NB).unwrap();
        let changed = nb.to_text().replace("print(\"hi\")", "print(\"bye\")");
        let v: Value = serde_json::from_str(&to_ipynb(&changed, &nb)).unwrap();
        assert_eq!(v["cells"][1]["outputs"].as_array().unwrap().len(), 0);
        assert_eq!(v["cells"][1]["execution_count"], Value::Null);

        // Move the code cell above the markdown cell: its output follows it.
        let moved = "# %% [code]\nprint(\"hi\")\n\n# %% [markdown]\n# # Title\n# some text\n";
        let v: Value = serde_json::from_str(&to_ipynb(moved, &nb)).unwrap();
        assert_eq!(v["cells"][0]["outputs"][0]["text"][0], "hi\n");
    }

    #[test]
    fn code_cells_only() {
        let text = "# %% [markdown]\n# hi\n\n# %% [code]\nprint(1)\n\n# %% [code]\nprint(2)\n";
        let code = code_cells(text);
        assert!(code.contains("print(1)") && code.contains("print(2)"));
        assert!(!code.contains("# hi"));
    }

    #[test]
    fn magics_are_skipped_when_running() {
        let text = "# %% [code]\n%matplotlib inline\n!pip install x\nprint(1)\n\n# %% [code]\n%%bash\necho hi\n\n# %% [code]\n%%time\nprint(2)\n";
        let code = code_cells(text);
        assert!(code.contains("print(1)") && code.contains("print(2)"));
        assert!(!code.contains("pip install") && !code.contains("echo hi") && !code.contains("%%time"));
    }

    #[test]
    fn plain_python_becomes_a_notebook() {
        let v: Value = serde_json::from_str(&wrap_text("print(1)\n")).unwrap();
        assert_eq!(v["nbformat"], 4);
        assert_eq!(v["cells"][0]["cell_type"], "code");
        assert_eq!(v["cells"][0]["source"][0], "print(1)");
    }
}
