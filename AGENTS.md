# Working on code-tutor

code-tutor is a desktop app for people who want to understand their own codebase, often one that AI agents wrote. It teaches them like a capable junior colleague. Learners drill down constantly, so the code must stay visible while they ask. Judge every change by that.

Use the rust-best-practices skill for all Rust work.

## Layout

This is a standard Tauri 2 project in a Cargo workspace.

- `src/`, `index.html`: the page, in TypeScript without a framework. `api.ts` lists every command it can call. `bindings/` is generated from the Rust types, so never edit it.
- `src-tauri/`: the desktop app. It only connects the page to `tutor-core`: `commands.rs` has the commands, `desktop.rs` the open project.
- `crates/tutor-core/`: everything else, without a user interface. Start at `tutor.rs`, which holds the conversations. `tutor/ahead.rs` is what happens while the learner reads, `tutor/check.rs` checks the facts in a lesson, `tutor/options.rs` chooses the agent, model and thinking level, `tutor/rebuild.rs` writes a lesson or the course again, `tutor/choose.rs` is how the learner changes the course, `profile.rs` is what they know, `stack.rs` finds the languages and tools of a project, `course.rs` keeps the list of lessons, `acp.rs` runs one agent, `sandbox.rs` decides what an agent may do, `store.rs` saves, `library.rs` lists, removes and moves courses while none is open, `definitions.rs` finds where a name is defined. `change/` finds unfinished work with Git and makes a frozen copy of it, `diagram.rs` finds and checks diagrams, and `diagram/` has a reader for each kind.
- `crates/tutor-tests/`: a scripted agent that needs no model, and tests that run `tutor-core` against it.
- `crates/tutor-evals/`, `evals/`: measures how good courses and lessons are, with real models. `evals/README.md` explains it.
- `e2e/`: tests that click through the real app, with the scripted agent.
- `skill/`: how to teach. The app sends `SKILL.md` and `example.md` with the first message of a session. The folder also works as a skill on its own. `scripts/check_links.py` checks the links and quotes in a saved lesson.

## Check a change

```sh
cargo fmt --all && cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test                          # also writes src/bindings
npm run build && npm test
npm run e2e:build && npm run e2e    # screenshots in e2e/output
```

Look at the screenshots after changing the page. When a behaviour is new, add it to the scripted agent and test it there first. After changing an adapter version, run `cargo test -p tutor-tests --test installed_agents every_installed -- --ignored`. After changing what an agent is told, read two real lessons: `CODE_TUTOR_TRY=claude cargo test -p tutor-tests --test installed_agents two_lessons -- --ignored --nocapture`, `explains_lines` for what it is told about lines, or `plans_a_course` for how lessons are chosen and ordered. `CODE_TUTOR_MODEL` and `CODE_TUTOR_THINKING=high` set the model and the thinking level for `two_lessons`. That asks a real model. Reading shows how a lesson feels; the evals show whether it is better or worse than before, so when a feature is finished, ask whether to run them (`evals/README.md`): two runs at most.

The pictures in the README are of real lessons about this project. When the page has changed much, take them again with `npm run e2e:build && npm run pictures`, look at each one, and put them into `docs/pictures` as `e2e/pictures.conf.ts` says. That asks a real model.

Never test with anyone's real lessons. Set `CODE_TUTOR_STATE` and `CODE_TUTOR_NOTES` to temporary folders, as the tests do.

## Release

Raise `version` in `Cargo.toml`, merge, and push a tag with the same number, such as `v0.1.0`. `.github/workflows/release.yml` then builds the downloads, makes the release and writes the cask into [dnatag/homebrew-tap](https://github.com/dnatag/homebrew-tap) with `scripts/cask.sh`. It needs the secret `HOMEBREW_TAP_TOKEN`, a token that can write to that repository. It stops before building when the tag, the secret or the visibility of this repository is wrong. Started by hand, it only builds.

## Decisions

- Tauri, with a Rust backend and a TypeScript page: small downloads, and end-to-end tests that also run on macOS.
- ACP rather than one agent's SDK, so the agent can be swapped.
- The built-in agents are in `agents.rs`. `agents.toml` in the state folder changes, adds or hides them; it is optional, and a mistake in it is reported instead of ignored.
- One button shows agent, model and thinking level, and one panel changes them, after T3 Code. Looking at another agent's models changes nothing; choosing one does. The thinking levels come from the agent and depend on the model, so a level that the model lacks is ignored and not an error.
- The agent writes the list of lessons as a fenced `course` block in an answer, and the app takes it out. Every agent can do that, and it needs no extra tool or file.
- A course teaches what is critical, because nobody has time for 20,000 lines: what much of the code depends on, where a mistake does serious harm, what is expensive to change later, and what would surprise the learner (`prompt::CHOOSING`). Each lesson has one angle (`course::Angle`) and a reason, so that the learner can judge it. What they care about comes first.
- A course goes from the whole to its parts, and from main ideas to details. Being critical decides what is in it, not what comes first, because a critical part without its background is too abstract. Lesson 1 draws the three to five main parts before it follows one ordinary use through them, and every later lesson says where it is in that picture: without it, lessons felt like fragments. Lessons give ideas and links; the learner asks for the details. The agent chooses the lessons first and orders them afterwards (`prompt::ORDER`): what each main part does, then what they do together, then what can go wrong. While the two were one step, the sandbox came second or third, because the angles make an agent think of harm first.
- The learner decides what is in the course, because they know best where their knowledge is weak. The agent also offers lessons that it left out (`MORE:`), and looks for others when asked, in a hidden conversation that can only offer and never changes the course. An offer costs one line, not a lesson. The course must still hold the most critical parts by itself: when the agent was only told that the learner can add the rest, critical parts moved to the offers (two eval runs: 65% taught instead of 82%). Lessons that they take off are kept and told to the agent (`SKIPPED:`, or `KNOWN:` when they know it), so that it doesn't bring them back. A lesson keeps the titles of those that it builds on, because numbers change when the learner moves one.
- Stars and links between pieces of code don't show what is critical. In a trial, the 20 with the most links had at most 2 of 8 critical parts of Huey and 5 of 9 of this project: they are plumbing, and a risk often has few links. So the agent chooses.
- Only lessons that weren't opened can be moved or skipped. Nothing is written while the list is open, because the learner may change several things; closing it starts the next lesson. An agent's list replaces the course only when the learner said something in that chat and the course hasn't changed since (`State::choices`). Any other list only adds lessons, and the session is told the real course before its next answer.
- A new course starts with one lesson, because the learner is waiting. The agent plans the rest while they read, in a conversation they never see, and then keeps the lesson after the one opened last written ahead (`State::begin_ahead` is the only rule for this). One lesson, because later lessons may change and each one costs money. Work ahead that fails is thrown away and can be done again; it never blocks a reply or a change of model.
- Every lesson has its own conversation and session, so an old lesson can be asked about again and a long course doesn't fill one context. A new session gets the course and the other lessons' transcript.
- Every agent gets the same teaching instructions. All but the frontier models (`agents::Frontier`: Opus, Fable, Astra and Neon, or what `agents.toml` says) also get a short checklist at the end of a lesson's request (`prompt::CHECKLIST`), because weaker models follow best what they read last. The strong models are listed and not the weak ones, so that a new or unknown model gets help. In a trial with DeepSeek, lessons with it had fewer internal names and explained more syntax; it wasn't shown that they had fewer mistakes, which is what the check is for.
- Every lesson is checked for facts, because the learner can't tell when it is wrong. A new session proposes corrections, and another new one must accept each: in a trial, a single checker put a false correction into a right lesson, and every second one rejected it. The learner reads meanwhile, and sees each correction with its reason. Work ahead waits for the check, because the next lesson builds on this one, but the learner can always go on. A failed check says so and can be done again. Answers in the chat and explanations of lines are not checked.
- A lesson written again replaces the old one only when it is complete. Until then the old one is in the same saved file, so a failure or a crash brings it back. The learner's questions about the code stay, because they are about the code and not the lesson; only a new course removes them.
- A question keeps the nearest lines around its own, and `src/anchor.ts` finds its place again each time the file is opened. Nothing about the new place is saved, so mistakes can't add up. When the place isn't certain, the page says that the code has changed: an answer under the wrong lines is worse than a warning.
- A new lesson hears what the learner asked about lines, without the answers. A lesson that was already written ahead doesn't, so questions reach the one after it.
- The learner decides when a lesson is finished, with the button for the next one.
- The app keeps its own transcript, because agents differ in what they can reopen. A side question forks the lesson when the agent supports it; otherwise it gets the transcript. A transcript that is too long loses the middle: the lessons stay, then the newest messages, and the agent is told where something is missing.
- The sandbox enforces read-only, because agents don't all ask before writing.
- The learner says what they know; never assume a language. The app only lists what the project uses. There are three levels, because each asks for another way to teach: say nothing, say it briefly, or explain by comparison. It is one file for all projects, `~/.code-tutor/background.txt`, in plain sentences, so the skill can read it without the app. The agent also names the ideas that the project relies on (`IDEA:` in the plan), because the evals found ideas that were left unexplained, such as locking, and knowing a language says nothing about those. The learner rates them like languages, but can do so only after lesson 1. How well they know a project and what they want from it is kept with that course. A session already under way is told when it changes.
- The look is the project's own. The lesson lies on a sheet and the code on the darker ground around it. Each colour means one thing: yellow is where you are, green is done or ready, blue opens code. Lessons are set in Literata, controls in Hanken Grotesk and code in JetBrains Mono, all shipped with the app. Don't copy another app's styles.
- The steps of a lesson are the numbered list that the agent writes. The page takes each step's first link to code as its place and shows the same number beside that line, so nothing extra is asked of the agent. A lesson without such a list is shown as it is.
- Removing a course only sets its file aside, so that it can be undone. It is deleted for good, with its notes, once a project has opened or when the app closes. Every change to the courses holds the lock on the open project, so that nothing is saved or opened halfway. Lessons about changes stay.
- Explain first, then ask. Question-first tutoring was tried and dropped, so the tutor guides with questions only when the learner asks to work something out. A lesson begins with a question about an earlier one, because recalling an idea makes it stick. No scores, flashcards or review schedules.
- A lesson about a change is made from a frozen copy, because agents keep working. The copy is opened like a project, with one lesson and nothing written ahead. It lives in the state folder, and goes when its lesson is deleted.
- The app asks Git only for facts, with hooks and optional locks switched off. Filters such as Git LFS stay on: only the learner's own settings can define them, and without them unchanged files look changed. It never changes the learner's repository.
- A change is taught before it is reviewed. The lesson explains and gives no verdict. The page lists the files that it leaves out, so that nobody takes a lesson for the whole change.
- Agents draw in Mermaid, because they know it, but only two simple kinds: flowcharts of at most seven boxes, and sequence diagrams of at most five parts and ten steps. For anything that compares cases, a table does. Rust reads and checks them, and asks the agent once to correct a bad one. The page draws them itself, so that a box or a step can open its code. One that can't be read even then is left out, without an error, and a link that leads nowhere is taken out of its box.
- The only diagram in an ordinary lesson is the whole picture in lesson 1. A sequence diagram belongs to an explanation of some lines, not to a lesson. The learner asks for one with **Diagram**, or the agent adds one when the lines make several parts act on each other. In the chat, the agent draws when the learner asks. Every chat message carries a short note about how (`prompt::chat`), because without it agents draw with characters, also in sessions that began before the app could draw.
- Going to a definition matches lines with a pattern for each family of languages, and offers a list when several match. A language server would be exact, but the learner would have to install one for each language and wait for it. A way in always has a way back: the arrow returns to the line that was marked.
- The evals teach two projects at fixed commits to an expert and to a newcomer, and compare with the saved baseline. Two runs for a finished feature, because more use up a subscription's limit. A judge lists mistakes with their exact words and gives no marks, because marks drift. Which parts are critical is written down by people in `evals/projects`, not decided by the judge.
- Homebrew installs the app as a cask on macOS and Linux, from the same downloads as the release. The app is only signed ad hoc, because a certificate costs money each year, so macOS blocks the first start of every version. The cask says how to allow it and doesn't take the mark off by itself: that would hide from people that Apple hasn't checked the app. It also leaves the lessons alone, even with `--zap`.
- The WebDriver server for the end-to-end tests sits behind the `e2e` feature, so a release never contains it.

## Not done

- Lessons about work that has already landed on `main` or `develop`, or about a single commit.
- Diagrams in ordinary lessons, besides the whole picture in lesson 1.
- Builds signed with a certificate from Apple or Microsoft, and updates inside the app.
- Progress doesn't sync between computers.
- Nothing but the agent's own settings protects the project on Linux and Windows.
- Not tried on a large project, or by a person on Linux or Windows.
