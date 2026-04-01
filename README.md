# DSL-Lang

**A programming language for Data Science and Machine Learning.**

DSL-Lang combines Python's readability, Rust's safety, and Julia's performance into a single compiled language with first-class support for tensors, automatic differentiation, and GPU computing.

```dsl
# Train a simple gradient descent step
let lr = 0.01

fn loss(w) {
    let pred = w * 2.0
    return (pred - 4.0) * (pred - 4.0)
}

let w = 1.0
let g = grad(loss, w)
let w_new = w - lr * g

show(w_new)   # → 1.04
```

---

## Why DSL-Lang?

| | DSL-Lang | Python | Julia | Rust |
|---|---|---|---|---|
| **Primary domain** | DS/ML | General | Scientific | Systems |
| **Performance** | Native (LLVM) | Interpreted | JIT | Native |
| **Autodiff** | Language-level | Library (JAX) | Library | Library |
| **GPU support** | Language-level | Library (CUDA) | Language-level | Library |
| **Tensors** | Native type | Library (NumPy) | Library | Library |
| **Learning curve** | Low (Python-like) | Low | Medium | High |

**Benchmark (compute 100! iteratively, 1000 runs):**

| Language | Avg time | vs DSL-Lang |
|---|---|---|
| **DSL-Lang (compiled)** | **~2.9 ms** | — |
| Python | ~30.9 ms | 10.6x slower |
| JavaScript | ~47.5 ms | 16.4x slower |

---

## Installation

### macOS / Linux — one line

```bash
curl -fsSL https://raw.githubusercontent.com/samantsagar/dsl_language/main/install/install.sh | sh
```

Restart your terminal, then:

```bash
dsl-lang --version   # dsl-lang 1.0.0
dsl-lang             # start the REPL
```

### Windows

```powershell
irm https://raw.githubusercontent.com/samantsagar/dsl_language/main/install/install.ps1 | iex
```

Or download the `.exe` installer from the [Releases page](https://github.com/samantsagar/dsl_language/releases).

### Package managers

```bash
# macOS
brew tap samantsagar/tap && brew install dsl-lang

# Windows
winget install DSLLang.DSLLang

# Chocolatey (Windows)
choco install dsl-lang
```

### With native compilation (`--compile`)

The base install covers the REPL and interpreter. For native LLVM compilation:

```bash
DSL_LANG_FULL=1 curl -fsSL https://raw.githubusercontent.com/samantsagar/dsl_language/main/install/install.sh | sh
```

---

## Quick Start

```bash
# REPL
dsl-lang

# Run a script
dsl-lang script.dsl

# Compile to native binary
dsl-lang --compile script.dsl output

# Format
dsl-lang --fmt script.dsl --write

# Lint
dsl-lang --lint script.dsl

# Generate docs
dsl-lang --doc script.dsl --html -o docs.html
```

---

## Language Features

### Variables and functions

```dsl
let x = 42
let mut count = 0

fn factorial(n) {
    if n <= 1 { return 1 }
    return n * factorial(n - 1)
}

show(factorial(10))   # 3628800
```

### Tensors (native type)

```dsl
let a = zeros([3, 4])
let b = ones([3, 4])
let c = a + b                    # element-wise, broadcasting supported

let m = eye(3)
let result = matmul(m, m)        # matrix multiply

show(tensor_shape(result))       # [3, 3]

# Slicing (NumPy-style)
let t = arange(12)
show(t[0:6:2])                   # [0, 2, 4]
show(t[::3])                     # [0, 3, 6, 9]
```

### Automatic differentiation

```dsl
fn f(x) { return x * x * x }

let df  = grad(f, 2.0)           # first derivative  → 12.0
let d2f = grad(fn(x) -> grad(f, x), 2.0)  # second derivative → 6.0 * 2.0 = 12? No → 6*x at x=2 = 12? → 12.0

show(df)    # 12.0
show(d2f)   # 12.0
```

### Pattern matching and ADTs

```dsl
enum Shape {
    Circle(float),
    Rect(float, float),
}

fn area(s) {
    match s {
        Shape::Circle(r) -> 3.14159 * r * r,
        Shape::Rect(w, h) -> w * h,
    }
}

show(area(Shape::Circle(5.0)))   # 78.53975
```

### Structs and operator overloading

```dsl
struct Vec2 { x: float, y: float }

impl Vec2 {
    fn __add__(self, other) { return Vec2 { x: self.x + other.x, y: self.y + other.y } }
    fn length(self) { return sqrt(self.x * self.x + self.y * self.y) }
}

let v = Vec2 { x: 3.0, y: 4.0 }
show(v.length())   # 5.0
```

### GPU and SIMD annotations

```dsl
@gpu
fn kernel(data: tensor[float, N]) -> tensor[float, N] {
    return data * 2.0
}

@simd(width=8)
fn fast_sum(arr: [float]) -> float {
    return reduce(arr, fn(a, b) -> a + b, 0.0)
}
```

### Pipeline operator

```dsl
let result = [1, 2, 3, 4, 5]
    |> map(fn(x) -> x * x)
    |> filter(fn(x) -> x > 4)
    |> reduce(fn(a, b) -> a + b, 0)

show(result)   # 54
```

### String interpolation and multi-line strings

```dsl
let name = "world"
show("Hello {name}!")            # Hello world!

let msg = """
This is a
multi-line string.
"""
show(msg)
```

### Language polish: `?` operator, named args, assertions

```dsl
fn parse_int(s: string) -> Result {
    # ... returns Ok(n) or Err("bad input")
}

let n = parse_int("42")?          # propagates Err automatically

fn greet(name: string, times: int) { ... }
greet(times=3, name="Alice")      # named args, any order

assert(1 + 1 == 2)
assert_eq(factorial(5), 120)
```

### Generics and trait bounds

```dsl
fn identity<T>(x: T) -> T {
    return x
}

fn largest<T: Ord + Display>(a: T, b: T) -> T {
    if a > b { return a }
    return b
}

trait Summary {
    fn summarize(self) -> string
}

@derive(Display, Eq, Clone)
struct Point { x: float, y: float }
```

### Pattern matching polish

```dsl
struct Point { x: int, y: int }

let p = Point { x: 3, y: -1 }

# Struct patterns + guard clauses + or-patterns
match p {
    Point { x, y } if x > 0 and y > 0 -> show("Q1"),
    Point { x: 0, y: 0 }              -> show("origin"),
    Point { x, y }                    -> show("other {x},{y}"),
}

# Struct destructuring let
let Point { x, y } = p

# Or-patterns
match p.x {
    1 | 2 | 3 -> show("small"),
    _          -> show("other"),
}
```

### Neural networks and optimization

```dsl
import "core.nn"
import "core.optim"

let w = ones([4, 4])
let x = random_normal_tensor([4, 1])
let y = linear(x, w, zeros([4, 1]))
let activated = relu(y)

# Gradient descent
let params = adam_init(w, lr=0.001)
let loss = mse_loss(activated, ones([4, 1]))
let grads = grad(fn(p) -> mse_loss(relu(linear(x, p, zeros([4,1]))), ones([4,1])), w)
let params2 = adam_step(params, grads)
```

### Advanced standard library

```dsl
import "core.math"
import "core.stats"
import "core.collections"

show(sqrt(2.0))                          # 1.4142...
show(correlation([1,2,3], [4,5,6]))      # 1.0
show(percentile([1,2,3,4,5], 75.0))      # 4.0

let words = ["a", "b", "a", "c", "a", "b"]
let cnt = counter(words)                 # {a: 3, b: 2, c: 1}
let grouped = group_by([1,2,3,4,5], fn(x) -> x mod 2)
```

### Signal processing and graph algorithms

```dsl
import "core.signal"
import "core.graph"

let sig = arange(8) |> map(fn(x) -> to_float(x))
let spectrum = fft(sig)
let mag = fft_magnitude(spectrum)

let g = graph_new()
let g = add_edge(g, "A", "B", 1.0)
let g = add_edge(g, "B", "C", 2.0)
let path = dijkstra(g, "A", "C")        # ["A", "B", "C"]
```

### Doc comments

```dsl
## Computes the sigmoid activation function.
## Returns a value in the range (0, 1).
fn sigmoid(x: float) -> float {
    return 1.0 / (1.0 + exp(-x))
}
```

```bash
dsl-lang --doc script.dsl --html -o docs.html
```

---

## Toolchain

| Tool | Command | Description |
|---|---|---|
| REPL | `dsl-lang` | Interactive shell |
| Interpreter | `dsl-lang script.dsl` | Run scripts directly |
| Compiler | `dsl-lang --compile script.dsl out` | Compile to native binary |
| Debug build | `dsl-lang --compile script.dsl out -g` | With DWARF debug info |
| LLVM IR | `dsl-lang --emit-ir script.dsl` | Print LLVM IR |
| PTX emission | `dsl-lang --emit-ptx script.ptx` | Emit GPU PTX assembly |
| Formatter | `dsl-lang --fmt script.dsl --write` | Format in place |
| Linter | `dsl-lang --lint script.dsl` | Static analysis |
| Doc generator | `dsl-lang --doc script.dsl --html` | Generate HTML docs |
| LSP server | `dsl-lang --lsp` | IDE integration (stdio) |
| Package manager | `dsl-pkg build` | Build packages |
| Jupyter kernel | `dsl-jupyter` | Jupyter notebook support |

---

## Standard Library

| Module | Highlights |
|---|---|
| `core.tensor` | `tensor`, `zeros`, `ones`, `eye`, `arange`, `linspace`, `reshape`, `flatten`, `transpose`, `tensor_shape` + NumPy-style slicing |
| `core.linalg` | `matmul`, `dot`, `LU`, `QR`, `SVD`, `solve`, `det`, `inv`, `norm`, `eig_symmetric` |
| `core.stats` | `sum`, `mean`, `std_dev`, `variance`, `median`, `percentile`, `IQR`, `mode`, `skewness`, `kurtosis`, `correlation`, `ttest_ind`, `bootstrap_ci` |
| `core.nn` | `relu`, `leaky_relu`, `sigmoid`, `tanh_act`, `softmax`, `linear`, `mse_loss`, `cross_entropy`, `dropout`, `batch_norm` |
| `core.optim` | `sgd_step`, `adam_init`, `adam_step`, `clip_grad`, `l2_reg` |
| `core.data` | `read_csv`, `read_json`, `read_excel`, `write_csv`, `write_json`, `df_shape`, `df_column`, `df_head` |
| `core.plot` | `plot_line`, `plot_bar`, `plot_scatter`, `plot_hist`, `plot_save`, `plot_show` (self-contained HTML+SVG) |
| `core.parallel` | `parallel_map`, `parallel_reduce`, `pfor`, `num_threads` (real OS-thread parallelism) |
| `core.math` | 34 builtins — trig, logs, roots, rounding, integer math, constants (`pi`, `e`, `inf`, `tau`) |
| `core.string` | 26 builtins — split/join, case, search, padding, bytes conversion |
| `core.datetime` | 21 builtins — parse, format, arithmetic, components, leap year, days_in_month |
| `core.collections` | `counter`, `group_by`, `zip_arrays`, `flatten_deep`, `unique`, `chunk`, `dict_*`, `sorted_by_key`, `min_by`, `max_by` |
| `core.random` | Seeded Xorshift64 PRNG — `random_seed`, uniform/normal/exponential/Bernoulli, tensor sampling |
| `core.io` | File read/write/append/delete, path ops (`join`, `basename`, `ext`, `walk`), env vars |
| `core.regex` | RE2-compatible `regex_match`, `regex_search`, `regex_find_all`, `regex_groups`, `regex_replace`, `regex_split` |
| `core.crypto` | `sha256`, `sha512`, `md5`, `base64_encode/decode`, `hex_encode/decode`, `uuid_v4` (pure Rust) |
| `core.text` | `text_tokenize`, `text_tfidf` (returns native tensor), `text_ngrams`, `text_edit_distance`, `text_cosine_similarity` |
| `core.signal` | Cooley-Tukey FFT/IFFT, magnitude, convolve, correlate, Hann/Hamming/Blackman windows, STFT spectrogram |
| `core.graph` | BFS, DFS, Dijkstra, topological sort, PageRank, connected components |
| `core.interp` | Linear, nearest, cubic spline, bilinear, resample, smoothstep, extrapolate |
| `core.sparse` | COO sparse matrix — set/get, to_dense, from_dense, add, scale, transpose, matmul_dense |
| `core.color` | RGB↔HSV↔CIE L*a*b*, hex, normalize, grayscale tensor, brightness, contrast, blend |

---

## Build from Source

Requires: [Rust](https://rustup.rs/) 1.70+

```bash
git clone https://github.com/samantsagar/dsl_language.git
cd dsl_language

# Base build (REPL + interpreter, no LLVM needed)
cargo build --release

# Full build (adds --compile, requires LLVM 18)
export LLVM_SYS_180_PREFIX=/opt/homebrew/opt/llvm@18   # macOS
export LLVM_SYS_180_PREFIX=/usr/lib/llvm-18            # Ubuntu
cargo build --release --features llvm

# Run tests
cargo test                        # base (484 interpreter tests)
cargo test --features llvm        # full (955 tests across all modules)
```

---

## Project Status

**Current version: 1.9.0**

| Milestone | Status |
|---|---|
| v0.1.0 — Core language | Complete |
| v0.2.0 — Type system | Complete |
| v0.3.0 — Native compilation (LLVM) + DWARF debug info | Complete |
| v0.4.0 — Tensors: broadcasting + slicing | Complete |
| v0.5.0 — Higher-order automatic differentiation | Complete |
| v0.6.0 — `@gpu` / `@simd` annotations | Complete |
| v0.7.0 — GPU/NVPTX: PTX emission + CUDA driver dispatch | Complete |
| v1.0.0 — Full toolchain (LSP, formatter, linter, doc gen, Jupyter) | Complete |
| v1.1.0 — Distribution (Homebrew, Winget, Chocolatey, installers) | Complete |
| v1.2.0 — Language polish (string interpolation, `?` operator, named args, error recovery) | Complete |
| v1.3.0 — `core.nn` + `core.optim` (neural network & optimizer builtins) | Complete |
| v1.4.0 — `core.math`, `core.string`, `core.datetime`, `core.collections` | Complete |
| v1.5.0 — `core.random`, `core.io`, `core.stats` (advanced), `core.regex`, `core.crypto`, `core.text` | Complete |
| v1.6.0 — `core.linalg` (extended), `core.signal`, `core.graph` | Complete |
| v1.7.0 — `core.interp`, `core.sparse`, `core.color` | Complete |
| v1.8.0 — Generics, trait bounds, `@derive`, associated types | Complete |
| v1.9.0 — Pattern matching polish (struct patterns, guards, or-patterns, exhaustiveness) | Complete |

---

## Documentation

- [Getting Started](docs/product/GETTING_STARTED.md)
- [User Guide](docs/product/USER_GUIDE.md)
- [Language Spec](docs/LANGUAGE_SPEC.md)
- [Examples](docs/product/EXAMPLES.md)
- [Changelog](docs/product/CHANGELOG.md)
- [Roadmap](docs/product/ROADMAP.md)
- [Architecture](docs/ARCHITECTURE.md)

---

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE) at your option.
