## Demo: core.random — Seeded random number generation for ML reproducibility

# Set a seed for full reproducibility — one call seeds everything
random_seed(42)

# --- Scalar sampling ---
let u = random_uniform(0.0, 1.0)
show("Uniform sample: " + to_string(u))

let n = random_normal(0.0, 1.0)
show("Normal sample: " + to_string(n))

let i = random_int(0, 100)
show("Random int in [0,100): " + to_string(i))

let e = random_exponential(1.0)
show("Exponential sample (rate=1): " + to_string(e))

let b = random_bernoulli(0.7)
show("Bernoulli(p=0.7): " + to_string(b))

# --- Array operations ---
let data = [10, 20, 30, 40, 50]
let chosen = random_choice(data, 3)
show("Random choice (3 items): " + to_string(chosen))

let shuffled = random_shuffle(data)
show("Shuffled: " + to_string(shuffled))

# --- Tensor weight initialization (key for neural network training) ---
let weights = random_normal_tensor([4, 8], 0.0, 0.01)
show("Weight matrix shape: " + to_string(tensor_shape(weights)))

let biases = random_uniform_tensor([4], -0.1, 0.1)
show("Bias vector shape: " + to_string(tensor_shape(biases)))

# --- Reproducibility: same seed → same sequence ---
random_seed(42)
let first_run = random_int(0, 1000)
random_seed(42)
let second_run = random_int(0, 1000)
show("Reproducible (first == second): " + to_string(first_run == second_run))
