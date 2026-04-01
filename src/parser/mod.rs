use crate::ast::*;
use crate::lexer::{Token, TokenKind, Span};

pub struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

#[derive(Debug, Clone)]
pub struct ParseError {
    pub message: String,
    pub span: Span,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Parse error at {}:{}: {}", self.span.line, self.span.col, self.message)
    }
}

impl std::error::Error for ParseError {}

type ParseResult<T> = Result<T, ParseError>;

impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, pos: 0 }
    }

    /// Parse the full program, collecting all parse errors rather than stopping at first.
    /// Returns `Err` containing all errors joined if any item fails to parse.
    pub fn parse_program(&mut self) -> ParseResult<Program> {
        let mut items = Vec::new();
        let mut errors: Vec<ParseError> = Vec::new();

        while !self.is_at_end() {
            match self.parse_item() {
                Ok(item) => items.push(item),
                Err(e) => {
                    errors.push(e);
                    // Synchronize: skip tokens until we reach a likely statement boundary
                    self.synchronize();
                }
            }
        }

        if errors.is_empty() {
            Ok(Program { items })
        } else {
            // Return the first error (other errors captured in message)
            let msgs: Vec<String> = errors.iter().map(|e| e.to_string()).collect();
            Err(ParseError {
                message: msgs.join("\n"),
                span: errors[0].span.clone(),
            })
        }
    }

    /// Skip tokens after a parse error until a safe recovery point.
    /// Safe points: start of a new top-level item (fn, let, struct, etc.) or EOF.
    fn synchronize(&mut self) {
        while !self.is_at_end() {
            // Stop before any top-level keyword that starts a new item
            match self.peek_kind() {
                TokenKind::Fn | TokenKind::Let | TokenKind::Struct | TokenKind::Enum
                | TokenKind::Impl | TokenKind::Trait | TokenKind::Import | TokenKind::At
                | TokenKind::DocComment(_) => return,
                _ => {}
            }
            // Also stop after a semicolon (end of statement)
            if *self.peek_kind() == TokenKind::Semicolon {
                self.advance();
                return;
            }
            self.advance();
        }
    }

    // ─── Items ──────────────────────────────────────────────────────────

    fn parse_item(&mut self) -> ParseResult<Item> {
        // Collect doc comments (## lines) before the item
        let mut doc_lines: Vec<String> = Vec::new();
        while matches!(self.peek_kind(), TokenKind::DocComment(_)) {
            if let TokenKind::DocComment(text) = self.advance().kind {
                doc_lines.push(text);
            }
        }

        // Collect any annotations before the item (@gpu, @simd, etc.)
        let annotations = self.parse_annotations()?;

        match self.peek_kind() {
            TokenKind::Fn => {
                let mut decl = self.parse_fn_decl_with_annotations(annotations)?;
                decl.doc_comment = doc_lines;
                Ok(Item::Function(decl))
            }
            TokenKind::Struct => {
                let mut decl = self.parse_struct_decl_with_annotations(annotations)?;
                decl.doc_comment = doc_lines;
                Ok(Item::Struct(decl))
            }
            TokenKind::Enum => {
                let mut decl = self.parse_enum_decl()?;
                decl.doc_comment = doc_lines;
                Ok(Item::Enum(decl))
            }
            TokenKind::Trait => Ok(Item::Trait(self.parse_trait_decl()?)),
            TokenKind::Impl => Ok(Item::Impl(self.parse_impl_block()?)),
            TokenKind::Import => {
                let span = self.advance().span;
                // import "path/to/file" or import module_name
                let path = match self.peek().kind.clone() {
                    TokenKind::String(s) => { self.advance(); s }
                    TokenKind::Identifier(name) => {
                        self.advance();
                        let mut path = name;
                        while self.check(&TokenKind::Dot) {
                            self.advance();
                            let segment = self.expect_identifier()?;
                            path = format!("{}/{}", path, segment);
                        }
                        format!("{}.dsl", path)
                    }
                    _ => return Err(ParseError {
                        message: "expected string or module path after 'import'".to_string(),
                        span: self.current_span(),
                    }),
                };
                Ok(Item::Import { path, span })
            }
            _ => Ok(Item::Statement(self.parse_stmt()?)),
        }
    }

    fn parse_fn_decl(&mut self) -> ParseResult<FnDecl> {
        self.parse_fn_decl_with_annotations(Vec::new())
    }

    fn parse_fn_decl_with_annotations(&mut self, annotations: Vec<crate::ast::Annotation>) -> ParseResult<FnDecl> {
        let span = self.expect(TokenKind::Fn)?.span;
        let name = self.expect_identifier()?;

        // Optional generic params: `fn foo<T: Bound, U>(...)`
        let generic_params = if self.check(&TokenKind::Less) {
            Some(self.parse_generic_params()?)
        } else {
            None
        };

        self.expect(TokenKind::LParen)?;
        let params = self.parse_params()?;
        self.expect(TokenKind::RParen)?;

        let return_type = if self.check(&TokenKind::Arrow) {
            self.advance();
            Some(self.parse_type()?)
        } else {
            None
        };

        // Optional where clause: `where T: Display + Eq`
        let where_clause = self.parse_where_clause()?;

        let body = self.parse_block()?;
        Ok(FnDecl { name, params, return_type, body, annotations, doc_comment: Vec::new(), span, generic_params, where_clause })
    }

    /// Parse generic type parameters: `<T>` or `<T: Bound1 + Bound2, U>`
    fn parse_generic_params(&mut self) -> ParseResult<GenericParams> {
        self.expect(TokenKind::Less)?;
        let mut params = Vec::new();
        let mut bounds = Vec::new();
        loop {
            let param_name = self.expect_identifier()?;
            params.push(param_name.clone());
            // Check for inline bounds: `T: Bound1 + Bound2`
            if self.check(&TokenKind::Colon) {
                self.advance();
                let mut trait_names = Vec::new();
                trait_names.push(self.expect_identifier()?);
                while self.check(&TokenKind::Plus) {
                    self.advance();
                    trait_names.push(self.expect_identifier()?);
                }
                bounds.push(TraitBound { type_param: param_name, traits: trait_names });
            }
            if !self.check(&TokenKind::Comma) { break; }
            self.advance();
            if self.check(&TokenKind::Greater) { break; }
        }
        self.expect(TokenKind::Greater)?;
        Ok(GenericParams { params, bounds })
    }

    /// Parse a `where` clause: `where T: Bound1 + Bound2, U: Bound3`
    fn parse_where_clause(&mut self) -> ParseResult<Vec<TraitBound>> {
        let mut bounds = Vec::new();
        if !self.check(&TokenKind::Where) { return Ok(bounds); }
        self.advance(); // consume 'where'
        loop {
            let param = self.expect_identifier()?;
            self.expect(TokenKind::Colon)?;
            let mut traits = Vec::new();
            traits.push(self.expect_identifier()?);
            while self.check(&TokenKind::Plus) {
                self.advance();
                traits.push(self.expect_identifier()?);
            }
            bounds.push(TraitBound { type_param: param, traits });
            if !self.check(&TokenKind::Comma) { break; }
            self.advance();
            // Stop at LBrace (start of body)
            if self.check(&TokenKind::LBrace) { break; }
        }
        Ok(bounds)
    }

    /// Parse zero or more `@annotation` markers before a declaration.
    fn parse_annotations(&mut self) -> ParseResult<Vec<crate::ast::Annotation>> {
        let mut annotations = Vec::new();
        while self.check(&TokenKind::At) {
            self.advance(); // consume '@'
            let name = self.expect_identifier()?;
            let ann = match name.as_str() {
                "gpu" => crate::ast::Annotation::Gpu,
                "simd" => {
                    // Optional: @simd(width=N)
                    if self.check(&TokenKind::LParen) {
                        self.advance(); // consume '('
                        // expect `width = N`
                        let key = self.expect_identifier()?;
                        if key == "width" {
                            self.expect(TokenKind::Equal)?;
                            if let TokenKind::Integer(n) = self.peek().kind.clone() {
                                self.advance();
                                self.expect(TokenKind::RParen)?;
                                crate::ast::Annotation::SimdWidth(n as u64)
                            } else {
                                self.expect(TokenKind::RParen)?;
                                crate::ast::Annotation::Simd
                            }
                        } else {
                            self.expect(TokenKind::RParen)?;
                            crate::ast::Annotation::Simd
                        }
                    } else {
                        crate::ast::Annotation::Simd
                    }
                }
                "derive" => {
                    // @derive(Display, Eq, Clone)
                    self.expect(TokenKind::LParen)?;
                    let mut traits = Vec::new();
                    if !self.check(&TokenKind::RParen) {
                        traits.push(self.expect_identifier()?);
                        while self.check(&TokenKind::Comma) {
                            self.advance();
                            if !self.check(&TokenKind::RParen) {
                                traits.push(self.expect_identifier()?);
                            }
                        }
                    }
                    self.expect(TokenKind::RParen)?;
                    crate::ast::Annotation::Derive(traits)
                }
                other => crate::ast::Annotation::Unknown(other.to_string()),
            };
            annotations.push(ann);
        }
        Ok(annotations)
    }

    fn parse_params(&mut self) -> ParseResult<Vec<Param>> {
        let mut params = Vec::new();
        if !self.check(&TokenKind::RParen) {
            params.push(self.parse_param()?);
            while self.check(&TokenKind::Comma) {
                self.advance();
                if self.check(&TokenKind::RParen) { break; }
                params.push(self.parse_param()?);
            }
        }
        Ok(params)
    }

    fn parse_param(&mut self) -> ParseResult<Param> {
        let span = self.current_span();
        let name = self.expect_identifier()?;
        let ty = if self.check(&TokenKind::Colon) {
            self.advance();
            Some(self.parse_type()?)
        } else {
            None
        };
        Ok(Param { name, ty, span })
    }

    fn parse_struct_decl_with_annotations(&mut self, annotations: Vec<crate::ast::Annotation>) -> ParseResult<StructDecl> {
        let span = self.expect(TokenKind::Struct)?.span;
        let name = self.expect_identifier()?;

        // Optional generic params: `struct Pair<T> { ... }`
        let generic_params = if self.check(&TokenKind::Less) {
            Some(self.parse_generic_params()?)
        } else {
            None
        };

        // Extract @derive traits from annotations
        let derive_traits: Vec<String> = annotations.iter()
            .flat_map(|a| if let crate::ast::Annotation::Derive(traits) = a { traits.clone() } else { vec![] })
            .collect();

        self.expect(TokenKind::LBrace)?;
        let mut fields = Vec::new();
        while !self.check(&TokenKind::RBrace) && !self.is_at_end() {
            let field_span = self.current_span();
            let fname = self.expect_identifier()?;
            self.expect(TokenKind::Colon)?;
            let ty = self.parse_type()?;
            fields.push(StructField { name: fname, ty, span: field_span });
            if !self.check(&TokenKind::RBrace) {
                self.expect(TokenKind::Comma)?;
            }
        }
        self.expect(TokenKind::RBrace)?;
        Ok(StructDecl { name, fields, doc_comment: Vec::new(), span, generic_params, derive_traits })
    }

    fn parse_enum_decl(&mut self) -> ParseResult<EnumDecl> {
        let span = self.expect(TokenKind::Enum)?.span;
        let name = self.expect_identifier()?;
        self.expect(TokenKind::LBrace)?;
        let mut variants = Vec::new();
        while !self.check(&TokenKind::RBrace) && !self.is_at_end() {
            let var_span = self.current_span();
            let vname = self.expect_identifier()?;
            let mut fields = Vec::new();
            if self.check(&TokenKind::LParen) {
                self.advance();
                if !self.check(&TokenKind::RParen) {
                    fields.push(self.parse_type()?);
                    while self.check(&TokenKind::Comma) {
                        self.advance();
                        fields.push(self.parse_type()?);
                    }
                }
                self.expect(TokenKind::RParen)?;
            }
            variants.push(EnumVariant { name: vname, fields, span: var_span });
            if !self.check(&TokenKind::RBrace) {
                self.expect(TokenKind::Comma)?;
            }
        }
        self.expect(TokenKind::RBrace)?;
        Ok(EnumDecl { name, variants, doc_comment: Vec::new(), span })
    }

    fn parse_trait_decl(&mut self) -> ParseResult<TraitDecl> {
        let span = self.expect(TokenKind::Trait)?.span;
        let name = self.expect_identifier()?;
        self.expect(TokenKind::LBrace)?;
        let mut methods = Vec::new();
        let mut associated_types = Vec::new();
        while !self.check(&TokenKind::RBrace) && !self.is_at_end() {
            // `type Item;` — associated type declaration
            if self.check(&TokenKind::Type) {
                self.advance(); // consume 'type'
                let assoc_name = self.expect_identifier()?;
                self.eat_semicolon();
                associated_types.push(assoc_name);
            } else {
                methods.push(self.parse_fn_decl()?);
            }
        }
        self.expect(TokenKind::RBrace)?;
        Ok(TraitDecl { name, methods, span, associated_types })
    }

    fn parse_impl_block(&mut self) -> ParseResult<ImplBlock> {
        let span = self.expect(TokenKind::Impl)?.span;
        let first = self.expect_identifier()?;

        let (target, trait_name) = if self.check(&TokenKind::For) {
            self.advance();
            let target = self.expect_identifier()?;
            (target, Some(first))
        } else {
            (first, None)
        };

        self.expect(TokenKind::LBrace)?;
        let mut methods = Vec::new();
        let mut associated_type_defs = Vec::new();
        while !self.check(&TokenKind::RBrace) && !self.is_at_end() {
            // `type Item = int` — associated type definition
            if self.check(&TokenKind::Type) {
                self.advance(); // consume 'type'
                let assoc_name = self.expect_identifier()?;
                self.expect(TokenKind::Equal)?;
                let ty = self.parse_type()?;
                self.eat_semicolon();
                associated_type_defs.push((assoc_name, ty));
            } else {
                methods.push(self.parse_fn_decl()?);
            }
        }
        self.expect(TokenKind::RBrace)?;
        Ok(ImplBlock { target, trait_name, methods, span, associated_type_defs })
    }

    // ─── Types ──────────────────────────────────────────────────────────

    fn parse_type(&mut self) -> ParseResult<TypeAnnotation> {
        if self.check(&TokenKind::LBracket) {
            self.advance();
            let inner = self.parse_type()?;
            self.expect(TokenKind::RBracket)?;
            return Ok(TypeAnnotation::Array(Box::new(inner)));
        }

        // Handle `tensor[elem_type, dim1, dim2, ...]` type annotation
        if self.check(&TokenKind::Tensor) {
            self.advance();
            self.expect(TokenKind::LBracket)?;
            let elem_type = self.parse_type()?;
            let mut dims: Vec<Expr> = Vec::new();
            while self.check(&TokenKind::Comma) {
                self.advance();
                dims.push(self.parse_expr()?);
            }
            self.expect(TokenKind::RBracket)?;
            return Ok(TypeAnnotation::Tensor(Box::new(elem_type), dims));
        }

        let name = self.expect_identifier()?;

        if self.check(&TokenKind::LBracket) {
            self.advance();
            let mut args = vec![self.parse_type()?];
            while self.check(&TokenKind::Comma) {
                self.advance();
                args.push(self.parse_type()?);
            }
            self.expect(TokenKind::RBracket)?;
            return Ok(TypeAnnotation::Generic(name, args));
        }

        Ok(TypeAnnotation::Named(name))
    }

    // ─── Statements ─────────────────────────────────────────────────────

    fn parse_block(&mut self) -> ParseResult<Block> {
        let span = self.expect(TokenKind::LBrace)?.span;
        let mut stmts = Vec::new();
        while !self.check(&TokenKind::RBrace) && !self.is_at_end() {
            stmts.push(self.parse_stmt()?);
        }
        self.expect(TokenKind::RBrace)?;
        Ok(Block { stmts, span })
    }

    fn parse_stmt(&mut self) -> ParseResult<Stmt> {
        match self.peek_kind() {
            TokenKind::Let => self.parse_let_stmt(),
            TokenKind::Return => self.parse_return_stmt(),
            TokenKind::While => self.parse_while_stmt(),
            TokenKind::For => self.parse_for_stmt(),
            TokenKind::Fn => {
                // Named function inside a block → desugar to let binding
                let f = self.parse_fn_decl()?;
                let span = f.span.clone();
                let name = f.name.clone();
                let lambda_body = Expr::Block(f.body);
                let params = f.params;
                Ok(Stmt::Let {
                    name,
                    mutable: false,
                    ty: None,
                    value: Expr::Lambda { params, body: Box::new(lambda_body), span: span.clone() },
                    span,
                })
            }
            TokenKind::Break => {
                let span = self.advance().span;
                self.eat_semicolon();
                Ok(Stmt::Break(span))
            }
            TokenKind::Continue => {
                let span = self.advance().span;
                self.eat_semicolon();
                Ok(Stmt::Continue(span))
            }
            _ => {
                let expr = self.parse_expr()?;
                self.eat_semicolon();
                Ok(Stmt::Expr(expr))
            }
        }
    }

    fn parse_let_stmt(&mut self) -> ParseResult<Stmt> {
        let span = self.expect(TokenKind::Let)?.span;
        let mutable = if self.check(&TokenKind::Mut) {
            self.advance();
            true
        } else {
            false
        };
        // Check if this is a destructuring let: `let Point { x, y } = expr`
        // We detect: Identifier followed by `{`
        let is_struct_destructure = matches!(
            (&self.peek().kind, &self.peek_at(1).kind),
            (TokenKind::Identifier(_), TokenKind::LBrace)
        );
        if is_struct_destructure {
            let pattern = self.parse_pattern_atom()?;
            self.expect(TokenKind::Equal)?;
            let value = self.parse_expr()?;
            self.eat_semicolon();
            return Ok(Stmt::LetPattern { pattern, value: Box::new(value), mutable, span });
        }
        let name = self.expect_identifier()?;
        let ty = if self.check(&TokenKind::Colon) {
            self.advance();
            Some(self.parse_type()?)
        } else {
            None
        };
        self.expect(TokenKind::Equal)?;
        let value = self.parse_expr()?;
        self.eat_semicolon();
        Ok(Stmt::Let { name, mutable, ty, value, span })
    }

    fn parse_return_stmt(&mut self) -> ParseResult<Stmt> {
        let span = self.expect(TokenKind::Return)?.span;
        let value = if !self.check(&TokenKind::Semicolon) && !self.check(&TokenKind::RBrace) && !self.is_at_end() {
            Some(self.parse_expr()?)
        } else {
            None
        };
        self.eat_semicolon();
        Ok(Stmt::Return { value, span })
    }

    fn parse_while_stmt(&mut self) -> ParseResult<Stmt> {
        let span = self.expect(TokenKind::While)?.span;
        let condition = self.parse_expr()?;
        let body = self.parse_block()?;
        Ok(Stmt::While { condition, body, span })
    }

    fn parse_for_stmt(&mut self) -> ParseResult<Stmt> {
        let span = self.expect(TokenKind::For)?.span;
        let var = self.expect_identifier()?;
        self.expect(TokenKind::In)?;
        let iter = self.parse_expr()?;
        let body = self.parse_block()?;
        Ok(Stmt::For { var, iter, body, span })
    }

    // ─── Expressions (Pratt parser / precedence climbing) ───────────────

    fn parse_expr(&mut self) -> ParseResult<Expr> {
        self.parse_assignment()
    }

    fn parse_assignment(&mut self) -> ParseResult<Expr> {
        let expr = self.parse_pipeline()?;
        if self.check(&TokenKind::Equal) {
            let span = self.advance().span;
            let value = self.parse_assignment()?;
            return Ok(Expr::Assign {
                target: Box::new(expr),
                value: Box::new(value),
                span,
            });
        }
        Ok(expr)
    }

    fn parse_pipeline(&mut self) -> ParseResult<Expr> {
        let mut left = self.parse_or()?;
        while self.check(&TokenKind::Pipe) {
            let span = self.advance().span;
            let right = self.parse_or()?;
            left = Expr::Pipeline {
                left: Box::new(left),
                right: Box::new(right),
                span,
            };
        }
        Ok(left)
    }

    fn parse_or(&mut self) -> ParseResult<Expr> {
        let mut left = self.parse_and()?;
        while self.check(&TokenKind::Or) {
            let span = self.advance().span;
            let right = self.parse_and()?;
            left = Expr::Binary { op: BinOp::Or, left: Box::new(left), right: Box::new(right), span };
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> ParseResult<Expr> {
        let mut left = self.parse_equality()?;
        while self.check(&TokenKind::And) || self.check(&TokenKind::AmpAmp) {
            let span = self.advance().span;
            let right = self.parse_equality()?;
            left = Expr::Binary { op: BinOp::And, left: Box::new(left), right: Box::new(right), span };
        }
        Ok(left)
    }

    fn parse_equality(&mut self) -> ParseResult<Expr> {
        let mut left = self.parse_comparison()?;
        loop {
            let (op, span) = match self.peek_kind() {
                TokenKind::EqualEqual => (BinOp::Eq, self.advance().span),
                TokenKind::BangEqual => (BinOp::Neq, self.advance().span),
                _ => break,
            };
            let right = self.parse_comparison()?;
            left = Expr::Binary { op, left: Box::new(left), right: Box::new(right), span };
        }
        Ok(left)
    }

    fn parse_comparison(&mut self) -> ParseResult<Expr> {
        let mut left = self.parse_additive()?;
        loop {
            let (op, span) = match self.peek_kind() {
                TokenKind::Less => (BinOp::Lt, self.advance().span),
                TokenKind::LessEqual => (BinOp::Lte, self.advance().span),
                TokenKind::Greater => (BinOp::Gt, self.advance().span),
                TokenKind::GreaterEqual => (BinOp::Gte, self.advance().span),
                _ => break,
            };
            let right = self.parse_additive()?;
            left = Expr::Binary { op, left: Box::new(left), right: Box::new(right), span };
        }
        Ok(left)
    }

    fn parse_additive(&mut self) -> ParseResult<Expr> {
        let mut left = self.parse_multiplicative()?;
        loop {
            let (op, span) = match self.peek_kind() {
                TokenKind::Plus => (BinOp::Add, self.advance().span),
                TokenKind::Minus => (BinOp::Sub, self.advance().span),
                _ => break,
            };
            let right = self.parse_multiplicative()?;
            left = Expr::Binary { op, left: Box::new(left), right: Box::new(right), span };
        }
        Ok(left)
    }

    fn parse_multiplicative(&mut self) -> ParseResult<Expr> {
        let mut left = self.parse_unary()?;
        loop {
            let (op, span) = match self.peek_kind() {
                TokenKind::Star => (BinOp::Mul, self.advance().span),
                TokenKind::Slash => (BinOp::Div, self.advance().span),
                TokenKind::Percent => (BinOp::Mod, self.advance().span),
                _ => break,
            };
            let right = self.parse_unary()?;
            left = Expr::Binary { op, left: Box::new(left), right: Box::new(right), span };
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> ParseResult<Expr> {
        match self.peek_kind() {
            TokenKind::Minus => {
                let span = self.advance().span;
                let operand = self.parse_unary()?;
                Ok(Expr::Unary { op: UnaryOp::Neg, operand: Box::new(operand), span })
            }
            TokenKind::Bang | TokenKind::Not => {
                let span = self.advance().span;
                let operand = self.parse_unary()?;
                Ok(Expr::Unary { op: UnaryOp::Not, operand: Box::new(operand), span })
            }
            _ => self.parse_postfix(),
        }
    }

    fn parse_postfix(&mut self) -> ParseResult<Expr> {
        let mut expr = self.parse_primary()?;
        loop {
            match self.peek_kind() {
                TokenKind::LParen => {
                    // Only treat as function call if the '(' is on the same line
                    // as the end of the previous expression (prevents `val\n(expr)` being
                    // parsed as `val(expr)` when newlines act as implicit statement separators).
                    let prev_line = if self.pos > 0 { self.tokens[self.pos - 1].span.line } else { 0 };
                    let lparen_line = self.tokens[self.pos].span.line;
                    if lparen_line != prev_line {
                        break;
                    }
                    let span = self.advance().span;
                    let (args, named_args) = self.parse_call_args()?;
                    self.expect(TokenKind::RParen)?;
                    expr = Expr::Call { callee: Box::new(expr), args, named_args, span };
                }
                TokenKind::Question => {
                    let span = self.advance().span;
                    expr = Expr::Try { expr: Box::new(expr), span };
                }
                TokenKind::LBracket => {
                    let span = self.advance().span;
                    // Parse the first axis specifier (may be an integer index or a slice)
                    let first_arg = self.parse_index_arg()?;
                    // Determine if this is a simple integer index or a tensor slice expression
                    let is_slice = matches!(first_arg, IndexArg::Slice { .. });
                    let has_comma = self.check(&TokenKind::Comma);
                    if !is_slice && !has_comma {
                        // Simple integer index — keep as Expr::Index for full backward compat
                        self.expect(TokenKind::RBracket)?;
                        if let IndexArg::Index(idx_expr) = first_arg {
                            expr = Expr::Index { object: Box::new(expr), index: Box::new(idx_expr), span };
                        }
                    } else {
                        // Tensor slicing or multi-axis indexing
                        let mut axes = vec![first_arg];
                        while self.check(&TokenKind::Comma) {
                            self.advance();
                            if self.check(&TokenKind::RBracket) { break; }
                            axes.push(self.parse_index_arg()?);
                        }
                        self.expect(TokenKind::RBracket)?;
                        expr = Expr::TensorIndex { object: Box::new(expr), axes, span };
                    }
                }
                TokenKind::Dot => {
                    self.advance();
                    let field = self.expect_identifier()?;
                    if self.check(&TokenKind::LParen) {
                        let span = self.advance().span;
                        let (args, named_args) = self.parse_call_args()?;
                        self.expect(TokenKind::RParen)?;
                        expr = Expr::MethodCall {
                            object: Box::new(expr),
                            method: field,
                            args,
                            named_args,
                            span,
                        };
                    } else {
                        let span = self.current_span();
                        expr = Expr::FieldAccess { object: Box::new(expr), field, span };
                    }
                }
                _ => break,
            }
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> ParseResult<Expr> {
        let tok = self.peek();
        match tok.kind.clone() {
            TokenKind::Integer(n) => {
                let span = self.advance().span;
                Ok(Expr::IntLiteral(n, span))
            }
            TokenKind::Float(n) => {
                let span = self.advance().span;
                Ok(Expr::FloatLiteral(n, span))
            }
            TokenKind::String(s) => {
                let span = self.advance().span;
                Ok(Expr::StringLiteral(s, span))
            }
            TokenKind::InterpolatedString(raw_parts) => {
                let span = self.advance().span;
                // raw_parts: [literal, expr_src, literal, expr_src, ..., literal]
                // Odd-indexed parts are expression source text that needs to be parsed.
                let mut parts: Vec<InterpolationPart> = Vec::new();
                for (i, part) in raw_parts.iter().enumerate() {
                    if i % 2 == 0 {
                        parts.push(InterpolationPart::Literal(part.clone()));
                    } else {
                        // Parse the expression source
                        let sub_tokens = crate::lexer::Lexer::new(part).tokenize()
                            .map_err(|e| ParseError {
                                message: format!("in string interpolation `{{{}}}`​: {}", part, e),
                                span: span.clone(),
                            })?;
                        let mut sub_parser = Parser::new(sub_tokens);
                        let sub_expr = sub_parser.parse_expr()
                            .map_err(|e| ParseError {
                                message: format!("in string interpolation `{{{}}}`​: {}", part, e.message),
                                span: span.clone(),
                            })?;
                        parts.push(InterpolationPart::Expr(sub_expr));
                    }
                }
                Ok(Expr::StringInterpolation { parts, span })
            }
            TokenKind::True => {
                let span = self.advance().span;
                Ok(Expr::BoolLiteral(true, span))
            }
            TokenKind::False => {
                let span = self.advance().span;
                Ok(Expr::BoolLiteral(false, span))
            }
            TokenKind::Self_ => {
                let span = self.advance().span;
                Ok(Expr::Ident("self".to_string(), span))
            }
            TokenKind::Identifier(name) => {
                let span = self.advance().span;
                // Check for struct literal: Name { field: val, ... }
                if self.check(&TokenKind::LBrace) {
                    // Look-ahead to distinguish struct literal from block
                    if self.is_struct_literal() {
                        self.advance(); // consume '{'
                        let mut fields = Vec::new();
                        while !self.check(&TokenKind::RBrace) && !self.is_at_end() {
                            let fname = self.expect_identifier()?;
                            self.expect(TokenKind::Colon)?;
                            let val = self.parse_expr()?;
                            fields.push((fname, val));
                            if !self.check(&TokenKind::RBrace) {
                                self.expect(TokenKind::Comma)?;
                            }
                        }
                        self.expect(TokenKind::RBrace)?;
                        return Ok(Expr::StructLiteral { name, fields, span });
                    }
                }
                // Check for enum variant: EnumName::Variant or EnumName::Variant(args)
                if self.check(&TokenKind::ColonColon) {
                    self.advance(); // consume '::'
                    let variant = self.expect_identifier()?;
                    let mut args = Vec::new();
                    if self.check(&TokenKind::LParen) {
                        self.advance();
                        if !self.check(&TokenKind::RParen) {
                            args.push(self.parse_expr()?);
                            while self.check(&TokenKind::Comma) {
                                self.advance();
                                args.push(self.parse_expr()?);
                            }
                        }
                        self.expect(TokenKind::RParen)?;
                    }
                    return Ok(Expr::EnumVariant { enum_name: name, variant, args, span });
                }
                Ok(Expr::Ident(name, span))
            }
            TokenKind::LParen => {
                self.advance();
                let expr = self.parse_expr()?;
                self.expect(TokenKind::RParen)?;
                Ok(expr)
            }
            TokenKind::LBracket => {
                let span = self.advance().span;
                let mut elements = Vec::new();
                if !self.check(&TokenKind::RBracket) {
                    elements.push(self.parse_expr()?);
                    while self.check(&TokenKind::Comma) {
                        self.advance();
                        if self.check(&TokenKind::RBracket) { break; }
                        elements.push(self.parse_expr()?);
                    }
                }
                self.expect(TokenKind::RBracket)?;
                Ok(Expr::Array(elements, span))
            }
            TokenKind::Tensor => {
                // `tensor` is a keyword token but also a callable builtin — treat as identifier
                let span = self.advance().span;
                Ok(Expr::Ident("tensor".to_string(), span))
            }
            TokenKind::Grad => {
                let span = self.advance().span;
                // grad(f, x) — automatic differentiation; but if not followed by '('
                // (e.g. used as a variable name), treat as identifier
                if self.check(&TokenKind::LParen) {
                    self.advance(); // consume '('
                    let func = self.parse_expr()?;
                    self.expect(TokenKind::Comma)?;
                    let point = self.parse_expr()?;
                    self.expect(TokenKind::RParen)?;
                    Ok(Expr::Grad { func: Box::new(func), point: Box::new(point), span })
                } else {
                    Ok(Expr::Ident("grad".to_string(), span))
                }
            }
            TokenKind::If => self.parse_if_expr(),
            TokenKind::Match => self.parse_match_expr(),
            TokenKind::LBrace => {
                let block = self.parse_block()?;
                Ok(Expr::Block(block))
            }
            TokenKind::Fn => {
                // Lambda: fn(params) -> expr  OR  fn(params) { block }
                let span = self.advance().span;
                self.expect(TokenKind::LParen)?;
                let params = self.parse_params()?;
                self.expect(TokenKind::RParen)?;
                if self.check(&TokenKind::LBrace) {
                    let block = self.parse_block()?;
                    Ok(Expr::Lambda { params, body: Box::new(Expr::Block(block)), span })
                } else {
                    self.expect(TokenKind::Arrow)?;
                    let body = self.parse_expr()?;
                    Ok(Expr::Lambda { params, body: Box::new(body), span })
                }
            }
            _ => {
                let span = self.current_span();
                Err(ParseError {
                    message: format!("unexpected token: {:?}", tok.kind),
                    span,
                })
            }
        }
    }

    fn parse_if_expr(&mut self) -> ParseResult<Expr> {
        let span = self.expect(TokenKind::If)?.span;
        let condition = self.parse_expr()?;
        let then_block = self.parse_block()?;
        let else_block = if self.check(&TokenKind::Else) {
            self.advance();
            if self.check(&TokenKind::If) {
                // else if → wrap in a block with single if-expr statement
                let elif = self.parse_if_expr()?;
                let espan = self.current_span();
                Some(Block { stmts: vec![Stmt::Expr(elif)], span: espan })
            } else {
                Some(self.parse_block()?)
            }
        } else {
            None
        };
        Ok(Expr::If { condition: Box::new(condition), then_block, else_block, span })
    }

    fn parse_match_expr(&mut self) -> ParseResult<Expr> {
        let span = self.expect(TokenKind::Match)?.span;
        let expr = self.parse_expr()?;
        self.expect(TokenKind::LBrace)?;
        let mut arms = Vec::new();
        while !self.check(&TokenKind::RBrace) && !self.is_at_end() {
            let arm_span = self.current_span();
            let pattern = self.parse_pattern()?;
            // Optional guard: `if <expr>`
            let guard = if self.check(&TokenKind::If) {
                self.advance();
                Some(self.parse_expr()?)
            } else {
                None
            };
            self.expect(TokenKind::Arrow)?;
            let body = self.parse_expr()?;
            arms.push(MatchArm { pattern, guard, body, span: arm_span });
            if !self.check(&TokenKind::RBrace) {
                self.expect(TokenKind::Comma)?;
            }
        }
        self.expect(TokenKind::RBrace)?;
        Ok(Expr::Match { expr: Box::new(expr), arms, span })
    }

    fn parse_pattern(&mut self) -> ParseResult<Pattern> {
        let pat = self.parse_pattern_atom()?;
        // Check for or-pattern: `pat | pat | ...`
        if self.check(&TokenKind::Bar) {
            let span = pat.span_of();
            self.advance(); // consume `|`
            let right = self.parse_pattern()?; // parse rest recursively (right-assoc)
            Ok(Pattern::Or(Box::new(pat), Box::new(right), span))
        } else {
            Ok(pat)
        }
    }

    fn parse_pattern_atom(&mut self) -> ParseResult<Pattern> {
        let tok = self.peek();
        match &tok.kind {
            TokenKind::Identifier(name) if name == "_" => {
                let span = self.advance().span;
                Ok(Pattern::Wildcard(span))
            }
            TokenKind::Identifier(name) => {
                let name = name.clone();
                let span = self.advance().span;
                // Handle qualified enum patterns: Shape::Circle(r) or Shape::Variant
                let constructor_name = if self.check(&TokenKind::ColonColon) {
                    self.advance(); // consume ::
                    match &self.peek().kind {
                        TokenKind::Identifier(variant) => {
                            let variant = variant.clone();
                            self.advance();
                            variant
                        }
                        _ => {
                            return Err(ParseError {
                                message: "expected variant name after '::'".to_string(),
                                span: self.current_span(),
                            });
                        }
                    }
                } else {
                    name.clone()
                };
                if self.check(&TokenKind::LParen) {
                    self.advance();
                    let mut fields = Vec::new();
                    if !self.check(&TokenKind::RParen) {
                        fields.push(self.parse_pattern()?);
                        while self.check(&TokenKind::Comma) {
                            self.advance();
                            fields.push(self.parse_pattern()?);
                        }
                    }
                    self.expect(TokenKind::RParen)?;
                    Ok(Pattern::Constructor { name: constructor_name, fields, span })
                } else if self.check(&TokenKind::LBrace) && constructor_name == name {
                    // Struct pattern: `Point { x, y }` or `Point { x: px, y: py }`
                    self.advance(); // consume `{`
                    let mut fields = Vec::new();
                    while !self.check(&TokenKind::RBrace) && !self.is_at_end() {
                        let field_name = self.expect_identifier()?;
                        let sub_pattern = if self.check(&TokenKind::Colon) {
                            self.advance(); // consume `:`
                            self.parse_pattern_atom()?
                        } else {
                            // Shorthand: `x` means bind field x to variable x
                            Pattern::Ident(field_name.clone(), self.current_span())
                        };
                        fields.push((field_name, sub_pattern));
                        if !self.check(&TokenKind::RBrace) {
                            self.expect(TokenKind::Comma)?;
                        }
                    }
                    self.expect(TokenKind::RBrace)?;
                    Ok(Pattern::Struct { name, fields, span })
                } else if constructor_name != name {
                    // Qualified path with no fields: Shape::None etc.
                    Ok(Pattern::Constructor { name: constructor_name, fields: vec![], span })
                } else {
                    Ok(Pattern::Ident(name, span))
                }
            }
            TokenKind::Integer(_) | TokenKind::Float(_) | TokenKind::String(_)
            | TokenKind::True | TokenKind::False => {
                let expr = self.parse_primary()?;
                Ok(Pattern::Literal(expr))
            }
            _ => Err(ParseError {
                message: format!("expected pattern, found {:?}", tok.kind),
                span: self.current_span(),
            }),
        }
    }

    /// Parse function call arguments.
    /// Supports both positional `foo(a, b)` and named `foo(x=1, y=2)`.
    /// Returns `(positional_args, named_args)`.
    fn parse_call_args(&mut self) -> ParseResult<(Vec<Expr>, Vec<(String, Expr)>)> {
        let mut positional: Vec<Expr> = Vec::new();
        let mut named: Vec<(String, Expr)> = Vec::new();

        if self.check(&TokenKind::RParen) {
            return Ok((positional, named));
        }

        loop {
            // Check for `name=expr` (named argument) — peek ahead
            let is_named = matches!(self.peek_kind(), TokenKind::Identifier(_))
                && self.peek_next_is_equal();

            if is_named {
                let name = self.expect_identifier()?;
                self.expect(TokenKind::Equal)?;
                let val = self.parse_expr()?;
                named.push((name, val));
            } else {
                if !named.is_empty() {
                    return Err(ParseError {
                        message: "positional argument cannot follow named argument".to_string(),
                        span: self.current_span(),
                    });
                }
                positional.push(self.parse_expr()?);
            }

            if self.check(&TokenKind::Comma) {
                self.advance();
                if self.check(&TokenKind::RParen) { break; }
            } else {
                break;
            }
        }

        Ok((positional, named))
    }

    /// Legacy helper for simple positional-only argument lists.
    #[allow(dead_code)]
    fn parse_args(&mut self) -> ParseResult<Vec<Expr>> {
        let mut args = Vec::new();
        if !self.check(&TokenKind::RParen) {
            args.push(self.parse_expr()?);
            while self.check(&TokenKind::Comma) {
                self.advance();
                if self.check(&TokenKind::RParen) { break; }
                args.push(self.parse_expr()?);
            }
        }
        Ok(args)
    }

    /// Returns true if the next token after the current identifier is `=` (not `==`).
    fn peek_next_is_equal(&self) -> bool {
        // pos is at the identifier; pos+1 should be `=` and pos+2 should NOT be `=`
        if self.pos + 1 >= self.tokens.len() { return false; }
        let next = &self.tokens[self.pos + 1];
        if next.kind != TokenKind::Equal { return false; }
        // Make sure it's not `==`
        if self.pos + 2 < self.tokens.len() {
            if self.tokens[self.pos + 2].kind == TokenKind::Equal { return false; }
        }
        true
    }

    /// Parse one axis specifier inside `[...]`:
    ///   - `:`           → Slice { start: None, stop: None, step: None }
    ///   - `expr`        → Index(expr)   (unless followed by `:`)
    ///   - `expr:`       → Slice { start: Some(expr), stop: None, step: None }
    ///   - `expr:expr`   → Slice { start: Some(expr), stop: Some(expr), step: None }
    ///   - `expr:expr:expr` → full slice
    ///   - `:expr`       → Slice { start: None, stop: Some(expr), step: None }
    fn parse_index_arg(&mut self) -> ParseResult<IndexArg> {
        // `::step` — ColonColon is lexed as a single token
        if self.check(&TokenKind::ColonColon) {
            self.advance(); // consume '::'
            let step = if !self.check(&TokenKind::RBracket) && !self.check(&TokenKind::Comma) {
                Some(Box::new(self.parse_expr()?))
            } else {
                None
            };
            return Ok(IndexArg::Slice { start: None, stop: None, step });
        }

        // Leading colon → slice with no start
        if self.check(&TokenKind::Colon) {
            self.advance(); // consume ':'
            let stop = if !self.check(&TokenKind::RBracket)
                          && !self.check(&TokenKind::Comma)
                          && !self.check(&TokenKind::Colon) {
                Some(Box::new(self.parse_expr()?))
            } else {
                None
            };
            let step = if self.check(&TokenKind::Colon) {
                self.advance();
                if !self.check(&TokenKind::RBracket) && !self.check(&TokenKind::Comma) {
                    Some(Box::new(self.parse_expr()?))
                } else {
                    None
                }
            } else {
                None
            };
            return Ok(IndexArg::Slice { start: None, stop, step });
        }

        // Parse the first expression
        let first = self.parse_expr()?;

        // `expr::step` — ColonColon after first expr (start=expr, stop=None, step=expr)
        if self.check(&TokenKind::ColonColon) {
            self.advance(); // consume '::'
            let step = if !self.check(&TokenKind::RBracket) && !self.check(&TokenKind::Comma) {
                Some(Box::new(self.parse_expr()?))
            } else {
                None
            };
            return Ok(IndexArg::Slice { start: Some(Box::new(first)), stop: None, step });
        }

        // If followed by ':', it's a slice
        if self.check(&TokenKind::Colon) {
            self.advance(); // consume ':'
            let stop = if !self.check(&TokenKind::RBracket)
                          && !self.check(&TokenKind::Comma)
                          && !self.check(&TokenKind::Colon) {
                Some(Box::new(self.parse_expr()?))
            } else {
                None
            };
            let step = if self.check(&TokenKind::Colon) {
                self.advance();
                if !self.check(&TokenKind::RBracket) && !self.check(&TokenKind::Comma) {
                    Some(Box::new(self.parse_expr()?))
                } else {
                    None
                }
            } else {
                None
            };
            return Ok(IndexArg::Slice { start: Some(Box::new(first)), stop, step });
        }

        // No colon → plain integer index
        Ok(IndexArg::Index(first))
    }

    // ─── Helpers ────────────────────────────────────────────────────────

    fn is_struct_literal(&self) -> bool {
        // Look ahead: if we see `Ident :` after `{`, it's a struct literal
        if self.pos + 1 >= self.tokens.len() { return false; }
        let after_brace = self.pos + 1; // position after `{`
        if after_brace + 1 >= self.tokens.len() { return false; }
        matches!(self.tokens[after_brace].kind, TokenKind::Identifier(_))
            && matches!(self.tokens[after_brace + 1].kind, TokenKind::Colon)
    }

    fn peek(&self) -> &Token {
        &self.tokens[self.pos]
    }

    fn peek_at(&self, offset: usize) -> &Token {
        let idx = (self.pos + offset).min(self.tokens.len() - 1);
        &self.tokens[idx]
    }

    fn peek_kind(&self) -> &TokenKind {
        &self.tokens[self.pos].kind
    }

    fn check(&self, kind: &TokenKind) -> bool {
        std::mem::discriminant(&self.tokens[self.pos].kind) == std::mem::discriminant(kind)
    }

    fn advance(&mut self) -> Token {
        let tok = self.tokens[self.pos].clone();
        if self.pos < self.tokens.len() - 1 {
            self.pos += 1;
        }
        tok
    }

    fn expect(&mut self, kind: TokenKind) -> ParseResult<Token> {
        if self.check(&kind) {
            Ok(self.advance())
        } else {
            Err(ParseError {
                message: format!("expected {:?}, found {:?}", kind, self.peek().kind),
                span: self.current_span(),
            })
        }
    }

    fn expect_identifier(&mut self) -> ParseResult<String> {
        match self.peek().kind.clone() {
            TokenKind::Identifier(name) => {
                self.advance();
                Ok(name)
            }
            TokenKind::Self_ => {
                self.advance();
                Ok("self".to_string())
            }
            // Allow builtin keyword tokens as variable/field names in binding position
            TokenKind::Grad => {
                self.advance();
                Ok("grad".to_string())
            }
            TokenKind::Tensor => {
                self.advance();
                Ok("tensor".to_string())
            }
            other => Err(ParseError {
                message: format!("expected identifier, found {:?}", other),
                span: self.current_span(),
            }),
        }
    }

    fn is_at_end(&self) -> bool {
        matches!(self.tokens[self.pos].kind, TokenKind::Eof)
    }

    fn current_span(&self) -> Span {
        self.tokens[self.pos].span.clone()
    }

    fn eat_semicolon(&mut self) {
        if self.check(&TokenKind::Semicolon) {
            self.advance();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::Lexer;

    fn parse(input: &str) -> Program {
        let mut lexer = Lexer::new(input);
        let tokens = lexer.tokenize().unwrap();
        let mut parser = Parser::new(tokens);
        parser.parse_program().unwrap()
    }

    #[test]
    fn test_arithmetic_precedence() {
        let program = parse("1 + 2 * 3");
        assert_eq!(program.items.len(), 1);
        // Should parse as 1 + (2 * 3), not (1 + 2) * 3
        if let Item::Statement(Stmt::Expr(Expr::Binary { op: BinOp::Add, left, right, .. })) = &program.items[0] {
            assert!(matches!(left.as_ref(), Expr::IntLiteral(1, _)));
            if let Expr::Binary { op: BinOp::Mul, left: l2, right: r2, .. } = right.as_ref() {
                assert!(matches!(l2.as_ref(), Expr::IntLiteral(2, _)));
                assert!(matches!(r2.as_ref(), Expr::IntLiteral(3, _)));
            } else {
                panic!("expected multiplication on right");
            }
        } else {
            panic!("expected binary add expression");
        }
    }

    #[test]
    fn test_let_statement() {
        let program = parse("let x = 42");
        if let Item::Statement(Stmt::Let { name, mutable, value, .. }) = &program.items[0] {
            assert_eq!(name, "x");
            assert!(!mutable);
            assert!(matches!(value, Expr::IntLiteral(42, _)));
        } else {
            panic!("expected let statement");
        }
    }

    #[test]
    fn test_function() {
        let program = parse("fn add(a, b) { return a + b }");
        if let Item::Function(f) = &program.items[0] {
            assert_eq!(f.name, "add");
            assert_eq!(f.params.len(), 2);
            assert_eq!(f.params[0].name, "a");
            assert_eq!(f.params[1].name, "b");
        } else {
            panic!("expected function");
        }
    }

    #[test]
    fn test_struct() {
        let program = parse("struct Point { x: float, y: float }");
        if let Item::Struct(s) = &program.items[0] {
            assert_eq!(s.name, "Point");
            assert_eq!(s.fields.len(), 2);
        } else {
            panic!("expected struct");
        }
    }

    #[test]
    fn test_if_else() {
        let program = parse("if x > 0 { 1 } else { 2 }");
        if let Item::Statement(Stmt::Expr(Expr::If { else_block, .. })) = &program.items[0] {
            assert!(else_block.is_some());
        } else {
            panic!("expected if expression");
        }
    }

    #[test]
    fn test_pipeline() {
        let program = parse("data |> filter |> map");
        if let Item::Statement(Stmt::Expr(Expr::Pipeline { .. })) = &program.items[0] {
            // Success
        } else {
            panic!("expected pipeline expression");
        }
    }
}

// ─── v1.8.0 Parser Tests ─────────────────────────────────────────────────────

#[cfg(test)]
mod tests_v1_8_0 {
    use super::*;
    use crate::lexer::Lexer;

    fn parse(input: &str) -> Program {
        let mut lexer = Lexer::new(input);
        let tokens = lexer.tokenize().unwrap();
        let mut parser = Parser::new(tokens);
        parser.parse_program().unwrap()
    }

    // Test: generic function parses with type params
    #[test]
    fn test_generic_fn_parses() {
        let prog = parse("fn id<T>(x: T) -> T { x }");
        if let Item::Function(f) = &prog.items[0] {
            assert_eq!(f.name, "id");
            let gp = f.generic_params.as_ref().expect("expected generic params");
            assert_eq!(gp.params, vec!["T".to_string()]);
            assert!(f.where_clause.is_empty());
        } else {
            panic!("expected function");
        }
    }

    // Test: generic function with inline bound
    #[test]
    fn test_generic_fn_inline_bound_parses() {
        let prog = parse("fn print_it<T: Display>(x: T) { show(x) }");
        if let Item::Function(f) = &prog.items[0] {
            let gp = f.generic_params.as_ref().expect("expected generic params");
            assert_eq!(gp.params, vec!["T".to_string()]);
            assert_eq!(gp.bounds.len(), 1);
            assert_eq!(gp.bounds[0].type_param, "T");
            assert_eq!(gp.bounds[0].traits, vec!["Display".to_string()]);
        } else {
            panic!("expected function");
        }
    }

    // Test: generic function with where clause
    #[test]
    fn test_generic_fn_where_clause_parses() {
        let prog = parse("fn f<T>(x: T) where T: Eq + Clone { x }");
        if let Item::Function(f) = &prog.items[0] {
            assert!(!f.where_clause.is_empty());
            assert_eq!(f.where_clause[0].type_param, "T");
            assert!(f.where_clause[0].traits.contains(&"Eq".to_string()));
            assert!(f.where_clause[0].traits.contains(&"Clone".to_string()));
        } else {
            panic!("expected function");
        }
    }

    // Test: generic struct parses
    #[test]
    fn test_generic_struct_parses() {
        let prog = parse("struct Pair<T, U> { first: int, second: int }");
        if let Item::Struct(s) = &prog.items[0] {
            assert_eq!(s.name, "Pair");
            let gp = s.generic_params.as_ref().expect("generic params");
            assert_eq!(gp.params, vec!["T".to_string(), "U".to_string()]);
        } else {
            panic!("expected struct");
        }
    }

    // Test: @derive annotation on struct
    #[test]
    fn test_derive_annotation_parses() {
        let prog = parse("@derive(Display, Eq, Clone) struct Point { x: int, y: int }");
        if let Item::Struct(s) = &prog.items[0] {
            assert_eq!(s.derive_traits, vec!["Display", "Eq", "Clone"]);
        } else {
            panic!("expected struct");
        }
    }

    // Test: @derive with single trait
    #[test]
    fn test_derive_single_trait_parses() {
        let prog = parse("@derive(Debug) struct Foo { x: int }");
        if let Item::Struct(s) = &prog.items[0] {
            assert_eq!(s.derive_traits, vec!["Debug".to_string()]);
        } else {
            panic!("expected struct");
        }
    }

    // Test: trait with associated type
    #[test]
    fn test_trait_associated_type_parses() {
        let prog = parse("trait Container { type Item; fn get(self) -> int { return 0 } }");
        if let Item::Trait(t) = &prog.items[0] {
            assert_eq!(t.name, "Container");
            assert!(t.associated_types.contains(&"Item".to_string()));
            assert_eq!(t.methods.len(), 1);
            assert_eq!(t.methods[0].name, "get");
        } else {
            panic!("expected trait");
        }
    }

    // Test: impl with associated type def
    #[test]
    fn test_impl_associated_type_def_parses() {
        let prog = parse("impl MyTrait for Foo { type Item = int; fn get(self) -> int { return 0 } }");
        if let Item::Impl(imp) = &prog.items[0] {
            assert_eq!(imp.associated_type_defs.len(), 1);
            assert_eq!(imp.associated_type_defs[0].0, "Item");
            assert_eq!(imp.methods.len(), 1);
        } else {
            panic!("expected impl block");
        }
    }

    // Test: no generic params → generic_params is None
    #[test]
    fn test_no_generic_params() {
        let prog = parse("fn simple(x: int) -> int { x }");
        if let Item::Function(f) = &prog.items[0] {
            assert!(f.generic_params.is_none());
            assert!(f.where_clause.is_empty());
        } else {
            panic!("expected function");
        }
    }

    // Test: no derive → derive_traits is empty
    #[test]
    fn test_no_derive_empty() {
        let prog = parse("struct Plain { x: int }");
        if let Item::Struct(s) = &prog.items[0] {
            assert!(s.derive_traits.is_empty());
        } else {
            panic!("expected struct");
        }
    }

    // Test: multiple type params
    #[test]
    fn test_multiple_type_params_parses() {
        let prog = parse("fn zip<A, B>(a: A, b: B) -> int { 0 }");
        if let Item::Function(f) = &prog.items[0] {
            let gp = f.generic_params.as_ref().expect("generic params");
            assert_eq!(gp.params.len(), 2);
            assert_eq!(gp.params[0], "A");
            assert_eq!(gp.params[1], "B");
        } else {
            panic!("expected function");
        }
    }
}
