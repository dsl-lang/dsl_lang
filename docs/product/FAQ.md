# DSL-Lang Frequently Asked Questions

**Version:** 0.1.0
**Last updated:** 2026-03-23

---

## General

### What is DSL-Lang?

DSL-Lang is a programming language designed specifically for Data Science and Machine Learning. It combines readable syntax (similar to Python), strong type safety (like Rust), and native performance (via LLVM compilation) into a single language with first-class support for tensors, automatic differentiation, and GPU computing.

### Who is DSL-Lang for?

- **Data scientists** who want type safety without sacrificing readability
- **ML engineers** who want native performance without rewriting prototypes in C/C++
- **Researchers** who want autodiff and tensor operations as language primitives
- **Teams** who want one language from experimentation to production

### Is DSL-Lang ready for production?

Not yet for production use. DSL-Lang is in active development. The core language features work — variables, functions, closures, arrays, pattern matching, pipelines, **tensor operations** — and native compilation via LLVM is available for a core subset. Automatic differentiation (autodiff) is planned. See the [Roadmap](ROADMAP.md) for the full timeline.

### How is DSL-Lang different from Python?

| | DSL-Lang | Python |
|---|---|---|
| Types | Static with inference | Dynamic |
| Performance | Native code (LLVM) | Interpreted |
| Tensors | Built into the language | Library (NumPy) |
| Autodiff | Language keyword (`grad`) | Library (JAX/PyTorch) |
| Immutability | Default | Optional (convention) |
| Concurrency | Data-parallel primitives | GIL-limited |

### How is DSL-Lang different from Julia?

Both target scientific computing. Key differences:

- DSL-Lang has a **static type system** with full inference (Julia uses dynamic typing with optional annotations)
- DSL-Lang compiles **ahead of time** (Julia uses JIT compilation, which causes "time to first plot" latency)
- DSL-Lang has **autodiff as a language feature**, not a library
- DSL-Lang uses **Rust-style immutability** (default immutable, explicit `mut`)

---

## Language

### Do I need semicolons?

No. Semicolons are completely optional. Use them only if you want multiple statements on one line:

```dsl
let x = 1; let y = 2    # optional semicolons
let z = x + y            # no semicolon needed
```

### Why `show()` instead of `print()`?

`show` was chosen as the output function name by design preference. It's concise and distinct from other languages.

### Why `#` for comments instead of `//`?

DSL-Lang targets data scientists, many of whom come from Python, R, or shell scripting — all of which use `#` for comments. This reduces friction for the primary audience.

### Are variables mutable or immutable?

**Immutable by default.** Use `let mut` to declare a mutable variable:

```dsl
let x = 1       # immutable — cannot reassign
let mut y = 1   # mutable — can reassign
y = 2            # OK
```

### Does DSL-Lang have garbage collection?

Yes. DSL-Lang uses automatic garbage collection, which is friendlier for data science workloads where manual memory management would be a distraction. In compiled mode, the GC uses a **conservative mark-and-sweep** strategy: all heap allocations (strings, arrays) are tracked, and the collector periodically scans the stack to find live references and frees unreachable objects. Collection is triggered automatically when memory usage exceeds a threshold. You never need to call any GC functions explicitly — it is fully transparent.

### What file extension does DSL-Lang use?

`.dsl`

---

## Technical

### Does DSL-Lang support operator overloading?

Yes! Structs can overload operators by defining specially-named methods (similar to Python's dunder methods):

```dsl
impl MyType {
    fn __add__(self, other) { ... }   # a + b
    fn __neg__(self) { ... }          # -a
    fn __eq__(self, other) { ... }    # a == b
}
```

Supported: `__add__`, `__sub__`, `__mul__`, `__div__`, `__mod__`, `__neg__`, `__not__`, `__eq__`, `__lt__`.

### Does DSL-Lang have Option and Result types?

Yes. `Option` (Some/None) and `Result` (Ok/Err) are built-in enum types with dedicated builtins:

```dsl
let x = Option::Some(42)
show(unwrap(x))      # 42
show(is_some(x))     # true
```

Pattern matching works on both types.

### Can I import other DSL-Lang files?

Yes. Use `import "path.dsl"` to import another file's definitions:

```dsl
import "lib/math.dsl"
show(square(5))    # 25
```

Paths are resolved relative to the importing file's directory. Circular imports are prevented automatically.

### What is DSL-Lang written in?

Rust. The entire compiler toolchain — lexer, parser, semantic analyzer, interpreter, and LLVM compiler — is implemented in Rust. LLVM 18 (via the `inkwell` crate) provides native code generation.

### How do I build DSL-Lang?

```bash
# Prerequisites: Rust toolchain
cargo build --release
```

### How do I run a script?

```bash
cargo run -- my_script.dsl
```

### How do I start the REPL?

```bash
cargo run
```

### Can I use DSL-Lang in Jupyter notebooks?

Not yet, but a Jupyter kernel is on the roadmap for v1.0.0. This is critical for data science adoption.

### What platforms are supported?

Currently tested on macOS (ARM/Apple Silicon). Linux and Windows support will come with the native compilation phase. The interpreter (current execution mode) should work on any platform where Rust compiles.

---

## Tensors

### How do I create a tensor?

Use the construction builtins:

```dsl
let z = zeros([3, 4])         # 3×4 matrix of zeros
let o = ones([5])             # 1D tensor of ones
let v = arange(10)            # [0.0, 1.0, ..., 9.0]
let x = linspace(0.0, 1.0, 5) # [0.0, 0.25, 0.5, 0.75, 1.0]
let I = eye(3)                # 3×3 identity matrix
```

### Why does `tensor([1.0, 2.0])` fail with a parse error?

`tensor` is a reserved keyword, not an identifier, so it can't be called as a regular function in expression position. Use `zeros`/`ones`/`arange`/`reshape` instead:

```dsl
# Instead of: tensor([1.0, 2.0, 3.0])
let v = arange(3)                     # [0.0, 1.0, 2.0]

# Instead of: tensor([1.0,2.0,3.0,4.0], [2,2])
let m = reshape(arange(4), [2, 2])    # [[0,1],[2,3]]
```

### Why do I get a "shape mismatch" error?

Element-wise tensor operations require identical shapes:

```dsl
zeros([2]) + zeros([3])    # Error: tensor shape mismatch: [2] vs [3]
```

Make sure both tensors have the same shape before performing arithmetic.

### Why do I get a "incompatible shapes" error with matmul?

`matmul(A, B)` requires the inner dimensions to match: A is `[M, K]` and B must be `[K, N]`:

```dsl
matmul(zeros([2, 3]), zeros([4, 5]))   # Error: incompatible shapes [2,3] x [4,5]
matmul(zeros([2, 3]), zeros([3, 4]))   # OK: [2,4] result
```

---

## Troubleshooting

### "cannot assign to immutable variable"

You're trying to reassign a variable declared with `let`. Use `let mut` instead:

```dsl
# Wrong
let x = 1
x = 2    # Error!

# Right
let mut x = 1
x = 2    # OK
```

### "'break' outside of loop"

`break` and `continue` can only be used inside `while` or `for` loops:

```dsl
# Wrong
if condition { break }    # Error if not inside a loop

# Right
while true {
    if condition { break }    # OK — inside a loop
}
```

### What are the "Did you mean?" suggestions in error messages?

DSL-Lang uses Levenshtein distance (edit distance) to suggest corrections when you misspell a variable or function name. If a close match exists in scope, the error message will include a suggestion:

```dsl
let counter = 0
show(conter)
# Error at 2:6: undefined variable 'conter'. Did you mean 'counter'?

fn calculate(x) { return x * 2 }
calculat(5)
# Error at 2:1: undefined function 'calculat'. Did you mean 'calculate'?
```

This works automatically in semantic analysis -- no configuration needed.

### "expected N arguments, got M"

You're calling a function with the wrong number of arguments. The error message also tells you whether you passed too few or too many:

```dsl
fn add(a, b) { return a + b }
add(1)        # Error: expects 2 arguments, got 1 (too few arguments)
add(1, 2, 3)  # Error: expects 2 arguments, got 3 (too many arguments)
add(1, 2)     # OK
```

### "division by zero"

Integer or float division by zero:

```dsl
let x = 10 / 0    # Runtime error: division by zero
```

Check for zero before dividing, or use a guard:

```dsl
let result = if divisor != 0 { value / divisor } else { 0 }
```

### "index N out of bounds (len M)"

Array or string index is too large:

```dsl
let arr = [1, 2, 3]
arr[5]    # Error: index 5 out of bounds (len 3)
```

Arrays are zero-indexed. Valid indices for an array of length 3 are 0, 1, and 2.
