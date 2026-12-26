# Specification Index

Top-level `spec/*.md` files are the canonical description of Sinota's
behaviour. Read this index first and open only the specs a task needs.

Kinds: `domain` (long-lived area spec), `feature` (one feature, numbered by the
initiative that introduced it), and `testing` (test infrastructure).

| File | Kind | Covers | Read with | Also contains |
|---|---|---|---|---|
| [10-core-architecture.md](10-core-architecture.md) | domain | System overview, architecture baseline, block/page model | — | — |
| [11-data-integrity.md](11-data-integrity.md) | domain | Document validation, corruption detection and graceful degradation | 10, 90 | — |
| [15-configuration.md](15-configuration.md) | domain | Loading `config.toml` with partial configuration and defaults | 16, 90, 97 | — |
| [16-configuration-structure.md](16-configuration-structure.md) | domain | AppConfig structure and defaults | 40, 90 | — |
| [20-editor-interaction.md](20-editor-interaction.md) | domain | Core editor behaviour: navigation, editing, modes, dialogs, mouse interaction | — | — |
| [30-text-buffer.md](30-text-buffer.md) | domain | Text storage, cursor addressing, undo/redo semantics | 20 | — |
| [40-rendering-pipeline.md](40-rendering-pipeline.md) | domain | Rendering model, soft wrap, caching, viewport virtualisation, redraw, status bar, mouse coordinate mapping | 20, 30 | — |
| [41-rendering-error-handling.md](41-rendering-error-handling.md) | feature | Rendering error recovery, logging and user notification | — | — |
| [42-page-header-display.md](42-page-header-display.md) | feature | Page header display | — | — |
| [50-command-model.md](50-command-model.md) | domain | Command layer, keymap abstraction, command execution contract | 20, 30, 40 | — |
| [60-content-formatting.md](60-content-formatting.md) | domain | Block-level and inline markup, callout blocks, parsing boundaries, code block highlighting | 20, 30, 40, 50 | — |
| [61-indexing-links-backlinks.md](61-indexing-links-backlinks.md) | domain | Link indexing, links and backlinks | 10, 20, 30, 60 | — |
| [65-link-navigation.md](65-link-navigation.md) | domain | Following page links, block references, HTTP and Markdown links | 20, 50, 60, 61, 90 | — |
| [66-page-link-autocomplete.md](66-page-link-autocomplete.md) | domain | Edit-mode autocomplete for page links typed as `[[` | 20, 40, 50, 65 | — |
| [67-navigation-history.md](67-navigation-history.md) | domain | Back/forward navigation history | 20, 50, 65, 80 | — |
| [68-quickopen-content-search.md](68-quickopen-content-search.md) | domain | Quick Open: page name search and full-text block search | 20, 50, 60 | — |
| [70-clipboard-integration.md](70-clipboard-integration.md) | domain | Clipboard copy, cut and paste for text and images | — | — |
| [75-backlinks-ui.md](75-backlinks-ui.md) | domain | Inline backlinks display with read-only interaction | 10, 40, 61, 80 | — |
| [80-journal-model.md](80-journal-model.md) | domain | Journal pages, daily workflow, stream view, date handling | 20, 60, 61 | — |
| [81-journal-date-header.md](81-journal-date-header.md) | feature | Journal date header styling | 16, 40, 80 | — |
| [85-git-integration.md](85-git-integration.md) | domain | Git repository detection, status display and actions | 15, 40, 50, 97, 147 | — |
| [90-application-lifecycle.md](90-application-lifecycle.md) | domain | Entry point, terminal setup, main loop, shutdown | 40, 50, 80, 97 | — |
| [92-versioning-and-releases.md](92-versioning-and-releases.md) | domain | Application version semantics and bump rules | — | — |
| [95-persistence.md](95-persistence.md) | domain | Native Markdown file format, block identity, page properties, parsing and serialisation | 20, 60, 80, 85, 90 | File location of pages, `.gitignore`, moving pages to another workspace, crash recovery |
| [96-file-reload.md](96-file-reload.md) | feature | Detection and reloading of externally modified files | 50, 61, 90, 95 | Conflict copies, disconnected drives |
| [97-workspace-management.md](97-workspace-management.md) | domain | Workspace state file, workspace switching, terminal title | 15, 50, 90, 95 | — |
| [98-internationalization.md](98-internationalization.md) | domain | Localisation of user-visible UI strings | 15, 90 | — |
| [100-ui-integration-testing.md](100-ui-integration-testing.md) | testing | Automated UI integration testing strategy | — | — |
| [101-tag-autocomplete.md](101-tag-autocomplete.md) | feature | Edit-mode autocomplete for tags typed as `#` | 20, 40, 50, 60, 98 | — |
| [102-inline-image-overlay-redraw.md](102-inline-image-overlay-redraw.md) | feature | Redraw when popups overlap inline terminal images | 40, 66, 101 | — |
| [136-table-editor.md](136-table-editor.md) | feature | Modal dialog for editing the first Markdown pipe table in a block | — | — |
| [140-metadata-views-property-browser-mvp.md](140-metadata-views-property-browser-mvp.md) | feature | Property browser: virtual property targets and key/value indexing | 10, 20, 50, 68, 95 | — |
| [141-recursive-move-linked-pages.md](141-recursive-move-linked-pages.md) | feature | Recursive selection and move of linked pages to another workspace | 10, 20, 40, 50, 95 | — |
| [144-block-excerpt-view.md](144-block-excerpt-view.md) | feature | Focused view of a single block and its subtree | 10, 20, 40, 50, 67, 75 | — |
| [147-mountable-markdown-directories.md](147-mountable-markdown-directories.md) | feature | Workspace-local Markdown directory mounts and global page identity | 15, 60, 61, 65, 66, 67, 75, 80, 95, 97 | — |
| [165-split-view-reference-pane.md](165-split-view-reference-pane.md) | feature | Two-pane view with an inactive read-only reference pane | 20, 40, 50, 67, 90 | — |
| [174-terminal-mermaid-diagrams.md](174-terminal-mermaid-diagrams.md) | feature | Block-local Mermaid source rendered as Unicode terminal diagrams | 20, 40, 60, 95, 165 | — |
| [179-block-templates.md](179-block-templates.md) | feature | Template containers (`template::`), the Insert Template command, placeholders, index exclusion | 20, 50, 61, 70, 80, 95, 144, 147 | — |
| [180-task-cockpit.md](180-task-cockpit.md) | feature | Due dates, priorities, grouped task views with child subtrees and collapse, source-backed edits | 16, 20, 40, 50, 60, 61, 80, 95 | — |
| [184-task-time-tracking.md](184-task-time-tracking.md) | feature | Optional source-backed task intervals, derived durations and warnings | 20, 40, 50, 80, 95, 98, 180 | — |
| [188-public-alpha-readiness.md](188-public-alpha-readiness.md) | feature | Native Markdown v1, data integrity, format compatibility and public Alpha export | 11, 15, 92, 95, 96, 97, 147, 180 | — |
| [190-typographic-quotes.md](190-typographic-quotes.md) | feature | Typing `"` and `'` as typographic quotation marks and apostrophe (`editor.smart_quotes`), excluded syntax contexts, undo | 15, 20, 30, 50, 60, 68, 95 | — |
| [194-numbered-lists.md](194-numbered-lists.md) | feature | Numbered lists of blocks (`list:: numbered`): derived numbers, toggle command, Enter and merge rules | 16, 20, 40, 50, 60, 95 | — |

"Read with" lists the spec numbers named in each spec's own dependency list.

## Non-Canonical Directories

- `tasks/`: open initiatives and tasks only; completed ones are deleted (Git
  history is the archive). `tasks/fixtures/` holds test fixtures used by the
  test suite.
- `progress/`: `STATUS.md`, the short project dashboard, and `BACKLOG.md`, known
  defects, open decisions and upkeep that nobody is working on.
- `concepts/`: product discussion drafts that are not yet specified.
