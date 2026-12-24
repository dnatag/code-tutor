# code-tutor

A desktop app that teaches you your own codebase: short lessons on the left, the project's code on the right. Select lines and right-click to ask about them. The answer appears under those lines.

It works with any coding agent that speaks the [Agent Client Protocol](https://agentclientprotocol.com). OpenCode, Pi, omp, Claude Code and Codex are built in.

**Status:** early. There are no downloads yet, so you build it yourself. It is used on macOS, and tested automatically on Linux and Windows.

## Run it

You need [Rust](https://rustup.rs), [Node.js](https://nodejs.org) 24 or later, [what Tauri needs](https://v2.tauri.app/start/prerequisites/) on your system, and at least one of those agents, already signed in.

```sh
npm install
npm run tauri dev
```

`npm run tauri build` makes an app you can install.

## Use it

Click **Learn a new project** and pick its folder. Say what you already know well, such as "Python, some SQL", and lessons will compare new ideas with it. Change it at any time with **You**.

The first lesson comes right away. While you read it, the agent plans the rest of the course and writes the next lesson, so it is usually ready when you are. It always stays one lesson ahead, which uses your agent even for a lesson you never open.

A lesson goes through the code in numbered steps, and the same numbers stand beside the lines they are about. Click a step to see its lines, or a number in the code to find its step.

Each lesson ends with a question for you. **Next lesson** finishes the one you are in and starts the next. Click **Lesson 2 of 7** at the top to see the whole course, go back to a lesson or skip ahead.

A course teaches the critical part of a project, not all of it. The list says why each lesson is there and what is left out. The agent chooses, but only you know what you need, so say in a lesson what matters to you, and it changes the course.

An agent can be wrong about your code, so each lesson is checked while you read. One new session looks for mistakes, and another has to agree before a correction goes into the lesson. The line under the lesson says what was corrected and why. This finds many mistakes, not all of them, so the links to the code are still the proof.

The round arrow at the top writes the open lesson, or the whole course, again from the code as it is now. The old version goes only when the new one is complete. Your questions about the code stay, unless you start the whole course again.

Select lines in the code and click **Explain** to ask about them. Type a question, or choose **Summarize**, **Line by line** or **Diagram**. The answer appears under the lines and moves with them when the file changes. If the lines themselves have changed, it says so. The lessons written after that know what you asked. In a diagram, click a box or a step to go to its line. In the chat, ask for a diagram in your own words.

The map beside the code shows the whole file in small, with the numbers of the lesson's steps and a **?** for each of your questions. Click one to go there, or drag along the map to scroll.

To see where a name in the code is defined, ⌘-click it (Ctrl-click on Linux and Windows), or double-click it and choose **Go to definition**. When several places define that name, you get a list. The arrow above the code, or ⌘[ (Alt+← on Linux and Windows), goes back to the line you came from. Both keys are shown below the code. This goes by names and not by types, so it needs nothing installed, but it doesn't find what a library defines.

From lesson 2 on, a lesson begins with a short question about an earlier one, to answer in your head or in the chat. Click **Let me work it out** to be guided with questions and hints instead of getting the answer, or **I’m lost** for a simpler explanation.

The button under the message box says who answers: the agent, its model and how long it thinks first. Click it to change them. Only agents that are installed are offered. Star the models you use often to find them under **Favorites**.

## Your courses

The app opens with your courses. The one you used last is at the top, to go on where you stopped. Search by project, folder or lesson, or show only those in progress or finished. **Courses** brings you back here from a lesson.

The bin removes a course, with its lessons, chats, notes and your questions about the code. The project itself is never touched. **Undo** brings back what you removed, the last course first, until you open a project or close the app. When you have moved a project, its course says that the folder is gone, and lets you point to the new one.

## Learn what changed

When a coding agent has worked for a while, click **Changes** to understand its work before you review it. The app lists unfinished work in every branch and worktree of the repository: everything since the branch began, with uncommitted files. Click **since main** to compare with another branch. On `main` or `develop`, only uncommitted work counts.

You get one short lesson: what is different, a diagram of how it is built, one example before and after, what was decided without asking you, and what to look at before review. Click a box in the diagram to see its code, with the old and new lines together. The bar at the top says how many of the changed files the lesson mentions. Click it to see them all, those it leaves out first.

The lesson is about a copy, so the agent can keep working. The app says when the work has moved on. Files that Git ignores, and uncommitted ones that look like secrets, are not copied. Delete a lesson to delete its copy.

## Choose your agents

This is optional. The app reads `~/.code-tutor-app/agents.toml` each time you open a project:

```toml
default = "claude"      # teaches projects you haven't started yet
hide = ["pi", "omp"]
frontier = ["opus", "fable", "astra", "neon"]    # models that need no help; this is the default

[[agent]]               # another agent that speaks the protocol
id = "goose"
name = "Goose"
command = ["goose", "acp"]

[[agent]]               # a change to a built-in one
id = "opencode"
model = "some/model"    # used if the agent offers it, until you pick another
thinking = "high"       # the same, for how long it thinks first
```

Models outside `frontier` get a checklist with every lesson, against the mistakes that weaker models make. Your list replaces the default one. A name counts when a model has it as whole words, so `"opus"` means every Opus and `"opus 5.6"` only that one.

The built-in ids are `opencode`, `pi`, `omp`, `claude` and `codex`. To try an agent once, set `CODE_TUTOR_AGENT="my-agent --acp"` instead.

## Where things are kept

Your progress stays on your computer: course notes and your background in `~/.code-tutor`, conversations and copies of changes in `~/.code-tutor-app`.

## What the agent can do

On macOS, the agent runs in a sandbox that stops it from changing the project, whichever tools it has. It can still read files, use the network and write its own hidden folders. On other systems nothing enforces this except the agent's own settings, and the app says so before a course starts.

## Contributing

[AGENTS.md](AGENTS.md) explains the layout, the checks and the decisions behind them, for people as well as agents.

## License

[MIT](LICENSE). The icons and fonts in the page have their own licenses; see [THIRD_PARTY.md](THIRD_PARTY.md).
