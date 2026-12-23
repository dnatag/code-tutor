# code-tutor

A desktop app that teaches you your own codebase: short lessons on the left, the project's code on the right. Select lines and right-click to ask about them. The answer appears under those lines.

It works with any coding agent that speaks the [Agent Client Protocol](https://agentclientprotocol.com). OpenCode, Pi, omp, Claude Code and Codex are built in.

**Status:** early. There are no downloads yet, so you build it yourself. It has only been used on macOS.

## Run it

You need [Rust](https://rustup.rs), [Node.js](https://nodejs.org) 24 or later, [what Tauri needs](https://v2.tauri.app/start/prerequisites/) on your system, and at least one of those agents, already signed in.

```sh
npm install
npm run tauri dev
```

`npm run tauri build` makes an app you can install.

## Use it

Open a project folder. Say what you already know well, such as "Python, some SQL", and lessons will compare new ideas with it. Change it at any time with **Your background**.

The first lesson comes right away. While you read it, the agent plans the rest of the course and writes the next lesson, so it is usually ready when you are. It always stays one lesson ahead, which uses your agent even for a lesson you never open.

Each lesson ends with a question for you. **Next lesson** finishes the one you are in and starts the next. Click **Lesson 2 of 7** at the top to see the whole course, go back to a lesson or skip ahead. To change the course, say in a lesson what you want to learn.

From lesson 2 on, a lesson begins with a short question about an earlier one, to answer in your head or in the chat. Say "Let me work it out" to be guided with questions and hints instead of getting the answer.

Pick the agent and model under the message box. Set `CODE_TUTOR_AGENT="my-agent --acp"` to add another ACP agent.

Your progress stays on your computer: course notes and your background in `~/.code-tutor`, conversations in `~/.code-tutor-app`.

## What the agent can do

On macOS, the agent runs in a sandbox that stops it from changing the project, whichever tools it has. It can still read files, use the network and write its own hidden folders. On other systems nothing enforces this except the agent's own settings.

## Contributing

[AGENTS.md](AGENTS.md) explains the layout, the checks and the decisions behind them, for people as well as agents.

## License

[MIT](LICENSE). The icons in the page are from Lucide; see [THIRD_PARTY.md](THIRD_PARTY.md).
