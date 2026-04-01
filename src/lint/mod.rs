// DSL-Lang lint pass
//
// Lint checks implemented:
//   unused-var  : declared variable never referenced
//   unused-mut  : `let mut` binding never assigned after declaration
//   dead-code   : unreachable statements after `return`
//   unused-fn   : top-level function never called (excludes `main`)

#![allow(dead_code)]

use crate::ast::*;
use crate::lexer::Span;
use std::collections::{HashMap, HashSet};

// ─── Public types ────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct LintWarning {
    pub code: &'static str,
    pub message: String,
    pub span: Span,
}

// ─── Entry point ─────────────────────────────────────────────────────────

pub fn lint(program: &Program) -> Vec<LintWarning> {
    let mut warnings = Vec::new();

    // Collect all identifiers referenced anywhere in the program
    let all_refs = collect_all_refs(program);

    // Pass: unused-fn (top-level)
    lint_unused_fn(program, &all_refs, &mut warnings);

    // Per-item passes
    for item in &program.items {
        match item {
            Item::Function(decl) => {
                lint_fn_body(decl, &mut warnings);
            }
            Item::Impl(block) => {
                for method in &block.methods {
                    lint_fn_body(method, &mut warnings);
                }
            }
            Item::Statement(stmt) => {
                // Top-level statement block — treat as a mini-block
                let stmts = vec![stmt.clone()];
                lint_block_stmts(&stmts, &all_refs, &mut warnings);
                lint_dead_code_stmts(&stmts, &mut warnings);
            }
            _ => {}
        }
    }

    warnings
}

// ─── Collect all identifier references across entire program ─────────────

fn collect_all_refs(program: &Program) -> HashSet<String> {
    let mut refs = HashSet::new();
    for item in &program.items {
        collect_refs_in_item(item, &mut refs);
    }
    refs
}

fn collect_refs_in_item(item: &Item, refs: &mut HashSet<String>) {
    match item {
        Item::Function(decl) => collect_refs_in_block(&decl.body, refs),
        Item::Impl(block) => {
            for method in &block.methods {
                collect_refs_in_block(&method.body, refs);
            }
        }
        Item::Statement(stmt) => collect_refs_in_stmt(stmt, refs),
        _ => {}
    }
}

fn collect_refs_in_block(block: &Block, refs: &mut HashSet<String>) {
    for stmt in &block.stmts {
        collect_refs_in_stmt(stmt, refs);
    }
}

fn collect_refs_in_stmt(stmt: &Stmt, refs: &mut HashSet<String>) {
    match stmt {
        Stmt::Let { value, .. } => collect_refs_in_expr(value, refs),
        Stmt::Expr(expr) => collect_refs_in_expr(expr, refs),
        Stmt::Return { value, .. } => {
            if let Some(v) = value {
                collect_refs_in_expr(v, refs);
            }
        }
        Stmt::While { condition, body, .. } => {
            collect_refs_in_expr(condition, refs);
            collect_refs_in_block(body, refs);
        }
        Stmt::For { iter, body, .. } => {
            collect_refs_in_expr(iter, refs);
            collect_refs_in_block(body, refs);
        }
        Stmt::Break(_) | Stmt::Continue(_) => {}
        Stmt::LetPattern { value, .. } => collect_refs_in_expr(value, refs),
    }
}

fn collect_refs_in_expr(expr: &Expr, refs: &mut HashSet<String>) {
    match expr {
        Expr::Ident(name, _) => { refs.insert(name.clone()); }
        Expr::Call { callee, args, named_args, .. } => {
            collect_refs_in_expr(callee, refs);
            for a in args { collect_refs_in_expr(a, refs); }
            for (_, e) in named_args { collect_refs_in_expr(e, refs); }
        }
        Expr::Binary { left, right, .. } => {
            collect_refs_in_expr(left, refs);
            collect_refs_in_expr(right, refs);
        }
        Expr::Unary { operand, .. } => collect_refs_in_expr(operand, refs),
        Expr::If { condition, then_block, else_block, .. } => {
            collect_refs_in_expr(condition, refs);
            collect_refs_in_block(then_block, refs);
            if let Some(eb) = else_block { collect_refs_in_block(eb, refs); }
        }
        Expr::Match { expr, arms, .. } => {
            collect_refs_in_expr(expr, refs);
            for arm in arms {
                collect_refs_in_pattern(&arm.pattern, refs);
                collect_refs_in_expr(&arm.body, refs);
            }
        }
        Expr::Lambda { body, .. } => collect_refs_in_expr(body, refs),
        Expr::FieldAccess { object, .. } => collect_refs_in_expr(object, refs),
        Expr::MethodCall { object, args, named_args, .. } => {
            collect_refs_in_expr(object, refs);
            for a in args { collect_refs_in_expr(a, refs); }
            for (_, e) in named_args { collect_refs_in_expr(e, refs); }
        }
        Expr::Index { object, index, .. } => {
            collect_refs_in_expr(object, refs);
            collect_refs_in_expr(index, refs);
        }
        Expr::Pipeline { left, right, .. } => {
            collect_refs_in_expr(left, refs);
            collect_refs_in_expr(right, refs);
        }
        Expr::Assign { target, value, .. } => {
            collect_refs_in_expr(target, refs);
            collect_refs_in_expr(value, refs);
        }
        Expr::StructLiteral { fields, .. } => {
            for (_, v) in fields { collect_refs_in_expr(v, refs); }
        }
        Expr::Array(elems, _) => {
            for e in elems { collect_refs_in_expr(e, refs); }
        }
        Expr::Block(block) => collect_refs_in_block(block, refs),
        Expr::EnumVariant { args, .. } => {
            for a in args { collect_refs_in_expr(a, refs); }
        }
        Expr::Grad { func, point, .. } => {
            collect_refs_in_expr(func, refs);
            collect_refs_in_expr(point, refs);
        }
        Expr::TensorIndex { object, axes, .. } => {
            collect_refs_in_expr(object, refs);
            for axis in axes {
                match axis {
                    IndexArg::Index(e) => collect_refs_in_expr(e, refs),
                    IndexArg::Slice { start, stop, step } => {
                        if let Some(e) = start { collect_refs_in_expr(e, refs); }
                        if let Some(e) = stop  { collect_refs_in_expr(e, refs); }
                        if let Some(e) = step  { collect_refs_in_expr(e, refs); }
                    }
                }
            }
        }
        Expr::StringInterpolation { parts, .. } => {
            for part in parts {
                if let crate::ast::InterpolationPart::Expr(e) = part {
                    collect_refs_in_expr(e, refs);
                }
            }
        }
        Expr::Try { expr, .. } => collect_refs_in_expr(expr, refs),
        Expr::IntLiteral(..) | Expr::FloatLiteral(..) |
        Expr::StringLiteral(..) | Expr::BoolLiteral(..) => {}
    }
}

fn collect_refs_in_pattern(pat: &Pattern, refs: &mut HashSet<String>) {
    match pat {
        Pattern::Constructor { fields, .. } => {
            for f in fields { collect_refs_in_pattern(f, refs); }
        }
        Pattern::Struct { fields, .. } => {
            for (_, sub) in fields { collect_refs_in_pattern(sub, refs); }
        }
        Pattern::Or(left, right, _) => {
            collect_refs_in_pattern(left, refs);
            collect_refs_in_pattern(right, refs);
        }
        _ => {}
    }
}

// ─── unused-fn pass ───────────────────────────────────────────────────────

fn lint_unused_fn(program: &Program, all_refs: &HashSet<String>, warnings: &mut Vec<LintWarning>) {
    for item in &program.items {
        if let Item::Function(decl) = item {
            if decl.name == "main" { continue; }
            if !all_refs.contains(&decl.name) {
                warnings.push(LintWarning {
                    code: "unused-fn",
                    message: format!("function `{}` is defined but never called", decl.name),
                    span: decl.span.clone(),
                });
            }
        }
    }
}

// ─── Per-function body passes ─────────────────────────────────────────────

fn lint_fn_body(decl: &FnDecl, warnings: &mut Vec<LintWarning>) {
    // Collect references within just this function body
    let mut local_refs = HashSet::new();
    collect_refs_in_block(&decl.body, &mut local_refs);

    lint_block_stmts(&decl.body.stmts, &local_refs, warnings);
    lint_dead_code_stmts(&decl.body.stmts, warnings);
}

// ─── unused-var + unused-mut within a statement slice ────────────────────

fn lint_block_stmts(stmts: &[Stmt], refs: &HashSet<String>, warnings: &mut Vec<LintWarning>) {
    // Collect all let-declarations in this slice
    // name → (span, mutable)
    let mut decls: HashMap<String, (Span, bool)> = HashMap::new();

    for stmt in stmts {
        if let Stmt::Let { name, mutable, span, .. } = stmt {
            if !name.starts_with('_') {
                decls.insert(name.clone(), (span.clone(), *mutable));
            }
        }
    }

    // Collect assignments (target ident) in this slice
    let mut assigned: HashSet<String> = HashSet::new();
    for stmt in stmts {
        collect_assignments_in_stmt(stmt, &mut assigned);
    }

    for (name, (span, mutable)) in &decls {
        // unused-var: variable never referenced at all
        if !refs.contains(name) {
            warnings.push(LintWarning {
                code: "unused-var",
                message: format!("variable `{}` is declared but never used", name),
                span: span.clone(),
            });
            continue; // no point checking mut if it's unused
        }

        // unused-mut: declared mut but never assigned after declaration
        if *mutable && !assigned.contains(name) {
            warnings.push(LintWarning {
                code: "unused-mut",
                message: format!("variable `{}` is declared `mut` but never mutated", name),
                span: span.clone(),
            });
        }
    }

    // Recurse into nested blocks
    for stmt in stmts {
        lint_nested_blocks(stmt, warnings);
    }
}

fn collect_assignments_in_stmt(stmt: &Stmt, assigned: &mut HashSet<String>) {
    match stmt {
        Stmt::Expr(Expr::Assign { target, value, .. }) => {
            if let Expr::Ident(name, _) = target.as_ref() {
                assigned.insert(name.clone());
            }
            collect_assignments_in_expr(value, assigned);
        }
        Stmt::Expr(expr) => collect_assignments_in_expr(expr, assigned),
        Stmt::While { condition, body, .. } => {
            collect_assignments_in_expr(condition, assigned);
            for s in &body.stmts { collect_assignments_in_stmt(s, assigned); }
        }
        Stmt::For { body, .. } => {
            for s in &body.stmts { collect_assignments_in_stmt(s, assigned); }
        }
        Stmt::Return { value, .. } => {
            if let Some(v) = value { collect_assignments_in_expr(v, assigned); }
        }
        Stmt::Let { value, .. } => collect_assignments_in_expr(value, assigned),
        _ => {}
    }
}

fn collect_assignments_in_expr(expr: &Expr, assigned: &mut HashSet<String>) {
    match expr {
        Expr::Assign { target, value, .. } => {
            if let Expr::Ident(name, _) = target.as_ref() {
                assigned.insert(name.clone());
            }
            collect_assignments_in_expr(value, assigned);
        }
        Expr::Block(b) => {
            for s in &b.stmts { collect_assignments_in_stmt(s, assigned); }
        }
        Expr::If { condition, then_block, else_block, .. } => {
            collect_assignments_in_expr(condition, assigned);
            for s in &then_block.stmts { collect_assignments_in_stmt(s, assigned); }
            if let Some(eb) = else_block {
                for s in &eb.stmts { collect_assignments_in_stmt(s, assigned); }
            }
        }
        Expr::Match { expr, arms, .. } => {
            collect_assignments_in_expr(expr, assigned);
            for arm in arms { collect_assignments_in_expr(&arm.body, assigned); }
        }
        Expr::Call { callee, args, named_args, .. } => {
            collect_assignments_in_expr(callee, assigned);
            for a in args { collect_assignments_in_expr(a, assigned); }
            for (_, e) in named_args { collect_assignments_in_expr(e, assigned); }
        }
        Expr::Binary { left, right, .. } => {
            collect_assignments_in_expr(left, assigned);
            collect_assignments_in_expr(right, assigned);
        }
        Expr::StringInterpolation { parts, .. } => {
            for part in parts {
                if let crate::ast::InterpolationPart::Expr(e) = part {
                    collect_assignments_in_expr(e, assigned);
                }
            }
        }
        Expr::Try { expr, .. } => collect_assignments_in_expr(expr, assigned),
        _ => {}
    }
}

fn lint_nested_blocks(stmt: &Stmt, warnings: &mut Vec<LintWarning>) {
    match stmt {
        Stmt::While { condition: _, body, .. } => {
            let mut refs = HashSet::new();
            collect_refs_in_block(body, &mut refs);
            lint_block_stmts(&body.stmts, &refs, warnings);
            lint_dead_code_stmts(&body.stmts, warnings);
        }
        Stmt::For { body, .. } => {
            let mut refs = HashSet::new();
            collect_refs_in_block(body, &mut refs);
            lint_block_stmts(&body.stmts, &refs, warnings);
            lint_dead_code_stmts(&body.stmts, warnings);
        }
        Stmt::Expr(Expr::If { then_block, else_block, .. }) => {
            let mut refs = HashSet::new();
            collect_refs_in_block(then_block, &mut refs);
            lint_block_stmts(&then_block.stmts, &refs, warnings);
            lint_dead_code_stmts(&then_block.stmts, warnings);
            if let Some(eb) = else_block {
                let mut refs2 = HashSet::new();
                collect_refs_in_block(eb, &mut refs2);
                lint_block_stmts(&eb.stmts, &refs2, warnings);
                lint_dead_code_stmts(&eb.stmts, warnings);
            }
        }
        _ => {}
    }
}

// ─── dead-code pass ───────────────────────────────────────────────────────

fn lint_dead_code_stmts(stmts: &[Stmt], warnings: &mut Vec<LintWarning>) {
    let mut after_return = false;
    for stmt in stmts {
        if after_return {
            let span = stmt_span(stmt);
            warnings.push(LintWarning {
                code: "dead-code",
                message: "unreachable code after return".to_string(),
                span,
            });
            // Warn only on first unreachable
            break;
        }
        if matches!(stmt, Stmt::Return { .. }) {
            after_return = true;
        }
    }
}

fn stmt_span(stmt: &Stmt) -> Span {
    match stmt {
        Stmt::Let { span, .. } => span.clone(),
        Stmt::Expr(e) => expr_span(e),
        Stmt::Return { span, .. } => span.clone(),
        Stmt::While { span, .. } => span.clone(),
        Stmt::For { span, .. } => span.clone(),
        Stmt::Break(s) => s.clone(),
        Stmt::Continue(s) => s.clone(),
        Stmt::LetPattern { span, .. } => span.clone(),
    }
}

fn expr_span(expr: &Expr) -> Span {
    match expr {
        Expr::IntLiteral(_, s) => s.clone(),
        Expr::FloatLiteral(_, s) => s.clone(),
        Expr::StringLiteral(_, s) => s.clone(),
        Expr::BoolLiteral(_, s) => s.clone(),
        Expr::Ident(_, s) => s.clone(),
        Expr::Array(_, s) => s.clone(),
        Expr::Binary { span, .. } => span.clone(),
        Expr::Unary { span, .. } => span.clone(),
        Expr::If { span, .. } => span.clone(),
        Expr::Match { span, .. } => span.clone(),
        Expr::Call { span, .. } => span.clone(),
        Expr::Lambda { span, .. } => span.clone(),
        Expr::FieldAccess { span, .. } => span.clone(),
        Expr::MethodCall { span, .. } => span.clone(),
        Expr::Index { span, .. } => span.clone(),
        Expr::Pipeline { span, .. } => span.clone(),
        Expr::Assign { span, .. } => span.clone(),
        Expr::StructLiteral { span, .. } => span.clone(),
        Expr::Block(b) => b.span.clone(),
        Expr::EnumVariant { span, .. } => span.clone(),
        Expr::Grad { span, .. } => span.clone(),
        Expr::TensorIndex { span, .. } => span.clone(),
        Expr::StringInterpolation { span, .. } => span.clone(),
        Expr::Try { span, .. } => span.clone(),
    }
}

// ─── Tests ───────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::Lexer;
    use crate::parser::Parser;

    fn do_lint(src: &str) -> Vec<LintWarning> {
        let tokens = Lexer::new(src).tokenize().expect("lex error");
        let program = Parser::new(tokens).parse_program().expect("parse error");
        lint(&program)
    }

    fn has_warning(warnings: &[LintWarning], code: &str) -> bool {
        warnings.iter().any(|w| w.code == code)
    }

    fn warning_with_msg(warnings: &[LintWarning], code: &str, msg_fragment: &str) -> bool {
        warnings.iter().any(|w| w.code == code && w.message.contains(msg_fragment))
    }

    #[test]
    fn test_unused_var_basic() {
        let src = "fn foo() {\n    let x = 5\n    show(1)\n}";
        let warnings = do_lint(src);
        assert!(warning_with_msg(&warnings, "unused-var", "`x`"), "warnings: {:?}", warnings);
    }

    #[test]
    fn test_used_var_no_warning() {
        let src = "fn foo() {\n    let x = 5\n    show(x)\n}";
        let warnings = do_lint(src);
        assert!(!has_warning(&warnings, "unused-var"), "warnings: {:?}", warnings);
    }

    #[test]
    fn test_underscore_prefix_no_warning() {
        let src = "fn foo() {\n    let _x = 5\n    show(1)\n}";
        let warnings = do_lint(src);
        assert!(!warning_with_msg(&warnings, "unused-var", "`_x`"), "warnings: {:?}", warnings);
    }

    #[test]
    fn test_unused_mut_basic() {
        let src = "fn foo() {\n    let mut x = 5\n    show(x)\n}";
        let warnings = do_lint(src);
        assert!(warning_with_msg(&warnings, "unused-mut", "`x`"), "warnings: {:?}", warnings);
    }

    #[test]
    fn test_used_mut_no_warning() {
        let src = "fn foo() {\n    let mut x = 5\n    x = 6\n    show(x)\n}";
        let warnings = do_lint(src);
        assert!(!warning_with_msg(&warnings, "unused-mut", "`x`"), "warnings: {:?}", warnings);
    }

    #[test]
    fn test_dead_code_after_return() {
        let src = "fn foo() {\n    return 1\n    show(2)\n}";
        let warnings = do_lint(src);
        assert!(has_warning(&warnings, "dead-code"), "warnings: {:?}", warnings);
    }

    #[test]
    fn test_no_dead_code_return_at_end() {
        let src = "fn foo() {\n    show(1)\n    return 1\n}";
        let warnings = do_lint(src);
        assert!(!has_warning(&warnings, "dead-code"), "warnings: {:?}", warnings);
    }

    #[test]
    fn test_unused_fn_basic() {
        let src = "fn helper() {\n    show(1)\n}\nfn main() {\n    show(2)\n}";
        let warnings = do_lint(src);
        assert!(warning_with_msg(&warnings, "unused-fn", "`helper`"), "warnings: {:?}", warnings);
    }

    #[test]
    fn test_main_not_unused_fn() {
        let src = "fn main() {\n    show(1)\n}";
        let warnings = do_lint(src);
        assert!(!warning_with_msg(&warnings, "unused-fn", "`main`"), "warnings: {:?}", warnings);
    }

    #[test]
    fn test_called_fn_no_warning() {
        let src = "fn helper() {\n    show(1)\n}\nfn main() {\n    helper()\n}";
        let warnings = do_lint(src);
        assert!(!warning_with_msg(&warnings, "unused-fn", "`helper`"), "warnings: {:?}", warnings);
    }
}
