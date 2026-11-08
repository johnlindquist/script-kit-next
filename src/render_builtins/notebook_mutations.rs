impl ScriptListApp {
    pub(crate) fn handle_notebook_topic_key(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let AppView::NotesBrowseView { search } = &self.current_view else {
            return false;
        };
        if search.topic.is_none() {
            return false;
        }
        match key {
            "escape" | "esc" => self.finish_notebook_topic(window, cx),
            "enter" | "return" => {
                let id = format!("{}save-topic", Self::notebook_prefix(search));
                self.run_notebook_edit_action(&id, window, cx);
                true
            }
            _ => false,
        }
    }
    fn notebook_source_note(
        search: &crate::notes::search_model::NoteSearchHostState,
    ) -> Option<crate::notes::NoteId> {
        match search.selected_id? {
            crate::notes::search_model::NoteSearchDocumentId::Note(id) => Some(id),
            _ => None,
        }
    }
    fn refresh_notebook_rows(&mut self, cx: &mut Context<Self>) {
        if let AppView::NotesBrowseView { search } = &mut self.current_view {
            if search.topic.is_none() {
                search.refresh(search.query.clone(), &crate::notes::notes_brain_days_dir());
            }
        }
        cx.notify();
    }
    pub(crate) fn finish_notebook_topic(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let AppView::NotesBrowseView { search } = &mut self.current_view else {
            return false;
        };
        if search.topic.take().is_none() {
            return false;
        }
        let query = search.query.clone();
        self.set_filter_text_immediate(query, window, cx);
        self.gpui_input_state
            .update(cx, |s, cx| s.set_placeholder("Search notes…", window, cx));
        cx.notify();
        true
    }
    fn notebook_edit_feedback(
        &mut self,
        outcome: anyhow::Result<Option<crate::notes::notebook::NotebookUndo>>,
        label: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match outcome {
            Err(e) => self.notice_failed(format!("Couldn’t change the note: {e}"), cx),
            Ok(change) => {
                self.finish_notebook_topic(window, cx);
                self.refresh_notebook_rows(cx);
                if let Some(undo) = change {
                    self.one_window_done_undoable(crate::line_notice::INFO,label.to_owned(),Box::new(move|app,cx|{
                    if let AppView::DayPage{entity}=&app.current_view {let p=entity.read(cx);if matches!(p.session.binding(),script_kit_gpui::day_page::DayPageBinding::Note{note_id,..} if note_id==&undo.stamp.id.as_str()) && p.session.is_dirty(){app.notice_failed("Couldn’t undo the notebook edit: the open note has unsaved edits",cx);return;}}
                    match crate::notes::notebook::undo_notebook_edit(undo){Ok(())=>{app.refresh_notebook_rows(cx);app.notice_done("Notebook edit undone",cx);},Err(e)=>app.notice_failed(format!("Couldn’t undo the notebook edit: {e}"),cx)}
                }),cx);
                } else {
                    self.notice_done("The note already has that value", cx);
                }
            }
        }
    }
    fn run_notebook_edit_action(
        &mut self,
        action: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        use crate::notes::notebook as store;
        let AppView::NotesBrowseView { search } = &self.current_view else {
            return false;
        };
        if !search.destination.offers_notebook_tools() {
            return false;
        }
        if let Some(encoded) = action.strip_prefix("notebook:target:") {
            let parts: Vec<_> = encoded.split(':').collect();
            if let [source, token, target, title_key] = parts.as_slice() {
                if let (Some(source), Some(target)) = (
                    crate::notes::NoteId::parse(source),
                    crate::notes::NoteId::parse(target),
                ) {
                    if Self::notebook_source_note(search) == Some(source) {
                        let stamp = store::NotebookStamp {
                            id: source,
                            token: (*token).into(),
                        };
                        let done = store::add_related_note(&stamp, target, title_key);
                        self.notebook_edit_feedback(done, "Related note linked", window, cx);
                    }
                }
            }
            return true;
        }
        let prefix = Self::notebook_prefix(search);
        let Some(verb) = action.strip_prefix(&prefix) else {
            return false;
        };
        if verb == "cancel-topic" {
            self.finish_notebook_topic(window, cx);
            return true;
        }
        if verb == "save-topic" {
            let Some(topic) = search.topic.clone() else {
                return true;
            };
            let done = store::add_notebook_topic(&topic.stamp, &topic.words);
            self.notebook_edit_feedback(done, "Note topic saved", window, cx);
            return true;
        }
        if verb == "restore" {
            let Some(sheet) = &search.sheet else {
                return true;
            };
            let Some(compare) = &sheet.comparison else {
                return true;
            };
            let Some(rev) = compare.sequences.get(sheet.index).copied() else {
                return true;
            };
            let done = store::restore_notebook_edition(&compare.stamp, rev);
            self.notebook_edit_feedback(done, "Earlier edition restored", window, cx);
            return true;
        }
        if !matches!(verb, "topic" | "relate") {
            return false;
        }
        let Some(source) = Self::notebook_source_note(search) else {
            return true;
        };
        let stamp = match store::notebook_stamp(source) {
            Ok(s) => s,
            Err(e) => {
                self.notice_failed(format!("Couldn’t open the note: {e}"), cx);
                return true;
            }
        };
        if verb == "topic" {
            let title = search
                .selected_row()
                .map(|r| r.title.clone())
                .unwrap_or_else(|| "Note".into());
            let AppView::NotesBrowseView { search } = &mut self.current_view else {
                return true;
            };
            search.topic = Some(crate::notes::notebook::TopicDraft {
                stamp,
                title,
                words: String::new(),
            });
            search.pending_sheet = None;
            search.generation = search.generation.saturating_add(1);
            self.set_filter_text_immediate(String::new(), window, cx);
            self.gpui_input_state.update(cx, |s, cx| {
                s.set_placeholder("Topic name", window, cx);
                s.focus(window, cx);
            });
            cx.notify();
            return true;
        }
        let targets = match store::notebook_targets(source) {
            Ok(t) => t,
            Err(e) => {
                self.notice_failed(format!("Couldn’t load related notes: {e}"), cx);
                return true;
            }
        };
        if targets.is_empty() {
            self.notice_done("No other named notes yet", cx);
            return true;
        }
        let actions = targets
            .into_iter()
            .map(|(id, title)| {
                let key = store::notebook_title_key(&title);
                crate::actions::Action::new(
                    format!(
                        "notebook:target:{}:{}:{}:{key}",
                        stamp.id.as_str(),
                        stamp.token,
                        id.as_str()
                    ),
                    title,
                    Some("Link to this note without merging either document".into()),
                    crate::actions::ActionCategory::ScriptContext,
                )
            })
            .collect();
        let theme = self.theme.clone();
        let dialog = cx.new(|cx| {
            let mut d = crate::actions::ActionsDialog::with_config(
                cx.focus_handle(),
                std::sync::Arc::new(|_| {}),
                actions,
                theme,
                Default::default(),
            );
            d.set_context_title(Some("Choose a related note".into()));
            d.set_match_main_window_background(true);
            d
        });
        self.one_window_stage_in_view(
            ActionsDialogHost::BuiltinList,
            dialog,
            Some("Choose a related note".into()),
            window,
            cx,
        );
        cx.notify();
        true
    }
}
