//! Context owned by the current view. Construct tabs from already loaded model
//! state: never read Finder, the pasteboard, a note body or a script to draw a tab.
use super::{notes::NoteDoc, views::HostedView};
use crate::{AppView, ScriptListApp};
use sk_one_window::{
    window::subject_tabs::{SubjectPage, TabSource},
    Row, Subject, SubjectKind,
};

fn page(
    key: &str,
    label: &str,
    title: &str,
    body: &str,
    icon: &str,
    rows: Vec<Row>,
    now: u64,
) -> SubjectPage {
    let id = crate::scripts::command_contract::main_menu_row_semantic_id(key);
    SubjectPage::for_view(
        id,
        TabSource {
            subject: Subject {
                kind: SubjectKind::Thing,
                label: label.into(),
                title: title.into(),
                icon: icon.into(),
                ..Default::default()
            },
            label: label.into(),
            body: body.into(),
            icon: icon.into(),
            rows,
            age_ms: 0,
        },
        now,
    )
}

impl ScriptListApp {
    pub(super) fn local_view_subjects(&self) -> Vec<SubjectPage> {
        let mut result = Vec::new();
        let now = self.one_window_clock();
        if matches!(
            self.current_view,
            AppView::ArgPrompt { .. }
                | AppView::SelectPrompt { .. }
                | AppView::PathPrompt { .. }
                | AppView::FormPrompt { .. }
                | AppView::EditorPrompt { .. }
                | AppView::TermPrompt { .. }
                | AppView::DivPrompt { .. }
                | AppView::TemplatePrompt { .. }
        ) {
            if let Some(script) = self
                .current_script_subject
                .as_ref()
                .filter(|s| (s.is_script || s.is_scriptlet) && !s.path.is_empty())
            {
                result.push(page(
                    &format!("script:{}", script.path),
                    "This script",
                    &script.name,
                    &script.path,
                    "code",
                    vec![
                        Row::new("show", "Show script location").with_icon("file"),
                        Row::new("ask", "Ask about the script location").with_icon("sparkles"),
                    ],
                    now,
                ));
            }
        }
        if let Some(dir) = self.current_file_search_directory_abs() {
            result.push(page(
                &format!("folder:{dir}"),
                "Folder",
                &dir,
                &dir,
                "folder",
                vec![
                    Row::new("show", "Show folder path").with_icon("folder"),
                    Row::new("ask", "Ask about this folder path").with_icon("sparkles"),
                ],
                now,
            ));
        }
        if let Some(HostedView::Notes(list)) = self.one_window_hosted_view() {
            if let Some(note) = list.found.get(list.sel) {
                let target = match &note.doc {
                    NoteDoc::Note(id) => Some((id.0.to_string(), "open-note")),
                    NoteDoc::Day(day) => Some((day.to_string(), "open-day")),
                    _ => None,
                };
                if let Some((id, verb)) = target {
                    result.push(page(
                        &format!("note:{id}"),
                        "Highlighted note",
                        &note.title,
                        &id,
                        "file",
                        vec![Row::new(verb, "Open the highlighted note").with_icon("file")],
                        now,
                    ));
                }
            }
            let day = list.today_on_open.to_string();
            result.push(page(
                &format!("today:{day}"),
                "Today",
                &day,
                &day,
                "calendar",
                vec![Row::new("open-day", "Open today's page").with_icon("calendar")],
                now,
            ));
        }
        if matches!(self.current_view, AppView::ScriptList) && self.one_window.in_view() {
            let mut names: Vec<_> = self
                .one_window
                .context()
                .iter()
                .map(|c| c.title.as_str())
                .collect();
            if self
                .one_window
                .views()
                .top()
                .is_some_and(|v| v.name == sk_one_window::chat::VIEW)
            {
                if let Some(chat) = self.one_window.chat() {
                    names.extend(chat.with.iter().map(|s| s.title.as_str()));
                }
            }
            if !names.is_empty() {
                let list = names.join("\n");
                result.push(page(
                    &format!("attached:{list}"),
                    "Attached",
                    "Attached items",
                    &list,
                    "paperclip",
                    vec![Row::new("show", "Review attached item names").with_icon("list")],
                    now,
                ));
            }
        }
        result
    }
}
