//! View settings for the same editor buffer. No tool submits the prompt or rewrites the source.
use super::*;
use crate::actions::{Action, ActionCategory};
use crate::components::{Button, ButtonColors, ButtonVariant, InfoStateDensity, InfoStateSpec};
use gpui::AnyElement;

#[cfg(test)]
#[gpui::test]
fn editor_tools_operate_on_one_unsubmitted_buffer(cx: &mut gpui::TestAppContext) {
    cx.update(crate::theme::gpui_kit_bridge::init_component_libraries);
    let w = cx.add_window(|_, cx| {
        EditorPrompt::with_height(
            "draft".into(),
            "Éva: Fern meets Fernhill before Fern returns\nNext cue".into(),
            "markdown".into(),
            cx.focus_handle(),
            Arc::new(|_, _| panic!("view tools cannot submit")),
            Arc::new(Theme::default()),
            Arc::new(Config::default()),
            None,
        )
    });
    w.update(cx, |e, w, cx| {
        let original = e.content(cx);
        assert!(e.presentation.wrap);
        assert!(e.presentation_command("plain", w, cx));
        assert_eq!(
            e.editor_state
                .as_ref()
                .unwrap()
                .read(cx)
                .language_name()
                .as_ref(),
            "text"
        );
        assert!(e.presentation_command("numbers-on", w, cx));
        assert!(e.presentation_command("present", w, cx));
        assert_eq!(
            e.cue(),
            Some((0, 2, "Éva: Fern meets Fernhill before Fern returns"))
        );
        assert!(e.presentation_command("next", w, cx));
        assert_eq!(e.cue(), Some((1, 2, "Next cue")));
        assert!(e.presentation_command("finish", w, cx));
        assert_eq!(e.content(cx), original);
        assert!(e.presentation_command("replace-words", w, cx));
        e.editor_state.as_ref().unwrap().update(cx, |s, cx| {
            s.set_search_query("Fern", false, cx);
            assert!(s.search_session().matcher.whole_word());
            assert_eq!(s.replace_all_search_matches("Juniper", w, cx), 2);
        });
        assert_eq!(
            e.content(cx),
            "Éva: Juniper meets Fernhill before Juniper returns\nNext cue"
        );
    })
    .unwrap();
}

pub(super) fn plain(language: &str) -> bool {
    matches!(
        language.to_ascii_lowercase().as_str(),
        "" | "text" | "plain" | "plaintext" | "plain text" | "txt"
    )
}

pub(super) struct Presentation {
    source_language: String,
    pub(super) wrap: bool,
    numbers: bool,
    pub(super) cues: Option<(Vec<String>, usize)>,
}

impl Presentation {
    pub(super) fn new(language: &str) -> Self {
        Self {
            source_language: language.to_owned(),
            wrap: plain(language)
                || language.eq_ignore_ascii_case("markdown")
                || language.eq_ignore_ascii_case("md"),
            numbers: false,
            cues: None,
        }
    }
}

impl EditorPrompt {
    pub fn cue(&self) -> Option<(usize, usize, &str)> {
        let (lines, i) = self.presentation.cues.as_ref()?;
        Some((*i, lines.len(), lines.get(*i)?.as_str()))
    }

    pub fn visual_lines(&self, cx: &App) -> usize {
        self.editor_state
            .as_ref()
            .map_or(0, |s| s.read(cx).soft_wrapped_lines_len())
    }

    pub fn presentation_label(&self) -> String {
        let lang = if plain(&self.language) {
            "Plain Text"
        } else {
            &self.language
        };
        format!(
            "{lang} · {} · {}",
            if self.presentation.wrap {
                "Wrapped"
            } else {
                "No wrap"
            },
            if self.presentation.numbers {
                "Line numbers on"
            } else {
                "Line numbers off"
            }
        )
    }

    pub fn search_status(&self, cx: &App) -> Option<(bool, usize)> {
        let s = self.editor_state.as_ref()?.read(cx).search_session();
        s.open.then(|| (s.matcher.whole_word(), s.matcher.len()))
    }

    fn language_choice(&self) -> (&'static str, String) {
        if plain(&self.language) && !plain(&self.presentation.source_language) {
            (
                "source-language",
                format!("Use {}", self.presentation.source_language),
            )
        } else {
            (
                "plain",
                if plain(&self.language) {
                    "Plain Text"
                } else {
                    "Use Plain Text"
                }
                .into(),
            )
        }
    }

    pub fn language_button_label(&self) -> String {
        self.language_choice().1
    }

    pub fn editor_actions(&self, instance: u64) -> Vec<Action> {
        let mut out = Vec::new();
        let mut row = |verb: &str, label: &str, description: &str| {
            out.push(
                Action::new(
                    format!("editor:{instance}:{verb}"),
                    label,
                    Some(description.into()),
                    ActionCategory::ScriptContext,
                )
                .with_section("Editor"),
            )
        };
        if let Some((i, count, _)) = self.cue() {
            if i + 1 < count {
                row("next", "Next cue", "Show the next line");
            }
            if i > 0 {
                row("previous", "Previous cue", "Return to the preceding line");
            }
            row(
                "finish",
                "Back to editing",
                "Leave presentation without changing the document",
            );
        } else {
            let (verb, label) = self.language_choice();
            row(
                verb,
                &label,
                "Change syntax highlighting without editing the text",
            );
            if self.presentation.wrap {
                row(
                    "wrap-off",
                    "Turn off soft wrap",
                    "Scroll long lines horizontally",
                );
            } else {
                row(
                    "wrap-on",
                    "Soft wrap long lines",
                    "Fit the text to the window without inserting line breaks",
                );
            }
            if self.presentation.numbers {
                row("numbers-off", "Hide line numbers", "Hide the gutter only");
            } else {
                row(
                    "numbers-on",
                    "Show line numbers",
                    "Number logical lines in the gutter, not in the text",
                );
            }
            row(
                "replace-words",
                "Replace whole words",
                "Find and replace complete words, not parts of longer names",
            );
            row(
                "present",
                "Present one line at a time",
                "Read one cue, then advance when ready",
            );
        }
        out
    }

    pub fn run_editor_action(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let prefix = format!("editor:{}:", cx.entity_id().as_u64());
        let Some(verb) = id.strip_prefix(&prefix) else {
            return false;
        };
        self.presentation_command(verb, window, cx)
    }

    fn presentation_command(
        &mut self,
        verb: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.ensure_initialized(window, cx);
        let Some(state) = self.editor_state.clone() else {
            return false;
        };
        if let Some((lines, i)) = self.presentation.cues.as_mut() {
            match verb {
                "next" => {
                    *i = (*i + 1).min(lines.len() - 1);
                    self.focus_handle.focus(window, cx);
                }
                "previous" => {
                    *i = i.saturating_sub(1);
                    self.focus_handle.focus(window, cx);
                }
                "finish" => {
                    self.presentation.cues = None;
                    self.needs_focus = true;
                }
                _ => return false,
            }
        } else {
            match verb {
                "plain" | "source-language" => {
                    self.language = if verb == "plain" {
                        "text".into()
                    } else {
                        self.presentation.source_language.clone()
                    };
                    state.update(cx, |s, cx| {
                        s.set_highlighter(self.language.clone(), cx);
                        s.set_smart_indent(!plain(&self.language), window, cx);
                        s.set_auto_close(!plain(&self.language), window, cx);
                    });
                }
                "wrap-on" | "wrap-off" => {
                    self.presentation.wrap = verb == "wrap-on";
                    state.update(cx, |s, cx| {
                        s.set_soft_wrap(self.presentation.wrap, window, cx)
                    });
                }
                "numbers-on" | "numbers-off" => {
                    self.presentation.numbers = verb == "numbers-on";
                    state.update(cx, |s, cx| {
                        s.set_line_number(self.presentation.numbers, window, cx)
                    });
                }
                "replace-words" => state.update(cx, |s, cx| {
                    s.set_search_whole_word(true, cx);
                    s.open_search(true, cx);
                }),
                "present" => {
                    let lines: Vec<String> = self
                        .content(cx)
                        .lines()
                        .filter(|line| !line.trim().is_empty())
                        .map(str::to_owned)
                        .collect();
                    if lines.is_empty() {
                        return false;
                    }
                    self.presentation.cues = Some((lines, 0));
                    self.focus_handle.focus(window, cx);
                }
                _ => return false,
            }
        }
        cx.notify();
        true
    }

    fn tool_button(
        &self,
        id: &'static str,
        verb: &'static str,
        title: String,
        disabled: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let button = Button::new(id, title, ButtonColors::from_theme(&self.theme))
            .variant(ButtonVariant::Ghost)
            .disabled(disabled)
            .on_click(Box::new(cx.listener(move |this, _, w, cx| {
                this.presentation_command(verb, w, cx);
            })));
        button.into_any_element()
    }

    pub(super) fn presentation_header(&self, cx: &Context<Self>) -> AnyElement {
        let (verb, label) = self.language_choice();
        let current = self.presentation_label();
        div()
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .child(
                div()
                    .min_w(px(0.))
                    .flex_1()
                    .child(crate::list_item::render_section_header(
                        &current,
                        None,
                        crate::list_item::ListItemColors::from_theme(&self.theme),
                        true,
                    )),
            )
            .child(self.tool_button(
                "editor-language-toggle",
                verb,
                label,
                plain(&self.presentation.source_language) && plain(&self.language),
                cx,
            ))
            .into_any_element()
    }

    pub(super) fn cue_view(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let (i, count, line) = self.cue()?;
        let spec = InfoStateSpec::new("editor-current-cue")
            .density(InfoStateDensity::Hero)
            .eyebrow(format!("Cue {} of {count}", i + 1))
            .title(line.to_owned())
            .footer_note("← Previous   → Next   Esc Back to editing");
        Some(
            div()
                .id("editor-cues")
                .track_focus(&self.focus_handle)
                .size_full()
                .flex()
                .flex_col()
                .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, w, cx| {
                    if event.keystroke.modifiers.platform
                        || event.keystroke.modifiers.control
                        || event.keystroke.modifiers.alt
                    {
                        cx.propagate();
                        return;
                    }
                    let verb = match event.keystroke.key.as_str() {
                        "right" | "down" | "space" | "enter" | "return" => "next",
                        "left" | "up" => "previous",
                        "escape" | "esc" => "finish",
                        _ => {
                            cx.propagate();
                            return;
                        }
                    };
                    this.presentation_command(verb, w, cx);
                    cx.stop_propagation();
                }))
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(self.tool_button(
                            "editor-cue-previous",
                            "previous",
                            "Previous cue".into(),
                            i == 0,
                            cx,
                        ))
                        .child(self.tool_button(
                            "editor-cue-next",
                            "next",
                            "Next cue".into(),
                            i + 1 >= count,
                            cx,
                        ))
                        .child(self.tool_button(
                            "editor-cue-finish",
                            "finish",
                            "Back to editing".into(),
                            false,
                            cx,
                        )),
                )
                .child(
                    div()
                        .flex_1()
                        .min_h(px(0.))
                        .child(crate::components::render_info_state(spec, &self.theme, cx)),
                )
                .into_any_element(),
        )
    }
}
