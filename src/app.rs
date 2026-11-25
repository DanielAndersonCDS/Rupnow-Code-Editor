//! Application state: tabs, workspace, running jobs, and the per-frame update.
use crate::console::Console;
use crate::doc::Doc;
use crate::editor;
use crate::explorer::{Entry, QuickOpen};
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
use std::time::Instant;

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
    pub(crate) active: usize,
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
    pub(crate) confirm: Option<Confirm>,
    allow_close: bool,
    pub(crate) jump: Option<(usize, usize)>,
    pub(crate) tools: Arc<Mutex<Option<ToolInfo>>>,
    setup_checked: bool,
    pub(crate) setup_prompt: bool,
    pub(crate) logo: Option<egui::TextureHandle>,
    last_title: String,
}

fn load_logo(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(include_bytes!("../assets/icon.png")).ok()?.into_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let ci = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    Some(ctx.load_texture("rupnow_logo", ci, egui::TextureOptions::LINEAR))
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, args: Vec<PathBuf>) -> Self {
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        let s = settings::load();
        let mut app = App {
            saved: s.clone(),
            s,
            applied: None,
            docs: Vec::new(),
            active: 0,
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
            confirm: None,
            allow_close: false,
            jump: None,
            tools: Arc::new(Mutex::new(None)),
            setup_checked: false,
            setup_prompt: false,
            logo: load_logo(&cc.egui_ctx),
            last_title: String::new(),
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
    }

    pub(crate) fn open_path(&mut self, path: PathBuf) {
        let path = if path.is_relative() { std::env::current_dir().map(|d| d.join(&path)).unwrap_or(path) } else { path };
        if let Some(i) = self.docs.iter().position(|d| d.path.as_ref() == Some(&path)) {
            self.active = i;
            return;
        }
        let id = self.next_id();
        match Doc::open(id, path.clone()) {
            Ok(d) => {
                self.docs.push(d);
                self.active = self.docs.len() - 1;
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
        let doc = &mut self.docs[idx];
        let data = if doc.crlf { doc.text.replace('\n', "\r\n") } else { doc.text.clone() };
        match std::fs::write(&path, data) {
            Ok(_) => {
                let lang = Lang::from_path(&path);
                doc.path = Some(path);
                if lang != Lang::Text {
                    doc.lang = lang;
                }
                doc.dirty = false;
                self.tree_cache.clear();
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
        if i < self.docs.len() {
            self.docs.remove(i);
            if self.active > i || self.active >= self.docs.len() {
                self.active = self.active.saturating_sub(1);
            }
        }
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
        let (lang, file, label) = match kind {
            Kind::Install => (Lang::Text, PathBuf::new(), "Installing toolchains".to_string()),
            Kind::Update => (Lang::Text, PathBuf::new(), "Updating toolchains".to_string()),
            _ => {
                if self.docs.is_empty() {
                    self.console.line(Level::Info, "Open or create a file first.");
                    return;
                }
                self.active = self.active.min(self.docs.len() - 1);
                // save everything that has a file, so multi-file projects build with current edits
                for i in 0..self.docs.len() {
                    if self.docs[i].dirty && self.docs[i].path.is_some() {
                        self.save_doc(i, false);
                    }
                }
                let idx = self.active;
                let d = &mut self.docs[idx];
                let lang = if d.is_cargo_toml() { Lang::Rust } else { d.lang };
                let file = match d.path.clone() {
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
                let verb = match kind {
                    Kind::Run => "Running",
                    Kind::Build => "Building",
                    _ => "Checking",
                };
                (lang, file.clone(), format!("{verb} {}", d.title()))
            }
        };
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
        let runner = Runner { tx, ctx: ctx.clone(), child: self.child.clone(), stdin: self.stdin.clone(), cancel: self.cancel.clone() };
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
            if matches!(self.job_kind, Kind::Install | Kind::Update) {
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
            ]
        });
        let has = !self.docs.is_empty();
        let cur = self.active.min(self.docs.len().saturating_sub(1));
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
        if k[15] && self.docs.len() > 1 {
            self.active = (cur + 1) % self.docs.len();
        }
        if k[16] && self.docs.len() > 1 {
            self.active = (cur + self.docs.len() - 1) % self.docs.len();
        }
        if k[17] {
            self.s.font_size = 15.0;
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll(ctx);
        self.apply_settings(ctx);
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
        let title = match self.docs.get(self.active) {
            Some(d) => format!("{}{} - Rupnow", d.title(), if d.dirty { " *" } else { "" }),
            None => "Rupnow".to_string(),
        };
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
        self.shortcuts(ctx);

        let p = pal(self.s.flavor);
        self.menu_ui(ctx);
        egui::TopBottomPanel::bottom("status").exact_height(24.0).show(ctx, |ui| self.status_ui(ui));
        if self.s.show_console {
            egui::TopBottomPanel::bottom("console")
                .resizable(true)
                .default_height(220.0)
                .min_height(80.0)
                .frame(egui::Frame::none().fill(p[MANTLE]).inner_margin(egui::Margin::same(8.0)))
                .show(ctx, |ui| self.console_ui(ui));
        }
        if self.s.show_explorer {
            egui::SidePanel::left("explorer")
                .resizable(true)
                .default_width(230.0)
                .min_width(120.0)
                .frame(egui::Frame::none().fill(p[MANTLE]).inner_margin(egui::Margin::same(8.0)))
                .show(ctx, |ui| self.explorer_ui(ui));
        }
        if self.show_custom {
            egui::SidePanel::right("customize")
                .resizable(true)
                .default_width(330.0)
                .frame(egui::Frame::none().fill(p[MANTLE]).inner_margin(egui::Margin::same(10.0)))
                .show(ctx, |ui| self.customize_ui(ui));
        }
        let bg = self.s.editor_bg_color(&p);
        egui::CentralPanel::default().frame(egui::Frame::none().fill(bg).inner_margin(egui::Margin::same(8.0))).show(ctx, |ui| {
            if self.docs.is_empty() {
                self.welcome_ui(ui);
                return;
            }
            self.tabs_ui(ui);
            ui.separator();
            let i = self.active.min(self.docs.len() - 1);
            editor::show(ui, &mut self.docs[i], &self.s, &self.diags, &mut self.jump);
        });
        self.quick_open_ui(ctx);
        self.dialogs_ui(ctx);
    }
}
