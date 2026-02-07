# Concept 05: stable Language Design Summary (v0.1)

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
   runtime error.

>>> Q: What is the language defined behavior when a handle generation "wraps-around"?
>>> Q: Presumably, this part of the lang is completely invisible to the user.
>>> Q: But what is the "defined behavior" chosen for this?

4. **Reference counting for memory management.** Handles are refcounted.
   Bindings, list/map entries, and closure captures all contribute to refcount.
   Zero refcount → free slot, bump generation.

5. **Closures capture scope references.** A closure shares the scope it was
   defined in. Mutations inside the closure are visible outside, and vice versa.

6. **Introspection is first-class.** Users can inspect handles, query the arena
   state, and examine refcounts. The arena *is* the debugger.

## Type System

Primitive: `Int`, `Float`, `Bool`, `Str`, `Nil`
Composite: `List` (vec of handles), `Map` (string→handle), `Fn` (closure)

## Syntax Quick Reference

```
# Variables
x = 42

# Functions
fn add(a, b) { a + b }

# Control flow (no parens around condition, braces required)
if x > 0 { ... } else { ... }
while cond { ... }
for item in list { ... }

# Composites
list = [1, 2, 3]
map = {key: "value", other: 42}

# Introspection
handle(x)        # get handle for x's current value
arena_info()     # arena statistics
type(x)          # type name as string
```

## Builtins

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
| `keys(map)`    | List of string keys in a map           |

## Keywords (13)

`fn` `return` `if` `else` `while` `for` `in` `true` `false` `nil`
`and` `or` `not`

## Implementation Plan (Rust)

### Interpreter Architecture

```
Source (.stbl file)
    → Lexer (tokens)
    → Parser (AST)
    → Tree-walk interpreter
        ├── Arena (SlotMap<Value>)
        ├── Scope chain (Vec<HashMap<String, Handle>>)
        └── Builtins
```

Tree-walk interpreter for MVP. No bytecode, no compilation. Keep it simple.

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

// Values
enum Value {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    Nil,
    List(Vec<Handle>),
    Map(HashMap<String, Handle>),
    Fn(Function),
}

// A function value
struct Function {
    params: Vec<String>,
    body: Vec<Stmt>,
    captured_scope: ScopeRef,  // shared reference to defining scope
}

>>> I probably missed this/didn't fully absorb from your explanations, but how are structs/packed types represented?
>>> Is the struct management experience completely invisible to the user? Do they just construct their variables and use them?
>>> Presumably, one of the easy benefits of everything living in a generational arena is easy storage of structs in memory contiguous ways.
```

### Crate Dependencies (minimal)

- No external slotmap crate — we implement our own to learn
- Maybe `logos` or hand-rolled lexer
- Maybe `miette` or `ariadne` for error reporting (nice-to-have)
- Otherwise: zero dependencies is ideal for a toy

## Open Questions for Iteration

1. Should `for x in map` iterate keys, values, or key-value pairs?
>>> this should iterate keys
>>> alternative syntax: `for k, v in map` (or variable unpacking)
2. Should there be a `let` keyword, or just bare `x = 42` assignment?
>>> bare assignment
3. String interpolation? `"hello {name}"` or `"hello " + name`?
>>>   `"hello " + name` for simplicity
4. Should `delete` be a builtin or a keyword?
>>> I think delete should be a builtin (or stdlib)
5. Break/continue in loops?
>>> yes, break and continue are essential for loops
