# DSL-Lang Standard Library Demo
# Demonstrates core.tensor, core.linalg, core.stats

import "core.tensor"
import "core.linalg"
import "core.stats"

show("=== core.tensor ===")

let t = zeros([2, 3])
show(t)

let r = arange(6)
show(r)

let m = reshape(r, [2, 3])
show(m)

show(transpose(m))
show(eye(3))

show("=== core.linalg ===")

let a = reshape(arange(4), [2, 2])
let b = eye(2)
show(matmul(a, b))

let u = linspace(1.0, 3.0, 3)
let v = linspace(4.0, 6.0, 3)
show(dot(u, v))

show("=== core.stats ===")

let data = linspace(1.0, 10.0, 10)
show(sum(data))
show(mean(data))
show(min_val(data))
show(max_val(data))
show(variance(data))
show(std_dev(data))
