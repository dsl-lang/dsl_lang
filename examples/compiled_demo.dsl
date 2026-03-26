# Demo: compiled to native binary via LLVM
# Run with: dsl-lang --compile examples/compiled_demo.dsl

show("=== DSL-Lang Native Binary ===")

# Arithmetic
show(1 + 2 * 3)
show(10.5 + 2.5)

# Variables
let x = 42
let y = 8
show(x + y)

# Mutable variables
let mut count = 0
count = count + 1
count = count + 1
show(count)

# Boolean logic
show(3 > 2)
show(10 == 10)

# Conditionals
if x > 40 {
    show(1)
} else {
    show(0)
}

# While loop — sum 1 to 10
let mut sum = 0
let mut i = 1
while i <= 10 {
    sum = sum + i
    i = i + 1
}
show(sum)

# Functions
fn factorial(n) {
    if n <= 1 { return 1 }
    return n * factorial(n - 1)
}
show(factorial(10))

# Fibonacci
fn fib(n) {
    if n <= 1 { return n }
    return fib(n - 1) + fib(n - 2)
}
show(fib(20))

show("=== Done ===")
