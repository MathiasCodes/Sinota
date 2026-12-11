use crate::core::document::{Document, PageKey};

const FORBIDDEN_PAGE_NAME_CHARS: [char; 8] = ['\\', ':', '*', '?', '"', '<', '>', '|'];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageNameValidationError {
    EmptyCanonicalName,
    ForbiddenCharacter {
        character: char,
    },
    /// The part before the first `.` is a Windows-reserved device name.
    ReservedName {
        name: String,
    },
    CanonicalKeyCollision {
        key: PageKey,
    },
}

impl PageNameValidationError {
    /// Localised, user-facing reason for a rejected page name.
    pub fn message(&self) -> String {
        match self {
            Self::EmptyCanonicalName => rust_i18n::t!("page_name.empty").to_string(),
            Self::ForbiddenCharacter { character } => rust_i18n::t!(
                "page_name.forbidden_character",
                character => character.to_string()
            )
            .to_string(),
            Self::ReservedName { name } => {
                rust_i18n::t!("page_name.reserved", name => name.clone()).to_string()
            }
            Self::CanonicalKeyCollision { .. } => {
                rust_i18n::t!("dialogs.rename_page.hint_collision").to_string()
            }
        }
    }
}

fn is_reserved_device_name(stem: &str) -> bool {
    let upper = stem.to_uppercase();
    match upper.as_str() {
        "CON" | "PRN" | "AUX" | "NUL" => true,
        _ => {
            let bytes = upper.as_bytes();
            bytes.len() == 4
                && (upper.starts_with("COM") || upper.starts_with("LPT"))
                && (b'1'..=b'9').contains(&bytes[3])
        }
    }
}

fn reserved_name_in(name: &str) -> Option<String> {
    let before_dot = name.split('.').next().unwrap_or("");
    let stem = before_dot.trim_end_matches(' ');
    is_reserved_device_name(stem).then(|| stem.to_string())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageNameValidation {
    pub canonical_key: PageKey,
}

pub fn validate_page_name(name: &str) -> Result<PageNameValidation, PageNameValidationError> {
    if let Some(character) = name.chars().find(|c| FORBIDDEN_PAGE_NAME_CHARS.contains(c)) {
        return Err(PageNameValidationError::ForbiddenCharacter { character });
    }

    let canonical_key = PageKey::from_name(name);
    if canonical_key.as_str().is_empty() {
        return Err(PageNameValidationError::EmptyCanonicalName);
    }

    if let Some(name) = reserved_name_in(name) {
        return Err(PageNameValidationError::ReservedName { name });
    }

    Ok(PageNameValidation { canonical_key })
}

pub fn validate_rename_target(
    document: &Document,
    current_key: &PageKey,
    new_name: &str,
) -> Result<PageNameValidation, PageNameValidationError> {
    let validation = validate_page_name(new_name)?;
    if &validation.canonical_key != current_key
        && document.get_page(&validation.canonical_key).is_some()
    {
        return Err(PageNameValidationError::CanonicalKeyCollision {
            key: validation.canonical_key.clone(),
        });
    }

    Ok(validation)
}
