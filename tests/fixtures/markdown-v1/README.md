# Native Markdown v1 fixture catalogue

**Status:** Accepted v1 (2026-12-07). Every native fixture is
asserted by `tests/markdown_v1_fixtures.rs`; foreign fixtures record observed
behaviour. The native contract is `docs/markdown-format.md`.

Each fixture is a UTF-8 `.md` file, stored under `pages/`,
`journals/` or `foreign/` to identify how it should be interpreted.
Tests must create an isolated workspace rather than accidentally loading
foreign negative fixtures alongside native content.

## Native fixture cases

| Fixture | Required logical interpretation |
| --- | --- |
| `pages/Hierarchy.md` | Two root blocks; first root owns a hard line break and two children; first child has one grandchild; second child has one continuation line; order and text preserved |
| `pages/Properties and Links.md` | Three ordered frontmatter lines; referenced root has ordinary `owner::` and `custom::` text, one permanent UUID and collapsed state; a later block references the same UUID |
| `pages/Reserved Metadata.md` | Valid lowercase `id::` and `collapsed:: true` are reserved metadata; invalid `id::` and mixed-case variants remain text; `collapsed:: false` does not survive as explicit false metadata on save |
| `pages/Tasks.md` | Four blocks; TODO, TODO, DOING, DONE; first due date plain with no backlink; second due date linked with backlink; priority text remains source text |
| `pages/Fenced Code.md` | First root starts a native three-backtick fenced snippet with a language identifier; internal `- this line` is *not* a child, and internal `id::` is *not* metadata; exactly one child follows the closed fence; second root contains nested quote/attribution convention |
| `journals/2026_10_27.md` | Journal identity is 2026-10-27; two ordered roots with a nested TODO and hard-line-break continuation; `tags::` is preserved on disk but not shown in the journal UI (UI hiding is covered by `test_property_rendering_journal_page` in `src/ui/tests/page_tests/property_rendering_tests.rs` and `tests/integration_journal_properties.rs`) |
| `pages/Numbered List.md` | Frontmatter `list:: numbered` and the same line as ordinary text of the first root, which owns two children; both lines are preserved verbatim |
| `pages/Empty.md` | One empty root content block; canonical saved form `- ` followed by a line ending |
| `pages/Work%2FAlpha.md` | Display name `Work/Alpha`, page key `work/alpha`, two levels of blocks and preserved alias |
| `pages/Literal%252FSlug.md` | Display name `Literal%2FSlug`: literal percent escape-looking characters are not decoded to a hierarchy separator |
| `pages/Unicode.md` | Keep multilingual and combining-mark text, hard line breaks, an empty continuation line and one child block without invalid UTF-8 slicing |

These files intentionally use canonical 4-space child indentation and
2-space structural continuations. They do not attempt to test every tolerated
input style.

## Non-native / foreign fixture cases

Observed behaviour, asserted by `foreign_fixtures_record_load_result_and_single_save_output`
in `tests/markdown_v1_fixtures.rs`. Reading a page file via `PageFile::load_from_file` does not write it
(other application open paths are not covered); "after one
save" is what the unguarded Alpha writes.

| Fixture | Reason it is outside native v1 | Loaded as / after one save |
| --- | --- | --- |
| `foreign/Leading Heading.md` | Leading ATX heading and prose are not native bullet blocks/frontmatter | Heading starts a content block that absorbs the following unbulleted lines; saved as `- # Heading` with continuation lines (structure changed) |
| `foreign/Leading Prose.md` | Free-standing prose before the first `- ` block | Prose lines become property blocks; saved back unchanged |
| `foreign/Mixed Preamble.md` | Property lines mixed with an unbulleted prose line | All preamble lines become property blocks; saved back unchanged |
| `foreign/Tilde Fence.md` | Tilde fence is not recognised by the triple-backtick detector | Inner bullet becomes a child block, closing fence line its continuation; saved with changed indentation and hierarchy |
| `foreign/Extended Backtick Fence.md` | Four-backtick delimiters are outside native v1 | Tolerant detector treats it as a fence; saved back unchanged (incidental, not a guarantee) |
| `foreign/YAML Frontmatter.md` | YAML frontmatter and YAML list are not native page properties | `---` and `key: value` lines become property blocks; the list item becomes a content block absorbing the closing `---`; saved re-indented (structure changed) |

**Accepted v1 boundary (2026-11-01):** Only property-shaped lines
(`key:: value` / `key::`) and optional blank separators may precede the
first native `- ` block. Leading headings, prose and mixed property/prose
preambles are foreign input. The tolerant parser may still open them.

These fixtures document classification and observed behaviour, not save
guards: the Alpha does not block saves that normalise or lose foreign
constructs. Never promise
comprehensive CommonMark/GFM support.

## Golden-test contract

For each native input, `tests/markdown_v1_fixtures.rs`:

1. Copies the file into a temporary directory under its own file name.
2. Loads it with `PageFile::load_from_file` and asserts page identity,
   roots, ordered children, logical multiline text, frontmatter, permanent
   IDs and collapse state. Link backlinks and task interpretation are
   covered by `plain_due_never_creates_journal_backlinks_after_save_and_reload`
   and `linked_due_backlinks_track_move_undo_redo_remove_and_persistence`
   (`src/core/commands/editing/task_properties.rs`) and
   `src/core/format/task_metadata.rs`.
3. Saves with `PageFile::save_to_file`, reloads, compares semantics and
   checks that a second save is byte-identical.

Fixture output is not byte-identical in every case (semantic, not
byte-preserving format). The only fixture whose saved bytes differ from the
source is `Reserved Metadata.md` (`collapsed:: false` is omitted).

LF/CRLF handling is covered by `src/core/persistence/line_ending_tests.rs`;
the fixture tests compare line-ending-neutral text.

## Related tests

- Duplicate permanent UUIDs across two pages, mounts and recovery overlay
  are covered by the persistence tests for `spec/95-persistence.md` §10.3
  (`src/core/persistence/tests.rs`, `src/core/reload/tests.rs`).
- Reserved Windows names are rejected and trailing dots and spaces are
  allowed (`spec/95-persistence.md`); malformed escaped filenames and
  case-only name collisions are not guarded.
- External-editor conflicts: `spec/96-file-reload.md` §4.3.
- Unsupported future workspace formats: `spec/97-workspace-management.md`
  §2.6.

### Deliberate omissions

No guarantee that arbitrary foreign Markdown round-trips unchanged; no
per-file format-version header; no migration.
