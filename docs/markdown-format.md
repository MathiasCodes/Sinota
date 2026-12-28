# Sinota native Markdown format v1

**Status:** Accepted v1 (2026-12-07). The statements below describe what
Sinota reads and writes; the fixtures in `tests/fixtures/markdown-v1/` are
asserted by `tests/markdown_v1_fixtures.rs`.

**Scope:** On-disk page and journal Markdown. Application configuration,
workspace metadata, mounts and crash-recovery artefacts have separate formats.
A workspace records this format as `format_version = 1` in
`.sinota/workspace.toml`; Sinota refuses to open a workspace with a newer
or unreadable format version.

**Canonical specification:** `spec/95-persistence.md` (with domain-specific
extensions in `spec/80-journal-model.md`,
`spec/147-mountable-markdown-directories.md`,
`spec/179-block-templates.md`, and `spec/180-task-cockpit.md`).
The fixture catalogue is
[`tests/fixtures/markdown-v1/README.md`](../tests/fixtures/markdown-v1/README.md).

## 1. Compatibility promise

A **native v1 document** is one whose structure conforms to the rules below.

1. Future Sinota releases MUST be able to read native v1 content without
   silently altering its logical block hierarchy, meaningful text,
   frontmatter, stable references or recognised metadata.
2. Future changes to the meaning or storage representation of native v1
   content MUST use an explicit, safeguarded migration, or reject writes
   without changing the original source.
3. Unknown ordinary `key:: value` lines MUST remain editable text and MUST
   survive normal read/save/reload cycles, subject to the documented whitespace
   normalisation.
4. User-visible blocks, page identities, referenced block identities and
   link destinations MUST not be silently discarded, reassigned or redirected.
5. A supported format does **not** imply byte-for-byte identical output:
   the serializer uses canonical indentation, metadata ordering and a
   specified line-ending policy.
6. Unsupported or ambiguous input is **not** automatically part of the
   permanent v1 contract just because a tolerant parser currently accepts it.
   Sinota MUST not claim a lossless import capability for arbitrary Markdown.

The strongest guarantees apply to native v1 input, not to an arbitrary
`.md` file copied from another application.

## 2. Encoding and location

- Files are UTF-8 text with extension `.md`.
- A normal page created by Sinota is stored as
  `<workspace>/<pages_directory>/<encoded-display-name>.md`.
  The default pages directory is `pages/`.
- A journal is stored as
  `<workspace>/<journal_directory>/YYYY_MM_DD.md` or
  `<workspace>/<journal_directory>/YYYY/YYYY_MM_DD.md`,
  depending on `journal_year_subdir`. The default journal directory
  is `journals/`; the default is no year subdirectory.
- Existing root-level Markdown pages can be discovered for compatibility;
  their location is **not** the canonical destination for newly created pages.
- Mounted external directories are additional read-write content roots,
  not separate journal directories. Their `.md` files are recursively
  discovered and use normal page identities.
- Assets, including pasted images, are ordinary files in an
  `assets_directory` relative to the owning content root. A Markdown
  image reference is text in the containing block; asset bytes are outside
  the Markdown v1 file contract.

### 2.1 Page identity and file names

The display name is derived from the normal-page filename (minus `.md`);
the canonical page key is derived by trimming, collapsing whitespace and
lowercasing the display name. Display-name case is retained for filenames.
The reverse mapping from canonical page key to display name is not possible.

Filename escaping applies **in this order**:

| Display-name characters | Filename encoding |
| --- | --- |
| Literal `%` | `%25` |
| Slash `/` | `%2F` |
| Other supported characters | Unchanged |

Decoding recognises `%2F`, `%2f` and `%25`. For example:

| Display name | Filename |
| --- | --- |
| `Work/Project Alpha` | `Work%2FProject Alpha.md` |
| `Notes%2F2026` | `Notes%252F2026.md` |
| `A___B` | `A___B.md` |

Names containing any of `\ : * ? " < > |` are outside the allowed
display-name set. A name whose part before the first `.` is a Windows-reserved
device name (`CON`, `PRN`, `AUX`, `NUL`, `COM1`-`COM9`, `LPT1`-`LPT9`, any
case) is rejected on every platform. Trailing dots and spaces are allowed. Journal filenames use underscores between date
components; normal pages do not interpret underscores as hierarchy.

**Known limits:** Malformed percent escapes and filesystem case-only
collisions (two page names that differ only by case) are not guarded. Avoid
them in workspaces shared between platforms.

## 3. Page properties (frontmatter)

**Accepted v1 decision (2026-11-01):** A native page starts either
directly with a Sinota content block (`- `) or with page frontmatter
consisting of `key:: value` / `key::` property lines and optional blank
separator lines, followed by a content block. There is no native free-form
preamble. It is **not** YAML frontmatter and does not use `---` delimiters.
When saving a property-only page, Sinota writes an empty content block
(`- `) after its properties.

```markdown
tags:: project, work
alias:: Project Alpha, Alpha
status:: active
- First content block
    - A child block
```

- Native frontmatter property lines use `key:: value` or `key::` for an
  empty value. The key must be nonempty, with no whitespace or colon.
  Whitespace around lines may be preserved, but a line that is not a valid
  property or an empty separator is **not native v1 frontmatter**.
- Each frontmatter line is stored as a separate property block containing
  the complete original line. Tolerant parsing may also preserve invalid
  lines as property blocks for compatibility; that preservation alone does
  not make the source native v1.
- Duplicate property lines remain separate, ordered lines; they are not
  automatically combined, sorted or removed.
- Internal blank frontmatter lines are preserved. **Trailing blank lines at
  the end of the frontmatter area are removed when saving.**
- The frontmatter is not otherwise trimmed or normalised. An empty page
  may be represented with one empty content block (`- `).
- Journals may contain such lines; Sinota preserves them on disk but does
  not show them in the journal UI.
- Aliases and tags can contain comma-separated values. The consumer may
  trim whitespace around values for lookup without changing the source text.

**Native v1 boundary:** Any free-standing heading (`# Heading`) or prose
line before the first content block is foreign Markdown, even when valid
`key:: value` lines precede it. The existing normal-page parser has a
heading-recovery heuristic, and the frontmatter parser tolerates other
non-property lines. Both are **best-effort foreign-input behaviour**, not
part of the native v1 compatibility promise. YAML `---` frontmatter is
likewise non-native. Opening/importing such a file must not rewrite it;
a later save may normalise or lose such content (§8).

## 4. Content blocks and hierarchy

A native content block begins with `- ` (dash followed by a space);
an empty block is `- ` with no further text. A root block has no
indentation. Each child level adds **four spaces** before its bullet.
Root and sibling order is significant.

```markdown
- Root
    - First child
        - Grandchild
    - Second child
- Another root
```

- Each block owns its first line, its continuation lines and an ordered
  list of child blocks. A child is **not** a separate paragraph of its parent.
- A continuation line has the block's indentation plus **two structural
  spaces** and belongs to that block. A hard line break in the stored
  logical text is a newline, not a new block.
- A blank continuation line is an empty logical text line and is emitted
  with the structural prefix.
- Code-fence content is still part of the containing block; fence
  delimiters are ordinary textual lines.
- A line beginning with `- ` after leading whitespace **outside** a
  fenced code span starts another block, not ordinary continuation prose.
  Literal list-looking lines in a block should be written inside a
  supported fenced snippet or expressed without a new `- ` marker.

```markdown
- First line
  Second line of the same block
  Third line of the same block
    - A child, not a continuation
```

### 4.1 Fenced snippets

**Accepted v1 decision (2026-11-01):** Native fenced snippets use
**exactly three backticks** as the opening and closing delimiter, with an
optional language identifier after the opening delimiter (for example
`` ```rust ``). A block may start with the opening delimiter or include
it on a continuation line. The closing delimiter is a line containing
exactly three backticks, aside from the block's structural indentation.
Tilde fences (`~~~`), differently sized backtick delimiters and
CommonMark's more general fence matching are not native v1 syntax.

Within an open fence:

- Lines that look like `- `, `id::` or `collapsed::` remain **text**,
  rather than starting child blocks or changing block metadata.
- Structural continuation indentation is removed when reading; any
  remaining leading whitespace inside the code is content and must survive
  save/reload.

**Parser limitation:** The current detector toggles on lines beginning
with at least three backticks; it does not distinguish a four-backtick
delimiter or verify matching opening and closing lengths. That tolerant
implementation detail is **not** an additional v1 guarantee. The
exact-three-backtick fixture (`Fenced Code.md`) is asserted by the fixture
tests; other fence variants are foreign input (§8). Observed: a four-backtick
fence happens to survive a save unchanged, a tilde fence does not (§8). Nested
or unclosed fences remain outside the guaranteed native subset.

## 5. Block properties and identity

Metadata lines are written under a block as continuations, generally after
the ordinary block text:

```markdown
- A referenced block
  A second line
  id:: 7932eb1d-027d-4df5-a4eb-54b2e98bbf31
  collapsed:: true
```

The property-line grammar is `key:: value` (or `key::` with empty
value), where the key is non-empty and contains neither whitespace nor
a colon. A separator other than a space after `::` is not a property
separator. Recognised metadata keys are **exactly lowercase**:

- `id:: <UUID>` with a valid UUID assigns a **permanent block ID**.
  IDs are otherwise temporary/in-memory and are not written.
  Permanent IDs, once assigned, remain stable on disk.
- `collapsed:: true` persists the collapsed state.
  `collapsed:: false` is accepted, but the serializer omits false state.
**Accepted v1 decision (2026-10-31):** `id::` and `collapsed::` are
reserved block-metadata keys and are not available for ordinary prose
properties outside a fenced snippet. This reservation applies to the
exact lowercase keys when they match the metadata grammar: `id::` requires a
valid UUID; an invalid UUID remains ordinary block text; `collapsed::` accepts
a value, but only `true` sets the collapsed state. An exact metadata-shaped
line added as text may therefore become metadata on the next reload.
Higher-level features MUST NOT repurpose these two keys with a different
meaning. Spellings such as `ID::` or `Collapsed::` do not match the
reserved metadata keys and remain ordinary text.

- Every other `key:: value` continuation line, even if an application
  interprets it for display or querying, remains ordinary editable
  block text. This includes `due::`, `priority::`, `template::`, `list::`
  and unknown keys. Their order relative to other text matters.
- Inside code fences, metadata-looking lines are plain text.
- Duplicate or malformed metadata has parser-specific tolerant handling;
  it is **not** a normative way to encode additional values.

The serializer writes the block's text first, followed by `id::` and then
`collapsed:: true` if present. If the text has a `- ` line, or a line with only
`-`, outside a code fence, the metadata is written directly before the first
such line, because that line starts a new block when the file is read again.
No `id::` is written for temporary IDs. A line deliberately matching a reserved metadata key must not be relied on
to survive as ordinary text outside a code fence.

A block reference is written `((UUID))` and points to the block with that
permanent ID. References to nonexistent IDs remain source text, not a request
to delete or redirect them. Permanent IDs MUST be globally unambiguous across
loaded pages and mounts. When the same ID occurs more than once, the first
occurrence keeps it and later occurrences lose their `id::` line on their
page's next save (`spec/95-persistence.md` §10.3).

## 6. Links, templates and tasks

Ordinary wiki links use `[[Page Name]]`. Their targets are resolved
against canonical page keys, aliases and existing journal rules.
Recognised Markdown link syntax may also contain wiki targets, e.g.
`[Label]([[Page Name]])`. Link text remains stored in the source block.
A page rename may update recognised link targets according to
`95-persistence.md` §7.3; labels and unrelated prose must not be rewritten.

Template metadata `template::` remains an ordinary block-text line
subject to the template feature's interpretation; it does not introduce
an independent file format.

The line `list:: numbered` displays the children of its block, or in
frontmatter the root blocks of the page, with numbers instead of bullets.
Numbers are never stored: every block is still written as a `- ` bullet, and
a `1. ` line is not a block.

Task source blocks use an exact beginning-of-text prefix:
`TODO `, `DOING ` or `DONE `. Their metadata remains normal
continuation text:

```markdown
- TODO Review proposal
  due:: 2026-10-27
  priority:: high
- TODO Submit expenses
  due:: [[2026-10-27]]
- DOING Draft notes
- DONE Archive report
```

- Valid `due::` values are strict, real `YYYY-MM-DD` dates, either
  plain or surrounded by `[[...]]`; only the linked representation
  creates a normal journal backlink.
- Valid priorities are exactly `high`, `normal`, `low`, while
  absent priority means `normal` for task interpretation.
- Task property names are interpreted case-insensitively **only within
  that feature**. Their source spelling and indentation remain text.
- Duplicate or malformed due/priority lines remain untouched text;
  task interpretation reports them as ambiguous or invalid.
- `Due: [[2026-10-27]]` is ordinary prose and is not a due property.

## 7. Canonical serialisation versus acceptable input

For native files Sinota writes:

| Aspect | Canonical output |
| --- | --- |
| Block bullet | `- ` |
| Hierarchy | Four spaces per level |
| Block continuation | Block depth indentation plus two spaces |
| Metadata | Ordinary text first, then `id::`, then `collapsed:: true`; before a `- ` line in the text (§5) |
| Temporary IDs | Not written |
| Frontmatter | Original lines/order, except trailing blank property lines |
| Text line endings | Detect LF or CRLF from an existing file; mixed or absent line endings use platform native |
| New files | Platform-native line endings: LF on Linux, CRLF on Windows |
| Content end | Normal block serialization terminates with a line ending |

Sinota tolerates some other indentation widths and malformed layouts on
load, but may normalise them on save. A normalisation is safe only when
logical text, hierarchy, stable identities and other native invariants
remain intact. Source formatting outside the native subset is not
guaranteed to survive.

## 8. Foreign Markdown and mounted roots

Mounted files remain **read-write by default**. There is no per-file
read-only mode, unlock command or approval dialog.

- Merely opening/importing a file MUST NOT rewrite its content. The fixture
  tests assert only that reading a page file via `PageFile::load_from_file`
  does not write it; other application open paths are not covered by them.
- Saving re-serialises the page in the native format. Constructs outside
  it may be normalised or lost; the Alpha does not detect or block such
  saves. Keep mounted foreign Markdown under version control or backed up.
- Observed behaviour of one save of each `foreign/` fixture follows
  (asserted by `tests/markdown_v1_fixtures.rs`).

| Construct | Loaded as | After one save |
| --- | --- | --- |
| Leading `#`-`####` heading (normal page) | Heading ends frontmatter and starts a content block that absorbs the following unbulleted lines | Written as `- # Heading` with the absorbed lines as continuation; structure changed |
| Leading prose lines | Property blocks | Written back unchanged |
| Property lines mixed with prose | Property blocks | Written back unchanged |
| Tilde fence | Not a fence: the inner `- ` line becomes a child block, the closing fence line becomes its continuation | Indentation and hierarchy changed; the `id::` line stays continuation text (its value is not a UUID) |
| Four-backtick fence | Treated as a fence by the tolerant detector | Written back unchanged (incidental, not a guarantee) |
| YAML `---` frontmatter | `---` and `key: value` lines become property blocks; a `- item` list line becomes a content block that absorbs the closing `---` | List item re-indented and closing `---` moved into it; structure changed |

Journals keep every unbulleted line before the first block as a property
line, including headings.
- Concurrent external edits are governed separately by
  `spec/96-file-reload.md` §4.3: a page with unsaved changes whose file
  changed on disk is saved as a conflict copy next to the original, the disk
  version is loaded and nothing is overwritten. While the disk version cannot
  be loaded, the changes stay in the page and no copy is written.

Examples outside guaranteed native support include arbitrary
GitHub-Flavoured Markdown tables, YAML frontmatter, leading ATX
headings, `*`/`+` list trees, and unsupported fence variants.
They may be readable through the tolerant parser but are not
automatically lossless or safe to rewrite.

## 9. Fixtures and verification

The fixture catalogue supplies native positive cases and foreign/invalid
negative cases. `tests/markdown_v1_fixtures.rs` asserts every native
fixture through a real page save and load (`PageFile::save_to_file`,
`PageFile::load_from_file`) and records the observed load and save
behaviour of foreign input. The tests compare line-ending-neutral text;
line endings are covered by `src/core/persistence/line_ending_tests.rs`.
Their Windows run is recorded before the Alpha.
Duplicate permanent IDs across roots and recovery are covered by the
persistence tests of `spec/95-persistence.md` §10.3; external conflict
handling is specified in `spec/96-file-reload.md` §4.3.

**Accepted product decision (2026-10-31):** `id::` (valid UUID)
and `collapsed::` are permanently reserved as block metadata outside
fenced snippets. Ordinary properties remain part of block text.

**Accepted product decision (2026-11-01):** Only exact
three-backtick fenced snippets are native v1; tilde fences and extended
backtick lengths are foreign syntax, even if the current tolerant parser
recognises some of them.

**Accepted product decision (2026-11-01):** Standalone headings and
prose before the first content block are foreign Markdown, not native
frontmatter; only valid property lines and blank separators qualify.

**Accepted product decision:** Native v1 is a semantic, not byte-preserving,
contract (§1 item 5, §7).

**Accepted product decision (2026-12-07):** This document is accepted as
native Markdown v1.
