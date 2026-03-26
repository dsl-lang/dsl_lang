function matmul(n) {
    let trace = 0.0;
    for (let i = 0; i < n; i++) {
        let dot = 0.0;
        for (let k = 0; k < n; k++) {
            const a = i + k + 1;
            const b = k * i + 1;
            dot += a * b;
        }
        trace += dot;
    }
    return trace;
}

const result = matmul(64);
console.log(`matmul(64) trace = ${result}`);
