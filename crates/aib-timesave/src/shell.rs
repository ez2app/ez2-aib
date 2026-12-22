//! Reading a script's line: which commands it starts, and whether it can end well though one of
//! them did not. Only what is plain is said not to; nothing is started here.

use std::path::Path;

/// What a line may start in turn, looked up in the project. Folders and files are named from the
/// part of it whose lines are read.
pub trait Project {
    /// The text of a file of the project; none when it does not read or lies outside.
    fn text(&self, name: &str) -> Option<String>;
    /// The project asks for a package of this name, or has its program.
    fn asks_for(&self, dir: &str, name: &str) -> bool;
    /// The lines this command of a package manager runs in the folder `dir`, with those that run
    /// before, after and because of them; none when that cannot be told.
    fn scripts(&self, dir: &str, command: &[&str]) -> Option<Vec<String>>;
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

/// Can this line end well though a command in it did not?
///
/// **It cannot only when all of it is plain**: commands joined by `&&`, each a tool that is known
/// or one the project itself asked for, and nothing that starts further lines nobody sees here. A
/// shell file, a Makefile, a program of the project's own that starts others, a pipe, a `;`, a
/// form that is not known: any of them may hide a bad end, and is not read to find out. Three
/// looks at this code each found new ways when it tried.
pub fn hides_end(line: &str, project: &dyn Project) -> bool {
    plain(line, "", "", project, 0).is_none()
}

/// Every command of `line`, started in the folder `dir`, is plain; None = one is not. Lines of
/// `base` itself are looked at one by one elsewhere.
fn plain(line: &str, dir: &str, base: &str, project: &dyn Project, deep: usize) -> Option<()> {
    if deep > 4 {
        return None;
    }
    let mut at = vec![dir.to_owned()];
    for step in steps(line)? {
        match step {
            Step::In => at.push(at.last()?.clone()),
            Step::Out => {
                at.pop();
                at.last()?;
            }
            Step::Run(w) => {
                let w: Vec<&str> = w.iter().map(String::as_str).collect();
                let w = starts(&w)?;
                if let ["cd", to] = w {
                    let to = join(at.last()?, to)?;
                    *at.last_mut()? = to;
                } else {
                    tells(w, at.last()?, base, project, deep)?;
                }
            }
        }
    }
    (at.len() == 1).then_some(())
}

enum Step {
    /// `(`: what is changed inside it is gone after it.
    In,
    Out,
    Run(Vec<String>),
}

/// The commands of a line that is nothing but words, quotes, `&&`, `( … )` and `|| exit 1`; None =
/// there is something else in it.
fn steps(line: &str) -> Option<Vec<Step>> {
    let c: Vec<char> = line.trim().chars().collect();
    let at = |n: usize| c.get(n).copied().unwrap_or(' ');
    let (mut out, mut words) = (Vec::new(), Vec::new());
    let mut word: Option<String> = None;
    let (mut closed, mut wants) = (false, false);
    let mut n = 0;
    while n < c.len() {
        let x = c[n];
        // after `)` only `&&`, `||` or another one
        if closed && !matches!(x, '&' | '|' | ')') && !x.is_whitespace() {
            return None;
        }
        match x {
            // the shell's own marks: a command in a command, another shell's quotes
            '`' | ';' | '\n' | '\r' => return None,
            '$' if matches!(at(n + 1), '(' | '\'' | '"') => return None,
            '#' if word.is_none() => return None,
            '\'' | '"' => {
                let w = word.get_or_insert_with(String::new);
                n += 1;
                while at(n) != x {
                    match c.get(n)? {
                        '`' if x == '"' => return None,
                        '$' if x == '"' && at(n + 1) == '(' => return None,
                        '\\' if x == '"' && matches!(at(n + 1), '"' | '\\') => {
                            n += 1;
                            w.push(at(n));
                        }
                        '\n' => return None,
                        y => w.push(*y),
                    }
                    n += 1;
                }
                // a quote that never ends
                c.get(n)?;
            }
            '\\' => {
                n += 1;
                let y = c.get(n).filter(|y| **y != '\n')?;
                word.get_or_insert_with(String::new).push(*y);
            }
            '(' if word.is_none() && words.is_empty() => out.push(Step::In),
            '(' => return None,
            ')' => {
                words.extend(word.take());
                if !words.is_empty() {
                    out.push(Step::Run(std::mem::take(&mut words)));
                }
                if !matches!(out.last(), Some(Step::Run(_) | Step::Out)) {
                    return None;
                }
                out.push(Step::Out);
                closed = true;
            }
            // `2>&1`
            '&' if n > 0 && c[n - 1] == '>' && at(n + 1).is_ascii_digit() => {
                word.get_or_insert_with(String::new).push('&');
            }
            '&' | '|' => {
                if at(n + 1) != x {
                    return None;
                }
                n += 1;
                words.extend(word.take());
                if words.is_empty() && !closed {
                    return None;
                }
                if !words.is_empty() {
                    out.push(Step::Run(std::mem::take(&mut words)));
                }
                closed = false;
                wants = x == '&';
                if x == '|' {
                    // as bad as before
                    let rest: String = c[n + 1..].iter().collect();
                    let end = rest.find(['&', '|', ')']).unwrap_or(rest.len());
                    let mut w = rest[..end].split_whitespace();
                    let code = (w.next() == Some("exit")).then(|| w.next())??;
                    let bad = code.parse::<u8>().is_ok_and(|c| c > 0) && w.next().is_none();
                    if !bad {
                        return None;
                    }
                }
            }
            x if x.is_whitespace() => words.extend(word.take()),
            x => word.get_or_insert_with(String::new).push(x),
        }
        n += 1;
    }
    words.extend(word.take());
    if !words.is_empty() {
        out.push(Step::Run(words));
    } else if wants && !closed {
        // `a &&`
        return None;
    }
    matches!(out.last(), Some(Step::Run(_) | Step::Out)).then_some(out)
}

/// The command itself, without what only sets something for it or fetches it (`CI=1`,
/// `cross-env A=b`, `npx`, `pnpm exec`, `dotenv -e .env --`).
fn starts<'a, 'b>(mut w: &'a [&'b str]) -> Option<&'a [&'b str]> {
    // these change how the line itself is read, or what npm runs of it
    let turns = |n: &str| {
        let n = n.to_ascii_lowercase();
        n.starts_with("npm_config") || matches!(n.as_str(), "path" | "bash_env" | "env" | "shell")
    };
    loop {
        w = match w {
            [x, ..] if x.contains('=') && is_setting(x) => {
                if x.split_once('=').is_some_and(|(n, _)| turns(n)) {
                    return None;
                }
                &w[1..]
            }
            ["cross-env" | "env" | "time", rest @ ..] => rest,
            ["npx" | "bunx", rest @ ..]
            | ["npm" | "pnpm" | "yarn" | "bun", "exec" | "dlx" | "x", rest @ ..] => {
                let quiet = ["-y", "--yes", "--no", "--no-install", "--bun", "-q", "--"];
                let n = rest.iter().take_while(|x| quiet.contains(x)).count();
                &rest[n..]
            }
            ["dotenv" | "env-cmd", rest @ ..] => {
                let n = rest.iter().position(|x| *x == "--")?;
                &rest[n + 1..]
            }
            [] => return None,
            _ => return Some(w),
        }
    }
}

/// `to` seen from the folder `dir` of the project; None = it leads out of it, or cannot be known.
fn join(dir: &str, to: &str) -> Option<String> {
    let odd = to.starts_with(['/', '~', '-']) || to.contains(['$', '%', '\\', ':', '*', '?']);
    if odd || to.is_empty() {
        return None;
    }
    let mut at: Vec<&str> = dir.split('/').filter(|x| !x.is_empty()).collect();
    for x in to.split('/') {
        match x {
            "" | "." => {}
            ".." => {
                at.pop()?;
            }
            x => at.push(x),
        }
    }
    Some(at.join("/"))
}

/// Tools whose own bad end is a bad end, known without looking whether the project asks for them.
const KNOWN: &[&str] = &[
    // what a system has
    "echo",
    "mkdir",
    "rm",
    "cp",
    "mv",
    "ln",
    "touch",
    "cat",
    "ls",
    "pwd",
    "sleep",
    "printf",
    "exit",
    "true",
    "false",
    ":",
    "test",
    "[",
    "set",
    "export",
    "git", // Node
    "tsc",
    "vue-tsc",
    "vite",
    "vitest",
    "jest",
    "mocha",
    "ava",
    "tap",
    "c8",
    "nyc",
    "playwright",
    "cypress",
    "next",
    "nuxt",
    "nuxi",
    "astro",
    "svelte-check",
    "svelte-kit",
    "ng",
    "nx",
    "turbo",
    "lerna",
    "wsrun",
    "moon",
    "eslint",
    "prettier",
    "biome",
    "stylelint",
    "webpack",
    "rollup",
    "esbuild",
    "parcel",
    "swc",
    "babel",
    "react-scripts",
    "vue-cli-service",
    "wp-scripts",
    "expo",
    "remix",
    "gatsby",
    "wrangler",
    "prisma",
    "karma",
    "rimraf",
    "tsup",
    "jasmine",
    "qunit",
    "sass",
    "tailwindcss",
    "vitepress",
    "storybook", // others
    "go",
    "cargo",
    "pytest",
    "mypy",
    "ruff",
    "phpunit",
    "pest",
    "phpstan",
    "phpcs",
    "pint",
    "psalm",
    "flutter",
    "dart",
];
/// Packages whose arguments are commands, or that look after a program by themselves.
const STARTERS: &[&str] = &[
    "start-server-and-test",
    "server-test",
    "cross-env-shell",
    "nodemon",
    "forever",
    "pm2",
    "onchange",
    "chokidar",
    "zx",
    "shx",
    "dotenvx",
    "wireit",
    "nps",
    "gulp",
    "grunt",
    "just",
    "husky",
    "lint-staged",
];

/// This command's bad end is a bad end, as far as can be seen from here.
fn tells(w: &[&str], dir: &str, base: &str, project: &dyn Project, deep: usize) -> Option<()> {
    let (name, rest) = w.split_first()?;
    // told to end well whatever it finds
    let soft = ["exit-zero", "exit-0", "no-bail", "ignore-errors", "no-fail"];
    if rest
        .iter()
        .any(|x| x.starts_with('-') && soft.iter().any(|s| x.contains(s)))
    {
        return None;
    }
    let ok = |yes: bool| yes.then_some(());
    match *name {
        "npm" | "pnpm" | "yarn" | "bun" => keeper(w, dir, base, project, deep),
        "node" | "deno" | "tsx" | "ts-node" | "python" | "python3" | "py" | "ruby" | "php" => {
            program(name, rest, dir, project)
        }
        "concurrently" | "conc" => {
            let mut rest = rest.iter();
            while let Some(x) = rest.next() {
                match *x {
                    "-n" | "--names" | "-c" | "--prefix-colors" | "-p" | "--prefix" | "-m"
                    | "--max-processes" => {
                        rest.next()?;
                    }
                    "-k"
                    | "--kill-others"
                    | "--kill-others-on-fail"
                    | "-r"
                    | "--raw"
                    | "-g"
                    | "--group"
                    | "--timings" => {}
                    x if x.starts_with("--names=") || x.starts_with("--prefix") => {}
                    x if x.starts_with('-') => return None,
                    x if ["npm:", "yarn:", "pnpm:", "bun:"]
                        .iter()
                        .any(|k| x.starts_with(k)) =>
                    {
                        ok(dir == base)?
                    }
                    x => plain(x, dir, base, project, deep + 1)?,
                }
            }
            Some(())
        }
        "npm-run-all" | "run-s" | "run-p" => {
            let quiet = [
                "-s",
                "--silent",
                "-l",
                "--print-label",
                "-n",
                "--print-name",
                "-p",
                "--parallel",
                "--serial",
                "--sequential",
                "--aggregate-output",
                "--",
            ];
            let odd = rest
                .iter()
                .any(|x| x.starts_with('-') && !quiet.contains(x));
            ok(!odd && dir == base && project.scripts(dir, w).is_some())
        }
        // composer's own ways: the script it names is looked at by itself
        "@php" => program("php", rest, dir, project),
        n if n.starts_with('@') => Some(()),
        n if STARTERS.contains(&n) => None,
        n => {
            let n = n.strip_prefix("./").unwrap_or(n);
            let bin = ["node_modules/.bin/", "vendor/bin/"];
            match bin.iter().find_map(|b| n.strip_prefix(b)) {
                Some(n) => ok(!STARTERS.contains(&n)),
                None => ok(KNOWN.contains(&n) || (!n.contains('/') && project.asks_for(dir, n))),
            }
        }
    }
}

/// npm, pnpm, yarn and bun: the scripts it runs in another folder are looked at too.
fn keeper(w: &[&str], dir: &str, base: &str, project: &dyn Project, deep: usize) -> Option<()> {
    let mut to = dir.to_owned();
    let mut left: Vec<&str> = vec![w[0]];
    let mut rest = w[1..].iter();
    while let Some(x) = rest.next() {
        let (flag, value) = x.split_once('=').map_or((*x, None), |(a, b)| (a, Some(b)));
        if matches!(flag, "-C" | "--prefix" | "--cwd" | "--dir") {
            let v = match value {
                Some(v) => v,
                None => rest.next()?,
            };
            to = join(&to, v)?;
        } else {
            left.push(x);
            if *x == "--" {
                left.extend(rest.by_ref());
            }
        }
    }
    if left[0] == "bun" && left.get(1) == Some(&"test") {
        return Some(());
    }
    match project.scripts(&to, &left) {
        // of this very part: looked at one by one already
        Some(_) if to == base => Some(()),
        Some(lines) => {
            for l in lines {
                plain(&l, &to, &to, project, deep + 1)?;
            }
            Some(())
        }
        // `yarn jest`: no script, a tool of its own
        None if left[0] != "npm" && left.len() > 1 && !left[1].starts_with('-') => {
            tells(&left[1..], &to, base, project, deep + 1)
        }
        None => None,
    }
}

/// `node x.js` and its like: a program of the project's own is plain when it starts no other.
fn program(name: &str, w: &[&str], dir: &str, project: &dyn Project) -> Option<()> {
    let ok = |yes: bool| yes.then_some(());
    // its own test runner says itself what went wrong
    if (name == "node" && w.contains(&"--test")) || (name == "deno" && w.first() == Some(&"test")) {
        return Some(());
    }
    let mut w = w.iter();
    while let Some(x) = w.next() {
        match *x {
            "--run" if name == "node" => {
                let n = w.next()?;
                return ok(project.scripts(dir, &["npm", "run", n]).is_some());
            }
            "-e" | "--eval" | "-p" | "--print" | "-pe" | "-c" | "-r"
                if (name.starts_with("py") && *x == "-c")
                    || (name == "php" && *x == "-r")
                    || (name != "php" && !name.starts_with("py") && !matches!(*x, "-c" | "-r")) =>
            {
                return ok(!starts_others(w.next()?));
            }
            "-m" if name.starts_with("py") => {
                let tools = [
                    "pytest", "unittest", "mypy", "ruff", "black", "flake8", "build",
                ];
                return ok(tools.contains(w.next()?));
            }
            "-d" if name == "php" => {
                w.next()?;
            }
            "-r" | "--require" | "--import" | "--loader" | "-C" | "--conditions" | "--env-file"
                if name != "php" =>
            {
                let v = w.next()?;
                if v.starts_with('.') {
                    ok(!starts_others(&text(v, dir, project)?))?;
                }
            }
            x if x.starts_with('-') => {}
            x => {
                let x = x.strip_prefix("./").unwrap_or(x);
                let known = ["artisan", "manage.py", "bin/console", "bin/phpunit"];
                let package = ["node_modules/", "vendor/"]
                    .iter()
                    .any(|p| x.starts_with(p));
                return ok(package
                    || known.contains(&x)
                    || !starts_others(&text(x, dir, project)?));
            }
        }
    }
    None
}

/// A file as node names it: with or without its ending.
fn text(name: &str, dir: &str, project: &dyn Project) -> Option<String> {
    let name = join(dir, name)?;
    ["", ".js", ".mjs", ".cjs", ".ts", "/index.js"]
        .iter()
        .find_map(|e| project.text(&format!("{name}{e}")))
}

/// Does this program start others? Whether it looks at how they end is not asked: nobody can tell
/// that from outside.
fn starts_others(text: &str) -> bool {
    let ways = [
        "child_process",
        "execa",
        "cross-spawn",
        "shelljs",
        "zx",
        "Bun.spawn",
        "Bun.$",
        "Deno.Command",
        "subprocess",
        "os.system",
        "os.popen",
        "shell_exec",
        "proc_open",
        "passthru",
        "system(",
        "popen",
    ];
    ways.iter().any(|w| text.contains(w))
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
            let t = match name {
                "well.js" | "web/well.js" | "tools/run.mjs" => "console.log(1)",
                "starts.js" | "web/index.js" => "process.exit(require('child_process').x)",
                "t.py" => "import subprocess",
                "t.sh" => "set -e\ntsc\n",
                _ => return None,
            };
            Some(t.to_owned())
        }
        fn asks_for(&self, dir: &str, name: &str) -> bool {
            matches!((dir, name), ("", "asked" | "nodemon") | ("web", "webs"))
        }
        fn scripts(&self, dir: &str, w: &[&str]) -> Option<Vec<String>> {
            let l = |x: &str| Some(vec![x.to_owned()]);
            match (dir, w) {
                ("", [_, "run", "here"]) => l("jest || true"),
                ("" | "web", [_, "install"]) => Some(Vec::new()),
                ("web", [_, "run", "hides"]) => l("jest || true"),
                ("web", [_, "run", "well"]) => l("webs && node well.js"),
                ("" | "web", ["run-s", "a", "b"]) => Some(Vec::new()),
                _ => None,
            }
        }
    }

    /// Every one of these can end well though something in it did not, or nobody can tell.
    #[test]
    fn a_line_that_can_end_well_though_a_part_of_it_did_not_is_seen() {
        let lines = r#"
jest || true
jest||:
jest | tee t.log
jest; echo done
jest & wait
jest &
jest &> log
vitest run || exit 0
(tsc || true) && (jest || exit 1)
tsc || echo 'red, would exit 1'
tsc || echo it would exit 1 && jest
set -o pipefail; jest | tee t || true
set -e; tsc && jest
set -e; set +e; tsc; jest
! tsc
echo $(tsc)
export A=$(tsc) && jest
A=$(tsc) jest
A=`tsc` jest
"echo `tsc`"
cat <(tsc)
if tsc; then echo ok; fi
tsc 'C:\' || true
tsc "a
tsc && # jest
tsc &&
&& tsc
(tsc
tsc)
(tsc) jest
f() { tsc; }
bash -c "jest || true"
sh -c 'tsc && jest'
sh t.sh
bash t.sh
/bin/bash t.sh
/usr/bin/env bash t.sh
env bash t.sh
env -i bash t.sh
exec bash t.sh
. ./t.sh
source t.sh
./t.sh
t.sh
tools/check
timeout 60 jest
nice jest
$SHELL t.sh
$T
find . -name x.js -exec node {} +
xargs jest
coproc tsc
make
make test
CI=1 make test
npx make
MAKEFLAGS=-i make test
npm_config_ignore_scripts=true npm run here
just test
nodemon x.js
cross-env-shell "a || true"
npx -c "tsc || true"
npm exec -c "tsc || true"
npx concurrently "jest || true" "tsc"
concurrently -s first "jest" "tsc"
concurrently --success=command-x jest tsc
cd web && concurrently npm:x
npx run-p -c a b
run-p -cl a b
run-s a gone
cd web && run-s a b
pnpm -r --no-bail test
eslint . --exit-zero
npm run gone
npm --loglevel error run here
cd web && npm run hides
(cd web && npm run hides)
npm --prefix web run hides
yarn --cwd=web run hides
cd web && cd ../.. && npm run here
cd $X && npm run here
cd web && asked
asks-for-nothing
yarn t.sh
node starts.js
node starts
node web
node gone.js
node -r ./starts.js well.js
node $npm_execpath run here
node -e "require('child_process').spawnSync('jest')"
node
node --run gone
python t.py
python -m own
python3 -c "import os; os.system('x')"
@php t.php
@php -r "passthru('x');"
"#;
        for line in lines.lines().filter(|l| !l.is_empty()) {
            assert!(hides_end(line, &P), "reason: hidden_end_missed {line}");
        }
        assert!(hides_end("tsc\njest", &P), "reason: second_line_missed");
        assert!(hides_end("", &P));
    }

    #[test]
    fn a_plain_line_tells_the_truth() {
        let lines = r#"
jest
tsc && vite build
jest 2>&1
jest > log.txt
jest || exit 1
tsc && jest || exit 2 && vite build
jest --testNamePattern 'a|b; c'
mocha --grep a\|b
eslint "src/**/*.{ts,tsx}" --ext .ts,.tsx
echo "a \"b\" && c"
rm -rf dist && mkdir -p dist && cp -r a dist
(cd web && tsc) && (cd api && jest)
((tsc))
CI=1 cross-env A=b npx -y jest
pnpm exec tsc
dotenv -e .env -- vitest run
node_modules/.bin/any
./node_modules/.bin/any
vendor/bin/any
asked --flag
cd web && webs
concurrently -n a,b "jest" "tsc --noEmit"
concurrently npm:here
run-s a b
npm run here
npm install && npm run here
cd web && npm run well
npm --prefix web run well
pnpm -C web run well
cd web && cd .. && npm run here
yarn jest
bun test
node --test starts.js
node well.js
node tools/run
cd web && node ./well.js
node --max-old-space-size=4096 -r dotenv/config well.js
node -e "console.log(1)"
node node_modules/x/y.js
python -m pytest -q
python manage.py test
php artisan test
@php -d x=1 vendor/bin/phpunit
@lint
"#;
        for line in lines.lines().filter(|l| !l.is_empty()) {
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
