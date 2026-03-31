# 10_interp_sparse_color.dsl
# Interpolation, sparse matrices, and color science — DSL-Lang v1.7.0
# Demonstrates: core.interp, core.sparse, core.color

import "core.interp"
import "core.sparse"
import "core.color"
import "core.tensor"
import "core.math"

show("""
====================================
  Interpolation · Sparse Matrices · Color Science
  DSL-Lang v1.7.0 — core.interp + core.sparse + core.color
====================================
""")

# ─────────────────────────────────────────
# PART 1: Interpolation (core.interp)
# ─────────────────────────────────────────
show("=== 1D Interpolation ===")

# Control points: a rough curve sampled at integer positions
let ctrl_x = [0.0, 1.0, 2.0, 3.0, 4.0]
let ctrl_y = [0.0, 2.0, 1.5, 3.0, 2.5]

show("Control points x: {ctrl_x}")
show("Control points y: {ctrl_y}")

# Piecewise linear — fast, exact at knots
show("Linear at x=0.5:  {interp_linear(ctrl_x, ctrl_y, 0.5)}")   # 1.0
show("Linear at x=1.5:  {interp_linear(ctrl_x, ctrl_y, 1.5)}")   # 1.75
show("Linear at x=3.5:  {interp_linear(ctrl_x, ctrl_y, 3.5)}")   # 2.75

# Nearest-neighbour — step function, good for categorical data
show("Nearest at x=0.4: {interp_nearest(ctrl_x, ctrl_y, 0.4)}")  # 0.0 (snaps to x=0)
show("Nearest at x=0.6: {interp_nearest(ctrl_x, ctrl_y, 0.6)}")  # 2.0 (snaps to x=1)

# Natural cubic spline — smooth C2 curve, great for plotting
show("Cubic at x=0.5:   {interp_cubic(ctrl_x, ctrl_y, 0.5)}")
show("Cubic at x=1.5:   {interp_cubic(ctrl_x, ctrl_y, 1.5)}")
show("Cubic at x=3.5:   {interp_cubic(ctrl_x, ctrl_y, 3.5)}")
show("(cubic is smoother than linear — no corners at knots)")

show("")
show("=== Signal Resampling ===")

# Upsample a 5-point signal to 17 points (4× rate increase)
let coarse = [0.0, 1.0, 0.0, -1.0, 0.0]
let fine   = interp_resample(coarse, 4)
show("Original (5 pts): {coarse}")
show("Resampled (17 pts, 4× rate): {fine}")
show("Length: {len(fine)}")   # (5-1)*4 + 1 = 17

show("")
show("=== Uniform Grid Generation ===")

# Generate evenly-spaced query points over a domain
let grid = interp_grid_1d(0.0, 1.0, 11)
show("11-point grid over [0,1]: {grid}")

# Evaluate the cubic interpolant on the full grid
let dense_x = interp_grid_1d(0.0, 4.0, 41)
let mut dense_y = []
let mut gi = 0
while gi < len(dense_x) {
    push(dense_y, interp_cubic(ctrl_x, ctrl_y, dense_x[gi]))
    gi = gi + 1
}
let dense_y_t = tensor(dense_y)
show("Dense cubic curve sampled at 41 pts (first 5): {dense_y_t[0:5]}")

show("")
show("=== Smoothstep & Extrapolation ===")

# Smoothstep: clamp and apply 3t²-2t³ — widely used in animation/shaders
show("smoothstep(0,1, 0.0) = {interp_smoothstep(0.0, 1.0, 0.0)}")   # 0.0
show("smoothstep(0,1, 0.5) = {interp_smoothstep(0.0, 1.0, 0.5)}")   # 0.5
show("smoothstep(0,1, 1.0) = {interp_smoothstep(0.0, 1.0, 1.0)}")   # 1.0
show("smoothstep(0,1, 0.8) = {interp_smoothstep(0.0, 1.0, 0.8)}")   # 0.896 (curved)

# Extrapolation: linear extension beyond the data range
show("Extrapolate at x=-1.0: {interp_extrapolate(ctrl_x, ctrl_y, -1.0)}")
show("Extrapolate at x= 6.0: {interp_extrapolate(ctrl_x, ctrl_y, 6.0)}")

show("")
show("=== 2D Bilinear Interpolation ===")

# Bilinear on a unit square: f(0,0)=0, f(1,0)=1, f(0,1)=1, f(1,1)=2
let f00 = 0.0
let f10 = 1.0
let f01 = 1.0
let f11 = 2.0
show("Corner values: f(0,0)={f00}  f(1,0)={f10}  f(0,1)={f01}  f(1,1)={f11}")
show("bilinear at (0.5, 0.5) = {interp_bilinear(0.0, 1.0, 0.0, 1.0, f00, f10, f01, f11, 0.5, 0.5)}")  # 1.0
show("bilinear at (0.25, 0.0) = {interp_bilinear(0.0, 1.0, 0.0, 1.0, f00, f10, f01, f11, 0.25, 0.0)}") # 0.25

# ─────────────────────────────────────────
# PART 2: Sparse Matrices (core.sparse)
# ─────────────────────────────────────────
show("")
show("=== Sparse Matrix Construction (COO format) ===")

# Adjacency-style 5×5 sparse matrix (most entries are zero)
let sp = sparse_new(5, 5)
let sp = sparse_set(sp, 0, 0, 1.0)
let sp = sparse_set(sp, 0, 4, 3.0)
let sp = sparse_set(sp, 1, 2, 2.5)
let sp = sparse_set(sp, 2, 1, 4.0)
let sp = sparse_set(sp, 3, 3, 7.0)
let sp = sparse_set(sp, 4, 0, 0.5)

show("Matrix size: {sparse_rows(sp)} × {sparse_cols(sp)}")
show("Non-zero entries (nnz): {sparse_nnz(sp)}")
show("Density: {to_float(sparse_nnz(sp)) / to_float(sparse_rows(sp) * sparse_cols(sp))}")

show("sp[1,2] = {sparse_get(sp, 1, 2)}")   # 2.5
show("sp[0,1] = {sparse_get(sp, 0, 1)}")   # 0.0 (not stored)

show("")
show("=== Convert to Dense ===")
let dense = sparse_to_dense(sp)
show("Dense representation:")
show(dense)

show("")
show("=== Sparse Operations ===")

# Scale all non-zero entries
let sp_scaled = sparse_scale(sp, 2.0)
show("After scaling by 2.0:")
show("  sp_scaled[0,0] = {sparse_get(sp_scaled, 0, 0)}")  # 2.0
show("  sp_scaled[1,2] = {sparse_get(sp_scaled, 1, 2)}")  # 5.0
show("  sp_scaled[0,1] = {sparse_get(sp_scaled, 0, 1)}")  # 0.0

# Transpose
let sp_t = sparse_transpose(sp)
show("Transposed — sp_t[2,1] (was sp[1,2]=2.5): {sparse_get(sp_t, 2, 1)}")
show("            sp_t[4,0] (was sp[0,4]=3.0):   {sparse_get(sp_t, 4, 0)}")

# Row slice (returns a dense array)
let row0 = sparse_row_slice(sp, 0)
show("Row 0 as dense: {row0}")   # [1.0, 0.0, 0.0, 0.0, 3.0]

# Add two sparse matrices
let sp2 = sparse_new(5, 5)
let sp2 = sparse_set(sp2, 0, 0, 10.0)   # overlaps with sp[0,0]
let sp2 = sparse_set(sp2, 2, 4, 9.0)    # new entry
let sp_sum = sparse_add(sp, sp2)
show("sp + sp2 at [0,0] (1.0+10.0): {sparse_get(sp_sum, 0, 0)}")  # 11.0
show("sp + sp2 at [2,4] (0+9.0):    {sparse_get(sp_sum, 2, 4)}")  # 9.0

# Round-trip: dense → sparse → back to dense
let identity_dense = eye(4)
let sp_eye = sparse_from_dense(identity_dense)
show("Sparse identity nnz: {sparse_nnz(sp_eye)}")    # 4
let back = sparse_to_dense(sp_eye)
show("Recovered identity:")
show(back)

show("")
show("=== Sparse Matrix-Vector Multiply ===")

# Efficient SpMV: sp @ v without materializing the full dense matrix
let v = ones([5])
let result = sparse_matmul_dense(sp, v)
show("sp @ [1,1,1,1,1] = {result}")
# row 0: 1+3=4, row 1: 2.5, row 2: 4, row 3: 7, row 4: 0.5

# ─────────────────────────────────────────
# PART 3: Color Science (core.color)
# ─────────────────────────────────────────
show("")
show("=== Color Space Conversions ===")

# RGB → HSV (Hue-Saturation-Value)
let orange_r = 255.0
let orange_g = 128.0
let orange_b = 0.0
let hsv = color_rgb_to_hsv(orange_r, orange_g, orange_b)
show("RGB (255, 128, 0) → HSV: {hsv}")
show("  Hue ≈ 30° (orange), Saturation = 1.0, Value = 1.0")

# Round-trip: HSV → RGB
let rgb_back = color_hsv_to_rgb(hsv[0], hsv[1], hsv[2])
show("HSV → RGB: {rgb_back}")
show("  (expected ≈ [255, 128, 0])")

# RGB → CIE L*a*b* (perceptually uniform)
let lab = color_rgb_to_lab(200.0, 100.0, 50.0)
show("")
show("RGB (200, 100, 50) → CIE L*a*b*: {lab}")
show("  L* = lightness, a* = green↔red axis, b* = blue↔yellow axis")

let rgb_from_lab = color_lab_to_rgb(lab[0], lab[1], lab[2])
show("L*a*b* → RGB (round-trip): {rgb_from_lab}")

# Hex color parsing
show("")
show("=== Hex Color Parsing ===")
let dodger_blue = color_hex_to_rgb("#1E90FF")
show("#1E90FF → RGB: {dodger_blue}")
let hex_back = color_rgb_to_hex(dodger_blue[0], dodger_blue[1], dodger_blue[2])
show("RGB → hex: {hex_back}")

let coral = color_hex_to_rgb("#FF6B6B")
show("#FF6B6B (coral) → RGB: {coral}")

show("")
show("=== Grayscale Conversion ===")
# ITU-R BT.601 luma formula: Y = 0.299R + 0.587G + 0.114B
let gray_orange = color_rgb_to_gray(255.0, 128.0, 0.0)
let gray_white  = color_rgb_to_gray(255.0, 255.0, 255.0)
let gray_black  = color_rgb_to_gray(0.0, 0.0, 0.0)
show("gray(255,128,0) = {gray_orange}")   # ~111
show("gray(255,255,255) = {gray_white}")  # 255
show("gray(0,0,0)       = {gray_black}")  # 0

show("")
show("=== Tensor-Level Image Operations ===")

# Simulate a tiny 3-pixel "image" in normalized [0,1] RGB format
let red_norm   = tensor([1.0, 0.0, 0.0])
let green_norm = tensor([0.0, 1.0, 0.0])
let blue_norm  = tensor([0.0, 0.0, 1.0])

# Normalize raw uint8 pixel values to [0,1]
let raw_pixel = tensor([200.0, 100.0, 50.0])
let norm_pixel = color_normalize(raw_pixel)
show("Normalize [200, 100, 50] → {norm_pixel}")

# Denormalize back to [0, 255]
let raw_again = color_denormalize(norm_pixel)
show("Denormalize → {raw_again}")

# Brightness: multiply by factor
let dim = color_brightness(red_norm, 0.5)
show("Dim red by 0.5: {dim}")      # [0.5, 0.0, 0.0]
let bright = color_brightness(dim, 3.0)
show("Brighten back x3: {bright}") # clamped to 1.0

# Contrast: (x - 0.5) * factor + 0.5 per channel
let mid_gray = tensor([0.5, 0.5, 0.5])
let contrast_mid = color_contrast(mid_gray, 2.0)
show("Contrast x2 of mid gray: {contrast_mid}")  # [0.5, 0.5, 0.5]
let light = tensor([0.8, 0.8, 0.8])
let contrast_light = color_contrast(light, 2.0)
show("Contrast x2 of [0.8,0.8,0.8]: {contrast_light}")

# Invert: 1.0 - each channel
let inverted_red = color_invert(red_norm)
show("Invert red [1,0,0] → {inverted_red}")   # [0.0, 1.0, 1.0] = cyan

# Alpha blending: out = alpha*fg + (1-alpha)*bg
let fg = tensor([1.0, 0.0, 0.0])   # red foreground
let bg = tensor([0.0, 0.0, 1.0])   # blue background
let blended_30 = color_blend(fg, bg, 0.3)
let blended_70 = color_blend(fg, bg, 0.7)
show("Blend red/blue at alpha=0.3: {blended_30}")  # mostly blue
show("Blend red/blue at alpha=0.7: {blended_70}")  # mostly red

show("")
show("=== Grayscale on Pixel Tensor ===")

# batch of normalized RGB pixels: shape [4, 3]
let pixels = tensor([1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0], [4, 3])   # red, green, blue, white
let gray_batch = color_grayscale_tensor(pixels)
show("Per-pixel grayscale [4 pixels]:")
show(gray_batch)
show("  (red≈0.299, green≈0.587, blue≈0.114, white=1.0)")

show("")
show("=== Practical Pipeline: Normalize → Adjust → Grayscale ===")

# Simulate an image preprocessing step
let raw_image = tensor([200.0, 150.0, 100.0, 50.0, 200.0, 255.0, 128.0, 128.0, 128.0], [3, 3])
show("Raw image (3 pixels, uint8 scale):")
show(raw_image)

# Step 1: normalize each row (pixel) independently
let mut norm_flat = []
let mut pi = 0
while pi < 3 {
    let pix = tensor([raw_image[pi][0], raw_image[pi][1], raw_image[pi][2]])
    let np = color_normalize(pix)
    push(norm_flat, np[0])
    push(norm_flat, np[1])
    push(norm_flat, np[2])
    pi = pi + 1
}
let norm_img = tensor(norm_flat, [3, 3])
show("Normalized to [0,1]:")
show(norm_img)

# Step 2: bump contrast
let mut contrast_flat = []
let mut ci = 0
while ci < 3 {
    let pix = tensor([norm_img[ci][0], norm_img[ci][1], norm_img[ci][2]])
    let cp = color_contrast(pix, 1.5)
    push(contrast_flat, cp[0])
    push(contrast_flat, cp[1])
    push(contrast_flat, cp[2])
    ci = ci + 1
}
show("After contrast 1.5x:")
show(tensor(contrast_flat, [3, 3]))

# Step 3: grayscale
let final_gray = color_grayscale_tensor(norm_img)
show("Grayscale luminance values:")
show(final_gray)

show("")
show("=== All done — core.interp + core.sparse + core.color ===")
