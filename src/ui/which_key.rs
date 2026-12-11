//! Immutable presentation model for Which-Key pending candidates.
//!
//! The runtime matcher supplies an already-effective pending snapshot. This module
//! only groups and labels its immediate continuations; it does not match keys or
//! own pending state.

use std::collections::{BTreeMap, BTreeSet};

use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::Style,
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph, Widget},
};
use unicode_width::UnicodeWidthStr;

use crate::core::config::{AppConfig, BorderStyle};
use crate::ui::input::{NormalizedKey, canonical_keymap_identity, format_key_for_keymap};
use crate::ui::keymap_config::{NamespaceId, command_registry_entry, command_registry_namespaces};

/// Matcher-owned, immutable input to the Which-Key presentation model.
#[derive(Debug, Clone)]
pub(crate) struct EffectivePendingSnapshot {
    prefix: Vec<NormalizedKey>,
    candidates: Vec<EffectivePendingCandidate>,
}

impl EffectivePendingSnapshot {
    pub(crate) fn new(
        prefix: Vec<NormalizedKey>,
        candidates: Vec<EffectivePendingCandidate>,
    ) -> Self {
        Self { prefix, candidates }
    }

    pub(crate) fn prefix(&self) -> &[NormalizedKey] {
        &self.prefix
    }

    pub(crate) fn candidates(&self) -> &[EffectivePendingCandidate] {
        &self.candidates
    }
}

/// An immediately valid continuation supplied by the effective matcher.
#[derive(Debug, Clone)]
pub(crate) struct EffectivePendingCandidate {
    next_key: NormalizedKey,
    command_id: String,
}

impl EffectivePendingCandidate {
    pub(crate) fn new(next_key: NormalizedKey, command_id: String) -> Self {
        Self {
            next_key,
            command_id,
        }
    }

    pub(crate) fn next_key(&self) -> &NormalizedKey {
        &self.next_key
    }

    pub(crate) fn command_id(&self) -> &str {
        &self.command_id
    }
}

/// Localized, deduplicated continuation displayed by Which-Key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WhichKeyCandidate {
    pub key: String,
    pub label: String,
}

/// Presentation model for one immutable effective-pending snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WhichKeyModel {
    candidates: Vec<WhichKeyCandidate>,
}

impl WhichKeyModel {
    pub(crate) fn from_snapshot(snapshot: &EffectivePendingSnapshot, locale: &str) -> Self {
        let mut grouped: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

        for candidate in snapshot.candidates() {
            let canonical_key = canonical_keymap_identity(&candidate.next_key, true);
            let token = format_key_for_keymap(&canonical_key);
            let command_ids = grouped.entry(token).or_default();
            command_ids.insert(candidate.command_id.clone());
        }

        let candidates = grouped
            .into_iter()
            .map(|(key, command_ids)| WhichKeyCandidate {
                key,
                label: candidate_label(&command_ids, locale),
            })
            .collect();

        Self { candidates }
    }

    pub(crate) fn candidates(&self) -> &[WhichKeyCandidate] {
        &self.candidates
    }

    pub(crate) fn layout(&self, candidate_capacity: usize, locale: &str) -> WhichKeyLayout {
        let visible_count = self.candidates.len().min(candidate_capacity);
        let omitted_count = self.candidates.len() - visible_count;

        WhichKeyLayout {
            candidates: self.candidates[..visible_count].to_vec(),
            overflow: (omitted_count > 0).then(|| WhichKeyOverflow {
                omitted_count,
                label: rust_i18n::t!(
                    "dialogs.which_key.overflow",
                    locale = locale,
                    count = omitted_count
                )
                .to_string(),
            }),
        }
    }
}

/// Non-focusable viewport overlay for the current effective pending sequence.
pub(crate) struct WhichKeyOverlay<'a> {
    snapshot: &'a EffectivePendingSnapshot,
    config: &'a AppConfig,
}

impl<'a> WhichKeyOverlay<'a> {
    pub(crate) fn new(snapshot: &'a EffectivePendingSnapshot, config: &'a AppConfig) -> Self {
        Self { snapshot, config }
    }

    /// Returns the anchored overlay rectangle, or `None` when no candidate row
    /// can fit above the status bar.
    pub(crate) fn rect(&self, viewport_area: Rect) -> Option<Rect> {
        let usable_rows = viewport_area.height.saturating_sub(2);
        if usable_rows == 0 || viewport_area.width < 3 {
            return None;
        }

        let layout = self.layout(
            viewport_area.width.saturating_sub(2) as usize,
            usable_rows as usize,
        )?;
        let content_width = layout
            .candidates
            .iter()
            .map(candidate_width)
            .chain(
                layout
                    .overflow
                    .iter()
                    .map(|overflow| display_width(&overflow.label)),
            )
            .max()
            .unwrap_or(1)
            .max(display_width(&format_prefix(self.snapshot)));
        let width = (content_width as u16)
            .saturating_add(2)
            .clamp(3, viewport_area.width);
        let height = (layout.candidates.len() + usize::from(layout.overflow.is_some()) + 2) as u16;

        Some(Rect::new(
            viewport_area.x,
            viewport_area.y + viewport_area.height - height,
            width,
            height,
        ))
    }

    fn layout(&self, content_width: usize, usable_rows: usize) -> Option<WhichKeyLayout> {
        let locale = self.config.locale.language.as_str();
        let model = WhichKeyModel::from_snapshot(self.snapshot, locale);
        let horizontally_visible: Vec<WhichKeyCandidate> = model
            .candidates()
            .iter()
            .filter(|candidate| candidate_width(candidate) <= content_width)
            .cloned()
            .collect();
        let horizontal_omissions = model.candidates().len() - horizontally_visible.len();
        let requires_overflow =
            horizontal_omissions > 0 || horizontally_visible.len() > usable_rows;
        let candidate_capacity = if requires_overflow {
            usable_rows.saturating_sub(1)
        } else {
            usable_rows
        };
        let visible_count = horizontally_visible.len().min(candidate_capacity);
        let omitted_count = model.candidates().len() - visible_count;
        let overflow = (omitted_count > 0).then(|| WhichKeyOverflow {
            omitted_count,
            label: rust_i18n::t!(
                "dialogs.which_key.overflow",
                locale = locale,
                count = omitted_count
            )
            .to_string(),
        });

        if let Some(overflow) = &overflow
            && display_width(&overflow.label) > content_width
        {
            return None;
        }

        Some(WhichKeyLayout {
            candidates: horizontally_visible[..visible_count].to_vec(),
            overflow,
        })
    }
}

impl Widget for WhichKeyOverlay<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let Some(rect) = self.rect(area) else {
            return;
        };
        let usable_rows = rect.height as usize - 2;
        let layout = self
            .layout(rect.width.saturating_sub(2) as usize, usable_rows)
            .expect("overlay rectangle requires a renderable layout");
        let mut lines: Vec<Line> = layout
            .candidates
            .into_iter()
            .map(|candidate| {
                Line::from(vec![
                    Span::raw(candidate.key),
                    Span::raw("  "),
                    Span::raw(candidate.label),
                ])
            })
            .collect();
        if let Some(overflow) = layout.overflow {
            lines.push(Line::from(overflow.label));
        }

        let widget = Paragraph::new(lines)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_set(overlay_border_set(self.config))
                    .border_style(overlay_border_style(self.config))
                    .title(overlay_title_line(
                        self.config,
                        format_prefix(self.snapshot),
                    )),
            )
            .style(overlay_text_style(self.config));
        Clear.render(rect, buf);
        widget.render(rect, buf);
    }
}

fn candidate_width(candidate: &WhichKeyCandidate) -> usize {
    display_width(&candidate.key) + 2 + display_width(&candidate.label)
}

fn display_width(text: &str) -> usize {
    UnicodeWidthStr::width(text)
}

fn overlay_border_set(config: &AppConfig) -> ratatui::symbols::border::Set {
    match config.visual.overlays.border_style {
        BorderStyle::None | BorderStyle::Single => ratatui::symbols::border::PLAIN,
        BorderStyle::Double => ratatui::symbols::border::DOUBLE,
        BorderStyle::Rounded => ratatui::symbols::border::ROUNDED,
    }
}

fn overlay_border_style(config: &AppConfig) -> Style {
    match config.visual.overlays.border_color {
        Some(color) => Style::default().fg(color),
        None => Style::default(),
    }
}

fn overlay_title_line(config: &AppConfig, title: String) -> Line<'static> {
    let mut style = overlay_border_style(config);
    if let Some(color) = config.visual.overlays.effective_title_color() {
        style = style.fg(color);
    }
    Line::styled(title, style)
}

fn overlay_text_style(config: &AppConfig) -> Style {
    match config.visual.effective_text_color() {
        Some(color) => Style::default().fg(color),
        None => Style::default(),
    }
}

fn format_prefix(snapshot: &EffectivePendingSnapshot) -> String {
    snapshot
        .prefix()
        .iter()
        .map(format_key_for_keymap)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Candidate rows and an optional counted overflow indicator for a bounded layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WhichKeyLayout {
    pub candidates: Vec<WhichKeyCandidate>,
    pub overflow: Option<WhichKeyOverflow>,
}

/// Localized indicator for candidates omitted by a bounded layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WhichKeyOverflow {
    pub omitted_count: usize,
    pub label: String,
}

fn candidate_label(command_ids: &BTreeSet<String>, locale: &str) -> String {
    if command_ids.len() == 1
        && let Some(command_id) = command_ids.first()
        && let Some(entry) = command_registry_entry(command_id)
    {
        return localized_registry_label(
            entry.labels.short_key,
            entry.labels.interpolation_index,
            locale,
        );
    }

    shared_namespace(command_ids)
        .and_then(|namespace| localized_namespace_label(namespace, locale))
        .unwrap_or_else(|| {
            rust_i18n::t!("dialogs.which_key.commands_fallback", locale = locale).to_string()
        })
}

fn shared_namespace(command_ids: &BTreeSet<String>) -> Option<NamespaceId> {
    let mut namespaces = command_ids.iter().map(|command_id| {
        command_registry_entry(command_id).and_then(|entry| entry.namespace_path.first().copied())
    });
    let shared = namespaces.next()??;

    namespaces
        .all(|namespace| namespace == Some(shared))
        .then_some(shared)
}

fn localized_namespace_label(namespace: NamespaceId, locale: &str) -> Option<String> {
    command_registry_namespaces()
        .iter()
        .find(|entry| entry.id == namespace)
        .map(|entry| rust_i18n::t!(entry.short_label_key, locale = locale).to_string())
}

fn localized_registry_label(key: &str, interpolation_index: Option<u8>, locale: &str) -> String {
    match interpolation_index {
        Some(index) => rust_i18n::t!(key, locale = locale, index = index).to_string(),
        None => rust_i18n::t!(key, locale = locale).to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::input::{NormalizedKeyCode, NormalizedModifiers};
    use ratatui::style::Color;

    fn candidate(key: char, command_ids: &[&str]) -> EffectivePendingCandidate {
        EffectivePendingCandidate::new(
            NormalizedKey::char(key),
            command_ids
                .first()
                .expect("test candidate has a command ID")
                .to_string(),
        )
    }

    fn buffer_text(buffer: &Buffer) -> String {
        buffer.content().iter().map(|cell| cell.symbol()).collect()
    }

    fn test_config() -> AppConfig {
        AppConfig::default()
    }

    #[test]
    fn pck8_which_key_final_buffer_renders_prefix_and_all_candidates_when_space_permits() {
        let snapshot = EffectivePendingSnapshot::new(
            vec![NormalizedKey::new(
                NormalizedKeyCode::Char('K'),
                NormalizedModifiers::ctrl(),
            )],
            vec![
                candidate('a', &["quit"]),
                candidate('b', &["open_quick_open"]),
            ],
        );
        let area = Rect::new(0, 0, 40, 8);
        let config = test_config();
        let overlay = WhichKeyOverlay::new(&snapshot, &config);
        let rect = overlay.rect(area).expect("space should produce an overlay");
        let quick_open_label = WhichKeyModel::from_snapshot(&snapshot, "en").candidates()[1]
            .label
            .clone();
        assert!(rect.x >= area.x && rect.y >= area.y);
        assert!(rect.right() <= area.right() && rect.bottom() <= area.bottom());

        let mut buffer = Buffer::empty(area);
        overlay.render(area, &mut buffer);
        let rendered = buffer_text(&buffer);
        assert!(rendered.contains("Ctrl+K"));
        assert!(rendered.contains("Quit"));
        assert!(rendered.contains(&quick_open_label));
    }

    #[test]
    fn pck8_which_key_final_buffer_stays_bounded_and_uses_counted_overflow_on_narrow_layouts() {
        let snapshot = EffectivePendingSnapshot::new(
            vec![NormalizedKey::char('g')],
            vec![
                candidate('a', &["quit"]),
                candidate('b', &["open_quick_open"]),
                candidate('c', &["open_tasks_overview"]),
            ],
        );
        let area = Rect::new(4, 3, 20, 3);
        let config = test_config();
        let overlay = WhichKeyOverlay::new(&snapshot, &config);
        let rect = overlay
            .rect(area)
            .expect("one usable row should produce overflow");
        assert!(rect.x >= area.x && rect.y >= area.y);
        assert!(rect.right() <= area.right() && rect.bottom() <= area.bottom());

        let mut buffer = Buffer::empty(area);
        overlay.render(area, &mut buffer);
        assert!(buffer_text(&buffer).contains("3 more"));
    }

    #[test]
    fn pck8_which_key_final_buffer_omits_width_clipped_candidates_with_counted_overflow() {
        let snapshot = EffectivePendingSnapshot::new(
            vec![NormalizedKey::char('g')],
            vec![
                candidate('a', &["quit"]),
                EffectivePendingCandidate::new(
                    NormalizedKey::new(
                        NormalizedKeyCode::F(12),
                        NormalizedModifiers {
                            ctrl: true,
                            alt: true,
                            shift: true,
                        },
                    ),
                    "quit".to_string(),
                ),
            ],
        );
        let area = Rect::new(3, 2, 18, 8);
        let config = test_config();
        let overlay = WhichKeyOverlay::new(&snapshot, &config);
        let model = WhichKeyModel::from_snapshot(&snapshot, "en");
        let width_limited = model
            .candidates()
            .iter()
            .find(|candidate| candidate_width(candidate) > area.width.saturating_sub(2) as usize)
            .expect("fixture includes a candidate too wide for the viewport")
            .clone();
        let rect = overlay
            .rect(area)
            .expect("overflow indicator fits the viewport");
        let layout = overlay
            .layout(
                rect.width.saturating_sub(2) as usize,
                rect.height.saturating_sub(2) as usize,
            )
            .expect("rectangle has a renderable layout");

        assert!(rect.x >= area.x && rect.y >= area.y);
        assert!(rect.right() <= area.right() && rect.bottom() <= area.bottom());
        assert_eq!(
            layout
                .overflow
                .as_ref()
                .map(|overflow| overflow.omitted_count),
            Some(1)
        );
        assert!(
            layout.candidates.iter().all(
                |candidate| candidate_width(candidate) <= rect.width.saturating_sub(2) as usize
            )
        );

        let mut buffer = Buffer::empty(area);
        overlay.render(area, &mut buffer);
        let rendered = buffer_text(&buffer);
        assert!(rendered.contains(&layout.candidates[0].label));
        assert!(!rendered.contains(&width_limited.key));
        assert!(rendered.contains(&layout.overflow.expect("overflow is present").label));
    }

    #[test]
    fn pck8_which_key_final_buffer_uses_shared_overlay_title_border_and_text_colors() {
        let snapshot = EffectivePendingSnapshot::new(
            vec![NormalizedKey::char('g')],
            vec![candidate('a', &["quit"])],
        );
        let mut config = test_config();
        config.visual.overlays.border_style = BorderStyle::Double;
        config.visual.overlays.border_color = Some(Color::Red);
        config.visual.overlays.title_color = Some(Color::Blue);
        config.visual.text_color = Some(Color::Green);
        let area = Rect::new(0, 0, 40, 8);
        let overlay = WhichKeyOverlay::new(&snapshot, &config);
        let rect = overlay.rect(area).expect("space should produce an overlay");

        let mut buffer = Buffer::empty(area);
        overlay.render(area, &mut buffer);
        assert_eq!(buffer[(rect.x, rect.y)].symbol(), "╔");
        assert_eq!(buffer[(rect.x, rect.y)].fg, Color::Red);
        let title_cell = buffer
            .content()
            .iter()
            .find(|cell| cell.symbol() == "g")
            .expect("pending-prefix title is rendered");
        assert_eq!(title_cell.fg, Color::Blue);
        let candidate_cell = buffer
            .content()
            .iter()
            .find(|cell| cell.symbol() == "Q")
            .expect("candidate label is rendered");
        assert_eq!(candidate_cell.fg, Color::Green);
    }

    #[test]
    fn pck8_which_key_final_buffer_title_uses_border_color_fallback() {
        let snapshot = EffectivePendingSnapshot::new(
            vec![NormalizedKey::char('g')],
            vec![candidate('a', &["quit"])],
        );
        let mut config = test_config();
        config.visual.overlays.border_color = Some(Color::Red);
        let area = Rect::new(0, 0, 40, 8);

        let mut buffer = Buffer::empty(area);
        WhichKeyOverlay::new(&snapshot, &config).render(area, &mut buffer);
        let title_cell = buffer
            .content()
            .iter()
            .find(|cell| cell.symbol() == "g")
            .expect("pending-prefix title is rendered");
        assert_eq!(title_cell.fg, Color::Red);
    }

    #[test]
    fn pck8_which_key_final_buffer_leaves_no_stale_cells_after_overlay_exit() {
        use ratatui::{Terminal, backend::TestBackend, widgets::Paragraph};

        let snapshot = EffectivePendingSnapshot::new(
            vec![NormalizedKey::char('g')],
            vec![candidate('a', &["quit"])],
        );
        let mut terminal =
            Terminal::new(TestBackend::new(40, 8)).expect("test terminal initializes");
        let config = test_config();

        terminal
            .draw(|frame| {
                frame.render_widget(Paragraph::new("viewport"), frame.area());
                frame.render_widget(WhichKeyOverlay::new(&snapshot, &config), frame.area());
            })
            .expect("overlay frame renders");
        assert!(buffer_text(terminal.backend().buffer()).contains("Quit"));

        terminal
            .draw(|frame| frame.render_widget(Paragraph::new("viewport"), frame.area()))
            .expect("exit frame renders");
        assert!(
            !buffer_text(terminal.backend().buffer()).contains("Quit"),
            "the next frame must clear prior Which-Key cells"
        );
    }

    #[test]
    fn pck8_which_key_final_buffer_falls_back_when_no_usable_row_exists() {
        let snapshot = EffectivePendingSnapshot::new(
            vec![NormalizedKey::char('g')],
            vec![candidate('a', &["quit"])],
        );
        assert!(
            WhichKeyOverlay::new(&snapshot, &test_config())
                .rect(Rect::new(0, 0, 20, 2))
                .is_none()
        );
    }

    #[test]
    fn pck7_which_key_candidates_are_unique_and_sorted_by_canonical_next_key() {
        let snapshot = EffectivePendingSnapshot::new(
            vec![NormalizedKey::new(
                NormalizedKeyCode::Char('K'),
                NormalizedModifiers::ctrl(),
            )],
            vec![
                candidate('z', &["quit"]),
                candidate('A', &["open_quick_open"]),
                candidate('a', &["quit"]),
            ],
        );

        let model = WhichKeyModel::from_snapshot(&snapshot, "en");

        assert_eq!(model.candidates().len(), 2);
        assert_eq!(model.candidates()[0].key, "a");
        assert_eq!(model.candidates()[1].key, "z");
        assert_eq!(snapshot.prefix().len(), 1);
    }

    #[test]
    fn pck7_which_key_shared_registry_namespace_uses_localized_label() {
        let snapshot = EffectivePendingSnapshot::new(
            Vec::new(),
            vec![
                candidate('g', &["git_commit"]),
                candidate('g', &["git_pull_rebase"]),
            ],
        );

        let model = WhichKeyModel::from_snapshot(&snapshot, "en");

        assert_eq!(
            model.candidates(),
            &[WhichKeyCandidate {
                key: "g".to_owned(),
                label: "Git".to_owned(),
            }]
        );
    }

    #[test]
    fn pck7_which_key_mixed_or_unlabelled_prefix_uses_localized_fallback() {
        let mixed = EffectivePendingSnapshot::new(
            Vec::new(),
            vec![candidate('m', &["git_commit"]), candidate('m', &["quit"])],
        );
        let unlabelled = EffectivePendingSnapshot::new(
            Vec::new(),
            vec![
                candidate('u', &["not_a_registry_command"]),
                candidate('u', &["quit"]),
            ],
        );

        assert_eq!(
            WhichKeyModel::from_snapshot(&mixed, "en").candidates()[0].label,
            "Commands …"
        );
        assert_eq!(
            WhichKeyModel::from_snapshot(&unlabelled, "en").candidates()[0].label,
            "Commands …"
        );
    }

    #[test]
    fn pck7_which_key_layout_reports_omitted_candidate_count() {
        let snapshot = EffectivePendingSnapshot::new(
            Vec::new(),
            vec![
                candidate('a', &["quit"]),
                candidate('b', &["open_quick_open"]),
                candidate('c', &["open_tasks_overview"]),
            ],
        );

        let layout = WhichKeyModel::from_snapshot(&snapshot, "en").layout(1, "en");

        assert_eq!(layout.candidates.len(), 1);
        assert_eq!(
            layout.overflow,
            Some(WhichKeyOverflow {
                omitted_count: 2,
                label: "2 more commands".to_owned(),
            })
        );
    }

    #[test]
    fn pck7_which_key_arbitrary_deeper_prefixes_need_no_prefix_specific_code() {
        let snapshot = EffectivePendingSnapshot::new(
            vec![
                NormalizedKey::char('x'),
                NormalizedKey::char('y'),
                NormalizedKey::char('z'),
                NormalizedKey::char('q'),
            ],
            vec![candidate('r', &["quit"])],
        );

        let model = WhichKeyModel::from_snapshot(&snapshot, "en");

        assert_eq!(snapshot.prefix().len(), 4);
        assert_eq!(model.candidates()[0].key, "r");
        assert_eq!(model.candidates()[0].label, "Quit");
    }

    #[test]
    fn pck7_which_key_german_localizes_namespace_fallback_and_overflow() {
        let registry_snapshot =
            EffectivePendingSnapshot::new(Vec::new(), vec![candidate('q', &["quit"])]);
        let namespace_snapshot = EffectivePendingSnapshot::new(
            Vec::new(),
            vec![
                candidate('g', &["git_commit"]),
                candidate('g', &["git_pull_rebase"]),
            ],
        );
        let fallback_snapshot = EffectivePendingSnapshot::new(
            Vec::new(),
            vec![candidate('m', &["git_commit"]), candidate('m', &["quit"])],
        );
        let overflow_snapshot = EffectivePendingSnapshot::new(
            Vec::new(),
            vec![
                candidate('a', &["quit"]),
                candidate('b', &["open_quick_open"]),
            ],
        );

        assert_eq!(
            WhichKeyModel::from_snapshot(&registry_snapshot, "de").candidates()[0].label,
            "Beenden"
        );
        assert_eq!(
            WhichKeyModel::from_snapshot(&namespace_snapshot, "de").candidates()[0].label,
            "Git"
        );
        assert_eq!(
            WhichKeyModel::from_snapshot(&fallback_snapshot, "de").candidates()[0].label,
            "Kommandos …"
        );
        assert_eq!(
            WhichKeyModel::from_snapshot(&overflow_snapshot, "de")
                .layout(1, "de")
                .overflow
                .unwrap()
                .label,
            "Weitere Befehle: 1"
        );
    }

    #[test]
    fn pck7_which_key_command_list_and_which_key_locales_preserve_sibling_mappings() {
        let expected_command_list_keys = BTreeSet::from([
            "title",
            "filter",
            "empty_section",
            "no_results",
            "section_global",
            "section_selection_mode",
            "section_edit_mode",
            "section_visual_mode",
        ]);
        let expected_which_key_keys = BTreeSet::from(["commands_fallback", "overflow"]);

        for (locale_name, source) in [
            ("en", include_str!("../../locales/en.yml")),
            ("de", include_str!("../../locales/de.yml")),
        ] {
            let locale: serde_yaml::Value =
                serde_yaml::from_str(source).expect("embedded locale is valid YAML");
            let dialogs = locale
                .get("dialogs")
                .and_then(serde_yaml::Value::as_mapping)
                .expect("locale has a dialogs mapping");
            let command_list = dialogs
                .get("command_list")
                .and_then(serde_yaml::Value::as_mapping)
                .expect("dialogs.command_list is a mapping");
            let which_key = dialogs
                .get("which_key")
                .and_then(serde_yaml::Value::as_mapping)
                .expect("dialogs.which_key is a sibling mapping");

            let command_list_keys = command_list
                .keys()
                .map(|key| key.as_str().expect("command-list key is a string"))
                .collect::<BTreeSet<_>>();
            assert_eq!(
                command_list_keys, expected_command_list_keys,
                "{locale_name}: dialogs.command_list keys differ"
            );
            for key in &expected_command_list_keys {
                assert!(
                    command_list
                        .get(*key)
                        .and_then(serde_yaml::Value::as_str)
                        .is_some(),
                    "{locale_name}: dialogs.command_list.{key} must be a string"
                );
            }

            let which_key_keys = which_key
                .keys()
                .map(|key| key.as_str().expect("which-key key is a string"))
                .collect::<BTreeSet<_>>();
            assert_eq!(
                which_key_keys, expected_which_key_keys,
                "{locale_name}: dialogs.which_key keys differ"
            );
            for key in &expected_which_key_keys {
                assert!(
                    which_key
                        .get(*key)
                        .and_then(serde_yaml::Value::as_str)
                        .is_some(),
                    "{locale_name}: dialogs.which_key.{key} must be a string"
                );
            }
        }
    }

    #[test]
    fn pck13_command_list_locale_schema_has_visual_section() {
        let expected = [
            (
                "en",
                include_str!("../../locales/en.yml"),
                [
                    ("section_global", "Global"),
                    ("section_selection_mode", "Selection mode"),
                    ("section_edit_mode", "Edit mode"),
                    ("section_visual_mode", "Visual mode"),
                ],
            ),
            (
                "de",
                include_str!("../../locales/de.yml"),
                [
                    ("section_global", "Global"),
                    ("section_selection_mode", "Selektionsmodus"),
                    ("section_edit_mode", "Editiermodus"),
                    ("section_visual_mode", "Visualmodus"),
                ],
            ),
        ];

        for (locale_name, source, section_values) in expected {
            let locale: serde_yaml::Value =
                serde_yaml::from_str(source).expect("embedded locale is valid YAML");
            let command_list = locale
                .get("dialogs")
                .and_then(|dialogs| dialogs.get("command_list"))
                .and_then(serde_yaml::Value::as_mapping)
                .expect("dialogs.command_list is a mapping");
            for (key, value) in section_values {
                assert_eq!(
                    command_list.get(key).and_then(serde_yaml::Value::as_str),
                    Some(value),
                    "{locale_name}: dialogs.command_list.{key} differs"
                );
            }
        }
    }
}
