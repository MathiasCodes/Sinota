// Test module for renderer
//
// This module organizes tests by functionality:
// - renderer_tests: Core rendering (VisualRow, ViewportRenderer, focus mode, heading spacing, markers)
// - widget_tests: Widget behavior (ViewportWidget scroll, cursor positioning, soft wrap)
// - stream_tests: Journal stream (StreamVisualRow, date headers, stream widgets, collection logic)
// - page_tests: Page view (PageVisualRow, page headers, page widgets)
// - integration_tests: Cross-cutting tests (config wiring, end-to-end scenarios)
// - integration/: UI integration tests (keymap, rendering, overlays)

#[cfg(test)]
mod autocomplete_tests;
#[cfg(test)]
mod command_list_tests;
#[cfg(test)]
mod integration;
#[cfg(test)]
mod integration_tests;
#[cfg(test)]
mod page_lifecycle_dialog_tests;
#[cfg(test)]
mod page_tests;
#[cfg(test)]
mod renderer_tests;
#[cfg(test)]
mod split_view_command_label_tests;
#[cfg(test)]
mod stream_tests;
#[cfg(test)]
mod text_input_tests;
#[cfg(test)]
mod widget_tests;
