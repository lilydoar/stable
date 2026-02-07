#[derive(Clone, Debug)]
pub enum Expr {
    IntLit(i64),
    FloatLit(f64),
    BoolLit(bool),
    StrLit(String),
    NilLit,
    Ident(String),
    BinOp(Box<Expr>, BinOp, Box<Expr>),
    UnaryOp(UnaryOp, Box<Expr>),
    Call(Box<Expr>, Vec<Expr>),
    Index(Box<Expr>, Box<Expr>),
    Dot(Box<Expr>, String),
    ListLit(Vec<Expr>),
    MapLit(Vec<(Expr, Expr)>),
    FnExpr(Vec<String>, Vec<Stmt>),
}

#[derive(Clone, Debug)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Eq,
    NotEq,
    Lt,
    Gt,
    LtEq,
    GtEq,
    And,
    Or,
}

#[derive(Clone, Debug)]
pub enum UnaryOp {
    Neg,
    Not,
}

#[derive(Clone, Debug)]
pub struct Stmt {
    pub kind: StmtKind,
    pub line: usize,
}

#[derive(Clone, Debug)]
pub enum StmtKind {
    Expr(Expr),
    Assign(String, Expr),
    IndexAssign(Expr, Expr, Expr),   // obj, index, value
    DotAssign(Expr, String, Expr),   // obj, field, value
    If(Expr, Vec<Stmt>, Option<Vec<Stmt>>),
    ForCond(Expr, Vec<Stmt>),                          // for cond { body }
    ForIn(String, Expr, Vec<Stmt>),                    // for x in iter { body }
    ForInKV(String, String, Expr, Vec<Stmt>),          // for k, v in iter { body }
    FnDef(String, Vec<String>, Vec<Stmt>),             // fn name(params) { body }
    Return(Option<Expr>),
    Break,
    Continue,
    Import(String, Option<String>),              // path, optional alias
}
