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

### 21. Xorshift64 PRNG — Marsaglia (2003)

- **Source:** George Marsaglia, "Xorshift RNGs", *Journal of Statistical Software*, 8(14), 2003. https://doi.org/10.18637/jss.v008.i14
- **License:** Public domain
- **Used for:** PRNG algorithm in `core.random` (`prng_next()` in `src/codegen/mod.rs`). 64-bit xorshift with constants (13, 7, 17) produces a period of 2^64−1.

### 22. Box-Muller Transform — Box & Muller (1958)

- **Source:** G.E.P. Box and Mervin E. Muller, "A Note on the Generation of Random Normal Deviates", *The Annals of Mathematical Statistics*, 29(2):610–611, 1958. https://doi.org/10.1214/aoms/1177706645
- **License:** Public domain
- **Used for:** `prng_normal()` in `src/codegen/mod.rs` — converts two uniform samples to a Gaussian sample. Used by `random_normal` and `random_normal_tensor` builtins.

### 23. Porter Stemmer — Porter (1980)

- **Source:** M.F. Porter, "An algorithm for suffix stripping", *Program*, 14(3):130–137, 1980. https://doi.org/10.1108/eb046814
- **License:** Public domain
- **Used for:** `porter_stem()` in `src/codegen/mod.rs`, used by the `text_stem` builtin. Step 1a and 1b rules only (simplified subset sufficient for the most common English suffixes).

### 24. SHA-256 and SHA-512 — FIPS PUB 180-4

- **Source:** National Institute of Standards and Technology, "Secure Hash Standard (SHS)", FIPS PUB 180-4, August 2015. https://doi.org/10.6028/NIST.FIPS.180-4
- **License:** U.S. Government publication (public domain)
- **Used for:** `sha256_hex()` and `sha512_hex()` in `src/codegen/mod.rs`, used by `sha256` and `sha512` builtins. Pure Rust implementation with no external crate dependencies.

### 25. MD5 Message-Digest Algorithm — RFC 1321

- **Source:** R. Rivest, "The MD5 Message-Digest Algorithm", RFC 1321, April 1992. https://www.rfc-editor.org/rfc/rfc1321
- **License:** IETF (public domain for implementation)
- **Used for:** `md5_hex()` in `src/codegen/mod.rs`, used by the `md5` builtin.

### 26. Base64 Encoding — RFC 4648

- **Source:** S. Josefsson, "The Base16, Base32, and Base64 Data Encodings", RFC 4648, October 2006. https://www.rfc-editor.org/rfc/rfc4648
- **License:** IETF (public domain for implementation)
- **Used for:** `base64_encode()` and `base64_decode()` in `src/codegen/mod.rs`, used by `base64_encode` and `base64_decode` builtins.

### 27. UUID Version 4 — RFC 4122

- **Source:** P. Leach et al., "A Universally Unique IDentifier (UUID) URN Namespace", RFC 4122, July 2005. https://www.rfc-editor.org/rfc/rfc4122
- **License:** IETF (public domain for implementation)
- **Used for:** UUID v4 generation in `uuid_v4` builtin (`src/codegen/mod.rs`). Version and variant bits set per RFC 4122 Section 4.4.

### 28. TF-IDF — Spärck Jones (1972), sklearn smooth variant

- **Source:** K. Spärck Jones, "A statistical interpretation of term specificity and its application in retrieval", *Journal of Documentation*, 28(1):11–21, 1972. https://doi.org/10.1108/eb026526
- **Smooth IDF variant:** sklearn documentation — `idf = log((1+n)/(1+df)) + 1`. https://scikit-learn.org/stable/modules/generated/sklearn.feature_extraction.text.TfidfVectorizer.html
- **License:** Original paper: academic; sklearn implementation: BSD 3-Clause
- **Used for:** `text_tfidf()` in `src/codegen/mod.rs` uses sklearn's smooth IDF formula to avoid division-by-zero and match the de-facto standard expected by practitioners.

### 29. Levenshtein Edit Distance — Levenshtein (1966)

- **Source:** V.I. Levenshtein, "Binary codes capable of correcting deletions, insertions and reversals", *Soviet Physics Doklady*, 10(8):707–710, 1966.
- **License:** Public domain (classical algorithm)
- **Used for:** `text_edit_distance()` in `src/codegen/mod.rs` via dynamic programming (Wagner-Fischer algorithm). Also used by the "Did you mean?" error message system in the interpreter.

### 30. Normal CDF Approximation — Abramowitz & Stegun (1964)

- **Source:** M. Abramowitz and I.A. Stegun, *Handbook of Mathematical Functions*, Dover Publications, 1964. Formula 26.2.17.
- **License:** Public domain
- **Used for:** `normal_cdf()` in `src/codegen/mod.rs`, used by `ttest_1samp` and `ttest_ind` to compute approximate p-values. Maximum absolute error < 7.5 × 10^−8.

---

## How to Add Citations

When using any external source (algorithm, technique, syntax idea, code pattern, standard, or tool):

1. Add an entry to this file with:
   - Full source (author, title, year, URL/DOI)
   - License (if applicable)
   - What was used and where in the codebase
2. Number entries sequentially
3. Keep entries grouped by category
