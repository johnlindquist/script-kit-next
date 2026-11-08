//! Adapt view state to the same strip as the launcher. Selecting an action context
//! opens the existing ⌘K panel; it never pastes, opens a file, or submits a script.
use crate::{
    components::subject_tab_bar::{self, TabItem},
    AppView, ScriptListApp,
};
use gpui::{Context, Window};
use sk_one_window::view_tabs::{Panel, ViewTabs};

impl ScriptListApp {
    pub(crate) fn has_view_band(&self) -> bool {
        self.cursor_dictation_pending()
            || !matches!(self.current_view, AppView::ScriptList)
            || !self.has_launcher_tabs()
    }

    /// The browsing subject, not the active action-panel cursor. The ids stay
    /// local and are fingerprinted before they are exposed in the tab identifier.
    pub(super) fn detail_tab_target(&self, cx: &gpui::App) -> Option<(String, &'static str)> {
        match &self.current_view {
            AppView::ArgPrompt { id, .. }
                if self
                    .sdk_actions
                    .as_ref()
                    .is_some_and(|r| r.iter().any(|a| a.is_visible())) =>
            {
                let chosen = self
                    .filtered_arg_choices()
                    .get(self.arg_selected_index)
                    .map(|(i, c)| format!("{i}:{}:{}", c.name, c.value))
                    .unwrap_or_default();
                Some((
                    format!(
                        "arg:{id}:{}:{}:{chosen}",
                        self.arg_input.revision(),
                        self.arg_selection_revision
                    ),
                    "Choice actions",
                ))
            }
            AppView::PathPrompt { entity, .. } => {
                let p = entity.read(cx);
                p.get_selected_path_info().map(|f| {
                    (
                        format!(
                            "path:{}:{}:{}",
                            entity.entity_id().as_u64(),
                            p.dictation_input_revision(cx),
                            f.path
                        ),
                        "Path actions",
                    )
                })
            }
            AppView::SelectPrompt { entity, .. } => Some((
                format!(
                    "marked:{}:{}",
                    entity.entity_id().as_u64(),
                    entity.read(cx).dictation_input_revision(cx)
                ),
                "Marked choices",
            )),
            AppView::NotesBrowseView { search } if search.destination.offers_notebook_tools() => {
                Some((Self::notebook_prefix(search), "Note actions"))
            }
            _ => None,
        }
    }

    pub(crate) fn view_tabs(&self, cx: &gpui::App) -> Option<ViewTabs> {
        if self.cursor_dictation_pending() {
            return Some(ViewTabs {
                owner: format!("voice/{}", self.main_revisions.surface_generation),
                title: "Dictation".into(),
                icon: "mic",
                action: None,
                subjects: Vec::new(),
                selected: Panel::Browse,
            });
        }
        let staged = self.one_window_view_staged();
        let (title, icon, target) = match &self.current_view {
            AppView::ClipboardHistoryView {
                filter,
                selected_index,
            } => {
                let subject = self
                    .clipboard_history_selected_visible_row(filter, *selected_index)
                    .map(|(_, e)| (e.id, "Clip actions"));
                ("Clipboard History", "clipboard", subject)
            }
            AppView::FileSearchView { selected_index, .. } => {
                let subject = self
                    .file_search_selection_binding(*selected_index)
                    .file
                    .map(|f| (f.path, "File actions"));
                ("Files", "file", subject)
            }
            AppView::ArgPrompt { .. }
            | AppView::MiniPrompt { .. }
            | AppView::MicroPrompt { .. } => ("Choices", "list", None),
            AppView::ProfileSearchView { .. } => ("Profiles", "list", None),
            AppView::NotesBrowseView { .. } => ("Notes", "note", None),
            AppView::AppLauncherView { .. } => ("Applications", "app", None),
            AppView::WindowSwitcherView { .. } => ("Windows", "window", None),
            AppView::BrowserTabsView { .. } => ("Browser tabs", "window", None),
            AppView::BrowserHistoryView { .. } => ("Browser history", "history", None),
            AppView::SettingsView { .. } => ("Settings", "settings", None),
            AppView::ThemeChooserView { .. } => ("Themes", "list", None),
            AppView::CurrentAppCommandsView { .. } => ("App commands", "list", None),
            AppView::EmojiPickerView { .. } => ("Emoji", "list", None),
            AppView::TipsView { .. } => ("Tips", "list", None),
            AppView::SdkReferenceView { .. } => ("SDK reference", "script", None),
            AppView::ProcessManagerView { .. } => ("Processes", "list", None),
            AppView::MigrateV1View { .. } => ("Migration", "list", None),
            AppView::ScriptTemplateCatalogView { .. } => ("Templates", "script", None),
            AppView::BrowseKitsView { .. } | AppView::InstalledKitsView { .. } => {
                ("Kits", "list", None)
            }
            AppView::ScriptList if !self.has_launcher_tabs() => (
                self.one_window
                    .views()
                    .top()
                    .map(|v| v.label.as_str())
                    .unwrap_or(if self.one_window.staged().is_some() {
                        "Actions"
                    } else {
                        "Launcher"
                    }),
                "list",
                None,
            ),
            AppView::SelectPrompt { .. } => ("Selection", "list", None),
            AppView::PathPrompt { .. } => ("Paths", "folder", None),
            AppView::DayPage { .. } => ("Notes", "note", None),
            AppView::ChatPrompt { .. } => ("Chat", "message-square", None),
            AppView::FlowUxView { .. } | AppView::FlowSessionView { .. } => ("Flows", "list", None),
            AppView::FavoritesBrowseView { .. } => ("Favorites", "star", None),
            AppView::SearchAiPresetsView { .. } | AppView::CreateAiPresetView { .. } => {
                ("Presets", "list", None)
            }
            AppView::About { .. } => ("About", "info", None),
            AppView::ActionsDialog => ("Actions", "list", None),
            AppView::DivPrompt { .. } => ("Document", "file", None),
            AppView::FormPrompt { .. } => ("Form", "list", None),
            AppView::TermPrompt { .. } | AppView::QuickTerminalView { .. } => {
                ("Terminal", "terminal", None)
            }
            AppView::EditorPrompt { .. } => ("Editor", "code", None),
            AppView::EnvPrompt { .. } => ("Environment", "settings", None),
            AppView::DropPrompt { .. } => ("Files", "folder", None),
            AppView::TemplatePrompt { .. } => ("Template", "file", None),
            AppView::NamingPrompt { .. } => ("Name", "text-cursor", None),
            AppView::WebcamView { .. } => ("Camera", "camera", None),
            AppView::ScratchPadView { .. } => ("Scratch pad", "note", None),
            AppView::CreationFeedback { .. } => ("Created", "file", None),
            AppView::ScriptIssuesView { .. } => ("Script issues", "list", None),
            AppView::PermissionsWizardView { .. } => ("Permissions", "settings", None),
            AppView::ScriptList => return None, // the launcher supplies its own subjects
        };
        let target = target.or_else(|| self.detail_tab_target(cx));
        let owner = format!(
            "{}/{}/{}",
            self.current_view.app_view_variant(),
            self.main_revisions.surface_generation,
            self.one_window.views().revision()
        );
        let captured = staged.as_ref().and_then(|_| {
            self.one_window_host
                .view_stage
                .as_ref()?
                .context_page
                .clone()
        });
        let mut subjects = self.local_view_subjects();
        subjects.extend(self.one_window.carried_subjects());
        if let Some(page) = &captured {
            // Keep a staged snapshot, never replace its body with the new selection.
            if !subjects.iter().any(|p| p.id == page.id) {
                subjects.retain(|p| {
                    p.source.subject.kind != page.source.subject.kind
                        || p.source.label != page.source.label
                });
                subjects.push(page.clone());
            }
        }
        let action = if let Some((_, dialog)) = staged.as_ref().filter(|_| captured.is_none()) {
            let label = target
                .as_ref()
                .map(|(_, label)| *label)
                .unwrap_or("Actions");
            Some((format!("panel-{}", dialog.entity_id().as_u64()), label))
        } else {
            target.map(|(key, title)| {
                (
                    crate::scripts::command_contract::main_menu_row_semantic_id(&key),
                    title,
                )
            })
        };
        let selected = if let Some(page) = captured {
            Panel::Subject(page.id)
        } else if staged.is_some() {
            Panel::Actions
        } else {
            Panel::Browse
        };
        Some(ViewTabs {
            owner,
            title: title.to_owned(),
            icon,
            action,
            subjects,
            selected,
        })
    }

    pub(crate) fn view_tab_items(&self, cx: &gpui::App) -> Vec<TabItem> {
        let Some(tabs) = self.view_tabs(cx) else {
            return vec![];
        };
        tabs.items()
            .map(|(panel, id, label, icon)| TabItem {
                id,
                label: label.into(),
                icon: icon.into(),
                active: panel == tabs.selected,
                detail: String::new(),
                age: tabs
                    .subjects
                    .iter()
                    .find(|p| panel == Panel::Subject(p.id.clone()))
                    .map(|p| p.age_label(self.one_window_clock()))
                    .unwrap_or_default(),
                fresh: tabs
                    .subjects
                    .iter()
                    .find(|p| panel == Panel::Subject(p.id.clone()))
                    .is_some_and(|p| self.one_window.tab_fresh(p)),
                hint: None,
            })
            .collect()
    }

    pub(crate) fn view_band_snapshot(&self, cx: &Context<Self>) -> subject_tab_bar::ViewBand {
        let items = self.view_tab_items(cx);
        if items.is_empty() {
            return subject_tab_bar::ViewBand::Recording(self.prompt_header_context());
        }
        let app = cx.entity().downgrade();
        subject_tab_bar::ViewBand::Tabs {
            cycle: items.len() > 1 && self.view_tab_input_empty(cx),
            status: self
                .cursor_dictation_pending()
                .then(|| self.tab_status_renderer(self.is_pinned)),
            items,
            pick: std::rc::Rc::new(move |id, window, cx| {
                let _ = app.update(cx, |app, cx| app.pick_view_tab(id, window, cx));
            }),
        }
    }

    pub(crate) fn render_view_band(&self, cx: &Context<Self>) -> gpui::AnyElement {
        self.view_band_snapshot(cx)
            .render(&self.theme, self.current_main_menu_theme.def())
    }

    fn view_tab_input_empty(&self, cx: &gpui::App) -> bool {
        if let Some((_, dialog)) = self.one_window_view_staged() {
            return dialog.read(cx).search_text.is_empty();
        }
        match &self.current_view {
            // While a clipping is being labelled, the input holds the label's words.
            AppView::ClipboardHistoryView { .. } if self.clipboard_label_edit.is_some() => false,
            AppView::ClipboardHistoryView { filter, .. } => filter.is_empty(),
            AppView::FileSearchView { query, .. } => query.is_empty(),
            AppView::ArgPrompt { .. } => self.arg_input.text().is_empty(),
            // Do not steal editor indentation, form traversal or path completion.
            AppView::ProfileSearchView { .. }
            | AppView::WindowSwitcherView { .. }
            | AppView::AppLauncherView { .. }
            | AppView::BrowserHistoryView { .. }
            | AppView::BrowserTabsView { .. }
            | AppView::SettingsView { .. } => self.filter_text.is_empty(),
            _ => false,
        }
    }

    pub(crate) fn view_tab_key(
        &mut self,
        key: &str,
        modifiers: &gpui::Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let key = if key == " " { "space" } else { key };
        if modifiers.platform
            || modifiers.control
            || modifiers.alt
            || !matches!(key, "tab" | "space")
        {
            return false;
        }
        if !self.view_tab_input_empty(cx) {
            return false;
        }
        let Some(tabs) = self.view_tabs(cx) else {
            return false;
        };
        // Space on a browse context stages its subject. It remains ordinary text in the actions input.
        if key == "space"
            && (modifiers.shift || tabs.selected != Panel::Browse || tabs.action.is_none())
        {
            return false;
        }
        tabs.cycle(true, modifiers.shift)
            .is_some_and(|id| self.pick_view_tab(&id, window, cx))
    }

    fn open_view_tab_subject(
        &mut self,
        mut page: sk_one_window::window::subject_tabs::SubjectPage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        // The generic host is only for these explicit app-owned rows; it does
        // not enable an SDK action menu on an otherwise unsupported surface.
        let host = Self::actions_host_for_view(&self.current_view)
            .unwrap_or(crate::ActionsDialogHost::BuiltinList);
        // Selecting the tab only stages these rows. It does not call a model,
        // read the system clipboard, or execute an SDK callback.
        let combined_clip_id = match &self.current_view {
            AppView::ClipboardHistoryView {
                filter,
                selected_index,
            } if page.source.subject.kind == sk_one_window::SubjectKind::Selection => self
                .clipboard_history_selected_visible_row(filter, *selected_index)
                .and_then(|(_, clip)| {
                    (clip.content_type != crate::clipboard_history::ContentType::Image)
                        .then_some(clip.id)
                }),
            _ => None,
        };
        if let Some(id) = &combined_clip_id {
            let key = format!(
                "combine:{}",
                crate::scripts::command_contract::main_menu_row_semantic_id(id)
            );
            std::sync::Arc::make_mut(&mut page.source).rows.push(
                sk_one_window::Row::new(key, "Combine the selection and this clip")
                    .with_icon("list")
                    .with_enter_label("Combine"),
            );
        }
        let actions = page
            .rows()
            .into_iter()
            .map(|row| {
                let id = row.key.rsplit('/').next().unwrap_or_default();
                let action = crate::actions::Action::new(
                    row.key.clone(),
                    row.title,
                    row.sub,
                    crate::actions::ActionCategory::ScriptContext,
                );
                if matches!(id, "left" | "right")
                    && self
                        .target_for_window_subject(&page.source.subject)
                        .is_none()
                {
                    action.disabled("The original window is no longer available")
                } else {
                    action
                }
            })
            .collect::<Vec<_>>();
        if actions.is_empty() {
            return false;
        }
        self.stage_view_action_rows(
            host,
            page.source.label.clone(),
            actions,
            Vec::new(),
            window,
            cx,
        );
        let Some(stage) = self.one_window_host.view_stage.as_mut() else {
            return false;
        };
        stage.context_page = Some(page);
        stage.clip_entry_id = combined_clip_id;
        true
    }

    pub(crate) fn has_staged_view_subject(&self) -> bool {
        self.one_window_view_staged().is_some()
            && self
                .one_window_host
                .view_stage
                .as_ref()
                .is_some_and(|s| s.context_page.is_some())
    }

    pub(crate) fn activate_view_tab_subject(
        &mut self,
        host: crate::ActionsDialogHost,
        id: &str,
        close: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Some(original) = self
            .one_window_host
            .view_stage
            .as_ref()
            .filter(|s| s.context_page.is_none())
            .and_then(|s| s.bound_subject.as_ref())
        {
            if self.detail_tab_target(cx).as_ref().map(|b| &b.0) != Some(original) {
                self.one_window_notice(
                    crate::line_notice::INFO,
                    "That selection changed. Choose its actions again.",
                    cx,
                );
                return true;
            }
        }
        let Some(page) = self
            .one_window_host
            .view_stage
            .as_ref()
            .and_then(|s| s.context_page.clone())
        else {
            return false;
        };
        if !self
            .one_window_view_staged()
            .is_some_and(|(owner, _)| owner == host)
        {
            return true;
        }
        let Some(row) = page.rows().into_iter().find(|r| r.key == id) else {
            return true;
        };
        let verb = row.key.rsplit('/').next().unwrap_or_default();
        if matches!(verb, "left" | "right")
            && self
                .target_for_window_subject(&page.source.subject)
                .is_none()
        {
            self.one_window_notice(
                crate::line_notice::INFO,
                "The original window is no longer available",
                cx,
            );
            return true;
        }
        let clip_id = self
            .one_window_host
            .view_stage
            .as_ref()
            .and_then(|s| s.clip_entry_id.clone());
        if close {
            self.close_actions_popup(host, window, cx);
        }
        if verb.starts_with("combine:") {
            // Resolve the clip captured when the action was drawn, never the new
            // highlighted index and never NSPasteboard. This is a local preview.
            let clip = clip_id
                .as_deref()
                .and_then(crate::clipboard_history::get_entry_content);
            if let Some(text) = clip {
                self.one_window_leave_for_chat(cx);
                self.one_window_open_local_answer(
                    "Combined text",
                    format!("{}\n\n{text}", page.source.body),
                    "Selection and clipboard history",
                    sk_one_window::form::Source::Staged(sk_one_window::SubjectKind::Selection),
                    cx,
                );
            } else {
                self.one_window_notice(
                    crate::line_notice::INFO,
                    "That clip is no longer available",
                    cx,
                );
            }
            return true;
        }
        if matches!(verb, "open-note" | "open-day") {
            let target = if verb == "open-day" {
                chrono::NaiveDate::parse_from_str(&page.source.body, "%Y-%m-%d")
                    .ok()
                    .map(crate::notes::NoteTarget::Day)
            } else {
                uuid::Uuid::parse_str(&page.source.body)
                    .ok()
                    .map(|id| crate::notes::NoteTarget::Note(crate::notes::NoteId(id)))
            };
            if let Some(target) = target {
                self.open_note_in_editor_soon(target, crate::DayPageBack::NotesList, cx);
            }
            return true;
        }
        if matches!(verb, "show" | "handoff") {
            self.one_window_leave_for_chat(cx);
        }
        if let Err(error) = self.run_captured_subject_action(&page, &row, cx) {
            self.one_window_notice(
                crate::line_notice::FAILED,
                format!("Couldn’t run that subject action: {error}"),
                cx,
            );
        }
        true
    }

    pub(crate) fn pick_view_tab(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(tabs) = self.view_tabs(cx) else {
            return false;
        };
        let Some(panel) = tabs.pick(id) else {
            return false;
        };
        if panel == tabs.selected {
            return true;
        }
        if panel != Panel::Browse {
            if let Some((host, _)) = self.one_window_view_staged() {
                self.close_actions_popup(host, window, cx);
                if !self
                    .view_tabs(cx)
                    .is_some_and(|fresh| fresh.pick(id) == Some(panel.clone()))
                {
                    return false;
                }
            }
        }
        match panel {
            Panel::Subject(ref key) => tabs
                .subjects
                .into_iter()
                .find(|p| &p.id == key)
                .is_some_and(|p| self.open_view_tab_subject(p, window, cx)),
            Panel::Browse => {
                let Some((host, _)) = self.one_window_view_staged() else {
                    return false;
                };
                self.close_actions_popup(host, window, cx);
                true
            }
            Panel::Actions => match &self.current_view {
                AppView::ClipboardHistoryView {
                    filter,
                    selected_index,
                } => {
                    let Some((_, entry)) =
                        self.clipboard_history_selected_visible_row(filter, *selected_index)
                    else {
                        return false;
                    };
                    self.toggle_clipboard_actions(entry, window, cx);
                    true
                }
                AppView::FileSearchView { selected_index, .. } => {
                    let Some(file) = self.file_search_selection_binding(*selected_index).file
                    else {
                        return false;
                    };
                    self.toggle_file_search_actions(Some(&file), window, cx);
                    true
                }
                AppView::PathPrompt { entity, .. } => {
                    let Some(info) = entity.read(cx).get_selected_path_info() else {
                        return false;
                    };
                    self.stage_path_actions(info, window, cx);
                    true
                }
                AppView::SelectPrompt { entity, .. } => {
                    let (title, actions) = entity
                        .read(cx)
                        .marked_group_actions(entity.entity_id().as_u64());
                    self.stage_view_action_rows(
                        crate::ActionsDialogHost::SelectPrompt,
                        title,
                        actions,
                        self.sdk_actions.clone().unwrap_or_default(),
                        window,
                        cx,
                    );
                    true
                }
                AppView::ArgPrompt { .. } => {
                    let actions = self.sdk_actions.clone().unwrap_or_default();
                    if !actions.iter().any(|a| a.is_visible()) {
                        return false;
                    }
                    let title = self
                        .arg_prompt_staged_subject_title()
                        .unwrap_or_else(|| "Choice actions".into());
                    self.stage_view_action_rows(
                        crate::ActionsDialogHost::ArgPrompt,
                        title,
                        Vec::new(),
                        actions,
                        window,
                        cx,
                    );
                    true
                }
                AppView::NotesBrowseView { search }
                    if search.destination.offers_notebook_tools() =>
                {
                    let (title, actions) = Self::notebook_actions(search);
                    self.stage_view_action_rows(
                        crate::ActionsDialogHost::BuiltinList,
                        title,
                        actions,
                        Vec::new(),
                        window,
                        cx,
                    );
                    true
                }
                _ => false,
            },
        }
    }
}
