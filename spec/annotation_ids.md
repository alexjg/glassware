# Annotation IDs

## Overview

Annotations are identified by an `id` which is a unique string. Annotation IDs appear in two places in glassware annotations: the "id" attribute of an annotation, and in the values of edge attributes which reference other annotations - which we refer to as "node references". For example, an annotation of type "test" might look like this:

```markdown
<glassware type="test" id="annotation-id-specification--wip" requirements="requirement-some-req--12345678" />
```

This annotation has an ID attribute with value `user-auth--wip`, and a node reference to a requirement annotation in its `requirements` attribute.

We could just use unique random strings in both locations, but this would be quite unfriendly to users for two reasons:

* When you are writing new annotations it is cumbersome to come up with new IDs and copy and paste them around
* When reading annotations it is hard to understand what they refer to without additional context

To address these issues glassware supports a more flexible ID format which allows prefixing the ID with a human readable description, and using a special `wip` ID while writing which can be wired up mechanically later.


## Annotation ID Format

An annotation ID is an 8-character lowercase hexadecimal string.

Examples of valid annotation IDs:
- `a1b2c3d4`
- `deadbeef`
- `00000000`

Annotation IDs MUST only contain alphanumeric characters, hyphens, and underscores. 

## Syntax

This section defines the syntax of ID attributes and node references using ABNF (RFC 5234).

### Grammar

The grammar uses ABNF (RFC 5234) with the case-insensitive string extension from RFC 7405.

```abnf
; An id attribute value (appears in id="...")
id-attribute      = wip                              ; unresolved, no description
                  / description "--" wip             ; unresolved, with description
                  / description "--" annotation-id   ; resolved, with description
                  / annotation-id                    ; resolved, no description

; A node reference (appears in edge attributes like requirements="...")
node-reference    = node-type "-" description "--" wip           ; unresolved
                  / node-type "-" description "--" annotation-id ; resolved
                  / node-type "--" annotation-id                 ; resolved, no description
                  / node-type "-" description                    ; implicit wip

; The unique identifier portion (generated IDs are 8 lowercase hex digits)
annotation-id     = 1*(ALPHA / DIGIT / "-" / "_")

; Human-readable kebab-case identifier
description       = 1*(ALPHA / DIGIT / "-")

; Node type identifier (validated against project configuration)
node-type         = 1*(ALPHA / DIGIT / "-")

; The "wip" keyword (case-insensitive per RFC 7405)
wip               = %i"wip"
```

### Examples

| Type | Example | Interpretation |
|------|---------|----------------|
| Id attribute | `user-auth--wip` | Unresolved, description "user-auth" |
| Id attribute | `user-auth--a1b2c3d4` | Resolved, description "user-auth", ID `a1b2c3d4` |
| Id attribute | `wip` | Unresolved, no description |
| Id attribute | `a1b2c3d4` | Resolved, no description |
| Node reference | `requirement-user-login--wip` | Unresolved reference to a requirement |
| Node reference | `requirement-user-login--a1b2c3d4` | Resolved reference |
| Node reference | `requirement--a1b2c3d4` | Resolved reference, no description |
| Node reference | `requirement-user-login` | Implicit WIP (equivalent to `--wip`) |

### Disambiguation

The `--` separator distinguishes between the forms:

- If `--` is present, the portion before it is the description (for id-attributes) or prefix (for node-references), and the portion after is either `wip` or an annotation ID
- If `--` is absent, an id-attribute is either bare `wip` or a bare annotation-id; a node-reference is prefix-only (implicit WIP)

### Constraints Beyond the Grammar

The grammar above defines syntactically valid strings. Additional semantic constraints apply:

**Node type validation**: The `node-type` in a node reference MUST match a node type defined in the project configuration. If not, parsing MUST fail with an error listing valid types. 

**WIP references require descriptions**: A WIP node reference (explicit `--wip` or implicit prefix-only) MUST include a description. References like `requirement--wip` are syntactically valid but semantically rejected because they would match any annotation of that type. 

## Resolving WIP Annotations

Once you have finished writing annotations with WIP IDs and references, the `glassware wire-up-annotations` command resolves them to concrete IDs. This process has two parts:

1. **Generating IDs for WIP annotations**: Each annotation with a WIP ID (like `user-auth--wip`) receives a newly generated annotation ID, becoming `user-auth--a1b2c3d4`.

2. **Resolving WIP references**: Each WIP reference in an edge attribute must be matched to an existing annotation. A reference like `requirement-user-login--wip` is matched to an annotation with a compatible prefix (such as `requirement-user-login--deadbeef`), and the reference is updated to use that annotation's ID.

The challenge is that WIP references don't have a concrete ID to look up - they only have a prefix (node type and description). The following sections define how this matching works.

### Prefix Matching

To find the target of a WIP reference, we search for annotations whose prefix matches the reference. Two node references have matching prefixes if: 

1. Their node types are equal, AND
2. Their descriptions are equal (case-insensitive comparison), OR both have no description

For example, the WIP reference `requirement-user-login--wip` matches the annotation `requirement-user-login--a1b2c3d4` because they share the prefix `requirement-user-login`.

This is why WIP references must include a description - without one, a reference like `requirement--wip` would match every requirement annotation. 

### Resolution

When a WIP ID or reference is resolved, the `wip` portion is replaced with a concrete annotation ID. Resolution MUST preserve the description if one was present. 

For example:
- `user-auth--wip` resolved with ID `a1b2c3d4` becomes `user-auth--a1b2c3d4`
- `requirement-login--wip` resolved with ID `deadbeef` becomes `requirement-login--deadbeef`

## Comparing Resolved References

Once annotations are wired up, the annotation graph uses resolved references. When comparing two resolved references, only the annotation ID matters - the description is purely cosmetic. 

Two resolved references match if and only if their annotation IDs are equal. For example, `requirement-login--a1b2c3d4` and `requirement-different-desc--a1b2c3d4` refer to the same annotation because they share the ID `a1b2c3d4`.

This means descriptions can be updated freely without breaking references. If you rename `requirement-login--a1b2c3d4` to `requirement-user-authentication--a1b2c3d4`, all existing references with that ID will still resolve correctly.

## Source Representation

When converting an ID attribute or node reference back to its source string representation: 

| Type | With Description | Without Description |
|------|------------------|---------------------|
| WIP IdAttribute | `<description>--wip` | `wip` |
| Resolved IdAttribute | `<description>--<id>` | `<id>` |
| WIP NodeReference | `<type>-<description>--wip` | `<type>--wip` |
| Resolved NodeReference | `<type>-<description>--<id>` | `<type>--<id>` |
