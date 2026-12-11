// Terminal Replay Framework
//
// This module provides a framework for testing terminal UI workflows by replaying
// sequences of events (key presses, mouse clicks, etc.) and verifying the resulting
// terminal output and application state.
//
// # Architecture
//
// - **types**: Core type definitions (Event, Assertion, WorkflowTest, etc.)
// - **parser**: YAML parsing for workflow test files
// - **engine**: Replay engine that executes events and verifies assertions
// - **runner**: Test discovery and execution
//
// # Usage
//
// ```rust
// use ui_workflows::runner::TestRunner;
//
// let runner = TestRunner::new("tests/ui_workflows/workflows");
// let results = runner.run_all_tests().unwrap();
// TestRunner::print_results(&results);
// ```
//
// See DESIGN.md for complete design documentation.

pub mod engine;
pub mod parser;
pub mod runner;
pub mod types;

// Re-export TestResult for workflow_tests.rs
pub use types::TestResult;
