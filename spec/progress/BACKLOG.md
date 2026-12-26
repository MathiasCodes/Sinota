# Backlog

Known defects, open decisions and upkeep that nobody is working on. Defects were
found by reading the code and are neither tested nor reproduced, unless an entry
says otherwise.

Each entry has a short unique name, the symptom, the code location and, if it is
known, how it was reproduced, in about three lines. Refer to entries by name, not by
position. Sort new defects by their worst effect. Delete an entry when it is
fixed, decided or moved to a task file; Git history is the archive.

## Decisions for the user

- **Quotes in table cells**: smart quotes in table editor cells.
- **Quote folding**: in page-link and tag autocomplete and the property browser.
- **Line breaks in table-cell links**: `spec/70` §3.1.
- **Enter after a task title**: whether Enter at the end of the title should keep
  the task's `due::`, `priority::` and `time::` lines. They move into the new block.

## Can change content or structure

- **Block IDs lost after a copy or a recovery**: if a copied file is loaded before its
  original is deleted, its block IDs become temporary, and the next save drops the
  `id::` lines. The same probably happens if files swapped names while Sinota was not
  running after a crash: `resolve_conflict_headless` reloads the recovered pages singly.
- **New page overwrites a file which appears before its first save**: the known limit in
  `spec/96` §4.3 and the README. It remains only while the workspace is open; after a
  crash, `unmatched_base` (`conflict.rs`) already leads to a conflict. The save boundary
  (`detect_disk_conflict`) could treat an existing file the same way.
- **Autosave overwrites a restored older version**: the save worker remembers its last
  write per file for good (`written_signatures` in `save_pipeline.rs`). If another
  program restores exactly that content later, an autosave before the watcher event
  takes it for Sinota's own write and overwrites it.
- **Changed `mounts.toml` with equal size and time**: the cache in `mounts.rs` takes it as
  unchanged. If a mount path changed, saves still go to the old folder until a restart.
- **Temporary save files in a commit**: Git stages with `add_all` (`commands.rs`) and does
  not exclude `.sinota-save-*.tmp`. A sync that runs while a page is written can commit
  and push such a file.
- **Late deletion event for a recreated page**: `handle_deleted_page_event`
  (`background_tick.rs`) writes a conflict copy only for a page with a known file. If a
  deleted page is created again and edited before the event arrives and before its
  first save, it is removed with its text.
- **Blocks moved out of the frontmatter on save**: `repair_frontmatter_children`
  (`save.rs`) makes them root blocks without entering them in
  `root_block_page_index`, so `find_page_of_block` does not find their page. A
  change in such a block is probably not marked for saving until the next load.
- **Redo of an excerpt root deletion**: for a block excerpt root without children
  it probably restores the text (`ExcerptRootClear`).
- **Undo above a new property line**: going to the page properties of a normal page
  can insert an empty property line without a step (`page_property.rs`). Between a
  deletion and its Undo, the restored blocks then land above that line.
- **Open code fence in copy and merge**: copying blocks in Select mode writes an
  open fence to the clipboard as it is (`serialize_block_subtree`), so pasting
  reads the blocks after it as code. Merging a code block behind text leaves its
  fence open. Files with an open fence written outside Sinota or before `0.194.8`
  are still read that way.
- **Dash line in block text**: a `- ` line in the text of a block (raw paste,
  `Shift+Enter`) starts a new block on the next load, as specified (`spec/95`
  §8.1). The `id::` and `collapsed::` of the original block, and usually its
  children, then belong to the split-off block, so references point to the wrong
  text.
- **Indentation unit after a property-like fence**: `detect_indentation_width`
  skips a fence line shaped like a property (`` ```:: x ``) and then takes the
  closing fence as an opening one. With an oddly indented `- ` line in that
  snippet the page can get a wrong indentation unit.

## Wrong index, navigation or interaction

- **Template status and link index**: deleting a selection that adds or removes a
  block's template status leaves its children wrongly indexed until the next
  rebuild (`sync_link_index_after_mutation`).
- **Cleared excerpt root in the link index** (reproduced): clearing a block excerpt
  root leaves the links of its text and children in the link index until the next
  rebuild. `sync_link_index_after_mutation` has no case for `ExcerptRootClear`.
- **Changing only the case of a page name on Windows**: the rename fails, because
  the page's own file counts as an existing target (`new_path.exists()` in
  `execute_confirm_rename_page`).
- **Excerpt targets after page rename**: block excerpt targets in view state and
  navigation history keep the old page key.
- **Leaving a block excerpt**: block selection can leave an excerpt with
  Shift+Up/Down; a reload can move the cursor to a matching block outside it.
- **Workspace root is not watched**: pages in the workspace root are loaded, but the file
  watcher reports only the pages, journals and mount directories. External changes there
  are noticed only when the page is saved.
- **Event lost while a file is locked**: if the file of a clean page cannot be read when
  its event is handled, for example during a virus scan on Windows, the event is dropped
  as "no change" (`is_externally_modified`). The page shows the old text until the next
  event; a save makes a conflict copy.
- **Files outside the scanned places are imported**: a new file in a subfolder of the
  pages directory, or one without a date name in the journals, is loaded when the
  watcher reports it, but is missing after a restart, because the loader skips it.
- **Folders renamed outside Sinota**: `path_to_page_key` ignores folder events, so pages
  in a renamed or moved folder of a mount or the journals probably stay loaded with
  their old paths.
- **Empty mount point counts as available**: `owners.rs` checks only that the mount
  directory exists. If a drive is unmounted and its empty directory stays, a local file
  with an ID or the name of one of its pages removes that page until a restart.
- **Block excerpt without a cursor**: if the root block moves to another file outside
  Sinota and the source file is reloaded first in the same tick, the excerpt stays open
  with nothing selected (`page_excerpt.rs`).
- **Page moved into the assets folder of a mount**: it stays loaded and is saved there,
  but is missing after a restart, because the loader skips that folder.
- **Clicks on query blocks**: clicks on non-focused query blocks probably do
  nothing (freshness stamp missing in the click lookup).
- **Numbering line between table rows**: with a hand-typed `list:: numbered`
  between table rows, table row selection and the table editor see only the rows
  above it.

## Display and minor defects

- **Highlights behind block references**: page search highlights use offsets in the
  stored text as offsets in the resolved text (`add_page_search_spans`). Syntax
  colours of a code block there can be shifted after the referenced text changes
  (highlight cache in `span_helpers.rs`).
- **Language label width**: the borderless `[lang]` label is not reserved in the
  wrap width.
- **Line-number width**: several snippets in one block share the line-number width
  of the first.
- **Cockpit page jump**: it moves by task count, not screen height.
- **Second conflict copy after a rename**: `conflict_copy_records` keeps the old page
  key. If a copy was written but the external version could not be loaded, renaming the
  page writes another copy, against `spec/96` §4.3 step 6.
- **Save reported as failed after the file was replaced**: if only flushing the folder
  fails, as on some network file systems (`sync_parent_directory` in `atomic_write.rs`),
  the page counts as not saved. The next attempt takes the own file for an external
  change and writes a conflict copy.
- **Second conflict copy after a recovery**: if every recovered page was a conflict, no
  page is dirty afterwards and the recovery artifact stays on disk
  (`persistence_tick.rs`, `workspace_switch.rs`). After a switch away or another crash,
  the next opening recovers the pages again and writes another copy of each.
- **Conflict copy after a crash right after a save**: if the crash comes after the page file
  was written, but before the recovery artifact is updated, the next start takes the own
  save for an external change. A page's first save is not affected.
- **Conflict notice lost behind another alert**: an alert set directly, for example a Git
  error (`background_tick.rs`), replaces a conflict notice which no frame has drawn yet
  (`save_alert.rs`). Failed saves are announced again, conflict notices are not.
- **Alert returns every two seconds**: if the conflict copy exists but the external version
  cannot be loaded, every retry shows the error again, also after it was dismissed
  (`report_reload_failed_after_copy`).
- **No alert for an unreadable file**: a dirty page whose file exists but cannot be read is
  not saved, and only the log says so (`SAVE_BLOCKED_UNREADABLE` in
  `conflict_resolution.rs`). The user learns of it at a workspace switch at the earliest.
- **Conflict copy for a page of a missing mount**: if the mount alias is gone at the next
  start, a recovered page probably counts as deleted and gets a conflict copy.
- **Conflict copy for an own save**: if the autosave replaces a file while an earlier event
  for it is being handled, the checks in `handle_modified_page_event` can read different
  contents and take the own save for an external change. The Undo history is lost too.
- **Conflict copies after an update**: the recovery artifact holds a hash from
  `DefaultHasher` (`pathing.rs`), which may differ between Rust versions. After a crash
  followed by an update, every recovered page can then get a conflict copy.
- **Several conflict copies for a rejected file**: copies are written before a reload is
  rejected because of an alias. Typing on then gives another copy at every retry, and
  pages reloaded together with the rejected one are affected too (`page_takeover.rs`).
- **Missing warning for a recreated page**: `rejected_takeovers` keeps its entry when the
  page is deleted outside Sinota. If the page is created again and rejected for the same
  reason, no warning is shown.
- **Quick Open word boundaries**: for block words, only ASCII punctuation counts.

## Upkeep

- **Test logs left in the temporary folder**: `init_test_logging` (`logging.rs`)
  keeps its folder in a static, which is never dropped. Every test run leaves a
  `test.log` of about 6 MB in `/tmp`, which many systems hold in memory.
- **Memory use of test builds**: more than 20 integration test programs are linked
  separately, with about 650 MB each. Fewer programs would need less memory, time
  and disk space.
- **Docker build volume**: the volume `sinota-target` of `check-docker.sh` gains a
  set of build files per version, which `cargo clean -p sinota` does not reach.
