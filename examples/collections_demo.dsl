## Demo for core.collections — collection utilities similar to Python's collections + itertools
import "core.collections"

let nums   = [3, 1, 4, 1, 5, 9, 2, 6, 5, 3, 5]
let words  = ["apple", "banana", "cherry", "apple", "banana", "apple"]

# ── counter: sorted by most-frequent ──────────────────────────────────────────
show("counter(words):")
let cnt = counter(words)
for pair in cnt {
    show("  {pair[0]} => {pair[1]}")
}

# ── frequency: preserves insertion order ──────────────────────────────────────
show("frequency(nums):")
let freq = frequency(nums)
for pair in freq {
    show("  {pair[0]} => {pair[1]}")
}

# ── unique ─────────────────────────────────────────────────────────────────────
show("unique: {unique(nums)}")

# ── chunk and windows ──────────────────────────────────────────────────────────
let arr = [1, 2, 3, 4, 5, 6, 7]
show("chunk 3: {chunk(arr, 3)}")
show("windows 3: {windows(arr, 3)}")

# ── take and drop ──────────────────────────────────────────────────────────────
show("take 4:   {take(arr, 4)}")
show("drop_n 4: {drop_n(arr, 4)}")

# ── take_while and drop_while ──────────────────────────────────────────────────
show("take_while < 5: {take_while(arr, fn(x) -> x < 5)}")
show("drop_while < 5: {drop_while(arr, fn(x) -> x < 5)}")

# ── partition ──────────────────────────────────────────────────────────────────
let parts = partition(arr, fn(x) -> x % 2 == 0)
show("evens: {parts[0]}")
show("odds:  {parts[1]}")

# ── zip and unzip ──────────────────────────────────────────────────────────────
let a = [1, 2, 3]
let b = ["x", "y", "z"]
let zipped = zip_arrays(a, b)
show("zipped: {zipped}")
let unzipped = unzip(zipped)
show("unzipped[0]: {unzipped[0]}")
show("unzipped[1]: {unzipped[1]}")

# ── interleave ─────────────────────────────────────────────────────────────────
show("interleave: {interleave([1,2,3], ["a","b","c"])}")

# ── flatten_deep ───────────────────────────────────────────────────────────────
let nested = [[1,2],[3,[4,5]],[6]]
show("flatten_deep: {flatten_deep(nested)}")

# ── enumerate_array ────────────────────────────────────────────────────────────
let fruits = ["apple", "banana", "cherry"]
show("enumerate:")
for pair in enumerate_array(fruits) {
    show("  [{pair[0]}] {pair[1]}")
}

# ── sorted_by_key ──────────────────────────────────────────────────────────────
let people = ["Charlie", "Alice", "Bob", "Diana"]
let sorted  = sorted_by_key(people, fn(name) -> name)
show("sorted: {sorted}")

# ── min_by / max_by ────────────────────────────────────────────────────────────
let scores = [[90, "Alice"], [75, "Bob"], [95, "Charlie"]]
let best   = max_by(scores, fn(s) -> s[0])
let worst  = min_by(scores, fn(s) -> s[0])
show("top scorer:    {best[1]} ({best[0]})")
show("lowest scorer: {worst[1]} ({worst[0]})")

# ── group_by ───────────────────────────────────────────────────────────────────
let items = [1, 2, 3, 4, 5, 6, 7, 8]
let groups = group_by(items, fn(x) -> if x % 2 == 0 { "even" } else { "odd" })
show("group_by even/odd:")
for g in groups {
    show("  {g[0]}: {g[1]}")
}

# ── dict ───────────────────────────────────────────────────────────────────────
let mut d = dict_new()
d = dict_set(d, "name", "Alice")
d = dict_set(d, "age",  30)
d = dict_set(d, "lang", "DSL-Lang")

show("dict keys:   {dict_keys(d)}")
show("dict values: {dict_values(d)}")
show("name:  {dict_get(d, "name")}")
show("age:   {dict_get(d, "age")}")
show("has 'lang':  {dict_has(d, "lang")}")
show("has 'email': {dict_has(d, "email")}")

# Update a key
d = dict_set(d, "age", 31)
show("updated age: {dict_get(d, "age")}")
