use super::{IndentStyle, ParseWarning, ParsedBlock};

/// Compute the greatest common divisor of two values.
fn gcd(a: usize, b: usize) -> usize {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// Detect the indentation style used in a file.
///
/// Scans the first 10 indented blocks to determine the indent unit:
/// - If any indented lines use tabs, returns Tab.
/// - Otherwise computes the GCD of all observed leading-space widths.
///   That GCD becomes the indent unit (2, 3, 4, 5, … spaces).
/// - Returns FourSpaces when no indented lines are found (default).
pub(super) fn detect_indentation_width(lines: &[&str]) -> IndentStyle {
    let mut tab_count = 0;
    let mut space_widths: Vec<usize> = Vec::new();
    let mut blocks_scanned = 0;
    let mut in_fenced_code = false;

    for line in lines {
        let trimmed = line.trim_start();
        if in_fenced_code {
            if trimmed.starts_with("```") {
                in_fenced_code = false;
            }
            continue;
        }
        if parse_property_line(line).is_some() {
            continue;
        }
        if let Some(block_text) = parse_block_line(line) {
            in_fenced_code = update_fenced_code_state(false, &block_text);
        } else if trimmed.starts_with("```") {
            in_fenced_code = true;
            continue;
        }
        if blocks_scanned >= 10 {
            break;
        }

        if line.trim().is_empty() {
            continue;
        }

        if !trimmed.starts_with("- ") && trimmed != "-" {
            continue;
        }

        let leading_ws = &line[..line.len() - trimmed.len()];
        if leading_ws.is_empty() {
            continue;
        }

        blocks_scanned += 1;

        if leading_ws.contains('\t') {
            tab_count += 1;
        } else {
            space_widths.push(leading_ws.len());
        }
    }

    // Tabs take priority when they are the only indentation style found.
    if tab_count > 0 && space_widths.is_empty() {
        return IndentStyle::Tab;
    }

    if space_widths.is_empty() {
        return IndentStyle::FourSpaces;
    }

    // Compute the GCD of all observed space widths — that is the indent unit.
    let unit = space_widths.iter().copied().reduce(gcd).unwrap_or(4);

    // A GCD of 1 means the widths share no common factor greater than 1,
    // which indicates inconsistent indentation; fall back to 4 spaces.
    match unit {
        1 => IndentStyle::FourSpaces,
        2 => IndentStyle::TwoSpaces,
        4 => IndentStyle::FourSpaces,
        n => IndentStyle::Custom(n),
    }
}

/// Parse a block line and extract the text after the bullet.
pub(super) fn parse_block_line(line: &str) -> Option<String> {
    let trimmed = line.trim_start();

    if let Some(text) = trimmed.strip_prefix("- ") {
        return Some(text.to_string());
    }

    if trimmed == "-" {
        return Some(String::new());
    }

    None
}

/// Calculate the indentation level of a line.
pub(super) fn calculate_indent_level(line: &str, style: IndentStyle) -> usize {
    let leading_ws = &line[..line.len() - line.trim_start().len()];

    if leading_ws.contains('\t') {
        leading_ws.chars().filter(|&c| c == '\t').count()
    } else {
        let space_count = leading_ws.len();
        let width = style.width();
        (space_count + width / 2) / width
    }
}

/// Build a hierarchy of blocks from a flat list of blocks with indent levels.
pub(super) fn build_hierarchy(flat_blocks: Vec<ParsedBlock>) -> Vec<ParsedBlock> {
    if flat_blocks.is_empty() {
        return Vec::new();
    }

    let mut root_blocks: Vec<ParsedBlock> = Vec::new();
    let mut stack: Vec<(usize, Vec<usize>)> = Vec::new();

    for block in flat_blocks {
        let current_level = block.indent_level;

        if current_level == 0 {
            stack.clear();
            stack.push((0, vec![root_blocks.len()]));
            root_blocks.push(block);
        } else {
            while !stack.is_empty() && stack.last().expect("stack not empty").0 >= current_level {
                stack.pop();
            }

            if stack.is_empty() {
                stack.push((current_level, vec![root_blocks.len()]));
                root_blocks.push(block);
            } else {
                let parent_path = stack.last().expect("stack not empty").1.clone();
                let mut child_path = parent_path.clone();

                let parent = get_block_mut(&mut root_blocks, &parent_path);
                let child_idx = parent.children.len();
                child_path.push(child_idx);
                parent.children.push(block);

                stack.push((current_level, child_path));
            }
        }
    }

    root_blocks
}

fn get_block_mut<'a>(root_blocks: &'a mut [ParsedBlock], path: &[usize]) -> &'a mut ParsedBlock {
    assert!(!path.is_empty(), "Empty path");

    let mut current = &mut root_blocks[path[0]];

    for &idx in &path[1..] {
        current = &mut current.children[idx];
    }

    current
}

/// Parse a property line and extract key-value pair.
pub(super) fn parse_property_line(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim();

    if let Some(colon_pos) = trimmed.find("::") {
        let key = &trimmed[..colon_pos];

        if key.is_empty() || key.contains([':', ' ']) || key.chars().any(char::is_whitespace) {
            return None;
        }

        let value_start = colon_pos + 2;
        let tail = &trimmed[value_start..];
        if !tail.is_empty() && !tail.starts_with(' ') {
            return None;
        }
        let value = tail.trim_start();

        Some((key.to_string(), value.to_string()))
    } else {
        None
    }
}

/// Parse lines into blocks with multi-line support.
pub(super) fn parse_lines_into_blocks(
    lines: &[&str],
    style: IndentStyle,
    suppress_first_implicit_root_warning: bool,
) -> (Vec<ParsedBlock>, Vec<ParseWarning>) {
    let mut blocks: Vec<ParsedBlock> = Vec::new();
    let mut warnings: Vec<ParseWarning> = Vec::new();
    let mut current_block: Option<ParsedBlock> = None;
    let mut in_fenced_code = false;
    let mut metadata_positions: std::collections::HashMap<String, (usize, String)> =
        std::collections::HashMap::new();

    for (line_idx, line) in lines.iter().enumerate() {
        let line_number = line_idx + 1;

        if !in_fenced_code && let Some(block_text) = parse_block_line(line) {
            if let Some(block) = current_block.take() {
                blocks.push(block);
            }
            metadata_positions.clear();

            let indent_level = calculate_indent_level(line, style);
            in_fenced_code = update_fenced_code_state(false, &block_text);
            current_block = Some(ParsedBlock::new(block_text, indent_level, line_number));
        } else if let Some(ref mut block) = current_block {
            let metadata = if !in_fenced_code {
                parse_property_line(line).and_then(|(key, value)| match key.as_str() {
                    "id" if uuid::Uuid::parse_str(&value).is_ok() => Some((key, value)),
                    "collapsed" => Some((key, value)),
                    _ => None,
                })
            } else {
                None
            };
            if let Some((key, value)) = metadata {
                let property_text = line.trim().to_string();
                let position = block.text.len();
                if let Some((old_position, previous)) = metadata_positions.get(&key) {
                    let old_position = *old_position;
                    let insertion = if old_position == 0 {
                        format!("{}\n", previous)
                    } else {
                        format!("\n{}", previous)
                    };
                    block.text.insert_str(old_position, &insertion);
                    for (other_position, _) in metadata_positions.values_mut() {
                        if *other_position >= old_position {
                            *other_position += insertion.len();
                        }
                    }
                    metadata_positions.insert(key.clone(), (block.text.len(), property_text));
                } else {
                    metadata_positions.insert(key.clone(), (position, property_text));
                }
                block.properties.insert(key, value);
            } else {
                let block_indent = match style {
                    IndentStyle::Tab => "\t".repeat(block.indent_level),
                    IndentStyle::TwoSpaces => "  ".repeat(block.indent_level),
                    IndentStyle::FourSpaces => "    ".repeat(block.indent_level),
                    IndentStyle::Custom(n) => " ".repeat(n * block.indent_level),
                };
                let structural_indent = format!("{}  ", block_indent);

                let has_structural_indent = if line.starts_with(&structural_indent) {
                    let after_structural = &line[structural_indent.len()..];
                    let additional_ws: String = after_structural
                        .chars()
                        .take_while(|c| c.is_whitespace() && (*c == ' ' || *c == '\t'))
                        .collect();
                    let additional_ws_len = additional_ws.len();

                    // Valid structural indent if:
                    // - No additional whitespace after structural indent, OR
                    // - Additional whitespace contains tabs, OR
                    // - Additional spaces are evenly divisible (preserve deeper nesting)
                    additional_ws_len == 0
                        || additional_ws.contains('\t')
                        || additional_ws_len.is_multiple_of(2)
                } else {
                    false
                };

                let content = if in_fenced_code {
                    line.strip_prefix(&structural_indent)
                        .unwrap_or(line)
                        .trim_end()
                } else if has_structural_indent {
                    let continuation = &line[structural_indent.len()..];
                    if parse_property_line(continuation).is_some() {
                        continuation
                    } else {
                        continuation.trim_end()
                    }
                } else {
                    line.trim()
                };

                if content.is_empty() {
                    block.text.push('\n');
                } else {
                    block.text.push('\n');
                    block.text.push_str(content);
                }
                in_fenced_code = update_fenced_code_state(in_fenced_code, content);
            }
        } else {
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                if !(suppress_first_implicit_root_warning && blocks.is_empty()) {
                    warnings.push(ParseWarning {
                        line_number,
                        message:
                            "Continuation line before any block - creating implicit root block"
                                .to_string(),
                    });
                }
                current_block = Some(ParsedBlock::new(trimmed.to_string(), 0, line_number));
                in_fenced_code = update_fenced_code_state(false, trimmed);
            }
        }
    }

    if let Some(block) = current_block {
        blocks.push(block);
    }

    (blocks, warnings)
}

pub(crate) fn update_fenced_code_state(in_fenced_code: bool, line_content: &str) -> bool {
    let trimmed = line_content.trim();
    if trimmed.starts_with("```") {
        !in_fenced_code
    } else {
        in_fenced_code
    }
}

pub(super) fn parse_property_list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}
