// ⌘K actions for built-in lists that had none: installed kits, the kit catalog, script
// templates, open windows, browser tabs and the frontmost app's menu commands. Each action is
// bound to the highlighted row when ⌘K opens; a row that changed underneath refuses to run.

/// Local, per-user list state these actions keep: tab sets, a tab order, hidden menu
/// commands, menu command sequences and user templates. One JSON file in the kit's db.
#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
struct BuiltinListState {
    #[serde(default)]
    tab_sets: Vec<(String, Vec<(String, String)>)>,
    #[serde(default)]
    pinned_tabs: Vec<String>,
    #[serde(default)]
    closed_tabs: Vec<(String, String)>,
    #[serde(default)]
    hidden_menu_commands: Vec<String>,
    #[serde(default)]
    menu_sequences: Vec<Vec<String>>,
    #[serde(default)]
    pending_sequence: Vec<String>,
    #[serde(default)]
    user_templates: Vec<String>,
}

fn builtin_list_state_path() -> std::path::PathBuf {
    crate::setup::get_kit_path().join("db/list-state.json")
}

fn load_builtin_list_state() -> BuiltinListState {
    std::fs::read_to_string(builtin_list_state_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_builtin_list_state(state: &BuiltinListState) -> anyhow::Result<()> {
    let path = builtin_list_state_path();
    if let Some(policy) = crate::runtime_policy::owned_evaluation() {
        policy.require_owned_path(&path)?;
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&path, serde_json::to_vec_pretty(state)?)?;
    Ok(())
}

impl ScriptListApp {
    /// The highlighted row's actions on a built-in list, or `None` when this list has none.
    fn builtin_list_actions(&self) -> Option<(String, Vec<crate::actions::Action>)> {
        use crate::actions::{Action, ActionCategory};
        let act = |id: String, title: String, desc: String, section: &str| {
            Action::new(id, title, Some(desc), ActionCategory::ScriptContext).with_section(section)
        };
        let state = load_builtin_list_state();
        match &self.current_view {
            AppView::InstalledKitsView { filter, selected_index, kits } => {
                let kit = Self::kit_store_installed_selected_visible_kit(kits, filter, *selected_index)?;
                let paused = crate::plugins::discovery::paused_plugins().contains(&kit.name);
                Some((
                    kit.name.clone(),
                    vec![
                        if paused {
                            act(format!("builtin:kit:resume:{}", kit.name), "Resume This Kit".into(), "Load its scripts and snippets again".into(), "Kit")
                        } else {
                            act(format!("builtin:kit:pause:{}", kit.name), "Pause This Kit (Keep It Installed)".into(), "Stop loading its scripts and snippets without removing it".into(), "Kit")
                        },
                        act(format!("builtin:kit:update:{}", kit.name), "Update".into(), "Pull the latest version".into(), "Kit"),
                        act(format!("builtin:kit:remove:{}", kit.name), "Remove".into(), "Uninstall it from this Mac".into(), "Kit"),
                    ],
                ))
            }
            AppView::BrowseKitsView { results, selected_index, .. } => {
                let kit = Self::kit_store_browse_selected_visible_result(results, *selected_index)?;
                Some((
                    kit.name.clone(),
                    vec![
                        act(format!("builtin:kit-store:access:{}", kit.full_name), "Review Requested Access Before Installing".into(), "List what it would add and what it can reach; nothing is installed".into(), "Before installing"),
                        act(format!("builtin:kit-store:install:{}", kit.full_name), "Install".into(), "Add its scripts and snippets to Script Kit".into(), "Install"),
                    ],
                ))
            }
            AppView::ScriptTemplateCatalogView { filter, selected_index, templates } => {
                let rows = crate::mcp_resources::script_template_catalog_visible_rows(templates, filter);
                let t = rows.get(*selected_index)?.template.clone();
                Some((
                    t.title.clone(),
                    vec![
                        act(format!("builtin:template:save-as-template:{}", t.id), "Create a New Template from This".into(), "Save a copy as your own reusable template; no script is created".into(), "Template"),
                        act(format!("builtin:template:create:{}", t.id), "Create Local Script".into(), "Create a script from this template".into(), "Script"),
                    ],
                ))
            }
            AppView::WindowSwitcherView { filter, selected_index } => {
                let (_, w) = self.filtered_switcher_windows(filter).nth(*selected_index)?;
                let title = if w.title.is_empty() { w.app.clone() } else { format!("{}: {}", w.app, w.title) };
                Some((
                    title.clone(),
                    vec![
                        act(format!("builtin:window:next-desktop:{}", w.id), format!("Move “{}” to Next Desktop", w.title), "Send this window to the desktop on the right; it is not switched to".into(), "Move"),
                        act(format!("builtin:window:previous-desktop:{}", w.id), format!("Move “{}” to Previous Desktop", w.title), "Send this window to the desktop on the left; it is not switched to".into(), "Move"),
                    ],
                ))
            }
            AppView::BrowserTabsView { filter, selected_index } => {
                let mut rows = Vec::new();
                let tab = self.browser_tabs_selected_visible_row(filter, *selected_index);
                if let Some(tab) = &tab {
                    let key = crate::browser_tabs::browser_tab_stable_key(tab);
                    let pinned = state.pinned_tabs.contains(&key);
                    rows.push(if pinned {
                        act(format!("builtin:tab:unpin:{key}"), format!("Unpin “{}” from the Top", tab.display_title()), "Let it return to its browser order".into(), "This tab")
                    } else {
                        act(format!("builtin:tab:pin:{key}"), format!("Move “{}” to the Top", tab.display_title()), "Keep this tab first in the list".into(), "This tab")
                    });
                }
                rows.push(act("builtin:tab:save-set:all".into(), format!("Save These {} Tabs as a Group", self.cached_browser_tabs.len()), "Keep the set of open tabs together to reopen later; nothing is opened or closed".into(), "All tabs"));
                rows.push(act("builtin:tab:reopen-closed:last".into(), "Reopen Last Closed Tab".into(), match state.closed_tabs.last() {
                    Some((title, _)) => format!("Reopen {title}"),
                    None => "No closed tab is remembered yet".into(),
                }, "Closed tabs"));
                Some((tab.map(|t| t.display_title().to_string()).unwrap_or_else(|| "Browser tabs".into()), rows))
            }
            AppView::CurrentAppCommandsView { filter, selected_index } => {
                let mut rows = Vec::new();
                if let Some(name) = self.current_app_commands_selected_visible_row_name(filter, *selected_index) {
                    rows.push(act(format!("builtin:menu:hide:{name}"), format!("Hide “{name}” from This List"), "Keep it out of this list until you show it again; the app's menu is unchanged".into(), "This command"));
                    rows.push(act(format!("builtin:menu:add-to-sequence:{name}"), format!("Add “{name}” to a Command Sequence"), match state.pending_sequence.len() {
                        0 => "Start an ordered sequence; nothing runs while you build it".into(),
                        n => format!("Becomes step {} after {}; nothing runs now", n + 1, state.pending_sequence.join(" → ")),
                    }, "Sequence"));
                }
                if !state.pending_sequence.is_empty() {
                    rows.push(act("builtin:menu:save-sequence:pending".into(), format!("Save Sequence ({} steps)", state.pending_sequence.len()), state.pending_sequence.join(" → "), "Sequence"));
                }
                if rows.is_empty() {
                    rows.push(act("builtin:menu:new-sequence:start".into(), "Build a Command Sequence".into(), "Pick commands in order with ⌘K; nothing runs while you build it".into(), "Sequence"));
                }
                if !state.hidden_menu_commands.is_empty() {
                    rows.push(act("builtin:menu:show-hidden:all".into(), format!("Show {} Hidden Commands", state.hidden_menu_commands.len()), state.hidden_menu_commands.join(", "), "List"));
                }
                Some(("App commands".into(), rows))
            }
            _ => None,
        }
    }

    /// ⌘K on a built-in list with selection-bound actions. `None` when this list has none.
    fn toggle_builtin_list_actions(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<bool> {
        let (title, rows) = self.builtin_list_actions()?;
        Some(self.one_window_toggle_prompt_actions(ActionsDialogHost::BuiltinList, title, rows, window, cx))
    }

    /// Runs a `builtin:*` action against the row it was built for.
    fn run_builtin_list_action(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(rest) = id.strip_prefix("builtin:") else {
            return false;
        };
        let still_offered = self
            .builtin_list_actions()
            .is_some_and(|(_, rows)| rows.iter().any(|r| r.id == id));
        if !still_offered {
            self.notice_failed_public("That row changed; choose it again", cx);
            return true;
        }
        let (kind, rest) = rest.split_once(':').unwrap_or((rest, ""));
        let (verb, target) = rest.split_once(':').unwrap_or((rest, ""));
        let mut state = load_builtin_list_state();
        let save = |state: &BuiltinListState, this: &mut Self, words: String, cx: &mut Context<Self>| {
            match save_builtin_list_state(state) {
                Ok(()) => this.one_window_notice(crate::line_notice::DONE, words, cx),
                Err(e) => this.notice_failed_public(format!("Couldn't save it: {e}"), cx),
            }
        };
        match (kind, verb) {
            ("kit", "pause" | "resume") => {
                match crate::plugins::discovery::set_plugin_paused(target, verb == "pause") {
                    Ok(true) => self.one_window_notice(crate::line_notice::DONE, format!("Paused {target}; it stays installed"), cx),
                    Ok(false) => self.one_window_notice(crate::line_notice::DONE, format!("Resumed {target}"), cx),
                    Err(e) => self.notice_failed_public(format!("Couldn't change the kit: {e}"), cx),
                }
            }
            ("kit", _) => {
                let AppView::InstalledKitsView { filter, selected_index, kits } = &self.current_view else { return true };
                if let Some(kit) = Self::kit_store_installed_selected_visible_kit(kits, filter, *selected_index) {
                    if verb == "update" { self.kit_store_update_selected_kit(&kit, cx) } else { self.kit_store_remove_selected_kit(&kit, cx) }
                }
            }
            ("kit-store", "access") => {
                let AppView::BrowseKitsView { results, selected_index, .. } = &self.current_view else { return true };
                if let Some(kit) = Self::kit_store_browse_selected_visible_result(results, *selected_index) {
                    let body = format!(
                        "{}\n\nWould add: its scripts and snippets to Script Kit.\nCan reach: whatever those scripts ask for when you run them (files, network, the clipboard); Script Kit asks before risky actions.\nSource: {}\n\nNothing has been installed.",
                        if kit.description.trim().is_empty() { "No description" } else { kit.description.trim() },
                        kit.html_url
                    );
                    self.one_window_open_local_answer(
                        "Requested access",
                        body,
                        &format!("{} · before installing", kit.full_name),
                        sk_one_window::form::Source::YourWords,
                        cx,
                    );
                }
            }
            ("kit-store", _) => {
                let AppView::BrowseKitsView { results, selected_index, .. } = &self.current_view else { return true };
                if let Some(kit) = Self::kit_store_browse_selected_visible_result(results, *selected_index) {
                    self.kit_store_install_selected_result(&kit, cx);
                }
            }
            ("template", verb) => {
                let AppView::ScriptTemplateCatalogView { templates, .. } = &self.current_view else { return true };
                let Some(t) = templates.iter().find(|t| t.id == target).cloned() else { return true };
                if verb == "save-as-template" {
                    let name = format!("My {}", t.title);
                    let dir = crate::setup::get_kit_path().join("templates");
                    let path = dir.join(format!("{}.ts", t.id));
                    let saved = (|| -> anyhow::Result<()> {
                        if let Some(policy) = crate::runtime_policy::owned_evaluation() {
                            policy.require_owned_path(&path)?;
                        }
                        std::fs::create_dir_all(&dir)?;
                        std::fs::write(&path, &t.body_template)?;
                        Ok(())
                    })();
                    match saved {
                        Ok(()) => {
                            state.user_templates.retain(|n| n != &name);
                            state.user_templates.push(name.clone());
                            save(&state, self, format!("Saved “{name}” as a template; no script was created"), cx);
                        }
                        Err(e) => self.notice_failed_public(format!("Couldn't save the template: {e}"), cx),
                    }
                } else {
                    self.close_actions_popup(ActionsDialogHost::BuiltinList, window, cx);
                    self.show_naming_dialog_for_script_template(t, window, cx);
                }
            }
            ("window", verb) => {
                let Ok(wid) = target.parse::<u32>() else { return true };
                let next = verb == "next-desktop";
                match crate::window_control::move_window_to_adjacent_desktop(wid, next) {
                    Ok(()) => self.one_window_notice(crate::line_notice::DONE, format!("Moved it to the {} desktop", if next { "next" } else { "previous" }), cx),
                    Err(e) => self.notice_failed_public(format!("Couldn't move the window: {e}"), cx),
                }
            }
            ("tab", "pin" | "unpin") => {
                state.pinned_tabs.retain(|k| k != target);
                if verb == "pin" {
                    state.pinned_tabs.insert(0, target.to_string());
                }
                save(&state, self, if verb == "pin" { "Moved it to the top".into() } else { "Back in browser order".into() }, cx);
                self.apply_browser_tab_pins();
            }
            ("tab", "save-set") => {
                let tabs: Vec<(String, String)> = self.cached_browser_tabs.iter().map(|t| (t.display_title().to_string(), t.url.to_string())).collect();
                let name = format!("Tabs {}", chrono::Local::now().format("%b %-d %H:%M"));
                let n = tabs.len();
                state.tab_sets.push((name.clone(), tabs));
                save(&state, self, format!("Saved {n} tabs as “{name}”; nothing was opened or closed"), cx);
            }
            ("tab", _) => {
                match state.closed_tabs.last().cloned() {
                    Some((title, url)) => {
                        match crate::runtime_policy::check(crate::runtime_policy::ExternalEffect::OpenExternal).map_err(anyhow::Error::from).and_then(|_| crate::intent_live_open_url(&url)) {
                            Ok(()) => {
                                state.closed_tabs.pop();
                                save(&state, self, format!("Reopened {title}"), cx);
                            }
                            Err(e) => self.notice_failed_public(format!("Couldn't reopen it: {e}"), cx),
                        }
                    }
                    None => self.one_window_notice(crate::line_notice::INFO, "No closed tab is remembered yet", cx),
                }
            }
            ("menu", "hide") => {
                if !state.hidden_menu_commands.iter().any(|n| n == target) {
                    state.hidden_menu_commands.push(target.to_string());
                }
                save(&state, self, format!("Hid “{target}” from this list"), cx);
                self.apply_hidden_menu_commands();
            }
            ("menu", "show-hidden") => {
                state.hidden_menu_commands.clear();
                save(&state, self, "Showing every command again".into(), cx);
                if let Some(session) = self.current_app_commands_session.as_ref() {
                    self.cached_current_app_entries = session.entries.clone();
                }
            }
            ("menu", "add-to-sequence") => {
                state.pending_sequence.push(target.to_string());
                let steps = state.pending_sequence.join(" → ");
                save(&state, self, format!("Sequence so far: {steps}; nothing ran"), cx);
            }
            ("menu", "save-sequence") => {
                let seq = std::mem::take(&mut state.pending_sequence);
                let steps = seq.join(" → ");
                state.menu_sequences.push(seq);
                save(&state, self, format!("Saved the sequence {steps}"), cx);
            }
            ("menu", _) => {
                self.one_window_notice(crate::line_notice::INFO, "Highlight a command, then ⌘K › Add to a Command Sequence", cx);
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    /// Pinned tabs lead the cached list in the order they were pinned.
    pub(crate) fn apply_browser_tab_pins(&mut self) {
        let pins = load_builtin_list_state().pinned_tabs;
        let rank = |t: &crate::browser_tabs::BrowserTabInfo| {
            let key = crate::browser_tabs::browser_tab_stable_key(t);
            pins.iter().position(|p| *p == key).unwrap_or(usize::MAX)
        };
        self.cached_browser_tabs.sort_by_key(rank);
        if let AppView::BrowserTabsView { selected_index, .. } = &mut self.current_view {
            *selected_index = 0;
        }
    }

    /// Hidden commands stay out of the cached list until shown again.
    pub(crate) fn apply_hidden_menu_commands(&mut self) {
        let hidden = load_builtin_list_state().hidden_menu_commands;
        self.cached_current_app_entries.retain(|e| !hidden.contains(&e.name));
        if let AppView::CurrentAppCommandsView { selected_index, filter } = &mut self.current_view {
            let len = Self::current_app_commands_filtered_entries(&self.cached_current_app_entries, filter).len();
            *selected_index = (*selected_index).min(len.saturating_sub(1));
        }
    }

}
