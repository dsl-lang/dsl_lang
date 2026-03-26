# DSL-Lang factorial of 100
# Note: DSL uses 64-bit floats internally, so 100! is shown in scientific notation

fn factorial(n) {
    let mut result = 1.0
    let mut i = 2.0
    while i <= n {
        result = result * i
        i = i + 1.0
    }
    return result
}

let answer = factorial(100.0)
show("100! =")
show(answer)
