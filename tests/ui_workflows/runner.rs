// Terminal Replay Framework - Test Runner
//
// This module handles test discovery and execution.
//
// See tests/ui_workflows/DESIGN.md for complete design documentation.

use super::engine::ReplayEngine;
use super::parser::parse_workflow_file;
use super::types::TestResult;
use std::fs;
use std::path::{Path, PathBuf};

/// Test runner for discovering and executing workflow tests
pub struct TestRunner {
    /// Directory containing workflow test files
    workflows_dir: PathBuf,
}

impl TestRunner {
    /// Create a new test runner
    pub fn new<P: AsRef<Path>>(workflows_dir: P) -> Self {
        Self {
            workflows_dir: workflows_dir.as_ref().to_path_buf(),
        }
    }

    /// Discover all workflow test files in the workflows directory
    pub fn discover_tests(&self) -> Result<Vec<PathBuf>, std::io::Error> {
        let mut test_files = Vec::new();

        if !self.workflows_dir.exists() {
            return Ok(test_files);
        }

        for entry in fs::read_dir(&self.workflows_dir)? {
            let entry = entry?;
            let path = entry.path();

            // Only include .yaml and .yml files
            if path.is_file()
                && let Some(ext) = path.extension()
                && (ext == "yaml" || ext == "yml")
            {
                test_files.push(path);
            }
        }

        // Sort for consistent ordering
        test_files.sort();

        Ok(test_files)
    }

    /// Run all discovered tests
    pub fn run_all_tests(&self) -> Result<Vec<TestResult>, String> {
        let test_files = self
            .discover_tests()
            .map_err(|e| format!("Failed to discover tests: {}", e))?;

        let mut results = Vec::new();

        for test_file in test_files {
            let result = self.run_test_file(&test_file);
            results.push(result);
        }

        Ok(results)
    }

    /// Run a single test file
    pub fn run_test_file(&self, path: &Path) -> TestResult {
        // Parse the test file
        let test = match parse_workflow_file(path) {
            Ok(t) => t,
            Err(e) => {
                return TestResult::fail(
                    path.to_string_lossy().to_string(),
                    0,
                    format!("Parse error: {}", e),
                );
            }
        };

        // Create replay engine
        let mut engine = ReplayEngine::new();

        // Run the test
        engine.run_test(&test)
    }

    /// Print test results summary
    pub fn print_results(results: &[TestResult]) {
        let total = results.len();
        let passed = results.iter().filter(|r| r.passed).count();
        let failed = total - passed;

        println!("\n=== Test Results ===");
        println!("Total:  {}", total);
        println!("Passed: {}", passed);
        println!("Failed: {}", failed);

        if failed > 0 {
            println!("\n=== Failed Tests ===");
            for result in results.iter().filter(|r| !r.passed) {
                println!("\n❌ {}", result.name);
                if let Some(step) = result.failed_step {
                    println!("   Failed at step: {}", step);
                }
                if let Some(error) = &result.error {
                    println!("   Error: {}", error);
                }

                // Print YAML context if available
                if let Some(context) = &result.yaml_context {
                    println!();
                    for line in context.lines() {
                        println!("   {}", line);
                    }
                }
            }
        }

        println!();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;
    use tempfile::TempDir;

    #[test]
    fn test_discover_tests() {
        // Create temporary directory with test files
        let temp_dir = TempDir::new().unwrap();
        let workflows_dir = temp_dir.path().join("workflows");
        fs::create_dir(&workflows_dir).unwrap();

        // Create test files
        let test1 = workflows_dir.join("test1.yaml");
        let test2 = workflows_dir.join("test2.yml");
        let not_test = workflows_dir.join("readme.md");

        fs::File::create(&test1).unwrap();
        fs::File::create(&test2).unwrap();
        fs::File::create(&not_test).unwrap();

        // Discover tests
        let runner = TestRunner::new(&workflows_dir);
        let tests = runner.discover_tests().unwrap();

        assert_eq!(tests.len(), 2);
        assert!(tests.iter().any(|p| p.file_name().unwrap() == "test1.yaml"));
        assert!(tests.iter().any(|p| p.file_name().unwrap() == "test2.yml"));
    }

    #[test]
    fn test_run_test_file_parse_error() {
        let temp_dir = TempDir::new().unwrap();
        let test_file = temp_dir.path().join("invalid.yaml");

        let mut file = fs::File::create(&test_file).unwrap();
        file.write_all(b"invalid: yaml: content:").unwrap();

        let runner = TestRunner::new(temp_dir.path());
        let result = runner.run_test_file(&test_file);

        assert!(!result.passed);
        assert!(result.error.is_some());
    }
}
