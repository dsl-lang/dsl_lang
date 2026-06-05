# Discord Moderation Guide — DSL-Lang Community

**Purpose:** Guidelines for maintaining a healthy, productive community  
**Audience:** Server moderators and members  
**Effective Date:** June 2026

---

## Community Values

Our community is built on:
- **Respect** — Treat everyone with kindness, regardless of experience level
- **Inclusivity** — Welcome beginners and experts alike
- **Curiosity** — Ask questions freely; there are no silly questions
- **Collaboration** — Help each other learn and grow
- **Integrity** — Be honest; give credit for ideas and code

---

## Server Rules

### ✅ DO

1. **Be respectful** — No personal attacks, insults, or harassment
2. **Stay on topic** — Keep #general for off-topic chat; use #help for questions
3. **Search before asking** — Use Ctrl+F to check if your question is already answered
4. **Share constructively** — Critique ideas, not people
5. **Give credit** — Link to original sources, mention authors
6. **Read pinned messages** — Start channels with pinned guides
7. **Use threads** — Keep conversations organized; use reply threads to avoid clutter
8. **Report issues** — Tell @moderators about rule violations

### ❌ DON'T

1. **Spam** — No repeated messages, self-promotion (except #showcase), or commercial ads
2. **Off-topic recruitment** — Don't DM members with job offers or unsolicited links
3. **Share credentials** — Never paste API keys, tokens, passwords in chat
4. **Harassment** — No bullying, gatekeeping, or hostile behavior
5. **NSFW content** — No explicit images, language, or topics
6. **Toxicity** — No drama, venting, or negative attitudes toward individuals
7. **Impersonation** — Don't pretend to be someone else
8. **Spam links** — Multiple links without context are suspicious

---

## Channel Guidelines

### 📢 #announcements
- **Purpose:** Release news, major updates, roadmap changes
- **Who can post:** Moderators only
- **Frequency:** ~1-2 posts per week
- **Format:** Use embeds with clear sections (What's New, Why It Matters, Next Steps)

**Example post:**
```
🎉 DSL-Lang v2.1.0 Released!

🔧 What's New:
- Conditional breakpoints in debugger
- Watch expressions
- Remote debugging via TCP

📈 Performance:
- 8% faster tensor ops
- 12% less memory for large arrays

🚀 Try it:
brew install dsl-lang --HEAD
```

---

### 🎉 #introductions
- **Purpose:** Welcome new members
- **Expected format:** Name, experience level, what brings you to DSL-Lang
- **Moderation:** React with emoji to welcome, but don't interrupt introductions
- **Keep it light** — No judgment about experience level

**Moderator tip:** Pin great introductions; react with 👋 to welcome

---

### 💬 #general
- **Purpose:** Casual chat, off-topic discussion
- **Allowed:** Memes, random questions, language discussion (not code)
- **Not allowed:** Spam, self-promotion, heated debates
- **Tone:** Friendly and informal

**Moderator tip:** If a discussion becomes serious, suggest moving to #development or #help

---

### ❓ #help
- **Purpose:** Troubleshooting, installation, how-to questions
- **Expected format:**
  ```
  What I'm trying to do:
  [explain clearly]
  
  What I tried:
  [code or steps you took]
  
  Error I got:
  [full error message]
  ```
- **Response time goal:** <24 hours
- **Use threads:** Keep related answers in one thread

**Moderator tip:** Create threads for long conversations; pin solutions for common issues

---

### 🚀 #showcase
- **Purpose:** Share projects, demos, and creative work
- **Expected format:**
  ```
  **Project:** [name]
  **What it does:** [description]
  **Code:** [GitHub link or paste]
  **Demo:** [screenshot, link, or description]
  ```
- **Tone:** Celebrate all skill levels — beginner projects are welcome
- **Feedback:** Give constructive comments; ask questions to show interest

**Moderator tip:** React with 🎉 to encourage creators; pin exceptional projects

---

### 🔧 #development
- **Purpose:** Compiler design, language features, contributing
- **Topics:**
  - Compiler architecture questions
  - Language feature proposals
  - Performance optimization ideas
  - Contributing to DSL-Lang
- **Tone:** Technical but welcoming — explain jargon for newcomers
- **Use threads:** Complex discussions should be in threads

**Moderator tip:** Link to relevant GitHub issues; encourage contributors

---

### 📚 #showcase-libraries
- **Purpose:** Third-party tools, libraries, integrations
- **Expected format:**
  ```
  **Name:** [library name]
  **Link:** [GitHub/website]
  **What it does:** [description]
  **Installation:** [how to use it]
  **Author:** @username or mention
  ```
- **Tone:** Neutral; showcase all tools fairly
- **Verification:** Ask for GitHub link or source

**Moderator tip:** Pin popular libraries; verify sources before promotion

---

### 🤖 #bots
- **Purpose:** Bot commands, logs, automation
- **Who can post:** Bots and moderators only
- **Cleanup:** Delete bot test messages after they're no longer needed

---

## Moderation Actions

### 1. **Gentle Reminders** (First violation)

React with a 🚨 emoji and reply:
```
Hey @user! Just a friendly reminder:
[rule that was violated]

Let's keep the community welcoming for everyone. Thanks! 😊
```

**Examples:**
- User posts promotional link in #general → remind to use #showcase
- User shares credentials → explain security, ask to edit message
- Off-topic debate in #help → suggest #development instead

---

### 2. **Direct Messages** (Repeated violations)

Send a private message:
```
Hi @user,

I noticed [behavior] in #[channel]. Our server rules ask that [rule].

I know it might've been unintentional, but let's keep our community 
friendly and on-topic.

If you have questions about the rules, happy to chat! 

— @moderator
```

**Examples:**
- User spams multiple times
- User is subtly gatekeeping or discouraging people
- User keeps going off-topic after multiple reminders

---

### 3. **Timeout** (Continued violations)

Use Discord's timeout feature (right-click user → Timeout):
- **Duration:** 1 hour (first time), 1 day (second time), 7 days (third time)
- **Reason:** `Violation of server rules. See #announcements for guidelines.`

**When to timeout:**
- User ignores multiple reminders
- User is being hostile or harassing
- User is flooding/spamming
- User shares malicious content

---

### 4. **Ban** (Severe or repeated violations)

Use Discord's ban feature (right-click user → Ban):
- **Reason:** `Repeated violation of server rules / Harassment / Spam`
- **Message:** Post in #announcements (optionally) explaining why

**When to ban:**
- User after multiple timeouts
- User posting NSFW content deliberately
- User being abusive/harassing
- User impersonating others
- Spam bot accounts

---

## Handling Specific Issues

### Q: User asks a question that's already answered
**A:** Reply with a thread link:
```
Great question! This was discussed here: [thread link]

Feel free to ask follow-ups if the old answer doesn't help. 😊
```

---

### Q: User shares their GitHub token by accident
**A:** Immediately:
1. Ask them to delete the message (react with 🚨)
2. Tell them to revoke the token at github.com/settings/tokens
3. Delete their message after they confirm
4. Send a private message with security tips

**Never** publicly shame; everyone makes mistakes.

---

### Q: User wants to promote their project/product
**A:** It depends:
- **In #showcase?** ✅ Allowed (with project description format)
- **In #general or other channels?** ❌ Redirect to #showcase
- **Unsolicited DMs?** Ban for spam

---

### Q: Two users disagree or get heated
**A:** 
1. React with 🕊️ emoji
2. Reply publicly:
   ```
   Hey @user1 and @user2! 
   
   I appreciate the discussion, but let's keep it constructive.
   Remember: we disagree on ideas, not people. 💙
   
   If this is off-topic, feel free to take it to DMs.
   ```
3. If it continues, move to a thread or ask them to DM

---

### Q: User asks for help with homework/assignment
**A:** You can help, but:
- Don't give complete solutions
- Ask guiding questions instead
- Point to documentation
- Encourage them to try first

**Example:**
```
Great question! Here's a hint:
- Read the section on [docs link]
- Try implementing just [smaller part] first
- Then come back if you're stuck

What have you tried so far?
```

---

## Moderator Responsibilities

### Daily
- [ ] Check #help for unanswered questions (respond within 24h)
- [ ] Monitor #general for spam/off-topic
- [ ] Reply to #introductions with welcome emoji

### Weekly
- [ ] Check #announcements for clarity and impact
- [ ] Pin important discussions in #development
- [ ] Review #showcase for highlighted projects
- [ ] Reply to GitHub issues/discussions if mentioned in Discord

### Monthly
- [ ] Review moderation logs for patterns
- [ ] Discuss community health with other moderators
- [ ] Plan announcements or events
- [ ] Update FAQs if same questions keep coming up

---

## Escalation Path

1. **User breaks minor rule** → Gentle reminder
2. **User continues** → DM and warning
3. **User still continues** → 1-hour timeout
4. **Repeated violations** → 1-day timeout
5. **Multiple timeouts** → 7-day timeout or ban

**Exception:** Severe violations (harassment, NSFW, threats) → Immediate ban

---

## FAQ for Moderators

**Q: Can users voice dissent about rules?**  
A: Yes! Encourage them to DM a moderator. Be open to feedback and adjust if needed.

**Q: What if a user disagrees with a moderation action?**  
A: Explain the rule privately. If they keep pushing, they're now being hostile (handle accordingly).

**Q: Should we have structured discussions/AMA sessions?**  
A: Yes! Pin them in #development. Example: "Ask the compiler team anything" once a month.

**Q: How do we handle contributors vs. casual members?**  
A: Same rules apply to everyone. But acknowledge their contributions in #showcase or with a special emoji reaction.

**Q: Can we recruit volunteers for other projects?**  
A: Not in #general or via DM. Create a #jobs or #opportunities channel if you want to allow it.

---

## Sample Welcome DM for Moderators

When first joining the team:

```
Hey @user,

Welcome to the DSL-Lang moderation team! 🎉

Your role:
- Monitor #[channels] for rule violations
- Respond to #help questions within 24h
- Welcome new members in #introductions
- Escalate serious issues to [lead mod]

We value:
✅ Patience and kindness
✅ Explaining rules, not just enforcing them
✅ Assuming good intent
✅ Having fun and building community

Questions? DM me or the team anytime.

Thanks for helping us build an awesome community! 💙
```

---

## Resources

- [Discord Safety Center](https://discord.com/safety)
- [DSL-Lang CONTRIBUTING guide](https://github.com/dsl-lang/dsl_lang/blob/main/CONTRIBUTING.md)
- [DSL-Lang CODE_OF_CONDUCT](https://github.com/dsl-lang/dsl_lang/blob/main/CODE_OF_CONDUCT.md)

---

**Last updated:** June 2026  
**Next review:** July 2026  
**Moderators:** [Add names as you grow the team]

---

**Happy moderating! You're helping build an amazing community. 💙**
