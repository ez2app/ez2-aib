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
}

/// Lines from the top where `aib: always-run` counts (as in 1.x).
const MARK_LINES: usize = 40;

impl Item {
    pub fn new(root: &Path, file: &str, runner: Runner) -> Result<Self, Error> {
        let file = file.replace('\\', "/");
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
        let always = String::from_utf8_lossy(&bytes)
            .lines()
            .take(MARK_LINES)
            .any(|l| l.trim_end().ends_with("aib: always-run"));
        Ok(Self {
            id: sum_of(&[&how, file.as_bytes(), &bytes]),
            file,
            runner,
            always,
        })
    }
}

const JS: [&str; 6] = ["js", "mjs", "cjs", "ts", "mts", "cts"];
/// Folders no project keeps its own tests in.
const SKIP: [&str; 9] = [
    "node_modules",
    "target",
    "dist",
    "build",
    "coverage",
    "vendor",
    "venv",
    "__pycache__",
    "out",
];
/// Test programs of a JS project that take their own files (`describe` with no import).
const OTHER_JS: [&str; 3] = ["vitest", "jest", "mocha"];

/// Every test of the project this crate knows how to run, by path.
pub fn list(root: &Path) -> Result<Vec<Item>, Error> {
    let mut files = Vec::new();
    walk(root, "", &mut files)?;
    files.sort();
    let other = other_js(root);
    let mut out = Vec::new();
    for f in files {
        let runner = if f.ends_with(".py") {
            Runner::Python
        } else {
            let own = std::fs::read(root.join(&f)).unwrap_or_default();
            let own = String::from_utf8_lossy(&own).contains("node:test");
            match &other {
                Some(c) if !own => Runner::Command(c.clone()),
                _ => Runner::Node,
            }
        };
        out.push(Item::new(root, &f, runner)?);
    }
    Ok(out)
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
    let own = std::fs::read(root.join(file)).unwrap_or_default();
    match other_js(root) {
        Some(c) if !String::from_utf8_lossy(&own).contains("node:test") => Ok(Runner::Command(c)),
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

fn is_test(rel: &str, name: &str) -> bool {
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    let in_tests = rel.split('/').any(|p| p == "tests" || p == "test");
    if JS.contains(&ext) {
        if stem.ends_with(".d") {
            return false;
        }
        return stem.ends_with(".test")
            || stem.ends_with(".spec")
            || (in_tests && (stem.starts_with("test-") || stem.starts_with("test_")))
            || rel.split('/').any(|p| p == "__tests__");
    }
    ext == "py"
        && (stem.starts_with("test_")
            || stem.ends_with("_test")
            || (in_tests && stem.starts_with("test-")))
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
        } else if kind.is_file() && is_test(rel, &name) {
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
        ] {
            put(d.path(), f, "// node:test");
        }
        let got = list(d.path()).unwrap();
        let got: Vec<_> = got
            .iter()
            .map(|i| (i.file.as_str(), i.runner.word()))
            .collect();
        assert_eq!(
            got,
            [
                ("src/a.test.ts", "node"),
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
        let got = list(d.path()).unwrap();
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
}
