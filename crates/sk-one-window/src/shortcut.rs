//! Inspect assigned shortcuts without changing or submitting the chord being recorded.
use crate::Key;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Panel {
    #[default]
    Recording,
    Assignments,
}

impl Panel {
    /// True means inspection owns this key; it must not record or submit a chord.
    pub fn key(&mut self, key: &Key) -> bool {
        match (*self, key) {
            (Self::Recording, Key::Tab) => *self = Self::Assignments,
            (Self::Assignments, Key::Tab | Key::Escape | Key::Enter) => *self = Self::Recording,
            (Self::Assignments, _) => {}
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspecting_assignments_never_records_or_submits_keys() {
        for back in [Key::Enter, Key::Escape, Key::Tab] {
            let mut panel = Panel::default();
            assert!(panel.key(&Key::Tab));
            assert_eq!(panel, Panel::Assignments);
            for key in [Key::Down, Key::Up, Key::Other("cmd-shift-k".into())] {
                assert!(panel.key(&key));
                assert_eq!(panel, Panel::Assignments);
            }
            assert!(panel.key(&back));
            assert_eq!(panel, Panel::Recording);
            assert!(!panel.key(&Key::Enter));
        }
    }
}
