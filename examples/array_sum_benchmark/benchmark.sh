#!/usr/bin/env bash
# Fair benchmark: measures full process startup + execution for every language.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
RUNS=100

echo "====================================================="
echo " Array Sum(1M) Benchmark — Python / JS / Rust / DSL"
echo " Method: $RUNS full process runs each (startup + exec)"
echo "====================================================="
echo

# ── Compile Rust ─────────────────────────────────────────
echo "Compiling Rust..."
rustc -O "$SCRIPT_DIR/array_sum.rs" -o /tmp/array_sum_rust 2>/dev/null
echo "Done."
echo

# ── Compile DSL to native binary ────────────────────────
echo "Compiling DSL-Lang to native binary..."
"$REPO_ROOT/target/release/dsl-lang" --compile "$SCRIPT_DIR/array_sum.dsl" /tmp/array_sum_dsl
echo "Done."
echo

# ── Run benchmarks ───────────────────────────────────────
python3 - <<PYEOF
import subprocess, time

RUNS = $RUNS

cases = [
    ("Python",                   ["python3", "$SCRIPT_DIR/array_sum.py"]),
    ("JavaScript (Node.js)",     ["node",    "$SCRIPT_DIR/array_sum.js"]),
    ("Rust (native, -O)",        ["/tmp/array_sum_rust"]),
    ("DSL-Lang (LLVM native)",   ["/tmp/array_sum_dsl"]),
]

results = []
for name, cmd in cases:
    start = time.perf_counter()
    for _ in range(RUNS):
        subprocess.run(cmd, capture_output=True)
    end = time.perf_counter()
    avg_ms = (end - start) / RUNS * 1000
    results.append((name, avg_ms))
    print(f"{name:30s}: {avg_ms:.3f} ms avg")

print()
print("===================================================")
fastest = min(results, key=lambda x: x[1])
print(f"Fastest: {fastest[0]} ({fastest[1]:.3f} ms)")

dsl = next(r for r in results if "DSL" in r[0])
for name, ms in results:
    if name != dsl[0]:
        ratio = ms / dsl[1]
        print(f"DSL is {ratio:.1f}x faster than {name}")
PYEOF

echo
echo "Clean up compiled binaries? (y/N)"
read -r ans
if [[ "$ans" == "y" || "$ans" == "Y" ]]; then
    rm -f /tmp/array_sum_rust /tmp/array_sum_dsl
    echo "Cleaned."
fi
