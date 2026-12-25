//! What the learner knows, and what they want from one project.
//!
//! What they know is kept beside the course notes, because it holds for every project. It is plain text, so that the
//! skill can read it without this app, and so can the learner.

use std::fmt;
use std::io::ErrorKind;
use std::path::Path;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::Action;
use crate::{Error, Result};

const FILE: &str = "background.txt";
const MAX_CHARACTERS: usize = 10_000;
pub(crate) const UNKNOWN: &str =
    "They haven't said what they know. Don't ask, and don't assume a language: compare with everyday things.";

/// How well the learner knows something.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Level {
    Well,
    Bit,
    New,
}

impl Level {
    const ALL: [Self; 3] = [Self::Well, Self::Bit, Self::New];

    /// How a line with everything at this level begins. `skill/SKILL.md` says what each one means for a lesson.
    fn label(self) -> &'static str {
        match self {
            Self::Well => "Knows well:",
            Self::Bit => "Knows a bit:",
            Self::New => "New to them:",
        }
    }
}

/// A language, a tool or an idea.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Skill {
    pub name: String,
    pub level: Level,
}

/// What the learner knows, in every project.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Profile {
    pub skills: Vec<Skill>,
    /// Anything else, in their own words.
    pub about: String,
}

/// How the learner stands to one project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Familiarity {
    /// They have never worked on it.
    New,
    /// They decide what is built, and agents write it.
    Steers,
    /// They know some of the code.
    Parts,
}

/// What a course is for. It belongs to one project.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Aim {
    pub familiarity: Option<Familiarity>,
    /// What they want from the course, in their own words.
    pub goal: String,
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

impl Profile {
    /// Reads what [`fmt::Display`] writes, and takes any other text as it is.
    pub fn parse(text: &str) -> Self {
        let mut profile = Self::default();
        let mut about = Vec::new();
        for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
            let known = Level::ALL.into_iter().find_map(|level| Some((level, line.strip_prefix(level.label())?)));
            match known {
                Some((level, names)) => profile.add(names, level),
                None => about.push(line),
            }
        }
        profile.about = about.join("\n");
        profile
    }

    /// Adds what is between the commas. The first level of a name counts.
    fn add(&mut self, names: &str, level: Level) {
        for name in names.split(',').map(one_line).filter(|name| !name.is_empty()) {
            if !self.skills.iter().any(|skill| same(&skill.name, &name)) {
                self.skills.push(Skill { name, level });
            }
        }
    }

    /// The same profile as it will be read back.
    fn tidy(&self) -> Self {
        let mut tidy =
            Self { skills: Vec::new(), about: self.about.lines().map(one_line).collect::<Vec<_>>().join("\n") };
        for skill in &self.skills {
            tidy.add(&skill.name, skill.level);
        }
        Self::parse(&tidy.to_string())
    }
}

impl fmt::Display for Profile {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut lines = Vec::new();
        for level in Level::ALL {
            let names = self.skills.iter().filter(|skill| skill.level == level).map(|skill| skill.name.as_str());
            let names = names.collect::<Vec<_>>().join(", ");
            if !names.is_empty() {
                lines.push(format!("{} {names}", level.label()));
            }
        }
        lines.extend(Some(self.about.clone()).filter(|about| !about.is_empty()));
        formatter.write_str(&lines.join("\n"))
    }
}

/// What an agent is told about the learner. Empty when they have said nothing.
pub(crate) fn learner(profile: &Profile, aim: &Aim) -> String {
    let familiarity = aim.familiarity.map(|familiarity| {
        match familiarity {
            Familiarity::New => "They have never worked on this project.",
            Familiarity::Steers => {
                "They decide what is built in this project, and agents write the code. So they know what it is for and \
                 its large parts, but not how the code works."
            }
            Familiarity::Parts => "They know some of this project's code already, but not all of it.",
        }
        .to_owned()
    });
    let goal = Some(one_line(&aim.goal)).filter(|goal| !goal.is_empty());
    let goal = goal.map(|goal| format!("What they want from this course: {goal}"));
    let known = Some(profile.to_string()).filter(|known| !known.is_empty());
    let unknown = (known.is_none() && (familiarity.is_some() || goal.is_some())).then(|| UNKNOWN.to_owned());
    [known.or(unknown), familiarity, goal].into_iter().flatten().collect::<Vec<_>>().join("\n")
}

pub(crate) async fn read(notes: &Path) -> Result<Profile> {
    match tokio::fs::read_to_string(notes.join(FILE)).await {
        Ok(text) => Ok(Profile::parse(&text.chars().take(MAX_CHARACTERS).collect::<String>())),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Profile::default()),
        Err(error) => Err(Error::io(Action::ReadProfile)(error)),
    }
}

/// Saves the profile and returns it as it will be read back.
pub(crate) async fn write(notes: &Path, profile: &Profile) -> Result<Profile> {
    let profile = profile.tidy();
    let text = profile.to_string();
    if text.chars().count() > MAX_CHARACTERS {
        return Err(Error::ProfileTooLong(MAX_CHARACTERS));
    }
    let action = Action::SaveProfile;
    tokio::fs::create_dir_all(notes).await.map_err(Error::io(action))?;
    tokio::fs::write(notes.join(FILE), text).await.map_err(Error::io(action))?;
    Ok(profile)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skill(name: &str, level: Level) -> Skill {
        Skill { name: name.to_owned(), level }
    }

    #[test]
    fn text_from_before_the_levels_stays_as_it_is() {
        let profile = Profile::parse("Python, some SQL");
        assert_eq!(profile, Profile { skills: vec![], about: "Python, some SQL".to_owned() });
        assert_eq!(profile.to_string(), "Python, some SQL");
    }

    #[tokio::test]
    async fn is_read_back_as_it_was_saved() {
        let folder = tempfile::tempdir().unwrap();
        let notes = folder.path().join("notes");
        assert_eq!(read(&notes).await.unwrap(), Profile::default());
        let skills = vec![skill(" Rust ", Level::New), skill("Java, Go", Level::Well), skill("java", Level::New)];
        let saved =
            write(&notes, &Profile { skills, about: " I design.\n\nAgents  write. ".to_owned() }).await.unwrap();
        assert_eq!(saved.to_string(), "Knows well: Java, Go\nNew to them: Rust\nI design.\nAgents write.");
        assert_eq!(read(&notes).await.unwrap(), saved);
    }

    #[tokio::test]
    async fn a_profile_that_is_too_long_changes_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let before = write(folder.path(), &Profile::parse("Python")).await.unwrap();
        let long = write(folder.path(), &Profile::parse(&"x".repeat(MAX_CHARACTERS + 1))).await;
        assert!(matches!(long, Err(Error::ProfileTooLong(MAX_CHARACTERS))));
        assert_eq!(read(folder.path()).await.unwrap(), before);
    }

    #[test]
    fn an_agent_hears_what_the_course_is_for() {
        assert_eq!(learner(&Profile::default(), &Aim::default()), "");
        let steers = Aim { familiarity: Some(Familiarity::Steers), ..Aim::default() };
        assert!(learner(&Profile::default(), &steers).starts_with(UNKNOWN));
        let aim = Aim { familiarity: Some(Familiarity::Steers), goal: "Decide what\nto build".to_owned() };
        let told = learner(&Profile::parse("Python"), &aim);
        assert!(told.starts_with("Python\nThey decide what is built"), "{told}");
        assert!(told.ends_with("What they want from this course: Decide what to build"), "{told}");
    }
}
