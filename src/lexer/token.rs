#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    // Literals
    Integer(i64),
    Float(f64),
    String(String),
    Identifier(String),

    // Keywords — Imperative/Procedural
    Let,
    Mut,
    Fn,
    Return,
    If,
    Else,
    While,
    For,
    In,
    Break,
    Continue,

    // Keywords — OOP
    Struct,
    Impl,
    Trait,
    Self_,

    // Keywords — Functional
    Match,
    Enum,

    // Keywords — Logic/Declarative
    Query,
    Where,

    // Keywords — General
    True,
    False,
    And,
    Or,
    Not,
    Import,
    As,
    Type,
    Pub,

    // Keywords — ML/DS specific
    Tensor,
    Shape,
    Grad,

    // Operators
    Plus,       // +
    Minus,      // -
    Star,       // *
    Slash,      // /
    Percent,    // %
    Equal,      // =
    EqualEqual, // ==
    BangEqual,  // !=
    Bang,       // !
    Less,       // <
    LessEqual,  // <=
    Greater,    // >
    GreaterEqual, // >=
    Arrow,      // ->
    Pipe,       // |>
    AmpAmp,     // &&
    Bar,        // |

    // Delimiters
    LParen,     // (
    RParen,     // )
    LBrace,     // {
    RBrace,     // }
    LBracket,   // [
    RBracket,   // ]

    // Punctuation
    Comma,      // ,
    Dot,        // .
    Colon,      // :
    ColonColon, // ::
    Semicolon,  // ;
    At,         // @  (used for annotations: @gpu, @simd)

    // Doc comment: ## this is a doc comment
    DocComment(String),

    // Special
    Eof,
}

impl TokenKind {
    pub fn from_keyword(word: &str) -> Option<TokenKind> {
        match word {
            "let" => Some(TokenKind::Let),
            "mut" => Some(TokenKind::Mut),
            "fn" => Some(TokenKind::Fn),
            "return" => Some(TokenKind::Return),
            "if" => Some(TokenKind::If),
            "else" => Some(TokenKind::Else),
            "while" => Some(TokenKind::While),
            "for" => Some(TokenKind::For),
            "in" => Some(TokenKind::In),
            "break" => Some(TokenKind::Break),
            "continue" => Some(TokenKind::Continue),
            "struct" => Some(TokenKind::Struct),
            "impl" => Some(TokenKind::Impl),
            "trait" => Some(TokenKind::Trait),
            "self" => Some(TokenKind::Self_),
            "match" => Some(TokenKind::Match),
            "enum" => Some(TokenKind::Enum),
            "query" => Some(TokenKind::Query),
            "where" => Some(TokenKind::Where),
            "true" => Some(TokenKind::True),
            "false" => Some(TokenKind::False),
            "and" => Some(TokenKind::And),
            "or" => Some(TokenKind::Or),
            "not" => Some(TokenKind::Not),
            "import" => Some(TokenKind::Import),
            "as" => Some(TokenKind::As),
            "type" => Some(TokenKind::Type),
            "pub" => Some(TokenKind::Pub),
            "tensor" => Some(TokenKind::Tensor),
            "shape" => Some(TokenKind::Shape),
            "grad" => Some(TokenKind::Grad),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub col: usize,
}

#[derive(Debug, Clone)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}
