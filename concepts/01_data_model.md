# Concept 01: Data Model & Handle Semantics

## The Central Question

In Python, `x = [1, 2, 3]` stores a list object on the heap and `x` holds a
reference to it. In stable, **where does the list live, and what does `x` hold?**

Answer: The list lives in a **global value arena** (a slotmap). `x` holds a
**handle** — a (index, generation) pair that points into that arena.

## What Goes in the Arena?

### Option A: Everything is arena-stored
```
x = 42          # arena insert → Handle(slot=0, gen=1), value = Int(42)
y = "hello"     # arena insert → Handle(slot=1, gen=1), value = Str("hello")
z = [1, 2, 3]   # arena insert → Handle(slot=2, gen=1), value = List([...])
```
Pro: Uniform model. "Everything is a handle" is easy to explain.
Con: Integers in an arena? That's a lot of indirection for `x + 1`.

### Option B: Primitives are inline, composites are arena-stored
```
x = 42          # x directly holds Int(42), no arena
y = "hello"     # arena insert → Handle(slot=0, gen=1), value = Str("hello")
z = [1, 2, 3]   # arena insert → Handle(slot=1, gen=1), value = List([...])
```
Pro: Fast for common operations on numbers/bools.
Con: Now we have two kinds of values — breaks "everything is a slotmap."

### Option C: Everything arena-stored, but with small-value optimization
```
# Handles are 64 bits. We can tag them:
#   - If top bit = 0: it's an inline small int (63-bit integer)
#   - If top bit = 1: it's a real arena handle (index + generation)
# Strings, lists, objects always go through the arena.
```
Pro: Fast integers, uniform handle type, preserves the "everything is a handle" story.
Con: Slightly more complex implementation.

**Decision for MVP: Option A (everything arena-stored).** Simplest. We can
optimize later. The language is about the *concept*, not performance.

## What Does a Handle Look Like to the User?

### Option 1: Handles are invisible (Python-like)
```
x = 42
print(x)    # prints "42", user never sees the handle
```
The user thinks in values. Handles are an implementation detail.

### Option 2: Handles are visible but automatic
```
x = 42
print(x)       # prints "42"
print(handle(x))  # prints "Handle(slot=0, gen=1)"
# Users CAN inspect handles but don't need to.
```

### Option 3: Handles are first-class
```
x = 42
h = &x              # h is the raw handle
print(deref(h))     # prints "42"
# Users can store handles in variables, pass them around,
# and the language embraces this.
```

**Decision for MVP: Option 2.** Handles exist, users can peek at them via
introspection, but normal code just looks like a normal scripting language.
This lets us show off the slotmap model without forcing users to think about it
for basic tasks.

## Primitive Types

```
Int      42, -7, 0
Float    3.14, -0.5
Bool     true, false
Str      "hello", "world"
Nil      nil
Handle   (internal, exposed via introspection)
```

## Composite Types (all arena-stored)

```
List     [1, 2, 3]          # a list of handles
Map      {key: value, ...}  # keys are strings, values are handles
>>> keys are anything that can be hashed, values are handles
>>> we want it to be convenient to use various types as keys
Object   obj.field           # named fields, each holding a handle
Fn       fn(x) { x + 1 }   # function, also arena-stored
>>> This arena is fully constructed at runtime of the scipt/file? Or there is some stage of pre-processing(not full compilation)?
```

## Stale Handle Behavior

What happens when a handle's generation doesn't match?

```
x = [1, 2, 3]
h = handle(x)     # save the handle
delete(x)          # remove from arena, bump generation
print(deref(h))    # ???
```

Options:
- **Return nil** (Lua-like, forgiving)
- **Runtime error** ("stale handle" error)
- **Return a sentinel** (a special `Stale` value)

**Decision for MVP: Runtime error.** This is the interesting behavior — it
makes the slotmap visible. "Stale handle" errors are a *feature* of this
language, not a bug. They tell you something went wrong with your data lifetime
management.

## How Lists and Maps Work Internally

A `List` is a Vec of handles. A `Map` is a HashMap<String, Handle>.
Every element inside a composite type is itself a handle into the arena.

```
# x = [1, 2, 3] internally becomes:
#   arena[slot=0] = Int(1)
#   arena[slot=1] = Int(2)
#   arena[slot=2] = Int(3)
#   arena[slot=3] = List([Handle(0,1), Handle(1,1), Handle(2,1)])
#   variable "x" → Handle(slot=3, gen=1)
```

This means aliasing is natural:
```
a = [1, 2, 3]
b = a           # b gets the SAME handle as a
b[0] = 99       # mutates through the handle
print(a[0])     # prints 99 — same underlying list
```

This is Python-like reference semantics, but the mechanism is explicit handles
rather than implicit heap pointers.
