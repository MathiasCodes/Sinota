use super::*;

/// Parse modifiers from string list
pub(super) fn parse_modifiers(modifiers: &[String]) -> NormalizedModifiers {
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;

    for modifier in modifiers {
        match modifier.as_str() {
            "Ctrl" => ctrl = true,
            "Alt" => alt = true,
            "Shift" => shift = true,
            _ => {} // Ignore unknown modifiers
        }
    }

    NormalizedModifiers { ctrl, alt, shift }
}

/// Parse key code from string
pub(super) fn parse_key_code(key: &str) -> Result<NormalizedKeyCode, String> {
    match key {
        "Enter" => Ok(NormalizedKeyCode::Enter),
        "Escape" | "Esc" => Ok(NormalizedKeyCode::Escape),
        "Tab" => Ok(NormalizedKeyCode::Tab),
        "Backspace" => Ok(NormalizedKeyCode::Backspace),
        "Delete" => Ok(NormalizedKeyCode::Delete),
        "ArrowUp" | "Up" => Ok(NormalizedKeyCode::Up),
        "ArrowDown" | "Down" => Ok(NormalizedKeyCode::Down),
        "ArrowLeft" | "Left" => Ok(NormalizedKeyCode::Left),
        "ArrowRight" | "Right" => Ok(NormalizedKeyCode::Right),
        "Home" => Ok(NormalizedKeyCode::Home),
        "End" => Ok(NormalizedKeyCode::End),
        "PageUp" => Ok(NormalizedKeyCode::PageUp),
        "PageDown" => Ok(NormalizedKeyCode::PageDown),
        s if s.len() == 1 => Ok(NormalizedKeyCode::Char(s.chars().next().unwrap())),
        _ => Err(format!("Unknown key: {}", key)),
    }
}

/// Extract YAML context around a failed step
/// Returns 2 lines before and 2 lines after the failed step from the YAML file
/// Includes the file path as a clickable link (VS Code compatible)
pub(super) fn extract_yaml_context(
    source_file: &Option<String>,
    step_index: usize,
) -> Option<String> {
    let file_path = source_file.as_ref()?;

    // Read the file
    let contents = std::fs::read_to_string(file_path).ok()?;

    // Find all step lines (lines starting with "  - ")
    let step_lines: Vec<(usize, &str)> = contents
        .lines()
        .enumerate()
        .filter(|(_, line)| {
            line.trim_start().starts_with("- event:") || line.trim_start().starts_with("- assert:")
        })
        .collect();

    // Get the line number of the failed step
    let (failed_line_num, _) = step_lines.get(step_index)?;

    // Extract context: 2 lines before and 2 lines after
    let all_lines: Vec<&str> = contents.lines().collect();
    let start = failed_line_num.saturating_sub(2);
    let end = (failed_line_num + 3).min(all_lines.len());

    let mut context = String::new();

    // Add file path as clickable link (VS Code format: file:line)
    let failed_line_1based = failed_line_num + 1;
    context.push_str(&format!("File: {}:{}\n\n", file_path, failed_line_1based));

    // Add context lines
    for (i, line) in all_lines[start..end].iter().enumerate() {
        let line_num = start + i + 1; // 1-based line numbers
        if start + i == *failed_line_num {
            context.push_str(&format!("  > {:4} | {}\n", line_num, line));
        } else {
            context.push_str(&format!("    {:4} | {}\n", line_num, line));
        }
    }

    Some(context)
}

/// Create a failure result with optional YAML context
pub(super) fn create_failure_result(
    name: String,
    step: usize,
    error: String,
    yaml_context: Option<String>,
) -> TestResult {
    if let Some(context) = yaml_context {
        TestResult::fail_with_context(name, step, error, context)
    } else {
        TestResult::fail(name, step, error)
    }
}
