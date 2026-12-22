# 191C — Highlight Single-Quote Boundaries

Initiative: 191 · Risk: normal (pure inline formatting rule; no persistence)

## Goal

A highlight `#…#` inside single quotation marks renders like one inside double
quotation marks: `'#wichtig#'`, `‚#wichtig#‘` and `‘#important#’` are
highlights.

## Context

- Specs: `spec/60-content-formatting.md` highlight rules (opening and closing
  punctuation lists).
- Code: `is_highlight_opening_punctuation` and `is_highlight_closing_boundary`
  in `src/core/format/inline.rs`; tests in `src/core/format/tests/mod.rs`
  next to the 190E test for `„#wichtig#“`.

## Acceptance Criteria

1. `'`, `‚` and `‘` are valid characters before an opening `#`.
2. `'`, `‘` and `’` are valid characters after a closing `#`.
3. `'#a#'`, `‚#a#‘` and `‘#a#’` each render `a` highlighted.
4. Existing highlight and tag behaviour is otherwise unchanged.

## Tests

- Parser tests in `src/core/format/tests/mod.rs` for criteria 1–3 and one
  negative case (`a#b#'` is not a highlight because the opening `#` follows a
  letter).

## Out of Scope

- Any change to tag recognition (`spec/60` §9.1).
