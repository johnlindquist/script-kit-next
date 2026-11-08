//! A prompt's primary capsule submits its selected value through the prompt's completion owner.

use super::{in_launcher, launcher, Jev};
use crate::footer_popup::FooterAction;
use crate::prompt_completion::PromptCompletionBinding;
use crate::protocol::{Choice, Message};
use crate::AppView;

fn assert_choice_capsule_submits_once(mini: bool) {
    let name = if mini { "mini_footer" } else { "arg_footer" };
    in_launcher(name, 67, move |cx| {
        let (app, window) = launcher(cx, Jev::Off);
        let (sender, receiver) = std::sync::mpsc::sync_channel(8);
        let completion = PromptCompletionBinding::sdk(name.to_string(), Some(sender.clone()));
        cx.update(|cx| {
            window
                .update(cx, |_, window, cx| {
                    app.update(cx, |app, cx| {
                        let choices = vec![
                            Choice::new("Apple".into(), "apple".into()),
                            Choice::new("Banana".into(), "banana".into()),
                            Choice::new("Cherry".into(), "cherry".into()),
                        ];
                        app.current_view = if mini {
                            AppView::MiniPrompt {
                                id: name.to_string(),
                                placeholder: "Pick a fruit".into(),
                                choices,
                            }
                        } else {
                            AppView::ArgPrompt {
                                id: name.to_string(),
                                placeholder: "Pick a fruit".into(),
                                choices,
                                actions: None,
                            }
                        };
                        app.response_sender = Some(sender);
                        app.prompt_completion = Some(completion.clone());
                        app.arg_selected_index = 1;
                        let footer = app.main_window_footer_config_with_cx(Some(cx)).unwrap();
                        assert!(footer.buttons.iter().any(|button| {
                            button.action == FooterAction::Run && button.enabled
                        }));
                        app.dispatch_main_window_footer_action(
                            FooterAction::Run,
                            window,
                            cx,
                            "prompt_footer_test",
                        );
                        let sent = receiver.try_iter().collect::<Vec<_>>();
                        assert!(
                            matches!(sent.as_slice(), [Message::Submit { id, value: Some(value) }]
                                if id == name && value == "banana"),
                            "the capsule must submit the chosen prompt value: {sent:?}"
                        );
                        let receipt = completion.observation().receipt.unwrap();
                        assert_eq!(receipt.sequence, 1);
                        app.dispatch_main_window_footer_action(
                            FooterAction::Run,
                            window,
                            cx,
                            "prompt_footer_repeat_test",
                        );
                        assert!(
                            receiver.try_iter().next().is_none(),
                            "no second SDK delivery"
                        );
                        assert_eq!(completion.observation().receipt, Some(receipt));
                        let completed = completion.observation();
                        let notice_revision =
                            app.one_window_automation_snapshot(cx)["noticeRevision"].clone();
                        // Mini's Enter handler calls this same submission owner directly.
                        app.submit_arg_prompt_from_current_state(name, cx);
                        assert!(
                            receiver.try_iter().next().is_none(),
                            "no repeated SDK value"
                        );
                        assert_eq!(
                            app.one_window_automation_snapshot(cx)["noticeRevision"],
                            notice_revision,
                            "an accepted answer must not turn into a delivery-failure notice"
                        );
                        assert_eq!(completion.observation(), completed);
                    });
                })
                .unwrap();
        });
    });
}

#[test]
fn arg_capsule_submits_the_selected_value_once() {
    assert_choice_capsule_submits_once(false);
}

#[test]
fn mini_capsule_submits_the_selected_value_once() {
    assert_choice_capsule_submits_once(true);
}

#[test]
fn a_prompt_that_cannot_deliver_still_reports_the_failure() {
    in_launcher("prompt_disconnected", 68, |cx| {
        let (app, _window) = launcher(cx, Jev::Off);
        let completion = PromptCompletionBinding::sdk("disconnected".into(), None);
        app.update(cx, |app, cx| {
            app.prompt_completion = Some(completion.clone());
            app.submit_prompt_response("disconnected".into(), Some("apple".into()), cx);
            let observation = completion.observation();
            assert!(!observation.completed);
            assert!(observation.receipt.is_none());
            assert_eq!(
                observation.error,
                Some(crate::prompt_completion::SubmissionError::Disconnected)
            );
            let state = app.one_window_automation_snapshot(cx);
            assert_eq!(state["line"]["failed"], true);
            assert_eq!(
                state["line"]["title"],
                "Couldn't send your answer to the script"
            );
        });
    });
}
