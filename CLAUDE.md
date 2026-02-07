# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Concept

**stable** — a dynamically-typed scripting language where all values live in a generational arena (slotmap) and all variables hold handles into that arena. File extension: `.stbl`.

## Build & Run

```bash
cargo build                              # dev build
cargo build --release                    # optimized build
cargo run -- examples/hello.stbl         # run a program
cargo run -- --tui examples/gol.stbl     # run with TUI arena visualizer
```

## Architecture

Tree-walk interpreter: `Source → Lexer → Parser → Interpreter`

- `src/arena.rs` — Handle (index+generation), Slot, Arena (insert/get/remove/refcount), Value enum, Function/NativeFn types
- `src/lexer.rs` — tokenizer (16 keywords, string/int/float/ident literals, operators)
- `src/ast.rs` — AST node types (Expr, Stmt, BinOp, UnaryOp)
- `src/parser.rs` — recursive descent parser with precedence climbing
- `src/interpreter.rs` — tree-walk evaluator with scope chain, refcounted arena, closure capture
- `src/stdlib.rs` — stdlib functions pre-loaded at startup (print, len, type, handle, arena_info, etc.)
- `src/tui.rs` — ratatui split-panel TUI (output left, arena state right)
- `src/main.rs` — CLI entry point

## Key Design Decisions

- All values arena-stored (no inline primitives for MVP)
- Map keys: any hashable type (primitives + handles). Maps are `Vec<(Handle, Handle)>` internally
- Refcounting for memory management. Stale handle access = runtime error
- `for` is the only loop keyword (`for cond { }` and `for x in iter { }`)
- Explicit `return` only, no implicit last-expression return
- Closures capture full scope chain clone
- Stdlib functions are arena-stored NativeFn values in global scope
- `import "path.stbl"` / `import "path.stbl" as X` — module system with caching and circular detection

## Language Reference

See `concepts/05_design_summary.md` for full syntax, types, keywords (16), and stdlib functions.
