//! Menu bar, tabs, status bar, welcome screen and dialogs.
use crate::app::{App, Confirm};
use crate::run::Kind;
use crate::syntax::Lang;
use crate::theme::*;
use eframe::egui::{self, Align, Layout, RichText};

impl App {
    pub(crate) fn menu_ui(&mut self, ctx: &egui::Context) {
        let p = pal(self.s.flavor);
        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.menu_button("File", |ui| {
                    ui.menu_button("New", |ui| {
                        for l in [Lang::Python, Lang::Rust, Lang::C] {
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
                    let cur = self.active.min(self.docs.len().saturating_sub(1));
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
                });
                ui.menu_button("View", |ui| {
                    ui.checkbox(&mut self.s.show_explorer, "File explorer");
                    ui.checkbox(&mut self.s.show_console, "Console");
                    ui.checkbox(&mut self.s.show_gutter, "Line numbers");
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
                        if ui.add(egui::Button::new(RichText::new("Stop").color(p[BASE]).strong()).fill(p[RED])).clicked() {
                            self.stop();
                        }
                        ui.spinner();
                    } else {
                        let lang = self.docs.get(self.active).map(|d| if d.is_cargo_toml() { Lang::Rust } else { d.lang }).unwrap_or(Lang::Text);
                        if ui.button("Check").clicked() {
                            self.start(ctx, Kind::Check);
                        }
                        if ui.button("Build").clicked() {
                            self.start(ctx, Kind::Build);
                        }
                        let label = if lang == Lang::Text { "Run  F5".to_string() } else { format!("Run {}  F5", lang.name()) };
                        let run = egui::Button::new(RichText::new(label).color(p[BASE]).strong()).fill(p[GREEN]);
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
        ui.horizontal_wrapped(|ui| {
            for (i, d) in self.docs.iter().enumerate() {
                let sel = i == self.active;
                let name = format!("{}{}", d.title(), if d.dirty { " ●" } else { "" });
                let color = if sel { p[TEXT] } else { p[SUB0] };
                let r = ui.selectable_label(sel, RichText::new(name).color(color));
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
            self.active = i;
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
                    for (name, v) in [("Rust", &t.rust), ("C", &t.c), ("Python", &t.py)] {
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
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(small(format!("Catppuccin {}", FLAVORS[self.s.flavor.min(3)]), p[OV0]));
                if let Some(d) = self.docs.get(self.active) {
                    ui.label(small(format!("Ln {}, Col {}   {}", d.cur.0, d.cur.1, d.lang.name()), p[SUB0]));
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
            for l in [Lang::Python, Lang::Rust, Lang::C] {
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
            ui.label(RichText::new("F5 run   Ctrl+B build   F6 check   Ctrl+P quick open   Ctrl+/ comment").small().color(p[OV0]));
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
            if info.c.is_none() {
                names.push("a C compiler");
            }
            if info.py.is_none() {
                names.push("Python");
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
                ui.label("Theme: Catppuccin.");
            });
            if !open {
                self.show_about = false;
            }
        }
    }
}
