use crate::core::document::{BlockId, Document, Page, PageKey, PageOrigin};

/// A discovered template, identified independently of transient block IDs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateReference {
    pub source_page: PageKey,
    pub name: String,
    /// One-based ordinal among same-name containers on this source page.
    pub ordinal: usize,
    /// Present when the source page belongs to a mounted content root.
    pub mount_alias: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    pub reference: TemplateReference,
    pub container: BlockId,
}

/// Return the trimmed value of the first valid template property line.
/// Fence state follows the Markdown parser: trimmed lines beginning with
/// triple backticks toggle fenced-code state.
pub fn template_name(block_text: &str) -> Option<String> {
    let mut fenced = false;
    for line in block_text.lines() {
        let trimmed = line.trim();
        if fenced {
            fenced =
                crate::core::markdown::parser::structure::update_fenced_code_state(fenced, line);
            continue;
        }
        if trimmed.starts_with("```") {
            fenced =
                crate::core::markdown::parser::structure::update_fenced_code_state(fenced, line);
            continue;
        }
        if let Some((key, value)) = property_line(trimmed)
            && key.eq_ignore_ascii_case("template")
        {
            let value = value.trim();
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

fn property_line(line: &str) -> Option<(&str, &str)> {
    let delimiter = line.find("::")?;
    let key = &line[..delimiter];
    if key.is_empty() || key.chars().any(char::is_whitespace) || key.contains(':') {
        return None;
    }
    let remainder = &line[delimiter + 2..];
    if remainder.is_empty() {
        return Some((key, remainder));
    }
    let value = remainder.strip_prefix(' ')?;
    Some((key, value))
}

/// Enumerate template containers on real pages in document order.
/// The default/system page is excluded; mounted content remains eligible.
pub fn discover_templates(document: &Document) -> Vec<Template> {
    let mut pages: Vec<&Page> = document.pages().filter(|page| !page.is_default()).collect();
    pages.sort_by(|a, b| a.key.as_str().cmp(b.key.as_str()));

    let mut result = Vec::new();
    for page in pages {
        let mut found = Vec::new();
        for root in &page.root_blocks {
            collect_page_templates(document, *root, &mut found);
        }
        let mut name_counts: Vec<(String, usize)> = Vec::new();
        for (block_id, name) in found {
            let count = name_counts
                .iter_mut()
                .find(|(prior, _)| prior.eq_ignore_ascii_case(&name));
            let ordinal = if let Some((_, count)) = count {
                *count += 1;
                *count
            } else {
                name_counts.push((name.clone(), 1));
                1
            };
            let mount_alias = match &page.origin {
                PageOrigin::Mounted { mount_alias, .. } => Some(mount_alias.clone()),
                _ => None,
            };
            result.push(Template {
                reference: TemplateReference {
                    source_page: page.key.clone(),
                    name,
                    ordinal,
                    mount_alias,
                },
                container: block_id,
            });
        }
    }
    result
}

fn collect_page_templates(
    document: &Document,
    block_id: BlockId,
    out: &mut Vec<(BlockId, String)>,
) {
    let Some(block) = document.get_block(&block_id) else {
        return;
    };
    if let Some(name) = template_name(&block.text_content()) {
        out.push((block_id, name));
    }
    for child in &block.children {
        collect_page_templates(document, *child, out);
    }
}

/// Whether a block is itself a template container or descends from one.
pub fn is_in_template_subtree(document: &Document, block_id: BlockId) -> bool {
    let mut current = Some(block_id);
    while let Some(id) = current {
        let Some(block) = document.get_block(&id) else {
            return false;
        };
        if template_name(&block.text_content()).is_some() {
            return true;
        }
        current = block.parent;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::document::Page;
    use std::path::PathBuf;

    #[test]
    fn detects_template_line_on_first_and_later_lines_and_ignores_fences() {
        assert_eq!(template_name("template:: Weekly"), Some("Weekly".into()));
        assert_eq!(
            template_name("Title\ntemplate::  Weekly  "),
            Some("Weekly".into())
        );
        assert_eq!(template_name("template::"), None);
        assert_eq!(template_name("```\ntemplate:: Hidden\n```"), None);
        assert_eq!(template_name("Title\n```\ntemplate:: Hidden"), None);
        assert_eq!(template_name("template::Weekly"), None);
        assert_eq!(
            template_name("template:: one\ntemplate:: two"),
            Some("one".into())
        );
    }

    #[test]
    fn discovers_duplicate_nested_and_mounted_templates_and_membership() {
        let mut document = Document::new();
        let page_key = PageKey::from_name("Notes");
        document.insert_page(Page::new("Notes".into()));
        let first = document.create_block_with_text("template:: Weekly");
        let nested = document.create_block_with_text("Meeting\ntemplate:: Weekly");
        let child = document.create_block_with_text("[[Alice]]");
        document.add_root_block_to_page(&page_key, first);
        document.set_parent(&nested, Some(first));
        document.set_parent(&child, Some(nested));

        let mounted_key = PageKey::from_name("mounted/day");
        document.insert_page(Page::new_mounted(
            "mounted/day".into(),
            "kb".into(),
            PathBuf::from("day.md"),
        ));
        let mounted = document.create_block_with_text("template:: Weekly");
        document.add_root_block_to_page(&mounted_key, mounted);

        let templates = discover_templates(&document);
        assert_eq!(templates.len(), 3);
        assert_eq!(
            templates
                .iter()
                .filter(|t| t.reference.name == "Weekly")
                .count(),
            3
        );
        assert_eq!(
            templates
                .iter()
                .find(|t| t.container == nested)
                .unwrap()
                .reference
                .ordinal,
            2
        );
        assert_eq!(
            templates
                .iter()
                .find(|t| t.container == mounted)
                .unwrap()
                .reference
                .mount_alias
                .as_deref(),
            Some("kb")
        );
        assert!(is_in_template_subtree(&document, first));
        assert!(is_in_template_subtree(&document, child));
    }
}
