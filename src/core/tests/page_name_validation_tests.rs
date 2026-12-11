use crate::core::document::PageKey;
use crate::core::page_name_validation::{
    PageNameValidationError, validate_page_name, validate_rename_target,
};

#[test]
fn test_validate_page_name_rejects_forbidden_character() {
    let result = validate_page_name("Project:Alpha");
    assert_eq!(
        result,
        Err(PageNameValidationError::ForbiddenCharacter { character: ':' })
    );
}

#[test]
fn test_validate_page_name_rejects_reserved_names() {
    for name in [
        "CON",
        "con",
        "Nul.txt",
        "LPT1 ",
        "aux.notes",
        "prn",
        "COM1",
        "com9",
        "LPT9.md",
        "Con  ",
    ] {
        assert!(
            matches!(
                validate_page_name(name),
                Err(PageNameValidationError::ReservedName { .. })
            ),
            "{name:?}"
        );
    }
}

#[test]
fn test_validate_page_name_allows_non_reserved_names() {
    for name in [
        "Console",
        "COM10",
        "COM0",
        "LPT",
        "Work/CON",
        "Dr.",
        "Foo ",
        "Zoë 日本",
        "100%",
        "A%2FB",
        "x.CON",
    ] {
        assert!(validate_page_name(name).is_ok(), "{name:?}");
    }
}

#[test]
fn test_validate_page_name_rejects_empty_canonical_name() {
    let result = validate_page_name("   \n\t  ");
    assert_eq!(result, Err(PageNameValidationError::EmptyCanonicalName));
}

#[test]
fn test_validate_rename_target_rejects_canonical_key_collision() {
    let mut document = crate::core::document::Document::new();
    document.get_or_create_page("Alpha".to_string());
    document.get_or_create_page("Beta".to_string());

    let result = validate_rename_target(&document, &PageKey::from_name("Alpha"), "  beta ");
    assert_eq!(
        result,
        Err(PageNameValidationError::CanonicalKeyCollision {
            key: PageKey::from_name("  beta "),
        })
    );
}
