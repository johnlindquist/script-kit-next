// Operations bound to the current day/fragment and its actual selection, not a launcher row.
impl DayPageView {
    fn work_prefix(&self, cx: &App) -> String {
        format!(
            "day_page:work:{}:{}:{}:",
            self.instance_id,
            self.document_revision,
            self.notes_editor.read(cx).semantic_revision(cx)
        )
    }

    fn fragment_link(&self, cx: &App) -> Option<String> {
        use script_kit_gpui::day_page::{
            fragment_heading_range, fragment_markdown_link, resolve_fragment_path, DayPageBinding,
        };
        let DayPageBinding::Fragment {
            fragment_path,
            return_day_path,
            ..
        } = self.session.binding()
        else {
            return None;
        };
        let file = fragment_path.file_name()?.to_str()?;
        let link = format!("../fragments/{file}");
        if resolve_fragment_path(return_day_path, &link).as_deref() != Some(fragment_path.as_path())
        {
            return None;
        }
        let text = self.notes_editor.read(cx).content(cx);
        let title = fragment_heading_range(&text)
            .and_then(|r| text.get(r))
            .or_else(|| fragment_path.file_stem()?.to_str())?;
        Some(fragment_markdown_link(title, &link))
    }

    fn bound_document_actions(&self, cx: &App) -> Vec<crate::actions::Action> {
        use crate::actions::{Action, ActionCategory};
        use script_kit_gpui::day_page::{
            fragment_character_count, fragment_heading_range, DayPageBinding,
        };
        let mut rows = Vec::new();
        let prefix = self.work_prefix(cx);
        let fragment = self.session.is_viewing_fragment();
        let mut add = |verb: &str, title: &str, desc: &str| {
            rows.push(
                Action::new(
                    format!("{prefix}{verb}"),
                    title,
                    Some(desc.to_owned()),
                    ActionCategory::ScriptContext,
                )
                .with_section(if fragment { "Fragment" } else { "Today" }),
            )
        };
        match self.session.binding() {
            DayPageBinding::Fragment { .. } => {
                let editor = self.notes_editor.read(cx);
                let text = editor.content(cx);
                let selection = editor.selection(cx);
                let count = fragment_character_count(&text, selection.clone());
                let subject = if selection.is_empty() {
                    "fragment"
                } else {
                    "selection"
                };
                add("count",&format!("Count characters in {subject}"),&format!("{count} characters, counting each visible character once, including whitespace"));
                if self.fragment_link(cx).is_some() {
                    add(
                        "copy-link",
                        "Copy link to this fragment",
                        "Copy a Markdown link to this fragment for use in this notebook",
                    );
                }
                if self.fragment_locked {
                    add(
                        "unlock",
                        "Unlock fragment editing",
                        "Resume editing this fragment in Script Kit",
                    );
                } else {
                    add("lock","Lock fragment for reading","Save changes and prevent editing this fragment in Script Kit until you unlock it");
                    if fragment_heading_range(&text).is_some() {
                        add("rename","Rename fragment","Select its heading. The original reference adopts the new heading when you go back");
                    }
                    add("fold","Fold fragment into parent day","Replace its reference with the saved fragment body; keep the separate file intact");
                }
            }
            DayPageBinding::Day => {
                let editor = self.notes_editor.read(cx);
                let selection = editor.selection(cx);
                let text = editor.content(cx);
                if !self.read_mode
                    && !selection.is_empty()
                    && text.get(selection.clone()).is_some_and(|s| !s.trim().is_empty())
                {
                    let picked = text.get(selection).unwrap_or_default();
                    let first = picked.lines().find(|l| !l.trim().is_empty()).unwrap_or_default().trim();
                    let short: String = first.chars().take(40).collect();
                    add(
                        "fragment-selection",
                        &format!("Make a Fragment from “{short}”"),
                        "Move just the selected passage into its own fragment, linked from where it was; the rest of the page stays",
                    );
                }
                if self.writing_only {
                    add(
                        "notebook",
                        "Show notebook controls",
                        "Leave writing-only mode without losing your text or selection",
                    );
                } else {
                    add("writing","Focus on writing","Hide the shelf and notebook accessories while you write. Esc restores them");
                }
            }
            _ => {}
        }
        rows
    }

    fn run_bound_document_action(
        &mut self,
        id: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<String> {
        use script_kit_gpui::day_page::{
            fragment_character_count, fragment_heading_range, DayPageBinding,
        };
        let prefix = self.work_prefix(cx);
        let verb = id
            .strip_prefix(&prefix)
            .ok_or_else(|| anyhow::anyhow!("document or selection changed"))?;
        if self.kit_resource_preview.is_some() {
            anyhow::bail!("a resource preview is open");
        }
        match verb {
            "fragment-selection" if matches!(self.session.binding(), DayPageBinding::Day) => {
                self.fragment_from_selection(w, cx)
            }
            "writing" | "notebook" if matches!(self.session.binding(), DayPageBinding::Day) => {
                self.writing_only = verb == "writing";
                self.focus_editor_preserving_state(w, cx);
                self.sync_footer(w, cx);
                cx.notify();
                Ok(if self.writing_only {
                    "Writing only · Esc for notebook"
                } else {
                    "Notebook controls restored"
                }
                .into())
            }
            "count" if self.session.is_viewing_fragment() => {
                let editor = self.notes_editor.read(cx);
                let r = editor.selection(cx);
                let n = fragment_character_count(&editor.content(cx), r.clone());
                Ok(format!(
                    "{n} {} in this {}",
                    if n == 1 { "character" } else { "characters" },
                    if r.is_empty() {
                        "fragment"
                    } else {
                        "selection"
                    }
                ))
            }
            "copy-link" => {
                let link = self
                    .fragment_link(cx)
                    .ok_or_else(|| anyhow::anyhow!("no fragment link available"))?;
                let r = crate::platform::copy_text(&link).map_err(anyhow::Error::msg)?;
                Ok(r.feedback("Copied link to this fragment".into()))
            }
            "lock" | "unlock" if self.session.is_viewing_fragment() => {
                let lock = verb == "lock";
                if lock && !self.save(w, cx) {
                    anyhow::bail!("could not save before locking");
                }
                self.session.set_fragment_edit_lock(lock)?;
                self.fragment_locked = lock;
                self.read_mode = lock;
                self.editor_state
                    .update(cx, |s, cx| s.set_readonly(lock, cx));
                self.focus_editor_preserving_state(w, cx);
                self.sync_footer(w, cx);
                cx.notify();
                Ok(if lock {
                    "Fragment locked for reading"
                } else {
                    "Fragment editing unlocked"
                }
                .into())
            }
            "rename" if self.session.is_viewing_fragment() && !self.fragment_locked => {
                let text = self.notes_editor.read(cx).content(cx);
                let r = fragment_heading_range(&text)
                    .ok_or_else(|| anyhow::anyhow!("fragment heading not found"))?;
                self.read_mode = false;
                self.editor_state
                    .update(cx, |s, cx| s.set_selection_focused(r.start, r.end, w, cx));
                cx.notify();
                Ok("Type the new fragment heading".into())
            }
            "fold" if self.session.is_viewing_fragment() && !self.fragment_locked => {
                self.rejoin_parent_day(true, w, cx)?;
                Ok("Folded fragment into the day · original file kept".into())
            }
            _ => anyhow::bail!("operation unavailable for this document"),
        }
    }

    /// Moves the selected passage into `fragments/` and leaves a timestamped link in its place.
    fn fragment_from_selection(&mut self, w: &mut Window, cx: &mut Context<Self>) -> anyhow::Result<String> {
        use script_kit_gpui::day_page::fragment_markdown_link;
        let editor = self.notes_editor.read(cx);
        let r = editor.selection(cx);
        let text = editor.content(cx);
        let passage = text
            .get(r.clone())
            .map(str::to_string)
            .filter(|p| !p.trim().is_empty())
            .ok_or_else(|| anyhow::anyhow!("select the passage first"))?;
        let title: String = passage
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("Fragment")
            .trim()
            .trim_start_matches(['#', '-', '*', ' ', '['])
            .chars()
            .take(60)
            .collect();
        let slug: String = title
            .to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '-' })
            .collect::<String>()
            .split('-')
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("-");
        let dir = self.session.substrate().paths().fragments_dir();
        std::fs::create_dir_all(&dir)?;
        let stamp = self.now().with_timezone(&self.session.substrate().timezone());
        let mut name = format!("{}-{}.md", stamp.format("%Y-%m-%d"), if slug.is_empty() { "fragment" } else { &slug });
        let mut n = 2;
        while dir.join(&name).exists() {
            name = format!("{}-{}-{n}.md", stamp.format("%Y-%m-%d"), if slug.is_empty() { "fragment" } else { &slug });
            n += 1;
        }
        let path = dir.join(&name);
        if let Some(policy) = crate::runtime_policy::owned_evaluation() {
            policy.require_owned_path(&path)?;
        }
        std::fs::write(&path, format!("# {title}\n\n{}\n", passage.trim_end()))?;
        let link = format!(
            "{} {}",
            stamp.format("%H:%M"),
            fragment_markdown_link(&title, &format!("../fragments/{name}"))
        );
        self.editor_state.update(cx, |s, cx| {
            s.set_selection_focused(r.start, r.end, w, cx);
            s.replace(link.clone(), w, cx);
        });
        anyhow::ensure!(self.save(w, cx), "could not save the day after making the fragment");
        cx.notify();
        Ok(format!("Made a fragment from the selection: {title}"))
    }

    fn rejoin_parent_day(
        &mut self,
        fold: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        use script_kit_gpui::day_page::{
            fragment_body, fragment_heading_range, fragment_markdown_link, fragment_passage,
            split_day_page_clipboard_shelf, DayPageBinding,
        };
        use sha2::Digest as _;
        let now = self.now();
        let binding = self.session.binding().clone();
        let DayPageBinding::Fragment {
            fragment_path,
            return_day_path,
            ..
        } = binding
        else {
            self.session.return_to_day(now)?;
            self.apply_loaded_content_at(None, w, cx);
            self.focus_editor(w, cx);
            return Ok(());
        };
        anyhow::ensure!(self.save(w, cx), "fragment could not be saved");
        let text = self.notes_editor.read(cx).content(cx);
        let title = fragment_heading_range(&text).and_then(|r| text.get(r));
        let original_heading = self.fragment_origin_heading.clone();
        let return_hint = self.fragment_return_hint;
        let resolve = |full: &str| {
            let visible = split_day_page_clipboard_shelf(full).0;
            let fingerprint: [u8; 32] = sha2::Sha256::digest(visible.as_bytes()).into();
            let ordinal = return_hint.and_then(|(i, prior)| (prior == fingerprint).then_some(i));
            fragment_passage(&visible, &return_day_path, &fragment_path, ordinal)
        };
        if fold {
            let raw = self.session.fragment_parent_text()?;
            anyhow::ensure!(
                resolve(&raw).is_some(),
                "the parent reference is missing or ambiguous"
            );
            anyhow::ensure!(!fragment_body(&text).trim().is_empty(), "fragment is empty");
        }
        let day = self.session.return_to_day(now)?;
        self.fragment_return_hint = None;
        let bound = resolve(&day);
        let offset = bound.as_ref().map(|r| r.bytes.start);
        self.apply_loaded_content_at(offset, w, cx);
        if let Some(r) = bound {
            let replacement = if fold {
                Some(format!(
                    "{}\n{}",
                    r.timestamp,
                    fragment_body(&text).trim_end_matches(['\n', '\r'])
                ))
            } else {
                match (original_heading.as_deref(), title) {
                    (Some(old), Some(new)) if old != new && r.caption == old => Some(format!(
                        "{} {}",
                        r.timestamp,
                        fragment_markdown_link(new, &r.link)
                    )),
                    _ => None,
                }
            };
            if let Some(replacement) = replacement {
                self.editor_state.update(cx, |s, cx| {
                    s.set_selection_focused(r.bytes.start, r.bytes.end, w, cx);
                    s.replace(replacement, w, cx);
                    s.set_selection_focused(r.bytes.start, r.bytes.start, w, cx);
                });
                anyhow::ensure!(self.save(w, cx), "could not save the parent day");
                if !fold {
                    crate::line_notice::say(
                        cx,
                        crate::line_notice::DONE,
                        format!("Renamed fragment to {}", title.unwrap_or("Fragment")),
                    );
                }
            }
        } else if fold {
            anyhow::bail!("parent reference changed before folding");
        }
        if offset.is_some() {
            self.focus_editor_preserving_state(w, cx);
        } else {
            self.focus_editor(w, cx);
        }
        cx.notify();
        Ok(())
    }
}
