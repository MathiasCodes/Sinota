use super::*;

impl ReplayEngine {
    // ===== Rendering Support =====

    /// Render current state to buffer with cursor position
    /// Returns (buffer, cursor_position_option)
    pub(super) fn render_to_buffer(&self) -> (Buffer, Option<(u16, u16)>) {
        let area = Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1);
        let mut buffer = Buffer::empty(area);

        // Set up rendering components
        let mut wrap_cache = self.executor.wrap_cache.clone();
        let mut format_cache = FormatCache::new();
        let mut highlight_cache = SyntaxHighlightCache::new();
        let mut viewport = Viewport::default();
        // Use minimal config for predictable rendering in tests
        let mut config = VisualConfig::default();
        config.page_header.enabled = false; // Disable page header for simpler assertions
        config.page_header.separator_below = false; // Disable separator
        config.date_header.separator_above = false; // Disable date separator
        config.date_header.ascii_art_style = sinota::core::config::AsciiArtStyle::None;

        // Set viewport focus to current cursor/selected block
        match self.executor.editor_mode() {
            EditorMode::Edit { cursor, .. } => {
                viewport.set_focus(cursor.block_id);
            }
            EditorMode::Select {
                selected_block: Some(block_id),
                ..
            } => {
                viewport.set_focus(block_id);
            }
            _ => {}
        }

        // Create renderer
        // Use the executor's link_index so backlinks are rendered correctly
        let link_index = &*self.executor.link_index().borrow();
        let editor_mode = self.executor.editor_mode();
        let mut renderer = ViewportRenderer::new(
            &self.executor.document,
            &editor_mode,
            &mut wrap_cache,
            &mut format_cache,
            &mut highlight_cache,
            &mut viewport,
            self.terminal_size.0 as usize,
            &config,
            link_index,
        );

        // Build visual rows based on view mode
        let cursor_pos = match &self.executor.view_mode {
            ViewMode::SinglePage(page_key) => {
                let (page_rows, cursor_pos, _had_error) =
                    renderer.build_page_visual_rows(Some(page_key));
                let widget = PageViewportWidget::new(page_rows, cursor_pos, true, &config, 0);
                widget.render(area, &mut buffer);
                // Convert cursor position from (row, col) to (x, y) = (col, row)
                // build_page_visual_rows returns (row_index, col)
                cursor_pos.map(|(row, col)| (col as u16, row as u16))
            }
            ViewMode::JournalStream { .. } => {
                // For now, we don't support rendering JournalStream in tests
                None
            }
            ViewMode::TasksOverview { .. } => {
                let (page_rows, cursor_pos, _had_error) = renderer.build_page_visual_rows(None);
                let widget = PageViewportWidget::new(page_rows, cursor_pos, false, &config, 0);
                widget.render(area, &mut buffer);
                cursor_pos.map(|(row, col)| (col as u16, row as u16))
            }
            ViewMode::NamespaceTarget { namespace_key } => {
                let (page_rows, cursor_pos, _had_error) =
                    renderer.build_namespace_overview_visual_rows(namespace_key);
                let widget = PageViewportWidget::new(page_rows, cursor_pos, false, &config, 0);
                widget.render(area, &mut buffer);
                cursor_pos.map(|(row, col)| (col as u16, row as u16))
            }
            ViewMode::TagTarget { tag_key } => {
                let (page_rows, cursor_pos, _had_error) =
                    renderer.build_tag_overview_visual_rows(tag_key);
                let widget = PageViewportWidget::new(page_rows, cursor_pos, false, &config, 0);
                widget.render(area, &mut buffer);
                cursor_pos.map(|(row, col)| (col as u16, row as u16))
            }
            ViewMode::PropertyKeyTarget { property_key } => {
                let (page_rows, cursor_pos, _had_error) = renderer
                    .build_property_key_overview_visual_rows(
                        property_key,
                        self.executor.property_browse_row_position(),
                    );
                let widget = PageViewportWidget::new(page_rows, cursor_pos, false, &config, 0);
                widget.render(area, &mut buffer);
                cursor_pos.map(|(row, col)| (col as u16, row as u16))
            }
            ViewMode::PropertyValueTarget {
                property_key,
                property_value,
            } => {
                let (page_rows, cursor_pos, _had_error) = renderer
                    .build_property_value_overview_visual_rows(
                        property_key,
                        property_value,
                        self.executor.property_browse_row_position(),
                    );
                let widget = PageViewportWidget::new(page_rows, cursor_pos, false, &config, 0);
                widget.render(area, &mut buffer);
                cursor_pos.map(|(row, col)| (col as u16, row as u16))
            }
            // BEV-5: Full rendering implemented in BEV-5; fall back to source page rendering.
            ViewMode::BlockExcerpt { source_page, .. } => {
                let (page_rows, cursor_pos, _had_error) =
                    renderer.build_page_visual_rows(Some(source_page));
                let widget = PageViewportWidget::new(page_rows, cursor_pos, true, &config, 0);
                widget.render(area, &mut buffer);
                cursor_pos.map(|(row, col)| (col as u16, row as u16))
            }
        };

        (buffer, cursor_pos)
    }

    /// Run a complete workflow test
    pub fn run_test(&mut self, test: &WorkflowTest) -> TestResult {
        // Execute setup
        if let Err(e) = self.execute_setup(&test.setup) {
            return TestResult::fail(test.name.clone(), 0, format!("Setup failed: {}", e));
        }

        // Execute steps
        for (i, step) in test.steps.iter().enumerate() {
            match step {
                TestStep::Action(action) => {
                    if let Err(e) = self.execute_setup(std::slice::from_ref(action)) {
                        let context = extract_yaml_context(&test.source_file, i);
                        return create_failure_result(
                            test.name.clone(),
                            i,
                            format!("Action execution failed: {}", e),
                            context,
                        );
                    }
                }
                TestStep::Event { event } => {
                    if let Err(e) = self.execute_event(event) {
                        let context = extract_yaml_context(&test.source_file, i);
                        return create_failure_result(
                            test.name.clone(),
                            i,
                            format!("Event execution failed: {}", e),
                            context,
                        );
                    }
                }
                TestStep::Assert { assert } => {
                    if let Err(e) = self.verify_assertion(assert) {
                        let context = extract_yaml_context(&test.source_file, i);
                        return create_failure_result(test.name.clone(), i, e, context);
                    }
                }
            }
        }

        TestResult::pass(test.name.clone())
    }
}
