//! What the code behind a lesson was like when the lesson was written or checked. Agents change code all day, so a
//! lesson that was right can become wrong. This says which of its links lead to changed code, without asking a model.
//!
//! It keeps a short hash of each line and not the text, so that no copy of the code lies in the saved lessons.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use similar::{Algorithm, DiffTag, capture_diff_slices_deadline};
use ts_rs::TS;

use crate::Project;
use crate::change::{links_of, split_link};
use crate::project::MAX_BYTES;

/// Characters for each line in [`Seen::files`].
const HASH: usize = 8;
/// After this a comparison is only rough, and more lines count as changed.
const LIMIT: Duration = Duration::from_millis(200);
/// How many lines a link to a single line can stand for.
const MAX_BLOCK: usize = 60;

/// The code that a lesson links to, as it was.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Seen {
    /// The hashes of all lines, one after the other, by path.
    files: BTreeMap<String, String>,
    /// The lines that each link of the lesson is about.
    links: BTreeMap<String, Place>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Place {
    path: String,
    /// Counted from 0, without the end. Empty for a link to a whole file.
    start: usize,
    end: usize,
}

/// What has happened to the code behind a lesson since it was written or checked.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Since {
    /// Links to code that has changed. They lead to where it was, or as near as possible.
    pub changed: Vec<String>,
    /// Links to files that are gone.
    pub gone: Vec<String>,
    /// Files that changed only in places that the lesson has no link to.
    pub elsewhere: Vec<String>,
}

impl Since {
    /// Whether the lesson may be wrong now.
    pub(crate) fn is_outdated(&self) -> bool {
        !self.changed.is_empty() || !self.gone.is_empty()
    }
}

impl Seen {
    /// Looks at the code that a text links to. What can't be found now is taken from `earlier`, so that a file that is
    /// gone isn't forgotten.
    pub(crate) fn now(project: &Project, text: &str, earlier: Option<&Self>) -> Self {
        let mut seen = Self::default();
        let mut texts = BTreeMap::new();
        for link in links_of(text) {
            let path = project.path_in_change(split_link(link).0);
            let lines = texts.entry(path.clone()).or_insert_with(|| read(project, &path));
            if let Some(lines) = lines {
                let Some((start, end)) = lines_in(link, lines) else { continue };
                seen.files.entry(path.clone()).or_insert_with(|| lines.iter().map(|line| hash(line)).collect());
                seen.links.insert(link.to_owned(), Place { path, start, end });
            } else if let Some((earlier, place)) = earlier.and_then(|it| Some((it, it.links.get(link)?)))
                && let Some(file) = earlier.files.get(&place.path)
            {
                seen.files.insert(place.path.clone(), file.clone());
                seen.links.insert(link.to_owned(), place.clone());
            }
        }
        seen
    }

    /// Adds what a later version of the text links to, and forgets the rest.
    pub(crate) fn with_links_of(self, project: &Project, text: &str) -> Self {
        let mut now = Self::now(project, text, Some(&self));
        // What was there before counts as it was then, because that is what was checked.
        for (path, file) in self.files {
            now.files.entry(path).and_modify(|own| *own = file);
        }
        for (link, place) in self.links {
            now.links.entry(link).and_modify(|own| *own = place);
        }
        now
    }

    /// Compares with the code as it is now. Also returns the text with links that follow lines that only moved.
    pub(crate) fn compare(&self, project: &Project, text: &str) -> (String, Since) {
        let mut since = Since::default();
        let mut now = BTreeMap::new();
        for (path, old) in &self.files {
            let new = read(project, path).map(|lines| lines.iter().map(|line| hash(line)).collect::<String>());
            now.insert(path.as_str(), new.map(|new| Moves::between(old, &new)));
        }
        let mut changed_files = Vec::new();
        let text = map_links(text, |link| {
            let place = self.links.get(link)?;
            let Some(moves) = now.get(place.path.as_str())? else {
                since.gone.push(link.to_owned());
                return None;
            };
            let (start, same) = moves.follow(place)?;
            let link_now = with_line(link, start + 1);
            if !same {
                changed_files.push(place.path.as_str());
                since.changed.push(link_now.clone());
            }
            Some(link_now)
        });
        for links in [&mut since.changed, &mut since.gone] {
            links.sort();
            links.dedup();
        }
        let differs = now.iter().filter(|(_, moves)| moves.as_ref().is_some_and(|moves| !moves.same));
        since.elsewhere =
            differs.map(|(path, _)| *path).filter(|path| !changed_files.contains(path)).map(str::to_owned).collect();
        (text, since)
    }
}

/// Where the lines of a file are in its new version.
struct Moves {
    /// Whether nothing has changed at all.
    same: bool,
    /// For each old line its new number, or the nearest one when it is gone.
    lines: Vec<(usize, bool)>,
}

impl Moves {
    fn between(old: &str, new: &str) -> Self {
        let (old_lines, new_lines) = (hashes(old), hashes(new));
        if old == new {
            return Self { same: true, lines: (0..old_lines.len()).map(|at| (at, true)).collect() };
        }
        let deadline = Instant::now().checked_add(LIMIT);
        let mut lines = Vec::with_capacity(old_lines.len());
        for part in capture_diff_slices_deadline(Algorithm::Myers, &old_lines, &new_lines, deadline) {
            let now = part.new_range();
            let same = part.tag() == DiffTag::Equal;
            let last = new_lines.len().saturating_sub(1);
            lines.extend(part.old_range().enumerate().map(|(at, _)| {
                (
                    if same { now.start + at } else { (now.start + at).min(now.end.max(now.start + 1) - 1).min(last) },
                    same,
                )
            }));
        }
        Self { same: false, lines }
    }

    /// The first line of a place now, and whether all of its lines are the same and still stand together.
    fn follow(&self, place: &Place) -> Option<(usize, bool)> {
        let lines = self.lines.get(place.start..place.end).filter(|lines| !lines.is_empty())?;
        let first = lines[0].0;
        let same = lines.iter().enumerate().all(|(at, (now, same))| *same && *now == first + at);
        Some((first, same))
    }
}

/// None for anything that isn't a text file of the project.
fn read(project: &Project, path: &str) -> Option<Vec<String>> {
    let file = project.locate(path).ok()?;
    let info = std::fs::metadata(&file).ok()?;
    if !info.is_file() || info.len() > MAX_BYTES {
        return None;
    }
    let bytes = std::fs::read(file).ok()?;
    Some(String::from_utf8_lossy(&bytes).lines().map(|line| line.trim_end().to_owned()).collect())
}

/// FNV-1a, which gives the same result with every version of Rust, unlike the hasher of the standard library.
fn hash(line: &str) -> String {
    let long = line
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3));
    format!("{:08x}", (long >> 32) ^ (long & 0xffff_ffff))
}

fn hashes(file: &str) -> Vec<&[u8]> {
    file.as_bytes().chunks(HASH).collect()
}

/// The lines that a link is about, counted from 0. A link to one line is about the block that begins there, such as a
/// function, because the lesson says what it does and not only what it is called. None when there is no such line.
fn lines_in(link: &str, lines: &[String]) -> Option<(usize, usize)> {
    let (path, Some(first)) = split_link(link) else { return Some((0, 0)) };
    let start = first.parse::<usize>().ok()?.checked_sub(1).filter(|start| *start < lines.len())?;
    let last = link[path.len()..].rsplit_once('-').and_then(|(_, last)| last.trim_start_matches('L').parse().ok());
    let end = last.map_or_else(|| end_of_block(lines, start), |last: usize| last.clamp(start + 1, lines.len()));
    Some((start, end))
}

/// Where the block that begins with a line ends, by the indentation of the lines after it.
fn end_of_block(lines: &[String], start: usize) -> usize {
    let depth = |line: &str| line.len() - line.trim_start().len();
    let mut end = start + 1;
    for (at, line) in lines.iter().enumerate().skip(start + 1).take(MAX_BLOCK - 1) {
        if line.is_empty() {
            continue; // It belongs to the block only if more of the block follows.
        }
        if depth(line) <= depth(&lines[start]) {
            let text = line.trim_start();
            if !text.starts_with(['}', ')', ']', '{']) {
                break;
            }
            end = at + 1;
            // Such as `) -> Sum {` or `} else {`, after which it goes on.
            if !text.ends_with(['{', '(', '[', ':']) {
                break;
            }
        }
        end = at + 1;
    }
    end
}

/// The same link with another first line. A range keeps its length.
fn with_line(link: &str, line: usize) -> String {
    let (path, first) = split_link(link);
    let Some(first) = first.and_then(|first| first.parse::<usize>().ok()).filter(|first| *first != line) else {
        return link.to_owned();
    };
    let last = link[path.len()..].rsplit_once('-').and_then(|(_, last)| last.trim_start_matches('L').parse().ok());
    let mark = if link[path.len()..].starts_with('#') { "L" } else { "" };
    let sign = if mark.is_empty() { ':' } else { '#' };
    match last {
        Some(last) => format!("{path}{sign}{mark}{line}-{mark}{}", line + usize::saturating_sub(last, first)),
        None => format!("{path}{sign}{mark}{line}"),
    }
}

/// Puts other targets into the links of a text, in one go, because a new target can be the old one of another link.
fn map_links(text: &str, mut change: impl FnMut(&str) -> Option<String>) -> String {
    // They are parts of the text, so their addresses say where they stand.
    let place = |link: &str| link.as_ptr() as usize - text.as_ptr() as usize;
    let mut links: Vec<(usize, &str)> = links_of(text).map(|link| (place(link), link)).collect();
    links.sort_unstable();
    let mut mapped = String::with_capacity(text.len());
    let mut done = 0;
    for (at, link) in links {
        if at < done {
            continue;
        }
        mapped.push_str(&text[done..at]);
        match change(link) {
            Some(new) => {
                rename(&mut mapped, link, &new);
                mapped.push_str(&new);
            }
            None => mapped.push_str(link),
        }
        done = at + link.len();
    }
    mapped.push_str(&text[done..]);
    mapped
}

/// Corrects the line in the words of a link, such as `[a.rs:3](`, which the text ends with.
fn rename(text: &mut String, old: &str, new: &str) {
    let Some(words) = text.strip_suffix("](").map(|words| words.trim_end_matches('`').len()) else { return };
    let lines = |link: &str| link[split_link(link).0.len()..].replace("#L", ":").replace("-L", "-");
    let first = |link: &str| split_link(link).1.map(|line| format!(":{line}")).unwrap_or_default();
    let names = [(lines(old), lines(new)), (first(old), first(new))];
    if let Some((old, new)) = names.iter().find(|(old, _)| !old.is_empty() && text[..words].ends_with(old.as_str())) {
        text.replace_range(words - old.len()..words, new);
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    const CODE: &str = "use std::fs;\n\nfn add(\n    a: u8,\n) -> u8 {\n    a + 1\n}\n\nfn other() {\n    add(2)\n}\n";
    const LESSON: &str = "It adds [a.rs:3](a.rs:3), then [ends](a.rs#L9-L11).\n  click A \"a.rs:3\"";

    fn project(code: &str) -> (tempfile::TempDir, Project) {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("a.rs"), code).unwrap();
        let project = Project::open(folder.path()).unwrap();
        (folder, project)
    }

    /// What a lesson about [`CODE`] says after the file has changed.
    fn after(code: &str) -> (String, Since) {
        let (folder, project) = project(CODE);
        let seen = Seen::now(&project, LESSON, None);
        fs::write(folder.path().join("a.rs"), code).unwrap();
        seen.compare(&project, LESSON)
    }

    #[test]
    fn nothing_is_said_when_nothing_changed() {
        assert_eq!(after(CODE), (LESSON.to_owned(), Since::default()));
        assert_eq!(after(&CODE.replace('\n', "\r\n")), (LESSON.to_owned(), Since::default()), "only the line endings");
    }

    #[test]
    fn links_follow_lines_that_only_moved() {
        let (text, since) = after(&format!("// One\n// Two\n{CODE}"));
        assert_eq!(text, "It adds [a.rs:5](a.rs:5), then [ends](a.rs#L11-L13).\n  click A \"a.rs:5\"");
        assert_eq!(since, Since { elsewhere: vec!["a.rs".to_owned()], ..Since::default() });
        assert!(!since.is_outdated());
    }

    #[test]
    fn a_link_to_a_function_is_about_its_body() {
        let (text, since) = after(&CODE.replace("a + 1", "a + 2"));
        assert_eq!(text, LESSON);
        assert_eq!(since, Since { changed: vec!["a.rs:3".to_owned()], ..Since::default() });
        let (_, since) = after(&CODE.replace("a + 1\n", "a + 1\n    // More\n"));
        assert_eq!(since.changed, ["a.rs:3"], "also when a line came between");
    }

    #[test]
    fn a_link_to_code_that_was_deleted_leads_near_it() {
        let (text, since) = after("use std::fs;\n");
        assert_eq!(text, "It adds [a.rs:1](a.rs:1), then [ends](a.rs#L1-L3).\n  click A \"a.rs:1\"");
        assert_eq!(since.changed, ["a.rs#L1-L3", "a.rs:1"]);
        let (_, since) = after("");
        assert!(since.is_outdated());
    }

    #[test]
    fn a_file_that_is_gone_is_remembered() {
        let (folder, project) = project(CODE);
        let seen = Seen::now(&project, LESSON, None);
        fs::remove_file(folder.path().join("a.rs")).unwrap();
        for seen in [&seen, &Seen::now(&project, LESSON, Some(&seen))] {
            let (text, since) = seen.compare(&project, LESSON);
            assert_eq!(text, LESSON);
            assert_eq!(since.gone, ["a.rs#L9-L11", "a.rs:3"]);
        }
        assert_eq!(Seen::now(&project, LESSON, None), Seen::default());
    }

    #[test]
    fn a_link_to_a_whole_file_only_says_that_it_changed() {
        let (folder, project) = project(CODE);
        let lesson = "See [it](a.rs) and [nothing](a.rs:900).";
        let seen = Seen::now(&project, lesson, None);
        fs::write(folder.path().join("a.rs"), "").unwrap();
        let (text, since) = seen.compare(&project, lesson);
        assert_eq!(text, lesson);
        assert_eq!(since, Since { elsewhere: vec!["a.rs".to_owned()], ..Since::default() });
    }

    #[test]
    fn finds_the_end_of_a_block() {
        for (code, end) in [
            ("def add(a):\n    b = 1\n\n    return b\n\nx = 1", 4),
            ("if a {\n  b\n} else {\n  c\n}\nd", 5),
            ("void add()\n{\n  b;\n}\nd", 4),
            ("let a = 1;\nlet b = 2;", 1),
            ("last", 1),
        ] {
            let lines: Vec<String> = code.lines().map(str::to_owned).collect();
            assert_eq!(end_of_block(&lines, 0), end, "{code}");
        }
    }

    #[test]
    fn a_new_link_is_not_moved_twice() {
        let moved = map_links("[a](x:1) [b](x:2)", |link| Some(if link == "x:1" { "x:2" } else { "x:3" }.to_owned()));
        assert_eq!(moved, "[a](x:2) [b](x:3)");
        let moved = map_links("[`x:1-4`](/p/x#L1-L4) [x:1](/p/x:1-4) [x:11](/p/x:1)", |link| Some(with_line(link, 7)));
        assert_eq!(moved, "[`x:7-10`](/p/x#L7-L10) [x:7](/p/x:7-10) [x:11](/p/x:7)");
    }
}
