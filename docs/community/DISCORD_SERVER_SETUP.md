# Discord Server Setup Guide — DSL-Lang Community

**Purpose:** Complete setup instructions for the official DSL-Lang Discord server  
**Time Required:** 15-20 minutes  
**Difficulty:** Easy

---

## Step 1: Create the Server (2 minutes)

1. Go to **Discord.com** and log in
2. Click the **+** icon on the left sidebar (below your current servers)
3. Select **Create a server**
4. Choose **Start from scratch**
5. **Server name:** `DSL-Lang Community`
6. **Region:** Choose closest to your location (or `Automatic`)
7. Click **Create**

---

## Step 2: Set Server Icon & Description (3 minutes)

1. Right-click the server name → **Server Settings**
2. Click **Server Icon** (or drag image to upload)
   - **Recommended:** Use DSL-Lang logo if available, or a simple text logo "DSL"
   - **Size:** 512x512 PNG recommended
3. Click **Overview** (left sidebar)
4. **Server Description:** Copy this exactly:
   ```
   Official community for DSL-Lang, a compiled programming language 
   designed for data science and machine learning workloads. 
   
   Join us to discuss language features, share projects, ask questions, 
   and connect with other DSL-Lang developers.
   ```
5. Click **Save Changes**

---

## Step 3: Create Channels (8 minutes)

Delete the default "general" channel, then create these channels in order:

### 📢 **#announcements** (Important!)
1. Click **+** next to CHANNELS
2. **Channel name:** `announcements`
3. **Channel type:** Text
4. **Topic:** `Release news, major updates, roadmap, and launch announcements`
5. Click **Create Channel**
6. Right-click the channel → **Edit Channel**
7. Go to **Permissions** tab
8. Find `@everyone` role
9. **Disable:** "Send Messages" (only you/mods can post)
10. Click **Save Changes**

### 🎉 **#introductions**
1. Create new text channel
2. **Channel name:** `introductions`
3. **Topic:** `Welcome! Please introduce yourself — name, experience level, what brings you to DSL-Lang?`
4. Save

### 💬 **#general**
1. Create new text channel
2. **Channel name:** `general`
3. **Topic:** `Casual discussion, off-topic banter, random chat`
4. Save

### ❓ **#help**
1. Create new text channel
2. **Channel name:** `help`
3. **Topic:** `Questions about DSL-Lang, troubleshooting, installation help. Tag @moderators for urgent questions.`
4. Save

### 🚀 **#showcase**
1. Create new text channel
2. **Channel name:** `showcase`
3. **Topic:** `Share your DSL-Lang projects, code examples, demos, and creative uses`
4. Save

### 🔧 **#development**
1. Create new text channel
2. **Channel name:** `development`
3. **Topic:** `Compiler design discussion, language features, internal architecture, contributing to DSL-Lang`
4. Save

### 📚 **#showcase-libraries**
1. Create new text channel
2. **Channel name:** `showcase-libraries`
3. **Topic:** `Third-party libraries, integrations, tools built for DSL-Lang`
4. Save

### 🤖 **#bots** (Optional but recommended)
1. Create new text channel
2. **Channel name:** `bots`
3. **Topic:** `Bot logs, commands, and automation. Bot messages only.`
4. Save

---

## Step 4: Create Custom Invite Link (2 minutes)

1. Go to **Server Settings** → **Invites**
2. Click **Create Invite**
3. **Channel:** #introductions (so new members land there)
4. **Max uses:** Unlimited (or 50 if you prefer)
5. **Expires after:** Never
6. Click **Create Invite**
7. Copy the invite link (it will look like `https://discord.gg/xxxxx`)
8. **Note this URL — you'll share it everywhere**

---

## Step 5: Welcome Message Setup (3 minutes)

### Add a Welcome Embed in #announcements

1. Click the **#announcements** channel
2. Post this message (copy-paste the exact text):

```
🎉 **Welcome to DSL-Lang Community!** 🎉

Hello! You've joined the official community for DSL-Lang, a compiled programming language built for data science and machine learning.

**What is DSL-Lang?**
✨ Compiled to LLVM — fast as Rust, easy as Python
📊 Built for data science — tensors, statistics, ML builtins
🔧 Full debugger — set breakpoints in VS Code
📚 24+ standard library modules

**Quick Links:**
📖 **Docs:** https://github.com/dsl-lang/dsl_lang
🐙 **GitHub:** https://github.com/dsl-lang/dsl_lang
💬 **Discussions:** https://github.com/dsl-lang/dsl_lang/discussions

**Getting Started:**
1. Say hi in #introductions
2. Ask questions in #help
3. Share projects in #showcase
4. Discuss compiler internals in #development

**Server Rules:**
✅ Be respectful and kind
✅ No spam or self-promotion (except #showcase)
✅ Search before asking (many questions already answered)
✅ Report issues to @moderators

Welcome aboard! 🚀
```

3. Press **Send**
4. Click the three dots on that message → **Pin Message**

---

## Step 6: Channel Welcome Posts (5 minutes)

Post these as the first message in each channel (pin them):

### #introductions
```
👋 **Welcome to #introductions!**

Tell us about yourself:
• Your name (or what you like to be called)
• Your experience level (beginner, intermediate, expert)
• What brings you to DSL-Lang?
• One interesting project you want to build

Looking forward to meeting you! 😊
```

### #help
```
❓ **Getting Help**

This channel is for:
• Installation questions
• Syntax questions
• Troubleshooting errors
• How-to questions

**Before posting:**
1. Check the docs: https://github.com/dsl-lang/dsl-lang/tree/main/docs
2. Search existing threads (Ctrl+F in browser)
3. Read the error message carefully

**How to ask:**
```
What I'm trying to do:
[explain clearly]

What I tried:
[code or steps]

Error I got:
[full error message]
```

We're here to help! 🙌
```

### #showcase
```
🚀 **Showcase Your Work!**

Share your DSL-Lang projects, scripts, and ideas:
• Machine learning experiments
• Data science pipelines
• Cool algorithms
• Visualizations
• Educational examples

Format:
**Project:** [name]
**What it does:** [brief description]
**Code:** [link or paste]
**Try it:** `dsl your_script.dsl`

Can't wait to see what you build! ✨
```

### #development
```
🔧 **Compiler & Language Development**

This channel is for:
• Compiler design discussions
• Language feature proposals
• Performance optimization ideas
• Contributing to DSL-Lang

**Good starting points:**
📖 Architecture: https://github.com/dsl-lang/dsl_lang/blob/main/docs/ARCHITECTURE.md
📋 Contributing: https://github.com/dsl-lang/dsl_lang/blob/main/CONTRIBUTING.md
🎯 Issues: https://github.com/dsl-lang/dsl_lang/issues

All skill levels welcome! Ask questions freely.
```

### #showcase-libraries
```
📚 **Community Libraries & Tools**

Found or built something awesome? Share it here:
• Third-party libraries
• Editor integrations
• Build tools
• Documentation generators
• IDE extensions

Format:
**Name:** [library name]
**Link:** [GitHub/website]
**What it does:** [description]
**Installation:** [how to use it]

Help the community discover great tools! 🛠️
```

---

## Step 7: Set Up Roles (Optional but Recommended) (3 minutes)

1. Go to **Server Settings** → **Roles**
2. Click **Create Role**
3. Create these roles:

**Role: @Moderator**
- Color: Red or Orange
- Permissions: Check all moderation boxes (Kick, Ban, Delete Messages, etc.)

**Role: @Contributors**
- Color: Blue
- Permissions: No special permissions (for recognition)

**Role: @Bots**
- Color: Gray
- Permissions: No special permissions (for future bot integration)

---

## Step 8: Server Settings Polish (2 minutes)

1. Go to **Server Settings** → **Moderation**
2. **Verification level:** Set to `Low` (reduces friction for new members)
3. **Default notification settings:** `Only @mentions`
4. **Content filter:** `Medium` (filters explicit content)

---

## Step 9: Get Your Invite Link & Test It (1 minute)

1. Go to **Server Settings** → **Invites**
2. Find your created invite
3. Copy the full URL (e.g., `https://discord.gg/dsllang`)
4. Test it in an incognito window to ensure it works
5. **Save this URL** — you'll use it everywhere:
   - GitHub README
   - Documentation
   - Announcements
   - Social media posts

---

## Done! ✅

Your DSL-Lang Discord server is ready. 

### Next Steps:
1. **Share the invite link** with early adopters
2. **Post the server link** in:
   - GitHub README (add Discord badge)
   - CONTRIBUTING.md
   - GitHub Discussions pinned post
   - Twitter announcement
   - All social media

3. **Pin important messages:**
   - Welcome message in #announcements
   - Channel guides in each channel

4. **Post in #announcements:**
   ```
   🚀 Welcome to the DSL-Lang Discord! 

   We're officially launching v2.0.0 today with a full Debug Adapter Protocol (DAP) server.
   
   Excited to build this community with you all! 🎉
   
   📖 Docs: https://github.com/dsl-lang/dsl-lang
   🔗 GitHub: https://github.com/dsl-lang/dsl-lang
   ```

---

## Troubleshooting

**Q: How do I change the server icon later?**  
A: Server Settings → Icon → Upload new image

**Q: Can I reorder channels?**  
A: Yes, drag channels in the left sidebar to reorder them

**Q: How do I make a channel private?**  
A: Right-click channel → Edit → Permissions → Restrict access to specific roles

**Q: I want to add a custom emoji**  
A: Server Settings → Emoji → Upload. Requires Discord Nitro or Server Boost

---

**Server setup complete! Time to build the community. 🚀**
