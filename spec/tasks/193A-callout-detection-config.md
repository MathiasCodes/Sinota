# 193A — Callout detection and configuration

Initiative: 193 · Risk: normal (parsing and config only, no rendering change)

## Goal

Sinota recognises callout blocks and loads their per-kind configuration, so
that the renderer tasks (193B, 193C) can use both. No visible change yet.

## Context

- Specs: `spec/60-content-formatting.md` §3.4B.1, §3.4B.5, §5.1;
  `spec/16-configuration-structure.md` §3.1; `spec/98-internationalization.md`
  §2.1–2.2; `spec/15-configuration.md` §3.6–3.7 (theme overlay is colour-only)
- Code:
  - `src/core/format/block_analysis.rs` (`detect_task_status`,
    `detect_horizontal_rule` as models), `src/core/format.rs` (`ParsedBlock`,
    block-level detection around `parse` and the public `detect_*` wrappers)
  - `src/core/config/schema.rs` (`VisualConfig`, `BorderStyle`,
    `TaskStatusVisualConfig` and `HorizontalRuleConfig` as models)
  - `src/core/config/theme.rs` (`ThemeVisualConfig` colour overlay)
  - `config.example.toml`, `themes/theme.example.toml`
  - `locales/en.yml`, `locales/de.yml`

## Acceptance Criteria

1. `ParsedBlock` carries `callout: Option<CalloutInfo>` with the kind
   (`Note`, `Tip`, `Important`, `Warning`, `Caution`) and the byte offset where
   the content starts (after `<KEYWORD>: `), detected exactly per §3.4B.1.
2. `WARNING: x`, `WARNING: ` and `CAUTION: a\nb` are callouts;
   `Note: x`, `NOTE:x`, `NOTE:: x`, ` NOTE: x`, `TODO NOTE: x` and `NOTES: x`
   are not. `WARNING: TODO x` is a callout and not a task.
3. `VisualConfig` has `callouts: CalloutsConfig` with the fields and defaults
   of §3.4B.5; a partial `[visual.callouts.<kind>]` section keeps defaults for
   omitted fields, like other visual sections.
4. The theme file may override `color` and `text_color` of each kind; other
   callout fields in a theme file are rejected like other non-colour fields.
5. Translation keys for the five default labels exist in `en.yml` and
   `de.yml` (Note/Hinweis, Tip/Tipp, Important/Wichtig, Warning/Warnung,
   Caution/Vorsicht). A UI-side helper returns the effective label for a kind:
   the configured `label` if set, otherwise the translation for an explicit
   locale. Core code stays language-independent (spec 98 §2.1).
6. `config.example.toml` documents `[visual.callouts.<kind>]` (commented, like
   the neighbouring sections); `themes/theme.example.toml` shows the colour
   fields.
7. `./check.sh` passes.

## Tests

- Block-analysis unit tests for criteria 1–2 (next to the existing
  task-status and horizontal-rule tests in `src/core/format/tests/`).
- Config tests: defaults, partial section, TOML round trip
  (`src/core/config/tests.rs`).
- Theme tests: colour override applied; non-colour callout field rejected.
- Label helper test with explicit locales `en` and `de` and with a configured
  label (never install a locale in tests).

## Out of Scope

- Any rendering change (193B, 193C).
- Disabling code-snippet, table or image detection inside callouts (193B).
