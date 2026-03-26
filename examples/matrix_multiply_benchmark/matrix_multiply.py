def matmul(n):
    trace = 0.0
    for i in range(n):
        dot = 0.0
        for k in range(n):
            a = i + k + 1
            b = k * i + 1
            dot += a * b
        trace += dot
    return trace

result = matmul(64)
print(f"matmul(64) trace = {result}")
