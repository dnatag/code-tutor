//! One running agent, spoken to with the Agent Client Protocol.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::v1::ConnectionTo;
use agent_client_protocol::v1::schema::{
    AgentCapabilities, CancelNotification, ContentBlock, ErrorCode, ForkSessionRequest, Implementation,
    InitializeRequest, LoadSessionRequest, Meta, NewSessionRequest, PermissionOptionKind, PromptRequest,
    RequestPermissionOutcome, RequestPermissionRequest, RequestPermissionResponse, ResumeSessionRequest,
    SelectedPermissionOutcome, SessionConfigKind, SessionConfigOption, SessionConfigOptionCategory,
    SessionConfigSelectOptions, SessionConfigValueId, SessionNotification, SessionUpdate,
    SetSessionConfigOptionRequest, StopReason, TextContent, ToolCall, ToolCallLocation, ToolCallStatus, ToolCallUpdate,
    ToolCallUpdateFields, ToolKind,
};
use agent_client_protocol::{self as acp, AcpAgent, AcpAgentConfig, Client};
use tokio::sync::{oneshot, watch};
use tokio::task::JoinSet;
use tokio::time::timeout;

use crate::sandbox::{may_run, sandboxed};
use crate::tutor::{AgentOptions, Choice, Setting};
use crate::{AgentKind, Error, Result};

/// The first start of an adapter may have to download it.
const START_LIMIT: Duration = Duration::from_secs(180);
const CALL_LIMIT: Duration = Duration::from_secs(90);
const STOP_LIMIT: Duration = Duration::from_secs(3);
const CRASH_LIMIT: Duration = Duration::from_millis(500);

pub(crate) enum Progress {
    Text {
        message: Option<String>,
        text: String,
    },
    /// `place` is where in a file it looks or writes, if the agent says so already.
    ToolCall {
        writes: bool,
        place: Option<ToolCallLocation>,
    },
    /// Some agents say it only later.
    Place(ToolCallLocation),
}

/// Called with the session it happened in. It runs between messages, so it must be quick.
pub(crate) type OnProgress = Arc<dyn Fn(&str, Progress) + Send + Sync>;

pub(crate) struct Workplace<'a> {
    pub root: &'a Path,
    /// The only folder it may write. None when it has nothing to write.
    pub notes: Option<&'a Path>,
    /// Other folders it must not change, wherever they are.
    pub protected: &'a [PathBuf],
    pub search_path: &'a str,
}

pub(crate) struct Agent {
    kind: AgentKind,
    root: PathBuf,
    connection: ConnectionTo<acp::Agent>,
    capabilities: AgentCapabilities,
    banners: Banners,
    stop: Mutex<Option<oneshot::Sender<()>>>,
    ended: watch::Receiver<bool>,
}

/// Pi repeats its start-up screen as if it were part of an answer. These are the ones it announced.
type Banners = Arc<Mutex<HashSet<String>>>;

/// The tool calls under way, by session and id. A request for permission may name only what is new about one.
#[derive(Default)]
struct Calls(Mutex<HashMap<(String, String), ToolCall>>);

impl Calls {
    fn hear(&self, news: &SessionNotification) {
        let mut calls = self.0.lock().expect("nothing panics while holding this lock");
        let key = |id: &dyn ToString| (news.session_id.to_string(), id.to_string());
        match &news.update {
            SessionUpdate::ToolCall(call) => {
                calls.insert(key(&call.tool_call_id), call.clone());
            }
            SessionUpdate::ToolCallUpdate(update) => {
                let key = key(&update.tool_call_id);
                if matches!(update.fields.status, Some(ToolCallStatus::Completed | ToolCallStatus::Failed)) {
                    calls.remove(&key);
                } else if let Some(call) = calls.get_mut(&key) {
                    call.update(update.fields.clone());
                }
            }
            _ => {}
        }
    }

    /// Everything known about the call that a request is for.
    fn asked(&self, request: &RequestPermissionRequest) -> ToolCallUpdateFields {
        let fields = request.tool_call.fields.clone();
        let key = (request.session_id.to_string(), request.tool_call.tool_call_id.to_string());
        let known = self.0.lock().expect("nothing panics while holding this lock").get(&key).cloned();
        match known {
            Some(mut call) => {
                call.update(fields);
                ToolCallUpdate::from(call).fields
            }
            None => fields,
        }
    }
}

pub(crate) struct Session {
    pub id: String,
    pub options: AgentOptions,
}

impl Agent {
    pub async fn start(kind: &AgentKind, place: &Workplace<'_>, on_progress: OnProgress) -> Result<Self> {
        let command = sandboxed(&found(&kind.command, place.search_path), place);
        let (program, arguments) = command.split_first().expect("every agent has a command");
        let process = AcpAgent::new(AcpAgentConfig::new(program).args(arguments).env("PATH", place.search_path));

        let banners = Banners::default();
        let (stop, stopped) = oneshot::channel();
        let (ended_sender, ended) = watch::channel(false);
        let (ready_sender, ready) = oneshot::channel();
        let connection = {
            let banners = Arc::clone(&banners);
            let calls = Arc::new(Calls::default());
            let heard = Arc::clone(&calls);
            let (root, notes) = (place.root.to_owned(), place.notes.map(Path::to_owned));
            Client
                .v1()
                .name("know-why")
                .on_receive_notification(
                    async move |news: SessionNotification, _| {
                        heard.hear(&news);
                        report(&news, &banners, &on_progress);
                        Ok(())
                    },
                    acp::on_receive_notification!(),
                )
                .on_receive_request(
                    async move |request: RequestPermissionRequest, responder, _| {
                        responder.respond(permission(&request, &calls.asked(&request), &root, notes.as_deref()))
                    },
                    acp::on_receive_request!(),
                )
                .connect_with(process, async move |connection: ConnectionTo<acp::Agent>| {
                    let me = Implementation::new("know-why", env!("CARGO_PKG_VERSION"));
                    let hello = InitializeRequest::new(ProtocolVersion::V1).client_info(me);
                    let hello = connection.send_request(hello).block_task().await?;
                    if ready_sender.send((connection.clone(), hello.agent_capabilities)).is_ok() {
                        // The connection lives until `stop` is used or dropped.
                        stopped.await.ok();
                    }
                    Ok(())
                })
        };
        // Until the agent is ready, it goes when nobody waits for it any more.
        let mut running = JoinSet::new();
        running.spawn(async move {
            let result = connection.await;
            ended_sender.send_replace(true);
            result
        });

        let Ok(ready) = timeout(START_LIMIT, ready).await else {
            return Err(Error::AgentTimeout(kind.name.clone()));
        };
        let Ok((connection, capabilities)) = ready else {
            let error = match running.join_next().await.expect("it was just started") {
                Ok(Err(error)) => failure(kind, &error),
                Ok(Ok(())) | Err(_) => Error::AgentStopped(kind.name.clone()),
            };
            return Err(error);
        };
        running.detach_all();
        Ok(Self {
            kind: kind.clone(),
            root: place.root.to_owned(),
            connection,
            capabilities,
            banners,
            stop: Mutex::new(Some(stop)),
            ended,
        })
    }

    pub fn kind(&self) -> &AgentKind {
        &self.kind
    }

    pub fn is_running(&self) -> bool {
        !*self.ended.borrow()
    }

    pub async fn stop(&self) {
        drop(self.stop.lock().expect("nothing panics while holding this lock").take());
        let mut ended = self.ended.clone();
        // After the limit, the process is killed when the connection is dropped.
        timeout(STOP_LIMIT, ended.wait_for(|ended| *ended)).await.ok();
    }

    pub async fn create(&self) -> Result<Session> {
        let made = self.call(NewSessionRequest::new(&self.root)).await?;
        if let Some(banner) = banner(made.meta.as_ref()) {
            self.banners.lock().expect("nothing panics while holding this lock").insert(banner);
        }
        Ok(Session { id: made.session_id.to_string(), options: offered_options(made.config_options) })
    }

    pub fn can_fork(&self) -> bool {
        self.capabilities.session_capabilities.fork.is_some()
    }

    /// A new session that remembers everything said in this one.
    pub async fn fork(&self, session: &str) -> Result<Session> {
        let made = self.call(ForkSessionRequest::new(session.to_owned(), &self.root)).await?;
        Ok(Session { id: made.session_id.to_string(), options: offered_options(made.config_options) })
    }

    /// Makes an earlier session usable again. `None` when the agent can't, whatever the reason: the
    /// caller then starts a new session with the transcript.
    pub async fn reopen(&self, session: &str) -> Option<Session> {
        let options = if self.capabilities.session_capabilities.resume.is_some() {
            self.call(ResumeSessionRequest::new(session.to_owned(), &self.root)).await.ok()?.config_options
        } else if self.capabilities.load_session {
            self.call(LoadSessionRequest::new(session.to_owned(), &self.root)).await.ok()?.config_options
        } else {
            return None;
        };
        Some(Session { id: session.to_owned(), options: offered_options(options) })
    }

    /// Changes a setting of a session, and returns what the agent then offers.
    pub async fn set(&self, session: &str, setting: &str, value: &str) -> Result<AgentOptions> {
        let value = SessionConfigValueId::new(value);
        let changed =
            self.call(SetSessionConfigOptionRequest::new(session.to_owned(), setting.to_owned(), value)).await?;
        Ok(offered_options(Some(changed.config_options)))
    }

    /// Answers arrive through `OnProgress`. This waits, however long it takes, until the turn is over.
    pub async fn prompt(&self, session: &str, text: String) -> Result<StopReason> {
        let request = PromptRequest::new(session.to_owned(), vec![ContentBlock::Text(TextContent::new(text))]);
        let done = self.connection.send_request(request).block_task().await;
        if done.is_err() {
            // A crash fails the request just before the process counts as ended. Wait for that, so that
            // the next message starts a new process instead of reaching for this one.
            timeout(CRASH_LIMIT, self.ended.clone().wait_for(|ended| *ended)).await.ok();
        }
        done.map(|done| done.stop_reason).map_err(|error| failure(&self.kind, &error))
    }

    pub fn cancel(&self, session: &str) -> Result<()> {
        let sent = self.connection.send_notification(CancelNotification::new(session.to_owned()));
        sent.map_err(|error| failure(&self.kind, &error))
    }

    async fn call<R>(&self, request: R) -> Result<R::Response>
    where
        R: acp::JsonRpcRequest,
    {
        match timeout(CALL_LIMIT, self.connection.send_request(request).block_task()).await {
            Ok(answer) => answer.map_err(|error| failure(&self.kind, &error)),
            Err(_) => Err(Error::AgentTimeout(self.kind.name.clone())),
        }
    }
}

/// The command with the full path of its program on Windows, which looks up only `.exe` files by itself. Most agents
/// are started by a `.cmd` file there.
fn found(command: &[String], search_path: &str) -> Vec<String> {
    let mut command = command.to_vec();
    if cfg!(windows) {
        let file = which::which_in_global(&command[0], Some(search_path)).ok().and_then(|mut files| files.next());
        if let Some(file) = file {
            command[0] = file.to_string_lossy().into_owned();
        }
    }
    command
}

fn report(news: &SessionNotification, banners: &Banners, on_progress: &OnProgress) {
    let progress = match &news.update {
        SessionUpdate::AgentMessageChunk(chunk) => {
            let ContentBlock::Text(content) = &chunk.content else { return };
            if banners.lock().expect("nothing panics while holding this lock").contains(&content.text) {
                return;
            }
            let message = chunk.message_id.as_ref().map(ToString::to_string);
            Progress::Text { message, text: content.text.clone() }
        }
        SessionUpdate::ToolCall(call) => {
            Progress::ToolCall { writes: call.kind == ToolKind::Edit, place: call.locations.first().cloned() }
        }
        SessionUpdate::ToolCallUpdate(update) => {
            let Some(place) = update.fields.locations.as_ref().and_then(|places| places.first()) else { return };
            Progress::Place(place.clone())
        }
        _ => return,
    };
    on_progress(&news.session_id.to_string(), progress);
}

fn permission(
    request: &RequestPermissionRequest,
    call: &ToolCallUpdateFields,
    root: &Path,
    notes: Option<&Path>,
) -> RequestPermissionResponse {
    let wanted =
        if may_run(call, root, notes) { PermissionOptionKind::AllowOnce } else { PermissionOptionKind::RejectOnce };
    let outcome = match request.options.iter().find(|option| option.kind == wanted) {
        Some(option) => RequestPermissionOutcome::Selected(SelectedPermissionOutcome::new(option.option_id.clone())),
        None => RequestPermissionOutcome::Cancelled,
    };
    RequestPermissionResponse::new(outcome)
}

fn failure(kind: &AgentKind, error: &acp::Error) -> Error {
    if error.code == ErrorCode::AuthRequired {
        return Error::SignInNeeded(kind.name.clone());
    }
    let detail = error.data.as_ref().and_then(|data| {
        let text = data.as_str().or_else(|| data.get("message")?.as_str()).or_else(|| data.get("details")?.as_str());
        text.map(str::to_owned)
    });
    let reason = match detail {
        Some(detail) => format!("{}: {detail}", error.message),
        None => error.message.clone(),
    };
    Error::Agent { name: kind.name.clone(), reason }
}

fn banner(meta: Option<&Meta>) -> Option<String> {
    Some(meta?.get("piAcp")?.get("startupInfo")?.as_str()?.to_owned())
}

fn offered_options(offered: Option<Vec<SessionConfigOption>>) -> AgentOptions {
    let offered = offered.unwrap_or_default();
    let find = |category: SessionConfigOptionCategory| offered.iter().find(|o| o.category.as_ref() == Some(&category));
    // The category is optional. Kiro documents only the ids.
    let named = |id: &str| offered.iter().find(|option| option.id.to_string() == id);
    let model = find(SessionConfigOptionCategory::Model).or_else(|| named("model"));
    let thinking = find(SessionConfigOptionCategory::ThoughtLevel).or_else(|| named("effortLevel"));
    AgentOptions { model: model.and_then(setting), thinking: thinking.and_then(setting) }
}

/// None for something that isn't chosen from a list.
fn setting(option: &SessionConfigOption) -> Option<Setting> {
    let SessionConfigKind::Select(select) = &option.kind else { return None };
    let offered: Vec<_> = match &select.options {
        SessionConfigSelectOptions::Ungrouped(options) => options.iter().collect(),
        SessionConfigSelectOptions::Grouped(groups) => groups.iter().flat_map(|group| &group.options).collect(),
        _ => return None,
    };
    if offered.is_empty() {
        return None; // There is nothing to choose.
    }
    let choices = offered.into_iter().map(|one| Choice { value: one.value.to_string(), name: one.name.clone() });
    Some(Setting { id: option.id.to_string(), current: select.current_value.to_string(), choices: choices.collect() })
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn hear(calls: &Calls, update: Value) {
        calls.hear(&serde_json::from_value(json!({ "sessionId": "s", "update": update })).unwrap());
    }

    /// Whether a request that says nothing about the tool itself is allowed.
    fn allowed(calls: &Calls, session: &str) -> bool {
        let request: RequestPermissionRequest = serde_json::from_value(json!({
            "sessionId": session,
            "toolCall": { "toolCallId": "1", "title": "Write", "status": "pending" },
            "options": [
                { "optionId": "accept", "name": "Allow", "kind": "allow_once" },
                { "optionId": "reject", "name": "Deny", "kind": "reject_once" },
            ],
        }))
        .unwrap();
        let answer = permission(&request, &calls.asked(&request), Path::new("/p"), Some(Path::new("/notes")));
        serde_json::to_value(answer).unwrap()["outcome"]["optionId"] == "accept"
    }

    #[test]
    fn a_request_is_about_the_call_that_the_agent_announced() {
        let calls = Calls::default();
        assert!(!allowed(&calls, "s"), "nothing is known about it");
        let call = |path: &str| {
            json!({ "sessionUpdate": "tool_call", "toolCallId": "1", "title": "Write", "kind": "edit",
                    "locations": [{ "path": path }] })
        };
        hear(&calls, call("/notes/p.md"));
        assert!(allowed(&calls, "s"));
        assert!(!allowed(&calls, "another session"));
        let elsewhere = json!({ "sessionUpdate": "tool_call_update", "toolCallId": "1",
                                "locations": [{ "path": "/p/a.rs" }] });
        hear(&calls, elsewhere);
        assert!(!allowed(&calls, "s"));
        hear(&calls, call("/notes/p.md"));
        hear(&calls, json!({ "sessionUpdate": "tool_call_update", "toolCallId": "1", "status": "completed" }));
        assert!(!allowed(&calls, "s"), "it is over");
    }

    #[test]
    fn finds_the_model_and_the_thinking_level_without_categories() {
        let option = |id: &str, value: &str| {
            json!({ "id": id, "name": id, "type": "select", "currentValue": value,
                    "options": [{ "value": value, "name": value }] })
        };
        let offered = json!([option("mode", "vibe"), option("effortLevel", "high"), option("model", "claude")]);
        let options = offered_options(serde_json::from_value(offered).unwrap());
        assert_eq!(options.model.unwrap().current, "claude");
        assert_eq!(options.thinking.unwrap().current, "high");
    }

    #[cfg(windows)]
    #[test]
    fn finds_programs_that_are_scripts() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("npx.cmd"), "").unwrap();
        let command = found(&["npx".to_owned(), "--yes".to_owned()], folder.path().to_str().unwrap());
        assert!(command[0].to_lowercase().ends_with("npx.cmd"), "{command:?}");
        assert_eq!(command[1], "--yes");
    }
}
