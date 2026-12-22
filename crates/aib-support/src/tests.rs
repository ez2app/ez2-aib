// SPDX-License-Identifier: Apache-2.0
use super::*;

fn plugin(name: &str, version: &str, known: bool) -> Plugin {
    Plugin {
        name: name.into(),
        version: version.into(),
        on: Some(true),
        runs: "ok".into(),
        known,
    }
}

fn check(name: &str, status: &str, notes: &[(&str, &str)]) -> Check {
    Check {
        name: name.into(),
        status: status.into(),
        notes: notes
            .iter()
            .map(|(k, v)| ((*k).into(), (*v).into()))
            .collect(),
    }
}

fn facts() -> Facts {
    Facts {
        at: 0,
        version_line: Some("aibd 0.2.0-preview.25 macos-aarch64 pv19-r1".into()),
        system: Some(("macos".into(), Some("27.1".into()))),
        plugins: Some(vec![
            plugin("disk-clean", "1.0.0", true),
            plugin("acme-shop", "2.1.0", false),
        ]),
        builtins_read: true,
        folders_read: true,
        not_plugins: 1,
        checks: Some(vec![
            check("config", "ok", &[]),
            check(
                "process_management",
                "unverified",
                &[("reason", "observed_clean")],
            ),
        ]),
    }
}

fn text(f: &Facts, c: &Choice) -> String {
    make(f, c, Lang::En, &["sam".to_owned()]).text().to_owned()
}

/// The whole report, so that any change to what a user is shown is seen here.
#[test]
fn the_report_holds_these_lines_and_no_others() {
    let got = text(&facts(), &Choice::default());
    let w = Lang::En.words();
    let mut want: Vec<String> = [
        w.title,
        w.not_sent,
        "",
        "format = aib-support/v1",
        "made_at = 1970-01-01T00:00:00Z",
        "",
        "[versions] Versions",
        w.versions_legend,
        "aib = 0.2.0-preview.25",
        "platform = macos-aarch64",
        "label = pv19-r1",
        "system = macos 27.1",
        "",
        "[plugins] Plugins",
        w.plugins_legend,
        "disk-clean = 1.0.0, on, ok",
        "other-plugin-1 = 2.1.0, on, ok",
        "folders_not_read = 1",
        "",
        "[checks] Self-check results",
        w.legend,
        "config = ok",
        "process_management = unverified, reason observed_clean",
        "",
        "[not_included] Not included",
    ]
    .map(str::to_owned)
    .into();
    want.extend(w.never.iter().map(|n| format!("- {n}")));
    // a legend is several lines
    let want: Vec<&str> = want.iter().flat_map(|l| l.split('\n')).collect();
    assert_eq!(got.lines().collect::<Vec<_>>(), want, "reason: lines");
}

/// Every place a value comes in is given a path, an address and a key; none may come out.
#[test]
fn nothing_private_comes_out_of_any_place_a_value_comes_in() {
    for bad in [
        "/Users/sam/acme",
        "sam@example.com",
        "sk-ant-abcdefghij0123456789",
    ] {
        let mut f = facts();
        f.version_line = Some(format!("aibd {bad} {bad} {bad}"));
        f.system = Some((bad.into(), Some(bad.into())));
        let mut p = plugin(bad, bad, true);
        p.runs = bad.into();
        let mut q = plugin(bad, bad, false);
        q.runs = bad.into();
        f.plugins = Some(vec![p, q]);
        f.checks = Some(vec![
            check(bad, "ok", &[]),
            check("config", bad, &[("reason", bad), (bad, "x")]),
        ]);
        for names in [false, true] {
            let c = Choice {
                names,
                ..Choice::default()
            };
            let r = make(&f, &c, Lang::En, &["sam".to_owned()]);
            assert!(
                !r.text().contains(bad),
                "reason: came_out {bad}\n{}",
                r.text()
            );
            assert!(r.hidden() > 0, "reason: not_counted {bad}");
            assert!(
                r.text().contains(&format!("{} value(s)", r.hidden())),
                "reason: not_said {bad}"
            );
        }
    }
}

#[test]
fn every_value_left_out_is_counted_once() {
    let mut f = facts();
    f.system = Some(("macos".into(), Some("27.1 beta".into())));
    let r = make(&f, &Choice::default(), Lang::En, &[]);
    assert!(r.text().contains("system = macos ?"), "reason: not_marked");
    assert_eq!(r.hidden(), 1, "reason: count");
}

#[test]
fn a_plugin_aib_does_not_know_is_named_only_when_asked() {
    let w = Lang::En.words();
    let asked = Choice {
        names: true,
        ..Choice::default()
    };
    let without = text(&facts(), &Choice::default());
    assert!(!without.contains("acme"), "reason: named_unasked");
    assert!(without.contains("other-plugin-1 ="), "reason: not_listed");
    assert!(!without.contains(w.names_in), "reason: says_names_are_in");
    let with = text(&facts(), &asked);
    assert!(
        with.contains("acme-shop = 2.1.0, on, ok"),
        "reason: not_named"
    );
    // the list of what is not in must not deny what is
    assert!(with.contains(w.names_in), "reason: names_in_not_said");
    assert!(
        !with.contains("other-plugin-1"),
        "reason: says_names_are_left_out"
    );
}

#[test]
fn switches_that_could_not_be_read_are_not_shown_as_on() {
    let mut f = facts();
    for p in f.plugins.iter_mut().flatten() {
        p.on = None;
    }
    let got = text(&f, &Choice::default());
    assert!(
        got.contains("disk-clean = 1.0.0, switch_unread, ok"),
        "reason: unread_switch\n{got}"
    );
}

/// A newer aibd's row that failed: neither lost nor named.
#[test]
fn a_row_not_known_here_is_said_and_a_failed_one_does_not_look_like_none() {
    let mut f = facts();
    f.checks = Some(vec![
        check("new_row", "failed:something", &[]),
        check("other_row", "ok", &[]),
    ]);
    let got = text(&f, &Choice::default());
    assert!(
        got.contains("rows_not_known = 2, failed 1"),
        "reason: row_lost\n{got}"
    );
    assert!(!got.contains("new_row"), "reason: row_named");
}

#[test]
fn it_is_saved_only_when_told_to_or_after_a_yes() {
    assert_eq!(next(true, false), Next::Save, "reason: told");
    assert_eq!(next(false, true), Next::Ask, "reason: not_asked");
    assert_eq!(next(false, false), Next::Stop, "reason: nobody_to_ask");
    for yes in ["y\n", " Yes\r\n"] {
        assert!(agreed(yes), "reason: yes {yes:?}");
    }
    for no in ["", "\n", "n\n", "no", "yy", "okay"] {
        assert!(!agreed(no), "reason: no {no:?}");
    }
}

#[test]
fn a_part_left_out_shows_none_of_its_lines_and_says_so() {
    for part in Part::ALL {
        let c = Choice {
            leave_out: vec![part],
            ..Choice::default()
        };
        let got = text(&facts(), &c);
        assert!(
            got.contains(Lang::En.words().left_out),
            "reason: not_said {part:?}"
        );
        for (p, line) in [
            (Part::Versions, "aib = 0.2.0-preview.25"),
            (Part::Plugins, "disk-clean ="),
            (Part::Checks, "config = ok"),
        ] {
            assert_eq!(got.contains(line), p != part, "reason: {part:?} {line}");
        }
    }
}

#[test]
fn a_part_that_could_not_be_read_is_not_shown_as_empty() {
    let f = Facts::default();
    let got = text(&f, &Choice::default());
    let w = Lang::En.words();
    assert_eq!(
        got.matches(w.unread).count(),
        2,
        "reason: unread_not_said\n{got}"
    );
    assert!(
        got.contains("aib = unread"),
        "reason: version_unread_not_said"
    );
    assert!(
        got.contains("system = unread"),
        "reason: system_unread_not_said"
    );
    assert!(!got.contains(w.none), "reason: unread_shown_as_none");
    let mut empty = Facts {
        plugins: Some(Vec::new()),
        builtins_read: true,
        folders_read: true,
        ..Facts::default()
    };
    assert!(
        text(&empty, &Choice::default()).contains(w.none),
        "reason: none_not_said"
    );
    empty.builtins_read = false;
    let got = text(&empty, &Choice::default());
    assert!(
        got.contains("builtin_plugins = unread") && !got.contains(w.none),
        "reason: unread_builtins_shown_as_none"
    );
    empty.builtins_read = true;
    empty.folders_read = false;
    let got = text(&empty, &Choice::default());
    assert!(
        got.contains("plugin_folders = unread") && !got.contains(w.none),
        "reason: unread_folders_shown_as_none"
    );
}

/// What stands in quotes right after each of `after` in aibd's self-check (its tests aside).
fn quoted_in_selfcheck(after: &[&str]) -> Vec<String> {
    let src = include_str!("../../aibd/src/selfcheck.rs");
    let src = src.split("#[cfg(test)]").next().unwrap_or(src);
    let quoted = |s: &str| {
        let s = s.trim_start().strip_prefix('"')?;
        s.split('"').next().map(str::to_owned)
    };
    let mut got: Vec<String> = after
        .iter()
        .flat_map(|at| src.split(at).skip(1).filter_map(quoted))
        .collect();
    got.sort();
    got.dedup();
    got
}

fn sorted(lists: &[&[&str]]) -> Vec<String> {
    let mut all: Vec<String> = lists.concat().iter().map(|s| (*s).to_owned()).collect();
    all.sort();
    all
}

/// aibd's self-check gained a row or a fact: decide whether it may be in a report and add it to
/// [`CHECKS`], or to [`NOTES`] or [`NOTES_NOT_TAKEN`] (a row's sentence never is).
#[test]
fn every_row_of_the_self_check_has_been_decided_on() {
    let rows = quoted_in_selfcheck(&["Row::new(", "const N: &str = ", "const NAME: &str = "]);
    assert_eq!(rows, sorted(&[CHECKS]), "reason: rows_undecided");
    let notes = quoted_in_selfcheck(&["push(("]);
    assert_eq!(
        notes,
        sorted(&[NOTES, NOTES_NOT_TAKEN]),
        "reason: notes_undecided"
    );
}

#[test]
fn a_version_line_is_taken_only_from_an_aibd_and_a_free_label_never() {
    let mut f = facts();
    f.version_line = Some("other 0.2.0 macos-aarch64".into());
    let r = make(&f, &Choice::default(), Lang::En, &[]);
    assert!(
        r.text().contains("aib = ?\nplatform = ?\n"),
        "reason: other_program\n{}",
        r.text()
    );
    assert_eq!(r.hidden(), 2, "reason: count");
    f.version_line = Some("aibd 0.2.0 macos-aarch64 acme-corp".into());
    f.system = Some(("arch".into(), None));
    let got = text(&f, &Choice::default());
    assert!(got.contains("label = ?\n"), "reason: free_label\n{got}");
    assert!(
        got.contains("system = arch no_version\n"),
        "reason: no_version\n{got}"
    );
}

#[test]
fn one_value_left_out_is_said_whichever_part_it_is_in() {
    let w = Lang::En.words().hidden.replace("{n}", "1");
    let (mut v, mut p, mut c) = (facts(), facts(), facts());
    v.system = Some(("macos".into(), Some("x y".into())));
    p.plugins = Some(vec![plugin("disk-clean", "x y", true)]);
    c.checks = Some(vec![check("config", "x y", &[])]);
    for (part, f) in [("versions", v), ("plugins", p), ("checks", c)] {
        let r = make(&f, &Choice::default(), Lang::En, &[]);
        assert_eq!(r.hidden(), 1, "reason: count_{part}");
        assert!(r.text().contains(&w), "reason: not_said_{part}");
    }
}

/// Each of the account's names is looked for; a plugin that holds one is still listed, and the
/// report says why it has no name.
#[test]
fn a_name_that_may_be_the_accounts_is_held_back_and_that_is_said() {
    let w = Lang::En.words();
    let mut f = facts();
    f.plugins = Some(vec![
        plugin("kim-notes", "1.0.0", false),
        plugin("acme-shop", "2.0.0", false),
    ]);
    let asked = Choice {
        names: true,
        ..Choice::default()
    };
    let r = make(&f, &asked, Lang::En, &["sam".into(), "kim".into()]);
    let got = r.text();
    assert!(!got.contains("kim"), "reason: second_name");
    assert!(
        got.contains("other-plugin-1 = 1.0.0, on, ok\nacme-shop = 2.0.0"),
        "reason: not_listed\n{got}"
    );
    let said = w.names_held.replace("{n}", "1");
    assert!(got.contains(&said), "reason: held_not_said\n{got}");
    assert_eq!(r.hidden(), 0, "reason: called_a_wrong_shape");
    assert!(got.contains(w.names_in), "reason: names_in_not_said");
}

/// "The names are in" is never said of a report that has none.
#[test]
fn names_are_said_to_be_in_only_when_they_are() {
    let w = Lang::En.words();
    let mut c = Choice {
        names: true,
        leave_out: vec![Part::Plugins],
    };
    assert!(
        !text(&facts(), &c).contains(w.names_in),
        "reason: part_left_out"
    );
    c.leave_out.clear();
    let mut f = facts();
    f.plugins = None;
    assert!(!text(&f, &c).contains(w.names_in), "reason: part_unread");
    f.plugins = Some(vec![
        plugin("disk-clean", "1.0.0", true),
        plugin("sam-notes", "1.0.0", false),
    ]);
    assert!(!text(&f, &c).contains(w.names_in), "reason: all_held_back");
}

/// Every word that can stand after a name is explained: aib-plugin's reasons (a new one there is
/// added here), and this report's own.
#[test]
fn every_word_is_explained_in_every_language() {
    use aib_plugin::No;
    let no = [
        No::SwitchesUnread(String::new()),
        No::Off,
        No::PaidNotChecked,
        No::NoSum(String::new()),
        No::Missing("".into()),
        No::Outside("".into()),
        No::NotAFile("".into()),
        No::SumDiffers {
            bin: String::new(),
            want: String::new(),
            got: String::new(),
        },
    ];
    let own = [
        "ok",
        "builtin",
        "name_of_builtin",
        "switch_unread",
        "folders_not_read",
        "plugin_folders",
        "builtin_plugins",
    ];
    for l in Lang::ALL {
        let w = l.words();
        for word in no.iter().map(No::word).chain(own) {
            assert!(
                w.plugins_legend.contains(word),
                "reason: unexplained_{l:?}_{word}"
            );
        }
        for (legend, word) in [
            (w.versions_legend, "unread"),
            (w.versions_legend, "no_version"),
            (w.legend, "failed"),
            (w.legend, "unverified"),
            (w.legend, "unsupported"),
            (w.legend, "not_wired"),
            (w.legend, "rows_not_known"),
        ] {
            assert!(legend.contains(word), "reason: unexplained_{l:?}_{word}");
        }
    }
}
