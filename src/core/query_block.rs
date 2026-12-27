use std::ops::Range;

#[cfg(test)]
use std::cell::Cell;

use crate::core::config::LinkSchemeTable;
use crate::core::document::{Block, BlockId, Document, Page, PageKey};
use crate::core::format::{
    SpanStyle, extract_tag_key, parse_inline_markup, without_numbering_line,
};
use crate::core::templates::template_name;

#[cfg(test)]
thread_local! {
    static BLOCK_QUERY_EXECUTION_COUNT_FOR_TESTS: Cell<usize> = const { Cell::new(0) };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuerySource {
    Pages,
    Blocks,
}

impl QuerySource {
    fn display_name(self) -> &'static str {
        match self {
            Self::Pages => "pages",
            Self::Blocks => "blocks",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryView {
    Table,
    List,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryOperator {
    Is,
    Contains,
    Has,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryOrderDirection {
    Asc,
    Desc,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryOrderBy {
    pub field: QueryFieldPath,
    pub direction: QueryOrderDirection,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryFieldKind {
    Scalar,
    MultiValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryFieldPath {
    Link,
    Name,
    Property(String),
    BlockLink,
    BlockText,
    BlockPage,
    BlockTags,
}

impl QueryFieldPath {
    pub fn display_name(&self) -> String {
        match self {
            Self::Link => "page.link".to_string(),
            Self::Name => "page.name".to_string(),
            Self::Property(key) => format!("page.properties.{key}"),
            Self::BlockLink => "block.link".to_string(),
            Self::BlockText => "block.text".to_string(),
            Self::BlockPage => "block.page".to_string(),
            Self::BlockTags => "block.tags".to_string(),
        }
    }

    pub fn kind(&self) -> QueryFieldKind {
        match self {
            Self::Property(key) if key.eq_ignore_ascii_case("tags") => QueryFieldKind::MultiValue,
            Self::BlockTags => QueryFieldKind::MultiValue,
            _ => QueryFieldKind::Scalar,
        }
    }

    fn source(&self) -> QuerySource {
        match self {
            Self::Link | Self::Name | Self::Property(_) => QuerySource::Pages,
            Self::BlockLink | Self::BlockText | Self::BlockPage | Self::BlockTags => {
                QuerySource::Blocks
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryProjection {
    pub field: QueryFieldPath,
    pub alias: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryComparison {
    pub field: QueryFieldPath,
    pub operator: QueryOperator,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryExpression {
    Comparison(QueryComparison),
    And(Box<QueryExpression>, Box<QueryExpression>),
    Or(Box<QueryExpression>, Box<QueryExpression>),
    Not(Box<QueryExpression>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryAst {
    pub source: QuerySource,
    pub filter: Option<QueryExpression>,
    pub select: Vec<QueryProjection>,
    pub order_by: Option<QueryOrderBy>,
    pub limit: Option<usize>,
    pub view: QueryView,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryBlockErrorKind {
    Parse,
    Analysis,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryBlockError {
    pub kind: QueryBlockErrorKind,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryBlock {
    pub body_range: Range<usize>,
    pub analysis: Result<QueryAst, QueryBlockError>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryResultTable {
    pub columns: Vec<QueryResultColumn>,
    pub rows: Vec<QueryResultRow>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryResultColumn {
    pub field: QueryFieldPath,
    pub header: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryResultRow {
    pub source_page_key: PageKey,
    pub source_block_id: Option<BlockId>,
    pub cells: Vec<QueryResultCell>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryResultCell {
    pub value: QueryResultValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryResultValue {
    Text(String),
    PageLink {
        target: PageKey,
        display_name: String,
    },
    BlockLink {
        target_page: PageKey,
        target_block: BlockId,
        display_name: String,
    },
}

impl QueryResultValue {
    pub fn display_text(&self) -> &str {
        match self {
            Self::Text(value) => value.as_str(),
            Self::PageLink { display_name, .. } => display_name.as_str(),
            Self::BlockLink { display_name, .. } => display_name.as_str(),
        }
    }
}

/// Whether a block with this text shows the result of a query while it is not
/// being edited.
pub fn shows_query_result(text: &str) -> bool {
    detect_query_block_body(&without_numbering_line(text)).is_some()
}

pub fn analyze_query_block(text: &str) -> Option<QueryBlock> {
    let body_range = detect_query_block_body(text)?;
    let body = &text[body_range.clone()];
    Some(QueryBlock {
        body_range,
        analysis: parse_query_body(body),
    })
}

pub fn parse_query_body(body: &str) -> Result<QueryAst, QueryBlockError> {
    Parser::new(body)?.parse_query()
}

pub fn execute_query(document: &Document, ast: &QueryAst) -> QueryResultTable {
    execute_query_with_schemes(document, ast, LinkSchemeTable::built_in())
}

pub fn execute_query_with_schemes(
    document: &Document,
    ast: &QueryAst,
    schemes: &LinkSchemeTable,
) -> QueryResultTable {
    let columns = ast
        .select
        .iter()
        .map(|projection| QueryResultColumn {
            field: projection.field.clone(),
            header: projection
                .alias
                .clone()
                .unwrap_or_else(|| default_header_for_field(&projection.field)),
        })
        .collect();

    if ast.source == QuerySource::Blocks {
        return execute_block_query(document, ast, columns, schemes);
    };

    let mut pages: Vec<_> = document.pages().collect();
    pages.sort_by(|a, b| {
        a.key
            .as_str()
            .cmp(b.key.as_str())
            .then_with(|| {
                a.display_name
                    .to_lowercase()
                    .cmp(&b.display_name.to_lowercase())
            })
            .then_with(|| a.display_name.cmp(&b.display_name))
    });

    let mut pages: Vec<_> = pages
        .into_iter()
        .filter(|page| query_matches_page(document, page, ast.filter.as_ref()))
        .collect();

    if let Some(order_by) = &ast.order_by {
        match (&order_by.field, order_by.direction) {
            (QueryFieldPath::Name, QueryOrderDirection::Asc) => pages.sort_by(page_name_asc_cmp),
            (QueryFieldPath::Name, QueryOrderDirection::Desc) => pages.sort_by(page_name_desc_cmp),
            _ => {}
        }
    }

    if let Some(limit) = ast.limit {
        pages.truncate(limit);
    }

    let rows = pages
        .into_iter()
        .map(|page| QueryResultRow {
            source_page_key: page.key.clone(),
            source_block_id: None,
            cells: ast
                .select
                .iter()
                .map(|projection| QueryResultCell {
                    value: project_page_field(document, page, &projection.field),
                })
                .collect(),
        })
        .collect();

    QueryResultTable { columns, rows }
}

pub fn execute_query_for_block(
    document: &Document,
    block_id: BlockId,
    block_revision: u64,
    ast: &QueryAst,
) -> QueryResultTable {
    execute_query_for_block_with_schemes(
        document,
        block_id,
        block_revision,
        ast,
        LinkSchemeTable::built_in(),
    )
}

pub fn execute_query_for_block_with_schemes(
    document: &Document,
    block_id: BlockId,
    block_revision: u64,
    ast: &QueryAst,
    schemes: &LinkSchemeTable,
) -> QueryResultTable {
    if ast.source != QuerySource::Blocks {
        return execute_query_with_schemes(document, ast, schemes);
    }

    let key = document.query_result_cache_key(block_id, block_revision, schemes);
    if let Some(table) = document.cached_query_result(&key) {
        return table;
    }

    let table = execute_query_with_schemes(document, ast, schemes);
    document.store_query_result(key, table)
}

#[cfg(test)]
pub fn reset_block_query_execution_count_for_tests() {
    BLOCK_QUERY_EXECUTION_COUNT_FOR_TESTS.with(|count| count.set(0));
}

#[cfg(test)]
pub fn block_query_execution_count_for_tests() -> usize {
    BLOCK_QUERY_EXECUTION_COUNT_FOR_TESTS.with(Cell::get)
}

pub fn format_query_result(
    table: &QueryResultTable,
    view: QueryView,
    empty_message: &str,
) -> String {
    match view {
        QueryView::Table => format_query_result_table(table, empty_message),
        QueryView::List => format_query_result_list(table, empty_message),
    }
}

pub fn format_query_result_table(table: &QueryResultTable, empty_message: &str) -> String {
    let headers: Vec<_> = table
        .columns
        .iter()
        .map(|column| escape_table_cell(&column.header))
        .collect();
    let delimiter: Vec<_> = table.columns.iter().map(|_| "---".to_string()).collect();

    let body_rows: Vec<Vec<String>> = if table.rows.is_empty() {
        if table.columns.is_empty() {
            vec![vec![escape_table_cell(empty_message)]]
        } else {
            let mut row = vec![String::new(); table.columns.len()];
            row[0] = escape_table_cell(empty_message);
            vec![row]
        }
    } else {
        table
            .rows
            .iter()
            .map(|row| {
                row.cells
                    .iter()
                    .map(|cell| escape_table_cell(&format_cell_for_markdown(&cell.value)))
                    .collect()
            })
            .collect()
    };

    let header_row = if headers.is_empty() {
        vec![empty_message.to_string()]
    } else {
        headers
    };
    let delimiter_row = if delimiter.is_empty() {
        vec!["---".to_string()]
    } else {
        delimiter
    };

    let mut lines = Vec::new();
    lines.push(format_markdown_row(&header_row));
    lines.push(format_markdown_row(&delimiter_row));
    lines.extend(body_rows.iter().map(|row| format_markdown_row(row)));
    lines.join("\n")
}

pub fn format_query_result_list(table: &QueryResultTable, empty_message: &str) -> String {
    if table.rows.is_empty() {
        return empty_message.to_string();
    }

    table
        .rows
        .iter()
        .map(|row| format_query_result_list_row(table, row))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn query_result_list_row_line_starts(table: &QueryResultTable) -> Vec<usize> {
    let mut starts = Vec::new();
    let mut offset = 0usize;

    for row in &table.rows {
        starts.push(offset);
        offset += format_query_result_list_row(table, row).len() + 1;
    }

    starts
}

fn format_query_result_list_row(table: &QueryResultTable, row: &QueryResultRow) -> String {
    row.cells
        .iter()
        .enumerate()
        .map(|(index, cell)| {
            let value = escape_list_value(&format_cell_for_markdown(&cell.value));
            if row.cells.len() == 1 {
                value
            } else {
                let header = table
                    .columns
                    .get(index)
                    .map(|column| column.header.as_str())
                    .unwrap_or_default();
                format!("{}: {value}", escape_list_value(header))
            }
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

fn format_cell_for_markdown(value: &QueryResultValue) -> String {
    match value {
        QueryResultValue::Text(text) => text.clone(),
        QueryResultValue::PageLink { display_name, .. } => format!("[[{display_name}]]"),
        QueryResultValue::BlockLink { display_name, .. } => display_name.clone(),
    }
}

fn escape_table_cell(value: &str) -> String {
    value.replace('|', "\\|").replace('\n', " ")
}

fn escape_list_value(value: &str) -> String {
    value.replace('\n', " ")
}

fn format_markdown_row(cells: &[String]) -> String {
    format!("| {} |", cells.join(" | "))
}

fn default_header_for_field(field: &QueryFieldPath) -> String {
    match field {
        QueryFieldPath::Link => "Link".to_string(),
        QueryFieldPath::Name => "Name".to_string(),
        QueryFieldPath::Property(key) => key.clone(),
        QueryFieldPath::BlockLink => "Block".to_string(),
        QueryFieldPath::BlockText => "Text".to_string(),
        QueryFieldPath::BlockPage => "Page".to_string(),
        QueryFieldPath::BlockTags => "Tags".to_string(),
    }
}

fn query_matches_page(document: &Document, page: &Page, filter: Option<&QueryExpression>) -> bool {
    let Some(filter) = filter else {
        return true;
    };
    evaluate_expression(document, page, filter)
}

#[derive(Debug, Clone, Copy)]
struct BlockQuerySource<'a> {
    page: &'a Page,
    block: &'a Block,
    source_index: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct InlineTagMention {
    key: String,
    display_name: String,
}

fn execute_block_query(
    document: &Document,
    ast: &QueryAst,
    columns: Vec<QueryResultColumn>,
    schemes: &LinkSchemeTable,
) -> QueryResultTable {
    #[cfg(test)]
    BLOCK_QUERY_EXECUTION_COUNT_FOR_TESTS.with(|count| count.set(count.get() + 1));

    let mut blocks = collect_query_source_blocks(document);

    blocks.retain(|source| query_matches_block(document, source, ast.filter.as_ref(), schemes));

    if let Some(order_by) = &ast.order_by {
        match (&order_by.field, order_by.direction) {
            (QueryFieldPath::BlockPage, QueryOrderDirection::Asc) => {
                blocks.sort_by(block_page_asc_cmp);
            }
            (QueryFieldPath::BlockPage, QueryOrderDirection::Desc) => {
                blocks.sort_by(block_page_desc_cmp);
            }
            _ => {}
        }
    }

    if let Some(limit) = ast.limit {
        blocks.truncate(limit);
    }

    let rows = blocks
        .into_iter()
        .map(|source| QueryResultRow {
            source_page_key: source.page.key.clone(),
            source_block_id: Some(source.block.id),
            cells: ast
                .select
                .iter()
                .map(|projection| QueryResultCell {
                    value: project_block_field(document, &source, &projection.field, schemes),
                })
                .collect(),
        })
        .collect();

    QueryResultTable { columns, rows }
}

fn collect_query_source_blocks(document: &Document) -> Vec<BlockQuerySource<'_>> {
    let mut pages: Vec<_> = document.pages().filter(|page| !page.is_default()).collect();
    pages.sort_by(page_source_asc_cmp);

    let mut sources = Vec::new();
    for page in pages {
        for root_id in &page.root_blocks {
            collect_query_source_block_subtree(document, page, *root_id, false, &mut sources);
        }
    }

    sources
}

fn collect_query_source_block_subtree<'a>(
    document: &'a Document,
    page: &'a Page,
    block_id: BlockId,
    inside_template: bool,
    sources: &mut Vec<BlockQuerySource<'a>>,
) {
    let Some(block) = document.get_block(&block_id) else {
        return;
    };

    let inside_template = inside_template || template_name(&block.text_content()).is_some();
    if !inside_template && !block.is_property_block() {
        let source_index = sources.len();
        sources.push(BlockQuerySource {
            page,
            block,
            source_index,
        });
    }

    for child_id in &block.children {
        collect_query_source_block_subtree(document, page, *child_id, inside_template, sources);
    }
}

fn query_matches_block(
    document: &Document,
    source: &BlockQuerySource<'_>,
    filter: Option<&QueryExpression>,
    schemes: &LinkSchemeTable,
) -> bool {
    let Some(filter) = filter else {
        return true;
    };
    evaluate_block_expression(document, source, filter, schemes)
}

fn evaluate_block_expression(
    document: &Document,
    source: &BlockQuerySource<'_>,
    expression: &QueryExpression,
    schemes: &LinkSchemeTable,
) -> bool {
    match expression {
        QueryExpression::Comparison(comparison) => {
            evaluate_block_comparison(document, source, comparison, schemes)
        }
        QueryExpression::And(lhs, rhs) => {
            evaluate_block_expression(document, source, lhs, schemes)
                && evaluate_block_expression(document, source, rhs, schemes)
        }
        QueryExpression::Or(lhs, rhs) => {
            evaluate_block_expression(document, source, lhs, schemes)
                || evaluate_block_expression(document, source, rhs, schemes)
        }
        QueryExpression::Not(inner) => !evaluate_block_expression(document, source, inner, schemes),
    }
}

fn evaluate_block_comparison(
    _document: &Document,
    source: &BlockQuerySource<'_>,
    comparison: &QueryComparison,
    schemes: &LinkSchemeTable,
) -> bool {
    match (&comparison.field, comparison.operator) {
        (QueryFieldPath::BlockLink, QueryOperator::Is)
        | (QueryFieldPath::BlockText, QueryOperator::Is) => {
            canonical_text_eq(&source.block.text_content(), &comparison.value)
        }
        (QueryFieldPath::BlockLink, QueryOperator::Contains)
        | (QueryFieldPath::BlockText, QueryOperator::Contains) => {
            text_contains_case_insensitive(&source.block.text_content(), &comparison.value)
        }
        (QueryFieldPath::BlockPage, QueryOperator::Is) => {
            canonical_text_eq(&source.page.display_name, &comparison.value)
        }
        (QueryFieldPath::BlockPage, QueryOperator::Contains) => {
            text_contains_case_insensitive(&source.page.display_name, &comparison.value)
        }
        (QueryFieldPath::BlockTags, QueryOperator::Has) => {
            inline_tag_mentions(&source.block.text_content(), schemes)
                .iter()
                .any(|tag| canonical_tag_eq(&tag.key, &comparison.value))
        }
        _ => false,
    }
}

fn project_block_field(
    _document: &Document,
    source: &BlockQuerySource<'_>,
    field: &QueryFieldPath,
    schemes: &LinkSchemeTable,
) -> QueryResultValue {
    match field {
        QueryFieldPath::BlockLink => QueryResultValue::BlockLink {
            target_page: source.page.key.clone(),
            target_block: source.block.id,
            display_name: source.block.text_content(),
        },
        QueryFieldPath::BlockText => QueryResultValue::Text(source.block.text_content()),
        QueryFieldPath::BlockPage => QueryResultValue::Text(source.page.display_name.clone()),
        QueryFieldPath::BlockTags => QueryResultValue::Text(
            inline_tag_mentions(&source.block.text_content(), schemes)
                .into_iter()
                .map(|tag| tag.display_name)
                .collect::<Vec<_>>()
                .join(", "),
        ),
        QueryFieldPath::Link | QueryFieldPath::Name | QueryFieldPath::Property(_) => {
            QueryResultValue::Text(String::new())
        }
    }
}

fn inline_tag_mentions(text: &str, schemes: &LinkSchemeTable) -> Vec<InlineTagMention> {
    let mut mentions = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for span in parse_inline_markup(text, schemes) {
        if span.style != SpanStyle::Tag {
            continue;
        }

        let Some(key) = extract_tag_key(text, &span) else {
            continue;
        };

        if seen.insert(key.clone()) {
            mentions.push(InlineTagMention {
                key,
                display_name: text[span.start_byte + '#'.len_utf8()..span.end_byte].to_string(),
            });
        }
    }

    mentions.sort_by(|a, b| {
        a.key
            .cmp(&b.key)
            .then_with(|| a.display_name.cmp(&b.display_name))
    });

    mentions
}

fn page_source_asc_cmp(a: &&Page, b: &&Page) -> std::cmp::Ordering {
    a.display_name
        .to_lowercase()
        .cmp(&b.display_name.to_lowercase())
        .then_with(|| a.display_name.cmp(&b.display_name))
        .then_with(|| a.key.as_str().cmp(b.key.as_str()))
}

fn block_page_asc_cmp(a: &BlockQuerySource<'_>, b: &BlockQuerySource<'_>) -> std::cmp::Ordering {
    a.page
        .display_name
        .to_lowercase()
        .cmp(&b.page.display_name.to_lowercase())
        .then_with(|| a.page.display_name.cmp(&b.page.display_name))
        .then_with(|| a.page.key.as_str().cmp(b.page.key.as_str()))
        .then_with(|| a.source_index.cmp(&b.source_index))
}

fn block_page_desc_cmp(a: &BlockQuerySource<'_>, b: &BlockQuerySource<'_>) -> std::cmp::Ordering {
    b.page
        .display_name
        .to_lowercase()
        .cmp(&a.page.display_name.to_lowercase())
        .then_with(|| b.page.display_name.cmp(&a.page.display_name))
        .then_with(|| b.page.key.as_str().cmp(a.page.key.as_str()))
        .then_with(|| a.source_index.cmp(&b.source_index))
}

fn evaluate_expression(document: &Document, page: &Page, expression: &QueryExpression) -> bool {
    match expression {
        QueryExpression::Comparison(comparison) => evaluate_comparison(document, page, comparison),
        QueryExpression::And(lhs, rhs) => {
            evaluate_expression(document, page, lhs) && evaluate_expression(document, page, rhs)
        }
        QueryExpression::Or(lhs, rhs) => {
            evaluate_expression(document, page, lhs) || evaluate_expression(document, page, rhs)
        }
        QueryExpression::Not(inner) => !evaluate_expression(document, page, inner),
    }
}

fn evaluate_comparison(document: &Document, page: &Page, comparison: &QueryComparison) -> bool {
    match (&comparison.field, comparison.operator) {
        (QueryFieldPath::Link, QueryOperator::Is) | (QueryFieldPath::Name, QueryOperator::Is) => {
            canonical_text_eq(&page.display_name, &comparison.value)
        }
        (QueryFieldPath::Link, QueryOperator::Contains)
        | (QueryFieldPath::Name, QueryOperator::Contains) => {
            text_contains_case_insensitive(&page.display_name, &comparison.value)
        }
        (QueryFieldPath::Property(key), QueryOperator::Is) => {
            page_property_scalar_value(document, page, key)
                .is_some_and(|value| value == comparison.value)
        }
        (QueryFieldPath::Property(key), QueryOperator::Contains) => {
            page_property_scalar_value(document, page, key)
                .is_some_and(|value| text_contains_case_insensitive(&value, &comparison.value))
        }
        (QueryFieldPath::Property(key), QueryOperator::Has) => {
            page_property_multi_values(document, page, key)
                .iter()
                .any(|value| canonical_tag_eq(value, &comparison.value))
        }
        _ => false,
    }
}

fn project_page_field(
    document: &Document,
    page: &Page,
    field: &QueryFieldPath,
) -> QueryResultValue {
    match field {
        QueryFieldPath::Link => QueryResultValue::PageLink {
            target: page.key.clone(),
            display_name: page.display_name.clone(),
        },
        QueryFieldPath::Name => QueryResultValue::Text(page.display_name.clone()),
        QueryFieldPath::Property(key) if key.eq_ignore_ascii_case("tags") => {
            QueryResultValue::Text(page_property_multi_values(document, page, key).join(", "))
        }
        QueryFieldPath::Property(key) => QueryResultValue::Text(
            page_property_scalar_value(document, page, key).unwrap_or_default(),
        ),
        QueryFieldPath::BlockLink
        | QueryFieldPath::BlockText
        | QueryFieldPath::BlockPage
        | QueryFieldPath::BlockTags => QueryResultValue::Text(String::new()),
    }
}

fn page_property_scalar_value(document: &Document, page: &Page, key: &str) -> Option<String> {
    page_property_entries(document, page, key).last().cloned()
}

fn page_property_multi_values(document: &Document, page: &Page, key: &str) -> Vec<String> {
    if !key.eq_ignore_ascii_case("tags") {
        return Vec::new();
    }

    let mut values = Vec::new();
    for value in page_property_entries(document, page, key) {
        values.extend(
            value
                .split(',')
                .map(str::trim)
                .filter(|entry| !entry.is_empty())
                .map(ToOwned::to_owned),
        );
    }
    values
}

fn page_property_entries(document: &Document, page: &Page, key: &str) -> Vec<String> {
    let key_lower = key.to_lowercase();
    let mut values = Vec::new();

    for block_id in &page.root_blocks {
        let Some(block) = document.get_block(block_id) else {
            continue;
        };

        if !block.is_property_block() {
            break;
        }

        let Some((block_key, value)) = block.parse_property_line() else {
            continue;
        };

        if block_key.to_lowercase() == key_lower {
            values.push(value);
        }
    }

    values
}

fn canonical_text_eq(lhs: &str, rhs: &str) -> bool {
    PageKey::from_name(lhs) == PageKey::from_name(rhs)
}

fn canonical_tag_eq(lhs: &str, rhs: &str) -> bool {
    lhs.trim().to_lowercase() == rhs.trim().to_lowercase()
}

fn text_contains_case_insensitive(haystack: &str, needle: &str) -> bool {
    haystack.to_lowercase().contains(&needle.to_lowercase())
}

fn page_name_asc_cmp(a: &&Page, b: &&Page) -> std::cmp::Ordering {
    a.display_name
        .to_lowercase()
        .cmp(&b.display_name.to_lowercase())
        .then_with(|| a.display_name.cmp(&b.display_name))
        .then_with(|| a.key.as_str().cmp(b.key.as_str()))
}

fn page_name_desc_cmp(a: &&Page, b: &&Page) -> std::cmp::Ordering {
    b.display_name
        .to_lowercase()
        .cmp(&a.display_name.to_lowercase())
        .then_with(|| b.display_name.cmp(&a.display_name))
        .then_with(|| a.key.as_str().cmp(b.key.as_str()))
}

fn detect_query_block_body(text: &str) -> Option<Range<usize>> {
    const OPEN: &str = "{{query";
    const CLOSE: &str = "}}";

    if !text.starts_with(OPEN) || !text.ends_with(CLOSE) {
        return None;
    }

    let after_open = &text[OPEN.len()..];
    let body_start = if after_open.starts_with("\r\n") {
        OPEN.len() + 2
    } else if after_open.starts_with('\n') {
        OPEN.len() + 1
    } else {
        return None;
    };

    let close_start = text.len() - CLOSE.len();
    let before_close = &text[..close_start];
    let body_end = if before_close.ends_with("\r\n") {
        close_start.saturating_sub(2)
    } else if before_close.ends_with('\n') {
        close_start.saturating_sub(1)
    } else {
        return None;
    };

    Some(body_start..body_end.max(body_start))
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum TokenKind {
    Word(String),
    StringLiteral(String),
    Comma,
    LParen,
    RParen,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Token {
    kind: TokenKind,
}

struct Lexer<'a> {
    text: &'a str,
    offset: usize,
}

impl<'a> Lexer<'a> {
    fn new(text: &'a str) -> Self {
        Self { text, offset: 0 }
    }

    fn tokenize(mut self) -> Result<Vec<Token>, QueryBlockError> {
        let mut tokens = Vec::new();

        while let Some((_, ch)) = self.peek_char() {
            if ch.is_whitespace() {
                self.bump_char();
                continue;
            }

            match ch {
                ',' => {
                    self.bump_char();
                    tokens.push(Token {
                        kind: TokenKind::Comma,
                    });
                }
                '(' => {
                    self.bump_char();
                    tokens.push(Token {
                        kind: TokenKind::LParen,
                    });
                }
                ')' => {
                    self.bump_char();
                    tokens.push(Token {
                        kind: TokenKind::RParen,
                    });
                }
                '"' => tokens.push(self.read_string_literal()?),
                _ => tokens.push(self.read_word()?),
            }
        }

        Ok(tokens)
    }

    fn read_string_literal(&mut self) -> Result<Token, QueryBlockError> {
        self.bump_char();
        let mut value = String::new();

        while let Some((_, ch)) = self.peek_char() {
            self.bump_char();
            match ch {
                '"' => {
                    return Ok(Token {
                        kind: TokenKind::StringLiteral(value),
                    });
                }
                '\\' => {
                    let Some((_, escaped)) = self.peek_char() else {
                        return Err(parse_error(
                            "unterminated escape sequence in string literal",
                        ));
                    };
                    self.bump_char();
                    value.push(match escaped {
                        '"' => '"',
                        '\\' => '\\',
                        'n' => '\n',
                        'r' => '\r',
                        't' => '\t',
                        other => other,
                    });
                }
                other => value.push(other),
            }
        }

        Err(parse_error("unterminated string literal"))
    }

    fn read_word(&mut self) -> Result<Token, QueryBlockError> {
        let mut value = String::new();

        while let Some((_, ch)) = self.peek_char() {
            if ch.is_whitespace() || matches!(ch, ',' | '(' | ')' | '"') {
                break;
            }
            value.push(ch);
            self.bump_char();
        }

        if value.is_empty() {
            return Err(parse_error("unexpected token in query body"));
        }

        Ok(Token {
            kind: TokenKind::Word(value),
        })
    }

    fn peek_char(&self) -> Option<(usize, char)> {
        self.text[self.offset..]
            .char_indices()
            .next()
            .map(|(delta, ch)| (self.offset + delta, ch))
    }

    fn bump_char(&mut self) {
        if let Some((_, ch)) = self.peek_char() {
            self.offset += ch.len_utf8();
        }
    }
}

struct Parser {
    tokens: Vec<Token>,
    cursor: usize,
}

impl Parser {
    fn new(body: &str) -> Result<Self, QueryBlockError> {
        Ok(Self {
            tokens: Lexer::new(body).tokenize()?,
            cursor: 0,
        })
    }

    fn parse_query(mut self) -> Result<QueryAst, QueryBlockError> {
        self.expect_word("FROM")?;
        let source = self.parse_source()?;

        let filter = if self.peek_word("WHERE") {
            self.cursor += 1;
            Some(self.parse_expression(source)?)
        } else {
            None
        };

        self.expect_word("SELECT")?;
        let select = self.parse_select_clause(source)?;

        let order_by = if self.consume_word("ORDER") {
            Some(self.parse_order_by_clause(source)?)
        } else {
            None
        };

        let limit = if self.consume_word("LIMIT") {
            Some(self.parse_limit_clause()?)
        } else {
            None
        };

        if !self.consume_word("VIEW") {
            return Err(analysis_error("query requires VIEW clause"));
        }
        let view = self.parse_view()?;

        if self.peek().is_some() {
            return Err(parse_error("unexpected tokens after VIEW clause"));
        }

        Ok(QueryAst {
            source,
            filter,
            select,
            order_by,
            limit,
            view,
        })
    }

    fn parse_source(&mut self) -> Result<QuerySource, QueryBlockError> {
        let token = self
            .next_word()
            .ok_or_else(|| parse_error("expected query source"))?;

        if token.eq_ignore_ascii_case("pages") {
            Ok(QuerySource::Pages)
        } else if token.eq_ignore_ascii_case("blocks") {
            Ok(QuerySource::Blocks)
        } else {
            Err(analysis_error(format!(
                "unsupported query source '{token}'"
            )))
        }
    }

    fn parse_order_by_clause(
        &mut self,
        source: QuerySource,
    ) -> Result<QueryOrderBy, QueryBlockError> {
        if !self.consume_word("BY") {
            return Err(analysis_error("ORDER clause requires BY"));
        }

        let field = self.parse_field_path_for_source(source)?;
        match (source, &field) {
            (QuerySource::Pages, QueryFieldPath::Name)
            | (QuerySource::Blocks, QueryFieldPath::BlockPage) => {}
            (QuerySource::Pages, _) => {
                return Err(analysis_error(format!(
                    "unsupported ORDER BY field '{}'; only page.name is supported",
                    field.display_name()
                )));
            }
            (QuerySource::Blocks, _) => {
                return Err(analysis_error(format!(
                    "unsupported ORDER BY field '{}'; only block.page is supported",
                    field.display_name()
                )));
            }
        }

        let direction = match self.next_word() {
            Some(token) if token.eq_ignore_ascii_case("ASC") => QueryOrderDirection::Asc,
            Some(token) if token.eq_ignore_ascii_case("DESC") => QueryOrderDirection::Desc,
            Some(token) => {
                return Err(analysis_error(format!(
                    "unsupported ORDER BY direction '{token}'; use ASC or DESC"
                )));
            }
            None => return Err(analysis_error("ORDER BY requires ASC or DESC direction")),
        };

        Ok(QueryOrderBy { field, direction })
    }

    fn parse_limit_clause(&mut self) -> Result<usize, QueryBlockError> {
        let token = self
            .next_word()
            .ok_or_else(|| analysis_error("LIMIT requires a non-negative integer"))?;

        if token.starts_with('-') {
            return Err(analysis_error("LIMIT requires a non-negative integer"));
        }

        token
            .parse::<usize>()
            .map_err(|_| analysis_error("LIMIT requires a non-negative integer"))
    }

    fn parse_view(&mut self) -> Result<QueryView, QueryBlockError> {
        let token = self
            .next_word()
            .ok_or_else(|| analysis_error("expected query view kind"))?;

        if token.eq_ignore_ascii_case("TABLE") {
            Ok(QueryView::Table)
        } else if token.eq_ignore_ascii_case("LIST") {
            Ok(QueryView::List)
        } else {
            Err(analysis_error(format!("unsupported query view '{token}'")))
        }
    }

    fn parse_select_clause(
        &mut self,
        source: QuerySource,
    ) -> Result<Vec<QueryProjection>, QueryBlockError> {
        let mut projections = Vec::new();
        loop {
            let field = self.parse_field_path_for_source(source)?;
            let alias = match self.peek() {
                Some(Token {
                    kind: TokenKind::StringLiteral(value),
                    ..
                }) => {
                    let value = value.clone();
                    self.cursor += 1;
                    Some(value)
                }
                _ => None,
            };
            projections.push(QueryProjection { field, alias });

            if !self.consume(TokenKind::Comma) {
                break;
            }
        }

        if projections.is_empty() {
            return Err(parse_error("SELECT requires at least one projection"));
        }

        Ok(projections)
    }

    fn parse_expression(
        &mut self,
        source: QuerySource,
    ) -> Result<QueryExpression, QueryBlockError> {
        self.parse_or_expression(source)
    }

    fn parse_or_expression(
        &mut self,
        source: QuerySource,
    ) -> Result<QueryExpression, QueryBlockError> {
        let mut expr = self.parse_and_expression(source)?;
        while self.peek_word("OR") {
            self.cursor += 1;
            let rhs = self.parse_and_expression(source)?;
            expr = QueryExpression::Or(Box::new(expr), Box::new(rhs));
        }
        Ok(expr)
    }

    fn parse_and_expression(
        &mut self,
        source: QuerySource,
    ) -> Result<QueryExpression, QueryBlockError> {
        let mut expr = self.parse_unary_expression(source)?;
        while self.peek_word("AND") {
            self.cursor += 1;
            let rhs = self.parse_unary_expression(source)?;
            expr = QueryExpression::And(Box::new(expr), Box::new(rhs));
        }
        Ok(expr)
    }

    fn parse_unary_expression(
        &mut self,
        source: QuerySource,
    ) -> Result<QueryExpression, QueryBlockError> {
        if self.peek_word("NOT") {
            self.cursor += 1;
            return Ok(QueryExpression::Not(Box::new(
                self.parse_unary_expression(source)?,
            )));
        }
        self.parse_primary_expression(source)
    }

    fn parse_primary_expression(
        &mut self,
        source: QuerySource,
    ) -> Result<QueryExpression, QueryBlockError> {
        if self.consume(TokenKind::LParen) {
            let expr = self.parse_expression(source)?;
            self.expect(
                TokenKind::RParen,
                "expected ')' to close grouped expression",
            )?;
            return Ok(expr);
        }

        let field = self.parse_field_path_for_source(source)?;
        let operator = self.parse_operator()?;
        let value = self.expect_string_literal("expected quoted string literal after operator")?;

        match (field.kind(), operator) {
            (QueryFieldKind::Scalar, QueryOperator::Has) => {
                return Err(analysis_error(format!(
                    "{} does not support HAS; use IS or CONTAINS for scalar fields",
                    field.display_name()
                )));
            }
            (QueryFieldKind::MultiValue, QueryOperator::Is) => {
                return Err(analysis_error(format!(
                    "{} does not support IS; use HAS for multi-value fields",
                    field.display_name()
                )));
            }
            (QueryFieldKind::MultiValue, QueryOperator::Contains) => {
                return Err(analysis_error(format!(
                    "{} does not support CONTAINS; use HAS for multi-value fields",
                    field.display_name()
                )));
            }
            _ => {}
        }

        Ok(QueryExpression::Comparison(QueryComparison {
            field,
            operator,
            value,
        }))
    }

    fn parse_operator(&mut self) -> Result<QueryOperator, QueryBlockError> {
        let token = self
            .next_word()
            .ok_or_else(|| parse_error("expected query operator"))?;

        if token.eq_ignore_ascii_case("IS") {
            Ok(QueryOperator::Is)
        } else if token.eq_ignore_ascii_case("CONTAINS") {
            Ok(QueryOperator::Contains)
        } else if token.eq_ignore_ascii_case("HAS") {
            Ok(QueryOperator::Has)
        } else {
            Err(analysis_error(format!(
                "unsupported query operator '{token}'"
            )))
        }
    }

    fn parse_field_path(&mut self) -> Result<QueryFieldPath, QueryBlockError> {
        let token = self
            .next_word()
            .ok_or_else(|| parse_error("expected query field path"))?;

        if token.eq_ignore_ascii_case("page.link") {
            return Ok(QueryFieldPath::Link);
        }
        if token.eq_ignore_ascii_case("page.name") {
            return Ok(QueryFieldPath::Name);
        }
        if token.eq_ignore_ascii_case("block.link") {
            return Ok(QueryFieldPath::BlockLink);
        }
        if token.eq_ignore_ascii_case("block.text") {
            return Ok(QueryFieldPath::BlockText);
        }
        if token.eq_ignore_ascii_case("block.page") {
            return Ok(QueryFieldPath::BlockPage);
        }
        if token.eq_ignore_ascii_case("block.tags") {
            return Ok(QueryFieldPath::BlockTags);
        }

        let mut parts = token.split('.');
        let first = parts.next();
        let second = parts.next();
        let third = parts.next();

        if first.is_some_and(|part| part.eq_ignore_ascii_case("page"))
            && second.is_some_and(|part| part.eq_ignore_ascii_case("properties"))
            && third.is_some()
        {
            let property_key = token["page.properties.".len()..].to_string();
            if property_key.is_empty() {
                return Err(parse_error("page.properties.<key> requires a property key"));
            }
            return Ok(QueryFieldPath::Property(property_key));
        }

        Err(analysis_error(format!(
            "unsupported query field path '{token}'"
        )))
    }

    fn parse_field_path_for_source(
        &mut self,
        source: QuerySource,
    ) -> Result<QueryFieldPath, QueryBlockError> {
        let field = self.parse_field_path()?;
        if field.source() == source {
            Ok(field)
        } else {
            Err(analysis_error(format!(
                "{} is not valid in FROM {} queries",
                field.display_name(),
                source.display_name()
            )))
        }
    }

    fn expect_word(&mut self, expected: &str) -> Result<(), QueryBlockError> {
        let Some(token) = self.next_word() else {
            return Err(parse_error(format!("expected '{expected}'")));
        };

        if token.eq_ignore_ascii_case(expected) {
            Ok(())
        } else {
            Err(parse_error(format!(
                "expected '{expected}', found '{token}'"
            )))
        }
    }

    fn expect_string_literal(&mut self, message: &str) -> Result<String, QueryBlockError> {
        match self.peek() {
            Some(Token {
                kind: TokenKind::StringLiteral(value),
                ..
            }) => {
                let value = value.clone();
                self.cursor += 1;
                Ok(value)
            }
            _ => Err(parse_error(message)),
        }
    }

    fn expect(&mut self, kind: TokenKind, message: &str) -> Result<(), QueryBlockError> {
        if self.consume(kind) {
            Ok(())
        } else {
            Err(parse_error(message))
        }
    }

    fn consume(&mut self, kind: TokenKind) -> bool {
        let matches = matches!(
            (self.peek().map(|t| &t.kind), &kind),
            (Some(TokenKind::Comma), TokenKind::Comma)
                | (Some(TokenKind::LParen), TokenKind::LParen)
                | (Some(TokenKind::RParen), TokenKind::RParen)
        );
        if matches {
            self.cursor += 1;
        }
        matches
    }

    fn peek_word(&self, expected: &str) -> bool {
        matches!(
            self.peek(),
            Some(Token {
                kind: TokenKind::Word(word),
                ..
            }) if word.eq_ignore_ascii_case(expected)
        )
    }

    fn consume_word(&mut self, expected: &str) -> bool {
        if self.peek_word(expected) {
            self.cursor += 1;
            true
        } else {
            false
        }
    }

    fn next_word(&mut self) -> Option<String> {
        match self.peek() {
            Some(Token {
                kind: TokenKind::Word(word),
                ..
            }) => {
                let value = word.clone();
                self.cursor += 1;
                Some(value)
            }
            _ => None,
        }
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.cursor)
    }
}

fn parse_error(message: impl Into<String>) -> QueryBlockError {
    QueryBlockError {
        kind: QueryBlockErrorKind::Parse,
        message: message.into(),
    }
}

fn analysis_error(message: impl Into<String>) -> QueryBlockError {
    QueryBlockError {
        kind: QueryBlockErrorKind::Analysis,
        message: message.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::config::LinksConfig;
    use crate::core::document::Document;

    fn parse(body: &str) -> QueryAst {
        parse_query_body(body).expect("query should parse")
    }

    fn document_with_pages() -> Document {
        let mut document = Document::new();

        document.get_or_create_page("Zulu".to_string());
        let zulu = PageKey::from_name("Zulu");
        document.add_property_block(&zulu, "status:: open");
        document.add_property_block(&zulu, "url:: https://zulu.example");
        document.add_property_block(&zulu, "tags:: Tool, Linux");

        document.get_or_create_page("Alpha".to_string());
        let alpha = PageKey::from_name("Alpha");
        document.add_property_block(&alpha, "status:: draft");
        document.add_property_block(&alpha, "url:: https://alpha.example");
        document.add_property_block(&alpha, "tags:: Notes, Writing");

        document.get_or_create_page("Beta".to_string());
        let beta = PageKey::from_name("Beta");
        document.add_property_block(&beta, "status:: open");
        document.add_property_block(&beta, "tags:: Linux, Server");

        document
    }

    fn document_with_block_sources() -> Document {
        let mut document = Document::new();

        document.get_or_create_page(Page::DEFAULT_NAME.to_string());
        let default_key = PageKey::from_name(Page::DEFAULT_NAME);
        let default_block = document.create_block_with_text("Default page #Link should be ignored");
        assert!(document.add_root_block_to_page(&default_key, default_block));

        document.get_or_create_page("Beta".to_string());
        let beta = PageKey::from_name("Beta");
        document.add_property_block(&beta, "tags:: Link");
        let beta_parent = document.create_block_with_text("Beta parent #link");
        let beta_child = document.create_block_with_text("Beta child #LINK");
        let beta_plain_parent = document.create_block_with_text("Beta parent without own tag");
        let beta_plain_child = document.create_block_with_text("Beta child-only #Link");
        assert!(document.add_root_block_to_page(&beta, beta_parent));
        assert!(document.set_parent(&beta_child, Some(beta_parent)));
        assert!(document.add_root_block_to_page(&beta, beta_plain_parent));
        assert!(document.set_parent(&beta_plain_child, Some(beta_plain_parent)));

        document.get_or_create_page("Alpha".to_string());
        let alpha = PageKey::from_name("Alpha");
        let alpha_block = document.create_block_with_text("Alpha normal #Link");
        assert!(document.add_root_block_to_page(&alpha, alpha_block));

        document.get_or_create_page("2026_07_17".to_string());
        let journal = PageKey::from_name("2026_07_17");
        assert!(journal.is_journal());
        let journal_block = document.create_block_with_text("Journal entry #LiNk");
        assert!(document.add_root_block_to_page(&journal, journal_block));

        document
    }

    fn result_texts(result: &QueryResultTable) -> Vec<String> {
        result
            .rows
            .iter()
            .map(|row| row.cells[0].value.display_text().to_string())
            .collect()
    }

    #[test]
    fn recognizes_canonical_query_block_container() {
        let query = analyze_query_block("{{query\nFROM pages\nSELECT page.link\nVIEW TABLE\n}}")
            .expect("query block should be detected");

        assert_eq!(query.body_range, 8..46);
        assert!(query.analysis.is_ok());
    }

    #[test]
    fn recognizes_empty_query_block_without_panicking() {
        let query =
            analyze_query_block("{{query\n}}").expect("empty query block should be detected");

        assert_eq!(query.body_range, 8..8);
        let err = query
            .analysis
            .expect_err("empty query body should be a recoverable parse error");
        assert_eq!(err.kind, QueryBlockErrorKind::Parse);
    }

    #[test]
    fn ignores_non_canonical_inline_like_query_text() {
        assert!(analyze_query_block("{{query FROM pages SELECT page.link VIEW TABLE}}").is_none());
        assert!(
            analyze_query_block("prefix {{query\nFROM pages\nSELECT page.link\nVIEW TABLE\n}}")
                .is_none()
        );
        assert!(analyze_query_block("{{query\nFROM pages\nSELECT page.link\nVIEW TABLE").is_none());
    }

    #[test]
    fn parses_valid_query_ast() {
        let ast = parse(
            "FROM pages\nWHERE page.properties.status IS \"open\"\nSELECT page.link \"Page\", page.name\nVIEW TABLE",
        );

        assert_eq!(ast.source, QuerySource::Pages);
        assert_eq!(ast.view, QueryView::Table);
        assert_eq!(ast.select.len(), 2);
        assert_eq!(ast.select[0].field, QueryFieldPath::Link);
        assert_eq!(ast.select[0].alias.as_deref(), Some("Page"));
        assert_eq!(ast.select[1].field, QueryFieldPath::Name);
        assert_eq!(ast.select[1].alias, None);
    }

    #[test]
    fn parses_view_list_query_ast() {
        let ast = parse("FROM pages\nSELECT page.link \"Page\", page.properties.status\nVIEW LIST");

        assert_eq!(ast.view, QueryView::List);
        assert_eq!(ast.select.len(), 2);
        assert_eq!(ast.select[0].alias.as_deref(), Some("Page"));
        assert_eq!(
            ast.select[1].field,
            QueryFieldPath::Property("status".to_string())
        );
    }

    #[test]
    fn parses_contains_order_by_and_limit_query_ast() {
        let ast = parse(
            "FROM pages\nWHERE page.properties.status CONTAINS \"op\"\nSELECT page.link\nORDER BY page.name DESC\nLIMIT 2\nVIEW TABLE",
        );

        let filter = ast.filter.expect("filter expected");
        assert!(matches!(
            filter,
            QueryExpression::Comparison(QueryComparison {
                field: QueryFieldPath::Property(ref key),
                operator: QueryOperator::Contains,
                ref value,
            }) if key == "status" && value == "op"
        ));
        assert_eq!(
            ast.order_by,
            Some(QueryOrderBy {
                field: QueryFieldPath::Name,
                direction: QueryOrderDirection::Desc,
            })
        );
        assert_eq!(ast.limit, Some(2));
    }

    #[test]
    fn parses_from_blocks_order_by_block_page() {
        let ast = parse("FROM blocks\nSELECT block.link\nORDER BY block.page ASC\nVIEW TABLE");

        assert_eq!(ast.source, QuerySource::Blocks);
        assert_eq!(
            ast.order_by,
            Some(QueryOrderBy {
                field: QueryFieldPath::BlockPage,
                direction: QueryOrderDirection::Asc,
            })
        );

        let ast = parse("FROM blocks\nSELECT block.link\nORDER BY block.page DESC\nVIEW TABLE");
        assert_eq!(
            ast.order_by,
            Some(QueryOrderBy {
                field: QueryFieldPath::BlockPage,
                direction: QueryOrderDirection::Desc,
            })
        );
    }

    #[test]
    fn rejects_cross_source_order_by_fields_as_analysis_errors() {
        let page_order_in_blocks =
            parse_query_body("FROM blocks\nSELECT block.link\nORDER BY page.name ASC\nVIEW TABLE")
                .expect_err("page ORDER BY in FROM blocks should fail");
        assert_eq!(page_order_in_blocks.kind, QueryBlockErrorKind::Analysis);
        assert!(
            page_order_in_blocks
                .message
                .contains("page.name is not valid in FROM blocks queries")
        );

        let block_order_in_pages =
            parse_query_body("FROM pages\nSELECT page.link\nORDER BY block.page DESC\nVIEW TABLE")
                .expect_err("block ORDER BY in FROM pages should fail");
        assert_eq!(block_order_in_pages.kind, QueryBlockErrorKind::Analysis);
        assert!(
            block_order_in_pages
                .message
                .contains("block.page is not valid in FROM pages queries")
        );
    }

    #[test]
    fn parses_from_blocks_and_block_scoped_fields() {
        let ast = parse(
            "FROM blocks\nWHERE block.tags HAS \"Link\" AND block.text CONTAINS \"https\"\nSELECT block.link \"Block\", block.page \"Page\", block.text, block.tags\nVIEW LIST",
        );

        assert_eq!(ast.source, QuerySource::Blocks);
        assert_eq!(ast.view, QueryView::List);
        assert_eq!(ast.select.len(), 4);
        assert_eq!(ast.select[0].field, QueryFieldPath::BlockLink);
        assert_eq!(ast.select[0].alias.as_deref(), Some("Block"));
        assert_eq!(ast.select[1].field, QueryFieldPath::BlockPage);
        assert_eq!(ast.select[1].alias.as_deref(), Some("Page"));
        assert_eq!(ast.select[2].field, QueryFieldPath::BlockText);
        assert_eq!(ast.select[3].field, QueryFieldPath::BlockTags);

        let filter = ast.filter.expect("filter expected");
        match filter {
            QueryExpression::And(lhs, rhs) => {
                assert!(matches!(
                    *lhs,
                    QueryExpression::Comparison(QueryComparison {
                        field: QueryFieldPath::BlockTags,
                        operator: QueryOperator::Has,
                        ..
                    })
                ));
                assert!(matches!(
                    *rhs,
                    QueryExpression::Comparison(QueryComparison {
                        field: QueryFieldPath::BlockText,
                        operator: QueryOperator::Contains,
                        ..
                    })
                ));
            }
            other => panic!("expected AND root expression, got {other:?}"),
        }
    }

    #[test]
    fn rejects_cross_source_fields_as_analysis_errors() {
        let page_field_in_blocks = parse_query_body(
            "FROM blocks\nWHERE page.name IS \"Alpha\"\nSELECT block.link\nVIEW TABLE",
        )
        .expect_err("page field in FROM blocks should fail");
        assert_eq!(page_field_in_blocks.kind, QueryBlockErrorKind::Analysis);
        assert!(
            page_field_in_blocks
                .message
                .contains("page.name is not valid in FROM blocks queries")
        );

        let block_field_in_pages = parse_query_body(
            "FROM pages\nWHERE block.tags HAS \"Link\"\nSELECT page.link\nVIEW TABLE",
        )
        .expect_err("block field in FROM pages should fail");
        assert_eq!(block_field_in_pages.kind, QueryBlockErrorKind::Analysis);
        assert!(
            block_field_in_pages
                .message
                .contains("block.tags is not valid in FROM pages queries")
        );

        let block_projection_in_pages =
            parse_query_body("FROM pages\nSELECT block.link\nVIEW TABLE")
                .expect_err("block projection in FROM pages should fail");
        assert_eq!(
            block_projection_in_pages.kind,
            QueryBlockErrorKind::Analysis
        );
        assert!(
            block_projection_in_pages
                .message
                .contains("block.link is not valid in FROM pages queries")
        );
    }

    #[test]
    fn rejects_invalid_block_field_operator_combinations() {
        for body in [
            "FROM blocks\nWHERE block.tags IS \"Link\"\nSELECT block.link\nVIEW TABLE",
            "FROM blocks\nWHERE block.tags CONTAINS \"Li\"\nSELECT block.link\nVIEW TABLE",
        ] {
            let err = parse_query_body(body).expect_err("block.tags supports HAS only");
            assert_eq!(err.kind, QueryBlockErrorKind::Analysis);
            assert!(err.message.contains("block.tags does not support"));
        }

        for body in [
            "FROM blocks\nWHERE block.text HAS \"Link\"\nSELECT block.link\nVIEW TABLE",
            "FROM blocks\nWHERE block.page HAS \"Alpha\"\nSELECT block.link\nVIEW TABLE",
        ] {
            let err = parse_query_body(body).expect_err("block scalar HAS should fail");
            assert_eq!(err.kind, QueryBlockErrorKind::Analysis);
            assert!(err.message.contains("does not support HAS"));
        }

        parse_query_body(
            "FROM blocks\nWHERE block.page IS \"Alpha\"\nSELECT block.link\nVIEW TABLE",
        )
        .expect("block.page should support scalar IS");
        parse_query_body(
            "FROM blocks\nWHERE block.text CONTAINS \"Alpha\"\nSELECT block.link\nVIEW TABLE",
        )
        .expect("block.text should support scalar CONTAINS");
    }

    #[test]
    fn parses_boolean_precedence_and_grouping() {
        let ast = parse(
            "FROM pages\nWHERE page.name IS \"A\" OR page.name IS \"B\" AND NOT (page.properties.tags HAS \"x\")\nSELECT page.link\nVIEW TABLE",
        );

        let filter = ast.filter.expect("filter expected");
        match filter {
            QueryExpression::Or(lhs, rhs) => {
                assert!(matches!(
                    *lhs,
                    QueryExpression::Comparison(QueryComparison {
                        field: QueryFieldPath::Name,
                        operator: QueryOperator::Is,
                        ..
                    })
                ));

                match *rhs {
                    QueryExpression::And(_, not_expr) => {
                        assert!(matches!(*not_expr, QueryExpression::Not(_)));
                    }
                    other => panic!("expected AND on right side, got {other:?}"),
                }
            }
            other => panic!("expected OR root expression, got {other:?}"),
        }
    }

    #[test]
    fn rejects_unsupported_field_paths_as_analysis_errors() {
        let err = parse_query_body(
            "FROM pages\nWHERE page.created_at IS \"today\"\nSELECT page.link\nVIEW TABLE",
        )
        .expect_err("unsupported field path should fail");

        assert_eq!(err.kind, QueryBlockErrorKind::Analysis);
        assert!(err.message.contains("unsupported query field path"));
    }

    #[test]
    fn rejects_invalid_operator_for_scalar_field() {
        let err = parse_query_body(
            "FROM pages\nWHERE page.name HAS \"alpha\"\nSELECT page.link\nVIEW TABLE",
        )
        .expect_err("scalar HAS should fail");

        assert_eq!(err.kind, QueryBlockErrorKind::Analysis);
        assert!(err.message.contains("page.name does not support HAS"));
    }

    #[test]
    fn rejects_invalid_operator_for_tags_field() {
        let err = parse_query_body(
            "FROM pages\nWHERE page.properties.tags IS \"linux\"\nSELECT page.link\nVIEW TABLE",
        )
        .expect_err("tags IS should fail");

        assert_eq!(err.kind, QueryBlockErrorKind::Analysis);
        assert!(
            err.message
                .contains("page.properties.tags does not support IS")
        );
    }

    #[test]
    fn rejects_contains_for_tags_field() {
        let err = parse_query_body(
            "FROM pages\nWHERE page.properties.tags CONTAINS \"lin\"\nSELECT page.link\nVIEW TABLE",
        )
        .expect_err("tags CONTAINS should fail");

        assert_eq!(err.kind, QueryBlockErrorKind::Analysis);
        assert!(
            err.message
                .contains("page.properties.tags does not support CONTAINS")
        );
    }

    #[test]
    fn rejects_unknown_operator_as_analysis_error() {
        let err = parse_query_body(
            "FROM pages\nWHERE page.name STARTS_WITH \"Al\"\nSELECT page.link\nVIEW TABLE",
        )
        .expect_err("unknown operator should fail");

        assert_eq!(err.kind, QueryBlockErrorKind::Analysis);
        assert!(err.message.contains("unsupported query operator"));
    }

    #[test]
    fn rejects_malformed_order_by_clauses() {
        let missing_direction =
            parse_query_body("FROM pages\nSELECT page.link\nORDER BY page.name\nVIEW TABLE")
                .expect_err("ORDER BY without direction should fail");
        assert_eq!(missing_direction.kind, QueryBlockErrorKind::Analysis);
        assert!(missing_direction.message.contains("direction"));

        let unsupported_field = parse_query_body(
            "FROM pages\nSELECT page.link\nORDER BY page.properties.status ASC\nVIEW TABLE",
        )
        .expect_err("ORDER BY unsupported field should fail");
        assert_eq!(unsupported_field.kind, QueryBlockErrorKind::Analysis);
        assert!(
            unsupported_field
                .message
                .contains("unsupported ORDER BY field")
        );

        let unsupported_direction = parse_query_body(
            "FROM pages\nSELECT page.link\nORDER BY page.name SIDEWAYS\nVIEW TABLE",
        )
        .expect_err("ORDER BY unsupported direction should fail");
        assert_eq!(unsupported_direction.kind, QueryBlockErrorKind::Analysis);
        assert!(
            unsupported_direction
                .message
                .contains("unsupported ORDER BY direction")
        );
    }

    #[test]
    fn rejects_invalid_limits() {
        for body in [
            "FROM pages\nSELECT page.link\nLIMIT -1\nVIEW TABLE",
            "FROM pages\nSELECT page.link\nLIMIT many\nVIEW TABLE",
            "FROM pages\nSELECT page.link\nLIMIT\nVIEW TABLE",
        ] {
            let err = parse_query_body(body).expect_err("invalid LIMIT should fail");
            assert_eq!(err.kind, QueryBlockErrorKind::Analysis);
            assert!(
                err.message
                    .contains("LIMIT requires a non-negative integer")
            );
        }
    }

    #[test]
    fn reports_analysis_errors_for_missing_view_clause() {
        let err = parse_query_body("FROM pages\nSELECT page.link")
            .expect_err("missing view clause should fail");

        assert_eq!(err.kind, QueryBlockErrorKind::Analysis);
        assert!(err.message.contains("requires VIEW clause"));
    }

    #[test]
    fn reports_analysis_errors_for_missing_view_kind() {
        let err = parse_query_body("FROM pages\nSELECT page.link\nVIEW")
            .expect_err("missing view kind should fail");

        assert_eq!(err.kind, QueryBlockErrorKind::Analysis);
        assert!(err.message.contains("expected query view kind"));
    }

    #[test]
    fn reports_analysis_errors_for_unknown_view_kind() {
        let err = parse_query_body("FROM pages\nSELECT page.link\nVIEW CARDS")
            .expect_err("unknown view kind should fail");

        assert_eq!(err.kind, QueryBlockErrorKind::Analysis);
        assert!(err.message.contains("unsupported query view 'CARDS'"));
    }

    #[test]
    fn executes_property_filter_and_projection_aliases() {
        let document = document_with_pages();
        let ast = parse(
            "FROM pages\nWHERE page.properties.status IS \"open\"\nSELECT page.link \"Page\", page.properties.url \"Website\"\nVIEW TABLE",
        );

        let result = execute_query(&document, &ast);

        assert_eq!(result.columns.len(), 2);
        assert_eq!(result.columns[0].header, "Page");
        assert_eq!(result.columns[1].header, "Website");
        assert_eq!(result.rows.len(), 2);
        assert_eq!(result.rows[0].source_page_key, PageKey::from_name("Beta"));
        assert_eq!(result.rows[1].source_page_key, PageKey::from_name("Zulu"));
        assert!(matches!(
            result.rows[0].cells[0].value,
            QueryResultValue::PageLink { .. }
        ));
        assert_eq!(result.rows[0].cells[1].value.display_text(), "");
        assert_eq!(
            result.rows[1].cells[1].value.display_text(),
            "https://zulu.example"
        );
    }

    #[test]
    fn formats_view_list_as_compact_projection_rows() {
        let document = document_with_pages();
        let ast = parse(
            "FROM pages\nWHERE page.properties.status IS \"open\"\nSELECT page.link \"Page\", page.properties.url \"Website\"\nVIEW LIST",
        );
        let result = execute_query(&document, &ast);

        assert_eq!(
            format_query_result(&result, ast.view, "No results"),
            "Page: [[Beta]] · Website: \nPage: [[Zulu]] · Website: https://zulu.example"
        );
        assert_eq!(query_result_list_row_line_starts(&result), vec![0, 28]);
    }

    #[test]
    fn formats_single_value_view_list_rows_without_prefix() {
        let document = document_with_pages();
        let ast = parse(
            "FROM pages\nWHERE page.properties.tags HAS \"linux\"\nSELECT page.name\nORDER BY page.name ASC\nVIEW LIST",
        );
        let result = execute_query(&document, &ast);

        assert_eq!(
            format_query_result(&result, ast.view, "No results"),
            "Beta\nZulu"
        );
        assert_eq!(query_result_list_row_line_starts(&result), vec![0, 5]);
    }

    #[test]
    fn executes_tag_filter_with_case_insensitive_membership() {
        let document = document_with_pages();
        let ast = parse(
            "FROM pages\nWHERE page.properties.tags HAS \"linux\"\nSELECT page.name, page.properties.tags \"Tags\"\nVIEW TABLE",
        );

        let result = execute_query(&document, &ast);

        assert_eq!(result.rows.len(), 2);
        assert_eq!(result.rows[0].cells[0].value.display_text(), "Beta");
        assert_eq!(
            result.rows[0].cells[1].value.display_text(),
            "Linux, Server"
        );
        assert_eq!(result.rows[1].cells[0].value.display_text(), "Zulu");
        assert_eq!(result.rows[1].cells[1].value.display_text(), "Tool, Linux");
    }

    #[test]
    fn executes_contains_filter_for_scalar_fields_case_insensitively() {
        let document = document_with_pages();

        let name_ast =
            parse("FROM pages\nWHERE page.name CONTAINS \"ALP\"\nSELECT page.name\nVIEW TABLE");
        let name_result = execute_query(&document, &name_ast);
        assert_eq!(name_result.rows.len(), 1);
        assert_eq!(name_result.rows[0].cells[0].value.display_text(), "Alpha");

        let property_ast = parse(
            "FROM pages\nWHERE page.properties.url CONTAINS \"ZULU.EXAMPLE\"\nSELECT page.name\nVIEW TABLE",
        );
        let property_result = execute_query(&document, &property_ast);
        assert_eq!(property_result.rows.len(), 1);
        assert_eq!(
            property_result.rows[0].cells[0].value.display_text(),
            "Zulu"
        );
    }

    #[test]
    fn executes_order_by_page_name_and_limit_after_filtering() {
        let document = document_with_pages();
        let ast = parse(
            "FROM pages\nWHERE page.properties.status CONTAINS \"o\"\nSELECT page.name\nORDER BY page.name DESC\nLIMIT 1\nVIEW TABLE",
        );

        let result = execute_query(&document, &ast);
        let names: Vec<_> = result
            .rows
            .iter()
            .map(|row| row.cells[0].value.display_text().to_string())
            .collect();

        assert_eq!(names, vec!["Zulu"]);
    }

    #[test]
    fn executes_limit_zero_as_empty_results() {
        let document = document_with_pages();
        let ast = parse("FROM pages\nSELECT page.name\nLIMIT 0\nVIEW TABLE");

        let result = execute_query(&document, &ast);

        assert!(result.rows.is_empty());
    }

    #[test]
    fn executes_block_tag_queries_over_normal_and_journal_blocks() {
        let document = document_with_block_sources();
        let ast = parse(
            "FROM blocks\nWHERE block.tags HAS \"Link\"\nSELECT block.text, block.page, block.tags\nVIEW TABLE",
        );

        let result = execute_query(&document, &ast);
        let texts = result_texts(&result);

        assert_eq!(
            texts,
            vec![
                "Journal entry #LiNk",
                "Alpha normal #Link",
                "Beta parent #link",
                "Beta child #LINK",
                "Beta child-only #Link",
            ]
        );
        assert_eq!(
            result.rows[0].source_page_key,
            PageKey::from_name("2026_07_17")
        );
        assert!(result.rows[0].source_page_key.is_journal());
        assert!(result.rows.iter().all(|row| row.source_block_id.is_some()));
        assert_eq!(result.rows[0].cells[1].value.display_text(), "2026_07_17");
        assert_eq!(result.rows[0].cells[2].value.display_text(), "LiNk");
    }

    #[test]
    fn from_blocks_excludes_template_subtrees_but_keeps_outer_blocks() {
        let mut document = Document::new();
        document.get_or_create_page("Notes".to_string());
        let page = PageKey::from_name("Notes");
        let template = document.create_block_with_text("template:: Examples");
        let template_child = document.create_block_with_text("TODO hidden #Meeting");
        let nested_template = document.create_block_with_text("template:: Nested");
        let nested_child = document.create_block_with_text("TODO also hidden #Meeting");
        let visible = document.create_block_with_text("TODO visible #Meeting");
        assert!(document.add_root_block_to_page(&page, template));
        assert!(document.set_parent(&template_child, Some(template)));
        assert!(document.set_parent(&nested_template, Some(template)));
        assert!(document.set_parent(&nested_child, Some(nested_template)));
        assert!(document.add_root_block_to_page(&page, visible));

        let ast =
            parse("FROM blocks\nWHERE block.tags HAS \"Meeting\"\nSELECT block.text\nVIEW TABLE");
        let result = execute_query(&document, &ast);
        assert_eq!(result.rows.len(), 1);
        assert_eq!(result.rows[0].source_block_id, Some(visible));
    }

    #[test]
    fn configured_scheme_controls_block_tag_filter_and_projection() {
        let mut document = Document::new();
        document.get_or_create_page("Notes".to_string());
        let page = PageKey::from_name("Notes");
        let linked_label = document.create_block_with_text("[Meeting #weekly](onenote:x)");
        let standalone =
            document.create_block_with_text("#Weekly and [Meeting #weekly](onenote:x)");
        assert!(document.add_root_block_to_page(&page, linked_label));
        assert!(document.add_root_block_to_page(&page, standalone));

        let schemes = LinksConfig {
            schemes: [("onenote".to_string(), "📓".to_string())].into(),
        }
        .resolve_schemes()
        .table;
        let ast =
            parse("FROM blocks\nWHERE block.tags HAS \"weekly\"\nSELECT block.tags\nVIEW TABLE");
        let configured = execute_query_with_schemes(&document, &ast, &schemes);
        assert_eq!(configured.rows.len(), 1);
        assert_eq!(configured.rows[0].source_block_id, Some(standalone));
        assert_eq!(configured.rows[0].cells[0].value.display_text(), "Weekly");

        let default = execute_query(&document, &ast);
        assert_eq!(default.rows.len(), 2);

        let revision = document.get_block(&standalone).unwrap().revision;
        let cached_configured =
            execute_query_for_block_with_schemes(&document, standalone, revision, &ast, &schemes);
        let cached_default = execute_query_for_block(&document, standalone, revision, &ast);
        assert_eq!(cached_configured.rows.len(), 1);
        assert_eq!(cached_default.rows.len(), 2);
    }

    #[test]
    fn block_tag_queries_exclude_default_page_properties_and_ancestor_tags() {
        let document = document_with_block_sources();
        let ast =
            parse("FROM blocks\nWHERE block.tags HAS \"link\"\nSELECT block.text\nVIEW TABLE");

        let result = execute_query(&document, &ast);
        let texts = result_texts(&result);

        assert!(!texts.iter().any(|text| text.contains("Default page")));
        assert!(!texts.iter().any(|text| text == "tags:: Link"));
        assert!(
            !texts
                .iter()
                .any(|text| text == "Beta parent without own tag")
        );
        assert!(texts.iter().any(|text| text == "Beta child-only #Link"));
    }

    #[test]
    fn block_query_parent_and_child_matches_are_separate_results() {
        let document = document_with_block_sources();
        let ast = parse(
            "FROM blocks\nWHERE block.page IS \"Beta\" AND block.tags HAS \"LINK\"\nSELECT block.text\nVIEW TABLE",
        );

        let result = execute_query(&document, &ast);
        let texts = result_texts(&result);

        assert!(texts.iter().any(|text| text == "Beta parent #link"));
        assert!(texts.iter().any(|text| text == "Beta child #LINK"));
        assert_eq!(
            texts
                .iter()
                .filter(|text| text.starts_with("Beta parent #link")
                    || text.starts_with("Beta child #LINK"))
                .count(),
            2
        );
    }

    #[test]
    fn block_query_order_by_page_desc_and_limit_apply_after_filtering() {
        let document = document_with_block_sources();
        let ast = parse(
            "FROM blocks\nWHERE block.tags HAS \"Link\"\nSELECT block.text\nORDER BY block.page DESC\nLIMIT 2\nVIEW TABLE",
        );

        let result = execute_query(&document, &ast);

        assert_eq!(
            result_texts(&result),
            vec!["Beta parent #link", "Beta child #LINK"]
        );
    }

    #[test]
    fn block_query_scalar_text_filters_use_each_blocks_own_text() {
        let document = document_with_block_sources();
        let ast = parse(
            "FROM blocks\nWHERE block.text CONTAINS \"child-only\"\nSELECT block.text\nVIEW TABLE",
        );

        let result = execute_query(&document, &ast);

        assert_eq!(result_texts(&result), vec!["Beta child-only #Link"]);
    }

    #[test]
    fn formats_block_query_view_list_as_compact_source_backed_rows() {
        let mut document = Document::new();
        document.get_or_create_page("Links".to_string());
        let links = PageKey::from_name("Links");
        let alpha = document.create_block_with_text("Alpha #Tool #Link");
        let beta = document.create_block_with_text("Beta #Link");
        assert!(document.add_root_block_to_page(&links, alpha));
        assert!(document.add_root_block_to_page(&links, beta));

        let ast = parse(
            "FROM blocks\nWHERE block.tags HAS \"link\"\nSELECT block.link \"Block\", block.page \"Page\", block.tags \"Tags\"\nVIEW LIST",
        );
        let result = execute_query(&document, &ast);

        assert_eq!(result.rows.len(), 2);
        assert!(matches!(
            result.rows[0].cells[0].value,
            QueryResultValue::BlockLink {
                target_page: ref page,
                target_block,
                ..
            } if page == &links && target_block == alpha
        ));
        assert_eq!(
            format_query_result(&result, ast.view, "No results"),
            "Block: Alpha #Tool #Link · Page: Links · Tags: Link, Tool\nBlock: Beta #Link · Page: Links · Tags: Link"
        );
        assert_eq!(query_result_list_row_line_starts(&result), vec![0, 60]);
    }

    #[test]
    fn formats_block_query_view_table_with_same_source_rows_as_list_projection() {
        let mut document = Document::new();
        document.get_or_create_page("Links".to_string());
        let links = PageKey::from_name("Links");
        let alpha = document.create_block_with_text("Alpha #Tool #Link");
        let beta = document.create_block_with_text("Beta #Link");
        assert!(document.add_root_block_to_page(&links, alpha));
        assert!(document.add_root_block_to_page(&links, beta));

        let list_ast = parse(
            "FROM blocks\nWHERE block.tags HAS \"link\"\nSELECT block.link \"Block\", block.text \"Text\", block.page \"Page\", block.tags \"Tags\"\nVIEW LIST",
        );
        let table_ast = parse(
            "FROM blocks\nWHERE block.tags HAS \"link\"\nSELECT block.link \"Block\", block.text \"Text\", block.page \"Page\", block.tags \"Tags\"\nVIEW TABLE",
        );
        let list_result = execute_query(&document, &list_ast);
        let table_result = execute_query(&document, &table_ast);

        let list_sources: Vec<_> = list_result
            .rows
            .iter()
            .map(|row| (row.source_page_key.clone(), row.source_block_id))
            .collect();
        let table_sources: Vec<_> = table_result
            .rows
            .iter()
            .map(|row| (row.source_page_key.clone(), row.source_block_id))
            .collect();

        assert_eq!(table_sources, list_sources);
        assert_eq!(
            format_query_result(&table_result, table_ast.view, "No results"),
            "| Block | Text | Page | Tags |\n| --- | --- | --- | --- |\n| Alpha #Tool #Link | Alpha #Tool #Link | Links | Link, Tool |\n| Beta #Link | Beta #Link | Links | Link |"
        );
    }

    #[test]
    fn executes_empty_results_without_error() {
        let document = document_with_pages();
        let ast = parse(
            "FROM pages\nWHERE page.properties.status IS \"closed\"\nSELECT page.link\nVIEW TABLE",
        );

        let result = execute_query(&document, &ast);

        assert_eq!(result.columns.len(), 1);
        assert!(result.rows.is_empty());
    }

    #[test]
    fn executes_results_in_deterministic_page_order() {
        let document = document_with_pages();
        let ast = parse("FROM pages\nSELECT page.name\nVIEW TABLE");

        let result = execute_query(&document, &ast);
        let names: Vec<_> = result
            .rows
            .iter()
            .map(|row| row.cells[0].value.display_text().to_string())
            .collect();

        assert_eq!(names, vec!["Alpha", "Beta", "Zulu"]);
    }

    #[test]
    fn recomputes_results_after_relevant_page_data_changes() {
        let mut document = document_with_pages();
        let ast = parse(
            "FROM pages\nWHERE page.properties.status IS \"open\"\nSELECT page.name\nVIEW TABLE",
        );

        let initial = execute_query(&document, &ast);
        assert_eq!(initial.rows.len(), 2);

        let beta = PageKey::from_name("Beta");
        document.add_property_block(&beta, "status:: archived");

        let recomputed = execute_query(&document, &ast);
        let names: Vec<_> = recomputed
            .rows
            .iter()
            .map(|row| row.cells[0].value.display_text().to_string())
            .collect();

        assert_eq!(names, vec!["Zulu"]);
    }

    #[test]
    fn recomputes_results_after_tag_property_and_page_name_changes() {
        let mut document = document_with_pages();
        let ast = parse(
            "FROM pages\nWHERE page.properties.tags HAS \"Linux\"\nSELECT page.name\nORDER BY page.name ASC\nVIEW TABLE",
        );

        let initial = execute_query(&document, &ast);
        let initial_names: Vec<_> = initial
            .rows
            .iter()
            .map(|row| row.cells[0].value.display_text().to_string())
            .collect();
        assert_eq!(initial_names, vec!["Beta", "Zulu"]);

        let alpha = PageKey::from_name("Alpha");
        let alpha_tags = document
            .get_property_blocks(&alpha)
            .into_iter()
            .find(|(_, key, _)| key == "tags")
            .map(|(block_id, _, _)| block_id)
            .expect("Alpha tags property should exist");
        let block = document
            .get_block_mut(&alpha_tags)
            .expect("tags block should exist");
        let old_len = block.text_len_bytes();
        block.delete_text(0, old_len);
        block.insert_text(0, "tags:: Notes, Linux");

        let beta = PageKey::from_name("Beta");
        let renamed_beta = document
            .rename_page(&beta, "Omega".to_string())
            .expect("rename should succeed");
        assert_eq!(renamed_beta, PageKey::from_name("Omega"));

        let recomputed = execute_query(&document, &ast);
        let recomputed_names: Vec<_> = recomputed
            .rows
            .iter()
            .map(|row| row.cells[0].value.display_text().to_string())
            .collect();

        assert_eq!(recomputed_names, vec!["Alpha", "Omega", "Zulu"]);
    }

    #[test]
    fn changing_query_text_reanalyzes_without_normalizing_stored_container() {
        let mut query_text = "{{query\nFROM pages\nWHERE page.properties.status IS \"open\"\nSELECT page.link\nVIEW TABLE\n}}".to_string();
        let valid = analyze_query_block(&query_text)
            .expect("query block should be recognized")
            .analysis;
        assert!(valid.is_ok());

        query_text = query_text.replace("status IS", "tags CONTAINS");
        let reparsed =
            analyze_query_block(&query_text).expect("query block should stay recognized");
        let err = reparsed
            .analysis
            .expect_err("edited unsupported operator should become block-local query error");

        assert_eq!(err.kind, QueryBlockErrorKind::Analysis);
        assert!(
            err.message
                .contains("page.properties.tags does not support CONTAINS")
        );
        assert_eq!(
            query_text,
            "{{query\nFROM pages\nWHERE page.properties.tags CONTAINS \"open\"\nSELECT page.link\nVIEW TABLE\n}}"
        );
    }

    #[test]
    fn unsupported_sources_and_features_fail_as_query_errors() {
        let unsupported_source = parse_query_body("FROM tasks\nSELECT page.link\nVIEW TABLE")
            .expect_err("unsupported source should fail explicitly");
        assert_eq!(unsupported_source.kind, QueryBlockErrorKind::Analysis);
        assert!(
            unsupported_source
                .message
                .contains("unsupported query source 'tasks'")
        );

        let unsupported_operator = parse_query_body(
            "FROM pages\nWHERE page.name MATCHES \"alpha\"\nSELECT page.link\nVIEW TABLE",
        )
        .expect_err("unsupported operator should fail explicitly");
        assert_eq!(unsupported_operator.kind, QueryBlockErrorKind::Analysis);
        assert!(
            unsupported_operator
                .message
                .contains("unsupported query operator 'MATCHES'")
        );
    }

    #[test]
    fn empty_result_formatting_is_stable_for_table_and_list_views() {
        let empty = QueryResultTable {
            columns: vec![QueryResultColumn {
                field: QueryFieldPath::Link,
                header: "Page".to_string(),
            }],
            rows: Vec::new(),
        };

        assert_eq!(
            format_query_result(&empty, QueryView::Table, "No results"),
            "| Page |\n| --- |\n| No results |"
        );
        assert_eq!(
            format_query_result(&empty, QueryView::List, "No results"),
            "No results"
        );
        assert!(query_result_list_row_line_starts(&empty).is_empty());
    }

    #[test]
    fn large_result_sets_respect_limit_and_format_without_raw_query_text() {
        let mut document = Document::new();
        for index in 0..250 {
            let name = format!("Generated {index:03}");
            document.get_or_create_page(name.clone());
            let key = PageKey::from_name(&name);
            document.add_property_block(&key, "status:: open");
        }
        let ast = parse(
            "FROM pages\nWHERE page.properties.status IS \"open\"\nSELECT page.name\nORDER BY page.name ASC\nLIMIT 75\nVIEW LIST",
        );

        let result = execute_query(&document, &ast);
        let formatted = format_query_result(&result, ast.view, "No results");

        assert_eq!(result.rows.len(), 75);
        assert_eq!(formatted.lines().count(), 75);
        assert!(formatted.starts_with("Generated 000"));
        assert!(formatted.contains("Generated 074"));
        assert!(!formatted.contains("- Generated"));
        assert!(!formatted.contains("{{query"));
    }
}
