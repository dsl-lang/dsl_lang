# Design Decision Log

This file records architectural and language design decisions with rationale. Newest entries first.

---

## 2026-04-03: Exclude Windows from LLVM full build in CI and release

**Decision:** Remove `windows-latest` from the `test-full` CI matrix and remove the Windows `full` variant from the release matrix. Windows remains in the base (no LLVM) build matrix.

**Rationale:** The official LLVM prebuilt tarball for Windows (clang+llvm-*-x86_64-pc-windows-msvc) does not include many LLVM backend libraries (Mips, Lanai, Sparc, MSP430, XCore, AMDGPU, Hexagon, PowerPC, SystemZ, LoongArch). However, inkwell's compiled object file (`cgu.13`) contains call sites to all of these backend initializers unconditionally, regardless of which `target-*` features are selected in Cargo.toml. The MSVC linker cannot resolve these 55 symbols → LNK1120 fatal error. This is a fundamental limitation of how inkwell and llvm-sys interact with partial LLVM distributions on Windows. Building LLVM from source on Windows CI would take 2+ hours per run. The base (interpreter-only) build fully covers Windows correctness; LLVM codegen is primarily a Linux/macOS feature.

**What changed:**
- `.github/workflows/ci.yml`: `test-full` matrix reduced from `[ubuntu-latest, macos-latest, windows-latest]` to `[ubuntu-latest, macos-latest]`. Removed Windows-specific LLVM install and vcpkg steps.
- `.github/workflows/release.yml`: Removed `windows-2022 / full` matrix entry. Removed Windows LLVM install step.

---

## 2026-04-03: Restrict inkwell target features to eliminate unresolved LLVM backend symbols

**Decision:** Replace `features = ["llvm21-1"]` on inkwell with `features = ["llvm21-1", "target-x86", "target-aarch64", "target-arm", "target-nvptx"]`, and replace `Target::initialize_all()` with `Target::initialize_native()` in `write_object_file` and `optimize`.

**Rationale:** inkwell's default when no `target-*` features are specified is `target-all`, which pulls in all LLVM target backends (Mips, Sparc, Hexagon, PowerPC, LoongArch, XCore, MSP430, etc.). This caused 55 LNK2019 unresolved external symbol errors on Windows because the linker required `LLVMMipsCodeGen.lib`, `LLVMSparcCodeGen.lib`, etc. — backend libs that exist in the tarball but weren't all being linked. We only ever compile for the native host (x86/ARM) and NVPTX (GPU). Restricting to just those targets eliminates the entire class of cross-target linker errors across all platforms.

**What changed:**
- `Cargo.toml`: inkwell features now explicitly list `target-x86`, `target-aarch64`, `target-arm`, `target-nvptx` instead of defaulting to `target-all`.
- `src/codegen/llvm.rs`: `Target::initialize_all()` → `Target::initialize_native()` in `write_object_file` and `optimize` (we only ever target the host machine from these paths).

---

## 2026-04-03: Fix Windows LLVM CI — correct download URL, fix transitive link deps

**Decision:** Two fixes to Windows CI for LLVM 21:
1. Percent-encode `+` as `%2B` in the tarball URL; add `$ErrorActionPreference = 'Stop'` and a 100 MB size guard so download failures are caught immediately rather than producing a misleading "No suitable version of LLVM was found" from cargo.
2. Replace the `libxml2s.lib` stub step with a real `vcpkg install libxml2:x64-windows-static zlib:x64-windows-static` step, and add both the LLVM lib dir and the vcpkg lib dir to `rustflags -L` via `.cargo/config.toml`.

**Rationale:** The official `clang+llvm` Windows tarball **does** contain full static LLVM component libs (LLVMCore.lib, LLVMSupport.lib etc.), so the download itself was always the right approach. The actual link failures come from `LLVMSupport.lib`'s transitive dependencies on `libxml2` and `zlib`, which are not in the tarball. `LLVM_SYS_211_PREFER_STATIC` is not a recognized env var in llvm-sys — linking mode is controlled by Cargo features only. vcpkg is pre-installed on `windows-latest` GitHub runners and is the correct way to provide these system deps.

**What changed:**
- `.github/workflows/ci.yml`: URL `+` → `%2B`; `$ErrorActionPreference = 'Stop'`; size check; "Provide libxml2s.lib" step replaced with "Provide transitive LLVM deps" step using vcpkg for libxml2 + zlib + libxml2s.lib alias.

---

## 2026-04-03: Fix Ubuntu LLVM test failure — add -fPIC to compile_to_binary linker command

**Decision:** Add `-fPIC` flag to the `cc` subprocess in `compile_to_binary` (src/codegen/llvm.rs) so that inline-compiled C runtime sources (`gc.c`, `cuda_launch.c`) use PIC-compatible relocations.

**Rationale:** Ubuntu 17.10+ defaults to PIE (Position Independent Executable) binaries. The PIE linker rejects `R_X86_64_32` absolute relocations in any input object file. The LLVM-generated `.o` already used `RelocMode::PIC`, but `gc.c` and `cuda_launch.c` were compiled inline by the `cc` subprocess without `-fPIC`, producing absolute relocations that the linker rejected with "can not be used when making a PIE object". Adding `-fPIC` ensures all compiled C sources produce PIC-compatible relocations. This is a no-op on macOS (PIC is default) and Windows (MSVC ignores unknown flags).

**What changed:**
- `src/codegen/llvm.rs`: added `.arg("-fPIC")` before `-fPIE` in `compile_to_binary`.

---

## 2026-04-03: Fix Windows CI linker error — install libxml2 via vcpkg

**Decision:** Add a `vcpkg install libxml2:x64-windows-static` step before the LLVM install in the `test-full` CI job on Windows, and prepend the vcpkg static lib directory to the `LIB` environment variable.

**Rationale:** The `calamine` crate (Excel reader) transitively requires `libxml2s.lib` at link time on Windows MSVC targets. GitHub-hosted Windows runners do not have this library pre-installed, causing `LNK1181: cannot open input file 'libxml2s.lib'`. vcpkg is pre-installed on GitHub Windows runners at `C:\vcpkg`, so `vcpkg install libxml2:x64-windows-static` is the zero-extra-tooling fix.

**What changed:**
- `.github/workflows/ci.yml`: new "Install libxml2 (Windows)" step in `test-full` job; sets `LIB` to include vcpkg static lib path.

---

## 2026-04-02: Upgrade inkwell and LLVM backend from 18 to 21

**Decision:** Update the LLVM codegen backend from inkwell 0.5 / LLVM 18 to inkwell 0.8 / LLVM 21.

**Rationale:** LLVM 22.1.2 is the latest stable LLVM release, but inkwell (the Rust LLVM bindings) does not yet support it — inkwell 0.8.0 tops out at LLVM 21. LLVM 21 is the highest version we can target today without forking inkwell. Upgrading keeps the compiler on a supported LLVM release and avoids bitrot against an end-of-life LLVM version.

**What changed:**
- `Cargo.toml`: `inkwell` `0.5` → `0.8`, feature flag `llvm18-0` → `llvm21-1`, `llvm-sys` `180` → `211`
- `src/codegen/llvm.rs`: 23 call sites updated — `try_as_basic_value().left()` → `try_as_basic_value().basic()` (inkwell 0.7.0 replaced the `either` crate dependency with purpose-built enums; `Either::left()` → `ValueKind::basic()`)
- `.github/workflows/release.yml`: LLVM install steps updated to LLVM 21.1.2 on Linux (apt), macOS (brew), and Windows (direct LLVM installer download); env vars renamed from `LLVM_SYS_180_*` to `LLVM_SYS_211_*`
- `docs/product/GETTING_STARTED.md`: build instructions updated for LLVM 21 prefix env var

**All 491 tests pass.**

---

## 2026-04-02: License changed to AGPL-3.0-only (dual license model)

**Decision:** Replace `MIT OR Apache-2.0` with `AGPL-3.0-only` and adopt a dual-license model: AGPL-3.0 for open source use, commercial license for proprietary/SaaS use.

**Rationale:** India does not grant software patents (Section 3(k) of the Indian Patents Act). Copyright is the strongest available IP protection. MIT/Apache allowed any company to take the code, build a commercial product, and never pay. AGPL-3.0 requires anyone who deploys DSL-Lang as a service or embeds it in proprietary software to either release their source code under AGPL or purchase a commercial license. This creates a clear revenue path while keeping the language free for the open source and academic community.

**What changed:**
- `Cargo.toml`: `license = "AGPL-3.0-only"`
- `LICENSE`: full AGPL-3.0 text (fetched from gnu.org)
- `LICENSE-COMMERCIAL.md`: commercial licensing terms and contact info
- `NOTICE`: copyright notice with dual-license summary
- `src/main.rs`, `src/lib.rs`: SPDX copyright headers added

---

## 2026-04-02: Installer polish — `dsl` short alias + Windows PowerShell one-liner

**Decision:** Add a `dsl` short alias (symlink on Unix, `.exe` copy on Windows) alongside `dsl-lang` in all distribution channels (bash install script, PowerShell install script, NSIS installer, release `.tar.gz`/`.zip` packages).

**Rationale:** Users who just installed the language should be able to type `dsl script.dsl`, not `dsl-lang script.dsl`. The extra 5 characters are friction, especially for DS users who frequently run short scripts. Keeping `dsl-lang` as the canonical name avoids any naming conflicts while `dsl` provides the ergonomic default. On Unix it is a symlink (no wasted disk space); on Windows it is a copy (symlinks require admin rights on many systems).

**What changed:**
- `install/install.sh`: creates `$BIN_DIR/dsl` symlink pointing to `dsl-lang` after extraction
- `install/install.ps1`: copies `dsl-lang.exe` → `dsl.exe` in the install bin directory
- `installer/windows/setup.nsi`: `CopyFiles` `dsl-lang.exe` → `dsl.exe` at install time; `Delete` it at uninstall time
- `.github/workflows/release.yml`: Unix packages include `dsl` symlink in the `.tar.gz`; Windows packages include `dsl.exe` copy in the `.zip`
- `docs/product/GETTING_STARTED.md`: all examples updated to use `dsl` as the primary invocation

---

## 2026-04-02: v2.0.0 — DAP Debugger (Debug Adapter Protocol)

**Decision:** Implement a full Debug Adapter Protocol server (`src/dap/mod.rs`) with a debug hook wired into the tree-walking interpreter.

**Rationale:** DWARF debug info is already emitted in `--compile -g` mode for native binaries. The interpreter, however, has no debugger support. Adding DAP enables VS Code, nvim-dap, and any DAP-compatible editor to set breakpoints, step through code, and inspect variables in interpreted mode — covering the primary development workflow (scripting, REPL-style iteration) that most DS users use. The protocol is JSON-over-stdio, identical in framing to LSP, so no new transport code is needed.

**Implemented:**

1. **`src/dap/mod.rs`** — Full DAP server:
   - Content-Length framing (identical to LSP wire format)
   - Handles: `initialize`, `launch`, `setBreakpoints`, `configurationDone`, `threads`, `stackTrace`, `scopes`, `variables`, `continue`, `next`, `stepIn`, `stepOut`, `pause`, `evaluate`, `disconnect`, `terminate`
   - Events: `initialized`, `stopped`, `output`, `exited`, `terminated`
   - `DebugState` shared between DAP handler thread and interpreter thread via `Arc<Mutex<>>`
   - `DebugControl` enum: `Continue`, `StepOver`, `StepIn`, `StepOut`, `Terminate`
   - `run_debug_session()`: runs full compiler pipeline then interpreter with debug hook attached
   - Output forwarding: `show()` output forwarded as DAP `output` events to Debug Console
   - Variable inspection: locals (current scope), globals (outermost scope), type inference from string representation

2. **`src/codegen/mod.rs`** — Debug hook integration:
   - `debug_hook: Option<Box<dyn FnMut(...)>>` field on `Interpreter`
   - `debug_call_stack: Vec<(String, u32)>` for stack frame tracking
   - `set_debug_hook()` public method
   - `stmt_line()` helper to extract line from any `Stmt` variant
   - `collect_debug_vars()` collects locals + globals as `Vec<(String, String)>`
   - Hook called at top of `eval_stmt()` — checks breakpoints and step mode, blocks until DAP resumes
   - Push/pop `debug_call_stack` in `call_function()` for accurate stack traces
   - Removed `#[derive(Clone)]` from `Interpreter` (Box<dyn FnMut> is not Clone)

3. **`src/main.rs`** — `--dap` flag added; calls `dap::run_dap_server()`

4. **`src/lib.rs`** — `pub mod dap` exported

5. **`Cargo.toml`** — `serde = { version = "1", features = ["derive"] }` added; version bumped to 2.0.0

**Architecture decision — interpreter-level DAP (not LLVM-level):**
The DAP server debugs interpreted (`.dsl` script) execution, not compiled native binaries. Native binaries already have DWARF info and can be debugged with lldb/gdb directly. Interpreter-level debugging is more useful for the typical DS workflow where users run scripts interactively. The two complement each other.

**Architecture decision — shared state + spin-wait:**
Used `Arc<Mutex<DebugState>>` + a spin-wait loop (5ms sleep) in the debug hook rather than channels or condition variables. This keeps the implementation simple and matches the pause/resume semantics of DAP exactly. For the interpreter's typical use case (pausing at breakpoints during interactive debugging), the latency is imperceptible.

---

## 2026-04-01: v1.9.0 — Pattern Matching Polish

**Decision:** Implement four major pattern matching improvements: struct patterns, guard clauses, or-patterns, and struct destructuring `let`.

**Rationale:** Pattern matching is central to DSL-Lang's functional programming paradigm. The v1.8.0 type system introduced structs with field access; the natural complement is destructuring them in match arms and `let` bindings — the same ergonomic pattern Rust and Scala provide. Guard clauses (`if`) and or-patterns (`|`) reduce boilerplate and make match expressions significantly more expressive for ML use cases (e.g., matching on metric values with range guards).

**Implemented:**

1. **AST** (`src/ast/mod.rs`):
   - `Pattern::Struct { name, fields: Vec<(String, Pattern)>, span }` — struct pattern with optional rename per field
   - `Pattern::Or(Box<Pattern>, Box<Pattern>, Span)` — or-pattern for `1 | 2 | 3`
   - `MatchArm.guard: Option<Expr>` — optional guard expression
   - `Stmt::LetPattern { pattern, value, mutable, span }` — destructuring let
   - `Pattern::span_of()` helper method
   - `expr_span()` public helper function

2. **Parser** (`src/parser/mod.rs`):
   - Split `parse_pattern()` into `parse_pattern()` (handles `|`) and `parse_pattern_atom()` (handles one atom)
   - Struct pattern parsing: `Ident { field, field: rename, ... }`
   - Guard parsing: after pattern, check for `if` before `->` arrow
   - `parse_let_stmt()`: detects `Identifier LBrace` lookahead to parse `LetPattern`
   - `peek_at(offset)` helper method added

3. **Interpreter** (`src/codegen/mod.rs`):
   - `pattern_matches()`: added `Struct` and `Or` variants
   - `bind_pattern()`: added `Struct` and `Or` variants
   - `eval_stmt()`: added `LetPattern` case
   - `eval_expr()` Match: guard evaluation with `continue` on guard failure

4. **Sema** (`src/sema/mod.rs`):
   - `bind_pattern_names_mut()`: handles `Struct`, `Or` patterns
   - `analyze_stmt()`: handles `LetPattern`
   - Exhaustiveness heuristic: warns to stderr when no arm has a catch-all wildcard/ident without a guard

5. **Type inference** (`src/types/infer.rs`):
   - `infer_pattern()`: handles `Struct` and `Or` patterns with fresh type vars
   - `infer_stmt()`: handles `LetPattern`
   - Match arm inference: propagates guard expression through type checker

6. **Formatter** (`src/fmt/mod.rs`): pretty-prints `Struct`, `Or` patterns, guard clauses, `LetPattern`

7. **Linter** (`src/lint/mod.rs`): `collect_refs_in_pattern` and `stmt_span` handle new variants

**Tests:** 20 new tests in `tests_v1_9_0` covering all five features.

**Date:** 2026-04-01

---

## 2026-04-01: v1.8.0 — Generic Type Parameters, Trait Bounds, @derive, Associated Types, where Clauses

**Decision:** Implement proper generic type parameters, trait bounds, trait conformance checking, `@derive` annotations, associated types, and `where` clauses.

**Rationale:** DSL-Lang already parses trait declarations and impl blocks, but they were entirely unenforced. The trait system enables writing generic DS/ML abstractions (e.g., `fn train<M: Model>(model: M)`) — essential for a production-quality language.

**Implemented:**

1. **AST** (`src/ast/mod.rs`):
   - New `TraitBound { type_param, traits }` struct
   - New `GenericParams { params, bounds }` struct
   - `FnDecl`: added `generic_params: Option<GenericParams>` and `where_clause: Vec<TraitBound>`
   - `StructDecl`: added `generic_params: Option<GenericParams>` and `derive_traits: Vec<String>`
   - `TraitDecl`: added `associated_types: Vec<String>` (from `type Item;` declarations)
   - `ImplBlock`: added `associated_type_defs: Vec<(String, TypeAnnotation)>` (from `type Item = int`)
   - `Annotation`: added `Derive(Vec<String>)` variant for `@derive(Display, Eq)`

2. **Parser** (`src/parser/mod.rs`):
   - `parse_generic_params()`: handles `<T>`, `<T: Bound1 + Bound2, U>`
   - `parse_where_clause()`: handles `where T: Bound1 + Bound2`
   - `parse_annotations()`: handles `@derive(Trait1, Trait2)`
   - `parse_fn_decl_with_annotations()`: optional generic params + where clause
   - `parse_struct_decl_with_annotations()`: optional generic params + extract derives
   - `parse_trait_decl()`: handles `type Item;` associated type declarations
   - `parse_impl_block()`: handles `type Item = int` associated type definitions

3. **Sema** (`src/sema/mod.rs`):
   - `Analyzer` now tracks `trait_methods: HashMap<String, Vec<String>>` and `impl_traits: HashMap<String, Vec<String>>`
   - `Item::Trait`: stores required method names
   - `Item::Impl`: checks conformance — emits error for each missing method
   - `Item::Struct`: validates `@derive` trait names against `BUILTIN_DERIVABLE` list + user-defined traits
   - `analyze_fn_decl`: `@derive` is silently accepted (struct-only annotation)

4. **Interpreter** (`src/codegen/mod.rs`):
   - `Interpreter` now has `struct_traits` and `derived_display` fields
   - `Item::Struct`: processes `@derive` — stores derived traits and Display field order
   - Method dispatch: checks `struct_traits` when no user-defined method found:
     - `Display`/`Debug`: `to_string()`, `display()`, `debug()` → formatted string
     - `Clone`: `clone()` → deep copy (Value is Clone)
     - `Eq`/`PartialEq`: `eq(other)` → bool comparison
     - `Default`: `default()` → zero-value struct
   - Generic functions work via duck typing (runtime, no monomorphization needed for interpreter)

**Key design decisions:**
- No `dyn Trait` / vtables — dynamic dispatch deferred to later phase
- `@derive` uses `@` (consistent with `@gpu`, `@simd`)
- Associated types are stored but type inference doesn't enforce them yet (follow-on)
- Generics in interpreter work via duck typing (type params erased at runtime)
- LLVM monomorphization is a future phase

**Test count:** 411 → 464 (interpreter suite); 48 new v1.8.0 tests added across 3 modules

---

## 2026-03-31: v1.7.0 — core.interp, core.sparse, core.color

**Decision:** Add three new stdlib packages targeting computer vision preprocessing, numerical methods, and ML data pipelines — all areas where Python requires separate installs.

### core.interp (12 builtins)

**Rationale:** Interpolation is ubiquitous in DS/ML: signal upsampling, data imputation, texture mapping, animation curves. Python requires `scipy.interpolate`; Julia requires `Interpolations.jl`. Shipping a natural cubic spline (Thomas tridiagonal algorithm, O(n)) and bilinear interpolation makes DSL-Lang usable for sensor fusion and image resizing without any external package.

**Key design:** `interp_resample(signal, factor)` returns a `Value::Tensor`, so it pipelines directly into `fft_magnitude`, `linear`, and other tensor consumers. `interp_cubic_arr(xs, ys, xq)` does the same for bulk query points.

**Implementation:** Pure Rust, zero new dependencies. Thomas algorithm for natural cubic spline. `interp_smoothstep` follows the GLSL `smoothstep` specification.

### core.sparse (14 builtins)

**Rationale:** Sparse matrices are the foundation of TF-IDF weight matrices (connecting `core.text` output to ML layers), GNN adjacency matrices (connecting `core.graph` to `core.nn`), and large-scale recommendation systems. Python requires `scipy.sparse` (~15MB C extension). Shipping COO sparse in stdlib makes the `core.text` → sparse → `core.nn` pipeline zero-install.

**Key design:** Immutable-update style (`sparse_set` returns a new sparse, like `graph_add_node`) matches the `core.graph` pattern. `sparse_matmul_dense(sp, vec)` returns `Value::Tensor` for direct use in neural network layers.

**Implementation:** Stored as `Value::Struct { "Sparse", {rows, cols, data: [[r,c,v], ...]} }`. Zero new dependencies.

### core.color (14 builtins)

**Rationale:** Computer vision is a major ML workload. Color preprocessing (normalize, convert color spaces, extract luma) is done on every image batch. Python requires `scikit-image` or `colormath` for Lab conversions; neither ships with any other DS language stdlib. DSL-Lang is the first compiled language to ship RGB↔HSV↔CIE L*a*b* in the base install.

**Key design:** `color_grayscale_tensor(img)` accepts any tensor with last dim = 3, applies ITU-R BT.601 luma, and removes the channel axis — so `reshape(pixels, [H,W,3]) |> color_grayscale_tensor()` is a one-liner. All tensor operations preserve shape and return `Value::Tensor` directly usable in `core.nn`.

**Implementation:** sRGB linearization + gamma correction for accurate Lab. HSV uses `rem_euclid(360.0)` for correct hue wraparound. Zero new dependencies.

---

## 2026-03-30: v1.6.0 — core.linalg extended, core.signal, core.graph

**Decision:** Add three new stdlib packages that strengthen the UNIQUENESS.md claims and fill genuine gaps compared to Python/Julia/R.

### core.linalg extended (9 new builtins)

**Rationale:** The existing `core.linalg` only had 4 builtins (`matmul`, `dot`, `transpose`, `eye`). UNIQUENESS.md claims compile-time shape checking for matrix operations, but with no `solve`, `inv`, or `det` the claim was thin. The extended package makes the story real.

**Builtins added:**
- `lu_decomp(A)` → `[L, U]` — Doolittle LU factorisation (square matrices)
- `qr_decomp(A)` → `[Q, R]` — modified Gram-Schmidt QR (rectangular matrices)
- `svd(A)` → `[U, S, Vt]` — thin SVD via Jacobi one-sided iteration on A^T A
- `solve(A, b)` → `x` — Gaussian elimination with partial pivoting
- `det(A)` → float — determinant via LU with pivoting
- `inv(A)` → tensor — matrix inverse via Gauss-Jordan
- `norm(x)` → float — Euclidean/Frobenius norm (1-D or 2-D)
- `norm_fro(A)` → float — explicit Frobenius norm (alias for clarity)
- `eig_symmetric(A)` → `[eigenvalues, eigenvectors]` — Jacobi iteration (symmetric only)

**Implementation:** Pure Rust, zero new dependencies. Jacobi eigendecomposition shared between `svd` and `eig_symmetric` via the `jacobi_eigen()` helper.

### core.signal (10 builtins)

**Rationale:** No Python/Julia/R ships signal processing in a compiled stdlib. This is a genuine differentiator for audio ML, time-series, and sensor data workloads. Python requires `scipy.signal` (separate install); R requires `signal`; Julia requires `DSP.jl`.

**Builtins added:**
- `fft(signal)` → `[re_tensor, im_tensor]` — Cooley-Tukey radix-2 DIT FFT (zero-pads to next power of 2)
- `ifft([re, im])` → tensor — inverse FFT (caller gets real part, normalized)
- `fft_magnitude(signal)` → tensor — magnitude spectrum in one call
- `fft_freqs(n, sample_rate)` → tensor — frequency bin values
- `convolve(a, b)` → tensor — 1-D full discrete convolution
- `correlate(a, b)` → tensor — 1-D full cross-correlation (convolve with reversed kernel)
- `window_hann(n)` → tensor — Hann window of length n
- `window_hamming(n)` → tensor — Hamming window
- `window_blackman(n)` → tensor — Blackman window
- `spectrogram(signal, window_size?, hop_size?)` → tensor — STFT magnitude spectrogram (2-D)

**Implementation:** Cooley-Tukey FFT in pure Rust (`fft_inplace`), `next_pow2` helper. Zero new dependencies.

### core.graph (16 builtins)

**Rationale:** Graph algorithms are needed for GNNs, dependency resolution, and tree algorithms. Python requires `networkx` (separate package); Rust requires `petgraph`. DSL-Lang ships graph primitives in the stdlib with zero new dependencies.

**Representation:** Graphs are stored as `Value::Struct { name: "Graph", fields: { nodes: Array[String], edges: Array[Array[String, String, Float]] }}`. Immutable-update style — all mutating operations return a new graph. This fits the existing functional paradigm.

**Builtins added:**
- `graph_new()` — empty directed graph
- `graph_add_node(g, id)` / `graph_add_edge(g, from, to)` — structural operations (auto-add nodes)
- `graph_nodes(g)` / `graph_edges(g)` — accessors
- `graph_has_node(g, id)` / `graph_has_edge(g, from, to)` — membership tests
- `graph_node_count(g)` / `graph_edge_count(g)` — counts
- `graph_neighbors(g, node)` — direct successors
- `graph_bfs(g, start)` — BFS traversal order
- `graph_dfs(g, start)` — DFS traversal order (iterative)
- `graph_shortest_path(g, from, to)` → `[path, distance]` — Dijkstra
- `graph_topo_sort(g)` — Kahn's algorithm; errors on cycle
- `graph_connected_components(g)` — BFS over undirected adjacency
- `graph_page_rank(g, damping?)` — power iteration (100 steps, default damping=0.85)

**Test count:** 381 passing (354 + 27 new).

---

## 2026-03-28: LLVM codegen — float array support and push() builtin

**Decision:** Extend LLVM codegen to fully support `float` arrays and the `push()` builtin, enabling the linear regression demo to compile to native code and run ~4.5x faster than Python.

**Changes made:**

1. **New `ValType::FloatArray`** — separate type tag for `{i64 len, double* data}` arrays. Same LLVM struct layout as `IntArray` (`{i64, ptr}`) but elements are stored/loaded as `f64` (8 bytes) rather than `i64`. Allows correct GEP offsets and load/store instructions.

2. **`compile_array_literal` now detects element type** — compiles all elements first, then if any is `Float` the array is allocated as `FloatArray`. Int elements are promoted to float automatically. Empty `[]` literals default to `FloatArray` (the common ML pattern: `let mut preds = []`).

3. **`compile_float_array_index`** — new method that uses `f64_type()` for GEP and load, returning `ValType::Float`.

4. **`push()` builtin in LLVM codegen** — `gc_alloc(new_len * 8)`, `memcpy` old data, store new element, rebuild struct, write back to the variable's alloca. Works for both `IntArray` and `FloatArray`. This was the critical missing piece for the ML training-loop pattern.

5. **`for x in float_array`** — loop variable allocated as `f64`, element loaded with `f64_type()` GEP.

6. **`emit_show_array` handles `FloatArray`** — uses `%g` printf format for float elements.

7. **Two-pass signature inference with cross-function array propagation** — `infer_fn_signature` now runs in up to 3 iterations after all functions are declared. Each iteration builds a `known_array_fns` map (function → list of array-typed param indices) so that callers of array-taking functions get their params inferred as arrays too. This is what makes `grad_w(w, b, x_data, y_data)` correctly infer `x_data` and `y_data` as `FloatArray` even though they aren't directly indexed in `grad_w`'s body.

8. **`param_is_indexed` helper** — detects if a param is directly indexed in the body (`arr[i]`), used to infer that the body produces float values when an array param is indexed (e.g. `predict` uses `x_data[i]` in arithmetic).

9. **`body_returns_array` helper** — detects functions that return arrays by checking for `push()` calls in the body or array literal returns.

10. **`compile_call` type-aware argument coercion** — when calling a function with known param types, float promotion and array pass-through are handled correctly.

**Performance result:** Linear regression (950 epochs, finite-difference gradients, 10 data points) now compiles and runs in ~9ms (avg over 20 runs), vs ~41ms for equivalent pure Python. DSL is **~4.5x faster than Python** on this benchmark.

**Test count: 426 passing (all pass, no regressions).**

---

## 2026-03-28: Demo suite fixes — parser, sema, and codegen corrections

**Decision:** Fix six bugs discovered when running the `demo/` suite end-to-end.

**Changes made:**

1. **Sema: allow `let` to shadow builtin names.** `let pi = 3.14159` previously produced "pi is already defined in this scope" because builtins were registered in scope[0] and top-level `let` wrote to the same scope. Fix: in `analyze_stmt(Stmt::Let)`, skip the duplicate-declaration error when the existing symbol is `SymbolKind::Builtin`. Users can now shadow any builtin with a local variable.

2. **Type inferencer: multi-arity builtin handling for `range` and `push`.** `range(1, 11)` failed type-check because the registered signature was 1-arg. A new `multi_arity_builtins` list skips arity unification but still propagates type information by partially unifying the known args against the registered signature. This preserves `range` → `Array(Int)` and `push` → `Array(T)` return types.

3. **Parser: qualified enum patterns (`Shape::Circle(r)`).** Match arm patterns like `Shape::Circle(r)` failed with "expected Arrow, found ColonColon". `parse_pattern` now handles `Ident :: Ident (fields...)` by consuming the `::` and variant name, then parsing fields.

4. **Demo fix: `reduce` argument order.** `reduce(nums, fn, 0)` is incorrect — the runtime expects `(array, initial, function)`. Demo 03 corrected to `reduce(nums, 0, fn(acc, x) -> acc + x)`.

5. **Demo fix: `if`-without-`else` causes type error at call site.** `if cond { panic(...) }` with no `else` branch has type `unit`. If the next statement starts with `(`, the parser extends the expression as a call (`unit(next_expr)`). Fix: add `else` branch in `percentage()` in demo 05.

6. **Parser: newline-sensitive function call parsing.** The root cause of bug #5: `parse_postfix` would treat any `(` token after an expression as a call, even across newlines. Fix: in `parse_postfix`, only parse `LParen` as a call if it's on the same line as the previously consumed token (`prev_token.span.line == lparen.span.line`). This prevents `val\n(expr)` from being misread as `val(expr)`.

7. **Codegen: `push(arr, val)` now mutates in-place.** `push` is a pure function (returns new array) but the common pattern `push(preds, val)` discarded the result. When `push(ident, val)` is called and the first arg is a named variable, the interpreter now calls `env_update` to update that variable in the environment. `push` still returns the new array for functional use.

**Test count: 354 (unchanged — all pre-existing tests pass).**

---

## 2026-03-27: v1.5.0 Standard Library Packages — design choices

**Decision:** Add six new standard library packages (`core.random`, `core.io`, `core.stats` advanced, `core.regex`, `core.crypto`, `core.text`) targeting the most common day-to-day DS/ML pain points that competing languages handle poorly.

**Key decisions:**

1. **`core.random` — Xorshift64 PRNG, no external deps.** The PRNG state is stored in a `thread_local! RefCell<u64>`. A single `random_seed(n)` call seeds the entire stdlib. This directly addresses the ML reproducibility problem: Python requires four separate seed calls across `random`, `numpy`, `torch`, and `torch.cuda`. Box-Muller transform is used for normal sampling (no external crate needed). All tensor sampling functions (`random_normal_tensor`, `random_uniform_tensor`) return native DSL-Lang `Tensor` values, immediately usable with `linear`, `matmul`, etc.

2. **`core.io` — Pure `std::fs` and `std::path`.** All I/O uses Rust's standard library, zero new crate dependencies. `dir_walk` is a recursive free function nested inside the `call_builtin` arm to avoid a named top-level function. `path_join` is variadic. File system errors are propagated as `EvalError`, consistent with all other builtins.

3. **`core.stats` advanced — Extended the existing `core.stats` entry.** The old module had 6 builtins; the new entry in `core_module_exports` consolidates all 17 builtins under one key. Statistical tests use an approximate p-value via a normal CDF (valid for n ≥ 30); this is documented. `bootstrap_ci` uses the PRNG from `core.random`, so it respects `random_seed` for reproducibility.

4. **`core.regex` — Uses the Rust `regex` crate (RE2-compatible).** The `regex` crate guarantees linear-time matching (no backtracking, no ReDoS). This is explicitly different from PCRE (used by Python's `re` module) — lookaheads are not supported. This is a deliberate security and performance choice; documented in the user guide and FAQ.

5. **`core.crypto` — Pure Rust, no external crates.** SHA-256, SHA-512, MD5, Base64, and UUID v4 are all implemented directly using Rust integer operations. Dependency-free crypto is a deliberate choice: adding `ring`, `sha2`, or `md-5` crates would pull in C code and make cross-compilation harder. The implementations are correct (SHA-256 passes the FIPS test vector for the empty string) but not hardened against timing attacks — appropriate for checksums and IDs, not for password hashing (which would require Argon2, a future addition). UUID v4 uses the PRNG from `core.random`.

6. **`core.text` — First NLP primitives in a compiled language stdlib.** TF-IDF returns a `Tensor` (not a Python array or pandas DataFrame), creating a seamless pipeline: `text_tfidf(docs)[1] |> linear(weights, bias)` is a complete text classifier. Porter stemmer is a simplified step-1 implementation covering the most common English suffixes. English stopwords are bundled as a hardcoded `HashSet` — no external file or download needed.

7. **Test count: 354 (was 296, +58 new tests).**

---

## 2026-03-26: v1.4.0 Standard Library Packages — design choices

**Decision:** Add four general-purpose standard library packages (`core.math`, `core.string`, `core.datetime`, `core.collections`) inspired by Python's most-used modules.

**Key decisions:**

1. **`core.math`** — Equivalent to Python's `math` module. All functions use `_f` suffix where they shadow common names (e.g. `abs_f`, `pow_f`) to avoid conflict with future user-defined variables. Constants (`pi`, `e_const`, `tau`, `inf_const`) are zero-argument functions rather than free bindings, consistent with the existing pattern (all builtins are `Value::Builtin`).

2. **`core.string`** — All functions are prefixed `str_` to avoid shadowing common user identifiers like `split`, `join`, `find`. This is a deliberate DSL-Lang convention: stdlib functions that operate on a specific type carry that type's prefix.

3. **`core.datetime`** — All functions are prefixed `dt_`. Datetime values are represented as Unix timestamps (integers) for maximum interoperability. No external crate required — calendar arithmetic uses the Howard Hinnant `civil_from_days` / `days_from_civil` public-domain algorithm (pure integer math, no leap-second awareness needed for DS workloads).

4. **`core.collections`** — Equivalent to Python's `collections` + `itertools`. Dicts are represented as `Array` of `[key, value]` pairs (not a new `Value::Dict` variant) to avoid an interpreter refactor. This is a v1 pragmatic choice; a native dict type may be added in a future version.

5. **Helper functions added to `codegen/mod.rs`:** `secs_to_ymd_hms()` and `parse_iso_datetime()` are free functions (not methods) using only `std::` — no new crate dependencies.

---

## 2026-03-26: v1.2.0 Language Polish — design choices

**Decision:** Add six high-value language quality-of-life features to close the gap with Python and modern systems languages.

**Key decisions within this:**

1. **String interpolation via `{expr}` syntax (not `${expr}`):** Python f-strings use `f"..."` prefix, Kotlin/Swift use `\(expr)`. We chose `{expr}` (like Dart/Swift string interpolation) — no prefix required, braces are already familiar to DSL users. Escape `\{` and `\}` to emit literal braces. The lexer tokenizes the entire interpolated string as `InterpolatedString(Vec<String>)` where odd-indexed parts are expression source strings re-parsed by a sub-lexer/parser.

2. **Triple-quote strings with `"""..."""`:** Matches Python's `"""` multi-line string syntax for DS audience familiarity. No interpolation inside triple-quote strings (by design — keeps the lexer simpler and avoids edge cases with newlines in embedded expressions).

3. **`?` operator as postfix (not prefix):** Rust uses postfix `?` which is more readable when chained: `parse_int(s)?.to_float()?`. The `?` propagates `Err` or `None` via a new `Signal::PropagateErr` rather than a true early-return mechanism, since the interpreter processes everything in `eval_expr`. Functions that want to catch `PropagateErr` can wrap in a match; otherwise it bubbles up as a runtime error.

4. **Named arguments with `name=value` syntax:** Python-style. Detection happens at the call site: the parser checks if the token after an identifier is `=` (not `==`). Positional and named args cannot be mixed in the same call. The interpreter reorders named args to match the parameter declaration order.

5. **Parser error recovery with `synchronize()`:** Before v1.2.0, one syntax error stopped all parsing. Now `parse_program` catches errors and calls `synchronize()` which skips tokens until a top-level keyword (`fn`, `let`, `struct`, etc.) or semicolon. This reports all errors in one pass — better developer experience.

6. **`panic`/`assert`/`assert_eq` as builtins not keywords:** Matches the "builtins not keywords" philosophy already established by `show`, `map`, `filter`. No grammar changes needed; they're just pre-registered `Value::Builtin` entries.

---

## 2026-03-26: Distribution system — install like Python/Rust

**Decision:** Make DSL-Lang installable with a single command on any OS, placing `dsl-lang` on PATH just like Python, Rust, and Node.js.

**Key decisions within this:**

1. **Two build variants (base vs. full):** The `inkwell`/LLVM dependency is gated behind `--features llvm`. The base binary (~5 MB, no LLVM) covers 90% of users (REPL, interpreter, formatter, linter, LSP). The full binary adds `--compile`/`--emit-ir`. This keeps the base installer small and removes the LLVM install requirement for most users.

2. **Shell script installer (like rustup):** `install/install.sh` is the primary distribution channel for macOS/Linux. It detects the platform, downloads the correct pre-built binary from GitHub Releases, verifies the SHA256 checksum, installs to `~/.dsl-lang/bin`, and adds it to PATH. This mirrors how rustup works.

3. **NSIS for Windows instead of WiX:** NSIS is simpler, has better PATH modification support via the EnVar plugin, and produces smaller installers. WiX requires the Windows SDK and more boilerplate. PowerShell `irm | iex` is also provided as an alternative.

4. **macOS `.pkg` via pkgbuild:** Installs to `/usr/local/bin` (already on PATH everywhere). No signing/notarization in v1.1.0 — planned for App Store listing.

5. **`--version` via `env!("CARGO_PKG_VERSION")`:** Eliminates the 3-place `"v0.1.0"` hardcode. `Cargo.toml` is the single source of truth for the version string.

6. **GitHub Actions 9-job matrix:** Covers all supported platforms in one workflow, triggered by pushing a version tag (`git tag v1.1.0 && git push --tags`). ARM64 Linux uses `cross` for cross-compilation without needing a real ARM runner.

**Rationale:** The biggest barrier to adoption for a new language is installation friction. Requiring users to install Rust + LLVM + clone a repo before seeing `dsl-lang --version` is unacceptable for a production language. The distribution system removes this friction completely.

---

## 2026-03-26: Cross-platform build support (Windows, Linux, macOS Intel + Apple Silicon)

**Decision:** Make DSL-Lang buildable on Windows, Ubuntu/Debian, Fedora/RHEL, macOS Intel, and macOS Apple Silicon by fixing the hardcoded Homebrew path in `build.rs` and adding a GitHub Actions CI matrix.

**Implementation:**
- `build.rs`: replaced the hardcoded `/opt/homebrew/lib` path with a priority-ordered detection strategy:
  1. `LLVM_SYS_180_PREFIX` env var (set by user/CI) → add `$PREFIX/lib` to linker search path
  2. macOS fallback → add both `/opt/homebrew/lib` (Apple Silicon) and `/usr/local/lib` (Intel)
  3. Linux fallback → add common distro paths (`/usr/lib/llvm-18/lib`, `/usr/lib64/llvm18/lib`, `/usr/lib`, `/usr/local/lib`)
  4. Windows → no extra paths needed (linker finds LLVM via PATH or LLVM_SYS_180_PREFIX)
- `.github/workflows/ci.yml`: new CI matrix running `cargo build` + `cargo test` on `ubuntu-latest`, `macos-latest`, `windows-latest`. Each job installs LLVM 18 via the platform-appropriate tool (apt/brew/choco) and sets `LLVM_SYS_180_PREFIX` in the GitHub environment.
- All documentation updated with platform-specific LLVM setup instructions.

**Rationale:** The original `build.rs` hardcoded `/opt/homebrew/lib` which only exists on macOS Apple Silicon with Homebrew. This silently broke builds on every other platform. The fix is backward-compatible — Apple Silicon users with Homebrew see no change in behavior.

---

## 2026-03-26: Documentation generator with `##` doc comments

**Decision:** Implement a first-class documentation generator (`--doc` CLI flag) using `##` as the doc comment prefix, with output in Markdown and self-contained HTML.

**Implementation:**
- Lexer: `##` prefix (two `#` chars) emits a `DocComment(String)` token containing the text after the `##`; plain `#` comments remain invisible. A `pending_doc: Option<String>` buffer on `Lexer` bridges the gap between `skip_whitespace_and_comments` (where `##` is detected) and `next_token` (where the token is emitted).
- AST: `doc_comment: Vec<String>` added to `FnDecl`, `StructDecl`, `EnumDecl`. Does not affect evaluation — purely metadata.
- Parser: `parse_item()` collects consecutive `DocComment` tokens before each item into a `pending_doc: Vec<String>` and passes the vector to the relevant declaration constructor.
- Doc module (`src/doc/mod.rs`): `generate_markdown()` iterates program items, emits a Markdown section per documented fn/struct/enum. `generate_html()` wraps the Markdown in a self-contained HTML page via `md_to_html()` — a lightweight line-by-line converter with no external crate dependencies. `escape_html()` prevents XSS in the HTML output.
- Main: `--doc <file> [--html] [-o out]` CLI handler.
- Formatter: `fmt_fn_decl()` emits `## <line>\n` before `fn` when `doc_comment` is non-empty.

**Design choices:**
- `##` chosen over `///` (Rust) or `"""` (Python) because `#` is the DSL comment prefix, so `##` is a natural "double-comment" convention familiar to data scientists coming from Python/R.
- No external Markdown parsing library — the `md_to_html` function handles headings, code blocks, horizontal rules, and paragraphs, which is sufficient for generated documentation pages.
- Doc comments are stored as `Vec<String>` (one entry per line) rather than a single joined string, enabling future tooling (e.g., LSP hover showing only the first line as a summary).

**Rationale:** Completing the documentation generator was the last missing item from the v1.0.0 Production Ready milestone. With it done, DSL-Lang v1.0.0 is feature-complete.

---

## 2026-03-26: `@gpu` and `@simd` annotation system

**Decision:** Add a `@annotation` system for function declarations, implementing `@gpu` (GPU kernel marker) and `@simd` (vectorization hint).

**Implementation:**
- Lexer: `At` (`@`) token added to `TokenKind` and lexer dispatch.
- AST: `Annotation` enum (`Gpu`, `Simd`, `SimdWidth(u64)`, `Unknown(String)`) + `annotations: Vec<Annotation>` field on `FnDecl`.
- Parser: `parse_annotations()` reads zero or more `@name` / `@name(key=val)` markers before any item; `parse_fn_decl_with_annotations` accepts the collected list.
- Sema: `analyze_fn_decl` validates each annotation — `@gpu` and `@simd` are accepted; unknown names emit `InvalidAnnotation` error.
- Interpreter: `gpu_fns` / `simd_fns` `HashSet<String>` on `Interpreter`; `@gpu` functions emit a CPU-fallback warning to `self.output` on call; `@simd` is a no-op at runtime.
- LLVM: `@simd` → `vectorize-loops = "true"` + optional `prefer-vector-width = "N"` function attributes; `@gpu` → `dsl-gpu-kernel = "true"` marker attribute.
- Formatter: emits annotations before the `fn` keyword when pretty-printing.

**Rationale:** The annotation infrastructure is the prerequisite for GPU kernel dispatch. Full NVPTX PTX emission requires GPU hardware for testing — the attribute pipeline is complete and will be wired to the NVPTX LLVM backend in v0.7.0.

---

## 2026-03-26: Higher-order derivatives via GradNode tape op

**Decision:** Support nested `grad()` calls (second and higher derivatives) by adding a `TapeOp::GradNode` variant and an `Expr::Grad` arm in `trace_expr_on_tape`.

**Implementation:**
- `TapeOp::GradNode(point_idx, local_deriv)` — a new tape node that depends on `point_idx` (the inner point on the outer tape) and stores `local_deriv = d(grad(f,x))/dx ≈ (grad(f, x+h) - grad(f, x-h)) / 2h`, the second derivative approximated by central finite differences of the first-order grad.
- Backward rule: `adjoints[point_idx] += adj * local_deriv` — correctly chains the second derivative through the outer tape.
- `trace_expr_on_tape` gains an `Expr::Grad` arm: traces the inner `point` expression on the tape to get `point_idx` and `point_val`, calls `scalar_grad` twice (at `x±h`) to compute the local derivative, then pushes `GradNode`.
- Works for arbitrarily deep nesting (each level uses finite-differences of the level below).
- 5 new tests: d²(x³)/dx²=6x at x=2, d²(x²)/dx²=2 (constant), d²(sin)/dx²≈0 at x=0, d²(exp)/dx²=1 at x=0.

**Rationale:** Higher-order derivatives are required for Newton's method, Hessian-based optimizers (L-BFGS, natural gradient), and Taylor expansion utilities. This completes the last v0.5.0 item.

---

## 2026-03-26: NumPy-style broadcasting semantics

**Decision:** Tensor element-wise operations now broadcast shapes using NumPy right-alignment rules.

**Implementation:**
- `broadcast_shapes(a, b) -> Option<Vec<usize>>` — right-aligns the two shape arrays, pads the shorter one with 1s, then checks each dimension pair: `(m, n)` is compatible iff `m == n || m == 1 || n == 1`; result dimension is `max(m, n)`.
- `broadcast_tensor(data, src_shape, dst_shape) -> Vec<f64>` — expands flat source data to the destination shape by decomposing each output flat index into per-dimension indices, then mapping back to the source (if `src_dim == 1`, source index is always 0; otherwise it's the output index in that dimension).
- Interpreter's element-wise op handler (`eval_binary_op`) replaced exact shape match with `broadcast_shapes` — if shapes are not broadcastable, returns a clear error.
- Type inference updated: tensor binary ops right-align `ShapeDim` arrays, check concrete dims for compatibility, and produce the broadcasted result type.
- 4 new tests added; all 306 pass.

**Rationale:** Broadcasting is fundamental to DS/ML code — without it, even simple patterns like `matrix + bias_vector` are impossible. This was the first v0.4.0 item still pending.

---

## 2026-03-26: Tensor slicing syntax (`t[0:3, :]`, `t[::2]`)

**Decision:** Add multi-axis tensor slicing with Python/NumPy-compatible `start:stop:step` syntax.

**Implementation:**
- New AST node: `Expr::TensorIndex { object, axes: Vec<IndexArg>, span }`
- `IndexArg` enum: `Index(Expr)` (integer) or `Slice { start, stop, step }` (range)
- Parser: `parse_index_arg()` handles leading `:`, `expr:`, `::step` (ColonColon token), `expr::step`, and full `start:stop:step`. Backward compat: pure `[expr]` still emits `Expr::Index`.
- `eval_tensor_index()` in the interpreter: decomposes flat output index into per-dimension coords via `src_strides`, supports step slicing and dimension collapsing (integer index collapses that axis; slice preserves it).
- Added `ColonColon` handling in `parse_index_arg` because `::` lexes as a single `ColonColon` token (used for enum variants like `Shape::Circle`).
- Sema, type inference, formatter, linter, LLVM codegen all updated with `TensorIndex` arms.
- 7 new tests added; all 306 pass.

**Rationale:** Slicing is required for any realistic ML code — extracting rows, columns, batches, sub-sequences. This was the second v0.4.0 item still pending.

---

## 2026-03-26: DWARF debug info via inkwell DIBuilder

**Decision:** Add DWARF 5 debug info generation to the LLVM codegen backend, enabled with `--compile -g`.

**Implementation:**
- Added `di_builder`, `di_compile_unit`, `di_file`, `di_scope_stack`, `debug_enabled` fields to `Compiler<'ctx>`
- `enable_debug_info(source_filename)` initializes DIBuilder and creates the compile unit with `DWARFSourceLanguage::C99` (closest standard to DSL-Lang)
- `declare_function()` creates a `DISubprogram` per function and attaches it via `fn_val.set_subprogram()`, using `f.span.line` for source location (spans already present on every AST node)
- `compile_function()` pushes/pops the function's `DISubprogram` on a scope stack
- `compile_stmt()` calls `set_debug_location()` before emitting each statement's IR, extracting spans from all `Stmt` variants and delegating `Stmt::Expr` to `expr_span()` (covers all 20+ `Expr` variants)
- `finalize_debug_info()` must be called after `compile_program()` and before `verify()` (LLVM requirement)
- `-g` flag passed to the `cc` linker to preserve DWARF sections in the final binary
- IR optimization (`-O3` pass) is skipped in debug builds to keep line info accurate

**CLI:** `dsl-lang --compile script.dsl output -g` (also accepts `--debug`)

**Verified with lldb:** breakpoints by `file:line` resolve correctly; `bt` shows source file and column; function boundaries are correct.

**Rationale:** Completing the last remaining v0.3.0 item. Debugger integration is essential for productive development in any compiled language, especially for data scientists tracking numerical issues.

---

## 2026-03-26: Tooling suite — Formatter, Linter, LSP, Package Manager, Jupyter Kernel

**Decision:** Implement all five tooling items (formatter, linter, LSP server, package manager, Jupyter kernel) as part of the v1.0 tooling milestone.

**Implementation breakdown:**

**Formatter (`src/fmt/mod.rs`, `--fmt` flag):**
- AST-based pretty-printer (not token-based) — enforces canonical style, discards original whitespace
- Rules: 4-space indent, blank line between top-level items, braces on same line, spaces around operators, no semicolons
- Comments dropped in v1 (lexer discards them before AST; deferred to v2)
- `--write` flag for in-place formatting

**Linter (`src/lint/mod.rs`, `--lint` flag):**
- Four passes: `unused-var`, `unused-mut`, `dead-code`, `unused-fn`
- Two-pass design: collect declarations, then collect usages, report unreferenced
- Exit code 1 on any warning (CI-friendly)

**LSP server (`src/lsp/mod.rs`, `--lsp` flag):**
- Uses `tower-lsp 0.20` (async, stdio JSON-RPC)
- Capabilities: full text sync, diagnostics (sema errors + lint warnings), hover, formatting, completion
- Synchronous entry point (`run_lsp_server`) wraps tokio runtime — avoids making `main()` async

**Package manager (`dsl-pkg/`):**
- Standalone binary; project converted to Cargo workspace
- v1: local path dependencies only; registry downloads deferred
- Manifest: `dsl-pkg.toml` (TOML); commands: init, add, build, run, check, fmt, list
- dsl-lang binary auto-detection: `DSL_LANG` env var → target/ paths → PATH

**Jupyter kernel (`dsl-jupyter/`):**
- Standalone binary; Jupyter Messaging Protocol v5.3 over ZMQ (`zeromq` pure-Rust crate)
- Persistent interpreter state across cells (one `Interpreter` instance per kernel)
- `show()` output captured in `interpreter.output: Vec<String>` (already existed, made `pub`)
- `plot_html: Option<String>` made `pub` — kernel drains it and emits as `display_data` (MIME `text/html`)
- `src/lib.rs` added to expose compiler pipeline as a library for `dsl-jupyter` and future tooling
- `Signal` visibility changed from `pub(crate)` to `pub` to resolve library warning

**Test count: 296 passing (unchanged — tooling adds no regression)**

---

## 2026-03-26: Cargo workspace + dsl-pkg package manager

**Decision:** Convert the project to a Cargo workspace (`resolver = "2"`) with the root crate as the `dsl-lang` member and a new `dsl-pkg` binary crate at `dsl-pkg/`.

**Rationale:**
- A separate crate keeps the package manager binary's dependencies (toml, serde, sha2) isolated from the compiler's LLVM-heavy dependency tree, keeping `cargo build` faster for tool-only changes.
- Using `members = [".", "dsl-pkg"]` keeps the root as the canonical `dsl-lang` crate — no file moves required.
- `resolver = "2"` is required for workspaces and avoids feature-unification surprises between member crates.

**Package manager design (v1 scope):**
- Commands: `init`, `add`, `build`, `run`, `check`, `fmt`, `list`, `help`
- Manifest format: `dsl-pkg.toml` (TOML, similar to `Cargo.toml`)
- Dependencies: local `path =` only in v1; registry downloads deferred to v2
- dsl-lang binary discovery: `DSL_LANG` env var → relative `target/` paths → PATH
- No `reqwest`/async — all I/O is synchronous `std::fs` + `std::process::Command`

**Files added:**
- `dsl-pkg/Cargo.toml` — crate manifest with `toml`, `serde`, `serde_json`, `sha2`
- `dsl-pkg/src/main.rs` — complete CLI (~300 lines)
- `Cargo.toml` — workspace section prepended

---

## 2026-03-25: LLVM IR profiling + O3/native optimization pass tuning

**Decision:** Upgrade LLVM optimization pipeline from `O2`/`generic` to `O3`/native CPU, and add `--emit-ir --opt` flag for post-optimization IR inspection.

**IR profiling findings (`--emit-ir` on factorial):**
- Pre-optimization IR has three `alloca double` stack slots (`result`, `i`, `n`) — no heap allocations (`malloc`/`gc_alloc`) anywhere in the loop
- Confirmed: GC is not invoked inside numeric loops; all allocation is stack-only
- Post-compile asm (via `objdump`): LLVM O2 already promotes allocas to registers and inlines `factorial` into `main` with an integer loop counter (`w8`), giving a 12-instruction pure-register FP loop
- LLVM O3 constant-folds `factorial(100.0)` entirely: the result is baked as an immediate `mov x8, #0x95d8 / movk` sequence — the loop runs zero times at runtime

**Optimization changes:**
- `optimize()`: `OptimizationLevel::Default` (O2) → `OptimizationLevel::Aggressive` (O3); `"generic"` → native CPU (enables NEON, FMA, AVX2 depending on host)
- `write_object_file()`: same upgrade — native CPU + O3
- `compile_to_binary()`: linker flags `-O2` → `-O3 -march=native`
- `emit_ir()`: added `optimized: bool` parameter; `--emit-ir <file> --opt` emits post-optimization IR

**Benchmark result (1000 runs, factorial(100)):**
| Language | Avg wall time |
|---|---|
| DSL-Lang (O3/native) | ~2.876 ms |
| Rust (native, -O) | ~3.264 ms |
| Python | ~33.3 ms |
| JavaScript | ~47.5 ms |

DSL is 11.6x faster than Python, 16.5x faster than JS. Marginal improvement over O2 on this benchmark (process startup dominates); gains are more significant on compute-heavy workloads.

**All 268 tests pass.**

---

## 2026-03-25: Expanded benchmark suite — fibonacci, array_sum, matrix_multiply

**Decision:** Add three new benchmark suites alongside the existing `factorial_benchmark`, each with DSL/Python/JS/Rust reference implementations and a `benchmark.sh` runner.

**Benchmarks added:**
- `fibonacci_benchmark/` — iterative fib(35); exercises loop + integer arithmetic
- `array_sum_benchmark/` — sum(0..999999); exercises tight loop + accumulator pattern
- `matrix_multiply_benchmark/` — 64×64 integer inner-product trace; exercises nested loops + arithmetic throughput

**Rationale:**
- The factorial benchmark only measures one workload; regression testing needs breadth
- fib(35) catches loop/branch regressions without floating-point noise
- array_sum(1M) stress-tests tight loop throughput — the most common DS workload pattern
- matrix_multiply measures nested loop + multiply throughput — the core of all ML compute
- All DSL implementations use integer arithmetic to stay within current LLVM codegen capabilities (float call-site type inference limitations)

**All 268 tests pass.**

---

## 2026-03-25: core.parallel — data-parallel map/reduce using OS threads

**Decision:** Implement `core.parallel` using `std::thread::scope` (stable since Rust 1.63) with work-stealing chunking. No external concurrency library (e.g. rayon) is added.

**Rationale:**
- `Value`, `Block`, `Env`, and all AST types are `Send + Sync` (no `Rc`/`Cell`/`RefCell` in the codebase)
- `std::thread::scope` avoids `'static` lifetime requirements on captured data
- Each thread gets a cloned `Interpreter` (cheap: all fields are `Clone`) and a chunk of the input array
- `parallel_reduce` uses a two-phase approach: parallel per-chunk reduce, then sequential merge — correct for non-commutative ops
- `pfor` spawns one thread per element for maximum concurrency on side-effect workloads

**Builtins:**
| Builtin | Signature | Description |
|---|---|---|
| `parallel_map(arr, fn)` | `(Array, fn) -> Array` | Apply fn to each element in parallel |
| `parallel_reduce(arr, init, fn)` | `(Array, Any, fn) -> Any` | Parallel fold |
| `pfor(arr, fn)` | `(Array, fn) -> unit` | Parallel for-each (side effects) |
| `num_threads()` | `() -> int` | Available CPU count |

**Design note:** `#[derive(Clone)]` was added to `Interpreter` to enable cheap per-thread interpreter copies. Each thread copy is independent (no shared mutable state), making the implementation data-race free without any locks.

**All 268 tests pass.**

---

## 2026-03-25: core.plot — SVG/HTML visualization with zero external dependencies

**Decision:** Implement `core.plot` as a pure-Rust SVG renderer that produces self-contained HTML files. No external chart libraries (e.g. plotly, d3) are bundled — all SVG geometry is computed directly in `src/codegen/mod.rs`.

**Rationale:**
- Keeps the runtime dependency count at zero for visualization
- Self-contained HTML means charts work offline and can be emailed/shared
- SVG is text, making output inspectable and debuggable
- `plot_show()` uses `open` (macOS) / `xdg-open` (Linux) / `start` (Windows) to launch the browser

**Chart types:**
| Builtin | Signature | Description |
|---|---|---|
| `plot_line(data, title)` | `(Array, str) -> unit` | Line chart from y-values |
| `plot_bar(labels, vals, title)` | `(Array, Array, str) -> unit` | Bar chart with labels |
| `plot_scatter(xs, ys, title)` | `(Array, Array, str) -> unit` | Scatter plot |
| `plot_hist(data, bins, title)` | `(Array, int, str) -> unit` | Histogram |
| `plot_save(path)` | `str -> unit` | Write current chart to file |
| `plot_show()` | `() -> unit` | Write to temp file and open browser |

**Implementation note:** Hex color literals in Rust `format!()` strings cause parse errors because `#` is a format flag. Fixed by pre-binding all color strings and pixel coordinates to named variables before calling `format!()`.

**All 268 tests pass.**

---

## 2026-03-25: core.data — file I/O for CSV, JSON, Excel

**Decision:** Implement `core.data` as a standard library module with 8 builtins for loading and saving tabular data. Rows are represented as `Value::Struct { name: "Row", fields }` and a dataset is `Value::Array` of structs, making it composable with all existing builtins.

**Format support:**
- **CSV** (`csv` crate v1) — auto-detects numeric vs string cells, flexible headers
- **JSON** (`serde_json` crate v1) — full nested object/array support via `json_to_value`/`value_to_json` helpers
- **Excel** (`calamine` crate v0.24) — reads `.xlsx`, `.xls`, `.ods`; first row = headers

**Builtins:**
| Builtin | Signature | Description |
|---|---|---|
| `read_csv(path)` | `str -> Array` | Load CSV file |
| `read_json(path)` | `str -> Array/Struct` | Load JSON file |
| `read_excel(path)` | `str -> Array` | Load first sheet of Excel file |
| `write_csv(data, path)` | `(Array, str) -> unit` | Write rows to CSV |
| `write_json(data, path)` | `(Any, str) -> unit` | Write value as JSON |
| `df_shape(data)` | `Array -> [int, int]` | `[nrows, ncols]` |
| `df_column(data, col)` | `(Array, str) -> Array` | Extract one column |
| `df_head(data, n)` | `(Array, int) -> Array` | First n rows |

**All 268 tests pass.**

---

## 2026-03-25: Automatic differentiation — reverse-mode autodiff via Wengert tape

**Decision:** Implement `grad(f, x)` as a language keyword using a Wengert tape (recorded computation graph) for scalar inputs and central finite differences for tensor inputs.

**Rationale:** Two strategies were considered:
1. **Source transformation** — rewrite the AST to dual-number form at parse time. Correct but complex, requires touching the full type system.
2. **Tape-based interpreter-level autodiff** — record operations during a forward pass, then replay in reverse to accumulate adjoints. Used by PyTorch, JAX, and all modern ML frameworks.

Strategy 2 was chosen because: it requires no new AST nodes beyond `Expr::Grad`, it works with the existing interpreter, and it matches the mental model ML practitioners already have.

**Scalar implementation:** `Tape` struct records each arithmetic operation as a `TapeOp` (Add, Sub, Mul, Div, Sin, Cos, Exp, Ln, Sqrt, Pow, Neg). Variables are tracked through `tape_vars: HashMap<String, usize>` mapping name → tape node index. `Tape::backward()` propagates adjoints from output → input in reverse topological order.

**Tensor implementation:** Central finite differences `(f(x+h) - f(x-h)) / 2h` with `h=1e-5`. Accurate to ~1e-10 for smooth functions.

**Supported operations in tape mode:** `+`, `-`, `*`, `/`, `sin`, `cos`, `exp`, `ln`, `sqrt`, `pow(x, c)`, negation, let-bindings, lambdas, named functions.

**LLVM:** `grad()` emits an error in LLVM compiled mode — autodiff is interpreter-only for now.

**All 268 tests pass.**

---

## 2026-03-25: Standard library — core.* module system

**Decision:** Implement `core.tensor`, `core.linalg`, and `core.stats` as built-in modules intercepted at import time in the interpreter, rather than as `.dsl` files on disk.

**Rationale:** All tensor/stats builtins already exist in the interpreter's `call_builtin` dispatch. Writing `.dsl` wrappers would just re-call the same builtins with no benefit. Instead, `import "core.tensor"` is intercepted by a `core_module_exports()` function that injects the relevant `Value::Builtin` names into the environment. This is zero-overhead, requires no file I/O, and makes the core library portable regardless of installation path.

**New builtins added:** `std_dev(tensor) -> float`, `variance(tensor) -> float` — population standard deviation and variance, registered in interpreter, sema, and type inference layers.

**Module contents:**
- `core.tensor` — tensor, zeros, ones, tensor_shape, reshape, transpose, matmul, arange, linspace, flatten, eye, dot
- `core.linalg` — matmul, dot, transpose, eye
- `core.stats` — sum, mean, max_val, min_val, std_dev, variance

**All 268 tests pass.**

---

## 2026-03-25: Integer overflow — promote to float instead of panic

**Decision:** Integer arithmetic in the interpreter (`Add`, `Sub`, `Mul`, unary `Neg`) uses Rust's `checked_*` methods. On overflow, the result is silently promoted to `Value::Float(f64)` rather than panicking.

**Rationale:** DSL-Lang targets data science workloads where large numeric results (e.g. 100!, combinatorics) are common. Panicking on overflow is unacceptable. The alternatives were:
1. **Arbitrary-precision integers (`num-bigint`)** — correct but adds a crate dependency, increases `Value` size for all integers, and requires touching all 86 `Value::Int` match arms.
2. **Float promotion on overflow** — zero new dependencies, zero changes to `Value` enum, zero impact on the 268 existing tests, and semantically correct for DS workloads (Python does this implicitly via `float`; ML code rarely needs exact integers beyond `i64` range).

`Div` and `Mod` are not promoted (integer division semantics are preserved; division by zero stays an error).

**Result:** `factorial(100)` now evaluates to `9.33e157` in interpreter mode (exact in LLVM compiled mode via `f64` from the start). All 268 tests continue to pass.

---

## 2026-03-25: Native tensor type — pragmatic type signatures and shape checking

**Decision:** Implement native tensor support across all three semantic layers (sema, type inference, interpreter) with 16 built-in functions. Use pragmatic (1-rank) type signatures for construction builtins (`zeros`, `ones`, `arange`, etc.) but apply precise shape constraints for algebraic operations (`matmul`, `dot`, `eye`, `transpose`).

**Rationale:** Full rank-polymorphic type signatures (where `zeros([m, n])` returns `tensor[float, m, n]` with m and n tracked as concrete integers) would require a dependent type system, which is out of scope for the current phase. Instead, construction builtins return `tensor[float, s]` with a single shape variable (meaning "some tensor"), while algebraic builtins use multiple shape variables with sharing to encode mathematical constraints:
- `matmul`: `(tensor[float, M, K], tensor[float, K, N]) -> tensor[float, M, N]` — the shared `K` enforces inner dimension compatibility at compile time.
- `dot`: `(tensor[float, N], tensor[float, N]) -> float` — the shared `N` enforces equal-length 1D tensors.
- `eye`: `(int) -> tensor[float, N, N]` — the shared `N` encodes square matrix output.
- `transpose`: `(tensor[float, M, N]) -> tensor[float, N, M]` — flips dimension variables in return type.

**Key design choices:**
- **Sema layer:** All 16 tensor builtins registered with appropriate arity: `tensor` (variadic), `zeros`/`ones`/`tensor_shape`/`flatten`/`arange`/`eye`/`sum`/`mean`/`max_val`/`min_val` (1 arg), `reshape`/`matmul`/`dot` (2 args), `linspace` (3 args).
- **Type inference layer:** All 16 builtins registered with `TypeScheme` entries. Tensor element-wise arithmetic (`+`, `-`, `*`, `/`) now checks shape compatibility via `unify_shape` across all dimensions. Tensor indexing `t[i]` correctly returns element type for 1D or sub-tensor for N-D.
- **Interpreter layer:** 9 new builtins added: `arange`, `linspace`, `sum`, `mean`, `max_val`, `min_val`, `flatten`, `eye`, `dot`. All with runtime shape validation.
- **Parser fix:** `parse_type()` now handles `tensor[elem, dim1, dim2, ...]` keyword as a type annotation directly, producing `TypeAnnotation::Tensor`.
- **Shape checking scope:** The type-level check fires only when inputs have matching-rank tensor types. Since construction builtins return 1-rank tensor types, calling `matmul(zeros([2,3]), zeros([3,4]))` triggers a rank mismatch (1 vs 2) rather than a shape mismatch — the runtime still catches the actual incompatibility. Users who annotate variables explicitly (`let a: tensor[float, 2, 3] = zeros([2,3])`) get full compile-time checking.
- **52 new tests** across interpreter and type inference covering all new builtins, shape operations, arithmetic, error cases, and type inference properties.

---

## 2026-03-23: Garbage collector — conservative mark-and-sweep for compiled mode

**Decision:** Implement a conservative stack-scanning mark-and-sweep garbage collector as a C runtime library (`runtime/gc.c`), linked into compiled binaries. All heap allocations (`malloc`) in LLVM codegen are replaced with `gc_alloc()`.

**Rationale:** Compiled mode previously leaked all heap-allocated memory (strings and arrays). A garbage collector is essential for any non-trivial program. Conservative stack scanning (like Boehm GC) was chosen over precise root tracking because it avoids the need for explicit GC root registration at every allocation site in the LLVM IR, which would add significant complexity to the codegen. Conservative scanning treats every aligned word on the stack as a potential pointer and checks it against the allocation list — this is simple, robust, and well-proven in production systems (Boehm GC, MPS, Go's early GC).

**Key design choices:**
- **C runtime library:** The GC is implemented in `runtime/gc.c` (plain C) rather than Rust, because it needs to be linked directly into the compiled binary alongside the user's LLVM-generated code. A `build.rs` script using the `cc` crate compiles it for tests.
- **Object header:** Every allocation is prefixed with `{GCObject* next, size_t size, uint8_t marked}`. The `next` pointer forms a linked list of all live allocations for traversal during sweep.
- **Conservative stack scanning:** During collection, the stack is scanned from the current stack pointer to a saved stack base (captured at `gc_init()`). Every aligned word is checked against the allocation list. If it points into the header+1 region of any allocation, that allocation is marked as reachable.
- **Threshold-based triggering:** Collection triggers automatically when total allocated bytes exceed a threshold. The threshold starts at 256KB and doubles after each collection (capped at 64MB).
- **Re-entrancy guard:** A flag prevents collection from being triggered during an ongoing collection cycle.
- **Zero-initialization:** New allocations are `memset(0)` for safety, preventing uninitialized pointer reads from causing false marks.
- **GC API:** `gc_init()` at program start, `gc_alloc(size)` for all heap allocations, `gc_collect()` triggered automatically, `gc_shutdown()` at program exit.
- **Integration:** `declare_externals()` declares GC functions in LLVM IR. `compile_program()` emits `gc_init()` at main entry and `gc_shutdown()` before return. All 4 `malloc` call sites (string indexing, string concat, array literal, array concat) replaced with `gc_alloc`. `compile_to_binary()` compiles `runtime/gc.c` alongside the user program.
- **4 new stress tests:** String loop, array loop, string concat stress, array concat stress.

---

## 2026-03-23: LLVM codegen — capturing closures via global variable lifting

**Decision:** Compile capturing closures (lambdas that reference variables from enclosing scopes) to LLVM IR using a global variable lifting approach: at lambda creation time, captured variable values are copied to uniquely-named LLVM globals. Inside the lambda function body, these globals are loaded and bound as local variables.

**Rationale:** Capturing closures are essential for functional programming patterns like factory functions (e.g., `make_adder(x)` returning `fn(y) -> x + y`). A full closure environment struct (heap-allocated, GC-managed) adds significant complexity. Global variable lifting is a simpler approach that works correctly for DSL-Lang's immutable-by-default semantics, where captured values are snapshots at creation time rather than live references.

**Key design choices:**
- **Free variable analysis:** Before compiling a lambda body, the compiler scans the body AST to identify all referenced variables that are not parameters of the lambda (i.e., free variables). These are the captured variables.
- **Global lifting:** For each captured variable, a uniquely-named LLVM global is created (e.g., `__capture_lambda_3_x`). At the point where the lambda expression is evaluated, the current value of each captured variable is stored into its corresponding global.
- **Lambda body loading:** Inside the compiled lambda function, each captured variable's global is loaded and bound as a local variable via `alloca`/`store`, making it available by its original name.
- **Snapshot semantics:** Captures are by value (snapshot at creation time), not by reference. This means mutations to the original variable after lambda creation are not reflected inside the lambda. This is consistent with DSL-Lang's immutable-by-default design.
- **Function pointer return:** Functions can return closures; function pointers are coerced to/from `i64` for return values.
- **Limitations:** Not reentrant for the same lambda (concurrent calls to the same lambda instance would race on globals). This is acceptable for the current single-threaded execution model.
- **4 new tests:** Simple capture, multiple captures, capture in pipeline, and adder factory pattern (function returning closure).

---

## 2026-03-23: LLVM codegen — enum/ADT support via tagged unions

**Decision:** Compile enum types (algebraic data types) to LLVM IR using a tagged union representation: `{i64 tag, i64 field0, i64 field1, ...}` LLVM struct types with padding to the maximum number of fields across all variants.

**Rationale:** Enums/ADTs are essential for the functional paradigm and for built-in types like `Option` and `Result`. A tagged union representation is the standard approach for compiling algebraic data types — it provides constant-time variant checking via the tag and uniform layout across all variants.

**Key design choices:**
- **Representation:** Each enum is an LLVM struct `{i64 tag, i64 field0, i64 field1, ...}` where the number of `i64` fields equals the maximum field count across all variants. Unused fields in smaller variants are left uninitialized.
- **Tag assignment:** Variants are assigned sequential integer tags starting from 0, in declaration order.
- **Constructor patterns in match:** Match arms with constructor patterns (e.g., `Some(x)`) compare the tag field and extract payload fields by index.
- **Built-in enums:** `Option` (Some=0/None=1) and `Result` (Ok=0/Err=1) are pre-registered in the LLVM compiler, matching the interpreter's behavior.
- **Custom enums:** `enum Name { Variant1, Variant2(type) }` declarations register the enum layout and variant-to-tag mappings.
- **5 new tests** covering enum construction, match on variants, Option, Result, and custom enums.

---

## 2026-03-23: LLVM codegen — struct methods via impl blocks

**Decision:** Compile struct methods defined in `impl` blocks to LLVM IR. Methods receive `self` as the first parameter, passed by value as the full LLVM struct type. Method calls like `p.sum()` compile to calls to `StructName__method` LLVM functions.

**Rationale:** Struct methods are fundamental to the OOP paradigm. Compiling them to named LLVM functions with a `StructName__method` naming convention avoids name collisions across different struct types while producing clean, debuggable IR. Passing `self` by value (as the LLVM struct type) is the simplest approach that matches the interpreter's semantics.

**Key design choices:**
- **Naming convention:** A method `area` on struct `Rect` compiles to an LLVM function named `Rect__area`.
- **Self parameter:** The `self` parameter is passed by value as the full LLVM struct type (not a pointer), matching the interpreter's pass-by-value semantics.
- **Method resolution:** `p.sum()` is compiled by looking up the struct name from the receiver, constructing the LLVM function name `StructName__method`, and calling it with the struct value as the first argument.
- **3 new tests** covering basic method calls, methods accessing struct fields, and method calls returning computed values.

---

## 2026-03-23: LLVM codegen — struct support via LLVM struct types

**Decision:** Compile struct declarations, struct literal instantiation, and field access to LLVM IR using native LLVM struct types.

**Rationale:** Structs are fundamental to the OOP paradigm and data modeling. Mapping DSL-Lang structs directly to LLVM struct types provides efficient, zero-overhead field access via GEP (getelementptr) instructions without indirection or hash lookups.

**Key design choices:**
- **Representation:** Each DSL-Lang struct maps to an LLVM named struct type with fields in declaration order.
- **Field order tracking:** A `struct_layouts: HashMap<String, Vec<String>>` records field names in order, enabling field-name-to-index lookup for GEP instructions.
- **Struct instantiation:** `Point { x: 3, y: 4 }` allocates the LLVM struct and stores each field value at the corresponding index.
- **Field access:** `p.x` compiles to a GEP instruction indexing into the struct by field position.
- **Limitation:** Fields are currently limited to integer types. Float and nested struct fields are planned.

---

## 2026-03-23: LLVM codegen — lambda/closure support (non-capturing)

**Decision:** Compile lambda expressions (`fn(x) { x * 2 }`) as anonymous LLVM functions, with function pointers stored as opaque pointers using `ValType::Fn`.

**Rationale:** First-class functions are essential for the functional paradigm and pipeline operator usage. Non-capturing lambdas can be compiled as regular LLVM functions with indirect calls through function pointers, avoiding the complexity of closure environments for the initial implementation.

**Key design choices:**
- **Lambda compilation:** Each lambda expression generates a uniquely-named anonymous LLVM function (e.g., `__lambda_0`, `__lambda_1`).
- **Function pointers:** Function references (`let f = some_fn`) store the function's address as an opaque pointer with `ValType::Fn` tag.
- **Indirect calls:** Calling a function pointer reconstructs the function type and uses LLVM's `build_indirect_call`.
- **Pipeline integration:** `5 |> fn(x) { x * 2 }` works by compiling the lambda, then calling it with the pipeline's left-hand side.
- **Limitation:** Only non-capturing lambdas are supported. Capturing closures (referencing variables from enclosing scope) require a closure environment struct and are planned for a future iteration.

---

## 2026-03-23: LLVM codegen — string support via i8* pointers

**Decision:** Represent strings in LLVM compiled mode as `i8*` (C-style null-terminated character pointers), using libc functions for operations.

**Rationale:** `i8*` is the simplest representation that interoperates with C's string ecosystem (printf, strcmp, strlen, etc.) without requiring a custom string runtime. Since DSL-Lang strings are immutable by default and the GC is not yet implemented, heap-allocated C strings with libc functions are the pragmatic choice.

**Key design choices:**
- **Representation:** `i8*` pointers (null-terminated). Tag 3 in the tagged value system (tag stored in `i8`, pointer stored as bit-cast `i64` in the payload).
- **show(string):** Calls `printf("%s", str)` directly.
- **String concatenation (`+`):** Allocates a new buffer via `malloc(strlen(a) + strlen(b) + 1)`, uses `snprintf` to combine.
- **Equality/inequality (`==`, `!=`):** Uses `strcmp` from libc; result is 0 for equal.
- **String indexing (`s[0]`):** Extracts a single byte, allocates a 2-byte buffer (char + null terminator).
- **`len()` on strings:** Calls `strlen` from libc.
- **Mutable string variables:** Supported via `alloca` for the pointer; reassignment updates the stored pointer.

---

## 2026-03-23: LLVM codegen — array support via struct {len, data}

**Decision:** Represent arrays in LLVM compiled mode as a struct `{i64 len, ptr data}` with heap-allocated `i64` element buffers.

**Rationale:** Arrays need both a length (for bounds checking and iteration) and a data pointer (for element access). A two-field struct is the minimal representation that supports `len()`, indexing, iteration, and concatenation. Using `i64` elements simplifies the initial implementation (all array elements are integers for now).

**Key design choices:**
- **Representation:** `{i64, ptr}` struct — length field + pointer to heap-allocated `i64` buffer.
- **Array literals (`[1, 2, 3]`):** Allocate `n * 8` bytes via `malloc`, store each element, build the struct.
- **Array indexing (`arr[i]`):** GEP (getelementptr) into the data buffer at offset `i`.
- **`len()` on arrays:** Extracts the `i64` length field from the struct.
- **Array concatenation (`+`):** Allocates `(len_a + len_b) * 8` bytes, `memcpy` both buffers, build new struct.
- **`for x in array` iteration:** Desugared to a counted loop from 0 to `len`, indexing each element.
- **`show()` for arrays:** Iterates elements, printing `[`, comma-separated values, `]`.

---

## 2026-03-23: LLVM codegen — pipeline operator desugaring

**Decision:** Compile the pipeline operator `a |> f` by desugaring it to a function call `f(a)` at the LLVM IR level.

**Rationale:** The pipeline operator is purely syntactic sugar — it passes the left-hand side as the first argument to the right-hand side function. Desugaring at compile time is the simplest and most efficient approach, producing identical code to an explicit function call with zero runtime overhead.

---

## 2026-03-23: LLVM codegen — match expressions via if-else chains

**Decision:** Compile `match` expressions as a chain of if-else comparisons with LLVM phi nodes to select the result.

**Rationale:** Match on literals (int, bool, string) and wildcards does not require jump tables or decision trees — a linear chain of comparisons is simple, correct, and sufficient for the current feature set. Phi nodes cleanly merge the result values from each arm at the join block.

**Key design choices:**
- **Integer/bool patterns:** Compare with `icmp eq`.
- **String patterns:** Compare with `strcmp == 0`.
- **Wildcard (`_`) and variable binding patterns:** Fall through unconditionally. Variable bindings allocate the matched value in scope.
- **Structure:** Each arm creates a "test" block and a "body" block. The test either branches to its body or falls through to the next arm's test. All body blocks branch to a merge block. A phi node at the merge block collects results from all arms.

---

## 2026-03-23: Enhanced semantic analysis error messages with "Did you mean?" suggestions

**Decision:** Add Levenshtein distance-based "Did you mean?" suggestions to undefined variable/function errors in semantic analysis.

**Rationale:** Typo-based errors are one of the most common mistakes. Suggesting the closest matching identifier significantly improves the developer experience, especially for newcomers. Levenshtein distance is the standard algorithm for edit-distance-based fuzzy matching.

**Key design choices:**
- Compute Levenshtein distance between the undefined name and all names in scope.
- Suggest the closest match if the distance is below a threshold (e.g., <= 2).
- Also improved arity mismatch messages with clearer wording.

---

## 2026-03-22: Module system — file-based imports with circular import prevention

**Decision:** Implement `import "path"` syntax for file-based module imports with circular import detection.

**Rationale:** A module system is essential for code organization in any non-trivial project. File-based imports are the simplest model that works — each `.dsl` file is a module, and importing it executes it in a shared interpreter environment, making its top-level definitions available.

**Key design choices:**
- **Syntax:** `import "relative/path.dsl"` — string literal path, resolved relative to the importing file's directory
- **Execution model:** Imported files are parsed and evaluated in the same interpreter, sharing the environment. Top-level `fn` and `let` definitions become available to the importer.
- **Circular import prevention:** The interpreter tracks `imported: HashSet<PathBuf>`. If a file is already imported, it's silently skipped.
- **Sema/type-checking skip:** Files with imports skip semantic analysis and type inference, since imported definitions aren't visible to static analysis yet.
- **CLI support:** `run_file()` in `main.rs` sets `source_dir` on the interpreter for correct relative path resolution.

---

## 2026-03-22: Generic types — built-in Option and Result enums

**Decision:** Implement `Option` (Some/None) and `Result` (Ok/Err) as pre-registered enum types with dedicated builtins (`unwrap`, `is_some`, `is_ok`).

**Rationale:** Option and Result are the most common generic types in modern languages. Pre-registering them as enums (rather than implementing a full generics system) provides immediate utility while deferring the complexity of parametric polymorphism.

**Key design choices:**
- `Option` has variants `Some(1)` and `None(0)` — registered in `register_builtins()` as an `EnumDef`
- `Result` has variants `Ok(1)` and `Err(1)` — similarly pre-registered
- `unwrap(val)` — extracts the inner value from `Some` or `Ok`, panics on `None` or `Err`
- `is_some(val)` / `is_ok(val)` — return bool indicating the variant
- Pattern matching works: `match opt { Some(x) -> x, None -> 0 }`
- Registered in sema and type inference with appropriate type schemes

---

## 2026-03-22: Algebraic Data Types — full enum evaluation

**Decision:** Implement full enum/ADT evaluation in the interpreter: variant construction, pattern matching on variants with data, and unit variant handling.

**Rationale:** Enums were already parsed but not evaluated. Full ADT support is essential for the functional paradigm and enables expressive data modeling (e.g., `Option`, `Result`, tree structures).

**Key design choices:**
- **Value representation:** `Value::Enum { enum_name: String, variant: String, fields: Vec<Value> }`
- **Variant construction:** `EnumName::Variant(args)` — parsed as `Expr::EnumVariant`, validated against enum definition at runtime
- **Unit variants:** `Color::Red` — registered as `Value::Enum` with empty fields during enum definition processing
- **Pattern matching:** `Pattern::Constructor` matches variant name and recursively destructures fields; `Pattern::Ident` checks if the ident is a known enum variant name (preventing false variable-binding matches)
- **Display:** Enums display as `Variant` (unit) or `Variant(field1, field2)` (with data)

---

## 2026-03-22: Operator overloading via magic methods

**Decision:** Support operator overloading on structs via specially-named methods (`__add__`, `__sub__`, `__mul__`, `__div__`, `__mod__`, `__neg__`, `__not__`, `__eq__`, `__lt__`).

**Rationale:** Operator overloading is critical for a DS/ML language where custom numeric types (vectors, matrices, complex numbers) need natural arithmetic syntax. The dunder-method pattern (from Python) is familiar to the target audience and requires no new syntax.

**Key design choices:**
- Binary ops: when both operands fail the standard type match, the interpreter checks if the left operand is a struct with a corresponding method (e.g., `__add__` for `+`)
- Unary ops: `-x` checks for `__neg__`, `not x` checks for `__not__`
- Comparison ops: `==` checks for `__eq__`, `<` checks for `__lt__`
- Required `eval_binary` to change from `&self` to `&mut self` since method calls modify the environment
- Implemented in `src/codegen/mod.rs`

---

## 2026-03-22: LLVM codegen — for loops, to_int, to_float extensions

**Decision:** Extend the LLVM compiler to support `for x in range(n)` loops, `to_int()`, and `to_float()` builtins.

**Rationale:** For loops are essential for practical programs. `to_int`/`to_float` enable numeric type conversions in compiled code. For loops are desugared to while loops at the LLVM IR level (init counter → loop condition → body with variable binding → increment).

**Key design choices:**
- For-loop compiles as: alloca loop var, evaluate range(n) to get limit, while loop with counter < limit, bind loop var = counter, execute body, increment counter
- `to_int()` compiles as: check tag, if float → fptosi, if int → passthrough, if bool → passthrough (0/1)
- `to_float()` compiles as: check tag, if int → sitofp, if float → passthrough
- Total LLVM test count: 22

---

## 2026-03-22: LLVM codegen via inkwell with typed value representation

**Decision:** Implement LLVM native compilation via the `inkwell` crate (LLVM 18 backend) in `src/codegen/llvm.rs`. Use a tagged-value representation for all runtime values.

**Rationale:** The tree-walking interpreter is convenient for development but too slow for production DS/ML workloads. LLVM codegen produces native ARM64/x86_64 binaries that run ~900x faster than interpreted code. The `inkwell` crate provides a safe, idiomatic Rust wrapper around the LLVM C API, avoiding the need for raw FFI.

**Key design choices:**
- **Typed value representation:** All values at the LLVM level are `{ i8 tag, double payload }` structs. Tags: 0=int, 1=float, 2=bool. Int and bool values are stored as bit-cast doubles. This avoids boxing/heap allocation for primitives while keeping a uniform representation.
- **Separate compilation path:** The `Compiler` struct in `src/codegen/llvm.rs` (~900 lines) is independent of the interpreter. The CLI dispatches to either interpreter or compiler based on `--compile` / `--emit-ir` flags.
- **show() builtin:** Compiled as a call to `printf` from libc, with format strings selected by runtime tag.
- **Numeric promotion:** `int + float` promotes the int to float at the LLVM IR level, matching interpreter behavior.
- **Scope model:** `HashMap<String, PointerValue>` stack, with `alloca` for all local variables. Functions get their own scope.
- **Break/continue:** Implemented via branch instructions to loop exit/header basic blocks (no exception-style signals needed in compiled code).
- **Currently supported:** int/float/bool literals, arithmetic (+,-,*,/,%), comparisons, boolean logic (and/or/not), variables (let/let mut), assignment, if/else, while loops, for loops (range(n)), break/continue, functions with recursion, show() builtin, string literals in show(), numeric promotion, to_int/to_float builtins.
- **Not yet supported:** arrays, lambdas/closures, pipeline operator, match, structs.
- **Output:** 33KB ARM64 native binary.

**CLI changes:**
- `dsl-lang <file.dsl>` — interpret (unchanged)
- `dsl-lang --compile <file.dsl> [output]` — compile to native binary
- `dsl-lang --emit-ir <file.dsl>` — print LLVM IR to stdout
- `dsl-lang --help` — show usage help

---

## 2026-03-22: Higher-order builtins (map, filter, reduce)

**Decision:** Add `map`, `filter`, and `reduce` as builtin functions rather than language-level syntax.

**Rationale:** Builtins are the simplest way to add higher-order array operations without new syntax or parser changes. They integrate naturally with the pipeline operator (`|>`) for idiomatic data transformation chains. As builtins, they are available immediately without imports and work with any function value (named functions, lambdas, closures).

**Key design choices:**
- `map(array, fn)` — transforms each element, returns new array
- `filter(array, fn)` — keeps elements where fn returns true, returns new array
- `reduce(array, initial, fn)` — folds array to single value with accumulator
- All three accept the array as first argument, enabling pipeline usage: `[1,2,3] |> map(fn(x) { x * 2 })`
- Implemented in the interpreter's builtin dispatch (`src/codegen/mod.rs`)
- Registered in sema and type inference with appropriate type schemes

---

## 2026-03-22: Struct evaluation — instantiation, field access, method calls

**Decision:** Implement full struct evaluation in the interpreter: instantiation via struct literals, field access via dot notation, and method calls via impl blocks with `self` binding.

**Rationale:** Structs were already parsed but not evaluated. Adding evaluation completes the OOP paradigm support and enables real data modeling. Method calls via `self` follow the same pattern as Python/Rust — the instance is implicitly passed as the first parameter.

**Key design choices:**
- Struct instances are stored as `Value::Struct { name, fields: HashMap<String, Value> }`
- Instantiation: `let r = Rect { w: 5.0, h: 3.0 }` — all fields must be provided
- Field access: `r.w` — evaluated as `Expr::FieldAccess`
- Method calls: `r.area()` — the interpreter looks up the struct's impl block, finds the method, and binds `self` to the instance
- Methods use `self` as their first parameter (e.g., `fn area(self) { ... }`)
- `self.field` inside method bodies accesses the struct's fields

---

## 2026-03-22: Parser `self` token handling

**Decision:** The parser now handles `self` as both a valid parameter name in function signatures and as a primary expression in method bodies.

**Rationale:** The lexer tokenizes `self` as `TokenKind::Self_` (a keyword). The parser previously did not handle `Self_` in expression position, causing parse errors when method bodies referenced `self` or `self.field`. The fix ensures `Self_` is recognized in `parse_primary()` as an identifier expression (producing `Expr::Identifier("self")`) and in parameter lists as a valid parameter name.

---

## 2026-03-22: Hindley-Milner type inference with tensor shape types

**Decision:** Implement Algorithm W (Damas-Milner) for type inference, extended with tensor shape dimension variables.

**Rationale:** HM inference gives us full type safety with minimal annotation burden — ideal for a DS/ML audience that wants Python-level convenience with compile-time guarantees. Tensor shape types as dimension variables (`ShapeDim::Var`) allow shape inference to work alongside regular type inference using the same unification machinery.

**Key design choices:**
- Separate `src/types/` module (not merged into sema) — keeps concerns separate and allows sema to remain lightweight
- `Ty` and `ShapeDim` are distinct enums — shape variables are unified independently from type variables
- Let-polymorphism: function types are generalized after body analysis, enabling the identity function to be used at multiple types
- Monomorphic self-binding during function body analysis (for recursion), re-generalized after
- Builtins have polymorphic type schemes (e.g., `push: ∀a. ([a], a) -> [a]`)
- Int/float numeric promotion mirrors interpreter behavior (`int + float → float`)
- Error recovery: inference continues after errors by substituting fresh type variables

---

## 2026-03-22: `show` instead of `print`

**Decision:** Use `show` as the output builtin, not `print` or `println`.

**Rationale:** User preference. `show` is more concise and distinct from other languages.

**Behavior:** `show(args...)` is variadic, prints all arguments space-separated with a trailing newline.

---

## 2026-03-22: Semantic analysis skipped in REPL

**Decision:** The semantic analyzer only runs in file mode, not in the REPL.

**Rationale:** The REPL evaluates one line at a time with persistent state. Running sema per-line would flag variables defined in previous lines as undefined. A future improvement could track cumulative REPL state in the analyzer.

---

## 2026-03-22: Nested `fn` desugared to `let` + lambda

**Decision:** `fn name(params) { body }` inside a block is parsed as `let name = fn(params) { body }`.

**Rationale:** This makes nested functions closures that capture their enclosing scope, which is the expected behavior. It avoids needing a separate "local function" concept in the AST. The top-level `parse_item()` still handles `fn` as `Item::Function` for module-level functions.

---

## 2026-03-22: Control flow via error signals

**Decision:** `return`, `break`, and `continue` are implemented as `EvalError` variants with a `Signal` enum, not as separate control-flow types.

**Rationale:** This is the simplest approach for a tree-walking interpreter. The evaluation functions have a uniform `Result<Value, EvalError>` signature. Each loop/function call site catches the relevant signal. This pattern is used by many interpreter implementations (e.g., Crafting Interpreters).

---

## 2026-03-22: Functions self-bind for recursion

**Decision:** When calling a function, the interpreter binds the function itself in the call scope before binding parameters.

**Rationale:** Without this, recursive calls fail because the function name is not in the closure's captured environment (the closure captures the env at definition time, before the function is added). Self-binding in the call scope solves both direct recursion and mutual recursion within a scope.

---

## 2026-03-22: Int/float auto-promotion

**Decision:** Binary operations between `int` and `float` auto-promote the int to float.

**Rationale:** This is the expected behavior for a DS/ML language. Forcing explicit casts for `2 + 3.5` would be frustrating. The promotion happens in `eval_binary()` before the main match.

---

## 2026-03-22: `#` for comments (Python-style)

**Decision:** Use `#` for line comments, not `//` (C-style) or `--` (Haskell/SQL).

**Rationale:** The primary audience is data scientists, many of whom are most familiar with Python. `#` is also used in R, Ruby, and shell scripts.

---

## 2026-03-22: Optional semicolons

**Decision:** Semicolons are optional everywhere. The parser calls `eat_semicolon()` after statements.

**Rationale:** Mandatory semicolons feel noisy for a scripting/DS language. Optional semicolons allow both `let x = 1` and `let x = 1; let y = 2` on one line.

---

## 2026-03-22: Interpreter first, LLVM later

**Decision:** Build a tree-walking interpreter before LLVM codegen.

**Rationale:** LLVM setup has a high upfront cost (installing LLVM, learning inkwell API, IR generation). The interpreter allows testing the language design immediately. The interpreter lives in `src/codegen/mod.rs` so it can be replaced in-place when LLVM codegen is ready.

---

## 2026-03-22: Rust as implementation language

**Decision:** Use Rust, not C++.

**Rationale:** Memory safety, modern error handling (`Result`/`Option`), strong pattern matching (ideal for compiler code), and the `inkwell` crate provides an idiomatic LLVM wrapper.

---

## 2026-03-22: Hand-written recursive descent parser

**Decision:** No parser generator (pest, nom, lalrpop). Hand-written recursive descent.

**Rationale:** Best error messages. Full control over error recovery. Easier to add new syntax incrementally. This is what GCC, Clang, Rust, Go, and V8 all use.


---

## 2026-03-26: GPU PTX emission via NVPTX LLVM backend

**Decision:** Emit real PTX assembly for `@gpu`-annotated functions using LLVM's built-in NVPTX backend (`nvptx64-nvidia-cuda` target triple), rather than a separate CUDA compiler or stub approach.

**Rationale:** LLVM already contains a production-quality NVPTX backend used by major ML frameworks. Using it via `inkwell` keeps the toolchain self-contained (no separate CUDA SDK required for PTX emission). PTX is the stable NVIDIA intermediate representation — it runs on all CUDA-capable GPUs regardless of sm version.

**Implementation details:**
- Module bitcode round-trip (`write_bitcode_to_memory` + `create_module_from_ir`) clones the host module for NVPTX retargeting without modifying host IR
- `nvvm.annotations` metadata (`!{fn_ref, !"kernel", i32 1}`) marks entry points as CUDA kernel functions per NVVM spec
- `DSL_GPU_ARCH` (default `sm_80`) and `DSL_GPU_PTX_FEATURES` (default `+ptx70`) allow users to target older GPUs without recompiling DSL-Lang itself
- PTX emission is non-fatal: if LLVM was built without NVPTX target support, `--compile` prints a warning and continues producing the native binary

**Trade-offs:**
- CUDA driver API dispatch (loading PTX + launching kernels) is deferred to v0.7.1 — the PTX file is emitted but the host code to call it must still be written manually
- Requires LLVM built with NVPTX target (`llvm-config --targets-built | grep NVPTX`); most package manager LLVM builds include it


---

## 2026-03-26: CUDA dispatch wrapper pattern — CPU fallback via IR wrapper

**Decision:** Generate a host-side LLVM IR dispatch wrapper for each `@gpu`-annotated function rather than patching call sites or using a separate DSL runtime layer.

**Rationale:** The wrapper pattern is transparent to callers — the DSL programmer writes `double(x)` and the compiled binary automatically tries GPU first, falls back to CPU. No DSL syntax changes are needed. The wrapper is generated during the LLVM codegen third pass, after all function bodies are compiled, so it can reference the renamed `__cpu_impl` without circular dependencies.

**Implementation details:**
- Original CPU body renamed to `<name>__cpu_impl` via `as_global_value().set_name()`
- New `<name>` wrapper: alloca f64 in/out stack buffers → call `dsl_cuda_launch_f64` → branch on `rc == 0` → GPU path returns f64-reinterpreted-as-i64 → CPU path forwards all args to `__cpu_impl`
- `runtime/cuda_launch.c` uses `dlopen`/`LoadLibrary` so the binary compiles without CUDA SDK; CUDA driver is resolved at run time
- When `cuda_launch.c` is not found (stripped binary), an auto-generated temp-file stub (`return 1`) ensures the linker never gets an undefined-symbol error

**Trade-offs:**
- The current ABI handles only single-element scalar dispatch through the `dsl_cuda_launch_f64(in*, out*, n)` interface. True tensor/array dispatch (passing multi-element arrays) requires DSL array pointer unwrapping — planned for v0.7.2
- The PTX path is embedded as `dsl_program.ptx` — a fixed name. A mechanism to embed the PTX path relative to the binary's actual path is planned (likely via `readlink /proc/self/exe` on Linux, `_NSGetExecutablePath` on macOS)


---

## 2026-03-26: Distribution strategy — package managers + one-liner installers

**Decision:** Support four distribution channels simultaneously: Homebrew (macOS/Linux), Winget (Windows), Chocolatey (Windows), and direct installers (`curl | sh`, PowerShell `irm | iex`, NSIS `.exe`, macOS `.pkg`).

**Rationale:** Different users expect different install experiences. macOS developers reach for `brew install`; Windows corporate users reach for `winget`; the curl|sh pattern is the fastest path for CI/servers. Supporting all channels maximises adoption without requiring users to change their workflow.

**SHA256 auto-patching:** All package manager manifests contain `FILL_IN_SHA256_*` placeholders. The release workflow generates `checksums.txt` then runs `sed` to patch the hashes. This means the manifests in-repo are always correct for the latest release after a tag is pushed — no manual editing required.

**Repo URL:** All `YOUR_ORG/dsl-lang` placeholders replaced with `samantsagar/dsl_language` (the actual GitHub repo name uses underscore, not hyphen).

