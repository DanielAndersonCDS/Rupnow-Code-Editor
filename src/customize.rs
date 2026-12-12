//! Customize panel (theme, fonts, editor, toolchain options).
use crate::app::App;
use crate::settings::Settings;
use crate::theme::*;
use eframe::egui::{self, Stroke};
use std::path::Path;

impl App {
    pub(crate) fn customize_ui(&mut self, ui: &mut egui::Ui) {
        let p = pal(self.s.flavor);
        ui.horizontal(|ui| {
            ui.heading("Customize");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Reset all").clicked() {
                    let keep = (self.s.rustc.clone(), self.s.cargo.clone(), self.s.c_compiler.clone(), self.s.py_interpreter.clone(), self.s.workspace.clone());
                    self.s = Settings { rustc: keep.0, cargo: keep.1, c_compiler: keep.2, py_interpreter: keep.3, workspace: keep.4, ..Settings::default() };
                }
            });
        });
        ui.separator();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            egui::CollapsingHeader::new("Theme").default_open(true).show(ui, |ui| {
                egui::ComboBox::from_label("Flavor").selected_text(format!("Catppuccin {}", FLAVORS[self.s.flavor.min(3)])).show_ui(ui, |ui| {
                    for (i, f) in FLAVORS.iter().enumerate() {
                        ui.selectable_value(&mut self.s.flavor, i, format!("Catppuccin {f}"));
                    }
                });
                egui::ComboBox::from_label("Editor background").selected_text(["Base", "Mantle", "Crust"][self.s.editor_bg.min(2)]).show_ui(ui, |ui| {
                    for (i, f) in ["Base", "Mantle", "Crust"].iter().enumerate() {
                        ui.selectable_value(&mut self.s.editor_bg, i, *f);
                    }
                });
                ui.label("Accent color");
                ui.horizontal_wrapped(|ui| {
                    for i in 0..14 {
                        let (rect, resp) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::click());
                        ui.painter().rect_filled(rect, self.s.rounding.min(8.0), p[i]);
                        if self.s.custom_accent.is_none() && self.s.accent == i {
                            ui.painter().rect_stroke(rect.expand(2.0), self.s.rounding.min(8.0), Stroke::new(2.0, p[TEXT]));
                        }
                        if resp.on_hover_text(NAMES[i]).clicked() {
                            self.s.accent = i;
                            self.s.custom_accent = None;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    let mut c = self.s.custom_accent.unwrap_or_else(|| {
                        let a = p[self.s.accent.min(13)];
                        [a.r(), a.g(), a.b()]
                    });
                    if ui.color_edit_button_srgb(&mut c).changed() {
                        self.s.custom_accent = Some(c);
                    }
                    ui.label("Custom accent");
                });
                ui.add(egui::Slider::new(&mut self.s.rounding, 0.0..=16.0).text("Corner rounding"));
            });
            egui::CollapsingHeader::new("Fonts").default_open(true).show(ui, |ui| {
                egui::ComboBox::from_label("Editor font")
                    .selected_text(["JetBrains Mono (default)", "Built-in monospace", "Custom .ttf/.otf"][self.s.font_choice.min(2)])
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.s.font_choice, 0, "JetBrains Mono (default)");
                        ui.selectable_value(&mut self.s.font_choice, 1, "Built-in monospace");
                        ui.selectable_value(&mut self.s.font_choice, 2, "Custom .ttf/.otf");
                    });
                if self.s.font_choice == 2 {
                    ui.horizontal(|ui| {
                        if ui.button("Choose font file…").clicked() {
                            if let Some(f) = rfd::FileDialog::new().add_filter("Fonts", &["ttf", "otf"]).pick_file() {
                                self.s.custom_font = f.to_string_lossy().to_string();
                            }
                        }
                        ui.label(Path::new(&self.s.custom_font).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or("none".into()));
                    });
                }
                ui.add(egui::Slider::new(&mut self.s.font_size, 8.0..=36.0).text("Editor size"));
                ui.add(egui::Slider::new(&mut self.s.line_height, 1.0..=2.2).text("Line height"));
                ui.add(egui::Slider::new(&mut self.s.ui_font_size, 10.0..=24.0).text("UI size"));
                ui.checkbox(&mut self.s.ui_mono, "Use editor font family for the UI");
                ui.add(egui::Slider::new(&mut self.s.ui_scale, 0.7..=2.0).text("UI scale"));
            });
            egui::CollapsingHeader::new("Editor").default_open(false).show(ui, |ui| {
                ui.checkbox(&mut self.s.show_gutter, "Line numbers");
                ui.checkbox(&mut self.s.highlight_line, "Highlight current line");
                ui.checkbox(&mut self.s.auto_indent, "Auto-indent on Enter");
                ui.checkbox(&mut self.s.autofill, "Autofill: auto-close brackets/quotes, Tab snippets (typedef, for, def ...)");
                ui.checkbox(&mut self.s.vim_mode, "Vim keybindings (Esc / Ctrl+[ to leave insert mode, :w :q :wq)");
                if ui.button("Editor colors...").clicked() {
                    self.show_colors = true;
                }
                if ui.button("Interface studio (backgrounds, icon, every part)...").clicked() {
                    self.show_studio = true;
                }
                ui.checkbox(&mut self.s.show_console, "Show console panel");
                ui.checkbox(&mut self.s.show_explorer, "Show file explorer");
                ui.add(egui::Slider::new(&mut self.s.tab_width, 2..=8).text("Tab width"));
            });
            egui::CollapsingHeader::new("Syntax colors").default_open(false).show(ui, |ui| {
                let cols = self.s.tok_colors(&p);
                for (i, (name, _)) in TOKS.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let mut c = [cols[i].r(), cols[i].g(), cols[i].b()];
                        if ui.color_edit_button_srgb(&mut c).changed() {
                            self.s.syn.insert(name.to_string(), c);
                        }
                        ui.label(*name);
                        if self.s.syn.contains_key(*name) && ui.small_button("reset").clicked() {
                            self.s.syn.remove(*name);
                        }
                    });
                }
            });
            egui::CollapsingHeader::new("Toolchains").default_open(false).show(ui, |ui| {
                ui.checkbox(&mut self.s.auto_toolchains, "Install a missing compiler/interpreter automatically when I press Run");
                ui.checkbox(&mut self.s.ask_setup, "Offer to install missing tools at startup");
                ui.label("Use Tools > Update all toolchains to update Rust, GCC and Python.");
                ui.checkbox(&mut self.s.auto_stdin_file, "Feed <name>.in / input.txt (next to the program) to its stdin");
                ui.label("Program arguments (all languages)");
                ui.text_edit_singleline(&mut self.s.args);
            });
            egui::CollapsingHeader::new("Rust").default_open(false).show(ui, |ui| {
                egui::ComboBox::from_label("Edition").selected_text(self.s.edition.clone()).show_ui(ui, |ui| {
                    for e in ["2015", "2018", "2021", "2024"] {
                        ui.selectable_value(&mut self.s.edition, e.to_string(), e);
                    }
                });
                ui.checkbox(&mut self.s.release, "Optimized build (opt-level 3 / --release)");
                ui.label("Extra rustc flags");
                ui.text_edit_singleline(&mut self.s.rust_flags);
                ui.label("rustc path (blank = auto)");
                ui.text_edit_singleline(&mut self.s.rustc);
                ui.label("cargo path (blank = auto)");
                ui.text_edit_singleline(&mut self.s.cargo);
            });
            egui::CollapsingHeader::new("C").default_open(false).show(ui, |ui| {
                egui::ComboBox::from_label("Standard").selected_text(self.s.c_std.clone()).show_ui(ui, |ui| {
                    for e in ["c99", "gnu99", "c11", "gnu11", "c17", "gnu17", "c2x"] {
                        ui.selectable_value(&mut self.s.c_std, e.to_string(), e);
                    }
                });
                egui::ComboBox::from_label("Optimization").selected_text(format!("-O{}", self.s.c_opt.min(3))).show_ui(ui, |ui| {
                    for i in 0..4usize {
                        ui.selectable_value(&mut self.s.c_opt, i, format!("-O{i}"));
                    }
                });
                ui.checkbox(&mut self.s.c_debug, "Debug info (-g)");
                ui.checkbox(&mut self.s.c_unbuffered, "Unbuffered output when running (prompts show immediately)");
                ui.label("Extra compiler flags");
                ui.text_edit_singleline(&mut self.s.c_flags);
                ui.label("Compiler path or folder (blank = auto)");
                ui.text_edit_singleline(&mut self.s.c_compiler);
            });
            egui::CollapsingHeader::new("C++").default_open(false).show(ui, |ui| {
                egui::ComboBox::from_label("C++ standard").selected_text(self.s.cpp_std.clone()).show_ui(ui, |ui| {
                    for e in ["gnu++11", "gnu++14", "gnu++17", "gnu++20", "gnu++23", "c++17", "c++20"] {
                        ui.selectable_value(&mut self.s.cpp_std, e.to_string(), e);
                    }
                });
                ui.label("Uses the optimization, debug and flag options from the C section.");
                ui.label("C++ compiler path or folder (blank = auto)");
                ui.text_edit_singleline(&mut self.s.cpp_compiler);
            });
            egui::CollapsingHeader::new("HolyC").default_open(false).show(ui, |ui| {
                ui.label("Compiled with holyc-lang's `hcc` (Linux/macOS).");
                ui.label("hcc path (blank = auto)");
                ui.text_edit_singleline(&mut self.s.holyc_compiler);
                ui.label("Extra hcc flags");
                ui.text_edit_singleline(&mut self.s.holyc_flags);
                if ui.add_enabled(!self.running, egui::Button::new("Install HolyC compiler (experimental)")).clicked() {
                    let ctx = ui.ctx().clone();
                    self.start(&ctx, crate::run::Kind::InstallHolyC);
                }
            });
            egui::CollapsingHeader::new("Backup & share").default_open(false).show(ui, |ui| {
                ui.label("Save your look (colors, fonts, backgrounds) or every setting to a JSON file, and load it on another PC.");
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
                });
            });
            egui::CollapsingHeader::new("Python").default_open(false).show(ui, |ui| {
                ui.checkbox(&mut self.s.py_auto_install, "Create a virtualenv and pip-install imports automatically");
                ui.checkbox(&mut self.s.py_shared_env, "Always use one shared environment (instead of .venv per project)");
                ui.label("Python path (blank = auto)");
                ui.text_edit_singleline(&mut self.s.py_interpreter);
            });
        });
    }
}
