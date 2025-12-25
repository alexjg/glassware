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

---

## Current Phase

### Phase 5: Code Change Mapping

**Goal**: Extend the diff command to show which code changes relate to which requirements.

**Delivers**: Enhanced diff command that maps code changes to requirements, showing which requirements are affected by code modifications.

---

#### Task 1: Implement Git Diff Parsing

**Objective**: Add functionality to get and parse unified diff output from git.

- [ ] Add `get_unified_diff(commitish: &str, project_root: &Path) -> Result<String, GitError>` to `src/git/mod.rs`
  - Run `git diff <commitish> --unified=3` to get diff output
  - Return the raw unified diff as a string
  - Handle errors (invalid commitish, git command failure)
- [ ] Create `src/git/diff_parser.rs` module for parsing unified diff format
- [ ] Define types to represent diff information:
  ```rust
  pub struct FileDiff {
      pub old_path: PathBuf,
      pub new_path: PathBuf,
      pub hunks: Vec<DiffHunk>,
  }

  pub struct DiffHunk {
      pub old_start: usize,
      pub old_count: usize,
      pub new_start: usize,
      pub new_count: usize,
      pub lines: Vec<String>,  // The actual diff lines for context
  }
  ```
- [ ] Implement `parse_unified_diff(diff_output: &str) -> Result<Vec<FileDiff>, ParseError>`
  - Parse file headers: `diff --git a/... b/...` and `+++ b/...`, `--- a/...`
  - Parse hunk headers: `@@ -old_start,old_count +new_start,new_count @@`
  - Extract line ranges for each hunk
  - Capture hunk content (lines starting with ` `, `+`, `-`)
- [ ] Write unit tests for diff parsing:
  - Test simple single-file diff
  - Test multi-file diff
  - Test multiple hunks in one file
  - Test edge cases (new files, deleted files, empty hunks)

**Notes**:
- Unified diff format is well-documented: https://www.gnu.org/software/diffutils/manual/html_node/Detailed-Unified.html
- File paths in diff output are relative to repository root
- Hunk line numbers are 1-indexed
- `old_count` or `new_count` might be 0 for pure additions/deletions
- We can ignore the actual diff content initially and just focus on line ranges

---

#### Task 2: Implement Change-to-Implementation Mapping

**Objective**: Match diff hunks to implementation annotations based on line overlap.

- [ ] Create `src/graph/change_mapping.rs` module
- [ ] Define types for mapping results:
  ```rust
  pub struct ChangeMapping {
      pub requirement_changes: HashMap<AnnotationId, RequirementChanges>,
      pub orphaned_changes: Vec<OrphanedChange>,
  }

  pub struct RequirementChanges {
      pub requirement: Annotation,
      pub implementations: Vec<ImplementationChange>,
  }

  pub struct ImplementationChange {
      pub implementation: Annotation,
      pub hunks: Vec<DiffHunk>,
  }

  pub struct OrphanedChange {
      pub file_path: PathBuf,
      pub hunk: DiffHunk,
  }
  ```
- [ ] Implement `map_changes_to_requirements(graph: &Graph, file_diffs: Vec<FileDiff>) -> ChangeMapping`
  - For each hunk, find implementations that overlap the changed line range
  - Use implementation's `location.start_line` and `location.end_line` to check overlap
  - Trace implementations to their requirements via the `requirements` attribute
  - Group hunks by requirement ID
  - Track hunks that don't overlap any implementation as "orphaned"
- [ ] Handle edge cases:
  - Multiple implementations affected by one hunk
  - One implementation affecting multiple requirements
  - Changes to files with no implementations
  - Overlapping implementation regions
- [ ] Write unit tests for change mapping:
  - Test simple case: one hunk overlaps one implementation
  - Test hunk overlapping multiple implementations
  - Test implementation with multiple requirements
  - Test orphaned changes (no implementation found)
  - Test boundary conditions (hunk ends at implementation start, etc.)

**Notes**:
- Line overlap check: `hunk.new_start <= impl.end_line && hunk.new_start + hunk.new_count >= impl.start_line`
- Use the new graph (current working tree) for implementation locations
- Orphaned changes are still valuable - they show code changes not linked to requirements
- Consider showing orphaned changes separately in output

---

#### Task 3: Enhance Diff Command Output

**Objective**: Update diff command to show code changes grouped by requirement.

- [ ] Update `src/cli/diff.rs` to integrate change mapping
- [ ] Modify `run_diff_command()` to:
  - Get unified diff from git
  - Parse diff into hunks
  - Map changes to requirements
  - Display both requirement changes AND code changes
- [ ] Implement text output format for change mapping:
  - Show requirements that have code changes
  - Under each requirement, show affected implementations
  - Under each implementation, show the relevant hunks
  - Show orphaned changes in a separate section
- [ ] Implement JSON output format for change mapping:
  - Extend `DiffJson` to include change mapping information
  - Add fields for requirement_changes and orphaned_changes
  - Ensure all data is serializable
- [ ] Consider output formatting options:
  - Should we show full diff content or just summaries?
  - Color coding for additions/deletions
  - Indentation to show hierarchy (requirement → implementation → hunk)

**Notes**:
- Text output example structure:
  ```
  Requirements with Code Changes:

  req-1: User Authentication
    impl-a at src/auth.ts:10-25
      @@ -10,5 +10,7 @@ (2 lines changed)

  Orphaned Changes (not linked to requirements):
    src/utils.ts:50-55
      @@ -50,3 +50,3 @@ (1 line changed)
  ```
- Keep the existing requirement-only diff output
- Add the code change mapping as an additional section
- JSON format should be comprehensive for programmatic use

---

#### Task 4: Update RFC Documentation

**Objective**: Document the enhanced diff command behavior.

- [ ] Update `rfcs/0001-mvp.md` to document code change mapping
- [ ] Add specification for how code changes are grouped by requirement
- [ ] Document the text output format
- [ ] Document the JSON output format extensions
- [ ] Add examples showing typical output

**Notes**:
- This is a significant enhancement to the diff command
- Should document the orphaned changes feature
- Explain the line overlap algorithm for transparency

---

#### Task 5: Write Integration Tests for Change Mapping

**Objective**: Comprehensive test coverage for code change mapping.

- [ ] Extend test helpers in `tests/integration_test.rs`:
  - Add method to modify file content and create commits
  - Add assertions for change mapping JSON output
- [ ] Test code changes affecting one requirement:
  - Create requirement and linked implementation
  - Modify the implementation code
  - Verify diff shows code change mapped to requirement
- [ ] Test code changes affecting multiple requirements:
  - Create multiple requirements with implementations in same file
  - Make changes affecting both
  - Verify both requirements shown in output
- [ ] Test orphaned code changes:
  - Make changes to code without glassware annotations
  - Verify shown in orphaned changes section
- [ ] Test mixed changes:
  - Combination of requirement changes + code changes
  - New requirements + modified implementations
  - Verify all changes captured correctly
- [ ] Test edge cases:
  - Changes to file with no annotations
  - Changes outside any implementation region
  - Implementation spanning multiple hunks
  - Hunk overlapping multiple implementations

**Notes**:
- Use the fluent test API established in Phase 4
- JSON output makes precise assertions easier
- Test both text and JSON output formats
- Verify the mapping is accurate, not just present

---

### Phase 5 Completion Checklist

Once all tasks above are marked complete:
- [ ] Git diff parsing works correctly
- [ ] Unified diff format parsed into file diffs and hunks
- [ ] Hunks correctly mapped to implementations
- [ ] Implementations traced to requirements
- [ ] Text output shows changes grouped by requirement
- [ ] JSON output includes change mapping data
- [ ] Orphaned changes properly identified and displayed
- [ ] RFC documentation updated
- [ ] Integration tests verify end-to-end functionality
- [ ] All tests pass (unit + integration)

