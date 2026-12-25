//! Note, canvas and property views.
use super::app::*;
use super::canvas::CanvasView;
use super::editor::{self, Complete};
use super::icons::{self, Icon};
use super::reader::{Act, Dest, Reader};
use super::theme;
use super::widgets::{self, row};
use crate::core::parse;
use crate::core::{fuzzy, stem};
use eframe::egui::{self, Align, Color32, Key, Modifiers, RichText, ScrollArea, TextEdit, Ui, text::CCursor, text_selection::CCursorRange, vec2};
use serde_yaml_ng::Value;
use std::ops::Range;

impl App {
    pub(super) fn props_ui(&mut self, ui: &mut Ui, p: &str) {
        let text = self.text(p).cloned().unwrap_or_default();
        let head = parse::frontmatter_range(&text).map_or("", |r| &text[r]);
        let h = egui::util::hash(head);
        let props = parse::frontmatter(&text);
        if props.is_empty() && !head.lines().all(|l| l.trim() == "---" || l.trim().is_empty()) {
            ui.label("These properties aren’t valid YAML. Fix them in the editor.");
            return;
        }
        if self.props_edit.as_ref().is_none_or(|e| e.0 != p || e.1 != h) {
            let show = |v: &Value| match v {
                Value::Mapping(_) | Value::Tagged(_) => "(nested value)".to_string(),
                v => parse::list_text(v),
            };
            self.props_edit = Some((p.into(), h, props.iter().map(|(k, v)| (k.clone(), show(v))).collect()));
        }
        let mut commit = false;
        let edit = &mut self.props_edit.as_mut().unwrap().2;
        let mut del = None;
        for (i, (k, v)) in edit.iter_mut().enumerate() {
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    commit |= ui.add(TextEdit::singleline(k).desired_width(76.0).hint_text("Name")).lost_focus();
                    let nested = matches!(props.get(i).map(|p| &p.1), Some(Value::Mapping(_) | Value::Tagged(_)));
                    if v == "true" || v == "false" {
                        let mut b = v == "true";
                        if ui.checkbox(&mut b, "").changed() {
                            *v = b.to_string();
                            commit = true;
                        }
                    } else {
                        let w = (ui.available_width() - 46.0).max(60.0);
                        commit |= ui.add_enabled(!nested, TextEdit::singleline(v).desired_width(w).hint_text("Value")).lost_focus();
                    }
                    if widgets::icon_button(ui, &self.theme, Icon::Close, "Remove Property", false).clicked() {
                        del = Some(i);
                    }
                });
            });
        }
        if ui.button("Add Property").clicked() {
            edit.push((String::new(), String::new()));
        }
        ui.label(RichText::new("Separate list values with commas.").small().color(self.theme.muted));
        let mut old: Vec<Option<Value>> = props.iter().map(|x| Some(x.1.clone())).collect();
        old.resize(edit.len(), None);
        if let Some(i) = del {
            edit.remove(i);
            old.remove(i);
            commit = true;
        }
        if commit {
            let new: Vec<(String, Value)> = edit
                .iter()
                .zip(old)
                .filter(|((k, _), _)| !k.trim().is_empty())
                .map(|((k, v), o)| (k.trim().to_string(), parse::value_from(v, o.as_ref(), k)))
                .collect();
            if new != props {
                self.jobs.push(Job::Text(p.into(), parse::set_frontmatter(&text, &new)));
            }
        }
    }

    pub(super) fn column<R>(&self, ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> R {
        let full = ui.available_width();
        let w = self.settings.line_width.min(full - 32.0).max(120.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(((full - w) / 2.0).max(0.0));
            ui.vertical(|ui| {
                ui.set_width(w);
                f(ui)
            })
            .inner
        })
        .inner
    }

    pub(super) fn canvas_ui(&mut self, ui: &mut Ui, path: &str) {
        let v = self.vault.as_mut().unwrap();
        let c = self.canvases.entry(path.into()).or_insert_with(|| CanvasView::new(&v.files[path].text));
        let (acts, save) = c.ui(ui, v, &self.theme, &mut self.cache, path, self.settings.font_size);
        for (from, a) in acts {
            if let Act::Open(dest, new) = a {
                self.jobs.push(Job::Follow { from, dest, new });
            }
        }
        if let Some(j) = save {
            let r = v.write(path, &j);
            self.check(r);
        }
    }

    pub(super) fn read_ui(&mut self, ui: &mut Ui, pi: usize, path: &str) {
        let Some(text) = self.text(path).cloned() else { return };
        let pane = &mut self.panes[pi];
        let goto = pane.tabs[pane.active].goto.take();
        let meta = parse::parse(&text);
        let head = goto.and_then(|l| meta.headings.iter().rposition(|h| h.line <= l));
        let mut acts = vec![];
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let mut cache = std::mem::take(&mut self.cache);
            self.column(ui, |ui| {
                ui.add_space(12.0);
                ui.label(RichText::new(stem(path)).font(theme::bold(self.settings.font_size * 1.9)));
                if !meta.props.is_empty() {
                    egui::Grid::new("properties").spacing([18.0, 4.0]).show(ui, |ui| {
                        for (k, v) in &meta.props {
                            ui.label(RichText::new(k).color(self.theme.muted));
                            ui.label(parse::list_text(v));
                            ui.end_row();
                        }
                    });
                    ui.separator();
                }
                let v = self.vault.as_ref().unwrap();
                let mut rd = Reader::new(v, &self.theme, &mut cache, self.settings.font_size, path);
                rd.scroll_heading = head;
                rd.show(ui, &text);
                acts = rd.acts;
                ui.add_space(ui.clip_rect().height() * 0.4);
            });
            self.cache = cache;
        });
        for a in acts {
            self.jobs.push(match a {
                Act::Open(dest, new) => Job::Follow { from: path.into(), dest, new },
                Act::Task(at) => Job::Task(path.into(), at),
            });
        }
    }

    pub(super) fn candidates(&self, c: &Complete, from: &str) -> Vec<(String, String)> {
        let v = self.vault.as_ref().unwrap();
        let mut out: Vec<(i32, String, String)> = vec![];
        let mut add = |q: &str, show: String, ins: String| {
            if let Some(s) = fuzzy(q, &show) {
                out.push((s, show, ins));
            }
        };
        match c {
            Complete::Note(q) => {
                for (p, f) in v.files.iter().filter(|(p, _)| *p != from) {
                    let l = v.link_text(p);
                    add(q, l.clone(), l.clone());
                    for a in &f.meta.aliases {
                        add(q, format!("{a} → {l}"), format!("{l}|{a}"));
                    }
                }
            }
            Complete::Heading(n, q) => {
                let p = v.resolve(n, from).unwrap_or_default();
                let live = self.docs.get(&p).map(|d| parse::parse(&d.text).headings);
                let hs = live.or_else(|| v.files.get(&p).map(|f| f.meta.headings.clone())).unwrap_or_default();
                for h in hs {
                    let clean: String = h.text.chars().filter(|c| !"[]|#^".contains(*c)).collect();
                    add(q, h.text, format!("{n}#{clean}"));
                }
            }
            Complete::Tag(q) => {
                for (t, _) in v.tags().into_iter().filter(|(t, _)| t != q) {
                    add(q, t.clone(), t);
                }
            }
        }
        out.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        out.into_iter().take(8).map(|x| (x.1, x.2)).collect()
    }

    pub(super) fn edit_ui(&mut self, ui: &mut Ui, pi: usize, path: &str) {
        let ctx = ui.ctx().clone();
        let pane = &mut self.panes[pi];
        let tab = &mut pane.tabs[pane.active];
        let id = Self::editor_id(tab);
        let mut goto = tab.goto.take().map(|l| (l, l));
        let mut st = TextEdit::load_state(&ctx, id).unwrap_or_default();
        let Some(mut text) = self.text(path).cloned() else { return };
        let original = text.clone();
        let range = |st: &egui::text_edit::TextEditState| {
            st.cursor.char_range().map(|r| {
                let r = r.as_sorted_char_range();
                r.start.0..r.end.0
            })
        };
        if self.focus == pi && std::mem::take(&mut self.focus_editor) {
            ctx.memory_mut(|m| m.request_focus(id));
        }
        let focused = ctx.memory(|m| m.has_focus(id)) && self.dialog.is_none();
        if focused && self.focus != pi {
            self.focus = pi;
        }

        let mut finds: Vec<Range<usize>> = vec![];
        if self.find.open && self.focus == pi {
            let mut select = None;
            finds = self.find_ui(ui, &mut text, &mut select);
            if let Some(b) = select {
                let r: Range<usize> = b;
                let (a, z) = (editor::chars(&text, r.start), editor::chars(&text, r.end));
                st.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(a), CCursor::new(z))));
                st.clone().store(&ctx, id);
                let l = editor::line_of(&text, a);
                goto = Some((l, l));
            }
        }

        // Completion is decided before the editor receives any keys.
        let cur = range(&st).filter(|r| r.is_empty()).map(|r| r.start);
        let comp = cur.filter(|_| focused).and_then(|c| editor::completing(&text, c));
        let comp = comp.filter(|c| self.complete_off != Some(c.0));
        let cands = comp.as_ref().map(|c| self.candidates(&c.1, path)).unwrap_or_default();
        let mut accept = None;
        let key = |k: Key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        if !cands.is_empty() {
            self.complete_sel = self.complete_sel.min(cands.len() - 1);
            if key(Key::ArrowDown) {
                self.complete_sel = (self.complete_sel + 1) % cands.len();
            }
            if key(Key::ArrowUp) {
                self.complete_sel = (self.complete_sel + cands.len() - 1) % cands.len();
            }
            if key(Key::Enter) || key(Key::Tab) {
                accept = Some(self.complete_sel);
            }
            if key(Key::Escape) {
                self.complete_off = comp.as_ref().map(|c| c.0);
            }
        } else {
            self.complete_sel = 0;
            if comp.is_none() {
                self.complete_off = None;
            }
        }
        let set = |st: &mut egui::text_edit::TextEditState, r: Range<usize>| {
            st.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(r.start), CCursor::new(r.end))));
            st.clone().store(&ctx, id);
        };
        if focused && accept.is_none() && let Some(r) = range(&st) {
            if r.is_empty() && ctx.input(|i| i.key_pressed(Key::Enter) && i.modifiers.is_none())
                && let Some(c) = editor::enter(&mut text, r.start)
            {
                key(Key::Enter);
                set(&mut st, c..c);
            }
            let multi = text.chars().skip(r.start).take(r.len()).any(|c| c == '\n');
            if multi || editor::is_list(&text, r.start) {
                if ctx.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::Tab)) {
                    let r = editor::map_lines(&mut text, r, editor::dedent);
                    set(&mut st, r);
                } else if key(Key::Tab) {
                    let r = editor::map_lines(&mut text, r, editor::indent);
                    set(&mut st, r);
                }
            }
        }

        let live = self.settings.live_preview;
        let sel = range(&st);
        let active = sel.clone().filter(|_| focused).map(|r| editor::line_of(&text, r.start)..editor::line_of(&text, r.end) + 1);
        let theme = self.theme.clone();
        let size = self.settings.font_size;
        let galleys = &mut self.galleys;
        if galleys.len() > 40 {
            galleys.clear();
        }
        let ppp = ctx.pixels_per_point();
        let mut layouter = |ui: &Ui, buf: &dyn egui::TextBuffer, w: f32| {
            let s = buf.as_str();
            let k = egui::util::hash((s, w.to_bits(), &active, &finds, size.to_bits(), live, theme.dark, ppp.to_bits()));
            galleys
                .entry(k)
                .or_insert_with(|| {
                    let o = editor::Opts { theme: &theme, size, live, active: active.clone(), find: &finds };
                    let mut job = editor::job(s, &o);
                    job.wrap.max_width = w;
                    ui.painter().layout_job(job)
                })
                .clone()
        };
        let width = self.settings.line_width;
        let mut clicked = None;
        let mut popup = None;
        let mut picked = None;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let full = ui.available_width();
            let w = width.min(full - 32.0).max(120.0);
            let min_h = ui.available_height() - 12.0;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(((full - w) / 2.0).max(0.0));
                let out = TextEdit::multiline(&mut text)
                    .id(id)
                    .frame(egui::Frame::NONE)
                    .margin(egui::Margin::symmetric(0, 12))
                    .desired_width(w)
                    .min_size(vec2(w, min_h))
                    .lock_focus(true)
                    .hint_text("Start writing. Type [[ to link a note or # to add a tag.")
                    .layouter(&mut layouter)
                    .show(ui);
                // Task boxes: the layout leaves a transparent character in their place. A box typed
                // by the person is visible text and stays as it is.
                let is_box = |c: &char| matches!(c, '☑' | '☐');
                let job = &out.galley.job;
                let ours = job.sections.iter().flat_map(|s| {
                    let text = &job.text[s.byte_range.start.0..s.byte_range.end.0];
                    text.chars().filter(is_box).map(|_| s.format.color == Color32::TRANSPARENT)
                });
                let glyphs = out.galley.rows.iter().flat_map(|r| r.glyphs.iter().map(move |g| (r.pos, g))).filter(|g| is_box(&g.1.chr));
                for ((at, g), _) in glyphs.zip(ours).filter(|x| x.1) {
                    let r = g.logical_rect().translate(at.to_vec2() + out.galley_pos.to_vec2());
                    widgets::checkbox(ui.painter(), &self.theme, icons::square(r.center(), size * 1.02), g.chr == '☑', false);
                }
                let resp = &out.response.response;
                if resp.clicked() && let Some(p) = resp.interact_pointer_pos() {
                    clicked = Some((out.galley.cursor_from_pos(p - out.galley_pos).index.0, ui.input(|i| i.modifiers.command)));
                }
                if let Some((l, _)) = goto {
                    let c = editor::line_start_char(&text, l);
                    let r = out.galley.pos_from_cursor(CCursor::new(c)).translate(out.galley_pos.to_vec2());
                    ui.scroll_to_rect(r.expand2(vec2(0.0, 40.0)), Some(Align::Center));
                }
                if let Some((at, _)) = &comp && !cands.is_empty() {
                    let r = out.galley.pos_from_cursor(CCursor::new(*at)).translate(out.galley_pos.to_vec2());
                    popup = Some(r.left_bottom() + vec2(0.0, 4.0));
                }
                resp.context_menu(|ui| {
                    for (n, c) in [
                        ("Bold", "bold"),
                        ("Italic", "italic"),
                        ("Highlight", "highlight"),
                        ("Link", "link"),
                        ("Task", "task"),
                        ("Insert Template…", "template"),
                        ("Extract to New Note", "extract"),
                    ] {
                        if ui.button(n).clicked() {
                            picked = Some(c);
                        }
                    }
                });
            });
        });
        if let Some(c) = picked {
            self.jobs.push(Job::Cmd(c));
        }
        if let Some(pos) = popup {
            egui::Area::new(id.with("complete")).order(egui::Order::Foreground).fixed_pos(pos).constrain(true).show(&ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(300.0);
                    ui.spacing_mut().item_spacing.y = 1.0;
                    for (i, (s, _)) in cands.iter().enumerate() {
                        // Pressing takes focus from the editor: act on press, not on release.
                        let r = row(ui, &self.theme, s, widgets::RowOpts { selected: i == self.complete_sel, ..Default::default() });
                        if r.is_pointer_button_down_on() {
                            accept = Some(i);
                        }
                    }
                });
            });
        }
        if let (Some(i), Some((at, c)), Some(cur)) = (accept, &comp, cur) {
            let ins = &cands[i].1;
            let (a, b) = (editor::byte(&text, *at), editor::byte(&text, cur));
            let wiki = !matches!(c, Complete::Tag(_));
            let tail = if !wiki { " " } else { "]]" };
            let b = if wiki && text[b..].starts_with("]]") { b + 2 } else { b };
            text.replace_range(a..b, &format!("{ins}{tail}"));
            let e = at + ins.chars().count() + tail.len();
            let mut st = TextEdit::load_state(&ctx, id).unwrap_or_default();
            set(&mut st, e..e);
            ctx.memory_mut(|m| m.request_focus(id));
            ctx.request_repaint();
            self.complete_sel = 0;
        }
        // Click a link or checkbox outside the active line, or Ctrl+click anywhere.
        if let Some((c, ctrl)) = clicked {
            let line = editor::line_of(&text, c);
            let was = active.as_ref().is_some_and(|a| a.contains(&line));
            let b = editor::byte(&text, c);
            if ctrl || (live && !was) {
                let lr = editor::line_range(&text, b);
                let l = &text[lr.clone()];
                let task = parse::TASK.captures(l).map(|c| lr.start + c.get(2).unwrap().start() - 1);
                if let Some(at) = task.filter(|at| (*at..*at + 3).contains(&b)) {
                    let new = parse::toggle_task(l);
                    text.replace_range(lr, &new);
                    let _ = at;
                } else if let Some(k) = parse::links(&text).into_iter().find(|k| k.range.start < b && b < k.range.end) {
                    self.jobs.push(Job::Follow { from: path.into(), dest: Dest::Note(k.target, k.anchor), new: ctrl });
                } else if let Some(u) = parse::MDLINK
                    .captures_iter(l)
                    .find(|m| (m.get(0).unwrap().start()..m.get(0).unwrap().end()).contains(&(b - lr.start)))
                    && parse::is_external(&u[3])
                {
                    self.jobs.push(Job::Follow { from: path.into(), dest: Dest::Url(u[3].to_string()), new: false });
                }
            }
        }
        if text != original {
            if let Some(d) = self.docs.get_mut(path) {
                d.text = text;
            }
            self.touch(path);
        }
    }
}
