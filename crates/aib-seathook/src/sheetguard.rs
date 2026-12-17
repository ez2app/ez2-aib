// SPDX-License-Identifier: Apache-2.0
//! sheetguard — a Claude Code PreToolUse check for the Bash tool: a command that names a sign sheet
//! (`SIGN-`) or the cut folder (`sheetcut/`) may only use a short list of read-only programs, so a
//! piece of a sheet is never run outside the walk shell (HOOK-sheet-snippet-guard-fc7f9-1206-r1,
//! c2f0b r1 可). It is a seat belt against a slip, not a wall: the same user can always get round it.
//!
//! Order (first match decides):
//! 0. the command does not name a sheet ⇒ pass. Comments name nothing. A heredoc body handed to a
//!    data program (cat, tee, grep …) names nothing; handed to anything else it counts, and a body handed
//!    to a shell or to ssh is split and judged piece by piece (c2f0b dbf9afedd4 M1);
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
    /// heredoc bodies fed to this piece, in order
    bodies: Vec<String>,
    /// while lexing: which of the lexer's body slots belong to this piece
    body_slots: Vec<usize>,
}

const SSH_LIKE: &[&str] = &["ssh", "scp", "sftp", "rsync", "kexprobe"];
/// programs that run their standard input as commands: a heredoc body given to them is split and judged
const SHELL_LIKE: &[&str] = &["bash", "sh", "zsh", "dash", "ksh"];
/// programs that run text they are given (M1′): when any piece of a command is one of these (also inside
/// `<( )` / `>( )`), every heredoc body of the command counts, even one handed to cat (`cat <<EOF | bash`)
const RUNNERS: &[&str] = &[
    "bash",
    "sh",
    "zsh",
    "dash",
    "ksh",
    "ssh",
    "scp",
    "sftp",
    "rsync",
    "kexprobe",
    "python",
    "python3",
    "perl",
    "node",
    "ruby",
    "awk",
    "gawk",
    "php",
    "osascript",
    "eval",
    "source",
    ".",
];
/// programs that only read or copy a heredoc body: the body is data and names nothing
const SINKS: &[&str] = &[
    "cat",
    "tee",
    "grep",
    "rg",
    "egrep",
    "fgrep",
    "wc",
    "head",
    "tail",
    "sort",
    "uniq",
    "cut",
    "tr",
    "shasum",
    "sha256sum",
];

/// Judge one Bash command.
pub fn judge(cmd: &str) -> Guard {
    let parsed = match split(cmd) {
        Ok(p) => p,
        Err(why) => {
            return if names_sheet(cmd) {
                Guard::Block {
                    rule: "G-WL parse",
                    piece: why,
                }
            } else {
                Guard::Pass
            };
        }
    };
    let mut named = names_sheet(&parsed.visible);
    let mut queue = parsed.pieces;
    let mut programs = Vec::new();
    let mut first: Option<Guard> = None;
    let mut all_bodies: Vec<String> = Vec::new();
    let mut i = 0;
    while i < queue.len() {
        let p = queue[i].clone();
        i += 1;
        let prog = program_of(&p);
        let name = match &prog {
            Ok(Some((n, _))) => Some(n.clone()),
            _ => None,
        };
        let sink = name.as_deref().is_some_and(|n| SINKS.contains(&n));
        let runs = name
            .as_deref()
            .is_some_and(|n| SHELL_LIKE.contains(&n) || SSH_LIKE.contains(&n));
        all_bodies.extend(p.bodies.iter().cloned());
        for body in &p.bodies {
            if sink {
                continue;
            }
            if names_sheet(body) {
                named = true;
            }
            if runs {
                match split(body) {
                    Ok(s) => queue.extend(s.pieces),
                    Err(why) => {
                        if first.is_none() {
                            first = Some(Guard::Block {
                                rule: "G-WL parse",
                                piece: why,
                            });
                        }
                    }
                }
            }
        }
        match prog {
            Ok(Some((n, a))) => programs.push((p, n, a)),
            Ok(None) => {}
            Err(why) => {
                if first.is_none() {
                    first = Some(Guard::Block {
                        rule: "G-WL",
                        piece: format!("{} ({why})", show(&p)),
                    });
                }
            }
        }
    }
    // M1′ (c2f0b 9b2fe26fea): a body handed to cat can still reach a shell down the pipe
    let runner = programs
        .iter()
        .any(|(_, n, _)| RUNNERS.contains(&n.as_str()));
    if runner && all_bodies.iter().any(|b| names_sheet(b)) {
        named = true;
    }
    if !named {
        return Guard::Pass;
    }
    for (p, name, _) in &programs {
        if SSH_LIKE.contains(&name.as_str()) {
            return Guard::Block {
                rule: "G-SSH",
                piece: show(p),
            };
        }
    }
    if let Some(g) = first {
        return g;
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

/// The words of every piece a command runs, split as [`judge`] splits it (keyguard layer A, afb95
/// r45 M2): a heredoc body handed to a shell or to ssh is split too, and so is the text after a
/// shell's `-c`. `Err` = the command (or such a body) cannot be split.
pub fn pieces_of(cmd: &str) -> Result<Vec<Vec<String>>, String> {
    let mut queue = split(cmd)?.pieces;
    let mut out = Vec::new();
    let mut i = 0;
    while i < queue.len() {
        let p = queue[i].clone();
        i += 1;
        if let Ok(Some((n, args))) = program_of(&p) {
            if SHELL_LIKE.contains(&n.as_str()) || SSH_LIKE.contains(&n.as_str()) {
                for b in &p.bodies {
                    queue.extend(split(b)?.pieces);
                }
            }
            if SHELL_LIKE.contains(&n.as_str()) {
                if let Some(at) = args.iter().position(|a| a == "-c") {
                    if let Some(text) = args.get(at + 1) {
                        queue.extend(split(text)?.pieces);
                    }
                }
            }
        }
        out.push(p.words);
    }
    Ok(out)
}

/// `SIGN-` only at the start of a word: DESIGN-notes.md names no sheet, while ./SIGN-, /SIGN-, a quote,
/// =SIGN- or $(…SIGN- in front still count (f163c r3 L1, c2f0b: any character that is not a letter or digit)
fn names_sheet(text: &str) -> bool {
    let word_start = |i: usize| {
        text[..i]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric())
    };
    text.contains("sheetcut/") || text.match_indices("SIGN-").any(|(i, _)| word_start(i))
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
        texts: Vec::new(),
    };
    lx.list(None)?;
    for p in &mut lx.pieces {
        for s in std::mem::take(&mut p.body_slots) {
            p.bodies.push(lx.texts.get(s).cloned().unwrap_or_default());
        }
    }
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
    /// heredoc bodies and comments as [start, end) character ranges (not in the visible text)
    bodies: Vec<(usize, usize)>,
    /// heredoc body texts, by slot
    texts: Vec<String>,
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
        let mut heredocs: Vec<(String, bool, usize)> = Vec::new();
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
                    for (delim, strip_tabs, slot) in heredocs.drain(..) {
                        self.skip_body(&delim, strip_tabs, slot);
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
                        let slot = self.texts.len();
                        self.texts.push(String::new());
                        cur.body_slots.push(slot);
                        heredocs.push((delim, op == "<<-", slot));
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

    /// read a heredoc body up to and including the delimiter line into its slot; it is not visible text
    fn skip_body(&mut self, delim: &str, strip_tabs: bool, slot: usize) {
        let start = self.i;
        let mut body = String::new();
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
            body.push_str(&line);
            body.push('\n');
        }
        self.bodies.push((start, self.i));
        if let Some(t) = self.texts.get_mut(slot) {
            *t = body;
        }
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
        if !cur.words.is_empty() || !cur.redirs.is_empty() || !cur.body_slots.is_empty() {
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

fn is_walk_run(name: &str) -> bool {
    name.starts_with("walk-run") && name.ends_with(".sh")
}

/// The walk shell (walk-run-*.sh): its usage puts --shim first, so --copy / --check-only may be anywhere.
fn walk_run_ok(args: &[String], redirs: &[(String, String)]) -> Result<(), String> {
    if args.iter().any(|a| a == "--copy" || a == "--check-only") {
        targets_ok(redirs, |_| true)
    } else {
        Err("walk-run only with --check-only or --copy".into())
    }
}

/// Whether one program, used this way, is on the allow list.
fn allowed(name: &str, args: &[String], redirs: &[(String, String)]) -> Result<(), String> {
    let none = |_: &str| false;
    match name {
        _ if is_walk_run(name) => walk_run_ok(args, redirs),
        "bash" | "sh" | "zsh" | "dash" => {
            // the walk shell run through bash (bash walk-run-….sh --shim … --copy …) is the walk shell
            if args.first().is_some_and(|a| is_walk_run(base(a))) {
                return walk_run_ok(&args[1..], redirs);
            }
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
            // consent: sending a sheet for Andy's Touch ID (ask) and the read-only status / tail; install,
            // uninstall, stop, ask-stop and run-once stay out (c2f0b r4 L1, kept as N after f163c's check)
            Some("consent") => match args.get(1).map(String::as_str) {
                Some("ask" | "status" | "tail") => targets_ok(redirs, |_| true),
                _ => Err("aib consent only with ask, status or tail".into()),
            },
            _ => Err("aib only with dm, dm-queue, now, memory or consent".into()),
        },
        "shasum" | "sha256sum" | "wc" | "ls" | "stat" | "cmp" | "tr" | "cut" | "sort" | "uniq"
        | "od" | "basename" | "dirname" | "date" | "true" | "false" | "test" | "[" | "[["
        | "cd" | "pwd" => targets_ok(redirs, none),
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

/// The last five hex digits of a Claude session id. AIB names a seat by the tail of the session uuid it
/// was **opened** with (seat_address.uuid_tail5), but Claude gives a new session id after /clear and
/// after compaction: measured 12-06 08:1x, seat 68e1/fc7f9 was running session …-56ba27dd854d. So this
/// tail is the seat code only until the seat's first /clear or compaction, and `--seats` cannot be
/// trusted to find a seat: the hook line should leave `--seats` out (every session judged; a command
/// that names no sheet passes anyway). The tail is kept as a label for the log. Not a uuid ⇒ None.
pub fn seat_of_session(session: &str) -> Option<String> {
    let s = session.trim();
    let uuid_shaped = s.len() == 36
        && s.chars().enumerate().all(|(n, c)| {
            if matches!(n, 8 | 13 | 18 | 23) {
                c == '-'
            } else {
                c.is_ascii_hexdigit()
            }
        });
    if !uuid_shaped {
        return None;
    }
    let tail = &s[s.len() - 5..];
    if tail.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(tail.to_ascii_lowercase())
    } else {
        None
    }
}

/// How the hook runs, taken **only** from the arguments of the hook command in Claude Code's
/// settings (c2f0b dbf9afedd4 M2): `--warn` (print and log, exit 0) and `--seats fc7f9,c2f0b` (judge
/// only sessions whose id ends in one of these; a session that cannot be told is judged anyway, L1).
/// `--seats` matches session-id tails, which stop being seat codes after a /clear or a compaction
/// (see `seat_of_session`): leave it out unless the seats were just opened. There is no off switch: to stop
/// it, take the hook line out of the settings. A file an AI can write in one line is not a switch here.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GuardArgs {
    pub warn: bool,
    pub seats: Vec<String>,
}

/// Unknown arguments are ignored (block stays the default).
pub fn guard_args(args: &[String]) -> GuardArgs {
    let mut g = GuardArgs::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--warn" => g.warn = true,
            "--seats" => {
                i += 1;
                if let Some(v) = args.get(i) {
                    g.seats = v
                        .split(|c: char| c == ',' || c.is_whitespace())
                        .filter(|s| !s.is_empty())
                        .map(str::to_ascii_lowercase)
                        .collect();
                }
            }
            _ => {}
        }
        i += 1;
    }
    g
}

/// Whether the seathook config file tries to set the guard (it has no say; main warns and goes on).
pub fn config_tries_guard(text: &str) -> bool {
    text.lines().any(|l| {
        let l = l.split('#').next().unwrap_or("");
        l.split_once('=')
            .is_some_and(|(k, _)| k.trim().starts_with("sheetguard"))
    })
}

/// Whether this seat is judged: an empty list = every seat; a seat that cannot be told is judged (L1).
pub fn seat_in_scope(g: &GuardArgs, seat: Option<&str>) -> bool {
    match seat {
        None => true,
        Some(s) => g.seats.is_empty() || g.seats.iter().any(|x| x == s),
    }
}
