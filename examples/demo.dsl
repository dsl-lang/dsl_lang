# DSL-Lang Demo — A language for Data Science & ML

# ── Arithmetic with operator precedence ──
let result = 1 + 2 * 3
show("1 + 2 * 3 =")
show(result)

# ── Variables and mutation ──
let x = 10
let y = 20
show("x + y =")
show(x + y)

# ── Booleans and comparisons ──
show("x > 0 is")
show(x > 0)
show("1 + 1 == 2 is")
show(1 + 1 == 2)

# ── Strings ──
let greeting = "hello" + " world"
show("greeting:")
show(greeting)

# ── Conditional expressions ──
let abs_val = if x > 0 { x } else { -x }
show("abs_val:")
show(abs_val)

# ── Functions with recursion ──
fn factorial(n) {
    if n <= 1 { return 1 }
    return n * factorial(n - 1)
}
show("factorial(5) =")
show(factorial(5))

fn fib(n) {
    if n <= 1 { return n }
    return fib(n - 1) + fib(n - 2)
}
show("fib(10) =")
show(fib(10))

# ── Closures ──
fn make_adder(x) {
    return fn(y) -> x + y
}
let add5 = make_adder(5)
show("add5(3) =")
show(add5(3))

# ── Arrays ──
let arr = [1, 2, 3, 4, 5]
show("array:")
show(arr)
show("arr[2] =")
show(arr[2])
show("len(arr) =")
show(len(arr))

# ── Pipeline operator (functional) ──
fn double(n) { return n * 2 }
fn add_one(n) { return n + 1 }
show("3 |> double |> add_one =")
show(3 |> double |> add_one)

# ── While loop ──
let mut i = 0
let mut running_sum = 0
while i < 10 {
    running_sum = running_sum + i
    i = i + 1
}
show("sum(0..9) =")
show(running_sum)

# ── For loop ──
let mut total = 0
for n in range(6) {
    total = total + n
}
show("sum(0..5) =")
show(total)

# ── Pattern matching ──
let val = 42
let label = match val {
    0 -> "zero",
    42 -> "the answer",
    _ -> "something else",
}
show("match result:")
show(label)

# ── Structs ──
struct Point {
    x: float,
    y: float
}

let p = Point { x: 3.0, y: 4.0 }
show("Point:")
show(p)
show("p.x =")
show(p.x)

# ── Higher-order builtins (loop equivalents, LLVM-compatible) ──

# map: sum of doubled elements (1+2+3+4+5 doubled = 30)
let mut doubled_sum = 0
for n in range(5) {
    doubled_sum = doubled_sum + (n + 1) * 2
}
show("map doubled sum:")
show(doubled_sum)

# filter: count even elements in [1,2,3,4,5]
let mut even_count = 0
for n in range(5) {
    if (n + 1) % 2 == 0 {
        even_count = even_count + 1
    }
}
show("filter even count:")
show(even_count)

# reduce: sum of [1,2,3,4,5]
let mut total_sum = 0
for n in range(5) {
    total_sum = total_sum + (n + 1)
}
show("reduce sum:")
show(total_sum)

show("Done!")
