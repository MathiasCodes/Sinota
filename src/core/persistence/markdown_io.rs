use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::core::document::{
    Block, BlockId, BlockIdType, Document, FileSignature, LineEnding, Page, PageKey, PageOrigin,
};
use crate::core::markdown::parser::ParsedBlock;
use crate::core::markdown::{parse_markdown_file, parse_markdown_file_for_normal_page};
use crate::core::text::TextBuffer;

use super::{
    PageFile, STORAGE_VERSION, StoredBlock, StoredPage, ValidationReport, ValidationWarning,
    conversions, display_name_from_filename, frontmatter, pathing,
};

impl PageFile {
    pub fn from_page(page: &Page, blocks: &HashMap<BlockId, &Block>) -> Self {
        let stored_blocks = blocks
            .iter()
            .map(|(id, block)| {
                let stored = StoredBlock {
                    text: block.text_content(),
                    parent: block.parent,
                    children: block.children.clone(),
                    block_type: block.block_type.clone(),
                    collapsed: block.collapsed,
                };
                (*id, stored)
            })
            .collect();

        let permanent_block_ids = blocks
            .iter()
            .filter(|(_, block)| block.is_permanent())
            .map(|(id, _)| *id)
            .collect();

        PageFile {
            version: STORAGE_VERSION,
            page: StoredPage {
                key: page.key.as_str().to_string(),
                display_name: page.display_name.clone(),
                root_blocks: page.root_blocks.clone(),
                mtime: page.mtime,
            },
            blocks: stored_blocks,
            permanent_block_ids,
            file_signature: page.file_signature,
            last_local_save_signature: page.last_local_save_signature,
            line_ending: page.line_ending,
            duplicate_id_repairs: Vec::new(),
        }
    }

    pub fn from_page_in_document(page: &Page, document: &Document) -> Self {
        let mut stored_blocks = HashMap::new();
        let mut permanent_block_ids = HashSet::new();
        let mut to_visit = page.root_blocks.clone();

        while let Some(block_id) = to_visit.pop() {
            let Some(block) = document.get_block(&block_id) else {
                continue;
            };

            if block.is_permanent() {
                permanent_block_ids.insert(block_id);
            }

            stored_blocks.insert(
                block_id,
                StoredBlock {
                    text: block.text_content(),
                    parent: block.parent,
                    children: block.children.clone(),
                    block_type: block.block_type.clone(),
                    collapsed: block.collapsed,
                },
            );

            to_visit.extend(block.children.iter().copied());
        }

        PageFile {
            version: STORAGE_VERSION,
            page: StoredPage {
                key: page.key.as_str().to_string(),
                display_name: page.display_name.clone(),
                root_blocks: page.root_blocks.clone(),
                mtime: page.mtime,
            },
            blocks: stored_blocks,
            permanent_block_ids,
            file_signature: page.file_signature,
            last_local_save_signature: page.last_local_save_signature,
            line_ending: page.line_ending,
            duplicate_id_repairs: Vec::new(),
        }
    }

    pub fn to_page_and_blocks(&self) -> (Page, HashMap<BlockId, Block>, ValidationReport) {
        let mut page = Page {
            key: PageKey::from_name(&self.page.key),
            display_name: self.page.display_name.clone(),
            origin: if PageKey::from_name(&self.page.key).is_journal() {
                PageOrigin::LocalJournal
            } else {
                PageOrigin::LocalNormal
            },
            root_blocks: self.page.root_blocks.clone(),
            local_path: None,
            mtime: self.page.mtime,
            file_signature: self.file_signature,
            last_local_save_signature: self.last_local_save_signature,
            line_ending: self.line_ending,
            dirty: false,
            dirty_generation: 0,
        };

        let mut blocks: HashMap<BlockId, Block> = self
            .blocks
            .iter()
            .map(|(id, stored)| {
                let id_type = if self.permanent_block_ids.contains(id) {
                    BlockIdType::Permanent
                } else {
                    BlockIdType::Temporary
                };

                let block = Block {
                    id: *id,
                    id_type,
                    block_type: stored.block_type.clone(),
                    collapsed: stored.collapsed,
                    parent: stored.parent,
                    children: stored.children.clone(),
                    revision: 0,
                    text: TextBuffer::from_str(&stored.text),
                };
                (*id, block)
            })
            .collect();

        let report = validate_and_repair_page(&mut page, &mut blocks);

        (page, blocks, report)
    }

    pub fn to_markdown(&self) -> String {
        self.to_markdown_with_permanent_ids(&HashSet::new())
    }

    pub fn to_markdown_with_permanent_ids(&self, permanent_ids: &HashSet<BlockId>) -> String {
        let blocks_map: HashMap<BlockId, Block> = self
            .blocks
            .iter()
            .map(|(id, stored)| {
                let id_type = if permanent_ids.contains(id) {
                    BlockIdType::Permanent
                } else {
                    BlockIdType::Temporary
                };

                let block = Block {
                    id: *id,
                    id_type,
                    block_type: stored.block_type.clone(),
                    collapsed: stored.collapsed,
                    parent: stored.parent,
                    children: stored.children.clone(),
                    revision: 0,
                    text: TextBuffer::from_str(&stored.text),
                };
                (*id, block)
            })
            .collect();

        let blocks_ref: HashMap<BlockId, &Block> =
            blocks_map.iter().map(|(id, block)| (*id, block)).collect();

        let (property_blocks, content_root_blocks) =
            frontmatter::split_property_and_content_roots(&self.page.root_blocks, &blocks_ref);
        let frontmatter_lines =
            frontmatter::frontmatter_lines_from_property_blocks(&property_blocks, &blocks_ref);

        let page = Page {
            key: PageKey::from_name(&self.page.key),
            display_name: self.page.display_name.clone(),
            origin: if PageKey::from_name(&self.page.key).is_journal() {
                PageOrigin::LocalJournal
            } else {
                PageOrigin::LocalNormal
            },
            root_blocks: content_root_blocks,
            local_path: None,
            mtime: None,
            file_signature: None,
            last_local_save_signature: None,
            line_ending: self.line_ending,
            dirty: false,
            dirty_generation: 0,
        };
        let parsed_blocks = page_to_parsed_blocks(&page, &blocks_ref);

        let mut output = String::new();
        for line in frontmatter_lines {
            output.push_str(&line);
            output.push('\n');
        }

        let content = crate::core::markdown::serializer::serialize_to_markdown(&parsed_blocks);
        output.push_str(&content);

        output
    }

    pub fn from_markdown(markdown: &str, page_key: &str, display_name: &str) -> Self {
        let parse_result = if crate::core::document::PageKey::from_name(page_key).is_journal() {
            parse_markdown_file(markdown)
        } else {
            parse_markdown_file_for_normal_page(markdown)
        };
        let (mut blocks, mut content_root_blocks) =
            parsed_blocks_to_blocks(&parse_result.blocks, None);

        if content_root_blocks.is_empty() && !parse_result.frontmatter.is_empty() {
            let empty_block = Block::new();
            let empty_block_id = empty_block.id;
            blocks.insert(empty_block_id, empty_block);
            content_root_blocks.push(empty_block_id);
        }

        let mut root_blocks = frontmatter::property_block_ids_from_frontmatter(
            &parse_result.frontmatter,
            &mut blocks,
        );
        root_blocks.extend(content_root_blocks);

        let stored_blocks = blocks
            .iter()
            .map(|(id, block)| {
                let stored = StoredBlock {
                    text: block.text_content(),
                    parent: block.parent,
                    children: block.children.clone(),
                    block_type: block.block_type.clone(),
                    collapsed: block.collapsed,
                };
                (*id, stored)
            })
            .collect();

        let permanent_block_ids = blocks
            .iter()
            .filter(|(_, block)| block.is_permanent())
            .map(|(id, _)| *id)
            .collect();

        PageFile {
            version: STORAGE_VERSION,
            page: StoredPage {
                key: page_key.to_string(),
                display_name: display_name.to_string(),
                root_blocks,
                mtime: None,
            },
            blocks: stored_blocks,
            permanent_block_ids,
            file_signature: None,
            last_local_save_signature: None,
            line_ending: LineEnding::platform_native(),
            duplicate_id_repairs: parse_result
                .duplicate_ids
                .iter()
                .map(|uuid| BlockId::from_uuid(*uuid))
                .collect(),
        }
    }

    /// Exact file content for this page: the rendered Markdown in the page's
    /// line-ending style (spec/95-persistence.md §9.1.1).
    pub fn to_file_content(&self) -> String {
        let markdown = self.to_markdown_with_permanent_ids(&self.permanent_block_ids);
        self.line_ending.apply(&markdown).into_owned()
    }

    pub fn save_to_file(&self, path: &Path) -> std::io::Result<()> {
        let content = self.to_file_content();
        super::write_markdown_file_atomically(path, content.as_bytes())
    }

    pub fn load_from_file(path: &Path) -> std::io::Result<Self> {
        let metadata = std::fs::metadata(path)?;
        let mtime = metadata.modified().ok();
        let markdown = std::fs::read_to_string(path)?;

        let filename = path.file_name().and_then(|s| s.to_str()).ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "Invalid filename")
        })?;

        let display_name = display_name_from_filename(filename);
        let mut page_file = Self::from_markdown(&markdown, &display_name, &display_name);

        page_file.page.mtime = mtime;
        page_file.line_ending = LineEnding::detect_for_save(&markdown);
        page_file.file_signature = mtime.map(|modified| FileSignature {
            modified,
            size_bytes: metadata.len(),
            content_hash: pathing::content_hash(markdown.as_bytes()),
        });
        page_file.last_local_save_signature = None;

        Ok(page_file)
    }
}

pub fn validate_and_repair_page(
    page: &mut Page,
    blocks: &mut HashMap<BlockId, Block>,
) -> ValidationReport {
    let mut report = ValidationReport::new();

    page.root_blocks.retain(|&block_id| {
        if !blocks.contains_key(&block_id) {
            report.add_warning(ValidationWarning::MissingRootBlock {
                page_key: page.key.clone(),
                block_id,
            });
            false
        } else {
            true
        }
    });

    let mut missing_children: Vec<(BlockId, BlockId)> = Vec::new();
    for block in blocks.values() {
        let parent_id = block.id;
        for &child_id in &block.children {
            if !blocks.contains_key(&child_id) {
                missing_children.push((parent_id, child_id));
            }
        }
    }

    for (parent_id, child_id) in &missing_children {
        report.add_warning(ValidationWarning::MissingChild {
            parent_id: *parent_id,
            child_id: *child_id,
        });
    }

    for block in blocks.values_mut() {
        let parent_id = block.id;
        block.children.retain(|&child_id| {
            !missing_children
                .iter()
                .any(|(pid, cid)| *pid == parent_id && *cid == child_id)
        });
    }

    let mut circular_refs: Vec<(BlockId, BlockId)> = Vec::new();

    for &root_id in &page.root_blocks {
        let mut visited = HashSet::new();
        let mut path = HashSet::new();
        detect_circular_children(root_id, blocks, &mut visited, &mut path, &mut circular_refs);
    }

    for (parent_id, child_id) in &circular_refs {
        report.add_warning(ValidationWarning::CircularChildReference {
            parent_id: *parent_id,
            child_id: *child_id,
        });
    }

    for block in blocks.values_mut() {
        let parent_id = block.id;
        block.children.retain(|&child_id| {
            !circular_refs
                .iter()
                .any(|(pid, cid)| *pid == parent_id && *cid == child_id)
        });
    }

    report
}

fn detect_circular_children(
    block_id: BlockId,
    blocks: &HashMap<BlockId, Block>,
    visited: &mut HashSet<BlockId>,
    path: &mut HashSet<BlockId>,
    circular_refs: &mut Vec<(BlockId, BlockId)>,
) {
    if visited.contains(&block_id) {
        return;
    }

    if path.contains(&block_id) {
        return;
    }

    path.insert(block_id);

    if let Some(block) = blocks.get(&block_id) {
        for &child_id in &block.children {
            if path.contains(&child_id) {
                circular_refs.push((block_id, child_id));
            } else {
                detect_circular_children(child_id, blocks, visited, path, circular_refs);
            }
        }
    }

    path.remove(&block_id);
    visited.insert(block_id);
}

fn page_to_parsed_blocks(page: &Page, blocks: &HashMap<BlockId, &Block>) -> Vec<ParsedBlock> {
    conversions::page_to_parsed_blocks(page, blocks)
}

fn parsed_blocks_to_blocks(
    parsed_blocks: &[ParsedBlock],
    parent_id: Option<BlockId>,
) -> (HashMap<BlockId, Block>, Vec<BlockId>) {
    conversions::parsed_blocks_to_blocks(parsed_blocks, parent_id)
}
