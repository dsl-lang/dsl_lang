# 09_advanced_linalg.dsl
# Advanced linear algebra — DSL-Lang v1.6.0
# Demonstrates: core.linalg extended (LU, QR, SVD, solve, det, inv, norm, eig)

import "core.linalg"
import "core.tensor"
import "core.math"

show("""
====================================
  Advanced Linear Algebra
  DSL-Lang v1.6.0 — core.linalg extended
====================================
""")

# ─────────────────────────────────────────
# 1. Determinant & Inverse
# ─────────────────────────────────────────
show("=== Determinant & Inverse ===")

# 2×2 invertible matrix A = [[3,8],[4,6]]
let A = tensor([3.0, 8.0, 4.0, 6.0], [2, 2])
show("A:")
show(A)
let det_A = det(A)
show("det(A) = {det_A}")         # 3*6 - 8*4 = 18 - 32 = -14

let A_inv = inv(A)
show("inv(A):")
show(A_inv)

# Verify: A @ inv(A) ≈ I
let check = matmul(A, A_inv)
show("A @ inv(A) (should be I):")
show(check)

# 3×3 system
let B = tensor([2.0, 1.0, 0.0, 0.0, 3.0, 1.0, 0.0, 0.0, 4.0], [3, 3])
show("")
show("B (upper triangular):")
show(B)
let det_B = det(B)
show("det(B) = {det_B}")          # 2 * 3 * 4 = 24 (product of diagonal)

# ─────────────────────────────────────────
# 2. Solving Linear Systems  Ax = b
# ─────────────────────────────────────────
show("")
show("=== Solving Linear Systems: Ax = b ===")

# System: 2x + y = 5, -x + 3y = 7  → x=8/7, y=19/7
let M = tensor([2.0, 1.0, -1.0, 3.0], [2, 2])
let b_vec = tensor([5.0, 7.0])
let x_sol = solve(M, b_vec)
show("System: 2x + y = 5,  -x + 3y = 7")
show("Solution x: {x_sol}")
show("Verify Mx (should be [5, 7]):")
let verify = matmul(M, reshape(x_sol, [2, 1]))
show(verify)

# Diagonal system: solution should be [1,2,3]
let A3 = tensor([1.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 3.0], [3, 3])
let b3 = tensor([1.0, 4.0, 9.0])
let x3 = solve(A3, b3)
show("Diagonal system solution (expected [1,2,3]): {x3}")

# ─────────────────────────────────────────
# 3. LU Decomposition
# ─────────────────────────────────────────
show("")
show("=== LU Decomposition ===")

let C = tensor([2.0, 1.0, 1.0, 4.0, 3.0, 3.0, 8.0, 7.0, 9.0], [3, 3])
show("C:")
show(C)
let lu_result = lu_decomp(C)
let L = lu_result[0]
let U = lu_result[1]
show("L (lower triangular):")
show(L)
show("U (upper triangular):")
show(U)
# Verify: L @ U ≈ C (ignoring row permutation for this demo)
let LU = matmul(L, U)
show("L @ U (approx C up to row permutation):")
show(LU)

# ─────────────────────────────────────────
# 4. QR Decomposition
# ─────────────────────────────────────────
show("")
show("=== QR Decomposition ===")

# Tall matrix for least-squares regression basis (4×2)
let X_design = tensor([1.0, 1.0, 1.0, 2.0, 1.0, 3.0, 1.0, 4.0], [4, 2])
show("Design matrix X (4x2, [1, x]):")
show(X_design)
let qr_result = qr_decomp(X_design)
let Q = qr_result[0]
let R = qr_result[1]
show("Q (orthogonal):")
show(Q)
show("R (upper triangular):")
show(R)
# Verify Q is orthogonal: Q^T @ Q ≈ I
let QtQ = matmul(transpose(Q), Q)
show("Q^T @ Q (should be approx I):")
show(QtQ)

# ─────────────────────────────────────────
# 5. Singular Value Decomposition (SVD)
# ─────────────────────────────────────────
show("")
show("=== Singular Value Decomposition (SVD) ===")

let D = tensor([1.0, 2.0, 3.0, 4.0, 5.0, 6.0], [3, 2])
show("D (3x2):")
show(D)
let svd_result = svd(D)
let U_svd = svd_result[0]
let S_svd = svd_result[1]    # singular values (1-D tensor)
let Vt    = svd_result[2]    # V^T
show("Singular values S: {S_svd}")
show("U (left singular vectors):")
show(U_svd)
show("V^T (right singular vectors transposed):")
show(Vt)

# ─────────────────────────────────────────
# 6. Matrix Norms
# ─────────────────────────────────────────
show("")
show("=== Matrix & Vector Norms ===")

let v_norm = [3.0, 4.0]
show("v = [3, 4]")
let euclidean = norm(v_norm)
show("Euclidean norm of v = {euclidean}")    # 5.0

let E = tensor([1.0, 2.0, 3.0, 4.0], [2, 2])
let fro = norm_fro(E)
show("Frobenius norm of [[1,2],[3,4]] = {fro}")  # sqrt(1+4+9+16) = sqrt(30) ≈ 5.477

# ─────────────────────────────────────────
# 7. Eigenvalues (Symmetric Matrices)
# ─────────────────────────────────────────
show("")
show("=== Eigendecomposition (Symmetric) ===")

# Covariance-like symmetric matrix [[4,2],[2,3]]
let Sym = tensor([4.0, 2.0, 2.0, 3.0], [2, 2])
show("Symmetric matrix S:")
show(Sym)
let eig_result = eig_symmetric(Sym)
let eigenvalues  = eig_result[0]
let eigenvectors = eig_result[1]
show("Eigenvalues lambda: {eigenvalues}")
show("Eigenvectors matrix (rows = eigenvectors):")
show(eigenvectors)

# Verify: S @ v ≈ λ * v for first eigenpair
let lam0 = eigenvalues[0]
let ev0  = eigenvectors[0]   # first eigenvector (row of eigenvectors tensor)
let Sv0  = matmul(Sym, reshape(ev0, [2, 1]))
show("S @ v0:")
show(Sv0)
let lam0_ev0_0 = lam0 * ev0[0]
let lam0_ev0_1 = lam0 * ev0[1]
show("lambda0 * v0 = [{lam0_ev0_0}, {lam0_ev0_1}]")
show("(should match up to sign)")

# PCA intuition: principal components = eigenvectors of covariance matrix
show("")
show("PCA intuition: eigenvectors are the principal axes of the data distribution.")
show("Larger eigenvalue => more variance explained along that direction.")

# ─────────────────────────────────────────
# 8. Practical example: Least-Squares Fit
# ─────────────────────────────────────────
show("")
show("=== Least-Squares Linear Regression via Normal Equations ===")

# Fit y = w0 + w1*x to data using (X^T X)^{-1} X^T y
let x_data = [1.0, 2.0, 3.0, 4.0, 5.0]
let y_data = [2.1, 3.9, 6.2, 7.8, 10.1]   # approx 2x + 0.1 (slight noise)

# Build design matrix [1, x] as flat data then reshape
let X_mat = tensor([1.0, 1.0, 1.0, 2.0, 1.0, 3.0, 1.0, 4.0, 1.0, 5.0], [5, 2])
show("Design matrix X (5x2):")
show(X_mat)

let Xt   = transpose(X_mat)
let XtX  = matmul(Xt, X_mat)
let Xty  = matmul(Xt, reshape(tensor(y_data), [5, 1]))
let XtX_inv = inv(XtX)
let w    = matmul(XtX_inv, Xty)
show("Fitted weights [bias, slope]:")
show(w)
show("Expected: slope approx 2.0, bias approx 0.1")

show("")
show("=== All done — core.linalg extended ===")
