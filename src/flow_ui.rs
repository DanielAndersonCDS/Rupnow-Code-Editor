//! The flowchart window: pick a function, zoom, click a box to jump to its code, export SVG / Mermaid.
use crate::app::App;
use crate::flow::{self, NK};
use crate::theme::*;
use eframe::egui::{self, Align2, FontId, Pos2, Rect, Sense, Shape, Stroke};
use std::hash::{Hash, Hasher};

impl App {
    /// Open the window for the active file (and choose the function under the cursor).
    pub(crate) fn open_flow(&mut self) {
        self.flow_open = true;
        self.flow_hash = 0;
        self.flow_sel_from_cursor = true;
    }

    fn flow_refresh(&mut self) {
        let Some(d) = self.docs.get(self.cur()) else {
            self.flow = Vec::new();
            self.flow_err = "Open a Rust, C, C++, HolyC or Python file first.".to_string();
            return;
        };
        let mut h = std::collections::hash_map::DefaultHasher::new();
        d.text.hash(&mut h);
        d.id.hash(&mut h);
        let hash = h.finish();
        if hash == self.flow_hash && !self.flow.is_empty() {
            return;
        }
        self.flow_hash = hash;
        match flow::analyze(&d.text, d.lang) {
            Ok(f) => {
                if self.flow_sel_from_cursor {
                    let line = d.cur.0;
                    self.flow_sel = f.iter().enumerate().filter(|(_, c)| c.line <= line).max_by_key(|(_, c)| c.line).map(|(i, _)| i).unwrap_or(0);
                    self.flow_sel_from_cursor = false;
                }
                self.flow_sel = self.flow_sel.min(f.len().saturating_sub(1));
                self.flow = f;
                self.flow_err.clear();
            }
            Err(e) => {
                self.flow = Vec::new();
                self.flow_err = e;
            }
        }
    }

    pub(crate) fn flow_window(&mut self, ctx: &egui::Context) {
        if !self.flow_open {
            return;
        }
        self.flow_refresh();
        let p = pal(self.s.flavor);
        let mut open = true;
        let mut jump: Option<usize> = None;
        let mut save: Option<(String, String, String)> = None; // (default name, filter ext, contents)
        let mut copy: Option<String> = None;
        egui::Window::new("Flowchart").open(&mut open).default_size([560.0, 640.0]).show(ctx, |ui| {
            if !self.flow_err.is_empty() {
                ui.label(egui::RichText::new(self.flow_err.as_str()).color(p[PEACH]));
                return;
            }
            ui.horizontal_wrapped(|ui| {
                let names: Vec<String> = self.flow.iter().map(|f| f.name.clone()).collect();
                let cur = names.get(self.flow_sel).cloned().unwrap_or_default();
                egui::ComboBox::new("flow_fn", "function").selected_text(cur).width(180.0).show_ui(ui, |ui| {
                    for (i, n) in names.iter().enumerate() {
                        ui.selectable_value(&mut self.flow_sel, i, n.as_str());
                    }
                });
                ui.add(egui::Slider::new(&mut self.flow_zoom, 0.4..=2.0).text("zoom"));
            });
            let Some(fc) = self.flow.get(self.flow_sel) else { return };
            ui.horizontal_wrapped(|ui| {
                if ui.button("Copy Mermaid").on_hover_text("Paste into any Mermaid renderer (GitHub, Notion, mermaid.live)").clicked() {
                    copy = Some(flow::to_mermaid(&fc.chart));
                }
                if ui.button("Export SVG...").clicked() {
                    save = Some((format!("{}.svg", fc.name), "svg".to_string(), flow::to_svg(&fc.chart)));
                }
                if ui.button("Export Mermaid (.md)...").clicked() {
                    save = Some((format!("{}.md", fc.name), "md".to_string(), format!("```mermaid\n{}```\n", flow::to_mermaid(&fc.chart))));
                }
            });
            ui.label(egui::RichText::new("Click a box to jump to that line of code.").small().color(p[OV0]));
            ui.separator();
            let z = self.flow_zoom;
            let chart = &fc.chart;
            egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                let (resp, painter) = ui.allocate_painter(egui::vec2(chart.w * z, chart.h * z), Sense::hover());
                let origin = resp.rect.min;
                let tf = |x: f32, y: f32| Pos2::new(origin.x + x * z, origin.y + y * z);
                let line_col = p[SUB0];
                for e in &chart.edges {
                    let pts: Vec<Pos2> = e.pts.iter().map(|(x, y)| tf(*x, *y)).collect();
                    painter.add(Shape::line(pts.clone(), Stroke::new(1.5, line_col)));
                    if pts.len() >= 2 {
                        let (a, b) = (pts[pts.len() - 2], pts[pts.len() - 1]);
                        let v = b - a;
                        if v.length() > 0.5 {
                            let d = v.normalized();
                            let perp = egui::vec2(-d.y, d.x);
                            let base = b - d * (9.0 * z);
                            painter.add(Shape::convex_polygon(vec![b, base + perp * (4.5 * z), base - perp * (4.5 * z)], line_col, Stroke::NONE));
                        }
                        if let Some(l) = &e.label {
                            let m = Pos2::new((pts[0].x + pts[1].x) / 2.0, (pts[0].y + pts[1].y) / 2.0 - 7.0 * z);
                            painter.text(m, Align2::CENTER_CENTER, l, FontId::monospace(10.0 * z), p[YELLOW]);
                        }
                    }
                }
                for n in &chart.nodes {
                    let rect = Rect::from_min_size(tf(n.x, n.y), egui::vec2(n.w * z, n.h * z));
                    let col = match n.kind {
                        NK::Start => p[GREEN],
                        NK::End => p[RED],
                        NK::Step => p[BLUE],
                        NK::Return => p[PEACH],
                        NK::Cond => p[YELLOW],
                        NK::Loop => p[MAUVE],
                    };
                    let r = ui.interact(rect, ui.id().with(("flow_node", n.id)), Sense::click());
                    let stroke = Stroke::new(if r.hovered() { 2.5 } else { 1.5 }, col);
                    match n.kind {
                        NK::Cond | NK::Loop => {
                            let c = rect.center();
                            painter.add(Shape::convex_polygon(
                                vec![Pos2::new(c.x, rect.top()), Pos2::new(rect.right(), c.y), Pos2::new(c.x, rect.bottom()), Pos2::new(rect.left(), c.y)],
                                p[S0],
                                stroke,
                            ));
                        }
                        _ => {
                            let rounding = if n.kind == NK::Step { 4.0 * z } else { rect.height() / 2.0 };
                            painter.rect_filled(rect, rounding, p[S0]);
                            painter.rect_stroke(rect, rounding, stroke);
                        }
                    }
                    painter.text(rect.center(), Align2::CENTER_CENTER, &n.text, FontId::monospace(12.0 * z), p[TEXT]);
                    if r.clicked() {
                        jump = Some(n.line);
                    }
                }
            });
        });
        if let Some(t) = copy {
            ctx.copy_text(t);
            self.notice("Mermaid copied to the clipboard".to_string());
        }
        if let Some((name, ext, body)) = save {
            let mut dlg = rfd::FileDialog::new().set_file_name(name).add_filter(ext.as_str(), &[ext.as_str()]);
            if let Some(w) = &self.workspace {
                dlg = dlg.set_directory(w);
            }
            if let Some(path) = dlg.save_file() {
                match std::fs::write(&path, body) {
                    Ok(_) => self.notice(format!("Saved {}", path.display())),
                    Err(e) => self.notice(format!("Could not save: {e}")),
                }
            }
        }
        if let Some(line) = jump {
            self.jump = Some((line, 1));
        }
        if !open {
            self.flow_open = false;
        }
    }
}
