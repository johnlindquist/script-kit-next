//! The launcher's subjects. A tab selects a target, not a new text field or a staged chip.
//! Row keys carry the observation's identity: a late selection cannot retarget a painted action.
use super::*;
use std::sync::Arc;

pub const COPY_FRESH_MS: Ms = 120_000;

#[derive(Clone, Debug, PartialEq)]
pub struct TabSource {
    pub subject: Subject,
    /// The complete selection/copy. Never used as a row key, log field or tab label.
    pub body: Arc<str>,
    pub label: String,
    pub icon: String,
    pub rows: Vec<Row>,
    pub age_ms: Ms,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TabsEvent {
    /// A new opening; passive inputs are snapshots, not a read of the system clipboard.
    Open {
        window: Option<TabSource>,
        copy: Option<Box<TabSource>>,
    },
    Observe(TabSource),
    /// One validated settings snapshot. Never changes the identity of a subject observation.
    Personal(crate::personal::LauncherRules),
    /// Explicit paste can reach a copy even when not offered passively.
    Paste(TabSource),
    Pick(String),
    /// Keep a text subject as its own tab across later openings, until let go.
    Keep(TabSource),
    /// Let go of the kept subject.
    Unkeep,
}

#[derive(Clone, Debug)]
pub struct SubjectPage {
    pub id: String,
    pub source: Arc<TabSource>,
    observed: Ms,
    first: Option<&'static str>,
}
impl SubjectPage {
    /// A view supplies a subject that it actually owns (e.g. a note id, script
    /// location or attachment). It isn't a fresh paste or an AX observation.
    pub fn for_view(id: String, source: TabSource, now: Ms) -> Self {
        Self {
            id,
            source: Arc::new(source),
            observed: now,
            first: None,
        }
    }
    pub fn age(&self, now: Ms) -> Ms {
        self.source
            .age_ms
            .saturating_add(now.saturating_sub(self.observed))
    }
    pub fn age_label(&self, now: Ms) -> String {
        let s = self.age(now) / 1000;
        match s {
            0..=59 => format!("{s}s"),
            60..=3599 => format!("{}m", s / 60),
            3600..=86399 => format!("{}h", s / 3600),
            _ => format!("{}d", s / 86400),
        }
    }
    /// The words asked of the subject: a local rule, so no selected or copied text goes into a
    /// classifier request. An instruction leads with a verb that works on text and either names
    /// the subject ("translate this") or, for selected or copied text, leaves its object out
    /// ("translate to French", "summarize"). Searches that name their own object ("translate
    /// hello to French") keep their normal matches.
    pub fn reading(&self, text: &str) -> Option<Row> {
        const VERBS: &[&str] = &[
            "explain",
            "summarize",
            "summarise",
            "rewrite",
            "translate",
            "ask",
            "fix",
            "proofread",
            "shorten",
            "simplify",
            "improve",
            "reword",
            "rephrase",
            "correct",
            "polish",
            "condense",
            "expand",
            "define",
            "reply",
            "respond",
            "answer",
            "edit",
        ];
        const NAMES_IT: &[&str] = &[
            "this",
            "it",
            "that",
            "these",
            "them",
            "selection",
            "selected",
            "clipboard",
            "copied",
        ];
        const LEAVES_IT_OUT: &[&str] = &[
            "to", "into", "in", "as", "for", "like", "from", "with", "so", "and", "please",
            "briefly",
        ];
        let words: Vec<_> = text
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_ascii_lowercase)
            .skip_while(|w| w == "please")
            .collect();
        let text_subject = matches!(
            self.source.subject.kind,
            SubjectKind::Selection | SubjectKind::Clipboard
        );
        let phrase = words.join(" ");
        if let Some(tool) = crate::quick_text::Tool::request(&phrase).filter(|_| text_subject) {
            return Some(
                Row::new(
                    format!("subject/{}/{}", self.id, tool.key()),
                    format!("{} · {}", tool.title(), self.source.label),
                )
                .with_sub(tool.detail())
                .with_icon("type")
                .with_enter_label("Preview result"),
            );
        }
        if let Some(action) =
            crate::quick_lines::LineAction::request(&phrase).filter(|_| text_subject)
        {
            return Some(
                Row::new(
                    format!("subject/{}/{}", self.id, action.key()),
                    format!("{} · {}", action.title(), self.source.label),
                )
                .with_sub(action.hint())
                .with_icon("text")
                .with_enter_label("Preview lines"),
            );
        }
        if text_subject
            && matches!(
                phrase.as_str(),
                "title case" | "title case this" | "make this title case" | "convert to title case"
            )
        {
            return Some(
                Row::new(
                    format!("subject/{}/title-case", self.id),
                    format!("Title case · {}", self.source.label),
                )
                .with_sub("Capitalize each word locally; the original text stays unchanged")
                .with_icon("type")
                .with_enter_label("Preview title case"),
            );
        }
        if text_subject
            && matches!(
                phrase.as_str(),
                "word count" | "count words" | "count these words" | "how many words"
            )
        {
            return Some(
                Row::new(
                    format!("subject/{}/word-count", self.id),
                    format!("Word count · {}", self.source.label),
                )
                .with_sub(crate::quick_tools::word_count_label(&self.source.body))
                .with_icon("type")
                .with_enter_label("Show word count"),
            );
        }
        let verb = words.first()?.as_str();
        let object = words.get(1).map(String::as_str);
        let names_it = words.iter().any(|w| NAMES_IT.contains(&w.as_str()));
        // General verbs aren't text actions by themselves (e.g. "Make Coffee").
        // Only use them when their direct object points at the current subject.
        let transforms_it =
            matches!(verb, "make" | "turn") && object.is_some_and(|word| NAMES_IT.contains(&word));
        if !transforms_it && !VERBS.contains(&verb) {
            return None;
        }
        let leaves_it_out = words
            .get(1)
            .is_none_or(|next| LEAVES_IT_OUT.contains(&next.as_str()));
        let edits_text = verb == "fix"
            && match &words[1..] {
                [what] => matches!(what.as_str(), "grammar" | "spelling" | "punctuation"),
                [the, what] if the == "the" => {
                    matches!(what.as_str(), "grammar" | "spelling" | "punctuation")
                }
                _ => false,
            };
        if !names_it && !(text_subject && (leaves_it_out || edits_text)) {
            return None;
        }
        Some(
            Row::new(
                format!("subject/{}/ask-words", self.id),
                format!("{} · {}", text.trim(), self.source.label),
            )
            .with_sub("Ask the model with this subject")
            .with_icon("sparkles")
            .with_enter_label("Ask the model"),
        )
    }
    /// A question typed with selected or copied text in view ("Which season", "who wrote
    /// this?") offers to ask it about that text, shown with the text it would carry. It never
    /// leads: the typed words keep their own matches first.
    pub fn question(&self, text: &str) -> Option<Row> {
        const ASKS: &[&str] = &[
            "which", "what", "whats", "who", "whose", "when", "where", "why", "how", "is", "are",
            "does", "do", "did", "can", "could", "should", "would", "will", "was", "were",
        ];
        if !matches!(
            self.source.subject.kind,
            SubjectKind::Selection | SubjectKind::Clipboard
        ) || self.reading(text).is_some()
        {
            return None;
        }
        let trimmed = text.trim();
        let mut words = trimmed
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty());
        let first = words.next()?.to_ascii_lowercase();
        let more = words.next().is_some();
        if !(ASKS.contains(&first.as_str()) && more || trimmed.ends_with('?') && more) {
            return None;
        }
        Some(
            Row::new(
                format!("subject/{}/ask-question", self.id),
                format!("{trimmed} · about “{}”", self.panel_title()),
            )
            .with_sub(format!(
                "Ask the model about the {}",
                self.source.label.to_lowercase()
            ))
            .with_icon("sparkles")
            .with_enter_label("Ask the model"),
        )
    }
    /// A multiline source lives in its original body; the fixed-height panel has one header line.
    pub fn panel_title(&self) -> String {
        let title = &self.source.subject.title;
        if title.contains(['\r', '\n']) {
            let first = title
                .lines()
                .map(str::trim)
                .find(|s| !s.is_empty())
                .unwrap_or("Text");
            format!("{first} …")
        } else {
            title.clone()
        }
    }
    pub fn rows(&self) -> Vec<Row> {
        let mut rows = self.source.rows.clone();
        if let Some(at) = self
            .first
            .and_then(|key| rows.iter().position(|r| r.key == key))
        {
            rows[..=at].rotate_right(1);
        }
        for (i, row) in rows.iter_mut().enumerate() {
            row.key = format!("subject/{}/{}", self.id, row.key);
            row.head = (i == 0).then(|| self.panel_title());
        }
        rows
    }
}
#[derive(Clone, Debug, Default)]
pub(super) struct Tabs {
    /// Paint order is not a deliberate pick or extra clipboard permission.
    displayed: Vec<SubjectPage>,
    personal: crate::personal::LauncherRules,
    pub enabled: bool,
    serial: u64,
    live: Vec<SubjectPage>,
    pick: Option<String>,
    history: Option<u64>,
    attached: Option<SubjectPage>,
    seen: Vec<String>,
    previous: Vec<SubjectPage>,
    ignored_copy: Option<String>,
    /// The typed words go without the subject (Shift-Tab while typing). Cleared with the words.
    left_out: bool,
    /// A text subject the user chose to keep; it stays a tab across later openings.
    kept: Option<SubjectPage>,
}
impl Tabs {
    fn retain_displayed(&self, mut live: Vec<SubjectPage>, now: Ms) -> Vec<SubjectPage> {
        let mut ordered = Vec::with_capacity(live.len());
        let kept = self.kept.as_ref().map(|k| k.id.as_str());
        for shown in self
            .displayed
            .iter()
            .filter(|p| Some(p.id.as_str()) != kept)
        {
            let kind = shown.source.subject.kind;
            if let Some(i) = live.iter().position(|p| p.source.subject.kind == kind) {
                let current = live.remove(i);
                let still_approved = kind != SubjectKind::Clipboard
                    || ((shown.age(now) < COPY_FRESH_MS || self.pick.as_ref() == Some(&shown.id))
                        && self.ignored_copy.as_ref() != Some(&shown.id));
                ordered.push(if still_approved {
                    shown.clone()
                } else {
                    current
                });
            }
        }
        ordered.extend(live);
        ordered
    }
    fn put(&mut self, now: Ms, s: TabSource) -> String {
        let kind = s.subject.kind;
        if let Some(page) = self.live.iter().find(|p| {
            p.source.subject == s.subject
                && p.source.body == s.body
                && (kind != SubjectKind::Clipboard || p.age(now).abs_diff(s.age_ms) < 1000)
        }) {
            return page.id.clone();
        }
        self.live.retain(|p| p.source.subject.kind != kind);
        if let Some(i) = self.previous.iter().position(|p| {
            p.source.subject == s.subject
                && p.source.body == s.body
                && (kind != SubjectKind::Clipboard || p.age(now).abs_diff(s.age_ms) < 1000)
        }) {
            let p = self.previous.remove(i);
            let id = p.id.clone();
            self.live.push(p);
            return id;
        }
        self.serial += 1;
        let id = format!(
            "{}-{}",
            match kind {
                SubjectKind::Window | SubjectKind::Thing => "window",
                SubjectKind::Selection => "selection",
                _ => "copy",
            },
            self.serial
        );
        self.live.push(SubjectPage {
            id: id.clone(),
            observed: now,
            first: None,
            source: Arc::new(s),
        });
        id
    }
}
impl OneWindow {
    pub fn personal_rules(&self) -> crate::personal::LauncherRules {
        self.tabs.personal
    }
    pub fn tabs_enabled(&self) -> bool {
        self.tabs.enabled
    }
    pub fn tabs_visible(&self) -> bool {
        self.tabs.enabled
            && self.tabs.personal.home_mode == crate::personal::HomeMode::Standard
            && !self.in_view()
            && self.staged.is_none()
            && !self.away
    }
    /// The same approved show-time snapshots, including expiry and deduplication. A view
    /// never queries the pasteboard or Accessibility just to present its context tabs.
    pub fn carried_subjects(&self) -> Vec<SubjectPage> {
        if !self.tabs.enabled || self.away {
            return Vec::new();
        }
        let selection = self
            .tabs
            .live
            .iter()
            .find(|p| p.source.subject.kind == SubjectKind::Selection);
        let mut pages: Vec<_> = self
            .tabs
            .live
            .iter()
            .filter(|p| {
                p.source.subject.kind != SubjectKind::Clipboard
                    || ((p.age(self.now) < COPY_FRESH_MS
                        && self.tabs.ignored_copy.as_ref() != Some(&p.id)
                        || self.tabs.pick.as_ref() == Some(&p.id))
                        && !selection.is_some_and(|s| s.source.body == p.source.body))
            })
            .cloned()
            .collect();
        if let Some(kept) = self.tabs.kept.as_ref().filter(|k| {
            !pages.iter().any(|p| {
                p.source.subject.kind == k.source.subject.kind && p.source.body == k.source.body
            })
        }) {
            pages.push(kept.clone());
        }
        for page in &mut pages {
            page.first = self.tabs.personal.first(page.source.subject.kind);
        }
        pages.sort_by_key(|p| {
            (
                p.age(self.now),
                match p.source.subject.kind {
                    SubjectKind::Selection => 0,
                    SubjectKind::Clipboard => 1,
                    _ => 2,
                },
            )
        });
        self.tabs.retain_displayed(pages, self.now)
    }
    /// Called by the header renderer, not by intermediate data publications in
    /// the show turn. The first actual strip still gets newest-first ordering.
    pub fn displayed_home_tabs(&mut self) {
        if self.tabs_visible() && self.text.is_empty() {
            self.tabs.displayed = self.carried_subjects();
        }
    }
    pub(super) fn changed_subject_words(&mut self, now_empty: bool) {
        self.tabs.displayed.clear();
        if now_empty {
            self.tabs.left_out = false;
        }
    }
    /// The typed words go on without the subject (Shift-Tab while typing).
    pub fn subject_left_out(&self) -> bool {
        self.tabs.left_out && !self.text.trim().is_empty()
    }
    /// The subject page the typed words may use: none once the user left it out.
    pub(super) fn page_for_words(&self) -> Option<SubjectPage> {
        if self.subject_left_out() {
            return None;
        }
        self.page_for_action()
    }
    /// The kept subject's id, when one is kept.
    pub fn kept_subject(&self) -> Option<&str> {
        self.tabs.kept.as_ref().map(|k| k.id.as_str())
    }
    pub fn subject_pages(&self) -> Vec<SubjectPage> {
        if !self.tabs_visible() {
            return Vec::new();
        }
        let mut pages = self.carried_subjects();
        if let Some(e) = self
            .tabs
            .history
            .and_then(|id| self.ledger.get(id))
            .or_else(|| self.ledger.last())
        {
            let mut rows = entry_rows(e);
            // Rerunning an arbitrary notice or a run from another process is not guaranteed.
            rows.retain(|r| r.act != RowAct::Again);
            if !e.said.trim().is_empty() {
                rows.insert(
                    usize::from(e.can_undo()),
                    Row::new("edit", "Edit the words")
                        .with_icon("pencil")
                        .with_enter_label("Edit"),
                );
            }
            let n = self
                .ledger
                .entries()
                .iter()
                .rev()
                .position(|x| x.id == e.id)
                .unwrap_or(0);
            pages.push(SubjectPage {
                id: format!("run-{}", e.id),
                observed: self.now,
                first: None,
                source: Arc::new(TabSource {
                    subject: entry_subject(e, words::LAST),
                    body: Arc::from(e.said.as_str()),
                    label: if n == 0 {
                        "Last run".into()
                    } else {
                        format!("{} runs ago", n + 1)
                    },
                    icon: "history".into(),
                    age_ms: e.age(self.now),
                    rows,
                }),
            });
        }
        pages
    }
    /// Only compare the selection and approved copy already offered in the launcher.
    /// Never consult the OS clipboard, an ignored copy, or a hidden previous page.
    pub fn comparison_pair(&self) -> Option<(SubjectPage, SubjectPage)> {
        let pages = self.subject_pages();
        let page = |kind| {
            pages
                .iter()
                .find(|p| p.source.subject.kind == kind && !p.source.body.is_empty())
                .cloned()
        };
        Some((page(SubjectKind::Selection)?, page(SubjectKind::Clipboard)?))
    }

    pub fn subject_page(&self) -> Option<SubjectPage> {
        let pages = self.subject_pages();
        self.tabs
            .pick
            .as_ref()
            .and_then(|id| pages.iter().find(|p| &p.id == id))
            .or(pages.first())
            .cloned()
    }
    pub fn page_for_action(&self) -> Option<SubjectPage> {
        if self.staged.is_some() {
            self.tabs
                .attached
                .as_ref()
                .filter(|p| {
                    self.staged
                        .as_ref()
                        .and_then(|s| s.subject.row_key.as_ref())
                        == Some(&p.id)
                })
                .cloned()
        } else {
            self.subject_page()
        }
    }
    pub fn tab_fresh(&self, p: &SubjectPage) -> bool {
        matches!(
            p.source.subject.kind,
            SubjectKind::Selection | SubjectKind::Clipboard
        ) && !self.tabs.seen.contains(&p.id)
            && self
                .subject_pages()
                .first()
                .is_some_and(|first| first.id != p.id)
    }
    fn pick_page(&mut self, id: String) -> bool {
        if !self.subject_pages().iter().any(|p| p.id == id) {
            return false;
        }
        self.list.commit_places(false);
        if !self.tabs.seen.contains(&id) {
            self.tabs.seen.push(id.clone());
        }
        self.tabs.pick = Some(id);
        self.list.sel = 0;
        self.chose = false;
        self.refresh_rows();
        true
    }
    pub(super) fn subject_event(&mut self, now: Ms, event: TabsEvent) -> bool {
        match event {
            TabsEvent::Open { window, copy } => {
                if self.tabs.enabled
                    && !self.chose
                    && self.tabs.pick.is_none()
                    && self.text.is_empty()
                {
                    if let Some(p) = self
                        .subject_page()
                        .filter(|p| p.source.subject.kind == SubjectKind::Clipboard)
                    {
                        self.tabs.ignored_copy = Some(p.id);
                    }
                }
                self.tabs.displayed.clear();
                self.list.commit_places(false);
                self.tabs.enabled = true;
                self.tabs.pick = None;
                self.tabs.seen.clear();
                self.tabs.history = None;
                self.tabs.left_out = false;
                self.tabs.previous = std::mem::take(&mut self.tabs.live);
                self.chose = false;
                for s in [window, copy.map(|s| *s)].into_iter().flatten() {
                    self.tabs.put(now, s);
                }
            }
            TabsEvent::Personal(rules) => {
                self.tabs.displayed.clear();
                self.tabs.personal = rules;
            }
            TabsEvent::Observe(s) => {
                self.tabs.put(now, s);
            }
            TabsEvent::Paste(s) => {
                if !self.tabs_visible() || !self.text.is_empty() {
                    return false;
                }
                self.tabs.displayed.clear();
                let same = self
                    .tabs
                    .live
                    .iter()
                    .find(|p| {
                        p.source.subject.kind == SubjectKind::Selection && p.source.body == s.body
                    })
                    .map(|p| p.id.clone());
                let id = same.unwrap_or_else(|| self.tabs.put(now, s));
                self.tabs.ignored_copy = None;
                self.tabs.pick = Some(id.clone());
                return self.pick_page(id);
            }
            TabsEvent::Pick(id) => {
                self.tabs.left_out = false;
                return self.pick_page(id);
            }
            TabsEvent::Keep(s) => {
                self.tabs.serial += 1;
                let id = format!("kept-{}", self.tabs.serial);
                self.tabs.kept = Some(SubjectPage {
                    id,
                    observed: now,
                    first: None,
                    source: Arc::new(s),
                });
                self.tabs.displayed.clear();
            }
            TabsEvent::Unkeep => {
                let Some(kept) = self.tabs.kept.take() else {
                    return false;
                };
                if self.tabs.pick.as_ref() == Some(&kept.id) {
                    self.tabs.pick = None;
                }
                self.tabs.displayed.clear();
                self.list.sel = 0;
            }
        }
        self.refresh_rows();
        true
    }
    pub(super) fn subject_key(&mut self, now: Ms, key: &Key, fx: &mut Vec<Effect>) -> Option<bool> {
        // Shift-Tab while typing leaves selected or copied text out of these words. The words
        // stay; a click on the tab or clearing the words brings it back.
        if *key == Key::BackTab
            && self.tabs_visible()
            && !self.text.trim().is_empty()
            && self.context.is_empty()
            && self.staged.is_none()
            && self.subject_page().is_some_and(|p| {
                matches!(
                    p.source.subject.kind,
                    SubjectKind::Selection | SubjectKind::Clipboard
                )
            })
        {
            if !self.tabs.left_out {
                self.tabs.left_out = true;
                self.refresh_rows();
            }
            return Some(true);
        }
        if !self.tabs_visible() || !self.text.is_empty() || !self.context.is_empty() {
            return None;
        }
        let pages = self.subject_pages();
        let cur = self.subject_page()?;
        match key {
            Key::Tab | Key::BackTab => {
                let at = pages.iter().position(|p| p.id == cur.id)?;
                let n = pages.len();
                Some(
                    self.pick_page(
                        pages[(at + if *key == Key::Tab { 1 } else { n - 1 }) % n]
                            .id
                            .clone(),
                    ),
                )
            }
            Key::Up if self.list.sel == 0 && !self.ledger.is_empty() => {
                let entries = self.ledger.entries();
                let last = entries.len() - 1;
                let i = self
                    .tabs
                    .history
                    .filter(|_| {
                        cur.source.subject.entry.is_some()
                            && self.tabs.pick.as_ref() == Some(&cur.id)
                    })
                    .and_then(|id| entries.iter().position(|e| e.id == id))
                    .map_or(last, |i| i.saturating_sub(1));
                let id = entries[i].id;
                self.tabs.history = Some(id);
                Some(self.pick_page(format!("run-{id}")))
            }
            Key::Escape if self.tabs.pick.is_some() => {
                self.tabs.pick = None;
                self.tabs.history = None;
                self.list.sel = 0;
                self.chose = false;
                self.refresh_rows();
                Some(true)
            }
            Key::Space | Key::CmdK
                if *key == Key::Space
                    || !self.chose
                    || self
                        .list
                        .current_row()
                        .is_some_and(|r| r.key.starts_with("subject/")) =>
            {
                let mut subject = cur.source.subject.clone();
                subject.row_key = Some(cur.id.clone());
                let mut rows = cur.rows();
                if cur.source.subject.kind == SubjectKind::Clipboard {
                    rows.push(
                        Row::new(format!("subject/{}/remind", cur.id), "Remind me about it")
                            .with_icon("alarm-clock")
                            .with_enter_label("Remind"),
                    );
                }
                self.tabs.attached = Some(cur);
                self.stage(now, subject, Some(rows), words::STAGED, fx);
                Some(true)
            }
            _ => None,
        }
    }
}
