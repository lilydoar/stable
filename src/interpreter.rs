use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;

use crate::arena::{Arena, Function, Handle, NativeFn, Value, value_hash_key};
use crate::ast::{BinOp, Expr, Stmt, UnaryOp};

enum ControlFlow {
    None,
    Return(Handle),
    Break,
    Continue,
}

pub struct Interpreter {
    pub arena: Arena,
    scopes: Vec<HashMap<String, Handle>>,
    pub output: Vec<String>,       // captured output for TUI mode
    pub frame_requested: bool,     // set by frame() stdlib call
    pub tui_mode: bool,            // suppress stdout when true
    pub debug_log: Option<String>, // path to debug log file
}

impl Interpreter {
    pub fn new() -> Self {
        let mut interp = Interpreter {
            arena: Arena::new(),
            scopes: vec![HashMap::new()],
            output: Vec::new(),
            frame_requested: false,
            tui_mode: false,
            debug_log: None,
        };
        crate::stdlib::register_all(&mut interp);
        interp
    }

    pub fn log(&self, msg: &str) {
        if let Some(ref path) = self.debug_log {
            if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
                let _ = writeln!(f, "{}", msg);
            }
        }
    }

    pub fn run(&mut self, program: &[Stmt]) -> Result<(), String> {
        for stmt in program {
            let cf = self.exec_stmt(stmt)?;
            match cf {
                ControlFlow::None => {}
                ControlFlow::Return(_) => break,
                ControlFlow::Break => return Err("'break' outside of loop".to_string()),
                ControlFlow::Continue => return Err("'continue' outside of loop".to_string()),
            }
        }
        Ok(())
    }

    // Run one statement at a time, returning true if frame was requested
    pub fn step(&mut self, program: &[Stmt], pc: &mut usize) -> Result<bool, String> {
        if *pc >= program.len() {
            return Ok(false);
        }
        let stmt = &program[*pc];
        let cf = self.exec_stmt(stmt)?;
        *pc += 1;
        match cf {
            ControlFlow::Return(_) => *pc = program.len(),
            ControlFlow::Break => return Err("'break' outside of loop".to_string()),
            ControlFlow::Continue => return Err("'continue' outside of loop".to_string()),
            ControlFlow::None => {}
        }
        if self.frame_requested {
            self.frame_requested = false;
            return Ok(true);
        }
        Ok(false)
    }

    pub fn is_done(&self, program: &[Stmt], pc: usize) -> bool {
        pc >= program.len()
    }

    pub fn define_native(&mut self, name: &str, func: crate::arena::NativeFnPtr) {
        let handle = self.arena.insert(Value::NativeFn(NativeFn {
            name: name.to_string(),
            func,
        }));
        self.scopes[0].insert(name.to_string(), handle);
    }

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        if let Some(scope) = self.scopes.pop() {
            for (_, handle) in scope {
                self.arena.dec_ref(handle);
            }
        }
    }

    fn lookup_var(&self, name: &str) -> Result<Handle, String> {
        for scope in self.scopes.iter().rev() {
            if let Some(&handle) = scope.get(name) {
                return Ok(handle);
            }
        }
        Err(format!("Undefined variable: '{}'", name))
    }

    fn set_var(&mut self, name: &str, handle: Handle) {
        // Check if it exists in any scope (for reassignment)
        for scope in self.scopes.iter_mut().rev() {
            if let Some(old) = scope.get(name).copied() {
                self.arena.dec_ref(old);
                self.arena.inc_ref(handle);
                scope.insert(name.to_string(), handle);
                return;
            }
        }
        // New variable in current scope
        self.arena.inc_ref(handle);
        self.scopes
            .last_mut()
            .unwrap()
            .insert(name.to_string(), handle);
    }

    fn get_value(&self, handle: Handle) -> Result<&Value, String> {
        self.arena
            .get(handle)
            .ok_or_else(|| format!("Stale handle: {}", handle))
    }

    fn clone_value(&self, handle: Handle) -> Result<Value, String> {
        Ok(self.get_value(handle)?.clone())
    }

    fn exec_stmt(&mut self, stmt: &Stmt) -> Result<ControlFlow, String> {
        match stmt {
            Stmt::Expr(expr) => {
                let h = self.eval_expr(expr)?;
                self.arena.dec_ref(h);
                Ok(ControlFlow::None)
            }
            Stmt::Assign(name, expr) => {
                let h = self.eval_expr(expr)?;
                self.set_var(name, h);
                // eval_expr returns a handle with +1 ref, set_var does its own inc/dec
                self.arena.dec_ref(h);
                Ok(ControlFlow::None)
            }
            Stmt::IndexAssign(obj_expr, idx_expr, val_expr) => {
                let obj_h = self.eval_expr(obj_expr)?;
                let idx_h = self.eval_expr(idx_expr)?;
                let val_h = self.eval_expr(val_expr)?;

                let obj_val = self.clone_value(obj_h)?;
                match obj_val {
                    Value::List(mut items) => {
                        let idx_val = self.clone_value(idx_h)?;
                        let idx = match idx_val {
                            Value::Int(i) => i,
                            _ => return Err("List index must be an integer".to_string()),
                        };
                        let idx = if idx < 0 {
                            (items.len() as i64 + idx) as usize
                        } else {
                            idx as usize
                        };
                        if idx >= items.len() {
                            return Err(format!("Index {} out of bounds (len {})", idx, items.len()));
                        }
                        let old = items[idx];
                        self.arena.dec_ref(old);
                        self.arena.inc_ref(val_h);
                        items[idx] = val_h;
                        if let Some(v) = self.arena.get_mut(obj_h) {
                            *v = Value::List(items);
                        }
                    }
                    Value::Map(mut entries) => {
                        // Find or insert key
                        let idx_val = self.clone_value(idx_h)?;
                        let key = value_hash_key(&idx_val)
                            .ok_or("Map key must be a hashable type")?;

                        let mut found = false;
                        for (k, v) in entries.iter_mut() {
                            let kval = self.clone_value(*k)?;
                            if value_hash_key(&kval) == Some(key.clone()) {
                                self.arena.dec_ref(*v);
                                self.arena.inc_ref(val_h);
                                *v = val_h;
                                found = true;
                                break;
                            }
                        }
                        if !found {
                            self.arena.inc_ref(idx_h);
                            self.arena.inc_ref(val_h);
                            entries.push((idx_h, val_h));
                        }
                        if let Some(v) = self.arena.get_mut(obj_h) {
                            *v = Value::Map(entries);
                        }
                    }
                    _ => return Err("Cannot index-assign into this type".to_string()),
                }

                self.arena.dec_ref(obj_h);
                self.arena.dec_ref(idx_h);
                self.arena.dec_ref(val_h);
                Ok(ControlFlow::None)
            }
            Stmt::DotAssign(obj_expr, field, val_expr) => {
                // Desugar to index assign with string key
                let str_expr = Expr::StrLit(field.clone());
                self.exec_stmt(&Stmt::IndexAssign(obj_expr.clone(), str_expr, val_expr.clone()))
            }
            Stmt::If(cond, then_body, else_body) => {
                let cond_h = self.eval_expr(cond)?;
                let truthy = self.is_truthy(cond_h)?;
                self.arena.dec_ref(cond_h);

                if truthy {
                    self.push_scope();
                    for s in then_body {
                        let cf = self.exec_stmt(s)?;
                        match cf {
                            ControlFlow::None => {}
                            other => {
                                self.pop_scope();
                                return Ok(other);
                            }
                        }
                    }
                    self.pop_scope();
                } else if let Some(else_body) = else_body {
                    self.push_scope();
                    for s in else_body {
                        let cf = self.exec_stmt(s)?;
                        match cf {
                            ControlFlow::None => {}
                            other => {
                                self.pop_scope();
                                return Ok(other);
                            }
                        }
                    }
                    self.pop_scope();
                }
                Ok(ControlFlow::None)
            }
            Stmt::ForCond(cond, body) => {
                loop {
                    let cond_h = self.eval_expr(cond)?;
                    let truthy = self.is_truthy(cond_h)?;
                    self.arena.dec_ref(cond_h);
                    if !truthy {
                        break;
                    }

                    self.push_scope();
                    let mut should_break = false;
                    for s in body {
                        let cf = self.exec_stmt(s)?;
                        match cf {
                            ControlFlow::None => {}
                            ControlFlow::Break => {
                                should_break = true;
                                break;
                            }
                            ControlFlow::Continue => break,
                            ControlFlow::Return(h) => {
                                self.pop_scope();
                                return Ok(ControlFlow::Return(h));
                            }
                        }
                    }
                    self.pop_scope();
                    if should_break {
                        break;
                    }
                }
                Ok(ControlFlow::None)
            }
            Stmt::ForIn(var, iter_expr, body) => {
                let iter_h = self.eval_expr(iter_expr)?;
                let iter_val = self.clone_value(iter_h)?;

                let items: Vec<Handle> = match iter_val {
                    Value::List(items) => items,
                    Value::Map(entries) => entries.iter().map(|(k, _)| *k).collect(),
                    _ => return Err("Can only iterate over lists and maps".to_string()),
                };

                for item_h in items {
                    self.push_scope();
                    self.set_var(var, item_h);

                    let mut should_break = false;
                    for s in body {
                        let cf = self.exec_stmt(s)?;
                        match cf {
                            ControlFlow::None => {}
                            ControlFlow::Break => {
                                should_break = true;
                                break;
                            }
                            ControlFlow::Continue => break,
                            ControlFlow::Return(h) => {
                                self.pop_scope();
                                self.arena.dec_ref(iter_h);
                                return Ok(ControlFlow::Return(h));
                            }
                        }
                    }
                    self.pop_scope();
                    if should_break {
                        break;
                    }
                }

                self.arena.dec_ref(iter_h);
                Ok(ControlFlow::None)
            }
            Stmt::ForInKV(key_var, val_var, iter_expr, body) => {
                let iter_h = self.eval_expr(iter_expr)?;
                let iter_val = self.clone_value(iter_h)?;

                let pairs: Vec<(Handle, Handle)> = match iter_val {
                    Value::Map(entries) => entries,
                    _ => return Err("Destructuring for loop requires a map".to_string()),
                };

                for (k_h, v_h) in pairs {
                    self.push_scope();
                    self.set_var(key_var, k_h);
                    self.set_var(val_var, v_h);

                    let mut should_break = false;
                    for s in body {
                        let cf = self.exec_stmt(s)?;
                        match cf {
                            ControlFlow::None => {}
                            ControlFlow::Break => {
                                should_break = true;
                                break;
                            }
                            ControlFlow::Continue => break,
                            ControlFlow::Return(h) => {
                                self.pop_scope();
                                self.arena.dec_ref(iter_h);
                                return Ok(ControlFlow::Return(h));
                            }
                        }
                    }
                    self.pop_scope();
                    if should_break {
                        break;
                    }
                }

                self.arena.dec_ref(iter_h);
                Ok(ControlFlow::None)
            }
            Stmt::FnDef(name, params, body_stmts) => {
                // Insert a placeholder first so the function can reference itself
                let h = self.arena.insert(Value::Nil);
                self.set_var(name, h);

                // Now capture scopes (which include the function's own name)
                let captured = self.scopes.clone();
                let func = Value::Fn(Function {
                    name: Some(name.clone()),
                    params: params.clone(),
                    body: body_stmts.clone(),
                    captured_scope: captured,
                });

                // Replace the placeholder with the real function
                if let Some(v) = self.arena.get_mut(h) {
                    *v = func;
                }
                self.arena.dec_ref(h);
                Ok(ControlFlow::None)
            }
            Stmt::Return(expr) => {
                let h = if let Some(e) = expr {
                    self.eval_expr(e)?
                } else {
                    self.arena.insert(Value::Nil)
                };
                Ok(ControlFlow::Return(h))
            }
            Stmt::Break => Ok(ControlFlow::Break),
            Stmt::Continue => Ok(ControlFlow::Continue),
        }
    }

    pub fn eval_expr(&mut self, expr: &Expr) -> Result<Handle, String> {
        match expr {
            Expr::IntLit(n) => Ok(self.arena.insert(Value::Int(*n))),
            Expr::FloatLit(f) => Ok(self.arena.insert(Value::Float(*f))),
            Expr::BoolLit(b) => Ok(self.arena.insert(Value::Bool(*b))),
            Expr::StrLit(s) => Ok(self.arena.insert(Value::Str(s.clone()))),
            Expr::NilLit => Ok(self.arena.insert(Value::Nil)),
            Expr::Ident(name) => {
                let h = self.lookup_var(name)?;
                self.arena.inc_ref(h);
                Ok(h)
            }
            Expr::BinOp(left, op, right) => {
                let lh = self.eval_expr(left)?;
                let rh = self.eval_expr(right)?;
                let result = self.eval_binop(lh, op, rh)?;
                self.arena.dec_ref(lh);
                self.arena.dec_ref(rh);
                Ok(result)
            }
            Expr::UnaryOp(op, operand) => {
                let h = self.eval_expr(operand)?;
                let val = self.clone_value(h)?;
                self.arena.dec_ref(h);
                match (op, &val) {
                    (UnaryOp::Neg, Value::Int(n)) => Ok(self.arena.insert(Value::Int(-n))),
                    (UnaryOp::Neg, Value::Float(f)) => Ok(self.arena.insert(Value::Float(-f))),
                    (UnaryOp::Not, _) => {
                        let truthy = self.value_is_truthy(&val);
                        Ok(self.arena.insert(Value::Bool(!truthy)))
                    }
                    _ => Err(format!("Cannot negate {}", val.type_name())),
                }
            }
            Expr::Call(callee, args) => {
                let callee_h = self.eval_expr(callee)?;
                let mut arg_handles = Vec::new();
                for a in args {
                    arg_handles.push(self.eval_expr(a)?);
                }

                let callee_val = self.clone_value(callee_h)?;
                self.arena.dec_ref(callee_h);

                match callee_val {
                    Value::Fn(func) => self.call_function(&func, arg_handles),
                    Value::NativeFn(native) => {
                        let f = native.func;
                        let result = f(self, arg_handles.clone())?;
                        for h in &arg_handles {
                            self.arena.dec_ref(*h);
                        }
                        Ok(result)
                    }
                    _ => Err("Cannot call non-function value".to_string()),
                }
            }
            Expr::Index(obj, idx) => {
                let obj_h = self.eval_expr(obj)?;
                let idx_h = self.eval_expr(idx)?;

                let obj_val = self.clone_value(obj_h)?;
                let idx_val = self.clone_value(idx_h)?;

                let result = match (&obj_val, &idx_val) {
                    (Value::List(items), Value::Int(i)) => {
                        let idx = if *i < 0 {
                            (items.len() as i64 + i) as usize
                        } else {
                            *i as usize
                        };
                        if idx >= items.len() {
                            return Err(format!(
                                "Index {} out of bounds (len {})",
                                i,
                                items.len()
                            ));
                        }
                        let h = items[idx];
                        self.arena.inc_ref(h);
                        h
                    }
                    (Value::Map(entries), _) => {
                        let key = value_hash_key(&idx_val)
                            .ok_or("Map key must be a hashable type")?;
                        let mut found = None;
                        for (k, v) in entries {
                            if let Some(kval) = self.arena.get(*k) {
                                if value_hash_key(kval) == Some(key.clone()) {
                                    found = Some(*v);
                                    break;
                                }
                            }
                        }
                        match found {
                            Some(h) => {
                                self.arena.inc_ref(h);
                                h
                            }
                            None => self.arena.insert(Value::Nil),
                        }
                    }
                    (Value::Str(s), Value::Int(i)) => {
                        let idx = if *i < 0 {
                            (s.len() as i64 + i) as usize
                        } else {
                            *i as usize
                        };
                        let ch = s
                            .chars()
                            .nth(idx)
                            .ok_or(format!("String index {} out of bounds", i))?;
                        self.arena.insert(Value::Str(ch.to_string()))
                    }
                    _ => {
                        return Err(format!(
                            "Cannot index {} with {}",
                            obj_val.type_name(),
                            idx_val.type_name()
                        ))
                    }
                };

                self.arena.dec_ref(obj_h);
                self.arena.dec_ref(idx_h);
                Ok(result)
            }
            Expr::Dot(obj, field) => {
                // Sugar for obj["field"]
                let str_expr = Expr::StrLit(field.clone());
                self.eval_expr(&Expr::Index(
                    Box::new(*obj.clone()),
                    Box::new(str_expr),
                ))
            }
            Expr::ListLit(items) => {
                let mut handles = Vec::new();
                for item in items {
                    let h = self.eval_expr(item)?;
                    handles.push(h);
                }
                // Items already have refcount from eval_expr
                let list = self.arena.insert(Value::List(handles));
                Ok(list)
            }
            Expr::MapLit(entries) => {
                let mut handle_entries = Vec::new();
                for (k, v) in entries {
                    let kh = self.eval_expr(k)?;
                    let vh = self.eval_expr(v)?;
                    handle_entries.push((kh, vh));
                }
                let map = self.arena.insert(Value::Map(handle_entries));
                Ok(map)
            }
            Expr::FnExpr(params, body) => {
                let captured = self.scopes.clone();
                let func = Value::Fn(Function {
                    name: None,
                    params: params.clone(),
                    body: body.clone(),
                    captured_scope: captured,
                });
                Ok(self.arena.insert(func))
            }
        }
    }

    fn call_function(&mut self, func: &Function, arg_handles: Vec<Handle>) -> Result<Handle, String> {
        if arg_handles.len() != func.params.len() {
            return Err(format!(
                "Expected {} arguments, got {}",
                func.params.len(),
                arg_handles.len()
            ));
        }

        // Save current scopes, replace with captured scopes
        let saved_scopes = std::mem::replace(&mut self.scopes, func.captured_scope.clone());

        // Push function scope
        self.push_scope();

        // Bind parameters
        for (param, handle) in func.params.iter().zip(arg_handles.iter()) {
            self.set_var(param, *handle);
        }

        // Execute body
        let mut result = self.arena.insert(Value::Nil);
        for stmt in &func.body {
            let cf = self.exec_stmt(stmt)?;
            match cf {
                ControlFlow::None => {}
                ControlFlow::Return(h) => {
                    self.arena.dec_ref(result);
                    result = h;
                    break;
                }
                ControlFlow::Break => {
                    self.pop_scope();
                    self.scopes = saved_scopes;
                    for h in &arg_handles {
                        self.arena.dec_ref(*h);
                    }
                    return Err("'break' outside of loop".to_string());
                }
                ControlFlow::Continue => {
                    self.pop_scope();
                    self.scopes = saved_scopes;
                    for h in &arg_handles {
                        self.arena.dec_ref(*h);
                    }
                    return Err("'continue' outside of loop".to_string());
                }
            }
        }

        self.pop_scope();
        self.scopes = saved_scopes;

        for h in &arg_handles {
            self.arena.dec_ref(*h);
        }

        Ok(result)
    }

    fn eval_binop(&mut self, lh: Handle, op: &BinOp, rh: Handle) -> Result<Handle, String> {
        let lv = self.clone_value(lh)?;
        let rv = self.clone_value(rh)?;

        match (op, &lv, &rv) {
            // Integer arithmetic
            (BinOp::Add, Value::Int(a), Value::Int(b)) => Ok(self.arena.insert(Value::Int(a + b))),
            (BinOp::Sub, Value::Int(a), Value::Int(b)) => Ok(self.arena.insert(Value::Int(a - b))),
            (BinOp::Mul, Value::Int(a), Value::Int(b)) => Ok(self.arena.insert(Value::Int(a * b))),
            (BinOp::Div, Value::Int(a), Value::Int(b)) => {
                if *b == 0 {
                    return Err("Division by zero".to_string());
                }
                Ok(self.arena.insert(Value::Int(a / b)))
            }
            (BinOp::Mod, Value::Int(a), Value::Int(b)) => {
                if *b == 0 {
                    return Err("Modulo by zero".to_string());
                }
                Ok(self.arena.insert(Value::Int(a % b)))
            }

            // Float arithmetic
            (BinOp::Add, Value::Float(a), Value::Float(b)) => {
                Ok(self.arena.insert(Value::Float(a + b)))
            }
            (BinOp::Sub, Value::Float(a), Value::Float(b)) => {
                Ok(self.arena.insert(Value::Float(a - b)))
            }
            (BinOp::Mul, Value::Float(a), Value::Float(b)) => {
                Ok(self.arena.insert(Value::Float(a * b)))
            }
            (BinOp::Div, Value::Float(a), Value::Float(b)) => {
                Ok(self.arena.insert(Value::Float(a / b)))
            }

            // Mixed int/float
            (BinOp::Add, Value::Int(a), Value::Float(b)) => {
                Ok(self.arena.insert(Value::Float(*a as f64 + b)))
            }
            (BinOp::Add, Value::Float(a), Value::Int(b)) => {
                Ok(self.arena.insert(Value::Float(a + *b as f64)))
            }
            (BinOp::Sub, Value::Int(a), Value::Float(b)) => {
                Ok(self.arena.insert(Value::Float(*a as f64 - b)))
            }
            (BinOp::Sub, Value::Float(a), Value::Int(b)) => {
                Ok(self.arena.insert(Value::Float(a - *b as f64)))
            }
            (BinOp::Mul, Value::Int(a), Value::Float(b)) => {
                Ok(self.arena.insert(Value::Float(*a as f64 * b)))
            }
            (BinOp::Mul, Value::Float(a), Value::Int(b)) => {
                Ok(self.arena.insert(Value::Float(a * *b as f64)))
            }
            (BinOp::Div, Value::Int(a), Value::Float(b)) => {
                Ok(self.arena.insert(Value::Float(*a as f64 / b)))
            }
            (BinOp::Div, Value::Float(a), Value::Int(b)) => {
                Ok(self.arena.insert(Value::Float(a / *b as f64)))
            }

            // String concatenation
            (BinOp::Add, Value::Str(a), Value::Str(b)) => {
                Ok(self.arena.insert(Value::Str(format!("{}{}", a, b))))
            }
            // String + other → auto-convert to string
            (BinOp::Add, Value::Str(a), _) => {
                let b_str = rv.display(&self.arena);
                Ok(self.arena.insert(Value::Str(format!("{}{}", a, b_str))))
            }
            (BinOp::Add, _, Value::Str(b)) => {
                let a_str = lv.display(&self.arena);
                Ok(self.arena.insert(Value::Str(format!("{}{}", a_str, b))))
            }

            // List concatenation
            (BinOp::Add, Value::List(a), Value::List(b)) => {
                let mut new_items = a.clone();
                new_items.extend(b);
                for h in &new_items {
                    self.arena.inc_ref(*h);
                }
                Ok(self.arena.insert(Value::List(new_items)))
            }

            // Comparisons
            (BinOp::Eq, _, _) => Ok(self.arena.insert(Value::Bool(self.values_equal(&lv, &rv)))),
            (BinOp::NotEq, _, _) => {
                Ok(self.arena.insert(Value::Bool(!self.values_equal(&lv, &rv))))
            }

            // Numeric comparisons
            (BinOp::Lt, Value::Int(a), Value::Int(b)) => {
                Ok(self.arena.insert(Value::Bool(a < b)))
            }
            (BinOp::Gt, Value::Int(a), Value::Int(b)) => {
                Ok(self.arena.insert(Value::Bool(a > b)))
            }
            (BinOp::LtEq, Value::Int(a), Value::Int(b)) => {
                Ok(self.arena.insert(Value::Bool(a <= b)))
            }
            (BinOp::GtEq, Value::Int(a), Value::Int(b)) => {
                Ok(self.arena.insert(Value::Bool(a >= b)))
            }
            (BinOp::Lt, Value::Float(a), Value::Float(b)) => {
                Ok(self.arena.insert(Value::Bool(a < b)))
            }
            (BinOp::Gt, Value::Float(a), Value::Float(b)) => {
                Ok(self.arena.insert(Value::Bool(a > b)))
            }
            (BinOp::LtEq, Value::Float(a), Value::Float(b)) => {
                Ok(self.arena.insert(Value::Bool(a <= b)))
            }
            (BinOp::GtEq, Value::Float(a), Value::Float(b)) => {
                Ok(self.arena.insert(Value::Bool(a >= b)))
            }

            // Logical
            (BinOp::And, _, _) => {
                let result = self.value_is_truthy(&lv) && self.value_is_truthy(&rv);
                Ok(self.arena.insert(Value::Bool(result)))
            }
            (BinOp::Or, _, _) => {
                let result = self.value_is_truthy(&lv) || self.value_is_truthy(&rv);
                Ok(self.arena.insert(Value::Bool(result)))
            }

            _ => Err(format!(
                "Cannot apply {:?} to {} and {}",
                op,
                lv.type_name(),
                rv.type_name()
            )),
        }
    }

    fn values_equal(&self, a: &Value, b: &Value) -> bool {
        match (a, b) {
            (Value::Int(a), Value::Int(b)) => a == b,
            (Value::Float(a), Value::Float(b)) => a == b,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Str(a), Value::Str(b)) => a == b,
            (Value::Nil, Value::Nil) => true,
            _ => false,
        }
    }

    fn value_is_truthy(&self, val: &Value) -> bool {
        match val {
            Value::Nil => false,
            Value::Bool(b) => *b,
            Value::Int(n) => *n != 0,
            Value::Float(f) => *f != 0.0,
            Value::Str(s) => !s.is_empty(),
            Value::List(items) => !items.is_empty(),
            Value::Map(entries) => !entries.is_empty(),
            Value::Fn(_) | Value::NativeFn(_) => true,
        }
    }

    fn is_truthy(&self, handle: Handle) -> Result<bool, String> {
        let val = self.get_value(handle)?;
        Ok(self.value_is_truthy(val))
    }
}
