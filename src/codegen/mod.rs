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

#[derive(Clone)]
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
        ]),
        "core.stats" => Some(&[
            "sum", "mean", "max_val", "min_val",
            "std_dev", "variance",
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
        };
        interp.register_builtins();
        interp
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
            "dict_new", "dict_get", "dict_set", "dict_keys", "dict_values", "dict_has"] {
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
                    fields: field_names,
                });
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

    fn eval_stmt(&mut self, stmt: &Stmt) -> Result<Value, EvalError> {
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
                            Err(self.err(format!(
                                "no method '{}' on struct '{}'", method, struct_name
                            )))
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
}
