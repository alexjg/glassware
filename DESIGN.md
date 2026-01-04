# Glassware Design

Under the hood, Glassware is a tool for building a graph database as an overlay on the source code in a directory and then querying that graph database. The graph is built by annotating source code files directly using comments.

## Principles

There are a few key principles which inform the design of Glassware:

* Formality on demand - you should be able to match the amount of work you put into annotations to the level of formality you are working at. A tiny side project with a 20 line README.md doesn't need a requirements document and a specification document
* Be where the user is - we should work with existing tools, resist the temptation to build a whole new world
* Focus on change management - every part of Glassware should be focused around making it easy to review code

## Overview

Glassware is conceptually simple. It scans all the source code in a directory identifying glassware annotations and builds a graph of these annotations, then it exposes functionality to query that graph.

What exactly is "source code" and how are annotations within source code identified? Different languages have different conventions and syntax structures, so Glassware has adapters for each different language that it understands. A JavaScript adapter for example, will see text like this:

```javascript
// glassware[type="implementation", id="<some id>", requirements="requirement-1"]
function doTheThing() {
    console.log("we're doing it")
}
```

as an annotation which annotates the entire function starting at the "f" of function and ending at the closing "}".

Even once we've defined these mechanical features, there are project specific configuration to take account of. Which files are we actually interested in scanning? What kinds of annotation are there? What kinds of queries are we interested in? These are all question answererd by a configuration file in the root of the project directory.

Finally, a core objective of Glassware is to make it easy to review code. This means that we want to be able to identify how the annotation graph has changed when the source code has changed. The granularity of change can be anything from a single character insertion (such as in a language server, or a live collaboration environment) up to the diff between a long running fork. Thus, Glassware is architected as an incrementally maintained graph database.

## Current Implementation (MVP)

The MVP implementation, described in `rfcs/0001-mvp.md`, focuses on linking requirements in markdown files to implementations in TypeScript files. Notably, the current implementation is much less flexible than the design described in the overview. There is no configuration file, we just scan all markdown and TypeScript files. There are two hard coded node types (requirement and implementation) and edges are inferred from an "implements" attribute. The bones are there though.

### Graph Database Foundation

At its core, the implementation treats annotations as nodes in a graph. Each annotation has an ID, a type (like "requirement" or "implementation"), a precise source location (file path, line and column ranges), and arbitrary attributes stored as key-value pairs. Edges between nodes are represented as attributes—an implementation node has a `requirements` attribute listing the requirement IDs it implements. This design is deliberately general: while the MVP has only two node types and one edge type, the underlying model supports arbitrary node types and edge relationships, setting the foundation for a full graph database.

The graph itself is built in three validation passes. First, all annotations are collected and checked for duplicate IDs. Second, edges are constructed from implementations to requirements based on the `requirements` attribute. Third, the graph validates that every referenced requirement actually exists. This careful validation catches common errors early—trying to implement a non-existent requirement, or accidentally using the same ID twice—and provides clear error messages pointing to the exact file and line number.

### Language Adapters

Different languages need different parsing strategies. The implementation uses dedicated parser modules for each supported language, all producing the same annotation data structure. For markdown, the parser leverages the `markdown` crate to build an AST, then walks the tree looking for `<glassware>` HTML entities. Each entity attaches to its enclosing block element—a heading, paragraph, list item, table cell, or blockquote. This approach feels natural in markdown, where the annotation becomes part of the documentation itself.

TypeScript requires a different approach. The implementation uses the `oxc` parser to build a TypeScript AST, then searches for comment patterns. Single-line annotations (`// glassware[...]`) attach to the statement immediately following the comment. Multi-line regions use `glassware-begin` and `glassware-end` markers with explicit IDs, allowing regions to overlap without nesting. The TypeScript parser validates that annotations are properly paired and that single-line annotations actually precede a statement.

This separation of concerns—each language has its own parser that understands its idioms—makes the system extensible. Adding support for Rust or Python means writing a new parser module that extracts annotations in a language-appropriate way, while the graph construction and querying logic remains unchanged.

### File Discovery

Rather than requiring configuration files to specify which directories to scan, we use the `ignore` crate to walk the file tree while respecting `.gitignore` files.

The project boundary is similarly determined by convention: Glassware searches upward from the current directory until it finds a `.git` directory, establishing the project root. This assumption is expedient and will probably be replaced by an explicit configuration file in future versions, but it works well for the MVP.

### Change Tracking Through Git

In order to answer the question "what changed?" during code review the implementation takes advantage of git's existing infrastructure rather than building parallel change tracking. To compare the current state against a historical commit, Glassware uses `git archive` to extract the old commit's files into a temporary directory, builds annotation graphs from both states, and computes the diff. This is inefficient, we copy everything and build an entirely new graph from scratch, but it is robust and simple to implement. If/when this becomes a performance problem we can move to an incremental graph maintenance model.

The diff algorithm categorizes annotations as new (present only in the new graph), deleted (present only in the old graph), changed (same ID but different location or attributes), or unchanged. This captures changes at the annotation level—a requirement that moved to a different file or line, or whose text changed, shows up as "changed" even if its ID stayed the same.

Beyond annotation-level changes, the implementation maps code changes to requirements by parsing `git diff` output. Each hunk in the unified diff format has a line range. The implementation finds implementations whose line ranges overlap the hunk, then traces those implementations to their requirements. This reveals which requirements were affected by code changes, even when the requirements themselves didn't change. Code changes that don't overlap any implementation annotation are tracked separately as "orphaned changes," highlighting code modifications not linked to any requirement.

### Relationship to the General Graph Database Vision

While the MVP hardcodes a specific schema—two node types, one edge type, two file types—the implementation was designed with generalization in mind. The annotation data structure already supports arbitrary types and attributes. Adding new node types (like "test", "design", "risk") or new edge types (like "depends-on", "related-to", "supersedes") requires no changes to the graph construction or querying logic, only to validation rules and parsers.

Similarly, the parser architecture is deliberately pluggable. Each language parser is a separate module implementing the same interface: take a file path, return a list of annotations or an error. The graph layer never sees the original source code, only the extracted annotations. This separation means supporting a new language is purely additive.

The current implementation rebuilds graphs from scratch on each invocation, but the architecture supports incremental updates. Annotations include precise source locations down to the line and column. The diff algorithm already identifies which annotations changed. Future work can build on this to maintain the graph incrementally as files change, whether through file-watching in a CLI tool or through a language server protocol implementation.

Configuration is the last piece. The MVP hardcodes which node types exist and what validation rules apply. A future version would move this to a configuration file, allowing projects to define their own annotation schemas. A simple project might stick with requirements and implementations. A larger project might add node types for architectural decisions, security considerations, test coverage, performance requirements—whatever matches their level of formality. This is "formality on demand" in practice.

### Testing Strategy

The test suite is built around a fluent API that constructs isolated test environments. Each test creates a temporary git repository, populates it with files, runs the Glassware binary, and makes assertions about the output. The key design principle is that test should operate the external API which is in this case the command line interface of the compiled binary. This makes tests very robus to refactoring.
