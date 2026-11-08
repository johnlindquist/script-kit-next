//! Giving a script a shortcut happens in the main window: a view under the input says "Press
//! the keys for …", the keys you press show as keycaps, Enter saves them and Esc backs out.
//! A script's `hotkey()` asks through the same view: Enter hands the keys to the script and Esc
//! cancels its prompt.

use gpui::Context;
use sk_one_window::{EnterTarget, Event, Key, Row};

use super::learns::OwnView;
use crate::components::shortcut_recorder::RecordedShortcut;
use crate::prompt_completion::{PromptCompletionBinding, PromptOutcome};
use crate::protocol::SubmitValue;
use crate::ScriptListApp;

/// Who the recorded keys are for.
#[derive(Clone, Debug)]
pub(crate) enum KeysFor {
    /// A command's shortcut: Enter saves it to config.ts.
    Command,
    /// A script's `hotkey()`: Enter answers its prompt with the keys.
    Script(PromptCompletionBinding),
}

/// The keys pressed so far, and the words the view leads with.
#[derive(Clone, Debug)]
pub(crate) struct Recording {
    pub(crate) head: String,
    pub(crate) keys: RecordedShortcut,
    pub(crate) keys_for: KeysFor,
    /// A complete chord pressed just before `keys`: the two read as one proposed sequence.
    pub(crate) first_stroke: Option<RecordedShortcut>,
    pub(crate) last_complete_at: Option<std::time::Instant>,
    pub(crate) panel: sk_one_window::shortcut::Panel,
}

/// A second chord within this long of the first proposes a two-stroke sequence.
const SEQUENCE_WINDOW: std::time::Duration = std::time::Duration::from_millis(1500);

fn press_the_keys(name: &str) -> String {
    format!("Press the keys for {name}")
}

/// The keys a keystroke records, or `None` for a lone modifier.
fn recorded(keystroke: &gpui::Keystroke) -> RecordedShortcut {
    let m = &keystroke.modifiers;
    let key = keystroke.key.as_str();
    let modifier_only = matches!(
        key,
        "shift" | "control" | "alt" | "platform" | "function" | ""
    );
    RecordedShortcut {
        cmd: m.platform,
        ctrl: m.control,
        alt: m.alt,
        shift: m.shift,
        key: (!modifier_only).then(|| key.to_string()),
    }
}

/// The part of a shortcut still needed before Return can use it.
fn shortcut_hint(keys: &RecordedShortcut) -> Option<&'static str> {
    if keys.is_complete() {
        None
    } else if keys.key.is_some() {
        Some("Add a modifier (⌘, ⌃, ⌥ or ⇧)")
    } else if keys.cmd || keys.ctrl || keys.alt || keys.shift {
        Some("Press a key with the modifier")
    } else {
        Some("Press a modifier and a key")
    }
}

impl ScriptListApp {
    pub(crate) fn shortcut_submit_block_reason(&self) -> Option<&'static str> {
        if self.one_window_own_view() != Some(OwnView::Shortcut) {
            return None;
        }
        let recording = self.one_window_host.learns.shortcut.as_ref()?;
        if recording.panel == sk_one_window::shortcut::Panel::Assignments {
            return None;
        }
        shortcut_hint(&recording.keys).or_else(|| {
            (matches!(recording.keys_for, KeysFor::Command)
                && self.one_window_shortcut_conflict(&recording.keys).is_some())
            .then_some("Choose an unused shortcut")
        })
    }

    /// Opens the shortcut view for the script or saved run called `name`.
    pub(crate) fn one_window_open_shortcut_view(&mut self, name: String, cx: &mut Context<Self>) {
        let script = self
            .scripts
            .iter()
            .find(|script| script.name == name)
            .or_else(|| {
                let saved = super::saved_scripts::saved_path();
                self.scripts.iter().find(|script| script.path == saved)
            })
            .cloned();
        let Some(script) = script else {
            tracing::warn!(target: "script_kit::one_window", "shortcut_target_missing");
            return;
        };
        self.show_shortcut_recorder(script.launcher_command_id(), name, cx);
    }

    /// The shortcut view for a command: its keys fill in as they're pressed.
    pub(crate) fn show_shortcut_recorder(
        &mut self,
        command_id: String,
        command_name: String,
        cx: &mut Context<Self>,
    ) {
        self.shortcut_recorder_state = Some(crate::ShortcutRecorderState {
            command_id,
            command_name: command_name.clone(),
        });
        self.one_window_record(press_the_keys(&command_name), KeysFor::Command, cx);
    }

    /// The shortcut view for a script's `hotkey()`, leading with the script's words.
    pub(crate) fn one_window_record_hotkey(
        &mut self,
        head: String,
        prompt: PromptCompletionBinding,
        cx: &mut Context<Self>,
    ) {
        self.one_window_record(head, KeysFor::Script(prompt), cx);
    }

    fn one_window_record(&mut self, head: String, keys_for: KeysFor, cx: &mut Context<Self>) {
        self.one_window_host.learns.shortcut = Some(Recording {
            head: head.clone(),
            keys: RecordedShortcut::new(),
            keys_for,
            first_stroke: None,
            last_complete_at: None,
            panel: Default::default(),
        });
        self.one_window_open_view(
            OwnView::Shortcut,
            head,
            Some(EnterTarget::new("shortcut:empty", "Record shortcut")),
            true,
            cx,
        );
    }

    /// The keys a script's `hotkey()` has recorded so far.
    pub(crate) fn one_window_hotkey_keys(&self) -> Option<&RecordedShortcut> {
        self.one_window_host
            .learns
            .shortcut
            .as_ref()
            .filter(|recording| matches!(recording.keys_for, KeysFor::Script(_)))
            .map(|recording| &recording.keys)
    }

    /// Leaves the shortcut view without saving.
    pub fn close_shortcut_recorder(&mut self, cx: &mut Context<Self>) {
        self.shortcut_recorder_state = None;
        self.one_window_host.learns.shortcut = None;
        if self.one_window_own_view() == Some(OwnView::Shortcut) {
            self.one_window_handle(Event::View(sk_one_window::ViewOp::Back), cx);
            self.one_window_republish_own(cx);
        }
        cx.notify();
    }

    /// Every key while the shortcut view is open is recorded, except Enter (save) and Esc
    /// (back out). Returns whether the key was the view's.
    pub(crate) fn one_window_shortcut_keystroke(
        &mut self,
        keystroke: &gpui::Keystroke,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(recording) = self.one_window_host.learns.shortcut.as_ref() else {
            return false;
        };
        if !matches!(self.current_view, crate::AppView::ScriptList)
            || self.one_window_own_view() != Some(OwnView::Shortcut)
        {
            return false;
        }
        let for_script = matches!(recording.keys_for, KeysFor::Script(_));
        let bare = !keystroke.modifiers.modified();
        let panel_key = match (bare, keystroke.key.as_str()) {
            (true, "tab") => Key::Tab,
            (true, "escape") => Key::Escape,
            (true, "enter") => Key::Enter,
            (true, "up") => Key::Up,
            (true, "down") => Key::Down,
            _ => Key::Other(keystroke.key.clone()),
        };
        if self.one_window_shortcut_inspection_key(&panel_key, cx) {
            return true;
        }
        match keystroke.key.as_str() {
            "escape" if bare => self.one_window_shortcut_key(Key::Escape, cx),
            "enter" if bare => self.one_window_shortcut_key(Key::Enter, cx),
            _ => {
                let keys = recorded(keystroke);
                let caps = keys.to_keycaps().concat();
                let conflict = (keys.is_complete() && !for_script)
                    .then(|| self.one_window_shortcut_conflict(&keys))
                    .flatten();
                let (id, label) = match (keys.is_complete(), conflict) {
                    (true, Some(owner)) => {
                        ("shortcut:conflict", format!("Already used by {owner}"))
                    }
                    (true, None) if for_script => ("shortcut:use", format!("Use {caps}")),
                    (true, None) => ("shortcut:save", format!("Save {caps}")),
                    (false, _) => ("shortcut:empty", "Record shortcut".to_string()),
                };
                if let Some(recording) = self.one_window_host.learns.shortcut.as_mut() {
                    let now = std::time::Instant::now();
                    if keys.is_complete() {
                        let follows = recording.keys.is_complete()
                            && recording.keys != keys
                            && recording
                                .last_complete_at
                                .is_some_and(|at| now.duration_since(at) <= SEQUENCE_WINDOW);
                        recording.first_stroke = follows.then(|| recording.keys.clone());
                        recording.last_complete_at = Some(now);
                    } else if keys.key.is_some() {
                        recording.first_stroke = None;
                    }
                    recording.keys = keys;
                }
                let rehearsing = self
                    .one_window_host
                    .learns
                    .shortcut
                    .as_ref()
                    .is_some_and(|r| r.first_stroke.is_some());
                let (id, label) = if rehearsing {
                    (
                        "shortcut:sequence",
                        "Rehearsal only · not saved".to_string(),
                    )
                } else {
                    (id, label)
                };
                self.one_window_handle(Event::ViewEnter(EnterTarget::new(id, label)), cx);
                self.one_window_republish_own(cx);
            }
        }
        true
    }

    /// The command that already answers to these keys, if another one does.
    fn one_window_shortcut_conflict(&self, keys: &RecordedShortcut) -> Option<String> {
        let command_id = &self.shortcut_recorder_state.as_ref()?.command_id;
        let shortcut = crate::shortcuts::Shortcut {
            key: keys.key.clone().unwrap_or_default().to_lowercase(),
            modifiers: crate::shortcuts::Modifiers {
                cmd: keys.cmd,
                ctrl: keys.ctrl,
                alt: keys.alt,
                shift: keys.shift,
            },
        };
        crate::hotkeys::shortcut_conflict_for_recording(command_id, &shortcut.to_canonical_string())
            .map(|conflict| conflict.command_name)
    }

    /// Enter saves the recorded keys (or hands them to the script); Esc goes back (or cancels
    /// the script's prompt).
    pub(super) fn one_window_shortcut_key(&mut self, key: Key, cx: &mut Context<Self>) {
        if self.one_window_shortcut_inspection_key(&key, cx) {
            return;
        }
        let Some(recording) = self.one_window_host.learns.shortcut.clone() else {
            return;
        };
        let outcome = match key {
            Key::Escape => PromptOutcome::Cancelled,
            // A rehearsed two-stroke sequence is never bound to its second stroke alone.
            Key::Enter if recording.first_stroke.is_some() => return,
            Key::Enter if recording.keys.is_complete() => {
                PromptOutcome::Submitted(SubmitValue::Text(recording.keys.to_hotkey_info_json()))
            }
            _ => return,
        };
        match recording.keys_for {
            KeysFor::Command => match outcome {
                PromptOutcome::Submitted(_) => self.handle_shortcut_save(&recording.keys, cx),
                _ => self.close_shortcut_recorder(cx),
            },
            KeysFor::Script(prompt) => {
                if !prompt.observation().retired {
                    if let Err(error) = prompt.try_complete(outcome) {
                        self.notice_failed(
                            format!("Couldn't give the script those keys: {error}"),
                            cx,
                        );
                    }
                }
                self.mark_main_data_changed();
                self.close_shortcut_recorder(cx);
            }
        }
    }

    /// The shortcut view's list: what to press as the header, the keys pressed so far as its
    /// one row.
    pub(crate) fn one_window_shortcut_rows(&self) -> Option<(String, Vec<Row>)> {
        let recording = self.one_window_host.learns.shortcut.as_ref()?;
        if recording.panel == sk_one_window::shortcut::Panel::Assignments {
            let mut rows = vec![Row::new("shortcut:back", "Back to recording · Tab or Esc")
                .with_sub("Your proposed keys are kept; inspecting assignments never saves them")
                .with_icon("arrow-left")];
            rows.extend(self.shortcuts_in_use().into_iter().enumerate().map(
                |(i, (keys, owner))| {
                    Row::new(
                        format!("shortcut:assigned:{i}"),
                        format!("{keys} · {owner}"),
                    )
                    .with_icon("shortcut")
                },
            ));
            return Some(("Existing shortcut assignments".into(), rows));
        }
        let caps = recording.keys.to_keycaps();
        let title = if caps.is_empty() {
            "Waiting for keys…".to_string()
        } else {
            caps.concat()
        };
        let sub = self
            .shortcut_submit_block_reason()
            .unwrap_or(match recording.keys_for {
                KeysFor::Command => "Enter saves them · Esc backs out",
                KeysFor::Script(_) => "Enter uses them · Esc cancels",
            });
        let row = match &recording.first_stroke {
            // Two chords in a row: shown together as one proposed sequence.
            Some(first) => Row::new(
                "shortcut:sequence",
                format!("{} then {}", first.to_keycaps().concat(), caps.concat()),
            )
            .with_sub("Proposed two-stroke sequence · neither stroke alone runs it · rehearsal only, nothing is saved")
            .with_icon("shortcut"),
            None => Row::new("shortcut:keys", title)
                .with_sub(sub)
                .with_icon("shortcut"),
        };
        let in_use = self.shortcuts_in_use();
        let used = Row::new(
            "shortcut:in-use",
            match in_use.len() {
                0 => "Inspect shortcut assignments · Tab".to_string(),
                n => format!("Inspect {n} existing shortcut assignments · Tab"),
            },
        )
        .with_sub(if in_use.is_empty() {
            "Any combination is free to choose".to_string()
        } else {
            in_use
                .iter()
                .map(|(keys, owner)| format!("{keys} {owner}"))
                .collect::<Vec<_>>()
                .join(" · ")
        })
        .with_icon("list");
        Some((recording.head.clone(), vec![row, used]))
    }

    fn one_window_shortcut_inspection_key(&mut self, key: &Key, cx: &mut Context<Self>) -> bool {
        use sk_one_window::shortcut::Panel;
        let Some(recording) = self.one_window_host.learns.shortcut.as_mut() else {
            return false;
        };
        let before = recording.panel;
        if !recording.panel.key(key) {
            return false;
        }
        let after = recording.panel;
        if before == after {
            match key {
                Key::Up => self.move_selection_up(cx),
                Key::Down => self.move_selection_down(cx),
                _ => {}
            }
            return true;
        }
        let target = if after == Panel::Assignments {
            EnterTarget::new("shortcut:inspect", "Back to recording")
        } else {
            let Some(recording) = self.one_window_host.learns.shortcut.as_ref() else {
                return true;
            };
            let caps = recording.keys.to_keycaps().concat();
            let for_script = matches!(recording.keys_for, KeysFor::Script(_));
            if recording.first_stroke.is_some() {
                EnterTarget::new("shortcut:sequence", "Rehearsal only · not saved")
            } else if !recording.keys.is_complete() {
                EnterTarget::new("shortcut:empty", "Record shortcut")
            } else if let Some(owner) = (!for_script)
                .then(|| self.one_window_shortcut_conflict(&recording.keys))
                .flatten()
            {
                EnterTarget::new("shortcut:conflict", format!("Already used by {owner}"))
            } else if for_script {
                EnterTarget::new("shortcut:use", format!("Use {caps}"))
            } else {
                EnterTarget::new("shortcut:save", format!("Save {caps}"))
            }
        };
        self.one_window_handle(Event::ViewEnter(target), cx);
        self.one_window_republish_own(cx);
        true
    }

    /// Every shortcut already assigned (configured app hotkeys, registered hotkeys and script
    /// shortcuts), as keys and owner.
    pub(crate) fn shortcuts_in_use(&self) -> Vec<(String, String)> {
        fn caps(hk: &crate::config::HotkeyConfig) -> String {
            let mut out = String::new();
            for m in &hk.modifiers {
                out.push_str(match m.to_lowercase().as_str() {
                    "meta" | "cmd" | "command" => "⌘",
                    "ctrl" | "control" => "⌃",
                    "alt" | "option" | "opt" => "⌥",
                    "shift" => "⇧",
                    _ => "",
                });
            }
            let key = hk.key.trim_start_matches("Key").trim_start_matches("Digit");
            out.push_str(match key {
                "Space" => "Space",
                "Semicolon" => ";",
                k => k,
            });
            out
        }
        let c = &self.config;
        let mut out: Vec<(String, String)> = vec![(caps(&c.hotkey), "Main launcher".to_string())];
        for (on, hk, owner) in [
            (c.notes_hotkey_enabled, &c.notes_hotkey, "Notes"),
            (c.ai_hotkey_enabled, &c.ai_hotkey, "Agent Chat"),
            (c.logs_hotkey_enabled, &c.logs_hotkey, "Logs"),
            (c.dictation_hotkey_enabled, &c.dictation_hotkey, "Dictation"),
        ] {
            if on != Some(false) {
                if let Some(hk) = hk {
                    out.push((caps(hk), owner.to_string()));
                }
            }
        }
        for r in crate::hotkey_health::snapshot()
            .into_iter()
            .filter(|r| r.registered())
        {
            if !out.iter().any(|(_, owner)| *owner == r.label) {
                out.push((r.shortcut, r.label));
            }
        }
        for script in self.scripts.iter() {
            if let Some(keys) = script.shortcut.as_deref().filter(|k| !k.trim().is_empty()) {
                if !out.iter().any(|(k, _)| k == keys) {
                    out.push((keys.to_string(), script.name.clone()));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lone_modifier_is_not_a_shortcut() {
        let shift = gpui::Keystroke::parse("shift").unwrap();
        assert!(!recorded(&shift).is_complete());
        let cmd_k = gpui::Keystroke::parse("cmd-shift-k").unwrap();
        let keys = recorded(&cmd_k);
        assert!(keys.is_complete() && keys.cmd && keys.shift);
    }
}
