# Lessons for code that keeps changing

Status: judged twice by three models on 2026-12-22. The proposal is in "Round two", at the end. The owner has since decided that changes are taught, because they need to understand what an agent wrote before they give it to automatic review. The first version teaches unfinished work, and the experiment now shapes the form of the lesson. Work that has landed is not built yet. Since 2026-12-24, lessons of a course notice when the code that they link to has changed (R4 and R5), and can be checked again after a click (R6 and R9). `AGENTS.md` says how, and the list below describes the app before that.

A course is written once, but the code isn't. Coding agents change it all day, in several branches and worktrees at the same time. Some of that is committed, some isn't, some becomes a pull request, and some is thrown away. This document lists what that asks of code-tutor.

## What the app does today

- A project is a folder. A second worktree of the same repository is a different project with its own course. The learner's background is shared.- The agent reads whatever is on disk. A lesson can teach uncommitted code without saying so, and that code may be gone tomorrow.
- A lesson doesn't record which version it describes. Its links are a path and a line number, and they open today's file, so after an edit they can point at the wrong lines.
- A question about selected lines keeps a copy of those lines and warns when they have changed. It is the only part that notices a change. The copy is what was on the screen.
- One lesson is written ahead, so it can be out of date before it is opened.
- The agent can't change the project. It can read files and use the network.

## Situations

| | Situation | What makes it hard |
|---|---|---|
| S1 | An agent is changing files right now | The code moves while the lesson is written and read |
| S2 | Uncommitted work, with new files | No commit to name it by; it may be discarded |
| S3 | One commit | Often too small for a lesson, or meaningless alone |
| S4 | A branch, compared with where it started | The base moves; the commits may be messy |
| S5 | Several worktrees with different work | Which one is "the project"? |
| S6 | Several attempts at the same task | The learner must compare them and keep one |
| S7 | A pull or merge request, their own or someone else's | May not be on this computer; needs a sign-in; may come from a fork |
| S8 | A request that gets new commits after they studied it | They want only what is new |
| S9 | A stack of requests | Each one only makes sense after the one below |
| S10 | Rebase, amend or squash merge | Commit ids change or vanish while the code stays the same |
| S11 | Merged | A lesson about a change becomes a lesson about the project |
| S12 | Discarded: reset, deleted branch, removed worktree | The lesson describes code that no longer exists |
| S13 | They come back after two weeks and a pull | "What changed while I was away, and what do I know that is now wrong?" |
| S14 | A very large change, lock files, generated or reformatted code | Most of the diff teaches nothing |
| S15 | A folder without git | No history at all |

## Why they want a lesson

- **G1 Own it:** understand code they are responsible for but didn't write.
- **G2 Decide:** keep, change or discard this work.
- **G3 Get ready:** explain or defend a change in review.
- **G4 Review:** understand somebody else's change.
- **G5 Catch up:** learn what is new since they last looked.

## Requirements

### Knowing which code a lesson is about

- **R1** A lesson records the exact version it was written from, including uncommitted work.
- **R2** The app shows which version a lesson and the code beside it belong to, and whether that code is uncommitted.
- **R3** While a lesson is being written and read, its code stays still, even if the files change.

### Staying true

- **R4** The app notices when the code behind a lesson has changed, and tells apart: only moved, really changed, gone.
- **R5** Links still lead to the right code after an edit, or show the old code and say so.
- **R6** A lesson can be refreshed. The learner hears what is different, not the whole lesson again.
- **R7** Refreshing keeps their questions, answers and progress. What they understood is marked shaky only where the code really changed.
- **R8** A changed course gets new lessons, and loses ones that no longer apply.
- **R9** The app never spends the agent's quota on refreshing without a clear rule that the learner knows.

### Lessons about a change

- **R10** Choose what to learn: the project, uncommitted work, a commit, a range, a branch, a worktree or a request.
- **R11** The code beside the lesson shows the diff. Removed lines can be selected and asked about too.
- **R12** The size fits the change: one short lesson for a small one, a few for a large one, never padded.
- **R13** It teaches what behaves differently and why, not file by file, and says what else depends on it.
- **R14** Lock files, generated code and pure formatting are set aside, and the lesson says so.
- **R15** When the change gets more commits, the learner can learn only what is new since last time.
- **R16** Two attempts at the same task can be compared.

### The life of a change

- **R17** Worktrees and branches of one repository belong to one project. What the learner knows carries over.
- **R18** After a merge, what they learned counts for the project, also after a squash or rebase.
- **R19** After work is discarded, its lessons are put away and no longer affect the project's course.

### Limits

- **R20** The app writes nothing in the learner's repository, including `.git`.
- **R21** Requests work with the learner's existing sign-in, and the app doesn't store tokens.
- **R22** Everything except requests works without a network, apart from the agent itself.
- **R23** Without git, the project course still works and still notices changes.
- **R24** It teaches; it doesn't review. It may point at decisions and risks, but gives no verdict, no comments on the request and no fixes.

## Questions to decide

- **D1 Subject:** is there one course per project that change lessons feed into, or a separate short course for each change?
- **D2 Identity:** what identifies a change across rebase, amend and squash: branch name, commit ids, content, or a snapshot of our own?
- **D3 Uncommitted work:** take a snapshot to teach from, ask the learner to commit first, or teach the live files with a warning?
- **D4 What the agent reads:** it reads files from disk. For code that isn't checked out, do we give it a temporary copy, or `git show`, or only the diff?
- **D5 Refresh:** automatic, offered when the lesson is opened, or only on request?
- **D6 Requests:** a real connection to GitHub and GitLab, or only branches that are already on this computer?
- **D7 Attempts:** is comparing worktrees part of this product, or of the tool that made them?
- **D8 Order:** what is the smallest first release that solves the daily problem?

## Round one

GPT-6.3 Astra, Gemini Neon and Claude Opus 5.6 judged this separately, without seeing each other's answers.

**All three:** teach a change from a frozen copy, with the diff beside it. Give each change its own short course that never touches the project's course. Offer a refresh, never start one. Use only what is on this computer. Never compare attempts (R16), and never track knowledge through a squash or rebase (R18). Leave refreshing (R6), changing a course (R8) and "only what is new" (R15) for later.

| Question | Astra | Neon | Opus | Proposal |
|---|---|---|---|---|
| First subject | Uncommitted work | Uncommitted, or branch against base | Everything since the branch began | Everything since the branch began; on the default branch, uncommitted work |
| Size | One idea, more on request | A short course | One to three lessons | One lesson, and "Teach me more" |
| Worktrees as one project (R17) | Later | Now | Later | Later; fix the shared notes file now |
| Links in project lessons (R5) | Later | Now | Now | Right after the first release |
| Lock files (R14) | Never leave out silently | Filter | Set aside | Set aside, listed, and can be opened |

**Missing above, and needed:** where copies live and when they are deleted; secrets in new files; a change too large to teach; the reason for a change, which a diff doesn't contain; and code from strangers that tries to instruct the agent.

## What Graft teaches us

Round two judged these ideas too, and changed two of them: see "Not in the first release" below.

Graft (now Trail-Code, MIT) keeps a map of a repository for coding agents while the code changes. Read on 2026-12-22 at commit `f1491faf`; not run, and the measurements are its own.

**To take over:**

- **Keep the text, not the line number.** It stores the lines that matter as code, because numbers drift whenever something above them moves. For R1, R4 and R5: save a hash of each file a lesson links to, and the linked lines themselves. Same hash: nothing to do. Different hash, and the lines are found once: moved. Not found: changed. No file: gone. This needs neither git nor a model.
- **Checking is free and automatic; spending never is.** It compares size and time first, then hashes only the suspects, before every query. It never calls a model by itself. This is R9.
- **A worktree starts from its main checkout.** The `.git` file of a worktree names the main checkout, so no git command is needed. Graft copies the map from there and repairs only the difference. For R17: a worktree could start with the project's course, and mark only the lessons whose code differs there.
- **Warn only when sure.** It tried to judge staleness from names in the text and dropped it: 9 of the 10 warnings it checked were wrong.
- **Compare with the merge base,** so that other people's merged work isn't taught as part of this change.
- **A squash merge can be recognised:** the longest lines a change added also turn up in the main branch's history. This makes "this change has landed" possible later. It says nothing about what the learner knows, so R18 stays out.
- **Text from a repository is data, never an instruction,** and git runs without the repository's hooks.

**Not to take over:**

- **Following the live files.** Graft always wants the newest code, because an agent reads for a second. A person reads for twenty minutes, so a lesson needs a frozen copy (R3).
- **The map of symbols and callers.** It answers "what else depends on this?" (R13), but on a large repository it needs more than 1 GB of memory, and our agent can search. Look again if lessons miss what depends on a change.
- **Its diff of uncommitted work,** which uses `git diff HEAD` and so leaves out new files that git doesn't track yet. Agents create many of those.

## Round two

The same three models saw each other's answers, the proposals above and the Graft notes.

### Agreed by all three

- **Subject:** everything since the branch left the main branch, plus uncommitted and new files. On the default branch, only uncommitted work.
- **Frozen copy:** plain files in the app's own storage, outside the repository. The agent can write to neither the copy nor the original.
- **One lesson,** then more only after a click. A change lesson never touches the project's course, notes or progress.
- **One mechanism:** compare A with B. A branch, a commit and a request differ only in how A and B are chosen and where the reason comes from.
- **Finding the change:** a list of the repository's worktrees. All three would also cut this first if time is short.
- **The test is against plain chat.** The agent that wrote the change can already explain it. If the lesson isn't better than that, don't build it.

### Proposed first release

Two bugs came first and are fixed: notes shared by folders with the same name, and questions about lines the learner didn't see.

1. Opening a worktree lists its siblings that have changes, latest activity first. `code-tutor <folder>` goes straight to one.
2. One click teaches the change. The starting point is shown and can be changed, because a local main branch may be old and stacked branches start elsewhere.
3. Later edits to the original never change the lesson, its code or its answers.
4. The agent can't write to the original, its `.git` or the copy.
5. Added and removed lines are shown and can be asked about.
6. One lesson, about behaviour. A guessed reason is called a guess. Text from the repository is data, not instructions.
7. The app, not the agent, lists the changed files the lesson didn't cover, and the files left out of the copy.
8. The lesson shows its branch, starting point, time and uncommitted state, and says when the folder has changed since.

Cut first: the list in 1, then "Teach me more". Never cut 3, 4 or 7.

### Where they differed

| Question | Answers | Proposal |
|---|---|---|
| Files change while being copied | Astra: refuse. Neon: retry. Opus: retry, then say "still changing" | Opus, because agents work all day and refusing would block the normal case |
| When a copy is deleted | Astra: with its lesson. Neon: by age and size. Opus: with its lesson, or trimmed after 30 days | With its lesson; look at size after the experiment |
| Where a copy lives | Neon: the system's cache folder. Opus: the app's folder | The app's folder, because the system may empty a cache |
| Agent processes | Neon: one for several copies. Opus: one for each | One for each, because the sandbox is fixed when the process starts |

**What is copied:** tracked files and new files that git doesn't ignore. Untracked files that look like secrets are left out and listed. Links that lead outside the copy are left out. A submodule shows only its old and new commit.

### Not in the first release

- **Links in project lessons (R5).** Saving only the linked line is too weak: Opus measured that 12% of the non-trivial lines in this repository occur more than once in their file, and an unchanged first line says nothing about the function below it. Save the whole linked file instead and follow the line through a diff. Never claim that a lesson is up to date, only that its linked files haven't changed.
- **Starting a worktree with the project's course.** All three reject it. A course holds a person's progress, so a copy gives two histories. A link to the project's course is enough.
- **Single commits, requests, refreshing, and "only what is new".** They fit the same mechanism later.

### The experiment that comes first

Take six real changes: two small, two medium, two large. Learn three with a throwaway build and three by asking the agent that wrote them. Someone else prepares two "what happens if" questions for each, with answers checked by running the code. Keep editing the originals meanwhile.

| Stop when | Then |
|---|---|
| Anything is written to an original, a secret is copied, or live code is shown | Fix that and repeat |
| A copy takes over 10 seconds, or a lesson over 5 minutes | Copy less, or teach less |
| More than 5% of the links are wrong, or a central claim is false | Fix the prompt once; if it happens again, stop |
| The lesson answers no more questions right than chat, or the owner would use it again for fewer than 2 of 3 | Don't build it; do "what is new on main" first |

Six changes and one person can show that it fails, not prove that it works.

### The owner's answer

All three asked whether the changes to understand are usually unmerged or already on main. It is both. In team work they are mostly unmerged, for a week or two. In the owner's own projects most are already merged into `main` or `develop`.

Two of the owner's busiest projects, measured on 2026-12-22 over 14 days:

| | Landed on the main line | Difference over 14 days | Worktrees |
|---|---|---|---|
| Project A, on `master` | 64 steps, 51 of them merges | 1,305 files | 43; 25 with commits not yet on `master` |
| Project B, on `develop` | 345 steps, 12 of them merges | 1,077 files | 68; 5 with commits not yet on `develop` |

So "everything since I last looked" is far too large for one lesson. The learner has to pick from what landed. The same comparison then serves both cases:

- **Unmerged:** pick a worktree or branch. It is compared with where it left its base. The base may be `develop`, so the app proposes the nearest one and shows it.
- **Merged:** pick from a list of what landed on `main` or `develop`, newest first, with a line at "you last looked here". A merge is one entry, compared with its first parent. Without merges, the learner selects a run of neighbouring commits.

The project's course isn't refreshed by this; that stays later. Commits on `main` don't move, so the merged case needs no answer to half-written files. The list of worktrees shows only those with changes, because most of the 68 have none.

Looking at the single changes showed two traps:

- **Many worktrees hold the same commit,** because reviewers get their own. The list shows a change once, with its branch name if one of them has it. Branches also contain each other, so starting where the branch left `master` can include somebody else's unmerged work.
- **A merge isn't always something that landed.** In project B, 9 of the 12 merges brought `develop` into a feature branch, which then became `develop` without a merge of its own. Compared with its first parent, such a merge shows the work of others. Leave those out of the list.

The experiment takes three unmerged changes and three that have landed.
