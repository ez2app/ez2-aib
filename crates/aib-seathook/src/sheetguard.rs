// SPDX-License-Identifier: Apache-2.0
//! sheetguard — a Claude Code PreToolUse check for the Bash tool: a command that names a sign sheet
//! (`SIGN-`) or the cut folder (`sheetcut/`) may only use a short list of read-only programs, so a
//! piece of a sheet is never run outside the walk shell (HOOK-sheet-snippet-guard-fc7f9-1206-r1,
//! c2f0b r1 可). It is a seat belt against a slip, not a wall: the same user can always get round it.
//!
//! Order (first match decides):
//! 0. the command does not name a sheet ⇒ pass (heredoc bodies and comments are not looked at);
//! 1. `G-SSH`: it names a sheet and one of its pieces runs ssh / scp / sftp / rsync / kexprobe;
//! 2. `G-WL`: it names a sheet and one piece is not on the allow list (or not used the allowed way);
//!    a command that cannot be split (an open quote, an open `$(`) is `G-WL parse`.
//!
//! Pieces: the command is split at `|`, `;`, `&`, `&&`, `||`, newlines and `(` `)`, and the text inside
//! `$(…)`, backticks and `<(…)` / `>(…)` is split the same way and judged as pieces of its own.
//! `env`, `timeout`, `nohup`, `exec`, `command`, `builtin`, `sudo`, `nice` and `xargs` in front of a
//! program are taken off and the program behind them is judged; `/bin/bash` is `bash`.
//! No I/O here; `main.rs` reads the hook's JSON and writes the log.

/// What the check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Guard {
    Pass,
    Block { rule: &'static str, piece: String },
}

/// One piece of a command: the words of a simple command and its redirections.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Piece {
    words: Vec<String>,
    /// (operator, target); a heredoc's target is its delimiter.
    redirs: Vec<(String, String)>,
}

const SSH_LIKE: &[&str] = &["ssh", "scp", "sftp", "rsync", "kexprobe"];

/// Judge one Bash command.
pub fn judge(cmd: &str) -> Guard {
    let parsed = split(cmd);
    let visible = match &parsed {
        Ok(p) => p.visible.clone(),
        Err(_) => cmd.to_string(),
    };
    if !names_sheet(&visible) {
        return Guard::Pass;
    }
    let pieces = match parsed {
        Ok(p) => p.pieces,
        Err(why) => {
            return Guard::Block {
                rule: "G-WL parse",
                piece: why,
            }
        }
    };
    let mut programs = Vec::new();
    for p in &pieces {
        match program_of(p) {
            Ok(Some((name, args))) => programs.push((p, name, args)),
            Ok(None) => {}
            Err(why) => {
                return Guard::Block {
                    rule: "G-WL",
                    piece: format!("{} ({why})", show(p)),
                }
            }
        }
    }
    for (p, name, _) in &programs {
        if SSH_LIKE.contains(&name.as_str()) {
            return Guard::Block {
                rule: "G-SSH",
                piece: show(p),
            };
        }
    }
    for (p, name, args) in &programs {
        if let Err(why) = allowed(name, args, &p.redirs) {
            return Guard::Block {
                rule: "G-WL",
                piece: format!("{} ({why})", show(p)),
            };
        }
    }
    Guard::Pass
}

fn names_sheet(text: &str) -> bool {
    text.contains("SIGN-") || text.contains("sheetcut/")
}

fn show(p: &Piece) -> String {
    let mut s = p.words.join(" ");
    for (op, t) in &p.redirs {
        s.push(' ');
        s.push_str(op);
        s.push_str(t);
    }
    s.chars().take(120).collect()
}

struct Split {
    pieces: Vec<Piece>,
    /// the command without heredoc bodies
    visible: String,
}

/// Split a command into pieces. Errors name what could not be read.
fn split(cmd: &str) -> Result<Split, String> {
    let chars: Vec<char> = cmd.chars().collect();
    let mut lx = Lexer {
        c: chars,
        i: 0,
        pieces: Vec::new(),
        bodies: Vec::new(),
    };
    lx.list(None)?;
    let mut visible = String::new();
    let mut skip = lx.bodies.clone();
    skip.sort_unstable();
    for (n, ch) in lx.c.iter().enumerate() {
        if !skip.iter().any(|&(a, b)| n >= a && n < b) {
            visible.push(*ch);
        }
    }
    Ok(Split {
        pieces: lx.pieces,
        visible,
    })
}

struct Lexer {
    c: Vec<char>,
    i: usize,
    pieces: Vec<Piece>,
    /// heredoc bodies as [start, end) character ranges
    bodies: Vec<(usize, usize)>,
}

impl Lexer {
    fn peek(&self, k: usize) -> Option<char> {
        self.c.get(self.i + k).copied()
    }

    /// Read pieces until the end, or until an unmatched `stop` (for `$(…)`, `<(…)`), which is eaten.
    fn list(&mut self, stop: Option<char>) -> Result<(), String> {
        let mut cur = Piece::default();
        let mut word: Option<String> = None;
        let mut redir: Option<String> = None;
        let mut heredocs: Vec<(String, bool)> = Vec::new();
        let mut depth = 0usize;
        loop {
            let Some(ch) = self.peek(0) else {
                if stop.is_some() {
                    return Err("an open $( or <( is never closed".into());
                }
                self.end_word(&mut cur, &mut word, &mut redir)?;
                self.end_piece(&mut cur);
                return Ok(());
            };
            match ch {
                ' ' | '\t' => {
                    self.end_word(&mut cur, &mut word, &mut redir)?;
                    self.i += 1;
                }
                '\n' => {
                    self.end_word(&mut cur, &mut word, &mut redir)?;
                    self.end_piece(&mut cur);
                    self.i += 1;
                    for (delim, strip_tabs) in heredocs.drain(..) {
                        self.skip_body(&delim, strip_tabs);
                    }
                }
                ';' | '&' | '|' => {
                    if ch == '&' && self.peek(1) == Some('>') {
                        // &> and &>> redirect both outputs
                        self.end_word(&mut cur, &mut word, &mut redir)?;
                        self.i += 2;
                        let mut op = String::from("&>");
                        if self.peek(0) == Some('>') {
                            op.push('>');
                            self.i += 1;
                        }
                        redir = Some(op);
                        continue;
                    }
                    self.end_word(&mut cur, &mut word, &mut redir)?;
                    self.end_piece(&mut cur);
                    self.i += 1;
                    if matches!(self.peek(0), Some('&' | '|' | ';')) {
                        self.i += 1;
                    }
                }
                '(' => {
                    self.end_word(&mut cur, &mut word, &mut redir)?;
                    self.end_piece(&mut cur);
                    depth += 1;
                    self.i += 1;
                }
                ')' => {
                    self.end_word(&mut cur, &mut word, &mut redir)?;
                    self.end_piece(&mut cur);
                    self.i += 1;
                    if depth > 0 {
                        depth -= 1;
                    } else if stop == Some(')') {
                        return Ok(());
                    } else {
                        return Err("a ) with no (".into());
                    }
                }
                '<' | '>' => {
                    // a word made only of digits right before is a file descriptor (2>, 0<)
                    if let Some(w) = &word {
                        if !w.is_empty() && w.chars().all(|d| d.is_ascii_digit()) {
                            word = None;
                        }
                    }
                    self.end_word(&mut cur, &mut word, &mut redir)?;
                    if self.peek(1) == Some('(') {
                        // process substitution: its inside is pieces of its own; the word stays a placeholder
                        self.i += 2;
                        self.list(Some(')'))?;
                        cur.words.push(format!("{ch}(…)"));
                        continue;
                    }
                    let rest: String = self.c[self.i..].iter().take(3).collect();
                    let op = if rest.starts_with("<<<") {
                        "<<<"
                    } else if rest.starts_with("<<-") {
                        "<<-"
                    } else if rest.starts_with("<<") {
                        "<<"
                    } else if rest.starts_with(">>") {
                        ">>"
                    } else if rest.starts_with(">|") || rest.starts_with(">&") {
                        if rest.starts_with(">&") {
                            ">&"
                        } else {
                            ">|"
                        }
                    } else if rest.starts_with("<&") {
                        "<&"
                    } else if ch == '<' {
                        "<"
                    } else {
                        ">"
                    };
                    self.i += op.chars().count();
                    if op == "<<" || op == "<<-" {
                        while matches!(self.peek(0), Some(' ' | '\t')) {
                            self.i += 1;
                        }
                        let delim = self.plain_word()?;
                        if delim.is_empty() {
                            return Err("a heredoc with no delimiter".into());
                        }
                        cur.redirs.push((op.to_string(), delim.clone()));
                        heredocs.push((delim, op == "<<-"));
                    } else {
                        redir = Some(op.to_string());
                    }
                }
                '\'' => {
                    self.i += 1;
                    let w = word.get_or_insert_with(String::new);
                    loop {
                        match self.peek(0) {
                            None => return Err("an open ' is never closed".into()),
                            Some('\'') => {
                                self.i += 1;
                                break;
                            }
                            Some(x) => {
                                w.push(x);
                                self.i += 1;
                            }
                        }
                    }
                }
                '"' => {
                    self.i += 1;
                    word.get_or_insert_with(String::new);
                    loop {
                        match self.peek(0) {
                            None => return Err("an open \" is never closed".into()),
                            Some('"') => {
                                self.i += 1;
                                break;
                            }
                            Some('\\') => {
                                if let Some(x) = self.peek(1) {
                                    if let Some(w) = word.as_mut() {
                                        w.push(x);
                                    }
                                }
                                self.i += 2;
                            }
                            Some('$') if self.peek(1) == Some('(') => {
                                self.dollar_paren(&mut word)?;
                            }
                            Some('`') => {
                                self.backtick(&mut word)?;
                            }
                            Some(x) => {
                                if let Some(w) = word.as_mut() {
                                    w.push(x);
                                }
                                self.i += 1;
                            }
                        }
                    }
                }
                '`' => {
                    self.backtick(&mut word)?;
                }
                '$' if self.peek(1) == Some('(') => {
                    self.dollar_paren(&mut word)?;
                }
                '$' if self.peek(1) == Some('{') => {
                    let w = word.get_or_insert_with(String::new);
                    let mut d = 0usize;
                    loop {
                        match self.peek(0) {
                            None => return Err("an open ${ is never closed".into()),
                            Some(x) => {
                                w.push(x);
                                self.i += 1;
                                if x == '{' {
                                    d += 1;
                                } else if x == '}' {
                                    d -= 1;
                                    if d == 0 {
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
                '\\' => {
                    if self.peek(1) == Some('\n') {
                        self.i += 2;
                    } else {
                        if let Some(x) = self.peek(1) {
                            word.get_or_insert_with(String::new).push(x);
                        }
                        self.i += 2;
                    }
                }
                '#' if word.is_none() => {
                    // a comment runs nothing and names nothing
                    let start = self.i;
                    while let Some(x) = self.peek(0) {
                        if x == '\n' {
                            break;
                        }
                        self.i += 1;
                    }
                    self.bodies.push((start, self.i));
                }
                _ => {
                    word.get_or_insert_with(String::new).push(ch);
                    self.i += 1;
                }
            }
        }
    }

    /// `$(…)` (or `$((…))`, arithmetic, kept as text)
    fn dollar_paren(&mut self, word: &mut Option<String>) -> Result<(), String> {
        if self.peek(2) == Some('(') {
            let w = word.get_or_insert_with(String::new);
            let mut d = 0usize;
            loop {
                match self.peek(0) {
                    None => return Err("an open $(( is never closed".into()),
                    Some(x) => {
                        w.push(x);
                        self.i += 1;
                        if x == '(' {
                            d += 1;
                        } else if x == ')' {
                            d -= 1;
                            if d == 0 {
                                break;
                            }
                        }
                    }
                }
            }
            return Ok(());
        }
        self.i += 2;
        self.list(Some(')'))?;
        word.get_or_insert_with(String::new).push_str("$(…)");
        Ok(())
    }

    fn backtick(&mut self, word: &mut Option<String>) -> Result<(), String> {
        self.i += 1;
        let start = self.i;
        while let Some(x) = self.peek(0) {
            if x == '\\' {
                self.i += 2;
                continue;
            }
            if x == '`' {
                break;
            }
            self.i += 1;
        }
        if self.peek(0) != Some('`') {
            return Err("an open ` is never closed".into());
        }
        let inner: String = self.c[start..self.i].iter().collect();
        self.i += 1;
        let sub = split(&inner)?;
        self.pieces.extend(sub.pieces);
        word.get_or_insert_with(String::new).push_str("`…`");
        Ok(())
    }

    /// a heredoc delimiter: quotes taken off
    fn plain_word(&mut self) -> Result<String, String> {
        let mut w = String::new();
        while let Some(x) = self.peek(0) {
            match x {
                ' ' | '\t' | '\n' | ';' | '|' | '&' | '<' | '>' | '(' | ')' => break,
                '\'' | '"' => {
                    self.i += 1;
                    loop {
                        match self.peek(0) {
                            None => return Err("an open quote in a heredoc delimiter".into()),
                            Some(y) if y == x => {
                                self.i += 1;
                                break;
                            }
                            Some(y) => {
                                w.push(y);
                                self.i += 1;
                            }
                        }
                    }
                }
                '\\' => {
                    if let Some(y) = self.peek(1) {
                        w.push(y);
                    }
                    self.i += 2;
                }
                _ => {
                    w.push(x);
                    self.i += 1;
                }
            }
        }
        Ok(w)
    }

    /// skip a heredoc body up to and including the delimiter line; the body is data
    fn skip_body(&mut self, delim: &str, strip_tabs: bool) {
        let start = self.i;
        loop {
            if self.i >= self.c.len() {
                break;
            }
            let mut e = self.i;
            while e < self.c.len() && self.c[e] != '\n' {
                e += 1;
            }
            let line: String = self.c[self.i..e].iter().collect();
            let line = if strip_tabs {
                line.trim_start_matches('\t').to_string()
            } else {
                line
            };
            self.i = (e + 1).min(self.c.len());
            if line == delim {
                break;
            }
        }
        self.bodies.push((start, self.i));
    }

    fn end_word(
        &mut self,
        cur: &mut Piece,
        word: &mut Option<String>,
        redir: &mut Option<String>,
    ) -> Result<(), String> {
        if let Some(w) = word.take() {
            if let Some(op) = redir.take() {
                cur.redirs.push((op, w));
            } else {
                cur.words.push(w);
            }
        }
        Ok(())
    }

    fn end_piece(&mut self, cur: &mut Piece) {
        if !cur.words.is_empty() || !cur.redirs.is_empty() {
            self.pieces.push(std::mem::take(cur));
        }
    }
}

fn base(w: &str) -> &str {
    w.rsplit('/').next().unwrap_or(w)
}

fn is_assignment(w: &str) -> bool {
    let Some((k, _)) = w.split_once('=') else {
        return false;
    };
    !k.is_empty()
        && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !k.starts_with(|c: char| c.is_ascii_digit())
}

/// The program a piece runs and its arguments, after keywords, assignments and wrappers.
/// `Ok(None)` = the piece runs nothing (an assignment, a `for … in` list, a lone keyword).
fn program_of(p: &Piece) -> Result<Option<(String, Vec<String>)>, String> {
    let mut w: Vec<String> = p.words.clone();
    loop {
        let Some(first) = w.first().cloned() else {
            return Ok(None);
        };
        match first.as_str() {
            "if" | "then" | "else" | "elif" | "do" | "while" | "until" | "!" | "{" | "}"
            | "time" | "done" | "fi" | "esac" => {
                w.remove(0);
            }
            "for" | "select" => return Ok(None),
            "case" => return Err("case is not read by this check".into()),
            "function" => return Err("a function is not read by this check".into()),
            _ if first.ends_with("()") => return Err("a function is not read by this check".into()),
            _ if is_assignment(&first) => {
                w.remove(0);
            }
            _ => break,
        }
    }
    // wrappers in front of the real program
    loop {
        let Some(first) = w.first().cloned() else {
            return Ok(None);
        };
        let b = base(&first).to_string();
        let skip_values: &[&str] = match b.as_str() {
            "env" => &["-u", "-C", "-S"],
            "timeout" => &["-s", "-k", "--signal", "--kill-after"],
            "nohup" | "exec" | "command" | "builtin" => &[],
            "sudo" => &["-u", "-g", "-C", "-D", "-h", "-p", "-r", "-t", "-U"],
            "nice" => &["-n"],
            "xargs" => &["-I", "-n", "-P", "-L", "-d", "-s", "-E", "-a"],
            _ => break,
        };
        w.remove(0);
        while let Some(x) = w.first() {
            if skip_values.contains(&x.as_str()) {
                w.remove(0);
                if !w.is_empty() {
                    w.remove(0);
                }
            } else if x.starts_with('-') || (b == "env" && is_assignment(x)) {
                w.remove(0);
            } else {
                break;
            }
        }
        if b == "timeout" && !w.is_empty() {
            w.remove(0); // the duration
        }
    }
    let name = base(&w[0]).to_string();
    let args = w[1..].to_vec();
    Ok(Some((name, args)))
}

fn reads_stdin_text(redirs: &[(String, String)]) -> bool {
    redirs
        .iter()
        .any(|(op, _)| matches!(op.as_str(), "<" | "<<<" | "<<" | "<<-" | "<&"))
}

fn in_cut(t: &str) -> bool {
    t.contains("/sheetcut/") || t.starts_with("sheetcut/")
}

fn harmless_target(t: &str) -> bool {
    t == "/dev/null" || t == "1" || t == "2"
}

/// Output targets: /dev/null and fd copies always; `extra` says what else this program may write.
fn targets_ok(redirs: &[(String, String)], extra: impl Fn(&str) -> bool) -> Result<(), String> {
    for (op, t) in redirs {
        if op == ">&" || op == "<&" {
            continue; // 2>&1 and the like
        }
        if matches!(op.as_str(), ">" | ">>" | ">|" | "&>" | "&>>") && !harmless_target(t) {
            if t.contains("SIGN-") {
                return Err(format!("writes into a sheet ({t})"));
            }
            if !extra(t) {
                return Err(format!("writes to {t}"));
            }
        }
    }
    Ok(())
}

fn sed_script_ok(s: &str) -> bool {
    // a line number, $ (the last line), or a shell value standing for a line number ($s, ${s}, $((s+1)))
    let num =
        |x: &str| x.starts_with('$') || (!x.is_empty() && x.chars().all(|c| c.is_ascii_digit()));
    let pat = |x: &str| x.len() >= 2 && x.starts_with('/') && x.ends_with('/');
    let Some(body) = s.strip_suffix('p') else {
        return false;
    };
    if body.contains(';') || body.contains('\n') {
        return false;
    }
    let addr = |x: &str| num(x) || pat(x);
    if addr(body) {
        return true;
    }
    if let Some((a, b)) = body.split_once(',') {
        // a pattern may hold a comma only if both sides still read as addresses
        return addr(a) && addr(b);
    }
    false
}

/// Whether one program, used this way, is on the allow list.
fn allowed(name: &str, args: &[String], redirs: &[(String, String)]) -> Result<(), String> {
    let none = |_: &str| false;
    match name {
        _ if name.starts_with("walk-run") && name.ends_with(".sh") => {
            match args.first().map(String::as_str) {
                Some("--check-only" | "--copy") => targets_ok(redirs, |_| true),
                _ => Err("walk-run only with --check-only or --copy".into()),
            }
        }
        "bash" | "sh" | "zsh" | "dash" => {
            if args.len() == 2
                && args[0] == "-n"
                && !args[1].starts_with('-')
                && !args[1].contains("(…)")
                && !reads_stdin_text(redirs)
            {
                targets_ok(redirs, none)
            } else {
                Err("a shell only as bash -n <file>".into())
            }
        }
        "node" => {
            if args.len() == 2 && args[0] == "--check" {
                targets_ok(redirs, none)
            } else {
                Err("node only as node --check <file>".into())
            }
        }
        "aib-signlint" => {
            if args.first().map(String::as_str) == Some("check") {
                targets_ok(redirs, none)
            } else {
                Err("aib-signlint only with check".into())
            }
        }
        "aib" => match args.first().map(String::as_str) {
            Some("dm" | "dm-queue" | "now" | "memory") => targets_ok(redirs, |_| true),
            _ => Err("aib only with dm, dm-queue, now or memory".into()),
        },
        "shasum" | "sha256sum" | "wc" | "ls" | "stat" | "cmp" | "tr" | "cut" | "sort" | "uniq"
        | "basename" | "dirname" | "date" | "true" | "false" | "test" | "[" | "[[" | "cd"
        | "pwd" => targets_ok(redirs, none),
        "echo" | "printf" => targets_ok(redirs, |t| !in_cut(t)),
        "diff" => targets_ok(redirs, |t| {
            base(t).starts_with("DIFF-") && t.ends_with(".diff")
        }),
        "grep" | "rg" | "egrep" | "fgrep" => {
            if args.windows(2).any(|p| p[0] == "-f" && p[1] == "-")
                || args.iter().any(|a| a == "-f-")
            {
                return Err("grep may not read its patterns from standard input".into());
            }
            targets_ok(redirs, none)
        }
        "sed" => {
            let mut script: Option<&str> = None;
            let mut quiet = false;
            let mut i = 0;
            while i < args.len() {
                let a = args[i].as_str();
                match a {
                    "-n" | "--quiet" | "--silent" => quiet = true,
                    "-E" | "-r" => {}
                    "-e" => {
                        if script.is_some() {
                            return Err("sed with more than one script".into());
                        }
                        i += 1;
                        script = args.get(i).map(String::as_str);
                    }
                    _ if a.starts_with('-') => return Err(format!("sed flag {a}")),
                    _ if script.is_none() => script = Some(a),
                    _ => {}
                }
                i += 1;
            }
            if !quiet || !script.is_some_and(sed_script_ok) {
                return Err("sed only as sed -n '<address>p'".into());
            }
            targets_ok(redirs, in_cut)
        }
        "cat" | "head" | "tail" => targets_ok(redirs, in_cut),
        "tee" => {
            if args
                .iter()
                .filter(|a| !a.starts_with('-'))
                .all(|a| in_cut(a))
            {
                targets_ok(redirs, in_cut)
            } else {
                Err("tee only into sheetcut/".into())
            }
        }
        "cp" => {
            let files: Vec<&String> = args.iter().filter(|a| !a.starts_with('-')).collect();
            match files.last() {
                Some(d) if files.len() >= 2 && d.contains("WALKCOPY-") => targets_ok(redirs, none),
                _ => Err("cp only into a WALKCOPY-* folder".into()),
            }
        }
        "mv" => {
            let files: Vec<&String> = args.iter().filter(|a| !a.starts_with('-')).collect();
            let void = |d: &str| {
                [".sh", ".md", ".txt", ".diff"]
                    .iter()
                    .any(|e| d.ends_with(&format!("-VOID{e}")))
            };
            match files.as_slice() {
                [_, d] if void(d) => targets_ok(redirs, none),
                _ => Err("mv only to rename a sheet to …-VOID".into()),
            }
        }
        "chmod" => match args.first().map(String::as_str) {
            Some("444" | "644") => targets_ok(redirs, none),
            _ => Err("chmod only 444 or 644".into()),
        },
        "rm" => {
            if args
                .iter()
                .filter(|a| !a.starts_with('-'))
                .all(|a| in_cut(a))
            {
                targets_ok(redirs, none)
            } else {
                Err("rm only inside sheetcut/".into())
            }
        }
        _ => Err(format!("{name} is not on the allow list")),
    }
}

/// The seat code from a Claude session id: AIB names a seat by the last five hex digits of its
/// session uuid (68e1/fc7f9 = …4977388fc7f9). Anything else ⇒ None (judged anyway, c2f0b L1).
pub fn seat_of_session(session: &str) -> Option<String> {
    let s = session.trim();
    if s.len() < 5 {
        return None;
    }
    let tail = &s[s.len() - 5..];
    if tail.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(tail.to_ascii_lowercase())
    } else {
        None
    }
}

/// `sheetguard = "off" | "warn" | "block"` and `sheetguard_seats = "fc7f9 c2f0b"` from the seathook
/// config. A missing key: block, and every seat (installing the hook is the opt-in).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuardConfig {
    pub mode: GuardMode,
    pub seats: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuardMode {
    Off,
    Warn,
    Block,
}

pub fn guard_config(text: &str) -> GuardConfig {
    let mut cfg = GuardConfig {
        mode: GuardMode::Block,
        seats: Vec::new(),
    };
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let v = v.trim().trim_matches(|c| c == '"' || c == '\'');
        match k.trim() {
            "sheetguard" => {
                cfg.mode = match v {
                    "off" => GuardMode::Off,
                    "warn" => GuardMode::Warn,
                    _ => GuardMode::Block,
                }
            }
            "sheetguard_seats" => {
                cfg.seats = v.split_whitespace().map(str::to_ascii_lowercase).collect();
            }
            _ => {}
        }
    }
    cfg
}

/// Whether this seat is judged: an empty list = every seat; a seat that cannot be told is judged (L1).
pub fn seat_in_scope(cfg: &GuardConfig, seat: Option<&str>) -> bool {
    match seat {
        None => true,
        Some(s) => cfg.seats.is_empty() || cfg.seats.iter().any(|x| x == s),
    }
}
