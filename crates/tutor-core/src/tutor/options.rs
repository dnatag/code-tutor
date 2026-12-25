//! Which agent answers, with which model, and how long it thinks first.

use std::sync::Arc;

use serde::Serialize;
use ts_rs::TS;

use super::{Shared, State, Tutor};
use crate::acp::{Agent, Session};
use crate::agents::{AgentKind, Frontier};
use crate::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Choice {
    pub value: String,
    pub name: String,
}

/// Something that can be chosen for an agent's sessions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Setting {
    /// What the agent calls it.
    #[serde(skip)]
    pub(crate) id: String,
    pub current: String,
    pub choices: Vec<Choice>,
}

/// What an agent lets the learner choose. The thinking levels can be others for another model.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct AgentOptions {
    pub model: Option<Setting>,
    pub thinking: Option<Setting>,
}

/// What the learner chose, or else what the agent is set up with.
struct Wanted {
    model: Option<String>,
    thinking: Option<String>,
}

impl Setting {
    fn offers(&self, value: &str) -> bool {
        self.choices.iter().any(|choice| choice.value == value)
    }

    /// The name of the wanted value, or of the current one if the agent turned out not to offer it.
    fn name_of(&self, wanted: Option<&str>) -> String {
        let value = wanted.filter(|wanted| self.offers(wanted)).unwrap_or(&self.current);
        self.choices.iter().find(|choice| choice.value == value).map_or(value, |choice| &choice.name).to_owned()
    }
}

impl State {
    fn wanted(&self, kind: &AgentKind) -> Wanted {
        Wanted {
            model: self.saved.models.get(&kind.id).or(kind.model.as_ref()).cloned(),
            thinking: self.saved.thinking.get(&kind.id).or(kind.thinking.as_ref()).cloned(),
        }
    }

    /// The model in use. The wanted one while the agent hasn't said.
    fn model_of(&self, kind: &AgentKind) -> Option<String> {
        let told = self.options.get(&kind.id).and_then(|options| options.model.as_ref());
        told.map(|model| model.current.clone()).or_else(|| self.wanted(kind).model)
    }

    /// The model and the thinking level in use, to show. None when the agent hasn't said and nothing was chosen.
    pub fn in_use(&self, kind: &AgentKind) -> (Option<String>, Option<String>) {
        let Wanted { model, thinking } = self.wanted(kind);
        let Some(options) = self.options.get(&kind.id) else { return (model, thinking) };
        let name = |setting: &Option<Setting>, wanted: Option<String>| {
            setting.as_ref().map(|setting| setting.name_of(wanted.as_deref()))
        };
        (name(&options.model, model), name(&options.thinking, thinking))
    }

    /// Whether the model in use needs no help. An agent that doesn't say which model it uses may need it.
    pub fn has_frontier_model(&self, kind: &AgentKind, frontier: &Frontier) -> bool {
        let model = self.options.get(&kind.id).and_then(|options| options.model.as_ref());
        // The name can say more than the value, or the other way around.
        model.is_some_and(|model| frontier.includes(&model.current) || frontier.includes(&model.name_of(None)))
    }

    /// The sessions of an agent that a choice is for. A check under way begins again when it needs the choice.
    fn sessions_of(&self, agent: &Arc<Agent>) -> Vec<String> {
        let own = self.open.keys().filter(|session| self.is_open(session, agent) && !self.is_check(session));
        own.cloned().collect()
    }
}

impl Tutor {
    /// What an agent offers. May have to start it.
    pub async fn options(&self, agent: &str) -> Result<AgentOptions> {
        let agent = self.shared.agent(agent).await?;
        self.shared.options_of(&agent).await
    }

    /// Lets this agent answer from now on. Without a model or thinking level, it keeps the one it had.
    pub async fn choose(&self, agent: &str, model: Option<&str>, thinking: Option<&str>) -> Result<()> {
        let kind = self.shared.kinds.iter().find(|kind| kind.id == agent).ok_or(Error::UnknownAgent)?;
        let is_other = {
            let state = self.shared.state();
            state.saved.agent != agent || model.is_some_and(|model| state.model_of(kind).as_deref() != Some(model))
        };
        let idle = |state: &State| if state.is_answering_learner() { Err(Error::AgentBusy) } else { Ok(()) };
        let changed = match self.shared.pause(idle).await {
            Ok(_pause) => self.shared.change(agent, model, thinking).await,
            Err(error) => Err(error),
        };
        // Another thinking level is no reason to pay for a check twice.
        if changed.is_ok() && is_other {
            self.shared.check_again();
        }
        self.shared.work_ahead(); // Also with the old choice, when the change failed.
        changed?;
        self.shared.save().await
    }
}

impl Shared {
    async fn change(self: &Arc<Self>, agent: &str, model: Option<&str>, thinking: Option<&str>) -> Result<()> {
        if model.is_some() || thinking.is_some() {
            self.change_options(agent, model, thinking).await?;
        }
        agent.clone_into(&mut self.state().saved.agent);
        Ok(())
    }

    async fn change_options(self: &Arc<Self>, id: &str, model: Option<&str>, thinking: Option<&str>) -> Result<()> {
        let agent = self.agent(id).await?;
        let mut options = self.options_of(&agent).await?;
        let offers = |setting: &Option<Setting>, value: Option<&str>| {
            value.is_none_or(|value| setting.as_ref().is_some_and(|setting| setting.offers(value)))
        };
        if !offers(&options.model, model) || (model.is_none() && !offers(&options.thinking, thinking)) {
            return Err(Error::NotOffered(agent.kind().name.clone()));
        }
        let (wanted, sessions) = {
            let state = self.state();
            let before = state.wanted(agent.kind());
            let wanted = Wanted {
                model: model.map(str::to_owned).or(before.model),
                thinking: thinking.map(str::to_owned).or(before.thinking),
            };
            (wanted, state.sessions_of(&agent))
        };
        for session in sessions {
            // What is known is about another session, so this one may have other values now.
            options = adjust(&agent, &session, options, &wanted, true).await?;
        }
        let mut state = self.state();
        if let Some(model) = model {
            state.saved.models.insert(id.to_owned(), model.to_owned());
        }
        if let Some(thinking) = thinking {
            state.saved.thinking.insert(id.to_owned(), thinking.to_owned());
        }
        state.options.insert(id.to_owned(), options);
        Ok(())
    }

    /// Remembers a session as ready, with the learner's model and thinking level.
    pub(super) async fn prepare(&self, agent: &Arc<Agent>, session: Session) -> Result<()> {
        let kind = agent.kind();
        let wanted = self.state().wanted(kind);
        let options = adjust(agent, &session.id, session.options, &wanted, false).await?;
        let mut state = self.state();
        state.open.insert(session.id, Arc::clone(agent));
        state.options.insert(kind.id.clone(), options);
        Ok(())
    }

    /// What this agent offers. Agents say so only once they have a session.
    async fn options_of(&self, agent: &Arc<Agent>) -> Result<AgentOptions> {
        if self.state().sessions_of(agent).is_empty() {
            let session = agent.create().await?;
            self.prepare(agent, session).await?;
        }
        Ok(self.state().options.get(&agent.kind().id).cloned().unwrap_or_default())
    }
}

/// Gives a session the wanted model, and then the thinking level, because the model decides which ones there are.
/// What the agent doesn't offer is left as it is. `always` is for a session whose current values aren't known.
async fn adjust(
    agent: &Agent,
    session: &str,
    mut options: AgentOptions,
    wanted: &Wanted,
    always: bool,
) -> Result<AgentOptions> {
    let change = |setting: &Option<Setting>, wanted: &Option<String>| {
        let (setting, wanted) = (setting.as_ref()?, wanted.as_ref()?);
        let needed = setting.offers(wanted) && (always || setting.current != *wanted);
        needed.then(|| (setting.id.clone(), wanted.clone()))
    };
    if let Some((id, value)) = change(&options.model, &wanted.model) {
        options = agent.set(session, &id, &value).await?;
    }
    if let Some((id, value)) = change(&options.thinking, &wanted.thinking) {
        options = agent.set(session, &id, &value).await?;
    }
    Ok(options)
}
