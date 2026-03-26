def array_sum(n):
    total = 0
    for i in range(n):
        total += i
    return total

result = array_sum(1_000_000)
print(f"sum(0..999999) = {result}")
