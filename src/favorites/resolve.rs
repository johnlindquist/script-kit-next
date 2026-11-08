//! Resolve persisted favorite identities without choosing the first matching title.

use crate::scripts::{Script, Scriptlet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
pub(crate) enum FavoriteTarget<'a> {
    Script(&'a Arc<Script>),
    Scriptlet(&'a Arc<Scriptlet>),
}

impl FavoriteTarget<'_> {
    pub(crate) fn name(&self) -> &str {
        match self {
            Self::Script(script) => &script.name,
            Self::Scriptlet(scriptlet) => &scriptlet.name,
        }
    }

    pub(crate) fn description(&self) -> Option<&str> {
        match self {
            Self::Script(script) => script.description.as_deref(),
            Self::Scriptlet(scriptlet) => scriptlet.description.as_deref(),
        }
    }

    pub(crate) fn icon(&self) -> Option<&str> {
        match self {
            Self::Script(script) => script.icon.as_deref(),
            Self::Scriptlet(scriptlet) => scriptlet.icon.as_deref(),
        }
    }

    pub(crate) fn source_path(&self) -> Option<PathBuf> {
        match self {
            Self::Script(script) => Some(script.path.clone()),
            Self::Scriptlet(scriptlet) => scriptlet
                .file_path
                .as_deref()
                .map(|path| PathBuf::from(path.split_once('#').map_or(path, |(path, _)| path))),
        }
    }

    pub(crate) fn command_id(&self) -> String {
        match self {
            Self::Script(script) => script.source_command_id(),
            Self::Scriptlet(scriptlet) => scriptlet.source_command_id(),
        }
    }
}

/// Current favorites store source paths (including a scriptlet's anchor).
/// Older title-only entries work only when one source owns that title. A
/// withdrawn path must never fall back to an unrelated source's display name.
pub(crate) fn resolve_favorite<'a>(
    id: &str,
    scripts: &'a [Arc<Script>],
    scriptlets: &'a [Arc<Scriptlet>],
) -> Option<FavoriteTarget<'a>> {
    if id.is_empty() {
        return None;
    }
    let mut exact = scripts
        .iter()
        .filter(|script| script.path.to_string_lossy() == id)
        .map(FavoriteTarget::Script)
        .chain(
            scriptlets
                .iter()
                .filter(|scriptlet| scriptlet.file_path.as_deref() == Some(id))
                .map(FavoriteTarget::Scriptlet),
        );
    if let Some(target) = exact.next() {
        return exact.next().is_none().then_some(target);
    }
    if id.contains(['/', '\\', '#']) {
        return None;
    }
    let mut legacy = scripts
        .iter()
        .filter(|script| script.name == id)
        .map(FavoriteTarget::Script)
        .chain(
            scriptlets
                .iter()
                .filter(|scriptlet| scriptlet.name == id)
                .map(FavoriteTarget::Scriptlet),
        );
    let target = legacy.next()?;
    legacy.next().is_none().then_some(target)
}

#[derive(Clone, Debug)]
pub(crate) struct FavoriteRow {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub icon: String,
    pub available: bool,
}

impl FavoriteRow {
    pub(crate) fn resolve(
        id: &str,
        scripts: &[Arc<Script>],
        scriptlets: &[Arc<Scriptlet>],
    ) -> Self {
        let target = resolve_favorite(id, scripts, scriptlets);
        Self {
            id: id.to_owned(),
            name: target.map_or_else(
                || {
                    Path::new(id)
                        .file_name()
                        .and_then(|name| name.to_str())
                        .filter(|name| !name.is_empty())
                        .unwrap_or("Unavailable favorite")
                        .to_owned()
                },
                |target| target.name().to_owned(),
            ),
            description: target.map_or_else(
                || Some("Source unavailable or ambiguous".to_owned()),
                |target| target.description().map(str::to_owned),
            ),
            icon: target
                .and_then(|target| target.icon().map(str::to_owned))
                .unwrap_or_else(|| "Star".to_owned()),
            available: target.is_some(),
        }
    }

    pub(crate) fn semantic_id(&self, index: usize) -> String {
        use sha2::{Digest, Sha256};
        // The usual title slug truncates the common parent path. Retain the
        // full source digest so two favorites at the same slot cannot alias.
        format!(
            "choice:{index}:favorite-{:x}",
            Sha256::digest(self.id.as_bytes())
        )
    }

    pub(crate) fn matches_filter(&self, filter: &str) -> bool {
        let filter = filter.to_lowercase();
        self.name.to_lowercase().contains(&filter)
            || self
                .description
                .as_deref()
                .unwrap_or_default()
                .to_lowercase()
                .contains(&filter)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script(name: &str, path: &str) -> Arc<Script> {
        Arc::new(Script {
            name: name.into(),
            path: path.into(),
            plugin_id: "main".into(),
            ..Default::default()
        })
    }

    fn scriptlet(name: &str, source: &str) -> Arc<Scriptlet> {
        Arc::new(Scriptlet {
            name: name.into(),
            description: None,
            code: String::new(),
            tool: "ts".into(),
            shortcut: None,
            keyword: None,
            group: None,
            plugin_id: "main".into(),
            plugin_title: None,
            file_path: Some(source.into()),
            command: None,
            alias: None,
            icon: None,
        })
    }

    #[test]
    fn saved_paths_disambiguate_identical_titles_and_survive_metadata_renames() {
        let scripts = vec![
            script("Release", "/fixture/a.ts"),
            script("Release", "/fixture/b.ts"),
        ];
        for (id, expected) in [
            ("/fixture/a.ts", &scripts[0]),
            ("/fixture/b.ts", &scripts[1]),
        ] {
            let target = resolve_favorite(id, &scripts, &[]).unwrap();
            assert_eq!(target.command_id(), expected.source_command_id());
            assert_eq!(target.source_path(), Some(expected.path.clone()));
        }
        assert!(resolve_favorite("Release", &scripts, &[]).is_none());
        let mut renamed = (*scripts[0]).clone();
        renamed.name = "New release title".into();
        let renamed = vec![Arc::new(renamed)];
        assert_eq!(
            resolve_favorite("/fixture/a.ts", &renamed, &[])
                .unwrap()
                .command_id(),
            scripts[0].source_command_id()
        );
    }

    #[test]
    fn legacy_title_requires_one_owner_across_scripts_and_scriptlets() {
        let scripts = vec![script("Release", "/fixture/a.ts")];
        assert!(resolve_favorite("Release", &scripts, &[]).is_some());
        let snippets = vec![scriptlet("Release", "/fixture/commands.md#release")];
        assert!(resolve_favorite("Release", &scripts, &snippets).is_none());
        assert!(resolve_favorite("Release", &[], &snippets).is_some());
    }

    #[test]
    fn missing_source_cannot_be_reclaimed_by_a_matching_display_name() {
        let scripts = vec![script("/fixture/withdrawn.ts", "/fixture/new.ts")];
        assert!(resolve_favorite("/fixture/withdrawn.ts", &scripts, &[]).is_none());
        assert!(!FavoriteRow::resolve("/fixture/withdrawn.ts", &scripts, &[]).available);
    }

    #[test]
    fn snippet_anchor_selects_the_exact_snippet_but_edit_opens_its_source_file() {
        let snippets = vec![
            scriptlet("Release", "/fixture/commands.md#one"),
            scriptlet("Release", "/fixture/commands.md#two"),
        ];
        let target = resolve_favorite("/fixture/commands.md#two", &[], &snippets).unwrap();
        assert_eq!(target.command_id(), snippets[1].source_command_id());
        assert_ne!(target.command_id(), snippets[0].source_command_id());
        assert_eq!(target.source_path(), Some("/fixture/commands.md".into()));
        assert!(resolve_favorite("/fixture/commands.md", &[], &snippets).is_none());
    }

    #[test]
    fn duplicate_source_is_refused_instead_of_selecting_first() {
        let a = script("Release", "/fixture/a.ts");
        assert!(resolve_favorite("/fixture/a.ts", &[a.clone(), a], &[]).is_none());
        assert!(resolve_favorite(
            "/fixture/a.ts",
            &[script("A", "/fixture/a.ts")],
            &[scriptlet("B", "/fixture/a.ts")]
        )
        .is_none());
    }

    #[test]
    fn row_identity_distinguishes_sources_with_the_same_prefix_and_title() {
        let scripts = vec![
            script("Release", "/fixture/favorites/a.ts"),
            script("Release", "/fixture/favorites/b.ts"),
        ];
        let a = FavoriteRow::resolve("/fixture/favorites/a.ts", &scripts, &[]);
        let b = FavoriteRow::resolve("/fixture/favorites/b.ts", &scripts, &[]);
        assert_ne!(a.semantic_id(0), b.semantic_id(0));
        assert!(!a.semantic_id(0).contains("/fixture"));
        assert!(a.semantic_id(0).starts_with("choice:0:"));
    }

    #[test]
    fn display_and_filter_use_metadata_without_disclosing_parent_paths() {
        let mut a = (*script("Release Preview", "/fixture/private/run.ts")).clone();
        a.description = Some("Prepare deployment".into());
        let row = FavoriteRow::resolve("/fixture/private/run.ts", &[Arc::new(a)], &[]);
        assert_eq!(row.name, "Release Preview");
        assert!(row.matches_filter("release"));
        assert!(row.matches_filter("deployment"));
        assert!(!row.matches_filter("private"));
        let missing = FavoriteRow::resolve("/fixture/private/missing.ts", &[], &[]);
        assert_eq!(missing.name, "missing.ts");
        assert!(!missing.available);
    }
}
