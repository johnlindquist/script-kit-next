/// Assigned only by the host that received a template. Protocol request ids and template text are not identities.
#[derive(Clone, PartialEq, Eq)]
pub enum TemplateDefaultsOrigin {
    Unowned,
    Script { pid: u32, path: String },
    Scriptlet(String),
}
impl std::fmt::Debug for TemplateDefaultsOrigin {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unowned => f.write_str("Unowned"),
            Self::Scriptlet(_) => f.write_str("Scriptlet"),
            Self::Script { pid, .. } => f
                .debug_struct("Script")
                .field("pid", pid)
                .finish_non_exhaustive(),
        }
    }
}
impl TemplateDefaultsOrigin {
    pub fn resolve(
        self,
        active_pid: Option<u32>,
        active_path: Option<&str>,
    ) -> std::result::Result<Option<String>, &'static str> {
        match self {
            Self::Unowned => Ok(None),
            Self::Scriptlet(path) => Ok(Some(format!("scriptlet:{path}"))),
            Self::Script { pid, path }
                if !path.is_empty()
                    && Some(pid) == active_pid
                    && Some(path.as_str()) == active_path =>
            {
                Ok(Some(path))
            }
            Self::Script { .. } => Err("stale_template_owner"),
        }
    }
}

#[cfg(test)]
#[test]
fn an_unowned_template_never_inherits_private_values_and_retired_senders_are_rejected() {
    use TemplateDefaultsOrigin::{Script, Unowned};
    assert_eq!(Unowned.resolve(Some(7), Some("/kit/a.ts")), Ok(None));
    let source = || Script {
        pid: 7,
        path: "/kit/a.ts".into(),
    };
    assert_eq!(
        source().resolve(Some(7), Some("/kit/a.ts")),
        Ok(Some("/kit/a.ts".into()))
    );
    assert!(source().resolve(Some(8), Some("/kit/a.ts")).is_err());
    assert!(source().resolve(Some(7), Some("/kit/b.ts")).is_err());
}

/// Input definition for a template placeholder
#[derive(Clone, Debug)]
pub struct TemplateInput {
    /// Name of the placeholder (e.g., "name", "email")
    pub name: String,
    /// Human-readable label shown in form UI
    pub label: String,
    /// Placeholder text to show when empty
    pub placeholder: String,
    /// Group header for visual organization
    pub group: String,
    /// Whether this field must be provided
    pub required: bool,
}
