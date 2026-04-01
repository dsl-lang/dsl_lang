use crate::lexer::Span;

#[allow(dead_code)]
pub type NodeId = usize;

/// Annotations placed before declarations: `@gpu`, `@simd`, `@simd(width=8)`, `@derive(...)`
#[derive(Debug, Clone, PartialEq)]
pub enum Annotation {
    Gpu,                              // @gpu  — mark function as GPU kernel
    Simd,                             // @simd — hint: vectorize this function's loops
    SimdWidth(u64),                   // @simd(width=N) — explicit SIMD width hint
    Derive(Vec<String>),              // @derive(Display, Eq, Clone) — auto-derive trait impls
    Unknown(String),                  // @anything_else — preserved, ignored
}

// ─── Generic type parameters and trait bounds ────────────────────────────

/// A single trait bound: `T: Display + Eq`
#[derive(Debug, Clone)]
pub struct TraitBound {
    pub type_param: String,      // the type variable name, e.g. "T"
    pub traits: Vec<String>,     // trait names it must implement, e.g. ["Display", "Eq"]
}

/// Generic type parameter list: `<T>` or `<T: Display, U: Eq>`
#[derive(Debug, Clone)]
pub struct GenericParams {
    pub params: Vec<String>,           // param names ["T", "U"]
    pub bounds: Vec<TraitBound>,       // inline bounds from `<T: Bound>`
}

/// Top-level program: a list of items (functions, structs, etc.) and statements
#[derive(Debug, Clone)]
pub struct Program {
    pub items: Vec<Item>,
}

/// Top-level items
#[derive(Debug, Clone)]
pub enum Item {
    Function(FnDecl),
    Struct(StructDecl),
    Enum(EnumDecl),
    Trait(TraitDecl),
    Impl(ImplBlock),
    Import { path: String, #[allow(dead_code)] span: Span },
    Statement(Stmt),
}

// ─── Declarations ───────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct FnDecl {
    pub name: String,
    pub params: Vec<Param>,
    pub return_type: Option<TypeAnnotation>,
    pub body: Block,
    pub annotations: Vec<Annotation>,
    /// Doc comment lines from `## ...` immediately before this declaration
    pub doc_comment: Vec<String>,
    pub span: Span,
    /// Optional generic type parameters: `fn foo<T, U>(...)` or `fn foo<T: Bound>(...)`
    pub generic_params: Option<GenericParams>,
    /// Optional `where` clause: `fn foo<T>(...) where T: Display + Eq { ... }`
    pub where_clause: Vec<TraitBound>,
}

#[derive(Debug, Clone)]
pub struct Param {
    pub name: String,
    pub ty: Option<TypeAnnotation>,
    #[allow(dead_code)]
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct StructDecl {
    pub name: String,
    pub fields: Vec<StructField>,
    pub doc_comment: Vec<String>,
    #[allow(dead_code)]
    pub span: Span,
    /// Optional generic type parameters: `struct Pair<T> { ... }`
    pub generic_params: Option<GenericParams>,
    /// Traits derived via `@derive(Display, Eq, Clone)` annotation
    pub derive_traits: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct StructField {
    pub name: String,
    pub ty: TypeAnnotation,
    #[allow(dead_code)]
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct EnumDecl {
    pub name: String,
    pub variants: Vec<EnumVariant>,
    pub doc_comment: Vec<String>,
    #[allow(dead_code)]
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct EnumVariant {
    pub name: String,
    pub fields: Vec<TypeAnnotation>,
    #[allow(dead_code)]
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct TraitDecl {
    pub name: String,
    pub methods: Vec<FnDecl>,
    pub span: Span,
    /// Associated type declarations: `type Item;` → ["Item"]
    pub associated_types: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ImplBlock {
    pub target: String,
    pub trait_name: Option<String>,
    pub methods: Vec<FnDecl>,
    pub span: Span,
    /// Associated type definitions: `type Item = int`
    pub associated_type_defs: Vec<(String, TypeAnnotation)>,
}

// ─── Types ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum TypeAnnotation {
    Named(String),                          // e.g., `int`, `float`, `String`
    Array(Box<TypeAnnotation>),             // e.g., `[int]`
    Tensor(Box<TypeAnnotation>, Vec<Expr>), // e.g., `tensor[float, 3, 4]`
    Function(Vec<TypeAnnotation>, Box<TypeAnnotation>), // e.g., `(int, int) -> int`
    Generic(String, Vec<TypeAnnotation>),   // e.g., `Option[int]`
}

// ─── Statements ─────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum Stmt {
    Let {
        name: String,
        mutable: bool,
        ty: Option<TypeAnnotation>,
        value: Expr,
        span: Span,
    },
    Expr(Expr),
    Return {
        value: Option<Expr>,
        span: Span,
    },
    While {
        condition: Expr,
        body: Block,
        span: Span,
    },
    For {
        var: String,
        iter: Expr,
        body: Block,
        span: Span,
    },
    Break(Span),
    Continue(Span),
    /// Destructuring let: `let Point { x, y } = p`
    LetPattern {
        pattern: Pattern,
        value: Box<Expr>,
        mutable: bool,
        span: Span,
    },
}

// ─── Expressions ────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub enum Expr {
    // Literals
    IntLiteral(i64, Span),
    FloatLiteral(f64, Span),
    StringLiteral(String, Span),
    BoolLiteral(bool, Span),

    // Identifiers
    Ident(String, Span),

    // Enum variant: EnumName::Variant or EnumName::Variant(args)
    EnumVariant {
        enum_name: String,
        variant: String,
        args: Vec<Expr>,
        span: Span,
    },

    // Compound
    Array(Vec<Expr>, Span),

    // Operations
    Binary {
        op: BinOp,
        left: Box<Expr>,
        right: Box<Expr>,
        span: Span,
    },
    Unary {
        op: UnaryOp,
        operand: Box<Expr>,
        span: Span,
    },

    // Control flow as expressions
    If {
        condition: Box<Expr>,
        then_block: Block,
        else_block: Option<Block>,
        span: Span,
    },
    Match {
        expr: Box<Expr>,
        arms: Vec<MatchArm>,
        span: Span,
    },

    // Functions
    Call {
        callee: Box<Expr>,
        args: Vec<Expr>,
        /// Named arguments: `foo(x=1, y=2)`.  When non-empty, positional `args` is empty.
        named_args: Vec<(String, Expr)>,
        span: Span,
    },
    Lambda {
        params: Vec<Param>,
        body: Box<Expr>,
        span: Span,
    },

    // OOP
    FieldAccess {
        object: Box<Expr>,
        field: String,
        span: Span,
    },
    MethodCall {
        object: Box<Expr>,
        method: String,
        args: Vec<Expr>,
        /// Named arguments for method calls: `obj.foo(x=1)`
        named_args: Vec<(String, Expr)>,
        span: Span,
    },

    // Indexing
    Index {
        object: Box<Expr>,
        index: Box<Expr>,
        span: Span,
    },

    // Tensor slicing: t[start:stop:step, ...]
    // Each axis gets one IndexArg: either an integer index or a slice range.
    TensorIndex {
        object: Box<Expr>,
        /// One entry per axis (comma-separated inside []).
        /// Single-element list with IndexArg::Index means ordinary integer indexing.
        axes: Vec<IndexArg>,
        span: Span,
    },

    // Pipeline operator: expr |> fn
    Pipeline {
        left: Box<Expr>,
        right: Box<Expr>,
        span: Span,
    },

    // Assignment
    Assign {
        target: Box<Expr>,
        value: Box<Expr>,
        span: Span,
    },

    // Struct literal
    StructLiteral {
        name: String,
        fields: Vec<(String, Expr)>,
        span: Span,
    },

    // Block expression
    Block(Block),

    // Automatic differentiation: grad(f, x) -> gradient of f at x
    Grad {
        func: Box<Expr>,
        point: Box<Expr>,
        span: Span,
    },

    /// String interpolation: `"Hello {name}, you are {age}!"`
    /// `parts` alternates: [literal, expr, literal, expr, …, literal]
    /// Even-indexed parts are raw string segments; odd-indexed are sub-expressions.
    StringInterpolation {
        parts: Vec<InterpolationPart>,
        span: Span,
    },

    /// `expr?` — propagate Err/None upward (early return from enclosing function)
    Try {
        expr: Box<Expr>,
        span: Span,
    },
}

/// One segment of a string interpolation expression.
#[derive(Debug, Clone)]
pub enum InterpolationPart {
    /// A raw string literal segment (between `{…}` delimiters)
    Literal(String),
    /// A parsed sub-expression `{expr}`
    Expr(Expr),
}

/// One axis specifier inside `t[...]`: either an integer index or a slice range.
#[derive(Debug, Clone)]
pub enum IndexArg {
    /// Integer index: `t[2]` or one dimension of `t[2, 1:3]`
    Index(Expr),
    /// Slice range: `start:stop` or `start:stop:step` (any part optional)
    /// `t[:]`      → Slice { start: None, stop: None, step: None }
    /// `t[1:4]`    → Slice { start: Some(1), stop: Some(4), step: None }
    /// `t[::2]`    → Slice { start: None, stop: None, step: Some(2) }
    Slice {
        start: Option<Box<Expr>>,
        stop:  Option<Box<Expr>>,
        step:  Option<Box<Expr>>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Eq,
    Neq,
    Lt,
    Lte,
    Gt,
    Gte,
    And,
    Or,
}

#[derive(Debug, Clone, PartialEq)]
pub enum UnaryOp {
    Neg,
    Not,
}

#[derive(Debug, Clone)]
pub struct MatchArm {
    pub pattern: Pattern,
    pub guard: Option<Expr>,   // optional `if <expr>` guard clause
    pub body: Expr,
    #[allow(dead_code)]
    pub span: Span,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum Pattern {
    Wildcard(Span),
    Literal(Expr),
    Ident(String, Span),
    Constructor {
        name: String,
        fields: Vec<Pattern>,
        span: Span,
    },
    /// Struct pattern: `Point { x, y }` or `Point { x: px, y: py }`
    /// Each field is (field_name, sub_pattern)
    Struct {
        name: String,
        fields: Vec<(String, Pattern)>,
        span: Span,
    },
    /// Or pattern: `1 | 2 | 3`
    Or(Box<Pattern>, Box<Pattern>, Span),
}

impl Pattern {
    /// Return a representative span for this pattern (used for or-pattern wrapping).
    pub fn span_of(&self) -> Span {
        match self {
            Pattern::Wildcard(s) => s.clone(),
            Pattern::Ident(_, s) => s.clone(),
            Pattern::Literal(expr) => expr_span(expr),
            Pattern::Constructor { span, .. } => span.clone(),
            Pattern::Struct { span, .. } => span.clone(),
            Pattern::Or(_, _, s) => s.clone(),
        }
    }
}

/// Extract a span from an expression (best-effort).
pub fn expr_span(expr: &Expr) -> Span {
    match expr {
        Expr::IntLiteral(_, s) | Expr::FloatLiteral(_, s) | Expr::BoolLiteral(_, s) => s.clone(),
        Expr::StringLiteral(_, s) => s.clone(),
        Expr::Ident(_, s) => s.clone(),
        Expr::Binary { span, .. } | Expr::Unary { span, .. } => span.clone(),
        Expr::Call { span, .. } => span.clone(),
        Expr::If { span, .. } => span.clone(),
        Expr::Match { span, .. } => span.clone(),
        Expr::Lambda { span, .. } => span.clone(),
        Expr::Index { span, .. } => span.clone(),
        Expr::FieldAccess { span, .. } => span.clone(),
        Expr::MethodCall { span, .. } => span.clone(),
        Expr::StructLiteral { span, .. } => span.clone(),
        Expr::EnumVariant { span, .. } => span.clone(),
        Expr::Array(_, s) => s.clone(),
        Expr::Assign { span, .. } => span.clone(),
        Expr::Pipeline { span, .. } => span.clone(),
        Expr::StringInterpolation { span, .. } => span.clone(),
        Expr::Try { span, .. } => span.clone(),
        Expr::Grad { span, .. } => span.clone(),
        Expr::TensorIndex { span, .. } => span.clone(),
        Expr::Block(b) => b.span.clone(),
    }
}
