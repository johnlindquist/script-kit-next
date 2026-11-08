use super::*;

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
