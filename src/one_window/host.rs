//! Feeds the main window's words, name matches, Jev's answers and a monotonic clock to
//! `sk_one_window::OneWindow`, and applies every effect it returns.
//!
//! The reducer owns the rules: which header leads the list, where Jev's rows go, what Enter runs
//! and when it is ignored, and how the window's height moves. Nothing here decides any of that;
//! it translates between the reducer's rows and the launcher's search results, runs what the
//! reducer says to run, and moves the window where the reducer says.

use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::time::{Duration, Instant};

use gpui::Context;
use sk_one_window::contract::{words, MAX_MATCHES};
use sk_one_window::{Effect, Event, Item, Key, Row};

use crate::intent::{JevError, JevRow, Plan};
use crate::list_item::GroupedListItem;
use crate::scripts::{IntentMatch, SearchResult};
use crate::{AppView, MainMenuDispatchResult, MainMenuSelectionOrigin, ScriptListApp};

/// Jev counts as down for the words it was asked about once this passes without an answer.
const JEV_TIMEOUT: Duration = Duration::from_secs(5);

/// Milliseconds on the host's clock.
type Ms = sk_one_window::Ms;

#[derive(Default)]
pub(crate) struct OneWindowHost {
    epoch: Option<Instant>,
    now: Ms,
    /// The one pending `Tick`; a timer for any other time is stale.
    wake_at: Option<Ms>,
    published_subject_page: Option<String>,
    pub(crate) tab_hints: bool,
    pub(super) editing_font: bool,
    pub(super) personal: super::personal_rules::PersonalHost,
    pub(crate) front_probe: Option<crate::frontmost_app_tracker::TrackedApp>,
    /// The current show-time window observation; titles and PIDs alone are not action targets.
    pub(crate) observed_front: Option<(
        crate::frontmost_app_tracker::TrackedApp,
        crate::intent::window_target::WindowTarget,
    )>,
    pub(crate) tab_modifier_generation: u64,
    /// The fixed height the main list's window is at or was last asked to take; cleared while a
    /// prompt sizes the window its own way.
    pub(super) height: Option<f32>,
    /// Mode of the launcher that opened a view; a numbered or direct hotkey has no return mode.
    pub(crate) return_mode: Option<crate::MainWindowMode>,
    pub(super) window: Option<gpui::AnyWindowHandle>,
    /// Words the reducer put in the input; their echo from the input isn't typing.
    echo: Option<String>,
    /// Invalidates a pending, read-only Save-sheet preview when the user moves on.
    pub(super) fill_preview: u64,
    pub(super) handoff_listening: bool,
    pub(super) handoff_draft: Option<super::handoff::OpenDraft>,
    jev_asked: u64,
    jev_pending: Option<(u64, String)>,
    jev_timed_out: Option<u64>,
    jev_responses: u64,
    /// A row that ran and opened something; its title is what finished when that ends.
    finishing: Option<Row>,
    last_run: Option<Row>,
    /// What was highlighted when ⌘K staged something.
    pub(super) staged_from: Option<super::staging::StagedFrom>,
    pub(crate) work: super::work::WorkHost,
    pub(crate) learns: super::learns::LearnsHost,
    pub(crate) cursor_voice: crate::CursorHost,
    pub(super) ledger: super::ledger_view::LedgerHost,
    pub(super) timers: sk_one_window::countdown::Timers,
    pub(super) timer_undo: Option<u64>,
    /// The form, answer or note open in place of the list.
    pub(super) view: Option<super::views::HostedView>,
    /// The input's words the open view last took.
    pub(super) view_text: Option<String>,
    /// What was staged when this turn began: the subject a staged row that ran acts on.
    pub(super) acting_on: Option<sk_one_window::Subject>,
    /// Whether a view covered the list after the last turn. The input's ghost words belong to
    /// the list, so they go when a view opens and come back when it closes.
    pub(super) covered: bool,
    /// A note asked for while the window was hidden, opened once it's shown.
    pub(crate) note_open_revision: u64,
    pub(crate) note_waiting: Option<crate::notes::NoteTarget>,
    /// Scrolls a long view's rows so the highlighted one stays in sight.
    pub(super) view_scroll: gpui::ScrollHandle,
    /// The row it last scrolled to, so the wheel can scroll freely until the highlight moves.
    pub(super) view_scrolled_to: std::cell::Cell<Option<usize>>,
    /// What a view staged with ⌘K, while its actions are listed in its place.
    pub(super) view_stage: Option<super::view_staging::ViewStage>,
    /// What each name the list last drew stands for, so a name the reducer keeps under the
    /// highlight still draws and runs when a search for the same words leaves it out.
    names_drawn: HashMap<String, SearchResult>,
    /// Preserved pixels are not authority to run a withdrawn or changed command.
    pub(crate) retired_keys: HashSet<String>,
}

/// What the reducer did with one event.
#[derive(Default)]
pub(crate) struct Handled {
    pub(crate) consumed: bool,
    /// The key goes to the list's old default (Esc hides the window).
    pub(crate) passed: bool,
    pub(crate) ignored: bool,
    pub(crate) ran: bool,
    pub(crate) run_error: Option<anyhow::Error>,
}

impl Handled {
    pub(crate) fn taken(&self) -> bool {
        self.consumed && !self.passed
    }
}

/// How strongly a search result's match owns Enter, 0–100, by the tier its score encodes.
/// A compact fuzzy near-miss or a match only in a description, file name, path or body is
/// listed but lands under [`sk_one_window::contract::WEAK_SCORE`].
fn name_strength(result: &SearchResult) -> u8 {
    use crate::scripts::search::{
        TIER_ACRONYM_PRIMARY, TIER_ALIAS, TIER_COMPACT_FUZZY_PRIMARY, TIER_DESCRIPTION,
        TIER_EXACT_PRIMARY, TIER_FILENAME, TIER_KEYWORD, TIER_PATH, TIER_PREFIX_PRIMARY,
        TIER_SLIP_PRIMARY, TIER_SUBSTRING_PRIMARY, TIER_WORD_BOUNDARY_PRIMARY,
    };
    match result.match_tier() {
        TIER_EXACT_PRIMARY.. => 100,
        TIER_PREFIX_PRIMARY.. => 95,
        TIER_WORD_BOUNDARY_PRIMARY.. => 90,
        TIER_SUBSTRING_PRIMARY.. => 80,
        TIER_ACRONYM_PRIMARY.. => 75,
        TIER_COMPACT_FUZZY_PRIMARY.. => 40,
        TIER_SLIP_PRIMARY.. => 38,
        TIER_ALIAS.. => 70,
        TIER_KEYWORD.. => 60,
        TIER_DESCRIPTION.. => 35,
        TIER_FILENAME.. => 30,
        TIER_PATH.. => 20,
        1.. => 10,
        _ => 0,
    }
}

/// A fallback the window offers for the words: the key prefix the reducer knows it by and where
/// it ranks. What the words' shape asks for comes first (a URL, a sum, a path), then the user's own
/// fallback scripts, the web, the files and the model. The rest stay in the full results.
fn offered_fallback(result: &SearchResult) -> Option<(String, u8)> {
    let SearchResult::Fallback(fallback) = result else {
        return None;
    };
    let item = match &fallback.fallback {
        crate::fallbacks::FallbackItem::Builtin(item) => item,
        crate::fallbacks::FallbackItem::Script(config) => {
            return Some((
                format!("fallback-script/{}", config.script.source_command_id()),
                3,
            ));
        }
    };
    let (prefix, rank) = match item.id {
        "open-url" => ("fallback-open-url", 0),
        "calculate" => ("fallback-calculate", 1),
        "open-file" => ("fallback-open-file", 2),
        "search-google" => ("fallback-google", 4),
        crate::fallbacks::builtins::SEARCH_FILES_FALLBACK_ID => ("fallback-search-files", 5),
        "search-google-ai" => ("fallback-ai", 6),
        _ => return None,
    };
    Some((prefix.to_string(), rank))
}

/// Where a name comes from, for spreading the few name rows across sources: commands (scripts,
/// apps, built-ins) are one source, and each passive source (files, tabs, conversations, notes,
/// clipboard…) is its own.
fn name_source(result: &SearchResult) -> &'static str {
    match result {
        SearchResult::Script(_)
        | SearchResult::Scriptlet(_)
        | SearchResult::Flow(_)
        | SearchResult::Skill(_)
        | SearchResult::BuiltIn(_)
        | SearchResult::App(_)
        | SearchResult::Agent(_) => "command",
        other => other.type_label(),
    }
}

/// Which names, by their place in the search's order, fill `budget` rows: the best one, then the
/// best of each source not shown yet, then the next best. One busy source (a folder of files)
/// never hides the conversation or tab that also matched. Returned in the search's order.
pub(crate) fn pick_across_sources(sources: &[&str], budget: usize) -> Vec<usize> {
    let mut picked: Vec<usize> = Vec::with_capacity(budget);
    let mut seen: Vec<&str> = Vec::new();
    for (at, source) in sources.iter().enumerate() {
        if picked.len() >= budget {
            break;
        }
        if !seen.contains(source) {
            seen.push(source);
            picked.push(at);
        }
    }
    for at in 0..sources.len() {
        if picked.len() >= budget {
            break;
        }
        if !picked.contains(&at) {
            picked.push(at);
        }
    }
    picked.sort_unstable();
    picked
}

fn jev_rows(readings: &[JevRow]) -> Vec<Row> {
    readings
        .iter()
        .map(|reading| {
            let mut row = Row::new(reading.key.clone(), reading.plan.title.clone());
            row.p = Some(reading.plan.probability as f32);
            // Only a plain, one-step launch duplicates a name. "Move Slack" and
            // compound plans are useful alternatives even if Slack is listed.
            if reading.plan.clauses.is_empty() {
                if let [crate::intent::Step::Command { command }] = reading.plan.steps.as_slice() {
                    row.target = Some(command.name.clone());
                }
            }
            if crate::intent::launcher::unavailable(&reading.plan).is_some() {
                row.with_enter_label("Unavailable")
            } else {
                row
            }
        })
        .collect()
}

impl ScriptListApp {
    pub(super) fn one_window_now(&mut self, cx: &Context<Self>) -> Ms {
        let now = cx.background_executor().now();
        let epoch = *self.one_window_host.epoch.get_or_insert(now);
        let ms =
            u64::try_from(now.saturating_duration_since(epoch).as_millis()).unwrap_or(u64::MAX);
        self.one_window_host.now = self.one_window_host.now.max(ms);
        self.one_window_host.now
    }

    /// The reducer's time as of the last event the host fed it; what rendering reads.
    pub(crate) fn one_window_clock(&self) -> Ms {
        self.one_window_host.now
    }

    /// The reducer's clock read now, without feeding it an event.
    fn one_window_peek_now(&self, cx: &Context<Self>) -> Ms {
        self.one_window_host
            .epoch
            .map_or(self.one_window_host.now, |epoch| {
                let since = cx
                    .background_executor()
                    .now()
                    .saturating_duration_since(epoch);
                u64::try_from(since.as_millis())
                    .unwrap_or(u64::MAX)
                    .max(self.one_window_host.now)
            })
    }

    /// Whether the reducer owns the list for these words. Launcher syntax, the calculator,
    /// attachment portals and pickers keep their own lists.
    pub(crate) fn one_window_owns(&self, text: &str) -> bool {
        if !matches!(self.current_view, AppView::ScriptList) {
            return false;
        }
        if self.one_window.in_view() {
            return true;
        }
        let picker_owns = self.menu_syntax_object_selector_state.owns_main_list()
            || self.menu_syntax_trigger_picker_state.owns_main_list();
        if self.menu_syntax_mode.capture_composer_owns_input_for(text) {
            return !picker_owns;
        }
        self.inline_calculator.is_none()
            && self.active_script_list_attachment_portal_kind().is_none()
            && !picker_owns
            && !self.spine_projection_owns_main_list()
            && !crate::menu_syntax::active_filter_head_owns_main_list(text)
            && self.menu_syntax_mode.command_for(text).is_none()
            && self.menu_syntax_mode.incomplete_hint_for(text).is_none()
            && !self.menu_syntax_mode.command_owns_input_for(text)
            && !self
                .menu_syntax_mode
                .advanced_query_for(text)
                .is_some_and(|query| query.has_source_filters() || query.has_predicates())
    }

    pub(crate) fn one_window_owns_list(&self) -> bool {
        self.one_window_owns(&self.filter_text)
    }

    /// Feeds one event and applies everything the reducer says, including events that
    /// effects answer at once (a recalled Jev answer).
    pub(crate) fn one_window_handle(&mut self, event: Event, cx: &mut Context<Self>) -> Handled {
        self.one_window_handle_turn(vec![event], cx)
    }

    /// Feeds events that happen in one turn: the reducer sees them at the same moment.
    pub(super) fn one_window_handle_turn(
        &mut self,
        events: Vec<Event>,
        cx: &mut Context<Self>,
    ) -> Handled {
        // A reading or its timer can finish between two paints. If Return changes, update
        // the actual footer host with the committed choice rather than leaving its previous
        // button actionable/observable until some unrelated frame is drawn.
        let previous_capsule = (self.one_window_host.window.is_some()
            && events.iter().any(|event| {
                matches!(
                    event,
                    Event::Jev { .. } | Event::JevDown { .. } | Event::Tick
                )
            }))
        .then(|| {
            (
                self.one_window_visible_enter(),
                self.one_window_enter_arming(),
            )
        });
        let mut queue = VecDeque::from(events);
        let mut handled = Handled::default();
        let mut runs = Vec::new();
        let action_page = self.one_window.page_for_action();
        let mut works = Vec::new();
        let mut first = true;
        self.one_window_load_lessons(cx);
        let now = self.one_window_now(cx);
        self.one_window_host.acting_on = self.one_window.staged().map(|s| s.subject.clone());
        while let Some(event) = queue.pop_front() {
            if matches!(
                event,
                Event::Text(_)
                    | Event::Dismissed
                    | Event::Summon
                    | Event::View(_)
                    | Event::Stage(_)
                    | Event::Key(_)
            ) {
                self.one_window_host.fill_preview =
                    self.one_window_host.fill_preview.wrapping_add(1);
            }
            if matches!(&event, Event::Text(s) if self.one_window_host.jev_pending.as_ref().is_some_and(|(_,words)| words != s))
                || matches!(
                    &event,
                    Event::Dismissed | Event::Summon | Event::View(_) | Event::Stage(_)
                )
            {
                self.one_window_cancel_jev();
            }
            let typed = matches!(event, Event::Text(_));
            let outcome = self.one_window.handle(now, event);
            if std::mem::take(&mut first) {
                handled.consumed = outcome.consumed;
            }
            for effect in outcome.effects {
                match effect {
                    Effect::Run { row, .. } => runs.push(row),
                    Effect::PassKey(_) => handled.passed = true,
                    Effect::EnterIgnored => {
                        handled.ignored = true;
                        tracing::info!(target: "script_kit::one_window", event = "enter_ignored");
                    }
                    Effect::AskJev { text } => self.one_window_ask_jev(text, &mut queue, cx),
                    Effect::WakeAt(at) => self.one_window_wake_at(at, cx),
                    Effect::SetInput(text) => self.one_window_set_input(text, cx),
                    Effect::Hide { .. } => self.close_and_reset_window(cx),
                    // Summon comes from the show path, which is already showing the window.
                    Effect::Show => {}
                    Effect::ActionsFor(subject) => {
                        queue.push_back(self.one_window_actions_for(&subject));
                    }
                    Effect::ViewKey(key) => match self.one_window.views().top() {
                        Some(top) if super::work::WORK_VIEWS.contains(&top.name.as_str()) => {
                            queue.push_back(Event::Work(sk_one_window::work::WorkEvent::ViewKey(
                                key,
                            )));
                        }
                        Some(_) if self.one_window_hosted_view().is_some() => {
                            queue.extend(self.one_window_hosted_view_key(key, cx));
                        }
                        _ => self.one_window_ledger_effect(Effect::ViewKey(key), cx),
                    },
                    Effect::Work(work) => works.push(work),
                    Effect::OpenScript { name } => self.one_window_open_script(name, cx),
                    Effect::SaveScript { entry, name, said } => {
                        if !self.one_window_save_script(name.clone(), said) {
                            queue.push_back(Event::ScriptNotSaved(entry));
                            queue.push_back(Event::Notice(sk_one_window::notice::Notice::new(
                                crate::line_notice::FAILED,
                                format!("Couldn't save “{name}” as a script."),
                            )));
                        }
                    }
                    Effect::TalkAsk { words, last } => self.one_window_talk_ask(words, last, cx),
                    Effect::Paste { text, app } => self.one_window_paste(text, app, cx),
                    Effect::TalkEnded => self.one_window_talk_ended(),
                    Effect::Learned => self.one_window_learned(),
                    Effect::AddToNote { text } => self.one_window_add_to_note(text, cx),
                    effect @ (Effect::Held { .. } | Effect::Undo { .. } | Effect::Again { .. }) => {
                        self.one_window_ledger_effect(effect, cx)
                    }
                }
            }
            if typed {
                queue.extend(self.one_window_view_typed());
                self.one_window_say_notes_trouble(cx);
            }
        }
        for row in runs {
            handled.ran = true;
            let said = self.one_window_host.ledger.said;
            let title = row.title.clone();
            if let Err(error) = if row.key.starts_with("subject/") {
                self.run_subject_action(&row, action_page.clone(), cx)
            } else {
                self.one_window_run(row, cx)
            } {
                tracing::warn!(
                    target: "script_kit::one_window",
                    event = "run_failed",
                    error = %error,
                );
                if self.one_window_host.ledger.said == said {
                    let words = run_failure_words(&title, &error);
                    self.one_window_notice(crate::line_notice::FAILED, words, cx);
                }
                handled.run_error = Some(error);
            }
        }
        for work in works {
            self.one_window_apply_work(work, cx);
        }
        self.one_window_let_go(cx);
        self.one_window_views_follow(cx);
        self.one_window_after_turn();
        self.one_window_remember_runs(now, cx);
        if previous_capsule.is_some_and(|(target, arming)| {
            arming != self.one_window_enter_arming() || target != self.one_window_visible_enter()
        }) {
            self.one_window_in_window_later(cx, |app, window, cx| {
                if app.one_window_host.window == Some(window.window_handle())
                    && app.one_window_owns_list()
                    && (window.is_owned_hidden() || crate::is_main_window_visible())
                {
                    // Derive the config at delivery. A newer key or surface always wins.
                    app.sync_main_footer_popup(window, cx);
                }
            });
        }
        cx.notify();
        handled
    }

    /// A key the list got. The reducer sees the row the user is on first, and the highlight
    /// follows wherever the key moved it.
    pub(crate) fn one_window_key(&mut self, key: Key, cx: &mut Context<Self>) -> Handled {
        if matches!(key, Key::Enter | Key::CmdK) && self.one_window_name_is_retired() {
            return Handled {
                consumed: true,
                ignored: true,
                ..Default::default()
            };
        }
        if matches!(self.current_view, AppView::ScriptList)
            && !self.one_window.in_view()
            && matches!(key, Key::Enter | Key::CmdDigit(_) | Key::CmdK | Key::Space)
            && (!self.root_search.query_is_current()
                || self.main_menu_committed_query_stamp()
                    != self.root_search.computed_query_stamp())
        {
            return Handled {
                consumed: true,
                ignored: true,
                ..Default::default()
            };
        }
        let navigating = matches!(key, Key::Up | Key::Down);
        if navigating {
            self.one_window_follow_host_selection(cx);
        } else if matches!(key, Key::Enter | Key::CmdK)
            && self.one_window_owns_list()
            && !self.one_window_view_covers_list()
            && !self.one_window_shows_every_result()
            && self.one_window_host_position() != Some(self.one_window.list().sel)
        {
            // Resolving an activation is not a selection gesture. Don't let an
            // unsynchronized highlight authorize a different reducer row.
            return Handled {
                consumed: true,
                ignored: true,
                ..Default::default()
            };
        }
        let before = self.one_window_jev_token();
        let handled = self.one_window_handle(Event::Key(key), cx);
        if self.one_window_jev_token() != before {
            self.one_window_republish("one_window_key", cx);
        }
        self.one_window_show_selection(
            if navigating {
                MainMenuSelectionOrigin::Keyboard
            } else {
                MainMenuSelectionOrigin::ProviderReconciliation
            },
            cx,
        );
        handled
    }

    /// Enter on the list: what the reducer runs, or nothing when it waits or ignores the key.
    pub(crate) fn one_window_enter(
        &mut self,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<MainMenuDispatchResult> {
        if let Some(block) = self.one_window_visible_enter().blocked {
            // An obsolete binding is terminal. There is no confirmation to
            // complete, nor a pending Return for the next provider response.
            self.update_main_menu_dispatch_status("refused", Some(block.code()));
            anyhow::bail!(block.code());
        }
        let handled = self.one_window_key(Key::Enter, cx);
        if let Some(error) = handled.run_error {
            return Err(error);
        }
        if handled.ran {
            return Ok(MainMenuDispatchResult::Dispatched);
        }
        self.update_main_menu_dispatch_status(
            "pendingConfirmation",
            Some(if handled.ignored {
                "enter_guard"
            } else {
                "waiting_for_jev"
            }),
        );
        Ok(MainMenuDispatchResult::PendingConfirmation)
    }

    /// The list's place of the highlighted row, among the rows it can land on.
    fn one_window_host_position(&self) -> Option<usize> {
        self.main_menu_committed_rows()
            .iter()
            .find(|row| row.grouped_index == self.selected_index)
            .and_then(|row| row.selectable_ordinal)
    }

    /// Mirror a deliberate movement into the reducer; never use this to publish results.
    pub(crate) fn one_window_follow_host_selection(&mut self, cx: &mut Context<Self>) {
        if self.one_window_shows_every_result() {
            self.one_window_name_every_results_enter(cx);
            return;
        }
        if !self.one_window_owns_list() || self.one_window_view_covers_list() {
            return;
        }
        let Some(position) = self.one_window_host_position() else {
            return;
        };
        if position != self.one_window.list().sel {
            self.one_window_handle(Event::Select(position), cx);
        }
    }

    /// In every result's view, ↵ names what the highlighted result does, as it does in the
    /// launcher.
    pub(super) fn one_window_name_every_results_enter(&mut self, cx: &mut Context<Self>) {
        let label = match self.painted_main_menu_selected_subject() {
            Some(crate::ResolvedMainMenuSelection::SearchResult { result, .. }) => {
                crate::ui_window::main_window_result_action_label(
                    result,
                    crate::ui_window::footer_frontmost_app_name().as_deref(),
                )
            }
            None => "Choose a result".to_string(),
            _ => return,
        };
        let target =
            sk_one_window::EnterTarget::new(super::learns::OwnView::AllResults.name(), label);
        if self.one_window.enter_target(self.one_window_clock()) != target {
            self.one_window_handle(Event::ViewEnter(target), cx);
        }
    }

    pub(super) fn one_window_show_selection(
        &mut self,
        origin: MainMenuSelectionOrigin,
        cx: &mut Context<Self>,
    ) {
        if self.one_window_view_covers_list() || self.one_window_shows_every_result() {
            return;
        }
        let position = self.one_window.list().sel;
        let Some(row) = self
            .main_menu_committed_rows()
            .iter()
            .find(|row| row.selectable_ordinal == Some(position))
        else {
            return;
        };
        let grouped_index = row.grouped_index;
        if grouped_index == self.selected_index {
            return;
        }
        if origin == MainMenuSelectionOrigin::Keyboard {
            self.set_selected_index(grouped_index, "one_window", cx);
        } else {
            use crate::scrolling::list_interaction::MainMenuSelectionIntent::{
                AutomaticAnchor, ExplicitAnchor,
            };
            if origin == MainMenuSelectionOrigin::ProviderReconciliation
                && matches!(self.main_menu_selection_intent(),
                AutomaticAnchor { stable_key } | ExplicitAnchor { stable_key } if stable_key != &row.stable_key)
            {
                return;
            }
            self.select_main_menu_row(grouped_index, origin, cx);
        }
    }

    /// Every result for the words is listed as it came from the search, not the reducer's few
    /// rows, so neither highlight follows the other.
    pub(crate) fn one_window_shows_every_result(&self) -> bool {
        self.one_window_own_view() == Some(super::learns::OwnView::AllResults)
    }

    /// The committed words changed. With Jev off there is nothing to wait for: its rows settle
    /// in the same turn as the key.
    pub(crate) fn one_window_text(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.one_window_host.echo.take().as_deref() == Some(text)
            || !self.one_window_owns(text)
            || self.one_window.text() == text
        {
            return;
        }
        self.one_window_host.names_drawn.clear();
        self.one_window_host.retired_keys.clear();
        self.settle_intent_oracle_slot();
        let mut turn = vec![Event::Text(text.to_string())];
        if self.intent_launcher.is_off()
            && !text.trim().is_empty()
            && self
                .intent_tab_browser()
                .and_then(|app| crate::intent::engine::named_tab_plan(text, app))
                .is_none()
        {
            turn.push(Event::JevDown {
                text: text.to_string(),
            });
        }
        self.one_window_handle_turn(turn, cx);
    }

    pub(super) fn one_window_set_input(&mut self, text: String, cx: &mut Context<Self>) {
        if text == self.filter_text || !matches!(self.current_view, AppView::ScriptList) {
            return;
        }
        self.one_window_host.echo = Some(text.clone());
        self.filter_text = text.clone();
        self.pending_filter_sync = true;
        if matches!(
            self.one_window_hosted_view(),
            Some(super::views::HostedView::Form(_))
        ) {
            self.filter_coalescer.reset();
        } else {
            self.queue_filter_compute(text, cx);
        }
    }

    fn one_window_wake_at(&mut self, at: Ms, cx: &mut Context<Self>) {
        self.one_window_host.wake_at = Some(at);
        let delay = Duration::from_millis(at.saturating_sub(self.one_window_host.now));
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |app, cx| {
                if app.one_window_host.wake_at != Some(at) {
                    return;
                }
                app.one_window_host.wake_at = None;
                let before = app.one_window_jev_token();
                app.one_window_handle(Event::Tick, cx);
                if app.one_window_jev_token() != before {
                    app.one_window_republish("one_window_tick", cx);
                }
            });
        })
        .detach();
    }

    pub(super) fn one_window_republish(&mut self, reason: &'static str, cx: &mut Context<Self>) {
        if self.one_window_owns(&self.computed_filter_text) {
            self.commit_main_menu_results_refresh(reason, None, cx, |_, _| true);
        }
    }

    /// Changes whenever Jev's rows would draw differently, so the list's cache rebuilds.
    pub(crate) fn one_window_jev_token(&self) -> u64 {
        let list = self.one_window.list();
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.one_window.personal_rules().home_mode.hash(&mut hasher);
        list.jev.settled_for(&list.text).hash(&mut hasher);
        for slot in (0..list.jev.len()).filter_map(|i| list.jev.get(i)) {
            slot.row.as_ref().map(|row| &row.key).hash(&mut hasher);
            slot.stale.hash(&mut hasher);
        }
        for row in self.one_window.staged().iter().flat_map(|s| &s.rows) {
            row.key.hash(&mut hasher);
        }
        self.one_window
            .subject_page()
            .map(|p| p.id)
            .hash(&mut hasher);
        self.one_window_own_token().hash(&mut hasher);
        self.one_window_ledger_token(&mut hasher);
        hasher.finish()
    }

    // ------------------------------------------------------------------ the list

    /// Every list the reducer owns is its layout, headers and all: for typed words the name
    /// matches the search found and Jev's three rows; for an empty input what the launcher
    /// suggests, or what's staged. Lists the reducer doesn't own come back unchanged.
    pub(crate) fn one_window_list(
        &mut self,
        grouped: Vec<GroupedListItem>,
        flat: Vec<SearchResult>,
        text: &str,
        cx: &mut Context<Self>,
    ) -> (Vec<GroupedListItem>, Vec<SearchResult>, bool) {
        if !self.one_window_owns(text) {
            return (grouped, flat, false);
        }
        if self.one_window_shows_every_result() {
            return (grouped, flat, false);
        }
        if let Some((grouped, flat)) = self
            .one_window_own_list()
            .or_else(|| self.one_window_ledger_list(text))
        {
            return (grouped, flat, true);
        }
        // Only the input owner may change the words. A cache rebuild can arrive
        // after another keystroke; never replay its prefix as a user event.
        if text != self.filter_text
            || (!self.one_window.in_view() && self.one_window.text() != text)
        {
            return (Vec::new(), Vec::new(), true);
        }
        let results = if text.trim().is_empty() {
            let (rows, results) = self.one_window_suggestions(&grouped, &flat);
            self.one_window_handle(Event::Suggested(rows), cx);
            results
        } else {
            let (rows, results) = self.one_window_names(&grouped, &flat, text);
            let (rows, mut results) = self.one_window_more_names(text, rows, results, cx);
            self.one_window_handle(Event::names(text, rows), cx);
            // Keep the original painted row when a source withdraws or changes
            // the command, but not its authority to execute.
            for row in &self.one_window.list().names {
                if let Some(old) = self.one_window_host.names_drawn.get(&row.key) {
                    if results.get(&row.key).is_none_or(|r| {
                        r.main_menu_content_fingerprint() != old.main_menu_content_fingerprint()
                    }) {
                        if let Some(key) = old.stable_selection_key() {
                            self.one_window_host.retired_keys.insert(key);
                        }
                        results.insert(row.key.clone(), old.clone());
                    }
                }
            }
            self.one_window_host.names_drawn = results.clone();
            results
        };
        let (mut laid_out, flat) = self.one_window_layout(&results, text);
        laid_out.extend(
            grouped
                .into_iter()
                .filter(|item| matches!(item, GroupedListItem::Status(_))),
        );
        (laid_out, flat, true)
    }

    /// What the launcher lists for an empty input, in order, each section's first row carrying
    /// its header.
    fn one_window_suggestions(
        &self,
        grouped: &[GroupedListItem],
        flat: &[SearchResult],
    ) -> (Vec<Row>, HashMap<String, SearchResult>) {
        let frontmost = crate::ui_window::footer_frontmost_app_name();
        let mut head = None;
        let mut rows = self.one_window_setup_rows();
        let mut results: HashMap<String, SearchResult> = rows
            .iter()
            .map(|row| (row.key.clone(), super::ledger_view::own_row_result(row)))
            .collect();
        for item in grouped {
            let index = match item {
                GroupedListItem::SectionHeader(label, _) => {
                    head = Some(label.clone());
                    continue;
                }
                GroupedListItem::Item(index) => *index,
                GroupedListItem::Status(_) => continue,
            };
            let Some(result) = flat.get(index) else {
                continue;
            };
            let key = result
                .stable_selection_key()
                .unwrap_or_else(|| format!("name/{}", result.name()));
            if results.contains_key(&key) {
                continue;
            }
            let mut row = Row::new(key.clone(), result.name()).with_enter_label(
                crate::ui_window::main_window_result_action_label(result, frontmost.as_deref()),
            );
            row.head = head.take();
            rows.push(row);
            results.insert(key, result.clone());
        }
        (rows, results)
    }

    /// The name matches spread across their sources, a row that opens every result when more
    /// matched than fit, then the fallbacks the window offers for the words, best first.
    fn one_window_names(
        &self,
        grouped: &[GroupedListItem],
        flat: &[SearchResult],
        text: &str,
    ) -> (Vec<Row>, HashMap<String, SearchResult>) {
        let frontmost = crate::ui_window::footer_frontmost_app_name();
        let learned = self.input_history.preferred_result_key(text);
        let mut rows = Vec::new();
        let mut names: Vec<(Row, &SearchResult)> = Vec::new();
        let mut fallbacks: Vec<(u8, Row, &SearchResult)> = Vec::new();
        let mut results = HashMap::new();
        if let Some(row) = self
            .personal_font_row(text)
            .or_else(|| self.personal_rule_row(text))
        {
            results.insert(row.key.clone(), super::ledger_view::own_row_result(&row));
            rows.push(row);
        }
        for row in self
            .personal_examples(text)
            .into_iter()
            .chain(self.personal_view_rows(text))
        {
            results.insert(row.key.clone(), super::ledger_view::own_row_result(&row));
            rows.push(row);
        }
        for row in self
            .one_window_host
            .timers
            .rows(text, self.one_window_host.now)
        {
            results.insert(row.key.clone(), super::ledger_view::own_row_result(&row));
            rows.push(row);
        }
        if let Some(display) = sk_one_window::display::Display::request(text) {
            let row = display.row();
            results.insert(row.key.clone(), super::ledger_view::own_row_result(&row));
            rows.push(row);
        }
        let named_helper = match text.trim().to_ascii_lowercase().as_str() {
            "speak" | "read aloud" | "text to speech" | "speak text" => Some(
                Row::new(
                    "quick-tool:speech-reference",
                    "Read text aloud · say() SDK command",
                )
                .with_sub(
                    "See the local macOS text-to-speech command and its arguments; no audio plays",
                )
                .with_enter_label("See command"),
            ),
            "days until" => Some(
                Row::new("quick-tool:date-entry", "Count days until a date")
                    .with_sub("Choose a date, or type days until YYYY-MM-DD")
                    .with_enter_label("Choose date"),
            ),
            _ => None,
        };
        if let Some(row) = named_helper {
            results.insert(row.key.clone(), super::ledger_view::own_row_result(&row));
            rows.push(row);
        }
        for row in local_tool_rows(text) {
            results.insert(row.key.clone(), super::ledger_view::own_row_result(&row));
            rows.push(row);
        }
        if sk_one_window::quick_lines::wants_compare(text) {
            if let Some((s, c)) = self.one_window.comparison_pair() {
                let row = Row::new(
                    format!("quick-tool:compare/{}/{}", s.id, c.id),
                    "Compare selected and copied text",
                )
                .with_sub("Show the first differing line locally; neither text is changed")
                .with_enter_label("Compare text");
                results.insert(row.key.clone(), super::ledger_view::own_row_result(&row));
                rows.push(row);
            }
        }
        if let Some(dice) = sk_one_window::dice::Dice::request(text) {
            let row = dice.row();
            results.insert(row.key.clone(), super::ledger_view::own_row_result(&row));
            rows.push(row);
        }
        if let Some(draw) = sk_one_window::quick_tools::NumberDraw::request(text) {
            let row = draw.row();
            results.insert(row.key.clone(), super::ledger_view::own_row_result(&row));
            rows.push(row);
        }
        if let Some(row) = sk_one_window::quick_tools::coin_row(text) {
            results.insert(row.key.clone(), super::ledger_view::own_row_result(&row));
            rows.push(row);
        }
        if let Some((row, result)) = self.one_window_capture_row(text) {
            results.insert(row.key.clone(), result);
            rows.push(row);
        }
        let exact_alias = self.find_alias_match(text.trim());
        let mut keys: std::collections::HashSet<String> = results.keys().cloned().collect();
        for item in grouped {
            let GroupedListItem::Item(index) = item else {
                continue;
            };
            let Some(result) = flat.get(*index) else {
                continue;
            };
            let offered = offered_fallback(result);
            if offered.is_none() && matches!(result, SearchResult::Fallback(_)) {
                continue;
            }
            let key = match &offered {
                Some((prefix, _)) => format!("{prefix}:{text}"),
                None => result
                    .stable_selection_key()
                    .unwrap_or_else(|| format!("name/{}", result.name())),
            };
            if !keys.insert(key.clone()) {
                continue;
            }
            let row = Row::new(key, result.name())
                .with_enter_label(crate::ui_window::main_window_result_action_label(
                    result,
                    frontmost.as_deref(),
                ))
                .with_score(name_strength(result));
            match offered {
                Some((_, rank)) => fallbacks.push((rank, row.fallback(), result)),
                None => names.push((
                    Row {
                        exact_alias: exact_alias
                            .as_ref()
                            .is_some_and(|alias| alias.is_target(result)),
                        learned: learned.is_some()
                            && learned == result.history_result_key().as_deref(),
                        ..row
                    },
                    result,
                )),
            }
        }
        let budget = MAX_MATCHES.saturating_sub(rows.len());
        let sources: Vec<&str> = names
            .iter()
            .map(|(_, result)| name_source(result))
            .collect();
        // The row an alias names comes first (A1), then the row learned for these words, then
        // any name typed exactly, whichever source it comes from: a note called "Budget" goes
        // above a command that merely contains the word. Each of those is listed even when
        // spreading rows across sources would leave it to "See All".
        let typed = text.trim().to_lowercase();
        let rank = |at: usize| {
            let (row, result) = &names[at];
            let aliased = row.exact_alias;
            let exact = result.name().trim().to_lowercase() == typed;
            let exact_app = exact && matches!(result, SearchResult::App(_));
            (!aliased, !row.learned, !exact, !exact_app)
        };
        let plain = (true, true, true, true);
        let mut picked = pick_across_sources(&sources, budget);
        let mut must: Vec<usize> = (0..names.len()).filter(|&at| rank(at) != plain).collect();
        must.sort_by_key(|&at| (rank(at), at));
        for at in must {
            if picked.contains(&at) {
                continue;
            }
            let Some(evict) = picked.iter().rposition(|&kept| rank(kept) == plain) else {
                break;
            };
            picked.remove(evict);
            picked.push(at);
        }
        picked.sort_by_key(|&at| (rank(at), at));
        // The reducer makes the final cut after learned rows arrive. Give it the
        // best open tab even when the source spread filled every slot without one.
        let extra_tab = (!picked.iter().any(|&at| names[at].0.is_open_tab()))
            .then(|| names.iter().position(|(row, _)| row.is_open_tab()))
            .flatten();
        for at in picked.iter().copied().chain(extra_tab) {
            let (row, result) = &names[at];
            results.insert(row.key.clone(), (*result).clone());
            rows.push(row.clone());
        }
        // Revalidate already painted names against the full candidate set: not
        // ranking in the new top three is different from being unavailable.
        for (row, result) in &names {
            if self
                .one_window
                .list()
                .names
                .iter()
                .any(|prior| prior.key == row.key)
            {
                results
                    .entry(row.key.clone())
                    .or_insert_with(|| (*result).clone());
            }
        }
        if names.len() > picked.len() {
            rows.push(
                Row::new(
                    format!("{}{text}", sk_one_window::contract::ALL_RESULTS_KEY),
                    "See all results",
                )
                .with_icon("list")
                .with_score(0)
                .with_enter_label("See All"),
            );
        }
        fallbacks.sort_by_key(|(rank, _, _)| *rank);
        for (_, row, result) in fallbacks {
            results.insert(row.key.clone(), result.clone());
            rows.push(row);
        }
        (rows, results)
    }

    fn one_window_layout(
        &self,
        results: &HashMap<String, SearchResult>,
        text: &str,
    ) -> (Vec<GroupedListItem>, Vec<SearchResult>) {
        let list = self.one_window.list();
        let mut grouped = Vec::new();
        let mut flat = Vec::new();
        for item in list.layout() {
            let result = match &item {
                Item::Header(head) => {
                    grouped.push(GroupedListItem::SectionHeader(
                        list.drawn_header(head),
                        None,
                    ));
                    continue;
                }
                Item::Slot(slot) => SearchResult::Intent(self.one_window_jev_match(*slot, text)),
                item => match list.row(item).map(|row| {
                    results
                        .get(&row.key)
                        .cloned()
                        .or_else(|| Self::one_window_action_result(row))
                        .unwrap_or_else(|| super::ledger_view::own_row_result(row))
                }) {
                    Some(result) => result,
                    None => continue,
                },
            };
            grouped.push(GroupedListItem::Item(flat.len()));
            flat.push(result);
        }
        (grouped, flat)
    }

    fn one_window_jev_match(&self, slot: usize, text: &str) -> IntentMatch {
        let list = self.one_window.list();
        let settled = list.jev.settled_for(text);
        let shown = list
            .jev
            .get(slot)
            .and_then(|s| s.row.clone().map(|row| (row, s.stale)));
        let blank = IntentMatch {
            slot,
            request: text.to_string(),
            title: String::new(),
            subtitle: String::new(),
            verb: "Run",
            reading: !settled,
            stale: false,
            plan: None,
            score: 0,
        };
        match shown {
            Some((row, stale)) => {
                let plan = (!stale)
                    .then(|| self.intent_launcher.plan(text, &row.key))
                    .flatten();
                IntentMatch {
                    subtitle: if stale {
                        String::new()
                    } else {
                        super::work::needs_subtitle(&row, self.one_window.work())
                            .or_else(|| plan.as_deref().map(jev_row_subtitle))
                            .or_else(|| row.sub.clone())
                            .unwrap_or_default()
                    },
                    title: list
                        .jev
                        .get(slot)
                        .and_then(|s| s.displayed_title())
                        .unwrap_or_default()
                        .to_owned(),
                    verb: plan.as_deref().map_or("Run", crate::intent::plan_verb),
                    reading: false,
                    stale,
                    plan,
                    ..blank
                }
            }
            None if slot == 0 && !settled => IntentMatch {
                title: words::UNDERSTANDING.to_string(),
                ..blank
            },
            None => blank,
        }
    }

    /// After every publication: the highlight takes the reducer's row, which it kept through
    /// whatever arrived. The list re-anchors by place (Jev's rows keep one key per place), so its
    /// own pick can name a different reading than the one the user was on.
    pub(crate) fn one_window_published(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.current_view, AppView::ScriptList) {
            return;
        }
        if self.one_window_owns_list() {
            self.one_window.published_list();
            self.one_window_show_selection(MainMenuSelectionOrigin::ProviderReconciliation, cx);
        }
        self.one_window_follow_own_selection(cx);
        // Re-anchoring the old first suggestion would scroll the entire new subject panel
        // out of sight, leaving Return bound to an invisible action on first show.
        let page = self
            .has_launcher_tabs()
            .then(|| self.one_window.subject_page())
            .flatten()
            .map(|p| p.id);
        if page != self.one_window_host.published_subject_page
            && page.is_some()
            && self.filter_text.is_empty()
            && self.one_window.list().sel == 0
        {
            self.main_list_state.scroll_to(gpui::ListOffset {
                item_ix: 0,
                offset_in_item: gpui::px(0.),
            });
        }
        self.one_window_host.published_subject_page = page;
    }

    // ------------------------------------------------------------------ Jev

    fn one_window_ask_jev(
        &mut self,
        text: String,
        queue: &mut VecDeque<Event>,
        cx: &mut Context<Self>,
    ) {
        if !self.one_window_owns(&text) || self.one_window.list().jev.is_down_for(&text) {
            return;
        }
        if sk_one_window::font_preference::read(&text).is_some()
            || sk_personal::speech::read(&text).is_some()
            || !sk_personal::speech::examples(&text).is_empty()
            || sk_personal::speech::directed(&text).is_some()
        {
            self.one_window_cancel_jev();
            queue.push_back(Event::Jev {
                rows: Vec::new(),
                text,
            });
            return;
        }
        if let Some(plan) = self
            .intent_tab_browser()
            .and_then(|app| crate::intent::engine::named_tab_plan(&text, app))
        {
            let readings = crate::intent::readings(plan);
            self.one_window_host.jev_pending = None;
            self.intent_launcher
                .show(&text, self.intent_screen_key(), &readings);
            queue.push_back(Event::Jev {
                rows: jev_rows(&readings),
                text,
            });
            return;
        }
        if self.intent_launcher.is_off() {
            queue.push_back(Event::JevDown { text });
            return;
        }
        if self.main_services.is_production()
            && (crate::intent::sensitive_words(&text)
                || self
                    .one_window
                    .list()
                    .names
                    .iter()
                    .any(|r| !r.fallback && r.title.eq_ignore_ascii_case(text.trim())))
        {
            self.one_window_cancel_jev();
            queue.push_back(Event::Jev { rows: vec![], text });
            return;
        }
        if !crate::intent::wants_reading(&text) {
            queue.push_back(Event::Jev {
                rows: sk_one_window::list::stand_in_rows(&text),
                text,
            });
            return;
        }
        let screen = self.intent_screen_key();
        if let Some(readings) = self.intent_launcher.recalled(&text, screen) {
            self.one_window_host.jev_pending = None;
            self.intent_launcher.show(&text, screen, &readings);
            queue.push_back(Event::Jev {
                rows: jev_rows(&readings),
                text,
            });
            return;
        }
        self.one_window_send_jev(text, screen, cx);
    }

    pub(super) fn one_window_send_jev(
        &mut self,
        text: String,
        screen: u64,
        cx: &mut Context<Self>,
    ) {
        self.one_window_host.jev_asked += 1;
        self.one_window_host.jev_timed_out = None;
        let id = self.one_window_host.jev_asked;
        self.one_window_host.jev_pending = Some((id, text.clone()));
        self.ask_jev(id, text, screen, cx);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(JEV_TIMEOUT).await;
            let _ = this.update(cx, |app, cx| app.one_window_jev_timed_out(id, cx));
        })
        .detach();
    }

    pub(super) fn one_window_cancel_jev(&mut self) {
        self.one_window_host.jev_timed_out = None;
        self.one_window_host.jev_pending = None;
    }

    /// Jev answered the request `id` for `text`.
    pub(crate) fn one_window_jev_answered(
        &mut self,
        id: u64,
        text: String,
        screen: u64,
        result: Result<Plan, JevError>,
        cx: &mut Context<Self>,
    ) {
        self.one_window_host.jev_responses = self.one_window_host.jev_responses.saturating_add(1);
        let current = self
            .one_window_host
            .jev_pending
            .as_ref()
            .is_some_and(|(pending, words)| *pending == id && words == &text);
        // Identical words can belong to a later request or a different screen. Neither
        // a successful late answer nor a timeout may replace that newer interpretation.
        if !current {
            return;
        }
        self.one_window_host.jev_pending = None;
        // A late success may improve this list, never execute an abandoned Return.
        if self.one_window_host.jev_timed_out.take() == Some(id)
            && (result.is_err()
                || screen != self.intent_screen_key()
                || !self.one_window_owns_list()
                || self.filter_text != text
                || self.one_window.list().text != text
                || self.one_window.is_away()
                || self.one_window.in_view()
                || self.one_window.list().held.is_some())
        {
            return;
        }
        if screen != self.intent_screen_key() {
            self.one_window_talk_unread(&text, cx);
            self.one_window_handle(Event::JevDown { text }, cx);
            self.one_window_republish("jev_context_changed", cx);
            return;
        }
        let event = match result {
            Ok(plan) => {
                let readings = crate::intent::readings(plan);
                self.intent_launcher.remember(&text, screen, &readings);
                if self.one_window.list().text == text {
                    self.intent_launcher.show(&text, screen, &readings);
                }
                self.one_window_talk_reading(&text, &readings, cx);
                tracing::info!(
                    target: "script_kit::intent",
                    event = "jev_answered",
                    rows = readings.len(),
                    provider_ms = readings.first().map(|r| r.plan.timing.ms),
                    input_tokens = readings.first().map(|r| r.plan.timing.input_tokens),
                );
                Event::Jev {
                    rows: jev_rows(&readings),
                    text,
                }
            }
            Err(error) => {
                self.one_window_talk_unread(&text, cx);
                tracing::info!(target: "script_kit::intent", event = "jev_failed", error = %error);
                self.intent_launcher.failed(&error);
                Event::JevDown { text }
            }
        };
        self.one_window_handle(event, cx);
        self.one_window_republish("jev_answer", cx);
    }

    fn one_window_jev_timed_out(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some((_, text)) = self
            .one_window_host
            .jev_pending
            .as_ref()
            .filter(|(pending, _)| *pending == id)
            .cloned()
        else {
            return;
        };
        // Fall back at the deadline and release any waiting Return, but keep the
        // identity until completion. A slow answer for this *same* screen may
        // still fill the slots. Typing, changing views and retry invalidate it.
        self.one_window_host.jev_timed_out = Some(id);
        tracing::info!(target: "script_kit::intent", event = "jev_timed_out");
        self.one_window_talk_unread(&text, cx);
        self.one_window_handle(Event::JevDown { text }, cx);
        self.one_window_republish("jev_timeout", cx);
    }

    // ------------------------------------------------------------------ running

    /// Runs a row the reducer chose: one of Jev's rows by its plan, anything else as the
    /// launcher row the list shows for it.
    fn one_window_run(&mut self, row: Row, cx: &mut Context<Self>) -> anyhow::Result<()> {
        tracing::info!(target: "script_kit::one_window", event = "run", key = %row.key);
        if let Some(query) = row
            .key
            .strip_prefix(sk_one_window::contract::ALL_RESULTS_KEY)
        {
            return self.one_window_open_all_results(query, cx);
        }
        if row.key.starts_with("personal/author-draft/") {
            let draft = sk_personal::speech::directed(&self.filter_text)
                .filter(|_| {
                    self.personal_rule_row(&self.filter_text)
                        .is_some_and(|r| r.key == row.key)
                })
                .ok_or_else(|| anyhow::anyhow!("The customization request changed"))?
                .to_owned();
            self.one_window_review_with_launcher_author(draft, cx);
            return Ok(());
        }
        if let Some(id) = row.key.strip_prefix("personal/example/") {
            let (_, _, words) = sk_personal::speech::examples(&self.filter_text)
                .iter()
                .find(|(example, _, _)| *example == id)
                .ok_or_else(|| anyhow::anyhow!("This example is no longer selected"))?;
            self.one_window_set_input((*words).into(), cx);
            return Ok(());
        }
        if row.key.starts_with("personal/view/") {
            return self.open_personal_view(&row, cx);
        }
        if let Some(id) = row.key.strip_prefix("quick-display:") {
            let mut display = sk_one_window::display::Display::request(&self.filter_text)
                .filter(|d| d.id() == id)
                .ok_or_else(|| anyhow::anyhow!("display_query_changed"))?;
            display.activate();
            display.deal(super::text_tools::random_word());
            let seed = display.text.clone();
            self.one_window_open_hosted(super::views::HostedView::Display(display), Some(seed), cx);
            return Ok(());
        }
        if self.run_countdown_row(&row.key, cx) {
            return Ok(());
        }
        if row.key == "quick-tool:speech-reference" {
            let entries = crate::mcp_resources::sdk_reference_entries_for_ui();
            let selected = crate::mcp_resources::filter_sdk_reference_entries(&entries, "say")
                .iter()
                .position(|&index| entries[index].name == "say")
                .ok_or_else(|| anyhow::anyhow!("speech_reference_unavailable"))?;
            self.open_builtin_filterable_view(
                AppView::SdkReferenceView {
                    filter: "say".into(),
                    selected_index: selected,
                    entries,
                },
                "Search SDK functions…",
                true,
                cx,
            );
            self.filter_text = "say".into();
            self.pending_filter_sync = true;
            cx.notify();
            return Ok(());
        }
        if self.run_local_tool_row(&row, cx)? {
            return Ok(());
        }
        if row.key == "quick-tool:date-entry" {
            let original = self.filter_text.clone();
            let date = chrono::Local::now().date_naive() + chrono::Days::new(7);
            let words = format!("days until {date}");
            let handle = crate::get_main_window_handle()
                .ok_or_else(|| anyhow::anyhow!("date_entry_window_unavailable"))?;
            let entity = cx.entity();
            cx.defer(move |cx| {
                let _ = handle.update(cx, |_, window, cx| {
                    entity.update(cx, |app, cx| {
                        if matches!(app.current_view, AppView::ScriptList)
                            && app.filter_text == original
                        {
                            let end = words.len();
                            app.set_filter_text_and_cursor_immediate(words, end, window, cx);
                            app.gpui_input_state.update(cx, |s, cx| {
                                s.set_selection_focused("days until ".len(), end, window, cx)
                            });
                        }
                    })
                });
            });
            return Ok(());
        }
        if row.key.starts_with("quick-tool:compare/") {
            anyhow::ensure!(
                sk_one_window::quick_lines::wants_compare(&self.filter_text),
                "comparison_query_changed"
            );
            let (s, c) = self
                .one_window
                .comparison_pair()
                .filter(|(s, c)| row.key == format!("quick-tool:compare/{}/{}", s.id, c.id))
                .ok_or_else(|| anyhow::anyhow!("comparison_subjects_changed"))?;
            self.one_window_open_local_answer(
                "Compare text",
                sk_one_window::quick_lines::first_difference(&s.source.body, &c.source.body),
                "First difference between the two texts",
                sk_one_window::form::Source::Known("selection and approved copy".into()),
                cx,
            );
            return Ok(());
        }
        if row.key.starts_with("quick-dice:") {
            let dice = sk_one_window::dice::Dice::request(&self.filter_text)
                .filter(|d| d.key() == row.key)
                .ok_or_else(|| anyhow::anyhow!("dice_changed"))?;
            self.one_window_open_local_answer(
                "Dice",
                dice.result(super::text_tools::random_word),
                "Each face and its sum",
                sk_one_window::form::Source::Known("dice roll".into()),
                cx,
            );
            return Ok(());
        }
        if row.key.starts_with("quick-tool:random:") {
            let draw = sk_one_window::quick_tools::NumberDraw::request(&self.filter_text)
                .filter(|draw| draw.key() == row.key)
                .ok_or_else(|| anyhow::anyhow!("number_range_changed"))?;
            let n = draw.draw(|| {
                let id = uuid::Uuid::new_v4();
                let bytes = id.as_bytes();
                u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
            });
            let (low, high) = draw.bounds();
            self.one_window_open_local_answer(
                "Random number",
                n.to_string(),
                &format!("Draw from {low} to {high}"),
                sk_one_window::form::Source::Known("number draw".into()),
                cx,
            );
            return Ok(());
        }
        if row.key == sk_one_window::quick_tools::COIN {
            // A UUID v4 payload bit (outside its fixed version/variant bits).
            let side = if uuid::Uuid::new_v4().as_bytes()[0] & 1 == 0 {
                "Heads"
            } else {
                "Tails"
            };
            self.one_window_open_local_answer(
                "Flip a coin",
                side.to_string(),
                "Coin toss",
                sk_one_window::form::Source::Known("coin toss".into()),
                cx,
            );
            return Ok(());
        }
        if super::personal_rules::is_rule_row(&row) {
            return self.run_personal_rule(&row, cx);
        }
        if super::personal_settings::is_font_row(&row) {
            return self.run_personal_font(&row, cx);
        }
        if self.one_window_route_work(&row, cx) {
            return Ok(());
        }
        if self
            .one_window_host
            .names_drawn
            .get(&row.key)
            .and_then(SearchResult::stable_selection_key)
            .is_some_and(|key| self.one_window_host.retired_keys.contains(&key))
        {
            anyhow::bail!("one_window_subject_unavailable");
        }
        self.one_window_host.last_run = Some(row.clone());
        self.one_window_host.finishing = Some(row.clone());
        if let Some(id) = row.key.strip_prefix(super::staging::ACTION_KEY) {
            self.one_window_run_action(id.to_string(), cx);
            return Ok(());
        }
        if let Some(ran) = self.one_window_run_capture(&row, cx) {
            return ran;
        }
        let text = self.one_window.text().to_string();
        if let Some(ran) = self.one_window_run_act(&row, cx) {
            return ran;
        }
        if let Some(ran) = self.one_window_run_ledger_row(&row, cx) {
            return ran;
        }
        if let Some(ran) = self.one_window_run_learns_row(&row, cx) {
            return ran;
        }
        if let Some(ran) = self.run_jev_row(&row.key, &text, cx) {
            return ran.map_err(anyhow::Error::msg);
        }
        if row.key.starts_with("jev:") {
            let screen = self.intent_screen_key();
            self.one_window_send_jev(text, screen, cx);
            self.one_window_notice(
                crate::line_notice::INFO,
                format!("Jev is reading “{}” again · ↵ in a moment", row.title),
                cx,
            );
            anyhow::bail!("intent_plan_missing");
        }
        // The renderer can omit or regroup a row. The reducer's ordinal is not
        // authority to execute the committed occupant of that position.
        let key = self
            .one_window_host
            .names_drawn
            .get(&row.key)
            .and_then(SearchResult::stable_selection_key)
            .unwrap_or_else(|| row.key.clone());
        let grouped_index = self
            .main_menu_committed_rows()
            .iter()
            .find(|projected| projected.stable_key == key && projected.eligibility.activatable)
            .map(|projected| projected.grouped_index)
            .ok_or_else(|| anyhow::anyhow!("one_window_row_not_published"))?;
        if grouped_index != self.selected_index {
            anyhow::ensure!(
                self.select_main_menu_row(grouped_index, MainMenuSelectionOrigin::Keyboard, cx),
                "one_window_selection_stale"
            );
        }
        let observation = self
            .selected_row_dispatch_observation()
            .filter(|seen| seen.stable_key == key)
            .ok_or_else(|| anyhow::anyhow!("one_window_selection_stale"))?;
        self.one_window_remember_rerun(&row);
        self.run_selected_row(Some(observation), cx).map(|_| ())
    }

    /// An app launched from the list: the reducer hides the window and records it.
    pub(crate) fn one_window_app_launched(&mut self, app: &str, cx: &mut Context<Self>) {
        match self.one_window_host.finishing.take() {
            Some(row) if self.one_window_owns(&self.computed_filter_text) => {
                self.one_window_handle(
                    Event::Ran {
                        row,
                        app: Some(app.to_string()),
                    },
                    cx,
                );
            }
            _ => self.close_and_reset_window(cx),
        }
    }

    /// A row finished where it ran and opened nothing.
    pub(crate) fn one_window_ran_here(&mut self, cx: &mut Context<Self>) {
        if let Some(row) = self.one_window_host.finishing.take() {
            self.one_window_handle(Event::Ran { row, app: None }, cx);
        }
    }

    /// What a row opened has finished.
    pub(crate) fn one_window_done(&mut self, cx: &mut Context<Self>) {
        let Some(row) = self.one_window_host.finishing.take() else {
            return;
        };
        self.one_window_handle(
            Event::Done(sk_one_window::Done {
                icon: row.icon.unwrap_or_else(|| "check".to_string()),
                title: row.title,
                ..sk_one_window::Done::default()
            }),
            cx,
        );
    }

    /// The window comes back after it went away for a launch.
    pub(crate) fn one_window_summon(&mut self, cx: &mut Context<Self>) {
        if self.one_window.is_away() {
            self.one_window_handle(Event::Summon, cx);
        }
    }

    /// What the reducer last ran.
    pub(crate) fn one_window_last_run(&self) -> Option<&Row> {
        self.one_window_host.last_run.as_ref()
    }

    /// The reducer's state as `getState` reports it.
    pub(crate) fn one_window_automation_snapshot(&self, cx: &Context<Self>) -> serde_json::Value {
        let list = self.one_window.list();
        let now = self.one_window_peek_now(cx);
        let cursor_voice = self.cursor_voice_state();
        // A staged dialog owns Return and selection, not the reducer list underneath it.
        let stage = self.one_window_view_staged().map(|(_, dialog)| {
            let dialog = dialog.read(cx);
            let rows = crate::components::staged_actions::staged_action_rows(dialog);
            rows.iter().position(|row| row.selected).map(|index| {
                let row = &rows[index];
                (
                    index,
                    sk_one_window::EnterTarget::new(
                        format!("action:{}", row.id),
                        row.title.clone(),
                    ),
                )
            })
        });
        let (selected, enter, armed) = match stage {
            Some(Some((index, target))) => (Some(index), Some(target), false),
            Some(None) => (None, None, false),
            None => (
                Some(list.sel),
                Some(self.one_window_visible_enter()),
                self.one_window_enter_arming(),
            ),
        };
        let marks = {
            let input = self.gpui_input_state.read(cx);
            let value = input.value();
            input
                .mark_ranges()
                .iter()
                .zip(input.mark_range_roles())
                .map(|((range, _), word)| {
                    serde_json::json!({
                        "word": word,
                        "range": [range.start, range.end],
                        "text": value.get(range.clone()),
                    })
                })
                .collect::<Vec<_>>()
        };
        serde_json::json!({
            "owned": self.one_window_owns_list(),
            "text": self.one_window.text(),
            "cursorDictation":cursor_voice,
            "localDisplay": match self.one_window_hosted_view() {
                Some(super::views::HostedView::Display(d))=>Some(serde_json::json!({"kind":d.id(),"length":d.text.chars().count(),"hex":if d.kind==sk_one_window::display::Kind::Color{d.value()}else{None},"qrModules":d.qr().map(|g|g.size),"bpm":d.bpm(),"beat":d.beat.map(|b|b.number),"palette":d.palette().map(|colors|colors.map(|rgb|format!("#{rgb:06X}"))),"stopwatch":d.watch.map(|w|serde_json::json!({"elapsedMs":w.shown_ms,"running":w.running,"shown":sk_one_window::play::clock(w.shown_ms)})),"hangman":d.game.as_ref().map(|g|serde_json::json!({"board":g.board(),"letters":g.letters(),"misses":g.misses,"over":g.over(),"status":g.status()})),"tree":d.tree().map(|t|t.edges().into_iter().map(|(p,c)|serde_json::json!([p,c])).collect::<Vec<_>>()),"guessField":(d.kind==sk_one_window::display::Kind::Hangman).then(||d.text.clone())})),_=>None,
            },
            "countdown": self.one_window_host.timers.active().map(|t| serde_json::json!({
                "id": t.id, "durationSeconds": t.seconds, "remainingMs": t.due.saturating_sub(now),
            })),
            "marks": marks,
            "inputWords": self.gpui_input_state.read(cx).value().to_string(),
            "context": self.one_window.context(),
            "chipAt": self.one_window.chip_at(),
            "agentOwns": self.one_window.agent_owns(),
            "subjectTabs": if self.has_launcher_tabs() && !self.cursor_dictation_pending() { self.subject_tab_elements() } else { self.view_tab_items(cx).iter().enumerate().map(|(i,t)|t.element(i)).collect() },
            "chatStagedPartCount": self.one_window.chat().map(|chat| chat.with.len()),
            "ownedChatDelivery": self.owned_chat_delivery(),
            "personalization": self.personal_observation(),
            "personalList": match self.one_window_hosted_view() {
                Some(super::views::HostedView::Personal(list)) => Some(list.observation()),
                _ => None,
            },
            "header": self.one_window_drawn_header(),
            "enter": enter,
            "enterArmed": armed,
            "selected": selected,
            "jevRows": (0..list.jev.len())
                .filter_map(|i| list.jev.get(i))
                .map(|slot| serde_json::json!({
                    "key": slot.row.as_ref().map(|row| row.key.as_str()),
                    "title": slot.displayed_title(),
                    "stale": slot.stale,
                }))
                .collect::<Vec<_>>(),
            "jevSettled": list.jev.settled_for(&list.text),
            "jevRequestCount": self.one_window_host.jev_asked,
            "jevResponseCount": self.one_window_host.jev_responses,
            "heightPx": self.one_window_fixed_height(),
            "nowMs": now,
            "view": self.one_window.views().top().map(|top| top.name.as_str()),
            "crumb": self.one_window.views().crumb(),
            "strip": super::work_view::strip_snapshot(self),
            "lastRun": self.one_window_last_run().map(|row| serde_json::json!({
                "key": row.key,
                "title": row.title,
            })),
            "placeholder": self.gpui_input_state.read(cx).presentation().placeholder().to_string(),
            "line": self.observable_prompt_header().line,
            "recent": self.one_window.recent_line(now),
            // Distinguish a new response from the same words left on screen.
            "noticeRevision": self.one_window_host.ledger.said,
            "staged": self.one_window.staged().map(|staged| staged.subject.title.as_str()),
        })
    }

    /// What the ↵ button says now.
    fn one_window_name_is_retired(&self) -> bool {
        if !self.one_window_owns_list() || self.one_window.in_view() {
            return false;
        }
        let list = self.one_window.list();
        list.current()
            .and_then(|i| list.row(&i))
            .and_then(|r| self.one_window_host.names_drawn.get(&r.key))
            .and_then(SearchResult::stable_selection_key)
            .is_some_and(|key| self.one_window_host.retired_keys.contains(&key))
    }

    fn one_window_visible_enter(&self) -> sk_one_window::EnterTarget {
        if self.one_window_name_is_retired()
            || (self.one_window_owns_list()
                && !self.one_window_view_covers_list()
                && self.main_menu_selection_cause() == "anchor_removed"
                && self.painted_main_menu_selected_subject().is_none())
        {
            sk_one_window::EnterTarget::new("unavailable", "No longer available")
        } else {
            self.one_window.enter_target(self.one_window_host.now)
        }
    }

    pub(crate) fn one_window_enter_block_reason(&self) -> Option<&'static str> {
        self.one_window_visible_enter().block_reason()
    }

    pub(crate) fn one_window_enter_label(&self) -> String {
        self.one_window_visible_enter().label
    }

    /// Enter pressed now would be ignored; the ↵ button shows its arming fill.
    pub(crate) fn one_window_enter_arming(&self) -> bool {
        self.one_window.enter_armed_left(self.one_window_host.now) > 0
    }
}

/// What the line says when a row didn't run and nothing along the way said why.
fn run_failure_words(title: &str, error: &anyhow::Error) -> String {
    let why = match error.to_string().as_str() {
        "intent_app_missing" => "the app isn't installed",
        "intent_builtin_missing" | "intent_script_missing" | "intent_scriptlet_missing" => {
            "that command is gone"
        }
        "intent_step_not_combinable" => "Jev's plan mixes steps that can't run together",
        "intent_plan_has_no_launcher_line" => "Jev's plan has nothing to type",
        "intent_brain_write_failed" => "today's note couldn't be written",
        "intent_clipboard_empty" => "the clipboard is empty",
        "intent_scripts_dir_unavailable"
        | "intent_script_name_taken"
        | "intent_script_write_failed" => "the script couldn't be saved",
        _ => return format!("Couldn't run “{title}”"),
    };
    format!("Couldn't run “{title}”: {why}")
}

/// What one of Jev's rows says under its title.
fn jev_row_subtitle(plan: &Plan) -> String {
    if let Some(why) = crate::intent::launcher::unavailable(plan) {
        format!("Can't do this yet · needs {why}")
    } else if plan.ready {
        crate::intent::plan_subtitle(plan)
    } else {
        match plan.missing.as_deref() {
            Some(missing) => format!("Needs {missing}"),
            None => "Needs more to go on".to_string(),
        }
    }
}

/// Spelling, the screen magnifier and reading voices, offered by the words that name them.
fn local_tool_rows(text: &str) -> Vec<Row> {
    let lower = text.trim().to_lowercase();
    let mut rows = Vec::new();
    if super::local_tools::MAGNIFIER_WORDS.contains(&lower.as_str()) {
        rows.push(
            Row::new("quick-tool:screen-zoom", "Screen magnifier · zoom lens")
                .with_sub("Enlarge part of the screen with macOS Zoom; Option-Command-8 turns it on and off")
                .with_icon("zoom-in")
                .with_enter_label("Open Zoom settings"),
        );
    }
    let spell = super::local_tools::spell_words(text);
    if let Some(words) = spell {
        rows.push(
            Row::new(
                format!("quick-tool:spell:{words}"),
                format!("Check the spelling of “{words}”"),
            )
            .with_sub("Suggestions from the macOS dictionary; nothing is changed or sent")
            .with_icon("spell-check")
            .with_enter_label("Check spelling"),
        );
    } else if super::local_tools::SPELL_WORDS.contains(&lower.as_str()) {
        rows.push(
            Row::new("quick-tool:spell-entry", "Check spelling")
                .with_sub("Type spell, then the words, or select text first")
                .with_icon("spell-check")
                .with_enter_label("Type words"),
        );
    }
    if let Some(filter) = super::local_tools::voice_request(text) {
        let saved = super::local_tools::saved_voice();
        if filter.is_empty() {
            let n = super::local_tools::voices().len();
            rows.push(
                Row::new("quick-tool:voice-entry", "Choose a reading voice")
                    .with_sub(match &saved {
                        Some(v) => format!("Now {v} · {n} voices installed; nothing plays"),
                        None => {
                            format!("{n} voices installed for reading text aloud; nothing plays")
                        }
                    })
                    .with_icon("audio-lines")
                    .with_enter_label("Choose voice"),
            );
        }
        for v in super::local_tools::matching_voices(&filter)
            .into_iter()
            .take(if filter.is_empty() { 3 } else { 6 })
        {
            let current = saved.as_deref() == Some(v.name.as_str());
            rows.push(
                Row::new(
                    format!("quick-tool:voice:{}", v.name),
                    format!("Read with {} · {}", v.name, v.language()),
                )
                .with_sub(if current {
                    "Your reading voice"
                } else {
                    "Use this voice when text is read aloud; nothing plays now"
                })
                .with_icon("audio-lines")
                .with_enter_label(if current { "Keep voice" } else { "Use voice" }),
            );
        }
    }
    rows
}

impl ScriptListApp {
    /// Runs a spelling, magnifier or reading-voice row. `Ok(false)` when the row is another kind.
    fn run_local_tool_row(&mut self, row: &Row, cx: &mut Context<Self>) -> anyhow::Result<bool> {
        if row.key == "quick-tool:screen-zoom" {
            super::local_tools::open_zoom_settings()?;
            self.one_window_notice(
                crate::line_notice::INFO,
                "Opened Zoom settings; turn on the zoom lens there",
                cx,
            );
            return Ok(true);
        }
        if let Some(words) = row.key.strip_prefix("quick-tool:spell:") {
            self.one_window_open_local_answer(
                "Spelling",
                super::local_tools::spelling_report(words),
                "Checked with the macOS dictionary; nothing was changed",
                sk_one_window::form::Source::YourWords,
                cx,
            );
            return Ok(true);
        }
        if row.key == "quick-tool:spell-entry" {
            self.one_window_set_input("spell ".into(), cx);
            return Ok(true);
        }
        if row.key == "quick-tool:voice-entry" {
            self.one_window_set_input("voice ".into(), cx);
            return Ok(true);
        }
        if let Some(name) = row.key.strip_prefix("quick-tool:voice:") {
            anyhow::ensure!(
                super::local_tools::voices().iter().any(|v| v.name == name),
                "That voice is no longer installed"
            );
            super::local_tools::save_voice(name)
                .map_err(|e| anyhow::anyhow!("Couldn't save the reading voice: {e}"))?;
            self.one_window_notice(
                crate::line_notice::INFO,
                format!("Text is now read aloud with {name}"),
                cx,
            );
            return Ok(true);
        }
        Ok(false)
    }
}
