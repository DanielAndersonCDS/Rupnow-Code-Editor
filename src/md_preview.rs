//! A small Markdown renderer for the live preview panel (headings, lists, quotes, code, emphasis, links).
use crate::theme::*;
use eframe::egui::{self, text::LayoutJob, Color32, FontFamily, FontId, RichText, Stroke, TextFormat};

fn find(ch: &[char], from: usize, pat: &str) -> Option<usize> {
    let p: Vec<char> = pat.chars().collect();
    let mut i = from;
    while i + p.len() <= ch.len() {
        if ch[i..i + p.len()] == p[..] {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Inline spans: **bold**, *italic*, `code`, [text](url).
fn inline(text: &str, size: f32, color: Color32, p: &Pal, width: f32) -> LayoutJob {
    let ch: Vec<char> = text.chars().collect();
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    let base = |c: Color32| TextFormat { font_id: FontId::proportional(size), color: c, ..Default::default() };
    let mut buf = String::new();
    let mut i = 0;
    let flush = |job: &mut LayoutJob, buf: &mut String| {
        if !buf.is_empty() {
            job.append(buf, 0.0, base(color));
            buf.clear();
        }
    };
    while i < ch.len() {
        let c = ch[i];
        if c == '`' {
            if let Some(e) = find(&ch, i + 1, "`") {
                flush(&mut job, &mut buf);
                let s: String = ch[i + 1..e].iter().collect();
                let mut f = base(p[GREEN]);
                f.font_id = FontId::new(size, FontFamily::Monospace);
                f.background = p[S0];
                job.append(&s, 0.0, f);
                i = e + 1;
                continue;
            }
        }
        if c == '*' && i + 1 < ch.len() && ch[i + 1] == '*' {
            if let Some(e) = find(&ch, i + 2, "**") {
                flush(&mut job, &mut buf);
                let s: String = ch[i + 2..e].iter().collect();
                job.append(&s, 0.0, base(p[PEACH]));
                i = e + 2;
                continue;
            }
        }
        if (c == '*' || c == '_') && i + 1 < ch.len() && ch[i + 1] != ' ' && ch[i + 1] != c && (i == 0 || !ch[i - 1].is_alphanumeric()) {
            if let Some(e) = find(&ch, i + 1, &c.to_string()) {
                if e > i + 1 && ch[e - 1] != ' ' {
                    flush(&mut job, &mut buf);
                    let s: String = ch[i + 1..e].iter().collect();
                    let mut f = base(p[PINK]);
                    f.italics = true;
                    job.append(&s, 0.0, f);
                    i = e + 1;
                    continue;
                }
            }
        }
        if c == '[' {
            if let Some(e) = find(&ch, i + 1, "](") {
                if let Some(close) = find(&ch, e + 2, ")") {
                    flush(&mut job, &mut buf);
                    let s: String = ch[i + 1..e].iter().collect();
                    let mut f = base(p[BLUE]);
                    f.underline = Stroke::new(1.0, p[BLUE]);
                    job.append(&s, 0.0, f);
                    i = close + 1;
                    continue;
                }
            }
        }
        buf.push(c);
        i += 1;
    }
    flush(&mut job, &mut buf);
    job
}

fn heading_level(t: &str) -> Option<(usize, &str)> {
    let n = t.chars().take_while(|c| *c == '#').count();
    if (1..=6).contains(&n) && t[n..].starts_with(' ') {
        Some((n, t[n..].trim()))
    } else {
        None
    }
}

fn is_rule(t: &str) -> bool {
    let s: String = t.chars().filter(|c| !c.is_whitespace()).collect();
    s.len() >= 3 && (s.chars().all(|c| c == '-') || s.chars().all(|c| c == '*') || s.chars().all(|c| c == '_'))
}

fn list_item(t: &str) -> Option<(String, &str)> {
    for m in ["- ", "* ", "+ "] {
        if let Some(r) = t.strip_prefix(m) {
            if let Some(task) = r.strip_prefix("[ ] ") {
                return Some(("[ ]".to_string(), task));
            }
            if let Some(task) = r.strip_prefix("[x] ").or_else(|| r.strip_prefix("[X] ")) {
                return Some(("[x]".to_string(), task));
            }
            return Some(("•".to_string(), r));
        }
    }
    let n = t.chars().take_while(|c| c.is_ascii_digit()).count();
    if n > 0 && n < 4 && t[n..].starts_with(". ") {
        return Some((t[..n + 1].to_string(), &t[n + 2..]));
    }
    None
}

/// Renders the document; returns the line index of a task checkbox the user clicked, if any.
pub fn show(ui: &mut egui::Ui, text: &str, p: &Pal, base: f32) -> Option<usize> {
    let mut toggle: Option<usize> = None;
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    let mut para = String::new();
    let width = ui.available_width();
    let flush_para = |ui: &mut egui::Ui, para: &mut String| {
        if !para.is_empty() {
            ui.add(egui::Label::new(inline(para, base, p[TEXT], p, ui.available_width())));
            ui.add_space(base * 0.5);
            para.clear();
        }
    };
    while i < lines.len() {
        let raw = lines[i];
        let indent = raw.len() - raw.trim_start().len();
        let t = raw.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            flush_para(ui, &mut para);
            let mut code = String::new();
            i += 1;
            while i < lines.len() && !(lines[i].trim_start().starts_with("```") || lines[i].trim_start().starts_with("~~~")) {
                code.push_str(lines[i]);
                code.push('\n');
                i += 1;
            }
            i += 1;
            egui::Frame::none().fill(p[CRUST]).rounding(6.0).inner_margin(8.0).show(ui, |ui| {
                ui.set_width(width - 20.0);
                ui.add(egui::Label::new(RichText::new(code.trim_end()).monospace().color(p[GREEN]).size(base - 1.0)));
            });
            ui.add_space(base * 0.5);
            continue;
        }
        if t.is_empty() {
            flush_para(ui, &mut para);
            i += 1;
            continue;
        }
        if let Some((lvl, h)) = heading_level(t) {
            flush_para(ui, &mut para);
            let mult = [1.0, 1.8, 1.5, 1.3, 1.15, 1.05, 1.0][lvl];
            ui.add_space(base * 0.3);
            ui.add(egui::Label::new(RichText::new(h).size(base * mult).strong().color(if lvl <= 2 { p[MAUVE] } else { p[BLUE] })));
            if lvl <= 2 {
                ui.separator();
            }
            ui.add_space(base * 0.3);
            i += 1;
            continue;
        }
        if is_rule(t) {
            flush_para(ui, &mut para);
            ui.separator();
            i += 1;
            continue;
        }
        if let Some(q) = t.strip_prefix('>') {
            flush_para(ui, &mut para);
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                let r = ui.available_rect_before_wrap();
                ui.painter().vline(r.left(), r.y_range(), Stroke::new(3.0, p[OV0]));
                ui.add_space(8.0);
                ui.add(egui::Label::new(inline(q.trim(), base, p[SUB0], p, ui.available_width())));
            });
            i += 1;
            continue;
        }
        if let Some((mark, body)) = list_item(t) {
            flush_para(ui, &mut para);
            ui.horizontal_top(|ui| {
                ui.add_space(8.0 + indent as f32 * 4.0);
                if mark == "[ ]" || mark == "[x]" {
                    let col = if mark == "[x]" { p[GREEN] } else { p[MAUVE] };
                    if ui.add(egui::Button::new(RichText::new(mark.as_str()).monospace().color(col).size(base)).frame(false)).on_hover_text("Click to toggle").clicked() {
                        toggle = Some(i);
                    }
                } else {
                    ui.label(RichText::new(mark).color(p[MAUVE]).size(base));
                }
                ui.add(egui::Label::new(inline(body, base, p[TEXT], p, ui.available_width())));
            });
            i += 1;
            continue;
        }
        if t.starts_with('|') {
            flush_para(ui, &mut para);
            ui.add(egui::Label::new(RichText::new(t).monospace().color(p[SUB1]).size(base - 1.0)));
            i += 1;
            continue;
        }
        if !para.is_empty() {
            para.push(' ');
        }
        para.push_str(t);
        i += 1;
    }
    flush_para(ui, &mut para);
    toggle
}
