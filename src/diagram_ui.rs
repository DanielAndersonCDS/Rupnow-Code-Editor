//! The diagram studio window: build flowcharts, DFDs and activity diagrams by hand.
use crate::app::App;
use crate::diagram::{self, Diagram, DiagramKind, NodeKind};
use crate::theme::*;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke};
use std::collections::HashMap;

const ALL_KINDS: [NodeKind; 10] = [
    NodeKind::Start,
    NodeKind::End,
    NodeKind::Process,
    NodeKind::Decision,
    NodeKind::InputOutput,
    NodeKind::Entity,
    NodeKind::Store,
    NodeKind::Activity,
    NodeKind::Fork,
    NodeKind::Join,
];

fn node_color(k: NodeKind, p: &Pal) -> Color32 {
    match k {
        NodeKind::Start => p[GREEN],
        NodeKind::End => p[RED],
        NodeKind::Process => p[BLUE],
        NodeKind::Decision => p[YELLOW],
        NodeKind::InputOutput => p[PEACH],
        NodeKind::Entity => p[GREEN],
        NodeKind::Store => p[MAUVE],
        NodeKind::Activity => p[TEAL],
        NodeKind::Fork | NodeKind::Join => p[SKY],
    }
}

impl App {
    pub(crate) fn diagram_window(&mut self, ctx: &egui::Context) {
        if !self.diagram_open {
            return;
        }
        let p = pal(self.s.flavor);
        let mut open = true;
        let mut d = std::mem::take(&mut self.diagram);
        let mut sel = self.diagram_sel;
        let mut link = self.diagram_link;
        let mut esel = self.diagram_edge;
        let mut copy: Option<String> = None;
        let mut save: Option<(String, String, String)> = None;
        let mut load = false;
        let fs = self.s.font_size;

        egui::Window::new("Diagram studio").open(&mut open).default_size([1000.0, 720.0]).show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                egui::ComboBox::from_id_salt("dg_kind").selected_text(d.kind.name()).width(100.0).show_ui(ui, |ui| {
                    for k in [DiagramKind::Flowchart, DiagramKind::Dfd, DiagramKind::Activity] {
                        ui.selectable_value(&mut d.kind, k, k.name());
                    }
                });
                ui.separator();
                for k in diagram::palette(d.kind) {
                    if ui.button(format!("+ {}", k.name())).clicked() {
                        sel = Some(d.add_node(*k));
                    }
                }
                ui.separator();
                if ui.button("Auto layout").clicked() {
                    d.auto_layout();
                }
                if ui.button("Clear").clicked() {
                    d.clear();
                    sel = None;
                    esel = None;
                    link = None;
                }
                if ui.button("Copy Mermaid").clicked() {
                    copy = Some(d.to_mermaid());
                }
                if ui.button("Export SVG...").clicked() {
                    save = Some((format!("{}.svg", file_stem(&d)), "svg".to_string(), d.to_svg()));
                }
                if ui.button("Export Mermaid (.md)...").clicked() {
                    save = Some((format!("{}.md", file_stem(&d)), "md".to_string(), format!("```mermaid\n{}```\n", d.to_mermaid())));
                }
                if ui.button("Save JSON...").clicked() {
                    save = Some((format!("{}.json", file_stem(&d)), "json".to_string(), d.to_json()));
                }
                if ui.button("Load JSON...").clicked() {
                    load = true;
                }
            });
            if let Some(from) = link {
                let name = d.node(from).map(|n| n.label.clone()).unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("Linking from [{name}]: click another node to connect it.")).small().color(p[YELLOW]));
                    if ui.small_button("Cancel").clicked() {
                        link = None;
                    }
                });
            }
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                link = None;
            }
            ui.separator();
            ui.horizontal_top(|ui| {
                let side = 250.0;
                let cw = (ui.available_width() - side - 16.0).max(220.0);
                let h = ui.available_height();
                ui.allocate_ui_with_layout(egui::vec2(cw, h), egui::Layout::top_down(egui::Align::Min), |ui| {
                    egui::ScrollArea::both().auto_shrink([false, false]).id_salt("dg_canvas").show(ui, |ui| {
                        canvas(ui, &mut d, &mut sel, &mut esel, &mut link, &p, fs);
                    });
                });
                ui.separator();
                ui.allocate_ui_with_layout(egui::vec2(side, h), egui::Layout::top_down(egui::Align::Min), |ui| {
                    egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt("dg_inspector").show(ui, |ui| {
                        inspector(ui, &mut d, &mut sel, &mut esel, &mut link, &p);
                    });
                });
            });
        });

        self.diagram = d;
        self.diagram_sel = sel;
        self.diagram_link = link;
        self.diagram_edge = esel;
        if let Some(t) = copy {
            ctx.copy_text(t);
            self.notice("Diagram Mermaid copied to the clipboard".to_string());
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
        if load {
            if let Some(path) = rfd::FileDialog::new().add_filter("json", &["json"]).pick_file() {
                match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| Diagram::from_json(&t)) {
                    Ok(nd) => {
                        self.diagram = nd;
                        self.diagram_sel = None;
                        self.diagram_edge = None;
                        self.diagram_link = None;
                        self.notice(format!("Loaded {}", path.display()));
                    }
                    Err(e) => self.notice(format!("Could not load: {e}")),
                }
            }
        }
        if !open {
            self.diagram_open = false;
        }
    }
}

fn file_stem(d: &Diagram) -> String {
    format!("diagram-{}", d.kind.name().to_lowercase())
}

fn canvas(ui: &mut egui::Ui, d: &mut Diagram, sel: &mut Option<usize>, esel: &mut Option<usize>, link: &mut Option<usize>, p: &Pal, fs: f32) {
    let maxx = d.nodes.iter().map(|n| n.x).fold(0.0f32, f32::max);
    let maxy = d.nodes.iter().map(|n| n.y).fold(0.0f32, f32::max);
    let size = egui::vec2((maxx + 320.0).max(1200.0), (maxy + 260.0).max(720.0));
    let (resp, painter) = ui.allocate_painter(size, Sense::hover());
    let origin = resp.rect.min;
    let to_screen = |x: f32, y: f32| Pos2::new(origin.x + x, origin.y + y);

    if d.nodes.is_empty() {
        painter.text(
            origin + egui::vec2(40.0, 36.0),
            Align2::LEFT_TOP,
            "Add a node from the toolbar, then drag it around. Select two nodes to link them.",
            FontId::monospace(13.0),
            p[OV0],
        );
    }
    let grid = Color32::from_rgba_unmultiplied(p[S0].r(), p[S0].g(), p[S0].b(), 90);
    let mut gx = 0.0;
    while gx < size.x {
        painter.vline(origin.x + gx, resp.rect.y_range(), Stroke::new(1.0_f32, grid));
        gx += 48.0;
    }
    let mut gy = 0.0;
    while gy < size.y {
        painter.hline(resp.rect.x_range(), origin.y + gy, Stroke::new(1.0_f32, grid));
        gy += 48.0;
    }

    let rects: HashMap<usize, Rect> = d
        .nodes
        .iter()
        .map(|n| {
            let (w, h) = diagram::node_size(n.kind, &n.label);
            (n.id, Rect::from_center_size(to_screen(n.x, n.y), egui::vec2(w, h)))
        })
        .collect();

    // edges
    for e in &d.edges {
        let (Some(a), Some(b)) = (rects.get(&e.from), rects.get(&e.to)) else { continue };
        let ac = a.center();
        let bc = b.center();
        let s = diagram::edge_point(ac.x, ac.y, a.width(), a.height(), (bc.x, bc.y));
        let t = diagram::edge_point(bc.x, bc.y, b.width(), b.height(), (ac.x, ac.y));
        let (sp, tp) = (Pos2::new(s.0, s.1), Pos2::new(t.0, t.1));
        painter.line_segment([sp, tp], Stroke::new(1.5_f32, p[SUB0]));
        let v = tp - sp;
        if v.length() > 0.5 {
            let dir = v.normalized();
            let perp = egui::vec2(-dir.y, dir.x);
            let base = tp - dir * 9.0;
            painter.add(egui::Shape::convex_polygon(vec![tp, base + perp * 4.5, base - perp * 4.5], p[SUB0], Stroke::NONE));
        }
        let mid = sp + (tp - sp) * 0.5;
        let lab = if e.label.is_empty() { "·".to_string() } else { e.label.clone() };
        let lw = (lab.chars().count() as f32 * 6.5 + 10.0).max(20.0);
        let lr = Rect::from_center_size(mid + egui::vec2(0.0, -9.0), egui::vec2(lw, 16.0));
        let hit = ui.interact(lr, ui.id().with(("dg_edge", e.id)), Sense::click());
        if *esel == Some(e.id) {
            painter.rect_filled(lr, 3.0, p[S0]);
            painter.rect_stroke(lr, 3.0, Stroke::new(1.0_f32, p[YELLOW]));
        }
        painter.text(lr.center(), Align2::CENTER_CENTER, lab, FontId::monospace(10.0), p[YELLOW]);
        if hit.clicked() {
            *esel = Some(e.id);
        }
    }

    // pending link line
    if let Some(from) = *link {
        if let (Some(r), Some(pos)) = (rects.get(&from), ui.input(|i| i.pointer.hover_pos())) {
            painter.line_segment([r.center(), pos], Stroke::new(1.5_f32, p[YELLOW]));
        }
    }

    // nodes
    let mut connect: Option<(usize, usize)> = None;
    for n in &mut d.nodes {
        let rect = rects[&n.id];
        let r = ui.interact(rect, ui.id().with(("dg_node", n.id)), Sense::click_and_drag());
        if r.dragged() {
            let delta = r.drag_delta();
            n.x += delta.x;
            n.y += delta.y;
        }
        if r.clicked() {
            if let Some(from) = *link {
                if from != n.id {
                    connect = Some((from, n.id));
                }
                *link = None;
            } else {
                *sel = Some(n.id);
            }
        }
        draw_node(&painter, rect, n.kind, &n.label, *sel == Some(n.id), p, fs);
    }
    if let Some((a, b)) = connect {
        d.add_edge(a, b, "");
    }
}

fn draw_node(painter: &egui::Painter, rect: Rect, kind: NodeKind, label: &str, selected: bool, p: &Pal, fs: f32) {
    let col = node_color(kind, p);
    let stroke = Stroke::new(if selected { 2.5_f32 } else { 1.5_f32 }, col);
    let fill = p[S0];
    let font = FontId::monospace((fs - 3.0).clamp(9.0, 16.0));
    let text = diagram::short(label, 32);
    match kind {
        NodeKind::Decision => {
            let c = rect.center();
            painter.add(egui::Shape::convex_polygon(
                vec![Pos2::new(c.x, rect.top()), Pos2::new(rect.right(), c.y), Pos2::new(c.x, rect.bottom()), Pos2::new(rect.left(), c.y)],
                fill,
                stroke,
            ));
            painter.text(c, Align2::CENTER_CENTER, text, font, p[TEXT]);
        }
        NodeKind::InputOutput => {
            let sk = 16.0;
            painter.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(rect.left() + sk, rect.top()),
                    Pos2::new(rect.right(), rect.top()),
                    Pos2::new(rect.right() - sk, rect.bottom()),
                    Pos2::new(rect.left(), rect.bottom()),
                ],
                fill,
                stroke,
            ));
            painter.text(rect.center(), Align2::CENTER_CENTER, text, font, p[TEXT]);
        }
        NodeKind::Start | NodeKind::End => {
            painter.rect_filled(rect, rect.height() / 2.0, fill);
            painter.rect_stroke(rect, rect.height() / 2.0, stroke);
            painter.text(rect.center(), Align2::CENTER_CENTER, text, font, p[TEXT]);
        }
        NodeKind::Fork | NodeKind::Join => {
            painter.rect_filled(rect, 2.0, col);
            painter.text(Pos2::new(rect.center().x, rect.top() - 4.0), Align2::CENTER_BOTTOM, text, font, p[SUB1]);
        }
        _ => {
            painter.rect_filled(rect, 5.0, fill);
            painter.rect_stroke(rect, 5.0, stroke);
            if kind == NodeKind::Store {
                painter.vline(rect.left() + 30.0, rect.y_range(), stroke);
                painter.text(Pos2::new(rect.left() + 36.0, rect.center().y), Align2::LEFT_CENTER, text, font, p[TEXT]);
            } else {
                painter.text(rect.center(), Align2::CENTER_CENTER, text, font, p[TEXT]);
            }
        }
    }
}

fn inspector(ui: &mut egui::Ui, d: &mut Diagram, sel: &mut Option<usize>, esel: &mut Option<usize>, link: &mut Option<usize>, p: &Pal) {
    ui.add_space(4.0);
    ui.label(RichText::new("NODE").small().strong().color(p[MAUVE]));
    let mut del = None;
    if let Some(id) = *sel {
        if let Some(n) = d.nodes.iter_mut().find(|n| n.id == id) {
            egui::ComboBox::from_id_salt("dg_node_kind").selected_text(n.kind.name()).width(160.0).show_ui(ui, |ui| {
                for k in ALL_KINDS {
                    ui.selectable_value(&mut n.kind, k, k.name());
                }
            });
            ui.add_space(2.0);
            ui.add(egui::TextEdit::multiline(&mut n.label).hint_text("label").desired_rows(2).desired_width(f32::INFINITY));
            ui.horizontal(|ui| {
                if ui.button("Link from here").clicked() {
                    *link = Some(id);
                }
                if ui.button("Delete").clicked() {
                    del = Some(id);
                }
            });
        }
    } else {
        ui.label(RichText::new("Click a node on the canvas.").small().color(p[OV0]));
    }
    if let Some(id) = del {
        d.remove_node(id);
        *sel = None;
        *esel = None;
        if *link == Some(id) {
            *link = None;
        }
    }
    ui.separator();
    ui.label(RichText::new("EDGES").small().strong().color(p[MAUVE]));
    let names: HashMap<usize, String> = d.nodes.iter().map(|n| (n.id, n.label.clone())).collect();
    let mut del_e = None;
    let mut pick = None;
    for e in &mut d.edges {
        let a = names.get(&e.from).cloned().unwrap_or_default();
        let b = names.get(&e.to).cloned().unwrap_or_default();
        ui.horizontal(|ui| {
            let t = format!("{} → {}", diagram::short(&a, 11), diagram::short(&b, 11));
            if ui.selectable_label(*esel == Some(e.id), RichText::new(t).small()).clicked() {
                pick = Some(e.id);
            }
            if ui.small_button("×").clicked() {
                del_e = Some(e.id);
            }
        });
        ui.add(egui::TextEdit::singleline(&mut e.label).hint_text("data / guard label").desired_width(f32::INFINITY));
        ui.add_space(5.0);
    }
    if let Some(id) = pick {
        *esel = Some(id);
    }
    if let Some(id) = del_e {
        d.remove_edge(id);
        if *esel == Some(id) {
            *esel = None;
        }
    }
}
