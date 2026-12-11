use super::*;

#[test]
fn test_parse_modifiers() {
    let mods = parse_modifiers(&["Ctrl".to_string(), "Shift".to_string()]);
    assert!(mods.ctrl);
    assert!(mods.shift);
    assert!(!mods.alt);

    let no_mods = parse_modifiers(&[]);
    assert!(!no_mods.ctrl);
    assert!(!no_mods.shift);
    assert!(!no_mods.alt);
}

#[test]
fn test_parse_key_code() {
    assert_eq!(parse_key_code("Enter").unwrap(), NormalizedKeyCode::Enter);
    assert_eq!(parse_key_code("Esc").unwrap(), NormalizedKeyCode::Escape);
    assert_eq!(parse_key_code("h").unwrap(), NormalizedKeyCode::Char('h'));
    assert_eq!(parse_key_code("ArrowUp").unwrap(), NormalizedKeyCode::Up);
    assert!(parse_key_code("InvalidKey").is_err());
}

#[test]
fn test_engine_creation() {
    let engine = ReplayEngine::new();
    assert_eq!(engine.terminal_size, (80, 24));

    let custom = ReplayEngine::with_terminal_size(120, 40);
    assert_eq!(custom.terminal_size, (120, 40));
}

#[test]
fn test_setup_create_page() {
    let mut engine = ReplayEngine::new();
    let actions = vec![
        SetupAction::CreateDocument,
        SetupAction::CreatePage {
            page: "Test".to_string(),
        },
    ];
    let result = engine.execute_setup(&actions);
    assert!(result.is_ok());
    assert!(
        engine
            .executor
            .document
            .get_page(&PageKey::from_name("Test"))
            .is_some()
    );
}

#[test]
fn test_execute_key_press() {
    let mut engine = ReplayEngine::new();

    // Setup a page first
    engine
        .executor
        .document
        .get_or_create_page("Test".to_string());
    engine.executor.execute(Command::OpenPageByName {
        query: "Test".to_string(),
    });

    // Type "h"
    let event = Event::KeyPress {
        key: "h".to_string(),
        modifiers: vec![],
    };
    let result = engine.execute_event(&event);
    assert!(result.is_ok());
}

#[test]
fn test_verify_mode_is() {
    let engine = ReplayEngine::new();

    // Should be in Edit mode by default
    let result = engine.verify_mode_is("Edit");
    assert!(result.is_ok());

    let result = engine.verify_mode_is("Select");
    assert!(result.is_err());
}
