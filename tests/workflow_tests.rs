// Workflow Integration Tests
//
// This test file runs all workflow tests from the tests/ui_workflows/workflows directory.
//
// To run these tests:
//   cargo test --test workflow_tests
//
// To run a specific workflow test, use the test name filter:
//   cargo test --test workflow_tests test_example_create_journal_entry

mod ui_workflows;

use ui_workflows::TestResult;
use ui_workflows::runner::TestRunner;

/// Helper function to run workflow tests and assert they all pass
fn run_and_assert_workflows(workflows_dir: &str) -> Vec<TestResult> {
    let runner = TestRunner::new(workflows_dir);
    let results = runner.run_all_tests().expect("Failed to run tests");

    // Print results for debugging
    TestRunner::print_results(&results);

    // Assert all tests passed
    let failed: Vec<_> = results.iter().filter(|r| !r.passed).collect();
    if !failed.is_empty() {
        panic!(
            "{} workflow test(s) failed. See output above for details.",
            failed.len()
        );
    }

    results
}

#[test]
fn test_all_workflow_tests() {
    // Run all workflow tests from the workflows directory
    let results = run_and_assert_workflows("tests/ui_workflows/workflows");

    // Verify we found and ran some tests
    assert!(
        !results.is_empty(),
        "No workflow tests found in tests/ui_workflows/workflows"
    );
}

#[test]
fn test_example_create_journal_entry() {
    use ui_workflows::engine::ReplayEngine;
    use ui_workflows::parser::parse_workflow_file;

    let test_file = "tests/ui_workflows/workflows/example_create_journal_entry.yaml";
    let test = parse_workflow_file(test_file).expect("Failed to parse test file");

    let mut engine = ReplayEngine::new();
    let result = engine.run_test(&test);

    if !result.passed {
        if let Some(error) = &result.error {
            eprintln!("Test failed: {}", error);
        }
        panic!("Workflow test failed");
    }
}

#[test]
fn test_example_copy_paste_workflow() {
    use ui_workflows::engine::ReplayEngine;
    use ui_workflows::parser::parse_workflow_file;

    let test_file = "tests/ui_workflows/workflows/example_copy_paste_workflow.yaml";
    let test = parse_workflow_file(test_file).expect("Failed to parse test file");

    let mut engine = ReplayEngine::new();
    let result = engine.run_test(&test);

    if !result.passed {
        if let Some(error) = &result.error {
            eprintln!("Test failed: {}", error);
        }
        panic!("Workflow test failed");
    }
}

#[test]
fn test_example_mouse_click_workflow() {
    use ui_workflows::engine::ReplayEngine;
    use ui_workflows::parser::parse_workflow_file;

    let test_file = "tests/ui_workflows/workflows/example_mouse_click_workflow.yaml";
    let test = parse_workflow_file(test_file).expect("Failed to parse test file");

    let mut engine = ReplayEngine::new();
    let result = engine.run_test(&test);

    if !result.passed {
        if let Some(error) = &result.error {
            eprintln!("Test failed: {}", error);
        }
        panic!("Workflow test failed");
    }
}
