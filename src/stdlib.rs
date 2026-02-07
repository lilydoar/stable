use crate::arena::{Handle, Value, value_hash_key};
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
    let val = interp.arena.get(args[0]).ok_or("Stale handle")?;
    let len = match val {
        Value::List(items) => items.len() as i64,
        Value::Str(s) => s.len() as i64,
        Value::Map(entries) => entries.len() as i64,
        _ => return Err(format!("Cannot get length of {}", val.type_name())),
    };
    Ok(interp.arena.insert(Value::Int(len)))
}

fn native_type(interp: &mut Interpreter, args: Vec<Handle>) -> Result<Handle, String> {
    if args.len() != 1 {
        return Err("type() takes exactly 1 argument".to_string());
    }
    let val = interp.arena.get(args[0]).ok_or("Stale handle")?;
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

    let map = Value::Map(vec![(size_k, size_v), (total_k, total_v), (free_k, free_v)]);
    Ok(interp.arena.insert(map))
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
        .ok_or("Stale handle")?;
    Ok(interp.arena.insert(Value::Int(rc as i64)))
}

fn native_push(interp: &mut Interpreter, args: Vec<Handle>) -> Result<Handle, String> {
    if args.len() != 2 {
        return Err("push() takes exactly 2 arguments".to_string());
    }
    let list_h = args[0];
    let val_h = args[1];

    let val = interp.arena.get(list_h).ok_or("Stale handle")?.clone();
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
    let val = interp.arena.get(args[0]).ok_or("Stale handle")?.clone();
    match val {
        Value::Map(entries) => {
            let key_handles: Vec<Handle> = entries.iter().map(|(k, _)| {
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
    let val = interp.arena.get(args[0]).ok_or("Stale handle")?;
    let s = val.display(&interp.arena);
    Ok(interp.arena.insert(Value::Str(s)))
}
