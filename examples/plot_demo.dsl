# DSL-Lang core.plot Demo
# Generating charts as self-contained HTML files (no external dependencies)

import "core.plot"

# ── Line Chart ───────────────────────────────────────────────────────────────
show("=== Line Chart ===")
let squares = [1.0, 4.0, 9.0, 16.0, 25.0, 36.0]
plot_line(squares, "Perfect Squares")
plot_save("plots/squares.html")

# ── Scatter Chart ─────────────────────────────────────────────────────────────
show("=== Scatter Chart ===")
let xs = [0.0, 1.0, 2.0, 3.0, 4.0, 5.0]
let ys = [0.3, 1.1, 3.9, 9.2, 15.8, 25.1]
plot_scatter(xs, ys, "Noisy Quadratic")
plot_save("plots/scatter.html")

# ── Bar Chart ────────────────────────────────────────────────────────────────
show("=== Bar Chart ===")
let langs   = ["Python", "JS", "Rust", "DSL"]
let speeds  = [30.9, 47.5, 1.3, 2.9]
plot_bar(langs, speeds, "Language Benchmark (ms)")
plot_save("plots/benchmark.html")

# ── Histogram ────────────────────────────────────────────────────────────────
show("=== Histogram ===")
let samples = [1.2, 2.4, 2.1, 3.5, 3.8, 3.1, 4.2, 4.7, 5.0, 4.9, 5.5, 6.1]
plot_hist(samples, 5, "Sample Distribution")
plot_save("plots/histogram.html")

# ── Open in browser ──────────────────────────────────────────────────────────
plot_line(squares, "Squares — Live Preview")
plot_show()
