impl ScriptListApp {
    fn notebook_prefix(search: &crate::notes::search_model::NoteSearchHostState) -> String {
        format!(
            "notebook:{}:{}:",
            search.generation,
            search
                .selected_id
                .map(|i| i.stable_id())
                .unwrap_or_else(|| "all".into())
        )
    }
    fn notebook_actions(
        search: &crate::notes::search_model::NoteSearchHostState,
    ) -> (String, Vec<crate::actions::Action>) {
        use crate::actions::{Action, ActionCategory};
        let prefix = Self::notebook_prefix(search);
        let mut rows = vec![];
        let mut add = |op: &str, title: &str, sub: &str| {
            rows.push(
                Action::new(
                    format!("{prefix}{op}"),
                    title,
                    Some(sub.into()),
                    ActionCategory::ScriptContext,
                )
                .with_section("Notebook"),
            )
        };
        if let Some(topic) = &search.topic {
            if !topic.words.trim().is_empty() {
                add(
                    "save-topic",
                    "Save topic",
                    "Group the selected note without renaming it",
                );
            }
            add("cancel-topic", "Cancel topic", "Leave the note unchanged");
            return ("Note topic".into(), rows);
        }
        if let Some(sheet) = &search.sheet {
            if sheet
                .comparison
                .as_ref()
                .is_some_and(|c| !c.sequences.is_empty())
            {
                add("restore","Restore this earlier edition","Restore only after comparison; the current edition is retained and Undo is available");
            }
            if sheet.markdown.is_some() {
                add(
                    "copy-edition",
                    "Copy notebook as Markdown",
                    "Copy the entire prepared edition, not just this preview page",
                );
            }
            if sheet.index > 0 {
                add("previous", "Previous page", "Stay inside the preview");
            }
            if sheet.index + 1 < sheet.pages.len() {
                add("next", "Next page", "Stay inside the preview");
            }
            add(
                "back",
                "Back to notebook",
                "Keep the search and selected entry",
            );
            return (sheet.heading().into(), rows);
        }
        if search.selected_row().is_some() {
            add(
                "print",
                "Print preview",
                "Preview the selected entry on paper in this window; nothing is sent to a printer",
            );
        }
        if Self::notebook_source_note(search).is_some() {
            add(
                "relate",
                "Link a related note",
                "Choose another named note; keep both documents separate",
            );
            add(
                "topic",
                "Add a topic",
                "Group the note without changing its title",
            );
            add(
                "compare",
                "Compare earlier editions",
                "See a prior save beside the current text, without changing either",
            );
        }
        add("export","Preview notebook export","Prepare one Markdown edition of all active notes and day pages, independent of this search");
        if search.preview_visible {
            add(
                "titles",
                "Show titles only",
                "Hide the preview and body excerpts while browsing with someone",
            );
        } else {
            add(
                "previews",
                "Show note previews",
                "Show body excerpts and the selected note preview again",
            );
        }
        (
            search
                .selected_row()
                .map(|r| r.title.clone())
                .unwrap_or_else(|| "Notebook".into()),
            rows,
        )
    }
    pub(crate) fn dismiss_notebook_sheet(&mut self, cx: &mut Context<Self>) -> bool {
        if let AppView::NotesBrowseView { search } = &mut self.current_view {
            if search.sheet.take().is_some() || search.pending_sheet.take().is_some() {
                search.generation = search.generation.saturating_add(1);
                cx.notify();
                return true;
            }
        }
        false
    }
    fn run_notebook_action(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.run_notebook_edit_action(id, window, cx) {
            return;
        }
        let AppView::NotesBrowseView { search } = &mut self.current_view else {
            return;
        };
        if !search.destination.offers_notebook_tools() {
            return;
        }
        let prefix = Self::notebook_prefix(search);
        let Some(verb) = id.strip_prefix(&prefix) else {
            return;
        };
        match verb {
            "back" => {
                self.dismiss_notebook_sheet(cx);
            }
            "previous" | "next" => {
                if let Some(sheet) = search.sheet.as_mut() {
                    sheet.step(if verb == "next" { 1 } else { -1 });
                    search.generation = search.generation.saturating_add(1);
                    cx.notify();
                }
            }
            "copy-edition" => {
                if let Some(markdown) = search.sheet.as_ref().and_then(|s| s.markdown.clone()) {
                    match crate::platform::copy_text(&markdown) {
                        Ok(r) => {
                            self.notice_done(r.feedback("Copied notebook Markdown".into()), cx)
                        }
                        Err(e) => self.notice_failed(format!("Couldn’t copy notebook: {e}"), cx),
                    }
                }
            }
            "titles" | "previews" if search.sheet.is_none() => {
                search.preview_visible = verb == "previews";
                search.pending_sheet = None;
                search.generation = search.generation.saturating_add(1);
                cx.notify();
            }
            "print" | "export" | "compare" if search.sheet.is_none() && search.topic.is_none() => {
                let print = verb == "print";
                let compare = verb == "compare";
                let id = search.selected_id;
                if print && id.is_none() {
                    return;
                }
                let ticket = uuid::Uuid::new_v4();
                search.pending_sheet = Some(ticket);
                let root = crate::notes::notes_brain_days_dir();
                let read = cx.background_spawn(async move {
                    if compare {
                        let Some(crate::notes::search_model::NoteSearchDocumentId::Note(id)) = id
                        else {
                            anyhow::bail!("choose a named note");
                        };
                        crate::notes::notebook::compare_note(id)
                    } else if print {
                        crate::notes::notebook::print_note(
                            id.ok_or_else(|| anyhow::anyhow!("no selected entry"))?,
                            &root,
                        )
                    } else {
                        crate::notes::notebook::export_notebook(&root)
                    }
                });
                cx.spawn(async move |this, cx| {
                    let outcome = read.await;
                    let _ = this.update(cx, |app, cx| {
                        let AppView::NotesBrowseView { search } = &mut app.current_view else {
                            return;
                        };
                        if search.pending_sheet != Some(ticket) {
                            return;
                        }
                        search.pending_sheet = None;
                        match outcome {
                            Ok(sheet) => {
                                search.sheet = Some(sheet);
                                search.generation = search.generation.saturating_add(1);
                            }
                            Err(e) => app.notice_failed(
                                format!("Couldn’t prepare the notebook preview: {e}"),
                                cx,
                            ),
                        }
                        cx.notify();
                    });
                })
                .detach();
                cx.notify();
            }
            _ => {}
        }
    }
    fn render_notebook_sheet_body(
        &self,
        sheet: &crate::notes::notebook::NotebookSheet,
        cx: &Context<Self>,
    ) -> AnyElement {
        use crate::components::{Button, ButtonColors, ButtonVariant};
        let title = format!("{} · {}", sheet.heading(), sheet.range_label());
        let prefix = match &self.current_view {
            AppView::NotesBrowseView { search } => Self::notebook_prefix(search),
            _ => String::new(),
        };
        let button = |id: &'static str,
                      label: &'static str,
                      verb: &'static str,
                      enabled: bool,
                      cx: &Context<Self>| {
            let command = format!("{prefix}{verb}");
            Button::new(id, label, ButtonColors::from_theme(&self.theme))
                .variant(ButtonVariant::Ghost)
                .disabled(!enabled)
                .on_click(Box::new(cx.listener(move |app, _, w, cx| {
                    app.run_notebook_action(&command, w, cx)
                })))
        };
        let colors = crate::list_item::ListItemColors::from_theme(&self.theme);
        let bar = div()
            .flex_none()
            .w_full()
            .flex()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .child(crate::list_item::render_section_header(
                        &title, None, colors, true,
                    )),
            )
            .child(button(
                "notebook-previous",
                "Previous page",
                "previous",
                sheet.index > 0,
                cx,
            ))
            .child(button(
                "notebook-next",
                "Next page",
                "next",
                sheet.index + 1 < sheet.pages.len(),
                cx,
            ))
            .child(button(
                "notebook-back",
                "Back to notebook",
                "back",
                true,
                cx,
            ));
        let page = sheet.page();
        let paper = sheet.kind == crate::notes::notebook::SheetKind::Print;
        let body = div()
            .debug_selector(|| "notebook-sheet".into())
            .size_full()
            .flex()
            .flex_col()
            .child(bar)
            .child({
                let earlier = crate::components::document_sheet::document_sheet(
                    &page.title,
                    &page.body,
                    paper,
                    &self.theme,
                    self.current_design,
                );
                if let Some(c) = &sheet.comparison {
                    let current = crate::components::document_sheet::document_sheet_scoped(
                        "notebook-current-page",
                        &format!("Current: {}", c.title),
                        &c.body,
                        false,
                        &self.theme,
                        self.current_design,
                    );
                    self.render_builtin_split_main_content(earlier, current)
                } else {
                    earlier
                }
            });
        body.into_any_element()
    }
}
