//! What the code behind a lesson was like when the lesson was written or checked. Agents change code all day, so a
//! lesson that was right can become wrong. This says which of its links lead to changed code, without asking a model.
//!
//! It keeps a short hash of each line and not the text, so that no copy of the code lies in the saved lessons.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use similar::{Algorithm, DiffTag, capture_diff_slices_deadline};
use ts_rs::TS;

use crate::change::{links_of, split_link};
use crate::project::MAX_BYTES;
use crate::{Error, Project};

/// Characters for each line in [`Seen::files`].
const HASH: usize = 8;
/// After this a comparison is only rough, and more lines count as changed.
const LIMIT: Duration = Duration::from_millis(200);
/// Fewer lines than this can be the same by chance, such as `return None`.
const DISTINCT: usize = 3;

/// The code that a lesson links to, as it was.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Seen {
    /// The hashes of all lines, one after the other, by path.
    files: BTreeMap<String, String>,
    /// The lines that each link of the lesson is about, by its path in the project and its lines, such as `a.rs:3`. The
    /// whole link would name the folder of the project, which can move.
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

/// The files that lessons link to, as they are now. Each is read once, so that everything is about the same version.
pub(crate) struct Files {
    project: Project,
    found: BTreeMap<String, Found>,
}

enum Found {
    Lines(Vec<String>),
    Gone,
    /// It isn't code any more, such as when it is too large now.
    Other,
    /// The system doesn't let the app read it, so nobody knows whether it has changed.
    Unreadable,
}

impl Files {
    pub(crate) fn new(project: &Project) -> Self {
        Self { project: project.clone(), found: BTreeMap::new() }
    }

    fn load(&mut self, path: &str) -> &Found {
        let project = &self.project;
        self.found.entry(path.to_owned()).or_insert_with(|| read(project, path))
    }
}

impl Seen {
    /// Looks at the code that a text links to. What can't be found now is taken from `earlier`, so that a file that is
    /// gone isn't forgotten.
    pub(crate) fn now(files: &mut Files, text: &str, earlier: Option<&Self>) -> Self {
        let mut seen = Self::default();
        for link in links_of(text) {
            let (path, key) = key_of(&files.project, link);
            if let Found::Lines(lines) = files.load(&path) {
                let Some((start, end)) = lines_in(link, lines) else { continue };
                seen.files.entry(path.clone()).or_insert_with(|| lines.iter().map(|line| hash(line)).collect());
                seen.links.insert(key, Place { path, start, end });
            } else if let Some((earlier, place)) = earlier.and_then(|it| Some((it, it.links.get(&key)?)))
                && let Some(file) = earlier.files.get(&place.path)
            {
                seen.files.insert(place.path.clone(), file.clone());
                seen.links.insert(key, place.clone());
            }
        }
        seen
    }

    /// Compares with the code as it is now. Also returns the text with links that follow lines that only moved.
    pub(crate) fn compare(&self, files: &mut Files, text: &str) -> (String, Since) {
        for path in self.files.keys() {
            files.load(path);
        }
        let mut since = Since::default();
        let mut moves = BTreeMap::new();
        for (path, old) in &self.files {
            if let Some(Found::Lines(new)) = files.found.get(path) {
                moves.insert(path.as_str(), Moves::between(old, new));
            }
        }
        let mut changed_files = Vec::new();
        let text = map_links(text, |link| {
            let place = self.links.get(&key_of(&files.project, link).1)?;
            let Some(moves) = moves.get(place.path.as_str()) else {
                match files.found.get(&place.path) {
                    Some(Found::Gone) => since.gone.push(link.to_owned()),
                    Some(Found::Unreadable) => {}
                    _ => since.changed.push(link.to_owned()),
                }
                return None;
            };
            let (start, same) = moves.follow(place, last_of(link).is_none())?;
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
        let differs = moves.iter().filter(|(path, moves)| !moves.same && !changed_files.contains(path));
        since.elsewhere = differs.map(|(path, _)| (*path).to_owned()).collect();
        (text, since)
    }
}

/// The path of a link in the project, and what [`Seen::links`] calls the link.
fn key_of(project: &Project, link: &str) -> (String, String) {
    let path = project.path_in_link(link);
    let key = format!("{path}{}", &link[split_link(link).0.len()..]);
    (path, key)
}

/// Where the lines of a file are in its new version.
struct Moves<'a> {
    /// Whether nothing has changed at all.
    same: bool,
    old: Vec<&'a str>,
    new: Vec<String>,
    new_lines: &'a [String],
    /// For each old line its new number, or the nearest one when it is gone.
    lines: Vec<(usize, bool)>,
}

impl<'a> Moves<'a> {
    fn between(old: &'a str, new_lines: &'a [String]) -> Self {
        let old: Vec<&str> = (0..old.len()).step_by(HASH).filter_map(|at| old.get(at..at + HASH)).collect();
        let new: Vec<String> = new_lines.iter().map(|line| hash(line)).collect();
        if old == new {
            let lines = (0..old.len()).map(|at| (at, true)).collect();
            return Self { same: true, old, new, new_lines, lines };
        }
        let deadline = Instant::now().checked_add(LIMIT);
        let mut lines = Vec::with_capacity(old.len());
        let last = new.len().saturating_sub(1);
        let now: Vec<&str> = new.iter().map(String::as_str).collect();
        // Patience begins with the lines that are there once. Others, such as `}`, would match across functions.
        for part in capture_diff_slices_deadline(Algorithm::Patience, &old, &now, deadline) {
            let now = part.new_range();
            let same = part.tag() == DiffTag::Equal;
            lines.extend(part.old_range().enumerate().map(|(at, _)| {
                let nearest = (now.start + at).min(now.end.max(now.start + 1) - 1).min(last);
                (if same { now.start + at } else { nearest }, same)
            }));
        }
        Self { same: false, old, new, new_lines, lines }
    }

    /// The first line of a place now, and whether its lines are the same and still stand together. A block must also
    /// still end there, because something can come after its last line.
    fn follow(&self, place: &Place, is_block: bool) -> Option<(usize, bool)> {
        let lines = self.lines.get(place.start..place.end).filter(|lines| !lines.is_empty())?;
        if self.same {
            return Some((place.start, true));
        }
        let block = &self.old[place.start..place.end];
        let moved = self.only(block).filter(|_| block.len() >= DISTINCT);
        // Its first line says best where a changed block is.
        let first = moved.or_else(|| self.only(&block[..1])).unwrap_or(lines[0].0);
        let stands_there = self.new.get(first..first + block.len()).is_some_and(|new| new == block);
        let same = stands_there && (moved.is_some() || lines.iter().all(|(_, same)| *same));
        let ends_there = || !is_block || end_of_block(self.new_lines, first) == first + lines.len();
        Some((first, same && ends_there()))
    }

    /// Where some lines are, if they were and are in the file only once. A diff can't tell that lines changed places.
    fn only(&self, block: &[&str]) -> Option<usize> {
        if self.old.windows(block.len()).filter(|lines| *lines == block).count() != 1 {
            return None;
        }
        let mut places = self.new.windows(block.len()).enumerate().filter(|(_, lines)| *lines == block);
        places.next().map(|(at, _)| at).filter(|_| places.next().is_none())
    }
}

fn read(project: &Project, path: &str) -> Found {
    let file = match project.locate(path) {
        Ok(file) => file,
        Err(Error::NoFile(_)) => return Found::Gone,
        Err(Error::Unreadable { .. }) => return Found::Unreadable,
        Err(_) => return Found::Other,
    };
    let is_code = std::fs::metadata(&file).is_ok_and(|info| info.is_file() && info.len() <= MAX_BYTES);
    match std::fs::read(file) {
        Ok(bytes) if is_code => {
            Found::Lines(String::from_utf8_lossy(&bytes).lines().map(|line| line.trim_end().to_owned()).collect())
        }
        Err(error) if error.kind() == ErrorKind::PermissionDenied => Found::Unreadable,
        _ => Found::Other,
    }
}

/// FNV-1a, which gives the same result with every version of Rust, unlike the hasher of the standard library.
fn hash(line: &str) -> String {
    let long = line
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3));
    format!("{:08x}", (long >> 32) ^ (long & 0xffff_ffff))
}

/// The lines that a link is about, counted from 0. A link to one line is about the block that begins there, such as a
/// function, because the lesson says what it does and not only what it is called. None when there is no such line.
fn lines_in(link: &str, lines: &[String]) -> Option<(usize, usize)> {
    let (path, first) = split_link(link);
    // `README.md#setup` and `README.md#2-install` name no line either.
    let is_heading = link[path.len()..].starts_with('#') && !link[path.len()..].starts_with("#L");
    let Some(first) = first.filter(|first| !first.is_empty() && !is_heading) else { return Some((0, 0)) };
    let start = first.parse::<usize>().ok()?.checked_sub(1).filter(|start| *start < lines.len())?;
    let end = last_of(link).map_or_else(|| end_of_block(lines, start), |last| last.clamp(start + 1, lines.len()));
    Some((start, end))
}

/// The last line that a link names, if it names more than one.
fn last_of(link: &str) -> Option<usize> {
    let lines = &link[split_link(link).0.len()..];
    lines.rsplit_once('-')?.1.trim_start_matches('L').parse().ok()
}

/// Words that begin a line at the same depth as the block that they belong to.
const GOES_ON: [&str; 8] = ["where", "else", "elif", "except", "catch", "finally", "rescue", "ensure"];
/// Whether a line only says something about what comes after it, such as a comment or `@Test`.
fn is_note(text: &str) -> bool {
    let about = |name: &str| {
        let rest = name.trim_start_matches(|character: char| character.is_alphanumeric() || "_.:".contains(character));
        rest.is_empty() || rest.starts_with('(')
    };
    let is_mark = text.starts_with("#[") || text.strip_prefix('@').is_some_and(about);
    ["//", "/*", "# "].iter().any(|mark| text.starts_with(mark)) || is_mark && !text.ends_with(['{', '}', ';'])
}

/// Where the block that begins with a line ends, by the indentation of the lines after it.
fn end_of_block(lines: &[String], start: usize) -> usize {
    let depth = |line: &str| line.len() - line.trim_start().len();
    let first = lines[start].trim_start();
    // With braces, the depth of what is between them doesn't matter, such as `case` in Go or a long text.
    let rest = lines.iter().enumerate().skip(start + 1).filter(|_| first.ends_with('{'));
    let mut closing =
        rest.filter(|(_, line)| depth(line) == depth(&lines[start]) && line.trim_start().starts_with('}'));
    let brace = closing.next().map_or(0, |(at, _)| at);
    let mut only_notes = is_note(first);
    // The bracket that closed the block, unless more of it follows.
    let mut closed = None;
    let mut end = start + 1;
    for (at, line) in lines.iter().enumerate().skip(brace.max(start + 1)) {
        let text = line.trim_start();
        let outside = depth(line) <= depth(&lines[start]);
        let aside = text.starts_with("//") || text.starts_with('#') && !text.starts_with("#[");
        // An empty line, a comment or `#ifdef` belongs to the block only if more of the block follows.
        if text.is_empty() || outside && !only_notes && aside {
            continue;
        }
        if depth(line) < depth(&lines[start]) {
            break;
        }
        if outside {
            let closes = text.starts_with(['}', ')', ']']);
            if only_notes {
                only_notes = closes || is_note(text);
            } else if closes && closed.is_none() {
                // Such as `) -> Sum {` or `} else {`, after which it goes on.
                closed = text.chars().next().filter(|_| !text.ends_with(['{', '(', '[', ':']));
            } else {
                let word = text.split(|character: char| !character.is_alphanumeric()).next().unwrap_or_default();
                let opens = text.starts_with('{') && closed != Some('}');
                if !opens && !GOES_ON.contains(&word) {
                    break;
                }
                closed = None;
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
    let mark = if link[path.len()..].starts_with('#') { "L" } else { "" };
    let sign = if mark.is_empty() { ':' } else { '#' };
    match last_of(link) {
        Some(last) => format!("{path}{sign}{mark}{line}-{mark}{}", line.saturating_add(last.saturating_sub(first))),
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
    let Some(words) = text.trim_end_matches('<').strip_suffix("](").map(|words| words.trim_end_matches('`').len())
    else {
        return;
    };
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

    /// What a lesson says after the file has changed.
    fn compared(old: &str, lesson: &str, new: &str) -> (String, Since) {
        let (folder, project) = project(old);
        let seen = Seen::now(&mut Files::new(&project), lesson, None);
        fs::write(folder.path().join("a.rs"), new).unwrap();
        seen.compare(&mut Files::new(&project), lesson)
    }

    /// The same for a lesson about [`CODE`].
    fn after(code: &str) -> (String, Since) {
        compared(CODE, LESSON, code)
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
        let seen = Seen::now(&mut Files::new(&project), LESSON, None);
        fs::remove_file(folder.path().join("a.rs")).unwrap();
        for seen in [&seen, &Seen::now(&mut Files::new(&project), LESSON, Some(&seen))] {
            let (text, since) = seen.compare(&mut Files::new(&project), LESSON);
            assert_eq!(text, LESSON);
            assert_eq!(since.gone, ["a.rs#L9-L11", "a.rs:3"]);
        }
        assert_eq!(Seen::now(&mut Files::new(&project), LESSON, None), Seen::default());
    }

    #[cfg(unix)]
    #[test]
    fn a_file_that_the_app_may_not_read_has_not_changed() {
        use std::os::unix::fs::PermissionsExt;
        let (folder, project) = project(CODE);
        let seen = Seen::now(&mut Files::new(&project), LESSON, None);
        fs::set_permissions(folder.path().join("a.rs"), fs::Permissions::from_mode(0o000)).unwrap();
        assert_eq!(seen.compare(&mut Files::new(&project), LESSON), (LESSON.to_owned(), Since::default()));
        assert_eq!(Seen::now(&mut Files::new(&project), LESSON, Some(&seen)), seen, "it isn't forgotten");
    }

    #[test]
    fn a_link_to_a_whole_file_only_says_that_it_changed() {
        let (folder, project) = project(CODE);
        let lesson = "See [it](a.rs) and [nothing](a.rs:900).";
        let seen = Seen::now(&mut Files::new(&project), lesson, None);
        fs::write(folder.path().join("a.rs"), "").unwrap();
        let (text, since) = seen.compare(&mut Files::new(&project), lesson);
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
            ("fn a<T>(\n    b: T,\n) -> u8\nwhere\n    T: C,\n{\n    1\n}\n\nfn b() {}", 8),
            ("fn a<T>(b: T) -> u8\nwhere\n    T: C,\n{\n    1\n}\nfn b() {}", 6),
            ("if (a)\n{\n  b\n}\nelse\n{\n  c\n}\nd", 8),
            ("try:\n    a\nexcept B:\n    c\nd", 4),
            ("@app.route(\n    '/'\n)\n@login\ndef a():\n    b\n\ndef c():\n    d", 6),
            ("#[test]\nfn a() {\n    b\n}\n\n#[test]\nfn c() {}", 4),
            ("    a + 1\n}\n\nfn b() {}", 1),
            ("switch a {\ncase 1:\n\tb()\ndefault:\n\tc()\n}\nd()", 6),
            ("func a() {\n\tb := `\nselect 1\n`\nagain:\n\tc()\n}\nd()", 7),
            ("class A {\npublic:\n  int b;\n};\npublic: c", 4),
            ("/**\n * About a.\n */\nfunction a() {\n  b();\n}\n\nfunction c() {}", 6),
            ("# About a\ndef a():\n    b\n\ndef c():\n    d", 3),
            ("@a = 1\n@b = 2", 1),
            ("#[test] fn a() { b }\nfn c() {}", 1),
            ("@Column(name = \"a\")\nString a;\nString b;", 2),
            ("void a() {\n  b;\n#ifdef C\n  c;\n#endif\n}\n// About d\nd", 6),
        ] {
            let lines: Vec<String> = code.lines().map(str::to_owned).collect();
            assert_eq!(end_of_block(&lines, 0), end, "{code}");
        }
    }

    #[test]
    fn a_statement_at_the_end_of_a_function_changes_it() {
        let old = "def f():\n    a()\n\ndef g():\n    c()\n";
        let (_, since) = compared(old, "[f](a.rs:1) [g](a.rs:4)", &old.replace("a()", "a()\n    b()"));
        assert_eq!(since.changed, ["a.rs:1"]);
    }

    #[test]
    fn functions_that_change_places_are_the_same() {
        let function = |name: &str| format!("fn {name}() {{\n    if x {{\n        y();\n    }}\n}}\n\n");
        let [a, b, c] = ["a", "b", "c"].map(function);
        let (text, since) = compared(&format!("{a}{b}"), "[a](a.rs:1) [b](a.rs:7)", &format!("{c}{b}{a}"));
        assert_eq!(text, "[a](a.rs:13) [b](a.rs:7)");
        assert!(!since.is_outdated());
        // Also when one of them is different now.
        let (text, since) = compared(&format!("{a}{b}"), "[a](a.rs:1)", &format!("{b}{}", a.replace("y()", "z()")));
        assert_eq!((text.as_str(), since.changed), ("[a](a.rs:7)", vec!["a.rs:7".to_owned()]));
        // The copy may be the one that the lesson is about, or not.
        let (_, since) = compared(&a, "[a](a.rs:1)", &format!("{a}{a}"));
        assert!(!since.is_outdated());
    }

    #[test]
    fn follows_links_as_agents_write_them() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("my shop/(app)/a.rs");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, CODE).unwrap();
        let project = Project::open(&folder.path().join("my shop")).unwrap();
        let root = crate::project::with_slashes(project.root());
        let lesson = |line: usize| {
            let escaped = root.replace(' ', "%20");
            format!("[f]({escaped}/(app)/a.rs:{line}) [g](<{root}/(app)/a.rs:{line}>) [h]((app)/a.rs#intro).")
        };
        let seen = Seen::now(&mut Files::new(&project), &lesson(3), None);
        fs::write(&file, format!("//\n{CODE}")).unwrap();
        assert_eq!(seen.compare(&mut Files::new(&project), &lesson(3)).0, lesson(4));
        fs::write(&file, CODE.replace("a + 1", "a")).unwrap();
        assert_eq!(seen.compare(&mut Files::new(&project), &lesson(3)).1.changed.len(), 2);
    }

    #[test]
    fn a_file_that_became_too_large_is_not_gone() {
        let large = "x\n".repeat(usize::try_from(MAX_BYTES).unwrap());
        let (_, since) = after(&large);
        assert!(since.gone.is_empty());
        assert_eq!(since.changed.len(), 2);
    }

    #[test]
    fn a_heading_is_not_a_line() {
        let lesson = "[a](a.rs#2-install) [b](a.rs:1-18446744073709551614)";
        let (text, _) = compared(CODE, lesson, &format!("//\n{CODE}"));
        assert!(text.starts_with("[a](a.rs#2-install) [b](a.rs:2-"), "{text}");
    }

    #[test]
    fn a_new_link_is_not_moved_twice() {
        let moved = map_links("[a](x:1) [b](x:2)", |link| Some(if link == "x:1" { "x:2" } else { "x:3" }.to_owned()));
        assert_eq!(moved, "[a](x:2) [b](x:3)");
        let moved = map_links("[`x:1-4`](/p/x#L1-L4) [x:1](/p/x:1-4) [x:11](/p/x:1)", |link| Some(with_line(link, 7)));
        assert_eq!(moved, "[`x:7-10`](/p/x#L7-L10) [x:7](/p/x:7-10) [x:11](/p/x:7)");
    }
}
