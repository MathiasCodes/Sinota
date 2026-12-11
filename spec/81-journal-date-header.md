# Journal Date Header Styling

## Depends on
  - 16-configuration-structure.md (Configuration structure)
  - 40-rendering-pipeline.md (Rendering pipeline, date headers)
  - 80-journal-model.md (Journal model, stream view)

---

## 1. Goals & Non-Goals

### Goals
- Make date headers in Journal Stream visually configurable
- Support multiple styling options (separators, colors, alignment, format)
- Describe the production default independently of the minimal plain-text
  configuration used by tests
- Ensure terminal compatibility (graceful degradation)
- No performance impact on existing <16ms keystroke budget

### Non-Goals
- Custom fonts or true typography
- Image-based headers
- Dynamic date header content (e.g., weather, events)
- Per-day custom styling
- Animation or transitions

---

## 3. Configuration Structure

### 3.1 DateHeaderConfig Structure
Date header configuration is part of `VisualConfig` and is loaded from TOML.

```rust
pub struct DateHeaderConfig {
    /// Spacing around date header (empty lines)
    pub spacing: DateHeaderSpacing,

    /// Enable separator line above date header
    pub separator_above: bool,

    /// Enable separator line below date header
    pub separator_below: bool,

    /// Character used for separator lines
    pub separator_char: char,

    /// Optional foreground color for separator lines
    pub separator_color: Option<DateHeaderColor>,

    /// ASCII art style (`None` = plain text)
    pub ascii_art_style: AsciiArtStyle,

    /// Foreground color for date text
    pub foreground_color: DateHeaderColor,

    /// Optional background color for date text
    pub background_color: Option<DateHeaderColor>,

    /// Horizontal alignment
    pub alignment: DateHeaderAlignment,

    /// Padding (spaces) on left and right
    pub padding: usize,

    /// Date format template
    pub date_format: String,
}
```

### 3.2 Supporting Enums

```rust
pub enum AsciiArtStyle {
    None,      // No ASCII art, render plain text
    Standard,  // FIGlet "standard" font (large, classic)
    Small,     // FIGlet "small" font (compact)
    Banner,    // FIGlet "banner" font (block letters)
}

pub enum DateHeaderColor {
    /// Terminal default color
    Default,
    /// Named color (Black, Red, Green, Yellow, Blue, Magenta, Cyan, White, Gray, DarkGray, Light*)
    Named(Color),
    /// RGB color (r, g, b) - may not work in all terminals
    Rgb(u8, u8, u8),
}

pub enum DateHeaderAlignment {
    Left,
    Center,
    Right,
}
```

Config values accept `Default` (case-insensitive), named colors, or an RGB array.

### 3.3 Default Values
```rust
impl Default for DateHeaderConfig {
    fn default() -> Self {
        Self {
            spacing: DateHeaderSpacing { above: 2, below: 0 },
            separator_above: true,
            separator_below: false,
            separator_char: '─',
            separator_color: None,
            ascii_art_style: AsciiArtStyle::Standard,
            foreground_color: DateHeaderColor::Default,
            background_color: None,
            alignment: DateHeaderAlignment::Left,
            padding: 0,
            date_format: "{YYYY}-{MM}-{DD}".to_string(),
        }
    }
}
```

---

## 4. Date Format Templates

### 4.1 Supported Placeholders
- `{YYYY}` — 4-digit year (e.g., "2025")
- `{MM}` — 2-digit month (e.g., "01", "12")
- `{DD}` — 2-digit day (e.g., "01", "31")
- `{MMM}` — 3-letter month name (e.g., "Jan", "Feb", "Dec")
- `{WEEKDAY}` — Full weekday name (e.g., "Monday", "Tuesday")
- `{WEEKDAY_SHORT}` — Short weekday name (e.g., "Mon", "Tue")

### 4.2 Format Examples
- Configured plain-text example (not the default rendering):
  `date_format = "── {YYYY}-{MM}-{DD} ──"` produces the plain text
  `"── 2025-12-21 ──"` when `ascii_art_style = None`.
- Default: `date_format = "{YYYY}-{MM}-{DD}"` rendered in Standard
  FIGlet style, left-aligned, with two spacing rows above and a top separator.
- Verbose: `"{WEEKDAY}, {MMM} {DD}, {YYYY}"` → `"Sunday, Dec 21, 2025"`
- Compact: `"{YYYY}/{MM}/{DD}"` → `"2025/12/21"`
- Custom: `"═══ {WEEKDAY_SHORT} {DD}.{MM}.{YYYY} ═══"` → `"═══ Sun 21.12.2025 ═══"`

### 4.3 Parsing Rules
- Placeholders are case-sensitive
- Unknown placeholders are left as-is (not replaced)
- Empty format string defaults to `"{YYYY}-{MM}-{DD}"`

---

## 5. Rendering Behavior

### 5.1 Separator Lines
When `separator_above` or `separator_below` is enabled:
- Render a full-width line using `separator_char`
- Journal Stream renders separator lines dimmed in the terminal-default colour
  when `separator_color` is omitted; an explicit separator colour overrides
  the dimmed default style
- Line appears on separate visual row (not part of date text row)
- Separator rows are non-focusable (cursor skips)

Configured plain-text example with `ascii_art_style = None`, no spacing,
`date_format = "── {YYYY}-{MM}-{DD} ──"`, and both separators enabled:
```
────────────────────────────────────────
── 2025-12-21 ──
────────────────────────────────────────
```

### 5.2 ASCII Art Text Rendering
When `ascii_art_style` is not `None`, render the date text itself as ASCII art using FIGlet fonts.

**Standard style** (FIGlet "standard" font):
```
 ____   ___ ____  ____       _ ____        ____   __
|___ \ / _ \___ \| ___|     / |___ \      |___ \ / /_
  __) | | | |__) |___ \ ____| | __) |_____ __) | '_ \
 / __/| |_| / __/ ___) |____| |/ __/|_____/ __/| (_) |
|_____|\___/_____|____/     |_|_____|    |_____|\___/
```

**Small style** (FIGlet "small" font):
```
 ___ ___ ___ ___     _ ___     ___ ___
|_  | . |_  |_ -|___| |_  |___|_  | . |
|___|___|___|___|   |_|___|   |___|___|
```

**Banner style** (FIGlet "banner" font):
```
#####   ###   #####  #####        ##  #####        #####   #####
#    # #   # #     # #     #      ##  #     #      #     # #     #
#    # #   # #     # #            ##        #      #       #     #
#####  #   # #     #  #####  #### ##   #####  #### #####  ######
#    # #   # #     #       #           #     #           # #     #
#    # #   # #     # #     #      ##   #     #      #     # #     #
#####   ###   #####   #####       ##   #####        #####   #####
```

**Rendering rules:**
- Use `figlet-rs` library to generate ASCII art text
- Font selection based on `ascii_art_style` enum value
- Each line of ASCII art output becomes a separate `StreamVisualRow`
- All ASCII art rows are non-focusable (cursor skips)
- Multi-line output depends on the font and formatted text; Standard produces
  six ASCII art rows for `2025-12-21`.

### 5.3 Alignment
- **Left**: Date text/ASCII art starts at left edge (plus padding)
- **Center**: Date text/ASCII art centered in viewport width
- **Right**: Date text/ASCII art ends at right edge (minus padding)

Alignment applies to:
- Date text row (when `ascii_art_style = None`)
- All ASCII art rows (when `ascii_art_style != None`)
- Does NOT apply to separator lines (always full-width)

### 5.4 Padding
Padding adds spaces on left and right of date text:
- `padding: 0` → no extra spaces
- `padding: 2` → `"  2025-12-21  "`
- Padding is applied BEFORE alignment calculation
- When ASCII art enabled: padding applies to the formatted text before FIGlet rendering

### 5.5 Color Application
Colors are applied using ratatui's `Style`:
- `foreground_color` sets text color
- `background_color` (if Some) sets background color
- Colors apply to:
  - Date text row (when ASCII art disabled)
  - All ASCII art rows (when ASCII art enabled)
  - NOT to separator lines (separators use default color)
- Terminal compatibility:
  - Named colors: widely supported
  - RGB colors: may fall back to nearest named color in some terminals
  - Default: uses terminal's default foreground/background

---

## 6. Implementation Requirements

### 6.1 Configuration Integration
1. Add `date_header: DateHeaderConfig` field to `VisualConfig`
2. Update `VisualConfig::default()` to include default date header config
3. Pass config through rendering pipeline to `StreamViewportWidget`

### 6.2 Format Parsing
Create `DateHeaderFormatter` utility:
```rust
pub struct DateHeaderFormatter {
    template: String,
}

impl DateHeaderFormatter {
    pub fn new(template: String) -> Self;
    pub fn format(&self, date: NaiveDate) -> String;
}
```

### 6.3 Rendering Updates
Update `StreamBlock::format_date_header()`:
- Accept `&DateHeaderConfig` parameter
- Use `DateHeaderFormatter` for template expansion
- Return formatted string

Update `StreamVisualRow::date_header()`:
- Accept `&DateHeaderConfig` parameter
- Generate separator rows if configured
- Apply ASCII art text rendering if enabled (using `figlet-rs`)
- Store color/style information
- Return multiple rows for ASCII art (one per FIGlet output line)

Update `StreamViewportWidget::render()`:
- Apply alignment to date header rows
- Apply colors using ratatui `Style`
- Render separator rows as separate lines

### 6.4 ASCII Art Library Integration
Add `figlet-rs` dependency:
```toml
[dependencies]
figlet-rs = "0.1"
```

Create ASCII art renderer utility:
```rust
pub struct AsciiArtRenderer {
    style: AsciiArtStyle,
}

impl AsciiArtRenderer {
    pub fn new(style: AsciiArtStyle) -> Self;
    pub fn render(&self, text: &str) -> Vec<String>;  // Returns lines of ASCII art
}
```

### 6.5 Navigation Behavior
Date header rows (including separators and ASCII art lines) are non-focusable:
- `MoveUp`/`MoveDown` skip over all date header rows
- Cursor never lands on separator or ASCII art rows
- Existing skip logic in navigation commands applies

---

## 7. Terminal Compatibility

### 7.1 Graceful Degradation
- If RGB colors not supported: fall back to nearest named color
- ASCII art rendering uses pure ASCII characters (no Unicode box-drawing)
- FIGlet fonts are designed for maximum terminal compatibility

### 7.2 Testing Recommendations
Test in multiple terminal emulators:
- Windows Terminal (full Unicode support)
- Git Bash / MinTTY (limited Unicode)
- Linux terminal (xterm, gnome-terminal)
- macOS Terminal.app

---

## 8. Performance Constraints

### 8.1 Rendering Performance
- Date header formatting must not impact <16ms keystroke budget
- Template parsing: cache parsed template structure (not re-parse per render)
- Color application: use ratatui's efficient `Style` API
- ASCII art: FIGlet rendering is fast (<1ms per date), acceptable for on-demand rendering
- Consider caching ASCII art output per date if performance becomes an issue

### 8.2 Memory Constraints
- `DateHeaderConfig`: ~200 bytes per instance (acceptable)
- Cached formatter: ~100 bytes (acceptable)
- No per-day caching needed (format on-demand is fast enough)

---

## 11. Acceptance Criteria

### DH1 — Default Rendering
Given:
- Production `DateHeaderConfig::default()` (not the minimal test configuration)
When:
- Journal stream rendered
Then:
- Two empty rows precede a full-width separator above the date header;
  there is no separator or extra spacing below it.
- The date uses `{YYYY}-{MM}-{DD}` and is rendered as Standard FIGlet ASCII
  art, left-aligned without padding.
- Date text uses the terminal-default foreground and background; the separator
  uses the dimmed terminal-default foreground unless its colour is overridden.
  There is no configured background colour or padding.

### DH2 — Custom Format Template
Given:
- `date_format: "{WEEKDAY}, {MMM} {DD}, {YYYY}"`
- `ascii_art_style: None`
When:
- Date header for 2025-12-21 (Sunday) rendered
Then:
- Displays `"Sunday, Dec 21, 2025"`

### DH3 — Separator Lines
Given:
- `separator_above: true`, `separator_below: true`, `separator_char: '─'`
- `spacing: { above: 0, below: 0 }`, `ascii_art_style: None`
When:
- Date header rendered
Then:
- Three rows: separator, date text, separator
- Cursor skips separator rows

### DH4 — ASCII Art Text Rendering
Given:
- `ascii_art_style: Small`
- `date_format: "{YYYY}-{MM}-{DD}"`
- `spacing: { above: 0, below: 0 }`, both separators disabled
When:
- Date header for 2025-12-26 rendered
Then:
- Multiple rows with Small-font ASCII art text
- Each line is a separate `StreamVisualRow`
- All rows are non-focusable

### DH5 — Color Application
Given:
- `foreground_color: Named(Color::Cyan)`, `background_color: Some(Named(Color::DarkGray))`
When:
- Date header rendered
Then:
- Date text has cyan foreground and dark gray background

### DH6 — Alignment
Given:
- `alignment: Left`, `padding: 2`, `ascii_art_style: None`
When:
- Date header rendered in 80-column viewport
Then:
- Date text starts at column 2 (left-aligned with padding)

### DH7 — Navigation Skips Headers
Given:
- Journal stream with separator lines and ASCII art enabled
- Cursor in last block of day 1
When:
- `MoveDown` executed
Then:
- Cursor lands in first block of day 2
- All date header rows (separators, ASCII art lines) are skipped

### DH8 — Performance Budget
Given:
- Journal stream with 30 days loaded
When:
- Keystroke triggers re-render
Then:
- Render completes in <16ms (no regression from current performance)
