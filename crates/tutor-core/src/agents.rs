//! The coding agents that can teach.

use std::path::Path;

/// An agent that speaks the Agent Client Protocol, and how to start it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentKind {
    pub id: String,
    pub name: String,
    pub command: Vec<String>,
    /// Used until the learner picks a model. Without one, the agent uses its own default.
    pub model: Option<String>,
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

/// The agents that can run with this PATH. `custom` is a command line such as `my-agent --acp`, and
/// comes first.
pub fn installed_agents(path: &str, custom: Option<&str>) -> Vec<AgentKind> {
    let has = |program: &str| which::which_in_global(program, Some(path)).is_ok_and(|mut found| found.next().is_some());
    let runner: Option<&[&str]> = if has("bunx") {
        Some(&["bunx"])
    } else if has("npx") {
        Some(&["npx", "--yes"])
    } else {
        None
    };
    let known = KNOWN.iter().filter(|known| has(known.id)).filter_map(|known| {
        let command = match known.start {
            Start::Direct(command) => command.to_vec(),
            Start::Adapter(package) => [runner?, &[package]].concat(),
        };
        Some(AgentKind {
            id: known.id.to_owned(),
            name: known.name.to_owned(),
            command: command.into_iter().map(str::to_owned).collect(),
            model: known.model.map(str::to_owned),
        })
    });
    custom.and_then(custom_agent).into_iter().chain(known).collect()
}

fn custom_agent(line: &str) -> Option<AgentKind> {
    let command: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
    let name = Path::new(command.first()?).file_name()?.to_string_lossy().into_owned();
    Some(AgentKind { id: format!("custom:{}", command.join(" ")), name, command, model: None })
}

#[cfg(unix)]
#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn offered(programs: &[&str], custom: Option<&str>) -> Vec<Vec<String>> {
        let folder = tempfile::tempdir().unwrap();
        for program in programs {
            let file = folder.path().join(program);
            fs::write(&file, "").unwrap();
            fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let agents = installed_agents(folder.path().to_str().unwrap(), custom);
        agents.into_iter().map(|agent| agent.command).collect()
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
}
