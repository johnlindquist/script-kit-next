use super::*;

/// Thin wrapper delegating to the canonical implementation in `window_resize`.
fn main_window_sizing_from_grouped_items(
    grouped_items: &[GroupedListItem],
) -> crate::window_resize::MainWindowSizing {
    crate::window_resize::main_window_sizing_from_grouped_items(grouped_items)
}

impl ScriptListApp {
    pub(crate) fn main_window_primary_action_label(&self) -> String {
        let frontmost_app_name = footer_frontmost_app_name();

        match &self.current_view {
            AppView::ClipboardHistoryView { .. } => {
                return if has_selected_clipboard_entry(self) {
                    paste_into_frontmost_app_label(frontmost_app_name.as_deref())
                } else {
                    "Run".to_string()
                };
            }
            AppView::EmojiPickerView { .. } => {
                return if has_selected_emoji_entry(self) {
                    paste_into_frontmost_app_label(frontmost_app_name.as_deref())
                } else {
                    "Run".to_string()
                };
            }
            AppView::ThemeChooserView { .. } => {
                return "Apply".to_string();
            }
            AppView::ProfileSearchView { .. } => {
                return "Switch Profile".to_string();
            }
            AppView::ProcessManagerView { .. } => {
                return "Stop".to_string();
            }
            AppView::ScriptList => {}
            _ => return "Run".to_string(),
        }

        // Unarmed empty colon mode: no row is selected, so the footer must
        // not advertise the internal selection's verb ("Attach ↵") while
        // Enter is consumed without attaching. Mirror the ghost-text
        // affordance instead.
        if self.spine_empty_subsearch_selection_suppressed() {
            return "Type to Search".to_string();
        }

        if let Some(label) = self.menu_syntax_filter_accept_primary_label() {
            return label.to_string();
        }

        if self.one_window_owns_list() {
            return self.one_window_enter_label();
        }

        // The label describes the highlighted row, including while a newer
        // query waits to be filtered; Enter finishes that query before running.
        match self.painted_main_menu_selected_subject() {
            Some(ResolvedMainMenuSelection::SearchResult {
                result: scripts::SearchResult::Note(_) | scripts::SearchResult::File(_),
                ..
            }) if matches!(
                self.active_spine_context_subsearch(),
                Some((
                    crate::spine::catalog_subsearch::ContextSubsearchSource::Notes,
                    _
                ))
            ) =>
            {
                "Attach Note".to_string()
            }
            Some(ResolvedMainMenuSelection::SearchResult { result, .. }) => {
                main_window_result_action_label(result, frontmost_app_name.as_deref())
            }
            Some(ResolvedMainMenuSelection::Calculator { result, .. }) => {
                format!("Show {}", result.formatted)
            }
            None => "Run".to_string(),
        }
    }

    pub(crate) fn dispatch_main_window_footer_action(
        &mut self,
        action: crate::footer_popup::FooterAction,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
        source: &'static str,
    ) {
        if matches!(action, crate::footer_popup::FooterAction::Run)
            && matches!(self.current_view, AppView::ScriptList)
            && self.one_window_view_staged().is_none()
        {
            self.set_main_menu_dispatch_observation(None);
            self.flush_pending_main_menu_query(cx);
        }
        let Some(config) = self.main_window_footer_config_with_cx(Some(&*cx)) else {
            tracing::info!(target: "script_kit::footer_popup", source, action = ?action, reason = "no_current_footer", "Ignored footer action without a live host surface");
            return;
        };

        let live_header_affordance = source == "main_view_context_click"
            && match action {
                crate::footer_popup::FooterAction::Cwd => self.main_view_context_chip_has_action(
                    crate::components::main_view_chrome::MAIN_VIEW_CONTEXT_CWD_BUTTON_ID,
                    crate::components::main_view_chrome::SemanticChipAction::OpenSelector,
                ),
                crate::footer_popup::FooterAction::AgentModel => self
                    .main_view_context_chip_has_action(
                        crate::components::main_view_chrome::MAIN_VIEW_CONTEXT_MODEL_BUTTON_ID,
                        crate::components::main_view_chrome::SemanticChipAction::OpenSelector,
                    ),
                _ => false,
            };

        match config.action_dispatch_authorization(action, live_header_affordance) {
            crate::footer_popup::FooterActionDispatchAuthorization::PresentedButton
            | crate::footer_popup::FooterActionDispatchAuthorization::PresentedLeftAffordance
            | crate::footer_popup::FooterActionDispatchAuthorization::PresentedHeaderAffordance => {
            }
            crate::footer_popup::FooterActionDispatchAuthorization::Disabled { reason } => {
                tracing::info!(
                    target: "script_kit::footer_popup",
                    event = "main_window_footer_action_blocked",
                    source,
                    action = ?action,
                    disabled_reason = ?reason,
                    "Ignored disabled main-window footer action"
                );
                return;
            }
            crate::footer_popup::FooterActionDispatchAuthorization::NotPresented => {
                tracing::info!(
                    target: "script_kit::footer_popup",
                    event = "main_window_footer_action_blocked",
                    source,
                    action = ?action,
                    surface = config.surface,
                    reason = "action_not_presented",
                    "Ignored stale or invisible main-window footer action"
                );
                return;
            }
        }

        tracing::info!(
            target: "script_kit::footer_popup",
            event = "main_window_footer_action_dispatch",
            source,
            action = ?action,
            view = ?self.current_view,
            main_window_mode = ?self.main_window_mode,
            "Dispatching main-window footer action"
        );

        // The capsule names the staged action. Resolve it through the same
        // owner as Enter before closing the stage or touching its source view.
        if matches!(action, crate::footer_popup::FooterAction::Run)
            && self.one_window_view_staged().is_some()
        {
            self.one_window_staged_key(
                "enter",
                None,
                &gpui::Modifiers::default(),
                window,
                cx,
            );
            return;
        }

        // Standard macOS menu dismissal: clicking a real footer button while
        // the actions popup is open closes the popup AND performs the clicked
        // action in the same event. Swallowing the click (close-only) made
        // visible, enabled-looking footer buttons dead until a second click.
        let shared_actions_open = self.show_actions_popup;
        let detached_actions_open = crate::actions::is_actions_window_open();
        if (shared_actions_open || detached_actions_open) && !action.is_actions() {
            let mut closed = false;
            if let super::actions_dialog::ActionsSupport::SharedDialog(host) =
                self.actions_support_for_view()
            {
                self.close_actions_popup(host, window, cx);
                closed = true;
            }
            if detached_actions_open {
                crate::actions::close_actions_window(cx);
                closed = true;
            }
            tracing::info!(
                target: "script_kit::footer_popup",
                event = "main_window_footer_action_closed_actions_then_dispatched",
                source,
                action = ?action,
                main_window_mode = ?self.main_window_mode,
                closed,
                "Closed actions dialog from footer click, dispatching the clicked action"
            );
        }

        if self.one_window_view_staged().is_none()
            && self.file_search_rename_footer_action(action, window, cx)
        {
            return;
        }

        match action {
            crate::footer_popup::FooterAction::UndoLast => {
                if self.has_launcher_tabs() || self.has_view_band() { if let Some(id)=self.one_window.ledger().last().filter(|e|e.can_undo()).map(|e|e.id) {self.one_window_handle(sk_one_window::Event::UndoEntry(id),cx);} }
            }
            crate::footer_popup::FooterAction::Today => self.show_day_page_view(window, cx),
            crate::footer_popup::FooterAction::Run => {
                if self.handle_notebook_topic_key("enter",window,cx){return;}
                if self.submit_focused_settings_row(SettingsActivationSource::NativeFooter, window, cx) { return; }
                if matches!(self.current_view, AppView::ScriptList) {
                    if self.should_consume_menu_syntax_trigger_picker_press_enter(source)
                        || self.should_consume_script_list_enter_after_submit(source)
                        || self.try_handle_spine_enter(window, cx)
                    {
                        return;
                    }
                    let _dispatch = self.execute_selected(cx);
                } else if matches!(self.current_view, AppView::PermissionsWizardView { .. }) {
                    self.dispatch_permissions_wizard_action(
                        crate::permissions_wizard::PermissionsWizardAction::GrantSelected,
                        window,
                        cx,
                    );
                } else if let AppView::TermPrompt { entity, .. } = &self.current_view {
                    let entity = entity.clone();
                    entity.update(cx, |term, _cx| {
                        if let Err(error) = term.send_raw_input("\r") {
                            tracing::warn!(
                                target: "script_kit::footer_popup",
                                event = "term_prompt_footer_continue_failed",
                                %error,
                                "Failed to send Enter from terminal footer"
                            );
                        }
                    });
                } else if let AppView::ArgPrompt { id, .. }
                | AppView::MiniPrompt { id, .. }
                | AppView::MicroPrompt { id, .. } = &self.current_view
                {
                    let prompt_id = id.clone();
                    self.submit_arg_prompt_from_current_state(&prompt_id, cx);
                } else if matches!(self.current_view, AppView::SdkReferenceView { .. }) {
                    let _ = self.copy_selected_sdk_reference_markdown(cx);
                } else if matches!(self.current_view, AppView::ProcessManagerView { .. }) {
                    self.stop_selected_process(window, cx);
                } else if matches!(self.current_view, AppView::ScriptTemplateCatalogView { .. }) {
                    if let Some(template) = self.selected_script_template() {
                        self.show_naming_dialog_for_script_template(template, window, cx);
                    }
                } else if matches!(self.current_view, AppView::CreateAiPresetView { .. }) {
                    self.handle_create_ai_preset_key("enter", window, cx);
                } else if matches!(self.current_view, AppView::NotesBrowseView { .. }) {
                    let _ = self.activate_selected_note_search_result_from_footer(cx);
                } else if let AppView::FlowSessionView { session_id } = self.current_view {
                    // One shared draft transaction with the keyboard Enter
                    // path: the draft clears only when the submit consumed it,
                    // so a Busy race can never destroy it (Oracle 2026-07-21).
                    let _ = self.submit_flow_session_draft(session_id, window, cx);
                } else if matches!(self.current_view, AppView::FlowUxView { .. }) {
                    self.flow_desk_activate_selected(false, window, cx);
                } else if let AppView::ScriptIssuesView { report } = &self.current_view {
                    let report = report.clone();
                    self.fix_script_issues_in_agent(&report, cx);
                } else if self.dispatch_day_page_preview_footer_action(action, window, cx)
                    || self.dispatch_kit_store_primary_footer_action(cx)
                    || self.dispatch_migrate_v1_primary_footer_action(cx)
                {
                } else if matches!(self.current_view, AppView::ThemeChooserView { .. }) {
                    self.submit_theme_chooser_from_input_enter(window, cx);
                } else if matches!(self.current_view, AppView::TipsView { .. }) {
                    self.tips_try_selected(window, cx);
                } else if let AppView::TemplatePrompt { entity, .. } = &self.current_view {
                    let entity = entity.clone();
                    entity.update(cx, |prompt, cx| prompt.submit(cx));
                } else if let AppView::EditorPrompt { entity, .. } = &self.current_view {
                    let entity = entity.clone();
                    entity.update(cx, |editor, cx| editor.submit(cx));
                } else if matches!(self.current_view, AppView::WebcamView { .. }) {
                    self.webcam_run_primary(cx);
                } else if let AppView::PathPrompt { entity, .. } = &self.current_view {
                    let entity = entity.clone();
                    entity.update(cx, |prompt, cx| prompt.handle_enter(cx));
                } else if let AppView::EnvPrompt { entity, .. } = &self.current_view {
                    let entity = entity.clone();
                    entity.update(cx, |prompt, cx| prompt.submit(cx));
                } else if let AppView::DropPrompt { entity, .. } = &self.current_view {
                    let entity = entity.clone();
                    entity.update(cx, |prompt, _cx| prompt.submit());
                } else if let AppView::FormPrompt { id, entity, .. } = &self.current_view {
                    let entity = entity.clone();
                    let prompt_id = id.clone();
                    if let Some(values) = entity.update(cx, |form, cx| form.validated_submit_value(Some(window), cx)) {
                        self.submit_prompt_response(prompt_id, Some(values), cx);
                    }
                } else if let AppView::ChatPrompt { entity, .. } = &self.current_view {
                    let entity = entity.clone();
                    self.submit_chat_prompt_draft(&entity, window, cx);
                } else {
                    let _dispatch = self.execute_selected(cx);
                }
            }
            crate::footer_popup::FooterAction::Actions => {
                let handled = self.dispatch_actions_toggle_for_current_view(window, cx, source);
                tracing::info!(
                    target: "script_kit::footer_popup",
                    event = "main_window_footer_actions_routed",
                    source,
                    handled,
                    selected_index = self.selected_index,
                    show_actions_popup = self.show_actions_popup,
                    actions_window_open = crate::actions::is_actions_window_open(),
                    "Routed footer Actions through shared dispatcher"
                );
            }
            crate::footer_popup::FooterAction::Ai => {
                if matches!(self.current_view, AppView::CreateAiPresetView { .. }) {
                    self.handle_create_ai_preset_key("tab", window, cx);
                } else if self.dispatch_day_page_preview_footer_action(action, window, cx) {
                } else if self.day_page_context_return.is_some() {
                    tracing::info!(
                        target: "script_kit::footer_popup",
                        event = "main_window_footer_ai_ignored_day_page_context_return",
                        "Ignored stale Agent footer action while Day Page @ context round trip is active"
                    );
                } else if matches!(self.current_view, AppView::DayPage { .. }) {
                    tracing::info!(
                        target: "script_kit::footer_popup",
                        event = "main_window_footer_ai_ignored_day_page",
                        "Ignored stale Day Page Agent footer action"
                    );
                } else if let AppView::QuickTerminalView { entity } = &self.current_view {
                    let entity = entity.clone();
                    self.open_agent_chat_with_quick_terminal_output(entity, cx);
                } else if let AppView::TemplatePrompt { entity, .. } = &self.current_view {
                    let entity = entity.clone();
                    entity.update(cx, |prompt, cx| prompt.next_input(cx));
                } else if let AppView::FormPrompt { entity, .. } = &self.current_view {
                    let entity = entity.clone();
                    entity.update(cx, |form, cx| form.focus_next(window, cx));
                } else if self.one_window_owns_list()
                    && self
                        .one_window_key(sk_one_window::Key::CmdEnter, cx)
                        .taken()
                {
                } else {
                    self.one_window_open_chat(
                        crate::one_window::chat_entry::ChatEntry::quick(),
                        cx,
                    );
                }
            }
            crate::footer_popup::FooterAction::Stop => {
                if self.has_launcher_tabs() || self.has_view_band() { if let Some(id)=self.one_window.holds().newest().map(|h|h.id) {self.one_window_handle(sk_one_window::Event::StopHold(id),cx);} return; }
                if let Some(model) = self
                    .one_window_host
                    .work
                    .chat
                    .as_ref()
                    .filter(|_| self.one_window.chat().is_some())
                {
                    model
                        .thread
                        .update(cx, |thread, cx| thread.stop_streaming(cx));
                } else if let AppView::FlowSessionView { session_id } = self.current_view {
                    // The flow session footer shows `⌘. Stop` while a turn is in
                    // flight, so the button must reach the same cancellation the
                    // key press does. Without this arm the button rendered and
                    // did nothing but log.
                    self.stop_flow_session(session_id, cx);
                } else if let AppView::ChatPrompt { entity, .. } = &self.current_view {
                    let _ = entity.update(cx, |chat, cx| {
                        chat.execute_conversation_command(
                            crate::components::conversation_actions::ChatPromptConversationCommand::Stop,
                            cx,
                        )
                    });
                } else {
                    tracing::info!(
                        target: "script_kit::footer_popup",
                        event = "main_window_footer_stop_ignored",
                        view = ?self.current_view,
                        "Ignored Stop footer action outside the chat"
                    );
                }
            }
            crate::footer_popup::FooterAction::PasteResponse => {
                self.paste_latest_agent_chat_response_to_frontmost(None, cx);
            }
            crate::footer_popup::FooterAction::Replace
            | crate::footer_popup::FooterAction::Append
            | crate::footer_popup::FooterAction::Copy
            | crate::footer_popup::FooterAction::Expand
            | crate::footer_popup::FooterAction::Retry => {
                if action == crate::footer_popup::FooterAction::Copy
                    && matches!(self.current_view, AppView::SdkReferenceView { .. })
                {
                    let _ = self.copy_selected_sdk_reference_markdown(cx);
                    return;
                }
                if action == crate::footer_popup::FooterAction::Copy
                    && matches!(self.current_view, AppView::WebcamView { .. })
                {
                    self.webcam_copy_path(cx);
                    return;
                }
                if action == crate::footer_popup::FooterAction::Copy
                    && matches!(self.current_view, AppView::ScriptTemplateCatalogView { .. })
                {
                    let _ = self.copy_selected_script_template_markdown(cx);
                    return;
                }
                self.dispatch_day_page_preview_footer_action(action, window, cx);
            }
            crate::footer_popup::FooterAction::Apply => {
                if matches!(self.current_view, AppView::FlowUxView { .. }) {
                    self.flow_desk_activate_selected(true, window, cx);
                } else if let AppView::ScriptIssuesView { report } = &self.current_view {
                    let report = report.clone();
                    self.copy_script_issues_to_clipboard(&report, cx);
                } else if self.dispatch_kit_store_remove_footer_action(cx) {
                } else if let AppView::QuickTerminalView { entity } = &self.current_view {
                    let entity = entity.clone();
                    tracing::info!(
                        target: "script_kit::footer_popup",
                        event = "quick_terminal_footer_apply",
                        "Applying quick-terminal result from native footer"
                    );
                    self.apply_tab_ai_result_from_terminal(entity, cx);
                } else {
                    tracing::info!(
                        target: "script_kit::footer_popup",
                        event = "main_window_footer_apply_ignored",
                        view = ?self.current_view,
                        "Ignored Apply footer action outside QuickTerminalView"
                    );
                }
            }
            crate::footer_popup::FooterAction::Close => {
                if matches!(self.current_view, AppView::About { .. }) {
                    self.dismiss_about(cx);
                } else if matches!(self.current_view, AppView::MicroPrompt { .. }) {
                    self.go_back_or_close(window, cx);
                } else if matches!(
                    self.current_view,
                    AppView::SdkReferenceView { .. } | AppView::ScriptTemplateCatalogView { .. }
                ) {
                    if !self.clear_builtin_view_filter(cx) {
                        self.go_back_or_close(window, cx);
                    }
                } else if matches!(self.current_view, AppView::CreateAiPresetView { .. }) {
                    self.handle_create_ai_preset_key("escape", window, cx);
                } else if matches!(self.current_view, AppView::NotesBrowseView { .. }) {
                    if self.is_in_attachment_portal() {
                        self.close_attachment_portal_cancel(cx);
                    } else if !self.clear_builtin_view_filter(cx) {
                        self.go_back_or_close(window, cx);
                    }
                } else if matches!(self.current_view, AppView::FlowSessionView { .. }) {
                    // Native `Esc Background` matches keyboard Esc: BACKGROUND the
                    // session (keep it alive in the Desk). Terminate is the
                    // destructive expert command in ⌘K Actions with the ⇧⌘⎋
                    // shortcut (Oracle 2026-07-21 footer adjudication — the
                    // native Close used to terminate, destroying conversations
                    // from a non-destructive-looking control).
                    self.background_flow_session(window, cx);
                } else if matches!(self.current_view, AppView::PermissionsWizardView { .. }) {
                    self.dispatch_permissions_wizard_action(
                        crate::permissions_wizard::PermissionsWizardAction::Done,
                        window,
                        cx,
                    );
                } else if self.dispatch_kit_store_browse_back_footer_action(window, cx)
                    || self.dispatch_day_page_preview_footer_action(action, window, cx)
                {
                } else if matches!(self.current_view, AppView::QuickTerminalView { .. }) {
                    tracing::info!(
                        target: "script_kit::footer_popup",
                        event = "quick_terminal_footer_close",
                        "Closing quick terminal from native footer"
                    );
                    self.close_quick_terminal_main_window_state_first(cx);
                } else if let AppView::TermPrompt { id, .. } = &self.current_view {
                    tracing::info!(
                        target: "script_kit::footer_popup",
                        event = "term_prompt_footer_cancel",
                        "Cancelling terminal prompt from native footer"
                    );
                    self.submit_prompt_response(id.clone(), None, cx);
                } else if let AppView::EditorPrompt { entity, .. } = &self.current_view {
                    tracing::info!(
                        target: "script_kit::footer_popup",
                        event = "editor_prompt_footer_cancel",
                        "Cancelling editor prompt from native footer (script receives None)"
                    );
                    let entity = entity.clone();
                    entity.update(cx, |editor, _| editor.submit_cancel());
                } else if matches!(self.current_view, AppView::TipsView { .. }) {
                    // Mirror the in-view Escape ladder: clear the filter
                    // first, then go back to the launcher.
                    if !self.clear_builtin_view_filter(cx) {
                        self.go_back_or_close(window, cx);
                    }
                } else {
                    tracing::info!(
                        target: "script_kit::footer_popup",
                        event = "main_window_footer_close_ignored",
                        view = ?self.current_view,
                        "Ignored Close footer action outside QuickTerminalView"
                    );
                }
            }
            crate::footer_popup::FooterAction::Cwd => {
                // Click on the CWD chip → open the directory picker the
                // same way Tab does (see startup.rs tab_interceptor
                // ScriptList arm). Works from ScriptList; from other views
                // we first return to the launcher.
                tracing::info!(
                    target: "script_kit::footer_popup",
                    event = "main_window_footer_cwd_chip_clicked",
                    view = ?self.current_view,
                    "Opening CWD picker from footer chip"
                );
                if !matches!(self.current_view, AppView::ScriptList) {
                    self.current_view = AppView::ScriptList;
                    self.note_main_route_changed();
                    self.reset_main_menu_selection_intent();
                }
                self.cwd_pick_mode = true;
                self.open_file_search_view("~/".to_string(), FileSearchPresentation::Full, cx);
                self.suppress_filter_events = true;
                self.gpui_input_state.update(cx, |state, cx| {
                    state.set_value("~/".to_string(), window, cx);
                    let len = "~/".len();
                    state.set_selection_focused(len, len, window, cx);
                });
                self.suppress_filter_events = false;
                cx.notify();
            }
            crate::footer_popup::FooterAction::AgentModel => {
                // Click on the profile/model chip. From Agent Chat, keep the
                // chat surface alive and use the same in-chat Profile picker
                // path as Shift+Tab. From ScriptList, use the global
                // Profile Switcher.
                tracing::info!(
                    target: "script_kit::footer_popup",
                    event = "main_window_footer_agent_model_chip_clicked",
                    view = ?self.current_view,
                    "Opening Profile Switcher from footer chip"
                );
                if self.day_page_context_return.is_some() {
                    tracing::info!(
                        target: "script_kit::footer_popup",
                        event = "main_window_footer_agent_model_ignored_day_page_context_return",
                        "Ignored stale Agent/Model footer action while Day Page @ context round trip is active"
                    );
                    return;
                }
                if matches!(self.current_view, AppView::DayPage { .. }) {
                    tracing::info!(
                        target: "script_kit::footer_popup",
                        event = "main_window_footer_agent_model_ignored_day_page",
                        "Ignored stale Day Page Agent/Model footer action"
                    );
                    return;
                }
                if !matches!(self.current_view, AppView::ScriptList) {
                    self.current_view = AppView::ScriptList;
                    self.note_main_route_changed();
                    self.reset_main_menu_selection_intent();
                }
                self.open_profile_search(cx);
            }
        }
    }

    /// One receiver task per owning main root and GPUI window lifetime.
    fn ensure_main_footer_action_listener(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.main_footer_action_task.is_some() {
            return;
        }
        let rx = crate::footer_popup::footer_action_receiver(window);
        let lifetime = crate::footer_popup::footer_owner_subscription(window, cx);
        self.main_footer_action_task = Some(cx.spawn_in(window, async move |this, cx| {
            let _lifetime = lifetime;
            while let Ok(event) = rx.recv().await {
                if this
                    .update_in(cx, |app, window, cx| {
                        if let Some(action) = event.accept(window) {
                            app.handle_main_footer_action(action, window, cx);
                            event.complete(window);
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
    }

    fn standard_main_window_footer_buttons(&self) -> Vec<crate::footer_popup::FooterButtonConfig> {
        use crate::footer_popup::{FooterAction, FooterButtonConfig};

        let footer_disabled = self.main_window_footer_buttons_blocked();
        let actions_open = self.show_actions_popup;
        let run_label = self.main_window_primary_action_label();

        let mut buttons = Vec::new();

        let one_window =
            matches!(self.current_view, AppView::ScriptList) && self.one_window_owns_list();
        let run = if self.one_window_view_staged().is_some() {
            let selected = self.one_window_staged_enter_label();
            let unselected = if self.one_window.staged().is_some_and(|stage| !stage.rows.is_empty()) {
                "Choose an action"
            } else {
                "No matching action"
            };
            main_window_run_footer_button(
                selected.unwrap_or(unselected).to_owned(),
                footer_disabled,
                selected.is_none().then_some("Choose a matching action"),
            )
        } else if one_window {
            main_window_run_footer_button(
                run_label,
                footer_disabled,
                self.one_window_enter_block_reason()
                    .or_else(|| self.personal_submit_block_reason())
                    .or_else(|| self.shortcut_submit_block_reason())
                    .or_else(|| {
                    self.one_window.views().top().filter(|v| v.name == sk_one_window::chat::VIEW)
                        .and_then(|_| self.one_window.chat()?.activity_label())
                }),
            )
            .selected(self.one_window_enter_arming())
        } else if self.builtin_picker_has_selection() == Some(false) {
            main_window_run_footer_button(
                "No selection".to_owned(),
                footer_disabled,
                Some("Select a result first"),
            )
        } else {
            main_window_run_footer_button(
                run_label,
                footer_disabled,
                self.main_window_selected_command_block_reason(),
            )
        };
        buttons.push(run);

        if self.current_view_supports_shared_actions() {
            let chip = FooterButtonConfig::new(FooterAction::Actions, "⌘K", "Actions")
                .selected(actions_open);
            // Selection-gated views (clipboard/dictation/favorites) only have
            // per-entry actions, so the advertised ⌘K would be a dead key
            // without a selected row — grey it out with the reason instead of
            // lying (audit finding #29). Stay enabled while the popup is open
            // so the chip can still close it.
            let chip = match self.actions_toggle_dead_without_selection_reason() {
                Some(reason) if !actions_open && !footer_disabled => chip.disabled_reason(reason),
                _ => chip.enabled(!footer_disabled),
            };
            buttons.push(chip);
        }
        if matches!(self.current_view, AppView::ScriptList) {
            // Style-only input (`.professional`): Enter already rewrites
            // via Agent Chat, so the Agent ⌘↵ button is dropped here.
            let style_owns_submit = self.spine_enabled
                && crate::spine::prompt_plan::spine_parse_is_style_only(&self.spine_parse);
            if !style_owns_submit {
                let label = if self.cmd_enter_runs_intent() {
                    "Do It"
                } else {
                    "Agent"
                };
                buttons.push(
                    FooterButtonConfig::new(FooterAction::Ai, "⌘↵", label)
                        .enabled(!footer_disabled),
                );
            }
        }
        crate::footer_popup::apply_footer_descriptor_test_fixture(&mut buttons);
        buttons
    }

    /// Use the same filtered rows as the view before advertising an activation.
    fn builtin_picker_has_selection(&self) -> Option<bool> {
        Some(match &self.current_view {
            AppView::ClipboardHistoryView { .. } => has_selected_clipboard_entry(self),
            AppView::EmojiPickerView { .. } => has_selected_emoji_entry(self),
            AppView::FileSearchView { selected_index, .. } if !self.file_search_picking_place() => {
                self.selected_file_search_result(*selected_index).is_some()
            }
            AppView::AppLauncherView {
                filter,
                selected_index,
            } => self
                .app_launcher_selected_visible_entry(filter, *selected_index)
                .is_some(),
            AppView::WindowSwitcherView {
                filter,
                selected_index,
            } => self
                .filtered_switcher_windows(filter)
                .nth(*selected_index)
                .is_some(),
            AppView::BrowserTabsView {
                filter,
                selected_index,
            } => self
                .browser_tabs_selected_visible_row(filter, *selected_index)
                .is_some(),
            AppView::BrowserHistoryView {
                filter,
                selected_index,
            } => crate::browser_history::fuzzy_search_browser_history(
                &self.cached_browser_history,
                filter,
            )
            .get(*selected_index)
            .is_some(),
            AppView::CurrentAppCommandsView {
                filter,
                selected_index,
            } => self
                .current_app_commands_selected_visible_row_name(filter, *selected_index)
                .is_some(),
            AppView::ProcessManagerView {
                filter,
                selected_index,
            } => self
                .process_manager_selected_visible_entry(filter, *selected_index)
                .is_some(),
            AppView::FavoritesBrowseView { .. } => self
                .selected_favorite_id()
                .is_some_and(|id| self.favorite_row(&id).available),
            _ => return None,
        })
    }

    fn main_window_footer_buttons_blocked(&self) -> bool {
        self.main_window_modal_owns_keyboard()
    }

    fn main_window_selected_command_block_reason(&self) -> Option<&'static str> {
        if !matches!(self.current_view, AppView::ScriptList) {
            return None;
        }

        match self.painted_main_menu_selected_subject() {
            Some(ResolvedMainMenuSelection::SearchResult { row, .. }) => {
                crate::main_window_preflight::row_block_reason(row)
            }
            Some(ResolvedMainMenuSelection::Calculator { .. }) => None,
            None => Some("No current selected result."),
        }
    }

    /// Views whose actions are all per-entry have a dead ⌘K toggle when no
    /// row is selected. Returns the user-facing reason in that state so both
    /// the footer chip (disabled) and the key press (HUD) explain themselves.
    pub(crate) fn actions_toggle_dead_without_selection_reason(&self) -> Option<&'static str> {
        match &self.current_view {
            AppView::ClipboardHistoryView { .. } if !has_selected_clipboard_entry(self) => {
                Some("Select an entry to see actions")
            }
            AppView::FavoritesBrowseView { .. } if self.selected_favorite_id().is_none() => {
                Some("Select a favorite to see actions")
            }
            _ => None,
        }
    }

    fn main_window_footer_surface(&self) -> Option<&'static str> {
        self.current_view.native_footer_surface()
    }

    /// Quick Terminal footer buttons. Scoped to actions actually meaningful in
    /// the Quick Terminal surface: always Close (⌘W), plus Apply (⌘↩) only
    /// when a tab-AI apply-back route AND its return view are both present.
    /// Run/AI/Actions are intentionally omitted — Quick Terminal shares the
    /// main menu's native footer chrome but not its main-menu-specific actions.
    pub(crate) fn quick_terminal_can_apply_back(&self) -> bool {
        self.tab_ai_harness_apply_back_route.is_some() && self.tab_ai_harness_return_view.is_some()
    }

    pub(crate) fn quick_terminal_can_attach_to_agent_chat(&self) -> bool {
        matches!(self.current_view, AppView::QuickTerminalView { .. })
            && !self.quick_terminal_can_apply_back()
    }

    fn main_window_footer_buttons_for_current_view(
        &self,
        cx: Option<&gpui::App>,
    ) -> Vec<crate::footer_popup::FooterButtonConfig> {
        if self.one_window_view_staged().is_some() {
            return self.standard_main_window_footer_buttons();
        }
        if let Some(buttons) = self.file_search_rename_footer_buttons() {
            return buttons;
        }
        if matches!(self.current_view, AppView::PermissionsWizardView { .. }) {
            use crate::footer_popup::{FooterAction, FooterButtonConfig};

            let enabled = !self.main_window_footer_buttons_blocked();
            return crate::permissions_wizard::PermissionsWizardActions::ALL
                .iter()
                .map(|spec| {
                    let footer_action = match spec.action {
                        crate::permissions_wizard::PermissionsWizardAction::GrantSelected => {
                            FooterAction::Run
                        }
                        crate::permissions_wizard::PermissionsWizardAction::Done => {
                            FooterAction::Close
                        }
                    };
                    FooterButtonConfig::new(footer_action, spec.key, spec.label).enabled(enabled)
                })
                .collect();
        }

        let enabled = !self.main_window_footer_buttons_blocked();
        if let AppView::SettingsView {
            filter,
            selected_index,
        } = &self.current_view
        {
            use crate::footer_popup::{FooterAction, FooterButtonConfig};
            let items = self.get_settings_items();
            let descriptor = selected_settings_action_descriptor(
                &items,
                filter,
                *selected_index,
                self.settings_action_availability(),
            );
            let mut buttons = Vec::new();
            if let Some(descriptor) = descriptor {
                let mut button =
                    FooterButtonConfig::new(FooterAction::Run, "↵", descriptor.primary_verb)
                        .enabled(enabled && descriptor.enabled);
                if let Some(reason) = descriptor.disabled_reason {
                    button = button.disabled_reason(reason);
                }
                buttons.push(button);
            }
            buttons
                .push(FooterButtonConfig::new(FooterAction::Close, "Esc", "Back").enabled(enabled));
            return buttons;
        }

        if matches!(self.current_view, AppView::About { .. }) {
            return about_footer_buttons(enabled);
        }

        if matches!(self.current_view, AppView::MicroPrompt { .. }) {
            return micro_prompt_footer_buttons(enabled);
        }

        if let AppView::SdkReferenceView {
            filter,
            selected_index,
            entries,
        } = &self.current_view
        {
            let has_selection = crate::mcp_resources::sdk_reference_visible_rows(entries, filter)
                .get(*selected_index)
                .is_some();
            return sdk_reference_footer_buttons(enabled, has_selection);
        }

        if let AppView::ScriptTemplateCatalogView {
            filter,
            selected_index,
            templates,
        } = &self.current_view
        {
            let has_selection =
                crate::mcp_resources::script_template_catalog_visible_rows(templates, filter)
                    .get(*selected_index)
                    .is_some();
            return script_template_catalog_footer_buttons(enabled, has_selection);
        }

        if let AppView::CreateAiPresetView { entity } = &self.current_view {
            let can_save = cx.is_some_and(|cx| entity.read(cx).named_values(cx).iter().any(|(key,value)| key == "name" && !value.trim().is_empty()));
            return create_ai_preset_footer_buttons(enabled, can_save);
        }

        if let AppView::NotesBrowseView { search } = &self.current_view {
            if let Some(topic)=&search.topic {use crate::footer_popup::{FooterAction,FooterButtonConfig};return vec![FooterButtonConfig::new(FooterAction::Run,"↵","Save topic").enabled(enabled&&!topic.words.trim().is_empty()),FooterButtonConfig::new(FooterAction::Close,"Esc","Cancel").enabled(enabled)];}
            if search.sheet.is_some(){use crate::footer_popup::{FooterAction,FooterButtonConfig};return vec![FooterButtonConfig::new(FooterAction::Actions,"⌘K","Actions").enabled(enabled),FooterButtonConfig::new(FooterAction::Close,"Esc","Back").enabled(enabled)];}
            let has_selection = Self::notes_browse_selected_visible_row(search).is_some();
            return notes_browse_footer_buttons(enabled, search.destination, has_selection);
        }

        // Quick Terminal: scoped Close (+ optional Apply) — never Run/AI/Actions.
        if matches!(self.current_view, AppView::QuickTerminalView { .. }) {
            let buttons = self.quick_terminal_footer_buttons();
            tracing::debug!(
                target: "script_kit::footer_popup",
                event = "main_window_footer_buttons_resolved",
                view = ?self.current_view,
                button_count = buttons.len(),
                "Resolved Quick Terminal footer buttons"
            );
            return buttons;
        }

        // Full terminal prompt: mirror the keyboard grammar previously shown
        // by its GPUI hint strip through the persistent native footer.
        if matches!(self.current_view, AppView::TermPrompt { .. }) {
            let footer_disabled = self.main_window_footer_buttons_blocked();
            let actions_open = self.show_actions_popup;
            let buttons = term_prompt_footer_buttons(!footer_disabled, actions_open);
            tracing::debug!(
                target: "script_kit::footer_popup",
                event = "main_window_footer_buttons_resolved",
                view = ?self.current_view,
                button_count = buttons.len(),
                "Resolved terminal prompt footer buttons"
            );
            return buttons;
        }

        if let AppView::SelectPrompt { entity, .. } = &self.current_view {
            use crate::footer_popup::{FooterAction, FooterButtonConfig};

            let has_safe_submission = cx.is_some_and(|cx| {
                let prompt = entity.read(cx);
                crate::prompts::select_submission_is_allowed(prompt.multiple, prompt.selected.len())
            });
            let run = if has_safe_submission {
                FooterButtonConfig::new(FooterAction::Run, "↵", "Run")
                    .enabled(!self.main_window_footer_buttons_blocked())
            } else {
                FooterButtonConfig::new(FooterAction::Run, "↵", "Select one")
                    .disabled_reason("no_selection")
            };
            let mut buttons = vec![run];
            if cx.is_some_and(|cx| entity.read(cx).multiple) || self.has_nonempty_sdk_actions() {
                buttons.push(
                    FooterButtonConfig::new(FooterAction::Actions, "⌘K", "Actions")
                        .enabled(!self.main_window_footer_buttons_blocked()),
                );
            }
            return buttons;
        }

        // Flow session (Threadline): the footer mirrors the chat grammar —
        // Send + Actions, with Send honestly disabled while a turn runs.
        if let AppView::FlowSessionView { session_id } = self.current_view {
            let footer_disabled = self.main_window_footer_buttons_blocked();
            let actions_open = self.show_actions_popup;
            let enabled = !footer_disabled;
            let working = self
                .conversations
                .flow_sessions
                .iter()
                .find(|(meta, _)| meta.id == session_id)
                .is_some_and(|(meta, _)| meta.active_turn.is_some());
            let buttons = flow_session_footer_buttons(working, enabled, actions_open);
            tracing::debug!(
                target: "script_kit::footer_popup",
                event = "main_window_footer_buttons_resolved",
                view = ?self.current_view,
                button_count = buttons.len(),
                "Resolved Flow Session footer buttons"
            );
            return buttons;
        }

        // Flow Desk: selected-row verbs come from the same descriptor used by
        // Enter, paint, Actions, and getElements.
        if let AppView::FlowUxView {
            filter,
            selected_index,
            ..
        } = &self.current_view
        {
            use crate::footer_popup::{FooterAction, FooterButtonConfig};

            let footer_disabled = self.main_window_footer_buttons_blocked();
            let actions_open = self.show_actions_popup;
            let enabled = !footer_disabled;
            let descriptor = self
                .flow_desk_rows(filter)
                .get(*selected_index)
                .map(|row| self.flow_desk_row_descriptor(row));
            let mut buttons = Vec::new();
            if let Some(descriptor) = descriptor {
                buttons.push(
                    FooterButtonConfig::new(FooterAction::Run, "↵", descriptor.primary.label())
                        .enabled(enabled),
                );
                if let Some(secondary) = descriptor.secondary {
                    buttons.push(
                        FooterButtonConfig::new(FooterAction::Apply, "⇧↵", secondary.label())
                            .enabled(enabled),
                    );
                }
                if descriptor.actions_available {
                    buttons.push(
                        FooterButtonConfig::new(FooterAction::Actions, "⌘K", "Actions")
                            .selected(actions_open)
                            .enabled(enabled),
                    );
                }
            }
            tracing::debug!(
                target: "script_kit::footer_popup",
                event = "main_window_footer_buttons_resolved",
                view = ?self.current_view,
                button_count = buttons.len(),
                "Resolved Flow Desk footer buttons"
            );
            return buttons;
        }

        if matches!(self.current_view, AppView::DayPage { .. }) {
            let buttons = day_page_footer_buttons(self, cx);
            tracing::debug!(
                target: "script_kit::footer_popup",
                event = "main_window_footer_buttons_resolved",
                view = ?self.current_view,
                button_count = buttons.len(),
                "Resolved Day Page footer buttons"
            );
            return buttons;
        }

        if matches!(self.current_view, AppView::TemplatePrompt { .. }) {
            use crate::footer_popup::{FooterAction, FooterButtonConfig};

            let footer_disabled = self.main_window_footer_buttons_blocked();
            let actions_open = self.show_actions_popup;
            let enabled = !footer_disabled;
            let buttons = vec![
                FooterButtonConfig::new(FooterAction::Run, "↵", "Submit").enabled(enabled),
                FooterButtonConfig::new(FooterAction::Ai, "⇥", "Next Field").enabled(enabled),
                FooterButtonConfig::new(FooterAction::Actions, "⌘K", "Actions")
                    .selected(actions_open)
                    .enabled(enabled),
            ];
            tracing::debug!(
                target: "script_kit::footer_popup",
                event = "main_window_footer_buttons_resolved",
                view = ?self.current_view,
                button_count = buttons.len(),
                "Resolved TemplatePrompt footer buttons"
            );
            return buttons;
        }

        if matches!(self.current_view, AppView::FormPrompt { .. }) {
            use crate::footer_popup::{FooterAction, FooterButtonConfig};

            let footer_disabled = self.main_window_footer_buttons_blocked();
            let actions_open = self.show_actions_popup;
            let enabled = !footer_disabled;
            let buttons = vec![
                FooterButtonConfig::new(FooterAction::Run, "⌘↵", "Submit").enabled(enabled),
                FooterButtonConfig::new(FooterAction::Ai, "⇥", "Next Field").enabled(enabled),
                FooterButtonConfig::new(FooterAction::Actions, "⌘K", "Actions")
                    .selected(actions_open)
                    .enabled(enabled),
            ];
            tracing::debug!(
                target: "script_kit::footer_popup",
                event = "main_window_footer_buttons_resolved",
                view = ?self.current_view,
                button_count = buttons.len(),
                "Resolved FormPrompt footer buttons"
            );
            return buttons;
        }

        if matches!(self.current_view, AppView::ScriptIssuesView { .. }) {
            use crate::footer_popup::{FooterAction, FooterButtonConfig};

            let footer_disabled = self.main_window_footer_buttons_blocked();
            let enabled = !footer_disabled;
            let buttons = vec![
                FooterButtonConfig::new(FooterAction::Run, "↵", "Fix in Agent").enabled(enabled),
                FooterButtonConfig::new(FooterAction::Apply, "⌘C", "Copy Issues").enabled(enabled),
            ];
            tracing::debug!(
                target: "script_kit::footer_popup",
                event = "main_window_footer_buttons_resolved",
                view = ?self.current_view,
                button_count = buttons.len(),
                "Resolved Script Issues footer buttons"
            );
            return buttons;
        }

        if matches!(self.current_view, AppView::EnvPrompt { .. }) {
            use crate::footer_popup::{FooterAction, FooterButtonConfig};

            let footer_disabled = self.main_window_footer_buttons_blocked();
            let enabled = !footer_disabled;
            let buttons =
                vec![FooterButtonConfig::new(FooterAction::Run, "↵", "Submit").enabled(enabled)];
            tracing::debug!(
                target: "script_kit::footer_popup",
                event = "main_window_footer_buttons_resolved",
                view = ?self.current_view,
                button_count = buttons.len(),
                "Resolved EnvPrompt footer buttons"
            );
            return buttons;
        }

        if matches!(self.current_view, AppView::WebcamView { .. }) {
            use crate::footer_popup::{FooterAction, FooterButtonConfig};

            let footer_disabled = self.main_window_footer_buttons_blocked();
            let actions_open = self.show_actions_popup;
            let enabled = !footer_disabled;
            let reviewing = cx.is_some_and(|cx| self.webcam_review_path(cx).is_some());
            let mut buttons = vec![FooterButtonConfig::new(
                FooterAction::Run,
                "↵",
                self.webcam_primary_label(cx),
            )
            .enabled(enabled)];
            if reviewing {
                buttons.push(
                    FooterButtonConfig::new(
                        FooterAction::Copy,
                        crate::prompts::webcam_session::COPY_PATH_SHORTCUT,
                        "Copy Path",
                    )
                    .enabled(enabled),
                );
            }
            buttons.push(
                FooterButtonConfig::new(FooterAction::Actions, "⌘K", "Actions")
                    .selected(actions_open)
                    .enabled(enabled),
            );
            tracing::debug!(
                target: "script_kit::footer_popup",
                event = "main_window_footer_buttons_resolved",
                view = ?self.current_view,
                button_count = buttons.len(),
                "Resolved Webcam footer buttons"
            );
            return buttons;
        }

        if matches!(self.current_view, AppView::PathPrompt { .. }) {
            use crate::footer_popup::{FooterAction, FooterButtonConfig};

            let footer_disabled = self.main_window_footer_buttons_blocked();
            let actions_open = self.show_actions_popup;
            let enabled = !footer_disabled;
            let buttons = vec![
                FooterButtonConfig::new(FooterAction::Run, "↵", "Select").enabled(enabled),
                FooterButtonConfig::new(FooterAction::Actions, "⌘K", "Actions")
                    .selected(actions_open)
                    .enabled(enabled),
            ];
            tracing::debug!(
                target: "script_kit::footer_popup",
                event = "main_window_footer_buttons_resolved",
                view = ?self.current_view,
                button_count = buttons.len(),
                "Resolved PathPrompt footer buttons"
            );
            return buttons;
        }

        if matches!(self.current_view, AppView::DropPrompt { .. }) {
            use crate::footer_popup::{FooterAction, FooterButtonConfig};

            let footer_disabled = self.main_window_footer_buttons_blocked();
            let actions_open = self.show_actions_popup;
            let has_files = match (&self.current_view, cx) {
                (AppView::DropPrompt { entity, .. }, Some(cx)) => {
                    !entity.read(cx).dropped_files.is_empty()
                }
                _ => false,
            };
            let submit_button = if footer_disabled {
                FooterButtonConfig::new(FooterAction::Run, "↵", "Submit").enabled(false)
            } else if has_files {
                FooterButtonConfig::new(FooterAction::Run, "↵", "Submit").enabled(true)
            } else {
                FooterButtonConfig::new(FooterAction::Run, "↵", "Submit")
                    .disabled_reason("no_files")
            };
            let mut buttons = vec![submit_button];
            if actions_open || self.has_nonempty_sdk_actions() {
                buttons.push(
                    FooterButtonConfig::new(FooterAction::Actions, "⌘K", "Actions")
                        .selected(actions_open)
                        .enabled(!footer_disabled),
                );
            }
            tracing::debug!(
                target: "script_kit::footer_popup",
                event = "main_window_footer_buttons_resolved",
                view = ?self.current_view,
                button_count = buttons.len(),
                has_files,
                "Resolved DropPrompt footer buttons"
            );
            return buttons;
        }

        if let AppView::BrowseKitsView {
            selected_index,
            results,
            query,
            ..
        } = &self.current_view
        {
            use crate::footer_popup::{FooterAction, FooterButtonConfig};

            let footer_disabled = self.main_window_footer_buttons_blocked();
            let enabled = !footer_disabled && results.get(*selected_index).is_some();
            let secondary_label = if query.is_empty() {
                "Back"
            } else {
                "Clear Search"
            };
            let buttons = vec![
                FooterButtonConfig::new(FooterAction::Run, "↵", "Install").enabled(enabled),
                FooterButtonConfig::new(FooterAction::Close, "Esc", secondary_label)
                    .enabled(!footer_disabled),
            ];
            tracing::debug!(
                target: "script_kit::footer_popup",
                event = "main_window_footer_buttons_resolved",
                view = ?self.current_view,
                button_count = buttons.len(),
                "Resolved Kit Store browse footer buttons"
            );
            return buttons;
        }

        if let AppView::MigrateV1View {
            filter,
            selected_index,
            board,
        } = &self.current_view
        {
            use crate::footer_popup::{FooterAction, FooterButtonConfig};

            let footer_disabled = self.main_window_footer_buttons_blocked();
            let visible = Self::migrate_visible_rows(&board.rows, filter);
            let selected = visible
                .get(*selected_index)
                .and_then(|row_ix| board.rows.get(*row_ix));
            let buttons = match board.phase {
                MigrateBoardPhase::Report => vec![
                    FooterButtonConfig::new(FooterAction::Run, "↵", "Port all")
                        .enabled(!footer_disabled && !board.rows.is_empty()),
                    FooterButtonConfig::new(FooterAction::Close, "Esc", "Back")
                        .enabled(!footer_disabled),
                ],
                MigrateBoardPhase::Porting => vec![
                    FooterButtonConfig::new(FooterAction::Run, "", "Porting…").enabled(false),
                    FooterButtonConfig::new(FooterAction::Close, "Esc", "Hide").enabled(true),
                ],
                MigrateBoardPhase::Done => vec![
                    FooterButtonConfig::new(FooterAction::Run, "↵", "Port with AI").enabled(
                        !footer_disabled
                            && selected
                                .and_then(|row| row.status.as_deref())
                                .is_some_and(|status| status == "needs-review"),
                    ),
                    FooterButtonConfig::new(FooterAction::Close, "Esc", "Back")
                        .enabled(!footer_disabled),
                ],
                _ => vec![FooterButtonConfig::new(FooterAction::Close, "Esc", "Back")
                    .enabled(!footer_disabled)],
            };
            return buttons;
        }

        if let AppView::InstalledKitsView {
            filter,
            selected_index,
            kits,
            ..
        } = &self.current_view
        {
            use crate::footer_popup::{FooterAction, FooterButtonConfig};

            let footer_disabled = self.main_window_footer_buttons_blocked();
            let enabled = !footer_disabled
                && Self::kit_store_installed_selected_visible_kit(kits, filter, *selected_index)
                    .is_some();
            let buttons = vec![
                FooterButtonConfig::new(FooterAction::Run, "↵", "Update").enabled(enabled),
                FooterButtonConfig::new(FooterAction::Apply, "⌦", "Remove").enabled(enabled),
            ];
            tracing::debug!(
                target: "script_kit::footer_popup",
                event = "main_window_footer_buttons_resolved",
                view = ?self.current_view,
                button_count = buttons.len(),
                "Resolved Kit Store installed footer buttons"
            );
            return buttons;
        }

        // Help: ↵ opens the selected tip's place or types its example, and says which; it's
        // disabled when the tip has neither.
        if let AppView::TipsView {
            filter,
            selected_index,
            entries,
        } = &self.current_view
        {
            use crate::footer_popup::{FooterAction, FooterButtonConfig};

            let footer_disabled = self.main_window_footer_buttons_blocked();
            let visible = script_kit_gpui::tips::visible_tip_indices(entries, filter);
            let selected_tip = visible
                .get(*selected_index)
                .and_then(|index| entries.get(*index));
            let runs = selected_tip.is_some_and(|tip| tip.try_it().is_some());
            let enter_label =
                selected_tip.map_or_else(|| "Try It".to_string(), |tip| tip.enter_label());
            let secondary_label = if filter.trim().is_empty() {
                "Back"
            } else {
                "Clear Search"
            };
            let buttons = vec![
                FooterButtonConfig::new(FooterAction::Run, "↵", enter_label)
                    .enabled(!footer_disabled && runs),
                FooterButtonConfig::new(FooterAction::Close, "Esc", secondary_label)
                    .enabled(!footer_disabled),
            ];
            tracing::debug!(
                target: "script_kit::footer_popup",
                event = "main_window_footer_buttons_resolved",
                view = ?self.current_view,
                button_count = buttons.len(),
                "Resolved Tips footer buttons"
            );
            return buttons;
        }

        if let AppView::EditorPrompt { entity, .. } | AppView::ScratchPadView { entity, .. } =
            &self.current_view
        {
            if cx.is_some_and(|cx| entity.read(cx).cue().is_some()) {
                // The cue view owns Next, Previous and Back. Never advertise Submit here.
                return vec![crate::footer_popup::FooterButtonConfig::new(
                    crate::footer_popup::FooterAction::Actions,
                    "⌘K",
                    "Actions",
                )
                .enabled(!self.main_window_footer_buttons_blocked())];
            }
        }
        if let AppView::DivPrompt { entity, .. } = &self.current_view {
            if cx.is_some_and(|cx| entity.read(cx).reviewing()) {
                return vec![crate::footer_popup::FooterButtonConfig::new(
                    crate::footer_popup::FooterAction::Actions,
                    "⌘K",
                    "Actions",
                )
                .enabled(!self.main_window_footer_buttons_blocked())];
            }
        }
        // EditorPrompt: Enter inserts a newline (submit is ⌘↵/⌘S), so the
        // standard "↵ Run" native footer would lie on this surface.
        if matches!(self.current_view, AppView::EditorPrompt { .. }) {
            use crate::footer_popup::{FooterAction, FooterButtonConfig};

            let footer_disabled = self.main_window_footer_buttons_blocked();
            let actions_open = self.show_actions_popup;
            let buttons = vec![
                FooterButtonConfig::new(FooterAction::Run, "⌘↵", "Submit")
                    .enabled(!footer_disabled),
                FooterButtonConfig::new(FooterAction::Actions, "⌘K", "Actions")
                    .selected(actions_open)
                    .enabled(!footer_disabled),
                FooterButtonConfig::new(FooterAction::Close, "Esc", "Cancel")
                    .enabled(!footer_disabled),
            ];
            tracing::debug!(
                target: "script_kit::footer_popup",
                event = "main_window_footer_buttons_resolved",
                view = ?self.current_view,
                button_count = buttons.len(),
                "Resolved EditorPrompt footer buttons"
            );
            return buttons;
        }

        // A chat composes in the main input: ↵ sends the draft, and ⌘. takes
        // its place while a reply streams.
        if let AppView::ChatPrompt { entity, .. } = &self.current_view {
            use crate::footer_popup::{FooterAction, FooterButtonConfig};
            let streaming = cx.is_some_and(|cx| entity.read(cx).is_streaming());
            let primary = if streaming {
                FooterButtonConfig::new(
                    FooterAction::Stop,
                    crate::components::footer_chrome::FOOTER_AI_STOP_KEY,
                    crate::components::footer_chrome::FOOTER_AI_STOP_LABEL,
                )
            } else {
                FooterButtonConfig::new(FooterAction::Run, "↵", "Send")
            };
            return vec![
                primary.enabled(enabled),
                FooterButtonConfig::new(FooterAction::Actions, "⌘K", "Actions")
                    .selected(self.show_actions_popup)
                    .enabled(enabled),
            ];
        }

        let buttons = self.standard_main_window_footer_buttons();
        tracing::debug!(
            target: "script_kit::footer_popup",
            event = "main_window_footer_buttons_resolved",
            view = ?self.current_view,
            button_count = buttons.len(),
            "Resolved main-window native footer buttons"
        );
        buttons
    }

    /// The shortcuts and triggers, from `?` or the tip in the footer's left corner.
    pub(crate) fn open_help(&mut self, cx: &mut Context<Self>) {
        if matches!(self.current_view, AppView::ScriptList) {
            self.mark_opened_from_main_menu("help");
        }
        let builtins = self.config.get_builtins();
        if let Some(entry) = crate::builtins::resolve_builtin_entry("builtin/tips", &builtins) {
            let _outcome = self.execute_builtin(&entry, cx);
        }
    }

    pub(crate) fn main_window_footer_config(
        &self,
    ) -> Option<crate::footer_popup::MainWindowFooterConfig> {
        self.main_window_footer_config_with_cx(None)
    }

    pub(crate) fn main_window_footer_config_with_cx(
        &self,
        cx: Option<&gpui::App>,
    ) -> Option<crate::footer_popup::MainWindowFooterConfig> {
        use crate::footer_popup::MainWindowFooterConfig;

        let surface = self.main_window_footer_surface()?;
        let buttons = self.main_window_footer_buttons_for_current_view(cx);

        // debug!: resolved on every render frame and every state collection;
        // info-level logging here is per-frame I/O during arrow-key scroll.
        tracing::debug!(
            target: "script_kit::footer_popup",
            event = "main_window_footer_config_resolved",
            view = ?self.current_view,
            surface,
            button_count = buttons.len(),
            "Resolved main-window native footer config"
        );

        let mut config = MainWindowFooterConfig::new(surface, buttons);
        if matches!(self.current_view, AppView::ScriptList) && !self.one_window.in_view() {
            config.left_info = Some(crate::footer_popup::FooterLeftInfo {
                model_name: TODAY_LABEL.to_string(),
                icon_token: Some("calendar".to_string()),
                keycap: Some(TODAY_KEY.to_string()),
                action: Some(crate::footer_popup::FooterAction::Today),
                ..Default::default()
            });
        }
        // Main list slow-filling (explicit tabs:/history: fetch, visible
        // root file search): pair the constellation layer with a braille
        // spinner + per-kind status label in the footer's left slot while
        // it lasts; Today comes back when the list has filled.
        if let Some(kind) = self.main_list_loading_kind() {
            config.left_info = Some(main_list_loading_left_info(
                kind,
                self.main_list_loading_elapsed_secs(),
            ));
        }
        if self.has_launcher_tabs() || self.has_view_band() {
            use crate::footer_popup::{FooterAction,FooterLeftInfo};
            let now=self.one_window_clock(); let line=self.one_window.slot_line(now);
            if line.kind==sk_one_window::SlotKind::Holding || (line.kind==sk_one_window::SlotKind::Recent && (line.hints.iter().any(|(k,_)|k=="⌘Z") || self.one_window.ledger().last().is_some_and(|e|e.age(now)<120_000))) {
                let holding=line.kind==sk_one_window::SlotKind::Holding;
                // Favorites keeps its filter outside the reducer's text. Match
                // the keyboard owner before advertising the kept-change Undo.
                let favorites_text_owns_undo = matches!(self.current_view, AppView::FavoritesBrowseView { .. })
                    && (!self.filter_text.is_empty() || self.one_window_view_staged().is_some());
                let undo=line.hints.iter().any(|(k,_)|k=="⌘Z") && !favorites_text_owns_undo;
                let label=if holding {format!("Stop · {} · {}",line.state_words().unwrap_or("Waiting"),line.title)} else if undo {format!("Undo · {}",line.title)} else {line.title};
                config.left_info=Some(FooterLeftInfo {model_name:label,icon_token:Some(line.icon),keycap:undo.then(||"⌘Z".into()),action:if holding {Some(FooterAction::Stop)}else{undo.then_some(FooterAction::UndoLast)},..Default::default()});
            } else if self.is_pinned {
                config.left_info=Some(FooterLeftInfo {model_name:"Stays open".into(),icon_token:Some("pin".into()),..Default::default()});
            }
        }
        Some(config)
    }

    pub(crate) fn main_window_uses_native_footer(&self) -> bool {
        self.main_window_footer_surface()
            .is_some_and(|expected_surface| {
                // Tahoe glass has one canonical footer owner: the native host
                // in the main NSWindow. Logical visibility flips false before
                // AppKit's exit fade completes, so it must not participate in
                // this ownership decision; doing so paints an in-stage GPUI
                // fallback beside the still-visible detached footer.
                //
                // Do not paint a GPUI fallback on the installation frame
                // either. Non-glass mode still waits for the installed-host
                // receipt before suppressing its fallback.
                crate::footer_popup::glass_scroll_bands_active()
                    || crate::footer_popup::active_main_window_footer_surface()
                        == Some(expected_surface)
            })
    }

    /// With Tahoe glass the native capsules float in the stage, so the footer
    /// slot is only a hover blocker that lets scroll content continue beneath
    /// them. Without glass the main window draws the same capsules itself from
    /// the footer config; `gpui_footer` is for a view that has no config.
    pub(crate) fn main_window_footer_slot(
        &self,
        gpui_footer: gpui::AnyElement,
    ) -> Option<gpui::AnyElement> {
        self.main_window_footer_slot_with_cx(gpui_footer, None)
    }

    pub(crate) fn main_window_footer_slot_with_cx(
        &self,
        gpui_footer: gpui::AnyElement,
        cx: Option<&gpui::App>,
    ) -> Option<gpui::AnyElement> {
        if crate::footer_popup::glass_scroll_bands_active() && self.main_window_uses_native_footer()
        {
            return Some(
                crate::components::prompt_layout_shell::render_native_main_window_footer_hover_blocker(),
            );
        }
        Some(match self.main_window_footer_config_with_cx(cx) {
            Some(config) => {
                crate::components::footer_chrome::render_main_window_footer_config_rail(
                    config,
                    |action, _window, _cx| {
                        crate::footer_popup::dispatch_main_window_footer_capsule(action);
                    },
                )
            }
            None => gpui_footer,
        })
    }

    fn handle_main_footer_action(
        &mut self,
        action: crate::footer_popup::FooterAction,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        tracing::info!(
            target: "script_kit::footer_popup",
            event = "main_window_footer_action_dispatch",
            source = "native_footer",
            action = ?action,
            view = ?self.current_view,
            main_window_mode = ?self.main_window_mode,
            "Dispatching main-window footer action"
        );

        if self.main_window_footer_config_with_cx(Some(&*cx)).is_none()
            || (!window.is_owned_hidden() && !crate::is_main_window_visible())
        {
            tracing::info!(
                target: "script_kit::footer_popup",
                event = "main_window_footer_action_ignored_inactive_surface",
                source = "native_footer",
                action = ?action,
                view = ?self.current_view,
                main_window_mode = ?self.main_window_mode,
                "Ignored native footer action because current view is not using the native footer"
            );
            return;
        }

        self.dispatch_main_window_footer_action(action, window, cx, "native_footer");
    }

    pub(crate) fn sync_main_footer_popup(
        &mut self,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        self.ensure_main_footer_action_listener(window, cx);

        let config = if window.is_owned_hidden() || crate::is_main_window_visible() {
            self.main_window_footer_config_with_cx(Some(&*cx))
        } else {
            None
        };

        tracing::debug!(
            target: "script_kit::footer_popup",
            event = "main_window_footer_sync",
            view = ?self.current_view,
            show = config.is_some(),
            surface = config.as_ref().map(|c| c.surface).unwrap_or("none"),
            button_count = config.as_ref().map(|c| c.buttons.len()).unwrap_or(0),
            "Syncing native main window footer"
        );

        if !crate::footer_popup::footer_config_matches(window.window_handle(), config.as_ref()) {
            self.mark_main_presentation_changed();
        }
        crate::footer_popup::sync_main_footer_popup(window, config.as_ref(), &mut *cx);
    }

    /// The global working-directory footer chip, sourced from `spine_cwd_label`
    /// so the main menu and Agent Chat show the same persistent cwd. Returns
    /// `None` only when no cwd is established.
    pub(crate) fn global_footer_cwd_chip(&self) -> Option<crate::footer_popup::FooterCwdChip> {
        self.spine_cwd_label
            .as_ref()
            .map(|label| crate::footer_popup::FooterCwdChip {
                label: label.clone(),
                icon_token: "folder".to_string(),
                key: Some("⇥".to_string()),
                tooltip: None,
            })
    }

    /// Combined "Agent · Model" footer label, derived from the persisted goose
    /// provider/model selection (`spine_agent_label` / `spine_model_label`).
    /// Returns `None` when neither label is known so the chip stays hidden.
    pub(crate) fn agent_model_footer_label(&self) -> Option<String> {
        let label = match (
            self.spine_agent_label.as_ref(),
            self.spine_model_label.as_ref(),
        ) {
            (Some(agent), Some(model)) => format!("{agent} · {model}"),
            (Some(agent), None) => agent.clone(),
            (None, Some(model)) => model.clone(),
            (None, None) => return None,
        };
        // Cached lookup; the first AI use starts the browser sign-in.
        let signed_out = self
            .spine_provider_id
            .as_deref()
            .is_some_and(crate::ai::agent_chat::goose::sign_in::needs_sign_in);
        Some(if signed_out {
            format!("{label} · Not signed in")
        } else {
            label
        })
    }

    /// Same accessible destination and shortcut hints as the painted line. Live speech is
    /// a local preview, not part of the passive protocol projection.
    pub(crate) fn observable_prompt_header(&self)->crate::one_window::slot_line::SlotLineView {let mut header=self.prompt_header_context();if self.cursor_dictation_pending(){header.line.sub.clear();}header}
    pub(crate) fn personal_pin_style(&self) -> sk_one_window::personal::PinStyle {
        let recording = self.one_window_host.cursor_voice.active.as_ref().is_some_and(|s| !s.stopped) || crate::dictation::is_dictation_recording();
        self.one_window.personal_rules().pin(recording)
    }
    pub(crate) fn prompt_header_context(&self) -> crate::one_window::slot_line::SlotLineView {
        let mut header=crate::one_window::slot_line::SlotLineView::of(
            &self.one_window,
            &self.slot_dimmer,
            self.one_window_clock(),
            self.is_pinned,
        );
        header.pin_style = self.personal_pin_style();
        if let Some(s)=self.one_window_host.cursor_voice.active.as_ref(){
            header.line.kind=sk_one_window::SlotKind::Typing;header.line.icon="mic".into();header.line.label.clear();header.line.title=if s.stopped{"Finishing dictation".into()}else{s.route.title(&s.label)};header.line.sub=s.partial.split_whitespace().collect::<Vec<_>>().join(" ");header.line.progress=None;header.line.lit=true;header.line.failed=false;header.line.hints=Vec::new();
            if s.journal_failed.load(std::sync::atomic::Ordering::Acquire){header.line.sub="Audio recovery unavailable".into();}
            if !s.stopped {
                if let Some(key)=&s.keys.switch_label {header.line.hints.push((key.clone(),if s.route==CursorRoute::Kit{format!("Write in {}",s.label)}else{"Use in Kit".into()}));}
                else if s.keys.switch_unavailable {header.line.sub="Switch shortcut unavailable".into();}
            }
            if s.keys.cancel_available {header.line.hints.push(("Esc".into(),"Cancel".into()));}
            header.style.hints=true;header.style.opacity=1.;header.dim.to=1.;
        }
        header
    }

    pub(crate) fn render_main_view_slot_line(
        &self,
        menu_def: crate::designs::MainMenuThemeDef,
    ) -> gpui::AnyElement {
        self.render_main_view_slot_line_with_pin(menu_def, self.is_pinned)
    }

    pub(crate) fn render_main_view_slot_line_with_pin(
        &self,
        menu_def: crate::designs::MainMenuThemeDef,
        show_pin: bool,
    ) -> gpui::AnyElement {
        self.tab_status_renderer(show_pin)(&self.theme, menu_def)
    }

    pub(crate) fn tab_status_renderer(&self, show_pin:bool) -> crate::components::subject_tab_bar::RenderStatus {
        let mut header=self.prompt_header_context();
        header.pinned=show_pin;
        let recording=self.one_window_host.cursor_voice.active.as_ref().filter(|s|!s.stopped).map(|s|(s.app.clone(),s.generation));
        std::rc::Rc::new(move |theme,def| {
            let line=header.render(theme,def);
            let Some((owner,generation))=recording.clone() else {return line};
            gpui::div().id("dictation-toggle-kit").debug_selector(|| "dictation-toggle-kit".into()).role(gpui::Role::Button)
                .aria_label("Switch dictation destination").child(line).on_click(move |_,_,cx| {
                    let _=owner.update(cx,|app,cx| {if app.one_window_host.cursor_voice.active.as_ref().is_some_and(|s|s.generation==generation){app.toggle_cursor_kit(cx);}});
                }).into_any_element()
        })
    }

    /// Recording's actionable status is already in the band; do not duplicate
    /// it in the reserved top zone of a body-owned editor.
    pub(crate) fn body_context_top(&self, def:crate::designs::MainMenuThemeDef)->gpui::AnyElement {
        if self.cursor_dictation_pending() {gpui::div().into_any_element()} else {self.render_main_view_slot_line(def)}
    }

    /// Body-owned editors keep their existing editable control. Their context
    /// occupies the top zone; the strip uses the same baseline as filterable lists.
    pub(crate) fn render_body_owned_header(&self, menu_def: crate::designs::MainMenuThemeDef, cx: &Context<Self>) -> gpui::AnyElement {
        use crate::components::main_view_chrome::{render_main_view_header_with_context_outset, MainViewHeaderChrome};
        render_main_view_header_with_context_outset(MainViewHeaderChrome::tabbed(menu_def,
            self.render_view_band(cx), self.body_context_top(menu_def)), menu_def.header_info_bar.context_edge_outset_x)
    }

    pub(crate) fn toggle_logs(&mut self, cx: &mut Context<Self>) {
        self.show_logs = !self.show_logs;
        self.mark_main_data_changed();
        self.mark_main_presentation_changed();
        cx.notify();
    }

    /// Toggle the focused-info panel visibility (Cmd+I / "Show Info" action).
    pub(crate) fn toggle_info_panel(&mut self, cx: &mut Context<Self>) {
        self.reset_main_list_boundary_affordance(
            crate::scrolling::boundary_affordance::SettleReason::Reset,
        );
        self.show_info_panel = !self.show_info_panel;
        tracing::info!(
            category = "UI",
            event = "toggle_info_panel",
            visible = self.show_info_panel,
            "Info panel toggled"
        );
        cx.notify();
    }

    /// Calculate view type and item count for window sizing.
    /// Extracted from update_window_size for reuse.
    pub(crate) fn calculate_window_size_params(&mut self) -> Option<(ViewType, usize)> {
        self.calculate_window_size_params_with_app(None)
    }

    pub(crate) fn calculate_window_size_params_with_app(
        &mut self,
        cx: Option<&gpui::App>,
    ) -> Option<(ViewType, usize)> {
        match &self.current_view {
            AppView::ScriptList => {
                // Get grouped results which includes section headers (cached)
                let (grouped_items, _) = self.get_grouped_results_cached();
                let count = grouped_items.len();
                let view_type = match self.main_window_mode {
                    MainWindowMode::Full => ViewType::ScriptList,
                    MainWindowMode::Mini => ViewType::MainWindow,
                };
                Some((view_type, count))
            }
            AppView::About { .. } => Some((ViewType::DivPrompt, 0)),
            // Choice prompts are sized from the choices the script declared, never from what
            // the filter leaves, so typing never resizes them.
            AppView::ArgPrompt { choices, .. } => {
                if choices.is_empty() {
                    Some((ViewType::ArgPromptNoChoices, 0))
                } else {
                    Some((ViewType::ArgPromptWithChoices, choices.len()))
                }
            }
            AppView::MiniPrompt { choices, .. } => Some((mini_prompt_view_type(), choices.len())),
            AppView::MicroPrompt { .. } => Some((ViewType::MicroPrompt, 0)),
            AppView::DivPrompt { .. } => Some((ViewType::DivPrompt, 0)),
            AppView::FormPrompt { .. } => Some((ViewType::DivPrompt, 0)), // Use DivPrompt size for forms
            AppView::EditorPrompt { .. } => Some((ViewType::EditorPrompt, 0)),
            AppView::SelectPrompt { entity, .. } => Some((
                ViewType::SelectPrompt,
                cx.map(|cx| entity.read(cx).choices.len()).unwrap_or(1),
            )),
            AppView::PathPrompt { .. } => Some((ViewType::DivPrompt, 0)),
            AppView::EnvPrompt { .. } => Some((ViewType::DivPrompt, 0)),
            AppView::DropPrompt { .. } => Some((ViewType::DivPrompt, 0)), // Drop prompt uses div size for drop zone
            AppView::TemplatePrompt { .. } => Some((ViewType::DivPrompt, 0)), // Template prompt uses div size
            AppView::ChatPrompt { .. } => {
                Some((compact_ai_view_type_for_mode(self.main_window_mode), 0))
            }
            AppView::TermPrompt { .. } => Some((ViewType::TermPrompt, 0)),
            AppView::ActionsDialog => {
                // Actions dialog is an overlay, don't resize
                None
            }
            // Preview/detail builtins widen from the mini launcher without
            // increasing height, so the shared header/input stays fixed.
            // View state only - data comes from self fields
            AppView::ClipboardHistoryView { filter, .. } => {
                let entries = &self.cached_clipboard_entries;
                let filtered_count = if filter.is_empty() {
                    entries.len()
                } else {
                    let filter_lower = filter.to_lowercase();
                    entries
                        .iter()
                        .filter(|e| e.text_preview.to_lowercase().contains(&filter_lower))
                        .count()
                };
                Some((ViewType::MainWindow, filtered_count))
            }
            AppView::EmojiPickerView {
                filter,
                selected_category,
                ..
            } => {
                let row_count = crate::emoji::filtered_grid_row_count(
                    filter,
                    *selected_category,
                    &self.emoji_head,
                );
                Some((ViewType::MainWindow, row_count))
            }
            AppView::AppLauncherView { filter, .. } => {
                let apps = &self.apps;
                let filtered_count = if filter.is_empty() {
                    apps.len()
                } else {
                    let filter_lower = filter.to_lowercase();
                    apps.iter()
                        .filter(|a| a.name.to_lowercase().contains(&filter_lower))
                        .count()
                };
                Some((ViewType::MainWindow, filtered_count))
            }
            AppView::WindowSwitcherView { filter, .. } => {
                let windows = &self.cached_windows;
                let filtered_count = if filter.is_empty() {
                    windows.len()
                } else {
                    let filter_lower = filter.to_lowercase();
                    windows
                        .iter()
                        .filter(|w| {
                            w.title.to_lowercase().contains(&filter_lower)
                                || w.app.to_lowercase().contains(&filter_lower)
                        })
                        .count()
                };
                Some((ViewType::MainWindow, filtered_count))
            }
            AppView::ProcessManagerView { filter, .. } => {
                let filtered_count = if filter.is_empty() {
                    self.cached_processes.len()
                } else {
                    let filter_lower = filter.to_lowercase();
                    self.cached_processes
                        .iter()
                        .filter(|p| p.script_path.to_lowercase().contains(&filter_lower))
                        .count()
                };
                Some((ViewType::MainWindow, filtered_count))
            }
            AppView::FlowUxView { filter, .. } => {
                let cwd = self.flow_ux_cwd();
                let roster = crate::flows::catalog::flow_catalog().roster_for(&cwd);
                let count = crate::flows::catalog::filter_flows(&roster.flows, filter).len();
                Some((ViewType::MainWindow, count))
            }
            AppView::CurrentAppCommandsView { filter, .. } => {
                let filtered_count = if filter.is_empty() {
                    self.cached_current_app_entries.len()
                } else {
                    let filter_lower = filter.to_lowercase();
                    self.cached_current_app_entries
                        .iter()
                        .filter(|e| {
                            e.name.to_lowercase().contains(&filter_lower)
                                || e.keywords.iter().any(|k| k.contains(&filter_lower))
                        })
                        .count()
                };
                Some((ViewType::MainWindow, filtered_count))
            }
            AppView::BrowserTabsView { filter, .. } => {
                let filtered_count = if filter.is_empty() {
                    self.cached_browser_tabs.len()
                } else {
                    crate::browser_tabs::fuzzy_search_browser_tabs(
                        &self.cached_browser_tabs,
                        filter,
                    )
                    .len()
                };
                Some((ViewType::MainWindow, filtered_count))
            }
            AppView::ScratchPadView { .. } => Some((ViewType::EditorPrompt, 0)),
            AppView::QuickTerminalView { .. } => Some((ViewType::TermPrompt, 0)),
            AppView::FlowSessionView { .. } => Some((ViewType::MainWindow, 0)),
            AppView::WebcamView { .. } => Some((ViewType::DivPrompt, 0)),
            AppView::FileSearchView {
                ref query,
                presentation,
                ..
            } => {
                let results = &self.cached_file_results;
                let filtered_count = if query.is_empty() {
                    results.len()
                } else {
                    let query_lower = query.to_lowercase();
                    results
                        .iter()
                        .filter(|r| r.name.to_lowercase().contains(&query_lower))
                        .count()
                };
                let view_type = match presentation {
                    FileSearchPresentation::Mini => ViewType::MainWindow,
                    FileSearchPresentation::Full => ViewType::MainWindow,
                };
                Some((view_type, filtered_count))
            }
            AppView::ProfileSearchView { filter, .. } => Some((
                ViewType::MainWindow,
                self.profile_search_visible_len(filter),
            )),
            AppView::ThemeChooserView { ref filter, .. } => {
                // Size against the unified catalog (user themes + presets) so
                // the window height matches what the gallery actually shows.
                let catalog = Self::theme_chooser_catalog();
                let filtered_count =
                    Self::theme_chooser_catalog_filtered_indices(filter, &catalog).len();
                Some((ViewType::MainWindow, filtered_count))
            }
            AppView::CreationFeedback { .. } => Some((ViewType::DivPrompt, 0)),
            AppView::ScriptIssuesView { .. } => Some((ViewType::ArgPromptNoChoices, 0)),
            AppView::SdkReferenceView {
                entries, filter, ..
            } => {
                let (_, count) =
                    crate::mcp_resources::sdk_reference_dataset_and_visible_counts(entries, filter);
                Some((ViewType::MainWindow, count))
            }
            AppView::TipsView {
                entries, filter, ..
            } => {
                let count = script_kit_gpui::tips::visible_tip_indices(entries, filter).len();
                Some((ViewType::MainWindow, count))
            }
            AppView::ScriptTemplateCatalogView {
                templates, filter, ..
            } => {
                let (_, count) =
                    crate::mcp_resources::script_template_catalog_dataset_and_visible_counts(
                        templates, filter,
                    );
                Some((ViewType::MainWindow, count))
            }
            AppView::NamingPrompt { .. } => Some((ViewType::ArgPromptNoChoices, 0)),
            AppView::BrowseKitsView { results, .. } => Some((ViewType::MainWindow, results.len())),
            AppView::MigrateV1View { filter, board, .. } => Some((
                ViewType::MainWindow,
                Self::migrate_visible_rows(&board.rows, filter).len(),
            )),
            AppView::InstalledKitsView { filter, kits, .. } => Some((
                ViewType::MainWindow,
                Self::kit_store_installed_visible_rows(kits, filter).len(),
            )),
            AppView::SearchAiPresetsView { .. } => {
                // Presets list - defaults (5) + user presets
                let count = crate::ai::presets::load_presets()
                    .map(|p| 5 + p.len())
                    .unwrap_or(5);
                Some((ViewType::MainWindow, count))
            }
            AppView::CreateAiPresetView { .. } => {
                // Fixed-size form with 3 fields
                Some((ViewType::ArgPromptNoChoices, 0))
            }
            AppView::SettingsView { .. } => Some((ViewType::MainWindow, 0)),
            AppView::PermissionsWizardView { .. } => Some((ViewType::MainWindow, 0)),
            AppView::FavoritesBrowseView { .. } => Some((ViewType::MainWindow, 0)),
            AppView::BrowserHistoryView { filter, .. } => Some((
                ViewType::MainWindow,
                crate::browser_history::fuzzy_search_browser_history(
                    &self.cached_browser_history,
                    filter,
                )
                .len(),
            )),
            AppView::NotesBrowseView { search } => {
                Some((ViewType::MainWindow, search.state.rows().len()))
            }
            AppView::DayPage { .. } => Some((ViewType::MainWindow, 0)),
        }
    }

    pub(crate) fn set_main_window_mode(
        &mut self,
        mode: MainWindowMode,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
        source: &'static str,
    ) {
        let old = self.main_window_mode;
        if old == mode {
            return;
        }

        self.reset_main_list_boundary_affordance(
            crate::scrolling::boundary_affordance::SettleReason::Reset,
        );
        self.main_window_mode = mode;

        if let AppView::ChatPrompt { entity, .. } = &self.current_view {
            let entity = entity.clone();
            entity.update(cx, |chat, _cx| {
                chat.set_mini_mode(mode == MainWindowMode::Mini);
            });
        }

        let shared_actions_open = self.show_actions_popup;
        let detached_actions_open = crate::actions::is_actions_window_open();
        if shared_actions_open {
            if let super::actions_dialog::ActionsSupport::SharedDialog(host) =
                self.actions_support_for_view()
            {
                self.close_actions_popup(host, window, cx);
            } else {
                self.clear_actions_popup_state();
            }
        }
        if detached_actions_open {
            crate::actions::close_actions_window(cx);
        }

        self.update_window_size_deferred(window, cx);
        self.sync_main_footer_popup(window, cx);
        tracing::info!(
            target: "script_kit::window_mode",
            event = "main_window_mode_changed",
            source,
            old = ?old,
            new = ?mode,
            view = ?self.current_view,
            "Main window mode changed atomically"
        );
    }

    pub(crate) fn set_main_window_mode_state_only(
        &mut self,
        mode: MainWindowMode,
        cx: &mut Context<Self>,
        source: &'static str,
    ) {
        let old = self.main_window_mode;
        if old == mode {
            return;
        }

        self.reset_main_list_boundary_affordance(
            crate::scrolling::boundary_affordance::SettleReason::Reset,
        );
        self.main_window_mode = mode;
        if let AppView::ChatPrompt { entity, .. } = &self.current_view {
            let entity = entity.clone();
            entity.update(cx, |chat, _cx| {
                chat.set_mini_mode(mode == MainWindowMode::Mini);
            });
        }
        tracing::info!(
            target: "script_kit::window_mode",
            event = "main_window_mode_changed",
            source,
            old = ?old,
            new = ?mode,
            view = ?self.current_view,
            "Main window mode changed without window handle"
        );
    }

    /// Calculate sizing only when the current view still matches the caller's
    /// expected async resize target.
    pub(crate) fn calculate_window_size_params_if_current_view(
        &mut self,
        reason: &'static str,
        is_expected_view: impl FnOnce(&AppView) -> bool,
    ) -> Option<(ViewType, usize)> {
        if !is_expected_view(&self.current_view) {
            tracing::debug!(
                target: "WINDOW_RESIZE",
                reason,
                current_view = ?self.current_view,
                "Skipping stale deferred resize for inactive view"
            );
            return None;
        }

        self.calculate_window_size_params()
    }

    /// Update window size using deferred execution (SAFE during render/event cycles).
    ///
    /// Uses Window::defer to schedule the resize at the end of the current effect cycle,
    /// preventing RefCell borrow conflicts that can occur when calling platform APIs
    /// during GPUI's render or event processing.
    ///
    /// Use this version when you have access to `window` and `cx`.
    pub(crate) fn update_window_size_deferred(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Content-aware mini mode sizing bypasses the flat (ViewType, item_count) path.
        if matches!(self.current_view, AppView::ScriptList)
            && self.main_window_mode == MainWindowMode::Mini
        {
            let (grouped_items, _) = self.get_grouped_results_cached();
            let sizing = main_window_sizing_from_grouped_items(&grouped_items);
            let target_height = crate::window_resize::height_for_main_window(sizing);
            crate::window_resize::log_main_window_sizing(
                crate::window_resize::ResizeReason::FilterChanged,
                sizing,
                f32::from(target_height),
            );
            crate::window_resize::defer_resize_to_main_window(sizing, window, &mut *cx);
            return;
        }

        if let Some((view_type, item_count)) = self.calculate_window_size_params() {
            crate::window_resize::defer_resize_to_view(view_type, item_count, window, &mut *cx);
        }
    }

    /// Update window size synchronously.
    ///
    /// SAFETY: Only call from async handlers (cx.spawn closures, message handlers)
    /// that run OUTSIDE the GPUI render cycle. Calling during render will cause
    /// RefCell borrow panics.
    ///
    /// Prefer `update_window_size_deferred` when you have window/cx access.
    pub(crate) fn update_window_size(&mut self) {
        // Content-aware mini mode sizing bypasses the flat (ViewType, item_count) path.
        if matches!(self.current_view, AppView::ScriptList)
            && self.main_window_mode == MainWindowMode::Mini
        {
            let (grouped_items, _) = self.get_grouped_results_cached();
            let sizing = main_window_sizing_from_grouped_items(&grouped_items);
            let target_height = crate::window_resize::height_for_main_window(sizing);
            crate::window_resize::log_main_window_sizing(
                crate::window_resize::ResizeReason::GroupedResultsChanged,
                sizing,
                f32::from(target_height),
            );
            crate::window_resize::resize_to_main_window_sync(sizing);
            return;
        }

        if let Some((view_type, item_count)) = self.calculate_window_size_params() {
            crate::window_resize::resize_to_view_sync(view_type, item_count);
        }
    }

    /// Resize the current surface to its canonical height while restoring an
    /// explicit width.
    pub(crate) fn resize_current_view_to_width(&mut self, target_width: f32) {
        if !target_width.is_finite() || target_width <= 0.0 {
            self.update_window_size();
            return;
        }

        // Content-aware mini mode sizing bypasses the flat (ViewType, item_count) path.
        if matches!(self.current_view, AppView::ScriptList)
            && self.main_window_mode == MainWindowMode::Mini
        {
            let (grouped_items, _) = self.get_grouped_results_cached();
            let sizing = main_window_sizing_from_grouped_items(&grouped_items);
            let target_height = crate::window_resize::height_for_main_window(sizing);
            crate::window_resize::log_main_window_sizing(
                crate::window_resize::ResizeReason::GroupedResultsChanged,
                sizing,
                f32::from(target_height),
            );
            let width = if self.main_window_mode == MainWindowMode::Mini {
                crate::window_resize::width_for_view(ViewType::MainWindow).unwrap_or(target_width)
            } else {
                target_width
            };
            crate::window_resize::resize_first_window_to_size(target_height, Some(width));
            return;
        }

        if let Some((view_type, item_count)) = self.calculate_window_size_params() {
            let target_height = crate::window_resize::height_for_view(view_type, item_count);
            let width = if self.main_window_mode == MainWindowMode::Mini {
                crate::window_resize::width_for_view(ViewType::MainWindow).unwrap_or(target_width)
            } else {
                target_width
            };
            crate::window_resize::resize_first_window_to_size(target_height, Some(width));
        }
    }

    /// Try to insert text into the current prompt's input field.
    ///
    /// Returns `true` when the current view accepted the text (i.e. there is an
    /// active prompt with an input field), `false` otherwise.  Used by dictation
    /// to decide whether to fall back to paste-to-frontmost-app.
    /// Returns `true` when the launcher/main-menu filter is active and can
    /// accept dictated text (i.e. `AppView::ScriptList`).
    pub(crate) fn can_accept_dictation_into_main_filter(&self) -> bool {
        matches!(self.current_view, AppView::ScriptList)
    }

    /// Returns `true` when the current view can accept dictated text directly.
    pub(crate) fn can_accept_dictation_into_prompt(&self) -> bool {
        matches!(
            &self.current_view,
            AppView::ArgPrompt { .. }
                | AppView::MiniPrompt { .. }
                | AppView::MicroPrompt { .. }
                | AppView::PathPrompt { .. }
                | AppView::SelectPrompt { .. }
                | AppView::EnvPrompt { .. }
                | AppView::TemplatePrompt { .. }
                | AppView::FormPrompt { .. }
                | AppView::FileSearchView { .. }
        )
    }

    pub(crate) fn try_set_prompt_input(&mut self, text: String, cx: &mut Context<Self>) -> bool {
        match &mut self.current_view {
            AppView::ArgPrompt { .. } => {
                self.filter_text = text.clone();
                self.pending_filter_sync = true;
                self.arg_input.set_text(text);
                self.set_arg_selected_index(0);
                self.arg_list_scroll_handle
                    .scroll_to_item(0, ScrollStrategy::Top);
                self.mark_main_data_changed();
                if !crate::runtime_policy::is_owned_evaluation() {
                    self.update_window_size();
                }
                cx.notify();
                true
            }
            AppView::MiniPrompt { .. } | AppView::MicroPrompt { .. } => {
                self.filter_text = text.clone();
                self.pending_filter_sync = true;
                self.arg_input.set_text(text);
                self.set_arg_selected_index(0);
                self.arg_list_scroll_handle
                    .scroll_to_item(0, ScrollStrategy::Top);
                self.mark_main_data_changed();
                if !crate::runtime_policy::is_owned_evaluation() {
                    self.update_window_size();
                }
                cx.notify();
                true
            }
            AppView::PathPrompt { entity, .. } => {
                entity.update(cx, |prompt, cx| prompt.set_input(text, cx));
                true
            }
            AppView::SelectPrompt { entity, .. } => {
                entity.update(cx, |prompt, cx| prompt.set_input(text, cx));
                true
            }
            AppView::EnvPrompt { entity, .. } => {
                entity.update(cx, |prompt, cx| prompt.set_input(text, cx));
                true
            }
            AppView::TemplatePrompt { entity, .. } => {
                entity.update(cx, |prompt, cx| prompt.set_input(text, cx));
                true
            }
            AppView::FormPrompt { entity, .. } => {
                entity.update(cx, |prompt, cx| prompt.set_input(text, cx));
                true
            }
            AppView::ChatPrompt { entity, .. } => {
                entity.update(cx, |prompt, cx| prompt.set_input(text, cx));
                true
            }
            AppView::FileSearchView {
                query,
                selected_index,
                ..
            } => {
                let results = match ScriptListApp::resolve_file_search_results(&text) {
                    Ok(results) => results,
                    Err(error) => {
                        self.notice_failed(format!("File search failed: {error}"), cx);
                        return true;
                    }
                };
                logging::log(
                    "EXEC",
                    &format!(
                        "File search setInput '{}' found {} results",
                        text,
                        results.len()
                    ),
                );
                *query = text.clone();
                *selected_index = 0;
                self.update_file_search_results(results);
                self.file_search_scroll_handle
                    .scroll_to_item(0, ScrollStrategy::Top);
                self.filter_text = text;
                self.pending_filter_sync = true;
                cx.notify();
                true
            }
            _ => false,
        }
    }

    pub(crate) fn set_prompt_input(&mut self, text: String, cx: &mut Context<Self>) {
        let _ = self.try_set_prompt_input(text, cx);
    }

    /// Helper to get filtered arg choices without cloning
    pub(crate) fn get_filtered_arg_choices<'a>(&self, choices: &'a [Choice]) -> Vec<&'a Choice> {
        if self.arg_input.is_empty() {
            choices.iter().collect()
        } else {
            let filter = self.arg_input.text().to_lowercase();
            choices
                .iter()
                .filter(|c| c.name.to_lowercase().contains(&filter))
                .collect()
        }
    }

    pub(crate) fn focus_main_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focused_input = FocusedInput::MainFilter;
        let input_state = self.gpui_input_state.clone();
        input_state.update(cx, |state, cx| {
            state.focus(window, cx);
        });
    }

    /// Apply a dictated transcript to the launcher's shared main-filter input.
    ///
    /// Returns `true` when the launcher was active and the text was applied,
    /// `false` otherwise (caller should fall back to frontmost-app paste).
    pub(crate) fn try_set_main_window_filter_from_dictation(
        &mut self,
        text: String,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.can_accept_dictation_into_main_filter() {
            return false;
        }

        let text = crate::components::text_input::core::normalize_single_line_text(text);

        tracing::info!(
            category = "DICTATION",
            event = "dictation_set_main_window_filter",
            text_len = text.len(),
            "Applying dictated transcript to launcher filter"
        );

        self.filter_text = text.clone();
        self.pending_filter_sync = true;
        self.pending_focus = Some(FocusTarget::MainFilter);
        self.focused_input = FocusedInput::MainFilter;
        self.hovered_index = None;
        self.selected_index = 0;
        self.queue_filter_compute(text, cx);
        cx.notify();
        true
    }

    /// Clear the cached preflight receipt so it is rebuilt on the next
    /// call to `rebuild_main_window_preflight_if_needed`.
    /// Kept as explicit API for context-chip toggles and view transitions.
    #[allow(dead_code)]
    pub(crate) fn invalidate_main_window_preflight(&mut self) {
        self.cached_main_window_preflight = None;
        self.main_window_preflight_cache_key.clear();
    }

    /// Rebuild the preflight receipt when the cache key has changed.
    /// Call this from mutation paths (filter change, selection change)
    /// — never from `render()`.
    ///
    /// The cache key covers the row-shaping inputs (filter text + view).
    /// When only `selected_index` changed — the arrow-key scroll hot path —
    /// the cached receipt's visible rows/fingerprints/counts are still valid,
    /// so only the selection-dependent fields are refreshed (O(1)) instead of
    /// rebuilding the full O(visible rows) receipt on every keypress.
    pub(crate) fn rebuild_main_window_preflight_if_needed(&mut self) {
        let rows_key = format!("{}:{:?}", self.filter_text, self.current_view);
        if rows_key == self.main_window_preflight_cache_key {
            let Some(mut receipt) = self.cached_main_window_preflight.take() else {
                // Rows unchanged and the view is not preflight-eligible;
                // selection changes cannot make it eligible.
                return;
            };
            if receipt.selected_index != self.selected_index {
                crate::main_window_preflight::refresh_main_window_preflight_selection(
                    self,
                    &mut receipt,
                );
                if crate::logging::filter_perf_trace_enabled() {
                    crate::main_window_preflight::log_main_window_preflight_receipt(&receipt);
                }
            } else if let Some(action) = receipt
                .enter_action
                .as_mut()
                .filter(|_| self.one_window_owns_list())
            {
                // A reading can settle on the same row. Keep the cached rows, but
                // report the label the real Return capsule shows at this instant.
                action.label = self.main_window_primary_action_label();
            }
            self.cached_main_window_preflight = Some(receipt);
            return;
        }
        self.main_window_preflight_cache_key = rows_key;
        let receipt = crate::main_window_preflight::build_main_window_preflight_receipt(self);
        if crate::logging::filter_perf_trace_enabled() {
            if let Some(ref r) = receipt {
                crate::main_window_preflight::log_main_window_preflight_receipt(r);
            }
        }
        self.cached_main_window_preflight = receipt;
    }
}

#[cfg(test)]
#[path = "ui_window_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "ui_window_enter_button_property_tests.rs"]
mod enter_button_property_tests;

#[path = "quick_terminal_footer.rs"]
mod quick_terminal_footer;

include!("ui_window_footer_helpers.rs");
include!("ui_window_context_chips.rs");
include!("ui_window_interaction_helpers.rs");
