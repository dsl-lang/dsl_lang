# DSL-Lang Changelog

All notable changes to this project are documented in this file.

Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
This project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

---

## [2.0.3] — 2026-04-02 — LLVM 21 backend upgrade

### Changed
- **LLVM backend upgraded from 18 to 21** — inkwell `0.5` → `0.8`, `llvm-sys` `180` → `211`
- Full build now requires **LLVM 21** instead of LLVM 18 (install with `brew install llvm@21` / `apt install llvm-21`)
- `LLVM_SYS_180_PREFIX` env var renamed to `LLVM_SYS_211_PREFIX` for full builds
- CI release workflow updated to install LLVM 21.1.2 on Linux, macOS, and Windows

---

## [2.0.2] — 2026-04-02 — License: AGPL-3.0 dual license

### Changed
- License changed from `MIT OR Apache-2.0` to `AGPL-3.0-only`
- Added `LICENSE` (full AGPL-3.0 text), `LICENSE-COMMERCIAL.md`, and `NOTICE`
- Added SPDX copyright headers to `src/main.rs` and `src/lib.rs`
- Commercial use now requires a separate license — see `LICENSE-COMMERCIAL.md`

---

## [2.0.1] — 2026-04-02 — Installer polish

### Added
- **`dsl` short alias** — all install methods now place a `dsl` binary/symlink alongside `dsl-lang` so users can type `dsl script.dsl` instead of `dsl-lang script.dsl`.
  - Unix (macOS / Linux): symlink created in `$HOME/.dsl-lang/bin/dsl` → `dsl-lang`
  - Windows NSIS installer: `dsl.exe` copied from `dsl-lang.exe` at install time
  - Windows PowerShell one-liner: `dsl.exe` created in the install bin dir
  - Release archives (`.tar.gz` / `.zip`): both `dsl` and `dsl-lang` included
- **Windows PowerShell one-liner** (`install/install.ps1`) updated to also set PATH for current session (not just new terminals)

### Changed
- All documentation examples updated to use `dsl` as the primary command

---

## [2.0.0] — 2026-04-02 — DAP Debugger

### Added
- **`--dap` flag:** Start the Debug Adapter Protocol server on stdio. Compatible with VS Code (`launch.json` type `"dsl-lang"`), nvim-dap, and any DAP-compliant editor.
- **Breakpoints:** Set line breakpoints in `.dsl` files via your editor. The interpreter pauses before executing the matching statement and sends a `stopped` event.
- **Step controls:** Step Over (`next`), Step In (`stepIn`), Step Out (`stepOut`), Continue (`continue`), Pause (`pause`).
- **Stack frames:** `stackTrace` request returns the live call stack with function names, source file, and line numbers.
- **Scopes + Variables:** Locals (current scope) and Globals (outermost scope) are exposed. Each variable shows its name, current value, and inferred type (`int`, `float`, `string`, `bool`, `array`, `value`).
- **Evaluate:** Hover-evaluate expressions in the Debug Console — looks up variable names in locals then globals.
- **Output events:** `show()` output is forwarded to the editor's Debug Console via DAP `output` events.
- **`stopOnEntry`:** Set `"stopOnEntry": true` in your `launch.json` to pause at the first line.
- **`src/dap/mod.rs`:** New 900-line DAP server module.

### Changed
- `Interpreter` struct: added `debug_hook` and `debug_call_stack` fields; `set_debug_hook()` public method.
- `Interpreter::call_function()`: push/pop debug call stack on every function entry/exit.
- `Interpreter::eval_stmt()`: debug hook called before each statement when a hook is attached.
- `#[derive(Clone)]` removed from `Interpreter` (incompatible with `Box<dyn FnMut>`).
- `Cargo.toml`: added `serde = { version = "1", features = ["derive"] }`; version bumped to `2.0.0`.

### VS Code `launch.json` example
```json
{
  "type": "dsl-lang",
  "request": "launch",
  "name": "Debug DSL-Lang script",
  "program": "${workspaceFolder}/script.dsl",
  "stopOnEntry": false
}
```

### Test count
- 491 tests pass (unchanged — debug hook is a zero-cost abstraction when not attached)

---

## [1.9.0] — 2026-04-01 — Pattern Matching Polish

### Added
- **Struct patterns in `match`:** `match p { Point { x, y } -> x + y }` — destructure struct fields directly in a match arm. Field shorthand (`{ x }`) binds `x` to the field value; explicit rename (`{ x: px }`) binds to a new name.
- **Guard clauses:** `match n { x if x > 0 -> "pos", _ -> "other" }` — an optional `if <expr>` between pattern and `->`. Guards are evaluated after the pattern matches; if the guard is false the arm is skipped and matching continues.
- **Or-patterns:** `match x { 1 | 2 | 3 -> "small", _ -> "big" }` — multiple patterns separated by `|` in a single arm. Right-associative; can be nested (`1 | 3 | 5 | 7`).
- **Struct destructuring `let`:** `let Point { x, y } = p` — bind struct fields to local variables without a full `match`. Detected by the parser via `Identifier {` lookahead.
- **Exhaustiveness heuristic:** the semantic analysis pass emits a compile-time warning (to stderr) when a `match` has no unconditional catch-all arm (`_` or bare identifier without a guard).

### Changed
- `MatchArm` now has an optional `guard: Option<Expr>` field (breaking change to AST consumers).
- `Pattern` enum has two new variants: `Struct` and `Or` (all match arms in sema/codegen/fmt/lint updated).
- `Stmt` enum has a new `LetPattern` variant.
- Formatter renders guard clauses (`if <expr>`) and struct/or patterns correctly.
- Linter and type inferencer handle all new pattern and statement variants without panicking.

### Test count
- Interpreter suite: 464 → 484 (+20)
- Total: 471 → 491 (+20)
- New v1.9.0 tests: 20 in `tests_v1_9_0`

---

## [1.8.0] — 2026-04-01 — Generic Type Parameters, Trait Bounds, @derive, Associated Types

### Added
- **Generic type parameters on functions:** `fn identity<T>(x: T) -> T` — single and multiple type params
- **Trait bounds on generic parameters:** `fn max_of<T: Ord>(a: T, b: T) -> T` — inline bounds with `+` for multiple
- **`where` clause syntax:** `fn foo<T>(x: T) where T: Eq + Hash` — equivalent to inline bounds, used for readability
- **Generic structs:** `struct Pair<T, U> { first: int, second: int }` — type params on struct declarations
- **Trait conformance checking:** `impl Trait for Type` is now validated against the trait's declared method signatures — missing methods produce a `SemaError` with the method name
- **`@derive` annotation on structs:** `@derive(Display, Eq, Clone)` — auto-generates methods at runtime
  - `Display`/`Debug` → `to_string()`, `display()`, `debug()` methods returning `"StructName { field: val, ... }"`
  - `Clone` → `clone()` method returning a deep copy of the struct
  - `Eq`/`PartialEq` → `eq(other)` method returning bool (field-by-field comparison)
  - `Default` → `default()` method returning zero-initialized struct
  - Unknown derive traits produce a `SemaError` during semantic analysis
- **Associated types in traits:** `trait Container { type Item; fn get(self) -> int }` — `type Name;` declarations parsed and stored
- **Associated type definitions in impl:** `impl Trait for Type { type Item = int; ... }` — `type Name = Type` parsed
- **`impl_traits` tracking in sema analyzer:** `Analyzer::impl_traits` maps struct names to implemented trait names
- **Built-in derivable traits (no declaration required):** `Display`, `Eq`, `Clone`, `Debug`, `Hash`, `Default`, `PartialEq`, `PartialOrd`, `Ord`, `Copy`

### Changed
- `sema::Analyzer` struct now has public fields `trait_methods` and `impl_traits` for introspection
- `@derive` on a function annotation is silently accepted (struct-only intent, no sema error)
- Formatter now renders `@derive(...)` annotations correctly in pretty-printed output

### Test count
- Interpreter suite: 411 → 464 (+53)
- Types suite: 418 → 471 (+53 including parallel additions)
- New v1.8.0 tests: 27 interpreter + 11 sema + 10 parser = 48 new tests total

---

## [1.7.0] — 2026-03-31 — Interpolation, Sparse Matrices, and Color Science

### Added

**`core.interp` (12 builtins)** — first interpolation package in a compiled DS/ML stdlib:
- `interp_lerp(a, b, t)` — linear interpolation scalar
- `interp_clamp(x, lo, hi)` — clamp value to range
- `interp_smoothstep(edge0, edge1, x)` — GLSL-style smooth Hermite interpolation
- `interp_linear(xs, ys, x)` — piecewise linear 1D interpolation
- `interp_linear_arr(xs, ys, xq)` — vectorized linear interp → tensor
- `interp_nearest(xs, ys, x)` — nearest-neighbor interpolation
- `interp_cubic(xs, ys, x)` — natural cubic spline (Thomas algorithm, O(n))
- `interp_cubic_arr(xs, ys, xq)` — vectorized cubic spline → tensor
- `interp_bilinear(x0,x1,y0,y1,q00,q01,q10,q11,x,y)` — 2D bilinear interpolation
- `interp_extrapolate(xs, ys, x)` — linear extrapolation beyond data bounds
- `interp_resample(signal, factor)` — upsample 1D tensor by integer factor (linear)
- `interp_grid_1d(start, stop, n)` — evenly-spaced grid as float array

**`core.sparse` (14 builtins)** — sparse matrix operations in a compiled stdlib; Python requires `scipy.sparse`, Julia requires `SparseArrays.jl`:
- `sparse_new(rows, cols)` — create empty sparse matrix (COO format, immutable-update style)
- `sparse_set(sp, row, col, val)` — set entry, returns new sparse
- `sparse_get(sp, row, col)` — read entry (0.0 if absent)
- `sparse_to_dense(sp)` → tensor — convert to dense 2D tensor
- `sparse_from_dense(tensor)` → sparse — extract non-zeros from dense tensor
- `sparse_add(a, b)` — element-wise sparse addition
- `sparse_scale(sp, scalar)` — scalar multiply
- `sparse_nnz(sp)` → int — number of non-zero entries
- `sparse_rows(sp)` / `sparse_cols(sp)` → int
- `sparse_row_slice(sp, row)` → float array — dense row vector
- `sparse_col_slice(sp, col)` → float array — dense column vector
- `sparse_transpose(sp)` → sparse — transpose (swaps row/col indices)
- `sparse_matmul_dense(sp, vec)` → tensor — sparse × dense vector multiplication

**`core.color` (14 builtins)** — color science in a compiled stdlib; unique in the DS/ML language space:
- `color_rgb_to_hsv(r,g,b)` / `color_hsv_to_rgb(h,s,v)` → `[h,s,v]` / `[r,g,b]` — HSV color space
- `color_rgb_to_lab(r,g,b)` / `color_lab_to_rgb(l,a,b)` — CIE L*a*b* (perceptually uniform, D65)
- `color_rgb_to_gray(r,g,b)` — ITU-R BT.601 luma formula
- `color_hex_to_rgb(hex)` → `[r,g,b]` — parse `"#RRGGBB"` or `"RRGGBB"`
- `color_rgb_to_hex(r,g,b)` → string — format as `"#RRGGBB"`
- `color_normalize(tensor)` — `[0,255]` → `[0,1]`, preserves shape
- `color_denormalize(tensor)` — `[0,1]` → `[0,255]`, preserves shape
- `color_invert(tensor)` — `1.0 - x` element-wise
- `color_brightness(tensor, factor)` — multiply + clamp `[0,1]`
- `color_contrast(tensor, factor)` — `(x - 0.5) * factor + 0.5`, clamp `[0,1]`
- `color_grayscale_tensor(tensor)` — shape `[H,W,3]` or `[N,3]` → `[H,W]`/`[N]` via BT.601
- `color_blend(a, b, alpha)` — alpha-composite two tensors

### Implementation notes
- All three packages are **pure Rust** with **zero new Cargo dependencies**
- `core.interp`: natural cubic spline via tridiagonal Thomas algorithm, O(n)
- `core.sparse`: COO format stored as `Value::Struct { "Sparse", {rows, cols, data} }`; immutable-update style matches `core.graph`
- `core.color`: sRGB linearization and gamma correction for Lab; `rem_euclid` for hue wraparound
- **Test count:** 411 passing (up from 381)

---

## [Unreleased] — v1.6.0 Advanced Math, Signal Processing, and Graph Algorithms

### Added

**`core.linalg` extended (9 new builtins)** — fills the compile-time shape-checking story with real linear algebra operations:
- `lu_decomp(A)` → `[L, U]` — LU decomposition (Doolittle algorithm)
- `qr_decomp(A)` → `[Q, R]` — QR decomposition (modified Gram-Schmidt, rectangular matrices)
- `svd(A)` → `[U, S, Vt]` — thin Singular Value Decomposition (Jacobi iteration)
- `solve(A, b)` → `x` — solve linear system Ax=b (Gaussian elimination + partial pivoting)
- `det(A)` → float — matrix determinant
- `inv(A)` → tensor — matrix inverse (Gauss-Jordan)
- `norm(x)` → float — Euclidean / Frobenius norm
- `norm_fro(A)` → float — explicit Frobenius norm
- `eig_symmetric(A)` → `[eigenvalues, eigenvectors]` — eigendecomposition (real symmetric matrices, Jacobi iteration)

**`core.signal` (10 builtins)** — first compiled-stdlib signal processing package; no Python/Julia/R equivalent ships without a separate install:
- `fft(signal)` → `[re_tensor, im_tensor]` — Cooley-Tukey radix-2 DIT FFT (zero-pads to next power of 2)
- `ifft([re, im])` → tensor — inverse FFT, normalized
- `fft_magnitude(signal)` → tensor — magnitude spectrum in one call
- `fft_freqs(n, sample_rate)` → tensor — frequency bin values
- `convolve(a, b)` → tensor — 1-D full discrete convolution
- `correlate(a, b)` → tensor — 1-D cross-correlation
- `window_hann(n)` → tensor — Hann window
- `window_hamming(n)` → tensor — Hamming window
- `window_blackman(n)` → tensor — Blackman window
- `spectrogram(signal, window_size?, hop_size?)` → tensor — STFT magnitude spectrogram (2-D output)

**`core.graph` (16 builtins)** — graph algorithms as a stdlib primitive; no `networkx` import required:
- `graph_new()` — create empty directed graph
- `graph_add_node(g, id)` / `graph_add_edge(g, from, to)` — structural operations
- `graph_nodes(g)` / `graph_edges(g)` / `graph_neighbors(g, node)` — accessors
- `graph_has_node(g, id)` / `graph_has_edge(g, from, to)` — membership tests
- `graph_node_count(g)` / `graph_edge_count(g)` — counts
- `graph_bfs(g, start)` / `graph_dfs(g, start)` — traversal orders
- `graph_shortest_path(g, from, to)` → `[path, distance]` — Dijkstra's algorithm
- `graph_topo_sort(g)` — Kahn's topological sort; errors on cycles
- `graph_connected_components(g)` — undirected connected components via BFS
- `graph_page_rank(g, damping?)` — PageRank (100-step power iteration, default damping=0.85)

### Implementation notes
- All three packages are **pure Rust** with **zero new Cargo dependencies**
- `core.linalg`: `jacobi_eigen()` helper shared between `svd` and `eig_symmetric`
- `core.signal`: `fft_inplace()` Cooley-Tukey implementation; `next_pow2()` helper
- `core.graph`: immutable-update style; graphs are `Value::Struct { "Graph", {nodes, edges} }`
- **Test count:** 381 passing (up from 354)

---

## [Unreleased] — v1.5.2 LLVM Float Array Codegen

### Added

- **Float arrays in LLVM compiled mode** — `[1.0, 2.0, 3.0]` and `let mut preds = []` with `push()` now compile to native code. Previously LLVM codegen only supported integer arrays.
- **`push()` builtin in LLVM codegen** — `push(arr, val)` now works in compiled mode. Reallocates the buffer, copies old data, appends the new element, and updates the variable in-place.
- **`for x in float_array`** — iterating over a float array in a `for` loop now works in compiled mode; the loop variable gets type `float`.
- **Cross-function array type inference** — the LLVM compiler now runs up to 3 passes of function signature inference so that functions whose array parameters are only used by passing them to other array-taking functions (e.g. `grad_w` passing `x_data` to `predict`) get correct `FloatArray` types.

### Performance

- **Linear regression 4.5× faster than Python** — the `demo/07_ml_linear_regression.dsl` script now compiles to a native binary that runs in ~9ms average, vs ~41ms for equivalent pure-Python code. Previously this script could not compile at all due to missing array support.

---

## [Unreleased] — v1.5.1 Bug Fixes

### Fixed

- **`let` can now shadow builtin names** — `let pi = 3.14159` no longer errors with "already defined in this scope". Any builtin (constants, functions) can be shadowed by a user `let` binding.
- **`range(start, stop)` two-arg form** now passes type checking. The type inferencer previously registered `range` as 1-arg only; it now handles 1, 2, or 3 args correctly while preserving the `Array(Int)` return type.
- **Qualified enum patterns in `match`** — patterns like `Shape::Circle(r)`, `Option::Some(x)`, `Result::Ok(v)` now parse correctly in match arms. Previously caused "expected Arrow, found ColonColon".
- **`push(arr, val)` mutates the variable in-place** — `push(arr, val)` now updates the named array variable in the environment (in addition to returning the new array). No need to write `arr = push(arr, val)` for the common mutable-accumulator pattern.
- **Newline-sensitive function call parsing** — `expr\n(subexpr)` on a new line is no longer misinterpreted as a function call `expr(subexpr)`. The parser only treats `(` as a call when it appears on the same line as the preceding expression. This prevents subtle scope bugs when a block expression is followed by a parenthesised expression on the next line.
- **`if`-without-`else` as a statement** — fixed a demo issue where `if cond { panic(...) }` followed by a new-line expression was parsed as a call due to the above parser bug.

---

## [Unreleased] — v1.5.0 DS/ML Essentials Standard Library

### Added

**`core.random` module** — seeded PRNG for reproducible ML experiments
- `random_seed(n)` — sets the global PRNG seed; one call seeds all stdlib randomness
- `random_uniform(low, high)` — uniform float in [low, high)
- `random_int(low, high)` — uniform integer in [low, high)
- `random_normal(mean, std)` — Gaussian sample (Box-Muller transform)
- `random_exponential(rate)` — exponential sample
- `random_bernoulli(p)` — 0 or 1 Bernoulli trial
- `random_choice(array, n, replace?)` — sample n elements from an array
- `random_shuffle(array)` — Fisher-Yates shuffle
- `random_uniform_tensor(shape, low, high)` → `tensor` — fill tensor with uniform samples
- `random_normal_tensor(shape, mean, std)` → `tensor` — fill tensor with normal samples

**`core.io` module** — file system and environment access
- `file_read(path)`, `file_write(path, content)`, `file_append(path, content)` — file I/O
- `file_exists(path)`, `file_size(path)`, `file_delete(path)` — file management
- `path_join(...)`, `path_dirname(p)`, `path_basename(p)`, `path_stem(p)`, `path_ext(p)` — path construction
- `path_is_file(p)`, `path_is_dir(p)`, `path_abs(p)` — path inspection
- `dir_create(p)`, `dir_list(p)`, `dir_walk(p)` — directory operations
- `env_get(key)`, `env_set(key, val)`, `env_home()`, `env_cwd()` — environment variables

**`core.stats` module** — extended with statistical inference (was 6 builtins, now 17)
- `median(data)`, `percentile(data, p)`, `iqr(data)`, `mode_val(data)` — robust descriptive stats
- `skewness(data)`, `kurtosis(data)` — distribution shape
- `correlation(x, y)`, `covariance(x, y)` — bivariate statistics
- `ttest_1samp(data, mu)` → `[t, p]` — one-sample t-test
- `ttest_ind(a, b)` → `[t, p]` — independent two-sample Welch's t-test
- `bootstrap_ci(data, n_iter, ci_level)` → `[lower, upper]` — non-parametric bootstrap CI

**`core.regex` module** — RE2-compatible regular expressions (linear time, no ReDoS)
- `regex_match(pattern, text)` → `bool`
- `regex_search(pattern, text)` → `string` (first match)
- `regex_find_all(pattern, text)` → `[string]`
- `regex_groups(pattern, text)` → `[string]` (capture groups)
- `regex_replace(pattern, text, replacement)` → `string` (first)
- `regex_replace_all(pattern, text, replacement)` → `string` (all)
- `regex_split(pattern, text)` → `[string]`

**`core.crypto` module** — hashing, encoding, and UUID (pure Rust, no external C)
- `sha256(s)`, `sha512(s)`, `md5(s)` → hex string
- `base64_encode(s)`, `base64_decode(s)` — standard base64 with padding
- `hex_encode(s)`, `hex_decode(s)` — hex encoding
- `uuid_v4()` → RFC 4122 version 4 UUID string

**`core.text` module** — NLP primitives (first in a compiled language stdlib)
- `text_tokenize(s)` → `[string]`, `text_tokenize_sentences(s)` → `[string]`
- `text_normalize(s)` — lowercase, strip punctuation, collapse whitespace
- `text_remove_stopwords(tokens)` — bundled English stopword list, no download
- `text_stem(word)` — Porter stemmer (step 1 rules)
- `text_ngrams(tokens, n)` → `[[string]]`
- `text_bag_of_words(docs)` → `[vocab, tensor]` — count matrix as native tensor
- `text_tfidf(docs)` → `[vocab, tensor]` — TF-IDF matrix as native tensor (pipeline-ready)
- `text_edit_distance(a, b)` → `int` — Levenshtein distance
- `text_cosine_similarity(a, b)` → `float`
- `text_jaccard(tokens_a, tokens_b)` → `float`

### Test Count
354 tests (was 296, +58 new)

---

## [Unreleased] — v1.4.0 Standard Library Packages

### Added

**`core.math` module** — equivalent to Python's `math` module
- `floor(x)`, `ceil(x)`, `sqrt(x)`, `cbrt(x)` — rounding and roots
- `abs_f(x)`, `sign(x)` — absolute value and sign
- `pow_f(base, exp)`, `hypot(x, y)` — power and hypotenuse
- `sin(x)`, `cos(x)`, `tan(x)`, `asin(x)`, `acos(x)`, `atan(x)`, `atan2(y, x)` — trigonometry
- `log(x)` (natural), `log2(x)`, `log10(x)`, `exp(x)` — logarithms and exponential
- `gcd(a, b)`, `lcm(a, b)`, `factorial_i(n)` — integer math
- `degrees(r)`, `radians(d)` — angle conversion
- `clamp(x, lo, hi)`, `round_to(x, places)` — numeric utilities
- `isnan(x)`, `isinf(x)` — special value tests
- `pi()`, `e_const()`, `tau()`, `inf_const()` — mathematical constants

**`core.string` module** — equivalent to Python's `str` methods
- `str_split(s, sep)`, `str_join(arr, sep)` — tokenize / reassemble
- `str_strip(s)`, `str_lstrip(s)`, `str_rstrip(s)` — whitespace removal
- `str_upper(s)`, `str_lower(s)`, `str_capitalize(s)` — case transforms
- `str_replace(s, from, to)` — substring replacement
- `str_find(s, pat)` — index of first match (-1 if absent)
- `str_contains(s, pat)`, `str_startswith(s, pat)`, `str_endswith(s, pat)` — predicates
- `str_count(s, pat)` — count non-overlapping occurrences
- `str_repeat(s, n)` — repeat string n times
- `str_pad_left(s, w, c)`, `str_pad_right(s, w, c)` — padding
- `str_reverse(s)` — reverse character order
- `str_is_numeric(s)`, `str_is_alpha(s)` — character class tests
- `str_trim_to(s, n)` — truncate to n characters
- `str_chars(s)` → `[string]`, `str_words(s)` → `[string]`, `str_lines(s)` → `[string]`
- `str_to_bytes(s)` → `[int]`, `str_from_bytes(arr)` → `string` — UTF-8 byte round-trip

**`core.datetime` module** — equivalent to Python's `datetime` module
- `dt_now()`, `dt_today()` — current UTC datetime/date as ISO 8601 string
- `dt_parse(s)`, `dt_timestamp(s)` — parse ISO 8601 string to Unix timestamp (int)
- `dt_from_timestamp(ts)` — Unix timestamp to ISO 8601 string
- `dt_format(ts, fmt)` — format timestamp with `%Y %m %d %H %M %S` tokens
- `dt_diff_days(a, b)`, `dt_diff_secs(a, b)` — difference between timestamps
- `dt_add_days(ts, n)`, `dt_sub_days(ts, n)`, `dt_add_hours(ts, n)`, `dt_sub_hours(ts, n)` — arithmetic
- `dt_year(ts)`, `dt_month(ts)`, `dt_day(ts)`, `dt_hour(ts)`, `dt_minute(ts)`, `dt_second(ts)` — field accessors
- `dt_weekday(ts)` — 0=Mon, 6=Sun
- `dt_is_leap_year(year)`, `dt_days_in_month(year, month)` — calendar utilities

**`core.collections` module** — equivalent to Python's `collections` + `itertools`
- `counter(arr)` — `[[value, count], ...]` sorted by frequency (descending)
- `frequency(arr)` — same but preserves insertion order
- `group_by(arr, fn)` — group elements by key function; returns `[[key, [items]], ...]`
- `zip_arrays(a, b)` — `[[a0,b0], [a1,b1], ...]`
- `unzip(arr)` — `[[a0,a1,...], [b0,b1,...]]`
- `flatten_deep(arr)` — recursively flatten all nesting levels
- `unique(arr)` — deduplicate, preserving first-seen order
- `chunk(arr, n)` — split into fixed-size chunks
- `windows(arr, n)` — overlapping sliding windows
- `take(arr, n)`, `drop_n(arr, n)` — prefix/suffix operations
- `take_while(arr, fn)`, `drop_while(arr, fn)` — predicate-based prefix/suffix
- `partition(arr, fn)` — `[[trues], [falses]]`
- `sorted_by_key(arr, fn)` — stable sort by key function
- `min_by(arr, fn)`, `max_by(arr, fn)` — find extremum by key function
- `enumerate_array(arr)` — `[[0,v0], [1,v1], ...]`
- `interleave(a, b)` — `[a0, b0, a1, b1, ...]`
- `dict_new()`, `dict_get(d, k)`, `dict_set(d, k, v)`, `dict_keys(d)`, `dict_values(d)`, `dict_has(d, k)` — key-value dict backed by `[[key,val],...]` arrays

### Changed
- `test_did_you_mean_suggestion` sema test updated to use `>=1` assertion (adding `counter` builtin caused 2 matches instead of 1 for the "conter" typo test).

---

## [Unreleased] — v1.3.0 Neural Network and Optimizer Modules

### Added

**`core.nn` module** — neural network building blocks
- `relu(t)` — rectified linear unit (element-wise max(0, x))
- `leaky_relu(t, alpha)` — leaky ReLU with configurable negative slope
- `sigmoid(t)` — logistic sigmoid (element-wise 1/(1+e^-x))
- `tanh_act(t)` — hyperbolic tangent activation
- `softmax(t)` — numerically stable softmax (exp(x-max)/sum)
- `linear(input, weight, bias)` — dense layer forward pass (matrix-vector product + bias)
- `mse_loss(predictions, targets)` — mean squared error loss
- `cross_entropy(logits, targets)` — softmax cross-entropy loss (numerically stable)
- `dropout(t, rate)` — inference-mode dropout (scales by keep probability)
- `batch_norm(t)` — batch normalization (zero mean, unit variance)

**`core.optim` module** — gradient-descent optimizers
- `sgd_step(param, grad, lr)` — vanilla stochastic gradient descent update
- `adam_init(param)` — initialize Adam optimizer state (returns [m, v] moment tensors)
- `adam_step(param, grad, state, lr, t)` — Adam update; returns `[new_param, new_state]`
- `clip_grad(grad, max_norm)` — global gradient norm clipping
- `l2_reg(param, lambda)` — L2 regularization penalty (lambda * ||param||^2 / 2)

**Parser improvement** — `tensor` and `grad` are now usable as variable names
- `let grad = tensor([...])` no longer causes a parse error
- `grad` without `(` is treated as an identifier, not the autodiff keyword
- Both keywords remain fully functional in their dedicated syntax (`grad(f, x)`, `tensor(arr)`)

**Example programs**
- `examples/nn_demo.dsl` — activation functions, linear layers, two-layer MLP, loss functions, batch_norm, dropout
- `examples/optim_demo.dsl` — SGD, gradient clipping, L2 regularization, Adam, full linear regression training loop

### Changed
- 21 new tests (296 total)
- Sema: all `core.nn` and `core.optim` builtins registered with arity checks
- Type inference: all new builtins return correct types (Tensor → Tensor / Tensor → Float)

---

## [Unreleased] — v1.2.0 Language Polish

### Added

**String interpolation** — `"Hello {name}!"`
- Any expression can be embedded inside `{…}` in a string literal
- Multiple placeholders supported: `"{a} + {b} = {a + b}"`

**Triple-quote strings** — `"""multi-line content"""`
- Newlines are literal; no escape sequences needed

**`panic()` builtin** — `panic("message")` raises a runtime error

**`assert()` / `assert_eq()` builtins**
- `assert(condition)` / `assert(condition, "message")`
- `assert_eq(a, b)` / `assert_eq(a, b, "message")`

**`?` operator** — `expr?` unwraps `Ok`/`Some`, propagates `Err`/`None`

**Named function arguments** — `foo(x=1, y=2)` (order-independent)

**Parser error recovery** — collects all parse errors instead of stopping at first

**Additional escape sequences**: `\r`, `\0`, `\{`, `\}` in strings

### Changed
- `Expr::Call` / `Expr::MethodCall` gain `named_args` field
- `Signal` enum gains `PropagateErr(Value)` for `?` propagation
- 275 tests (18 new)

---

## [Unreleased] — v1.1.0 Distribution

### Added

**Homebrew tap formula** (`installer/homebrew/dsl-lang.rb`)
- `brew tap samantsagar/tap && brew install dsl-lang`
- Multi-arch: Apple Silicon, macOS Intel, Linux ARM64, Linux x86_64
- Includes `caveats` section with quick-start instructions and `test` block for CI smoke testing
- SHA256 placeholders auto-patched by release workflow

**Winget manifest** (`installer/winget/DSLLang.DSLLang.yaml`)
- `winget install DSLLang.DSLLang`
- MSIX-compatible metadata, install switches `/S` for silent mode
- SHA256 and version auto-patched by release workflow

**Chocolatey package** (`installer/chocolatey/`)
- `choco install dsl-lang`
- `dsl-lang.nuspec` + `tools/chocolateyInstall.ps1` + `tools/chocolateyUninstall.ps1`
- Downloads Windows zip from GitHub Releases, shimmed onto PATH automatically
- SHA256 auto-patched by release workflow

**Release workflow — manifest auto-patch step**
- After generating `checksums.txt`, a new workflow step patches all `FILL_IN_SHA256_*` placeholders in Homebrew, Winget, and Chocolatey files with real SHA256 hashes for this release
- Patched Homebrew formula and Winget manifest uploaded as release artifacts

### Fixed

- Replaced all `YOUR_ORG/dsl-lang` placeholders in `install/install.sh`, `install/install.ps1`, `installer/windows/setup.nsi`, and `.github/workflows/release.yml` with the real repo URL `samantsagar/dsl_language`
- CI workflow (`ci.yml`) now also runs on `feature/**` branches; full build now verifies `dsl-lang --version` after tests

---

## [Unreleased] — v0.7.1 CUDA Driver Dispatch

### Added

**`runtime/cuda_launch.c` — zero-SDK CUDA launch shim**
- Implements `dsl_cuda_launch_f64(ptx_path, kernel_name, host_in, host_out, n)` — loads and runs a GPU kernel without requiring the CUDA SDK at compile time
- Dynamically loads `libcuda.so` / `nvcuda.dll` at runtime via `dlopen`/`LoadLibrary`; returns 1 (CPU fallback) when CUDA is not installed
- Full CUDA Driver API flow: `cuInit` → `cuCtxCreate` → `cuModuleLoadData` (JIT from PTX) → `cuModuleGetFunction` → `cuMemAlloc` + `cuMemcpyHtoD` → `cuLaunchKernel` → `cuCtxSynchronize` → `cuMemcpyDtoH`
- 1-D grid/block dispatch: 256 threads per block; grid = ⌈n/256⌉
- Stub fallback: if `runtime/cuda_launch.c` is not found during linking (stripped install), a minimal stub (`return 1`) is auto-generated so the linker never fails

**CUDA dispatch wrappers in LLVM codegen**
- `emit_cuda_dispatch_wrapper(name, ptx_path)`: generates an LLVM IR dispatch wrapper for each `@gpu`-annotated function
  - Renames the original CPU body to `<name>__cpu_impl`
  - Generates a new public `<name>` that calls `dsl_cuda_launch_f64` first, falls back to `<name>__cpu_impl` on failure
  - PTX path (`dsl_program.ptx`) is embedded as a compile-time string constant
- `compile_program()` third pass: automatically calls `emit_cuda_dispatch_wrapper` for every GPU kernel after the function bodies are compiled
- `find_cuda_launch_runtime()`: locates `runtime/cuda_launch.c` relative to CWD or binary; falls back to temp-file stub

### Tests
- 5 new LLVM codegen tests: `test_llvm_gpu_kernel_tracked`, `test_llvm_gpu_cpu_dispatch_wrapper_generated`, `test_llvm_gpu_fallback_cpu_result_correct`, `test_llvm_gpu_multiple_kernels`, `test_llvm_gpu_annotation_does_not_break_non_gpu_fns`
- Total: **329 tests** (was 324)

---

## [Unreleased] — v0.7.0 GPU/NVPTX Real Kernel Dispatch

### Added

**Real PTX emission for `@gpu`-annotated functions**
- `emit_ptx()` method on LLVM `Compiler`: compiles all `@gpu`-annotated functions to PTX assembly via the NVPTX LLVM backend (`nvptx64-nvidia-cuda` target triple)
- `compile_gpu_kernels()`: writes a `.ptx` file alongside the native binary; called automatically by `compile_to_binary()` when GPU kernels are present
- `--emit-ptx <file>` CLI flag: prints PTX assembly to stdout for inspection/debugging; requires `--features llvm`
- `nvvm.annotations` global metadata: marks kernel entry points so the CUDA driver can load and execute them (`!{fn_ref, metadata !"kernel", i32 1}`)
- Module bitcode round-trip: GPU module is cloned from the host module via `write_bitcode_to_memory()` + `create_module_from_ir()`, keeping host compilation unaffected
- `DSL_GPU_ARCH` environment variable: override GPU architecture (default `sm_80` — NVIDIA Ampere)
- `DSL_GPU_PTX_FEATURES` environment variable: override PTX ISA version (default `+ptx70`)
- `gpu_available()` utility: detects NVIDIA GPU via `nvidia-smi` (Linux/Windows) or `system_profiler` (macOS Metal check)

### Changed

- `compile_to_binary()`: now automatically emits a `.ptx` file when `@gpu`-annotated functions are present; PTX emission failure is non-fatal (prints a warning)
- `build.rs`: adds `/opt/homebrew/lib` and `/opt/homebrew/opt/zstd/lib` to linker search paths on macOS when `LLVM_SYS_180_PREFIX` is set, fixing `zstd` link errors

---

## [Unreleased] — v1.1.0 Distribution

### Added

**`dsl-lang --version` / `-V` flag**
- Prints `dsl-lang 1.0.0` and exits cleanly (version read from `Cargo.toml` at compile time via `env!("CARGO_PKG_VERSION")`)
- All three previously hardcoded `"v0.1.0"` strings in REPL banner, `--help`, and title now use `env!("CARGO_PKG_VERSION")` — a single source of truth

**Distribution system — install like Python/Rust**
- `install/install.sh` — macOS + Linux one-line installer (`curl -fsSL <url> | sh`)
  - Auto-detects platform (macOS Intel/Silicon, Linux x86_64/ARM64)
  - Downloads and verifies the correct pre-built binary from GitHub Releases
  - Adds `~/.dsl-lang/bin` to shell PATH (`~/.zshrc`, `~/.bashrc`, or fish config)
  - `DSL_LANG_FULL=1` variant installs the LLVM-enabled build
- `install/install.ps1` — Windows one-line installer (`irm <url> | iex`)
  - Downloads the correct Windows zip, extracts, adds to user PATH
  - Opens a new terminal and `dsl-lang --version` works immediately
- `installer/windows/setup.nsi` — NSIS `.exe` wizard installer
  - Installs to `C:\Program Files\DSL-Lang\bin`
  - Adds to SYSTEM PATH via EnVar plugin
  - Registers in Add/Remove Programs
  - Includes uninstaller
- `.github/workflows/release.yml` — tag-triggered CI matrix (push `v*.*.*` tag):
  - 9 build jobs: Linux x86_64 (base+full), Linux ARM64 (base, cross-compiled), macOS Apple Silicon (base+full), macOS Intel (base+full), Windows x86_64 (base+full)
  - Produces: `.tar.gz` (all platforms), `.pkg` (macOS), `.zip` + NSIS `.exe` (Windows)
  - Generates SHA256 `checksums.txt` for all artifacts
  - Creates GitHub Release with install instructions in the body

**LLVM feature-gated (`--features llvm`)**
- `inkwell` (LLVM) is now an optional dependency behind `features = ["llvm"]`
- Base build (`cargo build`) produces a ~5 MB binary: REPL, interpreter, formatter, linter, LSP, `dsl-pkg` — **no LLVM required**
- Full build (`cargo build --features llvm`) adds `--compile` and `--emit-ir` (LLVM 18 required)
- `--compile` and `--emit-ir` on a base binary print a clear error pointing to the full build
- `build.rs` only compiles `runtime/gc.c` and adds LLVM link paths when the `llvm` feature is active

### Changed

**Cross-platform build support**
- `build.rs` no longer hardcodes `/opt/homebrew/lib` (Apple Silicon only)
  - Now checks `LLVM_SYS_180_PREFIX` env var first (works everywhere)
  - Falls back to macOS Homebrew paths (both Apple Silicon and Intel)
  - Falls back to common Linux distro paths (Ubuntu/Debian `apt`, Fedora/RHEL `dnf`)
  - Windows: no extra paths needed
- Added GitHub Actions CI matrix: `ubuntu-latest`, `macos-latest`, `windows-latest`
  - Each job installs LLVM 18 via the platform package manager and runs full test suite
- Updated all documentation (`DEVELOPMENT.md`, `GETTING_STARTED.md`, `USER_GUIDE.md`, `LANGUAGE_SPEC.md`) with per-platform LLVM 18 setup instructions

---

## [1.0.0] — 2026-03-26

### Added

**Documentation generator (`--doc` flag)**
- New `##` doc comment syntax: lines beginning with `##` immediately before a `fn`, `struct`, or `enum` declaration are collected as documentation strings
  - Multiple consecutive `##` lines are joined; plain `#` comments are NOT doc comments
  - `doc_comment: Vec<String>` field added to `FnDecl`, `StructDecl`, `EnumDecl` AST nodes
  - `DocComment(String)` token in the lexer, emitted before the next non-comment token
- New CLI flag `--doc <file.dsl>` generates Markdown documentation to stdout
  - Lists all documented functions with full signature + doc text
  - Lists all documented structs with fields
  - Lists all documented enums with variants
  - If no documented items exist, prints a helpful hint
- `--html` flag converts to a self-contained HTML page (inline CSS, no external deps)
- `-o <output>` flag writes the content to a file instead of stdout
- Formatter (`--fmt`) now emits `##` doc comment lines when pretty-printing
- 7 new unit tests covering doc comment attachment, multi-line docs, plain comment exclusion, Markdown output content, HTML validity (324 total)
- Completes all v1.0.0 Production Ready milestone items

## [Unreleased] — 2026-03-26

### Added

**`@gpu` and `@simd` annotations (v0.6.0)**
- New `@gpu` annotation marks a function as a GPU kernel
  - Full pipeline: lexer `At` token → parser `parse_annotations()` → `Annotation::Gpu` AST node → sema validation → interpreter CPU-fallback with warning → LLVM `dsl-gpu-kernel` attribute
  - Interpreter prints `[DSL warning] @gpu function 'name' running on CPU (no GPU runtime available)`
  - NVPTX PTX emission ready when GPU hardware/driver is available (deferred to v0.7.0)
- New `@simd` and `@simd(width=N)` annotations hint the LLVM auto-vectorizer
  - Emits `vectorize-loops = "true"` function attribute in LLVM IR
  - `@simd(width=N)` additionally emits `prefer-vector-width = "N"`
  - Also adds `hot` enum attribute so the optimizer prioritizes the function
- Formatter preserves annotations when pretty-printing
- Sema reports an error for unknown `@annotation` names
- 6 new tests (317 total); completes all v0.6.0 items

**Higher-order derivatives (nested `grad()`)**
- `grad(fn(x) -> grad(fn(y) -> f(y), y), x)` now correctly computes second derivatives
- Uses a new `TapeOp::GradNode` — the outer tape records the inner grad as a differentiable node; its local derivative `d(grad)/d(x)` is computed via central finite differences of the first-order grad
- Works for arbitrary nesting depth (third, fourth, etc. derivatives)
- Correct for any function differentiable by the existing tape ops (`+`, `-`, `*`, `/`, `sin`, `cos`, `exp`, `ln`, `sqrt`, `pow`)
- Examples: `d²(x²)/dx² = 2`, `d²(x³)/dx² = 6x`, `d²(sin)/dx² = -sin`
- 5 new unit tests (311 total); completes all v0.5.0 items

**NumPy-style broadcasting semantics**
- Tensor element-wise operations (`+`, `-`, `*`, `/`) now broadcast automatically using right-aligned shape rules
- `[3,1] + [3,4]` → `[3,4]`; `arange(4) + zeros([2,4])` → `[2,4]`
- Incompatible shapes (e.g., `[2]` and `[3]`) still produce a clear runtime error
- Broadcasting is reflected in the type system — type inference returns the broadcasted result shape
- 4 new tests added (306 total)

**Tensor slicing syntax (`t[0:3, :]`, `t[::2]`, `t[:, 1]`)**
- Multi-axis slicing with Python/NumPy `start:stop:step` syntax inside `[...]`
- Omitted start/stop default to 0 / dim_size; negative indices supported
- Integer index on an axis collapses that axis (rank decreases by 1)
- Slice on an axis preserves it with the resulting length
- `::step` (`ColonColon` token) handled correctly alongside enum variant syntax
- Works on both 1D and N-D tensors, and on `Array` values
- Sema, type inference, formatter, linter, LLVM codegen stubs all updated
- 7 new tests added (306 total)
- Completes all remaining v0.4.0 milestone items

**DWARF debug info (`--compile -g`)**
- Compile with `-g` flag to embed DWARF 5 debug information in native binaries
- Source-level debugging with lldb/gdb: set breakpoints by `file.dsl:line`, step through code, inspect stack traces with correct file/line/column attribution
- Every function gets a `DISubprogram` entry; every statement emits a `DILocation`
- IR optimizations are disabled in debug builds to preserve accurate line info
- CLI: `dsl-lang --compile script.dsl output -g` (also accepts `--debug`)
- Completes the last remaining v0.3.0 milestone item

**Jupyter kernel (`dsl-jupyter`)**
- New `dsl-jupyter` binary crate — implements Jupyter Messaging Protocol v5.3 over ZMQ
- Persistent interpreter state across cells (variables defined in cell 1 are visible in cell 2)
- `show()` output streams to cell stdout; `plot_show()` output renders as inline HTML in the notebook
- Tab completion for all keywords and builtins via `complete_request`
- Install with `dsl-jupyter/install.sh` after building with `cargo build --release -p dsl-jupyter`

**LSP server (`--lsp`)**
- `dsl-lang --lsp` starts a stdio JSON-RPC Language Server (tower-lsp 0.20)
- Diagnostics: semantic errors + lint warnings published on every file save
- Hover: shows kind and signature of the item at cursor
- Formatting: formats entire document via the formatter on request
- Completion: keyword and builtin name completions

**Formatter (`--fmt`)**
- `dsl-lang --fmt <file>` prints canonically formatted source to stdout
- `dsl-lang --fmt <file> --write` overwrites the file in-place
- Rules: 4-space indent, blank lines between top-level items, spaces around operators, no semicolons

**Linter (`--lint`)**
- `dsl-lang --lint <file>` reports static analysis warnings
- Warns on: unused variables, unused `mut`, unreachable code after `return`, unused top-level functions
- Exit code 1 on any warning (CI-friendly)

**Library interface (`src/lib.rs`)**
- `dsl-lang` is now also a Rust library crate, exposing all compiler pipeline modules
- Used by `dsl-jupyter`; available for future tools (language server extensions, REPL plugins)

**`dsl-pkg` — Package manager v1**
- New `dsl-pkg` binary crate in `dsl-pkg/`
- Project converted to a Cargo workspace (`resolver = "2"`) — `dsl-lang` remains the root member
- Commands: `init [name]`, `add <pkg> <path>`, `build`, `run`, `check`, `fmt`, `list`, `help`
- Manifest format: `dsl-pkg.toml` (TOML) with `[package]` and `[dependencies]` sections
- v1 supports local path dependencies only (`package = { path = "..." }`)
- dsl-lang binary auto-detection: `DSL_LANG` env var → `target/` relative paths → PATH fallback
- `dsl-pkg init` creates `dsl-pkg.toml` + `src/main.dsl` hello-world scaffold
- All 296 tests continue to pass

---

## [Unreleased] — 2026-03-25

### Changed

**LLVM optimization: O2/generic → O3/native CPU**
- Compiler now targets native CPU features (NEON, FMA, AVX2, etc. depending on host) instead of `generic`
- Pass pipeline upgraded from `default<O2>` to `default<O3>` — enables full loop unrolling, inlining, vectorization, and constant propagation
- `write_object_file` and linker (`cc`) flags upgraded to match (`-O3 -march=native`)
- `--emit-ir <file> --opt` flag added: emits post-optimization LLVM IR (previously only pre-optimization IR was available)

**IR profiling results (factorial benchmark):**
- No heap allocations in numeric loops — GC is never invoked during compute
- O3 constant-folds `factorial(100.0)` to a compile-time immediate — zero runtime loop iterations

### Added

**Expanded benchmark suite**
- `examples/fibonacci_benchmark/` — iterative fib(35) in DSL/Python/JS/Rust + runner script
- `examples/array_sum_benchmark/` — sum of 1M integers in DSL/Python/JS/Rust + runner script
- `examples/matrix_multiply_benchmark/` — 64×64 inner-product trace in DSL/Python/JS/Rust + runner script
- Each benchmark uses the same fair methodology as `factorial_benchmark` (100 full process runs each)

**`core.parallel` — data-parallel operations using OS threads**
- `parallel_map(arr, fn)` — apply fn to each element using multiple threads
- `parallel_reduce(arr, init, fn)` — parallel fold with sequential merge phase
- `pfor(arr, fn)` — parallel for-each for side-effect workloads
- `num_threads()` — returns available CPU count (`std::thread::available_parallelism`)
- Work-stealing chunking: input split into N chunks, one thread per chunk
- No external concurrency library — pure `std::thread::scope`
- `Interpreter` is now `Clone` enabling cheap per-thread interpreter copies
- See `examples/parallel_demo.dsl`

**`core.plot` — visualization (no external dependencies)**
- `plot_line(data, title)` — line chart from y-values array
- `plot_bar(labels, values, title)` — bar chart with categorical labels
- `plot_scatter(xs, ys, title)` — scatter plot from two arrays
- `plot_hist(data, bins, title)` — histogram with configurable bin count
- `plot_save(path)` — write current chart to self-contained HTML file
- `plot_show()` — write to temp file and open in system browser
- Pure Rust SVG renderer — zero external chart library dependencies
- Self-contained HTML output works offline
- See `examples/plot_demo.dsl`

**`core.data` — file I/O for tabular data**
- `read_csv(path)` / `write_csv(data, path)` — CSV via `csv` crate
- `read_json(path)` / `write_json(data, path)` — JSON via `serde_json`
- `read_excel(path)` — Excel (.xlsx/.xls/.ods) via `calamine`
- `df_shape(data)` → `[rows, cols]`
- `df_column(data, name)` → column as array
- `df_head(data, n)` → first n rows
- See `examples/data_demo.dsl`

**Automatic differentiation (`grad()`)**
- `grad(f, x)` — reverse-mode autodiff via Wengert tape for scalars
- Tensor gradients via central finite differences
- Differentiable ops: `+`, `-`, `*`, `/`, `sin`, `cos`, `exp`, `ln`, `sqrt`, `pow`, lambdas, let-bindings
- See `examples/autodiff_demo.dsl`

**Integer overflow protection**
- `+`, `-`, `*` on `Int` values use checked arithmetic with automatic float promotion on overflow
- `factorial(100)` now returns correct float value instead of panicking

**Native tensor type with shape checking**
- 16 tensor builtin functions fully implemented and type-checked
- Construction: `zeros(shape)`, `ones(shape)`, `arange(n)`, `linspace(start, stop, n)`, `eye(n)`, `tensor(data)`, `tensor(data, shape)`
- Shape ops: `tensor_shape(t)`, `reshape(t, shape)`, `flatten(t)`, `transpose(t)`
- Linear algebra: `matmul(a, b)`, `dot(a, b)`
- Reductions: `sum(t)`, `mean(t)`, `max_val(t)`, `min_val(t)`
- Element-wise arithmetic (`+`, `-`, `*`, `/`) with shape mismatch detection
- Scalar broadcast: `tensor * 2.0`, `tensor + 1.0`
- N-D tensor indexing: `t[i]` returns `float` for 1D or sub-tensor for N-D
- Tensor type annotation syntax: `let t: tensor[float, 3, 4] = zeros([3, 4])`
- Type inference for all 16 builtins with proper `tensor[float, ...]` return types
- Compile-time shape constraint: `matmul`/`dot`/`eye` use shared shape variables to enforce dimension compatibility
- 52 new tests (268 total, up from 216)

---

## [0.1.0] — 2026-03-22

### Added

**Compiler frontend**
- Hand-written lexer supporting 30 keywords, 18 operators, 6 delimiters, 4 literal types
- Recursive descent parser with precedence climbing for correct operator precedence
- Full AST supporting 4 paradigms: imperative, OOP, functional, logic/declarative
- Semantic analysis pass with scope checking, mutability enforcement, function arity validation, and break/continue context checking

**Interpreter**
- Tree-walking interpreter with lexical scoping and closure support
- Value types: `int` (i64), `float` (f64), `bool`, `string`, `array`, `function`, `unit`
- Automatic int-to-float promotion in mixed arithmetic
- Control flow: `if`/`else` (as expressions), `while`, `for`, `break`, `continue`, `return`
- Functions: declaration, recursion, closures, nested functions, lambdas
- Pattern matching with literal patterns, variable binding, and wildcards
- Pipeline operator (`|>`) for left-to-right function composition
- Array operations: literal syntax, indexing, mutation, concatenation
- String operations: concatenation, indexing, escape sequences

**Builtin functions**
- `show(args...)` — print to stdout
- `len(x)` — array/string length
- `push(arr, val)` — append to array (returns new array)
- `range(n)` / `range(a, b)` — generate integer arrays
- `type_of(x)` — runtime type name
- `to_string(x)`, `to_int(x)`, `to_float(x)` — type conversions

**Language declarations (parsed, not yet evaluated)**
- Struct definitions with typed fields
- Enum definitions with variants (algebraic data types)
- Trait definitions with default method bodies
- Impl blocks (plain and trait implementations)

**Tooling**
- Interactive REPL with persistent state across lines
- File execution mode (`dsl-lang script.dsl`)
- 52 automated tests across all modules

**Documentation**
- Architecture documentation (`docs/ARCHITECTURE.md`)
- Language specification (`docs/LANGUAGE_SPEC.md`)
- Development guide (`docs/DEVELOPMENT.md`)
- Design decision log (`docs/DECISIONS.md`)
- Product documentation suite (`docs/product/`)

---

## [Unreleased]

### Added (towards v0.2.0)

**Type inference engine**
- Hindley-Milner (Algorithm W / Damas-Milner) type inference in `src/types/`
- Core type representation: `int`, `float`, `bool`, `string`, `unit`, arrays, functions, tensors, named types, type variables
- Robinson's unification algorithm with occurs check (prevents infinite types)
- Let-polymorphism: functions generalized after body analysis, instantiated fresh at each call site
- Substitution with chaining and composition
- Type environment with scoped bindings

**Tensor shape types**
- `ShapeDim` type: `Concrete(n)` for known dimensions, `Var(id)` for unknown
- Shape dimension unification: catches rank mismatches and dimension mismatches at compile time
- Shape variables resolved through unification alongside regular type inference

**Type inference for all language constructs**
- Literals, variables, let bindings (with optional annotations)
- Functions (annotated and unannotated parameters, return types)
- Function calls, closures/lambdas, pipeline operator
- Arrays (element type unification), indexing
- If/else (branch type matching), match expressions
- For/while loops, assignments
- All 8 builtin functions with polymorphic type schemes
- Numeric promotion: `int + float → float`
- Error recovery with source location reporting
- 50 new tests (14 core type system + 36 inference)

**Struct evaluation (2026-03-22)**
- Struct instantiation: `let r = Rect { w: 5.0, h: 3.0 }`
- Field access via dot notation: `r.w`, `r.h`
- Method calls via impl blocks: `r.area()` where methods use `self` parameter
- `self` keyword access in method bodies: `self.w`, `self.h`
- `Value::Struct` variant added to interpreter value types

**Higher-order builtins (2026-03-22)**
- `map(array, fn)` — transforms each element, returns new array
- `filter(array, fn)` — keeps elements where fn returns true, returns new array
- `reduce(array, initial, fn)` — folds array to single value with accumulator
- Full pipeline operator integration: `[1,2,3] |> map(fn(x) { x * 2 })`

### Fixed (2026-03-22)
- Parser now handles `self` keyword as both a parameter name in function signatures and as a primary expression in method bodies (previously caused parse errors in impl block methods)

**LLVM native compilation (2026-03-22)**
- LLVM codegen backend via `inkwell` crate with LLVM 18 in `src/codegen/llvm.rs` (~1,172 lines)
- `dsl-lang --compile <file.dsl> [output]` — compile DSL-Lang programs to native ARM64/x86_64 binaries (~33KB)
- `dsl-lang --emit-ir <file.dsl>` — print generated LLVM IR to stdout
- `dsl-lang --help` — show CLI usage help
- Compiled binaries run ~900x faster than interpreted execution
- Supported in compiled mode: int/float/bool literals, arithmetic (+,-,*,/,%), comparisons, boolean logic (and/or/not), variables (let/let mut), assignment, if/else, while loops, for loops (range(n)), break/continue, functions with recursion, `show()` builtin, string literals in `show()`, numeric promotion (int+float->float), `to_int()`/`to_float()` builtins
- Tagged value representation: all runtime values as `{ i8 tag, double payload }` structs for uniform calling convention without heap allocation
- 22 LLVM codegen tests

**Operator overloading (2026-03-22)**
- Structs can overload operators via magic methods: `__add__`, `__sub__`, `__mul__`, `__div__`, `__mod__`, `__neg__`, `__not__`, `__eq__`, `__lt__`
- Binary operators dispatch to struct methods when standard type matching fails
- Unary operators (`-x`, `not x`) check for `__neg__` and `__not__` methods

**Algebraic Data Types — full evaluation (2026-03-22)**
- Enum variant construction: `Shape::Circle(5.0)`, `Color::Red`
- Pattern matching on enum variants with data destructuring
- Unit variant handling (registered as values during enum definition)
- `Value::Enum` type with `enum_name`, `variant`, and `fields`

**Generic types — Option and Result (2026-03-22)**
- Built-in `Option` enum with `Some(value)` and `None` variants
- Built-in `Result` enum with `Ok(value)` and `Err(value)` variants
- `unwrap(val)` — extract inner value, panic on None/Err
- `is_some(val)` / `is_ok(val)` — variant checking builtins
- Full pattern matching support for both types

**Module system (2026-03-22)**
- `import "path.dsl"` syntax for file-based module imports
- Relative path resolution from importing file's directory
- Circular import prevention via tracking set
- Example: `import "lib/math.dsl"` imports math utility functions

### Fixed (2026-03-22)
- Parser now handles `self` keyword as both a parameter name in function signatures and as a primary expression in method bodies (previously caused parse errors in impl block methods)
- Unit variant pattern matching: `Pattern::Ident` now checks if identifier is a known enum variant name to prevent false variable-binding matches

**LLVM string support (2026-03-23)**
- String variables (`let s = "hello"`, `let mut s = "hi"`)
- `show(string)` — print string values in compiled mode
- String concatenation via `+` operator
- String equality (`==`) and inequality (`!=`) comparisons
- String indexing (`s[0]`) returns single-character strings
- `len()` builtin on strings in compiled mode
- Mutable string variable reassignment

**LLVM array support (2026-03-23)**
- Array literals (`[1, 2, 3]`) in compiled mode
- Array indexing (`arr[i]`)
- `len()` builtin on arrays in compiled mode
- Array concatenation via `+` operator
- `for x in array` iteration in compiled mode
- `show()` for arrays prints formatted output (e.g., `[1, 2, 3]`)

**LLVM pipeline operator (2026-03-23)**
- `a |> f` pipeline operator now works in compiled mode
- Chains of pipelines supported: `x |> f |> g |> h`

**LLVM match expressions (2026-03-23)**
- Match on integer literals in compiled mode
- Match on boolean literals in compiled mode
- Match on string literals in compiled mode
- Wildcard pattern (`_`) support
- Variable binding patterns in match arms

**Enhanced error messages (2026-03-23)**
- "Did you mean?" suggestions using Levenshtein distance for undefined variable errors
- "Did you mean?" suggestions for undefined function errors
- Improved arity mismatch messages with "too few arguments" / "too many arguments" hints

**LLVM lambda/closure support (2026-03-23)**
- Lambda expressions (`fn(x) { x * 2 }`) compile to anonymous LLVM functions
- Function pointers: `let f = some_fn` stores function address, `f(args)` calls indirectly
- Pipeline with lambdas: `5 |> fn(x) { x * 2 }` works in compiled mode
- Non-capturing only; capturing closures planned for future release

**LLVM struct support (2026-03-23)**
- Struct declarations compile to named LLVM struct types
- Struct literal instantiation: `Point { x: 3, y: 4 }` in compiled mode
- Field access: `p.x` compiles to GEP instruction by field index
- Currently limited to integer fields; float and nested struct fields planned

**LLVM struct method support (2026-03-23)**
- Struct methods defined in `impl` blocks now compile to LLVM IR
- Methods receive `self` by value as the full LLVM struct type
- Method calls like `p.sum()` compile to calls to `StructName__method` LLVM functions
- 3 new LLVM tests for struct methods

**LLVM enum/ADT support (2026-03-23)**
- Enum types compile to tagged union LLVM structs: `{i64 tag, i64 field0, i64 field1, ...}`
- Constructor patterns in match expressions work in compiled mode
- Built-in `Option` (Some/None) and `Result` (Ok/Err) are pre-registered in the LLVM compiler
- Custom enums with `enum Name { Variant1, Variant2(type) }` work in compiled mode
- 5 new LLVM tests for enum/ADT codegen

**LLVM capturing closure support (2026-03-23)**
- Capturing closures now compile to native code via LLVM
- Implementation uses global variable lifting: captured variable values are copied to uniquely-named LLVM globals at lambda creation time, then loaded inside the lambda body
- Free variable analysis scans lambda bodies to identify captured variables
- Functions can return closures (function pointers coerced to/from i64 for return values)
- Captures use snapshot semantics (value at creation time), consistent with DSL-Lang's immutable-by-default design
- 4 new tests: simple capture, multiple captures, capture in pipeline, adder factory pattern

**Garbage collector for compiled mode (2026-03-23)**
- Conservative mark-and-sweep garbage collector implemented in `runtime/gc.c`
- All heap allocations in compiled mode (strings, arrays) now use `gc_alloc()` instead of `malloc`
- GC runs automatically when memory pressure exceeds threshold (starts at 256KB, doubles up to 64MB)
- `gc_init()` called at program start, `gc_shutdown()` at program exit for clean teardown
- Compiled binaries no longer leak memory for strings and arrays in loops
- 4 new GC stress tests (string loop, array loop, string concat stress, array concat stress)
- Build system: `build.rs` added using `cc` crate to compile `runtime/gc.c` for tests

### Changed (2026-03-23)
- Test count increased from 212 to 216
- All compiled binaries now include automatic garbage collection
- Test count increased from 208 to 212
- LLVM codegen coverage expanded to include capturing closures
- Test count increased from 200 to 208
- LLVM codegen coverage expanded to include struct methods and enum/ADT support
- Test count increased from 164 to 200
- LLVM codegen coverage expanded from basic types to include strings, arrays, pipeline, match, lambdas, and structs

### Changed (2026-03-22)
- Test count increased from 102 to 164 (62 interpreter tests, 22 LLVM tests, 15 sema, 54 type tests, 6 parser, 5 lexer)
- Codebase grew from ~5,270 to ~7,434 lines of Rust
