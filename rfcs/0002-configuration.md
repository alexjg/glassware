# Configuration

## Introduction

Currently, glassware has two hard coded annotation types - "requirement" and "implementation" - and the edges from implementation to requirement are implied by the existence of the "requirements" attribute on implementatoin annotations. This is a fairly specific workflow, to be generally useful we need to support general annotation types and the links between them. To achieve this we introduce a configuration file in the root of the project directory which defines the kinds of annotations and links between them.

The existing functionality of glassware is basically a set of queries over the annotation graph. Running glassware with no arguments queries for unmet requirements - requirement annotations with no matching implementation annotations. Running `glassware diff` queries for changes to the ranges annotated by either the requirement or implementation annotations, but it also queries for requirements whose implementation ranges have changed. Moving to a more general model means exposing some way for users to define these queries themselves.

## Configuration

### Configuration Schema

To configure the node and edge types we will use a TOML file like this:

```TOML
node_types = [
    "requirement",
    "implementation",
]

[edge_types.implements]
attribute = "requirements"
from = "implementation"
to = "requirement"
```

That is, an array of strings which are valid node types and a map of {attribute: String, from: NodeType, to: NodeType} maps which define allowable edges. 

The "attribute" property of the edge type determines the name of the attribute on the "from" node. Thus, in the example above, implementation nodes may have a "requirements" attribute which references a list of requirement annotation IDs.

### Configuration File and Project Initialization

The existence of a configuration file means that we should reconsider the use of the `.git` directory as the marker of a project. We _could_ have an implicit configuration which we load if we can't find a config file. My experience with tools like TypeScript suggests that this is a bad idea, it makes it very easy to accidentally use the wrong configuration. Instead, we will require that a `glassware.toml` file exist at the root of the project. If such a file is not found then we should throw an error.

This in turn suggests that we add a `glassware init` command, which creates the default configuration (shown above).


### Queries

How should we represent queries. Recall we have two hard coded queries at the moment:

* Finding unmet requirements
* Displaying changes to implementations, grouped by requirement

Right now these queries are a kind of proof of concept. The unmet requirements query prints out the IDs of the unmet requirements. The diff command computes the unified diff from the current working tree to the given commit, showing chunks that affect implementations grouped by the requirement they implement.

I think we can generalize these queries to a more general "filter expression" syntax - on which more shortly. The idea would be then to have two commands `glassware query <filter name>` and `glassware diff <filter name> [--from <commitish>] [--to <commitish>]` which run the named query. The filter expression selects which nodes to include; the `query` command lists those nodes while the `diff` command shows changes to the annotated ranges of those nodes.

Let's consider some usecases in order to think about what these queries need to express:

* Unmet requirements - requirements with no incoming "implements" edges
* All implementations grouped by requirement - for reviewing changes to implementations in the context of what they implement
* Implementations of a design, grouped by requirement. In this scenario we have requirements ← design ← implementation. We want to find implementation nodes that have outgoing "implements" edges to design nodes, and group them by the requirement that the design implements.

Rather than implementing a full graph query language like Cypher, we can use a simpler filter expression syntax that covers these common patterns. Queries are defined in the configuration file using a filter string.

#### Query Schema

```toml
[queries.query_name]
filter = "filter expression"
group_by = "path expression"  # optional
```

The `filter` field selects which nodes to include in the query results. The optional `group_by` field specifies a path expression; results will be grouped by the node(s) at the end of that path.

#### Filter Expression Syntax

Filter expressions are predicates that match nodes in the annotation graph. A filter expression evaluates to true or false for each node, and nodes matching the expression are included in the query results.

##### Core Predicates

| Predicate | Description |
|-----------|-------------|
| `type:TYPE` | Matches nodes of the given type |
| `exists(PATH)` | True if the path resolves to at least one node |
| `count(PATH)` | Returns the number of nodes at the end of the path |

##### Path Expressions

Paths navigate the graph from the matched node via edges:

| Expression | Description |
|------------|-------------|
| `incoming.EDGE` | Nodes connected via incoming edges of type EDGE |
| `outgoing.EDGE` | Nodes connected via outgoing edges of type EDGE |

Paths can be chained to traverse multiple hops:

```
outgoing.implements.outgoing.implements
```

This follows `implements` edges twice (e.g., implementation → design → requirement).

##### Path Constraints

Paths can include inline predicates to filter which nodes the traversal passes through:

```
outgoing.implements(type:design).outgoing.implements(type:requirement)
```

This reads as: "follow implements edges to nodes matching `type:design`, then follow implements edges to nodes matching `type:requirement`."

##### Quantifiers

Quantifiers test whether nodes at the end of a path satisfy a predicate:

| Expression | Description |
|------------|-------------|
| `PATH.any(PREDICATE)` | True if any node at the end of the path matches |
| `PATH.all(PREDICATE)` | True if all nodes at the end of the path match (vacuously true if path resolves to no nodes) |

##### Operators

**Boolean operators**: `AND`, `OR`, `NOT`, with parentheses for grouping.

**Comparison operators**: `=`, `!=`, `>`, `<`, `>=`, `<=` for numeric values (used with `count()`).

#### Example Queries

**Unmet requirements** (requirements with no incoming implements edges):

```toml
[queries.unmet]
filter = "type:requirement AND NOT exists(incoming.implements)"
```

Alternatively, using count:

```toml
[queries.unmet]
filter = "type:requirement AND count(incoming.implements) = 0"
```

**All implementations grouped by requirement**:

```toml
[queries.impls_by_req]
filter = "type:implementation"
group_by = "outgoing.implements"
```

**Implementations via design, grouped by requirement**:

In this scenario we have a three-level hierarchy: requirement ← design ← implementation. We want to find implementations and group them by the requirement they ultimately implement.

```toml
[queries.design_impls]
filter = "type:implementation AND exists(outgoing.implements(type:design))"
group_by = "outgoing.implements.outgoing.implements"
```

**Implementations that connect to designs without requirements**:

```toml
[queries.orphaned_design_impls]
filter = "type:implementation AND outgoing.implements.all(type:design AND NOT exists(outgoing.implements))"
```

#### CLI Options

When running queries that produce grouped results, the `--group-mode` flag controls how nodes belonging to multiple groups are handled:

```
glassware diff design_impls --from HEAD~1 --group-mode=unique
glassware diff design_impls --from HEAD~1 --group-mode=duplicate
```

| Mode | Behavior |
|------|----------|
| `unique` (default) | Each result appears once, with all applicable group headers listed |
| `duplicate` | Results are duplicated under each group they belong to |

### CLI

#### Init

`glassware init` just creates a default `glassware.toml` file in the current directory. The default configuration is as show above.

#### Query

```
glassware query <query_name> [--format <format>] [--group-mode <mode>]
```

Runs the named query and displays the matched nodes.

**Flags:**

* `--format <format>` - Output format, either `text` (default) or `json`.
* `--group-mode <mode>` - Controls how nodes belonging to multiple groups are handled (see above). Only relevant when the query has a `group_by` field.

**Output:**

When the query has a `group_by` field, results are organized by group. Each group is headed by a header showing the group node's ID and type, followed by the matched nodes in that group.

When the query has no `group_by` field, results are a flat list.

* `--format text` outputs an ascii table of results. The table has one row per result node, with columns for ID, type, location (file name and line number) and the annotated text. When grouped, each group gets its own table with a header.
* `--format json` outputs the results as a JSON object. When grouped: `{"groups": [{"group": {...}, "nodes": [...]}]}`. When ungrouped: `{"nodes": [...]}`.

If no nodes match the query:

* `--format text` outputs a "No results" message
* `--format json` outputs `{"nodes": []}` or `{"groups": []}`

#### Diff

```
glassware diff <query_name> [--from <commitish>] [--to <commitish>] [--group-mode <mode>] [--format <format>]
```

Shows changes to nodes matched by the named query. This includes both:

* Changes to the annotated ranges (the code/text that the annotation refers to)
* Changes to the annotation metadata itself (e.g., the annotation's attributes or content)

**Commit range flags:**

| Flags | `--from` | `--to` |
|-------|----------|--------|
| Neither specified | HEAD | working tree |
| Only `--from` | (specified) | working tree |
| Only `--to` | HEAD | (specified) |
| Both specified | (specified) | (specified) |

**Other flags:**

* `--group-mode <mode>` - Controls how nodes belonging to multiple groups are handled (see above). Only relevant when the query has a `group_by` field.
* `--format <format>` - Output format, either `text` (default) or `json`.

**Output:**

When the query has a `group_by` field, the output is organized by group. Each group is headed by a header showing the group node's ID and type, followed by the diff chunks for nodes in that group.

When the query has no `group_by` field, the output is a flat list of diff chunks.

If no nodes match the query, or if matched nodes have no changes in the specified commit range:

* `--format text` outputs a "No changes" message
* `--format json` outputs `{"changes": []}`
