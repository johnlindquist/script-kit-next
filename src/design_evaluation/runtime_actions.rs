use super::conversation_fixtures as chat;
use super::runtime::{Evaluator, Mounted, RootOwner, BATCH_STEP_REQUEST_ID_PREFIX};
use crate::protocol::{
    AutomationTargetIdentitySnapshot, AutomationWindowTarget, FixtureControl, FlowFixtureCommand,
    SdkChatFixtureCommand,
};
use crate::AppView;
use anyhow::{ensure, Context as _, Result};
use serde_json::{json, Value};
use std::time::Duration;

struct ActionBaseline {
    identity: AutomationTargetIdentitySnapshot,
    observation: Value,
    windows: std::collections::BTreeSet<(String, u64)>,
    completion: Option<crate::prompt_completion::PromptCompletionBinding>,
    submission_sequence: Option<u64>,
}

impl Evaluator {
    pub(super) fn act(&mut self, request_id: &str, raw: &Value) -> Result<Value> {
        let target: AutomationWindowTarget = serde_json::from_value(raw["target"].clone())?;
        let expected: AutomationTargetIdentitySnapshot =
            serde_json::from_value(raw["expected"].clone())?;
        self.validate_expected(&target, &expected)?;
        // Ordinary GPUI event handling lives on Main, including standalone
        // Notes/Chat. Refuse stale targets before constructing that dispatcher.
        if raw["type"] == "simulateGpuiEvent" && self.main.is_none() {
            self.ensure_main()?;
        }
        let mounted = self.resolve(&target)?.clone();
        let baseline = self.begin_action(&mounted, &target)?;
        let mut reply = match raw["type"].as_str() {
            Some("batch") => self.registered_batch(request_id, &mounted, raw)?,
            Some("simulateGpuiEvent") => self.forward_main(request_id, raw, true)?,
            _ => anyhow::bail!("owned_action_not_permitted"),
        };
        self.drain_sdk_requests()?;
        self.tick(true)?;
        // Dispatch completion is deliberately not advertised as handler activation.
        // Changed state and immutable sink receipts remain the activation evidence.
        if self.resolve(&target).is_ok() {
            reply["targetIdentity"] = serde_json::to_value(self.identity(&target)?)?;
            reply["fixtureObservation"] = self.fixture_observation(&mounted)?;
        }
        let mut receipt = self.finish_action(
            request_id,
            raw["type"].as_str().unwrap_or("action"),
            &mounted,
            &target,
            baseline,
        )?;
        if raw["type"] == "simulateGpuiEvent" {
            receipt.was_deferred = reply["wasDeferred"].as_bool().unwrap_or(false);
            receipt.dispatch_completed = reply["dispatchCompleted"].as_bool().unwrap_or(false);
        }
        if reply["success"] == false
            && matches!(receipt.effect, crate::protocol::ObservedEffect::NoOp { .. })
        {
            let code = reply["results"]
                .as_array()
                .and_then(|results| {
                    results
                        .iter()
                        .find_map(|result| result["error"]["code"].as_str())
                })
                .or_else(|| reply["errorCode"].as_str())
                .unwrap_or("action_failed");
            receipt.effect = crate::protocol::ObservedEffect::Refused { code: code.into() };
            receipt.dispatch_completed = false;
        }
        reply["actionReceipt"] = serde_json::to_value(receipt)?;
        Ok(reply)
    }

    pub(super) fn drain_sdk_requests(&mut self) -> Result<()> {
        let Some(main) = self.main.clone() else {
            return Ok(());
        };
        let mut cx = self.cx.app.borrow_mut();
        let prompt = match &main.read(&cx).current_view {
            AppView::ChatPrompt { entity, .. } => entity.clone(),
            _ => return Ok(()),
        };
        if let Some(control) = self.sdk_controls.get_mut("main") {
            chat::drain_sdk_chat_fixture(&prompt, control, &mut cx)?;
        }
        Ok(())
    }

    pub(super) fn fixture_control(
        &mut self,
        request_id: &str,
        target: &AutomationWindowTarget,
        expected: &AutomationTargetIdentitySnapshot,
        control: FixtureControl,
    ) -> Result<Value> {
        self.validate_expected(target, expected)?;
        let mounted = self.resolve(target)?.clone();
        let baseline = self.begin_action(&mounted, target)?;
        let mut explicit_observation = None;
        match control {
            FixtureControl::Search(command) => {
                explicit_observation = Some(self.search_fixture_control(&mounted, command)?);
            }
            FixtureControl::Flow(command) => {
                let RootOwner::Main(main) = &mounted.owner else {
                    anyhow::bail!("flow_host_required");
                };
                let (session_id, action) = match command {
                    FlowFixtureCommand::Submit { session_id, text } => {
                        (session_id, chat::FlowFixtureAction::Submit { text })
                    }
                    FlowFixtureCommand::Retry { session_id } => {
                        (session_id, chat::FlowFixtureAction::Retry)
                    }
                    FlowFixtureCommand::Stop { session_id } => {
                        (session_id, chat::FlowFixtureAction::Stop)
                    }
                    FlowFixtureCommand::Background { session_id } => {
                        (session_id, chat::FlowFixtureAction::Background)
                    }
                    FlowFixtureCommand::Resume { session_id } => {
                        (session_id, chat::FlowFixtureAction::Resume)
                    }
                    FlowFixtureCommand::EmitText {
                        session_id,
                        message_id,
                        text,
                    } => (
                        session_id,
                        chat::FlowFixtureAction::Text {
                            expected_message_id: message_id,
                            text,
                        },
                    ),
                    FlowFixtureCommand::Complete {
                        session_id,
                        message_id,
                    } => (
                        session_id,
                        chat::FlowFixtureAction::Complete {
                            expected_message_id: message_id,
                        },
                    ),
                    FlowFixtureCommand::Fail {
                        session_id,
                        message_id,
                    } => (
                        session_id,
                        chat::FlowFixtureAction::Fail {
                            expected_message_id: message_id,
                        },
                    ),
                };
                mounted
                    .handle
                    .update(&mut **self.cx.app.borrow_mut(), |_, window, cx| {
                        main.update(cx, |main, cx| {
                            ensure!(
                                main.conversations
                                    .flow_sessions
                                    .iter()
                                    .any(|(meta, _)| meta.id == session_id),
                                "flow_session_missing"
                            );
                            main.drive_flow_fixture(session_id, action, window, cx)
                        })
                    })??;
            }
            FixtureControl::SdkChat(command) => {
                let RootOwner::Main(main) = &mounted.owner else {
                    anyhow::bail!("sdk_chat_host_required");
                };
                let mut cx = self.cx.app.borrow_mut();
                let AppView::ChatPrompt { entity, .. } = &main.read(&cx).current_view else {
                    anyhow::bail!("sdk_chat_not_mounted");
                };
                let prompt = entity.clone();
                let control = self
                    .sdk_controls
                    .get_mut(&mounted.info.id)
                    .context("sdk_fixture_control_missing")?;
                let action = match command {
                    SdkChatFixtureCommand::Submit { text } => {
                        chat::SdkChatFixtureAction::Submit(text)
                    }
                    SdkChatFixtureCommand::Retry {} => chat::SdkChatFixtureAction::Retry,
                    SdkChatFixtureCommand::Stop {} => chat::SdkChatFixtureAction::Stop,
                    SdkChatFixtureCommand::EmitText { message_id, text } => {
                        chat::SdkChatFixtureAction::Text { message_id, text }
                    }
                    SdkChatFixtureCommand::Complete { message_id } => {
                        chat::SdkChatFixtureAction::Complete { message_id }
                    }
                    SdkChatFixtureCommand::Fail { message_id } => {
                        chat::SdkChatFixtureAction::Fail { message_id }
                    }
                };
                chat::drive_sdk_chat_fixture(&prompt, control, action, &mut cx)?;
            }
            FixtureControl::OneWindow(
                crate::protocol::OneWindowFixtureCommand::ObserveUnchangedPermissionRequest {},
            ) => {
                ensure!(
                    mounted.fixture_id == "main.launcher-basics",
                    "launcher_permissions_fixture_required"
                );
                let kind = crate::permissions_wizard::PermissionKind::ScreenRecording;
                // Process-local facts in this owned evaluator only, never TCC.
                crate::permissions::record(
                    kind,
                    crate::platform::permiso_detect::PermissionStatus::Denied,
                );
                crate::permissions::note_requested(kind);
            }
            FixtureControl::OneWindow(
                crate::protocol::OneWindowFixtureCommand::ReportScriptFailure {},
            ) => {
                ensure!(
                    mounted.fixture_id == "main.launcher-ready",
                    "launcher_fixture_required"
                );
                let RootOwner::Main(main) = &mounted.owner else {
                    anyhow::bail!("launcher_main_required")
                };
                let path = self.bootstrap.root.join("scripts/Fixture Failure.ts");
                crate::runtime_policy::owned_evaluation()
                    .context("owned_storage_required")?
                    .require_owned_path(&path)?;
                use std::io::Write as _;
                std::fs::File::create_new(&path)?
                    .write_all(b"throw new Error('Fixture example failed');\n")?;
                main.update(&mut **self.cx.app.borrow_mut(), |app, cx| {
                    app.handle_prompt_message(
                        crate::PromptMessage::ScriptError {
                            error_message: "Fixture example failed".into(),
                            stderr_output: None,
                            exit_code: Some(1),
                            stack_trace: None,
                            script_path: path.to_string_lossy().into_owned(),
                            suggestions: Vec::new(),
                        },
                        cx,
                    )
                });
            }
            FixtureControl::OneWindow(crate::protocol::OneWindowFixtureCommand::DetachedTray {
                title,
                expected_menu,
            }) => {
                ensure!(
                    mounted.fixture_id == "main.launcher-ready"
                        && self.cx.owned_hidden_observation().installed,
                    "owned_launcher_required"
                );
                let RootOwner::Main(main) = &mounted.owner else {
                    anyhow::bail!("owned_main_required")
                };
                let (mut report, selection) = {
                    let cx = self.cx.app.borrow();
                    let app = main.read(&cx);
                    ensure!(
                        app.main_services.owned_sources().is_some(),
                        "owned_sources_required"
                    );
                    crate::tray::owned_menu::observe(
                        &app.config,
                        title.as_deref(),
                        expected_menu.as_deref(),
                    )?
                };
                use crate::tray::TrayMenuAction as Action;
                let boundary = match selection {
                    None => "native menu readback",
                    Some(Action::OpenAbout) => {
                        let idle = std::sync::Arc::new(std::sync::RwLock::new(
                            crate::updates::UpdateState::Idle,
                        ));
                        main.update(&mut **self.cx.app.borrow_mut(), |app, cx| {
                            app.open_about_surface(idle, cx)
                        });
                        "About view; no native activation"
                    }
                    Some(Action::OpenAgentChat) => {
                        main.update(&mut **self.cx.app.borrow_mut(), |app, cx| {
                            app.mark_opened_directly("tray");
                            app.one_window_open_chat(
                                crate::one_window::chat_entry::ChatEntry::quick(),
                                cx,
                            );
                        });
                        "quick chat view; no message sent"
                    }
                    Some(Action::OpenNotes) => {
                        mounted.handle.update(
                            &mut **self.cx.app.borrow_mut(),
                            |_, window, cx| {
                                main.update(cx, |app, cx| {
                                    app.open_note_in_editor(
                                        crate::notes::NoteTarget::Today,
                                        crate::DayPageBack::Leave,
                                        window,
                                        cx,
                                    )
                                })
                            },
                        )??;
                        "Today in the note editor; no desktop window shown"
                    }
                    Some(Action::ReloadScripts) => {
                        main.update(
                            &mut **self.cx.app.borrow_mut(),
                            super::everyday::reload_owned_scripts,
                        )?;
                        "owned script folder re-read; inspect results to verify indexing"
                    }
                    Some(Action::OpenCurrentAppCommands | Action::OpenScriptKit) => {
                        "native menu event only; no foreground app inspected or activated"
                    }
                    Some(_) => anyhow::bail!("unexpected_owned_tray_action"),
                };
                report["boundary"] = json!(boundary);
                explicit_observation = Some(report);
            }
            FixtureControl::OneWindow(crate::protocol::OneWindowFixtureCommand::CheckSnippet {
                fragments,
            }) => {
                ensure!(
                    matches!(
                        mounted.fixture_id.as_str(),
                        "main.launcher-ready" | "main.clipboard-history"
                    ) && self.cx.owned_hidden_observation().installed,
                    "owned_snippet_workspace_required"
                );
                explicit_observation = Some(super::everyday::check_snippet(fragments)?);
            }
            FixtureControl::Theme(command) => {
                ensure!(
                    mounted.fixture_id == "main.theme-chooser",
                    "theme_chooser_fixture_required"
                );
                let RootOwner::Main(main) = &mounted.owner else {
                    anyhow::bail!("theme_chooser_host_required");
                };
                ensure!(
                    matches!(
                        &main.read(&self.cx.app.borrow()).current_view,
                        AppView::ThemeChooserView { .. }
                    ),
                    "theme_chooser_not_mounted"
                );
                explicit_observation = Some(
                    self.theme_fixture
                        .control(command, &mut self.cx.app.borrow_mut())?,
                );
            }
            FixtureControl::OneWindow(
                crate::protocol::OneWindowFixtureCommand::HandoffRecipient {},
            ) => {
                crate::mcp_protocol::bridge::handoff::fixture_peer().map_err(anyhow::Error::msg)?;
            }
            FixtureControl::OneWindow(
                crate::protocol::OneWindowFixtureCommand::HandoffAnswer {},
            ) => {
                explicit_observation = Some(
                    crate::mcp_protocol::bridge::handoff::fixture_answer()
                        .map_err(anyhow::Error::msg)?,
                );
            }
            FixtureControl::OneWindow(crate::protocol::OneWindowFixtureCommand::CursorBegin {
                hands_free,
                in_kit,
                recoverable_sample,
            }) => {
                let RootOwner::Main(main) = &mounted.owner else {
                    anyhow::bail!("main_window_required")
                };
                main.update(&mut **self.cx.app.borrow_mut(), |app, cx| {
                    app.cursor_fixture_begin(hands_free, in_kit, recoverable_sample, cx)
                })?;
            }
            FixtureControl::OneWindow(crate::protocol::OneWindowFixtureCommand::CursorFinal {
                words,
            }) => {
                let RootOwner::Main(main) = &mounted.owner else {
                    anyhow::bail!("main_window_required")
                };
                main.update(&mut **self.cx.app.borrow_mut(), |app, cx| {
                    app.cursor_fixture_final(words, cx)
                })?;
            }
            FixtureControl::OneWindow(
                crate::protocol::OneWindowFixtureCommand::TypeChatAtCadence { interval_ms },
            ) => {
                explicit_observation = Some(self.paced_chat_keys(
                    request_id,
                    target,
                    expected,
                    &mounted,
                    interval_ms,
                )?);
            }
            FixtureControl::OneWindow(
                crate::protocol::OneWindowFixtureCommand::FinishAppIndex {},
            ) => {
                ensure!(
                    mounted.fixture_id == "main.launcher-cold",
                    "cold_catalogue_fixture_required"
                );
                let RootOwner::Main(main) = &mounted.owner else {
                    anyhow::bail!("launcher_main_required")
                };
                let path = self.bootstrap.root.join("superwhisper.app");
                main.update(
                    &mut **self.cx.app.borrow_mut(),
                    |app, cx| -> anyhow::Result<()> {
                        ensure!(
                            app.main_services.owned_sources().is_some()
                                && !app.apps.iter().any(|a| a.path == path),
                            "not_a_pending_fixture_catalogue"
                        );
                        let mut apps = app.apps.clone();
                        apps.push(crate::app_launcher::AppInfo {
                            name: "superwhisper".into(),
                            path,
                            bundle_id: None,
                            icon: None,
                        });
                        // Two newly indexed same-name apps with different paths compete
                        // for the exact word in the chat aim regression. Only fixture data
                        // is synthetic; ranking, publication and activation are production.
                        if let Some(root) = apps
                            .last()
                            .and_then(|a| a.path.parent())
                            .map(std::path::Path::to_path_buf)
                        {
                            for parent in ["personal", "work"] {
                                apps.push(crate::app_launcher::AppInfo {
                                    name: "chat".into(),
                                    path: root.join(parent).join("chat.app"),
                                    bundle_id: None,
                                    icon: None,
                                });
                            }
                        }
                        app.commit_main_menu_results_refresh("apps", None, cx, |app, cx| {
                            app.complete_root_app_catalog(apps, std::time::Duration::ZERO, cx);
                            true
                        });
                        Ok(())
                    },
                )?;
            }
            FixtureControl::OneWindow(
                crate::protocol::OneWindowFixtureCommand::ObserveAccessibility { granted },
            ) => {
                ensure!(
                    mounted.fixture_id == "main.launcher-basics",
                    "launcher_permissions_fixture_required"
                );
                let RootOwner::Main(main) = &mounted.owner else {
                    anyhow::bail!("launcher_main_required")
                };
                main.update(
                    &mut **self.cx.app.borrow_mut(),
                    |app, cx| -> anyhow::Result<()> {
                        let crate::MainServices::OwnedFixtures(sources) = &mut app.main_services
                        else {
                            anyhow::bail!("owned_permissions_required")
                        };
                        let pair = std::sync::Arc::make_mut(sources)
                            .permissions
                            .iter_mut()
                            .find(|(k, _)| {
                                *k == crate::permissions_wizard::PermissionKind::Accessibility
                            })
                            .context("accessibility_fixture_absent")?;
                        pair.1 = if granted {
                            crate::platform::permiso_detect::PermissionStatus::Authorized
                        } else {
                            crate::platform::permiso_detect::PermissionStatus::Denied
                        };
                        // Only the detector changed. The launcher's regular poll observes it.
                        let _ = cx;
                        Ok(())
                    },
                )?;
            }
            FixtureControl::OneWindow(
                crate::protocol::OneWindowFixtureCommand::ShortcutOutside {},
            ) => {
                let RootOwner::Main(main) = &mounted.owner else {
                    anyhow::bail!("main_window_required")
                };
                main.update(&mut **self.cx.app.borrow_mut(), |app, cx| {
                    app.prepare_shortcut_launcher(cx)
                });
            }
            FixtureControl::OneWindow(crate::protocol::OneWindowFixtureCommand::TalkTo {
                destination,
            }) => {
                let RootOwner::Main(main) = &mounted.owner else {
                    anyhow::bail!("one_window_host_required");
                };
                let dest = match destination {
                    crate::protocol::OneWindowTalkDestination::Chat => sk_one_window::Dest::Chat,
                    crate::protocol::OneWindowTalkDestination::Note => sk_one_window::Dest::Note,
                };
                main.update(&mut **self.cx.app.borrow_mut(), |app, cx| {
                    app.one_window_talk_began(false, Some(dest), cx)
                });
            }
            FixtureControl::OneWindow(crate::protocol::OneWindowFixtureCommand::Summon {}) => {
                let RootOwner::Main(main) = &mounted.owner else {
                    anyhow::bail!("one_window_host_required");
                };
                main.update(&mut **self.cx.app.borrow_mut(), |app, cx| {
                    app.one_window_summon(cx)
                });
            }
            FixtureControl::OneWindow(crate::protocol::OneWindowFixtureCommand::FocusWindow {
                app: name,
                title,
            }) => {
                let RootOwner::Main(main) = &mounted.owner else {
                    anyhow::bail!("one_window_host_required");
                };
                let app = crate::frontmost_app_tracker::TrackedApp {
                    pid: 0,
                    bundle_id: String::new(),
                    name,
                    window_title: Some(title),
                };
                main.update(&mut **self.cx.app.borrow_mut(), |view, cx| {
                    view.focus_front_window(&app, cx)
                });
            }
            FixtureControl::Fault {
                operation: crate::protocol::ThemeFaultOperation::SuppressThemeNotification,
                target: fault_target,
            } => {
                let fault = self.resolve(&fault_target)?;
                crate::windows::automation_runtime_handles::suppress_next_theme_notification(
                    &fault.info.id,
                    fault.info.generation.context("fault_generation_missing")?,
                )?;
                explicit_observation = Some(json!({"suppressed":fault_target}));
            }
        }
        self.tick(true)?;
        let observation = match explicit_observation {
            Some(observation) => observation,
            None => self.fixture_observation(&mounted)?,
        };
        let action_receipt =
            self.finish_action(request_id, "fixtureControl", &mounted, target, baseline)?;
        Ok(
            json!({"operation":"fixtureControl","ok":true,"target":self.identity(target)?,
            "observation":observation,"actionReceipt":action_receipt}),
        )
    }

    fn main_batch_command(
        &mut self,
        request_id: &str,
        mounted: &Mounted,
        command: &crate::protocol::BatchCommand,
        expected: &AutomationTargetIdentitySnapshot,
        timeout: Duration,
    ) -> Result<Option<String>> {
        let RootOwner::Main(main) = &mounted.owner else {
            anyhow::bail!("main_owner_required");
        };
        let handled = crate::windows::with_runtime_window_dispatch(mounted.handle, || {
            mounted
                .handle
                .update(&mut **self.cx.app.borrow_mut(), |_, window, cx| {
                    let actual = Self::snapshot_for(mounted, window, cx)?;
                    crate::validate_gpui_expected_identity(expected, &actual)
                        .map_err(anyhow::Error::msg)?;
                    main.update(cx, |app, cx| match command {
                        crate::protocol::BatchCommand::SelectBySemanticId {
                            semantic_id,
                            submit,
                        } => super::main_fixtures::select_main_overlay_element(
                            app,
                            semantic_id,
                            *submit,
                            window,
                            cx,
                        ),
                        _ => Ok(false),
                    })
                })
        })??;
        if handled {
            return Ok(match command {
                crate::protocol::BatchCommand::SelectBySemanticId { semantic_id, .. } => {
                    Some(semantic_id.clone())
                }
                _ => None,
            });
        }
        if let crate::protocol::BatchCommand::SelectBySemanticId {
            semantic_id,
            submit,
        } = command
        {
            let app_cx = self.cx.app.borrow().to_async();
            let selected = app_cx.update(|cx| {
                let actual = mounted
                    .handle
                    .update(cx, |_, window, cx| Self::snapshot_for(mounted, window, cx))??;
                crate::validate_gpui_expected_identity(expected, &actual)
                    .map_err(anyhow::Error::msg)?;
                crate::windows::with_runtime_window_dispatch(mounted.handle, || {
                    crate::apply_registered_root_layer_selection(
                        &mounted.info,
                        semantic_id,
                        *submit,
                        cx,
                    )
                })
            })?;
            if selected.is_some() {
                return Ok(selected);
            }
        }
        // Direct batch commands must not activate controls below a modal Root
        // layer. Real GPUI keys continue through the actual modal focus route.
        let covered = mounted
            .handle
            .update(&mut **self.cx.app.borrow_mut(), |_, window, cx| {
                !gpui_component::Root::read(window, cx)
                    .layer_snapshot(cx)
                    .dialogs
                    .is_empty()
            })?;
        ensure!(!covered, "covered_by_root_dialog");
        let request = json!({"type":"batch","requestId":request_id,"target":Self::instance(mounted)?,
            "expected":expected,"commands":[command],"options":{"stopOnError":true,"timeout":timeout.as_millis() as u64}});
        let reply = self.forward_main(request_id, &request, true)?;
        let entry: crate::protocol::BatchResultEntry = serde_json::from_value(
            reply["results"]
                .as_array()
                .and_then(|results| results.first())
                .context("main_batch_step_result_missing")?
                .clone(),
        )?;
        if !entry.success {
            return Err(entry.error.context("main_batch_step_error_missing")?.into());
        }
        Ok(entry.value)
    }

    fn registered_batch(
        &mut self,
        request_id: &str,
        mounted: &Mounted,
        raw: &Value,
    ) -> Result<Value> {
        let commands: Vec<crate::protocol::BatchCommand> =
            serde_json::from_value(raw["commands"].clone())?;
        let expected: AutomationTargetIdentitySnapshot =
            serde_json::from_value(raw["expected"].clone())?;
        ensure!(commands.len() <= 256, "batch_command_limit");
        let options = raw.get("options").cloned().unwrap_or_else(|| json!({}));
        let stop_on_error = options["stopOnError"].as_bool().unwrap_or(true);
        let timeout = Duration::from_millis(options["timeout"].as_u64().unwrap_or(5_000));
        ensure!(
            timeout <= Duration::from_millis(self.bootstrap.limits.max_lifetime_ms),
            "batch_timeout_exceeds_session_limit"
        );
        let started = std::time::Instant::now();
        ensure!(
            mounted.info.generation.is_some(),
            "window_generation_missing"
        );
        let target = Self::instance(mounted)?;
        let mut results = Vec::with_capacity(commands.len());
        let mut failed_at = None;
        for (index, command) in commands.iter().enumerate() {
            let command_started = std::time::Instant::now();
            let name = serde_json::to_value(command)?["type"]
                .as_str()
                .unwrap_or("unknown")
                .to_owned();
            let result = (|| -> Result<Option<String>> {
                ensure!(started.elapsed() < timeout, "batch_timeout");
                self.validate_expected(&target, &expected)?;
                if let crate::protocol::BatchCommand::WaitFor {
                    condition,
                    timeout: wait_timeout,
                    poll_interval,
                } = command
                {
                    let step_id = format!("{BATCH_STEP_REQUEST_ID_PREFIX}{index}:{request_id}");
                    let remaining = timeout.saturating_sub(started.elapsed()).as_millis() as u64;
                    let request = json!({"type":"waitFor","requestId":step_id,"target":target,
                        "condition":condition,"timeout":wait_timeout.unwrap_or(5_000).min(remaining),"pollInterval":poll_interval.unwrap_or(25)});
                    let response = self.wait_registered(&step_id, mounted, &request)?;
                    if response["success"] != true {
                        let error: crate::protocol::TransactionError =
                            serde_json::from_value(response["error"].clone())?;
                        return Err(error.into());
                    }
                    return Ok(None);
                }
                if matches!(mounted.owner, RootOwner::Main(_)) {
                    // Main's transaction transport rejects any reused ID, even
                    // after completion. Each internal step owns a distinct reply.
                    let step_id = format!("{BATCH_STEP_REQUEST_ID_PREFIX}{index}:{request_id}");
                    return self.main_batch_command(
                        &step_id,
                        mounted,
                        command,
                        &expected,
                        timeout.saturating_sub(started.elapsed()),
                    );
                }
                crate::windows::with_runtime_window_dispatch(mounted.handle, || {
                    crate::apply_registered_surface_command(
                        &mounted.info,
                        command,
                        &mut self.cx.app.borrow_mut(),
                    )
                })
            })();
            let success = result.is_ok();
            let (value, error) = match result {
                Ok(value) => (value, None),
                Err(error) => (
                    None,
                    Some(
                        error
                            .downcast_ref::<crate::protocol::TransactionError>()
                            .cloned()
                            .unwrap_or_else(|| {
                                crate::protocol::TransactionError::action_failed(error.to_string())
                            }),
                    ),
                ),
            };
            if !success && failed_at.is_none() {
                failed_at = Some(index);
            }
            results.push(crate::protocol::BatchResultEntry {
                index,
                success,
                command: name,
                elapsed: Some(command_started.elapsed().as_millis() as u64),
                value,
                error,
            });
            self.drain_sdk_requests()?;
            self.tick(true)?;
            if !success && stop_on_error {
                break;
            }
        }
        serde_json::to_value(crate::protocol::Message::batch_result(
            request_id.into(),
            failed_at.is_none(),
            results,
            failed_at,
            started.elapsed().as_millis() as u64,
        ))
        .map_err(Into::into)
    }

    fn begin_action(
        &mut self,
        mounted: &Mounted,
        target: &AutomationWindowTarget,
    ) -> Result<ActionBaseline> {
        let completion = match &mounted.owner {
            RootOwner::Main(main) => main.read(&self.cx.app.borrow()).prompt_completion.clone(),
            _ => None,
        };
        let submission_sequence = completion.as_ref().and_then(|binding| {
            binding
                .observation()
                .receipt
                .map(|receipt| receipt.sequence)
        });
        Ok(ActionBaseline {
            identity: self.identity(target)?,
            observation: self.fixture_observation(mounted)?,
            windows: self
                .mounted
                .values()
                .filter_map(|window| {
                    window
                        .info
                        .generation
                        .map(|generation| (window.info.id.clone(), generation))
                })
                .collect(),
            completion,
            submission_sequence,
        })
    }

    fn finish_action(
        &mut self,
        request_id: &str,
        operation: &str,
        mounted: &Mounted,
        target: &AutomationWindowTarget,
        baseline: ActionBaseline,
    ) -> Result<crate::protocol::ScopedActionReceipt> {
        use crate::protocol::ObservedEffect;
        let after = if self.resolve(target).is_ok() {
            Some(self.identity(target)?)
        } else {
            None
        };
        let observation = if after.is_none() && matches!(mounted.owner, RootOwner::Main(_)) {
            Value::Null
        } else {
            self.fixture_observation(mounted)?
        };
        let mut delivered = None;
        if let Some(binding) = baseline.completion {
            if let Some(receipt) = binding.observation().receipt {
                if Some(receipt.sequence) != baseline.submission_sequence {
                    delivered = Some(ObservedEffect::SubmissionDelivered {
                        owner: mounted.info.id.clone(),
                        receipt_id: format!(
                            "{}:{}:{}",
                            receipt.prompt.id, receipt.prompt.generation, receipt.sequence
                        ),
                        prompt_instance_id: format!(
                            "{}:{}",
                            receipt.prompt.id, receipt.prompt.generation
                        ),
                        delivery_count: receipt.sequence,
                    });
                }
            }
        }
        if delivered.is_none() {
            for field in ["deliveredActionIds", "acceptedRequests", "completedActions"] {
                let before_count = baseline.observation[field].as_array().map_or(0, Vec::len);
                if let Some(values) = observation[field]
                    .as_array()
                    .filter(|values| values.len() > before_count)
                {
                    if let Some(id) = values.last().and_then(Value::as_str) {
                        delivered = Some(ObservedEffect::SubmissionDelivered {
                            owner: mounted.info.id.clone(),
                            receipt_id: id.into(),
                            prompt_instance_id: format!(
                                "{}:{}",
                                mounted.info.id,
                                baseline.identity.window_generation.unwrap_or(0)
                            ),
                            delivery_count: values.len() as u64,
                        });
                    }
                }
            }
        }
        if delivered.is_none()
            && ["completed", "actionCompleted"]
                .iter()
                .any(|field| observation[*field] == true && baseline.observation[*field] != true)
        {
            delivered = Some(ObservedEffect::SubmissionDelivered {
                owner: mounted.info.id.clone(),
                receipt_id: format!(
                    "{}:{}:completion",
                    mounted.info.id,
                    baseline.identity.window_generation.unwrap_or(0)
                ),
                prompt_instance_id: format!(
                    "{}:{}",
                    mounted.info.id,
                    baseline.identity.window_generation.unwrap_or(0)
                ),
                delivery_count: 1,
            });
        }
        let effect = if let Some(delivered) = delivered {
            delivered
        } else if after.is_none() {
            if mounted.info.parent_window_id.is_some() {
                ObservedEffect::PopupClosed {
                    target: target.clone(),
                }
            } else {
                ObservedEffect::RootClosed {
                    target: target.clone(),
                }
            }
        } else if let Some(opened) = self.mounted.values().find(|window| {
            window.info.parent_window_id.as_deref() == Some(&mounted.info.id)
                && window.info.generation.is_some_and(|generation| {
                    !baseline
                        .windows
                        .contains(&(window.info.id.clone(), generation))
                })
        }) {
            ObservedEffect::PopupOpened {
                target: Self::instance(opened)?,
            }
        } else if let Some(after) = after.as_ref().filter(|after| {
            after.data_generation != baseline.identity.data_generation
                || after.surface_generation != baseline.identity.surface_generation
                || after.presentation_revision != baseline.identity.presentation_revision
        }) {
            ObservedEffect::StateChanged {
                owner: mounted.info.id.clone(),
                revision: after.data_generation,
            }
        } else {
            ObservedEffect::NoOp {
                reason: "no_owner_change_observed".into(),
            }
        };
        Ok(crate::protocol::ScopedActionReceipt {
            request_id: request_id.into(),
            operation_id: format!("{request_id}:{operation}"),
            before: baseline.identity,
            after,
            dispatch_completed: true,
            was_deferred: false,
            effect,
        })
    }
}
