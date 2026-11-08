use super::*;

fn process(pid: u32, name: &str) -> crate::process_manager::ProcessInfo {
    crate::process_manager::ProcessInfo {
        pid,
        model_pid: None,
        model_group_instance: None,
        script_path: format!("/fixture/{name}.ts"),
        started_at: chrono::DateTime::from_timestamp(1, 0).unwrap(),
    }
}

#[test]
fn process_footer_describes_only_the_selected_visible_process() {
    in_launcher("process_footer_selection", 31, |cx| {
        let (app, _) = launcher(cx, Jev::Off);
        app.update(cx, |app, cx| {
            app.cached_processes = vec![
                process(2_000_000_001, "alpha"),
                process(2_000_000_002, "beta"),
            ];
            for (filter, selected, enabled) in [
                ("", 0, true),
                ("beta", 0, true),
                ("beta", 1, false),
                ("unmatched", 0, false),
            ] {
                app.transition_current_view_and_rekey_main_automation_surface(
                    AppView::ProcessManagerView {
                        filter: filter.into(),
                        selected_index: selected,
                    },
                );
                let footer = app.main_window_footer_config_with_cx(Some(cx)).unwrap();
                let run = footer.buttons.iter().find(|b| b.action == FooterAction::Run).unwrap();
                assert_eq!(run.enabled, enabled, "filter={filter:?}, selected={selected}");
                assert_eq!(run.label.as_ref(), if enabled { "Stop" } else { "No selection" });
            }
        });
    });
}

#[test]
fn process_keyboard_and_footer_stop_their_visible_pid_and_empty_footer_does_nothing() {
    in_launcher("process_stop_entry_paths", 37, |cx| {
        let (app, window) = launcher(cx, Jev::Off);
        app.update(cx, |app, _| {
            app.cached_processes = vec![
                process(2_000_000_001, "alpha"),
                process(2_000_000_002, "beta"),
            ];
            app.transition_current_view_and_rekey_main_automation_surface(
                AppView::ProcessManagerView { filter: String::new(), selected_index: 0 },
            );
        });
        mount_launcher(cx, window, &app);
        let last_notice = |cx: &mut gpui::TestAppContext| {
            app.update(cx, |app, _| app.one_window.ledger().last().map(|entry| entry.title.clone()))
        };
        let notice_revision = |cx: &mut gpui::TestAppContext| {
            app.update(cx, |app, cx| app.one_window_automation_snapshot(cx)["noticeRevision"].as_u64().unwrap())
        };
        let initial_revision = notice_revision(cx);
        type_into_launcher(cx, window, &app, "alpha");
        cx.dispatch_keystroke(window, gpui::Keystroke::parse("enter").unwrap());
        wait(cx, 20);
        assert_eq!(last_notice(cx).as_deref(), Some("Failed to stop PID 2000000001"));
        assert_eq!(notice_revision(cx), initial_revision + 1);

        let footer = |cx: &mut gpui::TestAppContext| {
            cx.update(|cx| window.update(cx, |_, window, cx| {
                app.update(cx, |app, cx| {
                    app.dispatch_main_window_footer_action(FooterAction::Run, window, cx, "process_test");
                });
            }).unwrap());
            wait(cx, 20);
        };
        type_into_launcher(cx, window, &app, "beta");
        footer(cx);
        assert_eq!(last_notice(cx).as_deref(), Some("Failed to stop PID 2000000002"),
            "the footer reaches the guarded stop owner for the filtered PID, never a launcher row");
        assert_eq!(notice_revision(cx), initial_revision + 2, "a fresh response is observable even when its text repeats");

        type_into_launcher(cx, window, &app, "unmatched");
        let before = app.update(cx, |app, _| app.one_window.ledger().entries().len());
        footer(cx);
        let after = app.update(cx, |app, _| app.one_window.ledger().entries().len());
        assert_eq!(before, after, "a disabled footer cannot dispatch or add a notice");
        assert_eq!(last_notice(cx).as_deref(), Some("Failed to stop PID 2000000002"));
        assert_eq!(notice_revision(cx), initial_revision + 2);
        // Neither PID is registered. The manager rejects both before sending signals.
    });
}
