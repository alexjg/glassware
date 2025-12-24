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
// glassware[implements=1]
function doTheThing() {
    console.log("we're doing it")
}
```

as an annotation which annotates the entire function starting at the "f" of function and ending at the closing "}".

Even once we've defined these mechanical features, there are project specific configuration to take account of. Which files are we actually interested in scanning? What kinds of annotation are there? What kinds of queries are we interested in? These are all question answererd by a configuration file in the root of the project directory.

Finally, a core objective of Glassware is to make it easy to review code. This means that we want to be able to identify how the annotation graph has changed when the source code has changed. The granularity of change can be anything from a single character insertion (such as in a language server, or a live collaboration environment) up to the diff between a long running fork. Thus, Glassware is architected as an incrementally maintained graph database.
