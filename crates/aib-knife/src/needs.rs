//! Which tests need something a machine may not have (`docs/policy/test-needs.tsv`,
//! DESIGN-env-check r2 §4), and what that says about their result.
//!
//! The list never lets anything through: a test on it whose need is not there **did not run**
//! (R46), green or red, and a round with one is not evidence. The caller reads the list from the
//! git content of the commit under test, not from the work tree. Pure; used by
//! `aib-xtask suite-run` and, once connected, the knife engine.

use std::collections::{BTreeMap, BTreeSet};

/// Where the list is, from the repository's root.
pub const LIST: &str = "docs/policy/test-needs.tsv";

/// The only words a need may be.
pub const WORDS: [&str; 14] = [
    "browser",
    "desktop",
    "git",
    "macos",
    "node",
    "not-nohup",
    "not-root",
    "php",
    "plain-git",
    "python3",
    "ssh",
    "ssh-keygen",
    "stdin-pipe",
    "windows",
];

/// Whether this machine has a need: `Some(true)` has it, `Some(false)` does not, `None` not
/// measured. A word with no entry is not measured either.
pub type Have = BTreeMap<&'static str, Option<bool>>;

/// Test id (`package::kind::target::test name`) ⇒ its needs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct List(BTreeMap<String, BTreeSet<String>>);

impl List {
    /// The first need of `test` this machine is not known to have.
    pub fn lacks(&self, test: &str, have: &Have) -> Option<&str> {
        self.0
            .get(test)?
            .iter()
            .find(|n| have.get(n.as_str()).copied().flatten() != Some(true))
            .map(String::as_str)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Tests on the list that are not among `known`: a renamed test, a row for nothing.
    pub fn not_among<'a>(&'a self, known: &BTreeSet<String>) -> Vec<&'a str> {
        self.0
            .keys()
            .filter(|t| !known.contains(*t))
            .map(String::as_str)
            .collect()
    }
}

/// The kinds of a test target as the id writes them.
pub const KINDS: [&str; 4] = ["bin", "doc", "lib", "test"];

/// Read the list: `test<TAB>need[,need]<TAB>why<TAB>who agreed`, `#` comments and empty lines
/// apart. One wrong row refuses the whole list, with its line number.
pub fn parse(text: &str) -> Result<List, String> {
    let mut out = BTreeMap::new();
    for (i, line) in text.lines().enumerate() {
        let at = format!("line {}", i + 1);
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        let [test, needs, why, who] = cols.as_slice() else {
            return Err(format!("{at}: {} columns, not 4", cols.len()));
        };
        if why.trim().is_empty() || who.trim().is_empty() {
            return Err(format!("{at}: no reason, or nobody agreed"));
        }
        if test.contains(['*', '?']) {
            return Err(format!("{at}: a test is written whole, no wildcard"));
        }
        let parts: Vec<&str> = test.splitn(4, "::").collect();
        if parts.len() != 4 || parts.iter().any(|p| p.is_empty()) || !KINDS.contains(&parts[1]) {
            return Err(format!("{at}: not package::kind::target::test"));
        }
        let mut set = BTreeSet::new();
        for n in needs.split(',') {
            if !WORDS.contains(&n) {
                return Err(format!("{at}: {n:?} is not a need this knows"));
            }
            set.insert(n.to_owned());
        }
        if out.insert((*test).to_owned(), set).is_some() {
            return Err(format!("{at}: the test is on the list twice"));
        }
    }
    Ok(List(out))
}

/// Before a knife whose named test is `test`: `Err("env:<need>")` = write it down as `NOT-RUN`
/// with that reason and go on. It stays in the total; the round is not evidence until it ran,
/// in a plan made again, on a machine that has the need.
pub fn before_knife(list: &List, test: &str, have: &Have) -> Result<(), String> {
    match list.lacks(test, have) {
        Some(n) => Err(format!("env:{n}")),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROWS: &str = "# comment\n\n\
a::test::cli::reads_a_locked_file\tnot-root\troot reads any file\tseat\n\
a::lib::a::m::signs\tssh-keygen,git\tcalls both\tseat\n";

    fn have(root: bool, keygen: Option<bool>) -> Have {
        Have::from([
            ("not-root", Some(!root)),
            ("git", Some(true)),
            ("ssh-keygen", keygen),
        ])
    }

    #[test]
    fn a_test_lacks_what_is_missing_or_not_measured() {
        let l = parse(ROWS).expect("list");
        assert_eq!(l.len(), 2);
        let t = "a::test::cli::reads_a_locked_file";
        assert_eq!(
            l.lacks(t, &have(true, Some(true))),
            Some("not-root"),
            "root"
        );
        assert_eq!(l.lacks(t, &have(false, Some(true))), None, "not_root");
        let s = "a::lib::a::m::signs";
        assert_eq!(l.lacks(s, &have(false, Some(true))), None, "both_there");
        assert_eq!(
            l.lacks(s, &have(false, Some(false))),
            Some("ssh-keygen"),
            "missing"
        );
        assert_eq!(
            l.lacks(s, &have(false, None)),
            Some("ssh-keygen"),
            "unknown"
        );
        assert_eq!(l.lacks(s, &Have::new()), Some("git"), "no_entry");
        // the same test name in another target is another test
        assert_eq!(
            l.lacks("b::test::cli::reads_a_locked_file", &have(true, None)),
            None,
            "same_name_elsewhere"
        );
    }

    #[test]
    fn a_knife_whose_need_is_missing_is_not_run_and_says_which() {
        let l = parse(ROWS).expect("list");
        let t = "a::test::cli::reads_a_locked_file";
        assert_eq!(
            before_knife(&l, t, &have(true, None)),
            Err("env:not-root".into())
        );
        assert_eq!(before_knife(&l, t, &have(false, None)), Ok(()));
    }

    #[test]
    fn one_wrong_row_refuses_the_list() {
        let good = "a::test::cli::x\tgit\twhy\tseat";
        assert!(parse(good).is_ok(), "good_row");
        for (bad, why) in [
            ("a::test::cli::x\tgit\twhy", "3_columns"),
            ("a::test::cli::x\tgit\t \tseat", "no_reason"),
            ("a::test::cli::x\tgit\twhy\t", "nobody"),
            ("a::test::cli::*\tgit\twhy\tseat", "wildcard"),
            ("x\tgit\twhy\tseat", "short_name"),
            ("a::tests::cli::x\tgit\twhy\tseat", "unknown_kind"),
            ("a::test::cli::x\tgti\twhy\tseat", "unknown_need"),
            ("a::test::cli::x\t\twhy\tseat", "no_need"),
        ] {
            assert!(parse(bad).is_err(), "refused {why}");
        }
        assert!(parse(&format!("{good}\n{good}")).is_err(), "twice");
    }

    #[test]
    fn a_row_for_a_test_that_is_not_there_is_said() {
        let l = parse(ROWS).expect("list");
        let known = BTreeSet::from(["a::lib::a::m::signs".to_owned()]);
        assert_eq!(
            l.not_among(&known),
            vec!["a::test::cli::reads_a_locked_file"]
        );
    }

    #[test]
    fn the_words_are_sorted_and_written_once() {
        let mut w = WORDS.to_vec();
        w.sort_unstable();
        w.dedup();
        assert_eq!(w, WORDS);
    }
}
