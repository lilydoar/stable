# Concept 05: stable Language Design Summary (v0.2)

## One-Liner
stable is a dynamically-typed scripting language where all values live in a
generational arena and all variables hold handles into that arena.

## Core Principles

1. **Every value is arena-stored.** Ints, strings, lists, maps, functions — all
   inserted into a single global slotmap. No exceptions for MVP.

2. **Variables are name→handle bindings.** A scope is a map from strings to
   handles. Lexical scoping, scope chain for lookup.

3. **Handles are generational.** Each arena slot tracks a generation counter.
   When a value is freed, the generation bumps. Using a stale handle is a
   runtime error. Generation wrap-around (u32, ~4 billion reuses per slot) is
   treated as a panic/abort — it should never happen in practice. Generations
   are invisible to the user; they're an internal safety mechanism.

4. **Reference counting for memory management.** Handles are refcounted.
   Bindings, list/map entries, and closure captures all contribute to refcount.
   Zero refcount → free slot, bump generation.

5. **Closures capture scope references.** A closure shares the scope it was
   defined in. Mutations inside the closure are visible outside, and vice versa.

6. **Introspection is first-class.** Users can inspect handles, query the arena
   state, and examine refcounts. The arena *is* the debugger.

## Type System

Primitive: `Int`, `Float`, `Bool`, `Str`, `Nil`
Composite: `List` (vec of handles), `Map` (handle→handle), `Fn` (closure)

All primitives and Handles are hashable (can be map keys).
Lists and Maps are not hashable (they're mutable).

## User-Facing vs Internal Types

There are **no user-facing structs or packed types**. The user creates maps:
`person = {name: "Alice", age: 30}`. A map *is* the struct equivalent.

The Rust types in the interpreter (`Value`, `Slot`, `Arena`, etc.) are internal
implementation — the user never sees them. They just construct variables and
use them. One benefit of arena storage is that all `Value` enums are the same
size and stored contiguously in the arena's `Vec<Slot>`, which is cache-friendly.

## Syntax Quick Reference

```
# Variables (bare assignment, no let keyword)
x = 42

# Functions (explicit return only, no implicit last-expression)
fn add(a, b) { return a + b }

# Control flow (no parens, braces required)
if x > 0 { ... } else { ... }
for cond { ... }            # conditional loop (replaces while)
for item in list { ... }    # iteration
for k, v in map { ... }     # destructuring iteration
break                       # exit loop
continue                    # skip to next iteration

# String concatenation (no interpolation)
greeting = "hello " + name

# Composites
list = [1, 2, 3]
map = {key: "value", other: 42}
map[42] = "int key"         # any hashable type as key
map.key                     # dot access is sugar for map["key"]

# Modules
import "lib/utils.stbl"           # bare import
import "lib/utils.stbl" as utils  # aliased import

# Introspection
handle(x)        # get handle for x's current value
arena_info()     # arena statistics
type(x)          # type name as string
```

## Standard Library Functions

Not language builtins — regular functions pre-loaded into global scope at
interpreter startup.

| Function       | Description                            |
|----------------|----------------------------------------|
| `print(val)`   | Print to stdout                        |
| `len(val)`     | Length of list or string               |
| `type(val)`    | Type name as string                    |
| `handle(val)`  | Raw handle for a value                 |
| `arena_info()` | Arena stats (size, free slots, etc.)   |
| `arena_slots()`| List of all live slot handles          |
| `refcount(val)`| Reference count of a value             |
| `push(l, v)`   | Append to list                         |
| `delete(val)`  | Explicitly free from arena             |
| `keys(map)`    | List of keys in a map                  |

## Modules

```
# Bare import — all top-level bindings merged into current scope
import "lib/math.stbl"
print(square(5))         # 25

# Aliased import — bindings wrapped in a map
import "lib/math.stbl" as math
print(math.square(5))    # 25
```

- Paths are slash-separated, relative to the importing file's directory
- `.stbl` extension is explicit (no magic suffix resolution)
- Files execute once and are cached — second import reuses cached bindings
- Circular imports are a runtime error
- Imported files run with access to stdlib but not the importer's local variables

## Keywords (16)

`fn` `return` `if` `else` `for` `in` `true` `false` `nil`
`and` `or` `not` `break` `continue` `import` `as`

No `while` (use `for cond { }`). No `let` (bare assignment).

## Implementation Plan (Rust)

### Interpreter Architecture

```
Source (.stbl file)
    → Lexer (tokens)
    → Parser (AST)
    → Tree-walk interpreter
        ├── Arena (SlotMap<Value>)
        ├── Scope chain (Vec<HashMap<String, Handle>>)
        └── Stdlib (pre-loaded functions)
```

Tree-walk interpreter for MVP. No bytecode, no compilation. Keep it simple.
The arena is fully constructed at runtime as statements execute.

### Key Rust Types (sketch)

```rust
// Handle into the arena
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Handle {
    index: u32,
    generation: u32,
}

// Arena entry
struct Slot {
    value: Option<Value>,
    generation: u32,
    refcount: u32,
}

// The arena itself
struct Arena {
    slots: Vec<Slot>,
    free_list: Vec<u32>,
}

// Values — all same enum, stored contiguously in Arena's Vec<Slot>
enum Value {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    Nil,
    List(Vec<Handle>),
    Map(HashMap<Handle, Handle>),   // hashable keys → handle values
    Fn(Function),
}

// A function value
struct Function {
    params: Vec<String>,
    body: Vec<Stmt>,
    captured_scope: ScopeRef,  // shared reference to defining scope
}
```

### Crate Dependencies (minimal)

- No external slotmap crate — we implement our own to learn
- Maybe `logos` or hand-rolled lexer
- Maybe `miette` or `ariadne` for error reporting (nice-to-have)
- Otherwise: zero dependencies is ideal for a toy

## Resolved Questions

1. `for x in map` iterates keys. `for k, v in map` for key-value pairs.
2. Bare assignment (`x = 42`), no `let` keyword.
3. String concatenation only (`"hello " + name`), no interpolation.
4. `delete` is a stdlib function, not a keyword.
5. `break` and `continue` are keywords for loops.

## Demo Plan

Arena visualizer + ECS mini-game in a single Rust binary. The interpreter
runs a Game of Life (or bouncing balls) simulation, and a ratatui TUI renders
the game side-by-side with a live arena state view — directly from the
interpreter's arena, no serialization needed. See
`concepts/04_what_makes_it_interesting.md` for details.
