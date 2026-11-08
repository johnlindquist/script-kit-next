//! A shortlist seen before a provider finishes is an interaction target, not a leaderboard.
use proptest::prelude::*;
use sk_one_window::{Event, Key, OneWindow, Row};

#[test]
fn late_prefix_names_cannot_rewind_the_input_or_arm_an_action() {
    let mut w = OneWindow::default();
    w.handle(0, Event::Text("cha".into()));
    w.handle(16, Event::Text("chat".into()));
    w.handle(
        16,
        Event::JevDown {
            text: "chat".into(),
        },
    );
    w.handle(17, Event::names("chat", vec![row("app/ChatGPT")]));
    let before = w.snapshot(17);
    let stale = w.handle(217, Event::names("cha", vec![row("file/Chagos")]));
    assert!(!stale.consumed && stale.effects.is_empty() && stale.picked.is_none());
    assert_eq!(w.snapshot(17), before);
    assert_eq!(w.text(), "chat");
    assert_eq!(
        w.handle(218, Event::Key(Key::Enter)).picked.unwrap().0.key,
        "app/ChatGPT"
    );
}

#[test]
fn revealing_more_matches_cannot_insert_a_row_above_the_painted_jev_or_fallbacks() {
    use sk_one_window::list::Item;
    let mut w = OneWindow::default();
    w.handle(0, Event::Text("super".into()));
    w.handle(
        0,
        Event::JevDown {
            text: "super".into(),
        },
    );
    let names = || {
        vec![
            row("app/Superhuman"),
            row("script/Super"),
            row("note/Super"),
            row("search:web").fallback(),
        ]
    };
    w.handle(0, Event::names("super", names()));
    w.committed_list();
    let shape = |w: &OneWindow| {
        w.list()
            .layout()
            .into_iter()
            .map(|i| match i {
                Item::Header(s) => format!("head/{s}"),
                _ => w.list().row(&i).map(|r| r.key.clone()).unwrap_or_default(),
            })
            .collect::<Vec<_>>()
    };
    let first = shape(&w);
    let mut more = names();
    more.insert(0, row("app/superwhisper"));
    w.handle(40, Event::names("super", more));
    w.committed_list();
    let second = shape(&w);
    assert!(second.starts_with(&first), "{first:?} became {second:?}");
    assert!(
        second
            .last()
            .unwrap()
            .starts_with(sk_one_window::contract::ALL_RESULTS_KEY)
    );
}

#[test]
fn old_prefix_stand_in_quotes_the_live_words_but_owns_no_future_action() {
    let mut w = OneWindow::default();
    w.handle(0, Event::Text("ch".into()));
    w.handle(5, Event::JevDown { text: "ch".into() });
    w.handle(30, Event::Text("chat".into()));
    let slot = w.list().jev.get(0).unwrap();
    assert!(slot.stale);
    assert_eq!(slot.row.as_ref().unwrap().title, "Ask the model: “chat”");
    let press = w.handle(40, Event::Key(Key::CmdDigit(1)));
    assert!(press.picked.is_none() && w.list().held.is_none());
    let late = w.handle(
        210,
        Event::Jev {
            text: "chat".into(),
            rows: vec![row("jev/different-action")],
        },
    );
    assert!(late.picked.is_none());
}

#[test]
fn an_offline_row_keeps_its_live_caption_but_not_authority_across_a_space() {
    let mut w = OneWindow::default();
    w.handle(0, Event::Text("sl".into()));
    w.handle(1, Event::JevDown { text: "sl".into() });
    w.handle(20, Event::Text("sla".into()));
    let pending = w.enter_target(20);
    w.handle(40, Event::Text("slack".into()));
    w.handle(
        45,
        Event::JevDown {
            text: "slack".into(),
        },
    );
    let ready = w.enter_target(45);
    w.handle(60, Event::Text("slack ".into()));
    let stale = w.enter_target(60);
    assert!(pending.block_reason().is_some() && stale.block_reason().is_some());
    assert!(ready.block_reason().is_none());
    assert_eq!(pending.label, "Ask the model: “sla”");
    assert_eq!(ready.label, "Ask the model: “slack”");
    assert_eq!(
        stale.label, ready.label,
        "the displayed row did not become an empty reservation"
    );
    let refused = w.handle(650, Event::Key(Key::Enter));
    assert!(refused.picked.is_none() && w.list().held.is_none());
    assert!(
        w.handle(
            660,
            Event::JevDown {
                text: "slack ".into()
            }
        )
        .picked
        .is_none()
    );
    assert_eq!(
        w.handle(1200, Event::Key(Key::Enter)).picked.unwrap().0.key,
        "down:model"
    );
}

#[test]
fn offline_arrival_only_deduplicates_an_ai_fallback_before_it_is_committed() {
    let mut w = OneWindow::default();
    let key = "fallback-ai:chat";
    w.handle(0, Event::Text("chat".into()));
    w.handle(
        1,
        Event::names("chat", vec![row("app/chat"), row(key).fallback()]),
    );
    w.committed_list();
    w.handle(
        200,
        Event::JevDown {
            text: "chat".into(),
        },
    );
    assert!(w.list().names.iter().any(|r| r.key == key));
}

#[test]
fn an_answer_can_fill_a_free_place_but_not_replace_a_committed_shortcut() {
    let mut w = OneWindow::default();
    w.handle(0, Event::Text("make a note".into()));
    w.handle(
        30,
        Event::Jev {
            text: "make a note".into(),
            rows: vec![row("jev/note"), row("jev/query")],
        },
    );
    w.committed_list();
    w.handle(
        100,
        Event::Jev {
            text: "make a note".into(),
            rows: vec![row("jev/later"), Row::new("jev/note", "Different title")],
        },
    );
    assert_eq!(w.list().slot_row(0).unwrap().title, "note");
    assert_eq!(w.list().slot_row(1).unwrap().key, "jev/query");
    assert_eq!(w.list().slot_row(2).unwrap().key, "jev/later");
    assert_eq!(
        w.handle(400, Event::Key(Key::CmdDigit(1)))
            .picked
            .unwrap()
            .0
            .key,
        "jev/note"
    );
}

fn row(key: &str) -> Row {
    Row::new(key, key.rsplit('/').next().unwrap_or(key)).with_score(95)
}

proptest! {
    #[test]
    fn mixed_edits_publications_and_gestures_never_run_a_substitute(
        schedule in prop::collection::vec((0u8..16, 0usize..8, prop_oneof![Just(0u64),Just(1),Just(40),Just(450)]), 1..50)
    ) {
        use sk_one_window::list::Item;
        let mut w=OneWindow::default(); let mut typed=String::new(); let mut now=0;
        let places=|w:&OneWindow| w.list().layout().iter().enumerate().filter_map(|(n,item)| match item {
            Item::Header(_)=>None, Item::Slot(i)=>Some((format!("slot:{i}"),n)),
            _=>w.list().row(item).map(|r|(r.key.clone(),n)),
        }).collect::<Vec<_>>();
        for (op,n,delay) in schedule {
            now+=delay;
            w.handle(now,Event::Tick); w.committed_list();
            let was=places(&w); let aimed=w.list().focused().map(|r| r.key.clone());
            let old=format!("old-{typed}");
            if op==12 || op==13 {
                // Fork a real keypress at this frame so a successful action can
                // leave the launcher without destroying the rest of the trace.
                let digit=n%3; let expected=if op==12 {w.list().current_row().map(|r|r.key)}
                    else {w.list().effective(digit,now).map(|r|r.key.clone())};
                let mut press=w.clone(); let out=press.handle(now,Event::Key(if op==12 {Key::Enter} else {Key::CmdDigit((digit+1) as u8)}));
                if w.enter_armed_left(now)>0 {prop_assert!(out.picked.is_none(),"guarded Return/shortcut ran");}
                if let Some((r,_))=out.picked { prop_assert_eq!(Some(r.key),expected); }
                continue;
            }
            let ev=match op {
                0=>{typed.push((b'a'+(n%3) as u8) as char);Event::Text(typed.clone())},
                1=>{typed.pop();Event::Text(typed.clone())},
                2=>Event::names(&typed, vec![row(&format!("candidate:{typed}:{n}")),row("local/always")]),
                3=>Event::names(&old,vec![row("wrong/expired")]),
                4=>Event::Jev{text:typed.clone(),rows:vec![row(&format!("reading:{typed}:{n}"))]},
                5=>Event::Jev{text:old,rows:vec![row("wrong/expired")]},
                6=>Event::Pinned(vec![row("pinned/first"),row(&format!("pinned/{n}"))]),
                7=>Event::Suggested(vec![row("home/first"),row(&format!("home/{n}"))]),
                8=>Event::JevDown{text:if n%2==0 {typed.clone()} else {old}},
                9=>Event::Key(Key::Down),10=>Event::Key(Key::Up),11=>Event::Select(n),
                14=>Event::Tick,_=>Event::Suggested(Vec::new()),
            };
            let out=w.handle(now,ev);w.committed_list();
            prop_assert_eq!(w.text(),typed.as_str());
            prop_assert!(out.picked.is_none(),"a non-activation event executed a row");
            let got=places(&w);
            prop_assert!(!got.iter().any(|(k,_)| k=="wrong/expired"));
            if op>=2 && !matches!(op,9..=11) {
                // Withdrawn subjects may be unavailable. A source that only
                // contributed new places can't shift ANY old painted place.
                if was.iter().all(|(k,_)|got.iter().any(|(g,_)|g==k)) {
                    for place in &was {prop_assert!(got.contains(place),"moved {:?} under op {}",place,op);}
                }
                if let Some(key)=aimed {
                    if w.list().layout().iter().any(|i|w.list().row(i).is_some_and(|r|r.key==key)) {
                        prop_assert_eq!(w.list().focused().map(|r|r.key.as_str()),Some(key.as_str()));
                    } else if w.list().current_row().is_some() {
                        prop_assert!(w.enter_armed_left(now)>0,"lost a live target without arming Return");
                    }
                }
            }
        }
    }

    #[test]
    fn concurrent_names_readings_and_navigation_keep_every_offered_place(
        events in prop::collection::vec((0u8..6, 2usize..8), 1..32)
    ) {
        use sk_one_window::list::Item;
        let mut w = OneWindow::default();
        w.handle(0, Event::Text("chat".into()));
        w.handle(0, Event::names("chat", vec![row("app/chat"),row("file/chat")]));
        w.committed_list();
        let positions = |w: &OneWindow| w.list().layout().iter().enumerate().filter_map(|(at,item)| {
            let key = match item { Item::Header(_) => return None, Item::Slot(i) => format!("slot:{i}"),
                _ => w.list().row(item)?.key.clone() };
            Some((at,key))
        }).collect::<Vec<_>>();
        for (n,(kind,i)) in events.into_iter().enumerate() {
            let now=(n/3) as u64; // three publications/gestures can share a clock tick
            let before=positions(&w);
            let event=match kind {
                0=>Event::names("chat",vec![row(&format!("late/{i}")),row("app/chat"),row("file/chat")]),
                1=>Event::names("ch",vec![row("old/name")]),
                2=>Event::Jev{text:"ch".into(),rows:vec![row("old/reading")]},
                3=>Event::Jev{text:"chat".into(),rows:vec![row(&format!("reading/{i}"))]},
                4=>Event::Key(Key::Down), _=>Event::Key(Key::Up),
            };
            w.handle(now,event); w.committed_list();
            let after=positions(&w);
            for place in before { prop_assert!(after.contains(&place),"offered position changed: {:?} in {:?}",place,after); }
            prop_assert!(!w.list().names.iter().any(|r|r.key=="old/name"));
        }
        let aimed=w.list().current_row().map(|r|r.key);
        if let Some((ran,_))=w.handle(900,Event::Key(Key::Enter)).picked { prop_assert_eq!(Some(ran.key),aimed); }
    }

    #[test]
    fn a_late_folder_or_tab_cannot_replace_the_row_you_aimed_at(
        aimed in 0usize..3,
        delay in 0u64..=300,
        reverse in any::<bool>(),
    ) {
        let mut w = OneWindow::default();
        w.handle(0, Event::Text("chat".into()));
        let painted = ["app/ChatGPT", "file/Chagos", "script/Chat"];
        w.handle(1, Event::names("chat", painted.iter().map(|k| row(k)).collect()));
        for _ in 0..aimed { w.handle(2, Event::Key(Key::Down)); }
        let mut late = vec![row("file/first/chat"), row("file/second/chat"), row("app/ChatGPT")];
        if reverse { late.reverse(); }
        w.handle(2 + delay, Event::names("chat", late));
        let keys: Vec<_> = w.list().names.iter().take(3).map(|r| r.key.as_str()).collect();
        prop_assert_eq!(keys.as_slice(), painted.as_slice());
        prop_assert_eq!(w.list().sel, aimed);
        let ran = w.handle(202 + delay, Event::Key(Key::Enter));
        prop_assert_eq!(ran.picked.map(|(r, _)| r.key), Some(painted[aimed].into()));
    }
}
