# DSL-Lang v1.7.0 — core.interp, core.sparse, core.color demo

show "=== core.interp ==="

# Basic utilities
show interp_lerp(0.0, 100.0, 0.25)       # 25.0
show interp_clamp(150.0, 0.0, 100.0)     # 100.0
show interp_smoothstep(0.0, 1.0, 0.5)    # ~0.5

# 1D linear interpolation
let xs = [0.0, 1.0, 2.0, 3.0]
let ys = [0.0, 10.0, 4.0, 8.0]
show interp_linear(xs, ys, 1.5)          # 7.0
show interp_nearest(xs, ys, 0.4)         # 0.0 (nearest to xs[0])
show interp_cubic(xs, ys, 1.5)           # smooth interpolation

# Vectorized interpolation — returns a tensor
let grid = interp_grid_1d(0.0, 3.0, 7)
show grid                                 # [0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0]

# Extrapolation beyond the data range
show interp_extrapolate(xs, ys, 5.0)     # linear extension past x=3

# Signal upsampling
let signal = [1.0, 4.0, 1.0]
let upsampled = interp_resample(signal, 4)
show len(upsampled)                       # (3-1)*4+1 = 9 points

# 2D bilinear interpolation — 4 corner values on unit square
show interp_bilinear(0.0, 1.0, 0.0, 1.0,
                     0.0, 1.0, 1.0, 2.0,
                     0.5, 0.5)            # ~1.0

show "=== core.sparse ==="

# Create sparse matrices (useful for TF-IDF weight matrices, adjacency, etc.)
let sp = sparse_new(4, 4)
let sp = sparse_set(sp, 0, 0, 1.0)
let sp = sparse_set(sp, 1, 3, 5.0)
let sp = sparse_set(sp, 3, 1, 2.0)

show sparse_nnz(sp)        # 3
show sparse_rows(sp)       # 4
show sparse_cols(sp)       # 4
show sparse_get(sp, 1, 3)  # 5.0
show sparse_get(sp, 0, 1)  # 0.0

# Convert to dense tensor for use in matmul, etc.
let dense = sparse_to_dense(sp)
show dense

# Transpose: swaps row/col indices
let spt = sparse_transpose(sp)
show sparse_get(spt, 3, 1)  # 5.0  (was row=1,col=3)

# Scale all entries
let sp_scaled = sparse_scale(sp, 2.0)
show sparse_get(sp_scaled, 0, 0)  # 2.0

# Row and column slices (dense arrays)
let row1 = sparse_row_slice(sp, 1)
show row1   # [0.0, 0.0, 0.0, 5.0]

# Sparse × dense vector multiplication
let v = ones([4])
let result = sparse_matmul_dense(sp, v)
show result  # [1.0, 5.0, 0.0, 2.0]

show "=== core.color ==="

# Scalar color operations
let gray = color_rgb_to_gray(255.0, 128.0, 0.0)
show gray   # ITU-R BT.601 luma

let hsv = color_rgb_to_hsv(255.0, 128.0, 0.0)
show hsv    # [~30°, ~1.0, 1.0]  — orange

let rgb_back = color_hsv_to_rgb(hsv[0], hsv[1], hsv[2])
show rgb_back  # ≈ [255, 128, 0]

# CIE L*a*b* — perceptually uniform color space
let lab = color_rgb_to_lab(200.0, 100.0, 50.0)
show lab
let rgb_from_lab = color_lab_to_rgb(lab[0], lab[1], lab[2])
show rgb_from_lab  # ≈ [200, 100, 50]

# Hex parsing / formatting
let rgb_hex = color_hex_to_rgb("#1E90FF")   # dodger blue
show rgb_hex
show color_rgb_to_hex(rgb_hex[0], rgb_hex[1], rgb_hex[2])  # "#1E90FF"

# Tensor operations (normalized image pipelines)
let img = ones([3])       # normalized [1.0, 1.0, 1.0] white
let dimmed = color_brightness(img, 0.5)
show dimmed   # [0.5, 0.5, 0.5]

let contrasted = color_contrast(dimmed, 2.0)
show contrasted   # (0.5-0.5)*2+0.5 = [0.5, ...]

let inverted = color_invert(img)
show inverted    # [0.0, 0.0, 0.0]

# Normalize / denormalize
let raw_pixels = arange(3) * 85.0
let normalized = color_normalize(raw_pixels)
show normalized  # [0.0, ~0.333, ~0.667]

# RGB → grayscale on a tensor of shape [N, 3]
let pixels = reshape(arange(6), [2, 3])
let gray_pixels = color_grayscale_tensor(pixels)
show gray_pixels  # shape [2]

# Alpha blending
let red = ones([3])
let black = zeros([3])
let blended = color_blend(red, black, 0.3)
show blended   # [0.3, 0.3, 0.3]
