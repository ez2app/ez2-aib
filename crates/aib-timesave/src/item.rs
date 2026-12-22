//! What the base runs, and what each one is doing. The list is the base's own: nothing a plugin
//! answers can add to it, take from it or change it.

use crate::tree::hash_parts;
use aib_knife::spec::Knife;
use aib_timesave_api as api;

/// The states of one item. `Reused` is there for the form's sake: in this version nothing gets it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    Wait,
    Reused,
    Base,
    Run,
    Bit,
    Miss,
    Wrong,
    NoRun,
    /// It ended well, or nobody could look: nothing speaks against it and nothing proves it. Neither
    /// passed nor failed.
    Unsure,
}

pub const STATES: [State; 9] = [
    State::Wait,
    State::Reused,
    State::Base,
    State::Run,
    State::Bit,
    State::Miss,
    State::Wrong,
    State::NoRun,
    State::Unsure,
];

impl State {
    /// The word in the ledger and in `--json` (the first eight are aib-test's).
    pub fn word(self) -> &'static str {
        match self {
            State::Wait => "wait",
            State::Reused => "reused",
            State::Base => "base",
            State::Run => "run",
            State::Bit => "bit",
            State::Miss => "miss",
            State::Wrong => "wrong",
            State::NoRun => "norun",
            State::Unsure => "unsure",
        }
    }
    pub fn of(word: &str) -> Option<State> {
        STATES.into_iter().find(|s| s.word() == word)
    }
    /// Over for this round.
    pub fn ended(self) -> bool {
        !matches!(self, State::Wait | State::Base | State::Run)
    }
    /// Somebody has to look at it.
    pub fn red(self) -> bool {
        matches!(self, State::Miss | State::Wrong | State::NoRun)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum What {
    /// A command of the project, in this folder of it.
    /// `test`: it runs tests, so "no test ran" is no pass. `hidden`: the line of
    /// it that may end well though a part of it did not.
    Command {
        argv: Vec<String>,
        dir: String,
        test: bool,
        hidden: Option<String>,
    },
    Knife(Box<Knife>),
    /// Something that belongs in the list and cannot be run: a line of a knife file that is no
    /// knife, a part of the project with no way to check it. It stays in the total as "did not
    /// run" or "not sure"; `why` is a fixed word.
    Cannot {
        why: &'static str,
        text: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// What a plugin is told of it; `ask.id` is its id everywhere.
    pub ask: api::Item,
    /// For people.
    pub label: String,
    pub what: What,
    /// Its tool keeps what it built and is quick when nothing changed: that is the tool's merit,
    /// no plugin's.
    pub cached: bool,
}

/// Tools that build, and keep what they built.
const KEEPS: &[&str] = &[
    "go",
    "cargo",
    "gradle",
    "gradlew",
    "mvn",
    "mvnw",
    "dotnet",
    "swift",
    "xcodebuild",
    "flutter",
    "make",
    "cmake",
    "ctest",
    "bazel",
    "turbo",
    "nx",
    "tsc",
];

/// Is a tool that keeps what it built named in this line?
pub fn keeps(line: &str) -> bool {
    line.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|w| KEEPS.contains(&w))
}

impl Item {
    pub fn id(&self) -> &str {
        &self.ask.id
    }

    /// It ran the last time and did not pass: the base runs it first, whatever a plugin says.
    pub fn red_before(&self) -> bool {
        let last = self.ask.last.as_ref();
        last.is_some_and(|l| !matches!(l.state.as_str(), "bit" | "unsure"))
    }

    pub fn command(stage: u32, label: String, argv: Vec<String>, dir: String, test: bool) -> Item {
        let mut parts: Vec<&[u8]> = vec![b"command", dir.as_bytes()];
        parts.extend(argv.iter().map(String::as_bytes));
        let mut needs = Vec::new();
        if let Some(p) = argv.first() {
            // a program of the project's own (`./gradlew`) is looked for in its folder
            let name = match p.strip_prefix("./") {
                Some(own) if !dir.is_empty() => format!("./{dir}/{own}"),
                _ => p.clone(),
            };
            needs.push(api::Need::Program { name });
        }
        Item {
            ask: api::Item {
                id: hash_parts(parts),
                stage,
                files: Vec::new(),
                needs,
                secs: None,
                last: None,
            },
            label,
            // types and builds, and tests that build first
            cached: !test || argv.iter().any(|a| keeps(a)),
            what: What::Command {
                argv,
                dir,
                test,
                hidden: None,
            },
        }
    }

    pub fn cannot(label: String, why: &'static str, text: String) -> Item {
        Item {
            ask: api::Item {
                id: hash_parts([
                    b"cannot".as_slice(),
                    label.as_bytes(),
                    why.as_bytes(),
                    text.as_bytes(),
                ]),
                stage: 0,
                files: Vec::new(),
                needs: Vec::new(),
                secs: None,
                last: None,
            },
            label,
            what: What::Cannot { why, text },
            cached: false,
        }
    }

    /// A knife's id is what it does, not its place in its file: one put in above it changes
    /// nothing of it.
    pub fn knife(k: Knife) -> Item {
        let id = knife_id(&k);
        let needs = vec![
            api::Need::Program {
                name: k.cmd.first().cloned().unwrap_or_default(),
            },
            api::Need::Once {
                file: k.file.clone(),
                text: k.old.clone(),
            },
        ];
        Item {
            ask: api::Item {
                id,
                stage: 0,
                files: vec![k.file.clone()],
                needs,
                secs: None,
                last: None,
            },
            label: k.name.clone(),
            what: What::Knife(Box::new(k)),
            cached: false,
        }
    }
}

pub fn knife_id(k: &Knife) -> String {
    let mut parts: Vec<&[u8]> = vec![
        b"knife",
        k.file.as_bytes(),
        k.old.as_bytes(),
        k.new.as_bytes(),
        k.expect_fail.as_bytes(),
    ];
    parts.extend(k.cmd.iter().map(String::as_bytes));
    hash_parts(parts)
}

/// Two items with one id would be one row: said before anything runs.
pub fn twice(items: &[Item]) -> Option<(&Item, &Item)> {
    let mut seen = std::collections::BTreeMap::new();
    for i in items {
        if let Some(other) = seen.insert(i.id(), i) {
            return Some((other, i));
        }
    }
    None
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn knife(name: &str, old: &str) -> Knife {
        Knife {
            name: name.into(),
            file: "src/a.txt".into(),
            old: old.into(),
            new: "x".into(),
            expect_fail: "t".into(),
            cmd: vec!["cargo".into(), "test".into()],
            timeout_s: 60,
        }
    }

    #[test]
    fn a_knife_is_known_by_what_it_does_not_by_its_name_or_place() {
        let a = Item::knife(knife("A#001", "one"));
        assert_eq!(a.id(), Item::knife(knife("A#002", "one")).id());
        assert_ne!(a.id(), Item::knife(knife("A#001", "two")).id());
        let two = [a.clone(), Item::knife(knife("other name", "one"))];
        assert!(twice(&two).is_some(), "reason: twins_not_seen");
        assert!(twice(&two[..1]).is_none());
    }

    #[test]
    fn a_commands_words_do_not_run_together() {
        let c = |argv: &[&str], dir: &str| {
            Item::command(
                0,
                "x".into(),
                argv.iter().map(|s| (*s).into()).collect(),
                dir.into(),
                false,
            )
            .ask
            .id
        };
        assert_ne!(c(&["ab", "c"], ""), c(&["a", "bc"], ""));
        assert_ne!(c(&["a"], "b"), c(&["b"], "a"));
    }
}
