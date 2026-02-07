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

**Demo potential:** Show a program that catches a dangling reference bug that
would be silent in Python.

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

**Demo potential:** A "memory visualizer" that shows the arena state as your
program runs. Like a built-in heap profiler.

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

**Demo potential:** An "undo" feature for a small interactive program. Modify
state, then roll back. Time-travel debugging.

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
for ent in keys(positions) {
    if ent in velocities {
        pos = positions[ent]
        vel = velocities[ent]
        pos.x = pos.x + vel.dx
        pos.y = pos.y + vel.dy
    }
}
```

>>> Q: Are there any "special", and minimal, pieces of syntax that help refine/improve this relatively common piece of code that will be written

In other languages you'd reach for a library. In stable, this is just... how
you write code. Handles *are* entity IDs.

**Demo potential:** Tiny ECS game loop — entities with position/velocity,
a physics step, render step. The "interesting demo" for Phase 2.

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

In most languages, using an object as a dictionary key requires implementing
hash/eq. In stable, *every* value already has a unique handle, so you can use
handles as keys naturally:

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

>>> It sounds like I was misunderstanding the some of the map descriptions earlier.
>>> Please explain and expand on the details.

---

## Ranking the Demo Ideas

For Phase 2's "one interesting demo," ranked by impact and feasibility:

1. **Arena visualizer** — print the arena state, show object graph, refcounts.
   Easy to implement, immediately shows what makes stable unique.

2. **ECS mini-game** — entities with components, a game loop. Shows that ECS
   is native to the language. Fun and visual.

3. **Stale handle detection** — contrived example showing a bug that stable
   catches but Python wouldn't. Educational.

4. **Snapshot/undo** — save and restore arena state. Cool but more work.

**Recommendation: Combine 1 + 3.** Write a program that intentionally creates
a dangling reference, catches the stale handle error, and then uses arena
introspection to explain what happened. It's the most *unique* demo — no other
scripting language does this.

>>> I think we should select 1 and 2.
>>> stable runs the mini-game (GOL, or simple bouncing balls sim, or something similar)
>>> serializes (prints json, or simple parseable text) to a file, stream, etc
>>> A visualizer tool in a real lang(Python Pygame, or something similar) takes the data and draws a representation from the mini-game
>>> Draw side by side views(GOL, with arena state next to it, or some other mini-game/representation)
