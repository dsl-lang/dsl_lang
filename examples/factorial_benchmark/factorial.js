function factorial(n) {
    let result = 1n;  // BigInt — 100! overflows regular JS numbers
    for (let i = 2n; i <= BigInt(n); i++) {
        result *= i;
    }
    return result;
}

const start = process.hrtime.bigint();
const result = factorial(100);
const end = process.hrtime.bigint();

const elapsed_ns = end - start;
console.log(`100! = ${result}`);
console.log(`Time: ${elapsed_ns} ns`);
