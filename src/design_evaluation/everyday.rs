//! File-based everyday controls. All paths are fixed under the evaluator's disposable kit.
//! No global key tap, keyboard injection, system pasteboard, script dispatch or desktop window.
use crate::ScriptListApp;
use anyhow::{ensure, Context, Result};
use gpui::Context as GpuiContext;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

fn kit() -> Result<PathBuf> {
    let owner = crate::runtime_policy::owned_evaluation().context("owned_policy_required")?;
    let kit = owner.root().join("home/.scriptkit");
    ensure!(
        crate::setup::get_kit_path() == kit,
        "unexpected_evaluator_workspace"
    );
    owner.require_owned_path(&kit)?;
    for name in ["plugin.json", "package.json"] {
        regular_owned_file(&kit.join("plugins/main").join(name))?;
    }
    Ok(kit)
}

fn regular_owned_file(path: &Path) -> Result<bool> {
    crate::runtime_policy::owned_evaluation()
        .context("owned_policy_required")?
        .require_owned_path(path)?;
    match std::fs::symlink_metadata(path) {
        Ok(m) => {
            ensure!(m.is_file() && m.len() <= 32768, "unexpected_workspace_file");
            Ok(true)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

/// The regular app uses a system-wide discovery service, which the owned launcher must never
/// enable. Read the one approved fixture directory with the production reader, then publish
/// it through the same catalogue update as a file watcher. Never run a file.
pub(super) fn reload_owned_scripts(
    app: &mut ScriptListApp,
    cx: &mut GpuiContext<ScriptListApp>,
) -> Result<()> {
    ensure!(
        app.main_services.owned_sources().is_some(),
        "owned_sources_required"
    );
    let kit = kit()?;
    let dir = kit.join("plugins/main/scripts");
    let file = dir.join("everyday-menu-sample.ts");
    let mut loaded = Vec::new();
    if regular_owned_file(&file)? {
        for child in std::fs::read_dir(&dir)? {
            let child = child?;
            ensure!(
                child.path() == file && child.file_type()?.is_file(),
                "unexpected_script_in_rehearsal_folder"
            );
        }
        loaded = crate::scripts::read_scripts_from_dir(&dir, &kit)?;
    }
    app.commit_main_menu_results_refresh("scripts", None, cx, move |app, cx| {
        let mut scripts = app.scripts.clone();
        scripts.retain(|old| old.path != file);
        scripts.extend(loaded);
        app.apply_loaded_scripts_and_scriptlets(
            scripts,
            crate::scripts::ScriptletCatalogue::from_scriptlets(app.scriptlets.clone()),
            cx,
        );
        true
    });
    Ok(())
}

/// Report what the real saved-file parser, rolling suffix matcher and snippet planner decide.
/// Synthetic fragments belong to this request only. This does not simulate successful paste.
pub(super) fn check_snippet(fragments: Vec<String>) -> Result<Value> {
    ensure!(
        (1..=8).contains(&fragments.len()),
        "invalid_snippet_rehearsal"
    );
    for text in &fragments {
        ensure!(
            matches!(text.as_str(), "<backspace>" | "<move>")
                || (!text.is_empty()
                    && text.chars().count() <= 64
                    && text
                        .chars()
                        .all(|c| c.is_alphanumeric() || " ;:.,!?_'-".contains(c))),
            "invalid_snippet_rehearsal_text"
        );
    }
    let parent = kit()?.join("plugins/main/scriptlets");
    let mut matcher = crate::keyword_matcher::KeywordMatcher::new();
    let mut by_trigger = HashMap::new();
    let mut loaded = 0;
    for filename in ["snippets", "clipboard-snippets"] {
        let path = parent.join(format!("{filename}.md"));
        if !regular_owned_file(&path)? {
            continue;
        }
        regular_owned_file(&parent.join(format!("{filename}.actions.md")))?;
        let catalogue = crate::scripts::read_scriptlets_from_file(&path)?;
        ensure!(catalogue.len() <= 32, "too_many_rehearsal_snippets");
        for item in catalogue.into_scriptlets() {
            if item.tool != "paste" {
                continue;
            }
            loaded += 1;
            if let Some(keyword) = item.keyword.clone().filter(|k| !k.is_empty()) {
                ensure!(
                    keyword.chars().count() <= 64
                        && item.code.len() <= 2048
                        && item.name.len() <= 128,
                    "oversize_rehearsal_snippet"
                );
                matcher.register_trigger(&keyword, PathBuf::from("saved-snippet"));
                by_trigger.insert(keyword, item);
            }
        }
    }
    let context = crate::template_variables::VariableContext::new().with_builtins(false);
    let mut matches = Vec::new();
    for fragment in fragments {
        match fragment.as_str() {
            "<backspace>" => matcher.backspace(),
            "<move>" => matcher.clear_buffer(),
            text => {
                for c in text.chars() {
                    let Some(found) = matcher.process_keystroke(c) else {
                        continue;
                    };
                    let item = by_trigger
                        .get(&found.trigger)
                        .context("unbound_snippet_match")?;
                    let plan =
                        crate::snippet::analysis::build_hybrid_snippet_plan(&item.code, &context);
                    matches.push(json!({"name":item.name,"keyword":found.trigger,"removeCharacters":found.chars_to_delete,"plannedText":plan.resolved_content,"interactive":plan.needs_interaction()}));
                    ensure!(matches.len() <= 16, "too_many_rehearsal_matches");
                    matcher.clear_buffer();
                }
            }
        }
    }
    Ok(
        json!({"kind":"savedFileKeywordRehearsal","pasteSnippets":loaded,"activeKeywords":by_trigger.len(),"matches":matches,"systemClipboard":false,"nativeEvents":false,"externalInsert":false,"builtinVariables":false}),
    )
}
