# DSL-Lang fibonacci(35) — iterative
fn fib(n) {
    if n <= 1 { return n }
    let mut a = 0
    let mut b = 1
    let mut i = 2
    while i <= n {
        let mut c = a + b
        a = b
        b = c
        i = i + 1
    }
    return b
}

let answer = fib(35)
show("fib(35) =")
show(answer)
