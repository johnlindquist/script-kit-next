//! A view's tab selection changes the panel, never executes its first action. The
//! adapter supplies the current surface generation and an opaque subject identity.
//! A click from an older view or an older highlighted subject is not transferable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Panel {
    Browse,
    Actions,
    Subject(String),
}

pub struct ViewTabs {
    pub owner: String,
    pub title: String,
    pub icon: &'static str,
    pub action: Option<(String, &'static str)>,
    pub subjects: Vec<crate::window::subject_tabs::SubjectPage>,
    pub selected: Panel,
}

impl ViewTabs {
    pub fn items(&self) -> impl Iterator<Item = (Panel, String, &str, &str)> {
        std::iter::once((
            Panel::Browse,
            format!("view/{}/browse", self.owner),
            self.title.as_str(),
            self.icon,
        ))
        .chain(self.action.as_ref().map(|(id, label)| {
            (
                Panel::Actions,
                format!("view/{}/actions/{id}", self.owner),
                *label,
                "list",
            )
        }))
        .chain(self.subjects.iter().map(|page| {
            (
                Panel::Subject(page.id.clone()),
                format!("view/{}/subject/{}", self.owner, page.id),
                page.source.label.as_str(),
                page.source.icon.as_str(),
            )
        }))
    }

    pub fn pick(&self, id: &str) -> Option<Panel> {
        self.items()
            .find(|(_, key, _, _)| key == id)
            .map(|(panel, ..)| panel)
    }

    pub fn cycle(&self, text_empty: bool, backwards: bool) -> Option<String> {
        let items: Vec<_> = self.items().collect();
        if !text_empty || items.len() < 2 {
            return None;
        }
        let at = items.iter().position(|(p, ..)| *p == self.selected)?;
        let step = if backwards { items.len() - 1 } else { 1 };
        Some(items[(at + step) % items.len()].1.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repainting_a_different_clip_or_reopening_history_invalidates_the_pick() {
        let mut tabs = ViewTabs {
            owner: "clipboard/10".into(),
            title: "Clipboard History".into(),
            icon: "clipboard",
            action: Some(("first".into(), "Clip actions")),
            subjects: Vec::new(),
            selected: Panel::Browse,
        };
        let actions = tabs.cycle(true, false).unwrap();
        assert_eq!(tabs.pick(&actions), Some(Panel::Actions));
        assert_eq!(tabs.cycle(false, true), None);
        tabs.action = Some(("second".into(), "Clip actions"));
        assert_eq!(tabs.pick(&actions), None);
        let newer = tabs.cycle(true, true).unwrap();
        tabs.owner = "clipboard/11".into();
        assert_eq!(tabs.pick(&newer), None);
    }
}
