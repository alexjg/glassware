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
- [ ] Update `Cargo.toml` edition to "2021"
- [ ] Add `clap = { version = "4", features = ["derive"] }`
- [ ] Add `markdown = "1.0"`
- [ ] Add `thiserror = "1.0"`
- [ ] Add `anyhow = "1.0"`
- [ ] Add `glob = "0.3"`
- [ ] Run `cargo check` to verify dependencies resolve

**Notes:**

### Task 1.2: Module Structure (Minimal)
- [ ] Create `src/cli/mod.rs`
- [ ] Create `src/cli/output.rs`
- [ ] Create `src/project/mod.rs`
- [ ] Create `src/annotation/mod.rs`
- [ ] Create `src/annotation/location.rs`
- [ ] Create `src/parser/mod.rs`
- [ ] Create `src/parser/markdown.rs`
- [ ] Update `src/main.rs` to declare these modules (cli, project, annotation, parser)
- [ ] Add empty `pub mod` declarations in parent modules as needed
- [ ] Run `cargo check` to verify module structure

**Notes:**

### Task 1.3: Annotation Model (Minimal)
- [ ] In `src/annotation/location.rs`: define `SourceLocation` struct
- [ ] Fields: `file_path: PathBuf`, `start_line: usize`, `end_line: usize`
- [ ] Derive `Debug, Clone`
- [ ] In `src/annotation/mod.rs`: define `Annotation` struct
- [ ] Fields: `id: String`, `node_type: String`, `location: SourceLocation`
- [ ] Derive `Debug, Clone`
- [ ] Re-export `SourceLocation` from annotation module
- [ ] Run `cargo check`

**Notes:**

### Task 1.4: Project Root Discovery
- [ ] In `src/project/mod.rs`: import thiserror
- [ ] Define `ProjectError` enum with `#[derive(thiserror::Error, Debug)]`
- [ ] Add variant: `GitDirNotFound` with appropriate error message
- [ ] Implement `pub fn find_project_root() -> Result<PathBuf, ProjectError>`
- [ ] Use `std::env::current_dir()` as starting point
- [ ] Loop: check for `.git` subdirectory, move to parent if not found
- [ ] Return path when `.git` is found
- [ ] Return `GitDirNotFound` error if we reach root without finding `.git`
- [ ] Add doc comment
- [ ] Run `cargo check`

**Notes:**

### Task 1.5: Markdown Parser (Simple)
- [ ] In `src/parser/mod.rs`: define common error types
- [ ] Create `ParserError` enum with variants for malformed syntax, invalid UUID, etc.
- [ ] In `src/parser/markdown.rs`: implement parsing function
- [ ] Signature: `pub fn parse_markdown_file(path: &Path) -> Result<Vec<Annotation>>`
- [ ] Read file to string
- [ ] Use regex or simple string matching to find `<glassware type="requirement" id="..." />`
- [ ] For each match: extract `id` attribute value
- [ ] Validate ID is non-empty (basic validation for now)
- [ ] Create `Annotation` with `node_type = "requirement"`, the extracted id, and location (file path + line number)
- [ ] Return Vec of all found annotations
- [ ] Add error handling for IO errors and parse errors
- [ ] Run `cargo check`

**Notes:**

### Task 1.6: File Scanner (Markdown Only)
- [ ] In `src/project/mod.rs`: implement `pub fn scan_markdown_files(root: &Path) -> Result<Vec<Annotation>>`
- [ ] Use `glob` crate to find files matching `design/*.md` relative to root
- [ ] For each markdown file found: call `parse_markdown_file`
- [ ] Collect all annotations into a single Vec
- [ ] Return error if any file fails to parse
- [ ] Add doc comment
- [ ] Run `cargo check`

**Notes:**

### Task 1.7: CLI Structure
- [ ] In `src/cli/mod.rs`: import clap
- [ ] Define `Cli` struct with `#[derive(Parser)]`
- [ ] Add command field (for now, just support the default case, no subcommands yet)
- [ ] Implement `pub fn run_default_command(root: &Path) -> anyhow::Result<i32>`
- [ ] Call `scan_markdown_files(root)`
- [ ] Filter annotations where `node_type == "requirement"`
- [ ] Count requirements
- [ ] Call output function (to be implemented next)
- [ ] Return `Ok(0)`
- [ ] In `src/cli/output.rs`: implement `pub fn display_requirements(annotations: &[Annotation])`
- [ ] Print "Found N requirements"
- [ ] For each requirement: print "  - <id> (<file>:<line>)"
- [ ] Run `cargo check`

**Notes:**

### Task 1.8: Main Entry Point
- [ ] In `src/main.rs`: import necessary types
- [ ] Parse CLI args using `Cli::parse()`
- [ ] Call `find_project_root()`, handle error by printing to stderr and exiting with code 1
- [ ] Call `run_default_command(&root)`, handle error similarly
- [ ] Exit with the return code from the command
- [ ] Run `cargo build`
- [ ] Test: `cargo run -- --help` (should show help)
- [ ] Test: `cargo run` (should find .git and run, even if no requirements found yet)

**Notes:**

### Task 1.9: Integration Test
- [ ] Create `tests/` directory
- [ ] Create `tests/integration_test.rs`
- [ ] Write test: `test_list_requirements_from_markdown`
- [ ] Use `tempfile` to create temporary directory
- [ ] Create test markdown file with glassware annotations
- [ ] Initialize as git repo (to satisfy project root requirement)
- [ ] Run the glassware binary as a subprocess (use `std::process::Command`)
- [ ] Verify output contains expected requirements
- [ ] Run `cargo test`

**Notes:**

