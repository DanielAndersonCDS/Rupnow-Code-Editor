//! The project DFD window: pick a level (Context, 0..3), pick what to decompose,
//! zoom, click a process to jump to its code, export SVG / Mermaid.
use crate::app::App;
use crate::dfd::{self, DK};
use crate::theme::*;
use eframe::egui::{self, Align2, FontId, Pos2, Rect, Sense, Shape, Stroke};
use std::path::PathBuf;
use std::sync::mpsc::channel;

impl App {
    /// Open the DFD window for the workspace (or the folder of the current file).
    pub(crate) fn open_dfd(&mut self, ctx: &egui::Context) {
        self.dfd_open = true;
        self.rescan_dfd(ctx);
    }

    pub(crate) fn rescan_dfd(&mut self, ctx: &egui::Context) {
        if self.dfd_rx.is_some() {
            return;
        }
        let root = self
            .workspace
            .clone()
            .or_else(|| self.docs.get(self.cur()).and_then(|d| d.path.as_ref()).and_then(|p| p.parent().map(|x| x.to_path_buf())));
        let Some(root) = root else {
            self.dfd_err = "Open a folder or a file first.".to_string();
            self.dfd = None;
            return;
        };
        let (tx, rx) = channel();
        self.dfd_rx = Some(rx);
        self.dfd_err.clear();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let r = dfd::analyze(&root);
            let _ = tx.send(r);
            ctx.request_repaint();
        });
    }

    pub(crate) fn poll_dfd(&mut self) {
        let res = match &self.dfd_rx {
            Some(rx) => rx.try_recv().ok(),
            None => None,
        };
        if let Some(r) = res {
            self.dfd_rx = None;
            match r {
                Ok(d) => {
                    self.dfd = Some(d);
                    self.dfd_level = 0;
                    self.dfd_parent = 0;
                    self.dfd_err.clear();
                }
                Err(e) => {
                    self.dfd = None;
                    self.dfd_err = e;
                }
            }
        }
    }

    pub(crate) fn dfd_window(&mut self, ctx: &egui::Context) {
        if !self.dfd_open {
            return;
        }
        let p = pal(self.s.flavor);
        let mut open = true;
        let mut level = self.dfd_level.min(dfd::MAX_LEVEL);
        let mut parent = self.dfd_parent;
        let mut rescan = false;
        let mut open_folder = false;
        let mut jump: Option<(PathBuf, usize)> = None;
        let mut save: Option<(String, String, String)> = None;
        let mut copy: Option<String> = None;

        egui::Window::new("Project DFD").open(&mut open).default_size([720.0, 660.0]).show(ctx, |ui| {
            if self.dfd_rx.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(egui::RichText::new("Scanning project source...").color(p[SUB0]));
                });
            }
            if !self.dfd_err.is_empty() {
                ui.label(egui::RichText::new(self.dfd_err.as_str()).color(p[PEACH]));
            }
            let Some(d) = &self.dfd else {
                if self.workspace.is_none() && self.dfd_rx.is_none() {
                    if ui.button("Open Folder...").clicked() {
                        open_folder = true;
                    }
                }
                return;
            };
            ui.horizontal_wrapped(|ui| {
                egui::ComboBox::from_id_salt("dfd_level").selected_text(dfd::LEVELS[level]).width(90.0).show_ui(ui, |ui| {
                    for (i, n) in dfd::LEVELS.iter().enumerate() {
                        ui.selectable_value(&mut level, i, *n);
                    }
                });
                if ui.add_enabled(self.dfd_rx.is_none(), egui::Button::new("Rescan")).on_hover_text("Re-read the project source").clicked() {
                    rescan = true;
                }
                ui.add(egui::Slider::new(&mut self.dfd_zoom, 0.35..=2.0).text("zoom"));
            });

            let parents = d.parents_for_level(level);
            if level > 0 {
                if parents.is_empty() {
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("Nothing to decompose further at this level.").color(p[OV0]));
                    return;
                }
                if !parents.contains(&parent) {
                    parent = parents[0];
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new("decompose:").small().color(p[SUB0]));
                    let cur = d.node(parent).map(|n| n.label.clone()).unwrap_or_default();
                    egui::ComboBox::from_id_salt("dfd_parent").selected_text(cur).width(230.0).show_ui(ui, |ui| {
                        for id in &parents {
                            let label = d.node(*id).map(|n| format!("{} {}", n.number, n.label)).unwrap_or_default();
                            ui.selectable_value(&mut parent, *id, label);
                        }
                    });
                });
                let crumb = d.ancestry(parent).join("  /  ");
                ui.label(egui::RichText::new(crumb).small().color(p[OV0]));
            }

            let view = d.view(level, parent);
            ui.label(egui::RichText::new(view.title.as_str()).strong().color(p[MAUVE]));
            ui.horizontal_wrapped(|ui| {
                if ui.button("Copy Mermaid").on_hover_text("Paste into any Mermaid renderer").clicked() {
                    copy = Some(dfd::to_mermaid(&dfd::layout(d, &view)));
                }
                if ui.button("Export SVG...").clicked() {
                    let chart = dfd::layout(d, &view);
                    save = Some((format!("dfd-{}.svg", dfd::LEVELS[level].to_lowercase().replace(' ', "-")), "svg".to_string(), dfd::to_svg(&chart)));
                }
                if ui.button("Export Mermaid (.md)...").clicked() {
                    let chart = dfd::layout(d, &view);
                    save = Some((format!("dfd-{}.md", dfd::LEVELS[level].to_lowercase().replace(' ', "-")), "md".to_string(), format!("```mermaid\n{}```\n", dfd::to_mermaid(&chart))));
                }
            });
            ui.label(egui::RichText::new("Processes are rounded, external entities are rectangles, data stores are open-ended. Click a process to jump to its code.").small().color(p[OV0]));
            ui.separator();

            let chart = dfd::layout(d, &view);
            let z = self.dfd_zoom;
            egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                let (resp, painter) = ui.allocate_painter(egui::vec2(chart.w * z, chart.h * z), Sense::hover());
                let origin = resp.rect.min;
                let tf = |x: f32, y: f32| Pos2::new(origin.x + x * z, origin.y + y * z);
                let line_col = p[SUB0];
                for e in &chart.edges {
                    let pts: Vec<Pos2> = e.pts.iter().map(|(x, y)| tf(*x, *y)).collect();
                    if pts.len() < 2 {
                        continue;
                    }
                    painter.add(Shape::line(pts.clone(), Stroke::new(1.5_f32, line_col)));
                    let (a, b) = (pts[pts.len() - 2], pts[pts.len() - 1]);
                    let v = b - a;
                    if v.length() > 0.5 {
                        let dir = v.normalized();
                        let perp = egui::vec2(-dir.y, dir.x);
                        let base = b - dir * (9.0 * z);
                        painter.add(Shape::convex_polygon(vec![b, base + perp * (4.5 * z), base - perp * (4.5 * z)], line_col, Stroke::NONE));
                    }
                    if !e.label.is_empty() {
                        painter.text(tf(e.label_at.0, e.label_at.1), Align2::CENTER_CENTER, &e.label, FontId::monospace(10.0 * z), p[YELLOW]);
                    }
                }
                for b in &chart.nodes {
                    let rect = Rect::from_min_size(tf(b.x, b.y), egui::vec2(b.w * z, b.h * z));
                    let col = match b.kind {
                        DK::Process => p[BLUE],
                        DK::Entity => p[GREEN],
                        DK::Store => p[MAUVE],
                    };
                    let r = ui.interact(rect, ui.id().with(("dfd_node", b.id)), Sense::click());
                    let stroke = Stroke::new(if r.hovered() { 2.5_f32 } else { 1.5_f32 }, col);
                    let font = FontId::monospace(12.0 * z);
                    let n = b.lines.len() as f32;
                    match b.kind {
                        DK::Process => {
                            painter.rect_filled(rect, 14.0 * z, p[S0]);
                            painter.rect_stroke(rect, 14.0 * z, stroke);
                            for (i, l) in b.lines.iter().enumerate() {
                                let y = rect.center().y + (i as f32 - (n - 1.0) / 2.0) * 15.0 * z;
                                painter.text(Pos2::new(rect.center().x, y), Align2::CENTER_CENTER, l, font.clone(), p[TEXT]);
                            }
                        }
                        DK::Entity => {
                            painter.rect_filled(rect, 2.0 * z, p[S0]);
                            painter.rect_stroke(rect, 2.0 * z, stroke);
                            for (i, l) in b.lines.iter().enumerate() {
                                let y = rect.center().y + (i as f32 - (n - 1.0) / 2.0) * 15.0 * z;
                                painter.text(Pos2::new(rect.center().x, y), Align2::CENTER_CENTER, l, font.clone(), p[TEXT]);
                            }
                        }
                        DK::Store => {
                            painter.rect_filled(rect, 2.0 * z, p[S0]);
                            painter.rect_stroke(rect, 2.0 * z, stroke);
                            painter.vline(rect.left() + 30.0 * z, rect.y_range(), stroke);
                            painter.text(Pos2::new(rect.left() + 15.0 * z, rect.center().y), Align2::CENTER_CENTER, &b.number, FontId::monospace(11.0 * z), p[MAUVE]);
                            for (i, l) in b.lines.iter().enumerate() {
                                let y = rect.center().y + (i as f32 - (n - 1.0) / 2.0) * 15.0 * z;
                                painter.text(Pos2::new(rect.left() + 36.0 * z, y), Align2::LEFT_CENTER, l, font.clone(), p[TEXT]);
                            }
                        }
                    }
                    if r.clicked() {
                        if let Some(nd) = d.node(b.id) {
                            if let Some(f) = &nd.file {
                                jump = Some((f.clone(), nd.line));
                            }
                        }
                    }
                }
            });
        });

        self.dfd_level = level;
        self.dfd_parent = parent;
        if open_folder {
            self.open_folder_dialog();
        }
        if rescan {
            self.rescan_dfd(ctx);
        }
        if let Some(t) = copy {
            ctx.copy_text(t);
            self.notice("DFD Mermaid copied to the clipboard".to_string());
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
        if let Some((file, line)) = jump {
            self.open_path(file);
            self.jump = Some((line.max(1), 1));
        }
        if !open {
            self.dfd_open = false;
        }
    }
}
