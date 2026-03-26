# DSL-Lang Code Examples

**Version:** 1.2.0
**Last updated:** 2026-03-26

A collection of practical examples demonstrating DSL-Lang's features in data science and general programming contexts.

---

## 1. Basic Data Processing

### Summing an array

```dsl
let data = [10, 25, 30, 45, 50]

let mut total = 0
for val in data {
    total = total + val
}
show("Total:", total)    # Total: 160
show("Count:", len(data))    # Count: 5
show("Average:", to_float(total) / to_float(len(data)))    # Average: 32
```

### Filtering values

```dsl
fn filter_above(arr, threshold) {
    let mut result = []
    for x in arr {
        if x > threshold {
            result = push(result, x)
        }
    }
    return result
}

let scores = [45, 82, 67, 91, 73, 88, 56]
let passing = filter_above(scores, 70)
show("Passing scores:", passing)    # [82, 91, 73, 88]
```

### Map operation (builtin)

```dsl
let values = [1, 2, 3, 4, 5]
let doubled = map(values, fn(x) -> x * 2)
show("Doubled:", doubled)    # [2, 4, 6, 8, 10]
```

### Reduce operation (builtin)

```dsl
let numbers = [1, 2, 3, 4, 5]
let sum = reduce(numbers, 0, fn(a, b) -> a + b)
let product = reduce(numbers, 1, fn(a, b) -> a * b)
show("Sum:", sum)         # 15
show("Product:", product) # 120
```

---

## 2. Mathematical Algorithms

### Fibonacci sequence

```dsl
fn fib(n) {
    if n <= 1 { return n }
    return fib(n - 1) + fib(n - 2)
}

# Generate first 10 fibonacci numbers
let mut fibs = []
for i in range(10) {
    fibs = push(fibs, fib(i))
}
show("Fibonacci:", fibs)    # [0, 1, 1, 2, 3, 5, 8, 13, 21, 34]
```

### Greatest common divisor (Euclidean algorithm)

```dsl
fn gcd(a, b) {
    if b == 0 { return a }
    return gcd(b, a % b)
}

show("gcd(48, 18) =", gcd(48, 18))    # 6
show("gcd(100, 75) =", gcd(100, 75))  # 25
```

### Power function

```dsl
fn power(base, exp) {
    if exp == 0 { return 1 }
    if exp == 1 { return base }
    let half = power(base, exp / 2)
    if exp % 2 == 0 {
        return half * half
    } else {
        return half * half * base
    }
}

show("2^10 =", power(2, 10))    # 1024
show("3^5 =", power(3, 5))      # 243
```

### Integer square root (Newton's method)

```dsl
fn isqrt(n) {
    if n < 2 { return n }
    let mut x = n
    let mut y = (x + 1) / 2
    while y < x {
        x = y
        y = (x + n / x) / 2
    }
    return x
}

show("sqrt(144) =", isqrt(144))    # 12
show("sqrt(1000) =", isqrt(1000))  # 31
```

---

## 3. Functional Programming Patterns

### Function composition

```dsl
fn compose(f, g) {
    return fn(x) -> f(g(x))
}

fn double(x) { return x * 2 }
fn add_one(x) { return x + 1 }

let double_then_add = compose(add_one, double)
show(double_then_add(5))    # 11 (double: 10, add_one: 11)
```

### Currying

```dsl
fn curry_add(a) {
    return fn(b) -> a + b
}

let add10 = curry_add(10)
let add20 = curry_add(20)

show(add10(5))     # 15
show(add20(5))     # 25
```

### Pipeline-based data processing

```dsl
fn filter_even(arr) {
    let mut result = []
    for x in arr {
        if x % 2 == 0 { result = push(result, x) }
    }
    return result
}

fn square_all(arr) {
    let mut result = []
    for x in arr {
        result = push(result, x * x)
    }
    return result
}

fn sum_all(arr) {
    let mut total = 0
    for x in arr { total = total + x }
    return total
}

# Sum of squares of even numbers from 1-10
let result = range(1, 11) |> filter_even |> square_all |> sum_all
show("Sum of squares of evens:", result)    # 220
# (2^2 + 4^2 + 6^2 + 8^2 + 10^2 = 4+16+36+64+100 = 220)
```

---

## 4. String Processing

### Reverse a string

```dsl
fn reverse_string(s) {
    let mut result = ""
    let mut i = len(s) - 1
    while i >= 0 {
        result = result + s[i]
        i = i - 1
    }
    return result
}

show(reverse_string("hello"))    # "olleh"
```

### Count occurrences of a character

```dsl
fn count_char(s, target) {
    let mut count = 0
    for i in range(len(s)) {
        if s[i] == target {
            count = count + 1
        }
    }
    return count
}

show(count_char("mississippi", "s"))    # 4
```

### Build a string from parts

```dsl
fn join(arr, sep) {
    let mut result = ""
    for i in range(len(arr)) {
        if i > 0 { result = result + sep }
        result = result + to_string(arr[i])
    }
    return result
}

let parts = ["Hello", "World", "from", "DSL-Lang"]
show(join(parts, " "))    # "Hello World from DSL-Lang"

let csv_row = [1, 2, 3, 4, 5]
show(join(csv_row, ","))  # "1,2,3,4,5"
```

---

## 5. Sorting

### Bubble sort

```dsl
fn bubble_sort(arr) {
    let mut a = arr
    let n = len(a)
    for i in range(n) {
        for j in range(0, n - 1 - i) {
            if a[j] > a[j + 1] {
                # Swap
                let temp = a[j]
                a[j] = a[j + 1]
                a[j + 1] = temp
            }
        }
    }
    return a
}

let data = [5, 2, 8, 1, 9, 3]
show("Sorted:", bubble_sort(data))    # [1, 2, 3, 5, 8, 9]
```

---

## 6. Pattern Matching Cookbook

### Command dispatcher

```dsl
fn handle_command(cmd) {
    match cmd {
        "start" -> show("Starting..."),
        "stop" -> show("Stopping..."),
        "status" -> show("Running"),
        "help" -> show("Commands: start, stop, status, help"),
        unknown -> show("Unknown command:", unknown),
    }
}

handle_command("start")     # Starting...
handle_command("status")    # Running
handle_command("foo")       # Unknown command: foo
```

### Grade calculator

```dsl
fn letter_grade(score) {
    # Using if/else since match doesn't support ranges yet
    if score >= 90 { return "A" }
    if score >= 80 { return "B" }
    if score >= 70 { return "C" }
    if score >= 60 { return "D" }
    return "F"
}

let scores = [95, 82, 67, 91, 55, 78]
for s in scores {
    show("Score", s, "->", letter_grade(s))
}
```

---

## 7. Closure-Based Patterns

### Counter factory

```dsl
# Note: this creates a new counter each time since push returns new arrays
fn make_counter() {
    let mut count = 0
    return fn() {
        count = count + 1
        return count
    }
}

# Closures over mutable state are a future feature
# For now, use accumulator patterns:

fn count_if(arr, predicate) {
    let mut count = 0
    for x in arr {
        if predicate(x) { count = count + 1 }
    }
    return count
}

let data = [1, -2, 3, -4, 5, -6]
let positives = count_if(data, fn(x) -> x > 0)
show("Positive count:", positives)    # 3
```

### Memoization pattern (manual)

```dsl
# Simple cache for fibonacci using an array
fn fib_fast(n) {
    let mut cache = []
    for i in range(n + 1) {
        cache = push(cache, 0)
    }
    cache[0] = 0
    if n > 0 { cache[1] = 1 }
    for i in range(2, n + 1) {
        cache[i] = cache[i - 1] + cache[i - 2]
    }
    return cache[n]
}

show("fib(30) =", fib_fast(30))    # 832040 (instant, vs slow recursive)
```

---

## 8. Structs and Methods

### Basic struct usage

```dsl
struct Point {
    x: float,
    y: float
}

impl Point {
    fn magnitude(self) {
        return self.x * self.x + self.y * self.y
    }

    fn translate(self, dx, dy) {
        return Point { x: self.x + dx, y: self.y + dy }
    }
}

let p = Point { x: 3.0, y: 4.0 }
show("Point:", p.x, p.y)            # Point: 3 4
show("Magnitude^2:", p.magnitude())  # Magnitude^2: 25
```

### Rectangle with area and perimeter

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
show("Area:", r.area())            # Area: 15
show("Perimeter:", r.perimeter())  # Perimeter: 16
show("Square?", r.is_square())    # Square? false

let sq = Rect { w: 4.0, h: 4.0 }
show("Square?", sq.is_square())   # Square? true
```

---

## 9. Higher-Order Builtins (map, filter, reduce)

### Basic usage

```dsl
# map: transform each element
let names = ["alice", "bob", "carol"]
let lengths = map(names, fn(s) -> len(s))
show("Lengths:", lengths)    # [5, 3, 5]

# filter: keep matching elements
let scores = [45, 82, 67, 91, 73, 88, 56]
let passing = filter(scores, fn(x) -> x >= 70)
show("Passing:", passing)    # [82, 91, 73, 88]

# reduce: fold to single value
let total = reduce(passing, 0, fn(acc, x) -> acc + x)
show("Total:", total)        # 334
```

### Pipeline chains

```dsl
# Sum of squares of even numbers from 1 to 10
let result = range(1, 11)
    |> filter(fn(x) -> x % 2 == 0)
    |> map(fn(x) -> x * x)
    |> reduce(0, fn(acc, x) -> acc + x)
show("Sum of squares of evens:", result)    # 220
```

### Building a frequency counter

```dsl
let data = [1, 2, 3, 2, 1, 3, 3, 2, 1, 1]

# Count occurrences of a value
fn count_of(arr, target) {
    let matches = filter(arr, fn(x) -> x == target)
    return len(matches)
}

show("Count of 1:", count_of(data, 1))    # 4
show("Count of 2:", count_of(data, 2))    # 3
show("Count of 3:", count_of(data, 3))    # 3
```

### Chaining with named functions

```dsl
fn is_positive(x) { return x > 0 }
fn square(x) { return x * x }
fn add(a, b) { return a + b }

let data = [-3, 5, -1, 8, 2, -4, 7]
let result = data
    |> filter(is_positive)
    |> map(square)
    |> reduce(0, add)
show("Sum of squares of positives:", result)    # 142
# (25 + 64 + 4 + 49 = 142)
```

---

## 10. Data Science Preview

These examples preview DSL-Lang's planned data science capabilities:

### Basic statistics (implemented with current features)

```dsl
fn mean(arr) {
    let mut sum = 0.0
    for x in arr {
        sum = sum + to_float(x)
    }
    return sum / to_float(len(arr))
}

fn min_val(arr) {
    let mut m = arr[0]
    for i in range(1, len(arr)) {
        if arr[i] < m { m = arr[i] }
    }
    return m
}

fn max_val(arr) {
    let mut m = arr[0]
    for i in range(1, len(arr)) {
        if arr[i] > m { m = arr[i] }
    }
    return m
}

let data = [23, 45, 67, 12, 89, 34, 56]
show("Mean:", mean(data))
show("Min:", min_val(data))
show("Max:", max_val(data))
```

### Linear search

```dsl
fn find_index(arr, target) {
    for i in range(len(arr)) {
        if arr[i] == target { return i }
    }
    return -1
}

let names = ["Alice", "Bob", "Carol", "Dave"]
show("Bob is at index:", find_index(names, "Bob"))      # 1
show("Eve is at index:", find_index(names, "Eve"))      # -1
```

---

## 11. Operator Overloading

### Custom vector type with arithmetic

```dsl
struct Vec2 { x: float, y: float }

impl Vec2 {
    fn __add__(self, other) {
        return Vec2 { x: self.x + other.x, y: self.y + other.y }
    }
    fn __sub__(self, other) {
        return Vec2 { x: self.x - other.x, y: self.y - other.y }
    }
    fn __mul__(self, other) {
        return Vec2 { x: self.x * other.x, y: self.y * other.y }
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

show(a + b)        # Vec2 { x: 4.0, y: 6.0 }
show(a - b)        # Vec2 { x: -2.0, y: -2.0 }
show(-a)           # Vec2 { x: -1.0, y: -2.0 }
show(a == a)       # true
show(a == b)       # false
```

---

## 12. Enums and Pattern Matching (ADTs)

### Shape types with data

```dsl
enum Shape {
    Circle(float),
    Rect(float, float),
    Triangle(float, float, float)
}

fn area(shape) {
    match shape {
        Shape::Circle(r) -> 3.14159 * r * r,
        Shape::Rect(w, h) -> w * h,
        Shape::Triangle(a, b, c) -> {
            let s = (a + b + c) / 2.0
            return s  # Simplified — real Heron's formula needs sqrt
        },
    }
}

let c = Shape::Circle(5.0)
let r = Shape::Rect(3.0, 4.0)
show(area(c))    # 78.53975
show(area(r))    # 12.0
```

### Color enum with unit variants

```dsl
enum Color { Red, Green, Blue }

fn color_name(c) {
    match c {
        Red -> "red",
        Green -> "green",
        Blue -> "blue",
    }
}

show(color_name(Color::Red))     # red
show(color_name(Color::Green))   # green
```

---

## 13. Option and Result Types

### Safe division with Option

```dsl
fn safe_divide(a, b) {
    if b == 0 { return Option::None }
    return Option::Some(a / b)
}

let result = safe_divide(10, 3)
match result {
    Some(x) -> show("Result:", x),
    None -> show("Division by zero!"),
}

show(is_some(safe_divide(10, 2)))    # true
show(is_some(safe_divide(10, 0)))    # false
```

### Error handling with Result

```dsl
fn parse_positive(s) {
    let n = to_int(s)
    if n > 0 { return Result::Ok(n) }
    return Result::Err("not a positive number")
}

let r = parse_positive("42")
match r {
    Ok(n) -> show("Parsed:", n),
    Err(msg) -> show("Error:", msg),
}

show(is_ok(parse_positive("5")))     # true
show(is_ok(parse_positive("-3")))    # false
```

---

## 14. Module System (Imports)

### Creating a library module

```dsl
# lib/math.dsl — reusable math utilities
fn square(x) { return x * x }
fn cube(x) { return x * x * x }
fn abs(x) {
    if x < 0 { return -x }
    return x
}
fn max(a, b) {
    if a > b { return a }
    return b
}
fn min(a, b) {
    if a < b { return a }
    return b
}
```

### Using the module

```dsl
# main.dsl
import "lib/math.dsl"

show(square(5))       # 25
show(cube(3))         # 27
show(abs(-42))        # 42
show(max(10, 20))     # 20
show(min(10, 20))     # 10
```

Run with: `cargo run -- main.dsl`

---

## 15. Compiled Mode Examples (LLVM)

The following examples work both in the interpreter and when compiled to native binaries with `--compile`. They demonstrate features recently added to the LLVM codegen.

### Strings in compiled mode

```dsl
# string_demo.dsl — compile with: dsl-lang --compile string_demo.dsl
let greeting = "Hello"
let name = "World"
let message = greeting + ", " + name + "!"
show(message)              # Hello, World!
show(len(message))         # 13

# String comparison
if greeting == "Hello" {
    show("Matched!")
}
if greeting != name {
    show("Different strings")
}

# String indexing
show(message[0])           # H

# Mutable strings
let mut label = "draft"
label = "final"
show(label)                # final
```

### Arrays in compiled mode

```dsl
# array_demo.dsl — compile with: dsl-lang --compile array_demo.dsl
let nums = [10, 20, 30, 40, 50]
show(nums)                 # [10, 20, 30, 40, 50]
show(len(nums))            # 5
show(nums[2])              # 30

# Array concatenation
let more = nums + [60, 70]
show(more)                 # [10, 20, 30, 40, 50, 60, 70]

# Iterate over arrays
let mut total = 0
for x in nums {
    total = total + x
}
show("Sum:", total)        # Sum: 150
```

### Pipeline operator in compiled mode

```dsl
# pipeline_demo.dsl — compile with: dsl-lang --compile pipeline_demo.dsl
fn double(x) { return x * 2 }
fn add_one(x) { return x + 1 }
fn negate(x) { return -x }

let result = 5 |> double |> add_one |> negate
show(result)               # -11
```

### Match expressions in compiled mode

```dsl
# match_demo.dsl — compile with: dsl-lang --compile match_demo.dsl

# Match on integers
fn describe_count(n) {
    return match n {
        0 -> "none",
        1 -> "one",
        _ -> "many",
    }
}
show(describe_count(0))    # none
show(describe_count(1))    # one
show(describe_count(42))   # many

# Match on strings
fn handle_cmd(cmd) {
    match cmd {
        "start" -> show("Starting..."),
        "stop" -> show("Stopping..."),
        _ -> show("Unknown command"),
    }
}
handle_cmd("start")        # Starting...

# Match on booleans
fn yes_or_no(val) {
    return match val {
        true -> "yes",
        false -> "no",
    }
}
show(yes_or_no(true))      # yes

# Variable binding in match
let code = 404
let msg = match code {
    200 -> "OK",
    status -> "Error: " + to_string(status),
}
show(msg)                  # Error: 404
```

---

## Running These Examples

Save any example as a `.dsl` file and run:

```bash
cargo run -- your_example.dsl
```

Or paste directly into the REPL:

```bash
cargo run
>> fn double(x) { return x * 2 }
>> show(double(5))
10
```

---

## 16. Tensor Operations

### Matrix creation and shape ops

```dsl
# Identity matrix
let I = eye(3)
show(tensor_shape(I))    # [3, 3]

# Sequence and reshape
let v = arange(6)
let m = reshape(v, [2, 3])
show(tensor_shape(m))    # [2, 3]

# Linspace
let xs = linspace(0.0, 1.0, 5)
show(xs)                 # tensor([0.0, 0.25, 0.5, 0.75, 1.0])
```

### Element-wise arithmetic

```dsl
let a = ones([4])
let b = arange(4)

let c = a + b          # [1.0, 2.0, 3.0, 4.0]
let d = b * 2.0        # [0.0, 2.0, 4.0, 6.0]
let e = c - d          # [1.0, 0.0, -1.0, -2.0]

show(sum(c))           # 10.0
show(mean(b))          # 1.5
show(max_val(b))       # 3.0
```

### Matrix multiplication

```dsl
# 2×3 @ 3×2 → 2×2
let A = reshape(arange(6), [2, 3])
let B = transpose(A)              # 3×2
let C = matmul(A, B)
show(tensor_shape(C))             # [2, 2]
```

### Dot product

```dsl
let u = ones([5])
let v = arange(5)
let result = dot(u, v)   # 0+1+2+3+4 = 10.0
show(result)
```

### Tensor indexing

```dsl
let m = reshape(arange(9), [3, 3])   # 3×3 matrix
let row0 = m[0]                       # [0.0, 1.0, 2.0]
let first = arange(5)[2]              # 2.0 (float scalar)
show(first)
```

### Simple neural network dot product

```dsl
# Simulate one forward pass: output = dot(weights, input)
let weights = linspace(0.1, 1.0, 4)
let input   = ones([4])
let output  = dot(weights, input)
show(output)   # sum of weights
```

---

## Data I/O (`core.data`)

### Load and inspect a CSV file

```dsl
import "core.data"

let data = read_csv("students.csv")
show(df_shape(data))          # [30, 3]  → 30 rows, 3 columns
show(df_head(data, 5))        # first 5 rows

let names  = df_column(data, "name")
let scores = df_column(data, "score")
show(mean(scores))            # average score
```

### Load JSON and write back

```dsl
import "core.data"

let products = read_json("products.json")
show(df_column(products, "price"))
write_json(products, "products_backup.json")
```

### Load Excel

```dsl
import "core.data"

let sales = read_excel("sales.xlsx")
show(df_shape(sales))
show(df_column(sales, "revenue"))
```

---

## Visualization (`core.plot`)

### Line chart

```dsl
import "core.plot"

let squares = [1.0, 4.0, 9.0, 16.0, 25.0]
plot_line(squares, "Perfect Squares")
plot_save("squares.html")
```

### Bar chart with labels

```dsl
import "core.plot"

let langs  = ["Python", "JS", "Rust", "DSL"]
let speeds = [30.9, 47.5, 1.3, 2.9]
plot_bar(langs, speeds, "Runtime Benchmark (ms)")
plot_save("benchmark.html")
```

### Scatter plot

```dsl
import "core.plot"

let xs = [0.0, 1.0, 2.0, 3.0, 4.0]
let ys = [0.3, 1.1, 3.9, 9.2, 15.8]
plot_scatter(xs, ys, "Noisy Quadratic")
plot_save("scatter.html")
```

### Histogram

```dsl
import "core.plot"

let samples = [1.2, 2.4, 2.1, 3.5, 3.8, 3.1, 4.2, 4.7, 5.0]
plot_hist(samples, 5, "Sample Distribution")
plot_save("hist.html")
```

### Open chart in browser

```dsl
import "core.plot"

let data = [3.0, 1.0, 4.0, 1.0, 5.0, 9.0, 2.0, 6.0]
plot_line(data, "Pi digits")
plot_show()   # writes to temp file and opens in browser
```

---

## Automatic Differentiation (`grad()`)

### Gradient of a scalar function

```dsl
let f = fn(x) -> x * x
let g = grad(f, 3.0)   # derivative of x^2 at x=3 → 6.0
show(g)
```

### Polynomial gradient

```dsl
# d/dx (x^3 - 2x + 1) at x=2 → 3*4 - 2 = 10
let poly = fn(x) -> x * x * x - 2.0 * x + 1.0
show(grad(poly, 2.0))   # 10.0
```

### Gradient for ML weight update

```dsl
# Simple gradient descent step
let loss = fn(w) -> (w - 3.0) * (w - 3.0)   # minimum at w=3

let mut w = 0.0
let lr = 0.1
let mut i = 0
while i < 20 {
    let g = grad(loss, w)
    w = w - lr * g
    i = i + 1
}
show(w)   # ≈ 3.0
```

---

## Parallelism (`core.parallel`)

### Parallel map

```dsl
import "core.parallel"

let data = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]
let results = parallel_map(data, fn(x) -> x * x)
show(results)   # [1, 4, 9, 16, 25, 36, 49, 64]
```

### Parallel sum

```dsl
import "core.parallel"

let nums = map(range(1000000), fn(x) -> to_float(x))
let total = parallel_reduce(nums, 0.0, fn(acc, x) -> acc + x)
show(total)   # 499999500000.0
```

### Parallel feature extraction (ML pattern)

```dsl
import "core.parallel"

let rows = [
    [1.0, 2.0, 3.0],
    [4.0, 5.0, 6.0],
    [7.0, 8.0, 9.0],
]

# Compute L2 norm of each row in parallel
fn l2_norm(row) {
    let s = reduce(row, 0.0, fn(acc, x) -> acc + x * x)
    sqrt(s)
}

let norms = parallel_map(rows, l2_norm)
show(norms)
```

### Check available cores

```dsl
import "core.parallel"
show("Running on", num_threads(), "cores")
```

---

## Broadcasting and Slicing

### NumPy-style broadcasting

```dsl
# 1D broadcast: add bias to every row of a matrix
let bias = arange(4)          # shape [4]: [0, 1, 2, 3]
let mat  = zeros([3, 4])      # shape [3, 4]
let out  = mat + bias         # shape [3, 4] — bias broadcasts across rows
show(out)

# Column broadcast: add a column vector to a matrix
let col = ones([3, 1])        # shape [3, 1]
let m   = zeros([3, 4])
let r   = col + m             # shape [3, 4] — column expands across columns
show(r)

# Scalar multiply all elements
let t = ones([2, 3])
show(t * 5.0)                 # 2×3 tensor of 5.0
```

### Tensor slicing

```dsl
let v = arange(8)             # [0, 1, 2, 3, 4, 5, 6, 7]
show(v[2:6])                  # [2.0, 3.0, 4.0, 5.0]
show(v[::2])                  # [0.0, 2.0, 4.0, 6.0]  — every other element
show(v[1:7:3])                # [1.0, 4.0]             — start:stop:step

# 2D slicing
let m = reshape(arange(12), [3, 4])  # 3×4 matrix
show(m[0:2, :])               # top 2 rows — shape [2, 4]
show(m[:, 1])                 # second column — shape [3]
show(m[1:3, 1:3])             # 2×2 sub-matrix in the middle

# Extracting a batch from a dataset
let data = reshape(arange(20), [5, 4])  # 5 samples × 4 features
let batch = data[1:3, :]                # samples 1 and 2
show(batch)                             # shape [2, 4]
```

---

## Higher-order Derivatives

```dsl
# First derivative: d(x²)/dx = 2x  →  at x=3 → 6.0
show(grad(fn(x) -> x * x, 3.0))

# Second derivative: d²(x³)/dx² = 6x  →  at x=2 → 12.0
show(grad(fn(x) -> grad(fn(y) -> y * y * y, x), 2.0))

# d²(x²)/dx² = 2  (constant)
show(grad(fn(x) -> grad(fn(y) -> y * y, x), 99.0))

# Newton's method: find root of x² - 2 = 0  (answer: √2 ≈ 1.4142)
let f       = fn(x) -> x * x - 2.0
let mut x   = 1.0
let mut i   = 0
while i < 10 {
    let fp  = grad(f, x)
    let fpp = grad(fn(z) -> grad(f, z), x)
    x = x - fp / fpp
    i = i + 1
}
show(x)   # ≈ 1.4142
```

---

## 17. Neural Network Builtins (`core.nn`)

### Activation functions

```dsl
import "core.nn"
import "core.tensor"

let x = tensor([-2.0, -1.0, 0.0, 1.0, 2.0])

show(relu(x))              # [0, 0, 0, 1, 2]
show(leaky_relu(x, 0.1))   # [-0.2, -0.1, 0, 1, 2]
show(sigmoid(x))           # [0.119, 0.269, 0.5, 0.731, 0.881]
show(tanh_act(x))          # [-0.964, -0.762, 0.0, 0.762, 0.964]

let probs = softmax(tensor([1.0, 2.0, 3.0]))
show(probs)                # sums to 1.0
show(sum(probs))           # 1.0
```

### Dense layer (linear)

```dsl
import "core.nn"
import "core.tensor"

# 3 → 2 layer: weight shape [3, 2], bias shape [2]
let w = tensor([0.1, 0.4, 0.2, 0.5, 0.3, 0.6], [3, 2])
let b = tensor([0.1, -0.1])
let inp = tensor([1.0, 2.0, 3.0])

let out = linear(inp, w, b)   # [1.5, 3.1]
show(relu(out))                # [1.5, 3.1]  (already positive)
```

### Loss functions

```dsl
import "core.nn"
import "core.tensor"

let preds   = tensor([0.8, 0.1, 0.1])
let targets = tensor([1.0, 0.0, 0.0])

show(mse_loss(preds, targets))                          # ~0.04
show(cross_entropy(tensor([1.0, 2.0, 3.0]), targets))  # ~1.41
```

### Regularization

```dsl
import "core.nn"
import "core.tensor"

let features = tensor([1.0, 2.0, 3.0, 4.0])

let normed = batch_norm(features)
show(normed)                  # approximately [-1.34, -0.45, 0.45, 1.34]
show(mean(normed))            # ≈ 0.0

let dropped = dropout(features, 0.5)   # scales by 0.5 in inference mode
show(dropped)                          # [0.5, 1.0, 1.5, 2.0]
```

---

## 18. Optimizer Builtins (`core.optim`)

### SGD with gradient clipping

```dsl
import "core.optim"
import "core.tensor"

let mut w = tensor([0.0])
let lr = 0.1

let mut step = 0
while step < 30 {
    let raw_grad = tensor([2.0 * (w[0] - 3.0)])
    let clipped  = clip_grad(raw_grad, 1.0)   # clip to max norm 1.0
    let w        = sgd_step(w, clipped, lr)
    let step     = step + 1
}
show(w)   # ≈ [3.0]
```

### Adam optimizer

```dsl
import "core.optim"
import "core.tensor"

let mut w     = tensor([0.0])
let mut state = adam_init(w)   # returns [m, v] moment vectors

let mut t = 0
while t < 100 {
    let g      = tensor([2.0 * (w[0] - 5.0)])
    let result = adam_step(w, g, state, 0.1, t + 1)
    let w      = result[0]   # updated param
    let state  = result[1]   # updated moment state
    let t      = t + 1
}
show(w)   # ≈ [5.0]
```

### L2 regularization penalty

```dsl
import "core.optim"
import "core.tensor"

let weights = tensor([1.0, 2.0, 3.0])
let penalty = l2_reg(weights, 0.01)   # 0.01 * (1 + 4 + 9) / 2
show(penalty)   # 0.07
```

---

## Demo Programs (`demo/` folder)

The `demo/` folder contains 7 progressive examples from beginner to ML, designed to be run as-is:

| File | Concepts covered |
|---|---|
| `01_hello_world.dsl` | Variables, strings, interpolation, arithmetic |
| `02_control_flow.dsl` | if/else, while, for, match, FizzBuzz |
| `03_functions_closures.dsl` | Functions, recursion, closures, HOF, pipeline, named args |
| `04_structs_enums.dsl` | Structs, impl blocks, enums/ADTs, Option type |
| `05_error_handling.dsl` | Result, Option, `?` propagation, assert, panic |
| `06_tensors_stats.dsl` | Tensor creation, reshape, transpose, matmul, stats |
| `07_ml_linear_regression.dsl` | Linear regression via gradient descent end-to-end |

### Running in PowerShell

```powershell
# Build the compiler first (one time)
cargo build --release

# Run any demo file with the interpreter
.\target\release\dsl_lang.exe demo\01_hello_world.dsl
.\target\release\dsl_lang.exe demo\02_control_flow.dsl
.\target\release\dsl_lang.exe demo\03_functions_closures.dsl
.\target\release\dsl_lang.exe demo\04_structs_enums.dsl
.\target\release\dsl_lang.exe demo\05_error_handling.dsl
.\target\release\dsl_lang.exe demo\06_tensors_stats.dsl
.\target\release\dsl_lang.exe demo\07_ml_linear_regression.dsl

# Or run all demos in sequence
foreach ($f in Get-ChildItem demo\*.dsl | Sort-Object Name) {
    Write-Host "`n=== $($f.Name) ===" -ForegroundColor Cyan
    .\target\release\dsl_lang.exe $f.FullName
}
```
