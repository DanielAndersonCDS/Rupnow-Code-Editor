//! Project organization: a PLAN.md checklist, dated notes, one-line "next step" capture,
//! and a TODO/FIXME scanner over the workspace.
use crate::app::App;
use crate::explorer::all_files;
use crate::syntax::Lang;
use crate::theme::*;
use eframe::egui::{self, RichText};
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;

#[derive(Clone)]
pub struct Todo {
    pub path: PathBuf,
    pub line: usize,
    pub text: String,
}

const PLAN_TEMPLATE: &str = "# Plan\n\n## Goal\n\n_What are you building, and for whom?_\n\n## Next steps\n\n- [ ] \n\n## Done\n\n## Notes\n\n";

/// Today's date (UTC) as YYYY-MM-DD, without any date library.
pub fn today() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let z = secs / 86_400 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

/// (line index, done, text) of every `- [ ]` / `- [x]` item.
pub fn parse_tasks(text: &str) -> Vec<(usize, bool, String)> {
    let mut v = Vec::new();
    for (i, l) in text.lines().enumerate() {
        let t = l.trim_start();
        for m in ["- ", "* ", "+ "] {
            if let Some(r) = t.strip_prefix(m) {
                if let Some(x) = r.strip_prefix("[ ]") {
                    v.push((i, false, x.trim().to_string()));
                } else if let Some(x) = r.strip_prefix("[x]").or_else(|| r.strip_prefix("[X]")) {
                    v.push((i, true, x.trim().to_string()));
                }
                break;
            }
        }
    }
    v
}

/// Add `- [ ] task` at the end of the "## Next steps" list (creating the section if needed).
pub fn add_task(text: &str, task: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
    let new = format!("- [ ] {}", task.trim());
    let head = lines.iter().position(|l| l.trim().eq_ignore_ascii_case("## next steps"));
    match head {
        Some(h) => {
            let mut last: Option<usize> = None;
            let mut j = h + 1;
            while j < lines.len() && !lines[j].starts_with("## ") {
                let t = lines[j].trim_start();
                if t.starts_with("- [ ]") || t.starts_with("- [x]") || t.starts_with("- [X]") {
                    last = Some(j);
                }
                j += 1;
            }
            match last {
                Some(l) => {
                    if lines[l].trim() == "- [ ]" {
                        lines[l] = new; // the empty placeholder from the template
                    } else {
                        lines.insert(l + 1, new);
                    }
                }
                None => {
                    lines.insert(h + 1, String::new());
                    lines.insert(h + 2, new);
                }
            }
        }
        None => {
            if lines.last().map(|l| !l.is_empty()).unwrap_or(false) {
                lines.push(String::new());
            }
            lines.push("## Next steps".to_string());
            lines.push(String::new());
            lines.push(new);
        }
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// Flip `[ ]` <-> `[x]` on one line.
pub fn toggle_task(text: &str, line: usize) -> String {
    let had_nl = text.ends_with('\n');
    let mut lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
    if let Some(l) = lines.get_mut(line) {
        if let Some(p) = l.find("[ ]") {
            l.replace_range(p..p + 3, "[x]");
        } else if let Some(p) = l.find("[x]").or_else(|| l.find("[X]")) {
            l.replace_range(p..p + 3, "[ ]");
        }
    }
    let mut out = lines.join("\n");
    if had_nl {
        out.push('\n');
    }
    out
}

pub fn scan_todos(root: &Path) -> Vec<Todo> {
    let mut out = Vec::new();
    for f in all_files(root, 5000) {
        let ext_ok = Lang::from_path(&f) != Lang::Text
            || f.extension().and_then(|e| e.to_str()).map(|e| matches!(e, "txt" | "js" | "ts" | "go" | "java" | "sh")).unwrap_or(false);
        if !ext_ok {
            continue;
        }
        let Ok(meta) = std::fs::metadata(&f) else { continue };
        if meta.len() > 1_000_000 {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&f) else { continue };
        for (i, l) in text.lines().enumerate() {
            for m in ["TODO", "FIXME", "HACK"] {
                if let Some(p) = l.find(m) {
                    out.push(Todo { path: f.clone(), line: i + 1, text: l[p..].trim().chars().take(110).collect() });
                    break;
                }
            }
            if out.len() >= 500 {
                return out;
            }
        }
    }
    out
}

enum Act {
    OpenPlan,
    OpenNotes,
    NewNote,
    Add(String),
    Toggle(usize),
    Scan,
    Goto(PathBuf, usize),
}

impl App {
    fn plan_text(&self, path: &Path) -> Option<String> {
        if let Some(d) = self.docs.iter().find(|d| d.path.as_deref() == Some(path)) {
            return Some(d.text.clone());
        }
        std::fs::read_to_string(path).ok()
    }

    fn plan_write(&mut self, path: &Path, new: String) {
        if let Some(d) = self.docs.iter_mut().find(|d| d.path.as_deref() == Some(path)) {
            d.text = new;
            d.dirty = true;
        } else {
            let _ = std::fs::write(path, new);
            self.tree_cache.clear();
        }
    }

    pub(crate) fn poll_todos(&mut self) {
        let res = match &self.todo_rx {
            Some(rx) => rx.try_recv().ok(),
            None => None,
        };
        if let Some(v) = res {
            self.todos = v;
            self.todo_rx = None;
        }
    }

    pub(crate) fn plan_panel(&mut self, ui: &mut egui::Ui) {
        let p = pal(self.s.flavor);
        let Some(root) = self.workspace.clone() else {
            ui.add_space(6.0);
            ui.label("Open a folder to organize a project.");
            if ui.button("Open Folder...").clicked() {
                self.open_folder_dialog();
            }
            return;
        };
        let plan_path = root.join("PLAN.md");
        let mut act: Option<Act> = None;

        ui.horizontal_wrapped(|ui| {
            if ui.button("Open PLAN.md").on_hover_text("Your goal, next steps and notes (created if missing)").clicked() {
                act = Some(Act::OpenPlan);
            }
            if ui.button("NOTES.md").clicked() {
                act = Some(Act::OpenNotes);
            }
            if ui.button("New dated note").on_hover_text("notes/YYYY-MM-DD.md").clicked() {
                act = Some(Act::NewNote);
            }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            // Put the button on the right first, then let the input fill whatever is left.
            // This keeps both visible at any panel width (the old `available_width() - 48`
            // could go negative or overflow when the side panel was narrow).
            let mut go = false;
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                go = ui.button("Add").clicked();
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.plan_input)
                        .hint_text("Add a next step...")
                        .desired_width(ui.available_width().max(0.0)),
                );
                go |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            });
            if go && !self.plan_input.trim().is_empty() {
                act = Some(Act::Add(self.plan_input.trim().to_string()));
            }
        });
        ui.separator();

        let tasks: Vec<(usize, bool, String)> = self.plan_text(&plan_path).map(|t| parse_tasks(&t)).unwrap_or_default().into_iter().filter(|t| !t.2.is_empty()).collect();
        let open_n = tasks.iter().filter(|t| !t.1).count();
        let done_n = tasks.len() - open_n;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            // Long task / TODO text wraps inside the panel instead of overflowing
            // (which used to clip it and fight with the scroll area).
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            ui.label(RichText::new(format!("Next steps  ({open_n} open, {done_n} done)")).strong().color(p[MAUVE]));
            if tasks.is_empty() {
                ui.label(RichText::new("No tasks yet. Add one above; it is saved to PLAN.md.").small().color(p[OV0]));
            }
            for (line, done, text) in &tasks {
                if !*done {
                    let mut checked = false;
                    if ui.checkbox(&mut checked, text.as_str()).clicked() {
                        act = Some(Act::Toggle(*line));
                    }
                }
            }
            if done_n > 0 {
                egui::CollapsingHeader::new(format!("Done ({done_n})")).default_open(false).show(ui, |ui| {
                    for (line, done, text) in &tasks {
                        if *done {
                            let mut checked = true;
                            if ui.checkbox(&mut checked, RichText::new(text.as_str()).strikethrough().color(p[OV0])).clicked() {
                                act = Some(Act::Toggle(*line));
                            }
                        }
                    }
                });
            }
            ui.add_space(8.0);
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("TODO / FIXME in code ({})", self.todos.len())).strong().color(p[YELLOW]));
                if ui.small_button(if self.todo_rx.is_some() { "scanning..." } else { "Scan" }).clicked() && self.todo_rx.is_none() {
                    act = Some(Act::Scan);
                }
            });
            for t in &self.todos {
                let rel = t.path.strip_prefix(&root).unwrap_or(&t.path);
                let label = format!("{}:{}  {}", rel.display(), t.line, t.text);
                if ui.selectable_label(false, RichText::new(label).small().color(p[SUB1])).clicked() {
                    act = Some(Act::Goto(t.path.clone(), t.line));
                }
            }
        });

        match act {
            None => {}
            Some(Act::OpenPlan) => {
                if !plan_path.exists() {
                    let _ = std::fs::write(&plan_path, PLAN_TEMPLATE);
                    self.tree_cache.clear();
                }
                self.open_path(plan_path);
            }
            Some(Act::OpenNotes) => {
                let p = root.join("NOTES.md");
                if !p.exists() {
                    let _ = std::fs::write(&p, "# Notes\n\n");
                    self.tree_cache.clear();
                }
                self.open_path(p);
            }
            Some(Act::NewNote) => {
                let dir = root.join("notes");
                let _ = std::fs::create_dir_all(&dir);
                let day = today();
                let p = dir.join(format!("{day}.md"));
                if !p.exists() {
                    let _ = std::fs::write(&p, format!("# {day}\n\n## What I did\n\n## What is next\n\n- [ ] \n"));
                    self.tree_cache.clear();
                }
                self.open_path(p);
            }
            Some(Act::Add(text)) => {
                let cur = self.plan_text(&plan_path).unwrap_or_else(|| PLAN_TEMPLATE.to_string());
                let new = add_task(&cur, &text);
                self.plan_write(&plan_path, new);
                self.plan_input.clear();
            }
            Some(Act::Toggle(line)) => {
                if let Some(cur) = self.plan_text(&plan_path) {
                    let new = toggle_task(&cur, line);
                    self.plan_write(&plan_path, new);
                }
            }
            Some(Act::Scan) => {
                let (tx, rx) = channel();
                self.todo_rx = Some(rx);
                let r = root.clone();
                let ctx = ui.ctx().clone();
                std::thread::spawn(move || {
                    let _ = tx.send(scan_todos(&r));
                    ctx.request_repaint();
                });
            }
            Some(Act::Goto(path, line)) => {
                self.open_path(path);
                self.jump = Some((line, 1));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_editing() {
        let t = add_task(PLAN_TEMPLATE, "ship v1");
        assert!(t.contains("- [ ] ship v1") && !t.contains("- [ ] \n"));
        let t = add_task(&t, "write docs");
        let tasks = parse_tasks(&t);
        assert_eq!(tasks.iter().map(|x| x.2.as_str()).collect::<Vec<_>>(), vec!["ship v1", "write docs"]);
        let line = tasks[0].0;
        let t2 = toggle_task(&t, line);
        assert!(parse_tasks(&t2)[0].1);
        assert!(!parse_tasks(&toggle_task(&t2, line))[0].1);
    }

    #[test]
    fn creates_missing_section() {
        let t = add_task("# Title\n", "first");
        assert!(t.contains("## Next steps") && t.contains("- [ ] first"));
    }

    #[test]
    fn date_shape() {
        let d = today();
        assert_eq!(d.len(), 10);
        assert!(d.starts_with("20"));
    }
}
