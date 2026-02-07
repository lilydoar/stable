use crate::ast::{BinOp, Expr, Stmt, StmtKind, UnaryOp};
use crate::lexer::{Spanned, Token};

pub fn parse(tokens: Vec<Spanned>) -> Result<Vec<Stmt>, String> {
    let mut p = Parser { tokens, pos: 0 };
    p.parse_program()
}

struct Parser {
    tokens: Vec<Spanned>,
    pos: usize,
}

fn tok_display(tok: &Token) -> String {
    match tok {
        Token::Int(n) => format!("{}", n),
        Token::Float(f) => format!("{}", f),
        Token::Str(s) => format!("\"{}\"", s),
        Token::Ident(s) => format!("'{}'", s),
        Token::Fn => "'fn'".into(),
        Token::Return => "'return'".into(),
        Token::If => "'if'".into(),
        Token::Else => "'else'".into(),
        Token::For => "'for'".into(),
        Token::In => "'in'".into(),
        Token::True => "'true'".into(),
        Token::False => "'false'".into(),
        Token::Nil => "'nil'".into(),
        Token::And => "'and'".into(),
        Token::Or => "'or'".into(),
        Token::Not => "'not'".into(),
        Token::Break => "'break'".into(),
        Token::Continue => "'continue'".into(),
        Token::Import => "'import'".into(),
        Token::As => "'as'".into(),
        Token::Plus => "'+'".into(),
        Token::Minus => "'-'".into(),
        Token::Star => "'*'".into(),
        Token::Slash => "'/'".into(),
        Token::Percent => "'%'".into(),
        Token::Eq => "'='".into(),
        Token::EqEq => "'=='".into(),
        Token::BangEq => "'!='".into(),
        Token::Lt => "'<'".into(),
        Token::Gt => "'>'".into(),
        Token::LtEq => "'<='".into(),
        Token::GtEq => "'>='".into(),
        Token::LParen => "'('".into(),
        Token::RParen => "')'".into(),
        Token::LBrace => "'{'".into(),
        Token::RBrace => "'}'".into(),
        Token::LBracket => "'['".into(),
        Token::RBracket => "']'".into(),
        Token::Comma => "','".into(),
        Token::Dot => "'.'".into(),
        Token::Colon => "':'".into(),
        Token::Newline => "end of line".into(),
        Token::Eof => "end of file".into(),
    }
}

impl Parser {
    fn peek_token(&self) -> &Token {
        self.tokens
            .get(self.pos)
            .map(|s| &s.token)
            .unwrap_or(&Token::Eof)
    }

    fn peek_line(&self) -> usize {
        self.tokens.get(self.pos).map(|s| s.line).unwrap_or(0)
    }

    fn advance(&mut self) -> Token {
        let tok = self.tokens.get(self.pos).map(|s| s.token.clone()).unwrap_or(Token::Eof);
        self.pos += 1;
        tok
    }

    fn expect(&mut self, expected: &Token) -> Result<(), String> {
        let line = self.peek_line();
        let tok = self.advance();
        if &tok == expected {
            Ok(())
        } else {
            Err(format!("Line {}: expected {}, got {}", line, tok_display(expected), tok_display(&tok)))
        }
    }

    fn skip_newlines(&mut self) {
        while matches!(self.peek_token(), Token::Newline) {
            self.advance();
        }
    }

    fn at_stmt_end(&self) -> bool {
        matches!(self.peek_token(), Token::Newline | Token::Eof | Token::RBrace)
    }

    fn expect_stmt_end(&mut self) -> Result<(), String> {
        if matches!(self.peek_token(), Token::Newline) {
            self.advance();
            Ok(())
        } else if matches!(self.peek_token(), Token::Eof | Token::RBrace) {
            Ok(())
        } else {
            Err(format!(
                "Line {}: expected end of statement, got {}",
                self.peek_line(),
                tok_display(self.peek_token())
            ))
        }
    }

    fn stmt(&self, kind: StmtKind, line: usize) -> Stmt {
        Stmt { kind, line }
    }

    fn parse_program(&mut self) -> Result<Vec<Stmt>, String> {
        let mut stmts = Vec::new();
        self.skip_newlines();
        while !matches!(self.peek_token(), Token::Eof) {
            stmts.push(self.parse_stmt()?);
            self.skip_newlines();
        }
        Ok(stmts)
    }

    fn parse_block(&mut self) -> Result<Vec<Stmt>, String> {
        self.expect(&Token::LBrace)?;
        self.skip_newlines();
        let mut stmts = Vec::new();
        while !matches!(self.peek_token(), Token::RBrace) {
            stmts.push(self.parse_stmt()?);
            self.skip_newlines();
        }
        self.expect(&Token::RBrace)?;
        Ok(stmts)
    }

    fn parse_stmt(&mut self) -> Result<Stmt, String> {
        match self.peek_token().clone() {
            Token::If => self.parse_if(),
            Token::For => self.parse_for(),
            Token::Fn => self.parse_fn_def(),
            Token::Return => self.parse_return(),
            Token::Break => {
                let line = self.peek_line();
                self.advance();
                self.expect_stmt_end()?;
                Ok(self.stmt(StmtKind::Break, line))
            }
            Token::Continue => {
                let line = self.peek_line();
                self.advance();
                self.expect_stmt_end()?;
                Ok(self.stmt(StmtKind::Continue, line))
            }
            Token::Import => self.parse_import(),
            _ => self.parse_expr_or_assign(),
        }
    }

    fn parse_if(&mut self) -> Result<Stmt, String> {
        let line = self.peek_line();
        self.expect(&Token::If)?;
        let cond = self.parse_expr()?;
        let then_body = self.parse_block()?;
        let else_body = if matches!(self.peek_token(), Token::Else) {
            self.advance();
            if matches!(self.peek_token(), Token::If) {
                let elif = self.parse_if()?;
                Some(vec![elif])
            } else {
                Some(self.parse_block()?)
            }
        } else {
            None
        };
        Ok(self.stmt(StmtKind::If(cond, then_body, else_body), line))
    }

    fn parse_for(&mut self) -> Result<Stmt, String> {
        let line = self.peek_line();
        self.expect(&Token::For)?;

        if let Token::Ident(name1) = self.peek_token().clone() {
            let saved = self.pos;

            self.advance();

            if matches!(self.peek_token(), Token::In) {
                self.advance();
                let iter_expr = self.parse_expr()?;
                let body = self.parse_block()?;
                return Ok(self.stmt(StmtKind::ForIn(name1, iter_expr, body), line));
            }

            if matches!(self.peek_token(), Token::Comma) {
                self.advance();
                if let Token::Ident(name2) = self.advance() {
                    self.expect(&Token::In)?;
                    let iter_expr = self.parse_expr()?;
                    let body = self.parse_block()?;
                    return Ok(self.stmt(StmtKind::ForInKV(name1, name2, iter_expr, body), line));
                } else {
                    return Err(format!(
                        "Line {}: expected variable name after ',' in for loop",
                        line
                    ));
                }
            }

            self.pos = saved;
        }

        let cond = self.parse_expr()?;
        let body = self.parse_block()?;
        Ok(self.stmt(StmtKind::ForCond(cond, body), line))
    }

    fn parse_fn_def(&mut self) -> Result<Stmt, String> {
        let line = self.peek_line();
        self.expect(&Token::Fn)?;

        if let Token::Ident(name) = self.peek_token().clone() {
            self.advance();
            self.expect(&Token::LParen)?;
            let params = self.parse_param_list()?;
            self.expect(&Token::RParen)?;
            let body = self.parse_block()?;
            return Ok(self.stmt(StmtKind::FnDef(name, params, body), line));
        }

        Err(format!("Line {}: expected function name after 'fn'", line))
    }

    fn parse_param_list(&mut self) -> Result<Vec<String>, String> {
        let mut params = Vec::new();
        if matches!(self.peek_token(), Token::RParen) {
            return Ok(params);
        }
        loop {
            let line = self.peek_line();
            if let Token::Ident(name) = self.advance() {
                params.push(name);
            } else {
                return Err(format!("Line {}: expected parameter name", line));
            }
            if !matches!(self.peek_token(), Token::Comma) {
                break;
            }
            self.advance();
        }
        Ok(params)
    }

    fn parse_return(&mut self) -> Result<Stmt, String> {
        let line = self.peek_line();
        self.expect(&Token::Return)?;
        if self.at_stmt_end() {
            self.expect_stmt_end()?;
            return Ok(self.stmt(StmtKind::Return(None), line));
        }
        let expr = self.parse_expr()?;
        self.expect_stmt_end()?;
        Ok(self.stmt(StmtKind::Return(Some(expr)), line))
    }

    fn parse_import(&mut self) -> Result<Stmt, String> {
        let line = self.peek_line();
        self.expect(&Token::Import)?;
        if let Token::Str(path) = self.peek_token().clone() {
            self.advance();
            let alias = if matches!(self.peek_token(), Token::As) {
                self.advance();
                let aline = self.peek_line();
                if let Token::Ident(name) = self.advance() {
                    Some(name)
                } else {
                    return Err(format!("Line {}: expected identifier after 'as'", aline));
                }
            } else {
                None
            };
            self.expect_stmt_end()?;
            return Ok(self.stmt(StmtKind::Import(path, alias), line));
        }
        Err(format!("Line {}: expected string path after 'import'", line))
    }

    fn parse_expr_or_assign(&mut self) -> Result<Stmt, String> {
        let line = self.peek_line();
        let expr = self.parse_expr()?;

        if matches!(self.peek_token(), Token::Eq) {
            self.advance();
            let value = self.parse_expr()?;
            self.expect_stmt_end()?;

            return match expr {
                Expr::Ident(name) => Ok(self.stmt(StmtKind::Assign(name, value), line)),
                Expr::Index(obj, idx) => {
                    Ok(self.stmt(StmtKind::IndexAssign(*obj, *idx, value), line))
                }
                Expr::Dot(obj, field) => {
                    Ok(self.stmt(StmtKind::DotAssign(*obj, field, value), line))
                }
                _ => Err(format!("Line {}: invalid assignment target (can only assign to variables, list[index], or map.field)", line)),
            };
        }

        self.expect_stmt_end()?;
        Ok(self.stmt(StmtKind::Expr(expr), line))
    }

    // Expression parsing with precedence climbing

    fn parse_expr(&mut self) -> Result<Expr, String> {
        self.parse_or()
    }

    fn parse_or(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_and()?;
        while matches!(self.peek_token(), Token::Or) {
            self.advance();
            let right = self.parse_and()?;
            left = Expr::BinOp(Box::new(left), BinOp::Or, Box::new(right));
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_equality()?;
        while matches!(self.peek_token(), Token::And) {
            self.advance();
            let right = self.parse_equality()?;
            left = Expr::BinOp(Box::new(left), BinOp::And, Box::new(right));
        }
        Ok(left)
    }

    fn parse_equality(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_comparison()?;
        loop {
            let op = match self.peek_token() {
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
            let op = match self.peek_token() {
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
            let op = match self.peek_token() {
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
            let op = match self.peek_token() {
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
        match self.peek_token() {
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
            match self.peek_token() {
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
                    let line = self.peek_line();
                    if let Token::Ident(field) = self.advance() {
                        expr = Expr::Dot(Box::new(expr), field);
                    } else {
                        return Err(format!("Line {}: expected field name after '.'", line));
                    }
                }
                _ => break,
            }
        }
        Ok(expr)
    }

    fn parse_arg_list(&mut self) -> Result<Vec<Expr>, String> {
        let mut args = Vec::new();
        if matches!(self.peek_token(), Token::RParen) {
            return Ok(args);
        }
        loop {
            args.push(self.parse_expr()?);
            if !matches!(self.peek_token(), Token::Comma) {
                break;
            }
            self.advance();
        }
        Ok(args)
    }

    fn parse_primary(&mut self) -> Result<Expr, String> {
        let line = self.peek_line();
        match self.peek_token().clone() {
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
            other => Err(format!("Line {}: unexpected {}", line, tok_display(&other))),
        }
    }

    fn parse_list_lit(&mut self) -> Result<Expr, String> {
        self.expect(&Token::LBracket)?;
        self.skip_newlines();
        let mut items = Vec::new();
        while !matches!(self.peek_token(), Token::RBracket) {
            items.push(self.parse_expr()?);
            self.skip_newlines();
            if matches!(self.peek_token(), Token::Comma) {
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
        while !matches!(self.peek_token(), Token::RBrace) {
            let key = if let Token::Ident(name) = self.peek_token().clone() {
                let saved = self.pos;
                self.advance();
                if matches!(self.peek_token(), Token::Colon) {
                    Expr::StrLit(name)
                } else {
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
            if matches!(self.peek_token(), Token::Comma) {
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
