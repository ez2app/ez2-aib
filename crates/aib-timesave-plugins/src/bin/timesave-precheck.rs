//! ② timesave-precheck: which items cannot run at all, before anything starts: a program that is
//! not here, a file or folder that is gone, a knife's text that is not in its file exactly once.
//! It names the need by its place in the item's own list, so the base can look again itself.
//! What it cannot look at it says nothing about ("not said" is never "fine").

use aib_timesave_api::{serve, Ask, Cannot, Need};
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::Path;

fn main() {
    std::process::exit(serve(|ask| {
        think(ask, &|name| {
            on_path(
                name,
                Path::new(&ask.root),
                std::env::var_os("PATH").as_deref(),
                std::env::var("PATHEXT").ok().as_deref(),
            )
        })
    }));
}

/// Is program `name` here: a path of its own, or a name in one of PATH's folders. On Windows a
/// name without an ending is tried with each of PATHEXT (`npm` is `npm.cmd`).
fn on_path(name: &str, root: &Path, path: Option<&OsStr>, ext: Option<&str>) -> bool {
    let here = |p: &Path| p.metadata().is_ok_and(|m| m.is_file());
    let tried = |p: &Path| {
        if !cfg!(windows) {
            return here(p);
        }
        (p.extension().is_some() && here(p))
            || ext.unwrap_or(".COM;.EXE;.BAT;.CMD").split(';').any(|e| {
                let mut n = p.as_os_str().to_owned();
                n.push(e);
                here(Path::new(&n))
            })
    };
    if name.contains('/') || name.contains('\\') {
        return tried(&root.join(name));
    }
    path.is_some_and(|p| std::env::split_paths(p).any(|d| tried(&d.join(name))))
}

fn think(ask: &Ask, has_program: &dyn Fn(&str) -> bool) -> Vec<Cannot> {
    let root = Path::new(&ask.root);
    // many knives cut one file: read once
    let mut texts: BTreeMap<&str, Option<String>> = BTreeMap::new();
    let mut programs: BTreeMap<&str, bool> = BTreeMap::new();
    let mut out = Vec::new();
    for i in &ask.items {
        for (need, n) in i.needs.iter().zip(0_u32..) {
            let missing = match need {
                Need::Program { name } => {
                    !*programs.entry(name).or_insert_with(|| has_program(name))
                }
                // only "is not there" is said; "may not be looked at" is not
                Need::Path { path } => root
                    .join(path)
                    .symlink_metadata()
                    .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound),
                Need::Once { file, text } => texts
                    .entry(file)
                    .or_insert_with(|| std::fs::read_to_string(root.join(file)).ok())
                    .as_ref()
                    .is_some_and(|t| t.matches(text.as_str()).count() != 1),
            };
            if missing {
                out.push(Cannot {
                    id: i.id.clone(),
                    need: n,
                });
                break;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use aib_timesave_api::{Item, V};

    #[test]
    fn what_is_missing_is_said_by_its_place_and_what_is_not_known_is_not() {
        let d = std::env::temp_dir().join(format!("ts-pre-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.rs"), "one two two").unwrap();
        let once = |t: &str| Need::Once {
            file: "a.rs".into(),
            text: t.into(),
        };
        let node = Need::Program {
            name: "node".into(),
        };
        let item = |id: &str, needs: Vec<Need>| Item {
            id: id.into(),
            stage: 0,
            files: vec![],
            needs,
            secs: None,
            last: None,
        };
        let ask = Ask {
            v: V,
            root: d.to_string_lossy().into_owned(),
            items: vec![
                item("fine", vec![node.clone(), once("one")]),
                item("twice", vec![node.clone(), once("two")]),
                item("gone", vec![once("three")]),
                item("no-php", vec![Need::Program { name: "php".into() }]),
                item(
                    "no-dir",
                    vec![Need::Path {
                        path: "node_modules".into(),
                    }],
                ),
                item(
                    "dir",
                    vec![Need::Path {
                        path: "a.rs".into(),
                    }],
                ),
                // a file that cannot be read: nothing is said
                item(
                    "unread",
                    vec![Need::Once {
                        file: "nope.rs".into(),
                        text: "x".into(),
                    }],
                ),
            ],
            changed: vec![],
            hosts: vec![],
            tree: None,
            env: None,
        };
        let said = think(&ask, &|n| n == "node");
        let got: Vec<(&str, u32)> = said.iter().map(|c| (c.id.as_str(), c.need)).collect();
        assert_eq!(
            got,
            [("twice", 1), ("gone", 0), ("no-php", 0), ("no-dir", 0)]
        );
        std::fs::remove_dir_all(&d).unwrap();
    }
}
