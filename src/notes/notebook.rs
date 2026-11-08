//! In-memory, read-only editions for notebook browsing. Preparing one neither prints nor writes a file.
use super::{
    day_switcher, export, metadata,
    search_model::{load_note_search_document, NoteSearchDocumentId},
};
// The binary owns these operation routes; storage owns their transactions.
#[allow(unused_imports)]
pub(crate) use super::storage::{
    add_notebook_topic, add_related_note, notebook_stamp, notebook_targets, notebook_title_key,
    restore_notebook_edition, undo_notebook_edit, NotebookStamp, NotebookUndo,
};
use anyhow::{ensure, Result};
use std::{path::Path, sync::Arc};
use unicode_segmentation::UnicodeSegmentation as _;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SheetKind {
    Print,
    Export,
    Compare,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TopicDraft {
    pub stamp: NotebookStamp,
    pub title: String,
    pub words: String,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CompareCurrent {
    pub stamp: NotebookStamp,
    pub title: String,
    pub body: String,
    pub sequences: Vec<i64>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SheetPage {
    pub title: String,
    pub body: String,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NotebookSheet {
    pub kind: SheetKind,
    pub pages: Arc<[SheetPage]>,
    pub index: usize,
    pub entries: usize,
    pub markdown: Option<Arc<str>>,
    pub comparison: Option<Arc<CompareCurrent>>,
}
impl NotebookSheet {
    pub fn heading(&self) -> &'static str {
        match self.kind {
            SheetKind::Print => "Print preview",
            SheetKind::Export => "Notebook export preview",
            SheetKind::Compare => "Compare saved editions",
        }
    }
    pub fn page(&self) -> &SheetPage {
        &self.pages[self.index]
    }
    pub fn step(&mut self, by: isize) {
        self.index = self
            .index
            .saturating_add_signed(by)
            .min(self.pages.len().saturating_sub(1));
    }
    pub fn range_label(&self) -> String {
        if let Some(c) = &self.comparison {
            if c.sequences.is_empty() {
                "No earlier saves".into()
            } else {
                format!("Edition {} of {}", self.index + 1, c.sequences.len())
            }
        } else {
            format!("Page {} of {}", self.index + 1, self.pages.len())
        }
    }
}
const PRINT_COLUMNS: usize = 68;
const PRINT_LINES: usize = 40;
const PREVIEW_BYTES: usize = 16 * 1024 * 1024;
fn printable_lines(body: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in body.lines() {
        if line.trim().is_empty() {
            out.push(String::new());
            continue;
        }
        let mut current = String::new();
        let mut width = 0;
        for word in line.split_whitespace() {
            let n = word.graphemes(true).count();
            if width > 0 && width + 1 + n > PRINT_COLUMNS {
                out.push(std::mem::take(&mut current));
                width = 0;
            }
            if width > 0 {
                current.push(' ');
                width += 1;
            }
            for g in word.graphemes(true) {
                if width == PRINT_COLUMNS {
                    out.push(std::mem::take(&mut current));
                    width = 0;
                }
                current.push_str(g);
                width += 1;
            }
        }
        out.push(current);
    }
    out
}
pub(crate) fn print_text(title: &str, markdown: &str) -> Result<NotebookSheet> {
    ensure!(
        markdown.len() <= PREVIEW_BYTES,
        "note is too large for print preview"
    );
    let text = export::markdown_to_plain_text(metadata::strip_frontmatter(markdown));
    let text = text
        .strip_prefix(title)
        .filter(|tail| tail.is_empty() || tail.starts_with('\n'))
        .unwrap_or(&text)
        .trim_start_matches('\n');
    let mut pages = printable_lines(text)
        .chunks(PRINT_LINES)
        .map(|lines| SheetPage {
            title: title.into(),
            body: lines.join("\n"),
        })
        .collect::<Vec<_>>();
    if pages.is_empty() {
        pages.push(SheetPage {
            title: title.into(),
            body: String::new(),
        });
    }
    Ok(NotebookSheet {
        kind: SheetKind::Print,
        pages: pages.into(),
        index: 0,
        entries: 1,
        markdown: None,
        comparison: None,
    })
}
pub(crate) fn print_note(id: NoteSearchDocumentId, days: &Path) -> Result<NotebookSheet> {
    let doc = load_note_search_document(id, days)
        .map_err(|_| anyhow::anyhow!("selected note is unavailable"))?;
    print_text(&doc.title, &doc.content)
}
fn assemble(mut docs: Vec<(NoteSearchDocumentId, String, String)>) -> Result<NotebookSheet> {
    // No search limit and no silently partial export. Referenced resources stay links.
    ensure!(
        docs.iter()
            .try_fold(0usize, |sum, (_, t, c)| sum
                .checked_add(t.len())?
                .checked_add(c.len()))
            .is_some_and(|n| n <= PREVIEW_BYTES),
        "notebook is too large for one preview"
    );
    docs.sort_by(|(ia, a, _), (ib, b, _)| {
        a.to_lowercase()
            .cmp(&b.to_lowercase())
            .then_with(|| ia.stable_id().cmp(&ib.stable_id()))
    });
    let entries = docs.len();
    let mut export = String::from("# Notebook\n");
    let mut pages = vec![SheetPage {
        title: format!("Notebook · {entries} entries"),
        body: docs
            .iter()
            .map(|(_, t, _)| format!("• {t}"))
            .collect::<Vec<_>>()
            .join("\n"),
    }];
    for (_, title, raw) in docs {
        let content = metadata::strip_frontmatter(&raw);
        export.push_str("\n---\n\n");
        if !content
            .lines()
            .next()
            .is_some_and(|l| l.strip_prefix("# ").is_some_and(|s| s.trim() == title))
        {
            export.push_str("# ");
            export.push_str(&title);
            export.push_str("\n\n");
        }
        export.push_str(content);
        if !content.ends_with('\n') {
            export.push('\n');
        }
        pages.push(SheetPage {
            title,
            body: content.into(),
        });
    }
    Ok(NotebookSheet {
        kind: SheetKind::Export,
        pages: pages.into(),
        index: 0,
        entries,
        markdown: Some(export.into()),
        comparison: None,
    })
}
pub(crate) fn export_notebook(days: &Path) -> Result<NotebookSheet> {
    let mut docs = super::get_all_notes()?
        .into_iter()
        .filter(|n| n.deleted_at.is_none())
        .map(|n| (NoteSearchDocumentId::Note(n.id), n.title, n.content))
        .collect::<Vec<_>>();
    docs.extend(
        day_switcher::load_day_note_switcher_entries_result(days)?
            .into_iter()
            .map(|d| (NoteSearchDocumentId::Day(d.date), d.title, d.content)),
    );
    assemble(docs)
}

pub(crate) fn compare_note(id: super::NoteId) -> Result<NotebookSheet> {
    let data = super::storage::compare_notebook_editions(id)?;
    let sequences = data.earlier.iter().map(|e| e.sequence).collect();
    let mut pages = data
        .earlier
        .into_iter()
        .map(|e| SheetPage {
            title: format!("Earlier: {} · {}", e.title, e.saved_at),
            body: e.content,
        })
        .collect::<Vec<_>>();
    if pages.is_empty() {
        pages.push(SheetPage {
            title: "No earlier saves yet".into(),
            body: "The next change you save keeps this edition for comparison.".into(),
        });
    }
    Ok(NotebookSheet {
        kind: SheetKind::Compare,
        pages: pages.into(),
        index: 0,
        entries: 1,
        markdown: None,
        comparison: Some(Arc::new(CompareCurrent {
            stamp: data.stamp,
            title: data.current.title,
            body: data.current.content,
            sequences,
        })),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn print_pages_preserve_words_and_never_split_a_grapheme() {
        let line = "👩🏽‍🔬".repeat(PRINT_COLUMNS + 1);
        let body = format!(
            "# Cards\n\n{}",
            (0..PRINT_LINES)
                .map(|_| line.clone())
                .collect::<Vec<_>>()
                .join("\n\n")
        );
        let p = print_text("Cards", &body).unwrap();
        assert!(p.pages.len() > 1);
        let literal = p
            .pages
            .iter()
            .flat_map(|page| page.body.lines())
            .collect::<String>();
        assert_eq!(literal, line.repeat(PRINT_LINES));
        assert!(p.markdown.is_none());
    }
    #[test]
    fn an_export_has_the_complete_corpus_not_the_search_limit() {
        let docs = (0..205)
            .map(|i| {
                (
                    NoteSearchDocumentId::Note(super::super::NoteId::new()),
                    format!("Card {i}"),
                    format!("Body {i}!"),
                )
            })
            .collect();
        let s = assemble(docs).unwrap();
        assert_eq!(s.entries, 205);
        assert_eq!(s.pages.len(), 206);
        let m = s.markdown.unwrap();
        for i in 0..205 {
            assert!(m.contains(&format!("Body {i}!")));
        }
    }
}
