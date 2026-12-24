//! Finding where a name in the code is defined, by the look of each line. It knows no types and no imports, so a common
//! name has several places. In return it needs nothing installed and works in every project at once.

use std::path::Path;

use regex::{Regex, RegexBuilder};
use serde::Serialize;
use ts_rs::TS;

use crate::project::{MAX_BYTES, Project};

const MAX_FOUND: usize = 100;
const MAX_TEXT: usize = 160;

/// A line that defines a name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct Definition {
    /// Relative to the project.
    pub path: String,
    /// In the file as it is now, counted from 1.
    pub line: usize,
    pub text: String,
}

/// Languages that define things alike, and often use each other's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Family {
    Rust,
    Go,
    Python,
    Script,
    /// Java, C and everything that looks like them.
    Braces,
    Ruby,
    Shell,
    Sql,
    Proto,
}

/// What may stand before the word that defines something.
const BEFORE: &str = r#"^\s*(?:(?:pub(?:\([^)]*\))?|extern(?:\s+"[^"]*")?|@\w+(?:\([^)]*\))?|async|unsafe|const|export|default|declare|abstract|public|private|protected|internal|static|final|sealed|open|data|inline|override|virtual|suspend|partial|readonly|companion|inner|fileprivate|indirect|mutating|lateinit|annotation|typedef)\s+)*"#;
/// Words that stand before a bracket or a name without defining anything.
const NOT_A_TYPE: [&str; 28] = [
    "return", "new", "else", "throw", "await", "yield", "case", "goto", "delete", "in", "if", "while", "using", "for",
    "try", "guard", "switch", "defer", "repeat", "from", "catch", "select", "do", "when", "assert", "echo", "print",
    "where",
];
const NOT_A_NAME: [&str; 4] = ["if", "for", "while", "return"];
/// Names in other languages, but in these ones `switch (a) {` looks like a method.
const NOT_A_NAME_WITH_BRACES: [&str; 4] = ["switch", "catch", "function", "with"];

impl Family {
    fn of(path: &str) -> Option<Self> {
        let extension = Path::new(path).extension()?.to_str()?.to_ascii_lowercase();
        Some(match extension.as_str() {
            "rs" => Self::Rust,
            "go" => Self::Go,
            "py" | "pyi" => Self::Python,
            "js" | "cjs" | "mjs" | "jsx" | "ts" | "cts" | "mts" | "tsx" | "vue" | "svelte" => Self::Script,
            "java" | "kt" | "kts" | "cs" | "swift" | "scala" | "php" | "c" | "h" | "cc" | "cpp" | "cxx" | "hpp" => {
                Self::Braces
            }
            "rb" => Self::Ruby,
            "sh" | "bash" | "zsh" => Self::Shell,
            "sql" => Self::Sql,
            "proto" => Self::Proto,
            _ => return None,
        })
    }

    /// Finds the lines that define this name. Local variables are left out, because they are near and there are many.
    fn pattern(self, name: &str) -> Regex {
        let plain = regex::escape(name);
        let name = format!(r"{plain}(?:[^\w$]|$)");
        let word = |words: &str| format!(r"{BEFORE}(?:{words})\s+{name}");
        let any = match self {
            Self::Rust => vec![
                word(r"fn|struct|enum|union|trait|type|macro_rules!"),
                // The type tells it from JavaScript inside a string.
                format!(r"{BEFORE}(?:const|static)\s+(?:mut\s+)?{plain}\s*:"),
                format!(r"{BEFORE}mod\s+{name}.*\{{"), // Without a body, it only points to a file.
            ],
            Self::Go => vec![format!(r"^func\s+(?:\([^)]*\)\s*)?{name}"), format!(r"^(?:type|const|var)\s+{name}")],
            Self::Python => vec![word("def|class|type"), format!(r"^{plain}\s*(?::[^=]+)?=(?:[^=]|$)")],
            Self::Script => vec![
                word(r"function\s*\*?|class|interface|type|enum|namespace"),
                format!(r"^(?:export\s+)?(?:declare\s+)?(?:const|let|var)\s+{name}"),
                format!(r"^\s*(?:const|let|var)\s+{name}.*(?:=>|\bfunction\b)"),
                format!(
                    r"^\s+(?:(?:public|private|protected|static|async|override|get|set|readonly)\s+)*[#*]?{plain}\s*(?:<[^()]*>)?\([^()]*\)\s*(?:(?::[^={{]+)?\{{|:[^={{]+;?\s*$)"
                ),
                format!(
                    r"^\s+(?:(?:public|private|protected|static|readonly)\s+)*#?{plain}\s*[:=]\s*(?:async\s*)?(?:function\b|(?:\([^=]*|\w+\s*)=>)"
                ),
            ],
            Self::Braces => vec![
                // What follows tells it from `struct add a;` in C, which uses it.
                format!(
                    r"{BEFORE}(?:(?:enum|value|case)\s+(?:class|struct)|record\s+(?:class|struct)|fun\s+interface|class|interface|enum|record|struct|union|object|trait|protocol|actor|namespace)\s+{plain}\s*(?:[<({{:@]|$|(?:extends|implements|permits|final|where|with|private|internal|protected)\b)"
                ),
                format!(r"^\}}\s*{plain}\s*;"), // After `typedef struct {`.
                format!(r"{BEFORE}typealias\s+{name}"),
                format!(r"{BEFORE}(?:def|func|function)\s+&?{plain}\s*(?:[<(\[:=]|$)"),
                format!(r"{BEFORE}fun\s+(?:<[^>]+>\s*)?(?:[\w<>?, ]+\.)?{name}"),
                format!(r"^(?:\w+\s+)*(?:val|var|let|const)\s+{plain}\s*(?:[:=]|by\b)"),
                format!(r"^\s*#\s*define\s+{name}"),
                format!(r"^\s*(?:[\w<>\[\],.?&*:~@]+\s+)+[*&]*(?:\w+::)*~?{plain}\s*\([^;]*(?:$|\{{|=>)"),
            ],
            Self::Ruby => {
                vec![word("def|class|module"), format!(r"^\s*def\s+self\.{name}"), format!(r"^\s*{plain}\s*=[^=~>]")]
            }
            Self::Shell => vec![format!(r"^\s*(?:function\s+{name}|{plain}\s*\(\s*\))")],
            Self::Sql => vec![format!(
                r#"^\s*create\s+(?:or\s+replace\s+)?(?:\w+\s+)*?(?:table|view|function|procedure|type|index|trigger)\s+(?:if\s+not\s+exists\s+)?(?:\w+\.)?["`\[]?{name}"#
            )],
            Self::Proto => vec![word("message|enum|service|rpc")],
        };
        RegexBuilder::new(&any.join("|"))
            .case_insensitive(self == Self::Sql)
            .build()
            .expect("the patterns are right, and the name in them is escaped")
    }
}

impl Project {
    /// Where a name is defined, the likeliest place first. Other languages count only when the one of `from` has
    /// nothing, such as for a command that a page calls.
    pub(crate) fn definitions(&self, name: &str, from: &str) -> Vec<Definition> {
        let home = Family::of(from);
        if name.is_empty() || NOT_A_NAME.contains(&name) {
            return Vec::new();
        }
        let (near, far): (Vec<_>, Vec<_>) = self
            .files()
            .into_iter()
            .filter_map(|path| Some((Family::of(&path)?, path)))
            .partition(|(family, _)| Some(*family) == home);
        let mut found = self.defined_in(near, name);
        if found.is_empty() {
            found = self.defined_in(far, name);
        }
        found.sort_by_key(|place| (place.path != from, std::cmp::Reverse(shared_folders(&place.path, from))));
        found.truncate(MAX_FOUND);
        found
    }

    fn defined_in(&self, mut files: Vec<(Family, String)>, name: &str) -> Vec<Definition> {
        files.sort_by_key(|(family, _)| *family as u8); // So that each pattern is made once.
        let mut found = Vec::new();
        for files in files.chunk_by(|(one, _), (other, _)| one == other) {
            if matches!(files[0].0, Family::Script | Family::Braces) && NOT_A_NAME_WITH_BRACES.contains(&name) {
                continue;
            }
            let pattern = files[0].0.pattern(name);
            let in_group = (files[0].0 == Family::Go).then(|| {
                Regex::new(&format!(r"^\t{}(?:[\s,\[]|$)", regex::escape(name))).expect("the name is escaped")
            });
            for (family, path) in files {
                let Some(text) = self.text(path) else { continue };
                if *family == Family::Rust && is_module(path, name) {
                    found.push(Definition { path: path.clone(), line: 1, text: format!("The module {name}") });
                }
                if !text.contains(name) && *family != Family::Sql {
                    continue; // Much faster than the pattern.
                }
                let mut grouped = false;
                let lines = text.lines().enumerate().filter(|(_, line)| {
                    grouped = if grouped { !line.starts_with(')') } else { opens_group(line) };
                    let in_group = in_group.as_ref().filter(|_| grouped);
                    in_group.is_some_and(|item| item.is_match(line)) || (pattern.is_match(line) && !is_use(line, name))
                });
                found.extend(lines.map(|(at, line)| Definition {
                    path: path.clone(),
                    line: at + 1,
                    text: line.trim().chars().take(MAX_TEXT).collect(),
                }));
            }
        }
        found
    }

    /// A file as it is now, or None when there is nothing to read, such as for one that a change removed.
    fn text(&self, path: &str) -> Option<String> {
        let file = self.root().join(path);
        let info = std::fs::metadata(&file).ok()?;
        if info.len() > MAX_BYTES {
            return None; // It couldn't be opened either.
        }
        let bytes = std::fs::read(&file).ok()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }
}

/// Whether a line that looks like a definition only uses the name, such as `return add(`, or is a comment.
fn is_use(line: &str, name: &str) -> bool {
    let line = line.trim_start();
    let first = line
        .split(|character: char| !(character.is_alphanumeric() || "_$".contains(character)))
        .next()
        .unwrap_or_default();
    (first != name && NOT_A_TYPE.contains(&first) && !line.starts_with("case class "))
        || ["//", "/*", "* ", "--"].iter().any(|comment| line.starts_with(comment))
}

/// Whether definitions in Go follow, one on each line, until a closing bracket.
fn opens_group(line: &str) -> bool {
    line.strip_suffix('(').is_some_and(|word| ["const", "var", "type"].contains(&word.trim_end()))
}

/// Whether the file is the whole of a Rust module.
fn is_module(path: &str, name: &str) -> bool {
    let file = path.rsplit_once('/').map_or(path, |(_, file)| file);
    file.strip_suffix(".rs") == Some(name)
        || path.strip_suffix("/mod.rs").is_some_and(|folder| folder.rsplit('/').next() == Some(name))
}

fn shared_folders(one: &str, other: &str) -> usize {
    let folders = |path: &str| path.split('/').map(str::to_owned).collect::<Vec<_>>();
    folders(one).iter().zip(&folders(other)).take_while(|(one, other)| one == other).count()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn each_language_defines_names_in_its_own_way() {
        let cases = [
            ("a.rs", "pub(crate) async fn add(a: u8) {", true),
            ("a.rs", "    const add: u8 = 1;", true),
            ("a.rs", "    const add = 1;", false),
            ("a.rs", "pub static mut add: u8 = 1;", true),
            ("a.rs", "macro_rules! add {", true),
            ("a.rs", "fn add<T>(a: T) {", true),
            ("a.rs", "mod add;", false),
            ("a.rs", "    let add = add(1);", false),
            ("a.rs", "    if add(1) {", false),
            ("a.rs", "/// The fn add is old", false),
            ("a.rs", "fn add_all() {", false),
            ("a.go", "func (s *Shop) add(a int) int {", true),
            ("a.go", "\tadd(1)", false),
            ("a.py", "    async def add(self):", true),
            ("a.py", "add: int = 1", true),
            ("a.py", "add == 1", false),
            ("a.py", "    add = 1", false),
            ("a.ts", "export default async function add() {", true),
            ("a.ts", "export const add = 1;", true),
            ("a.ts", "  const add = (a: number) => {", true),
            ("a.ts", "  const add = 1;", false),
            ("a.ts", "  private async add(a: number): Promise<void> {", true),
            ("a.ts", "  add: (a: number) => invoke(a),", true),
            ("a.ts", "  add(a, b);", false),
            ("a.ts", "  add(a: number): void;", true),
            ("a.ts", "  get add() { return 1; }", true),
            ("a.ts", "  add(() => {", false),
            ("a.java", "    public static List<String> add(int a) {", true),
            ("a.java", "    return add(1)", false),
            ("a.java", "    int b = add(1,", false),
            ("a.java", "    int add(int a);", false),
            ("a.java", "    int add(int a) { return a; }", true),
            ("a.cs", "    public int add(int a) => a + 1;", true),
            ("a.cs", "public record struct add(int A);", true),
            ("a.kt", "enum class add {", true),
            ("a.scala", "case class add(a: Int)", true),
            ("a.swift", "actor add {", true),
            ("a.swift", "    try add(1)", false),
            ("a.swift", "    for x in add(1) {", false),
            ("a.c", "struct add {", true),
            ("a.c", "struct add p;", false),
            ("a.c", "struct add;", false),
            ("a.c", "} add;", true),
            ("a.c", "static const add empty = {0};", false),
            ("a.c", "const add *next(const add *a) {", false),
            ("a.c", "return_code_t add(int a) {", true),
            ("a.kt", "private val add by lazy {", true),
            ("a.kt", "    private fun String.add(a: Int) = 1", true),
            ("a.kt", "fun <T> add(a: T) {", true),
            ("a.swift", "    public func add(_ a: Int) {", true),
            ("a.c", "static int *add(int a,", true),
            ("a.c", "#define add(a) a", true),
            ("a.cpp", "void Shop::add(int a) {", true),
            ("a.php", "    public function add($a) {", true),
            ("a.rb", "  def self.add(a)", true),
            ("a.rb", "  def add", true),
            ("a.sh", "add() {", true),
            ("a.sh", "add 1", false),
            ("a.sql", "CREATE TABLE IF NOT EXISTS shop.add (", true),
            ("a.proto", "message add {", true),
        ];
        for (path, line, defines) in cases {
            let found = Family::of(path).unwrap().pattern("add").is_match(line) && !is_use(line, "add");
            assert_eq!(found, defines, "{path}: {line}");
        }
    }

    #[test]
    fn names_with_signs_are_not_patterns() {
        assert!(Family::Script.pattern("$add").is_match("const $add = 1;"));
        assert!(!Family::Script.pattern("a.d").is_match("const add = 1;"));
    }

    fn shop(files: &[(&str, &str)]) -> (tempfile::TempDir, Project) {
        let folder = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let file = folder.path().join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        let project = Project::open(folder.path()).unwrap();
        (folder, project)
    }

    fn places(project: &Project, name: &str, from: &str) -> Vec<String> {
        project.definitions(name, from).iter().map(|place| format!("{}:{}", place.path, place.line)).collect()
    }

    #[test]
    fn the_nearest_definition_comes_first() {
        let add = "\nfn add() {}\n";
        let (_folder, project) = shop(&[
            ("a/x.rs", add),
            ("b/c/y.rs", add),
            ("b/z.rs", add),
            ("b/c/from.rs", add),
            ("b/w.ts", "function add() {"),
        ]);
        assert_eq!(places(&project, "add", "b/c/from.rs"), ["b/c/from.rs:2", "b/c/y.rs:2", "b/z.rs:2", "a/x.rs:2"]);
        assert!(places(&project, "if", "a/x.rs").is_empty() && places(&project, "", "a/x.rs").is_empty());
    }

    #[test]
    fn another_language_counts_when_the_own_one_has_nothing() {
        let (_folder, project) = shop(&[("api.ts", "invoke(\"say\")"), ("commands.rs", "pub fn say() {}")]);
        assert_eq!(places(&project, "say", "api.ts"), ["commands.rs:1"]);
    }

    #[test]
    fn a_group_in_go_defines_each_of_its_lines() {
        let code = "const (\n\tadd = iota\n)\ntype (\n\tadd struct {\n\t\tadd int\n\t}\n)\nfunc f() {\n\tadd = 1\n}\n\
                    type S struct {\n\tadd func(int)\n}";
        let (_folder, project) = shop(&[("a.go", code)]);
        assert_eq!(places(&project, "add", "a.go"), ["a.go:2", "a.go:5"]);
    }

    #[test]
    fn a_word_of_one_language_is_a_name_in_another() {
        let (_folder, project) = shop(&[("a.py", "def match():"), ("a.ts", "  switch (a) {")]);
        assert_eq!(places(&project, "match", "a.py"), ["a.py:1"]);
        assert!(places(&project, "switch", "a.ts").is_empty() && places(&project, "switch", "a.py").is_empty());
    }

    #[test]
    fn a_name_may_begin_with_a_word_of_the_language() {
        let (_folder, project) = shop(&[("a.py", "in_memory = True"), ("a.sh", "print_usage() {")]);
        assert_eq!(places(&project, "in_memory", "a.py"), ["a.py:1"]);
        assert_eq!(places(&project, "print_usage", "a.sh"), ["a.sh:1"]);
    }

    #[test]
    fn a_rust_module_is_its_file() {
        let (_folder, project) =
            shop(&[("src/main.rs", "mod policy;\nmod broker;"), ("src/policy.rs", "\n"), ("src/broker/mod.rs", "")]);
        assert_eq!(places(&project, "policy", "src/main.rs"), ["src/policy.rs:1"]);
        assert_eq!(places(&project, "broker", "src/main.rs"), ["src/broker/mod.rs:1"]);
    }
}
