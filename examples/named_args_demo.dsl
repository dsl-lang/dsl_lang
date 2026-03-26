## Named function arguments demo — DSL-Lang v1.2.0

# Basic named args
fn greet(name, title) {
  "Hello, {title} {name}!"
}

show(greet(name="Alice", title="Dr."))
show(greet(title="Prof.", name="Bob"))   # order doesn't matter

# Named args mixed with positional
fn power(base, exponent) {
  let mut result = 1.0
  let mut i = 0
  while i < exponent {
    result = result * base
    i = i + 1
  }
  result
}

show(power(2.0, exponent=10))
show(power(base=3.0, exponent=4))

# Named args for clarity in ML-style functions
fn linear(x, weight, bias) {
  x * weight + bias
}

let output = linear(2.0, weight=0.5, bias=0.1)
show("Linear output: {output}")

# Named args with default-like patterns (manually check)
fn create_layer(size, activation, dropout) {
  "Layer(size={size}, act={activation}, drop={dropout})"
}

show(create_layer(size=128, activation="relu", dropout=0.2))
show(create_layer(64, dropout=0.0, activation="sigmoid"))
