use super::{ParseWarning, ParsedBlock};
use crate::core::markdown::parser::references;
use std::collections::HashSet;
use uuid::Uuid;

/// Repair missing IDs in referenced blocks.
pub(super) fn repair_missing_ids(blocks: &mut [ParsedBlock]) -> Vec<ParseWarning> {
    let mut warnings = Vec::new();
    let references = references::extract_block_references(blocks);

    for ref_str in references {
        if let Ok(ref_uuid) = Uuid::parse_str(&ref_str)
            && find_and_repair_block(blocks, ref_uuid, &mut warnings).is_none()
        {
            warnings.push(ParseWarning {
                line_number: 0,
                message: format!(
                    "Orphaned block reference: (({})) - referenced block does not exist",
                    ref_str
                ),
            });
        }
    }

    warnings
}

fn find_and_repair_block(
    blocks: &mut [ParsedBlock],
    target_uuid: Uuid,
    warnings: &mut Vec<ParseWarning>,
) -> Option<usize> {
    for block in blocks {
        if block.id == target_uuid {
            if !block.properties.contains_key("id") {
                block
                    .properties
                    .insert("id".to_string(), target_uuid.to_string());
                warnings.push(ParseWarning {
                    line_number: block.line_number,
                    message: format!(
                        "Block referenced but missing id:: property - assigned permanent ID: {}",
                        target_uuid
                    ),
                });
            }
            return Some(block.line_number);
        }

        if let Some(line_number) = find_and_repair_block(&mut block.children, target_uuid, warnings)
        {
            return Some(line_number);
        }
    }

    None
}

/// Detect and repair duplicate block IDs (MD-E3).
pub(super) fn repair_duplicate_ids(blocks: &mut [ParsedBlock]) -> Vec<ParseWarning> {
    repair_duplicate_ids_collect(blocks).0
}

/// Like [`repair_duplicate_ids`], also returning the duplicated UUIDs (one entry
/// per repaired occurrence, in document order) so callers can log them with
/// the page key.
pub(super) fn repair_duplicate_ids_collect(
    blocks: &mut [ParsedBlock],
) -> (Vec<ParseWarning>, Vec<Uuid>) {
    let mut warnings = Vec::new();
    let mut repaired = Vec::new();
    let mut seen_ids = HashSet::new();

    repair_duplicate_ids_recursive(blocks, &mut seen_ids, &mut warnings, &mut repaired);

    (warnings, repaired)
}

/// Identity of an `id::` value: the parsed UUID when it parses (any spelling),
/// otherwise the raw text.
#[derive(PartialEq, Eq, Hash)]
enum IdKey {
    Uuid(Uuid),
    Raw(String),
}

fn id_key(value: &str) -> IdKey {
    match Uuid::parse_str(value) {
        Ok(uuid) => IdKey::Uuid(uuid),
        Err(_) => IdKey::Raw(value.to_string()),
    }
}

fn repair_duplicate_ids_recursive(
    blocks: &mut [ParsedBlock],
    seen_ids: &mut HashSet<IdKey>,
    warnings: &mut Vec<ParseWarning>,
    repaired: &mut Vec<Uuid>,
) {
    for block in blocks {
        if let Some(id_value) = block.properties.get("id") {
            let key = id_key(id_value);
            if seen_ids.contains(&key) {
                let old_id = id_value.clone();
                let new_id = Uuid::new_v4();

                // The copy becomes a temporary-ID block: no `id::` property,
                // so the next save does not write it.
                block.properties.remove("id");
                block.id = new_id;
                if let IdKey::Uuid(uuid) = key {
                    repaired.push(uuid);
                }

                let text_preview = if block.text.chars().count() > 50 {
                    format!("{}...", block.text.chars().take(50).collect::<String>())
                } else {
                    block.text.clone()
                };

                warnings.push(ParseWarning {
                    line_number: block.line_number,
                    message: format!(
                        "Duplicate block ID detected: {} - later occurrence uses temporary ID {} for block: \"{}\"",
                        old_id, new_id, text_preview
                    ),
                });
            } else {
                seen_ids.insert(key);
            }
        }

        repair_duplicate_ids_recursive(&mut block.children, seen_ids, warnings, repaired);
    }
}
