# DSL-Lang Language Specification

**Version:** 1.2.0
**Status:** Working draft

DSL-Lang is a multi-paradigm programming language designed for Data Science and Machine Learning. It compiles to native code via LLVM and features static typing with inference, first-class tensors, and automatic differentiation.

---

## 1. Lexical Structure

### 1.1 Comments

```
# This is a line comment. Everything after # is ignored.

## This is a doc comment. Placed before fn/struct/enum, it becomes documentation.
## Multiple consecutive ## lines form a multi-line doc comment.
fn add(a, b) { a + b }
```

Plain `#` comments are discarded by the lexer. `##` comments are preserved as `DocComment` tokens and attached to the immediately following `fn`, `struct`, or `enum` declaration. They are used by `--doc` to generate documentation.

**Summary:**
- `# ...` — ignored by compiler and doc generator
- `## ...` — doc comment; attached to the next declaration

### 1.2 Literals

```
42              # integer (i64)
3.14            # float (f64)
"hello\nworld"  # string (escape sequences: \n \t \r \0 \\ \" \{ \})
"Hello {name}!" # interpolated string — {expr} evaluated at runtime
"""
line 1
line 2
"""             # triple-quoted multi-line string (newlines literal)
true            # boolean
false           # boolean
[1, 2, 3]      # array literal
```

### 1.3 Identifiers

Identifiers start with a letter or `_` and may contain letters, digits, and `_`.

```
x
my_variable
Point
_private
```

### 1.4 Reserved Keywords

**Imperative:** `let`, `mut`, `fn`, `return`, `if`, `else`, `while`, `for`, `in`, `break`, `continue`

**OOP:** `struct`, `impl`, `trait`, `self`

**Functional:** `match`, `enum`

**Logic:** `query`, `where`

**General:** `true`, `false`, `and`, `or`, `not`, `import`, `as`, `type`, `pub`

**ML/DS:** `tensor`, `shape`, `grad`

### 1.5 Operators

| Operator | Meaning |
|---|---|
| `+` `-` `*` `/` `%` | Arithmetic |
| `==` `!=` `<` `<=` `>` `>=` | Comparison |
| `and` `or` `not` `&&` `!` | Logical |
| `=` | Assignment |
| `->` | Return type annotation, match arm |
| `\|>` | Pipeline |
| `.` | Field access / method call |
| `::` | Enum variant / module path |
| `?` | Postfix — unwrap `Ok`/`Some`, propagate `Err`/`None` |

### 1.6 Semicolons

Semicolons are **optional**. They can be used to separate multiple statements on one line but are never required.

```
let x = 1; let y = 2    # semicolons optional
let z = x + y            # no semicolon needed
```

---

## 2. Variables

### 2.1 Immutable bindings (default)

```
let x = 42
let name = "DSL-Lang"
```

Immutable variables cannot be reassigned:
```
let x = 1
x = 2   # Error: cannot assign to immutable variable 'x' (use 'let mut')
```

### 2.2 Mutable bindings

```
let mut counter = 0
counter = counter + 1    # OK
```

### 2.3 Type annotations (optional)

```
let x: int = 42
let name: string = "hello"
let arr: [int] = [1, 2, 3]
```

Type annotations are parsed but not enforced yet (type inference engine pending).

---

## 3. Functions

### 3.1 Declaration

```
fn add(a, b) {
    return a + b
}
```

With type annotations:
```
fn add(a: int, b: int) -> int {
    return a + b
}
```

### 3.2 Calling

```
let result = add(3, 4)        # positional — 7
let result = add(b=4, a=3)    # named — order-independent, same result
```

Named arguments can be passed in any order. The interpreter reorders them to match the parameter declaration order. Positional and named arguments cannot be mixed in the same call.

### 3.3 Recursion

Functions can call themselves:
```
fn factorial(n) {
    if n <= 1 { return 1 }
    return n * factorial(n - 1)
}
show(factorial(5))   # 120
```

### 3.4 Closures

Functions capture their enclosing scope:
```
fn make_adder(x) {
    return fn(y) -> x + y
}
let add5 = make_adder(5)
show(add5(3))   # 8
```

### 3.5 Lambda syntax

```
# Single expression body
fn(x) -> x * 2

# Block body
fn(x, y) {
    let sum = x + y
    return sum * 2
}
```

### 3.6 Nested functions

```
fn outer(x) {
    fn inner(y) {
        return x + y     # captures x from outer scope
    }
    return inner(10)
}
```

---

## 4. Control Flow

### 4.1 If/else (expressions)

`if` is an expression that returns a value:
```
let abs_val = if x > 0 { x } else { -x }
```

As a statement:
```
if condition {
    show("yes")
} else if other_condition {
    show("maybe")
} else {
    show("no")
}
```

### 4.2 While loops

```
let mut i = 0
while i < 10 {
    show(i)
    i = i + 1
}
```

### 4.3 For loops

Iterate over arrays:
```
for item in [1, 2, 3] {
    show(item)
}

for i in range(10) {
    show(i)           # 0 through 9
}

for i in range(1, 6) {
    show(i)           # 1 through 5
}
```

### 4.4 Break and continue

```
while true {
    if done { break }
    if skip { continue }
    do_work()
}
```

---

## 5. Pattern Matching

```
let result = match value {
    0 -> "zero",
    1 -> "one",
    42 -> "the answer",
    n -> "other: " + to_string(n),    # bind to variable
    _ -> "wildcard",                   # catch-all
}
```

Match arms use `->` (not `=>`). Arms are separated by commas.

### 5.1 Guard Clauses

An optional `if <expr>` guard can follow a pattern. The arm only matches if the pattern matches AND the guard evaluates to `true`:

```
match n {
    x if x > 0 -> "positive",
    x if x < 0 -> "negative",
    _ -> "zero",
}
```

### 5.2 Or-Patterns

Multiple patterns can be combined with `|`. The arm matches if any sub-pattern matches:

```
match n {
    1 | 2 | 3 -> "small",
    _ -> "other",
}
```

Or-patterns are right-associative and can be nested: `1 | 3 | 5 | 7`.

### 5.3 Struct Patterns

Struct fields can be destructured directly in a pattern:

```
struct Point { x: int, y: int }

match p {
    Point { x, y } -> x + y,          # shorthand: binds x, y
}

match p {
    Point { x: px, y: py } -> px,     # rename: binds px, py
}
```

### 5.4 Struct Destructuring `let`

Struct fields can be bound with a destructuring `let` statement:

```
struct Rect { width: int, height: int }
let r = Rect { width: 8, height: 5 }
let Rect { width, height } = r
show(width * height)    # 40
```

### 5.5 Exhaustiveness Warning

The compiler emits a warning (to stderr) when a `match` has no unconditional catch-all arm. Add `_ -> ...` or a bare variable arm to suppress it:

```
match x {
    1 -> "one",
    _ -> "other",    # satisfies exhaustiveness check
}
```

---

## 6. Data Types

### 6.1 Structs

#### Declaration

```
struct Point {
    x: float,
    y: float
}

struct Rect {
    w: float,
    h: float
}
```

#### Instantiation

Create struct instances by providing values for all fields:

```
let p = Point { x: 1.0, y: 2.0 }
let r = Rect { w: 5.0, h: 3.0 }
```

All fields must be provided at instantiation time.

#### Field access

Access fields using dot notation:

```
show(p.x)       # 1.0
show(r.w)       # 5.0
```

#### Method calls

Methods defined in `impl` blocks can be called on struct instances:

```
impl Rect {
    fn area(self) {
        return self.w * self.h
    }
}

let r = Rect { w: 5.0, h: 3.0 }
show(r.area())   # 15.0
```

Methods receive the struct instance as `self`. Inside the method body, `self.field` accesses the struct's fields.

### 6.2 Enums (Algebraic Data Types)

```
enum Shape {
    Circle(float),
    Rect(float, float),
    Empty
}
```

#### Variant construction

Create enum instances using `EnumName::Variant(args)` syntax:

```
let c = Shape::Circle(5.0)
let r = Shape::Rect(3.0, 4.0)
let e = Shape::Empty
```

Unit variants (no arguments) are also available as bare values after the enum is defined.

#### Pattern matching on enums

```
match shape {
    Shape::Circle(radius) -> show("Circle with radius", radius),
    Shape::Rect(w, h) -> show("Rectangle", w, "x", h),
    Shape::Empty -> show("Empty shape"),
}
```

### 6.3 Built-in Generic Types

#### Option

```
let some_val = Option::Some(42)
let none_val = Option::None

# Pattern matching
match some_val {
    Some(x) -> show("Got", x),
    None -> show("Nothing"),
}

# Builtins
unwrap(some_val)       # 42
is_some(some_val)      # true
is_some(none_val)      # false
```

#### Result

```
let ok_val = Result::Ok(100)
let err_val = Result::Err("something went wrong")

match ok_val {
    Ok(x) -> show("Success:", x),
    Err(e) -> show("Error:", e),
}

unwrap(ok_val)     # 100
is_ok(ok_val)      # true
is_ok(err_val)     # false
```

### 6.4 Operator Overloading

Structs can overload operators by defining specially-named methods in their `impl` block:

```
struct Vec2 { x: float, y: float }

impl Vec2 {
    fn __add__(self, other) {
        return Vec2 { x: self.x + other.x, y: self.y + other.y }
    }
    fn __neg__(self) {
        return Vec2 { x: -self.x, y: -self.y }
    }
    fn __eq__(self, other) {
        return self.x == other.x and self.y == other.y
    }
}

let a = Vec2 { x: 1.0, y: 2.0 }
let b = Vec2 { x: 3.0, y: 4.0 }
let c = a + b    # Vec2 { x: 4.0, y: 6.0 }
let d = -a       # Vec2 { x: -1.0, y: -2.0 }
```

| Operator | Method | Arity |
|---|---|---|
| `+` | `__add__` | binary |
| `-` | `__sub__` | binary |
| `*` | `__mul__` | binary |
| `/` | `__div__` | binary |
| `%` | `__mod__` | binary |
| `-x` | `__neg__` | unary |
| `not x` | `__not__` | unary |
| `==` | `__eq__` | binary |
| `<` | `__lt__` | binary |

### 6.5 Traits

```
trait Numeric {
    fn zero(self) { return 0 }
}
```

### 6.6 Implementation blocks

```
impl Point {
    fn distance(self) {
        return self.x + self.y
    }
}

impl Numeric for Point {
    fn zero(self) { return 0 }
}
```

---

## 7. Arrays

```
let arr = [1, 2, 3, 4, 5]
let first = arr[0]           # indexing
let length = len(arr)        # builtin: 5
let combined = [1, 2] + [3]  # concatenation: [1, 2, 3]
let bigger = push(arr, 6)    # returns new array: [1, 2, 3, 4, 5, 6]
```

---

## 8. Pipeline Operator

The pipeline operator `|>` passes the left value as the first argument to the right function:

```
fn double(x) { return x * 2 }
fn add_one(x) { return x + 1 }

let result = 3 |> double |> add_one   # 7
# equivalent to: add_one(double(3))
```

---

## 9. Strings

```
let s = "hello"
let c = s[0]              # "h" (single-character string)
let length = len(s)        # 5
let combined = "hi" + " " + "there"   # concatenation
```

Escape sequences: `\n` (newline), `\t` (tab), `\\` (backslash), `\"` (double quote).

---

## 10. Builtin Functions

| Function | Description | Example |
|---|---|---|
| `show(args...)` | Print values to stdout | `show("x =", x)` |
| `len(x)` | Length of array or string | `len([1,2,3])` -> `3` |
| `push(arr, val)` | New array with val appended | `push([1,2], 3)` -> `[1,2,3]` |
| `range(n)` | Array `[0, 1, ..., n-1]` | `range(3)` -> `[0, 1, 2]` |
| `range(a, b)` | Array `[a, a+1, ..., b-1]` | `range(2, 5)` -> `[2, 3, 4]` |
| `type_of(x)` | Type name as string | `type_of(42)` -> `"int"` |
| `to_string(x)` | Convert to string | `to_string(42)` -> `"42"` |
| `to_int(x)` | Convert to integer | `to_int("42")` -> `42` |
| `to_float(x)` | Convert to float | `to_float(42)` -> `42.0` |
| `input()` | Read line from stdin | `input()` -> `"hello"` |
| `input(prompt)` | Print prompt, read line | `input("Name: ")` -> `"Alice"` |
| `map(arr, fn)` | Transform each element | `map([1,2,3], fn(x) -> x * 2)` -> `[2,4,6]` |
| `filter(arr, fn)` | Keep elements where fn returns true | `filter([1,2,3,4], fn(x) -> x > 2)` -> `[3,4]` |
| `reduce(arr, init, fn)` | Fold array to single value | `reduce([1,2,3], 0, fn(a,b) -> a + b)` -> `6` |
| `unwrap(val)` | Extract inner value from Some/Ok | `unwrap(Option::Some(5))` -> `5` |
| `is_some(val)` | True if Option is Some | `is_some(Option::None)` -> `false` |
| `is_ok(val)` | True if Result is Ok | `is_ok(Result::Ok(1))` -> `true` |

### Higher-order builtins with pipeline

`map`, `filter`, and `reduce` work naturally with the pipeline operator:

```
# Transform, filter, then reduce
let result = [1, 2, 3, 4, 5]
    |> map(fn(x) -> x * 2)
    |> filter(fn(x) -> x > 4)
    |> reduce(0, fn(acc, x) -> acc + x)
show(result)    # 24  (6 + 8 + 10)
```

When used with `|>`, the array is passed as the first argument automatically.

---

## 11. Type System

DSL-Lang uses **Hindley-Milner type inference** extended with **tensor shape types**. Type annotations are optional — the inference engine derives types from usage.

### Type inference basics

```
let x = 42              # inferred: int
let y = 3.14            # inferred: float
let s = "hello"         # inferred: string
let b = true            # inferred: bool
let arr = [1, 2, 3]     # inferred: [int]
```

### Type annotations (optional)

```
let x: int = 42
let arr: [float] = [1.0, 2.0]
fn add(a: int, b: int) -> int { return a + b }
```

When annotations are present, the inferred type is unified with the annotation. A mismatch produces a type error.

### Let-polymorphism

Functions are generalized — the same function can be used at different types:

```
fn id(x) { return x }
let a = id(42)        # id used at int -> int
let b = id("hello")   # id used at string -> string
```

### Numeric promotion

Mixed `int`/`float` arithmetic produces `float`:

```
let x = 1 + 2.0       # inferred: float
let y = 3.0 * 2       # inferred: float
```

### Tensor shape types

Tensors carry element type and shape dimensions. Shape variables enable dimension inference:

```
# Type annotation syntax (parsed, runtime support planned)
let x: tensor[float, 3, 4] = ...    # 3x4 float tensor

# Shape variables infer dimensions
fn matmul(a: tensor[float, M, N], b: tensor[float, N, K]) -> tensor[float, M, K] {
    ...
}
```

Shape mismatches (e.g., adding a 3x4 tensor to a 3x5 tensor) are caught at compile time.

### Type errors

The type checker reports errors with source locations:

```
# Error: if/else branch type mismatch: cannot unify int with string
if true { 1 } else { "hello" }

# Error: cannot apply Add to bool and int
true + 1
```

---

## 12. Modules and Imports

### 12.1 Import syntax

```
import "path/to/module.dsl"
```

Import executes the target file, making all its top-level definitions (functions, variables) available in the current scope.

### 12.2 Relative paths

Import paths are resolved relative to the importing file's directory:

```
# If this file is at examples/main.dsl
import "lib/math.dsl"    # resolves to examples/lib/math.dsl
```

### 12.3 Circular import prevention

The interpreter tracks which files have been imported. If a file is imported a second time, it is silently skipped to prevent infinite loops.

### 12.4 Example

```
# lib/math.dsl
fn square(x) { return x * x }
fn cube(x) { return x * x * x }
```

```
# main.dsl
import "lib/math.dsl"
show(square(5))    # 25
show(cube(3))      # 27
```

---

## 13. Compilation

DSL-Lang programs can be either interpreted or compiled to native binaries via LLVM.

### 13.1 Interpretation (default)

```bash
dsl-lang script.dsl
```

The interpreter supports the full language including arrays, closures, pipeline operator, pattern matching, structs, and all builtins.

### 13.2 Native compilation

```bash
dsl-lang --compile script.dsl           # produces ./output
dsl-lang --compile script.dsl myapp     # produces ./myapp
```

The LLVM compiler produces native ARM64/x86_64 binaries (~33KB). Compiled binaries run approximately 900x faster than interpreted execution.

**Supported in compiled mode:**
- Int, float, and bool literals
- Arithmetic (`+`, `-`, `*`, `/`, `%`), comparisons, boolean logic (`and`, `or`, `not`)
- Variables (`let`, `let mut`), assignment
- If/else expressions
- While loops with break/continue
- For loops (`for x in range(n)` and `for x in array`)
- Functions with recursion
- `show()` builtin (int, float, bool, string, and array arguments)
- Numeric promotion (int + float -> float)
- `to_int()`, `to_float()` builtins
- Strings: variables, concatenation (`+`), equality/inequality (`==`, `!=`), indexing (`s[0]`), `len()`
- Arrays: literals (`[1, 2, 3]`), indexing (`arr[i]`), concatenation (`+`), `len()`, iteration, `show()`
- Pipeline operator (`|>`)
- Match expressions (int, bool, and string literal patterns, wildcard `_`, variable binding)
- Lambda expressions (non-capturing): `fn(x) { x * 2 }`, function pointers, indirect calls, pipeline with lambdas
- Capturing closures: lambdas that reference variables from enclosing scopes, functions returning closures (snapshot semantics — captures by value at creation time)
- Structs: declaration, literal instantiation (`Point { x: 3, y: 4 }`), field access (`p.x`) — integer fields only
- Struct methods via impl blocks: `p.sum()` compiles to `StructName__method` LLVM functions with `self` passed by value
- Enums/ADTs: tagged union representation (`{i64 tag, i64 fields...}`), constructor patterns in match, custom enums
- Built-in `Option` (Some/None) and `Result` (Ok/Err) in compiled mode

**Not yet supported in compiled mode:** operator overloading, trait dispatch, module imports.

### 13.3 Emitting LLVM IR

```bash
dsl-lang --emit-ir script.dsl
```

Prints the generated LLVM IR to stdout, useful for debugging and understanding the compilation output.

### 13.4 Requirements for compilation

Native compilation requires LLVM 18:

```bash
# macOS (Apple Silicon Homebrew)
brew install llvm@18
export LLVM_SYS_180_PREFIX=/opt/homebrew/opt/llvm@18
export LIBRARY_PATH=/opt/homebrew/lib

# macOS (Intel Homebrew)
export LLVM_SYS_180_PREFIX=/usr/local/opt/llvm@18
export LIBRARY_PATH=/usr/local/lib

# Ubuntu/Debian
wget https://apt.llvm.org/llvm.sh && chmod +x llvm.sh && sudo ./llvm.sh 18
export LLVM_SYS_180_PREFIX=/usr/lib/llvm-18

# Fedora/RHEL
sudo dnf install llvm18 llvm18-devel
export LLVM_SYS_180_PREFIX=/usr/lib64/llvm18

# Windows (PowerShell)
winget install LLVM.LLVM
$env:LLVM_SYS_180_PREFIX = "C:\Program Files\LLVM"
```

### 13.5 Memory management

DSL-Lang uses **automatic garbage collection** in compiled mode. The programmer never needs to manually allocate or free memory.

**How it works:**
- All heap-allocated objects (strings, arrays) are tracked by a conservative mark-and-sweep garbage collector
- The GC runs automatically when memory pressure exceeds a threshold — no explicit calls needed
- The GC scans the stack conservatively to find live references, then frees unreachable objects
- At program exit, all remaining allocations are cleaned up

**What this means for users:**
- You never call `free`, `delete`, or any deallocation function
- Strings and arrays can be created freely in loops without memory leaks
- The GC is transparent — programs behave the same whether collected or not

**In interpreted mode:** The Rust runtime handles memory management via Rust's ownership system. No GC is needed.

**In compiled mode:** The C runtime (`runtime/gc.c`) provides garbage collection. It is linked into every compiled binary automatically. The GC uses a conservative stack-scanning approach: it treats every aligned word on the stack as a potential pointer and checks it against the list of tracked allocations.

---

## 14. Tensor Operations

DSL-Lang has first-class tensor support for N-dimensional numeric arrays with row-major flat storage.

### Tensor type annotation

```
let t: tensor[float, 3, 4] = zeros([3, 4])   # 3×4 tensor of floats
```

Type annotation syntax: `tensor[elem_type, dim1, dim2, ...]`

### Construction builtins

| Function | Signature | Description |
|---|---|---|
| `zeros(shape)` | `([int]) -> tensor[float, ...]` | All-zeros tensor |
| `ones(shape)` | `([int]) -> tensor[float, ...]` | All-ones tensor |
| `arange(n)` | `(int) -> tensor[float, n]` | `[0.0, 1.0, ..., n-1.0]` |
| `linspace(start, stop, n)` | `(float, float, int) -> tensor[float, n]` | n evenly spaced values |
| `eye(n)` | `(int) -> tensor[float, n, n]` | n×n identity matrix |
| `tensor(data)` | `([float]) -> tensor[float, n]` | 1D tensor from array |
| `tensor(data, shape)` | `([float], [int]) -> tensor[float, ...]` | N-D tensor with explicit shape |

```
let v = arange(5)          # tensor([0.0, 1.0, 2.0, 3.0, 4.0])
let m = zeros([3, 4])      # 3×4 matrix of zeros
let I = eye(3)             # 3×3 identity
let x = linspace(0.0, 1.0, 100)  # 100 values from 0 to 1
```

### Shape operations

| Function | Signature | Description |
|---|---|---|
| `tensor_shape(t)` | `(tensor) -> [int]` | Returns shape as int array |
| `reshape(t, shape)` | `(tensor, [int]) -> tensor` | Reshape (total elements must match) |
| `flatten(t)` | `(tensor) -> tensor[float, n]` | Collapse to 1D |
| `transpose(t)` | `(tensor[float, M, N]) -> tensor[float, N, M]` | Transpose 2D tensor |

```
let shape = tensor_shape(zeros([3, 4]))  # [3, 4]
let flat = flatten(zeros([2, 3]))        # shape [6]
let r = reshape(arange(6), [2, 3])      # 2×3 matrix
let t = transpose(r)                     # 3×2 matrix
```

### Indexing

Tensor indexing with `[i]` returns:
- **1D tensor**: a `float` scalar
- **N-D tensor**: a sub-tensor with the first dimension removed

```
let v = arange(5)
let x = v[2]                  # x == 2.0 (float)

let m = reshape(arange(6), [2, 3])
let row = m[0]                 # tensor([0.0, 1.0, 2.0]) — shape [3]
```

### Slicing

Multi-axis slicing uses Python/NumPy `start:stop:step` syntax inside `[...]`:

```
let v = arange(6)

v[1:4]        # [1.0, 2.0, 3.0]          — stop exclusive
v[::2]        # [0.0, 2.0, 4.0]          — every other element
v[1:5:2]      # [1.0, 3.0]               — start:stop:step

let m = reshape(arange(6), [2, 3])
m[0:1, :]     # shape [1, 3] — first row
m[:, 1]       # shape [2]   — second column (integer index collapses that axis)
m[0:2, 0:2]   # shape [2, 2] — top-left 2×2 sub-matrix
```

- Omitted start defaults to `0`; omitted stop defaults to the dimension size.
- Integer index collapses that axis (rank decreases by 1).
- Slice with range preserves the axis in the output shape.
- Negative indices: `-1` means `dim_size - 1`.

### Arithmetic and Broadcasting

Element-wise operations use **NumPy-style right-aligned broadcasting**. Shapes are right-aligned and padded with 1s; dimensions are compatible if `m == n`, `m == 1`, or `n == 1`.

```
let a = ones([3])
let b = arange(3)
let c = a + b                  # [1.0, 2.0, 3.0]
let d = b * 2.0                # scalar broadcast: [0.0, 2.0, 4.0]
let e = a - b                  # [1.0, 0.0, -1.0]

# Broadcasting: [3,1] + [3,4] → [3,4]
let col = zeros([3, 1])
let mat = ones([3, 4])
let result = col + mat         # 3×4 tensor of 1.0

# Broadcasting: arange(4) + zeros([2,4]) → shape [2,4]
let bias = arange(4)           # shape [4] — broadcast as [1,4]
let batch = zeros([2, 4])
let out = batch + bias         # shape [2,4]
```

Incompatible shapes (e.g., `[2]` vs `[3]`) are still a runtime error.

### Linear algebra

| Function | Signature | Description |
|---|---|---|
| `matmul(a, b)` | `(tensor[float,M,K], tensor[float,K,N]) -> tensor[float,M,N]` | Matrix multiplication |
| `dot(a, b)` | `(tensor[float,N], tensor[float,N]) -> float` | 1D dot product |

```
let A = reshape(arange(6), [2, 3])  # 2×3
let B = reshape(arange(6), [3, 2])  # 3×2
let C = matmul(A, B)                # 2×2 result

let u = ones([4])
let v = arange(4)
let s = dot(u, v)                   # 0+1+2+3 = 6.0
```

The type system enforces the inner dimension constraint for `matmul` and equal-length constraint for `dot` when inputs have explicit type annotations.

### Reduction functions

| Function | Signature | Description |
|---|---|---|
| `sum(t)` | `(tensor) -> float` | Sum of all elements |
| `mean(t)` | `(tensor) -> float` | Mean of all elements |
| `max_val(t)` | `(tensor) -> float` | Maximum element |
| `min_val(t)` | `(tensor) -> float` | Minimum element |

```
let v = arange(5)       # [0, 1, 2, 3, 4]
let s = sum(v)          # 10.0
let m = mean(v)         # 2.0
let mx = max_val(v)     # 4.0
let mn = min_val(v)     # 0.0
```

---

## 15. ML/DS Features

### Automatic differentiation (`grad()`)

`grad(f, x)` computes the derivative of `f` at point `x`. Works with any callable.

```dsl
let f = fn(x) -> x * x * x
show(grad(f, 2.0))   # 12.0 (d/dx x^3 = 3x^2, at x=2: 12)

# Multi-step gradient descent
let loss = fn(w) -> (w - 4.0) * (w - 4.0)
let mut w = 0.0
let mut i = 0
while i < 30 {
    w = w - 0.1 * grad(loss, w)
    i = i + 1
}
show(w)   # ≈ 4.0
```

Scalar autodiff uses Wengert tape (reverse-mode). Tensor autodiff uses central finite differences.

### Higher-order derivatives

`grad()` calls can be nested to compute second and higher derivatives:

```dsl
# Second derivative: d²(x³)/dx² = 6x
let f = fn(x) -> x * x * x
show(grad(fn(x) -> grad(f, x), 2.0))   # 12.0  (6 * 2)

# d²(x²)/dx² = 2  (constant)
show(grad(fn(x) -> grad(fn(y) -> y * y, x), 99.0))   # ≈ 2.0

# Newton's method uses first and second derivatives
let f2      = fn(x) -> x * x - 2.0           # root at √2
let mut x   = 1.0
let mut i   = 0
while i < 10 {
    let fx   = grad(f2, x)                    # f'(x)
    let fxx  = grad(fn(z) -> grad(f2, z), x) # f''(x)
    x = x - fx / fxx
    i = i + 1
}
show(x)   # ≈ 1.4142
```

Each nesting level uses central finite differences to compute the local derivative of the inner grad, then records it as a `GradNode` on the outer tape so the outer backward pass chains correctly.

### File I/O (`core.data`)

```dsl
import "core.data"

let data = read_csv("students.csv")
show(df_shape(data))               # [100, 4]
show(df_column(data, "score"))     # [92.0, 78.5, ...]
write_json(data, "out.json")
```

### Visualization (`core.plot`)

```dsl
import "core.plot"

plot_line([1.0, 4.0, 9.0, 16.0], "Squares")
plot_save("squares.html")   # self-contained HTML+SVG
plot_show()                 # open in browser
```

### Function annotations

Annotations are placed immediately before a `fn` declaration:

```dsl
# @gpu — mark function as a GPU kernel
# Currently executes on CPU with a warning; NVPTX PTX emission coming in v0.7.0
@gpu
fn kernel(data: tensor[float, N]) -> tensor[float, N] {
    return data * 2.0
}

# @simd — hint: auto-vectorize loops in this function
# LLVM emits vectorize-loops = "true" function attribute
@simd
fn scale(v: tensor[float, N]) -> tensor[float, N] {
    return v * 3.14
}

# @simd(width=N) — preferred SIMD register width hint
@simd(width=8)
fn fast_add(a: tensor[float, N], b: tensor[float, N]) -> tensor[float, N] {
    return a + b
}
```

**Annotation semantics:**

| Annotation | Interpreter | LLVM codegen |
|---|---|---|
| `@gpu` | Runs on CPU; prints a warning to output | Adds `dsl-gpu-kernel = "true"` function attribute |
| `@simd` | No-op (hint only) | Adds `vectorize-loops = "true"` + `hot` attributes |
| `@simd(width=N)` | No-op (hint only) | Adds `vectorize-loops = "true"` + `prefer-vector-width = "N"` attributes |

Unknown annotations (e.g., `@foo`) produce a semantic error at compile time.

---

### Doc comments (`##`)

Doc comments are written with `##` (double hash) and must appear **immediately before** a `fn`, `struct`, or `enum` declaration. Multiple consecutive `##` lines form a multi-line doc comment.

```dsl
## Computes the sigmoid of x.
## Returns a value in (0, 1).
fn sigmoid(x: float) -> float {
    return 1.0 / (1.0 + exp(-x))
}

## A 2D point with floating-point coordinates.
struct Point {
    x: float,
    y: float,
}

## Represents a computation result.
enum Status {
    Ok,
    Err(int),
}
```

Doc comments are attached to the AST node and are accessible to the `--doc` tool. They do NOT affect program execution.

**Generating documentation:**

```bash
dsl-lang --doc script.dsl            # Markdown to stdout
dsl-lang --doc script.dsl --html     # HTML to stdout
dsl-lang --doc script.dsl -o out.md  # Markdown to file
dsl-lang --doc script.dsl --html -o out.html  # HTML to file
```

---

## Appendix: Grammar Summary (EBNF-like)

```
program     = item*
item        = fn_decl | struct_decl | enum_decl | trait_decl | impl_block | import_stmt | stmt
import_stmt = "import" STRING

fn_decl     = doc_comment* annotation* "fn" IDENT "(" params? ")" ("->" type)? block
annotation  = "@" IDENT ("(" IDENT "=" INTEGER ")")?
doc_comment = "##" REST_OF_LINE
struct_decl = doc_comment* "struct" IDENT "{" (field ("," field)*)? "}"
enum_decl   = doc_comment* "enum" IDENT "{" (variant ("," variant)*)? "}"
trait_decl  = "trait" IDENT "{" fn_decl* "}"
impl_block  = "impl" IDENT ("for" IDENT)? "{" fn_decl* "}"

stmt        = let_stmt | return_stmt | while_stmt | for_stmt | break | continue | expr_stmt
let_stmt    = "let" "mut"? IDENT (":" type)? "=" expr ";"?
return_stmt = "return" expr? ";"?
while_stmt  = "while" expr block
for_stmt    = "for" IDENT "in" expr block
expr_stmt   = expr ";"?

expr        = assignment
assignment  = pipeline ("=" assignment)?
pipeline    = or ("|>" or)*
or          = and ("or" and)*
and         = equality (("and" | "&&") equality)*
equality    = comparison (("==" | "!=") comparison)*
comparison  = additive (("<" | "<=" | ">" | ">=") additive)*
additive    = mult (("+" | "-") mult)*
mult        = unary (("*" | "/" | "%") unary)*
unary       = ("-" | "!" | "not") unary | postfix
postfix     = primary (call | index | field)*
call        = "(" args? ")"
index       = "[" expr "]"
field       = "." IDENT ("(" args? ")")?

primary     = INT | FLOAT | STRING | INTERP_STRING | TRIPLE_STRING
            | "true" | "false"
            | IDENT ("::" IDENT ("(" args? ")")? | struct_lit)?
            | "(" expr ")"
            | "[" (expr ("," expr)*)? "]"
            | if_expr | match_expr | block | lambda

postfix     = primary (call | index | field_access | "?")*
call        = "(" (positional_args | named_args) ")"
positional_args = expr ("," expr)*
named_args  = IDENT "=" expr ("," IDENT "=" expr)*

block       = "{" stmt* "}"
if_expr     = "if" expr block ("else" (if_expr | block))?
match_expr  = "match" expr "{" (arm ("," arm)*)? "}"
arm         = pattern "->" expr
lambda      = "fn" "(" params? ")" ("->" expr | block)
```

---

## 16. String Interpolation (v1.2.0)

Embed any expression directly inside a string literal using `{expr}`:

```
let name = "Alice"
let age  = 30
let msg  = "Hello {name}, you are {age} years old!"
show(msg)   # Hello Alice, you are 30 years old!
```

**Rules:**
- Any DSL expression can appear inside `{…}`, including arithmetic and function calls
- Multiple placeholders are allowed: `"{x} + {y} = {x + y}"`
- To include a literal `{` or `}`, escape it: `"\{not interpolated\}"`
- No interpolation inside triple-quoted strings `"""..."""`

**Triple-quoted strings** preserve newlines and avoid escape sequences:

```
let sql = """
    SELECT *
    FROM users
    WHERE age > 18
"""
```

---

## 17. The `?` Operator (v1.2.0)

The postfix `?` operator provides ergonomic error propagation for `Result` and `Option` values.

```
# Unwrap Ok(v) → v; propagate Err upward
fn parse_and_double(s: string) -> int {
    let n = to_int(s)?   # propagates Err if to_int fails
    return n * 2
}
```

**Semantics:**
- `Ok(v)?` → evaluates to `v`
- `Some(v)?` → evaluates to `v`
- `Err(e)?` → immediately propagates the error out of the enclosing function
- `None?` → immediately propagates `None` out of the enclosing function
- Any other value → passes through unchanged (identity)

---

## 18. `panic`, `assert`, `assert_eq` Builtins (v1.2.0)

### `panic(message)`

Immediately terminates execution with an error:

```
fn divide(a, b) {
    if b == 0 { panic("division by zero") }
    return a / b
}
```

### `assert(condition)` / `assert(condition, message)`

Raises a runtime error if `condition` is not `true`:

```
assert(x > 0)
assert(x > 0, "x must be positive")
```

### `assert_eq(a, b)` / `assert_eq(a, b, message)`

Raises a runtime error if `a != b`:

```
assert_eq(factorial(5), 120)
assert_eq(result, expected, "test failed")
```

---

## 19. Named Function Arguments (v1.2.0)

Arguments can be passed by name, in any order:

```
fn connect(host, port, timeout) {
    # ...
}

# Positional (declaration order)
connect("localhost", 8080, 30)

# Named (any order — clearer at call site)
connect(timeout=30, host="localhost", port=8080)
```

**Restrictions:**
- Positional and named arguments cannot be mixed in the same call
- All parameter names must be provided when using named-argument style
- Named argument order at the call site does not matter; the interpreter reorders to match declaration order
