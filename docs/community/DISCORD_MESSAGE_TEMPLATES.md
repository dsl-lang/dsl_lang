# Discord Message Templates — DSL-Lang Community

**Purpose:** Ready-to-use messages for your Discord server  
**How to use:** Copy the text, paste into Discord, and send  
**Note:** Discord doesn't support markdown in messages, but uses text formatting

---

## Server-Wide Welcome (Post in #announcements)

```
🎉 **Welcome to the DSL-Lang Community!** 🎉

Hello! You've joined the official home for DSL-Lang, a compiled programming language 
built from the ground up for data science and machine learning.

📊 **What is DSL-Lang?**
✨ Compiled to LLVM — as fast as Rust, as easy as Python
📈 Built for ML — native tensors, statistics, 24+ data science modules
🐛 Full debugger — set breakpoints in VS Code, step through code
🎓 Open source — Rust-based compiler, all code on GitHub

💡 **Fun Facts:**
⚡ 10.6x faster than Python (same benchmark)
📚 491+ passing tests
🤝 Multi-paradigm (imperative, OO, functional, logic)
🔐 Static type system with shape inference for tensors

🚀 **Getting Started:**
1. Say hi in #introductions
2. Install: brew install dsl-lang (macOS) or curl -fsSL https://raw.githubusercontent.com/dsl-lang/dsl_lang/main/install/install.sh | sh (Linux)
3. Try the examples: https://github.com/dsl-lang/dsl_lang/tree/main/examples
4. Join the conversation!

📖 **Links:**
🐙 GitHub: https://github.com/dsl-lang/dsl_lang
📚 Docs: https://github.com/dsl-lang/dsl_lang/tree/main/docs
💬 Discussions: https://github.com/dsl-lang/dsl_lang/discussions

🤝 **Be Awesome:**
✅ Be respectful and kind to everyone
✅ Search before asking (your question might be answered already)
✅ Help newcomers — we all started somewhere
✅ Share your projects in #showcase
✅ Report issues to @moderators

Let's build something amazing together! 🚀💙
```

---

## #introductions Channel

### Channel Description (in Discord)
```
Welcome! Please introduce yourself — your name, experience level with DSL-Lang, 
and what brings you here. Looking forward to meeting you! 😊
```

### Pinned Welcome Message
```
👋 Welcome to #introductions!

Tell us about yourself:
• Your name (or what you like to be called)
• Your background (student, professional, hobbyist)
• Your experience level with programming (beginner, intermediate, expert)
• What brings you to DSL-Lang? (interested in compilers, need a data science language, etc.)
• One project you'd love to build

Don't worry about being perfect — we're all learning! 😊
```

### Moderator Response Template
```
Welcome @[name]! 🎉

Great to have you here! [Comment on something they said to show you read their intro]

Looking forward to your projects! Feel free to ask questions anytime — 
that's what #help is for. 😊
```

---

## #help Channel

### Channel Description
```
Questions about DSL-Lang, troubleshooting, installation help, syntax questions. 
Tag @moderators for urgent questions. Use threads to keep conversations organized.
```

### Pinned Help Guide
```
❓ **Getting Help in DSL-Lang**

**Before posting:**
1. Check the docs: https://github.com/dsl-lang/dsl_lang/tree/main/docs
2. Search this channel (Ctrl+F in browser)
3. Check GitHub Issues: https://github.com/dsl-lang/dsl_lang/issues
4. Read the error message carefully

**How to ask a great question:**

```
What I'm trying to do:
[Be specific. Include context.]

What I tried:
[Show your code or the steps you took]

Error I got:
[Full error message or unexpected behavior]

System info:
[OS, DSL-Lang version, Rust version if building from source]
```

**Example:**
```
What I'm trying to do:
Train a simple neural network on MNIST

What I tried:
```dsl
let model = linear(784, 10)
let loss = cross_entropy(model(x), y)
```

Error I got:
error: type mismatch
expected: tensor[float, batch, 10]
got: array[float]
```

**Pro tips:**
💡 Use code blocks (triple backticks) for code
💡 Don't take silence personally — people might be thinking
💡 Mention if you found something close but not quite right
💡 Say thanks! 😊

We're here to help! 🙌
```

### Moderator Response Template (Quick Answer)
```
Hey @[user]! Good question.

[Quick answer]

If that doesn't work, follow up with the question format 👆
```

### Moderator Response Template (Pointing to Docs)
```
Great question! Check out this section of the docs:
[link]

The key part is: [brief explanation]

Try implementing that and let me know if you get stuck! 💪
```

### Moderator Response Template (Escalation)
```
Interesting bug! This might be worth opening a GitHub issue:
https://github.com/dsl-lang/dsl_lang/issues

Include the question format above + exact steps to reproduce, 
and the team will investigate. Thanks! 🙏
```

---

## #general Channel

### Channel Description
```
Casual discussion, off-topic banter, random chat. Keep project discussions 
in #showcase and language features in #development.
```

### Pinned Guidelines
```
💬 **#general Chat Tips**

This channel is for:
✅ Casual conversation and memes
✅ Random programming thoughts
✅ Questions about how to approach problems (not specific DSL syntax)
✅ Fun stuff!

Move to other channels:
→ #help for specific DSL questions
→ #development for language features or compiler design
→ #showcase to share projects

Keep it positive! 💙
```

---

## #showcase Channel

### Channel Description
```
Share your DSL-Lang projects, demos, scripts, and creative uses. 
All skill levels welcome!
```

### Pinned Showcase Format
```
🚀 **Sharing Your Work**

Post format:
**Project:** [name]
**Description:** [what it does, 1-2 sentences]
**Code:** [GitHub link, gist, or paste below]
**Demo:** [screenshot, output, or description]

Examples:
🔍 A web scraper that analyzes data
🎮 A game scoring system
📊 Data visualization pipeline
🤖 ML experiment results
📚 Tutorial code for a blog post

Can't wait to see what you build! ✨

**Feedback guide:**
👍 React with emoji to show appreciation
💬 Ask questions to show interest: "How did you handle X?"
🌟 Share exceptional projects in #announcements

Remember: All skill levels are welcome here!
```

### Moderator Response Template
```
This is awesome @[user]! 🎉

[Comment on the technical approach, cool aspect, or difficulty level]

Have you thought about [next step] next?

Great work! 💪
```

---

## #development Channel

### Channel Description
```
Compiler design discussion, language feature proposals, performance optimization ideas. 
Contributing to DSL-Lang. All questions welcome!
```

### Pinned Development Resources
```
🔧 **Contributing & Development Discussion**

**Good starting points:**
📖 Architecture Guide: https://github.com/dsl-lang/dsl_lang/blob/main/docs/ARCHITECTURE.md
📋 Contributing: https://github.com/dsl-lang/dsl_lang/blob/main/CONTRIBUTING.md
🎯 GitHub Issues: https://github.com/dsl-lang/dsl_lang/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22
📚 Language Spec: https://github.com/dsl-lang/dsl_lang/blob/main/docs/LANGUAGE_SPEC.md

**Discussion topics:**
🔨 Building/extending the language
🚀 Performance improvements
🐛 Bug investigations
💡 Feature proposals
🤝 Code reviews

**New contributors:** Start with issues labeled "good-first-issue". 
Ask questions here first — no question is too basic!

All skill levels welcome. Let's build this together! 🚀
```

### Discussion Starter Template
```
**Question:** [Title]

**Context:** [What you're trying to understand]

**What I found:** [Link to code, docs, or relevant issue]

**My thoughts:** [What you think might be happening]

Does this make sense? [Tag @moderators or @[expert] if urgent]
```

---

## #showcase-libraries Channel

### Channel Description
```
Third-party libraries, integrations, and tools built with DSL-Lang. 
Help the community discover awesome projects!
```

### Pinned Library Format
```
📚 **Sharing Libraries & Tools**

Post format:
**Name:** [library name]
**Link:** [GitHub, crates.io, or website]
**What it does:** [description, 2-3 sentences]
**Installation:** [command or setup steps]
**Author:** @[username] or mention

Example:
**Name:** dsl-pandas
**Link:** https://github.com/[user]/dsl-pandas
**What it does:** Adds dataframe operations similar to Python's pandas
**Installation:** dsl-pkg add dsl-pandas
**Author:** @[user]

**Guidelines:**
✅ Original projects
✅ Verified sources (must have GitHub link)
✅ Works with recent DSL-Lang version
❌ Spam or self-promotion without substance
❌ Dead/abandoned projects (unless clearly marked)

Questions about a library? Ask in the thread!
```

---

## Important Announcements

### New Release Announcement
```
🎉 **DSL-Lang v[X.Y.Z] Released!**

📦 Download: https://github.com/dsl-lang/dsl_lang/releases/tag/v[X.Y.Z]

✨ **What's New:**
[List 3-5 major features]

📈 **Performance:**
[Benchmark highlights if applicable]

🚀 **Try it:**
brew install dsl-lang
(or use the installer for your OS)

📖 **Full details:** [Link to release notes or blog post]

Questions? Ask in #help!

Thanks to all contributors! 💙
```

### Maintenance Window
```
⚠️ **Server Maintenance Notice**

We'll be doing some server updates on [date] at [time] UTC.

Expected impact: [Brief description]

Questions? DM @[moderator]

Thanks for your patience! 🙏
```

### Community Guidelines Reminder
```
📋 **Community Guidelines Reminder**

Just want to remind everyone of a few things:
✅ Be respectful
✅ Use threads to keep conversations organized
✅ Search before asking (might be answered already)
✅ Give credit when sharing others' work
✅ Help newcomers feel welcome

Thanks for keeping our community awesome! 💙
```

---

## Responding to Negative Behavior

### Gentle Reminder (First Violation)
```
Hey @[user]! Just a friendly reminder:
[Describe what happened and why it's against the rules]

Let's keep the community welcoming for everyone. Thanks! 😊
```

### Second Reminder (DM)
```
Hi @[user],

I noticed [behavior] in #[channel]. Just wanted to check in — 
I'm sure it wasn't intentional.

Our server guidelines ask that [rule]. 

Happy to chat if you have questions about the rules. 

— @[moderator]
```

---

## Closing Messages

### Monthly Community Reflection
```
📊 **Month in Review**

Hi everyone! Here's what happened in [Month]:

📈 Stats:
[Number] new members
[Number] projects shared in #showcase
[Number] discussions in #development

🌟 Highlights:
[Notable contributions or projects]

❤️ Thank you to our community! You make this awesome.

What's one thing you want to see next? Reply below! 👇
```

### Friday Fun Prompt
```
🎉 **Friday Fun Question**

What's one awesome thing you built with DSL-Lang this week? 
(Or something you learned, or want to learn!)

Share in a thread below! 👇
```

---

## Quick Copy-Paste Formatting

**Bold:** **text here**
*Italic:* *text here*
~~Strikethrough:~~ ~~text here~~
`Code:` `code here`
```
Code block:
```
multi-line code
```
```

**Emoji shortcuts** (Discord will auto-complete):
:tada: = 🎉
:rocket: = 🚀
:heart: = ❤️
:thinking: = 🤔
:thumbsup: = 👍

---

**These templates are yours to customize!**

Add inside jokes, team names, or personality. The goal is to make your community 
feel welcoming and exciting.

Last updated: June 2026
