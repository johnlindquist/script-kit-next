//! What typing does to the words, the list and Jev's debounce.

use super::*;

impl OneWindow {
    pub(super) fn on_text(&mut self, now: Ms, text: String, typed: bool, fx: &mut Vec<Effect>) {
        if self.text != text {
            self.changed_subject_words(text.trim().is_empty());
        }
        if typed && self.talk.is_some() {
            return self.talk_heard(now, text, fx);
        }
        if typed {
            if let Some(top) = self.views.top() {
                if top.takes_input {
                    self.text = text;
                    self.work_text(now, fx);
                    return;
                }
                self.views.home();
                self.guard.forget_view();
            }
        }
        if !typed && self.list.text == text {
            self.text = text;
            self.refresh_rows();
            return;
        }
        self.text = text;
        self.chose = false;
        self.published_names = None;
        self.chip_at = None;
        if self.text.trim().is_empty() {
            self.agent_owns = false;
        }
        self.host_names.clear();
        self.list.names.clear();
        self.list.on_text(&self.text);
        self.list.steady.on_text(now, &self.text, typed);
        self.refresh_rows();
        self.jev_due =
            (!self.text.trim().is_empty()).then(|| (now + JEV_DEBOUNCE_MS, self.text.clone()));
        let _ = fx;
    }

    /// Sets the input's words the way the window does after a view closes: the list follows, but
    /// it isn't typing.
    pub(super) fn set_input(&mut self, now: Ms, text: String, fx: &mut Vec<Effect>) {
        fx.push(Effect::SetInput(text.clone()));
        self.on_text(now, text, false, fx);
    }

    pub(super) fn refresh_rows(&mut self) {
        let empty = self.text.trim().is_empty();
        self.list.owned = self.agent_owns && !empty;
        if self.list.owned {
            self.list.pinned = vec![crate::strip::owner_row(&self.text)];
            self.list.names.clear();
            self.list.move_sel(0);
            return;
        }
        let mut pins = self.host_pinned.clone();
        if let Some(staged) = &self.staged {
            if empty {
                pins.extend(staged.pinned());
            }
        }
        if empty && pins.is_empty() && self.staged.is_none() {
            // What still needs setting up leads, above the subject tabs' panel.
            let (setup, rest): (Vec<Row>, Vec<Row>) = self
                .suggested
                .iter()
                .cloned()
                .partition(|r| crate::setup::is_setup(&r.key));
            pins = setup;
            pins.extend(self.subject_page().map(|p| p.rows()).unwrap_or_default());
            pins.extend(self.personal_rules().home_mode.suggestions(&rest));
        }
        self.list.pinned = pins;

        // With something staged, what you said before comes first, then what can be done to it,
        // then anything else the words name. Jev's readings keep their own places.
        let (fallbacks, real): (Vec<Row>, Vec<Row>) =
            self.host_names.iter().cloned().partition(|r| r.fallback);
        let (all, mut real): (Vec<Row>, Vec<Row>) = real
            .into_iter()
            .partition(|r| r.key.starts_with(crate::contract::ALL_RESULTS_KEY));
        let words_page = self.page_for_words();
        let mut names: Vec<Row> = words_page
            .as_ref()
            .and_then(|p| p.reading(&self.text))
            .into_iter()
            .collect();
        if let Some(staged) = &self.staged {
            let (learned, rest): (Vec<Row>, Vec<Row>) = real.into_iter().partition(|r| r.learned);
            names.extend(learned);
            real = rest;
            for r in staged.matches(&self.text) {
                if !names.iter().any(|n| n.title.eq_ignore_ascii_case(&r.title)) {
                    names.push(r);
                }
            }
        }
        // Two host targets can share a display name (app, script, open tab). Only
        // the same action key is a duplicate; Enter must be able to reach both.
        for r in real {
            if !names.iter().any(|n| n.key == r.key) {
                names.push(r);
            }
        }
        // A question with selected or copied text in view can be asked about it, but never
        // takes the lead from what the words name.
        if self.staged.is_none() && self.published_names.is_some() {
            if let Some(row) = words_page.as_ref().and_then(|p| p.question(&self.text)) {
                names.insert(names.len().min(1), row);
            }
        }
        // A matching open tab is directly selectable in ordinary searches, not
        // just behind See All. Keep the leading action and an existing highlight.
        if !empty && self.staged.is_none() {
            if let Some(tab) = names
                .iter()
                .position(Row::is_open_tab)
                .filter(|&i| i >= MAX_MATCHES)
            {
                let focused = self.list.focused().map(|r| &r.key);
                if let Some(slot) = (1..MAX_MATCHES)
                    .rev()
                    .find(|&i| Some(&names[i].key) != focused)
                {
                    names.swap(slot, tab);
                }
            }
        }
        // New words start with fresh ranks. Once names have been shown, preserve the
        // actual shortlist, not just its highlight: the user may already be aiming at
        // a different row. A newly discovered open tab follows the same rule as a file.
        let old_names =
            self.list.names.iter().take_while(|r| {
                !r.fallback && !r.key.starts_with(crate::contract::ALL_RESULTS_KEY)
            });
        if self.published_names == Some(true) && !empty && self.staged.is_none() {
            let mut ordered: Vec<Row> = old_names.take(MAX_MATCHES).cloned().collect();
            for candidate in names {
                if !ordered.iter().any(|r| r.key == candidate.key) {
                    ordered.push(candidate);
                }
            }
            names = ordered;
        }
        let overflow = names.len() > MAX_MATCHES;
        names.truncate(MAX_MATCHES);
        let down = self.list.jev.is_down_for(&self.text);
        let offered = fallbacks
            .into_iter()
            // Suppress duplicate AI fallbacks when assembling a new list, not
            // after a real row was committed. Going offline does not revoke a
            // still-available browser fallback or move everything after it.
            .filter(|r| {
                !down || !r.key.starts_with("fallback-ai:") || self.list.name_was_committed(&r.key)
            });
        if names.is_empty() {
            if !empty {
                names = offered.collect();
            }
        } else if self.staged.is_none() {
            // Every result stays one row away, and the words can still go elsewhere: the rest of
            // the search under the names (never owning ↵), then the fallbacks after Jev's rows.
            let previous_more = self
                .list
                .names
                .iter()
                .find(|r| r.key.starts_with(crate::contract::ALL_RESULTS_KEY));
            let more = all
                .into_iter()
                .next()
                .or_else(|| previous_more.cloned())
                .or_else(|| {
                    overflow.then(|| {
                        Row::new(
                            format!(
                                "{}{text}",
                                crate::contract::ALL_RESULTS_KEY,
                                text = self.text
                            ),
                            "See all results",
                        )
                        .with_icon("list")
                        .with_enter_label("See All")
                    })
                });
            names.extend(more.map(|r| Row { score: 0, ..r }));
            let mut offered: Vec<Row> = offered.take(MAX_FALLBACKS_WITH_MATCHES).collect();
            if let Some(first) = offered.first_mut() {
                first.head = Some(words::use_with(&self.text));
            }
            names.extend(offered);
        }
        self.list.names = names;
        self.list.move_sel(0);
    }
}
