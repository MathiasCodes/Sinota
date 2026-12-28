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
- **One broken file keeps a workspace closed**: a page file which is not valid UTF-8 or cannot
  be read makes opening the workspace fail (`load.rs`), and so does an alias which is the name
  of another page (`validate_global_uniqueness`). Unsaved text in the recovery artifact cannot
  be reached until the file is repaired. No spec settles this; whether Sinota should open the
  other pages and name the file. Found by reading; not reproduced. Two files with the same
  page key do the same. This can follow from a folder left out for lack of permission: if a
  page of a name used there is created meanwhile, the workspace does not open once the
  permissions are corrected, until one of both files is moved.
- **Copies which do not get their block ID back**: `spec/95` §10.3 does not settle these
  cases, and the copy keeps a temporary ID in each: the original is moved to another
  workspace; the copy was saved without the line and is then reloaded; the copy is deleted
  as a single block at that moment and comes back with Undo; the original block was deleted
  singly before its page went away (`copied_ids.rs`).

## Can change content or structure

- **ID not given back while switching**: a workspace switch writes the conflict copies but
  loads no external version, so a copy of a block which would get its ID back then does not
  (`workspace_switch.rs`). If the file of the copy was saved without the `id::` line and the
  external version has lost it too, references to the block break. Saving after the target is
  opened could change a file of a mount which both workspaces share.
- **Code behind a `- ` line gains two spaces**: if a block has the lines `` - ```rust ``,
  `code` and ` ``` ` in its text, the next load makes them a block one level deeper, whose
  code and closing line keep two more leading spaces (`strip_prefix(&structural_indent)` in
  `parse_lines_into_blocks`, `structure.rs`). After that the text is stable.
- **Unreadable artifact in the state directory**: only the log names it (`read_fallbacks` in
  `recovery_fallback.rs`), because the workspace it belongs to is not known. It is kept.
- **Text withheld because of unreadable journals**: if unsaved text is kept in the state
  directory, and more than half of the known journals lie in folders which cannot be read, the
  text is withheld and the alert asks to connect the drive (`most_exist` in
  `disconnected.rs` takes a denied file for a missing one). It is recovered once the folders
  can be read. Found by reading.
- **Image used in an unreadable folder**: moving a page to another workspace deletes its images
  which no other loaded page uses (`build_move_workspace_asset_plan` in `lifecycle.rs`).
  Pages in folders left out for lack of permission do not count, so their image links can
  break. The image itself is in the target workspace. Found by reading.
- **Foreign file removed by an aborted move**: `undo_move` (`lifecycle.rs`) removes every
  planned target, also one which was not written yet. If a sync client creates a file there
  after the check for existing targets and the move fails, that file is deleted.
- **Used folder left behind on Windows**: if a drive is mounted in a folder instead of having a
  letter, any page or journal directory in the folder left behind makes the workspace count
  as connected, and any entry a mount (`disconnected.rs`), because the identity of a folder
  is not known there. The same applies on Linux to a bind mount within one file system, for
  the workspace only if half of its page files exist there by name.
- **Drive disconnected during a save**: `write_prepared_page_save_checked` (`save.rs`) does not
  check again whether the drive is there. If it goes away between preparing and writing, and
  the folder left behind holds the file as it was loaded, the text is written there and the
  page counts as saved. The window is a few milliseconds. Found by reading.
- **Folder unreadable for a moment during a commit**: if a folder cannot be opened while
  `add_all` runs, for example on a network drive, but can be again when Sinota looks at what
  was removed (`add_all_keeping_unreadable` in `absent.rs`), its files are committed as
  deleted. Keeping an entry whose exact name is still listed as a file would fix it. Found by
  reading.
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

- **Page moved to a known workspace without its drive**: if the folder of the target is empty
  because its drive is disconnected, moving a page there creates a new workspace in it
  without a question (`ensure_target_workspace_layout` in `lifecycle.rs`). The drive hides
  the page later. Switching asks in this case (`spec/97` §5.4). Found by reading.
- **Drive connected while its former folder is open**: if Sinota was started in the folder
  left behind, which holds pages from earlier starts, and the drive is mounted there then,
  the drive counts as disconnected (`is_workspace_disconnected`). Saving fails with an
  alert, and the text in the state directory is recovered only without the drive. Reproduced
  with folders. Without such pages, Sinota asks at the start (`spec/97` §5.4).
- **Another folder in place of a mount**: for a mount, there is no comparison of the loaded page
  files as for the workspace (`disconnected_mount_folder`). If another drive is mounted at its
  path, or a bind mount leaves a used folder behind, its pages without unsaved text disappear
  until the former folder is back; one with unsaved text becomes a conflict copy in the other
  folder. Decide whether the comparison should apply to mounts too. Found by reading.
- **Unreadable folder in a folder which appears**: on Linux, if a folder with a subfolder which
  the user cannot read is moved or copied into the workspace or a mount while Sinota runs, or
  renamed there, `notify` stops at that one (`add_watch` in its `inotify.rs`). Folders behind
  it are not watched until a restart. Found by reading.
- **Link loop removed beside an unreadable folder**: on Linux, if a workspace or mount has a
  folder which cannot be read and a link which leads back to a folder above it, removing or
  renaming that link ends the watching of the folder it led to until a restart, because
  `notify` keeps both under one watch. Watching the root anew when such a link disappears
  would fix it (`file_watcher_tree.rs`). For the same reason, renaming such a mount is
  reported under the path of the link, until the next check finds it missing. Found by
  reading.
- **Folder replaced within two seconds**: if a drive is unmounted and mounted again, or the
  folder of a root is deleted and created again, between two checks of the watcher, device and
  inode can be the same. The folder is then no longer watched until a restart
  (`WatchedRoots::check` in `file_watcher.rs`). Found by reading.
- **Fallback workspace created without asking**: if `last_opened` holds pages but its folders
  cannot be created, a start creates `./sinota`, also if that one is in `recent` and its drive
  is disconnected (`prepare_startup_workspace_with_fallback` in `bootstrap.rs`). Found by
  reading.
- **Question for a workspace with ignored journals**: if `.gitignore` hides every local page and
  journal as a file (`*.md`), for example because all pages are in mounts, Sinota asks at each
  start whether to create the workspace anew (`holds_page_file`). `Enter` opens it, and
  nothing is lost. Decide whether a `mounts.toml` counts like a page file. Found by reading.
- **Mount of a disconnected workspace**: `mounts.toml` is gone with the workspace, so pages of
  a mount on another, connected drive cannot be saved either (`page_file_path_for_page` in
  `pathing.rs`). They stay unsaved until the workspace is back. Found by reading.
- **No pull with tracked files in an unreadable folder**: the rebase stops with "unstaged changes
  exist in workdir" (`perform_rebase` in `src/core/git/commands.rs`), and nothing is changed.
  The repository gets no changes until the folder can be read. The error does not name it.
  Reproduced with libgit2 outside Sinota.
- **Removed submodule never committed**: `build_scoped_commit_tree` looks only at files of the
  parent commit, so the removal of a submodule stays one uncommitted change for ever. Seen in
  the same way.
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
- **Change dropped while a failed reload waits**: after a failed reload the event is queued
  again, but the next tick drops it, because the waiting time of `retry_manager` (1 to 60
  seconds) still runs (`handle_modified_page_event`). There is then no retry, and a further
  change within that time is dropped too. A clean page stays out of date until the next event
  for its file, against `spec/96` §4.1. Found by reading; not reproduced. Parking the event
  until the time is over could fix it.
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
- **Other alert lost behind a notice**: while a workspace is open, an alert set directly, for
  example a Git error, is replaced if a notice about a save or conflict follows before the
  next frame and none was waiting (`take_replacement` in `save_alert.rs`). The other way
  round, and while a workspace is opened, both are shown.
- **Language label width**: the borderless `[lang]` label is not reserved in the
  wrap width.
- **Line-number width**: several snippets in one block share the line-number width
  of the first.
- **Cockpit page jump**: it moves by task count, not screen height.
- **Quick Open word boundaries**: for block words, only ASCII punctuation counts.

## Upkeep

- **Windows errors not found by the local check**: on Linux, `./check.sh` builds nothing for
  Windows, so tests which did not compile there were noticed only in CI. With the Rust target
  `x86_64-pc-windows-gnu` and the MinGW compiler installed, `cargo check --locked
  --all-targets --all-features --target x86_64-pc-windows-gnu` finds such errors in less
  than a minute. It could become a stage of `check.sh`. Failing tests still need CI.
- **Tests which depend on timing**: two tests of `background_tick.rs` failed once each while
  other test programs ran, and passed on every run alone.
  - `process_background_tick_localizes_conflict_block_alert_message`: a tick takes only one
    update of the Git worker, whose own first status can arrive before the error of the test.
  - `process_background_tick_refreshes_git_status_after_external_page_reload`: it waits only
    two seconds for the Git worker.
- **Failing performance tests**: the three tests of `tests/perf_journal_stream.rs` fail with the
  feature `perf`, because they look for `2025-01-07` while journal names use underscores.
  `check.sh` does not run them.
- **Test logs left in the temporary folder**: `init_test_logging` (`logging.rs`)
  keeps its folder in a static, which is never dropped. Every test run leaves a
  `test.log` of about 6 MB in `/tmp`, which many systems hold in memory.
- **Memory use of test builds**: more than 20 integration test programs are linked
  separately, with about 650 MB each. Fewer programs would need less memory, time
  and disk space.
- **Docker build volume**: the volume `sinota-target` of `check-docker.sh` gains a
  set of build files per version, which `cargo clean -p sinota` does not reach.
