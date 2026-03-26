function arraySum(n) {
    let total = 0;
    for (let i = 0; i < n; i++) {
        total += i;
    }
    return total;
}

const result = arraySum(1_000_000);
console.log(`sum(0..999999) = ${result}`);
