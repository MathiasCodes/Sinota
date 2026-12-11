use super::ViewportWidget;

impl<'a> ViewportWidget<'a> {
    /// Update scroll offset based on available height
    pub fn scroll_to_cursor(&mut self, available_height: usize) {
        self.scroll_offset = crate::ui::renderer::helpers::scroll_to_cursor_generic(
            self.cursor_pos.map(|(row, _)| row),
            self.scroll_offset,
            self.rows.len(),
            available_height,
            self.config,
        );
    }

    pub fn scroll_offset(&self) -> usize {
        self.scroll_offset
    }

    /// Scroll viewport by delta rows (negative = up, positive = down).
    /// Clamps to valid range [0, max_offset].
    pub fn scroll_by(&mut self, delta: i32, available_height: usize) {
        let new_offset = if delta < 0 {
            self.scroll_offset
                .saturating_sub(delta.unsigned_abs() as usize)
        } else {
            self.scroll_offset.saturating_add(delta as usize)
        };

        let max_offset = self.rows.len().saturating_sub(available_height);
        self.scroll_offset = new_offset.min(max_offset);
    }
}
