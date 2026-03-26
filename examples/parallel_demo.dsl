# DSL-Lang core.parallel Demo
# Data-parallel operations using OS threads

import "core.parallel"

# ── CPU count ────────────────────────────────────────────────────────────────
show("=== System ===")
show("Available CPUs:", num_threads())

# ── parallel_map ─────────────────────────────────────────────────────────────
show("=== parallel_map ===")
let data = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]
let squared = parallel_map(data, fn(x) -> x * x)
show(squared)    # [1, 4, 9, 16, 25, 36, 49, 64]

# Compare element at index 3 with sequential map
let seq = map(data, fn(x) -> x * x)
show("squared[3] matches seq[3]:", squared[3] == seq[3])

# ── parallel_reduce ───────────────────────────────────────────────────────────
show("=== parallel_reduce ===")
let total = parallel_reduce(data, 0.0, fn(acc, x) -> acc + x)
show("sum:", total)    # 36.0

let product = parallel_reduce(data, 1.0, fn(acc, x) -> acc * x)
show("product:", product)    # 40320.0 (8!)

# ── pfor ──────────────────────────────────────────────────────────────────────
show("=== pfor ===")
# pfor applies fn for side effects; execution order across elements is unspecified
pfor([1, 2, 3, 4], fn(x) -> show("processing:", x))

# ── Large array benchmark ─────────────────────────────────────────────────────
show("=== Large array (10 000 elements) ===")
let big = map(range(10000), fn(x) -> to_float(x))
let result = parallel_map(big, fn(x) -> x * x - 2.0 * x + 1.0)
show("len:", len(result))
show("first 5:", result[0], result[1], result[2], result[3], result[4])
