# 02_control_flow.dsl
# if/else, while loops, for loops, match expressions

# ── if / else ──
let score = 87

let grade = if score >= 90 {
    "A"
} else if score >= 80 {
    "B"
} else if score >= 70 {
    "C"
} else {
    "F"
}
show("Score {score} → Grade: {grade}")

# ── while loop: count down ──
let mut n = 5
show("Countdown:")
while n > 0 {
    show("  {n}...")
    n = n - 1
}
show("  Liftoff!")

# ── for loop with range ──
let mut total = 0
for i in range(1, 11) {
    total = total + i
}
show("Sum of 1..10 = {total}")

# ── match expression ──
fn day_name(d) {
    match d {
        1 -> "Monday",
        2 -> "Tuesday",
        3 -> "Wednesday",
        4 -> "Thursday",
        5 -> "Friday",
        6 -> "Saturday",
        7 -> "Sunday",
        _ -> "Invalid day",
    }
}

show(day_name(3))
show(day_name(6))
show(day_name(9))

# ── FizzBuzz ──
show("FizzBuzz 1-20:")
for i in range(1, 21) {
    let out = if i % 15 == 0 {
        "FizzBuzz"
    } else if i % 3 == 0 {
        "Fizz"
    } else if i % 5 == 0 {
        "Buzz"
    } else {
        to_string(i)
    }
    show("  {out}")
}
