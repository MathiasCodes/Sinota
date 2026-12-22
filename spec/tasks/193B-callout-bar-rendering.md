# 193B — Callout bar rendering

Initiative: 193 · Risk: risky: changes row building, display mapping and
cursor/mouse coordinate mapping in every block view

## Goal

Callout blocks with `border_style = "None"` (default) render with a coloured
bar, symbol and label as specified, in every view that renders document
blocks.

## Context

- Specs: `spec/60-content-formatting.md` §3.4B.1–3.4B.2, §3.4B.4, §6, §7;
  `spec/40-rendering-pipeline.md` (row model, mouse coordinate mapping);
  `spec/98-internationalization.md` §2.1 (labels are resolved in the UI)
- Depends on 193A (`ParsedBlock::callout`, `VisualConfig::callouts`, label
  helper).
- Code:
  - Row building: `src/ui/renderer/viewport.rs` (bullet prefix selection
    around `standard_bullet`), `src/ui/renderer/viewport/page_rows.rs`,
    `stream_rows.rs`, `block_rows.rs`; quote rows (`QuoteRowKind`,
    `quote_row_kind`) are the closest existing model
  - Drawing: `src/ui/renderer/page.rs`, `src/ui/renderer/stream.rs`,
    `src/ui/renderer/helpers.rs` (`quote_base_style`,
    `quote_row_text_and_spans`), `src/ui/renderer/helpers/row_mapping.rs`
  - Display mapping: `src/core/format.rs` (`DisplayMapping`); video-symbol
    insertion is the model for inserted display text
  - Code snippets / tables / images in a block: `src/ui/renderer/code_block.rs`
    (`detect_code_block_state`) and the table and image row paths

## Acceptance Criteria

1. Non-focused `WARNING: Text` renders `▎ ⚠ Warnung: Text` (with `de`):
   bar in the bullet column, symbol and label bold in the callout colour,
   marker hidden, text in `text_color` or the normal text colour (CO-A1).
2. Focused: bar in the bullet column, raw text `WARNING: Text` (CO-A2).
3. The bar appears on every visual row of the block, including soft-wrapped
   rows and further logical lines; the bar prefix has the display width of
   `standard_bullet`, so wrapping is unchanged; children have no bar (CO-A4).
4. A collapsed callout shows the collapsed bullet in the callout colour on its
   first row and the bar on further rows.
5. `symbol = ""` omits symbol and its space; a configured `label` is shown
   verbatim (CO-A5).
6. Inline markup inside callout text keeps its styles on top of the callout
   text style.
7. Fenced snippets, Mermaid sources, tables and inline images inside a callout
   block render as plain text lines (CO-A7).
8. Cursor movement, selection highlight and mouse clicks map to correct raw
   offsets in both focus modes; a click on symbol or label maps to the first
   raw byte after the marker (CO-A8).
9. Works in single page, Journal Stream, backlinks, block excerpt and both
   Split View panes; Quick Open, cockpit and query results are unchanged.
10. `./check.sh` passes.

## Tests

- Renderer tests (`src/ui/tests/renderer_tests/`) for criteria 1–7, including
  a wrapped callout, a multi-line callout with a child, a collapsed callout,
  `de`/`en` labels via explicit locale, and a callout containing a fence and a
  table.
- Mapping tests for criterion 8 (display-to-raw and click mapping on the label
  and on text after it, focused and non-focused).
- One stream or backlinks test for criterion 9.

## Out of Scope

- Frame rendering for `Single`/`Double`/`Rounded` (193C); until then those
  styles may render like `None`.
- GitHub `> [!NOTE]` syntax; user-defined kinds.
