## core.nn demo — neural network building blocks in DSL-Lang
## Demonstrates: relu, sigmoid, tanh_act, softmax, leaky_relu,
##               linear (dense layer), mse_loss, cross_entropy,
##               dropout, batch_norm

import "core.nn"
import "core.tensor"

# ── Activation functions ──────────────────────────────────────────────────────

let x = tensor([-2.0, -1.0, 0.0, 1.0, 2.0])

show("=== Activation functions ===")

let r = relu(x)
show("relu([-2,-1,0,1,2])     = {r}")

let lr = leaky_relu(x, 0.1)
show("leaky_relu(x, 0.1)      = {lr}")

let s = sigmoid(x)
show("sigmoid(x)              = {s}")

let t = tanh_act(x)
show("tanh_act(x)             = {t}")

let logits = tensor([1.0, 2.0, 3.0])
let probs = softmax(logits)
show("softmax([1,2,3])        = {probs}")

# Sanity check: softmax sums to 1
let total = sum(probs)
show("sum of softmax probs    = {total}")

# ── Linear (dense) layer ──────────────────────────────────────────────────────

show("")
show("=== Linear layer ===")

# A 3 -> 2 dense layer
# weight shape: [3, 2]  (in_features=3, out_features=2)
let weight = tensor([
    0.1, 0.4,
    0.2, 0.5,
    0.3, 0.6
], [3, 2])

let bias = tensor([0.1, -0.1])
let inp  = tensor([1.0, 2.0, 3.0])

let out = linear(inp, weight, bias)
show("linear([1,2,3], W, b)   = {out}")
# Expected: [1*0.1+2*0.2+3*0.3 + 0.1, 1*0.4+2*0.5+3*0.6 - 0.1]
#         = [0.1+0.4+0.9+0.1, 0.4+1.0+1.8-0.1] = [1.5, 3.1]

# Apply relu to layer output
let activated = relu(out)
show("relu(linear output)     = {activated}")

# ── Two-layer MLP forward pass ────────────────────────────────────────────────

show("")
show("=== Two-layer MLP forward pass ===")

# Layer 1: 2 -> 4
let w1 = tensor([
    0.5, -0.3, 0.1, 0.8,
    -0.2, 0.6, 0.4, -0.1
], [2, 4])
let b1 = zeros([4])

# Layer 2: 4 -> 2
let w2 = tensor([
    0.3, 0.7,
    -0.4, 0.2,
    0.6, -0.5,
    0.1, 0.9
], [4, 2])
let b2 = zeros([2])

let input = tensor([0.5, -0.5])

let h1 = relu(linear(input, w1, b1))
show("hidden layer output      = {h1}")

let output = softmax(linear(h1, w2, b2))
show("output probabilities     = {output}")

# ── Loss functions ────────────────────────────────────────────────────────────

show("")
show("=== Loss functions ===")

let predictions = tensor([0.8, 0.1, 0.1])
let targets     = tensor([1.0, 0.0, 0.0])

let mse = mse_loss(predictions, targets)
show("MSE loss                = {mse}")

let ce = cross_entropy(logits, targets)
show("cross_entropy loss      = {ce}")

# Perfect predictions -> near-zero cross entropy
let perfect_logits = tensor([100.0, -100.0, -100.0])
let perfect_ce = cross_entropy(perfect_logits, tensor([1.0, 0.0, 0.0]))
show("cross_entropy (perfect) = {perfect_ce}")

# ── Regularization ────────────────────────────────────────────────────────────

show("")
show("=== Regularization ===")

let features = tensor([1.0, 2.0, 3.0, 4.0])

# Batch normalization
let normed = batch_norm(features)
show("batch_norm([1,2,3,4])   = {normed}")
let normed_mean = mean(normed)
show("mean after batch_norm   = {normed_mean}")

# Dropout at 50% rate (inference-mode: scales by keep probability)
let dropped = dropout(features, 0.5)
show("dropout([1,2,3,4], 0.5) = {dropped}")
