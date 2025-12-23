# Glassware

> Software you can see through

Glassware is a tool for understanding software projects by linking prose documents describing the requirements and specifications of the software, with the actual code which implementse and tests those requirements.

## An example

Let's say you're working on a task tracking app. This is a small project so you've written an infomal requirements document in README.md:

```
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


```
# Taskalot

Taskalot is a task tracking tool which:

* Manages a JSON file containing todo list items <requirement id=1 />
* Presents a simple command line interface for managing items <requirement id =2 />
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


## Thoughts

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
