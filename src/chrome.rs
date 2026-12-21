//! Menu bar, tabs, status bar, welcome screen and dialogs.
use crate::app::{App, Confirm};
use crate::run::Kind;
use crate::syntax::{highlight, Lang};
use crate::theme::*;
use eframe::egui::{self, Align, FontId, Layout, RichText};

impl App {
    pub(crate) fn menu_ui(&mut self, ctx: &egui::Context) {
        let p = pal(self.s.flavor);
        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.menu_button("File", |ui| {
                    ui.menu_button("New", |ui| {
                        for l in [Lang::Python, Lang::Rust, Lang::C, Lang::Cpp, Lang::HolyC, Lang::Markdown] {
                            if ui.button(format!("{} file", l.name())).clicked() {
                                self.new_doc(l);
                                ui.close_menu();
                            }
                        }
                    });
                    if ui.button("Open File...        Ctrl+O").clicked() {
                        ui.close_menu();
                        self.open_file_dialog();
                    }
                    if ui.button("Open Folder...  Ctrl+Shift+O").clicked() {
                        ui.close_menu();
                        self.open_folder_dialog();
                    }
                    if ui.button("Quick Open...       Ctrl+P").clicked() {
                        ui.close_menu();
                        self.start_quick_open();
                    }
                    ui.separator();
                    let has = !self.docs.is_empty();
                    let cur = self.cur();
                    if ui.add_enabled(has, egui::Button::new("Save                Ctrl+S")).clicked() {
                        ui.close_menu();
                        self.save_doc(cur, false);
                    }
                    if ui.add_enabled(has, egui::Button::new("Save As...   Ctrl+Shift+S")).clicked() {
                        ui.close_menu();
                        self.save_doc(cur, true);
                    }
                    if ui.add_enabled(has, egui::Button::new("Close Tab           Ctrl+W")).clicked() {
                        ui.close_menu();
                        self.request_close(cur);
                    }
                    ui.separator();
                    if ui.button("Quit").clicked() {
                        ui.close_menu();
                        if self.docs.iter().any(|d| d.dirty) {
                            self.confirm = Some(Confirm::Quit);
                        } else {
                            self.quit(ctx);
                        }
                    }
                });
                ui.menu_button("Run", |ui| {
                    let idle = !self.running;
                    if ui.add_enabled(idle, egui::Button::new("Run                    F5")).clicked() {
                        ui.close_menu();
                        self.start(ctx, Kind::Run);
                    }
                    if ui.add_enabled(idle, egui::Button::new("Build              Ctrl+B")).clicked() {
                        ui.close_menu();
                        self.start(ctx, Kind::Build);
                    }
                    if ui.add_enabled(idle, egui::Button::new("Check                  F6")).clicked() {
                        ui.close_menu();
                        self.start(ctx, Kind::Check);
                    }
                    if ui.add_enabled(self.running, egui::Button::new("Stop            Shift+F5")).clicked() {
                        ui.close_menu();
                        self.stop();
                    }
                });
                ui.menu_button("Tools", |ui| {
                    let idle = !self.running;
                    if ui.add_enabled(idle, egui::Button::new("Install missing toolchains")).clicked() {
                        ui.close_menu();
                        self.start(ctx, Kind::Install);
                    }
                    if ui.add_enabled(idle, egui::Button::new("Update all toolchains")).clicked() {
                        ui.close_menu();
                        self.start(ctx, Kind::Update);
                    }
                    if ui.button("Re-check toolchains").clicked() {
                        ui.close_menu();
                        self.refresh_tools(ctx);
                    }
                    if ui.add_enabled(idle, egui::Button::new("Install HolyC compiler (experimental)")).clicked() {
                        ui.close_menu();
                        self.start(ctx, Kind::InstallHolyC);
                    }
                    ui.separator();
                    if ui.button("Flowchart of this file...   Ctrl+Shift+F").clicked() {
                        ui.close_menu();
                        self.open_flow();
                    }
                    if ui.button("Project DFD (data flow)...   Ctrl+Shift+D").clicked() {
                        ui.close_menu();
                        self.open_dfd(ctx);
                    }
                    if ui.button("Diagram studio (flowchart / DFD / activity)...").clicked() {
                        ui.close_menu();
                        self.diagram_open = true;
                    }
                    if ui.button("Git panel                   Ctrl+Shift+G").clicked() {
                        ui.close_menu();
                        self.s.show_explorer = true;
                        self.left_tab = 1;
                        self.git_stale = true;
                    }
                    if ui.button("Project plan and notes").clicked() {
                        ui.close_menu();
                        self.s.show_explorer = true;
                        self.left_tab = 2;
                    }
                    ui.separator();
                    if ui.button("Export theme...").clicked() {
                        ui.close_menu();
                        self.export_dialog(true);
                    }
                    if ui.button("Export all settings...").clicked() {
                        ui.close_menu();
                        self.export_dialog(false);
                    }
                    if ui.button("Import settings or theme...").clicked() {
                        ui.close_menu();
                        self.import_dialog();
                    }
                });
                ui.menu_button("View", |ui| {
                    ui.checkbox(&mut self.s.show_explorer, "File explorer");
                    ui.checkbox(&mut self.s.show_console, "Console");
                    ui.checkbox(&mut self.s.show_gutter, "Line numbers");
                    ui.checkbox(&mut self.s.vim_mode, "Vim keybindings");
                    ui.checkbox(&mut self.show_preview, "Markdown preview");
                    let split_on = self.split.is_some();
                    if ui.add_enabled(self.docs.len() > 1, egui::Button::new(if split_on { "Close split view   Ctrl+\\" } else { "Split view         Ctrl+\\" })).clicked() {
                        ui.close_menu();
                        self.toggle_split();
                    }
                    if ui.button("Editor colors...").clicked() {
                        ui.close_menu();
                        self.show_colors = true;
                    }
                    if ui.button("Interface studio...").clicked() {
                        ui.close_menu();
                        self.show_studio = true;
                    }
                    if ui.button("Customize...      Ctrl+,").clicked() {
                        ui.close_menu();
                        self.show_custom = !self.show_custom;
                    }
                });
                ui.menu_button("Help", |ui| {
                    if ui.button("About Rupnow").clicked() {
                        ui.close_menu();
                        self.show_about = true;
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.selectable_label(self.show_custom, "Customize").clicked() {
                        self.show_custom = !self.show_custom;
                    }
                    if self.running {
                        if ui.add(egui::Button::new(RichText::new("Stop").color(p[BASE]).strong()).fill(self.s.uc("stop", p[RED]))).clicked() {
                            self.stop();
                        }
                        ui.spinner();
                    } else {
                        let lang = self.docs.get(self.cur()).map(|d| if d.is_cargo_toml() { Lang::Rust } else { d.lang }).unwrap_or(Lang::Text);
                        if ui.button("Check").clicked() {
                            self.start(ctx, Kind::Check);
                        }
                        if ui.button("Build").clicked() {
                            self.start(ctx, Kind::Build);
                        }
                        let is_nb = self.docs.get(self.cur()).map(|d| d.notebook.is_some()).unwrap_or(false);
                        let label = if is_nb {
                            "Run notebook  F5".to_string()
                        } else {
                            match lang {
                                Lang::Text | Lang::Data => "Run  F5".to_string(),
                                Lang::Markdown => "Preview  F5".to_string(),
                                _ => format!("Run {}  F5", lang.name()),
                            }
                        };
                        let run = egui::Button::new(RichText::new(label).color(p[BASE]).strong()).fill(self.s.uc("run", p[GREEN]));
                        if ui.add(run).on_hover_text("Build (if needed), install what is missing, and run").clicked() {
                            self.start(ctx, Kind::Run);
                        }
                    }
                });
            });
        });
    }

    pub(crate) fn tabs_ui(&mut self, ui: &mut egui::Ui) {
        let p = pal(self.s.flavor);
        let mut activate: Option<usize> = None;
        let mut close: Option<usize> = None;
        let split = self.split_index();
        ui.horizontal_wrapped(|ui| {
            for (i, d) in self.docs.iter().enumerate() {
                let sel = i == self.active;
                let in_split = split == Some(i);
                let name = format!("{}{}", d.title(), if d.dirty { " ●" } else { "" });
                let color = if sel { p[TEXT] } else if in_split { p[MAUVE] } else { p[SUB0] };
                let mut r = ui.selectable_label(sel, RichText::new(name).color(color));
                if in_split {
                    r = r.on_hover_text("Shown in the second pane");
                }
                if r.clicked() {
                    activate = Some(i);
                }
                if r.middle_clicked() {
                    close = Some(i);
                }
                if ui.small_button("×").clicked() {
                    close = Some(i);
                }
                ui.add_space(4.0);
            }
        });
        if let Some(i) = activate {
            if self.focus_pane == 1 && self.split.is_some() {
                self.assign_split(i);
            } else {
                self.set_active(i);
            }
        }
        if let Some(i) = close {
            self.request_close(i);
        }
    }

    pub(crate) fn status_ui(&mut self, ui: &mut egui::Ui) {
        let p = pal(self.s.flavor);
        let small = |t: String, c: egui::Color32| RichText::new(t).small().color(c);
        let info = self.tools.lock().ok().and_then(|g| g.clone());
        let ctx = ui.ctx().clone();
        ui.horizontal(|ui| {
            match &info {
                None => {
                    ui.label(small("checking toolchains...".into(), p[OV0]));
                }
                Some(t) => {
                    for (name, v) in [("Rust", &t.rust), ("C", &t.c), ("C++", &t.cpp), ("Python", &t.py), ("Git", &t.git)] {
                        match v {
                            Some(s) => ui.label(small(s.clone(), p[SUB0])),
                            None => ui.label(small(format!("{name}: not installed"), p[RED])),
                        };
                    }
                    if t.any_missing() && !self.running && ui.small_button("Install missing").clicked() {
                        self.start(&ctx, Kind::Install);
                    }
                }
            }
            if let Some(n) = self.notice_text() {
                ui.label(small(n.to_string(), p[YELLOW]));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(small(FLAVORS[self.s.flavor.min(FLAVORS.len() - 1)].to_string(), p[OV0]));
                if self.git.repo {
                    let dirty = self.git.changes.len();
                    let mut t = format!("git: {}", self.git.branch);
                    if self.git.ahead > 0 {
                        t.push_str(&format!(" ↑{}", self.git.ahead));
                    }
                    if self.git.behind > 0 {
                        t.push_str(&format!(" ↓{}", self.git.behind));
                    }
                    if dirty > 0 {
                        t.push_str(&format!(" *{dirty}"));
                    }
                    ui.label(small(t, p[MAUVE]));
                }
                if let Some(d) = self.docs.get(self.cur()) {
                    let nb = if d.notebook.is_some() { " (notebook)" } else { "" };
                    ui.label(small(format!("Ln {}, Col {}   {}{nb}", d.cur.0, d.cur.1, d.lang.name()), p[SUB0]));
                    if self.s.vim_mode {
                        let c = match d.vim.mode {
                            crate::vim::Mode::Insert => p[GREEN],
                            crate::vim::Mode::Normal => p[BLUE],
                            crate::vim::Mode::Command => p[YELLOW],
                            _ => p[MAUVE],
                        };
                        ui.label(RichText::new(d.vim.status()).small().strong().color(c));
                    }
                }
                if self.running {
                    ui.label(small(format!("{}...", self.job_label), p[YELLOW]));
                }
            });
        });
    }

    pub(crate) fn welcome_ui(&mut self, ui: &mut egui::Ui) {
        let p = pal(self.s.flavor);
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.14);
            if let Some(t) = &self.logo {
                ui.add(egui::Image::new(egui::load::SizedTexture::new(t.id(), egui::vec2(112.0, 112.0))));
            }
            ui.add_space(8.0);
            ui.label(RichText::new("Rupnow").size(32.0).strong().color(p[MAUVE]));
            ui.label(RichText::new("Rust, C and Python. One button.").color(p[SUB0]));
            ui.add_space(18.0);
            for l in [Lang::Python, Lang::Rust, Lang::C, Lang::Cpp, Lang::HolyC, Lang::Markdown] {
                if ui.add_sized([240.0, 30.0], egui::Button::new(format!("New {} file", l.name()))).clicked() {
                    self.new_doc(l);
                }
            }
            ui.add_space(6.0);
            if ui.add_sized([240.0, 30.0], egui::Button::new("Open Folder...")).clicked() {
                self.open_folder_dialog();
            }
            if ui.add_sized([240.0, 30.0], egui::Button::new("Open File...")).clicked() {
                self.open_file_dialog();
            }
            ui.add_space(18.0);
            ui.label(RichText::new("F5 run   Ctrl+B build   F6 check   Ctrl+P quick open   Ctrl+/ comment   right-click = colors").small().color(p[OV0]));
        });
    }

    pub(crate) fn dialogs_ui(&mut self, ctx: &egui::Context) {
        if let Some(c) = self.confirm {
            let what = match c {
                Confirm::CloseTab(i) => self.docs.get(i).map(|d| d.title()).unwrap_or_default(),
                Confirm::Quit => "your open files".to_string(),
            };
            egui::Window::new("Unsaved changes").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                ui.label(format!("Save changes to {what}?"));
                ui.horizontal(|ui| {
                    if ui.button("Save").clicked() {
                        match c {
                            Confirm::CloseTab(i) => {
                                if self.save_doc(i, false) {
                                    self.confirm = None;
                                    self.close_tab(i);
                                }
                            }
                            Confirm::Quit => {
                                if self.save_all() {
                                    self.confirm = None;
                                    self.quit(ctx);
                                }
                            }
                        }
                    }
                    if ui.button("Discard").clicked() {
                        self.confirm = None;
                        match c {
                            Confirm::CloseTab(i) => {
                                if let Some(d) = self.docs.get_mut(i) {
                                    d.dirty = false;
                                }
                                self.close_tab(i);
                            }
                            Confirm::Quit => {
                                for d in self.docs.iter_mut() {
                                    d.dirty = false;
                                }
                                self.quit(ctx);
                            }
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        self.confirm = None;
                    }
                });
            });
        }
        if self.setup_prompt {
            let info = self.tools.lock().ok().and_then(|g| g.clone()).unwrap_or_default();
            let mut names: Vec<&str> = Vec::new();
            if info.rust.is_none() {
                names.push("Rust");
            }
            if info.c.is_none() || info.cpp.is_none() {
                names.push("a C/C++ compiler");
            }
            if info.py.is_none() {
                names.push("Python");
            }
            if info.git.is_none() {
                names.push("Git");
            }
            egui::Window::new("Set up toolchains").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                ui.label(format!("Rupnow could not find {}.", names.join(", ")));
                ui.label("It can download and install them now (a system password prompt may appear on Linux).");
                ui.horizontal(|ui| {
                    if ui.button("Install now").clicked() {
                        self.setup_prompt = false;
                        self.start(ctx, Kind::Install);
                    }
                    if ui.button("Not now").clicked() {
                        self.setup_prompt = false;
                    }
                    if ui.button("Don't ask again").clicked() {
                        self.setup_prompt = false;
                        self.s.ask_setup = false;
                    }
                });
            });
        }
        if self.show_about {
            let mut open = true;
            egui::Window::new("About Rupnow").open(&mut open).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                ui.label(format!("Rupnow {}", env!("CARGO_PKG_VERSION")));
                ui.label("A light, fast editor for Rust, C and Python.");
                ui.label("Themes: Catppuccin, Bloomberg, NASA, TradingView.");
            });
            if !open {
                self.show_about = false;
            }
        }
    }

    /// Floating "Editor colors" window: live preview + a picker for every syntax color.
    pub(crate) fn colors_ui(&mut self, ctx: &egui::Context) {
        if !self.show_colors {
            return;
        }
        let p = pal(self.s.flavor);
        let cols = self.s.tok_colors(&p);
        let mut open = true;
        egui::Window::new("Editor colors").open(&mut open).default_width(440.0).show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Theme");
                for (i, n) in FLAVORS.iter().enumerate() {
                    if ui.selectable_label(self.s.flavor == i, *n).clicked() {
                        self.s.flavor = i;
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label("Background");
                for (i, n) in ["Base", "Mantle", "Crust"].iter().enumerate() {
                    if ui.selectable_label(self.s.editor_bg == i, *n).clicked() {
                        self.s.editor_bg = i;
                    }
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Preview");
                for l in [Lang::Rust, Lang::C, Lang::Cpp, Lang::HolyC, Lang::Python, Lang::Markdown, Lang::Data] {
                    if ui.selectable_label(self.colors_lang == l, l.name()).clicked() {
                        self.colors_lang = l;
                    }
                }
            });
            let font = FontId::monospace((self.s.font_size - 1.0).max(8.0));
            let job = highlight(self.colors_lang, sample(self.colors_lang), &font, font.size * 1.3, &cols, p[TEXT]);
            egui::Frame::none().fill(self.s.editor_bg_color(&p)).rounding(6.0).inner_margin(10.0).show(ui, |ui| {
                ui.add(egui::Label::new(job).selectable(false));
            });
            ui.separator();
            egui::Grid::new("rupnow_token_colors").num_columns(3).spacing([14.0, 6.0]).show(ui, |ui| {
                for (i, (name, _)) in TOKS.iter().enumerate() {
                    let c = cols[i];
                    let mut rgb = [c.r(), c.g(), c.b()];
                    ui.label(RichText::new(*name).color(c));
                    if ui.color_edit_button_srgb(&mut rgb).changed() {
                        self.s.syn.insert(name.to_string(), rgb);
                    }
                    if self.s.syn.contains_key(*name) {
                        if ui.small_button("reset").clicked() {
                            self.s.syn.remove(*name);
                        }
                    } else {
                        ui.label("");
                    }
                    ui.end_row();
                }
            });
            ui.add_space(4.0);
            if ui.button("Reset all syntax colors").clicked() {
                self.s.syn.clear();
            }
            ui.label(RichText::new("Tip: right-click any code in the editor to change the color of that exact token.").small().color(p[OV0]));
        });
        if !open {
            self.show_colors = false;
        }
    }
}

impl App {
    /// "Interface studio": colors for every part of the UI, layout, background image, app icon, backup.
    pub(crate) fn studio_ui(&mut self, ctx: &egui::Context) {
        if !self.show_studio {
            return;
        }
        let p = pal(self.s.flavor);
        let mut open = true;
        egui::Window::new("Interface studio").open(&mut open).default_width(440.0).default_height(560.0).show(ctx, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                egui::CollapsingHeader::new("Colors of every part").default_open(true).show(ui, |ui| {
                    egui::Grid::new("rupnow_ui_colors").num_columns(3).spacing([12.0, 6.0]).show(ui, |ui| {
                        for (key, label, idx) in UI_PARTS.iter() {
                            let c = self.s.uc(key, p[*idx]);
                            let mut rgb = [c.r(), c.g(), c.b()];
                            ui.label(*label);
                            if ui.color_edit_button_srgb(&mut rgb).changed() {
                                self.s.ui.insert(key.to_string(), rgb);
                            }
                            if self.s.ui.contains_key(*key) {
                                if ui.small_button("reset").clicked() {
                                    self.s.ui.remove(*key);
                                }
                            } else {
                                ui.label("");
                            }
                            ui.end_row();
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Accent");
                        let c = self.s.accent_color(&p);
                        let mut rgb = [c.r(), c.g(), c.b()];
                        if ui.color_edit_button_srgb(&mut rgb).changed() {
                            self.s.custom_accent = Some(rgb);
                        }
                        if self.s.custom_accent.is_some() && ui.small_button("reset").clicked() {
                            self.s.custom_accent = None;
                        }
                    });
                    if ui.button("Reset all interface colors").clicked() {
                        self.s.ui.clear();
                    }
                });
                egui::CollapsingHeader::new("Layout and text").default_open(false).show(ui, |ui| {
                    ui.add(egui::Slider::new(&mut self.s.ui_spacing, 0.6..=2.0).text("spacing"));
                    ui.add(egui::Slider::new(&mut self.s.border_width, 0.0..=3.0).text("border width"));
                    ui.add(egui::Slider::new(&mut self.s.rounding, 0.0..=16.0).text("corner rounding"));
                    ui.add(egui::Slider::new(&mut self.s.ui_scale, 0.7..=1.6).text("interface scale"));
                    ui.add(egui::Slider::new(&mut self.s.ui_font_size, 10.0..=22.0).text("interface font size"));
                    ui.add(egui::Slider::new(&mut self.s.font_size, 9.0..=30.0).text("editor font size"));
                    ui.add(egui::Slider::new(&mut self.s.line_height, 1.0..=2.0).text("editor line height"));
                });
                egui::CollapsingHeader::new("Background image").default_open(true).show(ui, |ui| {
                    ui.label(egui::RichText::new("PNG or JPEG. Panels become translucent so the picture shows through.").small().color(p[OV0]));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.s.bg_image).hint_text("path to an image").desired_width(ui.available_width() - 150.0));
                        if ui.button("Browse...").clicked() {
                            if let Some(f) = rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg"]).pick_file() {
                                self.s.bg_image = f.to_string_lossy().to_string();
                            }
                        }
                        if ui.button("Clear").clicked() {
                            self.s.bg_image.clear();
                        }
                    });
                    ui.add(egui::Slider::new(&mut self.s.bg_opacity, 0.0..=1.0).text("image strength"));
                    ui.add(egui::Slider::new(&mut self.s.panel_alpha, 0.2..=1.0).text("panel opacity"));
                    ui.horizontal(|ui| {
                        ui.label("Fit");
                        for (i, n) in ["Cover", "Contain", "Stretch"].iter().enumerate() {
                            if ui.selectable_label(self.s.bg_fit == i, *n).clicked() {
                                self.s.bg_fit = i;
                            }
                        }
                    });
                });
                egui::CollapsingHeader::new("App icon").default_open(false).show(ui, |ui| {
                    ui.label(egui::RichText::new("Changes the window and taskbar icon now. The .exe file icon and the Linux launcher icon are set when you build or install.").small().color(p[OV0]));
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.s.app_icon).hint_text("path to a PNG / JPEG").desired_width(ui.available_width() - 150.0));
                        if ui.button("Browse...").clicked() {
                            if let Some(f) = rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg"]).pick_file() {
                                self.s.app_icon = f.to_string_lossy().to_string();
                            }
                        }
                        if ui.button("Default").clicked() {
                            self.s.app_icon.clear();
                        }
                    });
                });
                egui::CollapsingHeader::new("Backup and share").default_open(false).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Export theme...").clicked() {
                            self.export_dialog(true);
                        }
                        if ui.button("Export all settings...").clicked() {
                            self.export_dialog(false);
                        }
                        if ui.button("Import...").clicked() {
                            self.import_dialog();
                        }
                        if ui.button("Copy theme JSON").clicked() {
                            ui.ctx().copy_text(crate::settings_io::export_json(&self.s, true));
                            self.notice("Theme copied to the clipboard".to_string());
                        }
                    });
                });
                ui.add_space(6.0);
                if ui.button("Reset the whole look to Catppuccin Mocha").clicked() {
                    let keep = self.s.clone();
                    self.s = crate::settings::Settings {
                        rustc: keep.rustc,
                        cargo: keep.cargo,
                        c_compiler: keep.c_compiler,
                        cpp_compiler: keep.cpp_compiler,
                        py_interpreter: keep.py_interpreter,
                        holyc_compiler: keep.holyc_compiler,
                        workspace: keep.workspace,
                        vim_mode: keep.vim_mode,
                        ..crate::settings::Settings::default()
                    };
                }
            });
        });
        if !open {
            self.show_studio = false;
        }
    }
}

fn sample(l: Lang) -> &'static str {
    match l {
        Lang::Rust => "// a Rust sample\n#[derive(Debug)]\nstruct Point<'a> { name: &'a str, x: f64 }\n\nfn main() {\n    let p = Point { name: \"origin\", x: 0.5 };\n    println!(\"{:?} {}\", p, 42 + 1);\n}\n",
        Lang::C => "// a C sample\n#include <stdio.h>\n#define MAX 10\n\ntypedef struct { int id; } Item;\n\nint main(void) {\n    Item it = { 3 };\n    printf(\"%d\\n\", it.id + MAX);\n    return 0;\n}\n",
        Lang::Cpp => "// a C++ sample\n#include <vector>\n\nclass Shape {\npublic:\n    virtual double area() const = 0;\n};\n\nint main() {\n    std::vector<int> v{1, 2, 3};\n    return static_cast<int>(v.size());\n}\n",
        Lang::Python => "# a Python sample\nimport os\n\n@staticmethod\ndef greet(name: str, n=3):\n    \"\"\"Say hi.\"\"\"\n    return f\"hi {name}\" * n if self else None\n",
        Lang::Markdown => "# Heading\n\nSome **bold**, *italic* and `code`, a [link](https://x.y).\n\n- item one\n> a quote\n\n```c\nint x;\n```\n",
        Lang::HolyC => "// a HolyC sample\nclass Point\n{\n  I64 x, y;\n};\n\nU0 Main()\n{\n  Point p;\n  p.x = 3;\n  \"x = %d\\n\", p.x;\n}\nMain;\n",
        Lang::Data => "# a data / config sample\n[server]\nname = \"demo\"\nport = 8080\nenabled = true\n\n3 14\n1 2 3\n",
        Lang::Text => "plain text\n",
    }
}
