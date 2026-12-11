# Concept: Structured Clipboard Paste

**Status:** Product discussion record; non-canonical draft for a future initiative after Initiative 173. This document is not an accepted implementation contract, does not change `spec/70-clipboard-integration.md`, and does not start or number an initiative.

## Motivation

Copying a passage from an HTML email, document, or another application can produce several paragraphs, nested lists, and tables. In Select mode, Sinota should turn that passage into useful, ordered block structure rather than placing it in one multiline block. The user should remain able to choose Edit mode to paste at the cursor inside the current block.

## Product decisions from the discussion

### Mode and insertion placement

- Retain the deliberate mode distinction. Edit mode pastes into the current block at the cursor; Select mode creates blocks.
- Retain the existing Select-mode insertion anchors rather than silently changing them. Recognized block-list content is inserted as siblings **after** the selected block and its existing subtree. Plain-text content creates children of the selected block; splitting that content into multiple blocks creates multiple children rather than one multiline child.
- Mixed content beginning with ordinary text remains in that child-placement category. For example, pasting `Topic\n- First\n- Second\nAfterword` under a selected block makes `Topic` and `Afterword` children of the selection and `First` and `Second` children of `Topic`.
- Existing special cases for a single empty, childless selected block and for a multi-block selection are not being changed by this placement decision. Their interaction with the new parsing needs explicit acceptance tests.

### Plain-text fallback

- Every non-empty physical line becomes a separate block. Ignore blank lines; do not create empty blocks. A blank line is not necessary to end a list.
- Plain-text line-ending bytes do not reliably identify a source application's Return versus Shift+Return. The per-non-empty-line fallback is intentional even when it turns a source soft line break into separate blocks: users find merging easier than splitting a large block.
- Recognize ordinary Markdown bullets, copied bullet glyphs such as `•` and `◦`, and numbered entries such as `1.` as list entries. Strip purely decorative bullet markers when creating blocks; retain ordered-list numbers in block text so numbering remains visible. Exact marker grammar remains to be specified.
- Indentation, not the bullet glyph or marker shape, determines list depth in plain text. Differing bullet glyphs without indentation remain on the same level.
- A list immediately following an ordinary text block belongs under that block. Its items are siblings; deeper-indented items belong under the appropriate preceding item. An indented non-list line that clearly belongs under an item becomes its own child block, not a continuation inside the item. A subsequent unindented ordinary line returns to the level of the list's introductory text block, with or without a blank line.

### HTML structure and headings

- In Select mode, prefer usable HTML structure when the clipboard offers both HTML and plain text; use the plain-text rules if HTML structure is unavailable or unusable. Do not discard portions of a copied passage in the process.
- Represent HTML paragraph and heading boundaries as blocks, but retain a source `<br>` within a paragraph as a line break in that block. Preserve the order and nesting of structurally nested lists.
- A heading owns the following content as children until another heading of the same or a higher level begins. A lower-level heading is a child of the relevant higher-level heading. For example, `# Topic`, `## Subtopic`, `Paragraph`, `# Next topic` forms two sibling top-level headings; `Subtopic` is under `Topic` and `Paragraph` is under `Subtopic`.
- An introductory text block immediately followed by a list owns that list, even inside a heading section: `# Topic`, `Introduction`, `- A`, `- B` places `Introduction` under `Topic` and `A`/`B` under `Introduction`.

### Tables

- HTML tables within mixed copied content are part of the intended future initiative rather than an optional extra that may simply be dropped. Preserve surrounding paragraphs, links where possible, and the source order. Multiple tables each become a separate block in their original position.
- A converted Markdown pipe table must live entirely inside one Sinota block; its rows are not subject to the ordinary per-line split rule. This follows `spec/60-content-formatting.md` §3.5.2.
- A table's *position in the hierarchy* follows the source structure/indentation, not a rule that attaches it to the preceding paragraph. For `# Topic`, `Introduction`, `[table]`, `Afterword` at the same source level, all three content blocks are sibling children of `Topic`. A table genuinely nested under a list item belongs under that item.

## Current specification and implementation to reconcile later

- `spec/70-clipboard-integration.md` §5.2–5.3 currently distinguishes block text (first nonblank line starts with `- ` at column zero, then sibling insertion) from other plain text (one child block). The new Select-mode parsing rules will require a precise revision without accidentally changing existing placement.
- `spec/70-clipboard-integration.md` §5.4 specifies Edit-mode block paste after the edited block, but the observed `src/core/commands/clipboard.rs` Edit-mode text path inserts the text into the current block. Resolve this discrepancy against the accepted mode decision before implementation; do not treat the code as specification authority.
- The current Edit-mode HTML path prioritizes extraction of the first usable table or links (`spec/70-clipboard-integration.md` §3.1); current Select-mode paste reads plain text. Supporting complete mixed-content HTML in Select mode is therefore new work, not merely enabling an already complete parser.
- Preserve the existing clipboard/terminal paste content-source and fallback rules, image handling, selection behavior, transaction-level Undo/Redo, and platform limitations unless the accepted initiative explicitly changes them.

## Open questions and validation for the later initiative

- Confirm concrete clipboard samples from Outlook on Windows and representative Linux sources (for example Thunderbird and a word processor). Determine which HTML structure and plain-text indentation actually survive copying. Treat these samples as evidence, not as an invented clipboard guarantee.
- Specify exact accepted plain-text markers, indentation normalization, malformed input behavior, and which HTML structures count as usable. Visual CSS-only indentation versus semantic HTML nesting needs a deliberate rule; do not infer nesting solely from changed bullet glyphs.
- Specify loss-preserving handling for complex HTML tables (for example merged cells) that cannot be faithfully expressed as a basic Markdown pipe table, and how to fall back without silently dropping surrounding content. The existing table conversion explicitly does not require `rowspan`/`colspan` handling.
- Confirm the boundary between Select-mode structured conversion and existing Edit-mode HTML/table conversion, including rich clipboard data with both text and images.
- Acceptance should cover both modes; pure and mixed text; blank lines; headings; nested and dedented lists; numbered markers; HTML paragraphs versus `<br>`; multiple tables amid prose and links; the selected block's existing children; empty and multi-block selection; a single undo/redo transaction; and real manual TUI paste on supported Windows/Linux paths. Automated and manual results belong in the later initiative, not in this draft.

## Future workflow

After Initiative 173, reconcile these decisions and remaining questions with canonical specs, obtain approval for a new initiative, and only then choose its number and version according to `spec/92-versioning-and-releases.md`. Plan tasks, risk, review, and manual verification as described in `AGENTS.md`. No implementation, version bump, initiative status update, branch switch, stash application, or commit is authorized by this concept alone.
