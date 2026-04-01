// DSL-Lang AST pretty-printer / formatter
//
// Rules:
//   - 4-space indentation per level
//   - Blank line between top-level items
//   - Braces on same line: `fn foo() {`
//   - Spaces around binary operators
//   - No semicolons
//   - `and` / `or` / `not` for logical ops

#![allow(dead_code)]

use crate::ast::*;

// ─── Public entry point ──────────────────────────────────────────────────

/// Format an entire program, returning the pretty-printed source string.
pub fn format(program: &Program) -> String {
    let mut f = Formatter::new();
    f.fmt_program(program);
    f.output
}

// ─── Formatter state ─────────────────────────────────────────────────────

struct Formatter {
    output: String,
    indent: usize,
}

impl Formatter {
    fn new() -> Self {
        Formatter {
            output: String::new(),
            indent: 0,
        }
    }

    // ── Emit helpers ─────────────────────────────────────────────────────

    fn write(&mut self, s: &str) {
        self.output.push_str(s);
    }

    fn writeln(&mut self, s: &str) {
        self.output.push_str(s);
        self.output.push('\n');
    }

    fn indent_str(&self) -> String {
        "    ".repeat(self.indent)
    }

    fn write_indented(&mut self, s: &str) {
        let ind = self.indent_str();
        self.output.push_str(&ind);
        self.output.push_str(s);
    }

    fn writeln_indented(&mut self, s: &str) {
        self.write_indented(s);
        self.output.push('\n');
    }

    fn blank_line(&mut self) {
        self.output.push('\n');
    }

    // ── Program ──────────────────────────────────────────────────────────

    fn fmt_program(&mut self, program: &Program) {
        let mut first = true;
        for item in &program.items {
            if !first {
                self.blank_line();
            }
            first = false;
            self.fmt_item(item);
        }
    }

    // ── Items ─────────────────────────────────────────────────────────────

    fn fmt_item(&mut self, item: &Item) {
        match item {
            Item::Function(decl) => self.fmt_fn_decl(decl),
            Item::Struct(decl) => self.fmt_struct_decl(decl),
            Item::Enum(decl) => self.fmt_enum_decl(decl),
            Item::Trait(decl) => self.fmt_trait_decl(decl),
            Item::Impl(block) => self.fmt_impl_block(block),
            Item::Import { path, .. } => {
                self.writeln_indented(&format!("import \"{}\"", path));
            }
            Item::Statement(stmt) => self.fmt_stmt(stmt),
        }
    }

    // ── Function declaration ──────────────────────────────────────────────

    fn fmt_fn_decl(&mut self, decl: &FnDecl) {
        let ind = self.indent_str();
        // Emit annotations before the fn keyword
        for ann in &decl.annotations {
            let ann_str = match ann {
                crate::ast::Annotation::Gpu => "@gpu".to_string(),
                crate::ast::Annotation::Simd => "@simd".to_string(),
                crate::ast::Annotation::SimdWidth(w) => format!("@simd(width={})", w),
                crate::ast::Annotation::Derive(traits) => format!("@derive({})", traits.join(", ")),
                crate::ast::Annotation::Unknown(s) => format!("@{}", s),
            };
            self.writeln(&format!("{}{}", ind, ann_str));
        }
        let params = decl
            .params
            .iter()
            .map(|p| fmt_param(p))
            .collect::<Vec<_>>()
            .join(", ");
        let ret = match &decl.return_type {
            Some(ty) => format!(" -> {}", fmt_type(ty)),
            None => String::new(),
        };
        self.writeln(&format!("{}fn {}({}){} {{", ind, decl.name, params, ret));
        self.indent += 1;
        self.fmt_block_body(&decl.body);
        self.indent -= 1;
        self.writeln_indented("}");
    }

    // ── Struct declaration ────────────────────────────────────────────────

    fn fmt_struct_decl(&mut self, decl: &StructDecl) {
        let ind = self.indent_str();
        self.writeln(&format!("{}struct {} {{", ind, decl.name));
        self.indent += 1;
        for (i, field) in decl.fields.iter().enumerate() {
            let ftype = fmt_type(&field.ty);
            let trailing = if i + 1 < decl.fields.len() { "," } else { "" };
            self.writeln_indented(&format!("{}: {}{}", field.name, ftype, trailing));
        }
        self.indent -= 1;
        self.writeln_indented("}");
    }

    // ── Enum declaration ──────────────────────────────────────────────────

    fn fmt_enum_decl(&mut self, decl: &EnumDecl) {
        let ind = self.indent_str();
        self.writeln(&format!("{}enum {} {{", ind, decl.name));
        self.indent += 1;
        for (i, variant) in decl.variants.iter().enumerate() {
            let trailing = if i + 1 < decl.variants.len() { "," } else { "" };
            if variant.fields.is_empty() {
                self.writeln_indented(&format!("{}{}", variant.name, trailing));
            } else {
                let fields = variant
                    .fields
                    .iter()
                    .map(fmt_type)
                    .collect::<Vec<_>>()
                    .join(", ");
                self.writeln_indented(&format!("{}({}){}", variant.name, fields, trailing));
            }
        }
        self.indent -= 1;
        self.writeln_indented("}");
    }

    // ── Trait declaration ─────────────────────────────────────────────────

    fn fmt_trait_decl(&mut self, decl: &TraitDecl) {
        let ind = self.indent_str();
        self.writeln(&format!("{}trait {} {{", ind, decl.name));
        self.indent += 1;
        for method in &decl.methods {
            self.fmt_fn_decl(method);
        }
        self.indent -= 1;
        self.writeln_indented("}");
    }

    // ── Impl block ────────────────────────────────────────────────────────

    fn fmt_impl_block(&mut self, block: &ImplBlock) {
        let ind = self.indent_str();
        let header = match &block.trait_name {
            Some(tr) => format!("{}impl {} for {} {{", ind, tr, block.target),
            None => format!("{}impl {} {{", ind, block.target),
        };
        self.writeln(&header);
        self.indent += 1;
        for method in &block.methods {
            self.fmt_fn_decl(method);
        }
        self.indent -= 1;
        self.writeln_indented("}");
    }

    // ── Block body (statements inside braces) ─────────────────────────────

    fn fmt_block_body(&mut self, block: &Block) {
        for stmt in &block.stmts {
            self.fmt_stmt(stmt);
        }
    }

    // ── Statements ────────────────────────────────────────────────────────

    fn fmt_stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Let { name, mutable, ty, value, .. } => {
                let ind = self.indent_str();
                let mut_kw = if *mutable { "let mut " } else { "let " };
                let type_ann = match ty {
                    Some(t) => format!(": {}", fmt_type(t)),
                    None => String::new(),
                };
                let val_str = self.fmt_expr_string(value);
                self.writeln(&format!("{}{}{}{} = {}", ind, mut_kw, name, type_ann, val_str));
            }
            Stmt::Expr(expr) => {
                let ind = self.indent_str();
                let s = self.fmt_expr_string(expr);
                self.writeln(&format!("{}{}", ind, s));
            }
            Stmt::Return { value, .. } => {
                let ind = self.indent_str();
                match value {
                    Some(v) => {
                        let s = self.fmt_expr_string(v);
                        self.writeln(&format!("{}return {}", ind, s));
                    }
                    None => self.writeln(&format!("{}return", ind)),
                }
            }
            Stmt::While { condition, body, .. } => {
                let ind = self.indent_str();
                let cond_str = self.fmt_expr_string(condition);
                self.writeln(&format!("{}while {} {{", ind, cond_str));
                self.indent += 1;
                self.fmt_block_body(body);
                self.indent -= 1;
                self.writeln_indented("}");
            }
            Stmt::For { var, iter, body, .. } => {
                let ind = self.indent_str();
                let iter_str = self.fmt_expr_string(iter);
                self.writeln(&format!("{}for {} in {} {{", ind, var, iter_str));
                self.indent += 1;
                self.fmt_block_body(body);
                self.indent -= 1;
                self.writeln_indented("}");
            }
            Stmt::Break(_) => self.writeln_indented("break"),
            Stmt::Continue(_) => self.writeln_indented("continue"),
            Stmt::LetPattern { pattern, value, mutable, .. } => {
                let ind = self.indent_str();
                let mut_kw = if *mutable { "let mut " } else { "let " };
                let pat_str = fmt_pattern(pattern);
                let val_str = self.fmt_expr_string(value);
                self.writeln(&format!("{}{}{} = {}", ind, mut_kw, pat_str, val_str));
            }
        }
    }

    // ── Expressions → string (recursive) ─────────────────────────────────
    //
    // We produce a String rather than writing directly so callers can
    // embed expressions inside larger strings (e.g., `let x = ...`).

    fn fmt_expr_string(&mut self, expr: &Expr) -> String {
        match expr {
            Expr::IntLiteral(n, _) => n.to_string(),
            Expr::FloatLiteral(f, _) => {
                // Keep a decimal point so it reads as float
                let s = format!("{}", f);
                if s.contains('.') || s.contains('e') { s } else { format!("{}.0", s) }
            }
            Expr::StringLiteral(s, _) => format!("\"{}\"", s),
            Expr::BoolLiteral(b, _) => b.to_string(),
            Expr::Ident(name, _) => name.clone(),

            Expr::EnumVariant { enum_name, variant, args, .. } => {
                if args.is_empty() {
                    format!("{}::{}", enum_name, variant)
                } else {
                    let arg_strs: Vec<String> = args.iter().map(|a| self.fmt_expr_string(a)).collect();
                    format!("{}::{}({})", enum_name, variant, arg_strs.join(", "))
                }
            }

            Expr::Array(elems, _) => {
                let parts: Vec<String> = elems.iter().map(|e| self.fmt_expr_string(e)).collect();
                format!("[{}]", parts.join(", "))
            }

            Expr::Binary { op, left, right, .. } => {
                let l = self.fmt_expr_string(left);
                let r = self.fmt_expr_string(right);
                let op_str = fmt_binop(op);
                format!("{} {} {}", l, op_str, r)
            }

            Expr::Unary { op, operand, .. } => {
                let inner = self.fmt_expr_string(operand);
                match op {
                    UnaryOp::Neg => format!("-{}", inner),
                    UnaryOp::Not => format!("not {}", inner),
                }
            }

            Expr::If { condition, then_block, else_block, .. } => {
                let cond = self.fmt_expr_string(condition);
                // For inline if we produce a multi-line block string
                let mut s = format!("if {} {{\n", cond);
                let saved_indent = self.indent;
                self.indent += 1;
                for stmt in &then_block.stmts {
                    let ind = self.indent_str();
                    let stmt_s = self.fmt_stmt_string(stmt);
                    s.push_str(&format!("{}{}\n", ind, stmt_s));
                }
                self.indent = saved_indent;
                let close_ind = self.indent_str();
                s.push_str(&format!("{}}}", close_ind));
                if let Some(else_b) = else_block {
                    s.push_str(" else {\n");
                    self.indent += 1;
                    for stmt in &else_b.stmts {
                        let ind = self.indent_str();
                        let stmt_s = self.fmt_stmt_string(stmt);
                        s.push_str(&format!("{}{}\n", ind, stmt_s));
                    }
                    self.indent = saved_indent;
                    let close_ind2 = self.indent_str();
                    s.push_str(&format!("{}}}", close_ind2));
                }
                s
            }

            Expr::Match { expr, arms, .. } => {
                let e = self.fmt_expr_string(expr);
                let ind = self.indent_str();
                let mut s = format!("match {} {{\n", e);
                self.indent += 1;
                for (i, arm) in arms.iter().enumerate() {
                    let arm_ind = self.indent_str();
                    let pat = fmt_pattern(&arm.pattern);
                    let guard_str = if let Some(g) = &arm.guard {
                        format!(" if {}", self.fmt_expr_string(g))
                    } else {
                        String::new()
                    };
                    let body = self.fmt_expr_string(&arm.body);
                    // DSL-Lang match: `pattern [if guard] -> body`, arms comma-separated
                    let trailing = if i + 1 < arms.len() { "," } else { "" };
                    s.push_str(&format!("{}{}{} -> {}{}\n", arm_ind, pat, guard_str, body, trailing));
                }
                self.indent -= 1;
                s.push_str(&format!("{}}}", ind));
                s
            }

            Expr::Call { callee, args, named_args, .. } => {
                let callee_s = self.fmt_expr_string(callee);
                if !named_args.is_empty() {
                    let arg_strs: Vec<String> = named_args.iter()
                        .map(|(n, e)| format!("{}={}", n, self.fmt_expr_string(e)))
                        .collect();
                    format!("{}({})", callee_s, arg_strs.join(", "))
                } else {
                    let arg_strs: Vec<String> = args.iter().map(|a| self.fmt_expr_string(a)).collect();
                    format!("{}({})", callee_s, arg_strs.join(", "))
                }
            }

            Expr::Lambda { params, body, .. } => {
                // DSL-Lang lambda syntax: fn(p1, p2) -> expr  or  fn(p1) { block }
                let param_strs: Vec<String> = params.iter().map(|p| fmt_param(p)).collect();
                let body_s = self.fmt_expr_string(body);
                // If body is a Block expr, it already has braces
                match body.as_ref() {
                    Expr::Block(_) => format!("fn({}) {}", param_strs.join(", "), body_s),
                    _ => format!("fn({}) -> {}", param_strs.join(", "), body_s),
                }
            }

            Expr::FieldAccess { object, field, .. } => {
                let obj = self.fmt_expr_string(object);
                format!("{}.{}", obj, field)
            }

            Expr::MethodCall { object, method, args, named_args, .. } => {
                let obj = self.fmt_expr_string(object);
                if !named_args.is_empty() {
                    let arg_strs: Vec<String> = named_args.iter()
                        .map(|(n, e)| format!("{}={}", n, self.fmt_expr_string(e)))
                        .collect();
                    format!("{}.{}({})", obj, method, arg_strs.join(", "))
                } else {
                    let arg_strs: Vec<String> = args.iter().map(|a| self.fmt_expr_string(a)).collect();
                    format!("{}.{}({})", obj, method, arg_strs.join(", "))
                }
            }

            Expr::Index { object, index, .. } => {
                let obj = self.fmt_expr_string(object);
                let idx = self.fmt_expr_string(index);
                format!("{}[{}]", obj, idx)
            }

            Expr::Pipeline { left, right, .. } => {
                let l = self.fmt_expr_string(left);
                let r = self.fmt_expr_string(right);
                format!("{} |> {}", l, r)
            }

            Expr::Assign { target, value, .. } => {
                let t = self.fmt_expr_string(target);
                let v = self.fmt_expr_string(value);
                format!("{} = {}", t, v)
            }

            Expr::StructLiteral { name, fields, .. } => {
                let field_strs: Vec<String> = fields
                    .iter()
                    .map(|(k, v)| format!("{}: {}", k, self.fmt_expr_string(v)))
                    .collect();
                format!("{} {{ {} }}", name, field_strs.join(", "))
            }

            Expr::Block(block) => {
                let ind = self.indent_str();
                let mut s = String::from("{\n");
                self.indent += 1;
                for stmt in &block.stmts {
                    let stmt_ind = self.indent_str();
                    let stmt_s = self.fmt_stmt_string(stmt);
                    s.push_str(&format!("{}{}\n", stmt_ind, stmt_s));
                }
                self.indent -= 1;
                s.push_str(&format!("{}}}", ind));
                s
            }

            Expr::Grad { func, point, .. } => {
                let f = self.fmt_expr_string(func);
                let p = self.fmt_expr_string(point);
                format!("grad({}, {})", f, p)
            }

            Expr::StringInterpolation { parts, .. } => {
                let mut s = String::from("\"");
                for part in parts {
                    match part {
                        crate::ast::InterpolationPart::Literal(lit) => {
                            s.push_str(&lit.replace('\\', "\\\\").replace('"', "\\\""));
                        }
                        crate::ast::InterpolationPart::Expr(e) => {
                            s.push('{');
                            s.push_str(&self.fmt_expr_string(e));
                            s.push('}');
                        }
                    }
                }
                s.push('"');
                s
            }

            Expr::Try { expr, .. } => {
                format!("{}?", self.fmt_expr_string(expr))
            }

            Expr::TensorIndex { object, axes, .. } => {
                let obj_s = self.fmt_expr_string(object);
                let axes_s: Vec<String> = axes.iter().map(|ax| match ax {
                    IndexArg::Index(e) => self.fmt_expr_string(e),
                    IndexArg::Slice { start, stop, step } => {
                        let s = start.as_ref().map(|e| self.fmt_expr_string(e)).unwrap_or_default();
                        let e = stop.as_ref().map(|e| self.fmt_expr_string(e)).unwrap_or_default();
                        let st = step.as_ref().map(|e| format!(":{}", self.fmt_expr_string(e))).unwrap_or_default();
                        format!("{}:{}{}", s, e, st)
                    }
                }).collect();
                format!("{}[{}]", obj_s, axes_s.join(", "))
            }
        }
    }

    /// Format a statement as a string (used when embedding stmts in expr contexts).
    fn fmt_stmt_string(&mut self, stmt: &Stmt) -> String {
        match stmt {
            Stmt::Let { name, mutable, ty, value, .. } => {
                let mut_kw = if *mutable { "let mut " } else { "let " };
                let type_ann = match ty {
                    Some(t) => format!(": {}", fmt_type(t)),
                    None => String::new(),
                };
                let val_str = self.fmt_expr_string(value);
                format!("{}{}{} = {}", mut_kw, name, type_ann, val_str)
            }
            Stmt::Expr(expr) => self.fmt_expr_string(expr),
            Stmt::Return { value, .. } => match value {
                Some(v) => format!("return {}", self.fmt_expr_string(v)),
                None => "return".to_string(),
            },
            Stmt::While { condition, body, .. } => {
                let cond = self.fmt_expr_string(condition);
                let ind = self.indent_str();
                let mut s = format!("while {} {{\n", cond);
                self.indent += 1;
                for st in &body.stmts {
                    let si = self.indent_str();
                    s.push_str(&format!("{}{}\n", si, self.fmt_stmt_string(st)));
                }
                self.indent -= 1;
                s.push_str(&format!("{}}}", ind));
                s
            }
            Stmt::For { var, iter, body, .. } => {
                let iter_s = self.fmt_expr_string(iter);
                let ind = self.indent_str();
                let mut s = format!("for {} in {} {{\n", var, iter_s);
                self.indent += 1;
                for st in &body.stmts {
                    let si = self.indent_str();
                    s.push_str(&format!("{}{}\n", si, self.fmt_stmt_string(st)));
                }
                self.indent -= 1;
                s.push_str(&format!("{}}}", ind));
                s
            }
            Stmt::Break(_) => "break".to_string(),
            Stmt::Continue(_) => "continue".to_string(),
            Stmt::LetPattern { pattern, value, mutable, .. } => {
                let mut_kw = if *mutable { "let mut " } else { "let " };
                let pat_str = fmt_pattern(pattern);
                let val_str = self.fmt_expr_string(value);
                format!("{}{} = {}", mut_kw, pat_str, val_str)
            }
        }
    }
}

// ─── Pure formatting helpers (no mutable state needed) ───────────────────

fn fmt_param(p: &Param) -> String {
    match &p.ty {
        Some(ty) => format!("{}: {}", p.name, fmt_type(ty)),
        None => p.name.clone(),
    }
}

pub fn format_type(ty: &TypeAnnotation) -> String {
    fmt_type(ty)
}

fn fmt_type(ty: &TypeAnnotation) -> String {
    match ty {
        TypeAnnotation::Named(n) => n.clone(),
        TypeAnnotation::Array(inner) => format!("[{}]", fmt_type(inner)),
        TypeAnnotation::Tensor(inner, dims) => {
            let mut parts = vec![fmt_type(inner)];
            for dim in dims {
                // Dims are Exprs — use a simple formatter that doesn't need mutable state
                parts.push(fmt_expr_static(dim));
            }
            format!("tensor[{}]", parts.join(", "))
        }
        TypeAnnotation::Function(params, ret) => {
            let param_strs: Vec<String> = params.iter().map(fmt_type).collect();
            format!("({}) -> {}", param_strs.join(", "), fmt_type(ret))
        }
        TypeAnnotation::Generic(name, args) => {
            let arg_strs: Vec<String> = args.iter().map(fmt_type).collect();
            format!("{}[{}]", name, arg_strs.join(", "))
        }
    }
}

/// Static (non-mutating) expression formatter for simple cases (literals, idents).
fn fmt_expr_static(expr: &Expr) -> String {
    match expr {
        Expr::IntLiteral(n, _) => n.to_string(),
        Expr::FloatLiteral(f, _) => {
            let s = format!("{}", f);
            if s.contains('.') || s.contains('e') { s } else { format!("{}.0", s) }
        }
        Expr::StringLiteral(s, _) => format!("\"{}\"", s),
        Expr::BoolLiteral(b, _) => b.to_string(),
        Expr::Ident(n, _) => n.clone(),
        Expr::Binary { op, left, right, .. } => {
            format!("{} {} {}", fmt_expr_static(left), fmt_binop(op), fmt_expr_static(right))
        }
        _ => "<expr>".to_string(),
    }
}

fn fmt_binop(op: &BinOp) -> &'static str {
    match op {
        BinOp::Add => "+",
        BinOp::Sub => "-",
        BinOp::Mul => "*",
        BinOp::Div => "/",
        BinOp::Mod => "%",
        BinOp::Eq  => "==",
        BinOp::Neq => "!=",
        BinOp::Lt  => "<",
        BinOp::Lte => "<=",
        BinOp::Gt  => ">",
        BinOp::Gte => ">=",
        BinOp::And => "and",
        BinOp::Or  => "or",
    }
}

fn fmt_pattern(pat: &Pattern) -> String {
    match pat {
        Pattern::Wildcard(_) => "_".to_string(),
        Pattern::Literal(expr) => fmt_expr_static(expr),
        Pattern::Ident(name, _) => name.clone(),
        Pattern::Constructor { name, fields, .. } => {
            if fields.is_empty() {
                name.clone()
            } else {
                let field_strs: Vec<String> = fields.iter().map(fmt_pattern).collect();
                format!("{}({})", name, field_strs.join(", "))
            }
        }
        Pattern::Struct { name, fields, .. } => {
            if fields.is_empty() {
                format!("{} {{}}", name)
            } else {
                let field_strs: Vec<String> = fields.iter().map(|(fname, sub)| {
                    if let Pattern::Ident(iname, _) = sub {
                        if iname == fname {
                            return fname.clone(); // shorthand
                        }
                    }
                    format!("{}: {}", fname, fmt_pattern(sub))
                }).collect();
                format!("{} {{ {} }}", name, field_strs.join(", "))
            }
        }
        Pattern::Or(left, right, _) => {
            format!("{} | {}", fmt_pattern(left), fmt_pattern(right))
        }
    }
}

// ─── Tests ───────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::{Lexer, Span};
    use crate::parser::Parser;

    fn dummy_span() -> Span {
        Span { start: 0, end: 1, line: 1, col: 1 }
    }

    fn parse_and_format(src: &str) -> String {
        let tokens = Lexer::new(src).tokenize().expect("lex error");
        let program = Parser::new(tokens).parse_program().expect("parse error");
        format(&program)
    }

    #[test]
    fn test_fmt_int_literal() {
        let src = "42";
        let out = parse_and_format(src);
        assert!(out.contains("42"), "got: {}", out);
    }

    #[test]
    fn test_fmt_let_binding() {
        let src = "let x = 10";
        let out = parse_and_format(src);
        assert!(out.contains("let x = 10"), "got: {}", out);
    }

    #[test]
    fn test_fmt_let_mut() {
        let src = "let mut y = 5";
        let out = parse_and_format(src);
        assert!(out.contains("let mut y = 5"), "got: {}", out);
    }

    #[test]
    fn test_fmt_function() {
        let src = "fn add(a, b) {\n    a + b\n}";
        let out = parse_and_format(src);
        assert!(out.contains("fn add("), "got: {}", out);
        assert!(out.contains("a + b"), "got: {}", out);
    }

    #[test]
    fn test_fmt_binop_and_or() {
        let src = "let z = true and false";
        let out = parse_and_format(src);
        assert!(out.contains("and"), "got: {}", out);
    }

    #[test]
    fn test_fmt_if_else() {
        let src = "if x > 0 {\n    show(x)\n} else {\n    show(0)\n}";
        let out = parse_and_format(src);
        assert!(out.contains("if x > 0"), "got: {}", out);
        assert!(out.contains("else"), "got: {}", out);
    }

    #[test]
    fn test_fmt_while_loop() {
        let src = "while i < 10 {\n    i = i + 1\n}";
        let out = parse_and_format(src);
        assert!(out.contains("while i < 10"), "got: {}", out);
    }

    #[test]
    fn test_fmt_for_loop() {
        let src = "for x in arr {\n    show(x)\n}";
        let out = parse_and_format(src);
        assert!(out.contains("for x in arr"), "got: {}", out);
    }

    #[test]
    fn test_fmt_struct() {
        // Parser requires comma-separated fields
        let src = "struct Point {\n    x: int,\n    y: int\n}";
        let out = parse_and_format(src);
        assert!(out.contains("struct Point {"), "got: {}", out);
        assert!(out.contains("x: int"), "got: {}", out);
    }

    #[test]
    fn test_fmt_pipeline() {
        let src = "let r = xs |> len";
        let out = parse_and_format(src);
        assert!(out.contains("|>"), "got: {}", out);
    }

    #[test]
    fn test_fmt_lambda() {
        // DSL-Lang lambda syntax: fn(x) -> expr
        let src = "let f = fn(x) -> x + 1";
        let out = parse_and_format(src);
        assert!(out.contains("fn(x)"), "got: {}", out);
    }

    #[test]
    fn test_fmt_enum() {
        // Parser requires comma-separated variants
        let src = "enum Color {\n    Red,\n    Green,\n    Blue\n}";
        let out = parse_and_format(src);
        assert!(out.contains("enum Color {"), "got: {}", out);
        assert!(out.contains("Red"), "got: {}", out);
    }

    #[test]
    fn test_fmt_type_named() {
        let ty = TypeAnnotation::Named("int".to_string());
        assert_eq!(fmt_type(&ty), "int");
    }

    #[test]
    fn test_fmt_type_array() {
        let ty = TypeAnnotation::Array(Box::new(TypeAnnotation::Named("float".to_string())));
        assert_eq!(fmt_type(&ty), "[float]");
    }

    #[test]
    fn test_fmt_binop_symbols() {
        assert_eq!(fmt_binop(&BinOp::Add), "+");
        assert_eq!(fmt_binop(&BinOp::Eq), "==");
        assert_eq!(fmt_binop(&BinOp::And), "and");
        assert_eq!(fmt_binop(&BinOp::Or), "or");
        assert_eq!(fmt_binop(&BinOp::Lte), "<=");
    }

    #[test]
    fn test_fmt_pattern_wildcard() {
        let p = Pattern::Wildcard(dummy_span());
        assert_eq!(fmt_pattern(&p), "_");
    }

    #[test]
    fn test_fmt_pattern_ident() {
        let p = Pattern::Ident("x".to_string(), dummy_span());
        assert_eq!(fmt_pattern(&p), "x");
    }

    #[test]
    fn test_fmt_match() {
        // DSL-Lang match uses -> and comma-separated arms
        let src = "match x {\n    0 -> show(0),\n    _ -> show(x)\n}";
        let out = parse_and_format(src);
        assert!(out.contains("match x"), "got: {}", out);
        assert!(out.contains("->"), "got: {}", out);
    }
}
