fn array_sum(n: u64) -> u64 {
    let mut total: u64 = 0;
    for i in 0..n {
        total += i;
    }
    total
}

fn main() {
    let result = array_sum(1_000_000);
    println!("sum(0..999999) = {}", result);
}
