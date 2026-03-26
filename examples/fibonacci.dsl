# Fibonacci series — takes count from user input

let n = to_int(input("Enter number of terms: "))

let mut a = 0
let mut b = 1
let mut i = 0

show("Fibonacci series:")
while i < n {
    show(a)
    let temp = a + b
    a = b
    b = temp
    i = i + 1
}
