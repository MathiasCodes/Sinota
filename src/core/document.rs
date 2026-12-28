// Public API for future features
#![allow(dead_code)]

// Document module
//
// Responsibilities:
// - Owns the document model (blocks, ordering, parent/child relationships)
// - Page abstraction (including journal pages)
// - Provides APIs for insert/remove/reorder blocks, indent/outdent operations
//
// Primary specs:
// - spec/20-editor-interaction.md (structural behaviors)
// - spec/80-journal-model.md (journal as normal page)

use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use uuid::Uuid;

use crate::core::config::LinkSchemeTable;
use crate::core::persistence::NotedMountPoint;
use crate::core::query_block::QueryResultTable;
use crate::core::text::TextBuffer;

mod copied_ids;
mod integrity;
mod journal_frontmatter;
mod line_ending;
mod list_numbering;
mod mutations;
mod queries;

pub use line_ending::LineEnding;
pub use list_numbering::ListOwner;

/// Unique identifier for a block
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BlockId(Uuid);

impl BlockId {
    /// Generate a new unique BlockId
    pub fn new() -> Self {
        BlockId(Uuid::new_v4())
    }

    /// Create a BlockId from an existing UUID
    pub fn from_uuid(uuid: Uuid) -> Self {
        BlockId(uuid)
    }

    /// Get the underlying UUID
    pub fn as_uuid(&self) -> Uuid {
        self.0
    }

    /// Parse a BlockId from a string (expects UUID format)
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(value: &str) -> Option<Self> {
        Uuid::parse_str(value).ok().map(BlockId)
    }
}

impl Default for BlockId {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Display for BlockId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Type of block ID (temporary or permanent)
///
/// Temporary IDs are assigned to all new blocks and are not persisted to disk.
/// Permanent IDs are assigned when a block is referenced by another block
/// (via block reference `((block-id))`) and are persisted to disk.
///
/// This distinction enables:
/// - External editor compatibility (only permanent IDs in Markdown files)
/// - Undo/redo stability (IDs don't change during promotion)
/// - Minimal file churn (most blocks don't need IDs in files)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum BlockIdType {
    /// Temporary ID (not persisted to disk)
    #[default]
    Temporary,
    /// Permanent ID (persisted to disk as `id::` property)
    Permanent,
}

/// Type of block (normal content or property/frontmatter)
///
/// This enum distinguishes between regular content blocks and property blocks
/// (frontmatter metadata). Property blocks are stored at the beginning of a page's
/// root_blocks and are rendered with special styling.
///
/// Property blocks:
/// - Have no children (always depth 0)
/// - Store the complete property line in `block.text` (e.g., "tags:: project, work")
/// - Are serialized as `key:: value` lines before content blocks
/// - Are ordered: tags, alias, then alphabetically by key
/// - Are skipped in rendering for journal pages
///
/// **REFACTOR2-01:** Changed from `Property { key }` to `Property` to enable free editing
/// of both property keys and values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum BlockType {
    /// Normal content block
    #[default]
    Normal,

    /// Property block (frontmatter metadata)
    /// The block's text contains the complete property line (e.g., "tags:: project, work")
    /// The key and value are parsed from the text when needed (e.g., during save for normalization)
    Property,
}

/// Canonical page key (normalized for lookups)
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PageKey(String);

impl PageKey {
    /// Create a PageKey from a page name with canonicalization
    /// (trim + collapse whitespace + lowercase)
    pub fn from_name(name: &str) -> Self {
        let canonical = name
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        PageKey(canonical)
    }

    /// Create a PageKey from an already-canonical string (e.g., from file path)
    ///
    /// Use this when the string is already in canonical form (e.g., from file system paths).
    /// For user-provided names, use `from_name` instead.
    pub fn from_canonical(canonical: String) -> Self {
        PageKey(canonical)
    }

    /// Get the canonical string representation
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Check if this page key represents a journal page (format: YYYY-MM-DD)
    pub fn is_journal(&self) -> bool {
        crate::core::view_mode::is_journal_page(&self.0)
    }
}

// REFACTOR-02: PageProperties struct removed
// Properties are now stored as special blocks with BlockType::Property { key }
// See spec/95-persistence.md Section 5.5 for the new data model

/// A block in the document
#[derive(Debug, Clone)]
pub struct Block {
    pub id: BlockId,
    pub id_type: BlockIdType,
    pub block_type: BlockType,
    pub collapsed: bool,
    pub parent: Option<BlockId>,
    pub children: Vec<BlockId>,
    pub revision: u64,
    pub text: TextBuffer,
}

impl Block {
    /// Create a new block with a unique ID and empty text
    /// All new blocks start with temporary IDs and are Normal blocks
    pub fn new() -> Self {
        Block {
            id: BlockId::new(),
            id_type: BlockIdType::Temporary,
            block_type: BlockType::Normal,
            collapsed: false,
            parent: None,
            children: Vec::new(),
            revision: 0,
            text: TextBuffer::new(),
        }
    }

    /// Create a new block with initial text
    /// All new blocks start with temporary IDs and are Normal blocks
    pub fn with_text(text: &str) -> Self {
        Block {
            id: BlockId::new(),
            id_type: BlockIdType::Temporary,
            block_type: BlockType::Normal,
            collapsed: false,
            parent: None,
            children: Vec::new(),
            revision: 0,
            text: TextBuffer::from_str(text),
        }
    }

    /// Create a block with a specific ID and text (for undo/redo operations)
    /// This is used when restoring a deleted block with its original ID
    /// The ID type defaults to Temporary; use with_id_text_and_type for permanent IDs
    pub fn with_id_and_text(id: BlockId, text: &str) -> Self {
        Block {
            id,
            id_type: BlockIdType::Temporary,
            block_type: BlockType::Normal,
            collapsed: false,
            parent: None,
            children: Vec::new(),
            revision: 0,
            text: TextBuffer::from_str(text),
        }
    }

    /// Create a block with a specific ID, text, and ID type (for loading from disk)
    pub fn with_id_text_and_type(id: BlockId, text: &str, id_type: BlockIdType) -> Self {
        Block {
            id,
            id_type,
            block_type: BlockType::Normal,
            collapsed: false,
            parent: None,
            children: Vec::new(),
            revision: 0,
            text: TextBuffer::from_str(text),
        }
    }

    /// Create a property block with complete property line text
    /// Property blocks are used for page frontmatter (e.g., tags::, alias::, etc.)
    ///
    /// **REFACTOR2-02:** Changed to accept complete line text (e.g., "tags:: project, work")
    /// instead of separate key and value parameters.
    pub fn new_property(line_text: &str) -> Self {
        Block {
            id: BlockId::new(),
            id_type: BlockIdType::Temporary,
            block_type: BlockType::Property,
            collapsed: false,
            parent: None,
            children: Vec::new(),
            revision: 0,
            text: TextBuffer::from_str(line_text),
        }
    }

    /// Check whether this block is collapsed.
    pub fn is_collapsed(&self) -> bool {
        self.collapsed
    }

    /// Set collapsed state for this block.
    pub fn set_collapsed(&mut self, collapsed: bool) {
        self.collapsed = collapsed;
    }

    /// Check if this block is a property block
    pub fn is_property_block(&self) -> bool {
        matches!(self.block_type, BlockType::Property)
    }

    /// Get the property key if this is a property block
    /// Parses the key from the block's text (e.g., "tags:: value" -> Some("tags"))
    ///
    /// **REFACTOR2-02:** Changed to parse key from `block.text` and return owned String.
    /// Returns None if this is not a property block or if the key cannot be parsed.
    pub fn property_key(&self) -> Option<String> {
        if !self.is_property_block() {
            return None;
        }

        // Parse key from text (format: "key:: value")
        let text = self.text_content();
        if let Some(pos) = text.find("::") {
            let key = text[..pos].trim();
            // REFACTOR2-01: Return empty string for empty key (e.g., ":: value")
            return Some(key.to_string());
        }
        None
    }

    /// Parse property line into key and value
    /// Returns None if the text doesn't match the "key:: value" pattern
    ///
    /// **REFACTOR2-02:** New helper function for parsing property lines.
    pub fn parse_property_line(&self) -> Option<(String, String)> {
        if !self.is_property_block() {
            return None;
        }

        let text = self.text_content();
        if let Some(pos) = text.find("::") {
            let key = text[..pos].trim();
            let value = text[pos + 2..].trim();
            if !key.is_empty() {
                return Some((key.to_string(), value.to_string()));
            }
        }
        None
    }

    /// Check if this block has a permanent ID
    pub fn is_permanent(&self) -> bool {
        self.id_type == BlockIdType::Permanent
    }

    /// Promote this block's ID from temporary to permanent
    /// This is called when the block is referenced by another block
    /// The UUID value is preserved (only the type changes)
    pub fn promote_to_permanent(&mut self) {
        self.id_type = BlockIdType::Permanent;
    }

    /// Increment the revision counter (called on text changes)
    pub fn increment_revision(&mut self) {
        self.revision += 1;
    }

    /// Get the text content as a string
    pub fn text_content(&self) -> String {
        self.text.to_string()
    }

    /// Insert text at the given byte offset
    pub fn insert_text(&mut self, byte_offset: usize, text: &str) {
        self.text.insert(byte_offset, text);
        self.increment_revision();
    }

    /// Delete a range of bytes
    pub fn delete_text(&mut self, start_byte: usize, end_byte: usize) {
        self.text.delete(start_byte, end_byte);
        self.increment_revision();
    }

    /// Get the length of the text in bytes
    pub fn text_len_bytes(&self) -> usize {
        self.text.len_bytes()
    }
}

impl Default for Block {
    fn default() -> Self {
        Self::new()
    }
}

/// A page in the document
///
/// REFACTOR-02: Properties are now stored as special blocks (BlockType::Property)
/// at the beginning of root_blocks, not as a separate field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileSignature {
    pub modified: std::time::SystemTime,
    pub size_bytes: u64,
    pub content_hash: u64,
}

#[derive(Debug, Clone)]
pub enum PageOrigin {
    LocalNormal,
    LocalJournal,
    Mounted {
        mount_alias: String,
        relative_path: PathBuf,
    },
}

#[derive(Debug, Clone)]
pub struct Page {
    pub key: PageKey,
    pub display_name: String,
    pub origin: PageOrigin,
    pub root_blocks: Vec<BlockId>,

    /// File of a local page relative to the workspace root, as loaded or
    /// imported (spec/95-persistence.md §2.1). `None` for a new page, which
    /// gets the computed path, and for a mounted page.
    pub local_path: Option<PathBuf>,

    /// File modification time (for external edit detection)
    /// None if page has never been saved/loaded from disk
    pub mtime: Option<std::time::SystemTime>,

    /// Last observed on-disk signature for this page.
    /// Updated when the page is loaded or saved.
    pub file_signature: Option<FileSignature>,

    /// Last signature written by Sinota itself.
    /// Used to suppress reload handling for own-save file watcher events.
    pub last_local_save_signature: Option<FileSignature>,

    /// Line-ending style used when this page's file is written
    /// (spec/95-persistence.md §9.1.1). Detected on load and reload;
    /// platform-native for new pages.
    pub line_ending: LineEnding,

    /// Dirty flag indicating the page has unsaved changes
    ///
    /// Set to true when:
    /// - Page content is modified (blocks added/removed/edited)
    /// - Page is newly created
    ///
    /// Set to false when:
    /// - Page is successfully saved to disk
    /// - Page is loaded from disk
    pub dirty: bool,

    /// Monotonic generation for dirty-state transitions.
    ///
    /// Incremented whenever the page is marked dirty so background save
    /// completions can tell whether the page changed after a snapshot.
    pub dirty_generation: u64,
}

impl Page {
    pub const DEFAULT_NAME: &'static str = "default";

    /// Create a new page with the given name
    /// REFACTOR-02: Properties are now stored as blocks, not in a separate field
    pub fn new(name: String) -> Self {
        let key = PageKey::from_name(&name);
        let is_journal = key.is_journal();
        Page {
            key,
            display_name: name,
            origin: if is_journal {
                PageOrigin::LocalJournal
            } else {
                PageOrigin::LocalNormal
            },
            root_blocks: Vec::new(),
            local_path: None,
            mtime: None,
            file_signature: None,
            last_local_save_signature: None,
            line_ending: LineEnding::platform_native(),
            dirty: true, // New pages are dirty by default
            dirty_generation: 0,
        }
    }

    pub fn is_default(&self) -> bool {
        self.key.as_str() == PageKey::from_name(Self::DEFAULT_NAME).as_str()
    }

    /// Give a page which has a file the file name of its display name, in the
    /// same folder.
    pub(crate) fn rename_file_to_display_name(&mut self) {
        let path = match &mut self.origin {
            PageOrigin::Mounted { relative_path, .. } => relative_path,
            PageOrigin::LocalNormal | PageOrigin::LocalJournal => {
                let Some(local_path) = &mut self.local_path else {
                    return;
                };
                local_path
            }
        };
        path.set_file_name(crate::core::persistence::page_filename(&self.display_name));
    }

    pub fn new_with_origin(name: String, origin: PageOrigin) -> Self {
        let mut page = Self::new(name);
        page.origin = origin;
        page
    }

    pub fn new_mounted(name: String, mount_alias: String, relative_path: PathBuf) -> Self {
        Self::new_with_origin(
            name,
            PageOrigin::Mounted {
                mount_alias,
                relative_path,
            },
        )
    }
}

/// The workspace a document was loaded from.
#[derive(Debug, Clone)]
pub(crate) struct LoadedWorkspace {
    /// Another one for each loading, so also for each running Sinota.
    pub(crate) session: Uuid,
    /// Its folder without links.
    pub(crate) resolved: Option<std::path::PathBuf>,
    /// Which folder was at its path, see [`LoadedWorkspace::folder_id_of`].
    pub(crate) folder_id: Option<(u64, u64)>,
    /// The mount points below which its folder and those of its mounts lay.
    pub(crate) mount_points: Vec<NotedMountPoint>,
    /// Subfolders whose pages are not loaded for lack of permission, of which
    /// the user has to know.
    pub(crate) unreadable_folders: Vec<std::path::PathBuf>,
    /// The unsaved text of earlier sessions which this one has recovered.
    pub(crate) recovered: Vec<StoredText>,
    /// When it was loaded, for [`LoadedWorkspace::now`].
    pub(crate) loaded_at: (std::time::SystemTime, std::time::Instant),
}

/// The unsaved text of a session as it was stored at one time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StoredText {
    pub(crate) session: String,
    pub(crate) written: std::time::SystemTime,
}

impl LoadedWorkspace {
    pub(crate) fn at(folder: &std::path::Path) -> Self {
        Self {
            session: Uuid::new_v4(),
            resolved: folder.canonicalize().ok(),
            folder_id: Self::folder_id_of(folder),
            mount_points: Vec::new(),
            unreadable_folders: Vec::new(),
            recovered: Vec::new(),
            loaded_at: (std::time::SystemTime::now(), std::time::Instant::now()),
        }
    }

    /// The time for this session. It never goes back, also if the clock is set.
    pub(crate) fn now(&self) -> std::time::SystemTime {
        self.loaded_at.0 + self.loaded_at.1.elapsed()
    }

    /// Device and inode of `folder`. Another drive at its path has others. The
    /// standard library does not offer them on Windows.
    pub(crate) fn folder_id_of(folder: &std::path::Path) -> Option<(u64, u64)> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let folder = std::fs::metadata(folder).ok()?;
            Some((folder.dev(), folder.ino()))
        }
        #[cfg(not(unix))]
        {
            let _ = folder;
            None
        }
    }
}

/// The main document structure
#[derive(Debug, Clone)]
pub struct Document {
    /// `None` if it was not loaded from disk.
    pub(crate) loaded_workspace: Option<LoadedWorkspace>,

    /// All blocks in the document, indexed by BlockId
    blocks: HashMap<BlockId, Block>,

    /// All pages in the document, indexed by PageKey
    pages: HashMap<PageKey, Page>,

    /// Root block ownership index: root BlockId -> owning PageKey.
    ///
    /// This avoids repeated page root-scans in `find_page_of_block`.
    root_block_page_index: HashMap<BlockId, PageKey>,

    /// Set of permanent block IDs (for Markdown persistence)
    /// Blocks with permanent IDs are persisted to disk with `id::` property
    /// Blocks with temporary IDs are not persisted (regenerated on load)
    permanent_block_ids: std::collections::HashSet<BlockId>,

    /// Former IDs of temporary-ID copies, by the ID of the copy.
    copied_ids: HashMap<BlockId, BlockId>,
    /// Former IDs whose block was removed or replaced, not yet given back.
    released_ids: std::collections::HashSet<BlockId>,

    /// Monotonic counter for page dirty generations.
    next_dirty_generation: u64,

    /// Derived runtime cache for analyzed query block results.
    ///
    /// This is intentionally not serializable/persisted.  It is keyed by the
    /// query block's identity/revision plus a cheap document-wide generation so
    /// visible unchanged query blocks can be rendered without rescanning the
    /// workspace on every frame.
    query_result_cache: RefCell<HashMap<QueryResultCacheKey, QueryResultTable>>,
    content_block_key_cache: RefCell<Option<(u64, std::rc::Rc<[String]>)>>,
    #[cfg(test)]
    pub(crate) content_block_key_collection_count: std::cell::Cell<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct QueryResultCacheKey {
    block_id: BlockId,
    block_revision: u64,
    workspace_generation: u64,
    link_schemes: LinkSchemeTable,
}

impl Document {
    /// Create a new empty document
    pub fn new() -> Self {
        Document {
            loaded_workspace: None,
            blocks: HashMap::new(),
            pages: HashMap::new(),
            root_block_page_index: HashMap::new(),
            permanent_block_ids: std::collections::HashSet::new(),
            copied_ids: HashMap::new(),
            released_ids: std::collections::HashSet::new(),
            next_dirty_generation: 1,
            query_result_cache: RefCell::new(HashMap::new()),
            content_block_key_cache: RefCell::new(None),
            #[cfg(test)]
            content_block_key_collection_count: std::cell::Cell::new(0),
        }
    }

    pub(crate) fn workspace_generation(&self) -> u64 {
        self.next_dirty_generation
    }

    pub(crate) fn cached_content_block_keys(&self) -> Option<std::rc::Rc<[String]>> {
        let cache = self.content_block_key_cache.borrow();
        cache.as_ref().and_then(|(generation, keys)| {
            (*generation == self.workspace_generation()).then(|| keys.clone())
        })
    }

    pub(crate) fn store_content_block_keys(&self, keys: Vec<String>) -> std::rc::Rc<[String]> {
        #[cfg(test)]
        self.content_block_key_collection_count
            .set(self.content_block_key_collection_count.get() + 1);
        let keys: std::rc::Rc<[String]> = keys.into();
        *self.content_block_key_cache.borrow_mut() =
            Some((self.workspace_generation(), keys.clone()));
        keys
    }

    pub(crate) fn query_result_cache_key(
        &self,
        block_id: BlockId,
        block_revision: u64,
        link_schemes: &LinkSchemeTable,
    ) -> QueryResultCacheKey {
        QueryResultCacheKey {
            block_id,
            block_revision,
            workspace_generation: self.workspace_generation(),
            link_schemes: link_schemes.clone(),
        }
    }

    pub(crate) fn cached_query_result(
        &self,
        key: &QueryResultCacheKey,
    ) -> Option<QueryResultTable> {
        self.query_result_cache.borrow().get(key).cloned()
    }

    pub(crate) fn store_query_result(
        &self,
        key: QueryResultCacheKey,
        table: QueryResultTable,
    ) -> QueryResultTable {
        self.query_result_cache
            .borrow_mut()
            .insert(key, table.clone());
        table
    }

    fn bump_workspace_generation(&mut self) -> u64 {
        let generation = self.next_dirty_generation;
        self.next_dirty_generation += 1;
        self.query_result_cache.get_mut().clear();
        generation
    }

    /// Create a new block and add it to the document
    /// Returns the BlockId of the newly created block
    pub fn create_block(&mut self) -> BlockId {
        let block = Block::new();
        let id = block.id;
        self.blocks.insert(id, block);
        id
    }

    /// Insert a block with a specific ID (for undo/redo operations)
    /// This is used when restoring a deleted block with its original ID
    /// Returns true if successful, false if a block with this ID already exists
    pub fn insert_block_with_id(&mut self, block: Block) -> bool {
        let id = block.id;
        if self.blocks.contains_key(&id) {
            return false;
        }

        // Track permanent IDs
        if block.is_permanent() {
            self.permanent_block_ids.insert(id);
        }

        self.blocks.insert(id, block);
        true
    }

    /// Create a new block with initial text and add it to the document
    /// Returns the BlockId of the newly created block
    pub fn create_block_with_text(&mut self, text: &str) -> BlockId {
        let block = Block::with_text(text);
        let id = block.id;
        self.blocks.insert(id, block);
        id
    }

    /// Get a block by its ID
    pub fn get_block(&self, id: &BlockId) -> Option<&Block> {
        self.blocks.get(id)
    }

    /// Get a mutable reference to a block by its ID
    pub fn get_block_mut(&mut self, id: &BlockId) -> Option<&mut Block> {
        if self.blocks.contains_key(id) {
            self.bump_workspace_generation();
        }
        self.blocks.get_mut(id)
    }

    /// Ensure a page exists and has at least one root block.
    ///
    /// This is a convenience method for opening/navigating to pages:
    /// - Creates the page if it doesn't exist
    /// - Creates a root block if the page has no blocks
    ///
    /// Returns `Some((page_key, first_block_id, created_block))` on success,
    /// where `created_block` is `Some(block_id)` if a new block was created.
    /// Returns `None` if the operation failed.
    pub fn ensure_page_with_root_block(
        &mut self,
        page_name: &str,
    ) -> Option<(PageKey, BlockId, Option<BlockId>)> {
        let page_key = PageKey::from_name(page_name);
        self.get_or_create_page(page_name.to_string());

        let (first_block_id, created) = self.ensure_displayed_root_block(&page_key)?;

        Some((page_key, first_block_id, created.then_some(first_block_id)))
    }

    /// Ensure a page exists and has at least one root block, using a specific
    /// origin when creating a missing page.
    ///
    /// If the page already exists, its current origin is preserved.
    pub fn ensure_page_with_root_block_with_origin(
        &mut self,
        page_name: &str,
        create_origin: PageOrigin,
    ) -> Option<(PageKey, BlockId, Option<BlockId>)> {
        let page_key = PageKey::from_name(page_name);
        if !self.pages.contains_key(&page_key) {
            let page = Page::new_with_origin(page_name.to_string(), create_origin);
            self.pages.insert(page_key.clone(), page);
        }

        let (first_block_id, created) = self.ensure_displayed_root_block(&page_key)?;

        Some((page_key, first_block_id, created.then_some(first_block_id)))
    }

    /// Resolve a block reference to its text content
    ///
    /// Returns the first line of the block's text (no children).
    /// Returns None if the block is not found.
    ///
    /// This is used for rendering block references in the format `((block-id))`.
    /// According to spec/60-content-formatting.md §4.4.1, we display the
    /// referenced block's text instead of the ID for better readability.
    pub fn resolve_block_text(&self, block_id: &BlockId) -> Option<String> {
        let block = self.blocks.get(block_id)?;
        let text = block.text.to_string();

        // Return first line only (no children)
        // Split on newline and take first line
        let first_line = text.lines().next().unwrap_or("");
        Some(first_line.to_string())
    }

    /// Promote a block ID from temporary to permanent
    ///
    /// MD-C3: This method promotes a block's ID from temporary to permanent
    /// and updates the document's internal tracking.
    ///
    /// The promotion:
    /// - Updates the block's `id_type` field to `Permanent`
    /// - Adds the block ID to the `permanent_block_ids` set
    /// - Is idempotent (safe to call multiple times)
    ///
    /// Returns true if successful, false if block doesn't exist.
    pub fn promote_block_id(&mut self, block_id: &BlockId) -> bool {
        // Get the block and promote its ID
        if let Some(block) = self.blocks.get_mut(block_id) {
            block.promote_to_permanent();
            self.permanent_block_ids.insert(*block_id);
            true
        } else {
            false
        }
    }

    /// Check if a block ID is permanent
    ///
    /// Returns true if the block has a permanent ID, false otherwise.
    /// Returns false if the block doesn't exist.
    pub fn is_block_id_permanent(&self, block_id: &BlockId) -> bool {
        self.permanent_block_ids.contains(block_id)
    }

    /// Get all permanent block IDs
    ///
    /// Returns a reference to the set of permanent block IDs.
    /// This is useful for serialization (only permanent IDs are written to disk).
    pub fn permanent_block_ids(&self) -> &std::collections::HashSet<BlockId> {
        &self.permanent_block_ids
    }

    /// Set the parent of a block
    /// Returns true if successful, false if block doesn't exist
    pub fn set_parent(&mut self, block_id: &BlockId, parent_id: Option<BlockId>) -> bool {
        // First, get the old parent ID
        let old_parent_id = if let Some(block) = self.blocks.get(block_id) {
            block.parent
        } else {
            return false;
        };

        // Remove from old parent's children if it had one
        if let Some(old_parent_id) = old_parent_id
            && let Some(old_parent) = self.blocks.get_mut(&old_parent_id)
        {
            old_parent.children.retain(|id| id != block_id);
        }

        // Set new parent
        if let Some(block) = self.blocks.get_mut(block_id) {
            block.parent = parent_id;
        }

        // Add to new parent's children if it has one
        if let Some(new_parent_id) = parent_id
            && let Some(new_parent) = self.blocks.get_mut(&new_parent_id)
        {
            new_parent.children.push(*block_id);
        }

        self.bump_workspace_generation();
        true
    }

    /// Reorder a block within its siblings
    /// Moves block to the specified index among its siblings
    /// Returns true if successful, false if block doesn't exist or index is invalid
    pub fn reorder_block(&mut self, block_id: &BlockId, new_index: usize) -> bool {
        // Get the parent of the block
        let parent_id = if let Some(block) = self.blocks.get(block_id) {
            block.parent
        } else {
            return false;
        };

        // Get the parent's children list
        let children = if let Some(parent_id) = parent_id {
            if let Some(parent) = self.blocks.get_mut(&parent_id) {
                &mut parent.children
            } else {
                return false;
            }
        } else {
            // Block has no parent, can't reorder
            return false;
        };

        // Find current position
        let current_index = if let Some(pos) = children.iter().position(|id| id == block_id) {
            pos
        } else {
            return false;
        };

        // Check if new index is valid
        if new_index >= children.len() {
            return false;
        }

        // Remove from current position and insert at new position
        children.remove(current_index);
        children.insert(new_index, *block_id);

        self.bump_workspace_generation();
        true
    }

    /// Remove a block from the document
    /// Also removes it from its parent's children list
    /// Returns true if the block was removed, false if it didn't exist
    pub fn remove_block(&mut self, block_id: &BlockId) -> bool {
        if let Some(block) = self.blocks.remove(block_id) {
            // Remove from parent's children if it had a parent
            if let Some(parent_id) = block.parent
                && let Some(parent) = self.blocks.get_mut(&parent_id)
            {
                parent.children.retain(|id| id != block_id);
            }

            // Remove root ownership entry for root blocks.
            if block.parent.is_none() {
                self.root_block_page_index.remove(block_id);
            }

            // Remove from permanent IDs set if it was permanent
            self.permanent_block_ids.remove(block_id);

            self.bump_workspace_generation();
            true
        } else {
            false
        }
    }
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests;
