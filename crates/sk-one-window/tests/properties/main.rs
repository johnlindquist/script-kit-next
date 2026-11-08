//! Rules that hold for any sequence of keys, words, answers and time.

mod focus;
mod held;
mod learning;
mod stability;
mod typing;
mod views;
mod voice;
mod work;

use std::collections::{HashMap, HashSet};

use proptest::prelude::*;
use sk_one_window::contract::ENTER_GUARD_MS;
use sk_one_window::contract::words;
use sk_one_window::list::Item;
use sk_one_window::notice::{Irreversible, Notice};
use sk_one_window::window::{
    Done, Effect, Event, HeldOp, Key, OneWindow, Outcome, RunHow, ViewOp, ViewSpec,
};
use sk_one_window::{EnterTarget, Row, SlotKind};

/// What ↵ says while Enter runs Jev's reading, whichever it turns out to be.
const JEV_RUNS: [&str; 3] = [
    words::ENTER_JEV_FIRST,
    words::ENTER_WAIT,
    words::ENTER_WAITING,
];

#[derive(Clone, Debug)]
enum Step {
    Type(usize),
    Key(Key),
    Names(Vec<(usize, u8)>),
    Jev { current: bool, rows: Vec<usize> },
    JevDown,
    Done { message: bool, stay: bool },
    Open,
    OpenUnprompted,
    Wait(u16),
    Notice,
    Irreversible,
}

const WORDS: &[&str] = &[
    "",
    "s",
    "sl",
    "sla",
    "slack",
    "when does",
    "when does lebron",
    "tell sarah hi",
    "lunch",
    "when does lebron james play next",
    "summarize @selection for >:dev",
];
const NAMES: &[&str] = &[
    "Slack", "Safari", "Launcher", "Linear", "Sarah", "WhatsApp", "Weather", "Webex",
];
const JEV: &[&str] = &[
    "open slack",
    "message sarah",
    "when does lebron play",
    "remind me",
    "add to note",
];

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        4 => (0..WORDS.len()).prop_map(Step::Type),
        4 => prop_oneof![
            Just(Key::Enter),
            Just(Key::Down),
            Just(Key::Up),
            Just(Key::Escape),
            Just(Key::CmdK),
            Just(Key::CmdZ),
            Just(Key::CmdEnter),
            (1u8..=3).prop_map(Key::CmdDigit),
        ]
        .prop_map(Step::Key),
        2 => prop::collection::vec((0..NAMES.len(), 0u8..=100), 0..3).prop_map(Step::Names),
        3 => (any::<bool>(), prop::collection::vec(0..JEV.len(), 0..4)).prop_map(|(current, rows)| Step::Jev { current, rows }),
        1 => Just(Step::JevDown),
        1 => (any::<bool>(), any::<bool>()).prop_map(|(message, stay)| Step::Done { message, stay }),
        1 => Just(Step::Open),
        1 => Just(Step::OpenUnprompted),
        4 => (1u16..2_000).prop_map(Step::Wait),
        1 => Just(Step::Notice),
        1 => Just(Step::Irreversible),
    ]
}

struct Run {
    win: OneWindow,
    now: u64,
    guard_until: u64,
    sent: HashSet<u64>,
    unsent: HashSet<u64>,
    undone: HashSet<u64>,
    wake: Option<u64>,
    /// When the user last typed, pressed a key or clicked: what arrives in that same turn is
    /// part of what they did.
    user_at: Option<u64>,
    /// The words the search last listed names for, and whether the user moved the highlight
    /// since the words changed: the search's first names for new words lead the list.
    published_names: Option<bool>,
    moved: bool,
}

/// The highlighted row the user may be about to run, with the list it's in: its words and
/// whether something was staged.
#[derive(Clone, Debug)]
struct Highlight {
    text: String,
    staged: bool,
    key: String,
}

impl Run {
    fn new() -> Self {
        let mut win = OneWindow::default();
        win.handle(
            0,
            Event::Suggested(vec![
                Row::new("s:slack", "Slack").with_enter_label("Open Slack"),
            ]),
        );
        Self {
            win,
            now: 0,
            guard_until: 0,
            sent: HashSet::new(),
            unsent: HashSet::new(),
            undone: HashSet::new(),
            wake: None,
            user_at: None,
            published_names: None,
            moved: false,
        }
    }

    fn highlight(&self) -> Option<Highlight> {
        if self.win.in_view() || self.win.is_away() || self.user_at == Some(self.now) {
            return None;
        }
        Some(Highlight {
            text: self.win.text().to_string(),
            staged: self.win.staged().is_some(),
            key: self.win.list().focused()?.key.clone(),
        })
    }

    /// Nothing the user didn't do takes the highlighted row away: in the same list it's still
    /// highlighted and it's what Enter runs. Only a staged subject's own rows can go (its message
    /// went out), and then Enter is guarded.
    fn check_kept(&self, was: Option<Highlight>, out: &Outcome) {
        let Some(was) = was else {
            return;
        };
        if out.picked.is_some()
            || self.win.in_view()
            || self.win.text() != was.text
            || self.win.staged().is_some() != was.staged
        {
            return;
        }
        let list = self.win.list();
        let now = list.focused().map(|row| row.key.clone());
        if now.as_deref() == Some(was.key.as_str()) {
            assert_eq!(
                list.current_row().map(|row| row.key),
                Some(was.key),
                "Enter runs the highlighted row"
            );
            return;
        }
        assert!(
            was.staged && self.win.snapshot(self.now).armed,
            "“{}” was highlighted and {:?} took its place",
            was.key,
            now
        );
    }

    /// Delivers every wake the reducer asked for up to `until`, like the host's timer would.
    fn advance(&mut self, until: u64) {
        while let Some(at) = self.wake.filter(|at| *at <= until) {
            self.now = at;
            let was = self.highlight();
            let out = self.win.handle(at, Event::Tick);
            self.check_kept(was, &out);
            self.check(&out.effects, None);
            if self.wake == Some(at) {
                self.wake = None;
            }
        }
        self.now = until;
    }

    fn send(&mut self, ev: Event) {
        let before = self.win.snapshot(self.now);
        let is_enter = matches!(ev, Event::Key(Key::Enter));
        let user = matches!(
            ev,
            Event::Text(_) | Event::Key(_) | Event::Select(_) | Event::Summon | Event::Paste(_)
        );
        if user {
            self.user_at = Some(self.now);
        }
        let text_before = self.win.text().to_string();
        let has_names = match &ev {
            Event::Names { rows, .. } => Some(!rows.is_empty()),
            _ => None,
        };
        let first_names = has_names.is_some_and(|matches| {
            self.published_names.is_none() || (self.published_names == Some(false) && matches)
        }) && !self.moved
            && !text_before.trim().is_empty();
        // The model tracks navigation in the visible launcher, not arrows
        // delivered to a form/editor (or keys ignored while the list is away).
        let moved_in_list = !self.win.in_view()
            && !self.win.is_away()
            && matches!(ev, Event::Key(Key::Up | Key::Down) | Event::Select(_));
        // Typed words start a new sentence, even the same words again.
        let typed = matches!(ev, Event::Text(_));
        let was = self.highlight();
        let out = self.win.handle(self.now, ev);
        if typed || self.win.text() != text_before {
            self.moved = false;
            self.published_names = None;
        }
        self.moved |= moved_in_list && out.consumed;
        if let Some(matches) = has_names.filter(|_| out.consumed) {
            self.published_names = Some(self.published_names == Some(true) || matches);
        }
        if first_names && out.consumed {
            if self.win.views().top().is_none() && out.picked.is_none() {
                assert_eq!(self.win.list().sel, 0, "the first names for the words lead");
            }
        } else {
            self.check_kept(was, &out);
        }
        self.check(&out.effects, is_enter.then_some(before.enter));
    }

    fn check(&mut self, effects: &[Effect], enter_before: Option<EnterTarget>) {
        let now = self.now;
        for fx in effects {
            match fx {
                Effect::WakeAt(t) => {
                    assert!(*t > now, "wakes are in the future");
                    self.wake = Some(*t);
                }
                Effect::Run { row, how } => {
                    if let Some(target) = &enter_before {
                        assert!(
                            now >= self.guard_until,
                            "Enter runs nothing while guarded ({now} < {})",
                            self.guard_until
                        );
                        let says = target.label.trim_end_matches(" — ↵ again");
                        let runs_jev = *how == RunHow::Slot && JEV_RUNS.contains(&says);
                        assert!(
                            says == row.enter_words() || says == row.title || runs_jev,
                            "Enter said “{}” but ran “{}”",
                            target.label,
                            row.title
                        );
                    }
                }
                Effect::Held {
                    op: HeldOp::Sent,
                    id,
                    ..
                } if *id != 0 => {
                    assert!(self.sent.insert(*id), "message {id} sent twice");
                    assert!(
                        !self.unsent.contains(id),
                        "message {id} sent after it was stopped"
                    );
                }
                Effect::Held {
                    op: HeldOp::Unsent,
                    id,
                    ..
                } => {
                    assert!(
                        !self.sent.contains(id),
                        "message {id} stopped after it went"
                    );
                    self.unsent.insert(*id);
                }
                Effect::Undo { entry } => {
                    assert!(self.undone.insert(*entry), "entry {entry} undone twice");
                }
                _ => {}
            }
        }
        let snap = self.win.snapshot(now);
        if snap.view.is_none() {
            assert!(
                matches!(snap.items.first(), Some(Item::Header(w)) if !w.is_empty()),
                "every list starts with a header: {:?}",
                snap.items
            );
        }
        let live = match snap.slot.kind {
            SlotKind::Holding => true,
            SlotKind::Staged | SlotKind::Typing => snap.view.is_none(),
            SlotKind::Focused | SlotKind::Recent => false,
        };
        assert_eq!(
            snap.slot_opacity >= 1.0,
            live,
            "context and anything behind a view read as background: {:?} in {:?}",
            snap.slot.kind,
            snap.view
        );
        assert!(
            !snap.slot.label.is_empty() || self.win.ledger().last().is_none(),
            "once anything has happened, the line above the input says something"
        );
        if snap.view.is_none() && self.win.holds().live_count() > 0 {
            assert_eq!(
                snap.slot.kind,
                SlotKind::Holding,
                "nothing covers something waiting to go"
            );
        }
        if let Some(chip) = &snap.chip {
            assert_eq!(
                chip.attached,
                self.win.staged().is_some(),
                "the chip is attached exactly while something is staged"
            );
            assert!(
                chip.attached || snap.text.is_empty(),
                "what's focused is only offered while the input is empty"
            );
        }
    }

    fn step(&mut self, s: Step) {
        match s {
            Step::Wait(ms) => self.advance(self.now + ms as u64),
            Step::Type(i) => {
                self.advance(self.now + 1);
                self.send(Event::Text(WORDS[i].to_string()));
            }
            Step::Key(k) => {
                self.advance(self.now + 1);
                self.send(Event::Key(k));
            }
            Step::Names(rows) => {
                let text = self.win.text().to_lowercase();
                let rows = rows
                    .into_iter()
                    .filter(|_| !text.trim().is_empty())
                    .map(|(i, s)| {
                        Row::new(format!("name:{}", NAMES[i]), NAMES[i])
                            .with_score(s)
                            .with_icon("app")
                    })
                    .collect();
                self.send(Event::names(self.win.text(), rows));
            }
            Step::Jev { current, rows } => {
                self.advance(self.now + 1);
                let text = if current {
                    self.win.text().to_string()
                } else {
                    "older words".into()
                };
                let rows = rows
                    .into_iter()
                    .map(|i| Row::new(format!("jev:{}", JEV[i]), JEV[i]))
                    .collect();
                self.send(Event::Jev { text, rows });
            }
            Step::JevDown => {
                self.advance(self.now + 1);
                let text = self.win.text().to_string();
                self.send(Event::JevDown { text });
            }
            Step::Done { message, stay } => {
                self.advance(self.now + 1);
                self.send(Event::Done(Done {
                    icon: if message {
                        "message".into()
                    } else {
                        "move".into()
                    },
                    title: "Did it".into(),
                    form_kind: message.then(|| "message".into()),
                    stay,
                    ..Done::default()
                }));
                if !stay {
                    self.guard_until = self.guard_until.max(self.now + ENTER_GUARD_MS);
                }
            }
            Step::Notice => {
                self.advance(self.now + 1);
                self.send(Event::Notice(Notice::new("check", "Copied")));
            }
            Step::Irreversible => {
                self.advance(self.now + 1);
                self.send(Event::Irreversible(Irreversible::new(
                    "trash",
                    "Empty Trash",
                )));
                self.guard_until = self.guard_until.max(self.now + ENTER_GUARD_MS);
            }
            Step::Open | Step::OpenUnprompted => {
                self.advance(self.now + 1);
                let target_before = self.win.enter_target(self.now).id;
                self.send(Event::View(ViewOp::Open(ViewSpec {
                    name: "form".into(),
                    label: "Remind me".into(),
                    enter: Some(EnterTarget::new("form", "Remind me")),
                    ..ViewSpec::default()
                })));
                let changed = self.win.enter_target(self.now).id != target_before;
                if matches!(s, Step::OpenUnprompted) && changed {
                    self.guard_until = self.guard_until.max(self.now + ENTER_GUARD_MS);
                }
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 512, ..ProptestConfig::default() })]

    #[test]
    fn the_window_keeps_its_promises(steps in prop::collection::vec(step(), 1..80)) {
        let mut run = Run::new();
        for s in steps {
            run.step(s);
        }
        run.advance(run.now + 20_000);
        prop_assert!(run.win.holds().live_count() == 0 || run.win.holds().paused(), "every message goes out unless typing pauses it");
    }

    #[test]
    fn an_enter_inside_the_guard_is_ignored(gap in 0u64..ENTER_GUARD_MS) {
        let mut win = OneWindow::default();
        win.handle(0, Event::Suggested(vec![Row::new("s:slack", "Slack")]));
        win.handle(10, Event::Done(Done { icon: "move".into(), title: "Moved".into(), ..Done::default() }));
        let out = win.handle(10 + gap, Event::Key(Key::Enter));
        prop_assert!(out.effects.contains(&Effect::EnterIgnored));
        let ran = out.effects.iter().any(|e| matches!(e, Effect::Run { .. }));
        prop_assert!(!ran, "nothing ran");
    }
}

/// Down in a form is not navigation in the launcher behind it. On Back, the
/// first local matches may lead an unoffered bootstrap list, but not replace
/// a reading that was actually offered or deliberately selected in the launcher.
#[test]
fn form_arrow_is_not_a_launcher_pick_after_back() {
    let mut returned = Run::new().win;
    returned.handle(1, Event::Text("s".into()));
    returned.handle(
        2,
        Event::View(ViewOp::Open(ViewSpec {
            name: "form".into(),
            label: "Remind me".into(),
            enter: Some(EnterTarget::new("form", "Remind me")),
            ..ViewSpec::default()
        })),
    );
    returned.handle(
        3,
        Event::Jev {
            text: "s".into(),
            rows: vec![],
        },
    );
    let old_position = returned.list().sel;
    let arrow = returned.handle(4, Event::Key(Key::Down));
    assert!(arrow.effects.contains(&Effect::ViewKey(Key::Down)));
    assert_eq!(returned.list().sel, old_position);
    returned.handle(5, Event::Key(Key::Escape));
    assert!(!returned.in_view());
    assert_eq!(returned.list().focused().unwrap().key, "down:model");

    let mut offered = returned.clone();
    offered.committed_list();
    let mut chosen = returned.clone();
    chosen.handle(6, Event::Key(Key::Down));
    let chosen_key = chosen.list().focused().unwrap().key.clone();
    assert_ne!(chosen_key, "down:model");
    for (mut win, expected) in [
        (returned, "name:Slack"),
        (offered, "down:model"),
        (chosen, &chosen_key),
    ] {
        win.handle(
            7,
            Event::names("s", vec![Row::new("name:Slack", "Slack").with_score(50)]),
        );
        assert_eq!(win.list().focused().unwrap().key, expected);
        let enter = win.handle(1_000, Event::Key(Key::Enter));
        assert_eq!(
            enter.picked.map(|(row, _)| row.key).as_deref(),
            Some(expected)
        );
    }
}

#[test]
fn aiming_at_a_stale_reading_never_queues_a_different_future_answer() {
    let mut win = OneWindow::default();
    win.handle(0, Event::Text("when does".into()));
    win.handle(
        80,
        Event::Jev {
            text: "when does".into(),
            rows: vec![Row::new("a", "When does the store close")],
        },
    );
    win.handle(500, Event::Text("when does lebron".into()));
    let out = win.handle(510, Event::Key(Key::Enter));
    assert!(
        !out.effects.iter().any(|e| matches!(e, Effect::Run { .. })),
        "a row read from older words never runs"
    );
    assert!(out.effects.contains(&Effect::EnterIgnored));
    assert!(win.list().held.is_none());
    let out = win.handle(
        700,
        Event::Jev {
            text: "when does lebron".into(),
            rows: vec![Row::new("b", "When LeBron plays next")],
        },
    );
    let ran: Vec<_> = out
        .effects
        .iter()
        .filter_map(|e| match e {
            Effect::Run { row, .. } => Some(row.key.clone()),
            _ => None,
        })
        .collect();
    assert!(
        ran.is_empty(),
        "a new reading is not authority to run the user's old press"
    );
    let fresh = win.handle(1200, Event::Key(Key::Enter));
    assert_eq!(fresh.picked.map(|(row, _)| row.key), Some("b".to_string()));
}

#[test]
fn headers_never_come_and_go_while_typing() {
    let mut win = OneWindow::default();
    win.handle(0, Event::Suggested(vec![Row::new("s:slack", "Slack")]));
    let mut seen = HashMap::new();
    for (i, text) in ["s", "sl", "sla", "slac", "slack", "slack m", "slack me"]
        .iter()
        .enumerate()
    {
        let t = 100 * (i as u64 + 1);
        win.handle(t, Event::Text(text.to_string()));
        if text.len() < 6 {
            win.handle(
                t,
                Event::names(text, vec![Row::new("name:Slack", "Slack").with_score(90)]),
            );
        }
        let snap = win.snapshot(t);
        assert!(matches!(snap.items.first(), Some(Item::Header(_))));
        seen.insert(text.to_string(), snap.header.clone());
    }
    assert_eq!(seen["s"], "Matches");
    assert_eq!(seen["slack me"], "Jev");
}
