# Backlog

Known defects, open decisions and upkeep that nobody is working on. Defects were
found by reading the code and are neither tested nor reproduced, unless an entry
says otherwise.

Enter a defect only if it can happen in normal use or can lose text without a trace. Drop
any other case which needs several unlikely conditions at once, even if it was reproduced.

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
- **One broken file keeps a workspace closed**: a page file which is not valid UTF-8 or cannot
  be read makes opening the workspace fail (`load.rs`), and so does an alias which is the name
  of another page (`validate_global_uniqueness`). Unsaved text in the recovery artifact cannot
  be reached until the file is repaired. No spec settles this; whether Sinota should open the
  other pages and name the file. Found by reading; not reproduced.

## Can change content or structure

- **Code behind a `- ` line gains two spaces**: if a block has the lines `` - ```rust ``,
  `code` and ` ``` ` in its text, the next load makes them a block one level deeper, whose
  code and closing line keep two more leading spaces (`strip_prefix(&structural_indent)` in
  `parse_lines_into_blocks`, `structure.rs`). After that the text is stable.
- **Blocks moved out of the frontmatter on save**: `repair_frontmatter_children`
  (`save.rs`) makes them root blocks without entering them in
  `root_block_page_index`, so `find_page_of_block` does not find their page. A
  change in such a block is probably not marked for saving until the next load.

## Wrong index, navigation or interaction

- **Page moved to a known workspace without its drive**: if the folder of the target is empty
  because its drive is disconnected, moving a page there creates a new workspace in it
  without a question (`ensure_target_workspace_layout` in `lifecycle.rs`). The drive hides
  the page later. Switching asks in this case (`spec/97` §5.4). Found by reading.
- **Opened page counts as edited**: a page opened with Quick Open is marked for saving without
  an edit, until the next autosave. If its file is changed outside Sinota before that, a
  needless conflict copy with the old text appears. `OpenPageByName` counts as a change, and
  `mark_dirty_pages_after_mutation` (`pipeline.rs`) then takes the page of the cursor;
  `known_no_document_mutation` (`autocomplete.rs`) is applied only later. Reproduced with the
  release build and the default settings.
- **Drive connected while its former folder is open**: if Sinota was started in the folder
  left behind, which holds pages from earlier starts, and the drive is mounted there then,
  the drive counts as disconnected (`is_workspace_disconnected`). Saving fails with an
  alert, and the text in the state directory is recovered only without the drive. Reproduced
  with folders. Without such pages, Sinota asks at the start (`spec/97` §5.4).
- **Changes lost in a flood of events**: if the system reports more changes than the
  watcher can take, for example during a large Git checkout, `notify` reports nothing on
  Windows, and on Linux `file_watcher.rs` ignores its `Rescan` event. The changes are then
  noticed only at the next event or save of a page. Handling `Rescan` as a
  `FolderChanged` of every watched root would fix it on Linux.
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

## Display and minor defects

- **Highlights behind block references**: page search highlights use offsets in the
  stored text as offsets in the resolved text (`add_page_search_spans`). Syntax
  colours of a code block there can be shifted after the referenced text changes
  (highlight cache in `span_helpers.rs`).
- **Prefix `\\?\` in paths on Windows**: the dialogs for moving a page and switching the
  workspace name the folder of a disconnected mount as `\\?\S:\kb`, because `mounts.rs` keeps
  the canonical path and `disconnected_mount_folder` passes it on. Other messages with that
  path are probably affected too. Found by reading.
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
