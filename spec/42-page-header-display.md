# Page Header Display

## 1. Overview

### 1.1 Purpose

This specification defines the **Page Header Display** feature, which renders a visual header at the top of each normal (non-journal) page showing the page name.

The page header:

- Displays the page name (display name, not canonical key)
- Scrolls with page content (not fixed)
- Is not editable (visual only)
- Appears only on normal pages (not on journal pages)
- Supports the same styling options as journal date headers

### 1.2 Scope

**In Scope:**

- Page header rendering in single-page mode
- Configuration structure for page header styling
- Integration with existing rendering pipeline
- Styling options: separators, ASCII art, colors, alignment, padding

**Out of Scope:**

- Page headers in Journal Stream mode (only date headers appear there)
- Editable page headers
- Page metadata display (tags, creation date, etc.)
- Page header in Quick Open or search results

### 1.3 References

- `spec/81-journal-date-header.md` — Existing date header styling behavior
- `spec/40-rendering-pipeline.md` — Rendering pipeline
- `spec/16-configuration-structure.md` — Configuration structure
- `src/core/config.rs` — Configuration implementation
- `src/ui/renderer.rs` — ViewportRenderer and ViewportWidget

---

## 2. Current State

### 2.1 Single-Page Mode Rendering

Currently, when viewing a normal page:

- Page name is not displayed visually
- First block of the page appears at the top of the viewport
- No visual separator between page chrome and content

Implementation:

- Rendering: `ViewportRenderer::build_visual_rows()` in `src/ui/renderer.rs`
- Widget: `ViewportWidget` in `src/ui/renderer.rs`
- No page header concept exists

### 2.2 Journal Stream Mode

Journal Stream mode displays date headers between days:

- Date headers use `StreamVisualRow::DateHeader` variant
- Configurable via `DateHeaderConfig`
- Supports separators, ASCII art, colors, alignment, padding
- Date headers are skipped during cursor navigation

This provides a proven pattern for implementing page headers.

---

## 3. Configuration Structure

### 3.1 PageHeaderConfig Structure

Add new configuration structure to `src/core/config.rs`:

```rust
pub struct PageHeaderConfig {
    /// Enable page header display
    pub enabled: bool,

    /// Spacing around page header (empty lines)
    pub spacing: PageHeaderSpacing,

    /// Enable separator line above page header
    pub separator_above: bool,

    /// Enable separator line below page header
    pub separator_below: bool,

    /// Character used for separator lines
    pub separator_char: char,

    /// ASCII art style (`None` = plain text)
    pub ascii_art_style: AsciiArtStyle,

    /// Foreground color for page name text
    pub foreground_color: PageHeaderColor,

    /// Optional background color for page name text
    pub background_color: Option<PageHeaderColor>,

    /// Horizontal alignment
    pub alignment: PageHeaderAlignment,

    /// Padding (spaces) on left and right
    pub padding: usize,
}
```

### 3.2 Supporting Types

Reuse existing types from `DateHeaderConfig`:

- `AsciiArtStyle` — None, Standard, Small, Banner
- Color types — Reuse `DateHeaderColor` as `PageHeaderColor` (type alias or same enum)
- Alignment — Reuse `DateHeaderAlignment` as `PageHeaderAlignment` (type alias or same enum)

Add new type:

```rust
pub struct PageHeaderSpacing {
    /// Empty lines above the page header (before separator if enabled)
    pub above: usize,
    /// Empty lines below the page header (after separator if enabled)
    pub below: usize,
}
```

### 3.3 Default Configuration

Default values (backward-compatible, minimal visual impact):

```rust
impl Default for PageHeaderConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            spacing: PageHeaderSpacing { above: 1, below: 0 },
            separator_above: false,
            separator_below: true,
            separator_char: '─',
            separator_color: None,
            ascii_art_style: AsciiArtStyle::None,
            foreground_color: PageHeaderColor::Default,
            background_color: None,
            alignment: PageHeaderAlignment::Left,
            padding: 0,
        }
    }
}
```

### 3.4 Integration into VisualConfig

Add field to `VisualConfig`:

```rust
pub struct VisualConfig {
    pub date_header: DateHeaderConfig,
    pub page_header: PageHeaderConfig,  // NEW
    // ... existing fields
}
```

---

## 4. Rendering Architecture

### 4.1 Visual Row Extension

Create new `PageVisualRow` enum (analogous to `StreamVisualRow`):

**Design Decision:** Follow the exact same pattern as `StreamVisualRow`:

```rust
pub enum PageHeaderRow {
    Spacing,
    PageText,
    Separator,
    AsciiArtLine(usize),
}

pub enum PageVisualRow {
    PageHeader {
        page_name: String,
        row_type: PageHeaderRow,
        text: String,
        alignment: PageHeaderAlignment,
        style: Style,
    },
    Content(VisualRow),
}
```

**Rationale:**
- Consistent with existing `StreamVisualRow` pattern
- `VisualRow` remains unchanged (no breaking changes)
- Clear separation: page headers only in single-page mode
- Reuses proven design from date headers

### 4.2 Rendering Flow

**Single-Page Mode:**

1. `ViewportRenderer::build_page_visual_rows()` is called (new method)
2. If current page is a normal page (not journal):
   - Generate page header rows using `PageVisualRow::page_header()`
   - Wrap content rows in `PageVisualRow::Content()`
3. If current page is a journal page:
   - Skip page header, only wrap content rows
4. Return `Vec<PageVisualRow>` with cursor position adjusted

**Journal Stream Mode:**

- No page headers (only date headers between days)
- Existing behavior unchanged (uses `StreamVisualRow`)

### 4.3 Page Header Row Generation

Create static method on `PageVisualRow` (analogous to `StreamVisualRow::date_header()`):

```rust
impl PageVisualRow {
    pub fn page_header(
        page_name: String,
        config: &PageHeaderConfig,
        width: usize,
    ) -> Vec<Self> {
        // Identical pattern to StreamVisualRow::date_header()
        // 1. Build style from config colors
        // 2. Add spacing rows (above)
        // 3. Add separator row (if enabled)
        // 4. Add page text or ASCII art rows
        // 5. Add separator row (if enabled)
        // 6. Add spacing rows (below)
    }
}
```

### 4.4 ASCII Art Rendering

Reuse existing `AsciiArtRenderer` from `src/core/config.rs`:

```rust
if config.ascii_art_style != AsciiArtStyle::None {
    let renderer = AsciiArtRenderer::new(config.ascii_art_style);
    let art_lines = renderer.render(page_name);
    for (index, line) in art_lines.iter().enumerate() {
        rows.push(PageVisualRow::PageHeader {
            page_name: page_name.clone(),
            row_type: PageHeaderRow::AsciiArtLine(index),
            text: line.clone(),
            alignment: config.alignment,
            style: text_style,
        });
    }
}
```

### 4.5 Cursor Position Adjustment

When page header is present:

- Cursor positions in content blocks remain unchanged (logical)
- Visual row indices shift down by number of header rows
- `ViewportWidget::render()` must account for header rows when mapping cursor

---

## 5. Behavior Specification

### 5.1 When Page Header Appears

**Show page header when:**

- Viewing a normal page in single-page mode
- `PageHeaderConfig.enabled == true`
- Page has a display name

**Do NOT show page header when:**

- Viewing a journal page (date headers are used instead)
- In Journal Stream mode (only date headers appear)
- `PageHeaderConfig.enabled == false`
- Page name is empty (edge case, should not happen)

### 5.2 Page Name Display

- Use page **display name** (not canonical `PageKey`)
- Example: Page created as "My Notes" displays "My Notes", not "my notes"
- Retrieve from `Page::display_name()` or equivalent

### 5.3 Scrolling Behavior

- Page header scrolls with content (not fixed)
- When scrolling down, header scrolls out of view
- When scrolling up, header comes back into view
- Consistent with date header behavior in Journal Stream

### 5.4 Navigation Behavior

- Page header rows are **not navigable** (cursor skips them)
- Up/Down navigation jumps from first content block to last content block (wraps around header)
- Consistent with date header navigation in Journal Stream

### 5.5 Editing Behavior

- Page header is **not editable**
- No cursor placement in header rows
- No text insertion or deletion in header

---

## 6. Implementation Requirements

### 6.1 Configuration Integration

1. Add `PageHeaderConfig` struct to `src/core/config.rs`
2. Add `PageHeaderSpacing` struct
3. Reuse or alias `DateHeaderColor` and `DateHeaderAlignment` types
4. Add `page_header: PageHeaderConfig` field to `VisualConfig`
5. Update `VisualConfig::default()` to include page header config
6. Add `PageHeaderConfig::test_default()` for stable test behavior

### 6.2 Rendering Updates

**Add new enums (analogous to `StreamVisualRow`):**

```rust
pub enum PageHeaderRow {
    Spacing,
    PageText,
    Separator,
    AsciiArtLine(usize),
}

pub enum PageVisualRow {
    PageHeader {
        page_name: String,
        row_type: PageHeaderRow,
        text: String,
        alignment: PageHeaderAlignment,
        style: Style,
    },
    Content(VisualRow),
}
```

**Add `PageVisualRow::page_header()` static method:**

- Identical pattern to `StreamVisualRow::date_header()`
- Generate spacing, separators, text/ASCII art rows
- Return `Vec<PageVisualRow>`

**Update `ViewportRenderer`:**

- Add `build_page_visual_rows()` method (returns `Vec<PageVisualRow>`)
- Detect if current page is a journal page (skip header if so)
- Wrap content rows in `PageVisualRow::Content()`

**Update `ViewportWidget`:**

- Accept `Vec<PageVisualRow>` instead of `Vec<VisualRow>`
- Handle `PageVisualRow::PageHeader` variant in `render()`
- Apply alignment (left, center, right)
- Apply colors using ratatui `Style`
- Skip page header rows during cursor rendering

### 6.3 Page Type Detection

Add helper method to determine if a page is a journal page:

```rust
impl Page {
    pub fn is_journal_page(&self) -> bool {
        // Check if page key matches canonical YYYY_MM_DD pattern
        // Or use a dedicated flag if available
    }
}
```

Or check in `ViewportRenderer` using page name pattern matching.

### 6.4 ASCII Art Integration

Reuse existing `AsciiArtRenderer` from date header implementation:

- Same font styles (Standard, Small, Banner)
- Same rendering logic
- No new dependencies needed

---

## 7. Acceptance Criteria

### AC1: Page Header Display

- [ ] Page header appears at top of normal pages in single-page mode
- [ ] Page header shows page display name (not canonical key)
- [ ] Page header does not appear on journal pages
- [ ] Page header does not appear in Journal Stream mode

### AC2: Configuration

- [ ] `PageHeaderConfig` structure exists with all fields
- [ ] Default configuration produces minimal visual impact
- [ ] Configuration can be customized (separators, colors, alignment, ASCII art)
- [ ] Page header and date header configs are independent

### AC3: Rendering

- [ ] Page header scrolls with content (not fixed)
- [ ] Separators render correctly (above/below)
- [ ] ASCII art renders correctly (multi-line)
- [ ] Alignment works (left, center, right)
- [ ] Colors apply correctly (foreground, background)
- [ ] Padding applies correctly (left and right)

### AC4: Navigation

- [ ] Cursor skips page header rows during navigation
- [ ] Up/Down navigation works correctly with page header present
- [ ] Cursor position in content blocks is correct

### AC5: Performance

- [ ] Page header generation adds <1ms overhead
- [ ] No performance regression in existing rendering

---

## 8. Testing Strategy

### 8.1 Unit Tests

- Configuration structure defaults and custom values
- Page type detection (journal vs normal)
- Page header row generation
- Alignment logic
- Color conversion

### 8.2 Integration Tests

- Page header appears in single-page mode
- Page header does not appear in Journal Stream mode
- Cursor navigation skips header rows
- Scrolling behavior with header

### 8.3 Visual Tests

- Manual verification of ASCII art rendering
- Manual verification of alignment (left, center, right)
- Manual verification of colors

---

## 9. Open Questions

1. **Q:** Should page header support format templates like date headers?
   **A:** No. Page headers always display the page name. No templates needed.

2. **Q:** Should page header appear in Quick Open preview?
   **A:** Out of scope for v1. Quick Open shows page name separately.

3. **Q:** Should page header be configurable per-page?
   **A:** No. Global configuration only in v1.

4. **Q:** Should we reuse `DateHeaderColor` or create `PageHeaderColor`?
   **A:** Type alias is sufficient: `pub type PageHeaderColor = DateHeaderColor;`

---

## 10. Configuration Examples

This section provides practical examples of different page header configurations.

### 10.1 Minimal Header (Default)

**Configuration:**
```rust
PageHeaderConfig {
    enabled: true,
    spacing: PageHeaderSpacing { above: 1, below: 0 },
    separator_above: false,
    separator_below: true,
    separator_char: '─',
    ascii_art_style: AsciiArtStyle::None,
    foreground_color: PageHeaderColor::Default,
    background_color: None,
    alignment: PageHeaderAlignment::Left,
    padding_left: 0,
    padding_right: 0,
}
```

**Visual Result:**
```

My Project Notes
────────────────────────────────────────────────────────────────────────────────
• First bullet point
• Second bullet point
```

**Use Case:** Minimal visual separation, low distraction.

---

### 10.2 Centered Header with Spacing

**Configuration:**
```rust
PageHeaderConfig {
    enabled: true,
    spacing: PageHeaderSpacing { above: 2, below: 1 },
    separator_above: true,
    separator_below: true,
    separator_char: '═',
    ascii_art_style: AsciiArtStyle::None,
    foreground_color: PageHeaderColor::Cyan,
    background_color: None,
    alignment: PageHeaderAlignment::Center,
    padding_left: 0,
    padding_right: 0,
}
```

**Visual Result:**
```


════════════════════════════════════════════════════════════════════════════════
                              My Project Notes
════════════════════════════════════════════════════════════════════════════════

• First bullet point
• Second bullet point
```

**Use Case:** Prominent page header, clear visual separation.

---

### 10.3 ASCII Art Header

**Configuration:**
```rust
PageHeaderConfig {
    enabled: true,
    spacing: PageHeaderSpacing { above: 1, below: 1 },
    separator_above: false,
    separator_below: true,
    separator_char: '─',
    ascii_art_style: AsciiArtStyle::Standard,
    foreground_color: PageHeaderColor::Yellow,
    background_color: None,
    alignment: PageHeaderAlignment::Center,
    padding_left: 0,
    padding_right: 0,
}
```

**Visual Result:**
```

  __  __         ____            _           _     _   _       _
 |  \/  |_   _  |  _ \ _ __ ___ (_) ___  ___| |_  | \ | | ___ | |_ ___  ___
 | |\/| | | | | | |_) | '__/ _ \| |/ _ \/ __| __| |  \| |/ _ \| __/ _ \/ __|
 | |  | | |_| | |  __/| | | (_) | |  __/ (__| |_  | |\  | (_) | ||  __/\__ \
 |_|  |_|\__, | |_|   |_|  \___// |\___|\___|\__| |_| \_|\___/ \__\___||___/
         |___/                |__/
────────────────────────────────────────────────────────────────────────────────

• First bullet point
• Second bullet point
```

**Use Case:** Visually striking headers for important pages.

---

### 10.4 Right-Aligned with Padding

**Configuration:**
```rust
PageHeaderConfig {
    enabled: true,
    spacing: PageHeaderSpacing { above: 0, below: 0 },
    separator_above: false,
    separator_below: true,
    separator_char: '─',
    ascii_art_style: AsciiArtStyle::None,
    foreground_color: PageHeaderColor::Green,
    background_color: None,
    alignment: PageHeaderAlignment::Right,
    padding_left: 0,
    padding_right: 4,
}
```

**Visual Result:**
```
                                                        My Project Notes
────────────────────────────────────────────────────────────────────────────────
• First bullet point
• Second bullet point
```

**Use Case:** Subtle header, right-aligned for visual variety.

---

### 10.5 Disabled Header

**Configuration:**
```rust
PageHeaderConfig {
    enabled: false,
    // ... other fields don't matter when disabled
}
```

**Visual Result:**
```
• First bullet point
• Second bullet point
```

**Use Case:** Disable page headers globally (e.g., for distraction-free mode).

---

### 10.6 Custom Colors and Background

**Configuration:**
```rust
PageHeaderConfig {
    enabled: true,
    spacing: PageHeaderSpacing { above: 1, below: 0 },
    separator_above: false,
    separator_below: false,
    separator_char: '─',
    ascii_art_style: AsciiArtStyle::None,
    foreground_color: PageHeaderColor::Black,
    background_color: Some(PageHeaderColor::Cyan),
    alignment: PageHeaderAlignment::Center,
    padding_left: 2,
    padding_right: 2,
}
```

**Visual Result:**
```

  My Project Notes
• First bullet point
• Second bullet point
```
*(Background color shown as cyan block behind text)*

**Use Case:** High-contrast header with background color.

---