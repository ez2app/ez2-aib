//! What there is to run. Listing starts nothing.

use crate::print::sum_of;
use crate::Error;
use serde::{Deserialize, Serialize};
use std::path::{Component, Path};

/// How an item is run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Runner {
    /// `node <file>`, a file that uses `node:test`. What it reads is recorded.
    Node,
    /// `python3 <file>`, or pytest for a file with no main part. Not recorded: run every time.
    Python,
    /// Any other program, `{file}` standing for the item's path. Not recorded: run every time.
    Command(Vec<String>),
}

impl Runner {
    pub fn word(&self) -> &'static str {
        match self {
            Self::Node => "node",
            Self::Python => "python",
            Self::Command(_) => "command",
        }
    }
}

/// One thing to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// The runner, the place in the project and the bytes, summed.
    pub id: String,
    /// Relative to the project, with `/`.
    pub file: String,
    pub runner: Runner,
    /// The file says `aib: always-run` near its top, or the caller said so.
    pub always: bool,
    /// `aib: needs …` near its top that this machine does not have (as in 1.x: `darwin`,
    /// `linux`, `windows`, `tool:<program>`).
    pub needs: Option<String>,
}

/// Lines from the top where `aib: always-run` counts (as in 1.x).
const MARK_LINES: usize = 40;

impl Item {
    pub fn new(root: &Path, file: &str, runner: Runner) -> Result<Self, Error> {
        // a name can hold a `\` where it parts nothing
        let file = match cfg!(windows) {
            true => file.replace('\\', "/"),
            false => file.to_owned(),
        };
        let file = file.strip_prefix("./").unwrap_or(&file).to_owned();
        let inside = Path::new(&file)
            .components()
            .all(|c| matches!(c, Component::Normal(_)));
        if file.is_empty() || !inside {
            return Err(Error::Usage(format!("not a file of this project: {file}")));
        }
        let bytes =
            std::fs::read(root.join(&file)).map_err(|e| Error::Usage(format!("{file}: {e}")))?;
        let how = serde_json::to_vec(&runner).unwrap_or_default();
        let text = String::from_utf8_lossy(&bytes);
        let marks = || {
            text.lines()
                .take(MARK_LINES)
                .filter_map(|l| l.split_once("aib: ").map(|(_, m)| m.trim()))
        };
        let always = marks().any(|m| m == "always-run");
        let needs = marks()
            .filter_map(|m| m.strip_prefix("needs "))
            .find(|n| !have(n.trim(), root))
            .map(|n| n.trim().to_owned());
        Ok(Self {
            id: sum_of(&[&how, file.as_bytes(), &bytes]),
            file,
            runner,
            always,
            needs,
        })
    }
}

/// A need nobody here knows is taken as met: the test then says itself what is missing.
fn have(need: &str, root: &Path) -> bool {
    match need.split_once(':') {
        Some(("tool", t)) => crate::node::program(t.trim(), root).is_some(),
        _ => match need {
            "darwin" | "macos" => cfg!(target_os = "macos"),
            "linux" => cfg!(target_os = "linux"),
            "windows" => cfg!(windows),
            _ => true,
        },
    }
}

const JS: [&str; 6] = ["js", "mjs", "cjs", "ts", "mts", "cts"];
/// Folders no project keeps its own tests in, where git does not say what is the project's.
const SKIP: [&str; 5] = ["node_modules", "target", "vendor", "venv", "__pycache__"];
/// Test programs of a JS project that take their own files (`describe` with no import).
const OTHER_JS: [&str; 3] = ["vitest", "jest", "mocha"];

/// Every test of the project this crate knows how to run, by path. `files` = the project's own
/// files as git has them; without git the folders are walked.
pub fn list(root: &Path, files: Option<Vec<String>>) -> Result<Vec<Item>, Error> {
    let mut files = match files {
        Some(f) => f,
        None => {
            let mut all = Vec::new();
            walk(root, "", &mut all)?;
            all
        }
    };
    files.sort();
    files.dedup();
    let other = other_js(root);
    let mut out = Vec::new();
    for f in files {
        let in_modules = f.split('/').any(|p| p == "node_modules");
        let kind = if in_modules { Name::No } else { name_says(&f) };
        if kind == Name::No || !root.join(&f).is_file() {
            continue;
        }
        let runner = if f.ends_with(".py") {
            Runner::Python
        } else {
            let own = uses_node_test(root, &f);
            match &other {
                _ if own => Runner::Node,
                _ if kind == Name::Perhaps => continue, // a helper beside the tests
                Some(c) => Runner::Command(c.clone()),
                None => Runner::Node,
            }
        };
        out.push(Item::new(root, &f, runner)?);
    }
    Ok(out)
}

fn uses_node_test(root: &Path, file: &str) -> bool {
    let own = std::fs::read(root.join(file)).unwrap_or_default();
    String::from_utf8_lossy(&own).contains("node:test")
}

/// What one named file is run with, as [`list`] would.
pub fn runner_for(root: &Path, file: &str) -> Result<Runner, Error> {
    let ext = file.rsplit('.').next().unwrap_or("");
    if ext == "py" {
        return Ok(Runner::Python);
    }
    if !JS.contains(&ext) {
        return Err(Error::Usage(format!(
            "{file}: no runner is known for it; name one (Runner::Command)"
        )));
    }
    match other_js(root) {
        Some(c) if !uses_node_test(root, file) => Ok(Runner::Command(c)),
        _ => Ok(Runner::Node),
    }
}

fn other_js(root: &Path) -> Option<Vec<String>> {
    let text = std::fs::read(root.join("package.json")).ok()?;
    let v: serde_json::Value = serde_json::from_slice(&text).ok()?;
    let has = |n: &str| {
        ["devDependencies", "dependencies"]
            .iter()
            .any(|k| v[k][n].is_string())
    };
    let name = OTHER_JS.into_iter().find(|n| has(n))?;
    let words: &[&str] = match name {
        "vitest" => &["node_modules/.bin/vitest", "run", "{file}"],
        "jest" => &[
            "node_modules/.bin/jest",
            "--runInBand",
            "--runTestsByPath",
            "{file}",
        ],
        _ => &["node_modules/.bin/mocha", "{file}"],
    };
    Some(words.iter().map(|w| (*w).to_owned()).collect())
}

/// What a path says about being a test: the names `node --test` takes, `.spec`, and Python's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Name {
    Yes,
    /// In a `test` folder: a test if it uses `node:test`.
    Perhaps,
    No,
}

fn name_says(rel: &str) -> Name {
    let (dirs, name) = rel.rsplit_once('/').unwrap_or(("", rel));
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    let within = |n: &str| dirs.split('/').any(|d| d == n);
    let yes = if JS.contains(&ext) {
        if [".d", ".config"].iter().any(|e| stem.ends_with(e)) {
            return Name::No;
        }
        [".test", "-test", "_test", ".spec"]
            .iter()
            .any(|e| stem.ends_with(e))
            || stem.starts_with("test-")
            || stem.starts_with("test_")
            || within("__tests__")
    } else if ext == "py" {
        stem.starts_with("test_")
            || stem.ends_with("_test")
            || (stem.starts_with("test-") && (within("tests") || within("test")))
    } else {
        return Name::No;
    };
    if yes {
        Name::Yes
    } else if ext != "py" && (stem == "test" || within("test") || within("tests")) {
        Name::Perhaps
    } else {
        Name::No
    }
}

fn walk(root: &Path, rel: &str, out: &mut Vec<String>) -> Result<(), Error> {
    let at = root.join(rel);
    let all = std::fs::read_dir(&at).map_err(|e| Error::Usage(format!("{}: {e}", at.display())))?;
    for e in all {
        let e = e.map_err(|e| Error::Usage(format!("{}: {e}", at.display())))?;
        let Ok(kind) = e.file_type() else { continue };
        let name = e.file_name().to_string_lossy().into_owned();
        let sub = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        if kind.is_dir() {
            // a folder with a `.git` of its own is another project
            let skip = name.starts_with('.') || SKIP.contains(&name.as_str());
            if !skip && !e.path().join(".git").exists() {
                walk(root, &sub, out)?;
            }
        } else if kind.is_file() {
            out.push(sub);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(root: &Path, f: &str, text: &str) {
        let p = root.join(f);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    #[test]
    fn the_id_is_the_content_and_the_place() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "a.test.js", "1");
        put(d.path(), "b.test.js", "1");
        let a = Item::new(d.path(), "a.test.js", Runner::Node).unwrap();
        let b = Item::new(d.path(), "./b.test.js", Runner::Node).unwrap();
        assert_ne!(a.id, b.id, "the same text elsewhere reads other files");
        assert_eq!(b.file, "b.test.js");
        let c = Item::new(d.path(), "a.test.js", Runner::Command(vec!["x".into()])).unwrap();
        assert_ne!(a.id, c.id);
        put(d.path(), "a.test.js", "2");
        assert_ne!(
            Item::new(d.path(), "a.test.js", Runner::Node).unwrap().id,
            a.id
        );
    }

    #[test]
    fn a_path_out_of_the_project_is_refused() {
        let d = tempfile::tempdir().unwrap();
        for f in ["../x.js", "/etc/passwd", "", "a/../../x.js"] {
            assert!(Item::new(d.path(), f, Runner::Node).is_err(), "{f}");
        }
    }

    #[test]
    fn lists_the_projects_own_tests_only() {
        let d = tempfile::tempdir().unwrap();
        for f in [
            "src/a.test.ts",
            "tests/test-b.mjs",
            "tests/helper.mjs",
            "tests/test_c.py",
            "node_modules/x/x.test.js",
            "other/.git/HEAD",
            "other/x.test.js",
            "src/types.test.d.ts",
            "build/f.test.js",
            "test/plain.js",
        ] {
            put(d.path(), f, "// node:test");
        }
        put(d.path(), "tests/helper.mjs", "export const x = 1;");
        let got = list(d.path(), None).unwrap();
        let got: Vec<_> = got
            .iter()
            .map(|i| (i.file.as_str(), i.runner.word()))
            .collect();
        assert_eq!(
            got,
            [
                ("build/f.test.js", "node"),
                ("src/a.test.ts", "node"),
                ("test/plain.js", "node"),
                ("tests/test-b.mjs", "node"),
                ("tests/test_c.py", "python")
            ]
        );
    }

    #[test]
    fn a_vitest_project_runs_vitest_except_for_node_test_files() {
        let d = tempfile::tempdir().unwrap();
        put(
            d.path(),
            "package.json",
            r#"{"devDependencies":{"vitest":"^4"}}"#,
        );
        put(d.path(), "a.test.ts", "import { test } from 'vitest'");
        put(d.path(), "b.test.ts", "import test from 'node:test'");
        let got = list(d.path(), None).unwrap();
        assert_eq!(got[0].runner.word(), "command");
        assert_eq!(got[1].runner, Runner::Node);
    }

    #[test]
    fn a_marked_file_always_runs() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), "a.test.js", "// x\n// aib: always-run\n");
        put(
            d.path(),
            "b.test.js",
            &format!("{}// aib: always-run\n", "\n".repeat(40)),
        );
        assert!(
            Item::new(d.path(), "a.test.js", Runner::Node)
                .unwrap()
                .always
        );
        assert!(
            !Item::new(d.path(), "b.test.js", Runner::Node)
                .unwrap()
                .always
        );
    }

    #[test]
    fn what_this_machine_lacks_is_said() {
        let d = tempfile::tempdir().unwrap();
        let need = |n: &str| {
            put(d.path(), "a.test.js", &format!("// aib: needs {n}\n"));
            Item::new(d.path(), "a.test.js", Runner::Node)
                .unwrap()
                .needs
        };
        assert_eq!(
            need("tool:no-such-program"),
            Some("tool:no-such-program".into())
        );
        assert_eq!(need("something else"), None);
        let all = ["darwin", "linux", "windows"];
        assert_eq!(all.iter().filter(|n| need(n).is_none()).count(), 1);
    }
}
