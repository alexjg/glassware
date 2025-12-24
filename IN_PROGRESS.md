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

## Phase 1: Minimal CLI that Lists Requirements from Markdown

The goal of this phase is to build just enough infrastructure to scan markdown files for requirement annotations and display them. This establishes the core workflow and lets us write our first integration test. At the end of this phase we'll have a working `glassware` command.

### Task 1.1: Project Setup and Dependencies
- [x] Update `Cargo.toml` edition to "2021"
- [x] Add `clap = { version = "4", features = ["derive"] }`
- [x] Add `markdown = "1.0"`
- [x] Add `thiserror = "1.0"`
- [x] Add `anyhow = "1.0"`
- [x] Add `glob = "0.3"`
- [x] Run `cargo check` to verify dependencies resolve

**Notes:** Kept edition as "2024" (now stable). Added `regex = "1"` for parsing.

### Task 1.2: Module Structure (Minimal)
- [x] Create `src/cli/mod.rs`
- [x] Create `src/cli/output.rs`
- [x] Create `src/project/mod.rs`
- [x] Create `src/annotation/mod.rs`
- [x] Create `src/annotation/location.rs`
- [x] Create `src/parser/mod.rs`
- [x] Create `src/parser/markdown.rs`
- [x] Update `src/main.rs` to declare these modules (cli, project, annotation, parser)
- [x] Add empty `pub mod` declarations in parent modules as needed
- [x] Run `cargo check` to verify module structure

**Notes:** All modules created with full implementation.

### Task 1.3: Annotation Model (Minimal)
- [x] In `src/annotation/location.rs`: define `SourceLocation` struct
- [x] Fields: `file_path: PathBuf`, `start_line: usize`, `end_line: usize`
- [x] Derive `Debug, Clone`
- [x] In `src/annotation/mod.rs`: define `Annotation` struct
- [x] Fields: `id: String`, `node_type: String`, `location: SourceLocation`
- [x] Derive `Debug, Clone`
- [x] Re-export `SourceLocation` from annotation module
- [x] Run `cargo check`

**Notes:** Complete.

### Task 1.4: Project Root Discovery
- [x] In `src/project/mod.rs`: import thiserror
- [x] Define `ProjectError` enum with `#[derive(thiserror::Error, Debug)]`
- [x] Add variant: `GitDirNotFound` with appropriate error message
- [x] Implement `pub fn find_project_root() -> Result<PathBuf, ProjectError>`
- [x] Use `std::env::current_dir()` as starting point
- [x] Loop: check for `.git` subdirectory, move to parent if not found
- [x] Return path when `.git` is found
- [x] Return `GitDirNotFound` error if we reach root without finding `.git`
- [x] Add doc comment
- [x] Run `cargo check`

**Notes:** Also added CurrentDirError, GlobError, PatternError variants for complete error handling.

### Task 1.5: Markdown Parser (Simple)
- [x] In `src/parser/mod.rs`: define common error types
- [x] Create `ParserError` enum with variants for malformed syntax, invalid UUID, etc.
- [x] In `src/parser/markdown.rs`: implement parsing function
- [x] Signature: `pub fn parse_markdown_file(path: &Path) -> Result<Vec<Annotation>>`
- [x] Read file to string
- [x] Use regex or simple string matching to find `<glassware type="requirement" id="..." />`
- [x] For each match: extract `id` attribute value
- [x] Validate ID is non-empty (basic validation for now)
- [x] Create `Annotation` with `node_type = "requirement"`, the extracted id, and location (file path + line number)
- [x] Return Vec of all found annotations
- [x] Add error handling for IO errors and parse errors
- [x] Run `cargo check`

**Notes:** Used regex crate. Handles both `type="..." id="..."` and `id="..." type="..."` orderings.

### Task 1.6: File Scanner (Markdown Only)
- [x] In `src/project/mod.rs`: implement `pub fn scan_markdown_files(root: &Path) -> Result<Vec<Annotation>>`
- [x] Use `glob` crate to find files matching `design/*.md` relative to root
- [x] For each markdown file found: call `parse_markdown_file`
- [x] Collect all annotations into a single Vec
- [x] Return error if any file fails to parse
- [x] Add doc comment
- [x] Run `cargo check`

**Notes:** Complete.

### Task 1.7: CLI Structure
- [x] In `src/cli/mod.rs`: import clap
- [x] Define `Cli` struct with `#[derive(Parser)]`
- [x] Add command field (for now, just support the default case, no subcommands yet)
- [x] Implement `pub fn run_default_command(root: &Path) -> anyhow::Result<i32>`
- [x] Call `scan_markdown_files(root)`
- [x] Filter annotations where `node_type == "requirement"`
- [x] Count requirements
- [x] Call output function (to be implemented next)
- [x] Return `Ok(0)`
- [x] In `src/cli/output.rs`: implement `pub fn display_requirements(annotations: &[Annotation])`
- [x] Print "Found N requirements"
- [x] For each requirement: print "  - <id> (<file>:<line>)"
- [x] Run `cargo check`

**Notes:** Complete.

### Task 1.8: Main Entry Point
- [x] In `src/main.rs`: import necessary types
- [x] Parse CLI args using `Cli::parse()`
- [x] Call `find_project_root()`, handle error by printing to stderr and exiting with code 1
- [x] Call `run_default_command(&root)`, handle error similarly
- [x] Exit with the return code from the command
- [x] Run `cargo build`
- [x] Test: `cargo run -- --help` (should show help)
- [x] Test: `cargo run` (should find .git and run, even if no requirements found yet)

**Notes:** Complete. CLI shows help and lists requirements from design/*.md.

### Task 1.9: Integration Test
- [x] Create `tests/` directory
- [x] Create `tests/integration_test.rs`
- [x] Write test: `test_list_requirements_from_markdown`
- [x] Use `tempfile` to create temporary directory
- [x] Create test markdown file with glassware annotations
- [x] Initialize as git repo (to satisfy project root requirement)
- [x] Run the glassware binary as a subprocess (use `std::process::Command`)
- [x] Verify output contains expected requirements
- [x] Run `cargo test`

**Notes:** Added 3 tests: `test_list_requirements_from_markdown`, `test_no_requirements_found`, `test_error_when_not_in_git_repo`. All passing.

---

## Phase 1 Complete ✓

All tasks completed. The `glassware` CLI can now:
- Find the project root by locating `.git`
- Scan `design/*.md` files for requirement annotations
- Display found requirements with file:line locations
- Fail gracefully when not in a git repository

---

## Phase 2: Add Implementation Tracking from TypeScript

### Task 2.1: Add TypeScript Dependencies
- [x] Add `oxc_parser`, `oxc_ast`, `oxc_span`, `oxc_allocator` to Cargo.toml
- [x] Run `cargo check` to verify dependencies resolve

**Notes:** Added oxc version 0.56.

### Task 2.2: Extend Annotation Model
- [x] Add `attributes: HashMap<String, String>` to `Annotation`
- [x] Add `requirements: Vec<String>` to `Annotation`
- [x] Update markdown parser to include new fields

**Notes:** Complete.

### Task 2.3: TypeScript Parser
- [x] Create `src/parser/typescript.rs`
- [x] Implement `parse_typescript_file()` function
- [x] Parse `// glassware[type=implementation, id=..., requirements=...]` comments
- [x] Extract attributes using regex and string parsing

**Notes:** Uses regex to find glassware comments, parses key=value pairs.

### Task 2.4: Extend File Scanner
- [x] Add `scan_typescript_files()` to scan `src/**/*.ts`
- [x] Add `scan_all_files()` to scan both markdown and TypeScript

**Notes:** Complete.

### Task 2.5: Graph Model
- [x] Create `src/graph/mod.rs`
- [x] Implement `Graph` struct with nodes indexed by ID
- [x] Track edges from implementations to requirements
- [x] Track which requirements are implemented
- [x] Validate for duplicate IDs
- [x] Validate that referenced requirements exist

**Notes:** Graph validates on build, returns errors for duplicates and missing references.

### Task 2.6: Graph Queries
- [x] Implement `requirements()` - get all requirements
- [x] Implement `implementations()` - get all implementations
- [x] Implement `unimplemented_requirements()` - requirements with no implementations

**Notes:** Complete.

### Task 2.7: Enhanced CLI Output
- [x] Update `display_status()` to show totals and unimplemented list
- [x] Exit with code 1 if any requirements are unimplemented
- [x] Exit with code 0 if all requirements are implemented

**Notes:** Complete.

### Task 2.8: Integration Tests
- [x] Test implementation links to requirement
- [x] Test unimplemented requirements exit code 1
- [x] Test partial implementation
- [x] Test error on missing requirement reference

**Notes:** 7 integration tests, all passing.

---

## Phase 2 Complete ✓

All tasks completed. The `glassware` CLI can now:
- Parse TypeScript files for `// glassware[...]` implementation annotations
- Build a graph linking implementations to requirements
- Show which requirements are implemented vs unimplemented
- Exit with code 1 if any requirements are unimplemented
- Error if an implementation references a non-existent requirement

