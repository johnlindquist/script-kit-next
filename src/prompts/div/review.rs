//! Review a read-only projection of the document. Anchors are exact UTF-8 ranges
//! in that projection, never a search for the first matching phrase.
use super::*;
use crate::actions::{Action, ActionCategory};
use crate::components::{Button, ButtonColors, ButtonVariant};
use gpui::{AnyElement, Entity};
use gpui_component::input::{Input, InputState, Textarea, TextareaState};
use std::ops::Range;

#[cfg(test)]
#[gpui::test]
fn a_margin_comment_preserves_the_exact_occurrence_and_never_submits(
    cx: &mut gpui::TestAppContext,
) {
    cx.update(crate::theme::gpui_kit_bridge::init_component_libraries);
    let window = cx.add_window(|_, cx| {
        DivPrompt::new(
            "draft".into(),
            "<p>Éva <b>Fern</b>, Fern</p>".into(),
            None,
            cx.focus_handle(),
            Arc::new(|_, _| panic!("comments must not submit")),
            Arc::new(theme::Theme::default()),
        )
    });
    window
        .update(cx, |p, w, cx| {
            let original = p.html.clone();
            p.enter_review(true, w, cx);
            assert_eq!(p.review.source, "Éva Fern, Fern");
            let i = p.review.source.rfind("Fern").unwrap();
            let at = i..i + 4;
            p.review
                .reader
                .as_ref()
                .unwrap()
                .update(cx, |r, cx| r.set_selected_range(at.clone(), cx));
            let stale = 5..9;
            assert!(!p.start_comment(stale, w, cx));
            assert!(p.start_comment(at.clone(), w, cx));
            p.review
                .draft
                .as_ref()
                .unwrap()
                .1
                .update(cx, |v, cx| v.set_value("Who enters here?", w, cx));
            assert!(p.save_comment(w, cx));
            assert_eq!(p.review.notes[0].at, at);
            assert_eq!(p.review.notes[0].words, "Who enters here?");
            p.review_back(w, cx);
            assert_eq!(p.html, original);
            assert!(!p.reviewing());
        })
        .unwrap();
}

struct MarginNote {
    at: Range<usize>,
    words: String,
}
#[derive(Default)]
pub(super) struct Review {
    html: Option<String>,
    source: String,
    reader: Option<Entity<TextareaState>>,
    active: bool,
    draft: Option<(Range<usize>, Entity<InputState>)>,
    notes: Vec<MarginNote>,
    observed_range: Range<usize>,
    selection_observer: Option<gpui::Subscription>,
    draft_observer: Option<gpui::Subscription>,
}

fn readable_html(html: &str) -> String {
    fn write(node: &HtmlElement, out: &mut String) {
        use HtmlElement::*;
        let newline = |out: &mut String| {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
        };
        match node {
            Text(s) | InlineCode(s) => out.push_str(s),
            CodeBlock { code, .. } => {
                newline(out);
                out.push_str(code);
                newline(out);
            }
            LineBreak => out.push('\n'),
            HorizontalRule => newline(out),
            Progress { value, max } => {
                newline(out);
                out.push_str(&format!("{}% done", (value / max * 100.0).round()));
                newline(out);
            }
            Bold(children) | Italic(children) | Span { children, .. } | Link { children, .. } => {
                for child in children {
                    write(child, out)
                }
            }
            Header { children, .. }
            | Paragraph(children)
            | ListItem(children)
            | UnorderedList(children)
            | OrderedList(children)
            | Blockquote(children)
            | Div { children, .. } => {
                newline(out);
                for child in children {
                    write(child, out);
                }
                newline(out);
            }
        }
    }
    let mut out = String::new();
    for node in parse_html(html) {
        write(&node, &mut out);
    }
    out.trim_end_matches('\n').to_owned()
}

impl DivPrompt {
    pub fn review_focus(&self, cx: &gpui::App) -> Option<FocusHandle> {
        if !self.reviewing() {
            return None;
        }
        if let Some((_, entry)) = &self.review.draft {
            return Some(entry.read(cx).focus_handle(cx));
        }
        self.review
            .reader
            .as_ref()
            .map(|reader| reader.read(cx).focus_handle(cx))
    }

    pub fn reviewing(&self) -> bool {
        self.review.active && self.review.html.as_deref() == Some(&self.html)
    }
    fn selection(&self, cx: &gpui::App) -> Option<Range<usize>> {
        if !self.reviewing() {
            return None;
        }
        let r = self.review.reader.as_ref()?.read(cx).selected_range();
        (r.start < r.end && self.review.source.get(r.clone()).is_some()).then_some(r)
    }
    pub fn enter_review(&mut self, all: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.review.html.as_deref() != Some(&self.html) {
            self.review = Review {
                html: Some(self.html.clone()),
                source: readable_html(&self.html),
                ..Review::default()
            };
        }
        if self.review.reader.is_none() {
            let text = self.review.source.clone();
            let reader = cx.new(|cx| {
                TextareaState::new(w, cx)
                    .default_value(text)
                    .soft_wrap(true)
            });
            self.review.selection_observer = Some(cx.observe(&reader, |p, r, cx| {
                let range = r.read(cx).selected_range();
                if p.review.observed_range != range {
                    p.review.observed_range = range;
                    cx.notify();
                }
            }));
            self.review.reader = Some(reader);
        }
        self.review.active = true;
        if let Some(reader) = &self.review.reader {
            reader.update(cx, |s, cx| {
                s.set_readonly(true, cx);
                if all {
                    s.select_all(w, cx);
                }
                s.focus(w, cx);
            });
        }
        cx.notify();
    }
    fn start_comment(
        &mut self,
        range: Range<usize>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.reviewing()
            || self.review.draft.is_some()
            || self.selection(cx) != Some(range.clone())
        {
            return false;
        }
        let entry = cx.new(|cx| InputState::new(w, cx).placeholder("Write a margin comment…"));
        entry.update(cx, |s, cx| s.focus(w, cx));
        self.review.draft_observer = Some(cx.subscribe(
            &entry,
            |_, _, ev: &gpui_component::input::InputEvent, cx| {
                if matches!(ev, gpui_component::input::InputEvent::Change) {
                    cx.notify();
                }
            },
        ));
        self.review.draft = Some((range, entry));
        cx.notify();
        true
    }
    fn save_comment(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.reviewing() {
            return false;
        }
        let Some((range, entry)) = &self.review.draft else {
            return false;
        };
        let words = entry.read(cx).value();
        if words.trim().is_empty() || self.review.source.get(range.clone()).is_none() {
            return false;
        }
        self.review.notes.push(MarginNote {
            at: range.clone(),
            words: words.trim().to_owned(),
        });
        self.review.draft = None;
        self.review.draft_observer = None;
        if let Some(r) = &self.review.reader {
            r.update(cx, |s, cx| s.focus(w, cx));
        }
        cx.notify();
        true
    }
    pub fn review_back(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.reviewing() {
            return false;
        }
        if self.review.draft.take().is_some() {
            self.review.draft_observer = None;
            if let Some(r) = &self.review.reader {
                r.update(cx, |s, cx| s.focus(w, cx));
            }
        } else {
            self.review.active = false;
            self.focus_handle.focus(w, cx);
        }
        cx.notify();
        true
    }
    pub fn review_key(
        &mut self,
        key: &str,
        cmd: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if cmd && key == "a" && self.review.draft.is_none() {
            self.enter_review(true, w, cx);
            return true;
        }
        if !cmd && self.reviewing() {
            match key {
                "escape" | "esc" => {
                    return self.review_back(w, cx);
                }
                "enter" | "return" => {
                    if self.review.draft.is_some() {
                        self.save_comment(w, cx);
                    }
                    return true;
                }
                _ => {}
            }
        }
        false
    }
    pub fn review_actions(&self, instance: u64, cx: &gpui::App) -> Vec<Action> {
        let mut rows = Vec::new();
        let mut add = |verb: String, title: &str, sub: &str| {
            rows.push(
                Action::new(
                    format!("document:{instance}:{verb}"),
                    title,
                    Some(sub.into()),
                    ActionCategory::ScriptContext,
                )
                .with_section("Document"),
            )
        };
        if self.reviewing() {
            if let Some((_, entry)) = &self.review.draft {
                if !entry.read(cx).value().trim().is_empty() {
                    add(
                        "save".into(),
                        "Save margin comment",
                        "Keep the question beside its original passage in this open document",
                    );
                }
            } else if let Some(r) = self.selection(cx) {
                add(
                    format!("comment:{}:{}", r.start, r.end),
                    "Comment on selection",
                    "Attach a margin note without changing or accepting the document",
                );
            }
            add(
                "back".into(),
                if self.review.draft.is_some() {
                    "Cancel comment"
                } else {
                    "Back to document"
                },
                "Keep the document open",
            );
        } else {
            add(
                "review".into(),
                "Select a passage to comment on",
                "Review a read-only copy; the formatted document is unchanged",
            );
        }
        rows
    }
    pub fn run_review_action(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let prefix = format!("document:{}:", cx.entity_id().as_u64());
        let Some(op) = id.strip_prefix(&prefix) else {
            return false;
        };
        match op {
            "review" => {
                self.enter_review(false, w, cx);
                true
            }
            "save" => self.save_comment(w, cx),
            "back" => self.review_back(w, cx),
            _ => {
                let Some(range) = self.selection(cx) else {
                    return false;
                };
                op == format!("comment:{}:{}", range.start, range.end)
                    && self.start_comment(range, w, cx)
            }
        }
    }
    pub fn review_elements(&self, cx: &gpui::App) -> Vec<crate::protocol::ElementInfo> {
        use crate::protocol::{ElementContentKind, ElementInfo};
        let mut rows = vec![ElementInfo::panel("div-prompt")];
        if self.reviewing() {
            let mut selection = ElementInfo::panel("document-selection");
            selection.value = self
                .selection(cx)
                .map(|r| format!("{}..{}", r.start, r.end));
            rows.push(selection);
            if let Some((_, entry)) = &self.review.draft {
                let mut input = ElementInfo::input("margin-comment", None, true);
                input.text = Some(entry.read(cx).value().to_string());
                rows.push(input.redact_text(ElementContentKind::UserContent));
            }
            let controls = if let Some((_, entry)) = &self.review.draft {
                [
                    (
                        "document-comment-save",
                        "Save comment",
                        !entry.read(cx).value().trim().is_empty(),
                    ),
                    ("document-comment-cancel", "Cancel comment", true),
                ]
            } else {
                [
                    (
                        "document-comment-add",
                        "Comment on selection",
                        self.selection(cx).is_some(),
                    ),
                    ("document-review-done", "Back to document", true),
                ]
            };
            for (id, name, enabled) in controls {
                let mut b = ElementInfo::button(rows.len(), name);
                b.semantic_id = id.into();
                b.selectable = Some(enabled);
                b.action_disabled = (!enabled).then(|| "unavailable".into());
                rows.push(b);
            }
        }
        if self.review.html.as_deref() == Some(&self.html) {
            for (i, n) in self.review.notes.iter().enumerate() {
                let mut note = ElementInfo::button(i, &n.words);
                note.semantic_id = format!("document-note:{i}");
                note.value = Some(format!("{}..{}", n.at.start, n.at.end));
                rows.push(note.redact_text(ElementContentKind::UserContent));
            }
        }
        rows
    }
    fn review_button(
        &self,
        id: &str,
        label: &str,
        disabled: bool,
        call: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &Context<Self>,
    ) -> AnyElement {
        Button::new(
            id.to_owned(),
            label.to_owned(),
            ButtonColors::from_theme(&self.theme),
        )
        .variant(ButtonVariant::Ghost)
        .disabled(disabled)
        .on_click(Box::new(
            cx.listener(move |this, _, w, cx| call(this, w, cx)),
        ))
        .into_any_element()
    }
    pub(super) fn margin_notes(&self, cx: &Context<Self>) -> Option<AnyElement> {
        if self.review.html.as_deref() != Some(&self.html) || self.review.notes.is_empty() {
            return None;
        }
        let mut list =
            div()
                .w_full()
                .flex()
                .flex_col()
                .child(crate::list_item::render_section_header(
                    "Margin notes",
                    None,
                    crate::list_item::ListItemColors::from_theme(&self.theme),
                    true,
                ));
        for (i, n) in self.review.notes.iter().enumerate() {
            let excerpt = self.review.source.get(n.at.clone()).unwrap_or_default();
            let label = format!(
                "“{}” — {}",
                excerpt
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .chars()
                    .take(48)
                    .collect::<String>(),
                n.words
            );
            list = list.child(self.review_button(
                &format!("document-note:{i}"),
                &label,
                false,
                move |p, w, cx| {
                    let Some(at) = p.review.notes.get(i).map(|n| n.at.clone()) else {
                        return;
                    };
                    p.enter_review(false, w, cx);
                    if let Some(r) = &p.review.reader {
                        r.update(cx, |s, cx| s.set_selected_range(at, cx));
                    }
                },
                cx,
            ));
        }
        Some(list.into_any_element())
    }
    pub(super) fn review_view(&self, cx: &Context<Self>) -> Option<AnyElement> {
        if !self.reviewing() {
            return None;
        }
        let reader = self.review.reader.as_ref()?;
        let mut bar = div().w_full().flex_none().flex().items_center();
        let mut body = div()
            .id("doc-review")
            .track_focus(&self.focus_handle)
            .size_full()
            .flex()
            .flex_col()
            .on_key_down(cx.listener(|p, e: &gpui::KeyDownEvent, w, cx| {
                if e.keystroke.key.eq_ignore_ascii_case("escape") {
                    p.review_back(w, cx);
                    cx.stop_propagation();
                } else if e.keystroke.key.eq_ignore_ascii_case("enter") && p.review.draft.is_some()
                {
                    p.save_comment(w, cx);
                    cx.stop_propagation();
                }
            }));
        if let Some((at, entry)) = &self.review.draft {
            bar = bar
                .child(self.review_button(
                    "document-comment-save",
                    "Save comment",
                    entry.read(cx).value().trim().is_empty(),
                    |p, w, cx| {
                        p.save_comment(w, cx);
                    },
                    cx,
                ))
                .child(self.review_button(
                    "document-comment-cancel",
                    "Cancel comment",
                    false,
                    |p, w, cx| {
                        p.review_back(w, cx);
                    },
                    cx,
                ));
            let quote = self.review.source.get(at.clone()).unwrap_or_default();
            body = body
                .child(bar)
                .child(crate::components::render_info_state(
                    crate::components::InfoStateSpec::new("document-comment-quote")
                        .layout(crate::components::InfoStateLayout::InlineRow)
                        .eyebrow("Comment on selection")
                        .body(quote.chars().take(240).collect::<String>()),
                    &self.theme,
                    cx,
                ))
                .child(Input::new(entry).w_full());
        } else {
            // The reader owns its live selection. On click, read that selection again rather than using a render-time offset.
            bar = bar
                .child(self.review_button(
                    "document-comment-add",
                    "Comment on selection",
                    self.selection(cx).is_none(),
                    |p, w, cx| {
                        if let Some(r) = p.selection(cx) {
                            p.start_comment(r, w, cx);
                        }
                    },
                    cx,
                ))
                .child(self.review_button(
                    "document-review-done",
                    "Back to document",
                    false,
                    |p, w, cx| {
                        p.review_back(w, cx);
                    },
                    cx,
                ));
            body = body
                .child(bar)
                .when_some(self.margin_notes(cx), |d, list| d.child(list))
                .child(
                    div().flex_1().min_h(px(0.)).w_full().child(
                        Textarea::new(reader)
                            .readonly(true)
                            .appearance(false)
                            .size_full(),
                    ),
                );
        }
        Some(body.into_any_element())
    }
}
