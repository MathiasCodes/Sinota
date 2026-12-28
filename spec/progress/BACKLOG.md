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
- **Word deletion beside a fence line**: Ctrl+Delete before a block which begins with a fence,
  and Ctrl+Backspace behind one which ends with a fence, delete one backtick of it, because
  each backtick is a word of its own. The rest is no fence line any more, so the texts are
  joined. This follows `spec/20` §4.4.2; whether the fence should stay whole instead.
- **Copies which do not get their block ID back**: `spec/95` §10.3 does not settle these
  cases, and the copy keeps a temporary ID in each: the original is moved to another
  workspace; the copy was saved without the line and is then reloaded; the copy is deleted
  as a single block at that moment and comes back with Undo; the original block was deleted
  singly before its page went away (`copied_ids.rs`).

## Can change content or structure

- **ID given back while quitting or switching**: if resolving a conflict at shutdown gives a
  copy its block ID back (`resolve_conflict_headless`), the `id::` line reaches only the
  recovery artifact. If the file is changed before the next start, a needless conflict copy
  appears and the ID is lost. A workspace switch does not write the line at all. Saving the
  pages which became dirty in that loop once more would fix it.
- **Code behind a `- ` line gains two spaces**: if a block has the lines `` - ```rust ``,
  `code` and ` ``` ` in its text, the next load makes them a block one level deeper, whose
  code and closing line keep two more leading spaces (`strip_prefix(&structural_indent)` in
  `parse_lines_into_blocks`, `structure.rs`). After that the text is stable.
- **Unreadable artifact in the state directory**: only the log names it (`read_fallbacks` in
  `recovery_fallback.rs`), because the workspace it belongs to is not known. It is kept.
- **Foreign file removed by an aborted move**: `undo_move` (`lifecycle.rs`) removes every
  planned target, also one which was not written yet. If a sync client creates a file there
  after the check for existing targets and the move fails, that file is deleted.
- **Folder left behind with pages of the same names**: a workspace counts as connected if
  half of its page files exist by name (`most_exist` in `disconnected.rs`). An older copy
  in the folder left behind is taken for the drive. On Windows this also applies to any
  used folder in which a drive is mounted, because its identity is not known there.
- **Temporary save files in an auto-stash**: `create_scoped_auto_stash` (`stash.rs`) also
  takes `.sinota-save-*.tmp`. If a page is written just then, its save fails and is retried,
  and the temporary file comes back with the stash and is never deleted. Leaving these
  files out must not leave out tracked ones, which would block the rebase.
- **Blocks moved out of the frontmatter on save**: `repair_frontmatter_children`
  (`save.rs`) makes them root blocks without entering them in
  `root_block_page_index`, so `find_page_of_block` does not find their page. A
  change in such a block is probably not marked for saving until the next load.
- **Undo above a new property line**: going to the page properties of a normal page
  can insert an empty property line without a step (`page_property.rs`). Between a
  deletion and its Undo, the restored blocks then land above that line.

## Wrong index, navigation or interaction

- **Disconnected drive as a target**: moving a page into a subfolder of a disconnected
  mount, or switching to the mount's folder as a workspace, still creates folders in the
  empty folder left behind; reconnecting the drive hides them. `lifecycle.rs` compares
  only the mount folder itself, `workspace_switch.rs` checks nothing. A missing mount
  folder below a symlinked folder is not recognised either, because only the typed path
  can be compared.
- **Pasting while the workspace is disconnected**: `mounts.toml` is gone too, so pasting
  into a page of a mount fails with "Failed to resolve page asset root", also for plain
  text, and marks the page as changed. No text is lost.
- **Recovered page without a known file**: a recovery artifact of an older version has no
  `base` entry. A page recovered from it can be written into an empty mount from which no
  other page is loaded, because nothing shows that the drive is disconnected. If such an
  artifact cannot be read at first, it later replaces text saved meanwhile without a conflict.
- **Unsaved text of a workspace opened under another path**: the text in the state directory
  is found by the path of the workspace (`read_fallbacks` in `recovery_fallback.rs`). If
  the drive gets another letter or mount point, it stays there without a notice.
- **Drive connected while its empty folder is open**: if Sinota was started in the folder
  left behind, which holds pages from earlier starts, and the drive is mounted there then,
  the drive counts as disconnected (`is_workspace_disconnected`). Saving fails with an
  alert, and the text in the state directory is recovered only without the drive.
- **Log file on a disconnected drive**: the log is still written into the folder left
  behind, where it creates `.sinota/`.
- **Reconnected drive is not watched**: the file watcher ends its watch when a drive is
  unmounted and `file_watcher.rs` never sets it up again. After reconnecting, changes made
  there outside Sinota are noticed only when the page is saved, until a restart.
- **Rename only in case on a FAT drive under Linux**: `differs_in_case_only`
  (`pathing.rs`) relies on the canonical path, which keeps the given spelling there. After
  a folder or file is renamed only in case outside Sinota, a false duplicate warning
  appears and the page keeps the old spelling. Such a rename in Sinota is refused. No text
  is lost. Comparing device and inode would recognise the file.
- **New spelling beside a foreign file**: on Linux, if a new page is renamed only in case
  before its first save, and another program has just created a file under the old
  spelling, the save creates a second file. Both have the same page key, so the next start
  reports a duplicate (`validate_global_uniqueness` in `load.rs`). No text is lost.
- **Save below a folder replaced by a file**: on Linux such a path fails with
  `NotADirectory`, which `detect_disk_conflict` (`conflict.rs`) takes for an unreadable
  file instead of a deleted one. If a save notices it before the folder event, the user
  first sees that the file cannot be read; if that event is lost, the page stays blocked
  with its text until a restart. Returning `Deleted` there would fix it.
- **Changes lost in a flood of events**: if the system reports more changes than the
  watcher can take, for example during a large Git checkout, `notify` reports nothing on
  Windows, and on Linux `file_watcher.rs` ignores its `Rescan` event. The changes are then
  noticed only at the next event or save of a page. Handling `Rescan` as a
  `FolderChanged` of every watched root would fix it on Linux.
- **Replaced folder of a mount with another `.gitignore`**: if the folder of a mount inside
  the workspace is replaced as a whole, no event names its `.gitignore`. Its files are
  loaded by the new rules, but the watcher keeps the former ones (`widen_gitignore` in
  `page_places.rs`), so later changes of files which only those exclude are not noticed.
- **Unreadable `.gitignore`**: a `.gitignore` which exists but cannot be read excludes
  nothing (`read_rules` in `gitignore.rs`). If another program locks it on Windows just
  when Sinota applies a change of it, the excluded files are loaded until the next start.
- **Many events after a changed `.gitignore`**: the watcher drops only what all former rules
  exclude. If it reads the file while an editor or Git replaces it, it drops nothing any
  more until the workspace is opened again. The files are skipped later, but thousands of
  changes in an ignored folder of a mount delay others, as each counts for the limit of
  `process_background_tick`.
- **Index rebuilt for every removed page**: each page removed because its file is gone
  rebuilds the whole link index (`handle_deleted_page_event`). A large folder moved away
  can therefore block the interface for a while.
- **Block excerpt of a deleted page**: deleting a page removes only its `SinglePage`
  targets from the other pane and the navigation history (`remove_single_page_target`).
  Going back to an excerpt of it then probably opens the deleted page as an empty one.
- **Numbering line between table rows**: with a hand-typed `list:: numbered`
  between table rows, table row selection and the table editor see only the rows
  above it.

## Display and minor defects

- **Highlights behind block references**: page search highlights use offsets in the
  stored text as offsets in the resolved text (`add_page_search_spans`). Syntax
  colours of a code block there can be shifted after the referenced text changes
  (highlight cache in `span_helpers.rs`).
- **Old syntax colours after a reload**: `highlight_cache` is keyed by block ID and revision,
  and loaded blocks start at revision 0. A code block with an `id::` line whose text changed
  outside Sinota can probably keep its old colours until it is edited.
- **Language label width**: the borderless `[lang]` label is not reserved in the
  wrap width.
- **Line-number width**: several snippets in one block share the line-number width
  of the first.
- **Cockpit page jump**: it moves by task count, not screen height.
- **Second conflict copy after renaming the first**: a copy is reused only under its path
  (`write_copy_or_block`). If the external version cannot be loaded and the user renames the
  copy meanwhile, the next retry writes another one, against `spec/96` §4.3 step 6.
- **Conflict copy after typing, saving and a crash within a second**: the recovery artifact
  is written at most once a second. If a save stores newer text than the artifact holds and
  Sinota crashes before the next one, the next start takes the own save for an external
  change and writes the older text as a conflict copy.
- **Conflict notice lost behind another alert**: an alert set directly, for example a Git
  error (`background_tick.rs`), replaces a conflict notice which no frame has drawn yet
  (`save_alert.rs`). Failed saves are announced again, conflict notices are not.
- **Alert returns every two seconds**: if the conflict copy exists but the external version
  cannot be loaded, every retry shows the error again, also after it was dismissed
  (`report_reload_failed_after_copy`).
- **Conflict copy for an own save**: if the autosave replaces a file while an earlier event
  for it is being handled, the checks in `handle_modified_page_event` can read different
  contents and take the own save for an external change. The Undo history is lost too.
  Also, an event handled before the autosave has reported back can be dropped although the
  file changed; the page then shows the saved text until the next event. Putting the event
  back while a save is pending and the file does not match it could fix both.
- **Conflict copy for a recovered page in a folder configured with `..`**: recovery rejects
  every recorded path with `..` (`local_origin_at` in `recovery.rs`). With for example
  `pages_directory = "../notes"`, a page whose file is not loaded any more and whose name
  is written in another way for new pages (`100%.md`) gets a needless conflict copy.
- **Several conflict copies for a rejected file**: copies are written before a reload is
  rejected because of an alias. Typing on then gives another copy at every retry, and
  pages reloaded together with the rejected one are affected too (`page_takeover.rs`).
- **Repeated warning for a rejected file**: a file rejected because of an alias, or a second
  duplicate of a page, is reported again after every change of `.gitignore`, because
  `queue_files_no_longer_ignored` knows only one duplicate per page.
- **Missing warning for a recreated page**: `rejected_takeovers` keeps its entry when the
  page is deleted outside Sinota. If the page is created again and rejected for the same
  reason, no warning is shown.
- **Quick Open word boundaries**: for block words, only ASCII punctuation counts.

## Upkeep

- **Windows errors not found by the local check**: on Linux, `./check.sh` builds nothing for
  Windows, so tests which did not compile there were noticed only in CI. With the Rust target
  `x86_64-pc-windows-gnu` and the MinGW compiler installed, `cargo check --locked
  --all-targets --all-features --target x86_64-pc-windows-gnu` finds such errors in less
  than a minute. It could become a stage of `check.sh`. Failing tests still need CI.
- **Test which depends on timing**:
  `process_background_tick_localizes_conflict_block_alert_message` (`background_tick.rs`)
  failed once while other test programs ran, and passed on every run alone. A tick takes only
  one update of the Git worker, whose own first status can arrive before the error of the test.
- **Test logs left in the temporary folder**: `init_test_logging` (`logging.rs`)
  keeps its folder in a static, which is never dropped. Every test run leaves a
  `test.log` of about 6 MB in `/tmp`, which many systems hold in memory.
- **Memory use of test builds**: more than 20 integration test programs are linked
  separately, with about 650 MB each. Fewer programs would need less memory, time
  and disk space.
- **Docker build volume**: the volume `sinota-target` of `check-docker.sh` gains a
  set of build files per version, which `cargo clean -p sinota` does not reach.
