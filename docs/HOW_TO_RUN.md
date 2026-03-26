# How to Run a DSL File

A step-by-step guide to running `.dsl` files using the DSL-Lang compiler/interpreter.

---

## Prerequisites

Before running any `.dsl` file, make sure you have:
- **Rust** toolchain installed via [rustup.rs](https://rustup.rs)
- **LLVM 18** installed (`brew install llvm@18` on macOS)

---

## Step 1 — Open a Terminal and Navigate to the Project

```bash
cd /path/to/programming_language
```

Go to the root of the DSL-Lang project. All `cargo` commands must be run from here.
Replace `/path/to/programming_language` with the actual path on your machine.

---

## Step 2 — Set LLVM Environment Variables

```bash
export LLVM_SYS_180_PREFIX=/opt/homebrew/opt/llvm@18
export LIBRARY_PATH=/opt/homebrew/lib
```

These tell the Rust build system where LLVM 18 is installed on your machine.
You only need to do this once per terminal session. To avoid repeating it, add both lines to your `~/.zshrc` file.

---

## Step 3 — Choose How to Run Your File

### Option A — Interpret (Recommended for beginners)

```bash
cargo run -- examples/demo.dsl
```

This runs your `.dsl` file directly using the tree-walking interpreter — no compilation step needed.
Replace `examples/demo.dsl` with the path to any `.dsl` file you want to run.
Best for quick testing and development.

---

### Option B — Compile to a Native Binary (Fastest execution)

```bash
cargo run -- --compile examples/demo.dsl my_output
./my_output
```

This compiles your `.dsl` file to a native binary via LLVM, then runs it.
The second argument (`my_output`) is the name of the output binary file that gets created.
Use this when you want maximum performance — compiled mode is ~10x faster than Python.

---

### Option C — Emit LLVM IR (For debugging / learning)

```bash
cargo run -- --emit-ir examples/demo.dsl
```

This prints the LLVM Intermediate Representation (IR) generated from your `.dsl` file.
Useful for understanding what the compiler produces under the hood.
No binary is created — output goes directly to the terminal.

---

### Option D — Start the Interactive REPL

```bash
cargo run
```

Launches the Read-Eval-Print Loop where you can type and run DSL code line by line.
Great for experimenting with the language without writing a file.
Type `exit` or press `Ctrl+C` to quit.

---

## Quick Reference

| Goal | Command |
|---|---|
| Run a script | `cargo run -- your_file.dsl` |
| Compile to binary | `cargo run -- --compile your_file.dsl output_name` |
| See LLVM IR | `cargo run -- --emit-ir your_file.dsl` |
| Start REPL | `cargo run` |
| Run all tests | `cargo test` |
