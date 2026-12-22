# 193E — Wide default callout symbols

Initiative: 193 · Risk: normal: changes two default values and their tests

## Goal

All default callout symbols have display width 2, so labels of all kinds start
at the same column (user feedback from the manual test: `💡 Tip` and
`⚠ Warning` were misaligned). The narrow defaults change: `note` `ℹ` → `📝`,
`warning` `⚠` → `⚡` (user decision).

## Context

- Spec: `spec/60-content-formatting.md` §3.4B.5 (defaults table and the new
  width rule, already changed), examples in §3.4B.2–3.4B.3
- Code: `src/core/config/schema.rs` (`CalloutsConfig` defaults),
  `config.example.toml` (callout defaults comment and example `symbol`)
- Tests that name the old symbols: `src/core/config/tests.rs`,
  `src/core/format/tests/callout_tests.rs`,
  `src/ui/tests/renderer_tests/callout_tests.rs`
- Leave unrelated `⚠` uses alone (Mermaid and render-error rows, metadata
  warning locale strings, `spec/41`).

## Acceptance Criteria

1. Default symbols: note `📝`, tip `💡`, important `❗`, warning `⚡`, caution
   `⛔`.
2. `config.example.toml` shows the new defaults.
3. A config test asserts that every default symbol has
   `UnicodeWidthStr::width` 2.
4. Existing tests use the new symbols where they rely on defaults; tests that
   compute column positions from the label width still pass.
5. `./check.sh` passes.

## Tests

- Update the tests listed above; add the width test of criterion 3.

## Out of Scope

- Padding of user-configured narrow symbols; labels, colours, layout.
