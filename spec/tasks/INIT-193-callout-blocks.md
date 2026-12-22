# Initiative 193 — Callout Blocks

Version: `0.193.0-initiative` · Started: 2026-12-22 · Start commit: df36d7a

Branch: `feature/init-193-callout-blocks`

## Goal

Blocks starting with `NOTE: `, `TIP: `, `IMPORTANT: `, `WARNING: ` or
`CAUTION: ` render as callouts: a coloured bar with symbol and localised label,
or optionally a frame like a bordered code block. Appearance is configurable
per kind.

## Specs

- `spec/60-content-formatting.md` §3.4B (new), §5.1
- `spec/16-configuration-structure.md` §2.2, §3.1
- `spec/98-internationalization.md` §2.2
- Relied on: `spec/15-configuration.md` §3.6 (theme overlay),
  `spec/60-content-formatting.md` §3.4.4 (bordered code blocks), §4.5

## Tasks

| Task | Risk | Status | Commit |
|---|---|---|---|
| 193A Callout detection and configuration | normal | done | see Git log |
| 193B Callout bar rendering | risky | done | see Git log |
| 193C Callout frame rendering | risky | done | see Git log |
| 193D Callout bar beside the bullet | risky | done | see Git log |
| 193E Wide default callout symbols | normal | done | see Git log |

Status values: `open`, `in progress`, `review`, `done`.

## Decisions

- 2026-12-22: Syntax `NOTE: Text` (AsciiDoc-like, matches `TODO` style);
  GitHub `> [!NOTE]` may be added later as a second syntax.
- 2026-12-22: Five fixed kinds only, no user-defined kinds.
- 2026-12-22: Default rendering is a bar left with the label inline before the
  text; a frame is optional via `border_style`.
- 2026-12-22: The bar covers only the callout block, not its children.
- 2026-12-22: The bar stays visible while editing; only the text becomes raw.
- 2026-12-22: Default symbols and colours as in spec 60 §3.4B.5 (user
  confirmed).
- 2026-12-22 (Product Owner, not asked): labels follow `locale.language` with a
  per-kind override; code snippets, tables and inline images inside a callout
  render as plain text; `TODO WARNING:` is a task.
- 2026-12-22 (manual test): the bar does not replace the bullet. The bullet
  renders normally; the bar stands at the text start column, followed by the
  bullet's gap, and narrows the wrap width. Supersedes the collapsed-bullet
  decision above.
- 2026-12-22 (manual test): all default symbols are double width so labels
  align; note uses `📝`, warning `⚡` (user chose).

## Open Questions

- None.

## Manual Test

- Type `WARNING: Dieser Vorgang kann nicht rückgängig gemacht werden`, leave
  the block: bullet, bar, `⚡ Warnung:` and text appear; enter the block:
  bullet and bar stay, raw text with `WARNING:` is shown.
- Try all five kinds; check colours and symbols in your terminal.
- A long, soft-wrapped callout and one with Shift+Enter lines show the bar on
  every row; Up/Down moves through the wrapped rows correctly; child blocks
  show no bar; a collapsed callout shows the normal `▶`.
- `Note: x`, `NOTE:x` and `TODO WARNING: x` stay ordinary.
- Set `[visual.callouts.warning] border_style = "Rounded"` and a custom
  `label`: frame with label in the top border.
- Check Journal Stream, backlinks and Split View.
- Click into callout text with the mouse in both focus modes.
