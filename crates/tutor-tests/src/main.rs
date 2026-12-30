//! An ACP agent without a model, for tests. What it does depends on the last line of the prompt:
//!
//! - `Teach me this project.` answers with a short lesson that has a diagram of the whole and links to `src/lib.rs`.
//! - `Teach me this change.` answers with a lesson about a change to `src/lib.rs`, with a diagram.
//! - `Send the corrected diagrams.` answers with that diagram, but not while the project has a file `hold`.
//! - `Check this lesson.` finds nothing wrong.
//! - `Judge these corrections.` accepts the first and the third.
//! - `Plan the rest of the course.` adds a second lesson.
//! - `Teach me lesson 2: …` answers with a lesson of that name.
//! - `Find more lessons.` offers one, unless the learner wants `nothing like this`.
//! - `add a lesson` makes it a course of three lessons, and `make it long` one of five.
//! - `Show these lines as a diagram, …` answers with a sequence diagram.
//! - `Compare these lines with another way.` answers with two ways and a diff, which it ends only when it is
//!   cancelled if the learner wants to `wait`.
//! - `draw it` does too, if the message says how the app wants diagrams.
//! - `echo` answers with the whole prompt, to show what an agent is told.
//! - `wait` answers only when it is cancelled.
//! - `think` says nothing at all until then, and `read on` says only that it reads a file,
//!   `read the diff` that file's diff in a change, and `read the old one` the old version of a moved file. After that,
//!   `look around` names a folder.
//! - `stop halfway` begins a new list of lessons, and ends only when it is cancelled.
//! - `forget the fence` leaves the list of lessons open.
//! - `crash` ends the process.
//! - Anything else gets a short answer.
//!
//! In a session that is told to write Chinese, lessons, the plan and short answers are Chinese, in the form that a real
//! model used.
//!
//! `--fork` makes it offer copies of sessions, `--sign-in` makes it ask for one, `--no-plan` makes it fail to plan,
//! `--bad-diagram` makes it draw one that needs a correction, `--hopeless-diagram` one that it can't correct,
//! `--no-course` makes it forget the list with the first lesson,
//! `--wrong` makes it find a mistake when it checks a lesson, `--no-check` makes the first check fail,
//! `--slow-check` makes it never end the first check, `--slow-second-check` the first one of lesson 2,
//! `--tell-list` makes it say when it got the checklist for a lesson, `--crash-again` makes it crash when it should write a lesson again,
//! `--two-plans` makes it send another list before the plan, `--held-plan` makes the plan wait for a question "let go", `--slow-cancel` makes it stop late, `--slow-lesson` makes lesson 2 wait until it is stopped, and a search until then, `--unasked-list` puts an old list
//! into every lesson, `--tiny` makes it plan no more lessons, and `--slow-plan` makes it plan only the second time, after the first time was cancelled.

use std::collections::HashSet;
use std::io::{self, BufRead, Write};

use serde_json::{Value, json};

const LESSON: &str = "```course\nWhat does add do?\n```\n# Lesson 1: What does `add` do?\n\n**In one sentence:** it adds two numbers.\n\n\
    **The whole picture:**\n\n```mermaid\nflowchart TD\n  T[\"Till\"] -->|\"two unpaid prices\"| A[\"Adder\"]\n  A -->|\"corrected subtotal\"| T\n  \
    C[\"Customer\"] -->|\"what they buy\"| T\n  T -->|\"instructions and questions\"| B[\"Bank account\"]\n  \
    T -->|\"everything that was sold\"| R[\"Saved receipts\"]\n  click T \"src/lib.rs:5\"\n  click A \"src/lib.rs:1\"\n  \
    click C \"src/lib.rs:5\"\n  click B \"src/lib.rs:5\"\n  click R \"src/lib.rs:5\"\n```\n\n\
    - **Till:** wants to know what everything costs.\n- **Adder:** makes one number out of two.\n\n\
    1. **Add them.** The two numbers become one. [lib.rs:2](src/lib.rs:2)\n\n\
    **Your turn:** what would happen with a very large number?";

const TOPICS: &str = "```lab\nWhat if `add` said which numbers were too large, and somebody buys for 200 and 100?\n\
    What if a total could be larger than 255, and an old receipt is read?\n```";
const LAB: &str = "**Example:** the prices 200 and 100.\n\n```diff\n--- a/src/lib.rs\n+++ b/src/lib.rs\n@@ -1,3 +1,3 @@\n fn add(a: u8, b: u8) -> u8 {\n\
    -    a + b\n+    a.checked_add(b).unwrap_or_else(|| panic!(\"the sum of {a} and {b} is larger than the largest number\"))\n }\n```\n\n\
    | | Before | After |\n|---|---|---|\n| 200 + 100 | stops | stops, and says why |\n\n\
    1. **Add them.** 300 is more than 255. [lib.rs:2](src/lib.rs:2)\n\n\
    **What you expected:** wrong, the program stops.\n\n**What to remember:** a clearer message costs one longer line.\n\n**How sure:** read, not run.";

const ANOTHER_WAY: &str = "**Two ways:** **A, stop:** the program ends when the sum is too large. [lib.rs:2](src/lib.rs:2) **B, say so:** the \
    caller hears of it.\n\n| Case | A | B |\n|---|---|---|\n| 20 + 10 | 30 | 30 |\n| 200 + 100 | The till stops, and the customer waits | The till asks \
    to split the order |\n| Cost | Nothing | Every caller has to answer |\n\n**What B could break:** a caller could ignore the answer. The type prevents \
    that.\n\n```diff\n--- a/src/lib.rs\n+++ b/src/lib.rs\n@@ -1,3 +1,3 @@\n-fn add(a: u8, b: u8) -> u8 {\n-    a + b\n+fn add(a: u8, b: u8) -> Option<u8> {\n\
    +    a.checked_add(b)\n }\n```\n\n**What decides it:** can an order be larger than 255?\n\n**How sure:** read, not run.";

const CHECKLIST: &str = "(From the Know-Why app.) Before you send the lesson, go through this list";
const WRONG: &str = "SAYS: it adds two numbers.\nWRONG BECAUSE: they have to be small (src/lib.rs:1).\n\
    INSTEAD: it adds two small numbers.\n\nSAYS: Add them.\nWRONG BECAUSE: a mistake of the reviewer\n\
    INSTEAD: Subtract them.\n\nSAYS: words that aren't there\nWRONG BECAUSE: x\nINSTEAD: y";
const PLAN: &str = "```course\nWhat does add do? | Main path | Every price goes through it.\nWho calls add? | Risk | A wrong \
    total charges a customer too much. | after 1\n\nMORE: What is in the README? | Surprise | It only says what the shop is.\n\
    IDEA: Integer overflow | A total can be too large for its type.\n```\nDone";
const FOUND: &str = "```course\nMORE: What if a price is negative? | You asked | Nothing checks for it.\n```\nDone";
/// Long enough for the learner to do something else meanwhile.
const SLOWLY: std::time::Duration = std::time::Duration::from_millis(400);
const LONG: &str = "Done.\n\n```course\nWhat does add do?\nWho calls add?\nThree\nFour\nFive\n```";
const ROUNDING: &str = "Added it.\n\n```course\nWhat does add do?\nHow are prices rounded? | You asked\n```";
const WITHOUT_README: &str = "Done.\n\n```course\nWhat does add do?\nWho calls add?\nMORE: What is in the README?\n```";
const TURNED: &str = "Done.\n\n```course\nWho calls add?\nWhat does add do?\n```";
const MORE: &str = "Added it.\n\n```course\nWhat does add do?\nWho calls add?\nWhat is missing?\n```";

/// The first part of a lesson about a change, up to its diagram.
const CHANGE: &str = "```course\nWhat happens to a large sum?\n```\n# What happens to a large sum?\n\n\
    **In one sentence:** a sum that is too large now stops at the largest number.\n\n**How it is built:**\n\n";
const DIAGRAM: &str = "```mermaid\nflowchart TD\n  T[\"Add up all prices\"] --> A[\"Add two numbers\"]:::changed\n  \
    A --> Q{\"Is it too large?\"}:::new\n  Q -->|yes| M[\"Use the largest number\"]:::new\n  Q -->|no| S[\"Use the sum\"]\n  \
    click T \"src/lib.rs:1\"\n  click A \"src/lib.rs:1\"\n  click Q \"src/lib.rs:2\"\n  click M \"src/lib.rs:2\"\n  \
    click S \"src/lib.rs:2\"\n```";
const BAD_DIAGRAM: &str = "```mermaid\nflowchart TD\n  A[add(a, b)] --> B\n```";
const CHANGE_END: &str = "\n\n**Before and now:** 200 + 100 stopped the program. Now it gives 255. \
    [lib.rs:2](src/lib.rs:2)\n\n**Your turn:** what would happen to a sum of exactly 255?";

/// As large as the app allows.
const SEQUENCE: &str = "These lines take an order and charge for it.\n\n```mermaid\nsequenceDiagram\n  \
    participant S as Shop\n  participant A as Adder\n  participant D as Database\n  participant B as Bank\n  \
    participant C as The customer\n  S->>A: [Add up the prices](src/lib.rs:1)\n  \
    A->>A: [Add two numbers](src/lib.rs:2)\n  A-->>S: The sum\n  \
    S->>D: [Save the sum with the order](src/lib.rs:1)\n  D-->>S: Saved, or an error\n  \
    S->>B: [Ask for the money, unless saving failed](src/lib.rs:1)\n  B->>C: [Show what it costs](src/lib.rs:1)\n  \
    C->>C: [Agree or cancel](src/lib.rs:3)\n  C-->>B: The answer\n  B-->>S: Paid, or not\n```\n\n\
    Nothing is charged when saving fails.";

const CHINESE_LESSON: &str = "```course\nadd 是做什么的？\n```\n# Lesson 1: `add` 是做什么的？\n\n\
    **一句话概括：**它把两个数加在一起。\n\n**整体图：**\n\n```mermaid\nflowchart TD\n  T[\"收银台\"] -->|\"两个价格\"| A[\"计算员\"]\n  \
    A -->|\"小计\"| T\n  C[\"顾客\"] -->|\"买了什么\"| T\n  click C \"src/lib.rs:5\"\n  click T \"src/lib.rs:5\"\n  click A \"src/lib.rs:1\"\n```\n\n\
    - **收银台：**想知道一共多少钱。\n- **计算员：**把两个数变成一个数。\n\n\
    **跟着走一遍：**你买了一杯 12 元的奶茶和一个 5 元的面包。\n\n\
    1. **相加。**两个数变成一个数。[lib.rs:2](src/lib.rs:2)\n\n\
    **要记住的一点：**所有价格都要经过**“计算员”**这里，它错了，总价就错了。\n\n*留到以后：谁会叫它干活。*\n\n\
    **换你说说：**同事问：“数字特别大的时候也没事吗？”你会怎么回答？";
const CHINESE_PLAN: &str = "```course\nadd 是做什么的？ | Main path | 每个价格都要经过它。\n谁在用 add？ | Risk | 总价错了，顾客就会多付钱。 | after 1\n\n\
    MORE：README 里写了什么？ | Surprise | 它只说了这是一家什么店。\nIDEA：整数溢出 | 总价可能超出这种类型的范围。\n```\n完成";

fn main() -> io::Result<()> {
    let options: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| options.iter().any(|option| option == name);
    println!("Welcome to the scripted agent"); // Some agents print notices between their messages.

    let mut sessions = 0;
    let mut folder = String::new();
    let mut model = "small".to_owned();
    let mut effort = "high".to_owned();
    let broken = has("--broken-model");
    let mut waiting: Option<Value> = None;
    let mut slow = has("--slow-plan");
    let mut checked = false;
    let mut chinese = HashSet::new();
    let mut searching: Option<(Value, Value)> = None;
    let mut held: Vec<(Value, Value, &str)> = Vec::new();
    for line in io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&line?)?;
        let (id, params) = (request["id"].clone(), &request["params"]);
        let session = &params["sessionId"];
        match request["method"].as_str() {
            Some("initialize") => {
                let fork = if has("--fork") { json!({}) } else { Value::Null };
                let can = json!({ "sessionCapabilities": { "fork": fork } });
                reply(id, json!({ "protocolVersion": 1, "agentCapabilities": can }))?;
            }
            Some("session/new") if has("--sign-in") => {
                send(json!({ "id": id, "error": { "code": -32000, "message": "Authentication required" } }))?;
            }
            Some(method @ ("session/new" | "session/fork")) => {
                sessions += 1;
                folder = params["cwd"].as_str().unwrap_or_default().to_owned();
                let name = format!("{method}-{sessions}-{}", std::process::id());
                reply(id, json!({ "sessionId": name, "configOptions": offered(&model, &effort, broken) }))?;
            }
            Some("session/set_config_option") if params["value"] == "broken" => {
                send(json!({ "id": id, "error": { "code": -32602, "message": "Unknown model" } }))?;
            }
            Some("session/set_config_option") => {
                let value = params["value"].as_str().unwrap_or_default().to_owned();
                if params["configId"] == "effort" {
                    effort = value;
                } else {
                    // Only the large model can think at the highest level.
                    model = value;
                    if model != "large" && effort == "max" {
                        effort = "high".to_owned();
                    }
                }
                reply(id, json!({ "configOptions": offered(&model, &effort, broken) }))?;
            }
            Some("session/prompt") => {
                let prompt = params["prompt"][0]["text"].as_str().unwrap_or_default();
                // The checklist for models that need help comes after everything else.
                let (prompt, list) = prompt.split_once(CHECKLIST).map_or((prompt, None), |(it, list)| (it, Some(list)));
                let prompt = prompt.trim_end();
                let last = prompt.lines().last().unwrap_or_default();
                if prompt.contains("in Simplified Chinese") {
                    chinese.insert(session.to_string());
                }
                let chinese = chinese.contains(&session.to_string());
                if has("--crash-again") && prompt.contains("had this lesson before") {
                    std::thread::sleep(SLOWLY);
                    std::process::exit(3);
                }
                match last {
                    _ if has("--tell-list") && list.is_some() => say(session, "Went through the list.")?,
                    "wait" => {
                        say(session, "Thinking about it")?;
                        waiting = Some(id);
                        continue;
                    }
                    "think" => {
                        waiting = Some(id);
                        continue;
                    }
                    "read on" | "read the diff" | "read the old one" | "look around" => {
                        // Like Claude Code, which names the file a moment later.
                        update(
                            session,
                            json!({ "sessionUpdate": "tool_call", "toolCallId": "1", "title": "Read File", "kind": "read" }),
                        )?;
                        let file = match last {
                            "read the diff" => ".know-why/diff/src/lib.rs.diff",
                            "read the old one" => ".know-why/old/old.rs",
                            _ => "src/lib.rs",
                        };
                        let place = json!({ "path": format!("{folder}/{file}"), "line": 2 });
                        update(
                            session,
                            json!({ "sessionUpdate": "tool_call_update", "toolCallId": "1", "locations": [place] }),
                        )?;
                        // The next call has no name yet.
                        update(
                            session,
                            json!({ "sessionUpdate": "tool_call", "toolCallId": "2", "title": "Read File", "kind": "read" }),
                        )?;
                        if last == "look around" {
                            std::thread::sleep(SLOWLY);
                            let place = json!({ "path": folder });
                            update(
                                session,
                                json!({ "sessionUpdate": "tool_call_update", "toolCallId": "2", "locations": [place] }),
                            )?;
                        }
                        waiting = Some(id);
                        continue;
                    }
                    "stop halfway" => {
                        say(session, "Changing it.\n\n```course\nWhat does add do?\n\nWho calls")?;
                        waiting = Some(id);
                        continue;
                    }
                    "forget the fence" => {
                        say(session, "```course\nWhat does add do?\nIs it safe?\n\nI added a lesson.")?
                    }
                    "crash" => {
                        eprintln!("out of luck");
                        std::process::exit(3);
                    }
                    "echo" => say(session, prompt)?,
                    "Check this lesson." if has("--slow-check") && !checked => {
                        checked = true;
                        waiting = Some(id);
                        continue;
                    }
                    "Check this lesson." if has("--slow-second-check") && !checked && prompt.contains("# Lesson 2") => {
                        checked = true;
                        waiting = Some(id);
                        continue;
                    }
                    "Check this lesson." if has("--no-check") && !checked => {
                        checked = true;
                        say(session, "I have no idea.")?;
                    }
                    "Check this lesson." if has("--wrong") && prompt.contains("it adds two numbers.") => {
                        say(session, WRONG)?;
                    }
                    "Check this lesson." => say(session, "ALL RIGHT")?,
                    "Judge these corrections." => say(session, "1. ACCEPT: yes\n2. REJECT: no\n3. ACCEPT: yes")?,
                    "Plan the rest of the course." if has("--held-plan") => {
                        held.push((id, session.clone(), PLAN));
                        continue;
                    }
                    "hold a lesson about rounding" => {
                        held.push((id, session.clone(), ROUNDING));
                        continue;
                    }
                    "add a lesson about rounding" => say(session, ROUNDING)?,
                    "Plan the rest of the course." if has("--two-plans") => {
                        say(session, "```course\nWhat does add do?\nWhich code calls add?\n```\n")?;
                        let call =
                            json!({ "sessionUpdate": "tool_call", "toolCallId": "1", "title": "Edit", "kind": "edit" });
                        update(session, call)?;
                        say(session, PLAN)?;
                        let call =
                            json!({ "sessionUpdate": "tool_call", "toolCallId": "2", "title": "Edit", "kind": "edit" });
                        update(session, call)?;
                        say(session, "```course\nIDEA: Integer overflow | Large sums.\n```\nDone")?;
                    }
                    "take the second out" => say(session, "Done.\n\n```course\nWhat does add do?\n```")?,
                    "take the README out" => say(session, WITHOUT_README)?,
                    _ if prompt.lines().any(|line| line == "let go") => {
                        for (id, session, text) in held.drain(..) {
                            say(&session, text)?;
                            reply(id, json!({ "stopReason": "end_turn" }))?;
                        }
                        say(session, "Done.")?;
                    }
                    "Plan the rest of the course." if slow => {
                        slow = false;
                        say(session, "Thinking about it")?;
                        waiting = Some(id);
                        continue;
                    }
                    "Plan the rest of the course." if has("--tiny") => {
                        say(session, "```course\nWhat does add do?\nMORE: nothing\n```\nDone")?;
                    }
                    "Plan the rest of the course." if has("--no-plan") => say(session, "I have no idea.")?,
                    "Plan the rest of the course." => say(session, if chinese { CHINESE_PLAN } else { PLAN })?,
                    "Find more lessons." if has("--slow-lesson") => {
                        searching = Some((id, session.clone()));
                        continue;
                    }
                    "Find more lessons." if prompt.contains("> say nothing") => {}
                    "Find more lessons." if prompt.contains("> nothing like this") => say(session, "I found none.")?,
                    "Find more lessons." => say(session, FOUND)?,
                    "add a lesson" => say(session, MORE)?,
                    "add a lesson slowly" => {
                        say(session, "One moment. ")?; // So that a test can wait until the question is here.
                        std::thread::sleep(SLOWLY);
                        say(session, MORE)?;
                    }
                    "turn it around" => say(session, TURNED)?,
                    // Without the app's note about diagrams, agents draw with characters.
                    "draw it" if prompt.contains("`mermaid`") => say(session, SEQUENCE)?,
                    "draw it" => say(session, "```\n+-----+\n| add |\n+-----+\n```")?,
                    "Suggest experiments." => say(session, TOPICS)?,
                    "Do this lab." if prompt.contains("> echo") => say(session, prompt)?,
                    "Do this lab." => say(session, LAB)?,
                    "make it long" => say(session, LONG)?,
                    "Teach me this change." => {
                        let bad = has("--bad-diagram") || has("--hopeless-diagram");
                        let diagram = if bad { BAD_DIAGRAM } else { DIAGRAM };
                        say(session, &format!("{CHANGE}{diagram}{CHANGE_END}"))?;
                    }
                    "Send the corrected diagrams." if has("--hopeless-diagram") => say(session, BAD_DIAGRAM)?,
                    "Send the corrected diagrams." => {
                        while std::fs::exists(std::path::Path::new(&folder).join("hold"))? {
                            std::thread::sleep(std::time::Duration::from_millis(10));
                        }
                        say(session, DIAGRAM)?;
                    }
                    "Teach me this project." if chinese => say(session, CHINESE_LESSON)?,
                    "Teach me this project." => {
                        say(session, "Let me look at the code.")?;
                        let call =
                            json!({ "sessionUpdate": "tool_call", "toolCallId": "1", "title": "Read", "kind": "read" });
                        update(session, call)?;
                        say(
                            session,
                            if has("--no-course") { &LESSON[LESSON.find('#').unwrap_or(0)..] } else { LESSON },
                        )?;
                    }
                    _ if last.starts_with("Teach me lesson 2: Who") && has("--slow-lesson") => {
                        say(session, "Thinking about it")?;
                        waiting = Some(id);
                        continue;
                    }
                    _ if last.starts_with("Teach me lesson ") && has("--unasked-list") => {
                        say(
                            session,
                            "```course\nWhat does add do?\nWho calls add?\nThree\nFour\nFive\n```\n# Lesson\n",
                        )?;
                    }
                    _ if last.starts_with("Teach me lesson ") => {
                        let title = last.trim_start_matches("Teach me lesson ");
                        let start = if chinese { "一切从这里开始：" } else { "It all starts in " };
                        let end = if chinese { "。" } else { "." };
                        say(session, &format!("# Lesson {title}\n\n{start}[lib.rs:1](src/lib.rs:1){end}"))?;
                    }
                    // After a question about some lines, the app adds rules of its own.
                    _ if prompt.lines().any(|line| line.starts_with("Show these lines as a diagram,")) => {
                        say(session, SEQUENCE)?;
                    }
                    _ if prompt.lines().any(|line| line == "Compare these lines with another way.")
                        && prompt.contains("> wait") =>
                    {
                        say(session, ANOTHER_WAY)?;
                        waiting = Some(id);
                        continue;
                    }
                    _ if prompt.lines().any(|line| line == "Compare these lines with another way.") => {
                        say(session, if prompt.contains("> echo") { prompt } else { ANOTHER_WAY })?;
                    }
                    _ if prompt.lines().any(|line| line == "echo") => say(session, prompt)?,
                    _ if chinese => say(session, "因为**“加法”**在这里最简单。")?,
                    _ if effort == "high" => say(session, &format!("Answered with the {model} model."))?,
                    _ => say(session, &format!("Answered with the {model} model and {effort} thinking."))?,
                }
                reply(id, json!({ "stopReason": "end_turn" }))?;
            }
            Some("session/cancel") => {
                if let Some((id, _)) = searching.take_if(|(_, session)| *session == params["sessionId"]) {
                    reply(id, json!({ "stopReason": "cancelled" }))?;
                    continue;
                }
                if has("--slow-cancel") {
                    std::thread::sleep(SLOWLY);
                }
                if let Some(id) = waiting.take() {
                    reply(id, json!({ "stopReason": "cancelled" }))?;
                }
                if let Some((id, session)) = searching.take() {
                    say(&session, FOUND)?;
                    reply(id, json!({ "stopReason": "end_turn" }))?;
                }
            }
            _ => send(json!({ "id": id, "error": { "code": -32601, "message": "Method not found" } }))?,
        }
    }
    Ok(())
}

fn offered(model: &str, effort: &str, broken: bool) -> Value {
    let select = |id: &str, name: &str, category: &str, current: &str, choices: &[(&str, &str)]| {
        let choices: Vec<_> = choices.iter().map(|(value, name)| json!({ "value": value, "name": name })).collect();
        json!({
            "id": id, "name": name, "category": category,
            "type": "select", "currentValue": current, "options": choices,
        })
    };
    let mut models = vec![("small", "Small"), ("large", "Large")];
    if broken {
        models.push(("broken", "Broken"));
    }
    let mut levels = vec![("low", "Low"), ("high", "High")];
    if model == "large" {
        levels.push(("max", "Max"));
    }
    json!([
        select("model", "Model", "model", model, &models),
        select("effort", "Effort", "thought_level", effort, &levels),
    ])
}

fn say(session: &Value, text: &str) -> io::Result<()> {
    let content = json!({ "type": "text", "text": text });
    update(session, json!({ "sessionUpdate": "agent_message_chunk", "content": content }))
}

fn update(session: &Value, update: Value) -> io::Result<()> {
    send(json!({ "method": "session/update", "params": { "sessionId": session, "update": update } }))
}

fn reply(id: Value, result: Value) -> io::Result<()> {
    send(json!({ "id": id, "result": result }))
}

fn send(mut message: Value) -> io::Result<()> {
    message["jsonrpc"] = json!("2.0");
    let mut out = io::stdout().lock();
    writeln!(out, "{message}")?;
    out.flush()
}
