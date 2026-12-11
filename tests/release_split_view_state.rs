use std::cell::RefCell;
use std::rc::Rc;

use sinota::core::commands::{Command, CommandExecutor};
use sinota::core::document::PageKey;
use sinota::core::index::LinkIndex;
use sinota::core::view_state::{PaneId, ViewTarget};

#[test]
fn recent_target_open_then_split_focus_keeps_primary_target_in_release() {
    let mut executor = CommandExecutor::new(Rc::new(RefCell::new(LinkIndex::new())), 1_000);
    let scheduling = PageKey::from_name("Scheduling");
    executor
        .document
        .get_or_create_page("Scheduling".to_string());
    let root_block = executor.document.create_block();
    executor
        .document
        .add_root_block_to_page(&scheduling, root_block);

    // Quick Open recent targets use this direct activation path.
    executor.activate_view_target(&ViewTarget::SinglePage(scheduling.clone()));
    assert_eq!(
        executor.current_view_target(),
        ViewTarget::SinglePage(scheduling.clone())
    );

    assert!(
        executor
            .execute(Command::OpenCurrentTargetInReferencePane)
            .success
    );
    assert_eq!(
        executor.pane_state.primary().target,
        ViewTarget::SinglePage(scheduling.clone())
    );
    assert_eq!(
        executor.pane_state.reference().unwrap().target,
        ViewTarget::SinglePage(scheduling.clone())
    );

    assert!(executor.execute(Command::FocusOtherPane).success);
    assert_eq!(executor.pane_state.active_pane(), PaneId::Reference);
    assert_eq!(
        executor.pane_state.primary().target,
        ViewTarget::SinglePage(scheduling.clone())
    );
    assert_eq!(
        executor.current_view_target(),
        ViewTarget::SinglePage(scheduling)
    );
}
