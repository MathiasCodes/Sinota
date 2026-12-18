# Initiative 190 — Typographic Quotes

Version: `0.190.0-initiative` · Started: 2026-12-17 · Start commit: dd4d28a

## Goal

With `editor.smart_quotes = "de"` (or `"en"`), typing `"` in the block editor
produces `„…“` (or `“…”`) like a word processor, keeps straight quotes where
they are syntax, and an immediate undo returns the straight character. Quick
Open finds text regardless of the form of its quotation marks.

## Specs

- `spec/190-typographic-quotes.md` (new)
- `spec/20-editor-interaction.md` §4.7 (reference to spec 190)
- `spec/15-configuration.md` §3.1, §3.9; `spec/16-configuration-structure.md`
  §3.2 (`smart_quotes`)
- `spec/68-quickopen-content-search.md` §4.1 step 2a, §4.8 (quote folding)
- `spec/60-content-formatting.md` §4.3 (`“` and `’` as closing punctuation)

## Tasks

| Task | Risk | Status | Commit |
|---|---|---|---|
| 190A Setting and quote typing | normal | done | 5177c08 |
| 190B Excluded syntax contexts | normal | done | 16d7567 |
| 190C Undo returns straight quotes | risky | done | a7162c1 |
| 190D Quote-insensitive Quick Open | normal | done | 889f971 |
| 190E Highlight closing punctuation | normal | done | — |

Order: 190A → 190B → 190C (same input path). 190D and 190E are independent.

Status values: `open`, `in progress`, `review`, `done`.

## Decisions

- 2026-12-17: Only `"` in this initiative. Single quotes and the apostrophe
  follow in a separate initiative; spec 190 is written so that it only extends
  the character table.
- 2026-12-17: Global setting `editor.smart_quotes = "off" | "de" | "en"`,
  default `"off"`, independent of `locale.language`.
- 2026-12-17: Context-dependent pairing: opener and closer at an opening
  position, otherwise the closer alone (spec 190 §3).
- 2026-12-17: Undo as in Word: the first undo returns the straight result
  (spec 190 §4).
- 2026-12-17: Quick Open folds all forms of double and single quotation marks
  and the apostrophe now, because pasted text already contains them. The
  create-new offer stays unchanged.
- 2026-12-17: Excluded contexts and editor-only scope as in spec 190 §5 and §1.
- 2026-12-17: `“` and `’` become closing punctuation for highlights.
- 2026-12-17 (review of 190A): Terminal paste arriving as keystrokes
  (permanent on Windows) is treated as typing; only application paste keeps
  `"` unchanged. `"` also skips a straight `"` after the cursor, so a pair
  restored by undo stays straight. Backspace deletes an adjacent opener and
  closer as a pair in every context.

## Open Questions

- Follow-up initiative: `'` as `‚‘`/`‘’`, apostrophe `’`, and a new
  auto-pairing rule for `'`.
- Table editor cells usually hold prose; replacement there is not yet decided.
- Page-link and tag autocomplete and the property browser do not fold quotes.

## Manual Test

- With `smart_quotes = "de"`: type quotations in prose, at line start, inside
  parentheses, after a word, over a selection; Backspace inside `„“`.
- Ctrl+Z directly after typing returns `"`; a second Ctrl+Z removes it; redo.
- No replacement in inline code, code blocks, `{{query}}`, property lines,
  `[[…]]` and Markdown link destinations.
- `"en"` produces `“…”`; `"off"` behaves as before.
- Quick Open: `"Text"` finds `„Text“`; `geht's` finds `geht’s`.
- Dead-key layouts (for example US-International) on Windows and Linux.
- Windows Terminal: `Alt+V` pastes `"` unchanged; the terminal's own `Ctrl+V`
  is treated as typing.
- `„#wichtig#“` renders as a highlight.
