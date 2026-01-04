# Glassware

> Software you can see through

Glassware is an experimental tool for understanding software projects by linking prose documents describing the requirements and specifications of the software, with the actual code which implements and tests those requirements.

## Conceptual Overview

Codebases are often difficult to understand because there are a huge number of implicit relationships between different parts of the text which can only really be understood by reference to existing conventions and by reading the text in detail. You may be familiar with the kinds of questions this raises as you're reading through the code. "Where are the tests for this function?", "why do we close and reopen this file here?", "why is this data type called *Reader"?

The hypothesis behind Glassware is that if we make these relationships explicit by allowing us to label chunks of text in one file as having some kind of relationship to text in another file then we can make it much easier to understand source code. In the example below we label part of the project README as "requirements" and another part of the source code as "implementation". Having created these relationships we can do things like query for requirements without implementation, or code without a requirement.

Exactly what the relationships between different pieces of prose in the project are will be different for different projects, the idea of glassware is to make it easy to build a database of these relationships in source code repositories and then query this database.

## An example

Let's say you're working on a task tracking app. This is a small project so you've written an informal requirements document in README.md:

```markdown
# Taskalot

Taskalot is a task tracking tool which:

* Manages a JSON file containing todo list items
* Presents a simple command line interface for managing items
```

Now, we want to use Glassware to help us drive development of this tool, we start by initializing `glassware`:

```bash
$ glassware init
glassware.toml created successfully.

Next steps:
  1. Add annotations to your code (markdown or TypeScript files)
  2. Run 'glassware query unmet-requirements' to see unimplemented requirements
```

This has initialized Glassware in the current directory, creating a configuration file. Let's annotate the document with requirements. We use `--wip` as a placeholder for the ID - we'll wire it up later:

```markdown
# Taskalot

Taskalot is a task tracking tool which:

* Manages a JSON file containing todo list items <glassware type="requirement" id="json-storage--wip" />
* Presents a simple command line interface for managing items <glassware type="requirement" id="cli-interface--wip" />
```

Now if we run Glassware:

```bash
$ glassware query unmet-requirements
ID                  Type         Location        Text
-----------------   -----------  -------------   --------------------------------------------------
json-storage--wip   requirement  README.md:5     * Manages a JSON file containing todo list items
cli-interface--wip  requirement  README.md:6     * Presents a simple command line interface...

2 result(s)
```

Great, this is true, we haven't implemented these things. Let's fix that.

We're going to do this in a very naive way, like this. Notice we can reference the requirements using `--wip` too:

```typescript
import fs from "fs"

const taskfile: {
    tasks: {task: string, done: boolean}[]
} =  fs.readFile("tasks.json")

// glassware[type="implementation", id="impl-json--wip", requirements="requirement-json-storage--wip"]
function printTasks() {
    console.log("Tasks")
    for (const task of tasks.taskfile) {
        console.log(task.name, task.done)
    }
}

// glassware[type="implementation", id="impl-cli--wip", requirements="requirement-cli-interface--wip"]
function addTask() {
    task = {
        name: process.argv[3],
        done: false
    }
}

if (process.argv[2] === "show") {
    printTasks()
} else if (process.argv[2] === "add") {
    addTask()
}
```

Now let's wire up all the `--wip` placeholders with real IDs:

```bash
$ glassware wire-up-annotations
Making the following changes:

README.md:
  json-storage--wip -> json-storage--a7f3d2c1
  cli-interface--wip -> cli-interface--b8e4f5a2

main.ts:
  impl-json--wip -> impl-json--c9d6e7b3
  requirement-json-storage--wip -> requirement-json-storage--a7f3d2c1
  impl-cli--wip -> impl-cli--d0a1f8c4
  requirement-cli-interface--wip -> requirement-cli-interface--b8e4f5a2

Applied 6 update(s) to 2 file(s).
```

The files are now updated with permanent IDs:

```markdown
* Manages a JSON file containing todo list items <glassware type="requirement" id="json-storage--a7f3d2c1" />
```

```typescript
// glassware[type="implementation", id="impl-json--c9d6e7b3", requirements="requirement-json-storage--a7f3d2c1"]
function printTasks() {
```

Now, if we run `glassware query unmet-requirements` we can see that all requirements are implemented:

```bash
$ glassware query unmet-requirements
No results for query 'unmet-requirements'.
```

We can also query for all implementations and see them grouped by the requirement they implement:

```bash
$ glassware query impls --group-by outgoing.implements
Query: impls (grouped by: outgoing.implements)

## json-storage--a7f3d2c1 (requirement)
  ID                    Type            Location      Text
  --------------------  --------------  ------------  --------------------------------
  impl-json--c9d6e7b3   implementation  main.ts:8     function printTasks() {
1 member(s)

## cli-interface--b8e4f5a2 (requirement)
  ID                    Type            Location      Text
  --------------------  --------------  ------------  --------------------------------
  impl-cli--d0a1f8c4    implementation  main.ts:16    function addTask() {
1 member(s)

Total: 2 result(s) in 2 group(s)
```

### Multi-line regions

Sometimes an implementation spans multiple statements. You can use region annotations for this:

```typescript
// glassware-begin[type="implementation", id="impl-dispatch--wip", requirements="requirement-cli-interface--wip"]
if (process.argv[2] === "show") {
    printTasks()
} else if (process.argv[2] === "add") {
    addTask()
}
// glassware-end[impl-dispatch--wip]
```

## Annotation ID Format

Annotation IDs follow the format `<description>--<short-id>`:

- **description**: A human-readable kebab-case string (e.g., `user-login`, `json-storage`)
- **short-id**: An 8-character hex string (e.g., `a7f3d2c1`) or `wip` for placeholders

Examples:
- `json-storage--a7f3d2c1` - A resolved ID
- `user-auth--wip` - A WIP placeholder

When referencing annotations from other annotations, include the node type prefix:
- `requirement-json-storage--a7f3d2c1` - Reference to a requirement
- `requirement-user-login--wip` - WIP reference to an implementation
- `requirement-user-login` - Shorthand for `requirement-user-login--wip`

You can omit the `--wip` suffix when referencing existing annotations - `wire-up-annotations` will resolve the reference by matching the prefix. This makes it easy to reference existing annotations without needing to copy their full ID.

**Note:** WIP references (explicit or implicit) must include a description to avoid ambiguity. For example, `requirement--wip` or just `requirement` will fail because it could match any requirement.

The description is for human readability - when comparing IDs, only the hex portion matters.

## Configuration

Glassware is configured via a `glassware.toml` file in your project root. The default configuration created by `glassware init` looks like this:

```toml
node_types = ["requirement", "implementation"]

[edge_types.implements]
attribute = "requirements"
from = "implementation"
to = "requirement"

[queries.unmet-requirements]
filter = "type:requirement AND NOT exists(incoming.implements)"

[queries.impls]
filter = "type:implementation"
```

### Node Types

The `node_types` array defines what kinds of annotations are valid in your project. The default includes `requirement` and `implementation`, but you can add others like `test`, `specification`, `design`, etc.

### Edge Types

Edge types define relationships between nodes. Each edge type specifies:
- `attribute`: The annotation attribute that creates this edge (e.g., `requirements`)
- `from`: The node type that can have this attribute
- `to`: The node type that the attribute references

### Queries

Queries are named filters that you can run with `glassware query <name>`.

#### Filter Syntax

**Type filters** match nodes of a specific type:

```toml
# Find all requirements
filter = "type:requirement"

# Find all tests
filter = "type:test"
```

**Boolean operators** combine expressions with `AND`, `OR`, and `NOT`:

```toml
# Requirements that are NOT implemented
filter = "type:requirement AND NOT exists(incoming.implements)"

# Requirements or specifications
filter = "type:requirement OR type:specification"

# Implementations that don't have tests
filter = "type:implementation AND NOT exists(incoming.tests)"
```

**Parentheses** control precedence:

```toml
# Requirements or specs, but only if they lack implementations
filter = "(type:requirement OR type:specification) AND NOT exists(incoming.implements)"
```

**Path existence** checks if relationships exist. Paths start with a direction (`incoming` or `outgoing`) followed by the edge type:

```toml
# Requirements that have at least one implementation pointing to them
filter = "type:requirement AND exists(incoming.implements)"

# Implementations that reference at least one requirement
filter = "type:implementation AND exists(outgoing.implements)"
```

**Count expressions** compare the number of related nodes:

```toml
# Requirements with exactly one implementation
filter = "type:requirement AND count(incoming.implements) == 1"

# Requirements with more than 3 implementations (might need splitting?)
filter = "type:requirement AND count(incoming.implements) > 3"

# Implementations that cover multiple requirements
filter = "type:implementation AND count(outgoing.implements) >= 2"
```

Supported comparison operators: `==`, `!=`, `<`, `<=`, `>`, `>=`

**Quantifiers** check conditions on related nodes using `any()` or `all()`:

```toml
# Requirements where at least one implementation is a test
filter = "type:requirement AND incoming.implements.any(type:test)"

# Requirements where ALL implementations are tests (fully tested, no prod code)
filter = "type:requirement AND incoming.implements.all(type:test)"
```

**Path chaining** traverses multiple relationships:

```toml
# Find requirements that have implementations which themselves have tests
filter = "type:requirement AND exists(incoming.implements.incoming.tests)"

# Requirements where all implementations have at least one test
filter = "type:requirement AND incoming.implements.all(exists(incoming.tests))"
```

#### Grouping Results

You can group query results by a relationship path:

```bash
# Group implementations by the requirement they implement
$ glassware query impls --group-by outgoing.implements

# Group tests by the implementation they test
$ glassware query tests --group-by outgoing.tests
```

The `--group-mode` option controls how nodes matching multiple groups are handled:
- `unique` (default): Each node appears in only one group
- `duplicate`: Nodes can appear in multiple groups if they match multiple keys

## Commands

### `glassware init`

Creates a `glassware.toml` configuration file with sensible defaults.

### `glassware query <name>`

Runs a named query from your configuration. Options:
- `--format text|json`: Output format (default: text)
- `--group-by <path>`: Group results by a relationship path
- `--group-mode unique|duplicate`: How to handle items matching multiple groups

### `glassware wire-up-annotations`

Replaces `--wip` placeholders with generated IDs and resolves WIP references.

```bash
# Preview changes without modifying files
$ glassware wire-up-annotations --dry-run

# Apply changes
$ glassware wire-up-annotations

# Output as JSON (useful for scripting)
$ glassware wire-up-annotations --format=json
```

Options:
- `--dry-run`: Show what would be changed without modifying files
- `--format text|json`: Output format (default: text)
- `--interactive`: Force interactive prompts for ambiguous references
- `--no-interactive`: Disable interactive prompts (fail on ambiguous)

When a WIP reference matches multiple annotations, the command will prompt you to choose (if running in a terminal) or fail with an error (if not).

### `glassware diff <query> [--from <commit>] [--to <commit>]`

Shows changes to annotations matching a query between git commits. Useful for code review to see which requirements were affected by changes.

```bash
$ glassware diff impls --from HEAD~5
```

### `glassware show <id>`

Shows details of a specific annotation as JSON.

## Annotation Syntax

### Markdown

Use self-closing HTML-style tags:

```markdown
This is a requirement <glassware type="requirement" id="my-req--wip" />
```

### TypeScript/JavaScript

Use single-line comments with quoted attribute values:

```typescript
// glassware[type="implementation", id="my-impl--wip", requirements="requirement-my-req--wip"]
function myFunction() { ... }
```

For multi-line regions:

```typescript
// glassware-begin[type="implementation", id="my-impl--wip", requirements="requirement-my-req--wip"]
// ... multiple lines of code ...
// glassware-end[my-impl--wip]
```

### Rust

Use single-line comments:

```rust
// glassware[type="implementation", id="my-impl--wip", requirements="requirement-my-req--wip"]
fn my_function() { ... }
```

### Attributes

- `type`: The node type (must be in `node_types` config)
- `id`: A unique identifier for this annotation (use `description--wip` for placeholders)
- Additional attributes as defined by your edge types (e.g., `requirements`)

Multiple references can be comma-separated: `requirements="req-1--abc123,req-2--def456"`

## How Glassware works

Glassware is a tool for tracing relations between different kinds of document. A "relation" is a very general thing, it's a statement that some chunk of text in this document is related to some chunk of text in another document, it's up to individual projects to decide what a relationship means for that project. Once you have these relationships though, it's possible to write queries.

The example above used a common workflow where there is a document that contains requirements and then there are source code documents with sections of text which are related to the requirements they fulfill. This then allows us to write these queries:

* Which requirements don't have implementations (source code which is related to them)
* What code doesn't have requirements that cover them

Different projects will have different workflows, some might follow this structure of having a README that contains requirements that are linked to their implementations, but they might also require that every implementation have a test. Glassware understands a codebase as a graph database, with policies about the relations on the graph expressed in the configuration file.
