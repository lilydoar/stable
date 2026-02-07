use crate::ast::{BinOp, Expr, Stmt, UnaryOp};
use crate::lexer::Token;

pub fn parse(tokens: Vec<Token>) -> Result<Vec<Stmt>, String> {
    let mut p = Parser { tokens, pos: 0 };
    p.parse_program()
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> &Token {
        self.tokens.get(self.pos).unwrap_or(&Token::Eof)
    }

    fn advance(&mut self) -> Token {
        let tok = self.tokens.get(self.pos).cloned().unwrap_or(Token::Eof);
        self.pos += 1;
        tok
    }

    fn expect(&mut self, expected: &Token) -> Result<(), String> {
        let tok = self.advance();
        if &tok == expected {
            Ok(())
        } else {
            Err(format!("Expected {:?}, got {:?}", expected, tok))
        }
    }

    fn skip_newlines(&mut self) {
        while matches!(self.peek(), Token::Newline) {
            self.advance();
        }
    }

    fn at_stmt_end(&self) -> bool {
        matches!(self.peek(), Token::Newline | Token::Eof | Token::RBrace)
    }

    fn expect_stmt_end(&mut self) -> Result<(), String> {
        if matches!(self.peek(), Token::Newline) {
            self.advance();
            Ok(())
        } else if matches!(self.peek(), Token::Eof | Token::RBrace) {
            Ok(())
        } else {
            Err(format!("Expected end of statement, got {:?}", self.peek()))
        }
    }

    fn parse_program(&mut self) -> Result<Vec<Stmt>, String> {
        let mut stmts = Vec::new();
        self.skip_newlines();
        while !matches!(self.peek(), Token::Eof) {
            stmts.push(self.parse_stmt()?);
            self.skip_newlines();
        }
        Ok(stmts)
    }

    fn parse_block(&mut self) -> Result<Vec<Stmt>, String> {
        self.expect(&Token::LBrace)?;
        self.skip_newlines();
        let mut stmts = Vec::new();
        while !matches!(self.peek(), Token::RBrace) {
            stmts.push(self.parse_stmt()?);
            self.skip_newlines();
        }
        self.expect(&Token::RBrace)?;
        Ok(stmts)
    }

    fn parse_stmt(&mut self) -> Result<Stmt, String> {
        match self.peek().clone() {
            Token::If => self.parse_if(),
            Token::For => self.parse_for(),
            Token::Fn => self.parse_fn_def(),
            Token::Return => self.parse_return(),
            Token::Break => {
                self.advance();
                self.expect_stmt_end()?;
                Ok(Stmt::Break)
            }
            Token::Continue => {
                self.advance();
                self.expect_stmt_end()?;
                Ok(Stmt::Continue)
            }
            _ => self.parse_expr_or_assign(),
        }
    }

    fn parse_if(&mut self) -> Result<Stmt, String> {
        self.expect(&Token::If)?;
        let cond = self.parse_expr()?;
        let then_body = self.parse_block()?;
        let else_body = if matches!(self.peek(), Token::Else) {
            self.advance();
            if matches!(self.peek(), Token::If) {
                // else if → wrap in a single-stmt else block
                let elif = self.parse_if()?;
                Some(vec![elif])
            } else {
                Some(self.parse_block()?)
            }
        } else {
            None
        };
        Ok(Stmt::If(cond, then_body, else_body))
    }

    fn parse_for(&mut self) -> Result<Stmt, String> {
        self.expect(&Token::For)?;

        // Determine which form: `for cond {`, `for x in expr {`, or `for k, v in expr {`
        // Look ahead to decide
        if let Token::Ident(name1) = self.peek().clone() {
            // Could be `for ident in ...`, `for ident, ident in ...`, or `for ident <op> ...`
            let saved = self.pos;

            self.advance(); // consume ident

            if matches!(self.peek(), Token::In) {
                // for x in expr { body }
                self.advance(); // consume 'in'
                let iter_expr = self.parse_expr()?;
                let body = self.parse_block()?;
                return Ok(Stmt::ForIn(name1, iter_expr, body));
            }

            if matches!(self.peek(), Token::Comma) {
                // for k, v in expr { body }
                self.advance(); // consume comma
                if let Token::Ident(name2) = self.advance() {
                    self.expect(&Token::In)?;
                    let iter_expr = self.parse_expr()?;
                    let body = self.parse_block()?;
                    return Ok(Stmt::ForInKV(name1, name2, iter_expr, body));
                } else {
                    return Err("Expected identifier after comma in for loop".to_string());
                }
            }

            // It's a conditional for loop, backtrack
            self.pos = saved;
        }

        // for cond { body }
        let cond = self.parse_expr()?;
        let body = self.parse_block()?;
        Ok(Stmt::ForCond(cond, body))
    }

    fn parse_fn_def(&mut self) -> Result<Stmt, String> {
        self.expect(&Token::Fn)?;

        // Named function or anonymous?
        if let Token::Ident(name) = self.peek().clone() {
            self.advance();
            self.expect(&Token::LParen)?;
            let params = self.parse_param_list()?;
            self.expect(&Token::RParen)?;
            let body = self.parse_block()?;
            return Ok(Stmt::FnDef(name, params, body));
        }

        Err("Expected function name after 'fn'".to_string())
    }

    fn parse_param_list(&mut self) -> Result<Vec<String>, String> {
        let mut params = Vec::new();
        if matches!(self.peek(), Token::RParen) {
            return Ok(params);
        }
        loop {
            if let Token::Ident(name) = self.advance() {
                params.push(name);
            } else {
                return Err("Expected parameter name".to_string());
            }
            if !matches!(self.peek(), Token::Comma) {
                break;
            }
            self.advance(); // consume comma
        }
        Ok(params)
    }

    fn parse_return(&mut self) -> Result<Stmt, String> {
        self.expect(&Token::Return)?;
        if self.at_stmt_end() {
            self.expect_stmt_end()?;
            return Ok(Stmt::Return(None));
        }
        let expr = self.parse_expr()?;
        self.expect_stmt_end()?;
        Ok(Stmt::Return(Some(expr)))
    }

    fn parse_expr_or_assign(&mut self) -> Result<Stmt, String> {
        let expr = self.parse_expr()?;

        if matches!(self.peek(), Token::Eq) {
            self.advance(); // consume =
            let value = self.parse_expr()?;
            self.expect_stmt_end()?;

            return match expr {
                Expr::Ident(name) => Ok(Stmt::Assign(name, value)),
                Expr::Index(obj, idx) => Ok(Stmt::IndexAssign(*obj, *idx, value)),
                Expr::Dot(obj, field) => Ok(Stmt::DotAssign(*obj, field, value)),
                _ => Err("Invalid assignment target".to_string()),
            };
        }

        self.expect_stmt_end()?;
        Ok(Stmt::Expr(expr))
    }

    // Expression parsing with precedence climbing

    fn parse_expr(&mut self) -> Result<Expr, String> {
        self.parse_or()
    }

    fn parse_or(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_and()?;
        while matches!(self.peek(), Token::Or) {
            self.advance();
            let right = self.parse_and()?;
            left = Expr::BinOp(Box::new(left), BinOp::Or, Box::new(right));
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_equality()?;
        while matches!(self.peek(), Token::And) {
            self.advance();
            let right = self.parse_equality()?;
            left = Expr::BinOp(Box::new(left), BinOp::And, Box::new(right));
        }
        Ok(left)
    }

    fn parse_equality(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_comparison()?;
        loop {
            let op = match self.peek() {
                Token::EqEq => BinOp::Eq,
                Token::BangEq => BinOp::NotEq,
                _ => break,
            };
            self.advance();
            let right = self.parse_comparison()?;
            left = Expr::BinOp(Box::new(left), op, Box::new(right));
        }
        Ok(left)
    }

    fn parse_comparison(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_addition()?;
        loop {
            let op = match self.peek() {
                Token::Lt => BinOp::Lt,
                Token::Gt => BinOp::Gt,
                Token::LtEq => BinOp::LtEq,
                Token::GtEq => BinOp::GtEq,
                _ => break,
            };
            self.advance();
            let right = self.parse_addition()?;
            left = Expr::BinOp(Box::new(left), op, Box::new(right));
        }
        Ok(left)
    }

    fn parse_addition(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_multiplication()?;
        loop {
            let op = match self.peek() {
                Token::Plus => BinOp::Add,
                Token::Minus => BinOp::Sub,
                _ => break,
            };
            self.advance();
            let right = self.parse_multiplication()?;
            left = Expr::BinOp(Box::new(left), op, Box::new(right));
        }
        Ok(left)
    }

    fn parse_multiplication(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_unary()?;
        loop {
            let op = match self.peek() {
                Token::Star => BinOp::Mul,
                Token::Slash => BinOp::Div,
                Token::Percent => BinOp::Mod,
                _ => break,
            };
            self.advance();
            let right = self.parse_unary()?;
            left = Expr::BinOp(Box::new(left), op, Box::new(right));
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, String> {
        match self.peek() {
            Token::Minus => {
                self.advance();
                let expr = self.parse_unary()?;
                Ok(Expr::UnaryOp(UnaryOp::Neg, Box::new(expr)))
            }
            Token::Not => {
                self.advance();
                let expr = self.parse_unary()?;
                Ok(Expr::UnaryOp(UnaryOp::Not, Box::new(expr)))
            }
            _ => self.parse_postfix(),
        }
    }

    fn parse_postfix(&mut self) -> Result<Expr, String> {
        let mut expr = self.parse_primary()?;
        loop {
            match self.peek() {
                Token::LParen => {
                    self.advance();
                    let args = self.parse_arg_list()?;
                    self.expect(&Token::RParen)?;
                    expr = Expr::Call(Box::new(expr), args);
                }
                Token::LBracket => {
                    self.advance();
                    let index = self.parse_expr()?;
                    self.expect(&Token::RBracket)?;
                    expr = Expr::Index(Box::new(expr), Box::new(index));
                }
                Token::Dot => {
                    self.advance();
                    if let Token::Ident(field) = self.advance() {
                        expr = Expr::Dot(Box::new(expr), field);
                    } else {
                        return Err("Expected field name after '.'".to_string());
                    }
                }
                _ => break,
            }
        }
        Ok(expr)
    }

    fn parse_arg_list(&mut self) -> Result<Vec<Expr>, String> {
        let mut args = Vec::new();
        if matches!(self.peek(), Token::RParen) {
            return Ok(args);
        }
        loop {
            args.push(self.parse_expr()?);
            if !matches!(self.peek(), Token::Comma) {
                break;
            }
            self.advance();
        }
        Ok(args)
    }

    fn parse_primary(&mut self) -> Result<Expr, String> {
        match self.peek().clone() {
            Token::Int(n) => {
                self.advance();
                Ok(Expr::IntLit(n))
            }
            Token::Float(f) => {
                self.advance();
                Ok(Expr::FloatLit(f))
            }
            Token::Str(s) => {
                self.advance();
                Ok(Expr::StrLit(s))
            }
            Token::True => {
                self.advance();
                Ok(Expr::BoolLit(true))
            }
            Token::False => {
                self.advance();
                Ok(Expr::BoolLit(false))
            }
            Token::Nil => {
                self.advance();
                Ok(Expr::NilLit)
            }
            Token::Ident(name) => {
                self.advance();
                Ok(Expr::Ident(name))
            }
            Token::LParen => {
                self.advance();
                let expr = self.parse_expr()?;
                self.expect(&Token::RParen)?;
                Ok(expr)
            }
            Token::LBracket => self.parse_list_lit(),
            Token::LBrace => self.parse_map_lit(),
            Token::Fn => self.parse_fn_expr(),
            other => Err(format!("Unexpected token: {:?}", other)),
        }
    }

    fn parse_list_lit(&mut self) -> Result<Expr, String> {
        self.expect(&Token::LBracket)?;
        self.skip_newlines();
        let mut items = Vec::new();
        while !matches!(self.peek(), Token::RBracket) {
            items.push(self.parse_expr()?);
            self.skip_newlines();
            if matches!(self.peek(), Token::Comma) {
                self.advance();
                self.skip_newlines();
            }
        }
        self.expect(&Token::RBracket)?;
        Ok(Expr::ListLit(items))
    }

    fn parse_map_lit(&mut self) -> Result<Expr, String> {
        self.expect(&Token::LBrace)?;
        self.skip_newlines();
        let mut entries = Vec::new();
        while !matches!(self.peek(), Token::RBrace) {
            let key = if let Token::Ident(name) = self.peek().clone() {
                // Check if this is `ident:` shorthand (bare identifier as string key)
                let saved = self.pos;
                self.advance();
                if matches!(self.peek(), Token::Colon) {
                    Expr::StrLit(name)
                } else {
                    // Not a shorthand, backtrack and parse as expression
                    self.pos = saved;
                    self.parse_expr()?
                }
            } else {
                self.parse_expr()?
            };
            self.expect(&Token::Colon)?;
            self.skip_newlines();
            let value = self.parse_expr()?;
            entries.push((key, value));
            self.skip_newlines();
            if matches!(self.peek(), Token::Comma) {
                self.advance();
                self.skip_newlines();
            }
        }
        self.expect(&Token::RBrace)?;
        Ok(Expr::MapLit(entries))
    }

    fn parse_fn_expr(&mut self) -> Result<Expr, String> {
        self.expect(&Token::Fn)?;
        self.expect(&Token::LParen)?;
        let params = self.parse_param_list()?;
        self.expect(&Token::RParen)?;
        let body = self.parse_block()?;
        Ok(Expr::FnExpr(params, body))
    }
}
