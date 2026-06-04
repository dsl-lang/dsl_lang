# CLAUDE.md — DSL-Lang Programming Language

## Documentation Rule

**IMPORTANT:** After every new decision, update, architectural change, or any major decision:

### Internal docs (developer-facing):
1. Update `docs/DECISIONS.md` with the decision, rationale, and date
2. Update `docs/ARCHITECTURE.md` if the compiler pipeline or module structure changed
3. Update `docs/LANGUAGE_SPEC.md` if syntax or semantics changed
4. Update `docs/DEVELOPMENT.md` if build steps, test counts, or project structure changed
5. Update this file (`CLAUDE.md`) if project status, phase, or instructions changed

### Product docs (user/enterprise-facing):
6. Update `docs/product/USER_GUIDE.md` if any user-facing syntax, feature, or behavior changed
7. Update `docs/product/GETTING_STARTED.md` if installation, setup, or first-run experience changed
8. Update `docs/product/EXAMPLES.md` with new example code when new features are added
9. Update `docs/product/FAQ.md` if new common questions or errors arise
10. Update `docs/product/ROADMAP.md` when feature status changes (planned → in progress → done)
11. Update `docs/product/CHANGELOG.md` with all user-visible changes per release

Never skip documentation updates. They are as important as the code changes themselves.

---

## Research Paper Rule

**IMPORTANT:** The `research_paper/` folder is **local-only** and must **never be committed or pushed** to the repository.

- Never `git add research_paper/` or any file inside it
- Never include `research_paper/` in any commit
- It is already (or must be) listed in `.gitignore`
- This folder contains unpublished academic work — treat it as private at all times

---

## Commit Message Rule

**IMPORTANT:** Never include `Co-Authored-By: Claude Sonnet 4.6 <noreply@anthropic.com>` (or any Claude/Anthropic co-author line) in any commit message. Keep commit messages clean with just the subject and body.

---

## Citation Rule

**IMPORTANT:** Whenever any technique, algorithm, syntax idea, library, standard, or external resource from the web or literature is used or referenced:

1. Add a numbered entry to `docs/product/CITATIONS.md` with:
   - Full source (author, title, year, URL or DOI)
   - License (if applicable)
   - What was used and where in the codebase it applies
2. Keep entries grouped by category (Compiler Design, Language Design, Tools, Standards)
3. This applies to: algorithms, design patterns, syntax inspiration, external libraries, standards (IEEE, Unicode, etc.), documentation formats, and any web resource consulted

Never use external material without citing it. This is required for legal, academic, and professional integrity.

---

## Uniqueness Rule

**IMPORTANT:** Whenever a feature is added, changed, or removed that affects what makes DSL-Lang different from other languages (Python, Julia, R, Rust, etc.):

1. Update `docs/product/UNIQUENESS.md` to reflect the change:
   - Add new differentiators when unique features land
   - Update existing entries if behavior or scope changes
   - Remove or downgrade entries if a gap is closed by another language
2. Focus on: language-level features (vs library-level in competitors), cross-cutting integrations (e.g. TF-IDF returning a native `Tensor`), stdlib design philosophy, and reproducibility/ergonomics wins

This document is the single source of truth for communicating DSL-Lang's competitive edge to users, contributors, and evaluators.

---

## Project Overview

We are building **DSL-Lang**, a new programming language from scratch, designed specifically for **Data Science and Machine Learning** workloads.

### Core Design Goals

- **Primary purpose:** Data science / ML
- **Paradigms:** Multi-paradigm — Imperative/Procedural, Object-Oriented, Functional, and Logic/Declarative
- **Execution model:** Compiled to native code via **LLVM** (tree-walking interpreter + LLVM codegen)
- **Type system:** Static with type inference (Hindley-Milner extended with tensor shape types)
- **Memory model:** Garbage collected (friendlier for DS workloads)

---

## Current Status (as of 2026-04-02, updated for v2.0.0)

### What's implemented

| Component | Status | File(s) |
|---|---|---|
| Lexer | Done | `src/lexer/mod.rs`, `src/lexer/token.rs` |
| Parser | Done | `src/parser/mod.rs` |
| AST | Done | `src/ast/mod.rs` |
| Semantic analysis | Done | `src/sema/mod.rs` |
| Type inference | Done | `src/types/mod.rs`, `src/types/infer.rs` |
| Interpreter | Done | `src/codegen/mod.rs` |
| REPL | Done | `src/main.rs` |
| LLVM codegen | Done (core subset + structs/enums/closures + DWARF debug info + NVPTX/PTX emission) | `src/codegen/llvm.rs` |
| GC runtime | Done | `runtime/gc.c`, `build.rs` |
| Package manager | Done (v1 — local path deps) | `dsl-pkg/src/main.rs` |
| Formatter | Done | `src/fmt/mod.rs` |
| Linter | Done | `src/lint/mod.rs` |
| LSP server | Done (diagnostics, hover, formatting, completion) | `src/lsp/mod.rs` |
| DAP debugger | Done (breakpoints, step over/in/out, stack frames, variable inspection, output events) | `src/dap/mod.rs` |
| Jupyter kernel | Done (ZMQ wire protocol, persistent state, plot HTML) | `dsl-jupyter/src/` |
| Doc generator | Done (`--doc` flag, `##` doc comments, Markdown + HTML output) | `src/doc/mod.rs` |

### Working features

- Variables (`let`, `let mut`), assignment
- Functions with recursion, closures, nested functions
- While/for loops with break/continue
- Arrays with indexing and concatenation
- Pipeline operator (`|>`)
- Pattern matching (`match`) with literal, variable, wildcard, and constructor patterns
- Structs with instantiation, field access, and method calls via impl blocks
- Operator overloading via magic methods (`__add__`, `__sub__`, `__mul__`, `__neg__`, `__eq__`, etc.)
- Enums/ADTs: variant construction (`Shape::Circle(5.0)`), pattern matching on variants
- Built-in `Option` (Some/None) and `Result` (Ok/Err) with `unwrap`, `is_some`, `is_ok`
- Module system: `import "path.dsl"` with relative path resolution, circular import prevention
- Traits, impl blocks (parsed)
- Builtins: `show`, `len`, `push`, `range`, `type_of`, `to_string`, `to_int`, `to_float`, `input`, `map`, `filter`, `reduce`, `unwrap`, `is_some`, `is_ok`
- Tensor builtins: `tensor`, `zeros`, `ones`, `tensor_shape`, `reshape`, `transpose`, `matmul`, `arange`, `linspace`, `sum`, `mean`, `max_val`, `min_val`, `flatten`, `eye`, `dot`
- `core.data` builtins: `read_csv`, `read_json`, `read_excel`, `write_csv`, `write_json`, `df_shape`, `df_column`, `df_head`
- `core.plot` builtins: `plot_line`, `plot_bar`, `plot_scatter`, `plot_hist`, `plot_save`, `plot_show` — generates self-contained HTML+SVG, no external deps
- `core.parallel` builtins: `parallel_map`, `parallel_reduce`, `pfor`, `num_threads` — OS-thread parallelism via `std::thread::scope`
- Semantic analysis: scope checking, mutability, arity, break/continue validation (including all tensor builtins)
- Hindley-Milner type inference with let-polymorphism
- Tensor shape types with dimension variable unification and shape checking for `matmul`/`dot`/`eye`
- Tensor type inference: all 16 tensor builtins have registered type signatures; element-wise ops check shape matching; indexing `t[i]` returns correct element/sub-tensor type; broadcasting returns broadcasted result type
- Type annotations (optional, enforced when present); `tensor[float, 3, 4]` syntax now fully parsed
- Numeric promotion (int + float → float) in type checker
- **NumPy-style broadcasting**: right-aligned shape broadcasting for element-wise tensor ops; `[3,1] + [3,4]` → `[3,4]`
- **Tensor slicing**: `t[0:3, :]`, `t[::2]`, `t[:, 1]`, multi-axis `start:stop:step`; integer index collapses axis; `ColonColon` token handled for `::step`
- LLVM native compilation: int/float/bool, arithmetic, comparisons, variables, if/else, while/for loops, functions, show(), to_int/to_float, strings (variables, concatenation, equality, indexing, len), arrays (literals, indexing, concatenation, iteration, len, show), pipeline operator, match expressions (int/bool/string with wildcard and variable binding), lambdas/closures (non-capturing, function pointers, indirect calls), capturing closures (global variable lifting, snapshot semantics, free variable analysis, adder factory pattern), structs (declaration, instantiation, field access with integer fields, methods via impl blocks), enums/ADTs (tagged union representation, constructor patterns in match, built-in Option/Result pre-registered, custom enums)
- Enhanced error messages: "Did you mean?" suggestions via Levenshtein distance, improved arity mismatch hints
- Garbage collection in compiled mode: conservative mark-and-sweep GC via C runtime (`runtime/gc.c`), automatic for all heap allocations (strings, arrays)

- **String interpolation**: `"Hello {name}!"` — expressions inside `{…}` evaluated at runtime
- **Triple-quote strings**: `"""multi-line content"""` — newlines are literal
- **`panic()` / `assert()` / `assert_eq()` builtins** — runtime assertions and panics
- **`?` operator**: postfix propagation of `Err`/`None`; unwraps `Ok`/`Some`
- **Named function arguments**: `foo(x=1, y=2)` — reordered to match parameter declaration order
- **Parser error recovery**: collects all parse errors; `synchronize()` skips to next safe token boundary
- **`core.nn` builtins**: `relu`, `leaky_relu`, `sigmoid`, `tanh_act`, `softmax`, `linear`, `mse_loss`, `cross_entropy`, `dropout`, `batch_norm`
- **`core.optim` builtins**: `sgd_step`, `adam_init`, `adam_step`, `clip_grad`, `l2_reg`
- **`core.math` builtins**: `floor`, `ceil`, `sqrt`, `cbrt`, `pow_f`, `abs_f`, `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `atan2`, `log`, `log2`, `log10`, `exp`, `gcd`, `lcm`, `factorial_i`, `degrees`, `radians`, `clamp`, `sign`, `hypot`, `round_to`, `isnan`, `isinf`, `pi`, `e_const`, `inf_const`, `tau`
- **`core.string` builtins**: `str_split`, `str_join`, `str_strip`, `str_lstrip`, `str_rstrip`, `str_upper`, `str_lower`, `str_capitalize`, `str_replace`, `str_find`, `str_contains`, `str_startswith`, `str_endswith`, `str_count`, `str_repeat`, `str_pad_left`, `str_pad_right`, `str_reverse`, `str_is_numeric`, `str_is_alpha`, `str_trim_to`, `str_chars`, `str_words`, `str_lines`, `str_to_bytes`, `str_from_bytes`
- **`core.datetime` builtins**: `dt_now`, `dt_today`, `dt_parse`, `dt_format`, `dt_diff_days`, `dt_diff_secs`, `dt_add_days`, `dt_sub_days`, `dt_add_hours`, `dt_sub_hours`, `dt_timestamp`, `dt_from_timestamp`, `dt_year`, `dt_month`, `dt_day`, `dt_hour`, `dt_minute`, `dt_second`, `dt_weekday`, `dt_is_leap_year`, `dt_days_in_month`
- **`core.collections` builtins**: `counter`, `group_by`, `zip_arrays`, `unzip`, `flatten_deep`, `unique`, `chunk`, `windows`, `take`, `drop_n`, `take_while`, `drop_while`, `partition`, `frequency`, `sorted_by_key`, `min_by`, `max_by`, `enumerate_array`, `interleave`, `dict_new`, `dict_get`, `dict_set`, `dict_keys`, `dict_values`, `dict_has`
- **Parser fix**: `tensor`/`grad` usable as variable names (contextual keywords)
- **`core.random` builtins**: `random_seed`, `random_uniform`, `random_int`, `random_normal`, `random_exponential`, `random_bernoulli`, `random_choice`, `random_shuffle`, `random_uniform_tensor`, `random_normal_tensor`
- **`core.io` builtins**: `file_read`, `file_write`, `file_append`, `file_exists`, `file_delete`, `file_size`, `path_join`, `path_dirname`, `path_basename`, `path_stem`, `path_ext`, `path_is_file`, `path_is_dir`, `path_abs`, `dir_create`, `dir_list`, `dir_walk`, `env_get`, `env_set`, `env_home`, `env_cwd`
- **`core.stats` advanced builtins** (extended): `median`, `percentile`, `iqr`, `mode_val`, `skewness`, `kurtosis`, `correlation`, `covariance`, `ttest_1samp`, `ttest_ind`, `bootstrap_ci` (+ existing 6)
- **`core.regex` builtins**: `regex_match`, `regex_search`, `regex_find_all`, `regex_groups`, `regex_replace`, `regex_replace_all`, `regex_split`
- **`core.crypto` builtins**: `sha256`, `sha512`, `md5`, `base64_encode`, `base64_decode`, `hex_encode`, `hex_decode`, `uuid_v4`
- **`core.text` builtins**: `text_tokenize`, `text_tokenize_sentences`, `text_normalize`, `text_remove_stopwords`, `text_stem`, `text_ngrams`, `text_bag_of_words`, `text_tfidf`, `text_edit_distance`, `text_cosine_similarity`, `text_jaccard`

### Test count: 484 passing (interpreter suite) / 955 total across all modules (v1.9.0)

---

## ML/DS-Specific Language Features (Design Priorities)

- Native **tensor/array types** with shape types (dependent types lite)
- **Automatic differentiation (AutoDiff)** as a language-level concept — **Done** (`grad()` keyword)
- Pattern matching on data shapes and types
- Lazy evaluation for large dataset pipelines
- SIMD/GPU dispatch hints
- First-class support for numeric types: tensors, matrices, complex numbers, arbitrary precision

---

## Toolchain Decisions

| Component | Choice | Reason |
|---|---|---|
| Implementation language | Rust | Performance, memory safety, pattern matching |
| Compiler backend | LLVM via `inkwell` | Native code, vectorization, GPU targeting |
| Parser strategy | Hand-written recursive descent | Best error messages |
| Output keyword | `show` (not `print`) | User preference, concise |
| Comments | `#` (Python-style) | DS audience familiarity |
| Semicolons | Optional | Scripting ergonomics |

---

## Compiler Architecture

```
Source (.dsl)  -->  Lexer  -->  Parser  -->  Sema  -->  Type Infer  -->  Interpreter/Codegen  -->  Output
                   (tokens)    (AST)       (checks)   (types)          (values)
```

Build order (completed phases marked):

1. [x] **Lexer** — Tokenize source text
2. [x] **Parser** — Build AST from tokens
3. [x] **AST Design** — Model all 4 paradigms
4. [x] **Semantic Analysis** — Name resolution, scope checking, mutability
5. [x] **Type Inference Engine** — Hindley-Milner + tensor shape types
6. [x] **LLVM Codegen** — AST -> LLVM IR -> native binary (basic subset)

---

## Multi-Paradigm Feature Plan

### Imperative/Procedural
- [x] Mutable variables, loops, conditionals, functions
- [x] First-class arrays

### Object-Oriented
- [x] Structs with fields (parsed and evaluated)
- [x] Struct instantiation and field access
- [x] Method calls via impl blocks with `self`
- [x] Traits and impl blocks (parsed)
- [x] Operator overloading (magic methods: `__add__`, `__sub__`, etc.)

### Functional
- [x] First-class functions, closures
- [x] Immutable data by default
- [x] Pattern matching
- [x] Pipeline operator
- [x] `map` / `filter` / `reduce` builtins
- [x] Algebraic Data Types (full evaluation with variant pattern matching)

### Logic/Declarative
- [ ] `query`/`where` keywords (reserved, not implemented)

---

## Standard Library Plan (`core.*`)

| Module | Responsibility |
|---|---|
| `core.tensor` | N-dimensional arrays, reshape, transpose, eye, arange, linspace — **Done** |
| `core.linalg` | matmul, dot, transpose, eye — **Done** |
| `core.stats` | sum, mean, min_val, max_val, std_dev, variance — **Done** |
| `core.autodiff` | Reverse-mode automatic differentiation |
| `core.data` | CSV, JSON, Excel (.xlsx/.xls/.ods) I/O, dataframe primitives — **Done** |
| `core.plot` | Basic visualization |
| `core.parallel` | Data-parallel map, GPU kernel dispatch — **Done** (CPU threads) |
| `core.math` | floor, ceil, sqrt, trig, log, gcd, factorial, clamp, constants — **Done** |
| `core.string` | split, join, strip, case, find, pad, reverse, bytes — **Done** |
| `core.datetime` | parse, format, diff, add, components, leap year, days_in_month — **Done** |
| `core.collections` | counter, group_by, zip, flatten, unique, chunk, dict, sorted_by_key — **Done** |
| `core.random` | seeded PRNG, distributions (uniform, normal, exponential, Bernoulli), tensor sampling — **Done** |
| `core.io` | file read/write/append/delete, path ops (join, basename, ext, walk), env vars — **Done** |
| `core.stats` (advanced) | percentile, IQR, mode, skewness, kurtosis, correlation, t-tests, bootstrap CI — **Done** |
| `core.regex` | RE2-compatible match/search/replace/split/groups (linear time) — **Done** |
| `core.crypto` | SHA-256/512, MD5, base64, hex, UUID v4 (pure Rust) — **Done** |
| `core.text` | tokenize, n-grams, TF-IDF tensor, Porter stemmer, edit distance, cosine/Jaccard — **Done** |
| `core.linalg` (extended) | LU, QR, SVD, solve, det, inv, norm, eig_symmetric (v1.6.0) — **Done** |
| `core.signal` | FFT, IFFT, magnitude, freqs, convolve, correlate, window functions, spectrogram (v1.6.0) — **Done** |
| `core.graph` | BFS, DFS, Dijkstra, topo sort, PageRank, connected components (v1.6.0) — **Done** |
| `core.interp` | linear, nearest, cubic spline, bilinear, resample, smoothstep, extrapolate (v1.7.0) — **Done** |
| `core.sparse` | COO sparse matrix — set/get, to_dense, from_dense, add, scale, transpose, matmul_dense (v1.7.0) — **Done** |
| `core.color` | RGB↔HSV↔Lab, hex, normalize, grayscale tensor, brightness, contrast, blend (v1.7.0) — **Done** |

---

## Tooling Roadmap

- [x] REPL (basic, with persistent state)
- [x] Module system (file-based imports)
- [x] Package manager (v1 — `dsl-pkg` binary, local path deps, `dsl-pkg.toml` manifest)
- [x] LSP server (`--lsp` flag, stdio JSON-RPC, diagnostics + hover + formatting + completion)
- [x] Formatter (`--fmt` flag, AST pretty-printer, `--write` for in-place formatting)
- [x] Linter (`--lint` flag, unused-var/mut/fn + dead-code warnings)
- [x] Jupyter kernel (`dsl-jupyter` binary, ZMQ wire protocol, persistent state, plot HTML output)
- [x] Documentation generator (`--doc` flag, `##` doc comments on fn/struct/enum, Markdown + HTML output)
- [x] Distribution — Homebrew tap, Winget manifest, Chocolatey package, curl|sh + irm installers, NSIS .exe, macOS .pkg, Linux .deb/.rpm
- [x] Debugger integration — DAP server (`--dap` flag, breakpoints, step over/in/out, stack frames, variable inspection, output events)

---

## Performance Goal

**DSL-Lang must be faster than Python and JavaScript for numeric/DS workloads.**

### Baseline benchmark (2026-03-25) — `examples/factorial_benchmark/`

**Method:** Full process startup + execution, 1000 runs each — fair apples-to-apples comparison.
**Benchmark:** compute 100! iteratively.

| Language | Avg wall time | vs DSL |
|---|---|---|
| **DSL-Lang (LLVM native)** | **~2.9 ms** | — |
| **Rust (native, -O)** | **~4.0 ms** | DSL is 1.4x faster |
| **Python** | **~30.9 ms** | DSL is 10.6x faster |
| **JavaScript (Node.js)** | **~47.5 ms** | DSL is 16.4x faster |

**Result: DSL-Lang already beats Python (10.6x) and JavaScript (16.4x) in LLVM compiled mode.** It also beats Rust on this benchmark (wall time includes Node/Python runtime startup, but all are measured identically).

**Note:** The old ~15ms measurement was the interpreter (tree-walking) mode including parse/sema/type-check. LLVM compiled mode is the correct target for performance comparisons.

### Performance work items (priority order)

1. ~~**Fix integer overflow in interpreter**~~ — Done. Checked arithmetic promotes to `f64` on overflow. No new dependencies, all 268 tests pass.
2. ~~**Expand benchmark suite**~~ — Done. fibonacci(35), array_sum(1M), matrix_multiply(64x64) added. Each has DSL/Python/JS/Rust reference implementations and a `benchmark.sh` runner.
3. ~~**Profile LLVM output**~~ — Done. `--emit-ir --opt` flag added. Factorial loop: zero heap allocations, all stack. O3 constant-folds `factorial(100.0)` to a compile-time immediate.
4. ~~**LLVM optimization passes**~~ — Done. Upgraded from O2/generic to O3/native CPU. `write_object_file` and linker flags updated. 2.876ms avg (11.6x faster than Python, 16.5x faster than JS). All 268 tests pass.

### Benchmark files

```
examples/factorial_benchmark/
  factorial.py      # Python reference
  factorial.js      # JavaScript (BigInt) reference
  factorial.rs      # Rust reference (compile with rustc -O)
  factorial.dsl     # DSL-Lang (uses 1.0 float to avoid overflow in interp mode)
  benchmark.sh      # Runner script

examples/fibonacci_benchmark/
  fibonacci.py      # Python reference
  fibonacci.js      # JavaScript reference
  fibonacci.rs      # Rust reference
  fibonacci.dsl     # DSL-Lang — iterative fib(35)
  benchmark.sh      # Runner script

examples/array_sum_benchmark/
  array_sum.py      # Python reference
  array_sum.js      # JavaScript reference
  array_sum.rs      # Rust reference
  array_sum.dsl     # DSL-Lang — sum(0..999999)
  benchmark.sh      # Runner script

examples/matrix_multiply_benchmark/
  matrix_multiply.py   # Python reference
  matrix_multiply.js   # JavaScript reference
  matrix_multiply.rs   # Rust reference
  matrix_multiply.dsl  # DSL-Lang — 64x64 integer inner-product trace
  benchmark.sh         # Runner script
```

Run individual benchmarks with:
- `bash examples/factorial_benchmark/benchmark.sh`
- `bash examples/fibonacci_benchmark/benchmark.sh`
- `bash examples/array_sum_benchmark/benchmark.sh`
- `bash examples/matrix_multiply_benchmark/benchmark.sh`

---

## Next Steps

1. ~~**Garbage collector**~~ — Done. Conservative mark-and-sweep GC in `runtime/gc.c`, integrated with LLVM codegen.
2. ~~**Native tensor type**~~ — Done. 16 tensor builtins, shape checking in type system, tensor type annotation syntax.
3. ~~**Fix integer overflow in interpreter**~~ — Done. Checked arithmetic with float promotion on overflow. `factorial(100)` works in interpreter mode. All 296 tests pass.
4. ~~**Performance: beat Python/JS**~~ — Done in LLVM mode. DSL is 10.6x faster than Python, 16.4x faster than JS (2026-03-25 benchmark).
5. ~~**Standard library**~~ — Done. `core.tensor`, `core.linalg`, `core.stats` implemented with import system. New builtins: `std_dev`, `variance`. See `examples/stdlib_demo.dsl`.
6. ~~**Automatic differentiation**~~ — Done. `grad(f, x)` reverse-mode autodiff via Wengert tape for scalars; central finite differences for tensors. Supports `+`, `-`, `*`, `/`, `sin`, `cos`, `exp`, `ln`, `sqrt`, `pow`, lambdas, let-bindings. See `examples/autodiff_demo.dsl`.
7. ~~**`core.data` — file I/O**~~ — Done. `read_csv`, `read_json`, `read_excel`, `write_csv`, `write_json`, `df_shape`, `df_column`, `df_head`. Backed by `csv`, `serde_json`, `calamine` crates. See `examples/data_demo.dsl`.
8. ~~**`core.plot` — visualization**~~ — Done. `plot_line`, `plot_bar`, `plot_scatter`, `plot_hist`, `plot_save`, `plot_show`. Generates self-contained HTML+SVG with zero external dependencies. Opens in browser via `plot_show()`. See `examples/plot_demo.dsl`.
9. ~~**`core.parallel` — data-parallel map/reduce**~~ — Done. `parallel_map`, `parallel_reduce`, `pfor`, `num_threads`. Real OS-thread parallelism via `std::thread::scope` with chunked work distribution. See `examples/parallel_demo.dsl`.
10. ~~**Package manager (v1)**~~ — Done. `dsl-pkg` binary crate at `dsl-pkg/`. Cargo workspace with `resolver = "2"`. Commands: `init`, `add`, `build`, `run`, `check`, `fmt`, `list`, `help`. Local path dependencies only in v1; registry downloads planned for v2.
11. ~~**DWARF debug info**~~ — Done. `--compile -g` emits DWARF 5 via inkwell DIBuilder. Every function gets a `DISubprogram`, every statement emits a `DILocation`. Breakpoints by `file:line` work in lldb/gdb. Completes v0.3.0.
12. ~~**NumPy-style broadcasting**~~ — Done. Right-aligned shape broadcasting for all element-wise tensor ops. `[3,1] + [3,4]` → `[3,4]`; `arange(4) + zeros([2,4])` → `[2,4]`. Broadcasting propagated through type inference. 4 new tests.
13. ~~**Tensor slicing syntax**~~ — Done. `t[0:3, :]`, `t[::2]`, `t[:, 1]`, multi-axis `start:stop:step`. Integer index collapses axis. New `TensorIndex` AST node + `IndexArg` enum. `ColonColon` token (used for enum variants) handled in slice parser. All passes (sema/type/fmt/lint/llvm) updated. 7 new tests. **Completes v0.4.0.**
14. ~~**Higher-order derivatives**~~ — Done. Nested `grad()` calls now work: `grad(fn(x) -> grad(fn(y) -> f(y), y), x)` computes second derivatives. Added `TapeOp::GradNode(point_idx, local_deriv)` which stores `d(grad)/d(point)` computed via central finite differences of the inner grad, allowing the outer backward pass to chain correctly. `trace_expr_on_tape` now handles `Expr::Grad`. 5 new tests (d²x³/dx²=6x, d²x²/dx²=2, d²sin/dx², d²exp/dx²). **Completes v0.5.0.**
15. ~~**`@gpu` and `@simd` annotations**~~ — Done. Full annotation pipeline: `At` token in lexer, `parse_annotations()` in parser, `Annotation` enum + `annotations` field on `FnDecl` in AST, sema validation (unknown annotations error), interpreter CPU-fallback warning for `@gpu`, LLVM emits `vectorize-loops`/`prefer-vector-width` attributes for `@simd`. 6 new tests. **Completes v0.6.0.**
16. ~~**Documentation generator**~~ — Done. `--doc` CLI flag emits Markdown or HTML documentation from `##` doc comments placed before `fn`/`struct`/`enum` declarations. `src/doc/mod.rs` implements `generate_markdown()`, `generate_html()`, and lightweight `md_to_html()` with no external deps. Formatter preserves `##` comments. 7 new tests (324 total). **Completes v1.0.0.**
17. ~~**GPU/NVPTX real kernel dispatch**~~ — Done. `emit_ptx()` emits PTX assembly from `@gpu`-annotated functions via NVPTX LLVM backend. `compile_to_binary()` auto-emits `.ptx` alongside native binary. `--emit-ptx <file>` CLI flag added. **Completes v0.7.0.**
18. ~~**CUDA driver dispatch**~~ — Done. `runtime/cuda_launch.c` shim dynamically loads `libcuda.so` at runtime (zero CUDA SDK at compile time). `emit_cuda_dispatch_wrapper()` generates LLVM IR wrappers that try CUDA first, fall back to CPU impl. Temp-file stub prevents linker errors on non-CUDA builds. 5 new tests. **Completes v0.7.1.**
19. ~~**Distribution (v1.1.0)**~~ — Done. Homebrew tap formula (`installer/homebrew/dsl-lang.rb`), Winget manifest (`installer/winget/DSLLang.DSLLang.yaml`), Chocolatey package (`installer/chocolatey/`). All `YOUR_ORG` placeholders replaced with `samantsagar/dsl_language`. Release workflow auto-patches SHA256 checksums into manifests. CI runs on `feature/**` branches. **Completes v1.1.0.**
20. ~~**Language polish (v1.2.0)**~~ — Done (branch: `feature/v1.2.0-language-polish`). String interpolation (`"Hello {name}!"`), triple-quote strings (`"""..."""`), `panic()`/`assert()`/`assert_eq()` builtins, `?` operator for Result/Option propagation, named function arguments (`foo(x=1, y=2)`), parser error recovery (multi-error collection). 18 new tests (275 interpreter suite). **Completes v1.2.0 core.**
21. ~~**`core.nn` and `core.optim` (v1.3.0)**~~ — Done. `relu`, `leaky_relu`, `sigmoid`, `tanh_act`, `softmax`, `linear`, `mse_loss`, `cross_entropy`, `dropout`, `batch_norm` in `core.nn`; `sgd_step`, `adam_init`, `adam_step`, `clip_grad`, `l2_reg` in `core.optim`. Parser fix: `tensor`/`grad` as contextual keywords (usable as variable names). 21 new tests (296 interpreter suite). See `examples/nn_demo.dsl` and `examples/optim_demo.dsl`. **Completes v1.3.0.**
22. ~~**General-purpose standard library packages (v1.4.0)**~~ — Done (branch: `feature/v1.4.0-stdlib-packages`). Four new core packages: `core.math` (34 builtins — trig, logs, roots, rounding, integer math, constants), `core.string` (26 builtins — split/join, case, search, padding, bytes), `core.datetime` (21 builtins — parse, format, arithmetic, components, calendar utils), `core.collections` (26 builtins — counter, group_by, zip, flatten, dict, chunk, windows, sorted_by_key, min/max_by, etc.). No new crate dependencies — datetime uses pure Rust integer math (Howard Hinnant civil algorithm). All passes updated (sema, type inference). 4 new demo files. All 296 tests pass. **Completes v1.4.0.**
23. ~~**DS/ML essentials standard library (v1.5.0)**~~ — Done (branch: `feature/v1.5.0-stdlib-packages`). Six new packages: `core.random` (seeded Xorshift64 PRNG, 10 builtins — solves ML reproducibility, one `random_seed(n)` seeds everything), `core.io` (file system + path + env, 20 builtins — pure `std::fs`/`std::path`, zero new crate deps), `core.stats` advanced (11 new builtins — percentile, IQR, mode, skewness, kurtosis, correlation, covariance, Welch t-tests, bootstrap CI), `core.regex` (7 builtins — RE2-compatible linear-time matching via `regex` crate), `core.crypto` (8 builtins — SHA-256/512, MD5, base64, hex, UUID v4, pure Rust no external C), `core.text` (11 builtins — tokenization, n-grams, bag-of-words, TF-IDF returning native tensors, Porter stemmer, edit distance, cosine/Jaccard similarity; first NLP primitives in a compiled language stdlib). All passes updated (sema, type inference). 6 new demo files. 58 new tests. **354 total tests pass. Completes v1.5.0.**
24. ~~**Advanced math, signal processing, graph algorithms (v1.6.0)**~~ — Done (branch: `feature/v1.6.0-stdlib-packages`). Three new packages: `core.linalg` extended (9 new builtins — LU, QR, SVD, solve, det, inv, norm, eig_symmetric; pure Rust Jacobi iteration; fills the compile-time shape-checking claim with real ops), `core.signal` (10 builtins — Cooley-Tukey radix-2 FFT, IFFT, magnitude, freqs, convolve, correlate, Hann/Hamming/Blackman windows, STFT spectrogram; first signal processing in a compiled language stdlib), `core.graph` (16 builtins — graph_new/add_node/add_edge, BFS, DFS, Dijkstra shortest path, Kahn topological sort, connected components, PageRank; immutable-update style, zero deps). All passes updated (sema, type inference, register_builtins). Zero new Cargo dependencies. 27 new tests. **381 total tests pass. Completes v1.6.0.**
25. ~~**Interpolation, sparse matrices, color science (v1.7.0)**~~ — Done (branch: `feature/v1.7.0-stdlib-packages`). Three new packages: `core.interp` (12 builtins — piecewise linear, nearest, natural cubic spline via Thomas algorithm, bilinear, resample, smoothstep, extrapolate, grid generation; first interpolation in a compiled DS stdlib), `core.sparse` (14 builtins — COO format sparse matrix create/set/get/to_dense/from_dense/add/scale/transpose/matmul_dense; immutable-update style, zero deps), `core.color` (14 builtins — RGB↔HSV, RGB↔CIE L*a*b* with D65 illuminant, hex parsing, tensor normalize/denormalize/invert/brightness/contrast/grayscale/blend; first color science package in a compiled DS/ML stdlib). All passes updated (sema, type inference, register_builtins). Zero new Cargo dependencies. 30 new tests. **411 total tests pass. Completes v1.7.0.**
26. ~~**Type system completeness (v1.8.0)**~~ — Done (branch: `feature/v1.8.0-type-system`). Generic type parameters (`fn identity<T>(x: T) -> T`), trait bounds (`fn foo<T: Display + Eq>(x: T)`), `where` clause syntax, `@derive(Display, Eq, Clone, Debug, Hash, Default)` annotations on structs with auto-generated methods (display formatting, clone, equality), trait conformance checking in sema (impl blocks validated against declared trait method signatures), associated types in traits (`type Item;`), associated type definitions in impl blocks (`type Item = int`). 53 new tests. **464 interpreter / 935 total tests pass. Completes v1.8.0.**
27. ~~**Pattern matching polish (v1.9.0)**~~ — Done (branch: `feature/v1.8.0-type-system`). Struct patterns (`Point { x, y } ->`), guard clauses (`n if n > 0 ->`), or-patterns (`1 | 2 | 3 ->`), struct destructuring `let` (`let Point { x, y } = p`), exhaustiveness warning (sema emits stderr warning when no catch-all arm). All five features implemented across AST, parser, interpreter, sema, type inference, formatter, and linter. 20 new tests. **484 interpreter / 955 total tests pass. Completes v1.9.0.**
28. ~~**DAP debugger (v2.0.0)**~~ — Done (branch: `feature/v2.0.0-dap-debugger`). Full Debug Adapter Protocol server (`src/dap/mod.rs`): breakpoints, step over/in/out, continue, pause, stack frames, scopes, variable inspection (locals + globals), evaluate, output events, `stopOnEntry`. Debug hook in interpreter (`set_debug_hook`, `stmt_line`, `collect_debug_vars`, call-stack push/pop in `call_function`). `--dap` CLI flag. `serde` dependency added. **491 tests pass. Completes v2.0.0.**

---

## Documentation

### Internal docs (developer-facing)

| File | Purpose |
|---|---|
| `CLAUDE.md` | This file — project context for Claude Code |
| `docs/ARCHITECTURE.md` | Compiler pipeline, module design, stage details |
| `docs/LANGUAGE_SPEC.md` | Language syntax and semantics reference |
| `docs/DEVELOPMENT.md` | Build instructions, testing, project structure |
| `docs/DECISIONS.md` | Design decision log with rationale |

### Product docs (user/enterprise-facing)

| File | Purpose |
|---|---|
| `docs/product/README.md` | Index of all product documentation |
| `docs/product/GETTING_STARTED.md` | Installation, first program, REPL tutorial |
| `docs/product/USER_GUIDE.md` | Complete language guide (15 chapters) |
| `docs/product/EXAMPLES.md` | Real-world code examples and patterns |
| `docs/product/FAQ.md` | Common questions and troubleshooting |
| `docs/product/ROADMAP.md` | Feature timeline from v0.1 to v1.0 |
| `docs/product/CHANGELOG.md` | Version history and release notes |
| `docs/product/CITATIONS.md` | Attribution for all external references |

---

## Reference Resources

- *Crafting Interpreters* — Robert Nystrom
- *Engineering a Compiler* — Cooper & Torczon
- *Types and Programming Languages (TAPL)* — Benjamin Pierce
- LLVM Kaleidoscope Tutorial
- *Implementing Functional Languages* — Peyton Jones

---

## Instructions for Claude Code

- This is an **active compiler project** with working code.
- Always prefer **Rust** as the implementation language.
- Use **LLVM via the `inkwell` crate** for code generation (when enabled).
- Follow the compiler phase order: Lexer -> Parser -> AST -> Sema -> Codegen.
- Keep ML/DS use cases in mind when making language design decisions.
- Use idiomatic Rust patterns and avoid unsafe code unless necessary.
- **Always update documentation** after any change (see Documentation Rule above).
- **Always cite external sources** when using techniques, algorithms, or patterns from the web (see Citation Rule above).
- **Always update product docs** when user-facing features change (see Documentation Rule above).
- Run `cargo test` after every change to verify nothing is broken.
- The output keyword is `show`, not `print`.
