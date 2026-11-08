// Notebook edits use the same SQLite write reservation, canonical Markdown writer and indexer as the editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NotebookStamp {
    pub id: NoteId,
    pub token: String,
}
#[derive(Debug, Clone)]
pub(crate) struct EarlierEdition {
    pub sequence: i64,
    pub saved_at: String,
    pub title: String,
    pub content: String,
}
#[derive(Debug, Clone)]
pub(crate) struct EditionComparison {
    pub current: Note,
    pub stamp: NotebookStamp,
    pub earlier: Vec<EarlierEdition>,
}
#[derive(Debug, Clone)]
pub(crate) struct NotebookUndo {
    pub stamp: NotebookStamp,
    before: Note,
}

fn snapshot_stamp(note: &Note) -> NotebookStamp {
    use sha2::{Digest, Sha256};
    let mut digest = Sha256::new();
    digest.update(note.id.as_str().as_bytes());
    digest.update(note.updated_at.to_rfc3339().as_bytes());
    digest.update((note.title.len() as u64).to_be_bytes());
    digest.update(note.title.as_bytes());
    digest.update(note.content.as_bytes());
    NotebookStamp {
        id: note.id,
        token: format!("{:x}", digest.finalize()),
    }
}

fn verify_notebook_source(conn: &Connection, note: &Note) -> Result<()> {
    anyhow::ensure!(note.deleted_at.is_none(), "note is in Trash");
    let (slug, expected): (String, String) = conn.query_row(
        "SELECT file_slug,content_hash FROM notes WHERE id=?1",
        params![note.id.as_str()],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let substrate = notes_substrate()?;
    let dir = substrate.paths().notes_dir();
    let path = substrate.paths().note_file(&slug);
    anyhow::ensure!(
        is_listed_note_path(&dir, &path) && substrate.paths().contains(&path),
        "invalid canonical note path"
    );
    let mut actual = dir.clone();
    for part in path.strip_prefix(&dir)?.components() {
        actual.push(part.as_os_str());
        anyhow::ensure!(
            !fs::symlink_metadata(&actual)?.file_type().is_symlink(),
            "canonical note traverses a link"
        );
    }
    if let Some(policy) = crate::runtime_policy::owned_evaluation() {
        policy.require_owned_path(&path)?;
    }
    let bytes = brain_io::read_private_document(&path)?;
    anyhow::ensure!(
        content_hash(&bytes) == expected,
        "canonical note changed; reopen it first"
    );
    Ok(())
}
pub(crate) fn notebook_stamp(id: NoteId) -> Result<NotebookStamp> {
    let db = get_db()?;
    let conn = db.lock().map_err(db_lock_err)?;
    let note = get_note_with_conn(&conn, id)?.context("note no longer exists")?;
    verify_notebook_source(&conn, &note)?;
    Ok(snapshot_stamp(&note))
}
pub(crate) fn notebook_targets(source: NoteId) -> Result<Vec<(NoteId, String)>> {
    let db = get_db()?;
    let conn = db.lock().map_err(db_lock_err)?;
    let mut q=conn.prepare("SELECT id,title FROM notes WHERE deleted_at IS NULL AND id!=?1 ORDER BY title COLLATE NOCASE,id")?;
    let ids = q
        .query_map(params![source.as_str()], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    ids.into_iter()
        .map(|(id, title)| {
            Ok((
                NoteId::parse(&id).context("invalid stored note identity")?,
                title,
            ))
        })
        .collect()
}

// Keep at most twenty prior saves and four MiB for one note. Merely viewing, indexing, pinning,
// opening or saving identical text never invents a previous edition. This runs inside the save transaction.
fn archive_prior_notebook_edition(tx: &Connection, next: &Note) -> Result<()> {
    const BUDGET: i64 = 4 * 1024 * 1024;
    if next.deleted_at.is_some() {
        return Ok(());
    }
    let added=tx.execute("INSERT INTO note_editions(note_id,title,content,saved_at) SELECT id,title,content,updated_at FROM notes WHERE id=?1 AND deleted_at IS NULL AND (title<>?2 OR content<>?3) AND length(CAST(title AS BLOB))+length(CAST(content AS BLOB))<=?4",params![next.id.as_str(),next.title,next.content,BUDGET])?;
    if added > 0 {
        tx.execute("DELETE FROM note_editions WHERE note_id=?1 AND sequence IN (SELECT sequence FROM (SELECT sequence, row_number() OVER (ORDER BY sequence DESC) AS n, sum(length(CAST(content AS BLOB))+length(CAST(title AS BLOB))) OVER (ORDER BY sequence DESC) AS bytes FROM note_editions WHERE note_id=?1) WHERE n>20 OR bytes>?2)",params![next.id.as_str(),BUDGET])?;
    }
    Ok(())
}
pub(crate) fn compare_notebook_editions(id: NoteId) -> Result<EditionComparison> {
    let db = get_db()?;
    let conn = db.lock().map_err(db_lock_err)?;
    let tx = conn.unchecked_transaction()?;
    let current = get_note_with_conn(&tx, id)?.context("note no longer exists")?;
    verify_notebook_source(&tx, &current)?;
    let mut q=tx.prepare("SELECT sequence,saved_at,title,content FROM note_editions WHERE note_id=?1 ORDER BY sequence DESC")?;
    let earlier = q
        .query_map(params![id.as_str()], |r| {
            Ok(EarlierEdition {
                sequence: r.get(0)?,
                saved_at: r.get(1)?,
                title: r.get(2)?,
                content: r.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(EditionComparison {
        stamp: snapshot_stamp(&current),
        current,
        earlier,
    })
}
fn edit_stamped_notebook_note(
    stamp: &NotebookStamp,
    edit: impl FnOnce(&Connection, &mut Note) -> Result<()>,
) -> Result<Option<NotebookUndo>> {
    let substrate = notes_substrate()?;
    let db = get_db()?;
    let mut conn = db.lock().map_err(db_lock_err)?;
    let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let mut note = get_note_with_conn(&tx, stamp.id)?.context("note no longer exists")?;
    anyhow::ensure!(
        snapshot_stamp(&note).token == stamp.token,
        "note changed since selection"
    );
    verify_notebook_source(&tx, &note)?;
    let before = note.clone();
    edit(&tx, &mut note)?;
    if note.content == before.content && note.title == before.title {
        return Ok(None);
    }
    note.updated_at = Utc::now();
    let committed = snapshot_stamp(&note);
    save_note_with_title_policy(&substrate, tx, &note, true)?;
    // Bind Undo to our write, never a later revision observed after the transaction committed.
    Ok(Some(NotebookUndo {
        stamp: committed,
        before,
    }))
}
pub(crate) fn add_notebook_topic(
    stamp: &NotebookStamp,
    topic: &str,
) -> Result<Option<NotebookUndo>> {
    let topic = topic.trim().trim_start_matches('#');
    anyhow::ensure!(
        !topic.is_empty()
            && topic.chars().count() <= 64
            && topic
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '/' | ' ')),
        "use a topic of at most 64 letters, digits, spaces, dashes, underscores or slashes"
    );
    let normalized = super::metadata::normalize_tag(topic).context("invalid topic")?;
    anyhow::ensure!(
        normalized != "instructions",
        "instructions is reserved for standing agent instructions"
    );
    edit_stamped_notebook_note(stamp, |_, n| {
        if !super::metadata::parse_note_metadata(&n.title, &n.content)
            .tags
            .iter()
            .any(|tag| tag.normalized == normalized)
        {
            n.content = super::metadata::merge_frontmatter(
                &n.content,
                super::metadata::MetadataFrontmatterPatch {
                    tags: vec![topic.to_owned()],
                    ..Default::default()
                },
            );
        }
        Ok(())
    })
}
pub(crate) fn add_related_note(
    stamp: &NotebookStamp,
    other: NoteId,
    expected_title_key: &str,
) -> Result<Option<NotebookUndo>> {
    anyhow::ensure!(stamp.id != other, "cannot relate a note to itself");
    edit_stamped_notebook_note(stamp, |conn, n| {
        let target = get_note_with_conn(conn, other)?.context("target note no longer exists")?;
        verify_notebook_source(conn, &target)?;
        anyhow::ensure!(
            content_hash(&target.title) == expected_title_key,
            "target title changed"
        );
        let dest = format!("scriptkit://notes/{}", other.as_str());
        let exists=pulldown_cmark::Parser::new(&n.content).any(|e|matches!(e,pulldown_cmark::Event::Start(pulldown_cmark::Tag::Link{dest_url,..}) if dest_url.as_ref()==dest));
        if !exists {
            let label = target
                .title
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .replace('\\', "\\\\")
                .replace('[', "\\[")
                .replace(']', "\\]");
            n.content = format!(
                "{}\n\nRelated: [{}]({dest})\n",
                n.content.trim_end_matches(['\n', '\r']),
                label
            );
        }
        Ok(())
    })
}
pub(crate) fn notebook_title_key(s: &str) -> String {
    content_hash(s)
}

#[cfg(test)]
#[test]
fn notebook_editions_track_changes_not_visits_bound_retention_and_cascade_on_deletion() {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA foreign_keys=ON;").unwrap();
    ensure_notes_schema(&conn).unwrap();
    let id = NoteId::new();
    let now = Utc::now();
    let mut note = Note {
        id,
        title: "Scenes".into(),
        content: "First draft".into(),
        created_at: now,
        updated_at: now,
        deleted_at: None,
        is_pinned: false,
        sort_order: 0,
    };
    let seed = |n: &Note| {
        conn.execute(
            "INSERT INTO notes(id,title,content,created_at,updated_at) VALUES(?1,?2,?3,?4,?4)",
            params![n.id.as_str(), n.title, n.content, now.to_rfc3339()],
        )
        .unwrap()
    };
    seed(&note);
    let count = || {
        conn.query_row("SELECT COUNT(*) FROM note_editions", [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap()
    };
    archive_prior_notebook_edition(&conn, &note).unwrap();
    assert_eq!(count(), 0);
    for i in 0..25 {
        note.content = format!("Saved revision {i}");
        archive_prior_notebook_edition(&conn, &note).unwrap();
        conn.execute(
            "UPDATE notes SET content=?1 WHERE id=?2",
            params![note.content, id.as_str()],
        )
        .unwrap();
    }
    assert_eq!(count(), 20);
    clear_index_tables(&conn).unwrap();
    assert_eq!(count(), 0);
    seed(&note);
    restore_note_cart_items_after_rebuild(&conn).unwrap();
    assert_eq!(count(), 20);
    conn.execute("DELETE FROM notes WHERE id=?1", params![id.as_str()])
        .unwrap();
    assert_eq!(count(), 0);
}
pub(crate) fn restore_notebook_edition(
    stamp: &NotebookStamp,
    sequence: i64,
) -> Result<Option<NotebookUndo>> {
    edit_stamped_notebook_note(stamp, |conn, n| {
        let (title, body): (String, String) = conn.query_row(
            "SELECT title,content FROM note_editions WHERE note_id=?1 AND sequence=?2",
            params![n.id.as_str(), sequence],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        n.title = title;
        n.content = body;
        Ok(())
    })
}
pub(crate) fn undo_notebook_edit(undo: NotebookUndo) -> Result<()> {
    edit_stamped_notebook_note(&undo.stamp, |_, n| {
        n.title = undo.before.title;
        n.content = undo.before.content;
        Ok(())
    })
    .map(|_| ())
}
