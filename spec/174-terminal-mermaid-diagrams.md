# Terminal Mermaid Diagrams

## Depends on
- `20-editor-interaction.md` (selection and editing)
- `40-rendering-pipeline.md` (visual rows, viewport and cache)
- `60-content-formatting.md` (block-local fenced snippets)
- `95-persistence.md` (Markdown round trips)
- `165-split-view-reference-pane.md` (pane-local viewport width)

## 1. Goal and Scope

Render Mermaid source as Unicode text diagrams directly in Sinota's terminal,
without image protocols, generated image files, a browser, Java, or a service.
Use exactly `mermaid-text` version `0.57.0`, rather than implementing a
separate Mermaid parser or restricting Sinota to an enumerated subset of
diagram families. Every diagram family supported by this library version is
eligible for the same rendering path. Sinota does not promise support for all
syntax in the wider Mermaid language.

A general update of Sinota's existing dependencies is outside this feature.
At implementation start, declare Rust `1.92` as Sinota's minimum to match
this library version. This is not an instruction to upgrade unrelated crates.

## 2. Source and Recognition

- Source lives in an ordinary Markdown block-local fenced snippet whose opening
  language identifier is `mermaid`, case-insensitively. The snippet's closing
  fence and content follow the existing rules in `60-content-formatting.md`
  §3.4; fences never span document blocks.
- The complete source between the fences is given to the library without
  changing its indentation or substituting Sinota inline-markup tokens.
- A Markdown block may contain surrounding prose and multiple snippets;
  non-Mermaid snippets and text outside Mermaid snippets retain their existing
  behaviour. An unclosed fence follows the ordinary code-snippet fallback and
  MUST NOT cause a partial diagram to replace source text.
- Stored Markdown remains the sole source of truth. Rendering MUST NOT add
  generated text or assets to the page or alter copy, save, reload or undo
  semantics for the stored snippet.

## 3. Presentation and Interaction

- In Edit mode, the active Mermaid snippet shows editable raw source and the
  ordinary text cursor, with no derived diagram rows for that active block.
- In Select mode and for other non-edited blocks, each successfully rendered
  Mermaid snippet replaces its ordinary code presentation with the library's
  Unicode text output. There is no diagram-family whitelist in Sinota.
- Derived rows belong to their source block. Selecting a diagram selects that
  block; Enter on its ordinary block selection opens raw source for editing.
  Diagram glyphs are not independent document blocks or actionable links.
- Source text before and after a snippet, and multiple snippets in one block,
  retain their order. Surrounding ordinary content follows normal rendering
  rules. Diagram rows preserve their spaces, line boundaries and column
  alignment; normal prose wrapping, syntax highlighting and code line numbers
  MUST NOT run over those generated rows.
- Diagrams use the terminal's ordinary foreground styling. ANSI colour escape
  sequences from the library MUST NOT be written to ratatui cells or terminal
  output. Other control characters in generated labels MUST also be rendered
  safely under `spec/40-rendering-pipeline.md` §2. Mermaid colour directives
  do not colour diagrams in this version.
- Diagrams render as text regardless of whether terminal image protocols are
  available or disabled.

## 4. Width, Scrolling and Failure

- The library receives the diagram's available content width for the actual
  pane, after indentation and block prefix; a resize or pane-width change
  recomputes the presentation for that width.
- The library's width optimisation is best effort. If an output row remains
  wider than the pane, Sinota clips it at the right edge without rewrapping,
  breaking Unicode glyphs or adding horizontal diagram navigation. This
  deliberately means some diagram content is not visible in a narrow pane;
  the complete stored source remains accessible in Edit mode.
- Generated rows scroll vertically with ordinary visual rows; the diagram
  does not overpaint subsequent content. A diagram taller than the viewport
  remains accessible by ordinary vertical scrolling.
- If the library rejects a snippet, Sinota keeps that snippet's source
  readable as an ordinary code snippet and shows a concise non-fatal error
  indication. Other snippets and blocks remain available. Sinota does not
  claim to detect syntax the library accepts but misinterprets or ignores.
- Cache derived results for unchanged snippet source and effective content
  width so ordinary redraws and scrolling do not repeat the same library
  computation. Recompute when the source or effective width changes; cached
  results are not persisted. Initial computation and recomputation may run
  synchronously and delay the display; this version does not require
  visible-only computation or background rendering. A library error leaves
  readable source available and must not crash the editor. Do not cap stored
  diagram size or hide workspace content as a performance workaround.

## 5. Acceptance Criteria

1. A valid `mermaid` fenced snippet in one block displays the library's
   Unicode diagram in Select/non-edited mode and its unchanged raw source in
   Edit mode; saving and reloading preserve the source.
2. Flowchart, sequence and class examples all use the same generic path;
   any other family accepted by the library is not rejected by a Sinota
   family whitelist.
3. Prose and multiple snippets in one block remain ordered; other fenced
   languages and malformed or unclosed fences retain their existing behaviour.
4. Generated lines preserve spacing and glyph alignment; Select and Enter
   target the source block rather than generated rows. No colour control bytes
   are sent to the terminal.
5. Width changes, Split View and narrow panes use the effective pane width.
   Overwide output clips on the right; tall output can be scrolled through;
   adjacent content is not overpainted.
6. Library errors preserve readable source and do not disrupt neighbouring
   blocks; cached results avoid repeated computation for unchanged source and
   width and are not reused when either changes. Initial or renewed rendering
   may briefly delay the display.
7. Single Page, Journal Stream and reference-pane presentation follow the
   same semantics, including when terminal image rendering is unavailable.

## 6. Explicit Non-Goals

- PlantUML or AsciiDoc source support; full Mermaid or pixel-perfect Mermaid
  compatibility beyond the integrated library's actual behaviour.
- PNG/SVG generation, terminal image backends, Java, browser or network-based
  rendering.
- Coloured diagram styling, click directives, clickable derived elements or
  horizontal diagram navigation.
- A broad dependency refresh or an unrelated editor/rendering refactor.
