fn fib(n: u64) -> u64 {
    if n <= 1 { return n; }
    let mut a: u64 = 0;
    let mut b: u64 = 1;
    for _ in 2..=n {
        let c = a + b;
        a = b;
        b = c;
    }
    b
}

fn main() {
    let result = fib(35);
    println!("fib(35) = {}", result);
}
