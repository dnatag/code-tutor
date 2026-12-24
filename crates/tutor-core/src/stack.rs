//! What a project is built with, so that the learner can say how well they know it.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde::Serialize;
use ts_rs::TS;

use crate::Project;

/// A language or framework that the project uses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Technology {
    pub name: String,
    /// How many files are written in it. None for a framework.
    pub files: Option<usize>,
}

const MOST_LANGUAGES: usize = 5;
const MOST_FRAMEWORKS: usize = 4;
/// A monorepo can have hundreds of manifests, and the first ones say enough.
const MOST_MANIFESTS: usize = 40;
const MOST_BYTES: u64 = 300_000;

const LANGUAGES: [(&str, &[&str]); 24] = [
    ("Rust", &["rs"]),
    ("TypeScript", &["ts", "tsx", "mts"]),
    ("JavaScript", &["js", "jsx", "mjs", "cjs"]),
    ("Python", &["py"]),
    ("Go", &["go"]),
    ("Java", &["java"]),
    ("Kotlin", &["kt", "kts"]),
    ("Swift", &["swift"]),
    ("C#", &["cs"]),
    ("C++", &["cpp", "cc", "cxx", "hpp"]),
    ("C", &["c", "h"]),
    ("Ruby", &["rb"]),
    ("PHP", &["php"]),
    ("Scala", &["scala"]),
    ("Elixir", &["ex", "exs"]),
    ("Dart", &["dart"]),
    ("Haskell", &["hs"]),
    ("Lua", &["lua"]),
    ("SQL", &["sql"]),
    ("Shell", &["sh", "bash", "zsh"]),
    ("Vue", &["vue"]),
    ("Svelte", &["svelte"]),
    ("Terraform", &["tf"]),
    ("Protocol Buffers", &["proto"]),
];

const MANIFESTS: [&str; 9] = [
    "Cargo.toml",
    "package.json",
    "pyproject.toml",
    "requirements.txt",
    "go.mod",
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "Gemfile",
];

/// The names of dependencies. A pattern ends where the name does, so that `react` isn't found in `react-icons`.
static FRAMEWORKS: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| {
    [
        ("Tauri", r"tauri|@tauri-apps/api"),
        ("React", "react"),
        ("Next.js", "next"),
        ("Angular", "@angular/core"),
        ("Express", "express"),
        ("Electron", "electron"),
        ("Django", "[Dd]jango"),
        ("Flask", "[Ff]lask"),
        ("FastAPI", "fastapi"),
        ("Pydantic", "pydantic"),
        ("Spring", r"spring-boot[\w-]*|org\.springframework[\w.]*"),
        ("Rails", "rails"),
        ("Tokio", "tokio"),
        ("Axum", "axum"),
        ("gRPC", r"tonic|google\.golang\.org/grpc|grpcio"),
        ("Gin", r"github\.com/gin-gonic/gin"),
    ]
    .into_iter()
    .map(|(name, pattern)| {
        let whole = format!(r#"(?m)(?:^|[\s"'<:>]){}(?:$|[\s"'<:=>~!\[;])"#, format_args!("(?:{pattern})"));
        (name, Regex::new(&whole).expect("the patterns are constants, and a test uses them"))
    })
    .collect()
});

/// What a manifest says besides describing the project itself, where any word can stand.
fn dependencies(file: &str, text: &str) -> String {
    if !file.ends_with("package.json") {
        return DESCRIPTIONS.replace_all(text, "").into_owned();
    }
    let Ok(package) = serde_json::from_str::<serde_json::Value>(text) else { return String::new() };
    let kinds = ["dependencies", "devDependencies", "peerDependencies"];
    let names = kinds.iter().filter_map(|kind| package[kind].as_object()).flat_map(|names| names.keys());
    names.map(|name| format!("\"{name}\"\n")).collect()
}

static DESCRIPTIONS: LazyLock<Regex> = LazyLock::new(|| {
    let lines = r"^\s*(?:#|//).*$|^\s*(?:name|description|authors)\s*=.*$|^\s*(?:keywords|categories|classifiers)\s*=\s*\[[^\]]*\]";
    let whole = format!(r"(?m){lines}|(?s:<!--.*?-->)|<(?:name|description)>[^<]*</");
    Regex::new(&whole).expect("the pattern is constant, and a test uses it")
});

impl Project {
    /// What it is built with, the most used language first. Reads the names of all files, and the lists of
    /// dependencies.
    pub fn stack(&self) -> Vec<Technology> {
        let files = self.files();
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for file in &files {
            let Some(extension) = Path::new(file).extension().and_then(|extension| extension.to_str()) else {
                continue;
            };
            if let Some((name, _)) = LANGUAGES.iter().find(|(_, extensions)| extensions.contains(&extension)) {
                *counts.entry(name).or_default() += 1;
            }
        }
        let total: usize = counts.values().sum();
        let mut languages: Vec<_> = counts.into_iter().filter(|(_, count)| count * 50 >= total).collect();
        languages.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        let languages = languages
            .into_iter()
            .take(MOST_LANGUAGES)
            .map(|(name, count)| Technology { name: name.to_owned(), files: Some(count) });

        let is_manifest =
            |file: &&String| Path::new(file).file_name().is_some_and(|name| MANIFESTS.iter().any(|one| name == *one));
        let manifests = files.iter().filter(is_manifest).take(MOST_MANIFESTS).filter_map(|file| {
            let path = self.locate(file).ok()?;
            let small = path.metadata().is_ok_and(|about| about.len() <= MOST_BYTES);
            let text = small.then(|| std::fs::read_to_string(path).ok())??;
            Some(dependencies(file, &text))
        });
        let manifests = manifests.collect::<Vec<_>>().join("\n");
        let frameworks = FRAMEWORKS.iter().filter(|(_, pattern)| pattern.is_match(&manifests));
        let frameworks =
            frameworks.take(MOST_FRAMEWORKS).map(|(name, _)| Technology { name: (*name).to_owned(), files: None });
        languages.chain(frameworks).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_languages_and_frameworks() {
        let folder = tempfile::tempdir().unwrap();
        let write = |name: &str, text: &str| std::fs::write(folder.path().join(name), text).unwrap();
        write("a.rs", "");
        write("b.rs", "");
        write("page.ts", "");
        write("README.md", "Uses Django.");
        write("Cargo.toml", "[dependencies]\ntauri = \"2\"\ntokio-util = \"1\"\n");
        write("requirements.txt", "Flask==3\n");
        write(
            "package.json",
            r#"{ "description": "The next one, to react to events", "dependencies": { "react-icons": "1", "express": "5" } }"#,
        );
        write(
            "pyproject.toml",
            "[project]\ndescription = \"like rails for axum fans\"\nkeywords = [\n \"gin\",\n \"fastapi\"\n]\n",
        );
        let stack = Project::open(folder.path()).unwrap().stack();
        let named: Vec<_> = stack.iter().map(|one| (one.name.as_str(), one.files)).collect();
        let expected =
            [("Rust", Some(2)), ("TypeScript", Some(1)), ("Tauri", None), ("Express", None), ("Flask", None)];
        assert_eq!(named, expected);
    }
}
