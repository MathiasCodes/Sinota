# File Reload

## Depends on
  - 95-persistence.md (mtime tracking, external edit detection)
  - 90-application-lifecycle.md (main event loop)
  - 50-command-model.md (undo/redo history)
  - 61-indexing-links-backlinks.md (link indices)

---

## 1. Goals & Non-Goals

### Goals
- Detect when files are modified by external editors
- Automatically reload modified pages without user intervention
- Preserve application state (cursor position, current page) when possible
- Clear undo/redo history for externally modified pages
- Rebuild link indices for modified pages

### Non-Goals
- Interactive conflict resolution for concurrent edits (conflicts are only
  preserved as a conflict copy, §4.3)
- File watching with OS-level notifications (use polling instead)
- Merge strategies for conflicting changes
- Version control integration
- Undo of reload operation

---

## 2. Detection Strategy

### 2.1 Polling-Based Detection
Use periodic polling in the main event loop rather than OS-level file watching:
- Check for external modifications every N seconds (configurable, default: 2 seconds)
- Use existing `is_externally_modified()` function from `persistence.rs`
- Compare external-change signature against the last local-save signature
  (not mtime-only).

**Rationale:**
- Simpler implementation (no additional dependencies)
- Cross-platform compatibility (no OS-specific file watching APIs)
- Sufficient for typical use cases (external edits are infrequent)
- Avoids complexity of `notify` crate and its platform-specific quirks

### 2.2 When to Check
Check for external modifications:
1. **Periodically** — Every 2 seconds during event loop timeout
2. **On focus** — When terminal regains focus (if detectable)
3. **On save** — Before saving a page (detect conflicts)

---

## 3. Reload Behavior

### 3.1 Reload Process
The page of a changed, new, renamed or deleted file is derived from its
filename exactly as on loading, including the decoding of `%2F` and `%25`
(`95-persistence.md` §7.1).

When external modification is detected for a page:

1. **Load new content** — Parse the modified file using `PageFile::load_from_file()`
2. **Validate content** — Run validation (missing IDs, duplicate IDs, etc.)
3. **Update document** — Replace page and blocks in `Document`
4. **Clear undo/redo** — Remove only undo/redo transactions that touch that page and
   those that build on a removed one (`clear_history_for_page(page_key)` page
   isolation, `95-persistence.md` §10.2).
   The import of an externally created page file does the same.
5. **Rebuild indices** — Update `LinkIndex` for modified blocks
6. **Update mtime** — Store new mtime in `Page` struct

### 3.2 Cursor Preservation
After reload:
- If cursor/selection is on the reloaded page:
  - **Preserve editor mode** (Edit or Select mode)
  - Try to preserve cursor/selection position by block content matching
  - If block no longer exists, move cursor/selection to first block of page
  - **Byte offset**: Reset to 0 (exact offset preservation not required)
- If cursor/selection is on a different page:
  - No cursor adjustment needed

**Mode preservation details:**
- **Edit mode**: If cursor was in Edit mode on a block, restore Edit mode on the matched block (or first block) with byte offset 0
- **Select mode**: If a block was selected in Select mode, restore Select mode with the matched block (or first block) selected

### 3.3 Multiple Modified Files
If multiple files are modified:
- Reload all modified pages in a single batch
- Preserve cursor position as described above

Block IDs and aliases can move between files outside Sinota, for example when two
files swap their names or a block is moved to another file. A loaded page then still
owns an ID or alias which its file no longer holds:
- The files on disk decide, not the order in which changes are reported. An ID or
  alias in a changed file is taken only if the file of the page that owns it still
  holds it. An unreadable file counts as still holding it.
- Pages whose files took IDs or aliases from each other are replaced together, so
  each block keeps its permanent ID on its new page.
- If the owning page cannot be replaced yet (its deletion is not confirmed, a save is
  running, its conflict copy cannot be written, or its new file is rejected), the
  changed file waits and is loaded later. Until then its page keeps its old text and is
  not written over the file. A warning is shown once, not for every attempt.
- A file on a disconnected drive (§4.2) does not count as deleted.
- A block excerpt follows its root block to the new page. The cursor stays on its block
  if that is still under the root; otherwise, also if nothing is focused any more, it
  moves to the root.
- If both files hold the ID or alias, it is a duplicate (`95-persistence.md` §10.3).
- The same applies to files that changed while Sinota was not running, if several recovered
  pages are resolved as conflicts (§4.3): first all copies are written, then the pages whose
  files are gone are removed, then the others are loaded together. A page whose copy cannot
  be written or whose file cannot be loaded does not keep the others from being loaded.

---

## 4. Error Handling

### 4.1 Parse Errors
If reloaded file has parse errors:
- Log error with details
- Keep old version of page in memory
- Do not clear undo/redo history
- Retry on next poll cycle

If a changed file exists but cannot be read, for example because another program has
locked it, the change is not forgotten: Sinota tries again until the file can be read or
is gone.

A file which is rejected because its page name or one of its aliases is taken is reported
with a warning once. It is reported again only if its content or the cause has changed, or
if it was deleted and created again. A changed `.gitignore` alone is no reason.

### 4.2 File Deletion
If file is deleted externally:
- Remove page from document
- Clear all blocks belonging to that page
- Update link indices

A page which was never saved has no file that could be deleted. A deletion reported for
its name concerns an earlier file, for example of a page that was deleted and created
again, and leaves the page as it is.

**Disconnected drive:** if a mount or the whole workspace is on a drive that is
disconnected, its files are not deleted. On Linux and macOS, Sinota notes on which mount
point of the system the folder lay when it was loaded. If that mount point is gone, cannot
be read or is an ordinary folder now, the drive is disconnected, whatever the folder left
behind holds. This does not apply if the path of the workspace leads through a symbolic
link to a folder outside that mount point now. An automount which was unmounted while idle
is mounted again by this check and does not count as disconnected. Otherwise, as for a
drive letter on Windows, Sinota recognises it while pages with a known file are loaded
from there:
- For a mount, its folder is missing, cannot be listed or is completely empty.
- For the workspace, both the pages and the journals directory are missing. On Linux and
  macOS also if another folder is at its path than the one loaded, and fewer than half of
  up to 50 loaded page files exist there. Journals count only if no other page is loaded
  and there are at least three of them. An earlier start without the drive can have created
  both directories, and the journal of its day, in the folder left behind.

Its pages then stay loaded with their unsaved text. Sinota loads nothing from the folder
left behind, writes no page and no conflict copy there and creates no folder for them.
Saving a page there fails like any other save (§4.4): an alert names the page and the
folder, and autosave retries it. Once the drive is back, the page is saved, or the change
on disk is resolved as a conflict (§4.3).
Renaming, deleting and moving such a page and pasting an image into it fail without any
change. So does pasting an image into a page of a mount while `mounts.toml` is gone with
the workspace. Pasting text works as usual.

A folder of such a drive is no target either. Moving a page into the folder of a
disconnected mount, or into any folder below it, and switching to such a folder or to one
of the disconnected workspace fail before anything is saved, created or changed, and the
dialog names the disconnected folder. The same applies to any other folder below a noted
mount point which is gone. It also applies if the path leads there through a symbolic link
or if the folder is missing. Switching to the path of the workspace stays possible if a
drive is mounted there which holds another folder with a pages or journals directory than
the one loaded.

While the workspace itself is disconnected, its unsaved text is kept for recovery on the
local computer (`95-persistence.md` §10.4). The log (`90-application-lifecycle.md` §2.1.2)
and the UI state (`95-persistence.md`, Workspace-Local UI State) create no folder in the
one left behind.

Once another folder is at the path of a mount or of the workspace, for example because the
drive is connected again, Sinota watches that one within a few seconds and loads what was
changed there in the meantime. This follows the rules for any other change outside Sinota.

A mount which was emptied, or a workspace whose two directories were deleted, on purpose
looks the same; its pages stay until the next start, and a page with unsaved text until
its folder holds a file again.

A file that is renamed, or moved to a place that is not scanned, is deleted under its
old name, unless the page continues with another file (`95-persistence.md` §2.1). The
renamed file is loaded as a new page. The old page is removed first, so the new page
keeps the block IDs and aliases in the file. Links to the old name are not rewritten.

Renaming, moving or deleting a folder counts as the same change of every page file in it.

**Folders which cannot be watched:** a subfolder which the user has no permission to read
is not watched. This affects no other folder of the workspace or of a mount. If the
workspace or a mount cannot be watched at all, the others are watched all the same.

### 4.3 File Conflicts
A **conflict** exists when a page is dirty and its file content has changed on
disk since the agreed base: the last on-disk signature Sinota loaded or wrote
for that page (`file_signature`). Content means size and content hash; a
changed modification time alone is not a change. An equal size and modification
time do not prove equal content, because swapped, copied or unpacked files can
share both, so the content is always compared. A disk state matching the
last local-save signature is an own save, not a change. An external deletion
of the file of a dirty page is also a conflict, but not a disconnected drive
(§4.2), also at recovery. If the file exists but its
state cannot be read, Sinota does not write the page: it stays dirty and the
check is retried later. An alert names the page, once until it has been saved.

If the file holds exactly what Sinota would write for the dirty page, there is no conflict.
Its content becomes the agreed base. This also applies at recovery, for example if
Sinota crashed right after it had saved the page.

A page which was never saved has no agreed base. If another file of its name exists,
for example one which is not loaded because of `.gitignore` or which appeared
after the page was created, this is a conflict too, unless the page has no text.
Sinota then loads the file without a conflict copy or warning.

Renaming or deleting such a page leaves a file with other content where it is.

Deleting any other page also deletes its file if the file was changed outside Sinota since
the agreed base. There is no comparison, conflict copy or warning: the user wants the page
to be gone, whatever its file holds. The configured strategy applies
(`95-persistence.md` §7.3).

Moving a page to another workspace fails without any change if the file of the page, or
of a linked page moved with it, was changed or created outside Sinota since the agreed
base, or cannot be read. The dialog names the page. This applies to clean pages too. Once
the change has been loaded or resolved as a conflict, the move can be repeated. If a move
fails later and a file it has deleted cannot be written again, for example because the
drive was disconnected, the page counts as unsaved and its copy in the target workspace
stays.

After a save, the agreed base is the content Sinota wrote, not what is read back
from the file: another program may have replaced it in the meantime.

While a save of a page is running, a change of its file is judged only after the save
has completed, against the base which the save has set. The page's own save is therefore
never taken for a change. A file which was replaced right after the save is loaded without
a conflict copy if nothing was edited since.

Detection points:
- The reload poll or watcher event for a dirty page.
- The save boundary: immediately before writing a page, save and autosave
  compare the current disk signature with the agreed base. This closes the
  race between the last poll and the write.

Resolution (conflict copy):
1. Sinota never overwrites or deletes the external version; the destructive
   write for that page does not happen.
2. Sinota first writes the local version as a new page named
   `<display name> (conflict YYYY-MM-DD HHMM)`, using local time; if that name
   is taken, it appends ` 2`, ` 3`, … The copy is a normal page next to the
   original file (same pages directory or mount directory; if that directory of a
   mount no longer exists, the mount's root); a copy of a journal page or of a
   page in the workspace root is created as a normal local page in the pages
   directory. The copy keeps page
   properties and block content but writes no `id::` lines and no `alias::`
   page property; its blocks get temporary IDs, so no permanent ID or alias is
   duplicated.
3. Only after the copy has been written successfully, the original page loads
   the disk version (§3.1, including page-isolated history clearing) and
   becomes clean; for an external deletion it is removed (§4.2).
4. Sinota shows a warning naming both pages, for example
   `"Plan" changed on disk; your edits were saved as "Plan (conflict
   2026-12-07 1432)"`, and logs the conflict at `warn`.
5. No copy is written while the disk version cannot be loaded (§4.1), also if it is
   rejected because of an alias of another page or together with a page which would
   be replaced with it (§3.3). In this case, and if writing the copy fails, the
   original page stays dirty and in memory and can be edited, nothing on disk
   changes, saving that page stays blocked, an error names the page and the cause,
   and the resolution is retried on the next poll or save. The recovery artifact
   keeps the unsaved text.
6. If loading the disk version fails although the copy has been written, for
   example because the file has changed in between, the
   original page stays dirty, saving it stays blocked and an error is shown.
   Sinota retries only the reload; it writes another copy only when the disk
   content or the local page content has changed since the copy, or the copy no
   longer exists. A copy which was renamed in Sinota still exists.
   The errors of steps 5 and 6 are shown once per page and cause until the conflict
   is resolved, not for every attempt.
7. Shutdown and workspace switch resolve conflicts the same way and show or
   log the warning, but write the copy also if the disk version cannot be loaded,
   because the unsaved text would be in no page otherwise.
   A workspace switch writes the copies before it opens the
   target. If it is aborted, the current workspace resolves these conflicts as
   at any other time (steps 3 to 6), including the page-isolated history
   clearing and the warning, and reuses the copies already written.
   The crash recovery artifact records each dirty page's agreed base. A page
   whose local version is already in a conflict copy is not recovered over the
   original. On recovery, a page whose file no longer matches its recorded base
   is resolved as a conflict instead of overlaying the disk version. The
   artifact also records that a page was never saved; the rules above for such a
   page apply to it at recovery.

Other pages save and reload normally. Clean pages still reload external
changes automatically. The user resolves the conflict manually by merging the
copy into the original page in Sinota or any editor and then deleting the copy.
`((id))` references keep pointing at the original page's blocks; a permanent
ID that existed only in the local version is not carried over.

No interactive prompt or merge UI is introduced. A recovery artifact written
by an older version without recorded bases is applied as before
(`95-persistence.md` §10.4).

### 4.4 Atomic Page Saves
Page saves MUST use an atomic replace workflow rather than direct in-place
rewrites of the destination file.

Required behavior:
- Write the complete Markdown payload to a temporary file in the destination
  directory
- Use a temporary filename that is not a valid Sinota page file and does not
  end in `.md`
- The temporary file is unique per save attempt and created exclusively
  (create-new); concurrent saves of the same page, or of pages whose names map
  to the same sanitised stem, never share a staged path
- A save removes only its own staged file and never another save's; staged
  files left by a crash are not loaded as pages and are not cleaned up
  automatically
- Flush the temporary file before replacing the destination
- Atomically replace the destination path with the completed temporary file
- Where supported, flush the parent directory update after replacement

Failure rules:
- If the save fails before replacement, the preexisting page file MUST remain
  unchanged
- A page whose save fails before replacement MUST remain dirty and eligible for
  a later save.
- If only flushing the parent directory fails, as on some network file systems,
  the file has been replaced: the save counts as successful and the failure is
  logged.
- Sinota MUST not expose a truncated or half-written destination page file after
  a failed save
- A page that cannot be prepared or written MUST NOT keep other pages from being
  saved. This applies to autosave, the save before a Git command, workspace switch and
  shutdown.
- Autosave retries a failed page at an interval of a few seconds, not on every
  tick. The other saves always try it.
- An alert names the page and the cause. For several pages it names one of them and
  the number of the others. Autosave shows it once per page until that page has been
  saved.

---

## 5. Configuration

### 5.1 Reload Settings
Add to configuration file (future):
```toml
[reload]
enabled = true
auto_reload = true
debounce_ms = 100
```

Notes:
- `auto_reload` remains enabled by default in v1.
- Interactive reload/conflict prompting is not introduced by this initiative.

### 5.2 Disable Reload
Allow users to disable reload:
- Via configuration file
- Via command-line flag: `--no-reload`
- Useful for debugging or when using version control

---

## 6. Implementation Notes

### 6.1 Integration Points
- **Main event loop/runtime** (`src/app/runtime/`): Process save completions and
  file-watcher events without blocking the UI thread
- **Persistence layer** (`persistence.rs`): Use existing `is_externally_modified()`
- **Command executor** (`command.rs`): Clear undo/redo history
- **Link index** (`indexing.rs`): Rebuild indices for modified pages

### 6.2 State Management
Track reload state in application:
```rust
struct ReloadState {
    enabled: bool,
    pending_local_saves: HashMap<PageKey, PendingLocalSave>,
}

struct PendingLocalSave {
    dirty_generation: u64,
    expected_content_hash: u64,
    expected_size_bytes: u64,
}
```

Additional runtime rules:
- Pending local-save records MUST be registered before asynchronous writes
  start.
- Matching own-save watcher events MUST be suppressed from the reload path.
- Failed writes MUST not leave stale suppression state behind.

---

## 7. Testing Strategy

### 7.1 Unit Tests
- Test `is_externally_modified()` with various mtime scenarios
- Test reload logic with mock file system
- Test cursor preservation logic

### 7.2 Integration Tests
- Modify file externally, verify reload
- Delete file externally, verify removal
- Modify multiple files, verify batch reload
- Test undo/redo history clearing
- Verify atomic saves leave the old page intact when the pre-replace write fails
- Verify watcher/reload handling stays correct when page saves surface as final
  target-path create/rename events
- Conflict before and after a poll, at the save boundary, by external
  deletion, with several dirty pages, and with a failing copy write: both
  versions survive and unrelated pages save normally (§4.3)
- Change a file while a save of its page is running: it is loaded after the save, with a
  copy only if the page was edited since (§4.3)
- Conflict with a file which cannot be loaded: no copy and one error until it can be, and
  one copy when quitting or switching the workspace (§4.3)
- Start with a subfolder which cannot be read, in the workspace and in a mount: changes of
  all other files are loaded (§4.2)
- Reject a file because of an alias: one warning until its content or the cause changes, or
  the file is created again (§4.1)

### 8.3 Manual Testing
- Edit file in VS Code while Sinota is running
- Delete file in file manager
- Modify file with conflicting changes

---
