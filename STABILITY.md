# Stability

**Stability is Script Kit's first design principle. What you aimed at is what runs.**

A launcher is used by feel: type a few letters, glance, press ↓ ↓ ↵. That only works if the list
holds still between the glance and the key press. When a row is replaced a few milliseconds after
it painted, it isn't just ugly. It can run a command the user never chose. A list that sometimes
runs the wrong thing can't be used without looking at every row, and then it is no longer a
launcher.

This document is the contract for the main list. It covers every row the list can show, the
invariants those rows must keep, where the code enforces them today, the known gaps, and how to
prove each invariant. [POLISH.md §2](POLISH.md) ("nothing moves that the user didn't move") is
the visual half of this principle. [NO_CLS.md](NO_CLS.md) covers the header between views. This
document covers what happens inside the list while you type and act.

## Verification boundary

A passing reducer test and a passing input-to-dispatch journey answer different questions. The
`sk-one-window` stability properties exercise old-prefix rejection, same-clock arrivals and
Down/Enter on the original three names. `scripts/agentic/one-window/aim.ts` goes further: it
types into the hidden production launcher, records the painted target, completes the cold app
catalogue, then compares the actual dispatch key and content fingerprint. A refused capture,
a changed target, or a request without a completed effect is not successful activation.

The first runtime comparison found a failure the shortlist tests did not: although the top three
names stayed put, adding **See all results** inserted a fourth row above Jev. The reducer now
has a separate regression for the whole committed layout, including headings, Jev places and
fallbacks. A hidden cold-catalogue replay of `chat` also caught an already offered Google AI
fallback disappearing when Jev went offline, and a dim stand-in still quoting `ch`. The local
template now follows the live words, a stale press cannot queue a different future answer, and
an already committed valid fallback is not deduplicated retroactively. Enter, Down/Enter, an
agent pick, a pointer click at the original point, and a fresh ⌘3 have each been exercised across
a controlled catalogue completion. None of those checks alone qualifies every provider, timing,
view or native host. In particular, the implicit file
provider can warm a cache without publishing visible rows; a folder in a video does not by
itself identify which provider caused a replacement.

A highlighted offline action keeps its caption while the next reading is pending. For example,
adding a trailing space to `slack` leaves **Ask the model: “slack”** in place, but Return is
disabled until the reading is current. `getState.oneWindow.enter.blocked` is `staleReading`
and the footer control is not selectable. A Return key event delivered to the hidden GPUI
handler in this state records `refused / stale_reading`, not a pending confirmation. The
`stale-offline-caption` chapter delays the owned offline reply for the exact trailing-space query
so that both the disabled interval and the fresh reply are observable; the normal input and
footer handlers stay in use. It checks the capsule and its semantic control, and the owned
`check-stale-return.ts` probe checks the refusal after a different reply arrives.

`getElements` on `list:results` includes `content.listFrame`: the committed words' private
fingerprint, result revision, highlighted semantic key and stale flag. Compare the fingerprint
with `input:filter.content.value.fingerprint` **in the same frame**, not with an unsalted hash
computed outside the app. Result rows report `statusKind: current|stale`.

## The failure we are fixing

The failure was reported from a screen recording of typing `chat` into the main input. The
table below describes that report, not a claim that a particular provider produced it. The
owned replay above reproduces the stale quoted words and late-row hazards using synthetic sources:

| Moment | Input | Matches (top 3) | Count | Jev / fallback row |
|---|---|---|---|---|
| empty | | default sections | | |
| mid-typing | `chat` | ChatGPT · Chagos · Script Kit GPUI | See all 43 results | Ask the model: "cha" |
| settled | `chat` | ChatGPT · chat (folder) · chat (folder) | See all 37 results | Ask the model: "chat" |

Three separate problems show in that table:

1. **The list was built for older words than the input shows.** The input already read `chat`
   while the rows, the count and "Ask the model" were for `cha`.
2. **Rows the user could see were replaced.** When the file results for `chat` landed, they
   replaced rows 2 and 3 in place. A ↓ ↵ aimed at "Chagos" would have run a folder named "chat".
3. **A count shrank while the words only grew.** 43 → 37 tells the user the list is unsettled.

## Invariants

Each invariant can be checked on every frame. "Between key presses" means from one user action
(a typed character, an arrow, a paste, a pointer movement, a click) to the next.

**S1. One set of words.** Every painted list was built for the words the input shows now. A list
built for other words is never painted as current. If it has to show at all, it is visibly stale
and owns nothing: no ↵, no ⌘ digit, no click. Any row that quotes the words ("Ask the model:
"…"", "Use "…" with…") quotes the input's words.

**S2. Rank on a key press, append on arrival.** Between key presses, a row painted for the current
words keeps its place and its identity. It doesn't move, it isn't replaced, and it doesn't
disappear. Late results only fill places that were reserved and painted empty (Jev's places), or
append below the last painted row, or go behind "See all". A better late result takes its ranked place on the next change to the input or when the user
opens every result. A navigation key is not permission to replace the row being counted toward.

**S3. The highlight follows identity, never position.** Whatever arrives, the highlight stays on
the same row (the same key). The only exception is when that row genuinely has to go, for example
a staged message that was sent. Then Enter is guarded so a press meant for the old row runs
nothing.

**S4. Nothing is inserted above the highlight.** After the user moves the highlight, no row
appears above it until they type again. Counted presses (↓ ↓ ↵) land on the row they counted.

**S5. An action runs what was painted.** Every Enter, click, ⌘ digit and agent pick acts on the
exact row, or is refused. If what's under the highlight changed without a user action,
the press runs the row the user saw or nothing, never the new row at the old position. Today this
is the 400 ms Enter guard (`ENTER_GUARD_MS`) and the 300 ms ⌘ digit arming (`ROW_ARM_MS`).

**S6. The pointer only selects when it moves.** Rows sliding under a still pointer never move the
highlight. Only real pointer movement does.

**S7. ↵ says what Enter does, and never goes back.** While a sentence is typed forward, ↵'s label
changes only when what Enter runs truly changes, and it never returns to an earlier label
(`sk_one_window::steady`). Jev's reading names ↵ only after the keys pause (`READING_SETTLE_MS`,
200 ms).

**S8. The geometry is fixed.** One window height, a header first in every list, 44 pt rows, Jev's
first place always drawn while there's text. Text inside a fixed place may change. The number of
places above the highlight may not. For the same words, a count never shrinks.

**S9. Every source declares when it arrives.** Each row source is either *synchronous* (it paints
in the same frame as the key press) or *late* (append-only after the first paint, or cache-warming
only). New sources must declare which one before they can publish into the main list.

**S10. If an agent can't observe it, it isn't proven.** `getElements` exposes the words each frame
was built for, the list revision, each row's stable key, the highlighted key, and whether a row
is stale. All of these come from the same source the renderer uses.

## Baseline architecture and changes

**The reducer** (`crates/sk-one-window`, no GPUI, no clock) owns the list rules:

- `list.rs`: `ListState` (names, pinned rows, Jev's places, the highlight) and `JevSlots`. Jev's
  readings are tied to their words (`Event::Jev { text, .. }` is dropped when the words have
  moved on), go stale when the input changes, keep the highlighted row on assignment, and hand a
  replaced row's ⌘ digit to the old row for `ROW_ARM_MS`.
- `window.rs`: `handle` applies every event. `keep_focus` puts the highlight back on the same row
  key after any non-user arrival for the same words. `first_names` lets the first search results
  for new words take an untouched highlight.
- `window/text.rs`: `refresh_rows` assembles names, the staged subject's rows, the open-tab
  promotion, "See all", and fallbacks, then truncates to `MAX_MATCHES` (3).
- `steady.rs` (↵ label), `enter.rs` (Enter guard), `contract.rs` (all timing and size values).

**The host** (`src/one_window/**`, `src/app_impl/**`) connects the reducer to `ScriptListApp`:

- `src/app_impl/filter_input_updates.rs`: `queue_filter_compute` commits reducer-owned local
  names in the input event. Other queries can use `FILTER_COMPUTE_DEFER` (16 ms); structural
  flips and root-scope changes compute immediately. Provider work is still asynchronous.
- `src/main_sections/root_search_store.rs`: query stamps (lifetime, revision, scope revision),
  per-provider generations and terminal states (`StaleDiscarded`, `Cancelled`, …). Late provider
  work for an old query is fenced here.
- `src/one_window/host.rs`: `one_window_list` turns the computed results into `Event::Names` /
  `Event::Suggested` and lays out the reducer's list. `one_window_follow_host_selection` mirrors
  host highlight changes into the reducer.
- `src/render_script_list/mod.rs`: paints rows, dims stale intent rows
  (`OPACITY_STALE_ROW`), and wires hover, mouse-move and click handlers.

## Every row source

`src/scripts/main_menu_rows.rs` classifies every `SearchResult` in an exhaustive match before publishing it. `getElements` exposes `content.sourceTiming`: `inputTurn`, `cachedOrLate`, or `reservedReading`. This is a source capability, not a stopwatch: a warm catalogue can supply the first frame and refresh later. Async workers also declare whether their completion may publish or only warm a cache.

| Source | Where | Timing | Rule it must follow |
|---|---|---|---|
| Setup rows ("Needs setup") | reducer `suggested`, `setup.rs` | sync on show | Lead the empty list. Take only an untouched highlight. |
| Subject tab panel | `window/subject_tabs.rs` | sync; tab content can update late | Page changes reset the highlight only if untouched. |
| Pinned / suggested (empty input) | host → `Event::Pinned` / `Suggested` | sync, settings may load late | Late settings change the implicit top only, never a chosen row. |
| Scripts, scriptlets, skills, flows and script issues | catalogue, `scripts/grouping` | cached or late | Rank the current snapshot on the key press; a refreshed catalogue does not get to replace an offered row. |
| Built-ins | built-in registry | input turn | Paint local hits without waiting for an async source. |
| Apps | app catalogue (`MAIN_MENU_RESULT_CACHE_APPS_LOADED_KEY`) | cached or late; the aim matrix releases a held catalogue | Append-only once painted. |
| Files | root file work | late | Append below / "See all"; never replace a painted match (S2). |
| Windows (`windows:`), window icons | `root_search_store` | cached or late; `publisher-orders` | Append-only. |
| Brain lexical / semantic | `root_search_store` | late | Append-only. |
| Passive providers: tabs, history, notes, todos, clipboard, dictation, conversations | `RootProviderCoordinator`, `root_passive_frame` | late, generation-fenced | Append-only. A frozen passive frame per query. |
| Open browser tab promotion | `refresh_rows` | with names | Must not move a painted row (see G4). |
| Learned, saved, offered rows | `one_window_more_names` (`learns.rs`) | sync | Paint in the key-press frame. |
| Staged subject actions / subject reading | `refresh_rows`, `SubjectPage::reading` | sync | Paint in the key-press frame. |
| Calculator | `MainMenuRowSubject::Calculator` | input turn; `eligibility-calculator` | First Return shows the answer. Only an explicit action in the answer copies it. |
| “See all results” | `one_window_list`, `list.rs` | local handoff to a changing result set | Fixed place. No provisional N: live sources can publish again for the same words (S8). |
| Fallbacks ("Use "…" with…") | `refresh_rows` | sync | Quote the input's words (S1). |
| Jev's three places | `JevSlots` | late (remote) | Tied to words. Fill reserved places. Stale rows own nothing. |
| Jev stand-ins / down rows | `down_rows`, `stand_in_rows` | when Jev fails | Quote the input's words. Keep the highlighted row. |
| Ledger / own lists | `one_window_ledger_list`, `one_window_own_list` | sync | Same invariants as the main list. |

## Regression scenarios (G1–G8)

These are failure modes, not interchangeable proofs. Source admission, the painted choice and the completed action each need their own witness.

- **G1. A reply for older words.** `Event::Names { text, rows }`, `Jev` and `JevDown` reject other words before advancing the reducer's clock. A cache rebuild is not typing. Check committed words and stale flags in the same frame as the editable words and chips; a stale shortcut must not queue a future answer.
- **G2. A publication shares a clock tick with navigation.** `keep_focus` restores a chosen row by identity, including for a provider event delivered at the same logical time. `tests/properties/stability.rs` interleaves names, Jev and navigation; the aim journey checks Down/Enter against the original frame.
- **G3. Late names displace the shortlist.** Keep already offered identities; admit other matches into free places, after the committed groups or behind “See all”. Compare positions as well as IDs so a new heading cannot move the target.
- **G4. An open-tab promotion wins an occupied position.** Promote when the words change or when the user opens the complete results—not as a substitute for an already offered name.
- **G5. A retained binding is no longer available.** The host tracks retired keys separately from the painted payload. A deactivated name may explain what happened but cannot dispatch using an ordinal or a newer payload.
- **G6. A publication acts like a deliberate choice.** Host reconciliation and user movement have distinct origins. An automatic candidate never offered by the renderer is not a user choice. In All results, withdrawing a displayed anchor must leave Return inert. Test both a removed tab and a removed note; then deliberately select a surviving row as a positive control.
- **G7. A stationary pointer changes the highlight.** Bind the point's row identity on real motion, not layout hover. Test both orders: pointer-down → publication → up, and motion → withdrawal/replacement → down. At the original point a same-coordinate event does not re-arm a replacement, even if its text is identical. After genuine motion a new target can be chosen. For a scrollbar, use real painted track/thumb geometry and actual viewport movement; two identical state reads alone do not prove the animation has settled.
- **G8. A count shrinks.** The live handoff uses a stable “See all results” label instead of claiming a final total. Opening it does not freeze the available sources.

## The other model's suggestions, applied here

| Suggestion | Here |
|---|---|
| Bind "Ask the model: {query}" to the live input | Yes. This is S1, fixed at the source by G1: names carry their words, and quoted words always come from the input. |
| Append or reserve for late providers | S2: rank on a key press, append on arrival. The shortlist and Jev places use committed identities. |
| Debounce the late swap by 50–80 ms | No. A delay makes the swap later, not safer. With S2 there's no swap to delay. |
| Drop stale frames with a query id / cancellation | Query stamps and provider generations reject obsolete work, including A → B → A. The reducer separately checks the words on `Names` and Jev replies. |
| Lock the highlight and everything above it | Partly exists (`keep_focus`, Enter guard, ⌘ digit arming). S3–S5 make it complete. G2 and G6 are the holes. |

## Verification

Each invariant gets checks at the highest rung of the ladder in AGENTS.md that can express it.

1. **Reducer properties (no GPUI).** Add `crates/sk-one-window/tests/properties/stability.rs`. It
   generates random edits and backspaces, arrows, semantic selections, current/expired names and Jev answers, pins, suggestions, failures and clock ticks. It probes Return and numbered shortcuts on a fork of the exact frame so a successful action does not terminate the rest of the trace. Complementary properties, targeted regressions and real-pointer journeys test:
   - a non-user event never changes the highlighted row's key (S3);
   - between key presses, the painted rows at and above the highlight are unchanged, and later
     rows only append (S2, S4);
   - results for words other than the current ones change nothing (S1);
   - quoted words always equal the input's (S1);
   - Enter within the guard after an unrequested change runs nothing, and otherwise runs the row
     painted under the highlight (S5);
   - ↵ never returns to an earlier label (S7, extending
     `the_enter_button_never_flickers_while_a_sentence_is_typed`);
   - the full-results handoff retains its place and has no fluctuating total (S8).

   Run with `./scripts/agentic/agent-cargo.sh test -p sk-one-window`.
2. **Host boundary.** `an_older_host_rebuild_is_not_typing_or_a_selection` and `a_stale_jev_row_never_runs` live alongside the app's Enter-button tests. The owned provider/shortcut journeys also exercise the real host: an old prefix does not step the input back, a publication isn't an implicit selection, and a stale shortcut cannot run the eventual answer (G1, G5, G6). The app binary's unit-test harness is separate from `cargo test --lib`.
3. **The aim test (runtime, owned evaluator).** This is the check that proves the principle. A
   scripted user replays the `chat` sequence using controlled-delay fixture providers (as
   `SCRIPT_KIT_ROOT_FILE_SEARCH_TEST_PROVIDER` with `delayMs` already allows). It types at 30, 60 and
   120 ms per key, then acts on what a *frame* showed. It waits a human reaction time (150–250 ms)
   after that frame, presses ↓ / ↵ / ⌘ digit / click, and asserts the row that ran is the row that
   frame showed. `scripts/agentic/one-window/aim.ts` also exercises semantic `select` and compares
   the actual completed dispatch fingerprint (or the opened note for ⌘3). For `chat`, `timed` uses the
   `main.launcher-cold` fixture control `typeChatAtCadence` (`family: oneWindow`, `intervalMs`: 30, 60 or 120).
   It sends only c/h/a/t through the ordinary guarded GPUI dispatcher into that hidden launcher's focused
   input. Each key must find the same window and launcher, its expected prefix, and the caret at its end.
   The sender uses one monotonic schedule; the receipt records scheduled, submitted, pre-delivery and
   acknowledged times. Both actual send and delivery intervals must qualify; an RPC round trip or a
   requested deadline is not a delivered key. This measures owned GPUI input, not OS keyboard latency.
   Cadence is qualified before any aim, provider release or activation; at most three typing-only preparations on fresh mounts are permitted and every observed gap is recorded. A missed reaction window, refused activation or wrong action is never retried as a timing sample. For ⌘3 it first exposes the actual numbered action by normal navigation if necessary, with a different row highlighted. `sampled-video` keeps
   completed frame images for visual review; its observation overhead is not a latency benchmark. The
   unpaced empty-place replay checks the original aim as the remaining providers settle, saves its
   still, and compares the complete row bindings and target generation to one final observation
   before a single Return. It does not reuse a refused activation. The aim check grades every frame for S1 (the frame's words equal the input's), S2/S4
   (no painted row moved or was replaced between key presses) and S3 (the highlighted key is
   stable).
   The retained-image limit can split a long movie into labelled windows. Each window observes
   its own replay from step zero, including completed frames without images. A returned label or
   movement must be graded in that same lifetime, never by splicing two provider histories. For a
   chat with follow-up actions, the fixed content start is the painted transcript: the following
   heading must meet its bottom and the actual first action must meet that heading.
4. **Existing probes to fold in.** These already measure parts of this:
   - `scripts/agentic/stability-cls-probe.ts` (no late republish inside the fold)
   - `root-search-frame-stability.ts`, `root-search-visual-stability.ts`
   - `root-passive-frame-stability.ts`, `root-source-filter-stability.ts`
   - `launcher-selection-stability-probe.ts`, `main-menu-focus-flicker.ts`
   - `root-typing-lag-benchmark.ts`, and `scripts/agentic/one-window-frames.ts` with its chapters

   `root-search-frame-stability` proves controlled global Files cache warming and stable semantic samples (including a negative control); it does not observe every native frame. The launcher-selection provider schedules test admissions, query retirement, hover/scroll, anchor removal and dispatch in the hidden app. The passive-frame and source-filter session probes cover source-specific metadata and picker ownership. CLS and focus-flicker sample visible lists, selection and window lifetime; the typing benchmark measures grouping/search/log latency, not the identity actually dispatched. The native visual probe has separate screen/input permissions. Keep those diagnostic routes; do not duplicate their session/desktop launches in the default gate. `one-window/run.sh` requires the reducer, chapter movies, typing/fast/views stress, the 15-way aim matrix and semantic tab bindings for unfiltered qualification.
5. **Observability (S10).** `getElements` projects the committed words' length and private fingerprint, list revision, selected semantic key, source timing and stale/disabled flags. The owned evaluator joins those controls to paint bounds and the executed key/content fingerprint. A cached search observation behind a hosted view does not authorize its old rows.

## Decisions

1. **Where do better late results go?** Recommended: append below for the current words and rank
   at the next key press (S2). The alternative, letting late results re-rank during a short window
   before the eye settles, gives better first results but brings back the swap.
2. **What paints while the list is still being computed?** Recommended: compute local names in
   the key-press frame (POLISH.md's ≤5 ms rule), so a list for older words almost never exists. If
   it does, keep the previous frame visibly stale and owning nothing, rather than painting it as
   current.
3. **Can late sources enter the top 3 at all for the same words?** Recommended: only into places
   still empty. Otherwise they go below and behind "See all".
4. **Counts while sources are in flight.** Show “See all results” without a number. A live source can reopen even after a particular batch has settled; the full list, not a fluctuating label, shows what is available.

## Order of work

1. **Evidence.** Add the S10 projections and build the aim test with fixture providers. Reproduce
   the `chat` failure and confirm or rule out G1–G8.
2. **Reducer.** Tag names with their words and never step the words back. Make painted rows
   append-only between key presses. Keep the highlight by identity on every path. Prove each fix
   in the property suite first.
3. **Host.** Declare each source's timing (S9). Remove position-moving promotions (G4). Stop
   mirroring publications as user selections (G6). Select on hover only after real pointer
   movement (G7).
4. **Gate.** Make the reducer suite and the aim test required, and fold the existing probes in.
5. **Docs.** Point AGENTS.md ("One Window, Intent First") and POLISH.md §2 at this document.
