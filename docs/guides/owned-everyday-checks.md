# Check local menu actions and saved snippets

Use an [owned native evaluator](../../README.md#owned-native-agent-workflow) built with `owned-ui-evaluation`. Mount the indicated fixture in a fresh fictional workspace. Read the current target identity before every operation: an old identity, a changed menu, a disabled item, or a request outside the fixture is a refusal, not an empty result. The everyday controls do not grant Accessibility, install a status icon, inspect another application, or read the system clipboard.

## Menu bar

With `main.launcher-ready` mounted, send `operation: "fixtureControl"` through `OwnedEvaluationClient.design`. Pass `target`, `expected: (await client.inspect(target)).targetIdentity`, and this `control`:

```json
{"family":"oneWindow","operation":"detachedTray"}
```

`observation.rows` contains the actual AppKit menu titles, separators, enabled states and key equivalents; `observation.menuDigest` identifies that menu. To select an item, repeat the operation with its exact `title` and `expectedMenu` set to the observed digest. Inspect the result's `nativeEvent` and `boundary`, then query the window separately. A menu event alone does not establish the resulting view.

- **Open Today**, **Open AI** and **About Script Kit** can reach their in-app destinations without activating the desktop. No message is sent.
- **Reload Scripts** reads the approved `everyday-menu-sample.ts` in the owned `plugins/main/scripts` directory with the production script reader and refreshes the catalogue. Verify the resulting search row; this is not a test of system-wide file discovery or script execution.
- **Open Script Kit** and **Current App Commands…** stop at the delivered native event. External links, Settings, update checks and Quit are not dispatched. A detached native menu is not a screenshot of an open status icon.

## Snippet keywords

Use `main.launcher-ready` or `main.clipboard-history`. Save a harmless sample through the ordinary UI first. The check reads only the owned `snippets.md` and `clipboard-snippets.md` and tests paste snippets; it does not execute scriptlets.

```json
{"family":"oneWindow","operation":"checkSnippet","fragments":[";qux","<backspace>","eue"]}
```

Each request starts a fresh matching context. Supply one to eight short text fragments, `<backspace>` to correct one buffered character, or `<move>` to clear the matching context. If `;queue` is a saved keyword, the example spells it after a correction. `pasteSnippets` counts parsed paste entries; `activeKeywords` counts registered keywords. Each match gives the saved name, keyword, planned text, number of trigger characters, and whether the template planner requires interaction. Built-in variable reads are off. An empty match list is different from a rejected request.

When one keyword starts another (`;desk` and `;deskbell`), type the longer keyword in full, or press Space after the shorter keyword to confirm it. The confirmation space is replaced along with the keyword. If a longer keyword continues with literal spaces, add one space beyond that continuation to confirm the shorter one. Keywords that do not start another keyword still match immediately.

To keep a named snippet but remove its automatic cue, save it with its name and body and no `keyword:` field. Use `;snippet update` for a partial edit that should preserve an unspecified keyword.

This is evidence about the file parser, keyword matcher and replacement plan. It does not start the global monitor, paste into an external editor, or prove where a physical caret ended up.

## Staged actions and scripts

On a view showing staged actions, `getState.oneWindow.enter` and `selected` describe the staged list, not the covered results. A missing selection has no Enter target. Exact `staged-action:` IDs from `getElements` can focus visible rows; only a local history pin toggle or an eligible linked shelf task can submit through that selector. Other actions use the ordinary Return path. In the daybook, **Add Task from Kept Entry** appends a checkable link without copying raw clipboard text into the note; ordinary editor Undo removes the edit. Repeating the action does not duplicate the same open follow-up.

The sealed sample-script paths in `scripts/devtools/sdk-journey.ts` and `scripts/devtools/sdk-form-correction.ts` exercise real SDK children. An option painted in a prompt proves neither submission nor execution. Check the correlated reply, repeat-drain count, child exit and cleanup. A pending child closed by the desk is not a script that returned a result.
