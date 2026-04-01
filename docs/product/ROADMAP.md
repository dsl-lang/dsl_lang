# DSL-Lang Product Roadmap

**Last updated:** 2026-03-26 (v1.3.0 in progress — core.nn and core.optim)

---

## Vision

DSL-Lang aims to be the **go-to language for data science and machine learning** — combining Python's accessibility, Rust's safety, and Julia's performance in a single compiled language with first-class support for tensors, automatic differentiation, and GPU computing.

---

## Release Timeline

### v0.1.0 — Foundation (Current)

**Status:** Complete
**Focus:** Core language and tooling

| Feature | Status |
|---|---|
| Lexer (30 keywords, all operators) | Done |
| Recursive descent parser | Done |
| AST supporting 4 paradigms | Done |
| Semantic analysis (scopes, mutability, arity) | Done |
| Tree-walking interpreter | Done |
| Interactive REPL | Done |
| Functions, closures, recursion | Done |
| Arrays, pipeline operator, pattern matching | Done |
| Struct/enum/trait declarations (parsed) | Done |
| 52 automated tests | Done |

---

### v0.2.0 — Type System

**Status:** Complete
**Target:** Q2 2026

| Feature | Status |
|---|---|
| Hindley-Milner type inference engine | **Done** |
| Tensor shape types (dependent types lite) | **Done** |
| Generic types (`Option[T]`, `Result[T, E]`) | **Done** |
| Type error messages with suggestions | **Done** |
| Struct instantiation and field access | **Done** |
| Method calls on structs | **Done** |
| Operator overloading | **Done** |
| Algebraic Data Types (full evaluation) | **Done** |
| `map`, `filter`, `reduce` builtins | **Done** |

---

### v0.3.0 — Native Compilation

**Status:** Complete
**Target:** Q3 2026

| Feature | Status |
|---|---|
| LLVM codegen via `inkwell` | **Done** |
| Compile to native binary | **Done** |
| Integer and float arithmetic codegen | **Done** |
| Function call codegen (with recursion) | **Done** |
| If/else, while, break/continue codegen | **Done** |
| `show()` builtin codegen | **Done** |
| Numeric promotion (int+float) codegen | **Done** |
| `to_int()` / `to_float()` codegen | **Done** |
| For loop codegen (`range(n)`) | **Done** |
| `--compile` and `--emit-ir` CLI flags | **Done** |
| Array codegen | **Done** |
| Closure / lambda codegen (non-capturing) | **Done** |
| Capturing closure codegen (global variable lifting) | **Done** |
| Pipeline operator codegen | **Done** |
| Match expression codegen | **Done** |
| Struct codegen (declaration, instantiation, field access) | **Done** |
| Struct method codegen (impl blocks, `self` by value) | **Done** |
| Enum/ADT codegen (tagged unions, constructor match patterns) | **Done** |
| Built-in Option/Result in compiled mode | **Done** |
| String support via runtime library | **Done** |
| Garbage collector (conservative mark-and-sweep) | **Done** |
| Benchmark suite (factorial, fib, array_sum, matmul) | **Done** |
| Debug info (DWARF) | **Done** |

---

### v0.4.0 — Data Science Core

**Status:** Complete
**Target:** Q4 2026

| Feature | Status |
|---|---|
| N-dimensional tensor type (native) | **Done** |
| Tensor construction (`zeros`, `ones`, `arange`, `linspace`, `eye`) | **Done** |
| Tensor operations (add, mul, matmul, transpose, dot) | **Done** |
| Reduction builtins (`sum`, `mean`, `max_val`, `min_val`) | **Done** |
| Shape operations (`reshape`, `flatten`, `tensor_shape`) | **Done** |
| Tensor type inference with shape checking | **Done** |
| Tensor type annotation syntax (`tensor[float, 3, 4]`) | **Done** |
| Broadcasting semantics (NumPy-style right-aligned) | **Done** |
| Slicing syntax (`tensor[0:3, :]`, `[::2]`, `[:, 1]`) | **Done** |
| `core.linalg` module (BLAS/LAPACK) | **Done** (basic: matmul, dot, transpose, eye) |
| `core.stats` module (basic distributions) | **Done** (sum, mean, max_val, min_val, std_dev, variance) |

---

### v0.5.0 — Automatic Differentiation

**Status:** Complete
**Target:** Q1 2027

| Feature | Status |
|---|---|
| `grad()` keyword — reverse-mode autodiff | **Done** |
| Differentiable function composition | **Done** |
| Gradient accumulation | **Done** |
| Higher-order derivatives | **Done** (nested `grad()` via `GradNode` tape op + finite differences) |
| Integration with tensor operations | **Done** (finite differences) |

---

### v0.6.0 — GPU and Parallelism

**Status:** Complete
**Target:** Q2 2027

| Feature | Status |
|---|---|
| GPU kernel dispatch (`@gpu` annotation) | **Done** (lexer/parser/AST/sema/interpreter; CPU fallback with warning; LLVM marker attribute) |
| NVPTX backend via LLVM | **Done** (annotation infrastructure; real PTX emission implemented in v0.7.0) |
| `core.parallel` module | **Done** (CPU threads via `std::thread::scope`) |
| Data-parallel map/reduce | **Done** (`parallel_map`, `parallel_reduce`, `pfor`) |
| SIMD vectorization hints (`@simd`) | **Done** (`@simd`, `@simd(width=N)`; emits `vectorize-loops` + `prefer-vector-width` LLVM attributes) |

---

### v0.7.0 — GPU/NVPTX Real Kernel Dispatch

**Status:** In Progress
**Branch:** `feature/gpu-nvptx`

| Feature | Status |
|---|---|
| `emit_ptx()` — emit PTX assembly from `@gpu`-annotated functions via NVPTX LLVM backend | **Done** |
| `compile_gpu_kernels()` — write `.ptx` file alongside native binary when `@gpu` kernels present | **Done** |
| `--emit-ptx <file>` CLI flag — print PTX to stdout for inspection/debugging | **Done** |
| Automatic PTX emission during `--compile` when `@gpu` kernels exist | **Done** |
| `nvvm.annotations` metadata — CUDA driver entry-point marking via `!{fn, !"kernel", i32 1}` | **Done** |
| `DSL_GPU_ARCH` env var — select GPU architecture (default: `sm_80` / Ampere) | **Done** |
| `DSL_GPU_PTX_FEATURES` env var — select PTX ISA version (default: `+ptx70`) | **Done** |
| Module bitcode round-trip for GPU — clone host LLVM module for NVPTX retargeting | **Done** |
| CUDA driver API dispatch (load PTX, call kernel) | **Done** — v0.7.1 |
| `runtime/cuda_launch.c` — zero-SDK CUDA shim (dlopen `libcuda.so` at runtime) | **Done** — v0.7.1 |
| CPU fallback when CUDA unavailable (stub returns 1 → dispatch wrapper falls through to CPU) | **Done** — v0.7.1 |
| Automatic 1-D grid/block dim (256 threads/block, grid = ⌈n/256⌉) | **Done** — v0.7.1 |

---

### v1.0.0 — Production Ready

**Status:** Complete
**Target:** Q4 2027

| Feature | Status |
|---|---|
| Package manager (`dsl-pkg` v1 — local path deps, init/add/build/run/check/fmt/list) | **Done** |
| Module/import system | **Done** (basic) |
| LSP server (IDE support) | **Done** (diagnostics, hover, formatting, completion) |
| Jupyter kernel | **Done** (ZMQ wire protocol, persistent state, plot HTML) |
| Formatter and linter | **Done** |
| Comprehensive standard library | **Done** (`core.tensor`, `core.linalg`, `core.stats`, `core.data`, `core.plot`, `core.parallel`) |
| `core.data` (CSV, JSON, Excel I/O) | **Done** |
| `core.plot` (basic visualization) | **Done** (line, bar, scatter, histogram → HTML+SVG) |
| Documentation generator (`--doc` flag, Markdown + HTML) | **Done** (`##` doc comments on fn/struct/enum, `--doc`, `--html`, `-o`) |
| Full test suite and benchmarks | **Done** (324 tests, 4 benchmark suites) |

---

### v1.1.0 — Distribution

**Status:** Complete
**Target:** Q2 2026

| Feature | Status |
|---|---|
| `dsl-lang --version` flag | **Done** |
| LLVM feature-gated (`--features llvm`) — base build needs no LLVM | **Done** |
| Cross-platform `build.rs` (macOS Intel/Silicon, Ubuntu, Fedora, Windows) | **Done** |
| GitHub Actions release workflow (9-platform matrix, tag-triggered) | **Done** |
| macOS `.tar.gz` + `.pkg` installer | **Done** (workflow) |
| Windows `.zip` + NSIS `.exe` installer | **Done** (workflow + NSIS script) |
| Linux `.tar.gz` + `.deb` + `.rpm` | **Done** (workflow + cargo-deb/generate-rpm metadata) |
| Linux ARM64 (cross-compiled) | **Done** (via `cross`) |
| `install/install.sh` — `curl \| sh` one-liner (macOS + Linux) | **Done** |
| `install/install.ps1` — PowerShell one-liner (Windows) | **Done** |
| Homebrew tap formula (`installer/homebrew/dsl-lang.rb`) | **Done** |
| Winget manifest (`installer/winget/DSLLang.DSLLang.yaml`) | **Done** |
| Chocolatey package (`installer/chocolatey/`) | **Done** |
| Auto-patch SHA256 checksums in manifests from release workflow | **Done** |
| Replace `YOUR_ORG` placeholders with real repo URLs across all install files | **Done** |
| Automatic checksum generation + verification | **Done** |

---

### v1.2.0 — Language Polish

**Status:** Complete
**Target:** Q3 2026

| Feature | Status |
|---|---|
| String interpolation (`"Hello {name}!"`) | **Done** |
| Triple-quote multi-line strings (`"""..."""`) | **Done** |
| `panic()` builtin | **Done** |
| `assert()` / `assert_eq()` builtins | **Done** |
| `?` operator — propagate `Err`/`None` upward | **Done** |
| Named function arguments (`foo(x=1, y=2)`) | **Done** |
| Parser error recovery — collect all parse errors | **Done** |
| Additional escape sequences (`\r`, `\0`, `\{`, `\}`) | **Done** |

---

### v1.3.0 — Neural Network and Optimizer Modules

**Status:** In Progress
**Target:** Q3 2026

| Feature | Status |
|---|---|
| `core.nn` — activation functions (`relu`, `leaky_relu`, `sigmoid`, `tanh_act`, `softmax`) | **Done** |
| `core.nn` — `linear` (dense layer forward pass) | **Done** |
| `core.nn` — loss functions (`mse_loss`, `cross_entropy`) | **Done** |
| `core.nn` — regularization (`dropout`, `batch_norm`) | **Done** |
| `core.optim` — SGD optimizer (`sgd_step`) | **Done** |
| `core.optim` — Adam optimizer (`adam_init`, `adam_step`) | **Done** |
| `core.optim` — gradient utilities (`clip_grad`, `l2_reg`) | **Done** |
| Sema/type-inference support for all new builtins | **Done** |
| Parser: `tensor`/`grad` usable as identifiers (contextual keywords) | **Done** |
| `examples/nn_demo.dsl` | **Done** |
| `examples/optim_demo.dsl` | **Done** |
| 21 new tests (296 total) | **Done** |
| Type system completeness (trait bounds, associated types) | Planned |

---

### v1.4.0 — General-Purpose Standard Library Packages

**Status:** Complete
**Released:** 2026-03-26

| Feature | Status |
|---|---|
| `core.math` — 34 builtins (trig, logs, roots, constants, integer math) | **Done** |
| `core.string` — 26 builtins (split/join, case, search, bytes) | **Done** |
| `core.datetime` — 21 builtins (parse, format, arithmetic, calendar) | **Done** |
| `core.collections` — 26 builtins (counter, group_by, zip, dict, chunk, sorted_by_key) | **Done** |
| No new crate dependencies (datetime uses Howard Hinnant civil algorithm) | **Done** |
| 4 new demo files | **Done** |
| 296 total tests | **Done** |

---

### v1.5.0 — DS/ML Essentials Standard Library

**Status:** Complete
**Released:** 2026-03-27

| Feature | Status |
|---|---|
| `core.random` — seeded PRNG, scalar distributions, tensor sampling | **Done** |
| `core.io` — file read/write/append/delete, path ops, dir walk, env vars | **Done** |
| `core.stats` advanced — percentile, IQR, mode, skewness, kurtosis, correlation, t-tests, bootstrap CI | **Done** |
| `core.regex` — RE2-compatible (linear time), match/search/replace/split/groups | **Done** |
| `core.crypto` — SHA-256/512, MD5, base64, hex, UUID v4 (pure Rust) | **Done** |
| `core.text` — tokenize, n-grams, bag-of-words, TF-IDF tensor, Porter stemmer, edit distance, cosine/Jaccard | **Done** |
| 6 new demo files | **Done** |
| 354 total tests (+58 new) | **Done** |

---

### v1.6.0 — Advanced Math, Signal Processing, and Graph Algorithms

**Status:** Complete
**Released:** 2026-03-30

| Feature | Status |
|---|---|
| `core.linalg` extended — LU, QR, SVD, solve, det, inv, norm, eig (9 new builtins) | **Done** |
| `core.signal` — FFT, IFFT, convolve, correlate, window functions, spectrogram (10 builtins) | **Done** |
| `core.graph` — BFS, DFS, Dijkstra, topo sort, PageRank, connected components (16 builtins) | **Done** |
| All pure Rust, zero new Cargo dependencies | **Done** |
| 381 total tests (+27 new) | **Done** |

---

### v1.7.0 — Interpolation, Sparse Matrices, and Color Science

**Status:** Complete
**Released:** 2026-03-31

| Feature | Status |
|---|---|
| `core.interp` — linear, nearest, cubic spline, bilinear, resample, smoothstep, extrapolate, grid (12 builtins) | **Done** |
| `core.sparse` — COO sparse matrix create/set/get/to_dense/from_dense/add/scale/transpose/matmul_dense (14 builtins) | **Done** |
| `core.color` — RGB↔HSV, RGB↔Lab, hex, normalize/invert, brightness/contrast, grayscale tensor, blend (14 builtins) | **Done** |
| All pure Rust, zero new Cargo dependencies | **Done** |
| 411 total tests (+30 new) | **Done** |

---

### v1.8.0 — Type System Completeness (Trait Bounds + Generics)

**Status:** Complete
**Released:** 2026-03-31

| Feature | Status |
|---|---|
| Generic type parameters on functions: `fn foo<T>(x: T) -> T` | **Done** |
| Trait bounds on generic parameters: `fn foo<T: Display + Eq>(x: T)` | **Done** |
| Trait conformance checking: validate that `impl Trait for Type` covers all required methods | **Done** |
| `where` clause syntax: `fn foo<T>(x: T) where T: Eq + Hash` | **Done** |
| Built-in derivable traits: `Display`, `Eq`, `Clone`, `Debug`, `Hash`, `Default` | **Done** |
| `@derive(Display, Eq, Clone)` annotation on structs with auto-generated methods | **Done** |
| Associated types in traits: `trait Container { type Item; }` | **Done** |
| Associated type definitions in impl: `type Item = int` | **Done** |
| Generic structs: `struct Pair<T, U> { ... }` | **Done** |
| 53 new tests (464 interpreter / 935 total) | **Done** |

---

## Competitive Positioning

| | DSL-Lang | Python | Julia | Rust | R |
|---|---|---|---|---|---|
| **Primary domain** | DS/ML | General | Scientific | Systems | Statistics |
| **Type safety** | Static + inference | Dynamic | Dynamic + optional | Static | Dynamic |
| **Performance** | Native (LLVM) | Interpreted | JIT (LLVM) | Native (LLVM) | Interpreted |
| **Autodiff** | Language-level | Library (JAX) | Library (Zygote) | Library | Library |
| **GPU support** | Language-level | Library (CUDA) | Language-level | Library | Library |
| **Tensors** | Native type | Library (NumPy) | Library | Library | Library |
| **Memory** | GC | GC + refcount | GC | Ownership | GC |
| **Learning curve** | Low (Python-like) | Low | Medium | High | Medium |

---

## Design Principles (Unchanging)

1. **Data scientists should not fight the language.** Every syntactic choice prioritizes readability for people who think about data, not about compilers.

2. **Types help, not hinder.** Full inference means you rarely write type annotations, but you get compile-time safety. Shape types catch dimension mismatches before your 4-hour training run.

3. **Performance is non-negotiable.** The language compiles to native code. No "good enough for prototyping, rewrite in C for production" trap.

4. **ML is a first-class citizen.** Autodiff, tensors, and GPU dispatch are language features, not library afterthoughts. This means the compiler can optimize them.

5. **Immutability by default, mutation when needed.** Data pipelines are naturally functional. Mutable state is allowed but requires explicit opt-in (`let mut`).
