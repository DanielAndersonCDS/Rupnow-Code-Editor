//! Output / Problems panel and the line model behind it.
use crate::app::App;
use crate::run::Level;
use crate::theme::*;
use eframe::egui::{self, Align, FontId, Layout, RichText};
use std::io::Write;

#[derive(Default)]
pub struct Console {
    pub lines: Vec<(Level, String)>,
    open: Option<Level>,
}

impl Console {
    pub fn clear(&mut self) {
        self.lines.clear();
        self.open = None;
    }
    /// Add complete line(s).
    pub fn line(&mut self, lvl: Level, text: impl Into<String>) {
        self.open = None;
        let t: String = text.into();
        for l in t.split('\n') {
            self.lines.push((lvl, l.trim_end_matches('\r').to_string()));
        }
        self.trim();
    }
    /// Add a raw chunk from a process: it may end mid-line (a prompt), and continues that line next time.
    pub fn text(&mut self, lvl: Level, s: &str) {
        if s.is_empty() {
            return;
        }
        let ends_nl = s.ends_with('\n');
        let body = if ends_nl { &s[..s.len() - 1] } else { s };
        let mut first = true;
        for part in body.split('\n') {
            let part = part.trim_end_matches('\r');
            if first && self.open == Some(lvl) && !self.lines.is_empty() {
                if let Some(last) = self.lines.last_mut() {
                    last.1.push_str(part);
                }
            } else {
                self.lines.push((lvl, part.to_string()));
            }
            first = false;
        }
        self.open = if ends_nl { None } else { Some(lvl) };
        self.trim();
    }
    pub fn dump(&self) -> String {
        self.lines.iter().map(|l| l.1.as_str()).collect::<Vec<_>>().join("\n")
    }
    fn trim(&mut self) {
        if self.lines.len() > 20_000 {
            self.lines.drain(0..5_000);
        }
    }
}

fn level_color(l: Level, p: &Pal) -> egui::Color32 {
    match l {
        Level::Out => p[TEXT],
        Level::Err | Level::Fail => p[RED],
        Level::Info => p[OV0],
        Level::Warn => p[YELLOW],
        Level::Note => p[TEAL],
        Level::Ok => p[GREEN],
    }
}

impl App {
    pub(crate) fn console_ui(&mut self, ui: &mut egui::Ui) {
        let p = pal(self.s.flavor);
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.tab, 0u8, "Output");
            ui.selectable_value(&mut self.tab, 1u8, format!("Problems ({})", self.diags.len()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button("Clear").clicked() {
                    self.console.clear();
                    self.diags.clear();
                }
                if ui.small_button("Copy").clicked() {
                    ui.ctx().copy_text(self.console.dump());
                }
            });
        });
        ui.separator();
        if self.tab == 0 {
            let font = FontId::monospace((self.s.font_size - 1.0).max(8.0));
            let rh = ui.fonts(|f| f.row_height(&font));
            let n = self.console.lines.len();
            let reserve = if self.running { 34.0 } else { 0.0 };
            egui::ScrollArea::both()
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .max_height((ui.available_height() - reserve).max(20.0))
                .show_rows(ui, rh, n, |ui, range| {
                    for i in range {
                        let (lvl, text) = &self.console.lines[i];
                        let t = if text.is_empty() { " " } else { text.as_str() };
                        ui.label(RichText::new(t).font(font.clone()).color(level_color(*lvl, &p)));
                    }
                });
            if self.running {
                ui.horizontal(|ui| {
                    let r = ui.add(egui::TextEdit::singleline(&mut self.stdin_buf).hint_text("stdin: type input and press Enter").desired_width(f32::INFINITY));
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        let line = std::mem::take(&mut self.stdin_buf);
                        if let Ok(mut g) = self.stdin.lock() {
                            if let Some(si) = g.as_mut() {
                                let _ = writeln!(si, "{}", line);
                                let _ = si.flush();
                            }
                        }
                        self.console.line(Level::Info, format!("< {line}"));
                        r.request_focus();
                    }
                });
            }
        } else {
            let mut goto: Option<(String, usize, usize)> = None;
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                if self.diags.is_empty() {
                    ui.label(RichText::new("No problems.").color(p[OV0]));
                }
                for d in &self.diags {
                    let col = if d.level == "error" { p[RED] } else { p[YELLOW] };
                    let loc = if d.file.is_empty() { String::new() } else { format!("{}:{}:{}", d.file, d.line, d.col) };
                    let text = RichText::new(format!("{}  {}  {}", d.level, d.msg, loc)).color(col);
                    if ui.selectable_label(false, text).clicked() && !d.file.is_empty() {
                        goto = Some((d.file.clone(), d.line, d.col));
                    }
                }
            });
            if let Some((f, l, c)) = goto {
                self.goto(&f, l, c);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunks_join_into_lines() {
        let mut c = Console::default();
        c.text(Level::Out, "Enter: ");
        c.text(Level::Out, "42\nnext");
        c.text(Level::Out, " line\n");
        let v: Vec<&str> = c.lines.iter().map(|l| l.1.as_str()).collect();
        assert_eq!(v, vec!["Enter: 42", "next line"]);
    }
}
