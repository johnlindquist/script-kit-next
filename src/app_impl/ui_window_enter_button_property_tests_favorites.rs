use super::*;

#[test]
fn favorites_empty_input_undo_runs_the_kept_change_once() {
    in_launcher("favorite_kept_undo", 29, |cx| {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let (app, window) = launcher(cx, Jev::Off);
        let undone = Arc::new(AtomicUsize::new(0));
        let effect = undone.clone();
        app.update(cx, |app, cx| {
            app.transition_current_view_and_rekey_main_automation_surface(
                AppView::FavoritesBrowseView { filter: String::new(), selected_index: 0 },
            );
            app.filter_text.clear();
            app.one_window_done_undoable("star", "Moved a favorite", Box::new(move |_, _| {
                effect.fetch_add(1, Ordering::SeqCst);
            }), cx);
        });
        mount_launcher(cx, window, &app);
        let undo_hint = |cx: &mut gpui::TestAppContext| {
            app.update(cx, |app, cx| {
                let info = app.main_window_footer_config_with_cx(Some(cx))
                    .and_then(|footer| footer.left_info);
                info.map(|info| (info.action, info.keycap))
            })
        };
        type_into_launcher(cx, window, &app, "pending text");
        assert_eq!(undo_hint(cx), Some((None, None)), "typing must not advertise the kept-change shortcut");
        cx.dispatch_keystroke(window, gpui::Keystroke::parse("cmd-z").unwrap());
        wait(cx, 20);
        assert_eq!(undone.load(Ordering::SeqCst), 0, "nonempty input keeps its own text Undo");
        type_into_launcher(cx, window, &app, "");
        assert_eq!(undo_hint(cx), Some((Some(FooterAction::UndoLast), Some("⌘Z".to_string()))));
        cx.dispatch_keystroke(window, gpui::Keystroke::parse("cmd-z").unwrap());
        wait(cx, 20);
        assert_eq!(undone.load(Ordering::SeqCst), 1, "the Favorites input reaches its kept Undo");
        assert_eq!(undo_hint(cx), Some((None, None)), "consumed Undo leaves only its notice");
        cx.dispatch_keystroke(window, gpui::Keystroke::parse("cmd-z").unwrap());
        wait(cx, 20);
        assert_eq!(undone.load(Ordering::SeqCst), 1, "the reducer consumes the callback once");
    });
}

#[test]
fn favorites_resolve_saved_source_before_filtering_display_metadata() {
    in_launcher("favorite_source_metadata", 17, |cx| {
        let (app, _) = launcher(cx, Jev::Off);
        cx.update(|cx| {
            app.update(cx, |app, _| {
                let mut script = (*fixture_command("Release Preview", "Run")).clone();
                script.path = "/fixture/alpha/run.ts".into();
                script.description = Some("Prepare deployment".into());
                app.scripts = vec![Arc::new(script)];
                app.scriptlets.clear();
                assert!(app.favorite_filter_matches("/fixture/alpha/run.ts", "Release Preview"));
                assert!(app.favorite_filter_matches("/fixture/alpha/run.ts", "deployment"));
                assert!(!app.favorite_filter_matches("/fixture/missing/run.ts", "Release Preview"));
            });
        });
    });
}

#[test]
fn favorites_copy_links_bind_sources_and_ambiguous_or_withdrawn_runs_fail() {
    in_launcher("favorite_source_actions", 23, |cx| {
        let (app, window) = launcher(cx, Jev::Off);
        cx.update(|cx| {
            window
                .update(cx, |_, window, cx| {
                    app.update(cx, |app, cx| {
                        let mut a = (*fixture_command("Duplicate", "Run")).clone();
                        a.path = "/fixture/alpha/run.ts".into();
                        let mut b = a.clone();
                        b.path = "/fixture/beta/run.ts".into();
                        let expected =
                            crate::config::command_id_to_deeplink(&b.source_command_id()).unwrap();
                        app.scripts = vec![Arc::new(a), Arc::new(b)];
                        app.scriptlets.clear();
                        assert_eq!(
                            app.favorite_deeplink("/fixture/beta/run.ts"),
                            Some(expected)
                        );
                        assert!(app.favorite_deeplink("Duplicate").is_none());
                        assert!(app.run_favorite("Duplicate", window, cx).is_err());
                        let mut replacement =
                            (*fixture_command("/fixture/withdrawn.ts", "Run")).clone();
                        replacement.path = "/fixture/replacement.ts".into();
                        app.scripts = vec![Arc::new(replacement)];
                        assert!(app.favorite_deeplink("/fixture/withdrawn.ts").is_none());
                        assert!(app
                            .run_favorite("/fixture/withdrawn.ts", window, cx)
                            .is_err());
                    })
                })
                .expect("the favorite test window")
        });
    });
}
