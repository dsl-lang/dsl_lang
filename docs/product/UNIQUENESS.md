# DSL-Lang — What Makes It Unique

**Last updated:** 2026-04-01 (v1.8.0)

This document tracks the features and design decisions that differentiate DSL-Lang from all other languages in the data science and machine learning space. It is updated every time a relevant feature is added, changed, or removed (see Uniqueness Rule in `CLAUDE.md`).

---

## 1. Language-Level Features (vs Library-Level in Competitors)

### 1.1 Automatic Differentiation as a Keyword

| Language | How |
|---|---|
| **DSL-Lang** | `grad(f, x)` — built into the language grammar; compiler can optimize it |
| Python (JAX/PyTorch) | Library functions; opaque to the compiler |
| Julia (Zygote) | Library; macro-based |
| R | No native autodiff |

DSL-Lang's `grad()` is parsed as a first-class expression. Higher-order derivatives work via `grad(fn(x) -> grad(fn(y) -> f(y), y), x)`. The compiler can eventually optimize gradient computation the same way it optimizes arithmetic.

### 1.2 Tensor as a Native Type

| Language | How |
|---|---|
| **DSL-Lang** | `tensor[float, 3, 4]` — a type annotation in the type system; shape errors at compile time |
| Python | `np.ndarray` — a library class; no static shape checking |
| Julia | `Array{Float64, 2}` — library; some static dispatch on type params but no dependent shapes |
| Rust | `ndarray` crate; no native tensor type |

DSL-Lang's type system has dedicated `TensorType(elem, dims)` nodes. `matmul(a, b)` is shape-checked at type-inference time — dimension mismatches are caught before the program runs.

The extended `core.linalg` package (v1.6.0) adds `lu_decomp`, `qr_decomp`, `svd`, `solve`, `det`, `inv`, `norm`, `norm_fro`, and `eig_symmetric` — all pure Rust, zero new dependencies. This makes DSL-Lang the only language in the DS/ML space that ships a full linear algebra suite (including SVD and eigendecomposition) as part of the base language install.

### 1.3 GPU Dispatch as a Language Annotation

| Language | How |
|---|---|
| **DSL-Lang** | `@gpu` on a function — compiler emits PTX via NVPTX LLVM backend |
| Python | `@cuda.jit` (Numba) — library decorator, separate compiler pipeline |
| Julia | `CUDA.@cuda` — macro, separate GPU compiler |
| Rust | `cudarc` / `wgpu` crates — manual kernel management |

`@gpu` is parsed by the lexer, validated by sema, and causes the LLVM codegen to clone the host module and retarget it to NVPTX. The CPU fallback is automatic — no CUDA SDK required at compile time.

### 1.4 SIMD Vectorization Hints

`@simd` and `@simd(width=N)` on functions emit `vectorize-loops` and `prefer-vector-width` LLVM attributes. No library or pragma needed — the hint is part of the function declaration.

### 1.5 Generic Type Parameters with Trait Bounds (v1.8.0)

| Language | Generics | Trait/Interface Bounds | @derive |
|---|---|---|---|
| **DSL-Lang** | `fn f<T: Bound>(x: T)` + `where` clause | Enforced by sema at compile time | `@derive(Display, Eq, Clone)` on structs |
| Python | None (duck typing, no static generics) | Type hints only, not enforced | `@dataclass` generates `__repr__`, `__eq__` |
| Julia | Parametric types via `{T}` | Type constraints only for dispatch | No equivalent |
| R | None | None | None |

DSL-Lang's `@derive` annotation is part of the annotation system (`@gpu`, `@simd`, `@derive`) — consistent syntax, no special syntax needed. The semantic analyzer enforces trait conformance: `impl Greet for Person` that doesn't provide `greet()` is a compile-time error.

The `where` clause and inline bounds (`<T: Display + Eq>`) provide the same expressive power as Rust's trait bounds, applied to a language designed for DS workflows.

---

## 2. Stdlib Design Philosophy: Integration Over Isolation

### 2.1 TF-IDF Returns a Native Tensor

In Python, `sklearn.TfidfVectorizer` returns a `scipy.sparse.csr_matrix`. To feed it into a neural network you need: `toarray()` → `torch.tensor()` → potentially `.float()`. Three conversion steps, possible dtype mismatches.

In DSL-Lang:
```dsl
let result = text_tfidf(corpus)
let matrix = result[1]          # already a Tensor value
let output = linear(matrix, W, b)   # directly usable
```

`text_tfidf()` returns `Value::Tensor` natively. It is immediately pipeable to `linear`, `matmul`, or any other tensor operation. No conversion.

### 2.2 Text NLP in a Compiled Stdlib

| Language | Compiled NLP stdlib |
|---|---|
| **DSL-Lang** | `core.text` — tokenize, stemmer, n-grams, TF-IDF, edit distance, cosine similarity — all compiled |
| Python | NLTK, spaCy — separate packages, Python-speed |
| Julia | No standard NLP package |
| Rust | `rust-stemmers`, `whatlang` — separate crates |
| R | `tm`, `tidytext` — separate packages |

DSL-Lang ships NLP primitives in the standard library, compiled to native code.

### 2.3 Regex Guarantee: Linear Time

`core.regex` is backed by Rust's `regex` crate (RE2-compatible). This is a **language guarantee**: no DSL-Lang regex can exhibit catastrophic backtracking (ReDoS). Python's `re` module uses a backtracking engine and is vulnerable to ReDoS. This matters for any application processing user-supplied text.

### 2.4 Signal Processing in a Compiled Stdlib (v1.6.0)

| Language | Signal processing |
|---|---|
| **DSL-Lang** | `core.signal` — FFT, IFFT, convolve, correlate, window functions, spectrogram — all compiled |
| Python | `scipy.signal` — separate package, Python/C extension |
| Julia | `DSP.jl` — separate package |
| Rust | `rustfft`, `dsp` crates — separate dependencies |
| R | `signal` package — separate install |

`core.signal` ships a full short-time Fourier transform pipeline: `fft` → `window_hann/hamming/blackman` → `spectrogram`. FFT output integrates directly with `core.nn` (e.g., `linear(fft_magnitude(audio), W, b)` for audio classification). No dtype conversion, no package install.

### 2.6 Interpolation in a Compiled Stdlib (v1.7.0)

| Language | Interpolation |
|---|---|
| **DSL-Lang** | `core.interp` — linear, nearest, cubic spline, bilinear, resample, smoothstep — compiled |
| Python | `scipy.interpolate` — separate package |
| Julia | `Interpolations.jl` — separate package |
| Rust | `interp` crate — separate dependency |
| R | `approx()` built-in, but `splinefun()` is limited; `akima` separate |

`core.interp` ships a natural cubic spline (Thomas algorithm, O(n)) that integrates directly with tensors: `interp_resample(fft_magnitude(signal), 4)` upsamples an FFT result in a single pipeline expression. No dtype conversion, no package install.

### 2.7 Sparse Matrices in a Compiled Stdlib (v1.7.0)

| Language | Sparse matrices |
|---|---|
| **DSL-Lang** | `core.sparse` — COO format, set/get/to_dense/from_dense/add/scale/transpose/matmul_dense — compiled |
| Python | `scipy.sparse` — separate package (~15MB, C extension) |
| Julia | `SparseArrays.jl` — separate package |
| Rust | `sprs` crate — separate dependency |
| R | `Matrix` package — separate install |

Sparse matrices are essential for GNN adjacency, TF-IDF feature matrices, and large-scale recommendation systems. `sparse_matmul_dense(sp, vec)` operates directly on DSL-Lang tensors — the result feeds into `linear`, `softmax`, or any other `core.nn` function with no conversion.

### 2.8 Color Science in a Compiled Stdlib (v1.7.0)

| Language | Color science |
|---|---|
| **DSL-Lang** | `core.color` — RGB↔HSV↔L\*a\*b\*, hex, normalize, grayscale, blend — compiled |
| Python | `colorsys` (partial, no Lab), `colormath` / `scikit-image` — separate packages |
| Julia | `Colors.jl` — separate package |
| Rust | `palette` crate — separate dependency |
| R | `colorspace` package — separate install |

`color_grayscale_tensor(img)` accepts shape `[H, W, 3]` and returns `[H, W]` — a full CV preprocessing step in one call. `color_normalize(img) |> color_brightness(factor=1.2)` works as a pipeline. No `pip install`, no dtype cast.

### 2.5 Graph Algorithms in a Compiled Stdlib (v1.6.0)

| Language | Graph algorithms |
|---|---|
| **DSL-Lang** | `core.graph` — BFS, DFS, Dijkstra, topological sort, PageRank, connected components — compiled |
| Python | `networkx` — separate package (~1MB, pure Python) |
| Julia | `Graphs.jl` — separate package |
| Rust | `petgraph` crate — separate dependency |
| R | `igraph` — separate package |

Graph algorithms are critical for GNN preprocessing, dependency resolution, and pipeline DAGs. DSL-Lang is the only language in the DS/ML space where `graph_bfs`, `graph_page_rank`, and `graph_topo_sort` work without installing anything extra.

### 2.4 Pure-Rust Crypto — Zero Native Dependencies

`core.crypto` implements SHA-256, SHA-512, MD5, Base64, and UUID v4 in pure Rust with no C FFI, no OpenSSL, no system library. This means:
- Cross-compilation to all targets (ARM64, WASM, MUSL) works with zero additional setup
- No OpenSSL version conflicts
- Auditable: the entire implementation is in `src/codegen/mod.rs`

Python's `hashlib` wraps OpenSSL (system library dependency). Rust's `ring` and `sha2` crates work similarly — they exist, but they are dependencies a user must add.

---

## 3. Reproducibility: Single Seed for All Randomness

### The Python Problem

A fully reproducible ML experiment in Python requires:
```python
import random; random.seed(42)
import numpy as np; np.random.seed(42)
import torch; torch.manual_seed(42)
import os; os.environ['PYTHONHASHSEED'] = '42'
```
Four separate seed calls, across four different RNG states. Missing any one of them produces different results.

### DSL-Lang Solution

```dsl
random_seed(42)
```

One call seeds the single `thread_local` Xorshift64 PRNG that backs **all** of:
- `random_uniform`, `random_normal`, `random_int` (scalar sampling)
- `random_uniform_tensor`, `random_normal_tensor` (tensor sampling)
- `bootstrap_ci` (resampling in stats)
- `dropout` (mask generation in core.nn)
- Any future stdlib function that needs randomness

This is a deliberate design decision (documented in `docs/DECISIONS.md`, v1.5.0, Decision 1).

---

## 4. Multi-Paradigm with ML as a First-Class Paradigm

DSL-Lang supports four paradigms:
1. **Imperative** — mutable variables, loops
2. **Object-Oriented** — structs, impl blocks, operator overloading
3. **Functional** — closures, pipeline operator, map/filter/reduce, ADTs
4. **Declarative** — `query`/`where` reserved (planned)

None of the four paradigms is ML-specific. But DSL-Lang adds a fifth cross-cutting axis: **ML-native**. Tensors, autodiff, GPU dispatch, and the entire `core.*` stdlib are designed as a coherent system, not bolted on.

Python added ML via NumPy (2006), SciPy (2001), and eventually PyTorch (2016) — each with separate APIs. DSL-Lang's ML features share a single type system, a single tensor representation, and a single PRNG.

---

## 5. Static Types with Full Inference — Best of Both Worlds

| Language | Type discipline |
|---|---|
| Python | Dynamic; type hints are advisory, not enforced |
| Julia | Dynamic with optional annotations; JIT specializes |
| R | Dynamic |
| Rust | Static; verbose without inference in practice |
| **DSL-Lang** | Static Hindley-Milner; you rarely write annotations; type errors are compile-time |

You get Python's ergonomics (rarely write types) with Rust's safety (type errors before runtime). The shape extension (`tensor[float, 3, 4]`) means dimension mismatches in matrix operations are caught before your 4-hour training run starts.

---

## 6. Native Compilation with Python-Like Syntax

| Language | Syntax | Performance |
|---|---|---|
| Python | Friendly | Interpreted (~30ms for factorial) |
| Rust | Verbose | Native (~4ms for factorial) |
| **DSL-Lang** | Python-like (`#` comments, optional semicolons, `let`) | Native LLVM (~2.9ms for factorial — 10.6x faster than Python) |

DSL-Lang is the only language in this space that combines Python-like readability with LLVM-native performance. There is no "prototype in Python, rewrite in C++" step.

---

## 7. Zero-Dependency Distribution

The base DSL-Lang binary (`dsl-lang` without `--features llvm`) has no mandatory runtime dependencies. The LLVM backend is feature-gated (`--features llvm`). Cross-platform installers (Homebrew, Winget, Chocolatey, `curl|sh`, `.deb`, `.rpm`, `.pkg`, NSIS `.exe`) are all generated from a single GitHub Actions matrix.

---

## 8. Integrated Toolchain

Shipped as part of the language itself (not separate packages):

| Tool | Command |
|---|---|
| Formatter | `dsl-lang --fmt` |
| Linter | `dsl-lang --lint` |
| LSP server | `dsl-lang --lsp` (diagnostics, hover, completion, formatting) |
| Jupyter kernel | `dsl-jupyter` binary (ZMQ wire protocol) |
| Documentation generator | `dsl-lang --doc` / `--html` (from `##` doc comments) |
| Package manager | `dsl-pkg` binary |
| REPL | `dsl-lang` (interactive mode) |

In Python's ecosystem, each of these is a separate project (`black`, `ruff`, `pylsp`, `ipykernel`, `pdoc`, `pip`). In DSL-Lang they share the same AST, type system, and module loader — no version skew, no separate install steps.

---

## Summary Table

| Differentiator | DSL-Lang | Python | Julia | Rust | R |
|---|---|---|---|---|---|
| `grad()` as a keyword | **Yes** | Library | Library/macro | Library | No |
| Tensor shape types | **Yes** (compile-time) | No | Partial | No | No |
| Full linalg stdlib (SVD, eig, solve) | **Yes** (no install) | `numpy` (separate) | `LinearAlgebra.jl` (separate) | `ndarray-linalg` | `base` (partial) |
| `@gpu` in grammar | **Yes** | Library decorator | Macro | Library | No |
| Signal processing in compiled stdlib | **Yes** (no install) | `scipy.signal` | `DSP.jl` | `rustfft` | `signal` pkg |
| Graph algorithms in compiled stdlib | **Yes** (no install) | `networkx` | `Graphs.jl` | `petgraph` | `igraph` |
| Interpolation in compiled stdlib | **Yes** (no install) | `scipy.interpolate` | `Interpolations.jl` | `interp` crate | Partial (`approx`) |
| Sparse matrices in compiled stdlib | **Yes** (no install) | `scipy.sparse` | `SparseArrays.jl` | `sprs` crate | `Matrix` pkg |
| Color science in compiled stdlib | **Yes** (no install) | `colormath`/`scikit-image` | `Colors.jl` | `palette` crate | `colorspace` pkg |
| TF-IDF → native Tensor | **Yes** | Conversion needed | N/A | N/A | N/A |
| Linear-time regex guarantee | **Yes** | No | No | Yes (via crate) | No |
| Single seed for all randomness | **Yes** | No (4 seeds) | Partial | N/A | Partial |
| Pure-Rust crypto (no OpenSSL) | **Yes** | No | No | Via crate | No |
| NLP in compiled stdlib | **Yes** | Separate packages | No | Separate crates | Separate packages |
| Static types + full inference | **Yes** | No | No | Yes (verbose) | No |
| Native speed + Python syntax | **Yes** | No | JIT only | No | No |
| Integrated formatter/linter/LSP | **Yes** | Separate tools | Separate tools | Separate tools | Separate tools |

---

## How to Update This Document

When adding or changing a feature that affects competitive positioning:

1. Identify which section(s) it belongs to
2. Update the relevant comparison table row
3. Add a new section if the differentiator doesn't fit existing categories
4. Update the Summary Table at the bottom
5. Update the **Last updated** date and version at the top

This is required by the Uniqueness Rule in `CLAUDE.md`.
