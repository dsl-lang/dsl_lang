## Demo for core.string — string utilities similar to Python's str methods
import "core.string"

let s = "  Hello, World!  "

# Stripping whitespace
show("strip:   '{str_strip(s)}'")
show("lstrip:  '{str_lstrip(s)}'")
show("rstrip:  '{str_rstrip(s)}'")

# Case transforms
let clean = str_strip(s)
show("upper:      {str_upper(clean)}")
show("lower:      {str_lower(clean)}")
show("capitalize: {str_capitalize("hello world")}")

# Searching
show("find 'World': {str_find(clean, "World")}")
show("find 'xyz':   {str_find(clean, "xyz")}")
show("contains 'Hello': {str_contains(clean, "Hello")}")
show("startswith 'Hello': {str_startswith(clean, "Hello")}")
show("endswith '!': {str_endswith(clean, "!")}")

# Splitting and joining
let csv = "one,two,three,four"
let parts = str_split(csv, ",")
show("split by ',': {parts}")
show("join with ' | ': {str_join(parts, " | ")}")

let sentence = "the quick brown fox"
let words = str_words(sentence)
show("words: {words}")

# Replacing and counting
show("replace: {str_replace(clean, "World", "DSL-Lang")}")
show("count 'l': {str_count(clean, "l")}")

# Padding
show("pad_left  10 '0': '{str_pad_left("42", 10, "0")}'")
show("pad_right 10 '-': '{str_pad_right("hi", 10, "-")}'")

# Repeating and reversing
show("repeat 'ab' 4: {str_repeat("ab", 4)}")
show("reverse 'hello': {str_reverse("hello")}")

# Type checks
show("is_numeric '123.4': {str_is_numeric("123.4")}")
show("is_numeric 'abc':   {str_is_numeric("abc")}")
show("is_alpha 'Hello':   {str_is_alpha("Hello")}")

# Characters and lines
let chars = str_chars("abc")
show("chars of 'abc': {chars}")

let multiline = "line1\nline2\nline3"
let lines = str_lines(multiline)
show("lines: {lines}")

# Bytes round-trip
let bytes = str_to_bytes("Hi!")
show("bytes of 'Hi!': {bytes}")
show("back to string: {str_from_bytes(bytes)}")

# Truncate
show("trim_to 5: '{str_trim_to("Hello, World!", 5)}'")
