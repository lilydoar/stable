# Concept 04: What Makes Slotmap-Everything Interesting?

The hardest question: why would someone *want* this? What does a slotmap-native
language give you that Python/Lua/JS don't?

## 1. Stale Handle Detection = Use-After-Free is a Runtime Error, Not UB

In C, use-after-free is undefined behavior. In Python, it can't happen (GC
prevents it). In stable, it's a **well-defined runtime error**:

```stable
x = [1, 2, 3]
h = handle(x)
delete(x)

# Later, something tries to use h:
print(deref(h))    # ERROR: stale handle (slot 0, expected gen 1, found gen 2)
```

This is like Rust's borrow checker but at runtime, and for a dynamic language.
You get safety guarantees that garbage-collected languages *hide* from you.

## 2. Arena Introspection — "Show Me All the Objects"

Because everything lives in one arena, you can inspect the entire object graph:

```stable
x = [1, 2, 3]
y = {name: "Alice", scores: x}

# Dump the whole arena
for slot in arena_slots() {
    info = arena_get(slot)
    print(slot, "→", type(info), "refcount:", refcount(info))
}
# Output:
#   Handle(0,1) → int  refcount: 1
#   Handle(1,1) → int  refcount: 1
#   Handle(2,1) → int  refcount: 1
#   Handle(3,1) → list refcount: 2    ← shared between x and y.scores
#   Handle(4,1) → str  refcount: 1
#   Handle(5,1) → map  refcount: 1
```

This is **debuggability for free**. No special tooling needed — the arena *is*
the debugger. You can answer questions like:
- How many objects are alive right now?
- Which objects have multiple references?
- What's the memory layout of my program?

## 3. Cheap Snapshots and Undo

Since all values live in a flat arena, you can snapshot the entire program state
by cloning the arena + scope chain:

```stable
# Hypothetical builtin
snap = snapshot()

x = 42
mutate_everything()

restore(snap)
# x is back to whatever it was before
```

This is hard in traditional languages (you'd need to deep-clone the entire
heap). In stable, it's just `arena.clone()`.

## 4. Entity-Component Pattern is Native

ECS (Entity Component System) is built on slotmaps. In stable, this pattern
is the natural way to structure data:

```stable
# Entities are just handles
fn new_entity() {
    return handle({})   # empty map, we get back a handle
}

# "Components" are separate maps keyed by entity handle
positions = {}
velocities = {}
healths = {}

# Create entities
player = new_entity()
enemy = new_entity()

# Attach components
positions[player] = {x: 0, y: 0}
velocities[player] = {dx: 1, dy: 0}
healths[player] = {hp: 100}

positions[enemy] = {x: 10, y: 5}
healths[enemy] = {hp: 50}

# System: update positions
for ent in positions {
    if ent in velocities {
        pos = positions[ent]
        vel = velocities[ent]
        pos.x = pos.x + vel.dx
        pos.y = pos.y + vel.dy
    }
}
```

### Potential ECS Syntax Sugar

To improve the common pattern of "iterate entities that have specific
components," one minimal addition: **destructuring `for` with `in`**:

```stable
# Iterate entities that exist in both positions and velocities
for ent, pos in positions {
    if ent in velocities {
        vel = velocities[ent]
        pos.x = pos.x + vel.dx
        pos.y = pos.y + vel.dy
    }
}
```

Beyond this, we keep syntax minimal for MVP and see what patterns emerge. No
query DSL or special ECS keywords — the map/handle model is expressive enough.

## 5. Serialization is Structural

The arena is a flat array of tagged values. Serializing it is straightforward:
walk the arena, emit each slot's type tag + data. Handles are just integer
pairs — no pointer fixup needed.

```stable
# Hypothetical: serialize entire program state to a string
data = serialize()
# ... later, in a different run ...
deserialize(data)
# All objects restored, all handles valid
```

This is like a save/load system for free.

## 6. Handle-Keyed Data Structures

Every value in stable already has a unique handle, so you can use handles as
map keys naturally — no special hash/eq implementation needed:

```stable
metadata = {}
x = [1, 2, 3]
metadata[handle(x)] = "this is the main list"

y = {name: "Alice"}
metadata[handle(y)] = "this is the user record"

# Look up metadata for any object by its handle
print(metadata[handle(x)])    # "this is the main list"
```

This is like Python's `id()` but stable across the program's lifetime (no
reuse until generation wraps).

### How Map Keys Work in Detail

Maps are `HashMap<Handle, Handle>` internally. *Both* keys and values are
handles into the arena. When you write:

```stable
m = {name: "Alice", age: 30}
```

The interpreter creates arena entries for the strings `"name"` and `"age"`,
the string `"Alice"` and the int `30`, then builds a map whose keys and
values are all handles. The map literal syntax `{name: val}` is shorthand
for `{"name": val}` — the bare identifier becomes a string key.

Bracket access `m[expr]` evaluates `expr`, gets its handle, and looks it up
as a key. Dot access `m.field` is sugar for `m["field"]`. Since any hashable
type can be a key, you can do:

```stable
m = {}
m[42] = "int key"
m["hello"] = "string key"
m[true] = "bool key"
m[handle(some_obj)] = "handle key"
```

All primitives (Int, Float, Bool, Str, Nil) and Handles are hashable.
Lists and Maps are *not* hashable (they're mutable).

---

## Demo Plan: Arena Visualizer + ECS Mini-Game

**Selected approach:** Combine ideas 1 (arena visualizer) and 2 (ECS game).

### Architecture
Single Rust binary — the interpreter *is* the visualizer. No cross-language
serialization. The TUI reads arena state directly after each simulation frame.

1. `cargo run examples/gol.stbl` launches the interpreter in TUI mode
2. The interpreter runs one Game of Life (or bouncing balls) frame
3. **ratatui** renders a split terminal layout:
   - Left panel: the game simulation (colored grid cells)
   - Right panel: live arena state (slots, types, refcounts, handle graph)
4. Repeat at ~10fps, user watches the simulation and its memory side-by-side

### Why This is Compelling
- Single ecosystem — everything is Rust, one binary, zero external dependencies
- Terminal-native — runs anywhere, no window manager or Pygame install needed
- The arena visualization makes the "everything is a slotmap" concept tangible
- Side-by-side view: "here's the game, and here's what's actually in memory"
- The interpreter has direct access to its own arena — no serialization needed
