# Implementation Plan for Glassware MVP

> **Note**: This document describes the overall architecture and phases of implementation. For tracking current progress and specific tasks being worked on, see `IN_PROGRESS.md`. That file contains the detailed task breakdown for the current phase and tracks what has been completed.

## Overview

This document describes the implementation plan for the MVP of Glassware as specified in `rfcs/0001-mvp.md`. The MVP is a Rust CLI tool that creates a graph database overlay on TypeScript projects, linking requirements specified in markdown files with their implementations in TypeScript source code. The tool helps developers understand which requirements are implemented and how code changes relate to requirements over time.

The implementation is organized from the entry points (CLI commands) down through the core graph model, parsers, and supporting utilities. A developer should be able to read the top-level CLI implementation and then progressively understand the details by reading deeper into the implementation.

## Architecture Overview

The system is built around a central graph model where nodes represent annotated sections of code (requirements, implementations, etc.) and edges represent relationships between them. The flow of the application is:

1. **Discovery**: Find the project root by locating the `.git` directory
2. **Parsing**: Scan hardcoded paths (`design/*.md` and `src/*.ts`) for annotations
3. **Graph Building**: Parse annotations and build an in-memory graph with validation
4. **Query/Diff**: Execute the requested command against the graph
5. **Output**: Format and display results

For the `diff` command, we build two graphs (one for the current state and one for the specified commit) and compute the delta between them.

## Module Structure

The codebase will be organized into the following modules:

```
src/
├── main.rs              # CLI entry point
├── cli/
│   ├── mod.rs           # CLI command definitions and routing
│   └── output.rs        # Output formatting (tables, diffs)
├── graph/
│   ├── mod.rs           # Graph model and builder
│   ├── node.rs          # Node type with attributes
│   ├── query.rs         # Graph query operations
│   └── diff.rs          # Graph diffing logic
├── parser/
│   ├── mod.rs           # Parser trait and common types
│   ├── markdown.rs      # Markdown annotation parser
│   └── typescript.rs    # TypeScript annotation parser
├── annotation/
│   ├── mod.rs           # Annotation types and parsing
│   └── location.rs      # Source location tracking
└── project/
    ├── mod.rs           # Project root discovery
    └── scanner.rs       # File discovery and scanning
```

## Implementation Approach: Vertical Slices

Rather than implementing in horizontal layers (all models, then all parsers, then all commands), we'll build vertical slices where each phase delivers a working, testable feature. This allows us to write integration tests at the end of each phase and ensures we always have a functioning CLI.

## Implementation Phases

### Phase 1: Minimal CLI that Lists Requirements from Markdown

**Goal**: Build just enough infrastructure to scan markdown files for requirement annotations and display them. This establishes the core workflow and lets us write our first integration test.

**Delivers**: A working `glassware` command that finds and lists requirements from markdown files.

**Tasks**:
1. Set up Cargo.toml with minimal dependencies:
   - `clap`, `markdown`, `thiserror`, `anyhow`, `glob`

2. Create basic module structure (just what we need):
   - `src/cli/mod.rs` and `src/cli/output.rs`
   - `src/project/mod.rs`
   - `src/annotation/mod.rs` and `src/annotation/location.rs`
   - `src/parser/mod.rs` and `src/parser/markdown.rs`

3. Implement `find_project_root()` in `src/project/mod.rs`

4. Implement minimal annotation model:
   - `SourceLocation` with just file path and line range
   - `Annotation` with just `id`, `node_type`, and `location`
   - No attribute parsing yet, just recognize `type="requirement"` and `id="..."`

5. Implement basic markdown parser:
   - Use simple regex/string matching to find `<glassware type="requirement" id="..." />`
   - Don't worry about AST or "nearest enclosing block" yet
   - Just record the line number where the tag appears
   - Extract and validate the UUID

6. Implement file scanner for markdown only:
   - Glob `design/*.md`
   - Parse each file
   - Collect all requirement annotations

7. Implement simple graph model:
   - Just a `Vec<Annotation>` for now, no edges or validation
   - Query: filter for `type == "requirement"`

8. Implement `glassware` default command:
   - Scan markdown files
   - Count requirements
   - Display simple output: "Found N requirements"
   - List each requirement with file:line

9. Write integration test:
   - Create test fixture with markdown file containing requirements
   - Run `glassware` command
   - Verify output lists the requirements

**Test Coverage**: Basic requirement discovery from markdown files.

---

### Phase 2: Add Implementation Tracking from TypeScript

**Goal**: Extend the system to parse TypeScript annotations and link implementations to requirements.

**Delivers**: A working `glassware` command that shows which requirements are implemented and which aren't.

**Tasks**:
1. Add TypeScript dependencies to Cargo.toml:
   - `oxc_parser`, `oxc_ast`, `oxc_span`, `oxc_allocator`

2. Extend annotation model:
   - Add `attributes: HashMap<String, String>` to `Annotation`
   - Parse simple `key=value` attributes (not lists yet)

3. Implement TypeScript parser (simple version):
   - Use oxc to parse TypeScript
   - Find single-line comments: `// glassware[type=implementation, id=..., requirements=...]`
   - Extract attributes using simple string parsing
   - For now, just record the line number (don't determine what the annotation applies to yet)

4. Extend file scanner:
   - Also glob `src/**/*.ts`
   - Use TypeScript parser for `.ts` files

5. Enhance graph model:
   - Upgrade to proper `Graph` with nodes indexed by ID
   - Add simple edge tracking: if an implementation has `requirements=X`, create edge from impl to req
   - Implement `unimplemented_requirements()`: requirements with no incoming edges
   - Add validation: error if referenced requirement ID doesn't exist

6. Enhance default command output:
   - Show total requirements
   - Show unimplemented requirements specifically
   - Exit with code 1 if any unimplemented

7. Write integration test:
   - Create fixture with markdown requirements and TypeScript implementations
   - Test that implemented requirements are recognized
   - Test that unimplemented requirements are listed
   - Test error when implementation references non-existent requirement

**Test Coverage**: End-to-end linking of requirements to implementations, basic validation.

---

### Phase 3: Proper AST-Based Parsing and Multi-Line Annotations

**Goal**: Improve parsing to properly determine what code annotations apply to, and support multi-line regions.

**Delivers**: More accurate annotation locations and support for `glassware-begin/end` blocks.

**Tasks**:
1. Enhance markdown parser:
   - Parse to full markdown AST
   - Implement "nearest enclosing block" algorithm
   - Properly capture the full text of the annotated block

2. Enhance TypeScript parser:
   - Use AST to determine what construct follows a single-line annotation
   - Record proper span (start/end line and column) of the annotated code
   - Implement `glassware-begin` / `glassware-end` support with stack-based matching

3. Support attribute lists:
   - Parse `requirements=id1,id2,id3` as a list
   - Update `AttributeValue` enum: `Single(String)` or `List(Vec<String>)`

4. Update graph model to use precise locations

5. Enhance output to show snippets of annotated code

6. Write integration tests:
   - Test markdown annotations on different block types (headings, lists, paragraphs)
   - Test TypeScript annotations on different constructs (functions, classes, expressions)
   - Test multi-line region annotations
   - Test error cases (unmatched begin/end, malformed syntax)

**Test Coverage**: All annotation types and edge cases in parsing.

---

### Phase 4: Comprehensive Validation and Error Handling

**Goal**: Add all validation rules and user-friendly error messages.

**Delivers**: Robust error handling with clear, actionable messages.

**Tasks**:
1. Define comprehensive error types:
   - `ProjectError` with variants
   - `ParserError` with file path and line number context
   - `GraphError` with detailed validation failures

2. Add validation in graph builder:
   - Duplicate ID detection
   - Missing reference detection
   - Malformed UUID detection

3. Enhance error messages:
   - Show file path, line number, and column where possible
   - Suggest fixes where applicable
   - Format errors for CLI output

4. Add error recovery where sensible:
   - Continue scanning files even if one fails (collect all errors)
   - Report all validation errors, not just first one

5. Write integration tests for error cases:
   - Test each validation error type
   - Verify error messages are helpful
   - Test that errors prevent command completion

**Test Coverage**: All error paths and validation rules.

---

### Phase 5: Diff Command - Basic Structure

**Goal**: Implement the `glassware diff` command that shows changes to requirements between commits.

**Delivers**: Working diff command that shows new/deleted/changed requirements.

**Tasks**:
1. Add git dependencies: `git2`, `tempfile`

2. Implement git operations:
   - `checkout_commit_to_temp()` to get old version of codebase
   - Handle git errors (invalid commitish, etc.)

3. Implement graph diffing:
   - `GraphDiff` type with categorized requirements
   - `compute_diff()` to compare two graphs
   - Detect new/deleted/changed requirements (compare by ID and attributes)

4. Implement basic diff command:
   - Build graph for current state
   - Build graph for commit state
   - Compute diff
   - Display results

5. Write integration tests:
   - Create test git repository
   - Make commits with requirement changes
   - Test diff command output
   - Test error cases (invalid commit)

**Test Coverage**: Git integration and basic requirement diffing.

---

### Phase 6: Diff Command - Code Change Mapping

**Goal**: Extend diff to show which code changes relate to which requirements.

**Delivers**: Complete diff command that groups code changes by requirement.

**Tasks**:
1. Implement code diff extraction:
   - Use git2 to get file diffs between commits
   - Parse into hunks with line ranges

2. Implement change mapping:
   - For each hunk, determine which implementations it overlaps with
   - Trace implementations to their requirements
   - Group hunks by requirement ID

3. Enhance diff output:
   - Show code changes grouped by requirement
   - Format as readable diff with context

4. Write integration tests:
   - Create test repository with linked requirements and implementations
   - Make code changes
   - Verify diff correctly groups changes by requirement
   - Test edge cases (orphaned code, multiple requirements affected)

**Test Coverage**: Complete diff functionality with code change mapping.

---

## Implementation Order

Each phase builds on the previous one, and each phase ends with integration tests that verify the feature works end-to-end:

1. **Phase 1**: Get basic requirement listing working → Test it
2. **Phase 2**: Add implementation tracking → Test linking
3. **Phase 3**: Improve parsing accuracy → Test all annotation types
4. **Phase 4**: Add robust error handling → Test all error cases
5. **Phase 5**: Add basic diff functionality → Test requirement diffing
6. **Phase 6**: Complete diff with code mapping → Test full diff workflow

After each phase, we have a working CLI that can be tested and used, even if it doesn't have all features yet.

## Key Design Decisions

**Generic Attribute Model**: From the start, we use a generic attribute model where nodes can have arbitrary attributes. This makes it easy to extend later without refactoring the core model.

**AST-Based Parsing**: We parse both markdown and TypeScript to AST and use the AST structure to determine what code an annotation applies to. This is more robust than regex or line-based parsing.

**Validation at Build Time**: All validation (duplicate IDs, missing references) happens when building the graph, not during parsing. This separates concerns and makes error reporting clearer.

**Immutable Graphs**: Once built, graphs are immutable. This makes reasoning about diffs easier and prevents accidental corruption.

**Temp Directory for Git Operations**: We use a temporary directory for checking out old commits rather than modifying the user's working directory. This is safer and allows the user to continue working while diffs are computed.

## Open Questions for Future Work

While implementing, we may discover:

1. **Performance**: Are there too many files to scan? Do we need caching?
2. **AST Complexity**: Does oxc provide sufficient API for walking comments and determining what they apply to?
3. **Markdown Block Detection**: Is the "nearest enclosing block" heuristic sufficient, or do we need more sophisticated logic?
4. **Diff Output Format**: The grouping by requirement may not be the most useful format. We should be prepared to iterate on this.

These questions will be addressed as we implement and test the system.
