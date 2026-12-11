# Concept: Faster Startup ("Loading document...")

**Status:** Analysis record; non-canonical. It does not change any spec and does
not start or number an initiative.

## Question

On a Windows test machine, startup takes several seconds and most of the time is
spent while "Loading document..." is shown. Can persisting caches or indices
make this faster?

## What runs during each progress line

| Line | Work (code) |
|---|---|
| Preparing workspace... | Mounts, Git root discovery (`bootstrap.rs`, `workspace_open/mod.rs`) |
| Checking Git... | Retained-stash scan, startup pull/rebase batch for all roots |
| Loading document... | `load_document` (walk, read, parse every `.md` file), `validate_global_uniqueness`, `recover_dirty_pages` |
| Preparing editor... | `create_executor_from_document`, then `set_link_schemes`, which runs the full `LinkIndex::rebuild_from_document_with_schemes` |
| Entering terminal interface... | Raw mode, alternate screen, first frame |

The link index is **not** built during "Loading document..."; it is built
during "Preparing editor...".

## Measurements (2026-11-25, Windows test machine, release build 0.185.3)

Workspace `notes/main` with mount `kb` (`notes/knowledge`): 1007 pages,
25,986 blocks, 3.2 MB of Markdown.

End-to-end, real `sinota.exe` in a ConPTY, on a copy of the workspace,
timestamps of the progress lines:

| Scenario | Document stage | Editor stage | Git stage | Until TUI |
|---|---|---|---|---|
| Git off, files warm (4 runs) | 160-170 ms | 280-290 ms | - | 0.48-0.49 s |
| Git off, first read of freshly copied files | **9.9 s** | 0.37 s | - | 10.4 s |
| Git on (default config, pull from OneDrive bare repos), warm | 160 ms | 290 ms | 1.75 s | 2.26 s |
| Git on, first run | 180 ms | 290 ms | 3.3 s | 3.8 s |

Breakdown of the warm load path (instrumented example against the library):

| Step | Time |
|---|---|
| `load_document` total | 155-175 ms |
| Metadata + read of all files | 84 ms |
| Markdown parsing only | 15 ms |
| `LinkIndex` rebuild | 265-295 ms |

Raw file access on fresh copies (776 files from `journals` and `pages`):

| Access | Cold | Warm |
|---|---|---|
| Metadata via directory enumeration (no open) | 43 ms | - |
| Metadata per path (no data access) | 79 ms | - |
| Open for read (no read) | 1.7 s | - |
| Read all files | 1.7 s | 35 ms |
| Read all files, 8 threads | 1.9 s | - |

Windows Defender real-time protection is active on the machine.

First records from `startup-timing.log` on the real workspace (Initiative 186,
default Git configuration, first start of a newly built `sinota.exe`):

| Start | git_ms | document_ms | editor_ms | total_ms |
|---|---|---|---|---|
| 1 | 883 | 10,800 | 305 | 12,127 |
| 2-4 | 621-717 | 155-163 | 282-303 | 1,097-1,198 |

The first start was cold although other processes had read the same files
about 30 minutes earlier. Whether the scanner re-checks files for a newly seen
executable is not verified.

## Findings

1. **CPU work is not the problem.** Parsing and building the document take
   well under 200 ms; the link index takes under 300 ms.
2. **The cost is the first open of each file for reading.** On a cold file,
   opening it for read costs about 2-10 ms, consistent with the on-access scan
   of the real-time virus scanner. Once a file has been opened, later opens
   are fast. Metadata queries without data access are cheap even when cold.
3. **Parallel reading does not help** (1.9 s versus 1.7 s sequential).
4. **When files are cold in daily use is not measured.** The cold case was
   reproduced with freshly copied files. That the scanner's cache is reset by
   reboots and signature updates is an assumption; the stage timings on the
   real workspace in daily use are not yet known (see step 0).
5. **With the default Git configuration, Git is the largest warm cost**
   (about 1.75 s for the pull from the OneDrive bare repositories). This is
   shown as "Checking Git...", not as "Loading document...".

## Options

### A. Persistent page snapshot cache (recommended)

Persist the parsed pages so that startup does not open unchanged files at all.

- Store `.sinota/cache/` in the workspace (local, gitignored like
  `.sinota/log/`). One cache file per workspace, keyed by root alias and
  relative path, covering mounts too.
- Validate each entry with size and modification time from the directory
  walk. On Windows, `DirEntry::metadata()` comes from the directory
  enumeration and does not open the file.
- On a hit, take the parsed page, blocks, line ending and `FileSignature`
  from the cache. On a miss, read and parse as today and update the entry.
  Drop entries for deleted files.
- The cache is purely derived data: an unknown version, a different app
  version or any read error means "ignore and load normally". Write it
  atomically, at the latest on shutdown.
- Expected effect: the cold Document stage shrinks from seconds to the time
  for reading one cache file plus the changed files (to be measured; the cache
  file itself is scanned once).

Points to settle in the spec:

- **False hits:** a file changed with the same size and modification time
  would be served from the cache. This is rare (Git and editors update the
  modification time) but possible on coarse-timestamp file systems or with
  tools that preserve times. Option: verify content hashes in the background
  after the TUI starts and reload differing pages through the existing reload
  path (spec 96).
- **Hash stability:** `content_hash` uses `DefaultHasher`, which is not
  guaranteed to be stable across Rust versions. Either invalidate the cache on
  every app version change or switch to a stable hash.
- **Temporary block IDs** would become stable across sessions if they are
  cached. Check that nothing relies on fresh IDs per load (view-state
  restore, recovery artefact).
- **Interaction with startup Git, recovery and the file watcher:** the cache
  is validated after Git, so pulled files are misses and are read normally.

Risk: touches persistence and platform-specific behaviour, so it is a risky
initiative with reviews.

### B. Persist the link index (spec 61 §6)

Spec 61 §6 already says the index SHOULD be persistable. It saves at most the
~290 ms of the Editor stage and does nothing for cold files. Block IDs are
temporary, so forward links can only be cached together with the page (an
extension of option A: store each block's forward links in the page entry).
Do it after A, if at all.

### C. Cheaper index rebuild (small, independent)

`rebuild_from_document_with_schemes` calls `is_in_template_subtree` for every
block, which converts the text of every ancestor to a `String`. Computing
template membership once per page tree would cut part of the 290 ms. Low risk;
worth a simple task once a measurement confirms the share.

### D. Show the TUI first and load in the background

Load the startup page synchronously and the rest in a background thread. This
changes state ownership and the startup order in spec 90 (one complete
document load before the workspace becomes interactive), and backlinks, Quick
Open and the task cockpit would be incomplete for a while. Too costly for the
expected gain compared with A.

### Rejected

- **Parallel file reading:** measured no gain.
- **Virus-scanner exclusion for the notes folders:** needs admin rights or IT;
  not available for the team.

## Recommendation

0. **Measure in daily use first:** log the duration of each startup stage
   (`log_event!` at info level with milliseconds). A few days of logs show how
   often the cold case occurs on the real workspace and confirm the scanner
   hypothesis. A small task without user-visible change.
1. If confirmed: **option A** as an initiative, with option B as an optional
   later extension.
2. Independently: option C as a small task, and a separate look at the Git
   stage (1.75 s warm) if it bothers in daily use.

## Outcome (2026-11-27)

Startup timings over three days on the Windows test machine (10 starts, default Git
configuration): every start after a reboot or a Defender signature update
(about every 4 hours) was cold, with `document_ms` of 9,886-11,655 and
`total_ms` of 11,804-13,481; immediate restarts were warm (`document_ms`
145-176, `total_ms` about 1,100-1,300). Each cold start was preceded by a
reboot or a signature update.

Option A was implemented as Initiative 187 (opt-in `[persistence] page_cache`,
default off; validation by size and modification time; files modified within
3 s before a load are not cached). On cold copies of the 1012-page workspace
it cut `document_ms` from 3.7-5.7 s to 0.10-0.13 s, with a 7.9 MB cache file.

**Decision: not integrated.** In normal use Sinota starts automatically with
Windows and runs all day, so only one cold start per day remains, during
login. The saving does not justify the permanent cost:

- about 2,000 lines of code and tests in the load path;
- a maintenance rule (bump the cache format version on every change to the
  per-file load result) that only a comment enforces;
- an accepted data-loss risk when content changes but size and modification
  time do not, or when clocks jump back;
- a second plain-text copy of all notes, including mounted ones, in the
  workspace.

The implementation (spec 187, tasks 187A-187D) was discarded and is not kept
in the repository. Reconsider the approach if Sinota is restarted often, used
by many people with large workspaces, or if `startup-timing.log` shows a
different pattern; this record then serves as the starting point. Options B to D remain open;
the Git stage (0.6-1.5 s warm) is the largest remaining warm cost.
