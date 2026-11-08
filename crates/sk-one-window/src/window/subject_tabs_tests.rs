use super::subject_tabs::{COPY_FRESH_MS, TabSource, TabsEvent};
use super::*;
fn source(kind: SubjectKind, body: &str, age_ms: Ms) -> TabSource {
    TabSource {
        subject: Subject {
            kind,
            title: body.into(),
            ..Default::default()
        },
        body: body.into(),
        label: format!("{kind:?}"),
        icon: "link".into(),
        age_ms,
        rows: vec![Row::new("read", "Read")],
    }
}
fn open(w: &mut OneWindow, now: Ms) {
    w.handle(
        now,
        Event::Subjects(TabsEvent::Open {
            window: Some(source(SubjectKind::Window, "Terminal", 65_000)),
            copy: Some(Box::new(source(
                SubjectKind::Clipboard,
                "https://example.org",
                40_000,
            ))),
        }),
    );
}
#[test]
fn unpublished_startup_rows_cannot_own_the_first_visible_subject_panel() {
    let mut w = OneWindow::default();
    w.handle(0, Event::Suggested(vec![Row::new("inbox", "First note")]));
    w.published_list();
    open(&mut w, 1);
    w.published_list();
    w.handle(
        2,
        Event::Subjects(TabsEvent::Observe(source(
            SubjectKind::Selection,
            "selected",
            0,
        ))),
    );
    w.published_list();
    w.displayed_home_tabs();
    w.committed_list();
    let page = w.subject_page().unwrap();
    assert_eq!(page.source.subject.kind, SubjectKind::Selection);
    assert_eq!(
        w.list().current_row().unwrap().key,
        format!("subject/{}/read", page.id)
    );
}

#[test]
fn an_untouched_painted_home_does_not_switch_to_a_late_selection() {
    let mut win = OneWindow::default();
    win.handle(
        1,
        Event::Subjects(TabsEvent::Open {
            window: Some(source(SubjectKind::Window, "Editor", 0)),
            copy: None,
        }),
    );
    let window = win.subject_page().unwrap().id;
    win.displayed_home_tabs();
    win.committed_list();
    win.handle(
        60,
        Event::Subjects(TabsEvent::Observe(source(
            SubjectKind::Selection,
            "late selection",
            0,
        ))),
    );
    assert_eq!(win.subject_page().unwrap().id, window);
    assert_eq!(
        win.subject_pages()[1].source.subject.kind,
        SubjectKind::Selection
    );
    win.handle(90, Event::Key(Key::Tab));
    assert_eq!(
        win.subject_page().unwrap().source.subject.kind,
        SubjectKind::Selection
    );
}

#[test]
fn a_view_carries_only_the_launchers_approved_snapshots_without_attaching_one() {
    let mut w = OneWindow::default();
    open(&mut w, 1);
    w.handle(
        2,
        Event::Subjects(TabsEvent::Observe(source(
            SubjectKind::Selection,
            "original",
            0,
        ))),
    );
    let before = w.subject_pages();
    w.handle(
        3,
        Event::View(ViewOp::Open(ViewSpec {
            name: "fixture-view".into(),
            label: "View".into(),
            ..ViewSpec::default()
        })),
    );
    assert!(w.subject_pages().is_empty());
    let carried = w.carried_subjects();
    assert_eq!(
        carried.iter().map(|p| &p.id).collect::<Vec<_>>(),
        before.iter().map(|p| &p.id).collect::<Vec<_>>()
    );
    assert!(w.staged().is_none());
    let captured = carried
        .iter()
        .find(|p| p.source.subject.kind == SubjectKind::Selection)
        .unwrap()
        .clone();
    w.handle(
        4,
        Event::Subjects(TabsEvent::Observe(source(
            SubjectKind::Selection,
            "replacement",
            0,
        ))),
    );
    assert_eq!(&*captured.source.body, "original");
    assert!(w.carried_subjects().iter().all(|p| p.id != captured.id));
}

#[test]
fn preference_moves_only_a_real_action_and_enter_keeps_the_observed_subject() {
    use crate::personal::{ClipboardAction, Edit, LauncherRules, SelectionAction};
    let mut w = OneWindow::default();
    let rules = LauncherRules::default()
        .with(Edit::SelectionFirst(Some(SelectionAction::Note)))
        .with(Edit::ClipboardFirst(Some(ClipboardAction::Open)));
    w.handle(0, Event::Subjects(TabsEvent::Personal(rules)));
    open(&mut w, 1);
    let mut passage = source(SubjectKind::Selection, "the chosen passage", 0);
    passage.rows = vec![
        Row::new("ask", "Ask"),
        Row::new("note", "Add to note"),
        Row::new("handoff", "Share"),
    ];
    w.handle(2, Event::Subjects(TabsEvent::Observe(passage)));
    let selected = w.subject_page().unwrap();
    assert_eq!(
        selected
            .rows()
            .iter()
            .map(|r| r.title.as_str())
            .collect::<Vec<_>>(),
        ["Add to note", "Ask", "Share"]
    );
    w.handle(3, Event::Subjects(TabsEvent::Pick(selected.id.clone())));
    let mut later = source(SubjectKind::Clipboard, "unrelated plain text", 0);
    later.rows = vec![Row::new("ask", "Ask"), Row::new("note", "Note")];
    w.handle(600, Event::Subjects(TabsEvent::Observe(later)));
    let receipt = w.handle(1600, Event::Key(Key::Enter));
    assert_eq!(
        receipt.picked.unwrap().0.key,
        format!("subject/{}/note", selected.id)
    );
    assert_eq!(
        w.page_for_action().unwrap().source.body.as_ref(),
        "the chosen passage"
    );
    let copy = w
        .subject_pages()
        .into_iter()
        .find(|p| p.source.subject.kind == SubjectKind::Clipboard)
        .unwrap();
    assert_eq!(
        copy.rows()
            .iter()
            .map(|r| r.title.as_str())
            .collect::<Vec<_>>(),
        ["Ask", "Note"],
        "an absent Open action is never invented"
    );
}

#[test]
fn late_settings_move_only_the_automatic_default_and_guard_return() {
    use crate::personal::{Edit, LauncherRules, SelectionAction};
    let mut w = OneWindow::default();
    open(&mut w, 1);
    let mut passage = source(SubjectKind::Selection, "the untouched selection", 0);
    passage.rows = vec![Row::new("ask", "Ask"), Row::new("note", "Add to note")];
    w.handle(2, Event::Subjects(TabsEvent::Observe(passage)));
    let page = w.subject_page().unwrap().id;
    let rules = LauncherRules::default().with(Edit::SelectionFirst(Some(SelectionAction::Note)));
    let mut chosen = w.clone();
    chosen.handle(850, Event::Key(Key::Down));
    chosen.handle(900, Event::Key(Key::Up));
    for app in [&mut w, &mut chosen] {
        app.handle(900, Event::Subjects(TabsEvent::Personal(rules)));
    }
    assert_eq!(
        w.list.current_row().unwrap().key,
        format!("subject/{page}/note")
    );
    assert!(
        w.handle(901, Event::Key(Key::Enter)).picked.is_none(),
        "a return aimed at the old default cannot send the passage"
    );
    assert_eq!(
        w.handle(1500, Event::Key(Key::Enter)).picked.unwrap().0.key,
        format!("subject/{page}/note")
    );
    assert_eq!(
        chosen.list.current_row().unwrap().key,
        format!("subject/{page}/ask")
    );
    assert_eq!(
        chosen
            .handle(1500, Event::Key(Key::Enter))
            .picked
            .unwrap()
            .0
            .key,
        format!("subject/{page}/ask")
    );
}

#[test]
fn minimal_home_keeps_scripts_and_setup_but_not_stale_subject_actions() {
    use crate::personal::{Edit, HomeMode, LauncherRules};
    let mut w = OneWindow::default();
    open(&mut w, 0);
    let stock = LauncherRules::default();
    let script = "script/main:source-sha256-example";
    let setup = crate::setup::needs_setup_rows(&[crate::setup::Missing::Bun]);
    let mut rows = setup.clone();
    rows.extend([
        Row::new("app/mail", "Mail"),
        Row::new(script, "Hello World"),
        Row::new("scriptlet/main:stamp", "Date stamp"),
    ]);
    w.handle(1, Event::Suggested(rows));
    w.handle(
        800,
        Event::Subjects(TabsEvent::Personal(
            stock.with(Edit::Home(HomeMode::Minimal)),
        )),
    );
    assert!(!w.tabs_visible());
    assert_eq!(
        w.list
            .pinned
            .iter()
            .map(|r| r.key.as_str())
            .collect::<Vec<_>>(),
        [crate::setup::BUN_KEY, script, "scriptlet/main:stamp"]
    );
    assert_eq!(w.list.pinned[1].head.as_deref(), Some("Scripts"));
    // A delayed clipboard observation must not restore the now-hidden action or retarget Return.
    w.handle(
        801,
        Event::Subjects(TabsEvent::Observe(source(
            SubjectKind::Clipboard,
            "later",
            0,
        ))),
    );
    // Setup leads the list from the start, so Return may run it, never a hidden subject action.
    let ran = w.clone().handle(802, Event::Key(Key::Enter)).picked;
    assert!(ran.is_none_or(|(row, _)| row.key == crate::setup::BUN_KEY));
    w.handle(1500, Event::Key(Key::Down));
    assert_eq!(
        w.handle(2000, Event::Key(Key::Enter)).picked.unwrap().0.key,
        script
    );
    w.handle(2200, Event::Text("Mail".into()));
    w.handle(
        2201,
        Event::names("Mail", vec![Row::new("app/mail", "Mail")]),
    );
    assert_eq!(w.list.names[0].key, "app/mail");
    w.handle(2300, Event::Text(String::new()));
    w.handle(2301, Event::Subjects(TabsEvent::Personal(stock)));
    assert!(w.tabs_visible());
    assert!(w.list.pinned.iter().any(|r| r.key == "app/mail"));
}

#[test]
fn late_subjects_do_not_retarget_a_deliberate_pick() {
    let mut w = OneWindow::default();
    open(&mut w, 100);
    assert_eq!(
        w.subject_page().unwrap().source.subject.kind,
        SubjectKind::Clipboard
    );
    w.handle(110, Event::Key(Key::Tab));
    let window = w.subject_page().unwrap();
    w.handle(
        300,
        Event::Subjects(TabsEvent::Observe(source(
            SubjectKind::Selection,
            "error",
            0,
        ))),
    );
    assert_eq!(w.subject_page().unwrap().id, window.id);
    let run = w.handle(310, Event::Key(Key::Enter));
    assert_eq!(
        run.picked.unwrap().0.key,
        format!("subject/{}/read", window.id)
    );
    w.handle(311, Event::Key(Key::Escape));
    assert_eq!(
        w.subject_page().unwrap().source.subject.kind,
        SubjectKind::Selection
    );
    w.handle(312, Event::Key(Key::BackTab));
    assert_eq!(w.subject_page().unwrap().id, window.id);
    w.handle(313, Event::Text("explain this".into()));
    w.handle(314, Event::Key(Key::Tab));
    assert!(w.agent_owns());
    assert_eq!(w.subject_page().unwrap().id, window.id);
}
#[test]
fn an_ignored_or_expired_copy_can_still_be_chosen_and_staged_without_retargeting() {
    let mut w = OneWindow::default();
    open(&mut w, 0);
    let old = w.subject_page().unwrap();
    open(&mut w, 100);
    assert!(!w.subject_pages().iter().any(|p| p.id == old.id));
    w.handle(
        COPY_FRESH_MS,
        Event::Subjects(TabsEvent::Paste(source(
            SubjectKind::Clipboard,
            "first line\nsecond line",
            0,
        ))),
    );
    w.handle(COPY_FRESH_MS + 1, Event::Key(Key::Space));
    w.handle(
        COPY_FRESH_MS + 2,
        Event::Subjects(TabsEvent::Observe(source(
            SubjectKind::Clipboard,
            "replacement",
            0,
        ))),
    );
    assert_eq!(
        w.page_for_action().unwrap().source.body.as_ref(),
        "first line\nsecond line"
    );
    w.handle(COPY_FRESH_MS + 3, Event::Key(Key::Escape));
    assert!(
        !w.handle(COPY_FRESH_MS + 4, Event::Subjects(TabsEvent::Pick(old.id)))
            .consumed
    );
    w.handle(2 * COPY_FRESH_MS + 5, Event::Tick);
    assert_eq!(w.subject_pages().len(), 1);
}
#[test]
fn selection_and_copy_of_the_same_text_count_once_and_history_walks_back() {
    let mut w = OneWindow::default();
    open(&mut w, 0);
    w.handle(
        1,
        Event::Subjects(TabsEvent::Observe(source(
            SubjectKind::Selection,
            "https://example.org",
            0,
        ))),
    );
    assert_eq!(w.subject_pages().len(), 2);
    for title in ["First run", "Second run"] {
        w.handle(
            2,
            Event::Done(Done {
                title: title.into(),
                ..Done::default()
            }),
        );
    }
    w.handle(3, Event::Key(Key::Up));
    assert_eq!(w.subject_page().unwrap().source.subject.title, "Second run");
    w.handle(4, Event::Key(Key::Up));
    assert_eq!(w.subject_page().unwrap().source.subject.title, "First run");
}

/// Selected text in the launcher's tab, then “Translate to French” and ↵: the words go to the
/// model with the selection, not as a question about nothing.
#[test]
fn an_instruction_without_its_object_works_on_the_selected_text() {
    let text = "Translate to French";
    let mut w = OneWindow::default();
    open(&mut w, 0);
    w.handle(
        1,
        Event::Subjects(TabsEvent::Observe(source(
            SubjectKind::Selection,
            "how are you?",
            0,
        ))),
    );
    let page = w.subject_page().unwrap();
    assert_eq!(page.source.subject.kind, SubjectKind::Selection);
    let mut quick = w.clone();
    quick.handle(5, Event::Key(Key::CmdEnter));
    let chat = quick.chat().expect("a clean chat opens, not a row action");
    assert!(chat.with.is_empty() && chat.turns.is_empty());
    // A real typist passes through "Translate t", which could be an explicit
    // object. The definitive instruction must reclaim Return when "to" completes.
    let mut typed = w.clone();
    for (i, prefix) in ["Translate", "Translate t", "Translate to", text]
        .into_iter()
        .enumerate()
    {
        let ms = 10 + i as u64 * 50;
        typed.handle(ms, Event::Text(prefix.into()));
        typed.handle(
            ms,
            Event::JevDown {
                text: prefix.into(),
            },
        );
        typed.handle(
            ms + 1,
            Event::names(
                prefix,
                if i == 0 {
                    vec![Row::new("app/translate", "Translate")]
                } else {
                    vec![]
                },
            ),
        );
    }
    assert_eq!(
        typed.enter_target(170).id,
        format!("subject/{}/ask-words", page.id)
    );
    w.handle(10, Event::Text(text.into()));
    w.handle(10, Event::JevDown { text: text.into() });
    w.handle(
        40,
        Event::names(
            text,
            vec![
                Row::new("chat:old", "Demande de traduction en français").with_score(40),
                Row::new(format!("fallback-google:{text}"), "Search Google").fallback(),
            ],
        ),
    );
    let key = format!("subject/{}/ask-words", page.id);
    assert_eq!(w.list.current_row().unwrap().key, key);
    assert_eq!(w.enter_target(1_000).label, "Ask the model");
    assert_eq!(
        w.handle(1_000, Event::Key(Key::Enter))
            .picked
            .unwrap()
            .0
            .key,
        key
    );

    for (said, offered) in [
        ("translate this to French", true),
        ("Summarize", true),
        ("please fix this", true),
        ("make this shorter", true),
        ("turn this into a list", true),
        ("fix grammar", true),
        ("fix the grammar", true),
        ("fix grammar in my email", false),
        ("Summarize Page", false),
        ("make coffee", false),
        ("translate hello to French", false),
        ("fix wifi", false),
        ("open safari", false),
    ] {
        assert_eq!(page.reading(said).is_some(), offered, "{said}");
    }
    let window = source(SubjectKind::Window, "Terminal", 0);
    let window_page = w
        .subject_pages()
        .into_iter()
        .find(|p| p.source.subject.kind == SubjectKind::Window)
        .unwrap();
    assert_eq!(window_page.source.subject.kind, window.subject.kind);
    assert!(window_page.reading("translate to French").is_none());
    assert!(window_page.reading("summarize this").is_some());
}

#[test]
fn a_question_with_selected_text_offers_to_ask_about_it_without_taking_the_lead() {
    let mut w = OneWindow::default();
    open(&mut w, 1);
    w.handle(
        2,
        Event::Subjects(TabsEvent::Observe(source(
            SubjectKind::Selection,
            "Cedar\nApple",
            0,
        ))),
    );
    let page = w.subject_page().unwrap();
    assert!(
        page.question("Which season")
            .is_some_and(|r| r.title.starts_with("Which season · about “Cedar"))
    );
    for said in ["season", "translate to French", "open safari", "what"] {
        assert!(page.question(said).is_none(), "{said}");
    }
    w.handle(10, Event::Text("Which season".into()));
    w.handle(
        11,
        Event::names("Which season", vec![Row::new("app/seasons", "Seasons")]),
    );
    let keys: Vec<_> = w.list().names.iter().map(|r| r.key.clone()).collect();
    assert_eq!(keys[0], "app/seasons", "{keys:?}");
    assert_eq!(keys[1], format!("subject/{}/ask-question", page.id));
}

#[test]
fn shift_tab_while_typing_leaves_the_text_subject_out_and_keeps_the_words() {
    let mut w = OneWindow::default();
    open(&mut w, 1);
    w.handle(
        2,
        Event::Subjects(TabsEvent::Observe(source(
            SubjectKind::Selection,
            "Cedar",
            0,
        ))),
    );
    w.handle(10, Event::Text("translate to French".into()));
    let page = w.subject_page().unwrap();
    assert!(
        w.list()
            .names
            .iter()
            .any(|r| r.key == format!("subject/{}/ask-words", page.id))
    );
    assert!(w.handle(20, Event::Key(Key::BackTab)).consumed);
    assert!(w.subject_left_out());
    assert_eq!(w.text(), "translate to French");
    assert!(!w.list().names.iter().any(|r| r.key.starts_with("subject/")));
    // Pressing it again changes nothing; the words never leave.
    assert!(w.handle(30, Event::Key(Key::BackTab)).consumed);
    assert!(w.subject_left_out());
    w.handle(40, Event::Text(String::new()));
    assert!(!w.subject_left_out());
}

#[test]
fn a_kept_selection_stays_a_tab_after_a_new_opening_until_let_go() {
    let mut w = OneWindow::default();
    open(&mut w, 1);
    w.handle(
        2,
        Event::Subjects(TabsEvent::Observe(source(
            SubjectKind::Selection,
            "Cedar",
            0,
        ))),
    );
    let mut kept = source(SubjectKind::Selection, "Cedar", 0);
    kept.label = "Kept selection".into();
    w.handle(3, Event::Subjects(TabsEvent::Keep(kept)));
    let id = w.kept_subject().unwrap().to_string();
    // The same text is still the live selection: one tab, not two.
    assert_eq!(
        w.subject_pages()
            .iter()
            .filter(|p| p.source.subject.kind == SubjectKind::Selection)
            .count(),
        1
    );
    w.handle(
        100,
        Event::Subjects(TabsEvent::Open {
            window: Some(source(SubjectKind::Window, "Other document", 0)),
            copy: None,
        }),
    );
    let pages = w.subject_pages();
    assert!(
        pages
            .iter()
            .any(|p| p.id == id && &*p.source.body == "Cedar")
    );
    w.handle(
        110,
        Event::Subjects(TabsEvent::Observe(source(
            SubjectKind::Selection,
            "Birch",
            0,
        ))),
    );
    w.displayed_home_tabs();
    let bodies: Vec<String> = w
        .subject_pages()
        .iter()
        .map(|p| p.source.body.to_string())
        .collect();
    assert!(bodies.contains(&"Birch".to_string()) && bodies.contains(&"Cedar".to_string()));
    w.handle(120, Event::Subjects(TabsEvent::Unkeep));
    assert!(w.kept_subject().is_none());
    assert!(!w.subject_pages().iter().any(|p| p.id == id));
}
