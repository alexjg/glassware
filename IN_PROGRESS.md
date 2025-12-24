# Implementation Progress Tracker

This document tracks the step-by-step implementation of features. It's organized into discrete chunks of work that are each small enough to review independently. When working on this codebase with an LLM, use this document to understand what has been completed and what needs to be done next.

The overall design we are working on is described in DESIGN.md and the separate phases of development are described in IMPLEMENTATION_PLAN.md. This document always tracks the development of one phase.

**How to use this document:**
- Each task block represents a reviewable unit of work
- Mark tasks as [x] when completed
- Add notes about deviations or important decisions under each section
- When resuming work, scan for the first uncomplected task

**General Instructions**
- Read DESIGN.md and IMPLEMENTATION_PLAN.md for context

**Code Style**
- Organise functions in modules with entry points at the top and helper/leaf functions
  at the bottom. This makes it easy to understand the module by reading top-to-bottom.

**Testing Philosophy**
- Prefer integration tests of the CLI over unit tests or manual testing

---

## Completed Phases

### Phase 1 Complete ✓

All tasks completed. The `glassware` CLI can now:
- Find the project root by locating `.git`
- Scan `design/*.md` files for requirement annotations
- Display found requirements with file:line locations
- Fail gracefully when not in a git repository

## Phase 2 Complete ✓

All tasks completed. The `glassware` CLI can now:
- Parse TypeScript files for `// glassware[...]` implementation annotations
- Build a graph linking implementations to requirements
- Show which requirements are implemented vs unimplemented
- Exit with code 1 if any requirements are unimplemented
- Error if an implementation references a non-existent requirement

## Current Phase

### Phase 3: Proper AST-Based Parsing and Multi-Line Annotations

**Goal**: Improve parsing to properly determine what code annotations apply to, and support multi-line regions.

**Delivers**: More accurate annotation locations and support for `glassware-begin/end` blocks.

---

#### Task 1: Support Attribute Lists in Annotation Model

**Objective**: Update the annotation model to handle attributes with multiple values (e.g., `requirements=id1,id2,id3`).

- [ ] Create `AttributeValue` enum in `src/annotation/mod.rs` with variants:
  - `Single(String)` for single values
  - `List(Vec<String>)` for comma-separated lists
- [ ] Update `Annotation` struct to use `HashMap<String, AttributeValue>` instead of `HashMap<String, String>`
- [ ] Update existing markdown parser to use new attribute model
- [ ] Update existing TypeScript parser to:
  - Parse comma-separated values in attributes
  - Use new `AttributeValue` enum
- [ ] Update graph builder to handle `AttributeValue::List` when processing requirement edges

**Notes**:

---

#### Task 2: Enhance Markdown Parser with AST-Based Block Detection

**Objective**: Parse markdown to full AST and implement "nearest enclosing block" algorithm.

- [ ] Update dependencies in Cargo.toml if needed (verify `markdown` crate supports AST access)
- [ ] Refactor markdown parser to build and traverse markdown AST
- [ ] Implement "nearest enclosing block" algorithm:
  - For each `<glassware ... />` tag found, walk up the AST to find the nearest enclosing block
  - Support blocks: headings (+ content until next heading), list items, paragraphs, code blocks
- [ ] Update `SourceLocation` to include:
  - Start line and end line (not just single line)
  - Optionally: column information
- [ ] Capture the full text content of the annotated block
- [ ] Update tests to verify correct block detection

**Notes**:

---

#### Task 3: Enhance TypeScript Parser with AST-Based Construct Detection

**Objective**: Use AST to determine what construct follows a single-line annotation comment.

- [ ] Refactor TypeScript parser to traverse AST and find comment nodes
- [ ] For each `// glassware[...]` comment, determine the next AST node:
  - Function declarations
  - Class declarations
  - Method definitions
  - Variable declarations
  - Expression statements
  - Other constructs
- [ ] Record precise span (start line, end line, start column, end column) using oxc's `Span` types
- [ ] Update `SourceLocation` struct to store column information
- [ ] Update tests to verify correct construct detection

**Notes**:

---

#### Task 4: Implement Multi-Line Region Support (`glassware-begin` / `glassware-end`)

**Objective**: Support multi-line region annotations using `glassware-begin` and `glassware-end` markers.

- [ ] Extend TypeScript parser to recognize:
  - `// glassware-begin[...]` comments
  - `// glassware-end` comments (with optional ID for matching)
- [ ] Implement stack-based matching algorithm:
  - Track open regions with a stack
  - Match `glassware-end` to most recent unmatched `glassware-begin`
  - Detect unmatched begin/end and report errors
- [ ] Capture the full span between begin and end markers
- [ ] Add validation:
  - Error on unmatched `glassware-begin` (missing `glassware-end`)
  - Error on unmatched `glassware-end` (no corresponding `glassware-begin`)
  - Error on overlapping/nested regions if not semantically valid
- [ ] Update tests to cover multi-line regions

**Notes**:

---

#### Task 5: Update Graph Model to Use Precise Locations

**Objective**: Ensure the graph model properly uses the enhanced location information.

- [ ] Verify `Node` struct in graph module uses updated `SourceLocation`
- [ ] Update graph builder to handle multi-line locations
- [ ] Ensure graph validation still works with new location format
- [ ] Update any location-based logic to use start/end lines and columns

**Notes**:

---

#### Task 6: Enhance Output to Show Code Snippets

**Objective**: Improve CLI output to show snippets of the annotated code.

- [ ] Add functionality to read and extract code snippets from source files
- [ ] Update output formatting in `src/cli/output.rs` to display:
  - Location as `file:start_line-end_line` (or `file:line` for single line)
  - Optional: preview of the annotated code (first few lines)
- [ ] Ensure output remains clean and readable
- [ ] Consider adding truncation for very long snippets

**Notes**:

---

#### Task 7: Write Integration Tests for Enhanced Parsing

**Objective**: Comprehensive test coverage for all new annotation types and parsing features.

- [ ] Test markdown annotations on different block types:
  - Headings with content
  - List items
  - Paragraphs
  - Code blocks
- [ ] Test TypeScript annotations on different constructs:
  - Function declarations
  - Class declarations
  - Method definitions
  - Variable declarations
- [ ] Test multi-line region annotations:
  - Simple begin/end blocks
  - Multiple regions in same file
  - Nested regions (if supported)
- [ ] Test error cases:
  - Unmatched `glassware-begin` (missing end)
  - Unmatched `glassware-end` (no begin)
  - Malformed annotation syntax
  - Invalid attribute lists
- [ ] Test attribute lists:
  - Single requirement reference
  - Multiple requirement references
  - Empty list handling

**Notes**:

---

### Phase 3 Completion Checklist

Once all tasks above are marked complete:
- [ ] All integration tests pass
- [ ] CLI can parse complex markdown and TypeScript files with accurate locations
- [ ] Multi-line regions work correctly
- [ ] Attribute lists are properly supported
- [ ] Error messages for malformed annotations are clear
- [ ] Ready to move to Phase 4

**Notes**:
