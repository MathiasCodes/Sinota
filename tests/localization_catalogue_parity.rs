use serde_yaml::{Mapping, Value};
use std::collections::BTreeSet;
use std::fs;

const ENGLISH_PATH: &str = "locales/en.yml";
const GERMAN_PATH: &str = "locales/de.yml";

fn flatten(value: &Value, prefix: &str, keys: &mut BTreeSet<String>) -> Result<(), String> {
    match value {
        Value::Mapping(mapping) => {
            if mapping.is_empty() && prefix.is_empty() {
                return Err("root mapping is empty".to_owned());
            }
            for (key, child) in mapping {
                let key = key
                    .as_str()
                    .ok_or_else(|| format!("non-string mapping key under {prefix:?}"))?;
                let path = if prefix.is_empty() {
                    key.to_owned()
                } else {
                    format!("{prefix}.{key}")
                };
                flatten(child, &path, keys)?;
            }
        }
        Value::Sequence(_) | Value::Null => {
            return Err(format!("invalid non-leaf value at {prefix:?}"));
        }
        _ if !prefix.is_empty() => {
            keys.insert(prefix.to_owned());
        }
        _ => return Err("root is not a mapping".to_owned()),
    }
    Ok(())
}

fn key_set(value: &Value, filename: &str) -> Result<BTreeSet<String>, String> {
    let mut keys = BTreeSet::new();
    flatten(value, "", &mut keys).map_err(|error| format!("{filename}: {error}"))?;
    if keys.is_empty() {
        return Err(format!("{filename}: catalogue has no leaf keys"));
    }
    Ok(keys)
}

fn read_catalogue(filename: &str) -> Result<Value, String> {
    let source = fs::read_to_string(filename).map_err(|error| format!("{filename}: {error}"))?;
    serde_yaml::from_str(&source).map_err(|error| format!("{filename}: malformed YAML: {error}"))
}

fn assert_parity(english: &Value, german: &Value) -> Result<(), String> {
    let english_keys = key_set(english, ENGLISH_PATH)?;
    let german_keys = key_set(german, GERMAN_PATH)?;
    let mut failures = Vec::new();
    failures.extend(
        english_keys
            .difference(&german_keys)
            .map(|path| format!("German missing {path}")),
    );
    failures.extend(
        german_keys
            .difference(&english_keys)
            .map(|path| format!("German extra {path}")),
    );
    failures.sort();
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("\n"))
    }
}

fn parsed_catalogues() -> (Value, Value) {
    (
        read_catalogue(ENGLISH_PATH).unwrap_or_else(|error| panic!("{error}")),
        read_catalogue(GERMAN_PATH).unwrap_or_else(|error| panic!("{error}")),
    )
}

fn set_leaf(value: &mut Value, path: &[&str], replacement: Value) {
    let mut current = value;
    for part in &path[..path.len() - 1] {
        current = current
            .as_mapping_mut()
            .unwrap()
            .get_mut(Value::String((*part).to_owned()))
            .unwrap();
    }
    current
        .as_mapping_mut()
        .unwrap()
        .insert(Value::String(path[path.len() - 1].to_owned()), replacement);
}

fn remove_leaf(value: &mut Value, path: &[&str]) {
    let mut current = value;
    for part in &path[..path.len() - 1] {
        current = current
            .as_mapping_mut()
            .unwrap()
            .get_mut(Value::String((*part).to_owned()))
            .unwrap();
    }
    current
        .as_mapping_mut()
        .unwrap()
        .remove(Value::String(path[path.len() - 1].to_owned()));
}

fn add_leaf(value: &mut Value, path: &[&str], text: &str) {
    let mut current = value;
    for part in &path[..path.len() - 1] {
        let mapping = current.as_mapping_mut().unwrap();
        current = mapping
            .entry(Value::String((*part).to_owned()))
            .or_insert_with(|| Value::Mapping(Mapping::new()));
    }
    current.as_mapping_mut().unwrap().insert(
        Value::String(path[path.len() - 1].to_owned()),
        Value::String(text.to_owned()),
    );
}

fn reversed_mapping_order(value: Value) -> Value {
    match value {
        Value::Mapping(mapping) => {
            let entries = mapping.into_iter().collect::<Vec<_>>();
            let mut reversed = Mapping::new();
            for (key, child) in entries.into_iter().rev() {
                reversed.insert(key, reversed_mapping_order(child));
            }
            Value::Mapping(reversed)
        }
        other => other,
    }
}

#[test]
fn checked_in_catalogues_have_identical_leaf_keys() {
    let (english, german) = parsed_catalogues();
    assert_parity(&english, &german).unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn rejects_german_missing_key() {
    let (english, mut german) = parsed_catalogues();
    remove_leaf(&mut german, &["status_bar", "link_prefix"]);
    assert!(
        assert_parity(&english, &german)
            .unwrap_err()
            .contains("German missing status_bar.link_prefix")
    );
}

#[test]
fn rejects_german_only_key() {
    let (english, mut german) = parsed_catalogues();
    add_leaf(&mut german, &["parity", "german_only"], "Nur Deutsch");
    assert!(
        assert_parity(&english, &german)
            .unwrap_err()
            .contains("German extra parity.german_only")
    );
}

#[test]
fn rejects_english_missing_key() {
    let (mut english, german) = parsed_catalogues();
    remove_leaf(&mut english, &["status_bar", "link_prefix"]);
    assert!(
        assert_parity(&english, &german)
            .unwrap_err()
            .contains("German extra status_bar.link_prefix")
    );
}

#[test]
fn rejects_english_only_key() {
    let (mut english, german) = parsed_catalogues();
    add_leaf(&mut english, &["parity", "english_only"], "English only");
    assert!(
        assert_parity(&english, &german)
            .unwrap_err()
            .contains("German missing parity.english_only")
    );
}

#[test]
fn translation_text_and_mapping_order_do_not_affect_parity() {
    let (mut english, mut german) = parsed_catalogues();
    set_leaf(
        &mut english,
        &["status_bar", "link_prefix"],
        Value::String("Changed".to_owned()),
    );
    set_leaf(
        &mut german,
        &["status_bar", "link_prefix"],
        Value::String("Geändert".to_owned()),
    );
    assert_parity(&english, &reversed_mapping_order(german)).unwrap();
}

#[test]
fn rejects_empty_or_invalid_roots_with_filename() {
    assert!(
        key_set(&Value::Mapping(Mapping::new()), ENGLISH_PATH)
            .unwrap_err()
            .contains(ENGLISH_PATH)
    );
    assert!(
        key_set(&Value::Sequence(Vec::new()), GERMAN_PATH)
            .unwrap_err()
            .contains(GERMAN_PATH)
    );
}
