//! Reading a script's line: which commands it starts, and whether it can end well though one of
//! them did not. Only as far as that takes; nothing is started here.

use std::path::Path;

/// The commands of a line, each as its words. In quotes nothing parts two commands; a word that is
/// quoted whole comes without its quotes, and settings in front (`CI=1`, `cross-env A=b`) are left
/// off.
pub fn commands(line: &str) -> impl Iterator<Item = Vec<&str>> {
    let mut out: Vec<Vec<&str>> = vec![Vec::new()];
    let (mut from, mut quoted, mut skip) = (None::<usize>, None, false);
    for (n, c) in line.char_indices().chain([(line.len(), ';')]) {
        if skip {
            skip = false;
            continue;
        }
        let ends = n == line.len() || (quoted.is_none() && matches!(c, '&' | ';' | '|' | '\n'));
        if ends || (quoted.is_none() && c.is_whitespace()) {
            if let (Some(a), Some(w)) = (from.take(), out.last_mut()) {
                w.push(unquoted(&line[a..n]));
            }
            if ends {
                out.push(Vec::new());
            }
            continue;
        }
        from.get_or_insert(n);
        match (quoted, c) {
            (_, '\\') => skip = true,
            (Some(q), c) if c == q => quoted = None,
            (None, '"' | '\'' | '`') => quoted = Some(c),
            _ => {}
        }
    }
    out.into_iter()
        .map(|w| {
            let front = w.iter().take_while(|x| is_setting(x)).count();
            w[front..].to_vec()
        })
        .filter(|w| !w.is_empty())
}

fn unquoted(w: &str) -> &str {
    // as `package.json` has them on Windows: `\"a b\"`
    let w = w.strip_prefix('\\').unwrap_or(w);
    for q in ['"', '\''] {
        if let Some(x) = w.strip_prefix(q).and_then(|x| x.strip_suffix(q)) {
            return x.strip_suffix('\\').unwrap_or(x);
        }
    }
    w
}

fn is_setting(w: &str) -> bool {
    let named = |n: &str| {
        !n.is_empty()
            && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            && !n.starts_with(|c: char| c.is_ascii_digit())
    };
    matches!(w, "cross-env" | "env" | "time") || w.split_once('=').is_some_and(|(n, _)| named(n))
}

/// What parts of a line keep its end from telling the truth.
#[derive(Default)]
struct Ends {
    /// `x || true`
    or: bool,
    /// `x | tee log`
    pipe: bool,
    /// `x; y`, `x & y`
    list: bool,
}

fn ends(line: &str) -> Ends {
    let c: Vec<char> = line.trim().chars().collect();
    let mut out = Ends::default();
    let mut quoted = None;
    let mut n = 0;
    while n < c.len() {
        let next = c.get(n + 1).copied().unwrap_or(' ');
        match (quoted, c[n]) {
            (_, '\\') => n += 1,
            (Some(q), x) => {
                if x == q {
                    quoted = None;
                }
            }
            (None, x @ ('"' | '\'' | '`')) => quoted = Some(x),
            (None, '|') if next == '|' => {
                // `|| exit 1` says it all the same
                let rest: String = c[n + 2..].iter().collect();
                let mut codes = rest.split("exit ").skip(1);
                let bad = |r: &str| r.starts_with(|c: char| ('1'..='9').contains(&c));
                out.or |= !codes.any(bad);
                n += 1;
            }
            (None, '&') if next == '&' => n += 1,
            // `2>&1`; `&>` is a list where `sh` is no bash
            (None, '&') if n > 0 && c[n - 1] == '>' => {}
            (None, '|') => out.pipe = true,
            (None, '&') => out.list = true,
            (None, ';' | '\n') if n + 1 < c.len() => out.list = true,
            _ => {}
        }
        n += 1;
    }
    out
}

/// Can this line end well though a command in it did not? A shell gives on the end of the last
/// one of a pipe or a list, and of what stands after `||`. `read`: the text of a file of the
/// project, for a line that starts a shell script; one that does not read may hide anything.
pub fn hides_end(line: &str, read: &dyn Fn(&str) -> Option<String>) -> bool {
    let e = ends(line);
    let set = line.contains("pipefail");
    e.or || (e.pipe && !set) || (e.list && !only_sets(line)) || {
        commands(line).any(|w| hides_inside(&w, read))
    }
}

/// `set -e; x`: the first one only sets how the rest is run.
fn only_sets(line: &str) -> bool {
    let Some((first, rest)) = line.trim().split_once(';') else {
        return false;
    };
    // a failure in the middle of `a && b` does not stop it: well only at the end
    let and = rest.contains("&&");
    let alone = rest.replace("&&", "").contains('&');
    sets_e(first) && !alone && !(and && rest.contains(';'))
}

fn sets_e(line: &str) -> bool {
    let mut w = line.split_whitespace();
    w.next() == Some("set")
        && w.any(|x| {
            x == "errexit" || (x.starts_with('-') && !x.starts_with("--") && x.contains('e'))
        })
}

fn hides_inside(w: &[&str], read: &dyn Fn(&str) -> Option<String>) -> bool {
    if w.contains(&"--no-bail") {
        return true;
    }
    let runs = [
        "npx", "bunx", "exec", "dlx", "pnpm", "yarn", "--", "-y", "--yes",
    ];
    let n = w.iter().take_while(|x| runs.contains(x)).count();
    let w = &w[n.min(w.len() - 1)..];
    let flag = |x: &str, c: char| x.starts_with('-') && !x.starts_with("--") && x.contains(c);
    let file = |f: &str, e: bool| read(f).is_none_or(|t| script_hides(&t, e));
    match w {
        ["sh" | "bash" | "zsh" | "dash" | "ash", rest @ ..] => {
            let flags = rest
                .iter()
                .take_while(|x| x.starts_with(['-', '+']))
                .count();
            let (flags, rest) = rest.split_at(flags);
            let Some(first) = rest.first() else {
                return true;
            };
            if flags.iter().any(|x| flag(x, 'c')) {
                return hides_end(first, read);
            }
            file(first, flags.iter().any(|x| flag(x, 'e')))
        }
        [f, ..] if f.ends_with(".sh") || f.ends_with(".bash") => file(f, false),
        ["concurrently" | "conc", rest @ ..] => {
            let some = ["--success", "-s", "--success=first", "--success=last"];
            rest.iter().any(|x| some.contains(x))
                || rest.iter().any(|x| x.contains(' ') && hides_end(x, read))
        }
        ["npm-run-all" | "run-s" | "run-p", rest @ ..] => rest
            .iter()
            .any(|x| matches!(*x, "-c" | "--continue-on-error" | "-r" | "--race")),
        _ => false,
    }
}

/// Can this shell script end well though a command in it did not? One of several commands that is
/// not told to stop at the first bad one can.
fn script_hides(text: &str, mut e: bool) -> bool {
    e |= text.lines().next().is_some_and(|l| {
        let mut w = l.split_whitespace().skip(1);
        l.starts_with("#!") && w.any(|x| x.starts_with('-') && x.contains('e'))
    });
    let (mut some, mut and) = (0, false);
    let set = text.contains("pipefail");
    for l in text.lines().map(str::trim) {
        let quiet = ["#", "cd ", "echo ", "printf ", "export ", "set "];
        if l.is_empty() || quiet.iter().any(|q| l.starts_with(q)) {
            e |= sets_e(l) && some == 0;
            continue;
        }
        let is = ends(l);
        if is.or || (is.pipe && !set) || and {
            return true;
        }
        // stops nothing when it fails, and is well only as the last one
        and = l.contains("&&");
        some += 1;
    }
    // `echo done` after the only command is what it ends with
    let mut lines = text.lines().map(str::trim);
    let last = lines.rfind(|l| !l.is_empty() && !l.starts_with('#'));
    let talks = |l: &str| l.starts_with("echo ") || l.starts_with("printf ");
    !e && (some > 1 || (some == 1 && last.is_some_and(talks)))
}

/// A file of the project by the way a script names it; none for one that is not below `dir`.
pub fn own_file(dir: &Path, name: &str) -> Option<std::path::PathBuf> {
    let p = Path::new(name);
    let plain = |c: std::path::Component<'_>| {
        matches!(
            c,
            std::path::Component::Normal(_) | std::path::Component::CurDir
        )
    };
    p.components().all(plain).then(|| dir.join(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen() {
        let read = |f: &str| {
            let t = match f.trim_start_matches("./") {
                "bare.sh" => "#!/bin/sh\ntsc\nnode --test\n",
                "well.sh" => "#!/bin/sh\n# both\nset -eu\n\ncd web\ntsc\nnode --test\n",
                "shebang.sh" => "#!/bin/sh -e\ntsc\nnode --test\n",
                "one.sh" => "#!/bin/sh\ncd web\nexec node --test\n",
                "said.sh" => "tsc\necho done\n",
                "or.sh" => "set -e\ntsc || true\nnode --test\n",
                "late.sh" => "tsc\nset -e\nnode --test\n",
                "and.sh" => "set -e\ntsc && echo ok\nnode --test\n",
                "pipe.sh" => "set -e\njest | tee log\n",
                _ => return None,
            };
            Some(t.to_owned())
        };
        for line in [
            "jest || true",
            "jest||:",
            "jest | tee t.log",
            "jest; echo done",
            "jest & wait",
            "jest &",
            "vitest run || exit 0",
            "set -o pipefail; jest | tee t || true",
            "set -o pipefail; jest; echo done",
            "tsc &> log",
            "a\nb",
            "bash -c \"jest || true\"",
            "sh -c 'tsc; vite build'",
            "npx concurrently \"jest || true\" \"tsc\"",
            "concurrently -s first \"jest\" \"tsc\"",
            "run-p -c lint test",
            "pnpm -r --no-bail test",
            "bash bare.sh",
            "./bare.sh",
            "sh said.sh",
            "sh or.sh",
            "sh late.sh",
            "sh and.sh",
            "set -e; tsc && a; b",
            "sh pipe.sh",
            "CI=1 sh gone.sh",
        ] {
            assert!(hides_end(line, &read), "reason: hidden_end_missed {line}");
        }
        for line in [
            "jest",
            "tsc && vite build",
            "jest 2>&1",
            "jest || exit 1",
            "jest || (echo no && exit 1)",
            "jest --testNamePattern 'a|b; c'",
            r"mocha --grep a\|b",
            "set -o pipefail && jest | tee t.log",
            "set -e; tsc && jest",
            "jest;",
            "bash -c \"tsc && jest\"",
            "concurrently \"jest\" \"tsc\"",
            "run-s lint test",
            "sh well.sh",
            "bash -e bare.sh",
            "./shebang.sh",
            "sh one.sh",
        ] {
            assert!(
                !hides_end(line, &read),
                "reason: said_of_a_plain_line {line}"
            );
        }
    }

    #[test]
    fn a_line_is_read_as_the_shell_reads_it() {
        let c = |l| commands(l).collect::<Vec<_>>();
        assert_eq!(
            c("CI=1 cross-env A=b npm run x && jest -t 'a && b' | tee \"my log\""),
            [
                vec!["npm", "run", "x"],
                vec!["jest", "-t", "a && b"],
                vec!["tee", "my log"]
            ]
        );
        assert_eq!(c(r#"run-s \"check:*\""#), [["run-s", "check:*"]]);
        assert!(c(" A=1 ; ").is_empty());
        assert_eq!(own_file(Path::new("p"), "../x.sh"), None);
        assert_eq!(own_file(Path::new("p"), "/x.sh"), None);
        assert!(own_file(Path::new("p"), "./s/x.sh").is_some());
    }
}
