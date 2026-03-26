# Development Guide

## Prerequisites

- **Rust** toolchain (stable, installed via `rustup`)
- **LLVM 18** (required for `--compile` / `--emit-ir` modes; interpreter and REPL work without it)

### LLVM Setup

> The interpreter, REPL, formatter, linter, LSP, and Jupyter kernel all work without LLVM.
> LLVM is only needed when you use `--compile` or `--emit-ir`.

#### macOS (Homebrew)

```bash
brew install llvm@18

# Apple Silicon
export LLVM_SYS_180_PREFIX=/opt/homebrew/opt/llvm@18
export LIBRARY_PATH=/opt/homebrew/lib

# Intel Mac
export LLVM_SYS_180_PREFIX=/usr/local/opt/llvm@18
export LIBRARY_PATH=/usr/local/lib
```

#### Ubuntu / Debian

```bash
wget https://apt.llvm.org/llvm.sh
chmod +x llvm.sh
sudo ./llvm.sh 18

export LLVM_SYS_180_PREFIX=/usr/lib/llvm-18
```

#### Fedora / RHEL / Rocky

```bash
sudo dnf install llvm18 llvm18-devel

export LLVM_SYS_180_PREFIX=/usr/lib64/llvm18
```

#### Windows (Winget / manual)

```powershell
winget install LLVM.LLVM   # installs latest LLVM; ensure version 18

$env:LLVM_SYS_180_PREFIX = "C:\Program Files\LLVM"
```
Or download the LLVM 18 Windows installer from https://releases.llvm.org/ and set `LLVM_SYS_180_PREFIX` to the install directory.

> **Tip:** Add the `export` / `$env:` line to your shell profile (`.zshrc`, `.bashrc`, PowerShell `$PROFILE`) so it persists across sessions.

## Build Variants

DSL-Lang has two build variants controlled by a Cargo feature flag:

| Variant | Command | Binary size | Includes |
|---|---|---|---|
| **Base** | `cargo build --release` | ~5 MB | REPL, interpreter, formatter, linter, LSP, dsl-pkg — no LLVM |
| **Full** | `cargo build --release --features llvm` | ~80 MB | Everything above + `--compile` + `--emit-ir` (LLVM 18 required) |

The base build has **zero LLVM dependency** — it builds cleanly on any machine with Rust installed. LLVM is only needed for the full build.

```bash
# Run REPL or interpret a script (base build is sufficient):
cargo run -- script.dsl

# Compile to native binary (requires full build):
cargo run --features llvm -- --compile script.dsl output
```

## Workspace Structure

The project is a Cargo workspace (`resolver = "2"`) with two members:

| Crate | Path | Purpose |
|---|---|---|
| `dsl-lang` | `.` (root) | Compiler, interpreter, REPL |
| `dsl-pkg` | `dsl-pkg/` | Package manager CLI |

```bash
# Build everything
cargo build

# Build only the compiler
cargo build -p dsl-lang

# Build only the package manager
cargo build -p dsl-pkg
```

## Building

```bash
cargo build
```

## Running

```bash
# Start the REPL
cargo run

# Interpret a script
cargo run -- examples/demo.dsl

# Compile to native binary
cargo run -- --compile examples/demo.dsl output_binary

# Compile with DWARF debug info (-g)
cargo run -- --compile examples/demo.dsl output_binary -g

# Debug the compiled binary with lldb
lldb ./output_binary
(lldb) b demo.dsl:5    # set breakpoint at line 5
(lldb) run

# Print LLVM IR
cargo run -- --emit-ir examples/demo.dsl

# Show help
cargo run -- --help
```

## Using dsl-pkg

```bash
# Build the package manager binary
cargo build -p dsl-pkg

# Initialise a new DSL-Lang project
./target/debug/dsl-pkg init my-analysis

# Run the project
cd my-analysis && DSL_LANG=../target/debug/dsl-lang dsl-pkg run

# Compile the project
dsl-pkg build

# Add a local dependency
dsl-pkg add dsl-math ../dsl-math

# List dependencies
dsl-pkg list
```

## Testing

```bash
# Run all tests
cargo test

# Run tests for a specific module
cargo test lexer
cargo test parser
cargo test codegen
cargo test sema
cargo test types
```

### Current test counts (324 total)

| Module | Tests | Coverage |
|---|---|---|
| `lexer` | 5 | Arithmetic, keywords, strings, floats, comments |
| `parser` | 6 | Precedence, let, functions, structs, if/else, pipeline, self token handling |
| `doc` | 7 | Doc comment attached to fn, multiple lines, no doc = empty, doc on struct, Markdown contains fn name, HTML is valid, plain comment not doc |
| `codegen` (interpreter) | 117 | Arithmetic, variables, booleans, strings, if, negation, function calls, recursion, fibonacci, while, for, arrays, indexing, len, closures, pipeline, mixed types, break, continue, nested functions, match, type_of, division by zero, undefined variable, string indexing, array concat, struct instantiation, field access, method calls, self keyword, map, filter, reduce, pipeline with higher-order builtins, operator overloading (add/sub/mul/neg/eq), enum variants (unit/data/display), enum pattern matching (unit/nested), Option (some/none/unwrap/is_some/match), Result (ok/is_ok/match); **tensor**: zeros (1D/2D), ones, arange (values/zero), linspace (normal/single), eye (2×2/3×3), tensor_shape, reshape, flatten, transpose (shape/values), tensor_add, tensor_sub, tensor_mul_elementwise, tensor_scalar_mul/add, matmul (identity/shape/values), sum, mean, max_val, min_val, dot (basic/values), index_1d_returns_float, index_2d_returns_subtensor, index_2d_row, shape_mismatch_error, matmul_dimension_error, dot_length_mismatch_error; **broadcasting**: broadcast_scalar_times_tensor, broadcast_1d_column, broadcast_rank_mismatch, broadcast_incompatible_error; **slicing**: slice_1d_range, slice_1d_full, slice_with_step, slice_2d_row, slice_2d_col, slice_scalar_index |
| `codegen::llvm` | 74 | Int/float/bool literals, arithmetic, comparisons, boolean logic, variables, assignment, if/else, while loops, for loops (range(n)), break/continue, functions, recursion, show() builtin, numeric promotion, to_int/to_float builtins, nested if, multiple functions, string variables, show(string), string concatenation, string equality/inequality, string indexing, len(string), mutable strings, array literals, array indexing, len(array), array concatenation, for-in-array iteration, show(array), pipeline operator, match on int/bool/string literals, match wildcard, match variable binding, lambda expressions, function pointers (store/call), pipeline with lambdas, capturing closures (simple capture, multiple captures, capture in pipeline, adder factory — 4 tests), struct declaration, struct instantiation, struct field access, struct methods via impl blocks (3 tests), enum/ADT codegen (construction, match, Option, Result, custom enums — 5 tests), GC stress tests (string loop, array loop, string concat stress, array concat stress — 4 tests) |
| `sema` | 15 | Valid program, undefined variable, immutable assignment, mutable OK, break outside loop, break inside loop, continue outside, function arity, recursion, for loop variable, scope isolation, closures, nested scopes, show variadic, multiple errors, "did you mean?" suggestions |
| `types` (core) | 14 | Unification (primitives, vars, chains, arrays, functions, arity mismatch), occurs check, tensor shapes (unification, rank mismatch, shape mismatch, var inference), generalize/instantiate, substitution composition, type display |
| `types::infer` | 56 | Literal types, variable binding, arithmetic (int, float, mixed), string concat, comparisons, arrays, indexing, functions (annotated, inferred, calls), closures, pipeline, if/else (types, mismatch), match, for loops, let-polymorphism, type errors (bool+int, if condition), recursion, tensor types, all builtins (len, type_of, range, push, to_string, to_int, to_float, map, filter, reduce); **tensor type inference**: zeros/ones/arange/eye return tensor type, tensor_shape returns [int], matmul rank error is shape-related, sum/mean/dot return float, tensor element-wise add/scalar-mul return tensor, linspace/reshape/flatten/transpose return tensor, zeros element type is float |

## Project Structure

```
.
├── CLAUDE.md               Project context and instructions for Claude Code
├── Cargo.toml              Rust workspace + dsl-lang package manifest
├── dsl-pkg/
│   ├── Cargo.toml          dsl-pkg binary crate manifest
│   └── src/
│       └── main.rs         Package manager CLI (~300 lines)
├── build.rs                Cargo build script — compiles runtime/gc.c via cc crate
├── docs/
│   ├── ARCHITECTURE.md     Compiler pipeline and module design
│   ├── DEVELOPMENT.md      This file
│   ├── LANGUAGE_SPEC.md    Language syntax and semantics
│   └── DECISIONS.md        Design decision log
├── runtime/
│   └── gc.c                Conservative mark-and-sweep garbage collector (C runtime)
├── examples/
│   ├── demo.dsl            Feature showcase script
│   ├── structs.dsl         Struct instantiation, field access, methods
│   ├── higher_order.dsl    map, filter, reduce, pipeline chaining
│   ├── compiled_demo.dsl   LLVM compilation demo (factorial, fibonacci)
│   ├── import_demo.dsl     Module import system demo
│   ├── stdlib_demo.dsl     core.tensor, core.linalg, core.stats demo
│   ├── autodiff_demo.dsl   grad() automatic differentiation demo
│   ├── data_demo.dsl       core.data CSV/JSON/Excel I/O demo
│   ├── plot_demo.dsl       core.plot visualization demo
│   ├── parallel_demo.dsl   core.parallel data-parallel map/reduce demo
│   ├── factorial_benchmark/     factorial(100) benchmark vs Python/JS/Rust
│   ├── fibonacci_benchmark/     fib(35) benchmark vs Python/JS/Rust
│   ├── array_sum_benchmark/     sum(1M) benchmark vs Python/JS/Rust
│   ├── matrix_multiply_benchmark/ 64x64 matmul benchmark vs Python/JS/Rust
│   └── lib/
│       └── math.dsl        Math utilities module (imported by import_demo.dsl)
└── src/
    ├── main.rs             Entry point (REPL + file runner)
    ├── ast/
    │   └── mod.rs          AST node definitions
    ├── codegen/
    │   ├── mod.rs          Tree-walking interpreter
    │   └── llvm.rs         LLVM native compiler (~900 lines, via inkwell)
    ├── lexer/
    │   ├── mod.rs          Tokenizer
    │   └── token.rs        Token types and keywords
    ├── parser/
    │   └── mod.rs          Recursive descent parser
    ├── sema/
    │   └── mod.rs          Semantic analysis pass
    └── types/
        ├── mod.rs          Type system (Ty, unification, substitution)
        └── infer.rs        Type inference engine (Algorithm W)
```

## Adding a New Language Feature

1. **Add tokens** (if needed) in `src/lexer/token.rs` — add to `TokenKind` and `from_keyword()`
2. **Add AST nodes** in `src/ast/mod.rs`
3. **Add parser rules** in `src/parser/mod.rs`
4. **Add sema checks** in `src/sema/mod.rs`
5. **Add type inference** in `src/types/infer.rs` (if the feature has type implications)
6. **Add interpreter support** in `src/codegen/mod.rs`
6. **Add tests** in each module
7. **Update documentation** in `docs/` and `CLAUDE.md`

## LLVM Codegen

LLVM native compilation is implemented and enabled. It requires LLVM 18 and the `inkwell` crate.

### Setup

```bash
# Install LLVM 18
brew install llvm@18

# Set environment variables (add to shell profile)
export LLVM_SYS_180_PREFIX=/opt/homebrew/opt/llvm@18
export LIBRARY_PATH=/opt/homebrew/lib
```

### Usage

```bash
# Compile a DSL-Lang program to a native binary
cargo run -- --compile examples/demo.dsl output_binary
./output_binary     # runs ~900x faster than interpreted

# Inspect the generated LLVM IR
cargo run -- --emit-ir examples/demo.dsl
```

### What's supported in compiled mode

Int/float/bool literals, arithmetic, comparisons, boolean logic, variables (let/let mut), assignment, if/else, while loops, for loops (range(n)), break/continue, functions with recursion, show() builtin, numeric promotion (int+float->float), to_int/to_float builtins, strings (variables, concatenation, equality/inequality, indexing, len, mutable), arrays (literals, indexing, concatenation, len, for-in iteration, show), pipeline operator (desugared to function call), match expressions (int/bool/string literals, wildcard, variable binding), lambdas (non-capturing, function pointers, indirect calls, pipeline integration), capturing closures (global variable lifting, snapshot semantics, free variable analysis, functions returning closures), structs (declaration, instantiation, field access with integer fields, methods via impl blocks), enums/ADTs (tagged union representation, constructor patterns in match, built-in Option/Result, custom enums).

### Not yet in compiled mode

Operator overloading, trait dispatch, module imports.

## Code Statistics

| File | Lines |
|---|---|
| `src/codegen/mod.rs` | ~1,757 |
| `src/types/infer.rs` | ~1,319 |
| `src/codegen/llvm.rs` | ~1,172 |
| `src/parser/mod.rs` | ~859 |
| `src/types/mod.rs` | ~700 |
| `src/sema/mod.rs` | ~636 |
| `src/lexer/mod.rs` | ~353 |
| `src/ast/mod.rs` | ~279 |
| `src/main.rs` | ~218 |
| `src/lexer/token.rs` | ~141 |
| **Total** | **~7,434** |
