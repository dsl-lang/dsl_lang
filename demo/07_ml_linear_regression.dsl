# 07_ml_linear_regression.dsl
# Linear regression from scratch using DSL-Lang's tensor, stats, and autodiff
# Demonstrates: tensors, gradient descent, closures, structs, error handling

import "core.tensor"
import "core.linalg"
import "core.stats"

show("""
=================================
  Linear Regression from Scratch
  y = w*x + b  (gradient descent)
=================================
""")

# ── Dataset: y = 2x + 1 + noise (hand-crafted) ──
let xs = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0]
let ys = [3.1, 5.0, 6.9, 9.1, 11.0, 13.2, 15.1, 17.0, 19.2, 21.1]

let n_samples = len(xs)
show("Dataset size: {n_samples} points")
show("True relationship: y ≈ 2x + 1")

# ── Mean Squared Error ──
fn mse(preds, targets) {
    assert_eq(len(preds), len(targets), "Length mismatch")
    let mut total = 0.0
    let mut i = 0
    while i < len(preds) {
        let diff = preds[i] - targets[i]
        total = total + diff * diff
        i = i + 1
    }
    total / to_float(len(preds))
}

# ── Predict: y_hat = w*x + b for all x ──
fn predict(w, b, x_data) {
    let mut preds = []
    let mut i = 0
    while i < len(x_data) {
        push(preds, w * x_data[i] + b)
        i = i + 1
    }
    preds
}

# ── Compute gradients via finite differences ──
fn grad_w(w, b, x_data, y_data) {
    let eps = 0.0001
    let loss_hi = mse(predict(w + eps, b, x_data), y_data)
    let loss_lo = mse(predict(w - eps, b, x_data), y_data)
    (loss_hi - loss_lo) / (2.0 * eps)
}

fn grad_b(w, b, x_data, y_data) {
    let eps = 0.0001
    let loss_hi = mse(predict(w, b + eps, x_data), y_data)
    let loss_lo = mse(predict(w, b - eps, x_data), y_data)
    (loss_hi - loss_lo) / (2.0 * eps)
}

# ── Training loop ──
let lr           = 0.01
let epochs       = 1000
let log_interval = 100

let mut w = 0.0   # initial weight
let mut b = 0.0   # initial bias

show("Training for {epochs} epochs, lr={lr}")
show("")

let mut epoch = 0
while epoch < epochs {
    let preds = predict(w, b, xs)
    let loss  = mse(preds, ys)

    let dw = grad_w(w, b, xs, ys)
    let db = grad_b(w, b, xs, ys)

    w = w - lr * dw
    b = b - lr * db

    if epoch % log_interval == 0 {
        show("  epoch {epoch}: loss={loss}  w={w}  b={b}")
    }
    epoch = epoch + 1
}

# ── Final results ──
show("")
show("=== Training Complete ===")
show("Learned  : w = {w}, b = {b}")
show("Expected : w ≈ 2.0, b ≈ 1.0")

let final_preds = predict(w, b, xs)
let final_loss  = mse(final_preds, ys)
show("Final MSE: {final_loss}")

# ── Predictions on new data ──
show("")
show("Predictions on new inputs:")
let new_xs = [11.0, 12.0, 15.0, 20.0]
for xi in new_xs {
    let yi = w * xi + b
    let expected = 2.0 * xi + 1.0
    show("  x={xi} → predicted={yi}  (true≈{expected})")
}

# ── Accuracy check ──
let mut close = 0
let mut i = 0
while i < len(final_preds) {
    let err = final_preds[i] - ys[i]
    let abs_err = if err > 0.0 { err } else { -err }
    if abs_err < 0.5 {
        close = close + 1
    }
    i = i + 1
}
show("")
show("Predictions within ±0.5 of target: {close}/{n_samples}")
assert(close >= 8, "Model did not converge well enough")
show("Model quality check passed!")
