// Semantic analysis pass — runs between parsing and evaluation/codegen.
//
// Checks performed:
// 1. Name resolution: every identifier reference resolves to a declaration
// 2. Scope checking: variables used within their defined scope
// 3. Mutability checking: only `let mut` bindings can be reassigned
// 4. Break/continue only inside loops
// 5. Duplicate declarations in same scope
// 6. Function arity at known call sites

use crate::ast::*;
use crate::lexer::Span;
use std::collections::{HashMap, HashSet};

// ─── Errors ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct SemaError {
    pub message: String,
    pub span: Span,
    #[allow(dead_code)]
    pub kind: ErrorKind,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum ErrorKind {
    UndefinedVariable,
    UndefinedFunction,
    DuplicateDeclaration,
    ImmutableAssignment,
    BreakOutsideLoop,
    ContinueOutsideLoop,
    ReturnOutsideFunction,
    ArityMismatch,
    InvalidAnnotation,
}

impl std::fmt::Display for SemaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Error at {}:{}: {}", self.span.line, self.span.col, self.message)
    }
}

impl std::error::Error for SemaError {}

// ─── Symbol table ───────────────────────────────────────────────────────

#[derive(Debug, Clone)]
struct Symbol {
    mutable: bool,
    kind: SymbolKind,
}

#[derive(Debug, Clone)]
enum SymbolKind {
    Variable,
    Function { arity: usize },
    Builtin { arity: Option<usize> }, // None = variadic
    Type,
}

struct Scope {
    symbols: HashMap<String, Symbol>,
}

impl Scope {
    fn new() -> Self {
        Scope { symbols: HashMap::new() }
    }
}

// ─── Analyzer ───────────────────────────────────────────────────────────

pub struct Analyzer {
    scopes: Vec<Scope>,
    errors: Vec<SemaError>,
    in_loop: usize,    // nesting depth of loops
    in_function: bool,
    /// trait_name → required method names
    pub trait_methods: HashMap<String, Vec<String>>,
    /// struct_name → [trait names implemented]
    pub impl_traits: HashMap<String, Vec<String>>,
}

/// Built-in traits that can be derived without a user declaration
const BUILTIN_DERIVABLE: &[&str] = &[
    "Display", "Eq", "Clone", "Debug", "Hash", "Default",
    "PartialEq", "PartialOrd", "Ord", "Copy",
];

impl Analyzer {
    pub fn new() -> Self {
        let mut analyzer = Self {
            scopes: vec![Scope::new()],
            errors: Vec::new(),
            in_loop: 0,
            in_function: false,
            trait_methods: HashMap::new(),
            impl_traits: HashMap::new(),
        };
        analyzer.register_builtins();
        analyzer
    }

    fn register_builtins(&mut self) {
        let builtins = vec![
            ("show", Some(1)),     // variadic-ish but at least 1
            ("panic", None),       // 0 or more args
            ("assert", None),      // 1 or 2 args
            ("assert_eq", None),   // 2 or 3 args
            ("len", Some(1)),
            ("push", Some(2)),
            ("range", None),       // 1 or 2 args
            ("type_of", Some(1)),
            ("to_string", Some(1)),
            ("to_int", Some(1)),
            ("to_float", Some(1)),
            ("input", None),       // 0 or 1 args
            ("map", Some(2)),
            ("filter", Some(2)),
            ("reduce", Some(3)),
            ("unwrap", Some(1)),
            ("is_some", Some(1)),
            ("is_ok", Some(1)),
            // Tensor builtins
            ("tensor", None),           // 1 or 2 args: tensor(data) or tensor(data, shape)
            ("zeros", Some(1)),
            ("ones", Some(1)),
            ("tensor_shape", Some(1)),
            ("reshape", Some(2)),
            ("transpose", Some(1)),
            ("matmul", Some(2)),
            ("arange", Some(1)),
            ("linspace", Some(3)),
            ("sum", Some(1)),
            ("mean", Some(1)),
            ("max_val", Some(1)),
            ("min_val", Some(1)),
            ("flatten", Some(1)),
            ("eye", Some(1)),
            ("dot", Some(2)),
            // core.stats builtins
            ("std_dev", Some(1)),
            ("variance", Some(1)),
            // core.plot builtins
            ("plot_line",    Some(2)),
            ("plot_bar",     Some(3)),
            ("plot_scatter", Some(3)),
            ("plot_hist",    Some(3)),
            ("plot_save",    Some(1)),
            ("plot_show",    Some(0)),
            // core.parallel builtins
            ("parallel_map",    Some(2)),
            ("parallel_reduce", Some(3)),
            ("pfor",            Some(2)),
            ("num_threads",     Some(0)),
            // core.data builtins
            ("read_csv",   Some(1)),
            ("read_json",  Some(1)),
            ("read_excel", Some(1)),
            ("write_csv",  Some(2)),
            ("write_json", Some(2)),
            ("df_shape",   Some(1)),
            ("df_column",  Some(2)),
            ("df_head",    Some(2)),
            // core.nn builtins
            ("relu",              Some(1)),
            ("leaky_relu",        Some(2)),
            ("sigmoid",           Some(1)),
            ("tanh_act",          Some(1)),
            ("softmax",           Some(1)),
            ("linear",            Some(3)),  // (input, weight, bias) -> tensor
            ("mse_loss",          Some(2)),  // (predictions, targets) -> float
            ("cross_entropy",     Some(2)),  // (logits, targets) -> float
            ("dropout",           Some(2)),  // (tensor, rate) -> tensor
            ("batch_norm",        Some(1)),  // (tensor) -> tensor
            // core.optim builtins
            ("sgd_step",          Some(3)),  // (param, grad, lr) -> tensor
            ("adam_init",         Some(1)),  // (param) -> [m, v, t]  (adam state)
            ("adam_step",         Some(5)),  // (param, grad, state, lr, beta1?, beta2?) -> [param, state]
            ("clip_grad",         Some(2)),  // (grad, max_norm) -> tensor
            ("l2_reg",            Some(2)),  // (param, lambda) -> float  (L2 penalty)
            // core.math builtins
            ("floor",       Some(1)),
            ("ceil",        Some(1)),
            ("sqrt",        Some(1)),
            ("cbrt",        Some(1)),
            ("pow_f",       Some(2)),
            ("abs_f",       Some(1)),
            ("sin",         Some(1)),
            ("cos",         Some(1)),
            ("tan",         Some(1)),
            ("asin",        Some(1)),
            ("acos",        Some(1)),
            ("atan",        Some(1)),
            ("atan2",       Some(2)),
            ("log",         Some(1)),
            ("log2",        Some(1)),
            ("log10",       Some(1)),
            ("exp",         Some(1)),
            ("gcd",         Some(2)),
            ("lcm",         Some(2)),
            ("factorial_i", Some(1)),
            ("degrees",     Some(1)),
            ("radians",     Some(1)),
            ("clamp",       Some(3)),
            ("sign",        Some(1)),
            ("hypot",       Some(2)),
            ("round_to",    Some(2)),
            ("isnan",       Some(1)),
            ("isinf",       Some(1)),
            ("pi",          Some(0)),
            ("e_const",     Some(0)),
            ("inf_const",   Some(0)),
            ("tau",         Some(0)),
            // core.string builtins
            ("str_split",       Some(2)),
            ("str_join",        Some(2)),
            ("str_strip",       Some(1)),
            ("str_lstrip",      Some(1)),
            ("str_rstrip",      Some(1)),
            ("str_upper",       Some(1)),
            ("str_lower",       Some(1)),
            ("str_capitalize",  Some(1)),
            ("str_replace",     Some(3)),
            ("str_find",        Some(2)),
            ("str_contains",    Some(2)),
            ("str_startswith",  Some(2)),
            ("str_endswith",    Some(2)),
            ("str_count",       Some(2)),
            ("str_repeat",      Some(2)),
            ("str_pad_left",    Some(3)),
            ("str_pad_right",   Some(3)),
            ("str_reverse",     Some(1)),
            ("str_is_numeric",  Some(1)),
            ("str_is_alpha",    Some(1)),
            ("str_trim_to",     Some(2)),
            ("str_chars",       Some(1)),
            ("str_words",       Some(1)),
            ("str_lines",       Some(1)),
            ("str_to_bytes",    Some(1)),
            ("str_from_bytes",  Some(1)),
            // core.datetime builtins
            ("dt_now",            Some(0)),
            ("dt_today",          Some(0)),
            ("dt_parse",          Some(1)),
            ("dt_format",         Some(2)),
            ("dt_diff_days",      Some(2)),
            ("dt_diff_secs",      Some(2)),
            ("dt_add_days",       Some(2)),
            ("dt_sub_days",       Some(2)),
            ("dt_add_hours",      Some(2)),
            ("dt_sub_hours",      Some(2)),
            ("dt_timestamp",      Some(1)),
            ("dt_from_timestamp", Some(1)),
            ("dt_year",           Some(1)),
            ("dt_month",          Some(1)),
            ("dt_day",            Some(1)),
            ("dt_hour",           Some(1)),
            ("dt_minute",         Some(1)),
            ("dt_second",         Some(1)),
            ("dt_weekday",        Some(1)),
            ("dt_is_leap_year",   Some(1)),
            ("dt_days_in_month",  Some(2)),
            // core.collections builtins
            ("counter",        Some(1)),
            ("group_by",       Some(2)),
            ("zip_arrays",     Some(2)),
            ("unzip",          Some(1)),
            ("flatten_deep",   Some(1)),
            ("unique",         Some(1)),
            ("chunk",          Some(2)),
            ("windows",        Some(2)),
            ("take",           Some(2)),
            ("drop_n",         Some(2)),
            ("take_while",     Some(2)),
            ("drop_while",     Some(2)),
            ("partition",      Some(2)),
            ("frequency",      Some(1)),
            ("sorted_by_key",  Some(2)),
            ("min_by",         Some(2)),
            ("max_by",         Some(2)),
            ("enumerate_array",Some(1)),
            ("interleave",     Some(2)),
            ("dict_new",       Some(0)),
            ("dict_get",       Some(2)),
            ("dict_set",       Some(3)),
            ("dict_keys",      Some(1)),
            ("dict_values",    Some(1)),
            ("dict_has",       Some(2)),
            // core.random
            ("random_seed",             Some(1)),
            ("random_uniform",          Some(2)),
            ("random_int",              Some(2)),
            ("random_normal",           Some(2)),
            ("random_exponential",      Some(1)),
            ("random_bernoulli",        Some(1)),
            ("random_choice",           None),   // 2 or 3 args
            ("random_shuffle",          Some(1)),
            ("random_uniform_tensor",   Some(3)),
            ("random_normal_tensor",    Some(3)),
            // core.io
            ("file_read",     Some(1)),
            ("file_write",    Some(2)),
            ("file_append",   Some(2)),
            ("file_exists",   Some(1)),
            ("file_delete",   Some(1)),
            ("file_size",     Some(1)),
            ("path_join",     None),     // variadic
            ("path_dirname",  Some(1)),
            ("path_basename", Some(1)),
            ("path_stem",     Some(1)),
            ("path_ext",      Some(1)),
            ("path_is_file",  Some(1)),
            ("path_is_dir",   Some(1)),
            ("path_abs",      Some(1)),
            ("dir_create",    Some(1)),
            ("dir_list",      Some(1)),
            ("dir_walk",      Some(1)),
            ("env_get",       Some(1)),
            ("env_set",       Some(2)),
            ("env_home",      Some(0)),
            ("env_cwd",       Some(0)),
            // core.stats advanced
            ("median",          Some(1)),
            ("percentile",      Some(2)),
            ("iqr",             Some(1)),
            ("mode_val",        Some(1)),
            ("skewness",        Some(1)),
            ("kurtosis",        Some(1)),
            ("correlation",     Some(2)),
            ("covariance",      Some(2)),
            ("ttest_1samp",     Some(2)),
            ("ttest_ind",       Some(2)),
            ("bootstrap_ci",    Some(3)),
            // core.regex
            ("regex_match",       Some(2)),
            ("regex_search",      Some(2)),
            ("regex_find_all",    Some(2)),
            ("regex_groups",      Some(2)),
            ("regex_replace",     Some(3)),
            ("regex_replace_all", Some(3)),
            ("regex_split",       Some(2)),
            // core.crypto
            ("sha256",         Some(1)),
            ("sha512",         Some(1)),
            ("md5",            Some(1)),
            ("base64_encode",  Some(1)),
            ("base64_decode",  Some(1)),
            ("hex_encode",     Some(1)),
            ("hex_decode",     Some(1)),
            ("uuid_v4",        Some(0)),
            // core.linalg extended (v1.6.0)
            ("lu_decomp",       Some(1)),
            ("qr_decomp",       Some(1)),
            ("svd",             Some(1)),
            ("solve",           Some(2)),
            ("det",             Some(1)),
            ("inv",             Some(1)),
            ("norm",            Some(1)),
            ("norm_fro",        Some(1)),
            ("eig_symmetric",   Some(1)),
            // core.signal (v1.6.0)
            ("fft",             Some(1)),
            ("ifft",            Some(1)),
            ("fft_magnitude",   Some(1)),
            ("fft_freqs",       Some(2)),
            ("convolve",        Some(2)),
            ("correlate",       Some(2)),
            ("window_hann",     Some(1)),
            ("window_hamming",  Some(1)),
            ("window_blackman", Some(1)),
            ("spectrogram",     None),    // 1-3 args
            // core.graph (v1.6.0)
            ("graph_new",                Some(0)),
            ("graph_add_node",           Some(2)),
            ("graph_add_edge",           Some(3)),
            ("graph_neighbors",          Some(2)),
            ("graph_nodes",              Some(1)),
            ("graph_edges",              Some(1)),
            ("graph_bfs",                Some(2)),
            ("graph_dfs",                Some(2)),
            ("graph_shortest_path",      Some(3)),
            ("graph_topo_sort",          Some(1)),
            ("graph_connected_components", Some(1)),
            ("graph_page_rank",          None),    // 1-2 args
            ("graph_has_node",           Some(2)),
            ("graph_has_edge",           Some(3)),
            ("graph_node_count",         Some(1)),
            ("graph_edge_count",         Some(1)),
            // core.text
            ("text_tokenize",           Some(1)),
            ("text_tokenize_sentences", Some(1)),
            ("text_normalize",          Some(1)),
            ("text_remove_stopwords",   None),   // 1 or 2 args
            ("text_stem",               Some(1)),
            ("text_ngrams",             Some(2)),
            ("text_bag_of_words",       Some(1)),
            ("text_tfidf",              Some(1)),
            ("text_edit_distance",      Some(2)),
            ("text_cosine_similarity",  Some(2)),
            ("text_jaccard",            Some(2)),
            // core.interp (v1.7.0)
            ("interp_linear",       Some(3)),
            ("interp_linear_arr",   Some(3)),
            ("interp_nearest",      Some(3)),
            ("interp_cubic",        Some(3)),
            ("interp_cubic_arr",    Some(3)),
            ("interp_bilinear",     Some(10)),
            ("interp_extrapolate",  Some(3)),
            ("interp_resample",     Some(2)),
            ("interp_grid_1d",      Some(3)),
            ("interp_clamp",        Some(3)),
            ("interp_lerp",         Some(3)),
            ("interp_smoothstep",   Some(3)),
            // core.sparse (v1.7.0)
            ("sparse_new",          Some(2)),
            ("sparse_set",          Some(4)),
            ("sparse_get",          Some(3)),
            ("sparse_to_dense",     Some(1)),
            ("sparse_from_dense",   Some(1)),
            ("sparse_add",          Some(2)),
            ("sparse_scale",        Some(2)),
            ("sparse_nnz",          Some(1)),
            ("sparse_rows",         Some(1)),
            ("sparse_cols",         Some(1)),
            ("sparse_row_slice",    Some(2)),
            ("sparse_col_slice",    Some(2)),
            ("sparse_transpose",    Some(1)),
            ("sparse_matmul_dense", Some(2)),
            // core.color (v1.7.0)
            ("color_rgb_to_hsv",        Some(3)),
            ("color_hsv_to_rgb",        Some(3)),
            ("color_rgb_to_gray",       Some(3)),
            ("color_rgb_to_lab",        Some(3)),
            ("color_lab_to_rgb",        Some(3)),
            ("color_normalize",         Some(1)),
            ("color_denormalize",       Some(1)),
            ("color_invert",            Some(1)),
            ("color_brightness",        Some(2)),
            ("color_contrast",          Some(2)),
            ("color_grayscale_tensor",  Some(1)),
            ("color_hex_to_rgb",        Some(1)),
            ("color_rgb_to_hex",        Some(3)),
            ("color_blend",             Some(3)),
        ];
        for (name, arity) in builtins {
            self.define(name.to_string(), Symbol {
                mutable: false,
                kind: SymbolKind::Builtin { arity },
            });
        }
    }

    pub fn analyze(&mut self, program: &Program) -> Result<(), Vec<SemaError>> {
        for item in &program.items {
            self.analyze_item(item);
        }
        if self.errors.is_empty() {
            Ok(())
        } else {
            Err(self.errors.clone())
        }
    }

    fn analyze_item(&mut self, item: &Item) {
        match item {
            Item::Function(f) => self.analyze_fn_decl(f, true),
            Item::Statement(stmt) => self.analyze_stmt(stmt),
            Item::Struct(s) => {
                self.define(s.name.clone(), Symbol {
                    mutable: false,
                    kind: SymbolKind::Type,
                });
                // Validate @derive traits
                for dt in &s.derive_traits {
                    let is_builtin = BUILTIN_DERIVABLE.contains(&dt.as_str());
                    let is_user_defined = self.trait_methods.contains_key(dt);
                    if !is_builtin && !is_user_defined {
                        self.errors.push(SemaError {
                            message: format!("@derive: unknown trait '{}'; built-in derivable traits: Display, Eq, Clone, Debug, Hash, Default, PartialEq, PartialOrd, Ord, Copy", dt),
                            span: s.span.clone(),
                            kind: ErrorKind::InvalidAnnotation,
                        });
                    }
                }
            }
            Item::Enum(e) => {
                self.define(e.name.clone(), Symbol {
                    mutable: false,
                    kind: SymbolKind::Type,
                });
                for variant in &e.variants {
                    self.define(variant.name.clone(), Symbol {
                        mutable: false,
                        kind: SymbolKind::Function { arity: variant.fields.len() },
                    });
                }
            }
            Item::Trait(t) => {
                self.define(t.name.clone(), Symbol {
                    mutable: false,
                    kind: SymbolKind::Type,
                });
                // Store required method names for conformance checking
                let method_names: Vec<String> = t.methods.iter().map(|m| m.name.clone()).collect();
                self.trait_methods.insert(t.name.clone(), method_names);
                // Analyze method bodies
                for method in &t.methods {
                    self.analyze_fn_decl(method, false);
                }
            }
            Item::Impl(imp) => {
                for method in &imp.methods {
                    self.analyze_fn_decl(method, false);
                }
                // If this is a trait impl, check conformance
                if let Some(ref trait_name) = imp.trait_name {
                    if let Some(required) = self.trait_methods.get(trait_name).cloned() {
                        let provided: HashSet<&str> = imp.methods.iter().map(|m| m.name.as_str()).collect();
                        for req in &required {
                            if !provided.contains(req.as_str()) {
                                self.errors.push(SemaError {
                                    message: format!(
                                        "type '{}' implements trait '{}' but is missing method '{}'",
                                        imp.target, trait_name, req
                                    ),
                                    span: imp.span.clone(),
                                    kind: ErrorKind::InvalidAnnotation,
                                });
                            }
                        }
                    }
                    // Track which traits are implemented by which struct
                    self.impl_traits.entry(imp.target.clone())
                        .or_insert_with(Vec::new)
                        .push(trait_name.clone());
                }
            }
            Item::Import { .. } => {
                // Imports are resolved at runtime, skip in sema
            }
        }
    }

    fn analyze_fn_decl(&mut self, f: &FnDecl, define_name: bool) {
        // Validate annotations
        for ann in &f.annotations {
            match ann {
                crate::ast::Annotation::Gpu => {
                    // @gpu: function must take at least one tensor parameter
                    // (best-effort check — type info not yet available at sema stage)
                }
                crate::ast::Annotation::Simd | crate::ast::Annotation::SimdWidth(_) => {
                    // @simd: valid on any function — hint only
                }
                crate::ast::Annotation::Derive(_) => {
                    // @derive is only valid on structs, not functions
                    // We allow it silently here to avoid confusing errors when
                    // the annotation is on a struct (parse_item passes to struct only).
                }
                crate::ast::Annotation::Unknown(name) => {
                    self.errors.push(crate::sema::SemaError {
                        message: format!("unknown annotation '@{}'; known annotations: @gpu, @simd, @simd(width=N), @derive(...)", name),
                        span: f.span.clone(),
                        kind: ErrorKind::InvalidAnnotation,
                    });
                }
            }
        }

        if define_name {
            // Define function name in current scope (before body for recursion)
            self.define(f.name.clone(), Symbol {
                mutable: false,
                kind: SymbolKind::Function { arity: f.params.len() },
            });
        }

        let was_in_function = self.in_function;
        self.in_function = true;

        self.push_scope();

        // Define parameters
        for param in &f.params {
            self.define(param.name.clone(), Symbol {
                mutable: false,
                kind: SymbolKind::Variable,
            });
        }

        // Analyze body
        self.analyze_block(&f.body);

        self.pop_scope();
        self.in_function = was_in_function;
    }

    fn analyze_stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Let { name, mutable, value, span, .. } => {
                // Analyze the value first (before defining the name)
                self.analyze_expr(value);

                // Check for duplicate in current scope (allow shadowing builtins)
                if let Some(existing) = self.current_scope().symbols.get(name) {
                    let is_builtin = matches!(existing.kind, SymbolKind::Builtin { .. });
                    if !is_builtin {
                        self.error(SemaError {
                            message: format!("'{}' is already defined in this scope", name),
                            span: span.clone(),
                            kind: ErrorKind::DuplicateDeclaration,
                        });
                    }
                }

                // Check if it's a function definition (lambda)
                let kind = if let Expr::Lambda { params, .. } = value {
                    SymbolKind::Function { arity: params.len() }
                } else {
                    SymbolKind::Variable
                };

                self.define(name.clone(), Symbol { mutable: *mutable, kind });
            }

            Stmt::Expr(expr) => self.analyze_expr(expr),

            Stmt::Return { value, span, .. } => {
                if !self.in_function {
                    self.error(SemaError {
                        message: "'return' outside of function".into(),
                        span: span.clone(),
                        kind: ErrorKind::ReturnOutsideFunction,
                    });
                }
                if let Some(expr) = value {
                    self.analyze_expr(expr);
                }
            }

            Stmt::While { condition, body, .. } => {
                self.analyze_expr(condition);
                self.in_loop += 1;
                self.analyze_block(body);
                self.in_loop -= 1;
            }

            Stmt::For { var, iter, body, .. } => {
                self.analyze_expr(iter);
                self.in_loop += 1;
                self.push_scope();
                self.define(var.clone(), Symbol {
                    mutable: true, // loop variable is implicitly mutable
                    kind: SymbolKind::Variable,
                });
                self.analyze_block(body);
                self.pop_scope();
                self.in_loop -= 1;
            }

            Stmt::Break(span) => {
                if self.in_loop == 0 {
                    self.error(SemaError {
                        message: "'break' outside of loop".into(),
                        span: span.clone(),
                        kind: ErrorKind::BreakOutsideLoop,
                    });
                }
            }

            Stmt::Continue(span) => {
                if self.in_loop == 0 {
                    self.error(SemaError {
                        message: "'continue' outside of loop".into(),
                        span: span.clone(),
                        kind: ErrorKind::ContinueOutsideLoop,
                    });
                }
            }

            Stmt::LetPattern { pattern, value, mutable, .. } => {
                self.analyze_expr(value);
                self.bind_pattern_names_mut(pattern, *mutable);
            }
        }
    }

    fn analyze_expr(&mut self, expr: &Expr) {
        match expr {
            Expr::IntLiteral(_, _) | Expr::FloatLiteral(_, _)
            | Expr::StringLiteral(_, _) | Expr::BoolLiteral(_, _) => {}

            Expr::Ident(name, span) => {
                if self.resolve(name).is_none() {
                    let mut msg = format!("undefined variable '{}'", name);
                    if let Some(suggestion) = self.suggest_name(name) {
                        msg.push_str(&format!(". Did you mean '{}'?", suggestion));
                    }
                    self.error(SemaError {
                        message: msg,
                        span: span.clone(),
                        kind: ErrorKind::UndefinedVariable,
                    });
                }
            }

            Expr::Array(elems, _) => {
                for e in elems {
                    self.analyze_expr(e);
                }
            }

            Expr::Binary { left, right, .. } => {
                self.analyze_expr(left);
                self.analyze_expr(right);
            }

            Expr::Unary { operand, .. } => {
                self.analyze_expr(operand);
            }

            Expr::If { condition, then_block, else_block, .. } => {
                self.analyze_expr(condition);
                self.push_scope();
                self.analyze_block(then_block);
                self.pop_scope();
                if let Some(else_b) = else_block {
                    self.push_scope();
                    self.analyze_block(else_b);
                    self.pop_scope();
                }
            }

            Expr::Match { expr, arms, span } => {
                self.analyze_expr(expr);
                let has_catch_all = arms.iter().any(|arm| {
                    matches!(arm.pattern, Pattern::Wildcard(_) | Pattern::Ident(_, _))
                        && arm.guard.is_none()
                });
                if !has_catch_all {
                    // Emit warning as a non-fatal note (printed to stderr)
                    eprintln!(
                        "warning at {}:{}: match may not be exhaustive — add a wildcard `_` arm",
                        span.line, span.col
                    );
                }
                for arm in arms {
                    self.push_scope();
                    self.bind_pattern_names(&arm.pattern);
                    if let Some(guard) = &arm.guard {
                        self.analyze_expr(guard);
                    }
                    self.analyze_expr(&arm.body);
                    self.pop_scope();
                }
            }

            Expr::Call { callee, args, named_args, span } => {
                self.analyze_expr(callee);
                for arg in args {
                    self.analyze_expr(arg);
                }
                for (_, val_expr) in named_args {
                    self.analyze_expr(val_expr);
                }

                // Arity check: count positional + named args together
                let effective_arg_count = args.len() + named_args.len();
                if let Expr::Ident(name, _) = callee.as_ref() {
                    if let Some(sym) = self.resolve(name) {
                        match &sym.kind {
                            SymbolKind::Function { arity } => {
                                if effective_arg_count != *arity {
                                    let hint = arity_hint(*arity, effective_arg_count);
                                    self.error(SemaError {
                                        message: format!(
                                            "'{}' expects {} argument{}, got {}{}",
                                            name, arity, if *arity == 1 { "" } else { "s" },
                                            effective_arg_count, hint
                                        ),
                                        span: span.clone(),
                                        kind: ErrorKind::ArityMismatch,
                                    });
                                }
                            }
                            SymbolKind::Builtin { arity: Some(arity) } => {
                                // show(), panic(), assert(), assert_eq() are variadic
                                let variadic = ["show", "panic", "assert", "assert_eq"];
                                if !variadic.contains(&name.as_str()) && effective_arg_count != *arity {
                                    let hint = arity_hint(*arity, effective_arg_count);
                                    self.error(SemaError {
                                        message: format!(
                                            "'{}' expects {} argument{}, got {}{}",
                                            name, arity, if *arity == 1 { "" } else { "s" },
                                            effective_arg_count, hint
                                        ),
                                        span: span.clone(),
                                        kind: ErrorKind::ArityMismatch,
                                    });
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }

            Expr::Lambda { params, body, .. } => {
                self.push_scope();
                for param in params {
                    self.define(param.name.clone(), Symbol {
                        mutable: false,
                        kind: SymbolKind::Variable,
                    });
                }
                self.analyze_expr(body);
                self.pop_scope();
            }

            Expr::FieldAccess { object, .. } => {
                self.analyze_expr(object);
            }

            Expr::MethodCall { object, args, named_args, .. } => {
                self.analyze_expr(object);
                for arg in args {
                    self.analyze_expr(arg);
                }
                for (_, val_expr) in named_args {
                    self.analyze_expr(val_expr);
                }
            }

            Expr::Index { object, index, .. } => {
                self.analyze_expr(object);
                self.analyze_expr(index);
            }

            Expr::Pipeline { left, right, .. } => {
                self.analyze_expr(left);
                self.analyze_expr(right);
            }

            Expr::Assign { target, value, span } => {
                self.analyze_expr(value);
                match target.as_ref() {
                    Expr::Ident(name, _) => {
                        match self.resolve(name) {
                            None => {
                                let mut msg = format!("undefined variable '{}'", name);
                                if let Some(suggestion) = self.suggest_name(name) {
                                    msg.push_str(&format!(". Did you mean '{}'?", suggestion));
                                }
                                self.error(SemaError {
                                    message: msg,
                                    span: span.clone(),
                                    kind: ErrorKind::UndefinedVariable,
                                });
                            }
                            Some(sym) if !sym.mutable => {
                                self.error(SemaError {
                                    message: format!("cannot assign to immutable variable '{}' (use 'let mut')", name),
                                    span: span.clone(),
                                    kind: ErrorKind::ImmutableAssignment,
                                });
                            }
                            _ => {}
                        }
                    }
                    Expr::Index { object, index, .. } => {
                        self.analyze_expr(object);
                        self.analyze_expr(index);
                    }
                    _ => {
                        self.error(SemaError {
                            message: "invalid assignment target".into(),
                            span: span.clone(),
                            kind: ErrorKind::ImmutableAssignment,
                        });
                    }
                }
            }

            Expr::StructLiteral { fields, .. } => {
                for (_, expr) in fields {
                    self.analyze_expr(expr);
                }
            }

            Expr::EnumVariant { args, .. } => {
                for arg in args {
                    self.analyze_expr(arg);
                }
            }

            Expr::Block(block) => {
                self.push_scope();
                self.analyze_block(block);
                self.pop_scope();
            }
            Expr::Grad { func, point, .. } => {
                self.analyze_expr(func);
                self.analyze_expr(point);
            }
            Expr::TensorIndex { object, axes, .. } => {
                self.analyze_expr(object);
                for axis in axes {
                    match axis {
                        IndexArg::Index(e) => self.analyze_expr(e),
                        IndexArg::Slice { start, stop, step } => {
                            if let Some(e) = start { self.analyze_expr(e); }
                            if let Some(e) = stop  { self.analyze_expr(e); }
                            if let Some(e) = step  { self.analyze_expr(e); }
                        }
                    }
                }
            }

            Expr::StringInterpolation { parts, .. } => {
                for part in parts {
                    if let crate::ast::InterpolationPart::Expr(e) = part {
                        self.analyze_expr(e);
                    }
                }
            }

            Expr::Try { expr, .. } => {
                self.analyze_expr(expr);
            }
        }
    }

    fn analyze_block(&mut self, block: &Block) {
        for stmt in &block.stmts {
            self.analyze_stmt(stmt);
        }
    }

    fn bind_pattern_names(&mut self, pattern: &Pattern) {
        self.bind_pattern_names_mut(pattern, false);
    }

    fn bind_pattern_names_mut(&mut self, pattern: &Pattern, mutable: bool) {
        match pattern {
            Pattern::Ident(name, _) => {
                self.define(name.clone(), Symbol {
                    mutable,
                    kind: SymbolKind::Variable,
                });
            }
            Pattern::Constructor { fields, .. } => {
                for p in fields {
                    self.bind_pattern_names_mut(p, mutable);
                }
            }
            Pattern::Struct { fields, .. } => {
                for (_, sub_pat) in fields {
                    self.bind_pattern_names_mut(sub_pat, mutable);
                }
            }
            Pattern::Or(left, right, _) => {
                // For or-patterns, bind from both sides (they should bind the same names)
                self.bind_pattern_names_mut(left, mutable);
                self.bind_pattern_names_mut(right, mutable);
            }
            Pattern::Wildcard(_) | Pattern::Literal(_) => {}
        }
    }

    // ─── Scope helpers ──────────────────────────────────────────────────

    fn push_scope(&mut self) {
        self.scopes.push(Scope::new());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    fn current_scope(&mut self) -> &mut Scope {
        self.scopes.last_mut().unwrap()
    }

    fn define(&mut self, name: String, sym: Symbol) {
        self.scopes.last_mut().unwrap().symbols.insert(name, sym);
    }

    fn resolve(&self, name: &str) -> Option<&Symbol> {
        for scope in self.scopes.iter().rev() {
            if let Some(sym) = scope.symbols.get(name) {
                return Some(sym);
            }
        }
        None
    }

    fn error(&mut self, err: SemaError) {
        self.errors.push(err);
    }

    /// Collect all names visible in scope for "did you mean?" suggestions.
    fn all_visible_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        for scope in &self.scopes {
            for name in scope.symbols.keys() {
                if !names.contains(name) {
                    names.push(name.clone());
                }
            }
        }
        names
    }

    /// Find the closest name within edit distance 3 for typo suggestions.
    fn suggest_name(&self, target: &str) -> Option<String> {
        let names = self.all_visible_names();
        let mut best: Option<(usize, String)> = None;
        let max_dist = if target.len() <= 2 { 1 } else if target.len() <= 5 { 2 } else { 3 };
        for name in &names {
            let d = levenshtein(target, name);
            if d > 0 && d <= max_dist {
                if best.is_none() || d < best.as_ref().unwrap().0 {
                    best = Some((d, name.clone()));
                }
            }
        }
        best.map(|(_, name)| name)
    }
}

/// Produce a helpful hint for arity mismatches.
fn arity_hint(expected: usize, got: usize) -> &'static str {
    if got < expected {
        " — missing argument(s)"
    } else {
        " — too many arguments"
    }
}

/// Levenshtein edit distance between two strings.
fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let (m, n) = (a.len(), b.len());
    let mut dp = vec![vec![0usize; n + 1]; m + 1];
    for i in 0..=m { dp[i][0] = i; }
    for j in 0..=n { dp[0][j] = j; }
    for i in 1..=m {
        for j in 1..=n {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            dp[i][j] = (dp[i - 1][j] + 1)
                .min(dp[i][j - 1] + 1)
                .min(dp[i - 1][j - 1] + cost);
        }
    }
    dp[m][n]
}

// ─── Tests ──────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::Lexer;
    use crate::parser::Parser;

    fn analyze(input: &str) -> Result<(), Vec<SemaError>> {
        let mut lexer = Lexer::new(input);
        let tokens = lexer.tokenize().unwrap();
        let mut parser = Parser::new(tokens);
        let program = parser.parse_program().unwrap();
        let mut analyzer = Analyzer::new();
        analyzer.analyze(&program)
    }

    fn analyze_errors(input: &str) -> Vec<SemaError> {
        analyze(input).unwrap_err()
    }

    #[test]
    fn test_valid_program() {
        assert!(analyze("let x = 1; let y = x + 2").is_ok());
    }

    #[test]
    fn test_undefined_variable() {
        let errors = analyze_errors("let x = y + 1");
        assert_eq!(errors.len(), 1);
        assert!(matches!(errors[0].kind, ErrorKind::UndefinedVariable));
        assert!(errors[0].message.contains("'y'"));
    }

    #[test]
    fn test_immutable_assignment() {
        let errors = analyze_errors("let x = 1; x = 2");
        assert_eq!(errors.len(), 1);
        assert!(matches!(errors[0].kind, ErrorKind::ImmutableAssignment));
    }

    #[test]
    fn test_mutable_assignment_ok() {
        assert!(analyze("let mut x = 1; x = 2").is_ok());
    }

    #[test]
    fn test_break_outside_loop() {
        let errors = analyze_errors("break");
        assert_eq!(errors.len(), 1);
        assert!(matches!(errors[0].kind, ErrorKind::BreakOutsideLoop));
    }

    #[test]
    fn test_break_inside_loop() {
        assert!(analyze("let mut i = 0; while true { break }").is_ok());
    }

    #[test]
    fn test_continue_outside_loop() {
        let errors = analyze_errors("continue");
        assert_eq!(errors.len(), 1);
        assert!(matches!(errors[0].kind, ErrorKind::ContinueOutsideLoop));
    }

    #[test]
    fn test_function_arity() {
        let errors = analyze_errors("fn add(a, b) { return a + b } add(1)");
        assert_eq!(errors.len(), 1);
        assert!(matches!(errors[0].kind, ErrorKind::ArityMismatch));
    }

    #[test]
    fn test_function_recursion() {
        assert!(analyze("fn fact(n) { if n <= 1 { return 1 } return n * fact(n - 1) }").is_ok());
    }

    #[test]
    fn test_for_loop_variable() {
        assert!(analyze("for i in range(10) { show(i) }").is_ok());
    }

    #[test]
    fn test_scope_isolation() {
        // x defined in if-block shouldn't be visible outside
        let errors = analyze_errors("if true { let x = 1 }; x");
        assert_eq!(errors.len(), 1);
        assert!(matches!(errors[0].kind, ErrorKind::UndefinedVariable));
    }

    #[test]
    fn test_closure_captures() {
        assert!(analyze("
            fn make_adder(x) {
                return fn(y) -> x + y
            }
        ").is_ok());
    }

    #[test]
    fn test_nested_scopes() {
        assert!(analyze("
            let x = 1;
            if true {
                let y = x + 1;
                if true {
                    let z = y + 1
                }
            }
        ").is_ok());
    }

    #[test]
    fn test_show_variadic() {
        assert!(analyze("show(1, 2, 3)").is_ok());
    }

    #[test]
    fn test_multiple_errors() {
        let errors = analyze_errors("x + y; break");
        assert!(errors.len() >= 2);
    }

    #[test]
    fn test_did_you_mean_suggestion() {
        // Typo: "counter" vs "conter"
        // "counter" may match both the local variable and the core.collections builtin,
        // so we only check that at least one error suggests the correct name.
        let errors = analyze_errors("let counter = 0; conter");
        assert!(!errors.is_empty());
        assert!(errors.iter().any(|e| e.message.contains("Did you mean 'counter'?")));
    }

    #[test]
    fn test_did_you_mean_builtin() {
        // Typo: "show" vs "shw"
        let errors = analyze_errors("shw(42)");
        assert_eq!(errors.len(), 1);
        assert!(errors[0].message.contains("Did you mean 'show'?"));
    }

    #[test]
    fn test_did_you_mean_assign() {
        // Typo in assignment target
        let errors = analyze_errors("let mut value = 1; valeu = 2");
        assert_eq!(errors.len(), 1);
        assert!(errors[0].message.contains("Did you mean 'value'?"));
    }

    #[test]
    fn test_arity_too_few() {
        let errors = analyze_errors("fn add(a, b) { return a + b } add(1)");
        assert_eq!(errors.len(), 1);
        assert!(errors[0].message.contains("missing argument"));
    }

    #[test]
    fn test_arity_too_many() {
        let errors = analyze_errors("fn double(x) { return x * 2 } double(1, 2)");
        assert_eq!(errors.len(), 1);
        assert!(errors[0].message.contains("too many argument"));
    }

    #[test]
    fn test_return_outside_function() {
        let errors = analyze_errors("return 42");
        assert_eq!(errors.len(), 1);
        assert!(matches!(errors[0].kind, ErrorKind::ReturnOutsideFunction));
    }

    #[test]
    fn test_no_suggestion_for_very_different_name() {
        // "zzzzzzz" is too different from any known name — no suggestion
        let errors = analyze_errors("zzzzzzz");
        assert_eq!(errors.len(), 1);
        assert!(!errors[0].message.contains("Did you mean"));
    }
}

// ─── v1.8.0 Sema Tests ───────────────────────────────────────────────────────

#[cfg(test)]
mod tests_v1_8_0 {
    use super::*;
    use crate::lexer::Lexer;
    use crate::parser::Parser;

    fn analyze(input: &str) -> Result<(), Vec<SemaError>> {
        let mut lexer = Lexer::new(input);
        let tokens = lexer.tokenize().unwrap();
        let mut parser = Parser::new(tokens);
        let program = parser.parse_program().unwrap();
        let mut analyzer = Analyzer::new();
        analyzer.analyze(&program)
    }

    fn analyze_errors(input: &str) -> Vec<SemaError> {
        analyze(input).unwrap_err()
    }

    // Test: trait declaration registers required methods
    #[test]
    fn test_trait_registers_methods() {
        assert!(analyze(r#"
            trait Printable {
                fn print(self) -> string { return "x" }
            }
        "#).is_ok());
    }

    // Test: impl with all required methods — no error
    #[test]
    fn test_impl_trait_conformance_ok() {
        assert!(analyze(r#"
            trait Runnable {
                fn run(self) -> int { return 0 }
            }
            struct Task { id: int }
            impl Runnable for Task {
                fn run(self) -> int { return self.id }
            }
        "#).is_ok());
    }

    // Test: impl missing method → error with method name
    #[test]
    fn test_impl_trait_missing_method() {
        let errors = analyze_errors(r#"
            trait Runnable {
                fn run(self) -> int { return 0 }
                fn stop(self) -> int { return 0 }
            }
            struct Task { id: int }
            impl Runnable for Task {
                fn run(self) -> int { return 1 }
            }
        "#);
        assert!(!errors.is_empty());
        assert!(errors.iter().any(|e| e.message.contains("stop") && e.message.contains("missing method")));
    }

    // Test: @derive(Display) on struct → no error
    #[test]
    fn test_derive_display_valid() {
        assert!(analyze(r#"
            @derive(Display)
            struct Foo { x: int }
        "#).is_ok());
    }

    // Test: @derive(Clone, Eq) on struct → no error
    #[test]
    fn test_derive_multiple_valid() {
        assert!(analyze(r#"
            @derive(Clone, Eq, Debug, Hash)
            struct Bar { name: string }
        "#).is_ok());
    }

    // Test: @derive(Unknown) → error
    #[test]
    fn test_derive_unknown_error() {
        let errors = analyze_errors(r#"
            @derive(MyBadTrait)
            struct Baz { x: int }
        "#);
        assert!(!errors.is_empty());
        assert!(errors.iter().any(|e| e.message.contains("MyBadTrait")));
    }

    // Test: impl for non-existent trait — no error at sema level
    // (trait unknown → just doesn't find required methods → no conformance error)
    #[test]
    fn test_impl_unknown_trait_no_crash() {
        // Unknown trait should not crash sema (no required methods → conformance trivially satisfied)
        assert!(analyze(r#"
            struct Dog { name: string }
            impl UnknownTrait for Dog {
                fn bark(self) -> string { return "woof" }
            }
        "#).is_ok());
    }

    // Test: generic fn parses without sema error
    #[test]
    fn test_generic_fn_sema_ok() {
        assert!(analyze(r#"
            fn identity<T>(x: T) -> T { x }
            identity(1)
        "#).is_ok());
    }

    // Test: generic fn with where clause parses without sema error
    #[test]
    fn test_generic_fn_where_sema_ok() {
        assert!(analyze(r#"
            fn wrap<T>(x: T) where T: Display { show(x) }
            wrap(42)
        "#).is_ok());
    }

    // Test: @derive on user-defined known trait → no error
    #[test]
    fn test_derive_user_trait_ok() {
        assert!(analyze(r#"
            trait Stringify {
                fn to_str(self) -> string { return "" }
            }
            @derive(Stringify)
            struct Item { value: int }
        "#).is_ok());
    }

    // Test: impl_traits tracking — struct implements multiple traits
    #[test]
    fn test_impl_traits_tracking() {
        let mut lexer = Lexer::new(r#"
            trait Drawable { fn draw(self) -> string { return "" } }
            trait Clickable { fn click(self) -> int { return 0 } }
            struct Button { x: int }
            impl Drawable for Button { fn draw(self) -> string { return "btn" } }
            impl Clickable for Button { fn click(self) -> int { return self.x } }
        "#);
        let tokens = lexer.tokenize().unwrap();
        let program = Parser::new(tokens).parse_program().unwrap();
        let mut analyzer = Analyzer::new();
        analyzer.analyze(&program).unwrap();
        let traits = analyzer.impl_traits.get("Button").cloned().unwrap_or_default();
        assert!(traits.contains(&"Drawable".to_string()));
        assert!(traits.contains(&"Clickable".to_string()));
    }
}
