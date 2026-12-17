# 190E — Highlight Closing Punctuation

Initiative: 190 · Risk: normal (inline parsing for rendering only)

## Goal

A highlight directly before a German closing quote renders, so
`„#wichtig#“` is highlighted like `"#wichtig#"`.

## Context

- Specs: `spec/60-content-formatting.md` §4.3, §9.1.3
- Code: closing-boundary set in `src/core/format/inline.rs` (around the
  `')' | ']' | '}' | '\"' | '”'` match).

## Acceptance Criteria

1. A closing `#` directly before `“` or `’` is a valid highlight boundary.
2. `“` remains a valid opening boundary.
3. All other highlight and tag rules are unchanged, including the
   precedence rules of §9.1.3.

## Tests

- `„#wichtig#“`, `“#important#”`, `#a#’` and existing boundary cases in the
  inline format tests under `src/core/format/`.

## Out of Scope

- Link, tag or other boundary sets.
