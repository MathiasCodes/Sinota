# Initiative 191 — Single Quotes and Apostrophe

Version: `0.191.0-initiative` · Started: 2026-12-22 · Start commit: 81659e7

Branch: `feature/init-191-single-quotes`.

## Goal

Typing `'` in the block editor auto-pairs like `"` where a quotation can
start, and with `editor.smart_quotes` set produces typographic single
quotation marks (`‚‘` or `‘’`) and the apostrophe `’`, with the same syntax
exclusions and undo behaviour as the double quotes of initiative 190.
Highlights close before single quotation marks as they do before double ones.

## Specs

- `spec/190-typographic-quotes.md`: §§1–6 extended to `'` (style table §2,
  opening position §3.1, apostrophe or single closer §3.5, undo §4, TQ9).
- `spec/20-editor-interaction.md` §4.4, §4.7 and §11.1: straight `'`
  auto-pairing at opening positions, skip-over, pair deletion, selection wrap.
- `spec/60-content-formatting.md` highlight rules: `'`, `‚`, `‘` as boundaries.
- `spec/15-configuration.md` §3.9 and `config.example.toml`: description only.
- Unchanged: `spec/68-quickopen-content-search.md` §4 already folds `'`, `‚`,
  `‘` and `’` (190D).

## Tasks

| Task | Risk | Status | Commit |
|---|---|---|---|
| 191A Straight `'` auto-pairing | normal | done | 8970198 |
| 191B Typographic single quotes | risky | done | b3b8ea4 |
| 191C Highlight single-quote boundaries | normal | done | 6424324 |

Status values: `open`, `in progress`, `review`, `done`.

Order: 191A → 191B (same input path). 191C is independent.

## Decisions

- 2026-12-22: The existing `smart_quotes` setting covers `'` as well; no
  separate flag. The follow-up was announced in spec 190 §1 and STATUS.
- 2026-12-22: In `"de"`, `'` after a non-opening character inserts the
  apostrophe `’` unless a single quotation is open on the logical line without
  its closer (spec 190 §3.5). German nested quotations are rare, apostrophes
  (`geht’s`) common.
- 2026-12-22: Straight `'` auto-pairs only at an opening position, also with
  `"off"`, so `don't` and Rust lifetimes (`&'a`) stay single.
- 2026-12-22: Known limitations, recorded in spec 190 §1 and §3.5: an
  apostrophe at an opening position (`’90s`) opens a quotation; in `"de"` an
  apostrophe directly before an auto-paired single closer skips the closer.

## Open Questions

- Final review (2026-12-22): straight `'` also pairs after whitespace in code
  (`T: 'static`, `'outer: loop`, Lisp `'(…)`) and in `"off"` prose (`'90s`).
  Accept, or exclude code contexts from `'` pairing? (user decision)
- Final review: `'` as a highlight boundary makes `Use '#' and '#'` render a
  highlight over `#' and '#`, as `"` already does. Accept?

## Final Review

2026-12-22, diff `81659e7..HEAD`: pass, no blocker/high/medium findings. Low
findings fixed (`config.example.toml` wording, `quote_context.rs` comment) or
left for the close step (spec 190 status line).

## Manual Test

- `smart_quotes = "de"`: type `Er sagte 'Hallo'`, `Wie geht's?`,
  `„Er sagte 'nein'“`; check `‚Hallo‘`, `geht’s`, `„Er sagte ‚nein‘“`.
- Same with `"en"`: `‘Hallo’`, `don’t`.
- Undo directly after each: straight characters first, then removed.
- Select a word and type `'`: wrapped, selection kept.
- Inline code and a code block: `'` stays straight; `'` after a letter stays
  single, at a word start it pairs.
- `smart_quotes = "off"`: `don't` stays one `'`; ` 'x` pairs; Backspace in
  `'|'` deletes both.
- `‚#wichtig#‘` and `'#wichtig#'` render as highlights.
- In a code block type `T: 'static` and `'outer: loop`: check whether the
  extra auto-paired `'` is acceptable (open question above).
