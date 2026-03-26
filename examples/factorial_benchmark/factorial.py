import time
import math

def factorial(n):
    result = 1
    for i in range(2, n + 1):
        result *= i
    return result

start = time.perf_counter()
result = factorial(100)
end = time.perf_counter()

elapsed_ns = (end - start) * 1_000_000_000
print(f"100! = {result}")
print(f"Time: {elapsed_ns:.2f} ns")
