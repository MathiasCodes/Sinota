# 190D — Quote-Insensitive Quick Open

Initiative: 190 · Risk: normal (read-only search; no persistence)

## Goal

Quick Open finds pages and blocks regardless of the form of their quotation
marks, so `"Text"` finds `„Text“` and `geht's` finds `geht’s`.

## Context

- Specs: `spec/68-quickopen-content-search.md` §4.1 step 2a, §4.3, §4.6, §4.7,
  §4.8
- Code: `src/ui/quick_open/filtering.rs` (page, alias and block matching);
  search-term highlighting in `src/ui/quick_open.rs`.

## Acceptance Criteria

1. `"`, `„`, `“` and `”` match each other; `'`, `‚`, `‘` and `’` match each
   other, in the query and in page names, aliases and block text.
2. Tiers stay as specified: for example a page `„Foo“` is an exact (tier 0)
   match for the query `"foo"`.
3. The create-new offer, tag targets and page tag values are unchanged.
4. The preview and detail highlight cover exactly the matched original
   characters, including multi-byte quotes before, inside and after the match.

## Tests

- Matching and tier tests for page names, aliases and blocks, and highlight
  range tests with mixed single- and multi-byte quotes, in
  `src/ui/quick_open/tests.rs`.
- Create-new offer unchanged for `"Foo"` when only `„Foo“` exists.

## Out of Scope

- Page-link and tag autocomplete, property browser, in-page search.
- Any change to page identity or canonical page names.
