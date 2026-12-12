//! The text editor for one document: gutter, highlighting, and editing keys.
use crate::doc::Doc;
use crate::run::Diag;
use crate::settings::Settings;
use crate::snippets;
use crate::syntax::{highlight, kind_at, Lang};
use crate::vim::{Mode, Outcome};
use crate::theme::*;
use eframe::egui::{self, text::CCursor, text::CCursorRange, Color32, FontId, Key, Modifiers};
use std::collections::HashMap;

/// Things the editor asks the app to do (Vim `:w`/`:q`, the colour menu).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum EditorAction {
    Save,
    Quit,
    ForceQuit,
    SaveQuit,
    OpenColors,
}

// ───────── text helpers (char index <-> byte index) ─────────
fn byte_at(text: &str, ci: usize) -> usize {
    text.char_indices().nth(ci).map(|(b, _)| b).unwrap_or(text.len())
}
fn char_at(text: &str, bi: usize) -> usize {
    text[..bi].chars().count()
}

/// Byte range of the whole lines touched by [ba, bb]; a selection ending at column 0 doesn't include that last line.
fn lines_span(text: &str, ba: usize, bb: usize) -> (usize, usize) {
    let start = text[..ba].rfind('\n').map(|x| x + 1).unwrap_or(0);
    let mut end_pos = bb;
    if bb > ba && text[..bb].ends_with('\n') {
        end_pos = bb - 1;
    }
    let end = text[end_pos..].find('\n').map(|x| end_pos + x).unwrap_or(text.len());
    (start, end.max(start))
}

/// Add or remove a line-comment prefix on the selected lines. Returns the new selection (char indices).
fn toggle_comment(text: &mut String, a: usize, b: usize, prefix: &str) -> (usize, usize) {
    let (ba, bb) = (byte_at(text, a), byte_at(text, b));
    let (s, e) = lines_span(text, ba, bb);
    let block = text[s..e].to_string();
    let nonblank: Vec<&str> = block.split('\n').filter(|l| !l.trim().is_empty()).collect();
    let all = !nonblank.is_empty() && nonblank.iter().all(|l| l.trim_start().starts_with(prefix));
    let indent = nonblank.iter().map(|l| l.len() - l.trim_start().len()).min().unwrap_or(0);
    let new: Vec<String> = block
        .split('\n')
        .map(|l| {
            if l.trim().is_empty() {
                return l.to_string();
            }
            if all {
                let ind = l.len() - l.trim_start().len();
                let rest = &l[ind + prefix.len()..];
                let rest = rest.strip_prefix(' ').unwrap_or(rest);
                format!("{}{}", &l[..ind], rest)
            } else {
                format!("{}{} {}", &l[..indent], prefix, &l[indent..])
            }
        })
        .collect();
    let joined = new.join("\n");
    text.replace_range(s..e, &joined);
    (char_at(text, s), char_at(text, s + joined.len()))
}

/// Indent or dedent the selected lines.
fn shift_lines(text: &mut String, a: usize, b: usize, width: usize, dedent: bool) -> (usize, usize) {
    let (ba, bb) = (byte_at(text, a), byte_at(text, b));
    let (s, e) = lines_span(text, ba, bb);
    let block = text[s..e].to_string();
    let pad = " ".repeat(width);
    let new: Vec<String> = block
        .split('\n')
        .map(|l| {
            if dedent {
                if let Some(r) = l.strip_prefix('\t') {
                    return r.to_string();
                }
                let n = l.chars().take(width).take_while(|c| *c == ' ').count();
                l[n..].to_string()
            } else if l.trim().is_empty() {
                l.to_string()
            } else {
                format!("{pad}{l}")
            }
        })
        .collect();
    let joined = new.join("\n");
    text.replace_range(s..e, &joined);
    (char_at(text, s), char_at(text, s + joined.len()))
}

struct Edit {
    from: usize,
    to: usize,
    ins: String,
    /// cursor (char index) after the edit
    cursor: usize,
    /// optional tab stop (absolute start char, length) to visit with Tab
    stop: Option<(usize, usize)>,
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Auto-closing brackets and quotes. In C it also adds the `;` after struct/enum/typedef/initializer braces.
fn autopair(text: &str, a: usize, b: usize, ch: char, lang: Lang) -> Option<Edit> {
    if matches!(lang, Lang::Text | Lang::Markdown | Lang::Data) {
        return None;
    }
    let (ba, bb) = (byte_at(text, a), byte_at(text, b));
    let sel = &text[ba..bb];
    let sel_n = sel.chars().count();
    let prev = text[..ba].chars().last();
    let next = text[bb..].chars().next();
    // typing a closer (or the same quote) right in front of it just steps over it
    if sel.is_empty() && matches!(ch, ')' | ']' | '}' | '"' | '\'') && next == Some(ch) {
        return Some(Edit { from: a, to: a + 1, ins: ch.to_string(), cursor: a + 1, stop: None });
    }
    let closer = match ch {
        '(' => ')',
        '[' => ']',
        '{' => '}',
        other => other,
    };
    match ch {
        '(' | '[' | '{' | '"' | '\'' => {
            if ch == '\'' && lang == Lang::Rust {
                return None; // lifetimes
            }
            if !sel.is_empty() {
                return Some(Edit { from: a, to: b, ins: format!("{ch}{sel}{closer}"), cursor: a + sel_n + 2, stop: None });
            }
            if ch == '"' || ch == '\'' {
                if prev == Some(ch) {
                    return None; // third quote of """
                }
                let nw = next.map(is_word).unwrap_or(false);
                let pw = prev.map(is_word).unwrap_or(false);
                if nw || (ch == '\'' && pw) || (ch == '"' && pw && lang != Lang::Python) {
                    return None; // apostrophes, or a quote glued to a word
                }
                return Some(Edit { from: a, to: a, ins: format!("{ch}{closer}"), cursor: a + 1, stop: None });
            }
            let next_ok = next.map(|c| c.is_whitespace() || ")]};,:".contains(c)).unwrap_or(true);
            if !next_ok {
                return None;
            }
            if ch == '{' && lang.is_c_family() {
                let ls = text[..ba].rfind('\n').map(|x| x + 1).unwrap_or(0);
                let line = text[ls..ba].trim();
                let words: Vec<&str> = line.split_whitespace().collect();
                let kw = |w: Option<&&str>| matches!(w.copied(), Some("struct") | Some("union") | Some("enum") | Some("class"));
                if words.first() == Some(&"typedef") && kw(words.get(1)) && words.len() <= 3 {
                    // typedef struct {  ->  typedef struct { } Name;   (Tab selects Name)
                    return Some(Edit { from: a, to: a, ins: "{} Name;".to_string(), cursor: a + 1, stop: Some((a + 3, 4)) });
                }
                if (kw(words.first()) && words.len() >= 2 && !line.contains('(')) || line.ends_with('=') {
                    return Some(Edit { from: a, to: a, ins: "{};".to_string(), cursor: a + 1, stop: None });
                }
            }
            Some(Edit { from: a, to: a, ins: format!("{ch}{closer}"), cursor: a + 1, stop: None })
        }
        '<' if lang.is_c_family() && sel.is_empty() => {
            let ls = text[..ba].rfind('\n').map(|x| x + 1).unwrap_or(0);
            if text[ls..ba].trim() == "#include" {
                Some(Edit { from: a, to: a, ins: "<>".to_string(), cursor: a + 1, stop: None })
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Backspace between an empty pair `()` `[]` `{}` `""` `''` removes both.
fn backspace_pair(text: &str, a: usize, b: usize, lang: Lang) -> Option<Edit> {
    if matches!(lang, Lang::Text | Lang::Markdown | Lang::Data) || a != b || a == 0 {
        return None;
    }
    let ba = byte_at(text, a);
    let prev = text[..ba].chars().last()?;
    let next = text[ba..].chars().next()?;
    if matches!((prev, next), ('(', ')') | ('[', ']') | ('{', '}') | ('"', '"') | ('\'', '\'')) {
        Some(Edit { from: a - 1, to: a + 1, ins: String::new(), cursor: a - 1, stop: None })
    } else {
        None
    }
}

/// Tab with no selection: expand a snippet (`typedef` + Tab), else jump to the next tab stop.
fn tab_smart(doc: &mut Doc, s: &Settings, a: usize, b: usize) -> Option<(usize, usize)> {
    if !s.autofill || a != b {
        return None;
    }
    let ba = byte_at(&doc.text, a);
    let (ws, word) = {
        let before = &doc.text[..ba];
        let ws = before
            .rfind(|c: char| !is_word(c))
            .map(|p| p + before[p..].chars().next().map(|c| c.len_utf8()).unwrap_or(1))
            .unwrap_or(0);
        (ws, before[ws..].to_string())
    };
    if !word.is_empty() {
        let ls = doc.text[..ws].rfind('\n').map(|x| x + 1).unwrap_or(0);
        if doc.text[ls..ws].trim().is_empty() {
            if let Some(tpl) = snippets::template(doc.lang, &word) {
                let indent = doc.text[ls..ws].to_string();
                let exp = snippets::expand(tpl, &indent, s.tab_width.max(1));
                doc.text.replace_range(ws..ba, &exp.text);
                let base = char_at(&doc.text, ws);
                let total = doc.text.chars().count();
                let abs: Vec<(usize, usize)> = exp.stops.iter().map(|(st, len)| (base + st, *len)).collect();
                let first = abs[0];
                // later stops are remembered as "characters after the stop", which stays valid while you type before it
                doc.stops = abs.iter().skip(1).map(|(st, len)| (total - (st + len), *len)).collect();
                return Some((first.0, first.0 + first.1));
            }
        }
    }
    if let Some(&(tail, len)) = doc.stops.first() {
        let total = doc.text.chars().count();
        if total >= tail + len {
            let start = total - tail - len;
            if start >= a && start - a <= 400 {
                doc.stops.remove(0);
                return Some((start, start + len));
            }
        }
        doc.stops.clear();
    }
    None
}

/// Auto-close, Tab / Shift+Tab, Enter (auto-indent) and Ctrl+/ — applied before the TextEdit sees the keys.
fn keys_inner(ui: &egui::Ui, doc: &mut Doc, s: &Settings, id: egui::Id) {
    if !ui.memory(|m| m.has_focus(id)) {
        return;
    }
    let lang = doc.lang;

    // ── auto-close pairs and Backspace-deletes-the-pair ──
    if s.autofill && !matches!(lang, Lang::Text | Lang::Markdown | Lang::Data) {
        let typed: Option<char> = ui.input(|i| {
            let mut it = i.events.iter().filter_map(|e| match e {
                egui::Event::Text(t) if t.chars().count() == 1 => t.chars().next(),
                _ => None,
            });
            let first = it.next();
            if it.next().is_some() {
                None
            } else {
                first
            }
        });
        let bs = ui.input(|i| i.key_pressed(Key::Backspace) && !i.modifiers.any());
        if typed.is_some() || bs {
            if let Some(mut st) = egui::TextEdit::load_state(ui.ctx(), id) {
                if let Some(r) = st.cursor.char_range() {
                    let (a, b) = (r.primary.index.min(r.secondary.index), r.primary.index.max(r.secondary.index));
                    let edit = match typed {
                        Some(ch) => autopair(&doc.text, a, b, ch, lang),
                        None => backspace_pair(&doc.text, a, b, lang),
                    };
                    if let Some(e) = edit {
                        ui.input_mut(|i| {
                            if typed.is_some() {
                                i.events.retain(|ev| !matches!(ev, egui::Event::Text(t) if t.chars().count() == 1));
                            } else {
                                i.consume_key(Modifiers::NONE, Key::Backspace);
                            }
                        });
                        let (bf, bt) = (byte_at(&doc.text, e.from), byte_at(&doc.text, e.to));
                        doc.text.replace_range(bf..bt, &e.ins);
                        if let Some((start, len)) = e.stop {
                            let total = doc.text.chars().count();
                            if total >= start + len {
                                doc.stops = vec![(total - start - len, len)];
                            }
                        }
                        doc.dirty = true;
                        st.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(e.cursor))));
                        st.store(ui.ctx(), id);
                        return;
                    }
                }
            }
        }
    }

    let (shift_tab, tab, enter, comment) = ui.input_mut(|i| {
        let st = i.consume_key(Modifiers::SHIFT, Key::Tab);
        let t = !st && i.consume_key(Modifiers::NONE, Key::Tab);
        let e = s.auto_indent && i.consume_key(Modifiers::NONE, Key::Enter);
        let c = i.consume_key(Modifiers::COMMAND, Key::Slash);
        (st, t, e, c)
    });
    if !(shift_tab || tab || enter || comment) {
        return;
    }
    if comment && lang.comment().is_empty() {
        return;
    }
    let Some(mut st) = egui::TextEdit::load_state(ui.ctx(), id) else { return };
    let Some(r) = st.cursor.char_range() else { return };
    let (a, b) = (r.primary.index.min(r.secondary.index), r.primary.index.max(r.secondary.index));
    let width = s.tab_width.max(1);

    let (na, nb) = if comment {
        toggle_comment(&mut doc.text, a, b, lang.comment())
    } else if shift_tab {
        shift_lines(&mut doc.text, a, b, width, true)
    } else if tab {
        match tab_smart(doc, s, a, b) {
            Some(range) => range,
            None => {
                let (ba, bb) = (byte_at(&doc.text, a), byte_at(&doc.text, b));
                if doc.text[ba..bb].contains('\n') {
                    shift_lines(&mut doc.text, a, b, width, false)
                } else {
                    let ls = doc.text[..ba].rfind('\n').map(|x| x + 1).unwrap_or(0);
                    let col = doc.text[ls..ba].chars().count();
                    let n = width - col % width;
                    doc.text.replace_range(ba..bb, &" ".repeat(n));
                    (a + n, a + n)
                }
            }
        }
    } else {
        let (ba, bb) = (byte_at(&doc.text, a), byte_at(&doc.text, b));
        let ls = doc.text[..ba].rfind('\n').map(|x| x + 1).unwrap_or(0);
        let indent: String = doc.text[ls..ba].chars().take_while(|c| *c == ' ' || *c == '\t').collect();
        let extra = " ".repeat(width);
        let before = doc.text[..ba].trim_end_matches(' ').chars().last();
        let after = doc.text[bb..].chars().next();
        let closes = matches!((before, after), (Some('{'), Some('}')) | (Some('('), Some(')')) | (Some('['), Some(']')));
        let opens = matches!(before, Some('{') | Some('(') | Some('[')) || (lang == Lang::Python && before == Some(':'));
        let (ins, off) = if closes {
            let mid = format!("\n{indent}{extra}");
            let off = mid.chars().count();
            (format!("{mid}\n{indent}"), off)
        } else if opens {
            let t = format!("\n{indent}{extra}");
            let n = t.chars().count();
            (t, n)
        } else {
            let t = format!("\n{indent}");
            let n = t.chars().count();
            (t, n)
        };
        doc.text.replace_range(ba..bb, &ins);
        (a + off, a + off)
    };
    doc.dirty = true;
    st.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(na), CCursor::new(nb))));
    st.store(ui.ctx(), id);
}

/// Keys that Vim's Normal/Visual/Command modes take over (text typed, Esc, Enter, Backspace, Ctrl-R/D/U).
fn vim_event_keys(e: &egui::Event) -> Vec<String> {
    match e {
        egui::Event::Text(t) => t.chars().map(|c| c.to_string()).collect(),
        egui::Event::Key { key, pressed: true, modifiers, .. } => {
            let k = match (*key, modifiers.command) {
                (Key::Escape, false) => "Esc",
                (Key::Enter, false) => "Enter",
                (Key::Backspace, false) => "BS",
                (Key::OpenBracket, true) => "Esc",
                (Key::R, true) => "C-r",
                (Key::D, true) => "C-d",
                (Key::U, true) => "C-u",
                _ => return Vec::new(),
            };
            vec![k.to_string()]
        }
        _ => Vec::new(),
    }
}

/// Vim mode. Returns None to let the normal editing keys run (Insert mode),
/// or Some(follow) when Vim handled this frame (follow = caret index to scroll to).
fn vim_keys(ui: &egui::Ui, doc: &mut Doc, s: &Settings, id: egui::Id, acts: &mut Vec<EditorAction>) -> Option<Option<usize>> {
    let mut st = egui::TextEdit::load_state(ui.ctx(), id)?;
    let r = st.cursor.char_range()?;
    let (sec, pri) = (r.secondary.index, r.primary.index);

    if doc.vim.mode == Mode::Insert {
        let esc = ui.input_mut(|i| {
            let a = i.consume_key(Modifiers::NONE, Key::Escape);
            let b = i.consume_key(Modifiers::COMMAND, Key::OpenBracket);
            a || b
        });
        if !esc {
            return None;
        }
        doc.vim.leave_insert(&doc.text, pri);
        let (a, b) = doc.vim.display(&doc.text);
        doc.vim.last_range = (a, b);
        st.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(a), CCursor::new(b))));
        st.store(ui.ctx(), id);
        return Some(Some(b));
    }

    if (sec, pri) != doc.vim.last_range {
        doc.vim.sync_external(pri); // mouse click or arrow keys moved the caret
    }
    let evs: Vec<egui::Event> = ui.input(|i| i.events.clone());
    let keys: Vec<String> = evs.iter().flat_map(vim_event_keys).collect();
    if keys.is_empty() {
        return Some(None);
    }
    ui.input_mut(|i| i.events.retain(|e| vim_event_keys(e).is_empty()));

    let mut res = Outcome::default();
    for k in &keys {
        let o = doc.vim.feed(&mut doc.text, k, s.tab_width);
        res.merge(o);
    }
    if res.changed {
        doc.dirty = true;
        doc.stops.clear();
    }
    if let Some(c) = res.copy.take() {
        ui.ctx().copy_text(c);
    }
    if res.save && res.quit {
        acts.push(EditorAction::SaveQuit);
    } else if res.save {
        acts.push(EditorAction::Save);
    } else if res.quit {
        acts.push(if res.force_quit { EditorAction::ForceQuit } else { EditorAction::Quit });
    }
    let (a, b) = doc.vim.display(&doc.text);
    doc.vim.last_range = (a, b);
    st.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(a), CCursor::new(b))));
    st.store(ui.ctx(), id);
    Some(Some(b))
}

fn keys(ui: &egui::Ui, doc: &mut Doc, s: &Settings, id: egui::Id, acts: &mut Vec<EditorAction>) -> Option<usize> {
    if !ui.memory(|m| m.has_focus(id)) {
        return None;
    }
    if s.vim_mode {
        if let Some(follow) = vim_keys(ui, doc, s, id, acts) {
            return follow;
        }
    }
    keys_inner(ui, doc, s, id);
    None
}

pub fn show(ui: &mut egui::Ui, doc: &mut Doc, s: &mut Settings, diags: &[Diag], jump: &mut Option<(usize, usize)>, acts: &mut Vec<EditorAction>) {
    let p = pal(s.flavor);
    let id = doc.editor_id();
    let font = FontId::new(s.font_size, egui::FontFamily::Monospace);
    let lh = (s.font_size * s.line_height).round();
    let cols = s.tok_colors(&p);
    let plain = p[TEXT];
    let acc = s.accent_color(&p);
    let lang = doc.lang;
    let mut follow = keys(ui, doc, &*s, id, acts);

    let mut scroll_to: Option<usize> = None;
    if let Some((l, c)) = jump.take() {
        let mut idx = 0;
        for (n, line) in doc.text.split('\n').enumerate() {
            if n + 1 == l {
                idx += c.saturating_sub(1).min(line.chars().count());
                break;
            }
            idx += line.chars().count() + 1;
        }
        if let Some(mut st) = egui::TextEdit::load_state(ui.ctx(), id) {
            st.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(idx))));
            st.store(ui.ctx(), id);
        }
        ui.memory_mut(|m| m.request_focus(id));
        scroll_to = Some(idx);
    }

    let mut marks: HashMap<usize, u8> = HashMap::new();
    {
        let file = doc.path.as_ref().or(doc.scratch.as_ref());
        for d in diags {
            if !d.file.is_empty() && file.map(|f| f.ends_with(&d.file)).unwrap_or(false) {
                let e = marks.entry(d.line).or_insert(0);
                *e = (*e).max(if d.level == "error" { 2 } else { 1 });
            }
        }
    }
    let nlines = doc.text.bytes().filter(|b| *b == b'\n').count() + 1;
    let w = nlines.to_string().len().max(2);
    let cur_line = doc.cur.0;
    let (gutter, hl_line, vim_on) = (s.show_gutter, s.highlight_line, s.vim_mode);
    let gutter_col = s.uc("gutter", p[S2]);
    let h = ui.available_height();
    let view = ui.available_rect_before_wrap();
    let mut changed = false;
    let mut new_cur = doc.cur;

    // Dragging a selection past the edge scrolls the view: the previous frame measured how far
    // the pointer is outside, and we apply it to the scroll offset now.
    let (sx, sy) = doc.scroll;
    let (ax, ay) = std::mem::take(&mut doc.auto);
    let mut sa = egui::ScrollArea::both().auto_shrink([false, false]);
    if ax != 0.0 || ay != 0.0 {
        sa = sa.scroll_offset(egui::vec2((sx + ax).max(0.0), (sy + ay).max(0.0)));
    }
    let mut new_auto = (0.0f32, 0.0f32);
    let mut new_scroll = doc.scroll;

    ui.push_id(doc.id, |ui| {
        let res = sa.show(ui, |ui| {
            ui.horizontal_top(|ui| {
                if gutter {
                    let mut job = egui::text::LayoutJob::default();
                    for n in 1..=nlines {
                        let color = match marks.get(&n) {
                            Some(2) => p[RED],
                            Some(_) => p[YELLOW],
                            None if n == cur_line => p[SUB0],
                            None => gutter_col,
                        };
                        let t = if n < nlines { format!("{n:>w$}\n") } else { format!("{n:>w$}") };
                        job.append(&t, 0.0, egui::TextFormat { font_id: font.clone(), color, line_height: Some(lh), ..Default::default() });
                    }
                    ui.add(egui::Label::new(job).selectable(false));
                    ui.add_space(10.0);
                }
                let mut layouter =
                    |ui: &egui::Ui, text: &str, _w: f32| ui.fonts(|f| f.layout_job(highlight(lang, text, &font, lh, &cols, plain)));
                let out = egui::TextEdit::multiline(&mut doc.text)
                    .id(id)
                    .font(font.clone())
                    .frame(false)
                    .margin(egui::Margin::ZERO)
                    .lock_focus(true)
                    .desired_width(f32::INFINITY)
                    .min_size(egui::vec2(0.0, h))
                    .layouter(&mut layouter)
                    .show(ui);
                if vim_on {
                    // keep Esc inside the editor (Vim needs it) instead of dropping focus
                    ui.memory_mut(|m| {
                        m.set_focus_lock_filter(id, egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true })
                    });
                }
                if out.response.changed() {
                    changed = true;
                }
                if let Some(r) = out.state.cursor.char_range() {
                    let c = out.galley.from_ccursor(r.primary);
                    new_cur = (c.pcursor.paragraph + 1, c.pcursor.offset + 1);
                    if hl_line {
                        let row = out.galley.pos_from_cursor(&c).translate(out.galley_pos.to_vec2());
                        let rect = egui::Rect::from_x_y_ranges(ui.clip_rect().x_range(), row.y_range());
                        ui.painter().rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(acc.r(), acc.g(), acc.b(), 16));
                    }
                }
                if let Some(ci) = scroll_to.take() {
                    let c = out.galley.from_ccursor(CCursor::new(ci));
                    let r = out.galley.pos_from_cursor(&c).translate(out.galley_pos.to_vec2());
                    ui.scroll_to_rect(r.expand2(egui::vec2(0.0, r.height() * 5.0)), Some(egui::Align::Center));
                } else if let Some(ci) = follow.take() {
                    // Vim moved the caret: scroll just enough to keep it visible
                    let c = out.galley.from_ccursor(CCursor::new(ci));
                    let r = out.galley.pos_from_cursor(&c).translate(out.galley_pos.to_vec2());
                    ui.scroll_to_rect(r.expand2(egui::vec2(0.0, r.height() * 2.0)), None);
                }
                if out.response.dragged() {
                    if let Some(pos) = ui.input(|i| i.pointer.latest_pos()) {
                        let m = 24.0f32;
                        let speed = |over: f32| over.min(120.0) * 0.35;
                        let dy = if pos.y > view.bottom() - m {
                            speed(pos.y - (view.bottom() - m))
                        } else if pos.y < view.top() + m {
                            -speed((view.top() + m) - pos.y)
                        } else {
                            0.0
                        };
                        let dx = if pos.x > view.right() - m {
                            speed(pos.x - (view.right() - m))
                        } else if pos.x < view.left() + m {
                            -speed((view.left() + m) - pos.x)
                        } else {
                            0.0
                        };
                        if dx != 0.0 || dy != 0.0 {
                            new_auto = (dx, dy);
                            ui.ctx().request_repaint();
                        }
                    }
                }
                // right-click: change the colour of the token under the pointer, or open the colour editor
                if out.response.secondary_clicked() {
                    let kind = ui.input(|i| i.pointer.interact_pos()).and_then(|pos| {
                        let c = out.galley.cursor_from_pos(pos - out.galley_pos);
                        kind_at(lang, &doc.text, c.ccursor.index)
                    });
                    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("rupnow_ctx_kind"), kind));
                }
                out.response.context_menu(|ui| {
                    let kind = ui.ctx().data(|d| d.get_temp::<Option<usize>>(egui::Id::new("rupnow_ctx_kind"))).flatten();
                    if let Some(k) = kind {
                        let k = k.min(TOKS.len() - 1);
                        let name = TOKS[k].0;
                        let c = cols[k];
                        let mut rgb = [c.r(), c.g(), c.b()];
                        ui.horizontal(|ui| {
                            ui.label(format!("{name} color"));
                            if ui.color_edit_button_srgb(&mut rgb).changed() {
                                s.syn.insert(name.to_string(), rgb);
                            }
                        });
                        if s.syn.contains_key(name) && ui.button(format!("Reset {name} color")).clicked() {
                            s.syn.remove(name);
                            ui.close_menu();
                        }
                        ui.separator();
                    }
                    if ui.button("All editor colors...").clicked() {
                        acts.push(EditorAction::OpenColors);
                        ui.close_menu();
                    }
                    ui.checkbox(&mut s.vim_mode, "Vim keybindings");
                });
            });
        });
        new_scroll = (res.state.offset.x, res.state.offset.y);
    });
    doc.scroll = new_scroll;
    doc.auto = new_auto;
    doc.cur = new_cur;
    if changed {
        doc.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comment_toggle_roundtrip() {
        let mut t = "a\n  b\n".to_string();
        let n = t.chars().count();
        toggle_comment(&mut t, 0, n, "//");
        assert_eq!(t, "// a\n//   b\n");
        let n = t.chars().count();
        toggle_comment(&mut t, 0, n, "//");
        assert_eq!(t, "a\n  b\n");
    }

    #[test]
    fn autopair_rules() {
        // plain pair
        let e = autopair("", 0, 0, '(', Lang::C).unwrap();
        assert_eq!((e.ins.as_str(), e.cursor), ("()", 1));
        // typedef struct { -> adds "} Name;" and a stop on Name
        let t = "typedef struct ";
        let n = t.chars().count();
        let e = autopair(t, n, n, '{', Lang::C).unwrap();
        assert_eq!(e.ins, "{} Name;");
        assert_eq!(e.stop, Some((n + 3, 4)));
        // struct Foo { -> };
        let t = "struct Foo ";
        let n = t.chars().count();
        assert_eq!(autopair(t, n, n, '{', Lang::C).unwrap().ins, "{};");
        // initializer
        let t = "int a[] = ";
        let n = t.chars().count();
        assert_eq!(autopair(t, n, n, '{', Lang::C).unwrap().ins, "{};");
        // step over an existing closer
        let e = autopair("()", 1, 1, ')', Lang::C).unwrap();
        assert_eq!((e.from, e.to, e.cursor), (1, 2, 2));
        // no pairing in front of a word, none for Rust lifetimes
        assert!(autopair("foo", 0, 0, '(', Lang::C).is_none());
        assert!(autopair("", 0, 0, '\'', Lang::Rust).is_none());
        // backspace removes the empty pair
        let e = backspace_pair("{}", 1, 1, Lang::Rust).unwrap();
        assert_eq!((e.from, e.to), (0, 2));
    }
}
