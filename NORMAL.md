# NORMAL.md — launcher behavior and evidence

Of 56 scenarios, **53 have at least one checked GPUI capture**. A capture can prove a highlighted row, dispatch or transition; it cannot prove a native effect that the evaluator forbids. The tables distinguish those cases.

## Run the checks

Use an immutable build with `owned-ui-evaluation`. Each run uses a fresh output directory and private fixture data. No operator desktop, system clipboard, live AI or native permission changes are required.

```bash
REF=.test-output/normal-proof.reference.json
SCRIPT_KIT_AGENT_MIN_FREE_GB=25 bun scripts/devtools/devtools.ts build-ops act app-build \
  --features owned-ui-evaluation --artifact-out "$REF"
bun scripts/agentic/normal-launcher-proof.ts basics "$REF" .test-output/normal-rc-01
bun scripts/agentic/normal-launcher-proof.ts all-owned "$REF" .test-output/normal-all-01
```

`basics` covers exact names, fast Return, prefix rebound, selected text, permission rows and launcher re-entry. Use it before a release candidate; it is a local command, not a newly dispatched CI workflow. `list` enumerates groups; pass a group in place of `all-owned` to reproduce a single case. `pack.json` records group completion. Each group’s `normal.json` correlates assertions with PNG and source-frame hashes, artifact identity and runtime cleanup.

- Captured build: `d1fbc02824b8122c10ac9e693ad04a5ce8ce5fcd72aab63ea943152fafe6cb45` (immutable manifest SHA-256).
- Reducer: `SCRIPT_KIT_AGENT_MIN_FREE_GB=25 ./scripts/agentic/agent-cargo.sh test -p sk-one-window`.
- [Local capture gallery](.notes/normal-launcher-evidence/index.html) when staged in this checkout. Includes original GPUI captures and a captioned sequence of those states, not a real-time desktop recording.

The [native run on macOS 15.1.1](.notes/normal-launcher-evidence/native-run.json) used the same executable, the ordinary main window and fresh private homes. Its local catalogue loaded 333 apps in 4.49 seconds; typing `Calculator` selected the installed app and offered **Open Calculator**, without launching it. The [unlocked tests](.notes/normal-launcher-evidence/unlocked-tests.json) pair AppKit’s live key-window state with WindowServer visibility and alpha for that exact process. These are state and log observations, not additional screenshots.

✅ Observed within the described test boundary · 🟡 Partial · ❌ Reproduced failure · ⬜ Unverified or missing.

## 1. Launching by name

A name is an instruction to open something, not a reason to ask a model what the name means.

| # | Action | Expected behavior | Evidence and limits |
|---|---|---|---|
| 1.1 | Type `superwhisper` (an installed app) with Jev off or down, press ↵ | The app is the first row, highlighted; ↵ says "Open superwhisper" and opens it | 🟡 `names` — The app is highlighted under Matches and the footer says Open superwhisper. Immediate Return dispatches that same app identity. The catalogue is seeded; activating the installed app is a native check. |
| 1.2 | Same, with Jev on and answering slowly (> 5 s) | The app keeps the highlight; Jev's late rows land below it | ✅ `abandoned`, `late` — The app owns Return before the service answers, through the five-second fallback and after the 6.5-second fixture response. A different question appears below the app. Leaving the query prevents either late response from changing or running it. |
| 1.3 | Type an app name and press ↵ within ~50 ms of the last key | ↵ opens the app, or waits and opens it; never "Ask the model" and never nothing | 🟡 `rapid` — The key dispatch returned 31 ms after the final-character event in this run, without waiting for settled search. The target was superwhisper. External activation was blocked; truly stale query generations still refuse rather than launching the wrong item. |
| 1.4 | Type `super`, then `superw…` when another app (`Superhuman`) owned ↵ at `super` | The exact match `superwhisper` still owns ↵ at the full name | ✅ `names` — Superhuman leads for super. Finishing superwhisper changes the winner to the exact name. The reducer also covers an earlier winner returning after a rival and an empty publication. |
| 1.5 | Paste a whole app name instead of typing it | Same result as typing | ✅ `paste` — A whole app name copied inside the test process replaces selected text in the search field. The highlighted app and Return label agree. This is text-field paste; empty-launcher paste has its separate subject shortcut. |
| 1.6 | Type with different case: `SuperWhisper`, `SUPERWHISPER` | Same result | ✅ `names` — SUPERWHISPER and SuperWhisper both select superwhisper. The selected action is Open superwhisper in both frames. |
| 1.7 | Backspace from `superwhisperx` to `superwhisper` | The app leads again | ✅ `names` — After adding an extra character and pressing Backspace, the corrected name takes Return again. The reducer separately checks that editing backward resets sentence history. |
| 1.8 | App whose name is also a script or a Chrome tab title | The app or the learned choice leads; the other is one ↓ away | ✅ `clean` — Slack the application leads Slack the script. Down selects the second row and changes Return from Open Slack to the script action. |
| 1.9 | First search after launch, while the index is still loading | When the names arrive, the best one takes the untouched highlight | ✅ `cold` — A controlled cold catalogue publishes superwhisper into an already-open query. The normal host publisher and reducer move the untouched highlight to the exact app, without another keystroke. This is not a scan of installed apps. |
| 1.10 | ↓ to a second row before results finish arriving | The row you moved to stays highlighted | ✅ `moved` — Moving the highlight before that same late publication preserves the chosen Return identity. The new application still joins the results. |
| 1.11 | Weak fuzzy prefix (`chr` for Google Chrome) | Chrome is listed; if Jev leads, Chrome is one ↓ away | ✅ `names` — The short query chr puts Google Chrome first. No trip through the model is required. |
| 1.12 | A sentence learned from an earlier run (`open notes`) | The learned row leads without hiding the app of the same name | 🟡 `learned` — A stored sentence leads with its learned command. A separate reducer test verifies that an application with the same display title remains reachable; the collision itself was not filmed. |

## 2. Acting on what's selected or copied

The subject tab supplies the missing object in “Translate to French.” A sentence that supplies its own object should not borrow yours.

| # | Action | Expected behavior | Evidence and limits |
|---|---|---|---|
| 2.1 | Select "how are you?", type `Translate to French`, ↵ | The first row is "Translate to French · Selected text"; ↵ sends the words and the selection to the model in one turn | 🟡 `selected` — Translate to French is the selected-text action. At the test adapter, the two received blocks match the instruction and the exact selection how are you?. The reply is fixture text, not an assessment of French translation quality or native selection capture. |
| 2.2 | Same with `translate this to French`, `summarize`, `please fix this`, `proofread` | Same: the selection goes with the words | 🟡 `wording` — Whole instructions, including summarize, proofread and please fix this, take Return for the selected text. The menu was captured for each wording; the delivery check uses the representative translation case. |
| 2.3 | Selection showing, type `translate hello to French` | No selection is attached; normal matches and Jev | ✅ `clean` — Adding an explicit object in translate hello to French leaves the selection action out of the results. Nothing is sent while typing. |
| 2.4 | Selection showing, type an app name (`Slack`) | Slack opens; the selection is not sent anywhere | 🟡 `clean` — With a selection still showing, Slack chooses the app rather than a text action. The public result is the launch target, not macOS switching applications. |
| 2.5 | Selection showing, type `make this shorter`, `fix grammar` | Should work on the selection | ✅ `wording` — Make this shorter, turn this into a list and fix grammar each produce a selected-text action. Unrelated instructions such as make coffee and fix grammar in my email are negative controls in the reducer. |
| 2.6 | Copied text < 2 min old, `translate to Spanish` | Works on the copy | 🟡 `copied` — After selecting Copied text, translate to Spanish sends Good morning and the instruction together to the owned adapter. No system clipboard or live translation service is needed for this evidence. |
| 2.7 | Copied text > 2 min old | No Copied tab; the words go to the model alone | 🟡 `expired` — A copy older than two minutes is absent after opening the launcher, and the text instruction has no copied-text action. No real clipboard monitoring or subsequent live turn was tested. |
| 2.8 | ⌘↵ with nothing typed and a selection showing | A clean chat; nothing attached | ✅ `clean` — Command-Return on an empty input opens Chat with zero staged parts and no submitted turn, even with a selected-text tab. This exercises the actual shortcut handler as well as the reducer contract. |
| 2.9 | Front window tab only, `translate to French` | Nothing is attached; normal matches | ✅ `expired`, `window` — With Front window selected, translate to French is not offered as an instruction about the window title. An expired-copy fixture also checks the no-text-subject case. |
| 2.10 | The model's reply to a selection: "Paste it back" | Replaces the selection in the original app (needs Accessibility) | ⬜ No verified action currently replaces the original selection with the model reply. Copy it is not equivalent. This needs a target bound to the original app, editable field and selection, plus refusal if any of them changed. No paste into another app was attempted. |
| 2.11 | Selection showing, type `translate` (Apple's Translate app exists) | The selection reading leads; the Translate app is one ↓ away | ✅ `clean` — Translate with a selection leads with the instruction. One Down reaches the Translate app, whose Return label is Open Translate. |
| 2.12 | Selection showing, type a script's name that starts with a verb (`Summarize Page`) | The script stays reachable; Enter does what the top row says | 🟡 `clean` — Summarize Page still finds the exact script while a selection is present. The selected target is a script, not Ask the model; script execution is outside the owned renderer. |

## 3. Jev's states

Local results, a pending service call and a late answer can share one list without changing what Return does unexpectedly.

| # | Action | Expected behavior | Evidence and limits |
|---|---|---|---|
| 3.1 | Jev off (no remote readings) | Stand-in rows ("Ask the model", "Add it to today's note") sit below real matches | ✅ `names` — An exact local app match takes Return even with no usable model reading. Local names do not wait for a provider response. |
| 3.2 | Jev down/offline | Same, plus "Ask Jev again" | ✅ `shortcuts` — With no useful reading, the three stand-ins are Ask the model, Ask Jev again and Add it to today’s note. Command-3 dispatches the note action. |
| 3.3 | Jev answers after ↵ was pressed on its empty place | Runs the top reading, or asks once when two are close | ✅ `waiting` — With no local match and Return unarmed, pressing Return during the pending read sends nothing immediately. One definite delayed answer causes exactly one turn at the mock adapter. The reducer separately covers an ambiguous answer requiring confirmation. |
| 3.4 | Jev answers twice for the same words | The highlighted reading never swaps | ✅ `late` — The test service delivers two different answers for the same request. After the first, the selected reading is Ask about superwhisper. The duplicate response is received but cannot change its label, highlight or target. A redundant app launch is filtered separately. |
| 3.5 | Words that are launcher syntax (`@`, `/`, `;todo`) | Jev isn't asked | ✅ `syntax` — Inserting @, /, ;todo and todo; buy milk activates local syntax. The host’s Jev request counter stays unchanged across the debounce interval for each complete input. |

## 4. Setup and permissions

Setup belongs in the ordinary launcher list. macOS, not the row itself, decides whether access was granted.

| # | Action | Expected behavior | Evidence and limits |
|---|---|---|---|
| 4.1 | Fresh install, Accessibility and Screen Recording off | The window shows; Needs setup lists Accessibility (Required), Screen Recording (Recommended), then "Continue without them" | ✅ `permissions` / native — In a fresh private home with native privacy access restricted, the launcher showed a 750 × 480 pt panel. The normal list included Accessibility, Screen Recording and Continue without them in that order, and Return offered Allow Accessibility. This checks first-open UI, not a TCC grant. |
| 4.2 | ↵ on Accessibility | macOS asks, or System Settings / the Permission Assistant opens; the line says what to switch on | 🟡 `permissionEntry` — Return reaches the Accessibility grant operation, which the owned policy refuses before touching macOS. Neither the actual permission panel nor a successful grant has been recorded. |
| 4.3 | Switch it on in System Settings, come back | The row disappears within ~2 s | 🟡 `changes` — Changing the owned detector result removes the Accessibility row through the regular two-second polling path. This does not establish that macOS prompted, opened the intended System Settings pane or applied a real grant. |
| 4.4 | "Continue without them" | The rows go; ⌘Z brings them back; a relaunch doesn't bring them back or remind at startup | 🟡 `permissions` — Continue without them removes the pending rows; Command-Z restores them. The capture covers the choice and its inverse in one session, not an installed-app relaunch. |
| 4.5 | A permission that was on is revoked later | It leads again (unless the user already went on without it) | 🟡 `changes` — An allowed-to-denied detector transition re-pins Accessibility without typing or reopening setup. Native revocation and TCC caching still require a disposable Mac. |
| 4.6 | Subject tabs visible with setup rows | Setup leads; the subject panel's shading starts below it | ✅ `permissions` — Setup is above the shaded subject actions, under the usual input and tabs. Allow Accessibility—not the first action about the selection—owns Return. |
| 4.7 | Scripts-only home with setup missing | Setup still leads | ✅ `personal` — The actual scripts-only home rule hides the tabs while retaining Needs setup. Undo restores the standard home. |
| 4.8 | "Set Up Permissions" with everything on | The line says "Every permission is on" | ✅ `allowed`, `settings` — When all five detector statuses are granted, Set Up Permissions leaves the launcher in place and reports Every permission is on. Unknown is not treated as granted. |
| 4.9 | "Set Up Permissions" with something off | Every permission is listed with its state until "Continue without them" | ✅ `allowed`, `settings` — Set Up Permissions exposes all five entries in the normal list. The focused row carries the explanatory state; this is not a simultaneous five-status dashboard or proof of a real permission grant. |
| 4.10 | bun missing as well | "bun is not installed" leads Needs setup | ✅ `home` — With bun missing the first row offers Install from bun.sh. The isolated window cannot launch a browser; the destination opening is unverified. |
| 4.11 | Screen Recording granted but macOS holds it until relaunch | The row says to press ⌘R to restart | 🟡 `stuck` — Screen Recording still being reported denied after a recorded request produces the restart hint. No real grant, app restart or TCC reset was performed. |

## 5. The window itself

Knowing which action a window dispatched is different from seeing macOS bring the correct window forward.

| # | Action | Expected behavior | Evidence and limits |
|---|---|---|---|
| 5.1 | Hotkey show → type → ↵ → hotkey show again | Fresh, empty input; highlight on the first row | 🟡 `restoreHome` — The normal outside-shortcut handler returns from Chat to the empty launcher. A hidden-window frame cannot establish the global hotkey, visible focus handoff or first composited frame after an OS hide. |
| 5.2 | Rapid hotkey toggling | No stuck alpha, no lost focus | 🟡 Native focus passed — On the unlocked Mac, three hide → show pairs (11, 55 and 10 ms between requests) each settled on the same 750 × 480 pt panel, visible at alpha 1 and key in AppKit. Four app-local shortcut taps alternated shown/hidden; a 51 ms double tap opened Today with focus. The main shortcut was registered, but no physical/global keystroke was injected, and the samples do not measure every fade frame. |
| 5.3 | Esc with text, Esc empty | First clears/backs one step, then hides | ✅ `navigation` / native — With Calculator typed, a scoped Escape cleared the input and the panel stayed on-screen. A second Escape on the empty input took it off-screen and released focus. |
| 5.4 | Results arrive while typing | The input never moves; the window height never changes | ✅ `navigation` — The measured input position and launcher height agree before and after typing and search updates. These are real off-screen GPUI bounds and frames, not a proof of macOS window animation. |
| 5.5 | Click a row / double-click | Click highlights, second click runs | 🟡 `pointer` — A scoped GPUI click on the unfocused app row selects it without dispatch. The second click dispatches that row’s identity. Native double-click cadence was not measured. |
| 5.6 | ⌘1–3 | Run Jev's rows in place | 🟡 `shortcuts` — The three slot actions are present. Command-3 opens the Day Page and appends the actual typed sentence to the test note. Per-slot reducer checks supplement this; one native shortcut capture is not proof of all three. |
| 5.7 | ↑ on the empty input | Puts the last run in play | ✅ `history` — Up from the first row on empty input selects Last run without issuing a search. This selects a subject tab; Space is the separate staging action. |

## 6. Everyday features

Scripts, notes, clipboard history and reversible actions still need to behave like everyday launcher features.

| # | Action | Expected behavior | Evidence and limits |
|---|---|---|---|
| 6.1 | Run a script by name | It runs; its prompt opens under the same input; Esc goes back | 🟡 `script` / native — Return on the exact source ID ran a throwaway TypeScript script. Its child wrote a private start marker and opened a two-choice `arg` prompt in the same native window. Escape ended the prompt with exit code 0. The unlocked run confirmed the panel was off-screen afterward, not visibly back on the launcher. |
| 6.2 | Save a new script | It shows in search without a restart | ✅ `watch` — A TypeScript file is saved into a new private plugin directory. A real filesystem event reaches ScriptWatcher, the script parser reads the file, and a fresh search in the same running window finds it. No command triggers a manual refresh. |
| 6.3 | A script throws | The line says so; ⌘↵ asks the model about it | ❌ Native, reproduced unlocked — A real script ran from its exact row in a visible, focused launcher and exited with code 1. `ScriptError` staged the script and error report in an unsent chat, but the following `ScriptExit` reset and hid the window. The chat did not survive to ask the question. The `failure` fixture captures only the first event; it is not proof of recovery after process exit. |
| 6.4 | Snippet expansion with Accessibility on/off | Expands / is copied instead, and the line says why | ⬜ Native snippet expansion into another app has not been recorded with Accessibility on and off. The setup row explains the missing permission; that message alone is not proof that another app received—or did not receive—text. |
| 6.5 | Quit / Empty Trash | Waits 8 s in the line; ⌘Z stops it | 🟡 `hold` — Quit enters the eight-second hold and Command-Z cancels it. No destructive action was allowed to fire. The live Empty Trash and shutdown paths were not exercised. |
| 6.6 | Reversible action (move note to trash) | Happens at once; ⌘Z undoes once | 🟡 `trash` — The note leaves its canonical Markdown path and Command-Z restores the file and contents. Double undo and obsolete deletion receipts are refused. The move is not immediate: the repository’s note-action contract still specifies an eight-second hold before trashing. |
| 6.7 | Notes hotkey | Opens today's page | 🟡 `today` — Today opens the Day Page editor in the same owned main window. Global Notes hotkey delivery is a separate native check. |
| 6.8 | Clipboard history search | Finds recent copies, Enter pastes | 🟡 `clips` — Filtering three seeded clipboard entries to release notes selects Omega release notes and shows its preview. A nonmatching query produces no choices. Returning it to a real receiving app was not tested. |
| 6.9 | Personal launcher rule ("scripts-only home") | Applies, and ⌘Z undoes it | ✅ `personal` — A spoken-form launcher rule applies scripts-only home to the running launcher. Command-Z removes it and the subject tabs return. |

## What remains

- **Target-bound paste-back (2.10).** Copying a reply is not replacing the original selection. A native test must verify app, window, editable element, range and original text; moving to another field must refuse rather than paste into it.
- **Script error handoff (6.3).** Preserve the failure notice and unsent chat when the child exits. The enclosing prompt-handler span also includes raw script stderr alongside the fingerprint; share only sanitized observations.
- **Native boundaries.** App-side rapid toggling and settled native focus are verified on the unlocked Mac. Physical shortcut delivery, external app activation and edits to an external field remain unverified. These runs did not change TCC permissions. Accessibility being off prevents the background snippet trigger from observing typing; that is distinct from copying text on explicit request.
- **Note-trash timing (6.6).** Undo is implemented and verified against the original file and deletion receipt. The Notes contract in `AGENTS.md` still requires the eight-second hold. Immediate deletion is not claimed.
- **Release qualification.** A green `all-owned` result is not a green installed-macOS qualification. Do not infer native effects or real model output from the fixture receipts.
