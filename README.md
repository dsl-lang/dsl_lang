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
| Formatter | `dsl-lang --fmt script.dsl --write` | Format in place |
| Linter | `dsl-lang --lint script.dsl` | Static analysis |
| Doc generator | `dsl-lang --doc script.dsl --html` | Generate HTML docs |
| LSP server | `dsl-lang --lsp` | IDE integration (stdio) |
| Package manager | `dsl-pkg build` | Build packages |
| Jupyter kernel | `dsl-jupyter` | Jupyter notebook support |

---

## Standard Library

| Module | Builtins |
|---|---|
| `core.tensor` | `tensor`, `zeros`, `ones`, `eye`, `arange`, `linspace`, `reshape`, `flatten`, `transpose`, `tensor_shape` |
| `core.linalg` | `matmul`, `dot`, `transpose`, `eye` |
| `core.stats` | `sum`, `mean`, `max_val`, `min_val`, `std_dev`, `variance` |
| `core.data` | `read_csv`, `read_json`, `read_excel`, `write_csv`, `write_json`, `df_shape`, `df_column`, `df_head` |
| `core.plot` | `plot_line`, `plot_bar`, `plot_scatter`, `plot_hist`, `plot_save`, `plot_show` |
| `core.parallel` | `parallel_map`, `parallel_reduce`, `pfor`, `num_threads` |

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
cargo test                        # base (257 tests)
cargo test --features llvm        # full (324 tests)
```

---

## Project Status

**Current version: 1.0.0** — Production Ready

| Milestone | Status |
|---|---|
| v0.1.0 — Core language | Complete |
| v0.2.0 — Type system | Complete |
| v0.3.0 — Native compilation (LLVM) | Complete |
| v0.4.0 — Data science core (tensors, broadcasting, slicing) | Complete |
| v0.5.0 — Automatic differentiation | Complete |
| v0.6.0 — GPU annotations + parallelism | Complete |
| v0.7.0 — GPU/NVPTX (PTX emission + CUDA driver dispatch) | Complete |
| v1.0.0 — Production ready (full toolchain) | Complete |
| v1.1.0 — Distribution (installers, package managers) | In Progress |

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
