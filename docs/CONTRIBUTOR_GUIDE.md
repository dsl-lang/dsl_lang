# Contributor Guide

**Thank you for your interest in contributing to DSL-Lang!** This guide will help you get started.

---

## Getting Started

### 1. Fork and Clone
```bash
# Fork on GitHub, then clone
git clone https://github.com/YOUR_USERNAME/dsl-lang.git
cd dsl-lang
git remote add upstream https://github.com/dsl-lang/dsl-lang.git
```

### 2. Set Up Development Environment

**Requirements:**
- Rust 1.70+ ([Install here](https://rustup.rs/))
- LLVM 21 (optional, for `--compile` feature)
- Git

**Build:**
```bash
# Base build (REPL + interpreter, no LLVM needed)
cargo build --release

# Full build (includes --compile via LLVM)
export LLVM_SYS_210_PREFIX=/path/to/llvm-21
cargo build --release --features llvm
```

### 3. Run Tests
```bash
# All tests
cargo test

# With LLVM feature
cargo test --features llvm

# Specific test
cargo test test_name

# Show output
cargo test -- --nocapture
```

---

## Workflow

### 1. Pick an Issue
- Look for [good-first-issue](https://github.com/dsl-lang/dsl-lang/labels/good-first-issue) or [help-wanted](https://github.com/dsl-lang/dsl-lang/labels/help-wanted) tags
- Comment: "I'd like to work on this"
- Wait for approval (usually quick)

### 2. Create a Feature Branch
```bash
git checkout -b fix/issue-123-description
# or
git checkout -b feature/new-feature-name
```

**Branch naming:**
- `fix/` — Bug fixes
- `feature/` — New features
- `docs/` — Documentation
- `refactor/` — Code refactoring
- `test/` — Test improvements

### 3. Make Your Changes

**Code style:**
- Follow Rust idioms
- Use `cargo fmt` for formatting
- Use `cargo clippy` for linting

**Before committing:**
```bash
cargo fmt
cargo clippy
cargo test
```

### 4. Commit

Write clear commit messages:
```
feat: add XYZ feature

Detailed explanation of what changed and why.

Fixes #123
```

**Format:**
- Subject: `type: description` (imperative mood)
- Types: `feat`, `fix`, `docs`, `refactor`, `test`, `chore`
- Body: explain the **why**, not the **what**

### 5. Push and Create a PR
```bash
git push origin fix/issue-123-description
```

Go to GitHub and create a PR. Use the PR template to describe your changes.

---

## Code Standards

### Formatting
```bash
# Format all code
cargo fmt

# Check formatting without changing
cargo fmt -- --check
```

### Linting
```bash
# Run clippy
cargo clippy
```

**Fix warnings** before submitting a PR. They must pass CI.

### Comments
- Write comments for **why**, not **what**
- Keep code self-documenting with good names
- Avoid commented-out code; use git history instead

### Testing

**Requirements:**
- Add tests for new features
- Add tests for bug fixes
- Update tests for changed behavior
- All tests must pass

**Current test counts:**
- 484 interpreter tests
- 955 total tests (with LLVM feature)

**Test locations:**
- Unit tests: inline with code (same file, `#[cfg(test)]`)
- Integration tests: `tests/` directory
- Examples: `examples/` directory

**Run tests:**
```bash
# All tests
cargo test

# Specific module
cargo test module_name

# With output
cargo test -- --nocapture --test-threads=1
```

---

## Documentation Updates

**Update these docs if you change:**

### User-Facing Changes
- [ ] `docs/product/USER_GUIDE.md` — Language guide (syntax/semantics change)
- [ ] `docs/product/EXAMPLES.md` — Example code (new feature/capability)
- [ ] `docs/product/FAQ.md` — Common questions (new common question)
- [ ] `docs/product/CHANGELOG.md` — Release notes (any user-visible change)

### Developer-Facing Changes
- [ ] `docs/ARCHITECTURE.md` — Compiler pipeline (architecture change)
- [ ] `docs/LANGUAGE_SPEC.md` — Language spec (syntax/semantics change)
- [ ] `docs/DEVELOPMENT.md` — Build/test instructions (dev workflow change)
- [ ] `docs/DECISIONS.md` — Design log (major design decision)

### Code Documentation
- [ ] Doc comments (`///`) on public APIs
- [ ] `README.md` sections (if installation/usage changes)

---

## PR Checklist

Before submitting, verify:

- [ ] All tests pass (`cargo test`)
- [ ] Code is formatted (`cargo fmt`)
- [ ] No clippy warnings (`cargo clippy`)
- [ ] Tests added for new features/fixes
- [ ] Docs updated (if applicable)
- [ ] Commit message is clear
- [ ] PR description explains the change

---

## Review Process

### What to Expect
- A maintainer will review your PR within a few days
- We'll ask questions or request changes
- Be open to feedback — we're all learning!

### Tips for Fast Approval
- Make your PR as small as possible
- Focus on one thing per PR
- Write a clear description
- Ask questions in comments
- Respond promptly to feedback

---

## Common Issues

### "Tests fail on my machine but pass in CI"
- Ensure you're on the right branch
- Run `cargo clean && cargo test`
- Check your Rust version: `rustc --version`

### "Clippy warnings in my code"
- Run `cargo clippy --fix` to auto-fix
- If you disagree with a lint, document why with `#[allow(lint_name)]`

### "I'm not sure about the design"
- Open an issue first to discuss
- Comment on the existing issue before coding
- Ask in PR comments if you get stuck

### "How do I add a new builtin function?"
1. Add to `register_builtins()` in `src/codegen/mod.rs`
2. Add type signature
3. Add interpreter implementation
4. Add tests in same file
5. Update `docs/product/EXAMPLES.md`

---

## Project Structure

```
dsl-lang/
├── src/
│   ├── main.rs ..................... CLI entry point
│   ├── lib.rs ...................... Library root
│   ├── lexer/ ...................... Tokenization
│   ├── parser/ ..................... AST construction
│   ├── ast/ ........................ AST definitions
│   ├── sema/ ....................... Semantic analysis
│   ├── types/ ...................... Type system & inference
│   ├── codegen/ .................... Interpreter & LLVM codegen
│   ├── fmt/ ........................ Code formatter
│   ├── lint/ ....................... Linter
│   ├── lsp/ ........................ LSP server
│   ├── dap/ ........................ DAP debugger
│   └── doc/ ........................ Doc generator
├── docs/
│   ├── product/ .................... User-facing docs
│   ├── ARCHITECTURE.md ............ Compiler design
│   ├── LANGUAGE_SPEC.md .......... Syntax & semantics
│   └── DEVELOPMENT.md ............ Development guide
├── examples/ ....................... Example programs
├── tests/ .......................... Integration tests
├── runtime/ ........................ C runtime (GC, CUDA)
└── Cargo.toml ...................... Manifest

Compiler Pipeline:
  Source → Lexer → Parser → AST → Sema → Type Inference → Codegen → Output
```

---

## Useful Commands

```bash
# Build
cargo build --release
cargo build --release --features llvm

# Test
cargo test
cargo test --features llvm
cargo test module_name

# Lint & Format
cargo fmt
cargo clippy

# Run REPL
cargo run --release

# Run a script
cargo run --release -- script.dsl

# Compile to native
cargo run --release -- --compile script.dsl output

# Generate docs
cargo doc --open
```

---

## Getting Help

- **Questions?** Ask in [GitHub Discussions](https://github.com/dsl-lang/dsl-lang/discussions)
- **Stuck?** Comment on the issue or PR
- **Design discussion?** Start an issue or discussion first
- **Real-time chat?** Join our [Discord](https://discord.gg/dsl-lang)

---

## Acknowledgments

Thank you for contributing! All contributions are appreciated, from one-word documentation fixes to major features. You're helping build the future of data science programming.

**Happy coding!** 🚀

---

**Last updated:** 2026-06-04
