// SPDX-License-Identifier: Apache-2.0
//! host-swap on a made-up host: the old and new builds are small shell scripts that answer the
//! calls the swap makes; systemd-run / systemctl are scripts that keep the timer in a folder.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use std::os::unix::fs::PermissionsExt;

const VERSION: &str = "aib-cloud-host 0.2.0-preview.20 linux-x86_64";
const COMMIT: &str = "724ecce49f5fa263edb30260d2fbb1e28f90d101";

fn build_info() -> String {
    format!("aib-build-info version=0.2.0-preview.20 commit={COMMIT} dirty=0;")
}

struct T {
    root: PathBuf,
    places: Places,
}

impl Drop for T {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn sh(p: &Path, body: &str) {
    fs::write(p, format!("#!/bin/sh\n{body}")).unwrap();
    fs::set_permissions(p, fs::Permissions::from_mode(0o755)).unwrap();
}

/// A build: `tag` makes the bytes differ; `extra` runs first (it may answer and exit).
fn build(tag: &str, extra: &str) -> String {
    format!(
        r#"# {tag}
{extra}
case "$1" in
  --version) echo "{VERSION}" ;;
  build-info) echo "{bi}" ;;
  op) echo '{{"lock":null,"unfinished":{{}},"opening":[]}}' ;;
  roster)
    case "$2" in
      check) exit 0 ;;
      entry-lines) echo 'command="/usr/local/sbin/ez2-host-gate s-abc",restrict ssh-ed25519 AAAA one' ;;
      ssh-lines) echo "ssh-line $4" ;;
      sudoers) echo "rule one" ; echo "rule two" ;;
    esac ;;
  site)
    case "$3" in
      add) echo "refused: ticket_missing" >&2 ; exit 2 ;;
      remove) echo "refused: bad_args" >&2 ; exit 2 ;;
    esac ;;
  *) exit 9 ;;
esac
"#,
        bi = build_info()
    )
}

/// A customer's table with every kind of line the gate reads (`gate.rs` `read_table_plan`), and
/// lines it would refuse: most have fewer than four words.
const LIST: &str = "# x\n\nname Pro\nplan 4\nterm 2027-01-31\nmem 5\ncpu 6\n\
    ct 1 101 s-abc abc.example\nct 3 103 s-new new.example waiting\n\
    ct 2 x s-bad bad.example\nweb 1 102 s-web web.example\nct\nct 4\nct 4 104\n";

fn setup(new_extra: &str) -> T {
    let n = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!("hostswap-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir(&root).unwrap();
    let root = root.canonicalize().unwrap();
    fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
    for d in [
        "sbin",
        "rosters",
        "customers",
        "var/lib/aib-cloud/ops",
        "proc",
        "in",
        "gate/ops",
        "state",
        "plans",
        "bin",
        "sd",
    ] {
        fs::create_dir_all(root.join(d)).unwrap();
    }
    let m = fs::metadata(&root).unwrap();
    let places = Places {
        hc: root.join("sbin/aib-cloud-host"),
        rosters: root.join("rosters"),
        customers: root.join("customers"),
        stopped_dir: root.join("var/lib/ez2-stopped"),
        root_dirs: vec![root.clone()],
        var_lib: root.join("var/lib"),
        host_lock: root.join("var/lib/aib-cloud/host.lock"),
        proc_root: root.join("proc"),
        self_exe: root.join("in/aib-cloud-host"),
        journals: root.join("var/lib/aib-cloud/ops"),
        page_store: root.join("gate"),
        page_results: root.join("state"),
        plan_dirs: vec![root.join("plans")],
        systemd_run: root.join("bin/systemd-run"),
        systemctl: root.join("bin/systemctl"),
        owner: (m.uid(), m.gid()),
        version_line: VERSION.to_owned(),
        build_info: build_info(),
    };
    sh(&places.hc, &build("old", ""));
    sh(&places.self_exe, &build("new", new_extra));
    fs::write(root.join("rosters/a.json"), "{}").unwrap();
    fs::write(root.join("customers/x.list"), LIST).unwrap();
    let sd = root.join("sd");
    sh(
        &places.systemd_run,
        &format!(
            r#"D={sd}
printf '%s\n' "$@" > "$D/args"
for a; do case "$a" in --unit=*) echo "${{a#--unit=}}" > "$D/unit" ;; esac; done
[ -f "$D/arm-fails" ] && exit 1
exit 0
"#,
            sd = sd.display()
        ),
    );
    sh(
        &places.systemctl,
        &format!(
            r#"D={sd}
case "$1" in
  list-units) [ -f "$D/old" ] && cat "$D/old"
    [ -f "$D/unit" ] && [ ! -f "$D/stopped" ] && echo "● $(cat "$D/unit").timer loaded active waiting undo"
    exit 0 ;;
  is-active) [ -f "$D/unit" ] && [ ! -f "$D/stopped" ] ; exit $? ;;
  stop) touch "$D/stopped" ; exit 0 ;;
esac
exit 1
"#,
            sd = sd.display()
        ),
    );
    T { root, places }
}

struct TestSys {
    clock: u64,
    lines: Vec<String>,
}

impl Sys for TestSys {
    fn run_once(&mut self, argv: &[String], time: Duration) -> Ran {
        let mut cmd = Command::new(&argv[0]);
        cmd.args(&argv[1..]);
        crate::probe::run_rc(&mut cmd, time)
    }
    /// The made-up clock moves on, and a little real time passes too: a child another test
    /// forked holds our open lock file (and a program file just written) until it execs, so a
    /// pause that took no time at all would use up a 60 s wait in one go (hs7: 1 in 3 runs).
    fn pause(&mut self, secs: u64) {
        self.clock += secs;
        let mut cmd = Command::new("sleep");
        cmd.arg("0.05");
        let _ = crate::probe::run_rc(&mut cmd, Duration::from_secs(5));
    }
    fn now(&self) -> u64 {
        1_765_500_000
    }
    fn elapsed(&self) -> u64 {
        self.clock
    }
    fn is_root(&self) -> bool {
        true
    }
    fn say(&mut self, line: &str) {
        self.lines.push(line.to_owned());
    }
}

fn sys() -> TestSys {
    TestSys {
        clock: 0,
        lines: Vec::new(),
    }
}

fn sha(p: &Path) -> String {
    sha_file(p).unwrap()
}

fn want(t: &T) -> Want {
    Want {
        old_sha: sha(&t.places.hc),
        new_sha: sha(&t.places.self_exe),
        commit: COMMIT.to_owned(),
        known: BTreeSet::new(),
    }
}

fn said(s: &TestSys, start: &str) -> bool {
    s.lines.iter().any(|l| l.starts_with(start))
}

fn kept_dir(t: &T) -> PathBuf {
    let k = t.places.keep_root();
    k.join(names(&k).unwrap().pop().unwrap())
}

fn args(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn the_arguments_are_read_exactly() {
    let h = "a".repeat(64);
    let g = "b".repeat(64);
    let cm = "c".repeat(40);
    let base = ["--old-sha", &h, "--new-sha", &g, "--commit", &cm];
    let mut ok = vec!["check"];
    ok.extend(base);
    assert!(matches!(parse(&args(&ok)), Some(Ask::Check(_))), "check");
    let mut ap = vec!["apply"];
    ap.extend(base);
    ap.extend(["--undo-min", "5", "--known", "id-1 x.y"]);
    let Some(Ask::Apply(w, 5)) = parse(&args(&ap)) else {
        panic!("apply")
    };
    assert_eq!(w.known.len(), 2, "known ids");
    // refused: no undo time for apply, one for check, a time out of 3..=30 or with a zero
    // before it, the same sha twice, a short commit, a known id with a space-less other sign
    let mut a = vec!["apply"];
    a.extend(base);
    assert_eq!(parse(&args(&a)), None, "apply_without_undo_min");
    let mut c = ok.clone();
    c.extend(["--undo-min", "5"]);
    assert_eq!(parse(&args(&c)), None, "check_with_undo_min");
    for m in ["2", "31", "05", "+5"] {
        let mut a = vec!["apply"];
        a.extend(base);
        a.extend(["--undo-min", m]);
        assert_eq!(parse(&args(&a)), None, "undo_min_{m}");
    }
    let same = ["check", "--old-sha", &h, "--new-sha", &h, "--commit", &cm];
    assert_eq!(parse(&args(&same)), None, "same_sha");
    let short = ["check", "--old-sha", &h, "--new-sha", &g, "--commit", "abc"];
    assert_eq!(parse(&args(&short)), None, "short_commit");
    let mut k = ok.clone();
    k.extend(["--known", "a;b"]);
    assert_eq!(parse(&args(&k)), None, "known_other_sign");
    let mut nh = ok.clone();
    nh.extend(["--known", "x no-hash"]);
    assert_eq!(parse(&args(&nh)), None, "known_no_hash");
    let mut twice = ok.clone();
    twice.extend(["--commit", &cm]);
    assert_eq!(parse(&args(&twice)), None, "a_flag_twice");
    assert!(
        matches!(
            parse(&args(&["undo", "/var/lib/x", "--sha", &h])),
            Some(Ask::Undo { .. })
        ),
        "undo"
    );
    assert_eq!(
        parse(&args(&["undo", "x", "--sha", &h])),
        None,
        "undo_relative_dir"
    );
}

#[test]
fn a_working_word_is_found_after_the_program_name() {
    assert_eq!(
        busy_word("/usr/local/sbin/aib-cloud-host site create x"),
        Some("site")
    );
    assert_eq!(
        busy_word("aib-cloud-host site-op-run 1"),
        Some("site-op-run")
    );
    assert_eq!(busy_word("aib-cloud-host op"), Some("op"));
    assert_eq!(
        busy_word("aib-cloud-host host-swap undo /x"),
        Some("host-swap")
    );
    // a customer's connection and the roster reads do not count; a word must end there
    assert_eq!(busy_word("aib-cloud-host customer s-abc"), None, "customer");
    assert_eq!(busy_word("aib-cloud-host roster sudoers a"), None, "roster");
    assert_eq!(busy_word("aib-cloud-host sites"), None, "sites");
    assert_eq!(busy_word("vim aib-cloud-host.rs"), None, "no_word");
    assert_eq!(
        busy_word("sh -c aib-cloud-host roster x; aib-cloud-host backup y"),
        Some("backup"),
        "second_mention"
    );
}

#[test]
fn a_site_is_the_fourth_word_of_a_ct_line() {
    assert_eq!(site_of_line("ct 1 101 s-abc"), Some("s-abc"));
    assert_eq!(
        site_of_line("ct 1 101 s-abc abc.example waiting"),
        Some("s-abc"),
        "more_words"
    );
    // the lines of a customer's table that are no site: fewer than four words
    for short in [
        "",
        " ",
        "#",
        "# note",
        "ct",
        "ct 1",
        "ct 1 101",
        "name Pro",
        "plan 4",
        "term 2027-01-31",
        "mem 5",
        "cpu 6",
    ] {
        assert_eq!(site_of_line(short), None, "short: {short:?}");
    }
    assert_eq!(site_of_line("ct 1 x s-abc"), None, "ct_not_number");
    assert_eq!(site_of_line("web 1 101 s-abc"), None, "not_ct");
    assert_eq!(site_of_line("ct 1 101 S-abc"), None, "capital");
    assert_eq!(
        site_of_line(&format!("ct 1 101 {}", "a".repeat(41))),
        None,
        "too_long"
    );
    assert_eq!(
        site_of_line(&format!("ct 1 101 {}", "a".repeat(40))),
        Some("a".repeat(40).as_str()),
        "forty"
    );
}

fn rec(kind: Kind, rc: i32, text: &str) -> Rec {
    Rec {
        kind,
        rc,
        text: text.to_owned(),
    }
}

fn whole() -> Snap {
    Snap {
        recs: vec![
            rec(Kind::Check, 0, ""),
            rec(Kind::Entry, 0, "e"),
            rec(Kind::Ssh, 0, "s"),
            rec(Kind::Ssh, 3, ""),
            rec(Kind::Sudoers, 0, "u"),
            rec(Kind::KeyAdd, 2, "refused: days_and_until"),
            rec(Kind::KeyRemove, 2, "refused: bad_args"),
        ],
        text: "x\n".to_owned(),
        err: String::new(),
    }
}

#[test]
fn a_snapshot_is_whole_only_as_r5_judged_it() {
    assert_eq!(not_whole(&whole()), None, "whole");
    let with = |i: usize, r: Rec| {
        let mut s = whole();
        s.recs[i] = r;
        not_whole(&s)
    };
    assert_eq!(
        with(0, rec(Kind::Check, 1, "")),
        Some("a roster does not check")
    );
    assert_eq!(with(1, rec(Kind::Entry, 1, "")), Some("entry-lines unread"));
    assert_eq!(
        with(3, rec(Kind::Ssh, 124, "")),
        Some("a call was cut or did not start"),
        "ssh_cut"
    );
    assert_eq!(
        with(3, rec(Kind::Ssh, 123, "")),
        None,
        "ssh_refused_is_said"
    );
    assert_eq!(
        with(2, rec(Kind::Ssh, 3, "")),
        Some("no site reads with rc 0")
    );
    assert_eq!(with(4, rec(Kind::Sudoers, 1, "")), Some("sudoers unread"));
    assert_eq!(
        with(5, rec(Kind::KeyAdd, 2, "refused: other")),
        Some("no site ssh-key add / remove"),
        "key_add_word"
    );
    assert_eq!(
        with(5, rec(Kind::KeyAdd, 1, "refused: ticket_missing")),
        Some("no site ssh-key add / remove"),
        "key_add_rc"
    );
    assert_eq!(
        with(6, rec(Kind::KeyRemove, 2, "refused: x")),
        Some("no site ssh-key add / remove"),
        "key_remove_word"
    );
    let mut two = whole();
    two.recs.push(rec(Kind::Entry, 0, ""));
    assert_eq!(not_whole(&two), Some("not whole"), "entry_without_check");
}

#[test]
fn the_two_builds_must_say_the_same_bytes() {
    let a = Snap {
        text: "@a\nb\nc\n".to_owned(),
        ..Snap::default()
    };
    assert_eq!(compare(&a, &a.clone()), Ok(()));
    let b = Snap {
        text: "@a\nB\nc\n".to_owned(),
        ..Snap::default()
    };
    assert_eq!(compare(&a, &b), Err(1), "one_line");
    let c = Snap {
        text: "@a\nb\nc\nd\n".to_owned(),
        ..Snap::default()
    };
    assert_eq!(compare(&a, &c), Err(1), "one_more_line");
    let d = Snap {
        text: "@a\nb\nc".to_owned(),
        ..Snap::default()
    };
    assert_eq!(compare(&a, &d), Err(0), "only_the_last_newline");
}

#[test]
fn work_says_what_is_half_done_and_the_plans_lying_about() {
    let t = setup("");
    let p = &t.places;
    let v = "0.2.0-preview.20";
    let none = BTreeSet::new();
    let empty = r#"{"lock":null,"unfinished":{},"opening":[]}"#;
    let l = work_lines(p, empty, v, &none, 1_000_000).unwrap();
    assert_eq!(l, vec!["LOOKED files=0".to_owned()], "nothing");
    // not read whole
    for bad in [
        "{",
        r#"{"unfinished":{},"opening":[]}"#,
        r#"{"lock":null,"unfinished":{"error":"x"},"opening":[]}"#,
        r#"{"lock":"x","unfinished":{},"opening":[]}"#,
    ] {
        assert!(work_lines(p, bad, v, &none, 1).is_err(), "{bad}");
    }
    let busy = r#"{"lock":{"op":"op-1"},"unfinished":{"s-a":[{"op":"op-2","command":"site restore","state":"cut"}]},"opening":[{"site":"s-b","step":3,"at":"x"}]}"#;
    let l = work_lines(p, busy, v, &none, 1).unwrap();
    assert!(l.contains(&"WORK lock id=op-1".to_owned()), "{l:?}");
    assert!(
        l.contains(&"WORK unfinished target=s-a command=site?restore state=cut id=op-2".to_owned()),
        "{l:?}"
    );
    assert!(
        l.contains(&"WORK opening step=3 at=x id=s-b".to_owned()),
        "{l:?}"
    );
    let known: BTreeSet<String> = ["op-1".to_owned()].into();
    let l = work_lines(p, busy, v, &known, 1).unwrap();
    assert!(l.contains(&"KNOWN lock id=op-1".to_owned()), "known: {l:?}");
    // a page operation: young and not taken up = waiting; with a result it is not said
    fs::write(p.page_store.join("ops/op-9"), "x").unwrap();
    let now = mtime(&p.page_store.join("ops/op-9")).unwrap();
    let l = work_lines(p, empty, v, &none, now + 10).unwrap();
    assert!(
        l.contains(&"WORK page-operation waiting id=op-9".to_owned()),
        "{l:?}"
    );
    let l = work_lines(p, empty, v, &none, now + 2000).unwrap();
    assert!(!l.iter().any(|x| x.contains("op-9")), "old: {l:?}");
    fs::write(p.page_results.join("op-9"), "x").unwrap();
    let l = work_lines(p, empty, v, &none, now + 10).unwrap();
    assert!(!l.iter().any(|x| x.contains("op-9")), "result: {l:?}");
    // a plan this version sealed: said; another version's: not; a journal's verified one: USED
    let h1 = "1".repeat(64);
    let h2 = "2".repeat(64);
    fs::write(
        p.plan_dirs[0].join("p1.json"),
        format!(r#"{{"plan":"site.archive","site":"s-a","op":"20261211T101500Z-abcd0001","crate_version":"{v}","plan_sha256":"{h1}"}}"#),
    )
    .unwrap();
    fs::create_dir(p.plan_dirs[0].join("deep")).unwrap();
    fs::write(
        p.plan_dirs[0].join("deep/p2.txt"),
        format!(r#"note "{{\"crate_version\":\"{v}\",\"plan_sha256\":\"{h2}\"}}""#),
    )
    .unwrap();
    fs::write(
        p.plan_dirs[0].join("p3.json"),
        format!(
            r#"{{"crate_version":"0.2.0-preview.19","plan_sha256":"{}"}}"#,
            "3".repeat(64)
        ),
    )
    .unwrap();
    fs::write(
        p.journals.join("j"),
        format!("{{\"state\":\"verified\",\"plan_sha256\":\"{h2}\"}}\n"),
    )
    .unwrap();
    let l = work_lines(p, empty, v, &none, 1).unwrap();
    let w1 = l.iter().find(|x| x.ends_with(&format!("id={h1}"))).unwrap();
    assert!(
        w1.starts_with("WORK plan what=site.archive site=s-a made=2026-12-11T10:15Z file-time="),
        "{w1}"
    );
    let w2 = l.iter().find(|x| x.ends_with(&format!("id={h2}"))).unwrap();
    assert!(w2.starts_with("USED plan "), "escaped_and_used: {w2}");
    assert!(
        !l.iter().any(|x| x.contains(&"3".repeat(64))),
        "other_version"
    );
    assert_eq!(l.last().unwrap(), "LOOKED files=3", "{l:?}");
    // a link is not followed
    std::os::unix::fs::symlink(p.plan_dirs[0].join("p1.json"), p.plan_dirs[0].join("ln")).unwrap();
    let l2 = work_lines(p, empty, v, &none, 1).unwrap();
    assert_eq!(l2.last().unwrap(), "LOOKED files=3", "link_not_read");
}

#[test]
fn the_sites_are_read_out_of_a_whole_customers_table() {
    let t = setup("");
    fs::write(
        t.places.customers.join("y.list"),
        "plan 4\nct 9 109 s-abc abc.example\nct 8 108 s-zed zed.example\n",
    )
    .unwrap();
    fs::write(
        t.places.customers.join("z.txt"),
        "ct 7 107 s-not not.example\n",
    )
    .unwrap();
    assert_eq!(sites(&t.places), ["s-abc", "s-new", "s-zed"]);
}

#[test]
fn check_reads_only_and_says_the_builds_agree() {
    let t = setup("");
    let w = want(&t);
    let mut s = sys();
    let rc = run(&t.places, &mut s, &w, None);
    assert_eq!(rc, 0, "{:?}", s.lines);
    assert!(said(&s, "CHECK-OK"), "{:?}", s.lines);
    assert!(!t.places.keep_root().exists(), "no kept dir");
    assert!(!t.places.stopped_dir.exists(), "no list made");
    assert!(!t.root.join("sd/unit").exists(), "no timer");
    assert_eq!(sha(&t.places.hc), w.old_sha, "host program unchanged");
}

#[test]
fn apply_swaps_keeps_the_old_one_and_cancels_the_timer() {
    let t = setup("");
    let w = want(&t);
    let old = fs::read(&t.places.hc).unwrap();
    let mut s = sys();
    let rc = run(&t.places, &mut s, &w, Some(5));
    assert_eq!(rc, 0, "reason: swap_ok_rc {:?}", s.lines);
    assert!(said(&s, "SWAP-OK"), "{:?}", s.lines);
    assert_eq!(sha(&t.places.hc), w.new_sha, "new in place");
    assert_eq!(
        fs::read(t.places.with_suffix(".prev")).ok(),
        Some(old.clone()),
        "prev"
    );
    assert_eq!(
        own(&t.places.hc).unwrap(),
        want_own(&t.places, 0o755),
        "owner_mode"
    );
    let bk = kept_dir(&t);
    assert_eq!(
        fs::read(bk.join("aib-cloud-host")).unwrap(),
        old,
        "kept old"
    );
    assert_eq!(sha(&bk.join("new/aib-cloud-host")), w.new_sha, "kept new");
    assert!(bk.join("CANCELLED").exists(), "cancelled");
    assert!(t.root.join("sd/stopped").exists(), "timer stopped");
    let armed = fs::read_to_string(t.root.join("sd/args")).unwrap();
    let want_args = format!(
        "--quiet\n--unit=ez2-sheet-hostswap-undo-{st}\n--on-active=5m\n--property=Type=oneshot\n--\n{nb}\nhost-swap\nundo\n{bk}\n--sha\n{sha}\n",
        st = bk.file_name().unwrap().to_string_lossy(),
        nb = bk.join("new/aib-cloud-host").display(),
        bk = bk.display(),
        sha = w.new_sha
    );
    assert_eq!(armed, want_args, "timer_argv");
    assert_eq!(
        fs::read(t.places.stopped_list()).unwrap(),
        STOPPED_HEAD.as_bytes(),
        "list made"
    );
    assert!(said(&s, "B1b made"), "{:?}", s.lines);
    // pressed again: it is there
    let mut s2 = sys();
    assert_eq!(run(&t.places, &mut s2, &w, Some(5)), 0, "pressed_again_rc");
    assert!(said(&s2, "ALREADY-THERE"), "{:?}", s2.lines);
}

#[test]
fn a_list_already_there_is_not_written_over() {
    let t = setup("");
    fs::create_dir(&t.places.stopped_dir).unwrap();
    fs::write(t.places.stopped_list(), "ez2-stopped-v1\ns-abc 1\n").unwrap();
    let mut s = sys();
    assert_eq!(
        run(&t.places, &mut s, &want(&t), Some(5)),
        0,
        "{:?}",
        s.lines
    );
    assert_eq!(
        fs::read_to_string(t.places.stopped_list()).unwrap(),
        "ez2-stopped-v1\ns-abc 1\n",
        "kept"
    );
    assert!(!said(&s, "B1b made"), "{:?}", s.lines);
}

#[test]
fn a_list_others_may_write_stops_before_any_change() {
    let t = setup("");
    fs::create_dir(&t.places.stopped_dir).unwrap();
    fs::write(t.places.stopped_list(), STOPPED_HEAD).unwrap();
    fs::set_permissions(t.places.stopped_list(), fs::Permissions::from_mode(0o666)).unwrap();
    let mut s = sys();
    assert_eq!(
        run(&t.places, &mut s, &want(&t), Some(5)),
        10,
        "reason: list_writable_rc {:?}",
        s.lines
    );
    assert!(
        said(&s, "STOPPED-BEFORE-CHANGE ")
            && s.lines.iter().any(|l| l.contains("others may write it")),
        "{:?}",
        s.lines
    );
}

#[test]
fn a_new_build_that_says_otherwise_stops_before_the_timer() {
    let t =
        setup(r#"[ "$1 $2" = "roster sudoers" ] && { echo "rule one"; echo "rule 2"; exit 0; }"#);
    let w = want(&t);
    let mut s = sys();
    assert_eq!(
        run(&t.places, &mut s, &w, Some(5)),
        10,
        "reason: b2_compare_rc {:?}",
        s.lines
    );
    assert!(said(&s, "B2 lines that differ: 1"), "{:?}", s.lines);
    assert!(!t.root.join("sd/unit").exists(), "never armed");
    assert_eq!(sha(&t.places.hc), w.old_sha, "unchanged");
    // check says the same, reading only
    let mut c = sys();
    assert_eq!(run(&t.places, &mut c, &w, None), 10, "{:?}", c.lines);
    assert!(said(&c, "B2 lines that differ: 1"), "check: {:?}", c.lines);
}

#[test]
fn a_build_that_says_otherwise_once_in_place_is_put_back() {
    let t = setup("");
    let hc = t.places.hc.display().to_string();
    // the new build answers differently only when it runs from the host program's place
    sh(
        &t.places.self_exe,
        &build(
            "new",
            &format!(
                r#"[ "$0" = "{hc}" ] && [ "$1 $2" = "roster entry-lines" ] && {{ echo other; exit 0; }}"#
            ),
        ),
    );
    let w = want(&t);
    let mut s = sys();
    let rc = run(&t.places, &mut s, &w, Some(5));
    assert_ne!(rc, 0, "reason: b6_compare_swapped_anyway {:?}", s.lines);
    assert_ne!(rc, 60, "reason: rollback_read_back_failed {:?}", s.lines);
    assert_eq!(rc, 50, "reason: rolled_back_rc {:?}", s.lines);
    assert!(
        said(
            &s,
            "ROLLING-BACK because: the new build in place does not say the same"
        ),
        "{:?}",
        s.lines
    );
    assert!(said(&s, "ROLLED-BACK"), "{:?}", s.lines);
    assert_eq!(sha(&t.places.hc), w.old_sha, "old back");
    assert_eq!(
        own(&t.places.hc).unwrap(),
        want_own(&t.places, 0o755),
        "owner_mode_back"
    );
    let bk = kept_dir(&t);
    assert!(bk.join("CANCELLED").exists(), "cancelled");
    assert!(t.root.join("sd/stopped").exists(), "timer stopped");
}

#[test]
fn the_timer_firing_before_b7_puts_the_old_one_back() {
    let t = setup("");
    let hc = t.places.hc.display().to_string();
    let keep = t.places.keep_root().display().to_string();
    // the read-back in place stands for the undo timer that fired meanwhile
    sh(
        &t.places.self_exe,
        &build(
            "new",
            &format!(
                r#"[ "$0" = "{hc}" ] && [ "$1 $2" = "roster sudoers" ] && for d in {keep}/*; do echo fired > "$d/AUTO-UNDO.log"; done"#
            ),
        ),
    );
    let w = want(&t);
    let mut s = sys();
    assert_eq!(
        run(&t.places, &mut s, &w, Some(5)),
        50,
        "reason: b7_saw_timer_rc {:?}",
        s.lines
    );
    assert!(
        said(&s, "ROLLING-BACK because: the undo timer fired before B7"),
        "{:?}",
        s.lines
    );
    assert_eq!(sha(&t.places.hc), w.old_sha, "old back");
}

#[test]
fn the_time_budget_is_kept_before_b7() {
    let t = setup("");
    // each pause adds to the clock: a host lock that goes away only after the budget
    let w = want(&t);
    let mut s = TestSys {
        clock: 0,
        lines: Vec::new(),
    };
    // a 3 minute undo leaves 60 s; the snapshots take no time here, so the clock is moved by
    // the lock wait in B7: hold the folder's lock from outside for a while
    let rc = {
        struct Slow(TestSys);
        impl Sys for Slow {
            fn run_once(&mut self, argv: &[String], time: Duration) -> Ran {
                if argv.get(1).map(String::as_str) == Some("roster") {
                    self.0.clock += 20;
                }
                self.0.run_once(argv, time)
            }
            fn pause(&mut self, secs: u64) {
                self.0.pause(secs);
            }
            fn now(&self) -> u64 {
                self.0.now()
            }
            fn elapsed(&self) -> u64 {
                self.0.elapsed()
            }
            fn is_root(&self) -> bool {
                true
            }
            fn say(&mut self, line: &str) {
                self.0.say(line);
            }
        }
        let mut slow = Slow(std::mem::replace(&mut s, sys()));
        let rc = run(&t.places, &mut slow, &w, Some(3));
        s = slow.0;
        rc
    };
    assert_eq!(rc, 50, "reason: b7_budget_rc {:?}", s.lines);
    assert!(
        said(&s, "ROLLING-BACK because: time budget before B7"),
        "{:?}",
        s.lines
    );
    assert_eq!(sha(&t.places.hc), w.old_sha, "old back");
}

#[test]
fn b0_stops_on_what_r5_stopped_on() {
    // the host program is neither build
    let t = setup("");
    let mut w = want(&t);
    w.old_sha = "e".repeat(64);
    let mut s = sys();
    assert_eq!(run(&t.places, &mut s, &w, Some(5)), 10, "neither_rc");
    assert!(
        s.lines
            .iter()
            .any(|l| l.contains("neither OLDSHA nor NEWSHA")),
        "{:?}",
        s.lines
    );
    // this binary is not --new-sha
    let t = setup("");
    let mut w = want(&t);
    w.new_sha = "e".repeat(64);
    let mut s = sys();
    assert_eq!(run(&t.places, &mut s, &w, Some(5)), 10, "new_sha_rc");
    assert!(
        said(&s, "STOPPED-BEFORE-CHANGE this binary is not --new-sha"),
        "{:?}",
        s.lines
    );
    // another commit
    let t = setup("");
    let mut w = want(&t);
    w.commit = "f".repeat(40);
    let mut s = sys();
    assert_eq!(run(&t.places, &mut s, &w, Some(5)), 10, "other_commit_rc");
    assert!(
        s.lines.iter().any(|l| l.contains("not commit")),
        "{:?}",
        s.lines
    );
    // the host lock is held: waited 30 s, then stopped
    let t = setup("");
    fs::write(&t.places.host_lock, "op=x pid=1").unwrap();
    let mut s = sys();
    assert_eq!(
        run(&t.places, &mut s, &want(&t), Some(5)),
        10,
        "host_lock_rc"
    );
    assert!(said(&s, "BUSY host.lock held: op=x pid=1"), "{:?}", s.lines);
    assert!(s.clock >= 30, "waited");
    // somebody runs the host program with a working word
    let t = setup("");
    fs::create_dir(t.places.proc_root.join("4242")).unwrap();
    fs::write(
        t.places.proc_root.join("4242/cmdline"),
        "/usr/local/sbin/aib-cloud-host\0backup\0run\0",
    )
    .unwrap();
    let mut s = sys();
    assert_eq!(run(&t.places, &mut s, &want(&t), Some(5)), 10, "at_work_rc");
    assert!(
        said(&s, "BUSY aib-cloud-host is at work: backup"),
        "{:?}",
        s.lines
    );
    // an undo of an earlier sheet still waits
    let t = setup("");
    fs::write(
        t.root.join("sd/old"),
        "ez2-sheet-pv20swap-undo-1.timer loaded active waiting x\nez2-sheet-a-undo-2.service loaded inactive dead x\n",
    )
    .unwrap();
    let mut s = sys();
    assert_eq!(
        run(&t.places, &mut s, &want(&t), Some(5)),
        10,
        "old_undo_rc"
    );
    assert!(
        said(&s, "OLD-UNDO ez2-sheet-pv20swap-undo-1.timer active"),
        "{:?}",
        s.lines
    );
    assert!(
        !said(&s, "OLD-UNDO ez2-sheet-a-undo-2"),
        "inactive_left: {:?}",
        s.lines
    );
    // a mode other than 755
    let t = setup("");
    fs::set_permissions(&t.places.hc, fs::Permissions::from_mode(0o775)).unwrap();
    let mut s = sys();
    assert_eq!(
        run(&t.places, &mut s, &want(&t), Some(5)),
        10,
        "mode_775_rc"
    );
    assert!(
        s.lines
            .iter()
            .any(|l| l.contains("owner / mode of the host binary")),
        "{:?}",
        s.lines
    );
    // a plan lying about
    let t = setup("");
    fs::write(
        t.places.plan_dirs[0].join("p.json"),
        format!(
            r#"{{"crate_version":"0.2.0-preview.20","plan_sha256":"{}"}}"#,
            "1".repeat(64)
        ),
    )
    .unwrap();
    let mut s = sys();
    assert_eq!(
        run(&t.places, &mut s, &want(&t), Some(5)),
        10,
        "plan_lying_about_rc"
    );
    assert!(said(&s, "WORK plan "), "{:?}", s.lines);
    let mut w = want(&t);
    w.known.insert("1".repeat(64));
    let mut s = sys();
    assert_eq!(
        run(&t.places, &mut s, &w, Some(5)),
        0,
        "known: {:?}",
        s.lines
    );
}

#[test]
fn a_timer_that_cannot_be_armed_changes_nothing() {
    let t = setup("");
    fs::write(t.root.join("sd/arm-fails"), "").unwrap();
    let w = want(&t);
    let mut s = sys();
    assert_eq!(run(&t.places, &mut s, &w, Some(5)), 10, "arm_fails_rc");
    assert!(
        said(&s, "STOPPED-BEFORE-CHANGE could not arm the undo timer"),
        "{:?}",
        s.lines
    );
    assert_eq!(sha(&t.places.hc), w.old_sha);
}

#[test]
fn undo_puts_back_only_over_what_the_swap_placed() {
    let t = setup("");
    let bk = t.root.join("var/lib/k");
    fs::create_dir_all(bk.join("new")).unwrap();
    let old = fs::read(&t.places.hc).unwrap();
    fs::copy(&t.places.hc, bk.join("aib-cloud-host")).unwrap();
    fs::copy(&t.places.self_exe, bk.join("new/aib-cloud-host")).unwrap();
    // the old one is there: nothing to do
    assert_eq!(undo_held(&t.places, &bk, 1), 0, "old_there");
    // the new one is there: the old one goes back
    fs::copy(&t.places.self_exe, &t.places.hc).unwrap();
    assert_eq!(undo_held(&t.places, &bk, 1), 0, "new_there");
    assert_eq!(fs::read(&t.places.hc).unwrap(), old, "put_back");
    // none is there: the old one goes back
    fs::remove_file(&t.places.hc).unwrap();
    assert_eq!(undo_held(&t.places, &bk, 1), 0, "none_there");
    assert_eq!(fs::read(&t.places.hc).unwrap(), old, "put_back_none");
    // another program: left as it is
    fs::write(&t.places.hc, "#!/bin/sh\n# third\n").unwrap();
    assert_eq!(undo_held(&t.places, &bk, 1), 3, "other");
    assert_eq!(
        fs::read_to_string(&t.places.hc).unwrap(),
        "#!/bin/sh\n# third\n"
    );
    let log = fs::read_to_string(bk.join("AUTO-UNDO.log")).unwrap();
    assert_eq!(log.lines().count(), 4, "{log}");
    assert!(
        log.lines()
            .all(|l| l.starts_with("1970-01-01T00:00:01Z undo rc=")),
        "{log}"
    );
}

#[test]
fn a_keep_dir_others_may_write_stops_before_the_timer() {
    let t = setup("");
    fs::create_dir_all(t.places.keep_root()).unwrap();
    fs::set_permissions(t.places.keep_root(), fs::Permissions::from_mode(0o777)).unwrap();
    let w = want(&t);
    let mut s = sys();
    assert_eq!(
        run(&t.places, &mut s, &w, Some(5)),
        10,
        "reason: keep_dir_rc {:?}",
        s.lines
    );
    assert!(
        said(
            &s,
            "STOPPED-BEFORE-CHANGE the keep dir is not a folder only root may write in"
        ),
        "{:?}",
        s.lines
    );
    assert!(!t.root.join("sd/unit").exists(), "never armed");
    assert_eq!(sha(&t.places.hc), w.old_sha, "unchanged");
}

#[test]
fn the_build_info_is_read_word_by_word() {
    let v = "0.2.0-preview.20";
    let ok = build_info();
    assert!(build_info_names(&ok, v, COMMIT), "reason: clean");
    let dirty = ok.replace("dirty=0;", "dirty=1;");
    assert!(!build_info_names(&dirty, v, COMMIT), "reason: dirty_1");
    assert!(
        !build_info_names(&ok, v, &"f".repeat(40)),
        "reason: other_commit"
    );
    assert!(
        !build_info_names(&ok, "0.2.0", COMMIT),
        "reason: other_version"
    );
    let more = ok.replace(" dirty=0;", " extra=1 dirty=0;");
    assert!(!build_info_names(&more, v, COMMIT), "reason: a_word_more");
}

#[test]
fn this_module_writes_no_build_info_mark() {
    // aib-release reads every copy of the mark in the built file; one that does not read whole
    // makes it refuse the file (77ccfbf893: a format string here left `version=?? commit=??`)
    let src = include_str!("../hostswap.rs");
    let bad: Vec<&str> = src
        .lines()
        .filter(|l| !l.trim_start().starts_with("//") && l.contains("aib-build-info"))
        .collect();
    assert!(bad.is_empty(), "reason: mark_in_code {bad:?}");
}
