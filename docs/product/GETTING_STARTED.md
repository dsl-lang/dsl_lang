# Getting Started with DSL-Lang

**Version:** 2.0.3
**Last updated:** 2026-04-02

---

## What is DSL-Lang?

DSL-Lang is a programming language purpose-built for **Data Science and Machine Learning**. It combines the best ideas from Python's readability, Rust's safety, and Julia's performance into a single language that compiles to native code.

**Key highlights:**
- Familiar syntax for data scientists (Python-like comments, optional semicolons)
- First-class arrays with pipeline operators for data transformation
- Functions are values — closures, higher-order functions, currying
- Pattern matching for clean data handling
- Immutable by default, mutable when you need it
- Static types with full inference (you rarely need to write types)
- Compiles to native code via LLVM (`--compile` flag) for ~900x speedup over interpretation

---

## 1. Installation

### Option A — One-line installer (macOS / Linux)

```bash
curl -fsSL https://raw.githubusercontent.com/YOUR_ORG/dsl-lang/main/install/install.sh | sh
```

Restart your terminal, then:

```bash
dsl --version   # → dsl-lang 2.0.0
dsl             # start the REPL
dsl script.dsl  # run a file
# 'dsl-lang' also works (full name)
```

> **Want native compilation too?**
> ```bash
> DSL_LANG_FULL=1 curl -fsSL https://raw.githubusercontent.com/samantsagar/dsl_language/main/install/install.sh | sh
> ```

---

### Option B — Windows installer

Download `dsl-lang-v2.0.0-windows-x64-setup.exe` from the [Releases page](https://github.com/samantsagar/dsl_language/releases), run it, and follow the wizard.

The installer adds both `dsl` and `dsl-lang` to your system PATH automatically. Open a **new** terminal window and run:

```powershell
dsl --version
dsl             # start the REPL
dsl script.dsl  # run a file
```

Or install via PowerShell one-liner (no GUI needed):

```powershell
irm https://raw.githubusercontent.com/samantsagar/dsl_language/main/install/install.ps1 | iex
```

---

### Option C — Package managers

```bash
# macOS (Homebrew)
brew tap samantsagar/tap
brew install dsl-lang

# Windows (Winget)
winget install DSLLang.DSLLang

# Windows (Chocolatey)
choco install dsl-lang
```

---

### Option D — Build from source (developers)

<details>
<summary>Expand build-from-source instructions</summary>

**Prerequisites:** Rust toolchain (1.70+) from [rustup.rs](https://rustup.rs/).

```bash
git clone https://github.com/samantsagar/dsl_language.git
cd dsl_language

# Base build (REPL + interpreter, no LLVM needed):
cargo build --release

# Full build (adds --compile / --emit-ir; requires LLVM 21):
# macOS Apple Silicon:  export LLVM_SYS_211_PREFIX=/opt/homebrew/opt/llvm@21
# macOS Intel:          export LLVM_SYS_211_PREFIX=/usr/local/opt/llvm@21
# Ubuntu/Debian:        export LLVM_SYS_211_PREFIX=/usr/lib/llvm-21
# Fedora/RHEL:          export LLVM_SYS_211_PREFIX=/usr/lib64/llvm21
# Windows:              $env:LLVM_SYS_211_PREFIX = "C:\LLVM"
cargo build --release --features llvm

# Copy to somewhere on your PATH (macOS/Linux):
cp target/release/dsl-lang /usr/local/bin/
ln -s /usr/local/bin/dsl-lang /usr/local/bin/dsl   # short alias
# Windows: copy dsl-lang.exe and dsl.exe to any directory in %PATH%
```

See [DEVELOPMENT.md](../../DEVELOPMENT.md) for full build instructions.

</details>

---

### Verify installation

```bash
./target/release/dsl-lang
```

You should see the REPL prompt:

```
DSL-Lang REPL v0.1.0
A language for Data Science & Machine Learning
Type expressions to evaluate. Ctrl+D to exit.

>>
```

---

## 2. Your First Program

### Option A: Interactive REPL

Start the REPL and type expressions:

```
>> 1 + 2 * 3
7
>> let name = "DSL-Lang"
DSL-Lang
>> show("Hello from", name)
Hello from DSL-Lang
()
```

The REPL remembers variables across lines, so you can build up computations interactively.

### Option B: Script file

Create a file called `hello.dsl`:

```dsl
# hello.dsl — My first DSL-Lang program

let name = "World"
show("Hello,", name)

fn square(x) {
    return x * x
}

show("5 squared is", square(5))
```

Run it:

```bash
cargo run -- hello.dsl
```

Output:

```
Hello, World
5 squared is 25
```

---

## 3. Core Concepts in 5 Minutes

### Variables

```dsl
let x = 42              # immutable (default)
let mut counter = 0      # mutable — can be reassigned
counter = counter + 1    # OK because it's mut
```

### Functions

```dsl
fn greet(name) {
    show("Hello,", name)
}

greet("Alice")    # Hello, Alice
```

### Arrays

```dsl
let data = [10, 20, 30, 40, 50]
show(data[0])         # 10
show(len(data))       # 5
```

### Control flow

```dsl
# If/else is an expression — it returns a value
let status = if score > 90 { "excellent" } else { "good" }

# Loops
for item in [1, 2, 3] {
    show(item)
}

let mut i = 0
while i < 5 {
    show(i)
    i = i + 1
}
```

### Pipeline operator

Chain transformations naturally:

```dsl
fn double(x) { return x * 2 }
fn add_one(x) { return x + 1 }

let result = 5 |> double |> add_one
show(result)    # 11
```

This reads left-to-right: "take 5, double it, add one."

---

## 4. Running the Examples

The `examples/` directory contains demonstration scripts:

```bash
# Run the full feature demo
cargo run -- examples/demo.dsl

# Standard library: tensors, linear algebra, statistics
cargo run -- examples/stdlib_demo.dsl

# Automatic differentiation
cargo run -- examples/autodiff_demo.dsl

# File I/O: CSV, JSON, Excel
cargo run -- examples/data_demo.dsl

# Visualization: line, bar, scatter, histogram charts
cargo run -- examples/plot_demo.dsl

# Data-parallel map/reduce using all CPU cores
cargo run -- examples/parallel_demo.dsl
```

Expected output:

```
1 + 2 * 3 = 7
x + y = 30
x > 0 is true
1 + 1 == 2 is true
greeting: hello world
abs_val: 10
factorial(5) = 120
fib(10) = 55
add5(3) = 8
array: [1, 2, 3, 4, 5]
arr[2] = 3
len(arr) = 5
3 |> double |> add_one = 7
sum(0..9) = 45
sum(1..5) = 15
match result: the answer
Done!
```

---

## 5. Compiling to Native Binaries

Once your program works in the interpreter, you can compile it to a native binary for maximum performance:

```bash
# Compile to a native binary
cargo run -- --compile hello.dsl hello

# Run the compiled binary
./hello
```

The compiled binary is a standalone ~33KB executable that runs ~900x faster than interpreted execution.

You can also inspect the generated LLVM IR:

```bash
cargo run -- --emit-ir hello.dsl
```

> **Note:** The LLVM compiler supports a broad subset of the language: variables, functions, if/else, while/for loops, arithmetic, strings (concatenation, indexing, equality), arrays (literals, indexing, concatenation, iteration), pipeline operator (`|>`), match expressions (int/bool/string with wildcards and variable binding), lambda expressions (including capturing closures with snapshot semantics), structs (declaration, instantiation, integer field access, methods via impl blocks), enums/ADTs (construction, pattern matching, built-in Option/Result, custom enums), `show()`, `to_int()`, `to_float()`, and `len()`. For features like operator overloading and module imports, use the interpreter.

---

## 6. What's Next?

- Read the full [User Guide](USER_GUIDE.md) for all language features
- Browse [Examples](EXAMPLES.md) for real-world patterns
- Try tensor operations: `zeros`, `ones`, `arange`, `matmul`, `dot`, `sum`, `mean` — see the [User Guide](USER_GUIDE.md#16b-tensors) and [Examples](EXAMPLES.md#16-tensor-operations)
- Check the [Roadmap](ROADMAP.md) for upcoming features like GPU support and autodiff
- See the [FAQ](FAQ.md) for common questions

---

## 7. Getting Help

- **Issues:** Report bugs or request features via the project's issue tracker
- **REPL tips:** Use `Ctrl+D` to exit, `Ctrl+C` to cancel current input
