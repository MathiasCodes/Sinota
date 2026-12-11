//! Deterministic committed command-reference generation.
//!
//! This façade deliberately consumes the compiled registry only. It does not
//! read canonical specifications, the Product Owner oracle, or environment data.

use crate::ui::keymap_config::{
    RegistryDimension, command_registry, command_registry_namespaces,
    input_normalization_identities, permanent_keymap_aliases, validate_key_sequence,
};
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const COMMANDS_FILE: &str = "COMMANDS.md";
const STANDARD_KEYMAP_FILE: &str = "STANDARD_KEYMAP.md";
const KEYMAP_EXAMPLE_FILE: &str = "keymap.example.toml";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandReferences {
    commands: String,
    standard_keymap: String,
    keymap_example: String,
}

impl CommandReferences {
    fn files(&self) -> [(&'static str, &str); 3] {
        [
            (COMMANDS_FILE, &self.commands),
            (STANDARD_KEYMAP_FILE, &self.standard_keymap),
            (KEYMAP_EXAMPLE_FILE, &self.keymap_example),
        ]
    }
}

#[derive(Debug)]
pub enum CommandReferenceError {
    Io { path: PathBuf, source: io::Error },
    Stale { paths: Vec<PathBuf> },
    Registry(String),
}

impl fmt::Display for CommandReferenceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => write!(formatter, "{}: {source}", path.display()),
            Self::Stale { paths } => write!(
                formatter,
                "generated command references are missing or stale: {}",
                paths
                    .iter()
                    .map(|path| path.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Self::Registry(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for CommandReferenceError {}

/// Produces all committed reference contents in memory from the compiled registry.
pub fn generate_command_references() -> Result<CommandReferences, CommandReferenceError> {
    validate_aliases()?;
    Ok(CommandReferences {
        commands: generate_commands_markdown(),
        standard_keymap: generate_standard_keymap_markdown(),
        keymap_example: generate_keymap_example(),
    })
}

/// Replaces the three committed root artifacts with the exact generated contents.
pub fn write_command_references(root: &Path) -> Result<(), CommandReferenceError> {
    for (name, contents) in generate_command_references()?.files() {
        write_file(&root.join(name), contents)?;
    }
    Ok(())
}

/// Verifies the three committed root artifacts without modifying the filesystem.
pub fn check_command_references(root: &Path) -> Result<(), CommandReferenceError> {
    let stale = generate_command_references()?
        .files()
        .into_iter()
        .filter_map(|(name, expected)| {
            let path = root.join(name);
            match fs::read_to_string(&path) {
                Ok(actual) if actual == expected => None,
                Ok(_) | Err(_) => Some(path),
            }
        })
        .collect::<Vec<_>>();

    if stale.is_empty() {
        Ok(())
    } else {
        Err(CommandReferenceError::Stale { paths: stale })
    }
}

fn write_file(path: &Path, contents: &str) -> Result<(), CommandReferenceError> {
    fs::write(path, contents).map_err(|source| CommandReferenceError::Io {
        path: path.to_path_buf(),
        source,
    })
}

fn generate_commands_markdown() -> String {
    let mut entries = command_registry().iter().collect::<Vec<_>>();
    entries.sort_by_key(|entry| entry.id);

    let mut output = String::from(
        "# Sinota Command Reference\n\n\
         Generated from Sinota's compiled command registry. This is a reference, not a product specification.\n\n\
         | Command ID | Descriptor | Availability | Command List | Labels | Namespace | Standard keys |\n\
         | --- | --- | --- | --- | --- | --- | --- |\n",
    );
    for entry in entries {
        let availability = format_tokens(entry.availability);
        let labels = match entry.labels.interpolation_index {
            Some(index) => format!(
                "`{}`; `{}` (index {index})",
                entry.labels.short_key, entry.labels.long_key
            ),
            None => format!("`{}`; `{}`", entry.labels.short_key, entry.labels.long_key),
        };
        let namespace = entry
            .namespace_path
            .iter()
            .map(|id| {
                command_registry_namespaces()
                    .iter()
                    .find(|namespace| namespace.id == *id)
                    .map(|namespace| namespace.namespace_id)
                    .unwrap_or("unknown")
            })
            .collect::<Vec<_>>()
            .join(" / ");
        let standard_keys = if entry.standard_sequences.is_empty() {
            "Unbound by standard keymap".to_owned()
        } else {
            entry
                .standard_sequences
                .iter()
                .map(|sequence| {
                    format!(
                        "`{}` ({})",
                        sequence.keys,
                        format_tokens(sequence.applicability)
                    )
                })
                .collect::<Vec<_>>()
                .join("; ")
        };
        let visibility = match entry.command_list_visibility {
            crate::ui::keymap_config::CommandListVisibility::Executable => "executable",
            crate::ui::keymap_config::CommandListVisibility::TableOnly => "table only",
        };
        let namespace = if namespace.is_empty() {
            "—"
        } else {
            &namespace
        };
        output.push_str(&format!(
            "| `{}` | `{:?}` | {} | {} | {} | {} | {} |\n",
            entry.id, entry.descriptor, availability, visibility, labels, namespace, standard_keys
        ));
    }
    output
}

fn generate_standard_keymap_markdown() -> String {
    let aliases = permanent_keymap_aliases();
    let mut rows = command_registry()
        .iter()
        .flat_map(|entry| {
            entry.standard_sequences.iter().map(move |sequence| {
                let alias = aliases
                    .iter()
                    .any(|alias| alias.command_id == entry.id && alias.keys == sequence.keys);
                (sequence.keys, entry.id, sequence.applicability, alias)
            })
        })
        .collect::<Vec<_>>();
    rows.sort_by(|left, right| left.0.cmp(right.0).then(left.1.cmp(right.1)));

    let mut output = String::from(
        "# Sinota Standard Keymap\n\n\
         Generated from Sinota's compiled command registry. This is a reference, not a product specification.\n\n\
         ## Standard sequences\n\n\
         | Sequence | Command ID | Applicability | Classification |\n\
         | --- | --- | --- | --- |\n",
    );
    for (keys, command_id, applicability, alias) in rows {
        let classification = if alias {
            "Permanent alias"
        } else {
            "Standard binding"
        };
        output.push_str(&format!(
            "| `{keys}` | `{command_id}` | {} | {classification} |\n",
            format_tokens(applicability)
        ));
    }

    output.push_str("\n## Input-normalization identities\n\n");
    output.push_str("These identities normalize terminal input before matching. They do not create hidden standard bindings.\n\n");
    output.push_str("| Input identity | Canonical key | Notes |\n| --- | --- | --- |\n");
    for identity in input_normalization_identities() {
        output.push_str(&format!(
            "| {} | `{}` | {} |\n",
            identity.input, identity.canonical_key, identity.note
        ));
    }
    output
}

fn generate_keymap_example() -> String {
    let mut entries = command_registry().iter().collect::<Vec<_>>();
    entries.sort_by_key(|entry| entry.id);

    let mut output = String::from(
        "# Sinota Keymap Configuration (generated example)\n#\n\
         # Every public registry command is configurable. Uncomment one command section\n\
         # and adjust its key list; a configured list replaces that command's standard keys.\n\n\
         [keymap]\n\
         disable_defaults = false\n\n",
    );
    for entry in entries {
        output.push_str(&format!("# [commands.{}]\n", entry.id));
        if let Some(keys) = first_parseable_standard_sequence(entry.standard_sequences) {
            output.push_str(&format!("# keys = [\"{keys}\"]\n"));
        } else {
            output.push_str("# disabled = true\n");
        }
        output.push('\n');
    }
    let _ = output.pop();
    output
}

fn first_parseable_standard_sequence(
    sequences: &[crate::ui::keymap_config::StandardSequence],
) -> Option<&'static str> {
    sequences
        .iter()
        .find(|sequence| validate_key_sequence(sequence.keys).is_ok())
        .map(|sequence| sequence.keys)
}

fn format_tokens(tokens: &[crate::ui::keymap_config::RegistryToken]) -> String {
    tokens
        .iter()
        .map(|token| {
            let dimension = match token.dimension {
                RegistryDimension::Surface => "surface",
                RegistryDimension::Mode => "mode",
                RegistryDimension::View => "view",
                RegistryDimension::Selection => "selection",
                RegistryDimension::PageKind => "page_kind",
                RegistryDimension::TableEditor => "table_editor",
                RegistryDimension::Dialog => "dialog",
                RegistryDimension::Requires => "requires",
                RegistryDimension::Behavior => "behavior",
                RegistryDimension::InputOwner => "input_owner",
                RegistryDimension::BestEffort => "best_effort",
            };
            if token.dimension == RegistryDimension::BestEffort {
                dimension.to_owned()
            } else {
                format!("{dimension}:{}", token.value)
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn validate_aliases() -> Result<(), CommandReferenceError> {
    for alias in permanent_keymap_aliases() {
        let entry = command_registry()
            .iter()
            .find(|entry| entry.id == alias.command_id)
            .ok_or_else(|| {
                CommandReferenceError::Registry(format!(
                    "unknown alias command '{}'",
                    alias.command_id
                ))
            })?;
        if !entry
            .standard_sequences
            .iter()
            .any(|sequence| sequence.keys == alias.keys)
        {
            return Err(CommandReferenceError::Registry(format!(
                "permanent alias '{}' is not a standard sequence for '{}'",
                alias.keys, alias.command_id
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::keymap_config::{
        CommandBindingConfig, CommandWhenConfig, KeyBindingSpec, KeymapConfig, parse_command_id,
        validate_key_sequence,
    };
    use std::collections::{BTreeMap, BTreeSet};
    use tempfile::tempdir;

    fn generated_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    }

    #[test]
    fn generated_command_references_are_fresh() {
        let generated = generate_command_references().unwrap();
        for (name, expected) in generated.files() {
            let actual = fs::read_to_string(generated_root().join(name)).unwrap();
            assert_eq!(actual, expected, "{name} is stale");
        }
    }

    #[test]
    fn generated_references_cover_the_independent_registry_fixture_and_parser_boundary() {
        let fixture: toml::Value =
            toml::from_str(include_str!("tests/fixtures/command_registry.toml")).unwrap();
        let expected = fixture["commands"]
            .as_table()
            .unwrap()
            .keys()
            .cloned()
            .collect::<BTreeSet<_>>();
        let actual = command_registry()
            .iter()
            .map(|entry| entry.id.to_owned())
            .collect::<BTreeSet<_>>();
        assert_eq!(expected.len(), 133);
        assert_eq!(actual, expected);
        for id in &expected {
            assert!(
                parse_command_id(id).is_ok(),
                "{id} must remain configurable"
            );
        }
    }

    #[test]
    fn generated_standard_keymap_lists_each_registry_pair_once_and_classifies_aliases() {
        let generated = generate_command_references().unwrap();
        let command_ids = generated
            .commands
            .lines()
            .filter_map(|line| {
                line.strip_prefix("| `")
                    .and_then(|line| line.split('`').next())
            })
            .collect::<Vec<_>>();
        assert!(command_ids.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(command_ids.len(), 133);

        let registry_pairs = command_registry()
            .iter()
            .flat_map(|entry| {
                entry
                    .standard_sequences
                    .iter()
                    .map(move |sequence| (sequence.keys, entry.id))
            })
            .collect::<Vec<_>>();
        let unique_registry_pairs = registry_pairs.iter().copied().collect::<BTreeSet<_>>();
        assert_eq!(
            registry_pairs.len(),
            unique_registry_pairs.len(),
            "the registry must not declare a standard sequence/command pair twice"
        );

        let documented_pairs = generated
            .standard_keymap
            .lines()
            .filter_map(|line| {
                let cells = line.split('|').collect::<Vec<_>>();
                (cells.len() == 6 && cells[1].starts_with(" `") && cells[2].starts_with(" `")).then(
                    || {
                        (
                            cells[1].trim().trim_matches('`'),
                            cells[2].trim().trim_matches('`'),
                        )
                    },
                )
            })
            .collect::<Vec<_>>();
        let documented_counts =
            documented_pairs
                .iter()
                .fold(BTreeMap::new(), |mut counts, pair| {
                    *counts.entry(*pair).or_insert(0) += 1;
                    counts
                });
        assert_eq!(documented_pairs.len(), unique_registry_pairs.len());
        for pair in unique_registry_pairs {
            assert_eq!(documented_counts.get(&pair), Some(&1), "{pair:?}");
        }

        assert!(!generated.standard_keymap.contains("## Permanent aliases"));
        for alias in permanent_keymap_aliases() {
            let pair = (alias.keys, alias.command_id);
            assert_eq!(documented_counts.get(&pair), Some(&1), "{pair:?}");
            assert!(generated.standard_keymap.lines().any(|line| {
                line.starts_with(&format!("| `{}` | `{}` |", alias.keys, alias.command_id))
                    && line.ends_with(" Permanent alias |")
            }));
        }

        let normalization = generated
            .standard_keymap
            .split_once("## Input-normalization identities\n\n")
            .expect("normalization reference must remain separate")
            .1;
        assert!(normalization.contains("do not create hidden standard bindings"));
        assert!(
            normalization
                .lines()
                .filter(|line| line.starts_with('|'))
                .all(|line| line.split('|').count() == 5)
        );
        assert_eq!(generate_command_references().unwrap(), generated);
    }

    #[test]
    fn generated_keymap_examples_materialize_every_registry_command_through_the_current_parser() {
        let generated = generate_command_references().unwrap();
        let entries = generated_keymap_entries(&generated.keymap_example);
        let fixture: toml::Value =
            toml::from_str(include_str!("tests/fixtures/command_registry.toml"))
                .expect("approved command registry oracle must parse");
        let expected_ids = fixture["commands"]
            .as_table()
            .expect("approved command registry oracle must contain commands")
            .keys()
            .cloned()
            .collect::<BTreeSet<_>>();
        let actual_ids = entries
            .iter()
            .map(|(id, _)| (*id).to_owned())
            .collect::<BTreeSet<_>>();

        assert_eq!(expected_ids.len(), 133);
        assert_eq!(
            entries.len(),
            133,
            "each generated command ID must appear once"
        );
        assert_eq!(
            actual_ids.len(),
            entries.len(),
            "generated command IDs must be unique"
        );
        assert_eq!(actual_ids, expected_ids);

        let mut keyed_entries = 0;
        let mut disabled_entries = 0;
        for (id, directive) in &entries {
            let materialized = format!("[commands.{id}]\n{directive}\n");
            let config: KeymapConfig = toml::from_str(&materialized)
                .unwrap_or_else(|error| panic!("{id} example must be valid TOML: {error}"));
            assert!(
                config.warnings.is_empty(),
                "{id} example must retain its command entry"
            );
            assert_eq!(
                config.commands.len(),
                1,
                "{id} example must contain one command entry"
            );

            if *directive == "disabled = true" {
                disabled_entries += 1;
                assert!(
                    config.resolve_bindings().is_empty(),
                    "{id} disabled example must not bind keys"
                );
                assert_eq!(
                    config.resolve_disabled_actions().len(),
                    1,
                    "{id} disabled example must resolve its action"
                );
            } else {
                keyed_entries += 1;
                assert!(
                    validate_key_sequence(
                        directive
                            .strip_prefix("keys = [\"")
                            .and_then(|keys| keys.strip_suffix("\"]"))
                            .expect("keyed example must retain a single key sequence")
                    )
                    .is_ok(),
                    "{id} emitted sequence must pass candidate validation"
                );
                assert_eq!(
                    config.resolve_bindings().len(),
                    1,
                    "{id} keyed example must resolve one binding"
                );
                assert!(
                    config.resolve_disabled_actions().is_empty(),
                    "{id} keyed example must not resolve a disabled action"
                );
            }
        }
        assert_eq!(keyed_entries + disabled_entries, 133);

        for (id, keys) in [
            ("git_commit", "Ctrl+K g c"),
            ("git_fetch", "Ctrl+K g f"),
            ("git_pull_rebase", "Ctrl+K g p"),
        ] {
            assert_eq!(
                entries
                    .iter()
                    .find(|(entry_id, _)| *entry_id == id)
                    .map(|(_, directive)| *directive),
                Some(format!("keys = [\"{keys}\"]").as_str()),
                "{id} must use its canonical three-key sequence"
            );
            assert!(validate_key_sequence(keys).is_ok(), "{id} must parse");
            let binding = CommandBindingConfig {
                command_id: id.to_owned(),
                keys: vec![keys.to_owned()],
                disabled: false,
                when: CommandWhenConfig::default(),
            };
            assert_eq!(
                KeyBindingSpec::from_command_config(&binding)
                    .expect("canonical generated Git sequence must bind")
                    .len(),
                1,
                "{id} candidate validation must use the binding parser"
            );
            assert!(
                generated
                    .standard_keymap
                    .contains(&format!("| `{keys}` | `{id}` |")),
                "{id} standard sequence must remain documented"
            );
        }
    }

    fn generated_keymap_entries(example: &str) -> Vec<(&str, &str)> {
        let lines = example.lines().collect::<Vec<_>>();
        let mut entries = Vec::new();
        let mut index = 0;
        while index < lines.len() {
            let Some(id) = lines[index]
                .strip_prefix("# [commands.")
                .and_then(|line| line.strip_suffix(']'))
            else {
                index += 1;
                continue;
            };
            let directive = lines
                .get(index + 1)
                .and_then(|line| line.strip_prefix("# "))
                .expect("each generated command header must have a commented directive");
            entries.push((id, directive));
            index += 2;
        }
        entries
    }

    #[test]
    fn cli_check_detects_missing_and_stale_files_without_writing() {
        let directory = tempdir().unwrap();
        let root = directory.path();
        let missing = check_command_references(root).unwrap_err();
        assert!(matches!(missing, CommandReferenceError::Stale { .. }));
        assert!(!root.join(COMMANDS_FILE).exists());

        write_command_references(root).unwrap();
        check_command_references(root).unwrap();
        fs::write(root.join(STANDARD_KEYMAP_FILE), "stale\n").unwrap();
        let stale = check_command_references(root).unwrap_err();
        assert!(matches!(stale, CommandReferenceError::Stale { .. }));
        assert_eq!(
            fs::read_to_string(root.join(STANDARD_KEYMAP_FILE)).unwrap(),
            "stale\n"
        );
    }

    #[test]
    fn cli_write_creates_exact_outputs_and_is_idempotent() {
        let directory = tempdir().unwrap();
        write_command_references(directory.path()).unwrap();
        let first = fs::read_to_string(directory.path().join(COMMANDS_FILE)).unwrap();
        write_command_references(directory.path()).unwrap();
        assert_eq!(
            first,
            fs::read_to_string(directory.path().join(COMMANDS_FILE)).unwrap()
        );
        let example = fs::read_to_string(directory.path().join(KEYMAP_EXAMPLE_FILE)).unwrap();
        toml::from_str::<toml::Value>(&example).unwrap();
        assert_eq!(example.matches("# [commands.").count(), 133);
    }
}
