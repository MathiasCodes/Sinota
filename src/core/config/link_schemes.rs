//! Link scheme configuration (`[links.schemes]`, `spec/15-configuration.md` §3.12).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

/// Built-in link schemes and their default symbols.
pub const BUILT_IN_LINK_SCHEME_SYMBOLS: [(&str, &str); 4] = [
    ("http", "🌐"),
    ("https", "🌐"),
    ("mailto", "✉"),
    ("tel", "☎"),
];

/// Built-in schemes detected by the scheme rule (written without `//`).
const BUILT_IN_SCHEME_RULE_SCHEMES: [&str; 2] = ["mailto", "tel"];

/// Top-level `[links]` configuration group.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LinksConfig {
    /// Configured scheme → symbol entries as written in `config.toml`.
    pub schemes: BTreeMap<String, String>,
}

/// Effective link scheme table: built-in entries overlaid with valid
/// configured entries. Scheme names are stored in lower case.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct LinkSchemeTable {
    symbols: BTreeMap<String, String>,
    scheme_rule_schemes: BTreeSet<String>,
}

impl Default for LinkSchemeTable {
    fn default() -> Self {
        Self {
            symbols: BUILT_IN_LINK_SCHEME_SYMBOLS
                .iter()
                .map(|(scheme, symbol)| (scheme.to_string(), symbol.to_string()))
                .collect(),
            scheme_rule_schemes: BUILT_IN_SCHEME_RULE_SCHEMES
                .iter()
                .map(|scheme| scheme.to_string())
                .collect(),
        }
    }
}

impl LinkSchemeTable {
    /// Shared table with only the built-in entries, for callers whose result
    /// cannot depend on configured schemes.
    pub fn built_in() -> &'static LinkSchemeTable {
        static BUILT_IN: OnceLock<LinkSchemeTable> = OnceLock::new();
        BUILT_IN.get_or_init(LinkSchemeTable::default)
    }

    /// Symbol shown before external links of `scheme`; empty when the scheme
    /// has no entry or its entry is the empty string. Case-insensitive.
    pub fn symbol(&self, scheme: &str) -> &str {
        self.symbols
            .get(&scheme.to_ascii_lowercase())
            .map(String::as_str)
            .unwrap_or("")
    }

    /// Whether `scheme` is detected by the scheme rule (`mailto`, `tel` and
    /// every valid configured non-built-in scheme; never `http`/`https`).
    /// Case-insensitive.
    pub fn is_recognised_by_scheme_rule(&self, scheme: &str) -> bool {
        self.scheme_rule_schemes
            .contains(&scheme.to_ascii_lowercase())
    }

    /// Effective scheme → symbol entries in lower-case scheme order.
    pub fn symbols(&self) -> impl Iterator<Item = (&str, &str)> {
        self.symbols
            .iter()
            .map(|(scheme, symbol)| (scheme.as_str(), symbol.as_str()))
    }

    /// Schemes detected by the scheme rule, in lower-case order.
    pub fn scheme_rule_schemes(&self) -> impl Iterator<Item = &str> {
        self.scheme_rule_schemes.iter().map(String::as_str)
    }
}

/// Result of resolving `[links.schemes]` into the effective table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkSchemeResolution {
    pub table: LinkSchemeTable,
    /// Configured keys that were ignored (invalid syntax or colliding after
    /// lower-casing), as written in `config.toml`, in sorted order.
    pub ignored_keys: Vec<String>,
}

impl LinksConfig {
    /// Build the effective scheme table from the built-in entries and the
    /// valid configured entries.
    pub fn resolve_schemes(&self) -> LinkSchemeResolution {
        let mut by_normalised: BTreeMap<String, Vec<(&String, &String)>> = BTreeMap::new();
        let mut ignored_keys = Vec::new();

        for (key, symbol) in &self.schemes {
            if is_valid_scheme_name(key) {
                by_normalised
                    .entry(key.to_ascii_lowercase())
                    .or_default()
                    .push((key, symbol));
            } else {
                ignored_keys.push(key.clone());
            }
        }

        let mut table = LinkSchemeTable::default();
        for (scheme, entries) in by_normalised {
            if let [(_, symbol)] = entries.as_slice() {
                table.symbols.insert(scheme.clone(), (*symbol).clone());
                if !is_built_in_scheme(&scheme) {
                    table.scheme_rule_schemes.insert(scheme);
                }
            } else {
                ignored_keys.extend(entries.into_iter().map(|(key, _)| key.clone()));
            }
        }
        ignored_keys.sort();

        LinkSchemeResolution {
            table,
            ignored_keys,
        }
    }
}

/// Built-in keys only set their symbol; they never change scheme-rule
/// recognition.
fn is_built_in_scheme(scheme: &str) -> bool {
    BUILT_IN_LINK_SCHEME_SYMBOLS
        .iter()
        .any(|(built_in, _)| *built_in == scheme)
}

/// `[A-Za-z][A-Za-z0-9+.-]*`
fn is_valid_scheme_name(key: &str) -> bool {
    let mut chars = key.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic())
        && chars.all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '.' | '-'))
}
