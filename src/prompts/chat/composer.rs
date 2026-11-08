//! What the composer can hold besides words: a hidden spoiler, a poll, a quoted earlier message
//! and a send scheduled for later. Also the composer's neighbours: finding words in the
//! conversation and moving focus from the composer onto the conversation (Tab).
use super::*;

/// A draft's extras. Everything here is local until the message is sent.
#[derive(Clone, Debug, Default)]
pub(crate) struct ChatComposer {
    /// `[spoiler N]` tokens in the draft and the words each one hides.
    pub spoilers: Vec<(String, String)>,
    pub spoilers_revealed: bool,
    pub poll: Option<ChatPoll>,
    pub quote: Option<String>,
    pub scheduled: Option<ScheduledSend>,
    /// The conversation turn that has focus instead of the composer.
    pub transcript_focus: Option<usize>,
    /// Find in the conversation: the words being looked for.
    pub find: Option<String>,
    pub find_index: usize,
    /// The draft's selection when ⌘K opened, for the selection's actions.
    pub action_selection: Option<std::ops::Range<usize>>,
    serial: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ChatPoll {
    pub question: String,
    pub choices: Vec<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct ScheduledSend {
    pub serial: u64,
    pub text: String,
    pub at: i64,
    pub label: String,
}

pub(crate) fn spoiler_token(n: usize) -> String {
    format!("[spoiler {n}]")
}

/// "Matinee or evening" → a question and its choices; `None` without two choices.
pub(crate) fn poll_from_draft(draft: &str) -> Option<ChatPoll> {
    let body = draft.trim().trim_end_matches('?').trim();
    let mut choices: Vec<String> = Vec::new();
    for part in body.split(',') {
        for choice in part.split(" or ") {
            let choice = choice.trim().trim_start_matches("or ").trim();
            if choice.is_empty() {
                continue;
            }
            let mut chars = choice.chars();
            let first = chars.next()?;
            choices.push(first.to_uppercase().chain(chars).collect());
        }
    }
    (choices.len() >= 2 && choices.len() <= 6).then(|| ChatPoll {
        question: format!("{body}?"),
        choices,
    })
}

/// The send-later times offered now: soon, this evening (before 18:00) and tomorrow morning.
pub fn schedule_choices(now: chrono::DateTime<chrono::Local>) -> Vec<(String, i64)> {
    use chrono::{Days, TimeZone as _, Timelike as _};
    let at = |day: chrono::NaiveDate, hour: u32| {
        chrono::Local
            .from_local_datetime(&day.and_hms_opt(hour, 0, 0).unwrap_or_default())
            .earliest()
            .map(|t| t.timestamp())
    };
    let mut out = vec![
        ("In 30 minutes".to_string(), now.timestamp() + 30 * 60),
        ("In 1 hour".to_string(), now.timestamp() + 60 * 60),
    ];
    if now.hour() < 17 {
        if let Some(t) = at(now.date_naive(), 18) {
            out.push(("This evening at 18:00".into(), t));
        }
    }
    if let Some(t) = now
        .date_naive()
        .checked_add_days(Days::new(1))
        .and_then(|d| at(d, 9))
    {
        out.push(("Tomorrow at 9:00".into(), t));
    }
    out
}

/// Wraps `range` (bytes) of `text` in `mark`; `None` for an empty or invalid range.
pub(crate) fn wrap_range(
    text: &str,
    range: std::ops::Range<usize>,
    open: &str,
    close: &str,
) -> Option<String> {
    if range.is_empty()
        || range.end > text.len()
        || !text.is_char_boundary(range.start)
        || !text.is_char_boundary(range.end)
    {
        return None;
    }
    Some(format!(
        "{}{open}{}{close}{}",
        &text[..range.start],
        &text[range.clone()],
        &text[range.end..]
    ))
}

/// The turn each message is drawn in (mirrors `build_conversation_turns`).
pub fn message_turns(messages: &[ChatPromptMessage]) -> Vec<usize> {
    let mut out = Vec::with_capacity(messages.len());
    let mut turn = 0usize;
    let mut i = 0;
    while i < messages.len() {
        out.push(turn);
        if messages[i].is_user() && messages.get(i + 1).is_some_and(|m| !m.is_user()) {
            out.push(turn);
            i += 1;
        }
        i += 1;
        turn += 1;
    }
    out
}

impl ChatComposer {
    /// What the conversation shows for a sent draft: the poll laid out and the quote first.
    /// Spoilers stay hidden behind their tokens.
    pub(crate) fn display(&self, draft: &str) -> String {
        let mut text = draft.trim().to_string();
        if let Some(poll) = &self.poll {
            let question = if text.is_empty() {
                poll.question.clone()
            } else {
                text
            };
            text = std::iter::once(format!("Poll: {question}"))
                .chain(
                    poll.choices
                        .iter()
                        .enumerate()
                        .map(|(i, c)| format!("{}. {c}", i + 1)),
                )
                .collect::<Vec<_>>()
                .join("\n");
        }
        if let Some(quote) = &self.quote {
            text = format!("> {}\n\n{text}", quote.replace('\n', "\n> "));
        }
        text
    }
    /// What is sent: the display, with each spoiler as `||words||`.
    pub(crate) fn outbound(&self, display: &str) -> String {
        let mut text = display.to_string();
        for (token, hidden) in &self.spoilers {
            text = text.replace(token, &format!("||{hidden}||"));
        }
        text
    }
    pub(crate) fn has_extras(&self) -> bool {
        self.poll.is_some() || self.quote.is_some() || !self.spoilers.is_empty()
    }
    pub(crate) fn clear_sent(&mut self) {
        self.poll = None;
        self.quote = None;
        self.spoilers.clear();
        self.spoilers_revealed = false;
    }
    fn next_serial(&mut self) -> u64 {
        self.serial += 1;
        self.serial
    }
}

fn kit_json(name: &str) -> std::path::PathBuf {
    crate::setup::get_kit_path().join("db").join(name)
}

fn read_list(name: &str) -> Vec<serde_json::Value> {
    std::fs::read_to_string(kit_json(name))
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<serde_json::Value>>(&s).ok())
        .unwrap_or_default()
}

fn write_list(name: &str, list: &[serde_json::Value]) -> anyhow::Result<()> {
    let path = kit_json(name);
    if let Some(policy) = crate::runtime_policy::owned_evaluation() {
        policy.require_owned_path(&path)?;
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&path, serde_json::to_vec_pretty(list)?)?;
    Ok(())
}

/// Replies saved for reuse in any conversation, newest first.
pub(crate) fn saved_replies() -> Vec<String> {
    read_list("saved-replies.json")
        .into_iter()
        .filter_map(|v| v.get("text").and_then(|t| t.as_str()).map(str::to_string))
        .collect()
}

/// Images that can be attached: the newest few on the Desktop, in Downloads and Pictures.
pub(crate) fn recent_images() -> Vec<std::path::PathBuf> {
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    let mut found: Vec<(std::time::SystemTime, std::path::PathBuf)> = Vec::new();
    for dir in ["Desktop", "Downloads", "Pictures"] {
        let Ok(entries) = std::fs::read_dir(home.join(dir)) else {
            continue;
        };
        for entry in entries.flatten().take(400) {
            let path = entry.path();
            let image = path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                matches!(
                    e.to_lowercase().as_str(),
                    "png" | "jpg" | "jpeg" | "gif" | "webp"
                )
            });
            if !image {
                continue;
            }
            if let Ok(modified) = entry.metadata().and_then(|m| m.modified()) {
                found.push((modified, path));
            }
        }
    }
    found.sort_by_key(|entry| std::cmp::Reverse(entry.0));
    found.into_iter().take(8).map(|(_, p)| p).collect()
}

impl ChatPrompt {
    pub(crate) fn composer(&self) -> &ChatComposer {
        &self.composer
    }

    /// The facts the composer's actions are built from.
    pub(crate) fn composer_facts(
        &self,
        selection: Option<std::ops::Range<usize>>,
    ) -> crate::actions::ChatComposerFacts {
        let draft = self.input.text().to_string();
        let selected = selection
            .filter(|r| {
                !r.is_empty()
                    && r.end <= draft.len()
                    && draft.is_char_boundary(r.start)
                    && draft.is_char_boundary(r.end)
            })
            .map(|r| (r.clone(), draft[r].to_string()))
            .filter(|(_, s)| !s.trim().is_empty());
        crate::actions::ChatComposerFacts {
            poll_ready: self.composer.poll.is_none() && poll_from_draft(&draft).is_some(),
            draft,
            selection: selected,
            earlier: self
                .messages
                .iter()
                .enumerate()
                .filter(|(_, m)| !m.get_content().trim().is_empty())
                .map(|(i, m)| (i, m.get_content().trim().to_string()))
                .rev()
                .take(6)
                .collect(),
            images: recent_images(),
            saved_replies: saved_replies(),
            has_messages: self
                .messages
                .iter()
                .any(|m| !m.get_content().trim().is_empty()),
            scheduled: self.composer.scheduled.is_some(),
        }
    }

    pub(crate) fn remember_action_selection(&mut self, range: Option<std::ops::Range<usize>>) {
        self.composer.action_selection = range.filter(|r| !r.is_empty());
    }

    /// Runs one of the composer's actions (`chat:composer:*`). `Err` carries the line's words.
    pub(crate) fn run_composer_action(
        &mut self,
        id: &str,
        cx: &mut Context<Self>,
    ) -> Result<String, String> {
        let selection = self.composer.action_selection.clone();
        let done = |ok: bool, yes: &str, no: &str| {
            if ok {
                Ok(yes.to_string())
            } else {
                Err(no.to_string())
            }
        };
        match id {
            "bold" | "italic" => {
                let ok = selection.is_some_and(|r| self.format_selection(r, id, cx));
                done(
                    ok,
                    if id == "bold" {
                        "Made it bold"
                    } else {
                        "Made it italic"
                    },
                    "Couldn't format it: select the words again",
                )
            }
            "spoiler" => {
                let ok = selection.is_some_and(|r| self.hide_selection_as_spoiler(r, cx));
                done(
                    ok,
                    "Hidden as a spoiler until revealed",
                    "Couldn't hide it: select the words again",
                )
            }
            "poll" => done(
                self.make_poll(cx),
                "Made a poll; it isn't sent yet",
                "Couldn't make a poll: type two choices joined by “or”",
            ),
            "attach-copied" => done(
                self.handle_paste_for_image(cx),
                "Attached the copied image",
                "Couldn't attach it: copy an image first",
            ),
            "save-draft" => self
                .save_draft_for_later()
                .map(|_| "Saved the draft for later".to_string())
                .map_err(|e| format!("Couldn't save the draft: {e}")),
            "save-reply" => self
                .save_reusable_reply()
                .map(|_| "Saved as a reusable reply".to_string())
                .map_err(|e| format!("Couldn't save the reply: {e}")),
            "find" => {
                self.open_find(cx);
                Ok(String::new())
            }
            "summarize" => {
                self.request_summary(cx);
                Ok(String::new())
            }
            _ => {
                if let Some(index) = id.strip_prefix("quote:").and_then(|i| i.parse().ok()) {
                    return done(
                        self.quote_message(index, cx),
                        "Quoting that message in your reply",
                        "Couldn't quote it: the message changed",
                    );
                }
                if let Some(index) = id
                    .strip_prefix("insert-reply:")
                    .and_then(|i| i.parse().ok())
                {
                    return done(
                        self.insert_saved_reply(index, cx),
                        "Inserted the saved reply",
                        "Couldn't insert it: the reply changed",
                    );
                }
                if let Some(path) = id.strip_prefix("attach:") {
                    return done(
                        self.attach_image_path(std::path::Path::new(path), cx),
                        "Attached the image",
                        "Couldn't attach the image",
                    );
                }
                if let Some(at) = id
                    .strip_prefix("schedule:")
                    .and_then(|t| t.parse::<i64>().ok())
                {
                    let label = schedule_choices(chrono::Local::now())
                        .into_iter()
                        .find(|(_, t)| (*t - at).abs() < 120)
                        .map(|(l, _)| l)
                        .unwrap_or_else(|| "later".into());
                    let ok = self.schedule_send(at, label.clone(), cx);
                    return done(
                        ok,
                        &format!("Scheduled to send {}", label.to_lowercase()),
                        "Couldn't schedule it: the draft is empty",
                    );
                }
                Err("That action is no longer available".into())
            }
        }
    }

    fn set_draft(&mut self, text: String, cx: &mut Context<Self>) {
        let end = text.chars().count();
        self.input.set_text(text);
        self.input.set_cursor(end);
        cx.notify();
    }

    /// Wraps the selected words in Markdown emphasis.
    pub(crate) fn format_selection(
        &mut self,
        range: std::ops::Range<usize>,
        style: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        let (open, close) = match style {
            "bold" => ("**", "**"),
            "italic" => ("_", "_"),
            "code" => ("`", "`"),
            _ => return false,
        };
        let Some(text) = wrap_range(self.input.text(), range, open, close) else {
            return false;
        };
        self.set_draft(text, cx);
        true
    }

    /// Hides the selected words behind a spoiler until the reader reveals them.
    pub(crate) fn hide_selection_as_spoiler(
        &mut self,
        range: std::ops::Range<usize>,
        cx: &mut Context<Self>,
    ) -> bool {
        let draft = self.input.text().to_string();
        if range.is_empty()
            || range.end > draft.len()
            || !draft.is_char_boundary(range.start)
            || !draft.is_char_boundary(range.end)
        {
            return false;
        }
        let hidden = draft[range.clone()].to_string();
        let token = spoiler_token(self.composer.spoilers.len() + 1);
        let text = format!("{}{token}{}", &draft[..range.start], &draft[range.end..]);
        self.composer.spoilers.push((token, hidden));
        self.composer.spoilers_revealed = false;
        self.set_draft(text, cx);
        true
    }

    pub(crate) fn toggle_spoilers(&mut self, cx: &mut Context<Self>) {
        self.composer.spoilers_revealed = !self.composer.spoilers_revealed;
        cx.notify();
    }

    /// Turns "Matinee or evening" into a poll: the question stays in the composer and each
    /// choice gets its own field.
    pub(crate) fn make_poll(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(poll) = poll_from_draft(self.input.text()) else {
            return false;
        };
        let question = poll.question.clone();
        self.composer.poll = Some(poll);
        self.set_draft(question, cx);
        true
    }

    pub(crate) fn remove_poll(&mut self, cx: &mut Context<Self>) {
        self.composer.poll = None;
        cx.notify();
    }

    pub(crate) fn quote_message(&mut self, index: usize, cx: &mut Context<Self>) -> bool {
        let Some(message) = self.messages.get(index) else {
            return false;
        };
        self.composer.quote = Some(message.get_content().trim().to_string());
        cx.notify();
        true
    }

    pub(crate) fn remove_quote(&mut self, cx: &mut Context<Self>) {
        self.composer.quote = None;
        cx.notify();
    }

    pub(crate) fn attach_image_path(
        &mut self,
        path: &std::path::Path,
        cx: &mut Context<Self>,
    ) -> bool {
        let paths = ExternalPaths(vec![path.to_path_buf()].into());
        self.handle_file_drop(&paths, cx);
        self.pending_image.is_some()
    }

    /// Keeps the draft (words and extras) for this conversation to send later.
    pub(crate) fn save_draft_for_later(&self) -> anyhow::Result<()> {
        let text = self.composer.display(self.input.text());
        anyhow::ensure!(!text.trim().is_empty(), "There is no draft to save");
        let mut list = read_list("chat-drafts.json");
        list.retain(|v| v.get("chat").and_then(|c| c.as_str()) != Some(self.id.as_str()));
        list.insert(0, serde_json::json!({ "chat": self.id, "text": text, "savedAt": chrono::Utc::now().to_rfc3339() }));
        list.truncate(50);
        write_list("chat-drafts.json", &list)
    }

    /// Keeps the words as a reply that can be inserted in any conversation.
    pub(crate) fn save_reusable_reply(&self) -> anyhow::Result<()> {
        let text = self.input.text().trim().to_string();
        anyhow::ensure!(!text.is_empty(), "There is no wording to save");
        let mut list = read_list("saved-replies.json");
        list.retain(|v| v.get("text").and_then(|t| t.as_str()) != Some(text.as_str()));
        list.insert(0, serde_json::json!({ "text": text }));
        list.truncate(30);
        write_list("saved-replies.json", &list)
    }

    pub(crate) fn insert_saved_reply(&mut self, index: usize, cx: &mut Context<Self>) -> bool {
        let Some(reply) = saved_replies().into_iter().nth(index) else {
            return false;
        };
        let draft = self.input.text().trim_end().to_string();
        let text = if draft.is_empty() {
            reply
        } else {
            format!("{draft} {reply}")
        };
        self.set_draft(text, cx);
        true
    }

    /// Takes the draft out of the composer and sends it at `at`, while this chat stays open.
    pub(crate) fn schedule_send(&mut self, at: i64, label: String, cx: &mut Context<Self>) -> bool {
        let text = self.input.text().to_string();
        if text.trim().is_empty() {
            return false;
        }
        let serial = self.composer.next_serial();
        self.composer.scheduled = Some(ScheduledSend {
            serial,
            text,
            at,
            label,
        });
        self.set_draft(String::new(), cx);
        let wait = (at - chrono::Utc::now().timestamp()).max(0) as u64;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_secs(wait))
                .await;
            let _ = this.update(cx, |chat, cx| {
                if chat
                    .composer
                    .scheduled
                    .as_ref()
                    .is_some_and(|s| s.serial == serial)
                {
                    chat.send_scheduled_now(cx);
                }
            });
        })
        .detach();
        true
    }

    pub(crate) fn cancel_scheduled(&mut self, cx: &mut Context<Self>) {
        if let Some(scheduled) = self.composer.scheduled.take() {
            if self.input.text().trim().is_empty() {
                self.set_draft(scheduled.text, cx);
            }
        }
        cx.notify();
    }

    pub(crate) fn send_scheduled_now(&mut self, cx: &mut Context<Self>) {
        let Some(scheduled) = self.composer.scheduled.take() else {
            return;
        };
        self.send_words(scheduled.text, cx);
    }

    /// Sends `text` as its own message and puts the current draft back afterwards.
    pub(crate) fn send_words(&mut self, text: String, cx: &mut Context<Self>) {
        let draft = self.input.text().to_string();
        let extras = std::mem::take(&mut self.composer);
        self.composer.scheduled = extras.scheduled.clone();
        self.composer.serial = extras.serial;
        self.input.set_text(text);
        let _ = self.execute_conversation_command(
            crate::components::conversation_actions::ChatPromptConversationCommand::Send,
            cx,
        );
        let scheduled = self.composer.scheduled.take();
        self.composer = extras;
        self.composer.scheduled = scheduled;
        self.set_draft(draft, cx);
    }

    pub(crate) fn request_summary(&mut self, cx: &mut Context<Self>) {
        self.send_words("Summarize this conversation so far.".into(), cx);
    }

    pub(crate) fn open_find(&mut self, cx: &mut Context<Self>) {
        self.composer.find = Some(String::new());
        self.composer.find_index = 0;
        cx.notify();
    }

    /// Messages that contain the words being looked for, in order.
    pub(crate) fn find_matches(&self) -> Vec<usize> {
        let Some(query) = self
            .composer
            .find
            .as_deref()
            .map(str::to_lowercase)
            .filter(|q| !q.trim().is_empty())
        else {
            return Vec::new();
        };
        self.messages
            .iter()
            .enumerate()
            .filter(|(_, m)| m.get_content().to_lowercase().contains(&query))
            .map(|(i, _)| i)
            .collect()
    }

    fn focus_find_match(&mut self) {
        let matches = self.find_matches();
        if let Some(&message) = matches.get(self.composer.find_index % matches.len().max(1)) {
            if let Some(&turn) = message_turns(&self.messages).get(message) {
                self.turns_list_state.scroll_to_reveal_item(turn);
            }
        }
    }

    /// Keys while find is open: they edit the words looked for, not the draft.
    fn find_key(
        &mut self,
        key: &str,
        platform: bool,
        shift: bool,
        cx: &mut Context<Self>,
    ) -> Option<ChatMainInputKey> {
        let query = self.composer.find.as_mut()?;
        if platform {
            return None;
        }
        match key {
            "escape" => self.composer.find = None,
            "enter" | "return" | "down" => {
                self.composer.find_index += 1;
                self.focus_find_match();
            }
            "up" => {
                self.composer.find_index = self.composer.find_index.saturating_sub(1);
                self.focus_find_match();
            }
            "backspace" => {
                query.pop();
                self.composer.find_index = 0;
                self.focus_find_match();
            }
            "space" => query.push(' '),
            _ if key.chars().count() == 1 => {
                let c = key.chars().next().unwrap_or(' ');
                query.push(if shift { c.to_ascii_uppercase() } else { c });
                self.composer.find_index = 0;
                self.focus_find_match();
            }
            _ => return None,
        }
        cx.notify();
        Some(ChatMainInputKey::Handled)
    }

    /// Tab from the composer moves focus onto the conversation's latest turn; the draft stays.
    fn transcript_key(
        &mut self,
        key: &str,
        platform: bool,
        shift: bool,
        cx: &mut Context<Self>,
    ) -> Option<ChatMainInputKey> {
        if platform || key != "tab" || shift {
            return None;
        }
        self.ensure_conversation_turns_cache();
        let last = self.conversation_turns_cache.len().checked_sub(1)?;
        self.composer.transcript_focus = Some(last);
        self.turns_list_state.scroll_to_reveal_item(last);
        cx.notify();
        Some(ChatMainInputKey::FocusTranscript)
    }

    /// A key the main input received for this chat, before the chat's own grammar.
    pub(crate) fn composer_key(
        &mut self,
        key: &str,
        platform: bool,
        shift: bool,
        cx: &mut Context<Self>,
    ) -> Option<ChatMainInputKey> {
        self.find_key(key, platform, shift, cx)
            .or_else(|| self.transcript_key(key, platform, shift, cx))
    }

    /// Keys while a conversation turn has focus. Typing goes back to the composer.
    pub(crate) fn handle_transcript_key(
        &mut self,
        key: &str,
        key_char: Option<&str>,
        platform: bool,
        shift: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(focus) = self.composer.transcript_focus else {
            return false;
        };
        let last = self.conversation_turns_cache.len().saturating_sub(1);
        match key {
            "up" => self.composer.transcript_focus = Some(focus.saturating_sub(1)),
            "down" => self.composer.transcript_focus = Some((focus + 1).min(last)),
            "c" if platform => {
                self.copy_turn_response(focus, cx);
            }
            "escape" | "tab" => self.composer.transcript_focus = None,
            _ => {
                self.composer.transcript_focus = None;
                if !platform {
                    if let Some(ch) =
                        key_char.filter(|c| !c.is_empty() && !c.chars().any(char::is_control))
                    {
                        self.input.insert_str(ch);
                    }
                }
                let _ = shift;
            }
        }
        if let Some(turn) = self.composer.transcript_focus {
            self.turns_list_state.scroll_to_reveal_item(turn);
        }
        cx.notify();
        true
    }

    /// The draft's extras, drawn between the conversation and the composer's footer.
    pub(super) fn render_composer_extras(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let c = &self.composer;
        if !c.has_extras() && c.scheduled.is_none() && c.find.is_none() {
            return None;
        }
        let theme_colors = &self.theme.colors;
        let border = rgba((theme_colors.ui.border << 8) | CHAT_LAYOUT_BORDER_ALPHA);
        let muted = rgb(theme_colors.text.secondary);
        let primary = rgb(theme_colors.text.primary);
        let card = |id: &'static str| {
            div()
                .id(id)
                .debug_selector(move || id.to_string())
                .w_full()
                .px(px(CHAT_LAYOUT_CARD_PADDING_X))
                .py(px(CHAT_LAYOUT_CARD_PADDING_Y))
                .rounded(px(8.0))
                .border_1()
                .border_color(border)
                .flex()
                .flex_col()
                .gap(px(6.0))
        };
        let label = |text: String| div().text_xs().text_color(muted).child(text);
        let field = |id: String, name: &str, value: String| {
            div()
                .id(gpui::SharedString::from(id))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .w(px(84.0))
                        .text_xs()
                        .text_color(muted)
                        .child(name.to_string()),
                )
                .child(
                    div()
                        .flex_1()
                        .px(px(8.0))
                        .py(px(4.0))
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(border)
                        .text_sm()
                        .text_color(primary)
                        .child(value),
                )
        };
        let button = |id: &'static str, text: &'static str| {
            div()
                .id(id)
                .debug_selector(move || id.to_string())
                .px(px(8.0))
                .py(px(2.0))
                .rounded(px(6.0))
                .border_1()
                .border_color(border)
                .text_xs()
                .text_color(primary)
                .cursor_pointer()
                .child(text)
        };
        let mut column = div().w_full().flex().flex_col().gap(px(8.0));
        if let Some(query) = &c.find {
            let matches = self.find_matches();
            let found = if query.trim().is_empty() {
                "Type to find words in this conversation · Esc closes".to_string()
            } else if matches.is_empty() {
                "No matches · Esc closes".to_string()
            } else {
                format!(
                    "{} of {} · ↵ next · Esc closes",
                    c.find_index % matches.len() + 1,
                    matches.len()
                )
            };
            column = column.child(
                card("chat-find-bar")
                    .child(label("Find in conversation".into()))
                    .child(field("chat-find-field".into(), "Find", format!("{query}|")))
                    .child(label(found)),
            );
        }
        if let Some(quote) = &c.quote {
            column = column.child(
                card("chat-quote")
                    .child(label("Quoting".into()))
                    .child(
                        div()
                            .pl(px(8.0))
                            .border_l_2()
                            .border_color(border)
                            .text_sm()
                            .text_color(primary)
                            .child(quote.clone()),
                    )
                    .child(
                        button("chat-quote-remove", "Remove quote")
                            .on_click(cx.listener(|this, _, _, cx| this.remove_quote(cx))),
                    ),
            );
        }
        if let Some(poll) = &c.poll {
            let mut poll_card = card("chat-poll")
                .child(label("Poll · not sent yet".into()))
                .child(field(
                    "chat-poll-question".into(),
                    "Question",
                    self.input.text().to_string(),
                ));
            for (i, choice) in poll.choices.iter().enumerate() {
                poll_card = poll_card.child(field(
                    format!("chat-poll-choice-{}", i + 1),
                    &format!("Choice {}", i + 1),
                    choice.clone(),
                ));
            }
            column = column.child(
                poll_card.child(
                    button("chat-poll-remove", "Remove poll")
                        .on_click(cx.listener(|this, _, _, cx| this.remove_poll(cx))),
                ),
            );
        }
        if !c.spoilers.is_empty() {
            let mut spoiler = card("chat-spoiler").child(label(format!(
                "{} hidden as a spoiler · readers reveal it",
                if c.spoilers.len() == 1 {
                    "1 part".to_string()
                } else {
                    format!("{} parts", c.spoilers.len())
                }
            )));
            for (token, hidden) in &c.spoilers {
                spoiler = spoiler.child(field(
                    format!(
                        "chat-spoiler-{}",
                        token.trim_matches(['[', ']']).replace(' ', "-")
                    ),
                    token,
                    if c.spoilers_revealed {
                        hidden.clone()
                    } else {
                        "•".repeat(hidden.chars().count().clamp(3, 12))
                    },
                ));
            }
            column = column.child(
                spoiler.child(
                    button(
                        "chat-spoiler-reveal",
                        if c.spoilers_revealed {
                            "Hide"
                        } else {
                            "Reveal"
                        },
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_spoilers(cx))),
                ),
            );
        }
        if let Some(scheduled) = &c.scheduled {
            column =
                column.child(
                    card("chat-scheduled")
                        .child(label(format!(
                            "Scheduled · sends {}",
                            scheduled.label.to_lowercase()
                        )))
                        .child(
                            div()
                                .text_sm()
                                .text_color(primary)
                                .child(scheduled.text.clone()),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .gap(px(8.0))
                                .child(button("chat-scheduled-send-now", "Send now").on_click(
                                    cx.listener(|this, _, _, cx| this.send_scheduled_now(cx)),
                                ))
                                .child(button("chat-scheduled-cancel", "Cancel").on_click(
                                    cx.listener(|this, _, _, cx| this.cancel_scheduled(cx)),
                                )),
                        ),
                );
        }
        Some(column.into_any_element())
    }
}

#[cfg(test)]
mod composer_tests {
    use super::*;

    #[test]
    fn a_poll_has_a_question_and_separate_choices() {
        let poll = poll_from_draft("Matinee or evening").unwrap();
        assert_eq!(poll.question, "Matinee or evening?");
        assert_eq!(poll.choices, ["Matinee", "Evening"]);
        assert_eq!(
            poll_from_draft("red, green, or blue").unwrap().choices,
            ["Red", "Green", "Blue"]
        );
        assert!(poll_from_draft("Bell check").is_none());
    }

    #[test]
    fn a_spoiler_stays_hidden_in_the_display_and_is_marked_when_sent() {
        let composer = ChatComposer {
            spoilers: vec![(spoiler_token(1), "Apple".into())],
            ..Default::default()
        };
        let shown = composer.display("Red fruit [spoiler 1]");
        assert_eq!(shown, "Red fruit [spoiler 1]");
        assert_eq!(composer.outbound(&shown), "Red fruit ||Apple||");
        let quoted = ChatComposer {
            quote: Some("Ready".into()),
            poll: poll_from_draft("A or B"),
            ..Default::default()
        };
        assert_eq!(
            quoted.display("A or B?"),
            "> Ready\n\nPoll: A or B?\n1. A\n2. B"
        );
    }

    #[test]
    fn wrapping_and_turns() {
        assert_eq!(
            wrap_range("I recommend Moonrise", 12..20, "**", "**").as_deref(),
            Some("I recommend **Moonrise**")
        );
        assert!(wrap_range("abc", 2..2, "*", "*").is_none());
        let m = vec![
            ChatPromptMessage::assistant("a"),
            ChatPromptMessage::user("b"),
            ChatPromptMessage::assistant("c"),
            ChatPromptMessage::user("d"),
        ];
        assert_eq!(message_turns(&m), [0, 1, 1, 2]);
    }
}
