# Flows: the Script Kit GPUI agent roster

Flows are disabled by the owner; these files document area ownership, not
dispatch instructions. Follow the current root `AGENTS.md` and do not execute
`md flows/...` routes.

Migrated from the retired imps/ fleet (codex-imps runtime) on 2026-07-04.

## App-independent domain ownership

- `crates/sk-one-window/src/shortcut.rs` owns switching between recording and assignment inspection without submitting keys. `src/one_window/shortcut_view.rs` adapts that rule to the shared main list and preserves the recorded chord.

- `crates/sk-one-window/src/{display,display_code,play}.rs` own local display recognition, bounded data, timer/game state and tree structure without GPUI. `src/components/display_preview.rs` renders them with shared theme values; tree-connector spacing belongs inside the subtree, not on its joining bar.

- `crates/sk-personal` owns versioned changes, requests, recovery and the local authoring API. `crates/sk-one-window/src/personal.rs` and `window/subject_tabs.rs` own native roles, action order and dispatch; `src/one_window/personal_rules.rs` is the app adapter.
- `crates/sk-one-window/src/font_preference{.rs,/change.rs}` owns the offline font reading and guarded setting change. The main-window host and MCP settings helper are adapters; the `personal_settings` domain test runs the real helper without linking GPUI.
- `crates/sk-color/src/alpha.rs` owns authored alpha bytes, normalized opacity
  quantization, RGB packing, and their unit and compile-fail contracts.
  `src/theme/alpha.rs` and `src/theme/types.rs` preserve the app imports.

- `crates/sk-protocol/src/ascii_search.rs` owns shared ASCII case folding,
  word-boundary/exact matching, fuzzy subsequence indices, and their pure
  launcher-search regressions. `src/scripts/search/ascii.rs` preserves every
  existing application import without compiling GUI dependencies.
- `crates/sk-protocol/src/query_prefix.rs` owns structured launcher query
  parsing and app-independent built-in, app, window, flow, skill, script,
  and scriptlet category routing. `src/scripts/search/prefix_filters.rs`
  preserves the original imports and keeps script metadata in the app.
- `crates/sk-protocol/src/search_primitives.rs` owns cross-provider Unicode
  query thresholds, deterministic ranking scores, private display paths,
  and allocation-free safe highlight spans. `src/scripts/search/match_contract.rs`
  and `src/scripts/search/paths.rs` preserve all existing app imports.
- `crates/sk-protocol/src/search_contract.rs` owns exact provider generations,
  bounded worker lifecycle tickets, and the pure root provider coordinator.
  `src/scripts/root_search_contract.rs` retains app-service adapters and
  compatibility re-exports; focused search correctness stays GPUI-free.
- `crates/sk-protocol/src/sentence_search.rs` owns the pure long-text query,
  ranking, and evidence matcher plus its sentence-search regression suite.
  `src/scripts/search/sentence.rs` retains the original app-facing imports.
- `crates/sk-protocol/src/filter_coalescer.rs` owns latest-query coalescing,
  one-worker scheduling, clear updates, and stale-filter reset. The binary
  imports the same public contract through `src/filter_coalescer.rs`; tests
  execute in the domain crate instead of the disabled binary test target.
- `crates/sk-storage/src/lib.rs` owns atomic/private file persistence and its
  focused regression tests. `src/atomic_file.rs` temporarily re-exports that
  domain for existing app callers; storage tests must not depend on the app,
  GPUI, Metal shaders, Whisper, or ONNX.

## Window animation ownership

- `src/theme/animation.rs` owns the two window-entry fade presets and their
  stable IDs; configuration owns explicit `animation.preset` persistence.
- Built-ins/launcher own selection and next/previous/replay. `ShowWindowRequest`
  in `src/lib.rs` owns replay currency; the native glass animation/lifecycle
  files own the fixed-frame entry and exit fades and restoration.
- Preset/model status is not composited visual acceptance.

## Roster

- **[actions.md](./actions.md)** (workspace-write): ⌘K acting in place, trigger picker, action builders, and keyboard affordances (holds, undo and questions live in the line above the input: `src/one_window/ledger_view.rs`).
- **[agent-chat.md](./agent-chat.md)** (workspace-write): Agent Chat portal, AI context picker, file attachment parity, context mentions, and goose handoff.
- **[ai-core.md](./ai-core.md)** (workspace-write): AI capabilities outside Agent Chat: local LLM (ghost completion backend), dictation/whisper capture, computer use, OCR, camera, and AI vault.
- **[auditor.md](./auditor.md)** (read-only): Read-only audit sweeps: UX inconsistencies, shared-component bypasses, hardcoded theme values, policy violations; prioritized findings, never edits.
- **[brain.md](./brain.md)** (workspace-write): Day Page, Today behavior, brain markdown substrate, fragments, spine flows, and notes parity.
- **[build-doctor.md](./build-doctor.md)** (workspace-write): Build and toolchain medic: agent-cargo pools, cargo lock contention, target-agent disk budget, clippy and fmt debt, stuck or slow builds.
- **[builtins.md](./builtins.md)** (workspace-write): Launcher-accessible built-in utility surfaces: file search, app launcher, emoji, calculator, browser history, process manager, window switcher, permissions wizard.
- **[clipboard.md](./clipboard.md)** (workspace-write): Clipboard history, quiet sediment rules, post-copy tracker, and no-popup brain capture contracts.
- **[components.md](./components.md)** (workspace-write): Shared UI primitives, prompt shells, rows, forms, buttons, theme, chrome, and design tokens (notices go to the line above the input via `src/line_notice.rs`).
- **[devex.md](./devex.md)** (workspace-write): Repo process docs, project flows bootstrap, agent-cargo usage, dev probes, source-audit ratchets.
- **[devtools.md](./devtools.md)** (workspace-write): DevTools operator (converted from the script-kit-devtools skill): drives protocol/MCP/CLI primitives — driver library, inspect/investigate, elements/layout/scroll/focus/text/keyboard, events, red/green compare — to inspect, measure, and prove real app behavior; produces fail-closed investigation receipts that feed oracle-packx-conversation bundles.
- **[escape.md](./escape.md)** (workspace-write): Escape/dismiss medic: owns the cross-surface Escape grammar — the ScriptList escape ladder, the opened_from_main_menu origin flag, DismissPolicy, go_back_or_close vs close_and_reset_window, and the 'extra Escape needed' bug family.
- **[execution.md](./execution.md)** (workspace-write): Script discovery, metadata parsing, menu cache, scheduler, keywords, snippets, scriptlets, aliases, and execution lifecycle.
- **[gpui-vendor.md](./gpui-vendor.md)** (workspace-write): Vendored GPUI internals owner: vendor/gpui (list element, ListState, elements, window draw loop) and vendor/gpui-kit (gpui-kit 0.6.6: TextView/markdown, scrollbar, highlighter) — semantics questions, minimal semantics-preserving patches, and the source-audit tests in src that pin vendor source text.
- **[hotkeys.md](./hotkeys.md)** (workspace-write): Hotkey gesture classification, main-hotkey routing, shortcuts, focus restoration, and low-latency in-place views.
- **[launcher.md](./launcher.md)** (workspace-write): Script list, main window, main menu, mini/full view, selection behavior, frecency, favorites, fallbacks, and shared main-window chrome. Escape/dismiss ladder bugs route to imp-sk-escape.
- **[mcp.md](./mcp.md)** (workspace-write): MCP server, protocol handling, resources, script tools, schema compatibility, and tests.
- **[migrate.md](./migrate.md)** (workspace-write): v1→v2 script migration engine: classifier, compat map, agent port pipeline, validator ladder, honesty pass, and the Migrate board built-in.
- **[perf.md](./perf.md)** (workspace-write): Runtime performance medic: reproduces lag/jank complaints with real input events, CPU-profiles the live app with /usr/bin/sample, computes draw-share red/green deltas, and owns the frame-cost playbook (dev-profile opt levels, per-frame allocation churn, measure storms).
- **[platform.md](./platform.md)** (workspace-write): macOS platform integration, app/window orchestration, panels, icons, tray/menu bar, permissions, and startup/goose sidecar.
- **[prompts.md](./prompts.md)** (workspace-write): SDK prompt renderers and protocol-to-renderer contracts.
- **[release.md](./release.md)** (workspace-write): Release pipeline: version bumps matching both Cargo.toml version fields, v* tag flow, pre-tag clippy gate, CI release workflow health.
- **[scout.md](./scout.md)** (read-only): Read-only intake specialist for owner discovery, routing, and required context.
- **[screenshots.md](./screenshots.md)** (workspace-write): Marketing screenshot capture: regenerates the numbered "glamour" shot set for the scriptkit.com static site via the devtools driver and OS-level capture; owns the site/images naming contract and JPEG conversion.
- **[settings.md](./settings.md)** (workspace-write): Config and settings persistence, onboarding/NUX, kit store, sync, updates, login item, startup profile, and secrets.
- **[site.md](./site.md)** (workspace-write): scriptkit.com static marketing site under site/: page content, screenshot wiring, GitHub latest-release download links, local preview, Vercel deploys (domain cutover only with explicit user approval).
- **[terminal.md](./terminal.md)** (workspace-write): Terminal prompt rendering, PTY lifecycle, command bar UI, and terminal theme adaptation.
- **[tests.md](./tests.md)** (workspace-write): Test authorship and policy: enforcement-ladder placement, behavior tests over source audits, contract tests, ratchet maintenance, flaky-test diagnosis.
- **[videos.md](./videos.md)** (workspace-write): Marketing video capture: glamour demo-reel loops of the real app in use, built from storyboarded driver scenarios in scripts/agentic/glamour-video-probe.ts, recorded over a clean desktop, encoded to small autoplay MP4 loops; owns the site/videos contract.
