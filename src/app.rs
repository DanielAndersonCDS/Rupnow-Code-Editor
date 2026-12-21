//! Application state: tabs, workspace, running jobs, and the per-frame update.
use crate::console::Console;
use crate::doc::Doc;
use crate::editor::{self, EditorAction};
use crate::explorer::{Entry, QuickOpen};
use crate::flow::FuncChart;
use crate::git::{GitInfo, GitOp, GitResult};
use crate::plan_ui::Todo;
use crate::settings_io;
use crate::run::tools::{self, ToolInfo};
use crate::run::{self, Diag, Job, Kind, Level, Msg, Runner, Slot, StdinSlot};
use crate::settings::{self, Settings};
use crate::syntax::Lang;
use crate::theme::*;
use eframe::egui::{self, Key, Modifiers};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
pub enum Confirm {
    CloseTab(usize),
    Quit,
}

pub struct App {
    pub(crate) s: Settings,
    applied: Option<Settings>,
    saved: Settings,
    pub(crate) docs: Vec<Doc>,
    /// Temporary .py script written for the running notebook (deleted when the job ends).
    pub(crate) nb_tmp: Option<PathBuf>,
    /// When set, run the notebook's code cells only up to this one ("Run" in a cell).
    pub(crate) nb_run_until: Option<usize>,
    /// Decoded notebook output images, by content hash.
    pub(crate) nb_images: HashMap<u64, egui::TextureHandle>,
    pub(crate) active: usize,
    /// Document shown in the second (right) pane, by id. None = one pane.
    pub(crate) split: Option<u64>,
    /// Width fraction of the left pane when split (0.15..0.85).
    pub(crate) split_ratio: f32,
    /// Pane the user last worked in: 0 = main, 1 = split.
    pub(crate) focus_pane: u8,
    next_id: u64,
    next_untitled: usize,
    pub(crate) workspace: Option<PathBuf>,
    pub(crate) tree_cache: HashMap<PathBuf, Vec<Entry>>,
    pub(crate) quick: Option<QuickOpen>,
    pub(crate) console: Console,
    pub(crate) diags: Vec<Diag>,
    rx: Option<Receiver<Msg>>,
    child: Slot,
    pub(crate) stdin: StdinSlot,
    cancel: Arc<AtomicBool>,
    pub(crate) running: bool,
    pub(crate) job_label: String,
    started: Instant,
    pub(crate) tab: u8,
    pub(crate) stdin_buf: String,
    job_kind: Kind,
    job_lang: Lang,
    search_roots: Vec<PathBuf>,
    pub(crate) show_custom: bool,
    pub(crate) show_about: bool,
    pub(crate) show_colors: bool,
    pub(crate) show_preview: bool,
    pub(crate) colors_lang: Lang,
    pub(crate) confirm: Option<Confirm>,
    allow_close: bool,
    pub(crate) jump: Option<(usize, usize)>,
    pub(crate) tools: Arc<Mutex<Option<ToolInfo>>>,
    setup_checked: bool,
    pub(crate) setup_prompt: bool,
    pub(crate) logo: Option<egui::TextureHandle>,
    last_title: String,
    // side panel tabs, git, plan
    pub(crate) left_tab: u8,
    pub(crate) git: GitInfo,
    pub(crate) git_rx: Option<Receiver<GitResult>>,
    pub(crate) git_busy: bool,
    pub(crate) git_commit_pending: bool,
    pub(crate) git_msg: String,
    pub(crate) git_out: String,
    pub(crate) git_diff: Option<(String, String)>,
    pub(crate) git_new_branch: String,
    pub(crate) git_name: String,
    pub(crate) git_email: String,
    pub(crate) git_url: String,
    pub(crate) git_last: Instant,
    pub(crate) git_stale: bool,
    pub(crate) plan_input: String,
    pub(crate) todos: Vec<Todo>,
    pub(crate) todo_rx: Option<Receiver<Vec<Todo>>>,
    // flowchart
    pub(crate) flow_open: bool,
    pub(crate) flow_hash: u64,
    pub(crate) flow_sel: usize,
    pub(crate) flow_sel_from_cursor: bool,
    pub(crate) flow: Vec<FuncChart>,
    pub(crate) flow_err: String,
    pub(crate) flow_zoom: f32,
    // project data-flow diagram
    pub(crate) dfd_open: bool,
    pub(crate) dfd: Option<crate::dfd::Dfd>,
    pub(crate) dfd_rx: Option<Receiver<Result<crate::dfd::Dfd, String>>>,
    pub(crate) dfd_level: usize,
    pub(crate) dfd_parent: usize,
    pub(crate) dfd_zoom: f32,
    pub(crate) dfd_err: String,
    // diagram studio
    pub(crate) diagram_open: bool,
    pub(crate) diagram: crate::diagram::Diagram,
    pub(crate) diagram_sel: Option<usize>,
    pub(crate) diagram_link: Option<usize>,
    pub(crate) diagram_edge: Option<usize>,
    // look & feel
    pub(crate) show_studio: bool,
    bg_tex: Option<(String, Option<(egui::TextureHandle, [f32; 2])>)>,
    icon_applied: String,
    notice: String,
    notice_until: Instant,
}

/// The window/app icon: a custom PNG/JPEG if the path loads, else the built-in one.
pub fn icon_data(path: &str) -> Option<egui::IconData> {
    let from_file = if path.trim().is_empty() { None } else { image::open(path.trim()).ok() };
    let img = match from_file {
        Some(i) => i.thumbnail(256, 256),
        None => image::load_from_memory(include_bytes!("../assets/icon.png")).ok()?,
    };
    let rgba = img.into_rgba8();
    let (width, height) = (rgba.width(), rgba.height());
    Some(egui::IconData { rgba: rgba.into_raw(), width, height })
}

fn logo_from(ctx: &egui::Context, path: &str) -> Option<egui::TextureHandle> {
    let d = icon_data(path)?;
    let ci = egui::ColorImage::from_rgba_unmultiplied([d.width as usize, d.height as usize], &d.rgba);
    Some(ctx.load_texture("rupnow_logo", ci, egui::TextureOptions::LINEAR))
}

fn load_bg(ctx: &egui::Context, path: &str) -> Option<(egui::TextureHandle, [f32; 2])> {
    let img = image::open(path).ok()?;
    let img = if img.width() > 2400 || img.height() > 2400 { img.thumbnail(2400, 2400) } else { img };
    let rgba = img.into_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let ci = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    Some((ctx.load_texture("rupnow_bg", ci, egui::TextureOptions::LINEAR), [size[0] as f32, size[1] as f32]))
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, args: Vec<PathBuf>) -> Self {
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let s = settings::load();
        let settings_icon = s.app_icon.clone();
        let mut app = App {
            saved: s.clone(),
            s,
            applied: None,
            docs: Vec::new(),
            nb_tmp: None,
            nb_run_until: None,
            nb_images: HashMap::new(),
            active: 0,
            split: None,
            split_ratio: 0.5,
            focus_pane: 0,
            next_id: 1,
            next_untitled: 1,
            workspace: None,
            tree_cache: HashMap::new(),
            quick: None,
            console: Console::default(),
            diags: Vec::new(),
            rx: None,
            child: Arc::new(Mutex::new(None)),
            stdin: Arc::new(Mutex::new(None)),
            cancel: Arc::new(AtomicBool::new(false)),
            running: false,
            job_label: String::new(),
            started: Instant::now(),
            tab: 0,
            stdin_buf: String::new(),
            job_kind: Kind::Run,
            job_lang: Lang::Text,
            search_roots: Vec::new(),
            show_custom: false,
            show_about: false,
            show_colors: false,
            show_preview: false,
            colors_lang: Lang::Rust,
            confirm: None,
            allow_close: false,
            jump: None,
            tools: Arc::new(Mutex::new(None)),
            setup_checked: false,
            setup_prompt: false,
            logo: logo_from(&cc.egui_ctx, &settings_icon),
            last_title: String::new(),
            left_tab: 0,
            git: GitInfo::default(),
            git_rx: None,
            git_busy: false,
            git_commit_pending: false,
            git_msg: String::new(),
            git_out: String::new(),
            git_diff: None,
            git_new_branch: String::new(),
            git_name: String::new(),
            git_email: String::new(),
            git_url: String::new(),
            git_last: Instant::now(),
            git_stale: true,
            plan_input: String::new(),
            todos: Vec::new(),
            todo_rx: None,
            flow_open: false,
            flow_hash: 0,
            flow_sel: 0,
            flow_sel_from_cursor: true,
            flow: Vec::new(),
            flow_err: String::new(),
            flow_zoom: 1.0,
            dfd_open: false,
            dfd: None,
            dfd_rx: None,
            dfd_level: 0,
            dfd_parent: 0,
            dfd_zoom: 1.0,
            dfd_err: String::new(),
            diagram_open: false,
            diagram: crate::diagram::Diagram::default(),
            diagram_sel: None,
            diagram_link: None,
            diagram_edge: None,
            show_studio: false,
            bg_tex: None,
            icon_applied: settings_icon.clone(),
            notice: String::new(),
            notice_until: Instant::now(),
        };
        app.refresh_tools(&cc.egui_ctx);
        let ws = PathBuf::from(&app.s.workspace);
        if !app.s.workspace.is_empty() && ws.is_dir() {
            app.workspace = Some(ws);
        }
        for a in args {
            let a = if a.is_relative() { std::env::current_dir().map(|d| d.join(&a)).unwrap_or(a) } else { a };
            if a.is_dir() {
                app.set_workspace(a);
            } else {
                app.open_path(a);
            }
        }
        app
    }

    fn next_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    /// Re-detect rustc / C compiler / Python in the background.
    pub(crate) fn refresh_tools(&mut self, ctx: &egui::Context) {
        if let Ok(mut g) = self.tools.lock() {
            *g = None;
        }
        let (t, c, s) = (self.tools.clone(), ctx.clone(), self.s.clone());
        std::thread::spawn(move || {
            let info = tools::survey(&s);
            if let Ok(mut g) = t.lock() {
                *g = Some(info);
            }
            c.request_repaint();
        });
    }

    // ───────── files & tabs ─────────
    pub(crate) fn new_doc(&mut self, lang: Lang) {
        let id = self.next_id();
        let n = self.next_untitled;
        self.next_untitled += 1;
        self.docs.push(Doc::new_untitled(id, n, lang));
        self.active = self.docs.len() - 1;
        self.focus_pane = 0;
        if lang == Lang::Markdown {
            self.show_preview = true;
        }
    }

    pub(crate) fn open_path(&mut self, path: PathBuf) {
        let path = if path.is_relative() { std::env::current_dir().map(|d| d.join(&path)).unwrap_or(path) } else { path };
        if let Some(i) = self.docs.iter().position(|d| d.path.as_ref() == Some(&path)) {
            self.set_active(i);
            return;
        }
        let id = self.next_id();
        match Doc::open(id, path.clone()) {
            Ok(d) => {
                if d.lang == Lang::Markdown {
                    self.show_preview = true;
                }
                self.docs.push(d);
                self.set_active(self.docs.len() - 1);
            }
            Err(e) => {
                self.s.show_console = true;
                self.console.line(Level::Err, format!("Cannot open {}: {e}", path.display()));
            }
        }
    }

    pub(crate) fn open_file_dialog(&mut self) {
        let mut d = rfd::FileDialog::new();
        if let Some(w) = &self.workspace {
            d = d.set_directory(w);
        }
        if let Some(f) = d.pick_file() {
            self.open_path(f);
        }
    }

    pub(crate) fn open_folder_dialog(&mut self) {
        if let Some(f) = rfd::FileDialog::new().pick_folder() {
            self.set_workspace(f);
        }
    }

    pub(crate) fn set_workspace(&mut self, p: PathBuf) {
        self.s.workspace = p.to_string_lossy().to_string();
        self.workspace = Some(p);
        self.tree_cache.clear();
        self.git = GitInfo::default();
        self.git_out.clear();
        self.git_stale = true;
        self.todos.clear();
        self.s.show_explorer = true;
    }

    pub(crate) fn save_doc(&mut self, idx: usize, as_new: bool) -> bool {
        let Some(doc) = self.docs.get(idx) else { return false };
        let target = match (&doc.path, as_new) {
            (Some(p), false) => Some(p.clone()),
            _ => {
                let (label, exts): (&str, &[&str]) = match doc.lang {
                    Lang::Rust => ("Rust", &["rs"][..]),
                    Lang::C => ("C", &["c", "h"][..]),
                    Lang::Cpp => ("C++", &["cpp", "cc", "cxx", "hpp"][..]),
                    Lang::Markdown => ("Markdown", &["md"][..]),
                    Lang::HolyC => ("HolyC", &["hc"][..]),
                    Lang::Data => ("Data", &["in", "json", "txt"][..]),
                    Lang::Python => ("Python", &["py"][..]),
                    Lang::Text => ("Text", &["txt"][..]),
                };
                let mut dlg = rfd::FileDialog::new().set_file_name(doc.title()).add_filter(label, exts);
                if let Some(w) = &self.workspace {
                    dlg = dlg.set_directory(w);
                }
                dlg.save_file()
            }
        };
        let Some(path) = target else { return false };
        let is_nb = path.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("ipynb")).unwrap_or(false);
        let doc = &mut self.docs[idx];
        let data = if is_nb {
            match &doc.notebook {
                // Untouched notebook: keep the file exactly as it was.
                Some(nb) if doc.text == nb.to_text() => nb.raw_json().to_string(),
                Some(nb) => crate::notebook::to_ipynb(&doc.text, nb),
                None => crate::notebook::wrap_text(&doc.text),
            }
        } else if doc.notebook.is_some() {
            // A notebook saved under another name: the text view is valid Python.
            doc.text.clone()
        } else if doc.crlf {
            doc.text.replace('\n', "\r\n")
        } else {
            doc.text.clone()
        };
        match std::fs::write(&path, data.as_bytes()) {
            Ok(_) => {
                let lang = Lang::from_path(&path);
                doc.path = Some(path);
                if lang != Lang::Text {
                    doc.lang = lang;
                }
                if is_nb {
                    // Re-read what we wrote: the next save compares against the saved
                    // state, and a plain Python tab saved as .ipynb becomes a notebook.
                    if let Ok(nb) = crate::notebook::Notebook::parse(&data) {
                        if doc.notebook.is_none() {
                            doc.text = nb.to_text();
                            doc.lang = Lang::Python;
                        }
                        doc.notebook = Some(nb);
                    }
                }
                doc.dirty = false;
                self.tree_cache.clear();
                self.git_stale = true;
                true
            }
            Err(e) => {
                self.console.line(Level::Fail, format!("Save failed: {e}"));
                false
            }
        }
    }

    pub(crate) fn save_all(&mut self) -> bool {
        for i in 0..self.docs.len() {
            if self.docs[i].dirty && !self.save_doc(i, false) {
                return false;
            }
        }
        true
    }

    pub(crate) fn request_close(&mut self, i: usize) {
        if i >= self.docs.len() {
            return;
        }
        if self.docs[i].dirty {
            self.confirm = Some(Confirm::CloseTab(i));
        } else {
            self.close_tab(i);
        }
    }

    pub(crate) fn close_tab(&mut self, i: usize) {
        if i >= self.docs.len() {
            return;
        }
        let removed = self.docs.remove(i);
        if self.split == Some(removed.id) {
            self.split = None;
            self.focus_pane = 0;
        }
        if self.active > i || self.active >= self.docs.len() {
            self.active = self.active.saturating_sub(1);
        }
        if self.docs.is_empty() {
            self.active = 0;
        } else {
            self.active = self.active.min(self.docs.len() - 1);
            if self.split == Some(self.docs[self.active].id) {
                self.split = None;
                self.focus_pane = 0;
            }
        }
        if self.docs.iter().all(|d| d.notebook.is_none()) {
            self.nb_images.clear();
        }
    }

    /// Index of the document shown in the split pane, if it is still open.
    pub(crate) fn split_index(&self) -> Option<usize> {
        let id = self.split?;
        self.docs.iter().position(|d| d.id == id)
    }

    /// The document the user is working in: the split pane when it has focus.
    pub(crate) fn cur(&self) -> usize {
        if self.focus_pane == 1 {
            if let Some(j) = self.split_index() {
                return j;
            }
        }
        self.active.min(self.docs.len().saturating_sub(1))
    }

    /// Select a tab. If it is already in the split pane, the panes swap so both stay different.
    pub(crate) fn set_active(&mut self, i: usize) {
        if i >= self.docs.len() {
            return;
        }
        let id = self.docs[i].id;
        if self.split == Some(id) {
            self.split = self.docs.get(self.active).map(|d| d.id).filter(|x| *x != id);
            if self.split.is_none() {
                self.focus_pane = 0;
            }
        }
        self.active = i;
    }

    /// Put a document in the split pane (used when the split pane has focus).
    pub(crate) fn assign_split(&mut self, i: usize) {
        if i >= self.docs.len() || self.split.is_none() {
            return;
        }
        if i == self.active {
            // Selecting the main document in the split pane swaps the two panes.
            if let Some(j) = self.split_index() {
                let id = self.docs[i].id;
                self.active = j;
                self.split = Some(id);
            }
        } else {
            self.split = Some(self.docs[i].id);
        }
    }

    /// Ctrl+PgDn / PgUp: cycle the document of the focused pane.
    pub(crate) fn cycle_pane(&mut self, forward: bool) {
        let n = self.docs.len();
        if n < 2 {
            return;
        }
        if self.focus_pane == 1 && self.split.is_some() {
            let j = self.split_index().unwrap_or(0);
            let mut k = if forward { (j + 1) % n } else { (j + n - 1) % n };
            if k == self.active {
                k = if forward { (k + 1) % n } else { (k + n - 1) % n };
            }
            self.split = Some(self.docs[k].id);
        } else {
            let cur = self.cur();
            self.set_active(if forward { (cur + 1) % n } else { (cur + n - 1) % n });
        }
    }

    /// Toggle the second editor pane (Ctrl+\).
    pub(crate) fn toggle_split(&mut self) {
        if self.split.is_some() {
            self.split = None;
            self.focus_pane = 0;
            return;
        }
        if self.docs.len() < 2 {
            return;
        }
        let other = (self.active + 1) % self.docs.len();
        self.split = Some(self.docs[other].id);
        self.focus_pane = 0;
    }

    pub(crate) fn quit(&mut self, ctx: &egui::Context) {
        self.allow_close = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    /// Jump to file:line:col from the Problems list, opening the file if needed.
    pub(crate) fn goto(&mut self, file: &str, line: usize, col: usize) {
        if file.is_empty() {
            return;
        }
        let idx = self.docs.iter().position(|d| d.path.as_ref().or(d.scratch.as_ref()).map(|p| p.ends_with(file)).unwrap_or(false));
        if let Some(i) = idx {
            self.active = i;
            self.jump = Some((line, col));
            return;
        }
        let f = Path::new(file);
        let mut cands: Vec<PathBuf> = vec![f.to_path_buf()];
        for r in self.search_roots.iter().chain(self.workspace.iter()) {
            cands.push(r.join(f));
        }
        if let Some(c) = cands.into_iter().find(|c| c.is_absolute() && c.is_file()) {
            self.open_path(c);
            self.jump = Some((line, col));
        }
    }

    /// A short message shown in the status bar for a few seconds.
    pub(crate) fn notice(&mut self, msg: String) {
        self.notice = msg;
        self.notice_until = Instant::now() + Duration::from_secs(6);
    }
    pub(crate) fn notice_text(&self) -> Option<&str> {
        if Instant::now() < self.notice_until && !self.notice.is_empty() {
            Some(self.notice.as_str())
        } else {
            None
        }
    }

    pub(crate) fn export_dialog(&mut self, theme_only: bool) {
        let name = if theme_only { "rupnow-theme.json" } else { "rupnow-settings.json" };
        if let Some(p) = rfd::FileDialog::new().set_file_name(name).save_file() {
            match std::fs::write(&p, settings_io::export_json(&self.s, theme_only)) {
                Ok(_) => self.notice(format!("Exported to {}", p.display())),
                Err(e) => self.notice(format!("Export failed: {e}")),
            }
        }
    }

    pub(crate) fn import_dialog(&mut self) {
        if let Some(p) = rfd::FileDialog::new().pick_file() {
            match std::fs::read_to_string(&p) {
                Ok(t) => match settings_io::import_json(&mut self.s, &t) {
                    Ok(n) => self.notice(format!("Imported {n} settings from {}", p.display())),
                    Err(e) => self.notice(format!("Import failed: {e}")),
                },
                Err(e) => self.notice(format!("Could not read the file: {e}")),
            }
        }
    }

    /// Paint the background image behind every panel (panels turn translucent when one is set).
    fn paint_background(&mut self, ctx: &egui::Context) {
        let path = self.s.bg_image.trim().to_string();
        if path.is_empty() {
            self.bg_tex = None;
            return;
        }
        if self.bg_tex.as_ref().map(|t| t.0 != path).unwrap_or(true) {
            let loaded = load_bg(ctx, &path);
            if loaded.is_none() {
                self.notice(format!("Could not load the background image: {path}"));
            }
            self.bg_tex = Some((path, loaded));
        }
        if let Some((_, Some((tex, size)))) = &self.bg_tex {
            let screen = ctx.screen_rect();
            let (sw, sh) = (screen.width(), screen.height());
            let (iw, ih) = (size[0], size[1]);
            let full = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            let (rect, uv) = match self.s.bg_fit {
                1 => {
                    let sc = (sw / iw).min(sh / ih);
                    (egui::Rect::from_center_size(screen.center(), egui::vec2(iw * sc, ih * sc)), full)
                }
                2 => (screen, full),
                _ => {
                    let sc = (sw / iw).max(sh / ih);
                    let (uw, uh) = (sw / (iw * sc), sh / (ih * sc));
                    (screen, egui::Rect::from_min_max(egui::pos2((1.0 - uw) / 2.0, (1.0 - uh) / 2.0), egui::pos2((1.0 + uw) / 2.0, (1.0 + uh) / 2.0)))
                }
            };
            let tint = egui::Color32::from_white_alpha((self.s.bg_opacity.clamp(0.0, 1.0) * 255.0) as u8);
            ctx.layer_painter(egui::LayerId::background()).image(tex.id(), rect, uv, tint);
        }
    }

    fn apply_icon(&mut self, ctx: &egui::Context) {
        if self.icon_applied == self.s.app_icon {
            return;
        }
        self.icon_applied = self.s.app_icon.clone();
        if let Some(d) = icon_data(&self.s.app_icon) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Icon(Some(std::sync::Arc::new(d))));
        } else {
            self.notice("Could not load that icon file".to_string());
        }
        self.logo = logo_from(ctx, &self.s.app_icon);
    }

    pub(crate) fn editor_action(&mut self, idx: usize, a: EditorAction) {
        let cur = idx.min(self.docs.len().saturating_sub(1));
        match a {
            EditorAction::Save => {
                self.save_doc(cur, false);
            }
            EditorAction::Quit => self.request_close(cur),
            EditorAction::ForceQuit => {
                if let Some(d) = self.docs.get_mut(cur) {
                    d.dirty = false;
                }
                self.close_tab(cur);
            }
            EditorAction::SaveQuit => {
                if self.save_doc(cur, false) {
                    self.close_tab(cur);
                }
            }
            EditorAction::OpenColors => self.show_colors = true,
        }
    }

    // ───────── running ─────────
    pub(crate) fn stop(&mut self) {
        self.cancel.store(true, Ordering::SeqCst);
        if let Ok(mut g) = self.child.lock() {
            if let Some(c) = g.as_mut() {
                let _ = c.kill();
            }
        }
        self.console.line(Level::Warn, "Stopped.");
    }

    pub(crate) fn start(&mut self, ctx: &egui::Context, kind: Kind) {
        if self.running {
            return;
        }
        let run_until = self.nb_run_until.take();
        let (lang, file, label, nb_tmp) = match kind {
            Kind::Install => (Lang::Text, PathBuf::new(), "Installing toolchains".to_string(), None),
            Kind::Update => (Lang::Text, PathBuf::new(), "Updating toolchains".to_string(), None),
            Kind::InstallHolyC => (Lang::Text, PathBuf::new(), "Installing the HolyC compiler".to_string(), None),
            _ => {
                if self.docs.is_empty() {
                    self.console.line(Level::Info, "Open or create a file first.");
                    return;
                }
                let idx = self.cur();
                if self.docs[idx].lang == Lang::Markdown {
                    self.show_preview = !self.show_preview;
                    return;
                }
                // save everything that has a file, so multi-file projects build with current edits
                for i in 0..self.docs.len() {
                    if self.docs[i].dirty && self.docs[i].path.is_some() {
                        self.save_doc(i, false);
                    }
                }
                let d = &mut self.docs[idx];
                let lang = if d.is_cargo_toml() { Lang::Rust } else { d.lang };
                let mut file = match d.path.clone() {
                    Some(p) => p,
                    None => {
                        let dir = settings::temp_dir().join("scratch");
                        let _ = std::fs::create_dir_all(&dir);
                        let p = dir.join(d.title());
                        let _ = std::fs::write(&p, &d.text);
                        d.scratch = Some(p.clone());
                        p
                    }
                };
                // Notebooks run as a plain Python script made from their code cells.
                let mut nb_tmp = None;
                if d.notebook.is_some() {
                    let code = match run_until {
                        Some(c) => crate::notebook::code_cells_until(&d.text, c),
                        None => crate::notebook::code_cells(&d.text),
                    };
                    let stem = file.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "notebook".to_string());
                    let name = format!(".{stem}.rupnow.py");
                    let mut tmp = file.parent().map(|p| p.join(&name)).unwrap_or_else(|| settings::temp_dir().join(&name));
                    if std::fs::write(&tmp, &code).is_err() {
                        tmp = settings::temp_dir().join(&name);
                        let _ = std::fs::write(&tmp, &code);
                    }
                    if tmp.is_file() {
                        file = tmp.clone();
                        nb_tmp = Some(tmp);
                    }
                }
                let verb = match kind {
                    Kind::Run => "Running",
                    Kind::Build => "Building",
                    _ => "Checking",
                };
                (lang, file.clone(), format!("{verb} {}", d.title()), nb_tmp)
            }
        };
        if let Some(old) = self.nb_tmp.take() {
            let _ = std::fs::remove_file(old);
        }
        self.nb_tmp = nb_tmp;
        self.search_roots = file.parent().map(|p| vec![p.to_path_buf()]).unwrap_or_default();
        self.diags.clear();
        self.console.clear();
        self.console.line(Level::Info, format!("{label}..."));
        self.tab = 0;
        self.running = true;
        self.job_label = label;
        self.job_kind = kind;
        self.job_lang = lang;
        self.started = Instant::now();
        self.cancel.store(false, Ordering::SeqCst);
        let (tx, rx) = channel();
        self.rx = Some(rx);
        let runner = Runner { tx, ctx: ctx.clone(), child: self.child.clone(), stdin: self.stdin.clone(), cancel: self.cancel.clone(), input: None };
        let job = Job { kind, lang, file, workspace: self.workspace.clone(), s: self.s.clone() };
        std::thread::spawn(move || run::run_job(job, runner));
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let mut msgs: Vec<Msg> = Vec::new();
        if let Some(rx) = &self.rx {
            while let Ok(m) = rx.try_recv() {
                msgs.push(m);
            }
        }
        let mut finished = false;
        for m in msgs {
            match m {
                Msg::Text(l, t) => self.console.text(l, &t),
                Msg::Line(l, t) => self.console.line(l, t),
                Msg::Diag(d) => self.diags.push(d),
                Msg::Done(ok, code) => {
                    let secs = self.started.elapsed().as_secs_f32();
                    let errs = self.diags.iter().filter(|d| d.level == "error").count();
                    if ok {
                        self.console.line(Level::Ok, format!("Finished in {secs:.2}s"));
                    } else {
                        let c = code.map(|c| format!(", exit code {c}")).unwrap_or_default();
                        let e = if errs > 0 { format!(", {errs} error(s)") } else { String::new() };
                        self.console.line(Level::Fail, format!("Failed after {secs:.2}s{c}{e}"));
                        if errs > 0 && self.job_lang != Lang::Python {
                            self.tab = 1;
                        }
                    }
                    finished = true;
                }
            }
        }
        if finished {
            self.running = false;
            self.rx = None;
            self.tree_cache.clear();
            self.git_stale = true;
            if let Some(p) = self.nb_tmp.take() {
                let _ = std::fs::remove_file(p);
            }
            if matches!(self.job_kind, Kind::Install | Kind::Update | Kind::InstallHolyC) {
                self.refresh_tools(ctx);
            }
        }
    }

    fn apply_settings(&mut self, ctx: &egui::Context) {
        if self.applied.as_ref() != Some(&self.s) {
            let font_changed = self.applied.as_ref().map(|a| (a.font_choice, &a.custom_font, a.ui_mono) != (self.s.font_choice, &self.s.custom_font, self.s.ui_mono)).unwrap_or(true);
            if font_changed {
                apply_fonts(ctx, &self.s);
            }
            apply_theme(ctx, &self.s);
            self.applied = Some(self.s.clone());
        }
        if self.saved != self.s && !ctx.input(|i| i.pointer.any_down()) {
            settings::save(&self.s);
            self.saved = self.s.clone();
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let c = Modifiers::COMMAND;
        let sh = Modifiers::SHIFT;
        let k = ctx.input_mut(|i| {
            [
                i.consume_key(c | sh, Key::S),
                i.consume_key(c, Key::S),
                i.consume_key(c | sh, Key::O),
                i.consume_key(c, Key::O),
                i.consume_key(c, Key::N),
                i.consume_key(c, Key::W),
                i.consume_key(c, Key::P),
                i.consume_key(sh, Key::F5),
                i.consume_key(Modifiers::NONE, Key::F5),
                i.consume_key(c, Key::B),
                i.consume_key(Modifiers::NONE, Key::F6),
                i.consume_key(c, Key::Comma),
                i.consume_key(c, Key::Equals) || i.consume_key(c, Key::Plus),
                i.consume_key(c, Key::Minus),
                i.consume_key(c | sh, Key::E),
                i.consume_key(c, Key::PageDown),
                i.consume_key(c, Key::PageUp),
                i.consume_key(c, Key::Num0),
                i.consume_key(c | sh, Key::F),
                i.consume_key(c | sh, Key::G),
                i.consume_key(c, Key::Backslash),
                i.consume_key(c | sh, Key::D),
            ]
        });
        let has = !self.docs.is_empty();
        let cur = self.cur();
        if k[0] && has {
            self.save_doc(cur, true);
        } else if k[1] && has {
            self.save_doc(cur, false);
        }
        if k[2] {
            self.open_folder_dialog();
        } else if k[3] {
            self.open_file_dialog();
        }
        if k[4] {
            let lang = self.docs.get(cur).map(|d| d.lang).filter(|l| *l != Lang::Text).unwrap_or(Lang::Python);
            self.new_doc(lang);
        }
        if k[5] && has {
            self.request_close(cur);
        }
        if k[6] {
            self.start_quick_open();
        }
        if k[7] && self.running {
            self.stop();
        } else if k[8] {
            self.start(ctx, Kind::Run);
        }
        if k[9] {
            self.start(ctx, Kind::Build);
        }
        if k[10] {
            self.start(ctx, Kind::Check);
        }
        if k[11] {
            self.show_custom = !self.show_custom;
        }
        if k[12] {
            self.s.font_size = (self.s.font_size + 1.0).min(36.0);
        }
        if k[13] {
            self.s.font_size = (self.s.font_size - 1.0).max(8.0);
        }
        if k[14] {
            self.s.show_explorer = !self.s.show_explorer;
        }
        if k[15] {
            self.cycle_pane(true);
        }
        if k[16] {
            self.cycle_pane(false);
        }
        if k[17] {
            self.s.font_size = 15.0;
        }
        if k[18] {
            self.open_flow();
        }
        if k[19] {
            self.s.show_explorer = true;
            self.left_tab = 1;
            self.git_stale = true;
        }
        if k[20] {
            self.toggle_split();
        }
        if k[21] {
            self.open_dfd(ctx);
        }
    }

    /// Show one editor pane (0 = main, 1 = split) and apply its actions to that document.
    fn editor_pane(&mut self, ui: &mut egui::Ui, idx: usize, pane: u8, header: bool) {
        if header {
            let p = pal(self.s.flavor);
            ui.horizontal(|ui| {
                if pane == 1 {
                    let mut pick = self.docs[idx].id;
                    egui::ComboBox::from_id_salt("split_doc_pick")
                        .selected_text(egui::RichText::new(self.docs[idx].title()).small())
                        .width((ui.available_width() - 34.0).max(40.0))
                        .show_ui(ui, |ui| {
                            for (i, d) in self.docs.iter().enumerate() {
                                if i != self.active {
                                    ui.selectable_value(&mut pick, d.id, d.title());
                                }
                            }
                        });
                    if pick != self.docs[idx].id {
                        self.split = Some(pick);
                    }
                    if ui.small_button("×").on_hover_text("Close the second pane").clicked() {
                        self.split = None;
                        self.focus_pane = 0;
                    }
                } else {
                    ui.label(egui::RichText::new(self.docs[idx].title()).small().color(p[SUB1]));
                }
            });
        }
        let mut acts: Vec<EditorAction> = Vec::new();
        let mut nacts: Vec<crate::notebook_ui::NAction> = Vec::new();
        let mut jump = if self.cur() == idx { self.jump.take() } else { None };
        if self.docs[idx].notebook.is_some() {
            crate::notebook_ui::show(ui, &mut self.docs[idx], &mut self.s, &mut nacts, &mut self.nb_images);
        } else {
            editor::show(ui, &mut self.docs[idx], &mut self.s, &self.diags, &mut jump, &mut acts);
        }
        if jump.is_some() {
            self.jump = jump;
        }
        if ui.memory(|m| m.has_focus(self.docs[idx].editor_id())) {
            self.focus_pane = if pane == 1 && self.split.is_none() { 0 } else { pane };
        }
        for a in acts {
            self.editor_action(idx, a);
        }
        for a in nacts {
            match a {
                crate::notebook_ui::NAction::Focus => self.focus_pane = pane,
                crate::notebook_ui::NAction::RunCell(c) => {
                    if !self.running {
                        self.focus_pane = pane;
                        self.nb_run_until = Some(c);
                        self.start(ui.ctx(), Kind::Run);
                    }
                }
            }
        }
    }

    /// Two editors side by side with a draggable divider.
    fn split_view(&mut self, ui: &mut egui::Ui, right: usize) {
        let left = self.active.min(self.docs.len() - 1);
        if left == right {
            return;
        }
        let h = ui.available_height();
        let full = ui.available_width();
        let div = 6.0;
        let min = ((full - div) * 0.5).clamp(1.0, 80.0);
        let left_w = (full * self.split_ratio - div * 0.5).clamp(min, (full - div - min).max(min));
        let right_w = (full - left_w - div).max(min);
        let mut ratio = self.split_ratio;
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(left_w, h), egui::Layout::top_down(egui::Align::Min), |ui| {
                self.editor_pane(ui, left, 0, true);
            });
            let resp = ui.allocate_response(egui::vec2(div, h), egui::Sense::drag());
            if resp.hovered() || resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            let p = pal(self.s.flavor);
            ui.painter().vline(resp.rect.center().x, resp.rect.y_range(), egui::Stroke::new(1.0_f32, self.s.uc("border", p[S1])));
            if resp.dragged() && full > 0.0 {
                ratio = (ratio + resp.drag_delta().x / full).clamp(0.15, 0.85);
            }
            ui.allocate_ui_with_layout(egui::vec2(right_w, h), egui::Layout::top_down(egui::Align::Min), |ui| {
                self.editor_pane(ui, right, 1, true);
            });
        });
        self.split_ratio = ratio;
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll(ctx);
        self.poll_git();
        self.poll_todos();
        self.poll_dfd();
        self.apply_settings(ctx);
        self.apply_icon(ctx);
        self.paint_background(ctx);
        if self.workspace.is_some() && !self.git_busy {
            let on_git = self.s.show_explorer && self.left_tab == 1;
            let due = self.git_stale && (!self.git.checked || self.git.repo || on_git);
            let timer = on_git && self.git.repo && self.git_last.elapsed() > Duration::from_secs(6);
            if due || timer {
                self.git_stale = false;
                self.git_op(ctx, GitOp::Refresh);
            }
        }
        if self.s.show_explorer && self.left_tab == 1 {
            ctx.request_repaint_after(Duration::from_secs(2));
        }
        if !self.docs.is_empty() && self.active >= self.docs.len() {
            self.active = self.docs.len() - 1;
        }
        // offer to install missing tools once, when detection has finished
        if !self.setup_checked {
            let info = self.tools.lock().ok().and_then(|g| g.clone());
            if let Some(info) = info {
                self.setup_checked = true;
                if info.any_missing() && self.s.ask_setup {
                    self.setup_prompt = true;
                }
            }
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close && self.docs.iter().any(|d| d.dirty) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm = Some(Confirm::Quit);
        }
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for f in dropped {
            if let Some(p) = f.path {
                if p.is_dir() {
                    self.set_workspace(p);
                } else {
                    self.open_path(p);
                }
            }
        }
        let title = match self.docs.get(self.cur()) {
            Some(d) => format!("{}{} - Rupnow", d.title(), if d.dirty { " *" } else { "" }),
            None => "Rupnow".to_string(),
        };
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
        self.shortcuts(ctx);

        let p = pal(self.s.flavor);
        let side = self.s.fill(self.s.uc("sidebar", p[MANTLE]));
        self.menu_ui(ctx);
        egui::TopBottomPanel::bottom("status").exact_height(24.0).show(ctx, |ui| self.status_ui(ui));
        if self.s.show_console {
            egui::TopBottomPanel::bottom("console")
                .resizable(true)
                .default_height(220.0)
                .min_height(80.0)
                .frame(egui::Frame::none().fill(side).inner_margin(egui::Margin::same(8.0)))
                .show(ctx, |ui| self.console_ui(ui));
        }
        if self.s.show_explorer {
            egui::SidePanel::left("explorer")
                .resizable(true)
                .default_width(230.0)
                .min_width(120.0)
                .frame(egui::Frame::none().fill(side).inner_margin(egui::Margin::same(8.0)))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        for (i, n) in ["Files", "Git", "Plan"].iter().enumerate() {
                            if ui.selectable_label(self.left_tab == i as u8, *n).clicked() {
                                self.left_tab = i as u8;
                                if i == 1 {
                                    self.git_stale = true;
                                }
                            }
                        }
                    });
                    ui.separator();
                    match self.left_tab {
                        1 => self.git_panel(ui),
                        2 => self.plan_panel(ui),
                        _ => self.explorer_ui(ui),
                    }
                });
        }
        if self.show_custom {
            egui::SidePanel::right("customize")
                .resizable(true)
                .default_width(330.0)
                .frame(egui::Frame::none().fill(side).inner_margin(egui::Margin::same(10.0)))
                .show(ctx, |ui| self.customize_ui(ui));
        }
        let mut toggle: Option<usize> = None;
        let cur = self.cur();
        if self.show_preview {
            if let Some(d) = self.docs.get(cur) {
                if d.lang == Lang::Markdown {
                    egui::SidePanel::right("preview")
                        .resizable(true)
                        .default_width(440.0)
                        .frame(egui::Frame::none().fill(side).inner_margin(egui::Margin::same(12.0)))
                        .show(ctx, |ui| {
                            ui.label(egui::RichText::new("PREVIEW").small().strong().color(p[SUB0]));
                            ui.separator();
                            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                                toggle = crate::md_preview::show(ui, &d.text, &p, self.s.font_size);
                            });
                        });
                }
            }
        }
        if let Some(line) = toggle {
            if let Some(d) = self.docs.get_mut(cur) {
                d.text = crate::plan_ui::toggle_task(&d.text, line);
                d.dirty = true;
            }
        }
        let bg = self.s.editor_bg_color(&p);
        egui::CentralPanel::default().frame(egui::Frame::none().fill(self.s.fill(bg)).inner_margin(egui::Margin::same(8.0))).show(ctx, |ui| {
            if self.docs.is_empty() {
                self.welcome_ui(ui);
                return;
            }
            self.tabs_ui(ui);
            ui.separator();
            let right = self.split_index().filter(|j| *j != self.active);
            match right {
                None => {
                    let i = self.active.min(self.docs.len() - 1);
                    self.editor_pane(ui, i, 0, false);
                }
                Some(j) => self.split_view(ui, j),
            }
        });
        self.quick_open_ui(ctx);
        self.dialogs_ui(ctx);
        self.colors_ui(ctx);
        self.studio_ui(ctx);
        self.flow_window(ctx);
        self.dfd_window(ctx);
        self.diagram_window(ctx);
        self.git_diff_window(ctx);
    }
}
