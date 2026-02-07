use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::rc::Rc;

use crate::arena::{Arena, Function, Handle, NativeFn, Value, value_hash_key};
use crate::ast::{BinOp, Expr, Stmt, StmtKind, UnaryOp};

enum ControlFlow {
    None,
    Return(Handle),
    Break,
    Continue,
}

pub struct Interpreter {
    pub arena: Arena,
    scopes: Vec<HashMap<String, Handle>>,
    pub output: Vec<String>,
    pub frame_requested: bool,
    pub tui_mode: bool,
    pub debug_log: Option<String>,
    pub frame_callback: Option<Box<dyn FnMut(&mut Interpreter) -> Result<(), String>>>,
    source_dir: Option<PathBuf>,
    import_cache: HashMap<PathBuf, Vec<(String, Handle)>>,
    import_stack: Vec<PathBuf>,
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
            frame_callback: None,
            source_dir: None,
            import_cache: HashMap::new(),
            import_stack: Vec::new(),
        };
        crate::stdlib::register_all(&mut interp);
        interp
    }

    pub fn set_source_file(&mut self, path: &str) {
        let p = PathBuf::from(path);
        if let Ok(canonical) = p.canonicalize() {
            self.source_dir = canonical.parent().map(|p| p.to_path_buf());
        } else {
            self.source_dir = p.parent().map(|p| p.to_path_buf());
        }
    }

    pub fn log(&self, msg: &str) {
        if let Some(ref path) = self.debug_log {
            if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
                let _ = writeln!(f, "{}", msg);
            }
        }
    }

    /// Run a single statement, returning a display string if it was a bare expression.
    pub fn run_repl_stmt(&mut self, stmt: &Stmt) -> Result<Option<String>, String> {
        if let StmtKind::Expr(ref expr) = stmt.kind {
            let h = self.eval_expr(expr).map_err(|e| Self::line_err(stmt.line, e))?;
            let display = self.arena.get(h).map(|v| {
                if matches!(v, Value::Nil) {
                    None
                } else {
                    Some(v.display(&self.arena))
                }
            }).unwrap_or(None);
            self.arena.dec_ref(h);
            Ok(display)
        } else {
            let cf = self.exec_stmt(stmt)?;
            match cf {
                ControlFlow::None => {}
                ControlFlow::Return(_) => {}
                ControlFlow::Break => return Err(format!("Line {}: 'break' outside of loop", stmt.line)),
                ControlFlow::Continue => return Err(format!("Line {}: 'continue' outside of loop", stmt.line)),
            }
            Ok(None)
        }
    }

    pub fn run(&mut self, program: &[Stmt]) -> Result<(), String> {
        for stmt in program {
            let cf = self.exec_stmt(stmt)?;
            match cf {
                ControlFlow::None => {}
                ControlFlow::Return(_) => break,
                ControlFlow::Break => return Err(format!("Line {}: 'break' outside of loop", stmt.line)),
                ControlFlow::Continue => return Err(format!("Line {}: 'continue' outside of loop", stmt.line)),
            }
        }
        Ok(())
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

    fn clone_scopes_with_refs(&mut self, scopes: &[HashMap<String, Handle>]) -> Vec<HashMap<String, Handle>> {
        let cloned = scopes.to_vec();
        for scope in &cloned {
            for (_, handle) in scope {
                self.arena.inc_ref(*handle);
            }
        }
        cloned
    }

    fn drop_scope_refs(&mut self, scopes: &[HashMap<String, Handle>]) {
        for scope in scopes {
            for (_, handle) in scope {
                self.arena.dec_ref(*handle);
            }
        }
    }

    fn lookup_var(&self, name: &str) -> Result<Handle, String> {
        for scope in self.scopes.iter().rev() {
            if let Some(&handle) = scope.get(name) {
                return Ok(handle);
            }
        }
        Err(format!("undefined variable '{}'", name))
    }

    fn set_var(&mut self, name: &str, handle: Handle) {
        for scope in self.scopes.iter_mut().rev() {
            if let Some(old) = scope.get(name).copied() {
                self.arena.dec_ref(old);
                self.arena.inc_ref(handle);
                scope.insert(name.to_string(), handle);
                return;
            }
        }
        self.arena.inc_ref(handle);
        self.scopes.last_mut().unwrap().insert(name.to_string(), handle);
    }

    fn get_value(&self, handle: Handle) -> Result<&Value, String> {
        self.arena.get(handle).ok_or_else(|| format!("stale handle {} (value was freed from arena)", handle))
    }

    fn clone_value(&self, handle: Handle) -> Result<Value, String> {
        Ok(self.get_value(handle)?.clone())
    }

    // Add line context to an error if it doesn't already have one
    fn line_err(line: usize, err: String) -> String {
        if err.starts_with("Line ") {
            err
        } else {
            format!("Line {}: {}", line, err)
        }
    }

    fn exec_stmt(&mut self, stmt: &Stmt) -> Result<ControlFlow, String> {
        let line = stmt.line;
        self.exec_stmt_kind(&stmt.kind, line).map_err(|e| Self::line_err(line, e))
    }

    fn exec_stmt_kind(&mut self, kind: &StmtKind, line: usize) -> Result<ControlFlow, String> {
        match kind {
            StmtKind::Expr(expr) => {
                let h = self.eval_expr(expr)?;
                self.arena.dec_ref(h);
                Ok(ControlFlow::None)
            }
            StmtKind::Assign(name, expr) => {
                let h = self.eval_expr(expr)?;
                self.set_var(name, h);
                self.arena.dec_ref(h);
                Ok(ControlFlow::None)
            }
            StmtKind::IndexAssign(obj_expr, idx_expr, val_expr) => {
                let obj_h = self.eval_expr(obj_expr)?;
                let idx_h = self.eval_expr(idx_expr)?;
                let val_h = self.eval_expr(val_expr)?;

                // Take value out of arena (avoids cloning entire container)
                let obj_val = match self.arena.get_mut(obj_h) {
                    Some(v) => std::mem::replace(v, Value::Nil),
                    None => return Err(format!("stale handle {} (value was freed from arena)", obj_h)),
                };
                match obj_val {
                    Value::List(mut items) => {
                        let idx_val = self.clone_value(idx_h)?;
                        let idx = match idx_val {
                            Value::Int(i) => i,
                            _ => return Err("list index must be an integer".to_string()),
                        };
                        let idx = if idx < 0 { (items.len() as i64 + idx) as usize } else { idx as usize };
                        if idx >= items.len() {
                            return Err(format!("index {} out of range for list of length {}", idx, items.len()));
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
                        let idx_val = self.clone_value(idx_h)?;
                        let key = value_hash_key(&idx_val).ok_or("map key must be a hashable type (expected int, float, bool, str, or nil)")?;
                        if let Some(entry) = entries.get_mut(&key) {
                            self.arena.dec_ref(entry.1);
                            self.arena.inc_ref(val_h);
                            entry.1 = val_h;
                        } else {
                            self.arena.inc_ref(idx_h);
                            self.arena.inc_ref(val_h);
                            entries.insert(key, (idx_h, val_h));
                        }
                        if let Some(v) = self.arena.get_mut(obj_h) {
                            *v = Value::Map(entries);
                        }
                    }
                    other => {
                        // Put back the original value before erroring
                        if let Some(v) = self.arena.get_mut(obj_h) {
                            *v = other;
                        }
                        return Err("cannot assign by index into this type (expected list or map)".to_string());
                    }
                }

                self.arena.dec_ref(obj_h);
                self.arena.dec_ref(idx_h);
                self.arena.dec_ref(val_h);
                Ok(ControlFlow::None)
            }
            StmtKind::DotAssign(obj_expr, field, val_expr) => {
                let str_expr = Expr::StrLit(field.clone());
                self.exec_stmt_kind(&StmtKind::IndexAssign(obj_expr.clone(), str_expr, val_expr.clone()), line)
            }
            StmtKind::If(cond, then_body, else_body) => {
                let cond_h = self.eval_expr(cond)?;
                let truthy = self.is_truthy(cond_h)?;
                self.arena.dec_ref(cond_h);

                if truthy {
                    self.push_scope();
                    for s in then_body {
                        let cf = self.exec_stmt(s)?;
                        match cf {
                            ControlFlow::None => {}
                            other => { self.pop_scope(); return Ok(other); }
                        }
                    }
                    self.pop_scope();
                } else if let Some(else_body) = else_body {
                    self.push_scope();
                    for s in else_body {
                        let cf = self.exec_stmt(s)?;
                        match cf {
                            ControlFlow::None => {}
                            other => { self.pop_scope(); return Ok(other); }
                        }
                    }
                    self.pop_scope();
                }
                Ok(ControlFlow::None)
            }
            StmtKind::ForCond(cond, body) => {
                loop {
                    let cond_h = self.eval_expr(cond)?;
                    let truthy = self.is_truthy(cond_h)?;
                    self.arena.dec_ref(cond_h);
                    if !truthy { break; }

                    self.push_scope();
                    let mut should_break = false;
                    for s in body {
                        let cf = self.exec_stmt(s)?;
                        match cf {
                            ControlFlow::None => {}
                            ControlFlow::Break => { should_break = true; break; }
                            ControlFlow::Continue => break,
                            ControlFlow::Return(h) => { self.pop_scope(); return Ok(ControlFlow::Return(h)); }
                        }
                    }
                    self.pop_scope();
                    if should_break { break; }
                }
                Ok(ControlFlow::None)
            }
            StmtKind::ForIn(var, iter_expr, body) => {
                let iter_h = self.eval_expr(iter_expr)?;
                let iter_val = self.clone_value(iter_h)?;

                let items: Vec<Handle> = match iter_val {
                    Value::List(items) => items,
                    Value::Map(entries) => entries.values().map(|(k, _)| *k).collect(),
                    _ => return Err("cannot iterate over this type (expected list or map)".to_string()),
                };

                for item_h in items {
                    self.push_scope();
                    self.set_var(var, item_h);
                    let mut should_break = false;
                    for s in body {
                        let cf = self.exec_stmt(s)?;
                        match cf {
                            ControlFlow::None => {}
                            ControlFlow::Break => { should_break = true; break; }
                            ControlFlow::Continue => break,
                            ControlFlow::Return(h) => {
                                self.pop_scope();
                                self.arena.dec_ref(iter_h);
                                return Ok(ControlFlow::Return(h));
                            }
                        }
                    }
                    self.pop_scope();
                    if should_break { break; }
                }
                self.arena.dec_ref(iter_h);
                Ok(ControlFlow::None)
            }
            StmtKind::ForInKV(key_var, val_var, iter_expr, body) => {
                let iter_h = self.eval_expr(iter_expr)?;
                let iter_val = self.clone_value(iter_h)?;

                let pairs: Vec<(Handle, Handle)> = match iter_val {
                    Value::Map(entries) => entries.into_values().collect(),
                    _ => return Err("'for k, v in ...' requires a map".to_string()),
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
                            ControlFlow::Break => { should_break = true; break; }
                            ControlFlow::Continue => break,
                            ControlFlow::Return(h) => {
                                self.pop_scope();
                                self.arena.dec_ref(iter_h);
                                return Ok(ControlFlow::Return(h));
                            }
                        }
                    }
                    self.pop_scope();
                    if should_break { break; }
                }
                self.arena.dec_ref(iter_h);
                Ok(ControlFlow::None)
            }
            StmtKind::FnDef(name, params, body_stmts) => {
                let h = self.arena.insert(Value::Nil);
                self.set_var(name, h);
                let captured = self.clone_scopes_with_refs(&self.scopes.clone());
                let func = Value::Fn(Function {
                    name: Some(name.clone()),
                    params: params.clone(),
                    body: Rc::new(body_stmts.clone()),
                    captured_scope: captured,
                });
                if let Some(v) = self.arena.get_mut(h) {
                    *v = func;
                }
                self.arena.dec_ref(h);
                Ok(ControlFlow::None)
            }
            StmtKind::Return(expr) => {
                let h = if let Some(e) = expr {
                    self.eval_expr(e)?
                } else {
                    self.arena.insert(Value::Nil)
                };
                Ok(ControlFlow::Return(h))
            }
            StmtKind::Break => Ok(ControlFlow::Break),
            StmtKind::Continue => Ok(ControlFlow::Continue),
            StmtKind::Import(path, alias) => {
                let path = path.clone();
                let alias = alias.clone();
                self.exec_import(&path, alias.as_deref(), line)
            }
        }
    }

    fn exec_import(&mut self, path: &str, alias: Option<&str>, _line: usize) -> Result<ControlFlow, String> {
        // Resolve path relative to source_dir
        let base = self.source_dir.clone().unwrap_or_else(|| PathBuf::from("."));
        let resolved = base.join(path);
        let resolved = resolved.canonicalize().map_err(|e| {
            format!("cannot resolve import '{}': {}", path, e)
        })?;

        // Check for circular imports
        if self.import_stack.contains(&resolved) {
            return Err(format!("circular import detected: '{}'", path));
        }

        // Execute and cache if not already cached
        if !self.import_cache.contains_key(&resolved) {
            // Load and parse
            let source = std::fs::read_to_string(&resolved).map_err(|e| {
                format!("cannot read import '{}': {}", path, e)
            })?;
            let tokens = crate::lexer::tokenize(&source).map_err(|e| {
                format!("in imported file '{}': {}", path, e)
            })?;
            let program = crate::parser::parse(tokens).map_err(|e| {
                format!("in imported file '{}': {}", path, e)
            })?;

            // Execute in isolated scope (global + fresh module scope)
            let saved_scopes = std::mem::take(&mut self.scopes);
            let saved_source_dir = self.source_dir.take();

            // Clone global scope with inc_refs for the module
            let global = saved_scopes[0].clone();
            for (_, h) in &global {
                self.arena.inc_ref(*h);
            }
            self.scopes = vec![global, HashMap::new()];

            // Set source_dir for nested imports
            self.source_dir = resolved.parent().map(|p| p.to_path_buf());
            self.import_stack.push(resolved.clone());

            // Run the module
            let run_result = self.run(&program);

            // Collect module bindings (the module scope, not the global clone)
            let module_scope = if self.scopes.len() > 1 {
                self.scopes.pop().unwrap_or_default()
            } else {
                HashMap::new()
            };

            // Drop the cloned global scope refs
            for scope in &self.scopes {
                for (_, h) in scope {
                    self.arena.dec_ref(*h);
                }
            }

            // Restore state
            self.scopes = saved_scopes;
            self.source_dir = saved_source_dir;
            self.import_stack.pop();

            // On error, clean up module scope handles and propagate
            if let Err(e) = run_result {
                for (_, h) in &module_scope {
                    self.arena.dec_ref(*h);
                }
                return Err(format!("in imported file '{}': {}", path, e));
            }

            // Cache the bindings (handles keep their refcount from module execution)
            let bindings: Vec<(String, Handle)> = module_scope.into_iter().collect();
            self.import_cache.insert(resolved.clone(), bindings);
        }

        // Inject bindings from cache
        let bindings = self.import_cache.get(&resolved).unwrap().clone();
        match alias {
            None => {
                // Bare import: merge all bindings into current scope
                for (name, handle) in &bindings {
                    self.set_var(name, *handle);
                }
            }
            Some(alias_name) => {
                // Aliased import: wrap bindings in a map
                let mut map = HashMap::new();
                for (binding_name, handle) in &bindings {
                    let key_h = self.arena.insert(Value::Str(binding_name.clone()));
                    let hash_key = value_hash_key(&Value::Str(binding_name.clone())).unwrap();
                    self.arena.inc_ref(*handle);
                    map.insert(hash_key, (key_h, *handle));
                }
                let map_h = self.arena.insert(Value::Map(map));
                self.set_var(alias_name, map_h);
                self.arena.dec_ref(map_h);
            }
        }

        Ok(ControlFlow::None)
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
                    _ => Err(format!("cannot negate {}", val.type_name())),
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
                    Value::Fn(func) => self.call_function(func, arg_handles),
                    Value::NativeFn(native) => {
                        let f = native.func;
                        let result = f(self, arg_handles.clone())?;
                        for h in &arg_handles {
                            self.arena.dec_ref(*h);
                        }
                        Ok(result)
                    }
                    _ => Err("cannot call a non-function value".to_string()),
                }
            }
            Expr::Index(obj, idx) => {
                let obj_h = self.eval_expr(obj)?;
                let idx_h = self.eval_expr(idx)?;
                let idx_val = self.clone_value(idx_h)?;

                // Take value out of arena (avoids cloning entire container)
                let obj_val = match self.arena.get_mut(obj_h) {
                    Some(v) => std::mem::replace(v, Value::Nil),
                    None => return Err(format!("stale handle {} (value was freed from arena)", obj_h)),
                };
                let result = match (obj_val, &idx_val) {
                    (Value::List(items), Value::Int(i)) => {
                        let idx = if *i < 0 { (items.len() as i64 + i) as usize } else { *i as usize };
                        if idx >= items.len() {
                            let err = format!("Index {} out of bounds (len {})", i, items.len());
                            if let Some(v) = self.arena.get_mut(obj_h) { *v = Value::List(items); }
                            return Err(err);
                        }
                        let h = items[idx];
                        self.arena.inc_ref(h);
                        if let Some(v) = self.arena.get_mut(obj_h) { *v = Value::List(items); }
                        h
                    }
                    (Value::Map(entries), _) => {
                        let key = value_hash_key(&idx_val).ok_or("map key must be a hashable type (expected int, float, bool, str, or nil)")?;
                        let r = match entries.get(&key) {
                            Some((_, v)) => { self.arena.inc_ref(*v); *v }
                            None => self.arena.insert(Value::Nil),
                        };
                        if let Some(v) = self.arena.get_mut(obj_h) { *v = Value::Map(entries); }
                        r
                    }
                    (Value::Str(s), Value::Int(i)) => {
                        let idx = if *i < 0 { (s.len() as i64 + i) as usize } else { *i as usize };
                        let r = s.chars().nth(idx).ok_or(format!("index {} out of range for string of length {}", i, s.len()))?;
                        if let Some(v) = self.arena.get_mut(obj_h) { *v = Value::Str(s); }
                        self.arena.insert(Value::Str(r.to_string()))
                    }
                    (other, _) => {
                        let err = format!("cannot index into {} with {}", other.type_name(), idx_val.type_name());
                        if let Some(v) = self.arena.get_mut(obj_h) { *v = other; }
                        return Err(err);
                    }
                };

                self.arena.dec_ref(obj_h);
                self.arena.dec_ref(idx_h);
                Ok(result)
            }
            Expr::Dot(obj, field) => {
                let str_expr = Expr::StrLit(field.clone());
                self.eval_expr(&Expr::Index(Box::new(*obj.clone()), Box::new(str_expr)))
            }
            Expr::ListLit(items) => {
                let mut handles = Vec::new();
                for item in items {
                    handles.push(self.eval_expr(item)?);
                }
                Ok(self.arena.insert(Value::List(handles)))
            }
            Expr::MapLit(entries) => {
                let mut map = HashMap::new();
                for (k, v) in entries {
                    let kh = self.eval_expr(k)?;
                    let vh = self.eval_expr(v)?;
                    let kval = self.clone_value(kh)?;
                    let key = value_hash_key(&kval).ok_or("map key must be a hashable type")?;
                    map.insert(key, (kh, vh));
                }
                Ok(self.arena.insert(Value::Map(map)))
            }
            Expr::FnExpr(params, body) => {
                let captured = self.clone_scopes_with_refs(&self.scopes.clone());
                let func = Value::Fn(Function {
                    name: None,
                    params: params.clone(),
                    body: Rc::new(body.clone()),
                    captured_scope: captured,
                });
                Ok(self.arena.insert(func))
            }
        }
    }

    fn call_function(&mut self, func: Function, arg_handles: Vec<Handle>) -> Result<Handle, String> {
        let Function { name, params, body, captured_scope } = func;

        if arg_handles.len() != params.len() {
            let fname = name.as_deref().unwrap_or("anonymous function");
            return Err(format!("{}() takes {} argument{}, got {}",
                fname, params.len(),
                if params.len() == 1 { "" } else { "s" },
                arg_handles.len()));
        }

        // Move captured_scope from the already-cloned Function (saves a full scope chain clone).
        // Still inc_ref for correctness — drop_scope_refs will dec_ref at the end.
        for scope in &captured_scope {
            for (_, handle) in scope { self.arena.inc_ref(*handle); }
        }
        let saved_scopes = std::mem::replace(&mut self.scopes, captured_scope);
        self.push_scope();

        for (param, handle) in params.iter().zip(arg_handles.iter()) {
            self.set_var(param, *handle);
        }

        let mut result = self.arena.insert(Value::Nil);
        for stmt in body.iter() {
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
                    let call_scopes = std::mem::replace(&mut self.scopes, saved_scopes);
                    self.drop_scope_refs(&call_scopes);
                    for h in &arg_handles { self.arena.dec_ref(*h); }
                    return Err("'break' outside of loop".to_string());
                }
                ControlFlow::Continue => {
                    self.pop_scope();
                    let call_scopes = std::mem::replace(&mut self.scopes, saved_scopes);
                    self.drop_scope_refs(&call_scopes);
                    for h in &arg_handles { self.arena.dec_ref(*h); }
                    return Err("'continue' outside of loop".to_string());
                }
            }
        }

        self.pop_scope();
        let call_scopes = std::mem::replace(&mut self.scopes, saved_scopes);
        self.drop_scope_refs(&call_scopes);
        for h in &arg_handles { self.arena.dec_ref(*h); }
        Ok(result)
    }

    fn eval_binop(&mut self, lh: Handle, op: &BinOp, rh: Handle) -> Result<Handle, String> {
        let lv = self.clone_value(lh)?;
        let rv = self.clone_value(rh)?;

        match (op, &lv, &rv) {
            (BinOp::Add, Value::Int(a), Value::Int(b)) => Ok(self.arena.insert(Value::Int(a + b))),
            (BinOp::Sub, Value::Int(a), Value::Int(b)) => Ok(self.arena.insert(Value::Int(a - b))),
            (BinOp::Mul, Value::Int(a), Value::Int(b)) => Ok(self.arena.insert(Value::Int(a * b))),
            (BinOp::Div, Value::Int(a), Value::Int(b)) => {
                if *b == 0 { return Err("division by zero".to_string()); }
                Ok(self.arena.insert(Value::Int(a / b)))
            }
            (BinOp::Mod, Value::Int(a), Value::Int(b)) => {
                if *b == 0 { return Err("modulo by zero".to_string()); }
                Ok(self.arena.insert(Value::Int(a % b)))
            }
            (BinOp::Add, Value::Float(a), Value::Float(b)) => Ok(self.arena.insert(Value::Float(a + b))),
            (BinOp::Sub, Value::Float(a), Value::Float(b)) => Ok(self.arena.insert(Value::Float(a - b))),
            (BinOp::Mul, Value::Float(a), Value::Float(b)) => Ok(self.arena.insert(Value::Float(a * b))),
            (BinOp::Div, Value::Float(a), Value::Float(b)) => Ok(self.arena.insert(Value::Float(a / b))),
            (BinOp::Add, Value::Int(a), Value::Float(b)) => Ok(self.arena.insert(Value::Float(*a as f64 + b))),
            (BinOp::Add, Value::Float(a), Value::Int(b)) => Ok(self.arena.insert(Value::Float(a + *b as f64))),
            (BinOp::Sub, Value::Int(a), Value::Float(b)) => Ok(self.arena.insert(Value::Float(*a as f64 - b))),
            (BinOp::Sub, Value::Float(a), Value::Int(b)) => Ok(self.arena.insert(Value::Float(a - *b as f64))),
            (BinOp::Mul, Value::Int(a), Value::Float(b)) => Ok(self.arena.insert(Value::Float(*a as f64 * b))),
            (BinOp::Mul, Value::Float(a), Value::Int(b)) => Ok(self.arena.insert(Value::Float(a * *b as f64))),
            (BinOp::Div, Value::Int(a), Value::Float(b)) => Ok(self.arena.insert(Value::Float(*a as f64 / b))),
            (BinOp::Div, Value::Float(a), Value::Int(b)) => Ok(self.arena.insert(Value::Float(a / *b as f64))),
            (BinOp::Add, Value::Str(a), Value::Str(b)) => Ok(self.arena.insert(Value::Str(format!("{}{}", a, b)))),
            (BinOp::Add, Value::Str(a), _) => {
                let b_str = rv.display(&self.arena);
                Ok(self.arena.insert(Value::Str(format!("{}{}", a, b_str))))
            }
            (BinOp::Add, _, Value::Str(b)) => {
                let a_str = lv.display(&self.arena);
                Ok(self.arena.insert(Value::Str(format!("{}{}", a_str, b))))
            }
            (BinOp::Add, Value::List(a), Value::List(b)) => {
                let mut new_items = a.clone();
                new_items.extend(b);
                for h in &new_items { self.arena.inc_ref(*h); }
                Ok(self.arena.insert(Value::List(new_items)))
            }
            (BinOp::Eq, _, _) => Ok(self.arena.insert(Value::Bool(self.values_equal(&lv, &rv)))),
            (BinOp::NotEq, _, _) => Ok(self.arena.insert(Value::Bool(!self.values_equal(&lv, &rv)))),
            (BinOp::Lt, Value::Int(a), Value::Int(b)) => Ok(self.arena.insert(Value::Bool(a < b))),
            (BinOp::Gt, Value::Int(a), Value::Int(b)) => Ok(self.arena.insert(Value::Bool(a > b))),
            (BinOp::LtEq, Value::Int(a), Value::Int(b)) => Ok(self.arena.insert(Value::Bool(a <= b))),
            (BinOp::GtEq, Value::Int(a), Value::Int(b)) => Ok(self.arena.insert(Value::Bool(a >= b))),
            (BinOp::Lt, Value::Float(a), Value::Float(b)) => Ok(self.arena.insert(Value::Bool(a < b))),
            (BinOp::Gt, Value::Float(a), Value::Float(b)) => Ok(self.arena.insert(Value::Bool(a > b))),
            (BinOp::LtEq, Value::Float(a), Value::Float(b)) => Ok(self.arena.insert(Value::Bool(a <= b))),
            (BinOp::GtEq, Value::Float(a), Value::Float(b)) => Ok(self.arena.insert(Value::Bool(a >= b))),
            (BinOp::And, _, _) => Ok(self.arena.insert(Value::Bool(self.value_is_truthy(&lv) && self.value_is_truthy(&rv)))),
            (BinOp::Or, _, _) => Ok(self.arena.insert(Value::Bool(self.value_is_truthy(&lv) || self.value_is_truthy(&rv)))),
            _ => {
                let op_str = match op {
                    BinOp::Add => "+", BinOp::Sub => "-", BinOp::Mul => "*",
                    BinOp::Div => "/", BinOp::Mod => "%", BinOp::Lt => "<",
                    BinOp::Gt => ">", BinOp::LtEq => "<=", BinOp::GtEq => ">=",
                    BinOp::Eq => "==", BinOp::NotEq => "!=",
                    BinOp::And => "and", BinOp::Or => "or",
                };
                Err(format!("cannot use '{}' with {} and {}", op_str, lv.type_name(), rv.type_name()))
            }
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
