//! What clipboard history knows about a clipping besides its contents: a label the user gave
//! it and the app it was copied from. Kept beside `history` so the entry's own wording is
//! never rewritten. Recording can also be paused without touching existing entries.
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context as _, Result};
use rusqlite::params;

use super::database::get_connection;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClipboardEntryExtras {
    pub label: Option<String>,
    pub source_app_name: Option<String>,
    pub source_app_bundle_id: Option<String>,
}

fn ensure_table(conn: &rusqlite::Connection) -> Result<()> {
    conn.execute(
        "CREATE TABLE IF NOT EXISTS history_extras (
            id TEXT PRIMARY KEY,
            label TEXT,
            source_app_name TEXT,
            source_app_bundle_id TEXT
        )",
        [],
    )
    .context("Failed to create history_extras table")?;
    Ok(())
}

pub fn entry_extras(id: &str) -> ClipboardEntryExtras {
    let Ok(conn) = get_connection() else {
        return Default::default();
    };
    let Ok(conn) = conn.lock() else {
        return Default::default();
    };
    if ensure_table(&conn).is_err() {
        return Default::default();
    }
    conn.query_row(
        "SELECT label, source_app_name, source_app_bundle_id FROM history_extras WHERE id = ?",
        params![id],
        |row| {
            Ok(ClipboardEntryExtras {
                label: row.get(0)?,
                source_app_name: row.get(1)?,
                source_app_bundle_id: row.get(2)?,
            })
        },
    )
    .unwrap_or_default()
}

/// Labels for every labelled entry, for drawing list rows.
pub fn all_labels() -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    let Ok(conn) = get_connection() else {
        return out;
    };
    let Ok(conn) = conn.lock() else {
        return out;
    };
    if ensure_table(&conn).is_err() {
        return out;
    }
    if let Ok(mut stmt) =
        conn.prepare("SELECT id, label FROM history_extras WHERE label IS NOT NULL AND label != ''")
    {
        if let Ok(rows) = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        }) {
            out.extend(rows.flatten());
        }
    }
    out
}

/// Names the clipping without changing its text. An empty label removes it.
pub fn set_entry_label(id: &str, label: &str) -> Result<()> {
    let conn = get_connection()?;
    let conn = conn
        .lock()
        .map_err(|_| anyhow::anyhow!("clipboard database is busy"))?;
    ensure_table(&conn)?;
    let exists: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM history WHERE id = ?",
            params![id],
            |r| r.get(0),
        )
        .context("Failed to look up the clipping")?;
    anyhow::ensure!(exists > 0, "the clipping is no longer in history");
    let label = label.trim();
    conn.execute(
        "INSERT INTO history_extras (id, label) VALUES (?1, ?2)
         ON CONFLICT(id) DO UPDATE SET label = excluded.label",
        params![id, (!label.is_empty()).then_some(label)],
    )
    .context("Failed to save the label")?;
    Ok(())
}

/// Records the app the clipping came from.
pub fn set_entry_source(id: &str, name: Option<&str>, bundle_id: Option<&str>) -> Result<()> {
    if name.is_none() && bundle_id.is_none() {
        return Ok(());
    }
    let conn = get_connection()?;
    let conn = conn
        .lock()
        .map_err(|_| anyhow::anyhow!("clipboard database is busy"))?;
    ensure_table(&conn)?;
    conn.execute(
        "INSERT INTO history_extras (id, source_app_name, source_app_bundle_id) VALUES (?1, ?2, ?3)
         ON CONFLICT(id) DO UPDATE SET source_app_name = excluded.source_app_name,
             source_app_bundle_id = excluded.source_app_bundle_id",
        params![id, name, bundle_id],
    )
    .context("Failed to record where the clipping came from")?;
    Ok(())
}

/// Joins the given clippings into a new one, oldest first, each kept word for word.
pub fn combine_entries(ids: &[String]) -> Result<String> {
    anyhow::ensure!(ids.len() >= 2, "choose at least two clippings to combine");
    let mut parts = Vec::with_capacity(ids.len());
    for id in ids {
        let text = super::database::get_entry_content(id)
            .with_context(|| "a clipping to combine is no longer in history".to_string())?;
        parts.push(text);
    }
    let combined = parts.join("\n");
    super::database::add_entry(&combined, super::types::ContentType::Text)
}

static PAUSED: AtomicBool = AtomicBool::new(false);
static PAUSE_LOADED: AtomicBool = AtomicBool::new(false);

fn pause_marker() -> std::path::PathBuf {
    crate::setup::get_kit_path().join("db/clipboard-recording-paused")
}

/// Whether new copies are being kept out of history.
pub fn recording_paused() -> bool {
    if !PAUSE_LOADED.swap(true, Ordering::SeqCst) {
        PAUSED.store(pause_marker().exists(), Ordering::SeqCst);
    }
    PAUSED.load(Ordering::SeqCst)
}

/// Stops (or resumes) adding new copies to history. Existing entries are untouched.
pub fn set_recording_paused(paused: bool) -> Result<()> {
    let marker = pause_marker();
    if let Some(policy) = crate::runtime_policy::owned_evaluation() {
        policy.require_owned_path(&marker)?;
    }
    if paused {
        if let Some(dir) = marker.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&marker, b"paused\n")?;
    } else if marker.exists() {
        std::fs::remove_file(&marker)?;
    }
    PAUSE_LOADED.store(true, Ordering::SeqCst);
    PAUSED.store(paused, Ordering::SeqCst);
    Ok(())
}
