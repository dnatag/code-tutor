//! The coding agents that can teach: the built-in ones, changed by the learner's own `agents.toml`.

use std::collections::HashSet;
use std::env::consts::EXE_SUFFIX;
use std::io::ErrorKind;
use std::path::Path;

use serde::Deserialize;

use crate::{Error, Result};

/// An agent that speaks the Agent Client Protocol, and how to start it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentKind {
    pub id: String,
    pub name: String,
    pub command: Vec<String>,
    /// Used until the learner picks a model. Without one, the agent uses its own default.
    pub model: Option<String>,
    /// How long it thinks before it answers, in the same way.
    pub thinking: Option<String>,
}

enum Start {
    /// The agent speaks the protocol itself.
    Direct(&'static [&'static str]),
    /// An npm package translates for it. Versions are pinned, because they run unattended.
    Adapter(&'static str),
}

struct Known {
    id: &'static str,
    name: &'static str,
    start: Start,
    model: Option<&'static str>,
}

const KNOWN: [Known; 5] = [
    Known {
        id: "opencode",
        name: "OpenCode",
        start: Start::Direct(&["opencode", "acp"]),
        model: Some("opencode-go/deepseek-v4.1-flash"),
    },
    Known { id: "pi", name: "Pi", start: Start::Adapter("pi-acp@0.0.36"), model: None },
    Known { id: "omp", name: "omp", start: Start::Direct(&["omp", "acp"]), model: None },
    Known {
        id: "claude",
        name: "Claude Code",
        start: Start::Adapter("@agentclientprotocol/claude-agent-acp@0.119.2"),
        model: None,
    },
    Known { id: "codex", name: "Codex", start: Start::Adapter("@agentclientprotocol/codex-acp@2.17.0"), model: None },
];

/// The models that follow the teaching instructions without a reminder. Every other model gets help, also one that
/// nobody has heard of: a reminder that isn't needed costs a few words, and a missing one a worse lesson.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frontier(Vec<Vec<String>>);

impl Default for Frontier {
    fn default() -> Self {
        Self(["opus", "fable", "astra", "neon"].map(words).into())
    }
}

impl Frontier {
    /// The error says what to change in the file.
    fn parse(names: &[String]) -> std::result::Result<Self, String> {
        let names: Vec<_> = names.iter().map(|name| words(name)).collect();
        if names.iter().any(Vec::is_empty) {
            return Err("a name in \"frontier\" is empty".to_owned());
        }
        Ok(Self(names))
    }

    /// Whether a model has one of the names in its own. Agents write one model in many ways, such as `opus`,
    /// `Opus 5.6` and `us.anthropic.claude-opus-5-6`, so only whole words count and not what is between them.
    pub(crate) fn includes(&self, model: &str) -> bool {
        let model = words(model);
        self.0.iter().any(|name| model.windows(name.len()).any(|part| part == name.as_slice()))
    }
}

fn words(name: &str) -> Vec<String> {
    let words = name.split(|character: char| !character.is_alphanumeric()).filter(|word| !word.is_empty());
    words.map(str::to_lowercase).collect()
}

/// What `agents.toml` says. The default is no file, which changes nothing.
#[derive(Debug, Clone, Default)]
pub struct AgentConfig {
    pub frontier: Frontier,
    default: Option<String>,
    hide: Vec<String>,
    /// Changes to built-in agents.
    changed: Vec<Entry>,
    /// Agents that aren't built in.
    added: Vec<AgentKind>,
}

/// The file as it is written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfigFile {
    default: Option<String>,
    frontier: Option<Vec<String>>,
    #[serde(default)]
    hide: Vec<String>,
    #[serde(default, rename = "agent")]
    agents: Vec<Entry>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: String,
    name: Option<String>,
    command: Option<Vec<String>>,
    model: Option<String>,
    thinking: Option<String>,
}

impl AgentConfig {
    /// Reads the file, if there is one.
    pub async fn read(file: &Path) -> Result<Self> {
        let text = match tokio::fs::read_to_string(file).await {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(Error::unreadable(file.display().to_string())(error)),
        };
        Self::parse(&text).map_err(|reason| Error::BrokenAgents { path: file.display().to_string(), reason })
    }

    /// The error says what to change in the file.
    fn parse(text: &str) -> std::result::Result<Self, String> {
        let file: ConfigFile = toml::from_str(text).map_err(|error| {
            let line =
                error.span().and_then(|span| text.get(..span.start)).map(|before| before.matches('\n').count() + 1);
            line.map_or_else(|| error.message().to_owned(), |line| format!("line {line}: {}", error.message()))
        })?;
        let mut ids: HashSet<&str> = KNOWN.iter().map(|known| known.id).collect();
        let (mut changed, mut added) = (Vec::<Entry>::new(), Vec::new());
        for entry in &file.agents {
            let id = &entry.id;
            if entry.command.as_ref().is_some_and(|command| command.first().is_none_or(|program| program.is_empty())) {
                return Err(format!("the command of \"{id}\" is empty"));
            }
            if KNOWN.iter().any(|known| known.id == id) {
                if changed.iter().any(|other| other.id == *id) {
                    return Err(format!("\"{id}\" is there twice"));
                }
                changed.push(entry.clone());
                continue;
            }
            if !ids.insert(id) {
                return Err(format!("\"{id}\" is there twice"));
            }
            let command = entry.command.clone();
            added.push(AgentKind {
                id: id.clone(),
                name: entry.name.clone().unwrap_or_else(|| id.clone()),
                command: command.ok_or_else(|| format!("\"{id}\" isn't built in, so it needs a command"))?,
                model: entry.model.clone(),
                thinking: entry.thinking.clone(),
            });
        }
        if let Some(id) = file.default.iter().chain(&file.hide).find(|id| !ids.contains(id.as_str())) {
            return Err(format!("there is no agent \"{id}\""));
        }
        let frontier = file.frontier.map_or_else(|| Ok(Frontier::default()), |names| Frontier::parse(&names))?;
        Ok(Self { frontier, default: file.default, hide: file.hide, changed, added })
    }
}

/// The agents to offer with this PATH. The first one teaches new projects. `custom` is a command line such as
/// `my-agent --acp`, and comes first.
///
/// A built-in agent has to be installed. A command that the learner wrote is always offered, so that a mistake in it
/// shows up as an error and not as a missing agent.
pub fn installed_agents(path: &str, custom: Option<&str>, config: &AgentConfig) -> Vec<AgentKind> {
    let has = |program: &str| which::which_in_global(program, Some(path)).is_ok_and(|mut found| found.next().is_some());
    let runner: Option<&[&str]> = if has("bunx") {
        Some(&["bunx"])
    } else if has("npx") {
        Some(&["npx", "--yes"])
    } else {
        None
    };
    let built_in = |known: &Known| {
        let command = match known.start {
            _ if !has(known.id) => return None,
            Start::Direct(command) => command.to_vec(),
            Start::Adapter(package) => [runner?, &[package]].concat(),
        };
        Some(command.into_iter().map(str::to_owned).collect())
    };
    let known = KNOWN.iter().filter_map(|known| {
        let own = config.changed.iter().find(|entry| entry.id == known.id);
        Some(AgentKind {
            id: known.id.to_owned(),
            name: own.and_then(|own| own.name.clone()).unwrap_or_else(|| known.name.to_owned()),
            command: own.and_then(|own| own.command.clone()).or_else(|| built_in(known))?,
            model: own.and_then(|own| own.model.clone()).or_else(|| known.model.map(str::to_owned)),
            thinking: own.and_then(|own| own.thinking.clone()),
        })
    });
    let mut agents: Vec<AgentKind> = known.chain(config.added.iter().cloned()).collect();
    agents.retain(|agent| !config.hide.contains(&agent.id));
    agents.sort_by_key(|agent| config.default.as_ref() != Some(&agent.id)); // Keeps the order of the others.
    custom.and_then(custom_agent).into_iter().chain(agents).collect()
}

fn custom_agent(line: &str) -> Option<AgentKind> {
    let command: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
    let file = Path::new(command.first()?).file_name()?.to_string_lossy();
    let name = file.strip_suffix(EXE_SUFFIX).unwrap_or(&file).to_owned();
    Some(AgentKind { id: format!("custom:{}", command.join(" ")), name, command, model: None, thinking: None })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn agents(programs: &[&str], custom: Option<&str>, config: &str) -> Vec<AgentKind> {
        let folder = tempfile::tempdir().unwrap();
        for program in programs {
            let file = folder.path().join(if cfg!(windows) { format!("{program}.cmd") } else { program.to_string() });
            fs::write(&file, "").unwrap();
            #[cfg(unix)]
            fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        }
        installed_agents(folder.path().to_str().unwrap(), custom, &AgentConfig::parse(config).unwrap())
    }

    fn offered(programs: &[&str], custom: Option<&str>) -> Vec<Vec<String>> {
        agents(programs, custom, "").into_iter().map(|agent| agent.command).collect()
    }

    fn ids(programs: &[&str], config: &str) -> Vec<String> {
        agents(programs, None, config).into_iter().map(|agent| agent.id).collect()
    }

    #[test]
    fn offers_only_what_can_run() {
        assert_eq!(offered(&["opencode"], None), [["opencode", "acp"]]);
        assert!(offered(&["claude"], None).is_empty(), "its adapter needs bunx or npx");
        assert_eq!(offered(&["pi", "npx"], None), [["npx", "--yes", "pi-acp@0.0.36"]]);
        assert_eq!(offered(&["pi", "npx", "bunx"], None), [["bunx", "pi-acp@0.0.36"]]);
    }

    #[test]
    fn a_custom_agent_comes_first() {
        assert_eq!(offered(&["omp"], Some("/bin/mine --acp")), [["/bin/mine", "--acp"], ["omp", "acp"]]);
        assert!(offered(&[], Some("  ")).is_empty());
    }

    #[test]
    fn the_file_picks_a_default_and_hides_agents() {
        let installed = ["opencode", "omp", "claude", "npx"];
        assert_eq!(ids(&installed, ""), ["opencode", "omp", "claude"]);
        assert_eq!(ids(&installed, "default = 'claude'\nhide = ['omp']"), ["claude", "opencode"]);
        assert_eq!(ids(&["omp"], "default = 'claude'"), ["omp"], "the default isn't installed here");
    }

    #[test]
    fn the_file_adds_agents_and_changes_built_in_ones() {
        let config = "[[agent]]\nid = 'goose'\ncommand = ['goose', 'acp']\n\n[[agent]]\nid = 'opencode'\nmodel = 'mine'\nthinking = 'max'";
        let found = agents(&["opencode"], None, config);
        assert_eq!(found[0].command, ["opencode", "acp"]);
        assert_eq!((found[0].name.as_str(), found[0].model.as_deref()), ("OpenCode", Some("mine")));
        assert_eq!(found[0].thinking.as_deref(), Some("max"));
        assert_eq!((found[1].name.as_str(), found[1].command.join(" ").as_str()), ("goose", "goose acp"));

        let own_command = "[[agent]]\nid = 'claude'\ncommand = ['/opt/claude-acp']";
        assert_eq!(agents(&[], None, own_command)[0].command, ["/opt/claude-acp"]);
    }

    #[test]
    fn knows_a_frontier_model_however_an_agent_writes_it() {
        let frontier = Frontier::default();
        for model in [
            "opus",
            "Opus 5.6",
            "us.anthropic.claude-opus-5-6",
            "openai/gpt-6.3-astra:batch",
            "Gemini 4 Neon",
            "Fable 5.2",
        ] {
            assert!(frontier.includes(model), "{model}");
        }
        for model in ["opencode-go/deepseek-v4.1-flash", "Sonnet 5.6", "default", "neonate-2", ""] {
            assert!(!frontier.includes(model), "{model}");
        }
    }

    #[test]
    fn the_file_says_which_models_are_frontier_models() {
        let frontier = AgentConfig::parse("frontier = ['opus 5.6', 'Sol']").unwrap().frontier;
        assert!(frontier.includes("claude-opus-5-6") && frontier.includes("gpt-6.2-sol"));
        assert!(!frontier.includes("claude-opus-5-5") && !frontier.includes("gpt-6.3-astra"));
        assert!(!AgentConfig::parse("frontier = []").unwrap().frontier.includes("opus"));
    }

    #[test]
    fn a_mistake_in_the_file_is_explained() {
        let problem = |config: &str| AgentConfig::parse(config).unwrap_err();
        assert_eq!(problem("default = 'cloude'"), "there is no agent \"cloude\"");
        assert_eq!(problem("[[agent]]\nid = 'goose'"), "\"goose\" isn't built in, so it needs a command");
        assert_eq!(problem("[[agent]]\nid = 'pi'\ncommand = []"), "the command of \"pi\" is empty");
        assert_eq!(problem("[[agent]]\nid = 'pi'\n[[agent]]\nid = 'pi'"), "\"pi\" is there twice");
        assert_eq!(problem("frontier = ['opus', ' ']"), "a name in \"frontier\" is empty");
        assert!(problem("\nhidden = ['pi']").starts_with("line 2: unknown field `hidden`"));
    }

    #[tokio::test]
    async fn no_file_is_fine_and_a_broken_one_is_named() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("agents.toml");
        assert!(AgentConfig::read(&file).await.is_ok());
        fs::write(&file, "default =").unwrap();
        let problem = AgentConfig::read(&file).await.unwrap_err().to_string();
        assert!(problem.contains("agents.toml") && problem.contains("line 1"), "{problem}");
    }
}
