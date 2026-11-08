# No Layout Shift: tabs in every view

Status: implemented in the shared header and context-tab adapters; qualification is still in
progress. Clipboard History and Files expose a browse tab and an actions tab for the highlighted
subject. A selected, approved copy or front-window context can follow the launcher into a view;
switching to that context displays its actions, not an implicit chat attachment. Picking that tab stages the subject; it does not paste the clip
or open the file. In Clipboard History the hidden app's Tab / Shift-Tab round trip kept the
input shell at y=13.5 pt and the 38 pt strip at y=60 pt across all six measured frames. The
same geometry held for ⌘K / Esc. When returning from a built-in, the launcher restores its
original mode instead of resetting a visible Full window to Mini. The measured full-mode round
trip kept its 500 pt window height on all six frames. These are fixture results, not a guarantee
about every view, theme, or native composition.

The regression journey is `scripts/agentic/one-window/chapters/stable-clipboard.json`;
`check-view-tabs.py` checks the actual painted bounds, selected tab and action-panel contents.
`carried-clipboard` exercises a different contract: selected text → copied text → selected text
in history, with zero chat parts until an explicit Ask action opens chat with one part. Escape
returns to the same history view. `tab-picks.ts` exercises the observed semantic tab IDs and
rejects a previous presentation's ID after reopening history.

SDK path/choice/marked-group panels bind the staged subject; editors keep their own editing
keys. A note list supplies a concrete note and captured day, a script can supply its location,
and a view can offer its already staged attachments. A folder tab means a known browsed folder,
not a guessed Finder selection. A view-name tab alone is not proof of any additional action.
Only advertise native operations for which the original recipient can actually be verified.

## Original failure

Opening another view (clipboard history, file search, a script prompt) used to remove the launcher's subject tabs and rearrange the header:

- **Launcher** (`MainViewHeaderChrome::tabbed`, `src/render_script_list/mod.rs`): input first,
  the 38 pt tab strip under it (`src/components/subject_tab_bar.rs`, `HEIGHT = 38`), then the
  shaded panel joined to the first section.
- **Every other view** (`MainViewHeaderChrome::canonical`): the 34 pt line first, the input under
  it, then a rule.

Both layouts reserve the same total header height (`main_view_header_metrics`), but the order
flips. On entering a view the input moves down by the line's height plus a gap, the tabs and
the shaded panel disappear, and a rule appears. This also breaks the contract that the input
never moves.

The launcher shifts on its own, too. `tabs_visible()` in
`crates/sk-one-window/src/window/subject_tabs.rs` hides the tabs when something is staged (⌘K),
in a view, while away, or outside the standard home mode, and the header then falls back to the
34 pt line.

Header owners identified before the migration:

- `src/render_builtins/clipboard.rs`
- `src/render_builtins/file_search.rs`
- `src/render_builtins/profile_search.rs`
- `src/render_builtins/common.rs`
- `src/render_prompts/arg/render.rs`
- `src/render_prompts/mini.rs`
- `src/prompts/select/render.rs`
- `src/prompts/path/render.rs`
- `src/main_sections/day_page_render.rs` (also `context_only`)
- `src/one_window/view_staging.rs`
- `src/render_script_list/mod.rs` (fallback when tabs are disabled)

`src/render_builtins/flow_ux.rs` uses `context_only`.

## The rule

Every view under the input uses the launcher's layout: input on top, the 38 pt tab strip under
it, the shaded panel joined to the strip. A tab is a context the view can act on, and its panel
lists what you can do with it. The keys work as they do on the launcher:

- **Tab / Shift-Tab** cycle tabs while the input is empty. Once you type, Tab goes back to the
  text.
- **Space** stages the selected tab's subject in the line.
- **Esc** unwinds staging, then goes back one view with that view's words.

The strip is always present while the window shows. Its contents change; its geometry never does. Lists with a section header begin directly in the panel. A body-owned editor, form or first selectable control sits inside the same panel wash with the standard dense inner gap: its own background or selection fill does not cut off the active tab.

## Work

### 1. One layout everywhere (removes the shift)

- Replace `canonical` with the tabbed layout in the views listed above. Keep `context_only` only
  where the editable control lives in the body (Day Page), and give it the same strip position.
- Move the 34 pt line's content (holds, Stop, Undo, notices, "Stays open") to the footer spot it
  already uses while the launcher shows tabs. Extend that from "launcher with tabs" to every view.
- Keep the strip when something is staged with ⌘K, when in a view, and in the alternative home
  mode. Change only what it shows.
- Views with nothing to offer yet get one tab naming the view (icon and label from the view's
  `ViewFrame.label`), so the layout holds before their real tabs exist.

### 2. One tab model in the reducer

Generalize `sk_one_window::window::subject_tabs` from launcher-only to per-view:

- Each view supplies tab sources (id, label, icon, actions, age) through its `ViewFrame` or a
  view-scoped provider. Views supply content only.
- The reducer keeps every rule: which tab is selected, Tab / Shift-Tab / Space / Esc handling,
  freshness and ages, and identity-keyed rows so a late update cannot retarget an action already
  painted.
- Typing rules stay as on the launcher: on an empty input the tabs own Tab; once typing, Tab
  keeps its existing text owner.
- The rules stay pure: no GPUI and no clock in the crate, and they are proven there first.

### 3. Agent interface

- `getElements` projects every view's tabs from the same source the renderer uses (today
  `subject_tab_elements` in `src/one_window/subject_tabs.rs`, launcher only), including the
  owning view's identity.
- The pick command in `src/prompt_handler/mod.rs` (currently
  `subject_tab_stale_or_unavailable`) gains a view id and fails when a pick targets a view that
  is no longer showing.

### 4. What each view's tabs are (draft)

Principle: the subjects you brought from the launcher come with you, and the view adds its own.

| View | Tabs (each opens that context's actions) |
|---|---|
| Clipboard history | Highlighted clip · Front window (paste into it) · Selection (replace or combine) |
| File search | Highlighted file · Front window · Finder location |
| Notes list | Highlighted note · Today · Selection (add it to a note) |
| SDK arg / select / path | The script's context · Highlighted choice · Front window |
| Chat, forms, steps | What's attached · Front window |
| Views with nothing to offer | One tab naming the view |

### 5. Key conflicts

These views already use Tab for something else. Decide per view, or let the launcher rule
(tabs own Tab only while the input is empty) settle it:

- Notes list: Tab changes the order.
- Path prompt: Tab completes the path.
- Arg prompts: check for Tab autocomplete.
- Chat and forms: check field focus.

### 6. Proof

- Reducer tests for the generalized tab model:
  `./scripts/agentic/agent-cargo.sh test -p sk-one-window`, including `tests/replay.rs` and
  `tests/properties/`.
- `stable-clipboard`, `carried-clipboard` and `stable-files` exercise actual navigation and staging. Compare the painted input and tab bounds and the pixels across the active-tab seam, not just the declared height. `carried-clipboard` also checks that the first active tab and Return name the same subject action.
- Run `bash scripts/agentic/one-window/run.sh` with fresh output. Its semantic tab check (`tab-picks.ts`) changes a clip/choice/path/marked group, refuses stale picks and verifies current picks. Compare editor document identities on Back, the actual append in the owned fixture day file, and the folder answer against the originally browsed path. SDK script context is a named fixture script, not a claim that arbitrary scripts were executed. The mounted-chrome check observes the top zone, active painted tab and height across 50 local main, editor, SDK and Flow fixtures, including all three Flow Desk layouts. Three pixel pairs across every selected tab compare its bottom edge with the panel immediately below. A selected first row or opaque editor sits inside the panel rather than cutting through that join. Native paste delivery and Finder are not part of this check.
- Update `AGENTS.md` ("One Window, Intent First" and "Launcher subject tabs"), `GLOSSARY.md` and
  `crates/sk-one-window/src/contract.rs`. The `CONTEXT_TAB_PX` contract, paint-time strip and
  model geometry must agree; a source-string check for a particular constructor is not visual proof.

## Order of work

1. One layout plus a view-name tab everywhere, and keep the strip when something is staged.
   This ends the shift and can ship by itself.
2. Generalize the tab model in the reducer.
3. Pilot real tabs in clipboard history.
4. Roll out to the remaining views and settle each view's Tab conflict.
5. Update docs, contract values and evaluation chapters.

## Interaction decisions and access boundaries

- Carry only snapshots that the launcher has already approved. Hovering, choosing a tab or
  changing views doesn't read the system pasteboard, submit a script choice or send a chat.
- The normal list stays under its named tab. A separate **Clip actions**, **File actions**,
  **Choice actions**, **Marked choices** or **Path actions** tab stages a concrete subject. Its
  label is steady; its observed id changes if the underlying subject changes. A stale pick
  isn't retried against the new occupant. A staged action is picked, inspected and run with
  Return; ordinary tab selection is always `submit: false`.
- Empty shared list inputs use Tab / Shift-Tab. Text completion, editor indentation, form
  traversal and Notes ordering retain their owners where Tab already edits or navigates the
  document. Pointer and semantic tab picks use the same panel operation on these surfaces.
- In clipboard history, **Combine the selection and this clip** creates a local preview from
  the staged selection and the immutable history-entry id. Losing that entry must refuse, not
  fall back to a live clipboard or a newly highlighted row. **Clip actions** also binds the
  opened entry by ID: if it moves, Pin still pins that entry. If it is withdrawn, the rows
  stay in place but become unavailable. Return cannot act on its successor; choose a
  surviving clip from Clipboard History to start a fresh panel.
- A window title or PID alone is not authority to paste into a particular field or overwrite a
  selection. The front-window tab must not silently send ⌘V to whichever window is frontmost.
  Targeted cross-app paste/replace needs a verified field/selection capability and native
  verification. Likewise, a browsed folder is not called a Finder location without a
  separately verified Finder source.

### Native acceptance boundary

Use a disposable macOS session containing only fixture data for these operations. Open two editor targets with the same title and two Finder windows on different folders. Bind the original native window **and** writable field/selection before offering a write. Switching fields, closing/reopening the document, or changing the selected range after that offer must refuse without writing to either target. A positive control must write the known clip only to the verified field. Reading a Finder folder must return the directory of the observed Finder window, not whichever window becomes frontmost later. An inaccessible or ambiguous target must stay unavailable. Record these fixture windows, not the operator's desktop. The owned GPUI suite does not claim these native effects.
