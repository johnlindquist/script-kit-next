#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FavoritesBrowseListAction {
    Run,
    Remove,
    MoveUp,
    MoveDown,
}

impl FavoritesBrowseListAction {
    fn selection_required_message(self) -> &'static str {
        match self {
            Self::Run => "Select a favorite to run.",
            Self::Remove => "Select a favorite to remove.",
            Self::MoveUp | Self::MoveDown => "Select a favorite to move.",
        }
    }

    fn success_message(self, id: &str) -> String {
        match self {
            Self::Run => format!("Running '{id}'"),
            Self::Remove => format!("Removed '{id}'"),
            Self::MoveUp => format!("Moved '{id}' up"),
            Self::MoveDown => format!("Moved '{id}' down"),
        }
    }

    fn missing_favorite_message(self, id: &str) -> String {
        match self {
            Self::MoveUp | Self::MoveDown => format!("Favorite '{id}' was not found."),
            Self::Run | Self::Remove => format!("Favorite '{id}' was not found."),
        }
    }

    fn boundary_message(self, id: &str) -> Option<String> {
        match self {
            Self::MoveUp => Some(format!("'{id}' is already first")),
            Self::MoveDown => Some(format!("'{id}' is already last")),
            Self::Run | Self::Remove => None,
        }
    }

    fn failure_message(self, error: impl std::fmt::Display) -> String {
        match self {
            Self::Remove => format!("Failed to remove favorite: {error}"),
            Self::MoveUp => format!("Failed to move favorite up: {error}"),
            Self::MoveDown => format!("Failed to move favorite down: {error}"),
            Self::Run => format!("Failed to run favorite: {error}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FavoritesEmptyState {
    NoFavoritesYet,
    NoFilteredMatches,
}

impl FavoritesEmptyState {
    pub(crate) fn from_filter(filter: &str) -> Self {
        if filter.is_empty() {
            Self::NoFavoritesYet
        } else {
            Self::NoFilteredMatches
        }
    }

    pub(crate) fn message(self) -> &'static str {
        match self {
            Self::NoFavoritesYet => {
                "No favorites yet \u{00b7} Star scripts from the actions menu (Cmd+K)"
            }
            Self::NoFilteredMatches => "No favorites match your filter",
        }
    }
}

impl ScriptListApp {
    fn favorite_row(&self, id: &str) -> crate::favorites::FavoriteRow {
        crate::favorites::FavoriteRow::resolve(id, &self.scripts, &self.scriptlets)
    }

    fn favorite_filter_matches(&self, id: &str, filter: &str) -> bool {
        self.favorite_row(id).matches_filter(filter)
    }

    pub(crate) fn favorite_rows_for_filter(
        &self,
        filter: &str,
    ) -> Vec<crate::favorites::FavoriteRow> {
        self.filtered_favorite_ids_for_filter(filter)
            .iter()
            .map(|id| self.favorite_row(id))
            .collect()
    }

    pub(crate) fn filtered_favorite_ids_for_filter(&self, filter: &str) -> Vec<String> {
        script_kit_gpui::favorites::load_favorites()
            .unwrap_or_default()
            .script_ids
            .into_iter()
            .filter(|id| self.favorite_filter_matches(id, filter))
            .collect()
    }

    pub(crate) fn selected_favorite_id(&self) -> Option<String> {
        let AppView::FavoritesBrowseView {
            filter,
            selected_index,
        } = &self.current_view
        else {
            return None;
        };

        self.filtered_favorite_ids_for_filter(filter)
            .get(*selected_index)
            .cloned()
    }

    pub(crate) fn selected_favorite_source_path(&self) -> Option<(String, std::path::PathBuf)> {
        let id = self.selected_favorite_id()?;
        let target = crate::favorites::resolve_favorite(&id, &self.scripts, &self.scriptlets)?;
        Some((id, target.source_path()?))
    }

    fn favorite_deeplink(&self, id: &str) -> Option<String> {
        let target = crate::favorites::resolve_favorite(id, &self.scripts, &self.scriptlets)?;
        crate::config::command_id_to_deeplink(&target.command_id()).ok()
    }

    pub(crate) fn selected_favorite_deeplink(&self) -> Option<String> {
        self.favorite_deeplink(&self.selected_favorite_id()?)
    }

    fn select_favorite_source(&mut self, id: &str) {
        let AppView::FavoritesBrowseView { filter, .. } = &self.current_view else {
            return;
        };
        // A removed source has no selection. Never arm its same-position successor.
        let index = self.filtered_favorite_ids_for_filter(filter)
            .iter().position(|candidate| candidate == id).unwrap_or(usize::MAX);
        if let AppView::FavoritesBrowseView { selected_index, .. } = &mut self.current_view {
            *selected_index = index;
        }
    }

    fn navigate_favorites(&mut self, up: bool, cx: &mut Context<Self>) -> bool {
        let AppView::FavoritesBrowseView { filter, selected_index } = &self.current_view else {
            return false;
        };
        let count = self.filtered_favorite_ids_for_filter(filter).len();
        let target = crate::scrolling::list_interaction::main_menu_navigation_target(
            0..count, *selected_index, if up { -1 } else { 1 }, *selected_index >= count,
        );
        if let Some(target) = target {
            if let AppView::FavoritesBrowseView { selected_index, .. } = &mut self.current_view {
                *selected_index = target;
            }
            self.builtin_row_stack_scroll_handle.scroll_to_item(target);
            cx.notify();
        }
        true
    }

    fn favorite_change_done(
        &mut self,
        id: String,
        previous: script_kit_gpui::favorites::Favorites,
        changed: script_kit_gpui::favorites::Favorites,
        message: String,
        cx: &mut Context<Self>,
    ) {
        self.select_favorite_source(&id);
        self.one_window_done_undoable(
            "star", message,
            Box::new(move |this, cx| {
                match script_kit_gpui::favorites::restore_favorites_if_unchanged(&changed, &previous) {
                    Ok(true) => this.select_favorite_source(&id),
                    Ok(false) => this.notice_failed("Couldn't undo favorite change: Favorites changed since this action", cx),
                    Err(error) => this.notice_failed(format!("Couldn't undo favorite change: {error}"), cx),
                }
                cx.notify();
            }),
            cx,
        );
        cx.notify();
    }

    /// Render the favorites browse list with search/filter.
    fn render_favorites_browse(
        &mut self,
        filter: String,
        selected_index: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // One source-qualified projection supplies the renderer, filter and inspection.
        let filtered = self.favorite_rows_for_filter(&filter);

        let count = filtered.len();
        let list_colors = ListItemColors::from_theme(&self.theme);
        let entity = cx.entity().downgrade();

        let list_items: Vec<AnyElement> = filtered
            .iter()
            .enumerate()
            .map(|(display_idx, row)| {
                let is_selected = display_idx == selected_index;
                let fav_id_owned = row.id.clone();
                let semantic_id = row.semantic_id(display_idx);
                let selector = semantic_id.clone();
                let entity_clone = entity.clone();

                div()
                    .id(gpui::SharedString::from(format!("favorite-row:{}", row.id)))
                    .debug_selector(move || selector.clone())
                    .cursor_pointer()
                    .on_click(move |_event, window, cx| {
                        if let Some(app) = entity_clone.upgrade() {
                            app.update(cx, |this, cx| {
                                if let Err(message) = this.run_favorite(&fav_id_owned, window, cx) {
                                    this.notice_failed(message, cx);
                                }
                            });
                        }
                    })
                    .child(
                        ListItem::new(row.name.clone(), list_colors)
                            .description_opt(row.description.clone())
                            .icon_kind(
                                crate::list_item::IconKind::from_icon_hint(&row.icon)
                                    .unwrap_or_else(|| {
                                        crate::list_item::IconKind::Svg("Star".into())
                                    }),
                            )
                            .main_menu_theme(self.current_main_menu_theme)
                            .semantic_id(semantic_id)
                            .selected(is_selected),
                    )
                    .into_any_element()
            })
            .collect();

        let list_element: AnyElement = if count == 0 {
            let message = FavoritesEmptyState::from_filter(&filter).message();
            crate::components::render_simple_empty_state(
                "favorites-empty",
                message,
                "star",
                None,
                &self.theme,
                cx,
            )
        } else {
            crate::components::scrollbar::render_tracked_scroll_column(
                "favorites-row-stack",
                &self.builtin_row_stack_scroll_handle,
                list_items,
            )
        };
        // Every list leads with a persistent section separator (POLISH.md
        // layout-stability bar; same rule as the main menu's "Results"
        // header, 4d76327b8): the label may swap but the row never appears
        // or disappears, so filtering can't shift the rows below it.
        let list_element = div()
            .flex()
            .flex_col()
            .h_full()
            .min_h(px(0.))
            .child(crate::components::builtin_leading_separator::render_builtin_leading_separator(
                if filter.trim().is_empty() {
                    "Favorites"
                } else {
                    "Results"
                },
                None,
                list_colors,
                self.current_main_menu_theme,
            ))
            .child(div().relative().flex_1().min_h(px(0.)).child(list_element))
            .into_any_element();

        let footer = self.main_window_footer_slot(crate::components::render_simple_hint_strip(
            vec![
                gpui::SharedString::from("↵ Run"),
                gpui::SharedString::from("U Move Up"),
                gpui::SharedString::from("J Move Down"),
                gpui::SharedString::from("D Remove"),
                gpui::SharedString::from("Esc Back"),
            ],
            None,
        ));

        self.render_generic_filterable_search_surface(
            "favorites",
            format!("{} favorites", count),
            list_element,
            footer,
            cx,
        )
    }

    /// Resolve the persisted source before dispatch. Missing and ambiguous
    /// favorites fail without choosing a same-named replacement.
    fn run_favorite(
        &mut self,
        id: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<String, String> {
        let target = crate::favorites::resolve_favorite(id, &self.scripts, &self.scriptlets)
            .ok_or_else(|| "Couldn't run favorite: Source unavailable or ambiguous".to_owned())?;
        let name = target.name().to_owned();
        match target {
            crate::favorites::FavoriteTarget::Script(script) => {
                let path = script.path.to_string_lossy().into_owned();
                self.execute_script_by_path(&path, cx);
            }
            crate::favorites::FavoriteTarget::Scriptlet(scriptlet) => {
                let scriptlet = scriptlet.clone();
                self.execute_scriptlet(&scriptlet, cx);
            }
        }
        Ok(FavoritesBrowseListAction::Run.success_message(&name))
    }

    pub(crate) fn run_selected_favorite(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<String, String> {
        let action = FavoritesBrowseListAction::Run;
        let id = self
            .selected_favorite_id()
            .ok_or_else(|| action.selection_required_message().to_string())?;
        self.run_favorite(&id, window, cx)
    }

    pub(crate) fn remove_selected_favorite(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Result<String, String> {
        let action = FavoritesBrowseListAction::Remove;
        let id = self
            .selected_favorite_id()
            .ok_or_else(|| action.selection_required_message().to_string())?;
        let name = self.favorite_row(&id).name;

        let previous = script_kit_gpui::favorites::load_favorites()
            .map_err(|error| action.failure_message(error))?;
        if !previous.script_ids.contains(&id) {
            return Err(action.missing_favorite_message(&name));
        }

        tracing::info!(
            favorite_id = %id,
            action = "favorite_remove",
            "Removing favorite"
        );
        match script_kit_gpui::favorites::remove_favorite(&id) {
            Ok(changed) => {
                let success_message = action.success_message(&name);
                self.favorite_change_done(id, previous, changed, success_message.clone(), cx);
                Ok(success_message)
            }
            Err(e) => {
                tracing::error!(
                    error = %e,
                    action = "favorite_remove_failed",
                    "Failed to remove favorite"
                );
                Err(action.failure_message(e))
            }
        }
    }

    pub(crate) fn move_selected_favorite_up(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Result<String, String> {
        let action = FavoritesBrowseListAction::MoveUp;
        let id = self
            .selected_favorite_id()
            .ok_or_else(|| action.selection_required_message().to_string())?;
        let name = self.favorite_row(&id).name;
        let favorites = script_kit_gpui::favorites::load_favorites()
            .map_err(|error| action.failure_message(error))?;
        let Some(original_index) = favorites.script_ids.iter().position(|item| item == &id) else {
            return Err(action.missing_favorite_message(&name));
        };
        if original_index == 0 {
            let message = action
                .boundary_message(&name)
                .unwrap_or_else(|| format!("'{name}' is already first"));
            self.notice_done(message.clone(), cx);
            return Ok(message);
        }

        tracing::info!(
            favorite_id = %id,
            action = "favorite_move_up",
            "Moving favorite up"
        );
        let changed = script_kit_gpui::favorites::move_favorite_up(&id)
            .map_err(|e| action.failure_message(e))?;
        let message = action.success_message(&name);
        self.favorite_change_done(id, favorites, changed, message.clone(), cx);
        Ok(message)
    }

    pub(crate) fn move_selected_favorite_down(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Result<String, String> {
        let action = FavoritesBrowseListAction::MoveDown;
        let id = self
            .selected_favorite_id()
            .ok_or_else(|| action.selection_required_message().to_string())?;
        let name = self.favorite_row(&id).name;
        let favorites = script_kit_gpui::favorites::load_favorites()
            .map_err(|error| action.failure_message(error))?;
        let Some(original_index) = favorites.script_ids.iter().position(|item| item == &id) else {
            return Err(action.missing_favorite_message(&name));
        };
        if original_index + 1 >= favorites.script_ids.len() {
            let message = action
                .boundary_message(&name)
                .unwrap_or_else(|| format!("'{name}' is already last"));
            self.notice_done(message.clone(), cx);
            return Ok(message);
        }

        tracing::info!(
            favorite_id = %id,
            action = "favorite_move_down",
            "Moving favorite down"
        );
        let changed = script_kit_gpui::favorites::move_favorite_down(&id)
            .map_err(|e| action.failure_message(e))?;
        let message = action.success_message(&name);
        self.favorite_change_done(id, favorites, changed, message.clone(), cx);
        Ok(message)
    }
}
