# 01_hello_world.dsl
# The simplest DSL-Lang program — variables, strings, arithmetic

let name = "World"
show("Hello, {name}!")

let x = 10
let y = 3
show("x = {x}, y = {y}")
show("x + y = {x + y}")
show("x * y = {x * y}")
show("x / y = {x / y}")
show("x % y = {x % y}")

let pi = 3.14159
let radius = 5.0
let area = pi * radius * radius
show("Circle area (r={radius}): {area}")
