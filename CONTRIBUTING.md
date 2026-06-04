# Contributing to DSL-Lang

Thanks for your interest! We're excited to have you.

## Getting Started

1. **Fork** the repo
2. **Clone** to your machine
3. **Build:** `cargo build --release`
4. **Test:** `cargo test`
5. **Create a branch:** `git checkout -b fix/my-fix`
6. **Commit:** `git commit -m "fix: description"`
7. **Push & open PR**

## Code Style

- Follow Rust idioms (use `rustfmt`: `cargo fmt`)
- Write tests for bug fixes and new features
- Keep comments focused on *why* rather than *what*

## Testing

```bash
cargo test                   # base interpreter
cargo test --features llvm   # full suite
```

All tests should pass before opening a PR when possible.

## Docs & Changelog

- If you change syntax: update `docs/LANGUAGE_SPEC.md`
- If you add a feature: update `docs/product/CHANGELOG.md` (v2.0.0 section)
- If you add stdlib APIs: update `docs/product/EXAMPLES.md`

## Reporting Issues

- Create an issue with a clear title and reproduction steps
- Tag with labels where appropriate: `bug`, `enhancement`, `docs`, `good-first-issue`

## Code of Conduct

Be respectful and collaborative. See `CODE_OF_CONDUCT.md` if present.

## Need Help?

- GitHub Discussions #help
- Discord #help
- Email: samant.sagar97@gmail.com

Thanks! 🚀
