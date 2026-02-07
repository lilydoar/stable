use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Handle {
    pub index: u32,
    pub generation: u32,
}

impl fmt::Display for Handle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Handle({}, {})", self.index, self.generation)
    }
}

#[derive(Clone, Debug)]
pub enum Value {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    Nil,
    List(Vec<Handle>),
    Map(HashMap<HashKey, (Handle, Handle)>), // hash key -> (key handle, value handle)
    Fn(Function),
    NativeFn(NativeFn),
}

impl Value {
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Int(_) => "int",
            Value::Float(_) => "float",
            Value::Bool(_) => "bool",
            Value::Str(_) => "str",
            Value::Nil => "nil",
            Value::List(_) => "list",
            Value::Map(_) => "map",
            Value::Fn(_) => "fn",
            Value::NativeFn(_) => "fn",
        }
    }

    #[allow(dead_code)]
    pub fn is_hashable(&self) -> bool {
        matches!(
            self,
            Value::Int(_) | Value::Float(_) | Value::Bool(_) | Value::Str(_) | Value::Nil
        )
    }

    pub fn display(&self, arena: &Arena) -> String {
        match self {
            Value::Int(n) => n.to_string(),
            Value::Float(f) => format!("{}", f),
            Value::Bool(b) => b.to_string(),
            Value::Str(s) => s.clone(),
            Value::Nil => "nil".to_string(),
            Value::List(items) => {
                let parts: Vec<String> = items
                    .iter()
                    .map(|h| match arena.get(*h) {
                        Some(v) => v.display(arena),
                        None => "<stale>".to_string(),
                    })
                    .collect();
                format!("[{}]", parts.join(", "))
            }
            Value::Map(entries) => {
                let parts: Vec<String> = entries
                    .values()
                    .map(|(k, v)| {
                        let ks = arena.get(*k).map(|v| v.display(arena)).unwrap_or("<stale>".to_string());
                        let vs = arena.get(*v).map(|v| v.display(arena)).unwrap_or("<stale>".to_string());
                        format!("{}: {}", ks, vs)
                    })
                    .collect();
                format!("{{{}}}", parts.join(", "))
            }
            Value::Fn(f) => format!("<fn {}>", f.name.as_deref().unwrap_or("anonymous")),
            Value::NativeFn(f) => format!("<fn {}>", f.name),
        }
    }
}

// Hash a value for use as map key — only hashable types
pub fn value_hash_key(val: &Value) -> Option<HashKey> {
    match val {
        Value::Int(n) => Some(HashKey::Int(*n)),
        Value::Float(f) => Some(HashKey::Float(f.to_bits())),
        Value::Bool(b) => Some(HashKey::Bool(*b)),
        Value::Str(s) => Some(HashKey::Str(s.clone())),
        Value::Nil => Some(HashKey::Nil),
        _ => None,
    }
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum HashKey {
    Int(i64),
    Float(u64), // stored as bits for hashing
    Bool(bool),
    Str(String),
    Nil,
}

use crate::ast::Stmt;

#[derive(Clone, Debug)]
pub struct Function {
    pub name: Option<String>,
    pub params: Vec<String>,
    pub body: Rc<Vec<Stmt>>,
    pub captured_scope: Vec<HashMap<String, Handle>>,
}

pub type NativeFnPtr = fn(&mut crate::interpreter::Interpreter, Vec<Handle>) -> Result<Handle, String>;

#[derive(Clone)]
pub struct NativeFn {
    pub name: String,
    pub func: NativeFnPtr,
}

impl fmt::Debug for NativeFn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "NativeFn({})", self.name)
    }
}

struct Slot {
    value: Option<Value>,
    generation: u32,
    refcount: u32,
}

pub struct Arena {
    slots: Vec<Slot>,
    free_list: Vec<u32>,
}

impl Arena {
    pub fn new() -> Self {
        Arena {
            slots: Vec::new(),
            free_list: Vec::new(),
        }
    }

    pub fn insert(&mut self, value: Value) -> Handle {
        if let Some(index) = self.free_list.pop() {
            let slot = &mut self.slots[index as usize];
            slot.value = Some(value);
            slot.refcount = 1;
            Handle {
                index,
                generation: slot.generation,
            }
        } else {
            let index = self.slots.len() as u32;
            self.slots.push(Slot {
                value: Some(value),
                generation: 0,
                refcount: 1,
            });
            Handle {
                index,
                generation: 0,
            }
        }
    }

    pub fn get(&self, handle: Handle) -> Option<&Value> {
        let slot = self.slots.get(handle.index as usize)?;
        if slot.generation != handle.generation {
            return None;
        }
        slot.value.as_ref()
    }

    pub fn get_mut(&mut self, handle: Handle) -> Option<&mut Value> {
        let slot = self.slots.get_mut(handle.index as usize)?;
        if slot.generation != handle.generation {
            return None;
        }
        slot.value.as_mut()
    }

    pub fn remove(&mut self, handle: Handle) -> Option<Value> {
        let slot = self.slots.get_mut(handle.index as usize)?;
        if slot.generation != handle.generation {
            return None;
        }
        let value = slot.value.take();
        slot.generation = slot.generation.wrapping_add(1);
        slot.refcount = 0;
        self.free_list.push(handle.index);
        value
    }

    pub fn inc_ref(&mut self, handle: Handle) {
        if let Some(slot) = self.slots.get_mut(handle.index as usize) {
            if slot.generation == handle.generation {
                slot.refcount += 1;
            }
        }
    }

    pub fn dec_ref(&mut self, handle: Handle) -> bool {
        if let Some(slot) = self.slots.get_mut(handle.index as usize) {
            if slot.generation == handle.generation && slot.refcount > 0 {
                slot.refcount -= 1;
                if slot.refcount == 0 {
                    slot.value.take();
                    slot.generation = slot.generation.wrapping_add(1);
                    self.free_list.push(handle.index);
                    return true; // was freed
                }
            }
        }
        false
    }

    pub fn refcount(&self, handle: Handle) -> Option<u32> {
        let slot = self.slots.get(handle.index as usize)?;
        if slot.generation != handle.generation {
            return None;
        }
        Some(slot.refcount)
    }

    #[allow(dead_code)]
    pub fn is_valid(&self, handle: Handle) -> bool {
        self.slots
            .get(handle.index as usize)
            .map(|s| s.generation == handle.generation && s.value.is_some())
            .unwrap_or(false)
    }

    pub fn live_slot_count(&self) -> usize {
        self.slots.iter().filter(|s| s.value.is_some()).count()
    }

    pub fn total_slots(&self) -> usize {
        self.slots.len()
    }

    pub fn free_slot_count(&self) -> usize {
        self.free_list.len()
    }

    pub fn live_handles(&self) -> Vec<Handle> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(i, slot)| {
                if slot.value.is_some() {
                    Some(Handle {
                        index: i as u32,
                        generation: slot.generation,
                    })
                } else {
                    None
                }
            })
            .collect()
    }
}
