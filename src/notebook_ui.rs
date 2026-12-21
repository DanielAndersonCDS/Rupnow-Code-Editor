//! Cell-based notebook editor (Colab-style boxes) for .ipynb documents.
//! The document text stays the editable percent view; this UI edits it cell by cell.
use crate::doc::Doc;
use crate::notebook::{self, Cell, Output};
use crate::settings::Settings;
use crate::syntax::{highlight, Lang};
use crate::theme::*;
use eframe::egui::{self, FontId, RichText};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

/// Things a notebook cell asks the app to do.
pub enum NAction {
    /// Run the code cells up to and including this one.
    RunCell(usize),
    /// A cell has keyboard focus (so shortcuts target this pane).
    Focus,
}

fn kind_name(kind: &str) -> &'static str {
    match kind {
        "markdown" => "Markdown",
        "raw" => "Raw",
        _ => "Code",
    }
}

fn kind_lang(kind: &str) -> Lang {
    match kind {
        "markdown" => Lang::Markdown,
        "raw" => Lang::Text,
        _ => Lang::Python,
    }
}

fn byte_at(s: &str, ci: usize) -> usize {
    s.char_indices().nth(ci).map(|(b, _)| b).unwrap_or(s.len())
}

/// Tab in a cell inserts spaces up to the next stop (instead of moving focus).
fn tab_stop(ui: &egui::Ui, id: egui::Id, text: &mut String, width: usize) -> bool {
    if !ui.memory(|m| m.has_focus(id)) {
        return false;
    }
    let Some(st) = egui::TextEdit::load_state(ui.ctx(), id) else { return false };
    let Some(r) = st.cursor.char_range() else { return false };
    if r.primary.index != r.secondary.index {
        return false;
    }
    if !ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab)) {
        return false;
    }
    let a = r.primary.index;
    let ba = byte_at(text, a);
    let ls = text[..ba].rfind('\n').map(|x| x + 1).unwrap_or(0);
    let col = text[ls..ba].chars().count();
    let n = width - col % width;
    text.replace_range(ba..ba, &" ".repeat(n));
    let mut st = st;
    st.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(a + n))));
    st.store(ui.ctx(), id);
    true
}

pub fn show(ui: &mut egui::Ui, doc: &mut Doc, s: &mut Settings, acts: &mut Vec<NAction>, images: &mut HashMap<u64, egui::TextureHandle>) {
    let p = pal(s.flavor);
    let mut cells = notebook::cells(&doc.text);
    if cells.is_empty() {
        cells.push(Cell { kind: "code".to_string(), source: String::new() });
    }
    let mut changed = false;
    let mut remove: Option<usize> = None;
    let mut mv: Option<(usize, bool)> = None;
    let mut insert: Option<(usize, &'static str)> = None;
    let notebook = doc.notebook.as_ref();

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.add_space(2.0);
        for i in 0..cells.len() {
            let kind = cells[i].kind.clone();
            let mut src = std::mem::take(&mut cells[i].source);
            let mut new_kind = kind.clone();
            let id = ui.id().with(("nb_cell", doc.id, i));
            egui::Frame::none()
                .fill(p[MANTLE])
                .stroke(egui::Stroke::new(1.0_f32, p[S1]))
                .rounding(egui::Rounding::same(6.0))
                .inner_margin(egui::Margin::same(8.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(format!("[{}]", i + 1)).small().monospace().color(p[OV0]));
                        egui::ComboBox::from_id_salt(("nb_kind", doc.id, i)).selected_text(kind_name(&kind)).width(86.0).show_ui(ui, |ui| {
                            ui.selectable_value(&mut new_kind, "code".to_string(), "Code");
                            ui.selectable_value(&mut new_kind, "markdown".to_string(), "Markdown");
                            ui.selectable_value(&mut new_kind, "raw".to_string(), "Raw");
                        });
                        if kind == "code" {
                            if ui.small_button("Run").on_hover_text("Run this cell (and the cells above it)").clicked() {
                                acts.push(NAction::RunCell(i));
                            }
                        }
                        if ui.small_button("↑").on_hover_text("Move up").clicked() {
                            mv = Some((i, true));
                        }
                        if ui.small_button("↓").on_hover_text("Move down").clicked() {
                            mv = Some((i, false));
                        }
                        if ui.small_button("×").on_hover_text("Delete cell").clicked() {
                            remove = Some(i);
                        }
                    });
                    ui.add_space(2.0);
                    let focused = ui.memory(|m| m.has_focus(id));
                    if new_kind == "markdown" && !focused {
                        let r = ui
                            .scope(|ui| {
                                if src.trim().is_empty() {
                                    ui.label(RichText::new("Empty markdown cell - click to edit").italics().color(p[OV0]));
                                } else {
                                    let _ = crate::md_preview::show(ui, &src, &p, s.font_size);
                                }
                            })
                            .response;
                        let hit = ui.interact(r.rect, id.with("edit_md"), egui::Sense::click());
                        if hit.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
                        }
                        if hit.clicked() {
                            ui.memory_mut(|m| m.request_focus(id));
                            acts.push(NAction::Focus);
                        }
                    } else {
                        let lang = kind_lang(&new_kind);
                        let font = FontId::new(s.font_size, egui::FontFamily::Monospace);
                        let lh = (s.font_size * s.line_height).round();
                        let cols = s.tok_colors(&p);
                        let plain = p[TEXT];
                        let mut layouter = |ui: &egui::Ui, text: &str, _w: f32| ui.fonts(|f| f.layout_job(highlight(lang, text, &font, lh, &cols, plain)));
                        if tab_stop(ui, id, &mut src, s.tab_width.max(1)) {
                            changed = true;
                        }
                        let rows = src.lines().count().max(1);
                        let resp = ui.add(
                            egui::TextEdit::multiline(&mut src)
                                .id(id)
                                .font(font.clone())
                                .desired_width(f32::INFINITY)
                                .desired_rows(rows.min(12))
                                .frame(false)
                                .margin(egui::Margin::ZERO)
                                .layouter(&mut layouter),
                        );
                        if resp.changed() {
                            changed = true;
                        }
                        if resp.has_focus() {
                            acts.push(NAction::Focus);
                        }
                    }
                    if let Some(nb) = notebook {
                        for o in nb.outputs_matching(&new_kind, &src) {
                            show_output(ui, o, &p, images);
                        }
                    }
                });
            if new_kind != cells[i].kind {
                cells[i].kind = new_kind;
                changed = true;
            }
            cells[i].source = src;
            ui.add_space(6.0);
        }
        let base = ui.id();
        ui.horizontal(|ui| {
            let mut add = |kind: &'static str, ui: &mut egui::Ui| {
                let at = cells.len();
                insert = Some((at, kind));
                ui.memory_mut(|m| m.request_focus(base.with(("nb_cell", doc.id, at))));
            };
            if ui.button("+ Code").clicked() {
                add("code", ui);
            }
            if ui.button("+ Markdown").clicked() {
                add("markdown", ui);
            }
        });
        ui.add_space(6.0);
    });

    if let Some(i) = remove {
        if i < cells.len() {
            cells.remove(i);
        }
        changed = true;
    }
    if let Some((i, up)) = mv {
        if cells.len() > 1 && i < cells.len() {
            let j = if up { i.saturating_sub(1) } else { (i + 1).min(cells.len() - 1) };
            if i != j {
                cells.swap(i, j);
                changed = true;
            }
        }
    }
    if let Some((at, kind)) = insert {
        let at = at.min(cells.len());
        cells.insert(at, Cell { kind: kind.to_string(), source: String::new() });
        changed = true;
    }
    if cells.is_empty() {
        cells.push(Cell { kind: "code".to_string(), source: String::new() });
        changed = true;
    }
    if changed {
        doc.text = notebook::render_text(&cells);
        doc.dirty = true;
    }
}

fn clip(s: &str) -> String {
    const MAX: usize = 8000;
    if s.chars().count() > MAX {
        let mut o: String = s.chars().take(MAX).collect();
        o.push_str("\n… (truncated)");
        o
    } else {
        s.to_string()
    }
}

fn output_frame(ui: &mut egui::Ui, p: &Pal, f: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::none().fill(p[CRUST]).rounding(4.0).inner_margin(egui::Margin::same(6.0)).show(ui, f);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_decodes() {
        assert_eq!(b64_decode("aGk=").unwrap(), b"hi");
        assert_eq!(b64_decode("aGVsbG8gd29ybGQ=").unwrap(), b"hello world");
        assert!(b64_decode("not base64!!").is_none());
    }
}

/// Read-only rendering of a saved cell output.
fn show_output(ui: &mut egui::Ui, o: &Output, p: &Pal, images: &mut HashMap<u64, egui::TextureHandle>) {
    ui.add_space(4.0);
    match o {
        Output::Stream { name, text } => {
            let color = if name == "stderr" { p[RED] } else { p[SUB1] };
            output_frame(ui, p, |ui| {
                ui.add(egui::Label::new(RichText::new(clip(text)).monospace().color(color).small()));
            });
        }
        Output::Text(t) => output_frame(ui, p, |ui| {
            ui.add(egui::Label::new(RichText::new(clip(t)).monospace().color(p[TEXT]).small()));
        }),
        Output::Error(t) => output_frame(ui, p, |ui| {
            ui.add(egui::Label::new(RichText::new(clip(t)).monospace().color(p[RED]).small()));
        }),
        Output::Html(h) => {
            ui.collapsing(RichText::new("HTML output").small().color(p[OV0]), |ui| {
                ui.add(egui::Label::new(RichText::new(clip(h)).monospace().small().color(p[SUB0])));
            });
        }
        Output::Image { mime, data } => {
            if mime == "image/svg+xml" {
                output_frame(ui, p, |ui| {
                    ui.label(RichText::new("[SVG output - export it to view]").italics().small().color(p[OV0]));
                });
            } else if let Some(tex) = texture(ui.ctx(), images, data) {
                let size = tex.size_vec2();
                let max = ui.available_width().max(80.0);
                let sc = (max / size.x).min(1.0);
                ui.add(egui::Image::new(egui::load::SizedTexture::new(tex.id(), size * sc)).max_width(max));
            } else {
                output_frame(ui, p, |ui| {
                    ui.label(RichText::new("[image output could not be decoded]").italics().small().color(p[OV0]));
                });
            }
        }
    }
}

fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut buf = 0u32;
    let mut n = 0u32;
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\n' | b'\r' | b' ' | b'\t' => continue,
            _ => return None,
        };
        buf = (buf << 6) | v as u32;
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((buf >> n) as u8);
        }
    }
    Some(out)
}

/// Decode an image output once and keep its texture.
fn texture<'a>(ctx: &egui::Context, cache: &'a mut HashMap<u64, egui::TextureHandle>, data: &str) -> Option<&'a egui::TextureHandle> {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    data.hash(&mut h);
    let key = h.finish();
    if !cache.contains_key(&key) {
        let bytes = b64_decode(data)?;
        let img = image::load_from_memory(&bytes).ok()?;
        let img = if img.width() > 2000 || img.height() > 2000 { img.thumbnail(2000, 2000) } else { img };
        let img = img.into_rgba8();
        let (w, hh) = (img.width() as usize, img.height() as usize);
        let ci = egui::ColorImage::from_rgba_unmultiplied([w, hh], img.as_raw());
        let tex = ctx.load_texture(format!("nb_out_{key}"), ci, egui::TextureOptions::LINEAR);
        cache.insert(key, tex);
    }
    cache.get(&key)
}
