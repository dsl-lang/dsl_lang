# DSL-Lang Automatic Differentiation Demo
# grad(f, x) computes the derivative of f at x using reverse-mode autodiff

# ── Scalar gradients ──────────────────────────────────────────────────────

fn square(x) { return x * x }
show("grad(x^2) at x=3  =>  6:")
show(grad(square, 3.0))

fn cube(x) { return x * x * x }
show("grad(x^3) at x=2  =>  12:")
show(grad(cube, 2.0))

fn linear(x) { return 2.0 * x + 5.0 }
show("grad(2x+5) at x=10  =>  2:")
show(grad(linear, 10.0))

fn poly(x) {
    let a = x * x
    let b = 3.0 * x
    return a + b
}
show("grad(x^2+3x) at x=4  =>  11:")
show(grad(poly, 4.0))

fn quotient(x) { return 1.0 / x }
show("grad(1/x) at x=2  =>  -0.25:")
show(grad(quotient, 2.0))

# ── Lambda gradients ──────────────────────────────────────────────────────

show("grad(fn(x) x*x*x) at x=3  =>  27:")
show(grad(fn(x) -> x * x * x, 3.0))

# ── Tensor gradients (finite differences) ────────────────────────────────

import "core.tensor"

fn sum_of_squares(t) {
    return t[0] * t[0] + t[1] * t[1]
}

let point = linspace(3.0, 4.0, 2)
show("grad(x^2+y^2) at [3,4]  =>  ~[6, 8]:")
show(grad(sum_of_squares, point))
