# Search the notebook

Run **Search Notes** in the launcher to browse named notes and day pages in the main window. Enter opens the selected entry in the Day Page editor. The Notes hotkey still opens today’s page.

- **Browse with someone:** ⌘K → **Show titles only** hides both the reading pane and the excerpts under the titles. **Show note previews** restores them.
- **Preview a printout:** select an entry and choose **Print preview**. The page stands alone, without the notebook sidebar. Use the page controls to read longer notes. Nothing is sent to a printer.
- **Prepare a portable edition:** **Preview notebook export** lists all active named notes and day pages, even if your search shows just one result. Page through the edition or choose **Copy notebook as Markdown**. Previewing does not create an export file. Linked files remain links; their contents are not embedded.
- **Organize a named note:** **Add a topic** records a tag without renaming the note. The `instructions` tag is reserved for standing agent instructions and cannot be assigned as an ordinary topic. **Link a related note** adds a link to the chosen note’s identity; it does not merge their contents.
- **Compare saves:** **Compare earlier editions** shows an earlier save beside the current text. A comparison never replaces the current edition. Choose **Restore this earlier edition** only if you want to change the note. Script Kit keeps up to 20 prior saves within a 4 MiB budget per note in the local Notes database. There is no history from before saves were recorded, and deleting that database removes the local history. Permanently deleting the note clears its editions.

Esc returns from a preview to the same search and selection. Pressing ⌘Z after a notebook edit undoes that edit only if the same note still has the version it wrote.

## Work in a day page or fragment

**Focus on writing** hides the notebook controls and clipboard shelf without deleting anything. Esc brings them back. When viewing a fragment, **Count characters** measures the selection, or the whole fragment if nothing is selected. **Copy link to this fragment** copies a Markdown link for use elsewhere in the notebook, rather than copying its text.

**Lock fragment for reading** saves the fragment, then prevents further edits to it in Script Kit until **Unlock fragment editing** is chosen. This is an application editing lock, not a change to Markdown file permissions. **Rename fragment** selects the heading for editing; going back updates the original reference if its caption still matches. **Fold fragment into parent day** puts its text at the original timestamp and keeps the separate fragment file.
