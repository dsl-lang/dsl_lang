# Architecture

## Compiler Pipeline

Source code flows through the following stages in order:

```
Source (.dsl)
    |
    v
[1. Lexer]          src/lexer/mod.rs, src/lexer/token.rs
    |  Produces: Vec<Token>
    v
[2. Parser]         src/parser/mod.rs
    |  Produces: ast::Program (AST)
    v
[3. Sema]           src/sema/mod.rs
    |  Produces: Result<(), Vec<SemaError>>
    v
[4. Type Inference]  src/types/mod.rs, src/types/infer.rs
    |  Produces: Result<Ty, Vec<InferError>>
    v
[5a. Interpreter]   src/codegen/mod.rs
    |  Produces: Value (tree-walking, used for `dsl-lang <file>`)
    v
Output

[5b. LLVM Compiler] src/codegen/llvm.rs
    |  Produces: LLVM IR → native binary (used for `dsl-lang --compile`)
    |  Optional: DWARF debug sections when `-g` is passed (DIBuilder via inkwell)
    v
Native Binary (.out / ELF / Mach-O)  [+ .debug_info/.debug_line sections with -g]
```

Both execution backends coexist. The interpreter supports the full language. The LLVM compiler supports a core subset (see Stage 5b below) and produces native binaries ~900x faster than interpreted execution.

---

## Module Map

```
src/
 main.rs                 Entry point: REPL or file runner
 lexer/
   mod.rs                Lexer implementation (hand-written, character-by-character)
   token.rs              TokenKind enum, Span, Token struct
 ast/
   mod.rs                AST node types for all 4 paradigms
 parser/
   mod.rs                Recursive descent parser with precedence climbing
 sema/
   mod.rs                Semantic analysis (scopes, mutability, arity checks)
 types/
   mod.rs                Type system: Ty enum, unification, substitution, generalization
   infer.rs              Type inference engine (Algorithm W / Damas-Milner)
 codegen/
   mod.rs                Tree-walking interpreter
   llvm.rs               LLVM native compiler (~900 lines, via inkwell)
```

---

## Stage 1: Lexer (`src/lexer/`)

**Input:** Raw source string (`&str`)
**Output:** `Vec<Token>`

The lexer is a hand-written scanner (no generator). It uses a `Peekable<Chars>` iterator and processes one character at a time.

### Key design decisions

- **Comments** use `#` (Python-style), not `//`. Chosen for DS familiarity.
- **Semicolons are optional.** The parser calls `eat_semicolon()` after statements.
- **30 keywords** are reserved, including ML-specific ones: `tensor`, `shape`, `grad`.
- **String escapes** support `\n`, `\t`, `\\`, `\"`.
- Every token carries a `Span` (start offset, end offset, line, column) for error reporting.

### Token categories

| Category | Examples |
|---|---|
| Literals | `Integer(42)`, `Float(3.14)`, `String("hello")` |
| Keywords | `let`, `mut`, `fn`, `return`, `if`, `else`, `while`, `for`, `match`, `struct`, `enum`, `trait`, `impl`, `tensor`, `shape`, `grad` |
| Operators | `+`, `-`, `*`, `/`, `%`, `==`, `!=`, `<`, `<=`, `>`, `>=`, `->`, `\|>`, `&&` |
| Delimiters | `(`, `)`, `{`, `}`, `[`, `]` |
| Punctuation | `,`, `.`, `:`, `::`, `;` |

---

## Stage 2: Parser (`src/parser/`)

**Input:** `Vec<Token>`
**Output:** `ast::Program`

Hand-written recursive descent parser. Uses precedence climbing for expressions.

### Expression precedence (lowest to highest)

1. Assignment (`=`)
2. Pipeline (`|>`)
3. Logical OR (`or`)
4. Logical AND (`and`, `&&`)
5. Equality (`==`, `!=`)
6. Comparison (`<`, `<=`, `>`, `>=`)
7. Additive (`+`, `-`)
8. Multiplicative (`*`, `/`, `%`)
9. Unary (`-`, `!`, `not`)
10. Postfix (call `()`, index `[]`, field `.`)
11. Primary (literals, identifiers, grouping `()`)

### Key design decisions

- **`fn` inside blocks** is desugared to `let name = fn(params) { body }`. This means nested functions are closures that capture their enclosing scope.
- **`self` keyword** is handled as an identifier in parameter position (the lexer tokenizes it as `Self_`, the parser converts it back). It is also recognized in `parse_primary()` as an expression, producing `Expr::Identifier("self")`, so that method bodies can reference `self` and `self.field`.
- **Struct literals** use look-ahead: `Name { field: value }` is distinguished from a block `{ stmt }` by checking if the token after `{` is `Identifier :`.
- **`if`/`match`** are expressions (they return values).
- **Trailing commas** are allowed in argument lists, array literals, struct fields, and match arms.

### Top-level items

The parser recognizes these at the top level via `parse_item()`:

| Token | Parsed as |
|---|---|
| `fn` | `Item::Function(FnDecl)` |
| `struct` | `Item::Struct(StructDecl)` |
| `enum` | `Item::Enum(EnumDecl)` |
| `trait` | `Item::Trait(TraitDecl)` |
| `impl` | `Item::Impl(ImplBlock)` |
| `import` | `Item::Import { path, span }` |
| anything else | `Item::Statement(Stmt)` |

---

## Stage 3: Semantic Analysis (`src/sema/`)

**Input:** `&Program`
**Output:** `Result<(), Vec<SemaError>>`

Runs before evaluation. Collects all errors (does not stop at the first one).

### Checks performed

| Check | Example error |
|---|---|
| **Undefined variable** | `undefined variable 'x'` |
| **Immutable assignment** | `cannot assign to immutable variable 'x' (use 'let mut')` |
| **Break outside loop** | `'break' outside of loop` |
| **Continue outside loop** | `'continue' outside of loop` |
| **Return outside function** | `'return' outside of function` |
| **Function arity** | `'add' expects 2 arguments, got 1` |
| **Duplicate declaration** | `'x' is already defined in this scope` |
| **Scope isolation** | Variables in `if`/`while` blocks don't leak out |

### Scope model

- Uses a stack of `Scope` objects (`Vec<Scope>`).
- Each scope has a `HashMap<String, Symbol>`.
- `push_scope()` on block entry, `pop_scope()` on block exit.
- Name resolution walks the scope stack from top to bottom.
- Builtins are pre-registered in the root scope.

### Sema is skipped in REPL mode

The REPL evaluates one line at a time, and state carries across lines. Running sema on a single line would flag variables defined in previous lines as undefined. Full-program sema only runs in file mode.

---

## Stage 4: Type Inference (`src/types/`)

**Input:** `&Program`
**Output:** `Result<Ty, Vec<InferError>>`

Hindley-Milner type inference engine extended with tensor shape types. Runs after semantic analysis.

### Architecture

The type system is split into two files:

- **`mod.rs`** — Core type definitions and algorithms:
  - `Ty` enum: `Int`, `Float`, `Bool`, `Str`, `Unit`, `Var(id)`, `Array(elem)`, `Fn(params, ret)`, `Tensor(elem, dims)`, `Named(name)`
  - `ShapeDim` enum: `Concrete(n)` for known dimensions, `Var(id)` for unknown
  - `TypeScheme` — polytypes with quantified type and shape variables
  - `Subst` — substitution mapping (type vars → types, shape vars → dims)
  - `unify()` — Robinson's unification algorithm, extended for tensor shapes
  - `generalize()` / `instantiate()` — let-polymorphism support
  - `TypeEnv` — scoped type environment (stack of `HashMap<String, TypeScheme>`)

- **`infer.rs`** — Algorithm W implementation:
  - `InferCtx` — inference context with env, fresh variable generator, substitution, errors
  - Walks the AST top-down, generating type constraints and solving via unification
  - Supports: literals, variables, functions, closures, calls, arrays, indexing, pipeline, if/else, match, for/while, assignments
  - Builtins are pre-registered with polymorphic type schemes (e.g., `push: ∀a. ([a], a) -> [a]`)
  - All 16 tensor builtins registered with type signatures; algebraic ops (`matmul`, `dot`, `eye`, `transpose`) use shared shape variables to encode constraints

### Key features

| Feature | Implementation |
|---|---|
| **Let-polymorphism** | Functions generalized after body analysis; each call site gets fresh instantiation |
| **Numeric promotion** | `int + float` produces `float` (mirrors interpreter behavior) |
| **Tensor shape inference** | Shape dimensions unify independently; `ShapeDim::Var` resolved to concrete sizes |
| **Tensor builtin types** | 16 builtins registered; construction builtins return `∀s. tensor[float, s]`; algebraic ops use shared shape vars |
| **Tensor shape checking** | Element-wise arithmetic checks rank and per-dimension shape compatibility via `unify_shape`; incompatible concretes error, dimension variables remain polymorphic |
| **Broadcasting type inference** | Element-wise tensor ops right-align shapes, pad with `Concrete(1)`, and return the broadcasted result type |
| **Tensor indexing** | `t[i]` on 1D → element type; on N-D → sub-tensor with remaining dimensions |
| **Tensor slicing type inference** | `Expr::TensorIndex` counts integer-indexed axes (collapsed) and returns scalar or fresh-shape tensor accordingly |
| **Occurs check** | Prevents infinite types (e.g., `t0 = [t0]`) |
| **Type annotations** | Optional; `tensor[float, 3, 4]` syntax parsed; when present, unified with inferred type |
| **Error recovery** | Collects all errors (does not stop at first); returns fresh var on error for continued inference |

### Type inference is skipped in REPL mode

Same reasoning as sema — cumulative REPL state is not tracked. Type inference only runs in file mode.

---

## Stage 5a: Interpreter (`src/codegen/mod.rs`)

**Input:** `&Program`
**Output:** `Value`

Tree-walking interpreter. Supports the full language. Used when running `dsl-lang <file.dsl>` or in the REPL.

### Value types

| Value | Rust representation |
|---|---|
| `Int` | `i64` |
| `Float` | `f64` |
| `Bool` | `bool` |
| `String` | `String` |
| `Array` | `Vec<Value>` |
| `Function` | `{ name, params, body, closure_env }` |
| `Struct` | `{ name: String, fields: HashMap<String, Value> }` |
| `Enum` | `{ enum_name: String, variant: String, fields: Vec<Value> }` |
| `Tensor` | `{ shape: Vec<usize>, data: Vec<f64> }` (flat row-major) |
| `Builtin` | `String` (name) |
| `Unit` | `()` |

### Environment model

- `Env` is `Vec<HashMap<String, Value>>` (a scope stack).
- Functions capture the environment at definition time (closures).
- On function call, the interpreter switches to the closure's env, pushes a new scope, binds parameters, executes the body, then restores the caller's env.
- For recursion, the function binds itself in the call scope.

### Control flow via error signals

`return`, `break`, and `continue` are implemented as special `EvalError` variants carrying a `Signal` enum. The call site catches and unwraps them:

- `Signal::Return(val)` — caught by `call_function()`
- `Signal::Break` — caught by `while`/`for` eval
- `Signal::Continue` — caught by `while`/`for` eval

### Tensor broadcasting

Element-wise tensor operations use NumPy-style right-aligned broadcasting:

1. `broadcast_shapes(a, b)` right-aligns shape arrays, pads the shorter with 1s, returns the per-dimension max or `None` on incompatible concrete sizes
2. `broadcast_tensor(data, src_shape, dst_shape)` expands flat data: for each output flat index, decomposes into per-dimension coords, maps each back to source (if `src_dim == 1`, source index is always 0)

### Tensor slicing

`Expr::TensorIndex { object, axes: Vec<IndexArg> }` evaluates via `eval_tensor_index()`:

1. For each axis, `resolve_slice(arg, dim_size)` returns `(start, stop, step)` — step=0 marks a scalar (collapsing) index
2. `AxisSpec { start, stop, step, collapse }` is computed for each axis
3. `src_strides` (row-major) are precomputed; `out_shape` drops collapsed axes
4. Each output flat index is decomposed into per-axis indices → mapped to a source flat index via strides

### Struct evaluation

Structs are fully evaluated in the interpreter:

- **Instantiation:** `let r = Rect { w: 5.0, h: 3.0 }` creates a `Value::Struct` with the given fields
- **Field access:** `r.w` evaluates `Expr::FieldAccess` by looking up the field in the struct's field map
- **Method calls:** `r.area()` evaluates `Expr::MethodCall` by:
  1. Evaluating the receiver to get a `Value::Struct`
  2. Looking up the struct's impl block by struct name
  3. Finding the method in the impl block
  4. Binding `self` to the struct instance in the call scope
  5. Executing the method body
- **`self` access:** Inside methods, `self` is a regular variable bound to the struct instance. `self.field` uses normal field access on it.

### Operator overloading

The interpreter supports operator overloading on structs via magic methods:

| Operator | Method |
|---|---|
| `+` | `__add__(self, other)` |
| `-` | `__sub__(self, other)` |
| `*` | `__mul__(self, other)` |
| `/` | `__div__(self, other)` |
| `%` | `__mod__(self, other)` |
| `-x` (unary) | `__neg__(self)` |
| `not x` | `__not__(self)` |
| `==` | `__eq__(self, other)` |
| `<` | `__lt__(self, other)` |

When a binary operation fails the standard type dispatch, the interpreter checks if the left operand is a struct with the corresponding method and calls it.

### Enum / ADT evaluation

Enums (Algebraic Data Types) are fully evaluated:

- **Enum definition:** `Item::Enum` registers an `EnumDef` (variant names → arity) and creates `Value::Enum` entries for unit variants
- **Variant construction:** `Expr::EnumVariant` validates variant name and arity against the enum definition, evaluates arguments
- **Pattern matching:** `Pattern::Constructor` matches variant name and recursively destructures fields; `Pattern::Ident` checks if the name is a known enum variant (preventing false variable bindings)
- **Built-in enums:** `Option` (Some/None) and `Result` (Ok/Err) are pre-registered

### Module system (imports)

The interpreter supports file-based imports:

- `import "path.dsl"` — executes the imported file, making its definitions available
- Paths are resolved relative to the importing file's directory (`source_dir`)
- Circular imports are prevented via `imported: HashSet<PathBuf>`
- Sema and type inference are skipped for files with imports

**Standard library modules** are intercepted before file I/O at import time via `core_module_exports()`. When an import path matches a known `core.*` module, its builtins are injected into the environment without reading any `.dsl` file:

| Module | Builtins |
|---|---|
| `core.tensor` | `tensor`, `zeros`, `ones`, `tensor_shape`, `reshape`, `transpose`, `matmul`, `arange`, `linspace`, `flatten`, `eye`, `dot` |
| `core.linalg` | `matmul`, `dot`, `transpose`, `eye` |
| `core.stats` | `sum`, `mean`, `max_val`, `min_val`, `std_dev`, `variance` |
| `core.data` | `read_csv`, `read_json`, `read_excel`, `write_csv`, `write_json`, `df_shape`, `df_column`, `df_head` |
| `core.plot` | `plot_line`, `plot_bar`, `plot_scatter`, `plot_hist`, `plot_save`, `plot_show` |
| `core.parallel` | `parallel_map`, `parallel_reduce`, `pfor`, `num_threads` (OS-thread parallelism via `std::thread::scope`) |

### `core.plot` SVG renderer

`plot_show()` / `plot_save()` generate self-contained HTML files with inline SVG. The renderer lives entirely in `src/codegen/mod.rs` — no chart library dependency:

- `svg_header(title)` — SVG element + title text + background rect
- `axis_labels(xs, ys)` — grid lines and tick labels
- `render_line_chart(points, title)` — path + dot elements
- `render_bar_chart(labels, values, title)` — rect + label elements
- `render_scatter_chart(points, title)` — circle elements
- `render_histogram(data, bins, title)` — bin rect elements
- `html_wrap(title, svg)` — wraps SVG in styled HTML document

The `Interpreter` carries `plot_html: Option<String>` which is set by any `plot_*` call and consumed by `plot_save` / `plot_show`.

### Builtin functions

| Function | Description |
|---|---|
| `show(args...)` | Print values to stdout (variadic) |
| `len(x)` | Length of array or string |
| `push(arr, val)` | Return new array with val appended |
| `range(n)` / `range(start, end)` | Generate integer array |
| `type_of(x)` | Return type name as string |
| `to_string(x)` | Convert to string |
| `to_int(x)` | Convert to integer |
| `to_float(x)` | Convert to float |
| `input()` / `input(prompt)` | Read line from stdin (returns string) |
| `map(arr, fn)` | Transform each element, return new array |
| `filter(arr, fn)` | Keep elements where fn returns true |
| `reduce(arr, init, fn)` | Fold array to single value with accumulator |
| `unwrap(val)` | Extract inner value from Some/Ok, panic on None/Err |
| `is_some(val)` | Return true if value is Some variant |
| `is_ok(val)` | Return true if value is Ok variant |

### Supported operations

| Operation | Types | Notes |
|---|---|---|
| `+` | int, float, string, array | String concat, array concat |
| `-`, `*`, `/`, `%` | int, float | Int/float auto-promotion |
| `==`, `!=` | int, float, string, bool | |
| `<`, `<=`, `>`, `>=` | int, float | |
| `and`, `or` | bool | |
| `[i]` | array, string | String indexing returns 1-char string |
| `\|>` | any, function | Pipeline: `x \|> f` becomes `f(x)` |

---

## Stage 5b: LLVM Compiler (`src/codegen/llvm.rs`)

**Input:** `&Program`
**Output:** Native binary (ARM64 / x86_64) or LLVM IR text

The LLVM compiler translates the AST directly to LLVM IR using the `inkwell` crate (LLVM 18). It produces native binaries ~900x faster than interpreted execution.

### Compiler struct

The `Compiler` struct holds:
- `context: &Context` — LLVM context (owns all IR objects)
- `module: Module` — the LLVM module being built
- `builder: Builder` — IR instruction builder
- `variables: Vec<HashMap<String, PointerValue>>` — scope stack of variable allocas
- `functions: HashMap<String, FunctionValue>` — declared function lookup
- `current_fn: Option<FunctionValue>` — function being compiled
- `loop_exit_block / loop_header_block` — for break/continue

### Value representation

All runtime values use a tagged struct `{ i8, double }`:
- Tag 0: integer (i64 stored as bit-cast double)
- Tag 1: float (f64 stored directly)
- Tag 2: boolean (0.0 or 1.0)

This avoids heap allocation for primitives while keeping a uniform calling convention.

### Compilation pipeline

```
AST  →  Compiler::compile_program()
           |
           ├─ Forward-declare all functions (scan top-level items)
           ├─ Compile each function body
           ├─ Compile top-level statements into `main()`
           |
           v
     LLVM Module (IR)
           |
           ├─ --emit-ir  →  print IR to stdout
           └─ --compile  →  write .o file → link with cc → native binary
```

### Supported features

| Feature | Status |
|---|---|
| Int/float/bool literals | Done |
| Arithmetic (`+`, `-`, `*`, `/`, `%`) | Done |
| Comparisons (`==`, `!=`, `<`, `<=`, `>`, `>=`) | Done |
| Boolean logic (`and`, `or`, `not`) | Done |
| Variables (`let`, `let mut`), assignment | Done |
| If/else expressions | Done |
| While loops | Done |
| Break/continue | Done |
| Functions with recursion | Done |
| `show()` builtin | Done |
| Numeric promotion (int + float -> float) | Done |
| `to_int()` / `to_float()` builtins | Done |
| For loops (`for x in range(n)`) | Done |
| Strings (variables, concat, equality, indexing, len) | Done |
| Arrays (literals, indexing, concat, len, for-in, show) | Done |
| Pipeline operator (`\|>` desugared to function call) | Done |
| Match expressions (int/bool/string literals, wildcard, variable binding) | Done |
| Lambdas (non-capturing, function pointers, indirect calls) | Done |
| Capturing closures (global variable lifting, snapshot semantics) | Done |
| Structs (declaration, instantiation, field access — int fields) | Done |
| Struct methods via impl blocks (`self` by value, `StructName__method` naming) | Done |
| Enums/ADTs (tagged union `{i64 tag, i64 fields...}`, constructor match patterns) | Done |
| Built-in Option/Result enum support in compiled mode | Done |

### String representation

Strings use `i8*` (C-style null-terminated pointers) with tag 3. Operations use libc functions:
- **Concatenation:** `malloc` + `snprintf`
- **Equality:** `strcmp`
- **Indexing:** Single-byte extraction into a 2-byte heap buffer
- **Length:** `strlen`

### Array representation

Arrays use a struct `{i64 len, ptr data}` with heap-allocated `i64` element buffers. Operations:
- **Literals:** `malloc(n * 8)`, store elements, build struct
- **Indexing:** GEP into data buffer
- **Concatenation:** `malloc` + `memcpy` of both buffers
- **Iteration (`for x in arr`):** Desugared to counted loop with indexing
- **`show()`:** Iterates elements, prints `[elem1, elem2, ...]`

### Pipeline compilation

`a |> f` is desugared to `f(a)` at compile time — zero runtime overhead.

### Match compilation

Match expressions compile to if-else chains with phi nodes:
- Each arm has a test block (comparison) and body block (result expression)
- Integer/bool: `icmp eq`; strings: `strcmp == 0`; wildcard/variable: unconditional
- A merge block with a phi node collects results from all arms

### Lambda / function pointer compilation

Lambda expressions (`fn(x) { x * 2 }`) compile as anonymous LLVM functions with unique names (`__lambda_0`, etc.). Function references (`let f = some_fn`) store the function address as an opaque pointer tagged with `ValType::Fn`. Indirect calls reconstruct the function type and use `build_indirect_call`.

### Capturing closure compilation

Capturing closures (lambdas that reference variables from enclosing scopes) use a **global variable lifting** approach:

1. **Free variable analysis:** The compiler scans the lambda body to identify all referenced variables that are not lambda parameters. These are the captured variables.
2. **Global creation:** For each captured variable, a uniquely-named LLVM global is created (e.g., `__capture_lambda_3_x`).
3. **Value snapshot:** At the point where the lambda expression is evaluated, the current value of each captured variable is stored into its corresponding global.
4. **Body loading:** Inside the lambda function, each captured variable's global is loaded and bound as a local variable via `alloca`/`store`.

This approach captures by snapshot (value at creation time), not by reference. Functions can return closures by coercing function pointers to/from `i64`. The approach is not reentrant for the same lambda but works correctly for DSL-Lang's immutable-by-default, single-threaded execution model.

### Struct compilation

Struct declarations create named LLVM struct types. Field order is tracked in `struct_layouts: HashMap<String, Vec<String>>` for name-to-index mapping. Instantiation (`Point { x: 3, y: 4 }`) allocates the struct and stores fields. Field access (`p.x`) compiles to GEP by field index. Currently limited to integer fields.

### Struct method compilation

Methods defined in `impl` blocks are compiled as standalone LLVM functions with the naming convention `StructName__method` (e.g., `Rect__area`). The `self` parameter is passed by value as the full LLVM struct type. Method calls like `p.sum()` resolve to calls to the corresponding named function with the struct value as the first argument.

### Enum / ADT compilation

Enums are compiled as tagged unions using LLVM struct types `{i64 tag, i64 field0, i64 field1, ...}`. The struct has enough `i64` fields to hold the maximum payload across all variants. Each variant is assigned a sequential integer tag starting from 0. Constructor patterns in match expressions compare the tag and extract payload fields by GEP index. Built-in `Option` (Some/None) and `Result` (Ok/Err) are pre-registered in the compiler. Custom enum declarations register the layout and variant-to-tag mappings.

### Garbage collection runtime

Compiled binaries include a conservative mark-and-sweep garbage collector implemented in `runtime/gc.c`. The GC manages all heap-allocated memory (strings and arrays) in compiled mode.

**Architecture:**

```
runtime/gc.c
├── gc_init()       — called at program start, saves stack base
├── gc_alloc(size)  — replaces malloc, tracks allocation in linked list
├── gc_collect()    — mark phase (scan stack) + sweep phase (free unmarked)
└── gc_shutdown()   — frees all remaining allocations at program exit
```

**Object header:** Every allocation is prefixed with `{GCObject* next, size_t size, uint8_t marked}`. The linked list enables traversal during sweep.

**Mark phase:** The stack is scanned conservatively from the current stack pointer to a saved stack base. Every aligned word is checked against the allocation list. If it points into any tracked allocation, that allocation is marked reachable.

**Sweep phase:** Walk the allocation linked list. Free any unmarked allocation. Reset the marked flag on survivors.

**Triggering:** Collection triggers automatically inside `gc_alloc()` when total allocated bytes exceed a threshold (starts at 256KB, doubles after each collection, capped at 64MB).

**Integration with LLVM codegen:**
- `declare_externals()` declares `gc_init`, `gc_alloc`, `gc_collect`, `gc_shutdown` as external functions
- `compile_program()` emits `gc_init()` at main function entry and `gc_shutdown()` before return
- All 4 heap allocation sites (string indexing, string concatenation, array literals, array concatenation) call `gc_alloc` instead of `malloc`
- `compile_to_binary()` compiles `runtime/gc.c` and links it into the final binary

**Build system:** `build.rs` uses the `cc` crate to compile `runtime/gc.c` for test builds. The `cc` crate is listed under `[build-dependencies]` in `Cargo.toml`.

### show() implementation

The `show()` builtin compiles to `printf` calls. At runtime, the tag byte is checked to select the format string (`%lld` for int, `%g` for float, `true`/`false` for bool, `%s` for string).

### Break / continue

Unlike the interpreter (which uses error signals), compiled break/continue use direct branch instructions to the loop exit or loop header basic blocks. The compiler tracks these blocks in `loop_exit_block` and `loop_header_block` fields.

---

## AST Design (`src/ast/`)

The AST supports all 4 paradigms from the design goals:

### Imperative/Procedural
- `Stmt::Let`, `Stmt::While`, `Stmt::For`, `Stmt::Break`, `Stmt::Continue`, `Stmt::Return`
- `Expr::Assign`, `Expr::Binary`, `Expr::Unary`

### Object-Oriented
- `Item::Struct`, `Item::Trait`, `Item::Impl`
- `Expr::FieldAccess`, `Expr::MethodCall`, `Expr::StructLiteral`

### Functional
- `Expr::Lambda`, `Expr::Pipeline`, `Expr::Match`, `Expr::EnumVariant`
- `Item::Enum` (algebraic data types)
- `Pattern::Wildcard`, `Pattern::Literal`, `Pattern::Ident`, `Pattern::Constructor`

### Logic/Declarative
- `query` and `where` keywords are reserved but not yet implemented in the parser/interpreter.

### Type annotations

```
TypeAnnotation::Named("int")           -- simple type
TypeAnnotation::Array(Box<Named>)      -- [int]
TypeAnnotation::Tensor(Box, Vec<Expr>) -- tensor[float, 3, 4]
TypeAnnotation::Function(Vec, Box)     -- (int, int) -> int
TypeAnnotation::Generic("Option", ..)  -- Option[int]
```

Type annotations are parsed and enforced by the type inference engine (`src/types/`). When present, they are unified with the inferred type.

---

## Entry Point (`src/main.rs`)

Five modes of operation:

| Invocation | Mode |
|---|---|
| `dsl-lang` | Interactive REPL |
| `dsl-lang script.dsl` | Interpret file |
| `dsl-lang --compile script.dsl [output]` | Compile to native binary |
| `dsl-lang --emit-ir script.dsl` | Print LLVM IR to stdout |
| `dsl-lang --help` | Show usage help |

### Interpret mode pipeline
```
read file -> lex -> parse -> sema -> type infer -> interpret -> print result
```

### Compile mode pipeline
```
read file -> lex -> parse -> sema -> type infer -> LLVM compile -> write .o -> link (cc) -> native binary
```

### REPL mode pipeline
```
loop {
    read line -> lex -> parse -> interpret -> print result
}
```
Sema and type inference are skipped in REPL mode. The interpreter persists state across lines.
