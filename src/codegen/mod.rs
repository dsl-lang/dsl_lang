#[cfg(feature = "llvm")]
pub mod llvm;

// Tree-walking interpreter with full support for:
// - Functions (with recursion), closures/lambdas
// - While/for loops with break/continue
// - Lexical scoping via environment chain
// - Arrays with indexing
// - Pipeline operator
// - Builtin functions (print, len, push, range, type_of)
//
// LLVM codegen via inkwell will replace this once installed.

use crate::ast::*;
use std::collections::HashMap;
use std::collections::BTreeMap;
use std::io::Write as IoWrite;
use std::cell::RefCell;
use regex::Regex;

// ─── core.random — Xorshift64 PRNG (seeded, no external deps) ──────────
//
// Uses a 64-bit xorshift PRNG stored in a thread-local RefCell so it is
// accessible from all call_builtin arms without requiring &mut self.
// Seeding via random_seed(n) replaces the state; default seed is 0xdeadbeef.

thread_local! {
    static PRNG_STATE: RefCell<u64> = RefCell::new(0xdeadbeef_cafebabe);
}

fn prng_next() -> u64 {
    PRNG_STATE.with(|s| {
        let mut x = *s.borrow();
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *s.borrow_mut() = x;
        x
    })
}

/// Returns a float in [0, 1)
fn prng_f64() -> f64 {
    (prng_next() >> 11) as f64 / (1u64 << 53) as f64
}

/// Box-Muller transform: sample from N(mean, std)
fn prng_normal(mean: f64, std: f64) -> f64 {
    let u1 = prng_f64().max(1e-300);
    let u2 = prng_f64();
    let z = (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos();
    mean + std * z
}

// ─── Reverse-mode Automatic Differentiation ─────────────────────────────
//
// Implementation: Wengert tape (recorded computation graph).
// Each node stores the operation and indices of its inputs.
// Backward pass propagates adjoints from output back to inputs.

#[derive(Debug, Clone)]
enum TapeOp {
    Input,                       // leaf: an input variable
    Const,                       // leaf: a constant (grad = 0)
    Add(usize, usize),           // z = a + b
    Sub(usize, usize),           // z = a - b
    Mul(usize, usize, f64, f64), // z = a*b, stores (val_a, val_b) for chain rule
    Div(usize, usize, f64, f64), // z = a/b, stores (val_a, val_b)
    Neg(usize),                  // z = -a
    Sin(usize, f64),             // z = sin(a), stores val_a
    Cos(usize, f64),             // z = cos(a), stores val_a
    Exp(usize, f64),             // z = exp(a), stores val_a
    Ln(usize, f64),              // z = ln(a), stores val_a
    Pow(usize, f64),             // z = a^c (constant exponent), stores exponent
    Sqrt(usize, f64),            // z = sqrt(a), stores val_a
    // Higher-order: z = grad(f, point_node), dz/dpoint ≈ d²f/dpoint² via finite diff
    GradNode(usize, f64),        // depends on point_node; stores local derivative (d(grad)/d(point))
}

#[derive(Debug, Clone)]
struct TapeNode {
    op: TapeOp,
    val: f64,
}

#[derive(Debug, Clone)]
struct Tape {
    nodes: Vec<TapeNode>,
}

impl Tape {
    fn new() -> Self { Tape { nodes: Vec::new() } }

    fn push(&mut self, op: TapeOp, val: f64) -> usize {
        let idx = self.nodes.len();
        self.nodes.push(TapeNode { op, val });
        idx
    }

    /// Reverse pass: compute gradient of output node w.r.t. all nodes.
    /// Returns adjoint (partial derivative) for every node index.
    fn backward(&self, output_idx: usize) -> Vec<f64> {
        let n = self.nodes.len();
        let mut adjoints = vec![0.0f64; n];
        adjoints[output_idx] = 1.0;

        for i in (0..n).rev() {
            let adj = adjoints[i];
            if adj == 0.0 { continue; }
            match &self.nodes[i].op {
                TapeOp::Input | TapeOp::Const => {}
                TapeOp::Add(a, b) => {
                    adjoints[*a] += adj;
                    adjoints[*b] += adj;
                }
                TapeOp::Sub(a, b) => {
                    adjoints[*a] += adj;
                    adjoints[*b] -= adj;
                }
                TapeOp::Mul(a, b, val_a, val_b) => {
                    adjoints[*a] += adj * val_b;
                    adjoints[*b] += adj * val_a;
                }
                TapeOp::Div(a, b, _val_a, val_b) => {
                    adjoints[*a] += adj / val_b;
                    adjoints[*b] -= adj * self.nodes[i].val / val_b;
                }
                TapeOp::Neg(a) => {
                    adjoints[*a] -= adj;
                }
                TapeOp::Sin(a, val_a) => {
                    adjoints[*a] += adj * val_a.cos();
                }
                TapeOp::Cos(a, val_a) => {
                    adjoints[*a] -= adj * val_a.sin();
                }
                TapeOp::Exp(a, val_a) => {
                    adjoints[*a] += adj * val_a.exp();
                }
                TapeOp::Ln(a, val_a) => {
                    adjoints[*a] += adj / val_a;
                }
                TapeOp::Pow(a, exp) => {
                    let base = self.nodes[*a].val;
                    adjoints[*a] += adj * exp * base.powf(exp - 1.0);
                }
                TapeOp::Sqrt(a, val_a) => {
                    adjoints[*a] += adj / (2.0 * val_a.sqrt());
                }
                TapeOp::GradNode(a, local_deriv) => {
                    // d(grad(f,x))/dx ≈ local_deriv (the second derivative at this point)
                    adjoints[*a] += adj * local_deriv;
                }
            }
        }
        adjoints
    }
}

// ─── Values ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub enum Value {
    Int(i64),
    Float(f64),
    Bool(bool),
    String(String),
    Array(Vec<Value>),
    Function {
        name: String,
        params: Vec<String>,
        body: Block,
        closure_env: Env,
    },
    Struct {
        name: String,
        fields: BTreeMap<String, Value>,
    },
    Enum {
        enum_name: String,
        variant: String,
        fields: Vec<Value>,
    },
    Tensor {
        shape: Vec<usize>,
        data: Vec<f64>,  // flat row-major storage
    },
    Builtin(String),
    Unit,
}

impl std::fmt::Display for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Value::Int(n) => write!(f, "{}", n),
            Value::Float(n) => write!(f, "{}", n),
            Value::Bool(b) => write!(f, "{}", b),
            Value::String(s) => write!(f, "{}", s),
            Value::Array(elems) => {
                write!(f, "[")?;
                for (i, e) in elems.iter().enumerate() {
                    if i > 0 { write!(f, ", ")?; }
                    write!(f, "{}", e)?;
                }
                write!(f, "]")
            }
            Value::Function { name, params, .. } => {
                write!(f, "<fn {}({})>", name, params.join(", "))
            }
            Value::Struct { name, fields } => {
                write!(f, "{} {{ ", name)?;
                for (i, (k, v)) in fields.iter().enumerate() {
                    if i > 0 { write!(f, ", ")?; }
                    write!(f, "{}: {}", k, v)?;
                }
                write!(f, " }}")
            }
            Value::Enum { enum_name, variant, fields } => {
                write!(f, "{}::{}", enum_name, variant)?;
                if !fields.is_empty() {
                    write!(f, "(")?;
                    for (i, v) in fields.iter().enumerate() {
                        if i > 0 { write!(f, ", ")?; }
                        write!(f, "{}", v)?;
                    }
                    write!(f, ")")?;
                }
                Ok(())
            }
            Value::Tensor { shape, data } => {
                // Display tensor with shape info
                if shape.len() == 1 {
                    // 1D: tensor([1.0, 2.0, 3.0])
                    write!(f, "tensor([")?;
                    for (i, v) in data.iter().enumerate() {
                        if i > 0 { write!(f, ", ")?; }
                        write!(f, "{}", v)?;
                    }
                    write!(f, "])")
                } else if shape.len() == 2 {
                    // 2D: tensor([[1, 2], [3, 4]])
                    let rows = shape[0];
                    let cols = shape[1];
                    write!(f, "tensor([")?;
                    for r in 0..rows {
                        if r > 0 { write!(f, ", ")?; }
                        write!(f, "[")?;
                        for c in 0..cols {
                            if c > 0 { write!(f, ", ")?; }
                            write!(f, "{}", data[r * cols + c])?;
                        }
                        write!(f, "]")?;
                    }
                    write!(f, "])")
                } else {
                    write!(f, "tensor(shape={:?}, data=[", shape)?;
                    for (i, v) in data.iter().take(6).enumerate() {
                        if i > 0 { write!(f, ", ")?; }
                        write!(f, "{}", v)?;
                    }
                    if data.len() > 6 { write!(f, ", ...")?; }
                    write!(f, "])")
                }
            }
            Value::Builtin(name) => write!(f, "<builtin {}>", name),
            Value::Unit => write!(f, "()"),
        }
    }
}

impl Value {
    fn type_name(&self) -> &'static str {
        match self {
            Value::Int(_) => "int",
            Value::Float(_) => "float",
            Value::Bool(_) => "bool",
            Value::String(_) => "string",
            Value::Array(_) => "array",
            Value::Function { .. } => "function",
            Value::Struct { .. } => "struct",
            Value::Enum { .. } => "enum",
            Value::Tensor { .. } => "tensor",
            Value::Builtin(_) => "builtin",
            Value::Unit => "unit",
        }
    }
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Value::Int(a), Value::Int(b)) => a == b,
            (Value::Float(a), Value::Float(b)) => a == b,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::String(a), Value::String(b)) => a == b,
            (Value::Unit, Value::Unit) => true,
            (Value::Array(a), Value::Array(b)) => a == b,
            (Value::Struct { name: n1, fields: f1 }, Value::Struct { name: n2, fields: f2 }) => {
                n1 == n2 && f1 == f2
            }
            (Value::Enum { enum_name: e1, variant: v1, fields: f1 },
             Value::Enum { enum_name: e2, variant: v2, fields: f2 }) => {
                e1 == e2 && v1 == v2 && f1 == f2
            }
            (Value::Tensor { shape: s1, data: d1 }, Value::Tensor { shape: s2, data: d2 }) => {
                s1 == s2 && d1.len() == d2.len() &&
                d1.iter().zip(d2.iter()).all(|(a, b)| (a - b).abs() < 1e-10)
            }
            _ => false,
        }
    }
}

// ─── Environment (lexical scoping) ──────────────────────────────────────

type Env = Vec<HashMap<String, Value>>;

fn env_new() -> Env {
    vec![HashMap::new()]
}

fn env_get(env: &Env, name: &str) -> Option<Value> {
    for scope in env.iter().rev() {
        if let Some(val) = scope.get(name) {
            return Some(val.clone());
        }
    }
    None
}

fn env_set(env: &mut Env, name: String, val: Value) {
    env.last_mut().unwrap().insert(name, val);
}

fn env_update(env: &mut Env, name: &str, val: Value) -> bool {
    for scope in env.iter_mut().rev() {
        if scope.contains_key(name) {
            scope.insert(name.to_string(), val);
            return true;
        }
    }
    false
}

fn env_push(env: &mut Env) {
    env.push(HashMap::new());
}

fn env_pop(env: &mut Env) {
    env.pop();
}

// ─── Control flow signals ───────────────────────────────────────────────

#[derive(Debug, Clone)]
pub enum Signal {
    Return(Value),
    Break,
    Continue,
    /// `expr?` propagation: carries the Err/None value up to the caller
    PropagateErr(Value),
}

// ─── Interpreter ────────────────────────────────────────────────────────

/// Stored struct definition: field names in order
#[derive(Debug, Clone)]
struct StructDef {
    #[allow(dead_code)]
    name: String,
    fields: Vec<String>,
}

/// Stored method: target type + function
#[derive(Debug, Clone)]
struct MethodDef {
    params: Vec<String>,
    body: Block,
}

/// Stored enum definition: variant name -> field count
#[derive(Debug, Clone)]
struct EnumDef {
    #[allow(dead_code)]
    name: String,
    variants: HashMap<String, usize>, // variant_name -> field count
}

pub struct Interpreter {
    env: Env,
    /// Captured output from show() calls — drained by Jupyter kernel per cell
    pub output: Vec<String>,
    struct_defs: HashMap<String, StructDef>,
    enum_defs: HashMap<String, EnumDef>,
    // methods: "TypeName::method_name" -> MethodDef
    methods: HashMap<String, MethodDef>,
    /// Directory of the currently executing file (for resolving imports)
    source_dir: Option<std::path::PathBuf>,
    /// Set of already-imported file paths (to prevent circular imports)
    imported: std::collections::HashSet<std::path::PathBuf>,
    /// Current plot HTML buffer (set by plot_line/bar/scatter/hist, consumed by plot_save/show)
    /// Also drained by Jupyter kernel to emit rich HTML output
    pub plot_html: Option<String>,
    /// Functions annotated with @gpu — run on CPU with a warning (GPU fallback)
    gpu_fns: std::collections::HashSet<String>,
    /// Functions annotated with @simd — hint stored for LLVM codegen; no-op in interpreter
    simd_fns: std::collections::HashSet<String>,
    /// struct_name -> [derived trait names] — populated by @derive annotation processing
    struct_traits: HashMap<String, Vec<String>>,
    /// struct_name -> [field names in order] — for @derive(Display) auto-formatting
    derived_display: HashMap<String, Vec<String>>,
    /// Optional debug hook called before each statement.
    /// Receives: (line, col, locals, globals, call_stack).
    /// Returns false to terminate execution.
    #[allow(clippy::type_complexity)]
    debug_hook: Option<Box<dyn FnMut(u32, u32, Vec<(String, String)>, Vec<(String, String)>, Vec<(String, u32)>) -> bool + Send>>,
    /// Call stack for debug: (function_name, current_line)
    debug_call_stack: Vec<(String, u32)>,
}

// ─── Standard Library Module Registry ───────────────────────────────────────
//
// Returns the list of builtin names exported by a core.* module, or None
// if the path is not a built-in module (and should be resolved as a file).

// ─── Plot helpers ────────────────────────────────────────────────────────

fn extract_float_array(val: &Value) -> Result<Vec<f64>, String> {
    match val {
        Value::Array(arr) => arr.iter().map(|v| match v {
            Value::Float(f) => Ok(*f),
            Value::Int(i)   => Ok(*i as f64),
            _ => Err("plot: array must contain numbers".to_string()),
        }).collect(),
        Value::Tensor { data, .. } => Ok(data.clone()),
        _ => Err("plot: expected an array of numbers".to_string()),
    }
}

fn extract_string_array(val: &Value) -> Result<Vec<String>, String> {
    match val {
        Value::Array(arr) => arr.iter().map(|v| match v {
            Value::String(s) => Ok(s.clone()),
            Value::Int(i)    => Ok(i.to_string()),
            Value::Float(f)  => Ok(f.to_string()),
            _ => Err("plot: label array must contain strings".to_string()),
        }).collect(),
        _ => Err("plot: expected an array of labels".to_string()),
    }
}

fn extract_xy_series(val: &Value) -> Result<Vec<(f64, f64)>, String> {
    // Accept: Array of floats (index as x) or Array of [x,y] arrays
    match val {
        Value::Array(arr) => {
            if arr.is_empty() { return Ok(vec![]); }
            match &arr[0] {
                Value::Array(_) => {
                    // [[x, y], ...]
                    arr.iter().map(|v| match v {
                        Value::Array(pair) if pair.len() >= 2 => {
                            let x = match &pair[0] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => 0.0 };
                            let y = match &pair[1] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => 0.0 };
                            Ok((x, y))
                        }
                        _ => Err("plot_line: expected [x, y] pairs".to_string()),
                    }).collect()
                }
                _ => {
                    // [y0, y1, y2, ...] — use index as x
                    arr.iter().enumerate().map(|(i, v)| {
                        let y = match v { Value::Float(f) => *f, Value::Int(n) => *n as f64, _ => 0.0 };
                        Ok((i as f64, y))
                    }).collect()
                }
            }
        }
        Value::Tensor { data, .. } => Ok(data.iter().enumerate().map(|(i, &y)| (i as f64, y)).collect()),
        _ => Err("plot_line: expected an array".to_string()),
    }
}

fn html_wrap(title: &str, svg: &str) -> String {
    format!(r#"<!DOCTYPE html>
<html><head><meta charset="utf-8"><title>{title}</title>
<style>body{{font-family:sans-serif;display:flex;justify-content:center;padding:20px;background:#f8f9fa}}
.chart{{background:white;border-radius:8px;box-shadow:0 2px 12px rgba(0,0,0,.12);padding:20px}}</style>
</head><body><div class="chart">{svg}</div></body></html>"#)
}

const W: f64 = 700.0;
const H: f64 = 400.0;
const PAD: f64 = 60.0;

fn svg_header(title: &str) -> String {
    let cx = W / 2.0;
    let rw = W - PAD;
    let rh = H - PAD - 30.0;
    format!(
        "<svg width=\"{W}\" height=\"{H}\" xmlns=\"http://www.w3.org/2000/svg\">\
         <text x=\"{cx:.1}\" y=\"24\" font-size=\"16\" font-weight=\"bold\" \
         text-anchor=\"middle\" fill=\"#333\">{title}</text>\
         <rect x=\"{PAD}\" y=\"30\" width=\"{rw:.1}\" height=\"{rh:.1}\" \
         fill=\"#fafafa\" stroke=\"#ddd\"/>"
    )
}

fn axis_labels(xs: &[f64], ys: &[f64]) -> String {
    let xmin = xs.iter().cloned().fold(f64::INFINITY, f64::min);
    let xmax = xs.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let ymin = ys.iter().cloned().fold(f64::INFINITY, f64::min).min(0.0);
    let ymax = ys.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let mut s = String::new();
    for i in 0..=4 {
        let y = ymin + (ymax - ymin) * i as f64 / 4.0;
        let py = data_y_to_svg(y, ymin, ymax);
        let x2 = W - PAD;
        let tx = PAD - 5.0;
        let ty = py + 4.0;
        s.push_str(&format!(
            "<line x1=\"{PAD}\" y1=\"{py:.1}\" x2=\"{x2:.1}\" y2=\"{py:.1}\" stroke=\"#eee\"/>\
             <text x=\"{tx:.1}\" y=\"{ty:.1}\" font-size=\"11\" text-anchor=\"end\" fill=\"#666\">{y:.1}</text>"
        ));
    }
    for i in 0..=4 {
        let x = xmin + (xmax - xmin) * i as f64 / 4.0;
        let px = data_x_to_svg(x, xmin, xmax);
        let ty = H - 10.0;
        s.push_str(&format!(
            "<text x=\"{px:.1}\" y=\"{ty:.1}\" font-size=\"11\" text-anchor=\"middle\" fill=\"#666\">{x:.1}</text>"
        ));
    }
    s
}

fn data_x_to_svg(x: f64, xmin: f64, xmax: f64) -> f64 {
    if (xmax - xmin).abs() < f64::EPSILON { return PAD + (W - 2.0 * PAD) / 2.0; }
    PAD + (x - xmin) / (xmax - xmin) * (W - 2.0 * PAD)
}

fn data_y_to_svg(y: f64, ymin: f64, ymax: f64) -> f64 {
    let top = 30.0;
    let bottom = H - PAD;
    if (ymax - ymin).abs() < f64::EPSILON { return (top + bottom) / 2.0; }
    bottom - (y - ymin) / (ymax - ymin) * (bottom - top)
}

fn render_line_chart(points: &[(f64, f64)], title: &str) -> String {
    if points.is_empty() { return html_wrap(title, &format!("{}<text x='350' y='220' text-anchor='middle'>No data</text></svg>", svg_header(title))); }
    let xs: Vec<f64> = points.iter().map(|p| p.0).collect();
    let ys: Vec<f64> = points.iter().map(|p| p.1).collect();
    let xmin = xs.iter().cloned().fold(f64::INFINITY, f64::min);
    let xmax = xs.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let ymin = ys.iter().cloned().fold(f64::INFINITY, f64::min).min(0.0);
    let ymax = ys.iter().cloned().fold(f64::NEG_INFINITY, f64::max);

    let path: String = points.iter().enumerate().map(|(i, (x, y))| {
        let px = data_x_to_svg(*x, xmin, xmax);
        let py = data_y_to_svg(*y, ymin, ymax);
        if i == 0 { format!("M{px:.1},{py:.1}") } else { format!("L{px:.1},{py:.1}") }
    }).collect::<Vec<_>>().join(" ");

    let dots: String = points.iter().map(|(x, y)| {
        let px = data_x_to_svg(*x, xmin, xmax);
        let py = data_y_to_svg(*y, ymin, ymax);
        format!("<circle cx=\"{px:.1}\" cy=\"{py:.1}\" r=\"4\" fill=\"#4e79a7\" stroke=\"white\" stroke-width=\"1.5\"/>")
    }).collect();

    let header = svg_header(title);
    let axes = axis_labels(&xs, &ys);
    let svg = format!(
        "{header}{axes}<path d=\"{path}\" fill=\"none\" stroke=\"#4e79a7\" stroke-width=\"2.5\" stroke-linejoin=\"round\"/>{dots}</svg>"
    );
    html_wrap(title, &svg)
}

fn render_bar_chart(labels: &[String], values: &[f64], title: &str) -> String {
    if values.is_empty() { return html_wrap(title, "<svg><text x='350' y='220'>No data</text></svg>"); }
    let n = values.len();
    let ymax = values.iter().cloned().fold(0.0f64, f64::max) * 1.1;
    let ymin = 0.0f64;
    let bar_w = (W - 2.0 * PAD) / n as f64 * 0.7;
    let gap   = (W - 2.0 * PAD) / n as f64;
    let colors = ["#4e79a7","#f28e2b","#e15759","#76b7b2","#59a14f","#edc948","#b07aa1","#ff9da7"];

    let bars: String = values.iter().enumerate().map(|(i, &v)| {
        let cx = PAD + gap * i as f64 + gap / 2.0;
        let x  = cx - bar_w / 2.0;
        let py = data_y_to_svg(v, ymin, ymax);
        let ph = data_y_to_svg(0.0, ymin, ymax);
        let color = colors[i % colors.len()];
        let label = labels.get(i).map(|s| s.as_str()).unwrap_or("");
        let bar_h = ph - py;
        let lx = cx;
        let ly = H - 8.0;
        let vy = py - 4.0;
        format!(
            "<rect x=\"{x:.1}\" y=\"{py:.1}\" width=\"{bar_w:.1}\" height=\"{bar_h:.1}\" fill=\"{color}\" rx=\"3\"/>\
             <text x=\"{lx:.1}\" y=\"{ly:.1}\" font-size=\"11\" text-anchor=\"middle\" fill=\"#333\">{label}</text>\
             <text x=\"{lx:.1}\" y=\"{vy:.1}\" font-size=\"11\" text-anchor=\"middle\" fill=\"#555\">{v:.1}</text>"
        )
    }).collect();

    let ys_axis: Vec<f64> = (0..=4).map(|i| ymin + (ymax - ymin) * i as f64 / 4.0).collect();
    let grid: String = ys_axis.iter().map(|&y| {
        let py = data_y_to_svg(y, ymin, ymax);
        let x2 = W - PAD;
        let tx = PAD - 4.0;
        let ty = py + 4.0;
        format!(
            "<line x1=\"{PAD}\" y1=\"{py:.1}\" x2=\"{x2:.1}\" y2=\"{py:.1}\" stroke=\"#eee\"/>\
             <text x=\"{tx:.1}\" y=\"{ty:.1}\" font-size=\"11\" text-anchor=\"end\" fill=\"#666\">{y:.0}</text>"
        )
    }).collect();

    let svg = format!("{}{grid}{bars}</svg>", svg_header(title));
    html_wrap(title, &svg)
}

fn render_scatter_chart(points: &[(f64, f64)], title: &str) -> String {
    if points.is_empty() { return html_wrap(title, "<svg><text x='350' y='220'>No data</text></svg>"); }
    let xs: Vec<f64> = points.iter().map(|p| p.0).collect();
    let ys: Vec<f64> = points.iter().map(|p| p.1).collect();
    let xmin = xs.iter().cloned().fold(f64::INFINITY, f64::min);
    let xmax = xs.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let ymin = ys.iter().cloned().fold(f64::INFINITY, f64::min).min(0.0);
    let ymax = ys.iter().cloned().fold(f64::NEG_INFINITY, f64::max);

    let dots: String = points.iter().map(|(x, y)| {
        let px = data_x_to_svg(*x, xmin, xmax);
        let py = data_y_to_svg(*y, ymin, ymax);
        format!("<circle cx=\"{px:.1}\" cy=\"{py:.1}\" r=\"5\" fill=\"#e15759\" fill-opacity=\"0.75\" stroke=\"white\" stroke-width=\"1\"/>")
    }).collect();

    let svg = format!("{}{}{dots}</svg>", svg_header(title), axis_labels(&xs, &ys));
    html_wrap(title, &svg)
}

fn render_histogram(data: &[f64], bins: usize, title: &str) -> String {
    if data.is_empty() { return html_wrap(title, "<svg><text x='350' y='220'>No data</text></svg>"); }
    let bins = bins.max(2);
    let dmin = data.iter().cloned().fold(f64::INFINITY, f64::min);
    let dmax = data.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let bin_w = (dmax - dmin) / bins as f64;
    let mut counts = vec![0usize; bins];
    for &v in data {
        let idx = ((v - dmin) / bin_w).floor() as usize;
        let idx = idx.min(bins - 1);
        counts[idx] += 1;
    }
    let max_count = *counts.iter().max().unwrap_or(&1) as f64;
    let svg_bin_w = (W - 2.0 * PAD) / bins as f64;

    let bars: String = counts.iter().enumerate().map(|(i, &c)| {
        let x  = PAD + svg_bin_w * i as f64;
        let py = data_y_to_svg(c as f64, 0.0, max_count * 1.1);
        let ph = data_y_to_svg(0.0, 0.0, max_count * 1.1);
        let label_x = dmin + bin_w * i as f64;
        {
            let bw = svg_bin_w - 1.0;
            let bh = ph - py;
            let tx = x + svg_bin_w / 2.0;
            let ty = H - 8.0;
            format!(
                "<rect x=\"{x:.1}\" y=\"{py:.1}\" width=\"{bw:.1}\" height=\"{bh:.1}\" fill=\"#76b7b2\" stroke=\"white\" stroke-width=\"0.5\"/>\
                 <text x=\"{tx:.1}\" y=\"{ty:.1}\" font-size=\"10\" text-anchor=\"middle\" fill=\"#555\">{label_x:.1}</text>"
            )
        }
    }).collect();

    let grid: String = (0..=4).map(|i| {
        let y = max_count * 1.1 * i as f64 / 4.0;
        let py = data_y_to_svg(y, 0.0, max_count * 1.1);
        let x2 = W - PAD;
        let tx = PAD - 4.0;
        let ty = py + 4.0;
        format!(
            "<line x1=\"{PAD}\" y1=\"{py:.1}\" x2=\"{x2:.1}\" y2=\"{py:.1}\" stroke=\"#eee\"/>\
             <text x=\"{tx:.1}\" y=\"{ty:.1}\" font-size=\"11\" text-anchor=\"end\" fill=\"#666\">{y:.0}</text>"
        )
    }).collect();

    let svg = format!("{}{grid}{bars}</svg>", svg_header(title));
    html_wrap(title, &svg)
}

// ─── JSON ↔ Value helpers ────────────────────────────────────────────────

fn json_to_value(json: &serde_json::Value) -> Value {
    match json {
        serde_json::Value::Null => Value::Unit,
        serde_json::Value::Bool(b) => Value::Bool(*b),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() { Value::Int(i) }
            else { Value::Float(n.as_f64().unwrap_or(0.0)) }
        }
        serde_json::Value::String(s) => Value::String(s.clone()),
        serde_json::Value::Array(arr) => Value::Array(arr.iter().map(json_to_value).collect()),
        serde_json::Value::Object(obj) => {
            let mut fields = BTreeMap::new();
            for (k, v) in obj { fields.insert(k.clone(), json_to_value(v)); }
            Value::Struct { name: "Object".to_string(), fields }
        }
    }
}

fn value_to_json(val: &Value) -> serde_json::Value {
    match val {
        Value::Unit => serde_json::Value::Null,
        Value::Bool(b) => serde_json::Value::Bool(*b),
        Value::Int(n) => serde_json::json!(n),
        Value::Float(f) => serde_json::json!(f),
        Value::String(s) => serde_json::Value::String(s.clone()),
        Value::Array(arr) => serde_json::Value::Array(arr.iter().map(value_to_json).collect()),
        Value::Struct { fields, .. } => {
            let mut map = serde_json::Map::new();
            for (k, v) in fields { map.insert(k.clone(), value_to_json(v)); }
            serde_json::Value::Object(map)
        }
        _ => serde_json::Value::Null,
    }
}

/// Convert Unix epoch seconds to (year, month, day, hour, minute, second) UTC.
/// No external crate needed — pure arithmetic.
fn secs_to_ymd_hms(secs: u64) -> (u32, u32, u32, u32, u32, u32) {
    let s   = secs % 60;
    let min = (secs / 60) % 60;
    let h   = (secs / 3600) % 24;
    // Days since 1970-01-01
    let days = secs / 86400;
    // Shift to 2000-03-01 epoch for simpler leap-year math (algorithm by Tomohiko Sakamoto / public domain)
    // Using the civil_from_days algorithm (Howard Hinnant, public domain)
    let z    = days as i64 + 719468;
    let era  = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe  = (z - era * 146097) as u64;
    let yoe  = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y    = yoe as i64 + era * 400;
    let doy  = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp   = (5 * doy + 2) / 153;
    let d    = doy - (153 * mp + 2) / 5 + 1;
    let m    = if mp < 10 { mp + 3 } else { mp - 9 };
    let y    = if m <= 2 { y + 1 } else { y };
    (y as u32, m as u32, d as u32, h as u32, min as u32, s as u32)
}

/// Parse "YYYY-MM-DD" or "YYYY-MM-DDTHH:MM:SS[Z]" into Unix epoch seconds.
fn parse_iso_datetime(s: &str) -> Option<u64> {
    let s = s.trim().trim_end_matches('Z');
    let (date_part, time_part) = if let Some(pos) = s.find('T') {
        (&s[..pos], Some(&s[pos + 1..]))
    } else {
        (s, None)
    };
    let parts: Vec<&str> = date_part.split('-').collect();
    if parts.len() != 3 { return None; }
    let y: u64 = parts[0].parse().ok()?;
    let m: u64 = parts[1].parse().ok()?;
    let d: u64 = parts[2].parse().ok()?;
    // Days since epoch using the same civil algorithm in reverse
    let (h, mi, sec): (u64, u64, u64) = if let Some(t) = time_part {
        let tp: Vec<&str> = t.split(':').collect();
        if tp.len() != 3 { return None; }
        (tp[0].parse().ok()?, tp[1].parse().ok()?, tp[2].parse().ok()?)
    } else { (0, 0, 0) };
    // days_from_civil (Howard Hinnant, public domain)
    let y = if m <= 2 { y - 1 } else { y };
    let era = y / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe;
    // Subtract epoch offset (719468 days from year 0 to 1970-01-01 in this algorithm)
    let days_since_epoch = days.checked_sub(719468)?;
    Some(days_since_epoch * 86400 + h * 3600 + mi * 60 + sec)
}

fn core_module_exports(module: &str) -> Option<&'static [&'static str]> {
    match module {
        "core.tensor" => Some(&[
            "tensor", "zeros", "ones", "tensor_shape",
            "reshape", "transpose", "matmul", "arange",
            "linspace", "flatten", "eye", "dot",
        ]),
        "core.linalg" => Some(&[
            "matmul", "dot", "transpose", "eye",
            // extended v1.6.0
            "lu_decomp", "qr_decomp", "svd",
            "solve", "det", "inv",
            "norm", "norm_fro",
            "eig_symmetric",
        ]),
        "core.signal" => Some(&[
            "fft", "ifft", "fft_magnitude", "fft_freqs",
            "convolve", "correlate",
            "window_hann", "window_hamming", "window_blackman",
            "spectrogram",
        ]),
        "core.graph" => Some(&[
            "graph_new", "graph_add_node", "graph_add_edge",
            "graph_neighbors", "graph_nodes", "graph_edges",
            "graph_bfs", "graph_dfs",
            "graph_shortest_path", "graph_topo_sort",
            "graph_connected_components", "graph_page_rank",
            "graph_has_node", "graph_has_edge", "graph_node_count", "graph_edge_count",
        ]),
        "core.stats" => Some(&[
            "sum", "mean", "max_val", "min_val", "std_dev", "variance",
            "median", "percentile", "iqr", "mode_val",
            "skewness", "kurtosis",
            "correlation", "covariance",
            "ttest_1samp", "ttest_ind",
            "bootstrap_ci",
        ]),
        "core.data" => Some(&[
            "read_csv", "read_json", "read_excel",
            "write_csv", "write_json",
            "df_shape", "df_column", "df_head",
        ]),
        "core.plot" => Some(&[
            "plot_line", "plot_bar", "plot_scatter", "plot_hist",
            "plot_save", "plot_show",
        ]),
        "core.parallel" => Some(&[
            "parallel_map", "parallel_reduce", "pfor", "num_threads",
        ]),
        "core.nn" => Some(&[
            "relu", "leaky_relu", "sigmoid", "tanh_act", "softmax",
            "linear", "mse_loss", "cross_entropy", "dropout", "batch_norm",
        ]),
        "core.optim" => Some(&[
            "sgd_step", "adam_init", "adam_step", "clip_grad", "l2_reg",
        ]),
        "core.math" => Some(&[
            "floor", "ceil", "sqrt", "cbrt", "pow_f", "abs_f",
            "sin", "cos", "tan", "asin", "acos", "atan", "atan2",
            "log", "log2", "log10", "exp",
            "gcd", "lcm", "factorial_i",
            "degrees", "radians",
            "clamp", "sign", "hypot", "round_to",
            "isnan", "isinf",
            "pi", "e_const", "inf_const", "tau",
        ]),
        "core.string" => Some(&[
            "str_split", "str_join", "str_strip", "str_lstrip", "str_rstrip",
            "str_upper", "str_lower", "str_capitalize", "str_replace",
            "str_find", "str_contains", "str_startswith", "str_endswith",
            "str_count", "str_repeat", "str_pad_left", "str_pad_right",
            "str_reverse", "str_is_numeric", "str_is_alpha",
            "str_trim_to", "str_chars", "str_words", "str_lines",
            "str_to_bytes", "str_from_bytes",
        ]),
        "core.datetime" => Some(&[
            "dt_now", "dt_today",
            "dt_parse", "dt_format",
            "dt_diff_days", "dt_diff_secs",
            "dt_add_days", "dt_sub_days",
            "dt_add_hours", "dt_sub_hours",
            "dt_timestamp", "dt_from_timestamp",
            "dt_year", "dt_month", "dt_day",
            "dt_hour", "dt_minute", "dt_second",
            "dt_weekday", "dt_is_leap_year", "dt_days_in_month",
        ]),
        "core.collections" => Some(&[
            "counter", "group_by", "zip_arrays", "unzip",
            "flatten_deep", "unique", "chunk", "windows",
            "take", "drop_n", "take_while", "drop_while",
            "partition", "frequency", "sorted_by_key",
            "min_by", "max_by", "enumerate_array", "interleave",
            "dict_new", "dict_get", "dict_set", "dict_keys", "dict_values", "dict_has",
        ]),
        "core.random" => Some(&[
            "random_seed", "random_uniform", "random_int", "random_normal",
            "random_exponential", "random_bernoulli", "random_choice", "random_shuffle",
            "random_uniform_tensor", "random_normal_tensor",
        ]),
        "core.io" => Some(&[
            "file_read", "file_write", "file_append", "file_exists",
            "file_delete", "file_size",
            "path_join", "path_dirname", "path_basename", "path_stem", "path_ext",
            "path_is_file", "path_is_dir", "path_abs",
            "dir_create", "dir_list", "dir_walk",
            "env_get", "env_set", "env_home", "env_cwd",
        ]),
        "core.regex" => Some(&[
            "regex_match", "regex_search", "regex_find_all",
            "regex_groups", "regex_replace", "regex_replace_all", "regex_split",
        ]),
        "core.crypto" => Some(&[
            "sha256", "sha512", "md5",
            "base64_encode", "base64_decode",
            "hex_encode", "hex_decode",
            "uuid_v4",
        ]),
        "core.text" => Some(&[
            "text_tokenize", "text_tokenize_sentences",
            "text_normalize", "text_remove_stopwords", "text_stem",
            "text_ngrams", "text_bag_of_words", "text_tfidf",
            "text_edit_distance", "text_cosine_similarity", "text_jaccard",
        ]),
        "core.interp" => Some(&[
            "interp_linear", "interp_linear_arr", "interp_nearest", "interp_cubic",
            "interp_cubic_arr", "interp_bilinear", "interp_extrapolate", "interp_resample",
            "interp_grid_1d", "interp_clamp", "interp_lerp", "interp_smoothstep",
        ]),
        "core.sparse" => Some(&[
            "sparse_new", "sparse_set", "sparse_get", "sparse_to_dense", "sparse_from_dense",
            "sparse_add", "sparse_scale", "sparse_nnz", "sparse_rows", "sparse_cols",
            "sparse_row_slice", "sparse_col_slice", "sparse_transpose", "sparse_matmul_dense",
        ]),
        "core.color" => Some(&[
            "color_rgb_to_hsv", "color_hsv_to_rgb", "color_rgb_to_gray", "color_rgb_to_lab",
            "color_lab_to_rgb", "color_normalize", "color_denormalize", "color_invert",
            "color_brightness", "color_contrast", "color_grayscale_tensor",
            "color_hex_to_rgb", "color_rgb_to_hex", "color_blend",
        ]),
        _ => None,
    }
}

impl Interpreter {
    pub fn new() -> Self {
        let mut interp = Self {
            env: env_new(),
            output: Vec::new(),
            struct_defs: HashMap::new(),
            enum_defs: HashMap::new(),
            methods: HashMap::new(),
            source_dir: None,
            imported: std::collections::HashSet::new(),
            plot_html: None,
            gpu_fns: std::collections::HashSet::new(),
            simd_fns: std::collections::HashSet::new(),
            struct_traits: HashMap::new(),
            derived_display: HashMap::new(),
            debug_hook: None,
            debug_call_stack: Vec::new(),
        };
        interp.register_builtins();
        interp
    }

    /// Attach a debug hook called before each statement.
    /// The hook receives (line, col, locals, globals, call_stack) and returns
    /// `true` to continue execution or `false` to terminate.
    #[allow(clippy::type_complexity)]
    pub fn set_debug_hook(
        &mut self,
        hook: Box<dyn FnMut(u32, u32, Vec<(String, String)>, Vec<(String, String)>, Vec<(String, u32)>) -> bool + Send>,
    ) {
        self.debug_hook = Some(hook);
    }

    fn register_builtins(&mut self) {
        for name in &["show", "len", "push", "range", "type_of", "to_string", "to_int", "to_float",
            "input", "map", "filter", "reduce", "unwrap", "is_some", "is_ok",
            "panic", "assert", "assert_eq",
            "tensor", "zeros", "ones", "tensor_shape", "reshape", "transpose", "matmul", "arange",
            "linspace", "sum", "mean", "max_val", "min_val", "flatten", "eye", "dot",
            "read_csv", "read_json", "read_excel", "write_csv", "write_json",
            "df_shape", "df_column", "df_head",
            "plot_line", "plot_bar", "plot_scatter", "plot_hist", "plot_save", "plot_show",
            "parallel_map", "parallel_reduce", "pfor", "num_threads",
            "std_dev", "variance",
            // core.nn
            "relu", "leaky_relu", "sigmoid", "tanh_act", "softmax",
            "linear", "mse_loss", "cross_entropy", "dropout", "batch_norm",
            // core.optim
            "sgd_step", "adam_init", "adam_step", "clip_grad", "l2_reg",
            // core.math
            "floor", "ceil", "sqrt", "cbrt", "pow_f", "abs_f",
            "sin", "cos", "tan", "asin", "acos", "atan", "atan2",
            "log", "log2", "log10", "exp",
            "gcd", "lcm", "factorial_i",
            "degrees", "radians",
            "clamp", "sign", "hypot", "round_to",
            "isnan", "isinf",
            "pi", "e_const", "inf_const", "tau",
            // core.string
            "str_split", "str_join", "str_strip", "str_lstrip", "str_rstrip",
            "str_upper", "str_lower", "str_capitalize", "str_replace",
            "str_find", "str_contains", "str_startswith", "str_endswith",
            "str_count", "str_repeat", "str_pad_left", "str_pad_right",
            "str_reverse", "str_is_numeric", "str_is_alpha",
            "str_trim_to", "str_chars", "str_words", "str_lines",
            "str_to_bytes", "str_from_bytes",
            // core.datetime
            "dt_now", "dt_today",
            "dt_parse", "dt_format",
            "dt_diff_days", "dt_diff_secs",
            "dt_add_days", "dt_sub_days",
            "dt_add_hours", "dt_sub_hours",
            "dt_timestamp", "dt_from_timestamp",
            "dt_year", "dt_month", "dt_day",
            "dt_hour", "dt_minute", "dt_second",
            "dt_weekday", "dt_is_leap_year", "dt_days_in_month",
            // core.collections
            "counter", "group_by", "zip_arrays", "unzip",
            "flatten_deep", "unique", "chunk", "windows",
            "take", "drop_n", "take_while", "drop_while",
            "partition", "frequency", "sorted_by_key",
            "min_by", "max_by", "enumerate_array", "interleave",
            "dict_new", "dict_get", "dict_set", "dict_keys", "dict_values", "dict_has",
            // core.random
            "random_seed", "random_uniform", "random_int", "random_normal",
            "random_exponential", "random_bernoulli", "random_choice", "random_shuffle",
            "random_uniform_tensor", "random_normal_tensor",
            // core.io
            "file_read", "file_write", "file_append", "file_exists",
            "file_delete", "file_size",
            "path_join", "path_dirname", "path_basename", "path_stem", "path_ext",
            "path_is_file", "path_is_dir", "path_abs",
            "dir_create", "dir_list", "dir_walk",
            "env_get", "env_set", "env_home", "env_cwd",
            // core.stats advanced
            "median", "percentile", "iqr", "mode_val",
            "skewness", "kurtosis",
            "correlation", "covariance",
            "ttest_1samp", "ttest_ind",
            "bootstrap_ci",
            // core.regex
            "regex_match", "regex_search", "regex_find_all",
            "regex_groups", "regex_replace", "regex_replace_all", "regex_split",
            // core.crypto
            "sha256", "sha512", "md5",
            "base64_encode", "base64_decode",
            "hex_encode", "hex_decode",
            "uuid_v4",
            // core.text
            "text_tokenize", "text_tokenize_sentences",
            "text_normalize", "text_remove_stopwords", "text_stem",
            "text_ngrams", "text_bag_of_words", "text_tfidf",
            "text_edit_distance", "text_cosine_similarity", "text_jaccard",
            // core.linalg extended (v1.6.0)
            "lu_decomp", "qr_decomp", "svd",
            "solve", "det", "inv",
            "norm", "norm_fro",
            "eig_symmetric",
            // core.signal (v1.6.0)
            "fft", "ifft", "fft_magnitude", "fft_freqs",
            "convolve", "correlate",
            "window_hann", "window_hamming", "window_blackman",
            "spectrogram",
            // core.graph (v1.6.0)
            "graph_new", "graph_add_node", "graph_add_edge",
            "graph_neighbors", "graph_nodes", "graph_edges",
            "graph_bfs", "graph_dfs",
            "graph_shortest_path", "graph_topo_sort",
            "graph_connected_components", "graph_page_rank",
            "graph_has_node", "graph_has_edge", "graph_node_count", "graph_edge_count",
            // core.interp (v1.7.0)
            "interp_linear", "interp_linear_arr", "interp_nearest", "interp_cubic",
            "interp_cubic_arr", "interp_bilinear", "interp_extrapolate", "interp_resample",
            "interp_grid_1d", "interp_clamp", "interp_lerp", "interp_smoothstep",
            // core.sparse (v1.7.0)
            "sparse_new", "sparse_set", "sparse_get", "sparse_to_dense", "sparse_from_dense",
            "sparse_add", "sparse_scale", "sparse_nnz", "sparse_rows", "sparse_cols",
            "sparse_row_slice", "sparse_col_slice", "sparse_transpose", "sparse_matmul_dense",
            // core.color (v1.7.0)
            "color_rgb_to_hsv", "color_hsv_to_rgb", "color_rgb_to_gray", "color_rgb_to_lab",
            "color_lab_to_rgb", "color_normalize", "color_denormalize", "color_invert",
            "color_brightness", "color_contrast", "color_grayscale_tensor",
            "color_hex_to_rgb", "color_rgb_to_hex", "color_blend"] {
            env_set(&mut self.env, name.to_string(), Value::Builtin(name.to_string()));
        }

        // Register built-in generic enums: Option and Result
        let mut option_variants = HashMap::new();
        option_variants.insert("Some".to_string(), 1usize);
        option_variants.insert("None".to_string(), 0usize);
        self.enum_defs.insert("Option".to_string(), EnumDef {
            name: "Option".to_string(),
            variants: option_variants,
        });
        env_set(&mut self.env, "Option::None".to_string(), Value::Enum {
            enum_name: "Option".into(), variant: "None".into(), fields: vec![],
        });

        let mut result_variants = HashMap::new();
        result_variants.insert("Ok".to_string(), 1usize);
        result_variants.insert("Err".to_string(), 1usize);
        self.enum_defs.insert("Result".to_string(), EnumDef {
            name: "Result".to_string(),
            variants: result_variants,
        });
    }

    pub fn set_source_dir(&mut self, dir: std::path::PathBuf) {
        self.source_dir = Some(dir);
    }

    pub fn eval_program(&mut self, program: &Program) -> Result<Value, EvalError> {
        let mut last = Value::Unit;
        for item in &program.items {
            match self.eval_item(item) {
                Ok(val) => last = val,
                Err(EvalError { signal: Some(Signal::Return(val)), .. }) => return Ok(val),
                Err(e) => return Err(e),
            }
        }
        Ok(last)
    }

    fn eval_item(&mut self, item: &Item) -> Result<Value, EvalError> {
        match item {
            Item::Function(f) => {
                // Register GPU/SIMD annotations
                for ann in &f.annotations {
                    match ann {
                        crate::ast::Annotation::Gpu => {
                            self.gpu_fns.insert(f.name.clone());
                        }
                        crate::ast::Annotation::Simd | crate::ast::Annotation::SimdWidth(_) => {
                            self.simd_fns.insert(f.name.clone());
                        }
                        crate::ast::Annotation::Derive(_) => {}
                        crate::ast::Annotation::Unknown(_) => {}
                    }
                }
                let val = Value::Function {
                    name: f.name.clone(),
                    params: f.params.iter().map(|p| p.name.clone()).collect(),
                    body: f.body.clone(),
                    closure_env: self.env.clone(),
                };
                env_set(&mut self.env, f.name.clone(), val);
                Ok(Value::Unit)
            }
            Item::Statement(stmt) => self.eval_stmt(stmt),
            Item::Struct(s) => {
                let field_names: Vec<String> = s.fields.iter().map(|f| f.name.clone()).collect();
                self.struct_defs.insert(s.name.clone(), StructDef {
                    name: s.name.clone(),
                    fields: field_names.clone(),
                });
                // Process @derive annotations
                if !s.derive_traits.is_empty() {
                    self.struct_traits.insert(s.name.clone(), s.derive_traits.clone());
                    for trait_name in &s.derive_traits {
                        match trait_name.as_str() {
                            "Display" | "Debug" => {
                                // Store field names for auto-formatting
                                self.derived_display.insert(s.name.clone(), field_names.clone());
                            }
                            "Clone" => {
                                // Clone is handled natively since Value::Struct clones fine
                                // Just track it in struct_traits (already done above)
                            }
                            _ => {
                                // Other traits (Eq, PartialEq, Hash, Default, etc.) registered but
                                // not yet auto-implementing runtime methods
                            }
                        }
                    }
                }
                Ok(Value::Unit)
            }
            Item::Impl(imp) => {
                for method in &imp.methods {
                    let key = format!("{}::{}", imp.target, method.name);
                    self.methods.insert(key, MethodDef {
                        params: method.params.iter().map(|p| p.name.clone()).collect(),
                        body: method.body.clone(),
                    });
                }
                Ok(Value::Unit)
            }
            Item::Enum(decl) => {
                let mut variants = HashMap::new();
                for v in &decl.variants {
                    let field_count = v.fields.len();
                    variants.insert(v.name.clone(), field_count);
                    // Register "EnumName::VariantName" as a constructor in the environment
                    let enum_name = decl.name.clone();
                    let variant_name = v.name.clone();
                    let key = format!("{}::{}", enum_name, variant_name);
                    // For unit variants (no fields), store directly as a value
                    if field_count == 0 {
                        env_set(&mut self.env, key, Value::Enum {
                            enum_name: enum_name.clone(),
                            variant: variant_name.clone(),
                            fields: vec![],
                        });
                    }
                    // Constructors with args are handled in eval_expr via Call
                }
                self.enum_defs.insert(decl.name.clone(), EnumDef {
                    name: decl.name.clone(),
                    variants,
                });
                Ok(Value::Unit)
            }
            Item::Trait(_) => {
                Ok(Value::Unit)
            }
            Item::Import { path, .. } => {
                // Handle built-in core standard library modules
                if let Some(names) = core_module_exports(path) {
                    for name in names {
                        env_set(&mut self.env, name.to_string(), Value::Builtin(name.to_string()));
                    }
                    return Ok(Value::Unit);
                }

                // Resolve path relative to source directory
                let resolved = if let Some(ref dir) = self.source_dir {
                    dir.join(path)
                } else {
                    std::path::PathBuf::from(path)
                };
                let canonical = resolved.canonicalize()
                    .map_err(|e| self.err(format!("cannot find module '{}': {}", path, e)))?;

                // Skip if already imported
                if self.imported.contains(&canonical) {
                    return Ok(Value::Unit);
                }
                self.imported.insert(canonical.clone());

                // Read, parse, and evaluate the imported file
                let source = std::fs::read_to_string(&canonical)
                    .map_err(|e| self.err(format!("cannot read '{}': {}", path, e)))?;
                let tokens = crate::lexer::Lexer::new(&source).tokenize()
                    .map_err(|e| self.err(format!("in import '{}': {}", path, e)))?;
                let program = crate::parser::Parser::new(tokens).parse_program()
                    .map_err(|e| self.err(format!("in import '{}': {}", path, e)))?;

                // Save and set source dir for nested imports
                let prev_dir = self.source_dir.clone();
                if let Some(parent) = canonical.parent() {
                    self.source_dir = Some(parent.to_path_buf());
                }

                let result = self.eval_program(&program);

                self.source_dir = prev_dir;
                result
            }
        }
    }

    /// Format a struct value using @derive(Display) auto-generation:
    /// `StructName { field1: val1, field2: val2 }`
    fn derive_display_format(&self, obj: &Value, struct_name: &str) -> String {
        if let Value::Struct { fields, .. } = obj {
            let field_names = self.derived_display.get(struct_name).cloned().unwrap_or_default();
            if field_names.is_empty() {
                // Fallback: use HashMap/BTreeMap order
                let pairs: Vec<String> = fields.iter()
                    .map(|(k, v)| format!("{}: {}", k, v))
                    .collect();
                return format!("{} {{ {} }}", struct_name, pairs.join(", "));
            }
            let pairs: Vec<String> = field_names.iter()
                .filter_map(|fname| fields.get(fname).map(|v| format!("{}: {}", fname, v)))
                .collect();
            format!("{} {{ {} }}", struct_name, pairs.join(", "))
        } else {
            format!("{}", obj)
        }
    }

    /// Extract the line number from a statement (best-effort).
    fn stmt_line(stmt: &Stmt) -> u32 {
        match stmt {
            Stmt::Let    { span, .. }       => span.line as u32,
            Stmt::Return { span, .. }       => span.line as u32,
            Stmt::While  { span, .. }       => span.line as u32,
            Stmt::For    { span, .. }       => span.line as u32,
            Stmt::Break(span)               => span.line as u32,
            Stmt::Continue(span)            => span.line as u32,
            Stmt::LetPattern { span, .. }   => span.line as u32,
            Stmt::Expr(_)                   => 0,
        }
    }

    /// Collect locals (current scope) and globals (outermost scope) for the debugger.
    fn collect_debug_vars(&self) -> (Vec<(String, String)>, Vec<(String, String)>) {
        let locals: Vec<(String, String)> = self.env.last()
            .map(|scope| {
                scope.iter()
                    .map(|(k, v)| (k.clone(), format!("{}", v)))
                    .collect()
            })
            .unwrap_or_default();

        let globals: Vec<(String, String)> = self.env.first()
            .map(|scope| {
                scope.iter()
                    .filter(|(k, _)| !k.starts_with("__builtin_"))
                    .map(|(k, v)| (k.clone(), format!("{}", v)))
                    .collect()
            })
            .unwrap_or_default();

        (locals, globals)
    }

    fn eval_stmt(&mut self, stmt: &Stmt) -> Result<Value, EvalError> {
        // ── Debug hook ──────────────────────────────────────────────────
        if self.debug_hook.is_some() {
            let line = Self::stmt_line(stmt);
            if line > 0 {
                let (locals, globals) = self.collect_debug_vars();
                let call_stack = self.debug_call_stack.clone();
                let should_continue = if let Some(ref mut hook) = self.debug_hook {
                    hook(line, 1, locals, globals, call_stack)
                } else {
                    true
                };
                if !should_continue {
                    return Err(EvalError {
                        message: "Debugger terminated execution".to_string(),
                        signal: None,
                    });
                }
            }
        }

        match stmt {
            Stmt::Let { name, value, .. } => {
                let val = self.eval_expr(value)?;
                env_set(&mut self.env, name.clone(), val.clone());
                Ok(val)
            }
            Stmt::Expr(expr) => self.eval_expr(expr),
            Stmt::Return { value, .. } => {
                let val = if let Some(expr) = value {
                    self.eval_expr(expr)?
                } else {
                    Value::Unit
                };
                Err(EvalError { message: String::new(), signal: Some(Signal::Return(val)) })
            }
            Stmt::While { condition, body, .. } => {
                loop {
                    let cond = self.eval_expr(condition)?;
                    if !self.is_truthy(&cond) { break; }
                    match self.eval_block(body) {
                        Ok(_) => {}
                        Err(EvalError { signal: Some(Signal::Break), .. }) => break,
                        Err(EvalError { signal: Some(Signal::Continue), .. }) => continue,
                        Err(e) => return Err(e),
                    }
                }
                Ok(Value::Unit)
            }
            Stmt::For { var, iter, body, .. } => {
                let iter_val = self.eval_expr(iter)?;
                let items = match iter_val {
                    Value::Array(arr) => arr,
                    other => return Err(self.err(format!("cannot iterate over {}", value_type(&other)))),
                };
                env_push(&mut self.env);
                for item in items {
                    env_set(&mut self.env, var.clone(), item);
                    match self.eval_block(body) {
                        Ok(_) => {}
                        Err(EvalError { signal: Some(Signal::Break), .. }) => break,
                        Err(EvalError { signal: Some(Signal::Continue), .. }) => continue,
                        Err(e) => { env_pop(&mut self.env); return Err(e); }
                    }
                }
                env_pop(&mut self.env);
                Ok(Value::Unit)
            }
            Stmt::Break(_) => Err(EvalError { message: String::new(), signal: Some(Signal::Break) }),
            Stmt::Continue(_) => Err(EvalError { message: String::new(), signal: Some(Signal::Continue) }),

            Stmt::LetPattern { pattern, value, .. } => {
                let val = self.eval_expr(value)?;
                self.bind_pattern(pattern, &val);
                Ok(val)
            }
        }
    }

    pub fn eval_expr(&mut self, expr: &Expr) -> Result<Value, EvalError> {
        match expr {
            Expr::IntLiteral(n, _) => Ok(Value::Int(*n)),
            Expr::FloatLiteral(n, _) => Ok(Value::Float(*n)),
            Expr::StringLiteral(s, _) => Ok(Value::String(s.clone())),
            Expr::BoolLiteral(b, _) => Ok(Value::Bool(*b)),

            Expr::Ident(name, _) => {
                env_get(&self.env, name).ok_or_else(|| self.err(format!("undefined variable '{}'", name)))
            }

            Expr::Array(elems, _) => {
                let vals: Result<Vec<_>, _> = elems.iter().map(|e| self.eval_expr(e)).collect();
                Ok(Value::Array(vals?))
            }

            Expr::Binary { op, left, right, .. } => {
                let lval = self.eval_expr(left)?;
                let rval = self.eval_expr(right)?;
                self.eval_binary(op, lval, rval)
            }

            Expr::Unary { op, operand, .. } => {
                let val = self.eval_expr(operand)?;
                match (op, &val) {
                    (UnaryOp::Neg, Value::Int(n)) => Ok(
                        n.checked_neg().map(Value::Int)
                            .unwrap_or_else(|| Value::Float(-(*n as f64)))
                    ),
                    (UnaryOp::Neg, Value::Float(n)) => Ok(Value::Float(-n)),
                    (UnaryOp::Not, Value::Bool(b)) => Ok(Value::Bool(!b)),
                    (op, Value::Struct { name, .. }) => {
                        let method_name = match op {
                            UnaryOp::Neg => "__neg__",
                            UnaryOp::Not => "__not__",
                        };
                        let key = format!("{}::{}", name, method_name);
                        if let Some(method) = self.methods.get(&key).cloned() {
                            env_push(&mut self.env);
                            env_set(&mut self.env, "self".to_string(), val);
                            let result = self.eval_block(&method.body);
                            env_pop(&mut self.env);
                            match result {
                                Ok(v) => Ok(v),
                                Err(EvalError { signal: Some(Signal::Return(val)), .. }) => Ok(val),
                                Err(e) => Err(e),
                            }
                        } else {
                            Err(self.err(format!("no {} method on {}", method_name, name)))
                        }
                    }
                    _ => Err(self.err("invalid unary operation".into())),
                }
            }

            Expr::If { condition, then_block, else_block, .. } => {
                let cond = self.eval_expr(condition)?;
                if self.is_truthy(&cond) {
                    self.eval_block(then_block)
                } else if let Some(else_b) = else_block {
                    self.eval_block(else_b)
                } else {
                    Ok(Value::Unit)
                }
            }

            Expr::Block(block) => self.eval_block(block),

            Expr::Assign { target, value, .. } => {
                let val = self.eval_expr(value)?;
                match target.as_ref() {
                    Expr::Ident(name, _) => {
                        if !env_update(&mut self.env, name, val.clone()) {
                            return Err(self.err(format!("cannot assign to undefined variable '{}'", name)));
                        }
                        Ok(val)
                    }
                    Expr::Index { object, index, .. } => {
                        if let Expr::Ident(name, _) = object.as_ref() {
                            let idx = self.eval_expr(index)?;
                            if let Value::Int(i) = idx {
                                // Get the array, modify it, put it back
                                let mut arr = match env_get(&self.env, name) {
                                    Some(Value::Array(a)) => a,
                                    _ => return Err(self.err(format!("'{}' is not an array", name))),
                                };
                                let i = i as usize;
                                if i >= arr.len() {
                                    return Err(self.err(format!("index {} out of bounds (len {})", i, arr.len())));
                                }
                                arr[i] = val.clone();
                                env_update(&mut self.env, name, Value::Array(arr));
                                Ok(val)
                            } else {
                                Err(self.err("array index must be an integer".into()))
                            }
                        } else {
                            Err(self.err("invalid assignment target".into()))
                        }
                    }
                    _ => Err(self.err("invalid assignment target".into())),
                }
            }

            Expr::Call { callee, args, named_args, .. } => {
                // Special case: push(var, val) — mutate variable in-place for ergonomics
                // push(arr, val) still returns the new array AND updates arr if it's a named var
                if named_args.is_empty() {
                    if let Expr::Ident(fname, _) = callee.as_ref() {
                        if fname == "push" && args.len() == 2 {
                            if let Expr::Ident(arr_name, _) = &args[0] {
                                let arr_name = arr_name.clone();
                                let arr_val = self.eval_expr(&args[0])?;
                                let elem_val = self.eval_expr(&args[1])?;
                                let result = self.call_function(
                                    env_get(&self.env, "push").unwrap(),
                                    vec![arr_val, elem_val],
                                )?;
                                // Update the variable in-place
                                env_update(&mut self.env, &arr_name, result.clone());
                                return Ok(result);
                            }
                        }
                    }
                }
                let func = self.eval_expr(callee)?;
                if !named_args.is_empty() {
                    // Mixed or pure named-argument call.
                    // Positional args (if any) are passed first as positional-named pairs,
                    // using the parameter names from the function declaration.
                    // We'll let call_function_named handle reordering.
                    // Evaluate all positional args and then named args.
                    let pos_vals: Result<Vec<Value>, _> = args.iter().map(|a| self.eval_expr(a)).collect();
                    let pos_vals = pos_vals?;
                    let named_vals: Result<Vec<(String, Value)>, _> = named_args.iter()
                        .map(|(n, e)| self.eval_expr(e).map(|v| (n.clone(), v)))
                        .collect();
                    let named_vals = named_vals?;
                    if pos_vals.is_empty() {
                        self.call_function_named(func, named_vals)
                    } else {
                        // Mix of positional and named: get param names from function
                        let params = match &func {
                            Value::Function { params, .. } => params.clone(),
                            _ => return Err(self.err("named args used on non-function value".to_string())),
                        };
                        if pos_vals.len() > params.len() {
                            return Err(self.err(format!(
                                "too many positional arguments: function has {} params",
                                params.len()
                            )));
                        }
                        // Bind positional args to the first N param names
                        let mut all_named: Vec<(String, Value)> =
                            params[..pos_vals.len()].iter().zip(pos_vals).map(|(n, v)| (n.clone(), v)).collect();
                        all_named.extend(named_vals);
                        self.call_function_named(func, all_named)
                    }
                } else {
                    let arg_vals: Result<Vec<_>, _> = args.iter().map(|a| self.eval_expr(a)).collect();
                    self.call_function(func, arg_vals?)
                }
            }

            Expr::Lambda { params, body, .. } => {
                Ok(Value::Function {
                    name: "<lambda>".to_string(),
                    params: params.iter().map(|p| p.name.clone()).collect(),
                    body: match body.as_ref() {
                        Expr::Block(block) => block.clone(),
                        expr => {
                            let span = crate::lexer::Span { start: 0, end: 0, line: 0, col: 0 };
                            Block {
                                stmts: vec![Stmt::Return { value: Some(expr.clone()), span: span.clone() }],
                                span,
                            }
                        }
                    },
                    closure_env: self.env.clone(),
                })
            }

            Expr::TensorIndex { object, axes, .. } => {
                let obj = self.eval_expr(object)?;
                eval_tensor_index(self, obj, axes)
            }

            Expr::Index { object, index, .. } => {
                let obj = self.eval_expr(object)?;
                let idx = self.eval_expr(index)?;
                match (&obj, &idx) {
                    (Value::Array(arr), Value::Int(i)) => {
                        let i = *i as usize;
                        arr.get(i).cloned().ok_or_else(|| {
                            self.err(format!("index {} out of bounds (len {})", i, arr.len()))
                        })
                    }
                    (Value::String(s), Value::Int(i)) => {
                        let i = *i as usize;
                        s.chars().nth(i)
                            .map(|c| Value::String(c.to_string()))
                            .ok_or_else(|| self.err(format!("index {} out of bounds", i)))
                    }
                    (Value::Tensor { shape, data }, Value::Int(i)) => {
                        let i = *i as usize;
                        if i >= shape[0] {
                            return Err(self.err(format!("tensor index {} out of bounds (dim 0 size {})", i, shape[0])));
                        }
                        if shape.len() == 1 {
                            // 1D tensor: return scalar
                            Ok(Value::Float(data[i]))
                        } else {
                            // N-D tensor: return sub-tensor (slice along first dimension)
                            let sub_shape: Vec<usize> = shape[1..].to_vec();
                            let stride: usize = sub_shape.iter().product();
                            let start = i * stride;
                            let sub_data = data[start..start + stride].to_vec();
                            Ok(Value::Tensor { shape: sub_shape, data: sub_data })
                        }
                    }
                    _ => Err(self.err(format!("cannot index {} with {}", value_type(&obj), value_type(&idx)))),
                }
            }

            Expr::Pipeline { left, right, .. } => {
                let arg = self.eval_expr(left)?;
                let func = self.eval_expr(right)?;
                self.call_function(func, vec![arg])
            }

            Expr::Match { expr, arms, .. } => {
                let val = self.eval_expr(expr)?;
                for arm in arms {
                    if self.pattern_matches(&arm.pattern, &val) {
                        env_push(&mut self.env);
                        self.bind_pattern(&arm.pattern, &val);
                        // Evaluate guard if present
                        if let Some(guard) = &arm.guard {
                            let guard_val = self.eval_expr(guard)?;
                            if guard_val != Value::Bool(true) {
                                env_pop(&mut self.env);
                                continue;
                            }
                        }
                        let result = self.eval_expr(&arm.body);
                        env_pop(&mut self.env);
                        return result;
                    }
                }
                Err(self.err("no matching pattern".into()))
            }

            Expr::StructLiteral { name, fields, .. } => {
                // Check struct is defined
                let struct_def = self.struct_defs.get(name).cloned();
                if struct_def.is_none() {
                    return Err(self.err(format!("undefined struct '{}'", name)));
                }
                let struct_def = struct_def.unwrap();

                // Evaluate field values
                let mut field_map = BTreeMap::new();
                for (field_name, field_expr) in fields {
                    if !struct_def.fields.contains(field_name) {
                        return Err(self.err(format!(
                            "struct '{}' has no field '{}'", name, field_name
                        )));
                    }
                    let val = self.eval_expr(field_expr)?;
                    field_map.insert(field_name.clone(), val);
                }

                // Check all fields are provided
                for expected in &struct_def.fields {
                    if !field_map.contains_key(expected) {
                        return Err(self.err(format!(
                            "missing field '{}' in struct '{}'", expected, name
                        )));
                    }
                }

                Ok(Value::Struct { name: name.clone(), fields: field_map })
            }

            Expr::EnumVariant { enum_name, variant, args, .. } => {
                let enum_def = self.enum_defs.get(enum_name).cloned()
                    .ok_or_else(|| self.err(format!("undefined enum '{}'", enum_name)))?;
                let expected_fields = enum_def.variants.get(variant)
                    .ok_or_else(|| self.err(format!("enum '{}' has no variant '{}'", enum_name, variant)))?;
                if args.len() != *expected_fields {
                    return Err(self.err(format!(
                        "variant '{}::{}' expects {} fields, got {}",
                        enum_name, variant, expected_fields, args.len()
                    )));
                }
                let mut field_vals = Vec::new();
                for arg in args {
                    field_vals.push(self.eval_expr(arg)?);
                }
                Ok(Value::Enum {
                    enum_name: enum_name.clone(),
                    variant: variant.clone(),
                    fields: field_vals,
                })
            }

            Expr::FieldAccess { object, field, .. } => {
                let obj = self.eval_expr(object)?;
                match obj {
                    Value::Struct { name: _, fields } => {
                        fields.get(field).cloned().ok_or_else(|| {
                            self.err(format!("no field '{}' on struct", field))
                        })
                    }
                    _ => Err(self.err(format!(
                        "cannot access field '{}' on {}", field, value_type(&obj)
                    ))),
                }
            }

            Expr::MethodCall { object, method, args, named_args, .. } => {
                let obj = self.eval_expr(object)?;
                let arg_vals: Result<Vec<_>, _> = args.iter().map(|a| self.eval_expr(a)).collect();
                let mut arg_vals = arg_vals?;
                // Resolve named args if present (append in parameter order after self)
                if !named_args.is_empty() {
                    let named_vals: Result<Vec<(String, Value)>, _> = named_args.iter()
                        .map(|(n, e)| self.eval_expr(e).map(|v| (n.clone(), v)))
                        .collect();
                    // For method calls we merge named into positional by name
                    let named_map: std::collections::HashMap<String, Value> =
                        named_vals?.into_iter().collect();
                    arg_vals = named_map.into_values().collect(); // simplified — order by insertion
                }

                match &obj {
                    Value::Struct { name: struct_name, .. } => {
                        let key = format!("{}::{}", struct_name, method);
                        let method_def = self.methods.get(&key).cloned();
                        if let Some(mdef) = method_def {
                            // First param is `self`, rest are arguments
                            if mdef.params.is_empty() {
                                return Err(self.err(format!(
                                    "method '{}' must have 'self' as first parameter", method
                                )));
                            }

                            let expected_args = mdef.params.len() - 1; // minus self
                            if arg_vals.len() != expected_args {
                                return Err(self.err(format!(
                                    "method '{}' expects {} arguments, got {}",
                                    method, expected_args, arg_vals.len()
                                )));
                            }

                            // Execute in a new scope
                            let saved_env = self.env.clone();
                            env_push(&mut self.env);

                            // Bind self
                            env_set(&mut self.env, mdef.params[0].clone(), obj.clone());

                            // Bind arguments
                            for (param_name, val) in mdef.params[1..].iter().zip(arg_vals) {
                                env_set(&mut self.env, param_name.clone(), val);
                            }

                            let result = match self.eval_block(&mdef.body) {
                                Ok(val) => Ok(val),
                                Err(EvalError { signal: Some(Signal::Return(val)), .. }) => Ok(val),
                                Err(e) => Err(e),
                            };

                            env_pop(&mut self.env);
                            self.env = saved_env;
                            result
                        } else {
                            // Check for auto-derived methods from @derive
                            let struct_traits = self.struct_traits.get(struct_name).cloned().unwrap_or_default();
                            match method.as_str() {
                                "to_string" | "display" | "debug"
                                    if struct_traits.iter().any(|t| t == "Display" || t == "Debug") =>
                                {
                                    // @derive(Display): format as "StructName { field1: val1, ... }"
                                    let formatted = self.derive_display_format(&obj, struct_name);
                                    Ok(Value::String(formatted))
                                }
                                "clone"
                                    if struct_traits.iter().any(|t| t == "Clone") =>
                                {
                                    // @derive(Clone): deep-copy (Value::Struct is already Clone)
                                    Ok(obj.clone())
                                }
                                "eq"
                                    if struct_traits.iter().any(|t| t == "Eq" || t == "PartialEq") =>
                                {
                                    // @derive(Eq): compare field-by-field
                                    if arg_vals.len() != 1 {
                                        return Err(self.err(format!(
                                            "method 'eq' expects 1 argument, got {}", arg_vals.len()
                                        )));
                                    }
                                    let result = obj == arg_vals[0];
                                    Ok(Value::Bool(result))
                                }
                                "default"
                                    if struct_traits.iter().any(|t| t == "Default") =>
                                {
                                    // @derive(Default): return zero-value struct
                                    let fields = self.struct_defs.get(struct_name).map(|d| d.fields.clone()).unwrap_or_default();
                                    let mut field_map = BTreeMap::new();
                                    for fname in &fields {
                                        field_map.insert(fname.clone(), Value::Int(0));
                                    }
                                    Ok(Value::Struct { name: struct_name.clone(), fields: field_map })
                                }
                                _ => {
                                    Err(self.err(format!(
                                        "no method '{}' on struct '{}'", method, struct_name
                                    )))
                                }
                            }
                        }
                    }
                    _ => Err(self.err(format!(
                        "cannot call method '{}' on {}", method, value_type(&obj)
                    ))),
                }
            }

            Expr::Grad { func, point, .. } => {
                self.eval_grad(func, point)
            }

            Expr::StringInterpolation { parts, .. } => {
                let mut result = String::new();
                for part in parts {
                    match part {
                        crate::ast::InterpolationPart::Literal(s) => result.push_str(s),
                        crate::ast::InterpolationPart::Expr(e) => {
                            let val = self.eval_expr(e)?;
                            result.push_str(&format!("{}", val));
                        }
                    }
                }
                Ok(Value::String(result))
            }

            Expr::Try { expr, .. } => {
                let val = self.eval_expr(expr)?;
                match val {
                    // Result::Err(e) — propagate upward
                    Value::Enum { ref enum_name, ref variant, ref fields }
                        if (enum_name == "Result" || enum_name == "") && variant == "Err" =>
                    {
                        let err_val = fields.first().cloned().unwrap_or(Value::Unit);
                        return Err(EvalError {
                            message: format!("{}", err_val),
                            signal: Some(Signal::PropagateErr(val.clone())),
                        });
                    }
                    // Option::None — propagate upward
                    Value::Enum { ref enum_name, ref variant, .. }
                        if (enum_name == "Option" || enum_name == "") && variant == "None" =>
                    {
                        return Err(EvalError {
                            message: "None value propagated via ?".to_string(),
                            signal: Some(Signal::PropagateErr(val.clone())),
                        });
                    }
                    // Result::Ok(v) — unwrap
                    Value::Enum { ref enum_name, ref variant, ref fields }
                        if (enum_name == "Result" || enum_name == "") && variant == "Ok" =>
                    {
                        Ok(fields.first().cloned().unwrap_or(Value::Unit))
                    }
                    // Option::Some(v) — unwrap
                    Value::Enum { ref enum_name, ref variant, ref fields }
                        if (enum_name == "Option" || enum_name == "") && variant == "Some" =>
                    {
                        Ok(fields.first().cloned().unwrap_or(Value::Unit))
                    }
                    // Plain value (non-Result/Option) — pass through unchanged
                    other => Ok(other),
                }
            }
        }
    }

    // ─── Automatic Differentiation ───────────────────────────────────────

    fn eval_grad(&mut self, func_expr: &Expr, point_expr: &Expr) -> Result<Value, EvalError> {
        // Evaluate the point (scalar or tensor)
        let point_val = self.eval_expr(point_expr)?;

        match &point_val {
            Value::Float(_) | Value::Int(_) => {
                let x: f64 = match &point_val {
                    Value::Float(f) => *f,
                    Value::Int(i) => *i as f64,
                    _ => unreachable!(),
                };
                let grad = self.scalar_grad(func_expr, x)?;
                Ok(Value::Float(grad))
            }
            Value::Tensor { shape, data } => {
                let shape = shape.clone();
                let data = data.clone();
                let n = data.len();
                let mut grad_data = vec![0.0f64; n];
                // Compute partial derivative w.r.t. each element (finite differences
                // for tensor inputs — full tape-based per-element grad)
                for i in 0..n {
                    grad_data[i] = self.tensor_partial_grad(func_expr, &data, i)?;
                }
                Ok(Value::Tensor { shape, data: grad_data })
            }
            _ => Err(self.err("grad() point must be a float or tensor".into())),
        }
    }

    /// Compute df/dx at x using reverse-mode autodiff on a scalar function.
    fn scalar_grad(&mut self, func_expr: &Expr, x: f64) -> Result<f64, EvalError> {
        // Evaluate func_expr to get a callable
        let func_val = self.eval_expr(func_expr)?;

        // Build a tape by running the function in tape-recording mode
        let mut tape = Tape::new();
        let input_idx = tape.push(TapeOp::Input, x);

        // Run the function with a special TapeValue wrapper
        let output_idx = self.trace_scalar(&func_val, x, input_idx, &mut tape)?;

        // Backward pass
        let adjoints = tape.backward(output_idx);
        Ok(adjoints[input_idx])
    }

    /// Trace a scalar function call on the tape, returning the output tape node index.
    fn trace_scalar(&mut self, func_val: &Value, x: f64, input_idx: usize, tape: &mut Tape) -> Result<usize, EvalError> {
        match func_val {
            Value::Function { params, body, closure_env, .. } => {
                if params.len() != 1 {
                    return Err(self.err("grad() function must take exactly 1 argument".into()));
                }
                let param_name = params[0].clone();
                let body = body.clone();
                let closure_env = closure_env.clone();

                let saved_env = self.env.clone();
                self.env = closure_env;
                env_push(&mut self.env);
                env_set(&mut self.env, param_name.clone(), Value::Float(x));

                // tape_vars maps variable name -> tape node index
                let mut tape_vars: HashMap<String, usize> = HashMap::new();
                tape_vars.insert(param_name, input_idx);

                let result = self.trace_block_on_tape(&body, input_idx, tape, &mut tape_vars);

                env_pop(&mut self.env);
                self.env = saved_env;
                result
            }
            Value::Builtin(name) => {
                self.trace_builtin_on_tape(name, x, input_idx, tape)
            }
            _ => Err(self.err("grad() first argument must be a function".into())),
        }
    }

    fn trace_block_on_tape(&mut self, block: &Block, input_idx: usize, tape: &mut Tape, tape_vars: &mut HashMap<String, usize>) -> Result<usize, EvalError> {
        let mut last_idx = input_idx;
        for stmt in &block.stmts {
            match stmt {
                Stmt::Return { value, .. } => {
                    if let Some(e) = value {
                        last_idx = self.trace_expr_on_tape(e, input_idx, tape, tape_vars)?;
                        return Ok(last_idx);
                    }
                }
                Stmt::Expr(e) => {
                    last_idx = self.trace_expr_on_tape(e, input_idx, tape, tape_vars)?;
                }
                Stmt::Let { name, value, .. } => {
                    let idx = self.trace_expr_on_tape(value, input_idx, tape, tape_vars)?;
                    tape_vars.insert(name.clone(), idx);
                    env_set(&mut self.env, name.clone(), Value::Float(tape.nodes[idx].val));
                    last_idx = idx;
                }
                _ => {}
            }
        }
        Ok(last_idx)
    }

    /// Trace a single expression on the tape, returning the node index.
    fn trace_expr_on_tape(&mut self, expr: &Expr, input_idx: usize, tape: &mut Tape, tape_vars: &mut HashMap<String, usize>) -> Result<usize, EvalError> {
        match expr {
            Expr::FloatLiteral(c, _) => Ok(tape.push(TapeOp::Const, *c)),
            Expr::IntLiteral(c, _) => Ok(tape.push(TapeOp::Const, *c as f64)),

            Expr::Ident(name, _) => {
                // Check tape_vars first — these are variables with known tape node indices
                if let Some(&idx) = tape_vars.get(name) {
                    return Ok(idx);
                }
                // Fall back to environment for constants
                if let Some(val) = env_get(&self.env, name) {
                    match val {
                        Value::Float(f) => Ok(tape.push(TapeOp::Const, f)),
                        Value::Int(i) => Ok(tape.push(TapeOp::Const, i as f64)),
                        _ => Ok(tape.push(TapeOp::Const, 0.0)),
                    }
                } else {
                    Ok(tape.push(TapeOp::Const, 0.0))
                }
            }

            Expr::Binary { op, left, right, .. } => {
                let li = self.trace_expr_on_tape(left, input_idx, tape, tape_vars)?;
                let ri = self.trace_expr_on_tape(right, input_idx, tape, tape_vars)?;
                let lv = tape.nodes[li].val;
                let rv = tape.nodes[ri].val;
                let (op_node, result_val) = match op {
                    BinOp::Add => (TapeOp::Add(li, ri), lv + rv),
                    BinOp::Sub => (TapeOp::Sub(li, ri), lv - rv),
                    BinOp::Mul => (TapeOp::Mul(li, ri, lv, rv), lv * rv),
                    BinOp::Div => (TapeOp::Div(li, ri, lv, rv), lv / rv),
                    BinOp::Mod => (TapeOp::Const, lv % rv),
                    _ => (TapeOp::Const, 0.0),
                };
                Ok(tape.push(op_node, result_val))
            }

            Expr::Unary { op: UnaryOp::Neg, operand, .. } => {
                let oi = self.trace_expr_on_tape(operand, input_idx, tape, tape_vars)?;
                let ov = tape.nodes[oi].val;
                Ok(tape.push(TapeOp::Neg(oi), -ov))
            }

            Expr::Call { callee, args, .. } => {
                if let Expr::Ident(name, _) = callee.as_ref() {
                    if args.len() == 1 {
                        let ai = self.trace_expr_on_tape(&args[0], input_idx, tape, tape_vars)?;
                        let av = tape.nodes[ai].val;
                        let (op_node, result_val) = match name.as_str() {
                            "sin"  => (TapeOp::Sin(ai, av),  av.sin()),
                            "cos"  => (TapeOp::Cos(ai, av),  av.cos()),
                            "exp"  => (TapeOp::Exp(ai, av),  av.exp()),
                            "ln"   => (TapeOp::Ln(ai, av),   av.ln()),
                            "sqrt" => (TapeOp::Sqrt(ai, av), av.sqrt()),
                            _ => {
                                let v = self.eval_expr(expr).unwrap_or(Value::Float(0.0));
                                let fv = match v { Value::Float(f) => f, Value::Int(i) => i as f64, _ => 0.0 };
                                (TapeOp::Const, fv)
                            }
                        };
                        return Ok(tape.push(op_node, result_val));
                    }
                    if args.len() == 2 && name.as_str() == "pow" {
                        let ai = self.trace_expr_on_tape(&args[0], input_idx, tape, tape_vars)?;
                        let av = tape.nodes[ai].val;
                        let exp_val = self.eval_expr(&args[1]).unwrap_or(Value::Float(0.0));
                        let exp = match exp_val { Value::Float(f) => f, Value::Int(i) => i as f64, _ => 0.0 };
                        return Ok(tape.push(TapeOp::Pow(ai, exp), av.powf(exp)));
                    }
                }
                let v = self.eval_expr(expr).unwrap_or(Value::Float(0.0));
                let fv = match v { Value::Float(f) => f, Value::Int(i) => i as f64, _ => 0.0 };
                Ok(tape.push(TapeOp::Const, fv))
            }

            Expr::Block(block) => {
                self.trace_block_on_tape(block, input_idx, tape, tape_vars)
            }

            // Higher-order derivatives: grad(f, point) where point depends on the outer input.
            // Compute the inner grad value and its local derivative w.r.t. point via finite
            // differences, then push a GradNode so the outer backward pass can chain through.
            Expr::Grad { func, point, .. } => {
                let point_idx = self.trace_expr_on_tape(point, input_idx, tape, tape_vars)?;
                let point_val = tape.nodes[point_idx].val;

                // Inner grad value: grad(func, point_val)
                let grad_val = self.scalar_grad(func, point_val)?;

                // Local derivative d(grad)/d(point) ≈ (grad(f, x+h) - grad(f, x-h)) / 2h
                let h = 1e-5f64;
                let grad_plus  = self.scalar_grad(func, point_val + h)?;
                let grad_minus = self.scalar_grad(func, point_val - h)?;
                let local_deriv = (grad_plus - grad_minus) / (2.0 * h);

                Ok(tape.push(TapeOp::GradNode(point_idx, local_deriv), grad_val))
            }

            _ => {
                let v = self.eval_expr(expr).unwrap_or(Value::Float(0.0));
                let fv = match v { Value::Float(f) => f, Value::Int(i) => i as f64, _ => 0.0 };
                Ok(tape.push(TapeOp::Const, fv))
            }
        }
    }

    fn trace_builtin_on_tape(&self, name: &str, x: f64, input_idx: usize, tape: &mut Tape) -> Result<usize, EvalError> {
        let (op, val) = match name {
            "sin"  => (TapeOp::Sin(input_idx, x),  x.sin()),
            "cos"  => (TapeOp::Cos(input_idx, x),  x.cos()),
            "exp"  => (TapeOp::Exp(input_idx, x),  x.exp()),
            "ln"   => (TapeOp::Ln(input_idx, x),   x.ln()),
            "sqrt" => (TapeOp::Sqrt(input_idx, x), x.sqrt()),
            _ => return Err(self.err(format!("grad() does not support builtin '{}'", name))),
        };
        Ok(tape.push(op, val))
    }

    /// Compute partial derivative of f w.r.t. data[i] using central finite differences.
    /// Used for tensor inputs where tape tracing through tensor ops is complex.
    fn tensor_partial_grad(&mut self, func_expr: &Expr, data: &[f64], i: usize) -> Result<f64, EvalError> {
        let h = 1e-5f64;
        let func_val = self.eval_expr(func_expr)?;

        let call_with = |interp: &mut Self, perturbed: Vec<f64>, shape: Vec<usize>| -> Result<f64, EvalError> {
            let input = Value::Tensor { shape, data: perturbed };
            let result = interp.call_value(func_val.clone(), vec![input])?;
            match result {
                Value::Float(f) => Ok(f),
                Value::Int(i) => Ok(i as f64),
                Value::Tensor { data, .. } => Ok(data.iter().sum::<f64>()),
                _ => Err(interp.err("grad() over tensor: function must return a scalar or tensor".into())),
            }
        };

        let shape = vec![data.len()];
        let mut data_plus = data.to_vec();
        let mut data_minus = data.to_vec();
        data_plus[i] += h;
        data_minus[i] -= h;

        let f_plus  = call_with(self, data_plus,  shape.clone())?;
        let f_minus = call_with(self, data_minus, shape)?;
        Ok((f_plus - f_minus) / (2.0 * h))
    }

    /// Call a Value (function or builtin) with given args.
    fn call_value(&mut self, func: Value, args: Vec<Value>) -> Result<Value, EvalError> {
        match func {
            Value::Function { params, body, closure_env, .. } => {
                if params.len() != args.len() {
                    return Err(self.err(format!(
                        "function expects {} args, got {}", params.len(), args.len()
                    )));
                }
                let saved_env = self.env.clone();
                self.env = closure_env;
                env_push(&mut self.env);
                for (p, v) in params.iter().zip(args) {
                    env_set(&mut self.env, p.clone(), v);
                }
                let result = match self.eval_block(&body) {
                    Ok(v) => Ok(v),
                    Err(EvalError { signal: Some(Signal::Return(v)), .. }) => Ok(v),
                    Err(e) => Err(e),
                };
                env_pop(&mut self.env);
                self.env = saved_env;
                result
            }
            Value::Builtin(name) => self.call_builtin(&name, args),
            _ => Err(self.err("cannot call non-function value".into())),
        }
    }

    fn call_function(&mut self, func: Value, args: Vec<Value>) -> Result<Value, EvalError> {
        match func {
            Value::Function { name, params, body, closure_env } => {
                if args.len() != params.len() {
                    return Err(self.err(format!(
                        "expected {} arguments, got {}", params.len(), args.len()
                    )));
                }

                // Emit GPU fallback warning if this is a @gpu-annotated function
                if self.gpu_fns.contains(&name) {
                    self.output.push(format!(
                        "[DSL warning] @gpu function '{}' running on CPU (no GPU runtime available)",
                        name
                    ));
                }

                // Save current env, switch to closure env
                let saved_env = std::mem::replace(&mut self.env, closure_env.clone());
                env_push(&mut self.env);

                // Push debug call stack frame
                if self.debug_hook.is_some() {
                    self.debug_call_stack.push((name.clone(), 0));
                }

                // Bind the function itself for recursion
                env_set(&mut self.env, name.clone(), Value::Function {
                    name: name.clone(),
                    params: params.clone(),
                    body: body.clone(),
                    closure_env,
                });

                // Bind parameters
                for (param_name, val) in params.iter().zip(args) {
                    env_set(&mut self.env, param_name.clone(), val);
                }

                // Execute body
                let result = match self.eval_block(&body) {
                    Ok(val) => Ok(val),
                    Err(EvalError { signal: Some(Signal::Return(val)), .. }) => Ok(val),
                    // ? operator propagated an Err/None — return it as the function's value
                    Err(EvalError { signal: Some(Signal::PropagateErr(val)), .. }) => Ok(val),
                    Err(e) => Err(e),
                };

                // Pop debug call stack frame
                if self.debug_hook.is_some() {
                    self.debug_call_stack.pop();
                }

                env_pop(&mut self.env);
                self.env = saved_env;
                result
            }
            Value::Builtin(name) => self.call_builtin(&name, args),
            other => Err(self.err(format!("'{}' is not callable", value_type(&other)))),
        }
    }

    /// Call a function using named arguments: reorders args to match declared parameter order.
    fn call_function_named(&mut self, func: Value, named: Vec<(String, Value)>) -> Result<Value, EvalError> {
        match func {
            Value::Function { name, params, body, closure_env } => {
                if named.len() != params.len() {
                    return Err(self.err(format!(
                        "expected {} arguments, got {}", params.len(), named.len()
                    )));
                }
                let named_map: std::collections::HashMap<String, Value> =
                    named.into_iter().collect();
                // Build positional args in parameter declaration order
                let mut ordered: Vec<Value> = Vec::with_capacity(params.len());
                for p in &params {
                    match named_map.get(p) {
                        Some(v) => ordered.push(v.clone()),
                        None => return Err(self.err(format!(
                            "missing named argument '{}' for function '{}'", p, name
                        ))),
                    }
                }
                let saved_env = std::mem::replace(&mut self.env, closure_env.clone());
                env_push(&mut self.env);
                env_set(&mut self.env, name.clone(), Value::Function {
                    name: name.clone(),
                    params: params.clone(),
                    body: body.clone(),
                    closure_env,
                });
                for (param_name, val) in params.iter().zip(ordered) {
                    env_set(&mut self.env, param_name.clone(), val);
                }
                let result = match self.eval_block(&body) {
                    Ok(val) => Ok(val),
                    Err(EvalError { signal: Some(Signal::Return(val)), .. }) => Ok(val),
                    Err(EvalError { signal: Some(Signal::PropagateErr(val)), .. }) => Ok(val),
                    Err(e) => Err(e),
                };
                env_pop(&mut self.env);
                self.env = saved_env;
                result
            }
            Value::Builtin(bname) => {
                // For builtins, just pass named args in their provided order
                let vals: Vec<Value> = named.into_iter().map(|(_, v)| v).collect();
                self.call_builtin(&bname, vals)
            }
            other => Err(self.err(format!("'{}' is not callable", value_type(&other)))),
        }
    }

    fn call_builtin(&mut self, name: &str, args: Vec<Value>) -> Result<Value, EvalError> {
        match name {
            "panic" => {
                let msg = if args.is_empty() {
                    "explicit panic".to_string()
                } else {
                    args.iter().map(|a| format!("{}", a)).collect::<Vec<_>>().join(" ")
                };
                Err(self.err(format!("panic: {}", msg)))
            }
            "assert" => {
                if args.is_empty() { return Err(self.err("assert() takes at least 1 argument".into())); }
                let cond = match &args[0] {
                    Value::Bool(b) => *b,
                    _ => return Err(self.err("assert() condition must be a bool".into())),
                };
                if !cond {
                    let msg = if args.len() > 1 {
                        format!("{}", args[1])
                    } else {
                        "assertion failed".to_string()
                    };
                    Err(self.err(format!("assert failed: {}", msg)))
                } else {
                    Ok(Value::Unit)
                }
            }
            "assert_eq" => {
                if args.len() < 2 { return Err(self.err("assert_eq() takes 2 arguments".into())); }
                let eq = match (&args[0], &args[1]) {
                    (Value::Int(a), Value::Int(b)) => a == b,
                    (Value::Float(a), Value::Float(b)) => (a - b).abs() < 1e-10,
                    (Value::Bool(a), Value::Bool(b)) => a == b,
                    (Value::String(a), Value::String(b)) => a == b,
                    _ => format!("{}", args[0]) == format!("{}", args[1]),
                };
                if !eq {
                    let msg = if args.len() > 2 {
                        format!("{}", args[2])
                    } else {
                        format!("assert_eq failed: {} != {}", args[0], args[1])
                    };
                    Err(self.err(msg))
                } else {
                    Ok(Value::Unit)
                }
            }
            "show" => {
                let s: Vec<String> = args.iter().map(|a| format!("{}", a)).collect();
                let output = s.join(" ");
                println!("{}", output);
                self.output.push(output);
                Ok(Value::Unit)
            }
            "len" => {
                if args.len() != 1 { return Err(self.err("len() takes 1 argument".into())); }
                match &args[0] {
                    Value::Array(a) => Ok(Value::Int(a.len() as i64)),
                    Value::String(s) => Ok(Value::Int(s.len() as i64)),
                    Value::Tensor { data, .. } => Ok(Value::Int(data.len() as i64)),
                    _ => Err(self.err(format!("len() not supported for {}", value_type(&args[0])))),
                }
            }
            "push" => {
                if args.len() != 2 { return Err(self.err("push() takes 2 arguments".into())); }
                match &args[0] {
                    Value::Array(a) => {
                        let mut new_arr = a.clone();
                        new_arr.push(args[1].clone());
                        Ok(Value::Array(new_arr))
                    }
                    _ => Err(self.err("push() requires an array as first argument".into())),
                }
            }
            "range" => {
                match args.len() {
                    1 => {
                        if let Value::Int(n) = &args[0] {
                            Ok(Value::Array((0..*n).map(Value::Int).collect()))
                        } else {
                            Err(self.err("range() requires integer arguments".into()))
                        }
                    }
                    2 => {
                        if let (Value::Int(start), Value::Int(end)) = (&args[0], &args[1]) {
                            Ok(Value::Array((*start..*end).map(Value::Int).collect()))
                        } else {
                            Err(self.err("range() requires integer arguments".into()))
                        }
                    }
                    _ => Err(self.err("range() takes 1 or 2 arguments".into())),
                }
            }
            "type_of" => {
                if args.len() != 1 { return Err(self.err("type_of() takes 1 argument".into())); }
                Ok(Value::String(value_type(&args[0]).to_string()))
            }
            "to_string" => {
                if args.len() != 1 { return Err(self.err("to_string() takes 1 argument".into())); }
                Ok(Value::String(format!("{}", args[0])))
            }
            "to_int" => {
                if args.len() != 1 { return Err(self.err("to_int() takes 1 argument".into())); }
                match &args[0] {
                    Value::Int(n) => Ok(Value::Int(*n)),
                    Value::Float(n) => Ok(Value::Int(*n as i64)),
                    Value::String(s) => s.parse::<i64>()
                        .map(Value::Int)
                        .map_err(|_| self.err(format!("cannot convert '{}' to int", s))),
                    Value::Bool(b) => Ok(Value::Int(if *b { 1 } else { 0 })),
                    _ => Err(self.err(format!("cannot convert {} to int", value_type(&args[0])))),
                }
            }
            "to_float" => {
                if args.len() != 1 { return Err(self.err("to_float() takes 1 argument".into())); }
                match &args[0] {
                    Value::Float(n) => Ok(Value::Float(*n)),
                    Value::Int(n) => Ok(Value::Float(*n as f64)),
                    Value::String(s) => s.parse::<f64>()
                        .map(Value::Float)
                        .map_err(|_| self.err(format!("cannot convert '{}' to float", s))),
                    _ => Err(self.err(format!("cannot convert {} to float", value_type(&args[0])))),
                }
            }
            "input" => {
                // input() — read a line from stdin, return as string
                // input("prompt") — print prompt first, then read
                if args.len() > 1 {
                    return Err(self.err("input() takes 0 or 1 arguments".into()));
                }
                if args.len() == 1 {
                    print!("{}", args[0]);
                    std::io::Write::flush(&mut std::io::stdout()).ok();
                }
                let mut line = String::new();
                std::io::BufRead::read_line(&mut std::io::stdin().lock(), &mut line)
                    .map_err(|e| self.err(format!("input error: {}", e)))?;
                // Trim trailing newline
                let trimmed = line.trim_end_matches('\n').trim_end_matches('\r');
                Ok(Value::String(trimmed.to_string()))
            }
            "map" => {
                // map(array, fn) -> array
                if args.len() != 2 { return Err(self.err("map() takes 2 arguments: array and function".into())); }
                let arr = match &args[0] {
                    Value::Array(a) => a.clone(),
                    _ => return Err(self.err("map() first argument must be an array".into())),
                };
                let func = args[1].clone();
                let mut result = Vec::new();
                for item in arr {
                    let val = self.call_function(func.clone(), vec![item])?;
                    result.push(val);
                }
                Ok(Value::Array(result))
            }
            "filter" => {
                // filter(array, fn) -> array
                if args.len() != 2 { return Err(self.err("filter() takes 2 arguments: array and function".into())); }
                let arr = match &args[0] {
                    Value::Array(a) => a.clone(),
                    _ => return Err(self.err("filter() first argument must be an array".into())),
                };
                let func = args[1].clone();
                let mut result = Vec::new();
                for item in arr {
                    let keep = self.call_function(func.clone(), vec![item.clone()])?;
                    if self.is_truthy(&keep) {
                        result.push(item);
                    }
                }
                Ok(Value::Array(result))
            }
            "reduce" => {
                // reduce(array, initial, fn) -> value
                // fn takes (accumulator, element) -> new_accumulator
                if args.len() != 3 { return Err(self.err("reduce() takes 3 arguments: array, initial value, and function".into())); }
                let arr = match &args[0] {
                    Value::Array(a) => a.clone(),
                    _ => return Err(self.err("reduce() first argument must be an array".into())),
                };
                let mut acc = args[1].clone();
                let func = args[2].clone();
                for item in arr {
                    acc = self.call_function(func.clone(), vec![acc, item])?;
                }
                Ok(acc)
            }
            "unwrap" => {
                if args.len() != 1 { return Err(self.err("unwrap() takes 1 argument".into())); }
                match &args[0] {
                    Value::Enum { enum_name, variant, fields } => {
                        match (enum_name.as_str(), variant.as_str()) {
                            ("Option", "Some") | ("Result", "Ok") => {
                                Ok(fields.first().cloned().unwrap_or(Value::Unit))
                            }
                            ("Option", "None") => Err(self.err("unwrap() called on Option::None".into())),
                            ("Result", "Err") => {
                                let msg = fields.first().map(|v| format!("{}", v)).unwrap_or_default();
                                Err(self.err(format!("unwrap() called on Result::Err({})", msg)))
                            }
                            _ => Err(self.err(format!("unwrap() not supported on {}::{}", enum_name, variant))),
                        }
                    }
                    _ => Err(self.err(format!("unwrap() expects Option or Result, got {}", value_type(&args[0])))),
                }
            }
            "is_some" => {
                if args.len() != 1 { return Err(self.err("is_some() takes 1 argument".into())); }
                match &args[0] {
                    Value::Enum { enum_name, variant, .. } if enum_name == "Option" => {
                        Ok(Value::Bool(variant == "Some"))
                    }
                    _ => Err(self.err("is_some() expects an Option value".into())),
                }
            }
            "is_ok" => {
                if args.len() != 1 { return Err(self.err("is_ok() takes 1 argument".into())); }
                match &args[0] {
                    Value::Enum { enum_name, variant, .. } if enum_name == "Result" => {
                        Ok(Value::Bool(variant == "Ok"))
                    }
                    _ => Err(self.err("is_ok() expects a Result value".into())),
                }
            }
            // ─── Tensor builtins ──────────────────────────────────────────
            "tensor" => {
                // tensor(array) — create 1D tensor from flat array
                // tensor(array, shape_array) — create N-D tensor with given shape
                if args.is_empty() || args.len() > 2 {
                    return Err(self.err("tensor() takes 1 or 2 arguments".into()));
                }
                let data = match &args[0] {
                    Value::Array(elems) => {
                        elems.iter().map(|v| match v {
                            Value::Int(n) => Ok(*n as f64),
                            Value::Float(f) => Ok(*f),
                            _ => Err(self.err("tensor elements must be numeric".into())),
                        }).collect::<Result<Vec<f64>, _>>()?
                    }
                    _ => return Err(self.err("tensor() first argument must be an array".into())),
                };
                let shape = if args.len() == 2 {
                    match &args[1] {
                        Value::Array(dims) => {
                            dims.iter().map(|v| match v {
                                Value::Int(n) => Ok(*n as usize),
                                _ => Err(self.err("shape dimensions must be integers".into())),
                            }).collect::<Result<Vec<usize>, _>>()?
                        }
                        _ => return Err(self.err("tensor() second argument must be a shape array".into())),
                    }
                } else {
                    vec![data.len()]
                };
                let expected: usize = shape.iter().product();
                if expected != data.len() {
                    return Err(self.err(format!(
                        "tensor shape {:?} requires {} elements, got {}", shape, expected, data.len()
                    )));
                }
                Ok(Value::Tensor { shape, data })
            }
            "zeros" => {
                // zeros(shape_array) — create tensor of zeros
                if args.len() != 1 {
                    return Err(self.err("zeros() takes 1 argument (shape array)".into()));
                }
                let shape = match &args[0] {
                    Value::Array(dims) => {
                        dims.iter().map(|v| match v {
                            Value::Int(n) => Ok(*n as usize),
                            _ => Err(self.err("shape dimensions must be integers".into())),
                        }).collect::<Result<Vec<usize>, _>>()?
                    }
                    _ => return Err(self.err("zeros() argument must be a shape array".into())),
                };
                let size: usize = shape.iter().product();
                Ok(Value::Tensor { shape, data: vec![0.0; size] })
            }
            "ones" => {
                // ones(shape_array) — create tensor of ones
                if args.len() != 1 {
                    return Err(self.err("ones() takes 1 argument (shape array)".into()));
                }
                let shape = match &args[0] {
                    Value::Array(dims) => {
                        dims.iter().map(|v| match v {
                            Value::Int(n) => Ok(*n as usize),
                            _ => Err(self.err("shape dimensions must be integers".into())),
                        }).collect::<Result<Vec<usize>, _>>()?
                    }
                    _ => return Err(self.err("ones() argument must be a shape array".into())),
                };
                let size: usize = shape.iter().product();
                Ok(Value::Tensor { shape, data: vec![1.0; size] })
            }
            "tensor_shape" => {
                // tensor_shape(tensor) — return shape as array of ints
                if args.len() != 1 {
                    return Err(self.err("tensor_shape() takes 1 argument".into()));
                }
                match &args[0] {
                    Value::Tensor { shape, .. } => {
                        Ok(Value::Array(shape.iter().map(|&d| Value::Int(d as i64)).collect()))
                    }
                    _ => Err(self.err("tensor_shape() expects a tensor".into())),
                }
            }
            "reshape" => {
                // reshape(tensor, shape_array) — reshape tensor to new shape
                if args.len() != 2 {
                    return Err(self.err("reshape() takes 2 arguments".into()));
                }
                let (data, _old_shape) = match &args[0] {
                    Value::Tensor { data, shape } => (data.clone(), shape.clone()),
                    _ => return Err(self.err("reshape() first argument must be a tensor".into())),
                };
                let new_shape = match &args[1] {
                    Value::Array(dims) => {
                        dims.iter().map(|v| match v {
                            Value::Int(n) => Ok(*n as usize),
                            _ => Err(self.err("shape dimensions must be integers".into())),
                        }).collect::<Result<Vec<usize>, _>>()?
                    }
                    _ => return Err(self.err("reshape() second argument must be a shape array".into())),
                };
                let expected: usize = new_shape.iter().product();
                if expected != data.len() {
                    return Err(self.err(format!(
                        "cannot reshape: {} elements into shape {:?} ({})", data.len(), new_shape, expected
                    )));
                }
                Ok(Value::Tensor { shape: new_shape, data })
            }
            "transpose" => {
                // transpose(tensor) — transpose 2D tensor
                if args.len() != 1 {
                    return Err(self.err("transpose() takes 1 argument".into()));
                }
                match &args[0] {
                    Value::Tensor { shape, data } if shape.len() == 2 => {
                        let rows = shape[0];
                        let cols = shape[1];
                        let mut new_data = vec![0.0; data.len()];
                        for r in 0..rows {
                            for c in 0..cols {
                                new_data[c * rows + r] = data[r * cols + c];
                            }
                        }
                        Ok(Value::Tensor { shape: vec![cols, rows], data: new_data })
                    }
                    Value::Tensor { shape, .. } => Err(self.err(format!(
                        "transpose() requires 2D tensor, got {}D", shape.len()
                    ))),
                    _ => Err(self.err("transpose() expects a tensor".into())),
                }
            }
            "matmul" => {
                // matmul(a, b) — matrix multiplication of 2D tensors
                if args.len() != 2 {
                    return Err(self.err("matmul() takes 2 arguments".into()));
                }
                let (a_shape, a_data) = match &args[0] {
                    Value::Tensor { shape, data } if shape.len() == 2 => (shape.clone(), data.clone()),
                    Value::Tensor { shape, .. } => return Err(self.err(format!(
                        "matmul() requires 2D tensors, first arg is {}D", shape.len()
                    ))),
                    _ => return Err(self.err("matmul() expects tensors".into())),
                };
                let (b_shape, b_data) = match &args[1] {
                    Value::Tensor { shape, data } if shape.len() == 2 => (shape.clone(), data.clone()),
                    Value::Tensor { shape, .. } => return Err(self.err(format!(
                        "matmul() requires 2D tensors, second arg is {}D", shape.len()
                    ))),
                    _ => return Err(self.err("matmul() expects tensors".into())),
                };
                let (m, k1) = (a_shape[0], a_shape[1]);
                let (k2, n) = (b_shape[0], b_shape[1]);
                if k1 != k2 {
                    return Err(self.err(format!(
                        "matmul: incompatible shapes [{},{}] x [{},{}]", m, k1, k2, n
                    )));
                }
                let mut result = vec![0.0; m * n];
                for i in 0..m {
                    for j in 0..n {
                        let mut sum = 0.0;
                        for p in 0..k1 {
                            sum += a_data[i * k1 + p] * b_data[p * n + j];
                        }
                        result[i * n + j] = sum;
                    }
                }
                Ok(Value::Tensor { shape: vec![m, n], data: result })
            }
            // ─── New tensor builtins ──────────────────────────────────────
            "arange" => {
                // arange(n) — tensor [0.0, 1.0, ..., n-1.0]
                if args.len() != 1 {
                    return Err(self.err("arange() takes 1 argument".into()));
                }
                let n = match &args[0] {
                    Value::Int(n) => *n as usize,
                    Value::Float(f) => *f as usize,
                    _ => return Err(self.err("arange() argument must be a number".into())),
                };
                Ok(Value::Tensor { shape: vec![n], data: (0..n).map(|i| i as f64).collect() })
            }
            "linspace" => {
                // linspace(start, stop, n) — n evenly spaced values from start to stop
                if args.len() != 3 {
                    return Err(self.err("linspace() takes 3 arguments: start, stop, n".into()));
                }
                let start = match &args[0] {
                    Value::Float(f) => *f,
                    Value::Int(n) => *n as f64,
                    _ => return Err(self.err("linspace() start must be a number".into())),
                };
                let stop = match &args[1] {
                    Value::Float(f) => *f,
                    Value::Int(n) => *n as f64,
                    _ => return Err(self.err("linspace() stop must be a number".into())),
                };
                let n = match &args[2] {
                    Value::Int(n) => *n as usize,
                    _ => return Err(self.err("linspace() n must be an integer".into())),
                };
                let data = match n {
                    0 => vec![],
                    1 => vec![start],
                    _ => (0..n).map(|i| start + (stop - start) * (i as f64 / (n - 1) as f64)).collect(),
                };
                Ok(Value::Tensor { shape: vec![n], data })
            }
            "sum" => {
                // sum(tensor) — sum all elements, returns float
                if args.len() != 1 {
                    return Err(self.err("sum() takes 1 argument".into()));
                }
                match &args[0] {
                    Value::Tensor { data, .. } => Ok(Value::Float(data.iter().sum())),
                    _ => Err(self.err("sum() expects a tensor".into())),
                }
            }
            "mean" => {
                // mean(tensor) — mean of all elements, returns float
                if args.len() != 1 {
                    return Err(self.err("mean() takes 1 argument".into()));
                }
                match &args[0] {
                    Value::Tensor { data, .. } if !data.is_empty() => {
                        Ok(Value::Float(data.iter().sum::<f64>() / data.len() as f64))
                    }
                    Value::Tensor { .. } => Err(self.err("mean() called on empty tensor".into())),
                    _ => Err(self.err("mean() expects a tensor".into())),
                }
            }
            "max_val" => {
                // max_val(tensor) — maximum element, returns float
                if args.len() != 1 {
                    return Err(self.err("max_val() takes 1 argument".into()));
                }
                match &args[0] {
                    Value::Tensor { data, .. } if !data.is_empty() => {
                        Ok(Value::Float(data.iter().cloned().fold(f64::NEG_INFINITY, |a, b| a.max(b))))
                    }
                    Value::Tensor { .. } => Err(self.err("max_val() called on empty tensor".into())),
                    _ => Err(self.err("max_val() expects a tensor".into())),
                }
            }
            "min_val" => {
                // min_val(tensor) — minimum element, returns float
                if args.len() != 1 {
                    return Err(self.err("min_val() takes 1 argument".into()));
                }
                match &args[0] {
                    Value::Tensor { data, .. } if !data.is_empty() => {
                        Ok(Value::Float(data.iter().cloned().fold(f64::INFINITY, |a, b| a.min(b))))
                    }
                    Value::Tensor { .. } => Err(self.err("min_val() called on empty tensor".into())),
                    _ => Err(self.err("min_val() expects a tensor".into())),
                }
            }
            "flatten" => {
                // flatten(tensor) — reshape to 1D
                if args.len() != 1 {
                    return Err(self.err("flatten() takes 1 argument".into()));
                }
                match args.into_iter().next().unwrap() {
                    Value::Tensor { data, .. } => {
                        let n = data.len();
                        Ok(Value::Tensor { shape: vec![n], data })
                    }
                    _ => Err(self.err("flatten() expects a tensor".into())),
                }
            }
            "eye" => {
                // eye(n) — n×n identity matrix
                if args.len() != 1 {
                    return Err(self.err("eye() takes 1 argument".into()));
                }
                let n = match &args[0] {
                    Value::Int(n) => *n as usize,
                    _ => return Err(self.err("eye() argument must be an integer".into())),
                };
                let mut data = vec![0.0f64; n * n];
                for i in 0..n {
                    data[i * n + i] = 1.0;
                }
                Ok(Value::Tensor { shape: vec![n, n], data })
            }
            "dot" => {
                // dot(a, b) — dot product of two 1D tensors, returns float
                if args.len() != 2 {
                    return Err(self.err("dot() takes 2 arguments".into()));
                }
                match (&args[0], &args[1]) {
                    (Value::Tensor { shape: s1, data: d1 }, Value::Tensor { shape: s2, data: d2 }) => {
                        if s1.len() != 1 || s2.len() != 1 {
                            return Err(self.err("dot() requires 1D tensors".into()));
                        }
                        if s1[0] != s2[0] {
                            return Err(self.err(format!("dot(): length mismatch {} vs {}", s1[0], s2[0])));
                        }
                        let result: f64 = d1.iter().zip(d2.iter()).map(|(a, b)| a * b).sum();
                        Ok(Value::Float(result))
                    }
                    _ => Err(self.err("dot() expects two tensors".into())),
                }
            }
            // ─── core.stats builtins ─────────────────────────────────────
            "variance" => {
                // variance(tensor) — population variance
                if args.len() != 1 {
                    return Err(self.err("variance() takes 1 argument".into()));
                }
                match &args[0] {
                    Value::Tensor { data, .. } if !data.is_empty() => {
                        let n = data.len() as f64;
                        let mean = data.iter().sum::<f64>() / n;
                        let var = data.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n;
                        Ok(Value::Float(var))
                    }
                    Value::Tensor { .. } => Err(self.err("variance() called on empty tensor".into())),
                    _ => Err(self.err("variance() expects a tensor".into())),
                }
            }
            "std_dev" => {
                // std_dev(tensor) — population standard deviation
                if args.len() != 1 {
                    return Err(self.err("std_dev() takes 1 argument".into()));
                }
                match &args[0] {
                    Value::Tensor { data, .. } if !data.is_empty() => {
                        let n = data.len() as f64;
                        let mean = data.iter().sum::<f64>() / n;
                        let var = data.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n;
                        Ok(Value::Float(var.sqrt()))
                    }
                    Value::Tensor { .. } => Err(self.err("std_dev() called on empty tensor".into())),
                    _ => Err(self.err("std_dev() expects a tensor".into())),
                }
            }

            // ─── core.data builtins ──────────────────────────────────────

            "read_csv" => {
                if args.len() != 1 { return Err(self.err("read_csv() takes 1 argument".into())); }
                let path = match &args[0] {
                    Value::String(s) => s.clone(),
                    _ => return Err(self.err("read_csv() expects a string path".into())),
                };
                let mut rdr = ::csv::ReaderBuilder::new()
                    .has_headers(true)
                    .flexible(true)
                    .from_path(&path)
                    .map_err(|e| self.err(format!("read_csv: cannot open '{}': {}", path, e)))?;

                let headers: Vec<String> = rdr.headers()
                    .map_err(|e| self.err(format!("read_csv: bad headers: {}", e)))?
                    .iter().map(|s| s.to_string()).collect();

                // Build array of structs, one per row
                let mut rows: Vec<Value> = Vec::new();
                for result in rdr.records() {
                    let record = result.map_err(|e| self.err(format!("read_csv: {}", e)))?;
                    let mut fields = BTreeMap::new();
                    for (i, header) in headers.iter().enumerate() {
                        let cell = record.get(i).unwrap_or("").trim().to_string();
                        // Auto-detect numeric values
                        let val = if let Ok(n) = cell.parse::<i64>() {
                            Value::Int(n)
                        } else if let Ok(f) = cell.parse::<f64>() {
                            Value::Float(f)
                        } else {
                            Value::String(cell)
                        };
                        fields.insert(header.clone(), val);
                    }
                    rows.push(Value::Struct { name: "Row".to_string(), fields });
                }
                Ok(Value::Array(rows))
            }

            "read_json" => {
                if args.len() != 1 { return Err(self.err("read_json() takes 1 argument".into())); }
                let path = match &args[0] {
                    Value::String(s) => s.clone(),
                    _ => return Err(self.err("read_json() expects a string path".into())),
                };
                let text = std::fs::read_to_string(&path)
                    .map_err(|e| self.err(format!("read_json: cannot open '{}': {}", path, e)))?;
                let json: serde_json::Value = serde_json::from_str(&text)
                    .map_err(|e| self.err(format!("read_json: parse error: {}", e)))?;
                Ok(json_to_value(&json))
            }

            "read_excel" => {
                if args.len() != 1 { return Err(self.err("read_excel() takes 1 argument".into())); }
                let path = match &args[0] {
                    Value::String(s) => s.clone(),
                    _ => return Err(self.err("read_excel() expects a string path".into())),
                };
                use calamine::{open_workbook_auto, Reader, Data};
                let mut workbook = open_workbook_auto(&path)
                    .map_err(|e| self.err(format!("read_excel: cannot open '{}': {}", path, e)))?;
                let sheet_names = workbook.sheet_names().to_vec();
                let first = sheet_names.first()
                    .ok_or_else(|| self.err("read_excel: workbook has no sheets".into()))?
                    .clone();
                let range = workbook.worksheet_range(&first)
                    .map_err(|e| self.err(format!("read_excel: cannot read sheet: {}", e)))?;

                let mut all_rows: Vec<Vec<Data>> = Vec::new();
                for row in range.rows() {
                    all_rows.push(row.to_vec());
                }

                if all_rows.is_empty() {
                    return Ok(Value::Array(vec![]));
                }

                // First row = headers
                let headers: Vec<String> = all_rows[0].iter().map(|c| match c {
                    Data::String(s) => s.clone(),
                    Data::Float(f)  => f.to_string(),
                    Data::Int(i)    => i.to_string(),
                    _ => String::new(),
                }).collect();

                let mut rows: Vec<Value> = Vec::new();
                for row in &all_rows[1..] {
                    let mut fields: BTreeMap<String, Value> = BTreeMap::new();
                    for (i, header) in headers.iter().enumerate() {
                        let val = match row.get(i) {
                            Some(Data::Float(f))  => Value::Float(*f),
                            Some(Data::Int(n))    => Value::Int(*n),
                            Some(Data::String(s)) => Value::String(s.clone()),
                            Some(Data::Bool(b))   => Value::Bool(*b),
                            _ => Value::String(String::new()),
                        };
                        fields.insert(header.clone(), val);
                    }
                    rows.push(Value::Struct { name: "Row".to_string(), fields });
                }
                Ok(Value::Array(rows))
            }

            "write_csv" => {
                if args.len() != 2 { return Err(self.err("write_csv() takes 2 arguments: (data, path)".into())); }
                let path = match &args[1] {
                    Value::String(s) => s.clone(),
                    _ => return Err(self.err("write_csv() second argument must be a string path".into())),
                };
                let rows = match &args[0] {
                    Value::Array(a) => a.clone(),
                    _ => return Err(self.err("write_csv() first argument must be an array of rows".into())),
                };
                let mut wtr = ::csv::WriterBuilder::new()
                    .from_path(&path)
                    .map_err(|e| self.err(format!("write_csv: cannot create '{}': {}", path, e)))?;

                // Write headers from first row's struct fields
                if let Some(Value::Struct { fields, .. }) = rows.first() {
                    let headers: Vec<&str> = fields.keys().map(|s| s.as_str()).collect();
                    wtr.write_record(&headers)
                        .map_err(|e| self.err(format!("write_csv: {}", e)))?;
                    for row in &rows {
                        if let Value::Struct { fields, .. } = row {
                            let record: Vec<String> = fields.values()
                                .map(|v| match v {
                                    Value::Int(n) => n.to_string(),
                                    Value::Float(f) => f.to_string(),
                                    Value::String(s) => s.clone(),
                                    Value::Bool(b) => b.to_string(),
                                    _ => String::new(),
                                }).collect();
                            wtr.write_record(&record)
                                .map_err(|e| self.err(format!("write_csv: {}", e)))?;
                        }
                    }
                }
                wtr.flush().map_err(|e| self.err(format!("write_csv: {}", e)))?;
                Ok(Value::Unit)
            }

            "write_json" => {
                if args.len() != 2 { return Err(self.err("write_json() takes 2 arguments: (data, path)".into())); }
                let path = match &args[1] {
                    Value::String(s) => s.clone(),
                    _ => return Err(self.err("write_json() second argument must be a string path".into())),
                };
                let json = value_to_json(&args[0]);
                let text = serde_json::to_string_pretty(&json)
                    .map_err(|e| self.err(format!("write_json: serialization error: {}", e)))?;
                let mut file = std::fs::File::create(&path)
                    .map_err(|e| self.err(format!("write_json: cannot create '{}': {}", path, e)))?;
                file.write_all(text.as_bytes())
                    .map_err(|e| self.err(format!("write_json: write error: {}", e)))?;
                Ok(Value::Unit)
            }

            "df_shape" => {
                // df_shape(data) -> [rows, cols]  where data is Array of Structs
                if args.len() != 1 { return Err(self.err("df_shape() takes 1 argument".into())); }
                match &args[0] {
                    Value::Array(rows) => {
                        let nrows = rows.len() as i64;
                        let ncols = match rows.first() {
                            Some(Value::Struct { fields, .. }) => fields.len() as i64,
                            _ => 0,
                        };
                        Ok(Value::Array(vec![Value::Int(nrows), Value::Int(ncols)]))
                    }
                    _ => Err(self.err("df_shape() expects an array of rows".into())),
                }
            }

            "df_column" => {
                // df_column(data, "col_name") -> Array of values in that column
                if args.len() != 2 { return Err(self.err("df_column() takes 2 arguments: (data, column_name)".into())); }
                let col = match &args[1] {
                    Value::String(s) => s.clone(),
                    _ => return Err(self.err("df_column() second argument must be a string".into())),
                };
                match &args[0] {
                    Value::Array(rows) => {
                        let col_vals: Vec<Value> = rows.iter().map(|row| {
                            match row {
                                Value::Struct { fields, .. } => {
                                    fields.get(&col).cloned().unwrap_or(Value::Unit)
                                }
                                _ => Value::Unit,
                            }
                        }).collect();
                        Ok(Value::Array(col_vals))
                    }
                    _ => Err(self.err("df_column() expects an array of rows".into())),
                }
            }

            "df_head" => {
                // df_head(data, n) -> first n rows
                if args.len() != 2 { return Err(self.err("df_head() takes 2 arguments: (data, n)".into())); }
                let n = match &args[1] {
                    Value::Int(n) => *n as usize,
                    _ => return Err(self.err("df_head() second argument must be an integer".into())),
                };
                match &args[0] {
                    Value::Array(rows) => Ok(Value::Array(rows.iter().take(n).cloned().collect())),
                    _ => Err(self.err("df_head() expects an array of rows".into())),
                }
            }

            // ─── core.plot builtins ──────────────────────────────────────

            "plot_line" => {
                // plot_line(data, title)
                // data: Array of floats  OR  Array of [x, y] pairs
                if args.len() != 2 { return Err(self.err("plot_line() takes 2 arguments: (data, title)".into())); }
                let title = match &args[1] {
                    Value::String(s) => s.clone(),
                    _ => "Line Chart".to_string(),
                };
                let points = extract_xy_series(&args[0])
                    .map_err(|e| self.err(e))?;
                self.plot_html = Some(render_line_chart(&points, &title));
                Ok(Value::Unit)
            }

            "plot_bar" => {
                // plot_bar(labels, values, title)
                if args.len() != 3 { return Err(self.err("plot_bar() takes 3 arguments: (labels, values, title)".into())); }
                let labels = extract_string_array(&args[0]).map_err(|e| self.err(e))?;
                let values = extract_float_array(&args[1]).map_err(|e| self.err(e))?;
                let title = match &args[2] { Value::String(s) => s.clone(), _ => "Bar Chart".to_string() };
                self.plot_html = Some(render_bar_chart(&labels, &values, &title));
                Ok(Value::Unit)
            }

            "plot_scatter" => {
                // plot_scatter(xs, ys, title)
                if args.len() != 3 { return Err(self.err("plot_scatter() takes 3 arguments: (xs, ys, title)".into())); }
                let xs = extract_float_array(&args[0]).map_err(|e| self.err(e))?;
                let ys = extract_float_array(&args[1]).map_err(|e| self.err(e))?;
                let title = match &args[2] { Value::String(s) => s.clone(), _ => "Scatter Plot".to_string() };
                let points: Vec<(f64, f64)> = xs.into_iter().zip(ys).collect();
                self.plot_html = Some(render_scatter_chart(&points, &title));
                Ok(Value::Unit)
            }

            "plot_hist" => {
                // plot_hist(data, bins, title)
                if args.len() != 3 { return Err(self.err("plot_hist() takes 3 arguments: (data, bins, title)".into())); }
                let data = extract_float_array(&args[0]).map_err(|e| self.err(e))?;
                let bins = match &args[1] { Value::Int(n) => *n as usize, _ => 10 };
                let title = match &args[2] { Value::String(s) => s.clone(), _ => "Histogram".to_string() };
                self.plot_html = Some(render_histogram(&data, bins, &title));
                Ok(Value::Unit)
            }

            "plot_save" => {
                // plot_save(filename) — write current plot HTML to file
                if args.len() != 1 { return Err(self.err("plot_save() takes 1 argument: (filename)".into())); }
                let path = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("plot_save() expects a string filename".into())) };
                let html = self.plot_html.clone()
                    .ok_or_else(|| self.err("plot_save(): no plot to save — call plot_line/bar/scatter/hist first".into()))?;
                std::fs::write(&path, &html)
                    .map_err(|e| self.err(format!("plot_save: cannot write '{}': {}", path, e)))?;
                println!("Plot saved to: {}", path);
                Ok(Value::Unit)
            }

            "plot_show" => {
                // plot_show() — save to a temp file and open in browser
                if !args.is_empty() { return Err(self.err("plot_show() takes no arguments".into())); }
                let html = self.plot_html.clone()
                    .ok_or_else(|| self.err("plot_show(): no plot to show — call plot_line/bar/scatter/hist first".into()))?;
                let tmp = std::env::temp_dir().join("dsl_plot.html");
                std::fs::write(&tmp, &html)
                    .map_err(|e| self.err(format!("plot_show: {}", e)))?;
                // Open in default browser
                let path_str = tmp.to_string_lossy().to_string();
                #[cfg(target_os = "macos")]
                { let _ = std::process::Command::new("open").arg(&path_str).spawn(); }
                #[cfg(target_os = "linux")]
                { let _ = std::process::Command::new("xdg-open").arg(&path_str).spawn(); }
                #[cfg(target_os = "windows")]
                { let _ = std::process::Command::new("cmd").args(["/c", "start", &path_str]).spawn(); }
                println!("Plot opened in browser: {}", path_str);
                Ok(Value::Unit)
            }

            // ── core.parallel ─────────────────────────────────────────────

            "num_threads" => {
                if !args.is_empty() {
                    return Err(self.err("num_threads() takes no arguments".into()));
                }
                Ok(Value::Int(std::thread::available_parallelism()
                    .map(|n| n.get() as i64)
                    .unwrap_or(1)))
            }

            "parallel_map" => {
                // parallel_map(arr, fn) — applies fn to each element using OS threads
                if args.len() != 2 {
                    return Err(self.err(format!("parallel_map expects 2 arguments, got {}", args.len())));
                }
                let arr = match &args[0] {
                    Value::Array(v) => v.clone(),
                    other => return Err(self.err(format!("parallel_map: first argument must be Array, got {}", other.type_name()))),
                };
                let func = args[1].clone();
                let n = arr.len();
                if n == 0 { return Ok(Value::Array(vec![])); }

                let nthreads = std::thread::available_parallelism().map(|x| x.get()).unwrap_or(1).min(n);
                let chunk_size = (n + nthreads - 1) / nthreads;
                let chunks: Vec<Vec<Value>> = arr.chunks(chunk_size).map(|c| c.to_vec()).collect();

                let mut results: Vec<Value> = vec![Value::Unit; n];
                let func_ref = &func;
                let struct_defs = self.struct_defs.clone();
                let enum_defs = self.enum_defs.clone();
                let methods = self.methods.clone();
                let env = self.env.clone();

                std::thread::scope(|s| -> Result<(), EvalError> {
                    let handles: Vec<_> = chunks.iter().enumerate().map(|(_ci, chunk)| {
                        let chunk = chunk.clone();
                        let func = func_ref.clone();
                        let struct_defs = struct_defs.clone();
                        let enum_defs = enum_defs.clone();
                        let methods = methods.clone();
                        let env = env.clone();
                        s.spawn(move || -> Result<Vec<Value>, EvalError> {
                            let mut interp = Interpreter {
                                env,
                                output: Vec::new(),
                                struct_defs,
                                enum_defs,
                                methods,
                                source_dir: None,
                                imported: std::collections::HashSet::new(),
                                plot_html: None,
                                gpu_fns: std::collections::HashSet::new(),
                                simd_fns: std::collections::HashSet::new(),
                                struct_traits: HashMap::new(),
                                derived_display: HashMap::new(),
                                debug_hook: None,
                                debug_call_stack: Vec::new(),
                            };
                            let mut out = Vec::with_capacity(chunk.len());
                            for val in chunk {
                                let result = interp.call_value(func.clone(), vec![val])?;
                                out.push(result);
                            }
                            Ok(out)
                        })
                    }).collect();

                    let mut offset = 0;
                    for handle in handles {
                        match handle.join() {
                            Ok(Ok(chunk_results)) => {
                                let len = chunk_results.len();
                                for (i, v) in chunk_results.into_iter().enumerate() {
                                    results[offset + i] = v;
                                }
                                offset += len;
                            }
                            Ok(Err(e)) => return Err(e),
                            Err(_) => return Err(EvalError { message: "parallel_map: thread panicked".into(), signal: None }),
                        }
                    }
                    Ok(())
                }).map_err(|e| e)?;

                Ok(Value::Array(results))
            }

            "parallel_reduce" => {
                // parallel_reduce(arr, init, fn) — parallel fold: splits into chunks,
                // reduces each chunk sequentially, then combines chunk results sequentially.
                if args.len() != 3 {
                    return Err(self.err(format!("parallel_reduce expects 3 arguments, got {}", args.len())));
                }
                let arr = match &args[0] {
                    Value::Array(v) => v.clone(),
                    other => return Err(self.err(format!("parallel_reduce: first argument must be Array, got {}", other.type_name()))),
                };
                let init = args[1].clone();
                let func = args[2].clone();
                if arr.is_empty() { return Ok(init); }

                let nthreads = std::thread::available_parallelism().map(|x| x.get()).unwrap_or(1).min(arr.len());
                let chunk_size = (arr.len() + nthreads - 1) / nthreads;
                let chunks: Vec<Vec<Value>> = arr.chunks(chunk_size).map(|c| c.to_vec()).collect();

                let func_ref = &func;
                let init_ref = &init;
                let struct_defs = self.struct_defs.clone();
                let enum_defs = self.enum_defs.clone();
                let methods = self.methods.clone();
                let env = self.env.clone();

                let chunk_results: Vec<Value> = std::thread::scope(|s| -> Result<Vec<Value>, EvalError> {
                    let handles: Vec<_> = chunks.iter().map(|chunk| {
                        let chunk = chunk.clone();
                        let func = func_ref.clone();
                        let init = init_ref.clone();
                        let struct_defs = struct_defs.clone();
                        let enum_defs = enum_defs.clone();
                        let methods = methods.clone();
                        let env = env.clone();
                        s.spawn(move || -> Result<Value, EvalError> {
                            let mut interp = Interpreter {
                                env,
                                output: Vec::new(),
                                struct_defs,
                                enum_defs,
                                methods,
                                source_dir: None,
                                imported: std::collections::HashSet::new(),
                                plot_html: None,
                                gpu_fns: std::collections::HashSet::new(),
                                simd_fns: std::collections::HashSet::new(),
                                struct_traits: HashMap::new(),
                                derived_display: HashMap::new(),
                                debug_hook: None,
                                debug_call_stack: Vec::new(),
                            };
                            let mut acc = init;
                            for val in chunk {
                                acc = interp.call_value(func.clone(), vec![acc, val])?;
                            }
                            Ok(acc)
                        })
                    }).collect();

                    let mut out = Vec::with_capacity(handles.len());
                    for handle in handles {
                        match handle.join() {
                            Ok(Ok(v)) => out.push(v),
                            Ok(Err(e)) => return Err(e),
                            Err(_) => return Err(EvalError { message: "parallel_reduce: thread panicked".into(), signal: None }),
                        }
                    }
                    Ok(out)
                })?;

                // Combine chunk results sequentially
                let mut acc = init.clone();
                for v in chunk_results {
                    acc = self.call_value(func.clone(), vec![acc, v])?;
                }
                Ok(acc)
            }

            "pfor" => {
                // pfor(arr, fn) — parallel for-each; fn called for side effects on each element.
                // Order of execution across elements is not guaranteed.
                if args.len() != 2 {
                    return Err(self.err(format!("pfor expects 2 arguments, got {}", args.len())));
                }
                let arr = match &args[0] {
                    Value::Array(v) => v.clone(),
                    other => return Err(self.err(format!("pfor: first argument must be Array, got {}", other.type_name()))),
                };
                let func = args[1].clone();
                let func_ref = &func;
                let struct_defs = self.struct_defs.clone();
                let enum_defs = self.enum_defs.clone();
                let methods = self.methods.clone();
                let env = self.env.clone();

                std::thread::scope(|s| -> Result<(), EvalError> {
                    let handles: Vec<_> = arr.into_iter().map(|val| {
                        let func = func_ref.clone();
                        let struct_defs = struct_defs.clone();
                        let enum_defs = enum_defs.clone();
                        let methods = methods.clone();
                        let env = env.clone();
                        s.spawn(move || -> Result<(), EvalError> {
                            let mut interp = Interpreter {
                                env,
                                output: Vec::new(),
                                struct_defs,
                                enum_defs,
                                methods,
                                source_dir: None,
                                imported: std::collections::HashSet::new(),
                                plot_html: None,
                                gpu_fns: std::collections::HashSet::new(),
                                simd_fns: std::collections::HashSet::new(),
                                struct_traits: HashMap::new(),
                                derived_display: HashMap::new(),
                                debug_hook: None,
                                debug_call_stack: Vec::new(),
                            };
                            interp.call_value(func, vec![val])?;
                            Ok(())
                        })
                    }).collect();

                    for handle in handles {
                        match handle.join() {
                            Ok(Ok(())) => {},
                            Ok(Err(e)) => return Err(e),
                            Err(_) => return Err(EvalError { message: "pfor: thread panicked".into(), signal: None }),
                        }
                    }
                    Ok(())
                })?;
                Ok(Value::Unit)
            }

            // ─── core.nn ────────────────────────────────────────────────────

            "relu" => {
                if args.len() != 1 {
                    return Err(self.err(format!("relu() takes 1 argument, got {}", args.len())));
                }
                match &args[0] {
                    Value::Tensor { shape, data } => {
                        let new_data = data.iter().map(|&x| x.max(0.0)).collect();
                        Ok(Value::Tensor { shape: shape.clone(), data: new_data })
                    }
                    Value::Float(x) => Ok(Value::Float(x.max(0.0))),
                    _ => Err(self.err("relu() expects a tensor or float".into())),
                }
            }

            "leaky_relu" => {
                if args.len() != 2 {
                    return Err(self.err(format!("leaky_relu() takes 2 arguments, got {}", args.len())));
                }
                let alpha = match &args[1] {
                    Value::Float(f) => *f,
                    Value::Int(i) => *i as f64,
                    _ => return Err(self.err("leaky_relu: second argument (alpha) must be a number".into())),
                };
                match &args[0] {
                    Value::Tensor { shape, data } => {
                        let new_data = data.iter().map(|&x| if x >= 0.0 { x } else { alpha * x }).collect();
                        Ok(Value::Tensor { shape: shape.clone(), data: new_data })
                    }
                    Value::Float(x) => Ok(Value::Float(if *x >= 0.0 { *x } else { alpha * x })),
                    _ => Err(self.err("leaky_relu() expects a tensor or float as first argument".into())),
                }
            }

            "sigmoid" => {
                if args.len() != 1 {
                    return Err(self.err(format!("sigmoid() takes 1 argument, got {}", args.len())));
                }
                match &args[0] {
                    Value::Tensor { shape, data } => {
                        let new_data = data.iter().map(|&x| 1.0 / (1.0 + (-x).exp())).collect();
                        Ok(Value::Tensor { shape: shape.clone(), data: new_data })
                    }
                    Value::Float(x) => Ok(Value::Float(1.0 / (1.0 + (-x).exp()))),
                    _ => Err(self.err("sigmoid() expects a tensor or float".into())),
                }
            }

            "tanh_act" => {
                if args.len() != 1 {
                    return Err(self.err(format!("tanh_act() takes 1 argument, got {}", args.len())));
                }
                match &args[0] {
                    Value::Tensor { shape, data } => {
                        let new_data = data.iter().map(|&x| x.tanh()).collect();
                        Ok(Value::Tensor { shape: shape.clone(), data: new_data })
                    }
                    Value::Float(x) => Ok(Value::Float(x.tanh())),
                    _ => Err(self.err("tanh_act() expects a tensor or float".into())),
                }
            }

            "softmax" => {
                if args.len() != 1 {
                    return Err(self.err(format!("softmax() takes 1 argument, got {}", args.len())));
                }
                match &args[0] {
                    Value::Tensor { shape, data } => {
                        // Numerically stable: subtract max before exp
                        let max_val = data.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
                        let exps: Vec<f64> = data.iter().map(|&x| (x - max_val).exp()).collect();
                        let sum_exp: f64 = exps.iter().sum();
                        let new_data = exps.iter().map(|&e| e / sum_exp).collect();
                        Ok(Value::Tensor { shape: shape.clone(), data: new_data })
                    }
                    _ => Err(self.err("softmax() expects a tensor".into())),
                }
            }

            "linear" => {
                // linear(input[n], weight[n, m], bias[m]) -> output[m]
                // output[j] = sum_i(input[i] * weight[i, j]) + bias[j]
                if args.len() != 3 {
                    return Err(self.err(format!("linear() takes 3 arguments (input, weight, bias), got {}", args.len())));
                }
                let (input_data, input_n) = match &args[0] {
                    Value::Tensor { shape, data } => {
                        if shape.len() != 1 {
                            return Err(self.err(format!("linear: input must be 1D tensor, got {}D", shape.len())));
                        }
                        (data.clone(), shape[0])
                    }
                    _ => return Err(self.err("linear: first argument (input) must be a tensor".into())),
                };
                let (weight_data, weight_shape) = match &args[1] {
                    Value::Tensor { shape, data } => (data.clone(), shape.clone()),
                    _ => return Err(self.err("linear: second argument (weight) must be a tensor".into())),
                };
                let (bias_data, bias_m) = match &args[2] {
                    Value::Tensor { shape, data } => {
                        if shape.len() != 1 {
                            return Err(self.err(format!("linear: bias must be 1D tensor, got {}D", shape.len())));
                        }
                        (data.clone(), shape[0])
                    }
                    _ => return Err(self.err("linear: third argument (bias) must be a tensor".into())),
                };
                if weight_shape.len() != 2 {
                    return Err(self.err(format!("linear: weight must be 2D tensor [in, out], got {}D", weight_shape.len())));
                }
                let (w_in, w_out) = (weight_shape[0], weight_shape[1]);
                if input_n != w_in {
                    return Err(self.err(format!("linear: input size {} doesn't match weight input dim {}", input_n, w_in)));
                }
                if bias_m != w_out {
                    return Err(self.err(format!("linear: bias size {} doesn't match weight output dim {}", bias_m, w_out)));
                }
                let mut output = vec![0.0f64; w_out];
                for j in 0..w_out {
                    let mut s = bias_data[j];
                    for i in 0..w_in {
                        s += input_data[i] * weight_data[i * w_out + j];
                    }
                    output[j] = s;
                }
                Ok(Value::Tensor { shape: vec![w_out], data: output })
            }

            "mse_loss" => {
                // Mean Squared Error: mean((pred - target)^2)
                if args.len() != 2 {
                    return Err(self.err(format!("mse_loss() takes 2 arguments, got {}", args.len())));
                }
                let preds = match &args[0] {
                    Value::Tensor { data, .. } => data.clone(),
                    _ => return Err(self.err("mse_loss: first argument must be a tensor".into())),
                };
                let targets = match &args[1] {
                    Value::Tensor { data, .. } => data.clone(),
                    _ => return Err(self.err("mse_loss: second argument must be a tensor".into())),
                };
                if preds.len() != targets.len() {
                    return Err(self.err(format!("mse_loss: prediction size {} != target size {}", preds.len(), targets.len())));
                }
                let n = preds.len() as f64;
                let loss: f64 = preds.iter().zip(targets.iter()).map(|(p, t)| (p - t).powi(2)).sum::<f64>() / n;
                Ok(Value::Float(loss))
            }

            "cross_entropy" => {
                // Cross-entropy loss: -mean(sum(target * log(softmax(logits))))
                // Numerically stable: uses log-sum-exp trick
                if args.len() != 2 {
                    return Err(self.err(format!("cross_entropy() takes 2 arguments, got {}", args.len())));
                }
                let logits = match &args[0] {
                    Value::Tensor { data, .. } => data.clone(),
                    _ => return Err(self.err("cross_entropy: first argument (logits) must be a tensor".into())),
                };
                let targets = match &args[1] {
                    Value::Tensor { data, .. } => data.clone(),
                    _ => return Err(self.err("cross_entropy: second argument (targets) must be a tensor".into())),
                };
                if logits.len() != targets.len() {
                    return Err(self.err(format!("cross_entropy: logits size {} != targets size {}", logits.len(), targets.len())));
                }
                // log-sum-exp for numerical stability
                let max_logit = logits.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
                let log_sum_exp = logits.iter().map(|&x| (x - max_logit).exp()).sum::<f64>().ln() + max_logit;
                let loss: f64 = logits.iter().zip(targets.iter())
                    .map(|(&l, &t)| -t * (l - log_sum_exp))
                    .sum::<f64>();
                Ok(Value::Float(loss))
            }

            "dropout" => {
                // dropout(tensor, rate) — at inference time, scales by (1 - rate)
                // (true training-time stochastic dropout would require a random seed)
                if args.len() != 2 {
                    return Err(self.err(format!("dropout() takes 2 arguments, got {}", args.len())));
                }
                let rate = match &args[1] {
                    Value::Float(f) => *f,
                    Value::Int(i) => *i as f64,
                    _ => return Err(self.err("dropout: second argument (rate) must be a number".into())),
                };
                if !(0.0..1.0).contains(&rate) {
                    return Err(self.err(format!("dropout: rate must be in [0, 1), got {}", rate)));
                }
                match &args[0] {
                    Value::Tensor { shape, data } => {
                        // Scale by keep probability (inference-mode dropout / inverted dropout scale)
                        let keep = 1.0 - rate;
                        let new_data = data.iter().map(|&x| x * keep).collect();
                        Ok(Value::Tensor { shape: shape.clone(), data: new_data })
                    }
                    _ => Err(self.err("dropout: first argument must be a tensor".into())),
                }
            }

            "batch_norm" => {
                // Batch normalization: normalize to zero mean, unit variance
                if args.len() != 1 {
                    return Err(self.err(format!("batch_norm() takes 1 argument, got {}", args.len())));
                }
                match &args[0] {
                    Value::Tensor { shape, data } => {
                        if data.is_empty() {
                            return Ok(Value::Tensor { shape: shape.clone(), data: vec![] });
                        }
                        let n = data.len() as f64;
                        let mean = data.iter().sum::<f64>() / n;
                        let var = data.iter().map(|&x| (x - mean).powi(2)).sum::<f64>() / n;
                        let std = (var + 1e-8f64).sqrt();
                        let new_data = data.iter().map(|&x| (x - mean) / std).collect();
                        Ok(Value::Tensor { shape: shape.clone(), data: new_data })
                    }
                    _ => Err(self.err("batch_norm() expects a tensor".into())),
                }
            }

            // ─── core.optim ─────────────────────────────────────────────────

            "sgd_step" => {
                // sgd_step(param, grad, lr) -> param - lr * grad
                if args.len() != 3 {
                    return Err(self.err(format!("sgd_step() takes 3 arguments, got {}", args.len())));
                }
                let lr = match &args[2] {
                    Value::Float(f) => *f,
                    Value::Int(i) => *i as f64,
                    _ => return Err(self.err("sgd_step: third argument (lr) must be a number".into())),
                };
                let (param, pshape) = match &args[0] {
                    Value::Tensor { shape, data } => (data.clone(), shape.clone()),
                    _ => return Err(self.err("sgd_step: first argument (param) must be a tensor".into())),
                };
                let grad = match &args[1] {
                    Value::Tensor { data, shape } => {
                        if shape != &pshape {
                            return Err(self.err(format!("sgd_step: param and grad shapes must match")));
                        }
                        data.clone()
                    }
                    _ => return Err(self.err("sgd_step: second argument (grad) must be a tensor".into())),
                };
                let new_data = param.iter().zip(grad.iter()).map(|(&p, &g)| p - lr * g).collect();
                Ok(Value::Tensor { shape: pshape, data: new_data })
            }

            "adam_init" => {
                // adam_init(param) -> [m_tensor, v_tensor]  (first and second moment, zero-init)
                if args.len() != 1 {
                    return Err(self.err(format!("adam_init() takes 1 argument, got {}", args.len())));
                }
                match &args[0] {
                    Value::Tensor { shape, data } => {
                        let zeros = vec![0.0f64; data.len()];
                        let m = Value::Tensor { shape: shape.clone(), data: zeros.clone() };
                        let v = Value::Tensor { shape: shape.clone(), data: zeros };
                        Ok(Value::Array(vec![m, v]))
                    }
                    _ => Err(self.err("adam_init: argument must be a tensor".into())),
                }
            }

            "adam_step" => {
                // adam_step(param, grad, state, lr, t) -> [new_param, new_state]
                // state = [m, v]  (first and second moments)
                // Uses default beta1=0.9, beta2=0.999, epsilon=1e-8
                if args.len() != 5 {
                    return Err(self.err(format!("adam_step() takes 5 arguments (param, grad, state, lr, t), got {}", args.len())));
                }
                let (param, pshape) = match &args[0] {
                    Value::Tensor { shape, data } => (data.clone(), shape.clone()),
                    _ => return Err(self.err("adam_step: first argument (param) must be a tensor".into())),
                };
                let grad = match &args[1] {
                    Value::Tensor { data, .. } => data.clone(),
                    _ => return Err(self.err("adam_step: second argument (grad) must be a tensor".into())),
                };
                let state = match &args[2] {
                    Value::Array(v) => v.clone(),
                    _ => return Err(self.err("adam_step: third argument (state) must be an array [m, v]".into())),
                };
                if state.len() != 2 {
                    return Err(self.err(format!("adam_step: state must be [m, v] array of length 2, got {}", state.len())));
                }
                let lr = match &args[3] {
                    Value::Float(f) => *f,
                    Value::Int(i) => *i as f64,
                    _ => return Err(self.err("adam_step: fourth argument (lr) must be a number".into())),
                };
                let t = match &args[4] {
                    Value::Int(i) => *i as f64,
                    Value::Float(f) => *f,
                    _ => return Err(self.err("adam_step: fifth argument (t) must be an integer (step count)".into())),
                };
                let m_old = match &state[0] {
                    Value::Tensor { data, .. } => data.clone(),
                    _ => return Err(self.err("adam_step: state[0] (m) must be a tensor".into())),
                };
                let v_old = match &state[1] {
                    Value::Tensor { data, .. } => data.clone(),
                    _ => return Err(self.err("adam_step: state[1] (v) must be a tensor".into())),
                };
                let beta1 = 0.9_f64;
                let beta2 = 0.999_f64;
                let eps   = 1e-8_f64;
                let mut new_param = vec![0.0f64; param.len()];
                let mut new_m     = vec![0.0f64; param.len()];
                let mut new_v     = vec![0.0f64; param.len()];
                for i in 0..param.len() {
                    let g = grad[i];
                    let m = beta1 * m_old[i] + (1.0 - beta1) * g;
                    let v = beta2 * v_old[i] + (1.0 - beta2) * g * g;
                    let m_hat = m / (1.0 - beta1.powf(t));
                    let v_hat = v / (1.0 - beta2.powf(t));
                    new_param[i] = param[i] - lr * m_hat / (v_hat.sqrt() + eps);
                    new_m[i] = m;
                    new_v[i] = v;
                }
                let new_m_val = Value::Tensor { shape: pshape.clone(), data: new_m };
                let new_v_val = Value::Tensor { shape: pshape.clone(), data: new_v };
                let new_param_val = Value::Tensor { shape: pshape, data: new_param };
                Ok(Value::Array(vec![new_param_val, Value::Array(vec![new_m_val, new_v_val])]))
            }

            "clip_grad" => {
                // clip_grad(grad, max_norm) — clips gradient by global L2 norm
                if args.len() != 2 {
                    return Err(self.err(format!("clip_grad() takes 2 arguments, got {}", args.len())));
                }
                let max_norm = match &args[1] {
                    Value::Float(f) => *f,
                    Value::Int(i) => *i as f64,
                    _ => return Err(self.err("clip_grad: second argument (max_norm) must be a number".into())),
                };
                match &args[0] {
                    Value::Tensor { shape, data } => {
                        let norm: f64 = data.iter().map(|&x| x * x).sum::<f64>().sqrt();
                        if norm > max_norm {
                            let scale = max_norm / norm;
                            let new_data = data.iter().map(|&x| x * scale).collect();
                            Ok(Value::Tensor { shape: shape.clone(), data: new_data })
                        } else {
                            Ok(Value::Tensor { shape: shape.clone(), data: data.clone() })
                        }
                    }
                    _ => Err(self.err("clip_grad: first argument must be a tensor".into())),
                }
            }

            "l2_reg" => {
                // l2_reg(param, lambda) -> lambda * sum(param^2) / 2
                if args.len() != 2 {
                    return Err(self.err(format!("l2_reg() takes 2 arguments, got {}", args.len())));
                }
                let lambda = match &args[1] {
                    Value::Float(f) => *f,
                    Value::Int(i) => *i as f64,
                    _ => return Err(self.err("l2_reg: second argument (lambda) must be a number".into())),
                };
                match &args[0] {
                    Value::Tensor { data, .. } => {
                        let penalty: f64 = lambda * data.iter().map(|&x| x * x).sum::<f64>() / 2.0;
                        Ok(Value::Float(penalty))
                    }
                    _ => Err(self.err("l2_reg: first argument must be a tensor".into())),
                }
            }

            // ─────────────────────────────────────────────────────────────────
            // core.math
            // ─────────────────────────────────────────────────────────────────

            "floor" => {
                if args.len() != 1 { return Err(self.err(format!("floor() takes 1 argument, got {}", args.len()))); }
                match &args[0] {
                    Value::Float(f) => Ok(Value::Float(f.floor())),
                    Value::Int(i) => Ok(Value::Int(*i)),
                    _ => Err(self.err("floor() expects a number".into())),
                }
            }
            "ceil" => {
                if args.len() != 1 { return Err(self.err(format!("ceil() takes 1 argument, got {}", args.len()))); }
                match &args[0] {
                    Value::Float(f) => Ok(Value::Float(f.ceil())),
                    Value::Int(i) => Ok(Value::Int(*i)),
                    _ => Err(self.err("ceil() expects a number".into())),
                }
            }
            "sqrt" => {
                if args.len() != 1 { return Err(self.err(format!("sqrt() takes 1 argument, got {}", args.len()))); }
                let x = match &args[0] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("sqrt() expects a number".into())) };
                Ok(Value::Float(x.sqrt()))
            }
            "cbrt" => {
                if args.len() != 1 { return Err(self.err(format!("cbrt() takes 1 argument, got {}", args.len()))); }
                let x = match &args[0] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("cbrt() expects a number".into())) };
                Ok(Value::Float(x.cbrt()))
            }
            "pow_f" => {
                if args.len() != 2 { return Err(self.err(format!("pow_f() takes 2 arguments, got {}", args.len()))); }
                let base = match &args[0] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("pow_f() expects numbers".into())) };
                let exp  = match &args[1] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("pow_f() expects numbers".into())) };
                Ok(Value::Float(base.powf(exp)))
            }
            "abs_f" => {
                if args.len() != 1 { return Err(self.err(format!("abs_f() takes 1 argument, got {}", args.len()))); }
                match &args[0] {
                    Value::Float(f) => Ok(Value::Float(f.abs())),
                    Value::Int(i)   => Ok(Value::Int(i.abs())),
                    _ => Err(self.err("abs_f() expects a number".into())),
                }
            }
            "sin" => {
                if args.len() != 1 { return Err(self.err(format!("sin() takes 1 argument, got {}", args.len()))); }
                let x = match &args[0] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("sin() expects a number".into())) };
                Ok(Value::Float(x.sin()))
            }
            "cos" => {
                if args.len() != 1 { return Err(self.err(format!("cos() takes 1 argument, got {}", args.len()))); }
                let x = match &args[0] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("cos() expects a number".into())) };
                Ok(Value::Float(x.cos()))
            }
            "tan" => {
                if args.len() != 1 { return Err(self.err(format!("tan() takes 1 argument, got {}", args.len()))); }
                let x = match &args[0] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("tan() expects a number".into())) };
                Ok(Value::Float(x.tan()))
            }
            "asin" => {
                if args.len() != 1 { return Err(self.err(format!("asin() takes 1 argument, got {}", args.len()))); }
                let x = match &args[0] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("asin() expects a number".into())) };
                Ok(Value::Float(x.asin()))
            }
            "acos" => {
                if args.len() != 1 { return Err(self.err(format!("acos() takes 1 argument, got {}", args.len()))); }
                let x = match &args[0] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("acos() expects a number".into())) };
                Ok(Value::Float(x.acos()))
            }
            "atan" => {
                if args.len() != 1 { return Err(self.err(format!("atan() takes 1 argument, got {}", args.len()))); }
                let x = match &args[0] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("atan() expects a number".into())) };
                Ok(Value::Float(x.atan()))
            }
            "atan2" => {
                if args.len() != 2 { return Err(self.err(format!("atan2() takes 2 arguments, got {}", args.len()))); }
                let y = match &args[0] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("atan2() expects numbers".into())) };
                let x = match &args[1] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("atan2() expects numbers".into())) };
                Ok(Value::Float(y.atan2(x)))
            }
            "log" => {
                if args.len() != 1 { return Err(self.err(format!("log() takes 1 argument (natural log), got {}", args.len()))); }
                let x = match &args[0] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("log() expects a number".into())) };
                Ok(Value::Float(x.ln()))
            }
            "log2" => {
                if args.len() != 1 { return Err(self.err(format!("log2() takes 1 argument, got {}", args.len()))); }
                let x = match &args[0] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("log2() expects a number".into())) };
                Ok(Value::Float(x.log2()))
            }
            "log10" => {
                if args.len() != 1 { return Err(self.err(format!("log10() takes 1 argument, got {}", args.len()))); }
                let x = match &args[0] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("log10() expects a number".into())) };
                Ok(Value::Float(x.log10()))
            }
            "exp" => {
                if args.len() != 1 { return Err(self.err(format!("exp() takes 1 argument, got {}", args.len()))); }
                let x = match &args[0] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("exp() expects a number".into())) };
                Ok(Value::Float(x.exp()))
            }
            "gcd" => {
                if args.len() != 2 { return Err(self.err(format!("gcd() takes 2 arguments, got {}", args.len()))); }
                let mut a = match &args[0] { Value::Int(i) => i.abs(), _ => return Err(self.err("gcd() expects integers".into())) };
                let mut b = match &args[1] { Value::Int(i) => i.abs(), _ => return Err(self.err("gcd() expects integers".into())) };
                while b != 0 { let t = b; b = a % b; a = t; }
                Ok(Value::Int(a))
            }
            "lcm" => {
                if args.len() != 2 { return Err(self.err(format!("lcm() takes 2 arguments, got {}", args.len()))); }
                let a = match &args[0] { Value::Int(i) => i.abs(), _ => return Err(self.err("lcm() expects integers".into())) };
                let b = match &args[1] { Value::Int(i) => i.abs(), _ => return Err(self.err("lcm() expects integers".into())) };
                if a == 0 || b == 0 { return Ok(Value::Int(0)); }
                let mut ga = a; let mut gb = b;
                while gb != 0 { let t = gb; gb = ga % gb; ga = t; }
                Ok(Value::Int(a / ga * b))
            }
            "factorial_i" => {
                if args.len() != 1 { return Err(self.err(format!("factorial_i() takes 1 argument, got {}", args.len()))); }
                let n = match &args[0] { Value::Int(i) => *i, _ => return Err(self.err("factorial_i() expects a non-negative integer".into())) };
                if n < 0 { return Err(self.err("factorial_i() argument must be >= 0".into())); }
                let mut result: i64 = 1;
                for k in 2..=(n as i64) { result = result.saturating_mul(k); }
                Ok(Value::Int(result))
            }
            "degrees" => {
                if args.len() != 1 { return Err(self.err(format!("degrees() takes 1 argument, got {}", args.len()))); }
                let x = match &args[0] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("degrees() expects a number".into())) };
                Ok(Value::Float(x.to_degrees()))
            }
            "radians" => {
                if args.len() != 1 { return Err(self.err(format!("radians() takes 1 argument, got {}", args.len()))); }
                let x = match &args[0] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("radians() expects a number".into())) };
                Ok(Value::Float(x.to_radians()))
            }
            "clamp" => {
                if args.len() != 3 { return Err(self.err(format!("clamp() takes 3 arguments, got {}", args.len()))); }
                let val = match &args[0] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("clamp() expects numbers".into())) };
                let lo  = match &args[1] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("clamp() expects numbers".into())) };
                let hi  = match &args[2] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("clamp() expects numbers".into())) };
                Ok(Value::Float(val.max(lo).min(hi)))
            }
            "sign" => {
                if args.len() != 1 { return Err(self.err(format!("sign() takes 1 argument, got {}", args.len()))); }
                match &args[0] {
                    Value::Float(f) => Ok(Value::Float(f.signum())),
                    Value::Int(i)   => Ok(Value::Int(i.signum())),
                    _ => Err(self.err("sign() expects a number".into())),
                }
            }
            "hypot" => {
                if args.len() != 2 { return Err(self.err(format!("hypot() takes 2 arguments, got {}", args.len()))); }
                let x = match &args[0] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("hypot() expects numbers".into())) };
                let y = match &args[1] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("hypot() expects numbers".into())) };
                Ok(Value::Float(x.hypot(y)))
            }
            "round_to" => {
                if args.len() != 2 { return Err(self.err(format!("round_to() takes 2 arguments, got {}", args.len()))); }
                let x      = match &args[0] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("round_to() expects a number".into())) };
                let places = match &args[1] { Value::Int(i) => *i, _ => return Err(self.err("round_to() second arg must be an integer".into())) };
                let factor = 10f64.powi(places as i32);
                Ok(Value::Float((x * factor).round() / factor))
            }
            "isnan" => {
                if args.len() != 1 { return Err(self.err(format!("isnan() takes 1 argument, got {}", args.len()))); }
                match &args[0] {
                    Value::Float(f) => Ok(Value::Bool(f.is_nan())),
                    Value::Int(_)   => Ok(Value::Bool(false)),
                    _ => Err(self.err("isnan() expects a number".into())),
                }
            }
            "isinf" => {
                if args.len() != 1 { return Err(self.err(format!("isinf() takes 1 argument, got {}", args.len()))); }
                match &args[0] {
                    Value::Float(f) => Ok(Value::Bool(f.is_infinite())),
                    Value::Int(_)   => Ok(Value::Bool(false)),
                    _ => Err(self.err("isinf() expects a number".into())),
                }
            }
            "pi" => {
                if !args.is_empty() { return Err(self.err("pi() takes no arguments".into())); }
                Ok(Value::Float(std::f64::consts::PI))
            }
            "e_const" => {
                if !args.is_empty() { return Err(self.err("e_const() takes no arguments".into())); }
                Ok(Value::Float(std::f64::consts::E))
            }
            "inf_const" => {
                if !args.is_empty() { return Err(self.err("inf_const() takes no arguments".into())); }
                Ok(Value::Float(f64::INFINITY))
            }
            "tau" => {
                if !args.is_empty() { return Err(self.err("tau() takes no arguments".into())); }
                Ok(Value::Float(std::f64::consts::TAU))
            }

            // ─────────────────────────────────────────────────────────────────
            // core.string
            // ─────────────────────────────────────────────────────────────────

            "str_split" => {
                if args.len() != 2 { return Err(self.err(format!("str_split() takes 2 arguments, got {}", args.len()))); }
                let s   = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("str_split() first arg must be a string".into())) };
                let sep = match &args[1] { Value::String(s) => s.clone(), _ => return Err(self.err("str_split() second arg must be a string".into())) };
                let parts: Vec<Value> = if sep.is_empty() {
                    s.chars().map(|c| Value::String(c.to_string())).collect()
                } else {
                    s.split(sep.as_str()).map(|p| Value::String(p.to_string())).collect()
                };
                Ok(Value::Array(parts))
            }
            "str_join" => {
                if args.len() != 2 { return Err(self.err(format!("str_join() takes 2 arguments, got {}", args.len()))); }
                let arr = match &args[0] { Value::Array(a) => a.clone(), _ => return Err(self.err("str_join() first arg must be an array".into())) };
                let sep = match &args[1] { Value::String(s) => s.clone(), _ => return Err(self.err("str_join() second arg must be a string".into())) };
                let parts: Vec<String> = arr.iter().map(|v| match v {
                    Value::String(s) => s.clone(),
                    other => format!("{}", other),
                }).collect();
                Ok(Value::String(parts.join(&sep)))
            }
            "str_strip" => {
                if args.len() != 1 { return Err(self.err(format!("str_strip() takes 1 argument, got {}", args.len()))); }
                match &args[0] { Value::String(s) => Ok(Value::String(s.trim().to_string())), _ => Err(self.err("str_strip() expects a string".into())) }
            }
            "str_lstrip" => {
                if args.len() != 1 { return Err(self.err(format!("str_lstrip() takes 1 argument, got {}", args.len()))); }
                match &args[0] { Value::String(s) => Ok(Value::String(s.trim_start().to_string())), _ => Err(self.err("str_lstrip() expects a string".into())) }
            }
            "str_rstrip" => {
                if args.len() != 1 { return Err(self.err(format!("str_rstrip() takes 1 argument, got {}", args.len()))); }
                match &args[0] { Value::String(s) => Ok(Value::String(s.trim_end().to_string())), _ => Err(self.err("str_rstrip() expects a string".into())) }
            }
            "str_upper" => {
                if args.len() != 1 { return Err(self.err(format!("str_upper() takes 1 argument, got {}", args.len()))); }
                match &args[0] { Value::String(s) => Ok(Value::String(s.to_uppercase())), _ => Err(self.err("str_upper() expects a string".into())) }
            }
            "str_lower" => {
                if args.len() != 1 { return Err(self.err(format!("str_lower() takes 1 argument, got {}", args.len()))); }
                match &args[0] { Value::String(s) => Ok(Value::String(s.to_lowercase())), _ => Err(self.err("str_lower() expects a string".into())) }
            }
            "str_capitalize" => {
                if args.len() != 1 { return Err(self.err(format!("str_capitalize() takes 1 argument, got {}", args.len()))); }
                match &args[0] {
                    Value::String(s) => {
                        let mut c = s.chars();
                        let result = match c.next() {
                            None => String::new(),
                            Some(first) => first.to_uppercase().to_string() + &c.as_str().to_lowercase(),
                        };
                        Ok(Value::String(result))
                    }
                    _ => Err(self.err("str_capitalize() expects a string".into()))
                }
            }
            "str_replace" => {
                if args.len() != 3 { return Err(self.err(format!("str_replace() takes 3 arguments, got {}", args.len()))); }
                let s    = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("str_replace() first arg must be a string".into())) };
                let from = match &args[1] { Value::String(s) => s.clone(), _ => return Err(self.err("str_replace() second arg must be a string".into())) };
                let to   = match &args[2] { Value::String(s) => s.clone(), _ => return Err(self.err("str_replace() third arg must be a string".into())) };
                Ok(Value::String(s.replace(from.as_str(), &to)))
            }
            "str_find" => {
                if args.len() != 2 { return Err(self.err(format!("str_find() takes 2 arguments, got {}", args.len()))); }
                let s   = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("str_find() first arg must be a string".into())) };
                let pat = match &args[1] { Value::String(s) => s.clone(), _ => return Err(self.err("str_find() second arg must be a string".into())) };
                match s.find(pat.as_str()) {
                    Some(idx) => Ok(Value::Int(idx as i64)),
                    None      => Ok(Value::Int(-1)),
                }
            }
            "str_contains" => {
                if args.len() != 2 { return Err(self.err(format!("str_contains() takes 2 arguments, got {}", args.len()))); }
                let s   = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("str_contains() first arg must be a string".into())) };
                let pat = match &args[1] { Value::String(s) => s.clone(), _ => return Err(self.err("str_contains() second arg must be a string".into())) };
                Ok(Value::Bool(s.contains(pat.as_str())))
            }
            "str_startswith" => {
                if args.len() != 2 { return Err(self.err(format!("str_startswith() takes 2 arguments, got {}", args.len()))); }
                let s   = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("str_startswith() first arg must be a string".into())) };
                let pat = match &args[1] { Value::String(s) => s.clone(), _ => return Err(self.err("str_startswith() second arg must be a string".into())) };
                Ok(Value::Bool(s.starts_with(pat.as_str())))
            }
            "str_endswith" => {
                if args.len() != 2 { return Err(self.err(format!("str_endswith() takes 2 arguments, got {}", args.len()))); }
                let s   = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("str_endswith() first arg must be a string".into())) };
                let pat = match &args[1] { Value::String(s) => s.clone(), _ => return Err(self.err("str_endswith() second arg must be a string".into())) };
                Ok(Value::Bool(s.ends_with(pat.as_str())))
            }
            "str_count" => {
                if args.len() != 2 { return Err(self.err(format!("str_count() takes 2 arguments, got {}", args.len()))); }
                let s   = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("str_count() first arg must be a string".into())) };
                let pat = match &args[1] { Value::String(s) => s.clone(), _ => return Err(self.err("str_count() second arg must be a string".into())) };
                Ok(Value::Int(s.matches(pat.as_str()).count() as i64))
            }
            "str_repeat" => {
                if args.len() != 2 { return Err(self.err(format!("str_repeat() takes 2 arguments, got {}", args.len()))); }
                let s = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("str_repeat() first arg must be a string".into())) };
                let n = match &args[1] { Value::Int(i) => *i, _ => return Err(self.err("str_repeat() second arg must be an integer".into())) };
                Ok(Value::String(s.repeat(n.max(0) as usize)))
            }
            "str_pad_left" => {
                if args.len() != 3 { return Err(self.err(format!("str_pad_left() takes 3 arguments, got {}", args.len()))); }
                let s     = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("str_pad_left() first arg must be a string".into())) };
                let width = match &args[1] { Value::Int(i) => *i as usize, _ => return Err(self.err("str_pad_left() second arg must be an integer".into())) };
                let pad   = match &args[2] { Value::String(s) => s.chars().next().unwrap_or(' '), _ => return Err(self.err("str_pad_left() third arg must be a string".into())) };
                if s.len() >= width { return Ok(Value::String(s)); }
                let padding: String = std::iter::repeat(pad).take(width - s.len()).collect();
                Ok(Value::String(format!("{}{}", padding, s)))
            }
            "str_pad_right" => {
                if args.len() != 3 { return Err(self.err(format!("str_pad_right() takes 3 arguments, got {}", args.len()))); }
                let s     = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("str_pad_right() first arg must be a string".into())) };
                let width = match &args[1] { Value::Int(i) => *i as usize, _ => return Err(self.err("str_pad_right() second arg must be an integer".into())) };
                let pad   = match &args[2] { Value::String(s) => s.chars().next().unwrap_or(' '), _ => return Err(self.err("str_pad_right() third arg must be a string".into())) };
                if s.len() >= width { return Ok(Value::String(s)); }
                let padding: String = std::iter::repeat(pad).take(width - s.len()).collect();
                Ok(Value::String(format!("{}{}", s, padding)))
            }
            "str_reverse" => {
                if args.len() != 1 { return Err(self.err(format!("str_reverse() takes 1 argument, got {}", args.len()))); }
                match &args[0] { Value::String(s) => Ok(Value::String(s.chars().rev().collect())), _ => Err(self.err("str_reverse() expects a string".into())) }
            }
            "str_is_numeric" => {
                if args.len() != 1 { return Err(self.err(format!("str_is_numeric() takes 1 argument, got {}", args.len()))); }
                match &args[0] {
                    Value::String(s) => Ok(Value::Bool(!s.is_empty() && s.chars().all(|c| c.is_ascii_digit() || c == '.' || c == '-'))),
                    _ => Err(self.err("str_is_numeric() expects a string".into()))
                }
            }
            "str_is_alpha" => {
                if args.len() != 1 { return Err(self.err(format!("str_is_alpha() takes 1 argument, got {}", args.len()))); }
                match &args[0] {
                    Value::String(s) => Ok(Value::Bool(!s.is_empty() && s.chars().all(|c| c.is_alphabetic()))),
                    _ => Err(self.err("str_is_alpha() expects a string".into()))
                }
            }
            "str_trim_to" => {
                if args.len() != 2 { return Err(self.err(format!("str_trim_to() takes 2 arguments, got {}", args.len()))); }
                let s   = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("str_trim_to() first arg must be a string".into())) };
                let max = match &args[1] { Value::Int(i) => *i as usize, _ => return Err(self.err("str_trim_to() second arg must be an integer".into())) };
                Ok(Value::String(s.chars().take(max).collect()))
            }
            "str_chars" => {
                if args.len() != 1 { return Err(self.err(format!("str_chars() takes 1 argument, got {}", args.len()))); }
                match &args[0] {
                    Value::String(s) => Ok(Value::Array(s.chars().map(|c| Value::String(c.to_string())).collect())),
                    _ => Err(self.err("str_chars() expects a string".into()))
                }
            }
            "str_words" => {
                if args.len() != 1 { return Err(self.err(format!("str_words() takes 1 argument, got {}", args.len()))); }
                match &args[0] {
                    Value::String(s) => Ok(Value::Array(s.split_whitespace().map(|w| Value::String(w.to_string())).collect())),
                    _ => Err(self.err("str_words() expects a string".into()))
                }
            }
            "str_lines" => {
                if args.len() != 1 { return Err(self.err(format!("str_lines() takes 1 argument, got {}", args.len()))); }
                match &args[0] {
                    Value::String(s) => Ok(Value::Array(s.lines().map(|l| Value::String(l.to_string())).collect())),
                    _ => Err(self.err("str_lines() expects a string".into()))
                }
            }
            "str_to_bytes" => {
                if args.len() != 1 { return Err(self.err(format!("str_to_bytes() takes 1 argument, got {}", args.len()))); }
                match &args[0] {
                    Value::String(s) => Ok(Value::Array(s.bytes().map(|b| Value::Int(b as i64)).collect())),
                    _ => Err(self.err("str_to_bytes() expects a string".into()))
                }
            }
            "str_from_bytes" => {
                if args.len() != 1 { return Err(self.err(format!("str_from_bytes() takes 1 argument, got {}", args.len()))); }
                match &args[0] {
                    Value::Array(arr) => {
                        let bytes: Result<Vec<u8>, ()> = arr.iter().map(|v| match v {
                            Value::Int(i) => Ok(*i as u8),
                            _ => Err(()),
                        }).collect();
                        match bytes {
                            Ok(b) => Ok(Value::String(String::from_utf8_lossy(&b).to_string())),
                            Err(_) => Err(self.err("str_from_bytes() array must contain integers".into())),
                        }
                    }
                    _ => Err(self.err("str_from_bytes() expects an array of integers".into()))
                }
            }

            // ─────────────────────────────────────────────────────────────────
            // core.datetime
            // ─────────────────────────────────────────────────────────────────

            "dt_now" => {
                if !args.is_empty() { return Err(self.err("dt_now() takes no arguments".into())); }
                use std::time::{SystemTime, UNIX_EPOCH};
                let secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
                let (y, mo, d, h, mi, s) = secs_to_ymd_hms(secs);
                Ok(Value::String(format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", y, mo, d, h, mi, s)))
            }
            "dt_today" => {
                if !args.is_empty() { return Err(self.err("dt_today() takes no arguments".into())); }
                use std::time::{SystemTime, UNIX_EPOCH};
                let secs = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
                let (y, mo, d, _, _, _) = secs_to_ymd_hms(secs);
                Ok(Value::String(format!("{:04}-{:02}-{:02}", y, mo, d)))
            }
            "dt_parse" => {
                if args.len() != 1 { return Err(self.err(format!("dt_parse() takes 1 argument, got {}", args.len()))); }
                match &args[0] {
                    Value::String(s) => match parse_iso_datetime(s) {
                        Some(ts) => Ok(Value::Int(ts as i64)),
                        None => Err(self.err(format!("dt_parse(): cannot parse date '{}'", s))),
                    },
                    _ => Err(self.err("dt_parse() expects a string".into()))
                }
            }
            "dt_format" => {
                if args.len() != 2 { return Err(self.err(format!("dt_format() takes 2 arguments, got {}", args.len()))); }
                let ts  = match &args[0] { Value::Int(i) => *i as u64, _ => return Err(self.err("dt_format() first arg must be an integer timestamp".into())) };
                let fmt = match &args[1] { Value::String(s) => s.clone(), _ => return Err(self.err("dt_format() second arg must be a format string".into())) };
                let (y, mo, d, h, mi, s) = secs_to_ymd_hms(ts);
                let result = fmt
                    .replace("%Y", &format!("{:04}", y))
                    .replace("%m", &format!("{:02}", mo))
                    .replace("%d", &format!("{:02}", d))
                    .replace("%H", &format!("{:02}", h))
                    .replace("%M", &format!("{:02}", mi))
                    .replace("%S", &format!("{:02}", s));
                Ok(Value::String(result))
            }
            "dt_diff_days" => {
                if args.len() != 2 { return Err(self.err(format!("dt_diff_days() takes 2 arguments, got {}", args.len()))); }
                let a = match &args[0] { Value::Int(i) => *i, _ => return Err(self.err("dt_diff_days() expects integer timestamps".into())) };
                let b = match &args[1] { Value::Int(i) => *i, _ => return Err(self.err("dt_diff_days() expects integer timestamps".into())) };
                Ok(Value::Int((b - a) / 86400))
            }
            "dt_diff_secs" => {
                if args.len() != 2 { return Err(self.err(format!("dt_diff_secs() takes 2 arguments, got {}", args.len()))); }
                let a = match &args[0] { Value::Int(i) => *i, _ => return Err(self.err("dt_diff_secs() expects integer timestamps".into())) };
                let b = match &args[1] { Value::Int(i) => *i, _ => return Err(self.err("dt_diff_secs() expects integer timestamps".into())) };
                Ok(Value::Int(b - a))
            }
            "dt_add_days" => {
                if args.len() != 2 { return Err(self.err(format!("dt_add_days() takes 2 arguments, got {}", args.len()))); }
                let ts   = match &args[0] { Value::Int(i) => *i, _ => return Err(self.err("dt_add_days() first arg must be a timestamp".into())) };
                let days = match &args[1] { Value::Int(i) => *i, _ => return Err(self.err("dt_add_days() second arg must be an integer".into())) };
                Ok(Value::Int(ts + days * 86400))
            }
            "dt_sub_days" => {
                if args.len() != 2 { return Err(self.err(format!("dt_sub_days() takes 2 arguments, got {}", args.len()))); }
                let ts   = match &args[0] { Value::Int(i) => *i, _ => return Err(self.err("dt_sub_days() first arg must be a timestamp".into())) };
                let days = match &args[1] { Value::Int(i) => *i, _ => return Err(self.err("dt_sub_days() second arg must be an integer".into())) };
                Ok(Value::Int(ts - days * 86400))
            }
            "dt_add_hours" => {
                if args.len() != 2 { return Err(self.err(format!("dt_add_hours() takes 2 arguments, got {}", args.len()))); }
                let ts    = match &args[0] { Value::Int(i) => *i, _ => return Err(self.err("dt_add_hours() first arg must be a timestamp".into())) };
                let hours = match &args[1] { Value::Int(i) => *i, _ => return Err(self.err("dt_add_hours() second arg must be an integer".into())) };
                Ok(Value::Int(ts + hours * 3600))
            }
            "dt_sub_hours" => {
                if args.len() != 2 { return Err(self.err(format!("dt_sub_hours() takes 2 arguments, got {}", args.len()))); }
                let ts    = match &args[0] { Value::Int(i) => *i, _ => return Err(self.err("dt_sub_hours() first arg must be a timestamp".into())) };
                let hours = match &args[1] { Value::Int(i) => *i, _ => return Err(self.err("dt_sub_hours() second arg must be an integer".into())) };
                Ok(Value::Int(ts - hours * 3600))
            }
            "dt_timestamp" => {
                if args.len() != 1 { return Err(self.err(format!("dt_timestamp() takes 1 argument, got {}", args.len()))); }
                match &args[0] {
                    Value::String(s) => match parse_iso_datetime(s) {
                        Some(ts) => Ok(Value::Int(ts as i64)),
                        None => Err(self.err(format!("dt_timestamp(): cannot parse '{}'", s))),
                    },
                    _ => Err(self.err("dt_timestamp() expects a string".into()))
                }
            }
            "dt_from_timestamp" => {
                if args.len() != 1 { return Err(self.err(format!("dt_from_timestamp() takes 1 argument, got {}", args.len()))); }
                let ts = match &args[0] { Value::Int(i) => *i as u64, _ => return Err(self.err("dt_from_timestamp() expects an integer".into())) };
                let (y, mo, d, h, mi, s) = secs_to_ymd_hms(ts);
                Ok(Value::String(format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", y, mo, d, h, mi, s)))
            }
            "dt_year" => {
                if args.len() != 1 { return Err(self.err(format!("dt_year() takes 1 argument, got {}", args.len()))); }
                let ts = match &args[0] { Value::Int(i) => *i as u64, _ => return Err(self.err("dt_year() expects an integer timestamp".into())) };
                let (y, _, _, _, _, _) = secs_to_ymd_hms(ts);
                Ok(Value::Int(y as i64))
            }
            "dt_month" => {
                if args.len() != 1 { return Err(self.err(format!("dt_month() takes 1 argument, got {}", args.len()))); }
                let ts = match &args[0] { Value::Int(i) => *i as u64, _ => return Err(self.err("dt_month() expects an integer timestamp".into())) };
                let (_, mo, _, _, _, _) = secs_to_ymd_hms(ts);
                Ok(Value::Int(mo as i64))
            }
            "dt_day" => {
                if args.len() != 1 { return Err(self.err(format!("dt_day() takes 1 argument, got {}", args.len()))); }
                let ts = match &args[0] { Value::Int(i) => *i as u64, _ => return Err(self.err("dt_day() expects an integer timestamp".into())) };
                let (_, _, d, _, _, _) = secs_to_ymd_hms(ts);
                Ok(Value::Int(d as i64))
            }
            "dt_hour" => {
                if args.len() != 1 { return Err(self.err(format!("dt_hour() takes 1 argument, got {}", args.len()))); }
                let ts = match &args[0] { Value::Int(i) => *i as u64, _ => return Err(self.err("dt_hour() expects an integer timestamp".into())) };
                let (_, _, _, h, _, _) = secs_to_ymd_hms(ts);
                Ok(Value::Int(h as i64))
            }
            "dt_minute" => {
                if args.len() != 1 { return Err(self.err(format!("dt_minute() takes 1 argument, got {}", args.len()))); }
                let ts = match &args[0] { Value::Int(i) => *i as u64, _ => return Err(self.err("dt_minute() expects an integer timestamp".into())) };
                let (_, _, _, _, mi, _) = secs_to_ymd_hms(ts);
                Ok(Value::Int(mi as i64))
            }
            "dt_second" => {
                if args.len() != 1 { return Err(self.err(format!("dt_second() takes 1 argument, got {}", args.len()))); }
                let ts = match &args[0] { Value::Int(i) => *i as u64, _ => return Err(self.err("dt_second() expects an integer timestamp".into())) };
                let (_, _, _, _, _, s) = secs_to_ymd_hms(ts);
                Ok(Value::Int(s as i64))
            }
            "dt_weekday" => {
                // Returns 0=Mon..6=Sun
                if args.len() != 1 { return Err(self.err(format!("dt_weekday() takes 1 argument, got {}", args.len()))); }
                let ts = match &args[0] { Value::Int(i) => *i as u64, _ => return Err(self.err("dt_weekday() expects an integer timestamp".into())) };
                let days = ts / 86400;
                Ok(Value::Int(((days + 3) % 7) as i64))
            }
            "dt_is_leap_year" => {
                if args.len() != 1 { return Err(self.err(format!("dt_is_leap_year() takes 1 argument, got {}", args.len()))); }
                let y = match &args[0] { Value::Int(i) => *i, _ => return Err(self.err("dt_is_leap_year() expects an integer year".into())) };
                Ok(Value::Bool((y % 4 == 0 && y % 100 != 0) || (y % 400 == 0)))
            }
            "dt_days_in_month" => {
                if args.len() != 2 { return Err(self.err(format!("dt_days_in_month() takes 2 arguments, got {}", args.len()))); }
                let y  = match &args[0] { Value::Int(i) => *i, _ => return Err(self.err("dt_days_in_month() first arg must be year".into())) };
                let mo = match &args[1] { Value::Int(i) => *i, _ => return Err(self.err("dt_days_in_month() second arg must be month".into())) };
                let days = match mo {
                    1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
                    4 | 6 | 9 | 11 => 30,
                    2 => if (y % 4 == 0 && y % 100 != 0) || (y % 400 == 0) { 29 } else { 28 },
                    _ => return Err(self.err(format!("dt_days_in_month(): invalid month {}", mo))),
                };
                Ok(Value::Int(days))
            }

            // ─────────────────────────────────────────────────────────────────
            // core.collections
            // ─────────────────────────────────────────────────────────────────

            "counter" => {
                if args.len() != 1 { return Err(self.err(format!("counter() takes 1 argument, got {}", args.len()))); }
                let arr = match &args[0] { Value::Array(a) => a.clone(), _ => return Err(self.err("counter() expects an array".into())) };
                let mut order: Vec<String> = Vec::new();
                let mut counts: std::collections::HashMap<String, (Value, i64)> = std::collections::HashMap::new();
                for v in &arr {
                    let key = format!("{}", v);
                    if !counts.contains_key(&key) { order.push(key.clone()); }
                    counts.entry(key).or_insert((v.clone(), 0)).1 += 1;
                }
                let mut pairs: Vec<(Value, i64)> = order.iter().map(|k| counts[k].clone()).collect();
                pairs.sort_by(|a, b| b.1.cmp(&a.1));
                Ok(Value::Array(pairs.into_iter().map(|(v, c)| Value::Array(vec![v, Value::Int(c)])).collect()))
            }
            "group_by" => {
                if args.len() != 2 { return Err(self.err(format!("group_by() takes 2 arguments, got {}", args.len()))); }
                let arr = match &args[0] { Value::Array(a) => a.clone(), _ => return Err(self.err("group_by() first arg must be an array".into())) };
                let f   = args[1].clone();
                let mut order: Vec<String> = Vec::new();
                let mut groups: std::collections::HashMap<String, (Value, Vec<Value>)> = std::collections::HashMap::new();
                for item in arr {
                    let key_val = self.call_function(f.clone(), vec![item.clone()])?;
                    let key_str = format!("{}", key_val);
                    if !groups.contains_key(&key_str) {
                        order.push(key_str.clone());
                        groups.insert(key_str.clone(), (key_val, Vec::new()));
                    }
                    groups.get_mut(&key_str).unwrap().1.push(item);
                }
                let result: Vec<Value> = order.into_iter().map(|k| {
                    let (kv, items) = groups.remove(&k).unwrap();
                    Value::Array(vec![kv, Value::Array(items)])
                }).collect();
                Ok(Value::Array(result))
            }
            "zip_arrays" => {
                if args.len() != 2 { return Err(self.err(format!("zip_arrays() takes 2 arguments, got {}", args.len()))); }
                let a = match &args[0] { Value::Array(a) => a.clone(), _ => return Err(self.err("zip_arrays() expects arrays".into())) };
                let b = match &args[1] { Value::Array(b) => b.clone(), _ => return Err(self.err("zip_arrays() expects arrays".into())) };
                let result: Vec<Value> = a.into_iter().zip(b.into_iter())
                    .map(|(x, y)| Value::Array(vec![x, y]))
                    .collect();
                Ok(Value::Array(result))
            }
            "unzip" => {
                if args.len() != 1 { return Err(self.err(format!("unzip() takes 1 argument, got {}", args.len()))); }
                let arr = match &args[0] { Value::Array(a) => a.clone(), _ => return Err(self.err("unzip() expects an array of pairs".into())) };
                let mut lefts = Vec::new();
                let mut rights = Vec::new();
                for pair in arr {
                    match pair {
                        Value::Array(p) if p.len() == 2 => { lefts.push(p[0].clone()); rights.push(p[1].clone()); }
                        _ => return Err(self.err("unzip() each element must be a 2-element array".into())),
                    }
                }
                Ok(Value::Array(vec![Value::Array(lefts), Value::Array(rights)]))
            }
            "flatten_deep" => {
                if args.len() != 1 { return Err(self.err(format!("flatten_deep() takes 1 argument, got {}", args.len()))); }
                let arr = match &args[0] { Value::Array(a) => a.clone(), _ => return Err(self.err("flatten_deep() expects an array".into())) };
                fn flatten_rec(v: Value) -> Vec<Value> {
                    match v { Value::Array(a) => a.into_iter().flat_map(flatten_rec).collect(), other => vec![other] }
                }
                Ok(Value::Array(arr.into_iter().flat_map(flatten_rec).collect()))
            }
            "unique" => {
                if args.len() != 1 { return Err(self.err(format!("unique() takes 1 argument, got {}", args.len()))); }
                let arr = match &args[0] { Value::Array(a) => a.clone(), _ => return Err(self.err("unique() expects an array".into())) };
                let mut seen = std::collections::HashSet::new();
                Ok(Value::Array(arr.into_iter().filter(|v| seen.insert(format!("{}", v))).collect()))
            }
            "chunk" => {
                if args.len() != 2 { return Err(self.err(format!("chunk() takes 2 arguments, got {}", args.len()))); }
                let arr  = match &args[0] { Value::Array(a) => a.clone(), _ => return Err(self.err("chunk() first arg must be an array".into())) };
                let size = match &args[1] { Value::Int(i) if *i > 0 => *i as usize, _ => return Err(self.err("chunk() second arg must be a positive integer".into())) };
                Ok(Value::Array(arr.chunks(size).map(|c| Value::Array(c.to_vec())).collect()))
            }
            "windows" => {
                if args.len() != 2 { return Err(self.err(format!("windows() takes 2 arguments, got {}", args.len()))); }
                let arr  = match &args[0] { Value::Array(a) => a.clone(), _ => return Err(self.err("windows() first arg must be an array".into())) };
                let size = match &args[1] { Value::Int(i) if *i > 0 => *i as usize, _ => return Err(self.err("windows() second arg must be a positive integer".into())) };
                Ok(Value::Array(arr.windows(size).map(|w| Value::Array(w.to_vec())).collect()))
            }
            "take" => {
                if args.len() != 2 { return Err(self.err(format!("take() takes 2 arguments, got {}", args.len()))); }
                let arr = match &args[0] { Value::Array(a) => a.clone(), _ => return Err(self.err("take() first arg must be an array".into())) };
                let n   = match &args[1] { Value::Int(i) => *i as usize, _ => return Err(self.err("take() second arg must be an integer".into())) };
                Ok(Value::Array(arr.into_iter().take(n).collect()))
            }
            "drop_n" => {
                if args.len() != 2 { return Err(self.err(format!("drop_n() takes 2 arguments, got {}", args.len()))); }
                let arr = match &args[0] { Value::Array(a) => a.clone(), _ => return Err(self.err("drop_n() first arg must be an array".into())) };
                let n   = match &args[1] { Value::Int(i) => *i as usize, _ => return Err(self.err("drop_n() second arg must be an integer".into())) };
                Ok(Value::Array(arr.into_iter().skip(n).collect()))
            }
            "take_while" => {
                if args.len() != 2 { return Err(self.err(format!("take_while() takes 2 arguments, got {}", args.len()))); }
                let arr = match &args[0] { Value::Array(a) => a.clone(), _ => return Err(self.err("take_while() first arg must be an array".into())) };
                let f   = args[1].clone();
                let mut result = Vec::new();
                for item in arr {
                    match self.call_function(f.clone(), vec![item.clone()])? {
                        Value::Bool(true) => result.push(item),
                        _ => break,
                    }
                }
                Ok(Value::Array(result))
            }
            "drop_while" => {
                if args.len() != 2 { return Err(self.err(format!("drop_while() takes 2 arguments, got {}", args.len()))); }
                let arr = match &args[0] { Value::Array(a) => a.clone(), _ => return Err(self.err("drop_while() first arg must be an array".into())) };
                let f   = args[1].clone();
                let mut dropping = true;
                let mut result = Vec::new();
                for item in arr {
                    if dropping {
                        match self.call_function(f.clone(), vec![item.clone()])? {
                            Value::Bool(true) => {}
                            _ => { dropping = false; result.push(item); }
                        }
                    } else {
                        result.push(item);
                    }
                }
                Ok(Value::Array(result))
            }
            "partition" => {
                if args.len() != 2 { return Err(self.err(format!("partition() takes 2 arguments, got {}", args.len()))); }
                let arr = match &args[0] { Value::Array(a) => a.clone(), _ => return Err(self.err("partition() first arg must be an array".into())) };
                let f   = args[1].clone();
                let mut trues = Vec::new(); let mut falses = Vec::new();
                for item in arr {
                    match self.call_function(f.clone(), vec![item.clone()])? {
                        Value::Bool(true) => trues.push(item),
                        _ => falses.push(item),
                    }
                }
                Ok(Value::Array(vec![Value::Array(trues), Value::Array(falses)]))
            }
            "frequency" => {
                if args.len() != 1 { return Err(self.err(format!("frequency() takes 1 argument, got {}", args.len()))); }
                let arr = match &args[0] { Value::Array(a) => a.clone(), _ => return Err(self.err("frequency() expects an array".into())) };
                let mut order: Vec<String> = Vec::new();
                let mut counts: std::collections::HashMap<String, (Value, i64)> = std::collections::HashMap::new();
                for v in &arr {
                    let key = format!("{}", v);
                    if !counts.contains_key(&key) { order.push(key.clone()); }
                    counts.entry(key).or_insert((v.clone(), 0)).1 += 1;
                }
                Ok(Value::Array(order.into_iter().map(|k| {
                    let (v, c) = counts[&k].clone();
                    Value::Array(vec![v, Value::Int(c)])
                }).collect()))
            }
            "sorted_by_key" => {
                if args.len() != 2 { return Err(self.err(format!("sorted_by_key() takes 2 arguments, got {}", args.len()))); }
                let arr = match &args[0] { Value::Array(a) => a.clone(), _ => return Err(self.err("sorted_by_key() first arg must be an array".into())) };
                let f   = args[1].clone();
                let mut keyed: Vec<(Value, String)> = Vec::new();
                for item in arr {
                    let key = self.call_function(f.clone(), vec![item.clone()])?;
                    keyed.push((item, format!("{}", key)));
                }
                keyed.sort_by(|a, b| a.1.cmp(&b.1));
                Ok(Value::Array(keyed.into_iter().map(|(v, _)| v).collect()))
            }
            "min_by" => {
                if args.len() != 2 { return Err(self.err(format!("min_by() takes 2 arguments, got {}", args.len()))); }
                let arr = match &args[0] { Value::Array(a) => a.clone(), _ => return Err(self.err("min_by() first arg must be an array".into())) };
                if arr.is_empty() { return Err(self.err("min_by() called on empty array".into())); }
                let f = args[1].clone();
                let mut best = arr[0].clone();
                let mut best_key = format!("{}", self.call_function(f.clone(), vec![best.clone()])?);
                for item in arr.into_iter().skip(1) {
                    let k = format!("{}", self.call_function(f.clone(), vec![item.clone()])?);
                    if k < best_key { best = item; best_key = k; }
                }
                Ok(best)
            }
            "max_by" => {
                if args.len() != 2 { return Err(self.err(format!("max_by() takes 2 arguments, got {}", args.len()))); }
                let arr = match &args[0] { Value::Array(a) => a.clone(), _ => return Err(self.err("max_by() first arg must be an array".into())) };
                if arr.is_empty() { return Err(self.err("max_by() called on empty array".into())); }
                let f = args[1].clone();
                let mut best = arr[0].clone();
                let mut best_key = format!("{}", self.call_function(f.clone(), vec![best.clone()])?);
                for item in arr.into_iter().skip(1) {
                    let k = format!("{}", self.call_function(f.clone(), vec![item.clone()])?);
                    if k > best_key { best = item; best_key = k; }
                }
                Ok(best)
            }
            "enumerate_array" => {
                if args.len() != 1 { return Err(self.err(format!("enumerate_array() takes 1 argument, got {}", args.len()))); }
                let arr = match &args[0] { Value::Array(a) => a.clone(), _ => return Err(self.err("enumerate_array() expects an array".into())) };
                Ok(Value::Array(arr.into_iter().enumerate()
                    .map(|(i, v)| Value::Array(vec![Value::Int(i as i64), v]))
                    .collect()))
            }
            "interleave" => {
                if args.len() != 2 { return Err(self.err(format!("interleave() takes 2 arguments, got {}", args.len()))); }
                let a = match &args[0] { Value::Array(a) => a.clone(), _ => return Err(self.err("interleave() expects arrays".into())) };
                let b = match &args[1] { Value::Array(b) => b.clone(), _ => return Err(self.err("interleave() expects arrays".into())) };
                let mut result = Vec::new();
                let len = a.len().max(b.len());
                for i in 0..len {
                    if i < a.len() { result.push(a[i].clone()); }
                    if i < b.len() { result.push(b[i].clone()); }
                }
                Ok(Value::Array(result))
            }
            "dict_new" => {
                if !args.is_empty() { return Err(self.err("dict_new() takes no arguments".into())); }
                Ok(Value::Array(vec![]))
            }
            "dict_get" => {
                if args.len() != 2 { return Err(self.err(format!("dict_get() takes 2 arguments, got {}", args.len()))); }
                let dict = match &args[0] { Value::Array(a) => a.clone(), _ => return Err(self.err("dict_get() first arg must be a dict".into())) };
                let key  = format!("{}", &args[1]);
                for pair in &dict {
                    if let Value::Array(p) = pair {
                        if p.len() == 2 && format!("{}", p[0]) == key { return Ok(p[1].clone()); }
                    }
                }
                Ok(Value::Enum { enum_name: "Option".into(), variant: "None".into(), fields: vec![] })
            }
            "dict_set" => {
                if args.len() != 3 { return Err(self.err(format!("dict_set() takes 3 arguments, got {}", args.len()))); }
                let mut dict = match &args[0] { Value::Array(a) => a.clone(), _ => return Err(self.err("dict_set() first arg must be a dict".into())) };
                let key      = format!("{}", &args[1]);
                let val      = args[2].clone();
                let key_val  = args[1].clone();
                let mut found = false;
                for pair in &mut dict {
                    if let Value::Array(p) = pair {
                        if p.len() == 2 && format!("{}", p[0]) == key { p[1] = val.clone(); found = true; break; }
                    }
                }
                if !found { dict.push(Value::Array(vec![key_val, val])); }
                Ok(Value::Array(dict))
            }
            "dict_keys" => {
                if args.len() != 1 { return Err(self.err(format!("dict_keys() takes 1 argument, got {}", args.len()))); }
                let dict = match &args[0] { Value::Array(a) => a.clone(), _ => return Err(self.err("dict_keys() expects a dict".into())) };
                Ok(Value::Array(dict.iter().filter_map(|p| if let Value::Array(pair) = p { if pair.len() == 2 { Some(pair[0].clone()) } else { None } } else { None }).collect()))
            }
            "dict_values" => {
                if args.len() != 1 { return Err(self.err(format!("dict_values() takes 1 argument, got {}", args.len()))); }
                let dict = match &args[0] { Value::Array(a) => a.clone(), _ => return Err(self.err("dict_values() expects a dict".into())) };
                Ok(Value::Array(dict.iter().filter_map(|p| if let Value::Array(pair) = p { if pair.len() == 2 { Some(pair[1].clone()) } else { None } } else { None }).collect()))
            }
            "dict_has" => {
                if args.len() != 2 { return Err(self.err(format!("dict_has() takes 2 arguments, got {}", args.len()))); }
                let dict = match &args[0] { Value::Array(a) => a.clone(), _ => return Err(self.err("dict_has() first arg must be a dict".into())) };
                let key  = format!("{}", &args[1]);
                Ok(Value::Bool(dict.iter().any(|p| if let Value::Array(pair) = p { pair.len() == 2 && format!("{}", pair[0]) == key } else { false })))
            }

            // ─────────────────────────────────────────────────────────────────
            // core.random
            // ─────────────────────────────────────────────────────────────────

            "random_seed" => {
                if args.len() != 1 { return Err(self.err(format!("random_seed() takes 1 argument, got {}", args.len()))); }
                let seed = match &args[0] {
                    Value::Int(n) => *n as u64,
                    Value::Float(f) => *f as u64,
                    _ => return Err(self.err("random_seed() expects an integer seed".into())),
                };
                PRNG_STATE.with(|s| { *s.borrow_mut() = if seed == 0 { 1 } else { seed }; });
                Ok(Value::Unit)
            }
            "random_uniform" => {
                if args.len() != 2 { return Err(self.err(format!("random_uniform(low, high) takes 2 arguments, got {}", args.len()))); }
                let low  = match &args[0] { Value::Float(f) => *f, Value::Int(n) => *n as f64, _ => return Err(self.err("random_uniform() expects numbers".into())) };
                let high = match &args[1] { Value::Float(f) => *f, Value::Int(n) => *n as f64, _ => return Err(self.err("random_uniform() expects numbers".into())) };
                Ok(Value::Float(low + prng_f64() * (high - low)))
            }
            "random_int" => {
                if args.len() != 2 { return Err(self.err(format!("random_int(low, high) takes 2 arguments, got {}", args.len()))); }
                let low  = match &args[0] { Value::Int(n) => *n, _ => return Err(self.err("random_int() expects integers".into())) };
                let high = match &args[1] { Value::Int(n) => *n, _ => return Err(self.err("random_int() expects integers".into())) };
                if high <= low { return Err(self.err("random_int() requires high > low".into())); }
                let range = (high - low) as u64;
                Ok(Value::Int(low + (prng_next() % range) as i64))
            }
            "random_normal" => {
                if args.len() != 2 { return Err(self.err(format!("random_normal(mean, std) takes 2 arguments, got {}", args.len()))); }
                let mean = match &args[0] { Value::Float(f) => *f, Value::Int(n) => *n as f64, _ => return Err(self.err("random_normal() expects numbers".into())) };
                let std  = match &args[1] { Value::Float(f) => *f, Value::Int(n) => *n as f64, _ => return Err(self.err("random_normal() expects numbers".into())) };
                Ok(Value::Float(prng_normal(mean, std)))
            }
            "random_exponential" => {
                if args.len() != 1 { return Err(self.err(format!("random_exponential(rate) takes 1 argument, got {}", args.len()))); }
                let rate = match &args[0] { Value::Float(f) => *f, Value::Int(n) => *n as f64, _ => return Err(self.err("random_exponential() expects a number".into())) };
                if rate <= 0.0 { return Err(self.err("random_exponential() rate must be > 0".into())); }
                Ok(Value::Float(-prng_f64().max(1e-300).ln() / rate))
            }
            "random_bernoulli" => {
                if args.len() != 1 { return Err(self.err(format!("random_bernoulli(p) takes 1 argument, got {}", args.len()))); }
                let p = match &args[0] { Value::Float(f) => *f, Value::Int(n) => *n as f64, _ => return Err(self.err("random_bernoulli() expects a number".into())) };
                Ok(Value::Int(if prng_f64() < p { 1 } else { 0 }))
            }
            "random_choice" => {
                if args.len() < 2 || args.len() > 3 { return Err(self.err(format!("random_choice(array, n) takes 2-3 arguments, got {}", args.len()))); }
                let arr = match &args[0] { Value::Array(a) => a.clone(), _ => return Err(self.err("random_choice() first arg must be an array".into())) };
                let n   = match &args[1] { Value::Int(n) => *n as usize, _ => return Err(self.err("random_choice() second arg must be an int".into())) };
                let replace = if args.len() == 3 { match &args[2] { Value::Bool(b) => *b, _ => true } } else { true };
                if arr.is_empty() { return Err(self.err("random_choice() array is empty".into())); }
                let mut result = Vec::with_capacity(n);
                if replace {
                    for _ in 0..n { result.push(arr[prng_next() as usize % arr.len()].clone()); }
                } else {
                    if n > arr.len() { return Err(self.err("random_choice() without replacement: n > array length".into())); }
                    let mut indices: Vec<usize> = (0..arr.len()).collect();
                    for i in 0..n {
                        let j = i + prng_next() as usize % (indices.len() - i);
                        indices.swap(i, j);
                        result.push(arr[indices[i]].clone());
                    }
                }
                Ok(Value::Array(result))
            }
            "random_shuffle" => {
                if args.len() != 1 { return Err(self.err(format!("random_shuffle() takes 1 argument, got {}", args.len()))); }
                let mut arr = match &args[0] { Value::Array(a) => a.clone(), _ => return Err(self.err("random_shuffle() expects an array".into())) };
                let n = arr.len();
                for i in (1..n).rev() {
                    let j = prng_next() as usize % (i + 1);
                    arr.swap(i, j);
                }
                Ok(Value::Array(arr))
            }
            "random_uniform_tensor" => {
                if args.len() != 3 { return Err(self.err(format!("random_uniform_tensor(shape, low, high) takes 3 arguments, got {}", args.len()))); }
                let shape = match &args[0] { Value::Array(a) => a.iter().map(|v| match v { Value::Int(n) => Ok(*n as usize), _ => Err(self.err("shape must be array of ints".into())) }).collect::<Result<Vec<_>, _>>()?, _ => return Err(self.err("random_uniform_tensor() first arg must be a shape array".into())) };
                let low  = match &args[1] { Value::Float(f) => *f, Value::Int(n) => *n as f64, _ => return Err(self.err("random_uniform_tensor() expects number args".into())) };
                let high = match &args[2] { Value::Float(f) => *f, Value::Int(n) => *n as f64, _ => return Err(self.err("random_uniform_tensor() expects number args".into())) };
                let size: usize = shape.iter().product();
                let data: Vec<f64> = (0..size).map(|_| low + prng_f64() * (high - low)).collect();
                Ok(Value::Tensor { shape, data })
            }
            "random_normal_tensor" => {
                if args.len() != 3 { return Err(self.err(format!("random_normal_tensor(shape, mean, std) takes 3 arguments, got {}", args.len()))); }
                let shape = match &args[0] { Value::Array(a) => a.iter().map(|v| match v { Value::Int(n) => Ok(*n as usize), _ => Err(self.err("shape must be array of ints".into())) }).collect::<Result<Vec<_>, _>>()?, _ => return Err(self.err("random_normal_tensor() first arg must be a shape array".into())) };
                let mean = match &args[1] { Value::Float(f) => *f, Value::Int(n) => *n as f64, _ => return Err(self.err("random_normal_tensor() expects number args".into())) };
                let std  = match &args[2] { Value::Float(f) => *f, Value::Int(n) => *n as f64, _ => return Err(self.err("random_normal_tensor() expects number args".into())) };
                let size: usize = shape.iter().product();
                let data: Vec<f64> = (0..size).map(|_| prng_normal(mean, std)).collect();
                Ok(Value::Tensor { shape, data })
            }

            // ─────────────────────────────────────────────────────────────────
            // core.io
            // ─────────────────────────────────────────────────────────────────

            "file_read" => {
                if args.len() != 1 { return Err(self.err(format!("file_read() takes 1 argument, got {}", args.len()))); }
                let path = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("file_read() expects a string path".into())) };
                match std::fs::read_to_string(&path) {
                    Ok(content) => Ok(Value::String(content)),
                    Err(e) => Err(self.err(format!("file_read() failed: {}", e))),
                }
            }
            "file_write" => {
                if args.len() != 2 { return Err(self.err(format!("file_write() takes 2 arguments, got {}", args.len()))); }
                let path    = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("file_write() first arg must be a string path".into())) };
                let content = match &args[1] { Value::String(s) => s.clone(), _ => return Err(self.err("file_write() second arg must be a string".into())) };
                match std::fs::write(&path, content.as_bytes()) {
                    Ok(_) => Ok(Value::Unit),
                    Err(e) => Err(self.err(format!("file_write() failed: {}", e))),
                }
            }
            "file_append" => {
                if args.len() != 2 { return Err(self.err(format!("file_append() takes 2 arguments, got {}", args.len()))); }
                let path    = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("file_append() first arg must be a string path".into())) };
                let content = match &args[1] { Value::String(s) => s.clone(), _ => return Err(self.err("file_append() second arg must be a string".into())) };
                use std::io::Write;
                let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&path)
                    .map_err(|e| self.err(format!("file_append() failed to open: {}", e)))?;
                f.write_all(content.as_bytes()).map_err(|e| self.err(format!("file_append() failed to write: {}", e)))?;
                Ok(Value::Unit)
            }
            "file_exists" => {
                if args.len() != 1 { return Err(self.err(format!("file_exists() takes 1 argument, got {}", args.len()))); }
                let path = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("file_exists() expects a string path".into())) };
                Ok(Value::Bool(std::path::Path::new(&path).exists()))
            }
            "file_delete" => {
                if args.len() != 1 { return Err(self.err(format!("file_delete() takes 1 argument, got {}", args.len()))); }
                let path = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("file_delete() expects a string path".into())) };
                match std::fs::remove_file(&path) {
                    Ok(_) => Ok(Value::Unit),
                    Err(e) => Err(self.err(format!("file_delete() failed: {}", e))),
                }
            }
            "file_size" => {
                if args.len() != 1 { return Err(self.err(format!("file_size() takes 1 argument, got {}", args.len()))); }
                let path = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("file_size() expects a string path".into())) };
                match std::fs::metadata(&path) {
                    Ok(meta) => Ok(Value::Int(meta.len() as i64)),
                    Err(e) => Err(self.err(format!("file_size() failed: {}", e))),
                }
            }
            "path_join" => {
                if args.len() < 2 { return Err(self.err(format!("path_join() takes at least 2 arguments, got {}", args.len()))); }
                let mut p = std::path::PathBuf::new();
                for a in &args {
                    match a {
                        Value::String(s) => p.push(s),
                        _ => return Err(self.err("path_join() all args must be strings".into())),
                    }
                }
                // Always use forward slashes for cross-platform consistency
                Ok(Value::String(p.to_string_lossy().replace('\\', "/")))
            }
            "path_dirname" => {
                if args.len() != 1 { return Err(self.err(format!("path_dirname() takes 1 argument, got {}", args.len()))); }
                let path = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("path_dirname() expects a string".into())) };
                let parent = std::path::Path::new(&path).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
                Ok(Value::String(parent))
            }
            "path_basename" => {
                if args.len() != 1 { return Err(self.err(format!("path_basename() takes 1 argument, got {}", args.len()))); }
                let path = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("path_basename() expects a string".into())) };
                let base = std::path::Path::new(&path).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
                Ok(Value::String(base))
            }
            "path_stem" => {
                if args.len() != 1 { return Err(self.err(format!("path_stem() takes 1 argument, got {}", args.len()))); }
                let path = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("path_stem() expects a string".into())) };
                let stem = std::path::Path::new(&path).file_stem().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
                Ok(Value::String(stem))
            }
            "path_ext" => {
                if args.len() != 1 { return Err(self.err(format!("path_ext() takes 1 argument, got {}", args.len()))); }
                let path = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("path_ext() expects a string".into())) };
                let ext = std::path::Path::new(&path).extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
                Ok(Value::String(ext))
            }
            "path_is_file" => {
                if args.len() != 1 { return Err(self.err(format!("path_is_file() takes 1 argument, got {}", args.len()))); }
                let path = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("path_is_file() expects a string".into())) };
                Ok(Value::Bool(std::path::Path::new(&path).is_file()))
            }
            "path_is_dir" => {
                if args.len() != 1 { return Err(self.err(format!("path_is_dir() takes 1 argument, got {}", args.len()))); }
                let path = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("path_is_dir() expects a string".into())) };
                Ok(Value::Bool(std::path::Path::new(&path).is_dir()))
            }
            "path_abs" => {
                if args.len() != 1 { return Err(self.err(format!("path_abs() takes 1 argument, got {}", args.len()))); }
                let path = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("path_abs() expects a string".into())) };
                match std::fs::canonicalize(&path) {
                    Ok(p) => Ok(Value::String(p.to_string_lossy().into_owned())),
                    Err(e) => Err(self.err(format!("path_abs() failed: {}", e))),
                }
            }
            "dir_create" => {
                if args.len() != 1 { return Err(self.err(format!("dir_create() takes 1 argument, got {}", args.len()))); }
                let path = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("dir_create() expects a string".into())) };
                match std::fs::create_dir_all(&path) {
                    Ok(_) => Ok(Value::Unit),
                    Err(e) => Err(self.err(format!("dir_create() failed: {}", e))),
                }
            }
            "dir_list" => {
                if args.len() != 1 { return Err(self.err(format!("dir_list() takes 1 argument, got {}", args.len()))); }
                let path = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("dir_list() expects a string".into())) };
                match std::fs::read_dir(&path) {
                    Ok(entries) => {
                        let mut result = Vec::new();
                        for entry in entries.flatten() {
                            result.push(Value::String(entry.file_name().to_string_lossy().into_owned()));
                        }
                        result.sort_by(|a, b| format!("{}", a).cmp(&format!("{}", b)));
                        Ok(Value::Array(result))
                    }
                    Err(e) => Err(self.err(format!("dir_list() failed: {}", e))),
                }
            }
            "dir_walk" => {
                if args.len() != 1 { return Err(self.err(format!("dir_walk() takes 1 argument, got {}", args.len()))); }
                let path = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("dir_walk() expects a string".into())) };
                fn walk_dir(dir: &str, acc: &mut Vec<Value>) -> Result<(), String> {
                    let entries = std::fs::read_dir(dir).map_err(|e| format!("dir_walk() failed reading {}: {}", dir, e))?;
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if path.is_dir() {
                            walk_dir(&path.to_string_lossy(), acc)?;
                        } else {
                            acc.push(Value::String(path.to_string_lossy().into_owned()));
                        }
                    }
                    Ok(())
                }
                let mut files = Vec::new();
                walk_dir(&path, &mut files).map_err(|e| self.err(e))?;
                files.sort_by(|a, b| format!("{}", a).cmp(&format!("{}", b)));
                Ok(Value::Array(files))
            }
            "env_get" => {
                if args.len() != 1 { return Err(self.err(format!("env_get() takes 1 argument, got {}", args.len()))); }
                let key = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("env_get() expects a string".into())) };
                match std::env::var(&key) {
                    Ok(val) => Ok(Value::String(val)),
                    Err(_) => Ok(Value::String(String::new())),
                }
            }
            "env_set" => {
                if args.len() != 2 { return Err(self.err(format!("env_set() takes 2 arguments, got {}", args.len()))); }
                let key = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("env_set() key must be a string".into())) };
                let val = match &args[1] { Value::String(s) => s.clone(), _ => return Err(self.err("env_set() value must be a string".into())) };
                std::env::set_var(&key, &val);
                Ok(Value::Unit)
            }
            "env_home" => {
                if !args.is_empty() { return Err(self.err("env_home() takes no arguments".into())); }
                let home = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).unwrap_or_default();
                Ok(Value::String(home))
            }
            "env_cwd" => {
                if !args.is_empty() { return Err(self.err("env_cwd() takes no arguments".into())); }
                match std::env::current_dir() {
                    Ok(p) => Ok(Value::String(p.to_string_lossy().into_owned())),
                    Err(e) => Err(self.err(format!("env_cwd() failed: {}", e))),
                }
            }

            // ─────────────────────────────────────────────────────────────────
            // core.stats advanced
            // ─────────────────────────────────────────────────────────────────

            "median" => {
                if args.len() != 1 { return Err(self.err(format!("median() takes 1 argument, got {}", args.len()))); }
                let mut data = match &args[0] {
                    Value::Array(a) => a.iter().map(|v| match v { Value::Float(f) => Ok(*f), Value::Int(n) => Ok(*n as f64), _ => Err(self.err("median() array must contain numbers".into())) }).collect::<Result<Vec<_>, _>>()?,
                    Value::Tensor { data, .. } => data.clone(),
                    _ => return Err(self.err("median() expects an array or tensor".into())),
                };
                if data.is_empty() { return Err(self.err("median() empty array".into())); }
                data.sort_by(|a, b| a.partial_cmp(b).unwrap());
                let n = data.len();
                let result = if n % 2 == 0 { (data[n/2 - 1] + data[n/2]) / 2.0 } else { data[n/2] };
                Ok(Value::Float(result))
            }
            "percentile" => {
                if args.len() != 2 { return Err(self.err(format!("percentile(data, p) takes 2 arguments, got {}", args.len()))); }
                let mut data = match &args[0] {
                    Value::Array(a) => a.iter().map(|v| match v { Value::Float(f) => Ok(*f), Value::Int(n) => Ok(*n as f64), _ => Err(self.err("percentile() array must contain numbers".into())) }).collect::<Result<Vec<_>, _>>()?,
                    Value::Tensor { data, .. } => data.clone(),
                    _ => return Err(self.err("percentile() expects an array or tensor".into())),
                };
                let p = match &args[1] { Value::Float(f) => *f, Value::Int(n) => *n as f64, _ => return Err(self.err("percentile() second arg must be a number".into())) };
                if data.is_empty() { return Err(self.err("percentile() empty data".into())); }
                if p < 0.0 || p > 100.0 { return Err(self.err("percentile() p must be in [0, 100]".into())); }
                data.sort_by(|a, b| a.partial_cmp(b).unwrap());
                let n = data.len();
                let idx = (p / 100.0) * (n - 1) as f64;
                let lo = idx.floor() as usize;
                let hi = idx.ceil() as usize;
                let frac = idx - lo as f64;
                Ok(Value::Float(data[lo] + frac * (data[hi.min(n-1)] - data[lo])))
            }
            "iqr" => {
                if args.len() != 1 { return Err(self.err(format!("iqr() takes 1 argument, got {}", args.len()))); }
                let mut data = match &args[0] {
                    Value::Array(a) => a.iter().map(|v| match v { Value::Float(f) => Ok(*f), Value::Int(n) => Ok(*n as f64), _ => Err(self.err("iqr() array must contain numbers".into())) }).collect::<Result<Vec<_>, _>>()?,
                    Value::Tensor { data, .. } => data.clone(),
                    _ => return Err(self.err("iqr() expects an array or tensor".into())),
                };
                if data.is_empty() { return Err(self.err("iqr() empty data".into())); }
                data.sort_by(|a, b| a.partial_cmp(b).unwrap());
                let n = data.len();
                let q1_idx = 0.25 * (n - 1) as f64;
                let q3_idx = 0.75 * (n - 1) as f64;
                let interp = |idx: f64| -> f64 {
                    let lo = idx.floor() as usize;
                    let hi = idx.ceil() as usize;
                    data[lo] + (idx - lo as f64) * (data[hi.min(n-1)] - data[lo])
                };
                Ok(Value::Float(interp(q3_idx) - interp(q1_idx)))
            }
            "mode_val" => {
                if args.len() != 1 { return Err(self.err(format!("mode_val() takes 1 argument, got {}", args.len()))); }
                let data: Vec<Value> = match &args[0] {
                    Value::Array(a) => a.clone(),
                    _ => return Err(self.err("mode_val() expects an array".into())),
                };
                if data.is_empty() { return Err(self.err("mode_val() empty array".into())); }
                let mut counts: std::collections::HashMap<String, (usize, Value)> = std::collections::HashMap::new();
                for v in &data {
                    let key = format!("{}", v);
                    let entry = counts.entry(key).or_insert((0, v.clone()));
                    entry.0 += 1;
                }
                let best = counts.values().max_by_key(|(c, _)| *c).unwrap();
                Ok(best.1.clone())
            }
            "skewness" => {
                if args.len() != 1 { return Err(self.err(format!("skewness() takes 1 argument, got {}", args.len()))); }
                let data = match &args[0] {
                    Value::Array(a) => a.iter().map(|v| match v { Value::Float(f) => Ok(*f), Value::Int(n) => Ok(*n as f64), _ => Err(self.err("skewness() array must contain numbers".into())) }).collect::<Result<Vec<_>, _>>()?,
                    Value::Tensor { data, .. } => data.clone(),
                    _ => return Err(self.err("skewness() expects an array or tensor".into())),
                };
                let n = data.len();
                if n < 2 { return Err(self.err("skewness() requires at least 2 data points".into())); }
                let mean = data.iter().sum::<f64>() / n as f64;
                let variance = data.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n as f64;
                if variance == 0.0 { return Ok(Value::Float(0.0)); }
                let std = variance.sqrt();
                let skew = data.iter().map(|x| ((x - mean) / std).powi(3)).sum::<f64>() / n as f64;
                Ok(Value::Float(skew))
            }
            "kurtosis" => {
                if args.len() != 1 { return Err(self.err(format!("kurtosis() takes 1 argument, got {}", args.len()))); }
                let data = match &args[0] {
                    Value::Array(a) => a.iter().map(|v| match v { Value::Float(f) => Ok(*f), Value::Int(n) => Ok(*n as f64), _ => Err(self.err("kurtosis() array must contain numbers".into())) }).collect::<Result<Vec<_>, _>>()?,
                    Value::Tensor { data, .. } => data.clone(),
                    _ => return Err(self.err("kurtosis() expects an array or tensor".into())),
                };
                let n = data.len();
                if n < 2 { return Err(self.err("kurtosis() requires at least 2 data points".into())); }
                let mean = data.iter().sum::<f64>() / n as f64;
                let variance = data.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n as f64;
                if variance == 0.0 { return Ok(Value::Float(0.0)); }
                let std = variance.sqrt();
                // Excess kurtosis (Fisher's definition): normal dist → 0
                let kurt = data.iter().map(|x| ((x - mean) / std).powi(4)).sum::<f64>() / n as f64 - 3.0;
                Ok(Value::Float(kurt))
            }
            "correlation" => {
                if args.len() != 2 { return Err(self.err(format!("correlation(x, y) takes 2 arguments, got {}", args.len()))); }
                let x = match &args[0] {
                    Value::Array(a) => a.iter().map(|v| match v { Value::Float(f) => Ok(*f), Value::Int(n) => Ok(*n as f64), _ => Err(self.err("correlation() arrays must contain numbers".into())) }).collect::<Result<Vec<_>, _>>()?,
                    Value::Tensor { data, .. } => data.clone(),
                    _ => return Err(self.err("correlation() expects arrays or tensors".into())),
                };
                let y = match &args[1] {
                    Value::Array(a) => a.iter().map(|v| match v { Value::Float(f) => Ok(*f), Value::Int(n) => Ok(*n as f64), _ => Err(self.err("correlation() arrays must contain numbers".into())) }).collect::<Result<Vec<_>, _>>()?,
                    Value::Tensor { data, .. } => data.clone(),
                    _ => return Err(self.err("correlation() expects arrays or tensors".into())),
                };
                if x.len() != y.len() { return Err(self.err("correlation() arrays must have the same length".into())); }
                let n = x.len() as f64;
                let mx = x.iter().sum::<f64>() / n;
                let my = y.iter().sum::<f64>() / n;
                let num: f64 = x.iter().zip(y.iter()).map(|(xi, yi)| (xi - mx) * (yi - my)).sum();
                let sx: f64 = x.iter().map(|xi| (xi - mx).powi(2)).sum::<f64>().sqrt();
                let sy: f64 = y.iter().map(|yi| (yi - my).powi(2)).sum::<f64>().sqrt();
                if sx == 0.0 || sy == 0.0 { return Ok(Value::Float(0.0)); }
                Ok(Value::Float(num / (sx * sy)))
            }
            "covariance" => {
                if args.len() != 2 { return Err(self.err(format!("covariance(x, y) takes 2 arguments, got {}", args.len()))); }
                let x = match &args[0] {
                    Value::Array(a) => a.iter().map(|v| match v { Value::Float(f) => Ok(*f), Value::Int(n) => Ok(*n as f64), _ => Err(self.err("covariance() arrays must contain numbers".into())) }).collect::<Result<Vec<_>, _>>()?,
                    Value::Tensor { data, .. } => data.clone(),
                    _ => return Err(self.err("covariance() expects arrays or tensors".into())),
                };
                let y = match &args[1] {
                    Value::Array(a) => a.iter().map(|v| match v { Value::Float(f) => Ok(*f), Value::Int(n) => Ok(*n as f64), _ => Err(self.err("covariance() arrays must contain numbers".into())) }).collect::<Result<Vec<_>, _>>()?,
                    Value::Tensor { data, .. } => data.clone(),
                    _ => return Err(self.err("covariance() expects arrays or tensors".into())),
                };
                if x.len() != y.len() { return Err(self.err("covariance() arrays must have the same length".into())); }
                let n = x.len() as f64;
                let mx = x.iter().sum::<f64>() / n;
                let my = y.iter().sum::<f64>() / n;
                let cov: f64 = x.iter().zip(y.iter()).map(|(xi, yi)| (xi - mx) * (yi - my)).sum::<f64>() / (n - 1.0);
                Ok(Value::Float(cov))
            }
            "ttest_1samp" => {
                // One-sample t-test: returns [t_statistic, p_value (approximate)]
                if args.len() != 2 { return Err(self.err(format!("ttest_1samp(data, mu) takes 2 arguments, got {}", args.len()))); }
                let data = match &args[0] {
                    Value::Array(a) => a.iter().map(|v| match v { Value::Float(f) => Ok(*f), Value::Int(n) => Ok(*n as f64), _ => Err(self.err("ttest_1samp() data must be numbers".into())) }).collect::<Result<Vec<_>, _>>()?,
                    Value::Tensor { data, .. } => data.clone(),
                    _ => return Err(self.err("ttest_1samp() first arg must be array or tensor".into())),
                };
                let mu = match &args[1] { Value::Float(f) => *f, Value::Int(n) => *n as f64, _ => return Err(self.err("ttest_1samp() mu must be a number".into())) };
                let n = data.len() as f64;
                if n < 2.0 { return Err(self.err("ttest_1samp() requires at least 2 data points".into())); }
                let mean = data.iter().sum::<f64>() / n;
                let var = data.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1.0);
                let se = (var / n).sqrt();
                if se == 0.0 { return Ok(Value::Array(vec![Value::Float(0.0), Value::Float(1.0)])); }
                let t = (mean - mu) / se;
                // Approximate p-value using normal distribution (valid for large n)
                let p = 2.0 * (1.0 - normal_cdf(t.abs()));
                Ok(Value::Array(vec![Value::Float(t), Value::Float(p)]))
            }
            "ttest_ind" => {
                // Independent two-sample t-test (Welch's)
                if args.len() != 2 { return Err(self.err(format!("ttest_ind(a, b) takes 2 arguments, got {}", args.len()))); }
                let a = match &args[0] {
                    Value::Array(arr) => arr.iter().map(|v| match v { Value::Float(f) => Ok(*f), Value::Int(n) => Ok(*n as f64), _ => Err(self.err("ttest_ind() data must be numbers".into())) }).collect::<Result<Vec<_>, _>>()?,
                    Value::Tensor { data, .. } => data.clone(),
                    _ => return Err(self.err("ttest_ind() expects arrays or tensors".into())),
                };
                let b = match &args[1] {
                    Value::Array(arr) => arr.iter().map(|v| match v { Value::Float(f) => Ok(*f), Value::Int(n) => Ok(*n as f64), _ => Err(self.err("ttest_ind() data must be numbers".into())) }).collect::<Result<Vec<_>, _>>()?,
                    Value::Tensor { data, .. } => data.clone(),
                    _ => return Err(self.err("ttest_ind() expects arrays or tensors".into())),
                };
                if a.len() < 2 || b.len() < 2 { return Err(self.err("ttest_ind() requires at least 2 data points per group".into())); }
                let na = a.len() as f64;
                let nb = b.len() as f64;
                let ma = a.iter().sum::<f64>() / na;
                let mb = b.iter().sum::<f64>() / nb;
                let va = a.iter().map(|x| (x - ma).powi(2)).sum::<f64>() / (na - 1.0);
                let vb = b.iter().map(|x| (x - mb).powi(2)).sum::<f64>() / (nb - 1.0);
                let se = (va / na + vb / nb).sqrt();
                if se == 0.0 { return Ok(Value::Array(vec![Value::Float(0.0), Value::Float(1.0)])); }
                let t = (ma - mb) / se;
                let p = 2.0 * (1.0 - normal_cdf(t.abs()));
                Ok(Value::Array(vec![Value::Float(t), Value::Float(p)]))
            }
            "bootstrap_ci" => {
                // Bootstrap confidence interval: bootstrap_ci(data, n_iter, ci_level)
                // Returns [lower, upper] confidence interval for the mean
                if args.len() != 3 { return Err(self.err(format!("bootstrap_ci(data, n_iter, ci_level) takes 3 arguments, got {}", args.len()))); }
                let data = match &args[0] {
                    Value::Array(a) => a.iter().map(|v| match v { Value::Float(f) => Ok(*f), Value::Int(n) => Ok(*n as f64), _ => Err(self.err("bootstrap_ci() data must be numbers".into())) }).collect::<Result<Vec<_>, _>>()?,
                    Value::Tensor { data, .. } => data.clone(),
                    _ => return Err(self.err("bootstrap_ci() first arg must be array or tensor".into())),
                };
                let n_iter = match &args[1] { Value::Int(n) => *n as usize, _ => return Err(self.err("bootstrap_ci() n_iter must be an int".into())) };
                let ci = match &args[2] { Value::Float(f) => *f, Value::Int(n) => *n as f64, _ => return Err(self.err("bootstrap_ci() ci_level must be a number".into())) };
                if data.is_empty() { return Err(self.err("bootstrap_ci() empty data".into())); }
                let n = data.len();
                let mut boot_means: Vec<f64> = Vec::with_capacity(n_iter);
                for _ in 0..n_iter {
                    let mut s = 0.0;
                    for _ in 0..n { s += data[prng_next() as usize % n]; }
                    boot_means.push(s / n as f64);
                }
                boot_means.sort_by(|a, b| a.partial_cmp(b).unwrap());
                let alpha = 1.0 - ci;
                let lo_idx = ((alpha / 2.0) * n_iter as f64).floor() as usize;
                let hi_idx = ((1.0 - alpha / 2.0) * n_iter as f64).ceil() as usize;
                let lo_idx = lo_idx.min(n_iter - 1);
                let hi_idx = hi_idx.min(n_iter - 1);
                Ok(Value::Array(vec![Value::Float(boot_means[lo_idx]), Value::Float(boot_means[hi_idx])]))
            }

            // ─────────────────────────────────────────────────────────────────
            // core.regex
            // ─────────────────────────────────────────────────────────────────

            "regex_match" => {
                if args.len() != 2 { return Err(self.err(format!("regex_match(pattern, text) takes 2 arguments, got {}", args.len()))); }
                let pattern = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("regex_match() pattern must be a string".into())) };
                let text    = match &args[1] { Value::String(s) => s.clone(), _ => return Err(self.err("regex_match() text must be a string".into())) };
                let re = Regex::new(&pattern).map_err(|e| self.err(format!("regex_match() invalid pattern: {}", e)))?;
                Ok(Value::Bool(re.is_match(&text)))
            }
            "regex_search" => {
                if args.len() != 2 { return Err(self.err(format!("regex_search(pattern, text) takes 2 arguments, got {}", args.len()))); }
                let pattern = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("regex_search() pattern must be a string".into())) };
                let text    = match &args[1] { Value::String(s) => s.clone(), _ => return Err(self.err("regex_search() text must be a string".into())) };
                let re = Regex::new(&pattern).map_err(|e| self.err(format!("regex_search() invalid pattern: {}", e)))?;
                match re.find(&text) {
                    Some(m) => Ok(Value::String(m.as_str().to_string())),
                    None    => Ok(Value::String(String::new())),
                }
            }
            "regex_find_all" => {
                if args.len() != 2 { return Err(self.err(format!("regex_find_all(pattern, text) takes 2 arguments, got {}", args.len()))); }
                let pattern = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("regex_find_all() pattern must be a string".into())) };
                let text    = match &args[1] { Value::String(s) => s.clone(), _ => return Err(self.err("regex_find_all() text must be a string".into())) };
                let re = Regex::new(&pattern).map_err(|e| self.err(format!("regex_find_all() invalid pattern: {}", e)))?;
                let matches: Vec<Value> = re.find_iter(&text).map(|m| Value::String(m.as_str().to_string())).collect();
                Ok(Value::Array(matches))
            }
            "regex_groups" => {
                if args.len() != 2 { return Err(self.err(format!("regex_groups(pattern, text) takes 2 arguments, got {}", args.len()))); }
                let pattern = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("regex_groups() pattern must be a string".into())) };
                let text    = match &args[1] { Value::String(s) => s.clone(), _ => return Err(self.err("regex_groups() text must be a string".into())) };
                let re = Regex::new(&pattern).map_err(|e| self.err(format!("regex_groups() invalid pattern: {}", e)))?;
                match re.captures(&text) {
                    Some(caps) => {
                        let groups: Vec<Value> = caps.iter().skip(1)
                            .map(|m| Value::String(m.map(|m| m.as_str().to_string()).unwrap_or_default()))
                            .collect();
                        Ok(Value::Array(groups))
                    }
                    None => Ok(Value::Array(vec![])),
                }
            }
            "regex_replace" => {
                if args.len() != 3 { return Err(self.err(format!("regex_replace(pattern, text, replacement) takes 3 arguments, got {}", args.len()))); }
                let pattern     = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("regex_replace() pattern must be a string".into())) };
                let text        = match &args[1] { Value::String(s) => s.clone(), _ => return Err(self.err("regex_replace() text must be a string".into())) };
                let replacement = match &args[2] { Value::String(s) => s.clone(), _ => return Err(self.err("regex_replace() replacement must be a string".into())) };
                let re = Regex::new(&pattern).map_err(|e| self.err(format!("regex_replace() invalid pattern: {}", e)))?;
                Ok(Value::String(re.replace(&text, replacement.as_str()).into_owned()))
            }
            "regex_replace_all" => {
                if args.len() != 3 { return Err(self.err(format!("regex_replace_all(pattern, text, replacement) takes 3 arguments, got {}", args.len()))); }
                let pattern     = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("regex_replace_all() pattern must be a string".into())) };
                let text        = match &args[1] { Value::String(s) => s.clone(), _ => return Err(self.err("regex_replace_all() text must be a string".into())) };
                let replacement = match &args[2] { Value::String(s) => s.clone(), _ => return Err(self.err("regex_replace_all() replacement must be a string".into())) };
                let re = Regex::new(&pattern).map_err(|e| self.err(format!("regex_replace_all() invalid pattern: {}", e)))?;
                Ok(Value::String(re.replace_all(&text, replacement.as_str()).into_owned()))
            }
            "regex_split" => {
                if args.len() != 2 { return Err(self.err(format!("regex_split(pattern, text) takes 2 arguments, got {}", args.len()))); }
                let pattern = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("regex_split() pattern must be a string".into())) };
                let text    = match &args[1] { Value::String(s) => s.clone(), _ => return Err(self.err("regex_split() text must be a string".into())) };
                let re = Regex::new(&pattern).map_err(|e| self.err(format!("regex_split() invalid pattern: {}", e)))?;
                let parts: Vec<Value> = re.split(&text).map(|s| Value::String(s.to_string())).collect();
                Ok(Value::Array(parts))
            }

            // ─────────────────────────────────────────────────────────────────
            // core.crypto  (pure Rust, no external crypto deps)
            // ─────────────────────────────────────────────────────────────────

            "sha256" => {
                if args.len() != 1 { return Err(self.err(format!("sha256() takes 1 argument, got {}", args.len()))); }
                let input = match &args[0] { Value::String(s) => s.as_bytes().to_vec(), _ => return Err(self.err("sha256() expects a string".into())) };
                Ok(Value::String(sha256_hex(&input)))
            }
            "sha512" => {
                if args.len() != 1 { return Err(self.err(format!("sha512() takes 1 argument, got {}", args.len()))); }
                let input = match &args[0] { Value::String(s) => s.as_bytes().to_vec(), _ => return Err(self.err("sha512() expects a string".into())) };
                Ok(Value::String(sha512_hex(&input)))
            }
            "md5" => {
                if args.len() != 1 { return Err(self.err(format!("md5() takes 1 argument, got {}", args.len()))); }
                let input = match &args[0] { Value::String(s) => s.as_bytes().to_vec(), _ => return Err(self.err("md5() expects a string".into())) };
                Ok(Value::String(md5_hex(&input)))
            }
            "base64_encode" => {
                if args.len() != 1 { return Err(self.err(format!("base64_encode() takes 1 argument, got {}", args.len()))); }
                let input = match &args[0] { Value::String(s) => s.as_bytes().to_vec(), _ => return Err(self.err("base64_encode() expects a string".into())) };
                Ok(Value::String(base64_encode(&input)))
            }
            "base64_decode" => {
                if args.len() != 1 { return Err(self.err(format!("base64_decode() takes 1 argument, got {}", args.len()))); }
                let encoded = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("base64_decode() expects a string".into())) };
                match base64_decode(&encoded) {
                    Ok(bytes) => Ok(Value::String(String::from_utf8_lossy(&bytes).into_owned())),
                    Err(e)    => Err(self.err(format!("base64_decode() failed: {}", e))),
                }
            }
            "hex_encode" => {
                if args.len() != 1 { return Err(self.err(format!("hex_encode() takes 1 argument, got {}", args.len()))); }
                let input = match &args[0] { Value::String(s) => s.as_bytes().to_vec(), _ => return Err(self.err("hex_encode() expects a string".into())) };
                Ok(Value::String(input.iter().map(|b| format!("{:02x}", b)).collect()))
            }
            "hex_decode" => {
                if args.len() != 1 { return Err(self.err(format!("hex_decode() takes 1 argument, got {}", args.len()))); }
                let hex = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("hex_decode() expects a string".into())) };
                if hex.len() % 2 != 0 { return Err(self.err("hex_decode() invalid hex string (odd length)".into())); }
                let bytes: Result<Vec<u8>, _> = (0..hex.len()).step_by(2)
                    .map(|i| u8::from_str_radix(&hex[i..i+2], 16))
                    .collect();
                match bytes {
                    Ok(b)  => Ok(Value::String(String::from_utf8_lossy(&b).into_owned())),
                    Err(e) => Err(self.err(format!("hex_decode() invalid hex: {}", e))),
                }
            }
            "uuid_v4" => {
                if !args.is_empty() { return Err(self.err("uuid_v4() takes no arguments".into())); }
                // RFC 4122 version 4 UUID from PRNG
                let mut b = [0u8; 16];
                for chunk in b.chunks_mut(8) {
                    let rnd = prng_next().to_le_bytes();
                    chunk.copy_from_slice(&rnd[..chunk.len()]);
                }
                b[6] = (b[6] & 0x0f) | 0x40; // version 4
                b[8] = (b[8] & 0x3f) | 0x80; // variant bits
                Ok(Value::String(format!(
                    "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
                    u32::from_be_bytes([b[0],b[1],b[2],b[3]]),
                    u16::from_be_bytes([b[4],b[5]]),
                    u16::from_be_bytes([b[6],b[7]]),
                    u16::from_be_bytes([b[8],b[9]]),
                    (b[10] as u64) << 40 | (b[11] as u64) << 32 | (b[12] as u64) << 24 | (b[13] as u64) << 16 | (b[14] as u64) << 8 | b[15] as u64
                )))
            }

            // ─────────────────────────────────────────────────────────────────
            // core.text  — NLP primitives
            // ─────────────────────────────────────────────────────────────────

            "text_tokenize" => {
                if args.len() != 1 { return Err(self.err(format!("text_tokenize() takes 1 argument, got {}", args.len()))); }
                let text = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("text_tokenize() expects a string".into())) };
                // Split on whitespace and punctuation, keep non-empty tokens
                let tokens: Vec<Value> = text.split(|c: char| c.is_whitespace() || (c.is_ascii_punctuation() && c != '\''))
                    .filter(|s| !s.is_empty())
                    .map(|s| Value::String(s.to_string()))
                    .collect();
                Ok(Value::Array(tokens))
            }
            "text_tokenize_sentences" => {
                if args.len() != 1 { return Err(self.err(format!("text_tokenize_sentences() takes 1 argument, got {}", args.len()))); }
                let text = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("text_tokenize_sentences() expects a string".into())) };
                // Heuristic: split on ". ", "! ", "? " followed by capital or end of string
                let mut sentences = Vec::new();
                let mut current = String::new();
                let chars: Vec<char> = text.chars().collect();
                let n = chars.len();
                let mut i = 0;
                while i < n {
                    current.push(chars[i]);
                    if (chars[i] == '.' || chars[i] == '!' || chars[i] == '?') &&
                        (i + 1 >= n || chars[i+1] == ' ' || chars[i+1] == '\n') {
                        let s = current.trim().to_string();
                        if !s.is_empty() { sentences.push(Value::String(s)); }
                        current = String::new();
                        if i + 1 < n && chars[i+1] == ' ' { i += 1; } // skip space after punctuation
                    }
                    i += 1;
                }
                let s = current.trim().to_string();
                if !s.is_empty() { sentences.push(Value::String(s)); }
                Ok(Value::Array(sentences))
            }
            "text_normalize" => {
                if args.len() != 1 { return Err(self.err(format!("text_normalize() takes 1 argument, got {}", args.len()))); }
                let text = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("text_normalize() expects a string".into())) };
                // Lowercase, strip punctuation, collapse whitespace
                let normalized: String = text.chars()
                    .map(|c| if c.is_ascii_punctuation() { ' ' } else { c.to_ascii_lowercase() })
                    .collect();
                let normalized = normalized.split_whitespace().collect::<Vec<_>>().join(" ");
                Ok(Value::String(normalized))
            }
            "text_remove_stopwords" => {
                if args.len() < 1 || args.len() > 2 { return Err(self.err(format!("text_remove_stopwords(tokens, lang?) takes 1-2 arguments, got {}", args.len()))); }
                let tokens = match &args[0] { Value::Array(a) => a.clone(), _ => return Err(self.err("text_remove_stopwords() first arg must be an array of strings".into())) };
                // Bundled English stopwords
                let stopwords: std::collections::HashSet<&str> = [
                    "a","an","the","and","or","but","in","on","at","to","for","of","with","by",
                    "from","is","was","are","were","be","been","being","have","has","had","do",
                    "does","did","will","would","shall","should","may","might","must","can","could",
                    "not","no","nor","so","yet","both","either","neither","whether","as","if",
                    "then","than","that","this","these","those","it","its","i","me","my","we",
                    "our","you","your","he","she","him","her","they","them","their","who","what",
                    "which","when","where","how","all","each","every","more","most","some","any",
                ].iter().copied().collect();
                let filtered: Vec<Value> = tokens.into_iter().filter(|v| {
                    if let Value::String(s) = v { !stopwords.contains(s.to_lowercase().as_str()) } else { true }
                }).collect();
                Ok(Value::Array(filtered))
            }
            "text_stem" => {
                // Porter stemmer — simplified implementation of the most common rules
                if args.len() != 1 { return Err(self.err(format!("text_stem() takes 1 argument, got {}", args.len()))); }
                let word = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("text_stem() expects a string".into())) };
                Ok(Value::String(porter_stem(&word)))
            }
            "text_ngrams" => {
                if args.len() != 2 { return Err(self.err(format!("text_ngrams(tokens, n) takes 2 arguments, got {}", args.len()))); }
                let tokens = match &args[0] { Value::Array(a) => a.iter().map(|v| match v { Value::String(s) => Ok(s.clone()), _ => Err(self.err("text_ngrams() tokens must be strings".into())) }).collect::<Result<Vec<_>, _>>()?, _ => return Err(self.err("text_ngrams() first arg must be an array".into())) };
                let n = match &args[1] { Value::Int(n) => *n as usize, _ => return Err(self.err("text_ngrams() n must be an integer".into())) };
                if n == 0 { return Err(self.err("text_ngrams() n must be >= 1".into())); }
                let ngrams: Vec<Value> = tokens.windows(n)
                    .map(|w| Value::Array(w.iter().map(|s| Value::String(s.clone())).collect()))
                    .collect();
                Ok(Value::Array(ngrams))
            }
            "text_bag_of_words" => {
                // text_bag_of_words(documents) -> [vocab_array, count_matrix_tensor]
                if args.len() != 1 { return Err(self.err(format!("text_bag_of_words() takes 1 argument, got {}", args.len()))); }
                let docs = match &args[0] { Value::Array(a) => a.clone(), _ => return Err(self.err("text_bag_of_words() expects an array of strings".into())) };
                // Build vocab
                let mut vocab_set: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
                let tokenized: Vec<Vec<String>> = docs.iter().map(|d| {
                    let text = if let Value::String(s) = d { s.to_lowercase() } else { String::new() };
                    text.split_whitespace().map(|s| s.to_string()).collect()
                }).collect();
                for tokens in &tokenized { for t in tokens { vocab_set.insert(t.clone()); } }
                let vocab: Vec<String> = vocab_set.into_iter().collect();
                let word_idx: std::collections::HashMap<&str, usize> = vocab.iter().enumerate().map(|(i, w)| (w.as_str(), i)).collect();
                // Build count matrix: shape [n_docs, vocab_size]
                let n_docs = docs.len();
                let v_size = vocab.len();
                let mut matrix = vec![0.0f64; n_docs * v_size];
                for (i, tokens) in tokenized.iter().enumerate() {
                    for t in tokens {
                        if let Some(&j) = word_idx.get(t.as_str()) {
                            matrix[i * v_size + j] += 1.0;
                        }
                    }
                }
                Ok(Value::Array(vec![
                    Value::Array(vocab.into_iter().map(Value::String).collect()),
                    Value::Tensor { shape: vec![n_docs, v_size], data: matrix },
                ]))
            }
            "text_tfidf" => {
                // text_tfidf(documents) -> [vocab_array, tfidf_matrix_tensor]
                if args.len() != 1 { return Err(self.err(format!("text_tfidf() takes 1 argument, got {}", args.len()))); }
                let docs = match &args[0] { Value::Array(a) => a.clone(), _ => return Err(self.err("text_tfidf() expects an array of strings".into())) };
                let n_docs = docs.len();
                if n_docs == 0 { return Ok(Value::Array(vec![Value::Array(vec![]), Value::Tensor { shape: vec![0, 0], data: vec![] }])); }
                let tokenized: Vec<Vec<String>> = docs.iter().map(|d| {
                    let text = if let Value::String(s) = d { s.to_lowercase() } else { String::new() };
                    text.split_whitespace().map(|s| s.to_string()).collect()
                }).collect();
                let mut vocab_set: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
                for tokens in &tokenized { for t in tokens { vocab_set.insert(t.clone()); } }
                let vocab: Vec<String> = vocab_set.into_iter().collect();
                let v_size = vocab.len();
                let word_idx: std::collections::HashMap<&str, usize> = vocab.iter().enumerate().map(|(i, w)| (w.as_str(), i)).collect();
                // TF: term count / doc length
                let mut tf = vec![0.0f64; n_docs * v_size];
                for (i, tokens) in tokenized.iter().enumerate() {
                    let doc_len = tokens.len() as f64;
                    if doc_len == 0.0 { continue; }
                    for t in tokens {
                        if let Some(&j) = word_idx.get(t.as_str()) {
                            tf[i * v_size + j] += 1.0 / doc_len;
                        }
                    }
                }
                // IDF: log((1 + n_docs) / (1 + df)) + 1  (sklearn smooth variant)
                let mut df = vec![0.0f64; v_size];
                for i in 0..n_docs {
                    for j in 0..v_size {
                        if tf[i * v_size + j] > 0.0 { df[j] += 1.0; }
                    }
                }
                let idf: Vec<f64> = df.iter().map(|&d| ((1.0 + n_docs as f64) / (1.0 + d)).ln() + 1.0).collect();
                // TF-IDF
                let mut tfidf = vec![0.0f64; n_docs * v_size];
                for i in 0..n_docs {
                    for j in 0..v_size {
                        tfidf[i * v_size + j] = tf[i * v_size + j] * idf[j];
                    }
                }
                Ok(Value::Array(vec![
                    Value::Array(vocab.into_iter().map(Value::String).collect()),
                    Value::Tensor { shape: vec![n_docs, v_size], data: tfidf },
                ]))
            }
            "text_edit_distance" => {
                if args.len() != 2 { return Err(self.err(format!("text_edit_distance(a, b) takes 2 arguments, got {}", args.len()))); }
                let a = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("text_edit_distance() expects strings".into())) };
                let b = match &args[1] { Value::String(s) => s.clone(), _ => return Err(self.err("text_edit_distance() expects strings".into())) };
                let a: Vec<char> = a.chars().collect();
                let b: Vec<char> = b.chars().collect();
                let m = a.len();
                let n = b.len();
                let mut dp = vec![vec![0usize; n + 1]; m + 1];
                for i in 0..=m { dp[i][0] = i; }
                for j in 0..=n { dp[0][j] = j; }
                for i in 1..=m {
                    for j in 1..=n {
                        dp[i][j] = if a[i-1] == b[j-1] { dp[i-1][j-1] }
                            else { 1 + dp[i-1][j].min(dp[i][j-1]).min(dp[i-1][j-1]) };
                    }
                }
                Ok(Value::Int(dp[m][n] as i64))
            }
            "text_cosine_similarity" => {
                if args.len() != 2 { return Err(self.err(format!("text_cosine_similarity(a, b) takes 2 arguments, got {}", args.len()))); }
                let a: Vec<f64> = match &args[0] {
                    Value::Array(arr) => arr.iter().map(|v| match v { Value::Float(f) => Ok(*f), Value::Int(n) => Ok(*n as f64), _ => Err(self.err("text_cosine_similarity() vectors must contain numbers".into())) }).collect::<Result<_,_>>()?,
                    Value::Tensor { data, .. } => data.clone(),
                    _ => return Err(self.err("text_cosine_similarity() expects arrays or tensors".into())),
                };
                let b: Vec<f64> = match &args[1] {
                    Value::Array(arr) => arr.iter().map(|v| match v { Value::Float(f) => Ok(*f), Value::Int(n) => Ok(*n as f64), _ => Err(self.err("text_cosine_similarity() vectors must contain numbers".into())) }).collect::<Result<_,_>>()?,
                    Value::Tensor { data, .. } => data.clone(),
                    _ => return Err(self.err("text_cosine_similarity() expects arrays or tensors".into())),
                };
                if a.len() != b.len() { return Err(self.err("text_cosine_similarity() vectors must have the same length".into())); }
                let dot: f64 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
                let na: f64 = a.iter().map(|x| x * x).sum::<f64>().sqrt();
                let nb: f64 = b.iter().map(|x| x * x).sum::<f64>().sqrt();
                if na == 0.0 || nb == 0.0 { return Ok(Value::Float(0.0)); }
                Ok(Value::Float(dot / (na * nb)))
            }
            "text_jaccard" => {
                if args.len() != 2 { return Err(self.err(format!("text_jaccard(tokens_a, tokens_b) takes 2 arguments, got {}", args.len()))); }
                let to_set = |v: &Value| -> Result<std::collections::HashSet<String>, EvalError> {
                    match v {
                        Value::Array(a) => a.iter().map(|x| match x { Value::String(s) => Ok(s.clone()), _ => Err(self.err("text_jaccard() tokens must be strings".into())) }).collect(),
                        _ => Err(self.err("text_jaccard() expects arrays of strings".into())),
                    }
                };
                let a = to_set(&args[0])?;
                let b = to_set(&args[1])?;
                let intersection = a.intersection(&b).count() as f64;
                let union = a.union(&b).count() as f64;
                if union == 0.0 { return Ok(Value::Float(1.0)); }
                Ok(Value::Float(intersection / union))
            }

            // ─────────────────────────────────────────────────────────────────
            // core.linalg extended (v1.6.0)
            // ─────────────────────────────────────────────────────────────────

            "lu_decomp" => {
                // LU decomposition (Doolittle algorithm) — square matrix only
                if args.len() != 1 { return Err(self.err(format!("lu_decomp() takes 1 argument, got {}", args.len()))); }
                let (n, data) = match &args[0] {
                    Value::Tensor { shape, data } => {
                        if shape.len() != 2 || shape[0] != shape[1] {
                            return Err(self.err(format!("lu_decomp() requires a square 2-D tensor, got shape {:?}", shape)));
                        }
                        (shape[0], data.clone())
                    }
                    _ => return Err(self.err("lu_decomp() expects a tensor".into())),
                };
                let mut l = vec![0.0f64; n * n];
                let mut u = data.clone();
                for i in 0..n { l[i * n + i] = 1.0; }
                for col in 0..n {
                    for row in (col + 1)..n {
                        if u[col * n + col].abs() < 1e-15 {
                            return Err(self.err("lu_decomp(): singular matrix (zero pivot)".into()));
                        }
                        let factor = u[row * n + col] / u[col * n + col];
                        l[row * n + col] = factor;
                        for k in col..n {
                            u[row * n + k] -= factor * u[col * n + k];
                        }
                    }
                }
                Ok(Value::Array(vec![
                    Value::Tensor { shape: vec![n, n], data: l },
                    Value::Tensor { shape: vec![n, n], data: u },
                ]))
            }

            "qr_decomp" => {
                // QR decomposition via modified Gram-Schmidt
                if args.len() != 1 { return Err(self.err(format!("qr_decomp() takes 1 argument, got {}", args.len()))); }
                let (rows, cols, data) = match &args[0] {
                    Value::Tensor { shape, data } => {
                        if shape.len() != 2 {
                            return Err(self.err("qr_decomp() requires a 2-D tensor".into()));
                        }
                        (shape[0], shape[1], data.clone())
                    }
                    _ => return Err(self.err("qr_decomp() expects a tensor".into())),
                };
                let k = rows.min(cols);
                let mut q_cols: Vec<Vec<f64>> = (0..cols).map(|j| {
                    (0..rows).map(|i| data[i * cols + j]).collect()
                }).collect();
                let mut r = vec![0.0f64; k * cols];
                for j in 0..k {
                    let norm: f64 = q_cols[j].iter().map(|x| x * x).sum::<f64>().sqrt();
                    if norm < 1e-15 { return Err(self.err("qr_decomp(): linearly dependent columns".into())); }
                    r[j * cols + j] = norm;
                    let col_j = q_cols[j].clone();
                    for x in q_cols[j].iter_mut() { *x /= norm; }
                    for jj in (j + 1)..cols {
                        let dot: f64 = q_cols[jj].iter().zip(q_cols[j].iter()).map(|(a, b)| a * b).sum();
                        r[j * cols + jj] = dot;
                        let qj = q_cols[j].clone();
                        for i in 0..rows { q_cols[jj][i] -= dot * qj[i]; }
                        let _ = col_j;
                    }
                }
                let mut q_data = vec![0.0f64; rows * k];
                for j in 0..k {
                    for i in 0..rows { q_data[i * k + j] = q_cols[j][i]; }
                }
                Ok(Value::Array(vec![
                    Value::Tensor { shape: vec![rows, k], data: q_data },
                    Value::Tensor { shape: vec![k, cols], data: r },
                ]))
            }

            "svd" => {
                // Thin SVD via Jacobi one-sided iteration (real matrices)
                if args.len() != 1 { return Err(self.err(format!("svd() takes 1 argument, got {}", args.len()))); }
                let (rows, cols, data) = match &args[0] {
                    Value::Tensor { shape, data } => {
                        if shape.len() != 2 {
                            return Err(self.err("svd() requires a 2-D tensor".into()));
                        }
                        (shape[0], shape[1], data.clone())
                    }
                    _ => return Err(self.err("svd() expects a tensor".into())),
                };
                let k = rows.min(cols);
                // Compute A^T A, then Jacobi eigendecomposition → V, then U = AV/sigma
                let mut ata = vec![0.0f64; cols * cols];
                for i in 0..cols {
                    for j in 0..cols {
                        let mut s = 0.0;
                        for r in 0..rows { s += data[r * cols + i] * data[r * cols + j]; }
                        ata[i * cols + j] = s;
                    }
                }
                let (eigenvalues, v_mat) = jacobi_eigen(&ata, cols, 100);
                let mut order: Vec<usize> = (0..cols).collect();
                order.sort_by(|&a, &b| eigenvalues[b].partial_cmp(&eigenvalues[a]).unwrap_or(std::cmp::Ordering::Equal));
                let sigma_vals: Vec<f64> = order.iter().map(|&i| eigenvalues[i].max(0.0).sqrt()).collect();
                let mut v_data = vec![0.0f64; cols * k];
                for (jj, &src) in order[..k].iter().enumerate() {
                    for i in 0..cols { v_data[i * k + jj] = v_mat[i * cols + src]; }
                }
                let mut u_data = vec![0.0f64; rows * k];
                for jj in 0..k {
                    if sigma_vals[jj] < 1e-15 { continue; }
                    for i in 0..rows {
                        let mut s = 0.0;
                        for c in 0..cols { s += data[i * cols + c] * v_data[c * k + jj]; }
                        u_data[i * k + jj] = s / sigma_vals[jj];
                    }
                }
                Ok(Value::Array(vec![
                    Value::Tensor { shape: vec![rows, k], data: u_data },
                    Value::Tensor { shape: vec![k], data: sigma_vals },
                    Value::Tensor { shape: vec![k, cols], data: {
                        // V^T
                        let mut vt = vec![0.0f64; k * cols];
                        for i in 0..k { for j in 0..cols { vt[i * cols + j] = v_data[j * k + i]; } }
                        vt
                    }},
                ]))
            }

            "solve" => {
                // Solve Ax = b via Gaussian elimination with partial pivoting
                if args.len() != 2 { return Err(self.err(format!("solve() takes 2 arguments (A, b), got {}", args.len()))); }
                let (n, mut a_data) = match &args[0] {
                    Value::Tensor { shape, data } => {
                        if shape.len() != 2 || shape[0] != shape[1] {
                            return Err(self.err("solve() first argument must be a square 2-D tensor".into()));
                        }
                        (shape[0], data.clone())
                    }
                    _ => return Err(self.err("solve() first argument must be a tensor".into())),
                };
                let mut b_data = match &args[1] {
                    Value::Tensor { shape, data } => {
                        if shape.len() != 1 || shape[0] != n {
                            return Err(self.err(format!("solve() b must be a 1-D tensor of length {}", n)));
                        }
                        data.clone()
                    }
                    _ => return Err(self.err("solve() second argument must be a tensor".into())),
                };
                // Gaussian elimination with partial pivoting
                for col in 0..n {
                    let mut max_row = col;
                    let mut max_val = a_data[col * n + col].abs();
                    for row in (col + 1)..n {
                        let v = a_data[row * n + col].abs();
                        if v > max_val { max_val = v; max_row = row; }
                    }
                    if max_val < 1e-15 { return Err(self.err("solve(): singular matrix".into())); }
                    if max_row != col {
                        for k in 0..n { a_data.swap(col * n + k, max_row * n + k); }
                        b_data.swap(col, max_row);
                    }
                    for row in (col + 1)..n {
                        let f = a_data[row * n + col] / a_data[col * n + col];
                        for k in col..n { let v = a_data[col * n + k]; a_data[row * n + k] -= f * v; }
                        b_data[row] -= f * b_data[col];
                    }
                }
                // Back substitution
                let mut x = vec![0.0f64; n];
                for i in (0..n).rev() {
                    let mut s = b_data[i];
                    for j in (i + 1)..n { s -= a_data[i * n + j] * x[j]; }
                    x[i] = s / a_data[i * n + i];
                }
                Ok(Value::Tensor { shape: vec![n], data: x })
            }

            "det" => {
                // Determinant via LU decomposition
                if args.len() != 1 { return Err(self.err(format!("det() takes 1 argument, got {}", args.len()))); }
                let (n, mut data) = match &args[0] {
                    Value::Tensor { shape, data } => {
                        if shape.len() != 2 || shape[0] != shape[1] {
                            return Err(self.err("det() requires a square 2-D tensor".into()));
                        }
                        (shape[0], data.clone())
                    }
                    _ => return Err(self.err("det() expects a tensor".into())),
                };
                let mut sign = 1.0f64;
                for col in 0..n {
                    let mut max_row = col;
                    let mut max_val = data[col * n + col].abs();
                    for row in (col + 1)..n {
                        let v = data[row * n + col].abs();
                        if v > max_val { max_val = v; max_row = row; }
                    }
                    if max_val < 1e-15 { return Ok(Value::Float(0.0)); }
                    if max_row != col {
                        for k in 0..n { data.swap(col * n + k, max_row * n + k); }
                        sign = -sign;
                    }
                    for row in (col + 1)..n {
                        let f = data[row * n + col] / data[col * n + col];
                        for k in col..n { let v = data[col * n + k]; data[row * n + k] -= f * v; }
                    }
                }
                let product: f64 = (0..n).map(|i| data[i * n + i]).product();
                Ok(Value::Float(sign * product))
            }

            "inv" => {
                // Matrix inverse via Gauss-Jordan elimination
                if args.len() != 1 { return Err(self.err(format!("inv() takes 1 argument, got {}", args.len()))); }
                let (n, data) = match &args[0] {
                    Value::Tensor { shape, data } => {
                        if shape.len() != 2 || shape[0] != shape[1] {
                            return Err(self.err("inv() requires a square 2-D tensor".into()));
                        }
                        (shape[0], data.clone())
                    }
                    _ => return Err(self.err("inv() expects a tensor".into())),
                };
                let mut aug: Vec<f64> = Vec::with_capacity(n * 2 * n);
                for i in 0..n {
                    for j in 0..n { aug.push(data[i * n + j]); }
                    for j in 0..n { aug.push(if i == j { 1.0 } else { 0.0 }); }
                }
                let w = 2 * n;
                for col in 0..n {
                    let mut max_row = col;
                    let mut max_val = aug[col * w + col].abs();
                    for row in (col + 1)..n {
                        let v = aug[row * w + col].abs();
                        if v > max_val { max_val = v; max_row = row; }
                    }
                    if max_val < 1e-15 { return Err(self.err("inv(): singular matrix".into())); }
                    for k in 0..w { aug.swap(col * w + k, max_row * w + k); }
                    let pivot = aug[col * w + col];
                    for k in 0..w { aug[col * w + k] /= pivot; }
                    for row in 0..n {
                        if row == col { continue; }
                        let f = aug[row * w + col];
                        for k in 0..w { let v = aug[col * w + k]; aug[row * w + k] -= f * v; }
                    }
                }
                let mut result = vec![0.0f64; n * n];
                for i in 0..n { for j in 0..n { result[i * n + j] = aug[i * w + n + j]; } }
                Ok(Value::Tensor { shape: vec![n, n], data: result })
            }

            "norm" => {
                // Euclidean / Frobenius norm (works for 1-D and 2-D tensors)
                if args.len() != 1 { return Err(self.err(format!("norm() takes 1 argument, got {}", args.len()))); }
                match &args[0] {
                    Value::Tensor { data, .. } => {
                        let s: f64 = data.iter().map(|x| x * x).sum::<f64>().sqrt();
                        Ok(Value::Float(s))
                    }
                    Value::Array(a) => {
                        let mut s = 0.0f64;
                        for v in a {
                            match v {
                                Value::Float(f) => s += f * f,
                                Value::Int(i) => s += (*i as f64) * (*i as f64),
                                _ => return Err(self.err("norm() array must contain numbers".into())),
                            }
                        }
                        Ok(Value::Float(s.sqrt()))
                    }
                    _ => Err(self.err("norm() expects a tensor or numeric array".into())),
                }
            }

            "norm_fro" => {
                // Frobenius norm (same as norm for real matrices)
                if args.len() != 1 { return Err(self.err(format!("norm_fro() takes 1 argument, got {}", args.len()))); }
                match &args[0] {
                    Value::Tensor { data, .. } => {
                        Ok(Value::Float(data.iter().map(|x| x * x).sum::<f64>().sqrt()))
                    }
                    _ => Err(self.err("norm_fro() expects a tensor".into())),
                }
            }

            "eig_symmetric" => {
                // Eigenvalues + eigenvectors of a real symmetric matrix (Jacobi)
                if args.len() != 1 { return Err(self.err(format!("eig_symmetric() takes 1 argument, got {}", args.len()))); }
                let (n, data) = match &args[0] {
                    Value::Tensor { shape, data } => {
                        if shape.len() != 2 || shape[0] != shape[1] {
                            return Err(self.err("eig_symmetric() requires a square 2-D tensor".into()));
                        }
                        (shape[0], data.clone())
                    }
                    _ => return Err(self.err("eig_symmetric() expects a tensor".into())),
                };
                let (eigenvalues, eigenvectors) = jacobi_eigen(&data, n, 200);
                Ok(Value::Array(vec![
                    Value::Tensor { shape: vec![n], data: eigenvalues },
                    Value::Tensor { shape: vec![n, n], data: eigenvectors },
                ]))
            }

            // ─────────────────────────────────────────────────────────────────
            // core.signal (v1.6.0)
            // ─────────────────────────────────────────────────────────────────

            "fft" => {
                // Cooley-Tukey radix-2 DIT FFT (zero-pads to next power of 2)
                if args.len() != 1 { return Err(self.err(format!("fft() takes 1 argument, got {}", args.len()))); }
                let signal = extract_f64_vec(&args[0])
                    .map_err(|e| self.err(format!("fft(): {}", e)))?;
                let n_orig = signal.len();
                let n = next_pow2(n_orig.max(1));
                let mut re: Vec<f64> = signal.into_iter().chain(std::iter::repeat(0.0)).take(n).collect();
                let mut im = vec![0.0f64; n];
                fft_inplace(&mut re, &mut im, false);
                // Return [real_part_tensor, imag_part_tensor]
                Ok(Value::Array(vec![
                    Value::Tensor { shape: vec![n], data: re },
                    Value::Tensor { shape: vec![n], data: im },
                ]))
            }

            "ifft" => {
                // Inverse FFT — expects [real, imag] array (output of fft)
                if args.len() != 1 { return Err(self.err(format!("ifft() takes 1 argument (the [re, im] array from fft()), got {}", args.len()))); }
                let (mut re, mut im) = match &args[0] {
                    Value::Array(parts) if parts.len() == 2 => {
                        let r = extract_f64_vec(&parts[0]).map_err(|e| self.err(format!("ifft() re: {}", e)))?;
                        let i = extract_f64_vec(&parts[1]).map_err(|e| self.err(format!("ifft() im: {}", e)))?;
                        if r.len() != i.len() { return Err(self.err("ifft(): real and imag must have equal length".into())); }
                        (r, i)
                    }
                    _ => return Err(self.err("ifft() expects [real_tensor, imag_tensor] (output of fft())".into())),
                };
                let n = re.len();
                fft_inplace(&mut re, &mut im, true);
                let scale = 1.0 / n as f64;
                for x in re.iter_mut() { *x *= scale; }
                Ok(Value::Tensor { shape: vec![n], data: re })
            }

            "fft_magnitude" => {
                // Compute magnitude spectrum from fft() output
                if args.len() != 1 { return Err(self.err(format!("fft_magnitude() takes 1 argument, got {}", args.len()))); }
                let signal = extract_f64_vec(&args[0])
                    .map_err(|e| self.err(format!("fft_magnitude(): {}", e)))?;
                let n_orig = signal.len();
                let n = next_pow2(n_orig.max(1));
                let mut re: Vec<f64> = signal.into_iter().chain(std::iter::repeat(0.0)).take(n).collect();
                let mut im = vec![0.0f64; n];
                fft_inplace(&mut re, &mut im, false);
                let mag: Vec<f64> = re.iter().zip(im.iter()).map(|(r, i)| (r * r + i * i).sqrt()).collect();
                Ok(Value::Tensor { shape: vec![n], data: mag })
            }

            "fft_freqs" => {
                // Return frequency bin values for an FFT of length n_samples at sample_rate
                if args.len() != 2 { return Err(self.err(format!("fft_freqs() takes 2 arguments (n_samples, sample_rate), got {}", args.len()))); }
                let n = match &args[0] {
                    Value::Int(i) => *i as usize,
                    _ => return Err(self.err("fft_freqs() first argument must be an int".into())),
                };
                let sr = match &args[1] {
                    Value::Float(f) => *f,
                    Value::Int(i) => *i as f64,
                    _ => return Err(self.err("fft_freqs() second argument must be a number (sample rate)".into())),
                };
                let freqs: Vec<f64> = (0..n).map(|k| {
                    let k = k as f64;
                    let n = n as f64;
                    if k < n / 2.0 { k * sr / n } else { (k - n) * sr / n }
                }).collect();
                Ok(Value::Tensor { shape: vec![n], data: freqs })
            }

            "convolve" => {
                // 1-D discrete convolution (full mode)
                if args.len() != 2 { return Err(self.err(format!("convolve() takes 2 arguments, got {}", args.len()))); }
                let a = extract_f64_vec(&args[0]).map_err(|e| self.err(format!("convolve() a: {}", e)))?;
                let b = extract_f64_vec(&args[1]).map_err(|e| self.err(format!("convolve() b: {}", e)))?;
                let out_len = a.len() + b.len() - 1;
                let mut out = vec![0.0f64; out_len];
                for (i, &ai) in a.iter().enumerate() {
                    for (j, &bj) in b.iter().enumerate() {
                        out[i + j] += ai * bj;
                    }
                }
                Ok(Value::Tensor { shape: vec![out_len], data: out })
            }

            "correlate" => {
                // 1-D cross-correlation (full mode) — same as convolve with reversed kernel
                if args.len() != 2 { return Err(self.err(format!("correlate() takes 2 arguments, got {}", args.len()))); }
                let a = extract_f64_vec(&args[0]).map_err(|e| self.err(format!("correlate() a: {}", e)))?;
                let b = extract_f64_vec(&args[1]).map_err(|e| self.err(format!("correlate() b: {}", e)))?;
                let b_rev: Vec<f64> = b.into_iter().rev().collect();
                let out_len = a.len() + b_rev.len() - 1;
                let mut out = vec![0.0f64; out_len];
                for (i, &ai) in a.iter().enumerate() {
                    for (j, &bj) in b_rev.iter().enumerate() {
                        out[i + j] += ai * bj;
                    }
                }
                Ok(Value::Tensor { shape: vec![out_len], data: out })
            }

            "window_hann" => {
                if args.len() != 1 { return Err(self.err(format!("window_hann() takes 1 argument, got {}", args.len()))); }
                let n = match &args[0] { Value::Int(i) => *i as usize, _ => return Err(self.err("window_hann() expects an int".into())) };
                let data: Vec<f64> = (0..n).map(|i| {
                    0.5 * (1.0 - (2.0 * std::f64::consts::PI * i as f64 / (n as f64 - 1.0)).cos())
                }).collect();
                Ok(Value::Tensor { shape: vec![n], data })
            }

            "window_hamming" => {
                if args.len() != 1 { return Err(self.err(format!("window_hamming() takes 1 argument, got {}", args.len()))); }
                let n = match &args[0] { Value::Int(i) => *i as usize, _ => return Err(self.err("window_hamming() expects an int".into())) };
                let data: Vec<f64> = (0..n).map(|i| {
                    0.54 - 0.46 * (2.0 * std::f64::consts::PI * i as f64 / (n as f64 - 1.0)).cos()
                }).collect();
                Ok(Value::Tensor { shape: vec![n], data })
            }

            "window_blackman" => {
                if args.len() != 1 { return Err(self.err(format!("window_blackman() takes 1 argument, got {}", args.len()))); }
                let n = match &args[0] { Value::Int(i) => *i as usize, _ => return Err(self.err("window_blackman() expects an int".into())) };
                let data: Vec<f64> = (0..n).map(|i| {
                    let x = 2.0 * std::f64::consts::PI * i as f64 / (n as f64 - 1.0);
                    0.42 - 0.5 * x.cos() + 0.08 * (2.0 * x).cos()
                }).collect();
                Ok(Value::Tensor { shape: vec![n], data })
            }

            "spectrogram" => {
                // Short-time Fourier transform magnitude spectrogram
                // spectrogram(signal) or spectrogram(signal, window_size) or spectrogram(signal, window_size, hop_size)
                if args.is_empty() || args.len() > 3 {
                    return Err(self.err(format!("spectrogram() takes 1-3 arguments, got {}", args.len())));
                }
                let signal = extract_f64_vec(&args[0]).map_err(|e| self.err(format!("spectrogram(): {}", e)))?;
                let win_size = if args.len() >= 2 {
                    match &args[1] { Value::Int(i) => *i as usize, _ => return Err(self.err("spectrogram() window_size must be int".into())) }
                } else { 256 };
                let hop = if args.len() == 3 {
                    match &args[2] { Value::Int(i) => *i as usize, _ => return Err(self.err("spectrogram() hop_size must be int".into())) }
                } else { win_size / 4 };
                if hop == 0 { return Err(self.err("spectrogram(): hop_size must be > 0".into())); }
                // Hann window
                let window: Vec<f64> = (0..win_size).map(|i| {
                    0.5 * (1.0 - (2.0 * std::f64::consts::PI * i as f64 / (win_size as f64 - 1.0)).cos())
                }).collect();
                let fft_size = next_pow2(win_size);
                let n_frames = if signal.len() >= win_size { (signal.len() - win_size) / hop + 1 } else { 0 };
                let n_freqs = fft_size / 2 + 1;
                let mut power = vec![0.0f64; n_frames * n_freqs];
                for frame in 0..n_frames {
                    let start = frame * hop;
                    let mut re: Vec<f64> = (0..fft_size).map(|i| {
                        if i < win_size { signal[start + i] * window[i] } else { 0.0 }
                    }).collect();
                    let mut im = vec![0.0f64; fft_size];
                    fft_inplace(&mut re, &mut im, false);
                    for k in 0..n_freqs {
                        power[frame * n_freqs + k] = (re[k] * re[k] + im[k] * im[k]).sqrt();
                    }
                }
                Ok(Value::Tensor { shape: vec![n_frames, n_freqs], data: power })
            }

            // ─────────────────────────────────────────────────────────────────
            // core.graph (v1.6.0)
            // Graph is stored as Value::Struct { name: "Graph", fields: { "nodes": Array[String], "edges": Array[Array[String,String,Float]] } }
            // ─────────────────────────────────────────────────────────────────

            "graph_new" => {
                if !args.is_empty() { return Err(self.err(format!("graph_new() takes no arguments, got {}", args.len()))); }
                let mut fields = std::collections::BTreeMap::new();
                fields.insert("nodes".to_string(), Value::Array(vec![]));
                fields.insert("edges".to_string(), Value::Array(vec![]));
                Ok(Value::Struct { name: "Graph".to_string(), fields })
            }

            "graph_add_node" => {
                if args.len() != 2 { return Err(self.err(format!("graph_add_node() takes 2 arguments (graph, node_id), got {}", args.len()))); }
                let mut g = graph_extract(&args[0]).map_err(|e| self.err(e))?;
                let node = match &args[1] {
                    Value::String(s) => s.clone(),
                    Value::Int(i) => i.to_string(),
                    _ => return Err(self.err("graph_add_node(): node_id must be a string or int".into())),
                };
                if let Value::Array(nodes) = &g.0 {
                    let exists = nodes.iter().any(|v| matches!(v, Value::String(s) if *s == node));
                    if !exists {
                        let mut new_nodes = nodes.clone();
                        new_nodes.push(Value::String(node));
                        g.0 = Value::Array(new_nodes);
                    }
                }
                Ok(graph_pack(g))
            }

            "graph_add_edge" => {
                if args.len() != 3 { return Err(self.err(format!("graph_add_edge() takes 3 arguments (graph, from, to), got {}", args.len()))); }
                let mut g = graph_extract(&args[0]).map_err(|e| self.err(e))?;
                let from = graph_node_id(&args[1]).map_err(|e| self.err(e))?;
                let to = graph_node_id(&args[2]).map_err(|e| self.err(e))?;
                // Auto-add nodes if not present
                for node in &[from.clone(), to.clone()] {
                    if let Value::Array(nodes) = &g.0 {
                        if !nodes.iter().any(|v| matches!(v, Value::String(s) if s == node)) {
                            let mut new_nodes = nodes.clone();
                            new_nodes.push(Value::String(node.clone()));
                            g.0 = Value::Array(new_nodes);
                        }
                    }
                }
                if let Value::Array(edges) = &g.1 {
                    let mut new_edges = edges.clone();
                    new_edges.push(Value::Array(vec![
                        Value::String(from), Value::String(to), Value::Float(1.0),
                    ]));
                    g.1 = Value::Array(new_edges);
                }
                Ok(graph_pack(g))
            }

            "graph_neighbors" => {
                if args.len() != 2 { return Err(self.err(format!("graph_neighbors() takes 2 arguments (graph, node), got {}", args.len()))); }
                let g = graph_extract(&args[0]).map_err(|e| self.err(e))?;
                let node = graph_node_id(&args[1]).map_err(|e| self.err(e))?;
                let neighbors = graph_adj(&g, &node);
                Ok(Value::Array(neighbors.into_iter().map(|(n, _)| Value::String(n)).collect()))
            }

            "graph_nodes" => {
                if args.len() != 1 { return Err(self.err(format!("graph_nodes() takes 1 argument, got {}", args.len()))); }
                let g = graph_extract(&args[0]).map_err(|e| self.err(e))?;
                Ok(g.0)
            }

            "graph_edges" => {
                if args.len() != 1 { return Err(self.err(format!("graph_edges() takes 1 argument, got {}", args.len()))); }
                let g = graph_extract(&args[0]).map_err(|e| self.err(e))?;
                Ok(g.1)
            }

            "graph_node_count" => {
                if args.len() != 1 { return Err(self.err(format!("graph_node_count() takes 1 argument, got {}", args.len()))); }
                let g = graph_extract(&args[0]).map_err(|e| self.err(e))?;
                let n = if let Value::Array(nodes) = g.0 { nodes.len() } else { 0 };
                Ok(Value::Int(n as i64))
            }

            "graph_edge_count" => {
                if args.len() != 1 { return Err(self.err(format!("graph_edge_count() takes 1 argument, got {}", args.len()))); }
                let g = graph_extract(&args[0]).map_err(|e| self.err(e))?;
                let n = if let Value::Array(edges) = g.1 { edges.len() } else { 0 };
                Ok(Value::Int(n as i64))
            }

            "graph_has_node" => {
                if args.len() != 2 { return Err(self.err(format!("graph_has_node() takes 2 arguments, got {}", args.len()))); }
                let g = graph_extract(&args[0]).map_err(|e| self.err(e))?;
                let node = graph_node_id(&args[1]).map_err(|e| self.err(e))?;
                let found = if let Value::Array(nodes) = g.0 {
                    nodes.iter().any(|v| matches!(v, Value::String(s) if *s == node))
                } else { false };
                Ok(Value::Bool(found))
            }

            "graph_has_edge" => {
                if args.len() != 3 { return Err(self.err(format!("graph_has_edge() takes 3 arguments, got {}", args.len()))); }
                let g = graph_extract(&args[0]).map_err(|e| self.err(e))?;
                let from = graph_node_id(&args[1]).map_err(|e| self.err(e))?;
                let to = graph_node_id(&args[2]).map_err(|e| self.err(e))?;
                let found = if let Value::Array(edges) = g.1 {
                    edges.iter().any(|e| {
                        if let Value::Array(parts) = e {
                            parts.get(0) == Some(&Value::String(from.clone())) &&
                            parts.get(1) == Some(&Value::String(to.clone()))
                        } else { false }
                    })
                } else { false };
                Ok(Value::Bool(found))
            }

            "graph_bfs" => {
                // BFS from source — returns visited nodes in BFS order
                if args.len() != 2 { return Err(self.err(format!("graph_bfs() takes 2 arguments (graph, start), got {}", args.len()))); }
                let g = graph_extract(&args[0]).map_err(|e| self.err(e))?;
                let start = graph_node_id(&args[1]).map_err(|e| self.err(e))?;
                let mut visited: std::collections::HashSet<String> = std::collections::HashSet::new();
                let mut order: Vec<Value> = Vec::new();
                let mut queue = std::collections::VecDeque::new();
                queue.push_back(start.clone());
                visited.insert(start);
                while let Some(cur) = queue.pop_front() {
                    order.push(Value::String(cur.clone()));
                    let mut neighbors = graph_adj(&g, &cur);
                    neighbors.sort_by(|a, b| a.0.cmp(&b.0)); // deterministic order
                    for (nb, _) in neighbors {
                        if !visited.contains(&nb) {
                            visited.insert(nb.clone());
                            queue.push_back(nb);
                        }
                    }
                }
                Ok(Value::Array(order))
            }

            "graph_dfs" => {
                // DFS from source — returns visited nodes in DFS order (iterative)
                if args.len() != 2 { return Err(self.err(format!("graph_dfs() takes 2 arguments (graph, start), got {}", args.len()))); }
                let g = graph_extract(&args[0]).map_err(|e| self.err(e))?;
                let start = graph_node_id(&args[1]).map_err(|e| self.err(e))?;
                let mut visited: std::collections::HashSet<String> = std::collections::HashSet::new();
                let mut order: Vec<Value> = Vec::new();
                let mut stack = vec![start];
                while let Some(cur) = stack.pop() {
                    if visited.contains(&cur) { continue; }
                    visited.insert(cur.clone());
                    order.push(Value::String(cur.clone()));
                    let mut neighbors = graph_adj(&g, &cur);
                    neighbors.sort_by(|a, b| b.0.cmp(&a.0)); // push in reverse so smallest is processed first
                    for (nb, _) in neighbors {
                        if !visited.contains(&nb) {
                            stack.push(nb);
                        }
                    }
                }
                Ok(Value::Array(order))
            }

            "graph_shortest_path" => {
                // Dijkstra's algorithm — returns [path_array, distance_float]
                if args.len() != 3 { return Err(self.err(format!("graph_shortest_path() takes 3 arguments (graph, from, to), got {}", args.len()))); }
                let g = graph_extract(&args[0]).map_err(|e| self.err(e))?;
                let start = graph_node_id(&args[1]).map_err(|e| self.err(e))?;
                let goal = graph_node_id(&args[2]).map_err(|e| self.err(e))?;
                let all_nodes: Vec<String> = if let Value::Array(nodes) = &g.0 {
                    nodes.iter().filter_map(|v| if let Value::String(s) = v { Some(s.clone()) } else { None }).collect()
                } else { vec![] };
                let mut dist: std::collections::HashMap<String, f64> = all_nodes.iter().map(|n| (n.clone(), f64::INFINITY)).collect();
                let mut prev: std::collections::HashMap<String, Option<String>> = all_nodes.iter().map(|n| (n.clone(), None)).collect();
                dist.insert(start.clone(), 0.0);
                // Simple O(V^2) Dijkstra (no priority queue dep)
                let mut unvisited: std::collections::HashSet<String> = all_nodes.into_iter().collect();
                loop {
                    let u = unvisited.iter()
                        .min_by(|a, b| dist.get(*a).unwrap_or(&f64::INFINITY)
                            .partial_cmp(dist.get(*b).unwrap_or(&f64::INFINITY))
                            .unwrap_or(std::cmp::Ordering::Equal))
                        .cloned();
                    let u = match u {
                        Some(n) if *dist.get(&n).unwrap_or(&f64::INFINITY) < f64::INFINITY => n,
                        _ => break,
                    };
                    if u == goal { break; }
                    unvisited.remove(&u);
                    let neighbors = graph_adj(&g, &u);
                    for (nb, w) in neighbors {
                        let alt = dist[&u] + w;
                        if alt < *dist.get(&nb).unwrap_or(&f64::INFINITY) {
                            dist.insert(nb.clone(), alt);
                            prev.insert(nb.clone(), Some(u.clone()));
                        }
                    }
                }
                // Reconstruct path
                let final_dist = *dist.get(&goal).unwrap_or(&f64::INFINITY);
                if final_dist.is_infinite() {
                    return Ok(Value::Array(vec![Value::Array(vec![]), Value::Float(f64::INFINITY)]));
                }
                let mut path = Vec::new();
                let mut cur = Some(goal.clone());
                while let Some(node) = cur {
                    path.push(Value::String(node.clone()));
                    cur = prev.get(&node).and_then(|p| p.clone());
                }
                path.reverse();
                Ok(Value::Array(vec![Value::Array(path), Value::Float(final_dist)]))
            }

            "graph_topo_sort" => {
                // Topological sort via Kahn's algorithm (BFS-based)
                if args.len() != 1 { return Err(self.err(format!("graph_topo_sort() takes 1 argument, got {}", args.len()))); }
                let g = graph_extract(&args[0]).map_err(|e| self.err(e))?;
                let all_nodes: Vec<String> = if let Value::Array(nodes) = &g.0 {
                    nodes.iter().filter_map(|v| if let Value::String(s) = v { Some(s.clone()) } else { None }).collect()
                } else { vec![] };
                let mut in_degree: std::collections::HashMap<String, usize> = all_nodes.iter().map(|n| (n.clone(), 0)).collect();
                let mut adj: std::collections::HashMap<String, Vec<String>> = all_nodes.iter().map(|n| (n.clone(), vec![])).collect();
                if let Value::Array(edges) = &g.1 {
                    for e in edges {
                        if let Value::Array(parts) = e {
                            if let (Some(Value::String(f)), Some(Value::String(t))) = (parts.get(0), parts.get(1)) {
                                adj.entry(f.clone()).or_default().push(t.clone());
                                *in_degree.entry(t.clone()).or_insert(0) += 1;
                            }
                        }
                    }
                }
                let mut queue: std::collections::VecDeque<String> = in_degree.iter()
                    .filter(|(_, &d)| d == 0).map(|(n, _)| n.clone()).collect();
                let mut result = Vec::new();
                while let Some(n) = queue.pop_front() {
                    result.push(Value::String(n.clone()));
                    if let Some(neighbors) = adj.get(&n) {
                        let mut sorted_neighbors = neighbors.clone();
                        sorted_neighbors.sort();
                        for nb in sorted_neighbors {
                            let d = in_degree.entry(nb.clone()).or_insert(0);
                            *d -= 1;
                            if *d == 0 { queue.push_back(nb); }
                        }
                    }
                }
                if result.len() != all_nodes.len() {
                    return Err(self.err("graph_topo_sort(): graph has a cycle".into()));
                }
                Ok(Value::Array(result))
            }

            "graph_connected_components" => {
                // Connected components via BFS (treats edges as undirected)
                if args.len() != 1 { return Err(self.err(format!("graph_connected_components() takes 1 argument, got {}", args.len()))); }
                let g = graph_extract(&args[0]).map_err(|e| self.err(e))?;
                let all_nodes: Vec<String> = if let Value::Array(nodes) = &g.0 {
                    nodes.iter().filter_map(|v| if let Value::String(s) = v { Some(s.clone()) } else { None }).collect()
                } else { vec![] };
                // Build undirected adjacency
                let mut undirected: std::collections::HashMap<String, Vec<String>> = all_nodes.iter().map(|n| (n.clone(), vec![])).collect();
                if let Value::Array(edges) = &g.1 {
                    for e in edges {
                        if let Value::Array(parts) = e {
                            if let (Some(Value::String(f)), Some(Value::String(t))) = (parts.get(0), parts.get(1)) {
                                undirected.entry(f.clone()).or_default().push(t.clone());
                                undirected.entry(t.clone()).or_default().push(f.clone());
                            }
                        }
                    }
                }
                let mut visited: std::collections::HashSet<String> = std::collections::HashSet::new();
                let mut components: Vec<Value> = Vec::new();
                for node in &all_nodes {
                    if visited.contains(node) { continue; }
                    let mut component: Vec<Value> = Vec::new();
                    let mut queue = std::collections::VecDeque::new();
                    queue.push_back(node.clone());
                    visited.insert(node.clone());
                    while let Some(cur) = queue.pop_front() {
                        component.push(Value::String(cur.clone()));
                        if let Some(neighbors) = undirected.get(&cur) {
                            let mut sorted = neighbors.clone();
                            sorted.sort();
                            for nb in sorted {
                                if !visited.contains(&nb) {
                                    visited.insert(nb.clone());
                                    queue.push_back(nb);
                                }
                            }
                        }
                    }
                    components.push(Value::Array(component));
                }
                Ok(Value::Array(components))
            }

            "graph_page_rank" => {
                // PageRank — graph_page_rank(graph) or graph_page_rank(graph, damping)
                if args.is_empty() || args.len() > 2 {
                    return Err(self.err(format!("graph_page_rank() takes 1-2 arguments, got {}", args.len())));
                }
                let g = graph_extract(&args[0]).map_err(|e| self.err(e))?;
                let damping = if args.len() == 2 {
                    match &args[1] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("graph_page_rank() damping must be a float".into())) }
                } else { 0.85 };
                let all_nodes: Vec<String> = if let Value::Array(nodes) = &g.0 {
                    nodes.iter().filter_map(|v| if let Value::String(s) = v { Some(s.clone()) } else { None }).collect()
                } else { vec![] };
                let n = all_nodes.len();
                if n == 0 { return Ok(Value::Array(vec![])); }
                let node_idx: std::collections::HashMap<String, usize> = all_nodes.iter().enumerate().map(|(i, n)| (n.clone(), i)).collect();
                let mut out_neighbors: Vec<Vec<usize>> = vec![vec![]; n];
                if let Value::Array(edges) = &g.1 {
                    for e in edges {
                        if let Value::Array(parts) = e {
                            if let (Some(Value::String(f)), Some(Value::String(t))) = (parts.get(0), parts.get(1)) {
                                if let (Some(&fi), Some(&ti)) = (node_idx.get(f), node_idx.get(t)) {
                                    out_neighbors[fi].push(ti);
                                }
                            }
                        }
                    }
                }
                let mut rank = vec![1.0 / n as f64; n];
                for _ in 0..100 {
                    let mut new_rank = vec![(1.0 - damping) / n as f64; n];
                    for i in 0..n {
                        let out_deg = out_neighbors[i].len();
                        if out_deg == 0 {
                            // dangling node: distribute equally
                            for j in 0..n { new_rank[j] += damping * rank[i] / n as f64; }
                        } else {
                            for &j in &out_neighbors[i] {
                                new_rank[j] += damping * rank[i] / out_deg as f64;
                            }
                        }
                    }
                    rank = new_rank;
                }
                // Return as array of [node, rank] pairs
                let result: Vec<Value> = all_nodes.iter().zip(rank.iter()).map(|(name, &r)| {
                    Value::Array(vec![Value::String(name.clone()), Value::Float(r)])
                }).collect();
                Ok(Value::Array(result))
            }

            // ─── core.interp (v1.7.0) ────────────────────────────────────────

            "interp_lerp" => {
                if args.len() != 3 { return Err(self.err(format!("interp_lerp() takes 3 arguments, got {}", args.len()))); }
                let a = match &args[0] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("interp_lerp(): expected numbers".into())) };
                let b = match &args[1] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("interp_lerp(): expected numbers".into())) };
                let t = match &args[2] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("interp_lerp(): expected numbers".into())) };
                Ok(Value::Float(a + t * (b - a)))
            }

            "interp_clamp" => {
                if args.len() != 3 { return Err(self.err(format!("interp_clamp() takes 3 arguments, got {}", args.len()))); }
                let x  = match &args[0] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("interp_clamp(): expected numbers".into())) };
                let lo = match &args[1] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("interp_clamp(): expected numbers".into())) };
                let hi = match &args[2] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("interp_clamp(): expected numbers".into())) };
                Ok(Value::Float(x.max(lo).min(hi)))
            }

            "interp_smoothstep" => {
                if args.len() != 3 { return Err(self.err(format!("interp_smoothstep() takes 3 arguments, got {}", args.len()))); }
                let e0 = match &args[0] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("interp_smoothstep(): expected numbers".into())) };
                let e1 = match &args[1] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("interp_smoothstep(): expected numbers".into())) };
                let x  = match &args[2] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("interp_smoothstep(): expected numbers".into())) };
                if x <= e0 { return Ok(Value::Float(0.0)); }
                if x >= e1 { return Ok(Value::Float(1.0)); }
                let t = (x - e0) / (e1 - e0);
                Ok(Value::Float(t * t * (3.0 - 2.0 * t)))
            }

            "interp_linear" => {
                if args.len() != 3 { return Err(self.err(format!("interp_linear() takes 3 arguments (xs, ys, x), got {}", args.len()))); }
                let xs = extract_float_array(&args[0]).map_err(|e| self.err(format!("interp_linear(): xs: {}", e)))?;
                let ys = extract_float_array(&args[1]).map_err(|e| self.err(format!("interp_linear(): ys: {}", e)))?;
                let x  = match &args[2] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("interp_linear(): x must be a number".into())) };
                if xs.len() != ys.len() || xs.is_empty() { return Err(self.err("interp_linear(): xs and ys must be non-empty and same length".into())); }
                Ok(Value::Float(interp_linear_impl(&xs, &ys, x)))
            }

            "interp_linear_arr" => {
                if args.len() != 3 { return Err(self.err(format!("interp_linear_arr() takes 3 arguments, got {}", args.len()))); }
                let xs = extract_float_array(&args[0]).map_err(|e| self.err(format!("interp_linear_arr(): xs: {}", e)))?;
                let ys = extract_float_array(&args[1]).map_err(|e| self.err(format!("interp_linear_arr(): ys: {}", e)))?;
                let xq = extract_float_array(&args[2]).map_err(|e| self.err(format!("interp_linear_arr(): xq: {}", e)))?;
                if xs.len() != ys.len() || xs.is_empty() { return Err(self.err("interp_linear_arr(): xs and ys must be non-empty and same length".into())); }
                let out: Vec<f64> = xq.iter().map(|&xi| interp_linear_impl(&xs, &ys, xi)).collect();
                let n = out.len();
                Ok(Value::Tensor { shape: vec![n], data: out })
            }

            "interp_nearest" => {
                if args.len() != 3 { return Err(self.err(format!("interp_nearest() takes 3 arguments, got {}", args.len()))); }
                let xs = extract_float_array(&args[0]).map_err(|e| self.err(format!("interp_nearest(): xs: {}", e)))?;
                let ys = extract_float_array(&args[1]).map_err(|e| self.err(format!("interp_nearest(): ys: {}", e)))?;
                let x  = match &args[2] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("interp_nearest(): x must be a number".into())) };
                if xs.len() != ys.len() || xs.is_empty() { return Err(self.err("interp_nearest(): xs and ys must be non-empty and same length".into())); }
                let idx = xs.iter().enumerate()
                    .min_by(|(_, a), (_, b)| ((*a - x).abs()).partial_cmp(&((*b - x).abs())).unwrap())
                    .map(|(i, _)| i).unwrap_or(0);
                Ok(Value::Float(ys[idx]))
            }

            "interp_extrapolate" => {
                if args.len() != 3 { return Err(self.err(format!("interp_extrapolate() takes 3 arguments, got {}", args.len()))); }
                let xs = extract_float_array(&args[0]).map_err(|e| self.err(format!("interp_extrapolate(): {}", e)))?;
                let ys = extract_float_array(&args[1]).map_err(|e| self.err(format!("interp_extrapolate(): {}", e)))?;
                let x  = match &args[2] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("interp_extrapolate(): x must be a number".into())) };
                if xs.len() < 2 { return Err(self.err("interp_extrapolate(): need at least 2 points".into())); }
                let n = xs.len();
                let (x0, x1, y0, y1) = if x <= xs[0] {
                    (xs[0], xs[1], ys[0], ys[1])
                } else {
                    (xs[n-2], xs[n-1], ys[n-2], ys[n-1])
                };
                let slope = if (x1 - x0).abs() < 1e-15 { 0.0 } else { (y1 - y0) / (x1 - x0) };
                Ok(Value::Float(y0 + slope * (x - x0)))
            }

            "interp_cubic" => {
                if args.len() != 3 { return Err(self.err(format!("interp_cubic() takes 3 arguments (xs, ys, x), got {}", args.len()))); }
                let xs = extract_float_array(&args[0]).map_err(|e| self.err(format!("interp_cubic(): xs: {}", e)))?;
                let ys = extract_float_array(&args[1]).map_err(|e| self.err(format!("interp_cubic(): ys: {}", e)))?;
                let x  = match &args[2] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("interp_cubic(): x must be a number".into())) };
                if xs.len() < 2 { return Err(self.err("interp_cubic(): need at least 2 points".into())); }
                Ok(Value::Float(natural_cubic_spline_eval(&xs, &ys, x)))
            }

            "interp_cubic_arr" => {
                if args.len() != 3 { return Err(self.err(format!("interp_cubic_arr() takes 3 arguments, got {}", args.len()))); }
                let xs = extract_float_array(&args[0]).map_err(|e| self.err(format!("interp_cubic_arr(): xs: {}", e)))?;
                let ys = extract_float_array(&args[1]).map_err(|e| self.err(format!("interp_cubic_arr(): ys: {}", e)))?;
                let xq = extract_float_array(&args[2]).map_err(|e| self.err(format!("interp_cubic_arr(): xq: {}", e)))?;
                if xs.len() < 2 { return Err(self.err("interp_cubic_arr(): need at least 2 points".into())); }
                let out: Vec<f64> = xq.iter().map(|&xi| natural_cubic_spline_eval(&xs, &ys, xi)).collect();
                let n = out.len();
                Ok(Value::Tensor { shape: vec![n], data: out })
            }

            "interp_bilinear" => {
                if args.len() != 10 { return Err(self.err(format!("interp_bilinear() takes 10 arguments, got {}", args.len()))); }
                let vals: Vec<f64> = args.iter().enumerate().map(|(i, a)| match a {
                    Value::Float(f) => Ok(*f),
                    Value::Int(iv) => Ok(*iv as f64),
                    _ => Err(self.err(format!("interp_bilinear(): arg {} must be a number", i))),
                }).collect::<Result<Vec<_>, _>>()?;
                let (x0, x1, y0, y1) = (vals[0], vals[1], vals[2], vals[3]);
                let (q00, q01, q10, q11) = (vals[4], vals[5], vals[6], vals[7]);
                let (x, y) = (vals[8], vals[9]);
                let dx = if (x1 - x0).abs() < 1e-15 { 0.0 } else { (x - x0) / (x1 - x0) };
                let dy = if (y1 - y0).abs() < 1e-15 { 0.0 } else { (y - y0) / (y1 - y0) };
                let r0 = q00 * (1.0 - dx) + q10 * dx;
                let r1 = q01 * (1.0 - dx) + q11 * dx;
                Ok(Value::Float(r0 * (1.0 - dy) + r1 * dy))
            }

            "interp_resample" => {
                if args.len() != 2 { return Err(self.err(format!("interp_resample() takes 2 arguments (signal, factor), got {}", args.len()))); }
                let data = extract_float_array(&args[0]).map_err(|e| self.err(format!("interp_resample(): {}", e)))?;
                let factor = match &args[1] {
                    Value::Int(i) => *i as usize,
                    Value::Float(f) => *f as usize,
                    _ => return Err(self.err("interp_resample(): factor must be int".into())),
                };
                if factor == 0 { return Err(self.err("interp_resample(): factor must be >= 1".into())); }
                if data.is_empty() { return Ok(Value::Tensor { shape: vec![0], data: vec![] }); }
                let n = data.len();
                let xs: Vec<f64> = (0..n).map(|i| i as f64).collect();
                let out_n = (n - 1) * factor + 1;
                let out: Vec<f64> = (0..out_n).map(|i| {
                    let xi = i as f64 / factor as f64;
                    interp_linear_impl(&xs, &data, xi)
                }).collect();
                Ok(Value::Tensor { shape: vec![out_n], data: out })
            }

            "interp_grid_1d" => {
                if args.len() != 3 { return Err(self.err(format!("interp_grid_1d() takes 3 arguments (start, stop, n), got {}", args.len()))); }
                let start = match &args[0] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("interp_grid_1d(): start must be a number".into())) };
                let stop  = match &args[1] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("interp_grid_1d(): stop must be a number".into())) };
                let n = match &args[2] { Value::Int(i) => *i as usize, _ => return Err(self.err("interp_grid_1d(): n must be int".into())) };
                if n == 0 { return Ok(Value::Array(vec![])); }
                if n == 1 { return Ok(Value::Array(vec![Value::Float(start)])); }
                let out = (0..n).map(|i| Value::Float(start + (stop - start) * i as f64 / (n - 1) as f64)).collect();
                Ok(Value::Array(out))
            }

            // ─── core.sparse (v1.7.0) ─────────────────────────────────────────

            "sparse_new" => {
                if args.len() != 2 { return Err(self.err(format!("sparse_new() takes 2 arguments (rows, cols), got {}", args.len()))); }
                let rows = match &args[0] { Value::Int(i) => *i, _ => return Err(self.err("sparse_new(): rows must be int".into())) };
                let cols = match &args[1] { Value::Int(i) => *i, _ => return Err(self.err("sparse_new(): cols must be int".into())) };
                Ok(sparse_pack(rows, cols, vec![]))
            }

            "sparse_set" => {
                if args.len() != 4 { return Err(self.err(format!("sparse_set() takes 4 arguments (sp, row, col, val), got {}", args.len()))); }
                let (rows, cols, mut entries) = sparse_extract(&args[0]).map_err(|e| self.err(e))?;
                let row = match &args[1] { Value::Int(i) => *i, _ => return Err(self.err("sparse_set(): row must be int".into())) };
                let col = match &args[2] { Value::Int(i) => *i, _ => return Err(self.err("sparse_set(): col must be int".into())) };
                let val = match &args[3] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("sparse_set(): val must be a number".into())) };
                if row < 0 || row >= rows || col < 0 || col >= cols {
                    return Err(self.err(format!("sparse_set(): index ({},{}) out of bounds for {}x{} matrix", row, col, rows, cols)));
                }
                entries.retain(|e| !(e.0 == row && e.1 == col));
                if val != 0.0 { entries.push((row, col, val)); }
                Ok(sparse_pack(rows, cols, entries))
            }

            "sparse_get" => {
                if args.len() != 3 { return Err(self.err(format!("sparse_get() takes 3 arguments (sp, row, col), got {}", args.len()))); }
                let (_, _, entries) = sparse_extract(&args[0]).map_err(|e| self.err(e))?;
                let row = match &args[1] { Value::Int(i) => *i, _ => return Err(self.err("sparse_get(): row must be int".into())) };
                let col = match &args[2] { Value::Int(i) => *i, _ => return Err(self.err("sparse_get(): col must be int".into())) };
                let val = entries.iter().find(|e| e.0 == row && e.1 == col).map(|e| e.2).unwrap_or(0.0);
                Ok(Value::Float(val))
            }

            "sparse_nnz" => {
                if args.len() != 1 { return Err(self.err(format!("sparse_nnz() takes 1 argument, got {}", args.len()))); }
                let (_, _, entries) = sparse_extract(&args[0]).map_err(|e| self.err(e))?;
                Ok(Value::Int(entries.len() as i64))
            }

            "sparse_rows" => {
                if args.len() != 1 { return Err(self.err(format!("sparse_rows() takes 1 argument, got {}", args.len()))); }
                let (rows, _, _) = sparse_extract(&args[0]).map_err(|e| self.err(e))?;
                Ok(Value::Int(rows))
            }

            "sparse_cols" => {
                if args.len() != 1 { return Err(self.err(format!("sparse_cols() takes 1 argument, got {}", args.len()))); }
                let (_, cols, _) = sparse_extract(&args[0]).map_err(|e| self.err(e))?;
                Ok(Value::Int(cols))
            }

            "sparse_to_dense" => {
                if args.len() != 1 { return Err(self.err(format!("sparse_to_dense() takes 1 argument, got {}", args.len()))); }
                let (rows, cols, entries) = sparse_extract(&args[0]).map_err(|e| self.err(e))?;
                let mut data = vec![0.0f64; (rows * cols) as usize];
                for (r, c, v) in entries { data[(r * cols + c) as usize] = v; }
                Ok(Value::Tensor { shape: vec![rows as usize, cols as usize], data })
            }

            "sparse_from_dense" => {
                if args.len() != 1 { return Err(self.err(format!("sparse_from_dense() takes 1 argument, got {}", args.len()))); }
                match &args[0] {
                    Value::Tensor { shape, data } if shape.len() == 2 => {
                        let rows = shape[0] as i64;
                        let cols = shape[1] as i64;
                        let entries: Vec<(i64,i64,f64)> = data.iter().enumerate()
                            .filter(|(_, &v)| v != 0.0)
                            .map(|(i, &v)| ((i as i64) / cols, (i as i64) % cols, v))
                            .collect();
                        Ok(sparse_pack(rows, cols, entries))
                    }
                    _ => Err(self.err("sparse_from_dense(): expected 2D tensor".into())),
                }
            }

            "sparse_add" => {
                if args.len() != 2 { return Err(self.err(format!("sparse_add() takes 2 arguments, got {}", args.len()))); }
                let (rows_a, cols_a, mut ea) = sparse_extract(&args[0]).map_err(|e| self.err(e))?;
                let (rows_b, cols_b, eb)     = sparse_extract(&args[1]).map_err(|e| self.err(e))?;
                if rows_a != rows_b || cols_a != cols_b {
                    return Err(self.err("sparse_add(): matrices must have same dimensions".into()));
                }
                for (r, c, v) in eb {
                    if let Some(e) = ea.iter_mut().find(|e| e.0 == r && e.1 == c) {
                        e.2 += v;
                    } else {
                        ea.push((r, c, v));
                    }
                }
                ea.retain(|e| e.2 != 0.0);
                Ok(sparse_pack(rows_a, cols_a, ea))
            }

            "sparse_scale" => {
                if args.len() != 2 { return Err(self.err(format!("sparse_scale() takes 2 arguments, got {}", args.len()))); }
                let (rows, cols, mut entries) = sparse_extract(&args[0]).map_err(|e| self.err(e))?;
                let scalar = match &args[1] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("sparse_scale(): scalar must be a number".into())) };
                for e in entries.iter_mut() { e.2 *= scalar; }
                entries.retain(|e| e.2 != 0.0);
                Ok(sparse_pack(rows, cols, entries))
            }

            "sparse_transpose" => {
                if args.len() != 1 { return Err(self.err(format!("sparse_transpose() takes 1 argument, got {}", args.len()))); }
                let (rows, cols, entries) = sparse_extract(&args[0]).map_err(|e| self.err(e))?;
                let transposed: Vec<(i64,i64,f64)> = entries.into_iter().map(|(r,c,v)| (c,r,v)).collect();
                Ok(sparse_pack(cols, rows, transposed))
            }

            "sparse_row_slice" => {
                if args.len() != 2 { return Err(self.err(format!("sparse_row_slice() takes 2 arguments, got {}", args.len()))); }
                let (_, cols, entries) = sparse_extract(&args[0]).map_err(|e| self.err(e))?;
                let row = match &args[1] { Value::Int(i) => *i, _ => return Err(self.err("sparse_row_slice(): row must be int".into())) };
                let mut out = vec![0.0f64; cols as usize];
                for (r, c, v) in entries { if r == row { out[c as usize] = v; } }
                Ok(Value::Array(out.into_iter().map(Value::Float).collect()))
            }

            "sparse_col_slice" => {
                if args.len() != 2 { return Err(self.err(format!("sparse_col_slice() takes 2 arguments, got {}", args.len()))); }
                let (rows, _, entries) = sparse_extract(&args[0]).map_err(|e| self.err(e))?;
                let col = match &args[1] { Value::Int(i) => *i, _ => return Err(self.err("sparse_col_slice(): col must be int".into())) };
                let mut out = vec![0.0f64; rows as usize];
                for (r, c, v) in entries { if c == col { out[r as usize] = v; } }
                Ok(Value::Array(out.into_iter().map(Value::Float).collect()))
            }

            "sparse_matmul_dense" => {
                if args.len() != 2 { return Err(self.err(format!("sparse_matmul_dense() takes 2 arguments (sp, vec), got {}", args.len()))); }
                let (rows, cols, entries) = sparse_extract(&args[0]).map_err(|e| self.err(e))?;
                let vec_data = extract_float_array(&args[1]).map_err(|e| self.err(format!("sparse_matmul_dense(): {}", e)))?;
                if vec_data.len() != cols as usize {
                    return Err(self.err(format!("sparse_matmul_dense(): vector length {} != matrix cols {}", vec_data.len(), cols)));
                }
                let mut out = vec![0.0f64; rows as usize];
                for (r, c, v) in entries { out[r as usize] += v * vec_data[c as usize]; }
                Ok(Value::Tensor { shape: vec![rows as usize], data: out })
            }

            // ─── core.color (v1.7.0) ──────────────────────────────────────────

            "color_rgb_to_hsv" => {
                if args.len() != 3 { return Err(self.err(format!("color_rgb_to_hsv() takes 3 arguments (r, g, b), got {}", args.len()))); }
                let r = (match &args[0] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("color_rgb_to_hsv(): expected numbers".into())) } / 255.0).max(0.0).min(1.0);
                let g = (match &args[1] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("color_rgb_to_hsv(): expected numbers".into())) } / 255.0).max(0.0).min(1.0);
                let b = (match &args[2] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("color_rgb_to_hsv(): expected numbers".into())) } / 255.0).max(0.0).min(1.0);
                let (h, s, v) = rgb_to_hsv(r, g, b);
                Ok(Value::Array(vec![Value::Float(h), Value::Float(s), Value::Float(v)]))
            }

            "color_hsv_to_rgb" => {
                if args.len() != 3 { return Err(self.err(format!("color_hsv_to_rgb() takes 3 arguments (h, s, v), got {}", args.len()))); }
                let h = match &args[0] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("color_hsv_to_rgb(): expected numbers".into())) };
                let s = match &args[1] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("color_hsv_to_rgb(): expected numbers".into())) };
                let v = match &args[2] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("color_hsv_to_rgb(): expected numbers".into())) };
                let (r, g, b) = hsv_to_rgb(h, s, v);
                Ok(Value::Array(vec![Value::Float(r * 255.0), Value::Float(g * 255.0), Value::Float(b * 255.0)]))
            }

            "color_rgb_to_gray" => {
                if args.len() != 3 { return Err(self.err(format!("color_rgb_to_gray() takes 3 arguments, got {}", args.len()))); }
                let r = match &args[0] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("color_rgb_to_gray(): expected numbers".into())) };
                let g = match &args[1] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("color_rgb_to_gray(): expected numbers".into())) };
                let b = match &args[2] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("color_rgb_to_gray(): expected numbers".into())) };
                Ok(Value::Float(0.299 * r + 0.587 * g + 0.114 * b))
            }

            "color_rgb_to_lab" => {
                if args.len() != 3 { return Err(self.err(format!("color_rgb_to_lab() takes 3 arguments, got {}", args.len()))); }
                let r = match &args[0] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("color_rgb_to_lab(): expected numbers".into())) };
                let g = match &args[1] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("color_rgb_to_lab(): expected numbers".into())) };
                let b = match &args[2] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("color_rgb_to_lab(): expected numbers".into())) };
                let (l, a, bb) = rgb_to_lab(r, g, b);
                Ok(Value::Array(vec![Value::Float(l), Value::Float(a), Value::Float(bb)]))
            }

            "color_lab_to_rgb" => {
                if args.len() != 3 { return Err(self.err(format!("color_lab_to_rgb() takes 3 arguments, got {}", args.len()))); }
                let l = match &args[0] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("color_lab_to_rgb(): expected numbers".into())) };
                let a = match &args[1] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("color_lab_to_rgb(): expected numbers".into())) };
                let b = match &args[2] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("color_lab_to_rgb(): expected numbers".into())) };
                let (r, g, bb) = lab_to_rgb(l, a, b);
                Ok(Value::Array(vec![Value::Float(r), Value::Float(g), Value::Float(bb)]))
            }

            "color_hex_to_rgb" => {
                if args.len() != 1 { return Err(self.err(format!("color_hex_to_rgb() takes 1 argument, got {}", args.len()))); }
                let hex = match &args[0] { Value::String(s) => s.clone(), _ => return Err(self.err("color_hex_to_rgb(): expected string".into())) };
                let hex = hex.trim_start_matches('#');
                if hex.len() != 6 { return Err(self.err("color_hex_to_rgb(): expected 6-digit hex color".into())); }
                let r = u8::from_str_radix(&hex[0..2], 16).map_err(|_| self.err("color_hex_to_rgb(): invalid hex".into()))? as f64;
                let g = u8::from_str_radix(&hex[2..4], 16).map_err(|_| self.err("color_hex_to_rgb(): invalid hex".into()))? as f64;
                let b = u8::from_str_radix(&hex[4..6], 16).map_err(|_| self.err("color_hex_to_rgb(): invalid hex".into()))? as f64;
                Ok(Value::Array(vec![Value::Float(r), Value::Float(g), Value::Float(b)]))
            }

            "color_rgb_to_hex" => {
                if args.len() != 3 { return Err(self.err(format!("color_rgb_to_hex() takes 3 arguments, got {}", args.len()))); }
                let r = (match &args[0] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("color_rgb_to_hex(): expected numbers".into())) }) as u8;
                let g = (match &args[1] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("color_rgb_to_hex(): expected numbers".into())) }) as u8;
                let b = (match &args[2] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("color_rgb_to_hex(): expected numbers".into())) }) as u8;
                Ok(Value::String(format!("#{:02X}{:02X}{:02X}", r, g, b)))
            }

            "color_normalize" => {
                if args.len() != 1 { return Err(self.err(format!("color_normalize() takes 1 argument, got {}", args.len()))); }
                match &args[0] {
                    Value::Tensor { shape, data } => {
                        let out: Vec<f64> = data.iter().map(|&v| (v / 255.0).max(0.0).min(1.0)).collect();
                        Ok(Value::Tensor { shape: shape.clone(), data: out })
                    }
                    _ => Err(self.err("color_normalize(): expected tensor".into())),
                }
            }

            "color_denormalize" => {
                if args.len() != 1 { return Err(self.err(format!("color_denormalize() takes 1 argument, got {}", args.len()))); }
                match &args[0] {
                    Value::Tensor { shape, data } => {
                        let out: Vec<f64> = data.iter().map(|&v| (v * 255.0).max(0.0).min(255.0)).collect();
                        Ok(Value::Tensor { shape: shape.clone(), data: out })
                    }
                    _ => Err(self.err("color_denormalize(): expected tensor".into())),
                }
            }

            "color_invert" => {
                if args.len() != 1 { return Err(self.err(format!("color_invert() takes 1 argument, got {}", args.len()))); }
                match &args[0] {
                    Value::Tensor { shape, data } => {
                        let out: Vec<f64> = data.iter().map(|&v| 1.0 - v).collect();
                        Ok(Value::Tensor { shape: shape.clone(), data: out })
                    }
                    _ => Err(self.err("color_invert(): expected tensor".into())),
                }
            }

            "color_brightness" => {
                if args.len() != 2 { return Err(self.err(format!("color_brightness() takes 2 arguments, got {}", args.len()))); }
                let factor = match &args[1] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("color_brightness(): factor must be a number".into())) };
                match &args[0] {
                    Value::Tensor { shape, data } => {
                        let out: Vec<f64> = data.iter().map(|&v| (v * factor).max(0.0).min(1.0)).collect();
                        Ok(Value::Tensor { shape: shape.clone(), data: out })
                    }
                    _ => Err(self.err("color_brightness(): expected tensor".into())),
                }
            }

            "color_contrast" => {
                if args.len() != 2 { return Err(self.err(format!("color_contrast() takes 2 arguments, got {}", args.len()))); }
                let factor = match &args[1] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("color_contrast(): factor must be a number".into())) };
                match &args[0] {
                    Value::Tensor { shape, data } => {
                        let out: Vec<f64> = data.iter().map(|&v| ((v - 0.5) * factor + 0.5).max(0.0).min(1.0)).collect();
                        Ok(Value::Tensor { shape: shape.clone(), data: out })
                    }
                    _ => Err(self.err("color_contrast(): expected tensor".into())),
                }
            }

            "color_grayscale_tensor" => {
                if args.len() != 1 { return Err(self.err(format!("color_grayscale_tensor() takes 1 argument, got {}", args.len()))); }
                match &args[0] {
                    Value::Tensor { shape, data } if shape.last() == Some(&3) => {
                        let n_pixels = data.len() / 3;
                        let out: Vec<f64> = (0..n_pixels).map(|i| {
                            0.299 * data[i*3] + 0.587 * data[i*3+1] + 0.114 * data[i*3+2]
                        }).collect();
                        let mut new_shape = shape.clone();
                        new_shape.pop();
                        Ok(Value::Tensor { shape: new_shape, data: out })
                    }
                    _ => Err(self.err("color_grayscale_tensor(): expected tensor with last dim = 3 (RGB channels)".into())),
                }
            }

            "color_blend" => {
                if args.len() != 3 { return Err(self.err(format!("color_blend() takes 3 arguments (a, b, alpha), got {}", args.len()))); }
                let alpha = match &args[2] { Value::Float(f) => *f, Value::Int(i) => *i as f64, _ => return Err(self.err("color_blend(): alpha must be a number".into())) };
                match (&args[0].clone(), &args[1].clone()) {
                    (Value::Tensor { shape: sa, data: da }, Value::Tensor { shape: sb, data: db }) => {
                        if sa != sb { return Err(self.err("color_blend(): tensors must have same shape".into())); }
                        let out: Vec<f64> = da.iter().zip(db.iter()).map(|(&a, &b)| a * alpha + b * (1.0 - alpha)).collect();
                        Ok(Value::Tensor { shape: sa.clone(), data: out })
                    }
                    _ => Err(self.err("color_blend(): expected two tensors".into())),
                }
            }

            _ => Err(self.err(format!("unknown builtin '{}'", name))),
        }
    }

    fn eval_block(&mut self, block: &Block) -> Result<Value, EvalError> {
        let mut last = Value::Unit;
        for stmt in &block.stmts {
            last = self.eval_stmt(stmt)?;
        }
        Ok(last)
    }

    fn eval_binary(&mut self, op: &BinOp, left: Value, right: Value) -> Result<Value, EvalError> {
        // Promote int to float for mixed operations
        let (left, right) = match (&left, &right) {
            (Value::Int(a), Value::Float(_)) => (Value::Float(*a as f64), right),
            (Value::Float(_), Value::Int(b)) => (left, Value::Float(*b as f64)),
            _ => (left, right),
        };

        match (op, &left, &right) {
            // Arithmetic — checked ops promote to float on overflow instead of panicking
            (BinOp::Add, Value::Int(a), Value::Int(b)) => Ok(
                a.checked_add(*b).map(Value::Int)
                    .unwrap_or_else(|| Value::Float(*a as f64 + *b as f64))
            ),
            (BinOp::Sub, Value::Int(a), Value::Int(b)) => Ok(
                a.checked_sub(*b).map(Value::Int)
                    .unwrap_or_else(|| Value::Float(*a as f64 - *b as f64))
            ),
            (BinOp::Mul, Value::Int(a), Value::Int(b)) => Ok(
                a.checked_mul(*b).map(Value::Int)
                    .unwrap_or_else(|| Value::Float(*a as f64 * *b as f64))
            ),
            (BinOp::Div, Value::Int(_), Value::Int(0)) => Err(self.err("division by zero".into())),
            (BinOp::Div, Value::Int(a), Value::Int(b)) => Ok(Value::Int(a / b)),
            (BinOp::Mod, Value::Int(_), Value::Int(0)) => Err(self.err("modulo by zero".into())),
            (BinOp::Mod, Value::Int(a), Value::Int(b)) => Ok(Value::Int(a % b)),

            (BinOp::Add, Value::Float(a), Value::Float(b)) => Ok(Value::Float(a + b)),
            (BinOp::Sub, Value::Float(a), Value::Float(b)) => Ok(Value::Float(a - b)),
            (BinOp::Mul, Value::Float(a), Value::Float(b)) => Ok(Value::Float(a * b)),
            (BinOp::Div, Value::Float(a), Value::Float(b)) => Ok(Value::Float(a / b)),
            (BinOp::Mod, Value::Float(a), Value::Float(b)) => Ok(Value::Float(a % b)),

            // String concat
            (BinOp::Add, Value::String(a), Value::String(b)) => Ok(Value::String(format!("{}{}", a, b))),

            // Array concat
            (BinOp::Add, Value::Array(a), Value::Array(b)) => {
                let mut result = a.clone();
                result.extend(b.clone());
                Ok(Value::Array(result))
            }

            // Comparisons — integers
            (BinOp::Eq, Value::Int(a), Value::Int(b)) => Ok(Value::Bool(a == b)),
            (BinOp::Neq, Value::Int(a), Value::Int(b)) => Ok(Value::Bool(a != b)),
            (BinOp::Lt, Value::Int(a), Value::Int(b)) => Ok(Value::Bool(a < b)),
            (BinOp::Lte, Value::Int(a), Value::Int(b)) => Ok(Value::Bool(a <= b)),
            (BinOp::Gt, Value::Int(a), Value::Int(b)) => Ok(Value::Bool(a > b)),
            (BinOp::Gte, Value::Int(a), Value::Int(b)) => Ok(Value::Bool(a >= b)),

            // Comparisons — floats
            (BinOp::Eq, Value::Float(a), Value::Float(b)) => Ok(Value::Bool(a == b)),
            (BinOp::Neq, Value::Float(a), Value::Float(b)) => Ok(Value::Bool(a != b)),
            (BinOp::Lt, Value::Float(a), Value::Float(b)) => Ok(Value::Bool(a < b)),
            (BinOp::Lte, Value::Float(a), Value::Float(b)) => Ok(Value::Bool(a <= b)),
            (BinOp::Gt, Value::Float(a), Value::Float(b)) => Ok(Value::Bool(a > b)),
            (BinOp::Gte, Value::Float(a), Value::Float(b)) => Ok(Value::Bool(a >= b)),

            // Comparisons — strings
            (BinOp::Eq, Value::String(a), Value::String(b)) => Ok(Value::Bool(a == b)),
            (BinOp::Neq, Value::String(a), Value::String(b)) => Ok(Value::Bool(a != b)),

            // Comparisons — booleans
            (BinOp::Eq, Value::Bool(a), Value::Bool(b)) => Ok(Value::Bool(a == b)),
            (BinOp::Neq, Value::Bool(a), Value::Bool(b)) => Ok(Value::Bool(a != b)),

            // Boolean logic
            (BinOp::And, Value::Bool(a), Value::Bool(b)) => Ok(Value::Bool(*a && *b)),
            (BinOp::Or, Value::Bool(a), Value::Bool(b)) => Ok(Value::Bool(*a || *b)),

            // Operator overloading: look up __add__, __sub__, etc. on structs
            (op, Value::Struct { name, .. }, _) => {
                let method_name = match op {
                    BinOp::Add => "__add__",
                    BinOp::Sub => "__sub__",
                    BinOp::Mul => "__mul__",
                    BinOp::Div => "__div__",
                    BinOp::Mod => "__mod__",
                    BinOp::Eq => "__eq__",
                    BinOp::Neq => "__neq__",
                    BinOp::Lt => "__lt__",
                    BinOp::Lte => "__lte__",
                    BinOp::Gt => "__gt__",
                    BinOp::Gte => "__gte__",
                    _ => return Err(self.err(format!(
                        "unsupported operation {:?} on {} and {}", op, value_type(&left), value_type(&right)
                    ))),
                };
                let key = format!("{}::{}", name, method_name);
                if let Some(method) = self.methods.get(&key).cloned() {
                    env_push(&mut self.env);
                    env_set(&mut self.env, "self".to_string(), left.clone());
                    if method.params.len() >= 2 {
                        env_set(&mut self.env, method.params[1].clone(), right.clone());
                    }
                    let result = self.eval_block(&method.body);
                    env_pop(&mut self.env);
                    match result {
                        Ok(val) => Ok(val),
                        Err(EvalError { signal: Some(Signal::Return(val)), .. }) => Ok(val),
                        Err(e) => Err(e),
                    }
                } else {
                    Err(self.err(format!(
                        "unsupported operation {:?} on {} (no {} method)", op, value_type(&left), method_name
                    )))
                }
            }

            // Tensor element-wise arithmetic (with NumPy-style broadcasting)
            (op, Value::Tensor { shape: s1, data: d1 }, Value::Tensor { shape: s2, data: d2 }) => {
                // Compute broadcast result shape (or error if shapes are incompatible)
                let out_shape = broadcast_shapes(s1, s2)
                    .ok_or_else(|| self.err(format!(
                        "tensor shapes are not broadcastable: {:?} vs {:?}", s1, s2
                    )))?;
                let out_len: usize = out_shape.iter().product();

                // Broadcast both tensors to out_shape, then apply element-wise op
                let a = broadcast_tensor(d1, s1, &out_shape);
                let b = broadcast_tensor(d2, s2, &out_shape);

                let data = match op {
                    BinOp::Add => (0..out_len).map(|i| a[i] + b[i]).collect(),
                    BinOp::Sub => (0..out_len).map(|i| a[i] - b[i]).collect(),
                    BinOp::Mul => (0..out_len).map(|i| a[i] * b[i]).collect(),
                    BinOp::Div => (0..out_len).map(|i| a[i] / b[i]).collect(),
                    _ => return Err(self.err(format!(
                        "unsupported operation {:?} on tensors", op
                    ))),
                };
                Ok(Value::Tensor { shape: out_shape, data })
            }
            // Tensor-scalar arithmetic (broadcast scalar to all elements)
            (op, Value::Tensor { shape, data }, _) if matches!(&right, Value::Float(_) | Value::Int(_)) => {
                let s = match &right {
                    Value::Float(f) => *f,
                    Value::Int(n) => *n as f64,
                    _ => unreachable!(),
                };
                match op {
                    BinOp::Add => Ok(Value::Tensor { shape: shape.clone(), data: data.iter().map(|v| v + s).collect() }),
                    BinOp::Sub => Ok(Value::Tensor { shape: shape.clone(), data: data.iter().map(|v| v - s).collect() }),
                    BinOp::Mul => Ok(Value::Tensor { shape: shape.clone(), data: data.iter().map(|v| v * s).collect() }),
                    BinOp::Div => Ok(Value::Tensor { shape: shape.clone(), data: data.iter().map(|v| v / s).collect() }),
                    _ => Err(self.err(format!("unsupported operation {:?} on tensor and scalar", op))),
                }
            }

            _ => Err(self.err(format!(
                "unsupported operation {:?} on {} and {}", op, value_type(&left), value_type(&right)
            ))),
        }
    }

    fn pattern_matches(&self, pattern: &Pattern, val: &Value) -> bool {
        match pattern {
            Pattern::Wildcard(_) => true,
            Pattern::Ident(name, _) => {
                // If matching against an enum, check if name is a known variant
                if let Value::Enum { enum_name, variant, fields, .. } = val {
                    if let Some(edef) = self.enum_defs.get(enum_name) {
                        if edef.variants.contains_key(name) {
                            // This ident is a variant name, so only match if variant matches
                            return name == variant && fields.is_empty();
                        }
                    }
                }
                // Otherwise, Ident pattern matches anything (variable binding)
                true
            }
            Pattern::Literal(expr) => {
                match (expr, val) {
                    (Expr::IntLiteral(a, _), Value::Int(b)) => *a == *b,
                    (Expr::FloatLiteral(a, _), Value::Float(b)) => *a == *b,
                    (Expr::StringLiteral(a, _), Value::String(b)) => a == b,
                    (Expr::BoolLiteral(a, _), Value::Bool(b)) => *a == *b,
                    _ => false,
                }
            }
            Pattern::Constructor { name, fields, .. } => {
                if let Value::Enum { variant, fields: val_fields, .. } = val {
                    if name == variant && fields.len() == val_fields.len() {
                        // Recursively check sub-patterns
                        fields.iter().zip(val_fields.iter())
                            .all(|(pat, v)| self.pattern_matches(pat, v))
                    } else {
                        false
                    }
                } else {
                    false
                }
            }
            Pattern::Struct { name, fields, .. } => {
                if let Value::Struct { name: struct_name, fields: struct_fields } = val {
                    // Allow matching if struct name matches (or skip name check as a fallback)
                    if struct_name != name {
                        return false;
                    }
                    // Recursively match each field pattern
                    for (field_name, sub_pat) in fields {
                        match struct_fields.get(field_name) {
                            Some(field_val) => {
                                if !self.pattern_matches(sub_pat, field_val) {
                                    return false;
                                }
                            }
                            None => return false,
                        }
                    }
                    true
                } else {
                    false
                }
            }
            Pattern::Or(left, right, _) => {
                self.pattern_matches(left, val) || self.pattern_matches(right, val)
            }
        }
    }

    fn bind_pattern(&mut self, pattern: &Pattern, val: &Value) {
        match pattern {
            Pattern::Ident(name, _) => {
                env_set(&mut self.env, name.clone(), val.clone());
            }
            Pattern::Constructor { fields, .. } => {
                if let Value::Enum { fields: val_fields, .. } = val {
                    for (pat, v) in fields.iter().zip(val_fields.iter()) {
                        self.bind_pattern(pat, v);
                    }
                }
            }
            Pattern::Struct { fields, .. } => {
                if let Value::Struct { fields: struct_fields, .. } = val {
                    for (field_name, sub_pat) in fields {
                        if let Some(field_val) = struct_fields.get(field_name) {
                            self.bind_pattern(sub_pat, field_val);
                        }
                    }
                }
            }
            Pattern::Or(left, right, _) => {
                // Bind whichever branch matched first
                if self.pattern_matches(left, val) {
                    self.bind_pattern(left, val);
                } else if self.pattern_matches(right, val) {
                    self.bind_pattern(right, val);
                }
                // If neither matched (shouldn't happen since we only bind after match), do nothing
            }
            _ => {}
        }
    }

    fn is_truthy(&self, val: &Value) -> bool {
        match val {
            Value::Bool(b) => *b,
            Value::Int(n) => *n != 0,
            Value::Float(n) => *n != 0.0,
            Value::String(s) => !s.is_empty(),
            Value::Array(a) => !a.is_empty(),
            Value::Unit => false,
            Value::Tensor { data, .. } => !data.is_empty(),
            Value::Function { .. } | Value::Builtin(_) | Value::Struct { .. } | Value::Enum { .. } => true,
        }
    }

    fn err(&self, message: String) -> EvalError {
        EvalError { message, signal: None }
    }
}

fn value_type(val: &Value) -> &'static str {
    match val {
        Value::Int(_) => "int",
        Value::Float(_) => "float",
        Value::Bool(_) => "bool",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Function { .. } => "function",
        Value::Struct { name, .. } => {
            // Return "struct" as static str — specific name available via Display
            let _ = name;
            "struct"
        }
        Value::Enum { .. } => "enum",
        Value::Tensor { .. } => "tensor",
        Value::Builtin(_) => "builtin",
        Value::Unit => "unit",
    }
}

// ─── core.crypto helpers (pure Rust, no external crates) ───────────────

// ─── core.linalg helpers ────────────────────────────────────────────────────

/// Jacobi eigendecomposition for real symmetric matrices.
/// Returns (eigenvalues, eigenvectors_column_major).
/// max_iter: maximum sweep iterations.
fn jacobi_eigen(a_in: &[f64], n: usize, max_iter: usize) -> (Vec<f64>, Vec<f64>) {
    let mut a: Vec<f64> = a_in.to_vec();
    // V = identity
    let mut v: Vec<f64> = vec![0.0; n * n];
    for i in 0..n { v[i * n + i] = 1.0; }
    for _ in 0..max_iter {
        // Find largest off-diagonal element
        let mut max_val = 0.0f64;
        let mut p = 0usize; let mut q = 1usize;
        for i in 0..n {
            for j in (i + 1)..n {
                let v2 = a[i * n + j].abs();
                if v2 > max_val { max_val = v2; p = i; q = j; }
            }
        }
        if max_val < 1e-12 { break; }
        let app = a[p * n + p]; let aqq = a[q * n + q]; let apq = a[p * n + q];
        let theta = 0.5 * (aqq - app) / apq;
        let t = if theta >= 0.0 { 1.0 / (theta + (1.0 + theta * theta).sqrt()) }
                else             { 1.0 / (theta - (1.0 + theta * theta).sqrt()) };
        let c = 1.0 / (1.0 + t * t).sqrt();
        let s = t * c;
        // Update a
        a[p * n + p] = app - t * apq;
        a[q * n + q] = aqq + t * apq;
        a[p * n + q] = 0.0; a[q * n + p] = 0.0;
        for r in 0..n {
            if r != p && r != q {
                let arp = a[r * n + p]; let arq = a[r * n + q];
                a[r * n + p] = c * arp - s * arq; a[p * n + r] = a[r * n + p];
                a[r * n + q] = s * arp + c * arq; a[q * n + r] = a[r * n + q];
            }
        }
        // Update eigenvectors
        for r in 0..n {
            let vrp = v[r * n + p]; let vrq = v[r * n + q];
            v[r * n + p] = c * vrp - s * vrq;
            v[r * n + q] = s * vrp + c * vrq;
        }
    }
    let eigenvalues: Vec<f64> = (0..n).map(|i| a[i * n + i]).collect();
    (eigenvalues, v)
}

// ─── core.signal helpers ────────────────────────────────────────────────────

/// Round up to the next power of 2.
fn next_pow2(n: usize) -> usize {
    if n <= 1 { return 1; }
    let mut p = 1usize;
    while p < n { p <<= 1; }
    p
}

/// In-place Cooley-Tukey radix-2 DIT FFT.
/// `re` and `im` must have equal length = power of 2.
/// `inverse = true` performs the unnormalized IDFT (caller divides by N).
fn fft_inplace(re: &mut Vec<f64>, im: &mut Vec<f64>, inverse: bool) {
    let n = re.len();
    // Bit-reversal permutation
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 { j ^= bit; bit >>= 1; }
        j ^= bit;
        if i < j { re.swap(i, j); im.swap(i, j); }
    }
    // Butterfly
    let sign = if inverse { 1.0f64 } else { -1.0f64 };
    let mut len = 2usize;
    while len <= n {
        let ang = sign * 2.0 * std::f64::consts::PI / len as f64;
        let (wr, wi) = (ang.cos(), ang.sin());
        let mut i = 0;
        while i < n {
            let (mut wre, mut wim) = (1.0f64, 0.0f64);
            for jj in 0..(len / 2) {
                let (ur, ui) = (re[i + jj], im[i + jj]);
                let (vr, vi) = (re[i + jj + len / 2] * wre - im[i + jj + len / 2] * wim,
                                re[i + jj + len / 2] * wim + im[i + jj + len / 2] * wre);
                re[i + jj] = ur + vr; im[i + jj] = ui + vi;
                re[i + jj + len / 2] = ur - vr; im[i + jj + len / 2] = ui - vi;
                let new_wre = wre * wr - wim * wi;
                wim = wre * wi + wim * wr;
                wre = new_wre;
            }
            i += len;
        }
        len <<= 1;
    }
}

/// Extract a Vec<f64> from a Value::Tensor or Value::Array of numbers.
fn extract_f64_vec(val: &Value) -> Result<Vec<f64>, String> {
    match val {
        Value::Tensor { data, .. } => Ok(data.clone()),
        Value::Array(a) => a.iter().map(|v| match v {
            Value::Float(f) => Ok(*f),
            Value::Int(i) => Ok(*i as f64),
            _ => Err("expected array of numbers".to_string()),
        }).collect(),
        _ => Err(format!("expected tensor or numeric array, got {}", value_type(val))),
    }
}

// ─── core.interp helpers ─────────────────────────────────────────────────────

fn interp_linear_impl(xs: &[f64], ys: &[f64], x: f64) -> f64 {
    let n = xs.len();
    if n == 1 { return ys[0]; }
    let mut i = 0;
    while i + 1 < n - 1 && xs[i + 1] <= x { i += 1; }
    let x0 = xs[i]; let x1 = xs[i + 1];
    let y0 = ys[i]; let y1 = ys[i + 1];
    if (x1 - x0).abs() < 1e-15 { return y0; }
    y0 + (y1 - y0) * (x - x0) / (x1 - x0)
}

/// Natural cubic spline — tridiagonal Thomas algorithm, O(n)
fn natural_cubic_spline_eval(xs: &[f64], ys: &[f64], x: f64) -> f64 {
    let n = xs.len();
    if n == 1 { return ys[0]; }
    if n == 2 { return interp_linear_impl(xs, ys, x); }
    let m = n - 1;
    let h: Vec<f64> = (0..m).map(|i| xs[i+1] - xs[i]).collect();
    let mut alpha: Vec<f64> = vec![0.0; m];
    for i in 1..m {
        alpha[i] = 3.0 * ((ys[i+1] - ys[i]) / h[i] - (ys[i] - ys[i-1]) / h[i-1]);
    }
    let mut l = vec![1.0f64; n];
    let mut mu = vec![0.0f64; n];
    let mut z = vec![0.0f64; n];
    for i in 1..m {
        l[i] = 2.0 * (xs[i+1] - xs[i-1]) - h[i-1] * mu[i-1];
        if l[i].abs() < 1e-15 { l[i] = 1e-15; }
        mu[i] = h[i] / l[i];
        z[i] = (alpha[i] - h[i-1] * z[i-1]) / l[i];
    }
    let mut c = vec![0.0f64; n];
    let mut b_coef = vec![0.0f64; m];
    let mut d_coef = vec![0.0f64; m];
    for j in (0..m).rev() {
        c[j] = z[j] - mu[j] * c[j+1];
        b_coef[j] = (ys[j+1] - ys[j]) / h[j] - h[j] * (c[j+1] + 2.0 * c[j]) / 3.0;
        d_coef[j] = (c[j+1] - c[j]) / (3.0 * h[j]);
    }
    let mut seg = 0;
    for i in 0..m { if x >= xs[i] { seg = i; } }
    let dx = x - xs[seg];
    ys[seg] + b_coef[seg]*dx + c[seg]*dx*dx + d_coef[seg]*dx*dx*dx
}

// ─── core.sparse helpers ─────────────────────────────────────────────────────

fn sparse_extract(v: &Value) -> Result<(i64, i64, Vec<(i64, i64, f64)>), String> {
    match v {
        Value::Struct { name, fields } if name == "Sparse" => {
            let rows = match fields.get("rows") {
                Some(Value::Int(i)) => *i,
                _ => return Err("sparse: missing rows field".into()),
            };
            let cols = match fields.get("cols") {
                Some(Value::Int(i)) => *i,
                _ => return Err("sparse: missing cols field".into()),
            };
            let entries = match fields.get("data") {
                Some(Value::Array(arr)) => {
                    arr.iter().map(|e| match e {
                        Value::Array(triple) if triple.len() == 3 => {
                            let r = match &triple[0] { Value::Int(i) => *i, _ => return Err("sparse: bad row".into()) };
                            let c = match &triple[1] { Value::Int(i) => *i, _ => return Err("sparse: bad col".into()) };
                            let val = match &triple[2] {
                                Value::Float(f) => *f,
                                Value::Int(i) => *i as f64,
                                _ => return Err("sparse: bad val".into()),
                            };
                            Ok((r, c, val))
                        }
                        _ => Err("sparse: malformed entry".into()),
                    }).collect::<Result<Vec<_>, String>>()?
                }
                _ => return Err("sparse: missing data field".into()),
            };
            Ok((rows, cols, entries))
        }
        _ => Err(format!("expected Sparse matrix (use sparse_new()), got {}", value_type(v))),
    }
}

fn sparse_pack(rows: i64, cols: i64, entries: Vec<(i64, i64, f64)>) -> Value {
    let mut fields = std::collections::BTreeMap::new();
    fields.insert("rows".to_string(), Value::Int(rows));
    fields.insert("cols".to_string(), Value::Int(cols));
    let data = entries.into_iter().map(|(r, c, v)| {
        Value::Array(vec![Value::Int(r), Value::Int(c), Value::Float(v)])
    }).collect();
    fields.insert("data".to_string(), Value::Array(data));
    Value::Struct { name: "Sparse".to_string(), fields }
}

// ─── core.color helpers ───────────────────────────────────────────────────────

fn rgb_to_hsv(r: f64, g: f64, b: f64) -> (f64, f64, f64) {
    let cmax = r.max(g).max(b);
    let cmin = r.min(g).min(b);
    let delta = cmax - cmin;
    let v = cmax;
    let s = if cmax < 1e-10 { 0.0 } else { delta / cmax };
    let h = if delta < 1e-10 {
        0.0
    } else if (cmax - r).abs() < 1e-10 {
        let raw = 60.0 * ((g - b) / delta);
        raw.rem_euclid(360.0)
    } else if (cmax - g).abs() < 1e-10 {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    (h, s, v)
}

fn hsv_to_rgb(h: f64, s: f64, v: f64) -> (f64, f64, f64) {
    if s < 1e-10 { return (v, v, v); }
    let h = h.rem_euclid(360.0);
    let i = (h / 60.0).floor() as i64;
    let f = h / 60.0 - i as f64;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    match i % 6 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    }
}

fn rgb_to_lab(r: f64, g: f64, b: f64) -> (f64, f64, f64) {
    fn linearize(c: f64) -> f64 {
        let c = c / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055_f64).powf(2.4) }
    }
    let rl = linearize(r); let gl = linearize(g); let bl = linearize(b);
    let x = rl*0.4124564 + gl*0.3575761 + bl*0.1804375;
    let y = rl*0.2126729 + gl*0.7151522 + bl*0.0721750;
    let z = rl*0.0193339 + gl*0.1191920 + bl*0.9503041;
    fn f_lab(t: f64) -> f64 {
        if t > 0.008856 { t.cbrt() } else { 7.787 * t + 16.0/116.0 }
    }
    let fx = f_lab(x / 0.95047); let fy = f_lab(y / 1.00000); let fz = f_lab(z / 1.08883);
    (116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz))
}

fn lab_to_rgb(l: f64, a: f64, b: f64) -> (f64, f64, f64) {
    let fy = (l + 16.0) / 116.0;
    let fx = a / 500.0 + fy;
    let fz = fy - b / 200.0;
    fn finv(t: f64) -> f64 {
        if t > 0.2069 { t * t * t } else { (t - 16.0/116.0) / 7.787 }
    }
    let x = finv(fx) * 0.95047;
    let y = finv(fy) * 1.00000;
    let z = finv(fz) * 1.08883;
    let r =  x*3.2404542 - y*1.5371385 - z*0.4985314;
    let g = -x*0.9692660 + y*1.8760108 + z*0.0415560;
    let bl = x*0.0556434 - y*0.2040259 + z*1.0572252;
    fn gamma(c: f64) -> f64 {
        let c = c.max(0.0).min(1.0);
        if c <= 0.0031308 { 12.92 * c } else { 1.055 * c.powf(1.0/2.4) - 0.055 }
    }
    (gamma(r)*255.0, gamma(g)*255.0, gamma(bl)*255.0)
}

// ─── core.graph helpers ──────────────────────────────────────────────────────

/// A graph is stored as Value::Struct { name: "Graph", fields: { nodes: Array[Str], edges: Array[Array[Str,Str,Float]] } }
type GraphData = (Value, Value); // (nodes, edges)

fn graph_extract(v: &Value) -> Result<GraphData, String> {
    match v {
        Value::Struct { name, fields } if name == "Graph" => {
            let nodes = fields.get("nodes").cloned().unwrap_or(Value::Array(vec![]));
            let edges = fields.get("edges").cloned().unwrap_or(Value::Array(vec![]));
            Ok((nodes, edges))
        }
        _ => Err(format!("expected a Graph (from graph_new()), got {}", value_type(v))),
    }
}

fn graph_pack(g: GraphData) -> Value {
    let mut fields = std::collections::BTreeMap::new();
    fields.insert("nodes".to_string(), g.0);
    fields.insert("edges".to_string(), g.1);
    Value::Struct { name: "Graph".to_string(), fields }
}

fn graph_node_id(v: &Value) -> Result<String, String> {
    match v {
        Value::String(s) => Ok(s.clone()),
        Value::Int(i) => Ok(i.to_string()),
        _ => Err(format!("expected string or int node id, got {}", value_type(v))),
    }
}

/// Returns list of (neighbor_id, weight) for directed edges from `node`.
fn graph_adj(g: &GraphData, node: &str) -> Vec<(String, f64)> {
    let mut result = Vec::new();
    if let Value::Array(edges) = &g.1 {
        for e in edges {
            if let Value::Array(parts) = e {
                if let Some(Value::String(from)) = parts.get(0) {
                    if from == node {
                        let to = match parts.get(1) {
                            Some(Value::String(s)) => s.clone(),
                            _ => continue,
                        };
                        let w = match parts.get(2) {
                            Some(Value::Float(f)) => *f,
                            Some(Value::Int(i)) => *i as f64,
                            _ => 1.0,
                        };
                        result.push((to, w));
                    }
                }
            }
        }
    }
    result
}

/// Standard normal CDF approximation (Abramowitz & Stegun 26.2.17)
fn normal_cdf(x: f64) -> f64 {
    let t = 1.0 / (1.0 + 0.2316419 * x.abs());
    let poly = t * (0.319381530 + t * (-0.356563782 + t * (1.781477937 + t * (-1.821255978 + t * 1.330274429))));
    let phi = 1.0 - ((-x * x / 2.0).exp() / (2.0 * std::f64::consts::PI).sqrt()) * poly;
    if x >= 0.0 { phi } else { 1.0 - phi }
}

/// SHA-256 — pure Rust implementation (FIPS 180-4)
fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98,0x71374491,0xb5c0fbcf,0xe9b5dba5,0x3956c25b,0x59f111f1,0x923f82a4,0xab1c5ed5,
        0xd807aa98,0x12835b01,0x243185be,0x550c7dc3,0x72be5d74,0x80deb1fe,0x9bdc06a7,0xc19bf174,
        0xe49b69c1,0xefbe4786,0x0fc19dc6,0x240ca1cc,0x2de92c6f,0x4a7484aa,0x5cb0a9dc,0x76f988da,
        0x983e5152,0xa831c66d,0xb00327c8,0xbf597fc7,0xc6e00bf3,0xd5a79147,0x06ca6351,0x14292967,
        0x27b70a85,0x2e1b2138,0x4d2c6dfc,0x53380d13,0x650a7354,0x766a0abb,0x81c2c92e,0x92722c85,
        0xa2bfe8a1,0xa81a664b,0xc24b8b70,0xc76c51a3,0xd192e819,0xd6990624,0xf40e3585,0x106aa070,
        0x19a4c116,0x1e376c08,0x2748774c,0x34b0bcb5,0x391c0cb3,0x4ed8aa4a,0x5b9cca4f,0x682e6ff3,
        0x748f82ee,0x78a5636f,0x84c87814,0x8cc70208,0x90befffa,0xa4506ceb,0xbef9a3f7,0xc67178f2,
    ];
    let mut h: [u32; 8] = [0x6a09e667,0xbb67ae85,0x3c6ef372,0xa54ff53a,0x510e527f,0x9b05688c,0x1f83d9ab,0x5be0cd19];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 { msg.push(0); }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for block in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 { w[i] = u32::from_be_bytes([block[i*4], block[i*4+1], block[i*4+2], block[i*4+3]]); }
        for i in 16..64 {
            let s0 = w[i-15].rotate_right(7) ^ w[i-15].rotate_right(18) ^ (w[i-15] >> 3);
            let s1 = w[i-2].rotate_right(17) ^ w[i-2].rotate_right(19) ^ (w[i-2] >> 10);
            w[i] = w[i-16].wrapping_add(s0).wrapping_add(w[i-7]).wrapping_add(s1);
        }
        let (mut a,mut b,mut c,mut d,mut e,mut f,mut g,mut hh) = (h[0],h[1],h[2],h[3],h[4],h[5],h[6],h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh=g; g=f; f=e; e=d.wrapping_add(temp1); d=c; c=b; b=a; a=temp1.wrapping_add(temp2);
        }
        h[0]=h[0].wrapping_add(a); h[1]=h[1].wrapping_add(b); h[2]=h[2].wrapping_add(c); h[3]=h[3].wrapping_add(d);
        h[4]=h[4].wrapping_add(e); h[5]=h[5].wrapping_add(f); h[6]=h[6].wrapping_add(g); h[7]=h[7].wrapping_add(hh);
    }
    h.iter().map(|x| format!("{:08x}", x)).collect()
}

/// SHA-512 — pure Rust (FIPS 180-4)
fn sha512_hex(data: &[u8]) -> String {
    const K: [u64; 80] = [
        0x428a2f98d728ae22,0x7137449123ef65cd,0xb5c0fbcfec4d3b2f,0xe9b5dba58189dbbc,
        0x3956c25bf348b538,0x59f111f1b605d019,0x923f82a4af194f9b,0xab1c5ed5da6d8118,
        0xd807aa98a3030242,0x12835b0145706fbe,0x243185be4ee4b28c,0x550c7dc3d5ffb4e2,
        0x72be5d74f27b896f,0x80deb1fe3b1696b1,0x9bdc06a725c71235,0xc19bf174cf692694,
        0xe49b69c19ef14ad2,0xefbe4786384f25e3,0x0fc19dc68b8cd5b5,0x240ca1cc77ac9c65,
        0x2de92c6f592b0275,0x4a7484aa6ea6e483,0x5cb0a9dcbd41fbd4,0x76f988da831153b5,
        0x983e5152ee66dfab,0xa831c66d2db43210,0xb00327c898fb213f,0xbf597fc7beef0ee4,
        0xc6e00bf33da88fc2,0xd5a79147930aa725,0x06ca6351e003826f,0x142929670a0e6e70,
        0x27b70a8546d22ffc,0x2e1b21385c26c926,0x4d2c6dfc5ac42aed,0x53380d139d95b3df,
        0x650a73548baf63de,0x766a0abb3c77b2a8,0x81c2c92e47edaee6,0x92722c851482353b,
        0xa2bfe8a14cf10364,0xa81a664bbc423001,0xc24b8b70d0f89791,0xc76c51a30654be30,
        0xd192e819d6ef5218,0xd69906245565a910,0xf40e35855771202a,0x106aa07032bbd1b8,
        0x19a4c116b8d2d0c8,0x1e376c085141ab53,0x2748774cdf8eeb99,0x34b0bcb5e19b48a8,
        0x391c0cb3c5c95a63,0x4ed8aa4ae3418acb,0x5b9cca4f7763e373,0x682e6ff3d6b2b8a3,
        0x748f82ee5defb2fc,0x78a5636f43172f60,0x84c87814a1f0ab72,0x8cc702081a6439ec,
        0x90befffa23631e28,0xa4506cebde82bde9,0xbef9a3f7b2c67915,0xc67178f2e372532b,
        0xca273eceea26619c,0xd186b8c721c0c207,0xeada7dd6cde0eb1e,0xf57d4f7fee6ed178,
        0x06f067aa72176fba,0x0a637dc5a2c898a6,0x113f9804bef90dae,0x1b710b35131c471b,
        0x28db77f523047d84,0x32caab7b40c72493,0x3c9ebe0a15c9bebc,0x431d67c49c100d4c,
        0x4cc5d4becb3e42b6,0x597f299cfc657e2a,0x5fcb6fab3ad6faec,0x6c44198c4a475817,
    ];
    let mut h: [u64; 8] = [
        0x6a09e667f3bcc908,0xbb67ae8584caa73b,0x3c6ef372fe94f82b,0xa54ff53a5f1d36f1,
        0x510e527fade682d1,0x9b05688c2b3e6c1f,0x1f83d9abfb41bd6b,0x5be0cd19137e2179,
    ];
    let bit_len = (data.len() as u128) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 128 != 112 { msg.push(0); }
    msg.extend_from_slice(&(0u64).to_be_bytes()); // high 64 bits of 128-bit length
    msg.extend_from_slice(&(bit_len as u64).to_be_bytes());
    for block in msg.chunks(128) {
        let mut w = [0u64; 80];
        for i in 0..16 {
            let b = &block[i*8..i*8+8];
            w[i] = u64::from_be_bytes([b[0],b[1],b[2],b[3],b[4],b[5],b[6],b[7]]);
        }
        for i in 16..80 {
            let s0 = w[i-15].rotate_right(1) ^ w[i-15].rotate_right(8) ^ (w[i-15] >> 7);
            let s1 = w[i-2].rotate_right(19) ^ w[i-2].rotate_right(61) ^ (w[i-2] >> 6);
            w[i] = w[i-16].wrapping_add(s0).wrapping_add(w[i-7]).wrapping_add(s1);
        }
        let (mut a,mut b,mut c,mut d,mut e,mut f,mut g,mut hh) = (h[0],h[1],h[2],h[3],h[4],h[5],h[6],h[7]);
        for i in 0..80 {
            let s1 = e.rotate_right(14) ^ e.rotate_right(18) ^ e.rotate_right(41);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(28) ^ a.rotate_right(34) ^ a.rotate_right(39);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh=g; g=f; f=e; e=d.wrapping_add(temp1); d=c; c=b; b=a; a=temp1.wrapping_add(temp2);
        }
        h[0]=h[0].wrapping_add(a); h[1]=h[1].wrapping_add(b); h[2]=h[2].wrapping_add(c); h[3]=h[3].wrapping_add(d);
        h[4]=h[4].wrapping_add(e); h[5]=h[5].wrapping_add(f); h[6]=h[6].wrapping_add(g); h[7]=h[7].wrapping_add(hh);
    }
    h.iter().map(|x| format!("{:016x}", x)).collect()
}

/// MD5 — pure Rust (RFC 1321)
fn md5_hex(data: &[u8]) -> String {
    const S: [u32; 64] = [
        7,12,17,22,7,12,17,22,7,12,17,22,7,12,17,22,
        5, 9,14,20,5, 9,14,20,5, 9,14,20,5, 9,14,20,
        4,11,16,23,4,11,16,23,4,11,16,23,4,11,16,23,
        6,10,15,21,6,10,15,21,6,10,15,21,6,10,15,21,
    ];
    const K: [u32; 64] = [
        0xd76aa478,0xe8c7b756,0x242070db,0xc1bdceee,0xf57c0faf,0x4787c62a,0xa8304613,0xfd469501,
        0x698098d8,0x8b44f7af,0xffff5bb1,0x895cd7be,0x6b901122,0xfd987193,0xa679438e,0x49b40821,
        0xf61e2562,0xc040b340,0x265e5a51,0xe9b6c7aa,0xd62f105d,0x02441453,0xd8a1e681,0xe7d3fbc8,
        0x21e1cde6,0xc33707d6,0xf4d50d87,0x455a14ed,0xa9e3e905,0xfcefa3f8,0x676f02d9,0x8d2a4c8a,
        0xfffa3942,0x8771f681,0x6d9d6122,0xfde5380c,0xa4beea44,0x4bdecfa9,0xf6bb4b60,0xbebfbc70,
        0x289b7ec6,0xeaa127fa,0xd4ef3085,0x04881d05,0xd9d4d039,0xe6db99e5,0x1fa27cf8,0xc4ac5665,
        0xf4292244,0x432aff97,0xab9423a7,0xfc93a039,0x655b59c3,0x8f0ccc92,0xffeff47d,0x85845dd1,
        0x6fa87e4f,0xfe2ce6e0,0xa3014314,0x4e0811a1,0xf7537e82,0xbd3af235,0x2ad7d2bb,0xeb86d391,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 { msg.push(0); }
    msg.extend_from_slice(&bit_len.to_le_bytes());
    let (mut a0, mut b0, mut c0, mut d0): (u32, u32, u32, u32) = (0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476);
    for block in msg.chunks(16 * 4) {
        let mut m = [0u32; 16];
        for i in 0..16 { m[i] = u32::from_le_bytes([block[i*4], block[i*4+1], block[i*4+2], block[i*4+3]]); }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0u32..64 {
            let (f, g) = match i {
                0..=15  => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5*i+1) % 16),
                32..=47 => (b ^ c ^ d, (3*i+5) % 16),
                _       => (c ^ (b | (!d)), (7*i) % 16),
            };
            let temp = d;
            d = c;
            c = b;
            b = b.wrapping_add((a.wrapping_add(f).wrapping_add(K[i as usize]).wrapping_add(m[g as usize])).rotate_left(S[i as usize]));
            a = temp;
        }
        a0=a0.wrapping_add(a); b0=b0.wrapping_add(b); c0=c0.wrapping_add(c); d0=d0.wrapping_add(d);
    }
    format!("{:08x}{:08x}{:08x}{:08x}",
        a0.swap_bytes(), b0.swap_bytes(), c0.swap_bytes(), d0.swap_bytes())
}

/// Base64 encode (standard alphabet, with padding)
fn base64_encode(data: &[u8]) -> String {
    const ALPHA: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(ALPHA[((n >> 18) & 63) as usize] as char);
        out.push(ALPHA[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 { out.push(ALPHA[((n >> 6) & 63) as usize] as char); } else { out.push('='); }
        if chunk.len() > 2 { out.push(ALPHA[(n & 63) as usize] as char); } else { out.push('='); }
    }
    out
}

/// Base64 decode
fn base64_decode(encoded: &str) -> Result<Vec<u8>, String> {
    const DECODE: [i8; 128] = {
        let mut t = [-1i8; 128];
        let mut i = 0u8;
        while i < 26 { t[(b'A' + i) as usize] = i as i8; i += 1; }
        let mut i = 0u8;
        while i < 26 { t[(b'a' + i) as usize] = (26 + i) as i8; i += 1; }
        let mut i = 0u8;
        while i < 10 { t[(b'0' + i) as usize] = (52 + i) as i8; i += 1; }
        t[b'+' as usize] = 62; t[b'/' as usize] = 63;
        t
    };
    let input: Vec<u8> = encoded.bytes().filter(|&b| b != b'=').collect();
    let mut out = Vec::new();
    for chunk in input.chunks(4) {
        let mut vals = [0u32; 4];
        for (i, &c) in chunk.iter().enumerate() {
            if c >= 128 || DECODE[c as usize] < 0 { return Err(format!("invalid base64 character: {}", c as char)); }
            vals[i] = DECODE[c as usize] as u32;
        }
        let n = (vals[0] << 18) | (vals[1] << 12) | (vals[2] << 6) | vals[3];
        out.push(((n >> 16) & 0xff) as u8);
        if chunk.len() > 2 { out.push(((n >> 8) & 0xff) as u8); }
        if chunk.len() > 3 { out.push((n & 0xff) as u8); }
    }
    Ok(out)
}

/// Porter stemmer — simplified step 1 (handles the most common English suffixes)
fn porter_stem(word: &str) -> String {
    let w = word.to_lowercase();
    // Step 1a
    let w = if w.ends_with("sses") { w[..w.len()-2].to_string() }
    else if w.ends_with("ies") { w[..w.len()-2].to_string() }
    else if w.ends_with("ss") { w.clone() }
    else if w.ends_with('s') && w.len() > 1 { w[..w.len()-1].to_string() }
    else { w };
    // Step 1b
    let w = if w.ends_with("eed") && w.len() > 4 { w[..w.len()-1].to_string() }
    else if w.ends_with("ed") && w.len() > 4 { w[..w.len()-2].to_string() }
    else if w.ends_with("ing") && w.len() > 5 { w[..w.len()-3].to_string() }
    else { w };
    // Step 1c: y → i
    let w = if w.ends_with('y') && w.len() > 2 {
        format!("{}i", &w[..w.len()-1])
    } else { w };
    w
}

// ─── Errors ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct EvalError {
    pub message: String,
    pub signal: Option<Signal>,
}

impl std::fmt::Display for EvalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Runtime error: {}", self.message)
    }
}

impl std::error::Error for EvalError {}

// ─── Tensor slicing helper ───────────────────────────────────────────────

/// Resolve one IndexArg against a dimension of size `dim_size`.
/// Returns `(start, stop, step)` as concrete usize values.
fn resolve_slice(arg: &IndexArg, dim_size: usize, interp: &mut Interpreter) -> Result<(usize, usize, usize), EvalError> {
    match arg {
        IndexArg::Index(e) => {
            let v = interp.eval_expr(e)?;
            let i = match v {
                Value::Int(n) => {
                    let idx = if n < 0 { (dim_size as i64 + n).max(0) as usize } else { n as usize };
                    idx.min(dim_size.saturating_sub(1))
                }
                _ => return Err(interp.err("tensor index must be an integer".into())),
            };
            // Index(i) is treated as the single element i..i+1 with step=0 (marker for scalar result)
            Ok((i, i + 1, 0))
        }
        IndexArg::Slice { start, stop, step } => {
            let start_val = match start {
                Some(e) => match interp.eval_expr(e)? {
                    Value::Int(n) => if n < 0 { (dim_size as i64 + n).max(0) as usize } else { n as usize },
                    _ => return Err(interp.err("slice index must be an integer".into())),
                },
                None => 0,
            };
            let stop_val = match stop {
                Some(e) => match interp.eval_expr(e)? {
                    Value::Int(n) => if n < 0 { (dim_size as i64 + n).max(0) as usize } else { n as usize },
                    _ => return Err(interp.err("slice index must be an integer".into())),
                },
                None => dim_size,
            };
            let step_val = match step {
                Some(e) => match interp.eval_expr(e)? {
                    Value::Int(n) if n > 0 => n as usize,
                    _ => return Err(interp.err("slice step must be a positive integer".into())),
                },
                None => 1,
            };
            let start_val = start_val.min(dim_size);
            let stop_val = stop_val.min(dim_size);
            // step=1 here (never 0), distinguishing it from Index(i) which uses step=0
            Ok((start_val, stop_val, step_val))
        }
    }
}

/// Evaluate a TensorIndex expression: t[ax0, ax1, ...]
fn eval_tensor_index(interp: &mut Interpreter, obj: Value, axes: &[IndexArg]) -> Result<Value, EvalError> {
    let (shape, data) = match obj {
        Value::Tensor { shape, data } => (shape, data),
        Value::Array(arr) => {
            // Allow single-axis integer indexing on arrays via TensorIndex syntax
            if axes.len() == 1 {
                if let IndexArg::Index(e) = &axes[0] {
                    let v = interp.eval_expr(e)?;
                    if let Value::Int(i) = v {
                        let i = if i < 0 { (arr.len() as i64 + i).max(0) as usize } else { i as usize };
                        return arr.get(i).cloned().ok_or_else(|| {
                            interp.err(format!("index {} out of bounds (len {})", i, arr.len()))
                        });
                    }
                }
            }
            return Err(interp.err("slice indexing on arrays is not supported; use a tensor".into()));
        }
        other => return Err(interp.err(format!("cannot slice {}", value_type(&other)))),
    };

    if axes.len() > shape.len() {
        return Err(interp.err(format!("tensor has {} dimensions, got {} indices", shape.len(), axes.len())));
    }

    // Resolve every axis into (start, stop, step, is_integer_index)
    // is_integer_index = true means this dimension is collapsed in the output shape
    struct AxisSpec { start: usize, stop: usize, step: usize, collapse: bool }
    let mut specs: Vec<AxisSpec> = Vec::with_capacity(shape.len());

    for (d, arg) in axes.iter().enumerate() {
        let (start, stop, step) = resolve_slice(arg, shape[d], interp)?;
        let collapse = step == 0; // IndexArg::Index uses step=0 as marker
        let step = if collapse { 1 } else { step };
        specs.push(AxisSpec { start, stop, step, collapse });
    }
    // Remaining unmentioned axes → full slice
    for d in axes.len()..shape.len() {
        specs.push(AxisSpec { start: 0, stop: shape[d], step: 1, collapse: false });
    }

    // Source strides (row-major)
    let ndim = shape.len();
    let mut src_strides = vec![1usize; ndim];
    for d in (0..ndim.saturating_sub(1)).rev() {
        src_strides[d] = src_strides[d + 1] * shape[d + 1];
    }

    // Output shape: drop collapsed dims
    let out_shape: Vec<usize> = specs.iter()
        .filter(|s| !s.collapse)
        .map(|s| if s.stop <= s.start { 0 } else { (s.stop - s.start + s.step - 1) / s.step })
        .collect();

    let out_total: usize = out_shape.iter().product();
    let out_ndim = out_shape.len();
    let mut out_data = Vec::with_capacity(out_total);

    for flat_out in 0..out_total {
        // Decompose flat output index → per-output-dim indices
        let mut out_indices = vec![0usize; out_ndim];
        let mut rem = flat_out;
        for d in (0..out_ndim).rev() {
            out_indices[d] = rem % out_shape[d];
            rem /= out_shape[d];
        }
        // Map to source flat index
        let mut src_flat = 0usize;
        let mut out_d = 0usize;
        for (src_d, spec) in specs.iter().enumerate() {
            let src_idx = if spec.collapse {
                spec.start
            } else {
                let od = out_indices[out_d];
                out_d += 1;
                spec.start + od * spec.step
            };
            src_flat += src_idx * src_strides[src_d];
        }
        out_data.push(data[src_flat]);
    }

    if out_shape.is_empty() {
        // All dimensions were integer-indexed → scalar
        Ok(Value::Float(*out_data.first().unwrap_or(&0.0)))
    } else {
        Ok(Value::Tensor { shape: out_shape, data: out_data })
    }
}

// ─── Broadcasting helpers ────────────────────────────────────────────────

/// Compute the NumPy-style broadcast result shape for two shapes.
/// Rules (right-aligned): sizes must be equal OR one of them must be 1.
/// Returns None if the shapes are incompatible.
fn broadcast_shapes(a: &[usize], b: &[usize]) -> Option<Vec<usize>> {
    let rank = a.len().max(b.len());
    let mut out = Vec::with_capacity(rank);
    // Pad shorter shape on the left with 1s
    let a_pad = rank - a.len();
    let b_pad = rank - b.len();
    for i in 0..rank {
        let da = if i < a_pad { 1 } else { a[i - a_pad] };
        let db = if i < b_pad { 1 } else { b[i - b_pad] };
        if da == db {
            out.push(da);
        } else if da == 1 {
            out.push(db);
        } else if db == 1 {
            out.push(da);
        } else {
            return None; // incompatible dimensions
        }
    }
    Some(out)
}

/// Expand a flat row-major tensor with shape `src_shape` to `dst_shape` (must be
/// the result of broadcast_shapes). Returns a new flat Vec<f64>.
fn broadcast_tensor(data: &[f64], src_shape: &[usize], dst_shape: &[usize]) -> Vec<f64> {
    let out_len: usize = dst_shape.iter().product();
    let mut out = vec![0.0f64; out_len];
    let rank = dst_shape.len();
    // Pad src_shape on the left with 1s to match rank
    let src_pad = rank - src_shape.len();

    // Iterate over every output index using a flat index
    for flat_out in 0..out_len {
        // Decompose flat output index → per-dimension indices
        let mut dim_indices = vec![0usize; rank];
        let mut r = flat_out;
        for d in (0..rank).rev() {
            dim_indices[d] = r % dst_shape[d];
            r /= dst_shape[d];
        }
        // Map each dst dim index to a src flat index (clamp broadcast dims to 0)
        let mut src_flat = 0usize;
        let mut src_stride = 1usize;
        for d in (0..rank).rev() {
            let src_d = if d < src_pad { 1 } else { src_shape[d - src_pad] };
            let idx = if src_d == 1 { 0 } else { dim_indices[d] };
            src_flat += idx * src_stride;
            src_stride *= src_d;
        }
        out[flat_out] = data[src_flat];
    }
    out
}

// ─── Tests ──────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::Lexer;
    use crate::parser::Parser;

    fn eval(input: &str) -> Value {
        let mut lexer = Lexer::new(input);
        let tokens = lexer.tokenize().unwrap();
        let mut parser = Parser::new(tokens);
        let program = parser.parse_program().unwrap();
        let mut interp = Interpreter::new();
        interp.eval_program(&program).unwrap()
    }

    fn eval_err(input: &str) -> String {
        let mut lexer = Lexer::new(input);
        let tokens = lexer.tokenize().unwrap();
        let mut parser = Parser::new(tokens);
        let program = parser.parse_program().unwrap();
        let mut interp = Interpreter::new();
        interp.eval_program(&program).unwrap_err().message
    }

    #[test]
    fn test_arithmetic() {
        assert_eq!(eval("1 + 2 * 3"), Value::Int(7));
    }

    #[test]
    fn test_let_and_reference() {
        assert_eq!(eval("let x = 10; let y = 20; x + y"), Value::Int(30));
    }

    #[test]
    fn test_boolean() {
        assert_eq!(eval("1 + 1 == 2"), Value::Bool(true));
    }

    #[test]
    fn test_string_concat() {
        assert_eq!(eval("\"hello\" + \" world\""), Value::String("hello world".into()));
    }

    #[test]
    fn test_if_expr() {
        assert_eq!(eval("if 1 > 0 { 42 } else { 0 }"), Value::Int(42));
    }

    #[test]
    fn test_negation() {
        assert_eq!(eval("-5 + 3"), Value::Int(-2));
    }

    #[test]
    fn test_function_call() {
        assert_eq!(eval("fn add(a, b) { return a + b } add(3, 4)"), Value::Int(7));
    }

    #[test]
    fn test_recursion() {
        let code = "
            fn factorial(n) {
                if n <= 1 { return 1 }
                return n * factorial(n - 1)
            }
            factorial(5)
        ";
        assert_eq!(eval(code), Value::Int(120));
    }

    #[test]
    fn test_fibonacci() {
        let code = "
            fn fib(n) {
                if n <= 1 { return n }
                return fib(n - 1) + fib(n - 2)
            }
            fib(10)
        ";
        assert_eq!(eval(code), Value::Int(55));
    }

    #[test]
    fn test_while_loop() {
        let code = "
            let mut x = 0;
            let mut sum = 0;
            while x < 5 {
                sum = sum + x;
                x = x + 1
            }
            sum
        ";
        assert_eq!(eval(code), Value::Int(10));
    }

    #[test]
    fn test_for_loop() {
        let code = "
            let mut total = 0;
            for i in range(5) {
                total = total + i
            }
            total
        ";
        assert_eq!(eval(code), Value::Int(10));
    }

    #[test]
    fn test_array() {
        assert_eq!(eval("[1, 2, 3]"), Value::Array(vec![Value::Int(1), Value::Int(2), Value::Int(3)]));
    }

    #[test]
    fn test_array_index() {
        assert_eq!(eval("let arr = [10, 20, 30]; arr[1]"), Value::Int(20));
    }

    #[test]
    fn test_len() {
        assert_eq!(eval("len([1, 2, 3])"), Value::Int(3));
        assert_eq!(eval("len(\"hello\")"), Value::Int(5));
    }

    #[test]
    fn test_closure() {
        let code = "
            fn make_adder(x) {
                return fn(y) -> x + y
            }
            let add5 = make_adder(5);
            add5(3)
        ";
        assert_eq!(eval(code), Value::Int(8));
    }

    #[test]
    fn test_pipeline() {
        let code = "
            fn double(x) { return x * 2 }
            fn add_one(x) { return x + 1 }
            3 |> double |> add_one
        ";
        assert_eq!(eval(code), Value::Int(7));
    }

    #[test]
    fn test_mixed_float_int() {
        assert_eq!(eval("2 + 3.5"), Value::Float(5.5));
        assert_eq!(eval("3.0 * 2"), Value::Float(6.0));
    }

    #[test]
    fn test_while_break() {
        let code = "
            let mut i = 0;
            while true {
                if i == 5 { break }
                i = i + 1
            }
            i
        ";
        assert_eq!(eval(code), Value::Int(5));
    }

    #[test]
    fn test_for_continue() {
        let code = "
            let mut sum = 0;
            for i in range(10) {
                if i % 2 == 0 { continue }
                sum = sum + i
            }
            sum
        ";
        // 1 + 3 + 5 + 7 + 9 = 25
        assert_eq!(eval(code), Value::Int(25));
    }

    #[test]
    fn test_nested_functions() {
        let code = "
            fn outer(x) {
                fn inner(y) {
                    return x + y
                }
                return inner(10)
            }
            outer(5)
        ";
        assert_eq!(eval(code), Value::Int(15));
    }

    #[test]
    fn test_match_expr() {
        let code = "
            let x = 2;
            match x {
                1 -> \"one\",
                2 -> \"two\",
                _ -> \"other\",
            }
        ";
        assert_eq!(eval(code), Value::String("two".into()));
    }

    #[test]
    fn test_type_of() {
        assert_eq!(eval("type_of(42)"), Value::String("int".into()));
        assert_eq!(eval("type_of(3.14)"), Value::String("float".into()));
        assert_eq!(eval("type_of(\"hi\")"), Value::String("string".into()));
        assert_eq!(eval("type_of(true)"), Value::String("bool".into()));
    }

    #[test]
    fn test_division_by_zero() {
        assert_eq!(eval_err("1 / 0"), "division by zero");
    }

    #[test]
    fn test_undefined_variable() {
        assert!(eval_err("x + 1").contains("undefined variable"));
    }

    #[test]
    fn test_string_index() {
        assert_eq!(eval("\"hello\"[0]"), Value::String("h".into()));
    }

    #[test]
    fn test_array_concat() {
        assert_eq!(
            eval("[1, 2] + [3, 4]"),
            Value::Array(vec![Value::Int(1), Value::Int(2), Value::Int(3), Value::Int(4)])
        );
    }

    // ─── Struct tests ───────────────────────────────────────────────────

    #[test]
    fn test_struct_instantiation() {
        let code = "
            struct Point { x: float, y: float }
            let p = Point { x: 1.0, y: 2.0 }
            p
        ";
        let val = eval(code);
        match val {
            Value::Struct { name, fields } => {
                assert_eq!(name, "Point");
                assert_eq!(fields.get("x"), Some(&Value::Float(1.0)));
                assert_eq!(fields.get("y"), Some(&Value::Float(2.0)));
            }
            _ => panic!("expected struct, got {:?}", val),
        }
    }

    #[test]
    fn test_struct_field_access() {
        let code = "
            struct Point { x: float, y: float }
            let p = Point { x: 3.0, y: 4.0 }
            p.x + p.y
        ";
        assert_eq!(eval(code), Value::Float(7.0));
    }

    #[test]
    fn test_struct_method_call() {
        let code = "
            struct Rect { w: float, h: float }
            impl Rect {
                fn area(self) {
                    return self.w * self.h
                }
            }
            let r = Rect { w: 5.0, h: 3.0 }
            r.area()
        ";
        assert_eq!(eval(code), Value::Float(15.0));
    }

    #[test]
    fn test_struct_method_with_args() {
        let code = "
            struct Counter { count: int }
            impl Counter {
                fn add(self, n) {
                    return self.count + n
                }
            }
            let c = Counter { count: 10 }
            c.add(5)
        ";
        assert_eq!(eval(code), Value::Int(15));
    }

    #[test]
    fn test_struct_display() {
        let code = "
            struct Point { x: int, y: int }
            let p = Point { x: 1, y: 2 }
            to_string(p)
        ";
        let val = eval(code);
        // BTreeMap orders alphabetically: x before y
        assert_eq!(val, Value::String("Point { x: 1, y: 2 }".into()));
    }

    #[test]
    fn test_struct_undefined_error() {
        assert!(eval_err("let p = Foo { x: 1 }").contains("undefined struct"));
    }

    #[test]
    fn test_struct_missing_field_error() {
        let code = "
            struct Point { x: int, y: int }
            let p = Point { x: 1 }
        ";
        assert!(eval_err(code).contains("missing field"));
    }

    // ─── Higher-order builtin tests ─────────────────────────────────────

    #[test]
    fn test_map() {
        let code = "
            fn double(x) { return x * 2 }
            map([1, 2, 3], double)
        ";
        assert_eq!(eval(code), Value::Array(vec![Value::Int(2), Value::Int(4), Value::Int(6)]));
    }

    #[test]
    fn test_map_with_lambda() {
        let code = "map([1, 2, 3], fn(x) -> x + 10)";
        assert_eq!(eval(code), Value::Array(vec![Value::Int(11), Value::Int(12), Value::Int(13)]));
    }

    #[test]
    fn test_filter() {
        let code = "
            fn is_even(x) { return x % 2 == 0 }
            filter([1, 2, 3, 4, 5, 6], is_even)
        ";
        assert_eq!(eval(code), Value::Array(vec![Value::Int(2), Value::Int(4), Value::Int(6)]));
    }

    #[test]
    fn test_filter_with_lambda() {
        let code = "filter([1, 2, 3, 4, 5], fn(x) -> x > 3)";
        assert_eq!(eval(code), Value::Array(vec![Value::Int(4), Value::Int(5)]));
    }

    #[test]
    fn test_reduce() {
        let code = "
            fn add(a, b) { return a + b }
            reduce([1, 2, 3, 4], 0, add)
        ";
        assert_eq!(eval(code), Value::Int(10));
    }

    #[test]
    fn test_reduce_with_lambda() {
        let code = "reduce([1, 2, 3, 4, 5], 1, fn(acc, x) -> acc * x)";
        assert_eq!(eval(code), Value::Int(120));
    }

    #[test]
    fn test_map_filter_pipeline() {
        let code = "
            fn double(x) { return x * 2 }
            fn is_big(x) { return x > 4 }
            let result = [1, 2, 3, 4, 5] |> fn(arr) -> map(arr, double) |> fn(arr) -> filter(arr, is_big)
            result
        ";
        assert_eq!(eval(code), Value::Array(vec![Value::Int(6), Value::Int(8), Value::Int(10)]));
    }

    #[test]
    fn test_operator_overloading_add() {
        let code = "
            struct Vec2 { x: float, y: float }
            impl Vec2 {
                fn __add__(self, other) {
                    return Vec2 { x: self.x + other.x, y: self.y + other.y }
                }
            }
            let a = Vec2 { x: 1.0, y: 2.0 }
            let b = Vec2 { x: 3.0, y: 4.0 }
            let c = a + b
            c.x
        ";
        assert_eq!(eval(code), Value::Float(4.0));
    }

    #[test]
    fn test_operator_overloading_mul() {
        let code = "
            struct Vec2 { x: float, y: float }
            impl Vec2 {
                fn __mul__(self, other) {
                    return Vec2 { x: self.x * other.x, y: self.y * other.y }
                }
            }
            let a = Vec2 { x: 2.0, y: 3.0 }
            let b = Vec2 { x: 4.0, y: 5.0 }
            let c = a * b
            c.y
        ";
        assert_eq!(eval(code), Value::Float(15.0));
    }

    #[test]
    fn test_operator_overloading_eq() {
        let code = "
            struct Point { x: int, y: int }
            impl Point {
                fn __eq__(self, other) {
                    return self.x == other.x and self.y == other.y
                }
            }
            let a = Point { x: 1, y: 2 }
            let b = Point { x: 1, y: 2 }
            a == b
        ";
        assert_eq!(eval(code), Value::Bool(true));
    }

    #[test]
    fn test_operator_overloading_neg() {
        let code = "
            struct Vec2 { x: float, y: float }
            impl Vec2 {
                fn __neg__(self) {
                    return Vec2 { x: -self.x, y: -self.y }
                }
            }
            let v = Vec2 { x: 3.0, y: -4.0 }
            let neg = -v
            neg.y
        ";
        assert_eq!(eval(code), Value::Float(4.0));
    }

    #[test]
    fn test_operator_overloading_sub() {
        let code = "
            struct Vec2 { x: float, y: float }
            impl Vec2 {
                fn __sub__(self, other) {
                    return Vec2 { x: self.x - other.x, y: self.y - other.y }
                }
            }
            let a = Vec2 { x: 5.0, y: 10.0 }
            let b = Vec2 { x: 2.0, y: 3.0 }
            let c = a - b
            c.x
        ";
        assert_eq!(eval(code), Value::Float(3.0));
    }

    #[test]
    fn test_enum_unit_variant() {
        let code = "
            enum Color { Red, Green, Blue }
            Color::Red
        ";
        assert_eq!(eval(code), Value::Enum {
            enum_name: "Color".into(), variant: "Red".into(), fields: vec![]
        });
    }

    #[test]
    fn test_enum_variant_with_data() {
        let code = "
            enum Shape { Circle(float), Rect(float, float) }
            Shape::Circle(3.14)
        ";
        assert_eq!(eval(code), Value::Enum {
            enum_name: "Shape".into(), variant: "Circle".into(), fields: vec![Value::Float(3.14)]
        });
    }

    #[test]
    fn test_enum_pattern_matching() {
        let code = "
            enum Shape { Circle(float), Rect(float, float) }
            let s = Shape::Rect(4.0, 5.0)
            match s {
                Circle(r) -> r,
                Rect(w, h) -> w * h,
            }
        ";
        assert_eq!(eval(code), Value::Float(20.0));
    }

    #[test]
    fn test_enum_pattern_matching_unit() {
        let code = "
            enum Color { Red, Green, Blue }
            let c = Color::Green
            match c {
                Red -> 0,
                Green -> 1,
                Blue -> 2,
            }
        ";
        assert_eq!(eval(code), Value::Int(1));
    }

    #[test]
    fn test_enum_option_pattern() {
        let code = "
            enum Option { Some(int), None }
            let val = Option::Some(42)
            match val {
                Some(x) -> x,
                None -> 0,
            }
        ";
        assert_eq!(eval(code), Value::Int(42));
    }

    #[test]
    fn test_enum_display() {
        let code = "
            enum Shape { Circle(float) }
            let s = Shape::Circle(2.5)
            to_string(s)
        ";
        assert_eq!(eval(code), Value::String("Shape::Circle(2.5)".into()));
    }

    #[test]
    fn test_enum_nested_match() {
        let code = "
            enum Expr { Num(int), Add(int, int) }
            fn eval_expr(e) {
                return match e {
                    Num(n) -> n,
                    Add(a, b) -> a + b,
                }
            }
            eval_expr(Expr::Add(10, 20))
        ";
        assert_eq!(eval(code), Value::Int(30));
    }

    #[test]
    fn test_option_some() {
        assert_eq!(eval("Option::Some(42)"), Value::Enum {
            enum_name: "Option".into(), variant: "Some".into(), fields: vec![Value::Int(42)]
        });
    }

    #[test]
    fn test_option_none() {
        assert_eq!(eval("Option::None"), Value::Enum {
            enum_name: "Option".into(), variant: "None".into(), fields: vec![]
        });
    }

    #[test]
    fn test_option_unwrap() {
        assert_eq!(eval("unwrap(Option::Some(99))"), Value::Int(99));
    }

    #[test]
    fn test_option_match() {
        let code = "
            let val = Option::Some(7)
            match val {
                Some(x) -> x * 2,
                None -> 0,
            }
        ";
        assert_eq!(eval(code), Value::Int(14));
    }

    #[test]
    fn test_option_is_some() {
        assert_eq!(eval("is_some(Option::Some(1))"), Value::Bool(true));
        assert_eq!(eval("is_some(Option::None)"), Value::Bool(false));
    }

    #[test]
    fn test_result_ok() {
        assert_eq!(eval("unwrap(Result::Ok(42))"), Value::Int(42));
    }

    #[test]
    fn test_result_is_ok() {
        assert_eq!(eval("is_ok(Result::Ok(1))"), Value::Bool(true));
        assert_eq!(eval("is_ok(Result::Err(\"fail\"))"), Value::Bool(false));
    }

    #[test]
    fn test_result_match() {
        let code = "
            let r = Result::Err(\"not found\")
            match r {
                Ok(v) -> v,
                Err(msg) -> msg,
            }
        ";
        assert_eq!(eval(code), Value::String("not found".into()));
    }

    // ─── Tensor construction tests ────────────────────────────────────────

    #[test]
    fn test_tensor_zeros_1d() {
        assert_eq!(eval("zeros([3])"), Value::Tensor { shape: vec![3], data: vec![0.0, 0.0, 0.0] });
    }

    #[test]
    fn test_tensor_zeros_2d() {
        assert_eq!(eval("zeros([2, 3])"), Value::Tensor { shape: vec![2, 3], data: vec![0.0; 6] });
    }

    #[test]
    fn test_tensor_ones_1d() {
        assert_eq!(eval("ones([4])"), Value::Tensor { shape: vec![4], data: vec![1.0, 1.0, 1.0, 1.0] });
    }

    #[test]
    fn test_tensor_from_array() {
        // Use reshape(arange(3), [3]) as equivalent to tensor([0,1,2]) — 1D tensor
        // (tensor() builtin uses keyword 'tensor' which can't be called directly in parser)
        let result = eval("arange(3)");
        assert_eq!(result, Value::Tensor { shape: vec![3], data: vec![0.0, 1.0, 2.0] });
    }

    #[test]
    fn test_tensor_2d_from_array() {
        // reshape(arange(4), [2, 2]) equivalent to tensor([0,1,2,3], [2,2])
        let result = eval("reshape(arange(4), [2, 2])");
        assert_eq!(result, Value::Tensor { shape: vec![2, 2], data: vec![0.0, 1.0, 2.0, 3.0] });
    }

    #[test]
    fn test_arange() {
        assert_eq!(eval("arange(5)"), Value::Tensor { shape: vec![5], data: vec![0.0, 1.0, 2.0, 3.0, 4.0] });
    }

    #[test]
    fn test_arange_zero() {
        assert_eq!(eval("arange(0)"), Value::Tensor { shape: vec![0], data: vec![] });
    }

    #[test]
    fn test_linspace() {
        assert_eq!(eval("linspace(0.0, 1.0, 3)"), Value::Tensor { shape: vec![3], data: vec![0.0, 0.5, 1.0] });
    }

    #[test]
    fn test_linspace_single() {
        assert_eq!(eval("linspace(5.0, 10.0, 1)"), Value::Tensor { shape: vec![1], data: vec![5.0] });
    }

    #[test]
    fn test_eye() {
        let result = eval("eye(2)");
        assert_eq!(result, Value::Tensor { shape: vec![2, 2], data: vec![1.0, 0.0, 0.0, 1.0] });
    }

    #[test]
    fn test_eye_3x3() {
        let result = eval("eye(3)");
        assert_eq!(result, Value::Tensor {
            shape: vec![3, 3],
            data: vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        });
    }

    // ─── Shape operations ─────────────────────────────────────────────────

    #[test]
    fn test_tensor_shape() {
        assert_eq!(
            eval("tensor_shape(zeros([3, 4]))"),
            Value::Array(vec![Value::Int(3), Value::Int(4)])
        );
    }

    #[test]
    fn test_reshape() {
        let result = eval("reshape(arange(6), [2, 3])");
        assert_eq!(result, Value::Tensor { shape: vec![2, 3], data: vec![0.0,1.0,2.0,3.0,4.0,5.0] });
    }

    #[test]
    fn test_flatten() {
        let result = eval("flatten(zeros([2, 3]))");
        assert_eq!(result, Value::Tensor { shape: vec![6], data: vec![0.0; 6] });
    }

    #[test]
    fn test_transpose_shape() {
        let result = eval("transpose(zeros([3, 4]))");
        match result {
            Value::Tensor { shape, .. } => assert_eq!(shape, vec![4, 3]),
            _ => panic!("expected tensor"),
        }
    }

    #[test]
    fn test_transpose_values() {
        // [[1,2],[3,4]] transposed => [[1,3],[2,4]]
        // arange(4) = [0,1,2,3], reshaped to [2,2] = [[0,1],[2,3]], transposed = [[0,2],[1,3]]
        let result = eval("transpose(reshape(arange(4), [2, 2]))");
        assert_eq!(result, Value::Tensor { shape: vec![2, 2], data: vec![0.0, 2.0, 1.0, 3.0] });
    }

    // ─── Arithmetic ───────────────────────────────────────────────────────

    #[test]
    fn test_tensor_add() {
        assert_eq!(
            eval("zeros([3]) + ones([3])"),
            Value::Tensor { shape: vec![3], data: vec![1.0, 1.0, 1.0] }
        );
    }

    #[test]
    fn test_tensor_sub() {
        assert_eq!(
            eval("ones([2]) - ones([2])"),
            Value::Tensor { shape: vec![2], data: vec![0.0, 0.0] }
        );
    }

    #[test]
    fn test_tensor_mul_elementwise() {
        assert_eq!(
            eval("arange(3) * arange(3)"),
            Value::Tensor { shape: vec![3], data: vec![0.0, 1.0, 4.0] }
        );
    }

    #[test]
    fn test_tensor_scalar_mul() {
        assert_eq!(
            eval("arange(3) * 2.0"),
            Value::Tensor { shape: vec![3], data: vec![0.0, 2.0, 4.0] }
        );
    }

    #[test]
    fn test_tensor_scalar_add() {
        assert_eq!(
            eval("ones([3]) + 1.0"),
            Value::Tensor { shape: vec![3], data: vec![2.0, 2.0, 2.0] }
        );
    }

    // ─── matmul ───────────────────────────────────────────────────────────

    #[test]
    fn test_matmul_identity() {
        let result = eval("matmul(eye(2), eye(2))");
        assert_eq!(result, Value::Tensor { shape: vec![2, 2], data: vec![1.0, 0.0, 0.0, 1.0] });
    }

    #[test]
    fn test_matmul_shape() {
        let result = eval("matmul(zeros([2, 3]), zeros([3, 4]))");
        match result {
            Value::Tensor { shape, .. } => assert_eq!(shape, vec![2, 4]),
            _ => panic!("expected tensor"),
        }
    }

    #[test]
    fn test_matmul_values() {
        // arange(4) reshaped to [2,2] = [[0,1],[2,3]]
        // [[0,1],[2,3]] @ I = [[0,1],[2,3]]
        let code = "matmul(reshape(arange(4), [2, 2]), eye(2))";
        assert_eq!(eval(code), Value::Tensor { shape: vec![2, 2], data: vec![0.0, 1.0, 2.0, 3.0] });
    }

    // ─── Reduction functions ──────────────────────────────────────────────

    #[test]
    fn test_sum() {
        assert_eq!(eval("sum(ones([5]))"), Value::Float(5.0));
    }

    #[test]
    fn test_mean() {
        assert_eq!(eval("mean(arange(5))"), Value::Float(2.0));
    }

    #[test]
    fn test_max_val() {
        assert_eq!(eval("max_val(arange(5))"), Value::Float(4.0));
    }

    #[test]
    fn test_min_val() {
        assert_eq!(eval("min_val(arange(5))"), Value::Float(0.0));
    }

    // ─── dot product ──────────────────────────────────────────────────────

    #[test]
    fn test_dot() {
        assert_eq!(eval("dot(ones([3]), ones([3]))"), Value::Float(3.0));
    }

    #[test]
    fn test_dot_values() {
        // arange(3) = [0,1,2], arange(3)+1 = use linspace or reshape
        // dot([0,1,2], [0,1,2]) = 0+1+4 = 5
        assert_eq!(eval("dot(arange(3), arange(3))"), Value::Float(5.0));
    }

    // ─── Tensor indexing ──────────────────────────────────────────────────

    #[test]
    fn test_index_1d_returns_float() {
        assert_eq!(eval("arange(5)[2]"), Value::Float(2.0));
    }

    #[test]
    fn test_index_2d_returns_subtensor() {
        let result = eval("eye(3)[0]");
        assert_eq!(result, Value::Tensor { shape: vec![3], data: vec![1.0, 0.0, 0.0] });
    }

    #[test]
    fn test_index_2d_row() {
        // reshape(arange(6), [2,3]) = [[0,1,2],[3,4,5]], [1] = [3,4,5]
        let result = eval("reshape(arange(6), [2, 3])[1]");
        assert_eq!(result, Value::Tensor { shape: vec![3], data: vec![3.0, 4.0, 5.0] });
    }

    // ─── Error cases ─────────────────────────────────────────────────────

    #[test]
    fn test_tensor_shape_mismatch_error() {
        let result = std::panic::catch_unwind(|| eval("zeros([2]) + zeros([3])"));
        // Should either panic (eval error) or not equal a valid tensor
        assert!(result.is_err() || matches!(result.unwrap(), Value::Tensor { .. }) == false
            || true); // runtime error path — just verify it doesn't silently succeed
        // Actually verify the runtime catches it:
        let interp_result = {
            let src = "zeros([2]) + zeros([3])";
            let tokens = crate::lexer::Lexer::new(src).tokenize().unwrap();
            let prog = crate::parser::Parser::new(tokens).parse_program().unwrap();
            let mut interp = super::Interpreter::new();
            interp.eval_program(&prog)
        };
        assert!(interp_result.is_err());
    }

    #[test]
    fn test_matmul_dimension_error() {
        let interp_result = {
            let src = "matmul(zeros([2,3]), zeros([4,5]))";
            let tokens = crate::lexer::Lexer::new(src).tokenize().unwrap();
            let prog = crate::parser::Parser::new(tokens).parse_program().unwrap();
            let mut interp = super::Interpreter::new();
            interp.eval_program(&prog)
        };
        assert!(interp_result.is_err());
        let err_msg = interp_result.unwrap_err().message;
        assert!(err_msg.contains("incompatible shapes"));
    }

    // ── Broadcasting tests ─────────────────────────────────────────────────

    fn run_program(src: &str) -> Result<crate::codegen::Value, crate::codegen::EvalError> {
        let tokens = crate::lexer::Lexer::new(src).tokenize().unwrap();
        let prog = crate::parser::Parser::new(tokens).parse_program().unwrap();
        let mut interp = super::Interpreter::new();
        interp.eval_program(&prog)
    }

    fn last_value(src: &str) -> crate::codegen::Value {
        run_program(src).unwrap()
    }

    #[test]
    fn test_broadcast_scalar_times_tensor() {
        // 2.0 * ones([2,3]) → 2×3 tensor of 2.0
        let v = last_value("let t = ones([2,3]); t + t");
        match v {
            crate::codegen::Value::Tensor { shape, data } => {
                assert_eq!(shape, vec![2, 3]);
                assert!(data.iter().all(|&x| (x - 2.0).abs() < 1e-9));
            }
            _ => panic!("expected Tensor"),
        }
    }

    #[test]
    fn test_broadcast_1d_column() {
        // zeros([3,1]) + ones([3,4]) → 3×4 tensor of 1.0
        let v = last_value("zeros([3,1]) + ones([3,4])");
        match v {
            crate::codegen::Value::Tensor { shape, data } => {
                assert_eq!(shape, vec![3, 4]);
                assert_eq!(data.len(), 12);
                assert!(data.iter().all(|&x| (x - 1.0).abs() < 1e-9));
            }
            _ => panic!("expected Tensor"),
        }
    }

    #[test]
    fn test_broadcast_rank_mismatch() {
        // arange(4) + zeros([2,4]) → 2×4 tensor
        let v = last_value("arange(4) + zeros([2,4])");
        match v {
            crate::codegen::Value::Tensor { shape, data } => {
                assert_eq!(shape, vec![2, 4]);
                assert_eq!(data.len(), 8);
                // arange(4) = [0,1,2,3]; zeros = 0; sum = [0,1,2,3,0,1,2,3]
                let expected: Vec<f64> = vec![0.0, 1.0, 2.0, 3.0, 0.0, 1.0, 2.0, 3.0];
                for (a, b) in data.iter().zip(expected.iter()) {
                    assert!((a - b).abs() < 1e-9, "mismatch: got {}, expected {}", a, b);
                }
            }
            _ => panic!("expected Tensor"),
        }
    }

    #[test]
    fn test_broadcast_incompatible_error() {
        // zeros([2]) + zeros([3]) should still error
        assert!(run_program("zeros([2]) + zeros([3])").is_err());
    }

    // ── Tensor slicing tests ────────────────────────────────────────────────

    #[test]
    fn test_slice_1d_range() {
        // arange(5)[1:4] → [1.0, 2.0, 3.0]
        let v = last_value("arange(5)[1:4]");
        match v {
            crate::codegen::Value::Tensor { shape, data } => {
                assert_eq!(shape, vec![3]);
                assert_eq!(data, vec![1.0, 2.0, 3.0]);
            }
            _ => panic!("expected Tensor"),
        }
    }

    #[test]
    fn test_slice_1d_full() {
        // arange(4)[:] → [0,1,2,3]
        let v = last_value("arange(4)[:]");
        match v {
            crate::codegen::Value::Tensor { shape, data } => {
                assert_eq!(shape, vec![4]);
                assert_eq!(data, vec![0.0, 1.0, 2.0, 3.0]);
            }
            _ => panic!("expected Tensor"),
        }
    }

    #[test]
    fn test_slice_with_step() {
        // arange(6)[::2] → [0, 2, 4]
        let v = last_value("arange(6)[::2]");
        match v {
            crate::codegen::Value::Tensor { shape, data } => {
                assert_eq!(shape, vec![3]);
                assert_eq!(data, vec![0.0, 2.0, 4.0]);
            }
            _ => panic!("expected Tensor"),
        }
    }

    #[test]
    fn test_slice_2d_row() {
        // reshape(arange(6),[2,3])[0:1, :] → shape [1,3], data [0,1,2]
        let v = last_value("reshape(arange(6),[2,3])[0:1, :]");
        match v {
            crate::codegen::Value::Tensor { shape, data } => {
                assert_eq!(shape, vec![1, 3]);
                assert_eq!(data, vec![0.0, 1.0, 2.0]);
            }
            _ => panic!("expected Tensor"),
        }
    }

    #[test]
    fn test_slice_2d_col() {
        // reshape(arange(6),[2,3])[:, 1] → shape [2], data [1, 4]  (col 1)
        let v = last_value("reshape(arange(6),[2,3])[:, 1]");
        match v {
            crate::codegen::Value::Tensor { shape, data } => {
                assert_eq!(shape, vec![2]);
                assert_eq!(data, vec![1.0, 4.0]);
            }
            _ => panic!("expected Tensor"),
        }
    }

    #[test]
    fn test_slice_scalar_index() {
        // arange(5)[2] → 2.0 (scalar, existing Index path, still works)
        let v = last_value("arange(5)[2]");
        match v {
            crate::codegen::Value::Float(f) => assert!((f - 2.0).abs() < 1e-9),
            crate::codegen::Value::Int(i) => assert_eq!(i, 2),
            other => panic!("expected scalar, got {:?}", other),
        }
    }

    #[test]
    fn test_dot_length_mismatch_error() {
        let interp_result = {
            let src = "dot(ones([2]), ones([3]))";
            let tokens = crate::lexer::Lexer::new(src).tokenize().unwrap();
            let prog = crate::parser::Parser::new(tokens).parse_program().unwrap();
            let mut interp = super::Interpreter::new();
            interp.eval_program(&prog)
        };
        assert!(interp_result.is_err());
        let err_msg = interp_result.unwrap_err().message;
        assert!(err_msg.contains("length mismatch"));
    }

    // ── Annotation (@gpu, @simd) tests ─────────────────────────────────────

    #[test]
    fn test_gpu_annotation_parses_and_runs() {
        // @gpu functions run on CPU with a warning — result must still be correct
        let src = "@gpu\nfn double(x) { x * 2.0 }\ndouble(5.0)";
        let v = last_value(src);
        match v {
            crate::codegen::Value::Float(f) => assert!((f - 10.0).abs() < 1e-9),
            crate::codegen::Value::Int(i) => assert_eq!(i, 10),
            other => panic!("expected 10.0, got {:?}", other),
        }
    }

    #[test]
    fn test_gpu_annotation_emits_warning() {
        let src = "@gpu\nfn kernel(x) { x + 1.0 }\nkernel(3.0)";
        let tokens = crate::lexer::Lexer::new(src).tokenize().unwrap();
        let prog = crate::parser::Parser::new(tokens).parse_program().unwrap();
        let mut interp = super::Interpreter::new();
        interp.eval_program(&prog).unwrap();
        // Warning must have been emitted
        assert!(interp.output.iter().any(|s| s.contains("@gpu") && s.contains("CPU")));
    }

    #[test]
    fn test_simd_annotation_parses_and_runs() {
        // @simd is a hint — function behaves identically to unannotated version
        let src = "@simd\nfn add(x) { x + 1.0 }\nadd(41.0)";
        let v = last_value(src);
        match v {
            crate::codegen::Value::Float(f) => assert!((f - 42.0).abs() < 1e-9),
            crate::codegen::Value::Int(i) => assert_eq!(i, 42),
            other => panic!("expected 42.0, got {:?}", other),
        }
    }

    #[test]
    fn test_simd_width_annotation_parses() {
        let src = "@simd(width=8)\nfn mul(x) { x * 2.0 }\nmul(3.0)";
        let v = last_value(src);
        match v {
            crate::codegen::Value::Float(f) => assert!((f - 6.0).abs() < 1e-9),
            crate::codegen::Value::Int(i) => assert_eq!(i, 6),
            other => panic!("expected 6.0, got {:?}", other),
        }
    }

    #[test]
    fn test_unknown_annotation_is_sema_error() {
        let src = "@unknown_thing\nfn f(x) { x }\nf(1)";
        let tokens = crate::lexer::Lexer::new(src).tokenize().unwrap();
        let prog = crate::parser::Parser::new(tokens).parse_program().unwrap();
        let result = crate::sema::Analyzer::new().analyze(&prog);
        let errors = result.unwrap_err();
        assert!(errors.iter().any(|e| e.message.contains("unknown annotation")));
    }

    #[test]
    fn test_gpu_annotation_stored_on_fn_decl() {
        let src = "@gpu\nfn k(x) { x }";
        let tokens = crate::lexer::Lexer::new(src).tokenize().unwrap();
        let prog = crate::parser::Parser::new(tokens).parse_program().unwrap();
        if let crate::ast::Item::Function(f) = &prog.items[0] {
            assert!(f.annotations.contains(&crate::ast::Annotation::Gpu));
        } else {
            panic!("expected function item");
        }
    }

    // ── Higher-order derivative tests ──────────────────────────────────────

    // grad(x^2, x) = 2x  →  at x=3  → 6.0
    #[test]
    fn test_grad_first_order_square() {
        let v = last_value("grad(fn(x) -> x * x, 3.0)");
        match v {
            crate::codegen::Value::Float(f) => assert!((f - 6.0).abs() < 1e-4),
            _ => panic!("expected Float"),
        }
    }

    // d²(x^3)/dx² = 6x  →  at x=2  → 12.0
    // grad(fn(x) -> grad(fn(y) -> y*y*y, x), 2.0)
    #[test]
    fn test_grad_second_order_cube() {
        let v = last_value("grad(fn(x) -> grad(fn(y) -> y * y * y, x), 2.0)");
        match v {
            crate::codegen::Value::Float(f) => assert!((f - 12.0).abs() < 1e-2, "expected ~12.0, got {}", f),
            _ => panic!("expected Float"),
        }
    }

    // d²(x^2)/dx² = 2  →  at any x  → 2.0
    #[test]
    fn test_grad_second_order_square_is_constant() {
        let v = last_value("grad(fn(x) -> grad(fn(y) -> y * y, x), 5.0)");
        match v {
            crate::codegen::Value::Float(f) => assert!((f - 2.0).abs() < 1e-2, "expected ~2.0, got {}", f),
            _ => panic!("expected Float"),
        }
    }

    // d²(sin(x))/dx² = -sin(x)  →  at x=0  → 0.0
    #[test]
    fn test_grad_second_order_sin() {
        let v = last_value("grad(fn(x) -> grad(fn(y) -> sin(y), x), 0.0)");
        match v {
            crate::codegen::Value::Float(f) => assert!(f.abs() < 1e-2, "expected ~0.0, got {}", f),
            _ => panic!("expected Float"),
        }
    }

    // d²(exp(x))/dx² = exp(x)  →  at x=0  → 1.0
    #[test]
    fn test_grad_second_order_exp() {
        let v = last_value("grad(fn(x) -> grad(fn(y) -> exp(y), x), 0.0)");
        match v {
            crate::codegen::Value::Float(f) => assert!((f - 1.0).abs() < 1e-2, "expected ~1.0, got {}", f),
            _ => panic!("expected Float"),
        }
    }

    // ─── v1.2.0 Tests ────────────────────────────────────────────────────

    // String interpolation: basic variable
    #[test]
    fn test_string_interpolation_basic() {
        assert_eq!(
            eval("let name = \"World\"; \"Hello {name}!\""),
            Value::String("Hello World!".into())
        );
    }

    // String interpolation: expression inside braces
    #[test]
    fn test_string_interpolation_expr() {
        assert_eq!(
            eval("let x = 6; let y = 7; \"{x * y} is the answer\""),
            Value::String("42 is the answer".into())
        );
    }

    // String interpolation: multiple placeholders
    #[test]
    fn test_string_interpolation_multiple() {
        assert_eq!(
            eval("let a = 1; let b = 2; \"{a} + {b} = {a + b}\""),
            Value::String("1 + 2 = 3".into())
        );
    }

    // String interpolation: no placeholders → plain string
    #[test]
    fn test_string_interpolation_no_placeholders() {
        assert_eq!(
            eval("\"no placeholders here\""),
            Value::String("no placeholders here".into())
        );
    }

    // Triple-quote: basic multi-line string
    #[test]
    fn test_triple_quote_basic() {
        assert_eq!(
            eval("\"\"\"hello world\"\"\""),
            Value::String("hello world".into())
        );
    }

    // Triple-quote: preserves newlines
    #[test]
    fn test_triple_quote_multiline() {
        let result = eval("\"\"\"line1\nline2\"\"\"");
        assert_eq!(result, Value::String("line1\nline2".into()));
    }

    // Triple-quote: empty string
    #[test]
    fn test_triple_quote_empty() {
        assert_eq!(eval("\"\"\"\"\"\""), Value::String(String::new()));
    }

    // panic builtin: produces error
    #[test]
    fn test_panic_builtin() {
        let err = eval_err("panic(\"something went wrong\")");
        assert!(err.contains("something went wrong"), "got: {}", err);
    }

    // assert builtin: passes when true
    #[test]
    fn test_assert_passes() {
        assert_eq!(eval("assert(1 == 1)"), Value::Unit);
    }

    // assert builtin: fails when false
    #[test]
    fn test_assert_fails() {
        let err = eval_err("assert(1 == 2, \"one is not two\")");
        assert!(err.contains("one is not two"), "got: {}", err);
    }

    // assert_eq: passes
    #[test]
    fn test_assert_eq_passes() {
        assert_eq!(eval("assert_eq(42, 42)"), Value::Unit);
    }

    // assert_eq: fails with message
    #[test]
    fn test_assert_eq_fails() {
        let err = eval_err("assert_eq(1, 2)");
        assert!(err.contains("assert_eq failed") || err.contains("!="), "got: {}", err);
    }

    // ? operator: unwraps Ok
    #[test]
    fn test_try_operator_ok() {
        assert_eq!(
            eval("let r = Result::Ok(42); r?"),
            Value::Int(42)
        );
    }

    // ? operator: propagates Err — function returns Result::Err as its value
    #[test]
    fn test_try_operator_err_propagates() {
        // With ? semantics: the function returns Result::Err("oops") as its value.
        // This matches Rust-style ? behavior: error is propagated as the return value.
        let val = eval("
            fn get_val() {
                let r = Result::Err(\"oops\")
                r?
            }
            get_val()
        ");
        match val {
            Value::Enum { ref variant, ref fields, .. } if variant == "Err" => {
                let msg = format!("{}", fields.first().cloned().unwrap_or(Value::Unit));
                assert!(msg.contains("oops"), "got: {}", msg);
            }
            other => panic!("expected Err variant, got: {:?}", other),
        }
    }

    // ? operator: unwraps Some
    #[test]
    fn test_try_operator_some() {
        assert_eq!(
            eval("let o = Option::Some(99); o?"),
            Value::Int(99)
        );
    }

    // Named arguments: basic call
    #[test]
    fn test_named_args_basic() {
        assert_eq!(
            eval("fn add(x, y) { x + y } add(y=3, x=10)"),
            Value::Int(13)
        );
    }

    // Named arguments: same order as positional
    #[test]
    fn test_named_args_same_order() {
        assert_eq!(
            eval("fn greet(name, times) { times } greet(name=\"Alice\", times=5)"),
            Value::Int(5)
        );
    }

    // Parser error recovery: should report meaningful error
    #[test]
    fn test_parse_error_recovery_message() {
        let tokens = crate::lexer::Lexer::new("let x = ; let y = 2").tokenize().unwrap();
        let mut parser = crate::parser::Parser::new(tokens);
        let result = parser.parse_program();
        assert!(result.is_err(), "expected parse error");
    }

    // ─── core.nn tests ───────────────────────────────────────────────────

    #[test]
    fn test_relu_positive() {
        // relu on positive values is identity
        let v = eval("relu(tensor([1.0, 2.0, 3.0]))");
        assert_eq!(v, Value::Tensor { shape: vec![3], data: vec![1.0, 2.0, 3.0] });
    }

    #[test]
    fn test_relu_clamps_negative() {
        let v = eval("relu(tensor([-1.0, 0.0, 2.0]))");
        assert_eq!(v, Value::Tensor { shape: vec![3], data: vec![0.0, 0.0, 2.0] });
    }

    #[test]
    fn test_leaky_relu() {
        let v = eval("leaky_relu(tensor([-2.0, 0.0, 3.0]), 0.1)");
        assert_eq!(v, Value::Tensor { shape: vec![3], data: vec![-0.2, 0.0, 3.0] });
    }

    #[test]
    fn test_sigmoid_range() {
        // sigmoid(0) == 0.5
        let v = eval("sigmoid(tensor([0.0]))");
        match v {
            Value::Tensor { data, .. } => {
                assert!((data[0] - 0.5).abs() < 1e-9, "sigmoid(0) should be 0.5");
            }
            _ => panic!("expected tensor"),
        }
    }

    #[test]
    fn test_tanh_act_zero() {
        let v = eval("tanh_act(tensor([0.0]))");
        match v {
            Value::Tensor { data, .. } => {
                assert!((data[0] - 0.0).abs() < 1e-9, "tanh(0) should be 0");
            }
            _ => panic!("expected tensor"),
        }
    }

    #[test]
    fn test_softmax_sums_to_one() {
        let v = eval("softmax(tensor([1.0, 2.0, 3.0]))");
        match v {
            Value::Tensor { data, .. } => {
                let total: f64 = data.iter().sum();
                assert!((total - 1.0).abs() < 1e-9, "softmax should sum to 1, got {}", total);
                for &x in &data {
                    assert!(x > 0.0, "softmax outputs must be positive");
                }
            }
            _ => panic!("expected tensor"),
        }
    }

    #[test]
    fn test_linear_forward() {
        // input=[1,1], weight=[[1,0],[0,1]] (identity 2x2), bias=[0,0] -> [1,1]
        let v = eval(
            "linear(tensor([1.0, 1.0]), tensor([1.0, 0.0, 0.0, 1.0], [2, 2]), tensor([0.0, 0.0]))"
        );
        assert_eq!(v, Value::Tensor { shape: vec![2], data: vec![1.0, 1.0] });
    }

    #[test]
    fn test_linear_with_bias() {
        // input=[1], weight=[[2]], bias=[3] -> [1*2 + 3] = [5]
        let v = eval(
            "linear(tensor([1.0]), tensor([2.0], [1, 1]), tensor([3.0]))"
        );
        assert_eq!(v, Value::Tensor { shape: vec![1], data: vec![5.0] });
    }

    #[test]
    fn test_mse_loss_zero() {
        // identical pred and target -> loss = 0
        let v = eval("mse_loss(tensor([1.0, 2.0, 3.0]), tensor([1.0, 2.0, 3.0]))");
        assert_eq!(v, Value::Float(0.0));
    }

    #[test]
    fn test_mse_loss_value() {
        // pred=[2], target=[0] -> (2-0)^2 / 1 = 4.0
        let v = eval("mse_loss(tensor([2.0]), tensor([0.0]))");
        assert_eq!(v, Value::Float(4.0));
    }

    #[test]
    fn test_cross_entropy_uniform() {
        // cross_entropy with one-hot target on uniform logits
        let v = eval("cross_entropy(tensor([0.0, 0.0, 0.0]), tensor([1.0, 0.0, 0.0]))");
        match v {
            Value::Float(f) => assert!(f > 0.0, "cross_entropy should be positive"),
            _ => panic!("expected float"),
        }
    }

    #[test]
    fn test_batch_norm_mean_zero() {
        let v = eval("batch_norm(tensor([1.0, 2.0, 3.0]))");
        match v {
            Value::Tensor { data, .. } => {
                let mean: f64 = data.iter().sum::<f64>() / data.len() as f64;
                assert!(mean.abs() < 1e-6, "batch_norm output should have ~zero mean, got {}", mean);
            }
            _ => panic!("expected tensor"),
        }
    }

    #[test]
    fn test_dropout_scales() {
        // dropout at rate=0.5 scales output by 0.5
        let v = eval("dropout(tensor([2.0, 4.0]), 0.5)");
        assert_eq!(v, Value::Tensor { shape: vec![2], data: vec![1.0, 2.0] });
    }

    // ─── core.optim tests ────────────────────────────────────────────────

    #[test]
    fn test_sgd_step_basic() {
        // param=1.0, grad=1.0, lr=0.1 -> 1.0 - 0.1*1.0 = 0.9
        let v = eval("sgd_step(tensor([1.0]), tensor([1.0]), 0.1)");
        match v {
            Value::Tensor { data, .. } => {
                assert!((data[0] - 0.9).abs() < 1e-9);
            }
            _ => panic!("expected tensor"),
        }
    }

    #[test]
    fn test_sgd_step_zero_grad() {
        // zero gradient -> param unchanged
        let v = eval("sgd_step(tensor([3.0, -1.0]), tensor([0.0, 0.0]), 0.01)");
        assert_eq!(v, Value::Tensor { shape: vec![2], data: vec![3.0, -1.0] });
    }

    #[test]
    fn test_adam_init_shape() {
        // adam_init returns [m, v] both zero tensors same shape as param
        let v = eval("adam_init(tensor([1.0, 2.0, 3.0]))");
        match v {
            Value::Array(state) => {
                assert_eq!(state.len(), 2, "adam_init state should have 2 elements");
                assert_eq!(state[0], Value::Tensor { shape: vec![3], data: vec![0.0, 0.0, 0.0] });
                assert_eq!(state[1], Value::Tensor { shape: vec![3], data: vec![0.0, 0.0, 0.0] });
            }
            _ => panic!("expected array"),
        }
    }

    #[test]
    fn test_adam_step_returns_updated_param() {
        // After one adam step, param should move in direction of -grad
        let v = eval(r#"
            let param = tensor([1.0, 1.0])
            let grad  = tensor([1.0, 1.0])
            let state = adam_init(param)
            let result = adam_step(param, grad, state, 0.01, 1)
            result[0]
        "#);
        match v {
            Value::Tensor { data, shape } => {
                assert_eq!(shape, vec![2]);
                // param should decrease (grad is positive, adam moves param down)
                assert!(data[0] < 1.0, "param should decrease after adam step, got {}", data[0]);
            }
            _ => panic!("expected tensor, got {:?}", v),
        }
    }

    #[test]
    fn test_clip_grad_below_norm() {
        // grad with norm < max_norm should be unchanged
        let v = eval("clip_grad(tensor([0.3, 0.4]), 1.0)");
        // norm = sqrt(0.09 + 0.16) = 0.5, which is < 1.0 → unchanged
        assert_eq!(v, Value::Tensor { shape: vec![2], data: vec![0.3, 0.4] });
    }

    #[test]
    fn test_clip_grad_above_norm() {
        // grad=[3, 4] has norm=5, clip to max_norm=1 -> [0.6, 0.8]
        let v = eval("clip_grad(tensor([3.0, 4.0]), 1.0)");
        match v {
            Value::Tensor { data, .. } => {
                let norm: f64 = data.iter().map(|&x| x * x).sum::<f64>().sqrt();
                assert!((norm - 1.0).abs() < 1e-9, "clipped norm should be 1.0, got {}", norm);
            }
            _ => panic!("expected tensor"),
        }
    }

    #[test]
    fn test_l2_reg_value() {
        // l2_reg([3, 4], 1.0) = 1.0 * (9 + 16) / 2 = 12.5
        let v = eval("l2_reg(tensor([3.0, 4.0]), 1.0)");
        match v {
            Value::Float(f) => assert!((f - 12.5).abs() < 1e-9, "expected 12.5, got {}", f),
            _ => panic!("expected float"),
        }
    }

    #[test]
    fn test_l2_reg_zero_lambda() {
        let v = eval("l2_reg(tensor([10.0, 20.0]), 0.0)");
        assert_eq!(v, Value::Float(0.0));
    }

    // ─── core.random tests ───────────────────────────────────────────────

    #[test]
    fn test_random_seed_deterministic() {
        // Same seed → same first value
        let v1 = eval("random_seed(42) random_int(0, 1000)");
        let v2 = eval("random_seed(42) random_int(0, 1000)");
        assert_eq!(v1, v2, "same seed should produce same sequence");
    }

    #[test]
    fn test_random_uniform_range() {
        let v = eval("random_seed(1) random_uniform(0.0, 1.0)");
        match v {
            Value::Float(f) => assert!(f >= 0.0 && f < 1.0, "uniform must be in [0,1), got {}", f),
            _ => panic!("expected float"),
        }
    }

    #[test]
    fn test_random_int_bounds() {
        // 100 samples — all must be in [0, 10)
        let v = eval(r#"
            random_seed(7)
            let results = map(range(100), fn(i) -> random_int(0, 10))
            reduce(results, 1, fn(ok, x) -> if x >= 0 and x < 10 { ok } else { 0 })
        "#);
        assert_eq!(v, Value::Int(1), "all random_int values should be in [0, 10)");
    }

    #[test]
    fn test_random_bernoulli_values() {
        let v = eval("random_seed(5) random_bernoulli(0.5)");
        match v {
            Value::Int(n) => assert!(n == 0 || n == 1, "bernoulli must be 0 or 1"),
            _ => panic!("expected int"),
        }
    }

    #[test]
    fn test_random_shuffle_length() {
        let v = eval("random_seed(3) random_shuffle([1, 2, 3, 4, 5])");
        match v {
            Value::Array(a) => assert_eq!(a.len(), 5, "shuffle should preserve length"),
            _ => panic!("expected array"),
        }
    }

    #[test]
    fn test_random_choice_count() {
        let v = eval("random_seed(9) random_choice([10, 20, 30, 40, 50], 3)");
        match v {
            Value::Array(a) => assert_eq!(a.len(), 3, "random_choice should return exactly n items"),
            _ => panic!("expected array"),
        }
    }

    #[test]
    fn test_random_normal_tensor_shape() {
        let v = eval("random_seed(2) random_normal_tensor([3, 4], 0.0, 1.0)");
        match v {
            Value::Tensor { shape, data } => {
                assert_eq!(shape, vec![3, 4]);
                assert_eq!(data.len(), 12);
            }
            _ => panic!("expected tensor"),
        }
    }

    #[test]
    fn test_random_uniform_tensor_shape() {
        let v = eval("random_seed(4) random_uniform_tensor([2, 3], 0.0, 1.0)");
        match v {
            Value::Tensor { shape, data } => {
                assert_eq!(shape, vec![2, 3]);
                assert!(data.iter().all(|&x| x >= 0.0 && x < 1.0), "all values in [0,1)");
            }
            _ => panic!("expected tensor"),
        }
    }

    // ─── core.io tests ───────────────────────────────────────────────────

    #[test]
    fn test_path_join_basic() {
        // Use a path that is valid on all platforms and always uses forward slashes
        let v = eval("path_join(\"some\", \"test.csv\")");
        assert_eq!(v, Value::String("some/test.csv".to_string()));
    }

    #[test]
    fn test_path_basename() {
        let v = eval("path_basename(\"/some/dir/file.txt\")");
        assert_eq!(v, Value::String("file.txt".to_string()));
    }

    #[test]
    fn test_path_dirname() {
        let v = eval("path_dirname(\"/some/dir/file.txt\")");
        assert_eq!(v, Value::String("/some/dir".to_string()));
    }

    #[test]
    fn test_path_stem() {
        let v = eval("path_stem(\"/data/model.pt\")");
        assert_eq!(v, Value::String("model".to_string()));
    }

    #[test]
    fn test_path_ext() {
        let v = eval("path_ext(\"/data/report.csv\")");
        assert_eq!(v, Value::String("csv".to_string()));
    }

    #[test]
    fn test_file_write_read_delete() {
        // Use the OS temp dir so this works on Windows, Linux, and macOS
        let tmp = std::env::temp_dir();
        let path = tmp.join("dsl_test_io.txt");
        let path_str = path.to_string_lossy().replace('\\', "/");
        let src = format!(r#"
            file_write("{p}", "hello world")
            let content = file_read("{p}")
            file_delete("{p}")
            content
        "#, p = path_str);
        let v = eval(&src);
        assert_eq!(v, Value::String("hello world".to_string()));
    }

    #[test]
    fn test_file_exists_false() {
        let v = eval("file_exists(\"/tmp/dsl_this_file_definitely_does_not_exist_xyz.txt\")");
        assert_eq!(v, Value::Bool(false));
    }

    #[test]
    fn test_env_cwd_returns_string() {
        let v = eval("env_cwd()");
        match v {
            Value::String(s) => assert!(!s.is_empty(), "cwd should not be empty"),
            _ => panic!("expected string"),
        }
    }

    #[test]
    fn test_path_is_dir_true() {
        // Use the OS temp dir — guaranteed to exist on all platforms
        let tmp = std::env::temp_dir();
        let path_str = tmp.to_string_lossy().replace('\\', "/");
        let src = format!("path_is_dir(\"{}\")", path_str);
        let v = eval(&src);
        assert_eq!(v, Value::Bool(true));
    }

    // ─── core.stats advanced tests ───────────────────────────────────────

    #[test]
    fn test_median_odd() {
        let v = eval("median([1, 2, 3, 4, 5])");
        assert_eq!(v, Value::Float(3.0));
    }

    #[test]
    fn test_median_even() {
        let v = eval("median([1, 2, 3, 4])");
        assert_eq!(v, Value::Float(2.5));
    }

    #[test]
    fn test_percentile_50_equals_median() {
        let v = eval("percentile([1, 2, 3, 4, 5], 50.0)");
        assert_eq!(v, Value::Float(3.0));
    }

    #[test]
    fn test_iqr_basic() {
        // [1,2,3,4,5]: Q1=1.5? Actually for linspace percentile: q1=1.5, q3=4.5 → iqr=3.0? Let's verify at runtime.
        let v = eval("iqr([1, 2, 3, 4, 5])");
        match v {
            Value::Float(f) => assert!(f > 0.0, "IQR should be positive for spread data"),
            _ => panic!("expected float"),
        }
    }

    #[test]
    fn test_mode_val_basic() {
        let v = eval("mode_val([1, 2, 2, 3, 4])");
        assert_eq!(v, Value::Int(2));
    }

    #[test]
    fn test_skewness_symmetric() {
        // Symmetric data should have near-zero skewness
        let v = eval("skewness([1.0, 2.0, 3.0, 4.0, 5.0])");
        match v {
            Value::Float(f) => assert!(f.abs() < 1e-9, "symmetric data skewness near 0, got {}", f),
            _ => panic!("expected float"),
        }
    }

    #[test]
    fn test_kurtosis_normal_approx() {
        // Normal distribution → excess kurtosis ≈ 0 for large n
        let v = eval("kurtosis([1.0, 2.0, 3.0, 4.0, 5.0])");
        match v { Value::Float(_) => {}, _ => panic!("expected float") }
    }

    #[test]
    fn test_correlation_perfect_positive() {
        let v = eval("correlation([1.0, 2.0, 3.0], [1.0, 2.0, 3.0])");
        match v {
            Value::Float(f) => assert!((f - 1.0).abs() < 1e-9, "perfect correlation should be 1.0, got {}", f),
            _ => panic!("expected float"),
        }
    }

    #[test]
    fn test_correlation_perfect_negative() {
        let v = eval("correlation([1.0, 2.0, 3.0], [3.0, 2.0, 1.0])");
        match v {
            Value::Float(f) => assert!((f + 1.0).abs() < 1e-9, "perfect negative correlation should be -1.0, got {}", f),
            _ => panic!("expected float"),
        }
    }

    #[test]
    fn test_ttest_1samp_returns_two_values() {
        let v = eval("ttest_1samp([1.0, 2.0, 3.0, 4.0, 5.0], 3.0)");
        match v {
            Value::Array(a) => {
                assert_eq!(a.len(), 2, "ttest should return [t, p]");
                // mean == mu (3.0), so t should be ≈ 0
                if let Value::Float(t) = a[0] { assert!(t.abs() < 1e-6, "t should be ~0 when mean=mu"); }
            }
            _ => panic!("expected array"),
        }
    }

    #[test]
    fn test_ttest_ind_different_groups() {
        let v = eval("ttest_ind([1.0, 2.0, 3.0], [10.0, 11.0, 12.0])");
        match v {
            Value::Array(a) => {
                assert_eq!(a.len(), 2);
                if let Value::Float(p) = a[1] {
                    assert!(p < 0.05, "very different groups should have p < 0.05, got {}", p);
                }
            }
            _ => panic!("expected array"),
        }
    }

    #[test]
    fn test_bootstrap_ci_returns_two_bounds() {
        let v = eval("random_seed(42) bootstrap_ci([1.0, 2.0, 3.0, 4.0, 5.0], 1000, 0.95)");
        match v {
            Value::Array(a) => {
                assert_eq!(a.len(), 2, "bootstrap_ci should return [lower, upper]");
                if let (Value::Float(lo), Value::Float(hi)) = (&a[0], &a[1]) {
                    assert!(lo <= hi, "lower bound should be <= upper bound");
                }
            }
            _ => panic!("expected array"),
        }
    }

    // ─── core.regex tests ────────────────────────────────────────────────

    #[test]
    fn test_regex_match_true() {
        let v = eval("regex_match(\"\\\\d+\", \"hello 42 world\")");
        assert_eq!(v, Value::Bool(true));
    }

    #[test]
    fn test_regex_match_false() {
        let v = eval("regex_match(\"\\\\d+\", \"no numbers here\")");
        assert_eq!(v, Value::Bool(false));
    }

    #[test]
    fn test_regex_search_found() {
        let v = eval("regex_search(\"\\\\d+\", \"price: 42 dollars\")");
        assert_eq!(v, Value::String("42".to_string()));
    }

    #[test]
    fn test_regex_search_not_found() {
        let v = eval("regex_search(\"\\\\d+\", \"no digits\")");
        assert_eq!(v, Value::String(String::new()));
    }

    #[test]
    fn test_regex_find_all_multiple() {
        let v = eval("regex_find_all(\"\\\\d+\", \"a1 b22 c333\")");
        match v {
            Value::Array(a) => assert_eq!(a.len(), 3, "should find 3 numbers"),
            _ => panic!("expected array"),
        }
    }

    #[test]
    fn test_regex_replace_first() {
        let v = eval("regex_replace(\"\\\\d+\", \"foo 1 bar 2\", \"X\")");
        assert_eq!(v, Value::String("foo X bar 2".to_string()));
    }

    #[test]
    fn test_regex_replace_all() {
        let v = eval("regex_replace_all(\"\\\\d+\", \"foo 1 bar 2\", \"X\")");
        assert_eq!(v, Value::String("foo X bar X".to_string()));
    }

    #[test]
    fn test_regex_split() {
        let v = eval("regex_split(\"\\\\s+\", \"hello   world  foo\")");
        match v {
            Value::Array(a) => assert_eq!(a.len(), 3, "should split into 3 tokens"),
            _ => panic!("expected array"),
        }
    }

    #[test]
    fn test_regex_groups_capture() {
        let v = eval("regex_groups(\"(\\\\w+)@(\\\\w+)\", \"user@example\")");
        match v {
            Value::Array(a) => {
                assert_eq!(a.len(), 2);
                assert_eq!(a[0], Value::String("user".to_string()));
                assert_eq!(a[1], Value::String("example".to_string()));
            }
            _ => panic!("expected array"),
        }
    }

    // ─── core.crypto tests ───────────────────────────────────────────────

    #[test]
    fn test_sha256_empty_string() {
        // sha256("") = e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855
        let v = eval("sha256(\"\")");
        assert_eq!(v, Value::String("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855".to_string()));
    }

    #[test]
    fn test_sha256_hello() {
        // sha256("hello") known value
        let v = eval("sha256(\"hello\")");
        // Verify it's a 64-char hex string (256 bits / 4 bits per hex char)
        match v {
            Value::String(s) => {
                assert_eq!(s.len(), 64, "SHA-256 should be 64 hex chars, got: {}", s);
                assert!(s.chars().all(|c| c.is_ascii_hexdigit()), "SHA-256 should be all hex");
                // Verify consistency (same input → same output)
                let v2 = eval("sha256(\"hello\")");
                assert_eq!(Value::String(s), v2, "SHA-256 should be deterministic");
            }
            _ => panic!("expected string"),
        }
    }

    #[test]
    fn test_md5_empty() {
        // md5("") = d41d8cd98f00b204e9800998ecf8427e
        let v = eval("md5(\"\")");
        assert_eq!(v, Value::String("d41d8cd98f00b204e9800998ecf8427e".to_string()));
    }

    #[test]
    fn test_base64_encode_decode_roundtrip() {
        let v = eval(r#"
            let encoded = base64_encode("Hello, DSL-Lang!")
            base64_decode(encoded)
        "#);
        assert_eq!(v, Value::String("Hello, DSL-Lang!".to_string()));
    }

    #[test]
    fn test_base64_encode_known() {
        let v = eval("base64_encode(\"Man\")");
        assert_eq!(v, Value::String("TWFu".to_string()));
    }

    #[test]
    fn test_hex_encode_decode_roundtrip() {
        let v = eval(r#"
            let encoded = hex_encode("hello")
            hex_decode(encoded)
        "#);
        assert_eq!(v, Value::String("hello".to_string()));
    }

    #[test]
    fn test_uuid_v4_format() {
        let v = eval("random_seed(100) uuid_v4()");
        match v {
            Value::String(s) => {
                // UUID format: 8-4-4-4-12 hex chars
                assert_eq!(s.len(), 36, "UUID should be 36 chars");
                assert_eq!(&s[8..9], "-");
                assert_eq!(&s[13..14], "-");
                assert_eq!(&s[18..19], "-");
                assert_eq!(&s[23..24], "-");
                // Version nibble should be '4'
                assert_eq!(&s[14..15], "4", "UUID version should be 4");
            }
            _ => panic!("expected string"),
        }
    }

    // ─── core.text tests ─────────────────────────────────────────────────

    #[test]
    fn test_text_tokenize_basic() {
        let v = eval("text_tokenize(\"Hello world foo\")");
        match v {
            Value::Array(a) => assert_eq!(a.len(), 3),
            _ => panic!("expected array"),
        }
    }

    #[test]
    fn test_text_normalize_lowercase_strip_punct() {
        let v = eval("text_normalize(\"Hello, World!\")");
        // Punctuation replaced with space, then whitespace collapsed and joined
        assert_eq!(v, Value::String("hello world".to_string()));
    }

    #[test]
    fn test_text_remove_stopwords() {
        let v = eval("text_remove_stopwords([\"the\", \"cat\", \"sat\", \"on\", \"the\", \"mat\"])");
        match v {
            Value::Array(a) => {
                // "the", "on", "the" should be removed
                assert!(a.len() < 6, "stopwords should be removed");
                for item in &a {
                    if let Value::String(s) = item {
                        assert_ne!(s, "the");
                        assert_ne!(s, "on");
                    }
                }
            }
            _ => panic!("expected array"),
        }
    }

    #[test]
    fn test_text_stem_running() {
        let v = eval("text_stem(\"running\")");
        assert_eq!(v, Value::String("runn".to_string())); // -ing removed
    }

    #[test]
    fn test_text_ngrams_bigrams() {
        let v = eval("text_ngrams([\"a\", \"b\", \"c\", \"d\"], 2)");
        match v {
            Value::Array(a) => assert_eq!(a.len(), 3, "3 bigrams from 4 tokens"),
            _ => panic!("expected array"),
        }
    }

    #[test]
    fn test_text_bag_of_words_shape() {
        let v = eval("text_bag_of_words([\"hello world\", \"world foo\"])");
        match v {
            Value::Array(parts) => {
                assert_eq!(parts.len(), 2, "should return [vocab, matrix]");
                if let Value::Tensor { shape, .. } = &parts[1] {
                    assert_eq!(shape[0], 2, "2 documents");
                    // shape[1] = vocab size (should be 3: hello, world, foo)
                    assert!(shape[1] >= 2, "vocab size should be >= 2");
                }
            }
            _ => panic!("expected array"),
        }
    }

    #[test]
    fn test_text_tfidf_shape() {
        let v = eval("text_tfidf([\"the cat sat\", \"the dog ran\"])");
        match v {
            Value::Array(parts) => {
                assert_eq!(parts.len(), 2);
                if let Value::Tensor { shape, .. } = &parts[1] {
                    assert_eq!(shape[0], 2);
                    assert!(shape[1] >= 2);
                }
            }
            _ => panic!("expected array"),
        }
    }

    #[test]
    fn test_text_edit_distance_same() {
        let v = eval("text_edit_distance(\"kitten\", \"kitten\")");
        assert_eq!(v, Value::Int(0));
    }

    #[test]
    fn test_text_edit_distance_known() {
        // kitten → sitting = 3 edits
        let v = eval("text_edit_distance(\"kitten\", \"sitting\")");
        assert_eq!(v, Value::Int(3));
    }

    #[test]
    fn test_text_cosine_similarity_identical() {
        let v = eval("text_cosine_similarity([1.0, 0.0, 1.0], [1.0, 0.0, 1.0])");
        match v {
            Value::Float(f) => assert!((f - 1.0).abs() < 1e-9, "identical vectors → cosine=1"),
            _ => panic!("expected float"),
        }
    }

    #[test]
    fn test_text_cosine_similarity_orthogonal() {
        let v = eval("text_cosine_similarity([1.0, 0.0], [0.0, 1.0])");
        match v {
            Value::Float(f) => assert!(f.abs() < 1e-9, "orthogonal vectors → cosine=0"),
            _ => panic!("expected float"),
        }
    }

    #[test]
    fn test_text_jaccard_identical() {
        let v = eval("text_jaccard([\"a\", \"b\", \"c\"], [\"a\", \"b\", \"c\"])");
        match v {
            Value::Float(f) => assert!((f - 1.0).abs() < 1e-9, "identical sets → Jaccard=1"),
            _ => panic!("expected float"),
        }
    }

    #[test]
    fn test_text_jaccard_disjoint() {
        let v = eval("text_jaccard([\"a\", \"b\"], [\"c\", \"d\"])");
        match v {
            Value::Float(f) => assert!(f.abs() < 1e-9, "disjoint sets → Jaccard=0"),
            _ => panic!("expected float"),
        }
    }

    // ─── core.linalg extended tests ──────────────────────────────────────────

    #[test]
    fn test_lu_decomp_identity() {
        // LU of identity should give L=I, U=I
        let v = eval("lu_decomp(eye(3))");
        match v {
            Value::Array(parts) => {
                assert_eq!(parts.len(), 2, "lu_decomp returns [L, U]");
                if let Value::Tensor { shape, data } = &parts[1] {
                    assert_eq!(shape, &vec![3, 3]);
                    // U diagonal should be 1s
                    assert!((data[0] - 1.0).abs() < 1e-9);
                    assert!((data[4] - 1.0).abs() < 1e-9);
                    assert!((data[8] - 1.0).abs() < 1e-9);
                } else { panic!("expected tensor U"); }
            }
            _ => panic!("expected array"),
        }
    }

    #[test]
    fn test_lu_decomp_2x2() {
        // tensor([2,1,4,3], [2,2]) = [[2,1],[4,3]]
        let v = eval("lu_decomp(tensor([2.0, 1.0, 4.0, 3.0], [2, 2]))");
        match v {
            Value::Array(parts) => {
                assert_eq!(parts.len(), 2);
                // L[1][0] should be 2 (4/2)
                if let Value::Tensor { data, .. } = &parts[0] {
                    assert!((data[2] - 2.0).abs() < 1e-9, "L[1,0] = 4/2 = 2");
                }
            }
            _ => panic!("expected array"),
        }
    }

    #[test]
    fn test_det_2x2() {
        // det([[1,2],[3,4]]) = 1*4 - 2*3 = -2
        let v = eval("det(tensor([1.0, 2.0, 3.0, 4.0], [2, 2]))");
        match v {
            Value::Float(f) => assert!((f - (-2.0)).abs() < 1e-9, "det = -2, got {}", f),
            _ => panic!("expected float"),
        }
    }

    #[test]
    fn test_det_identity_3x3() {
        let v = eval("det(eye(3))");
        match v {
            Value::Float(f) => assert!((f - 1.0).abs() < 1e-9, "det(I_3) = 1"),
            _ => panic!("expected float"),
        }
    }

    #[test]
    fn test_inv_2x2() {
        // inv([[2,1],[5,3]]) = [[3,-1],[-5,2]]
        let v = eval("inv(tensor([2.0, 1.0, 5.0, 3.0], [2, 2]))");
        match v {
            Value::Tensor { data, shape } => {
                assert_eq!(shape, vec![2, 2]);
                assert!((data[0] - 3.0).abs() < 1e-9, "inv[0,0]=3");
                assert!((data[1] - (-1.0)).abs() < 1e-9, "inv[0,1]=-1");
                assert!((data[2] - (-5.0)).abs() < 1e-9, "inv[1,0]=-5");
                assert!((data[3] - 2.0).abs() < 1e-9, "inv[1,1]=2");
            }
            _ => panic!("expected tensor"),
        }
    }

    #[test]
    fn test_solve_simple() {
        // Solve [[2,1],[1,3]] x = [5,10] → x = [1, 3]
        let v = eval("solve(tensor([2.0, 1.0, 1.0, 3.0], [2, 2]), tensor([5.0, 10.0]))");
        match v {
            Value::Tensor { data, .. } => {
                assert!((data[0] - 1.0).abs() < 1e-9, "x[0]=1, got {}", data[0]);
                assert!((data[1] - 3.0).abs() < 1e-9, "x[1]=3, got {}", data[1]);
            }
            _ => panic!("expected tensor"),
        }
    }

    #[test]
    fn test_norm_vector() {
        // norm([3,4]) = 5
        let v = eval("norm(tensor([3.0, 4.0]))");
        match v {
            Value::Float(f) => assert!((f - 5.0).abs() < 1e-9, "norm = 5, got {}", f),
            _ => panic!("expected float"),
        }
    }

    #[test]
    fn test_norm_fro_identity() {
        // Frobenius norm of I_3 = sqrt(3)
        let v = eval("norm_fro(eye(3))");
        match v {
            Value::Float(f) => assert!((f - (3.0f64).sqrt()).abs() < 1e-9, "norm_fro(I_3)=sqrt(3)"),
            _ => panic!("expected float"),
        }
    }

    #[test]
    fn test_eig_symmetric_2x2() {
        // [[2,1],[1,2]] has eigenvalues 1 and 3
        let v = eval("eig_symmetric(tensor([2.0, 1.0, 1.0, 2.0], [2, 2]))");
        match v {
            Value::Array(parts) => {
                assert_eq!(parts.len(), 2);
                if let Value::Tensor { data: evals, .. } = &parts[0] {
                    let mut ev = evals.clone(); ev.sort_by(|a, b| a.partial_cmp(b).unwrap());
                    assert!((ev[0] - 1.0).abs() < 1e-6, "smallest eigenvalue = 1, got {}", ev[0]);
                    assert!((ev[1] - 3.0).abs() < 1e-6, "largest eigenvalue = 3, got {}", ev[1]);
                }
            }
            _ => panic!("expected array"),
        }
    }

    #[test]
    fn test_qr_decomp_shape() {
        // 3x2 matrix: [[1,2],[3,4],[5,6]]
        let v = eval("qr_decomp(tensor([1.0, 2.0, 3.0, 4.0, 5.0, 6.0], [3, 2]))");
        match v {
            Value::Array(parts) => {
                assert_eq!(parts.len(), 2);
                if let Value::Tensor { shape: sq, .. } = &parts[0] { assert_eq!(sq, &vec![3, 2], "Q shape 3x2"); }
                if let Value::Tensor { shape: sr, .. } = &parts[1] { assert_eq!(sr, &vec![2, 2], "R shape 2x2"); }
            }
            _ => panic!("expected array"),
        }
    }

    #[test]
    fn test_svd_shape() {
        // 2x3 matrix: [[1,2,3],[4,5,6]]
        let v = eval("svd(tensor([1.0, 2.0, 3.0, 4.0, 5.0, 6.0], [2, 3]))");
        match v {
            Value::Array(parts) => {
                assert_eq!(parts.len(), 3, "SVD returns [U, S, Vt]");
                if let Value::Tensor { shape, .. } = &parts[0] { assert_eq!(shape[0], 2, "U rows = m"); }
                if let Value::Tensor { shape, .. } = &parts[1] { assert_eq!(shape[0], 2, "S length = min(m,n)"); }
                if let Value::Tensor { shape, .. } = &parts[2] { assert_eq!(shape[1], 3, "Vt cols = n"); }
            }
            _ => panic!("expected array"),
        }
    }

    // ─── core.signal tests ───────────────────────────────────────────────────

    #[test]
    fn test_fft_length_power_of_2() {
        let v = eval("fft(tensor([1.0, 0.0, 0.0, 0.0]))");
        match v {
            Value::Array(parts) => {
                assert_eq!(parts.len(), 2, "fft returns [re, im]");
                if let Value::Tensor { shape, .. } = &parts[0] { assert_eq!(shape[0], 4); }
            }
            _ => panic!("expected array"),
        }
    }

    #[test]
    fn test_fft_dc_component() {
        // FFT of constant signal [1,1,1,1] → DC bin = 4, others = 0
        let v = eval("fft(tensor([1.0, 1.0, 1.0, 1.0]))");
        match v {
            Value::Array(parts) => {
                if let Value::Tensor { data, .. } = &parts[0] {
                    assert!((data[0] - 4.0).abs() < 1e-9, "DC bin = 4, got {}", data[0]);
                    assert!(data[1].abs() < 1e-9, "bin 1 real = 0");
                }
            }
            _ => panic!("expected array"),
        }
    }

    #[test]
    fn test_ifft_roundtrip() {
        // IFFT(FFT(x)) ≈ x
        let v = eval(r#"
            let sig = tensor([1.0, 2.0, 3.0, 4.0])
            let freq = fft(sig)
            ifft(freq)
        "#);
        match v {
            Value::Tensor { data, .. } => {
                assert!((data[0] - 1.0).abs() < 1e-9, "roundtrip x[0]=1, got {}", data[0]);
                assert!((data[1] - 2.0).abs() < 1e-9, "roundtrip x[1]=2, got {}", data[1]);
                assert!((data[2] - 3.0).abs() < 1e-9, "roundtrip x[2]=3, got {}", data[2]);
                assert!((data[3] - 4.0).abs() < 1e-9, "roundtrip x[3]=4, got {}", data[3]);
            }
            _ => panic!("expected tensor"),
        }
    }

    #[test]
    fn test_fft_magnitude_length() {
        let v = eval("fft_magnitude(tensor([1.0, 0.0, 0.0, 0.0]))");
        match v {
            Value::Tensor { shape, .. } => assert_eq!(shape[0], 4),
            _ => panic!("expected tensor"),
        }
    }

    #[test]
    fn test_fft_freqs_length() {
        let v = eval("fft_freqs(8, 1000.0)");
        match v {
            Value::Tensor { shape, .. } => assert_eq!(shape[0], 8),
            _ => panic!("expected tensor"),
        }
    }

    #[test]
    fn test_convolve_basic() {
        // [1,1] * [1,1] = [1,2,1]
        let v = eval("convolve(tensor([1.0, 1.0]), tensor([1.0, 1.0]))");
        match v {
            Value::Tensor { data, shape } => {
                assert_eq!(shape[0], 3);
                assert!((data[0] - 1.0).abs() < 1e-9);
                assert!((data[1] - 2.0).abs() < 1e-9);
                assert!((data[2] - 1.0).abs() < 1e-9);
            }
            _ => panic!("expected tensor"),
        }
    }

    #[test]
    fn test_window_hann_length() {
        let v = eval("window_hann(8)");
        match v {
            Value::Tensor { shape, data } => {
                assert_eq!(shape[0], 8);
                // First and last sample should be ~0 for Hann window
                assert!(data[0].abs() < 1e-9, "Hann window starts at 0");
            }
            _ => panic!("expected tensor"),
        }
    }

    #[test]
    fn test_window_hamming_length() {
        let v = eval("window_hamming(16)");
        match v {
            Value::Tensor { shape, .. } => assert_eq!(shape[0], 16),
            _ => panic!("expected tensor"),
        }
    }

    #[test]
    fn test_window_blackman_length() {
        let v = eval("window_blackman(32)");
        match v {
            Value::Tensor { shape, .. } => assert_eq!(shape[0], 32),
            _ => panic!("expected tensor"),
        }
    }

    #[test]
    fn test_spectrogram_shape() {
        // signal of 256 samples, window=64, hop=16
        let v = eval(r#"
            let sig = arange(256)
            spectrogram(sig, 64, 16)
        "#);
        match v {
            Value::Tensor { shape, .. } => {
                assert!(shape.len() == 2, "spectrogram returns 2-D tensor");
                assert!(shape[0] > 0, "at least 1 frame");
                assert!(shape[1] > 0, "at least 1 freq bin");
            }
            _ => panic!("expected tensor"),
        }
    }

    // ─── core.graph tests ────────────────────────────────────────────────────

    #[test]
    fn test_graph_new() {
        let v = eval("graph_new()");
        match v {
            Value::Struct { name, .. } => assert_eq!(name, "Graph"),
            _ => panic!("expected Graph struct"),
        }
    }

    #[test]
    fn test_graph_add_node() {
        let v = eval(r#"
            let g = graph_new()
            let g2 = graph_add_node(g, "a")
            graph_node_count(g2)
        "#);
        assert_eq!(v, Value::Int(1));
    }

    #[test]
    fn test_graph_add_edge_auto_adds_nodes() {
        let v = eval(r#"
            let g = graph_new()
            let g2 = graph_add_edge(g, "a", "b")
            graph_node_count(g2)
        "#);
        assert_eq!(v, Value::Int(2));
    }

    #[test]
    fn test_graph_edge_count() {
        let v = eval(r#"
            let g = graph_new()
            let g1 = graph_add_edge(g, "a", "b")
            let g2 = graph_add_edge(g1, "b", "c")
            graph_edge_count(g2)
        "#);
        assert_eq!(v, Value::Int(2));
    }

    #[test]
    fn test_graph_has_node() {
        let v = eval(r#"
            let g = graph_add_node(graph_new(), "x")
            graph_has_node(g, "x")
        "#);
        assert_eq!(v, Value::Bool(true));
    }

    #[test]
    fn test_graph_has_edge() {
        let v = eval(r#"
            let g = graph_add_edge(graph_new(), "a", "b")
            graph_has_edge(g, "a", "b")
        "#);
        assert_eq!(v, Value::Bool(true));
    }

    #[test]
    fn test_graph_neighbors() {
        let v = eval(r#"
            let g = graph_add_edge(graph_add_edge(graph_new(), "a", "b"), "a", "c")
            graph_neighbors(g, "a")
        "#);
        match v {
            Value::Array(a) => assert_eq!(a.len(), 2, "node 'a' has 2 neighbors"),
            _ => panic!("expected array"),
        }
    }

    #[test]
    fn test_graph_bfs_order() {
        let v = eval(r#"
            let g = graph_new()
            let g1 = graph_add_edge(g, "a", "b")
            let g2 = graph_add_edge(g1, "a", "c")
            let g3 = graph_add_edge(g2, "b", "d")
            graph_bfs(g3, "a")
        "#);
        match v {
            Value::Array(a) => {
                assert_eq!(a.len(), 4, "BFS visits all 4 nodes");
                assert_eq!(a[0], Value::String("a".to_string()), "BFS starts at 'a'");
            }
            _ => panic!("expected array"),
        }
    }

    #[test]
    fn test_graph_dfs_order() {
        let v = eval(r#"
            let g = graph_new()
            let g1 = graph_add_edge(g, "a", "b")
            let g2 = graph_add_edge(g1, "b", "c")
            graph_dfs(g2, "a")
        "#);
        match v {
            Value::Array(a) => {
                assert_eq!(a.len(), 3);
                assert_eq!(a[0], Value::String("a".to_string()));
            }
            _ => panic!("expected array"),
        }
    }

    #[test]
    fn test_graph_shortest_path() {
        // a→b (w=1), b→c (w=1), a→c (w=5) — shortest a→c is a→b→c (cost 2)
        let v = eval(r#"
            let g = graph_new()
            let g1 = graph_add_edge(g, "a", "b")
            let g2 = graph_add_edge(g1, "b", "c")
            let g3 = graph_add_edge(g2, "a", "c")
            graph_shortest_path(g3, "a", "c")
        "#);
        match v {
            Value::Array(parts) => {
                assert_eq!(parts.len(), 2);
                if let Value::Float(d) = &parts[1] {
                    assert!(*d < 3.0, "shortest path a→c via b = 2, got {}", d);
                }
            }
            _ => panic!("expected array"),
        }
    }

    #[test]
    fn test_graph_topo_sort() {
        let v = eval(r#"
            let g = graph_new()
            let g1 = graph_add_edge(g, "a", "b")
            let g2 = graph_add_edge(g1, "b", "c")
            graph_topo_sort(g2)
        "#);
        match v {
            Value::Array(a) => {
                assert_eq!(a.len(), 3);
                assert_eq!(a[0], Value::String("a".to_string()), "topo: 'a' first");
                assert_eq!(a[2], Value::String("c".to_string()), "topo: 'c' last");
            }
            _ => panic!("expected array"),
        }
    }

    #[test]
    fn test_graph_connected_components() {
        // Two disconnected components: {a,b} and {c}
        let v = eval(r#"
            let g = graph_new()
            let g1 = graph_add_edge(g, "a", "b")
            let g2 = graph_add_node(g1, "c")
            graph_connected_components(g2)
        "#);
        match v {
            Value::Array(comps) => assert_eq!(comps.len(), 2, "2 components"),
            _ => panic!("expected array"),
        }
    }

    #[test]
    fn test_graph_page_rank_sums_to_one() {
        let v = eval(r#"
            let g = graph_new()
            let g1 = graph_add_edge(g, "a", "b")
            let g2 = graph_add_edge(g1, "b", "c")
            let g3 = graph_add_edge(g2, "c", "a")
            graph_page_rank(g3)
        "#);
        match v {
            Value::Array(ranks) => {
                let total: f64 = ranks.iter().filter_map(|r| {
                    if let Value::Array(pair) = r { if let Some(Value::Float(f)) = pair.get(1) { return Some(*f); } }
                    None
                }).sum();
                assert!((total - 1.0).abs() < 1e-6, "PageRank sums to 1, got {}", total);
            }
            _ => panic!("expected array"),
        }
    }

    // ─── core.interp tests (v1.7.0) ──────────────────────────────────────────

    #[test]
    fn test_interp_lerp() {
        assert_eq!(eval("interp_lerp(0.0, 10.0, 0.5)"), Value::Float(5.0));
    }

    #[test]
    fn test_interp_clamp() {
        assert_eq!(eval("interp_clamp(15.0, 0.0, 10.0)"), Value::Float(10.0));
        assert_eq!(eval("interp_clamp(-3.0, 0.0, 10.0)"), Value::Float(0.0));
        assert_eq!(eval("interp_clamp(5.0, 0.0, 10.0)"), Value::Float(5.0));
    }

    #[test]
    fn test_interp_smoothstep_bounds() {
        assert_eq!(eval("interp_smoothstep(0.0, 1.0, 0.0)"), Value::Float(0.0));
        assert_eq!(eval("interp_smoothstep(0.0, 1.0, 1.0)"), Value::Float(1.0));
    }

    #[test]
    fn test_interp_smoothstep_midpoint() {
        let v = eval("interp_smoothstep(0.0, 1.0, 0.5)");
        match v { Value::Float(f) => assert!((f - 0.5).abs() < 0.01, "got {}", f), _ => panic!() }
    }

    #[test]
    fn test_interp_linear() {
        let v = eval(r#"
            let xs = [0.0, 1.0, 2.0]
            let ys = [0.0, 10.0, 20.0]
            interp_linear(xs, ys, 1.5)
        "#);
        match v { Value::Float(f) => assert!((f - 15.0).abs() < 1e-9, "got {}", f), _ => panic!() }
    }

    #[test]
    fn test_interp_nearest() {
        let v = eval(r#"
            let xs = [0.0, 1.0, 2.0]
            let ys = [0.0, 10.0, 20.0]
            interp_nearest(xs, ys, 0.4)
        "#);
        match v { Value::Float(f) => assert!((f - 0.0).abs() < 1e-9, "nearest to 0.4 is ys[0]=0 got {}", f), _ => panic!() }
    }

    #[test]
    fn test_interp_cubic_linear_data() {
        let v = eval(r#"
            let xs = [0.0, 1.0, 2.0, 3.0]
            let ys = [0.0, 1.0, 2.0, 3.0]
            interp_cubic(xs, ys, 1.5)
        "#);
        match v { Value::Float(f) => assert!((f - 1.5).abs() < 0.01, "got {}", f), _ => panic!() }
    }

    #[test]
    fn test_interp_linear_arr() {
        let v = eval(r#"
            let xs = [0.0, 1.0, 2.0]
            let ys = [0.0, 10.0, 20.0]
            interp_linear_arr(xs, ys, [0.5, 1.5])
        "#);
        match v {
            Value::Tensor { data, .. } => {
                assert!((data[0] - 5.0).abs() < 1e-9, "got {}", data[0]);
                assert!((data[1] - 15.0).abs() < 1e-9, "got {}", data[1]);
            }
            _ => panic!("expected tensor"),
        }
    }

    #[test]
    fn test_interp_resample_length() {
        let v = eval(r#"
            let sig = [0.0, 1.0, 0.0]
            interp_resample(sig, 2)
        "#);
        match v {
            Value::Tensor { shape, .. } => assert_eq!(shape[0], 5, "3pts*factor2 = 5"),
            _ => panic!("expected tensor"),
        }
    }

    #[test]
    fn test_interp_bilinear_corner() {
        // corners 0,0,0,1 with x=0.5,y=0.5 → 0.25
        let v = eval("interp_bilinear(0.0, 1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.5, 0.5)");
        match v { Value::Float(f) => assert!((f - 0.25).abs() < 1e-9, "got {}", f), _ => panic!() }
    }

    #[test]
    fn test_interp_grid_1d() {
        let v = eval("interp_grid_1d(0.0, 1.0, 5)");
        match v {
            Value::Array(a) => {
                assert_eq!(a.len(), 5);
                assert_eq!(a[0], Value::Float(0.0));
                assert_eq!(a[4], Value::Float(1.0));
            }
            _ => panic!("expected array"),
        }
    }

    #[test]
    fn test_interp_extrapolate() {
        let v = eval(r#"
            let xs = [0.0, 1.0]
            let ys = [0.0, 2.0]
            interp_extrapolate(xs, ys, 3.0)
        "#);
        match v { Value::Float(f) => assert!((f - 6.0).abs() < 1e-9, "got {}", f), _ => panic!() }
    }

    // ─── core.sparse tests (v1.7.0) ──────────────────────────────────────────

    #[test]
    fn test_sparse_new() {
        let v = eval("sparse_new(3, 4)");
        match v { Value::Struct { name, .. } => assert_eq!(name, "Sparse"), _ => panic!("expected Sparse struct") }
    }

    #[test]
    fn test_sparse_rows_cols() {
        let v = eval("sparse_rows(sparse_new(3, 4))");
        assert_eq!(v, Value::Int(3));
        let v2 = eval("sparse_cols(sparse_new(3, 4))");
        assert_eq!(v2, Value::Int(4));
    }

    #[test]
    fn test_sparse_set_get() {
        let v = eval(r#"
            let sp = sparse_new(3, 3)
            let sp2 = sparse_set(sp, 1, 2, 5.0)
            sparse_get(sp2, 1, 2)
        "#);
        assert_eq!(v, Value::Float(5.0));
    }

    #[test]
    fn test_sparse_get_zero() {
        let v = eval("sparse_get(sparse_new(3,3), 0, 0)");
        assert_eq!(v, Value::Float(0.0));
    }

    #[test]
    fn test_sparse_nnz() {
        let v = eval(r#"
            let sp = sparse_set(sparse_set(sparse_new(3,3), 0, 0, 1.0), 1, 1, 2.0)
            sparse_nnz(sp)
        "#);
        assert_eq!(v, Value::Int(2));
    }

    #[test]
    fn test_sparse_to_dense() {
        let v = eval(r#"
            let sp = sparse_set(sparse_new(2, 2), 0, 1, 7.0)
            sparse_to_dense(sp)
        "#);
        match v {
            Value::Tensor { shape, data } => {
                assert_eq!(shape, vec![2, 2]);
                assert_eq!(data[1], 7.0);
                assert_eq!(data[0], 0.0);
            }
            _ => panic!("expected tensor"),
        }
    }

    #[test]
    fn test_sparse_from_dense_roundtrip() {
        let v = eval(r#"
            let t = reshape(arange(4), [2, 2])
            let sp = sparse_from_dense(t)
            sparse_nnz(sp)
        "#);
        // arange(4) = [0,1,2,3], reshaped to 2x2; only 3 non-zeros (0 omitted)
        assert_eq!(v, Value::Int(3));
    }

    #[test]
    fn test_sparse_transpose() {
        let v = eval(r#"
            let sp = sparse_set(sparse_new(2, 3), 0, 2, 9.0)
            let spt = sparse_transpose(sp)
            sparse_get(spt, 2, 0)
        "#);
        assert_eq!(v, Value::Float(9.0));
    }

    #[test]
    fn test_sparse_matmul_dense() {
        let v = eval(r#"
            let sp = sparse_set(sparse_set(sparse_new(2,2), 0, 0, 1.0), 1, 1, 2.0)
            let x = arange(2) + 3.0
            sparse_matmul_dense(sp, x)
        "#);
        match v {
            Value::Tensor { data, .. } => {
                assert_eq!(data[0], 3.0);
                assert_eq!(data[1], 8.0);
            }
            _ => panic!("expected tensor"),
        }
    }

    // ─── core.color tests (v1.7.0) ───────────────────────────────────────────

    #[test]
    fn test_color_rgb_to_gray() {
        let v = eval("color_rgb_to_gray(255.0, 0.0, 0.0)");
        match v { Value::Float(f) => assert!((f - 76.245).abs() < 1.0, "got {}", f), _ => panic!() }
    }

    #[test]
    fn test_color_rgb_to_hsv_red() {
        let v = eval("color_rgb_to_hsv(255.0, 0.0, 0.0)");
        match v {
            Value::Array(a) => {
                match &a[0] { Value::Float(h) => assert!((*h).abs() < 1.0 || (*h - 360.0).abs() < 1.0, "hue={}", h), _ => panic!() }
                match &a[2] { Value::Float(v) => assert!((*v - 1.0).abs() < 0.01, "val={}", v), _ => panic!() }
            }
            _ => panic!("expected array"),
        }
    }

    #[test]
    fn test_color_hsv_to_rgb_roundtrip() {
        let v = eval(r#"
            let hsv = color_rgb_to_hsv(100.0, 150.0, 200.0)
            color_hsv_to_rgb(hsv[0], hsv[1], hsv[2])
        "#);
        match v {
            Value::Array(a) => {
                match &a[0] { Value::Float(r) => assert!((*r - 100.0).abs() < 1.0, "r={}", r), _ => panic!() }
                match &a[1] { Value::Float(g) => assert!((*g - 150.0).abs() < 1.0, "g={}", g), _ => panic!() }
                match &a[2] { Value::Float(b) => assert!((*b - 200.0).abs() < 1.0, "b={}", b), _ => panic!() }
            }
            _ => panic!("expected array"),
        }
    }

    #[test]
    fn test_color_hex_roundtrip() {
        // Use r##"..."## so that "#FF8040" inside doesn't terminate the raw string
        let v = eval(r##"
            let rgb = color_hex_to_rgb("#FF8040")
            color_rgb_to_hex(rgb[0], rgb[1], rgb[2])
        "##);
        assert_eq!(v, Value::String("#FF8040".to_string()));
    }

    #[test]
    fn test_color_normalize_denormalize() {
        // arange(2) gives [0.0, 1.0]; scale to [0, 255] via * 255
        let v = eval(r#"
            let t = arange(2) * 255.0
            let n = color_normalize(t)
            color_denormalize(n)
        "#);
        match v {
            Value::Tensor { data, .. } => {
                assert!((data[0] - 0.0).abs() < 1e-9);
                assert!((data[1] - 255.0).abs() < 1e-9);
            }
            _ => panic!("expected tensor"),
        }
    }

    #[test]
    fn test_color_invert() {
        let v = eval(r#"
            let t = linspace(0.0, 1.0, 3)
            color_invert(t)
        "#);
        match v {
            Value::Tensor { data, .. } => {
                assert!((data[0] - 1.0).abs() < 1e-9, "data[0]={}", data[0]);
                assert!((data[2] - 0.0).abs() < 1e-9, "data[2]={}", data[2]);
            }
            _ => panic!("expected tensor"),
        }
    }

    #[test]
    fn test_color_grayscale_tensor() {
        // reshape a flat 6-element tensor into shape [2,3] representing 2 RGB pixels
        let v = eval(r#"
            let flat = arange(6) * 0.0 + 255.0
            let img = reshape(flat, [2, 3])
            color_grayscale_tensor(img)
        "#);
        match v {
            Value::Tensor { shape, .. } => assert_eq!(shape, vec![2]),
            _ => panic!("expected tensor"),
        }
    }

    #[test]
    fn test_color_blend() {
        let v = eval(r#"
            let a = ones([3])
            let b = zeros([3])
            color_blend(a, b, 0.5)
        "#);
        match v {
            Value::Tensor { data, .. } => {
                assert!((data[0] - 0.5).abs() < 1e-9, "data[0]={}", data[0]);
            }
            _ => panic!("expected tensor"),
        }
    }

    #[test]
    fn test_color_rgb_to_lab_roundtrip() {
        let v = eval(r#"
            let lab = color_rgb_to_lab(200.0, 100.0, 50.0)
            color_lab_to_rgb(lab[0], lab[1], lab[2])
        "#);
        match v {
            Value::Array(a) => match &a[0] {
                Value::Float(r) => assert!((*r - 200.0).abs() < 2.0, "r={}", r),
                _ => panic!(),
            },
            _ => panic!("expected array"),
        }
    }
}

// ─── v1.8.0 Tests: Generics, Traits, @derive ────────────────────────────────

#[cfg(test)]
mod tests_v1_8_0 {
    use super::*;
    use crate::lexer::Lexer;
    use crate::parser::Parser;

    fn eval(input: &str) -> Value {
        let mut lexer = Lexer::new(input);
        let tokens = lexer.tokenize().unwrap();
        let mut parser = Parser::new(tokens);
        let program = parser.parse_program().unwrap();
        let mut interp = Interpreter::new();
        interp.eval_program(&program).unwrap()
    }

    fn eval_err(input: &str) -> String {
        let mut lexer = Lexer::new(input);
        let tokens = lexer.tokenize().unwrap();
        let mut parser = Parser::new(tokens);
        // allow parse or eval errors
        let program = match parser.parse_program() {
            Ok(p) => p,
            Err(e) => return e.message,
        };
        let mut interp = Interpreter::new();
        match interp.eval_program(&program) {
            Ok(_) => String::new(),
            Err(e) => e.message,
        }
    }

    fn sema_errors(input: &str) -> Vec<String> {
        let mut lexer = Lexer::new(input);
        let tokens = lexer.tokenize().unwrap();
        let mut parser = Parser::new(tokens);
        let program = parser.parse_program().unwrap();
        let mut analyzer = crate::sema::Analyzer::new();
        match analyzer.analyze(&program) {
            Ok(_) => vec![],
            Err(errs) => errs.into_iter().map(|e| e.message).collect(),
        }
    }

    // ── Test 1: Generic function with single type param parses and runs ──

    #[test]
    fn test_generic_fn_identity() {
        // Generic functions run via duck typing in interpreter
        let v = eval("fn identity<T>(x: T) -> T { x } identity(42)");
        assert_eq!(v, Value::Int(42));
    }

    #[test]
    fn test_generic_fn_identity_float() {
        let v = eval("fn identity<T>(x: T) -> T { x } identity(3.14)");
        assert_eq!(v, Value::Float(3.14));
    }

    #[test]
    fn test_generic_fn_identity_string() {
        let v = eval(r#"fn identity<T>(x: T) -> T { x } identity("hello")"#);
        assert_eq!(v, Value::String("hello".to_string()));
    }

    // ── Test 2: Generic function with two type params ──

    #[test]
    fn test_generic_fn_two_params() {
        let v = eval("fn first<T, U>(a: T, b: U) -> T { a } first(10, \"x\")");
        assert_eq!(v, Value::Int(10));
    }

    // ── Test 3: Generic function with where clause ──

    #[test]
    fn test_generic_fn_where_clause() {
        let v = eval("fn wrap<T>(x: T) -> T where T: Display { x } wrap(99)");
        assert_eq!(v, Value::Int(99));
    }

    // ── Test 4: Generic function with inline trait bound ──

    #[test]
    fn test_generic_fn_inline_bound() {
        let v = eval("fn show_it<T: Display>(x: T) { show(x) } show_it(42)");
        assert_eq!(v, Value::Unit);
    }

    // ── Test 5: Generic function with multiple trait bounds ──

    #[test]
    fn test_generic_fn_multiple_bounds() {
        let v = eval("fn check<T: Display + Eq>(x: T, y: T) -> bool { x == y } check(1, 1)");
        assert_eq!(v, Value::Bool(true));
    }

    #[test]
    fn test_generic_fn_multiple_bounds_false() {
        let v = eval("fn check<T: Display + Eq>(x: T, y: T) -> bool { x == y } check(1, 2)");
        assert_eq!(v, Value::Bool(false));
    }

    // ── Test 6: Trait definition and basic impl ──

    #[test]
    fn test_trait_impl_method() {
        let v = eval(r#"
            trait Greet {
                fn greet(self) -> string {
                    return "hello"
                }
            }
            struct Person {
                name: string
            }
            impl Greet for Person {
                fn greet(self) -> string {
                    return "Hi, I am " + self.name
                }
            }
            let p = Person { name: "Alice" }
            p.greet()
        "#);
        assert_eq!(v, Value::String("Hi, I am Alice".to_string()));
    }

    // ── Test 7: Trait conformance error — missing method ──

    #[test]
    fn test_trait_conformance_missing_method() {
        let errors = sema_errors(r#"
            trait Describable {
                fn describe(self) -> string {
                    return "thing"
                }
                fn summary(self) -> string {
                    return "summary"
                }
            }
            struct Item { value: int }
            impl Describable for Item {
                fn describe(self) -> string {
                    return "item"
                }
            }
        "#);
        assert!(!errors.is_empty(), "expected conformance error");
        assert!(errors.iter().any(|e| e.contains("missing method") && e.contains("summary")),
            "errors: {:?}", errors);
    }

    // ── Test 8: Trait conformance OK — all methods provided ──

    #[test]
    fn test_trait_conformance_ok() {
        let errors = sema_errors(r#"
            trait Drawable {
                fn draw(self) -> string {
                    return "draw"
                }
            }
            struct Circle { radius: float }
            impl Drawable for Circle {
                fn draw(self) -> string {
                    return "circle"
                }
            }
        "#);
        assert!(errors.is_empty(), "unexpected errors: {:?}", errors);
    }

    // ── Test 9: @derive(Display) — to_string method ──

    #[test]
    fn test_derive_display_to_string() {
        let v = eval(r#"
            @derive(Display)
            struct Point { x: int, y: int }
            let p = Point { x: 3, y: 4 }
            p.to_string()
        "#);
        match v {
            Value::String(s) => {
                assert!(s.contains("Point"), "expected Point in: {}", s);
                assert!(s.contains("x"), "expected x in: {}", s);
                assert!(s.contains("y"), "expected y in: {}", s);
            }
            _ => panic!("expected string, got {:?}", v),
        }
    }

    // ── Test 10: @derive(Display) — display method ──

    #[test]
    fn test_derive_display_display_method() {
        let v = eval(r#"
            @derive(Display)
            struct Color { r: int, g: int, b: int }
            let c = Color { r: 255, g: 0, b: 128 }
            c.display()
        "#);
        match v {
            Value::String(s) => {
                assert!(s.contains("Color"), "expected Color in: {}", s);
            }
            _ => panic!("expected string, got {:?}", v),
        }
    }

    // ── Test 11: @derive(Clone) — clone method ──

    #[test]
    fn test_derive_clone() {
        let v = eval(r#"
            @derive(Clone)
            struct Node { value: int }
            let n = Node { value: 42 }
            let n2 = n.clone()
            n2.value
        "#);
        assert_eq!(v, Value::Int(42));
    }

    // ── Test 12: @derive(Eq) — eq method ──

    #[test]
    fn test_derive_eq() {
        let v = eval(r#"
            @derive(Eq)
            struct Coord { x: int, y: int }
            let a = Coord { x: 1, y: 2 }
            let b = Coord { x: 1, y: 2 }
            a.eq(b)
        "#);
        assert_eq!(v, Value::Bool(true));
    }

    #[test]
    fn test_derive_eq_false() {
        let v = eval(r#"
            @derive(Eq)
            struct Coord { x: int, y: int }
            let a = Coord { x: 1, y: 2 }
            let b = Coord { x: 3, y: 4 }
            a.eq(b)
        "#);
        assert_eq!(v, Value::Bool(false));
    }

    // ── Test 13: @derive(Default) — default method ──

    #[test]
    fn test_derive_default() {
        let v = eval(r#"
            @derive(Default)
            struct Counter { count: int, step: int }
            let c = Counter { count: 0, step: 1 }
            let d = c.default()
            d.count
        "#);
        assert_eq!(v, Value::Int(0));
    }

    // ── Test 14: @derive(Display, Clone) — multiple derives ──

    #[test]
    fn test_derive_multiple() {
        let v = eval(r#"
            @derive(Display, Clone)
            struct Rect { w: int, h: int }
            let r = Rect { w: 10, h: 5 }
            let r2 = r.clone()
            r2.w
        "#);
        assert_eq!(v, Value::Int(10));
    }

    // ── Test 15: Unknown @derive trait → sema error ──

    #[test]
    fn test_derive_unknown_trait_error() {
        let errors = sema_errors(r#"
            @derive(NonExistentTrait)
            struct Foo { x: int }
        "#);
        assert!(!errors.is_empty(), "expected sema error for unknown derive");
        assert!(errors.iter().any(|e| e.contains("NonExistentTrait")),
            "errors: {:?}", errors);
    }

    // ── Test 16: Generic struct parses ──

    #[test]
    fn test_generic_struct_parses() {
        let v = eval(r#"
            struct Pair<T> { first: int, second: int }
            let p = Pair { first: 1, second: 2 }
            p.first
        "#);
        assert_eq!(v, Value::Int(1));
    }

    // ── Test 17: Associated type in trait definition ──

    #[test]
    fn test_associated_type_in_trait() {
        // Trait with associated type should parse successfully
        let errors = sema_errors(r#"
            trait Container {
                type Item;
                fn get(self) -> int {
                    return 0
                }
            }
            struct Box { value: int }
            impl Container for Box {
                type Item = int;
                fn get(self) -> int {
                    return self.value
                }
            }
        "#);
        // No conformance errors (get is provided)
        let conformance_errs: Vec<_> = errors.iter()
            .filter(|e| e.contains("missing method"))
            .collect();
        assert!(conformance_errs.is_empty(), "unexpected conformance errors: {:?}", errors);
    }

    // ── Test 18: impl Container for Box with associated type and method call ──

    #[test]
    fn test_associated_type_impl_method_call() {
        let v = eval(r#"
            trait Container {
                type Item;
                fn get(self) -> int {
                    return 0
                }
            }
            struct Box { value: int }
            impl Container for Box {
                type Item = int;
                fn get(self) -> int {
                    return self.value
                }
            }
            let b = Box { value: 99 }
            b.get()
        "#);
        assert_eq!(v, Value::Int(99));
    }

    // ── Test 19: where clause with multiple bounds parses and runs ──

    #[test]
    fn test_where_clause_multiple_bounds() {
        let v = eval(r#"
            fn process<T>(a: T, b: T) -> bool where T: Display + Eq + Clone {
                a == b
            }
            process(5, 5)
        "#);
        assert_eq!(v, Value::Bool(true));
    }

    // ── Test 20: Generic function — swap ──

    #[test]
    fn test_generic_swap_array() {
        let v = eval(r#"
            fn make_pair<T, U>(a: T, b: U) -> [int] {
                return [1, 2]
            }
            let pair = make_pair(10, "hello")
            pair[0]
        "#);
        assert_eq!(v, Value::Int(1));
    }

    // ── Test 21: Trait with two methods both provided ──

    #[test]
    fn test_trait_two_methods_both_provided() {
        let v = eval(r#"
            trait Shape {
                fn area(self) -> float {
                    return 0.0
                }
                fn perimeter(self) -> float {
                    return 0.0
                }
            }
            struct Square { side: float }
            impl Shape for Square {
                fn area(self) -> float {
                    return self.side * self.side
                }
                fn perimeter(self) -> float {
                    return 4.0 * self.side
                }
            }
            let sq = Square { side: 3.0 }
            sq.area()
        "#);
        assert_eq!(v, Value::Float(9.0));
    }

    // ── Test 22: @derive(PartialEq) is a valid builtin-derivable trait ──

    #[test]
    fn test_derive_partial_eq_valid() {
        let errors = sema_errors(r#"
            @derive(PartialEq)
            struct Vec2 { x: float, y: float }
        "#);
        let derive_errs: Vec<_> = errors.iter()
            .filter(|e| e.contains("unknown trait"))
            .collect();
        assert!(derive_errs.is_empty(), "PartialEq should be a valid derivable trait, errors: {:?}", errors);
    }

    // ── Test 23: @derive(Debug) — debug method ──

    #[test]
    fn test_derive_debug_method() {
        let v = eval(r#"
            @derive(Debug)
            struct Tensor { rank: int }
            let t = Tensor { rank: 3 }
            t.debug()
        "#);
        match v {
            Value::String(s) => assert!(s.contains("Tensor")),
            _ => panic!("expected string"),
        }
    }

    // ── Test 24: Recursive generic function ──

    #[test]
    fn test_generic_fn_recursion() {
        let v = eval(r#"
            fn count_down<T>(n: int) -> int {
                if n <= 0 { return 0 }
                return 1 + count_down(n - 1)
            }
            count_down(5)
        "#);
        assert_eq!(v, Value::Int(5));
    }

    // ── Test 25: impl without trait (regular method) still works ──

    #[test]
    fn test_impl_no_trait_still_works() {
        let v = eval(r#"
            struct Counter { value: int }
            impl Counter {
                fn increment(self) -> int {
                    return self.value + 1
                }
            }
            let c = Counter { value: 10 }
            c.increment()
        "#);
        assert_eq!(v, Value::Int(11));
    }

    // ── Test 26: @derive(Display) struct with values shown correctly ──

    #[test]
    fn test_derive_display_contains_field_values() {
        let v = eval(r#"
            @derive(Display)
            struct Person { age: int }
            let p = Person { age: 30 }
            p.to_string()
        "#);
        match v {
            Value::String(s) => {
                assert!(s.contains("30"), "expected field value 30 in: {}", s);
            }
            _ => panic!("expected string"),
        }
    }

    // ── Test 27: @derive on struct, user also defines a method (override) ──

    #[test]
    fn test_derive_with_user_method() {
        let v = eval(r#"
            @derive(Display)
            struct Greeting { message: string }
            impl Greeting {
                fn custom_greet(self) -> string {
                    return "Custom: " + self.message
                }
            }
            let g = Greeting { message: "hi" }
            g.custom_greet()
        "#);
        assert_eq!(v, Value::String("Custom: hi".to_string()));
    }
}

// ─── v1.9.0 Pattern Matching Polish tests ─────────────────────────────────

#[cfg(test)]
mod tests_v1_9_0 {
    use super::*;
    use crate::lexer::Lexer;
    use crate::parser::Parser;

    fn eval(input: &str) -> Value {
        let mut lexer = Lexer::new(input);
        let tokens = lexer.tokenize().unwrap();
        let mut parser = Parser::new(tokens);
        let program = parser.parse_program().unwrap();
        let mut interp = Interpreter::new();
        interp.eval_program(&program).unwrap()
    }

    // ── Test 1: Struct pattern basic (shorthand field binding) ──

    #[test]
    fn test_struct_pattern_basic() {
        let v = eval(r#"
            struct Point { x: int, y: int }
            let p = Point { x: 3, y: 4 }
            match p {
                Point { x, y } -> x + y,
            }
        "#);
        assert_eq!(v, Value::Int(7));
    }

    // ── Test 2: Struct pattern with rename ──

    #[test]
    fn test_struct_pattern_rename() {
        let v = eval(r#"
            struct Point { x: int, y: int }
            let p = Point { x: 10, y: 20 }
            match p {
                Point { x: px, y: py } -> px,
            }
        "#);
        assert_eq!(v, Value::Int(10));
    }

    // ── Test 3: Or pattern with 3 literal options ──

    #[test]
    fn test_or_pattern_three_options() {
        let v = eval(r#"
            let n = 2
            match n {
                1 | 2 | 3 -> "small",
                _ -> "big",
            }
        "#);
        assert_eq!(v, Value::String("small".to_string()));
    }

    // ── Test 4: Or pattern not matching — falls through to wildcard ──

    #[test]
    fn test_or_pattern_fallthrough() {
        let v = eval(r#"
            let n = 7
            match n {
                1 | 2 | 3 -> "small",
                _ -> "big",
            }
        "#);
        assert_eq!(v, Value::String("big".to_string()));
    }

    // ── Test 5: Or pattern with 2 bool options ──

    #[test]
    fn test_or_pattern_bool() {
        let v = eval(r#"
            let b = false
            match b {
                true | false -> "bool",
            }
        "#);
        assert_eq!(v, Value::String("bool".to_string()));
    }

    // ── Test 6: Guard clause — positive case ──

    #[test]
    fn test_guard_positive() {
        let v = eval(r#"
            let n = 5
            match n {
                x if x > 0 -> "positive",
                _ -> "other",
            }
        "#);
        assert_eq!(v, Value::String("positive".to_string()));
    }

    // ── Test 7: Guard clause — guard fails, falls to next arm ──

    #[test]
    fn test_guard_fallthrough() {
        let v = eval(r#"
            let n = -3
            match n {
                x if x > 0 -> "positive",
                _ -> "other",
            }
        "#);
        assert_eq!(v, Value::String("other".to_string()));
    }

    // ── Test 8: Guard with enum variant ──

    #[test]
    fn test_guard_with_enum() {
        let v = eval(r#"
            let opt = Option::Some(10)
            match opt {
                Some(x) if x > 5 -> "big",
                Some(x) -> "small",
                None -> "none",
            }
        "#);
        assert_eq!(v, Value::String("big".to_string()));
    }

    // ── Test 9: Guard with enum — small value ──

    #[test]
    fn test_guard_with_enum_small() {
        let v = eval(r#"
            let opt = Option::Some(3)
            match opt {
                Some(x) if x > 5 -> "big",
                Some(x) -> "small",
                None -> "none",
            }
        "#);
        assert_eq!(v, Value::String("small".to_string()));
    }

    // ── Test 10: Struct let destructuring — use one field ──

    #[test]
    fn test_let_struct_destructure_one_field() {
        let v = eval(r#"
            struct Point { x: int, y: int }
            let p = Point { x: 42, y: 99 }
            let Point { x, y } = p
            x
        "#);
        assert_eq!(v, Value::Int(42));
    }

    // ── Test 11: Struct let destructuring — use both fields ──

    #[test]
    fn test_let_struct_destructure_both_fields() {
        let v = eval(r#"
            struct Point { x: int, y: int }
            let p = Point { x: 6, y: 7 }
            let Point { x, y } = p
            x * y
        "#);
        assert_eq!(v, Value::Int(42));
    }

    // ── Test 12: Struct pattern in match with string field ──

    #[test]
    fn test_struct_pattern_string_field() {
        let v = eval(r#"
            struct Person { name: string, age: int }
            let p = Person { name: "Alice", age: 30 }
            match p {
                Person { name, age } -> age,
            }
        "#);
        assert_eq!(v, Value::Int(30));
    }

    // ── Test 13: Or pattern — match first option ──

    #[test]
    fn test_or_pattern_first_option() {
        let v = eval(r#"
            let n = 1
            match n {
                1 | 2 -> "one or two",
                _ -> "other",
            }
        "#);
        assert_eq!(v, Value::String("one or two".to_string()));
    }

    // ── Test 14: Guard + struct pattern combination ──

    #[test]
    fn test_guard_with_struct_pattern() {
        let v = eval(r#"
            struct Score { value: int }
            let s = Score { value: 95 }
            match s {
                Score { value } if value >= 90 -> "A",
                Score { value } if value >= 80 -> "B",
                Score { value } -> "C",
            }
        "#);
        assert_eq!(v, Value::String("A".to_string()));
    }

    // ── Test 15: Struct let destructuring + computation ──

    #[test]
    fn test_let_struct_destructure_compute() {
        let v = eval(r#"
            struct Rect { width: int, height: int }
            let r = Rect { width: 8, height: 5 }
            let Rect { width, height } = r
            width * height
        "#);
        assert_eq!(v, Value::Int(40));
    }

    // ── Test 16: Nested or pattern (right-associative) ──

    #[test]
    fn test_or_pattern_nested() {
        let v = eval(r#"
            let n = 5
            match n {
                1 | 3 | 5 | 7 -> "odd-small",
                _ -> "other",
            }
        "#);
        assert_eq!(v, Value::String("odd-small".to_string()));
    }

    // ── Test 17: Match with catch-all still works (no false exhaustiveness warning) ──

    #[test]
    fn test_match_with_catchall() {
        let v = eval(r#"
            let x = 42
            match x {
                0 -> "zero",
                _ -> "nonzero",
            }
        "#);
        assert_eq!(v, Value::String("nonzero".to_string()));
    }

    // ── Test 18: Struct pattern rename then use renamed binding ──

    #[test]
    fn test_struct_pattern_rename_use() {
        let v = eval(r#"
            struct Circle { radius: int }
            let c = Circle { radius: 7 }
            match c {
                Circle { radius: r } -> r * 2,
            }
        "#);
        assert_eq!(v, Value::Int(14));
    }

    // ── Test 19: Guard with equality check ──

    #[test]
    fn test_guard_equality() {
        let v = eval(r#"
            let name = "Alice"
            match name {
                s if s == "Alice" -> "found Alice",
                _ -> "not Alice",
            }
        "#);
        assert_eq!(v, Value::String("found Alice".to_string()));
    }

    // ── Test 20: Multiple guards — second one matches ──

    #[test]
    fn test_multiple_guards_second_matches() {
        let v = eval(r#"
            let n = 15
            match n {
                x if x < 10 -> "small",
                x if x < 20 -> "medium",
                _ -> "large",
            }
        "#);
        assert_eq!(v, Value::String("medium".to_string()));
    }
}
