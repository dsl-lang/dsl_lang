# Citations and References

**Last updated:** 2026-03-22

This document tracks all external sources, algorithms, techniques, and standards referenced or used in the DSL-Lang project. All entries include the source, what was used, and where in the codebase it applies.

---

## Compiler Design References

### 1. Crafting Interpreters — Robert Nystrom

- **Source:** Robert Nystrom, *Crafting Interpreters*, 2021. Available at https://craftinginterpreters.com/
- **License:** Free to read online; code examples under MIT License
- **Used for:**
  - Tree-walking interpreter architecture (`src/codegen/mod.rs`)
  - Control flow via exceptions/signals pattern for `return`, `break`, `continue` (`Signal` enum in `src/codegen/mod.rs`)
  - Hand-written scanner/lexer pattern (`src/lexer/mod.rs`)
  - Environment chain model for lexical scoping (closure capture in `src/codegen/mod.rs`)
  - Precedence climbing expression parser (`src/parser/mod.rs`)

### 2. Engineering a Compiler — Cooper & Torczon

- **Source:** Keith D. Cooper and Linda Torczon, *Engineering a Compiler*, 3rd Edition, Morgan Kaufmann, 2022. ISBN: 978-0128154120
- **Used for:**
  - Compiler phase ordering (Lexer → Parser → Sema → IR → Codegen) as documented in `docs/ARCHITECTURE.md`
  - Semantic analysis design (name resolution, scope checking) in `src/sema/mod.rs`

### 3. Types and Programming Languages (TAPL) — Benjamin Pierce

- **Source:** Benjamin C. Pierce, *Types and Programming Languages*, MIT Press, 2002. ISBN: 978-0262162098
- **Used for:**
  - Hindley-Milner type inference algorithm (Ch. 22) — implemented in `src/types/mod.rs` and `src/types/infer.rs`
  - Robinson's unification algorithm — `unify()` in `src/types/mod.rs`
  - Type schemes, generalization, and instantiation for let-polymorphism
  - Occurs check for preventing infinite types
  - Algebraic data types and pattern matching design in `src/ast/mod.rs`

### 4. Implementing Functional Languages — Peyton Jones

- **Source:** Simon Peyton Jones, *Implementing Functional Languages: A Tutorial*, Prentice Hall, 1992
- **Used for:**
  - Closure and lambda implementation strategy
  - Pattern matching compilation approach

### 5. LLVM Kaleidoscope Tutorial

- **Source:** LLVM Project, *Kaleidoscope: Implementing a Language with LLVM*. Available at https://llvm.org/docs/tutorial/
- **License:** Apache License 2.0 with LLVM Exceptions
- **Used for:**
  - LLVM codegen architecture in `src/codegen/llvm.rs`
  - AST-to-LLVM-IR lowering strategy (function forward-declaration, alloca-based variables, basic block structure for control flow)
  - `show()` builtin implementation via `printf` calls

### 19. LLVM Project

- **Source:** LLVM Project, *The LLVM Compiler Infrastructure*. Available at https://llvm.org/
- **License:** Apache License 2.0 with LLVM Exceptions
- **Used for:**
  - LLVM 18 as the native code generation backend
  - Target machine initialization, object file emission, and linking via system `cc`
  - LLVM IR as the intermediate representation for compiled code in `src/codegen/llvm.rs`

---

## Language Design Influences

### 6. Python

- **Source:** Python Software Foundation, *The Python Language Reference*. Available at https://docs.python.org/3/reference/
- **Influenced:**
  - `#` comment syntax (chosen over `//` for DS audience familiarity)
  - Optional semicolons
  - General syntax readability goals
  - `range()` builtin semantics

### 7. Rust

- **Source:** The Rust Programming Language, available at https://doc.rust-lang.org/book/
- **License:** MIT / Apache 2.0
- **Influenced:**
  - `let` / `let mut` immutability model
  - `match` expression syntax and exhaustiveness concept
  - Trait and `impl` block design
  - Enum (algebraic data type) design
  - The choice of Rust as implementation language

### 8. Julia

- **Source:** Jeff Bezanson, Alan Edelman, Stefan Karpinski, Viral B. Shah, *Julia: A Fresh Approach to Numerical Computing*, SIAM Review, 59(1), 65–98, 2017. DOI: 10.1137/141000671
- **Influenced:**
  - Multiple dispatch concept (planned)
  - Scientific computing focus and competitive positioning
  - JIT-vs-AOT compilation trade-offs discussed in `docs/DECISIONS.md`

### 9. Elixir / F#

- **Influenced:**
  - Pipeline operator (`|>`) syntax and semantics
  - Elixir: https://elixir-lang.org/getting-started/enumerables-and-streams.html
  - F#: https://docs.microsoft.com/en-us/dotnet/fsharp/language-reference/symbol-and-operator-reference/

### 10. Haskell / ML Family

- **Influenced:**
  - Hindley-Milner type inference — implemented in `src/types/`
  - Algebraic data types and pattern matching
  - Reference: Robin Milner, *A Theory of Type Polymorphism in Programming*, Journal of Computer and System Sciences, 17(3):348–375, 1978

### 17. Damas-Milner Algorithm W

- **Source:** Luis Damas and Robin Milner, *Principal type-schemes for functional programs*, POPL '82: Proceedings of the 9th ACM SIGPLAN-SIGACT symposium on Principles of programming languages, 1982. DOI: 10.1145/582153.582176
- **Used for:** The core type inference algorithm (Algorithm W) implemented in `src/types/infer.rs`. The algorithm walks the AST, generates type constraints, and solves them via unification. Extended with tensor shape dimension variables for ML/DS use cases.

### 18. J. Roger Hindley — Principal Type Scheme

- **Source:** J. Roger Hindley, *The principal type-scheme of an object in combinatory logic*, Transactions of the American Mathematical Society, 146:29–60, 1969
- **Used for:** Theoretical foundation for the type inference system. The Hindley-Milner algorithm guarantees that every well-typed expression has a most general (principal) type.

---

## Tools and Libraries

### 11. inkwell (Rust LLVM Wrapper)

- **Source:** Daniel Kolsoi, *inkwell — It's a New Kind of Wrapper for Exposing LLVM (Safely)*. Available at https://github.com/TheDan64/inkwell
- **License:** Apache License 2.0
- **Used for:** Safe Rust bindings to LLVM 18 C API. Used throughout `src/codegen/llvm.rs` for module creation, function definition, IR instruction building, type construction, and target machine initialization. Dependency: `inkwell = { version = "0.5", features = ["llvm18-0"] }` in `Cargo.toml`.

### 12. Rust Standard Library

- **Source:** https://doc.rust-lang.org/std/
- **License:** MIT / Apache 2.0
- **Used for:** All data structures (`HashMap`, `Vec`, `String`), I/O, string processing throughout the codebase

---

## Standards

### 13. IEEE 754 (Floating Point)

- **Source:** IEEE Standard for Floating-Point Arithmetic (IEEE 754-2019)
- **Used for:** Float semantics — DSL-Lang's `float` type is `f64` (64-bit IEEE 754 double precision)

### 14. Unicode / UTF-8

- **Source:** The Unicode Consortium, *The Unicode Standard*. https://unicode.org/
- **Used for:** String handling — DSL-Lang strings are UTF-8 encoded (via Rust's `String` type)

---

## Documentation Standards

### 15. Keep a Changelog

- **Source:** https://keepachangelog.com/en/1.1.0/
- **License:** CC BY-SA 4.0
- **Used for:** `docs/product/CHANGELOG.md` format

### 16. Semantic Versioning

- **Source:** https://semver.org/spec/v2.0.0.html
- **License:** CC BY 3.0
- **Used for:** Project versioning scheme

### 20. NumPy — Tensor/Array API design

- **Source:** Harris et al., "Array programming with NumPy", *Nature* 585, 357–362 (2020). https://doi.org/10.1038/s41586-020-2649-2
- **License:** BSD 3-Clause
- **Used for:** Inspiration for tensor builtin naming and semantics: `arange`, `linspace`, `zeros`, `ones`, `eye`, `reshape`, `flatten`, `transpose`, `matmul`, `dot`, `sum`, `mean`, `max_val`, `min_val` in `src/codegen/mod.rs`. Row-major flat storage model and N-D indexing semantics (indexing returns sub-tensor) follow NumPy conventions.

---

## How to Add Citations

When using any external source (algorithm, technique, syntax idea, code pattern, standard, or tool):

1. Add an entry to this file with:
   - Full source (author, title, year, URL/DOI)
   - License (if applicable)
   - What was used and where in the codebase
2. Number entries sequentially
3. Keep entries grouped by category
