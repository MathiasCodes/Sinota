# Formatting & Markup

## Depends on
  - 20-editor-interaction.md (cursor & editing semantics)
  - 30-text-buffer.md (text storage, grapheme safety)
  - 40-rendering-pipeline.md (visual-line mapping)
  - 50-command-model.md (commands & rendering invalidation)

---

## 1. Goals & Non-Goals

### Goals
- Provide **useful but minimal** formatting for knowledge work
- Support headings for document structure
- Hide formatting markers for a clean visual appearance
- Preserve editor performance and predictable cursor behavior
- Maintain accurate cursor positioning despite hidden markers
- Avoid complex parsing or layout-altering constructs
- Remain compatible with block-based editing and soft-wrap rendering

### Non-Goals
- Full Markdown compliance
- Nested or recursive inline parsing
- Layout-affecting elements beyond the supported subset (except inline image syntax with reserved-row rendering)

---

## 2. Design Principles

1. **Formatting is purely visual**
   - Formatting MUST NOT change stored text
   - No invisible control characters

2. **Edit-mode vs. View-mode rendering**
   - **Focused block** (cursor inside): Markers are **visible**, raw text shown
   - **Non-focused blocks**: Markers are **hidden**, formatted text shown
   - This allows intuitive editing while maintaining a clean reading experience

3. **Cursor-to-Display Mapping (non-focused blocks only)**
   - A mapping layer translates between raw byte offsets and display positions
   - Only needed for non-focused blocks where markers are hidden
   - Focused block uses 1:1 raw-to-display mapping (no translation needed)

4. **Wrapping depends on block focus**
   - **Focused block**: Wrapping uses raw text width (markers visible)
   - **Non-focused blocks**: Wrapping uses display text width (markers hidden)

5. **Graceful degradation**
   - Invalid or unclosed markers are rendered verbatim (no hiding, no styling)

6. **Future: Configurable link-target marker visibility**
   - Marker visibility may become configurable for page-link and block-reference markers only
   - Default behavior described above will remain the initial implementation

---

## 3. Supported Block-Level Markup

Block-level heading detection is based on the first logical line of a block.

### 3.1 Headings

| Markup | Level | Rendering Style |
|--------|-------|-----------------|
| `# text` | H1 (Title) | Bold + Cyan foreground |
| `## text` | H2 | Bold + Yellow foreground |
| `### text` | H3 | Bold + Dim modifier |
| `#### text` | H4 | Underlined |

Rules:
- Heading markers MUST be at the start of the first logical line in block text
- A space MUST follow the hash characters (e.g., `# ` not `#text`)
- If the first logical line is a heading, the block is a heading block for spacing/separator purposes
- The hash prefix of the first logical line is hidden in non-focused blocks (see §7.1)
- Heading text styling applies only to the first logical line content
- Additional logical lines in the same block are rendered as normal text (with normal inline markup rules)
- Headings still receive the standard bullet prefix (`•`) like all blocks
- Maximum 4 heading levels supported; additional `#` characters render verbatim
- Page links are supported inside the heading line

Examples:
```
Stored text:     "# Welcome to Sinota"
Rendered as:     "• Welcome to Sinota" (Bold + Cyan)

Stored text:     "## Chapter One"
Rendered as:     "• Chapter One" (Bold + Yellow)

Stored text:     "#NoSpace"
Rendered as:     "• #NoSpace" (Plain text - no space after #)
```

### 3.2 Heading Detection Algorithm

```
function detect_heading(block_text):
    first_line = block_text split at first "\n"
    if first_line starts with "#### ":
        return Heading(level=4, content_start=5)
    else if first_line starts with "### ":
        return Heading(level=3, content_start=4)
    else if first_line starts with "## ":
        return Heading(level=2, content_start=3)
    else if first_line starts with "# ":
        return Heading(level=1, content_start=2)
    else:
        return None
```

Note: Check longer prefixes first to avoid `#### ` matching as `# `.

### 3.3 Heading Configuration

Each heading level (H1-H4) supports comprehensive visual configuration including spacing, text styling, and optional separators.

#### 3.3.1 Spacing

- Each heading level may insert configurable blank lines **above** and **below** the heading when rendered.
- **Above spacing:** Blank lines inserted **before** the separator (if enabled) or before the heading text (if no separator).
- **Below spacing:** Blank lines inserted **after** the separator (if enabled) or after the heading text (if no separator).
- Allowed values (per level, per side): 0–10 blank lines.
- Defaults:
  - H1: 1 above / 0 below
  - H2: 1 above / 0 below
  - H3: 0 above / 0 below
  - H4: 0 above / 0 below
- Spacing applies to rendered rows only; stored text remains unchanged.
- Spacing is applied in both focused (edit) and non-focused (view) modes for layout stability.

#### 3.3.2 Text Styling

Each heading level supports configurable text styling:

- **Bold:** Enable/disable bold text (default: true for H1-H4)
- **Italic:** Enable/disable italic text (default: false for all levels)
- **Color:** Configurable text color using same format as date headers:
  - `"Default"` — Use terminal default color
  - Named colors — E.g., `"Red"`, `"Cyan"`, `"LightBlue"`
  - RGB arrays — `[r, g, b]` with values 0-255

Defaults:
- H1: Bold, not italic, color `[100, 150, 255]` (strong blue)
- H2: Bold, not italic, color `[100, 200, 100]` (strong green)
- H3: Bold, not italic, color `[100, 200, 100]` (strong green)
- H4: Bold, not italic, color `"Default"` (terminal default)

#### 3.3.3 Separators

Each heading level supports optional separator lines above and/or below the heading text:

- **Enabled:** Enable/disable separator (default: varies by level)
- **Character:** Character to use for separator line (default: varies by level)
- **Color:** Separator color (same format as text color, default: varies by level)
- **Width:** Separator width mode:
  - `"full"` — Separator spans full viewport width (default)
  - `"text"` — Separator matches heading text width

Defaults:
- H1:
  - Separator above: enabled, char `"-"`, color `[50, 50, 50]`, width `"full"`
  - Separator below: enabled, char `"="`, color same as H1 text, width `"text"`
- H2:
  - Separator above: disabled
  - Separator below: enabled, char `"-"`, color same as H2 text, width `"text"`
- H3:
  - Separator above: disabled
  - Separator below: disabled
- H4:
  - Separator above: disabled
  - Separator below: disabled

#### 3.3.4 Rendering Order

When rendering a heading with separators and spacing:

1. Spacing above (blank lines)
2. Separator above (if enabled)
3. Heading text (with configured styling)
4. Separator below (if enabled)
5. Spacing below (blank lines)

Example rendering for H1 with default config:
```
[1 blank line]                    ← spacing above
─────────────────────────────     ← separator above (full width, gray)
# My Heading                      ← heading text (bold, blue)
═══════════                       ← separator below (text width, blue)
                                  ← spacing below (0 lines)
```

#### 3.3.5 Configuration Structure

Heading configuration is stored in `VisualConfig` under `heading` field:

```rust
pub struct HeadingLevelsConfig {
    pub h1: HeadingConfig,
    pub h2: HeadingConfig,
    pub h3: HeadingConfig,
    pub h4: HeadingConfig,
}

pub struct HeadingConfig {
    pub above: usize,              // Spacing above (0-10)
    pub below: usize,              // Spacing below (0-10)
    pub bold: bool,                // Enable bold text
    pub italic: bool,              // Enable italic text
    pub color: HeadingColor,       // Text color
    pub separator_above: SeparatorConfig,
    pub separator_below: SeparatorConfig,
}

pub struct SeparatorConfig {
    pub enabled: bool,
    pub char: char,
    pub color: Option<HeadingColor>,
    pub width: SeparatorWidth,
}

pub enum SeparatorWidth {
    Full,   // Span full viewport width
    Text,   // Match heading text width
}

// Type alias for consistency with date headers
pub type HeadingColor = DateHeaderColor;
```

TOML configuration example:

```toml
[visual.heading.h1]
above = 1
below = 0
bold = true
italic = false
color = [100, 150, 255]

[visual.heading.h1.separator_above]
enabled = true
char = "-"
color = [50, 50, 50]
width = "full"

[visual.heading.h1.separator_below]
enabled = true
char = "="
color = [100, 150, 255]  # Same as heading text color
width = "text"
```

#### 3.3.6 Horizontal Rule Blocks

A block is treated as a horizontal rule when its full text is exactly:

```
---
```

Rules:
- Match is exact and byte-for-byte (`text == "---"`).
- Variants such as `----`, ` ---,` trailing/leading spaces, or multiline text are
  not horizontal rules.
- In non-focused display rendering, horizontal-rule blocks render as a
  full-width separator line using `visual.horizontal_rule.color`.
- In focused/raw rendering, the stored text (`---`) remains visible for editing.
- This is a visual-only transform; stored text remains unchanged.

### 3.4 Code Blocks

Multi-line code blocks use fenced code block syntax with optional syntax highlighting.

#### 3.4.1 Syntax

```
```language
code line 1
code line 2
```
```

Rules:
- Opening fence: Three backticks (` ``` `) optionally followed by language identifier
- Closing fence: Three backticks (` ``` `) on a line by itself
- Language identifier: Optional, case-insensitive (e.g., `rust`, `python`, `javascript`)
- Content: All lines between opening and closing fence
- Nesting: Code blocks cannot be nested
- Block structure: Code snippets must live entirely inside one block (§3.4.2)

#### 3.4.2 Block Structure

Code snippets **must live entirely inside a single block** (a block is the text on a `- ` line plus its continuation lines).  
Fences and content never cross block boundaries.

Inside a block:
- Any line whose trimmed text starts with ` ``` ` opens or closes a snippet.
- The language identifier (optional) is read from that same line after the backticks.
- All non-fence lines that appear while a snippet is open are snippet content lines.
- Multiple snippets may appear inside one block.
- Lines outside snippets are rendered as normal text.

Example block text (single block):
```
Hier ein Snippet:
```
git log
```
Noch ein Satz.
```
python
print("hi")
```
```

#### 3.4.3 Detection Algorithm

Detection is now **per block, per line**:

```
function analyze_snippets(block_text):
    state = None
    snippets = []
    for each line with byte range (start..end):
        trimmed = line.trim_start()
        if trimmed starts with "```":
            record fence line (skip in rendering)
            if state == None:
                state = Open(language_from(trimmed))
                current_lines = []
            else:
                finalize current snippet with total_lines = len(current_lines)
                state = None
        else if state == Open(lang):
            record content line with (lang, line_no, total_lines=TBD)
    if state == Open(lang):
        finalize snippet with total_lines = len(current_lines)
```

- Fences are hidden in rendering.
- Content lines between matching fences receive code styling, line numbers (first visual line only), and optional language label on the first content line of each snippet.
- Unknown languages fall back to plain text styling with the code background.

#### 3.4.4 Rendering Behavior

**Visual styling (configurable via `CodeBlockConfig`):**
- Background color (default: none → standard background)
- Optional border (style: None, Single, Double, Rounded)
- Optional line numbers (absolute, dynamic width, right-aligned)
- Language label display (top-left corner)
- Syntax highlighting (using `syntect` library)
- Edit-mode character selection highlight overlays code-line background/syntax styling for the selected byte range.
- When `background_color` is set, the code-block background applies only inside the code-block container. Indentation, bullet-prefix space, and any outer margin cells remain untouched.
- In bordered mode, each visible code-content row fills the full inner frame width with the configured background color, including the trailing interior padding before the right border.

**Line wrapping:**
- Long lines are wrapped at word boundaries (same as normal text)
- Wrapped lines continue with same background color
- Line numbers (if enabled) only on first visual line of each logical line
- Wrapped visual lines are indented to start in the same column as the code text (i.e., after the line-number + separator column) so continuation lines align under the first line
- No implicit blank line is inserted after a code block; a blank line appears only if present in the source text. This applies to every view that renders blocks, including Single Page, Stream, backlinks sections, and overviews
- An empty block immediately following a fenced code block remains a visible, source-owned empty row, whether or not the closing fence exists. A synthetic row introduced by code-block framing must not create a second blank row or consume the following block's row.
- When viewport clipping hides a code-block header/footer row, visible code content rows still render the full frame layout (left/right borders, inner padding, and line-number gutter) from row metadata alone.

**Language label:**
- Displayed in top-left corner of code block (if language specified)
- Format: `[language]` (e.g., `[rust]`, `[python]`)
- Rendered in dimmed color (e.g., `Color::DarkGray`)
- Positioned above first content line
- In bordered mode, the language label belongs to the header row only and MUST NOT be rendered on content rows even if the header is currently off-screen.

**Line numbers:**
- Enabled/disabled via `show_line_numbers` config
- Absolute line numbers (1, 2, 3, ...)
- Dynamic width based on total line count
- Right-aligned with padding
- Separator: ` │ ` (pipe with spaces)
- Color: Dimmed (e.g., `Color::DarkGray`)

**Example rendering (with line numbers, border, language label):**
```
┌─ [rust] ────────────────────────┐
│  1 │ fn main() {                │
│  2 │     println!("Hello");     │
│  3 │ }                          │
└─────────────────────────────────┘
```

**Example rendering (minimal, no line numbers, no border):**
```
[rust]
fn main() {
    println!("Hello");
}
```

#### 3.4.5 Syntax Highlighting

Syntax highlighting is provided by the `syntect` library.

**Behavior:**
- Enabled by default for all recognized languages
- Uses `SyntaxSet::load_defaults_newlines()` for language support
- Theme: Terminal-adapted or Solarized Dark (configurable)
- Fallback: Plain text rendering for unknown languages
- Performance: Highlighting cached per `(block_id, revision)`

**Supported languages:**
- All languages supported by Sublime Text/TextMate grammars
- Common languages: Rust, Python, JavaScript, TypeScript, C, C++, Java, Go, Ruby, PHP, HTML, CSS, JSON, YAML, Markdown, SQL, Shell, etc.
- Full list: Hundreds of languages via `syntect` built-in syntax definitions

**Color mapping:**
- `syntect` provides RGB colors
- Colors mapped to ratatui `Color::Rgb(r, g, b)`
- Terminal compatibility: RGB colors may fall back to nearest 256-color or 16-color equivalent

#### 3.4.6 Editing Behavior

**No special editing behavior:**
- Code blocks edited like normal text
- No auto-indentation
- No bracket matching
- No syntax validation
- Cursor navigation: Normal character-by-character movement
- Code-copy commands use stored source, not display-mode transforms such as
  syntax highlighting, block-reference resolution, borders, line numbers or
  Mermaid diagrams. The code-only clipboard payload and final-fence newline
  rule are specified in `spec/70-clipboard-integration.md` §5.2.1.

#### 3.4.7 Configuration Structure

Code block rendering is configured via `CodeBlockConfig` in `src/core/config.rs`:

```rust
pub struct CodeBlockConfig {
    /// Background color for code blocks
    pub background_color: Option<Color>,

    /// Border style (None, Single, Double, Rounded)
    pub border_style: BorderStyle,

    /// Border color (if border enabled)
    pub border_color: Option<Color>,

    /// Show line numbers
    pub show_line_numbers: bool,

    /// Show language label
    pub show_language_label: bool,

    /// Syntax highlighting theme name
    pub syntax_theme: String,
}

pub enum BorderStyle {
    None,
    Single,    // ┌─┐ │ └─┘
    Double,    // ╔═╗ ║ ╚═╝
    Rounded,   // ╭─╮ │ ╰─╯
}

pub struct InlineCodeConfig {
    /// Background color for inline code
    pub background_color: Option<Color>,

    /// Foreground color for inline code
    pub foreground_color: Option<Color>,
}

impl Default for CodeBlockConfig {
    fn default() -> Self {
        Self {
            background_color: None,
            border_style: BorderStyle::None,
            border_color: None,
            show_line_numbers: false,
            show_language_label: true,
            syntax_theme: "Solarized (dark)".to_string(),
        }
    }
}

impl Default for InlineCodeConfig {
    fn default() -> Self {
        Self {
            background_color: Some(Color::DarkGray),
            foreground_color: None,
        }
    }
}
```

**Integration:**
- Add `code_block: CodeBlockConfig` field to `VisualConfig`
- Add `inline_code: InlineCodeConfig` field to `VisualConfig`
- Pass config through rendering pipeline to code block renderer
- Use `inline_code` config in `span_style_to_ratatui()` for `SpanStyle::Code`

---

### 3.4A Quote Blocks

Quote blocks use a plain-text convention inside ordinary blocks.

#### 3.4A.1 Syntax

Quote block:

```markdown
- > Wir leiden öfter in der Vorstellung als in der Wirklichkeit.
```

Quote with attribution:

```markdown
- > Wir leiden öfter in der Vorstellung als in der Wirklichkeit.
  -- [[Seneca]]
```

Multi-line quote with explicit blank line:

```markdown
- > Erste Zeile des Zitats
  
  Zweite Zeile nach einer Leerzeile
  -- [[Seneca]]
```

Rules:
- A block is a quote block when its first logical line starts with `> `.
- Quote-block detection depends only on the first logical line.
- The `> ` marker is part of stored text and remains visible in focused/raw rendering.
- Quote blocks may contain additional logical lines after the first line.
- Additional logical lines, including empty logical lines, belong to the same quote block and remain part of the quote content.
- Blank lines inside quote-block text are allowed and MUST be preserved exactly like ordinary hard line breaks.

#### 3.4A.2 Attribution Lines

- A direct child block of a quote block whose text starts with `-- ` is treated as that quote's attribution line.
- Attribution detection is purely structural and text-based; no new `BlockType` is introduced.
- The attribution line is optional.
- For the MVP, only the first direct child matching `-- ` receives attribution-specific rendering.
- Additional children remain ordinary child blocks with no quote-specific rendering.
- Attribution blocks may contain page links, block references, inline code, italic markers, and other supported inline markup.

#### 3.4A.3 Rendering Behavior

Edit/focused mode:
- Quote blocks render raw stored text, including the leading `> `.
- Attribution blocks render raw stored text, including the leading `-- `.
- No typography substitution occurs while the block is focused for editing.

Select/non-focused mode:
- Quote blocks receive quote-specific visual styling so they stand out from ordinary blocks.
- The quote marker `> ` MAY be hidden or visually de-emphasized, but the remaining quote text must preserve normal cursor/display mapping semantics for non-focused markup.
- Quote styling should follow common note-taking/editor conventions: a subtle left quote bar or indentation accent is preferred over heavy framing.
- The quote text itself may also be slightly dimmed or colored, but readability must remain high and links/other inline markup must stay recognizable.
- Attribution blocks render their `-- ` prefix as `— `.
- The full attribution line renders in italic.
- Inline styles inside the attribution line are combined with the attribution base style instead of replacing it.
- Page links inside attribution lines therefore remain visibly recognizable as links while also rendering italic.

#### 3.4A.4 Highlighting Guidance

The quote block itself should be visually distinct in non-focused mode.

Recommended default treatment:
- add a subtle left-side quote bar in the block prefix/indentation area
- keep the quote text on the normal background
- optionally use a slightly dimmer foreground or dedicated quote color

Not recommended for the MVP:
- full border boxes
- large background fills
- heavy indentation that changes document rhythm substantially

Rationale:
- Most writing tools and note-taking apps distinguish quotes with a left rule, lighter color, and/or small indentation.
- A restrained treatment fits Sinota's existing block-first renderer better than a card-like container.

#### 3.4A.5 Editing Semantics

- Quote blocks and attribution blocks keep ordinary block editing semantics.
- Creating a quote or attribution is done through normal text input.
- If a quote block no longer starts with `> `, its quote-specific rendering disappears.
- If an attribution child no longer starts with `-- `, its attribution-specific rendering disappears.
- If an attribution block stops being a direct child of a quote block, it becomes an ordinary block.

---

### 3.4B Callout Blocks

Callout blocks mark a block as a note, tip, important remark, warning or
caution with a plain-text keyword.

#### 3.4B.1 Syntax and Recognition

```markdown
- NOTE: Dieser Vorgang kann lange dauern
- WARNING: Dieser Vorgang kann nicht rückgängig gemacht werden
```

Rules:
- A block is a callout block when its stored text starts at byte offset `0`
  with one of the five fixed markers `NOTE: `, `TIP: `, `IMPORTANT: `,
  `WARNING: ` or `CAUTION: ` (keyword, `:`, one space).
- Keywords are exact and uppercase. `Note: see agenda`, `NOTE:text` and
  `NOTE:: value` are not callouts.
- The marker may be followed by any text, including none (`WARNING: ` alone is
  an empty callout).
- The set of kinds is fixed; configuration cannot add kinds.
- The whole block, including all further logical lines, is the callout. Child
  blocks are ordinary blocks and receive no callout rendering.
- Only offset `0` counts, so `TODO WARNING: …` is a task (§4.5), not a
  callout, and `WARNING: TODO …` is a callout, not a task. A callout block is
  never also a heading, quote, query or horizontal-rule block, because each of
  those requires a different prefix at offset `0`.
- The marker is stored text. Callout rendering is visual only and never
  changes stored text.

#### 3.4B.2 Bar Rendering (Default)

With `border_style = "None"` (the default), a callout shows a coloured bar
between the block bullet and the block text:

```
• ▎ ⚡ Warnung: Dieser Vorgang kann nicht rückgängig gemacht werden
  ▎ eine zweite Zeile desselben Blocks
```

- The block bullet is rendered exactly as for an ordinary block: standard or
  collapsed bullet, normal bullet colour, on the first visual row only.
- The bar segment is the bar glyph `▎` followed by the same gap that separates
  the bullet from the block text, that is the trailing whitespace of
  `visual.standard_bullet` (one space for the default `"• "`). It stands at the
  column where the block text of an ordinary block starts, on every visual row
  of the block, including soft-wrapped rows and further logical lines. The
  text follows after the bar segment.
- The bar segment takes its display width from the block's wrap width, like
  the frame inset (§3.4B.3), so the renderer and cursor movement wrap the
  callout text at the same width.
- The bar segment is decoration. A click on it maps like a click on the first
  text column of the same visual row.
- The bar is shown in both focused and non-focused rendering.
- Non-focused block: the marker (`WARNING: `) is hidden and replaced by the
  symbol, one space, the label, `:` and one space (`⚡ Warnung: `). An empty
  symbol omits the symbol and its space. Symbol and label are inserted display
  text, not stored text; they use the callout colour and bold. A click on them
  maps to the first raw byte after the marker.
- Focused block: the raw text, including the marker, is shown unchanged after
  the bar segment.
- Text after the marker uses `text_color`, or the normal text colour when unset.
  Inline markup (§4) keeps working; link, tag and emphasis styles are applied
  on top of the callout text style.
- Fenced code snippets (§3.4, including Mermaid sources), tables (§3.5) and
  inline images (§4.4.4) inside a callout block are rendered as plain text
  lines: no code frame, table grid, diagram or reserved image rows. Copy
  commands keep using stored source (`spec/70-clipboard-integration.md`).
- Deleting or breaking the marker removes the callout rendering on the next
  render.

#### 3.4B.3 Frame Rendering

With `border_style = "Single"`, `"Double"` or `"Rounded"`, the callout is
framed like a bordered code block (§3.4.4) instead of showing a bar:

```
╭─ ⚡ Warnung ───────────────────────────────────────╮
│ Dieser Vorgang kann nicht rückgängig gemacht werden │
╰─────────────────────────────────────────────────────╯
```

- The frame occupies the block's content area after indentation and bullet
  prefix; the block keeps its normal bullet, which appears on the header row.
- The header row carries symbol and label in the top border; the footer row
  closes the frame. Both are synthetic rows that follow the code-block rules
  for synthetic rows, viewport clipping and blank rows (§3.4.4).
- Non-focused block: the marker is hidden; content rows show the text after
  the marker without an inline label.
- Focused block: the frame stays; content rows show the raw text including
  the marker.
- Frame glyphs and the header label use the callout colour.
- All other rules of §3.4B.2 apply, except those about the bar segment.

#### 3.4B.4 Views

Callout rendering applies wherever document blocks are rendered: single page,
Journal Stream, backlinks sections, block excerpt view and both Split View
panes. One-line result lists (Quick Open, task cockpit, query results) show
the stored text unchanged.

#### 3.4B.5 Configuration

Each kind is configured under `[visual.callouts.<kind>]`, with `<kind>` one of
`note`, `tip`, `important`, `warning`, `caution`:

```rust
pub struct CalloutsConfig {
    pub note: CalloutConfig,
    pub tip: CalloutConfig,
    pub important: CalloutConfig,
    pub warning: CalloutConfig,
    pub caution: CalloutConfig,
}

pub struct CalloutConfig {
    /// Label text; `None` uses the localised default label.
    pub label: Option<String>,
    /// Symbol before the label; empty string for none.
    pub symbol: String,
    /// Colour of bar, frame, symbol and label.
    pub color: Color,
    /// Colour of the callout text; `None` uses the normal text colour.
    pub text_color: Option<Color>,
    /// `None` renders the bar; other styles render a frame.
    pub border_style: BorderStyle,
}
```

Defaults:

| Kind | Label (en / de) | Symbol | `color` |
|---|---|---|---|
| `note` | Note / Hinweis | `📝` | `[100, 150, 255]` |
| `tip` | Tip / Tipp | `💡` | `[100, 200, 100]` |
| `important` | Important / Wichtig | `❗` | `[170, 120, 255]` |
| `warning` | Warning / Warnung | `⚡` | `[230, 180, 60]` |
| `caution` | Caution / Vorsicht | `⛔` | `[240, 90, 90]` |

For every kind: `label` unset, `text_color` unset, `border_style = "None"`.
All default symbols have East Asian Width "Wide" (display width 2), so labels
of all kinds start at the same column.
Default labels follow `locale.language` (`spec/98-internationalization.md`);
a configured `label` is shown verbatim in every language. `color` and
`text_color` are colour fields and may be overridden by the theme file
(`spec/15-configuration.md` §3.6).

TOML example:

```toml
[visual.callouts.warning]
label = "Achtung"
symbol = "⚡"
color = [230, 180, 60]
text_color = "Default"
border_style = "Rounded"
```

#### 3.4B.6 Acceptance Criteria

- CO-A1: `WARNING: Text` in a non-focused block renders as normal bullet, bar,
  symbol, label and text; the marker is not visible.
- CO-A2: The same block focused shows the normal bullet, the bar and the raw
  text `WARNING: Text`.
- CO-A3: `Note: Text`, `NOTE:Text`, `NOTE:: x` and `TODO WARNING: Text` are not
  callouts.
- CO-A4: A multi-line or soft-wrapped callout shows the bar on every visual row;
  its child blocks show no bar.
- CO-A5: With `locale.language = "de"` the default label is `Warnung`; a
  configured `label` overrides it; `symbol = ""` shows no symbol.
- CO-A6: With a frame style, a callout renders header, content and footer rows
  like a bordered code block, in both focus modes.
- CO-A7: A fenced code snippet or table inside a callout block renders as
  plain text lines.
- CO-A8: Cursor movement, selection and mouse clicks on callout rows map to
  correct raw offsets in both focus modes.

---

### 3.5 Tables

Markdown pipe tables are supported with block-local rendering and configurable styles.

#### 3.5.1 Syntax

Supported syntax (header + delimiter + body rows):

```markdown
| Name | Owner | Link |
| --- | --- | --- |
| Core | Team A | [[Roadmap]] |
| Perf | Team B | [Spec](https://example.com/spec) |
```

Rules:
- Header row and delimiter row are required.
- Delimiter cells must contain at least three `-` characters.
- Optional alignment markers in delimiter are supported:
  - `:---` (left)
  - `:---:` (center)
  - `---:` (right)
- Escaped pipes (`\|`) inside a cell are treated as literal content.
- Tables are recognized only when at least one body row exists.

#### 3.5.2 Block Structure

Table content **must live entirely inside a single block** (block first line + continuation lines).
Tables do not span block boundaries.

Inside a block:
- Any non-table lines before/after a valid table remain normal text lines.
- Multiple tables may appear in one block.
- Table parsing is line-based and local to the block.

#### 3.5.3 Rendering Behavior

Focused block (Edit mode):
- Render raw text (no table layout transformation).
- All Markdown table markers remain visible.

Non-focused blocks (Display mode):
- Render recognized table segments using a visual grid.
- Column widths are computed from visible cell content (after marker hiding and inline formatting mapping).
- Header row uses configurable header styling.
- Optional outer and inner borders are rendered via configurable border style.
- When an outer border is rendered, its corner and junction glyphs MUST follow `BorderStyle`.
- `BorderStyle::Rounded` MUST render rounded outer corners.
- `BorderStyle::Single` and `BorderStyle::Double` MUST render square corners that match their respective line weight.

Header visual rules:
- The header separator row must terminate cleanly at the table edges; it must not visually protrude past the outer vertical borders.
- When outer and inner borders are enabled, the header separator uses edge-closing junction glyphs at the left/right table boundaries and ordinary inner junction glyphs between columns.
- All table line glyphs use the table border foreground color consistently, including in the header row and separator row.
- Table line glyphs never inherit `header_foreground`, `header_bold`, or `header_italic`.
- `header_background` applies to header cell interior areas.
- In multi-column tables, inner vertical separators inside the header row also carry `header_background` so the header reads as one continuous band across interior column boundaries.
- The leftmost and rightmost outer vertical border glyphs in the header row do **not** carry `header_background`.

Layout rules:
- Table layout uses the row content width budget of the block (after indent/bullet prefix).
- Width allocation is deterministic for stable cursor mapping.
- If total preferred width exceeds available width, columns shrink proportionally down to a minimum width.
- Cell overflow behavior is configurable via `overflow_mode`:
  - `wrap`: wrap cell content inside the cell width (word-aware with grapheme fallback for long tokens).
  - `ellipsis`: clip overflowing cell content with ellipsis (`…`) in display mode.
- If the layout cannot fit even at minimum widths (including required borders/separators/padding),
  the table segment must gracefully fall back to raw Markdown rendering for that segment.

#### 3.5.4 Links and References in Cells

Inline markup inside cells uses existing inline parser behavior:
- `[[Page]]`
- `((block-id))`
- bare external links (§4.4.2)
- `[Label](target)`

Requirements:
- Link styling inside cells must match existing non-table styling semantics.
- Follow-link behavior must work for links in table cells.
- Cell content mapping must preserve raw byte-offset targeting for cursor/link detection.

#### 3.5.5 Editing Behavior

- Plain `Enter` inside a table segment does **not** split the block; it inserts a line break in the same block.
- `Shift+Enter` / `Ctrl+J` remains a hard line break (same as outside tables).
- A dedicated explicit split command may still split the block outside table segments.
- Raw in-block table editing stays text-first; the dedicated modal visual table editor for the first table segment in a selected block is specified in `spec/136-table-editor.md`.

#### 3.5.6 Configuration Structure

Table rendering is configured via `TableConfig` in `VisualConfig`:

```rust
pub struct TableConfig {
    pub enabled: bool,
    pub border_style: BorderStyle,         // None, Single, Double, Rounded
    pub outer_border: bool,
    pub inner_vertical: bool,
    pub inner_horizontal: bool,
    pub border_color: Option<Color>,
    pub header_bold: bool,
    pub header_italic: bool,
    pub header_foreground: Option<Color>,
    pub header_background: Option<Color>,
    pub zebra_striping: bool,
    pub zebra_background: Option<Color>,
    pub cell_padding_left: usize,
    pub cell_padding_right: usize,
    pub min_column_width: usize,
    pub overflow_mode: TableOverflowMode,  // Wrap, Ellipsis
}

pub enum TableOverflowMode {
    Wrap,
    Ellipsis,
}
```

Defaults:
- `enabled = true`
- `border_style = Rounded`
- `outer_border = true`
- `inner_vertical = true`
- `inner_horizontal = true`
- `header_bold = true`
- `cell_padding_left = 1`
- `cell_padding_right = 1`
- `min_column_width = 3`
- `overflow_mode = Wrap`

Style application rules:
- `border_color` controls the foreground color of all rendered table line glyphs.
- `header_foreground` and header text modifiers apply only to header cell content, not to line glyphs.
- `header_background` applies to header cell interiors and to inner header separators, but not to the outer left/right border glyphs.

#### 3.5.7 Performance Constraints

- Table detection must be O(n) in block text length.
- Table layout must be O(r * c) per table segment (`r` rows, `c` columns).
- No global document scan for table rendering.
- Cached layout/mapping must be keyed at least by:
  - `block_id`
  - `revision`
  - `wrap_width`
  - `render_mode`
  - effective table style config

#### 3.5.8 Acceptance Criteria

- TBL-A1: Valid Markdown table in one block renders as aligned grid in non-focused mode.
- TBL-A2: Same block in focused mode shows raw Markdown unchanged.
- TBL-A3: Links/references in cells are styled and navigable.
- TBL-A4: Plain `Enter` inside a table keeps content in the same block.
- TBL-A5: Resizing viewport recomputes table layout without cursor-mapping corruption.
- TBL-A6: Header separator lines terminate flush with the outer table border and do not visually overhang at the left or right edge.
- TBL-A7: Header text styling does not recolor any table line glyphs.
- TBL-A8: Header background fills header interiors and inner header separators, but excludes the outer left/right border glyphs.
- TBL-A9: Malformed table syntax degrades to plain text (no panic, no cross-block side effects).

---

### 3.6 Query Blocks

Query blocks embed a structured, computed query inside a single ordinary block.
They are intended for read-only result presentation in non-focused/select
rendering while preserving raw text editing in the focused block.

#### 3.6.1 Container Syntax

Canonical v1 form:

```text
{{query
FROM pages
WHERE (page.properties.tags HAS "Tool" AND page.properties.tags HAS "Linux")
SELECT page.link "Seite", page.properties.url "Webseite"
VIEW TABLE
}}
```

Recognition rules:
- A block is treated as a query block only when its full stored text starts
  with `{{query` at byte offset `0` and ends with a closing `}}`.
- The canonical form places `{{query` alone on the first logical line and `}}`
  alone on the last logical line.
- The query body is the full text between those delimiters, preserving internal
  line breaks exactly.
- `{{query ...}}` is block-level only. Inline `{{query ...}}` inside ordinary
  prose has no special meaning in v1.
- A block that merely starts with `FROM` or contains `{{query` later in the
  text is not a query block.
- Unterminated containers (missing closing `}}`) are treated as ordinary text.

#### 3.6.2 Query Language Scope

Supported clauses:
- `FROM pages`
- `FROM blocks`
- `WHERE ...`
- `SELECT ...`
- `ORDER BY page.name ASC|DESC` (optional for `FROM pages`)
- `ORDER BY block.page ASC|DESC` (optional for `FROM blocks`)
- `LIMIT <n>` (optional)
- `VIEW TABLE`
- `VIEW LIST`

Keyword rules:
- Clause keywords and logical operators are case-insensitive.
- Documentation examples use uppercase keywords for readability.

Supported boolean syntax in `WHERE`:
- `AND`
- `OR`
- `NOT`
- parenthesized grouping via `(` and `)`

Supported operators:
- `IS` for scalar fields
- `CONTAINS` for scalar text fields, using case-insensitive plain substring matching
- `HAS` for multi-value fields

#### 3.6.3 Field Paths

Allowed source fields in v1:
- `page.link`
- `page.name`
- `page.properties.<key>`
- `block.link`
- `block.text`
- `block.page`
- `block.tags`

Field semantics:
- `page.link` and `page.name` are built-in page fields.
- `page.properties.<key>` reads a page-property value by property key.
- Property keys are addressed by their stored key text after normal property
  parsing/canonical lookup rules already used elsewhere in the app.
- `page.properties.tags` is treated as a multi-value field in v1.
- All other `page.properties.<key>` fields are treated as scalar fields in v1.
- `block.link` is a source-backed link to the matched block. Activating a result
  row sourced by `block.link` opens the containing page or journal date and
  positions the cursor on the source block.
- `block.text` is the matched block's own text content. Child blocks are not
  included in the value.
- `block.page` is the human-facing source page title or journal date for the
  matched block.
- `block.tags` is the set of inline tag tokens parsed from the matched block's
  own text using the same canonical tag-token rules as virtual `tag:<tag>`
  targets and the effective `[links.schemes]` recognition used by rendering.
  Page-property tags (`tags:: ...`) are not part of `block.tags`.

Operator compatibility:
- Scalar fields support `IS` and `CONTAINS`.
- Multi-value fields support `HAS`.
- `CONTAINS` performs case-insensitive plain substring matching.
- Using `IS` or `CONTAINS` on `page.properties.tags` is a query-analysis error.
- Using `HAS` on scalar fields is a query-analysis error.
- `block.text` and `block.page` are scalar fields.
- `block.tags` is a multi-value field and supports `HAS` only.
- `block.tags HAS "X"` uses case-insensitive canonical tag matching, so `#link`,
  `#Link`, and `#LINK` match the same query value.
- Using page fields in a `FROM blocks` query, or block fields in a `FROM pages`
  query, is a query-analysis error.

Examples:

```text
page.properties.status IS "open"
page.properties.status CONTAINS "open"
page.properties.archived IS "true"
page.name CONTAINS "project"
page.properties.tags HAS "Linux"
block.tags HAS "Link"
block.text CONTAINS "https://"
```

#### 3.6.3.1 Block Query Scope

`FROM blocks` queries return real source blocks whose own text matches the query
conditions.

Rules:
- The source scope includes blocks on normal pages and journal pages.
- Blocks on the default page are excluded.
- Blocks in template subtrees (`spec/179-block-templates.md` §5) are excluded.
- Query blocks may match as ordinary source blocks only by their stored raw text;
  generated query result rows are never query sources.
- Inline tags are detected from the block's own text only. Tags in descendants do
  not make an ancestor block match, and tags in ancestors do not make descendants
  match.
- `block.tags HAS` and the `block.tags` projection use the same effective
  link-scheme recognition as tag indexing and rendering. For example, with
  `onenote` configured, `[Meeting #weekly](onenote:x)` has no `weekly` tag and
  cannot match `block.tags HAS "weekly"` solely through that label.
- If both a parent block and a child block contain the requested inline tag, both
  blocks are separate results.
- `FROM blocks` does not include page-property rows solely because a page has
  `tags:: ...`; page-property tag filtering remains a `FROM pages` concern via
  `page.properties.tags HAS "..."`.
- Results are derived presentation only and do not materialize or persist
  generated Markdown lists.

#### 3.6.4 Select Clause

The `SELECT` clause defines the output columns for the computed result.

Rules:
- `SELECT` in v1 accepts one or more comma-separated field projections.
- Each projection is an allowed field path.
- A projection may include an optional column alias as a quoted string placed
  immediately after the field path.
- If no alias is present, the renderer derives a header from the field path.

Examples:

```text
SELECT page.link "Seite", page.properties.url "Webseite"
SELECT page.name "Name", page.properties.status "Status"
```

#### 3.6.5 Order And Limit Clauses

The optional `ORDER BY` clause defines deterministic result ordering after
filtering and before limiting.

Rules:
- For `FROM pages`, v1 supports only `ORDER BY page.name ASC` and
  `ORDER BY page.name DESC`.
- For `FROM blocks`, v1 supports only `ORDER BY block.page ASC` and
  `ORDER BY block.page DESC`.
- `FROM blocks` default ordering is deterministic by source page/journal date and
  source block document position.
- `ORDER BY block.page` sorts by the same human-facing source page or journal
  date value exposed by `block.page`; ties remain in source block document
  position.
- Omitted direction defaults are not supported in v1; the direction must be
  explicit.
- `ORDER BY page.name` uses the same human-facing page-name value exposed by
  `page.name`.
- Unsupported order fields, missing directions, or unknown directions are
  query-analysis errors.

The optional `LIMIT` clause caps the number of rendered results.

Rules:
- `LIMIT` accepts a non-negative integer.
- Filtering and ordering are applied before the limit.
- Invalid, negative, or non-integer limits are query-analysis errors.
- `LIMIT 0` is valid and produces an empty result set.

#### 3.6.6 View Clause

The `VIEW` clause defines the presentation form of the computed result.

Rules:
- v1 supports two view kinds: `VIEW TABLE` and `VIEW LIST`.
- `VIEW TABLE` renders the selected projections in table form.
- `VIEW LIST` renders one compact selectable result row per query result, using
  the selected projection values as row content.
- `VIEW LIST` result rows do not render a leading Markdown list marker,
  document-block bullet, or other row prefix before the first projection value.
- When a `VIEW LIST` row contains multiple projected values, the values are
  separated by the compact inline separator ` · `.
- Omitted `VIEW` clause is a query-analysis error in v1.
- Unknown view kinds are query-analysis errors.

#### 3.6.7 Stored Text vs. Display Semantics

- Query blocks remain stored as raw text exactly as typed by the user.
- Query execution does not mutate stored block text.
- Query results are derived presentation only and are never persisted back into
  the page file as generated Markdown table text.
- Query blocks do not change the document tree or create materialized child
  blocks during evaluation.

#### 3.6.8 Query Result Interaction

Rendered query results are derived presentation, but result rows may be
selectable virtual rows while the query block is selected/non-focused.

Rules:
- The query block remains one stored document block.
- Query result rows and cells never become independent document blocks.
- Result rows are not directly editable.
- Enter on the query block's raw block selection enters Edit mode on the
  underlying query text.
- Enter on a selected rendered result row opens that row's unambiguous page
  source when one exists.
- For `FROM blocks` rows with an unambiguous block source, Enter opens the
  containing normal page and positions the cursor on the source block. If the
  source block belongs to a journal page, Enter opens Journal Stream at that date
  and positions the cursor on the source block.
- Enter on a result row without an unambiguous source is a no-op success.
- Moving selection away from the query block clears query-result row selection
  unless a later spec defines restoration.
- Result-row selection may be preserved across recomputation only when the same
  stable result row still exists; otherwise it remaps to the nearest valid row
  or clears when no rows remain.

#### 3.6.9 Query Result Performance

Query blocks are derived presentation, but rendering them must remain responsive
on large workspaces.

Rules:
- A non-focused/select render of a query block MUST NOT execute the query more
  than once for the same unchanged query text and unchanged relevant workspace
  state.
- `FROM blocks` result computation MUST NOT be run from multiple independent
  render subpaths for the same query block in the same frame/update pass.
- Selection highlighting, result-row remapping, and source-opening helpers SHOULD
  consume a shared current query result snapshot when possible rather than
  executing the same query again.
- Cache invalidation MAY be conservative in v1, but the cache freshness check
  MUST be substantially cheaper than scanning all candidate source blocks.
- Cached query results remain derived state only and MUST NOT be persisted.

#### 3.6.10 Acceptance Criteria

- QB-F1: A block that exactly uses the `{{query ... }}` container is recognized
  as a query block.
- QB-F2: A normal block that begins with `FROM` but lacks the query container is
  treated as ordinary text.
- QB-F3: Query blocks preserve their raw stored text exactly in focused/edit
  rendering.
- QB-F4: `page.link`, `page.name`, and `page.properties.<key>` are valid
  selectable fields for `FROM pages`; `block.link`, `block.text`, `block.page`,
  and `block.tags` are valid selectable fields for `FROM blocks`.
- QB-F5: `page.properties.tags HAS "X"` is valid, while
  `page.properties.tags IS "X"` and `page.properties.tags CONTAINS "X"` are
  rejected as query-analysis errors.
- QB-F6: `VIEW TABLE` and `VIEW LIST` are valid view clauses; an omitted or
  unknown view clause is a query-analysis error. `VIEW LIST` rows render without
  a leading row marker or prefix, while multi-value rows keep the ` · ` inline
  separator between projected values.
- QB-F7: Re-rendering an unchanged page containing a `FROM blocks` query reuses
  the current query result instead of repeatedly scanning all workspace blocks;
  changing relevant source block text/tag membership invalidates and refreshes
  the result.
- QB-F8: `ORDER BY page.name ASC|DESC`, `ORDER BY block.page ASC|DESC`, and
  `LIMIT <n>` are valid optional result modifiers in their matching source
  scopes; unsupported order fields or invalid limits are query-analysis errors.
- QB-F9: Rendered result rows remain virtual presentation rows, are not persisted
  as Markdown, and can open an unambiguous page or block source when selected.
- QB-F10: A `FROM blocks` query can list blocks whose inline tags match
  `block.tags HAS "X"`, including journal-page blocks, while excluding default
  page blocks and page-property `tags::` values.

---

## 4. Supported Inline Markup

Inline formatting applies to text ranges within a block.

**Note on marker visibility:** Markers are hidden in **non-focused blocks** only.
In the **focused block** (where the cursor is), all markers remain visible.
See §7.1 for the complete focus-dependent rendering rules.

### 4.1 Emphasis

| Markup | Meaning | Rendering Style |
|--------|---------|-----------------|
| `*text*` | Italic | Italic modifier |
| `**text**` | Bold | Bold modifier |
| `***text***` | Bold + Italic | Bold modifier + Italic modifier |

Rules:
- Emphasis markers must not nest another emphasis marker (no bold inside
  bold, no italic inside italic). The triple form `***text***` is the
  canonical way to combine bold and italic.
- Must open and close within the same block
- If closing marker missing, render verbatim
- The triple form requires a non-`*` character immediately after the
  opening `***` and immediately before the closing `***`; otherwise the
  parser falls back to the longest matching double/single form so that
  inputs like `****` remain empty bold.
- Markers (`*`, `**`, `***`) are hidden in non-focused blocks
- Link markup (`[[Page]]`, `((block-id))`, bare and Markdown links,
  `{{video ...}}`, images, inline code) is recognized inside an emphasis
  span so that page/block/HTTP links keep their link styling while also
  rendering with the emphasis modifier(s) on top. Emphasis markers must
  not nest further inside another emphasis span.

Examples:
```
Stored text:     "This is **bold** text"
Rendered as:     "This is bold text" (with "bold" in Bold style)

Stored text:     "Some *italic* words"
Rendered as:     "Some italic words" (with "italic" in Italic style)

Stored text:     "Both ***bold italic*** here"
Rendered as:     "Both bold italic here" (with "bold italic" in Bold+Italic style)

Stored text:     "See **[[My Notes]]** for details"
Rendered as:     "See My Notes for details" (with "My Notes" in
                 `visual.links.page` style + Bold modifier)

Stored text:     "See *[[My Notes]]* for details"
Rendered as:     "See My Notes for details" (with "My Notes" in
                 `visual.links.page` style + Italic modifier)

Stored text:     "See ***[[My Notes]]*** for details"
Rendered as:     "See My Notes for details" (with "My Notes" in
                 `visual.links.page` style + Bold + Italic modifiers)
```

### 4.2 Inline Code

| Markup | Meaning | Rendering Style |
|--------|---------|-----------------|
| `` `code` `` | Inline code | Configurable background and foreground colors |

**Visual styling (configurable via `InlineCodeConfig`):**
- Background color (default: DarkGray)
- Foreground color (default: None → terminal default)

Rules:
- No nesting
- No escaping
- Markers (backticks) are hidden in non-focused blocks
- For code-copy candidate detection, a backtick span inside a fenced snippet
  is part of that fenced source, not a separate inline-code occurrence; see
  `spec/70-clipboard-integration.md` §5.2.1.

Example:
```
Stored text:     "Run `cargo test` now"
Rendered as:     "Run cargo test now" (with "cargo test" having gray background)
```

### 4.3 Highlight

| Markup | Meaning | Rendering Style |
|--------|---------|-----------------|
| `#text#` | Highlighted text | Yellow background + Black foreground |

Rules:
- No nesting
- Must open and close on the same logical line of the same block; a visual
  soft wrap does not end a logical line
- If closing marker missing, render verbatim
- The opening `#` must be at the logical-line start or immediately after
  whitespace or opening punctuation (`(`, `[`, `{`, `"`, `„`, `“`, `'`, `‚`,
  `‘`). The closing `#` must be at the logical-line end or immediately before
  whitespace or closing punctuation (`)`, `]`, `}`, `"`, `”`, `“`, `'`, `’`,
  `‘`, `,`, `.`, `;`, `:`, `!`, `?`). `“` and `‘` close German quotations
  (`„#wichtig#“`, `‚#wichtig#‘`) and also open English ones; they are valid on
  both sides.
- A non-whitespace character must immediately follow the opening `#` and
  immediately precede the closing `#`. Both valid markers are required; an
  unmatched marker remains literal, subject to the separate tag rules in §9.1.
- Highlight has precedence over a tag only when both highlight markers meet
  these rules. The first later `#` on the same logical line is the only
  candidate closing marker for a given opener: if its boundary is invalid, do
  not skip it to pair that opener with a still later `#`. Separate tags such
  as `#one #two` remain separate tags; `#one #two#` is the tag `#one` followed
  by the highlight `#two#`.
- Markers (`#`) are hidden in non-focused blocks
- A heading requires `# ` at the start of its block line (§3.1); a valid
  `#text#` can also begin there.

Example:
```
Stored text:     "This is #important# info"
Rendered as:     "This is important info" (with "important" highlighted)

Stored text:     "(#important#), #very important#"
Rendered as:     "(important), very important" (both ranges highlighted)

Stored text:     "Keine X#-Unterstützung, XAML nur teilweise mit C# verknüpft."
Rendered as:     Unchanged (no highlight)
```

### 4.4 Links (wiki-style + Markdown-style)

| Markup | Meaning | Rendering Style |
|--------|---------|-----------------|
| `[[Page Name]]` | Page link | `visual.links.page` style |
| `((block-id))` | Block reference | `visual.links.block_ref` style |
| `https://...`, `mailto:...`, `max@example.com`, ... | External link (bare, §4.4.2) | `visual.links.external` style plus optional scheme symbol or `visual.video_embed_symbol` prefix |
| `[Text](URI)` | Markdown-style external link | `visual.links.external` style (display text only) plus optional scheme symbol or `visual.video_embed_symbol` prefix |
| `{{video URL}}` | Video macro | `visual.links.external` style on URL plus `visual.video_embed_symbol` prefix |
| `![Alt](path)` | Markdown image | Display text + optional reserved image rows |

Rules:
- Render visually distinct
- No validation
- Treated as plain text for cursor movement
- Markers (`[[`, `]]`, `((`, `))`, `[`, `](`, `)`) are hidden in non-focused blocks
- Bare external links have no markers (detected by §4.4.2)
- Markdown links: Only display text shown, URL hidden in non-focused blocks
- Video macros: `{{video URL}}` keep raw text in focused blocks and
  render as `<video_embed_symbol> URL` in non-focused blocks
- Markdown images: Only alt text is shown in non-focused blocks; image target is hidden
- Default link styles are:
  - page links: blue foreground
  - block references: magenta foreground + italic
  - external links (bare and Markdown): blue foreground + underlined

Examples:
```
Stored text:     "See [[My Notes]] for details"
Rendered as:     "See My Notes for details" (with "My Notes" using `visual.links.page`)

Stored text:     "Reference ((abc123)) here"
Rendered as:     "Reference abc123 here" (with "abc123" using `visual.links.block_ref`)

Stored text:     "Visit https://example.com for info"
Rendered as:     "Visit https://example.com for info" (with URL using `visual.links.external`)

Stored text:     "Check [the docs](https://example.com) for more"
Rendered as:     "Check the docs for more" (with "the docs" using `visual.links.external`)

Stored text:     "Demo video: {{video https://www.youtube.com/watch?v=demo}}"
Rendered as:     "Demo video: ▶ https://www.youtube.com/watch?v=demo"
                 (with URL using `visual.links.external`; `▶` comes from `visual.video_embed_symbol`)
```

#### 4.4.1 Block Reference Text Resolution

**Goal:** Display the referenced block's text instead of the block ID for better readability.

**Rendering behavior:**

**Non-focused blocks (display mode):**
- Resolve block ID to the referenced block's text
- Display the full text of the referenced block (first line only, no children)
- Render in block reference style (Magenta + Italic)
- If block not found: Display `[Block not found]` in same style
- Markers `((` and `))` are hidden (as per §4.4)

**Focused block (edit mode):**
- Display the block ID (not the resolved text)
- Markers `((` and `))` are visible (as per §7.1)
- Rationale: User needs to see the actual ID for editing

**Examples:**

Non-focused block:
```
Stored text:     "See ((550e8400-e29b-41d4-a716-446655440000)) for details"
Referenced block text: "This is the important note"
Rendered as:     "See This is the important note for details"
                      ^^^^^^^^^^^^^^^^^^^^^^^^^^^^ (magenta, italic)
```

Focused block (cursor inside):
```
Stored text:     "See ((550e8400-e29b-41d4-a716-446655440000)) for details"
Rendered as:     "• See ((550e8400-e29b-41d4-a716-446655440000)) for details"
                       ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ (magenta, italic, ID visible)
```

Block not found:
```
Stored text:     "See ((invalid-id)) for details"
Rendered as:     "See [Block not found] for details"
                      ^^^^^^^^^^^^^^^^^ (magenta, italic)
```

**Implementation notes:**
- Block text resolution happens during rendering phase
- Cache resolved text per (block_id, revision) to avoid repeated lookups
- Only first line of referenced block is used (no children, no nested blocks)
- Text wrapping applies to resolved text (may span multiple visual lines)
- No length limit on resolved text (full text is displayed)

#### 4.4.2 External Link Detection

**Goal:** Automatically detect and style links to targets outside Sinota
(web pages, e-mail addresses, phone numbers, other applications) in block
text.

**Terminology:**
- An **external link** is a bare link detected by the rules below, a Markdown
  link whose target is an external URI (§4.4.3), or a `{{video URL}}` macro
  (§4.4.2a).
- Its **scheme** is the part before the first `:`, compared
  case-insensitively.
- The **recognised schemes** are the built-in schemes plus the schemes
  configured under `[links.schemes]` (`spec/15-configuration.md` §3.12).
- In other specs, "HTTP link" means an external link unless the text names
  `http`/`https` explicitly.

**Built-in recognition (cannot be disabled):**
1. **Hierarchical URIs:** any URI of the form `<scheme>://…` that the
   `linkify` crate (v0.10+) detects as a URL, whatever its scheme (for example
   `http`, `https`, `ftp`, `file`, `vscode`). Sinota adds no special handling
   for `file:`.
2. **`mailto:` and `tel:` URIs:** written without `//`, detected by the
   scheme rule below.
3. **Bare e-mail addresses:** addresses the `linkify` crate detects as
   e-mail (for example `max@example.com`; the domain must contain a dot),
   narrowed as follows. The link target is `mailto:` followed by the address.
   - The address starts at the first character of the part before `@` that is
     an ASCII letter or digit, one of `._%+-`, or a non-ASCII letter or digit;
     leading characters outside this set (for example `` ` ``, `*`, `#`, `'`,
     `„`) are not part of the link. If nothing remains before `@`, there is no
     link.
   - Trailing characters after the domain that are not ASCII letters, digits,
     `.` or `-`, or non-ASCII letters or digits (for example `“`, `»`), are
     not part of the link; a trailing `.` is trimmed as well.
   - An address immediately followed by `:` and a non-whitespace character is
     not a link (for example `git@github.com:org/repo.git`).
   - So inline code, emphasis and tags keep their markup:
     `` `max@example.com` `` stays inline code, `**max@example.com**` is bold
     text containing a link, `#tag@example.com` stays a tag.

**Configured recognition:** every scheme listed under `[links.schemes]` is
detected by the scheme rule below, whether it is followed by `//` or not (for
example `onenote:`, `msteams:`).

**Scheme rule (for `mailto:`, `tel:` and configured schemes):**
- The scheme matches `[A-Za-z][A-Za-z0-9+.-]*` and is a recognised scheme.
- The character before the scheme is the start of the text or not one of
  `A-Za-z0-9+.-` (so `Xonenote:` is not a link, `(onenote:…)` is).
- The `:` is followed by at least one character that is neither whitespace nor
  `:` (so `Note: text` and properties `key:: value` are never links).
- The link extends up to, but excluding, the next whitespace or `<`, `>`, `"`.
- Trailing punctuation is trimmed as for `linkify` URLs: trailing
  `.`, `,`, `:`, `;`, `!`, `?`, `'` are excluded, and a trailing `)`, `]` or
  `}` is excluded when it has no matching opening bracket inside the link.

**Precedence:**
- A link detected by the scheme rule wins over any `linkify` URL or e-mail
  address that starts inside it. Example: with `onenote` configured,
  `onenote:https://d.docs.live.net/…#Notes&section-id={…}&end` is one
  `onenote:` link; without `onenote` configured, only the embedded
  `https://…` part is a link.
- A bare e-mail address inside a recognised link (for example
  `mailto:max@example.com` or `https://user@example.com/`) is not a separate
  link.

**Edge cases (all detection kinds):**
- Trailing punctuation: `https://example.com.` → URL is `https://example.com` (without period)
- URLs in parentheses: `(https://example.com)` → URL is `https://example.com` (without closing paren)
- Multiple punctuation: `https://example.com,` → URL is `https://example.com` (without comma)
- Query parameters: `https://example.com?q=test` → Full URL including query string
- `Write to mailto:max@example.com.` → link is `mailto:max@example.com`
- `Call tel:+49301234567!` → link is `tel:+49301234567`

**Rendering:**
- External link style: `visual.links.external` (default: blue + underlined)
- No markers to hide (link text is displayed as-is)
- Both focused and non-focused blocks render bare external links identically

**Visual Indicator:**
- In non-focused blocks, an external link MAY be prefixed with a symbol and
  one trailing space: `🌐 https://example.com`
- The symbol is looked up by the link's scheme in the effective
  `[links.schemes]` table (`spec/15-configuration.md` §3.12); bare e-mail
  addresses use the `mailto` symbol
- Built-in defaults: `http` and `https` → `🌐`, `mailto` → `✉`, `tel` → `☎`
- A recognised scheme without a table entry (for example `ftp://…` unless
  configured) and an entry with the empty string get no symbol and no
  trailing space
- Icon uses the external link style
- Icon is not part of the link text (not copied when following link)
- Applies to both bare external links and Markdown-style external links
- Links whose target host is a recognized video website use
  `visual.video_embed_symbol` instead of the scheme symbol (§4.4.2b)
- `{{video URL}}` macros always use `visual.video_embed_symbol` (§4.4.2a)

**Examples (default configuration plus `onenote = "📓"`):**
```
Stored text:     "Mail max@example.com or mailto:team@example.com"
Rendered as:     "Mail ✉ max@example.com or ✉ mailto:team@example.com"

Stored text:     "Hotline tel:+49301234567"
Rendered as:     "Hotline ☎ tel:+49301234567"

Stored text:     "Notes [Meeting](onenote:https://d.docs.live.net/x/Notes.one#Meeting&end)"
Rendered as:     "Notes 📓 Meeting"

Stored text:     "Mirror ftp://ftp.example.com/file.txt"
Rendered as:     "Mirror ftp://ftp.example.com/file.txt" (styled, no symbol)

Stored text:     "Note: see agenda"
Rendered as:     "Note: see agenda" (no link)
```

#### 4.4.2a Video Macros

**Goal:** Preserve `{{video URL}}` storage while making
non-focused display mode clearer in Sinota.

**Syntax:**
- `{{video https://example.com/...}}`
- `{{video http://example.com/...}}`

**Rendering behavior:**
- Focused block: render the raw stored text unchanged
- Non-focused block: hide `{{video ` and `}}`, keep the URL visible, and insert
  `visual.video_embed_symbol` plus one trailing space directly before the URL
  when the symbol is non-empty
- The URL uses `visual.links.external` styling
- The inserted video symbol is visual-only and does not change stored text
- Scheme symbols from §4.4.2 are not added to video macros
- When `visual.video_embed_symbol` is the empty string, no prefix or trailing
  space is inserted

**Link behavior:**
- `FollowLink`, `OpenFirstLink`, and indexed link opening treat the macro URL as
  an external link target

#### 4.4.2b Known Video-Host HTTP Links

**Goal:** Reuse Sinota's video-prefix affordance for ordinary HTTP links whose
target is a well-known video website.

**Recognized hosts (initial set):**
- `youtube.com`
- `www.youtube.com`
- `m.youtube.com`
- `youtu.be`
- `vimeo.com`
- `www.vimeo.com`

**Rendering behavior:**
- Applies to both bare HTTP links and Markdown-style HTTP links in non-focused
  blocks
- If the link target host matches the recognized set, Sinota inserts
  `visual.video_embed_symbol` plus one trailing space directly before the
  visible link text when the symbol is non-empty
- If `visual.video_embed_symbol` is the empty string, no prefix or trailing
  space is inserted
- Recognized video-host links do not receive the `http`/`https` scheme symbol
- Focused blocks keep the raw stored text unchanged

**Examples:**
```
Stored text:     "Watch https://youtu.be/demo later"
Rendered as:     "Watch ▶ https://youtu.be/demo later"

Stored text:     "Docs [Clip](https://www.youtube.com/watch?v=demo)"
Rendered as:     "Docs ▶ Clip"
```

**Example:**
```
Stored text:     "Watch {{video https://example.com/demo}} now"
Rendered as:     "Watch ▶ https://example.com/demo now"
```

**Examples:**
```
Stored text:     "See https://rust-lang.org. for details"
Rendered as:     "See https://rust-lang.org. for details"
                      ^^^^^^^^^^^^^^^^^^^^^ (blue, underlined - without trailing period)

Stored text:     "Visit (https://example.com) now"
Rendered as:     "Visit (https://example.com) now"
                       ^^^^^^^^^^^^^^^^^^^^ (blue, underlined - without closing paren)
```

**Implementation notes:**
- URL detection integrated into `parse_inline_markup()` in `src/core/format.rs`
- External links checked first (before other markup) to give them priority
- See the rationale for using the `linkify` crate above
- Performance impact negligible due to parse caching per `(block_id, revision)`

#### 4.4.3 Markdown Link Syntax

**Goal:** Support Markdown-style link syntax for all link types (external links, page links, block references).

**Syntax:**
- `[Display Text](URI)` — external link with custom display text
- `[Display Text](<URI>)` — external link whose target is enclosed in angle
  brackets (CommonMark link destination); the URI may contain spaces
- `[Alias]([[Page Name]])` — Page link with alias
- `[Alias](((block-id)))` — Block reference with alias

**Rendering behavior:**

**Non-focused blocks (display mode):**
- Display only the text within `[...]` (the display text/alias)
- Hide the URL/target within `(...)`
- Hide all markers: `[`, `]`, `(`, `)`
- Apply link styling to the display text (same as corresponding link type)
- For block references: Display the alias (not the resolved block text)
- **Empty-label fallback:** if display text is empty (`[](target)`), render the
  target text instead of an empty result.
- Future marker-visibility settings for plain `[[...]]` / `((...))` do not alter
  alias rendering: `[Alias]([[Page]])` and `[Alias](((block-id)))` continue to
  show only `Alias` in non-focused blocks.

**Focused block (edit mode):**
- Display full syntax: `[Display Text](URL)`
- All parts visible and editable
- Apply link styling to the entire link span (from `[` to final `)`)

**Link type detection:**
- External links: the whole target is an external URI, that is either
  `<scheme>://…` with any scheme matching `[A-Za-z][A-Za-z0-9+.-]*`, or
  `<scheme>:…` with at least one further character, where `<scheme>` is
  `mailto`, `tel` or a configured scheme (§4.4.2). No trailing-punctuation
  trimming applies inside `(...)`.
- For an angle-bracket target `(<…>)`, the target is the text between `<` and
  `>`; it is an external link only when that text is an external URI as
  above. Page links and block references in angle brackets are not links.
- Page links: Target is `[[Page Name]]` (nested brackets)
- Block references: Target is `((block-id))` (nested parentheses)

**Parsing rules:**
- Opening marker: `[` followed by any text (display text)
- Closing display text: the `]` that closes the opening `[`, counting nested
  brackets in the display text. The target opens only after that `]`, so a
  link written inside the display text (`[see [a](x) here](https://b.com)`)
  stays part of the display text and does not end it early.
- Opening target: `(` immediately after `]` (no whitespace)
- Closing target: `)` (may contain nested parentheses for block refs, nested brackets for page links)
- Nested brackets/parentheses: Supported in display text and target
- Escaping: Only if trivial (e.g., `\]`, `\)`) and no performance impact
- Angle-bracket target: when `(` is immediately followed by `<`, the target
  extends to the first following `>`, which MUST be immediately followed by
  the closing `)`. Between `<` and `>`, spaces, tabs and unbalanced `(` or `)`
  are allowed; `<` and line breaks are not. Backslashes are ordinary
  characters (no escaping inside the angle brackets). If these conditions are
  not met, the text is not an angle-bracket Markdown link; bare external links
  inside it are still detected (§4.4.2).
- Wherever the target is used (link opening, Link-Target Box, empty-label
  fallback), the angle brackets are not part of it.

**Examples:**

Non-focused block:
```
Stored text:     "Check [the docs](https://example.com/guide) for help"
Rendered as:     "Check the docs for help"
                       ^^^^^^^^ (blue, underlined)

Stored text:     "See [my notes]([[Project Notes]]) for context"
Rendered as:     "See my notes for context"
                     ^^^^^^^^ (blue, no underline)

Stored text:     "Reference [important]((550e8400-e29b-41d4-a716-446655440000)) here"
Rendered as:     "Reference important here"
                          ^^^^^^^^^ (magenta, italic)

Stored text:     "Text with [nested (parens)](https://example.com) works"
Rendered as:     "Text with nested (parens) works"
                          ^^^^^^^^^^^^^^^ (blue, underlined)

Stored text:     "Plugin [](https://example.com/plugin)"
Rendered as:     "Plugin https://example.com/plugin"
                         ^^^^^^^^^^^^^^^^^^^^^^^^^^ (blue, underlined)

Stored text:     "Guide [Docs](<http://host/A Guide (v2).html>) here"
Rendered as:     "Guide Docs here"
                        ^^^^ (blue, underlined)
Target:          http://host/A Guide (v2).html

Stored text:     "Plain [](<http://host/A Guide.html>)"
Rendered as:     "Plain http://host/A Guide.html"
                        ^^^^^^^^^^^^^^^^^^^^^^^^ (blue, underlined)
```

Focused block (cursor inside):
```
Stored text:     "Check [the docs](https://example.com/guide) for help"
Rendered as:     "• Check [the docs](https://example.com/guide) for help"
                        ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ (blue, underlined, full syntax visible)
```

**Interaction with bare links:**
```
Stored text:     "See [both https://a.com](https://b.com) links"
Rendered as:     "See both https://a.com links"
                     ^^^^^^^^^^^^^^^^^^^ (blue, underlined - display text contains bare link)
Target:          https://b.com (opened when following link)
```

**Implementation notes:**
- Markdown link parsing integrated into `parse_inline_markup()` in `src/core/format.rs`
- Parse order: Check for Markdown links before bare external links (to avoid conflicts)
- Nested bracket/parenthesis handling: Track depth counter during parsing
- Display mapping: Hide `[`, `](`, `)` markers and URL/target text in non-focused blocks
- Link navigation: Extract target from `(...)` portion for `FollowLink` command
- Performance: Cached per `(block_id, revision)` like all other formatting

#### 4.4.4 Markdown Inline Image Syntax

**Goal:** Support `![Alt](path)` in text-first editing while showing inline
images in non-focused mode with layout reservation when runtime support exists.

**Syntax:**
- `![Alt Text](relative/or/absolute/path.png)`

**Rendering behavior:**
- **Focused block (edit mode):** render raw syntax as text (no image overlay).
- **Non-focused block (display mode):**
  - hide image markers and target path
  - show alt text in the row text/mapping
  - if alt text wraps across visual rows, preserve the wrapped text and reserve
    exactly one image region after the final visual row containing that alt text
  - when alt text is empty (`![](path)`), show no label text
  - when alt text is empty, do not emit an additional blank content row above
    the reserved image area
  - bullet semantics remain block-consistent: first visible row of the block
    still uses first-line bullet prefix
  - create reserved image placeholder rows in layout at the image's
    natural cell-equivalent size when it fits, capped by the available
    content width and by
    `floor(viewport_height × visual.inline_images.max_viewport_height_fraction)`
    (see `spec/40-rendering-pipeline.md` § 4.9 for the full policy)
  - reserve exactly as many rows as the placeholder needs, so following
    text starts directly under the rendered image
  - render image content into that reserved area when runtime image rendering
    is supported and enabled (via `ratatui-image` backend integration)
  - continue rendering following text after the reserved rows (text displacement)

**Fallback behavior:**
- If terminal image rendering is not supported, unavailable, or fails for a
  given path, only alt text remains visible and no reserved image rows are
  emitted.
- Image rendering failures must not panic and must not break row mapping.

**Path behavior:**
- Target path is persisted verbatim in Markdown.
- Relative paths resolve using Markdown-local context candidates at runtime
  (workspace root, `pages/`, `journals/`).
- Non-local targets (for example `http://...`) are treated as text-only for
  image rendering.

**Scrolling behavior:**
- Reserved image rows are normal visual rows in the viewport model.
- Scrolling/cursor anchoring uses the same row list as text and therefore image
  regions move naturally with scroll offset changes.
- Image draw commands are derived from visible placeholder row geometry, not
  from absolute alt-text overlays.

### 4.5 Task Status Keywords (`TODO` / `DOING` / `DONE`)

**Goal:** Provide a lightweight task workflow directly in block text with a
deterministic status cycle and configurable visual differentiation.

**Syntax (stored text):**
- `TODO <task text>`
- `DOING <task text>`
- `DONE <task text>`

**Recognition rules:**
- Status keyword is recognized only when it starts at byte offset `0` of the
  block text.
- Only uppercase exact keywords are recognized: `TODO`, `DOING`, `DONE`.
- Keyword must be followed by a single space (` `).
- If no recognized keyword prefix exists, the block remains a normal non-task
  block.

**Render behavior (focused and non-focused):**
- Task status keywords remain visible in both focused and non-focused modes.
- Non-focused display mapping does **not** hide or rewrite task status keywords.
  Sole exception: the task cockpit's Task column shows the keyword in its own
  Status column and omits it from the task text (`spec/180-task-cockpit.md`
  §3.4); every other view keeps it.
- Styling is split by status into:
  - keyword style (`TODO` / `DOING` / `DONE`)
  - task-text color (text after the first separating space)
- Task-text color applies to the whole logical task text after the keyword,
  including wrapped visual rows.

**Command-cycle contract (normative for command/model specs):**
- `CycleTaskStatus` transitions a block through:
  - `no status -> TODO -> DOING -> DONE -> no status`
- Cycling replaces or removes only the leading status token and its separating
  space; task text content remains unchanged.

**Examples:**
```
Stored text:     "TODO Write release notes"
Rendered as:     "TODO Write release notes" (status keyword + task text styled per TODO config)

Stored text:     "DOING Refactor parser"
Rendered as:     "DOING Refactor parser" (status keyword + task text styled per DOING config)

Stored text:     "DONE Ship v1.0"
Rendered as:     "DONE Ship v1.0" (status keyword + task text styled per DONE config)
```

### 4.6 Tasks Overview / Task Cockpit Aggregation

The existing `TasksOverview` virtual view is extended by
`spec/180-task-cockpit.md` §§1–5. It includes recognised TODO and DOING
blocks from eligible pages, journals and mounts, excluding template subtrees
(`spec/179-block-templates.md` §5). DONE blocks are optional and appear
in a separate Completed group in both grouping modes.

The default grouping is Overdue, Today, Upcoming and No date; alternate
grouping is by source page and follows source document order. Date groups sort
by due, then effective priority, then stable source order. Aggregated rows
are not source trees and do not inherit source indentation.

All status, due and priority edits change original blocks, not virtual rows.
On rebuild, retain a selected task if present; otherwise select the task at
the same selectable-row ordinal, disregarding headers and spacers, falling
back to the last task. Clear selection if no task rows remain.

## 5. Parsing Model

### 5.1 Two-Phase Parsing

Parsing occurs in two phases:

**Phase 1: Block-Level Detection**
- Check if first logical line starts with heading prefix (`# `, `## `, `### `, `#### `)
- If heading detected, record level and content start offset
- Check if block starts with task status keyword (`TODO `, `DOING `, `DONE `)
- Check if block starts with a callout marker (§3.4B.1)
- Return `BlockFormat { heading: Option<HeadingInfo>, task_status: Option<TaskStatus>, callout: Option<CalloutInfo> }`
  (`CalloutInfo` carries the kind and the byte offset where the content starts)

**Phase 2: Inline Markup Scan**
- One-pass, left-to-right scan of block text
- Output is a list of styled spans over raw text ranges
- For heading blocks, inline parsing still applies across the whole block
- Heading text style is applied only to first-line heading content during rendering

### 5.2 Span Output Structure

```rust
enum SpanStyle {
    Plain,
    Italic,
    Bold,
    Code,
    Highlight,
    PageLink,
    BlockRef,
}

struct Span {
    start_byte: usize,
    end_byte: usize,
    style: SpanStyle,
}

enum TaskStatus {
    Todo,
    Doing,
    Done,
}

struct ParsedBlock {
    /// If this block is a heading, contains the heading info
    heading: Option<HeadingInfo>,
    /// If this block starts with a recognized task keyword
    task_status: Option<TaskStatus>,
    /// Inline spans within the block
    spans: Vec<Span>,
}

struct HeadingInfo {
    level: u8,           // 1-4
    content_start: usize, // byte offset where content begins (after "# ")
}
```

### 5.3 Performance Constraints
- Parsing complexity: O(n) per block
- Parsing MUST be cached per `(block_id, block_revision)`
- Parsing invalidated only when block text changes

---

## 6. Display Mapping (Non-Focused Blocks Only)

For **non-focused blocks**, markers are hidden during rendering. A mapping layer
translates between raw byte offsets and display positions.

**Note:** The focused block (where the cursor is) renders raw text directly and
does NOT use display mapping. This simplifies editing and avoids confusion.

### 6.1 When to Apply Display Mapping

| Block State | Markers | Rendering | Mapping |
|-------------|---------|-----------|---------|
| **Focused** (cursor inside) | Visible | Raw text + styles on markers | None (1:1) |
| **Non-focused** | Hidden | Display text + styles on content | DisplayMapping |

### 6.2 DisplayMapping Structure

```rust
/// Mapping between raw text byte offsets and display positions.
/// Only used for non-focused blocks where markers are hidden.
struct DisplayMapping {
    /// The display text with all markers removed
    display_text: String,

    /// For each display byte position, the corresponding raw byte offset
    /// Length equals display_text.len() + 1 (includes end position)
    display_to_raw: Vec<usize>,

    /// For each raw byte position, the corresponding display byte offset
    /// Length equals raw_text.len() + 1 (includes end position)
    raw_to_display: Vec<usize>,

    /// Styled spans over the DISPLAY text (not raw text)
    /// Byte offsets are in display coordinates
    display_spans: Vec<DisplaySpan>,
}

struct DisplaySpan {
    start: usize,  // display byte offset
    end: usize,    // display byte offset (exclusive)
    style: SpanStyle,
}
```

### 6.3 Mapping Algorithm

The mapping is built during a single pass over the raw text:

```
function build_display_mapping(raw_text, parsed_block):
    display_text = ""
    display_to_raw = []
    raw_to_display = []
    display_spans = []

    raw_pos = 0
    display_pos = 0

    # Handle heading prefix
    if parsed_block.heading:
        prefix_len = parsed_block.heading.content_start
        # Skip heading prefix in display
        for i in 0..prefix_len:
            raw_to_display.push(0)  # All prefix bytes map to display pos 0
        raw_pos = prefix_len

    # Process spans and text
    for each byte in raw_text[raw_pos..]:
        if byte is inside a marker range:
            raw_to_display.push(display_pos)  # Map to current display pos
            raw_pos += 1
            # Don't advance display_pos, don't add to display_text
        else:
            raw_to_display.push(display_pos)
            display_to_raw.push(raw_pos)
            display_text.push(byte)
            raw_pos += 1
            display_pos += 1

    # Add end positions
    raw_to_display.push(display_pos)
    display_to_raw.push(raw_pos)

    # Convert raw spans to display spans
    for span in parsed_block.spans:
        display_start = raw_to_display[content_start(span)]
        display_end = raw_to_display[content_end(span)]
        if display_start < display_end:
            display_spans.push(DisplaySpan { display_start, display_end, span.style })

    return DisplayMapping { display_text, display_to_raw, raw_to_display, display_spans }
```

### 6.4 Marker Ranges

For each span type, the marker bytes to hide:

| Span Type | Opening Marker | Closing Marker | Content Range |
|-----------|----------------|----------------|---------------|
| Bold | `**` (2 bytes) | `**` (2 bytes) | start+2 .. end-2 |
| Italic | `*` (1 byte) | `*` (1 byte) | start+1 .. end-1 |
| Code | `` ` `` (1 byte) | `` ` `` (1 byte) | start+1 .. end-1 |
| Highlight | `#` (1 byte) | `#` (1 byte) | start+1 .. end-1 |
| PageLink | `[[` (2 bytes) | `]]` (2 bytes) | start+2 .. end-2 |
| BlockRef | `((` (2 bytes) | `))` (2 bytes) | start+2 .. end-2 |
| Heading | `# ` to `#### ` | (none) | content_start .. end |

### 6.5 Example Mapping (Non-Focused Block)

```
Raw text:     "Hello **world** there"
              0123456789...

Spans:        [Span { start: 6, end: 15, style: Bold }]

Processing (for non-focused block):
- Bytes 0-5: "Hello " → display "Hello " (1:1 mapping)
- Bytes 6-7: "**" → hidden (marker)
- Bytes 8-12: "world" → display "world" (content, styled Bold)
- Bytes 13-14: "**" → hidden (marker)
- Bytes 15-20: " there" → display " there" (1:1 mapping)

Result:
  display_text = "Hello world there"

  raw_to_display = [0,1,2,3,4,5,6,6,6,7,8,9,10,11,11,11,12,13,14,15,16,17]
                    H e l l o   * * w o r  l  d  *  *     t  h  e  r  e

  display_to_raw = [0,1,2,3,4,5,8,9,10,11,12,15,16,17,18,19,20,21]
                    H e l l o   w o r  l  d     t  h  e  r  e

  display_spans = [DisplaySpan { start: 6, end: 11, style: Bold }]
                   "world" in display coordinates
```

**Note:** If this block were focused, it would render as:
```
display_text = "Hello **world** there"  (raw text, 1:1)
display_spans = [DisplaySpan { start: 6, end: 15, style: Bold }]
                 "**world**" including markers, styled as Bold
```

### 6.6 Caching

Display mappings SHOULD be cached alongside parsed spans:

```rust
struct CachedBlock {
    parsed: ParsedBlock,
    /// Display mapping for non-focused rendering (markers hidden)
    mapping: DisplayMapping,
}
```

Cache key: `(block_id, revision, wrap_width)` — wrap_width included because
display text is used for wrapping calculations.

**Note:** The focused block does not use the cached mapping; it renders raw text directly.

---

## 7. Rendering Rules

### 7.1 Focused vs. Non-Focused Block Rendering

**Definition:** A block is **focused** when `cursor.block_id == block.id`.
At any time, exactly one block is focused (the block containing the cursor).

The rendering mode depends on whether the block is focused:

| Aspect | Focused Block | Non-Focused Block |
|--------|---------------|-------------------|
| Markers | **Visible** | **Hidden** |
| Text shown | Raw text | Display text |
| Styles applied to | Entire span (incl. markers) | Content only |
| Cursor mapping | 1:1 (no translation) | Via DisplayMapping |
| Wrapping based on | Raw text width | Display text width |

**Rationale:** Showing markers in the focused block allows intuitive editing.
The user sees exactly what they're typing and can easily modify formatting.

**Focus Change Behavior:** When the cursor moves to a different block:
1. The previously focused block becomes non-focused (markers hidden, display text)
2. The newly focused block becomes focused (markers visible, raw text)
3. Both blocks may need re-wrapping due to width changes (raw vs. display)
4. This may cause minor layout shifts, which is acceptable

### 7.2 Style Definitions (ratatui)

```rust
// Headings (block-level)
Heading(1) => Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)
Heading(2) => Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)
Heading(3) => Style::default().add_modifier(Modifier::BOLD | Modifier::DIM)
Heading(4) => Style::default().add_modifier(Modifier::UNDERLINED)

// Inline emphasis
Bold       => Style::default().add_modifier(Modifier::BOLD)
Italic     => Style::default().add_modifier(Modifier::ITALIC)

// Inline code and highlight
Code       => Style::default().bg(Color::DarkGray)
Highlight  => Style::default().bg(Color::Yellow).fg(Color::Black)

// Links
PageLink   => style_from(config.visual.links.page)
BlockRef   => style_from(config.visual.links.block_ref)
ExternalLink => style_from(config.visual.links.external)
```

### 7.3 Focused Block Rendering (Edit Mode)

When the cursor is inside a block, render with markers **visible**:

```
Raw text: "This is **bold** text"

Focused block output:
  "• This is **bold** text"
              ^^^^^^^^ styled as Bold (including markers)
```

For headings in focused mode:
```
Raw text: "## Important Section"

Focused block output:
  "• ## Important Section"
        ^^^^^^^^^^^^^^^^^ styled as Heading(2) (first logical line content only)
```

**Cursor positioning:** Direct 1:1 mapping. Cursor at raw offset N appears
at screen position N (plus indent/bullet offset).

### 7.4 Non-Focused Block Rendering (View Mode)

When the cursor is NOT inside a block, render with markers **hidden**:

```
Raw text: "This is **bold** text"

Non-focused block output:
  "• This is bold text"
              ^^^^ styled as Bold (markers hidden)
```

For headings in non-focused mode:
```
Raw text: "## Important Section"

Non-focused block output:
  "• Important Section"
     ^^^^^^^^^^^^^^^^^^ styled as Heading(2) (prefix hidden)
```

### 7.5 Width Calculation

Width calculation depends on block focus:

- **Focused block:** Wrapping uses raw text width (markers visible)
- **Non-focused block:** Wrapping uses display text width (markers hidden)

This ensures visual line breaks match what the user sees in each mode.

### 7.6 Style Composition

Styles do NOT nest recursively. Composition rules:
- Heading style applies only to first logical line content (after prefix)
- Inline styles can still apply on the heading line (e.g., links)
- Additional logical lines use normal non-heading styling rules

---

## 8. Interaction with Editing

### 8.1 Editing Inside Formatted Text
- Editing inside formatted regions does NOT preserve formatting invariants
- Breaking a marker (e.g., deleting `*`) invalidates formatting gracefully
- Deleting heading prefix converts block to plain text on next render

### 8.2 Split & Merge
- SplitBlock copies raw text only
- Formatting is re-evaluated independently per resulting block
- Splitting a heading in the middle creates one heading and one plain block

### 8.3 Creating Headings
- User types `# ` at start of the first logical line to create a heading
- The heading style applies immediately on next render
- No special command needed — formatting is derived from text content

---

## 9. Acceptance Tests

### F1 – Non-Focused Block Hides Markers
Given:
- Block text: `**bold**`
- Block is **not focused** (cursor elsewhere)
When:
- Render
Then:
- Displayed as `• bold` with Bold style
- Asterisks not visible

### F2 – Focused Block Shows Markers
Given:
- Block text: `**bold**`
- Block is **focused** (cursor inside this block)
When:
- Render
Then:
- Displayed as `• **bold**` with Bold style on entire span
- Asterisks visible

### F3 – Focused Block Cursor 1:1 Mapping
Given:
- Block text: `*italic*`
- Block is **focused**
- Cursor at raw offset 0
When:
- MoveRight 8 times
Then:
- Cursor advances through all 8 raw bytes
- Screen cursor moves from position 0 to position 8 (1:1)

### F4 – Broken Markup Renders Verbatim
Given:
- Text: `**bold`
When:
- Render (focused or non-focused)
Then:
- Text rendered as "**bold" without formatting (markers visible)

### F5 – Parsing and Mapping Cached
Given:
- Non-focused block rendered repeatedly without text change
When:
- Render multiple frames
Then:
- Parsing and display mapping performed once only

### F6 – Heading Non-Focused Hides Prefix
Given:
- Block text: `## My Heading`
- Block is **not focused**
When:
- Render
Then:
- Displayed as `• My Heading` with Bold + Yellow style
- Heading text style applies to heading content only
- Hash characters and space are not visible

### F7 – Heading Focused Shows Prefix
Given:
- Block text: `## My Heading`
- Block is **focused**
When:
- Render
Then:
- Displayed as `• ## My Heading`
- Heading text style applies to heading content only
- Hash characters visible for editing

### F8 – Heading Requires Space After Hash
Given:
- Block text: `##NoSpace`
When:
- Render
Then:
- Displayed as `• ##NoSpace` with plain style (no heading detected)

### F9 – Highlight Non-Focused Hides Markers
Given:
- Block text: `This is #highlighted# text`
- Block is **not focused**
When:
- Render
Then:
- Displayed as `• This is highlighted text`
- "highlighted" rendered with yellow background
- Hash markers not visible

### F10 – Link Non-Focused Hides Markers
Given:
- Block text: `See [[My Page]] now`
- Block is **not focused**
When:
- Render
Then:
- Displayed as `• See My Page now`
- "My Page" rendered as blue link (no underline)
- Brackets not visible

### F10a – Block Reference Shows Text (Non-Focused)
Given:
- Block A text: `See ((block-b-id)) for details`
- Block B (id: block-b-id) text: `This is the referenced content`
- Block A is **not focused**
When:
- Render Block A
Then:
- Displayed as `• See This is the referenced content for details`
- "This is the referenced content" rendered as magenta italic link
- Parentheses not visible
- Block B's text is resolved and displayed

### F10b – Block Reference Shows ID (Focused)
Given:
- Block A text: `See ((block-b-id)) for details`
- Block A is **focused** (cursor inside)
When:
- Render Block A
Then:
- Displayed as `• See ((block-b-id)) for details`
- "block-b-id" rendered as magenta italic
- Parentheses visible (edit mode)
- Block ID shown, not resolved text

### F10c – Block Reference Not Found
Given:
- Block text: `See ((invalid-id)) for details`
- Block with id "invalid-id" does not exist
- Block is **not focused**
When:
- Render
Then:
- Displayed as `• See [Block not found] for details`
- "[Block not found]" rendered as magenta italic
- Parentheses not visible

### F11 – Heading Line Supports Inline Page Links
Given:
- Block text: `## Heading to [[Topic]]`
- Block is **not focused**
When:
- Render
Then:
- Displayed as `• Heading to Topic`
- Heading style is applied to heading text
- `Topic` is rendered as page-link text (blue, no underline)
- Link markers are hidden in non-focused mode

### F12 – Heading Block Only Styles First Logical Line
Given:
- Block text:
  - First logical line: `## Heading to [[Topic]]`
  - Second logical line: `#Meeting`
- Block is **not focused**
When:
- Render
Then:
- The first logical line is rendered with heading style (H2)
- The second logical line is rendered as normal text (no heading style)
- Block-level spacing/separators still follow H2 configuration

### F13 – Display Mapping Only for Non-Focused
Given:
- Block text: `**Hello** world`
When:
- Block becomes non-focused
Then:
- DisplayMapping computed with:
  - `raw_to_display[0]` = 0 (first `*`)
  - `raw_to_display[2]` = 0 (`H`)
  - `display_to_raw[0]` = 2 (`H`)
When:
- Block becomes focused
Then:
- DisplayMapping NOT used (1:1 rendering)

### F14 – Width Calculation Differs by Focus
Given:
- Block text: `**bold**` (8 raw bytes)
- Wrap width: 6
When:
- Block is **focused**
Then:
- May wrap (8 > 6 raw bytes)
When:
- Block is **not focused**
Then:
- No wrap (4 display bytes < 6)

### F15 – Focus Change Toggles Marker Visibility
Given:
- Block A text: `**bold**`
- Block B text: `plain text`
- Cursor initially in Block A (Block A focused)
When:
- Cursor moves to Block B (e.g., via MoveDown)
Then:
- Block A becomes non-focused: displayed as `• bold` (markers hidden)
- Block B becomes focused: displayed as `• plain text` (no change, no markers)
- Both blocks may re-wrap if width changes significantly

### F16 – Task Keywords Stay Visible Across Focus Modes
Given:
- Block text: `TODO Write release notes`
When:
- Block is focused
Then:
- Rendered text includes visible `TODO` keyword
When:
- Block becomes non-focused
Then:
- Rendered text still includes visible `TODO` keyword
- Task keyword and task text styling follow task-status config

### F17 – Non-Task Prefix Is Not Rewritten as Task Status
Given:
- Block text: `todo Write release notes` (lowercase)
When:
- Block is rendered in focused or non-focused mode
Then:
- Block is treated as plain text (no task-status styling contract applied)

### F18 - Tag and Page Link Coexist Without Ambiguity
Given:
- Block text: `#Meeting [[Meeting]]`
When:
- Block is parsed for inline markup and links
Then:
- `#Meeting` is parsed as a tag token
- `[[Meeting]]` is parsed as a page link token
- The two tokens remain independent (no implicit conversion/merging)

### F19 - Tag Matching Is Case-Insensitive for Lookup
Given:
- Block A contains `#Meeting`
- Block B contains `#meeting`
When:
- Tag target `tag:meeting` is queried
Then:
- Both blocks are included in the result set
- Original casing in stored text remains unchanged

### F20 - Tags Do Not Parse Inside Code or Link Targets
Given:
- Block text: `` `#Meeting` [notes](https://example.com/#anchor) [[Project #1]] ``
When:
- Inline parsing runs
Then:
- `#Meeting` inside inline code is not parsed as tag
- URL fragment `#anchor` inside markdown link target is not parsed as tag
- `#1` inside page-link content is treated as page-link text, not a tag token

---

## 9.1 Tag Markup

Tag markup introduces lightweight block classification independent of page hierarchy.

### 9.1.1 Syntax

- Tag token: `#tag`
- No closing marker is used.
- Tags are inline tokens and may appear multiple times per block.

### 9.1.2 Token Rules (MVP)

- A tag starts with `#` and continues until the next boundary character.
- A tag start is valid only at block start or immediately after whitespace.
- Boundary characters: whitespace, line break, and punctuation that closes/terminates
  markup context (e.g. `, . ; : ! ? ) ] }`).
- Allowed tag body characters (MVP):
  - Unicode letters and digits
  - `_` and `-`
- Empty tags (`#` only) are ignored.

### 9.1.3 Parsing Precedence and Exclusions

- Heading parsing (`# ` at block line start) has precedence over tag parsing for that
  marker position.
- Highlight syntax has precedence over tags only when both `#` markers meet
  §4.3, including its same-logical-line and boundary requirements. Multiple
  separate tags on a line are not paired as a highlight merely because another
  tag starts later on that line.
- Tag parsing is disabled inside:
  - inline code spans
  - markdown link/image targets
  - page links `[[...]]` and block refs `((...))` contents
- In Markdown link labels, tag recognition follows the effective external-link
  schemes from `[links.schemes]` (§4.4.2). If the label is rendered as part of
  one external link rather than as a tag, its `#tag` text does not classify the
  block. This applies equally to rendering, the tag index, query blocks and
  autocomplete suggestions. For example, with `onenote` configured,
  `[Meeting #weekly](onenote:x)` does not create a `weekly` tag; a separate
  `#weekly` outside the link still does.

### 9.1.4 Semantics and Rendering

- Tags classify blocks for cross-page retrieval and filtering.
- Tag lookup is case-insensitive (canonical form: lowercase).
- Stored text is unchanged (original casing preserved).
- Rendering applies tag styling to the full token (including `#`) in both focus modes.
- Tag rendering uses `visual.tags`.
- Default tag style is light-blue foreground plus bold.

### 9.1.5 Tag vs Page Link Collision Policy

- `#Meeting` and `[[Meeting]]` represent distinct relations:
  - `#Meeting`: classification tag
  - `[[Meeting]]`: navigation link to page target
- They can coexist in the same block without ambiguity.
- No implicit conversion between tag and page link targets is performed.

### 9.1.6 Query Target Form (MVP)

- Tag result views are addressed via `tag:<canonical-tag>` (e.g. `tag:meeting`).
- This keeps tag targets unambiguous from normal page targets.

---

## 10. Explicitly Unsupported Markup

- Heading levels beyond 4 (`#####` etc.)
- Lists inside block text (`-`, `*` or `1.` lines); numbered lists of blocks
  are specified in `spec/194-numbered-lists.md`
- HTML
- Nested formatting (`***bold italic***`)
- Strikethrough (`~~text~~`)
- Inline code blocks with language specification (` ```rust code``` ` - only fenced blocks supported)

---

## 11. Open Questions (Deferred)

- Link navigation commands
- Heading-based outline navigation

---

## 12. Configurable Link-Target Marker Visibility

Page-link and block-reference target markers are configurable in non-focused
blocks only.

Scope limits:
- Only the target markers of plain `[[Page]]` and `((block-id))` syntax are in scope.
- Bold, italic, code, highlight, heading, and other markers remain governed by
  the normal focus-dependent behavior and are not individually configurable.
- Focused blocks continue to show raw text with all markers visible.

The configuration shape is intentionally narrow and lives under
`[visual.links.markers]`:

```rust
/// Configuration for non-focused link-target marker visibility
struct LinkTargetMarkerVisibility {
    page_link: bool,   // [[ ]]
    block_ref: bool,   // (( ))
}

impl Default for LinkTargetMarkerVisibility {
    fn default() -> Self {
        // Default: keep current behavior (markers hidden)
        Self {
            page_link: false,
            block_ref: false,
        }
    }
}
```

TOML example:

```toml
[visual.links.markers]
page_link = false
block_ref = false
```

Behavior:
- `page_link = false` keeps the current non-focused rendering of `[[Page]]` as `Page`
- `page_link = true` renders the visible page-link target as `[[Page]]`
- `block_ref = false` keeps the current non-focused rendering behavior for
  `((block-id))` without visible `(( ))` markers
- `block_ref = true` renders non-focused block-reference output with visible
  `(( ))` markers around the visible block-reference content
- `[Alias]([[Page]])` and `[Alias](((block-id)))` continue to display only the
  alias text in non-focused blocks regardless of `page_link` / `block_ref`
- The outer Markdown-link delimiters `[`, `]`, `(`, `)` remain non-configurable
  and stay hidden in non-focused blocks
- Display mapping will take this config into account for those two direct
  link-target types only
- The same cursor-mapping infrastructure continues to handle focused vs.
  non-focused display

---

## End of Spec
