use super::fixture_ids::{main_fixture_ids, MAIN_OVERLAY_FIXTURE_IDS};
use crate::*;
use anyhow::Context as _;

/// Data injection into the real ScriptListApp route; never normal startup followed by clearing.
pub(crate) fn mount_main_fixture(
    app: &mut ScriptListApp,
    id: &str,
    window: &mut Window,
    cx: &mut Context<ScriptListApp>,
) -> anyhow::Result<()> {
    if MAIN_OVERLAY_FIXTURE_IDS.contains(&id) {
        return mount_main_overlay_fixture(app, id, window, cx);
    }
    anyhow::ensure!(
        main_fixture_ids().contains(&id),
        "unknown main fixture: {id}"
    );
    anyhow::ensure!(
        matches!(app.main_services, MainServices::OwnedFixtures(_)),
        "main_fixture_requires_owned_services"
    );
    if let MainServices::OwnedFixtures(sources) = &mut app.main_services {
        let sources = Arc::make_mut(sources);
        sources.root_file_provider_files = None;
        sources.delayed_offline_request =
            (id == "main.script-list-offline-delay").then_some("slack ");
    }
    let scope =
        crate::runtime_policy::owned_evaluation().context("main_fixture_requires_owned_policy")?;
    let root = scope.root();
    scope.require_owned_path(&crate::setup::get_kit_path())?;
    scope.require_owned_path(&dirs::home_dir().context("owned HOME absent")?)?;
    crate::design_evaluation::conversation_fixtures::seed_owned_flow_catalogue()?;
    app.prompt_completion = None;
    app.opened_from_main_menu = true;
    // Mini is entered by the production ~/ trigger. An empty input correctly
    // exits that presentation on the next InputState change notification.
    let initial_filter = if id == "main.file-search-mini" {
        "~/"
    } else {
        ""
    };
    app.filter_text = initial_filter.into();
    app.computed_filter_text = initial_filter.into();
    app.selected_index = 0;
    app.reset_main_menu_selection_intent();
    app.main_window_mode = MainWindowMode::Full;
    app.pending_focus = Some(FocusTarget::MainFilter);
    app.focused_input = FocusedInput::MainFilter;
    app.pending_filter_sync = false;
    app.gpui_input_state
        .update(cx, |input, cx| input.set_value(initial_filter, window, cx));
    let view = match id {
        "main.launcher-basics"
        | "main.launcher-ready"
        | "main.launcher-text-samples"
        | "main.launcher-cold"
        | "main.launcher-reading" => {
            use crate::one_window::subject_tabs::{copy_source, selection_source, window_source};
            use crate::permissions_wizard::PermissionKind;
            use crate::platform::permiso_detect::PermissionStatus;
            use sk_one_window::{window::subject_tabs::TabsEvent, Subject, SubjectKind};
            // Only catalogue and ambient input data are seeded. Filtering, ranking,
            // Return, dispatch, prompts and rendering use the ordinary launcher.
            let samples = id == "main.launcher-text-samples";
            for name in [
                "superwhisper",
                "Superhuman",
                "Google Chrome",
                "Slack",
                "Translate",
                "Open Notes",
            ]
            .into_iter()
            .chain(["Calendar", "Dictionary"].into_iter().filter(|_| samples))
            {
                if id == "main.launcher-cold" && name == "superwhisper" {
                    continue;
                }
                app.apps.push(app_launcher::AppInfo {
                    name: name.into(),
                    path: root.join(format!("{name}.app")),
                    bundle_id: None,
                    icon: None,
                });
            }
            for name in ["Summarize Page", "Slack"] {
                app.scripts.push(Arc::new(scripts::Script {
                    name: name.into(),
                    path: root.join("scripts").join(format!("{name}.ts")),
                    extension: "ts".into(),
                    plugin_id: "owned".into(),
                    ..Default::default()
                }));
            }
            app.root_search
                .install_script_catalogue_candidates(app.scripts.clone().into());
            let MainServices::OwnedFixtures(sources) = &mut app.main_services else {
                unreachable!()
            };
            let sources = Arc::make_mut(sources);
            if id == "main.launcher-reading" {
                sources.delayed_test_readings =
                    ["superwhisper", "what describes the lantern paradox"]
                        .map(|request| {
                            use crate::intent::{
                                Command, CommandKind, Pathway, Plan, Reading, Step,
                            };
                            let ask = Reading {
                                pathway: Pathway::Ask,
                                probability: 0.85,
                                title: if request == "superwhisper" {
                                    "Ask about superwhisper".into()
                                } else {
                                    "Ask about the lantern".into()
                                },
                                steps: vec![Step::Ask {
                                    question: request.into(),
                                    subject: None,
                                }],
                                typed: None,
                                typed_is_proposed: false,
                                missing: None,
                                tip: None,
                            };
                            let (reading, alternatives) = if request == "superwhisper" {
                                (
                                    Reading {
                                        pathway: Pathway::Run,
                                        title: "Open superwhisper".into(),
                                        probability: 0.97,
                                        steps: vec![Step::Command {
                                            command: Command {
                                                id: "app/superwhisper".into(),
                                                name: "superwhisper".into(),
                                                kind: CommandKind::App,
                                                description: String::new(),
                                                plugin: None,
                                                capture_targets: vec![],
                                                code: None,
                                            },
                                        }],
                                        ..ask.clone()
                                    },
                                    vec![ask],
                                )
                            } else {
                                (ask, Vec::new())
                            };
                            Plan {
                                reading,
                                alternatives,
                                request: request.into(),
                                complete: 1.0,
                                reuse: 0.0,
                                ready: true,
                                slots: Default::default(),
                                words: vec![],
                                clauses: vec![],
                                timing: Default::default(),
                            }
                        })
                        .to_vec();
            }
            sources.permissions = PermissionKind::all()
                .iter()
                .map(|&kind| {
                    (
                        kind,
                        if id == "main.launcher-ready"
                            || samples
                            || kind == PermissionKind::Microphone
                        {
                            PermissionStatus::Authorized
                        } else {
                            PermissionStatus::Denied
                        },
                    )
                })
                .collect();
            app.bun_missing = false;
            let window = Subject {
                kind: SubjectKind::Window,
                title: "Example document".into(),
                sub: "Fixture Editor".into(),
                icon: "window".into(),
                ..Default::default()
            };
            app.change_subjects(
                TabsEvent::Open {
                    window: Some(window_source(window, 60_000)),
                    copy: copy_source(
                        if samples {
                            "Cedar\nBirch\n**Cedar**"
                        } else {
                            "Good morning"
                        },
                        if id == "main.launcher-cold" {
                            121_000
                        } else {
                            30_000
                        },
                    )
                    .map(Box::new),
                },
                cx,
            );
            let text = if samples {
                "Cedar\nApple\nCedar"
            } else {
                "how are you?"
            };
            let selection = Subject {
                kind: SubjectKind::Selection,
                title: text.into(),
                sub: "in Fixture Editor".into(),
                icon: "text-cursor".into(),
                ..Default::default()
            };
            if id != "main.launcher-cold" {
                app.change_subjects(TabsEvent::Observe(selection_source(selection, text)), cx);
            }
            prepare_launcher_files(app, root)?;
            if samples {
                // Real stores in the owned runtime only. Neither operation reads the OS clipboard.
                crate::design_evaluation::notes_fixtures::prepare_notes_storage()?;
                scope.require_owned_path(&root.join("clipboard"))?;
                let text = "Launch checklist: review, build, release";
                let entry = crate::clipboard_history::add_entry(
                    text,
                    crate::clipboard_history::ContentType::Text,
                )?;
                anyhow::ensure!(
                    crate::clipboard_history::get_entry_content(&entry).as_deref() == Some(text),
                    "owned_text_sample_unavailable"
                );
                crate::runtime_policy::record_completed_fixture_effect();
            }
            if id == "main.launcher-basics" {
                app.spawn_permission_setup_refresh(cx);
            }
            AppView::ScriptList
        }
        "main.launcher-watch" => {
            #[cfg(feature = "owned-ui-evaluation")]
            start_owned_script_watch(app, cx)?;
            AppView::ScriptList
        }
        "main.subject-tabs" => {
            use crate::one_window::subject_tabs::{copy_source, selection_source, window_source};
            use sk_one_window::{window::subject_tabs::TabsEvent, Event, Subject, SubjectKind};
            let text = "TypeError: Cannot read properties of undefined";
            let win = Subject {
                kind: SubjectKind::Window,
                title: "zsh — ~/projects/site".into(),
                sub: "Ghostty".into(),
                icon: "terminal".into(),
                ..Subject::default()
            };
            let selection = Subject {
                kind: SubjectKind::Selection,
                title: text.into(),
                sub: "in Ghostty".into(),
                icon: "text-cursor".into(),
                ..Subject::default()
            };
            // Seed through the real host: discarding the reducer's WakeAt leaves
            // the observed Enter guard armed until a later input advances the clock.
            app.one_window_handle(
                Event::Notice(sk_one_window::notice::Notice::new(
                    "check",
                    "Added reminder: call mom",
                )),
                cx,
            );
            app.change_subjects(
                TabsEvent::Open {
                    window: Some(window_source(win, 65_000)),
                    copy: copy_source("https://github.com/script-kit/app/pull/412", 40_000)
                        .map(Box::new),
                },
                cx,
            );
            let mut selected = selection_source(selection, text);
            selected.age_ms = 6_000;
            app.change_subjects(TabsEvent::Observe(selected), cx);
            prepare_launcher_files(app, root)?;
            AppView::ScriptList
        }
        "main.script-list"
        | "main.script-list-offline-delay"
        | "main.root-search-frame-stability"
        | "main-search-contract" => {
            if id == "main.root-search-frame-stability" {
                let MainServices::OwnedFixtures(sources) = &mut app.main_services else {
                    unreachable!("owned services checked above");
                };
                let sources = Arc::make_mut(sources);
                // This record must arrive only through the delayed root provider,
                // not through the immediately available recent-file corpus.
                sources.root_file_provider_files = Some(vec![crate::file_search::FileResult {
                    path: root
                        .join("zzqxframeproof-delayed.md")
                        .to_string_lossy()
                        .into_owned(),
                    name: "zzqxframeproof-delayed.md".into(),
                    size: 128,
                    modified: 1_777_593_600,
                    file_type: crate::file_search::FileType::Document,
                }]);
            }
            prepare_launcher_files(app, root)?;
            app.one_window_seed_owned_fixture();
            AppView::ScriptList
        }
        "main.menu-syntax-trigger" | "main.menu-syntax-object" | "main.menu-syntax-history" => {
            if id == "main.menu-syntax-object" {
                crate::design_evaluation::notes_fixtures::prepare_notes_storage()?;
            }
            app.input_history.add_entry(":type:script launch");
            app.input_history.add_entry(":has:menuSyntax");
            AppView::ScriptList
        }
        "main.about" => AppView::About {
            previous: Box::new(AppView::ScriptList),
            state: crate::about::AboutState::new(),
            update_state: Arc::new(std::sync::RwLock::new(crate::updates::UpdateState::Idle)),
        },
        "main.clipboard-history" => {
            scope.require_owned_path(&root.join("clipboard"))?;
            for (text, app, bundle) in [
                (
                    "Launch checklist: review, build, release",
                    "Notes",
                    "com.apple.Notes",
                ),
                ("Omega release notes", "TextEdit", "com.apple.TextEdit"),
                (
                    "https://example.invalid/launch",
                    "Safari",
                    "com.apple.Safari",
                ),
            ] {
                let entry_id = crate::clipboard_history::add_entry(
                    text,
                    crate::clipboard_history::ContentType::Text,
                )?;
                crate::clipboard_history::set_entry_source(&entry_id, Some(app), Some(bundle))?;
                anyhow::ensure!(
                    crate::clipboard_history::get_entry_content(&entry_id).as_deref() == Some(text),
                    "clipboard_fixture_content_unavailable"
                );
                crate::runtime_policy::record_completed_fixture_effect();
            }
            app.cached_clipboard_entries =
                crate::clipboard_history::get_clipboard_history_meta(32, 0)?;
            AppView::ClipboardHistoryView {
                filter: String::new(),
                selected_index: 0,
            }
        }
        "main.app-launcher" => AppView::AppLauncherView {
            filter: String::new(),
            selected_index: 0,
        },
        "main.window-switcher" => {
            app.install_root_windows(fixture_windows(root), cx);
            AppView::WindowSwitcherView {
                filter: String::new(),
                selected_index: 0,
            }
        }
        "main.browser-tabs" => {
            app.cached_browser_tabs = fixture_browser_tabs();
            AppView::BrowserTabsView {
                filter: String::new(),
                selected_index: 0,
            }
        }
        "main.file-search-mini" | "main.file-search-full" => {
            prepare_launcher_files(app, root)?;
            app.cached_file_results = app
                .main_services
                .owned_sources()
                .context("missing owned sources")?
                .files
                .clone();
            app.file_search_loading = false;
            app.file_search_selection_mode = FileSearchSelectionMode::AutoFirst;
            AppView::FileSearchView {
                query: initial_filter.into(),
                selected_index: 0,
                presentation: if id == "main.file-search-mini" {
                    FileSearchPresentation::Mini
                } else {
                    FileSearchPresentation::Full
                },
            }
        }
        "main.profile-search" => AppView::ProfileSearchView {
            filter: String::new(),
            selected_index: 0,
        },
        "main.theme-chooser" => {
            let snapshot = crate::theme::get_theme_snapshot();
            app.theme_before_chooser = Some(snapshot.theme.clone());
            app.theme_chooser_preview_revision = Some(snapshot.revision);
            AppView::ThemeChooserView {
                filter: String::new(),
                selected_index: 0,
            }
        }
        "main.emoji-picker" => AppView::EmojiPickerView {
            filter: String::new(),
            selected_index: 0,
            selected_category: None,
        },
        "main.script-issues" => {
            let candidates = ["Conflicting Alpha", "Conflicting Beta"]
                .into_iter()
                .map(|name| {
                    Arc::new(crate::scripts::Script {
                        name: name.into(),
                        path: root.join(format!("{name}.ts")),
                        alias: Some("duplicate".into()),
                        extension: "ts".into(),
                        plugin_id: "owned".into(),
                        ..Default::default()
                    })
                })
                .collect();
            AppView::ScriptIssuesView {
                report: crate::scripts::validate_script_catalog(candidates).validation,
            }
        }
        "main.sdk-reference" => AppView::SdkReferenceView {
            filter: String::new(),
            selected_index: 0,
            entries: crate::mcp_resources::sdk_reference_entries_for_ui(),
        },
        "main.tips" => AppView::TipsView {
            filter: String::new(),
            selected_index: 0,
            entries: script_kit_gpui::tips::tips_without_global_hotkeys(),
        },
        "main.script-template-catalog" => AppView::ScriptTemplateCatalogView {
            filter: String::new(),
            selected_index: 0,
            templates: crate::mcp_resources::script_template_entries_for_ui(),
        },
        "main.browse-kits" | "main.browse-kits-loading" | "main.browse-kits-failed" => {
            let kits = vec![KitStoreSearchResult {
                name: "release-tools".into(),
                full_name: "owned/release-tools".into(),
                description: "Release checklists and local text tools".into(),
                stars: 42,
                html_url: "https://example.invalid/owned/release-tools".into(),
                clone_url: "https://example.invalid/owned/release-tools.git".into(),
            }];
            app.kit_store_browse_state = match id {
                "main.browse-kits-loading" => KitStoreBrowseState::Loading,
                "main.browse-kits-failed" => {
                    KitStoreBrowseState::Failed("Owned catalogue source unavailable".to_string())
                }
                _ => KitStoreBrowseState::Ready,
            };
            if let MainServices::OwnedFixtures(sources) = &mut app.main_services {
                let sources = Arc::make_mut(sources);
                sources.kits = kits.clone();
                sources.kit_error = match &app.kit_store_browse_state {
                    KitStoreBrowseState::Failed(error) => Some(error.clone()),
                    _ => None,
                };
            }
            AppView::BrowseKitsView {
                query: String::new(),
                selected_index: 0,
                results: if id == "main.browse-kits" {
                    kits
                } else {
                    Vec::new()
                },
            }
        }
        "main.migrate-v1"
        | "main.migrate-v1-scanning"
        | "main.migrate-v1-porting"
        | "main.migrate-v1-done"
        | "main.migrate-v1-unavailable" => {
            let phase = match id {
                "main.migrate-v1" => MigrateBoardPhase::Report,
                "main.migrate-v1-scanning" => MigrateBoardPhase::Scanning,
                "main.migrate-v1-porting" => MigrateBoardPhase::Porting,
                "main.migrate-v1-done" => MigrateBoardPhase::Done,
                "main.migrate-v1-unavailable" => MigrateBoardPhase::Unavailable(
                    "No legacy installation in owned workspace".into(),
                ),
                _ => unreachable!(),
            };
            AppView::MigrateV1View {
                filter: String::new(),
                selected_index: 0,
                board: MigrateBoardState {
                    phase,
                    v1_dir: root.join("legacy").to_string_lossy().into_owned(),
                    rows: vec![MigrateScriptRow {
                        file: "launch.ts".into(),
                        path: root.join("legacy/launch.ts").to_string_lossy().into_owned(),
                        bucket: "compatible".into(),
                        phase: "review".into(),
                        note_summary: Some("Uses the supported arg prompt".into()),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            }
        }
        "main.installed-kits" => AppView::InstalledKitsView {
            filter: String::new(),
            selected_index: 0,
            kits: vec![script_kit_gpui::kit_store::InstalledKit {
                name: "owned-release-tools".into(),
                path: root.join("plugins/owned-release-tools"),
                repo_url: "https://example.invalid/owned/release-tools".into(),
                git_hash: "0000000000000000000000000000000000000000".into(),
                installed_at: "2026-08-28T12:00:00Z".into(),
            }],
        },
        "main.process-manager" => {
            app.cached_processes = vec![crate::process_manager::ProcessInfo {
                pid: 2_000_000_001,
                model_pid: None,
                model_group_instance: None,
                script_path: root
                    .join("scripts/launch-alpha.ts")
                    .to_string_lossy()
                    .into_owned(),
                started_at: chrono::DateTime::parse_from_rfc3339("2026-08-28T12:00:00Z")?
                    .with_timezone(&chrono::Utc),
            }];
            AppView::ProcessManagerView {
                filter: String::new(),
                selected_index: 0,
            }
        }
        "main.search-ai-presets" => {
            crate::ai::presets::save_presets(&[crate::ai::presets::SavedAiPreset {
                id: "owned-release-review".into(),
                name: "Release Review".into(),
                description: "Review a synthetic release".into(),
                system_prompt: "Review the supplied synthetic checklist.".into(),
                icon: "check".into(),
                preferred_model: None,
            }])?;
            AppView::SearchAiPresetsView {
                filter: String::new(),
                selected_index: 0,
            }
        }
        "main.settings" => {
            if let MainServices::OwnedFixtures(sources) = &mut app.main_services {
                let sources = Arc::make_mut(sources);
                sources.has_custom_positions = true;
                sources.configure_snap_mode_available = false;
            }
            AppView::SettingsView {
                filter: String::new(),
                selected_index: 0,
            }
        }
        "main.permissions-wizard" => {
            if let MainServices::OwnedFixtures(sources) = &mut app.main_services {
                Arc::make_mut(sources).permissions =
                    crate::permissions_wizard::PermissionKind::all()
                        .iter()
                        .enumerate()
                        .map(|(index, &kind)| {
                            (
                                kind,
                                if index == 0 {
                                    crate::platform::permiso_detect::PermissionStatus::Authorized
                                } else {
                                    crate::platform::permiso_detect::PermissionStatus::Denied
                                },
                            )
                        })
                        .collect();
            }
            AppView::PermissionsWizardView { selected_index: 0 }
        }
        "main.favorites-browse" => {
            // Fixed fictional sources make identity/display regressions
            // reproducible without publishing the owned sandbox's host path.
            // This fixture exercises metadata and process-local URL copies.
            for (script, (file, name, description)) in app.scripts.iter_mut().take(3).zip([
                ("release", "Release Preview", "Prepare the first deployment"),
                ("review", "Review Queue", "Inspect pending changes"),
                (
                    "release-other",
                    "Release Preview",
                    "Prepare the second deployment",
                ),
            ]) {
                let script = std::sync::Arc::make_mut(script);
                script.path = format!("/owned-fixtures/favorites/{file}.ts").into();
                script.name = name.into();
                script.description = Some(description.into());
                script.plugin_id = "main".into();
                script.icon = Some("Star".into());
            }
            let script_ids = app
                .scripts
                .iter()
                .take(3)
                .map(|script| script.path.to_string_lossy().into_owned())
                .collect();
            script_kit_gpui::favorites::save_favorites(&script_kit_gpui::favorites::Favorites {
                script_ids,
            })?;
            AppView::FavoritesBrowseView {
                filter: String::new(),
                selected_index: 0,
            }
        }
        "main.current-app-commands" => {
            app.cached_current_app_entries = ["New Document", "Save Document", "Close Document"]
                .into_iter()
                .map(|name| {
                    crate::builtins::BuiltInEntry::new_with_group(
                        format!("menubar-owned-{name}"),
                        format!("File → {name}"),
                        "Fixture Editor",
                        vec!["file".into()],
                        crate::builtins::BuiltInFeature::MenuBarAction(
                            crate::builtins::MenuBarActionInfo {
                                bundle_id: "dev.scriptkit.fixture-editor".into(),
                                menu_path: vec!["File".into(), name.into()],
                                enabled: true,
                                shortcut: None,
                            },
                        ),
                        Some("file".into()),
                        crate::builtins::BuiltInGroup::MenuBar,
                    )
                })
                .collect();
            AppView::CurrentAppCommandsView {
                filter: String::new(),
                selected_index: 0,
            }
        }
        "main.browser-history" => {
            app.cached_browser_history = fixture_browser_history();
            AppView::BrowserHistoryView {
                filter: String::new(),
                selected_index: 0,
            }
        }
        "main.notes-browse"
        | "main.notes-browse-no-match"
        | "main.notes-browse-loading"
        | "main.notes-browse-failed"
        | "main.notes-browse-empty" => {
            use crate::notes::search_model::{
                NoteSearchDestination, NoteSearchHostState, NoteSearchState,
            };
            crate::design_evaluation::notes_fixtures::prepare_notes_storage()?;
            let mut search = NoteSearchHostState::load(
                if id.ends_with("no-match") {
                    "zzz_no_match"
                } else {
                    ""
                },
                NoteSearchDestination::OpenInNotes,
                &crate::notes::notes_brain_days_dir(),
            );
            match id {
                "main.notes-browse-loading" => {
                    search.state = NoteSearchState::Loading {
                        generation: search.generation,
                        prior_snapshot: search.state.snapshot().cloned(),
                    }
                }
                "main.notes-browse-failed" => {
                    search.state = NoteSearchState::Failed {
                        generation: search.generation,
                        prior_snapshot: search.state.snapshot().cloned(),
                        failure: crate::ai::reliability::context_unavailable_failure(
                            "Owned Notes source unavailable",
                        ),
                    }
                }
                "main.notes-browse-empty" => {
                    search.state = NoteSearchState::ReadyEmpty {
                        generation: search.generation,
                        corpus_empty: true,
                    };
                    search.selected_id = None;
                    search.scroll_anchor = None;
                }
                _ => {}
            }
            AppView::NotesBrowseView {
                search: Box::new(search),
            }
        }
        _ => anyhow::bail!("unknown main fixture: {id}"),
    };
    app.transition_current_view_and_rekey_main_automation_surface(view);
    app.invalidate_filter_cache();
    app.invalidate_grouped_cache();
    app.mark_main_data_changed();
    app.bind_owned_surface_revision_observers(cx);
    let fixture_query = match id {
        "main.menu-syntax-trigger" => Some(":"),
        "main.menu-syntax-object" => Some(";note @Alpha"),
        "main.menu-syntax-history" => Some(":type:script "),
        "main.notes-browse-no-match" => Some("zzz_no_match"),
        _ => None,
    };
    if let Some(query) = fixture_query {
        app.set_filter_text_immediate(query.into(), window, cx);
    }
    if matches!(app.current_view, AppView::ScriptList) {
        app.flush_pending_main_menu_query(cx);
    } else if matches!(app.current_view, AppView::FileSearchView { .. }) {
        app.recompute_file_search_display_indices();
    }
    if matches!(app.current_view, AppView::PermissionsWizardView { .. }) {
        app.pending_focus = Some(FocusTarget::AppRoot);
        app.focus_handle.focus(window, cx);
    } else {
        app.gpui_input_state
            .update(cx, |input, cx| input.focus(window, cx));
    }
    cx.notify();
    Ok(())
}

/// The caller saves a file after mounting. Only a real ScriptWatcher notification
/// invokes the catalogue loader; there is no timer polling the filesystem for results.
#[cfg(feature = "owned-ui-evaluation")]
fn start_owned_script_watch(
    app: &mut ScriptListApp,
    cx: &mut Context<ScriptListApp>,
) -> anyhow::Result<()> {
    anyhow::ensure!(
        app.main_services.owned_sources().is_some(),
        "owned_main_required"
    );
    let (mut watcher, rx, kit) = crate::watcher::ScriptWatcher::for_owned_save(&app.config)?;
    watcher.start()?;
    let dir = kit.join("plugins/fixture/scripts");
    let path = dir.join("lantern-inspector.ts");
    cx.spawn(async move |this,cx| {
        let _watcher = watcher;
        let start = std::time::Instant::now();
        while start.elapsed()<std::time::Duration::from_secs(25) {
            cx.background_executor().timer(std::time::Duration::from_millis(25)).await;
            let ready = rx.try_iter().any(|ev| matches!(ev, crate::watcher::ScriptReloadEvent::FileCreated(p) | crate::watcher::ScriptReloadEvent::FileChanged(p) if p == path));
            if !ready { continue; }
            let result=(|| -> anyhow::Result<_> {
                let policy=crate::runtime_policy::owned_evaluation().context("owned_root_required")?;
                for entry in std::fs::read_dir(&dir)? {let e=entry?;anyhow::ensure!(e.path()==path && e.file_type()?.is_file(), "unexpected_fixture_entry");policy.require_owned_path(&e.path())?;}
                crate::scripts::read_scripts_from_dir(&dir,&kit)
            })();
            if let Ok(loaded)=result {
                let _=this.update(cx, |app,cx| {
                    app.commit_main_menu_results_refresh("scripts",None,cx,move |app,cx| {
                        let mut scripts=app.scripts.clone();scripts.extend(loaded);
                        app.apply_loaded_scripts_and_scriptlets(scripts,crate::scripts::ScriptletCatalogue::from_scriptlets(app.scriptlets.clone()),cx);true
                    });
                });
            }
            break;
        }
    }).detach();
    Ok(())
}

fn prepare_launcher_files(app: &ScriptListApp, root: &std::path::Path) -> anyhow::Result<()> {
    let scope = crate::runtime_policy::owned_evaluation().context("missing owned policy")?;
    let sources = app
        .main_services
        .owned_sources()
        .context("missing owned sources")?;
    for file in sources
        .files
        .iter()
        .chain(sources.root_file_provider_files.iter().flatten())
    {
        let path = std::path::Path::new(&file.path);
        scope.require_owned_path(path)?;
        anyhow::ensure!(path.starts_with(root), "fixture file outside owned root");
        if !path.exists() {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(
                path,
                format!("# {}\n\nSynthetic launch checklist.\n", file.name),
            )?;
        }
    }
    for script in &app.scripts {
        scope.require_owned_path(&script.path)?;
        if !script.path.exists() {
            if let Some(parent) = script.path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let schedule = match script.name.as_str() {
                "Omega Report" => "// Schedule: every friday at 4pm\n",
                "Launch Beta" => "// Cron: 0 9 * * 1-5\n",
                _ => "",
            };
            std::fs::write(
                &script.path,
                format!("{schedule}// Synthetic catalogue source; never executed.\n"),
            )?;
        }
    }
    Ok(())
}

fn fixture_windows(root: &std::path::Path) -> Vec<crate::window_control::WindowInfo> {
    (0..3)
        .map(|index| crate::window_control::WindowInfo {
            id: index as u32 + 1,
            app: "Fixture Editor".into(),
            title: format!("Launch document {}", index + 1),
            bounds: crate::window_control::Bounds::new(0, 0, 800, 600),
            pid: 2_000_000_001,
            bundle_id: Some("dev.scriptkit.fixture-editor".into()),
            app_path: Some(root.join("Fixture Editor.app")),
            app_order: 0,
            window_index: index,
            global_order: index,
            is_frontmost_app: false,
            is_focused: false,
            is_main: index == 0,
            is_minimized: false,
            is_on_current_space: false,
            descriptor: "Fixture Editor · owned synthetic metadata".into(),
            handle: crate::window_control::WindowHandle {
                pid: 2_000_000_001,
                native_window_id: None,
                registry_generation: 0,
                nonce: index as u64 + 1,
            },
        })
        .collect()
}
fn fixture_browser_tabs() -> Vec<crate::browser_tabs::BrowserTabInfo> {
    ["Launch Plan", "Release Checklist", "Omega Notes"]
        .into_iter()
        .enumerate()
        .map(|(index, title)| crate::browser_tabs::BrowserTabInfo {
            browser_name: "Fixture Browser".into(),
            browser_bundle_id: "dev.scriptkit.fixture-browser".into(),
            window_index: 1,
            identity: None,
            tab_index: index + 1,
            title: title.into(),
            url: format!("https://example.invalid/{index}").into(),
        })
        .collect()
}
fn fixture_browser_history() -> Vec<crate::browser_history::BrowserHistoryEntry> {
    fixture_browser_tabs()
        .into_iter()
        .map(|tab| crate::browser_history::BrowserHistoryEntry {
            browser_name: tab.browser_name,
            browser_bundle_id: tab.browser_bundle_id,
            title: tab.title,
            url: tab.url,
            host: "example.invalid".into(),
            last_visited_at_ms: 1_777_593_600_000,
            visit_count: 3,
            profile: "Owned".into(),
        })
        .collect()
}

fn overlay_sources(app: &mut ScriptListApp) -> anyhow::Result<&mut OwnedMainSources> {
    match &mut app.main_services {
        MainServices::OwnedFixtures(sources) => Ok(Arc::make_mut(sources)),
        MainServices::Production => anyhow::bail!("main_overlay_requires_owned_sources"),
    }
}

/// Mount typed overlay data into the existing production Main/Root presentation.
pub(crate) fn mount_main_overlay_fixture(
    app: &mut ScriptListApp,
    fixture_id: &str,
    window: &mut Window,
    cx: &mut Context<ScriptListApp>,
) -> anyhow::Result<()> {
    crate::runtime_policy::WindowHostPolicy::OwnedHidden.validate()?;
    anyhow::ensure!(
        window.is_owned_hidden(),
        "main_overlay_requires_owned_window"
    );
    let fixture_id = MAIN_OVERLAY_FIXTURE_IDS
        .iter()
        .copied()
        .find(|id| *id == fixture_id)
        .context("unknown_main_overlay_fixture")?;
    let scope = crate::runtime_policy::owned_evaluation().context("main_overlay_policy_missing")?;
    app.close_alias_input(cx);
    if app.show_logs {
        app.toggle_logs(cx);
    }
    if app.background_effect.is_some() {
        app.set_background_effect(None, cx);
    }
    app.hide_grid(cx);
    mount_main_fixture(app, "main.script-list", window, cx)?;
    {
        let sources = overlay_sources(app)?;
        sources.overlay_fixture_id = Some(fixture_id);
        sources.overlay_actions.clear();
        sources.overlay_logs.clear();
    }
    match fixture_id {
        "main-overlay.alias" => {
            scope.require_owned_path(&crate::aliases::default_aliases_path())?;
            let command = "builtin/clipboard-history";
            let mut aliases = crate::aliases::load_alias_overrides()?;
            if !aliases.contains_key(command) {
                crate::aliases::save_alias_override(command, "clip")?;
                aliases.insert(command.into(), "clip".into());
                crate::runtime_policy::record_completed_fixture_effect();
            }
            overlay_sources(app)?.alias_overrides = aliases;
            app.show_alias_input(command.into(), "Clipboard History".into(), cx);
        }
        "main-overlay.tab-ai-saved" => {
            let record = crate::ai::TabAiExecutionRecord::from_parts(
                "Review the launch checklist".into(),
                "// Name: Owned Launch Review\nimport \"@scriptkit/sdk\";\nawait div(\"Owned launch review\");\n".into(),
                scope.root().join("synthetic-execution.ts").to_string_lossy().into_owned(),
                "owned-launch-review".into(), "ScriptList".into(), None,
                "owned-fixture".into(), "owned-fixture".into(), 0, "2026-08-28T12:00:00Z".into(),
            );
            app.save_tab_ai_script(record, cx);
        }
        "main-overlay.logs" => {
            overlay_sources(app)?.overlay_logs = vec![
                "[fixture] Launch catalogue prepared".into(),
                "[fixture] Local provider accepted the query".into(),
                "[fixture] Waiting for the next command".into(),
            ];
            app.toggle_logs(cx);
        }
        "main-overlay.loading" => {
            overlay_sources(app)?.file_delay = std::time::Duration::from_millis(1500);
            app.root_search.root_file_results.clear();
            app.root_search.root_file_result_cache.clear();
            app.set_filter_text_immediate("files: launch".into(), window, cx);
            app.ensure_main_list_loading_animation(cx);
            anyhow::ensure!(
                app.main_list_loading_kind().is_some(),
                "fixture_loading_source_not_started"
            );
        }
        "main-overlay.effects" => {
            app.set_background_effect(Some(crate::effects::BackgroundEffect::Starfield), cx)
        }
        "main-overlay.debug-grid" => app.show_grid(crate::protocol::GridOptions::default(), cx),
        _ => unreachable!(),
    }
    app.mark_main_data_changed();
    app.mark_main_presentation_changed();
    cx.notify();
    Ok(())
}

pub(crate) fn main_overlay_state(app: &ScriptListApp) -> serde_json::Value {
    let sources = app.main_services.owned_sources();
    serde_json::json!({
        "fixtureId": sources.and_then(|sources| sources.overlay_fixture_id),
        "alias": app.alias_input_state.as_ref().map(|_| {
            let text = app.one_window.text();
            serde_json::json!({"text": text, "problem": crate::alias_validation::alias_problem(text)})
        }),
        "line": app.one_window.slot_line(app.one_window_clock()).title,
        "logsVisible": app.show_logs,
        "logLines": if app.show_logs { sources.map(|sources| sources.overlay_logs.as_slice()).unwrap_or(&[]) } else { &[] },
        "loading": app.main_list_loading_kind().map(|kind| kind.footer_label()),
        "backgroundEffect": crate::effects::BackgroundEffect::persisted_slug(app.background_effect),
        "debugGrid": app.grid_config.as_ref().map(|grid| serde_json::json!({"gridSize":grid.grid_size,"showBounds":grid.show_bounds,"showBoxModel":grid.show_box_model,"showAlignmentGuides":grid.show_alignment_guides,"showDimensions":grid.show_dimensions})),
        "completedActions": sources.map(|sources| sources.overlay_actions.as_slice()).unwrap_or(&[]),
    })
}

/// Fixture-specific controls complement the shared append_root_layer_elements projection.
pub(crate) fn main_overlay_elements(app: &ScriptListApp) -> Vec<crate::protocol::ElementInfo> {
    use crate::protocol::{ElementContentKind, ElementInfo};
    let mut elements = Vec::new();
    if let Some(state) = &app.alias_input_state {
        let mut title = ElementInfo::panel("alias-input-view");
        title.semantic_id = "alias-input-view".into();
        title.text = Some(format!("Alias for \u{201c}{}\u{201d}", state.command_name));
        elements.push(title.redact_text(ElementContentKind::UserContent));
        let mut save = ElementInfo::button(0, "Save");
        save.semantic_id = "alias-input:save".into();
        save.action_disabled = crate::alias_validation::alias_problem(app.one_window.text())
            .map(|_| "alias_validation_failed".into());
        save.selectable = Some(save.action_disabled.is_none());
        elements.push(save);
        if state.has_alias {
            let mut clear = ElementInfo::button(1, "Remove");
            clear.semantic_id = "alias-input:clear".into();
            elements.push(clear);
        }
        let mut cancel = ElementInfo::button(2, "Cancel");
        cancel.semantic_id = "alias-input:cancel".into();
        elements.push(cancel);
    }
    if app.show_logs {
        let mut panel = ElementInfo::panel("main-log-panel");
        panel.semantic_id = "main-log-panel".into();
        elements.push(panel);
    }
    if let Some(kind) = app.main_list_loading_kind() {
        let mut loading = ElementInfo::panel("main-loading");
        loading.semantic_id = "main-loading".into();
        loading.text = Some(kind.footer_label().into());
        loading.kind = Some("loading".into());
        elements.push(loading);
    }
    if app.background_effect.is_some() {
        let mut effect = ElementInfo::panel("main-background-effect");
        effect.semantic_id = "main-background-effect".into();
        effect.value = Some(crate::effects::BackgroundEffect::persisted_slug(
            app.background_effect,
        ));
        elements.push(effect);
    }
    if app.grid_config.is_some() {
        let mut grid = ElementInfo::panel("main-debug-grid");
        grid.semantic_id = "main-debug-grid".into();
        elements.push(grid);
    }
    elements
}

pub(crate) fn select_main_overlay_element(
    app: &mut ScriptListApp,
    id: &str,
    submit: bool,
    window: &mut Window,
    cx: &mut Context<ScriptListApp>,
) -> anyhow::Result<bool> {
    crate::runtime_policy::WindowHostPolicy::OwnedHidden.validate()?;
    anyhow::ensure!(
        window.is_owned_hidden(),
        "main_overlay_requires_owned_window"
    );
    let elements = main_overlay_elements(app);
    let Some(element) = elements.iter().find(|element| element.semantic_id == id) else {
        return Ok(false);
    };
    if let Some(reason) = &element.action_disabled {
        anyhow::bail!("{reason}");
    }
    if !submit {
        return Ok(true);
    }
    if app.alias_input_state.is_some() {
        let alias = app.one_window.text().to_string();
        match id {
            "alias-input:save" => app.save_alias_with_text(alias, cx),
            "alias-input:clear" => app.save_alias_with_text(String::new(), cx),
            "alias-input:cancel" => app.close_alias_input(cx),
            _ => {}
        }
        if id.starts_with("alias-input:") {
            return Ok(true);
        }
    }
    anyhow::bail!("overlay_element_not_actionable")
}
