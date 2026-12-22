//! An ACP agent without a model, for tests. What it does depends on the last line of the prompt:
//!
//! - `Teach me this project.` answers with a short lesson that links to `src/lib.rs`.
//! - `echo` answers with the whole prompt, to show what an agent is told.
//! - `wait` answers only when it is cancelled.
//! - `crash` ends the process.
//! - Anything else gets a short answer.
//!
//! `--fork` makes it offer copies of sessions, and `--sign-in` makes it ask for one.

use std::io::{self, BufRead, Write};

use serde_json::{Value, json};

const LESSON: &str = "# Lesson 1: What does `add` do?\n\n**In one sentence:** it adds two numbers.\n\n\
    1. **Add them.** The two numbers become one. [lib.rs:2](src/lib.rs:2)\n\n\
    **Your turn:** what would happen with a very large number?";

fn main() -> io::Result<()> {
    let options: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| options.iter().any(|option| option == name);
    println!("Welcome to the scripted agent"); // Some agents print notices between their messages.

    let mut sessions = 0;
    let mut model = "small".to_owned();
    let mut waiting: Option<Value> = None;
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
                let name = format!("{method}-{sessions}-{}", std::process::id());
                reply(id, json!({ "sessionId": name, "configOptions": [models(&model)] }))?;
            }
            Some("session/set_config_option") => {
                model = params["value"].as_str().unwrap_or_default().to_owned();
                reply(id, json!({ "configOptions": [models(&model)] }))?;
            }
            Some("session/prompt") => {
                let prompt = params["prompt"][0]["text"].as_str().unwrap_or_default();
                match prompt.lines().last() {
                    Some("wait") => {
                        say(session, "Thinking about it")?;
                        waiting = Some(id);
                        continue;
                    }
                    Some("crash") => {
                        eprintln!("out of luck");
                        std::process::exit(3);
                    }
                    Some("echo") => say(session, prompt)?,
                    Some("Teach me this project.") => {
                        say(session, "Let me look at the code.")?;
                        let call =
                            json!({ "sessionUpdate": "tool_call", "toolCallId": "1", "title": "Read", "kind": "read" });
                        update(session, call)?;
                        say(session, LESSON)?;
                    }
                    _ => say(session, &format!("Answered with the {model} model."))?,
                }
                reply(id, json!({ "stopReason": "end_turn" }))?;
            }
            Some("session/cancel") => {
                if let Some(id) = waiting.take() {
                    reply(id, json!({ "stopReason": "cancelled" }))?;
                }
            }
            _ => send(json!({ "id": id, "error": { "code": -32601, "message": "Method not found" } }))?,
        }
    }
    Ok(())
}

fn models(current: &str) -> Value {
    let options = [json!({ "value": "small", "name": "Small" }), json!({ "value": "large", "name": "Large" })];
    json!({
        "id": "model", "name": "Model", "category": "model",
        "type": "select", "currentValue": current, "options": options,
    })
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
