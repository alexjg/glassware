use std::collections::HashMap;
use std::path::Path;
use std::str::FromStr;
use std::sync::LazyLock;

use proc_macro2::Span;
use regex::Regex;
use syn::spanned::Spanned;

use crate::annotation::{Annotation, IdAttribute, NodeType, SourceLocation, SourceSpan, SpannedValue};
use crate::config::Config;
use crate::parser::ParserError;

// Shared regex patterns for glassware annotations
static SINGLE_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"//\s*glassware\[([^\]]+)\]").expect("Invalid regex pattern"));
static BEGIN_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"//\s*glassware-begin\[([^\]]+)\]").expect("Invalid regex pattern"));
static END_PATTERN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"//\s*glassware-end\[([^\]]+)\]").expect("Invalid regex pattern"));
static DOC_COMMENT_PATTERN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"///\s*glassware\[|//!\s*glassware\[|///\s*glassware-begin\[|//!\s*glassware-begin\[")
        .expect("Invalid regex pattern")
});

/// Iterator that yields lines with their line numbers and byte offsets.
struct LinesWithOffsets<'a> {
    lines: std::str::Lines<'a>,
    start_line: usize,
    base_offset: usize,
    current_offset: usize,
    line_idx: usize,
}

impl<'a> LinesWithOffsets<'a> {
    fn new(text: &'a str, start_line: usize, base_offset: usize) -> Self {
        Self {
            lines: text.lines(),
            start_line,
            base_offset,
            current_offset: 0,
            line_idx: 0,
        }
    }
}

impl<'a> Iterator for LinesWithOffsets<'a> {
    /// Returns (line_num (1-indexed), line content, line byte offset)
    type Item = (usize, &'a str, usize);

    fn next(&mut self) -> Option<Self::Item> {
        let line = self.lines.next()?;
        let line_num = self.start_line + self.line_idx + 1;
        let line_byte_offset = self.base_offset + self.current_offset;

        self.current_offset += line.len() + 1; // +1 for newline
        self.line_idx += 1;

        Some((line_num, line, line_byte_offset))
    }
}

/// Extract attribute string and its byte offset from a regex capture.
fn extract_attrs_with_offset<'a>(
    captures: &regex::Captures<'a>,
    line_byte_offset: usize,
) -> (&'a str, usize) {
    let attrs_match = captures.get(1).unwrap();
    let attrs_str = attrs_match.as_str();
    let attrs_byte_offset = line_byte_offset + attrs_match.start();
    (attrs_str, attrs_byte_offset)
}

/// Parse a Rust file for glassware annotations.
///
/// Parses the Rust file to an AST using syn and extracts glassware comments
/// from the gaps between items using span byte ranges.
pub fn parse_rust_file(path: &Path, config: &Config) -> Result<Vec<Annotation>, ParserError> {
    let source = std::fs::read_to_string(path)?;

    let file = syn::parse_file(&source).map_err(|e| ParserError::ParseError {
        file: path.display().to_string(),
        message: format!("Rust parsing failed: {}", e),
    })?;

    let mut annotations = Vec::new();
    let mut open_regions: HashMap<IdAttribute, Region> = HashMap::new();

    // Process top-level items
    process_items(
        &source,
        path,
        &file.items,
        0,
        source.len(),
        &mut annotations,
        &mut open_regions,
        config,
    )?;

    // Check for unmatched glassware-begin
    if let Some((id_attr, region)) = open_regions.into_iter().next() {
        return Err(ParserError::ParseError {
            file: path.display().to_string(),
            message: format!(
                "Unmatched glassware-begin for id '{}' at line {}",
                id_attr.to_source_string(), region.start_line
            ),
        });
    }

    Ok(annotations)
}

/// Represents a region being tracked for glassware-begin/end matching.
#[derive(Debug)]
struct Region {
    id: SpannedValue<IdAttribute>,
    node_type: NodeType,
    attributes: HashMap<String, Vec<SpannedValue<String>>>,
    start_line: usize,
    start_column: usize,
}

/// Process a list of items, extracting annotations from gaps between them.
/// `end_bound` limits how far we scan for trailing content (use source.len() for top-level).
fn process_items(
    source: &str,
    path: &Path,
    items: &[syn::Item],
    mut cursor: usize,
    end_bound: usize,
    annotations: &mut Vec<Annotation>,
    open_regions: &mut HashMap<IdAttribute, Region>,
    config: &Config,
) -> Result<(), ParserError> {
    for item in items {
        let item_span = item.span();
        let item_start = item_span.byte_range().start;
        let item_end = item_span.byte_range().end;

        // Extract the gap before this item
        if cursor < item_start {
            let gap = &source[cursor..item_start];
            let gap_start_line = byte_offset_to_line(source, cursor);
            process_gap(
                gap,
                gap_start_line,
                cursor, // byte offset where gap starts
                path,
                item_span,
                annotations,
                open_regions,
                config,
            )?;
        }

        // Check for annotations between doc comments and the item definition
        // (e.g., /// doc comment \n // glassware[...] \n pub fn foo())
        process_doc_comment_gap(source, path, item, annotations, open_regions, config)?;

        // Recursively process nested items
        process_nested_items(source, path, item, annotations, open_regions, config)?;

        cursor = item_end;
    }

    // Process any remaining gap after the last item (for trailing glassware-end markers).
    // IMPORTANT: Use end_bound, not source.len() - for nested containers (mod, impl, etc.)
    // we must not scan past the container's closing brace into unrelated code.
    if cursor < end_bound {
        let gap = &source[cursor..end_bound];
        let gap_start_line = byte_offset_to_line(source, cursor);
        // For trailing gap, we don't have a following item, so we can only process end markers
        process_trailing_gap(gap, gap_start_line, cursor, path, annotations, open_regions, config)?;
    }

    Ok(())
}

/// Process the gap between doc comments/attributes and the item definition.
/// This handles annotations placed after doc comments but before the item:
/// ```rust
/// /// Doc comment
/// // glassware[type="implementation", id="foo"]
/// pub fn foo() {}
/// ```
fn process_doc_comment_gap(
    source: &str,
    path: &Path,
    item: &syn::Item,
    annotations: &mut Vec<Annotation>,
    open_regions: &mut HashMap<IdAttribute, Region>,
    config: &Config,
) -> Result<(), ParserError> {
    let item_span = item.span();
    let item_start = item_span.byte_range().start;

    // Get the start of the item's "body" (after doc comments/attributes)
    let body_start = get_item_body_start(item);

    // If body starts at the same place as the item, there's no doc comment gap
    if body_start <= item_start {
        return Ok(());
    }

    // Scan the gap between item start and body start
    let gap = &source[item_start..body_start];
    let gap_start_line = byte_offset_to_line(source, item_start);

    // We only look for single-line annotations here (not begin/end regions)
    for (line_num, line, line_byte_offset) in LinesWithOffsets::new(gap, gap_start_line, item_start) {
        // Skip doc comments themselves
        if line.trim_start().starts_with("///") || line.trim_start().starts_with("//!") {
            continue;
        }

        // Check for single-line annotation
        if let Some(captures) = SINGLE_PATTERN.captures(line) {
            let (attrs_str, attrs_byte_offset) = extract_attrs_with_offset(&captures, line_byte_offset);
            let (node_type, id, attributes) =
                parse_quoted_attributes(path, line_num, attrs_str, attrs_byte_offset)?;

            let location = span_to_location(item_span, path);

            annotations.push(Annotation::from_parsed(id, node_type, location, attributes, config)?);
        }
    }

    Ok(())
}

/// Get the byte offset where an item's "body" starts (after doc comments/attributes).
fn get_item_body_start(item: &syn::Item) -> usize {
    match item {
        syn::Item::Fn(f) => {
            // Use visibility span if present, otherwise signature span
            if matches!(f.vis, syn::Visibility::Public(_) | syn::Visibility::Restricted(_)) {
                f.vis.span().byte_range().start
            } else {
                f.sig.span().byte_range().start
            }
        }
        syn::Item::Struct(s) => {
            if matches!(s.vis, syn::Visibility::Public(_) | syn::Visibility::Restricted(_)) {
                s.vis.span().byte_range().start
            } else {
                s.struct_token.span.byte_range().start
            }
        }
        syn::Item::Enum(e) => {
            if matches!(e.vis, syn::Visibility::Public(_) | syn::Visibility::Restricted(_)) {
                e.vis.span().byte_range().start
            } else {
                e.enum_token.span.byte_range().start
            }
        }
        syn::Item::Impl(i) => i.impl_token.span.byte_range().start,
        syn::Item::Trait(t) => {
            if matches!(t.vis, syn::Visibility::Public(_) | syn::Visibility::Restricted(_)) {
                t.vis.span().byte_range().start
            } else {
                t.trait_token.span.byte_range().start
            }
        }
        syn::Item::Mod(m) => {
            if matches!(m.vis, syn::Visibility::Public(_) | syn::Visibility::Restricted(_)) {
                m.vis.span().byte_range().start
            } else {
                m.mod_token.span.byte_range().start
            }
        }
        syn::Item::Const(c) => {
            if matches!(c.vis, syn::Visibility::Public(_) | syn::Visibility::Restricted(_)) {
                c.vis.span().byte_range().start
            } else {
                c.const_token.span.byte_range().start
            }
        }
        syn::Item::Static(s) => {
            if matches!(s.vis, syn::Visibility::Public(_) | syn::Visibility::Restricted(_)) {
                s.vis.span().byte_range().start
            } else {
                s.static_token.span.byte_range().start
            }
        }
        syn::Item::Type(t) => {
            if matches!(t.vis, syn::Visibility::Public(_) | syn::Visibility::Restricted(_)) {
                t.vis.span().byte_range().start
            } else {
                t.type_token.span.byte_range().start
            }
        }
        syn::Item::Use(u) => {
            if matches!(u.vis, syn::Visibility::Public(_) | syn::Visibility::Restricted(_)) {
                u.vis.span().byte_range().start
            } else {
                u.use_token.span.byte_range().start
            }
        }
        // For other items, return 0 to skip (no gap processing)
        _ => 0,
    }
}

/// Process nested items within container items (impl, trait, mod, extern).
fn process_nested_items(
    source: &str,
    path: &Path,
    item: &syn::Item,
    annotations: &mut Vec<Annotation>,
    open_regions: &mut HashMap<IdAttribute, Region>,
    config: &Config,
) -> Result<(), ParserError> {
    match item {
        syn::Item::Fn(item_fn) => {
            // Scan inside function body for glassware-begin/end regions
            process_function_body(source, path, &item_fn.block, annotations, open_regions, config)?;
        }
        syn::Item::Impl(item_impl) => {
            process_impl_items(source, path, item_impl, annotations, open_regions, config)?;
        }
        syn::Item::Trait(item_trait) => {
            process_trait_items(source, path, item_trait, annotations, open_regions, config)?;
        }
        syn::Item::Mod(item_mod) => {
            if let Some((_, items)) = &item_mod.content {
                // Inline module - find the opening brace position
                let mod_span = item_mod.span();
                let brace_start = find_brace_content_start(source, mod_span.byte_range().start);
                let mod_end = mod_span.byte_range().end;
                process_items(source, path, items, brace_start, mod_end, annotations, open_regions, config)?;
            }
        }
        syn::Item::ForeignMod(item_foreign) => {
            process_foreign_items(source, path, item_foreign, annotations, open_regions, config)?;
        }
        _ => {}
    }
    Ok(())
}

/// Process a function body for glassware-begin/end region markers.
fn process_function_body(
    source: &str,
    path: &Path,
    block: &syn::Block,
    annotations: &mut Vec<Annotation>,
    open_regions: &mut HashMap<IdAttribute, Region>,
    config: &Config,
) -> Result<(), ParserError> {
    let block_span = block.brace_token.span.join();
    let body_start = block_span.byte_range().start + 1; // Skip opening brace
    let body_end = block_span.byte_range().end - 1; // Skip closing brace

    if body_start >= body_end {
        return Ok(());
    }

    // Collect spans of all string literals in the block to skip them
    let string_spans = collect_string_literal_spans(block);

    let body = &source[body_start..body_end];
    let body_start_line = byte_offset_to_line(source, body_start);

    // Scan for glassware-begin/end markers
    for (line_num, line, line_byte_offset) in LinesWithOffsets::new(body, body_start_line, body_start) {
        // Skip if this line's byte offset is inside a string literal
        if is_inside_string_literal(line_byte_offset, &string_spans) {
            continue;
        }
        // Check for glassware-begin
        if let Some(captures) = BEGIN_PATTERN.captures(line) {
            let (attrs_str, attrs_byte_offset) = extract_attrs_with_offset(&captures, line_byte_offset);
            let (node_type, id, attributes) =
                parse_quoted_attributes(path, line_num, attrs_str, attrs_byte_offset)?;

            if open_regions.contains_key(&id.value) {
                return Err(ParserError::ParseError {
                    file: path.display().to_string(),
                    message: format!(
                        "Duplicate glassware-begin with id '{}' at line {}",
                        id.value.to_source_string(), line_num
                    ),
                });
            }

            let start_column = line.find("//").unwrap_or(0);

            let id_key = id.value.clone();
            open_regions.insert(
                id_key,
                Region {
                    id,
                    node_type,
                    attributes,
                    start_line: line_num,
                    start_column,
                },
            );
        }
        // Check for glassware-end
        else if let Some(captures) = END_PATTERN.captures(line) {
            let end_attrs = captures.get(1).unwrap().as_str();
            let (end_id_str, end_id) = parse_end_id(path, line_num, end_attrs)?;

            if let Some(region) = open_regions.remove(&end_id) {
                let end_column =
                    line.find("//").unwrap_or(0) + line[line.find("//").unwrap_or(0)..].len();

                annotations.push(Annotation::from_parsed(
                    region.id,
                    region.node_type,
                    SourceLocation {
                        file_path: path.to_path_buf(),
                        start_line: region.start_line,
                        end_line: line_num,
                        start_column: region.start_column,
                        end_column,
                    },
                    region.attributes,
                    config,
                )?);
            } else {
                return Err(ParserError::ParseError {
                    file: path.display().to_string(),
                    message: format!(
                        "glassware-end[id=\"{}\"] at line {} has no matching glassware-begin",
                        end_id_str, line_num
                    ),
                });
            }
        }
    }

    Ok(())
}

/// Collect byte ranges of all string literals in a block.
fn collect_string_literal_spans(block: &syn::Block) -> Vec<std::ops::Range<usize>> {
    use syn::visit::Visit;

    struct StringLiteralVisitor {
        spans: Vec<std::ops::Range<usize>>,
    }

    impl<'ast> Visit<'ast> for StringLiteralVisitor {
        fn visit_lit_str(&mut self, node: &'ast syn::LitStr) {
            self.spans.push(node.span().byte_range());
        }

        fn visit_expr_macro(&mut self, node: &'ast syn::ExprMacro) {
            // Include macro invocations that might contain string-like content
            // (e.g., format!, println!, etc.)
            self.spans.push(node.span().byte_range());
        }
    }

    let mut visitor = StringLiteralVisitor { spans: Vec::new() };
    visitor.visit_block(block);
    visitor.spans
}

/// Check if a byte offset is inside any of the given string literal spans.
fn is_inside_string_literal(offset: usize, spans: &[std::ops::Range<usize>]) -> bool {
    spans.iter().any(|span| offset >= span.start && offset < span.end)
}

/// Process items within an impl block.
fn process_impl_items(
    source: &str,
    path: &Path,
    item_impl: &syn::ItemImpl,
    annotations: &mut Vec<Annotation>,
    open_regions: &mut HashMap<IdAttribute, Region>,
    config: &Config,
) -> Result<(), ParserError> {
    let brace_start = find_brace_content_start(source, item_impl.span().byte_range().start);
    let mut cursor = brace_start;

    for impl_item in &item_impl.items {
        let item_span = impl_item.span();
        let item_start = item_span.byte_range().start;
        let item_end = item_span.byte_range().end;

        if cursor < item_start {
            let gap = &source[cursor..item_start];
            let gap_start_line = byte_offset_to_line(source, cursor);
            process_gap(
                gap,
                gap_start_line,
                cursor,
                path,
                item_span,
                annotations,
                open_regions,
                config,
            )?;
        }

        cursor = item_end;
    }

    Ok(())
}

/// Process items within a trait block.
fn process_trait_items(
    source: &str,
    path: &Path,
    item_trait: &syn::ItemTrait,
    annotations: &mut Vec<Annotation>,
    open_regions: &mut HashMap<IdAttribute, Region>,
    config: &Config,
) -> Result<(), ParserError> {
    let brace_start = find_brace_content_start(source, item_trait.span().byte_range().start);
    let mut cursor = brace_start;

    for trait_item in &item_trait.items {
        let item_span = trait_item.span();
        let item_start = item_span.byte_range().start;
        let item_end = item_span.byte_range().end;

        if cursor < item_start {
            let gap = &source[cursor..item_start];
            let gap_start_line = byte_offset_to_line(source, cursor);
            process_gap(
                gap,
                gap_start_line,
                cursor,
                path,
                item_span,
                annotations,
                open_regions,
                config,
            )?;
        }

        cursor = item_end;
    }

    Ok(())
}

/// Process items within an extern block.
fn process_foreign_items(
    source: &str,
    path: &Path,
    item_foreign: &syn::ItemForeignMod,
    annotations: &mut Vec<Annotation>,
    open_regions: &mut HashMap<IdAttribute, Region>,
    config: &Config,
) -> Result<(), ParserError> {
    let brace_start = find_brace_content_start(source, item_foreign.span().byte_range().start);
    let mut cursor = brace_start;

    for foreign_item in &item_foreign.items {
        let item_span = foreign_item.span();
        let item_start = item_span.byte_range().start;
        let item_end = item_span.byte_range().end;

        if cursor < item_start {
            let gap = &source[cursor..item_start];
            let gap_start_line = byte_offset_to_line(source, cursor);
            process_gap(
                gap,
                gap_start_line,
                cursor,
                path,
                item_span,
                annotations,
                open_regions,
                config,
            )?;
        }

        cursor = item_end;
    }

    Ok(())
}

/// Find the byte position just after the opening brace of a block.
fn find_brace_content_start(source: &str, start: usize) -> usize {
    if let Some(pos) = source[start..].find('{') {
        start + pos + 1
    } else {
        start
    }
}

/// Process a gap between items, looking for glassware annotations.
fn process_gap(
    gap: &str,
    gap_start_line: usize,
    gap_byte_offset: usize,
    path: &Path,
    following_item_span: Span,
    annotations: &mut Vec<Annotation>,
    open_regions: &mut HashMap<IdAttribute, Region>,
    config: &Config,
) -> Result<(), ParserError> {
    for (line_num, line, line_byte_offset) in LinesWithOffsets::new(gap, gap_start_line, gap_byte_offset) {
        // Check for doc comment annotations (warning)
        if DOC_COMMENT_PATTERN.is_match(line) {
            tracing::warn!(
                "{}:{}: glassware annotation found in doc comment - use // instead of /// or //!",
                path.display(),
                line_num
            );
            continue;
        }

        // Check for glassware-begin
        if let Some(captures) = BEGIN_PATTERN.captures(line) {
            let (attrs_str, attrs_byte_offset) = extract_attrs_with_offset(&captures, line_byte_offset);
            let (node_type, id, attributes) =
                parse_quoted_attributes(path, line_num, attrs_str, attrs_byte_offset)?;

            if open_regions.contains_key(&id.value) {
                return Err(ParserError::ParseError {
                    file: path.display().to_string(),
                    message: format!(
                        "Duplicate glassware-begin with id '{}' at line {}",
                        id.value.to_source_string(), line_num
                    ),
                });
            }

            let start_column = line.find("//").unwrap_or(0);

            let id_key = id.value.clone();
            open_regions.insert(
                id_key,
                Region {
                    id,
                    node_type,
                    attributes,
                    start_line: line_num,
                    start_column,
                },
            );
        }
        // Check for glassware-end
        else if let Some(captures) = END_PATTERN.captures(line) {
            let end_attrs = captures.get(1).unwrap().as_str();
            let (end_id_str, end_id) = parse_end_id(path, line_num, end_attrs)?;

            if let Some(region) = open_regions.remove(&end_id) {
                let end_column =
                    line.find("//").unwrap_or(0) + line[line.find("//").unwrap_or(0)..].len();

                annotations.push(Annotation::from_parsed(
                    region.id,
                    region.node_type,
                    SourceLocation {
                        file_path: path.to_path_buf(),
                        start_line: region.start_line,
                        end_line: line_num,
                        start_column: region.start_column,
                        end_column,
                    },
                    region.attributes,
                    config,
                )?);
            } else {
                return Err(ParserError::ParseError {
                    file: path.display().to_string(),
                    message: format!(
                        "glassware-end[id=\"{}\"] at line {} has no matching glassware-begin",
                        end_id_str, line_num
                    ),
                });
            }
        }
        // Check for single-line annotation
        else if let Some(captures) = SINGLE_PATTERN.captures(line) {
            let (attrs_str, attrs_byte_offset) = extract_attrs_with_offset(&captures, line_byte_offset);
            let (node_type, id, attributes) =
                parse_quoted_attributes(path, line_num, attrs_str, attrs_byte_offset)?;

            let location = span_to_location(following_item_span, path);

            annotations.push(Annotation::from_parsed(id, node_type, location, attributes, config)?);
        }
    }

    Ok(())
}

/// Process trailing gap after all items (only handles end markers).
fn process_trailing_gap(
    gap: &str,
    gap_start_line: usize,
    gap_byte_offset: usize,
    path: &Path,
    annotations: &mut Vec<Annotation>,
    open_regions: &mut HashMap<IdAttribute, Region>,
    config: &Config,
) -> Result<(), ParserError> {
    for (line_num, line, _line_byte_offset) in LinesWithOffsets::new(gap, gap_start_line, gap_byte_offset) {
        // Check for glassware-end
        if let Some(captures) = END_PATTERN.captures(line) {
            let end_attrs = captures.get(1).unwrap().as_str();
            let (end_id_str, end_id) = parse_end_id(path, line_num, end_attrs)?;

            if let Some(region) = open_regions.remove(&end_id) {
                let end_column =
                    line.find("//").unwrap_or(0) + line[line.find("//").unwrap_or(0)..].len();

                annotations.push(Annotation::from_parsed(
                    region.id,
                    region.node_type,
                    SourceLocation {
                        file_path: path.to_path_buf(),
                        start_line: region.start_line,
                        end_line: line_num,
                        start_column: region.start_column,
                        end_column,
                    },
                    region.attributes,
                    config,
                )?);
            } else {
                return Err(ParserError::ParseError {
                    file: path.display().to_string(),
                    message: format!(
                        "glassware-end[id=\"{}\"] at line {} has no matching glassware-begin",
                        end_id_str, line_num
                    ),
                });
            }
        }
        // Single-line annotation without following item is an error
        else if SINGLE_PATTERN.is_match(line) {
            return Err(ParserError::AnnotationWithoutStatement {
                file: path.display().to_string(),
                line: line_num,
            });
        }
    }

    Ok(())
}

/// Convert a syn span to our SourceLocation format.
fn span_to_location(span: Span, path: &Path) -> SourceLocation {
    let start = span.start();
    let end = span.end();

    SourceLocation {
        file_path: path.to_path_buf(),
        start_line: start.line,
        end_line: end.line,
        start_column: start.column,
        end_column: end.column,
    }
}

/// Convert a byte offset to a line number (0-indexed).
fn byte_offset_to_line(source: &str, offset: usize) -> usize {
    source[..offset.min(source.len())]
        .chars()
        .filter(|&c| c == '\n')
        .count()
}

/// Parse the ID from a glassware-end tag.
/// Supports both `id="value"` and bare `value` formats.
/// Returns (raw_id_str, IdAttribute) for error messages and lookup.
fn parse_end_id(path: &Path, line_num: usize, attrs: &str) -> Result<(String, IdAttribute), ParserError> {
    let attrs = attrs.trim();

    // Try parsing as id="value"
    let id_str = if let Some(id_str) = attrs.strip_prefix("id=") {
        id_str.trim().trim_matches('"')
    } else {
        // Try parsing as bare value (for backwards compatibility)
        attrs.trim_matches('"')
    };

    let id_attr = IdAttribute::parse(id_str).map_err(|e| ParserError::InvalidId {
        file: path.display().to_string(),
        line: line_num,
        details: e.to_string(),
    })?;

    Ok((id_str.to_string(), id_attr))
}

/// Parse quoted attributes from a glassware annotation.
/// Format: key="value", key="value", ...
///
/// `base_offset` is the byte offset in the source file where `attrs_str` starts.
fn parse_quoted_attributes(
    file: &Path,
    line_num: usize,
    attrs_str: &str,
    base_offset: usize,
) -> Result<(NodeType, SpannedValue<IdAttribute>, HashMap<String, Vec<SpannedValue<String>>>), ParserError> {
    let mut node_type: Option<NodeType> = None;
    let mut id: Option<SpannedValue<IdAttribute>> = None;
    let mut attributes: HashMap<String, Vec<SpannedValue<String>>> = HashMap::new();

    // Track position within attrs_str for calculating spans
    let mut current_pos = 0;

    // Split by ", " to separate key-value pairs
    for part in attrs_str.split(", ") {
        // Find where this part starts in the original string
        let part_start = attrs_str[current_pos..].find(part).unwrap_or(0) + current_pos;
        current_pos = part_start + part.len();

        let part = part.trim();
        if part.is_empty() {
            continue;
        }

        // Split by = to get key and value
        if let Some((key, value_with_quotes)) = part.split_once('=') {
            let key = key.trim();
            let value_trimmed = value_with_quotes.trim();
            // Remove surrounding quotes from value
            let value = value_trimmed.trim_matches('"');

            // Calculate the offset where the value content starts (after opening quote)
            let key_offset_in_part = part.find(key).unwrap_or(0);
            let eq_offset = part[key_offset_in_part..].find('=').unwrap_or(0) + key_offset_in_part;
            let quote_offset = part[eq_offset..].find('"').unwrap_or(0) + eq_offset;
            let value_start_in_attrs = part_start + quote_offset + 1; // +1 to skip the quote

            match key {
                "type" => {
                    node_type = NodeType::from_str(value)
                        .map_err(|_| ParserError::InvalidType {
                            type_name: value.to_string(),
                            file: file.display().to_string(),
                            line: line_num,
                        })
                        .map(Some)?;
                }
                "id" => {
                    // Parse the id value as IdAttribute
                    let abs_start = base_offset + value_start_in_attrs;
                    let abs_end = abs_start + value.len();
                    let id_attr = IdAttribute::parse(value).map_err(|e| ParserError::InvalidId {
                        file: file.display().to_string(),
                        line: line_num,
                        details: e.to_string(),
                    })?;
                    id = Some(SpannedValue::new(id_attr, SourceSpan::new(abs_start, abs_end)));
                }
                _ => {
                    // Split comma-separated values within quotes
                    let mut values = Vec::new();
                    let mut value_pos = 0;

                    for item in value.split(',') {
                        // Find where this item starts in value
                        let item_start = value[value_pos..].find(item).unwrap_or(0) + value_pos;
                        let item_trimmed = item.trim();

                        if !item_trimmed.is_empty() {
                            // Calculate absolute offset for this value
                            let abs_start = base_offset + value_start_in_attrs + item_start;
                            let abs_end = abs_start + item.len();

                            values.push(SpannedValue::new(
                                item_trimmed.to_string(),
                                SourceSpan::new(abs_start, abs_end),
                            ));
                        }

                        value_pos = item_start + item.len();
                    }

                    attributes.insert(key.to_string(), values);
                }
            }
        }
    }

    let id = id.ok_or_else(|| ParserError::AnnotationWithoutId {
        file: file.display().to_string(),
        line: line_num,
    })?;

    let node_type = node_type.ok_or_else(|| ParserError::MissingType {
        file: file.display().to_string(),
        line: line_num,
    })?;

    Ok((node_type, id, attributes))
}

