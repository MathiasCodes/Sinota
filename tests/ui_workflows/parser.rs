// Terminal Replay Framework - YAML Parser
//
// This module handles parsing YAML workflow test files into WorkflowTest structs.
//
// See tests/ui_workflows/DESIGN.md for complete design documentation.

use super::types::WorkflowTest;
use std::fs;
use std::path::Path;

/// Error type for parsing workflow tests
#[derive(Debug, Clone, PartialEq)]
pub enum ParseError {
    /// File not found
    FileNotFound(String),
    /// I/O error reading file
    IoError(String),
    /// YAML parsing error
    YamlError(String),
    /// Validation error (e.g., missing required fields)
    ValidationError(String),
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ParseError::FileNotFound(path) => write!(f, "File not found: {}", path),
            ParseError::IoError(msg) => write!(f, "I/O error: {}", msg),
            ParseError::YamlError(msg) => write!(f, "YAML parsing error: {}", msg),
            ParseError::ValidationError(msg) => write!(f, "Validation error: {}", msg),
        }
    }
}

impl std::error::Error for ParseError {}

/// Parse a workflow test from a YAML file
pub fn parse_workflow_file<P: AsRef<Path>>(path: P) -> Result<WorkflowTest, ParseError> {
    let path = path.as_ref();

    // Check if file exists
    if !path.exists() {
        return Err(ParseError::FileNotFound(path.to_string_lossy().to_string()));
    }

    // Read file contents
    let contents = fs::read_to_string(path).map_err(|e| ParseError::IoError(e.to_string()))?;

    // Store the path for later use
    let source_file = path.to_string_lossy().to_string();

    // Parse YAML
    let mut test = parse_workflow_yaml(&contents)?;

    // Set the source file path
    test.source_file = Some(source_file);

    Ok(test)
}

/// Parse a workflow test from a YAML string
pub fn parse_workflow_yaml(yaml: &str) -> Result<WorkflowTest, ParseError> {
    // Parse YAML using serde_yaml
    let test: WorkflowTest =
        serde_yaml::from_str(yaml).map_err(|e| ParseError::YamlError(e.to_string()))?;

    // Validate the test
    validate_workflow_test(&test)?;

    Ok(test)
}

/// Validate a workflow test
fn validate_workflow_test(test: &WorkflowTest) -> Result<(), ParseError> {
    // Check that name is not empty
    if test.name.trim().is_empty() {
        return Err(ParseError::ValidationError(
            "Test name cannot be empty".to_string(),
        ));
    }

    // Check that description is not empty
    if test.description.trim().is_empty() {
        return Err(ParseError::ValidationError(
            "Test description cannot be empty".to_string(),
        ));
    }

    // Check that there is at least one step
    if test.steps.is_empty() {
        return Err(ParseError::ValidationError(
            "Test must have at least one step".to_string(),
        ));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_simple_workflow() {
        let yaml = r#"
name: "Simple test"
description: "A simple workflow test"
setup:
  - action: CreateDocument
steps:
  - event:
      type: KeyPress
      key: "h"
  - assert:
      type: BufferContains
      text: "h"
      position: [0, 0]
"#;
        let result = parse_workflow_yaml(yaml);
        assert!(result.is_ok());
        let test = result.unwrap();
        assert_eq!(test.name, "Simple test");
        assert_eq!(test.setup.len(), 1);
        assert_eq!(test.steps.len(), 2);
    }

    #[test]
    fn test_parse_with_modifiers() {
        let yaml = r#"
name: "Modifier test"
description: "Test with keyboard modifiers"
steps:
  - event:
      type: KeyPress
      key: "c"
      modifiers: ["Ctrl", "Shift"]
  - assert:
      type: CursorAt
      x: 0
      y: 0
"#;
        let result = parse_workflow_yaml(yaml);
        assert!(result.is_ok());
    }

    #[test]
    fn test_validation_empty_name() {
        let yaml = r#"
name: ""
description: "Test"
steps:
  - event:
      type: KeyPress
      key: "h"
"#;
        let result = parse_workflow_yaml(yaml);
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            ParseError::ValidationError(_)
        ));
    }

    #[test]
    fn test_validation_no_steps() {
        let yaml = r#"
name: "Test"
description: "Test with no steps"
steps: []
"#;
        let result = parse_workflow_yaml(yaml);
        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            ParseError::ValidationError(_)
        ));
    }
}
