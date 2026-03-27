# 03_functions_closures.dsl
# Functions, recursion, closures, higher-order functions, pipeline operator

# ── Basic functions ──
fn square(x) { x * x }
fn cube(x)   { x * x * x }

show("square(7) = {square(7)}")
show("cube(4)   = {cube(4)}")

# ── Recursive: factorial and fibonacci ──
fn factorial(n) {
    if n <= 1 { return 1 }
    return n * factorial(n - 1)
}

fn fib(n) {
    if n <= 1 { return n }
    return fib(n - 1) + fib(n - 2)
}

show("10! = {factorial(10)}")
show("fib(12) = {fib(12)}")

# ── Closures and higher-order functions ──
fn make_multiplier(factor) {
    return fn(x) -> x * factor
}

let double   = make_multiplier(2)
let triple   = make_multiplier(3)
let times_10 = make_multiplier(10)

show("double(7)   = {double(7)}")
show("triple(7)   = {triple(7)}")
show("times_10(7) = {times_10(7)}")

# ── Pipeline operator |> ──
fn add_one(x) { x + 1 }
fn negate(x)  { -x }

let result = 5 |> square |> add_one |> negate
show("5 |> square |> add_one |> negate = {result}")

# ── Named arguments ──
fn power(base, exp) {
    let mut acc = 1
    let mut e = exp
    while e > 0 {
        acc = acc * base
        e = e - 1
    }
    acc
}

show("power(base=2, exp=10) = {power(base=2, exp=10)}")
show("power(exp=3, base=5)  = {power(exp=3, base=5)}")

# ── map / filter / reduce builtins ──
let nums = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]

let doubled  = map(nums, fn(x) -> x * 2)
let evens    = filter(nums, fn(x) -> x % 2 == 0)
let sum_all  = reduce(nums, 0, fn(acc, x) -> acc + x)

show("Original: {nums}")
show("Doubled:  {doubled}")
show("Evens:    {evens}")
show("Sum:      {sum_all}")
