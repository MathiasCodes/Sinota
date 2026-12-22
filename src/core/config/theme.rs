use std::path::{Path, PathBuf};

use ratatui::style::Color;
use serde::{Deserialize, Deserializer, Serialize};

use super::io;
use super::{
    AppConfig, DateHeaderColor, HeadingColor, HorizontalRuleColor, PageHeaderColor, VisualConfig,
    color_parsing, resolve_theme_config_path,
};

#[derive(Debug, Clone, Default)]
pub struct ThemeLoadReport {
    pub path: PathBuf,
    pub status: ThemeLoadStatus,
    pub error_message: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeLoadStatus {
    Loaded,
    #[default]
    Missing,
    ReadError,
    ParseError,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeConfig {
    pub visual: ThemeVisualConfig,
}

impl ThemeConfig {
    pub fn load() -> Self {
        Self::load_with_report().0
    }

    pub fn load_with_report() -> (Self, ThemeLoadReport) {
        let config = AppConfig::load();
        let resolution = resolve_theme_config_path(&config);
        Self::load_from_path_with_report(&resolution.path)
    }

    pub fn load_from_path(path: &Path) -> Self {
        Self::load_from_path_with_report(path).0
    }

    pub fn load_from_path_with_report(path: &Path) -> (Self, ThemeLoadReport) {
        io::load_theme_from_path_with_report_impl(path)
    }

    pub fn apply_to(&self, visual: &mut VisualConfig) {
        self.visual.apply_to(visual);
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeVisualConfig {
    pub text_color: Option<Option<ThemeColor>>,
    pub selection_bg: Option<ThemeColor>,
    pub split_view: Option<ThemeSplitViewConfig>,
    pub info_boxes: Option<ThemeInfoBoxesConfig>,
    pub links: Option<ThemeLinksConfig>,
    pub tags: Option<ThemeTagStyleConfig>,
    pub date_header: Option<ThemeDateHeaderConfig>,
    pub page_header: Option<ThemePageHeaderConfig>,
    pub heading: Option<ThemeHeadingLevelsConfig>,
    pub code_block: Option<ThemeCodeBlockConfig>,
    pub table: Option<ThemeTableConfig>,
    pub overlays: Option<ThemeOverlayFrameConfig>,
    pub inline_code: Option<ThemeInlineCodeConfig>,
    pub task_status: Option<ThemeTaskStatusVisualConfig>,
    pub time_tracking: Option<ThemeTimeTrackingVisualConfig>,
    pub horizontal_rule: Option<ThemeHorizontalRuleConfig>,
    pub callouts: Option<ThemeCalloutsConfig>,
    pub parent_focus_connector: Option<ThemeParentFocusConnectorConfig>,
}

impl ThemeVisualConfig {
    fn apply_to(&self, visual: &mut VisualConfig) {
        if let Some(text_color) = &self.text_color {
            visual.text_color = text_color.as_ref().map(ThemeColor::as_color);
        }
        if let Some(selection_bg) = self.selection_bg {
            visual.selection_bg = selection_bg.as_color();
        }
        if let Some(split_view) = &self.split_view {
            split_view.apply_to(&mut visual.split_view);
        }
        if let Some(info_boxes) = &self.info_boxes {
            info_boxes.apply_to(&mut visual.info_boxes);
        }
        if let Some(links) = &self.links {
            links.apply_to(&mut visual.links);
        }
        if let Some(tags) = &self.tags {
            tags.apply_to(&mut visual.tags);
        }
        if let Some(date_header) = &self.date_header {
            date_header.apply_to(&mut visual.date_header);
        }
        if let Some(page_header) = &self.page_header {
            page_header.apply_to(&mut visual.page_header);
        }
        if let Some(heading) = &self.heading {
            heading.apply_to(&mut visual.heading);
        }
        if let Some(code_block) = &self.code_block {
            code_block.apply_to(&mut visual.code_block);
        }
        if let Some(table) = &self.table {
            table.apply_to(&mut visual.table);
        }
        if let Some(overlays) = &self.overlays {
            overlays.apply_to(&mut visual.overlays);
        }
        if let Some(inline_code) = &self.inline_code {
            inline_code.apply_to(&mut visual.inline_code);
        }
        if let Some(task_status) = &self.task_status {
            task_status.apply_to(&mut visual.task_status);
        }
        if let Some(time_tracking) = &self.time_tracking {
            time_tracking.apply_to(&mut visual.time_tracking);
        }
        if let Some(horizontal_rule) = &self.horizontal_rule {
            horizontal_rule.apply_to(&mut visual.horizontal_rule);
        }
        if let Some(callouts) = &self.callouts {
            callouts.apply_to(&mut visual.callouts);
        }
        if let Some(parent_focus_connector) = &self.parent_focus_connector {
            parent_focus_connector.apply_to(&mut visual.parent_focus_connector);
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeSplitViewConfig {
    pub focus_indicator_color: Option<Option<ThemeColor>>,
}

impl ThemeSplitViewConfig {
    fn apply_to(&self, split_view: &mut super::SplitViewVisualConfig) {
        if let Some(focus_indicator_color) = &self.focus_indicator_color {
            split_view.focus_indicator_color =
                focus_indicator_color.as_ref().map(ThemeColor::as_color);
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeInfoBoxesConfig {
    pub link_target: Option<ThemeLinkTargetInfoBoxConfig>,
}

impl ThemeInfoBoxesConfig {
    fn apply_to(&self, info_boxes: &mut super::InfoBoxesConfig) {
        if let Some(link_target) = &self.link_target {
            link_target.apply_to(&mut info_boxes.link_target);
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeLinkTargetInfoBoxConfig {
    pub color: Option<ThemeColor>,
}

impl ThemeLinkTargetInfoBoxConfig {
    fn apply_to(&self, link_target: &mut super::LinkTargetInfoBoxConfig) {
        if let Some(color) = self.color {
            link_target.color = color.as_color();
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeLinksConfig {
    pub page: Option<ThemeLinkStyleConfig>,
    pub block_ref: Option<ThemeLinkStyleConfig>,
    pub external: Option<ThemeLinkStyleConfig>,
}

impl ThemeLinksConfig {
    fn apply_to(&self, links: &mut super::LinkStylesConfig) {
        if let Some(page) = &self.page {
            page.apply_to_page(&mut links.page);
        }
        if let Some(block_ref) = &self.block_ref {
            block_ref.apply_to_block_ref(&mut links.block_ref);
        }
        if let Some(external) = &self.external {
            external.apply_to_external(&mut links.external);
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeLinkStyleConfig {
    pub color: Option<ThemeColor>,
}

impl ThemeLinkStyleConfig {
    fn apply_to_page(&self, link_style: &mut super::PageLinkStyleConfig) {
        if let Some(color) = self.color {
            link_style.color = color.as_color();
        }
    }

    fn apply_to_block_ref(&self, link_style: &mut super::BlockRefLinkStyleConfig) {
        if let Some(color) = self.color {
            link_style.color = color.as_color();
        }
    }

    fn apply_to_external(&self, link_style: &mut super::ExternalLinkStyleConfig) {
        if let Some(color) = self.color {
            link_style.color = color.as_color();
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeTagStyleConfig {
    pub color: Option<ThemeColor>,
}

impl ThemeTagStyleConfig {
    fn apply_to(&self, tag_style: &mut super::TagStyleConfig) {
        if let Some(color) = self.color {
            tag_style.color = color.as_color();
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeDateHeaderConfig {
    pub foreground_color: Option<ThemeColorSpec>,
    pub background_color: Option<Option<ThemeColorSpec>>,
    pub separator_color: Option<Option<ThemeColorSpec>>,
}

impl ThemeDateHeaderConfig {
    fn apply_to(&self, date_header: &mut super::DateHeaderConfig) {
        if let Some(foreground_color) = self.foreground_color {
            date_header.foreground_color = foreground_color.to_date_header_color();
        }
        if let Some(background_color) = &self.background_color {
            date_header.background_color = background_color
                .as_ref()
                .copied()
                .map(ThemeColorSpec::to_date_header_color);
        }
        if let Some(separator_color) = &self.separator_color {
            date_header.separator_color = separator_color
                .as_ref()
                .copied()
                .map(ThemeColorSpec::to_date_header_color);
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemePageHeaderConfig {
    pub foreground_color: Option<ThemeColorSpec>,
    pub background_color: Option<Option<ThemeColorSpec>>,
    pub separator_color: Option<Option<ThemeColorSpec>>,
}

impl ThemePageHeaderConfig {
    fn apply_to(&self, page_header: &mut super::PageHeaderConfig) {
        if let Some(foreground_color) = self.foreground_color {
            page_header.foreground_color = foreground_color.to_page_header_color();
        }
        if let Some(background_color) = &self.background_color {
            page_header.background_color = background_color
                .as_ref()
                .copied()
                .map(ThemeColorSpec::to_page_header_color);
        }
        if let Some(separator_color) = &self.separator_color {
            page_header.separator_color = separator_color
                .as_ref()
                .copied()
                .map(ThemeColorSpec::to_page_header_color);
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeHeadingLevelsConfig {
    pub h1: Option<ThemeHeadingConfig>,
    pub h2: Option<ThemeHeadingConfig>,
    pub h3: Option<ThemeHeadingConfig>,
    pub h4: Option<ThemeHeadingConfig>,
}

impl ThemeHeadingLevelsConfig {
    fn apply_to(&self, heading: &mut super::HeadingLevelsConfig) {
        if let Some(h1) = &self.h1 {
            h1.apply_to(&mut heading.h1);
        }
        if let Some(h2) = &self.h2 {
            h2.apply_to(&mut heading.h2);
        }
        if let Some(h3) = &self.h3 {
            h3.apply_to(&mut heading.h3);
        }
        if let Some(h4) = &self.h4 {
            h4.apply_to(&mut heading.h4);
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeHeadingConfig {
    pub color: Option<ThemeColorSpec>,
    pub separator_above: Option<ThemeSeparatorConfig>,
    pub separator_below: Option<ThemeSeparatorConfig>,
}

impl ThemeHeadingConfig {
    fn apply_to(&self, heading: &mut super::HeadingConfig) {
        if let Some(color) = self.color {
            heading.color = color.to_heading_color();
        }
        if let Some(separator_above) = &self.separator_above {
            separator_above.apply_to(&mut heading.separator_above);
        }
        if let Some(separator_below) = &self.separator_below {
            separator_below.apply_to(&mut heading.separator_below);
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeSeparatorConfig {
    pub color: Option<Option<ThemeColorSpec>>,
}

impl ThemeSeparatorConfig {
    fn apply_to(&self, separator: &mut super::SeparatorConfig) {
        if let Some(color) = &self.color {
            separator.color = color
                .as_ref()
                .copied()
                .map(ThemeColorSpec::to_heading_color);
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeCodeBlockConfig {
    pub background_color: Option<Option<ThemeColor>>,
    pub border_color: Option<Option<ThemeColor>>,
}

impl ThemeCodeBlockConfig {
    fn apply_to(&self, code_block: &mut super::CodeBlockConfig) {
        if let Some(background_color) = &self.background_color {
            code_block.background_color = background_color.as_ref().map(ThemeColor::as_color);
        }
        if let Some(border_color) = &self.border_color {
            code_block.border_color = border_color.as_ref().map(ThemeColor::as_color);
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeTableConfig {
    pub border_color: Option<Option<ThemeColor>>,
    pub header_foreground: Option<Option<ThemeColor>>,
    pub header_background: Option<Option<ThemeColor>>,
    pub zebra_background: Option<Option<ThemeColor>>,
}

impl ThemeTableConfig {
    fn apply_to(&self, table: &mut super::TableConfig) {
        if let Some(border_color) = &self.border_color {
            table.border_color = border_color.as_ref().map(ThemeColor::as_color);
        }
        if let Some(header_foreground) = &self.header_foreground {
            table.header_foreground = header_foreground.as_ref().map(ThemeColor::as_color);
        }
        if let Some(header_background) = &self.header_background {
            table.header_background = header_background.as_ref().map(ThemeColor::as_color);
        }
        if let Some(zebra_background) = &self.zebra_background {
            table.zebra_background = zebra_background.as_ref().map(ThemeColor::as_color);
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeOverlayFrameConfig {
    pub border_color: Option<Option<ThemeColor>>,
    pub title_color: Option<Option<ThemeColor>>,
    pub muted_text_color: Option<Option<ThemeColor>>,
    pub focus_color: Option<Option<ThemeColor>>,
    pub selection_foreground_color: Option<Option<ThemeColor>>,
    pub selection_background_color: Option<Option<ThemeColor>>,
    pub error_color: Option<Option<ThemeColor>>,
}

impl ThemeOverlayFrameConfig {
    fn apply_to(&self, overlays: &mut super::OverlayFrameConfig) {
        if let Some(border_color) = &self.border_color {
            overlays.border_color = border_color.as_ref().map(ThemeColor::as_color);
        }
        if let Some(title_color) = &self.title_color {
            overlays.title_color = title_color.as_ref().map(ThemeColor::as_color);
        }
        if let Some(muted_text_color) = &self.muted_text_color {
            overlays.muted_text_color = muted_text_color.as_ref().map(ThemeColor::as_color);
        }
        if let Some(focus_color) = &self.focus_color {
            overlays.focus_color = focus_color.as_ref().map(ThemeColor::as_color);
        }
        if let Some(selection_foreground_color) = &self.selection_foreground_color {
            overlays.selection_foreground_color = selection_foreground_color
                .as_ref()
                .map(ThemeColor::as_color);
        }
        if let Some(selection_background_color) = &self.selection_background_color {
            overlays.selection_background_color = selection_background_color
                .as_ref()
                .map(ThemeColor::as_color);
        }
        if let Some(error_color) = &self.error_color {
            overlays.error_color = error_color.as_ref().map(ThemeColor::as_color);
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeInlineCodeConfig {
    pub background_color: Option<Option<ThemeColor>>,
    pub foreground_color: Option<Option<ThemeColor>>,
}

impl ThemeInlineCodeConfig {
    fn apply_to(&self, inline_code: &mut super::InlineCodeConfig) {
        if let Some(background_color) = &self.background_color {
            inline_code.background_color = background_color.as_ref().map(ThemeColor::as_color);
        }
        if let Some(foreground_color) = &self.foreground_color {
            inline_code.foreground_color = foreground_color.as_ref().map(ThemeColor::as_color);
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeTimeTrackingVisualConfig {
    pub running_color: Option<ThemeColorSpec>,
    pub paused_color: Option<ThemeColorSpec>,
}

impl ThemeTimeTrackingVisualConfig {
    fn apply_to(&self, config: &mut super::TimeTrackingVisualConfig) {
        if let Some(color) = self.running_color {
            config.running_color = color.to_theme_color().as_color();
        }
        if let Some(color) = self.paused_color {
            config.paused_color = color.to_theme_color().as_color();
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeTaskStatusVisualConfig {
    pub todo: Option<ThemeTaskStatusStyleConfig>,
    pub doing: Option<ThemeTaskStatusStyleConfig>,
    pub done: Option<ThemeTaskStatusStyleConfig>,
}

impl ThemeTaskStatusVisualConfig {
    fn apply_to(&self, task_status: &mut super::TaskStatusVisualConfig) {
        if let Some(todo) = &self.todo {
            todo.apply_to(&mut task_status.todo);
        }
        if let Some(doing) = &self.doing {
            doing.apply_to(&mut task_status.doing);
        }
        if let Some(done) = &self.done {
            done.apply_to(&mut task_status.done);
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeTaskStatusStyleConfig {
    pub keyword_color: Option<ThemeColorSpec>,
    pub text_color: Option<ThemeColorSpec>,
}

impl ThemeTaskStatusStyleConfig {
    fn apply_to(&self, task_status: &mut super::TaskStatusStyleConfig) {
        if let Some(keyword_color) = self.keyword_color {
            task_status.keyword_color = keyword_color.to_task_status_color();
        }
        if let Some(text_color) = self.text_color {
            task_status.text_color = text_color.to_task_status_color();
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeHorizontalRuleConfig {
    pub color: Option<ThemeColorSpec>,
}

impl ThemeHorizontalRuleConfig {
    fn apply_to(&self, horizontal_rule: &mut super::HorizontalRuleConfig) {
        if let Some(color) = self.color {
            horizontal_rule.color = color.to_horizontal_rule_color();
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeCalloutsConfig {
    pub note: Option<ThemeCalloutConfig>,
    pub tip: Option<ThemeCalloutConfig>,
    pub important: Option<ThemeCalloutConfig>,
    pub warning: Option<ThemeCalloutConfig>,
    pub caution: Option<ThemeCalloutConfig>,
}

impl ThemeCalloutsConfig {
    fn apply_to(&self, callouts: &mut super::CalloutsConfig) {
        let kinds = [
            (&self.note, &mut callouts.note),
            (&self.tip, &mut callouts.tip),
            (&self.important, &mut callouts.important),
            (&self.warning, &mut callouts.warning),
            (&self.caution, &mut callouts.caution),
        ];
        for (theme, config) in kinds {
            if let Some(theme) = theme {
                theme.apply_to(config);
            }
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeCalloutConfig {
    pub color: Option<ThemeColor>,
    pub text_color: Option<ThemeColor>,
}

impl ThemeCalloutConfig {
    fn apply_to(&self, callout: &mut super::CalloutConfig) {
        if let Some(color) = self.color {
            callout.color = color.as_color();
        }
        if let Some(text_color) = self.text_color {
            // "Default" means the normal text colour, as in config.toml.
            callout.text_color = match text_color {
                ThemeColor::Default => None,
                other => Some(other.as_color()),
            };
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeParentFocusConnectorConfig {
    pub color: Option<ThemeColor>,
}

impl ThemeParentFocusConnectorConfig {
    fn apply_to(&self, connector: &mut super::ParentFocusConnectorConfig) {
        if let Some(color) = self.color {
            connector.color = color.as_color();
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeColor {
    Default,
    Named(Color),
    Rgb(u8, u8, u8),
}

impl ThemeColor {
    fn as_color(&self) -> Color {
        match self {
            ThemeColor::Default => Color::Reset,
            ThemeColor::Named(color) => *color,
            ThemeColor::Rgb(r, g, b) => Color::Rgb(*r, *g, *b),
        }
    }
}

impl Serialize for ThemeColor {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        match self {
            ThemeColor::Default => serializer.serialize_str("Default"),
            ThemeColor::Named(color) => serializer.serialize_str(match color {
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
                Color::Reset => "Reset",
                Color::Rgb(_, _, _) | Color::Indexed(_) => {
                    return Err(serde::ser::Error::custom(
                        "unsupported named theme color serialization",
                    ));
                }
            }),
            ThemeColor::Rgb(r, g, b) => [*r, *g, *b].serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for ThemeColor {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        ThemeColorSpec::deserialize(deserializer).map(ThemeColorSpec::to_theme_color)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeColorSpec {
    Default,
    Named(Color),
    Rgb(u8, u8, u8),
}

impl ThemeColorSpec {
    fn to_theme_color(self) -> ThemeColor {
        match self {
            ThemeColorSpec::Default => ThemeColor::Default,
            ThemeColorSpec::Named(color) => ThemeColor::Named(color),
            ThemeColorSpec::Rgb(r, g, b) => ThemeColor::Rgb(r, g, b),
        }
    }

    fn to_date_header_color(self) -> DateHeaderColor {
        match self {
            ThemeColorSpec::Default => DateHeaderColor::Default,
            ThemeColorSpec::Named(color) => DateHeaderColor::Named(color),
            ThemeColorSpec::Rgb(r, g, b) => DateHeaderColor::Rgb(r, g, b),
        }
    }

    fn to_page_header_color(self) -> PageHeaderColor {
        match self {
            ThemeColorSpec::Default => PageHeaderColor::Default,
            ThemeColorSpec::Named(color) => PageHeaderColor::Named(color),
            ThemeColorSpec::Rgb(r, g, b) => PageHeaderColor::Rgb(r, g, b),
        }
    }

    fn to_heading_color(self) -> HeadingColor {
        match self {
            ThemeColorSpec::Default => HeadingColor::Default,
            ThemeColorSpec::Named(color) => HeadingColor::Named(color),
            ThemeColorSpec::Rgb(r, g, b) => HeadingColor::Rgb(r, g, b),
        }
    }

    fn to_task_status_color(self) -> super::TaskStatusColor {
        match self {
            ThemeColorSpec::Default => super::TaskStatusColor::Default,
            ThemeColorSpec::Named(color) => super::TaskStatusColor::Named(color),
            ThemeColorSpec::Rgb(r, g, b) => super::TaskStatusColor::Rgb(r, g, b),
        }
    }

    fn to_horizontal_rule_color(self) -> HorizontalRuleColor {
        match self {
            ThemeColorSpec::Default => HorizontalRuleColor::Default,
            ThemeColorSpec::Named(color) => HorizontalRuleColor::Named(color),
            ThemeColorSpec::Rgb(r, g, b) => HorizontalRuleColor::Rgb(r, g, b),
        }
    }
}

impl<'de> Deserialize<'de> for ThemeColorSpec {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        use serde::de::{self, SeqAccess, Visitor};
        use std::fmt;

        struct ThemeColorVisitor;

        impl<'de> Visitor<'de> for ThemeColorVisitor {
            type Value = ThemeColorSpec;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("\"Default\", a named color, or an RGB array [r, g, b]")
            }

            fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                if value.eq_ignore_ascii_case("default") {
                    return Ok(ThemeColorSpec::Default);
                }

                if let Some(color) = color_parsing::parse_named_color(value) {
                    return Ok(ThemeColorSpec::Named(color));
                }

                Err(de::Error::custom(format!(
                    "unknown color '{value}', expected Default, a named color, or [r, g, b]"
                )))
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
            where
                A: SeqAccess<'de>,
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
                Ok(ThemeColorSpec::Rgb(r, g, b))
            }
        }

        deserializer.deserialize_any(ThemeColorVisitor)
    }
}
