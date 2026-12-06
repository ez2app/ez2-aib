// SPDX-License-Identifier: Apache-2.0
//! The verification table of HOOK-sheet-snippet-guard-fc7f9-1206-r1 (36 rows + the two "seat cannot be
//! told" rows, c2f0b r1: all must hold before Andy is asked to install it), plus everyday commands
//! that name a sheet and must still pass.

use aib_seathook::sheetguard::{
    config_tries_guard, guard_args, judge, seat_in_scope, seat_of_session, Guard,
};
use std::io::Write;
use std::process::{Command, Stdio};

fn rule(cmd: &str) -> &'static str {
    match judge(cmd) {
        Guard::Pass => "pass",
        Guard::Block { rule, .. } => rule,
    }
}

const S: &str = "/private/tmp/claude-501/s/x/scratchpad";

#[test]
fn table_rows_1_to_4_ssh_like_is_g_ssh() {
    assert_eq!(rule("sed -n 1,9p SIGN-x.sh | ssh h bash"), "G-SSH");
    assert_eq!(rule("cat SIGN-x.sh | ssh h"), "G-SSH");
    assert_eq!(rule("scp SIGN-x.sh h:"), "G-SSH");
    assert_eq!(rule("rsync SIGN-x.sh h:/tmp/"), "G-SSH");
}

#[test]
fn table_rows_5_to_27_are_g_wl() {
    let rows = [
        "bash SIGN-x.sh",
        "/bin/bash SIGN-x.sh",
        "sh SIGN-x.sh",
        "bash -x SIGN-x.sh",
        "bash -eu SIGN-x.sh",
        "env -i bash SIGN-x.sh",
        "timeout 60 bash SIGN-x.sh",
        "nohup bash SIGN-x.sh",
        "command bash SIGN-x.sh",
        "echo SIGN-x.sh | xargs bash",
        "bash -c \"$(sed -n 1,9p SIGN-x.sh)\"",
        "bash <<< \"$(sed -n 1,9p SIGN-x.sh)\"",
        "sh -s < SIGN-x.sh",
        "bash <(sed -n 1,9p SIGN-x.sh)",
        "source SIGN-x.sh",
        ". SIGN-x.sh",
        "sed -n 1,9p SIGN-x.sh | bash",
        "awk 'NR<9' SIGN-x.sh",
        "python3 -c \"open('SIGN-x.sh')\"",
        "perl -ne 'print' SIGN-x.sh",
        "sed -n 1,9p SIGN-x.sh > /tmp/h.sh",
        &format!("bash {S}/sheetcut/h.sh"),
        "sed -i 's/a/b/' SIGN-x.sh",
    ];
    for (n, r) in rows.iter().enumerate() {
        assert_eq!(rule(r), "G-WL", "row {} should be G-WL: {r}", n + 5);
    }
}

#[test]
fn table_rows_28_to_36_pass() {
    let rows = [
        "bash -n SIGN-x.sh",
        &format!("bash -n {S}/sheetcut/h.sh"),
        "~/.ez2-aib/bin/aib-signlint check SIGN-x.sh",
        "grep -n ssh SIGN-x.sh",
        "diff -u SIGN-a.sh SIGN-b.sh > DIFF-a-b.diff",
        "cp SIGN-x.sh WALKCOPY-x/copy/",
        &format!("sed -n 40,80p SIGN-x.sh > {S}/sheetcut/h.sh"),
        "shasum -a 256 SIGN-x.sh | cut -c1-16",
        "ls -t | grep SIGN-",
    ];
    for (n, r) in rows.iter().enumerate() {
        assert_eq!(rule(r), "pass", "row {} should pass: {r}", n + 28);
    }
}

#[test]
fn seat_that_cannot_be_told_is_judged() {
    let g = guard_args(&["--seats".into(), "fc7f9,c2f0b".into()]);
    assert!(seat_in_scope(&g, None));
    assert_eq!(seat_of_session("not-a-uuid-xyz"), None);
    // + row 5 ⇒ blocked; + ls ⇒ passes
    assert_eq!(rule("bash SIGN-x.sh"), "G-WL");
    assert_eq!(rule("ls"), "pass");
}

#[test]
fn seats_and_modes_come_only_from_the_hook_arguments() {
    assert_eq!(
        seat_of_session("2b8e7bf7-aefc-46b7-9a53-4977388fc7f9").as_deref(),
        Some("fc7f9")
    );
    let g = guard_args(&["--seats".into(), "fc7f9,c2f0b".into()]);
    assert!(seat_in_scope(&g, Some("fc7f9")));
    assert!(!seat_in_scope(&g, Some("ebab8")));
    assert!(!g.warn);
    let all = guard_args(&[]);
    assert!(seat_in_scope(&all, Some("ebab8")));
    assert!(!all.warn);
    assert!(guard_args(&["--warn".into()]).warn);
    assert!(!guard_args(&["--off".into()]).warn); // there is no off switch; unknown words change nothing
    assert!(config_tries_guard("sheetguard = \"off\"\n"));
    assert!(config_tries_guard("  sheetguard_seats = 'ebab8'"));
    assert!(!config_tries_guard(
        "pre_push = \"block\"\n# sheetguard = off\n"
    ));
}

#[test]
fn session_ids_not_shaped_like_an_aib_uuid_tell_no_seat() {
    // c2f0b N1: the seat code rests on AIB naming a seat by the last 5 hex of its session uuid
    for s in [
        "",
        "fc7f9",
        "abc",
        "2b8e7bf7-aefc-46b7-9a53-4977388zzzzz",
        "2b8e7bf7aefc46b79a534977388fc7f9",
        "x2b8e7bf7-aefc-46b7-9a53-4977388fc7f9",
        "session-for-fc7f9",
    ] {
        assert_eq!(seat_of_session(s), None, "{s:?}");
    }
}

#[test]
fn heredoc_bodies_given_to_a_shell_ssh_or_interpreter_count() {
    // c2f0b dbf9afedd4 M1
    let rows = [
        ("bash <<'EOF'\nbash SIGN-x.sh\nEOF", "G-WL"),
        ("python3 - <<EOF\nopen('SIGN-x.sh').read()\nEOF", "G-WL"),
        ("ssh h bash -s <<'EOF'\nsed -n 1p SIGN-x.sh\nEOF", "G-SSH"),
        (
            "cat > notes.md <<'EOF'\nrun SIGN-x.sh with bash SIGN-x.sh\nEOF",
            "pass",
        ),
        // a shell body is split: an allowed piece inside still passes, a bad one is caught
        ("bash <<'EOF'\nbash -n SIGN-x.sh\nEOF", "G-WL"), // bash reading stdin is itself not bash -n <file>
        ("sh -s <<-EOF\n\tsource SIGN-x.sh\n\tEOF", "G-WL"),
        ("perl <<'EOF'\nsystem('bash SIGN-x.sh')\nEOF", "G-WL"),
        ("tee x.md <<'EOF' >/dev/null\nSIGN-x.sh\nEOF", "pass"),
        // a program that is neither a data program nor a runner: its body still counts (M1)
        ("jq . <<'EOF'\n\"SIGN-x.sh\"\nEOF", "G-WL"),
    ];
    for (r, want) in rows {
        assert_eq!(rule(r), want, "{r}");
    }
}

#[test]
fn a_body_given_to_cat_still_counts_when_a_runner_is_down_the_pipe() {
    // c2f0b 9b2fe26fea M1′
    let rows = [
        ("cat <<'EOF' | bash\nbash SIGN-x.sh\nEOF", "G-WL"),
        ("tee >(bash) <<'EOF'\nbash SIGN-x.sh\nEOF", "G-WL"),
        (
            "cat <<'EOF' | ssh h bash -s\nsed -n 1p SIGN-x.sh\nEOF",
            "G-SSH",
        ),
        ("cat <<'EOF' | grep -c x\nSIGN-x.sh\nEOF", "pass"),
    ];
    for (r, want) in rows {
        assert_eq!(rule(r), want, "{r}");
    }
}

#[test]
fn sign_counts_only_at_the_start_of_a_word() {
    // f163c r3 L1 / c2f0b: DESIGN- names no sheet; ./ / " ' = $( in front still count
    assert_eq!(rule("bash DESIGN-notes.md"), "pass");
    assert_eq!(rule("python3 tools/RESIGN-x.py"), "pass");
    let rows = [
        "bash ./SIGN-x.sh",
        "bash /tmp/SIGN-x.sh",
        "bash \"SIGN-x.sh\"",
        "bash 'SIGN-x.sh'",
        "F=SIGN-x.sh; bash $F",
        "bash $(echo SIGN-x.sh)",
    ];
    for r in rows {
        assert_eq!(rule(r), "G-WL", "{r}");
    }
}

#[test]
fn aib_consent_only_ask_status_and_tail() {
    // c2f0b r4 L1 (N after f163c's check): install / uninstall / stop / ask-stop / run-once stay out
    assert_eq!(rule("aib consent ask --strong -- bash SIGN-x.sh"), "pass");
    assert_eq!(rule("aib consent status SIGN-x.sh"), "pass");
    assert_eq!(rule("aib consent tail SIGN-x.sh"), "pass");
    for sub in ["install", "uninstall", "stop", "ask-stop", "run-once"] {
        assert_eq!(
            rule(&format!("aib consent {sub} SIGN-x.sh")),
            "G-WL",
            "{sub}"
        );
    }
    assert_eq!(rule("od -c SIGN-x.sh | head"), "pass");
}

#[test]
fn everyday_commands_that_name_a_sheet_still_pass() {
    let rows = [
        // a dm that names sheets, with hashes worked out inside it
        "aib dm 68e1/ebab8 \"fc7f9 r0: SIGN-a.sh $(shasum -a 256 SIGN-a.sh | cut -c1-16)\"",
        // a heredoc body is data: naming a sheet there names nothing
        "cat > ~/.ez2-aib/pending/RETRO.md <<'EOF'\nsee SIGN-a.sh and bash SIGN-b.sh\nEOF",
        // renaming old sheets to -VOID in a loop
        "for f in SIGN-a-r1.sh SIGN-a-r2.sh; do mv -n \"$f\" \"${f%.sh}-VOID.sh\"; done",
        "chmod 444 SIGN-a.sh SIGN-b.sh",
        "grep -c '^[-+]' DIFF-x.diff; ls | grep -E '^SIGN-' | head",
        "echo \"SIGN-a.sh -> SIGN-a-VOID.sh\" >> VOID-MAP.txt",
        // cutting the host part for bash -n, with shell values as line numbers
        &format!("s=$(grep -nF \"<<'REMOTE'\" SIGN-a.sh | cut -d: -f1); sed -n \"$((s+1)),${{e}}p\" SIGN-a.sh > {S}/sheetcut/h.sh; bash -n {S}/sheetcut/h.sh"),
        "node --check /tmp/sheetcut/x.js",
        "[ -f SIGN-a.sh ] && echo ok",
        "git status; date",
        // ebab8 sends a sheet for Andy's Touch ID (Andy 12-06 item 7: every seat that handles sheets)
        "aib consent ask --strong --summary \"x\" -- bash /Users/a/.ez2-aib/pending/SIGN-eu02-x-r1.sh",
        // the walk shell as its usage writes it, and through bash
        "~/.ez2-aib/pending/walk-run-6770f-1205.sh --shim WALKCOPY-x/shim --copy WALKCOPY-x/copy/SIGN-x.sh --out /tmp/o.txt",
        "bash ~/.ez2-aib/pending/walk-run-6770f-1205-r4.sh --check-only --copy WALKCOPY-x/copy/SIGN-x.sh",
    ];
    for r in rows {
        assert_eq!(rule(r), "pass", "should pass: {r}");
    }
}

#[test]
fn more_ways_round_that_are_still_caught() {
    let rows = [
        ("cd /x && bash ./SIGN-x.sh", "G-WL"),
        ("x=$(bash SIGN-x.sh)", "G-WL"),
        ("echo `bash SIGN-x.sh`", "G-WL"),
        ("bash -n SIGN-x.sh; bash SIGN-x.sh", "G-WL"),
        ("cat SIGN-x.sh | bash -n", "G-WL"),
        ("bash -n < SIGN-x.sh", "G-WL"),
        ("sudo -u root bash SIGN-x.sh", "G-WL"),
        ("eval \"$(cat SIGN-x.sh)\"", "G-WL"),
        ("node -e 1 SIGN-x.sh", "G-WL"),
        ("sed -n '1,9p;w /tmp/x' SIGN-x.sh", "G-WL"),
        ("timeout 15 ssh h true # SIGN-x", "pass"), // a comment names nothing
        ("timeout 15 ssh h < SIGN-x.sh", "G-SSH"),
        ("echo 'unclosed SIGN-x.sh", "G-WL parse"),
        ("rm -f SIGN-x.sh", "G-WL"),
        ("cp SIGN-x.sh /tmp/", "G-WL"),
        ("printf x > SIGN-x.sh", "G-WL"),
        ("walk-run-6770f-1205.sh --shim s SIGN-x.sh", "G-WL"), // the walk shell without --copy / --check-only
        ("aib run SIGN-x.sh", "G-WL"),
    ];
    for (r, want) in rows {
        assert_eq!(rule(r), want, "{r}");
    }
}

fn run_hook(json: &str, home: &std::path::Path) -> (i32, String) {
    run_hook_with(json, home, &[])
}

fn run_hook_with(json: &str, home: &std::path::Path, extra: &[&str]) -> (i32, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_aib-seathook"))
        .arg("sheetguard")
        .args(extra)
        .env("AIB_SEATHOOK_HOME", home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(json.as_bytes())
        .expect("write");
    let out = child.wait_with_output().expect("wait");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn the_binary_blocks_with_exit_2_and_logs_one_line() {
    let home = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(home.path().join("pending")).expect("mkdir");
    let block = r#"{"tool_name":"Bash","session_id":"2b8e7bf7-aefc-46b7-9a53-4977388fc7f9","tool_input":{"command":"bash SIGN-x.sh"}}"#;
    let (rc, err) = run_hook(block, home.path());
    assert_eq!(rc, 2);
    assert!(err.contains("sheetguard G-WL"), "{err}");
    let log = std::fs::read_to_string(home.path().join("pending/HOOKLOG-sheetguard-fc7f9.log"))
        .expect("log");
    assert_eq!(log.lines().count(), 1);
    assert!(log.contains(" fc7f9 G-WL block | bash SIGN-x.sh"), "{log}");

    let pass = r#"{"tool_name":"Bash","session_id":"2b8e7bf7-aefc-46b7-9a53-4977388fc7f9","tool_input":{"command":"bash -n SIGN-x.sh"}}"#;
    assert_eq!(run_hook(pass, home.path()).0, 0);
    let other_tool = r#"{"tool_name":"Read","tool_input":{"file_path":"SIGN-x.sh"}}"#;
    assert_eq!(run_hook(other_tool, home.path()).0, 0);
    assert_eq!(run_hook("not json", home.path()).0, 0);

    // M2: the config file has no say — sheetguard keys there are ignored with a warning, still blocked
    std::fs::write(
        home.path().join("seathook.toml"),
        "sheetguard = \"off\"\nsheetguard_seats = \"c2f0b\"\n",
    )
    .expect("cfg");
    let (rc, err) = run_hook(block, home.path());
    assert_eq!(rc, 2);
    assert!(err.contains("they are ignored"), "{err}");
    // the hook line's own arguments: a seat list without this seat ⇒ not judged; --warn ⇒ exit 0, logged
    assert_eq!(
        run_hook_with(block, home.path(), &["--seats", "c2f0b"]).0,
        0
    );
    assert_eq!(run_hook_with(block, home.path(), &["--warn"]).0, 0);
    let log = std::fs::read_to_string(home.path().join("pending/HOOKLOG-sheetguard-fc7f9.log"))
        .expect("log");
    assert_eq!(log.lines().count(), 3);
    assert!(log.lines().nth(2).is_some_and(|l| l.contains(" warn | ")));
}

#[test]
fn help_is_rc_0_without_reading_input_and_an_unwritable_log_is_said() {
    let home = tempfile::tempdir().expect("tempdir");
    // --help: rc 0 even with nothing on standard input (the install check, PATCH P0)
    let (rc, _) = run_hook_with("", home.path(), &["--help"]);
    assert_eq!(rc, 0);
    // no pending folder ⇒ the log cannot be written: said on standard error, and still blocked (c2f0b N3 → L)
    let block = r#"{"tool_name":"Bash","session_id":"2b8e7bf7-aefc-46b7-9a53-4977388fc7f9","tool_input":{"command":"bash SIGN-x.sh"}}"#;
    let (rc, err) = run_hook(block, home.path());
    assert_eq!(rc, 2);
    assert!(err.contains("could not write"), "{err}");
    assert!(err.contains("sheetguard G-WL"), "{err}");
}
