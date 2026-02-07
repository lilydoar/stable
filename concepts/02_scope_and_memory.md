# Concept 02: Scope, Binding, and Memory Management

## Variables Are Name → Handle Bindings

A "scope" is just a HashMap<String, Handle>. When you write `x = 42`:
1. `Int(42)` is inserted into the value arena → returns Handle(slot=N, gen=G)
2. The current scope maps `"x"` → Handle(slot=N, gen=G)

```
# Conceptual runtime state after: x = 42; y = "hi"
#
# Arena:
#   slot 0 (gen 1): Int(42)
#   slot 1 (gen 1): Str("hi")
#
# Scope:
#   "x" → Handle(0, 1)
#   "y" → Handle(1, 1)
```

## Lexical Scoping

Scopes nest. Inner scopes can see outer bindings.

```
x = 10
if true {
    y = 20
    print(x + y)   # 30 — x visible from outer scope
}
print(y)            # ERROR: y not defined in this scope
```

Implementation: a scope chain (Vec<HashMap<String, Handle>>). Variable lookup
walks outward. Nothing unusual here — standard lexical scoping.

## What Happens When a Scope Exits?

This is where it gets interesting. When a block scope exits, its local bindings
disappear. But the *values* are still in the arena. Do we clean them up?

### Option A: Reference counting on handles
Each arena slot has a refcount. When a binding is created, increment. When a
scope exits and drops its bindings, decrement. When refcount hits zero, remove
from arena (and bump generation).

```
{
    x = [1, 2, 3]    # list refcount = 1 (from "x")
    y = x             # list refcount = 2 (from "x" and "y")
}                     # scope exits: drop "x" and "y" → refcount = 0 → freed
```

Pro: Deterministic. Simple to implement.
Con: Reference cycles leak (just like Python without its cycle collector).

### Option B: Mark-and-sweep over the arena
Periodically, walk all reachable handles starting from active scope chains.
Anything unreachable gets removed from the arena.

Pro: Handles cycles.
Con: More complex. Pauses.

### Option C: Arenas are append-only, manual `delete`
Never auto-free. The arena just grows. Provide a `delete(x)` builtin for
explicit cleanup. Stale handles are the user's problem.

Pro: Dead simple. Makes the slotmap model very visible.
Con: Leaks by default. Fine for a toy language, weird for real use.

### Option D: Per-scope arenas (region-based)
Each scope gets its own arena. When the scope exits, the entire arena is freed.
Handles from an inner scope become stale in outer scopes.

Pro: Very fast bulk deallocation. Interesting semantics.
Con: Returning values from inner scopes is tricky — you'd need to "promote"
handles to the outer arena.

**Decision for MVP: Option A (refcounting).** It's simple, deterministic, and
good enough. Cycles won't matter for toy programs. We can note that a real
version would add cycle detection.

## Reassignment

```
x = 42          # arena[0] = Int(42), scope: x → Handle(0,1)
x = "hello"     # arena[1] = Str("hello"), scope: x → Handle(1,1)
                # arena[0] refcount drops to 0 → freed, gen bumped
```

Reassignment drops the old binding (decrements refcount) and creates a new one.
The old value may or may not survive depending on whether other handles point
to it.

## Closures and Handle Capture

When a function closes over a variable, it captures the *handle*, not the value.

```
x = 10
inc = fn() { x = x + 1 }
inc()
print(x)   # 11 — closure mutated through the captured handle
```

Wait — this is tricky. `x` is a name in the scope, not a handle to a mutable
cell. If `x = x + 1` creates a *new* arena entry... then the closure's `x`
diverges from the outer `x`.

Two designs:

### Capture by handle (reference semantics)
The closure captures the *handle that x currently points to*. But `x = x + 1`
rebinds `x` to a new handle, so the outer `x` doesn't see the change.
This is how Python works (and it's confusing there too).

### Capture by scope reference
The closure holds a reference to the *scope* (or a shared scope cell).
`x = x + 1` in the closure updates the scope entry, which is shared.
This is how JavaScript `let` works.

**Decision for MVP: Capture by scope reference.** It's more intuitive. The
closure shares the binding, not just the handle. If you mutate `x` inside the
closure, the outer scope sees it.

## Refcount Details

What increments the refcount:
- Creating a variable binding (`x = val`)
- Storing a handle in a list/map element
- A closure capturing a scope that contains the binding

What decrements the refcount:
- Variable goes out of scope
- Variable is reassigned
- List/map element is overwritten or the container is freed
- Closure is freed

When refcount hits 0:
- Value is removed from arena
- Slot generation is bumped
- Any outstanding handles to this slot become "stale"
