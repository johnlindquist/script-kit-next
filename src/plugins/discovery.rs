use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use tracing::info;

use super::manifest::read_plugin_manifest;
use super::types::{PluginIndex, PluginRoot};

/// Return the container directory for all plugins: `<kit_path>/plugins/`.
pub fn plugins_container_dir() -> PathBuf {
    crate::setup::plugins_path()
}

/// Return the scripts directory for a given plugin.
pub fn plugin_scripts_dir(plugin_id: &str) -> PathBuf {
    plugins_container_dir().join(plugin_id).join("scripts")
}

/// Return the scriptlets directory for a given plugin.
pub fn plugin_scriptlets_dir(plugin_id: &str) -> PathBuf {
    plugins_container_dir().join(plugin_id).join("scriptlets")
}

/// Return the skills directory for a given plugin.
pub fn plugin_skills_dir(plugin_id: &str) -> PathBuf {
    plugins_container_dir().join(plugin_id).join("skills")
}

/// Return the agents directory for a given plugin.
pub fn plugin_agents_dir(plugin_id: &str) -> PathBuf {
    plugins_container_dir().join(plugin_id).join("agents")
}

/// Discover all plugins under a given container directory.
///
/// Each child directory is treated as a plugin root. Results are sorted by
/// plugin id for deterministic ordering.
pub fn discover_plugins_in(container: &Path) -> Result<PluginIndex> {
    let mut plugins = Vec::new();

    if !container.try_exists().with_context(|| {
        format!(
            "Failed to inspect plugin container: {}",
            container.display()
        )
    })? {
        return Ok(PluginIndex { plugins });
    }

    let entries = fs::read_dir(container)
        .with_context(|| format!("Failed to read plugin container: {}", container.display()))?;
    let disabled = paused_plugins_in(container);

    for entry in entries {
        let entry = entry.with_context(|| {
            format!(
                "Failed to enumerate plugin container: {}",
                container.display()
            )
        })?;
        let path = entry.path();
        if !fs::metadata(&path)
            .with_context(|| format!("Failed to inspect plugin root: {}", path.display()))?
            .is_dir()
        {
            continue;
        }

        let manifest = read_plugin_manifest(&path)?;
        // A paused kit stays installed but contributes nothing until resumed.
        if disabled.contains(&manifest.id) {
            info!(plugin_id = %manifest.id, "plugin_paused_skipped");
            continue;
        }
        let plugin = PluginRoot {
            id: manifest.id.clone(),
            root: path.clone(),
            manifest,
        };

        info!(
            plugin_id = %plugin.id,
            root = %plugin.root.display(),
            "plugin_discovered"
        );

        plugins.push(plugin);
    }

    plugins.sort_by(|a, b| a.id.cmp(&b.id));

    Ok(PluginIndex { plugins })
}

/// Discover all plugins under the default container (`<kit_path>/plugins/`).
pub fn discover_plugins() -> Result<PluginIndex> {
    discover_plugins_in(&plugins_container_dir())
}

fn paused_list_path(container: &Path) -> PathBuf {
    container.join(".paused.json")
}

/// Kits that are installed but paused (their scripts and snippets are not loaded).
pub fn paused_plugins_in(container: &Path) -> Vec<String> {
    fs::read_to_string(paused_list_path(container))
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
        .unwrap_or_default()
}

pub fn paused_plugins() -> Vec<String> {
    paused_plugins_in(&plugins_container_dir())
}

/// Pauses or resumes a kit without removing it. Returns whether it is now paused.
pub fn set_plugin_paused(plugin_id: &str, paused: bool) -> Result<bool> {
    let container = plugins_container_dir();
    let path = paused_list_path(&container);
    if let Some(policy) = crate::runtime_policy::owned_evaluation() {
        policy.require_owned_path(&path)?;
    }
    let mut list = paused_plugins_in(&container);
    list.retain(|id| id != plugin_id);
    if paused {
        list.push(plugin_id.to_string());
    }
    fs::create_dir_all(&container)?;
    fs::write(&path, serde_json::to_vec_pretty(&list)?)?;
    Ok(paused)
}
