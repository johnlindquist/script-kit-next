use super::*;

/// Collect visible elements for a SelectPrompt's getElements protocol response.
///
/// Separated from the struct method so it can be tested without a GPUI context.
pub(crate) fn collect_select_prompt_elements(
    filter_text: &str,
    choices: &[Choice],
    filtered_choices: &[usize],
    selected: &HashSet<usize>,
    focused_index: usize,
    limit: usize,
) -> (Vec<crate::protocol::ElementInfo>, usize) {
    let total_count = filtered_choices.len() + 2; // input + list + choices
    let mut elements = Vec::with_capacity(limit.min(total_count));

    // Filter input element
    if elements.len() < limit {
        elements.push(crate::protocol::ElementInfo::input(
            "select-filter",
            Some(filter_text),
            true,
        ));
    }

    // Choices list container
    if elements.len() < limit {
        elements.push(crate::protocol::ElementInfo::list(
            "select-choices",
            filtered_choices.len(),
        ));
    }

    // Visible choice rows expose the same semantic IDs as rendered row elements.
    for (display_idx, &choice_idx) in filtered_choices.iter().enumerate() {
        if elements.len() >= limit {
            break;
        }

        let choice = &choices[choice_idx];
        let is_selected = selected.contains(&choice_idx);
        let is_focused = display_idx == focused_index;

        elements.push(crate::protocol::ElementInfo {
            semantic_id: select_choice_semantic_id(choice, choice_idx),
            element_type: crate::protocol::ElementType::Choice,
            text: Some(choice.name.clone()),
            value: Some(choice.value.clone()),
            content: None,
            selected: Some(is_selected),
            focused: Some(is_focused),
            index: Some(display_idx),
            role: None,
            kind: None,
            source: None,
            source_name: None,
            selectable: None,
            status_kind: None,
            action_disabled: None,
            style: None,
        });
    }

    (elements, total_count)
}

/// SelectPrompt - Multi-select from choices
///
/// Allows selecting multiple items from a list of choices.
/// Use Cmd/Ctrl+Space to toggle selection, Enter to submit selected items.
pub struct SelectPrompt {
    /// Unique ID for this prompt instance
    pub id: String,
    /// Placeholder text for the search input
    pub placeholder: Option<String>,
    /// Available choices
    pub choices: Vec<Choice>,
    /// Cached searchable/indexed choice data to reduce refilter work
    pub(super) choice_index: Vec<SelectChoiceIndex>,
    /// Indices of marked choices, independent of focus, filtering and review.
    pub selected: HashSet<usize>,
    pub(super) marked_only: bool,
    /// Visible guidance after a blocked zero-selection submit.
    pub submission_hint: Option<String>,
    /// Filtered choice indices (for display)
    pub filtered_choices: Vec<usize>,
    /// The trimmed words `filtered_choices` was computed for, as typed (case matters to
    /// the matcher, so "Ab" then "ab" is not a narrowing).
    filtered_for: String,
    /// Currently focused index in filtered list
    pub focused_index: usize,
    /// Currently hovered index in filtered list
    pub hovered_index: Option<usize>,
    /// After arrow navigation, Space acts on the deliberately targeted row; editing hands it back to the query.
    pub(super) row_keys: bool,
    /// Filter text
    pub filter_text: String,
    input_revision: u64,
    /// Whether multiple selection is allowed
    pub multiple: bool,
    /// Focus handle for keyboard input
    pub focus_handle: FocusHandle,
    /// Callback when user submits
    pub on_submit: SubmitCallback,
    /// Theme for styling
    pub theme: Arc<theme::Theme>,
    /// Design variant for styling
    pub design_variant: DesignVariant,
    /// Scroll handle for virtualized choices list
    pub list_scroll_handle: UniformListScrollHandle,
    pub(crate) header_context: Option<crate::components::subject_tab_bar::ViewBand>,
    pub(crate) disabled_choices: HashSet<usize>,
}
impl SelectPrompt {
    pub(crate) fn dictation_input_revision(&self, _cx: &gpui::App) -> u64 {
        self.input_revision
    }

    fn advance_input_revision(&mut self) {
        assert!(
            self.input_revision < u64::MAX,
            "select input revision exhausted"
        );
        self.input_revision += 1;
    }

    pub(super) fn set_focused_index(&mut self, index: usize) {
        if self.focused_index != index {
            self.advance_input_revision();
            self.focused_index = index;
        }
    }

    pub(crate) fn set_header_context(
        &mut self,
        context: crate::components::subject_tab_bar::ViewBand,
    ) {
        self.header_context = Some(context);
    }
    pub fn with_disabled_choices(mut self, indices: impl IntoIterator<Item = usize>) -> Self {
        self.disabled_choices = indices
            .into_iter()
            .filter(|index| *index < self.choices.len())
            .collect();
        let previous_len = self.selected.len();
        self.selected
            .retain(|index| !self.disabled_choices.contains(index));
        if self.selected.len() != previous_len {
            self.advance_input_revision();
        }
        self
    }

    pub fn new(
        id: String,
        placeholder: Option<String>,
        choices: Vec<Choice>,
        multiple: bool,
        focus_handle: FocusHandle,
        on_submit: SubmitCallback,
        theme: Arc<theme::Theme>,
    ) -> Self {
        logging::log(
            "PROMPTS",
            &format!(
                "SelectPrompt::new with {} choices (multiple: {})",
                choices.len(),
                multiple
            ),
        );
        crate::components::emit_prompt_chrome_audit(
            &crate::components::PromptChromeAudit::minimal_list("prompts::select", true),
        );

        let filtered_choices: Vec<usize> = (0..choices.len()).collect();
        let choice_index: Vec<SelectChoiceIndex> = choices
            .iter()
            .enumerate()
            .map(|(source_index, choice)| SelectChoiceIndex::from_choice(choice, source_index))
            .collect();

        SelectPrompt {
            id,
            placeholder,
            choices,
            choice_index,
            selected: HashSet::new(),
            marked_only: false,
            submission_hint: None,
            header_context: None,
            disabled_choices: HashSet::new(),
            filtered_choices,
            filtered_for: String::new(),
            focused_index: 0,
            row_keys: false,
            hovered_index: None,
            filter_text: String::new(),
            input_revision: 0,
            multiple,
            focus_handle,
            on_submit,
            theme,
            design_variant: DesignVariant::Default,
            list_scroll_handle: UniformListScrollHandle::new(),
        }
    }

    /// Refilter choices based on current filter_text
    ///
    /// Typing forward only narrows: a choice that missed the shorter words misses the longer
    /// ones too, so only the previous matches are scored again. Backspace and words using
    /// the matcher's operators (`!`, `^`, `$`, `'`, `\`) score every choice.
    fn refilter(&mut self) {
        self.row_keys = false;
        let trimmed_filter = self.filter_text.trim();
        if trimmed_filter.is_empty() {
            self.filtered_choices = (0..self.choices.len())
                .filter(|i| !self.marked_only || self.selected.contains(i))
                .collect();
            self.filtered_for.clear();
            self.set_focused_index(0);
            self.hovered_index = None;
            return;
        }

        let query_lower = trimmed_filter.to_lowercase();
        let narrows = !self.filtered_for.is_empty()
            && trimmed_filter.starts_with(self.filtered_for.as_str())
            && !trimmed_filter.contains(['!', '^', '$', '\'', '\\']);
        let candidates = if narrows {
            std::mem::take(&mut self.filtered_choices)
        } else {
            (0..self.choices.len()).collect()
        };
        let mut nucleo = scripts::NucleoCtx::new(trimmed_filter);
        let mut scored_matches: Vec<(usize, u32)> = candidates
            .into_iter()
            .filter(|i| !self.marked_only || self.selected.contains(i))
            .filter_map(|idx| {
                score_choice_for_filter(
                    &self.choices[idx],
                    &self.choice_index[idx],
                    &query_lower,
                    &mut nucleo,
                )
                .map(|score| (idx, score))
            })
            .collect();
        self.filtered_for = trimmed_filter.to_string();

        scored_matches.sort_by(|(a_idx, a_score), (b_idx, b_score)| {
            b_score.cmp(a_score).then_with(|| {
                self.choice_index[*a_idx]
                    .name_lower
                    .cmp(&self.choice_index[*b_idx].name_lower)
            })
        });

        self.filtered_choices = scored_matches.into_iter().map(|(idx, _)| idx).collect();
        self.set_focused_index(0);
        self.hovered_index = None;
    }

    /// Set the filter text programmatically
    pub fn set_input(&mut self, text: String, cx: &mut Context<Self>) {
        if self.filter_text == text {
            return;
        }

        self.filter_text = text;
        self.advance_input_revision();
        self.refilter();
        self.list_scroll_handle
            .scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    pub(super) fn space_targets_row(&self) -> bool {
        self.multiple && (self.filter_text.is_empty() || self.row_keys)
    }
    pub(super) fn selection_summary(&self) -> String {
        if let Some(hint) = &self.submission_hint {
            return hint.clone();
        }
        let toggle = if self.space_targets_row() {
            "Space"
        } else {
            "⌘Space"
        };
        let scope = if self.marked_only {
            "Marked only · "
        } else {
            ""
        };
        format!("{scope}{} selected · {toggle} to mark", self.selected.len())
    }
    fn take_row_keys(&mut self) -> bool {
        if self.multiple && !self.filter_text.is_empty() && !self.row_keys {
            self.row_keys = true;
            self.advance_input_revision();
            true
        } else {
            false
        }
    }

    fn mark_action_prefix(&self, instance: u64) -> String {
        format!("select:marks:{instance}:{}:", self.input_revision)
    }

    pub(crate) fn marked_group_actions(
        &self,
        instance: u64,
    ) -> (String, Vec<crate::actions::Action>) {
        use crate::actions::{Action, ActionCategory};
        let count = self.selected.len();
        let title = format!(
            "{count} marked {}",
            if count == 1 { "choice" } else { "choices" }
        );
        if !self.multiple {
            return ("Choices".into(), Vec::new());
        }
        let prefix = self.mark_action_prefix(instance);
        let toggle = if self.marked_only {
            "Show all choices"
        } else {
            "Show only marked choices"
        };
        let actions = [
            ("review", toggle, "Change what is visible without submitting or changing the marks"),
            ("invert", "Invert marks", "Exchange marked and unmarked choices across the whole list, excluding disabled choices"),
        ].into_iter().map(|(key, name, description)| {
            Action::new(format!("{prefix}{key}"), name, Some(description.into()), ActionCategory::ScriptContext)
                .with_section(&title)
        }).collect();
        (title, actions)
    }

    /// Rebuild from the full source when the group changes; the previous filter
    /// may have excluded a newly marked item. Keep the same focused choice if possible.
    fn refresh_marked_scope(&mut self) {
        let old_index = self.focused_index;
        let old_choice = self.filtered_choices.get(old_index).copied();
        self.filtered_for.clear();
        self.refilter();
        let index = old_choice
            .and_then(|i| self.filtered_choices.iter().position(|&j| i == j))
            .unwrap_or_else(|| old_index.min(self.filtered_choices.len().saturating_sub(1)));
        self.set_focused_index(index);
        if !self.filtered_choices.is_empty() {
            self.list_scroll_handle
                .scroll_to_item(index, ScrollStrategy::Nearest);
        }
    }

    pub(crate) fn run_marked_group_action(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        if !self.multiple {
            return false;
        }
        let prefix = self.mark_action_prefix(cx.entity_id().as_u64());
        match id.strip_prefix(&prefix) {
            Some("review") => self.marked_only = !self.marked_only,
            Some("invert") => {
                self.selected = (0..self.choices.len())
                    .filter(|i| !self.disabled_choices.contains(i) && !self.selected.contains(i))
                    .collect();
            }
            _ => return false,
        }
        self.submission_hint = None;
        self.refresh_marked_scope();
        self.advance_input_revision();
        cx.notify();
        true
    }

    /// Toggle selection of currently focused item
    pub(super) fn toggle_selection(&mut self, cx: &mut Context<Self>) {
        if let Some(&choice_idx) = self.filtered_choices.get(self.focused_index) {
            if self.disabled_choices.contains(&choice_idx) {
                return;
            }
            if toggle_choice_selection(&mut self.selected, choice_idx, self.multiple) {
                self.row_keys = true;
                self.advance_input_revision();
                self.submission_hint = None;
                if self.marked_only {
                    self.refresh_marked_scope();
                }
                cx.notify();
            }
        }
    }

    /// Submit selected items as JSON array
    pub(crate) fn submit(&mut self, cx: &mut Context<Self>) -> bool {
        if !select_submission_is_allowed(self.multiple, self.selected.len()) {
            self.submission_hint = Some("Select at least one item".to_string());
            cx.notify();
            return false;
        }
        let mut selected_indices: Vec<usize> = self.selected.iter().copied().collect();
        selected_indices.sort_unstable();
        let focused_choice_index = self.filtered_choices.get(self.focused_index).copied();
        let resolved_indices =
            resolve_submission_indices(self.multiple, &selected_indices, focused_choice_index);
        if resolved_indices.is_empty()
            || resolved_indices
                .iter()
                .any(|index| self.disabled_choices.contains(index))
        {
            self.submission_hint = Some("Choose an available item".to_string());
            cx.notify();
            return false;
        }

        let selected_values: Vec<String> = resolved_indices
            .iter()
            .filter_map(|&idx| self.choices.get(idx).map(|choice| choice.value.clone()))
            .collect();

        let json_str = serde_json::to_string(&selected_values).unwrap_or_else(|_| "[]".to_string());
        (self.on_submit)(self.id.clone(), Some(json_str));
        true
    }

    /// Cancel - submit None
    pub(super) fn submit_cancel(&mut self) {
        (self.on_submit)(self.id.clone(), None);
    }

    fn move_focus_by(&mut self, delta: isize, cx: &mut Context<Self>) {
        let acquired = self.take_row_keys();
        let next = self
            .focused_index
            .saturating_add_signed(delta)
            .min(self.filtered_choices.len().saturating_sub(1));
        let moved = next != self.focused_index;
        if moved {
            self.set_focused_index(next);
            self.hovered_index = None;
            self.list_scroll_handle
                .scroll_to_item(next, ScrollStrategy::Nearest);
        }
        if moved || acquired {
            cx.notify();
        }
    }
    pub(super) fn move_up(&mut self, cx: &mut Context<Self>) {
        self.move_focus_by(-1, cx);
    }
    pub(super) fn move_down(&mut self, cx: &mut Context<Self>) {
        self.move_focus_by(1, cx);
    }

    /// Handle character input
    pub(super) fn handle_char(&mut self, ch: char, cx: &mut Context<Self>) {
        if !should_append_to_filter(ch) {
            return;
        }
        self.filter_text.push(ch);
        self.advance_input_revision();
        self.refilter();
        self.list_scroll_handle
            .scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    /// Handle backspace
    pub(super) fn handle_backspace(&mut self, cx: &mut Context<Self>) {
        if !self.filter_text.is_empty() {
            self.filter_text.pop();
            self.advance_input_revision();
            self.refilter();
            self.list_scroll_handle
                .scroll_to_item(0, ScrollStrategy::Top);
            cx.notify();
        }
    }

    /// Collect visible elements for getElements protocol introspection.
    pub(crate) fn collect_elements(
        &self,
        limit: usize,
    ) -> (Vec<crate::protocol::ElementInfo>, usize) {
        let (mut elements, total) = collect_select_prompt_elements(
            &self.filter_text,
            &self.choices,
            &self.filtered_choices,
            &self.selected,
            self.focused_index,
            limit,
        );
        for element in &mut elements {
            if self.multiple && element.element_type == crate::protocol::ElementType::List {
                element.text = Some(self.selection_summary());
            }
            if let Some(index) = element
                .index
                .and_then(|index| self.filtered_choices.get(index))
            {
                let disabled = self.disabled_choices.contains(index);
                element.action_disabled = disabled.then(|| "choice_disabled".to_string());
                element.selectable = Some(!disabled);
            }
        }
        (elements, total)
    }

    /// Select all choices (Ctrl+A)
    pub(super) fn toggle_select_all_filtered(&mut self, cx: &mut Context<Self>) {
        if !self.multiple {
            return;
        }

        let enabled: Vec<usize> = self
            .filtered_choices
            .iter()
            .copied()
            .filter(|index| !self.disabled_choices.contains(index))
            .collect();
        toggle_filtered_selection(&mut self.selected, &enabled);
        if !enabled.is_empty() {
            self.advance_input_revision();
            self.submission_hint = None;
            if self.marked_only {
                self.refresh_marked_scope();
            }
        }
        cx.notify();
    }
}
