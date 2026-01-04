# WIP IDs

Improving the ergonomics of creating and using glassware annotation IDs.

## Overview

Glassware annotations are identified by user provided IDs in the "id=" attribute. These IDs must be unique so we generally want them to be randomly generated. Using random IDs is quite unfriendly for editing though:

* Creating a random ID and copying it into a document for a new annotation is laborious
* Likewise finding and copying random IDs to refer to existing annotations is hard work
* When reading an annotation which refers to others by ID the ID is uninformative, requiring a copy+paste+grep to find the referred annotation

To solve this we prefix the ID of an annotation ID with a human readable kebab-case string in the format `<node type>-<description>--<short ID>`, for example `requirement-authenticate-by-email--a7f3d2c1`. Furthermore we allow using the string "wip" for the annotation ID and provide a command called `wire-up-annotations` which scans for such WIP annotations and replaces the "wip" string with a generated or discovered ID.

### Example Flow

Let's say we are writing a new requirement, describing that a user should be able to log in with their email. We write it like this:

```markdown
* Log in with email <requirement id="log-in-with-email--wip" />
```

Now, we write the implementation:

```typescript
// glassware[id="do-login-with-email--wip", implements="requirement-log-in-with-email--wip"]
function doLoginWithEmail() {
}
```

Now, if we run `glassware wire-up-annotations` the source code is updated to look like this:

```markdown
* Log in with email <requirement id="log-in-with-email--fa7d6163" />
```

```typescript
// glassware[id="do-login-with-email--b2c4e6f8", implements="requirement-log-in-with-email--fa7d6163"]
function doLoginWithEmail() {
}
```


## Node Reference Format

We refer to the value of any attribute which refers to a node as a "node reference". A node reference can take several forms:

```
<node type>-<description>--<short ID | "wip">   # Full format
<node type>-<description>                        # Prefix-only (implicit WIP)
<short ID>                                       # ID-only (uses target type from edge config)
```

Note that there are two "-"s between the prefix and the node ID in the full format.

### Prefix-only References

When referencing an existing annotation, you can omit the `--wip` or `--<short ID>` suffix entirely. For example, `requirement-user-login` is equivalent to `requirement-user-login--wip`. The `wire-up-annotations` command will resolve these prefix-only references to their full IDs.

**Important:** WIP references (both explicit `--wip` and implicit prefix-only) MUST include a description. References like `requirement--wip` or just `requirement` will fail because they could match any annotation of that type.

When a node reference appears in the "id=" attribute of an annotation it MAY omit the node type string as that can be inferred from the annotation itself.

The `description` MUST be a kebab cased alphanumeric string. That is, the characters matching the regular expression character class `[a-zA-Z0-9-]`.

### Node ID Format

The node ID portion (after the `--` separator) is either `wip` or a short random identifier. Rather than using full UUIDs (36 characters), we use a shorter 8-character hexadecimal string (32 bits of entropy). This provides:

- Sufficient uniqueness for any realistic project size
- Improved readability in diffs and code review
- Easier to reference verbally or in documentation

For example: `requirement-login--a7f3d2c1` rather than `requirement-login--78a34462-f033-411a-8f9c-01fe8b96780e`.

The short ID is generated from a cryptographically secure random source, not derived from content hashing.

### Comparing Annotation IDs

When comparing annotation IDs which have a non-"wip" ID then we should _only_ compare the node ID component (the short hex string). The prefix is purely for human readability.

## The `wire-up-annotations` command

The idea behind this command is that when writing a user can just put the node prefix (`<node-type>-<description>-wip`) string in their annotations and then run `wire-up-annotations` to have glassware automatically add the annotation ID.:

### Ambiguity

It is possible that multiple annotations will match the node prefix. In this case `wire-up-annotations` needs some way to resolve the ambiguity. In this scenario:

* If we are in a TTY stop and ask the user to choose which annotation they mean
* Otherwise, print out the possible matching annotations and then exit with an error code

### Algorithm

* Load the annotation graph
* Look for all annotations with an ID attribute that has a "wip" node ID
* Generate a new short ID for each of these nodes and store a mapping from the wip node reference to the new ID in `new_ids`
* Collect all the IDs of existing references and store a mapping from prefix to Vec<Node ID> in `existing_ids`
* Scan through all annotations
    * For each attribute of the annotation which may contain a node reference (or references)
    * Check each reference to see if it has a "wip" ID
    * For each "wip" reference:
        * Check if the prefix matches the prefix of either a) a node in `new_ids` or a node in `existing_ids`
        * If it doesn't match any of them exit with an error
        * If it matches multiple:
            * If in a TTY ask the user to choose which one to match
            * Otherwise exit with an error
    * If any reference matched, store an updated version of the annotation in `updated_annotations`
* Write each updated annotation in `updated_annotations` back to the file it was read from

### Identifying Reference Attributes

Attributes which may contain node references are identified by the `edge_types` configuration in `glassware.toml`. For each edge type, the `attribute` field specifies the attribute name that contains references. For example:

```toml
[edge_types.implements]
attribute = "requirements"
from = "implementation"
to = "requirement"
```

The `wire-up-annotations` command should iterate over all configured `edge_types` and check the corresponding attribute on each annotation.

### Prefix Matching

When matching a "wip" reference prefix against existing annotations, matching MUST be case-insensitive. For example, `Requirement-Login--wip` should match an annotation with ID `requirement-login--a1b2c3d4`.

### Ambiguity Resolution (TTY Prompt)

When multiple annotations match a "wip" reference prefix and the command is running in a TTY, display a numbered list and prompt for selection:

```
Multiple annotations match prefix "requirement-login":

  1. requirement-login--a1b2c3d4 (src/auth.ts:42)
  2. requirement-login--e5f6a7b8 (docs/requirements.md:15)

Enter number to select (or 'q' to quit):
```

### Atomicity

All "wip" references MUST be successfully resolved before any files are written. If any resolution fails (no match, ambiguous match in non-TTY mode, or user quits), the command exits with an error and no files are modified.

### Updating Annotations

Annotations are source code, this means that when we update them we want to perform a minimal update so that diffs are not surprising to users. For example, if the original annotation looks like this:

```typescript
// glassware[id="wip", implements="requirement-log-in-with-email--wip,requirement-some-other-requirement--c3d4e5f6"]
```

Then when we run `glassware wire-up-annotations` we would not want the order of the references in the `implements` attribute, or the order of attributes in the annotation, to change.

To achieve this, we store fine-grained source spans for each attribute value during parsing.

## Suggested Code Changes

To enable minimal, surgical updates to source files, we track the exact byte offset of each attribute value within the source file. Furthermore, now that node references are not just a wrapper around a string we introduce a `NodeReference` type. This type must be parsed when we scan the annotation and so the attribute values on an `Annotation` are now no longer just `Vec<String>` but rather a new enum `AttributeValue` which can represent either plain strings or node references.

Furthermore, the `id` attribute of an annotation is no longer just an `AnnotationId` but rather a new type `IdAttribute` which represents either a WIP ID or a resolved ID (without the redundant node type prefix). We represent this as the `IdAttribute` type.

Determining whether we should parse an attribute as node references or plain strings depends on the annotation's `node_type` and the `edge_types` configuration in the project `Config`.

### Data Structures

```rust
/// A span within a source file, using byte offsets.
pub struct SourceSpan {
    pub start: usize,  // byte offset from start of file
    pub end: usize,    // byte offset from start of file
}

/// A value with its source location.
pub struct SpannedValue<T> {
    pub value: T,
    pub span: SourceSpan,
}

/// The id attribute value, parsed from source.
/// Does not include the node type prefix (which is redundant with the type attribute).
/// Example: "user-auth--wip" or "user-auth--a1b2c3d4" or just "a1b2c3d4"
pub enum IdAttribute {
    Wip { description: String },
    Resolved { description: String, id: AnnotationId },
}

impl IdAttribute {
    /// Combine with node type to get full NodeReference for matching.
    pub fn to_node_reference(&self, node_type: &NodeType) -> NodeReference {
        match self {
            IdAttribute::Wip { description } => NodeReference::Wip {
                node_type: node_type.clone(),
                description: description.clone(),
            },
            IdAttribute::Resolved { description, id } => NodeReference::Resolved {
                node_type: node_type.clone(),
                description: description.clone(),
                id: id.clone(),
            },
        }
    }
}

/// A reference to another annotation. May be unresolved (wip) or resolved.
/// The node_type is parsed and validated at parse time to catch typos early.
pub enum NodeReference {
    Wip {
        node_type: NodeType,
        description: String,
    },
    Resolved {
        node_type: NodeType,
        description: String,
        id: AnnotationId,
    },
}

impl NodeReference {
    /// Parse a node reference string, validating the type against config.
    /// Example: "requirement-user-auth--wip" → Wip { node_type: requirement, description: "user-auth" }
    pub fn parse(s: &str, config: &Config) -> Result<Self, ParseError> {
        // 1. Find the "--" separator
        // 2. Try to match the prefix against known node types
        // 3. Extract description (part after type, before --)
        // 4. Parse suffix as either "wip" or an AnnotationId
        // 5. Return error if type is not in config.node_types
    }

    /// Reconstruct the prefix (type + description) for display.
    pub fn prefix(&self) -> String {
        let (node_type, description) = match self {
            Wip { node_type, description } => (node_type, description),
            Resolved { node_type, description, .. } => (node_type, description),
        };
        if description.is_empty() {
            node_type.to_string()
        } else {
            format!("{}-{}", node_type, description)
        }
    }

    /// Check if two NodeReferences match.
    /// - Resolved references match by AnnotationId (description is just descriptive)
    /// - WIP references match by node_type + description (case-insensitive on description)
    pub fn matches(&self, other: &NodeReference) -> bool {
        match (self, other) {
            (Resolved { id: id1, .. }, Resolved { id: id2, .. }) => id1 == id2,
            (Wip { node_type: t1, description: d1 }, Wip { node_type: t2, description: d2 }) => {
                t1 == t2 && d1.eq_ignore_ascii_case(d2)
            }
            _ => false,  // WIP never matches Resolved
        }
    }
}

/// An attribute value, either plain strings or node references.
pub enum AttributeValue {
    Strings(Vec<SpannedValue<String>>),
    References(Vec<SpannedValue<NodeReference>>),
}
```

The `Annotation` structure is updated to use these types:

```rust
pub struct Annotation {
    pub id: SpannedValue<IdAttribute>,
    pub node_type: NodeType,
    pub location: SourceLocation,  // overall location for display purposes
    pub attributes: HashMap<AttributeName, AttributeValue>,
}

impl Annotation {
    /// Get the NodeReference for this annotation (for graph indexing/matching).
    pub fn node_reference(&self) -> NodeReference {
        self.id.value.to_node_reference(&self.node_type)
    }
}
```

### IdAttribute Type

The `IdAttribute` type represents the `id` attribute as parsed from source. Crucially, it does **not** include the node type prefix, since that would be redundant with the annotation's `type` attribute. For example:

| Source id attribute | Parsed IdAttribute |
|---------------------|-------------------|
| `user-auth--wip` | `Wip { description: "user-auth" }` |
| `user-auth--a1b2c3d4` | `Resolved { description: "user-auth", id: "a1b2c3d4" }` |
| `a1b2c3d4` | `Resolved { description: "", id: "a1b2c3d4" }` |
| `wip` | `Wip { description: "" }` |

The `to_node_reference()` method combines the `IdAttribute` with the annotation's `node_type` to produce a full `NodeReference` for graph operations.

### Node Reference Type

The `NodeReference` enum distinguishes between unresolved ("wip") and resolved references. Crucially, it parses and validates the `node_type` at parse time, catching typos like `requirment-foo--wip` early.

- `NodeReference::Wip { node_type, description }`: A reference that needs resolution. The node type has been validated against the config.
- `NodeReference::Resolved { node_type, description, id }`: A resolved reference with the validated node type and the actual `AnnotationId`.

The `parse()` method takes the config and validates the node type:
```rust
// "requirement-user-auth--wip" parses to:
NodeReference::Wip {
    node_type: NodeType::from_str("requirement")?,  // validated against config
    description: "user-auth".to_string(),
}

// "requirment-user-auth--wip" (typo) returns:
Err(ParseError::InvalidNodeType { found: "requirment", valid: ["requirement", "implementation"] })
```

The `matches()` method implements the comparison semantics:
- **Resolved** references match if their `AnnotationId` values are equal (description is purely for human readability)
- **WIP** references match if their `node_type` is equal AND `description` is equal (case-insensitive on description)
- A WIP reference never matches a Resolved reference

This makes the wire-up algorithm straightforward: scan for `NodeReference::Wip` variants and replace them with `NodeReference::Resolved`.

### Attribute Value Type

The `AttributeValue` enum distinguishes between:

- `Strings`: Plain string values (for attributes not defined in `edge_types`)
- `References`: Node references (for attributes defined in `edge_types`)

Which attributes contain references depends on the annotation's node type. The `edge_types` configuration specifies this via the `from` field:

```toml
[edge_types.implements]
attribute = "requirements"
from = "implementation"  # only "implementation" nodes have this as a reference attribute
to = "requirement"
```

### Graph Structure

The graph indexes annotations by `NodeReference` rather than `AnnotationId`. This enables WIP annotations to be matched and used in queries before they are wired up.

```rust
pub struct Graph {
    /// Annotations indexed by their NodeReference.
    /// Multiple annotations may share the same NodeReference (e.g., duplicate WIP definitions).
    nodes: HashMap<NodeReference, Vec<Annotation>>,

    /// Edges between node references, organized by edge type.
    edges: HashMap<EdgeTypeName, HashMap<NodeReference, Vec<NodeReference>>>,

    /// Issues detected during graph building (non-fatal).
    issues: Vec<GraphIssue>,
}

pub enum GraphIssue {
    /// A reference that doesn't match any annotation.
    DanglingReference {
        source: NodeReference,
        attribute: AttributeName,
        target: NodeReference,
    },
    /// A reference that matches multiple annotations.
    AmbiguousReference {
        source: NodeReference,
        attribute: AttributeName,
        target: NodeReference,
        candidates: Vec<NodeReference>,
    },
    /// Multiple annotations with the same NodeReference.
    DuplicateDefinition {
        node_reference: NodeReference,
        locations: Vec<SourceLocation>,
    },
}
```

#### Tolerant Graph Building

The graph builds successfully even when there are issues. This is important because:

1. During development, you may have temporary duplicate WIP annotations
2. You may reference annotations that don't exist yet
3. Queries should still work on the unambiguous parts of the graph

When building edges:
- **1 match**: Create the edge normally
- **0 matches**: Record a `DanglingReference` issue, don't create an edge
- **Multiple matches**: Record an `AmbiguousReference` issue, don't create an edge

Commands can then query these issues:
- `glassware query` works normally, ignoring ambiguous/dangling edges
- `glassware wire-up-annotations` reports issues that need resolution
- A future `glassware check` command could report all issues

### Parser Requirements

Each language parser must:

1. Accept the project `Config` as a parameter
2. Track byte offsets when extracting attribute values
3. Parse the `id` attribute as an `IdAttribute` (without redundant node type prefix)
4. Determine which attributes are reference attributes based on the annotation's `node_type` and the config's `edge_types`
5. Parse reference attributes as `NodeReference` values, reporting errors at parse time if malformed
6. Parse other attributes as plain strings

```rust
pub fn scan_typescript_files(
    root: &Path,
    config: &Config,
) -> Result<Vec<Annotation>, ParserError>
```

When parsing the `id` attribute like:

```
id="user-auth--wip"
```

On an annotation with `type="requirement"`, the parser should produce:

```rust
id: SpannedValue {
    value: IdAttribute::Wip { description: "user-auth".to_string() },
    span: SourceSpan { start: 4, end: 18 },
}
```

When parsing a reference attribute like:

```
requirements="requirement-a--a1b2c3d4,requirement-b--wip"
```

The parser should produce:

```rust
AttributeValue::References(vec![
    SpannedValue {
        value: NodeReference::Resolved {
            prefix: "requirement-a".to_string(),
            id: AnnotationId("a1b2c3d4".to_string()),
        },
        span: SourceSpan { start: 14, end: 37 },
    },
    SpannedValue {
        value: NodeReference::Wip {
            prefix: "requirement-b".to_string(),
        },
        span: SourceSpan { start: 38, end: 56 },
    },
])
```

### CLI Options

The `wire-up-annotations` command supports the following options:

| Option | Description |
|--------|-------------|
| `--dry-run` | Show what would be changed without modifying files |
| `--format=text\|json` | Output format (default: text) |
| `--interactive` | Force interactive prompts for ambiguous references |
| `--no-interactive` | Disable interactive prompts (fail on ambiguous references) |

By default, interactive mode is auto-detected based on whether stdin/stdout is a TTY.

### JSON Output Format

When `--format=json` is specified, the command outputs a JSON object with the following structure:

```json
{
  "status": "success",
  "updates": [
    {
      "file_path": "design/reqs.md",
      "line": 5,
      "column": 10,
      "old_value": "userauth--wip",
      "new_value": "userauth--a1b2c3d4",
      "update_type": "annotation_id"
    },
    {
      "file_path": "src/impl.ts",
      "line": 12,
      "column": 45,
      "old_value": "requirement-userauth--wip",
      "new_value": "requirement-userauth--a1b2c3d4",
      "update_type": "reference"
    }
  ],
  "errors": [],
  "summary": {
    "total_updates": 2,
    "files_modified": 2,
    "annotations_wired": 1,
    "references_resolved": 1
  }
}
```

**Status values:**
- `success` - Updates were applied successfully
- `dry_run` - Dry run mode, no files modified
- `error` - Errors occurred, no files modified

**Update types:**
- `annotation_id` - A WIP annotation ID was replaced with a generated ID
- `reference` - A WIP reference was resolved to an existing annotation

**Error format** (when errors occur):
```json
{
  "status": "error",
  "updates": [],
  "errors": [
    {
      "error_type": "no_match",
      "reference": "requirement-nonexistent--wip",
      "file_path": "src/impl.ts",
      "line": 42
    },
    {
      "error_type": "ambiguous",
      "reference": "requirement-login--wip",
      "file_path": "src/auth.ts",
      "line": 15,
      "candidates": [
        "requirement-login--a1b2c3d4",
        "requirement-login--e5f6a7b8"
      ]
    }
  ],
  "summary": {
    "total_updates": 0,
    "files_modified": 0,
    "annotations_wired": 0,
    "references_resolved": 0
  }
}
```

The JSON output is useful for:
- CI/CD integration (checking for unresolved WIP references)
- Editor plugins (navigating to locations that need attention)
- Scripting (extracting generated IDs for further processing)

### File Update Algorithm

When writing updates back to source files:

1. Group all pending updates by file path
2. For each file:
   a. Read the file content into memory
   b. Collect all `(span, replacement_string)` pairs for that file
   c. Sort updates by `span.start` in **descending** order (so earlier byte offsets remain valid as we make replacements)
   d. For each update, replace `content[span.start..span.end]` with the replacement string
   e. Write the modified content back to the file
