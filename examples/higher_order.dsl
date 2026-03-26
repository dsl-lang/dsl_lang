# Higher-order builtins: map, filter, reduce

# --- map ---
let nums = [1, 2, 3, 4, 5]
show("Original:")
show(nums)

let doubled = map(nums, fn(x) { x * 2 })
show("Doubled:")
show(doubled)

let squares = map(nums, fn(x) { x * x })
show("Squares:")
show(squares)

# --- filter ---
let evens = filter(nums, fn(x) { x % 2 == 0 })
show("Evens:")
show(evens)

let big = filter(nums, fn(x) { x > 3 })
show("Greater than 3:")
show(big)

# --- reduce ---
let sum = reduce(nums, 0, fn(acc, x) { acc + x })
show("Sum:")
show(sum)

let product = reduce(nums, 1, fn(acc, x) { acc * x })
show("Product:")
show(product)

# --- chaining higher-order builtins ---
let data = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]
let even_squares_sum = reduce(
    map(
        filter(data, fn(x) { x % 2 == 0 }),
        fn(x) { x * x }
    ),
    0,
    fn(acc, x) { acc + x }
)
show("Sum of squares of evens (1-10):")
show(even_squares_sum)

# --- pipeline operator (single-arg functions) ---
let result = [10, 20, 30] |> len
show("Length via pipeline:")
show(result)

# --- chaining with strings ---
let names = ["alice", "bob", "charlie", "dave"]
let long_names = filter(names, fn(n) { len(n) > 3 })
show("Names longer than 3 chars:")
show(long_names)

# --- map with to_string ---
let labels = map([1, 2, 3], fn(x) { to_string(x) })
show("As strings:")
show(labels)

# --- reduce to find max ---
let values = [3, 7, 2, 9, 1, 8]
let maximum = reduce(values, 0, fn(best, x) {
    if x > best { x } else { best }
})
show("Maximum:")
show(maximum)
