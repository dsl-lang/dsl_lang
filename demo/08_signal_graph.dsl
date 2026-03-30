# 08_signal_graph.dsl
# Signal processing and graph algorithms — DSL-Lang v1.6.0
# Demonstrates: core.signal (FFT, convolution, windows), core.graph (BFS, Dijkstra, PageRank)

import "core.signal"
import "core.graph"
import "core.math"

show("""
====================================
  Signal Processing & Graph Algorithms
  DSL-Lang v1.6.0 — core.signal + core.graph
====================================
""")

# ─────────────────────────────────────────
# PART 1: Signal Processing (core.signal)
# ─────────────────────────────────────────
show("=== Fast Fourier Transform ===")

# Create a synthetic signal: sum of two sinusoids at 2 Hz and 5 Hz
# Sampled at 16 points over [0, 1)
let n = 16
let mut signal = []
let mut i = 0
while i < n {
    let t = to_float(i) / to_float(n)
    let sample = sin(2.0 * pi() * 2.0 * t) + 0.5 * sin(2.0 * pi() * 5.0 * t)
    push(signal, sample)
    i = i + 1
}
show("Signal (16 samples, 2Hz + 5Hz):")
show(signal)

# Forward FFT — returns complex magnitudes as flat [re0, im0, re1, im1, ...] tensor
let spectrum = signal_fft(signal)
show("FFT output length (complex pairs): {len(spectrum)}")

# Magnitude spectrum — human-readable power at each frequency bin
let mags = signal_magnitude(spectrum)
show("Magnitude spectrum:")
show(mags)

# Frequency axis (bin → Hz) for a 16-point FFT at sample_rate=16
let freqs = signal_freqs(n, 16.0)
show("Frequency bins (Hz):")
show(freqs)

# Inverse FFT — should reconstruct the original signal
let reconstructed = signal_ifft(spectrum)
show("Reconstructed signal (first 4 values):")
show(reconstructed[0:4])

show("")
show("=== Window Functions ===")

let hann   = signal_window_hann(8)
let hamming = signal_window_hamming(8)
let blackman = signal_window_blackman(8)
show("Hann window (8 points):     {hann}")
show("Hamming window (8 points):  {hamming}")
show("Blackman window (8 points): {blackman}")

show("")
show("=== Convolution & Correlation ===")

# 1D convolution: smooth a step signal with a box filter
let step = [0.0, 0.0, 1.0, 1.0, 1.0, 0.0, 0.0]
let box_filter = [0.333, 0.333, 0.333]
let smoothed = signal_convolve(step, box_filter)
show("Step signal:          {step}")
show("Box-smoothed signal:  {smoothed}")

# Cross-correlation: find where two signals align
let sig_a = [1.0, 0.0, 0.0, 0.0, 0.0]
let sig_b = [0.0, 0.0, 1.0, 0.0, 0.0]
let xcorr = signal_correlate(sig_a, sig_b)
show("Cross-correlation (delayed signal): {xcorr}")

show("")
show("=== Spectrogram ===")

# Short-time Fourier transform — time-frequency representation
# Returns a 2D tensor: rows = time frames, cols = frequency bins
let long_signal = [1.0, 0.5, 0.0, -0.5, -1.0, -0.5, 0.0, 0.5, 1.0, 0.5, 0.0, -0.5, -1.0, -0.5, 0.0, 0.5]
let spec = signal_spectrogram(long_signal, 4, 2)   # window=4, hop=2
show("Spectrogram shape: {tensor_shape(spec)}")
show("(rows=time frames, cols=freq bins)")

# ─────────────────────────────────────────
# PART 2: Graph Algorithms (core.graph)
# ─────────────────────────────────────────
show("")
show("=== Graph Construction ===")

# Build a weighted directed graph representing a small city road network
let g = graph_new()
let g = graph_add_node(g, "A")
let g = graph_add_node(g, "B")
let g = graph_add_node(g, "C")
let g = graph_add_node(g, "D")
let g = graph_add_node(g, "E")

#   A --4-- B --2-- D
#   |       |       |
#   3       1       5
#   |       |       |
#   C ------+--6-- E
let g = graph_add_edge(g, "A", "B", 4.0)
let g = graph_add_edge(g, "A", "C", 3.0)
let g = graph_add_edge(g, "B", "C", 1.0)
let g = graph_add_edge(g, "B", "D", 2.0)
let g = graph_add_edge(g, "C", "E", 6.0)
let g = graph_add_edge(g, "D", "E", 5.0)

show("Nodes: {graph_nodes(g)}")
show("Edges (count): {graph_num_edges(g)}")

show("")
show("=== Breadth-First Search (BFS) ===")
let bfs_order = graph_bfs(g, "A")
show("BFS from A: {bfs_order}")
show("(visits all reachable nodes level by level)")

show("")
show("=== Depth-First Search (DFS) ===")
let dfs_order = graph_dfs(g, "A")
show("DFS from A: {dfs_order}")

show("")
show("=== Dijkstra Shortest Paths ===")
let dists = graph_dijkstra(g, "A")
show("Shortest distances from A:")
show("  A → A: {graph_dist(dists, \"A\")}")
show("  A → B: {graph_dist(dists, \"B\")}")
show("  A → C: {graph_dist(dists, \"C\")}")
show("  A → D: {graph_dist(dists, \"D\")}")
show("  A → E: {graph_dist(dists, \"E\")}")
# Expected: A=0, B=4, C=3, D=6, E=9 (via A→B→C not cheapest; A→C=3, C→E=9, A→B→D=6, D→E=11)

show("")
show("=== Topological Sort ===")
# Build a DAG for task dependencies
let dag = graph_new()
let dag = graph_add_node(dag, "preprocess")
let dag = graph_add_node(dag, "tokenize")
let dag = graph_add_node(dag, "embed")
let dag = graph_add_node(dag, "train")
let dag = graph_add_node(dag, "evaluate")

let dag = graph_add_edge(dag, "preprocess", "tokenize", 1.0)
let dag = graph_add_edge(dag, "tokenize", "embed", 1.0)
let dag = graph_add_edge(dag, "embed", "train", 1.0)
let dag = graph_add_edge(dag, "train", "evaluate", 1.0)
let dag = graph_add_edge(dag, "preprocess", "embed", 1.0)

let topo = graph_topo_sort(dag)
show("ML pipeline topological order: {topo}")

show("")
show("=== Connected Components ===")
# Disconnected graph: cluster 1 (A-B-C) and cluster 2 (X-Y)
let ug = graph_new()
let ug = graph_add_node(ug, "A")
let ug = graph_add_node(ug, "B")
let ug = graph_add_node(ug, "C")
let ug = graph_add_node(ug, "X")
let ug = graph_add_node(ug, "Y")
let ug = graph_add_edge(ug, "A", "B", 1.0)
let ug = graph_add_edge(ug, "B", "C", 1.0)
let ug = graph_add_edge(ug, "X", "Y", 1.0)
let components = graph_components(ug)
show("Connected components: {len(components)}")
show("(expected: 2 — one cluster {A,B,C} and one {X,Y})")

show("")
show("=== PageRank ===")
# Web-like graph: rank importance of nodes by link structure
let web = graph_new()
let web = graph_add_node(web, "home")
let web = graph_add_node(web, "about")
let web = graph_add_node(web, "blog")
let web = graph_add_node(web, "post")

let web = graph_add_edge(web, "home", "about", 1.0)
let web = graph_add_edge(web, "home", "blog", 1.0)
let web = graph_add_edge(web, "blog", "post", 1.0)
let web = graph_add_edge(web, "post", "home", 1.0)
let web = graph_add_edge(web, "about", "home", 1.0)

let ranks = graph_pagerank(web, 0.85, 50)
show("PageRank scores (damping=0.85, 50 iters):")
show(ranks)
show("(higher = more important page)")

show("")
show("=== All done — core.signal + core.graph ===")
