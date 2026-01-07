# Glassware Requirements

## Motivation

Using LLMs in software engineering introduces new challenges. LLMs are able to generate large amounts of code very quickly, but the quality of the code they generate appears to depend heavily on the quality of the specifications provided to it. Furthermore, once you've generated the code it can be hard to verify that the code does what you intended it to do. Finally, if the code needs to change it's hard to precisely guide the LLM to make the right changes.

One promising solution to this problem is to use prose documents as the primary human-readable source of truth about what the project should do and have the LLM generate code based on these documents. This is often called "spec-driven development". The relationship between prose documents and source code in non-LLM codebases is fuzzy and typically held in the heads of developers. Answering questions like "do the tests for this feature adequately cover the requirements?" or "where is the specification for this behaviour?" require intimate familiarity with the codebase and documentation. This raises problems when working with an LLM. LLM assisted development attenuates the intuitive understanding of the codebase that developers maintain.

The hypothesis behind glassware is that if we can make the relationships between prose and source more explicit then we can more easily review the changes that LLMs make, and more easily guide LLMs to make the right changes. The approach is in some ways reminiscent of tracability approaches in safety critical software where for compliance reasons it's necessary to be able to trace lines of code to requirements and specifications. Safety critical tooling is very waterfall oriented however, so glassware is not aimint to replicate it exactly.

## Concepts

A glassware enabled project provides a way for a user to annotate text files (both prose documents and source code files) with metadata about spans of text. Annotations have stable identities across changes to the source code, and can be linked to one another to express relationships between them. For example, a "requirement" annotation in a prose document might be linked to a "specification" annotation in another prose document. The set of annotations and links thus forms a graph. The types of annotations and links, are defined at the project level.

In order to work with this graph, users can define queries, which are based on a simple DSL for describing traversals of the graph. For example, a user might define a query to find all "requirement" annotations which do not have any incoming "implemented by" links. These queries can be used to display the current state of the annotation graph, or to annotate diffs between two versions of the project with information from the annotation graph.

Thus there are four important data types in a glassware project: Annotations, Edges, Queries, and Configuration, the latter being the project level configuration which ties all these things together (typically this is a configuration file in the root of the directory). Users create annotations and edges by marking up text files in the project. The annotations must conform to the types defined in the project configuration. Queries are defined in the configuration using a simple DSL for describing graph traversals.

### Annotations

An annotation has an ID, a type, a set of attributes, and a span in a source file. The span is the range of text that the annotation decorates. The type of an annotation is a string defined in the project configuration. Attributes are pairs of (key, value) strings.

### Edges

Edges are links between annotations. They have a type, a source annotation ID and a target annotation ID. The type of an edge is a string equal to one of the edge types defined in the project configuration. Edges are not created explicitly but are created implicitly via the presence of attributes on annotations. The project configuration defines which attributes correspond to which edge types. For example, the project configuration for the "tests" edge type might specify that the attribute "requirements" on an annotation of type "test" creates edges of type "tests" from the "test" annotation to the "requirement" annotations whose IDs are listed in the value of the "requirements" attribute.

### Queries

Queries are named instances of a simple DSL for filtering and grouping the annotation graph. The project configuration contains a simple mapping from query names to query definitions. These queries are then available to the user via the command line.

#### Project Configuration

The project configuration is a map containing the following keys:

* `node_types`: A list of strings defining the valid annotation types in the project
* `edge_types`: A map from edge type names to edge type definitions. Each edge type
* `queries` : A map from query names to query definitions. Each query definition is a filter expression in the query DSL.

## Example Setup

Given all these concepts, how does a user actually use glassware in practice? It's all quite experimental, but one example which we think is quite important is relating requirements in prose documents to the tests which verify those requirements. To achieve this we might have a project configuration which looks like this:

```toml
node_types = ["requirement", "test"]

[edge_types.tests]
attribute = "requirements"
from = "test"
to = "requirement"

[queries.untested-requirements]
filter = "type:requirement AND NOT exists(incoming.tests)"

[queries.tests]
filter = "type:test"
group_by = "outgoing.tests"
```

This configuration defines two annotation types: "requirement" and "test". It also defines an edge type "tests" which links "test" annotations to "requirement" annotations via the "requirements" attribute on "test" annotations. Finally, it defines two queries: "untested-requirements", which finds all requirements which do not have any incoming "tests" edges, and "tests", which finds all test annotations and groups them by the requirements they test.

The user can now use the CLI to query for requirements which have not been tested, or to see the tests for each requirement. Furthermore, they can use the diff command to see how changes between two commits relate to the requirements and tests.
