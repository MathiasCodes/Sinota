# Architecture Rules

These are standing design decisions. Do not reverse them without explicit spec
approval.

- Persistence: Markdown only; no JSON page files and no hybrid formats.
- Document storage: keep `Document` as centralized `HashMap<BlockId, Block>` and
  `HashMap<PageKey, Page>`; no Rc/RefCell trees or arena migration unless a spec
  explicitly mandates it.
- Command transactions: every mutating command records its own transaction with
  its own command identity; do not delegate from one mutating `execute_*` to
  another.
- Root block deletion: remove the block from `page.root_blocks` before calling
  `remove_block`; never rely on `remove_block` alone.
- Rename rewrites: page rename rewrites page-link targets globally with
  syntax-aware rules; no raw substring replacement and no auto-alias backfill.
- Virtual page candidates: lookup-only; do not create lifecycle side effects
  such as file creation or index entries.
- Frontmatter: lossless and non-normalizing; no auto-merge, sort, or trim beyond
  trailing empty lines.
- Property blocks: store the complete `key:: value` line in `block.text`; no
  split-key storage.
- Journal canonical key: underscore-based (`YYYY_MM_DD`); do not switch to
  hyphen format.
- Rendered backlink occurrences: disambiguate SinglePage by
  `(block_id, single_page_context)` and JournalStream by
  `(block_id, stream_context)`; `block_id` alone is ambiguous when a source block
  is also rendered in a backlinks section.
- Clipboard paste: `PasteFromClipboard` auto-detects image vs. text in one
  unified command.
- Keymap config: command-centric (`[commands.<id>]`); no binding-row model and
  no legacy `base`/`[[bindings]]` compatibility.
- Printable shortcuts: character-oriented semantics; configure/display the
  emitted character (`?`, `F`, `€`), not the physical key; no `Shift` with
  printable tokens.
- Localization resolution: the locale is installed exactly once, during startup,
  from `locale.language`. `rust_i18n::set_locale` is called only from
  `init_i18n`, and `init_i18n` has exactly one caller. No test installs a
  locale; a locale-dependent assertion uses an explicit `t!(key, locale = ...)`
  argument or one of the locale-explicit leaf formatters named in
  `spec/98-internationalization.md` §2.3. The localization stage of `./check.sh`
  mechanically enforces AC-I18N-8. Explicit locale threading through all
  text-producing paths was rejected (D054). The complete default parallel
  `cargo test` is the full-suite gate.
