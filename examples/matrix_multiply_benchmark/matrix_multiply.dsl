# DSL-Lang matrix multiply — naive 64x64 integer inner-product benchmark
# Computes trace of A*B where A[i][j] = i+j+1, B[i][j] = k*i+1
# Uses integer arithmetic throughout (LLVM-compatible)

fn matmul(n) {
    let mut trace = 0
    let mut i = 0
    while i < n {
        let mut dot = 0
        let mut k = 0
        while k < n {
            let a = i + k + 1
            let b = k * i + 1
            dot = dot + a * b
            k = k + 1
        }
        trace = trace + dot
        i = i + 1
    }
    return trace
}

let answer = matmul(64)
show("matmul(64) trace =")
show(answer)
