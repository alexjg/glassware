# Glassware

> Software you can see through

Glassware is an experimental tool for understanding software projects by linking prose documents describing the requirements and specifications of the software, with the actual code which implements and tests those requirements.

## Conceptual Overview

Codebases are often difficult to understand because there are a huge number of implicit relationships between different parts of the text which can only really be understood by reference to existing conventions and by reading the text in detail. You may be familiar with the kinds of questions this raises as you're reading through the code. "Where are the tests for this function?", "why do we close and reopen this file here?", "why is this data type called *Reader"?

The hypothesis behind Glassware is that if we make these relationships explicit by allowing us to label chunks of text in one file as having some kind of relationship to text in another file then we can make it much easier to understand source code. In the example below we label part of the project README as "requirements" and another part of the source code as "implementation". Having created these relationships we can do things like query for requirements without implementation, or code without a requirement.

Exactly what the relationships between different pieces of prose in the project are will be different for different projects, the idea of glassware is to make it easy to build a database of these relationships in source code repositories and then query this database.

## An example

Let's say you're working on a task tracking app. This is a small project so you've written an infomal requirements document in README.md:

```markdown
# Taskalot

Taskalot is a task tracking tool which:

* Manages a JSON file containing todo list items
* Presents a simple command line interface for managing items
```

Now, we want to use Glassware to help us drive development of this tool, we start by initializing `glassware` 

```bash
$ glassware init README.md
> glassware initialized using README.md as requirements
> 
> No requirements found
```

This has initialized Glassware in the current directory, using README.md as the requirements doc, and then noted that it could not find any requirements.

The first thing we need to do is annotate the document with requirements:


```markdown
# Taskalot

Taskalot is a task tracking tool which:

* Manages a JSON file containing todo list items <requirement id=1 />
* Presents a simple command line interface for managing items <requirement id=2 />
```

Now if we run Glassware;

```bash
$ glassware
> Unimplemented Requirements:
> > 1: Manages a JSON file containing todo list items (README.md line 5)
> > 2: Presents a simple command line interface for managing items (README.md line 6) 
```

Great, this is true, we haven't implemented these things. Let's fix that.

We're going to do this in a very naive way, like this:

```typescript
import fs from "fs"

const taskfile: {
    tasks: {task: string, done: boolean}[]
} =  fs.readFile("tasks.json")

// glassware[implements=1]
function printTasks() {
    console.log("Tasks")
    for (const task of tasks.taskfile) {
        console.log(task.name, task.done)
    }
}

// glassware[implements=2]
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

Now, if we run `glassware` we can see that the requirements are met,

```bash
$ glassware
> - All requirements implemented
> - 6 lines of unattributed code
```

Hang on though, what's this "unattributed code" stat at the end? This is telling us that glassware doesn't know what the last six lines of code in the file are for. We _could_ fix this by adding a new feature, which just describes that there is a part of the codebase which parses command line arguments, but this feels a bit redundant. Instead, we add a new section to our readme:

```markdown
# Taskalot 

...

## Design

The command line interface is parsed in main.js and work is dispatched to the implementation functions. <design id=1 />
```

Now, we update our glassware annotations in the source code:

```typescript
...

// glassware-begin[design=1]
if (process.argv[2] === "show") {
    printTasks()
} else if (process.argv[2] === "add") {
    addTask()
}
// glassware-end[design=1]
```

Now when we run glassware again:

```bash
$ glassware
> - All requirements implemented
> - All code attributed
```

Okay great, we've got a first version of this working, now we want to bring a collaborator on board and it would be nice if they could understand the basic structure of the todo list without reading the code. Let's add a specification, to do this we first modify README.md


```markdown
# Taskalot

Taskalot is a task tracking tool which:

* Manages a JSON file containing todo list items <requirement id=1 needs="specification"/>
* Presents a simple command line interface for managing items <requirement id=2 />
```

Now we run glassware:

```bash
$ glassware
> - All requirements implemented
> - One requirements needs specification
```

Now, later in the markdown file we write this:

```markdown
## Todo List File Schema
<specification for=requirement.1 />

The todo list file is formatted according to this JSON schema:

~~~json
{
    "type": "object",
    "properties": {
        "tasks": {
            "type": "array",
            "items": {
                "type": "object",
                "properties": {
                    "task": { "type": "string" },
                    "done": { "type": "boolean" }
                }
            }
        }
    }
}
~~~
```

Running glassware again reports that everything is specified.



## How Glassware works

Glassware is a tool for tracing relations between different kinds of document. A "relation" is a very general thing, it's a statement that some chunk of text in this document is related to some chunk of text in another document, it's up to individual projects to decide what a relationship means for that project. Once you have these relationships though, it's possible to write queries.

The example above used a common workflow where there is a document that contains requirements and then there are source code documents with sections of text which are related to the requirements they fulfill. This then allows us to write these queries:

* Which requirements don't have implementations (source code which is related to them)
* What code doesn't have requirements that cover them

Different projects will have different workflows, some might follow this structure of having a README that contains requirements that are linked to their implementations, but they might also require that every implementation have a test. Glassware understands a codebase as a graph database, with policies about the relations on the graph expressed in a configuration file.




## Thoughts

This is a scratch space of things I'm thinking about.

### Possible workflows

* Write requirement, immediately write code, code is also specification
* write requirement, write code, then write specification
* Write requierment, write specification, write code
* Write requirement, write experimental code, write specification, write actual code

What about docs?

* Write doocumentation, write requirement ..
* Write requirement and code, then write docs

What about RFCs?

* Write RFC, write docs, write code, write tests

etc. 
