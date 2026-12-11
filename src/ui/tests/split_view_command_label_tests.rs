use crate::core::commands::Command;
use crate::core::document::PageKey;
use crate::core::view_state::ViewTarget;
use crate::ui::tui::{KeyAction, action_label_long};

#[test]
fn split_view_commands_have_discoverable_labels() {
    let labels = [
        (
            Command::OpenCurrentTargetInReferencePane,
            "Show the current target in the reference pane",
        ),
        (
            Command::OpenInReferencePane {
                target: ViewTarget::SinglePage(PageKey::from_name("Reference")),
            },
            "Open a target in the reference pane",
        ),
        (
            Command::OpenSelectedSourceInReferencePane,
            "Show the selected source in the reference pane",
        ),
        (
            Command::CloseReferencePane,
            "Close the reference pane and retain the active view",
        ),
        (Command::FocusOtherPane, "Switch focus to the other pane"),
        (
            Command::FollowLinkInReferencePane,
            "Open link under cursor in the inactive reference pane",
        ),
    ];

    for (command, expected) in labels {
        assert_eq!(action_label_long(&KeyAction::Command(command)), expected);
    }
}
