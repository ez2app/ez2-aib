// SPDX-License-Identifier: Apache-2.0
//! Each rule: the shape it is for is found (yes), and the fixed shape is not. The scripts
//! are made up after the night of 11-11 (DEV 4.6 r2 §10); no host names or addresses.

use aib_signlint::{lint, rehearsal, split_acked, State};
use std::collections::BTreeSet;

/// A script with the rehearsal line: body line n is file line n + 2.
fn script(body: &str) -> String {
    format!("#!/bin/bash\n# 可丟環境: ct-900 收據: receipts/r1.json\n{body}")
}

fn found(text: &str, name: &str) -> Vec<(&'static str, usize)> {
    lint(text, name).iter().map(|f| (f.rule, f.line)).collect()
}

fn of(text: &str, rule: &str) -> Vec<usize> {
    lint(text, "SIGN-test.sh")
        .iter()
        .filter(|f| f.rule == rule)
        .map(|f| f.line)
        .collect()
}

#[test]
fn a_careful_script_has_nothing_to_say() {
    let t = script(
        r#"set -uo pipefail
SSHO=(-o ConnectTimeout=20 -o BatchMode=yes)
H() { ssh "${SSHO[@]}" host-a "$@"; }
die() { echo "STOP: $*"; exit "${2:-1}"; }
TS=$(date -u +%Y%m%d-%H%M%S) && [ ${#TS} -eq 15 ] || die "no timestamp" 9
BAK=/root/bak-$TS
H 'true' || die "host unreachable" 10
H "mkdir -m 700 $BAK" || die "cannot make the backup dir" 10
H "BAK=$BAK bash -s" <<'EOS' || die "not changed" 20
set -euo pipefail
A=/usr/local/sbin/tool
[ -s "$BAK/x" ] || { echo "no source"; exit 1; }
cp -a $A $BAK/tool.old
cmp -s $A $BAK/tool.old
echo "a | grep -q b; x || true"
EOS
echo "done # not a comment | head"
"#,
    );
    assert_eq!(found(&t, "SIGN-test.sh"), vec![]);
}

#[test]
fn s1_pipefail_with_an_early_stop() {
    let t = script(
        "set -euo pipefail\n\
         systemctl list-units | grep -q nginx || exit 1\n\
         journalctl -u app | head -5 > /tmp/tail || exit 1\n\
         echo \"$X\" | grep -q on || exit 1\n\
         systemctl list-units | grep -c nginx > /tmp/n || exit 1\n",
    );
    assert_eq!(of(&t, "S1"), vec![4, 5]);
    // without pipefail the same lines are fine
    let t = script("set -e\nsystemctl list-units | grep -q nginx || exit 1\n");
    assert_eq!(of(&t, "S1"), Vec::<usize>::new());
    // pipefail turned off again
    let t = script("set -o pipefail\nset +o pipefail\nps ax | grep -q app || exit 1\n");
    assert_eq!(of(&t, "S1"), Vec::<usize>::new());
}

#[test]
fn s2_swallowed_failures() {
    let t = script(
        "set -euo pipefail\n\
         rm -f /tmp/x || true\n\
         test -e /a && mkdir /b || echo no\n\
         set +e\n\
         cp a b\n",
    );
    assert_eq!(of(&t, "S2"), vec![4, 5, 6, 7]);
    // checked, or set -e on: nothing
    let t = script(
        "set -uo pipefail\n\
         die() { echo \"STOP: $*\"; exit 1; }\n\
         cp a b || die copy\n\
         set -e\n\
         cp c d\n\
         set +e\n\
         mv e f\n\
         rc=$?\n\
         set -e\n",
    );
    assert_eq!(of(&t, "S2"), Vec::<usize>::new());
}

#[test]
fn s3_output_without_the_exit_code() {
    let t = script(
        "set -euo pipefail\n\
         f() {\n\
         \x20 local v=$(cat /etc/x)\n\
         \x20 echo \"$v\"\n\
         }\n\
         [ \"$(cat /etc/y)\" = on ] || exit 1\n\
         for u in $(cat /etc/users); do echo \"$u\"; done\n",
    );
    assert_eq!(of(&t, "S3"), vec![5, 8, 9]);
    // set -e off: a bare x=$(…) goes on with x empty
    let t = script("set -uo pipefail\nv=$(cat /etc/x)\necho \"$v\"\n");
    assert_eq!(of(&t, "S3"), vec![4]);
    // checked
    let t = script(
        "set -uo pipefail\n\
         v=$(cat /etc/x) || exit 3\n\
         w=$(cat /etc/w)\n\
         [ $? -eq 0 ] || exit 3\n\
         f() {\n\
         \x20 local v\n\
         \x20 v=$(cat /etc/x)\n\
         }\n",
    );
    assert_eq!(of(&t, "S3"), Vec::<usize>::new());
}

#[test]
fn s4_an_unreachable_host_is_not_an_absent_file() {
    let t = script(
        "set -uo pipefail\n\
         H() { ssh -o BatchMode=yes host-a \"$@\"; }\n\
         if ! H test -e /etc/x.conf; then\n\
         \x20 echo \"not there, writing it\"\n\
         \x20 H \"touch /etc/x.conf\" || exit 3\n\
         fi\n\
         SSH=\"ssh -o BatchMode=yes host-a\"\n\
         $SSH test -d /srv/a && echo present\n\
         conf=$($SSH cat /etc/app.conf 2>/dev/null) || true\n",
    );
    assert_eq!(of(&t, "S4"), vec![5, 10, 11]);
    // stops, or tells 255 apart
    let t = script(
        "set -uo pipefail\n\
         H() { ssh -o BatchMode=yes host-a \"$@\"; }\n\
         if ! H test -e /etc/x.conf; then\n\
         \x20 exit 4\n\
         fi\n\
         rc=0; H test -e /etc/y || rc=$?\n\
         [ $rc -eq 255 ] && exit 9\n\
         H true || exit 10\n",
    );
    assert_eq!(of(&t, "S4"), Vec::<usize>::new());
}

#[test]
fn s4_on_a_restore_path_a_missing_backup_is_not_skipped() {
    // f1fae 05:1x: the restore path is where tonight's one was
    let body = "set -uo pipefail\n\
                H() { ssh -o BatchMode=yes host-a \"$@\"; }\n\
                H \"bash -s\" <<'EOS' || exit 20\n\
                set -euo pipefail\n\
                B=/root/bak\n\
                [ -s \"$B/app.conf\" ] && cp -a \"$B/app.conf\" /etc/app.conf\n\
                cmp -s \"$B/app.conf\" /etc/app.conf\n\
                EOS\n";
    let t = script(body);
    let f = lint(&t, "SIGN-app-revert.sh");
    let s4: Vec<_> = f.iter().filter(|f| f.rule == "S4").collect();
    assert_eq!(s4.len(), 1, "{f:?}");
    assert_eq!(s4[0].line, 8);
    assert!(s4[0].msg.starts_with("還原路徑裡"), "{}", s4[0].msg);
    // not a restore path: the same test is someone's choice
    assert_eq!(
        found(&t, "SIGN-app.sh")
            .iter()
            .filter(|(r, _)| *r == "S4")
            .count(),
        0
    );
    // a restore function, too; a missing backup that stops is fine
    let t = script(
        "set -euo pipefail\n\
         restore() {\n\
         \x20 if [ -e /root/bak/app.conf ]; then cp /root/bak/app.conf /etc/app.conf; fi\n\
         \x20 cmp -s /root/bak/app.conf /etc/app.conf\n\
         }\n\
         undo() {\n\
         \x20 [ -e /root/bak/b ] || exit 7\n\
         \x20 cp /root/bak/b /etc/b && cmp -s /root/bak/b /etc/b\n\
         }\n",
    );
    assert_eq!(of(&t, "S4"), vec![5]);
}

#[test]
fn s5_a_restore_reads_back_what_it_wrote() {
    let t = script(
        "set -euo pipefail\n\
         restore() {\n\
         \x20 cp -a /root/bak/app.conf /etc/app.conf\n\
         \x20 systemctl restart app\n\
         }\n\
         trap restore ERR\n\
         cp /tmp/new.conf /etc/app.conf\n",
    );
    assert_eq!(of(&t, "S5"), vec![5]);
    let t = script(
        "set -euo pipefail\n\
         restore() {\n\
         \x20 cp -a /root/bak/app.conf /etc/app.conf\n\
         \x20 cmp -s /root/bak/app.conf /etc/app.conf\n\
         \x20 systemctl restart app\n\
         }\n",
    );
    assert_eq!(of(&t, "S5"), Vec::<usize>::new());
}

#[test]
fn u1_what_cannot_be_read_is_unknown() {
    let t = script("set -euo pipefail\neval \"$CMD\"\n");
    let f = lint(&t, "SIGN-x.sh");
    assert!(
        f.iter()
            .any(|f| f.rule == "U1" && f.line == 4 && f.state == State::Unknown),
        "{f:?}"
    );
    let t = script("set -euo pipefail\nH \"bash -s\" <<'EOS'\nset -e\necho never closed\n");
    assert!(lint(&t, "SIGN-x.sh").iter().any(|f| f.rule == "U1"));
}

#[test]
fn r1_the_rehearsal_line_is_needed() {
    let t = "#!/bin/bash\nset -euo pipefail\necho hi\n";
    assert_eq!(found(t, "SIGN-x.sh"), vec![("R1", 1)]);
    let t = "#!/bin/bash\n# 可丟環境: — 收據: —\nset -euo pipefail\n";
    assert!(rehearsal(t).is_none());
    let t = "#!/bin/bash\n# 可丟環境: ct-900 收據: receipts/r1.json\n";
    let r = rehearsal(t).expect("rehearsal");
    assert_eq!(
        (r.env.as_str(), r.receipt.as_str()),
        ("ct-900", "receipts/r1.json")
    );
}

#[test]
fn a_heredoc_for_a_shell_is_its_own_script_and_others_are_data() {
    // the outer script has set -e off; the remote body turns it on: no S2 inside
    let t = script(
        "set -uo pipefail\n\
         H() { ssh -o BatchMode=yes host-a \"$@\"; }\n\
         H \"bash -s\" <<'EOS' || exit 20\n\
         set -euo pipefail\n\
         cp a b\n\
         ps ax | grep -q app\n\
         EOS\n\
         python3 - <<'PY' || exit 21\n\
         import os\n\
         x = os.popen('ps ax | grep -q app') or True\n\
         PY\n",
    );
    // only the body's pipeline, at its own line
    assert_eq!(found(&t, "SIGN-x.sh"), vec![("S1", 8)]);
}

#[test]
fn acks_let_s_rules_through_and_never_u1_or_r1() {
    let t = "#!/bin/bash\nset -euo pipefail\nrm -f /tmp/x || true\neval \"$X\"\n";
    let acks: BTreeSet<String> = ["S2".to_owned(), "U1".to_owned(), "R1".to_owned()].into();
    let (left, acked) = split_acked(lint(t, "SIGN-x.sh"), &acks);
    let left: Vec<_> = left.iter().map(|f| f.rule).collect();
    let acked: Vec<_> = acked.iter().map(|f| f.rule).collect();
    assert_eq!(left, vec!["R1", "U1"]);
    assert_eq!(acked, vec!["S2"]);
}

#[test]
fn a_set_inside_a_function_body_does_not_leak_out() {
    // real SIGN script (11-11): `undo() { set +e; … }` then trap; the lines after the
    // definition still run with set -e on
    let t = script(
        "set -euo pipefail\n\
         undo() {\n\
         \x20 set +e\n\
         \x20 cp -a /root/bak/a /etc/a || ok=0\n\
         \x20 cmp -s /root/bak/a /etc/a || ok=0\n\
         }\n\
         trap undo EXIT\n\
         cp -a /etc/a /etc/a.prev\n\
         install -m 0755 /tmp/n /usr/local/sbin/n\n",
    );
    // the body checks each step; the two lines after the definition run with set -e on
    assert_eq!(of(&t, "S2"), Vec::<usize>::new());
    assert_eq!(of(&t, "S3"), Vec::<usize>::new());
}

#[test]
fn u1_a_command_that_is_built_at_run_time_is_unknown() {
    // ebb36 #653 L1: a variable as the command, a here-string or a pipe into a shell, xargs sh
    let t = script(
        "set -euo pipefail\n\
         c=\"rm -rf $X\"\n\
         $c\n\
         bash <<<\"$PAYLOAD\"\n\
         curl -s https://example.test/x | bash\n\
         echo \"$C\" | xargs -I{} sh -c {}\n",
    );
    assert_eq!(of(&t, "U1"), vec![5, 6, 7, 8]);
    // a command substitution or an array as the command line
    let t = script(
        "set -euo pipefail\nd=$(command -v rm)\n$d -rf /tmp/x\nC=(rm -rf /tmp/y)\n\"${C[@]}\"\n",
    );
    assert_eq!(of(&t, "U1"), vec![5, 7]);
    // what such a variable runs can be read here: a program path (even built from other
    // variables), ssh, a positional parameter, a name the caller passes in
    let t = script(
        "set -euo pipefail\n\
         A=/usr/local/sbin/tool\n\
         N=$BAK/tool.new\n\
         $N --version\n\
         \"$SRC\" --version\n\
         SSH=\"ssh -o BatchMode=yes host-a\"\n\
         run() { \"$@\"; }\n\
         $A --version\n\
         \"${A}\" check\n\
         $SSH true\n\
         run ls\n",
    );
    assert_eq!(of(&t, "U1"), Vec::<usize>::new());
}

#[test]
fn s2_exit_0_and_a_bare_bang_swallow_the_failure() {
    // ebb36 #653 L2 / L3
    let t = script(
        "set -euo pipefail\n\
         systemctl restart x || exit 0\n\
         f() {\n\
         \x20 cp a b || return 0\n\
         }\n\
         ! systemctl restart y\n\
         ! grep -q x /etc/y\n\
         [ $? -eq 0 ] || exit 3\n\
         cp c d || exit 4\n",
    );
    assert_eq!(of(&t, "S2"), vec![4, 6, 8]);
}

#[test]
fn s4_a_remote_call_in_a_process_substitution() {
    // ebb36 #653 L4: `< <(ssh …)` reads nothing when the host is gone, and says nothing
    let t = script(
        "set -euo pipefail\n\
         H() { ssh -o BatchMode=yes host-a \"$@\"; }\n\
         while read -r f; do echo \"$f\"; done < <(H ls /srv)\n\
         while read -r f; do echo \"$f\"; done < <(ls /srv)\n",
    );
    assert_eq!(of(&t, "S4"), vec![5]);
}

#[test]
fn r1_a_rehearsal_line_that_would_mislead_the_dialog_does_not_count() {
    // ebb36 #653 M1: the values are shown in the consent dialog
    let t = "#!/bin/bash\n# 可丟環境: ct-900\u{202E}lmth 收據: r.json\n";
    assert!(rehearsal(t).is_none());
    assert_eq!(found(t, "SIGN-x.sh"), vec![("R1", 1)]);
    let t = format!(
        "#!/bin/bash\n# 可丟環境: ct-900 收據: {}\n",
        "x".repeat(300)
    );
    assert!(rehearsal(&t).is_none());
    let t = format!(
        "#!/bin/bash\n# 可丟環境: ct-900 收據: {}\n",
        "x".repeat(160)
    );
    assert!(rehearsal(&t).is_some());
    let t = "#!/bin/bash\n# 可丟環境: ct\u{200B}900 收據: r.json\n";
    assert!(rehearsal(t).is_none());
}

/// c9 (PLAN-ticket-cap-line 乙′): T1 on a sheet that uses consent's capability line. Since c11
/// (c2f0b (a), f163c M1) such a sheet makes no plain ssh at all, to any name: no list of gate host
/// names can know every alias of the same host.
#[test]
fn t1_a_line_sheet_makes_no_plain_ssh() {
    let head = "# gate-ssh: HostName=192.0.2.5 User=root Port=22 IdentityFile=/k HostKey=AAAA\nset -euo pipefail\n";
    let good = script(&format!(
        "{head}\"$AIBD\" consent ssh gatea -- 'timeout 9 bash -s' <<'REMOTE'\nuptime\nREMOTE\n"
    ));
    assert!(
        of(&good, "T1").is_empty(),
        "reason: good {:?}",
        lint(&good, "SIGN-test.sh")
    );
    for (body, why) in [
        ("ssh -o BatchMode=yes gate-a-ts true\n", "plain_ssh"),
        ("/usr/bin/ssh \"gatea\" uptime\n", "abs_ssh"),
        ("ssh root@GATE-A-TS uptime\n", "user_at_and_case"),
        ("ssh gate-a-rescue true\n", "another_name_of_the_gate_host"),
        ("ssh root@192.0.2.5 true\n", "an_address"),
        ("ssh plain-b-ts true\n", "any_other_host_too"),
        ("echo \"$EZ2_RUN_TICKET\"\n", "ticket_name"),
        ("ls -l /dev/fd/$EZ2_CONSENT_CAP_FD\n", "fd_name"),
        (
            "\"$AIBD\" consent ssh gatea -- 'cat' <<-'X'\n",
            "dash_heredoc",
        ),
    ] {
        let t = script(&format!("{head}{body}"));
        assert!(
            of(&t, "T1").contains(&5),
            "reason: {why} {:?}",
            lint(&t, "SIGN-test.sh")
        );
    }
    // a sheet that does not use the line is not under T1 (S1 probes AcceptEnv with SetEnv)
    let s1 = script("ssh -o SetEnv=EZ2_RUN_TICKET=s1probe gate-a-ts printenv EZ2_RUN_TICKET\n");
    assert!(of(&s1, "T1").is_empty(), "reason: not_a_line_sheet");
    assert!(!aib_signlint::ackable("T1"));
}

/// c2f0b / f163c 21:4x: a command name in quotes or with a backslash is the same command to
/// bash, and to every rule here: S2 finds `'cp'`, `"cp"`, `\cp` and `'/bin/'cp` unchecked
/// with `set -e` off, as it finds `cp`; `'echo'` stays as unremarkable as `echo`.
#[test]
fn s2_a_quoted_command_name_is_still_the_command() {
    let t = script(
        "set -uo pipefail\n\
         cp a b\n\
         'cp' a b\n\
         \"cp\" a b\n\
         \\cp a b\n\
         '/bin/'cp a b\n\
         'cp' a b || exit 3\n\
         'echo' ok\n",
    );
    assert_eq!(
        of(&t, "S2"),
        vec![4, 5, 6, 7, 8],
        "reason: quoted_names_found {:?}",
        lint(&t, "SIGN-test.sh")
    );
    // and each is named as bash would run it, not as a mask of it
    for f in lint(&t, "SIGN-test.sh").iter().filter(|f| f.rule == "S2") {
        assert!(
            f.msg.contains("`cp`"),
            "reason: named_cp line {} {}",
            f.line,
            f.msg
        );
    }
}

/// The same for T1's words: a quoted or backslashed ssh to a gate host is a plain ssh.
#[test]
fn t1_a_quoted_ssh_to_a_gate_host_is_a_plain_ssh() {
    let head = "# gate-ssh: HostName=192.0.2.5 User=root Port=22 IdentityFile=/k HostKey=AAAA\nset -euo pipefail\n";
    for (body, why) in [
        ("'ssh' gate-a-ts true\n", "single_quoted"),
        ("\"/usr/bin/ssh\" gatea true\n", "double_quoted"),
        ("s\\sh gatea true\n", "backslash"),
        ("ssh 'gate'-a-ts true\n", "quoted_host"),
    ] {
        let t = script(&format!("{head}{body}"));
        assert!(
            of(&t, "T1").contains(&5),
            "reason: {why} {:?}",
            lint(&t, "SIGN-test.sh")
        );
    }
}

/// C1 (afb95 H §4, SI5): signing passes the hardened runtime and no entitlement; reading a
/// signature (`-d`, `-v`) is not signing; a line ending in `\` goes on.
#[test]
fn c1_signing_needs_the_hardened_runtime() {
    let t = script(
        r#"set -euo pipefail
/usr/bin/codesign -s - -f --identifier app.Ez2.AIB.aibd "${NEWF}"
codesign --sign - --options runtime,library -f "$F"
codesign -s - -o runtime "$F"; codesign -s - "$G"
/usr/bin/codesign -s - -f --options=runtime --entitlements e.plist "$H"
codesign -dvvv "$F" 2>&1 | grep -E '^(Identifier|CDHash)='
# codesign -s - "$F"   (a comment)
/usr/bin/codesign -s - -f \
  --options runtime "$I"
codesign --sign=- "$J"
CS=/usr/bin/codesign
"$CS" -s - -f "$K"
${CS} -fs - "$L"
"$CS" -dvvv "$K" 2>&1
codesign -fs - -o runtime "$M"
"#,
    );
    // afb95 REVIEW 2d691dcd3b L1 (a variable set to codesign) and L2 (-fs; -dvvv is not signing)
    assert_eq!(
        of(&t, "C1"),
        vec![4, 6, 7, 12, 14, 15],
        "reason: c1_lines {:?}",
        lint(&t, "SIGN-test.sh")
    );
}

/// FP1 / FP2 (001c4 12-16, r40y r1 / r2 had 20 findings, some of them not real): arithmetic
/// `$((…))` runs no command, so it is not `x=$(…)`; a case label `a|b)` is a pattern, not a
/// pipeline whose first word is a command. Both spellings of a label and the one-line case.
#[test]
fn arithmetic_and_case_labels_are_not_commands() {
    let t = script(
        "set -uo pipefail\n\
         n=0\n\
         n=$((n+1))\n\
         md=safe\n\
         case \"${md}\" in\n\
         \x20 safe|work) cls=self ;;\n\
         \x20 ''|*[!0-9]*) cls=x ;;\n\
         \x20 (host|dgrs) cls=h ;;\n\
         \x20 *) cls=y ;;\n\
         esac\n\
         case \"${md}\" in safe|work) cls=s ;; esac\n\
         echo \"$n $cls\"\n\
         n=$(( (n+1) * 2 ))\n",
    );
    assert_eq!(
        of(&t, "S3"),
        Vec::<usize>::new(),
        "{:?}",
        found(&t, "SIGN-test.sh")
    );
    assert_eq!(
        of(&t, "S2"),
        Vec::<usize>::new(),
        "{:?}",
        found(&t, "SIGN-test.sh")
    );
}

/// afb95 N1 on 94d2769882: a `)` inside quotes in a case label is part of the label, so the
/// label is not cut there and what is left of it is not read as a command. (lex masks quoted
/// text before the label is read: this holds without any quote handling in the label code.)
#[test]
fn a_quoted_paren_in_a_case_label_is_part_of_the_label() {
    let t = script(
        "set -uo pipefail\n\
         md=x\n\
         case \"${md}\" in \"a)b\"|'c)d') cls=q ;; *) cls=r ;; esac\n\
         case \"${md}\" in\n\
         \x20 \"e)f\") cls=s ;;\n\
         esac\n\
         echo \"$cls\"\n",
    );
    assert_eq!(found(&t, "SIGN-test.sh"), vec![]);
}

/// The other side of FP1 / FP2: what is real is still seen. A `$(…)` inside arithmetic, a
/// `case "$(…)" in` (r40y r2 line 535), and a command or `x=$(…)` in a case arm after the
/// label; a pipeline outside any case stays a pipeline.
#[test]
fn real_substitutions_and_commands_in_case_arms_are_still_seen() {
    let t = script(
        "set -uo pipefail\n\
         age=$(( $(date +%s) - 3 ))\n\
         case \"$(back_of x)\" in\n\
         \x20 a|b) cp a b ;;\n\
         \x20 c) v=$(cat /etc/x) ;;\n\
         esac\n\
         case \"${age}\" in 1|2) cp c d ;; esac\n\
         cat /etc/y|wc -l\n\
         x=$((echo hi) )\n\
         y=$((curl h) | jq .)\n",
    );
    assert_eq!(
        of(&t, "S3"),
        vec![4, 5, 7, 11, 12],
        "{:?}",
        found(&t, "SIGN-test.sh")
    );
    assert_eq!(
        of(&t, "S2"),
        vec![6, 9, 10],
        "{:?}",
        found(&t, "SIGN-test.sh")
    );
}
