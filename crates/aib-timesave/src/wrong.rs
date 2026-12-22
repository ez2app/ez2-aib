//! Where it went wrong: the files and lines of this project that a command named in what it said.
//! Only the place is taken, never the words around it (they are the project's own, and may hold
//! anything); the whole output stays in a file of its own.

use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Spot {
    /// Relative to the project, with `/`.
    pub file: String,
    pub line: u32,
}

const SPOTS_MAX: usize = 5;
const LINES_MAX: usize = 20_000;

/// The first few places named, in the order they were said, each once. `dir`: the folder of the
/// project the command ran in; a name is looked for there first.
pub fn spots(output: &str, root: &Path, dir: &str) -> Vec<Spot> {
    let croot = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let mut out: Vec<Spot> = Vec::new();
    let mut elsewhere: Vec<(String, Option<String>)> = Vec::new();
    // go says a file by its name alone, and below it whose it is: `FAIL\tx/api\t0.1s`
    let lines: Vec<&str> = output.lines().take(LINES_MAX).collect();
    let mut package = "";
    let mut whose = vec![""; lines.len()];
    for (n, l) in lines.iter().enumerate().rev() {
        if let Some(p) = l.strip_prefix("FAIL\t").or(l.strip_prefix("ok  \t")) {
            package = p.split(['\t', ' ']).next().unwrap_or("");
        }
        whose[n] = package;
    }
    for (l, package) in lines.iter().zip(whose) {
        // one that passed says where it stands too
        let well = ["✓", "✔", "√", "ok "];
        if well.iter().any(|w| l.trim_start().starts_with(w)) {
            continue;
        }
        let mut found = Vec::new();
        // `File "tests/x.py", line 12`
        if let Some((f, rest)) = l
            .trim_start()
            .strip_prefix("File \"")
            .and_then(|r| r.split_once("\", line "))
        {
            found.extend(number(rest).map(|n| (f.to_owned(), n)));
        }
        let cut = |c: char| c.is_whitespace() || "\"'`<>[]{}|,".contains(c);
        for w in l.split(cut).filter(|w| !w.is_empty()) {
            found.extend(place(w));
        }
        for (f, line) in found {
            let at = root.join(dir);
            // `api/a_test.go` for `x/api`, by the longest end of it that has the file
            let of_go = || {
                let bare = f.ends_with(".go") && !f.contains('/');
                let mut end = bare.then_some(package);
                while let Some(p) = end.filter(|p| !p.is_empty()) {
                    if let Some(x) = ours(&f, &at.join(p), &croot) {
                        return Some(x);
                    }
                    end = p.split_once('/').map(|(_, r)| r);
                }
                None
            };
            let here = of_go().or_else(|| ours(&f, &at, &croot));
            let here = here.or_else(|| ours(&f, root, &croot));
            // said in a part of the project, seen from there
            let part = || match elsewhere.iter().find(|(n, _)| *n == f) {
                Some((_, p)) => p.clone(),
                None if elsewhere.len() == ELSEWHERE_MAX => None,
                None => {
                    let p = in_a_part(&f, root, &croot);
                    elsewhere.push((f.clone(), p.clone()));
                    p
                }
            };
            let Some(file) = here.or_else(part) else {
                continue;
            };
            let s = Spot { file, line };
            if !out.contains(&s) {
                out.push(s);
            }
            if out.len() == SPOTS_MAX {
                return out;
            }
        }
    }
    out
}

/// How many names are looked for in the parts, and how many folders are gone through for each.
const ELSEWHERE_MAX: usize = 20;
const FOLDERS_MAX: usize = 1_000;

/// `src/a.ts` when only one part of the project has it, not deeper than `apps/web/src/a.ts` and
/// one more; none when two do.
fn in_a_part(f: &str, root: &Path, croot: &Path) -> Option<String> {
    let odd = Path::new(f).is_absolute() || f.contains("..") || !f.contains('.');
    let (mut at, mut seen, mut out) = (vec![(root.to_path_buf(), 0)], 0, None);
    while let Some((dir, deep)) = at.pop().filter(|_| !odd) {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let own = !name.starts_with('.') && !crate::tree::not_source(&name);
            if !own || !e.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            seen += 1;
            if seen > FOLDERS_MAX {
                return None;
            }
            let one = ours(f, &e.path(), croot);
            if one.is_some() && out.is_some() {
                return None;
            }
            out = out.or(one);
            if deep < 2 {
                at.push((e.path(), deep + 1));
            }
        }
    }
    out
}

fn number(s: &str) -> Option<u32> {
    let n: String = s.chars().take_while(char::is_ascii_digit).collect();
    n.parse().ok().filter(|n| *n > 0)
}

/// `src/a.ts:12:5`, `(src/a.ts:12:5)`, `file:///x/src/a.ts:12`, `src/a.ts(12,5):`.
fn place(w: &str) -> Option<(String, u32)> {
    let w = w.trim_start_matches('(');
    let w = w.strip_prefix("file://").unwrap_or(w);
    // Windows: `C:\x\a.ts:12` has a colon of its own, and `/C:/x` in a URL a slash too many
    let drive = |w: &str| {
        let b = w.as_bytes();
        b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/')
    };
    let w = match w.strip_prefix('/') {
        Some(r) if drive(r) => r,
        _ => w,
    };
    let from = if drive(w) { 2 } else { 0 };
    let at = w[from..].find([':', '('])? + from;
    let line = number(&w[at + 1..])?;
    Some((w[..at].to_owned(), line))
}

/// `f` as a file of this project (not one of its installed packages).
fn ours(f: &str, root: &Path, croot: &Path) -> Option<String> {
    if f.is_empty() || f.len() > 1024 {
        return None;
    }
    let real = root.join(f).canonicalize().ok()?;
    let rel = real.strip_prefix(croot).ok()?;
    if !real.is_file() || rel.components().any(|c| c.as_os_str() == "node_modules") {
        return None;
    }
    Some(rel.to_str()?.replace('\\', "/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_of_this_project_are_found_in_each_form_and_others_are_not() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        for f in ["src/a.ts", "tests/b.py", "node_modules/x/i.js"] {
            let p = r.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "x").unwrap();
        }
        let abs = r.join("src/a.ts").to_string_lossy().into_owned();
        let out = format!(
            "    at Object.<anonymous> ({abs}:7:3)\n\
             at file://{abs}:8:1\n\
             src/a.ts(9,5): error TS2322\n\
               File \"tests/b.py\", line 12, in t\n\
             at x (node_modules/x/i.js:1:1) https://example.com:443/x /etc/hosts:1 nope.ts:3\n\
             src/a.ts:7:9 again"
        );
        let got: Vec<(String, u32)> = spots(&out, r, "")
            .into_iter()
            .map(|s| (s.file, s.line))
            .collect();
        let a = "src/a.ts".to_owned();
        assert_eq!(
            got,
            [
                (a.clone(), 7),
                (a.clone(), 8),
                (a, 9),
                ("tests/b.py".into(), 12)
            ]
        );
    }

    /// `a_test.go:3` said in `api/` is `api/a_test.go`, not the one of that name beside it.
    #[test]
    fn a_name_is_looked_for_where_the_command_ran() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("api")).unwrap();
        for f in ["a_test.go", "api/a_test.go"] {
            std::fs::write(d.path().join(f), "x").unwrap();
        }
        let of = |dir: &str| spots("    a_test.go:3: no", d.path(), dir)[0].file.clone();
        assert_eq!(of("api"), "api/a_test.go", "reason: other_file_said");
        assert_eq!(of(""), "a_test.go");
    }

    #[test]
    fn a_name_said_in_a_part_is_found_there_and_one_in_two_parts_is_not() {
        let d = tempfile::tempdir().unwrap();
        for f in ["apps/ui/src/a.ts", "apps/ui/src/b.ts", "apps/web/src/b.ts"] {
            let p = d.path().join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "x").unwrap();
        }
        let said = "✓ [chromium] › src/a.ts:9:1\napps/ui test: at src/a.ts:3:1\nsrc/b.ts:4";
        let got = spots(said, d.path(), "");
        let a = Spot {
            file: "apps/ui/src/a.ts".into(),
            line: 3,
        };
        assert_eq!(got, [a], "reason: wrong_place_said");
        for f in ["a_test.go", "api/a_test.go"] {
            std::fs::create_dir_all(d.path().join("api")).unwrap();
            std::fs::write(d.path().join(f), "x").unwrap();
        }
        let go = "    a_test.go:3: no\nFAIL\tx/y/api\t0.1s\n    a_test.go:4: no\nFAIL\tx/y\t0.1s";
        let got = spots(go, d.path(), "");
        let got: Vec<(&str, u32)> = got.iter().map(|s| (s.file.as_str(), s.line)).collect();
        assert_eq!(got, [("api/a_test.go", 3), ("a_test.go", 4)]);
    }

    #[test]
    fn a_windows_path_keeps_its_drive() {
        assert_eq!(place(r"C:\x\a.ts:12:3"), Some((r"C:\x\a.ts".into(), 12)));
        assert_eq!(place("file:///C:/x/a.ts:4"), Some(("C:/x/a.ts".into(), 4)));
        assert_eq!(place("C:"), None);
    }
}
