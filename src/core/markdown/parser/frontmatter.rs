#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FrontmatterPolicy {
    Lossless,
    NormalPageConservative,
}

fn is_obvious_markdown_heading(line: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.starts_with("# ")
        || trimmed.starts_with("## ")
        || trimmed.starts_with("### ")
        || trimmed.starts_with("#### ")
}

/// Extract frontmatter from lines before the first block.
pub(super) fn extract_frontmatter(
    lines: &[&str],
    policy: FrontmatterPolicy,
) -> (Vec<String>, usize) {
    let mut frontmatter = Vec::new();
    let mut first_block_idx = lines.len();

    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("- ") {
            first_block_idx = idx;
            break;
        }

        if matches!(policy, FrontmatterPolicy::NormalPageConservative)
            && is_obvious_markdown_heading(line)
        {
            first_block_idx = idx;
            break;
        }
    }

    for line in &lines[..first_block_idx] {
        frontmatter.push((*line).to_string());
    }

    (frontmatter, first_block_idx)
}
