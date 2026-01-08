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

    let mut parser = RustParser::new(&source, path, config);
    parser.process_items(&file.items, 0, source.len())?;
    parser.finish()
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

/// Stateful parser for extracting glassware annotations from Rust source code.
struct RustParser<'a> {
    source: &'a str,
    path: &'a Path,
    config: &'a Config,
    annotations: Vec<Annotation>,
    open_regions: HashMap<IdAttribute, Region>,
}

impl<'a> RustParser<'a> {
    fn new(source: &'a str, path: &'a Path, config: &'a Config) -> Self {
        Self {
            source,
            path,
            config,
            annotations: Vec::new(),
            open_regions: HashMap::new(),
        }
    }

    /// Finish parsing and return the collected annotations.
    /// Returns an error if there are any unmatched glassware-begin markers.
    fn finish(self) -> Result<Vec<Annotation>, ParserError> {
        if let Some((id_attr, region)) = self.open_regions.into_iter().next() {
            return Err(ParserError::ParseError {
                file: self.path.display().to_string(),
                message: format!(
                    "Unmatched glassware-begin for id '{}' at line {}",
                    id_attr.to_source_string(),
                    region.start_line
                ),
            });
        }
        Ok(self.annotations)
    }

    /// Process a list of items, extracting annotations from gaps between them.
    /// `end_bound` limits how far we scan for trailing content (use source.len() for top-level).
    fn process_items(&mut self, items: &[syn::Item], mut cursor: usize, end_bound: usize) -> Result<(), ParserError> {
        for item in items {
            let item_span = item.span();
            let item_start = item_span.byte_range().start;
            let item_end = item_span.byte_range().end;

            // Extract the gap before this item
            if cursor < item_start {
                let gap = &self.source[cursor..item_start];
                let gap_start_line = self.byte_offset_to_line(cursor);
                self.process_gap(gap, gap_start_line, cursor, item_span, None)?;
            }

            // Check for annotations between doc comments and the item definition
            self.process_doc_comment_gap(item_span, get_item_body_start(item))?;

            // Recursively process nested items
            self.process_nested_items(item)?;

            cursor = item_end;
        }

        // Process any remaining gap after the last item (for trailing glassware-end markers).
        // IMPORTANT: Use end_bound, not source.len() - for nested containers (mod, impl, etc.)
        // we must not scan past the container's closing brace into unrelated code.
        if cursor < end_bound {
            let gap = &self.source[cursor..end_bound];
            let gap_start_line = self.byte_offset_to_line(cursor);
            self.process_trailing_gap(gap, gap_start_line, cursor, None)?;
        }

        Ok(())
    }

    /// Process the gap between doc comments/attributes and an item definition.
    /// This handles annotations placed after doc comments but before the item:
    /// ```rust
    /// /// Doc comment
    /// // glassware[type="implementation", id="foo"]
    /// pub fn foo() {}
    /// ```
    fn process_doc_comment_gap(&mut self, item_span: Span, body_start: usize) -> Result<(), ParserError> {
        let item_start = item_span.byte_range().start;

        // If body starts at the same place as the item, there's no doc comment gap
        if body_start <= item_start {
            return Ok(());
        }

        // Scan the gap between item start and body start
        let gap = &self.source[item_start..body_start];
        let gap_start_line = self.byte_offset_to_line(item_start);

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
                    parse_quoted_attributes(self.path, line_num, attrs_str, attrs_byte_offset)?;

                let location = span_to_location(item_span, self.path);

                self.annotations.push(Annotation::from_parsed(vec![id], node_type, location, attributes, self.config)?);
            }
        }

        Ok(())
    }

    /// Process nested items within container items (impl, trait, mod, extern).
    fn process_nested_items(&mut self, item: &syn::Item) -> Result<(), ParserError> {
        match item {
            syn::Item::Fn(item_fn) => {
                self.process_function_body(&item_fn.block)?;
            }
            syn::Item::Impl(item_impl) => {
                self.process_impl_items(item_impl)?;
            }
            syn::Item::Trait(item_trait) => {
                self.process_trait_items(item_trait)?;
            }
            syn::Item::Mod(item_mod) => {
                if let Some((_, items)) = &item_mod.content {
                    let mod_span = item_mod.span();
                    let brace_start = find_brace_content_start(self.source, mod_span.byte_range().start);
                    let mod_end = mod_span.byte_range().end;
                    self.process_items(items, brace_start, mod_end)?;
                }
            }
            syn::Item::ForeignMod(item_foreign) => {
                self.process_foreign_items(item_foreign)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Process a function body for glassware annotations and nested items.
    fn process_function_body(&mut self, block: &syn::Block) -> Result<(), ParserError> {
        let string_spans = collect_string_literal_spans(block);
        self.process_block_items(block, Some(&string_spans))
    }

    /// Process nested items inside a block (e.g., functions defined inside functions).
    fn process_block_items(
        &mut self,
        block: &syn::Block,
        string_spans: Option<&[std::ops::Range<usize>]>,
    ) -> Result<(), ParserError> {
        let block_span = block.brace_token.span.join();
        let start_cursor = block_span.byte_range().start + 1; // Skip opening brace
        let end_bound = block_span.byte_range().end;

        // Extract Item statements from the block
        let items: Vec<_> = block
            .stmts
            .iter()
            .filter_map(|stmt| {
                if let syn::Stmt::Item(item) = stmt {
                    Some(item)
                } else {
                    None
                }
            })
            .collect();

        self.process_item_sequence(
            items.into_iter(),
            start_cursor,
            end_bound,
            get_item_body_start,
            |parser, item| parser.process_nested_items(item),
            string_spans,
        )
    }

    /// Process items within an impl block.
    fn process_impl_items(&mut self, item_impl: &syn::ItemImpl) -> Result<(), ParserError> {
        let start_cursor = find_brace_content_start(self.source, item_impl.span().byte_range().start);
        let end_bound = item_impl.span().byte_range().end;

        self.process_item_sequence(
            item_impl.items.iter(),
            start_cursor,
            end_bound,
            get_impl_item_body_start,
            |parser, impl_item| {
                if let syn::ImplItem::Fn(method) = impl_item {
                    parser.process_function_body(&method.block)?;
                }
                Ok(())
            },
            None,
        )
    }

    /// Process items within a trait block.
    fn process_trait_items(&mut self, item_trait: &syn::ItemTrait) -> Result<(), ParserError> {
        let start_cursor = find_brace_content_start(self.source, item_trait.span().byte_range().start);
        let end_bound = item_trait.span().byte_range().end;

        self.process_item_sequence(
            item_trait.items.iter(),
            start_cursor,
            end_bound,
            get_trait_item_body_start,
            |parser, trait_item| {
                if let syn::TraitItem::Fn(method) = trait_item {
                    if let Some(block) = &method.default {
                        parser.process_function_body(block)?;
                    }
                }
                Ok(())
            },
            None,
        )
    }

    /// Process items within an extern block.
    fn process_foreign_items(&mut self, item_foreign: &syn::ItemForeignMod) -> Result<(), ParserError> {
        let start_cursor = find_brace_content_start(self.source, item_foreign.span().byte_range().start);
        let end_bound = item_foreign.span().byte_range().end;

        self.process_item_sequence(
            item_foreign.items.iter(),
            start_cursor,
            end_bound,
            get_foreign_item_body_start,
            |_, _| Ok(()),
            None,
        )
    }

    /// Generic helper for processing a sequence of items within a container.
    fn process_item_sequence<'b, I, T, F>(
        &mut self,
        items: I,
        start_cursor: usize,
        end_bound: usize,
        get_body_start: impl Fn(&T) -> usize,
        mut process_nested: F,
        string_spans: Option<&[std::ops::Range<usize>]>,
    ) -> Result<(), ParserError>
    where
        I: Iterator<Item = &'b T>,
        T: Spanned + 'b,
        F: FnMut(&mut Self, &T) -> Result<(), ParserError>,
    {
        let mut cursor = start_cursor;

        for item in items {
            let item_span = item.span();
            let item_start = item_span.byte_range().start;
            let item_end = item_span.byte_range().end;

            if cursor < item_start {
                let gap = &self.source[cursor..item_start];
                let gap_start_line = self.byte_offset_to_line(cursor);
                self.process_gap(gap, gap_start_line, cursor, item_span, string_spans)?;
            }

            self.process_doc_comment_gap(item_span, get_body_start(item))?;
            process_nested(self, item)?;

            cursor = item_end;
        }

        if cursor < end_bound {
            let gap = &self.source[cursor..end_bound];
            let gap_start_line = self.byte_offset_to_line(cursor);
            self.process_trailing_gap(gap, gap_start_line, cursor, string_spans)?;
        }

        Ok(())
    }

    /// Process a gap between items, looking for glassware annotations.
    fn process_gap(
        &mut self,
        gap: &str,
        gap_start_line: usize,
        gap_byte_offset: usize,
        following_item_span: Span,
        string_spans: Option<&[std::ops::Range<usize>]>,
    ) -> Result<(), ParserError> {
        for (line_num, line, line_byte_offset) in
            LinesWithOffsets::new(gap, gap_start_line, gap_byte_offset)
        {
            if let Some(spans) = string_spans {
                if is_inside_string_literal(line_byte_offset, spans) {
                    continue;
                }
            }

            if DOC_COMMENT_PATTERN.is_match(line) {
                tracing::warn!(
                    "{}:{}: glassware annotation found in doc comment - use // instead of /// or //!",
                    self.path.display(),
                    line_num
                );
                continue;
            }

            if let Some(captures) = BEGIN_PATTERN.captures(line) {
                self.handle_begin_marker(&captures, line, line_num, line_byte_offset)?;
            } else if let Some(captures) = END_PATTERN.captures(line) {
                self.handle_end_marker(&captures, line, line_num, line_byte_offset)?;
            } else if let Some(captures) = SINGLE_PATTERN.captures(line) {
                let (attrs_str, attrs_byte_offset) =
                    extract_attrs_with_offset(&captures, line_byte_offset);
                let (node_type, id, attributes) =
                    parse_quoted_attributes(self.path, line_num, attrs_str, attrs_byte_offset)?;
                let location = span_to_location(following_item_span, self.path);
                self.annotations.push(Annotation::from_parsed(
                    vec![id], node_type, location, attributes, self.config,
                )?);
            }
        }
        Ok(())
    }

    /// Process trailing gap after all items.
    fn process_trailing_gap(
        &mut self,
        gap: &str,
        gap_start_line: usize,
        gap_byte_offset: usize,
        string_spans: Option<&[std::ops::Range<usize>]>,
    ) -> Result<(), ParserError> {
        for (line_num, line, line_byte_offset) in
            LinesWithOffsets::new(gap, gap_start_line, gap_byte_offset)
        {
            if let Some(spans) = string_spans {
                if is_inside_string_literal(line_byte_offset, spans) {
                    continue;
                }
            }

            if let Some(captures) = BEGIN_PATTERN.captures(line) {
                self.handle_begin_marker(&captures, line, line_num, line_byte_offset)?;
            } else if let Some(captures) = END_PATTERN.captures(line) {
                self.handle_end_marker(&captures, line, line_num, line_byte_offset)?;
            } else if SINGLE_PATTERN.is_match(line) {
                return Err(ParserError::AnnotationWithoutStatement {
                    file: self.path.display().to_string(),
                    line: line_num,
                });
            }
        }
        Ok(())
    }

    /// Handle a glassware-begin marker.
    fn handle_begin_marker(
        &mut self,
        captures: &regex::Captures,
        line: &str,
        line_num: usize,
        line_byte_offset: usize,
    ) -> Result<(), ParserError> {
        let (attrs_str, attrs_byte_offset) = extract_attrs_with_offset(captures, line_byte_offset);
        let (node_type, id, attributes) =
            parse_quoted_attributes(self.path, line_num, attrs_str, attrs_byte_offset)?;

        if self.open_regions.contains_key(&id.value) {
            return Err(ParserError::ParseError {
                file: self.path.display().to_string(),
                message: format!(
                    "Duplicate glassware-begin with id '{}' at line {}",
                    id.value.to_source_string(),
                    line_num
                ),
            });
        }

        let start_column = line.find("//").unwrap_or(0);
        let id_key = id.value.clone();
        self.open_regions.insert(
            id_key,
            Region {
                id,
                node_type,
                attributes,
                start_line: line_num,
                start_column,
            },
        );
        Ok(())
    }

    /// Handle a glassware-end marker.
    fn handle_end_marker(
        &mut self,
        captures: &regex::Captures,
        line: &str,
        line_num: usize,
        line_byte_offset: usize,
    ) -> Result<(), ParserError> {
        let end_attrs_match = captures.get(1).unwrap();
        let end_attrs = end_attrs_match.as_str();
        let attrs_byte_offset = line_byte_offset + end_attrs_match.start();
        let (end_id_str, end_id_spanned) =
            parse_end_id(self.path, line_num, end_attrs, attrs_byte_offset)?;

        if let Some(region) = self.open_regions.remove(&end_id_spanned.value) {
            let end_column =
                line.find("//").unwrap_or(0) + line[line.find("//").unwrap_or(0)..].len();

            // Create annotation with both spans: begin marker's ID span and end marker's ID span
            self.annotations.push(Annotation::from_parsed(
                vec![region.id, end_id_spanned],
                region.node_type,
                SourceLocation {
                    file_path: self.path.to_path_buf(),
                    start_line: region.start_line,
                    end_line: line_num,
                    start_column: region.start_column,
                    end_column,
                },
                region.attributes,
                self.config,
            )?);
        } else {
            return Err(ParserError::ParseError {
                file: self.path.display().to_string(),
                message: format!(
                    "glassware-end[id=\"{}\"] at line {} has no matching glassware-begin",
                    end_id_str, line_num
                ),
            });
        }
        Ok(())
    }

    /// Convert a byte offset to a line number (0-indexed).
    fn byte_offset_to_line(&self, offset: usize) -> usize {
        self.source[..offset.min(self.source.len())]
            .chars()
            .filter(|&c| c == '\n')
            .count()
    }
}

// ============================================================================
// Helper functions (don't need parser state)
// ============================================================================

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

/// Get the byte offset where an impl item's "body" starts (after doc comments/attributes).
fn get_impl_item_body_start(impl_item: &syn::ImplItem) -> usize {
    match impl_item {
        syn::ImplItem::Fn(f) => {
            if matches!(f.vis, syn::Visibility::Public(_) | syn::Visibility::Restricted(_)) {
                f.vis.span().byte_range().start
            } else {
                f.sig.span().byte_range().start
            }
        }
        syn::ImplItem::Const(c) => {
            if matches!(c.vis, syn::Visibility::Public(_) | syn::Visibility::Restricted(_)) {
                c.vis.span().byte_range().start
            } else {
                c.const_token.span.byte_range().start
            }
        }
        syn::ImplItem::Type(t) => {
            if matches!(t.vis, syn::Visibility::Public(_) | syn::Visibility::Restricted(_)) {
                t.vis.span().byte_range().start
            } else {
                t.type_token.span.byte_range().start
            }
        }
        // For other impl items, return 0 to skip (no gap processing)
        _ => 0,
    }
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

/// Get the byte offset where a trait item's "body" starts (after doc comments/attributes).
fn get_trait_item_body_start(trait_item: &syn::TraitItem) -> usize {
    match trait_item {
        syn::TraitItem::Fn(f) => f.sig.span().byte_range().start,
        syn::TraitItem::Const(c) => c.const_token.span.byte_range().start,
        syn::TraitItem::Type(t) => t.type_token.span.byte_range().start,
        _ => 0,
    }
}

/// Get the byte offset where a foreign item's "body" starts (after doc comments/attributes).
fn get_foreign_item_body_start(foreign_item: &syn::ForeignItem) -> usize {
    match foreign_item {
        syn::ForeignItem::Fn(f) => {
            if matches!(f.vis, syn::Visibility::Public(_) | syn::Visibility::Restricted(_)) {
                f.vis.span().byte_range().start
            } else {
                f.sig.span().byte_range().start
            }
        }
        syn::ForeignItem::Static(s) => {
            if matches!(s.vis, syn::Visibility::Public(_) | syn::Visibility::Restricted(_)) {
                s.vis.span().byte_range().start
            } else {
                s.static_token.span.byte_range().start
            }
        }
        syn::ForeignItem::Type(t) => {
            if matches!(t.vis, syn::Visibility::Public(_) | syn::Visibility::Restricted(_)) {
                t.vis.span().byte_range().start
            } else {
                t.type_token.span.byte_range().start
            }
        }
        _ => 0,
    }
}

/// Find the byte position just after the opening brace of a block.
fn find_brace_content_start(source: &str, start: usize) -> usize {
    if let Some(pos) = source[start..].find('{') {
        start + pos + 1
    } else {
        start
    }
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

/// Parse the ID from a glassware-end tag.
/// Supports both `id="value"` and bare `value` formats.
/// Returns (raw_id_str, SpannedValue<IdAttribute>) for error messages and lookup.
///
/// `base_offset` is the byte offset where `attrs` starts in the source file.
fn parse_end_id(
    path: &Path,
    line_num: usize,
    attrs: &str,
    base_offset: usize,
) -> Result<(String, SpannedValue<IdAttribute>), ParserError> {
    let attrs_trimmed = attrs.trim();
    let trim_offset = attrs.find(attrs_trimmed).unwrap_or(0);

    // Try parsing as id="value"
    let (id_str, id_value_offset) = if let Some(rest) = attrs_trimmed.strip_prefix("id=") {
        let rest_trimmed = rest.trim();
        let id_value = rest_trimmed.trim_matches('"');
        // Calculate offset: base + trim + "id=" + whitespace + opening quote
        let eq_pos = attrs_trimmed.find('=').unwrap_or(0);
        let quote_pos = attrs_trimmed[eq_pos..].find('"').map(|p| eq_pos + p + 1).unwrap_or(eq_pos + 1);
        (id_value, trim_offset + quote_pos)
    } else {
        // Try parsing as bare value (for backwards compatibility)
        let id_value = attrs_trimmed.trim_matches('"');
        let quote_offset = if attrs_trimmed.starts_with('"') { 1 } else { 0 };
        (id_value, trim_offset + quote_offset)
    };

    let id_attr = IdAttribute::parse(id_str).map_err(|e| ParserError::InvalidId {
        file: path.display().to_string(),
        line: line_num,
        details: e.to_string(),
    })?;

    let abs_start = base_offset + id_value_offset;
    let abs_end = abs_start + id_str.len();
    let spanned = SpannedValue::new(id_attr, SourceSpan::new(abs_start, abs_end));

    Ok((id_str.to_string(), spanned))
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

