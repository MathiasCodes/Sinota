use chrono::{Datelike, NaiveDate};
use ratatui::style::Color;
use serde::{Deserialize, Deserializer, Serialize};

use super::{LinkSchemeTable, color_parsing, color_serde, option_color_serde};

const SMALL_FONT_FLF: &str = include_str!("fonts/small.flf");
const BANNER_FONT_FLF: &str = include_str!("fonts/banner.flf");

/// Visual configuration - controls appearance and rendering
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct VisualConfig {
    /// Detailed date header configuration
    pub date_header: DateHeaderConfig,
    /// Detailed page header configuration
    pub page_header: PageHeaderConfig,
    /// Global standard text color for ordinary text surfaces
    #[serde(with = "option_color_serde")]
    pub text_color: Option<Color>,
    /// Split View chrome styling
    pub split_view: SplitViewVisualConfig,
    /// Background color for selection highlight
    #[serde(with = "color_serde")]
    pub selection_bg: Color,
    /// Indentation width in spaces
    pub indent_width: usize,
    /// Bullet prefix for non-collapsed blocks
    pub standard_bullet: String,
    /// Bullet prefix for collapsed blocks
    pub collapsed_bullet: String,
    /// Number of rows to keep visible above cursor before scrolling
    pub scrolloff_top: usize,
    /// Number of rows to keep visible below cursor before scrolling
    pub scrolloff_bottom: usize,
    /// Heading configuration for levels 1-4
    pub heading: HeadingLevelsConfig,
    /// Code block rendering configuration
    pub code_block: CodeBlockConfig,
    /// Table rendering configuration
    pub table: TableConfig,
    /// Shared overlay frame styling for dialogs and page search
    pub overlays: OverlayFrameConfig,
    /// Inline code rendering configuration
    pub inline_code: InlineCodeConfig,
    /// Inline image rendering configuration
    pub inline_images: InlineImageConfig,
    /// Task status keyword/text styling (`TODO`, `DOING`, `DONE`)
    pub task_status: TaskStatusVisualConfig,
    /// Colours for running and paused derived time summaries.
    pub time_tracking: TimeTrackingVisualConfig,
    /// Rendering for exact horizontal-rule blocks (`---`)
    pub horizontal_rule: HorizontalRuleConfig,
    /// Callout block styling per kind (`NOTE: `, `TIP: `, ...)
    pub callouts: CalloutsConfig,
    /// Parent-to-focus connector styling for Edit mode
    pub parent_focus_connector: ParentFocusConnectorConfig,
    /// Backlinks rendering configuration
    pub backlinks: BacklinksConfig,
    /// Overlay info-box placement configuration.
    pub info_boxes: InfoBoxesConfig,
    /// In-document link rendering configuration.
    pub links: LinkStylesConfig,
    /// In-document tag rendering configuration.
    pub tags: TagStyleConfig,
    /// Symbol shown before Logseq-style `{{video ...}}` macros in display mode.
    pub video_embed_symbol: String,
    /// Effective link scheme table derived from `AppConfig::links` at startup.
    ///
    /// Not read from `[visual]`; set by `AppConfig::resolve_link_schemes` so the
    /// renderer can look up scheme symbols without access to `AppConfig`.
    #[serde(skip)]
    pub link_schemes: LinkSchemeTable,
}

impl Default for VisualConfig {
    fn default() -> Self {
        Self {
            date_header: DateHeaderConfig::default(),
            page_header: PageHeaderConfig::default(),
            text_color: None,
            split_view: SplitViewVisualConfig::default(),
            selection_bg: Color::Rgb(40, 40, 40),
            indent_width: 2,
            standard_bullet: "• ".to_string(),
            collapsed_bullet: "▶ ".to_string(),
            scrolloff_top: 4,
            scrolloff_bottom: 4,
            heading: HeadingLevelsConfig::default(),
            code_block: CodeBlockConfig::default(),
            table: TableConfig::default(),
            overlays: OverlayFrameConfig::default(),
            inline_code: InlineCodeConfig::default(),
            inline_images: InlineImageConfig::default(),
            task_status: TaskStatusVisualConfig::default(),
            time_tracking: TimeTrackingVisualConfig::default(),
            horizontal_rule: HorizontalRuleConfig::default(),
            callouts: CalloutsConfig::default(),
            parent_focus_connector: ParentFocusConnectorConfig::default(),
            backlinks: BacklinksConfig::default(),
            info_boxes: InfoBoxesConfig::default(),
            links: LinkStylesConfig::default(),
            tags: TagStyleConfig::default(),
            video_embed_symbol: "▶".to_string(),
            link_schemes: LinkSchemeTable::default(),
        }
    }
}

#[cfg(test)]
impl VisualConfig {
    /// Test-specific default configuration with predictable values.
    ///
    /// This configuration is designed for stable, predictable test behavior:
    /// - Uses DateHeaderConfig::test_default() for minimal date headers
    /// - Uses PageHeaderConfig::test_default() for minimal page headers
    /// - Heading spacing with no 'below' spacing for simpler assertions
    /// - Same visual settings as production default
    pub fn test_default() -> Self {
        Self {
            date_header: DateHeaderConfig::test_default(),
            page_header: PageHeaderConfig::test_default(),
            text_color: None,
            split_view: SplitViewVisualConfig::default(),
            selection_bg: Color::Rgb(40, 40, 40),
            indent_width: 2,
            standard_bullet: "• ".to_string(),
            collapsed_bullet: "▶ ".to_string(),
            scrolloff_top: 4,
            scrolloff_bottom: 4,
            heading: HeadingLevelsConfig {
                h1: HeadingConfig {
                    above: 3,
                    below: 0,
                    ..HeadingLevelsConfig::default().h1
                },
                h2: HeadingConfig {
                    above: 2,
                    below: 0,
                    ..HeadingLevelsConfig::default().h2
                },
                h3: HeadingConfig {
                    above: 1,
                    below: 0,
                    ..HeadingLevelsConfig::default().h3
                },
                h4: HeadingConfig {
                    above: 1,
                    below: 0,
                    ..HeadingLevelsConfig::default().h4
                },
            },
            code_block: CodeBlockConfig::default(),
            table: TableConfig::default(),
            overlays: OverlayFrameConfig::default(),
            inline_code: InlineCodeConfig::default(),
            inline_images: InlineImageConfig::default(),
            task_status: TaskStatusVisualConfig::default(),
            time_tracking: TimeTrackingVisualConfig::default(),
            horizontal_rule: HorizontalRuleConfig::default(),
            callouts: CalloutsConfig::default(),
            parent_focus_connector: ParentFocusConnectorConfig::default(),
            backlinks: BacklinksConfig::default(),
            info_boxes: InfoBoxesConfig::default(),
            links: LinkStylesConfig::default(),
            tags: TagStyleConfig::default(),
            video_embed_symbol: "▶".to_string(),
            link_schemes: LinkSchemeTable::default(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SplitViewVisualConfig {
    /// Foreground colour for the active-pane focus rail
    #[serde(with = "option_color_serde")]
    pub focus_indicator_color: Option<Color>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LinkStylesConfig {
    pub page: PageLinkStyleConfig,
    pub block_ref: BlockRefLinkStyleConfig,
    pub external: ExternalLinkStyleConfig,
    pub markers: LinkTargetMarkerVisibilityConfig,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LinkTargetMarkerVisibilityConfig {
    pub page_link: bool,
    pub block_ref: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PageLinkStyleConfig {
    #[serde(with = "color_serde")]
    pub color: Color,
    pub bold: bool,
    pub italic: bool,
    pub underlined: bool,
}

impl Default for PageLinkStyleConfig {
    fn default() -> Self {
        Self {
            color: Color::Blue,
            bold: false,
            italic: false,
            underlined: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BlockRefLinkStyleConfig {
    #[serde(with = "color_serde")]
    pub color: Color,
    pub bold: bool,
    pub italic: bool,
    pub underlined: bool,
}

impl Default for BlockRefLinkStyleConfig {
    fn default() -> Self {
        Self {
            color: Color::Magenta,
            bold: false,
            italic: true,
            underlined: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ExternalLinkStyleConfig {
    #[serde(with = "color_serde")]
    pub color: Color,
    pub bold: bool,
    pub italic: bool,
    pub underlined: bool,
}

impl Default for ExternalLinkStyleConfig {
    fn default() -> Self {
        Self {
            color: Color::Blue,
            bold: false,
            italic: false,
            underlined: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TagStyleConfig {
    #[serde(with = "color_serde")]
    pub color: Color,
    pub bold: bool,
    pub italic: bool,
    pub underlined: bool,
}

impl Default for TagStyleConfig {
    fn default() -> Self {
        Self {
            color: Color::LightBlue,
            bold: true,
            italic: false,
            underlined: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct InfoBoxesConfig {
    pub alerts: InfoBoxConfig,
    pub link_target: LinkTargetInfoBoxConfig,
}

impl Default for InfoBoxesConfig {
    fn default() -> Self {
        Self {
            alerts: InfoBoxConfig {
                position: InfoBoxPosition::TopRight,
            },
            link_target: LinkTargetInfoBoxConfig {
                position: InfoBoxPosition::BottomRight,
                color: Color::Cyan,
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct InfoBoxConfig {
    pub position: InfoBoxPosition,
}

impl Default for InfoBoxConfig {
    fn default() -> Self {
        Self {
            position: InfoBoxPosition::TopRight,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LinkTargetInfoBoxConfig {
    pub position: InfoBoxPosition,
    #[serde(with = "color_serde")]
    pub color: Color,
}

impl Default for LinkTargetInfoBoxConfig {
    fn default() -> Self {
        Self {
            position: InfoBoxPosition::BottomRight,
            color: Color::Cyan,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InfoBoxPosition {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// Editor configuration - controls behavior and performance
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct EditorConfig {
    /// Auto-save idle timeout in seconds
    pub auto_save_idle_seconds: u64,
    /// Viewport wrap margin (pixels from edge)
    pub viewport_wrap_margin: u16,
    /// Minimum wrap width
    pub min_wrap_width: usize,
    /// Undo coalesce window in milliseconds
    pub coalesce_window_ms: u64,
    /// Maximum number of quick-open results
    pub quick_open_max_results: usize,
    /// Maximum number of days to keep loaded in journal stream mode
    /// When this limit is exceeded, oldest or newest days are unloaded
    /// to bring the count back to this maximum
    pub max_loaded_days: usize,
    /// Auto-indent new block by +1 when pressing Enter at heading end
    pub auto_indent_after_heading_enter: bool,
    /// Auto-collapse/expand on task status transitions (`DOING->DONE`, `DONE->none`)
    pub task_status_auto_fold: bool,
    /// Typographic quotation marks produced when typing `"` (`off`, `de`, `en`)
    pub smart_quotes: SmartQuotes,
}

/// Style of typographic quotation marks (`spec/190-typographic-quotes.md` §2).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SmartQuotes {
    /// Typing `"` inserts the straight character (auto-pairing only).
    #[default]
    Off,
    /// German style: `„` opens, `“` closes.
    De,
    /// English style: `“` opens, `”` closes.
    En,
}

impl SmartQuotes {
    /// Opening and closing characters of the style, or `None` for `Off`.
    pub fn pair(self) -> Option<(char, char)> {
        match self {
            Self::Off => None,
            Self::De => Some(('\u{201E}', '\u{201C}')),
            Self::En => Some(('\u{201C}', '\u{201D}')),
        }
    }

    /// Single opener and single closer of the style, or `None` for `Off`.
    pub fn single_pair(self) -> Option<(char, char)> {
        match self {
            Self::Off => None,
            Self::De => Some(('\u{201A}', '\u{2018}')),
            Self::En => Some(('\u{2018}', '\u{2019}')),
        }
    }

    /// Typographic apostrophe of the style, or `None` for `Off`.
    pub fn apostrophe(self) -> Option<char> {
        match self {
            Self::Off => None,
            Self::De | Self::En => Some('\u{2019}'),
        }
    }
}

impl Default for EditorConfig {
    fn default() -> Self {
        Self {
            auto_save_idle_seconds: 5,
            viewport_wrap_margin: 10,
            min_wrap_width: 10,
            coalesce_window_ms: 1000,
            quick_open_max_results: 20,
            max_loaded_days: 30,
            auto_indent_after_heading_enter: true,
            task_status_auto_fold: true,
            smart_quotes: SmartQuotes::Off,
        }
    }
}

/// File reload configuration - controls automatic reload behavior
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ReloadConfig {
    /// Whether automatic reload is enabled
    pub enabled: bool,
    /// Whether to reload automatically without prompting
    /// (Currently always true; prompting not implemented)
    pub auto_reload: bool,
    /// Debounce time in milliseconds for file change events
    /// Multiple changes within this window are batched together
    pub debounce_ms: u64,
}

impl Default for ReloadConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            auto_reload: true,
            debounce_ms: 100,
        }
    }
}

impl ReloadConfig {
    /// Create a ReloadConfig with reload disabled.
    pub fn disabled() -> Self {
        Self {
            enabled: false,
            auto_reload: true,
            debounce_ms: 100,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeSelectionConfig {
    /// File name of the active theme overlay in the Sinota config directory.
    pub file: String,
}

impl Default for ThemeSelectionConfig {
    fn default() -> Self {
        Self {
            file: "theme.toml".to_string(),
        }
    }
}

/// Persistence configuration - controls file storage and directory structure
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PersistenceConfig {
    /// Directory for journal files (relative to data directory)
    pub journal_directory: String,

    /// Whether to store journal files in a year subdirectory.
    ///
    /// When enabled, journal files are stored under `journals/YYYY/`.
    pub journal_year_subdir: bool,

    /// Display name template for journal pages using strftime format.
    ///
    /// Uses chrono's strftime format specifiers:
    /// - `%Y` → 4-digit year (e.g., "2025")
    /// - `%m` → 2-digit month, zero-padded (e.g., "01", "12")
    /// - `%d` → 2-digit day, zero-padded (e.g., "05", "28")
    /// - `%B` → Full month name (e.g., "December")
    /// - `%b` → Abbreviated month name (e.g., "Dec")
    /// - `%A` → Full weekday name (e.g., "Sunday")
    /// - `%a` → Abbreviated weekday name (e.g., "Sun")
    ///
    /// See [chrono strftime docs](https://docs.rs/chrono/latest/chrono/format/strftime/index.html)
    /// for all available format specifiers.
    ///
    /// Examples:
    /// - `"%Y-%m-%d"` → `2025-12-28`
    /// - `"%A, %Y-%m-%d"` → `Sunday, 2025-12-28`
    pub journal_title_template: String,

    /// Directory for normal pages (relative to data directory)
    pub pages_directory: String,

    /// Directory for pasted image assets (relative to workspace root)
    ///
    /// When an image is pasted from clipboard, it is saved to this directory
    /// as a PNG file with a unique timestamped filename.
    pub assets_directory: String,

    /// Page delete behavior configuration
    pub delete: DeleteConfig,

    /// Move-to-workspace placeholder page behavior configuration
    pub move_to_workspace: MoveToWorkspaceConfig,

    /// Whether to respect the workspace-root `.gitignore` during file
    /// discovery and live file watching.
    ///
    /// When `true` (the default) and a `.gitignore` file exists at the
    /// workspace root, files and directories matching its patterns are excluded
    /// from the initial page scan and from file-watcher events.
    ///
    /// Set to `false` to disable filtering and restore pre-143 behaviour.
    pub respect_gitignore: bool,
}

impl Default for PersistenceConfig {
    fn default() -> Self {
        Self {
            journal_directory: "journals".to_string(),
            journal_year_subdir: false,
            journal_title_template: "%Y-%m-%d".to_string(),
            pages_directory: "pages".to_string(),
            assets_directory: "assets".to_string(),
            delete: DeleteConfig::default(),
            move_to_workspace: MoveToWorkspaceConfig::default(),
            respect_gitignore: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct MoveToWorkspaceConfig {
    pub retained_page_message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct DeleteConfig {
    pub strategy: DeleteStrategy,
}

impl Default for DeleteConfig {
    fn default() -> Self {
        Self {
            strategy: DeleteStrategy::SystemTrashAuto,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DeleteStrategy {
    #[default]
    SystemTrashAuto,
    HardDelete,
}

/// Git integration configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GitConfig {
    /// Enable Git integration
    pub enabled: bool,

    /// Status polling interval in seconds
    pub poll_interval_seconds: u64,

    /// Auto-pull (fetch + merge) on workspace load
    /// When enabled, executes `git pull --rebase` before loading document
    /// to prevent conflicts with journal entries edited elsewhere
    pub auto_pull_on_load: bool,

    /// Default commit message template
    pub commit_message: String,

    /// Automatically run commit + push after each successful autosave
    pub auto_commit_push_on_autosave: bool,

    /// Per-root timeout in seconds for Git network operations.
    pub network_timeout_seconds: u64,

    /// Color configuration for Git status display
    pub colors: GitColorConfig,
}

impl Default for GitConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            poll_interval_seconds: 60,
            auto_pull_on_load: true,
            commit_message: "Update from Sinota".to_string(),
            auto_commit_push_on_autosave: false,
            network_timeout_seconds: 30,
            colors: GitColorConfig::default(),
        }
    }
}

/// Color configuration for Git status display in status bar
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GitColorConfig {
    /// Color for "Clean" status (no uncommitted changes)
    #[serde(with = "option_color_serde")]
    pub clean: Option<Color>,

    /// Color for "Dirty" status (uncommitted changes)
    #[serde(with = "option_color_serde")]
    pub dirty: Option<Color>,

    /// Color for "Conflict" status (merge conflicts)
    #[serde(with = "option_color_serde")]
    pub conflict: Option<Color>,

    /// Color for "Error" status (Git errors)
    #[serde(with = "option_color_serde")]
    pub error: Option<Color>,

    /// Color for "Running..." indicator (Git command in progress)
    #[serde(with = "option_color_serde")]
    pub running: Option<Color>,
}

impl Default for GitColorConfig {
    fn default() -> Self {
        Self {
            clean: Some(Color::Rgb(0, 200, 0)),     // Green
            dirty: Some(Color::Rgb(255, 165, 0)),   // Orange
            conflict: Some(Color::Rgb(255, 0, 0)),  // Red
            error: Some(Color::Rgb(128, 128, 128)), // Gray
            running: Some(Color::Rgb(255, 255, 0)), // Yellow
        }
    }
}

/// Locale configuration for internationalization (i18n)
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LocaleConfig {
    /// Language code (ISO 639-1): "en", "de", etc.
    /// Falls back to "en" if translation missing or language unavailable
    pub language: String,
}

impl Default for LocaleConfig {
    fn default() -> Self {
        Self {
            language: "en".to_string(),
        }
    }
}

/// Tasks overview feature configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TasksConfig {
    /// Enable/disable the virtual Tasks Overview page feature
    pub enabled: bool,
    /// Display title for the virtual Tasks Overview page
    pub page_title: String,
}

impl Default for TasksConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            page_title: "Tasks".to_string(),
        }
    }
}

/// Spacing configuration for date headers
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DateHeaderSpacing {
    /// Empty lines above the date header (before separator if enabled)
    /// Valid range: 0-10
    pub above: usize,
    /// Empty lines below the date header (after separator if enabled)
    /// Valid range: 0-10
    pub below: usize,
}

impl Default for DateHeaderSpacing {
    fn default() -> Self {
        Self { above: 2, below: 0 }
    }
}

/// Detailed configuration for date header styling
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DateHeaderConfig {
    /// Spacing around date header (empty lines)
    pub spacing: DateHeaderSpacing,
    /// Enable separator line above date header
    pub separator_above: bool,
    /// Enable separator line below date header
    pub separator_below: bool,
    /// Character used for separator lines
    pub separator_char: char,
    /// ASCII art style.
    /// Use `AsciiArtStyle::None` for plain text rendering.
    pub ascii_art_style: AsciiArtStyle,
    /// Foreground color for date text
    pub foreground_color: DateHeaderColor,
    /// Optional background color for date text
    pub background_color: Option<DateHeaderColor>,
    /// Optional foreground color for separator lines
    pub separator_color: Option<DateHeaderColor>,
    /// Horizontal alignment
    pub alignment: DateHeaderAlignment,
    /// Padding (spaces) on left and right
    pub padding: usize,
    /// Date format template
    pub date_format: String,
}

impl Default for DateHeaderConfig {
    fn default() -> Self {
        Self {
            spacing: DateHeaderSpacing::default(),
            separator_above: true,
            separator_below: false,
            separator_char: '─',
            ascii_art_style: AsciiArtStyle::Standard,
            foreground_color: DateHeaderColor::Default,
            background_color: None,
            separator_color: None,
            alignment: DateHeaderAlignment::Left,
            padding: 0,
            date_format: "{YYYY}-{MM}-{DD}".to_string(),
        }
    }
}

#[cfg(test)]
impl DateHeaderConfig {
    /// Test-specific default configuration with predictable, minimal values.
    ///
    /// This configuration is designed for stable, predictable test behavior:
    /// - No spacing (above: 0, below: 0)
    /// - No separators
    /// - No ASCII art (plain text)
    /// - No padding
    /// - Simple date format with decorative dashes
    /// - Default colors and left alignment
    pub fn test_default() -> Self {
        Self {
            spacing: DateHeaderSpacing { above: 0, below: 0 },
            separator_above: false,
            separator_below: false,
            separator_char: '─',
            separator_color: None,
            ascii_art_style: AsciiArtStyle::None,
            foreground_color: DateHeaderColor::Default,
            background_color: None,
            alignment: DateHeaderAlignment::Left,
            padding: 0,
            date_format: "── {YYYY}-{MM}-{DD} ──".to_string(),
        }
    }
}

/// ASCII art style for date headers (FIGlet fonts)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AsciiArtStyle {
    /// Plain text (no FIGlet rendering)
    None,
    /// FIGlet "standard" font (large, classic, ~5 lines)
    Standard,
    /// FIGlet "small" font (compact, ~3 lines)
    Small,
    /// FIGlet "banner" font (block letters, ~7 lines)
    Banner,
}

/// Color specification for date headers
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DateHeaderColor {
    /// Terminal default color
    Default,
    /// Named color from ratatui
    Named(Color),
    /// RGB color (r, g, b) - may not work in all terminals
    Rgb(u8, u8, u8),
}

impl Serialize for DateHeaderColor {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        match self {
            DateHeaderColor::Default => serializer.serialize_str("Default"),
            DateHeaderColor::Named(color) => color_serde::serialize(color, serializer),
            DateHeaderColor::Rgb(r, g, b) => {
                use serde::ser::SerializeSeq;
                let mut seq = serializer.serialize_seq(Some(3))?;
                seq.serialize_element(r)?;
                seq.serialize_element(g)?;
                seq.serialize_element(b)?;
                seq.end()
            }
        }
    }
}

impl<'de> Deserialize<'de> for DateHeaderColor {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        use serde::de::{self, Visitor};
        use std::fmt;

        struct DateHeaderColorVisitor;

        impl<'de> Visitor<'de> for DateHeaderColorVisitor {
            type Value = DateHeaderColor;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("\"Default\", a named color, or an RGB array [r, g, b]")
            }

            fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                if value.eq_ignore_ascii_case("default") {
                    return Ok(DateHeaderColor::Default);
                }

                if let Some(color) = parse_named_color(value) {
                    return Ok(DateHeaderColor::Named(color));
                }

                Err(de::Error::unknown_variant(
                    value,
                    &[
                        "Default",
                        "Black",
                        "Red",
                        "Green",
                        "Yellow",
                        "Blue",
                        "Magenta",
                        "Cyan",
                        "Gray",
                        "DarkGray",
                        "LightRed",
                        "LightGreen",
                        "LightYellow",
                        "LightBlue",
                        "LightMagenta",
                        "LightCyan",
                        "White",
                        "Reset",
                    ],
                ))
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
            where
                A: de::SeqAccess<'de>,
            {
                let r = seq
                    .next_element()?
                    .ok_or_else(|| de::Error::invalid_length(0, &self))?;
                let g = seq
                    .next_element()?
                    .ok_or_else(|| de::Error::invalid_length(1, &self))?;
                let b = seq
                    .next_element()?
                    .ok_or_else(|| de::Error::invalid_length(2, &self))?;
                Ok(DateHeaderColor::Rgb(r, g, b))
            }
        }

        deserializer.deserialize_any(DateHeaderColorVisitor)
    }
}

fn parse_named_color(value: &str) -> Option<Color> {
    color_parsing::parse_named_color(value)
}

impl DateHeaderColor {
    /// Convert to ratatui Color.
    ///
    /// Returns None for Default variant (use terminal default).
    pub fn to_ratatui_color(&self) -> Option<Color> {
        match self {
            DateHeaderColor::Default => None,
            DateHeaderColor::Named(color) => Some(*color),
            DateHeaderColor::Rgb(r, g, b) => Some(Color::Rgb(*r, *g, *b)),
        }
    }
}

/// Horizontal alignment for date headers
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DateHeaderAlignment {
    /// Left-aligned
    Left,
    /// Center-aligned (default)
    Center,
    /// Right-aligned
    Right,
}

/// Type alias for page header color (reuses DateHeaderColor)
pub type PageHeaderColor = DateHeaderColor;

/// Type alias for page header alignment (reuses DateHeaderAlignment)
pub type PageHeaderAlignment = DateHeaderAlignment;

/// Spacing configuration for page headers
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageHeaderSpacing {
    /// Empty lines above the page header (before separator if enabled)
    /// Valid range: 0-10
    pub above: usize,
    /// Empty lines below the page header (after separator if enabled)
    /// Valid range: 0-10
    pub below: usize,
}

impl Default for PageHeaderSpacing {
    fn default() -> Self {
        Self { above: 1, below: 0 }
    }
}

/// Detailed configuration for page header styling
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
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
    /// Optional foreground color for separator lines
    pub separator_color: Option<PageHeaderColor>,
    /// ASCII art style.
    /// Use `AsciiArtStyle::None` for plain text rendering.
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

impl Default for PageHeaderConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            spacing: PageHeaderSpacing::default(),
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

#[cfg(test)]
impl PageHeaderConfig {
    /// Test-specific default configuration with predictable, minimal values.
    ///
    /// This configuration is designed for stable, predictable test behavior:
    /// - Enabled by default
    /// - No spacing (above: 0, below: 0)
    /// - No separators
    /// - No ASCII art (plain text)
    /// - No padding
    /// - Default colors and left alignment
    pub fn test_default() -> Self {
        Self {
            enabled: true,
            spacing: PageHeaderSpacing { above: 0, below: 0 },
            separator_above: false,
            separator_below: false,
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

/// Date header formatter for expanding template placeholders
#[derive(Debug, Clone)]
pub struct DateHeaderFormatter {
    template: String,
}

impl DateHeaderFormatter {
    /// Create a new formatter with the given template
    pub fn new(template: String) -> Self {
        Self { template }
    }

    /// Format a date using the template
    ///
    /// Supported placeholders:
    /// - `{YYYY}` — 4-digit year (e.g., "2025")
    /// - `{MM}` — 2-digit month (e.g., "01", "12")
    /// - `{DD}` — 2-digit day (e.g., "01", "31")
    /// - `{MMM}` — 3-letter month name (e.g., "Jan", "Feb", "Dec")
    /// - `{WEEKDAY}` — Full weekday name (e.g., "Monday", "Tuesday")
    /// - `{WEEKDAY_SHORT}` — Short weekday name (e.g., "Mon", "Tue")
    ///
    /// Unknown placeholders are left as-is.
    /// Empty template defaults to `"{YYYY}-{MM}-{DD}"`.
    pub fn format(&self, date: NaiveDate) -> String {
        let template = if self.template.is_empty() {
            "{YYYY}-{MM}-{DD}"
        } else {
            &self.template
        };

        let mut result = template.to_string();

        // Replace placeholders in order (longest first to avoid partial matches)
        result = result.replace("{WEEKDAY_SHORT}", &Self::weekday_short(date));
        result = result.replace("{WEEKDAY}", &Self::weekday_full(date));
        result = result.replace("{MMM}", &Self::month_short(date));
        result = result.replace("{YYYY}", &format!("{:04}", date.year()));
        result = result.replace("{MM}", &format!("{:02}", date.month()));
        result = result.replace("{DD}", &format!("{:02}", date.day()));

        result
    }

    /// Get full weekday name (e.g., "Monday")
    fn weekday_full(date: NaiveDate) -> String {
        format!("{}", date.format("%A"))
    }

    /// Get short weekday name (e.g., "Mon")
    fn weekday_short(date: NaiveDate) -> String {
        format!("{}", date.format("%a"))
    }

    /// Get short month name (e.g., "Jan")
    fn month_short(date: NaiveDate) -> String {
        match date.month() {
            1 => "Jan",
            2 => "Feb",
            3 => "Mar",
            4 => "Apr",
            5 => "May",
            6 => "Jun",
            7 => "Jul",
            8 => "Aug",
            9 => "Sep",
            10 => "Oct",
            11 => "Nov",
            12 => "Dec",
            _ => "???",
        }
        .to_string()
    }
}

/// ASCII art renderer for date headers using FIGlet fonts.
#[derive(Debug, Clone)]
pub struct AsciiArtRenderer {
    style: AsciiArtStyle,
}

impl AsciiArtRenderer {
    /// Create a new ASCII art renderer with the given style.
    pub fn new(style: AsciiArtStyle) -> Self {
        Self { style }
    }

    /// Render text as ASCII art.
    ///
    /// Returns a vector of strings, one per line of ASCII art output.
    /// The number of lines depends on the font:
    /// - Standard: ~5 lines
    /// - Small: ~3 lines
    /// - Banner: ~7 lines
    pub fn render(&self, text: &str) -> Vec<String> {
        use figlet_rs::FIGfont;

        // Select font based on style
        let font_result = match self.style {
            AsciiArtStyle::None => return vec![text.to_string()],
            AsciiArtStyle::Standard => FIGfont::standard(),
            AsciiArtStyle::Small => FIGfont::from_content(SMALL_FONT_FLF),
            AsciiArtStyle::Banner => FIGfont::from_content(BANNER_FONT_FLF),
        };

        // Render the text
        let font = match font_result {
            Ok(f) => f,
            Err(_) => {
                // Fallback: return text as-is if font loading fails
                return vec![text.to_string()];
            }
        };

        let figure = font.convert(text);

        // Convert to string and split into lines
        match figure {
            Some(fig) => {
                let rendered = fig.to_string();
                // Split into lines and collect, filtering out empty trailing lines
                let lines: Vec<String> = rendered.lines().map(|s| s.to_string()).collect();
                if lines.is_empty() {
                    vec![text.to_string()] // Fallback
                } else {
                    lines
                }
            }
            None => vec![text.to_string()], // Fallback
        }
    }
}

/// Border style for code blocks
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BorderStyle {
    /// No border
    None,
    /// Single-line border (┌─┐ │ └─┘)
    Single,
    /// Double-line border (╔═╗ ║ ╚═╝)
    Double,
    /// Rounded border (╭─╮ │ ╰─╯)
    Rounded,
}

/// Overflow behavior for table cell content when a column is width-constrained
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TableOverflowMode {
    /// Wrap content using word-aware splitting with grapheme fallback
    Wrap,
    /// Clip content and append an ellipsis in display mode
    Ellipsis,
}

/// Configuration for code block rendering
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CodeBlockConfig {
    /// Background color for code blocks
    #[serde(with = "option_color_serde")]
    pub background_color: Option<Color>,
    /// Border style (None, Single, Double, Rounded)
    pub border_style: BorderStyle,
    /// Border color (if border enabled)
    #[serde(with = "option_color_serde")]
    pub border_color: Option<Color>,
    /// Show line numbers
    pub show_line_numbers: bool,
    /// Show language label in top-left corner
    pub show_language_label: bool,
    /// Syntax highlighting theme name
    pub syntax_theme: String,
}

impl Default for CodeBlockConfig {
    fn default() -> Self {
        Self {
            background_color: None,
            border_style: BorderStyle::Rounded,
            border_color: None,
            show_line_numbers: true,
            show_language_label: true,
            syntax_theme: "Solarized (dark)".to_string(),
        }
    }
}

/// Configuration for table rendering
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TableConfig {
    /// Enable table rendering in non-focused display mode
    pub enabled: bool,
    /// Border style (None, Single, Double, Rounded)
    pub border_style: BorderStyle,
    /// Render outer border around table rows
    pub outer_border: bool,
    /// Render inner vertical separators between cells
    pub inner_vertical: bool,
    /// Render inner horizontal separator row for delimiter lines
    pub inner_horizontal: bool,
    /// Border color (if borders are enabled)
    #[serde(with = "option_color_serde")]
    pub border_color: Option<Color>,
    /// Header text bold style
    pub header_bold: bool,
    /// Header text italic style
    pub header_italic: bool,
    /// Header foreground color
    #[serde(with = "option_color_serde")]
    pub header_foreground: Option<Color>,
    /// Header background color
    #[serde(with = "option_color_serde")]
    pub header_background: Option<Color>,
    /// Enable zebra striping for body rows
    pub zebra_striping: bool,
    /// Zebra stripe background color
    #[serde(with = "option_color_serde")]
    pub zebra_background: Option<Color>,
    /// Left cell padding
    pub cell_padding_left: usize,
    /// Right cell padding
    pub cell_padding_right: usize,
    /// Minimum column content width
    pub min_column_width: usize,
    /// Overflow behavior for cell content in constrained columns
    pub overflow_mode: TableOverflowMode,
}

impl Default for TableConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            border_style: BorderStyle::Rounded,
            outer_border: true,
            inner_vertical: true,
            inner_horizontal: true,
            border_color: None,
            header_bold: true,
            header_italic: false,
            header_foreground: None,
            header_background: None,
            zebra_striping: false,
            zebra_background: None,
            cell_padding_left: 1,
            cell_padding_right: 1,
            min_column_width: 3,
            overflow_mode: TableOverflowMode::Wrap,
        }
    }
}

/// Shared frame styling for dialogs and page-search overlays
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct OverlayFrameConfig {
    /// Border style (None, Single, Double, Rounded)
    pub border_style: BorderStyle,
    /// Border color (if border enabled)
    #[serde(with = "option_color_serde")]
    pub border_color: Option<Color>,
    /// Title text color
    #[serde(with = "option_color_serde")]
    pub title_color: Option<Color>,
    /// Secondary/help text color
    #[serde(with = "option_color_serde")]
    pub muted_text_color: Option<Color>,
    /// Focus emphasis color
    #[serde(with = "option_color_serde")]
    pub focus_color: Option<Color>,
    /// Selection foreground color for overlay rows
    #[serde(with = "option_color_serde")]
    pub selection_foreground_color: Option<Color>,
    /// Selection background color for overlay rows
    #[serde(with = "option_color_serde")]
    pub selection_background_color: Option<Color>,
    /// Inline error text color
    #[serde(with = "option_color_serde")]
    pub error_color: Option<Color>,
}

impl Default for OverlayFrameConfig {
    fn default() -> Self {
        Self {
            border_style: BorderStyle::Rounded,
            border_color: None,
            title_color: None,
            muted_text_color: None,
            focus_color: None,
            selection_foreground_color: None,
            selection_background_color: None,
            error_color: None,
        }
    }
}

impl OverlayFrameConfig {
    pub fn effective_title_color(&self) -> Option<Color> {
        self.title_color.or(self.border_color)
    }

    pub fn effective_muted_text_color(&self) -> Color {
        self.muted_text_color.unwrap_or(Color::DarkGray)
    }

    pub fn effective_focus_color(&self) -> Option<Color> {
        self.focus_color.or(self.border_color)
    }

    pub fn effective_selection_foreground_color(&self) -> Color {
        self.selection_foreground_color.unwrap_or(Color::Black)
    }

    pub fn effective_selection_background_color(&self) -> Color {
        self.selection_background_color.unwrap_or(Color::Cyan)
    }

    pub fn effective_error_color(&self) -> Color {
        self.error_color.unwrap_or(Color::Red)
    }
}

impl VisualConfig {
    pub fn effective_text_color(&self) -> Option<Color> {
        self.text_color
    }

    pub fn effective_cursor_color(&self) -> Color {
        self.effective_text_color().unwrap_or(Color::White)
    }

    pub fn effective_split_view_focus_indicator_color(&self) -> Option<Color> {
        self.split_view
            .focus_indicator_color
            .or_else(|| self.effective_text_color())
    }
}

/// Configuration for inline code rendering
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct InlineCodeConfig {
    /// Background color for inline code
    #[serde(with = "option_color_serde")]
    pub background_color: Option<Color>,
    /// Foreground color for inline code
    #[serde(with = "option_color_serde")]
    pub foreground_color: Option<Color>,
}

impl Default for InlineCodeConfig {
    fn default() -> Self {
        Self {
            background_color: Some(Color::DarkGray),
            foreground_color: None,
        }
    }
}

/// Configuration for inline image rendering
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct InlineImageConfig {
    /// Enable inline image rendering in terminals that support it
    pub enabled: bool,
    /// Soft cap on placeholder height as a fraction of the visible
    /// viewport (range `0.1..=1.0`). Width is bounded by the available
    /// content width, not by config. Out-of-range values are clamped
    /// at use-time.
    pub max_viewport_height_fraction: f32,
}

impl InlineImageConfig {
    /// Range-clamped view of `max_viewport_height_fraction`.
    pub fn effective_max_viewport_height_fraction(&self) -> f32 {
        self.max_viewport_height_fraction.clamp(0.1, 1.0)
    }
}

impl Default for InlineImageConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            max_viewport_height_fraction: 0.75,
        }
    }
}

/// Type alias for task status colors (same format as date header colors).
pub type TaskStatusColor = DateHeaderColor;

/// Styling configuration for a single task status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TaskStatusStyleConfig {
    pub keyword_bold: bool,
    pub keyword_italic: bool,
    pub keyword_dim: bool,
    pub keyword_color: TaskStatusColor,
    pub text_color: TaskStatusColor,
}

impl Default for TaskStatusStyleConfig {
    fn default() -> Self {
        Self {
            keyword_bold: false,
            keyword_italic: false,
            keyword_dim: false,
            keyword_color: TaskStatusColor::Default,
            text_color: TaskStatusColor::Default,
        }
    }
}

/// Task status visual configuration for TODO/DOING/DONE workflow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TaskStatusVisualConfig {
    pub todo: TaskStatusStyleConfig,
    pub doing: TaskStatusStyleConfig,
    pub done: TaskStatusStyleConfig,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TimeTrackingVisualConfig {
    #[serde(with = "color_serde")]
    pub running_color: Color,
    #[serde(with = "color_serde")]
    pub paused_color: Color,
}

impl Default for TimeTrackingVisualConfig {
    fn default() -> Self {
        Self {
            running_color: Color::Green,
            paused_color: Color::Blue,
        }
    }
}

impl Default for TaskStatusVisualConfig {
    fn default() -> Self {
        Self {
            todo: TaskStatusStyleConfig {
                keyword_color: TaskStatusColor::Named(Color::Yellow),
                ..TaskStatusStyleConfig::default()
            },
            doing: TaskStatusStyleConfig {
                keyword_color: TaskStatusColor::Named(Color::Cyan),
                ..TaskStatusStyleConfig::default()
            },
            done: TaskStatusStyleConfig {
                keyword_color: TaskStatusColor::Named(Color::Green),
                text_color: TaskStatusColor::Named(Color::Gray),
                ..TaskStatusStyleConfig::default()
            },
        }
    }
}

/// Per-kind callout configuration (`spec/60-content-formatting.md` §3.4B.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CalloutConfig {
    /// Label text; `None` uses the localised default label.
    pub label: Option<String>,
    /// Symbol before the label; empty string for none.
    pub symbol: String,
    /// Colour of bar, frame, symbol and label.
    #[serde(serialize_with = "callout_color_serde::serialize_color")]
    pub color: Color,
    /// Colour of the callout text; `None` uses the normal text colour.
    #[serde(serialize_with = "callout_color_serde::serialize_text")]
    pub text_color: Option<Color>,
    /// `None` renders the bar; other styles render a frame.
    pub border_style: BorderStyle,
}

impl CalloutConfig {
    fn with_defaults(symbol: &str, color: Color) -> Self {
        Self {
            label: None,
            symbol: symbol.to_string(),
            color,
            text_color: None,
            border_style: BorderStyle::None,
        }
    }
}

/// Callout colours accept `"Default"`, a named colour or an RGB array (the
/// heading colour format). `"Default"` means the normal text colour (`None`)
/// for `text_color` and the terminal default for `color`.
mod callout_color_serde {
    use super::DateHeaderColor;
    use ratatui::style::Color;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    fn to_spec(color: Color) -> DateHeaderColor {
        match color {
            Color::Reset => DateHeaderColor::Default,
            Color::Rgb(r, g, b) => DateHeaderColor::Rgb(r, g, b),
            named => DateHeaderColor::Named(named),
        }
    }

    fn name(color: Color) -> Option<&'static str> {
        Some(match color {
            Color::Black => "Black",
            Color::Red => "Red",
            Color::Green => "Green",
            Color::Yellow => "Yellow",
            Color::Blue => "Blue",
            Color::Magenta => "Magenta",
            Color::Cyan => "Cyan",
            Color::Gray => "Gray",
            Color::DarkGray => "DarkGray",
            Color::LightRed => "LightRed",
            Color::LightGreen => "LightGreen",
            Color::LightYellow => "LightYellow",
            Color::LightBlue => "LightBlue",
            Color::LightMagenta => "LightMagenta",
            Color::LightCyan => "LightCyan",
            Color::White => "White",
            _ => return None,
        })
    }

    pub fn serialize_color<S: Serializer>(color: &Color, s: S) -> Result<S::Ok, S::Error> {
        match name(*color) {
            Some(name) => s.serialize_str(name),
            None => to_spec(*color).serialize(s),
        }
    }

    pub fn serialize_text<S: Serializer>(color: &Option<Color>, s: S) -> Result<S::Ok, S::Error> {
        match color {
            Some(color) => serialize_color(color, s),
            None => s.serialize_str("Default"),
        }
    }

    /// Patch field `color`: a present key yields `Some`; `"Default"` is `Reset`.
    pub fn deserialize_color_present<'de, D: Deserializer<'de>>(
        d: D,
    ) -> Result<Option<Color>, D::Error> {
        let spec = DateHeaderColor::deserialize(d)?;
        Ok(Some(spec.to_ratatui_color().unwrap_or(Color::Reset)))
    }

    /// Patch field `text_color`: a present key yields `Some(inner)`;
    /// `"Default"` is `None`.
    pub fn deserialize_text_present<'de, D: Deserializer<'de>>(
        d: D,
    ) -> Result<Option<Option<Color>>, D::Error> {
        Ok(Some(DateHeaderColor::deserialize(d)?.to_ratatui_color()))
    }
}

/// Partial `[visual.callouts.<kind>]` section; omitted fields keep the
/// defaults of that kind.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct CalloutPatch {
    label: Option<String>,
    symbol: Option<String>,
    #[serde(deserialize_with = "callout_color_serde::deserialize_color_present")]
    color: Option<Color>,
    #[serde(deserialize_with = "callout_color_serde::deserialize_text_present")]
    text_color: Option<Option<Color>>,
    border_style: Option<BorderStyle>,
}

impl CalloutPatch {
    fn apply_to(self, config: &mut CalloutConfig) {
        if let Some(label) = self.label {
            config.label = Some(label);
        }
        if let Some(symbol) = self.symbol {
            config.symbol = symbol;
        }
        if let Some(color) = self.color {
            config.color = color;
        }
        if let Some(text_color) = self.text_color {
            config.text_color = text_color;
        }
        if let Some(border_style) = self.border_style {
            config.border_style = border_style;
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct CalloutsPatch {
    note: CalloutPatch,
    tip: CalloutPatch,
    important: CalloutPatch,
    warning: CalloutPatch,
    caution: CalloutPatch,
}

impl From<CalloutsPatch> for CalloutsConfig {
    fn from(patch: CalloutsPatch) -> Self {
        let mut config = CalloutsConfig::default();
        patch.note.apply_to(&mut config.note);
        patch.tip.apply_to(&mut config.tip);
        patch.important.apply_to(&mut config.important);
        patch.warning.apply_to(&mut config.warning);
        patch.caution.apply_to(&mut config.caution);
        config
    }
}

/// Callout configuration for the five fixed kinds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "CalloutsPatch")]
pub struct CalloutsConfig {
    pub note: CalloutConfig,
    pub tip: CalloutConfig,
    pub important: CalloutConfig,
    pub warning: CalloutConfig,
    pub caution: CalloutConfig,
}

/// Columns a callout frame takes from the text width: left border, one space,
/// one space and right border (`spec/60-content-formatting.md` §3.4B.3).
pub const CALLOUT_FRAME_INSET: usize = 4;

/// Gap after the bar of a bar-style callout: the trailing whitespace of
/// `standard_bullet`, i.e. the gap between bullet and block text.
pub fn callout_bar_gap(standard_bullet: &str) -> &str {
    &standard_bullet[standard_bullet.trim_end().len()..]
}

/// Display width of the bar segment of a bar-style callout: the bar glyph plus
/// the gap of [`callout_bar_gap`] (`spec/60-content-formatting.md` §3.4B.2).
pub fn callout_bar_width(standard_bullet: &str) -> usize {
    1 + unicode_width::UnicodeWidthStr::width(callout_bar_gap(standard_bullet))
}

impl CalloutsConfig {
    /// Whether callouts of `kind` render inside a frame instead of a bar.
    pub fn is_framed(&self, kind: crate::core::format::CalloutKind) -> bool {
        self.get(kind).border_style != BorderStyle::None
    }

    /// Columns a callout takes from the text width of a block with stored
    /// `text`: [`CALLOUT_FRAME_INSET`] for a framed callout, `bar_width` (see
    /// [`callout_bar_width`]) for a bar-style callout, otherwise `0`.
    pub fn text_inset(&self, text: &str, bar_width: usize) -> usize {
        match crate::core::format::detect_callout(text) {
            Some(info) if self.is_framed(info.kind) => CALLOUT_FRAME_INSET,
            Some(_) => bar_width,
            None => 0,
        }
    }

    /// Configuration of the given kind.
    pub fn get(&self, kind: crate::core::format::CalloutKind) -> &CalloutConfig {
        use crate::core::format::CalloutKind;
        match kind {
            CalloutKind::Note => &self.note,
            CalloutKind::Tip => &self.tip,
            CalloutKind::Important => &self.important,
            CalloutKind::Warning => &self.warning,
            CalloutKind::Caution => &self.caution,
        }
    }
}

impl Default for CalloutsConfig {
    fn default() -> Self {
        Self {
            note: CalloutConfig::with_defaults("ℹ", Color::Rgb(100, 150, 255)),
            tip: CalloutConfig::with_defaults("💡", Color::Rgb(100, 200, 100)),
            important: CalloutConfig::with_defaults("❗", Color::Rgb(170, 120, 255)),
            warning: CalloutConfig::with_defaults("⚠", Color::Rgb(230, 180, 60)),
            caution: CalloutConfig::with_defaults("⛔", Color::Rgb(240, 90, 90)),
        }
    }
}

/// Type alias for horizontal-rule colors.
pub type HorizontalRuleColor = DateHeaderColor;

/// Rendering configuration for exact horizontal-rule blocks (`---`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HorizontalRuleConfig {
    /// Foreground color of the rendered rule line.
    pub color: HorizontalRuleColor,
}

impl Default for HorizontalRuleConfig {
    fn default() -> Self {
        Self {
            color: HorizontalRuleColor::Named(Color::DarkGray),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ParentFocusConnectorConfig {
    #[serde(with = "color_serde")]
    pub color: Color,
}

impl Default for ParentFocusConnectorConfig {
    fn default() -> Self {
        Self {
            color: Color::Rgb(90, 90, 90),
        }
    }
}

/// Heading spacing configuration (rows above and below)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeadingSpacing {
    /// Number of blank rows above heading
    pub above: usize,
    /// Number of blank rows below heading
    pub below: usize,
}

/// Type alias for heading colors (same format as date header colors)
pub type HeadingColor = DateHeaderColor;

/// Separator width mode for heading separators
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SeparatorWidth {
    /// Separator spans full viewport width
    #[default]
    Full,
    /// Separator matches heading text width
    Text,
}

impl Serialize for SeparatorWidth {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        match self {
            SeparatorWidth::Full => serializer.serialize_str("full"),
            SeparatorWidth::Text => serializer.serialize_str("text"),
        }
    }
}

impl<'de> Deserialize<'de> for SeparatorWidth {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        use serde::de::{self, Visitor};
        use std::fmt;

        struct SeparatorWidthVisitor;

        impl<'de> Visitor<'de> for SeparatorWidthVisitor {
            type Value = SeparatorWidth;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("\"full\" or \"text\"")
            }

            fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                match value.to_ascii_lowercase().as_str() {
                    "full" => Ok(SeparatorWidth::Full),
                    "text" => Ok(SeparatorWidth::Text),
                    _ => Err(de::Error::unknown_variant(value, &["full", "text"])),
                }
            }
        }

        deserializer.deserialize_str(SeparatorWidthVisitor)
    }
}

/// Separator configuration for heading separators
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SeparatorConfig {
    /// Whether separator is enabled
    pub enabled: bool,
    /// Character to use for separator line
    pub char: char,
    /// Separator color (None uses terminal default)
    pub color: Option<HeadingColor>,
    /// Separator width mode
    pub width: SeparatorWidth,
}

impl Default for SeparatorConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            char: '─',
            color: None,
            width: SeparatorWidth::Full,
        }
    }
}

/// Configuration for a single heading level
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HeadingConfig {
    /// Number of blank rows above heading
    pub above: usize,
    /// Number of blank rows below heading
    pub below: usize,
    /// Enable bold text
    pub bold: bool,
    /// Enable italic text
    pub italic: bool,
    /// Text color
    pub color: HeadingColor,
    /// Separator above heading
    pub separator_above: SeparatorConfig,
    /// Separator below heading
    pub separator_below: SeparatorConfig,
}

impl Default for HeadingConfig {
    fn default() -> Self {
        Self {
            above: 0,
            below: 0,
            bold: true,
            italic: false,
            color: HeadingColor::Default,
            separator_above: SeparatorConfig::default(),
            separator_below: SeparatorConfig::default(),
        }
    }
}

/// Configuration for all heading levels (H1-H4)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HeadingLevelsConfig {
    pub h1: HeadingConfig,
    pub h2: HeadingConfig,
    pub h3: HeadingConfig,
    pub h4: HeadingConfig,
}

impl Default for HeadingLevelsConfig {
    fn default() -> Self {
        Self {
            h1: HeadingConfig {
                above: 1,
                below: 0,
                bold: true,
                italic: false,
                color: HeadingColor::Rgb(100, 150, 255), // Strong blue
                separator_above: SeparatorConfig {
                    enabled: true,
                    char: '─',
                    color: Some(HeadingColor::Rgb(50, 50, 50)), // Gray
                    width: SeparatorWidth::Full,
                },
                separator_below: SeparatorConfig {
                    enabled: true,
                    char: '━',
                    color: Some(HeadingColor::Rgb(100, 150, 255)), // Same as text
                    width: SeparatorWidth::Text,
                },
            },
            h2: HeadingConfig {
                above: 1,
                below: 0,
                bold: true,
                italic: false,
                color: HeadingColor::Rgb(100, 200, 100), // Strong green
                separator_above: SeparatorConfig::default(), // Disabled
                separator_below: SeparatorConfig {
                    enabled: true,
                    char: '─',
                    color: Some(HeadingColor::Rgb(100, 200, 100)), // Same as text
                    width: SeparatorWidth::Text,
                },
            },
            h3: HeadingConfig {
                above: 0,
                below: 0,
                bold: true,
                italic: false,
                color: HeadingColor::Rgb(100, 200, 100), // Strong green
                separator_above: SeparatorConfig::default(), // Disabled
                separator_below: SeparatorConfig::default(), // Disabled
            },
            h4: HeadingConfig {
                above: 0,
                below: 0,
                bold: true,
                italic: false,
                color: HeadingColor::Default, // Terminal default
                separator_above: SeparatorConfig::default(), // Disabled
                separator_below: SeparatorConfig::default(), // Disabled
            },
        }
    }
}

/// Sort order for backlinks
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BacklinksSortOrder {
    /// Sort alphabetically by source page name (A-Z)
    #[default]
    Alphabetical,
    /// Sort by most recent first (based on journal date or page modification)
    MostRecent,
}

/// Configuration for backlinks rendering
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BacklinksConfig {
    /// Sort order for backlink groups
    pub sort_order: BacklinksSortOrder,
    /// Whether backlinks are enabled (future: toggle on/off)
    pub enabled: bool,
}

impl Default for BacklinksConfig {
    fn default() -> Self {
        Self {
            sort_order: BacklinksSortOrder::Alphabetical,
            enabled: true,
        }
    }
}
