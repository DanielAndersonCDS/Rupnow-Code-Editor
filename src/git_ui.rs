//! The Git tab of the side panel, and the diff window.
use crate::app::App;
use crate::git::{self, GitOp};
use crate::run::tools;
use crate::run::Kind;
use crate::theme::*;
use eframe::egui::{self, Align, Layout, RichText};
use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::time::Instant;

fn status_color(c: char, p: &Pal) -> egui::Color32 {
    match c {
        'A' => p[GREEN],
        'M' => p[YELLOW],
        'D' => p[RED],
        'R' | 'C' => p[BLUE],
        '?' => p[SKY],
        'U' => p[RED],
        _ => p[SUB0],
    }
}

impl App {
    /// Run a git operation in the background; the result arrives through `poll_git`.
    pub(crate) fn git_op(&mut self, ctx: &egui::Context, op: GitOp) {
        if self.git_busy {
            return;
        }
        let Some((exe, _)) = tools::find_git() else {
            self.git.git_missing = true;
            self.git.checked = true;
            return;
        };
        let root: PathBuf = match (&op, &self.workspace) {
            (GitOp::Clone { .. }, w) => w.clone().unwrap_or_else(|| PathBuf::from(".")),
            (_, Some(w)) => w.clone(),
            _ => return,
        };
        self.git_commit_pending = matches!(op, GitOp::Commit { .. });
        self.git_busy = true;
        self.git_last = Instant::now();
        let (tx, rx) = channel();
        self.git_rx = Some(rx);
        let c = ctx.clone();
        std::thread::spawn(move || {
            let res = git::run_op(&exe, &root, op);
            let _ = tx.send(res);
            c.request_repaint();
        });
    }

    pub(crate) fn poll_git(&mut self) {
        let res = match &self.git_rx {
            Some(rx) => rx.try_recv().ok(),
            None => None,
        };
        let Some(res) = res else { return };
        self.git_rx = None;
        self.git_busy = false;
        self.git = res.info;
        if !res.output.trim().is_empty() {
            self.git_out = res.output;
        }
        if let Some(d) = res.diff {
            self.git_diff = Some(d);
        }
        if res.ok && self.git_commit_pending {
            self.git_msg.clear();
            self.git_out = "Committed.".to_string();
        }
        self.git_commit_pending = false;
        if !res.ok {
            self.notice(format!("git: {}", self.git_out.lines().next().unwrap_or("failed")));
        }
        if let Some(p) = res.cloned {
            if res.ok {
                self.set_workspace(p);
            }
        }
    }

    pub(crate) fn git_panel(&mut self, ui: &mut egui::Ui) {
        let p = pal(self.s.flavor);
        let ctx = ui.ctx().clone();
        let small = |t: &str, c: egui::Color32| RichText::new(t.to_string()).small().color(c);
        let tool_has_git = self.tools.lock().ok().and_then(|g| g.clone()).map(|t| t.git.is_some());
        if tool_has_git == Some(false) || self.git.git_missing {
            ui.add_space(6.0);
            ui.label("Git is not installed.");
            ui.label(small("Rupnow can install it for you (winget on Windows, your package manager on Linux).", p[OV0]));
            if ui.add_enabled(!self.running, egui::Button::new("Install Git")).clicked() {
                self.git.git_missing = false;
                self.start(&ctx, Kind::Install);
            }
            return;
        }
        if self.workspace.is_none() {
            ui.add_space(6.0);
            ui.label("Open a folder to use Git.");
            if ui.button("Open Folder...").clicked() {
                self.open_folder_dialog();
            }
            return;
        }
        if !self.git.checked {
            ui.label(small("checking repository...", p[OV0]));
            return;
        }
        let busy = self.git_busy;
        let mut op: Option<GitOp> = None;

        if !self.git.repo {
            ui.add_space(6.0);
            ui.label("This folder is not a Git repository.");
            if ui.add_enabled(!busy, egui::Button::new("Initialize repository")).on_hover_text("git init, plus a starter .gitignore").clicked() {
                op = Some(GitOp::Init);
            }
            ui.separator();
            ui.label(small("Or clone a repository:", p[SUB0]));
            ui.add(egui::TextEdit::singleline(&mut self.git_url).hint_text("https://github.com/user/repo.git").desired_width(f32::INFINITY));
            if ui.add_enabled(!busy && !self.git_url.trim().is_empty(), egui::Button::new("Clone into a folder...")).clicked() {
                if let Some(parent) = rfd::FileDialog::new().pick_folder() {
                    op = Some(GitOp::Clone { url: self.git_url.trim().to_string(), parent });
                }
            }
            if !self.git_out.is_empty() {
                ui.separator();
                ui.label(small(&self.git_out, p[SUB0]));
            }
            if let Some(o) = op {
                self.git_op(&ctx, o);
            }
            return;
        }

        // ── header: branch, sync ──
        let mut checkout: Option<String> = None;
        ui.horizontal(|ui| {
            egui::ComboBox::new("git_branch", "").selected_text(RichText::new(self.git.branch.clone()).strong().color(p[MAUVE])).show_ui(ui, |ui| {
                for b in &self.git.branches {
                    if ui.selectable_label(*b == self.git.branch, b.as_str()).clicked() && *b != self.git.branch {
                        checkout = Some(b.clone());
                    }
                }
            });
            if self.git.ahead > 0 {
                ui.label(RichText::new(format!("↑{}", self.git.ahead)).color(p[GREEN]));
            }
            if self.git.behind > 0 {
                ui.label(RichText::new(format!("↓{}", self.git.behind)).color(p[PEACH]));
            }
            if busy {
                ui.spinner();
            }
        });
        if let Some(b) = checkout {
            op = Some(GitOp::Checkout(b));
        }
        ui.horizontal(|ui| {
            if ui.add_enabled(!busy, egui::Button::new("Fetch")).clicked() {
                op = Some(GitOp::Fetch);
            }
            if ui.add_enabled(!busy, egui::Button::new("Pull")).clicked() {
                op = Some(GitOp::Pull);
            }
            let push = if self.git.ahead > 0 || !self.git.upstream { "Push" } else { "Push" };
            if ui.add_enabled(!busy, egui::Button::new(push)).clicked() {
                op = Some(GitOp::Push);
            }
            if ui.small_button("Refresh").clicked() {
                op = Some(GitOp::Refresh);
            }
        });
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.git_new_branch).hint_text("new branch name").desired_width(ui.available_width() - 60.0));
            if ui.add_enabled(!busy && !self.git_new_branch.trim().is_empty(), egui::Button::new("Create")).clicked() {
                op = Some(GitOp::NewBranch(self.git_new_branch.trim().to_string()));
                self.git_new_branch.clear();
            }
        });
        ui.separator();

        // ── changes ──
        let staged: Vec<git::Change> = self.git.changes.iter().filter(|c| !matches!(c.x, ' ' | '?' | '!')).cloned().collect();
        let unstaged: Vec<git::Change> = self.git.changes.iter().filter(|c| !matches!(c.y, ' ' | '!')).cloned().collect();
        let mut open: Option<String> = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).max_height((ui.available_height() - 230.0).max(120.0)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Staged ({})", staged.len())).strong().color(p[GREEN]));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if !staged.is_empty() && ui.small_button("Unstage all").clicked() {
                        op = Some(GitOp::UnstageAll);
                    }
                });
            });
            for c in &staged {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(c.x.to_string()).monospace().color(status_color(c.x, &p)));
                    if ui.selectable_label(false, c.path.as_str()).clicked() {
                        open = Some(c.path.clone());
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("−").on_hover_text("Unstage").clicked() {
                            op = Some(GitOp::Unstage(c.path.clone()));
                        }
                        if ui.small_button("diff").clicked() {
                            op = Some(GitOp::Diff { path: c.path.clone(), staged: true, untracked: false });
                        }
                    });
                });
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Changes ({})", unstaged.len())).strong().color(p[YELLOW]));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if !unstaged.is_empty() && ui.small_button("Stage all").clicked() {
                        op = Some(GitOp::StageAll);
                    }
                });
            });
            for c in &unstaged {
                let untracked = c.x == '?';
                let letter = if untracked { 'U' } else { c.y };
                ui.horizontal(|ui| {
                    ui.label(RichText::new(letter.to_string()).monospace().color(status_color(if untracked { '?' } else { c.y }, &p)));
                    if ui.selectable_label(false, c.path.as_str()).clicked() {
                        open = Some(c.path.clone());
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("+").on_hover_text("Stage").clicked() {
                            op = Some(GitOp::Stage(c.path.clone()));
                        }
                        if ui.small_button("diff").clicked() {
                            op = Some(GitOp::Diff { path: c.path.clone(), staged: false, untracked });
                        }
                    });
                });
            }
            if staged.is_empty() && unstaged.is_empty() {
                ui.label(small("Working tree clean.", p[OV0]));
            }
            egui::CollapsingHeader::new("Recent commits").default_open(false).show(ui, |ui| {
                for (h, s) in &self.git.log {
                    ui.label(RichText::new(format!("{h}  {s}")).monospace().small().color(p[SUB1]));
                }
                if self.git.log.is_empty() {
                    ui.label(small("No commits yet.", p[OV0]));
                }
            });
        });
        ui.separator();

        // ── commit ──
        ui.add(egui::TextEdit::multiline(&mut self.git_msg).hint_text("Commit message").desired_rows(3).desired_width(f32::INFINITY));
        let has_msg = !self.git_msg.trim().is_empty();
        ui.horizontal(|ui| {
            if ui.add_enabled(!busy && has_msg && !staged.is_empty(), egui::Button::new("Commit")).on_hover_text("Commit the staged files").clicked() {
                op = Some(GitOp::Commit { msg: self.git_msg.trim().to_string(), all: false });
            }
            if ui.add_enabled(!busy && has_msg && !self.git.changes.is_empty(), egui::Button::new("Commit all")).on_hover_text("Stage everything, then commit").clicked() {
                op = Some(GitOp::Commit { msg: self.git_msg.trim().to_string(), all: true });
            }
        });
        if self.git_out.contains("tell me who you are") || self.git_out.contains("user.email") {
            ui.label(small("Git needs to know who you are (saved once, globally):", p[YELLOW]));
            ui.text_edit_singleline(&mut self.git_name);
            ui.text_edit_singleline(&mut self.git_email);
            if ui.add_enabled(!self.git_name.trim().is_empty() && !self.git_email.trim().is_empty(), egui::Button::new("Save identity")).clicked() {
                op = Some(GitOp::Identity { name: self.git_name.trim().to_string(), email: self.git_email.trim().to_string() });
            }
        }
        if !self.git_out.is_empty() {
            ui.push_id("git_out", |ui| {
                egui::ScrollArea::vertical().max_height(70.0).show(ui, |ui| {
                    ui.label(RichText::new(self.git_out.as_str()).monospace().small().color(p[SUB0]));
                });
            });
        }

        if let Some(f) = open {
            let root = PathBuf::from(&self.git.root);
            self.open_path(root.join(f));
        }
        if let Some(o) = op {
            self.git_op(&ctx, o);
        }
    }

    pub(crate) fn git_diff_window(&mut self, ctx: &egui::Context) {
        let Some((title, text)) = self.git_diff.clone() else { return };
        let p = pal(self.s.flavor);
        let mut open = true;
        egui::Window::new(format!("Diff: {title}")).open(&mut open).default_size([680.0, 440.0]).show(ctx, |ui| {
            egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                for line in text.lines().take(5000) {
                    let color = if line.starts_with('+') && !line.starts_with("+++") {
                        p[GREEN]
                    } else if line.starts_with('-') && !line.starts_with("---") {
                        p[RED]
                    } else if line.starts_with("@@") {
                        p[SKY]
                    } else {
                        p[SUB1]
                    };
                    ui.label(RichText::new(if line.is_empty() { " " } else { line }).monospace().color(color));
                }
            });
        });
        if !open {
            self.git_diff = None;
        }
    }
}
