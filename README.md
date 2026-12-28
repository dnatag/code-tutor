# Know-Why · 所以然

Short courses on the code your agents wrote. Know-Why is a desktop app that teaches you a codebase in short lessons, with the code open beside them.

![Lesson 1 about Know-Why itself. On the left, a diagram of its main parts with a sentence for each. On the right, the code, with step 1 of the lesson marked.](docs/pictures/whole-picture.webp)

Agents can write, review and test code, but you still answer for it. Addy Osmani calls this answerability in his book *Agentic Engineering*:

> Answerability is the guarantee that if someone asks, you can explain why.

A Chinese saying asks for the same, and gives the app both of its names:

> 知其然，知其所以然。<br>
> Know that it is so, and know why it is so.

Your agents have the know-how. Tests can't give you the know-why, and you don't have to read every line for it. You need the whole picture, how the main parts work together, and why the critical ones are the way they are. A course teaches that, and you ask about the details you want to know.

- **The whole picture first.** Lesson 1 draws the main parts of the project and follows one ordinary use through them. Every later lesson says where it is in that picture.
- **What is critical, not everything.** Each lesson says why it is there, and you decide what stays in the course.
- **Made for what you know.** Lessons skip what you know well and explain what is new to you by comparing it with that.
- **Ask about any line.** Select code to get an explanation, a summary or a diagram, right under the lines.
- **Try a change on paper.** In the lab, guess what a change to the code would do, then see how it plays out.
- **Choose another way.** Compare some lines with how you would want them, and hand the change to your coding agent.
- **Checked against the code.** A second agent session looks for mistakes in every lesson, and a third has to agree with each correction. When the code changes later, the lesson says so.
- **Learn what changed.** Get one short lesson about unfinished work in a branch, before you review it.

## How it works

```mermaid
flowchart LR
  You <-->|questions and lessons| App[Know-Why]
  App <-->|instructions and answers| Agent[Your coding agent]
  Agent -->|reads| Project[Your project]
  App <-->|courses and chats| Disk[Your computer]
```

The app has no model of its own. It works with any coding agent that speaks the [Agent Client Protocol](https://agentclientprotocol.com), with the account you already have there. OpenCode, Pi, omp, Claude Code, Codex and Kiro are built in. Your agent reads the code and writes the lessons, so your code goes wherever that agent sends it.

The app and its lessons are in English, Simplified Chinese (简体中文) or Traditional Chinese (繁體中文). [Add your language](docs/add-a-language.md) with a pull request.

**Status:** early. It is used on macOS, and tested automatically on Linux and Windows.

## Install

You need at least one of those agents, already signed in.

| System | How |
|---|---|
| macOS 13 or later, Apple silicon or Intel | [Homebrew](#homebrew-on-macos-and-linux), or a `.dmg` from the [releases](https://github.com/dnatag/know-why/releases) |
| Linux, x64 or ARM64 | [Homebrew](#homebrew-on-macos-and-linux), or an `.AppImage` from the releases |
| Windows, x64 | the `-setup.exe` from the releases |
| anything else | [build it yourself](#build-it-yourself) |

### Homebrew on macOS and Linux

With [Homebrew](https://brew.sh):

```sh
brew install --cask dnatag/tap/know-why
```

On macOS the app goes to your Applications folder, on Linux to `~/Applications` and into the menu of your desktop. `brew upgrade --cask know-why` installs a new version, and `brew uninstall --cask know-why` removes the app but not your courses.

### The first start

The app isn't signed with a certificate from Apple or Microsoft, so your system may warn you, after installing and again after each update:

- **macOS** blocks it. Try to open it, then go to **System Settings → Privacy & Security**, scroll down and click **Open Anyway**. When your project is on another drive or in Documents, Desktop or Downloads, macOS also asks whether Know-Why may read it, and again after each update. If you said no, allow it under **Files & Folders** on the same page and open the app again. If that doesn't help, quit the app and run `tccutil reset All io.github.dnatag.know-why`, and macOS asks again.
- **Windows** may show a blue window. Click **More info**, then **Run anyway**.
- **Linux** doesn't warn. If you downloaded the `.AppImage` yourself, make it executable first: `chmod +x know-why-linux-*.AppImage`.

Each release has a `checksums-sha256.txt` to compare a download with. Homebrew does that for you.

### Build it yourself

You need [Rust](https://rustup.rs), [Node.js](https://nodejs.org) 24 or later, and [what Tauri needs](https://v2.tauri.app/start/prerequisites/) on your system.

```sh
git clone https://github.com/dnatag/know-why
cd know-why
npm install
npm run tauri dev
```

`npm run tauri build` makes an app you can install.

## Use it

The app starts in the language of your computer. Change it on the page with your courses, or under **You**. New courses use it too. A course that you have begun stays in its language until you write the whole course again.

### Start a course

Click **Learn a new project** and pick its folder. It shows which languages and tools the project uses. Say which you know well, which a bit, and which are new to you: lessons skip what you know, and explain what is new by comparing it with what you know. When the agent has read the code, it adds the ideas that the project relies on, such as transactions or mutexes. You can also say how well you know this project, and what you want from it. Change this at any time with **You**.

The first lesson comes right away. It shows the whole picture: a diagram of the project's main parts, then one ordinary use on its way through them. Click a part to see where its code begins. While you read it, the agent plans the rest of the course and writes the next lesson, so it is usually ready when you are. It always stays one lesson ahead, which uses your agent even for a lesson you never open.

### Read a lesson

A lesson goes through the code in numbered steps, and the same numbers stand beside the lines they are about. Click a step to see its lines, or a number in the code to find its step.

![The four numbered steps of a lesson. Step 2 is chosen, and the same number stands beside its line in the code.](docs/pictures/steps.webp)

From lesson 2 on, a lesson begins with a short question about an earlier one, to answer in your head or in the chat, and then says where it is in the whole picture. Click **Let me work it out** to be guided with questions and hints instead of getting the answer, or **I’m lost** for a simpler explanation.

Each lesson ends with a question for you. **Next lesson** finishes the one you are in and starts the next. Click **Lesson 2 of 7** at the top to see the whole course and go back to a lesson.

### Choose what you learn

A course teaches the critical part of a project, not all of it. It goes from the whole to its parts, and from main ideas to details. The agent suggests the lessons and says why each one is there, for example **Risk** or **Hard to change**. You decide: move the lessons that you haven't opened, take off those that you don't need, and add others from **More to choose from**. **I know this** also tells the agent to build on it without explaining it; **Skip** only says that you don't want it. A lesson says which others it builds on. To find lessons about something else, type what you want to understand and click **Find lessons**. The agent looks in the code and suggests some; nothing joins the course until you add it. What you take off stays in the list, so you can bring them back.

![The list of lessons, each with its angle and a reason, and buttons to move or skip it. Beside it, more lessons to add.](docs/pictures/course.webp)

### Trust it, but look

An agent can be wrong about your code, so each lesson is checked while you read. One new session looks for mistakes, and another has to agree before a correction goes into the lesson. The line under the lesson’s title says what was corrected and why. This finds many mistakes, not all of them, so the links to the code are still the proof. Answers in the chat and under the code are not checked.

Code goes on changing after a lesson was written. When you open a lesson or come back to the app, it compares the code that the lesson links to with how it was. Links follow lines that only moved. If the code itself has changed, the lesson says that it may be out of date and marks those links, and **Lessons** shows which others are affected. This costs nothing, because no agent is asked. **Check again** then asks the two sessions to correct the lesson. It only knows the code that a lesson links to, so a change somewhere else can still make a sentence wrong.

The round arrow at the top writes the open lesson, or the whole course, again from the code as it is now. The old version goes only when the new one is complete. Your questions about the code stay, unless you start the whole course again.

### Try it in the lab

After a lesson, as after a physics class, you can experiment: change something in the code, on paper, and see what happens.

1. **Choose an experiment.** Click **Lab**, and the tutor suggests two or three changes to the code of the lesson. They are of different kinds: a case to predict, the order of the steps, how one part works inside, or another design. Pick any of them, or add your own “what if”.
2. **Say what you expect,** and why. You can leave this empty, but a wrong guess teaches you the most.
3. **See what happens.** The tutor shows the change as a diff, follows it through the code before and after, and says where you were right and what you didn’t think of. What to remember goes into your course notes.

![An experiment in the lab: the learner's guess, the change as a diff, and how the app works after it. Beside it, the code that the answer is about.](docs/pictures/lab.webp)

The tutor reads the code instead of running it, and changes nothing in your project. When reading can’t settle something, such as what is left after a crash, it says so. Its answers are not checked, like the others in the chat.

### Ask about the code

Lessons give the ideas and leave the details to you. Select lines in the code and click **Explain** to ask about them. Type a question, or choose **Summarize**, **Line by line** or **Diagram**. The answer appears under the lines and moves with them when the file changes. If the lines themselves have changed, it says so. The lessons written after that know what you asked. In a diagram, click a box or a step to go to its line. In the chat, ask for a diagram in your own words.

![Lines selected in the code, and under them the answer: a sequence diagram of how two reviewers check a lesson.](docs/pictures/ask.webp)

The map beside the code shows the whole file in small, with the numbers of the lesson's steps and a **?** for each of your questions. Click one to go there, or drag along the map to scroll.

To see where a name in the code is defined, ⌘-click it (Ctrl-click on Linux and Windows), or double-click it and choose **Go to definition**. When several places define that name, you get a list. The arrow above the code, or ⌘[ (Alt+← on Linux and Windows), goes back to the line you came from. Both keys are shown below the code. This goes by names and not by types, so it needs nothing installed, but it doesn't find what a library defines.

### Compare another way

Once you know what some lines do, you may find that you want something else. Click **Another way** under their explanation, say what you would want instead, such as “Return part of the output instead of an error”, and click **Compare**. Or click **Suggest one** to let the agent find another way.

You see today’s code (A) beside the other way (B): what each does in a few cases, what B could break, and what decides between them. The diff is folded below. This is done by reading, and nothing is run. Then choose:

- **Keep A**, and you are done. The comparison folds to one line.
- **Choose B**, say why if you like, and copy a prompt for your coding agent. It says where the code is, how it should behave and why. The diff is only a sketch in it, so your agent decides how to write the change and tells you where it did something else.

### Choose who answers

The button under the message box says who answers: the agent, its model and how long it thinks first. Click it to change them. Only agents that are installed are offered. Star the models you use often to find them under **Favorites**.

## Your courses

The app opens with your courses. The one you used last is at the top, to go on where you stopped. Search by project, folder or lesson, or show only those in progress or finished. **Courses** brings you back here from a lesson.

The bin removes a course, with its lessons, chats, notes and your questions about the code. The project itself is never touched. **Undo** brings back what you removed, the last course first, until you open a project or close the app. When you have moved a project, its course says that the folder is gone, and lets you point to the new one.

## Learn what changed

When a coding agent has worked for a while, click **Changes** to understand its work before you review it. The app lists unfinished work in every branch and worktree of the repository: everything since the branch began, with uncommitted files. Click **since main** to compare with another branch. On `main` or `develop`, only uncommitted work counts.

You get one short lesson: what is different, a diagram of how it is built, one example before and after, what was decided without asking you, what happens if the change is wrong and how you would notice, and what to look at before review. Click a box in the diagram to see its code, with the old and new lines together. The bar at the top says how many of the changed files the lesson mentions. Click it to see them all, those it leaves out first.

![A lesson about a branch. A diagram marks the parts that changed, and new lines are marked in the code.](docs/pictures/change.webp)

The lesson is about a copy, so the agent can keep working. The app says when the work has moved on. Files that Git ignores, and uncommitted ones that look like secrets, are not copied. Delete a lesson to delete its copy.

## Choose your agents

This is optional. The app reads `~/.know-why/agents.toml` each time you open a project:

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

The built-in ids are `opencode`, `pi`, `omp`, `claude`, `codex` and `kiro-cli`. To try an agent once, set `KNOW_WHY_AGENT="my-agent --acp"` instead.

## Where things are kept

Your progress stays on your computer: everything is in `~/.know-why`, with course notes and your background in its folder `notes`. Until version 0.6.0 it was in `~/.code-tutor-app` and `~/.code-tutor`. The app moves both the first time it starts, and every course goes on. Quit the older version first. If it runs again after the move, both versions save files of their own. Of two courses for the same project, the app then uses the one with more answers and adds `.older` to the name of the other. Every other file in `~/.know-why` stays as it is, and the one from the older version stays in its old folder. The page with your courses lists what isn't used. To use the other course after all, quit the app, move the one in use out of the folder, and take `.older` and the number after it off the name of the other. The app leaves `~/.code-tutor` where it is when that is a link or has links in it.

## What the agent can do

On macOS, the agent runs in a sandbox that stops it from changing the project, whichever tools it has. It can't change your other files in your home folder or on other disks either. Agents keep their settings and caches in hidden folders and in `Library`, so it can still write there, except in private ones such as `.ssh`. It can also read files and use the network. On other systems nothing enforces this except the agent's own settings, and the app says so before a course starts.

## Contributing

[AGENTS.md](AGENTS.md) explains the layout, the checks and the decisions behind them, for people as well as agents.

## License

[MIT](LICENSE). The icons and fonts in the page have their own licenses; see [THIRD_PARTY.md](THIRD_PARTY.md).
