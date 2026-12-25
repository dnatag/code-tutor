//! The list of lessons. The agent writes it as a fenced `course` block in an answer, which every
//! agent can do, and the app takes the block out before the learner sees the answer.

use serde::{Deserialize, Serialize};
use ts_rs::TS;
use uuid::Uuid;

/// The id of the first lesson, which starts before the agent has named it.
pub(crate) const FIRST_LESSON: &str = "lesson";
const FENCE: &str = "```";
const LANGUAGE: &str = "course";
const BEFORE_WHY: &str = " | ";
/// Begins a lesson that isn't in the course but could be. Agents that remember an older list use the second one.
const OFFERED: [&str; 2] = ["more:", "left out:"];
const SKIPPED: &str = "SKIPPED:";
const KNOWN: &str = "KNOWN:";
const REFUSED: [&str; 2] = [SKIPPED, KNOWN];
/// How agents say that there is nothing to add.
const NOTHING: [&str; 5] = ["", "nothing", "none", "nothing else", "nothing more"];
/// Begins an idea that the project relies on.
const IDEA: [&str; 2] = ["idea:", "ideas:"];
/// Stands before the numbers of the lessons that one builds on.
const AFTER: &str = "after ";
/// More than any course has, so that a strange number can't fill the memory.
const MOST_NUMBERS: usize = 100;
/// Stands after a finished lesson when an agent is told the course.
pub(crate) const FINISHED: &str = "(finished)";

/// Why something is worth a lesson.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Angle {
    Path,
    Core,
    Risk,
    Lasting,
    Surprise,
    New,
    Asked,
}

impl Angle {
    const ALL: [Self; 7] = [Self::Path, Self::Core, Self::Risk, Self::Lasting, Self::Surprise, Self::New, Self::Asked];

    /// How agents write it. [`crate::prompt`] says what each one means, and `src/course.ts` has the same names.
    fn name(self) -> &'static str {
        match self {
            Self::Path => "Main path",
            Self::Core => "Core",
            Self::Risk => "Risk",
            Self::Lasting => "Hard to change",
            Self::Surprise => "Surprise",
            Self::New => "New to you",
            Self::Asked => "You asked",
        }
    }

    fn named(text: &str) -> Option<Self> {
        let text = text.trim_matches(|character: char| !character.is_alphabetic());
        Self::ALL.into_iter().find(|angle| same(angle.name(), text))
    }
}

/// An idea that the project relies on, such as transactions. The learner says how well they know it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Idea {
    pub name: String,
    /// What the project uses it for. May be empty.
    pub why: String,
}

/// Why the learner took a lesson off the course.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Refusal {
    /// They don't want it.
    Skipped,
    /// They know it already, so other lessons can build on it.
    Known,
}

/// A lesson that isn't in the course. The learner can add it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Offer {
    pub id: String,
    pub title: String,
    pub angle: Option<Angle>,
    /// May be empty.
    pub why: String,
    /// The titles of the lessons that it builds on.
    #[serde(default)]
    pub builds_on: Vec<String>,
    /// Set when the learner has taken it off the course.
    #[serde(default)]
    pub refused: Option<Refusal>,
}

/// A lesson in the course. It has started when there is a conversation with the same id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Planned {
    pub id: String,
    /// Empty until the agent has given the course.
    pub title: String,
    /// Why this is worth a lesson. Empty until the agent has said so.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub why: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle: Option<Angle>,
    /// The titles of the lessons that it builds on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub builds_on: Vec<String>,
    pub done: bool,
    /// Written, or being written, before the learner opened it.
    #[serde(default)]
    pub prepared: bool,
}

/// How far a lesson is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Progress {
    New,
    /// Being written before the learner opened it.
    Writing,
    /// Written, and not opened yet.
    Ready,
    /// The learner has opened it.
    Started,
    Done,
}

/// A lesson, as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Lesson {
    pub id: String,
    /// Empty until the agent has given the course.
    pub title: String,
    /// Why this is worth a lesson. May be empty.
    pub why: String,
    pub angle: Option<Angle>,
    /// The titles of the lessons that it builds on.
    pub builds_on: Vec<String>,
    pub progress: Progress,
}

impl Planned {
    pub fn new(id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            why: String::new(),
            angle: None,
            builds_on: Vec::new(),
            done: false,
            prepared: false,
        }
    }

    /// The lesson as in a `course` block for this course.
    pub fn line(&self, course: &[Planned]) -> String {
        line(&self.title, self.angle, &self.why, &self.builds_on, course)
    }
}

/// What the agent wrote in a `course` block.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Outline {
    pub lessons: Vec<Chosen>,
    /// What else could be a lesson. None when the agent didn't say.
    pub offers: Option<Vec<Chosen>>,
    /// None when the agent didn't say.
    pub ideas: Option<Vec<Idea>>,
}

impl Outline {
    fn has_begun(&self) -> bool {
        !self.lessons.is_empty() || self.offers.is_some() || self.ideas.is_some()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Chosen {
    pub title: String,
    pub angle: Option<Angle>,
    /// May be empty.
    pub why: String,
    /// The numbers of the lessons that it builds on, in the list where it stands.
    pub after: Vec<usize>,
}

impl Chosen {
    /// Reads `title | angle | why | after 1, 2`. Only the title has to be there.
    fn read(line: &str) -> Self {
        let last = line.rsplit_once('|').and_then(|(before, last)| Some((before, numbers_after(last)?)));
        let (line, after) = last.unwrap_or((line, Vec::new()));
        let line = line.trim_end();
        let (mut title, mut why) = title_and_why(line);
        let mut angle = None;
        for (at, _) in bars(line) {
            let (first, rest) = title_and_why(&line[at + 1..]);
            angle = Angle::named(first);
            if angle.is_none() {
                continue;
            }
            // A title may have a bar of its own. When the angle comes last, what is before it is the reason.
            (title, why) = if rest.is_empty() {
                title_and_why(&line[..at])
            } else {
                (without_bold(without_finished(&line[..at])), rest)
            };
            break;
        }
        Self { title: title.to_owned(), angle, why: why.to_owned(), after }
    }

    /// Also reads `The part. Why it can wait.`
    fn read_offer(line: &str) -> Self {
        let read = Self::read(line);
        match read.title.split_once(". ") {
            Some((title, why)) if read.why.is_empty() => Self { title: title.to_owned(), why: why.to_owned(), ..read },
            _ => read,
        }
    }

    /// The titles of the lessons that it builds on. `titles` is the list that its numbers are about.
    fn builds_on(&self, titles: &[String]) -> Vec<String> {
        let named = self.after.iter().filter_map(|number| titles.get(number.checked_sub(1)?));
        named.filter(|title| !same(title, &self.title)).cloned().collect()
    }

    fn into_offer(self, titles: &[String]) -> Offer {
        let builds_on = self.builds_on(titles);
        let Self { title, angle, why, .. } = self;
        Offer { id: Uuid::new_v4().to_string(), title, angle, why, builds_on, refused: None }
    }
}

/// Reads `after 1, 2 and 3`, and also `after lessons 1-3` and `after none`.
fn numbers_after(text: &str) -> Option<Vec<usize>> {
    let (start, numbers) = text.trim().split_at_checked(AFTER.len())?;
    if !start.eq_ignore_ascii_case(AFTER) {
        return None;
    }
    let numbers = numbers.to_lowercase();
    let mut read = Vec::new();
    for word in numbers.split([',', ' ', '.', '#', '，', '、']) {
        if ["", "and", "lesson", "lessons", "none", "nothing"].contains(&word) {
            continue;
        }
        let (first, last) = word.split_once(['-', '–']).unwrap_or((word, word));
        let (first, last): (usize, usize) = (first.parse().ok()?, last.parse().ok()?);
        read.extend((first..=last).take(MOST_NUMBERS));
    }
    Some(read)
}

/// The titles as an agent sees them numbered.
pub(crate) fn titles(course: &[Planned]) -> Vec<String> {
    course.iter().filter(|lesson| !lesson.title.is_empty()).map(|lesson| lesson.title.clone()).collect()
}

impl From<&str> for Offer {
    /// From what older files say about a part that was left out.
    fn from(part: &str) -> Self {
        Chosen::read_offer(part).into_offer(&[])
    }
}

impl From<Planned> for Offer {
    fn from(Planned { id, title, angle, why, builds_on, .. }: Planned) -> Self {
        Self { id, title, angle, why, builds_on, refused: None }
    }
}

fn line(title: &str, angle: Option<Angle>, why: &str, builds_on: &[String], course: &[Planned]) -> String {
    let titles = titles(course);
    let number = |title: &String| titles.iter().position(|other| same(other, title)).map(|at| (at + 1).to_string());
    let numbers = builds_on.iter().filter_map(number).collect::<Vec<_>>().join(", ");
    let after = (!numbers.is_empty()).then(|| format!("{AFTER}{numbers}"));
    let parts = [Some(title), angle.map(Angle::name), Some(why).filter(|why| !why.is_empty()), after.as_deref()];
    parts.into_iter().flatten().collect::<Vec<_>>().join(BEFORE_WHY)
}

/// The heading that the lines of a list stand under.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Below {
    Lessons,
    Offers,
    Ideas,
    Refused,
}

fn is_nothing(part: &str) -> bool {
    NOTHING.iter().any(|nothing| same(part.trim_end_matches(['.', '。']), nothing))
}

/// Separates what the learner reads from what is in a `course` block.
///
/// A block that is still being written is left out of the text, but has no lessons yet. `finished` says that no more
/// text will come.
pub(crate) fn split(text: &str, finished: bool) -> (String, Option<Outline>) {
    let mut lines = text.lines().peekable();
    let mut shown: Vec<&str> = Vec::new();
    while let Some(line) = lines.next() {
        let language = line.trim().strip_prefix(FENCE).map(str::trim);
        // Some agents put the word on the line after the fence.
        let below = language == Some("") && lines.next_if(|next| next.trim() == LANGUAGE).is_some();
        if below || language == Some(LANGUAGE) {
            break;
        }
        shown.push(line);
    }
    let mut outline = Outline::default();
    let mut complete = false;
    let mut below = Below::Lessons;
    let mut has_gap = false;
    while let Some(line) = lines.next() {
        // A blank line also ends the list, so that a forgotten fence can't swallow the lesson.
        let ends = line.trim().is_empty() && outline.has_begun() && !goes_on(lines.clone(), finished);
        if ends || line.trim().starts_with(FENCE) {
            complete = true;
            break;
        }
        // Some agents make a table of it. The row above the rule is its heading.
        if is_rule(line) || lines.peek().is_some_and(|next| is_rule(next)) {
            continue;
        }
        has_gap |= line.trim().is_empty() && outline.has_begun();
        let line = plain(line);
        if line.starts_with("# ") || line.starts_with("##") {
            continue; // A heading inside the list.
        }
        let idea = after_word(&line, &IDEA);
        let part = offered(&line);
        if let Some(refused) = after_word(&line, &REFUSED) {
            // Copied from what the agent was told.
            below = if refused.is_empty() { Below::Refused } else { Below::Lessons };
            continue;
        }
        below = match (idea, part) {
            (Some(""), _) => Below::Ideas,
            (_, Some("")) => Below::Offers,
            (Some(_), _) | (_, Some(_)) => Below::Lessons,
            (None, None) => below,
        };
        if let Some(idea) = idea.or((below == Below::Ideas).then_some(line.as_str())) {
            let (name, why) = title_and_why(idea);
            // The learner's profile has commas between the names.
            let name = name.replace(',', "").trim().to_owned();
            let ideas = outline.ideas.get_or_insert_default();
            if !is_nothing(&name) && !ideas.iter().any(|other| same(&other.name, &name)) {
                ideas.push(Idea { name, why: why.to_owned() });
            }
            continue;
        }
        if let Some(part) = part.or((below == Below::Offers).then_some(line.as_str())) {
            let offers = outline.offers.get_or_insert_default();
            let offer = Chosen::read_offer(part);
            if !is_nothing(part) && !offers.iter().any(|other| same(&other.title, &offer.title)) {
                offers.push(offer);
            }
            continue;
        }
        if below == Below::Refused {
            continue;
        }
        let chosen = Chosen::read(&line);
        if !chosen.title.is_empty() && !outline.lessons.iter().any(|other| same(&other.title, &chosen.title)) {
            outline.lessons.push(chosen);
        }
    }
    // After a blank line, a fence can also belong to code after a list whose own fence was forgotten.
    complete &= finished || !has_gap;
    shown.extend(lines);
    (shown.join("\n"), Some(outline).filter(|outline| complete && outline.has_begun()))
}

/// Whether the list has more after a blank line, and not the lesson. The fence may have been forgotten.
fn goes_on<'a>(after: impl Iterator<Item = &'a str>, finished: bool) -> bool {
    let after: Vec<&str> = after.map(str::trim).filter(|line| !line.is_empty()).collect();
    let Some(next) = after.first() else { return true };
    let next = plain(next);
    if next.starts_with('#') {
        return false;
    }
    if after_word(&next, &[OFFERED, IDEA, REFUSED].concat()).is_some() || !title_and_why(&next).1.is_empty() {
        return true;
    }
    match after.iter().find(|line| line.starts_with(FENCE) || line.starts_with('#')) {
        None => !finished,
        // Code after the list has two fences, so the one that closes the list makes the number odd.
        Some(&FENCE) => after.iter().filter(|line| line.starts_with(FENCE)).count() % 2 == 1,
        Some(_) => false,
    }
}

/// Whether this is the line below the heading of a table.
fn is_rule(line: &str) -> bool {
    line.contains("--") && line.contains('|') && line.chars().all(|character| "|-: ".contains(character))
}

/// A line of the list without what agents like to put around it, such as a number, bold or the edges of a table.
fn plain(line: &str) -> String {
    let mut line = without_number(line.trim().trim_matches('|').trim());
    // The first column of a table may have the numbers.
    if let Some((number, rest)) = line.split_once('|')
        && !number.trim().is_empty()
        && number.trim().chars().all(|character| character.is_ascii_digit())
    {
        line = rest.trim();
    }
    let line = if line.starts_with("**") { line.replacen("**", "", 2) } else { line.to_owned() };
    without_finished(without_number(&line)).to_owned()
}

/// Removes the mark that [`crate::prompt::course_rules`] puts after a finished lesson.
fn without_finished(line: &str) -> &str {
    line.trim_end().strip_suffix(FINISHED).unwrap_or(line).trim()
}

/// The first `|` that isn't part of some code separates them.
fn title_and_why(line: &str) -> (&str, &str) {
    let (title, why) = bars(line).next().map_or((line, ""), |(at, _)| (&line[..at], &line[at + 1..]));
    (without_bold(without_finished(title)), why.trim())
}

fn without_bold(title: &str) -> &str {
    title.strip_prefix("**").and_then(|title| title.strip_suffix("**")).unwrap_or(title)
}

/// Where a line has a `|` that isn't part of some code.
fn bars(line: &str) -> impl Iterator<Item = (usize, char)> {
    let mut in_code = false;
    line.char_indices().filter(move |(_, character)| {
        in_code ^= *character == '`';
        *character == '|' && !in_code
    })
}

/// What is in a line that begins with `MORE:`.
fn offered(line: &str) -> Option<&str> {
    after_word(line, &OFFERED)
}

/// The rest of a line that begins with one of these words.
fn after_word<'a>(line: &'a str, words: &[&str]) -> Option<&'a str> {
    words.iter().find_map(|word| {
        // Agents that write Chinese may use its wide colon.
        let (start, rest) = line.split_at_checked(word.len() - 1)?;
        let rest = rest.strip_prefix(':').or_else(|| rest.strip_prefix('：'))?;
        start.eq_ignore_ascii_case(&word[..word.len() - 1]).then(|| rest.trim())
    })
}

/// The title in a lesson's heading, without its number.
pub(crate) fn title_in(lesson: &str) -> Option<String> {
    let heading = lesson.lines().find_map(|line| line.strip_prefix("# "))?;
    let colon = heading.find(": ").into_iter().chain(heading.find('：')).min();
    let title = match colon.and_then(|at| heading.split_at_checked(at)) {
        Some((number, title)) if number.trim().starts_with("Lesson ") => title.trim_start_matches([':', '：']),
        _ => heading,
    };
    Some(title.replace('`', "").trim().to_owned()).filter(|title| !title.is_empty())
}

/// Removes the `2.` or `-` that agents like to put before a title.
fn without_number(line: &str) -> &str {
    let rest = line.trim_start_matches(|character: char| character.is_ascii_digit());
    let marker = if rest.len() < line.len() { [". ", ") "] } else { ["- ", "* "] };
    marker.iter().find_map(|marker| rest.strip_prefix(marker)).unwrap_or(line).trim()
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Makes a lesson of the course. One that was offered keeps its id, because it may be written already.
fn planned(chosen: Chosen, titles: &[String], offers: &mut Vec<Offer>, has_talk: impl Fn(&str) -> bool) -> Planned {
    let offered = offers.iter().position(|offer| same(&offer.title, &chosen.title)).map(|at| offers.remove(at));
    let id = offered.map_or_else(|| Uuid::new_v4().to_string(), |offer| offer.id);
    let (builds_on, prepared) = (chosen.builds_on(titles), has_talk(&id));
    let Chosen { title, angle, why, .. } = chosen;
    Planned { why, angle, builds_on, prepared, ..Planned::new(id, title) }
}

/// Gives lessons in an answer the titles that they have by now.
pub(crate) fn rename(lessons: &mut [Chosen], renamed: &[(String, String)]) {
    for (old, new) in renamed {
        for lesson in lessons.iter_mut().filter(|lesson| same(&lesson.title, old)) {
            lesson.title.clone_from(new);
        }
    }
}

/// Offers the lessons that an agent left out of the course, because it may have forgotten them.
pub(crate) fn keep_left_out(offers: &mut Vec<Offer>, left_out: Vec<Offer>) {
    for lesson in left_out {
        match offers.iter_mut().find(|offer| same(&offer.title, &lesson.title)) {
            Some(offer) => offer.id = lesson.id, // It may be written already.
            None => offers.insert(0, lesson),
        }
    }
}

/// Takes the lessons out of a list that the learner has taken off the course.
pub(crate) fn leave_refused(lessons: &mut Vec<Chosen>, offers: &[Offer]) {
    let refused = |title: &str| offers.iter().any(|offer| offer.refused.is_some() && same(&offer.title, title));
    lessons.retain(|lesson| !refused(&lesson.title));
}

/// Adds what is new in a list, and leaves everything else as the learner has put it.
pub(crate) fn extend(
    course: &mut Vec<Planned>,
    offers: &mut Vec<Offer>,
    lessons: Vec<Chosen>,
    titles: &[String],
    has_talk: impl Fn(&str) -> bool,
) {
    for chosen in lessons {
        if let Some(unnamed) = course.iter_mut().find(|lesson| lesson.title.is_empty()) {
            (unnamed.title, unnamed.angle, unnamed.why) = (chosen.title, chosen.angle, chosen.why);
        } else if let Some(lesson) = course.iter_mut().find(|lesson| same(&lesson.title, &chosen.title)) {
            if lesson.why.is_empty() {
                (lesson.angle, lesson.why) = (chosen.angle.or(lesson.angle), chosen.why);
            }
        } else {
            course.push(planned(chosen, titles, offers, &has_talk));
        }
    }
}

/// Replaces the course with a new list. Lessons that are still in the list keep their
/// conversation, and lessons that the learner has opened stay even when the agent left them out. Returns the others that it left
/// out. `titles` is the list that the agent's numbers are about.
pub(crate) fn revise(
    course: &mut Vec<Planned>,
    offers: &mut Vec<Offer>,
    lessons: Vec<Chosen>,
    titles: &[String],
    has_talk: impl Fn(&str) -> bool,
) -> Vec<Offer> {
    let mut old: Vec<(usize, Planned)> = std::mem::take(course).into_iter().enumerate().collect();
    for chosen in lessons {
        let known = old.iter().position(|(_, lesson)| same(&lesson.title, &chosen.title));
        let known = known.or_else(|| old.iter().position(|(_, lesson)| lesson.title.is_empty()));
        course.push(match known {
            Some(at) => {
                let old = old.remove(at).1;
                let builds_on = chosen.builds_on(titles);
                let Chosen { title, angle, why, .. } = chosen;
                let why = if why.is_empty() { old.why } else { why };
                let builds_on = if builds_on.is_empty() { old.builds_on } else { builds_on };
                Planned { title, why, angle: angle.or(old.angle), builds_on, ..old }
            }
            None => planned(chosen, titles, offers, &has_talk),
        });
    }
    let mut left_out = Vec::new();
    for (at, lesson) in old {
        if lesson.done || (has_talk(&lesson.id) && !lesson.prepared) {
            course.insert(at.min(course.len()), lesson);
        } else {
            left_out.push(lesson.into());
        }
    }
    left_out
}

/// What a session is told about the course, to know when it has to hear about it again.
pub(crate) fn told(course: &[Planned], offers: &[Offer]) -> Vec<String> {
    let named = course.iter().filter(|lesson| !lesson.title.is_empty());
    named.map(|lesson| lesson.line(course)).chain(offers.iter().map(|offer| offer.line(course))).collect()
}

impl Offer {
    /// The offer as an agent is told about it.
    pub(crate) fn line(&self, course: &[Planned]) -> String {
        let word = match self.refused {
            None => "MORE:",
            Some(Refusal::Skipped) => SKIPPED,
            Some(Refusal::Known) => KNOWN,
        };
        format!("{word} {}", line(&self.title, self.angle, &self.why, &self.builds_on, course))
    }
}

/// Takes over what an agent offers. `whole` says that this is everything it would offer now, and not some more. What the
/// learner refused stays refused, and what is in the course isn't offered. `titles` is the list that the agent's numbers
/// are about.
pub(crate) fn offer(
    offers: &mut Vec<Offer>,
    course: &[Planned],
    titles: &[String],
    new: Option<Vec<Chosen>>,
    whole: bool,
) {
    let Some(new) = new else {
        offers.retain(|offer| !course.iter().any(|lesson| same(&lesson.title, &offer.title)));
        return;
    };
    let mut old = std::mem::take(offers);
    for chosen in new {
        let known = old.iter().position(|offer| same(&offer.title, &chosen.title));
        let known = known.map(|at| old.remove(at));
        offers.push(known.unwrap_or_else(|| chosen.into_offer(titles)));
    }
    offers.extend(old.into_iter().filter(|offer| offer.refused.is_some() || !whole));
    offers.retain(|offer| !course.iter().any(|lesson| same(&lesson.title, &offer.title)));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split_all(text: &str) -> (String, Option<Outline>) {
        split(text, true)
    }

    fn chosen(lessons: &[(&str, &str)]) -> Vec<Chosen> {
        lessons
            .iter()
            .map(|(title, why)| Chosen { title: (*title).into(), angle: None, why: (*why).into(), after: vec![] })
            .collect()
    }

    fn list(titles: &[&str]) -> Option<Outline> {
        let lessons = titles.iter().map(|title| (*title, "")).collect::<Vec<_>>();
        Some(Outline { lessons: chosen(&lessons), ..Outline::default() })
    }

    #[test]
    fn takes_the_course_out_of_an_answer() {
        let (text, outline) = split_all("Hello.\n```course\n1. What is it?\n- 3 ways in\n3 ways in\n```\n# Lesson 1");
        assert_eq!(text, "Hello.\n# Lesson 1");
        assert_eq!(outline, list(&["What is it?", "3 ways in"]));
        assert_eq!(split_all("```rust\nfn main() {}\n```"), ("```rust\nfn main() {}\n```".into(), None));
    }

    #[test]
    fn reads_a_chinese_course() {
        let (_, outline) = split_all(
            "```course\n1. 记一笔账会经过哪里？ | Main path | 它带你认识每个部分。\n2. 数据存在哪里？ | Risk | 清空浏览器，账就没了。 | after 1\n\n\
             MORE: 为什么用“分”记账？ | Surprise | 小数会算错。\nIDEA: 浏览器存储 | 账目保存在这里。\n```\n# Lesson 1: 记一笔账会经过哪里？",
        );
        let outline = outline.unwrap();
        let read: Vec<_> = outline.lessons.iter().map(|one| (&*one.title, one.angle, &*one.after)).collect();
        assert_eq!(
            read,
            [("记一笔账会经过哪里？", Some(Angle::Path), &[][..]), ("数据存在哪里？", Some(Angle::Risk), &[1])]
        );
        assert_eq!(outline.offers.unwrap()[0].title, "为什么用“分”记账？");
        assert_eq!(outline.ideas.unwrap()[0].name, "浏览器存储");
        assert_eq!(title_in("# Lesson 2: 数据存在哪里？").unwrap(), "数据存在哪里？");
        assert_eq!(title_in("# Lesson 2：为什么写 a: b？").unwrap(), "为什么写 a: b？");
    }

    #[test]
    fn finds_a_course_named_below_its_fence() {
        let (text, outline) = split_all("```\ncourse\nWhat is it?\n```\n\n# Lesson 1");
        assert_eq!((text.as_str(), outline), ("\n# Lesson 1", list(&["What is it?"])));
        assert_eq!(split_all("```\nof course\n```"), ("```\nof course\n```".into(), None));
    }

    #[test]
    fn finds_the_reasons_and_what_is_left_out() {
        let text = "```course\n1. Who may write? | A mistake there loses data.\nWho calls it?\n\nLEFT OUT: The colours. Nothing \
                    depends on them.\n- Left out: Old imports\n```\nDone";
        let (text, outline) = split_all(text);
        let outline = outline.unwrap();
        assert_eq!(text, "Done");
        assert_eq!(
            outline.lessons,
            chosen(&[("Who may write?", "A mistake there loses data."), ("Who calls it?", "")])
        );
        assert_eq!(
            outline.offers.unwrap(),
            chosen(&[("The colours", "Nothing depends on them."), ("Old imports", "")])
        );
        let nothing = split_all("```course\nOne\nLEFT OUT: nothing.\n```").1.unwrap();
        assert_eq!(nothing.offers, Some(Vec::new()));
    }

    #[test]
    fn reads_a_list_that_an_agent_has_decorated() {
        let expected = Outline {
            lessons: chosen(&[("What does `a | b` do?", "All of it."), ("Who calls it?", "Money.")]),
            offers: Some(chosen(&[("The README", "It is short.")])),
            ideas: None,
        };
        for text in [
            "What does `a | b` do?|All of it.\nWho calls it? |Money.\nLEFT OUT: The README. It is short.",
            "What does `a | b` do? | All of it.\n\nWho calls it? | Money.\n\nLEFT OUT: The README. It is short.\n",
            "1. **What does `a | b` do?** | All of it.\n**2. Who calls it?** | Money.\n**LEFT OUT:** The README. It is short.",
            "| Lesson | Why |\n| --- | :-- |\n| What does `a | b` do? | All of it. |\n| Who calls it? | Money. |\n\n\
             LEFT OUT: The README. It is short.",
            "| # | Lesson | Why |\n| - | --- | --- |\n| 1 | What does `a | b` do? | All of it. |\n\
             | 2 | Who calls it? | Money. |\n\nLEFT OUT: The README. It is short.",
            "What does `a | b` do? | All of it. (finished)\nWho calls it? (finished) | Money.\n\
             LEFT OUT: The README. It is short.",
        ] {
            assert_eq!(
                split_all(&format!("```course\n{text}\n```\nDone")),
                ("Done".into(), Some(expected.clone())),
                "{text}"
            );
        }
        let blank = split_all("```course\nOne\n\nTwo\n```\nDone\n```rust\nfn a() {}\n```");
        assert_eq!(blank, ("Done\n```rust\nfn a() {}\n```".into(), list(&["One", "Two"])));
        assert_eq!(split_all("```course\nOne\nLEFT OUT: None.\n```").1.unwrap().offers, Some(Vec::new()));
        assert_eq!(split_all("```course\nWhat does `**kwargs` do?\n```").1, self::list(&["What does `**kwargs` do?"]));
    }

    #[test]
    fn a_list_that_is_being_written_changes_nothing_until_it_is_complete() {
        for list in ["One | why\n\nTwo | why\n\nLEFT OUT: The README.\n", "One\n\nTwo\n\nThree\n"] {
            let text = format!("Hello.\n```course\n{list}");
            for (end, _) in text.char_indices().skip("Hello.\n```course\n".len()) {
                assert_eq!(split(&text[..end], false), ("Hello.".into(), None), "{}", &text[..end]);
            }
        }
    }

    #[test]
    fn a_forgotten_fence_leaves_the_answer_whole() {
        for answer in [
            "# Lesson 1: What does `a | b` do?\n\nIt adds.",
            "It is `a || b` now.",
            "I changed it. Output:\n\n```\ntotal = 42\n```\n\nGo on?",
        ] {
            let text = format!("```course\nOne\n\n{answer}");
            assert_eq!(split_all(&text), (answer.into(), list(&["One"])));
        }
    }

    #[test]
    fn finds_what_is_left_out_below_its_heading() {
        let outline =
            split_all("```course\nOne\n\n**LEFT OUT:**\n- The page. It is small.\n- Settings\n```").1.unwrap();
        assert_eq!(outline.lessons, chosen(&[("One", "")]));
        assert_eq!(outline.offers.unwrap(), chosen(&[("The page", "It is small."), ("Settings", "")]));
    }

    #[test]
    fn finds_the_title_of_a_lesson() {
        assert_eq!(title_in("Hello.\n# Lesson 1: What does `add` do?\n\nIt adds.").unwrap(), "What does add do?");
        assert_eq!(title_in("# Money: who pays?").unwrap(), "Money: who pays?");
        assert_eq!(title_in("No heading"), None);
    }

    #[test]
    fn an_unfinished_course_is_hidden_but_never_the_lesson_after_it() {
        assert_eq!(split_all("Hello.\n```course\nWhat is"), ("Hello.".into(), None));
        assert_eq!(split("```course\nOne\n\n", false), (String::new(), None), "more may come after a blank line");
        let code = "# Lesson 1\n```\nsome code\n```";
        assert_eq!(split_all(&format!("```course\nOne\n\n{code}")), (code.into(), list(&["One"])));
        assert_eq!(split_all("```course\n\nOne\n\n# Lesson 1"), ("# Lesson 1".into(), list(&["One"])));
    }

    #[test]
    fn a_new_list_keeps_the_lessons_that_have_started() {
        let mut course = vec![Planned::new(FIRST_LESSON, "")];
        let started = |id: &str| id == FIRST_LESSON;
        revise(&mut course, &mut vec![], chosen(&[("One", "first"), ("Two", "second"), ("Three", "")]), &[], started);
        assert_eq!(course[0], Planned { why: "first".into(), ..Planned::new(FIRST_LESSON, "One") });
        let two = course[1].id.clone();

        revise(&mut course, &mut vec![], chosen(&[("Extra", ""), ("two", "")]), &[], started);
        assert_eq!(
            told(&course, &[]),
            ["One | first", "Extra", "two | second"],
            "a reason stays until there is a new one"
        );
        assert_eq!(told(&course, &["The README".into()]).last().unwrap(), "MORE: The README");
        assert_eq!((course[0].id.as_str(), &course[2].id), (FIRST_LESSON, &two));
    }

    #[test]
    fn finds_the_angle_of_each_lesson() {
        let text = "```course\nWho may write? | Risk | It | loses data.\nWho calls it? | **main path**\nMORE: What is a \
                    lifetime? | New to you | It is everywhere.\nMORE: The page | It is small.\n```";
        let outline = split_all(text).1.unwrap();
        let angles: Vec<_> = outline.lessons.iter().map(|one| (one.angle, one.why.as_str())).collect();
        assert_eq!(angles, [(Some(Angle::Risk), "It | loses data."), (Some(Angle::Path), "")]);
        let offers: Vec<_> = outline.offers.iter().flatten().map(|one| (one.angle, one.why.as_str())).collect();
        assert_eq!(offers, [(Some(Angle::New), "It is everywhere."), (None, "It is small.")]);
        let offer = Offer { refused: Some(Refusal::Skipped), ..outline.offers.unwrap().remove(0).into_offer(&[]) };
        assert_eq!(offer.line(&[]), "SKIPPED: What is a lifetime? | New to you | It is everywhere.");
    }

    #[test]
    fn reads_untidy_angles_numbers_and_ideas() {
        let read = |line: &str| {
            let Chosen { title, angle, why, after } = Chosen::read(line);
            (title, angle, why, after)
        };
        let expected =
            |after: &[usize]| ("What does a | b do?".into(), Some(Angle::Risk), "Money.".into(), after.to_vec());
        assert_eq!(read("What does a | b do? | Risk | Money."), expected(&[]));
        for (text, after) in [("lesson 1", &[1][..]), ("#1", &[1]), ("Lessons 1-2 and 4", &[1, 2, 4]), ("none", &[])] {
            assert_eq!(read(&format!("What does a | b do? | Risk | Money. | after {text}")), expected(after), "{text}");
        }
        assert_eq!(read("Who pays? | Money. | Core"), ("Who pays?".into(), Some(Angle::Core), "Money.".into(), vec![]));

        let text = "```course\nOne | why\n\nIDEAS:\n- Mutexes | One at a time.\n- Locks\n\nMORE: Nothing else.\n```";
        let outline = split_all(text).1.unwrap();
        assert_eq!((outline.lessons.len(), outline.offers), (1, Some(vec![])));
        let names: Vec<_> = outline.ideas.unwrap().into_iter().map(|idea| idea.name).collect();
        assert_eq!(names, ["Mutexes", "Locks"]);
        assert_eq!(split_all("```course\nOne\nIDEA: nothing\n```").1.unwrap().ideas, Some(vec![]));

        let text = "```course\nOne\nSKIPPED: Two | x\nThree\n\nKNOWN:\nFour\n```\nDone";
        assert_eq!(split_all(text), ("Done".into(), list(&["One", "Three"])));

        let text = "```course\n## Lessons\nOne\n**IDEA:** **Locks** | x\n**MORE:** **Two** | y\nMORE: two\n```";
        let outline = split_all(text).1.unwrap();
        assert_eq!((outline.lessons, outline.offers), (chosen(&[("One", "")]), Some(chosen(&[("Two", "y")]))));
        assert_eq!(outline.ideas.unwrap()[0].name, "Locks");
    }

    #[test]
    fn waits_for_the_end_when_a_fence_may_be_missing() {
        let text = "```course\nOne\nTwo\n\nI added it. It prints:\n\n```\n42\n```\n";
        let lessons = |outline: Option<Outline>| outline.map(|outline| outline.lessons.len());
        assert_eq!(lessons(split(&text[..text.len() - 8], false).1), None);
        assert_eq!(lessons(split_all(text).1), Some(2));
    }

    #[test]
    fn a_late_list_only_adds_what_is_new() {
        let mut course = vec![Planned::new("b", "Two"), Planned::new("a", "One")];
        let refused = Offer { refused: Some(Refusal::Skipped), ..Offer::from("Three") };
        let mut offers = vec![refused, "Four".into()];
        let four = offers[1].id.clone();
        let mut late = chosen(&[("One", ""), ("Two", ""), ("Three", ""), ("Four", "Money.")]);
        leave_refused(&mut late, &offers);
        extend(&mut course, &mut offers, late, &[], |id| id == four);
        assert_eq!(titles(&course), ["Two", "One", "Four"]);
        assert_eq!((&course[2].id, course[2].prepared, offers.len()), (&four, true, 1));
    }

    #[test]
    fn an_answer_may_only_offer_lessons() {
        let (text, outline) = split_all("```course\nMORE: Who pays?\n```\nDone");
        assert_eq!((text.as_str(), outline.unwrap().offers), ("Done", Some(chosen(&[("Who pays?", "")]))));
    }

    #[test]
    fn finds_the_ideas_and_what_a_lesson_builds_on() {
        let text = "```course\nOne\nTwo | Core | It | all. | after 1\nThree | Risk | Money. | After 1 and 2, 3, 9.\n\n\
                    MORE: Four | after 2\nMORE: Five | They come | after lunch\n\n**IDEA:** Locks, mutexes | One at a time.\n\
                    IDEA: locks mutexes\n```\nDone";
        let (text, outline) = split_all(text);
        let outline = outline.unwrap();
        assert_eq!(text, "Done");
        assert_eq!(outline.ideas.unwrap(), [Idea { name: "Locks mutexes".into(), why: "One at a time.".into() }]);
        let mut course = Vec::new();
        let titles_given: Vec<_> = outline.lessons.iter().map(|lesson| lesson.title.clone()).collect();
        revise(&mut course, &mut vec![], outline.lessons, &titles_given, |_| false);
        let mut offers = Vec::new();
        let all = titles(&course);
        offer(&mut offers, &course, &all, outline.offers, true);
        keep_left_out(&mut offers, vec!["four".into()]);
        course.swap(0, 1);
        assert_eq!(
            told(&course, &offers),
            [
                "Two | Core | It | all. | after 2",
                "One",
                "Three | Risk | Money. | after 2, 1",
                "MORE: Four | after 1",
                "MORE: Five | They come | after lunch"
            ]
        );
    }

    #[test]
    fn what_was_refused_stays_refused() {
        let course = [Planned::new("1", "One")];
        let mut offers: Vec<Offer> =
            vec!["Two".into(), Offer { refused: Some(Refusal::Known), ..Offer::from("Three") }];
        let titles =
            |offers: &[Offer]| offers.iter().map(|one| (one.title.clone(), one.refused.is_some())).collect::<Vec<_>>();
        offer(&mut offers, &course, &[], Some(chosen(&[("three", ""), ("one", ""), ("Four", "")])), false);
        assert_eq!(titles(&offers), [("Three".into(), true), ("Four".into(), false), ("Two".into(), false)]);
        offer(&mut offers, &course, &[], Some(vec![]), true);
        assert_eq!(titles(&offers), [("Three".into(), true)]);
    }
}
