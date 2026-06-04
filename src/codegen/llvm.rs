// LLVM code generation via inkwell
//
// Compiles DSL-Lang AST to LLVM IR, then to native machine code.
// Supports: integers, floats, booleans, arithmetic, comparisons,
// variables, if/else, while loops, functions, recursion, and show() builtin.

use crate::ast::*;
use inkwell::builder::Builder;
use inkwell::context::Context;
use inkwell::debug_info::{
    AsDIScope, DICompileUnit, DIFile, DIFlags, DIFlagsConstants, DISubprogram,
    DWARFEmissionKind, DWARFSourceLanguage, DebugInfoBuilder,
};
use inkwell::module::{FlagBehavior, Module};
use inkwell::passes::PassBuilderOptions;
use inkwell::targets::{
    CodeModel, FileType, InitializationConfig, RelocMode, Target, TargetMachine,
    TargetTriple,
};
use inkwell::types::{BasicMetadataTypeEnum, BasicTypeEnum};
use inkwell::attributes::AttributeLoc;
use inkwell::values::{
    BasicMetadataValueEnum, BasicValueEnum, FunctionValue, PointerValue,
};
use inkwell::{AddressSpace, IntPredicate, FloatPredicate, OptimizationLevel};
use std::collections::HashMap;
use std::path::Path;

// ─── Error Type ──────────────────────────────────────────────────────────

#[derive(Debug)]
pub struct LlvmError {
    pub message: String,
}

impl std::fmt::Display for LlvmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "LLVM codegen error: {}", self.message)
    }
}

impl std::error::Error for LlvmError {}

type CgResult<T> = Result<T, LlvmError>;

fn cg_err(msg: impl Into<String>) -> LlvmError {
    LlvmError { message: msg.into() }
}

/// Extract the source span from any Expr variant (for debug location emission).
fn expr_span(expr: &Expr) -> &crate::lexer::Span {
    match expr {
        Expr::IntLiteral(_, s) => s,
        Expr::FloatLiteral(_, s) => s,
        Expr::StringLiteral(_, s) => s,
        Expr::BoolLiteral(_, s) => s,
        Expr::Ident(_, s) => s,
        Expr::Array(_, s) => s,
        Expr::Binary { span, .. } => span,
        Expr::Unary { span, .. } => span,
        Expr::If { span, .. } => span,
        Expr::Match { span, .. } => span,
        Expr::Call { span, .. } => span,
        Expr::Lambda { span, .. } => span,
        Expr::Block(block) => &block.span,
        Expr::FieldAccess { span, .. } => span,
        Expr::MethodCall { span, .. } => span,
        Expr::StructLiteral { span, .. } => span,
        Expr::Index { span, .. } => span,
        Expr::Assign { span, .. } => span,
        Expr::Pipeline { span, .. } => span,
        Expr::EnumVariant { span, .. } => span,
        Expr::Grad { span, .. } => span,
        Expr::TensorIndex { span, .. } => span,
        Expr::StringInterpolation { span, .. } => span,
        Expr::Try { span, .. } => span,
    }
}

// ─── Value Tags ──────────────────────────────────────────────────────────
// We use a tagged representation: every DSL value is { tag: i8, data: i64 }
// tag 0 = int, 1 = float (bits), 2 = bool, 3 = unit

#[allow(dead_code)]
const TAG_INT: u8 = 0;
#[allow(dead_code)]
const TAG_FLOAT: u8 = 1;
#[allow(dead_code)]
const TAG_BOOL: u8 = 2;
#[allow(dead_code)]
const TAG_UNIT: u8 = 3;
#[allow(dead_code)]
const TAG_STR: u8 = 4;

// ─── Compiler ────────────────────────────────────────────────────────────

/// Collect free variables in an expression (identifiers not bound by local params/lets)
fn collect_free_vars(expr: &Expr, bound: &mut Vec<String>, free: &mut Vec<String>) {
    match expr {
        Expr::Ident(name, _) => {
            if !bound.contains(name) && !free.contains(name) {
                free.push(name.clone());
            }
        }
        Expr::IntLiteral(_, _) | Expr::FloatLiteral(_, _) | Expr::BoolLiteral(_, _) | Expr::StringLiteral(_, _) => {}
        Expr::Binary { left, right, .. } => {
            collect_free_vars(left, bound, free);
            collect_free_vars(right, bound, free);
        }
        Expr::Unary { operand, .. } => {
            collect_free_vars(operand, bound, free);
        }
        Expr::Call { callee, args, named_args, .. } => {
            collect_free_vars(callee, bound, free);
            for arg in args { collect_free_vars(arg, bound, free); }
            for (_, e) in named_args { collect_free_vars(e, bound, free); }
        }
        Expr::If { condition, then_block, else_block, .. } => {
            collect_free_vars(condition, bound, free);
            for stmt in &then_block.stmts {
                collect_free_vars_stmt(stmt, bound, free);
            }
            if let Some(eb) = else_block {
                for stmt in &eb.stmts {
                    collect_free_vars_stmt(stmt, bound, free);
                }
            }
        }
        Expr::Array(elems, _) => {
            for e in elems { collect_free_vars(e, bound, free); }
        }
        Expr::Index { object, index, .. } => {
            collect_free_vars(object, bound, free);
            collect_free_vars(index, bound, free);
        }
        Expr::Pipeline { left, right, .. } => {
            collect_free_vars(left, bound, free);
            collect_free_vars(right, bound, free);
        }
        Expr::Lambda { params, body, .. } => {
            let mut inner_bound = bound.clone();
            for p in params { inner_bound.push(p.name.clone()); }
            collect_free_vars(body, &mut inner_bound, free);
        }
        Expr::FieldAccess { object, .. } => {
            collect_free_vars(object, bound, free);
        }
        Expr::MethodCall { object, args, named_args, .. } => {
            collect_free_vars(object, bound, free);
            for arg in args { collect_free_vars(arg, bound, free); }
            for (_, e) in named_args { collect_free_vars(e, bound, free); }
        }
        Expr::StructLiteral { fields, .. } => {
            for (_, e) in fields { collect_free_vars(e, bound, free); }
        }
        Expr::Match { expr, arms, .. } => {
            collect_free_vars(expr, bound, free);
            for arm in arms { collect_free_vars(&arm.body, bound, free); }
        }
        Expr::EnumVariant { args, .. } => {
            for arg in args { collect_free_vars(arg, bound, free); }
        }
        Expr::Assign { target, value, .. } => {
            collect_free_vars(target, bound, free);
            collect_free_vars(value, bound, free);
        }
        Expr::Block(block) => {
            for stmt in &block.stmts {
                collect_free_vars_stmt(stmt, bound, free);
            }
        }
        Expr::Grad { func, point, .. } => {
            collect_free_vars(func, bound, free);
            collect_free_vars(point, bound, free);
        }
        Expr::TensorIndex { object, axes, .. } => {
            collect_free_vars(object, bound, free);
            for axis in axes {
                match axis {
                    crate::ast::IndexArg::Index(e) => collect_free_vars(e, bound, free),
                    crate::ast::IndexArg::Slice { start, stop, step } => {
                        if let Some(e) = start { collect_free_vars(e, bound, free); }
                        if let Some(e) = stop { collect_free_vars(e, bound, free); }
                        if let Some(e) = step { collect_free_vars(e, bound, free); }
                    }
                }
            }
        }
        Expr::StringInterpolation { parts, .. } => {
            use crate::ast::InterpolationPart;
            for part in parts {
                if let InterpolationPart::Expr(e) = part {
                    collect_free_vars(e, bound, free);
                }
            }
        }
        Expr::Try { expr, .. } => {
            collect_free_vars(expr, bound, free);
        }
    }
}

fn collect_free_vars_stmt(stmt: &Stmt, bound: &mut Vec<String>, free: &mut Vec<String>) {
    match stmt {
        Stmt::Expr(e) => collect_free_vars(e, bound, free),
        Stmt::Return { value, .. } => {
            if let Some(e) = value { collect_free_vars(e, bound, free); }
        }
        Stmt::Let { name, value, .. } => {
            collect_free_vars(value, bound, free);
            bound.push(name.clone());
        }
        Stmt::For { var, iter, body, .. } => {
            collect_free_vars(iter, bound, free);
            let mut inner = bound.clone();
            inner.push(var.clone());
            for s in &body.stmts { collect_free_vars_stmt(s, &mut inner, free); }
        }
        Stmt::While { condition, body, .. } => {
            collect_free_vars(condition, bound, free);
            for s in &body.stmts { collect_free_vars_stmt(s, bound, free); }
        }
        Stmt::Break(_) | Stmt::Continue(_) => {}
        Stmt::LetPattern { .. } => {}
    }
}

// ─── Float inference helpers ─────────────────────────────────────────────

/// Returns true if any float literal appears anywhere in a list of statements.
fn body_uses_float(stmts: &[Stmt]) -> bool {
    fn expr_has_float(e: &Expr) -> bool {
        match e {
            Expr::FloatLiteral(_, _) => true,
            Expr::IntLiteral(_, _) | Expr::BoolLiteral(_, _) | Expr::StringLiteral(_, _) => false,
            Expr::Ident(_, _) => false,
            Expr::Binary { left, right, .. } => expr_has_float(left) || expr_has_float(right),
            Expr::Unary { operand, .. } => expr_has_float(operand),
            Expr::Call { args, .. } => args.iter().any(|a| expr_has_float(a)),
            Expr::If { condition, then_block, else_block, .. } => {
                expr_has_float(condition)
                    || body_uses_float(&then_block.stmts)
                    || else_block.as_ref().map_or(false, |b| body_uses_float(&b.stmts))
            }
            Expr::Block(b) => body_uses_float(&b.stmts),
            Expr::Array(elems, _) => elems.iter().any(|e| expr_has_float(e)),
            Expr::Grad { .. } => true, // grad always produces floats
            Expr::StringInterpolation { .. } => false,
            Expr::Try { expr, .. } => expr_has_float(expr),
            _ => false,
        }
    }
    stmts.iter().any(|s| match s {
        Stmt::Expr(e) => expr_has_float(e),
        Stmt::Return { value, .. } => value.as_ref().map_or(false, |e| expr_has_float(e)),
        Stmt::Let { value, .. } => expr_has_float(value),
        Stmt::While { condition, body, .. } => {
            expr_has_float(condition) || body_uses_float(&body.stmts)
        }
        Stmt::For { iter, body, .. } => {
            expr_has_float(iter) || body_uses_float(&body.stmts)
        }
        Stmt::Break(_) | Stmt::Continue(_) => false,
        Stmt::LetPattern { .. } => false,
    })
}

/// Returns true if `param_name` is used as an array in the given statements.
/// `known_array_fns`: map of function_name -> list of param indices that are arrays
/// (used to propagate array-ness through call sites).
fn param_used_as_array(
    param_name: &str,
    stmts: &[Stmt],
    known_array_fns: &std::collections::HashMap<String, Vec<usize>>,
) -> bool {
    fn expr_uses_as_array(
        name: &str,
        e: &Expr,
        known: &std::collections::HashMap<String, Vec<usize>>,
    ) -> bool {
        match e {
            Expr::Index { object, .. } => {
                if let Expr::Ident(n, _) = object.as_ref() { if n == name { return true; } }
                expr_uses_as_array(name, object, known)
            }
            Expr::Call { callee, args, .. } => {
                if let Expr::Ident(fname, _) = callee.as_ref() {
                    // len(x) or push(x, ...) directly marks x as array
                    if (fname == "len" || fname == "push") && args.first()
                        .and_then(|a| if let Expr::Ident(n, _) = a { Some(n.as_str()) } else { None })
                        == Some(name)
                    {
                        return true;
                    }
                    // If calling a known function, check if `name` is passed at an array position
                    if let Some(array_positions) = known.get(fname.as_str()) {
                        for (i, arg) in args.iter().enumerate() {
                            if array_positions.contains(&i) {
                                if let Expr::Ident(n, _) = arg {
                                    if n == name { return true; }
                                }
                            }
                        }
                    }
                }
                args.iter().any(|a| expr_uses_as_array(name, a, known))
            }
            Expr::Binary { left, right, .. } =>
                expr_uses_as_array(name, left, known) || expr_uses_as_array(name, right, known),
            Expr::Unary { operand, .. } => expr_uses_as_array(name, operand, known),
            Expr::If { condition, then_block, else_block, .. } => {
                expr_uses_as_array(name, condition, known)
                    || stmts_use_as_array(name, &then_block.stmts, known)
                    || else_block.as_ref().map_or(false, |b| stmts_use_as_array(name, &b.stmts, known))
            }
            Expr::Block(b) => stmts_use_as_array(name, &b.stmts, known),
            _ => false,
        }
    }
    fn stmts_use_as_array(
        name: &str,
        stmts: &[Stmt],
        known: &std::collections::HashMap<String, Vec<usize>>,
    ) -> bool {
        stmts.iter().any(|s| match s {
            Stmt::Expr(e) => expr_uses_as_array(name, e, known),
            Stmt::Return { value, .. } => value.as_ref().map_or(false, |e| expr_uses_as_array(name, e, known)),
            Stmt::Let { value, .. } => expr_uses_as_array(name, value, known),
            Stmt::While { condition, body, .. } =>
                expr_uses_as_array(name, condition, known) || stmts_use_as_array(name, &body.stmts, known),
            Stmt::For { iter, body, .. } =>
                expr_uses_as_array(name, iter, known) || stmts_use_as_array(name, &body.stmts, known),
            Stmt::Break(_) | Stmt::Continue(_) => false,
            Stmt::LetPattern { .. } => false,
        })
    }
    stmts_use_as_array(param_name, stmts, known_array_fns)
}

/// Returns true if a function body's return value is an array
/// (i.e., the last statement returns a variable that was built via push() or is an array literal).
fn body_returns_array(stmts: &[Stmt]) -> bool {
    fn expr_is_array(e: &Expr) -> bool {
        match e {
            Expr::Array(_, _) => true,
            Expr::Ident(_, _) => false, // can't tell from name alone
            Expr::Block(b) => b.stmts.last().map_or(false, |s| stmt_is_array(s)),
            Expr::If { then_block, else_block, .. } => {
                then_block.stmts.last().map_or(false, |s| stmt_is_array(s))
                    || else_block.as_ref().and_then(|b| b.stmts.last()).map_or(false, |s| stmt_is_array(s))
            }
            _ => false,
        }
    }
    fn stmt_is_array(s: &Stmt) -> bool {
        match s {
            Stmt::Expr(e) => expr_is_array(e),
            Stmt::Return { value, .. } => value.as_ref().map_or(false, |e| expr_is_array(e)),
            _ => false,
        }
    }
    // Check if any let-binding is built via push() calls and the last stmt returns it,
    // OR if any explicit return is an array literal.
    // Simpler heuristic: if body contains push() calls, function likely returns an array.
    fn stmts_have_push(stmts: &[Stmt]) -> bool {
        stmts.iter().any(|s| match s {
            Stmt::Expr(Expr::Call { callee, .. }) => {
                matches!(callee.as_ref(), Expr::Ident(n, _) if n == "push")
            }
            Stmt::While { body, .. } => stmts_have_push(&body.stmts),
            Stmt::For { body, .. } => stmts_have_push(&body.stmts),
            _ => false,
        })
    }
    stmts_have_push(stmts)
        || stmts.last().map_or(false, |s| stmt_is_array(s))
}

/// Infer param and return ValType for a function by scanning its body.
/// `known_array_fns`: previously inferred array-param positions for called functions.
/// `known_float_array_params`: set of (fn_name, param_idx) that are FloatArrays —
///   if this function indexes into one of its own array params, it uses floats.
fn infer_fn_signature(
    f: &FnDecl,
    known_array_fns: &std::collections::HashMap<String, Vec<usize>>,
) -> (Vec<ValType>, ValType) {
    // First determine which params are arrays
    let array_params: Vec<bool> = f.params.iter().map(|p| {
        param_used_as_array(&p.name, &f.body.stmts, known_array_fns)
    }).collect();

    // Check if any float-array param is indexed (which produces a float)
    // OR if the function is called with known float-array positions
    let float_array_param_names: Vec<&str> = f.params.iter().enumerate()
        .filter_map(|(i, p)| {
            if !array_params[i] { return None; }
            // Check if this array is passed at a float-array position in any known call
            // We can detect this by checking if known_array_fns has float context
            // For now: if the param name is indexed and the function has float literals OR
            // is called from a float context, treat as float array.
            // Simpler: check if this function itself, when called, gets float array args.
            Some(p.name.as_str())
        })
        .collect();

    // is_float: body has float literals, OR it indexes an array param (which implies float elements)
    let is_float = body_uses_float(&f.body.stmts)
        || float_array_param_names.iter().any(|pname| {
            // Check if this param is indexed anywhere in the body
            param_is_indexed(pname, &f.body.stmts)
        });

    let returns_array = body_returns_array(&f.body.stmts);
    let param_types: Vec<ValType> = f.params.iter().enumerate().map(|(i, _)| {
        if array_params[i] {
            if is_float { ValType::FloatArray } else { ValType::IntArray }
        } else if is_float {
            ValType::Float
        } else {
            ValType::Int
        }
    }).collect();
    let ret_type = if returns_array {
        if is_float { ValType::FloatArray } else { ValType::IntArray }
    } else if is_float {
        ValType::Float
    } else {
        ValType::Int
    };
    (param_types, ret_type)
}

/// Returns true if `param_name` is used as an index target (arr[i]) anywhere in the stmts.
fn param_is_indexed(param_name: &str, stmts: &[Stmt]) -> bool {
    fn expr_indexed(name: &str, e: &Expr) -> bool {
        match e {
            Expr::Index { object, index, .. } => {
                if let Expr::Ident(n, _) = object.as_ref() { if n == name { return true; } }
                expr_indexed(name, object) || expr_indexed(name, index)
            }
            Expr::Binary { left, right, .. } => expr_indexed(name, left) || expr_indexed(name, right),
            Expr::Unary { operand, .. } => expr_indexed(name, operand),
            Expr::Call { args, .. } => args.iter().any(|a| expr_indexed(name, a)),
            Expr::If { condition, then_block, else_block, .. } => {
                expr_indexed(name, condition)
                    || then_block.stmts.iter().any(|s| stmt_indexed(name, s))
                    || else_block.as_ref().map_or(false, |b| b.stmts.iter().any(|s| stmt_indexed(name, s)))
            }
            Expr::Block(b) => b.stmts.iter().any(|s| stmt_indexed(name, s)),
            _ => false,
        }
    }
    fn stmt_indexed(name: &str, s: &Stmt) -> bool {
        match s {
            Stmt::Expr(e) => expr_indexed(name, e),
            Stmt::Return { value, .. } => value.as_ref().map_or(false, |e| expr_indexed(name, e)),
            Stmt::Let { value, .. } => expr_indexed(name, value),
            Stmt::While { condition, body, .. } =>
                expr_indexed(name, condition) || body.stmts.iter().any(|s| stmt_indexed(name, s)),
            Stmt::For { iter, body, .. } =>
                expr_indexed(name, iter) || body.stmts.iter().any(|s| stmt_indexed(name, s)),
            Stmt::Break(_) | Stmt::Continue(_) => false,
            Stmt::LetPattern { .. } => false,
        }
    }
    stmts.iter().any(|s| stmt_indexed(param_name, s))
}

pub struct Compiler<'ctx> {
    context: &'ctx Context,
    module: Module<'ctx>,
    builder: Builder<'ctx>,

    /// Variable storage: name => (pointer to alloca, type tag)
    variables: Vec<HashMap<String, (PointerValue<'ctx>, ValType)>>,

    /// Function declarations (for forward references / recursion)
    functions: HashMap<String, FunctionValue<'ctx>>,

    /// Current function being compiled
    current_fn: Option<FunctionValue<'ctx>>,

    /// Break/continue targets for loops
    loop_exit: Option<inkwell::basic_block::BasicBlock<'ctx>>,
    loop_header: Option<inkwell::basic_block::BasicBlock<'ctx>>,

    /// Counter for generating unique lambda names
    lambda_counter: usize,

    /// Struct layouts: name -> field_names_in_order
    struct_layouts: HashMap<String, Vec<String>>,

    /// Struct field types: name -> field_valtypes_in_order (parallel to struct_layouts)
    struct_field_types: HashMap<String, Vec<ValType>>,

    /// Method registry: "StructName::method" -> (struct_name, FnDecl)
    method_defs: HashMap<String, (String, FnDecl)>,

    /// Enum layouts: enum_name -> EnumLayout
    enum_layouts: HashMap<String, EnumLayout>,

    /// Counter for generating unique capture global names
    capture_counter: usize,

    /// Inferred function signatures: name -> (param_types, return_type)
    fn_signatures: HashMap<String, (Vec<ValType>, ValType)>,

    // ─── GPU kernel tracking ──────────────────────────────────────────────
    /// Names of functions annotated with @gpu — used to emit PTX alongside binary
    gpu_kernels: Vec<String>,

    // ─── DWARF debug info ─────────────────────────────────────────────────
    /// Whether to emit DWARF debug info
    debug_enabled: bool,
    /// DIBuilder (owned; None when debug_enabled is false)
    di_builder: Option<DebugInfoBuilder<'ctx>>,
    /// Compile unit (top-level DWARF node)
    di_compile_unit: Option<DICompileUnit<'ctx>>,
    /// Source file node
    di_file: Option<DIFile<'ctx>>,
    /// Stack of current debug scopes (compile_unit → function → block)
    di_scope_stack: Vec<DISubprogram<'ctx>>,
}

/// Tracks what DSL type an LLVM value represents
#[derive(Debug, Clone, PartialEq)]
pub enum ValType {
    Int,
    Float,
    Bool,
    Unit,
    Str,
    IntArray,
    FloatArray,
    Fn,
    Struct(String),
    Enum(String),
}

/// Metadata for an enum definition: variant name -> (tag, field_count)
#[derive(Debug, Clone)]
struct EnumLayout {
    variants: HashMap<String, (u32, usize)>,  // variant_name -> (tag, field_count)
    max_fields: usize,
}

/// An LLVM value paired with its DSL type
#[derive(Debug, Clone)]
pub struct TypedValue<'ctx> {
    pub val: BasicValueEnum<'ctx>,
    pub ty: ValType,
}

impl<'ctx> Compiler<'ctx> {
    pub fn new(context: &'ctx Context, module_name: &str) -> Self {
        let module = context.create_module(module_name);
        let builder = context.create_builder();
        Compiler {
            context,
            module,
            builder,
            variables: vec![HashMap::new()],
            functions: HashMap::new(),
            current_fn: None,
            loop_exit: None,
            loop_header: None,
            lambda_counter: 0,
            struct_layouts: HashMap::new(),
            struct_field_types: HashMap::new(),
            method_defs: HashMap::new(),
            enum_layouts: HashMap::new(),
            capture_counter: 0,
            fn_signatures: HashMap::new(),
            gpu_kernels: Vec::new(),
            debug_enabled: false,
            di_builder: None,
            di_compile_unit: None,
            di_file: None,
            di_scope_stack: Vec::new(),
        }
    }

    /// Enable DWARF debug info emission for the given source file.
    /// Call this before `compile_program()`.
    pub fn enable_debug_info(&mut self, source_filename: &str) {
        // Add the "Debug Info Version" module flag required by LLVM
        let dbg_ver = self.context.i32_type().const_int(3, false);
        self.module.add_basic_value_flag(
            "Debug Info Version",
            FlagBehavior::Warning,
            dbg_ver,
        );

        // Extract just the filename and directory parts
        let path = std::path::Path::new(source_filename);
        let filename = path.file_name()
            .and_then(|f| f.to_str())
            .unwrap_or(source_filename);
        let directory = path.parent()
            .and_then(|d| d.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(".");

        let (di_builder, compile_unit) = self.module.create_debug_info_builder(
            /* allow_unresolved */ true,
            DWARFSourceLanguage::C99,  // closest standard language to DSL-Lang
            filename,
            directory,
            /* producer */ "DSL-Lang Compiler v0.1",
            /* is_optimized */ false,
            /* compiler_flags */ "",
            /* runtime_ver */ 0,
            /* split_name */ "",
            DWARFEmissionKind::Full,
            /* dwo_id */ 0,
            /* split_debug_inlining */ false,
            /* debug_info_for_profiling */ false,
            /* sysroot */ "",
            /* sdk */ "",
        );

        let di_file = di_builder.create_file(filename, directory);

        self.di_file = Some(di_file);
        self.di_compile_unit = Some(compile_unit);
        self.di_builder = Some(di_builder);
        self.debug_enabled = true;
    }

    /// Finalize debug info — must be called after compile_program() and before verify().
    pub fn finalize_debug_info(&self) {
        if let Some(ref dib) = self.di_builder {
            dib.finalize();
        }
    }

    /// Emit a debug location for the current instruction position using the given span.
    /// No-op when debug info is disabled or no scope is active.
    fn set_debug_location(&self, span: &crate::lexer::Span) {
        if !self.debug_enabled {
            return;
        }
        let scope = match self.di_scope_stack.last() {
            Some(s) => *s,
            None => return,
        };
        if let Some(ref dib) = self.di_builder {
            let loc = dib.create_debug_location(
                self.context,
                span.line as u32,
                span.col as u32,
                scope.as_debug_info_scope(),
                None,
            );
            self.builder.set_current_debug_location(loc);
        }
    }

    // ─── Type helpers ────────────────────────────────────────────────────

    fn i64_type(&self) -> inkwell::types::IntType<'ctx> {
        self.context.i64_type()
    }

    fn f64_type(&self) -> inkwell::types::FloatType<'ctx> {
        self.context.f64_type()
    }

    fn bool_type(&self) -> inkwell::types::IntType<'ctx> {
        self.context.bool_type()
    }

    fn i8_type(&self) -> inkwell::types::IntType<'ctx> {
        self.context.i8_type()
    }

    fn i32_type(&self) -> inkwell::types::IntType<'ctx> {
        self.context.i32_type()
    }

    #[allow(dead_code)]
    fn void_type(&self) -> inkwell::types::VoidType<'ctx> {
        self.context.void_type()
    }

    fn i8_ptr_type(&self) -> inkwell::types::PointerType<'ctx> {
        self.context.ptr_type(AddressSpace::default())
    }

    fn valtype_to_llvm(&self, ty: &ValType) -> BasicTypeEnum<'ctx> {
        match ty {
            ValType::Int => self.i64_type().into(),
            ValType::Float => self.f64_type().into(),
            ValType::Bool => self.bool_type().into(),
            ValType::Unit => self.i64_type().into(),
            ValType::Str => self.i8_ptr_type().into(),
            ValType::IntArray => self.array_struct_type().into(),
            ValType::FloatArray => self.array_struct_type().into(),
            ValType::Fn => self.context.ptr_type(AddressSpace::default()).into(),
            ValType::Struct(name) => self.get_struct_llvm_type(name).into(),
            ValType::Enum(name) => self.get_enum_llvm_type(name).into(),
        }
    }

    fn get_struct_llvm_type(&self, name: &str) -> inkwell::types::StructType<'ctx> {
        let fields = self.struct_layouts.get(name).expect("undefined struct");
        let field_valtypes = self.struct_field_types.get(name);
        let field_types: Vec<BasicTypeEnum<'ctx>> = fields.iter().enumerate()
            .map(|(i, _)| {
                match field_valtypes.and_then(|v| v.get(i)) {
                    Some(ValType::Float) => self.f64_type().into(),
                    _ => self.i64_type().into(),
                }
            })
            .collect();
        self.context.struct_type(&field_types, false)
    }

    /// Enum LLVM type: { i64 tag, i64 field0, i64 field1, ... }
    fn get_enum_llvm_type(&self, name: &str) -> inkwell::types::StructType<'ctx> {
        let layout = self.enum_layouts.get(name).expect("undefined enum");
        // tag + max_fields slots, all i64
        let mut field_types: Vec<BasicTypeEnum<'ctx>> = Vec::new();
        for _ in 0..=layout.max_fields {
            field_types.push(self.i64_type().into());
        }
        self.context.struct_type(&field_types, false)
    }

    /// Array struct type: { i64 len, i64* data }
    fn array_struct_type(&self) -> inkwell::types::StructType<'ctx> {
        self.context.struct_type(
            &[self.i64_type().into(), self.context.ptr_type(AddressSpace::default()).into()],
            false,
        )
    }

    // ─── Scope management ────────────────────────────────────────────────

    fn push_scope(&mut self) {
        self.variables.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        self.variables.pop();
    }

    fn declare_variable(&mut self, name: &str, ptr: PointerValue<'ctx>, ty: ValType) {
        if let Some(scope) = self.variables.last_mut() {
            scope.insert(name.to_string(), (ptr, ty));
        }
    }

    fn lookup_variable(&self, name: &str) -> Option<(PointerValue<'ctx>, ValType)> {
        for scope in self.variables.iter().rev() {
            if let Some(v) = scope.get(name) {
                return Some((v.0, v.1.clone()));
            }
        }
        None
    }

    fn create_entry_alloca(&self, fn_val: FunctionValue<'ctx>, name: &str, ty: BasicTypeEnum<'ctx>) -> PointerValue<'ctx> {
        let entry = fn_val.get_first_basic_block().unwrap();
        let builder = self.context.create_builder();
        match entry.get_first_instruction() {
            Some(inst) => builder.position_before(&inst),
            None =>builder.position_at_end(entry),
        }
        builder.build_alloca(ty, name).unwrap()
    }

    // ─── Declare external functions (printf, etc.) ───────────────────────

    fn declare_externals(&mut self) {
        let i32_type = self.i32_type();
        let i64_type = self.i64_type();
        let i8_ptr = self.i8_ptr_type();
        let linkage = Some(inkwell::module::Linkage::External);

        // printf for show() builtin
        let printf_type = i32_type.fn_type(&[i8_ptr.into()], true);
        self.module.add_function("printf", printf_type, linkage);

        // strlen for len() on strings
        let strlen_type = i64_type.fn_type(&[i8_ptr.into()], false);
        self.module.add_function("strlen", strlen_type, linkage);

        // malloc for string concatenation
        let malloc_type = i8_ptr.fn_type(&[i64_type.into()], false);
        self.module.add_function("malloc", malloc_type, linkage);

        // snprintf for string building
        let snprintf_type = i32_type.fn_type(&[i8_ptr.into(), i64_type.into(), i8_ptr.into()], true);
        self.module.add_function("snprintf", snprintf_type, linkage);

        // strcmp for string equality
        let strcmp_type = i32_type.fn_type(&[i8_ptr.into(), i8_ptr.into()], false);
        self.module.add_function("strcmp", strcmp_type, linkage);

        // memcpy for array concatenation
        let ptr_type = self.context.ptr_type(AddressSpace::default());
        let memcpy_type = ptr_type.fn_type(&[ptr_type.into(), ptr_type.into(), i64_type.into()], false);
        self.module.add_function("memcpy", memcpy_type, linkage);

        // GC runtime functions
        let void_type = self.context.void_type();
        let gc_init_type = void_type.fn_type(&[], false);
        self.module.add_function("gc_init", gc_init_type, linkage);

        // gc_alloc has same signature as malloc: i8*(i64)
        let gc_alloc_type = i8_ptr.fn_type(&[i64_type.into()], false);
        self.module.add_function("gc_alloc", gc_alloc_type, linkage);

        let gc_shutdown_type = void_type.fn_type(&[], false);
        self.module.add_function("gc_shutdown", gc_shutdown_type, linkage);

        let gc_collect_type = void_type.fn_type(&[], false);
        self.module.add_function("gc_collect", gc_collect_type, linkage);

        // CUDA launch shim: dsl_cuda_launch_f64(ptx_path, kernel_name,
        //                                        host_in*, host_out*, n) -> i32
        // Defined in runtime/cuda_launch.c; dlopen's libcuda at runtime.
        let f64_ptr = self.context.ptr_type(AddressSpace::default());
        let cuda_launch_type = i32_type.fn_type(
            &[i8_ptr.into(), i8_ptr.into(), f64_ptr.into(), f64_ptr.into(), i32_type.into()],
            false,
        );
        self.module.add_function("dsl_cuda_launch_f64", cuda_launch_type, linkage);
    }

    fn get_printf(&self) -> FunctionValue<'ctx> {
        self.module.get_function("printf").expect("printf not declared")
    }

    // ─── Emit show() for different types ─────────────────────────────────

    fn emit_show(&mut self, val: TypedValue<'ctx>) -> CgResult<TypedValue<'ctx>> {
        let printf = self.get_printf();
        let ty = val.ty.clone();
        match ty {
            ValType::Int => {
                let fmt = self.builder.build_global_string_ptr("%lld\n", "fmt_int").unwrap();
                self.builder.build_call(
                    printf,
                    &[fmt.as_pointer_value().into(), val.val.into()],
                    "printf_call",
                ).unwrap();
            }
            ValType::Float =>{
                let fmt = self.builder.build_global_string_ptr("%g\n", "fmt_float").unwrap();
                self.builder.build_call(
                    printf,
                    &[fmt.as_pointer_value().into(), val.val.into()],
                    "printf_call",
                ).unwrap();
            }
            ValType::Bool =>{
                // Emit: printf(val ? "true\n" : "false\n")
                let true_str = self.builder.build_global_string_ptr("true\n", "str_true").unwrap();
                let false_str = self.builder.build_global_string_ptr("false\n", "str_false").unwrap();
                let bool_val = val.val.into_int_value();
                let selected = self.builder.build_select(
                    bool_val,
                    true_str.as_pointer_value(),
                    false_str.as_pointer_value(),
                    "bool_str",
                ).unwrap();
                let fmt = self.builder.build_global_string_ptr("%s", "fmt_str").unwrap();
                self.builder.build_call(
                    printf,
                    &[fmt.as_pointer_value().into(), selected.into()],
                    "printf_call",
                ).unwrap();
            }
            ValType::Str =>{
                let fmt = self.builder.build_global_string_ptr("%s\n", "fmt_str_val").unwrap();
                self.builder.build_call(
                    printf,
                    &[fmt.as_pointer_value().into(), val.val.into()],
                    "printf_call",
                ).unwrap();
            }
            ValType::IntArray | ValType::FloatArray =>{
                self.emit_show_array(val)?;
            }
            ValType::Fn => {
                let fmt = self.builder.build_global_string_ptr("<function>\n", "fmt_fn").unwrap();
                self.builder.build_call(
                    printf,
                    &[fmt.as_pointer_value().into()],
                    "printf_call",
                ).unwrap();
            }
            ValType::Struct(ref name) => {
                let s = format!("<struct {}>\n", name);
                let fmt = self.builder.build_global_string_ptr(&s, "fmt_struct").unwrap();
                self.builder.build_call(
                    printf,
                    &[fmt.as_pointer_value().into()],
                    "printf_call",
                ).unwrap();
            }
            ValType::Enum(ref name) => {
                // Extract tag and print variant name with field
                let tag = self.builder.build_extract_value(val.val.into_struct_value(), 0, "enum_tag")
                    .unwrap().into_int_value();
                // For simplicity, print "EnumName::variant(field)" format
                // We'd need runtime dispatch for full variant names; for now print tag + field0
                let layout = self.enum_layouts.get(name).cloned();
                if let Some(layout) = layout {
                    if layout.max_fields == 0 {
                        // All variants have no fields — just print tag as int
                        let fmt_str = format!("{}::variant(%lld)\n", name);
                        let fmt = self.builder.build_global_string_ptr(&fmt_str, "fmt_enum").unwrap();
                        self.builder.build_call(printf, &[fmt.as_pointer_value().into(), tag.into()], "printf_call").unwrap();
                    } else {
                        let field0 = self.builder.build_extract_value(val.val.into_struct_value(), 1, "enum_field0")
                            .unwrap().into_int_value();
                        let fmt_str = format!("{}(%lld)\n", name);
                        let fmt = self.builder.build_global_string_ptr(&fmt_str, "fmt_enum").unwrap();
                        self.builder.build_call(printf, &[fmt.as_pointer_value().into(), field0.into()], "printf_call").unwrap();
                    }
                } else {
                    let fmt = self.builder.build_global_string_ptr("<enum>\n", "fmt_enum").unwrap();
                    self.builder.build_call(printf, &[fmt.as_pointer_value().into()], "printf_call").unwrap();
                }
            }
            ValType::Unit => {
                let fmt = self.builder.build_global_string_ptr("()\n", "fmt_unit").unwrap();
                self.builder.build_call(
                    printf,
                    &[fmt.as_pointer_value().into()],
                    "printf_call",
                ).unwrap();
            }
        }
        Ok(TypedValue { val: self.i64_type().const_int(0, false).into(), ty: ValType::Unit })
    }

    // ─── Numeric promotion (int => float) ────────────────────────────────

    fn promote_to_float(&mut self, tv: TypedValue<'ctx>) -> TypedValue<'ctx> {
        match tv.ty {
            ValType::Float =>tv,
            ValType::Int =>{
                let f = self.builder.build_signed_int_to_float(
                    tv.val.into_int_value(),
                    self.f64_type(),
                    "int_to_float",
                ).unwrap();
                TypedValue { val: f.into(), ty: ValType::Float }
            }
            _ =>tv,
        }
    }

    // ─── Compile program ─────────────────────────────────────────────────

    pub fn compile_program(&mut self, program: &[Item]) -> CgResult<()> {
        self.declare_externals();

        // First pass: declare all top-level functions, struct layouts, and impl methods
        for item in program {
            match item {
                Item::Function(f) => { self.declare_function(f)?; }
                Item::Struct(s) => {
                    let field_names: Vec<String> = s.fields.iter().map(|f| f.name.clone()).collect();
                    let field_valtypes: Vec<ValType> = s.fields.iter().map(|f| {
                        match &f.ty {
                            TypeAnnotation::Named(t) if t == "float" => ValType::Float,
                            TypeAnnotation::Named(t) if t == "bool" => ValType::Bool,
                            TypeAnnotation::Named(t) if t == "string" || t == "String" => ValType::Str,
                            _ => ValType::Int,
                        }
                    }).collect();
                    self.struct_layouts.insert(s.name.clone(), field_names);
                    self.struct_field_types.insert(s.name.clone(), field_valtypes);
                }
                Item::Impl(impl_block) => {
                    for method in &impl_block.methods {
                        let key = format!("{}::{}", impl_block.target, method.name);
                        self.method_defs.insert(key.clone(), (impl_block.target.clone(), method.clone()));
                        // Declare method as LLVM function: first param is struct type (self), rest are i64
                        let llvm_name = format!("{}__{}", impl_block.target, method.name);
                        let struct_ty = self.get_struct_llvm_type(&impl_block.target);
                        let mut param_types: Vec<BasicMetadataTypeEnum<'ctx>> = Vec::new();
                        for (i, _) in method.params.iter().enumerate() {
                            if i == 0 && method.params[0].name == "self" {
                                param_types.push(struct_ty.into());
                            } else {
                                param_types.push(self.i64_type().into());
                            }
                        }
                        let fn_type = self.i64_type().fn_type(&param_types, false);
                        let fn_val = self.module.add_function(&llvm_name, fn_type, None);
                        self.functions.insert(llvm_name, fn_val);
                    }
                }
                Item::Enum(e) => {
                    let mut variants = HashMap::new();
                    let mut max_fields = 0usize;
                    for (tag, v) in e.variants.iter().enumerate() {
                        let field_count = v.fields.len();
                        variants.insert(v.name.clone(), (tag as u32, field_count));
                        if field_count > max_fields {
                            max_fields = field_count;
                        }
                    }
                    self.enum_layouts.insert(e.name.clone(), EnumLayout { variants, max_fields });
                }
                _ => {}
            }
        }

        // Register built-in enums (Option, Result) if not already declared
        if !self.enum_layouts.contains_key("Option") {
            let mut variants = HashMap::new();
            variants.insert("None".to_string(), (0, 0));
            variants.insert("Some".to_string(), (1, 1));
            self.enum_layouts.insert("Option".to_string(), EnumLayout { variants, max_fields: 1 });
        }
        if !self.enum_layouts.contains_key("Result") {
            let mut variants = HashMap::new();
            variants.insert("Ok".to_string(), (0, 1));
            variants.insert("Err".to_string(), (1, 1));
            self.enum_layouts.insert("Result".to_string(), EnumLayout { variants, max_fields: 1 });
        }

        // 1.5 pass: re-infer function signatures with cross-function array knowledge.
        // After all functions are declared, re-run infer_fn_signature with the full
        // known_array_fns map so that callers of array-taking functions get correct types.
        // We may need multiple iterations to propagate through call chains.
        for _iteration in 0..3 {
            let known_array_fns: std::collections::HashMap<String, Vec<usize>> = self.fn_signatures
                .iter()
                .map(|(name, (params, _))| {
                    let array_positions: Vec<usize> = params.iter().enumerate()
                        .filter(|(_, ty)| matches!(ty, ValType::IntArray | ValType::FloatArray))
                        .map(|(i, _)| i)
                        .collect();
                    (name.clone(), array_positions)
                })
                .collect();

            let mut changed = false;
            for item in program {
                if let Item::Function(f) = item {
                    let (new_params, new_ret) = infer_fn_signature(f, &known_array_fns);
                    let old_sig = self.fn_signatures.get(&f.name).cloned()
                        .unwrap_or((vec![], ValType::Int));
                    if old_sig.0 != new_params || old_sig.1 != new_ret {
                        // Signature changed — delete old declaration and re-declare
                        if let Some(old_fn) = self.module.get_function(&f.name) {
                            // Only safe to delete if no basic blocks (i.e., not yet compiled)
                            if old_fn.get_first_basic_block().is_none() {
                                unsafe { old_fn.delete(); }
                            }
                        }
                        self.fn_signatures.insert(f.name.clone(), (new_params.clone(), new_ret.clone()));
                        let arr_struct_ty = self.array_struct_type();
                        let llvm_param_types: Vec<BasicMetadataTypeEnum<'ctx>> = new_params.iter().map(|ty| {
                            match ty {
                                ValType::Float => self.f64_type().into(),
                                ValType::IntArray | ValType::FloatArray => arr_struct_ty.into(),
                                _ => self.i64_type().into(),
                            }
                        }).collect();
                        let fn_type = match &new_ret {
                            ValType::Float => self.f64_type().fn_type(&llvm_param_types, false),
                            ValType::FloatArray | ValType::IntArray => arr_struct_ty.fn_type(&llvm_param_types, false),
                            _ => self.i64_type().fn_type(&llvm_param_types, false),
                        };
                        let fn_val = self.module.add_function(&f.name, fn_type, None);
                        self.functions.insert(f.name.clone(), fn_val);
                        changed = true;
                    }
                }
            }
            if !changed { break; }
        }

        // Create main function
        let main_type = self.i32_type().fn_type(&[], false);
        let main_fn = self.module.add_function("main", main_type, None);
        let entry = self.context.append_basic_block(main_fn, "entry");
        self.builder.position_at_end(entry);
        self.current_fn = Some(main_fn);

        // Second pass: compile function bodies and impl methods
        for item in program {
            match item {
                Item::Function(f) => { self.compile_function(f)?; }
                Item::Impl(impl_block) => {
                    for method in &impl_block.methods {
                        self.compile_method(&impl_block.target, method)?;
                    }
                }
                _ => {}
            }
        }

        // Third pass: emit CUDA dispatch wrappers for all @gpu-annotated functions.
        // Each wrapper tries dsl_cuda_launch_f64 first; falls back to the CPU impl.
        // PTX path uses the module name (e.g. "dsl_program.ptx") — resolved next
        // to the binary at runtime.
        let gpu_kernel_names: Vec<String> = self.gpu_kernels.clone();
        let module_name = self.module.get_name().to_str()
            .unwrap_or("dsl_program")
            .to_string();
        let ptx_path_hint = format!("{}.ptx", module_name);
        for kname in &gpu_kernel_names {
            self.emit_cuda_dispatch_wrapper(kname, &ptx_path_hint)?;
        }

        // Position back in main
        // We need to re-enter main after compiling functions
        // Build a new main if the entry block got messed with
        let main_fn = self.module.get_function("main").unwrap();
        let main_entry = self.context.append_basic_block(main_fn, "main_body");
        // Patch: remove old entry and use main_body
        // Actually, let's restructure: compile functions first, then main body

        // Re-do: build main properly
        self.module.get_function("main").unwrap().get_first_basic_block().unwrap().remove_from_function().unwrap();
        let main_fn = self.module.get_function("main").unwrap();
        let entry = self.context.append_basic_block(main_fn, "entry");
        main_entry.remove_from_function().unwrap();
        self.builder.position_at_end(entry);
        self.current_fn = Some(main_fn);

        // Initialize GC at program start
        let gc_init_fn = self.module.get_function("gc_init").unwrap();
        self.builder.build_call(gc_init_fn, &[], "gc_init_call").unwrap();

        // Compile top-level statements
        for item in program {
            match item {
                Item::Statement(stmt) => {
                    self.compile_stmt(stmt)?;
                }
                Item::Function(_) => {} // already compiled
                _ =>{} // structs, enums, traits, impls — skip for now
            }
        }

        // Shut down GC before exit
        let gc_shutdown_fn = self.module.get_function("gc_shutdown").unwrap();
        self.builder.build_call(gc_shutdown_fn, &[], "gc_shutdown_call").unwrap();

        // Return 0 from main
        self.builder.build_return(Some(&self.i32_type().const_int(0, false))).unwrap();

        Ok(())
    }

    // ─── Declare function (forward declaration) ──────────────────────────

    fn declare_function(&mut self, f: &FnDecl) -> CgResult<FunctionValue<'ctx>> {
        // Build the known_array_fns map from already-inferred signatures
        let known_array_fns: std::collections::HashMap<String, Vec<usize>> = self.fn_signatures
            .iter()
            .map(|(name, (params, _))| {
                let array_positions: Vec<usize> = params.iter().enumerate()
                    .filter(|(_, ty)| matches!(ty, ValType::IntArray | ValType::FloatArray))
                    .map(|(i, _)| i)
                    .collect();
                (name.clone(), array_positions)
            })
            .collect();
        let (param_types, ret_type) = infer_fn_signature(f, &known_array_fns);
        self.fn_signatures.insert(f.name.clone(), (param_types.clone(), ret_type.clone()));

        let arr_struct_ty = self.array_struct_type();
        let llvm_param_types: Vec<BasicMetadataTypeEnum<'ctx>> = param_types.iter().map(|ty| {
            match ty {
                ValType::Float => self.f64_type().into(),
                ValType::IntArray | ValType::FloatArray => arr_struct_ty.into(),
                _ => self.i64_type().into(),
            }
        }).collect();

        let fn_type = match ret_type {
            ValType::Float => self.f64_type().fn_type(&llvm_param_types, false),
            ValType::FloatArray | ValType::IntArray => arr_struct_ty.fn_type(&llvm_param_types, false),
            _ => self.i64_type().fn_type(&llvm_param_types, false),
        };

        let fn_val = self.module.add_function(&f.name, fn_type, None);
        self.functions.insert(f.name.clone(), fn_val);

        // Attach SIMD/GPU annotations as LLVM function attributes
        for ann in &f.annotations {
            match ann {
                Annotation::Simd => {
                    // Hint the auto-vectorizer to vectorize loops in this function
                    let attr = self.context.create_string_attribute("vectorize-loops", "true");
                    fn_val.add_attribute(AttributeLoc::Function, attr);
                    // Also mark as a hot function so the optimizer pays more attention
                    let hot_id = inkwell::attributes::Attribute::get_named_enum_kind_id("hot");
                    if hot_id != 0 {
                        let hot_attr = self.context.create_enum_attribute(hot_id, 0);
                        fn_val.add_attribute(AttributeLoc::Function, hot_attr);
                    }
                }
                Annotation::SimdWidth(width) => {
                    let attr = self.context.create_string_attribute("vectorize-loops", "true");
                    fn_val.add_attribute(AttributeLoc::Function, attr);
                    // Store preferred vector width hint
                    let width_attr = self.context.create_string_attribute(
                        "prefer-vector-width", &width.to_string()
                    );
                    fn_val.add_attribute(AttributeLoc::Function, width_attr);
                }
                Annotation::Gpu => {
                    // Mark as a kernel in LLVM IR via string attribute.
                    // Full nvvm.annotations metadata and PTX calling-convention
                    // lowering happen in emit_ptx() when we target NVPTX-64.
                    let attr = self.context.create_string_attribute("dsl-gpu-kernel", "true");
                    fn_val.add_attribute(AttributeLoc::Function, attr);
                    // Track for PTX emission
                    if !self.gpu_kernels.contains(&f.name) {
                        self.gpu_kernels.push(f.name.clone());
                    }
                }
                Annotation::Unknown(_) => {}
                Annotation::Derive(_) => {}
            }
        }

        // Attach DWARF subprogram metadata if debug info is enabled
        if self.debug_enabled {
            if let (Some(ref dib), Some(cu), Some(di_file)) =
                (&self.di_builder, self.di_compile_unit, self.di_file)
            {
                let subroutine_ty = dib.create_subroutine_type(di_file, None, &[], DIFlags::PUBLIC);
                let subprogram = dib.create_function(
                    cu.as_debug_info_scope(),
                    &f.name,
                    None,           // linkage name (None = same as name)
                    di_file,
                    f.span.line as u32,
                    subroutine_ty,
                    false,          // is_local_to_unit
                    true,           // is_definition
                    f.span.line as u32,
                    DIFlags::PUBLIC,
                    false,          // is_optimized
                );
                fn_val.set_subprogram(subprogram);
            }
        }

        Ok(fn_val)
    }

    // ─── Compile function body ───────────────────────────────────────────

    fn compile_function(&mut self, f: &FnDecl) -> CgResult<()> {
        let fn_val = *self.functions.get(&f.name)
            .ok_or_else(|| cg_err(format!("function '{}' not declared", f.name)))?;

        let entry = self.context.append_basic_block(fn_val, "entry");
        self.builder.position_at_end(entry);

        let prev_fn = self.current_fn;
        self.current_fn = Some(fn_val);
        self.push_scope();

        // Push debug scope (subprogram) if debug info is enabled
        if self.debug_enabled {
            if let Some(subprogram) = fn_val.get_subprogram() {
                self.di_scope_stack.push(subprogram);
            }
        }

        // Bind parameters — use inferred types so float params get f64 allocas
        let sig = self.fn_signatures.get(&f.name).cloned()
            .unwrap_or_else(|| (f.params.iter().map(|_| ValType::Int).collect(), ValType::Int));
        let param_val_types = sig.0;

        for (i, param) in f.params.iter().enumerate() {
            let ptype = param_val_types.get(i).cloned().unwrap_or(ValType::Int);
            let llvm_ty: BasicTypeEnum<'ctx> = match &ptype {
                ValType::Float => self.f64_type().into(),
                ValType::IntArray | ValType::FloatArray => self.array_struct_type().into(),
                _ => self.i64_type().into(),
            };
            let alloca = self.create_entry_alloca(fn_val, &param.name, llvm_ty);
            self.builder.build_store(alloca, fn_val.get_nth_param(i as u32).unwrap()).unwrap();
            self.declare_variable(&param.name, alloca, ptype);
        }

        // Compile body
        let mut last = TypedValue {
            val: self.i64_type().const_int(0, false).into(),
            ty: ValType::Unit,
        };
        for stmt in &f.body.stmts {
            last = self.compile_stmt(stmt)?;
        }

        // If no terminator yet, return last value
        let current_block = self.builder.get_insert_block().unwrap();
        if current_block.get_terminator().is_none() {
            self.builder.build_return(Some(&last.val)).unwrap();
        }

        // Pop debug scope
        if self.debug_enabled && fn_val.get_subprogram().is_some() {
            self.di_scope_stack.pop();
        }

        self.pop_scope();
        self.current_fn = prev_fn;
        if let Some(prev) = prev_fn {
            if let Some(block) = prev.get_last_basic_block() {
                self.builder.position_at_end(block);
            }
        }

        Ok(())
    }

    // ─── Compile method (impl block) ──────────────────────────────────────

    fn compile_method(&mut self, struct_name: &str, method: &FnDecl) -> CgResult<()> {
        let llvm_name = format!("{}__{}", struct_name, method.name);
        let fn_val = *self.functions.get(&llvm_name)
            .ok_or_else(|| cg_err(format!("method '{}' not declared", llvm_name)))?;

        let entry = self.context.append_basic_block(fn_val, "entry");
        self.builder.position_at_end(entry);

        let prev_fn = self.current_fn;
        self.current_fn = Some(fn_val);
        self.push_scope();

        let sname = struct_name.to_string();

        if !method.params.is_empty() && method.params[0].name == "self" {
            // First LLVM param is the struct value — store it as 'self' variable
            let struct_ty = self.get_struct_llvm_type(&sname);
            let alloca = self.create_entry_alloca(fn_val, "self", struct_ty.into());
            self.builder.build_store(alloca, fn_val.get_nth_param(0).unwrap()).unwrap();
            self.declare_variable("self", alloca, ValType::Struct(sname.clone()));

            // Remaining params are regular i64 args (param index starts at 1)
            for (i, param) in method.params[1..].iter().enumerate() {
                let alloca = self.create_entry_alloca(fn_val, &param.name, self.i64_type().into());
                self.builder.build_store(alloca, fn_val.get_nth_param((i + 1) as u32).unwrap()).unwrap();
                self.declare_variable(&param.name, alloca, ValType::Int);
            }
        } else {
            for (i, param) in method.params.iter().enumerate() {
                let alloca = self.create_entry_alloca(fn_val, &param.name, self.i64_type().into());
                self.builder.build_store(alloca, fn_val.get_nth_param(i as u32).unwrap()).unwrap();
                self.declare_variable(&param.name, alloca, ValType::Int);
            }
        }

        // Compile body
        let mut last = TypedValue {
            val: self.i64_type().const_int(0, false).into(),
            ty: ValType::Unit,
        };
        for stmt in &method.body.stmts {
            last = self.compile_stmt(stmt)?;
        }

        let current_block = self.builder.get_insert_block().unwrap();
        if current_block.get_terminator().is_none() {
            self.builder.build_return(Some(&last.val)).unwrap();
        }

        self.pop_scope();
        self.current_fn = prev_fn;
        if let Some(prev) = prev_fn {
            if let Some(block) = prev.get_last_basic_block() {
                self.builder.position_at_end(block);
            }
        }

        Ok(())
    }

    // ─── Compile lambda ──────────────────────────────────────────────────

    fn compile_lambda(&mut self, params: &[Param], body: &Expr) -> CgResult<TypedValue<'ctx>> {
        // Generate unique name for this lambda
        let lambda_name = format!("__lambda_{}", self.lambda_counter);
        self.lambda_counter += 1;

        // Find free variables (captured from enclosing scope)
        let param_names: Vec<String> = params.iter().map(|p| p.name.clone()).collect();
        let mut bound = param_names.clone();
        // Also consider all known functions as bound (they're global)
        for name in self.functions.keys() {
            bound.push(name.clone());
        }
        let mut free_vars: Vec<String> = Vec::new();
        collect_free_vars(body, &mut bound, &mut free_vars);

        // For each captured variable, store its current value to a unique global
        let mut capture_globals: Vec<(String, String, ValType)> = Vec::new(); // (var_name, global_name, type)
        for var_name in &free_vars {
            if let Some((ptr, ty)) = self.lookup_variable(var_name) {
                let global_name = format!("__capture_{}_{}", self.capture_counter, var_name);
                self.capture_counter += 1;
                let llvm_ty = self.valtype_to_llvm(&ty);
                let global = self.module.add_global(llvm_ty, None, &global_name);
                global.set_initializer(&llvm_ty.const_zero());
                // Store current value of the variable into the global
                let val = self.builder.build_load(llvm_ty, ptr, var_name).unwrap();
                self.builder.build_store(global.as_pointer_value(), val).unwrap();
                capture_globals.push((var_name.clone(), global_name, ty));
            }
        }

        // Create the LLVM function (all params are i64, returns i64)
        let param_types: Vec<BasicMetadataTypeEnum<'ctx>> =
            params.iter().map(|_| self.i64_type().into()).collect();
        let fn_type = self.i64_type().fn_type(&param_types, false);
        let fn_val = self.module.add_function(&lambda_name, fn_type, None);

        // Save current compilation state
        let prev_fn = self.current_fn;
        let prev_block = self.builder.get_insert_block();

        // Compile the lambda body as a new function
        let entry = self.context.append_basic_block(fn_val, "entry");
        self.builder.position_at_end(entry);
        self.current_fn = Some(fn_val);
        self.push_scope();

        // Bind parameters
        for (i, param) in params.iter().enumerate() {
            let alloca = self.create_entry_alloca(fn_val, &param.name, self.i64_type().into());
            self.builder.build_store(alloca, fn_val.get_nth_param(i as u32).unwrap()).unwrap();
            self.declare_variable(&param.name, alloca, ValType::Int);
        }

        // Load captured variables from globals and bind as locals
        for (var_name, global_name, ty) in &capture_globals {
            let global = self.module.get_global(global_name).unwrap();
            let llvm_ty = self.valtype_to_llvm(ty);
            let val = self.builder.build_load(llvm_ty, global.as_pointer_value(), var_name).unwrap();
            let alloca = self.create_entry_alloca(fn_val, var_name, llvm_ty);
            self.builder.build_store(alloca, val).unwrap();
            self.declare_variable(var_name, alloca, ty.clone());
        }

        // Compile body expression
        let body_val = self.compile_expr(body)?;

        // Return the body value
        let current_block = self.builder.get_insert_block().unwrap();
        if current_block.get_terminator().is_none() {
            self.builder.build_return(Some(&body_val.val)).unwrap();
        }

        self.pop_scope();

        // Restore previous compilation state
        self.current_fn = prev_fn;
        if let Some(block) = prev_block {
            self.builder.position_at_end(block);
        }

        // Return the function pointer as a value
        let fn_ptr = fn_val.as_global_value().as_pointer_value();
        Ok(TypedValue { val: fn_ptr.into(), ty: ValType::Fn })
    }

    // ─── Compile statement ───────────────────────────────────────────────

    fn compile_stmt(&mut self, stmt: &Stmt) -> CgResult<TypedValue<'ctx>> {
        // Emit debug location for this statement (best-effort span extraction)
        if self.debug_enabled {
            let span_opt: Option<&crate::lexer::Span> = match stmt {
                Stmt::Let { span, .. } => Some(span),
                Stmt::Return { span, .. } => Some(span),
                Stmt::While { span, .. } => Some(span),
                Stmt::For { span, .. } => Some(span),
                Stmt::Break(span) => Some(span),
                Stmt::Continue(span) => Some(span),
                Stmt::Expr(expr) => Some(expr_span(expr)),
                Stmt::LetPattern { span, .. } => Some(span),
            };
            if let Some(span) = span_opt {
                self.set_debug_location(span);
            }
        }
        match stmt {
            Stmt::Let { name, value, .. } =>{
                let val = self.compile_expr(value)?;
                let llvm_ty = self.valtype_to_llvm(&val.ty);
                let fn_val = self.current_fn.unwrap();
                let alloca = self.create_entry_alloca(fn_val, name, llvm_ty);
                self.builder.build_store(alloca, val.val).unwrap();
                self.declare_variable(name, alloca, val.ty);
                Ok(TypedValue { val: self.i64_type().const_int(0, false).into(), ty: ValType::Unit })
            }

            Stmt::Expr(expr) => self.compile_expr(expr),

            Stmt::Return { value, .. } =>{
                let val = match value {
                    Some(expr) => self.compile_expr(expr)?,
                    None =>TypedValue {
                        val: self.i64_type().const_int(0, false).into(),
                        ty: ValType::Unit,
                    },
                };
                // Coerce non-i64 return values to i64 (function return type is always i64)
                let ret_val = match val.ty {
                    ValType::Fn => {
                        let ptr_as_int = self.builder.build_ptr_to_int(
                            val.val.into_pointer_value(), self.i64_type(), "fn_to_i64"
                        ).unwrap();
                        ptr_as_int.into()
                    }
                    _ => val.val,
                };
                self.builder.build_return(Some(&ret_val)).unwrap();
                Ok(val)
            }

            Stmt::While { condition, body, .. } =>{
                let fn_val = self.current_fn.unwrap();
                let loop_header = self.context.append_basic_block(fn_val, "while_cond");
                let loop_body = self.context.append_basic_block(fn_val, "while_body");
                let loop_exit = self.context.append_basic_block(fn_val, "while_exit");

                self.builder.build_unconditional_branch(loop_header).unwrap();
                self.builder.position_at_end(loop_header);

                let cond = self.compile_expr(condition)?;
                let cond_bool = self.to_bool(cond)?;
                self.builder.build_conditional_branch(cond_bool, loop_body, loop_exit).unwrap();

                self.builder.position_at_end(loop_body);
                let prev_exit = self.loop_exit;
                let prev_header = self.loop_header;
                self.loop_exit = Some(loop_exit);
                self.loop_header = Some(loop_header);

                self.push_scope();
                for s in &body.stmts {
                    self.compile_stmt(s)?;
                    // If we hit a terminator (break/continue/return), stop
                    if self.builder.get_insert_block().unwrap().get_terminator().is_some() {
                        break;
                    }
                }
                self.pop_scope();

                // Jump back to condition check (if no terminator)
                if self.builder.get_insert_block().unwrap().get_terminator().is_none() {
                    self.builder.build_unconditional_branch(loop_header).unwrap();
                }

                self.loop_exit = prev_exit;
                self.loop_header = prev_header;
                self.builder.position_at_end(loop_exit);
                Ok(TypedValue { val: self.i64_type().const_int(0, false).into(), ty: ValType::Unit })
            }

            Stmt::For { var, iter, body, .. } =>{
                // Check if this is a range(n) or an array iteration
                let is_range = if let Expr::Call { callee, args, .. } = iter {
                    if let Expr::Ident(name, _) = callee.as_ref() {
                        name == "range" && args.len() == 1
                    } else { false }
                } else { false };

                if is_range {
                    // for x in range(n) — desugar to counting while loop
                    let upper = if let Expr::Call { args, .. } = iter {
                        self.compile_expr(&args[0])?
                    } else { unreachable!() };

                    let fn_val = self.current_fn.unwrap();
                    let var_alloca = self.create_entry_alloca(fn_val, var, self.i64_type().into());
                    self.builder.build_store(var_alloca, self.i64_type().const_int(0, false)).unwrap();
                    self.declare_variable(var, var_alloca, ValType::Int);

                    let loop_header = self.context.append_basic_block(fn_val, "for_cond");
                    let loop_body = self.context.append_basic_block(fn_val, "for_body");
                    let loop_exit = self.context.append_basic_block(fn_val, "for_exit");

                    self.builder.build_unconditional_branch(loop_header).unwrap();
                    self.builder.position_at_end(loop_header);

                    let i64_ty: BasicTypeEnum = self.i64_type().into();
                    let cur = self.builder.build_load(i64_ty, var_alloca, var).unwrap();
                    let cond = self.builder.build_int_compare(
                        IntPredicate::SLT, cur.into_int_value(), upper.val.into_int_value(), "for_cmp"
                    ).unwrap();
                    self.builder.build_conditional_branch(cond, loop_body, loop_exit).unwrap();

                    self.builder.position_at_end(loop_body);
                    let prev_exit = self.loop_exit;
                    let prev_header = self.loop_header;
                    self.loop_exit = Some(loop_exit);
                    self.loop_header = Some(loop_header);

                    self.push_scope();
                    for s in &body.stmts {
                        self.compile_stmt(s)?;
                        if self.builder.get_insert_block().unwrap().get_terminator().is_some() { break; }
                    }
                    self.pop_scope();

                    if self.builder.get_insert_block().unwrap().get_terminator().is_none() {
                        let cur = self.builder.build_load(i64_ty, var_alloca, "cur").unwrap();
                        let next = self.builder.build_int_add(
                            cur.into_int_value(), self.i64_type().const_int(1, false), "inc"
                        ).unwrap();
                        self.builder.build_store(var_alloca, next).unwrap();
                        self.builder.build_unconditional_branch(loop_header).unwrap();
                    }

                    self.loop_exit = prev_exit;
                    self.loop_header = prev_header;
                    self.builder.position_at_end(loop_exit);
                    Ok(TypedValue { val: self.i64_type().const_int(0, false).into(), ty: ValType::Unit })
                } else {
                    // for x in array_expr — iterate over array elements
                    let arr = self.compile_expr(iter)?;
                    let is_float_arr = arr.ty == ValType::FloatArray;
                    if arr.ty != ValType::IntArray && arr.ty != ValType::FloatArray {
                        return Err(cg_err("for loops in LLVM codegen only support range(n) and arrays"));
                    }
                    let arr_len = self.extract_array_len(&arr)?;
                    let arr_data = self.extract_array_data(&arr)?;

                    let fn_val = self.current_fn.unwrap();
                    // Index variable (hidden)
                    let idx_alloca = self.create_entry_alloca(fn_val, "__for_idx", self.i64_type().into());
                    self.builder.build_store(idx_alloca, self.i64_type().const_int(0, false)).unwrap();
                    // Loop variable (user-visible) — type depends on array element type
                    let (var_alloca, var_vtype) = if is_float_arr {
                        let a = self.create_entry_alloca(fn_val, var, self.f64_type().into());
                        self.builder.build_store(a, self.f64_type().const_float(0.0)).unwrap();
                        (a, ValType::Float)
                    } else {
                        let a = self.create_entry_alloca(fn_val, var, self.i64_type().into());
                        self.builder.build_store(a, self.i64_type().const_int(0, false)).unwrap();
                        (a, ValType::Int)
                    };
                    self.declare_variable(var, var_alloca, var_vtype);

                    let loop_header = self.context.append_basic_block(fn_val, "for_arr_cond");
                    let loop_body = self.context.append_basic_block(fn_val, "for_arr_body");
                    let loop_exit = self.context.append_basic_block(fn_val, "for_arr_exit");

                    self.builder.build_unconditional_branch(loop_header).unwrap();
                    self.builder.position_at_end(loop_header);

                    let i64_ty: BasicTypeEnum = self.i64_type().into();
                    let idx = self.builder.build_load(i64_ty, idx_alloca, "idx").unwrap().into_int_value();
                    let cond = self.builder.build_int_compare(IntPredicate::ULT, idx, arr_len, "arr_for_cmp").unwrap();
                    self.builder.build_conditional_branch(cond, loop_body, loop_exit).unwrap();

                    self.builder.position_at_end(loop_body);
                    // Load arr[idx] into the loop variable
                    let idx = self.builder.build_load(i64_ty, idx_alloca, "idx").unwrap().into_int_value();
                    if is_float_arr {
                        let elem_ptr = unsafe {
                            self.builder.build_gep(self.f64_type(), arr_data, &[idx], "for_elem_ptr").unwrap()
                        };
                        let elem = self.builder.build_load(self.f64_type(), elem_ptr, "for_elem").unwrap();
                        self.builder.build_store(var_alloca, elem).unwrap();
                    } else {
                        let elem_ptr = unsafe {
                            self.builder.build_gep(self.i64_type(), arr_data, &[idx], "for_elem_ptr").unwrap()
                        };
                        let elem = self.builder.build_load(self.i64_type(), elem_ptr, "for_elem").unwrap();
                        self.builder.build_store(var_alloca, elem).unwrap();
                    }

                    let prev_exit = self.loop_exit;
                    let prev_header = self.loop_header;
                    self.loop_exit = Some(loop_exit);
                    self.loop_header = Some(loop_header);

                    self.push_scope();
                    for s in &body.stmts {
                        self.compile_stmt(s)?;
                        if self.builder.get_insert_block().unwrap().get_terminator().is_some() { break; }
                    }
                    self.pop_scope();

                    if self.builder.get_insert_block().unwrap().get_terminator().is_none() {
                        let idx = self.builder.build_load(i64_ty, idx_alloca, "idx").unwrap().into_int_value();
                        let next = self.builder.build_int_add(idx, self.i64_type().const_int(1, false), "inc").unwrap();
                        self.builder.build_store(idx_alloca, next).unwrap();
                        self.builder.build_unconditional_branch(loop_header).unwrap();
                    }

                    self.loop_exit = prev_exit;
                    self.loop_header = prev_header;
                    self.builder.position_at_end(loop_exit);
                    Ok(TypedValue { val: self.i64_type().const_int(0, false).into(), ty: ValType::Unit })
                }
            }

            Stmt::Break(_) => {
                if let Some(exit) = self.loop_exit {
                    self.builder.build_unconditional_branch(exit).unwrap();
                    Ok(TypedValue { val: self.i64_type().const_int(0, false).into(), ty: ValType::Unit })
                } else {
                    Err(cg_err("break outside of loop"))
                }
            }

            Stmt::Continue(_) => {
                if let Some(header) = self.loop_header {
                    self.builder.build_unconditional_branch(header).unwrap();
                    Ok(TypedValue { val: self.i64_type().const_int(0, false).into(), ty: ValType::Unit })
                } else {
                    Err(cg_err("continue outside of loop"))
                }
            }

            // LetPattern (struct destructuring let) — not yet lowered to LLVM IR;
            // fall through as a no-op unit value so the build compiles cleanly.
            Stmt::LetPattern { .. } => {
                Ok(TypedValue { val: self.i64_type().const_int(0, false).into(), ty: ValType::Unit })
            }
        }
    }

    // ─── Compile expression ──────────────────────────────────────────────

    fn compile_expr(&mut self, expr: &Expr) -> CgResult<TypedValue<'ctx>> {
        match expr {
            Expr::IntLiteral(n, _) => {
                let val = self.i64_type().const_int(*n as u64, true);
                Ok(TypedValue { val: val.into(), ty: ValType::Int })
            }

            Expr::FloatLiteral(n, _) => {
                let val = self.f64_type().const_float(*n);
                Ok(TypedValue { val: val.into(), ty: ValType::Float })
            }

            Expr::BoolLiteral(b, _) => {
                let val = self.bool_type().const_int(*b as u64, false);
                Ok(TypedValue { val: val.into(), ty: ValType::Bool })
            }

            Expr::StringLiteral(s, _) => {
                let global = self.builder.build_global_string_ptr(s, "str_const").unwrap();
                Ok(TypedValue { val: global.as_pointer_value().into(), ty: ValType::Str })
            }

            Expr::Ident(name, _) => {
                if let Some((ptr, ty)) = self.lookup_variable(name) {
                    let llvm_ty = self.valtype_to_llvm(&ty);
                    let val = self.builder.build_load(llvm_ty, ptr, name).unwrap();
                    Ok(TypedValue { val, ty })
                } else if let Some(fn_val) = self.functions.get(name).copied()
                    .or_else(|| self.module.get_function(name)) {
                    // Named function used as a value (first-class function)
                    let fn_ptr = fn_val.as_global_value().as_pointer_value();
                    Ok(TypedValue { val: fn_ptr.into(), ty: ValType::Fn })
                } else {
                    Err(cg_err(format!("undefined variable: {}", name)))
                }
            }

            Expr::Binary { op, left, right, .. } =>{
                self.compile_binary(op, left, right)
            }

            Expr::Unary { op, operand, .. } =>{
                let val = self.compile_expr(operand)?;
                match op {
                    UnaryOp::Neg =>match val.ty {
                        ValType::Int =>{
                            let neg = self.builder.build_int_neg(val.val.into_int_value(), "neg").unwrap();
                            Ok(TypedValue { val: neg.into(), ty: ValType::Int })
                        }
                        ValType::Float =>{
                            let neg = self.builder.build_float_neg(val.val.into_float_value(), "fneg").unwrap();
                            Ok(TypedValue { val: neg.into(), ty: ValType::Float })
                        }
                        _ =>Err(cg_err("cannot negate non-numeric value")),
                    },
                    UnaryOp::Not =>{
                        let b = self.to_bool(val)?;
                        let not = self.builder.build_not(b, "not").unwrap();
                        Ok(TypedValue { val: not.into(), ty: ValType::Bool })
                    }
                }
            }

            Expr::If { condition, then_block, else_block, .. } =>{
                self.compile_if(condition, then_block, else_block)
            }

            Expr::Call { callee, args, named_args, .. } =>{
                // Named args: merge into positional args if any; for LLVM codegen we
                // flatten them (interpreter handles reordering; here we just append them).
                let all_args: Vec<Expr> = if named_args.is_empty() {
                    args.clone()
                } else {
                    let mut a = args.clone();
                    for (_, e) in named_args { a.push(e.clone()); }
                    a
                };
                self.compile_call(callee, &all_args)
            }

            Expr::Assign { target, value, .. } =>{
                if let Expr::Ident(name, _) = target.as_ref() {
                    let val = self.compile_expr(value)?;
                    let (ptr, _old_ty) = self.lookup_variable(name)
                        .ok_or_else(|| cg_err(format!("undefined variable: {}", name)))?;
                    self.builder.build_store(ptr, val.val).unwrap();
                    // Update type in scope
                    for scope in self.variables.iter_mut().rev() {
                        if scope.contains_key(name) {
                            scope.insert(name.to_string(), (ptr, val.ty));
                            break;
                        }
                    }
                    Ok(TypedValue { val: self.i64_type().const_int(0, false).into(), ty: ValType::Unit })
                } else {
                    Err(cg_err("only simple variable assignment is supported in LLVM codegen"))
                }
            }

            Expr::Block(block) => {
                self.push_scope();
                let mut last = TypedValue {
                    val: self.i64_type().const_int(0, false).into(),
                    ty: ValType::Unit,
                };
                for stmt in &block.stmts {
                    last = self.compile_stmt(stmt)?;
                    if self.builder.get_insert_block().unwrap().get_terminator().is_some() {
                        break;
                    }
                }
                self.pop_scope();
                Ok(last)
            }

            Expr::Index { object, index, .. } =>{
                let obj = self.compile_expr(object)?;
                let idx = self.compile_expr(index)?;
                match obj.ty {
                    ValType::Str =>{
                        // String indexing: return single-character string
                        let ptr = obj.val.into_pointer_value();
                        let idx_val = idx.val.into_int_value();
                        // Get pointer to character
                        let char_ptr = unsafe {
                            self.builder.build_gep(self.i8_type(), ptr, &[idx_val], "char_ptr").unwrap()
                        };
                        // Allocate 2 bytes for single char + null
                        let malloc = self.module.get_function("gc_alloc").unwrap();
                        let two = self.i64_type().const_int(2, false);
                        let buf = self.builder.build_call(malloc, &[two.into()], "char_buf")
                            .unwrap().try_as_basic_value().basic().unwrap().into_pointer_value();
                        // Load the character
                        let ch = self.builder.build_load(self.i8_type(), char_ptr, "ch").unwrap();
                        self.builder.build_store(buf, ch).unwrap();
                        // Null terminate
                        let one = self.i64_type().const_int(1, false);
                        let null_ptr = unsafe {
                            self.builder.build_gep(self.i8_type(), buf, &[one], "null_pos").unwrap()
                        };
                        self.builder.build_store(null_ptr, self.i8_type().const_int(0, false)).unwrap();
                        Ok(TypedValue { val: buf.into(), ty: ValType::Str })
                    }
                    ValType::IntArray => self.compile_array_index(obj, idx),
                    ValType::FloatArray => self.compile_float_array_index(obj, idx),
                    _ =>Err(cg_err("indexing only supported on strings and arrays in LLVM codegen")),
                }
            }

            // Unsupported in LLVM codegen v1
            Expr::Array(elements, _) => self.compile_array_literal(elements),
            Expr::Lambda { params, body, .. } => {
                self.compile_lambda(params, body)
            }
            Expr::Pipeline { left, right, span } =>{
                // a |> f  desugars to  f(a)
                let call_expr = Expr::Call {
                    callee: right.clone(),
                    args: vec![*left.clone()],
                    named_args: vec![],
                    span: span.clone(),
                };
                self.compile_expr(&call_expr)
            }
            Expr::Match { expr, arms, .. } =>self.compile_match(expr, arms),
            Expr::StructLiteral { name, fields, .. } => {
                self.compile_struct_literal(name, fields)
            }
            Expr::EnumVariant { enum_name, variant, args, .. } => {
                self.compile_enum_variant(enum_name, variant, args)
            }
            Expr::FieldAccess { object, field, .. } => {
                self.compile_field_access(object, field)
            }
            Expr::MethodCall { object, method, args, .. } => {
                self.compile_method_call(object, method, args)
            }
            Expr::Grad { .. } => {
                Err(cg_err("grad() is only supported in interpreter mode, not LLVM compiled mode"))
            }
            Expr::TensorIndex { .. } => {
                Err(cg_err("tensor slicing is only supported in interpreter mode, not LLVM compiled mode"))
            }
            Expr::StringInterpolation { parts, .. } => {
                // Compile each part and concatenate into a single string.
                // Literal parts become string constants; expression parts are
                // evaluated and converted to string via dsl_to_string().
                use crate::ast::InterpolationPart;
                let to_str_fn = self.module.get_function("dsl_to_string");
                let mut result_ptr: Option<inkwell::values::PointerValue<'ctx>> = None;
                for part in parts {
                    let part_ptr: inkwell::values::PointerValue<'ctx> = match part {
                        InterpolationPart::Literal(s) => {
                            self.builder.build_global_string_ptr(s, "interp_lit")
                                .unwrap().as_pointer_value()
                        }
                        InterpolationPart::Expr(e) => {
                            let val = self.compile_expr(e)?;
                            match val.ty {
                                ValType::Str => val.val.into_pointer_value(),
                                ValType::Int => {
                                    if let Some(f) = to_str_fn {
                                        let i = val.val.into_int_value();
                                        let i64_val = self.builder.build_int_s_extend(i, self.i64_type(), "str_i").unwrap();
                                        self.builder.build_call(f, &[i64_val.into()], "to_str")
                                            .unwrap().try_as_basic_value().basic().unwrap().into_pointer_value()
                                    } else {
                                        // fallback: emit "<int>"
                                        self.builder.build_global_string_ptr("<int>", "interp_int")
                                            .unwrap().as_pointer_value()
                                    }
                                }
                                ValType::Float => {
                                    if let Some(f) = to_str_fn {
                                        let fv = val.val.into_float_value();
                                        let bits = self.builder.build_bit_cast(fv, self.i64_type(), "fbits").unwrap().into_int_value();
                                        self.builder.build_call(f, &[bits.into()], "to_str")
                                            .unwrap().try_as_basic_value().basic().unwrap().into_pointer_value()
                                    } else {
                                        self.builder.build_global_string_ptr("<float>", "interp_float")
                                            .unwrap().as_pointer_value()
                                    }
                                }
                                _ => self.builder.build_global_string_ptr("<value>", "interp_val")
                                    .unwrap().as_pointer_value(),
                            }
                        }
                    };
                    result_ptr = Some(match result_ptr {
                        None => part_ptr,
                        Some(acc) => {
                            let concat_fn = self.module.get_function("dsl_string_concat")
                                .ok_or_else(|| cg_err("dsl_string_concat not found"))?;
                            self.builder.build_call(concat_fn, &[acc.into(), part_ptr.into()], "interp_cat")
                                .unwrap().try_as_basic_value().basic().unwrap().into_pointer_value()
                        }
                    });
                }
                // Empty interpolation → empty string
                let ptr = match result_ptr {
                    Some(p) => p,
                    None => self.builder.build_global_string_ptr("", "interp_empty")
                        .unwrap().as_pointer_value(),
                };
                Ok(TypedValue { val: ptr.into(), ty: ValType::Str })
            }
            Expr::Try { expr, .. } => {
                // In LLVM compiled mode, `?` is a no-op pass-through.
                // Full Result/Option propagation requires runtime support not yet
                // implemented in the LLVM backend; interpreter mode handles it correctly.
                self.compile_expr(expr)
            }
        }
    }

    // ─── Binary operations ───────────────────────────────────────────────

    fn compile_binary(&mut self, op: &BinOp, left: &Expr, right: &Expr) -> CgResult<TypedValue<'ctx>> {
        let mut lhs = self.compile_expr(left)?;
        let mut rhs = self.compile_expr(right)?;

        // Numeric promotion: int + float => float
        if lhs.ty == ValType::Int && rhs.ty == ValType::Float {
            lhs = self.promote_to_float(lhs);
        } else if lhs.ty == ValType::Float && rhs.ty == ValType::Int {
            rhs = self.promote_to_float(rhs);
        }

        // String concatenation
        if lhs.ty == ValType::Str && rhs.ty == ValType::Str && *op == BinOp::Add {
            return self.compile_string_concat(lhs, rhs);
        }

        // String equality
        if lhs.ty == ValType::Str && rhs.ty == ValType::Str && (*op == BinOp::Eq || *op == BinOp::Neq) {
            return self.compile_string_compare(op, lhs, rhs);
        }

        // Array concatenation
        if lhs.ty == ValType::IntArray && rhs.ty == ValType::IntArray && *op == BinOp::Add {
            return self.compile_array_concat(lhs, rhs);
        }

        match op {
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Mod =>{
                self.compile_arithmetic(op, lhs, rhs)
            }
            BinOp::Eq | BinOp::Neq | BinOp::Lt | BinOp::Lte | BinOp::Gt | BinOp::Gte =>{
                self.compile_comparison(op, lhs, rhs)
            }
            BinOp::And =>{
                let lb = self.to_bool(lhs)?;
                let rb = self.to_bool(rhs)?;
                let result = self.builder.build_and(lb, rb, "and").unwrap();
                Ok(TypedValue { val: result.into(), ty: ValType::Bool })
            }
            BinOp::Or =>{
                let lb = self.to_bool(lhs)?;
                let rb = self.to_bool(rhs)?;
                let result = self.builder.build_or(lb, rb, "or").unwrap();
                Ok(TypedValue { val: result.into(), ty: ValType::Bool })
            }
        }
    }

    fn compile_arithmetic(&mut self, op: &BinOp, lhs: TypedValue<'ctx>, rhs: TypedValue<'ctx>) -> CgResult<TypedValue<'ctx>> {
        match lhs.ty {
            ValType::Int =>{
                let l = lhs.val.into_int_value();
                let r = rhs.val.into_int_value();
                let result = match op {
                    BinOp::Add =>self.builder.build_int_add(l, r, "add").unwrap(),
                    BinOp::Sub =>self.builder.build_int_sub(l, r, "sub").unwrap(),
                    BinOp::Mul =>self.builder.build_int_mul(l, r, "mul").unwrap(),
                    BinOp::Div =>self.builder.build_int_signed_div(l, r, "div").unwrap(),
                    BinOp::Mod =>self.builder.build_int_signed_rem(l, r, "mod").unwrap(),
                    _ =>unreachable!(),
                };
                Ok(TypedValue { val: result.into(), ty: ValType::Int })
            }
            ValType::Float =>{
                let l = lhs.val.into_float_value();
                let r = rhs.val.into_float_value();
                let result = match op {
                    BinOp::Add =>self.builder.build_float_add(l, r, "fadd").unwrap(),
                    BinOp::Sub =>self.builder.build_float_sub(l, r, "fsub").unwrap(),
                    BinOp::Mul =>self.builder.build_float_mul(l, r, "fmul").unwrap(),
                    BinOp::Div =>self.builder.build_float_div(l, r, "fdiv").unwrap(),
                    BinOp::Mod =>self.builder.build_float_rem(l, r, "fmod").unwrap(),
                    _ =>unreachable!(),
                };
                Ok(TypedValue { val: result.into(), ty: ValType::Float })
            }
            _ =>Err(cg_err("arithmetic on non-numeric types")),
        }
    }

    fn compile_comparison(&mut self, op: &BinOp, lhs: TypedValue<'ctx>, rhs: TypedValue<'ctx>) -> CgResult<TypedValue<'ctx>> {
        match lhs.ty {
            ValType::Int | ValType::Bool =>{
                let l = lhs.val.into_int_value();
                let r = rhs.val.into_int_value();
                let pred = match op {
                    BinOp::Eq =>IntPredicate::EQ,
                    BinOp::Neq =>IntPredicate::NE,
                    BinOp::Lt =>IntPredicate::SLT,
                    BinOp::Lte =>IntPredicate::SLE,
                    BinOp::Gt =>IntPredicate::SGT,
                    BinOp::Gte =>IntPredicate::SGE,
                    _ =>unreachable!(),
                };
                let result = self.builder.build_int_compare(pred, l, r, "cmp").unwrap();
                Ok(TypedValue { val: result.into(), ty: ValType::Bool })
            }
            ValType::Float =>{
                let l = lhs.val.into_float_value();
                let r = rhs.val.into_float_value();
                let pred = match op {
                    BinOp::Eq =>FloatPredicate::OEQ,
                    BinOp::Neq =>FloatPredicate::ONE,
                    BinOp::Lt =>FloatPredicate::OLT,
                    BinOp::Lte =>FloatPredicate::OLE,
                    BinOp::Gt =>FloatPredicate::OGT,
                    BinOp::Gte =>FloatPredicate::OGE,
                    _ =>unreachable!(),
                };
                let result = self.builder.build_float_compare(pred, l, r, "fcmp").unwrap();
                Ok(TypedValue { val: result.into(), ty: ValType::Bool })
            }
            _ =>Err(cg_err("comparison on non-comparable types")),
        }
    }

    // ─── String operations ────────────────────────────────────────────────

    fn compile_string_concat(&mut self, lhs: TypedValue<'ctx>, rhs: TypedValue<'ctx>) -> CgResult<TypedValue<'ctx>> {
        let strlen = self.module.get_function("strlen").unwrap();
        let malloc = self.module.get_function("gc_alloc").unwrap();
        let snprintf = self.module.get_function("snprintf").unwrap();

        // Get lengths of both strings
        let len_a = self.builder.build_call(strlen, &[lhs.val.into()], "len_a")
            .unwrap().try_as_basic_value().basic().unwrap().into_int_value();
        let len_b = self.builder.build_call(strlen, &[rhs.val.into()], "len_b")
            .unwrap().try_as_basic_value().basic().unwrap().into_int_value();

        // Allocate: len_a + len_b + 1
        let total = self.builder.build_int_add(len_a, len_b, "total_len").unwrap();
        let total_plus_1 = self.builder.build_int_add(
            total, self.i64_type().const_int(1, false), "buf_size"
        ).unwrap();
        let buf = self.builder.build_call(malloc, &[total_plus_1.into()], "concat_buf")
            .unwrap().try_as_basic_value().basic().unwrap();

        // snprintf(buf, size, "%s%s", a, b)
        let fmt = self.builder.build_global_string_ptr("%s%s", "fmt_concat").unwrap();
        self.builder.build_call(
            snprintf,
            &[buf.into(), total_plus_1.into(), fmt.as_pointer_value().into(), lhs.val.into(), rhs.val.into()],
            "snprintf_call",
        ).unwrap();

        Ok(TypedValue { val: buf, ty: ValType::Str })
    }

    fn compile_string_compare(&mut self, op: &BinOp, lhs: TypedValue<'ctx>, rhs: TypedValue<'ctx>) -> CgResult<TypedValue<'ctx>> {
        let strcmp = self.module.get_function("strcmp").unwrap();
        let cmp_result = self.builder.build_call(strcmp, &[lhs.val.into(), rhs.val.into()], "strcmp_call")
            .unwrap().try_as_basic_value().basic().unwrap().into_int_value();
        let zero = self.i32_type().const_int(0, false);
        let result = match op {
            BinOp::Eq =>self.builder.build_int_compare(IntPredicate::EQ, cmp_result, zero, "streq").unwrap(),
            BinOp::Neq =>self.builder.build_int_compare(IntPredicate::NE, cmp_result, zero, "strne").unwrap(),
            _ =>return Err(cg_err("unsupported string comparison")),
        };
        Ok(TypedValue { val: result.into(), ty: ValType::Bool })
    }

    // ─── Array operations ──────────────────────────────────────────────

    /// Compile an array literal: allocate buffer, store elements, return {len, ptr}
    fn compile_array_literal(&mut self, elements: &[Expr]) -> CgResult<TypedValue<'ctx>> {
        let len = elements.len() as u64;
        let malloc = self.module.get_function("gc_alloc").unwrap();

        if len == 0 {
            // Empty array literal — default to FloatArray (common in ML code: let mut preds = [])
            let byte_size = self.i64_type().const_int(0, false);
            let data_ptr = self.builder.build_call(malloc, &[byte_size.into()], "arr_data")
                .unwrap().try_as_basic_value().basic().unwrap().into_pointer_value();
            let arr_struct = self.array_struct_type();
            let mut struct_val = arr_struct.get_undef();
            struct_val = self.builder.build_insert_value(struct_val, self.i64_type().const_int(0, false), 0, "arr_len")
                .unwrap().into_struct_value();
            struct_val = self.builder.build_insert_value(struct_val, data_ptr, 1, "arr_ptr")
                .unwrap().into_struct_value();
            return Ok(TypedValue { val: struct_val.into(), ty: ValType::FloatArray });
        }

        // Compile all elements first to detect element type
        let compiled: Vec<TypedValue<'ctx>> = elements.iter()
            .map(|e| self.compile_expr(e))
            .collect::<CgResult<_>>()?;

        // Determine if this is a float array (any element is float)
        let is_float = compiled.iter().any(|v| v.ty == ValType::Float);

        // Allocate buffer: len * 8 bytes (both i64 and f64 are 8 bytes)
        let byte_size = self.i64_type().const_int(len * 8, false);
        let data_ptr = self.builder.build_call(malloc, &[byte_size.into()], "arr_data")
            .unwrap().try_as_basic_value().basic().unwrap().into_pointer_value();

        // Store each element
        if is_float {
            for (i, val) in compiled.iter().enumerate() {
                // Promote int elements to float if needed
                let fval = self.promote_to_float(val.clone());
                let idx = self.i64_type().const_int(i as u64, false);
                let elem_ptr = unsafe {
                    self.builder.build_gep(self.f64_type(), data_ptr, &[idx], "elem_ptr").unwrap()
                };
                self.builder.build_store(elem_ptr, fval.val).unwrap();
            }
        } else {
            for (i, val) in compiled.iter().enumerate() {
                if val.ty != ValType::Int {
                    return Err(cg_err("LLVM arrays support integer and float elements only"));
                }
                let idx = self.i64_type().const_int(i as u64, false);
                let elem_ptr = unsafe {
                    self.builder.build_gep(self.i64_type(), data_ptr, &[idx], "elem_ptr").unwrap()
                };
                self.builder.build_store(elem_ptr, val.val).unwrap();
            }
        }

        // Build the struct {i64, ptr}
        let arr_struct = self.array_struct_type();
        let mut struct_val = arr_struct.get_undef();
        struct_val = self.builder.build_insert_value(struct_val, self.i64_type().const_int(len, false), 0, "arr_len")
            .unwrap().into_struct_value();
        struct_val = self.builder.build_insert_value(struct_val, data_ptr, 1, "arr_ptr")
            .unwrap().into_struct_value();

        let arr_ty = if is_float { ValType::FloatArray } else { ValType::IntArray };
        Ok(TypedValue { val: struct_val.into(), ty: arr_ty })
    }

    /// Extract the length field from an array struct
    fn extract_array_len(&mut self, arr: &TypedValue<'ctx>) -> CgResult<inkwell::values::IntValue<'ctx>> {
        let struct_val = arr.val.into_struct_value();
        let len = self.builder.build_extract_value(struct_val, 0, "arr_len")
            .unwrap().into_int_value();
        Ok(len)
    }

    /// Extract the data pointer from an array struct
    fn extract_array_data(&mut self, arr: &TypedValue<'ctx>) -> CgResult<inkwell::values::PointerValue<'ctx>> {
        let struct_val = arr.val.into_struct_value();
        let ptr = self.builder.build_extract_value(struct_val, 1, "arr_data")
            .unwrap().into_pointer_value();
        Ok(ptr)
    }

    /// Index into an int array: arr[i] => i64
    fn compile_array_index(&mut self, arr: TypedValue<'ctx>, idx: TypedValue<'ctx>) -> CgResult<TypedValue<'ctx>> {
        let data_ptr = self.extract_array_data(&arr)?;
        let idx_val = idx.val.into_int_value();
        let elem_ptr = unsafe {
            self.builder.build_gep(self.i64_type(), data_ptr, &[idx_val], "arr_elem_ptr").unwrap()
        };
        let elem = self.builder.build_load(self.i64_type(), elem_ptr, "arr_elem").unwrap();
        Ok(TypedValue { val: elem, ty: ValType::Int })
    }

    /// Index into a float array: arr[i] => f64
    fn compile_float_array_index(&mut self, arr: TypedValue<'ctx>, idx: TypedValue<'ctx>) -> CgResult<TypedValue<'ctx>> {
        let data_ptr = self.extract_array_data(&arr)?;
        let idx_val = idx.val.into_int_value();
        let elem_ptr = unsafe {
            self.builder.build_gep(self.f64_type(), data_ptr, &[idx_val], "farr_elem_ptr").unwrap()
        };
        let elem = self.builder.build_load(self.f64_type(), elem_ptr, "farr_elem").unwrap();
        Ok(TypedValue { val: elem, ty: ValType::Float })
    }

    /// Store a float value into a float array at index (used by push)
    fn emit_float_array_store(&mut self, data_ptr: inkwell::values::PointerValue<'ctx>, idx: inkwell::values::IntValue<'ctx>, val: inkwell::values::FloatValue<'ctx>) {
        let elem_ptr = unsafe {
            self.builder.build_gep(self.f64_type(), data_ptr, &[idx], "fstore_ptr").unwrap()
        };
        self.builder.build_store(elem_ptr, val).unwrap();
    }

    /// Print an array as [1, 2, 3] or [1.0, 2.0, 3.0]
    fn emit_show_array(&mut self, arr: TypedValue<'ctx>) -> CgResult<()> {
        let is_float = arr.ty == ValType::FloatArray;
        let printf = self.get_printf();
        let fn_val = self.current_fn.unwrap();
        let len = self.extract_array_len(&arr)?;
        let data_ptr = self.extract_array_data(&arr)?;

        // Print opening bracket
        let fmt_open = self.builder.build_global_string_ptr("[", "fmt_arr_open").unwrap();
        self.builder.build_call(printf, &[fmt_open.as_pointer_value().into()], "p").unwrap();

        // Loop: for i in 0..len
        let loop_header = self.context.append_basic_block(fn_val, "arr_show_hdr");
        let loop_body = self.context.append_basic_block(fn_val, "arr_show_body");
        let loop_exit = self.context.append_basic_block(fn_val, "arr_show_exit");

        // i = 0
        let i_alloca = self.create_entry_alloca(fn_val, "__arr_i", self.i64_type().into());
        self.builder.build_store(i_alloca, self.i64_type().const_int(0, false)).unwrap();
        self.builder.build_unconditional_branch(loop_header).unwrap();

        // Header: i < len?
        self.builder.position_at_end(loop_header);
        let i_val = self.builder.build_load(self.i64_type(), i_alloca, "i").unwrap().into_int_value();
        let cond = self.builder.build_int_compare(IntPredicate::ULT, i_val, len, "arr_cond").unwrap();
        self.builder.build_conditional_branch(cond, loop_body, loop_exit).unwrap();

        // Body: print element
        self.builder.position_at_end(loop_body);
        let i_val = self.builder.build_load(self.i64_type(), i_alloca, "i").unwrap().into_int_value();

        // Print ", " if not first element
        let is_first = self.builder.build_int_compare(IntPredicate::EQ, i_val, self.i64_type().const_int(0, false), "is_first").unwrap();
        let fmt_sep = self.builder.build_global_string_ptr(", ", "fmt_sep").unwrap();
        let fmt_empty = self.builder.build_global_string_ptr("", "fmt_empty").unwrap();
        let sep = self.builder.build_select(is_first, fmt_empty.as_pointer_value(), fmt_sep.as_pointer_value(), "sep").unwrap();

        if is_float {
            let elem_ptr = unsafe {
                self.builder.build_gep(self.f64_type(), data_ptr, &[i_val], "elem_ptr").unwrap()
            };
            let elem = self.builder.build_load(self.f64_type(), elem_ptr, "elem").unwrap();
            let fmt_sep_elem = self.builder.build_global_string_ptr("%s%g", "fmt_sep_felem").unwrap();
            self.builder.build_call(printf, &[fmt_sep_elem.as_pointer_value().into(), sep.into(), elem.into()], "p").unwrap();
        } else {
            let elem_ptr = unsafe {
                self.builder.build_gep(self.i64_type(), data_ptr, &[i_val], "elem_ptr").unwrap()
            };
            let elem = self.builder.build_load(self.i64_type(), elem_ptr, "elem").unwrap();
            let fmt_sep_elem = self.builder.build_global_string_ptr("%s%lld", "fmt_sep_elem").unwrap();
            self.builder.build_call(printf, &[fmt_sep_elem.as_pointer_value().into(), sep.into(), elem.into()], "p").unwrap();
        }

        // i++
        let next_i = self.builder.build_int_add(i_val, self.i64_type().const_int(1, false), "next_i").unwrap();
        self.builder.build_store(i_alloca, next_i).unwrap();
        self.builder.build_unconditional_branch(loop_header).unwrap();

        // Exit: print "]" + newline
        self.builder.position_at_end(loop_exit);
        let fmt_close = self.builder.build_global_string_ptr("]\n", "fmt_arr_close").unwrap();
        self.builder.build_call(printf, &[fmt_close.as_pointer_value().into()], "p").unwrap();

        Ok(())
    }

    /// Concatenate two arrays: a + b
    fn compile_array_concat(&mut self, lhs: TypedValue<'ctx>, rhs: TypedValue<'ctx>) -> CgResult<TypedValue<'ctx>> {
        let malloc = self.module.get_function("gc_alloc").unwrap();
        let len_a = self.extract_array_len(&lhs)?;
        let len_b = self.extract_array_len(&rhs)?;
        let data_a = self.extract_array_data(&lhs)?;
        let data_b = self.extract_array_data(&rhs)?;

        let total_len = self.builder.build_int_add(len_a, len_b, "total_len").unwrap();
        let byte_size = self.builder.build_int_mul(total_len, self.i64_type().const_int(8, false), "byte_size").unwrap();
        let new_data = self.builder.build_call(malloc, &[byte_size.into()], "concat_data")
            .unwrap().try_as_basic_value().basic().unwrap().into_pointer_value();

        // Copy first array: memcpy(new_data, data_a, len_a * 8)
        let memcpy = self.module.get_function("memcpy").unwrap();
        let bytes_a = self.builder.build_int_mul(len_a, self.i64_type().const_int(8, false), "bytes_a").unwrap();
        self.builder.build_call(memcpy, &[new_data.into(), data_a.into(), bytes_a.into()], "cpy_a").unwrap();

        // Copy second array at offset: memcpy(new_data + len_a, data_b, len_b * 8)
        let offset_ptr = unsafe {
            self.builder.build_gep(self.i64_type(), new_data, &[len_a], "offset_ptr").unwrap()
        };
        let bytes_b = self.builder.build_int_mul(len_b, self.i64_type().const_int(8, false), "bytes_b").unwrap();
        self.builder.build_call(memcpy, &[offset_ptr.into(), data_b.into(), bytes_b.into()], "cpy_b").unwrap();

        // Build result struct
        let arr_struct = self.array_struct_type();
        let mut struct_val = arr_struct.get_undef();
        struct_val = self.builder.build_insert_value(struct_val, total_len, 0, "arr_len")
            .unwrap().into_struct_value();
        struct_val = self.builder.build_insert_value(struct_val, new_data, 1, "arr_ptr")
            .unwrap().into_struct_value();

        let arr_ty = if lhs.ty == ValType::FloatArray || rhs.ty == ValType::FloatArray {
            ValType::FloatArray
        } else {
            ValType::IntArray
        };
        Ok(TypedValue { val: struct_val.into(), ty: arr_ty })
    }

    // ─── Struct operations ─────────────────────────────────────────────

    fn compile_struct_literal(&mut self, name: &str, fields: &[(String, Expr)]) -> CgResult<TypedValue<'ctx>> {
        let field_order = self.struct_layouts.get(name)
            .ok_or_else(|| cg_err(format!("undefined struct '{}'", name)))?
            .clone();

        let struct_type = self.get_struct_llvm_type(name);
        let mut struct_val = struct_type.get_undef();

        for (field_name, expr) in fields {
            let idx = field_order.iter().position(|f| f == field_name)
                .ok_or_else(|| cg_err(format!("no field '{}' on struct '{}'", field_name, name)))?;
            let val = self.compile_expr(expr)?;
            struct_val = self.builder.build_insert_value(struct_val, val.val, idx as u32, &field_name)
                .unwrap().into_struct_value();
        }

        Ok(TypedValue { val: struct_val.into(), ty: ValType::Struct(name.to_string()) })
    }

    fn compile_field_access(&mut self, object: &Expr, field: &str) -> CgResult<TypedValue<'ctx>> {
        let obj = self.compile_expr(object)?;
        if let ValType::Struct(ref name) = obj.ty {
            let name = name.clone();
            let field_order = self.struct_layouts.get(&name)
                .ok_or_else(|| cg_err(format!("undefined struct '{}'", name)))?;
            let idx = field_order.iter().position(|f| f == field)
                .ok_or_else(|| cg_err(format!("no field '{}' on struct '{}'", field, name)))?;
            let field_ty = self.struct_field_types.get(&name)
                .and_then(|v| v.get(idx))
                .cloned()
                .unwrap_or(ValType::Int);
            let val = self.builder.build_extract_value(obj.val.into_struct_value(), idx as u32, field)
                .unwrap();
            Ok(TypedValue { val, ty: field_ty })
        } else {
            Err(cg_err("field access on non-struct value"))
        }
    }

    // ─── Compile method call ────────────────────────────────────────────

    fn compile_method_call(&mut self, object: &Expr, method: &str, args: &[Expr]) -> CgResult<TypedValue<'ctx>> {
        let obj = self.compile_expr(object)?;
        let struct_name = match &obj.ty {
            ValType::Struct(name) => name.clone(),
            _ => return Err(cg_err("method call on non-struct value")),
        };

        let llvm_name = format!("{}__{}", struct_name, method);
        let fn_val = self.module.get_function(&llvm_name)
            .ok_or_else(|| cg_err(format!("undefined method '{}' on struct '{}'", method, struct_name)))?;

        // Build args: first arg is the struct value (self), rest are the call args
        let mut call_args: Vec<BasicMetadataValueEnum<'ctx>> = Vec::new();
        call_args.push(obj.val.into());

        for arg in args {
            let val = self.compile_expr(arg)?;
            call_args.push(val.val.into());
        }

        let result = self.builder.build_call(fn_val, &call_args, "method_result")
            .unwrap()
            .try_as_basic_value()
            .basic()
            .unwrap();

        Ok(TypedValue { val: result, ty: ValType::Int })
    }

    // ─── Compile enum variant construction ─────────────────────────────

    fn compile_enum_variant(&mut self, enum_name: &str, variant: &str, args: &[Expr]) -> CgResult<TypedValue<'ctx>> {
        let layout = self.enum_layouts.get(enum_name)
            .ok_or_else(|| cg_err(format!("undefined enum '{}'", enum_name)))?
            .clone();
        let (tag, expected_fields) = layout.variants.get(variant)
            .ok_or_else(|| cg_err(format!("enum '{}' has no variant '{}'", enum_name, variant)))?;
        if args.len() != *expected_fields {
            return Err(cg_err(format!(
                "variant '{}::{}' expects {} fields, got {}",
                enum_name, variant, expected_fields, args.len()
            )));
        }

        let enum_ty = self.get_enum_llvm_type(enum_name);
        let mut enum_val = enum_ty.get_undef();

        // Set tag at index 0
        let tag_val = self.i64_type().const_int(*tag as u64, false);
        enum_val = self.builder.build_insert_value(enum_val, tag_val, 0, "tag")
            .unwrap().into_struct_value();

        // Set field values at indices 1..
        for (i, arg) in args.iter().enumerate() {
            let val = self.compile_expr(arg)?;
            // Coerce to i64 for storage
            let i64_val = match val.ty {
                ValType::Int => val.val.into_int_value(),
                ValType::Bool => self.builder.build_int_z_extend(val.val.into_int_value(), self.i64_type(), "bool_to_i64").unwrap(),
                _ => val.val.into_int_value(), // best effort
            };
            enum_val = self.builder.build_insert_value(enum_val, i64_val, (i + 1) as u32, "field")
                .unwrap().into_struct_value();
        }

        Ok(TypedValue { val: enum_val.into(), ty: ValType::Enum(enum_name.to_string()) })
    }

    // ─── Convert to bool ─────────────────────────────────────────────────

    fn to_bool(&mut self, val: TypedValue<'ctx>) -> CgResult<inkwell::values::IntValue<'ctx>> {
        match val.ty {
            ValType::Bool =>Ok(val.val.into_int_value()),
            ValType::Int =>{
                let zero = self.i64_type().const_int(0, false);
                let cmp = self.builder.build_int_compare(IntPredicate::NE, val.val.into_int_value(), zero, "to_bool").unwrap();
                Ok(cmp)
            }
            ValType::Float =>{
                let zero = self.f64_type().const_float(0.0);
                let cmp = self.builder.build_float_compare(FloatPredicate::ONE, val.val.into_float_value(), zero, "to_bool").unwrap();
                Ok(cmp)
            }
            ValType::Str =>{
                // Non-empty string is truthy: strlen(s) != 0
                let strlen = self.module.get_function("strlen").unwrap();
                let len = self.builder.build_call(strlen, &[val.val.into()], "str_len")
                    .unwrap().try_as_basic_value().basic().unwrap().into_int_value();
                let zero = self.i64_type().const_int(0, false);
                let cmp = self.builder.build_int_compare(IntPredicate::NE, len, zero, "str_truthy").unwrap();
                Ok(cmp)
            }
            ValType::IntArray | ValType::FloatArray => {
                // Non-empty array is truthy: len != 0
                let len = self.extract_array_len(&val)?;
                let zero = self.i64_type().const_int(0, false);
                let cmp = self.builder.build_int_compare(IntPredicate::NE, len, zero, "arr_truthy").unwrap();
                Ok(cmp)
            }
            ValType::Fn => Ok(self.bool_type().const_int(1, false)),
            ValType::Struct(_) => Ok(self.bool_type().const_int(1, false)),
            ValType::Enum(_) => Ok(self.bool_type().const_int(1, false)),
            ValType::Unit => Ok(self.bool_type().const_int(0, false)),
        }
    }

    // ─── If/else ─────────────────────────────────────────────────────────

    fn compile_if(&mut self, condition: &Expr, then_block: &Block, else_block: &Option<Block>) -> CgResult<TypedValue<'ctx>> {
        let fn_val = self.current_fn.unwrap();
        let cond = self.compile_expr(condition)?;
        let cond_bool = self.to_bool(cond)?;

        let then_bb = self.context.append_basic_block(fn_val, "then");
        let else_bb = self.context.append_basic_block(fn_val, "else");
        let merge_bb = self.context.append_basic_block(fn_val, "merge");

        self.builder.build_conditional_branch(cond_bool, then_bb, else_bb).unwrap();

        // Then branch
        self.builder.position_at_end(then_bb);
        self.push_scope();
        let mut then_val = TypedValue {
            val: self.i64_type().const_int(0, false).into(),
            ty: ValType::Unit,
        };
        for stmt in &then_block.stmts {
            then_val = self.compile_stmt(stmt)?;
            if self.builder.get_insert_block().unwrap().get_terminator().is_some() {
                break;
            }
        }
        self.pop_scope();
        let then_terminated = self.builder.get_insert_block().unwrap().get_terminator().is_some();
        let then_end_bb = self.builder.get_insert_block().unwrap();
        if !then_terminated {
            self.builder.build_unconditional_branch(merge_bb).unwrap();
        }

        // Else branch
        self.builder.position_at_end(else_bb);
        let mut else_val = TypedValue {
            val: self.i64_type().const_int(0, false).into(),
            ty: ValType::Unit,
        };
        if let Some(else_blk) = else_block {
            self.push_scope();
            for stmt in &else_blk.stmts {
                else_val = self.compile_stmt(stmt)?;
                if self.builder.get_insert_block().unwrap().get_terminator().is_some() {
                    break;
                }
            }
            self.pop_scope();
        }
        let else_terminated = self.builder.get_insert_block().unwrap().get_terminator().is_some();
        let else_end_bb = self.builder.get_insert_block().unwrap();
        if !else_terminated {
            self.builder.build_unconditional_branch(merge_bb).unwrap();
        }

        // Merge
        self.builder.position_at_end(merge_bb);

        // If both branches return values of the same type, create a phi node
        if !then_terminated && !else_terminated && then_val.ty == else_val.ty && then_val.ty != ValType::Unit {
            let llvm_ty = self.valtype_to_llvm(&then_val.ty);
            let phi = self.builder.build_phi(llvm_ty, "if_val").unwrap();
            phi.add_incoming(&[(&then_val.val, then_end_bb), (&else_val.val, else_end_bb)]);
            Ok(TypedValue { val: phi.as_basic_value(), ty: then_val.ty })
        } else {
            Ok(TypedValue { val: self.i64_type().const_int(0, false).into(), ty: ValType::Unit })
        }
    }

    // ─── Match expressions ────────────────────────────────────────────────

    fn compile_match(&mut self, expr: &Expr, arms: &[MatchArm]) -> CgResult<TypedValue<'ctx>> {
        use crate::ast::Pattern;

        let scrutinee = self.compile_expr(expr)?;
        let fn_val = self.current_fn.unwrap();
        let merge_bb = self.context.append_basic_block(fn_val, "match_merge");

        // We'll collect (value, block) pairs for the phi node
        let mut incoming: Vec<(BasicValueEnum<'ctx>, inkwell::basic_block::BasicBlock<'ctx>)> = Vec::new();
        let mut result_ty = None;

        for (i, arm) in arms.iter().enumerate() {
            match &arm.pattern {
                Pattern::Wildcard(_) | Pattern::Ident(_, _) => {
                    // Wildcard/variable always matches — compile body directly
                    if let Pattern::Ident(name, _) = &arm.pattern {
                        // Bind the scrutinee value to the variable
                        let llvm_ty = self.valtype_to_llvm(&scrutinee.ty);
                        let alloca = self.create_entry_alloca(fn_val, name, llvm_ty);
                        self.builder.build_store(alloca, scrutinee.val).unwrap();
                        self.push_scope();
                        self.declare_variable(name, alloca, scrutinee.ty);
                    } else {
                        self.push_scope();
                    }

                    let body_val = self.compile_expr(&arm.body)?;
                    result_ty = result_ty.or(Some(body_val.ty));
                    let current_bb = self.builder.get_insert_block().unwrap();
                    if current_bb.get_terminator().is_none() {
                        incoming.push((body_val.val, current_bb));
                        self.builder.build_unconditional_branch(merge_bb).unwrap();
                    }
                    self.pop_scope();
                    // Wildcard is always last effective arm — skip remaining
                    break;
                }

                Pattern::Literal(lit_expr) => {
                    let lit_val = self.compile_expr(lit_expr)?;

                    // Compare scrutinee with literal
                    let cond = match scrutinee.ty {
                        ValType::Int =>{
                            self.builder.build_int_compare(
                                IntPredicate::EQ,
                                scrutinee.val.into_int_value(),
                                lit_val.val.into_int_value(),
                                "match_cmp",
                            ).unwrap()
                        }
                        ValType::Bool =>{
                            self.builder.build_int_compare(
                                IntPredicate::EQ,
                                scrutinee.val.into_int_value(),
                                lit_val.val.into_int_value(),
                                "match_cmp",
                            ).unwrap()
                        }
                        ValType::Str =>{
                            let strcmp = self.module.get_function("strcmp").unwrap();
                            let cmp_result = self.builder.build_call(
                                strcmp,
                                &[scrutinee.val.into(), lit_val.val.into()],
                                "strcmp_call",
                            ).unwrap().try_as_basic_value().basic().unwrap().into_int_value();
                            let zero = self.i32_type().const_int(0, false);
                            self.builder.build_int_compare(IntPredicate::EQ, cmp_result, zero, "streq").unwrap()
                        }
                        _ =>return Err(cg_err("match on this type not supported in LLVM codegen")),
                    };

                    let then_bb = self.context.append_basic_block(fn_val, &format!("match_arm_{}", i));
                    let else_bb = self.context.append_basic_block(fn_val, &format!("match_next_{}", i));
                    self.builder.build_conditional_branch(cond, then_bb, else_bb).unwrap();

                    // Compile arm body
                    self.builder.position_at_end(then_bb);
                    self.push_scope();
                    let body_val = self.compile_expr(&arm.body)?;
                    result_ty = result_ty.or(Some(body_val.ty));
                    let then_end_bb = self.builder.get_insert_block().unwrap();
                    if then_end_bb.get_terminator().is_none() {
                        incoming.push((body_val.val, then_end_bb));
                        self.builder.build_unconditional_branch(merge_bb).unwrap();
                    }
                    self.pop_scope();

                    // Continue to next arm
                    self.builder.position_at_end(else_bb);
                }

                Pattern::Constructor { name, fields, .. } => {
                    // Extract tag from scrutinee (enum struct index 0)
                    let scrutinee_tag = self.builder.build_extract_value(
                        scrutinee.val.into_struct_value(), 0, "scrutinee_tag"
                    ).unwrap();

                    // Look up the expected tag for this variant
                    let enum_name = match &scrutinee.ty {
                        ValType::Enum(n) => n.clone(),
                        _ => return Err(cg_err("constructor pattern on non-enum value")),
                    };
                    let layout = self.enum_layouts.get(&enum_name)
                        .ok_or_else(|| cg_err(format!("undefined enum '{}'", enum_name)))?
                        .clone();
                    let (tag, _field_count) = layout.variants.get(name)
                        .ok_or_else(|| cg_err(format!("unknown variant '{}' in enum '{}'", name, enum_name)))?;

                    let tag_val = self.i64_type().const_int(*tag as u64, false);
                    let cond = self.builder.build_int_compare(
                        IntPredicate::EQ, scrutinee_tag.into_int_value(), tag_val, "tag_cmp"
                    ).unwrap();

                    let then_bb = self.context.append_basic_block(fn_val, &format!("match_arm_{}", i));
                    let else_bb = self.context.append_basic_block(fn_val, &format!("match_next_{}", i));
                    self.builder.build_conditional_branch(cond, then_bb, else_bb).unwrap();

                    self.builder.position_at_end(then_bb);
                    self.push_scope();

                    // Bind sub-pattern variables (extract fields from enum struct)
                    for (fi, field_pat) in fields.iter().enumerate() {
                        if let Pattern::Ident(var_name, _) = field_pat {
                            let field_val = self.builder.build_extract_value(
                                scrutinee.val.into_struct_value(), (fi + 1) as u32, var_name
                            ).unwrap();
                            let alloca = self.create_entry_alloca(fn_val, var_name, self.i64_type().into());
                            self.builder.build_store(alloca, field_val).unwrap();
                            self.declare_variable(var_name, alloca, ValType::Int);
                        }
                        // Wildcard sub-patterns: nothing to bind
                    }

                    let body_val = self.compile_expr(&arm.body)?;
                    result_ty = result_ty.or(Some(body_val.ty));
                    let then_end_bb = self.builder.get_insert_block().unwrap();
                    if then_end_bb.get_terminator().is_none() {
                        incoming.push((body_val.val, then_end_bb));
                        self.builder.build_unconditional_branch(merge_bb).unwrap();
                    }
                    self.pop_scope();

                    self.builder.position_at_end(else_bb);
                }

                // Struct patterns and or-patterns are not yet lowered to LLVM IR;
                // treat them as non-matching (fall through to next arm / merge block).
                Pattern::Struct { .. } | Pattern::Or(_, _, _) => {
                    let skip_bb = self.context.append_basic_block(fn_val, &format!("match_skip_{}", i));
                    self.builder.build_unconditional_branch(skip_bb).unwrap();
                    self.builder.position_at_end(skip_bb);
                }
            }
        }

        // If we fall through all arms without matching, branch to merge with a default
        let current_bb = self.builder.get_insert_block().unwrap();
        if current_bb.get_terminator().is_none() {
            let default_val = self.i64_type().const_int(0, false);
            incoming.push((default_val.into(), current_bb));
            self.builder.build_unconditional_branch(merge_bb).unwrap();
        }

        self.builder.position_at_end(merge_bb);

        let ty = result_ty.unwrap_or(ValType::Int);
        if incoming.is_empty() {
            return Ok(TypedValue { val: self.i64_type().const_int(0, false).into(), ty: ValType::Unit });
        }

        let llvm_ty = self.valtype_to_llvm(&ty);
        let phi = self.builder.build_phi(llvm_ty, "match_val").unwrap();
        let refs: Vec<(&dyn inkwell::values::BasicValue, inkwell::basic_block::BasicBlock)> =
            incoming.iter().map(|(v, bb)| (v as &dyn inkwell::values::BasicValue, *bb)).collect();
        phi.add_incoming(&refs);

        Ok(TypedValue { val: phi.as_basic_value(), ty })
    }

    // ─── Function calls ──────────────────────────────────────────────────

    fn compile_call(&mut self, callee: &Expr, args: &[Expr]) -> CgResult<TypedValue<'ctx>> {
        if let Expr::Ident(name, _) = callee {
            // Handle builtins
            match name.as_str() {
                "show" =>{
                    if args.len() != 1 {
                        return Err(cg_err("show() takes exactly 1 argument"));
                    }
                    let val = self.compile_expr(&args[0])?;
                    return self.emit_show(val);
                }
                "len" =>{
                    if args.len() != 1 { return Err(cg_err("len() takes 1 argument")); }
                    let val = self.compile_expr(&args[0])?;
                    match val.ty {
                        ValType::Str =>{
                            let strlen = self.module.get_function("strlen").unwrap();
                            let len = self.builder.build_call(
                                strlen, &[val.val.into()], "len"
                            ).unwrap().try_as_basic_value().basic().unwrap();
                            return Ok(TypedValue { val: len, ty: ValType::Int });
                        }
                        ValType::IntArray | ValType::FloatArray => {
                            let len = self.extract_array_len(&val)?;
                            return Ok(TypedValue { val: len.into(), ty: ValType::Int });
                        }
                        _ =>return Err(cg_err("len() on this type not yet supported in LLVM codegen")),
                    }
                }
                "to_int" =>{
                    if args.len() != 1 { return Err(cg_err("to_int() takes 1 argument")); }
                    let val = self.compile_expr(&args[0])?;
                    match val.ty {
                        ValType::Int =>return Ok(val),
                        ValType::Float =>{
                            let i = self.builder.build_float_to_signed_int(
                                val.val.into_float_value(), self.i64_type(), "ftoi"
                            ).unwrap();
                            return Ok(TypedValue { val: i.into(), ty: ValType::Int });
                        }
                        ValType::Bool =>{
                            let i = self.builder.build_int_z_extend(
                                val.val.into_int_value(), self.i64_type(), "btoi"
                            ).unwrap();
                            return Ok(TypedValue { val: i.into(), ty: ValType::Int });
                        }
                        _ =>return Err(cg_err("cannot convert to int")),
                    }
                }
                "to_float" =>{
                    if args.len() != 1 { return Err(cg_err("to_float() takes 1 argument")); }
                    let val = self.compile_expr(&args[0])?;
                    return Ok(self.promote_to_float(val));
                }
                "push" => {
                    // push(arr, elem): reallocate buffer with len+1 elements, append elem
                    // Mutates the array variable in-place by updating its alloca.
                    if args.len() != 2 { return Err(cg_err("push() takes 2 arguments")); }
                    // The first arg must be a variable (we need to update it)
                    let arr_name = if let Expr::Ident(n, _) = &args[0] { n.clone() }
                        else { return Err(cg_err("push() first argument must be a variable")); };
                    let arr_tv = self.compile_expr(&args[0])?;
                    let is_float = arr_tv.ty == ValType::FloatArray;
                    let old_len = self.extract_array_len(&arr_tv)?;
                    let old_data = self.extract_array_data(&arr_tv)?;

                    // new_len = old_len + 1
                    let new_len = self.builder.build_int_add(old_len, self.i64_type().const_int(1, false), "new_len").unwrap();
                    // new_byte_size = new_len * 8
                    let new_bytes = self.builder.build_int_mul(new_len, self.i64_type().const_int(8, false), "new_bytes").unwrap();

                    let malloc = self.module.get_function("gc_alloc").unwrap();
                    let new_data = self.builder.build_call(malloc, &[new_bytes.into()], "push_data")
                        .unwrap().try_as_basic_value().basic().unwrap().into_pointer_value();

                    // memcpy old data into new buffer (old_len * 8 bytes)
                    let memcpy = self.module.get_function("memcpy").unwrap();
                    let old_bytes = self.builder.build_int_mul(old_len, self.i64_type().const_int(8, false), "old_bytes").unwrap();
                    self.builder.build_call(memcpy, &[new_data.into(), old_data.into(), old_bytes.into()], "push_cpy").unwrap();

                    // Store new element at index old_len
                    let elem_tv = self.compile_expr(&args[1])?;
                    if is_float {
                        let fval = self.promote_to_float(elem_tv);
                        self.emit_float_array_store(new_data, old_len, fval.val.into_float_value());
                    } else {
                        let elem_ptr = unsafe {
                            self.builder.build_gep(self.i64_type(), new_data, &[old_len], "push_slot").unwrap()
                        };
                        self.builder.build_store(elem_ptr, elem_tv.val).unwrap();
                    }

                    // Build updated array struct
                    let arr_struct = self.array_struct_type();
                    let mut new_struct = arr_struct.get_undef();
                    new_struct = self.builder.build_insert_value(new_struct, new_len, 0, "push_len")
                        .unwrap().into_struct_value();
                    new_struct = self.builder.build_insert_value(new_struct, new_data, 1, "push_ptr")
                        .unwrap().into_struct_value();

                    let new_arr_ty = if is_float { ValType::FloatArray } else { ValType::IntArray };
                    let new_tv = TypedValue { val: new_struct.into(), ty: new_arr_ty };

                    // Write back to the variable's alloca
                    let (ptr, _) = self.lookup_variable(&arr_name)
                        .ok_or_else(|| cg_err(format!("push: undefined variable '{}'", arr_name)))?;
                    self.builder.build_store(ptr, new_tv.val).unwrap();
                    // Update the type in scope
                    for scope in self.variables.iter_mut().rev() {
                        if scope.contains_key(&arr_name) {
                            scope.insert(arr_name.clone(), (ptr, new_tv.ty.clone()));
                            break;
                        }
                    }
                    return Ok(TypedValue { val: self.i64_type().const_int(0, false).into(), ty: ValType::Unit });
                }
                _ =>{}
            }

            // Check if name is a variable holding a function pointer (or value returned from function)
            if let Some((ptr, var_ty)) = self.lookup_variable(name) {
                if var_ty == ValType::Fn || !self.functions.contains_key(name) && self.module.get_function(name).is_none() {
                    // Indirect call: load the pointer and call through it
                    let load_ty: BasicTypeEnum<'ctx> = if var_ty == ValType::Fn {
                        self.context.ptr_type(AddressSpace::default()).into()
                    } else {
                        self.i64_type().into()
                    };
                    let loaded = self.builder.build_load(load_ty, ptr, "fn_ptr_load").unwrap();
                    let fn_ptr = if var_ty == ValType::Fn {
                        loaded.into_pointer_value()
                    } else {
                        self.builder.build_int_to_ptr(
                            loaded.into_int_value(),
                            self.context.ptr_type(AddressSpace::default()),
                            "int_to_fnptr"
                        ).unwrap()
                    };

                    let compiled_args: Vec<BasicMetadataValueEnum<'ctx>> = args.iter()
                        .map(|a| self.compile_expr(a).map(|v| v.val.into()))
                        .collect::<CgResult<_>>()?;

                    let param_types: Vec<BasicMetadataTypeEnum<'ctx>> =
                        compiled_args.iter().map(|_| self.i64_type().into()).collect();
                    let fn_type = self.i64_type().fn_type(&param_types, false);

                    let call = self.builder.build_indirect_call(fn_type, fn_ptr, &compiled_args, "indirect_call").unwrap();
                    let ret_val = call.try_as_basic_value()
                        .basic()
                        .unwrap_or(self.i64_type().const_int(0, false).into());
                    return Ok(TypedValue { val: ret_val, ty: ValType::Int });
                }
            }

            // User-defined function call (direct)
            let fn_val = self.functions.get(name)
                .copied()
                .or_else(|| self.module.get_function(name))
                .ok_or_else(|| cg_err(format!("undefined function: {}", name)))?;

            // Get expected param types from signature (for coercion)
            let expected_param_types: Vec<ValType> = self.fn_signatures.get(name)
                .map(|(pt, _)| pt.clone())
                .unwrap_or_default();

            let mut compiled_args: Vec<BasicMetadataValueEnum<'ctx>> = Vec::new();
            for (i, arg_expr) in args.iter().enumerate() {
                let arg_tv = self.compile_expr(arg_expr)?;
                let expected = expected_param_types.get(i);
                // Coerce: if function expects float but we have int, promote
                // If function expects FloatArray but we have IntArray (or vice versa), pass as-is (same struct layout)
                let final_val = match expected {
                    Some(ValType::Float) => self.promote_to_float(arg_tv).val,
                    Some(ValType::FloatArray) | Some(ValType::IntArray) => {
                        // Both share the same {i64, ptr} struct layout — pass directly
                        arg_tv.val
                    }
                    _ => arg_tv.val,
                };
                compiled_args.push(final_val.into());
            }

            let call = self.builder.build_call(fn_val, &compiled_args, &format!("{}_call", name)).unwrap();
            let ret_type = self.fn_signatures.get(name)
                .map(|(_, rt)| rt.clone())
                .unwrap_or(ValType::Int);
            let ret_val = call.try_as_basic_value()
                .basic()
                .unwrap_or(self.i64_type().const_int(0, false).into());
            Ok(TypedValue { val: ret_val, ty: ret_type })
        } else {
            // Indirect call — callee is an expression that evaluates to a function pointer
            let callee_val = self.compile_expr(callee)?;
            if callee_val.ty != ValType::Fn {
                return Err(cg_err("cannot call non-function value"));
            }
            let fn_ptr = callee_val.val.into_pointer_value();

            let compiled_args: Vec<BasicMetadataValueEnum<'ctx>> = args.iter()
                .map(|a| self.compile_expr(a).map(|v| v.val.into()))
                .collect::<CgResult<_>>()?;

            // Build function type for the indirect call (all i64 params, i64 return)
            let param_types: Vec<BasicMetadataTypeEnum<'ctx>> =
                compiled_args.iter().map(|_| self.i64_type().into()).collect();
            let fn_type = self.i64_type().fn_type(&param_types, false);

            let call = self.builder.build_indirect_call(fn_type, fn_ptr, &compiled_args, "indirect_call").unwrap();
            let ret_val = call.try_as_basic_value()
                .basic()
                .unwrap_or(self.i64_type().const_int(0, false).into());
            Ok(TypedValue { val: ret_val, ty: ValType::Int })
        }
    }

    // ─── Output: write object file / emit IR ─────────────────────────────

    pub fn print_ir(&self) -> String {
        self.module.print_to_string().to_string()
    }

    pub fn verify(&self) -> CgResult<()> {
        self.module.verify().map_err(|e| cg_err(e.to_string()))
    }

    pub fn write_object_file(&self, path: &Path) -> CgResult<()> {
        Target::initialize_native(&InitializationConfig::default())
            .map_err(|e| cg_err(format!("failed to initialize native target: {e}")))?;

        let triple = TargetMachine::get_default_triple();
        let target = Target::from_triple(&triple)
            .map_err(|e| cg_err(e.to_string()))?;

        let cpu = TargetMachine::get_host_cpu_name();
        let features = TargetMachine::get_host_cpu_features();

        let machine = target.create_target_machine(
            &triple,
            cpu.to_str().unwrap_or("generic"),
            features.to_str().unwrap_or(""),
            OptimizationLevel::Aggressive, // O3
            RelocMode::PIC, // Required for PIE executables on Linux (Ubuntu 22.04+)
            CodeModel::Default,
        ).ok_or_else(|| cg_err("failed to create target machine"))?;

        machine.write_to_file(&self.module, FileType::Object, path)
            .map_err(|e| cg_err(e.to_string()))
    }

    pub fn optimize(&self) {
        let _ = Target::initialize_native(&InitializationConfig::default());
        let triple = TargetMachine::get_default_triple();
        let target = Target::from_triple(&triple).unwrap();

        // Use native CPU features (enables NEON, AVX2, FMA, etc. depending on host)
        let cpu = TargetMachine::get_host_cpu_name();
        let features = TargetMachine::get_host_cpu_features();

        let machine = target.create_target_machine(
            &triple,
            cpu.to_str().unwrap_or("generic"),
            features.to_str().unwrap_or(""),
            OptimizationLevel::Aggressive, // O3
            RelocMode::PIC, // Required for PIE executables on Linux (Ubuntu 22.04+)
            CodeModel::Default,
        ).unwrap();

        // O3: enables full inlining, loop unrolling, loop/SLP vectorization,
        // GVN, LICM, and all standard scalar optimizations.
        // These are all included in default<O3> — no need to list them separately.
        let opts = PassBuilderOptions::create();
        let _ = self.module.run_passes("default<O3>", &machine, opts);
    }

    pub fn compile_to_binary(&self, output_path: &Path) -> CgResult<()> {
        let obj_path = output_path.with_extension("o");
        self.write_object_file(&obj_path)?;

        // Find the GC runtime source
        let gc_source = Self::find_gc_runtime()?;

        // Find the CUDA launch shim.
        // If the source file isn't present (e.g. a stripped install), write a
        // stub that returns 1 (CUDA unavailable) so the linker always resolves
        // the dsl_cuda_launch_f64 symbol without needing -allow-shlib-undefined.
        let cuda_source = Self::find_cuda_launch_runtime()
            .or_else(|| {
                // Write a minimal stub to a temp file
                let stub = concat!(
                    "int dsl_cuda_launch_f64(",
                    "const char*p,const char*k,",
                    "double*i,double*o,int n){",
                    "(void)p;(void)k;(void)i;(void)o;(void)n;",
                    "return 1;}\n"
                );
                let tmp = std::env::temp_dir().join("dsl_cuda_stub.c");
                if std::fs::write(&tmp, stub).is_ok() {
                    Some(tmp.to_string_lossy().to_string())
                } else {
                    None
                }
            });

        // Link with system linker, including GC runtime.
        // Use -fPIC so any .c sources compiled inline (gc.c, cuda_launch.c) use PIC relocations,
        // which is required on Ubuntu/Linux where the linker defaults to PIE executables.
        // R_X86_64_32 (absolute) relocations are rejected by the PIE linker — -fPIC prevents them.
        // Pass -g when debug info is enabled so the linker preserves DWARF sections.
        let mut cmd = std::process::Command::new("cc");
        cmd.arg(&obj_path)
            .arg(&gc_source);
        if let Some(ref cs) = cuda_source {
            cmd.arg(cs);
        }
        cmd.arg("-O2")   // -O3 + -march=native can miscompile on some CI VMs
            .arg("-fPIC")  // compile inline .c sources with PIC relocations (required for PIE on Linux)
            .arg("-fPIE")
            .arg("-pie");
        if self.debug_enabled {
            cmd.arg("-g");
        }
        cmd.arg("-o").arg(output_path);

        let status = cmd
            .status()
            .map_err(|e| cg_err(format!("failed to run linker: {}", e)))?;

        // Clean up object file
        let _ = std::fs::remove_file(&obj_path);

        if !status.success() {
            return Err(cg_err("linking failed"));
        }

        // Emit PTX alongside the native binary when @gpu kernels are present.
        if self.has_gpu_kernels() {
            if let Err(e) = self.compile_gpu_kernels(output_path) {
                // Non-fatal: GPU may not be available on this host.
                eprintln!("warning: GPU PTX emission failed: {}", e);
                eprintln!("  (Install LLVM with NVPTX target to enable GPU compilation)");
            }
        }

        Ok(())
    }

    // ─── GPU / NVPTX emission ─────────────────────────────────────────────

    /// Returns true if any @gpu-annotated functions were compiled.
    pub fn has_gpu_kernels(&self) -> bool {
        !self.gpu_kernels.is_empty()
    }

    /// Returns the names of all @gpu-annotated functions.
    pub fn gpu_kernel_names(&self) -> &[String] {
        &self.gpu_kernels
    }

    /// Emit PTX assembly for all @gpu-annotated functions.
    ///
    /// How it works:
    /// 1. Clone the current LLVM module into a new module targeting nvptx64.
    /// 2. Set the nvvm.annotations metadata so CUDA knows which functions are
    ///    entry-point kernels (PTX .entry directive).
    /// 3. Strip the host-only `dsl-gpu-kernel` string attribute (not valid in PTX).
    /// 4. Create an NVPTX64 target machine (sm_80 / PTX 7.0 by default) and
    ///    emit PTX assembly as a string.
    ///
    /// Returns an error if the NVPTX backend is not compiled into LLVM
    /// (i.e. `llvm-config --targets-built` does not include NVPTX).
    pub fn emit_ptx(&self) -> CgResult<String> {
        // Initialize the NVPTX backend — this is a no-op if already initialized,
        // and returns false (not an error) if NVPTX was not compiled into LLVM.
        Target::initialize_nvptx(&InitializationConfig::default());

        // Verify that the NVPTX target is actually available.
        let nvptx_triple = TargetTriple::create("nvptx64-nvidia-cuda");
        let nvptx_target = Target::from_triple(&nvptx_triple).map_err(|e| {
            cg_err(format!(
                "NVPTX backend not available in this LLVM build: {}. \
                 Rebuild LLVM with -DLLVM_TARGETS_TO_BUILD=\"NVPTX\" or install \
                 a full LLVM distribution.",
                e
            ))
        })?;

        // Clone the module so we can modify it for the GPU target without
        // touching the host module (which may still be needed for the CPU binary).
        // inkwell's Module does not implement Clone directly, so we round-trip
        // through LLVM bitcode.
        let bc = self.module.write_bitcode_to_memory();
        let gpu_module = self.context
            .create_module_from_ir(
                inkwell::memory_buffer::MemoryBuffer::create_from_memory_range(
                    bc.as_slice(),
                    "gpu_module_bc",
                ),
            )
            .map_err(|e| cg_err(format!("failed to clone module for GPU: {}", e)))?;

        // Set the target triple and data layout for NVPTX64.
        gpu_module.set_triple(&nvptx_triple);

        // Create the NVPTX target machine.
        // sm_80  = Ampere (RTX 30xx / A100) — good baseline; users can override
        //          by setting DSL_GPU_ARCH env var (e.g., "sm_86", "sm_90").
        let arch = std::env::var("DSL_GPU_ARCH").unwrap_or_else(|_| "sm_80".to_string());
        // PTX features: "+ptx70" enables PTX ISA 7.0 (CUDA 11.x+)
        let ptx_features = std::env::var("DSL_GPU_PTX_FEATURES")
            .unwrap_or_else(|_| "+ptx70".to_string());

        let machine = nvptx_target
            .create_target_machine(
                &nvptx_triple,
                &arch,
                &ptx_features,
                OptimizationLevel::Default,
                RelocMode::Default,
                CodeModel::Default,
            )
            .ok_or_else(|| cg_err("failed to create NVPTX target machine"))?;

        // Set the data layout to match the target machine.
        gpu_module.set_data_layout(&machine.get_target_data().get_data_layout());

        // Add nvvm.annotations metadata so CUDA driver recognises kernel entry points.
        // Format: !nvvm.annotations = !{!N}
        //         !N = metadata !{<function>, metadata !"kernel", i32 1}
        let i32_type = self.context.i32_type();
        let annotations_node_name = "nvvm.annotations";
        for kernel_name in &self.gpu_kernels {
            if let Some(fn_val) = gpu_module.get_function(kernel_name) {
                // Remove the host-only string attribute before emitting PTX.
                // (NVPTX backend ignores unknown string attributes but let's be clean.)
                fn_val.remove_string_attribute(AttributeLoc::Function, "dsl-gpu-kernel");

                // Build the metadata node: {fn_ref, "kernel", i32 1}
                let kernel_md = self.context.metadata_node(&[
                    fn_val.as_global_value().as_pointer_value().into(),
                    self.context.metadata_string("kernel").into(),
                    i32_type.const_int(1, false).into(),
                ]);
                gpu_module.add_global_metadata(annotations_node_name, &kernel_md)
                    .map_err(|e| cg_err(format!("failed to add nvvm.annotations: {}", e)))?;
            }
        }

        // Emit PTX assembly into a memory buffer and convert to a String.
        let ptx_buf = machine
            .write_to_memory_buffer(&gpu_module, FileType::Assembly)
            .map_err(|e| cg_err(format!("PTX emission failed: {}", e)))?;

        let ptx = std::str::from_utf8(ptx_buf.as_slice())
            .map_err(|_| cg_err("PTX output is not valid UTF-8"))?
            .to_string();

        Ok(ptx)
    }

    /// Generate a CUDA dispatch wrapper for a @gpu-annotated function.
    ///
    /// For each `@gpu fn kernel(data: [float]) -> [float]` the compiler emits:
    ///
    /// ```text
    /// define i64 @kernel__cpu_impl(i64 %data_ptr) {  ; original body renamed
    ///   ...original body...
    /// }
    ///
    /// define i64 @kernel(i64 %data_ptr) {            ; new public wrapper
    ///   ; try CUDA dispatch first
    ///   %rc = call i32 @dsl_cuda_launch_f64(ptx_path, "kernel", in, out, n)
    ///   %ok = icmp eq i32 %rc, 0
    ///   br i1 %ok, %gpu_ok, %cpu_fallback
    /// gpu_ok:
    ///   ret i64 %gpu_result_ptr
    /// cpu_fallback:
    ///   %v = call i64 @kernel__cpu_impl(i64 %data_ptr)
    ///   ret i64 %v
    /// }
    /// ```
    ///
    /// For simple scalar @gpu functions (single f64 param/return) the pattern
    /// is the same but operates on a single-element array to stay compatible
    /// with the `dsl_cuda_launch_f64` ABI.
    ///
    /// This is called from `compile_program()` after the function body has been
    /// compiled.  The PTX path is embedded as a compile-time string constant so
    /// it can be resolved at runtime relative to the binary.
    pub fn emit_cuda_dispatch_wrapper(
        &mut self,
        original_name: &str,
        ptx_path_hint: &str,
    ) -> CgResult<()> {
        // Find the original function — it was compiled under `original_name`.
        // We rename it to `<name>__cpu_impl` so the new wrapper can use the
        // public name.
        let cpu_fn = match self.module.get_function(original_name) {
            Some(f) => f,
            None => return Ok(()), // function not compiled yet — skip
        };

        // Rename the original function to <name>__cpu_impl via GlobalValue API
        let cpu_impl_name = format!("{}__{}", original_name, "cpu_impl");
        cpu_fn.as_global_value().set_name(&cpu_impl_name);

        // Update our function registry so future calls to `original_name` go
        // through the new wrapper (inserted below).
        if let Some(old) = self.functions.remove(original_name) {
            // old FunctionValue is now under cpu_impl_name
            self.functions.insert(cpu_impl_name.clone(), old);
        }

        // Build the wrapper function with the same signature as the original.
        // We use the same parameter types (all i64 for simplicity — matches the
        // existing declare_function convention).
        let param_count = cpu_fn.get_type().get_param_types().len();
        let param_types: Vec<BasicMetadataTypeEnum<'ctx>> = (0..param_count)
            .map(|_| self.i64_type().into())
            .collect();
        let wrapper_type = self.i64_type().fn_type(&param_types, false);
        let wrapper = self.module.add_function(original_name, wrapper_type, None);
        self.functions.insert(original_name.to_string(), wrapper);

        let entry_bb  = self.context.append_basic_block(wrapper, "entry");
        let gpu_ok_bb = self.context.append_basic_block(wrapper, "gpu_ok");
        let cpu_bb    = self.context.append_basic_block(wrapper, "cpu_fallback");

        // ── entry block ────────────────────────────────────────────────────
        self.builder.position_at_end(entry_bb);

        // For CUDA dispatch we treat the first parameter as an f64 array pointer
        // (the DSL runtime passes arrays as i64-encoded heap pointers).
        // Allocate a single-element stack buffer for scalar @gpu functions.
        let f64_type  = self.context.f64_type();
        let i32_type  = self.i32_type();
        let i8_ptr    = self.i8_ptr_type();
        let f64_ptr_t = self.context.ptr_type(AddressSpace::default());

        // Allocate one-element in/out buffers on the stack
        let in_buf  = self.builder.build_alloca(f64_type, "cuda_in").unwrap();
        let out_buf = self.builder.build_alloca(f64_type, "cuda_out").unwrap();

        // If the function has at least one argument, store it as f64 in in_buf.
        if param_count > 0 {
            let arg0 = wrapper.get_nth_param(0).unwrap().into_int_value();
            // Bitcast i64 arg to f64 via intermediate alloca
            let tmp = self.builder.build_alloca(self.i64_type(), "arg_tmp").unwrap();
            self.builder.build_store(tmp, arg0).unwrap();
            let tmp_f64_ptr = self.builder.build_pointer_cast(
                tmp, f64_ptr_t, "tmp_f64_ptr"
            ).unwrap();
            let arg_f64 = self.builder.build_load(f64_type, tmp_f64_ptr, "arg_f64").unwrap();
            self.builder.build_store(in_buf, arg_f64).unwrap();
        }

        // PTX path global string constant (resolved at runtime by the binary)
        let ptx_path_str = self.builder
            .build_global_string_ptr(ptx_path_hint, "cuda_ptx_path")
            .unwrap();
        let kernel_name_str = self.builder
            .build_global_string_ptr(original_name, "cuda_kernel_name")
            .unwrap();

        let n_one = i32_type.const_int(1, false);

        // Call dsl_cuda_launch_f64
        let cuda_launch = self.module.get_function("dsl_cuda_launch_f64")
            .expect("dsl_cuda_launch_f64 not declared");

        let in_cast  = self.builder.build_pointer_cast(in_buf,  f64_ptr_t, "in_ptr").unwrap();
        let out_cast = self.builder.build_pointer_cast(out_buf, f64_ptr_t, "out_ptr").unwrap();

        let ptx_ptr  = self.builder.build_pointer_cast(
            ptx_path_str.as_pointer_value(), i8_ptr, "ptx_ptr"
        ).unwrap();
        let kname_ptr = self.builder.build_pointer_cast(
            kernel_name_str.as_pointer_value(), i8_ptr, "kname_ptr"
        ).unwrap();

        let rc = self.builder.build_call(
            cuda_launch,
            &[ptx_ptr.into(), kname_ptr.into(), in_cast.into(), out_cast.into(), n_one.into()],
            "cuda_rc",
        ).unwrap()
         .try_as_basic_value()
         .basic()
         .unwrap()
         .into_int_value();

        // Branch on success (rc == 0)
        let zero_i32 = i32_type.const_int(0, false);
        let ok = self.builder.build_int_compare(
            IntPredicate::EQ, rc, zero_i32, "cuda_ok"
        ).unwrap();
        self.builder.build_conditional_branch(ok, gpu_ok_bb, cpu_bb).unwrap();

        // ── gpu_ok block ───────────────────────────────────────────────────
        self.builder.position_at_end(gpu_ok_bb);
        // Load the f64 result from out_buf, reinterpret as i64 for return
        let out_f64 = self.builder.build_load(f64_type, out_buf, "out_f64")
            .unwrap()
            .into_float_value();
        let tmp_ret = self.builder.build_alloca(f64_type, "ret_tmp").unwrap();
        self.builder.build_store(tmp_ret, out_f64).unwrap();
        let ret_i64_ptr = self.builder.build_pointer_cast(
            tmp_ret, self.context.ptr_type(AddressSpace::default()), "ret_i64_ptr"
        ).unwrap();
        let gpu_ret = self.builder
            .build_load(self.i64_type(), ret_i64_ptr, "gpu_ret")
            .unwrap()
            .into_int_value();
        self.builder.build_return(Some(&gpu_ret)).unwrap();

        // ── cpu_fallback block ─────────────────────────────────────────────
        self.builder.position_at_end(cpu_bb);
        let cpu_impl_fn = self.module.get_function(&cpu_impl_name)
            .expect("cpu_impl function missing");
        // Forward all original arguments to the CPU implementation
        let fwd_args: Vec<BasicMetadataValueEnum<'ctx>> = (0..param_count)
            .map(|i| wrapper.get_nth_param(i as u32).unwrap().into())
            .collect();
        let cpu_ret = self.builder
            .build_call(cpu_impl_fn, &fwd_args, "cpu_ret")
            .unwrap()
            .try_as_basic_value()
            .basic()
            .unwrap()
            .into_int_value();
        self.builder.build_return(Some(&cpu_ret)).unwrap();

        Ok(())
    }

    /// Compile all @gpu-annotated functions to a `.ptx` file next to `output_path`.
    ///
    /// For example, if `output_path` is `./my_program`, the PTX file is written
    /// to `./my_program.ptx`.
    ///
    /// This is called automatically by `compile_to_binary()` when GPU kernels
    /// are present.  It is also callable standalone via `--emit-ptx`.
    pub fn compile_gpu_kernels(&self, output_path: &Path) -> CgResult<()> {
        let ptx = self.emit_ptx()?;
        let ptx_path = output_path.with_extension("ptx");
        std::fs::write(&ptx_path, &ptx)
            .map_err(|e| cg_err(format!("failed to write PTX file: {}", e)))?;
        println!(
            "GPU kernels compiled to: {} ({} kernel{})",
            ptx_path.display(),
            self.gpu_kernels.len(),
            if self.gpu_kernels.len() == 1 { "" } else { "s" }
        );
        println!(
            "  Kernels: {}",
            self.gpu_kernels.join(", ")
        );
        Ok(())
    }

    /// Check whether a CUDA-capable GPU is available at runtime.
    ///
    /// Tries `nvidia-smi` (Linux/Windows) and `system_profiler SPDisplaysDataType`
    /// (macOS).  Returns `true` if a CUDA device is found, `false` otherwise.
    /// This is a best-effort check; it is not required for PTX emission.
    pub fn gpu_available() -> bool {
        // Try nvidia-smi first (Linux, Windows, WSL)
        if let Ok(out) = std::process::Command::new("nvidia-smi")
            .arg("--query-gpu=name")
            .arg("--format=csv,noheader")
            .output()
        {
            if out.status.success() && !out.stdout.is_empty() {
                return true;
            }
        }
        // macOS: check system profiler for Metal/CUDA GPUs
        #[cfg(target_os = "macos")]
        {
            if let Ok(out) = std::process::Command::new("system_profiler")
                .arg("SPDisplaysDataType")
                .output()
            {
                let s = String::from_utf8_lossy(&out.stdout);
                if s.contains("NVIDIA") || s.contains("Metal") {
                    return true;
                }
            }
        }
        false
    }

    /// Find the CUDA launch shim source file, returning `None` if not found.
    ///
    /// Unlike the GC runtime, the CUDA shim is optional — if absent, `@gpu`
    /// functions still compile and run on the CPU (the host binary just won't
    /// contain the `dsl_cuda_launch_f64` symbol, and the linker will warn about
    /// the undefined reference from the dispatch wrapper).
    fn find_cuda_launch_runtime() -> Option<String> {
        let candidates = [
            "runtime/cuda_launch.c",
            "../runtime/cuda_launch.c",
        ];
        for c in &candidates {
            if Path::new(c).exists() {
                return Some(c.to_string());
            }
        }
        // Check relative to the executable
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let p = dir.join("../../runtime/cuda_launch.c");
                if p.exists() {
                    return Some(p.to_string_lossy().to_string());
                }
            }
        }
        None
    }

    /// Find the GC runtime source file, checking several possible locations
    fn find_gc_runtime() -> CgResult<String> {
        // Check relative to current working directory
        let candidates = [
            "runtime/gc.c",
            "../runtime/gc.c",
        ];
        for c in &candidates {
            if Path::new(c).exists() {
                return Ok(c.to_string());
            }
        }
        // Check relative to the executable
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let p = dir.join("../../runtime/gc.c");
                if p.exists() {
                    return Ok(p.to_string_lossy().to_string());
                }
            }
        }
        Err(cg_err("GC runtime (runtime/gc.c) not found. Ensure you are running from the project directory."))
    }
}

// ─── Tests ───────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::Lexer;
    use crate::parser::Parser;

    fn compile_and_get_ir(code: &str) -> String {
        let tokens = Lexer::new(code).tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();
        let context = Context::create();
        let mut compiler = Compiler::new(&context, "test");
        compiler.compile_program(&program.items).unwrap();
        compiler.verify().unwrap();
        compiler.print_ir()
    }

    fn compile_and_run(code: &str) -> String {
        let tokens = Lexer::new(code).tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();
        let context = Context::create();
        let mut compiler = Compiler::new(&context, "test");
        compiler.compile_program(&program.items).unwrap();
        compiler.verify().unwrap();

        // Write to temp file with unique name, compile, run
        let dir = std::env::temp_dir();
        let id = format!("{:?}_{}", std::thread::current().id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos());
        let bin_path = dir.join(format!("dsl_test_{}", id.replace("(", "").replace(")", "")));
        compiler.compile_to_binary(&bin_path).unwrap();

        let output = std::process::Command::new(&bin_path)
            .output()
            .expect("failed to run compiled binary");

        let _ = std::fs::remove_file(&bin_path);
        String::from_utf8(output.stdout).unwrap()
    }

    #[test]
    fn test_llvm_arithmetic() {
        let output = compile_and_run("show(1 + 2 * 3)");
        assert_eq!(output.trim(), "7");
    }

    #[test]
    fn test_llvm_float_arithmetic() {
        let output = compile_and_run("show(3.14 * 2.0)");
        assert_eq!(output.trim(), "6.28");
    }

    #[test]
    fn test_llvm_mixed_arithmetic() {
        let output = compile_and_run("show(5 + 2.5)");
        assert_eq!(output.trim(), "7.5");
    }

    #[test]
    fn test_llvm_variables() {
        let output = compile_and_run("let x = 10\nlet y = 20\nshow(x + y)");
        assert_eq!(output.trim(), "30");
    }

    #[test]
    fn test_llvm_mutable_variable() {
        let output = compile_and_run("let mut x = 1\nx = x + 1\nshow(x)");
        assert_eq!(output.trim(), "2");
    }

    #[test]
    fn test_llvm_if_else() {
        let output = compile_and_run("let x = 10\nif x > 5 { show(1) } else { show(0) }");
        assert_eq!(output.trim(), "1");
    }

    #[test]
    fn test_llvm_while_loop() {
        let output = compile_and_run(
            "let mut i = 0\nlet mut sum = 0\nwhile i < 5 { sum = sum + i\ni = i + 1 }\nshow(sum)"
        );
        assert_eq!(output.trim(), "10");
    }

    #[test]
    fn test_llvm_function() {
        let output = compile_and_run("fn add(a, b) { return a + b }\nshow(add(3, 4))");
        assert_eq!(output.trim(), "7");
    }

    #[test]
    fn test_llvm_recursion() {
        let output = compile_and_run(
            "fn factorial(n) {\n  if n <= 1 { return 1 }\n  return n * factorial(n - 1)\n}\nshow(factorial(5))"
        );
        assert_eq!(output.trim(), "120");
    }

    #[test]
    fn test_llvm_fibonacci() {
        let output = compile_and_run(
            "let mut a = 0\nlet mut b = 1\nlet mut i = 0\nwhile i < 10 {\n  show(a)\n  let temp = a + b\n  a = b\n  b = temp\n  i = i + 1\n}"
        );
        let lines: Vec<&str> = output.trim().lines().collect();
        assert_eq!(lines, vec!["0", "1", "1", "2", "3", "5", "8", "13", "21", "34"]);
    }

    #[test]
    fn test_llvm_boolean_ops() {
        let output = compile_and_run("show(true and false)\nshow(true or false)");
        let lines: Vec<&str> = output.trim().lines().collect();
        assert_eq!(lines, vec!["false", "true"]);
    }

    #[test]
    fn test_llvm_comparison() {
        let output = compile_and_run("show(3 > 2)\nshow(1 == 1)\nshow(5 != 5)");
        let lines: Vec<&str> = output.trim().lines().collect();
        assert_eq!(lines, vec!["true", "true", "false"]);
    }

    #[test]
    fn test_llvm_negation() {
        let output = compile_and_run("show(-42)\nshow(!true)");
        let lines: Vec<&str> = output.trim().lines().collect();
        assert_eq!(lines, vec!["-42", "false"]);
    }

    #[test]
    fn test_llvm_nested_if() {
        let output = compile_and_run(
            "let x = 15\nif x > 10 {\n  if x > 20 { show(3) } else { show(2) }\n} else { show(1) }"
        );
        assert_eq!(output.trim(), "2");
    }

    #[test]
    fn test_llvm_break_continue() {
        let output = compile_and_run(
            "let mut i = 0\nwhile i < 10 {\n  i = i + 1\n  if i == 3 { continue }\n  if i == 6 { break }\n  show(i)\n}"
        );
        let lines: Vec<&str> = output.trim().lines().collect();
        assert_eq!(lines, vec!["1", "2", "4", "5"]);
    }

    #[test]
    fn test_llvm_show_string() {
        let output = compile_and_run("show(\"hello world\")");
        assert_eq!(output.trim(), "hello world");
    }

    #[test]
    fn test_llvm_ir_generation() {
        let ir = compile_and_get_ir("show(42)");
        assert!(ir.contains("define i32 @main()"));
        assert!(ir.contains("@printf"));
    }

    #[test]
    fn test_llvm_multiple_functions() {
        let output = compile_and_run(
            "fn double(x) { return x * 2 }\nfn triple(x) { return x * 3 }\nshow(double(5) + triple(3))"
        );
        assert_eq!(output.trim(), "19");
    }

    #[test]
    fn test_llvm_for_loop() {
        let output = compile_and_run(
            "let mut sum = 0\nfor i in range(5) {\n  sum = sum + i\n}\nshow(sum)"
        );
        assert_eq!(output.trim(), "10");
    }

    #[test]
    fn test_llvm_for_loop_with_function() {
        let output = compile_and_run(
            "fn sum_to(n) {\n  let mut total = 0\n  for i in range(n) {\n    total = total + i\n  }\n  return total\n}\nshow(sum_to(10))"
        );
        assert_eq!(output.trim(), "45");
    }

    #[test]
    fn test_llvm_to_int() {
        let output = compile_and_run("show(to_int(3.7))");
        assert_eq!(output.trim(), "3");
    }

    #[test]
    fn test_llvm_to_float() {
        let output = compile_and_run("show(to_float(5))");
        assert_eq!(output.trim(), "5");
    }

    #[test]
    fn test_llvm_string_variable() {
        let output = compile_and_run("let name = \"Alice\"\nshow(name)");
        assert_eq!(output.trim(), "Alice");
    }

    #[test]
    fn test_llvm_string_concat() {
        let output = compile_and_run("let a = \"hello \"\nlet b = \"world\"\nshow(a + b)");
        assert_eq!(output.trim(), "hello world");
    }

    #[test]
    fn test_llvm_string_len() {
        let output = compile_and_run("show(len(\"hello\"))");
        assert_eq!(output.trim(), "5");
    }

    #[test]
    fn test_llvm_string_equality() {
        let output = compile_and_run("show(\"abc\" == \"abc\")\nshow(\"abc\" == \"xyz\")");
        assert_eq!(output.trim(), "true\nfalse");
    }

    #[test]
    fn test_llvm_string_inequality() {
        let output = compile_and_run("show(\"abc\" != \"xyz\")\nshow(\"abc\" != \"abc\")");
        assert_eq!(output.trim(), "true\nfalse");
    }

    #[test]
    fn test_llvm_string_mutable() {
        let output = compile_and_run("let mut s = \"hello\"\ns = s + \" world\"\nshow(s)");
        assert_eq!(output.trim(), "hello world");
    }

    #[test]
    fn test_llvm_string_indexing() {
        let output = compile_and_run("let s = \"hello\"\nshow(s[0])");
        assert_eq!(output.trim(), "h");
    }

    #[test]
    fn test_llvm_show_multiple_strings() {
        let output = compile_and_run("show(\"one\")\nshow(\"two\")\nshow(\"three\")");
        assert_eq!(output.trim(), "one\ntwo\nthree");
    }

    // ─── Array tests ─────────────────────────────────────────────────────

    #[test]
    fn test_llvm_array_literal() {
        let output = compile_and_run("let arr = [1, 2, 3]\nshow(arr)");
        assert_eq!(output.trim(), "[1, 2, 3]");
    }

    #[test]
    fn test_llvm_array_indexing() {
        let output = compile_and_run("let arr = [10, 20, 30]\nshow(arr[0])\nshow(arr[2])");
        assert_eq!(output.trim(), "10\n30");
    }

    #[test]
    fn test_llvm_array_len() {
        let output = compile_and_run("let arr = [1, 2, 3, 4, 5]\nshow(len(arr))");
        assert_eq!(output.trim(), "5");
    }

    #[test]
    fn test_llvm_array_concat() {
        let output = compile_and_run("let a = [1, 2]\nlet b = [3, 4]\nshow(a + b)");
        assert_eq!(output.trim(), "[1, 2, 3, 4]");
    }

    #[test]
    fn test_llvm_array_for_loop() {
        let output = compile_and_run("let mut sum = 0\nfor x in [10, 20, 30] {\n  sum = sum + x\n}\nshow(sum)");
        assert_eq!(output.trim(), "60");
    }

    #[test]
    fn test_llvm_array_variable() {
        let output = compile_and_run("let arr = [5, 10, 15]\nlet x = arr[1]\nshow(x + arr[2])");
        assert_eq!(output.trim(), "25");
    }

    #[test]
    fn test_llvm_array_empty() {
        let output = compile_and_run("let arr = []\nshow(len(arr))");
        assert_eq!(output.trim(), "0");
    }

    // ─── Pipeline tests ──────────────────────────────────────────────────

    #[test]
    fn test_llvm_pipeline_basic() {
        let output = compile_and_run("fn double(x) { return x * 2 }\nshow(5 |> double)");
        assert_eq!(output.trim(), "10");
    }

    #[test]
    fn test_llvm_pipeline_chain() {
        let output = compile_and_run("fn double(x) { return x * 2 }\nfn add_one(x) { return x + 1 }\nshow(3 |> double |> add_one)");
        assert_eq!(output.trim(), "7");
    }

    // ─── Match tests ─────────────────────────────────────────────────────

    #[test]
    fn test_llvm_match_int_literal() {
        let output = compile_and_run("let x = 2\nlet r = match x {\n  1 -> 10,\n  2 -> 20,\n  _ -> 0\n}\nshow(r)");
        assert_eq!(output.trim(), "20");
    }

    #[test]
    fn test_llvm_match_wildcard() {
        let output = compile_and_run("let x = 99\nlet r = match x {\n  1 -> 10,\n  _ -> 42\n}\nshow(r)");
        assert_eq!(output.trim(), "42");
    }

    #[test]
    fn test_llvm_match_variable_binding() {
        let output = compile_and_run("let x = 7\nlet r = match x {\n  1 -> 10,\n  n -> n * 2\n}\nshow(r)");
        assert_eq!(output.trim(), "14");
    }

    #[test]
    fn test_llvm_match_string() {
        let output = compile_and_run("let s = \"hello\"\nlet r = match s {\n  \"hi\" -> \"greeting\",\n  \"hello\" -> \"world\",\n  _ -> \"unknown\"\n}\nshow(r)");
        assert_eq!(output.trim(), "world");
    }

    // ─── Lambda tests ────────────────────────────────────────────────────

    #[test]
    fn test_llvm_lambda_basic() {
        let output = compile_and_run("let f = fn(x) { x * 2 }\nshow(f(5))");
        assert_eq!(output.trim(), "10");
    }

    #[test]
    fn test_llvm_lambda_pipeline() {
        let output = compile_and_run("let double = fn(x) { x * 2 }\nshow(5 |> double)");
        assert_eq!(output.trim(), "10");
    }

    #[test]
    fn test_llvm_lambda_stored_in_variable() {
        let output = compile_and_run("fn add_one(x) { return x + 1 }\nlet f = add_one\nshow(f(10))");
        assert_eq!(output.trim(), "11");
    }

    #[test]
    fn test_llvm_lambda_immediate_call() {
        let output = compile_and_run("show(fn(x) { x * 3 }(7))");
        assert_eq!(output.trim(), "21");
    }

    #[test]
    fn test_llvm_lambda_multi_param() {
        let output = compile_and_run("let add = fn(a, b) { a + b }\nshow(add(3, 4))");
        assert_eq!(output.trim(), "7");
    }

    // ─── Struct tests ────────────────────────────────────────────────────

    #[test]
    fn test_llvm_struct_basic() {
        let output = compile_and_run("struct Point { x: int, y: int }\nlet p = Point { x: 10, y: 20 }\nshow(p.x)\nshow(p.y)");
        assert_eq!(output.trim(), "10\n20");
    }

    #[test]
    fn test_llvm_struct_field_arithmetic() {
        let output = compile_and_run("struct Point { x: int, y: int }\nlet p = Point { x: 3, y: 4 }\nshow(p.x + p.y)");
        assert_eq!(output.trim(), "7");
    }

    #[test]
    fn test_llvm_struct_variable() {
        let output = compile_and_run("struct Pair { a: int, b: int }\nlet p = Pair { a: 5, b: 10 }\nlet sum = p.a + p.b\nshow(sum)");
        assert_eq!(output.trim(), "15");
    }

    #[test]
    fn test_llvm_struct_method_basic() {
        let output = compile_and_run("struct Point { x: int, y: int }\nimpl Point {\n  fn sum(self) {\n    return self.x + self.y\n  }\n}\nlet p = Point { x: 3, y: 4 }\nshow(p.sum())");
        assert_eq!(output.trim(), "7");
    }

    #[test]
    fn test_llvm_struct_method_with_args() {
        let output = compile_and_run("struct Rect { w: int, h: int }\nimpl Rect {\n  fn scale(self, factor) {\n    return self.w * self.h * factor\n  }\n}\nlet r = Rect { w: 3, h: 4 }\nshow(r.scale(2))");
        assert_eq!(output.trim(), "24");
    }

    #[test]
    fn test_llvm_struct_method_multiple() {
        let output = compile_and_run("struct Counter { val: int }\nimpl Counter {\n  fn get(self) {\n    return self.val\n  }\n  fn doubled(self) {\n    return self.val * 2\n  }\n}\nlet c = Counter { val: 5 }\nshow(c.get())\nshow(c.doubled())");
        assert_eq!(output.trim(), "5\n10");
    }

    // ─── Enum / ADT tests ───────────────────────────────────────────────

    #[test]
    fn test_llvm_enum_option_some() {
        let output = compile_and_run("let x = Option::Some(42)\nshow(x)");
        assert_eq!(output.trim(), "Option(42)");
    }

    #[test]
    fn test_llvm_enum_option_match() {
        let output = compile_and_run("let x = Option::Some(10)\nlet r = match x {\n  Some(v) -> v * 2,\n  None -> 0\n}\nshow(r)");
        assert_eq!(output.trim(), "20");
    }

    #[test]
    fn test_llvm_enum_option_none_match() {
        let output = compile_and_run("let x = Option::None\nlet r = match x {\n  Some(v) -> v,\n  None -> 99\n}\nshow(r)");
        assert_eq!(output.trim(), "99");
    }

    #[test]
    fn test_llvm_enum_custom() {
        let output = compile_and_run("enum Color {\n  Red,\n  Green,\n  Blue\n}\nlet c = Color::Red\nlet r = match c {\n  Red -> 1,\n  Green -> 2,\n  Blue -> 3\n}\nshow(r)");
        assert_eq!(output.trim(), "1");
    }

    #[test]
    fn test_llvm_enum_custom_with_data() {
        let output = compile_and_run("enum Shape {\n  Circle(int),\n  Square(int)\n}\nlet s = Shape::Circle(5)\nlet area = match s {\n  Circle(r) -> r * r,\n  Square(side) -> side * side\n}\nshow(area)");
        assert_eq!(output.trim(), "25");
    }

    // ─── Capturing closure tests ─────────────────────────────────────────

    #[test]
    fn test_llvm_closure_capture_simple() {
        let output = compile_and_run("let x = 10\nlet f = fn(y) { x + y }\nshow(f(5))");
        assert_eq!(output.trim(), "15");
    }

    #[test]
    fn test_llvm_closure_capture_multiple() {
        let output = compile_and_run("let a = 3\nlet b = 4\nlet f = fn(x) { a * x + b }\nshow(f(2))");
        assert_eq!(output.trim(), "10");
    }

    #[test]
    fn test_llvm_closure_capture_in_pipeline() {
        let output = compile_and_run("let factor = 3\nlet scale = fn(x) { x * factor }\nshow(7 |> scale)");
        assert_eq!(output.trim(), "21");
    }

    #[test]
    fn test_llvm_closure_adder_factory() {
        let output = compile_and_run("fn make_adder(n) {\n  return fn(x) { x + n }\n}\nlet add5 = make_adder(5)\nshow(add5(3))");
        assert_eq!(output.trim(), "8");
    }

    // ─── GC stress tests ─────────────────────────────────────────────────

    #[test]
    fn test_llvm_gc_string_loop() {
        // Create many strings in a loop — would leak without GC
        let output = compile_and_run("let mut i = 0\nwhile i < 100 {\n  let s = \"hello\" + \"world\"\n  i = i + 1\n}\nshow(i)");
        assert_eq!(output.trim(), "100");
    }

    #[test]
    fn test_llvm_gc_array_loop() {
        // Create many arrays in a loop — would leak without GC
        let output = compile_and_run("let mut i = 0\nwhile i < 100 {\n  let arr = [1, 2, 3, 4, 5]\n  i = i + 1\n}\nshow(i)");
        assert_eq!(output.trim(), "100");
    }

    #[test]
    fn test_llvm_gc_string_concat_stress() {
        // Repeated string concatenation
        let output = compile_and_run("let mut s = \"a\"\nlet mut i = 0\nwhile i < 50 {\n  s = s + \"b\"\n  i = i + 1\n}\nshow(len(s))");
        assert_eq!(output.trim(), "51");
    }

    #[test]
    fn test_llvm_gc_array_concat_stress() {
        // Repeated array concatenation
        let output = compile_and_run("let mut arr = [1]\nlet mut i = 0\nwhile i < 50 {\n  arr = arr + [2]\n  i = i + 1\n}\nshow(len(arr))");
        assert_eq!(output.trim(), "51");
    }

    // ─── GPU / CUDA dispatch wrapper tests ───────────────────────────────

    #[test]
    fn test_llvm_gpu_kernel_tracked() {
        // @gpu functions should be recorded in gpu_kernels
        let context = inkwell::context::Context::create();
        let mut compiler = Compiler::new(&context, "test_gpu");
        let src = "@gpu\nfn double(x) { return x * 2 }\ndouble(3)";
        let tokens = crate::lexer::Lexer::new(src).tokenize().unwrap();
        let program = crate::parser::Parser::new(tokens).parse_program().unwrap();
        compiler.compile_program(&program.items).unwrap();
        // The function should be tracked as a GPU kernel
        assert!(compiler.has_gpu_kernels());
        assert!(compiler.gpu_kernel_names().contains(&"double".to_string()));
    }

    #[test]
    fn test_llvm_gpu_cpu_dispatch_wrapper_generated() {
        // After compilation, a @gpu function should have both a __cpu_impl
        // variant and a public dispatch wrapper in the LLVM module.
        let context = inkwell::context::Context::create();
        let mut compiler = Compiler::new(&context, "test_gpu_dispatch");
        let src = "@gpu\nfn scale(x) { return x * 3 }\nscale(4)";
        let tokens = crate::lexer::Lexer::new(src).tokenize().unwrap();
        let program = crate::parser::Parser::new(tokens).parse_program().unwrap();
        compiler.compile_program(&program.items).unwrap();

        // The public wrapper "scale" should exist in the LLVM module
        assert!(compiler.module.get_function("scale").is_some(),
            "public dispatch wrapper 'scale' should exist in module");
        // The CPU implementation "scale__cpu_impl" should also exist
        assert!(compiler.module.get_function("scale__cpu_impl").is_some(),
            "'scale__cpu_impl' should exist in module");
    }

    #[test]
    fn test_llvm_gpu_fallback_cpu_result_correct() {
        // When CUDA is not available (always true in CI), @gpu functions should
        // produce the same result as a plain function via the CPU fallback path.
        let plain   = compile_and_run("fn double(x) { return x * 2 }\nshow(double(7))");
        let gpu_fn  = compile_and_run("@gpu\nfn double(x) { return x * 2 }\nshow(double(7))");
        assert_eq!(plain.trim(), gpu_fn.trim(),
            "@gpu function should produce correct result via CPU fallback");
    }

    #[test]
    fn test_llvm_gpu_multiple_kernels() {
        // Multiple @gpu functions should each get dispatch wrappers
        let src = "@gpu\nfn add_one(x) { return x + 1 }\n@gpu\nfn square(x) { return x * x }\nshow(add_one(4))\nshow(square(5))";
        let output = compile_and_run(src);
        let lines: Vec<&str> = output.trim().lines().collect();
        assert_eq!(lines[0], "5");
        assert_eq!(lines[1], "25");
    }

    #[test]
    fn test_llvm_gpu_annotation_does_not_break_non_gpu_fns() {
        // Non-@gpu functions in the same program must still work correctly
        let src = "@gpu\nfn gpu_fn(x) { return x + 10 }\nfn cpu_fn(x) { return x * 2 }\nshow(cpu_fn(3))\nshow(gpu_fn(5))";
        let output = compile_and_run(src);
        let lines: Vec<&str> = output.trim().lines().collect();
        assert_eq!(lines[0], "6");
        assert_eq!(lines[1], "15");
    }
}
