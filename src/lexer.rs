#[derive(Clone, Debug, PartialEq)]
pub enum Token {
    // Literals
    Int(i64),
    Float(f64),
    Str(String),
    Ident(String),

    // Keywords
    Fn,
    Return,
    If,
    Else,
    For,
    In,
    True,
    False,
    Nil,
    And,
    Or,
    Not,
    Break,
    Continue,
    Import,
    As,

    // Operators
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Eq,
    EqEq,
    BangEq,
    Lt,
    Gt,
    LtEq,
    GtEq,

    // Punctuation
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Comma,
    Dot,
    Colon,

    // Structure
    Newline,
    Eof,
}

#[derive(Clone, Debug)]
pub struct Spanned {
    pub token: Token,
    pub line: usize,
}

pub fn tokenize(source: &str) -> Result<Vec<Spanned>, String> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = source.chars().collect();
    let mut i = 0;
    let mut line: usize = 1;

    while i < chars.len() {
        let c = chars[i];

        // Skip spaces and tabs
        if c == ' ' || c == '\t' || c == '\r' {
            i += 1;
            continue;
        }

        // Comments
        if c == '#' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }

        // Newlines
        if c == '\n' {
            // Collapse multiple newlines, skip if last token was already a newline
            if !matches!(tokens.last(), Some(Spanned { token: Token::Newline, .. }) | None) {
                tokens.push(Spanned { token: Token::Newline, line });
            }
            line += 1;
            i += 1;
            continue;
        }

        // Strings
        if c == '"' {
            let start_line = line;
            i += 1;
            let mut s = String::new();
            while i < chars.len() && chars[i] != '"' {
                if chars[i] == '\n' {
                    line += 1;
                }
                if chars[i] == '\\' && i + 1 < chars.len() {
                    i += 1;
                    match chars[i] {
                        'n' => s.push('\n'),
                        't' => s.push('\t'),
                        '\\' => s.push('\\'),
                        '"' => s.push('"'),
                        other => {
                            s.push('\\');
                            s.push(other);
                        }
                    }
                } else {
                    s.push(chars[i]);
                }
                i += 1;
            }
            if i >= chars.len() {
                return Err(format!("Line {}: unterminated string (missing closing '\"')", start_line));
            }
            i += 1; // skip closing quote
            tokens.push(Spanned { token: Token::Str(s), line: start_line });
            continue;
        }

        // Numbers
        if c.is_ascii_digit() {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            if i < chars.len() && chars[i] == '.' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit() {
                i += 1; // skip dot
                while i < chars.len() && chars[i].is_ascii_digit() {
                    i += 1;
                }
                let s: String = chars[start..i].iter().collect();
                let f: f64 = s.parse().map_err(|e| format!("Line {}: Invalid float: {}", line, e))?;
                tokens.push(Spanned { token: Token::Float(f), line });
            } else {
                let s: String = chars[start..i].iter().collect();
                let n: i64 = s.parse().map_err(|e| format!("Line {}: Invalid int: {}", line, e))?;
                tokens.push(Spanned { token: Token::Int(n), line });
            }
            continue;
        }

        // Identifiers and keywords
        if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let tok = match word.as_str() {
                "fn" => Token::Fn,
                "return" => Token::Return,
                "if" => Token::If,
                "else" => Token::Else,
                "for" => Token::For,
                "in" => Token::In,
                "true" => Token::True,
                "false" => Token::False,
                "nil" => Token::Nil,
                "and" => Token::And,
                "or" => Token::Or,
                "not" => Token::Not,
                "break" => Token::Break,
                "continue" => Token::Continue,
                "import" => Token::Import,
                "as" => Token::As,
                _ => Token::Ident(word),
            };
            tokens.push(Spanned { token: tok, line });
            continue;
        }

        // Two-character operators
        if i + 1 < chars.len() {
            let two: String = chars[i..i + 2].iter().collect();
            let tok = match two.as_str() {
                "==" => Some(Token::EqEq),
                "!=" => Some(Token::BangEq),
                "<=" => Some(Token::LtEq),
                ">=" => Some(Token::GtEq),
                _ => None,
            };
            if let Some(t) = tok {
                tokens.push(Spanned { token: t, line });
                i += 2;
                continue;
            }
        }

        // Single-character tokens
        let tok = match c {
            '+' => Token::Plus,
            '-' => Token::Minus,
            '*' => Token::Star,
            '/' => Token::Slash,
            '%' => Token::Percent,
            '=' => Token::Eq,
            '<' => Token::Lt,
            '>' => Token::Gt,
            '(' => Token::LParen,
            ')' => Token::RParen,
            '{' => Token::LBrace,
            '}' => Token::RBrace,
            '[' => Token::LBracket,
            ']' => Token::RBracket,
            ',' => Token::Comma,
            '.' => Token::Dot,
            ':' => Token::Colon,
            _ => return Err(format!("Line {}: unexpected character '{}'", line, c)),
        };
        tokens.push(Spanned { token: tok, line });
        i += 1;
    }

    // Ensure we end cleanly
    if !matches!(tokens.last(), Some(Spanned { token: Token::Newline, .. }) | None) {
        tokens.push(Spanned { token: Token::Newline, line });
    }
    tokens.push(Spanned { token: Token::Eof, line });
    Ok(tokens)
}
