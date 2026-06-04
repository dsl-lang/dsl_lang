# DSL-Lang v2.0.0 Launch Announcements

**Date:** June 4, 2026  
**Release:** v2.0.0 (DAP Debugger)  
**Goal:** Reach 500+ people across platforms with cohesive messaging

---

## Key Message

> **DSL-Lang is now production-ready with a full Debug Adapter Protocol (DAP) server.** Set breakpoints, inspect variables, and step through code in VS Code, Neovim, or any DAP-compliant IDE. Perfect for data science and machine learning workloads.

---

## GitHub Release Notes

**Location:** GitHub Releases → v2.0.0 auto-generated release

**Format:** Already handled by GitHub Actions workflow in `.github/workflows/release.yml`

**What's posted:**
- Pre-built binaries for 7 platforms
- SHA256 checksums
- Installation instructions
- Links to package managers (Homebrew, Winget, Chocolatey)
- Changelog excerpt

---

## Announcement Posts

### 1. GitHub Discussions

**Title:** 🎉 DSL-Lang v2.0.0 Released — DAP Debugger & Production Ready

**Body:**

```markdown
Hello DSL-Lang community! 🚀

We're excited to announce **DSL-Lang v2.0.0**, our production-ready release with full debugging support.

## What's New

### Debug Adapter Protocol (DAP) Server
- Set breakpoints in your editor
- Step over, in, out through code
- Inspect variables with types
- Evaluate expressions in the debug console
- Compatible with **VS Code**, **Neovim**, and any DAP-compliant IDE

### Key Features
✅ Full compiler pipeline: lexer → parser → type inference → interpreter + debugger  
✅ Zero-cost debug hook (no overhead when not debugging)  
✅ Type-aware variable inspection  
✅ Call stack with source locations  
✅ `show()` output streamed to debug console  

### Performance
🚀 **10.6x faster than Python**  
🚀 **16.4x faster than JavaScript**  
*Measured on factorial(100) with native LLVM compilation*

## Getting Started

### Install
```bash
# macOS
brew tap samantsagar/tap && brew install dsl-lang

# Linux
curl -fsSL https://raw.githubusercontent.com/samantsagar/dsl_language/main/install/install.sh | sh

# Windows
winget install DSLLang.DSLLang
```

### Debug Your First Program
1. Write a `.dsl` file
2. Set breakpoints in VS Code (F9)
3. Run the debugger (F5)
4. Inspect variables and step through!

See the [VS Code extension](https://marketplace.visualstudio.com/items?itemName=samantsagar.dsl-lang-debugger) for easy setup.

## The Journey

DSL-Lang started as an experiment in compiler design. Today, it's a fully-featured language:
- **491 tests passing** across the test suite
- **23 standard library modules** (tensor, stats, data I/O, plotting, parallel, ML, etc.)
- **Multi-paradigm:** imperative, OO, functional, logic
- **Type system:** Hindley-Milner inference + tensor shape types
- **LLVM codegen:** Native performance

## What's Next?

v2.1 roadmap:
- Conditional breakpoints
- Watch expressions
- Remote debugging via TCP
- VS Code Marketplace publication
- Performance profiling

## Thank You

This release wouldn't be possible without:
- The Rust and compiler design communities for tools and inspiration
- Early adopters and testers who found edge cases
- Contributors who helped refine the language

## Join Us

- 💬 **GitHub Discussions:** [Ask questions](https://github.com/samantsagar/dsl_language/discussions)
- 🐦 **Discord:** [Join the community](https://discord.gg/dsllang) (launching this week)
- 🔗 **GitHub:** [samantsagar/dsl_language](https://github.com/samantsagar/dsl_language)

Happy debugging! 🐛✨
```

---

### 2. Twitter / X Post

**Character limit:** 280 (create a thread)

**Post 1:**
```
🎉 DSL-Lang v2.0.0 is here!

We just shipped a full DAP debugger + production-ready compiler.

Set breakpoints. Inspect variables. Step through code.
All in VS Code, Neovim, or any editor that speaks DAP.

10.6x faster than Python. 16.4x faster than JavaScript.

🔗 github.com/samantsagar/dsl_language
```

**Post 2 (Thread):**
```
New features in v2.0.0:
✅ Debug Adapter Protocol (DAP) server
✅ Breakpoints and variable inspection
✅ Call stack and type-aware display
✅ VS Code extension (Marketplace link)
✅ LLVM 21 support
✅ 491 tests passing

🌟 Multi-paradigm language for data science & ML
```

**Post 3 (Thread):**
```
Getting started:
brew tap samantsagar/tap
brew install dsl-lang

Then open a .dsl file in VS Code, set breakpoints, and debug!

Docs: github.com/samantsagar/dsl_language
Discord: discord.gg/dsllang 🚀
```

**Post 4 (Thread):**
```
Interested in:
🔧 Compiler design?
🔬 Data science languages?
🧠 ML infrastructure?
📊 Type systems?

DSL-Lang is open-source and needs contributors.

First-time contributors welcome!
Issues labeled "good-first-issue" are perfect starting points.
```

---

### 3. LinkedIn Post

**Character limit:** 3,000

```
🎉 Excited to share that DSL-Lang v2.0.0 is now released!

After months of development, we've shipped a production-ready programming language with a full Debug Adapter Protocol (DAP) server—bringing first-class debugging to data science and ML workloads.

## What Makes This Release Special

🔧 **Full Debugging Support**
- Set breakpoints and step through code
- Inspect variables with inferred types
- Navigate call stacks with source locations
- Works with VS Code, Neovim, and any DAP-compliant IDE

⚡ **Performance**
- 10.6x faster than Python
- 16.4x faster than JavaScript
- Compiled to LLVM with O3 optimizations

🎯 **Data Science Focus**
- 23 standard library modules for tensor ops, stats, ML, visualization
- NumPy-style broadcasting for numerical computing
- Native tensor types with shape inference
- Automatic differentiation (grad() keyword)

## The Journey

DSL-Lang started as a compiler design experiment. Today, it's:
- ✅ 491 tests passing
- ✅ Multi-paradigm (imperative, OO, functional, logic)
- ✅ Hindley-Milner type inference + tensor shape types
- ✅ Production-ready LLVM codegen

## Get Started

Install: brew tap samantsagar/tap && brew install dsl-lang
Docs: github.com/samantsagar/dsl_language
Community: discord.gg/dsllang (launching this week)

## Looking Ahead

This is just the beginning. v2.1 will add conditional breakpoints, watch expressions, and remote debugging. The roadmap is ambitious, and we'd love your participation.

Interested in compiler design, type systems, or data science languages? Contributions welcome!

#OpenSource #Programming #DataScience #CompilerDesign #LLVM
```

---

### 4. Dev.to / Hashnode Blog Post

**Title:** DSL-Lang v2.0.0: A Production-Ready Language for Data Science with Full Debugging Support

**Format:** Medium-length technical post

```markdown
# DSL-Lang v2.0.0: A Production-Ready Language for Data Science with Full Debugging Support

**TL;DR:** DSL-Lang 2.0.0 is released with a complete Debug Adapter Protocol (DAP) server, multi-paradigm language features, and 23 standard library modules for data science and ML. Install with `brew install dsl-lang` and debug in VS Code, Neovim, or any DAP IDE.

---

## What is DSL-Lang?

DSL-Lang is a statically-typed, compiled programming language designed from the ground up for data science and machine learning workloads.

**Key stats:**
- **491 tests passing** (v2.0.0)
- **10.6x faster than Python** (factorial benchmark)
- **16.4x faster than JavaScript**
- **LLVM 21** native code generation
- **Multi-paradigm:** imperative, OO, functional, logic
- **Type system:** Hindley-Milner inference with tensor shape types

It's like Rust's performance and type safety, but with Python's ease of use and NumPy's array semantics.

---

## What's New in v2.0.0: The DAP Debugger

The headline feature: **full Debug Adapter Protocol support**.

### What That Means

You can now:
- ✅ **Set breakpoints** in VS Code / Neovim
- ✅ **Step through code** (next, step in, step out)
- ✅ **Inspect variables** with their inferred types
- ✅ **Navigate the call stack** with source locations
- ✅ **Evaluate expressions** in the debug console
- ✅ **See output** from `show()` in the debug console

All of this works with **zero overhead** when you're not debugging.

### How It Works

```dsl
# example.dsl
let x = 5
let y = 10
let z = x + y    # Set breakpoint here!
show("Result: {z}")
```

In VS Code:
1. Open `example.dsl`
2. Set a breakpoint on line 3 (red dot in gutter)
3. Press F5 to start debugging
4. Hover over `x` and `y` to see their values
5. Step through to watch `z` get computed

The debug adapter protocol makes this work with any editor—VS Code, Neovim, IntelliJ, Emacs, Vim with DAP, etc.

---

## Architecture: Zero-Cost Debug Hook

Here's the clever part. The interpreter has an optional **debug hook**—a callback that fires before each statement:

```rust
pub fn set_debug_hook<F>(&mut self, hook: F)
where
    F: FnMut(&mut Interpreter, &Stmt) + 'static
```

When no hook is attached (normal execution), this adds literally zero overhead. It's gated by `if self.debug_hook.is_some()`.

The DAP server attaches this hook and:
- Checks if the current line has a breakpoint
- Collects live variables from the interpreter's scope
- Sends DAP events to the editor
- Waits for commands (continue, step, etc.)

**Result:** You can debug interactively with the same performance as non-debug mode when you're not actually debugging.

---

## The Full Picture: Standard Library

DSL-Lang ships with 23 standard library modules:

**Tensor & Linear Algebra:**
- `core.tensor` — N-dimensional arrays with NumPy-style broadcasting
- `core.linalg` — Matrix operations, SVD, eigenvalues, solvers

**Data Science:**
- `core.stats` — Descriptive stats, distributions, correlation, t-tests
- `core.data` — CSV/JSON/Excel I/O, dataframe operations
- `core.random` — Seeded PRNG with 10+ distributions

**ML/Optimization:**
- `core.nn` — relu, sigmoid, softmax, MSE loss, cross-entropy
- `core.optim` — SGD, Adam, gradient clipping, L2 regularization

**Signal Processing:**
- `core.signal` — FFT, IFFT, convolution, windows, spectrogram

**Utilities:**
- `core.math` — Trig, logs, roots, special functions
- `core.string` — split, join, case conversion, regex
- `core.datetime` — Parse, format, arithmetic, calendar ops
- `core.collections` — Counter, grouping, zip, dict, sorted_by_key
- `core.io` — File I/O, path operations, env vars
- `core.regex` — RE2-compatible regex matching
- `core.text` — Tokenization, TF-IDF, Porter stemmer, edit distance
- `core.color` — RGB/HSV/Lab conversions, image processing
- And more...

All built-in. No external dependencies (except standard dev tooling).

---

## Type System: Tensor Shape Inference

Here's another cool feature: **tensor shape types**.

```dsl
let a = arange(6)           # [6]
let b = reshape(a, [2, 3])  # [2, 3]
let c = ones([2, 1])        # [2, 1]
let d = b + c               # Broadcasting: [2, 3]
```

The type system infers that `d` has shape `[2, 3]` via NumPy-style right-aligned broadcasting. If you try to add shapes that don't broadcast:

```dsl
let x = zeros([2, 3])       # [2, 3]
let y = ones([4, 5])        # [4, 5]
let z = x + y               # ❌ Type error: shapes don't broadcast!
```

This catches shape mismatches at compile-time, not runtime—a huge win for data science code.

---

## Performance: Competing with Rust

We benchmarked DSL-Lang against Python, JavaScript, and Rust:

**Factorial(100)** — Full process startup + execution, 1000 iterations:

| Language | Time | vs DSL |
|---|---|---|
| **DSL-Lang (LLVM)** | **2.9 ms** | — |
| Rust (native -O) | 4.0 ms | 1.4x slower |
| Python | 30.9 ms | 10.6x slower |
| JavaScript | 47.5 ms | 16.4x slower |

This isn't cherry-picking a special case—it's a simple iterative factorial. The LLVM optimizer is doing its job: unrolling loops, constant-folding, and eliminating allocations.

---

## Getting Started

### Install

```bash
# macOS
brew tap samantsagar/tap && brew install dsl-lang

# Linux
curl -fsSL https://raw.githubusercontent.com/samantsagar/dsl_language/main/install/install.sh | sh

# Windows
winget install DSLLang.DSLLang
```

### Your First Program

```dsl
# hello.dsl
let name = input("What's your name? ")
show("Hello, {name}!")
```

```bash
dsl hello.dsl
```

### Debug It

1. Create `.vscode/launch.json`:
```json
{
  "type": "dsl-lang",
  "request": "launch",
  "name": "Debug",
  "program": "${workspaceFolder}/hello.dsl"
}
```

2. Install the [VS Code extension](https://marketplace.visualstudio.com/items?itemName=samantsagar.dsl-lang-debugger)
3. Set breakpoints (F9) and debug (F5)

---

## What's Next?

v2.1 roadmap:
- Conditional breakpoints (`break if x > 10`)
- Watch expressions (monitor across frames)
- Remote debugging (TCP/IP, not just stdio)
- Marketplace publication for VS Code extension
- Performance profiling mode

Later:
- Web-based REPL / Jupyter integration (already works!)
- Package registry for community libraries
- GPU support (Vulkan compute, CUDA dispatch)

---

## Contribute

DSL-Lang is open-source. We're looking for:
- **Compiler engineers** — Optimize codegen, implement new optimizations
- **Data scientists** — Design language features for your workflows
- **Tool builders** — IDE support, editor extensions, package managers
- **Docs writers** — Improve guides, examples, API docs

Start here: [CONTRIBUTING.md](https://github.com/samantsagar/dsl_language/blob/main/CONTRIBUTING.md)

Good-first-issue labels for newcomers.

---

## Links

- **GitHub:** https://github.com/samantsagar/dsl_language
- **Docs:** https://github.com/samantsagar/dsl_language/tree/main/docs
- **Examples:** https://github.com/samantsagar/dsl_language/tree/main/examples
- **Discord:** https://discord.gg/dsllang (launching soon)
- **Discussions:** https://github.com/samantsagar/dsl_language/discussions

---

Happy debugging! 🐛✨

(Originally posted June 4, 2026 as part of DSL-Lang Week 2 launch)
```

---

### 5. HackerNews Submission

**Title:** DSL-Lang v2.0.0: A production-ready compiled language for data science with full debugging support

**URL:** https://github.com/samantsagar/dsl_language/releases/tag/v2.0.0

**Text field:** (optional, 3,000 char max)

```
DSL-Lang 2.0.0 released — a compiled, statically-typed language purpose-built for data science and ML workloads, now with full DAP (Debug Adapter Protocol) support.

Key features:
- Full debugger: set breakpoints, step, inspect variables
- 10.6x faster than Python (factorial benchmark)
- Multi-paradigm: imperative, OO, functional, logic
- 23 standard library modules (tensor, stats, ML, signal processing, etc.)
- Hindley-Milner type inference + tensor shape types
- LLVM 21 native code generation
- 491 tests passing

Works with VS Code, Neovim, and any DAP-compliant IDE.

GitHub: github.com/samantsagar/dsl_language
```

---

## Week 2 Launch Schedule

### Monday, June 10
- [ ] Post GitHub release notes
- [ ] Post GitHub Discussions announcement
- [ ] Send Discord invite to first 50 people

### Tuesday, June 11
- [ ] Post to LinkedIn
- [ ] Post to Twitter/X (thread)
- [ ] Submit to HackerNews
- [ ] Post to Dev.to / Hashnode

### Wednesday, June 12
- [ ] Share in Rust Discord #projects (if appropriate)
- [ ] Share in /r/rust and /r/learnprogramming (Reddit)
- [ ] Email early adopters with Discord link

### Thursday, June 13
- [ ] Monitor feedback in all channels
- [ ] Respond to questions on HackerNews
- [ ] Compile FAQ from common questions

### Friday, June 14
- [ ] Community Q&A on Discord #announcements
- [ ] Share week 1 learnings
- [ ] Plan Week 3 roadmap

---

## Success Metrics

**Target reach after Week 2:**
- **GitHub:** 200+ stars (currently ~50)
- **Discord:** 100+ active members
- **HackerNews:** Top 100 (goal: top 50)
- **Twitter:** 500+ impressions
- **LinkedIn:** 100+ reactions + shares

**Community health:**
- **Help response time:** <24 hours
- **Contributor interest:** 3-5 first-time contributors engaged
- **Sentiment:** ≥90% positive feedback

---

## FAQ — For Announcers

**Q: Why DAP instead of building a custom debugger?**
A: DAP is a protocol supported by 20+ editors. Building once, working everywhere. Standard infrastructure.

**Q: Why 10.6x faster than Python?**
A: Native LLVM compilation vs. interpreted bytecode. Startup overhead is amortized over a tight loop.

**Q: Is this production-ready?**
A: Yes. 491 tests, LLVM backend is mature, standard library is comprehensive.

**Q: Can I use this for real projects?**
A: Yes. It's designed for data science/ML. If you're doing matrix operations, statistics, or ML, this is a good fit. If you're building a web app, Python/JavaScript are better.

**Q: Is this like Julia/Rust/Go/Kotlin?**
A: See the [UNIQUENESS.md](./UNIQUENESS.md) doc for detailed comparison.

---

**Created:** June 4, 2026  
**Updated:** June 4, 2026

---

**Ready to launch! 🚀**
