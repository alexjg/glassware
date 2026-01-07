# Glassware CLI Specification

## Project Root

A glassware project is defined by the presence of a configuration file named `glassware.toml` in the root of the project directory. Any invocation of the `glassware` command line tool will search for this file in the current directory and any of its parent directories. <glassware type="requirement" id="cli-project-root--4ad5ded0" />

## `glassware init`

### Flags

* `--force`: If provided, the command will initialize a new glassware project even if one already exists in the current directory or any parent directory. <requirement type="requirement" id="cli-init-force-flag--wip" />

### Behavior

The `glassware init` command initializes a new glassware project in the current directory. This command will create a new default configuration file named `glassware.toml` in the current directory. <glassware type="requirement" id="init-default-config--8d2bbd7e" />

If the command is run in a glassware project (i.e., a `glassware.toml` file already exists in the current directory or any parent directory), the command MUST fail with an error message <glassware type="requirement" id="cli-init-existing--5e8055e5" />.

## `glassware query`

`glassware query <query-name> [--format=<format>] [--group-by=<path expression>] [--group-mode=<mode>]`

### Arguments

* `<query-name>`: The name of a query defined in the project configuration
* `<format>`: The format in which to output the results of the query. Valid values are `text` and `json`. Defaults to `text`.
* <group-by>`: An optional path expression to group the results by. If provided, the results will be grouped according to the specified path expression.
* `<mode>`: The grouping mode to use when grouping results. This can be either `unique` or `duplicate`.

### Behavior

`glassware query` looks up the query named `<query-name>` in the project configuration.

If the query is not found the command MUST fail with an error message <glassware type="requirement" id="cli-query-unknown-query--cc996a45" />.

The result of the query is a set of annotations which match the filter defined by the query. <glassware type="requirement" id="cli-query-result-set--9e377049" /> 

#### The `--group-by` Flag

If the `--group-by` flag is not provided but the query definition contains a `group_by` field, the command MUST use the `group_by` field from the query definition to group the results. <glassware type="requirement" id="cli-query-group-by-inherit--a3f0c429" />

If the `--group-by` flag is provided, the command MUST group the results according to the specified path expression. <glassware type="requirement" id="cli-query-group-by-flag--27fde496" />

If the `--group-by` flag is provided but the query definition also contains a `group_by` field, the command MUST prioritize the `--group-by` flag over the query definition. <glassware type="requirement" id="cli-query-group-by-override--79c527e4" />

If there is no `--group-by` flag provided and the query definition does not contain a `group_by` field, the command MUST NOT group the results. <glassware type="requirement" id="cli-query-no-group-by--78f51e57" />

If the `--group-by` flag is provided but it is not a valid path expression, the command MUST fail with an error message <glassware type="requirement" id="cli-query-invalid-group-by--4a5f384d" />.


#### The `--group-mode` Flag

It is possible for an annotation to appear in multiple groups when grouping by some path expression. For example, if grouping tests by the requirements they test it is possible for one test to test multiple requirements. The `--group-mode` flag controls what to do in this situation.

If `--group-mode=unique` is provided, the command MUST ensure that each annotation appears in at most one group. <glassware type="requirement" id="cli-query-group-mode-unique--811a75a1" />

If `--group-mode=duplicate` is provided, the command MUST place the annotation in every group it matches. <glassware type="requirement" id="cli-query-group-mode-duplicate--7575de82" />

If the `--group-mode` flag is not provided, the command MUST default to `duplicate` mode. <glassware type="requirement" id="cli-query-group-mode-default--718c99b4" />

If the `--group-mode` flag is provided but it is not a valid value, the command MUST fail with an error message <glassware type="requirement" id="cli-query-invalid-group-mode--0c419e55" />.

#### The `--format` Flag

The `--format` flag controls the output format of the query results. It must be one of `text` or `json`. If not provided, it defaults to `text`.

If the `--format` flag is provided but is not a valid value, the command MUST fail with an error message <glassware type="requirement" id="cli-query-invalid-format--4b73cbb4" />.

##### Text Format

If the `--format=text` flag is provided, the command MUST output a human-readable text representation of the result of the query.

If the query results are grouped, the text output MUST display each group of annotations under a header indicating the group key. <glassware type="requirement" id="cli-query-text-grouped-output--e43d1e8b" />

If the query results are not grouped, the text output MUST display a list of annotations. <glassware type="requirement" id="cli-query-text-ungrouped-output--2f79ec26" />

##### JSON Format

If the `--format=json` flag is provided, the command MUST output a JSON representation of the result of the query. The JSON format MUST match the following format: <glassware type="requirement" id="cli-query-json-output--65295bd3" />

```json
{
    "query": "<query-name>",
    "groups": [
        {
            "key": "<grouped-by-annotation-id>",
            "count": "<number-of-annotations-in-group>",
            "members": [
                {
                    "id": "<annotation-id>",
                    "node_type": "<annotation type>",
                    "file": "<file-path>",
                    "line": <line-number>,
                    "text": "<annotated-text>",
                    "attributes": {
                        "<attribute-key>": ["<attribute-value>"]
                    }
                }
            ]
        }
    ]
}
```

If there are no groups (i.e., the results are not grouped), the `groups` field MUST be an array with a single group with a `key` of `null` containing all the annotations returned by the query. <glassware type="requirement" id="cli-query-json-ungrouped-output--999c9478" />

### `glassware show`

`glassware show <annotation-id> [--format=<format>]`
