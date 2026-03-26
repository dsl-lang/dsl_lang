## core.optim demo — gradient-descent optimizers in DSL-Lang
## Demonstrates: sgd_step, adam_init, adam_step, clip_grad, l2_reg
## Shows a complete training loop minimizing a simple quadratic loss.

import "core.nn"
import "core.optim"
import "core.tensor"

# ── SGD: minimize f(w) = (w - 3)^2 ──────────────────────────────────────────
# Gradient: df/dw = 2*(w - 3)
# At optimum w* = 3.0

show("=== SGD: minimize (w - 3)^2 ===")

let mut w_sgd = tensor([0.0])   # start at 0
let lr_sgd    = 0.1

let mut step = 0
while step < 30 {
    let grad = tensor([2.0 * (w_sgd[0] - 3.0)])
    let w_sgd = sgd_step(w_sgd, grad, lr_sgd)
    let step = step + 1
}

show("SGD result (expect ~3.0): {w_sgd}")

# ── SGD with gradient clipping ────────────────────────────────────────────────

show("")
show("=== SGD with gradient clipping (max_norm=1.0) ===")

let mut w_clip = tensor([0.0])

let mut step2 = 0
while step2 < 30 {
    let raw_grad = tensor([2.0 * (w_clip[0] - 3.0)])
    let clipped  = clip_grad(raw_grad, 1.0)
    let w_clip   = sgd_step(w_clip, clipped, lr_sgd)
    let step2    = step2 + 1
}

show("SGD+clip result (expect ~3.0): {w_clip}")

# ── SGD with L2 regularization ────────────────────────────────────────────────

show("")
show("=== SGD with L2 regularization (lambda=0.5) ===")
# Loss = (w - 3)^2 + 0.5 * ||w||^2 / 2
# dLoss/dw = 2*(w-3) + 0.5*w
# Optimum: 2*w - 6 + 0.5*w = 0 -> w* = 6/2.5 = 2.4

let mut w_l2 = tensor([0.0])
let lambda   = 0.5

let mut step3 = 0
while step3 < 50 {
    let data_grad = tensor([2.0 * (w_l2[0] - 3.0)])
    let reg_grad  = tensor([lambda * w_l2[0]])    # gradient of L2 term
    let total_grad = tensor([data_grad[0] + reg_grad[0]])
    let w_l2 = sgd_step(w_l2, total_grad, 0.05)
    let step3 = step3 + 1
}

show("SGD+L2 result (expect ~2.4): {w_l2}")
let penalty = l2_reg(w_l2, lambda)
show("L2 penalty at solution:     {penalty}")

# ── Adam: minimize f(w) = (w - 5)^2 ─────────────────────────────────────────

show("")
show("=== Adam: minimize (w - 5)^2 ===")

let mut w_adam = tensor([0.0])
let lr_adam    = 0.1
let mut state  = adam_init(w_adam)

let mut step4 = 0
while step4 < 100 {
    let grad   = tensor([2.0 * (w_adam[0] - 5.0)])
    let result = adam_step(w_adam, grad, state, lr_adam, step4 + 1)
    let w_adam = result[0]
    let state  = result[1]
    let step4  = step4 + 1
}

show("Adam result (expect ~5.0): {w_adam}")

# ── Adam: multi-parameter optimization ───────────────────────────────────────

show("")
show("=== Adam: minimize (w0 - 2)^2 + (w1 + 1)^2 ===")
# Optimum: w* = [2.0, -1.0]

let mut params = tensor([0.0, 0.0])
let mut mstate = adam_init(params)

let mut step5 = 0
while step5 < 200 {
    let g0 = 2.0 * (params[0] - 2.0)
    let g1 = 2.0 * (params[1] + 1.0)
    let grad    = tensor([g0, g1])
    let res     = adam_step(params, grad, mstate, 0.05, step5 + 1)
    let params  = res[0]
    let mstate  = res[1]
    let step5   = step5 + 1
}

show("Adam multi-param (expect [2.0, -1.0]): {params}")

# ── Complete training loop: 1-layer linear regression ────────────────────────

show("")
show("=== Linear regression with Adam optimizer ===")
# Fit: y = 2*x + 1  (true weight=2, true bias=1)
# Dataset: 4 points

let xs = tensor([1.0, 2.0, 3.0, 4.0])
let ys = tensor([3.0, 5.0, 7.0, 9.0])   # y = 2x + 1

# Parameters: weight (scalar stored in tensor), bias (scalar stored in tensor)
let mut weight = tensor([0.0])
let mut bias   = tensor([0.0])
let mut w_state = adam_init(weight)
let mut b_state = adam_init(bias)
let lr_reg = 0.1

let mut epoch = 0
while epoch < 100 {
    # Forward pass: predictions = weight * xs + bias
    # MSE gradient (analytical, hand-coded for this 1D case):
    #   dL/dw = 2/n * sum((pred - y) * x)
    #   dL/db = 2/n * sum(pred - y)
    let n = 4.0
    let w_val = weight[0]
    let b_val = bias[0]

    # Compute residuals
    let r0 = w_val * xs[0] + b_val - ys[0]
    let r1 = w_val * xs[1] + b_val - ys[1]
    let r2 = w_val * xs[2] + b_val - ys[2]
    let r3 = w_val * xs[3] + b_val - ys[3]

    let dw = 2.0 / n * (r0 * xs[0] + r1 * xs[1] + r2 * xs[2] + r3 * xs[3])
    let db = 2.0 / n * (r0 + r1 + r2 + r3)

    let w_res = adam_step(weight, tensor([dw]), w_state, lr_reg, epoch + 1)
    let b_res = adam_step(bias,   tensor([db]), b_state, lr_reg, epoch + 1)

    let weight  = w_res[0]
    let w_state = w_res[1]
    let bias    = b_res[0]
    let b_state = b_res[1]

    let epoch = epoch + 1
}

show("Fitted weight (expect ~2.0): {weight}")
show("Fitted bias   (expect ~1.0): {bias}")

# Final loss
let pred0 = weight[0] * 1.0 + bias[0]
let pred1 = weight[0] * 2.0 + bias[0]
let pred2 = weight[0] * 3.0 + bias[0]
let pred3 = weight[0] * 4.0 + bias[0]
let preds = tensor([pred0, pred1, pred2, pred3])
let final_loss = mse_loss(preds, ys)
show("Final MSE loss            : {final_loss}")
