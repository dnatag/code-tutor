# Evals

These show whether a change makes the courses and lessons better or worse. Run them once, when a change to what agents are told, to how lessons are chosen or to what the app knows about the learner is finished. They ask real models, so they cost money and don't run in CI. That is why the default is two runs: Huey for an expert and code-tutor for a newcomer. Twelve runs with their grades can use up a good part of a Claude subscription's 5-hour limit, so ask before you start more. When the limit is reached, recording stops, and the same command goes on later.

```sh
cargo run -p tutor-evals -- record target/evals/mine      # the app teaches, about 6 minutes with Claude
cargo run -p tutor-evals -- grade target/evals/mine       # a judge reads what it wrote
cargo run -p tutor-evals -- compare evals/baseline/claude target/evals/mine
```

`compare` fails when something is clearly worse. With one folder it shows that folder. `--only huey-expert` takes one learner, `--only ""` takes all four, and `--agent`, `--model` and `--thinking` choose who teaches. What is already in a folder isn't done again, so use a new folder for each change.

## The lab

After a change to `crates/tutor-core/teach/lab.md`, or to `lab_topics` and `lab` in `prompt.rs`, run this instead. It takes a few minutes and costs much less than a course, because it starts from lessons in the baseline: the app suggests experiments about the second lesson of each and does all of them, and the judge reads the answers.

```sh
cargo run -p tutor-evals -- lab target/evals/my-lab --times 2     # does the experiments and grades them
cargo run -p tutor-evals -- compare evals/baseline/claude-lab target/evals/my-lab
```

`--times 2` uses two recorded lessons of each learner, as the baseline does, because one against one says nothing about chance. The learner always expects the same: that one place has to change and nothing else notices.

Counted are the kinds of experiments, their length and code names, the diffs, the links, the length of the answers, and whether the results reached the course notes. The judge finds poor suggestions (not of the kind they say, no change to the code, a result that the lesson or the suggestion tells, unclear, or not to be settled by reading) and wrong statements, each confirmed in a second session. It doesn't say whether an experiment is interesting, so read the suggestions yourself.

`test-lab-judge` puts poor suggestions and wrong sentences into recorded labs. After changing that judge, raise `VERSION` in `lab.rs` and run `lab evals/baseline/claude-lab --times 2` to grade the baseline again.

## What is taught

`projects/` has a file for each project, with the commit, two learners and an answer key. One learner is an expert in the project's languages, and the other has never used them. The baseline has each of them at least three times, because a model never writes the same thing twice. A run is the course, the first two lessons, one diagram and one explanation of some lines.

The answer key says which parts of the project a course should teach (`critical = true`) and which shouldn't take their place. People decide that, so correct it when you disagree, and grade both folders again.

## What is measured

| | Counted | Found by the judge |
|---|---|---|
| **Choice** | lessons, reasons | critical parts taught, parts offered besides, minor or repeated lessons |
| **Facts** | links, quoted lines | wrong statements, each confirmed in a second session |
| **Learner** | | explained although they know it, or new to them and not explained |
| **Form** | words, limits, names from the code, diagrams | |
| **Time** | until the first lesson and until the course | |

The judge gives no marks. It lists what it finds, and what it can't quote from the text is dropped. `*.grades.json` has the list: read it, because the numbers don't say why.

A difference counts when it is at least three standard errors, and is `maybe` from two. When a measure never varied, a single new run for each learner is at most a `maybe`. Two runs show only a clear loss, and in a trial 4 of 18 comparisons without any change raised a false alarm, mostly in minor measures. So read the grades before you believe a difference. When it is still unclear, break the tie with a third run of the learner in question, such as `--only huey-expert --times 2` with the same folder, and stop there.

Both were tried on the first baseline. With instructions made worse on purpose (one lesson for each folder, and nothing known about the learner), one run for each learner was enough to show it: critical parts taught fell from 83% to 58%, and needless explanations rose from 1.1 to 4. Two halves of the baseline, from the same app, showed no better or worse.

## The judge

`test-judge` puts wrong, needless and unexplained sentences into recorded lessons and fails when the judge misses one. Run it after changing the judge. Then also raise `VERSION` in `judge.rs`, and grade the baseline again: grades from different judges can't be compared.

## The baseline

`baseline/` has what the app wrote at the commit in each record's `app`. Replace it when a change is merged that makes the lessons better.
