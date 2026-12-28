//! Keeps an agent from changing the project, whatever tools or shell it has.

use std::env;
use std::path::{Component, Path, PathBuf};

use agent_client_protocol::v1::schema::{ToolCallUpdateFields, ToolKind};

use crate::acp::Workplace;

/// Only macOS can stop an agent from writing, and the rules need the home folder. Elsewhere that depends on the agent's
/// own settings.
pub fn can_sandbox() -> bool {
    cfg!(target_os = "macos") && env::home_dir().is_some()
}

const PRIVATE: [&str; 9] =
    [".ssh", ".gnupg", ".zshrc", ".zshenv", ".zprofile", ".bashrc", ".bash_profile", ".profile", ".gitconfig"];

/// macOS rules, where the last match wins. Agents may write their own hidden folders and caches.
fn profile(place: &Workplace<'_>, home: &Path) -> String {
    let subpath = |path: &Path| format!("(subpath {})", quote(&path.to_string_lossy()));
    let hidden = format!("^{}/\\.", escape_regex(&home.to_string_lossy()));
    let private = PRIVATE.map(|name| subpath(&home.join(name))).join(" ");
    let mut rules = vec![
        "(version 1)".to_owned(),
        "(allow default)".to_owned(),
        format!("(deny file-write* {} (subpath \"/Volumes\"))", subpath(home)),
        format!("(allow file-write* (regex {}) {})", quote(&hidden), subpath(&home.join("Library"))),
        format!("(deny file-write* {private})"),
        format!("(deny file-write* {})", subpath(place.root)),
    ];
    rules.extend(place.protected.iter().map(|folder| format!("(deny file-write* {})", subpath(folder))));
    rules.extend(place.notes.map(|notes| format!("(allow file-write* {})", subpath(notes))));
    rules.join("\n")
}

fn quote(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

fn escape_regex(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        if ".*+?^${}()|[]\\".contains(character) {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

/// The command that runs `command` without letting it change the project.
pub(crate) fn sandboxed(command: &[String], place: &Workplace<'_>) -> Vec<String> {
    match env::home_dir() {
        Some(home) if can_sandbox() => {
            let mut wrapped = vec!["/usr/bin/sandbox-exec".to_owned(), "-p".to_owned(), profile(place, &home)];
            wrapped.extend_from_slice(command);
            wrapped
        }
        _ => command.to_vec(),
    }
}

/// Whether to say yes when an agent asks: reading is fine, and so is writing the tutor's notes, if there are any.
pub(crate) fn may_run(call: &ToolCallUpdateFields, root: &Path, notes: Option<&Path>) -> bool {
    match call.kind {
        Some(ToolKind::Read | ToolKind::Search | ToolKind::Think) => return true,
        Some(ToolKind::Edit | ToolKind::Other) => {}
        _ => return false,
    }
    let Some(notes) = notes else { return false };
    let mut paths: Vec<PathBuf> = call.locations.iter().flatten().map(|location| location.path.clone()).collect();
    if let Some(input) = &call.raw_input {
        let named = ["path", "file_path", "filePath"].into_iter().filter_map(|key| input.get(key)?.as_str());
        paths.extend(named.map(PathBuf::from));
    }
    !paths.is_empty() && paths.iter().all(|path| resolve(root, path).starts_with(notes))
}

/// Makes a path absolute and removes `..`, without needing the file to exist.
fn resolve(root: &Path, path: &Path) -> PathBuf {
    let full = match (path.strip_prefix("~"), env::home_dir()) {
        (Ok(rest), Some(home)) => home.join(rest),
        _ => root.join(path),
    };
    let mut resolved = PathBuf::new();
    for part in full.components() {
        match part {
            Component::ParentDir => {
                resolved.pop();
            }
            Component::CurDir => {}
            _ => resolved.push(part),
        }
    }
    resolved
}

#[cfg(test)]
mod tests {
    use agent_client_protocol::v1::schema::ToolCallLocation;

    use super::*;

    fn allowed(kind: ToolKind, path: Option<&str>) -> bool {
        let locations = path.map(ToolCallLocation::new).into_iter().collect::<Vec<_>>();
        let call = ToolCallUpdateFields::new().kind(kind).locations(locations);
        may_run(&call, Path::new("/p"), Some(Path::new("/home/me/.know-why/notes")))
    }

    #[test]
    fn only_reading_and_the_notes_are_allowed_when_an_agent_asks() {
        assert!(allowed(ToolKind::Read, Some("/p/a.rs")));
        assert!(allowed(ToolKind::Edit, Some("/home/me/.know-why/notes/p.md")));
        for path in ["/p/a.rs", "/home/me/.know-why/agents.toml", "/home/me/.know-why/notes/../agents.toml"] {
            assert!(!allowed(ToolKind::Edit, Some(path)), "{path}");
        }
        assert!(!allowed(ToolKind::Edit, None));
        for kind in [ToolKind::Execute, ToolKind::Delete, ToolKind::Move, ToolKind::Fetch] {
            assert!(!allowed(kind, Some("/home/me/.know-why/notes/p.md")), "{kind:?}");
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_project_cannot_be_changed_from_the_sandbox() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().canonicalize().unwrap().join("shop");
        let notes = root.join("notes");
        std::fs::create_dir_all(&notes).unwrap();
        let original = root.with_file_name("original");
        std::fs::create_dir(&original).unwrap();
        let protected = [original.clone()];
        let touch = |path: PathBuf, notes: Option<&Path>| {
            let command = ["/usr/bin/touch".to_owned(), path.to_str().unwrap().to_owned()];
            let place = Workplace { root: &root, notes, protected: &protected, search_path: "" };
            let wrapped = sandboxed(&command, &place);
            std::process::Command::new(&wrapped[0]).args(&wrapped[1..]).output().unwrap().status.success()
        };
        assert!(!touch(root.join("new.txt"), Some(&notes)));
        assert!(touch(notes.join("shop.md"), Some(&notes)));
        assert!(!touch(notes.join("shop.md"), None));
        assert!(!touch(original.join("new.txt"), Some(&notes)));
        assert!(touch(root.with_file_name("outside.txt"), Some(&notes)));
    }
}
