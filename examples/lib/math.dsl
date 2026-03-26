# Math utilities module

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
