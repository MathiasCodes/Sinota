use crate::core::commands::CommandExecutor;
use crate::core::document::{BlockId, Document};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::core::commands) enum IndentTargetStatus {
    MissingPreviousSibling,
    PropertyBlockTarget,
    Valid,
}

impl CommandExecutor {
    pub(in crate::core::commands) fn find_previous_sibling(
        &self,
        block_id: BlockId,
    ) -> Option<BlockId> {
        let block = self.document.get_block(&block_id)?;

        if let Some(parent_id) = block.parent {
            let parent = self.document.get_block(&parent_id)?;
            let pos = parent.children.iter().position(|&id| id == block_id)?;

            if pos > 0 {
                Some(parent.children[pos - 1])
            } else {
                None
            }
        } else {
            let page = self.document.find_page_of_block(&block_id)?;
            let pos = page.root_blocks.iter().position(|&id| id == block_id)?;

            // A hidden frontmatter line is no sibling of a content block.
            if pos > 0 && pos != self.document.hidden_root_count(page) {
                Some(page.root_blocks[pos - 1])
            } else {
                None
            }
        }
    }

    pub(in crate::core::commands) fn find_next_sibling(
        &self,
        block_id: BlockId,
    ) -> Option<BlockId> {
        let block = self.document.get_block(&block_id)?;

        if let Some(parent_id) = block.parent {
            let parent = self.document.get_block(&parent_id)?;
            let pos = parent.children.iter().position(|&id| id == block_id)?;

            if pos + 1 < parent.children.len() {
                Some(parent.children[pos + 1])
            } else {
                None
            }
        } else {
            let page = self.document.find_page_of_block(&block_id)?;
            let pos = page.root_blocks.iter().position(|&id| id == block_id)?;

            if pos + 1 < page.root_blocks.len() {
                Some(page.root_blocks[pos + 1])
            } else {
                None
            }
        }
    }

    pub(in crate::core::commands) fn insert_block_before(
        &mut self,
        new_block_id: BlockId,
        reference_block_id: BlockId,
        parent_id: Option<BlockId>,
    ) -> Result<(), ()> {
        if let Some(parent_id) = parent_id {
            let parent = self.document.get_block_mut(&parent_id).ok_or(())?;
            let pos = parent
                .children
                .iter()
                .position(|&id| id == reference_block_id)
                .ok_or(())?;

            parent.children.insert(pos, new_block_id);

            let new_block = self.document.get_block_mut(&new_block_id).ok_or(())?;
            new_block.parent = Some(parent_id);

            Ok(())
        } else {
            let page_key = self
                .document
                .find_page_of_block(&reference_block_id)
                .ok_or(())?
                .key
                .clone();

            let page = self.document.get_page(&page_key).ok_or(())?;
            let pos = page
                .root_blocks
                .iter()
                .position(|&id| id == reference_block_id)
                .ok_or(())?;

            if !self
                .document
                .insert_root_block_at(&page_key, pos, new_block_id)
            {
                return Err(());
            }

            Ok(())
        }
    }

    pub(in crate::core::commands) fn insert_block_after(
        &mut self,
        new_block_id: BlockId,
        reference_block_id: BlockId,
        parent_id: Option<BlockId>,
    ) -> Result<(), ()> {
        if let Some(parent_id) = parent_id {
            let parent = self.document.get_block_mut(&parent_id).ok_or(())?;
            let pos = parent
                .children
                .iter()
                .position(|&id| id == reference_block_id)
                .ok_or(())?;

            parent.children.insert(pos + 1, new_block_id);

            let new_block = self.document.get_block_mut(&new_block_id).ok_or(())?;
            new_block.parent = Some(parent_id);

            Ok(())
        } else {
            let page_key = self
                .document
                .find_page_of_block(&reference_block_id)
                .ok_or(())?
                .key
                .clone();

            let page = self.document.get_page(&page_key).ok_or(())?;
            let pos = page
                .root_blocks
                .iter()
                .position(|&id| id == reference_block_id)
                .ok_or(())?;

            if !self
                .document
                .insert_root_block_at(&page_key, pos + 1, new_block_id)
            {
                return Err(());
            }

            Ok(())
        }
    }
}

pub(in crate::core::commands) fn collect_subtree_ids(
    doc: &Document,
    root_id: BlockId,
    out: &mut Vec<BlockId>,
) {
    let mut stack = vec![root_id];
    while let Some(block_id) = stack.pop() {
        out.push(block_id);
        if let Some(block) = doc.get_block(&block_id) {
            for &child in block.children.iter().rev() {
                stack.push(child);
            }
        }
    }
}

pub(in crate::core::commands) fn indent_block_under_previous_sibling(
    document: &mut Document,
    block_id: BlockId,
) -> bool {
    if indent_target_status(document, block_id) != IndentTargetStatus::Valid {
        return false;
    }

    let Some(block) = document.get_block(&block_id) else {
        return false;
    };
    let prev_sibling_id = if let Some(parent_id) = block.parent {
        let Some(parent) = document.get_block(&parent_id) else {
            return false;
        };
        let Some(idx) = parent.children.iter().position(|&id| id == block_id) else {
            return false;
        };
        if idx == 0 {
            return false;
        }
        match parent.children.get(idx - 1) {
            Some(id) => *id,
            None => return false,
        }
    } else {
        let Some(page) = document.find_page_of_block(&block_id) else {
            return false;
        };
        let Some(idx) = page.root_blocks.iter().position(|&id| id == block_id) else {
            return false;
        };
        if idx == 0 || idx == document.hidden_root_count(page) {
            return false;
        }
        match page.root_blocks.get(idx - 1) {
            Some(id) => *id,
            None => return false,
        }
    };

    let current_parent_id = document.get_block(&block_id).and_then(|b| b.parent);

    if let Some(parent_id) = current_parent_id {
        if let Some(parent) = document.get_block_mut(&parent_id) {
            parent.children.retain(|&id| id != block_id);
        }
    } else {
        document.remove_root_block(&block_id);
    }

    if let Some(prev_sibling) = document.get_block_mut(&prev_sibling_id) {
        prev_sibling.children.push(block_id);
    } else {
        return false;
    }

    if let Some(block) = document.get_block_mut(&block_id) {
        block.parent = Some(prev_sibling_id);
    }

    true
}

pub(in crate::core::commands) fn indent_target_status(
    document: &Document,
    block_id: BlockId,
) -> IndentTargetStatus {
    let Some(block) = document.get_block(&block_id) else {
        return IndentTargetStatus::MissingPreviousSibling;
    };

    let prev_sibling_id = if let Some(parent_id) = block.parent {
        let Some(parent) = document.get_block(&parent_id) else {
            return IndentTargetStatus::MissingPreviousSibling;
        };
        let Some(idx) = parent.children.iter().position(|&id| id == block_id) else {
            return IndentTargetStatus::MissingPreviousSibling;
        };
        if idx == 0 {
            return IndentTargetStatus::MissingPreviousSibling;
        }
        parent.children[idx - 1]
    } else {
        let Some(page) = document.find_page_of_block(&block_id) else {
            return IndentTargetStatus::MissingPreviousSibling;
        };
        let Some(idx) = page.root_blocks.iter().position(|&id| id == block_id) else {
            return IndentTargetStatus::MissingPreviousSibling;
        };
        if idx == 0 || idx == document.hidden_root_count(page) {
            return IndentTargetStatus::MissingPreviousSibling;
        }
        page.root_blocks[idx - 1]
    };

    let Some(prev_sibling) = document.get_block(&prev_sibling_id) else {
        return IndentTargetStatus::MissingPreviousSibling;
    };

    if prev_sibling.is_property_block() {
        IndentTargetStatus::PropertyBlockTarget
    } else {
        IndentTargetStatus::Valid
    }
}

pub(in crate::core::commands) fn outdent_block_one_level(
    document: &mut Document,
    block_id: BlockId,
) -> bool {
    let parent_id = match document.get_block(&block_id).and_then(|b| b.parent) {
        Some(id) => id,
        None => return false,
    };

    let grandparent_id = document.get_block(&parent_id).and_then(|b| b.parent);

    if let Some(parent) = document.get_block_mut(&parent_id) {
        parent.children.retain(|&id| id != block_id);
    }

    if let Some(grandparent_id) = grandparent_id {
        let Some(parent_pos) = document
            .get_block(&grandparent_id)
            .and_then(|g| g.children.iter().position(|&id| id == parent_id))
        else {
            return false;
        };

        let Some(grandparent) = document.get_block_mut(&grandparent_id) else {
            return false;
        };
        grandparent.children.insert(parent_pos + 1, block_id);

        if let Some(block) = document.get_block_mut(&block_id) {
            block.parent = Some(grandparent_id);
        }
    } else {
        let Some(page_key) = document
            .find_page_of_block(&parent_id)
            .map(|p| p.key.clone())
        else {
            return false;
        };
        let Some(parent_pos) = document
            .get_page(&page_key)
            .and_then(|p| p.root_blocks.iter().position(|&id| id == parent_id))
        else {
            return false;
        };

        document.insert_root_block_at(&page_key, parent_pos + 1, block_id);

        if let Some(block) = document.get_block_mut(&block_id) {
            block.parent = None;
        }
    }

    true
}

pub(in crate::core::commands) fn outdent_block_one_level_line_stable(
    document: &mut Document,
    block_id: BlockId,
) -> bool {
    let parent_id = match document.get_block(&block_id).and_then(|b| b.parent) {
        Some(id) => id,
        None => return false,
    };

    let grandparent_id = document.get_block(&parent_id).and_then(|b| b.parent);
    let page_key = if grandparent_id.is_none() {
        match document
            .find_page_of_block(&parent_id)
            .map(|p| p.key.clone())
        {
            Some(key) => Some(key),
            None => return false,
        }
    } else {
        None
    };

    let (block_index_in_parent, tail_siblings, block_existing_children) = {
        let Some(parent) = document.get_block(&parent_id) else {
            return false;
        };
        let Some(idx) = parent.children.iter().position(|&id| id == block_id) else {
            return false;
        };
        let tail = parent.children[idx + 1..].to_vec();
        let children = match document.get_block(&block_id) {
            Some(b) => b.children.clone(),
            None => return false,
        };
        (idx, tail, children)
    };

    // Remove the block and all following siblings from old parent.
    if let Some(parent) = document.get_block_mut(&parent_id) {
        parent.children.truncate(block_index_in_parent);
    } else {
        return false;
    }

    // Move block one level up directly after its previous parent.
    if let Some(grandparent_id) = grandparent_id {
        let Some(parent_pos) = document
            .get_block(&grandparent_id)
            .and_then(|g| g.children.iter().position(|&id| id == parent_id))
        else {
            return false;
        };

        let Some(grandparent) = document.get_block_mut(&grandparent_id) else {
            return false;
        };
        grandparent.children.insert(parent_pos + 1, block_id);

        if let Some(block) = document.get_block_mut(&block_id) {
            block.parent = Some(grandparent_id);
        }
    } else {
        let Some(page_key) = page_key else {
            return false;
        };
        let Some(parent_pos) = document
            .get_page(&page_key)
            .and_then(|p| p.root_blocks.iter().position(|&id| id == parent_id))
        else {
            return false;
        };

        document.insert_root_block_at(&page_key, parent_pos + 1, block_id);

        if let Some(block) = document.get_block_mut(&block_id) {
            block.parent = None;
        }
    }

    let mut new_children = block_existing_children;
    new_children.extend(tail_siblings.iter().copied());
    if let Some(block) = document.get_block_mut(&block_id) {
        block.children = new_children;
    } else {
        return false;
    }

    for child_id in &tail_siblings {
        let Some(child) = document.get_block_mut(child_id) else {
            return false;
        };
        child.parent = Some(block_id);
    }

    true
}
