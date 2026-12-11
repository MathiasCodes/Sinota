use crate::core::document::{Document, PageKey};
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PropertyValueMatch {
    pub canonical_value: String,
    pub display_value: String,
    pub pages: Vec<PageKey>,
}

#[derive(Debug, Clone, Default)]
pub(super) struct PropertyBrowseIndex {
    page_contributions: HashMap<PageKey, PagePropertyContribution>,
    keys: BTreeSet<String>,
    values_by_key: HashMap<String, BTreeMap<String, AggregatedPropertyValue>>,
}

#[derive(Debug, Clone, Default)]
struct PagePropertyContribution {
    keys: BTreeMap<String, PagePropertyContributionKind>,
}

#[derive(Debug, Clone, Default)]
enum PagePropertyContributionKind {
    #[default]
    Scalar,
    ScalarValue {
        canonical_value: String,
        display_value: String,
    },
    MultiValue {
        values: BTreeMap<String, String>,
    },
}

#[derive(Debug, Clone, Default)]
struct AggregatedPropertyValue {
    display_forms: BTreeSet<String>,
    pages: Vec<PageKey>,
}

impl PropertyBrowseIndex {
    pub(super) fn clear(&mut self) {
        self.page_contributions.clear();
        self.keys.clear();
        self.values_by_key.clear();
    }

    pub(super) fn rebuild_from_document(&mut self, document: &Document) {
        self.clear();

        for page in document.pages() {
            self.rebuild_for_page(&page.key, document);
        }
    }

    pub(super) fn rebuild_for_page(&mut self, page_key: &PageKey, document: &Document) {
        if let Some(contribution) = build_page_contribution(document, page_key) {
            self.page_contributions
                .insert(page_key.clone(), contribution);
        } else {
            self.page_contributions.remove(page_key);
        }

        self.rebuild_aggregates();
    }

    pub(super) fn property_keys(&self) -> Vec<String> {
        self.keys.iter().cloned().collect()
    }

    pub(super) fn has_property_key(&self, key: &str) -> bool {
        self.keys.contains(&canonical_property_key(key))
    }

    pub(super) fn pages_with_property_key(&self, key: &str) -> Vec<PageKey> {
        let canonical_key = canonical_property_key(key);
        let mut pages: Vec<_> = self
            .page_contributions
            .iter()
            .filter(|(_, contribution)| contribution.keys.contains_key(&canonical_key))
            .map(|(page_key, _)| page_key.clone())
            .collect();
        pages.sort_by(|a, b| a.as_str().cmp(b.as_str()));
        pages
    }

    pub(super) fn property_values(&self, key: &str) -> Vec<PropertyValueMatch> {
        let canonical_key = canonical_property_key(key);
        self.values_by_key
            .get(&canonical_key)
            .into_iter()
            .flat_map(|values| values.iter())
            .map(|(canonical_value, aggregated)| PropertyValueMatch {
                canonical_value: canonical_value.clone(),
                display_value: select_best_display_form(&aggregated.display_forms)
                    .unwrap_or_else(|| canonical_value.clone()),
                pages: aggregated.pages.clone(),
            })
            .collect()
    }

    pub(super) fn pages_with_property_value(&self, key: &str, value: &str) -> Vec<PageKey> {
        let canonical_key = canonical_property_key(key);
        let canonical_value = canonical_property_value(value);

        self.values_by_key
            .get(&canonical_key)
            .and_then(|values| values.get(&canonical_value))
            .map(|aggregated| aggregated.pages.clone())
            .unwrap_or_default()
    }

    fn rebuild_aggregates(&mut self) {
        self.keys.clear();
        self.values_by_key.clear();

        for (page_key, contribution) in &self.page_contributions {
            for (key, kind) in &contribution.keys {
                self.keys.insert(key.clone());

                match kind {
                    PagePropertyContributionKind::Scalar => {}
                    PagePropertyContributionKind::ScalarValue {
                        canonical_value,
                        display_value,
                    } => {
                        let aggregated = self
                            .values_by_key
                            .entry(key.clone())
                            .or_default()
                            .entry(canonical_value.clone())
                            .or_default();
                        aggregated.display_forms.insert(display_value.clone());
                        aggregated.pages.push(page_key.clone());
                    }
                    PagePropertyContributionKind::MultiValue { values } => {
                        for (canonical_value, display_value) in values {
                            let aggregated = self
                                .values_by_key
                                .entry(key.clone())
                                .or_default()
                                .entry(canonical_value.clone())
                                .or_default();
                            aggregated.display_forms.insert(display_value.clone());
                            aggregated.pages.push(page_key.clone());
                        }
                    }
                }
            }
        }

        for values in self.values_by_key.values_mut() {
            for aggregated in values.values_mut() {
                aggregated.pages.sort_by(|a, b| a.as_str().cmp(b.as_str()));
                aggregated.pages.dedup_by(|a, b| a == b);
            }
        }
    }
}

fn build_page_contribution(
    document: &Document,
    page_key: &PageKey,
) -> Option<PagePropertyContribution> {
    let page = document.get_page(page_key)?;
    if page.is_default() || page.key.is_journal() {
        return None;
    }

    let mut contribution = PagePropertyContribution::default();

    for block_id in &page.root_blocks {
        let Some(block) = document.get_block(block_id) else {
            continue;
        };

        if !block.is_property_block() {
            break;
        }

        let Some((key, value)) = block.parse_property_line() else {
            continue;
        };

        let canonical_key = canonical_property_key(&key);
        if canonical_key.is_empty() {
            continue;
        }

        if canonical_key == "tags" {
            let mut values = match contribution.keys.remove(&canonical_key) {
                Some(PagePropertyContributionKind::MultiValue { values }) => values,
                _ => BTreeMap::new(),
            };

            for raw_value in value
                .split(',')
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                let canonical_value = canonical_property_value(raw_value);
                if canonical_value.is_empty() {
                    continue;
                }

                values
                    .entry(canonical_value)
                    .and_modify(|existing| *existing = preferred_display_form(existing, raw_value))
                    .or_insert_with(|| raw_value.to_string());
            }

            contribution.keys.insert(
                canonical_key,
                PagePropertyContributionKind::MultiValue { values },
            );
            continue;
        }

        let trimmed_value = value.trim();
        let kind = if trimmed_value.is_empty() {
            PagePropertyContributionKind::Scalar
        } else {
            PagePropertyContributionKind::ScalarValue {
                canonical_value: canonical_property_value(trimmed_value),
                display_value: trimmed_value.to_string(),
            }
        };
        contribution.keys.insert(canonical_key, kind);
    }

    if contribution.keys.is_empty() {
        None
    } else {
        Some(contribution)
    }
}

fn canonical_property_key(key: &str) -> String {
    key.trim().to_ascii_lowercase()
}

fn canonical_property_value(value: &str) -> String {
    value.trim().to_ascii_lowercase()
}

fn preferred_display_form(current: &str, candidate: &str) -> String {
    let current_score = display_form_sort_key(current);
    let candidate_score = display_form_sort_key(candidate);

    if candidate_score < current_score {
        candidate.to_string()
    } else {
        current.to_string()
    }
}

fn select_best_display_form(forms: &BTreeSet<String>) -> Option<String> {
    forms
        .iter()
        .min_by_key(|form| display_form_sort_key(form))
        .cloned()
}

fn display_form_sort_key(value: &str) -> (bool, String, String) {
    let starts_uppercase = value
        .chars()
        .find(|ch| !ch.is_whitespace())
        .map(|ch| ch.is_uppercase())
        .unwrap_or(false);

    (!starts_uppercase, value.to_lowercase(), value.to_string())
}
