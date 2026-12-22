//! Reading a script's line: which commands it starts, and whether it can end well though one of
//! them did not. Only as far as that takes; nothing is started here.

use std::path::Path;

/// What a line may start in turn, looked up in the project.
pub trait Project {
    /// The text of a file of the project; none when it does not read or lies outside.
    fn text(&self, name: &str) -> Option<String>;
    /// This command calls a script of the project's own (`npm run x`), and that one hides its end.
    fn script_hides(&self, command: &[&str], deep: usize) -> bool;
}

/// The commands of a line, each as its words. In quotes nothing parts two commands; a word that is
/// quoted whole comes without its quotes. What stands in front and starts the rest as it is
/// (`CI=1`, `cross-env A=b`, `npx`, `dotenv --`) is left off, and so are brackets.
pub fn commands(line: &str) -> impl Iterator<Item = Vec<&str>> {
    let mut out: Vec<Vec<&str>> = vec![Vec::new()];
    let (mut from, mut quoted, mut skip) = (None::<usize>, None, false);
    for (n, c) in line.char_indices().chain([(line.len(), ';')]) {
        if skip && n < line.len() {
            skip = false;
            continue;
        }
        let ends = n == line.len() || (quoted.is_none() && matches!(c, '&' | ';' | '|' | '\n'));
        if ends || (quoted.is_none() && c.is_whitespace()) {
            if let (Some(a), Some(w)) = (from.take(), out.last_mut()) {
                w.extend(Some(word(&line[a..n])).filter(|w| !matches!(*w, "" | "{" | "}")));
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
        .map(|w| w[front(&w)..].to_vec())
        .filter(|w| !w.is_empty())
}

fn word(w: &str) -> &str {
    let w = w.trim_start_matches('(');
    let w = if w.contains('(') {
        w
    } else {
        w.trim_end_matches(')')
    };
    // as `package.json` has them on Windows: `\"a b\"`
    let w = w.strip_prefix('\\').unwrap_or(w);
    for q in ['"', '\''] {
        if let Some(x) = w.strip_prefix(q).and_then(|x| x.strip_suffix(q)) {
            return x.strip_suffix('\\').unwrap_or(x);
        }
    }
    w
}

/// How many words in front only start the rest.
fn front(w: &[&str]) -> usize {
    let mut n = 0;
    loop {
        let rest = &w[n..];
        let flags = |from: usize| {
            rest[from..]
                .iter()
                .take_while(|x| x.starts_with('-'))
                .count()
        };
        n += match rest {
            [x, _, ..] if is_setting(x) => 1,
            [x] if x.contains('=') && is_setting(x) => 1,
            ["npx" | "bunx", ..] if rest.len() > 1 + flags(1) => 1 + flags(1),
            ["npm" | "pnpm" | "yarn" | "bun", "exec" | "dlx" | "x", ..]
                if rest.len() > 2 + flags(2) =>
            {
                2 + flags(2)
            }
            ["dotenv" | "env-cmd" | "doppler" | "op", ..] => {
                match rest.iter().position(|x| *x == "--") {
                    Some(at) if at + 1 < rest.len() => at + 1,
                    _ => return n,
                }
            }
            _ => return n,
        };
    }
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
    /// `x; y`
    list: bool,
    /// `x & y`
    back: bool,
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
                n += 1;
                match says_no(&c[n + 1..]) {
                    Some(long) => n += long,
                    None => out.or = true,
                }
            }
            (None, '&') if next == '&' => n += 1,
            // `2>&1`; `&>` puts it behind where `sh` is no bash
            (None, '&') if n > 0 && c[n - 1] == '>' => {}
            (None, '|') => out.pipe = true,
            (None, '&') => out.back = true,
            (None, ';' | '\n') if n + 1 < c.len() => out.list = true,
            _ => {}
        }
        n += 1;
    }
    out
}

/// What stands after `||`: `exit 1`, or a group that ends with it. Then it is as bad as before;
/// how long it is.
fn says_no(rest: &[char]) -> Option<usize> {
    let t: String = rest.iter().collect();
    let bad = |t: &str| {
        let last = t.trim().trim_end_matches(';').rsplit([';', '&']).next();
        let mut w = last.unwrap_or("").split_whitespace();
        let code = (w.next() == Some("exit")).then(|| w.next()).flatten();
        code.is_some_and(|c| c.parse::<u8>().is_ok_and(|c| c > 0)) && w.next().is_none()
    };
    let first = t.trim_start().chars().next()?;
    let close = match first {
        '(' => ')',
        '{' => '}',
        _ => {
            let end = t.find([';', '&', '|', ')', '\n']).unwrap_or(t.len());
            return bad(&t[..end]).then(|| t[..end].chars().count());
        }
    };
    let (from, to) = (t.find(first)? + 1, t.find(close)?);
    let inner = t.get(from..to)?;
    let plain = !inner.contains(['(', '{', '"', '\'']) || !inner.contains("||");
    (plain && bad(inner)).then(|| t[..=to].chars().count())
}

/// Can this line end well though a command in it did not? A shell gives on the end of the last
/// one of a pipe or a list, and of what stands after `||`. Only what is understood is said to tell
/// the truth: a form that is not known here may hide anything.
pub fn hides_end(line: &str, project: &dyn Project) -> bool {
    hides(line, project, 0)
}

pub(crate) fn hides(line: &str, project: &dyn Project, deep: usize) -> bool {
    let e = ends(line);
    e.or || e.back || (e.pipe && !line.contains("pipefail")) || (e.list && !only_sets(line)) || {
        commands(line).any(|w| hides_inside(&w, project, deep))
    }
}

/// `set -e; x`: the first one only sets how the rest is run.
fn only_sets(line: &str) -> bool {
    let Some((first, rest)) = line.trim().split_once(';') else {
        return false;
    };
    // a failure in the middle of `a && b` does not stop it: well only at the end
    sets_e(first) && !(rest.contains("&&") && rest.contains(';'))
}

fn sets_e(line: &str) -> bool {
    let mut w = line.split_whitespace();
    w.next() == Some("set")
        && w.any(|x| {
            x == "errexit" || (x.starts_with('-') && !x.starts_with("--") && x.contains('e'))
        })
}

/// Words that begin a form of the shell's own.
const FORMS: &[&str] = &[
    "!", "if", "then", "else", "elif", "fi", "while", "until", "for", "do", "done", "case", "esac",
    "function", "trap", "eval", "select",
];

fn hides_inside(w: &[&str], project: &dyn Project, deep: usize) -> bool {
    let own = w[0].ends_with("()");
    if own || deep > 6 || w.contains(&"--no-bail") || FORMS.contains(&w[0]) {
        return true;
    }
    // `echo $(tsc)`: nobody looks at that one's end
    if w.iter().any(|x| x.contains("$(") || x.contains('`')) && !matches!(w[0], "cd" | "export") {
        return true;
    }
    let flag = |x: &str, c: char| x.starts_with('-') && !x.starts_with("--") && x.contains(c);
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
                return hides(first, project, deep + 1);
            }
            let e = flags.iter().any(|x| flag(x, 'e'));
            project
                .text(first)
                .is_none_or(|t| file_hides(&t, e, project, deep + 1))
        }
        [f, ..] if f.ends_with(".sh") || f.ends_with(".bash") => project
            .text(f)
            .is_none_or(|t| file_hides(&t, told_first(&t), project, deep + 1)),
        // a file of the project's own with no ending: a shell's when its first line says so
        [f, ..] if f.contains('/') => project.text(f).is_some_and(|t| {
            let first = t.lines().next().unwrap_or("");
            let shell = first.starts_with("#!") && first.contains("sh");
            shell && file_hides(&t, told_first(&t), project, deep + 1)
        }),
        ["concurrently" | "conc", rest @ ..] => {
            let some = ["--success", "-s", "--success=first", "--success=last"];
            rest.iter().any(|x| some.contains(x))
                || rest
                    .iter()
                    .any(|x| x.contains(' ') && hides(x, project, deep + 1))
        }
        ["make" | "gmake", rest @ ..] => make_hides(rest, project, deep + 1),
        // each may leave out a bad end in a file of its own form, which is not read here
        ["just" | "task" | "rake" | "gulp" | "grunt" | "mage" | "invoke" | "inv" | "tox" | "nox", ..] => {
            true
        }
        ["node" | "bun" | "deno" | "tsx" | "ts-node" | "python" | "python3" | "ruby" | "php", rest @ ..]
            if !rest.contains(&"--test") =>
        {
            let own = rest
                .iter()
                .find(|x| !x.starts_with('-') && !matches!(**x, "run"));
            own.and_then(|x| project.text(x))
                .is_some_and(|t| starts_and_forgets(&t))
        }
        ["npm-run-all" | "run-s" | "run-p", rest @ ..]
            if rest
                .iter()
                .any(|x| matches!(*x, "-c" | "--continue-on-error" | "-r" | "--race")) =>
        {
            true
        }
        _ => project.script_hides(w, deep + 1),
    }
}

/// A program of the project's own that starts others and nowhere speaks of how they ended.
fn starts_and_forgets(text: &str) -> bool {
    let has = |words: &[&str]| words.iter().any(|w| text.contains(w));
    has(&[
        "child_process",
        "Bun.spawn",
        "Deno.Command",
        "subprocess",
        "os.system",
        "shell_exec",
    ]) && !has(&[
        "execSync",
        "execFileSync",
        "status",
        "exit",
        "code",
        "check",
        "success",
        "catch",
    ])
}

/// Can `make` end well though a line of these targets did not? It stops at the first bad line,
/// but for one that begins with `-`; each line is read as one of a shell's own. What is made by a
/// rule that is not written out here is not known, and so may hide anything.
fn make_hides(w: &[&str], project: &dyn Project, deep: usize) -> bool {
    let names = ["GNUmakefile", "makefile", "Makefile"];
    let Some(text) = names.iter().find_map(|n| project.text(n)) else {
        return true;
    };
    let quiet = |x: &str| {
        !x.starts_with('-')
            || x.starts_with("-j")
            || matches!(x, "-s" | "--silent" | "--no-print-directory")
    };
    if !w.iter().all(|x| quiet(x)) {
        return true;
    }
    let text = text.replace("\\\n", " ");
    let other = [
        ".IGNORE",
        ".ONESHELL",
        "include ",
        "define ",
        "MAKEFLAGS",
        "SHELL",
    ];
    if other.iter().any(|x| text.contains(x)) {
        return true;
    }
    // by target: what it wants first, and its lines
    let mut rules: Vec<(&str, Vec<&str>, Vec<&str>)> = Vec::new();
    let mut open = 0;
    for l in text.lines() {
        if let Some(line) = l.strip_prefix('\t') {
            // the lines below a rule are of every target it names
            for r in &mut rules[open..] {
                r.2.push(line.trim());
            }
            continue;
        }
        let rule = l.split_once(':').filter(|(n, _)| {
            !l.starts_with(['#', ' ', '.']) && !n.contains('=') && !l.contains(":=")
        });
        if let Some((names, wants)) = rule {
            let (wants, line) = match wants.split_once(';') {
                Some((a, b)) => (a, Some(b.trim())),
                None => (wants, None),
            };
            let wants: Vec<&str> = wants.split_whitespace().filter(|x| *x != "|").collect();
            open = rules.len();
            for n in names.split_whitespace() {
                rules.push((n, wants.clone(), line.into_iter().collect()));
            }
        }
    }
    let targets = w.iter().filter(|x| !x.starts_with('-') && !x.contains('='));
    let mut left: Vec<&str> = targets.copied().collect();
    if left.is_empty() {
        left.extend(rules.first().map(|r| r.0));
    }
    let asked = left.len();
    let mut at = 0;
    while let Some(t) = left.get(at).copied() {
        let mut known = false;
        for (_, wants, lines) in rules.iter().filter(|r| r.0 == t) {
            known = true;
            for x in wants {
                if !left.contains(x) {
                    left.push(x);
                }
            }
            if lines.iter().any(|l| recipe_hides(l, project, deep)) {
                return true;
            }
        }
        // a file that is there needs no rule
        if !known && (at < asked || project.text(t).is_none()) {
            return true;
        }
        at += 1;
    }
    asked == 0
}

/// One line of a Makefile's recipe.
fn recipe_hides(line: &str, project: &dyn Project, deep: usize) -> bool {
    let bare = line.trim_start_matches(['@', '+', ' ']);
    if bare.starts_with('-') {
        return true;
    }
    // `$(MAKE) x` is make again; any other name of make's own stands for one plain word
    let mut line = bare.replace("$(MAKE)", "make").replace("${MAKE}", "make");
    for (open, close) in [("$(", ')'), ("${", '}')] {
        let mut from = 0;
        while let Some(a) = line[from..].find(open).map(|a| a + from) {
            // `$$(x)` is the shell's
            let shells = line[..a].ends_with('$');
            match line[a..].find(close).filter(|_| !shells) {
                Some(b) => line.replace_range(a..=a + b, "X"),
                None => from = a + open.len(),
            }
        }
    }
    hides(&line.replace("$$", "$"), project, deep + 1)
}

/// `#!/bin/sh -e`: counts only for a file that is started by its own name.
fn told_first(text: &str) -> bool {
    let first = text.lines().next().unwrap_or("");
    let mut w = first.split_whitespace().skip(1);
    first.starts_with("#!") && w.any(|x| x.starts_with('-') && x.contains('e'))
}

/// Can this shell file end well though a command in it did not? It cannot when it is told to stop
/// at the first bad one (`e`) and holds nothing but plain commands, or when it has one command and
/// nothing after it.
fn file_hides(text: &str, mut e: bool, project: &dyn Project, deep: usize) -> bool {
    let text = text.replace("\\\n", " ");
    let set = text.contains("pipefail");
    let (mut some, mut and, mut talk) = (0, false, false);
    for l in text.lines().map(str::trim) {
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let is = ends(l);
        if l.starts_with("set ") && !(is.or || is.pipe || is.back) {
            if l.contains(" +") {
                return true;
            }
            // later than the first command it says nothing of that one
            e |= sets_e(l) && some == 0;
            if !is.list && !l.contains("&&") {
                continue;
            }
        }
        if is.or || is.back || (is.pipe && !set) || (is.list && !e) {
            return true;
        }
        let quiet = |w: &Vec<&str>| {
            let sure = !w.iter().any(|x| x.contains("$(") || x.contains('`'));
            matches!(
                w[0],
                "cd" | "export" | "source" | "." | "unset" | "readonly" | "local"
            ) || (sure && matches!(w[0], "echo" | "printf" | "set" | "mkdir"))
        };
        let mut all = commands(l);
        if all.all(|w| quiet(&w)) {
            talk = true;
            continue;
        }
        if and || commands(l).any(|w| !quiet(&w) && hides_inside(&w, project, deep)) {
            return true;
        }
        // a failure in the middle of `a && b` stops nothing: well only as the last one
        and = l.contains("&&");
        talk = false;
        some += 1;
    }
    // `echo done` after the only command, or after `a && b`, is what it ends with
    (talk && some > 0 && (!e || and)) || (!e && some > 1)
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

    struct P;
    impl Project for P {
        fn text(&self, name: &str) -> Option<String> {
            let t = match name.trim_start_matches("./") {
                "bare.sh" => "#!/bin/sh\ntsc\nnode --test\n",
                "well.sh" => {
                    "#!/bin/sh\n# both\nset -euo pipefail\n\ncd \"$(dirname \"$0\")\"\nA=1\n\
                     tsc | tee log\nnpx vitest \\\n  run\necho done\n"
                }
                "shebang.sh" | "tools/check" => "#!/bin/sh -e\ntsc\nnode --test\n",
                "one.sh" => "#!/bin/sh\ncd web && exec node --test\n",
                "said.sh" => "tsc\necho done\n",
                "or.sh" => "set -e\ntsc || true\nnode --test\n",
                "late.sh" => "tsc\nset -e\nnode --test\n",
                "and.sh" => "set -e\ntsc && echo ok\nnode --test\n",
                "and-said.sh" => "set -e\ntsc && vite build\necho done\n",
                "pipe.sh" => "set -e\njest | tee log\n",
                "cd.sh" => "cd web && tsc\ncd ../api && node --test\n",
                "cd-or.sh" => "set -e\ncd web && tsc || true\n",
                "list.sh" => "tsc; node --test\n",
                "back.sh" => "set -e\ntsc &\nnode --test &\nwait\n",
                "plus.sh" => "set -e\nset +e\ntsc\nnode --test\n",
                "if.sh" => "set -e\nif tsc; then echo ok; fi\n",
                "not.sh" => "set -e\n! tsc\nnode --test\n",
                "own.sh" => "set -e\nall() {\ntsc\n}\nall\n",
                "calls.sh" => "set -e\nnpm run hides\nnode --test\n",
                "tools/run" => "#!/usr/bin/env bash\ntsc\nnode --test\n",
                "tools/js" => "#!/usr/bin/env node\na;b\n",
                "Makefile" => concat!(
                    "PY := python3\n.PHONY: all well\nall: well dash\n",
                    "well: src.txt types\n\t@echo first\n\t$(PY) -m pytest && \\\n",
                    "\t  $(PY) -m mypy .\ntypes:\n\ttsc\ndash:\n\t@-tsc\n\tnode --test\n",
                    "or two:\n\ttsc || true\nwants: or\n\tnode --test\n",
                    "again:\n\t$(MAKE) or\nagain-well:\n\t$(MAKE) well\n",
                    "shells:\n\techo $$(tsc)\nno-rule: gone.o\n\tnode --test\n",
                ),
                "src.txt" => "",
                "forgets.js" => "require('child_process').spawnSync('jest')",
                "looks.js" => "process.exit(require('child_process').spawnSync('jest').status)",
                _ => return None,
            };
            Some(t.to_owned())
        }
        fn script_hides(&self, w: &[&str], _: usize) -> bool {
            w == ["npm", "run", "hides"]
        }
    }

    #[test]
    fn a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen() {
        for line in [
            "jest || true",
            "jest||:",
            "jest | tee t.log",
            "jest; echo done",
            "jest & wait",
            "jest &",
            "vitest run || exit 0",
            "(tsc || true) && (jest || exit 1)",
            "tsc || echo 'red, would exit 1'",
            "tsc || echo it would exit 1 && jest",
            "set -o pipefail; jest | tee t || true",
            "set -o pipefail; jest; echo done",
            "tsc &> log",
            "a\nb",
            "! tsc",
            "echo $(tsc)",
            "if tsc; then echo ok; fi",
            "bash -c \"jest || true\"",
            "sh -c 'tsc; vite build'",
            "npx concurrently \"jest || true\" \"tsc\"",
            "concurrently -s first \"jest\" \"tsc\"",
            "npx run-p -c lint test",
            "pnpm -r --no-bail test",
            "npm run hides && jest",
            "bash bare.sh",
            "./bare.sh",
            "sh said.sh",
            "sh or.sh",
            "sh late.sh",
            "sh and.sh",
            "sh and-said.sh",
            "set -e; tsc && a; b",
            "sh pipe.sh",
            "sh cd.sh",
            "sh cd-or.sh",
            "sh list.sh",
            "sh back.sh",
            "sh plus.sh",
            "sh if.sh",
            "sh not.sh",
            "sh own.sh",
            "sh calls.sh",
            // the first line counts only when the file is started by its name
            "sh shebang.sh",
            "tools/run",
            "CI=1 sh gone.sh",
            "dotenv -e .env -- sh bare.sh",
            "make",
            "make dash",
            "make or",
            "make two",
            "make wants",
            "make again",
            "make shells",
            "make no-rule",
            "make gone",
            "make -i well",
            "make -C web well",
            "just test",
            "node forgets.js",
        ] {
            assert!(hides_end(line, &P), "reason: hidden_end_missed {line}");
        }
        for line in [
            "jest",
            "tsc && vite build",
            "jest 2>&1",
            "jest || exit 1",
            "jest || (echo no && exit 1)",
            "tsc || { echo no; exit 2; }",
            "jest --testNamePattern 'a|b; c'",
            r"mocha --grep a\|b",
            "set -o pipefail && jest | tee t.log",
            "set -e; tsc && jest",
            "jest;",
            "(cd web && tsc) && (cd api && jest)",
            "bash -c \"tsc && jest\"",
            "concurrently \"jest\" \"tsc\"",
            "run-s lint test",
            "sh well.sh",
            "bash -e bare.sh",
            "./shebang.sh",
            "tools/check",
            "tools/js",
            "node_modules/.bin/jest",
            "sh one.sh",
            "make well",
            "make -j4 types V=1 && jest",
            "make again-well",
            "node looks.js",
            "node --test forgets.js",
        ] {
            assert!(!hides_end(line, &P), "reason: said_of_a_plain_line {line}");
        }
    }

    #[test]
    fn a_line_is_read_as_the_shell_reads_it() {
        let c = |l| commands(l).collect::<Vec<_>>();
        assert_eq!(
            c("CI=1 cross-env A=b npm run x && npx -y jest -t 'a && b' | tee \"my log\""),
            [
                vec!["npm", "run", "x"],
                vec!["jest", "-t", "a && b"],
                vec!["tee", "my log"]
            ]
        );
        assert_eq!(c(r#"run-s \"check:*\""#), [["run-s", "check:*"]]);
        assert_eq!(c("(cd a && pnpm exec tsc)"), [vec!["cd", "a"], vec!["tsc"]]);
        assert_eq!(c("dotenv -e .env -- npm run a"), [["npm", "run", "a"]]);
        assert!(c(" A=1 ; ").is_empty());
        assert_eq!(own_file(Path::new("p"), "../x.sh"), None);
        assert_eq!(own_file(Path::new("p"), "/x.sh"), None);
        assert!(own_file(Path::new("p"), "./s/x.sh").is_some());
    }
}
