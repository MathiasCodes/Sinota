//! Task cockpit Task column text (`spec/180-task-cockpit.md` §3.4).
//!
//! The cockpit renders a task's source block through the ordinary block
//! renderer, but without its leading status keyword and without the valid,
//! unambiguous `due::`/`priority::` lines, which have their own columns.
//! The derived text is presentation-only: it is computed from the current
//! block text and cached under [`RenderTextVariant::TaskCockpit`], so it never
//! serves, or is served from, ordinary page, stream or backlink rendering.
//! The compact layout for narrow viewports keeps the status keyword and is
//! cached under [`RenderTextVariant::TaskCockpitCompact`].

use crate::core::cache::RenderTextVariant;
use crate::core::document::BlockId;
use crate::core::format::{DisplayMapping, TimeTracking, TimeTrackingState, parse_task_metadata};
use crate::ui::renderer::types::VisualRow;

use super::ViewportRenderer;

impl<'a> ViewportRenderer<'a> {
    /// Render one cockpit task row's source block in the given cockpit text
    /// `variant`: as Task column text, or as compact-layout text that keeps
    /// the status keyword.
    ///
    /// Rows keep the original source block identity, so selection and source
    /// navigation target the real block.
    pub(super) fn render_cockpit_task_block(
        &mut self,
        block_id: &BlockId,
        variant: RenderTextVariant,
    ) -> Vec<VisualRow> {
        debug_assert!(variant.is_task_cockpit());
        let previous = std::mem::replace(&mut self.text_variant, variant);
        let rows = self.render_single_block(block_id);
        self.text_variant = previous;
        rows
    }
}

/// Source text for the cockpit Task column: the block text without its
/// effective task property lines. The status keyword stays in the source text
/// so block-level recognition (headings, rules, queries, task status) is the
/// same as in ordinary rendering; [`strip_display_prefix`] hides it from the
/// display text afterwards.
pub(super) fn cockpit_task_source_text(text: &str, now: chrono::DateTime<chrono::Utc>) -> String {
    let Some(metadata) = parse_task_metadata(text) else {
        return text.to_string();
    };
    let mut hidden: Vec<usize> = metadata.effective_property_lines().collect();
    let tracking = TimeTracking::parse(text);
    if matches!(tracking.evaluate(now), TimeTrackingState::Valid { .. }) {
        hidden.extend(tracking.intervals.iter().map(|interval| interval.line));
    }
    if hidden.is_empty() {
        return text.to_string();
    }
    // `str::lines` and `split('\n')` agree on the index of every logical line.
    text.split('\n')
        .enumerate()
        .filter(|(index, _)| !hidden.contains(index))
        .map(|(_, line)| line)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Remove the display text of the raw prefix `[0, raw_prefix_len)` (the status
/// keyword and its separating space) from a display mapping, keeping raw
/// offsets unchanged.
pub(super) fn strip_display_prefix(mapping: &mut DisplayMapping, raw_prefix_len: usize) {
    let Some(&cut) = mapping.raw_to_display.get(raw_prefix_len) else {
        return;
    };
    if cut == 0
        || cut > mapping.display_text.len()
        || !mapping.display_text.is_char_boundary(cut)
        || cut > mapping.display_to_raw.len()
    {
        return;
    }

    mapping.display_text.drain(..cut);
    mapping.display_to_raw.drain(..cut);
    for display in &mut mapping.raw_to_display {
        *display = display.saturating_sub(cut);
    }
    mapping.display_spans.retain_mut(|span| {
        if span.end <= cut {
            return false;
        }
        span.start = span.start.max(cut) - cut;
        span.end -= cut;
        true
    });
    mapping.display_images.retain_mut(|image| {
        // An empty-alt image is a zero-width anchor; keep one that sits
        // exactly at the cut, where the task text starts.
        let zero_width_at_cut = image.start == cut && image.end == cut;
        if image.end < cut || (image.end == cut && !zero_width_at_cut) {
            return false;
        }
        image.start = image.start.max(cut) - cut;
        image.end -= cut;
        true
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixed_now() -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::parse_from_rfc3339("2026-10-26T10:00:00Z")
            .unwrap()
            .to_utc()
    }

    #[test]
    fn source_text_hides_only_effective_property_lines() {
        assert_eq!(
            cockpit_task_source_text(
                "TODO x\nnote:: keep\ndue:: 2026-10-27\npriority:: normal\ntail",
                fixed_now(),
            ),
            "TODO x\nnote:: keep\ntail"
        );
        assert_eq!(
            cockpit_task_source_text("TODO x\ndue:: 2026-02-30\npriority:: high", fixed_now()),
            "TODO x\ndue:: 2026-02-30"
        );
        assert_eq!(
            cockpit_task_source_text(
                "TODO x\ndue::2026-10-27\npriority:: high\npriority:: low",
                fixed_now()
            ),
            "TODO x\ndue::2026-10-27\npriority:: high\npriority:: low"
        );
        assert_eq!(
            cockpit_task_source_text("plain\ndue:: 2026-10-27", fixed_now()),
            "plain\ndue:: 2026-10-27"
        );
    }

    #[test]
    fn source_text_hides_only_consistent_time_lines() {
        let valid = "DOING work\ntime:: 2020-01-01T09:00:00+00:00 / 2020-01-01T10:00:00+00:00";
        assert_eq!(cockpit_task_source_text(valid, fixed_now()), "DOING work");
        for invalid in [
            "DOING work\ntime:: broken",
            "TODO work\ntime:: 2020-01-01T09:00:00+00:00",
            "DOING work\ntime:: 2999-01-01T09:00:00+00:00",
            "DONE work\ntime:: 2020-01-01T09:00:00+00:00 / 2020-01-01T10:00:00+00:00\ntime:: 2020-01-01T09:30:00+00:00 / 2020-01-01T11:00:00+00:00",
        ] {
            assert!(
                cockpit_task_source_text(invalid, fixed_now()).contains("time::"),
                "{invalid}"
            );
        }
    }

    fn stripped_mapping(text: &str) -> DisplayMapping {
        let parsed =
            crate::core::format::parse_block_format(BlockId::new(), 0, text, &Default::default());
        let content_start = parsed.task_status.expect("task fixture").content_start;
        let mut mapping = crate::core::format::build_display_mapping(text, &parsed, None, false);
        strip_display_prefix(&mut mapping, content_start);
        mapping
    }

    #[test]
    fn stripping_the_keyword_keeps_an_empty_alt_image_anchor_at_the_cut() {
        let mapping = stripped_mapping("TODO ![](x.png) rest");
        assert!(!mapping.display_text.starts_with("TODO"));
        assert_eq!(mapping.display_images.len(), 1, "{mapping:?}");
        let image = &mapping.display_images[0];
        assert_eq!((image.start, image.end), (0, 0));
        assert_eq!(image.target, "x.png");
    }

    #[test]
    fn stripping_the_keyword_shifts_images_and_spans_into_task_text() {
        let mapping = stripped_mapping("DOING **bold** ![alt](y.png)");
        assert!(mapping.display_text.starts_with("bold"), "{mapping:?}");
        assert!(mapping.display_spans.iter().any(|span| span.start == 0));
        assert_eq!(mapping.display_images.len(), 1);
        let image = &mapping.display_images[0];
        assert!(image.start < image.end);
        assert!(mapping.display_text[image.start..image.end].contains("alt"));
    }
}
