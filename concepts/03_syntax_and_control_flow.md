# Concept 03: Syntax, Control Flow, and Functions

## Design Goals for Syntax

- Python-ish feel (readable, low ceremony)
- Brace-delimited blocks (avoids indentation-sensitivity parser complexity)
- Semicolons optional (newline-terminated statements)
- Minimal keywords

## Hello World

```stable
print("hello, world")
```

## Variables and Expressions

```stable
x = 42
name = "stable"
pi = 3.14
alive = true
nothing = nil

# Arithmetic
sum = x + 8
greeting = "hello " + name    # string concatenation

# Comparison
bigger = x > 10     # true
same = x == 42      # true
```

## Blocks and Control Flow

```stable
# If / else
if x > 0 {
    print("positive")
} else if x == 0 {
    print("zero")
} else {
    print("negative")
}

# Conditional loop (replaces while — `for` is the only loop keyword)
i = 0
for i < 10 {
    print(i)
    i = i + 1
}

# For-each over a list
items = [1, 2, 3, 4, 5]
for item in items {
    print(item)
}

# For-each over a map (iterates keys by default)
m = {name: "Alice", age: 30}
for key in m {
    print(key + ": " + m[key])
}

# Destructuring iteration over a map (key-value pairs)
for k, v in m {
    print(k + " = " + v)
}

# Break and continue
for i < 100 {
    if i % 2 == 0 {
        i = i + 1
        continue
    }
    if i > 20 {
        break
    }
    print(i)
    i = i + 1
}
```

No parentheses required around conditions (Go/Rust style).
`for` is the only loop keyword — it handles both conditional and iterative loops.

## Functions

```stable
fn add(a, b) {
    return a + b
}

result = add(10, 20)
print(result)    # 30
```

Functions are values (arena-stored, like everything else):
```stable
fn make_adder(n) {
    return fn(x) { return n + x }
}

add5 = make_adder(5)
print(add5(10))    # 15
```

Functions use explicit `return` only. No implicit last-expression return.
Functions that don't `return` a value return `nil`.

## Functions Are Arena-Stored

```stable
fn greet(name) {
    print("hello " + name)
}

# greet is a handle into the arena, just like any other value
h = handle(greet)
print(h)    # Handle(slot=N, gen=G)

# You can alias functions
say_hi = greet
say_hi("world")    # "hello world"
```

## Maps

```stable
# Map literal (string keys via shorthand)
person = {
    name: "Alice",
    age: 30
}

print(person.name)      # "Alice"  (dot access — sugar for person["name"])
print(person["age"])     # 30      (bracket access)

# Mutation
person.age = 31
person["email"] = "alice@example.com"

# Any hashable type can be a key
counts = {}
counts[42] = "forty-two"
counts[true] = "yes"
counts[handle(person)] = "person metadata"
```

Map keys can be any hashable value (primitives + handles). Dot access is
sugar for string-key lookup. Bracket access works with any key type.

## Lists

```stable
nums = [1, 2, 3]
print(nums[0])       # 1
print(len(nums))     # 3

nums = nums + [4, 5]   # concatenation
# or: push(nums, 4)    # mutating append

for n in nums {
    print(n * n)
}
```

## Fibonacci (complete example)

```stable
fn fib(n) {
    if n <= 1 {
        return n
    }
    return fib(n - 1) + fib(n - 2)
}

i = 0
for i < 10 {
    print(fib(i))
    i = i + 1
}
# Output: 0 1 1 2 3 5 8 13 21 34
```

## FizzBuzz

```stable
i = 1
for i <= 100 {
    if i % 15 == 0 {
        print("FizzBuzz")
    } else if i % 3 == 0 {
        print("Fizz")
    } else if i % 5 == 0 {
        print("Buzz")
    } else {
        print(i)
    }
    i = i + 1
}
```

## A Small "OOP-like" Example

No classes — just maps with function fields (prototype style):

```stable
fn new_counter(start) {
    self = {
        count: start
    }
    self.inc = fn() {
        self.count = self.count + 1
    }
    self.get = fn() {
        return self.count
    }
    return self
}

c = new_counter(0)
c.inc()
c.inc()
c.inc()
print(c.get())    # 3
```

This works because closures capture the scope containing `self`, so
`self.count` always refers to the same map.

## Standard Library Functions

These are not language builtins — they are regular functions pre-loaded into
the global scope at interpreter startup. From the user's perspective, they're
just functions that already exist.

```
print(val)          # print to stdout
len(val)            # length of list or string
type(val)           # returns "int", "float", "str", "bool", "nil", "list", "map", "fn"
handle(val)         # returns the raw Handle for a variable's value
arena_info()        # returns map of arena stats {size: N, free_slots: N, ...}
arena_slots()       # list of all live slot handles
refcount(val)       # reference count of a value
push(list, val)     # append to list
delete(handle)      # explicitly remove a value from the arena
keys(map)           # list of keys in a map
```

## Modules

```stable
# Bare import — all top-level bindings available directly
import "lib/math.stbl"
print(square(5))

# Aliased import — bindings accessed through a map
import "lib/math.stbl" as math
print(math.square(5))
```

Paths are relative to the importing file's directory. Files are cached (execute
once). See `concepts/06_modules.md` for full details.

## Keywords (16)

```
fn, return, if, else, for, in, true, false, nil, and, or, not, break, continue, import, as
```

Deliberately small. `for` is the only loop keyword (no `while`).
