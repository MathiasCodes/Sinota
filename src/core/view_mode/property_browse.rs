use crate::core::document::{Document, PageKey};
use crate::core::index::LinkIndex;

use super::ViewMode;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PropertyBrowseTarget {
    Key {
        property_key: String,
    },
    Value {
        property_key: String,
        property_value: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PropertyBrowseRow {
    ValueGroup {
        property_key: String,
        canonical_value: String,
        display_value: String,
        page_count: usize,
    },
    SourcePage {
        page_key: PageKey,
        display_name: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SelectedPropertyBrowseRowIdentity {
    PropertyValueTarget {
        property_key: String,
        property_value: String,
    },
    SourcePage {
        page_key: PageKey,
    },
}

impl SelectedPropertyBrowseRowIdentity {
    pub(crate) fn property_value_target(&self) -> Option<(&str, &str)> {
        match self {
            Self::PropertyValueTarget {
                property_key,
                property_value,
            } => Some((property_key, property_value)),
            Self::SourcePage { .. } => None,
        }
    }

    pub(crate) fn source_page_key(&self) -> Option<&PageKey> {
        match self {
            Self::SourcePage { page_key } => Some(page_key),
            Self::PropertyValueTarget { .. } => None,
        }
    }
}

impl ViewMode {
    pub(crate) fn selected_property_browse_row_identity(
        &self,
        position: Option<usize>,
        document: &Document,
        link_index: &LinkIndex,
    ) -> Option<SelectedPropertyBrowseRowIdentity> {
        let position = position?;
        match self {
            ViewMode::PropertyKeyTarget { property_key } => {
                match crate::core::view_mode::property_key_row_at_position(
                    link_index,
                    property_key,
                    position,
                )? {
                    PropertyBrowseRow::ValueGroup {
                        property_key,
                        canonical_value,
                        ..
                    } => Some(SelectedPropertyBrowseRowIdentity::PropertyValueTarget {
                        property_key,
                        property_value: canonical_value,
                    }),
                    PropertyBrowseRow::SourcePage { .. } => None,
                }
            }
            ViewMode::PropertyValueTarget {
                property_key,
                property_value,
            } => match crate::core::view_mode::property_value_row_at_position(
                document,
                link_index,
                property_key,
                property_value,
                position,
            )? {
                PropertyBrowseRow::SourcePage { page_key, .. }
                    if document.get_page(&page_key).is_some() =>
                {
                    Some(SelectedPropertyBrowseRowIdentity::SourcePage { page_key })
                }
                PropertyBrowseRow::SourcePage { .. } | PropertyBrowseRow::ValueGroup { .. } => None,
            },
            _ => None,
        }
    }
}

impl PropertyBrowseRow {
    pub fn source_page_key(&self) -> Option<&PageKey> {
        match self {
            PropertyBrowseRow::SourcePage { page_key, .. } => Some(page_key),
            PropertyBrowseRow::ValueGroup { .. } => None,
        }
    }

    pub fn child_target(&self) -> Option<PropertyBrowseTarget> {
        match self {
            PropertyBrowseRow::ValueGroup {
                property_key,
                canonical_value,
                ..
            } => Some(PropertyBrowseTarget::Value {
                property_key: property_key.clone(),
                property_value: canonical_value.clone(),
            }),
            PropertyBrowseRow::SourcePage { .. } => None,
        }
    }
}

pub fn parse_property_target_query(query: &str) -> Option<PropertyBrowseTarget> {
    let trimmed = query.trim();
    let (prefix, remainder) = trimmed.split_once(':')?;
    if !prefix.eq_ignore_ascii_case("property") {
        return None;
    }

    let remainder = normalize_property_segment(remainder);
    if remainder.is_empty() {
        return None;
    }

    if let Some((key, value)) = remainder.split_once('/') {
        let property_key = normalize_property_segment(key);
        let property_value = normalize_property_segment(value);
        if property_key.is_empty() || property_value.is_empty() {
            return None;
        }
        return Some(PropertyBrowseTarget::Value {
            property_key,
            property_value,
        });
    }

    Some(PropertyBrowseTarget::Key {
        property_key: remainder,
    })
}

pub fn property_target_title(target: &PropertyBrowseTarget) -> String {
    match target {
        PropertyBrowseTarget::Key { property_key } => format!("property:{property_key}"),
        PropertyBrowseTarget::Value {
            property_key,
            property_value,
        } => format!("property:{property_key}/{property_value}"),
    }
}

pub fn collect_property_key_rows(link_index: &LinkIndex, key: &str) -> Vec<PropertyBrowseRow> {
    let property_key = normalize_property_segment(key);
    link_index
        .property_values(&property_key)
        .into_iter()
        .map(|value| PropertyBrowseRow::ValueGroup {
            property_key: property_key.clone(),
            canonical_value: value.canonical_value,
            display_value: value.display_value,
            page_count: value.pages.len(),
        })
        .collect()
}

pub fn collect_property_value_rows(
    document: &Document,
    link_index: &LinkIndex,
    key: &str,
    value: &str,
) -> Vec<PropertyBrowseRow> {
    let property_key = normalize_property_segment(key);
    let property_value = normalize_property_segment(value);

    link_index
        .pages_with_property_value(&property_key, &property_value)
        .into_iter()
        .map(|page_key| {
            let display_name = document
                .get_page(&page_key)
                .map(|page| page.display_name.clone())
                .unwrap_or_else(|| page_key.as_str().to_string());
            PropertyBrowseRow::SourcePage {
                page_key,
                display_name,
            }
        })
        .collect()
}

pub fn property_key_row_at_position(
    link_index: &LinkIndex,
    key: &str,
    position: usize,
) -> Option<PropertyBrowseRow> {
    collect_property_key_rows(link_index, key)
        .into_iter()
        .nth(position)
}

pub fn property_value_row_at_position(
    document: &Document,
    link_index: &LinkIndex,
    key: &str,
    value: &str,
    position: usize,
) -> Option<PropertyBrowseRow> {
    collect_property_value_rows(document, link_index, key, value)
        .into_iter()
        .nth(position)
}

pub fn remap_property_browse_row_position(
    row_count: usize,
    preferred_position: Option<usize>,
) -> Option<usize> {
    if row_count == 0 {
        None
    } else {
        Some(preferred_position.unwrap_or(0).min(row_count - 1))
    }
}

fn normalize_property_segment(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}
