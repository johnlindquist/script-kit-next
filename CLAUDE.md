For a map of main UI surfaces to code implementation, see [GLOSSARY.md]

# Before Starting Work

- **Do the work yourself.** Project flows are DISABLED (see "Project Flows — Disabled" below). Do not delegate to `md flows/<name>.md`. Read the source, make the change, and verify it in this session.
- Inspect the relevant source, tests, and repo-local skills before editing.
- Prefer current code and generated artifacts over stale notes or memory.
- Keep edits narrowly scoped and verify them with the smallest check that can fail for the changed behavior.
- Keep tool-facing root docs in place: `README.md`, `CLAUDE.md`, `AGENTS.md`, and `.impeccable.md`.

## One Window, Intent First

Script Kit is one window that you tell what should happen. Every other section of this file assumes it.

- **Say it, don't search for it.** The main input searches locally by default. With [remote readings enabled](docs/guides/jev-intent.md),
  `src/intent/**` asks Jev about the sentence and a bounded context, and the engine
  turns the readings into a runnable `Plan`. The top readings fill three reserved rows under
  "Jev · ⌘1–3". Launcher syntax already says what to do and skips Jev (`intent::wants_reading`). An unavailable service must not report a connection or run the waiting sentence without a verified connector.
- **Launcher subject tabs (T2).** On the main menu the input is first. A 38 pt browser-style tab strip under it opens directly into one shaded action panel. Selection, approved recent copy and front window lead newest-first; last run is separate. On an empty input Tab/Shift-Tab cycle, ⌘V selects the copy, ↑ walks runs, Space stages, and Esc unwinds. Once typing, Tab keeps its existing text owner. Status/Stop/Undo share the Today footer position while the tabs show. `window/subject_tabs.rs` in `sk-one-window` owns the rules; `main.subject-tabs` is the hidden evaluation fixture.
- **Stability first: what you aimed at is what runs.** [STABILITY.md](STABILITY.md) covers committed query words, row identity, hit positions, provider arrivals and actual dispatch. Do not promote a late result into an occupied place, treat a publication as user navigation, or queue a press on a stale reading. A withdrawn target under a stationary pointer cannot transfer its click to its successor, even one with the same title. Check both the painted frame **and the resulting action**.
- **The input never moves when switching lists.** The shared header keeps the input first and a 38 pt context/action band below it. Switching tabs never submits the highlighted item. Body-owned editors keep their editable control in the body and the strip on the same baseline. Status/Stop/Undo occupy the footer position; the reducer's `slot` is a logical status, not permission to insert another row above the input. See [NO_CLS.md](NO_CLS.md), `sk_one_window::view_tabs`, and `src/one_window/view_tabs.rs`. Every list starts with a 28 pt header.
  Rows are 44 pt; the focused one gets a soft fill (primary text at 0x20) and a 24 pt icon tile that
  turns yellow (`#FBBF24`); there is no accent bar or row keycap. ↵ and ⌘K live in the floating glass capsule, and ↵'s label never flips back
  to an earlier one while a sentence is typed forward (`sk_one_window::steady`). The values live in
  `crates/sk-one-window/src/contract.rs`.
- **Symbols and marks.** `@selection`, `@clipboard`, `@file:…`, `/command`, `.style`, `>:dev`, `todo;`,
  `;todo`, `due:…` and `|profile` list their completions in the main list and mark themselves as typed;
  Jev's words are marked where they still stand in the text. The text stays white, and each run gets an
  underline in its word's color (Subject, Action, Target, Details, Owner): `sk_one_window::marks`,
  `src/one_window/marks.rs`, painted by `vendor/gpui-kit/gpui-base/src/input/base/script_kit.rs`.
- **Everything opens in place.** Forms (assembled from Jev's reading by `sk_one_window::form`), answers,
  steps, the connect view, notes, the model's chat, agents, the voice view and SDK prompts are views under
  the same input, and Esc goes back one step with that step's words. ⌘K stages the highlighted thing in
  the line and lists its actions; on the launcher ↑ and paste select subjects without staging them.
- **One height.** While the window shows it keeps one height (480 pt; the configured standard height
  in full mode): the list, every view under the input, and whatever results arrive later fill it, and
  short lists leave glass below them. Typing, filtering and async data never resize the window
  (`src/one_window/height_host.rs`). A script prompt is sized once when it opens, from the choices it
  declared. Do not bring back content-sized heights, shrink holds or grow-on-arrival.
- **It learns.** A sentence whose row ran becomes a learned match (`sk_one_window::lessons`), and runs
  that did several things are saved to `saved.ts` so they can become scripts with shortcuts.
- **Rules live in the reducer.** `crates/sk-one-window` owns every rule with no GPUI and no clock:
  headers, Jev's rows, what Enter runs, the 400 ms Enter guard, the view stack, holds and undo.
  `src/one_window/**` connects it to `ScriptListApp`. Change behavior in the reducer and prove it
  there first (see "Hold, Undo, and the Line" for the proof commands).

## Oracle / Packx Bundle Context

For Oracle review or `oracle-packx` work in this repository, include the repo process context in the bundle or prompt unless the user explicitly excludes it: `AGENTS.md`, the owning `.agents/skills/<skill>/SKILL.md`, and relevant source, tests, generated contracts, and verification notes.

For runtime/UX bugs headed to `oracle-packx-conversation`, gather the investigation receipts yourself first — intake, primitive stack, measurements, classification, likely owner, red/green proof plan — and include them in the bundle. The `script-kit-devtools` skill and the probes under `scripts/devtools/` and `scripts/agentic/` are the tools for that; run them directly.

If a `packx` preview with include globs unexpectedly matches `0` files in this repository, rebuild the bundle from an explicit path list instead of widening blindly. A reliable workaround is:

```bash
rg --files <scope> | rg '<owners-or-patterns>' > /tmp/script-kit-gpui-packx-files.txt
xargs packx --preview --no-interactive -x "**/CLAUDE.md" < /tmp/script-kit-gpui-packx-files.txt
xargs packx --limit 900k --strip-comments --minify -f markdown --no-interactive --stdout -x "**/CLAUDE.md" < /tmp/script-kit-gpui-packx-files.txt > ~/.oracle/bundles/<slug>.txt
```

Use this when directory/include-glob matching undercounts relevant files; keep `CLAUDE.md` excluded and verify the preview count plus final non-empty bundle before consulting Oracle.

## Project Flows — Disabled

**Flows are OFF. Do not route work through `md flows/<name>.md`.**
Disabled 2026-07-25 by the repo owner. Do the work yourself, in this session.

Why: delegation kept producing the appearance of progress without progress.
Lanes and subagents sat for hours showing running timers while finished or
dead; one subagent died three times on a harness model-resolution error; a
"stuck flow" turned out to be a misread. The failure mode is consistent — the
delegating agent cannot see whether the delegate is working, so it reports
motion it has not verified. Direct work removes the gap between doing and
knowing.

What this means in practice:

- Read the source, make the change, run the check, report the receipt. No
  `md flows/...` calls.
- Do not fan out to subagents for work you can do yourself. A subagent's
  self-report is not proof; if you use one at all, verify its claims against
  the tree before repeating them.
- The routing rules that used to live here were a map of who owns what. That
  map is still useful — it now lives in `flows/README.md` and in the flow files
  themselves. **Read them as documentation of ownership, not as dispatch.**
  `GLOSSARY.md` maps UI surfaces to implementation files and is usually the
  faster start.
- The `flows/**` files stay on disk. They are not deleted, and their prompt
  content is still a good statement of each area's contract and gotchas —
  `flows/escape.md`'s three-lockstep-keyboard-paths warning, for example, is
  real and load-bearing whether or not a flow ever runs again.

Re-enabling is the owner's call, not an agent's. If flows come back, the thing
that has to change first is observability: a delegating agent must be able to
tell working from finished from dead without asking a human to look at a pane.

## Domain Crate Boundaries

- The app may depend on workspace domain crates under `crates/sk-*`; domain crates must never depend on `script-kit-gpui`.
- App-independent protocol primitives belong in `crates/sk-protocol/**`. Keep app services and compatibility adapters under `src/protocol/**` while migration is in progress.
- Move pure unit tests with their domain implementation so `./scripts/agentic/agent-cargo.sh test -p <crate>` does not link GPUI.
- For each extraction, verify the domain dependency tree and preserve the existing app-facing path with a temporary re-export when callers still rely on it.
- Update `GLOSSARY.md` (and the ownership notes in `flows/README.md`, kept as documentation) whenever a domain moves into `crates/**`, so the next agent can still find the owner.

## UI Consistency and Shared Component Contract

When touching app UI, treat shared components and theme/chrome tokens as the source of truth. Do not build one-off UI when an existing component, shell, list item, input, footer, dropdown, or token can be reused or extended.

Before adding or changing UI:

1. Start with `GLOSSARY.md` to identify the owning surface and nearby implementation files.
2. Inspect the current surface, related tests, and the shared component entry points before editing.
3. Check `src/components/mod.rs` and the relevant component modules before creating any new UI helper.
4. Prefer extending the shared component library over adding surface-local render helpers.
5. If a new reusable primitive is needed, add it under `src/components/**` or the appropriate theme/chrome/design layer and use it from the surface. Do not bury reusable UI in one prompt, built-in, Agent Chat, or main-window renderer.

Shared UI entry points to check first:

- Inputs/search/menu fields: `src/components/text_input.rs`, `src/components/text_input/**`, `src/components/inline_prompt_input.rs`, `src/components/inline_dropdown/**`, and `src/components/inline_picker.rs`.
- List rows and sections: `src/components/unified_list_item/**`; preserve existing `crate::list_item` usage where that is the current surface contract, but do not invent a third row system.
- Prompt shells and prompt chrome: `src/components/prompt_layout_shell.rs`, `src/components/prompt_container.rs`, `src/components/prompt_footer.rs`, and `src/components/minimal_prompt_shell.rs`.
- Footer and hint strips: `src/components/hint_strip.rs`, `src/components/footer_chrome.rs`, `src/footer_popup.rs`, and native footer handling in `src/app_impl/ui_window.rs`.
- Main-window chrome/layout: `src/components/main_view_chrome.rs`, `src/main_sections/**`, `src/render_script_list/**`, and `src/app_layout/**`.
- Empty/info/non-list states: `src/components/info_state.rs` and `src/components/non_list_state.rs`.
- Forms/buttons/shortcuts: `src/components/form_fields/**`, `src/components/button.rs`, and `src/components/shortcut_recorder.rs`.

Theme and visual values must be tokenized:

- Resolve colors and chrome surfaces through `crate::theme`, especially `AppChromeColors::from_theme`, `PromptColors`, theme opacity, and the design token layers.
- Use chrome/layout constants from `src/ui/chrome/tokens.rs`, `src/theme/**`, `src/designs/core/**`, and `src/designs/traits/**`.
- Do not hardcode new colors, opacity values, spacing, typography, border radii, borders, vibrancy behavior, or chrome layer semantics in surface renderers when an existing token/helper exists.
- If a visual value needs to become standard, add or extend a token/helper in the appropriate shared layer so theme changes propagate automatically.

Cross-surface behavior must stay predictable:

- Every view under the main input (the launcher list, SDK prompts, built-ins, notes, the model's chat, forms, answers, steps) shares the input position, context band, header-first list rows, prompt shells, the capsule, dropdown mechanics, and chrome tokens. A view never brings its own input bar or its own window.
- Native left-pinned and trailing footer keycaps must both resolve token-specific
  x/y glyph offsets and horizontal padding through the shared
  `footer_appkit_glyph_x`, `footer_appkit_glyph_y`, and
  `footer_keycap_padding_x_for_token` helpers. Do not duplicate or locally
  approximate keycap centering formulas.
- Actions are the main list: ⌘K stages the subject in the line and its actions are ordinary rows under a header, filtered by the same input. Do not give them their own chrome, window or popover.
- Expanded/preview surfaces may differ in layout, but their list side, footer, and chrome should still use the shared anatomy and tokens.
- Any intentional divergence must be documented in the code or PR summary with the owning surface, the reused alternatives considered, and why the shared component could not fit.

## Glass Motion Calibration Lock

Window motion is owner-calibrated. **Agents must not retune, normalize,
simplify, or "clean up" these values unless the user explicitly asks for
animation retuning or unlocks the calibration in the current request.** A
generic bug fix, refactor, theme change, or contrast task is not permission.
If a requested change appears to require different motion values, preserve the
calibration and ask for explicit permission instead.

The main window fades: "super fast fade in, super fast fade out" (owner,
2026-09-24). The contract:

- the window keeps its settled frame on entry and exit. It never animates its
  width, height, or a layer transform to appear or disappear;
- entry is one grouped ease-out `NSAnimationContext` fade
  (`animate_tahoe_glass_entry`): the glass material (Clear → Regular + tint),
  GPUI content roots, footer capsules, and NSWindow alpha rise together to
  `1.0` over the selected preset's duration, and any defocus resolves over the
  same span;
- presets (`src/theme/animation.rs`): `SharpPresence` (default) — `90ms`,
  window alpha `0.99`, material `0.8`, content `0.85`, no defocus;
  `FixedFrame` ("Soft Focus Fade") — `140ms`, window `0.85`, material and
  content `0.15`, `12pt` backdrop/capsule and `4pt` foreground defocus.
  Retired preset ids in `config.ts` load as the default;
- exit is a `0.12s` ease-in-out alpha fade to `0` (`FadeOnly`); the window
  is ordered out after `135ms`;
- NSWindow alpha below `0.85` shows the desktop through the glass, so no
  visible frame starts below it. Truly hidden parking (window ordered out)
  stays alpha `0.0` via `GLASS_HIDDEN_PARK_ALPHA`; zero-alpha parking of a
  visible window is a contract violation (runtime tripwire
  `glass_hidden_park_on_visible_window`);
- there is one glass material, the window material; there is no popup
  material;
- glass material: stability tint floor `0.35` and capsule veil `0.0`
  (`src/ui/chrome/tokens.rs`).

Do not bring back grow/shrink entry curves or a preset catalog; the retired
curves and their Spotlight evidence are in git history (lineage 09bddd931 →
eb8e1e115 → cd5634ec8).

**In-stage capsule (owner-authorized):** the main window's glass stage fills
the whole window and the native footer capsules (↵ and ⌘K) float inside it
in one fixed bottom zone (`main_window_footer_zone_height()` = footer + one
gap above and below; capsules one gap from the sides and bottom). Views keep
content above the zone via root stage padding and `main_window_content_height`;
only the main list scrolls under it (fade, input blocker, reveal padding).

`src/theme/animation.rs` owns preset IDs/specs; `config.ts`'s
`animation.preset` persists the explicit choice. Launcher registration/dispatch,
typed generation-guarded show requests in `src/lib.rs`, and the native
animation/lifecycle owners provide selection and replay. `getState` exposes
`mainWindowAnimation` with selection/catalog and captured native lifecycle.
Model-property receipts do not prove composited pixel presence or sharpness.

Owning sources and anti-drift evidence:

- preset specs: `src/theme/animation.rs`;
- native entry/exit/lifecycle: `src/platform/secondary_window_config.rs`,
  `src/platform/secondary_window_glass_animation.rs`, and
  `src/platform/secondary_window_glass_lifecycle.rs`;
- clipped footer capsule inventory: `src/footer_popup.rs`;
- value rules: `src/platform/glass_entry_property_tests.rs`;
- named production fixture:
  `scripts/agentic/fixtures/glass-motion-calibration-theme.json`;
- fade envelope:
  `scripts/devtools/glass-entry-motion-contract.ts`;
- frame/runtime probes:
  `scripts/devtools/glass-lifecycle-filmstrip.ts` and
  `scripts/devtools/rapid-toggle-stress.ts`.

Do not update the fixture, envelope thresholds, expected values, or their
tests merely to make a changed animation pass. With explicit user permission,
retune, update all owning sources together, and report the before/after
values. Without that permission, restore the locked values.

Minimum anti-drift check:

```bash
bun test ./scripts/devtools/glass-entry-motion-contract.test.ts \
  ./scripts/devtools/glass-lifecycle-filmstrip.test.ts \
  ./scripts/devtools/rapid-toggle-stress.test.ts
./scripts/agentic/agent-cargo.sh test --lib glass_entry_property_tests
```

For runtime/visual changes, also run the lifecycle and rapid-toggle probes
with `SCRIPT_KIT_TEST_STATUS=1` and the named calibration fixture.
An `INVALID_INTERFERENCE` receipt means rerun when input is quiet; it is not a
product failure and must not be converted into a green result.

**Rainbow-backdrop capture sessions are DISABLED by owner request
(2026-08-13).** The full-screen backdrop fixture
(`scripts/agentic/macos-glass-background-fixture.swift`) and every probe that
launches the app over it — `glass-motion-contrast.ts --all`/`--mode locked`,
`glass-smoke-study.ts` live capture, and `glass-entry-abba.sh` — refuse to run
(fail closed) unless `SCRIPT_KIT_ALLOW_SCREEN_TAKEOVER=1` is set. These runs
cover the operator's screen and drive real input; only set the opt-in for a
deliberate, user-approved capture session. Do not weaken or work around the
gate; `glass-smoke-study.ts --dry-run` and all grade-only paths stay available.

## Agent Chat Entry Context Contract

There is one chat: the model's chat view under the main window's input (`crate::one_window`). Every way in — ⌘↵, the SDK's `aiStartChat`, a failed script, a chat prompt's handoff, the tray, stdin, dictation, Notes — builds a `ChatEntry` and calls `ScriptListApp::one_window_open_chat` (library code goes through `ai::agent_chat::ui::entry::open_chat`). There is no detached chat window and no history popup; past chats are rows under the same input. What goes with an entry is staged explicitly and is sent with the first turn.

A fresh launcher always highlights a real row (`first_selectable_index` — a Brain Inbox capture, a flow, a script), so any "just open a clean chat" affordance that stages the highlighted row silently attaches it. This bit us on 2026-07-10: main-hotkey double-tap opened Agent Chat with the first row attached as if deliberately chosen.

- Quick/clean-chat affordances (⌘↵ with nothing typed, and anything with the same "I just have a quick question" intent) MUST use `ChatEntry::quick()`, which carries no words and no parts.
- Only entries where the user deliberately targeted a row (⌘K then "Ask the model about it", actions payloads, explicit handoffs) may add the row's part with `ChatEntry::with`.
- The contract is locked by `a_quick_question_takes_nothing_along_from_the_launcher` in `src/app_impl/ui_window_one_window_chat_tests.rs`; keep new entry points honest against it rather than weakening the test.

## Notes: One Editor, Every Note

There is no Notes window and no line-by-line note view. Every note — today's page, a past day, a
named note, a new one — opens in the Day Page editor (`AppView::DayPage`,
`src/main_sections/day_page_*.rs`), which fills the main window. Every way in — the Notes hotkey
(today), tray, deeplink, stdin/SDK `openNotes`, MCP note tools, the Notes built-ins, root note
results, the Notes list, `#` and `/note` — calls `crate::notes::open_note(cx, NoteTarget)`, or
`ScriptListApp::open_note_in_editor[_soon]` from inside the app entity
(`src/main_sections/day_page_notes.rs`).

- Every named note is a Markdown file under `brain/notes/`; day pages are `brain/days/<date>.md`.
  `db/notes.sqlite` is the search index over them (title, FTS, pins, links).
- The editor keeps a trail of notes opened from inside it (`[[link]]`, ⌘P, "Linked from", ⌘T,
  ⌘N); Esc dismisses ghost text, then walks the trail back, then leaves (to the Notes list when
  the note came from there). A named note left blank is removed when you leave it.
- ⌘K note rows (pin, copy link, copy deep link, duplicate, show in Finder, move to trash through
  the 8 s hold, "Linked from") live in `day_page_note_actions`.
- `[[Note title]]` links notes; `@` stays "attach context for the model". Typing `[[` offers the
  rest of a matching title as ghost text (`day_page_ghost_suffix`): VS Code rules — after a short
  pause, only with nothing selected at the end of a line, Tab accepts, ⌘→ takes one word, Esc
  dismisses. Line prediction will plug into the same seam.
- The Notes list (`src/one_window/notes.rs`) is a view under the input: pinned first, Tab changes
  the order, a title nobody has yet offers "New Note". With nothing typed the launcher lists
  pinned notes; `@notes:` attaches notes and day pages.
- Do not bring back a Notes window, a second note editor, or a confirm dialog for deleting.

## Hold, Undo, and the Line

There are no modals, toasts, HUD windows, or banners, and nothing floats over the main window:
it is the only window. Anything the app needs to say or ask lands in the status line owned by the
`sk_one_window` reducer. Its visible placement must respect the fixed tabbed header. Do not add a confirm dialog, a toast or HUD manager, an
undo-offer window, a warning banner, or a modal key-owner interceptor.

The only other window the app ever opens is the snap overlay drawn while snapping a window to a
screen edge. Automation targets are the main window or a view's surface id inside it; a test that
needs "a second window" to prove targeting has nothing real to target. `clippy.toml` refuses
`gpui::App::open_window` / `gpui::AsyncApp::open_window`; in the app, the main window and the snap overlay are
the only `#[allow(clippy::disallowed_methods)]` call sites (the standalone `liquid_glass_demo` binary has the
third), and a new one is a design change, not a fix.

- Every action declares its risk instead of asking. Irreversible (quit, shut down, empty the
  Trash, clear history, permanent deletes, anything in `DEFAULT_CONFIRMATION_COMMANDS`) waits
  8 s in the line ("Runs in 8s" / "Sending in 8s") and runs only when the wait runs out
  untouched: `ScriptListApp::one_window_hold` / `one_window_hold_or_stop` in the main window,
  `crate::line_notice::hold` from Agent Chat, Dictation or any lib-side code. Typing with
  the list showing pauses it ("Paused while you type"); ⌘Z on an empty input or the staged
  "Don't send it" row stops it, and the line says "Didn't run: …".
- Reversible actions happen at once and offer ⌘Z in the line:
  `ScriptListApp::one_window_done_undoable` / `crate::line_notice::undoable`. The line shows the
  `⌘Z undo` hint (projected by `getElements` as `main-view-slot-line:undo`); ⌘Z on an empty input
  runs the kept undo exactly once.
- Word from the app (a script's `hud()`, failures, "Copied", script errors) is a notice:
  `ScriptListApp::one_window_notice` (`notice_done` / `notice_failed` in action handlers) or
  `crate::line_notice::say`. It lands in the ledger, so the line shows "<words> just now" beside
  its icon at once while the window shows and when it comes back if it was hidden; the age then
  steps through ">1m ago", ">5m ago", ">15m ago", ">30m ago", ">1h ago", ">1d ago", ">1w ago"
  (`sk_one_window::contract::words::ago`). Runs are remembered across restarts
  (`db/one-window-runs.json`, last 50) with their real age and without undo. The reducer folds
  every notice to one line (`sk_one_window::notice`): no emoji, markup or empty notices, and a
  failure ("Couldn't save the note: <error>") shows only the words before the colon while the
  error goes to the log. Write failures that way: a plain sentence, then `: {error}`. Failures
  keep the warning icon at full strength. The header draws icons with words that say what
  happened, never label words such as "Last", "Behind" or "Pinned", and never emoji: icons come
  from Lucide or the app's icon set. The window's own state (pinned with ⌘⇧P) sits at the
  header's right end as a pin and "Stays open". A notice never covers a waiting hold, a waiting
  question or a staged subject; a failure hidden by a hold gets the line once the hold ends.
  ⌘Z and ↑ are offered only while they do what they say.
- A question that genuinely needs an answer (SDK `confirm()` with no risk, provider sign-in,
  the Tab AI "Save this script?" offer, Agent Chat recovery) is staged in the line and its
  answers become rows: `ScriptListApp::one_window_ask` / `crate::line_notice::ask`. Esc lets go
  of it and answers its cancel. SDK `confirm({ destructive })` / `confirm({ irreversible })`
  holds instead and resolves `true` when the wait runs out, `false` if stopped.
- Values are typed in the main input, never in a popup field: the alias editor is a view under
  the same input (Enter saves, empty words remove the alias, Esc goes back).
- What still needs setting up leads the empty list under a "Needs setup" header (bun missing →
  "bun is not installed · Install from bun.sh"; Enter opens bun.sh). Nothing is drawn above the
  input, and the input never moves.
- Prove these with the reducer (`./scripts/agentic/agent-cargo.sh test -p sk-one-window`,
  including `crates/sk-one-window/tests/replay.rs` and `tests/properties/`), the app tests in
  `enter_button_property_tests::ledger`, and owned-evaluator frames that show exactly one owned
  window: `bash scripts/agentic/one-window/run.sh` builds once, captures every chapter in
  `scripts/agentic/one-window/chapters/` and the typing, fast-navigation and views stress runs
  through `scripts/agentic/one-window-frames.ts`, and grades each frame (input never moves, the
  fixed 38 pt band, a 28 pt header first, the focused row's fill and no bar, the 24 pt yellow tile, zero popups, ↵
  never returning to an earlier label while the text grows). A chapter's `.expect.json` fails any
  step that now shows a different header, ↵ label or view.

# Build Output and External SSDs

A fresh checkout builds anywhere: `cargo build`, `./dev.sh` and the agent wrapper need no
external drive, free-space reserve or size cap. `./dev.sh` uses `/Volumes/OMEGA SSD` only when
it is mounted and otherwise builds in `./target/dev` (`SCRIPT_KIT_DEV_VOLUME=local` forces that;
`SCRIPT_KIT_DEV_VOLUME=/Volumes/<drive>` picks another mounted SSD).

On John's main workstation, whose internal disk runs close to full, build output is kept on
external SSDs (owner, 2026-09-28). The rest of this section applies there only:

| Output | Location |
|---|---|
| `./dev.sh` watcher target | `/Volumes/OMEGA SSD/sk/<id>/target`, chosen by `scripts/agentic/dev-storage.py` |
| `target-agent/` (the agent Cargo wrapper) | symlink to `/Volumes/Samsung SSD T5 2TB/offload/Users/johnlindquist/dev/script-kit-gpui/target-agent` |
| `target/` (rust-analyzer, sidecar builds, anything on Cargo's default) | symlink to `/Volumes/Samsung SSD T5 2TB/offload/Users/johnlindquist/dev/script-kit-gpui/target` |

Any new one (another target dir, a `target-*` experiment, a sidecar or worktree build, a large
generated cache) follows the same rule:

- Create it on the Samsung SSD at the mirrored path under
  `/Volumes/Samsung SSD T5 2TB/offload/` (the repo's `/Users/johnlindquist/...` path appended) and
  symlink the repo path to it. Never let it start as a real directory on Macintosh HD.
- Ignore the link with a root-anchored pattern that has no trailing slash (`/target`,
  `/target-agent`): `name/` only matches directories, so git lists the symlink as untracked.
- Never replace these links with directories or repoint them. If the SSD is not mounted the link
  dangles and Cargo fails to create its directory; mount the SSD or report it instead of building
  on the boot disk. `target-agent` is also pinned by the wrapper's trust registration (below).
- To move an existing one: `rsync -aH` it to the mirrored path (`-H` keeps Cargo's hard links, so
  the copy doesn't double in size), confirm `rsync -aHn --itemize-changes <src>/ <dst>/` prints
  nothing, rename the original, create the symlink, `rsync -aH` the renamed original again to
  catch late writes, then delete it.

# Agent Cargo Wrapper

Every explicit `bun test` file or directory MUST start with `./`, `../`, or
`/`. An unrooted argument such as `bun test scripts/devtools/example.test.ts`
enters Bun's repository-wide filter mode instead of executing the named path
directly. On Bun 1.3.14/macOS, that scan can exceed Darwin's 10,240-descriptor
limit, spike system load, and silently lose child-process stdout/stderr; the
resulting empty or failing evidence is invalid. Use
`bun test ./scripts/devtools/example.test.ts` instead.

`./dev.sh` runs `cargo watch` continuously on its own target (see "Build Output and External SSDs"), and rust-analyzer builds in `target/`. Bare `cargo build/test/check/clippy` from an AI agent contends on `target/.cargo-lock` and stalls for minutes ("Blocking waiting for file lock on build directory").

All agent-driven cargo invocations MUST go through `./scripts/agentic/agent-cargo.sh`, which defaults to the bounded shared `CARGO_TARGET_DIR=target-agent/pools/agent-debug` pool with a visible lock. Examples:

- `./scripts/agentic/agent-cargo.sh test --lib notes_editor::spine`
- `./scripts/agentic/agent-cargo.sh check --lib`
- `./scripts/agentic/agent-cargo.sh build --bin script-kit-gpui`
- `./scripts/agentic/agent-cargo.sh test -p sk-storage` for app-independent private persistence; this never compiles GPUI, Metal, Whisper, or ONNX.
- `SCRIPT_KIT_ARTIFACT_REFERENCE=<reference.json> ./scripts/agentic/reuse-rust-test-binary.sh <reviewed-filter> [additional-filter...]` to rerun an already-built, source-current application test harness without Cargo or relinking. The explicit immutable reference is required for this no-Cargo guarantee; omitting it allows a build through the facade. The runner validates every identifier-only filter, rejects option injection and stale or ambiguous artifacts, forces noninteractive/no-input/no-capture operation, disables heavyweight stress corpora, and pins the harness to one thread.
- `SCRIPT_KIT_AGENT_TIMINGS=1 ./scripts/agentic/agent-cargo.sh test --lib --no-run` to save Cargo's critical-path HTML and the adjacent machine-readable `cargo-timing-summary.json`.

The managed lane uses only `target-agent/pools/agent-debug`. Non-default pools and exclusive per-agent target directories are refused; do not mint a pool per task or bypass the wrapper while `./dev.sh` may be running. The human watcher's separate `target/` and profile defaults remain untouched.

Builds and Rust test harnesses default to **noninteractive operation and two workers**. Direct wrapper invocations reject inherited screen-takeover, native-input, screen-capture, visible-window, live-AI, and application-launch permissions before Cargo starts; only explicit `SCRIPT_KIT_NONINTERACTIVE=0` opts into intentional interactive operation. `CARGO_BUILD_JOBS`, `RUST_TEST_THREADS`, `--jobs`, `-j`, and `--test-threads` remain explicit overrides only within the `SCRIPT_KIT_AGENT_MAX_JOBS` ceiling; an intentional interactive higher limit must raise that ceiling too. Noninteractive execution can never exceed two workers and forcibly disables inherited heavyweight search/storage stress corpora. Malformed safety modes, worker counts, or over-limit settings fail before Cargo starts.

The resource policy covers **all of `target-agent`**, including the pool, shared caches, immutable exports, pending publications, quarantine, and unknown entries. At the owner's 2026-09-15 request, `target-agent` has **no default allocation cap** (`targetAgentBudgetBytes: null`) and no default free-space floor, wherever it lives. An explicit numeric `SCRIPT_KIT_AGENT_TARGET_BUDGET_GB` sets a cap and `SCRIPT_KIT_AGENT_MIN_FREE_GB` sets a reserve; on John's main workstation, run with `SCRIPT_KIT_AGENT_MIN_FREE_GB=25`. Admission, monitored Cargo execution, and publication checks still fail closed on incomplete measurements, changed storage identity, or insufficient free space on either repository or destination volume; `SCRIPT_KIT_AGENT_ALLOW_LOW_DISK=1` cannot bypass this managed policy, even in interactive mode. Monitoring is sampled cancellation, not a filesystem quota or unique-APFS-extent measurement. It never automatically evicts data. Stop a refused batch rather than bypassing the remaining guards or deleting the default pool/shared caches. Explicit retention requires current revisions and exact authorized candidate selections; live owners and unresolved references remain protected.

The wrapper owns `CARGO_TARGET_DIR` and effective compiler configuration. Direct `--target-dir` and `--config` overrides are rejected before any cache, lock, or compiler is touched because they can redirect a supposedly protected build into the live dev target or replace its bounded worker policy. Managed roots, leases, manifests, and output paths require exact owned identities; traversal, untrusted symlinked managed paths, and stale revisions fail closed. With explicit user authorization, `bun scripts/agentic/managed-storage.ts trust <repository> <absolute-destination>` may register the existing `target-agent` root link in the local `.agent-cargo-storage.json`. This pins the repository, exact destination, link and destination device/inode, and current owner; a missing mount, redirected/recreated link, replaced destination, or nested managed link is refused. Registration never moves storage or overwrites authority. The single pool, lease identity, publication checks, complete managed-tree accounting, any configured allocation cap, and minimum free space on both repository and destination volumes still apply.

Noninteractive Cargo tests must explicitly select `--lib`, named `--test` suites, or the reviewed `sk-clipboard` / `sk-protocol` / `sk-storage` domain packages. Blanket test discovery, ignored-test activation, `system-tests`, `--all-features`, broad target selectors, application launches, browser-opening docs, live benchmarks, Cargo aliases, and unreviewed external subcommands are rejected before Cargo starts; the non-GUI `run --bin export_design_tokens` exception remains available. Existing ignored tests really do send native keystrokes, alter selected text/clipboard, open System Settings, and call live AI providers, so environment flags alone are not sufficient protection.

Local `scripts/verify.sh` invocations use the same bounded agent wrapper by default, so release checks cannot silently bypass the protected pool, free-disk floor, or workstation resource policy. Only a GitHub-hosted runner declaring both `CI=true` and `GITHUB_ACTIONS=true` retains its separately isolated bare-Cargo target. The top-level verifier independently permits at most two compiler workers and two Rust-test threads and disables heavyweight stress corpora, including when an explicit `SCRIPT_KIT_CARGO` override is supplied.

`scripts/agent-check.sh` is always noninteractive: inherited desktop, native-input, capture, visible-window, live-AI, and application-launch opt-ins are refused before Cargo starts. Its reviewed verification targets are the app library and the `sk-clipboard`, `sk-protocol`, and `sk-storage` domain crates; never replace them with blanket `cargo test`, unrestricted integration discovery, or expensive `clippy --all-targets`.

`scripts/agentic/build-isolated-binary.sh` must own one dedicated build process group: a timeout terminates its Cargo/rustc descendants rather than orphaning a live compiler, and failed builds still emit their structured JSON receipt. Timeouts and pool/agent/session identities are validated before any child starts; traversal-like identifiers may never stage a binary outside its owned runtime directory.

`scripts/agentic/start-isolated.sh` and `scripts/agentic/devtools-session.sh` must preserve exact readiness/preflight exit codes; never capture `$?` after `if ! command`, because the negation turns the real failure into success. The canonical DevTools entry point reserves stdout for exactly one final JSON envelope and routes intermediate startup/status output to stderr.

`dev-watch` and every preexisting named session are borrowed operator state, never agent-owned cleanup targets. Reusing either returns `cleanup.command: null`; direct isolated startup cannot claim `dev-watch`, and `devtools-session.sh cleanup` requires both `--expected-pid` and `--expected-generation` from the same new-session receipt. Failure cleanup forwards the same exact identity to `session.sh stop` and never stops a preexisting session. Session names, positive-whole timeouts, modes, and build policies fail closed before preflight; readiness markers count only while their owning session is actually alive.

The canonical `scripts/devtools/inspect.ts` orchestrator must follow the same ownership contract: a resumed or borrowed session never receives cleanup authority, and a newly created session emits a stop command only after proving its exact PID and generation. Failed or unready startup and failed show requests are terminal; never discard their result and continue collecting misleading inspection receipts.

**Driver session scratch and disk hygiene.**

`Driver.launch` (in `scripts/devtools/driver.ts`) creates a fresh `/tmp/sk-driver-sessions/<name>-<pid>-<n>-<ts>` directory for every launch, containing a sandbox HOME (`home/.scriptkit`), `app.log`, and protocol logs. Each one is roughly **150–250 MB**, and `close()` does **not** delete it. On 2026-09-23 one barrage run left 32 sessions (**7.2 GiB**) on the boot disk after its process exited. On the same day, Macintosh HD briefly fell to 3.2 GB free.

- **Clean up what you create.** After a driver run, delete the exact `driver.sessionDir` paths your run created, unless you still need them as evidence. Never delete sessions you did not create, and never delete `dev-watch` or a borrowed session. Record any retained session path in your receipt, and remove it when the task ends.
- **Loops, barrages, and matrices** (more than a handful of launches) must delete each session after its assertions pass, and keep only failing sessions for diagnosis. Follow the `glass-smoke-study.ts` pattern (`rmSync` unless `keepDriverSessions`).
- **Keep bulk evidence off the boot disk.** When a run must retain many sessions, videos, screenshots, or large logs, pass an explicit `sessionDir` on a mounted external SSD (for example `/Volumes/Samsung SSD T5 2TB/offload/script-kit-gpui/driver-sessions/<task>`). Verify the volume is mounted first. If it is missing, run fewer launches instead of falling back to `/tmp`.
- **Check free space before large runs.** Run `df -h /` first. If Macintosh HD has less than 25 GB free, do not start a barrage or matrix; clean your own leftovers or report the pressure instead.
- **Before finishing**, run `du -sh /tmp/sk-driver-sessions` and report the number and total size of sessions your task left behind (it should be zero).

All agentic scenario, target-thread, and filterable-surface subprocesses cross the shared noninteractive subprocess guard before `Bun.spawn`: only reviewed read-only session transports are permitted, while AppleScript, Swift, native input, screen capture, arbitrary shell commands, and weakened child safety authority fail closed. Scenario cleanup, the filterable matrix, and both surface navigators use an in-memory owned-session registry; resumed sessions are borrowed, and newly created sessions can be stopped only with their original PID and generation. A pending-ready process may retain cleanup identity without converting its genuine `ready: false` receipt into a successful readiness proof.

The direct native leaf tools follow the same policy even when invoked outside a scenario: `macos-input.ts key|type|click` and `window.ts focus|capture|status|list|find` fail with `NONINTERACTIVE_SAFETY_REFUSED` before launching System Events, AppleScript, Swift, `cliclick`, or a window/full-screen screenshot. Pure `macos-input.ts check` and help stay available. The automation-window transport and navigator's independent screenshot subprocess are guarded before spawn, and the actual native-input behavior suite is mandatory in release proof.

`scripts/agentic/verify-shot.ts` is itself a native screen-capture owner. In noninteractive mode its default OS, app-render, and automatic-fallback capture paths fail with `NONINTERACTIVE_SAFETY_REFUSED` before showing a window, reading MCP credentials, contacting a provider, creating a screenshot directory, or starting any child. `--skip-screenshot` remains available for reviewed passive evidence and never creates the screenshot directory; every internal session/native subprocess independently crosses the same shared guard.

Every DevTools session consumer must validate the actual lifecycle receipt before follow-up work: start requires `status: "ok"`, the exact requested session, `ready: true`, and explicit borrowed/new ownership; show requires an exact successful session receipt. Shared target resolution, Actions, Agent Chat, Dictation, and Events all fail before inspection, capture, log collection, or another child when startup/show fails. Subprocess environment overrides must cross `assertNoninteractiveSubprocess`; no child may weaken inherited noninteractive, CI, native-input, screen-capture, or launch authority. All four independent consumer owners are mandatory release sources.

Visible/native proof entrypoints must call `assertNoninteractiveVisualProbe` before resolving an application binary, creating/deleting output directories, compiling Swift helpers, activating/focusing windows, injecting keyboard/pointer input, capturing pixels, or starting any child. The glass lifecycle filmstrip, rapid-toggle stress, the live glass observer aggregator, and main-window native drag fail closed under `SCRIPT_KIT_NONINTERACTIVE=1`; pure imported analyzers and `classify-synthetic` remain available. The main-window inspector validates exact successful start/show lifecycle receipts. Every actual visual owner is mandatory release provenance. This protects the operator without changing the locked glass-motion calibration.

System clipboard reads are native operator-data access, even when a probe promises to restore the value. Flow multiline, Dictation History, and Conversation Hosts must reject noninteractive runs before output creation, `pbpaste`/`pbcopy`, or compiling a helper that archives every private `NSPasteboard` representation; never rely on a later `Driver.launch` guard. Every one of the fifteen `scripts/agentic/cons-flow-ux/*-probe.ts` workflow owners rejects noninteractive execution at its own entrypoint before deleting an existing authoritative runtime receipt, creating shared state or fixtures, hashing an application, observing pasteboard changes, launching a scenario child, or importing live AI credentials. Root-search visual stability, browser DOM/screenshot capture, AppKit window fixtures, Swift helper identity/compilation, global keyboard/pointer monitoring, glass contrast, and live smoke studies also fail before application startup, filesystem mutation, clipboard access, native subprocesses, capture, or backdrop takeover. Pure helper-key/interference/fixture analyzers, browser help, and smoke-study `--dry-run` remain available. The central agentic recipe orchestrator validates every child (including standalone navigator/vision delegation), and the DevTools dispatcher rejects activation, launch, profiling, start/show/open routes before delegation. Direct `xctrace` recording/export refuses while noninteractive; command inventories and help stay passive. Missing optional scenario owners must yield a typed, fail-closed receipt and must never prevent the other 126 agentic commands or `help --json` from loading.

The wrapper qualifies installed `sccache` against the pinned compiler, preserves semantic compiler wrappers, and uses repository-owned compiler/shader caches under `target-agent/shared`. Auto mode reports an unusable cache honestly; required caching fails rather than silently replacing a semantic wrapper or pretending to be enabled. **Every managed build forces `CARGO_INCREMENTAL=0` and Cargo build/dev/test incremental settings to `false`**, regardless of inherited environment defaults. Conflicting forced configuration and incremental rustflags are refused. Do not change the human watcher's incremental/profile defaults to enforce this agent-only policy. Dev UI dependencies intentionally stay optimized, correctness-test dependencies are unoptimized, and local docs-only Git commits do not invalidate the app harness; release/CI Git provenance remains exact.

Use `bun scripts/devtools/devtools.ts build-ops act app-build --artifact-out <new-reference.json>` (or `libtest-build` / `exporter-build`) for immutable artifacts, adding the features the actual task requires. Consumers use the returned `ArtifactReference` and verified manifest, never an mtime-selected binary, mutable named export, or hand-written path alias. An unchanged warm build reuses its exact verified publication. A fresh evidence directory, CLI-only edit, or different test filter does not require new binaries; retain and reuse current references. Discover the keep-set/prune input schemas, query their current revisions, and select only this task's authorized obsolete outputs. See the README's owned native workflow for complete commands, recovery, and proof limitations.

# AI Reliability Rules

Any work on an AI failure, recovery card, or engine transport (Quick AI, Flow
chat, Agent Chat) must follow `rules/AI_RELIABILITY.md`. The short version:

- Classify from the FACT the runtime stated, never from prose you formatted
  yourself. `classify_provider_failure` pattern-matches English and returns
  `Unknown` for anything it does not recognise.
- Carry the `AppFailureRecord`. Reducing it to its safe copy and re-classifying
  that copy later always downgrades to `Unknown`.
- Raw provider text, stderr, OS errors, and adapter internals stop at the
  diagnostic vault. Screens get `primary_message()`; logs get the code plus the
  diagnostic fingerprint.
- A recovery action a surface cannot perform is never rendered enabled — and a
  surface that forgets to install its recovery callback silently hides every
  useful button.
- A user Stop is cancellation, not an error.
- If `getElements` cannot see it, it is not proven. Project new shared AI
  elements into the element collector from the same source the renderer uses.

Focused checks are listed at the bottom of that file.

# Source Audit Test Policy

Source-audit tests (tests that `read_to_string`/`include_str!` app source and assert on its text) are decision locks, not behavior coverage. They are a scarce resource — do NOT mint one per feature pass.

Reality check: `tests/source_audit_inventory.md` is generated by `python3 -B tests/source_audit_inventory.py` and currently reports 2,806 reader sites across 409 of 504 Rust test files. Of those, 2,322 sites in 350 files resolve to `src/**`; another 48 sites in 30 files have dynamic targets the scanner cannot prove safe (the file categories can overlap). The ordinary-PR guard compares normalized per-file reader-site multisets against the exact base tree, so adding a source read inside a grandfathered file or swapping one target for another fails; new unresolved dynamic reads fail conservatively too. Separately, `tests/source_audit_ratchet.rs` has a shrink-only allowlist for `.matches(...).count()` / `.match_indices(...).count()` assertions; it is not a corpus-wide source-audit ratchet. The existing corpus is NOT precedent for writing more. New invariants climb the ladder below, and when a grandfathered audit blocks a legitimate refactor, apply the pruning rule instead of patching its strings.

Enforcement ladder — pick the highest rung that can express the invariant:

1. **Compiler/type system** — exhaustive `match` without a wildcard arm, newtypes for tokens, visibility. If the compiler can enforce it, do not write a test for it.
2. **Lints** — `#[deny]` attributes, clippy `disallowed-methods`/`disallowed-types` in `clippy.toml`.
3. **Behavior test** — `#[gpui::test]`/`TestAppContext`, or a unit test on the extracted logic.
4. **Runtime proof** — a devtools probe script under `scripts/agentic/` for window/focus/render behavior tests cannot reach.
5. **Source audit** — last resort, only for genuinely load-bearing architectural invariants (e.g. the footer blur trio) that no higher rung can express.

When a source audit is justified:

- Prefer asserting the **absence of a dangerous pattern** (e.g. no `_ =>` wildcard, no `cx.notify()` in a hot path) over the presence of exact formatted code.
- Scope assertions with a `function_body`-style structural helper, not whole-file substring search.
- NEVER assert exact occurrence counts of formatted source lines (`source.matches(...).count() == N`); enumerate the expected sites explicitly instead. `tests/source_audit_ratchet.rs` enforces this.
- Document in the test's doc comment WHY the invariant exists, so a failing assertion can be evaluated rather than blindly appeased.

Pruning rule: when a source audit fails on legitimate refactors (no behavior change) for the third time, do not patch the string again — rewrite it structurally, move it up the ladder, or delete it.

# Post-Task Checklist

After every task, before responding to the user:

- [ ] Run the smallest source, test, build, or runtime proof that can fail for the changed behavior.
- [ ] Use `./scripts/agentic/agent-cargo.sh` (not bare `cargo`) for any cargo invocation while `./dev.sh` may be running.
- [ ] Report any skipped verification and why it was skipped.

Read [MEMORIES.md](MEMORIES.md) first: standing decisions for this project.
