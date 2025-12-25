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

### Phase 2 Complete ✓

**Goal**: Link implementations to requirements and validate the dependency graph.

**Delivers**: Graph-based validation ensuring all requirements are tracked and all implementation references are valid.

All tasks completed. The `glassware` CLI can now:
- Parse TypeScript files for `// glassware[...]` implementation annotations
- Build a graph linking implementations to requirements
- Show which requirements are implemented vs unimplemented
- Exit with code 1 if any requirements are unimplemented
- Error if an implementation references a non-existent requirement

**Key Features Implemented**:
- **Type-Safe IDs**: Introduced `AnnotationId` newtype for annotation identifiers with validation
- **Type-Safe Node Types**: Introduced `NodeType` enum for annotation types with compile-time checking
- **Graph Data Structure**: HashMap-based graph with O(1) lookups for annotations
- **Comprehensive Validation**:
  - Duplicate ID detection with location reporting
  - Non-existent requirement reference detection
  - Invalid ID format detection
  - Missing or invalid type detection
- **Error Reporting**: Clear error messages with file locations for all validation failures

**Technical Implementation**:
- Parser refactored to use `FromStr` trait for type validation
- Graph builder validates all edges before constructing the graph
- Separate tracking of implemented vs unimplemented requirements
- Exit code 1 for CI/CD integration when requirements are unimplemented

**Testing**:
- Integration tests covering happy path and error cases
- Tests for duplicate IDs, missing requirements, and invalid references
- Exit code validation for CI/CD workflows

### Phase 3 Complete ✓

**Goal**: Implement AST-based parsing for accurate code location tracking and support multi-line region annotations.

**Delivers**: Precise annotation boundaries with line and column information, multi-line region support, and comprehensive markdown/TypeScript parsing.

All tasks completed. The `glassware` CLI now has:
- **AST-Based Parsing**: Both markdown and TypeScript parsers use full AST traversal
- **Precise Locations**: Every annotation includes start/end line and column information
- **Multi-Line Regions**: Support for `glassware-begin[id]` / `glassware-end[id]` blocks with ID-based matching
- **Overlapping Regions**: HashMap-based tracking allows non-nested overlapping regions
- **Comprehensive Markdown Support**: All node types handled (headings, paragraphs, lists, tables, blockquotes, footnotes)
- **TypeScript Validation**: Single-line annotations must be followed by valid statements
- **Show Command**: `glassware show <id>` outputs annotation details as JSON
- **Enhanced Testing**: Fluent API test harness with 26 integration tests (100% pass rate)

**Key Technical Achievements**:
- Migrated from string-based IDs to type-safe `AnnotationId` and `NodeType`
- Changed attributes from `HashMap<String, String>` to `HashMap<String, Vec<String>>` for consistency
- Implemented O(1) region lookup using HashMap instead of O(n) stack-based matching
- Added comprehensive validation with clear error messages (invalid IDs, missing types, unmatched regions)
- Custom `Serialize` implementation for RFC-compliant JSON output
- Non-optional column tracking (all annotations have precise start/end columns)

**Test Coverage**:
- 26 integration tests covering all annotation types and error cases
- Rigorous region verification tests confirming exact line and column boundaries
- Tests for TypeScript (functions, classes, variables, multi-line regions, overlapping regions)
- Tests for Markdown (headings, paragraphs, lists, tables, blockquotes, footnotes)
- Comprehensive error case coverage (duplicate IDs, unmatched regions, invalid references)

### Phase 4 Complete ✓

**Goal**: Implement the `glassware diff` command that shows changes to requirements between commits.

**Delivers**: Working diff command that shows new/deleted/changed requirements with both text and JSON output formats.

All tasks completed. The `glassware` CLI now has:
- **Git Operations Module**: Safe extraction of files from commits using `git archive` with automatic temp directory cleanup
- **Graph Diffing**: Efficient comparison of requirement graphs with categorization of changes
- **Diff Command**: `glassware diff <commitish>` compares current state against any commit, branch, or tag
- **Dual Output Formats**: Human-readable text output and structured JSON output (`--format=json`)
- **Smart Change Detection**: Identifies new, deleted, and changed requirements by comparing IDs, types, attributes, and locations
- **Relative Path Comparison**: File paths compared as relative to their repository roots for accurate diff detection
- **Comprehensive Testing**: Fluent test API with JSON-based assertions for precise validation

**Key Technical Achievements**:
- Git operations use `tempfile::TempDir` for safe automatic cleanup
- Diff algorithm uses HashSet-based lookups for O(1) performance
- Path comparison strips repository roots to handle different extraction locations
- Line-based changes detected (columns ignored to avoid formatting noise)
- Exit code semantics: text mode exits 1 on changes (CI-friendly), JSON mode exits 0 on success
- JSON output includes full annotation details plus summary statistics

**JSON Output Format**:
- `comparing`: Metadata about what's being compared (from/to)
- `new_requirements`, `deleted_requirements`, `unchanged_requirements`: Full annotation arrays
- `changed_requirements`: Array of old/new pairs showing what changed
- `summary`: Statistics (new_count, deleted_count, changed_count, unchanged_count)

**Test Infrastructure**:
- 6 integration tests for diff functionality using JSON parsing
- Test helpers with fluent assertion API (`assert_new_count()`, `assert_has_new_requirement()`, etc.)
- Coverage includes: new requirements, deleted requirements, changed requirements, unchanged verification, invalid commitish, no changes
- Tests validate both JSON structure and summary statistics for consistency

**Implementation Details**:
- `src/git/mod.rs`: Extract commits using `git archive`, validate commitish with `git rev-parse`
- `src/graph/diff.rs`: `GraphDiff` struct with change categorization, `compute_diff()` algorithm, JSON serialization types (internal `pub(crate)`)
- `src/cli/diff.rs`: Command handler with format-based output (text vs JSON), proper exit codes
- Tests use `serde_json::Value` for assertions, keeping serialization types internal to crate

### Phase 5 Complete ✓

**Goal**: Extend the diff command to show which code changes relate to which requirements.

**Delivers**: Enhanced diff command that maps code changes to requirements, showing which requirements are affected by code modifications.

All tasks completed. The `glassware` CLI now has:
- **Unified Diff Parsing**: Extracts and parses git diff output into structured hunks with line ranges
- **Code Change Mapping**: Maps diff hunks to implementation annotations using line overlap algorithm
- **Orphaned Change Tracking**: Identifies code changes not linked to any requirement
- **Enhanced Text Output**: Displays requirements with code changes, showing affected implementations and hunk statistics
- **Complete JSON Output**: Extended JSON format includes full code change mapping per RFC Appendix C
- **Comprehensive Testing**: 5 diff parser tests + 4 change mapping tests (all passing)

**Key Technical Achievements**:
- `get_unified_diff()` and `parse_unified_diff()` parse git's unified diff format
- Line overlap algorithm: `hunk.new_start <= impl.end_line && hunk.new_start + hunk.new_count >= impl.start_line`
- HashMap-based requirement grouping for O(1) lookups
- JSON serialization types for hunks, implementation changes, requirement changes, and orphaned changes
- `change_mapping_to_json()` converts change mapping to RFC-compliant JSON structure

**Implementation Details**:
- `src/git/diff_parser.rs`: Parse unified diff format into `FileDiff` and `DiffHunk` structures
- `src/graph/change_mapping.rs`: Map hunks to implementations and trace to requirements
- `src/graph/diff.rs`: JSON serialization types and conversion functions
- `src/cli/diff.rs`: Integrated change mapping into both text and JSON output
- Text output shows requirements with code changes, hunks per implementation, and orphaned changes
- JSON output includes complete `code_changes` field with requirement_changes and orphaned_changes arrays

**Test Coverage**:
- Diff parser: simple diff, multiple hunks, multiple files, empty diff, hunk with context (5 tests)
- Change mapping: simple overlap, no overlap, multiple implementations, multiple requirements (4 tests)
- All 17 unit tests passing

### Phase 5 Complete ✓

**Goal**: Extend the diff command to show which code changes relate to which requirements.

**Delivers**: Enhanced diff command that maps code changes to requirements, showing which requirements are affected by code modifications.

All tasks completed. The `glassware diff` command now includes:
- **Unified Diff Parsing**: Extracts and parses git diff output into structured hunks with line ranges
- **Code Change Mapping**: Maps diff hunks to implementation annotations using line overlap algorithm
- **Changed Line Range Detection**: Only counts actual changed lines (additions), not context lines
- **Requirement Annotation Filtering**: Excludes hunks overlapping requirement annotations (already tracked separately)
- **Orphaned Change Tracking**: Identifies code changes not linked to any requirement
- **Enhanced Text Output**: Displays requirements with code changes, showing affected implementations and hunk statistics
- **Complete JSON Output**: Extended JSON format includes full code change mapping per RFC Appendix C
- **All 8 Integration Tests Passing**

**Key Technical Achievements:**
- `get_unified_diff()` and `parse_unified_diff()` parse git's unified diff format
- Multi-file diff parsing correctly saves hunks before file transitions
- `changed_line_range()` method distinguishes changed lines from context lines
- Line overlap algorithm: `changed_start <= impl.end_line && changed_end >= impl.start_line`
- `overlaps_with_requirements()` filters hunks at annotation level (not file type)
- Avoids duplicate tracking: requirement changes tracked separately, not as code changes
- HashMap-based requirement grouping for O(1) lookups
- JSON serialization types for hunks, implementation changes, requirement changes, and orphaned changes

**Implementation Details:**
- `src/git/diff_parser.rs`: Parse unified diff format into `FileDiff` and `DiffHunk` structures
  - `changed_line_range()` method returns only lines with '+' prefix (actual changes)
  - Fixed bug: Save current hunk before saving file in multi-file diffs
- `src/graph/change_mapping.rs`: Map hunks to implementations and trace to requirements
  - `overlaps_with_requirements()` checks if hunk overlaps with requirement annotations
  - Updated overlap check to use `changed_line_range()` instead of full hunk range
  - Works at annotation level, not file type level
- `src/graph/diff.rs`: JSON serialization types and conversion functions
- `src/cli/diff.rs`: Integrated change mapping into both text and JSON output

**Test Coverage:**
- Diff parser unit tests: simple diff, multiple hunks, multiple files, empty diff, hunk with context (5 tests)
- Change mapping unit tests: simple overlap, no overlap, multiple implementations, multiple requirements (4 tests)
- Integration tests: All 8 code change mapping tests passing (100% pass rate)
  - test_code_change_one_requirement
  - test_code_change_multiple_requirements
  - test_code_change_outside_implementation
  - test_code_change_with_multi_line_region
  - test_mixed_requirement_and_code_changes
  - test_multiple_implementations_one_requirement
  - test_one_implementation_multiple_requirements
  - test_orphaned_code_changes

**Bug Fixes Applied:**
1. Multi-file diff parsing: Save current hunk before transitioning to next file
2. Context line false positives: Use only changed lines for overlap detection
3. Requirement annotation filtering: Skip hunks that overlap with requirement annotations (already tracked in requirement diff)
4. Test helper bug: Populate `requirements` field in unit test annotations
5. Test setup: Add missing commit in test_mixed_requirement_and_code_changes

---

## Completed Phases (continued)

### Phase 6 Complete ✓

**Goal**: Replace hardcoded directory paths with recursive file scanning that respects `.gitignore` rules.

**Delivers**: Glassware works with any project structure without requiring specific directory layouts.

**Tasks**:

- [x] Update dependencies in Cargo.toml
  - [x] Replace `glob` with `ignore` crate
  - [x] Verify build succeeds with new dependency

- [x] Rewrite file scanner in `src/project/scanner.rs`
  - [x] Replace glob-based implementation with `ignore::WalkBuilder`
  - [x] Configure to start from project root
  - [x] Set up file type filtering for `*.md` and `*.ts` extensions
  - [x] Ensure `.gitignore` rules are automatically respected
  - [x] Remove hardcoded `design/*.md` and `src/**/*.ts` patterns

- [x] Verify existing tests still pass
  - [x] Run full test suite to ensure no regressions
  - [x] Fix any tests that assume specific directory structure

- [x] Add new integration tests for file discovery
  - [x] Test: Files found in various nested directories
  - [x] Test: `.gitignore` excludes directories (e.g., `node_modules`)
  - [x] Test: `.gitignore` excludes specific files
  - [x] Test: Nested `.gitignore` files are respected
  - [x] Test: Hidden directories (except `.git`) are handled appropriately

- [x] Update documentation
  - [x] Update any help text or error messages mentioning specific directories
  - [x] Verify README or other docs don't reference old directory structure

**Key Achievements:**
- **Flexible File Discovery**: Files discovered recursively from any location in the repository
- **Automatic .gitignore Support**: Respects all `.gitignore` files (root and nested) automatically
- **No Configuration Required**: Works with any project structure out of the box
- **Performance**: Efficiently skips ignored directories (e.g., `node_modules`) during traversal
- **Comprehensive Testing**: 5 new integration tests verify correct behavior with various .gitignore scenarios

**Technical Implementation:**
- Replaced `glob` crate with `ignore` crate (same library used by `ripgrep`)
- Updated `scan_markdown_files()` and `scan_typescript_files()` to use `WalkBuilder`
- Removed all hardcoded directory paths (`design/*.md`, `src/**/*.ts`, etc.)
- `WalkBuilder` configured with `git_ignore(true)` for automatic .gitignore handling
- Simplified error handling by removing glob-specific error types

**Test Coverage:**
- All 41 existing tests continue to pass (no regressions)
- 5 new integration tests added:
  - `test_files_in_nested_directories`: Verifies files found regardless of directory structure
  - `test_gitignore_excludes_directory`: Verifies entire directories can be excluded
  - `test_gitignore_excludes_specific_files`: Verifies file patterns can be excluded
  - `test_nested_gitignore_files`: Verifies nested .gitignore files are respected
  - `test_respects_git_excluded_files`: Verifies deeply nested files are found when not ignored
- Total: 46 integration tests, 100% pass rate

**Documentation Updates:**
- RFC 0001-mvp.md updated to reflect new file discovery strategy
- No breaking changes to existing functionality or output format
