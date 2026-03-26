## Error handling demo: ?, panic, assert, assert_eq — DSL-Lang v1.2.0

# assert and assert_eq builtins
let x = 42
assert(x > 0, "x must be positive")
assert_eq(x, 42, "x should be 42")
show("Assertions passed")

# panic to halt with a message
fn check_positive(n) {
  if n < 0 {
    panic("Expected positive number, got {n}")
  }
  n * 2
}
show(check_positive(10))

# Result propagation with ?
fn parse_number(s) {
  # Simulate a fallible parse: only accept "42"
  if s == "42" {
    Result::Ok(42)
  } else {
    Result::Err("not a number: {s}")
  }
}

fn double_parse(s) {
  let n = parse_number(s)?   # propagates Err upward if parse fails
  Result::Ok(n * 2)
}

let good = double_parse("42")
let bad  = double_parse("abc")

match good {
  Ok(v)  -> show("Good result: {v}"),
  Err(e) -> show("Error: {e}"),
}

match bad {
  Ok(v)  -> show("Good result: {v}"),
  Err(e) -> show("Propagated error: {e}"),
}

# Option propagation with ?
fn find_first(arr, target) {
  let mut i = 0
  while i < len(arr) {
    if arr[i] == target {
      return Option::Some(i)
    }
    i = i + 1
  }
  Option::None
}

fn double_index(arr, target) {
  let idx = find_first(arr, target)?   # propagates None upward
  Option::Some(idx * 2)
}

let data = [10, 20, 30, 40]
match double_index(data, 20) {
  Some(v) -> show("Double index: {v}"),
  None    -> show("Not found"),
}
match double_index(data, 99) {
  Some(v) -> show("Double index: {v}"),
  None    -> show("Not found (propagated None)"),
}
