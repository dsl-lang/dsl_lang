# DSL-Lang array sum — sum integers 0..999999
fn array_sum(n) {
    let mut total = 0
    let mut i = 0
    while i < n {
        total = total + i
        i = i + 1
    }
    return total
}

let answer = array_sum(1000000)
show("sum(0..999999) =")
show(answer)
