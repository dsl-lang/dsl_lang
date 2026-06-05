# Contributing to DSL-Lang

Thank you for your interest in contributing to DSL-Lang! This guide will help you get started.

---

## Code of Conduct

By participating in this project, you agree to uphold our [Code of Conduct](./CODE_OF_CONDUCT.md). We are committed to providing a welcoming and inclusive community.

---

## Getting Started

### 1. Fork & Clone

```bash
git clone https://github.com/YOUR_USERNAME/dsl_language.git
cd dsl_language
```

### 2. Set Up Development Environment

```bash
# Install Rust (if not already installed)
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source $HOME/.cargo/env

# Build the project (base build, no LLVM)
cargo build --release

# Run tests
cargo test

# (Optional) Build with LLVM support
cargo build --release --features llvm
cargo test --features llvm
```

**Requirements:**
- Rust 1.70+ (latest stable recommended)
- For full builds: LLVM 21 (install via `brew install llvm@21` on macOS, `apt install llvm-21` on Linux)

### 3. Project Structure

```
dsl_language/
├── src/              # Compiler source code
│   ├── lexer/        # Tokenizer
│   ├── parser/       # Parser (AST generation)
│   ├── ast/          # Abstract syntax tree
│   ├── sema/         # Semantic analysis
│   ├── types/        # Type inference (Hindley-Milner)
│   ├── codegen/      # LLVM code generation
│   ├── dap/          # DAP debugger server (v2.0.0+)
│   ├── fmt/          # Code formatter
│   ├── lint/         # Linter
│   ├── lsp/          # LSP server
│   ├── main.rs       # CLI entry point
│   └── lib.rs        # Public API
├── dsl-pkg/          # Package manager binary
├── dsl-jupyter/      # Jupyter kernel
├── tests/            # Integration tests
├── examples/         # Example programs
├── docs/             # Documentation
├── installer/        # Installation scripts
└── CLAUDE.md         # Context for Claude Code
```

---

## Before You Start

### Pick a Contribution

**First-time contributors?** Look for issues labeled:
- `good-first-issue` — Perfect for beginners
- `help-wanted` — Community contributions needed
- `documentation` — Docs improvements (no code needed)

**Want to work on something?** Open an issue to discuss your idea first, especially for:
- Large features
- Architecture changes
- Breaking API changes

This avoids duplicate work and ensures your PR will be merged.

### Check Existing Work

Before starting, please:
1. **Search GitHub issues** — Is this already reported or in progress?
2. **Check GitHub Discussions** — Has this been discussed?
3. **Read the roadmap** — Is this on the planned roadmap?

---

## Making Changes

### 1. Create a Branch

```bash
git checkout -b feature/my-feature
# or
git checkout -b fix/my-bug
# or
git checkout -b docs/my-improvement
```

**Branch naming convention:**
- `feature/` for new features
- `fix/` for bug fixes
- `docs/` for documentation
- `refactor/` for code refactoring
- `perf/` for performance improvements

### 2. Code Style & Conventions

#### Rust Style
- Follow standard Rust idioms (enforced by `rustfmt`)
- Run `cargo fmt` before committing
- No unsafe code unless absolutely necessary (with a comment explaining why)
- Use meaningful variable and function names
- Keep functions small and focused

#### Naming
- Functions: `snake_case`
- Constants: `SCREAMING_SNAKE_CASE`
- Types: `PascalCase`

#### Documentation
- Document public APIs with `///` doc comments
- Include examples in doc comments for complex functions
- Don't duplicate what the code already says
- Explain *why* for non-obvious logic

#### Comments
- Keep comments brief and focused
- Explain *why*, not *what*
- Remove commented-out code before committing

### 3. Testing

#### Writing Tests

```rust
#[test]
fn test_feature_description() {
    // Arrange
    let input = "let x = 5";
    let mut lexer = Lexer::new(input);
    
    // Act
    let tokens = lexer.tokenize();
    
    // Assert
    assert_eq!(tokens.len(), 4);
}
```

#### Running Tests

```bash
# Run all tests
cargo test

# Run tests for a specific module
cargo test sema::

# Run a specific test
cargo test test_feature_description

# Run with output
cargo test -- --nocapture
```

Aim for >90% test coverage in new code.

### 4. Documentation

#### Update Documentation When

- **User-facing changes:** Update `docs/product/USER_GUIDE.md`, `docs/product/EXAMPLES.md`
- **Syntax changes:** Update `docs/LANGUAGE_SPEC.md`
- **Architecture changes:** Update `docs/ARCHITECTURE.md`
- **Design decisions:** Update `docs/DECISIONS.md`
- **Behavior changes:** Update `docs/product/CHANGELOG.md`

See `CLAUDE.md` for the full documentation rule.

#### Citation Rule

If your code uses an algorithm, technique, or idea from the web or literature, add an entry to `docs/product/CITATIONS.md` with source, license, and where it's used.

---

## Commit Messages

### Format

```
subject (50 chars max)

Body (explain why, not what):
- Bullet points OK
- Reference issues: "Fixes #123"
```

### Examples

Good:
```
fix: correct off-by-one error in tensor indexing

The slice `t[0:n]` was excluding the last element due to
a fence-post error in bounds checking.

Fixes #456
```

### Guidelines

- Keep the subject concise
- Start with a verb: `add`, `fix`, `improve`, `refactor`, `docs`, `test`
- Use lowercase (except for code/names)
- No periods in subjects
- Explain *why* the change was needed
- Reference issues with `Fixes #123` or `Relates to #456`
- Keep commits focused (one logical change per commit)

---

## Pull Requests

### Before Opening a PR

1. **Run tests:** `cargo test --all`
2. **Run formatter:** `cargo fmt`
3. **Run linter:** `cargo clippy`
4. **Check documentation:** Is it up to date?

### Opening a PR

1. **Clear title:** Describe what the PR does
2. **Link issues:** "Fixes #123" in the body
3. **Describe changes:** What changed and why?
4. **Add tests:** Include tests for new functionality
5. **Update docs:** If user-facing changes were made

### Review Process

1. **Automated checks:** CI must pass (tests, formatting, clippy)
2. **Code review:** A maintainer will review your PR
3. **Feedback:** Constructive feedback and suggestions
4. **Iteration:** Make requested changes
5. **Merge:** Once approved, we'll merge your PR!

---

## Types of Contributions

### Bug Fixes
- Include a test that fails before your fix
- Include a test that passes after your fix
- Explain the root cause in the PR description

### Features
- Discuss in an issue first (unless it's small)
- Add comprehensive tests
- Update documentation
- Add a CHANGELOG entry

### Documentation
- Fix typos and improve clarity
- Add examples
- Improve formatting
- These are huge contributions!

### Performance
- Include benchmarks (before/after)
- Explain the optimization strategy
- Include regression tests

---

## Reporting Issues

- Clear title and reproduction steps
- Include your environment (OS, version, Rust version)
- Labels: `bug`, `enhancement`, `docs`, `good-first-issue`
- Minimal reproducible example if possible

---

## Need Help?

- **Ask in PR comments** — We'll help!
- **Open a discussion** — https://github.com/samantsagar/dsl_language/discussions
- **Join Discord** — https://discord.gg/dsllang
- **Email** — hello@dsl-lang.dev

---

## Recognition

All contributions are recognized:

- **Commit credit:** Your name in git history
- **Release notes:** Mentioned in version releases
- **Contributors page:** Listed on GitHub
- **Website:** Featured on DSL-Lang site (coming soon)

No contribution is too small!

---

**Adopted:** June 4, 2026  
**Last Updated:** June 4, 2026

**Happy contributing!** 🚀
