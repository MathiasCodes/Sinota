use super::*;

impl ReplayEngine {
    pub fn execute_setup(&mut self, actions: &[SetupAction]) -> Result<(), String> {
        for action in actions {
            match action {
                SetupAction::CreateDocument => {
                    // Document already created in new()
                }
                SetupAction::CreatePage { page } => {
                    self.executor.document.get_or_create_page(page.clone());
                }
                SetupAction::OpenPage { page } => {
                    // Create page if it doesn't exist and ensure it has at least one block
                    let page_key = PageKey::from_name(page);
                    self.executor.document.get_or_create_page(page.clone());

                    // Ensure page has at least one root block
                    let page_obj = self.executor.document.get_page(&page_key).unwrap();
                    if page_obj.root_blocks.is_empty() {
                        let block_id = self.executor.document.create_block();
                        if !self
                            .executor
                            .document
                            .add_root_block_to_page(&page_key, block_id)
                        {
                            return Err(format!("Failed to add block to page '{}'", page));
                        }
                    }

                    // Open the page
                    let result = self.executor.execute(Command::OpenPageByName {
                        query: page.clone(),
                    });
                    if !result.success {
                        return Err(format!("Failed to open page '{}'", page));
                    }
                }
                SetupAction::InsertText { text } => {
                    // Insert text into the current block
                    let result = self
                        .executor
                        .execute(Command::InsertText { text: text.clone() });
                    if !result.success {
                        return Err(format!("Failed to insert text '{}'", text));
                    }

                    // Rebuild link index after inserting text (to detect page links)
                    rebuild_link_index(&mut self.executor);
                }
                SetupAction::RunCommand { command } => {
                    let mapped = match command.as_str() {
                        "SplitBlock" => Command::SplitBlock,
                        "EnterSelectionMode" => Command::EnterSelectionMode,
                        "EnterEditFromSelection" => Command::EnterEditFromSelection,
                        "SelectNextBlock" => Command::SelectNextBlock,
                        "SelectPrevBlock" => Command::SelectPrevBlock,
                        "Indent" => Command::Indent,
                        "CollapseBlock" => Command::CollapseBlock,
                        other => {
                            return Err(format!("Unsupported RunCommand '{}'", other));
                        }
                    };

                    let result = self.executor.execute(mapped);
                    if !result.success {
                        return Err(format!("Failed to run command '{}'", command));
                    }
                }
                SetupAction::CreateJournalEntry { date } => {
                    // Parse date or use today
                    let date = if let Some(date_str) = date {
                        chrono::NaiveDate::parse_from_str(date_str, "%Y-%m-%d")
                            .map_err(|e| format!("Invalid date format '{}': {}", date_str, e))?
                    } else {
                        chrono::Local::now().date_naive()
                    };
                    let result = self.executor.execute(Command::OpenJournalDate { date });
                    if !result.success {
                        return Err(format!("Failed to create journal entry for {}", date));
                    }
                }
                SetupAction::OpenJournalStream => {
                    let result = self.executor.execute(Command::ToggleJournalStream);
                    if !result.success {
                        return Err("Failed to open journal stream".to_string());
                    }
                }
            }
        }
        Ok(())
    }

    /// Execute a single event
    pub fn execute_event(&mut self, event: &Event) -> Result<(), String> {
        match event {
            Event::KeyPress { key, modifiers } => {
                self.execute_key_press(key, modifiers)?;
            }
            Event::MouseClick { x, y, modifiers } => {
                self.execute_mouse_click(*x, *y, modifiers)?;
            }
            Event::Resize { width, height } => {
                self.terminal_size = (*width, *height);
                self.executor.set_wrap_width(*width as usize);
                self.executor.handle_resize();
            }
            Event::Wait { duration_ms } => {
                thread::sleep(Duration::from_millis(*duration_ms));
            }
        }
        Ok(())
    }

    /// Execute a key press event
    fn execute_key_press(&mut self, key: &str, modifiers: &[String]) -> Result<(), String> {
        // Parse modifiers
        let mods = parse_modifiers(modifiers);

        // Parse key code
        let code = parse_key_code(key)?;

        // Create normalized key
        let normalized = NormalizedKey {
            code,
            modifiers: mods,
        };

        // Map to action
        let has_selection = self.executor.selected_block().is_some();
        let action = self.keymap.map(
            &normalized,
            self.executor.editor_mode(),
            has_selection,
            &self.executor.view_mode,
        );

        // Execute action
        match action {
            KeyAction::Command(cmd) => {
                let result = self.executor.execute(cmd);
                if !result.success {
                    return Err("Command execution failed".to_string());
                }
            }
            KeyAction::Quit => {
                return Err("Quit action not supported in replay".to_string());
            }
            KeyAction::OpenQuickOpen => {
                // QuickOpen not supported in replay yet
                return Err("QuickOpen not supported in replay".to_string());
            }
            KeyAction::OpenWorkspaceSwitcher => {
                return Err("Workspace switcher not supported in replay".to_string());
            }
            KeyAction::OpenTemplatePicker => {
                return Err("Template picker not supported in replay".to_string());
            }
            KeyAction::OpenCommandList => {
                return Err("Command list not supported in replay".to_string());
            }
            KeyAction::None => {
                // No action for this key
            }
        }

        Ok(())
    }

    /// Execute a mouse click event
    fn execute_mouse_click(
        &mut self,
        _x: u16,
        _y: u16,
        _modifiers: &[String],
    ) -> Result<(), String> {
        // Mouse click implementation would go here
        // For now, return error as not implemented
        Err("Mouse click not yet implemented in replay engine".to_string())
    }
}
