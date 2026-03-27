# 06_tensors_stats.dsl
# Native tensor ops, linear algebra, and statistics — DSL-Lang's ML core

import "core.tensor"
import "core.linalg"
import "core.stats"

show("=== Tensor Creation ===")

let v = arange(6)          # [0, 1, 2, 3, 4, 5]
show("arange(6): {v}")

let z = zeros([2, 3])      # 2×3 zero matrix
show("zeros([2,3]):")
show(z)

let o = ones([3, 3])       # 3×3 ones
show("ones([3,3]):")
show(o)

let I = eye(4)             # 4×4 identity
show("eye(4):")
show(I)

show("=== Reshape & Transpose ===")

let m = reshape(arange(6), [2, 3])
show("reshape(arange(6), [2,3]):")
show(m)

let mt = transpose(m)
show("transpose:")
show(mt)

show("=== Element-wise Ops & Broadcasting ===")

let a = reshape(arange(4), [2, 2])
let b = reshape(arange(4), [2, 2])
show("a + b:")
show(a + b)
show("a * b:")
show(a * b)

# Broadcasting: add a row vector to every row of a matrix
let row = reshape(arange(2), [1, 2])
show("a + row (broadcast):")
show(a + row)

show("=== Matrix Multiplication ===")

let X = reshape(linspace(1.0, 4.0, 4), [2, 2])
let Y = eye(2)
show("X @ I = X:")
show(matmul(X, Y))

# Dot product of two vectors
let u = linspace(1.0, 4.0, 4)
let w = linspace(2.0, 5.0, 4)
show("dot([1,2,3,4], [2,3,4,5]) = {dot(u, w)}")

show("=== Statistics ===")

let data = linspace(1.0, 20.0, 20)
show("data: {data}")
show("sum    = {sum(data)}")
show("mean   = {mean(data)}")
show("min    = {min_val(data)}")
show("max    = {max_val(data)}")
show("std    = {std_dev(data)}")
show("var    = {variance(data)}")

show("=== Tensor Slicing ===")

let t = reshape(arange(9), [3, 3])
show("3×3 matrix:")
show(t)

# Row 0
let row0 = t[0]
show("t[0] (first row): {row0}")

# Slice first two rows
let sub = t[0:2]
show("t[0:2] (first 2 rows):")
show(sub)
