mod token;

pub use token::{Token, TokenKind, Span};

use std::str::Chars;
use std::iter::Peekable;

pub struct Lexer<'src> {
    source: &'src str,
    chars: Peekable<Chars<'src>>,
    pos: usize,
    line: usize,
    col: usize,
    /// Buffered doc comment collected inside skip_whitespace_and_comments
    pending_doc: Option<String>,
}

impl<'src> Lexer<'src> {
    pub fn new(source: &'src str) -> Self {
        Self {
            source,
            chars: source.chars().peekable(),
            pos: 0,
            line: 1,
            col: 1,
            pending_doc: None,
        }
    }

    pub fn tokenize(&mut self) -> Result<Vec<Token>, LexError> {
        let mut tokens = Vec::new();
        loop {
            let tok = self.next_token()?;
            let is_eof = tok.kind == TokenKind::Eof;
            tokens.push(tok);
            if is_eof {
                break;
            }
        }
        Ok(tokens)
    }

    fn next_token(&mut self) -> Result<Token, LexError> {
        self.skip_whitespace_and_comments();

        // If skip_whitespace_and_comments collected a doc comment, emit it now
        if let Some(text) = self.pending_doc.take() {
            let span = Span { start: self.pos, end: self.pos, line: self.line, col: self.col };
            return Ok(Token { kind: TokenKind::DocComment(text), span });
        }

        let start_pos = self.pos;
        let start_line = self.line;
        let start_col = self.col;

        let kind = match self.peek() {
            None => TokenKind::Eof,
            Some(c) => match c {
                // Numbers
                '0'..='9' => self.lex_number()?,

                // Identifiers and keywords
                'a'..='z' | 'A'..='Z' | '_' => self.lex_identifier(),

                // Strings
                '"' => self.lex_string()?,

                // Operators and punctuation
                '+' => { self.advance(); TokenKind::Plus }
                '-' => {
                    self.advance();
                    if self.peek() == Some('>') {
                        self.advance();
                        TokenKind::Arrow
                    } else {
                        TokenKind::Minus
                    }
                }
                '*' => { self.advance(); TokenKind::Star }
                '/' => { self.advance(); TokenKind::Slash }
                '%' => { self.advance(); TokenKind::Percent }

                '=' => {
                    self.advance();
                    if self.peek() == Some('=') {
                        self.advance();
                        TokenKind::EqualEqual
                    } else {
                        TokenKind::Equal
                    }
                }
                '!' => {
                    self.advance();
                    if self.peek() == Some('=') {
                        self.advance();
                        TokenKind::BangEqual
                    } else {
                        TokenKind::Bang
                    }
                }
                '<' => {
                    self.advance();
                    if self.peek() == Some('=') {
                        self.advance();
                        TokenKind::LessEqual
                    } else {
                        TokenKind::Less
                    }
                }
                '>' => {
                    self.advance();
                    if self.peek() == Some('=') {
                        self.advance();
                        TokenKind::GreaterEqual
                    } else {
                        TokenKind::Greater
                    }
                }

                '(' => { self.advance(); TokenKind::LParen }
                ')' => { self.advance(); TokenKind::RParen }
                '{' => { self.advance(); TokenKind::LBrace }
                '}' => { self.advance(); TokenKind::RBrace }
                '[' => { self.advance(); TokenKind::LBracket }
                ']' => { self.advance(); TokenKind::RBracket }
                ',' => { self.advance(); TokenKind::Comma }
                '.' => { self.advance(); TokenKind::Dot }
                ':' => {
                    self.advance();
                    if self.peek() == Some(':') {
                        self.advance();
                        TokenKind::ColonColon
                    } else {
                        TokenKind::Colon
                    }
                }
                ';' => { self.advance(); TokenKind::Semicolon }
                '@' => { self.advance(); TokenKind::At }
                '|' => {
                    self.advance();
                    if self.peek() == Some('>') {
                        self.advance();
                        TokenKind::Pipe
                    } else {
                        TokenKind::Bar
                    }
                }
                '&' => {
                    self.advance();
                    if self.peek() == Some('&') {
                        self.advance();
                        TokenKind::AmpAmp
                    } else {
                        return Err(LexError {
                            message: "unexpected '&', did you mean '&&'?".into(),
                            line: start_line,
                            col: start_col,
                        });
                    }
                }

                _ => {
                    return Err(LexError {
                        message: format!("unexpected character '{}'", c),
                        line: start_line,
                        col: start_col,
                    });
                }
            },
        };

        let span = Span {
            start: start_pos,
            end: self.pos,
            line: start_line,
            col: start_col,
        };

        Ok(Token { kind, span })
    }

    fn lex_number(&mut self) -> Result<TokenKind, LexError> {
        let start = self.pos;
        while let Some('0'..='9') = self.peek() {
            self.advance();
        }
        if self.peek() == Some('.') {
            // Check it's not a method call like `1.method()`
            let next_pos = self.pos + 1;
            if next_pos < self.source.len() {
                let next_char = self.source[next_pos..].chars().next();
                if let Some('0'..='9') = next_char {
                    self.advance(); // consume '.'
                    while let Some('0'..='9') = self.peek() {
                        self.advance();
                    }
                    let text = &self.source[start..self.pos];
                    let value: f64 = text.parse().unwrap();
                    return Ok(TokenKind::Float(value));
                }
            }
        }
        let text = &self.source[start..self.pos];
        let value: i64 = text.parse().unwrap();
        Ok(TokenKind::Integer(value))
    }

    fn lex_identifier(&mut self) -> TokenKind {
        let start = self.pos;
        while let Some('a'..='z' | 'A'..='Z' | '0'..='9' | '_') = self.peek() {
            self.advance();
        }
        let text = &self.source[start..self.pos];
        TokenKind::from_keyword(text).unwrap_or_else(|| TokenKind::Identifier(text.to_string()))
    }

    fn lex_string(&mut self) -> Result<TokenKind, LexError> {
        let start_line = self.line;
        let start_col = self.col;
        self.advance(); // consume opening '"'
        let mut value = String::new();
        loop {
            match self.peek() {
                None => {
                    return Err(LexError {
                        message: "unterminated string".into(),
                        line: start_line,
                        col: start_col,
                    });
                }
                Some('"') => {
                    self.advance();
                    break;
                }
                Some('\\') => {
                    self.advance();
                    match self.peek() {
                        Some('n') => { self.advance(); value.push('\n'); }
                        Some('t') => { self.advance(); value.push('\t'); }
                        Some('\\') => { self.advance(); value.push('\\'); }
                        Some('"') => { self.advance(); value.push('"'); }
                        _ => {
                            return Err(LexError {
                                message: "invalid escape sequence".into(),
                                line: self.line,
                                col: self.col,
                            });
                        }
                    }
                }
                Some(c) => {
                    self.advance();
                    value.push(c);
                }
            }
        }
        Ok(TokenKind::String(value))
    }

    fn skip_whitespace_and_comments(&mut self) {
        loop {
            match self.peek() {
                Some(' ' | '\t' | '\r') => { self.advance(); }
                Some('\n') => {
                    self.advance();
                    self.line += 1;
                    self.col = 1;
                }
                Some('#') => {
                    // Only skip plain comments (#) here.
                    // Doc comments (##) are handled by the main tokenizer — stop skipping.
                    // Peek at the second character without consuming:
                    // We can't peek two chars ahead without consuming, so we check
                    // by advancing the first '#', then checking next char.
                    self.advance(); // consume first '#'
                    if self.peek() == Some('#') {
                        // This is a doc comment — stop here. The chars iterator still has
                        // the second '#'. We create a synthetic '#' re-entry by setting a
                        // flag that causes the outer loop to re-emit '#' ... but we can't
                        // un-advance. Simplest fix: collect the doc comment right here and
                        // store it in a pending_doc_comment field on the Lexer.
                        self.advance(); // consume second '#'
                        let mut text = String::new();
                        while let Some(c) = self.peek() {
                            if c == '\n' { break; }
                            self.advance();
                            text.push(c);
                        }
                        self.pending_doc = Some(text.trim().to_string());
                        break; // stop skipping; main loop will emit the pending token
                    } else {
                        // Plain comment — skip rest of line
                        while let Some(c) = self.peek() {
                            if c == '\n' { break; }
                            self.advance();
                        }
                    }
                }
                _ => break,
            }
        }
    }

    fn peek(&mut self) -> Option<char> {
        self.chars.peek().copied()
    }

    fn advance(&mut self) -> Option<char> {
        if let Some(c) = self.chars.next() {
            self.pos += c.len_utf8();
            if c != '\n' {
                self.col += 1;
            }
            Some(c)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone)]
pub struct LexError {
    pub message: String,
    pub line: usize,
    pub col: usize,
}

impl std::fmt::Display for LexError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Lex error at {}:{}: {}", self.line, self.col, self.message)
    }
}

impl std::error::Error for LexError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_arithmetic() {
        let mut lexer = Lexer::new("1 + 2 * 3");
        let tokens = lexer.tokenize().unwrap();
        assert_eq!(tokens.len(), 6); // 5 tokens + EOF
        assert_eq!(tokens[0].kind, TokenKind::Integer(1));
        assert_eq!(tokens[1].kind, TokenKind::Plus);
        assert_eq!(tokens[2].kind, TokenKind::Integer(2));
        assert_eq!(tokens[3].kind, TokenKind::Star);
        assert_eq!(tokens[4].kind, TokenKind::Integer(3));
        assert_eq!(tokens[5].kind, TokenKind::Eof);
    }

    #[test]
    fn test_keywords() {
        let mut lexer = Lexer::new("let fn if else true false");
        let tokens = lexer.tokenize().unwrap();
        assert_eq!(tokens[0].kind, TokenKind::Let);
        assert_eq!(tokens[1].kind, TokenKind::Fn);
        assert_eq!(tokens[2].kind, TokenKind::If);
        assert_eq!(tokens[3].kind, TokenKind::Else);
        assert_eq!(tokens[4].kind, TokenKind::True);
        assert_eq!(tokens[5].kind, TokenKind::False);
    }

    #[test]
    fn test_string() {
        let mut lexer = Lexer::new("\"hello\\nworld\"");
        let tokens = lexer.tokenize().unwrap();
        assert_eq!(tokens[0].kind, TokenKind::String("hello\nworld".to_string()));
    }

    #[test]
    fn test_float() {
        let mut lexer = Lexer::new("3.14");
        let tokens = lexer.tokenize().unwrap();
        assert_eq!(tokens[0].kind, TokenKind::Float(3.14));
    }

    #[test]
    fn test_comments() {
        let mut lexer = Lexer::new("1 + 2 # this is a comment\n3");
        let tokens = lexer.tokenize().unwrap();
        assert_eq!(tokens.len(), 5); // 1 + 2 3 EOF
        assert_eq!(tokens[3].kind, TokenKind::Integer(3));
    }
}
