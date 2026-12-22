// SPDX-License-Identifier: Apache-2.0
//! The problem report (1.x `aib support`, written anew for 2.0): the user presses one button,
//! reads every line that would be in the file, and only then decides whether to keep it and
//! whether to send it. **Nothing here sends anything.**
//!
//! How private things stay out: this crate never opens a conversation, the second brain, a
//! persona, a key store, a project or a log, so there is nothing to take out afterwards. What it
//! does read (the self-check, the plugin files, the system's version) is not copied either: each
//! value has to pass its own narrow shape in [`shape`], and one that does not is left out and
//! counted ([`Report::hidden`]). The self-check's sentences are never taken: some name a folder.
//!
//! When in doubt a thing is not collected, and [`Report::text`] says so: a plugin AIB does not
//! know has a name that may be a customer's or a project's, so it is `other-plugin-1` unless the
//! user asks for names ([`Choice::names`]).
//!
//! This is not a wall against a program on the same account (DEV-RULES R24); it keeps the user
//! from sending by accident what they would not have sent on purpose.
//!
//! A new row in `aibd selfcheck` needs a decision here ([`CHECKS`]); a test compares the two.

pub mod cli;
pub mod gather;
pub mod save;
pub mod shape;
pub mod words;

use words::Lang;

/// The file's first line of data; a reader that knows another version stops here.
pub const FORMAT: &str = "aib-support/v1";

/// The self-check's rows that may be in a report. A row not listed is counted, not named.
pub const CHECKS: &[&str] = &[
    "version",
    "config",
    "lineage_m1",
    "sigchld",
    "process_management",
    "windows_job",
    "pairing",
    "web_live",
    "seat_reaper",
    "pid1_no_init",
    "starter",
    "starter_installed",
];

/// The self-check's extra facts that may follow a row's status: fixed codes, never sentences.
/// `source` says a row is about the shell the check ran in, not the running aibd.
pub const NOTES: &[&str] = &["reason", "tag", "disposition", "method", "source"];

/// The ones that are not taken: they tell nothing the status does not.
pub const NOTES_NOT_TAKEN: &[&str] = &[
    "survivors",
    "web_live",
    "starter_kind",
    "starter_sha256",
    "installed_sha256",
];

/// The three parts of a report; each can be left out by the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Versions,
    Plugins,
    Checks,
}

impl Part {
    pub const ALL: [Part; 3] = [Part::Versions, Part::Plugins, Part::Checks];

    pub fn id(self) -> &'static str {
        match self {
            Part::Versions => "versions",
            Part::Plugins => "plugins",
            Part::Checks => "checks",
        }
    }

    pub fn from_id(s: &str) -> Option<Part> {
        Part::ALL.into_iter().find(|p| p.id() == s)
    }
}

/// One installed plugin, as its own file and the user's switches say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plugin {
    pub name: String,
    pub version: String,
    /// `None`: the switches could not be read.
    pub on: Option<bool>,
    /// `ok`, `builtin`, `name_of_builtin` or [`aib_plugin::No::word`].
    pub runs: String,
    /// AIB's own or in AIB's catalog, so its name tells nothing about the user.
    pub known: bool,
}

/// One row of `aibd selfcheck --json`, without its sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub name: String,
    pub status: String,
    pub notes: Vec<(String, String)>,
}

/// What was read on this computer. A part that could not be read says so (`None`): a report
/// never shows an unread part as an empty one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    /// Unix seconds.
    pub at: u64,
    /// `aibd 0.2.0-preview.25 macos-aarch64 [label]`, as `aibd --version` prints it.
    pub version_line: Option<String>,
    /// The system's name and version, e.g. `macos 27.1`; a rolling Linux has no version.
    pub system: Option<(String, Option<String>)>,
    pub plugins: Option<Vec<Plugin>>,
    /// AIB's built-in plugins are among them. Only aibd knows those: without it their switches
    /// were not read, and the report says so.
    pub builtins_read: bool,
    /// The plugin area's own folders are among them.
    pub folders_read: bool,
    /// Folders in the plugin area that are no readable plugin.
    pub not_plugins: usize,
    pub checks: Option<Vec<Check>>,
}

/// What the user chose.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choice {
    pub leave_out: Vec<Part>,
    /// Put the names of the plugins AIB does not know in too.
    pub names: bool,
}

/// A finished report: [`Report::text`] is what the user reads and what the file holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    text: String,
    hidden: usize,
}

impl Report {
    /// The whole file, as shown.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// How many values did not have the shape they should have and were left out.
    pub fn hidden(&self) -> usize {
        self.hidden
    }
}

/// What follows once the report has been shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    Save,
    Ask,
    Stop,
}

/// What came of the values while the report was made.
#[derive(Default)]
struct Tally {
    /// Left out for their shape.
    hidden: usize,
    /// Names of plugins AIB does not know: put in, and asked for but not put in.
    named: usize,
    held: usize,
}

/// Saved without asking only when told to; asked only where a person can answer.
pub fn next(told_to_save: bool, person_here: bool) -> Next {
    match (told_to_save, person_here) {
        (true, _) => Next::Save,
        (false, true) => Next::Ask,
        (false, false) => Next::Stop,
    }
}

/// Whether the answer is a yes; anything else, an empty line too, is a no.
pub fn agreed(said: &str) -> bool {
    matches!(said.trim().to_lowercase().as_str(), "y" | "yes")
}

/// Makes the report from what was read. `users`: what this account is called; a plugin name that
/// holds one of them is not shown even when the user asked for names.
pub fn make(facts: &Facts, choice: &Choice, lang: Lang, users: &[String]) -> Report {
    let w = lang.words();
    let mut tally = Tally::default();
    let mut t = String::new();
    let mut line = |s: &str| {
        t.push_str(s);
        t.push('\n');
    };
    line(w.title);
    line(w.not_sent);
    line("");
    line(&format!("format = {FORMAT}"));
    line(&format!("made_at = {}", shape::utc(facts.at)));

    for part in Part::ALL {
        line("");
        line(&format!("[{}] {}", part.id(), w.part(part)));
        if choice.leave_out.contains(&part) {
            line(w.left_out);
            continue;
        }
        let rows = match part {
            Part::Versions => Some(versions(facts, &mut tally.hidden)),
            Part::Plugins => plugins(facts, choice, users, &mut tally),
            Part::Checks => checks(facts, &mut tally.hidden),
        };
        match rows {
            None => line(w.unread),
            Some(rows) if rows.is_empty() => line(w.none),
            Some(rows) => {
                line(match part {
                    Part::Versions => w.versions_legend,
                    Part::Plugins => w.plugins_legend,
                    Part::Checks => w.legend,
                });
                rows.iter().for_each(|r| line(r));
            }
        }
    }

    line("");
    line(&format!("[not_included] {}", w.not_included));
    for (i, what) in w.never.iter().enumerate() {
        // with names in, that line says so, and that they may hold any of the others
        let names_in = i == words::NEVER_NAMES && tally.named > 0;
        line(&format!("- {}", if names_in { w.names_in } else { what }));
    }
    for (n, said) in [(tally.held, w.names_held), (tally.hidden, w.hidden)] {
        if n > 0 {
            line(&format!("- {}", said.replace("{n}", &n.to_string())));
        }
    }
    Report {
        text: t,
        hidden: tally.hidden,
    }
}

/// `value` when it is there, else `?` and one more hidden.
fn or_hidden(value: Option<String>, hidden: &mut usize) -> String {
    value.unwrap_or_else(|| {
        *hidden += 1;
        "?".to_owned()
    })
}

fn versions(facts: &Facts, hidden: &mut usize) -> Vec<String> {
    let mut out = Vec::new();
    match &facts.version_line {
        None => out.push("aib = unread".to_owned()),
        Some(l) => {
            let mut words = l.split_whitespace();
            let named = words.next() == Some("aibd");
            let version = words.next().filter(|_| named).and_then(shape::version);
            out.push(format!("aib = {}", or_hidden(version, hidden)));
            let platform = words.next().filter(|_| named).and_then(shape::code);
            out.push(format!("platform = {}", or_hidden(platform, hidden)));
            if let Some(label) = words.next() {
                let label = or_hidden(shape::label(label), hidden);
                out.push(format!("label = {label}"));
            }
        }
    }
    match &facts.system {
        None => out.push("system = unread".to_owned()),
        Some((name, version)) => {
            let name = or_hidden(shape::code(name), hidden);
            let version = match version {
                Some(v) => or_hidden(shape::digits(v), hidden),
                None => "no_version".to_owned(),
            };
            out.push(format!("system = {name} {version}"));
        }
    }
    out
}

fn plugins(
    facts: &Facts,
    choice: &Choice,
    users: &[String],
    tally: &mut Tally,
) -> Option<Vec<String>> {
    let mut out = Vec::new();
    let mut others = 0usize;
    for p in facts.plugins.as_ref()? {
        let name = if p.known {
            or_hidden(shape::plugin_name(&p.name, &[]), &mut tally.hidden)
        } else if let Some(name) = own_name(p, choice, users, tally) {
            name
        } else {
            others += 1;
            format!("other-plugin-{others}")
        };
        let version = or_hidden(shape::version(&p.version), &mut tally.hidden);
        let on = match p.on {
            Some(true) => "on",
            Some(false) => "off",
            None => "switch_unread",
        };
        let runs = or_hidden(shape::code(&p.runs), &mut tally.hidden);
        out.push(format!("{name} = {version}, {on}, {runs}"));
    }
    if !facts.builtins_read {
        out.push("builtin_plugins = unread".to_owned());
    }
    if !facts.folders_read {
        out.push("plugin_folders = unread".to_owned());
    }
    if facts.not_plugins > 0 {
        out.push(format!("folders_not_read = {}", facts.not_plugins));
    }
    Some(out)
}

/// The name of a plugin AIB does not know, when the user asked for names and it may be shown.
fn own_name(p: &Plugin, choice: &Choice, users: &[String], tally: &mut Tally) -> Option<String> {
    if !choice.names {
        return None;
    }
    let name = shape::plugin_name(&p.name, users);
    match name {
        Some(_) => tally.named += 1,
        None => tally.held += 1,
    }
    name
}

fn checks(facts: &Facts, hidden: &mut usize) -> Option<Vec<String>> {
    let mut out = Vec::new();
    let (mut unnamed, mut failed) = (0usize, 0usize);
    for c in facts.checks.as_ref()? {
        if !CHECKS.contains(&c.name.as_str()) {
            unnamed += 1;
            failed += usize::from(c.status.starts_with("failed"));
            continue;
        }
        let mut row = format!("{} = {}", c.name, or_hidden(shape::code(&c.status), hidden));
        for (k, v) in &c.notes {
            if NOTES.contains(&k.as_str()) {
                row.push_str(&format!(", {k} {}", or_hidden(shape::code(v), hidden)));
            }
        }
        out.push(row);
    }
    // a newer aibd's rows: said, so that a failed one does not look like none
    if unnamed > 0 {
        out.push(format!("rows_not_known = {unnamed}, failed {failed}"));
    }
    Some(out)
}

#[cfg(test)]
mod tests;
