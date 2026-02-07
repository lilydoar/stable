use std::collections::HashMap;

use crate::arena::{Handle, HashKey, Value};
use crate::interpreter::Interpreter;

pub fn register_all(interp: &mut Interpreter) {
    interp.define_native("print", native_print);
    interp.define_native("len", native_len);
    interp.define_native("type", native_type);
    interp.define_native("handle", native_handle);
    interp.define_native("arena_info", native_arena_info);
    interp.define_native("arena_slots", native_arena_slots);
    interp.define_native("refcount", native_refcount);
    interp.define_native("push", native_push);
    interp.define_native("delete", native_delete);
    interp.define_native("keys", native_keys);
    interp.define_native("frame", native_frame);
    interp.define_native("str", native_str);
    interp.define_native("clear", native_clear);
    interp.define_native("dump", native_dump);
    interp.define_native("assert", native_assert);
    interp.define_native("trace", native_trace);
}

fn native_print(interp: &mut Interpreter, args: Vec<Handle>) -> Result<Handle, String> {
    let parts: Vec<String> = args
        .iter()
        .map(|h| {
            interp
                .arena
                .get(*h)
                .map(|v| v.display(&interp.arena))
                .unwrap_or_else(|| "<stale>".to_string())
        })
        .collect();
    let line = parts.join(" ");
    if !interp.tui_mode {
        println!("{}", line);
    }
    interp.output.push(line);
    Ok(interp.arena.insert(Value::Nil))
}

fn native_len(interp: &mut Interpreter, args: Vec<Handle>) -> Result<Handle, String> {
    if args.len() != 1 {
        return Err("len() takes exactly 1 argument".to_string());
    }
    let val = interp.arena.get(args[0]).ok_or("stale handle (value was freed from arena)")?;
    let len = match val {
        Value::List(items) => items.len() as i64,
        Value::Str(s) => s.len() as i64,
        Value::Map(entries) => entries.len() as i64,
        _ => return Err(format!("len() cannot measure {} (expected list, str, or map)", val.type_name())),
    };
    Ok(interp.arena.insert(Value::Int(len)))
}

fn native_type(interp: &mut Interpreter, args: Vec<Handle>) -> Result<Handle, String> {
    if args.len() != 1 {
        return Err("type() takes exactly 1 argument".to_string());
    }
    let val = interp.arena.get(args[0]).ok_or("stale handle (value was freed from arena)")?;
    let name = val.type_name().to_string();
    Ok(interp.arena.insert(Value::Str(name)))
}

fn native_handle(interp: &mut Interpreter, args: Vec<Handle>) -> Result<Handle, String> {
    if args.len() != 1 {
        return Err("handle() takes exactly 1 argument".to_string());
    }
    let h = args[0];
    Ok(interp.arena.insert(Value::Str(format!("{}", h))))
}

fn native_arena_info(interp: &mut Interpreter, args: Vec<Handle>) -> Result<Handle, String> {
    if !args.is_empty() {
        return Err("arena_info() takes no arguments".to_string());
    }
    let live = interp.arena.live_slot_count();
    let total = interp.arena.total_slots();
    let free = interp.arena.free_slot_count();

    // Build a map: {size: N, total: N, free: N}
    let size_k = interp.arena.insert(Value::Str("size".to_string()));
    let size_v = interp.arena.insert(Value::Int(live as i64));
    let total_k = interp.arena.insert(Value::Str("total".to_string()));
    let total_v = interp.arena.insert(Value::Int(total as i64));
    let free_k = interp.arena.insert(Value::Str("free".to_string()));
    let free_v = interp.arena.insert(Value::Int(free as i64));

    let mut map = HashMap::new();
    map.insert(HashKey::Str("size".to_string()), (size_k, size_v));
    map.insert(HashKey::Str("total".to_string()), (total_k, total_v));
    map.insert(HashKey::Str("free".to_string()), (free_k, free_v));
    Ok(interp.arena.insert(Value::Map(map)))
}

fn native_arena_slots(interp: &mut Interpreter, args: Vec<Handle>) -> Result<Handle, String> {
    if !args.is_empty() {
        return Err("arena_slots() takes no arguments".to_string());
    }
    let handles = interp.arena.live_handles();
    let handle_strs: Vec<Handle> = handles
        .iter()
        .map(|h| interp.arena.insert(Value::Str(format!("{}", h))))
        .collect();
    Ok(interp.arena.insert(Value::List(handle_strs)))
}

fn native_refcount(interp: &mut Interpreter, args: Vec<Handle>) -> Result<Handle, String> {
    if args.len() != 1 {
        return Err("refcount() takes exactly 1 argument".to_string());
    }
    let rc = interp
        .arena
        .refcount(args[0])
        .ok_or("stale handle (value was freed from arena)")?;
    Ok(interp.arena.insert(Value::Int(rc as i64)))
}

fn native_push(interp: &mut Interpreter, args: Vec<Handle>) -> Result<Handle, String> {
    if args.len() != 2 {
        return Err("push() takes exactly 2 arguments".to_string());
    }
    let list_h = args[0];
    let val_h = args[1];

    let val = interp.arena.get(list_h).ok_or("stale handle (value was freed from arena)")?.clone();
    match val {
        Value::List(mut items) => {
            interp.arena.inc_ref(val_h);
            items.push(val_h);
            if let Some(v) = interp.arena.get_mut(list_h) {
                *v = Value::List(items);
            }
        }
        _ => return Err("push() first argument must be a list".to_string()),
    }
    Ok(interp.arena.insert(Value::Nil))
}

fn native_delete(interp: &mut Interpreter, args: Vec<Handle>) -> Result<Handle, String> {
    if args.len() != 1 {
        return Err("delete() takes exactly 1 argument".to_string());
    }
    interp.arena.remove(args[0]);
    Ok(interp.arena.insert(Value::Nil))
}

fn native_keys(interp: &mut Interpreter, args: Vec<Handle>) -> Result<Handle, String> {
    if args.len() != 1 {
        return Err("keys() takes exactly 1 argument".to_string());
    }
    let val = interp.arena.get(args[0]).ok_or("stale handle (value was freed from arena)")?.clone();
    match val {
        Value::Map(entries) => {
            let key_handles: Vec<Handle> = entries.values().map(|(k, _)| {
                interp.arena.inc_ref(*k);
                *k
            }).collect();
            Ok(interp.arena.insert(Value::List(key_handles)))
        }
        _ => Err("keys() argument must be a map".to_string()),
    }
}

fn native_frame(interp: &mut Interpreter, args: Vec<Handle>) -> Result<Handle, String> {
    if !args.is_empty() {
        return Err("frame() takes no arguments".to_string());
    }
    // Invoke TUI frame callback if present (take/put to avoid borrow conflict)
    if let Some(mut cb) = interp.frame_callback.take() {
        let result = cb(interp);
        interp.frame_callback = Some(cb);
        result?;
    }
    interp.frame_requested = true;
    Ok(interp.arena.insert(Value::Nil))
}

fn native_clear(interp: &mut Interpreter, args: Vec<Handle>) -> Result<Handle, String> {
    if !args.is_empty() {
        return Err("clear() takes no arguments".to_string());
    }
    interp.output.clear();
    Ok(interp.arena.insert(Value::Nil))
}

fn native_str(interp: &mut Interpreter, args: Vec<Handle>) -> Result<Handle, String> {
    if args.len() != 1 {
        return Err("str() takes exactly 1 argument".to_string());
    }
    let val = interp.arena.get(args[0]).ok_or("stale handle (value was freed from arena)")?;
    let s = val.display(&interp.arena);
    Ok(interp.arena.insert(Value::Str(s)))
}

// dump() — print full arena state to stdout (or TUI output) for debugging
fn native_dump(interp: &mut Interpreter, args: Vec<Handle>) -> Result<Handle, String> {
    if !args.is_empty() {
        return Err("dump() takes no arguments".to_string());
    }

    let live = interp.arena.live_slot_count();
    let total = interp.arena.total_slots();
    let free = interp.arena.free_slot_count();

    let mut lines = vec![
        format!("=== Arena Dump ==="),
        format!("Live: {}  Total: {}  Free: {}", live, total, free),
        format!("{:<8} {:<6} {:<4} {}", "Slot", "Type", "RC", "Value"),
        format!("{}", "-".repeat(40)),
    ];

    let handles = interp.arena.live_handles();
    for h in &handles {
        let val = interp.arena.get(*h);
        let type_name = val.map(|v| v.type_name()).unwrap_or("???");
        let rc = interp.arena.refcount(*h).unwrap_or(0);
        let preview = val
            .map(|v| {
                let s = v.display(&interp.arena);
                if s.len() > 30 { format!("{}...", &s[..27]) } else { s }
            })
            .unwrap_or_else(|| "???".to_string());
        lines.push(format!("{:<8} {:<6} {:<4} {}", h.index, type_name, rc, preview));
    }

    for line in &lines {
        if !interp.tui_mode {
            println!("{}", line);
        }
        interp.output.push(line.clone());
        interp.log(line);
    }

    Ok(interp.arena.insert(Value::Nil))
}

// assert(cond, msg?) — runtime assertion, errors if condition is falsy
fn native_assert(interp: &mut Interpreter, args: Vec<Handle>) -> Result<Handle, String> {
    if args.is_empty() || args.len() > 2 {
        return Err("assert() takes 1-2 arguments".to_string());
    }

    let val = interp.arena.get(args[0]).ok_or("stale handle (value was freed from arena)")?;
    let truthy = match val {
        Value::Nil => false,
        Value::Bool(b) => *b,
        Value::Int(n) => *n != 0,
        _ => true,
    };

    if !truthy {
        let msg = if args.len() == 2 {
            interp.arena.get(args[1])
                .map(|v| v.display(&interp.arena))
                .unwrap_or_else(|| "assertion failed".to_string())
        } else {
            "assertion failed".to_string()
        };
        return Err(format!("assertion failed: {}", msg));
    }

    Ok(interp.arena.insert(Value::Nil))
}

// trace(args...) — write to debug log file only, doesn't affect output
fn native_trace(interp: &mut Interpreter, args: Vec<Handle>) -> Result<Handle, String> {
    let parts: Vec<String> = args
        .iter()
        .map(|h| {
            interp.arena.get(*h)
                .map(|v| v.display(&interp.arena))
                .unwrap_or_else(|| "<stale>".to_string())
        })
        .collect();
    let line = format!("[trace] {}", parts.join(" "));
    interp.log(&line);
    Ok(interp.arena.insert(Value::Nil))
}
