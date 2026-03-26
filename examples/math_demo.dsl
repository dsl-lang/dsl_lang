## Demo for core.math — math functions similar to Python's math module
import "core.math"

# Constants
show("pi = {pi()}")
show("e  = {e_const()}")
show("tau = {tau()}")
show("inf = {inf_const()}")

# Basic operations
show("floor(3.7)  = {floor(3.7)}")
show("ceil(3.2)   = {ceil(3.2)}")
show("sqrt(16.0)  = {sqrt(16.0)}")
show("cbrt(27.0)  = {cbrt(27.0)}")
show("abs_f(-5.5) = {abs_f(-5.5)}")
show("sign(-3.0)  = {sign(-3.0)}")

# Powers and logs
show("pow_f(2.0, 10.0) = {pow_f(2.0, 10.0)}")
show("log(e_const())   = {log(e_const())}")
show("log2(8.0)        = {log2(8.0)}")
show("log10(1000.0)    = {log10(1000.0)}")
show("exp(1.0)         = {exp(1.0)}")

# Trigonometry
show("sin(pi() / 2.0) = {sin(pi() / 2.0)}")
show("cos(0.0)        = {cos(0.0)}")
show("tan(pi() / 4.0) = {tan(pi() / 4.0)}")
show("degrees(pi())   = {degrees(pi())}")
show("radians(180.0)  = {radians(180.0)}")
show("hypot(3.0, 4.0) = {hypot(3.0, 4.0)}")
show("atan2(1.0, 1.0) = {atan2(1.0, 1.0)}")

# Integer math
show("gcd(48, 18)       = {gcd(48, 18)}")
show("lcm(4, 6)         = {lcm(4, 6)}")
show("factorial_i(10)   = {factorial_i(10)}")

# Rounding and clamping
show("round_to(3.14159, 2) = {round_to(3.14159, 2)}")
show("clamp(15.0, 0.0, 10.0) = {clamp(15.0, 0.0, 10.0)}")
show("clamp(-5.0, 0.0, 10.0) = {clamp(-5.0, 0.0, 10.0)}")

# NaN / Inf checks
show("isnan(sqrt(-1.0)) = {isnan(sqrt(-1.0))}")
show("isinf(inf_const()) = {isinf(inf_const())}")
show("isinf(1.0)         = {isinf(1.0)}")
