use std::time::Instant;

fn factorial(n: u64) -> u128 {
    // u128 can hold 100! (which is ~157 digits — actually needs BigInt, but
    // we use u128 for speed; note 100! overflows u128 too, so we use f64 for timing)
    // For correctness we compute it as a float approximation via log-sum
    // Actually: let's just use a Vec<u64> long-multiply for the real value.
    let mut digits: Vec<u64> = vec![1];
    for i in 2..=n {
        let mut carry: u64 = 0;
        for d in digits.iter_mut() {
            let prod = *d * i + carry;
            *d = prod % 1_000_000_000;
            carry = prod / 1_000_000_000;
        }
        while carry > 0 {
            digits.push(carry % 1_000_000_000);
            carry /= 1_000_000_000;
        }
    }
    // Return the number of digits as a proxy (print separately)
    digits.len() as u128
}

fn factorial_str(n: u64) -> String {
    let mut digits: Vec<u64> = vec![1];
    for i in 2..=n {
        let mut carry: u64 = 0;
        for d in digits.iter_mut() {
            let prod = *d * i + carry;
            *d = prod % 1_000_000_000;
            carry = prod / 1_000_000_000;
        }
        while carry > 0 {
            digits.push(carry % 1_000_000_000);
            carry /= 1_000_000_000;
        }
    }
    let mut s = digits.last().unwrap().to_string();
    for chunk in digits.iter().rev().skip(1) {
        s.push_str(&format!("{:09}", chunk));
    }
    s
}

fn main() {
    let start = Instant::now();
    let result = factorial_str(100);
    let elapsed = start.elapsed();

    println!("100! = {}", result);
    println!("Time: {} ns", elapsed.as_nanos());
}
