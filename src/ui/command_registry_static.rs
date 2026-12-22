// Generated once from the approved PCK-2 contract during implementation.
// This is compiled Rust data; production does not parse TOML for registry lookup.
use super::*;

pub(super) const DECLARATIONS: &[RegistryDeclaration] = &[
    RegistryDeclaration {
        id: "delete_backward",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::DeleteBackward),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.delete_backward",
            long_key: "commands.long.delete_backward",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Backspace",
            applicability: &[
                RegistryToken::new(RegistryDimension::Mode, "edit"),
                RegistryToken::new(RegistryDimension::Selection, "none"),
            ],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "delete_forward",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::DeleteForward),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.delete_forward",
            long_key: "commands.long.delete_forward",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Delete",
            applicability: &[
                RegistryToken::new(RegistryDimension::Mode, "edit"),
                RegistryToken::new(RegistryDimension::Selection, "none"),
            ],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "delete_word_backward",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::DeleteWordBackward),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.delete_word_backward",
            long_key: "commands.long.delete_word_backward",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[
            StandardSequence {
                keys: "Ctrl+Backspace",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "edit")],
            },
            StandardSequence {
                keys: "Alt+Backspace",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "edit")],
            },
        ],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "delete_word_forward",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::DeleteWordForward),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.delete_word_forward",
            long_key: "commands.long.delete_word_forward",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+Delete",
            applicability: &[RegistryToken::new(RegistryDimension::Mode, "edit")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "split_block",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::SplitBlock),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.split_block",
            long_key: "commands.long.split_block",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Enter",
            applicability: &[RegistryToken::new(RegistryDimension::Mode, "edit")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "insert_newline",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::InsertTextNewline),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.insert_hard_line_break",
            long_key: "commands.long.insert_hard_line_break",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[
            StandardSequence {
                keys: "Ctrl+J",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "edit")],
            },
            StandardSequence {
                keys: "Shift+Enter",
                applicability: &[
                    RegistryToken::new(RegistryDimension::Mode, "edit"),
                    RegistryToken::new(RegistryDimension::BestEffort, ""),
                ],
            },
        ],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "cycle_task_status",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::CycleTaskStatus),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Requires, "cycle_task_status_target"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.cycle_task_status",
            long_key: "commands.long.cycle_task_status",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+T",
            applicability: &[
                RegistryToken::new(RegistryDimension::Mode, "edit"),
                RegistryToken::new(RegistryDimension::Mode, "select"),
            ],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "indent_block",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::Indent),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Requires, "structural_guards"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.indent",
            long_key: "commands.long.indent",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Tab",
            applicability: &[
                RegistryToken::new(RegistryDimension::Mode, "edit"),
                RegistryToken::new(RegistryDimension::Mode, "select"),
                RegistryToken::new(RegistryDimension::Selection, "single"),
            ],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "outdent_block",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::Outdent),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Requires, "structural_guards"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.outdent",
            long_key: "commands.long.outdent",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Shift+Tab",
            applicability: &[
                RegistryToken::new(RegistryDimension::Mode, "edit"),
                RegistryToken::new(RegistryDimension::Mode, "select"),
                RegistryToken::new(RegistryDimension::Selection, "single"),
            ],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "move_up",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::MoveUp),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.move_up",
            long_key: "commands.long.move_up",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Up",
            applicability: &[RegistryToken::new(RegistryDimension::Mode, "edit")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "move_down",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::MoveDown),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.move_down",
            long_key: "commands.long.move_down",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Down",
            applicability: &[RegistryToken::new(RegistryDimension::Mode, "edit")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "move_left",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::MoveLeft),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.move_left",
            long_key: "commands.long.move_left",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Left",
            applicability: &[RegistryToken::new(RegistryDimension::Mode, "edit")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "move_right",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::MoveRight),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.move_right",
            long_key: "commands.long.move_right",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Right",
            applicability: &[RegistryToken::new(RegistryDimension::Mode, "edit")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "move_word_left",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::MoveWordLeft),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.move_word_left",
            long_key: "commands.long.move_word_left",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+Left",
            applicability: &[RegistryToken::new(RegistryDimension::Mode, "edit")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "move_word_right",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::MoveWordRight),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.move_word_right",
            long_key: "commands.long.move_word_right",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+Right",
            applicability: &[RegistryToken::new(RegistryDimension::Mode, "edit")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "home",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::Home),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.home",
            long_key: "commands.long.home",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Home",
            applicability: &[
                RegistryToken::new(RegistryDimension::Mode, "edit"),
                RegistryToken::new(RegistryDimension::Mode, "select"),
            ],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "end",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::End),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.end",
            long_key: "commands.long.end",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "End",
            applicability: &[
                RegistryToken::new(RegistryDimension::Mode, "edit"),
                RegistryToken::new(RegistryDimension::Mode, "select"),
            ],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "document_home",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::DocumentHome),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Mode, "visual"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.document_home",
            long_key: "commands.long.document_home",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+Home",
            applicability: &[RegistryToken::new(RegistryDimension::Surface, "ordinary")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "document_end",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::DocumentEnd),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Mode, "visual"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.document_end",
            long_key: "commands.long.document_end",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+End",
            applicability: &[RegistryToken::new(RegistryDimension::Surface, "ordinary")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "enter_selection_mode",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::EnterSelectionMode),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.enter_selection_mode",
            long_key: "commands.long.enter_selection_mode",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Esc",
            applicability: &[RegistryToken::new(RegistryDimension::Mode, "edit")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "enter_edit_from_selection",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::EnterEditFromSelection),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Selection, "some"),
            RegistryToken::new(RegistryDimension::Requires, "selectable_real_block"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.enter_edit_from_selection",
            long_key: "commands.long.enter_edit_from_selection",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Enter",
            applicability: &[
                RegistryToken::new(RegistryDimension::Mode, "select"),
                RegistryToken::new(RegistryDimension::View, "single"),
                RegistryToken::new(RegistryDimension::View, "journal"),
            ],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "open_task_source_from_selection",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::OpenTaskSourceFromSelection),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::View, "tasks_overview"),
            RegistryToken::new(RegistryDimension::Selection, "some"),
            RegistryToken::new(RegistryDimension::Requires, "task_source"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.open_task_source_from_selection",
            long_key: "commands.long.open_task_source_from_selection",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Enter",
            applicability: &[
                RegistryToken::new(RegistryDimension::Mode, "select"),
                RegistryToken::new(RegistryDimension::View, "tasks_overview"),
            ],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "clear_selection",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::ClearSelection),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.clear_selection",
            long_key: "commands.long.clear_selection",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Esc",
            applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "select_next_block",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::SelectNextBlock),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.select_next_block",
            long_key: "commands.long.select_next_block",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Down",
            applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "select_prev_block",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::SelectPrevBlock),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.select_prev_block",
            long_key: "commands.long.select_prev_block",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Up",
            applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "select_page_up",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::SelectPageUp),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.select_page_up",
            long_key: "commands.long.select_page_up",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "PageUp",
            applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "select_page_down",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::SelectPageDown),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.select_page_down",
            long_key: "commands.long.select_page_down",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "PageDown",
            applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "move_selection_up",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::MoveSelectionUp),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Selection, "some"),
            RegistryToken::new(RegistryDimension::Requires, "structural_guards"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.move_selection_up",
            long_key: "commands.long.move_selection_up",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Alt+Up",
            applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "move_selection_down",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::MoveSelectionDown),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Selection, "some"),
            RegistryToken::new(RegistryDimension::Requires, "structural_guards"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.move_selection_down",
            long_key: "commands.long.move_selection_down",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Alt+Down",
            applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "delete_selection_subtree",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::DeleteSelectionSubtree),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Selection, "some"),
            RegistryToken::new(RegistryDimension::Requires, "selected_real_block"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.delete_selection_subtree",
            long_key: "commands.long.delete_selection_subtree",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Delete",
            applicability: &[
                RegistryToken::new(RegistryDimension::Mode, "select"),
                RegistryToken::new(RegistryDimension::Selection, "single"),
            ],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "toggle_block_collapse",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::ToggleBlockCollapse),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Requires, "collapsible_block"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.toggle_block_collapse",
            long_key: "commands.long.toggle_block_collapse",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[],
        intentionally_unbound: true,
    },
    RegistryDeclaration {
        id: "collapse_block",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::CollapseBlock),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Requires, "collapsible_block"),
            RegistryToken::new(RegistryDimension::View, "single"),
            RegistryToken::new(RegistryDimension::View, "journal"),
            RegistryToken::new(RegistryDimension::View, "tasks_overview"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.collapse_block",
            long_key: "commands.long.collapse_block",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Left",
            applicability: &[
                RegistryToken::new(RegistryDimension::Mode, "select"),
                RegistryToken::new(RegistryDimension::View, "single"),
                RegistryToken::new(RegistryDimension::View, "journal"),
                RegistryToken::new(RegistryDimension::View, "tasks_overview"),
            ],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "expand_block",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::ExpandBlock),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Requires, "collapsed_block"),
            RegistryToken::new(RegistryDimension::View, "single"),
            RegistryToken::new(RegistryDimension::View, "journal"),
            RegistryToken::new(RegistryDimension::View, "tasks_overview"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.expand_block",
            long_key: "commands.long.expand_block",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Right",
            applicability: &[
                RegistryToken::new(RegistryDimension::Mode, "select"),
                RegistryToken::new(RegistryDimension::View, "single"),
                RegistryToken::new(RegistryDimension::View, "journal"),
                RegistryToken::new(RegistryDimension::View, "tasks_overview"),
            ],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "toggle_numbered_list",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::ToggleNumberedList),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Requires, "numbered_list_target"),
            RegistryToken::new(RegistryDimension::View, "single"),
            RegistryToken::new(RegistryDimension::View, "journal"),
            RegistryToken::new(RegistryDimension::View, "block_excerpt"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.toggle_numbered_list",
            long_key: "commands.long.toggle_numbered_list",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[],
        intentionally_unbound: true,
    },
    RegistryDeclaration {
        id: "extend_selection_left",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::ExtendSelectionLeft),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.extend_selection_left",
            long_key: "commands.long.extend_selection_left",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Shift+Left",
            applicability: &[RegistryToken::new(RegistryDimension::Mode, "edit")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "extend_selection_right",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::ExtendSelectionRight),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.extend_selection_right",
            long_key: "commands.long.extend_selection_right",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Shift+Right",
            applicability: &[RegistryToken::new(RegistryDimension::Mode, "edit")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "extend_selection_up",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::ExtendSelectionUp),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.extend_selection_up",
            long_key: "commands.long.extend_selection_up",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Shift+Up",
            applicability: &[RegistryToken::new(RegistryDimension::Mode, "edit")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "extend_selection_down",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::ExtendSelectionDown),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.extend_selection_down",
            long_key: "commands.long.extend_selection_down",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Shift+Down",
            applicability: &[RegistryToken::new(RegistryDimension::Mode, "edit")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "extend_selection_home",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::ExtendSelectionHome),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.extend_selection_home",
            long_key: "commands.long.extend_selection_home",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[],
        intentionally_unbound: true,
    },
    RegistryDeclaration {
        id: "extend_selection_end",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::ExtendSelectionEnd),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.extend_selection_end",
            long_key: "commands.long.extend_selection_end",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[],
        intentionally_unbound: true,
    },
    RegistryDeclaration {
        id: "extend_selection_word_left",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::ExtendSelectionWordLeft),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.extend_selection_word_left",
            long_key: "commands.long.extend_selection_word_left",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+Shift+Left",
            applicability: &[RegistryToken::new(RegistryDimension::Mode, "edit")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "extend_selection_word_right",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::ExtendSelectionWordRight),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.extend_selection_word_right",
            long_key: "commands.long.extend_selection_word_right",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+Shift+Right",
            applicability: &[RegistryToken::new(RegistryDimension::Mode, "edit")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "delete_selection",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::DeleteSelection),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
            RegistryToken::new(RegistryDimension::Selection, "character"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.delete_selection",
            long_key: "commands.long.delete_selection",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[
            StandardSequence {
                keys: "Backspace",
                applicability: &[
                    RegistryToken::new(RegistryDimension::Mode, "edit"),
                    RegistryToken::new(RegistryDimension::Selection, "character"),
                ],
            },
            StandardSequence {
                keys: "Delete",
                applicability: &[
                    RegistryToken::new(RegistryDimension::Mode, "edit"),
                    RegistryToken::new(RegistryDimension::Selection, "character"),
                ],
            },
        ],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "extend_block_selection_up",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::ExtendBlockSelectionUp),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.extend_block_selection_up",
            long_key: "commands.long.extend_block_selection_up",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Shift+Up",
            applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "extend_block_selection_down",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::ExtendBlockSelectionDown),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.extend_block_selection_down",
            long_key: "commands.long.extend_block_selection_down",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Shift+Down",
            applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "delete_multi_block_selection",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::DeleteMultiBlockSelection),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Requires, "multi_block_selection"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.delete_multi_block_selection",
            long_key: "commands.long.delete_multi_block_selection",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Delete",
            applicability: &[
                RegistryToken::new(RegistryDimension::Mode, "select"),
                RegistryToken::new(RegistryDimension::Requires, "multi_block_selection"),
            ],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "indent_multi_block_selection",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::IndentMultiBlockSelection),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Requires, "multi_block_selection"),
            RegistryToken::new(RegistryDimension::Requires, "structural_guards"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.indent_multi_block_selection",
            long_key: "commands.long.indent_multi_block_selection",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Tab",
            applicability: &[
                RegistryToken::new(RegistryDimension::Mode, "select"),
                RegistryToken::new(RegistryDimension::Requires, "multi_block_selection"),
            ],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "outdent_multi_block_selection",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::OutdentMultiBlockSelection),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Requires, "multi_block_selection"),
            RegistryToken::new(RegistryDimension::Requires, "structural_guards"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.outdent_multi_block_selection",
            long_key: "commands.long.outdent_multi_block_selection",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Shift+Tab",
            applicability: &[
                RegistryToken::new(RegistryDimension::Mode, "select"),
                RegistryToken::new(RegistryDimension::Requires, "multi_block_selection"),
            ],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "copy_selection",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::CopySelection),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
            RegistryToken::new(RegistryDimension::Requires, "character_selection"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.copy_selection",
            long_key: "commands.long.copy_selection",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[
            StandardSequence {
                keys: "Ctrl+C",
                applicability: &[
                    RegistryToken::new(RegistryDimension::Mode, "edit"),
                    RegistryToken::new(RegistryDimension::Requires, "character_selection"),
                ],
            },
            StandardSequence {
                keys: "Ctrl+Insert",
                applicability: &[
                    RegistryToken::new(RegistryDimension::Mode, "edit"),
                    RegistryToken::new(RegistryDimension::Requires, "character_selection"),
                ],
            },
            StandardSequence {
                keys: "Alt+C",
                applicability: &[
                    RegistryToken::new(RegistryDimension::Mode, "edit"),
                    RegistryToken::new(RegistryDimension::Requires, "character_selection"),
                ],
            },
        ],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "cut_selection",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::CutSelection),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
            RegistryToken::new(RegistryDimension::Requires, "character_selection"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.cut_selection",
            long_key: "commands.long.cut_selection",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[
            StandardSequence {
                keys: "Ctrl+X",
                applicability: &[
                    RegistryToken::new(RegistryDimension::Mode, "edit"),
                    RegistryToken::new(RegistryDimension::Requires, "character_selection"),
                ],
            },
            StandardSequence {
                keys: "Alt+X",
                applicability: &[
                    RegistryToken::new(RegistryDimension::Mode, "edit"),
                    RegistryToken::new(RegistryDimension::Requires, "character_selection"),
                ],
            },
        ],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "paste_from_clipboard",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::PasteFromClipboard),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
            RegistryToken::new(RegistryDimension::Requires, "clipboard"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.paste_from_clipboard",
            long_key: "commands.long.paste_from_clipboard",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[
            StandardSequence {
                keys: "Ctrl+V",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "edit")],
            },
            StandardSequence {
                keys: "Alt+V",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "edit")],
            },
        ],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "copy_code_block_to_clipboard",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::CopyCodeBlockToClipboard),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Requires, "fenced_code_block"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.copy_code_block_to_clipboard",
            long_key: "commands.long.copy_code_block_to_clipboard",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+K k",
            applicability: &[RegistryToken::new(
                RegistryDimension::Requires,
                "fenced_code_block",
            )],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "copy_block_selection",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::CopyBlockSelection),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Selection, "some"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.copy_block_selection",
            long_key: "commands.long.copy_block_selection",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[
            StandardSequence {
                keys: "Ctrl+C",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
            },
            StandardSequence {
                keys: "Ctrl+Insert",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
            },
            StandardSequence {
                keys: "Alt+C",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
            },
        ],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "cut_block_selection",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::CutBlockSelection),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Selection, "some"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.cut_block_selection",
            long_key: "commands.long.cut_block_selection",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[
            StandardSequence {
                keys: "Ctrl+X",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
            },
            StandardSequence {
                keys: "Alt+X",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
            },
        ],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "paste_blocks_from_clipboard",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::PasteBlocksFromClipboard),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Requires, "insertion_target"),
            RegistryToken::new(RegistryDimension::Requires, "clipboard_markdown"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.paste_blocks_from_clipboard",
            long_key: "commands.long.paste_blocks_from_clipboard",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[
            StandardSequence {
                keys: "Ctrl+V",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
            },
            StandardSequence {
                keys: "Alt+V",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
            },
        ],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "copy_block_reference",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::CopyBlockReference),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Requires, "selected_real_block"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.copy_block_reference",
            long_key: "commands.long.copy_block_reference",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+K b",
            applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "undo",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::Undo),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Requires, "undo_history"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.undo",
            long_key: "commands.long.undo",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+Z",
            applicability: &[RegistryToken::new(RegistryDimension::Surface, "ordinary")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "redo",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::Redo),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Requires, "redo_history"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.redo",
            long_key: "commands.long.redo",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+Y",
            applicability: &[RegistryToken::new(RegistryDimension::Surface, "ordinary")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "goto_page_property",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::GoToPageProperty),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::View, "single"),
            RegistryToken::new(RegistryDimension::PageKind, "normal"),
            RegistryToken::new(RegistryDimension::Requires, "page_property_source_block"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.go_to_page_property",
            long_key: "commands.long.go_to_page_property",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+K p",
            applicability: &[RegistryToken::new(RegistryDimension::Surface, "ordinary")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "open_journal_stream",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::ToggleJournalStream),
        availability: &[RegistryToken::new(RegistryDimension::Surface, "ordinary")],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.open_journal_stream",
            long_key: "commands.long.open_journal_stream",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+K j",
            applicability: &[
                RegistryToken::new(RegistryDimension::Surface, "ordinary"),
                RegistryToken::new(RegistryDimension::View, "not_journal"),
            ],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "jump_to_today_and_edit",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::JumpToTodayAndEdit),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::View, "journal"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.jump_to_today_and_edit",
            long_key: "commands.long.jump_to_today_and_edit",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+K j",
            applicability: &[
                RegistryToken::new(RegistryDimension::Surface, "ordinary"),
                RegistryToken::new(RegistryDimension::View, "journal"),
            ],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "jump_to_previous_day",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::JumpToPreviousDay),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
            RegistryToken::new(RegistryDimension::View, "journal"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.jump_to_previous_day",
            long_key: "commands.long.jump_to_previous_day",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+Up",
            applicability: &[RegistryToken::new(RegistryDimension::View, "journal")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "jump_to_next_day",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::JumpToNextDay),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
            RegistryToken::new(RegistryDimension::View, "journal"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.jump_to_next_day",
            long_key: "commands.long.jump_to_next_day",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+Down",
            applicability: &[RegistryToken::new(RegistryDimension::View, "journal")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "open_config_file",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::OpenConfigFile),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "global"),
            RegistryToken::new(RegistryDimension::InputOwner, "ordinary"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.open_config_file",
            long_key: "commands.long.open_config_file",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[],
        intentionally_unbound: true,
    },
    RegistryDeclaration {
        id: "open_tasks_overview",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::OpenTasksOverview),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Requires, "tasks_feature_enabled"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.open_tasks_overview",
            long_key: "commands.long.open_tasks_overview",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+K t",
            applicability: &[RegistryToken::new(RegistryDimension::Surface, "ordinary")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "start_task_tracking",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::StartTaskTracking),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::View, "single"),
            RegistryToken::new(RegistryDimension::View, "journal"),
            RegistryToken::new(RegistryDimension::View, "tasks_overview"),
            RegistryToken::new(RegistryDimension::Requires, "start_task_tracking"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.start_task_tracking",
            long_key: "commands.long.start_task_tracking",
            interpolation_index: None,
        },
        namespace_path: &[NamespaceId::TimeTracking],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+K z s",
            applicability: &[
                RegistryToken::new(RegistryDimension::Mode, "edit"),
                RegistryToken::new(RegistryDimension::Mode, "select"),
                RegistryToken::new(RegistryDimension::View, "single"),
                RegistryToken::new(RegistryDimension::View, "journal"),
                RegistryToken::new(RegistryDimension::View, "tasks_overview"),
            ],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "pause_task_tracking",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::PauseTaskTracking),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::View, "single"),
            RegistryToken::new(RegistryDimension::View, "journal"),
            RegistryToken::new(RegistryDimension::View, "tasks_overview"),
            RegistryToken::new(RegistryDimension::Requires, "pause_task_tracking"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.pause_task_tracking",
            long_key: "commands.long.pause_task_tracking",
            interpolation_index: None,
        },
        namespace_path: &[NamespaceId::TimeTracking],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+K z p",
            applicability: &[
                RegistryToken::new(RegistryDimension::Mode, "edit"),
                RegistryToken::new(RegistryDimension::Mode, "select"),
                RegistryToken::new(RegistryDimension::View, "single"),
                RegistryToken::new(RegistryDimension::View, "journal"),
                RegistryToken::new(RegistryDimension::View, "tasks_overview"),
            ],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "finish_task_tracking",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::FinishTaskTracking),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::View, "single"),
            RegistryToken::new(RegistryDimension::View, "journal"),
            RegistryToken::new(RegistryDimension::View, "tasks_overview"),
            RegistryToken::new(RegistryDimension::Requires, "finish_task_tracking"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.finish_task_tracking",
            long_key: "commands.long.finish_task_tracking",
            interpolation_index: None,
        },
        namespace_path: &[NamespaceId::TimeTracking],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+K z e",
            applicability: &[
                RegistryToken::new(RegistryDimension::Mode, "edit"),
                RegistryToken::new(RegistryDimension::Mode, "select"),
                RegistryToken::new(RegistryDimension::View, "single"),
                RegistryToken::new(RegistryDimension::View, "journal"),
                RegistryToken::new(RegistryDimension::View, "tasks_overview"),
            ],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "open_task_due_dialog",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::OpenTaskDueDialog),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::View, "tasks_overview"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.open_task_due_dialog",
            long_key: "commands.long.open_task_due_dialog",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "d",
            applicability: &[
                RegistryToken::new(RegistryDimension::Surface, "ordinary"),
                RegistryToken::new(RegistryDimension::Mode, "select"),
                RegistryToken::new(RegistryDimension::View, "tasks_overview"),
            ],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "open_task_priority_dialog",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::OpenTaskPriorityDialog),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::View, "tasks_overview"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.open_task_priority_dialog",
            long_key: "commands.long.open_task_priority_dialog",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "p",
            applicability: &[
                RegistryToken::new(RegistryDimension::Surface, "ordinary"),
                RegistryToken::new(RegistryDimension::Mode, "select"),
                RegistryToken::new(RegistryDimension::View, "tasks_overview"),
            ],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "toggle_task_grouping",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::ToggleTasksOverviewGrouping),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::View, "tasks_overview"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.toggle_task_grouping",
            long_key: "commands.long.toggle_task_grouping",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "g",
            applicability: &[
                RegistryToken::new(RegistryDimension::Surface, "ordinary"),
                RegistryToken::new(RegistryDimension::Mode, "select"),
                RegistryToken::new(RegistryDimension::View, "tasks_overview"),
            ],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "toggle_task_completed",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::ToggleTasksOverviewCompleted),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::View, "tasks_overview"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.toggle_task_completed",
            long_key: "commands.long.toggle_task_completed",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "c",
            applicability: &[
                RegistryToken::new(RegistryDimension::Surface, "ordinary"),
                RegistryToken::new(RegistryDimension::Mode, "select"),
                RegistryToken::new(RegistryDimension::View, "tasks_overview"),
            ],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "open_block_excerpt",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::OpenBlockExcerpt),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::View, "single"),
            RegistryToken::new(RegistryDimension::View, "journal"),
            RegistryToken::new(RegistryDimension::Requires, "excerpt_source_block"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.open_block_excerpt",
            long_key: "commands.long.open_block_excerpt",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+K e",
            applicability: &[RegistryToken::new(RegistryDimension::Surface, "ordinary")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "open_page_search",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::OpenPageSearch),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::View, "single"),
            RegistryToken::new(RegistryDimension::View, "block_excerpt"),
            RegistryToken::new(RegistryDimension::View, "journal"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.open_page_search",
            long_key: "commands.long.open_page_search",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+F",
            applicability: &[
                RegistryToken::new(RegistryDimension::View, "single"),
                RegistryToken::new(RegistryDimension::View, "block_excerpt"),
                RegistryToken::new(RegistryDimension::View, "journal"),
            ],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "find_next_match",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::FindNextMatch),
        availability: &[
            RegistryToken::new(RegistryDimension::InputOwner, "view_search"),
            RegistryToken::new(RegistryDimension::Requires, "active_search_match"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.find_next_match",
            long_key: "commands.long.find_next_match",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "F3",
            applicability: &[RegistryToken::new(
                RegistryDimension::InputOwner,
                "view_search",
            )],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "find_previous_match",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::FindPreviousMatch),
        availability: &[
            RegistryToken::new(RegistryDimension::InputOwner, "view_search"),
            RegistryToken::new(RegistryDimension::Requires, "active_search_match"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.find_previous_match",
            long_key: "commands.long.find_previous_match",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Shift+F3",
            applicability: &[RegistryToken::new(
                RegistryDimension::InputOwner,
                "view_search",
            )],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "follow_link",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::FollowLink),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
            RegistryToken::new(RegistryDimension::Requires, "link_under_cursor"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.follow_link",
            long_key: "commands.long.follow_link",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[],
        intentionally_unbound: true,
    },
    RegistryDeclaration {
        id: "follow_link_in_reference_pane",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::FollowLinkInReferencePane),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
            RegistryToken::new(
                RegistryDimension::Requires,
                "pane_capable_link_under_cursor",
            ),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.follow_link_in_reference_pane",
            long_key: "commands.long.follow_link_in_reference_pane",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[],
        intentionally_unbound: true,
    },
    RegistryDeclaration {
        id: "open_first_link",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::OpenFirstLink),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Requires, "keyboard_addressable_link"),
            RegistryToken::new(RegistryDimension::Requires, "select_mode_link_scope"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.open_first_link",
            long_key: "commands.long.open_first_link",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[],
        intentionally_unbound: true,
    },
    RegistryDeclaration {
        id: "open_link_1",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::OpenLinkAtIndex0),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Requires, "indexed_link:1"),
            RegistryToken::new(RegistryDimension::Requires, "select_mode_link_scope"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.open_link_at_index",
            long_key: "commands.long.open_link_at_index",
            interpolation_index: Some(1),
        },
        namespace_path: &[],
        standard_sequences: &[
            StandardSequence {
                keys: "Ctrl+K 1",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
            },
            StandardSequence {
                keys: "Alt+1",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
            },
        ],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "open_link_2",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::OpenLinkAtIndex1),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Requires, "indexed_link:2"),
            RegistryToken::new(RegistryDimension::Requires, "select_mode_link_scope"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.open_link_at_index",
            long_key: "commands.long.open_link_at_index",
            interpolation_index: Some(2),
        },
        namespace_path: &[],
        standard_sequences: &[
            StandardSequence {
                keys: "Ctrl+K 2",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
            },
            StandardSequence {
                keys: "Alt+2",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
            },
        ],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "open_link_3",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::OpenLinkAtIndex2),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Requires, "indexed_link:3"),
            RegistryToken::new(RegistryDimension::Requires, "select_mode_link_scope"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.open_link_at_index",
            long_key: "commands.long.open_link_at_index",
            interpolation_index: Some(3),
        },
        namespace_path: &[],
        standard_sequences: &[
            StandardSequence {
                keys: "Ctrl+K 3",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
            },
            StandardSequence {
                keys: "Alt+3",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
            },
        ],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "open_link_4",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::OpenLinkAtIndex3),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Requires, "indexed_link:4"),
            RegistryToken::new(RegistryDimension::Requires, "select_mode_link_scope"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.open_link_at_index",
            long_key: "commands.long.open_link_at_index",
            interpolation_index: Some(4),
        },
        namespace_path: &[],
        standard_sequences: &[
            StandardSequence {
                keys: "Ctrl+K 4",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
            },
            StandardSequence {
                keys: "Alt+4",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
            },
        ],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "open_link_5",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::OpenLinkAtIndex4),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Requires, "indexed_link:5"),
            RegistryToken::new(RegistryDimension::Requires, "select_mode_link_scope"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.open_link_at_index",
            long_key: "commands.long.open_link_at_index",
            interpolation_index: Some(5),
        },
        namespace_path: &[],
        standard_sequences: &[
            StandardSequence {
                keys: "Ctrl+K 5",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
            },
            StandardSequence {
                keys: "Alt+5",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
            },
        ],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "open_link_6",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::OpenLinkAtIndex5),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Requires, "indexed_link:6"),
            RegistryToken::new(RegistryDimension::Requires, "select_mode_link_scope"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.open_link_at_index",
            long_key: "commands.long.open_link_at_index",
            interpolation_index: Some(6),
        },
        namespace_path: &[],
        standard_sequences: &[
            StandardSequence {
                keys: "Ctrl+K 6",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
            },
            StandardSequence {
                keys: "Alt+6",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
            },
        ],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "open_link_7",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::OpenLinkAtIndex6),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Requires, "indexed_link:7"),
            RegistryToken::new(RegistryDimension::Requires, "select_mode_link_scope"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.open_link_at_index",
            long_key: "commands.long.open_link_at_index",
            interpolation_index: Some(7),
        },
        namespace_path: &[],
        standard_sequences: &[
            StandardSequence {
                keys: "Ctrl+K 7",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
            },
            StandardSequence {
                keys: "Alt+7",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
            },
        ],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "open_link_8",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::OpenLinkAtIndex7),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Requires, "indexed_link:8"),
            RegistryToken::new(RegistryDimension::Requires, "select_mode_link_scope"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.open_link_at_index",
            long_key: "commands.long.open_link_at_index",
            interpolation_index: Some(8),
        },
        namespace_path: &[],
        standard_sequences: &[
            StandardSequence {
                keys: "Ctrl+K 8",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
            },
            StandardSequence {
                keys: "Alt+8",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
            },
        ],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "open_link_9",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::OpenLinkAtIndex8),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Requires, "indexed_link:9"),
            RegistryToken::new(RegistryDimension::Requires, "select_mode_link_scope"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.open_link_at_index",
            long_key: "commands.long.open_link_at_index",
            interpolation_index: Some(9),
        },
        namespace_path: &[],
        standard_sequences: &[
            StandardSequence {
                keys: "Ctrl+K 9",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
            },
            StandardSequence {
                keys: "Alt+9",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
            },
        ],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "open_link_10",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::OpenLinkAtIndex9),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Requires, "indexed_link:10"),
            RegistryToken::new(RegistryDimension::Requires, "select_mode_link_scope"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.open_link_at_index",
            long_key: "commands.long.open_link_at_index",
            interpolation_index: Some(10),
        },
        namespace_path: &[],
        standard_sequences: &[
            StandardSequence {
                keys: "Ctrl+K 0",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
            },
            StandardSequence {
                keys: "Alt+0",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
            },
        ],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "open_actionable_target",
        descriptor: RegistryDescriptor::Resolver(ResolverAction::OpenActive),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Requires, "actionable_target"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.open_actionable_target",
            long_key: "commands.long.open_actionable_target",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+O",
            applicability: &[
                RegistryToken::new(RegistryDimension::Mode, "edit"),
                RegistryToken::new(RegistryDimension::Mode, "select"),
            ],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "open_actionable_target_in_reference_pane",
        descriptor: RegistryDescriptor::Resolver(ResolverAction::OpenInReferencePane),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Requires, "actionable_target"),
            RegistryToken::new(RegistryDimension::Behavior, "external_target_noop"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.open_actionable_target_in_reference_pane",
            long_key: "commands.long.open_actionable_target_in_reference_pane",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+K Enter",
            applicability: &[
                RegistryToken::new(RegistryDimension::Mode, "edit"),
                RegistryToken::new(RegistryDimension::Mode, "select"),
            ],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "dismiss_alerts",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::DismissAlerts),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "global"),
            RegistryToken::new(RegistryDimension::Behavior, "noop_without_alert"),
            RegistryToken::new(RegistryDimension::InputOwner, "ordinary"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.dismiss_alerts",
            long_key: "commands.long.dismiss_alerts",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+K a",
            applicability: &[RegistryToken::new(RegistryDimension::Surface, "ordinary")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "open_rename_page_dialog",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::OpenRenamePageDialog),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::PageKind, "normal"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.open_rename_page_dialog",
            long_key: "commands.long.open_rename_page_dialog",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+K r",
            applicability: &[RegistryToken::new(RegistryDimension::PageKind, "normal")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "open_delete_page_dialog",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::OpenDeletePageDialog),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::PageKind, "normal"),
            RegistryToken::new(RegistryDimension::PageKind, "journal"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.open_delete_page_dialog",
            long_key: "commands.long.open_delete_page_dialog",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+K d",
            applicability: &[
                RegistryToken::new(RegistryDimension::PageKind, "normal"),
                RegistryToken::new(RegistryDimension::PageKind, "journal"),
            ],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "open_move_page_to_workspace_dialog",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::OpenMovePageToWorkspaceDialog),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::PageKind, "normal"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.open_move_page_to_workspace_dialog",
            long_key: "commands.long.open_move_page_to_workspace_dialog",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+K m",
            applicability: &[RegistryToken::new(RegistryDimension::PageKind, "normal")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "move_page_to_workspace_select_all_linked_pages",
        descriptor: RegistryDescriptor::Core(
            CoreCommandDescriptor::MovePageToWorkspaceSelectAllLinkedPages,
        ),
        availability: &[RegistryToken::new(
            RegistryDimension::Dialog,
            "move_page_to_workspace",
        )],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.move_page_to_workspace_select_all_linked_pages",
            long_key: "commands.long.move_page_to_workspace_select_all_linked_pages",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[],
        intentionally_unbound: true,
    },
    RegistryDeclaration {
        id: "move_page_to_workspace_deselect_all_linked_pages",
        descriptor: RegistryDescriptor::Core(
            CoreCommandDescriptor::MovePageToWorkspaceDeselectAllLinkedPages,
        ),
        availability: &[RegistryToken::new(
            RegistryDimension::Dialog,
            "move_page_to_workspace",
        )],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.move_page_to_workspace_deselect_all_linked_pages",
            long_key: "commands.long.move_page_to_workspace_deselect_all_linked_pages",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[],
        intentionally_unbound: true,
    },
    RegistryDeclaration {
        id: "confirm_delete_page",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::ConfirmDeletePage),
        availability: &[
            RegistryToken::new(RegistryDimension::Dialog, "delete_confirmation"),
            RegistryToken::new(RegistryDimension::Requires, "deletable_current_page"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.confirm_delete_page",
            long_key: "commands.long.confirm_delete_page",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Enter",
            applicability: &[RegistryToken::new(
                RegistryDimension::Dialog,
                "delete_confirmation",
            )],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "navigate_back",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::NavigateBack),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Requires, "history_back"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.navigate_back",
            long_key: "commands.long.navigate_back",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[
            StandardSequence {
                keys: "Ctrl+K Left",
                applicability: &[RegistryToken::new(RegistryDimension::Surface, "ordinary")],
            },
            StandardSequence {
                keys: "Alt+Left",
                applicability: &[RegistryToken::new(RegistryDimension::Surface, "ordinary")],
            },
        ],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "navigate_forward",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::NavigateForward),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Requires, "history_forward"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.navigate_forward",
            long_key: "commands.long.navigate_forward",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[
            StandardSequence {
                keys: "Ctrl+K Right",
                applicability: &[RegistryToken::new(RegistryDimension::Surface, "ordinary")],
            },
            StandardSequence {
                keys: "Alt+Right",
                applicability: &[RegistryToken::new(RegistryDimension::Surface, "ordinary")],
            },
        ],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "open_current_target_in_reference_pane",
        descriptor: RegistryDescriptor::Core(
            CoreCommandDescriptor::OpenCurrentTargetInReferencePane,
        ),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Requires, "pane_capable_active_target"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.open_current_target_in_reference_pane",
            long_key: "commands.long.open_current_target_in_reference_pane",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+K o",
            applicability: &[RegistryToken::new(RegistryDimension::Surface, "ordinary")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "open_selected_source_in_reference_pane",
        descriptor: RegistryDescriptor::Core(
            CoreCommandDescriptor::OpenSelectedSourceInReferencePane,
        ),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Requires, "pane_capable_selected_source"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.open_selected_source_in_reference_pane",
            long_key: "commands.long.open_selected_source_in_reference_pane",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[],
        intentionally_unbound: true,
    },
    RegistryDeclaration {
        id: "close_reference_pane",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::CloseReferencePane),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Requires, "reference_pane_open"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.close_reference_pane",
            long_key: "commands.long.close_reference_pane",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+K c",
            applicability: &[RegistryToken::new(RegistryDimension::Surface, "ordinary")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "focus_other_pane",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::FocusOtherPane),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Requires, "split_pane_open"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.focus_other_pane",
            long_key: "commands.long.focus_other_pane",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+K Tab",
            applicability: &[RegistryToken::new(RegistryDimension::Surface, "ordinary")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "scroll_reference_pane_up",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::ScrollReferencePaneUp),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Requires, "reference_pane_open"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.scroll_reference_pane_up",
            long_key: "commands.long.scroll_reference_pane_up",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+K Up",
            applicability: &[RegistryToken::new(RegistryDimension::Surface, "ordinary")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "scroll_reference_pane_down",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::ScrollReferencePaneDown),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Requires, "reference_pane_open"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.scroll_reference_pane_down",
            long_key: "commands.long.scroll_reference_pane_down",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+K Down",
            applicability: &[RegistryToken::new(RegistryDimension::Surface, "ordinary")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "git_commit",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::GitCommit),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Mode, "visual"),
            RegistryToken::new(
                RegistryDimension::Behavior,
                "noop_without_participating_git_root",
            ),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.git_commit",
            long_key: "commands.long.git_commit",
            interpolation_index: None,
        },
        namespace_path: &[NamespaceId::Git],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+K g c",
            applicability: &[RegistryToken::new(RegistryDimension::Surface, "ordinary")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "git_pull_rebase",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::GitPullRebase),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Mode, "visual"),
            RegistryToken::new(
                RegistryDimension::Behavior,
                "noop_without_participating_git_root",
            ),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.git_pull_rebase",
            long_key: "commands.long.git_pull_rebase",
            interpolation_index: None,
        },
        namespace_path: &[NamespaceId::Git],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+K g p",
            applicability: &[RegistryToken::new(RegistryDimension::Surface, "ordinary")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "git_fetch",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::GitFetch),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Mode, "visual"),
            RegistryToken::new(
                RegistryDimension::Behavior,
                "noop_without_participating_git_root",
            ),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.git_fetch",
            long_key: "commands.long.git_fetch",
            interpolation_index: None,
        },
        namespace_path: &[NamespaceId::Git],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+K g f",
            applicability: &[RegistryToken::new(RegistryDimension::Surface, "ordinary")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "insert_template",
        descriptor: RegistryDescriptor::App(AppAction::OpenTemplatePicker),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "edit"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Requires, "template_target"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.insert_template",
            long_key: "commands.long.insert_template",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+K i",
            applicability: &[
                RegistryToken::new(RegistryDimension::Mode, "edit"),
                RegistryToken::new(RegistryDimension::Mode, "select"),
            ],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "open_quick_open",
        descriptor: RegistryDescriptor::App(AppAction::OpenQuickOpen),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "global"),
            RegistryToken::new(RegistryDimension::InputOwner, "ordinary"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.open_quick_open",
            long_key: "commands.long.open_quick_open",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+P",
            applicability: &[RegistryToken::new(RegistryDimension::Surface, "ordinary")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "open_workspace_switcher",
        descriptor: RegistryDescriptor::App(AppAction::OpenWorkspaceSwitcher),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "global"),
            RegistryToken::new(RegistryDimension::InputOwner, "ordinary"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.open_workspace_switcher",
            long_key: "commands.long.open_workspace_switcher",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+K w",
            applicability: &[RegistryToken::new(RegistryDimension::Surface, "ordinary")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "open_help",
        descriptor: RegistryDescriptor::App(AppAction::OpenHelp),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "global"),
            RegistryToken::new(RegistryDimension::InputOwner, "ordinary"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.open_command_list",
            long_key: "commands.long.open_command_list",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[
            StandardSequence {
                keys: "F1",
                applicability: &[RegistryToken::new(RegistryDimension::Surface, "ordinary")],
            },
            StandardSequence {
                keys: "?",
                applicability: &[RegistryToken::new(RegistryDimension::Mode, "select")],
            },
        ],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "quit",
        descriptor: RegistryDescriptor::App(AppAction::Quit),
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "global"),
            RegistryToken::new(RegistryDimension::InputOwner, "ordinary"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.quit",
            long_key: "commands.long.quit",
            interpolation_index: None,
        },
        namespace_path: &[],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+Q",
            applicability: &[RegistryToken::new(RegistryDimension::Surface, "ordinary")],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "open_table_editor",
        descriptor: RegistryDescriptor::TableOpen,
        availability: &[
            RegistryToken::new(RegistryDimension::Surface, "ordinary"),
            RegistryToken::new(RegistryDimension::Mode, "select"),
            RegistryToken::new(RegistryDimension::Selection, "some"),
            RegistryToken::new(RegistryDimension::Requires, "valid_first_pipe_table"),
            RegistryToken::new(RegistryDimension::TableEditor, "inactive"),
        ],
        command_list_visibility: CommandListVisibility::Executable,
        labels: LabelMetadata {
            short_key: "commands.short.open_table_editor",
            long_key: "commands.long.open_table_editor",
            interpolation_index: None,
        },
        namespace_path: &[NamespaceId::TableEditor],
        standard_sequences: &[StandardSequence {
            keys: "Ctrl+K s",
            applicability: &[
                RegistryToken::new(RegistryDimension::Mode, "select"),
                RegistryToken::new(RegistryDimension::TableEditor, "inactive"),
            ],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "table_move_cursor_up",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::TableMoveCursorUp),
        availability: &[RegistryToken::new(
            RegistryDimension::TableEditor,
            "active_navigation",
        )],
        command_list_visibility: CommandListVisibility::TableOnly,
        labels: LabelMetadata {
            short_key: "commands.short.table_move_cursor_up",
            long_key: "commands.long.table_move_cursor_up",
            interpolation_index: None,
        },
        namespace_path: &[NamespaceId::TableEditor],
        standard_sequences: &[StandardSequence {
            keys: "Up",
            applicability: &[RegistryToken::new(
                RegistryDimension::TableEditor,
                "active_navigation",
            )],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "table_move_cursor_down",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::TableMoveCursorDown),
        availability: &[RegistryToken::new(
            RegistryDimension::TableEditor,
            "active_navigation",
        )],
        command_list_visibility: CommandListVisibility::TableOnly,
        labels: LabelMetadata {
            short_key: "commands.short.table_move_cursor_down",
            long_key: "commands.long.table_move_cursor_down",
            interpolation_index: None,
        },
        namespace_path: &[NamespaceId::TableEditor],
        standard_sequences: &[StandardSequence {
            keys: "Down",
            applicability: &[RegistryToken::new(
                RegistryDimension::TableEditor,
                "active_navigation",
            )],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "table_move_cursor_left",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::TableMoveCursorLeft),
        availability: &[RegistryToken::new(
            RegistryDimension::TableEditor,
            "active_navigation",
        )],
        command_list_visibility: CommandListVisibility::TableOnly,
        labels: LabelMetadata {
            short_key: "commands.short.table_move_cursor_left",
            long_key: "commands.long.table_move_cursor_left",
            interpolation_index: None,
        },
        namespace_path: &[NamespaceId::TableEditor],
        standard_sequences: &[StandardSequence {
            keys: "Left",
            applicability: &[RegistryToken::new(
                RegistryDimension::TableEditor,
                "active_navigation",
            )],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "table_move_cursor_right",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::TableMoveCursorRight),
        availability: &[RegistryToken::new(
            RegistryDimension::TableEditor,
            "active_navigation",
        )],
        command_list_visibility: CommandListVisibility::TableOnly,
        labels: LabelMetadata {
            short_key: "commands.short.table_move_cursor_right",
            long_key: "commands.long.table_move_cursor_right",
            interpolation_index: None,
        },
        namespace_path: &[NamespaceId::TableEditor],
        standard_sequences: &[StandardSequence {
            keys: "Right",
            applicability: &[RegistryToken::new(
                RegistryDimension::TableEditor,
                "active_navigation",
            )],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "table_next_cell",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::TableNextCell),
        availability: &[RegistryToken::new(
            RegistryDimension::TableEditor,
            "active_navigation",
        )],
        command_list_visibility: CommandListVisibility::TableOnly,
        labels: LabelMetadata {
            short_key: "commands.short.table_next_cell",
            long_key: "commands.long.table_next_cell",
            interpolation_index: None,
        },
        namespace_path: &[NamespaceId::TableEditor],
        standard_sequences: &[StandardSequence {
            keys: "Tab",
            applicability: &[RegistryToken::new(
                RegistryDimension::TableEditor,
                "active_navigation",
            )],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "table_prev_cell",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::TablePrevCell),
        availability: &[RegistryToken::new(
            RegistryDimension::TableEditor,
            "active_navigation",
        )],
        command_list_visibility: CommandListVisibility::TableOnly,
        labels: LabelMetadata {
            short_key: "commands.short.table_prev_cell",
            long_key: "commands.long.table_prev_cell",
            interpolation_index: None,
        },
        namespace_path: &[NamespaceId::TableEditor],
        standard_sequences: &[StandardSequence {
            keys: "Shift+Tab",
            applicability: &[RegistryToken::new(
                RegistryDimension::TableEditor,
                "active_navigation",
            )],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "table_enter_cell_edit",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::TableEnterCellEdit),
        availability: &[RegistryToken::new(
            RegistryDimension::TableEditor,
            "active_navigation",
        )],
        command_list_visibility: CommandListVisibility::TableOnly,
        labels: LabelMetadata {
            short_key: "commands.short.table_enter_cell_edit",
            long_key: "commands.long.table_enter_cell_edit",
            interpolation_index: None,
        },
        namespace_path: &[NamespaceId::TableEditor],
        standard_sequences: &[StandardSequence {
            keys: "Enter",
            applicability: &[RegistryToken::new(
                RegistryDimension::TableEditor,
                "active_navigation",
            )],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "table_close_editor",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::TableCloseEditor),
        availability: &[RegistryToken::new(
            RegistryDimension::TableEditor,
            "active_navigation",
        )],
        command_list_visibility: CommandListVisibility::TableOnly,
        labels: LabelMetadata {
            short_key: "commands.short.table_close_editor",
            long_key: "commands.long.table_close_editor",
            interpolation_index: None,
        },
        namespace_path: &[NamespaceId::TableEditor],
        standard_sequences: &[StandardSequence {
            keys: "Esc",
            applicability: &[RegistryToken::new(
                RegistryDimension::TableEditor,
                "active_navigation",
            )],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "table_insert_row_below",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::TableInsertRowBelow),
        availability: &[RegistryToken::new(
            RegistryDimension::TableEditor,
            "active_navigation",
        )],
        command_list_visibility: CommandListVisibility::TableOnly,
        labels: LabelMetadata {
            short_key: "commands.short.table_insert_row_below",
            long_key: "commands.long.table_insert_row_below",
            interpolation_index: None,
        },
        namespace_path: &[NamespaceId::TableEditor],
        standard_sequences: &[StandardSequence {
            keys: "r",
            applicability: &[RegistryToken::new(
                RegistryDimension::TableEditor,
                "active_navigation",
            )],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "table_insert_row_above",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::TableInsertRowAbove),
        availability: &[RegistryToken::new(
            RegistryDimension::TableEditor,
            "active_navigation",
        )],
        command_list_visibility: CommandListVisibility::TableOnly,
        labels: LabelMetadata {
            short_key: "commands.short.table_insert_row_above",
            long_key: "commands.long.table_insert_row_above",
            interpolation_index: None,
        },
        namespace_path: &[NamespaceId::TableEditor],
        standard_sequences: &[StandardSequence {
            keys: "R",
            applicability: &[RegistryToken::new(
                RegistryDimension::TableEditor,
                "active_navigation",
            )],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "table_insert_col_right",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::TableInsertColRight),
        availability: &[RegistryToken::new(
            RegistryDimension::TableEditor,
            "active_navigation",
        )],
        command_list_visibility: CommandListVisibility::TableOnly,
        labels: LabelMetadata {
            short_key: "commands.short.table_insert_col_right",
            long_key: "commands.long.table_insert_col_right",
            interpolation_index: None,
        },
        namespace_path: &[NamespaceId::TableEditor],
        standard_sequences: &[StandardSequence {
            keys: "c",
            applicability: &[RegistryToken::new(
                RegistryDimension::TableEditor,
                "active_navigation",
            )],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "table_insert_col_left",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::TableInsertColLeft),
        availability: &[RegistryToken::new(
            RegistryDimension::TableEditor,
            "active_navigation",
        )],
        command_list_visibility: CommandListVisibility::TableOnly,
        labels: LabelMetadata {
            short_key: "commands.short.table_insert_col_left",
            long_key: "commands.long.table_insert_col_left",
            interpolation_index: None,
        },
        namespace_path: &[NamespaceId::TableEditor],
        standard_sequences: &[StandardSequence {
            keys: "C",
            applicability: &[RegistryToken::new(
                RegistryDimension::TableEditor,
                "active_navigation",
            )],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "table_delete_row",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::TableDeleteRow),
        availability: &[RegistryToken::new(
            RegistryDimension::TableEditor,
            "active_navigation",
        )],
        command_list_visibility: CommandListVisibility::TableOnly,
        labels: LabelMetadata {
            short_key: "commands.short.table_delete_row",
            long_key: "commands.long.table_delete_row",
            interpolation_index: None,
        },
        namespace_path: &[NamespaceId::TableEditor],
        standard_sequences: &[StandardSequence {
            keys: "x",
            applicability: &[RegistryToken::new(
                RegistryDimension::TableEditor,
                "active_navigation",
            )],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "table_delete_col",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::TableDeleteCol),
        availability: &[RegistryToken::new(
            RegistryDimension::TableEditor,
            "active_navigation",
        )],
        command_list_visibility: CommandListVisibility::TableOnly,
        labels: LabelMetadata {
            short_key: "commands.short.table_delete_col",
            long_key: "commands.long.table_delete_col",
            interpolation_index: None,
        },
        namespace_path: &[NamespaceId::TableEditor],
        standard_sequences: &[StandardSequence {
            keys: "X",
            applicability: &[RegistryToken::new(
                RegistryDimension::TableEditor,
                "active_navigation",
            )],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "table_move_row_up",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::TableMoveRowUp),
        availability: &[RegistryToken::new(
            RegistryDimension::TableEditor,
            "active_navigation",
        )],
        command_list_visibility: CommandListVisibility::TableOnly,
        labels: LabelMetadata {
            short_key: "commands.short.table_move_row_up",
            long_key: "commands.long.table_move_row_up",
            interpolation_index: None,
        },
        namespace_path: &[NamespaceId::TableEditor],
        standard_sequences: &[StandardSequence {
            keys: "Alt+Up",
            applicability: &[RegistryToken::new(
                RegistryDimension::TableEditor,
                "active_navigation",
            )],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "table_move_row_down",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::TableMoveRowDown),
        availability: &[RegistryToken::new(
            RegistryDimension::TableEditor,
            "active_navigation",
        )],
        command_list_visibility: CommandListVisibility::TableOnly,
        labels: LabelMetadata {
            short_key: "commands.short.table_move_row_down",
            long_key: "commands.long.table_move_row_down",
            interpolation_index: None,
        },
        namespace_path: &[NamespaceId::TableEditor],
        standard_sequences: &[StandardSequence {
            keys: "Alt+Down",
            applicability: &[RegistryToken::new(
                RegistryDimension::TableEditor,
                "active_navigation",
            )],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "table_move_col_left",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::TableMoveColLeft),
        availability: &[RegistryToken::new(
            RegistryDimension::TableEditor,
            "active_navigation",
        )],
        command_list_visibility: CommandListVisibility::TableOnly,
        labels: LabelMetadata {
            short_key: "commands.short.table_move_col_left",
            long_key: "commands.long.table_move_col_left",
            interpolation_index: None,
        },
        namespace_path: &[NamespaceId::TableEditor],
        standard_sequences: &[StandardSequence {
            keys: "Alt+Left",
            applicability: &[RegistryToken::new(
                RegistryDimension::TableEditor,
                "active_navigation",
            )],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "table_move_col_right",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::TableMoveColRight),
        availability: &[RegistryToken::new(
            RegistryDimension::TableEditor,
            "active_navigation",
        )],
        command_list_visibility: CommandListVisibility::TableOnly,
        labels: LabelMetadata {
            short_key: "commands.short.table_move_col_right",
            long_key: "commands.long.table_move_col_right",
            interpolation_index: None,
        },
        namespace_path: &[NamespaceId::TableEditor],
        standard_sequences: &[StandardSequence {
            keys: "Alt+Right",
            applicability: &[RegistryToken::new(
                RegistryDimension::TableEditor,
                "active_navigation",
            )],
        }],
        intentionally_unbound: false,
    },
    RegistryDeclaration {
        id: "table_cycle_alignment",
        descriptor: RegistryDescriptor::Core(CoreCommandDescriptor::TableCycleAlignment),
        availability: &[RegistryToken::new(
            RegistryDimension::TableEditor,
            "active_navigation",
        )],
        command_list_visibility: CommandListVisibility::TableOnly,
        labels: LabelMetadata {
            short_key: "commands.short.table_cycle_alignment",
            long_key: "commands.long.table_cycle_alignment",
            interpolation_index: None,
        },
        namespace_path: &[NamespaceId::TableEditor],
        standard_sequences: &[StandardSequence {
            keys: "Alt+a",
            applicability: &[RegistryToken::new(
                RegistryDimension::TableEditor,
                "active_navigation",
            )],
        }],
        intentionally_unbound: false,
    },
];
