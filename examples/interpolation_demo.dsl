## String interpolation and triple-quote demo for DSL-Lang v1.2.0

# Basic string interpolation
let name = "Alice"
let age = 30
let greeting = "Hello, {name}! You are {age} years old."
show(greeting)

# Expressions inside interpolation
let x = 10
let y = 3
show("Sum: {x + y}, Product: {x * y}")

# Triple-quote multi-line strings (raw — no interpolation inside)
let header = """
Data Science Report
===================
"""
show(header)

# Use regular interpolated strings for dynamic multi-line content
let line1 = "Author: {name}"
let line2 = "Age:    {age}"
let line3 = "Score:  {x * y + 1}"
show(line1)
show(line2)
show(line3)

# Nested interpolation with function call
fn square(n) {
  n * n
}
show("Square of {x} is {square(x)}")

# Interpolation in loops
let items = [10, 20, 30]
let mut i = 0
while i < len(items) {
  show("Item {i}: {items[i]}")
  i = i + 1
}

# Escape sequences: literal brace with \{
show("Literal brace: \{name\} stays as-is")
