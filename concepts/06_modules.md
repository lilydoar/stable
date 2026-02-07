# Concept 06: Modules and Imports

## Overview

stable supports splitting code across files via `import`. Two forms:

```
import "path/to/file.stbl"           # bare — merges bindings into current scope
import "path/to/file.stbl" as name   # aliased — wraps bindings in a map
```

## Path Resolution

- Paths are **slash-separated** filesystem paths with explicit `.stbl` extension
- Paths resolve **relative to the importing file's directory**, not the working directory
- If `examples/main.stbl` writes `import "lib/math.stbl"`, it resolves to
  `examples/lib/math.stbl` regardless of where you run the interpreter from

## Bare Import

```
# lib/math.stbl
PI = 3
fn square(x) { return x * x }
```

```
# main.stbl
import "lib/math.stbl"
print(square(5))    # 25
print(PI)           # 3
```

All top-level bindings (`PI`, `square`) are copied into the importing scope. Name
collisions silently overwrite — last import wins.

## Aliased Import

```
import "lib/math.stbl" as math
print(math.square(5))    # 25
print(math.PI)           # 3
```

All bindings are wrapped in a map and bound to the alias name. Access via dot
syntax (`math.square`) or bracket syntax (`math["square"]`). This avoids name
collisions and makes the origin of each binding explicit.

Both forms can coexist — you can bare-import one file and alias-import another
(or even the same file both ways).

## Execution Model

When a file is imported:

1. The file is read, tokenized, and parsed
2. It executes in an **isolated scope** — it has access to stdlib functions
   (`print`, `len`, `type`, etc.) but cannot see the importer's local variables
3. After execution, the file's top-level bindings are collected and cached
4. The cached bindings are injected into the importing scope (bare or as map)

Closures defined in the imported file capture the module's scope at definition
time. They work correctly after import — calling an imported function uses its
own captured scope, not the caller's.

## Caching

Files are cached by their canonical filesystem path. If the same file is imported
multiple times (directly or transitively), it **executes only once**. Subsequent
imports reuse the cached bindings.

```
import "utils.stbl"          # executes utils.stbl
import "utils.stbl"          # cache hit — no re-execution, bindings still provided
import "utils.stbl" as U     # cache hit — wraps cached bindings in map
```

## Circular Imports

If file A imports file B which imports file A, this is detected at runtime and
produces an error:

```
circular import detected: 'a.stbl'
```

The interpreter tracks which files are currently being imported (an import stack).
If a file appears on the stack when a new import of it is requested, that's a
cycle.

## Nested Imports

Imports are transitive. If `a.stbl` imports `b.stbl`, and you import `a.stbl`,
you get all of `a`'s top-level bindings — including any bindings that `a`
acquired from `b`.

```
# b.stbl
fn from_b() { return "b" }

# a.stbl
import "b.stbl"
fn from_a() { return "a" }

# main.stbl
import "a.stbl"
from_a()    # "a"
from_b()    # "b" — came through transitively
```

## Keywords

`import` and `as` are keywords (16 total). `import` introduces the statement;
`as` optionally names the alias.

## Arena Interaction

Imported values live in the same global arena as all other values. Imported
handles have their reference counts maintained — the import cache holds references
to keep values alive, and injecting bindings into the importing scope adds
additional references. When the importing scope is popped, the bindings are
dec_ref'd as usual. Cached bindings persist for the interpreter's lifetime.
