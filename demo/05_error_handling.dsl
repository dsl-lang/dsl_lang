# 05_error_handling.dsl
# Result/Option types, ? propagation, assert, panic

# ── assert and assert_eq ──
let temperature = 36.6
assert(temperature > 0.0, "Temperature must be positive")
assert(temperature < 45.0, "Temperature dangerously high")
show("Temperature {temperature}°C — sanity checks passed")

# ── panic on impossible state ──
fn percentage(part, whole) {
    if whole == 0.0 {
        panic("Cannot compute percentage: whole is zero")
    } else {
        (part / whole) * 100.0
    }
}
show("75 out of 200 = {percentage(75.0, 200.0)}%")

# ── Result-returning functions ──
fn parse_age(s) {
    if s == "25"  { return Result::Ok(25) }
    if s == "30"  { return Result::Ok(30) }
    if s == "0"   { return Result::Err("Age cannot be zero") }
    Result::Err("Cannot parse '{s}' as age")
}

fn validate_user(name, age_str) {
    let age = parse_age(age_str)?   # propagate Err upward
    if len(name) == 0 {
        return Result::Err("Name cannot be empty")
    }
    Result::Ok("User '{name}' (age {age}) is valid")
}

let cases = [
    ["Alice", "25"],
    ["Bob",   "30"],
    ["",      "25"],
    ["Carol", "abc"],
    ["Dave",  "0"],
]

show("User validation results:")
for case in cases {
    let res = validate_user(case[0], case[1])
    match res {
        Ok(msg)  -> show("  OK:  {msg}"),
        Err(e)   -> show("  ERR: {e}"),
    }
}

# ── Option chaining ──
fn find_item(items, target) {
    let mut i = 0
    while i < len(items) {
        if items[i] == target {
            return Option::Some(i)
        }
        i = i + 1
    }
    Option::None
}

fn get_value_at(items, target) {
    let idx = find_item(items, target)?   # propagate None
    Option::Some(items[idx] * 10)
}

let inventory = [5, 12, 7, 9, 3]
show("Inventory: {inventory}")

let targets = [7, 99, 5]
for t in targets {
    match get_value_at(inventory, t) {
        Some(v) -> show("  Found {t} → value*10 = {v}"),
        None    -> show("  {t} not found in inventory"),
    }
}

# ── assert_eq sanity ──
assert_eq(2 + 2, 4, "Math is broken")
assert_eq(len([1, 2, 3]), 3, "len is broken")
show("All assertions passed!")
