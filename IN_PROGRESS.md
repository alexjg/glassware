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

---

## Current Phase

### Phase 4: Diff Command - Basic Structure

**Goal**: Implement the `glassware diff` command that shows changes to requirements between commits.

**Delivers**: Working diff command that shows new/deleted/changed requirements.

---

#### Task 1: Add Dependencies

**Objective**: Add necessary dependencies for temporary directory management.

- [ ] Add `tempfile` crate to Cargo.toml for temporary directory management
- [ ] Verify dependency compiles

**Notes**:
- We'll shell out to `git` commands instead of using git2 library
- `tempfile` provides safe creation and cleanup of temporary directories
- Git is already required (we use it to find project root)

---

#### Task 2: Implement Git Operations Module

**Objective**: Create utilities for extracting files from commits using git commands.

- [ ] Create `src/git/mod.rs` module
- [ ] Implement `extract_commit_to_temp(commitish: &str, project_root: &Path) -> Result<TempDir, GitError>`
  - Create temporary directory using `tempfile::TempDir::new()`
  - Run `git archive <commitish> | tar -x -C <temp_path>` to extract files
  - Return TempDir (will auto-cleanup on drop)
- [ ] Implement `validate_commitish(commitish: &str, project_root: &Path) -> Result<(), GitError>`
  - Run `git rev-parse --verify <commitish>` to validate
  - Return error if commitish is invalid
- [ ] Define `GitError` enum for git operation failures:
  - Invalid commitish
  - Git command failed (with stderr output)
  - Git not installed
  - Archive extraction failed
- [ ] Add error handling and helpful error messages
- [ ] Write unit/integration tests for git operations

**Notes**:
- Use `std::process::Command` to run git commands
- `git archive` extracts files without git metadata - perfect for read-only access
- No state left in original repo if we crash (completely safe)
- Pipe archive output directly to tar for extraction
- Alternative: use `git archive --format=tar` and extract manually if piping is problematic
- Handle git command output (stdout/stderr) for error messages
- Test with various commitish formats: hashes, branches, HEAD~N, tags
- Extracted directory won't be a git repo (no .git directory), which is fine

---

#### Task 3: Implement Graph Diffing Logic

**Objective**: Create diffing logic to compare two graphs and detect changes.

- [ ] Create `src/graph/diff.rs` module
- [ ] Define `GraphDiff` struct to hold categorized changes:
  ```rust
  pub struct GraphDiff {
      pub new_requirements: Vec<Annotation>,
      pub deleted_requirements: Vec<Annotation>,
      pub changed_requirements: Vec<(Annotation, Annotation)>, // (old, new)
      pub unchanged_requirements: Vec<Annotation>,
  }
  ```
- [ ] Implement `compute_diff(old_graph: &Graph, new_graph: &Graph) -> GraphDiff`
  - Compare requirements by ID
  - Detect new requirements (in new but not in old)
  - Detect deleted requirements (in old but not in new)
  - Detect changed requirements (same ID but different attributes or location)
  - Track unchanged requirements
- [ ] Define what constitutes a "change":
  - Different node_type
  - Different attributes
  - Different location (file path or line range)
- [ ] Write unit tests for diff logic with various scenarios

**Notes**:
- Use HashSet for efficient lookups by ID
- Consider whether location changes should count as requirement changes
- May want to track both "semantic" changes (attributes) and "location" changes separately

---

#### Task 4: Implement Diff Command

**Objective**: Add `glassware diff <commitish>` command to CLI.

- [ ] Add `Diff { commitish: String }` variant to `Commands` enum in `src/cli/mod.rs`
- [ ] Implement `run_diff_command(commitish: &str)` in new `src/cli/diff.rs`:
  - Find project root
  - Build graph for current state
  - Checkout specified commit to temp directory
  - Build graph for commit state (scanning temp directory)
  - Compute diff between graphs
  - Format and display results
- [ ] Implement diff output formatting:
  - Show summary: "N new, M deleted, K changed requirements"
  - List new requirements with file:line
  - List deleted requirements with file:line
  - List changed requirements showing what changed
- [ ] Add error handling:
  - Invalid commitish
  - Repository not found
  - Parse errors in either version
- [ ] Update main.rs to route diff command

**Notes**:
- Use colored output to highlight additions (green) and deletions (red)
- Consider showing before/after for changed requirements
- Handle case where old commit doesn't have glassware annotations

---

#### Task 5: Write Integration Tests for Diff Command

**Objective**: Comprehensive test coverage for diff functionality.

- [ ] Create test helper to set up git repositories with commits
- [ ] Test new requirements:
  - Commit without requirement
  - Commit adds requirement
  - Verify diff shows it as new
- [ ] Test deleted requirements:
  - Commit with requirement
  - Commit removes requirement
  - Verify diff shows it as deleted
- [ ] Test changed requirements:
  - Commit with requirement
  - Commit modifies requirement attributes
  - Verify diff shows it as changed
- [ ] Test unchanged requirements:
  - Requirements that exist in both versions
  - Verify they're not shown in diff (or shown as unchanged)
- [ ] Test error cases:
  - Invalid commitish
  - Not in git repository
  - Parse errors in old version
- [ ] Test various commitish formats:
  - Commit hash
  - Branch name
  - HEAD~N
  - Tags

**Notes**:
- Use `Command::new("git")` in tests to create test repos
- May need to configure git user for commits in tests
- Test with both markdown and TypeScript changes

---

#### Task 6: Add Diff Command to Help and Documentation

**Objective**: Document the diff command for users.

- [ ] Update CLI help text to include diff command
- [ ] Add examples of diff usage
- [ ] Update RFC if necessary to document diff command behavior
- [ ] Consider adding `--format` option for different output styles (for future)

**Notes**:
- Help should show commitish syntax
- Examples: `glassware diff HEAD~1`, `glassware diff main`, `glassware diff abc123`

---

### Phase 4 Completion Checklist

Once all tasks above are marked complete:
- [ ] All integration tests pass
- [ ] Diff command works with commit hashes, branches, and HEAD~N syntax
- [ ] New, deleted, and changed requirements are correctly identified
- [ ] Clear output formatting shows what changed
- [ ] Error messages are helpful for invalid commits
- [ ] Git operations use temporary directories safely
- [ ] Ready to move to Phase 5 (code change mapping)

