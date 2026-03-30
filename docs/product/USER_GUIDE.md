# DSL-Lang User Guide

**Version:** 1.6.0
**Last updated:** 2026-03-30

---

## Table of Contents

1. [Introduction](#1-introduction)
2. [Language Basics](#2-language-basics)
3. [Variables and Data Types](#3-variables-and-data-types)
4. [Operators](#4-operators)
5. [Functions](#5-functions)
6. [Control Flow](#6-control-flow)
7. [Arrays](#7-arrays)
8. [Pattern Matching](#8-pattern-matching)
9. [Structs and Enums](#9-structs-and-enums)
10. [Traits and Implementations](#10-traits-and-implementations)
11. [Pipeline Operator](#11-pipeline-operator)
12. [Builtin Functions](#12-builtin-functions)
13. [Type System](#13-type-system)
14. [Compiling to Native Binaries](#14-compiling-to-native-binaries)
15. [Error Handling](#15-error-handling)
16. [Best Practices](#16-best-practices)
17. [Appendix: Reserved Keywords](#17-appendix-reserved-keywords)

---

## 1. Introduction

DSL-Lang is a statically-typed, multi-paradigm programming language designed for Data Science and Machine Learning workflows. It provides:

- **Readable syntax** familiar to Python and R users
- **Functional programming** features (closures, pipelines, pattern matching) for data transformation
- **Type safety** with full inference — you get safety without verbosity
- **Native performance** via LLVM compilation (in development)

### Design philosophy

1. **Data first.** Every design decision prioritizes data manipulation workflows.
2. **Safe by default.** Variables are immutable unless explicitly marked `mut`.
3. **Minimal ceremony.** No semicolons required, no main function needed, type annotations optional.
4. **Expressive.** `if`, `match`, and blocks are expressions that return values.

---

## 2. Language Basics

### Comments

```dsl
# Single-line comments start with #
# There are no multi-line comments yet

let x = 42  # Inline comments work too
```

### Semicolons

Semicolons are **optional**. Use them to put multiple statements on one line:

```dsl
let x = 1; let y = 2; let z = x + y
```

### Program structure

A DSL-Lang program is a sequence of top-level items and statements. There is no required `main` function — statements execute in order:

```dsl
# This is a complete, valid program
show("Hello, World!")
```

### File extension

DSL-Lang source files use the `.dsl` extension.

---

## 3. Variables and Data Types

### 3.1 Immutable variables (default)

```dsl
let name = "Alice"
let pi = 3.14159
let active = true
```

Attempting to reassign an immutable variable produces a compile-time error:

```dsl
let x = 1
x = 2   # Error: cannot assign to immutable variable 'x' (use 'let mut')
```

### 3.2 Mutable variables

```dsl
let mut counter = 0
counter = counter + 1   # OK
counter = counter + 1   # OK
show(counter)            # 2
```

### 3.3 Data types

| Type | Examples | Description |
|---|---|---|
| `int` | `42`, `-7`, `0` | 64-bit signed integer |
| `float` | `3.14`, `0.5`, `-2.7` | 64-bit floating point (IEEE 754) |
| `bool` | `true`, `false` | Boolean |
| `string` | `"hello"`, `"line\n"` | UTF-8 string |
| `array` | `[1, 2, 3]` | Ordered collection of values |
| `function` | `fn(x) -> x * 2` | First-class function value |
| `unit` | `()` | Absence of a meaningful value |

### 3.4 Type annotations (optional)

Type annotations can be added after a colon, but are never required:

```dsl
let x: int = 42
let name: string = "hello"
let scores: [float] = [9.5, 8.2, 7.8]
```

The type inference engine (in development) will infer types automatically.

### 3.5 Type conversions

```dsl
to_int(3.14)        # 3
to_int("42")        # 42
to_float(42)        # 42.0
to_float("3.14")    # 3.14
to_string(42)       # "42"
to_string(true)     # "true"
```

### 3.6 Type checking at runtime

```dsl
type_of(42)          # "int"
type_of(3.14)        # "float"
type_of("hello")     # "string"
type_of(true)        # "bool"
type_of([1, 2])      # "array"
```

---

## 4. Operators

### 4.1 Arithmetic

| Operator | Meaning | Example | Result |
|---|---|---|---|
| `+` | Addition | `3 + 4` | `7` |
| `-` | Subtraction | `10 - 3` | `7` |
| `*` | Multiplication | `3 * 4` | `12` |
| `/` | Division | `10 / 3` | `3` (integer) |
| `%` | Modulo | `10 % 3` | `1` |

**Type promotion:** When mixing `int` and `float`, the integer is automatically promoted:

```dsl
2 + 3.5     # 5.5 (float)
3 * 2.0     # 6.0 (float)
```

### 4.2 Comparison

| Operator | Meaning |
|---|---|
| `==` | Equal |
| `!=` | Not equal |
| `<` | Less than |
| `<=` | Less than or equal |
| `>` | Greater than |
| `>=` | Greater than or equal |

### 4.3 Logical

| Operator | Meaning |
|---|---|
| `and` / `&&` | Logical AND |
| `or` | Logical OR |
| `not` / `!` | Logical NOT |

### 4.4 String and array

```dsl
"hello" + " world"    # "hello world" (concatenation)
[1, 2] + [3, 4]       # [1, 2, 3, 4] (concatenation)
```

### 4.5 Operator precedence (highest to lowest)

1. Postfix: function call `()`, index `[]`, field access `.`
2. Unary: `-x`, `!x`, `not x`
3. Multiplicative: `*`, `/`, `%`
4. Additive: `+`, `-`
5. Comparison: `<`, `<=`, `>`, `>=`
6. Equality: `==`, `!=`
7. Logical AND: `and`, `&&`
8. Logical OR: `or`
9. Pipeline: `|>`
10. Assignment: `=`

---

## 5. Functions

### 5.1 Defining functions

```dsl
fn greet(name) {
    show("Hello,", name)
}

fn add(a, b) {
    return a + b
}
```

### 5.2 Return values

The `return` keyword exits the function with a value. The last expression in a block is also implicitly the return value (when no explicit `return` is used):

```dsl
fn double(x) {
    return x * 2
}

show(double(5))    # 10
```

### 5.3 Recursion

Functions can call themselves:

```dsl
fn factorial(n) {
    if n <= 1 { return 1 }
    return n * factorial(n - 1)
}

show(factorial(10))    # 3628800
```

### 5.4 First-class functions

Functions are values — they can be assigned to variables, passed as arguments, and returned from other functions:

```dsl
let op = fn(x) -> x * 2
show(op(5))    # 10

fn apply(f, x) {
    return f(x)
}
show(apply(op, 3))    # 6
```

### 5.5 Closures

Functions capture variables from their enclosing scope:

```dsl
fn make_multiplier(factor) {
    return fn(x) -> x * factor
}

let triple = make_multiplier(3)
show(triple(5))     # 15
show(triple(10))    # 30
```

### 5.6 Lambda syntax

Two forms are available:

```dsl
# Expression body (single expression)
fn(x, y) -> x + y

# Block body (multiple statements)
fn(x, y) {
    let sum = x + y
    return sum * 2
}
```

### 5.7 Nested functions

Functions defined inside other functions are closures that capture the enclosing scope:

```dsl
fn process(data) {
    fn transform(x) {
        return x * data    # captures 'data' from outer scope
    }
    return transform(10)
}
```

---

## 6. Control Flow

### 6.1 If/else expressions

`if` is an **expression** — it returns a value:

```dsl
let category = if score >= 90 {
    "excellent"
} else if score >= 70 {
    "good"
} else {
    "needs improvement"
}
```

As a statement (when you don't need the return value):

```dsl
if temperature > 100 {
    show("Warning: overheating!")
}
```

### 6.2 While loops

```dsl
let mut sum = 0
let mut i = 1
while i <= 100 {
    sum = sum + i
    i = i + 1
}
show("Sum 1..100 =", sum)    # 5050
```

### 6.3 For loops

Iterate over any array:

```dsl
let names = ["Alice", "Bob", "Carol"]
for name in names {
    show("Hello,", name)
}
```

With `range()`:

```dsl
# range(n): 0 to n-1
for i in range(5) {
    show(i)    # 0, 1, 2, 3, 4
}

# range(start, end): start to end-1
for i in range(10, 15) {
    show(i)    # 10, 11, 12, 13, 14
}
```

### 6.4 Break and continue

```dsl
# break — exit the loop immediately
let mut i = 0
while true {
    if i >= 5 { break }
    show(i)
    i = i + 1
}

# continue — skip to next iteration
for i in range(10) {
    if i % 2 == 0 { continue }
    show(i)    # prints odd numbers only
}
```

---

## 7. Arrays

### 7.1 Creating arrays

```dsl
let empty = []
let numbers = [1, 2, 3, 4, 5]
let mixed = [1, "two", true]     # arrays can hold mixed types
let nested = [[1, 2], [3, 4]]    # arrays of arrays
```

### 7.2 Accessing elements

```dsl
let arr = [10, 20, 30, 40, 50]
show(arr[0])    # 10 (zero-indexed)
show(arr[4])    # 50
```

### 7.3 Array operations

```dsl
let a = [1, 2, 3]

len(a)           # 3 — length
push(a, 4)       # [1, 2, 3, 4] — returns new array; also mutates `a` if it is a named variable
a + [4, 5]       # [1, 2, 3, 4, 5] — concatenation
```

### 7.4 Iterating

```dsl
let data = [10, 20, 30]
let mut total = 0
for val in data {
    total = total + val
}
show("Total:", total)    # 60
```

### 7.5 Modifying arrays

Arrays can be modified through index assignment on mutable variables:

```dsl
let mut scores = [85, 92, 78]
scores[1] = 95
show(scores)    # [85, 95, 78]
```

---

## 8. Pattern Matching

Pattern matching provides a concise way to branch on values:

```dsl
let result = match status_code {
    200 -> "OK",
    404 -> "Not Found",
    500 -> "Server Error",
    code -> "Unknown: " + to_string(code),    # bind to variable
    _ -> "Fallback",                            # wildcard
}
```

### 8.1 Matching on different types

```dsl
# Integers
match count {
    0 -> "none",
    1 -> "one",
    _ -> "many",
}

# Strings
match command {
    "quit" -> show("Goodbye!"),
    "help" -> show("Available commands: quit, help"),
    cmd -> show("Unknown command:", cmd),
}

# Booleans
match is_valid {
    true -> process(data),
    false -> show("Invalid data"),
}
```

### 8.2 Syntax notes

- Arms use `->` (not `=>`)
- Arms are separated by commas
- `_` is the wildcard pattern (matches anything, binds nothing)
- A bare identifier (like `code` or `cmd`) matches anything and binds the value to that name

---

## 9. Structs and Enums

### 9.1 Defining structs

Define named data structures with typed fields:

```dsl
struct Point {
    x: float,
    y: float
}

struct User {
    name: string,
    email: string,
    age: int
}
```

### 9.2 Creating struct instances

Instantiate a struct by providing values for all fields:

```dsl
let p = Point { x: 1.0, y: 2.0 }
let user = User { name: "Alice", email: "alice@example.com", age: 30 }
```

All fields must be provided at instantiation time.

### 9.3 Accessing fields

Use dot notation to access fields:

```dsl
show(p.x)          # 1.0
show(p.y)          # 2.0
show(user.name)    # Alice
show(user.age)     # 30
```

### 9.4 Methods on structs

Define methods using `impl` blocks. Methods take `self` as their first parameter to access the struct instance:

```dsl
struct Rect {
    w: float,
    h: float
}

impl Rect {
    fn area(self) {
        return self.w * self.h
    }

    fn perimeter(self) {
        return 2.0 * (self.w + self.h)
    }

    fn is_square(self) {
        return self.w == self.h
    }
}

let r = Rect { w: 5.0, h: 3.0 }
show(r.area())        # 15.0
show(r.perimeter())   # 16.0
show(r.is_square())   # false
```

Inside a method body, `self` refers to the struct instance the method was called on. Use `self.field` to access any field.

### 9.5 Enums (Algebraic Data Types)

Define types with multiple variants:

```dsl
enum Color {
    Red,
    Green,
    Blue,
    Custom(int, int, int)
}
```

#### Creating enum variants

```dsl
let c = Color::Custom(255, 128, 0)
let r = Color::Red                    # unit variant

show(c)    # Custom(255, 128, 0)
show(r)    # Red
```

#### Pattern matching on enums

```dsl
match color {
    Color::Red -> show("Red!"),
    Color::Green -> show("Green!"),
    Color::Blue -> show("Blue!"),
    Color::Custom(r, g, b) -> show("Custom:", r, g, b),
}
```

### 9.6 Option and Result

DSL-Lang provides built-in `Option` and `Result` types for safe value handling:

```dsl
# Option — represents a value that may or may not exist
let some_val = Option::Some(42)
let none_val = Option::None

# Check and extract
show(is_some(some_val))    # true
show(is_some(none_val))    # false
show(unwrap(some_val))     # 42

# Pattern matching
match some_val {
    Some(x) -> show("Got:", x),
    None -> show("Nothing"),
}
```

```dsl
# Result — represents success or failure
let ok_val = Result::Ok(100)
let err_val = Result::Err("not found")

show(is_ok(ok_val))     # true
show(is_ok(err_val))    # false
show(unwrap(ok_val))    # 100

match err_val {
    Ok(x) -> show("Success:", x),
    Err(e) -> show("Error:", e),
}
```

### 9.7 Operator Overloading

Structs can overload operators by defining specially-named methods:

```dsl
struct Vec2 { x: float, y: float }

impl Vec2 {
    fn __add__(self, other) {
        return Vec2 { x: self.x + other.x, y: self.y + other.y }
    }
    fn __sub__(self, other) {
        return Vec2 { x: self.x - other.x, y: self.y - other.y }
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
show(a + b)      # Vec2 { x: 4.0, y: 6.0 }
show(-a)         # Vec2 { x: -1.0, y: -2.0 }
show(a == a)     # true
```

Supported operator methods:

| Operator | Method |
|---|---|
| `+` | `__add__` |
| `-` | `__sub__` |
| `*` | `__mul__` |
| `/` | `__div__` |
| `%` | `__mod__` |
| `-x` | `__neg__` |
| `not x` | `__not__` |
| `==` | `__eq__` |
| `<` | `__lt__` |

---

## 10. Traits and Implementations

### 10.1 Defining traits

Traits define shared behavior (similar to interfaces):

```dsl
trait Printable {
    fn display(self) {
        show("(default)")
    }
}

trait Numeric {
    fn zero(self) { return 0 }
    fn add(self, other) { return 0 }
}
```

### 10.2 Implementing traits

```dsl
impl Printable for Point {
    fn display(self) {
        show("Point at", self.x, self.y)
    }
}

impl Point {
    fn distance_from_origin(self) {
        return self.x + self.y    # simplified
    }
}

let p = Point { x: 3.0, y: 4.0 }
show(p.distance_from_origin())    # 7.0
```

---

## 11. Pipeline Operator

The pipeline operator `|>` passes the left-hand value as the first argument to the right-hand function. This enables readable, left-to-right data transformations:

```dsl
fn double(x) { return x * 2 }
fn add_one(x) { return x + 1 }
fn negate(x) { return -x }

# Without pipeline (nested calls, reads inside-out)
let result = negate(add_one(double(5)))

# With pipeline (reads left-to-right)
let result = 5 |> double |> add_one |> negate
# Step by step: 5 -> 10 -> 11 -> -11

show(result)    # -11
```

### Data processing example

```dsl
fn filter_positive(arr) {
    let mut result = []
    for x in arr {
        if x > 0 { result = push(result, x) }
    }
    return result
}

fn sum_array(arr) {
    let mut total = 0
    for x in arr { total = total + x }
    return total
}

let data = [-3, 5, -1, 8, 2, -4, 7]
let result = data |> filter_positive |> sum_array
show("Sum of positives:", result)    # 22
```

---

## 12. Builtin Functions

### Output

| Function | Description | Example |
|---|---|---|
| `show(args...)` | Print values to stdout, space-separated, with newline | `show("x =", 42)` |

### Array and string

| Function | Description | Example | Result |
|---|---|---|---|
| `len(x)` | Length of array or string | `len([1,2,3])` | `3` |
| `push(arr, val)` | Return new array with val appended | `push([1,2], 3)` | `[1,2,3]` |
| `range(n)` | Array from 0 to n-1 | `range(4)` | `[0,1,2,3]` |
| `range(a, b)` | Array from a to b-1 | `range(2,5)` | `[2,3,4]` |

### Type operations

| Function | Description | Example | Result |
|---|---|---|---|
| `type_of(x)` | Type name as string | `type_of(42)` | `"int"` |
| `to_string(x)` | Convert to string | `to_string(3.14)` | `"3.14"` |
| `to_int(x)` | Convert to integer | `to_int("42")` | `42` |
| `to_float(x)` | Convert to float | `to_float(42)` | `42.0` |
| `input()` | Read line from stdin | `input()` | `"hello"` |
| `input(prompt)` | Print prompt, read line | `input("Name: ")` | `"Alice"` |
| `map(arr, fn)` | Transform each element | `map([1,2,3], fn(x) -> x * 2)` | `[2,4,6]` |
| `filter(arr, fn)` | Keep elements where fn returns true | `filter([1,2,3,4], fn(x) -> x > 2)` | `[3,4]` |
| `reduce(arr, init, fn)` | Fold array to single value | `reduce([1,2,3], 0, fn(a,b) -> a+b)` | `6` |
| `unwrap(val)` | Extract inner value from Some/Ok | `unwrap(Option::Some(5))` | `5` |
| `is_some(val)` | True if Option is Some | `is_some(Option::None)` | `false` |
| `is_ok(val)` | True if Result is Ok | `is_ok(Result::Ok(1))` | `true` |

### Higher-order builtins

`map`, `filter`, and `reduce` are higher-order functions that take an array and a function:

```dsl
# map: transform each element
let doubled = map([1, 2, 3, 4], fn(x) -> x * 2)
show(doubled)    # [2, 4, 6, 8]

# filter: keep elements matching a condition
let evens = filter([1, 2, 3, 4, 5, 6], fn(x) -> x % 2 == 0)
show(evens)      # [2, 4, 6]

# reduce: fold to a single value
let sum = reduce([1, 2, 3, 4, 5], 0, fn(acc, x) -> acc + x)
show(sum)        # 15

let product = reduce([1, 2, 3, 4, 5], 1, fn(acc, x) -> acc * x)
show(product)    # 120
```

These work naturally with the pipeline operator for data transformation chains:

```dsl
let result = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]
    |> filter(fn(x) -> x % 2 == 0)
    |> map(fn(x) -> x * x)
    |> reduce(0, fn(acc, x) -> acc + x)
show(result)    # 220  (4 + 16 + 36 + 64 + 100)
```

---

## 13. Type System

DSL-Lang uses **Hindley-Milner type inference** — you rarely need to write type annotations, but the compiler still catches type errors at compile time.

### Automatic type inference

The compiler figures out types from how values are used:

```dsl
let x = 42              # inferred as int
let y = 3.14            # inferred as float
let name = "Alice"      # inferred as string
let arr = [1, 2, 3]     # inferred as [int]
```

### Optional type annotations

You can add annotations when you want to be explicit:

```dsl
let x: int = 42
let pi: float = 3.14159
fn add(a: int, b: int) -> int {
    return a + b
}
```

If the annotation doesn't match the inferred type, you get a compile-time error.

### Let-polymorphism

Generic functions work at multiple types without explicit generics:

```dsl
fn id(x) { return x }
let a = id(42)        # id used as int -> int
let b = id("hello")   # id used as string -> string
```

### Numeric promotion

Mixing `int` and `float` in arithmetic automatically produces `float`:

```dsl
let result = 1 + 2.5   # float (3.5)
```

### Tensor shape types

Tensors carry their element type and dimensions, enabling compile-time shape checking:

```dsl
# tensor[float, 3, 4] — a 3×4 matrix of floats
# Shape mismatches (e.g., 3×4 + 3×5) are caught at compile time
fn matmul(a: tensor[float, M, N], b: tensor[float, N, K]) -> tensor[float, M, K] {
    ...
}
```

### Common type errors

```dsl
# Branch type mismatch
if true { 1 } else { "hello" }
# Type error: if/else branch type mismatch: cannot unify int with string

# Invalid operation
true + 1
# Type error: cannot apply Add to bool and int

# Wrong condition type
if 42 { show("oops") }
# Type error: if condition: cannot unify bool with int
```

---

## 14. Compiling to Native Binaries

DSL-Lang can compile programs to native machine code via LLVM, producing standalone executables that run ~900x faster than interpreted execution.

### 14.1 Prerequisites

Install LLVM 18 and set `LLVM_SYS_180_PREFIX` for your platform:

```bash
# macOS — Apple Silicon
brew install llvm@18
export LLVM_SYS_180_PREFIX=/opt/homebrew/opt/llvm@18
export LIBRARY_PATH=/opt/homebrew/lib

# macOS — Intel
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

### 14.2 Compiling a program

```bash
# Compile to a native binary (default output name: "output")
dsl-lang --compile script.dsl

# Compile with a custom output name
dsl-lang --compile script.dsl myprogram

# Run the compiled binary
./myprogram
```

The compiled binary is a standalone native executable (~33KB for ARM64) with no runtime dependencies. A built-in garbage collector is included automatically — all heap-allocated memory (strings, arrays) is managed by a conservative mark-and-sweep GC, so you never need to worry about memory leaks.

### 14.3 Debug builds (DWARF debug info)

Compile with the `-g` flag to embed DWARF debug information in the binary. This enables source-level debugging with lldb or gdb:

```bash
# Compile with debug info
dsl-lang --compile script.dsl output -g

# Start a debugger session
lldb ./output

# Set a breakpoint by file and line
(lldb) b script.dsl:3
Breakpoint 1: where = output`add + 8 at script.dsl:3:14

# Run and inspect
(lldb) run
(lldb) bt     # print stack trace with source locations
```

When `-g` is given:
- DWARF 5 debug sections are embedded in the binary
- Every source line has a corresponding debug location
- Each function has a `DISubprogram` entry so the debugger knows function boundaries
- IR optimizations (`-O3`) are disabled to keep line info accurate
- The linker is invoked with `-g` to preserve DWARF sections

Debug builds are larger and slower than release builds. For production use, compile without `-g`.

### 14.4 Inspecting LLVM IR

You can view the intermediate LLVM IR that the compiler generates:

```bash
dsl-lang --emit-ir script.dsl
```

This prints the LLVM IR to stdout, which is useful for debugging or understanding the compilation output.

### 14.5 What can be compiled

The LLVM compiler currently supports a core subset of the language:

- Int, float, and bool values
- All arithmetic operators (`+`, `-`, `*`, `/`, `%`)
- All comparison and boolean operators
- Variables (`let`, `let mut`) and assignment
- If/else expressions
- While loops with break/continue
- For loops (`for x in range(n)` and `for x in array`)
- Functions (including recursion)
- `show()` builtin for output
- Strings: variables, concatenation (`+`), equality/inequality (`==`, `!=`), indexing (`s[i]`), `len()`
- Arrays: literals (`[1, 2, 3]`), indexing, concatenation (`+`), `len()`, `show()`, iteration
- Pipeline operator (`a |> f`)
- Match expressions on int, bool, and string literals with wildcard (`_`) and variable binding
- Lambda expressions (non-capturing): `fn(x) { x * 2 }`, function pointers, indirect calls
- Capturing closures: lambdas referencing variables from enclosing scopes, functions returning closures
- Pipeline with lambdas: `5 |> fn(x) { x * 2 }`
- Structs: declaration, instantiation (`Point { x: 3, y: 4 }`), field access (`p.x`) — integer fields only
- Struct methods via impl blocks: `p.area()` compiles to `StructName__method` LLVM functions with `self` passed by value
- Enums/ADTs: tagged union representation, constructor patterns in match expressions, custom enums with variants
- Built-in `Option` (Some/None) and `Result` (Ok/Err) in compiled mode
- Numeric promotion (int + float produces float)
- `to_int()` and `to_float()` conversions

### 14.6 Example: compiled vs interpreted

```dsl
# fibonacci.dsl
fn fib(n) {
    if n <= 1 { return n }
    return fib(n - 1) + fib(n - 2)
}
show(fib(35))
```

```bash
# Interpreted (~seconds)
dsl-lang fibonacci.dsl

# Compiled (~milliseconds)
dsl-lang --compile fibonacci.dsl fib
./fib
```

### 14.7 Limitations

Most language features are supported in compiled mode, including capturing closures (with snapshot semantics), non-capturing lambdas, structs (declaration, instantiation, field access, methods via impl blocks), and enums/ADTs (construction, pattern matching, Option, Result). Features not yet in compiled mode include operator overloading, trait dispatch, and module imports. Programs using those features should be run with the interpreter.

---

## 15. Error Handling

### Compile-time errors (semantic analysis)

DSL-Lang catches many errors before your program runs:

```dsl
# Undefined variable (with "Did you mean?" suggestions)
let counter = 0
show(conter)
# Error at 2:6: undefined variable 'conter'. Did you mean 'counter'?

# Undefined function (with suggestions)
fn calculate(x) { return x * 2 }
calculat(5)
# Error at 2:1: undefined function 'calculat'. Did you mean 'calculate'?

# Immutable assignment
let y = 1
y = 2
# Error at 2:3: cannot assign to immutable variable 'y' (use 'let mut')

# Wrong number of arguments (with too few/too many hints)
fn add(a, b) { return a + b }
add(1)
# Error at 2:1: 'add' expects 2 arguments, got 1 (too few arguments)

# Break outside loop
break
# Error at 1:1: 'break' outside of loop
```

### Runtime errors

Some errors can only be detected at runtime:

```dsl
# Division by zero
let x = 1 / 0
# Runtime error: division by zero

# Index out of bounds
let arr = [1, 2, 3]
show(arr[5])
# Runtime error: index 5 out of bounds (len 3)

# Type mismatch in operations
let x = "hello" * 3
# Runtime error: unsupported operation Mul on string and int
```

---

## 16. Best Practices

### 16.1 Prefer immutability

Use `let` by default. Only use `let mut` when you actually need to reassign:

```dsl
# Good
let total = a + b + c

# Only when necessary
let mut sum = 0
for x in data { sum = sum + x }
```

### 16.2 Use pipelines for data transformation

```dsl
# Good — reads left to right
let result = raw_data |> clean |> transform |> analyze

# Less readable — nested calls
let result = analyze(transform(clean(raw_data)))
```

### 16.3 Use pattern matching instead of if chains

```dsl
# Good
let label = match code {
    200 -> "OK",
    404 -> "Not Found",
    _ -> "Error",
}

# Less readable
let label = if code == 200 { "OK" }
    else if code == 404 { "Not Found" }
    else { "Error" }
```

### 16.4 Name functions clearly

```dsl
# Good — describes what it does
fn calculate_average(values) { ... }
fn filter_outliers(data, threshold) { ... }

# Avoid — too generic
fn process(x) { ... }
fn do_stuff(d) { ... }
```

---

## 16b. Tensors (N-Dimensional Arrays)

DSL-Lang provides native tensor support for numeric N-dimensional arrays, stored in row-major flat format.

### Creating tensors

```
# Construction from shape
let zeros_v = zeros([3])          # [0.0, 0.0, 0.0]
let ones_m  = ones([2, 3])        # 2×3 matrix of 1s
let I       = eye(4)              # 4×4 identity matrix

# Sequences
let v = arange(5)                 # [0.0, 1.0, 2.0, 3.0, 4.0]
let x = linspace(0.0, 1.0, 100)  # 100 values from 0 to 1

# From array
fn make_data() {
    let data = zeros([6])
    reshape(data, [2, 3])
}
```

### Type annotations

```
let t: tensor[float, 3, 4] = zeros([3, 4])
```

### Shape operations

```
let s = tensor_shape(zeros([3, 4]))  # [3, 4]
let r = reshape(arange(6), [2, 3])  # shape [2, 3]
let f = flatten(r)                   # shape [6]
let tr = transpose(zeros([3, 4]))    # shape [4, 3]
```

### Indexing

```
let v = arange(5)
let x = v[2]          # 2.0 (float)

let m = reshape(arange(6), [2, 3])
let row = m[0]        # tensor([0.0, 1.0, 2.0])  — shape [3]
```

### Arithmetic

```
let a = ones([3])
let b = arange(3)

let c = a + b         # element-wise: [1.0, 2.0, 3.0]
let d = b * 2.0       # scalar broadcast: [0.0, 2.0, 4.0]
let e = a - b         # [1.0, 0.0, -1.0]

# NumPy-style broadcasting: shapes are right-aligned and padded with 1s
let col  = zeros([3, 1])
let mat  = ones([3, 4])
let out  = col + mat  # shape [3, 4] — col broadcasts across columns

let bias = arange(4)        # shape [4]
let batch = zeros([2, 4])
let result = batch + bias   # shape [2, 4] — bias broadcasts across rows
```

Incompatible shapes (e.g., `zeros([2]) + zeros([3])`) still raise a runtime error.

### Slicing

Extract sub-tensors with `start:stop:step` syntax. Omitting start/stop uses 0 / dim_size. An integer index collapses that axis; a slice range preserves it.

```
let v = arange(6)        # [0, 1, 2, 3, 4, 5]

v[1:4]                   # [1.0, 2.0, 3.0]
v[::2]                   # [0.0, 2.0, 4.0]  — every other element
v[1:5:2]                 # [1.0, 3.0]       — start:stop:step

let m = reshape(arange(6), [2, 3])  # [[0,1,2],[3,4,5]]
m[0:1, :]                # shape [1, 3] — first row (preserved as matrix)
m[:, 1]                  # shape [2]   — second column (axis collapsed)
m[0:2, 0:2]              # shape [2, 2] — top-left sub-matrix
```

### Linear algebra

```
let A = reshape(arange(6), [2, 3])   # 2×3
let B = reshape(arange(6), [3, 2])   # 3×2
let C = matmul(A, B)                 # 2×2

let u = ones([4])
let v2 = arange(4)
let s = dot(u, v2)                   # 0+1+2+3 = 6.0
```

### Reductions

```
let v = arange(5)     # [0, 1, 2, 3, 4]
let s = sum(v)        # 10.0
let m = mean(v)       # 2.0
let mx = max_val(v)   # 4.0
let mn = min_val(v)   # 0.0
```

---

## 17. Appendix: Reserved Keywords

The following words are reserved and cannot be used as variable or function names:

**Control flow:** `if`, `else`, `while`, `for`, `in`, `break`, `continue`, `return`, `match`

**Declarations:** `let`, `mut`, `fn`, `struct`, `enum`, `trait`, `impl`, `type`, `pub`

**Values:** `true`, `false`, `self`

**Logical:** `and`, `or`, `not`

**Modules:** `import`, `as`

**ML/DS (reserved for future use):** `tensor`, `shape`, `grad`

**Planned:** `query`, `where`

---

## 18. Data I/O (`core.data`)

Import with `import "core.data"`. Rows are represented as structs; a dataset is an array of structs.

### Loading files

```dsl
import "core.data"

let csv  = read_csv("students.csv")
let json = read_json("products.json")
let xl   = read_excel("sales.xlsx")
```

### Inspecting data

| Function | Signature | Description |
|---|---|---|
| `df_shape(data)` | `Array -> [int, int]` | Returns `[rows, cols]` |
| `df_head(data, n)` | `(Array, int) -> Array` | First `n` rows |
| `df_column(data, name)` | `(Array, str) -> Array` | Extract one column as array |

```dsl
show(df_shape(csv))          # [100, 4]
show(df_head(csv, 3))        # first 3 rows
let scores = df_column(csv, "score")
show(mean(scores))           # average score
```

### Writing files

```dsl
write_csv(data, "out.csv")
write_json(data, "out.json")
```

---

## 19. Visualization (`core.plot`)

Import with `import "core.plot"`. Charts are built up with one plot call, then saved or shown.

### Chart functions

| Function | Signature | Description |
|---|---|---|
| `plot_line(data, title)` | `(Array, str) -> unit` | Line chart from y-values |
| `plot_bar(labels, vals, title)` | `(Array, Array, str) -> unit` | Bar chart |
| `plot_scatter(xs, ys, title)` | `(Array, Array, str) -> unit` | Scatter plot |
| `plot_hist(data, bins, title)` | `(Array, int, str) -> unit` | Histogram |
| `plot_save(path)` | `str -> unit` | Save current chart as HTML |
| `plot_show()` | `() -> unit` | Open current chart in browser |

### Examples

```dsl
import "core.plot"

# Line chart
plot_line([1.0, 4.0, 9.0, 16.0], "Squares")
plot_save("out.html")

# Bar chart
plot_bar(["A", "B", "C"], [10.0, 25.0, 15.0], "Sales")
plot_save("sales.html")

# Open in browser immediately
plot_line([3.0, 1.0, 4.0, 1.0, 5.0], "Pi digits")
plot_show()
```

Output is a self-contained HTML file with inline SVG — no internet connection required, works offline.

---

## 20. Automatic Differentiation (`grad()`)

`grad(f, x)` computes the derivative of function `f` at point `x`.

- For scalar inputs: uses reverse-mode autodiff (Wengert tape)
- For tensor inputs: uses central finite differences

```dsl
# d/dx (x^2) at x=3 → 6.0
let f = fn(x) -> x * x
show(grad(f, 3.0))

# d/dx (sin(x)) at x=0 → 1.0
show(grad(fn(x) -> sin(x), 0.0))

# Gradient descent
let loss = fn(w) -> (w - 5.0) * (w - 5.0)
let mut w = 0.0
let lr = 0.1
let mut i = 0
while i < 50 {
    w = w - lr * grad(loss, w)
    i = i + 1
}
show(w)   # ≈ 5.0
```

Differentiable operators: `+`, `-`, `*`, `/`, `sin`, `cos`, `exp`, `ln`, `sqrt`, `pow`, lambdas, let-bindings.

---

## 21. Parallelism (`core.parallel`)

Import with `import "core.parallel"`. All operations use OS threads via `std::thread::scope` — no external concurrency library required.

### Functions

| Function | Signature | Description |
|---|---|---|
| `num_threads()` | `() -> int` | Number of available CPU cores |
| `parallel_map(arr, fn)` | `(Array, fn) -> Array` | Apply fn to each element in parallel; preserves order |
| `parallel_reduce(arr, init, fn)` | `(Array, Any, fn) -> Any` | Parallel fold with sequential merge |
| `pfor(arr, fn)` | `(Array, fn) -> unit` | Parallel for-each; execution order is not guaranteed |

### Examples

```dsl
import "core.parallel"

show(num_threads())   # e.g. 8

# parallel_map — same result as map(), but uses all CPU cores
let data = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]
let sq = parallel_map(data, fn(x) -> x * x)
show(sq)    # [1, 4, 9, 16, 25, 36, 49, 64]

# parallel_reduce — parallel sum
let total = parallel_reduce(data, 0.0, fn(acc, x) -> acc + x)
show(total)   # 36.0

# pfor — fire-and-forget side effects
pfor(data, fn(x) -> show(x))
```

### Semantics

- `parallel_map` **preserves output order** — element i of the result always corresponds to element i of the input.
- `parallel_reduce` splits the array into chunks, reduces each chunk independently on a separate thread, then merges chunk accumulators sequentially. For non-associative or non-commutative functions, result may differ from sequential `reduce`.
- `pfor` launches one thread per element. Execution order across elements is unspecified — do not rely on ordering for `pfor`.

---

## 22. String Interpolation (v1.2.0)

Embed expressions directly in string literals with `{expr}` syntax:

```
let name = "Alice"
let score = 95.5
show("Hello {name}! Your score: {score}")
# Hello Alice! Your score: 95.5

# Arithmetic in interpolation
let a = 6; let b = 7
show("The answer is {a * b}")   # The answer is 42

# Function calls
fn greet(n) { "Hi {n}!" }
show(greet("Bob"))   # Hi Bob!
```

Use `\{` and `\}` to include literal braces:

```
show("Template: \{placeholder\}")   # Template: {placeholder}
```

### Triple-quoted strings

For multi-line text, use triple quotes — newlines are literal, no escaping needed:

```
let message = """
Dear {name},

Thank you for using DSL-Lang.
Your account is active.
"""
show(message)
```

---

## 23. Error Handling — `?` Operator (v1.2.0)

The `?` operator propagates errors without explicit `match`:

```
fn safe_divide(a, b) {
    if b == 0 { return Result::Err("division by zero") }
    return Result::Ok(a / b)
}

fn compute(x, y, z) {
    let ab = safe_divide(x, y)?   # returns Err immediately if y==0
    let bc = safe_divide(ab, z)?  # same
    return Result::Ok(bc)
}

let result = compute(100, 5, 4)
show(result)   # Ok(5)
```

**`?` unwrapping rules:**

| Expression value | `expr?` result |
|---|---|
| `Result::Ok(v)` | `v` (unwrapped) |
| `Result::Err(e)` | propagates error upward |
| `Option::Some(v)` | `v` (unwrapped) |
| `Option::None` | propagates `None` upward |
| any other value | passes through unchanged |

---

## 24. Assertions and Panics (v1.2.0)

### `panic(message)`

Immediately terminates execution with an error message. Use for unrecoverable states:

```
fn get_element(arr, i) {
    if i < 0 or i >= len(arr) {
        panic("index {i} out of bounds (len {len(arr)})")
    }
    return arr[i]
}
```

### `assert(condition)` / `assert(condition, message)`

Checks a condition at runtime. Raises an error if false:

```
fn factorial(n) {
    assert(n >= 0, "factorial requires non-negative input")
    if n == 0 { return 1 }
    return n * factorial(n - 1)
}
```

### `assert_eq(a, b)` / `assert_eq(a, b, message)`

Verifies two values are equal. Useful for testing:

```
assert_eq(factorial(5), 120)
assert_eq(factorial(0), 1,  "0! should be 1")

let xs = [1, 2, 3]
assert_eq(len(xs), 3)
```

---

## 25. Named Function Arguments (v1.2.0)

Pass arguments by name for clarity at the call site, regardless of declaration order:

```
fn connect(host, port, timeout) {
    show("Connecting to {host}:{port} (timeout={timeout}s)")
}

# Positional
connect("localhost", 8080, 30)

# Named — clearer intent, order doesn't matter
connect(timeout=30, host="localhost", port=8080)
```

Named arguments are especially useful for functions with many parameters:

```
fn train_model(learning_rate, epochs, batch_size, dropout) {
    show("lr={learning_rate} epochs={epochs} batch={batch_size} drop={dropout}")
}

train_model(
    learning_rate=0.001,
    epochs=100,
    batch_size=32,
    dropout=0.2
)
```

> **Note:** Positional and named arguments cannot be mixed in the same call.

---

## 22. Linear Algebra (`core.linalg` extended — v1.6.0)

Import with `import "core.linalg"`. All operations are pure Rust — no BLAS/LAPACK system dependency required.

### Decompositions

```dsl
import "core.linalg"

# LU decomposition — square matrices
let A = tensor([2.0, 1.0, 4.0, 3.0], [2, 2])
let lu = lu_decomp(A)        # [L, U]
let L = lu[0]
let U = lu[1]

# QR decomposition — rectangular matrices supported
let B = tensor([1.0, 2.0, 3.0, 4.0, 5.0, 6.0], [3, 2])
let qr = qr_decomp(B)        # [Q, R]

# SVD — thin decomposition
let svd_result = svd(B)      # [U, S, Vt]  (S is 1-D tensor of singular values)
```

### Solvers and Properties

```dsl
# Solve Ax = b
let A = tensor([2.0, 1.0, 1.0, 3.0], [2, 2])
let b = tensor([5.0, 10.0])
let x = solve(A, b)          # tensor([1.0, 3.0])

# Determinant and inverse
let d = det(A)
let A_inv = inv(A)

# Norms
let v = tensor([3.0, 4.0])
show(norm(v))                 # 5.0
show(norm_fro(eye(3)))        # sqrt(3)
```

### Eigendecomposition

```dsl
# Symmetric matrices only
let M = tensor([2.0, 1.0, 1.0, 2.0], [2, 2])
let eig = eig_symmetric(M)   # [eigenvalues, eigenvectors]
let vals = eig[0]             # tensor([1.0, 3.0]) (sorted ascending)
```

---

## 23. Signal Processing (`core.signal` — v1.6.0)

Import with `import "core.signal"`. DSL-Lang is the only language with signal processing in the base compiled stdlib — no `scipy` or `DSP.jl` install required.

### FFT and Frequency Analysis

```dsl
import "core.signal"

# Forward FFT — returns [real, imaginary] tensors
let signal = arange(8)
let freq = fft(signal)
let re = freq[0]
let im = freq[1]

# Magnitude spectrum
let mag = fft_magnitude(signal)

# Frequency bin values (8 samples at 1000 Hz)
let freqs = fft_freqs(8, 1000.0)

# Round-trip: IFFT(FFT(x)) ≈ x
let recovered = ifft(fft(signal))
```

### Convolution and Correlation

```dsl
# 1-D full convolution
let out = convolve(tensor([1.0, 1.0, 1.0]), tensor([1.0, 2.0]))
# → tensor([1.0, 3.0, 3.0, 2.0])

# Cross-correlation
let corr = correlate(tensor([1.0, 2.0, 3.0]), tensor([0.0, 1.0, 0.5]))
```

### Window Functions and Spectrogram

```dsl
# Generate window functions
let w_hann    = window_hann(256)
let w_hamming = window_hamming(256)
let w_black   = window_blackman(256)

# Spectrogram: spectrogram(signal) or spectrogram(signal, window_size, hop_size)
let audio = random_normal_tensor([16000], 0.0, 1.0)   # 1 second at 16 kHz
let spec = spectrogram(audio, 512, 128)               # shape: [n_frames, n_freqs]
show(tensor_shape(spec))
```

---

## 24. Graph Algorithms (`core.graph` — v1.6.0)

Import with `import "core.graph"`. Graphs are immutable-update style — all operations return a new graph.

### Building Graphs

```dsl
import "core.graph"

# Create and populate a directed graph
let g = graph_new()
let g = graph_add_edge(g, "a", "b")
let g = graph_add_edge(g, "a", "c")
let g = graph_add_edge(g, "b", "d")
let g = graph_add_edge(g, "c", "d")

show(graph_node_count(g))    # 4
show(graph_edge_count(g))    # 4
show(graph_has_edge(g, "a", "b"))  # true
```

### Traversal

```dsl
# BFS — returns nodes in visit order
let bfs_order = graph_bfs(g, "a")   # ["a", "b", "c", "d"]

# DFS
let dfs_order = graph_dfs(g, "a")
```

### Shortest Path and Topology

```dsl
# Dijkstra's algorithm (all edges have weight 1.0 by default)
let result = graph_shortest_path(g, "a", "d")
let path = result[0]         # ["a", "b", "d"]
let dist = result[1]         # 2.0

# Topological sort (errors if there is a cycle)
let topo = graph_topo_sort(g)

# Connected components (treats edges as undirected)
let components = graph_connected_components(g)
show(len(components))        # 1 (all connected)
```

### PageRank

```dsl
# Default damping = 0.85, 100 iterations
let ranks = graph_page_rank(g)
# Returns [[node_id, rank], ...] pairs
for pair in ranks {
    show("{pair[0]}: {pair[1]}")
}

# Custom damping factor
let ranks2 = graph_page_rank(g, 0.9)
```
