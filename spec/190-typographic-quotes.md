# Typographic Quotes

Status: Double quotation marks delivered in version `0.190.0`; single
quotation marks and the apostrophe planned in initiative 191.

## Depends on

- `spec/15-configuration.md` §3.9 (`[editor]` flags)
- `spec/20-editor-interaction.md` §4.4 (Backspace) and §4.7 (Auto-Pairing)
- `spec/30-text-buffer.md` §6 and `spec/50-command-model.md` (undo grouping)
- `spec/60-content-formatting.md` §3.4, §3.6, §4.2, §4.4 (syntax contexts)
- `spec/68-quickopen-content-search.md` §4 (quote-insensitive search)
- `spec/95-persistence.md` §3.1, §5.3 (property lines)

## 1. Goals and Non-Goals

### Goals

- Typing `"` or `'` in the block editor produces typographic quotation marks
  or the typographic apostrophe of a configured style, similar to word
  processors.
- Places where `"` or `'` is syntax keep the straight character.
- An immediate undo returns the straight character.

### Non-Goals

- Recognising an apostrophe at an opening position (§3.1), as in `’90s` or
  `rock ’n’ roll`: there `'` opens a single quotation (§3.2 (2)), as in word
  processors; the first undo returns the straight pair (§4).
- Telling an apostrophe from the end of a quotation directly before a single
  closer (§3.5).
- Converting existing, loaded, reloaded or template-inserted text, or text
  inserted by application paste (`spec/70-clipboard-integration.md` §5,
  including a bracketed terminal paste event, §5.5). Terminal paste that
  arrives as keystrokes (§5.5 Degradation; permanent on Windows, for example
  Windows Terminal's own `Ctrl+V`) cannot be told apart from typing and is
  treated as typing; `Alt+V` pastes through the application.
- Any other automatic correction (for example `--` to `–`: `-- ` introduces a
  quote attribution, `spec/60-content-formatting.md` §3.4A.2).
- Text inputs outside the block editor: Quick Open, dialogs and the table
  editor (`spec/136-table-editor.md`).

## 2. Setting and Styles

`[editor] smart_quotes` selects the style. It is a global setting; it is not
derived from `locale.language`, because the interface language need not be the
language of the notes.

| Value | Opening `"` | Closing `"` | Opening `'` | Closing `'` | Apostrophe |
|---|---|---|---|---|---|
| `"off"` (default) | — | — | — | — | — |
| `"de"` | `„` (U+201E) | `“` (U+201C) | `‚` (U+201A) | `‘` (U+2018) | `’` (U+2019) |
| `"en"` | `“` (U+201C) | `”` (U+201D) | `‘` (U+2018) | `’` (U+2019) | `’` (U+2019) |

With `"off"`, typing `"` or `'` behaves exactly as
`spec/20-editor-interaction.md` §4.7 specifies. An unsupported value is a
parse error (`spec/15-configuration.md` §5.2).

§§3.1–3.3 and §3.5 apply only in the block editor in Edit mode, only to the
input event that types `"` or `'`, and only outside the excluded contexts of
§5. §3.4 applies to Backspace in the block editor whenever `smart_quotes` is
not `"off"`, in every context.

In this spec, the typed character `"` selects *double* quotation marks and `'`
*single* ones. *Opener* and *closer* are the active style's characters of the
typed kind, and the *straight character* is the typed one. *Single opener* and
*single closer* always mean the characters of the `'` columns.

## 3. Typing `"` and `'`

### 3.1 Opening Position

The cursor is at an opening position when it is at the block start, at the
start of a logical line, or directly after whitespace, `(`, `[`, `{` or an
opener of either kind (for nested quotations such as `„‚` or `“‘`).

### 3.2 Without a Character Selection

Checked in this order:

1. The character directly after the cursor is the closer or the straight
   character: insert nothing and move the cursor over it (as in §4.7). This
   keeps a straight pair restored by undo (§4) straight.
2. The cursor is at an opening position: insert opener and closer; the cursor
   sits between them.
3. Otherwise: for `"` insert the closer only; for `'` insert the character that
   §3.5 selects. The cursor follows it.

Examples for `"de"` (`|` is the cursor):

| Before | Typed | After |
|---|---|---|
| `Er sagte |` | `"` | `Er sagte „|“` |
| `Er sagte „Hallo|“` | `"` | `Er sagte „Hallo“|` |
| `Er sagte „Hallo|` | `"` | `Er sagte „Hallo“|` |
| `(|)` | `"` | `(„|“)` |
| `"Hallo|"` | `"` | `"Hallo"|` |
| `Er sagte |` | `'` | `Er sagte ‚|‘` |
| `„Er sagte |“` | `'` | `„Er sagte ‚|‘“` |
| `‚Hallo|‘` | `'` | `‚Hallo‘|` |
| `'Hallo|'` | `'` | `'Hallo'|` |
| `Wie geht|` | `'` | `Wie geht’|` |
| `„Wie geht|“` | `'` | `„Wie geht’|“` |
| `‚Hallo|` | `'` | `‚Hallo‘|` |

With `"en"` the same examples hold with `“`, `”`, `‘` and `’`; the last row
becomes `‘Hallo|` to `‘Hallo’|`.

### 3.3 With a Character Selection

Insert the opener before and the closer after the selection, as §4.7 does for
the straight character. The selection still covers the originally selected
text.

### 3.4 Backspace

With the cursor directly after an opener whose next character is the closer of
the same kind, Backspace deletes both, as for `""` and `''` in §4.4.

### 3.5 Apostrophe or Single Closer

When typing `'` reaches §3.2 (3), insert the single closer if it differs from
the apostrophe (`"de"`) and the logical line before the cursor contains more
single openers than single closers, that is, a single quotation is open and its
closer is missing. Otherwise insert the apostrophe. In `"en"` the single closer
and the apostrophe are the same character.

Directly before a single closer §3.2 (1) applies first, so `'` typed at the end
of an auto-paired single quotation always skips over the closer. In `"de"` an
apostrophe meant there (`‚Wie geht|‘` with `geht’s` in mind) becomes the end of
the quotation; in `"en"` both readings produce the same characters.

## 4. Undo and Redo

The replacement is an undo step of its own:

1. The first undo after an input of §3.2 (2) or (3) or §3.3 replaces the
   typographic characters it inserted with the straight character, one for
   each: `„“` becomes `""`, a lone `“` becomes `"`, `„selection“` becomes
   `"selection"`, `‚‘` becomes `''`, and a lone `’` or `‘` becomes `'`. Cursor
   and selection keep their position relative to the text.
2. The next undo removes the straight characters, as undo of that input does
   without `smart_quotes`.
3. Redo reapplies both steps in order.

Neither step coalesces with neighbouring text inserts
(`spec/50-command-model.md`, coalescing rules). Typing `„Hallo` quickly and
then undoing removes `Hallo`, then reverts `„“` to `""`, then removes `""`.
Skipping over a closer (§3.2 (1)) is not a replacement and undoes as without
`smart_quotes`.

## 5. Excluded Contexts

No replacement takes place, and `"` or `'` behaves as §4.7 specifies, when the
cursor is:

| Context | Definition |
|---|---|
| Inline code | Between the opening and closing backtick of an inline code span (`spec/60` §4.2), including between two adjacent backticks |
| Code block | On a logical line after an opening fence line (```` ``` ````) of the same block, up to and including the closing fence line, or to the block end if it is unclosed (`spec/60` §3.4); this includes Mermaid blocks |
| Macros and queries | In a block whose text starts with `{{`, or after `{{` and before the next `}}` on the same logical line, or after an unclosed `{{` on that line (`spec/60` §3.6, §4.4.2a) |
| Property line | On a logical line whose trimmed content is a property line as defined in `spec/95` §3.1: a key of characters that are neither whitespace nor `:`, then `::`, then a space or the line end (`std::vec::Vec is …` is not one) |
| Page link | After `[[` and before the next `]]` on the same logical line, or after an unclosed `[[` on that line |
| Markdown link destination | After the `](` of a Markdown link or image and before its closing `)`, including an optional title (`spec/60` §4.4.3, §4.4.4) |

Everywhere else the replacement applies, including headings, quote blocks,
task blocks and the label `[…]` of a Markdown link.

## 6. Acceptance Criteria

- TQ1: With `"off"` or no setting, `"` and `'` behave exactly as §4.7 and §4.4
  specify.
- TQ2: With `"de"`, each example in §3.2 holds; with `"en"`, the same examples
  hold with the `"en"` characters.
- TQ3: With a selection, `"` and `'` wrap it in opener and closer of their kind
  and keep the selection.
- TQ4: Backspace between an adjacent opener and closer of the same kind deletes
  both.
- TQ5: Undo directly after each kind of replacement, including the apostrophe,
  yields the straight result; a second undo removes it; redo restores the
  typographic result.
- TQ6: In each context of §5, `"` and `'` produce the straight result of §4.7.
- TQ7: Application paste (including a bracketed terminal paste event),
  loading or reloading text containing `"` or `'` never changes it. Terminal
  paste arriving as keystrokes is typing (§1).
- TQ8: Typing `"` or `'` in Quick Open, dialogs or the table editor inserts the
  straight character.
- TQ9: With `"de"`, `'` after a letter inserts `’`, unless a single quotation
  is open on the logical line without its closer (§3.5); then it inserts `‘`.
  With `"en"`, it inserts `’` in both cases.
