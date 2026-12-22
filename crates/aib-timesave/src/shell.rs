//! Reading a script's line: which commands it starts, and whether it can end well though one of
//! them did not. Only what is plain is said not to; nothing is started here.

use crate::detect::no_comments;
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::path::Path;

/// What a line may start in turn, looked up in the project. Folders and files are named from the
/// part of it whose lines are read; `dir` is empty for that one.
pub trait Project {
    /// The text of a file of the project; none when it does not read or lies outside.
    fn text(&self, name: &str) -> Option<String>;
    /// The lines of this script by name, with those run before and after it.
    fn lines(&self, dir: &str, name: &str) -> Option<Vec<(String, String)>>;
    /// Every script there.
    fn names(&self, dir: &str) -> Vec<String>;
    /// The folders `dir` names as its parts; none when not all of it was seen.
    fn parts(&self, dir: &str) -> Option<Vec<String>>;
    /// The folders below `dir` that hold a file of this name; none as above.
    fn holding(&self, dir: &str, file: &str) -> Option<Vec<String>>;
    /// The project asks for a package of this name or has its program: a real one, not one of its
    /// own that is only linked there. `vendor/bin/x` is one of composer's.
    fn package(&self, dir: &str, name: &str) -> bool;
    /// They are scripts of `composer.json`, not of `package.json`.
    fn composer(&self) -> bool {
        false
    }
    /// The setting that has what stands before and after a script left out, when there is one.
    fn leaves_out(&self, _dir: &str) -> Option<String> {
        None
    }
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

/// Can the script `name` end well though a command in it did not? If so, or if it cannot be told:
/// the line, and what of it nobody can see through (`test: jest || true  ← ||`).
///
/// **It cannot only when all of it is plain**: commands joined by `&&`, each a tool that is known
/// or one the project itself asked for, and every script it calls in turn just the same. A shell
/// file, a Makefile, a program of the project's own that starts others, a pipe, a `;`, a form or a
/// name that is not known: any of them may hide a bad end, and is not read to find out. Earlier
/// this code listed what is bad, and each new look at it found more.
pub fn hides_end(name: &str, project: &dyn Project) -> Option<String> {
    let look = Look {
        project,
        seen: RefCell::default(),
        deep: Cell::new(0),
    };
    look.script("", name).err()
}

/// Between a line and the word of it that cannot be seen through.
const HERE: &str = "  ← ";
/// Ok = plain; else what is not.
type Plain = Result<(), String>;

fn no<T>(word: &str) -> Result<T, String> {
    Err(word.to_owned())
}

fn when(yes: bool, word: &str) -> Plain {
    if yes {
        Ok(())
    } else {
        no(word)
    }
}

struct Look<'a> {
    project: &'a dyn Project,
    /// Scripts looked at already, `(folder, name)`: some call each other.
    seen: RefCell<BTreeSet<(String, String)>>,
    deep: Cell<usize>,
}

/// How many scripts may call each other.
const DEEP: usize = 30;

impl Look<'_> {
    /// Every line of this script, and of what npm runs before and after it.
    fn script(&self, dir: &str, name: &str) -> Plain {
        let Some(lines) = self.project.lines(dir, name) else {
            return no(name);
        };
        if !self.seen.borrow_mut().insert((dir.into(), name.into())) {
            return Ok(());
        }
        if self.deep.get() > DEEP {
            return no(name);
        }
        self.deep.set(self.deep.get() + 1);
        let bad = lines.iter().find_map(|(n, l)| {
            let left = self.project.leaves_out(dir).filter(|_| n != name);
            let e = left.or_else(|| self.line(l, dir).err())?;
            let at = if dir.is_empty() {
                String::new()
            } else {
                format!("{dir}: ")
            };
            // the innermost line is the one to change
            Some(if e.contains(HERE) {
                e
            } else {
                format!("{at}{n}: {l}{HERE}{e}")
            })
        });
        self.deep.set(self.deep.get() - 1);
        bad.map_or(Ok(()), Err)
    }

    fn line(&self, line: &str, dir: &str) -> Plain {
        let mut at = vec![dir.to_owned()];
        for step in steps(line)? {
            let here = at.last().cloned().ok_or(")")?;
            match step {
                Step::In => at.push(here),
                Step::Out => {
                    at.pop();
                }
                Step::Run(w) => {
                    let w: Vec<&str> = w.iter().map(String::as_str).collect();
                    let w = starts(&w)?;
                    if let ["cd", to] = w[..] {
                        at.pop();
                        at.push(join(&here, to)?);
                    } else {
                        self.tells(&w, &here)?;
                    }
                }
            }
        }
        when(at.len() == 1, "(")
    }

    /// Another command in the words of this one.
    fn inner(&self, w: &[&str], dir: &str) -> Plain {
        if self.deep.get() > DEEP {
            return no(w.first().unwrap_or(&""));
        }
        self.deep.set(self.deep.get() + 1);
        let r = starts(w).and_then(|w| self.tells(&w, dir));
        self.deep.set(self.deep.get() - 1);
        r
    }

    /// Is this command's bad end a bad end, as far as can be seen from here?
    fn tells(&self, w: &[&str], dir: &str) -> Plain {
        let Some((name, rest)) = w.split_first() else {
            return no("");
        };
        let flags = rest.iter().filter(|x| x.starts_with('-'));
        if let Some(x) = rest.iter().find(|x| soft(x)) {
            return no(x);
        }
        let composer = self.project.composer();
        match *name {
            "npm" | "pnpm" | "yarn" | "bun" => self.keeper(w, dir),
            "node" | "deno" | "tsx" | "ts-node" | "vite-node" | "babel-node" | "esno" | "jiti"
            | "python" | "python3" | "py" | "ruby" | "php" => self.program(name, rest, dir),
            "@php" if composer => self.program("php", rest, dir),
            "composer" | "@composer" => self.composer(rest, dir),
            // the second is `Composer\\Config::…`, read as a shell would
            "@putenv" | "ComposerConfig::disableProcessTimeout" if composer => Ok(()),
            n if composer && n.starts_with('@') => self.script(dir, &n[1..]),
            "concurrently" | "conc" => self.beside(rest, dir),
            "npm-run-all" | "npm-run-all2" | "run-s" | "run-p" => {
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
                ];
                for x in rest.iter().take_while(|x| **x != "--") {
                    if x.starts_with('-') {
                        when(quiet.contains(x), x)?;
                    } else {
                        // `build-only {@}`: the rest is handed on to it
                        self.like(dir, x.split(' ').next().unwrap_or(x))?;
                    }
                }
                Ok(())
            }
            "turbo" => self.turbo(rest, dir),
            "nx" => self.nx(rest, dir),
            // it goes by what nx.json wants first
            "lerna" => match rest {
                ["run", n, ..] => {
                    let set = self.settings(dir, "nx.json")?.unwrap_or_default();
                    let names = wanted(vec![n], &[set.get("targetDefaults")]);
                    let names: Vec<&str> = names.iter().map(String::as_str).collect();
                    self.parts(dir, &names, false)
                }
                _ => no(name),
            },
            "cargo" => {
                let own = [
                    "build", "test", "check", "clippy", "fmt", "nextest", "doc", "bench",
                ];
                let n = rest.iter().find(|x| !x.starts_with('+')).unwrap_or(name);
                when(own.contains(n), n)
            }
            "go" => {
                let own = ["build", "test", "vet", "fmt", "mod", "install"];
                let n = rest.first().unwrap_or(name);
                when(own.contains(n), n)
            }
            "dart" => {
                let n = rest.first().unwrap_or(name);
                when(*n != "run" && *n != "pub", n)
            }
            // they start what stands after them
            "c8" | "nyc" => match past(rest, COVERS)? {
                [] | ["report" | "check-coverage" | "merge", ..] => Ok(()),
                w => self.inner(w, dir),
            },
            "set" => when(rest.len() == 1 && rest[0].contains('='), name),
            "export" => {
                let turned = |x: &&str| x.split_once('=').is_none_or(|(n, _)| turns(n));
                when(!rest.iter().any(turned), name)
            }
            "git" => when(!rest.contains(&"-c"), name),
            "find" => when(!flags.clone().any(|x| x.contains("exec")), name),
            "shx" => when(rest.first().is_some_and(|x| SYSTEM.contains(x)), name),
            n => {
                // `tsup --onSuccess "…"`
                let then = |x: &&&str| {
                    let x = x.to_ascii_lowercase().replace('-', "");
                    x.starts_with("onsuccess") || x == "exec" || x.starts_with("exec=")
                };
                if let Some(x) = flags.clone().find(then) {
                    return no(x);
                }
                let path = n.strip_prefix("./").unwrap_or(n);
                let bin = path.strip_prefix("vendor/bin/");
                let word = n.starts_with(|c: char| c.is_ascii_alphanumeric()) && !n.contains('/');
                // `npx @scope/tool`
                let scoped = n.starts_with('@') && n.matches('/').count() == 1;
                if STARTERS.contains(&bin.unwrap_or(n)) {
                    return no(n);
                }
                if bin.is_none() && (SYSTEM.contains(&n) || KNOWN.contains(&n)) {
                    return Ok(());
                }
                // what nobody here knows, and looks as if it starts what stands after it
                if let Some(x) = hands_on(rest).filter(|_| !bin.is_some_and(|b| KNOWN.contains(&b)))
                {
                    return no(&format!("{n} {x}"));
                }
                let asked = bin.is_some() || word || scoped;
                let php = path.starts_with("vendor/");
                let name = if php { path } else { bin.unwrap_or(n) };
                when(asked && self.project.package(dir, name), n)
            }
        }
    }

    /// Scripts by a name or a pattern (`test:*`); one that names none is not known.
    fn like(&self, dir: &str, name: &str) -> Plain {
        let Some((first, rest)) = name.split_once('*') else {
            return self.script(dir, name);
        };
        let all = self.project.names(dir);
        let all: Vec<&String> = all.iter().filter(|n| n.starts_with(first)).collect();
        when(!all.is_empty() && rest.chars().all(|c| c == '*'), name)?;
        all.into_iter().try_for_each(|n| self.script(dir, n))
    }

    /// `concurrently npm:lint "npm run test"`
    fn beside(&self, w: &[&str], dir: &str) -> Plain {
        let valued = [
            "-n",
            "--names",
            "-c",
            "--prefix-colors",
            "-p",
            "--prefix",
            "-m",
            "--max-processes",
        ];
        let quiet = [
            "-k",
            "--kill-others",
            "--kill-others-on-fail",
            "-r",
            "--raw",
            "-g",
            "--group",
            "--timings",
        ];
        let mut w = w.iter();
        while let Some(x) = w.next() {
            let short = ["npm:", "yarn:", "pnpm:", "bun:"];
            let flag = x.split('=').next().unwrap_or(x);
            if x.starts_with('-') {
                when(valued.contains(&flag) || quiet.contains(x), x)?;
                if valued.contains(x) {
                    w.next();
                }
            } else if let Some(n) = short.iter().find_map(|k| x.strip_prefix(k)) {
                self.like(dir, n.split(' ').next().unwrap_or(n))?;
            } else {
                self.line(x, dir)?;
            }
        }
        Ok(())
    }

    /// These scripts in every part of the project, and in the folder itself. `some`: none has to
    /// have one of the name.
    fn parts(&self, dir: &str, names: &[&str], some: bool) -> Plain {
        let word = names.join(" ");
        let Some(mut dirs) = self.project.parts(dir) else {
            return no(&word);
        };
        dirs.push(dir.to_owned());
        let mut found = 0;
        for d in &dirs {
            for n in names {
                if self.project.lines(d, n).is_some() {
                    found += usize::from(d != dir);
                    self.script(d, n)?;
                }
            }
        }
        when(found > 0 || some, &word)
    }

    /// npm, pnpm, yarn and bun.
    fn keeper(&self, w: &[&str], dir: &str) -> Plain {
        let tool = w[0];
        let mut to = dir.to_owned();
        let (mut parts, mut some) = (false, false);
        let mut words: Vec<&str> = Vec::new();
        let mut rest = w[1..].iter();
        // npm reads its own flags up to `--`, the others up to the name of the script
        let more = |words: &[&str]| {
            tool == "npm" || words.iter().all(|x| matches!(*x, "run" | "run-script"))
        };
        while more(&words) {
            let Some(x) = rest.next() else {
                break;
            };
            let (flag, value) = x.split_once('=').map_or((*x, None), |(a, b)| (a, Some(b)));
            match flag {
                "--" => break,
                "-C" | "--prefix" | "--cwd" | "--dir" => {
                    let v = value.or_else(|| rest.next().copied()).ok_or(flag)?;
                    to = join(&to, v)?;
                }
                "-ws" | "--workspaces" | "-r" | "--recursive" => parts = true,
                "--filter" | "-F" | "--workspace" => {
                    value.or_else(|| rest.next().copied()).ok_or(flag)?;
                    parts = true;
                }
                "-w" if tool == "npm" => {
                    value.or_else(|| rest.next().copied()).ok_or(flag)?;
                    parts = true;
                }
                "--if-present" => some = true,
                "-s" | "--silent" | "-q" | "--quiet" | "--parallel" | "--stream" | "--bun"
                | "-y" | "--yes" => {}
                x if x.starts_with('-') => return no(x),
                _ if words.is_empty() && OWN.contains(x) => {
                    let what = rest.clone().any(|x| !x.starts_with('-'));
                    return self.packages(tool, x, &to, what);
                }
                _ => words.push(x),
            }
        }
        if self.project.composer() {
            // its scripts are in the other file
            return no(tool);
        }
        let run = matches!(words.first(), Some(&("run" | "run-script")));
        let words = &words[usize::from(run)..];
        let Some(n) = words.first().copied() else {
            // `yarn` alone gets the packages
            return when(tool == "yarn" && !run, tool);
        };
        let after: Vec<&str> = std::iter::once(n).chain(rest.copied()).collect();
        if tool == "yarn" && !run && matches!(n, "workspace" | "workspaces") {
            return self.yarn_parts(&after, &to);
        }
        if tool == "bun" && !run && matches!(n, "test" | "build") && !parts {
            return Ok(());
        }
        if tool != "npm" && !run && TAKEN.contains(&n) {
            return no(n);
        }
        // pnpm takes some of its own flags after the name too
        let ours = |x: &&&str| {
            let x = x.split('=').next().unwrap_or(x);
            matches!(x, "-r" | "--recursive" | "-C" | "--dir" | "--filter" | "-F")
        };
        let mut near = after[1..].iter().take_while(|x| **x != "--");
        if let Some(x) = near.find(ours).filter(|_| tool == "pnpm") {
            return no(x);
        }
        let n = match n {
            "t" | "tst" if !run && tool != "yarn" && tool != "bun" => "test",
            n => n,
        };
        if parts {
            return self.parts(&to, &[n], some);
        }
        if self.project.lines(&to, n).is_some() {
            return self.script(&to, n);
        }
        let file = n.contains('/') || n.rsplit_once('.').is_some_and(|(_, e)| e.len() < 4);
        match tool {
            "bun" if file => self.program("bun", &after, &to),
            // `yarn jest`: a tool
            "yarn" | "bun" => self.inner(&after, &to),
            "pnpm" if !run => self.inner(&after, &to),
            _ => no(n),
        }
    }

    /// `npm ci`, `yarn install`: no check, but some start scripts of the project. `what`: it is told
    /// which package.
    fn packages(&self, tool: &str, n: &str, dir: &str, what: bool) -> Plain {
        let has = |n: &str| self.project.lines(dir, n).is_some();
        // whether it is the tool's own command or this script hangs on the version of the tool
        if tool != "npm" && !self.project.composer() && has(n) {
            return no(n);
        }
        let then: &[&str] = match n {
            _ if self.project.composer() || what && n != "version" => &[],
            "install" | "ci" | "i" => &["preinstall", "install", "postinstall", "prepare"],
            "pack" => &["prepack", "prepare", "postpack"],
            "version" => &["preversion", "version", "postversion"],
            _ => &[],
        };
        let mut then = then.iter().filter(|n| has(n));
        then.try_for_each(|n| self.script(dir, n))
    }

    /// `yarn workspace web build`, `yarn workspaces foreach -A run build`
    fn yarn_parts(&self, w: &[&str], dir: &str) -> Plain {
        let w = match w {
            ["workspace", _, w @ ..] | ["workspaces", w @ ..] => w,
            _ => return no("workspace"),
        };
        let w = w.strip_prefix(&["foreach"]).unwrap_or(w);
        let valued = ["--from", "--include", "--exclude", "-j", "--jobs"];
        let w = past(w, &valued)?;
        let w = w.strip_prefix(&["run"]).unwrap_or(w);
        let n = w.first().ok_or("workspaces")?;
        self.parts(dir, &[n], false)
    }

    /// A settings file in JSON; `Ok(None)` = there is none.
    fn settings(&self, dir: &str, name: &str) -> Result<Option<Value>, String> {
        let file = if dir.is_empty() {
            name.to_owned()
        } else {
            format!("{dir}/{name}")
        };
        match self.project.text(&file) {
            None => Ok(None),
            Some(t) => match serde_json::from_str(&no_comments(&t)) {
                Ok(v) => Ok(Some(v)),
                Err(_) => no(name),
            },
        }
    }

    /// `turbo run build test`: the scripts of these names in every part, and those that turbo.json
    /// wants before them.
    fn turbo(&self, w: &[&str], dir: &str) -> Plain {
        let w = w.strip_prefix(&["run"]).unwrap_or(w);
        let w = w.split(|x| *x == "--").next().unwrap_or(w);
        let valued = [
            "--filter",
            "-F",
            "--concurrency",
            "--cache-dir",
            "--env-mode",
            "--log-order",
            "--output-logs",
            "--ui",
            "--log-prefix",
        ];
        let names = plain_words(w, &valued);
        when(!names.is_empty(), "turbo")?;
        let mut dirs = self.project.parts(dir).ok_or("turbo")?;
        dirs.insert(0, dir.to_owned());
        let mut sets = Vec::new();
        for d in &dirs {
            let set = self.settings(d, "turbo.json")?;
            let set = set.or(self.settings(d, "turbo.jsonc")?);
            // it does not start without one at the top
            when(d != dir || set.is_some(), "turbo.json")?;
            sets.extend(set);
        }
        let of = |s: &'_ Value| s.get("tasks").or(s.get("pipeline")).cloned();
        let sets: Vec<Option<Value>> = sets.iter().map(of).collect();
        let sets: Vec<Option<&Value>> = sets.iter().map(Option::as_ref).collect();
        let names = wanted(names, &sets);
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        self.parts(dir, &names, false)
    }

    /// The same for nx, whose parts may have their lines in a `project.json`.
    fn nx(&self, w: &[&str], dir: &str) -> Plain {
        let w = w.split(|x| *x == "--").next().unwrap_or(w);
        let mut names: Vec<&str> = Vec::new();
        match w {
            ["run-many" | "affected", rest @ ..] => {
                let mut on = false;
                for x in rest {
                    let (flag, value) = x.split_once('=').map_or((*x, None), |(a, b)| (a, Some(b)));
                    if x.starts_with('-') {
                        on = matches!(flag, "-t" | "--target" | "--targets");
                        names.extend(value.filter(|_| on).into_iter().flat_map(|v| v.split(',')));
                    } else if on {
                        names.extend(x.split(','));
                    }
                }
            }
            ["run", x, ..] => names.extend(x.split(':').nth(1)),
            ["exec", ..] => return no("exec"),
            // `nx affected:build`
            [x, ..] if !x.starts_with('-') => names.push(x.rsplit(':').next().unwrap_or(x)),
            _ => {}
        }
        when(!names.is_empty(), "nx")?;
        // every place that says what a target does: the top's defaults and each part's own
        let set = self.settings(dir, "nx.json")?.unwrap_or_default();
        let mut all: Vec<(String, String, Value)> = Vec::new();
        let mut add = |d: &str, file: &str, v: Option<&Value>| {
            all.extend(v.map(|v| (d.to_owned(), file.to_owned(), v.clone())));
        };
        add(dir, "nx.json", set.get("targetDefaults"));
        for file in ["project.json", "package.json"] {
            let mut dirs = self.project.holding(dir, file).ok_or("nx")?;
            dirs.push(dir.to_owned());
            for d in dirs {
                let p = self.settings(&d, file)?.unwrap_or_default();
                let p = if file == "package.json" {
                    p.get("nx").cloned().unwrap_or_default()
                } else {
                    p
                };
                add(&d, file, p.get("targets"));
            }
        }
        let sets: Vec<Option<&Value>> = all.iter().map(|x| Some(&x.2)).collect();
        let names = wanted(names, &sets);
        let mut found = false;
        for (d, file, targets) in &all {
            for t in names.iter().filter_map(|n| targets.get(n)) {
                found |= file != "nx.json";
                let file = if d.is_empty() {
                    file.clone()
                } else {
                    format!("{d}/{file}")
                };
                self.target(t, None, dir, d, &file)?;
            }
        }
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        self.parts(dir, &names, true)?;
        let dirs = self.project.parts(dir).unwrap_or_default();
        found |= dirs.iter().chain([&dir.to_owned()]).any(|d| {
            let mut n = names.iter();
            n.any(|n| self.project.lines(d, n).is_some())
        });
        // a plugin of nx finds targets of its own, by the settings of a tool that is known
        let plugins = set.get("plugins").and_then(Value::as_array);
        when(found || plugins.is_some_and(|p| !p.is_empty()), names[0])
    }

    /// What a target of nx starts, wherever in it that stands: `command`, `commands`, in its
    /// options or in one of its configurations. `d`: the part it is of.
    fn target(&self, v: &Value, cwd: Option<&str>, dir: &str, d: &str, file: &str) -> Plain {
        let o = match v {
            Value::Object(o) => o,
            Value::Array(a) => return a.iter().try_for_each(|v| self.target(v, cwd, dir, d, file)),
            _ => return Ok(()),
        };
        let cwd = o.get("cwd").and_then(Value::as_str).or(cwd);
        let line = |l: &str| {
            let at = match cwd {
                None => dir.to_owned(),
                Some(c) => join(dir, &c.replace("{projectRoot}", d))?,
            };
            self.line(l, &at).map_err(|e| {
                if e.contains(HERE) {
                    e
                } else {
                    format!("{file}: {l}{HERE}{e}")
                }
            })
        };
        for (k, v) in o {
            match (k.as_str(), v) {
                ("command", Value::String(l)) => line(l)?,
                ("commands", Value::Array(a)) => {
                    for l in a {
                        match l {
                            Value::String(l) => line(l)?,
                            l => self.target(l, cwd, dir, d, file)?,
                        }
                    }
                }
                ("script", Value::String(n)) => self.script(d, n)?,
                // a program of the project's own
                ("executor", Value::String(e)) => when(!e.starts_with('.'), e)?,
                (_, v) => self.target(v, cwd, dir, d, file)?,
            }
        }
        Ok(())
    }

    fn composer(&self, w: &[&str], dir: &str) -> Plain {
        let own = [
            "install",
            "update",
            "validate",
            "audit",
            "dump-autoload",
            "outdated",
        ];
        match w {
            [n, ..] if own.contains(n) => Ok(()),
            // its scripts are in the other file
            _ if !self.project.composer() => no("composer"),
            ["run" | "run-script", n, ..] => self.script(dir, n),
            [n, ..] => self.script(dir, n),
            [] => no("composer"),
        }
    }

    /// `node x.js` and its like: a program of the project's own is plain when it names no way to
    /// start others.
    fn program(&self, name: &str, w: &[&str], dir: &str) -> Plain {
        let python = name.starts_with("py");
        let alone = |t: &str, word: &str| match starts_others(name, t) {
            Some(way) => no(&format!("{word} ({way})")),
            None => Ok(()),
        };
        let text = |x: &str| match text(x, dir, self.project) {
            Some((file, t)) => {
                alone(&t, x)?;
                self.loads(name, &file, t)
            }
            None => no(x),
        };
        let w = match w {
            ["lint" | "fmt" | "check", ..] if name == "deno" => return Ok(()),
            ["run", w @ ..] if name == "deno" => w,
            w => w,
        };
        let js = !python && !matches!(name, "php" | "ruby");
        let mut w = w.iter();
        while let Some(x) = w.next() {
            let (flag, value) = x.split_once('=').map_or((*x, None), |(a, b)| (a, Some(b)));
            let mut value = || value.or_else(|| w.next().copied()).ok_or(flag);
            match flag {
                // its own test runner says itself what went wrong
                "--test" if name == "node" => return Ok(()),
                "test" if name == "deno" => return Ok(()),
                "--run" if name == "node" => return self.script(dir, value()?),
                "-m" if python => {
                    let tools = [
                        "pytest", "unittest", "mypy", "ruff", "black", "flake8", "build",
                    ];
                    let m = value()?;
                    return when(tools.contains(&m), m);
                }
                "-c" if python => return alone(value()?, flag),
                "-r" if name == "php" => return alone(value()?, flag),
                "-d" | "-c" if name == "php" => {
                    value()?;
                }
                "-X" | "-W" if python => {
                    value()?;
                }
                // of ts-node, tsx, vite-node, babel-node
                "-P" | "--project" | "-O" | "--compiler-options" if name == "ts-node" => {
                    value()?;
                }
                "--tsconfig" if name == "tsx" => {
                    value()?;
                }
                "-c" | "--config" if name == "vite-node" => {
                    value()?;
                }
                "--config-file" | "--presets" | "--extensions" | "-x" if name == "babel-node" => {
                    value()?;
                }
                "-e" | "--eval" | "-p" | "--print" | "-pe" if !python && name != "php" => {
                    return alone(value()?, flag)
                }
                "-r"
                | "--require"
                | "--import"
                | "--loader"
                | "--experimental-loader"
                | "-C"
                | "--conditions"
                | "--env-file"
                | "--env-file-if-exists"
                    if js =>
                {
                    let v = value()?;
                    if v.starts_with('.') && !flag.starts_with("--env") {
                        text(v)?;
                    }
                }
                // one that is not known may take the next word with it, and that is then no program
                _ if x.starts_with('-') => {
                    let known = QUIET_OF_PROGRAMS.contains(&flag)
                        || flag.starts_with("--no-")
                        || flag.starts_with("--experimental-")
                        || (js && flag.starts_with("--allow-"));
                    when(known || x.contains('='), x)?;
                }
                _ => {
                    let x = x.strip_prefix("./").unwrap_or(x);
                    let known = ["artisan", "manage.py", "bin/console", "bin/phpunit"];
                    // of the top's packages too, seen from a part
                    let mut up = x;
                    while let Some(rest) = up.strip_prefix("../") {
                        up = rest;
                    }
                    let packages = ["node_modules/", "vendor/"];
                    let package = packages.iter().any(|p| up.starts_with(p));
                    let x = if package { up } else { x };
                    let more: Vec<&str> = w.copied().collect();
                    return if package {
                        // as if it had been called by its name
                        let own = whose(x);
                        if let Some(n) = own.iter().find(|n| SEEN_THROUGH.contains(n)) {
                            let all: Vec<&str> = [*n].into_iter().chain(more).collect();
                            return self.inner(&all, dir);
                        }
                        when(!own.iter().any(|n| STARTERS.contains(n)), own[1])?;
                        let known = own.iter().any(|n| KNOWN.contains(n));
                        hands_on(&more).filter(|_| !known).map_or(Ok(()), no)
                    } else if known.contains(&x) {
                        Ok(())
                    } else {
                        text(x)
                    };
                }
            }
        }
        no(name)
    }
}

impl Look<'_> {
    /// The project's own files that this one loads, and those that they load: one of them may be
    /// what starts others. One that is not there is not asked about: the program would say so.
    fn loads(&self, with: &str, file: &str, t: String) -> Plain {
        let mut seen = BTreeSet::from([file.to_owned()]);
        let mut way = vec![(file.to_owned(), t)];
        while let Some((file, t)) = way.pop() {
            let dir = file.rsplit_once('/').map_or("", |(d, _)| d);
            let names = loaded(with, &t);
            if names.len() > NAMES_MAX {
                return no(&file);
            }
            for n in names {
                let Some((file, t)) = text(&n, dir, self.project) else {
                    continue;
                };
                if !seen.insert(file.clone()) {
                    continue;
                }
                if let Some(way) = starts_others(with, &t) {
                    return no(&format!("{file} ({way})"));
                }
                if seen.len() > LOADS_MAX {
                    return no(&file);
                }
                way.push((file, t));
            }
        }
        Ok(())
    }
}

/// How many files a program may load that are looked at.
const LOADS_MAX: usize = 300;
/// How many names in one of them may be asked for.
const NAMES_MAX: usize = 5_000;

/// The files a program names to load, seen from its own folder: `require("./a")`,
/// `from "../a.js"`, `from util import x`, `require __DIR__ . '/a.php'`.
fn loaded(with: &str, t: &str) -> Vec<String> {
    let mut out = Vec::new();
    if with.starts_with("py") {
        for l in t.lines().map(str::trim) {
            let mut w = l.split_whitespace();
            let first = w.next();
            // `from a.b import c, d`: `c` is a name in `a/b.py`, or `a/b/c.py`
            let (from, names) = match first {
                Some("from") => {
                    let names = l.split_once(" import ").map_or("", |(_, n)| n);
                    (w.next().unwrap_or(""), names)
                }
                Some("import") => ("", l["import".len()..].trim()),
                _ => continue,
            };
            let from = from.trim_start_matches('.').replace('.', "/");
            let names = names.split([',', '(', ')']).map(|n| {
                let n = n.split_whitespace().next().unwrap_or("").replace('.', "/");
                format!("{from}/{n}")
            });
            for path in names.chain([from.clone()]) {
                let path = path.trim_matches('/');
                if !path.is_empty() {
                    out.push(format!("{path}.py"));
                    out.push(format!("{path}/__init__.py"));
                }
            }
        }
        return out;
    }
    // `path.join(__dirname, "run")`: any word may be one
    let made = ["__dirname", "import.meta", "dirname("]
        .iter()
        .any(|w| t.contains(w));
    for q in ['"', '\'', '`'] {
        for (n, s) in t.split(q).enumerate() {
            let js = s.starts_with("./") || s.starts_with("../") || matches!(s, "." | "..");
            let js = js || made && !s.is_empty() && !s.contains(char::is_whitespace);
            let php = with == "php" && s.ends_with(".php");
            // what stands in quotes, whichever half of them it is: a file of that name is there
            // or not
            if n > 0 && s.len() < 200 && !s.contains('\n') && (js || php) {
                out.push(format!("./{}", s.trim_start_matches('/')));
            }
        }
    }
    out
}

/// The words of a tool that are no flags and no values of one.
fn plain_words<'a>(w: &[&'a str], valued: &[&str]) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut w = w.iter();
    while let Some(x) = w.next() {
        if valued.contains(x) {
            w.next();
        } else if !x.starts_with('-') {
            out.push(*x);
        }
    }
    out
}

/// Told to end well whatever it finds: `--exit-zero`, `--no-exit-code`,
/// `ignore_errors_on_exit`.
fn soft(x: &str) -> bool {
    let words = [
        "exit-zero",
        "exit-0",
        "no-bail",
        "ignore-errors",
        "no-fail",
        "no-exit-code",
        "suppress-exit",
        "on-exit",
    ];
    let low = x.to_ascii_lowercase().replace('_', "-");
    // a file may have such a name
    let flag = x.starts_with('-') || !x.contains(['/', '.', ' ']);
    flag && words.iter().any(|s| low.contains(s))
}

/// What looks like a command in the words of a tool: `-- npm run x`, `"npm run x"`, `exec …`.
fn hands_on<'a>(w: &[&'a str]) -> Option<&'a str> {
    let last = w.len().saturating_sub(1);
    let mut all = w.iter().enumerate();
    all.find(|(n, x)| {
        let word = !x.starts_with('-') && x.contains(' ');
        word || **x == "--" && *n < last
            || matches!(**x, "exec" | "run")
            || x.ends_with(":exec")
            || x.ends_with(":run")
    })
    .map(|(_, x)| *x)
}

/// These tasks and those they want first, as `turbo.json` and `nx.json` say (`dependsOn`).
fn wanted(names: Vec<&str>, tasks: &[Option<&Value>]) -> BTreeSet<String> {
    let mut all: BTreeSet<String> = names.into_iter().map(str::to_owned).collect();
    let own = |k: &str| k.rsplit('#').next().unwrap_or(k).to_owned();
    loop {
        let more: BTreeSet<String> = tasks
            .iter()
            .filter_map(|t| t.and_then(Value::as_object))
            .flatten()
            .filter(|(k, _)| all.contains(&own(k)))
            .flat_map(|(_, t)| {
                let lists = [t.get("dependsOn"), t.get("with")];
                let lists = lists.into_iter().filter_map(|l| l?.as_array()).flatten();
                // nx has defaults by what does the work too: `"@nx/js:tsc": { … }`
                lists.chain(t.get("executor"))
            })
            .filter_map(|d| d.as_str().or(d.get("target").and_then(Value::as_str)))
            .filter(|d| !d.starts_with('$'))
            .map(|d| own(d.trim_start_matches('^')))
            .collect();
        let was = all.len();
        all.extend(more);
        if all.len() == was {
            return all;
        }
    }
}

/// What stands after a tool's own flags. `valued`: those that take the next word with them. One
/// that is not known may take it or not.
fn past<'a, 'b>(mut w: &'a [&'b str], valued: &[&str]) -> Result<&'a [&'b str], String> {
    while let [x, rest @ ..] = w {
        w = match *x {
            "--" => return Ok(rest),
            x if valued.contains(&x) => match rest {
                // `dotenv -c -- jest`
                ["--", ..] | [] => rest,
                [_, rest @ ..] => rest,
            },
            x if QUIET.contains(&x) || x.starts_with("--no-") => rest,
            x if x.starts_with("--") && x.contains('=') => rest,
            x if x.starts_with('-') => return no(x),
            _ => return Ok(w),
        };
    }
    Ok(w)
}

/// Flags of c8, nyc, dotenv, env-cmd and `yarn workspaces` that take no word with them.
const QUIET: &[&str] = &[
    "-a",
    "--all",
    "--check-coverage",
    "--clean",
    "--skip-full",
    "-s",
    "--silent",
    "--per-file",
    "--exclude-after-remap",
    "--cache",
    "--100",
    "-o",
    "--override",
    "--fallback",
    "--verbose",
    "-A",
    "-R",
    "-W",
    "-p",
    "--parallel",
    "-i",
    "--interlaced",
    "-t",
    "--topological",
    "--topological-dev",
    "-pt",
    "-pi",
    "-pv",
    "-v",
    "-Apt",
    "-Ap",
    "-At",
    "-ptv",
    "--since",
];
/// The same of node, tsx, deno, python, php and their like.
const QUIET_OF_PROGRAMS: &[&str] = &[
    "--enable-source-maps",
    "--trace-warnings",
    "--trace-deprecation",
    "--throw-deprecation",
    "--pending-deprecation",
    "--trace-uncaught",
    "--expose-gc",
    "--expose_gc",
    "--harmony",
    "--preserve-symlinks",
    "--preserve-symlinks-main",
    "--transpile-only",
    "-T",
    "--esm",
    "--files",
    "--pretty",
    "--swc",
    "-A",
    "--unstable",
    // python, php, ruby
    "-u",
    "-B",
    "-O",
    "-OO",
    "-E",
    "-I",
    "-n",
    "-q",
    "-w",
    "-f",
];

/// What npm, pnpm, yarn and bun do themselves; none of it is a check.
const OWN: &[&str] = &[
    "install", "ci", "i", "audit", "pack", "version", "rebuild", "dedupe", "prune", "ls",
    "outdated",
];
/// Names of scripts that yarn, pnpm or bun may take for a command of their own.
const TAKEN: &[&str] = &[
    "check", "import", "link", "unlink", "list", "info", "config", "cache", "create", "node",
    "bin", "why", "add", "remove", "publish", "deploy", "init", "up", "update", "upgrade", "patch",
    "store", "server", "setup", "env", "doctor", "fetch", "root", "licenses", "help", "pm",
];

/// Flags of c8 and nyc that take a word with them.
const COVERS: &[&str] = &[
    "-r",
    "--reporter",
    "-x",
    "--exclude",
    "-n",
    "--include",
    "-o",
    "--reports-dir",
    "--report-dir",
    "--temp-directory",
    "-c",
    "--config",
    "--extension",
    "--lines",
    "--functions",
    "--branches",
    "--statements",
];

enum Step {
    /// `(`: what is changed inside it is gone after it.
    In,
    Out,
    Run(Vec<String>),
}

/// The commands of a line that is nothing but words, quotes, `&&`, `( … )` and `|| exit 1`; else
/// the mark that is something more.
fn steps(line: &str) -> Result<Vec<Step>, String> {
    let c: Vec<char> = line.trim().chars().collect();
    let at = |n: usize| c.get(n).copied().unwrap_or(' ');
    let bad = |n: usize| Err(at(n).to_string());
    let (mut out, mut words) = (Vec::new(), Vec::new());
    let mut word: Option<String> = None;
    let (mut closed, mut wants) = (false, false);
    let (mut open, mut n) = (0_usize, 0);
    while n < c.len() {
        let x = c[n];
        // after `)` only `&&`, `||` or another one
        if closed && !matches!(x, '&' | '|' | ')') && !x.is_whitespace() {
            return bad(n);
        }
        match x {
            // the shell's own marks: a command in a command, another shell's quotes
            '\n' | '\r' => return no("⏎"),
            '`' | ';' => return bad(n),
            '$' if matches!(at(n + 1), '(' | '\'' | '"') => return no("$("),
            '#' if word.is_none() => return bad(n),
            '\'' | '"' => {
                let from = n;
                let w = word.get_or_insert_with(String::new);
                n += 1;
                while at(n) != x {
                    match c.get(n) {
                        // a quote that never ends
                        None => return bad(from),
                        Some('`') if x == '"' => return bad(n),
                        Some('$') if x == '"' && at(n + 1) == '(' => return no("$("),
                        Some('\\') if x == '"' && matches!(at(n + 1), '"' | '\\') => {
                            n += 1;
                            w.push(at(n));
                        }
                        Some('\n') => return no("⏎"),
                        Some(y) => w.push(*y),
                    }
                    n += 1;
                }
            }
            '\\' => {
                n += 1;
                match c.get(n) {
                    Some(y) if *y != '\n' => word.get_or_insert_with(String::new).push(*y),
                    _ => return no("\\"),
                }
            }
            '(' if word.is_none() && words.is_empty() => {
                open += 1;
                out.push(Step::In);
            }
            '(' => return bad(n),
            ')' => {
                words.extend(word.take());
                if !words.is_empty() {
                    out.push(Step::Run(std::mem::take(&mut words)));
                }
                if !matches!(out.last(), Some(Step::Run(_) | Step::Out)) {
                    return bad(n);
                }
                out.push(Step::Out);
                if open == 0 {
                    return bad(n);
                }
                open -= 1;
                closed = true;
            }
            // `2>&1`
            '&' if n > 0 && c[n - 1] == '>' && at(n + 1).is_ascii_digit() => {
                word.get_or_insert_with(String::new).push('&');
            }
            '&' | '|' => {
                if at(n + 1) != x {
                    return bad(n);
                }
                n += 1;
                words.extend(word.take());
                if words.is_empty() && !closed {
                    return bad(n);
                }
                if !words.is_empty() {
                    out.push(Step::Run(std::mem::take(&mut words)));
                }
                closed = false;
                wants = x == '&';
                if x == '|' {
                    // as bad as before
                    let ends = |x: &&char| !matches!(x, '&' | '|' | ')');
                    let rest: String = c[n + 1..].iter().take_while(ends).collect();
                    let mut w = rest.split_whitespace();
                    let exit = w.next() == Some("exit");
                    let code = w.next().and_then(|c| c.parse::<u8>().ok()).unwrap_or(0);
                    if !exit || code == 0 || w.next().is_some() {
                        return no("||");
                    }
                    n += rest.chars().count();
                    closed = true;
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
        return no("&&");
    }
    match out.last() {
        Some(Step::Run(_) | Step::Out) => Ok(out),
        _ => no(""),
    }
}

/// These change how the line itself is read, or what npm runs of it.
fn turns(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with("npm_config") || matches!(n.as_str(), "path" | "bash_env" | "env" | "shell")
}

/// The command itself, without what only sets something for it or fetches it (`CI=1`,
/// `cross-env A=b`, `npx`, `pnpm exec`, `dotenv -e .env --`).
fn starts<'b>(w: &[&'b str]) -> Result<Vec<&'b str>, String> {
    let mut w = w.to_vec();
    loop {
        if let Some(x) = w.first_mut() {
            *x = bare(x);
        }
        let n = match &w[..] {
            [x, ..] if x.contains('=') && is_setting(x) => {
                if x.split_once('=').is_some_and(|(n, _)| turns(n)) {
                    return no(x);
                }
                1
            }
            ["cross-env" | "env" | "time", ..] => 1,
            ["npx" | "bunx", rest @ ..]
            | ["npm" | "pnpm" | "yarn" | "bun", "exec" | "dlx" | "x", rest @ ..] => {
                let quiet = ["-y", "--yes", "--no", "--no-install", "--bun", "-q", "--"];
                let n = rest.iter().take_while(|x| quiet.contains(x)).count();
                w.len() - rest.len() + n
            }
            ["dotenv" | "env-cmd", rest @ ..] | ["dotenvx", "run", rest @ ..] => {
                let valued = ["-e", "-f", "-v", "-c", "--file", "--environments", "-r"];
                w.len() - past(rest, &valued)?.len()
            }
            [] => return no("="),
            _ => return Ok(w),
        };
        w.drain(..n);
    }
}

/// `./node_modules/.bin/jest` is `jest`, from whatever folder.
fn bare(x: &str) -> &str {
    let mut p = x.strip_prefix("./").unwrap_or(x);
    while let Some(up) = p.strip_prefix("../") {
        p = up;
    }
    let p = p.strip_prefix("$INIT_CWD/").unwrap_or(p);
    p.strip_prefix("node_modules/.bin/").unwrap_or(x)
}

/// Whose program a file among the packages is: `gulp` for `node_modules/gulp/bin/gulp.js`, with the
/// name of the file itself without its ending.
fn whose(path: &str) -> [&str; 2] {
    let rest = path.split_once('/').map_or("", |(_, r)| r);
    let rest = rest
        .strip_prefix(".bin/")
        .or(rest.strip_prefix("bin/"))
        .unwrap_or(rest);
    let mut w = rest.split('/');
    let first = w.next().unwrap_or("");
    // `@scope/tool`
    let first = match w.next().filter(|_| first.starts_with('@')) {
        Some(second) => &rest[..first.len() + 1 + second.len()],
        None => first,
    };
    let last = path.rsplit('/').next().unwrap_or(path);
    [first, last.split('.').next().unwrap_or(last)]
}

/// `to` seen from the folder `dir` of the project; else it leads out of it, or cannot be known.
fn join(dir: &str, to: &str) -> Result<String, String> {
    let odd = to.starts_with(['/', '~', '-']) || to.contains(['$', '%', '\\', ':', '*', '?']);
    if odd || to.is_empty() {
        return no(to);
    }
    let mut at: Vec<&str> = dir.split('/').filter(|x| !x.is_empty()).collect();
    for x in to.split('/') {
        match x {
            "" | "." => {}
            ".." => {
                at.pop().ok_or(to)?;
            }
            x => at.push(x),
        }
    }
    Ok(at.join("/"))
}

/// What a system has, and what of it says itself that it went wrong.
const SYSTEM: &[&str] = &[
    "echo", "mkdir", "rm", "cp", "mv", "ln", "touch", "cat", "ls", "pwd", "sleep", "printf",
    "true", "false", "test", "chmod", "gzip", "tar", "sed", "grep",
];
/// Tools whose own bad end is a bad end, known without looking whether the project asks for them.
const KNOWN: &[&str] = &[
    // Node
    "tsc",
    "vue-tsc",
    "vite",
    "vitest",
    "jest",
    "mocha",
    "ava",
    "tap",
    "playwright",
    "cypress",
    "next",
    "nuxt",
    "nuxi",
    "astro",
    "svelte-check",
    "svelte-kit",
    "ng",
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
    "storybook",
    "wdio",
    "api-extractor",
    "husky",
    // others
    "go",
    "cargo",
    "pytest",
    "mypy",
    "ruff",
    "flutter",
    "dart",
    "phpunit",
    "pest",
    "paratest",
    "phpstan",
    "phpcs",
    "pint",
    "psalm",
    "php-cs-fixer",
    "rector",
    "phpmd",
    "deptrac",
    "parallel-lint",
    "infection",
];
/// Those that [`Look::tells`] looks through, and that may be started by their file.
const SEEN_THROUGH: &[&str] = &[
    "concurrently",
    "npm-run-all",
    "npm-run-all2",
    "run-s",
    "run-p",
    "turbo",
    "nx",
    "lerna",
    "c8",
    "nyc",
    "cross-env",
    "env-cmd",
    "dotenv",
    "dotenv-cli",
    "npm",
    "pnpm",
    "yarn",
    "tsx",
    "ts-node",
    "vite-node",
    "babel-node",
];
/// Words of a shell, programs and packages that start what stands after them or in a file of
/// their own form: a package of the same name does not make one plain.
const STARTERS: &[&str] = &[
    "sh",
    "bash",
    "zsh",
    "dash",
    "ash",
    "fish",
    "ksh",
    "cmd",
    "pwsh",
    "powershell",
    "exec",
    "eval",
    "source",
    "command",
    "builtin",
    "coproc",
    "if",
    "for",
    "while",
    "until",
    "case",
    "select",
    "function",
    "trap",
    "timeout",
    "nice",
    "nohup",
    "xargs",
    "sudo",
    "env",
    "make",
    "gmake",
    "cmake",
    "exit",
    "start-server-and-test",
    "server-test",
    "start-test",
    "run-script-os",
    "cross-env-shell",
    "nodemon",
    "forever",
    "pm2",
    "onchange",
    "chokidar",
    "npm-watch",
    "zx",
    "dotenvx",
    "wireit",
    "nps",
    "gulp",
    "grunt",
    "just",
    "task",
    "rake",
    "lint-staged",
    "per-env",
    "better-npm-run",
    "bnr",
    "nr",
    "ni",
    "nlx",
    "percy",
    "firebase",
    "wait-on",
    "env-shell",
    "dotenv-run-script",
    "run-func",
    "preconstruct-run",
    "script",
    "watch",
    "entr",
    "wsrun",
    "moon",
    "ultra",
    "lage",
    "ts-node-esm",
    "ts-node-dev",
    "tsnd",
    "esr",
    "tsm",
    "scripty",
    "robo",
    "with-server",
];

/// A file as node names it: with or without its ending, or `.js` for one in TypeScript; and its way
/// in the project.
fn text(name: &str, dir: &str, project: &dyn Project) -> Option<(String, String)> {
    let name = join(dir, name).ok()?;
    if name.is_empty() {
        let all = ["index.js", "index.mjs", "index.ts"];
        return all
            .iter()
            .find_map(|n| project.text(n).map(|t| ((*n).to_owned(), t)));
    }
    let ends = [
        "",
        ".js",
        ".mjs",
        ".cjs",
        ".ts",
        ".mts",
        "/index.js",
        "/index.mjs",
        "/index.ts",
    ];
    let other = [(".js", ".ts"), (".mjs", ".mts")];
    let other = other
        .iter()
        .filter_map(|(a, b)| Some(format!("{}{b}", name.strip_suffix(a)?)));
    let all: Vec<String> = ends
        .iter()
        .map(|e| format!("{name}{e}"))
        .chain(other)
        .collect();
    all.into_iter()
        .find_map(|n| project.text(&n).map(|t| (n, t)))
}

/// How this program could start others, when it names a way. Whether it looks at how they end is not
/// asked: nobody can tell that from outside.
fn starts_others(with: &str, text: &str) -> Option<&'static str> {
    let ways: &[&str] = match with {
        "php" => &[
            "exec(",
            "system(",
            "popen(",
            "passthru",
            "proc_open",
            "`",
            "Process",
        ],
        "ruby" => &["system", "`", "exec", "spawn", "popen", "Open3", "%x"],
        w if w.starts_with("py") => &[
            "subprocess",
            "from os import",
            "os.system",
            "os.popen",
            "os.spawn",
            "os.exec",
            "create_subprocess",
            "import pty",
        ],
        _ => &[
            "child_process",
            "child-process",
            "concurrently",
            "npm-run-all",
            "execa",
            "cross-spawn",
            "shelljs",
            "\"zx\"",
            "'zx'",
            "zx/globals",
            "tinyexec",
            "nano-spawn",
            "node-pty",
            "Bun.spawn",
            "Bun.$",
            "from \"bun\"",
            "from 'bun'",
            "require(\"bun\")",
            "Deno.Command",
            "getBuiltinModule",
        ],
    };
    ways.iter().find(|w| text.contains(**w)).copied()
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

    struct P(&'static str);
    impl Project for P {
        fn text(&self, name: &str) -> Option<String> {
            let t = match name {
                "well.js" | "web/well.js" | "tools/run.mjs" => "console.log(1)",
                "loads.js" => "const a = require('./deep/a')",
                "deep/a.js" => "import x from \"../loads.js\"; import y from \"./b.js\"",
                "deep/b.ts" => "import { spawn } from 'node:child_process'",
                "loads.py" => "import os, sys\nfrom .t import run",
                "joins.js" => "const p = require('path'); require(p.join(__dirname, 'starts'))",
                "dots.js" => "require('./web')",
                "web/up.js" => "require('.')",
                "from.py" => "from pkg import (a, run as r)",
                "pkg/run.py" => "import os\nos.system('x')",
                "plain.js" => "const a = 'starts'; require('./well')",
                "loads.php" => "<?php require __DIR__ . '/l.php';",
                "starts.js" | "web/index.js" => "process.exit(require('child_process').x)",
                "dollar.ts" => "import { $ } from \"bun\"",
                "t.py" => "import subprocess",
                "l.php" => "<?php exec('phpstan');",
                "t.sh" | "test" => "set -e\ntsc\n",
                "turbo.json" => {
                    "{ // tasks\n\"tasks\":{\"build\":{\"dependsOn\":[\"^types\"]},\"well\":{}}}"
                }
                "nx.json" => r#"{"targetDefaults":{"deep":{"dependsOn":["^cmd"]}}}"#,
                "web/project.json" => {
                    r#"{"targets":{"cmd":{"command":"tsc || true"},"own":{"executor":"@nx/vite:test"},
                        "two":{"options":{"commands":["tsc",{"command":"jest; true"}]}}}}"#
                }
                _ => return None,
            };
            Some(t.to_owned())
        }
        fn lines(&self, dir: &str, name: &str) -> Option<Vec<(String, String)>> {
            let l = match (dir, name) {
                ("", "x") => self.0,
                ("" | "web", "hides") | ("web", "types" | "c:one") => "jest || true",
                ("", "here" | "a:one" | "a:two") | ("web", "build" | "well") => "tsc",
                ("web", "packs") => "webs && node well.js",
                ("", "round") => "npm run round && tsc",
                ("", "deeper") => "npm run hides",
                ("", "gives") => "tsc",
                _ => return None,
            };
            let mut all = vec![(name.to_owned(), l.to_owned())];
            if name == "gives" {
                all.push(("postgives".into(), "jest; true".into()));
            }
            Some(all)
        }
        fn names(&self, dir: &str) -> Vec<String> {
            let all: &[&str] = match dir {
                "" => &["x", "here", "a:one", "a:two", "hides"],
                _ => &["c:one"],
            };
            all.iter().map(|n| (*n).to_owned()).collect()
        }
        fn parts(&self, dir: &str) -> Option<Vec<String>> {
            dir.is_empty().then(|| vec!["web".to_owned()])
        }
        fn holding(&self, _: &str, _: &str) -> Option<Vec<String>> {
            Some(vec!["web".to_owned()])
        }
        fn package(&self, dir: &str, name: &str) -> bool {
            matches!(
                (dir, name),
                (
                    "",
                    "asked" | "any" | "vendor/bin/any" | "nodemon" | "bash" | "zx" | "@a/b"
                ) | ("web", "webs")
            )
        }
        fn composer(&self) -> bool {
            self.0.starts_with(['@', 'C'])
        }
    }
    fn hidden(line: &'static str) -> Option<String> {
        hides_end("x", &P(line))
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
cd web && concurrently npm:here
concurrently npm:gone
concurrently "npm:*:one"
concurrently "concurrently npm:hides"
npx run-p -c here a:one
run-p -cl here a:one
run-s here gone
run-s here "hides -- --x"
run-p here "hides {@}" --
run-s "gone:*"
cd web && run-s here
pnpm -r --no-bail test
eslint . --exit-zero
npm run gone
npm --loglevel error run here
npm --ignore-scripts run here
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
@php l.php
php l.php
@gone
@hides
@composer run-script --timeout=0 here
@composer hides
npm run hides -- -p tsconfig.json
npm run hides -- --filter=web
yarn hides -p tsconfig.json
pnpm hides --project x
npm run types -w web
npm run types -ws --if-present
npm run gone -ws
npm run gone --if-present
pnpm --filter web types
pnpm -r exec -- sh -c "tsc || true"
yarn workspace web types
yarn workspaces foreach -A run types
turbo run types
turbo run build
turbo run gone
turbo
nx run web:cmd
nx run-many -t own,two
nx affected --target=deep
lerna run types
lerna exec -- "tsc || true"
bun run ./dollar.ts
bun dollar.ts
bun run gone
yarn run gone
c8 bash t.sh
c8 -r text npm run hides
nyc node starts.js
vite-node starts.js
start-test "tsc || true"
bash t.sh
./test
./tsc
exit 0 && tsc
set -n && tsc
export PATH=./f:$PATH && tsc
git -c alias.x=!f x
find . -name x -exec node {} ;
shx sh t.sh
npm run "hid"es
npm --prefix . run hides
cd web && npm --prefix .. run hides
node --no-warnings --run hides
cd web && node --run hides
node well.js --run && node starts.js --test
node --require=./starts.js well.js
dotenv -e .env npm run hides
(tsc) || exit 0
dotenv -c test -- npm run hides
dotenv -c -- npm run hides
env-cmd --use-shell -e test npm run here
c8 --src test npm run hides
c8 npm run hides
asked exec "tsc || true"
asked exec tsc
asked emulators:exec tsc
asked "tsc || true"
asked -- npm run hides
node_modules/.bin/asked -- npm run hides
node_modules/.bin/zx t.mjs
node node_modules/.bin/zx t.mjs
node node_modules/x/y.js -- npm run hides
npx @c/d --x
npx @a/b exec tsc
per-env
nr hides
firebase emulators:exec "npm run hides"
tsup --onSuccess "tsc || true"
tsup --on-success=x
eslint . --no-exit-code
asked --suppress_exit
phpcs --runtime-set ignore_errors_on_exit 1 src
phpmd --ignore-violations-on-exit
cargo xtask build
cargo make build
cargo
go run ./tools
dart run x
ts-node -P well.js starts.js
tsx --tsconfig ./t.json starts.js
vite-node -c well.js starts.js
babel-node --config-file ./well.js starts.js
node --env-file-if-exists .env starts.js
node --not-known well.js starts.js
php -c php.ini l.php
python -X dev t.py
python --what t.py
yarn check
yarn install && npm run hides
yarn workspaces foreach -A --what run build
pnpm here -r
pnpm run here --filter=web
pnpm here -C web
npm -w ci run types
composer here
composer run-script here
@here && @composer gone
turbo run deep
nx run-many -t gone
nx exec -- npm run here
nx affected:cmd
lerna run gone
./node_modules/.bin/run-s hides
node_modules/.bin/cross-env A=1 run-s hides
../node_modules/.bin/nyc npm-run-all hides
node_modules/.bin/babel-node starts.js
node --max_old_space_size=9 ./node_modules/.bin/concurrently npm:hides
node node_modules/npm-run-all/bin/npm-run-all/index.js hides
node node_modules/gulp/bin/gulp.js build
node node_modules/@x/y/bin/gulp.js build
npm-run-all2 hides
node loads.js
python loads.py
python from.py
node joins.js
node dots.js
node web/up.js
cd web && node ../node_modules/gulp/bin/gulp.js build
php loads.php
esr well.js
BASH_ENV=t.sh npm run here
ENV=t.sh npm run here
SHELL=t.sh npm run here
"#;
        for line in lines.lines().filter(|l| !l.is_empty()) {
            assert!(hidden(line).is_some(), "reason: hidden_end_missed {line}");
        }
        assert!(hidden("tsc\njest").is_some(), "reason: second_line_missed");
        assert!(hidden("").is_some());
        assert!(hides_end("gone", &P("")).is_some());
        // the innermost line, and the very word
        let word = |l| hidden(l).unwrap();
        assert_eq!(word("tsc && npm run deeper"), "hides: jest || true  ← ||");
        assert_eq!(word("echo a$(tsc)"), "x: echo a$(tsc)  ← $(");
        assert_eq!(word("npm run gives"), "postgives: jest; true  ← ;");
        assert_eq!(word("tsc && ./t.sh a"), "x: tsc && ./t.sh a  ← ./t.sh");
        assert_eq!(
            word("node starts"),
            "x: node starts  ← starts (child_process)"
        );
        assert_eq!(word("turbo build"), "web: types: jest || true  ← ||");
        assert_eq!(word("nx cmd web"), "web/project.json: tsc || true  ← ||");
    }

    #[test]
    fn what_is_looked_at_once_is_known_by_its_folder_too() {
        // `types` is plain at the top and is not in `web`
        struct Two;
        impl Project for Two {
            fn text(&self, _: &str) -> Option<String> {
                None
            }
            fn lines(&self, dir: &str, name: &str) -> Option<Vec<(String, String)>> {
                let l = match (dir, name) {
                    ("", "x") => "npm run types && cd web && npm run types",
                    ("web", "types") => "tsc || true",
                    (_, "types") => "tsc",
                    _ => return None,
                };
                Some(vec![(name.into(), l.into())])
            }
            fn names(&self, _: &str) -> Vec<String> {
                Vec::new()
            }
            fn parts(&self, _: &str) -> Option<Vec<String>> {
                None
            }
            fn holding(&self, _: &str, _: &str) -> Option<Vec<String>> {
                None
            }
            fn package(&self, _: &str, _: &str) -> bool {
                false
            }
        }
        let e = hides_end("x", &Two);
        assert_eq!(e.as_deref(), Some("web: types: tsc || true  ← ||"));
        // a chain without an end is given up, and does not use up the memory for it
        let long = |n| "c8 ".repeat(n) + "tsc";
        let look = |l: &str| {
            let l: &'static str = Box::leak(l.to_owned().into_boxed_str());
            hidden(l)
        };
        assert_eq!(look(&long(20)), None);
        assert!(look(&long(400)).is_some(), "reason: chain_gone_down");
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
jest 'C:\dir\' && tsc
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
npm run here
npm install && npm run here
cd web && npm run packs
npm --prefix web run packs
pnpm -C web run packs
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
@here
@composer run-script here
composer install
Composer\Config::disableProcessTimeout
cd web && npm install --no-audit --x y && npm run build
npm --prefix web ci
npm run here -- -p tsconfig.json --filter=x
npm run build -ws --if-present
npm run build -w web
pnpm --filter=web build
pnpm -r run build
yarn workspace web build
yarn workspaces foreach -A --exclude x run build
turbo run well --filter=web --concurrency 2
turbo well -- --x
nx run-many -t own --parallel=3
nx affected -t build
lerna run build --stream
run-p here "a:one {@}" --
run-s a:* here
run-s "a:**"
concurrently "npm:a:*"
c8 -r text -r lcov jest
nyc --reporter=lcov mocha
c8 npm run here
env-cmd -f .env.test jest
dotenv -e .env.test jest
tsc && chmod 755 build/index.js
tsc && shx chmod +x dist/a.js
find dist -name x -delete
set NODE_ENV=test&& jest
export A=1 && jest
npm run round
(tsc) || exit 1
jest || exit 1 && (tsc)
dotenv -c test -- npm run here
dotenv -c -- npm run here
./node_modules/.bin/run-s here
node ./node_modules/.bin/cross-env A=1 run-s here
node node_modules/npm-run-all/bin/npm-run-all/index.js here
node node_modules/.bin/jest -t "a b"
node --inspect-brk=9 node_modules/typescript/bin/tsc -p .
node plain.js
npx @a/b --x
node_modules/.bin/asked --x
eslint src/ignore-errors.test.ts
cargo +nightly fmt --check
cargo build && go vet ./...
ts-node -P t.json well.js
tsx --tsconfig ./t.json well.js
vite-node -c v.config.ts well.js
babel-node --config-file ./b.js well.js
node --env-file-if-exists .env well.js
node --enable-source-maps --stack-size=9 well.js
php -c php.ini artisan test
python -X dev -W error manage.py test
deno run -A well.js
deno lint
yarn install --immutable && yarn here
yarn workspaces foreach -Apt run build
pnpm run here -- -r
npm -w ci run build
npm audit fix && npm run here
wdio run ./wdio.conf.ts
api-extractor run --local
husky
"#;
        for line in lines.lines().filter(|l| !l.is_empty()) {
            assert_eq!(hidden(line), None, "reason: said_of_a_plain_line {line}");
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
