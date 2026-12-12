//! File explorer (left panel) and Ctrl+P quick open.
use crate::app::App;
use crate::syntax::Lang;
use crate::theme::*;
use eframe::egui::{self, Align, Key, Layout, Modifiers, RichText};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
}

const IGNORE: &[&str] = &[".git", "target", "node_modules", ".venv", "venv", "__pycache__", ".mypy_cache", ".pytest_cache", ".idea", ".vscode"];

pub fn list_dir(dir: &Path) -> Vec<Entry> {
    let mut v: Vec<Entry> = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else { return v };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
        if is_dir && IGNORE.contains(&name.as_str()) {
            continue;
        }
        v.push(Entry { name, path: e.path(), is_dir });
    }
    v.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    v
}

pub fn all_files(root: &Path, limit: usize) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in list_dir(&d) {
            if e.is_dir {
                stack.push(e.path);
            } else {
                out.push(e.path);
                if out.len() >= limit {
                    return out;
                }
            }
        }
    }
    out
}

/// Subsequence match; lower score = better.
pub fn fuzzy(query: &str, hay: &str) -> Option<i32> {
    let q: Vec<char> = query.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    if q.is_empty() {
        return Some(0);
    }
    let h: Vec<char> = hay.to_lowercase().chars().collect();
    let (mut qi, mut score) = (0usize, 0i32);
    let mut last: Option<usize> = None;
    for (i, c) in h.iter().enumerate() {
        if qi < q.len() && *c == q[qi] {
            score += match last {
                Some(l) if l + 1 == i => 0,
                Some(l) => (i - l) as i32,
                None => i as i32,
            };
            last = Some(i);
            qi += 1;
        }
    }
    if qi == q.len() {
        let name = hay.rsplit(|c: char| c == '/' || c == '\\').next().unwrap_or(hay).to_lowercase();
        let bonus = if name.contains(&q.iter().collect::<String>()) { 50 } else { 0 };
        Some(score + h.len() as i32 / 4 - bonus)
    } else {
        None
    }
}

pub struct QuickOpen {
    pub query: String,
    pub files: Vec<PathBuf>,
    pub sel: usize,
    pub root: PathBuf,
    pub focus: bool,
}

fn tree_ui(ui: &mut egui::Ui, dir: &Path, cache: &mut HashMap<PathBuf, Vec<Entry>>, open: &mut Option<PathBuf>, active: Option<&Path>, p: &Pal) {
    let entries: Vec<Entry> = cache.entry(dir.to_path_buf()).or_insert_with(|| list_dir(dir)).clone();
    for e in entries {
        if e.is_dir {
            ui.push_id(&e.path, |ui| {
                egui::CollapsingHeader::new(RichText::new(e.name.as_str()).color(p[SUB1])).show(ui, |ui| {
                    tree_ui(ui, &e.path, cache, open, active, p);
                });
            });
        } else {
            let color = match Lang::from_path(&e.path) {
                Lang::Rust => p[PEACH],
                Lang::C => p[BLUE],
                Lang::Cpp => p[SAPPHIRE],
                Lang::Markdown => p[TEAL],
                Lang::HolyC => p[PINK],
                Lang::Data => p[SKY],
                Lang::Python => p[YELLOW],
                Lang::Text => p[TEXT],
            };
            let sel = active == Some(e.path.as_path());
            if ui.selectable_label(sel, RichText::new(e.name.as_str()).color(color)).clicked() {
                *open = Some(e.path.clone());
            }
        }
    }
}

impl App {
    pub(crate) fn explorer_ui(&mut self, ui: &mut egui::Ui) {
        let p = pal(self.s.flavor);
        let title = self
            .workspace
            .as_ref()
            .and_then(|w| w.file_name())
            .map(|n| n.to_string_lossy().to_uppercase())
            .unwrap_or_else(|| "EXPLORER".to_string());
        ui.horizontal(|ui| {
            ui.label(RichText::new(title).small().strong().color(p[SUB0]));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button("Refresh").clicked() {
                    self.tree_cache.clear();
                }
            });
        });
        ui.separator();
        let Some(root) = self.workspace.clone() else {
            ui.add_space(8.0);
            ui.label(RichText::new("No folder open").color(p[OV0]));
            if ui.button("Open Folder...").clicked() {
                self.open_folder_dialog();
            }
            return;
        };
        let mut open: Option<PathBuf> = None;
        let active = self.docs.get(self.cur()).and_then(|d| d.path.clone());
        egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
            tree_ui(ui, &root, &mut self.tree_cache, &mut open, active.as_deref(), &p);
        });
        if let Some(f) = open {
            self.open_path(f);
        }
    }

    pub(crate) fn start_quick_open(&mut self) {
        match self.workspace.clone() {
            Some(root) => {
                let files = all_files(&root, 20_000);
                self.quick = Some(QuickOpen { query: String::new(), files, sel: 0, root, focus: true });
            }
            None => self.console.line(crate::run::Level::Info, "Open a folder first (File > Open Folder) to use quick open."),
        }
    }

    pub(crate) fn quick_open_ui(&mut self, ctx: &egui::Context) {
        let Some(mut q) = self.quick.take() else { return };
        let mut chosen: Option<PathBuf> = None;
        let close = ctx.input(|i| i.key_pressed(Key::Escape));
        egui::Window::new("quick_open")
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .anchor(egui::Align2::CENTER_TOP, [0.0, 70.0])
            .default_width(520.0)
            .show(ctx, |ui| {
                ui.input_mut(|i| {
                    if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                        q.sel += 1;
                    }
                    if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                        q.sel = q.sel.saturating_sub(1);
                    }
                });
                let r = ui.add(egui::TextEdit::singleline(&mut q.query).hint_text("Type a file name...").desired_width(f32::INFINITY));
                if q.focus {
                    r.request_focus();
                    q.focus = false;
                }
                let mut hits: Vec<(i32, String, PathBuf)> = Vec::new();
                for f in &q.files {
                    let rel = f.strip_prefix(&q.root).unwrap_or(f).to_string_lossy().replace('\\', "/");
                    if let Some(sc) = fuzzy(&q.query, &rel) {
                        hits.push((sc, rel, f.clone()));
                    }
                }
                hits.sort_by_key(|h| h.0);
                hits.truncate(12);
                q.sel = q.sel.min(hits.len().saturating_sub(1));
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    chosen = hits.get(q.sel).map(|h| h.2.clone());
                }
                for (i, (_, rel, path)) in hits.iter().enumerate() {
                    if ui.selectable_label(i == q.sel, rel.as_str()).clicked() {
                        chosen = Some(path.clone());
                    }
                }
            });
        if chosen.is_some() || close {
            if let Some(f) = chosen {
                self.open_path(f);
            }
        } else {
            self.quick = Some(q);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_matches() {
        assert!(fuzzy("mnrs", "src/main.rs").is_some());
        assert!(fuzzy("zzz", "src/main.rs").is_none());
        assert!(fuzzy("main", "src/main.rs") < fuzzy("main", "src/maintenance/old_notes.rs"));
    }
}
