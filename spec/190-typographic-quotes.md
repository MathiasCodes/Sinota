# Typographic Quotes

Status: Initiative 190 in progress.

## Depends on

- `spec/15-configuration.md` §3.9 (`[editor]` flags)
- `spec/20-editor-interaction.md` §4.4 (Backspace) and §4.7 (Auto-Pairing)
- `spec/30-text-buffer.md` §6 and `spec/50-command-model.md` (undo grouping)
- `spec/60-content-formatting.md` §3.4, §3.6, §4.2, §4.4 (syntax contexts)
- `spec/68-quickopen-content-search.md` §4 (quote-insensitive search)
- `spec/95-persistence.md` §3.1, §5.3 (property lines)

## 1. Goals and Non-Goals

### Goals

- Typing `"` in the block editor produces typographic quotation marks of a
  configured style, similar to word processors.
- Places where `"` is syntax keep the straight character.
- An immediate undo returns the straight character.

### Non-Goals

- Single quotation marks and the apostrophe (`'`). A follow-up initiative adds
  them; the rules in §§3–6 are phrased for quotation marks in general so that
  it only extends the character table in §2.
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

| Value | Opening `"` | Closing `"` |
|---|---|---|
| `"off"` (default) | — | — |
| `"de"` | `„` (U+201E) | `“` (U+201C) |
| `"en"` | `“` (U+201C) | `”` (U+201D) |

With `"off"`, typing `"` behaves exactly as `spec/20-editor-interaction.md`
§4.7 specifies. An unsupported value is a parse error
(`spec/15-configuration.md` §5.2).

§§3.1–3.3 apply only in the block editor in Edit mode, only to the input
event that types `"`, and only outside the excluded contexts of §5. §3.4
applies to Backspace in the block editor whenever `smart_quotes` is not
`"off"`, in every context. In this spec, *opener* and *closer* are the active
style's characters.

## 3. Typing `"`

### 3.1 Opening Position

The cursor is at an opening position when it is at the block start, at the
start of a logical line, or directly after whitespace, `(`, `[`, `{` or the
opener.

### 3.2 Without a Character Selection

Checked in this order:

1. The character directly after the cursor is the closer or a straight `"`:
   insert nothing and move the cursor over it (as for `"` in §4.7). This keeps
   a straight pair restored by undo (§4) straight.
2. The cursor is at an opening position: insert opener and closer; the cursor
   sits between them.
3. Otherwise: insert the closer only; the cursor follows it.

Examples for `"de"` (`|` is the cursor):

| Before | After typing `"` |
|---|---|
| `Er sagte |` | `Er sagte „|“` |
| `Er sagte „Hallo|“` | `Er sagte „Hallo“|` |
| `Er sagte „Hallo|` | `Er sagte „Hallo“|` |
| `(|)` | `(„|“)` |
| `"Hallo|"` | `"Hallo"|` |

### 3.3 With a Character Selection

Insert the opener before and the closer after the selection, as §4.7 does for
`"`. The selection still covers the originally selected text.

### 3.4 Backspace

With the cursor directly after an opener whose next character is the matching
closer, Backspace deletes both, as for `""` in §4.4.

## 4. Undo and Redo

The replacement is an undo step of its own:

1. The first undo after an input of §3.2 (2) or (3) or §3.3 replaces the
   typographic characters with the straight result that §4.7 would have
   produced with `"off"`: `„“` becomes `""`, a lone `“` becomes `"`, and
   `„selection“` becomes `"selection"`. Cursor and selection keep their
   position relative to the text.
2. The next undo removes the straight characters, as undo of that input does
   today.
3. Redo reapplies both steps in order.

Neither step coalesces with neighbouring text inserts
(`spec/50-command-model.md`, coalescing rules). Typing `„Hallo` quickly and
then undoing removes `Hallo`, then reverts `„“` to `""`, then removes `""`.
Skipping over a closer (§3.2 (1)) is not a replacement and undoes as today.

## 5. Excluded Contexts

No replacement takes place, and `"` behaves as §4.7 specifies, when the cursor
is:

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

- TQ1: With `"off"` or no setting, all existing §4.7 and §4.4 behaviour for
  `"` is unchanged.
- TQ2: With `"de"`, each example in §3.2 holds; with `"en"`, the same examples
  hold with `“` and `”`.
- TQ3: With a selection, `"` wraps it in opener and closer and keeps the
  selection.
- TQ4: Backspace between an adjacent opener and closer deletes both.
- TQ5: Undo directly after each kind of replacement yields the straight result;
  a second undo removes it; redo restores the typographic result.
- TQ6: In each context of §5, `"` produces the straight result of §4.7.
- TQ7: Application paste (including a bracketed terminal paste event),
  loading or reloading text containing `"` never changes it. Terminal paste
  arriving as keystrokes is typing (§1).
- TQ8: Typing `"` in Quick Open, dialogs or the table editor inserts `"`.
