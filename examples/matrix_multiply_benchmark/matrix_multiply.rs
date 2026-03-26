fn matmul(n: usize) -> f64 {
    let mut trace = 0.0f64;
    for i in 0..n {
        let mut dot = 0.0f64;
        for k in 0..n {
            let a = (i + k + 1) as f64;
            let b = (k * i + 1) as f64;
            dot += a * b;
        }
        trace += dot;
    }
    trace
}

fn main() {
    let result = matmul(64);
    println!("matmul(64) trace = {}", result);
}
