// SPDX-License-Identifier: Apache-2.0
//! The program itself, with its own home folder and never the user's.

use std::path::Path;
use std::process::{Command, Output};

/// `--aibd` is always given: beside the program under test there may be a real aibd (R27).
fn run(home: &Path, args: &[&str]) -> Output {
    let aibd = home.join("no-aibd").to_string_lossy().into_owned();
    Command::new(env!("CARGO_BIN_EXE_aib-support"))
        .args(["--lang", "en", "--aibd", &aibd])
        .args(args)
        .env("USER", "kim")
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("EZ2_AIB_HOME", home.join("aib"))
        .output()
        .expect("aib-support runs")
}

fn files(d: &Path) -> Vec<std::path::PathBuf> {
    std::fs::read_dir(d)
        .expect("folder")
        .map(|e| e.expect("entry").path())
        .collect()
}

#[test]
fn it_only_shows_unless_told_to_save() {
    let d = tempfile::tempdir().expect("temp folder");
    let o = run(d.path(), &[]);
    assert!(o.status.success(), "reason: rc {o:?}");
    let out = String::from_utf8(o.stdout).expect("utf-8");
    assert!(
        out.contains("format = aib-support/v1"),
        "reason: not_shown\n{out}"
    );
    assert!(files(d.path()).is_empty(), "reason: wrote_unasked");
}

#[test]
fn what_is_saved_is_what_was_shown_byte_for_byte() {
    let d = tempfile::tempdir().expect("temp folder");
    let o = run(d.path(), &["--save", "--leave-out", "plugins"]);
    assert!(o.status.success(), "reason: rc {o:?}");
    let made = files(d.path());
    assert_eq!(made.len(), 1, "reason: files {made:?}");
    assert_eq!(
        std::fs::read(&made[0]).expect("saved"),
        o.stdout,
        "reason: saved_differs_from_shown"
    );
    let said = String::from_utf8_lossy(&o.stderr).into_owned();
    let name = made[0]
        .file_name()
        .expect("name")
        .to_string_lossy()
        .into_owned();
    assert!(said.contains(&name), "reason: place_not_said {said}");
}

/// Plugins as they lie on disk, read by the program itself.
#[test]
fn plugins_are_read_from_their_folder_and_named_only_when_asked() {
    let d = tempfile::tempdir().expect("temp folder");
    let plugins = d.path().join("aib").join("plugins");
    for (name, on) in [("acme-shop", "on"), ("quiet", "off"), ("kim-notes", "on")] {
        let p = plugins.join(name);
        std::fs::create_dir_all(&p).expect("folder");
        std::fs::write(
            p.join("aib-plugin.json"),
            format!(
                r#"{{"schema":"aib-plugin/v1","name":"{name}","version":"1.2.0","summary":"x",
                "paid":false,"default":"{on}","commands":[{{"name":"go","bin":"go"}}]}}"#
            ),
        )
        .expect("file");
    }
    let shown = |args: &[&str]| String::from_utf8(run(d.path(), args).stdout).expect("utf-8");
    let without = shown(&[]);
    // on, but its program is not there; the other is switched off
    assert!(
        without.contains("other-plugin-1 = 1.2.0, on, no_sum"),
        "reason: on\n{without}"
    );
    assert!(
        without.contains("= 1.2.0, off, off"),
        "reason: off\n{without}"
    );
    assert!(
        !without.contains("acme"),
        "reason: named_unasked\n{without}"
    );
    let with = shown(&["--plugin-names"]);
    assert!(
        with.contains("acme-shop = 1.2.0"),
        "reason: not_named\n{with}"
    );
    // this account is called kim here
    assert!(!with.contains("kim"), "reason: account_name\n{with}");
    assert!(
        with.contains("other-plugin-1 = 1.2.0"),
        "reason: held_back_and_not_listed\n{with}"
    );
}

#[test]
fn an_unknown_word_does_nothing() {
    let d = tempfile::tempdir().expect("temp folder");
    for args in [
        &["--send"][..],
        &["--save", "--leave-out", "log"],
        &["--save", "extra"],
    ] {
        let o = run(d.path(), args);
        assert_eq!(o.status.code(), Some(2), "reason: rc {args:?}");
        assert!(o.stdout.is_empty(), "reason: shown {args:?}");
        assert!(files(d.path()).is_empty(), "reason: wrote {args:?}");
    }
}

#[test]
fn a_folder_that_is_not_there_is_an_error_that_is_said() {
    let d = tempfile::tempdir().expect("temp folder");
    let gone = d.path().join("gone");
    let o = run(d.path(), &["--save", "--out", &gone.to_string_lossy()]);
    assert_eq!(o.status.code(), Some(1), "reason: rc");
    assert!(!o.stderr.is_empty(), "reason: not_said");
}

/// An `aibd` that answers with a path and an address in its sentences and in its codes.
#[cfg(unix)]
#[test]
fn an_aibd_that_says_too_much_is_not_repeated() {
    use std::os::unix::fs::PermissionsExt;
    let d = tempfile::tempdir().expect("temp folder");
    let fake = d.path().join("aibd-fake");
    std::fs::write(
        &fake,
        r#"#!/bin/sh
if [ "$1" = selfcheck ]; then
  echo '[{"name":"config","status":"failed:config","detail":"/Users/sam/secret","reason":"sam@example.com"}]'
  echo 'error at /Users/sam/secret' >&2
  exit 1
fi
echo 'aibd 0.2.0-preview.25 linux-x86_64'
"#,
    )
    .expect("fake");
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).expect("mode");
    let o = run(d.path(), &["--aibd", &fake.to_string_lossy()]);
    let out = String::from_utf8(o.stdout).expect("utf-8");
    assert!(
        out.contains("aib = 0.2.0-preview.25"),
        "reason: version\n{out}"
    );
    // the self-check ends with 1 when a row failed: its rows are still in the report
    assert!(
        out.contains("config = failed:config, reason ?"),
        "reason: row\n{out}"
    );
    assert!(!out.contains("sam"), "reason: repeated\n{out}");
}

/// The program with no language and no account name set but what a test sets.
fn bare(home: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_aib-support"));
    for k in [
        "LC_ALL",
        "LC_MESSAGES",
        "LANG",
        "USER",
        "LOGNAME",
        "USERNAME",
    ] {
        c.env_remove(k);
    }
    c.env("HOME", home)
        .env("USERPROFILE", home)
        .env("EZ2_AIB_HOME", home.join("aib"))
        .arg("--aibd")
        .arg(home.join("no-aibd"));
    c
}

fn plugin_named(aib: &Path, name: &str) {
    let p = aib.join("plugins").join(name);
    std::fs::create_dir_all(&p).expect("folder");
    let m = format!(
        r#"{{"schema":"aib-plugin/v1","name":"{name}","version":"1.2.0","summary":"x",
        "paid":false,"default":"off","commands":[{{"name":"go","bin":"go"}}]}}"#
    );
    std::fs::write(p.join("aib-plugin.json"), m).expect("file");
}

fn stdout(o: Output) -> String {
    String::from_utf8(o.stdout).expect("utf-8")
}

#[test]
fn the_accounts_name_is_taken_from_every_place_that_has_it() {
    let d = tempfile::tempdir().expect("temp folder");
    let home = d.path().join("robin");
    let names = ["alice", "carol", "erika", "robin"];
    for n in names {
        plugin_named(&home.join("aib"), &format!("{n}-notes"));
    }
    let mut c = bare(&home);
    c.env("USER", "alice")
        .env("LOGNAME", "carol")
        .env("USERNAME", "erika")
        .args(["--lang", "en", "--plugin-names"]);
    let out = stdout(c.output().expect("runs"));
    assert_eq!(
        out.matches("= 1.2.0, off").count(),
        4,
        "reason: rows\n{out}"
    );
    for n in names {
        assert!(!out.contains(n), "reason: shown_{n}\n{out}");
    }
}

#[test]
fn without_lang_it_speaks_the_terminals_language() {
    let d = tempfile::tempdir().expect("temp folder");
    let mut c = bare(d.path());
    c.env("LC_ALL", "").env("LANG", "ja_JP.UTF-8");
    let out = stdout(c.output().expect("runs"));
    assert!(
        out.starts_with("AIB 問題レポート\n"),
        "reason: language\n{out}"
    );
    let out = stdout(bare(d.path()).output().expect("runs"));
    assert!(
        out.starts_with("AIB problem report\n"),
        "reason: none_set\n{out}"
    );
}

/// The self-check starts programs and takes seconds: left out, it is not run at all.
#[cfg(unix)]
#[test]
fn a_self_check_left_out_is_not_run() {
    let d = tempfile::tempdir().expect("temp folder");
    let fake = program(
        d.path(),
        "[ \"$1\" = selfcheck ] && : > \"$0.ran\"\necho 'aibd 0.2.0 linux-x86_64'",
    );
    let ran = d.path().join("aibd-fake.ran");
    let ask = |args: &[&str]| {
        run(
            d.path(),
            &[&["--aibd", &fake.to_string_lossy()], args].concat(),
        )
    };
    let out = stdout(ask(&["--leave-out", "checks"]));
    assert!(out.contains("aib = 0.2.0\n"), "reason: version\n{out}");
    assert!(!ran.exists(), "reason: run_all_the_same");
    ask(&[]);
    assert!(ran.exists(), "reason: never_run");
}

/// A stand-in aibd at `<home>/aibd-fake` that does what `body` says.
#[cfg(unix)]
fn program(home: &Path, body: &str) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let p = home.join("aibd-fake");
    std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).expect("fake");
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).expect("mode");
    p
}

#[cfg(unix)]
#[test]
fn only_the_first_line_of_the_version_is_read() {
    let d = tempfile::tempdir().expect("temp folder");
    let fake = program(
        d.path(),
        "[ \"$1\" = --version ] && printf 'aibd 0.2.0 linux-x86_64\\npv1-r1\\n'",
    );
    let out = stdout(run(d.path(), &["--aibd", &fake.to_string_lossy()]));
    assert!(out.contains("aib = 0.2.0\n"), "reason: version\n{out}");
    assert!(!out.contains("label ="), "reason: second_line\n{out}");
}

#[cfg(unix)]
#[test]
fn an_aibd_that_was_killed_is_not_read() {
    let d = tempfile::tempdir().expect("temp folder");
    let fake = program(d.path(), "echo 'aibd 0.2.0 linux-x86_64'\nkill -9 $$");
    let out = stdout(run(d.path(), &["--aibd", &fake.to_string_lossy()]));
    assert!(out.contains("aib = unread\n"), "reason: read\n{out}");
}

/// `EZ2_AIB_HOME` that is no text: the plugins are unread, not those of the usual place.
#[cfg(target_os = "linux")]
#[test]
fn an_aib_home_that_is_no_text_is_not_another_home() {
    use std::os::unix::ffi::OsStrExt;
    let d = tempfile::tempdir().expect("temp folder");
    let mut c = bare(d.path());
    c.env("EZ2_AIB_HOME", std::ffi::OsStr::from_bytes(b"/x\xff"))
        .args(["--lang", "en"]);
    let out = stdout(c.output().expect("runs"));
    let at = out.find("[plugins] ").expect("part");
    assert!(
        out[at..].starts_with("[plugins] Plugins\nThis part could not be read"),
        "reason: another_home\n{out}"
    );
}

#[cfg(target_os = "linux")]
#[test]
fn a_report_nobody_could_read_is_not_saved() {
    let d = tempfile::tempdir().expect("temp folder");
    let full = std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .expect("/dev/full");
    let s = bare(d.path())
        .arg("--save")
        .stdout(full)
        .status()
        .expect("runs");
    assert_eq!(s.code(), Some(1), "reason: rc");
    assert!(files(d.path()).is_empty(), "reason: saved");
}

/// A person at a terminal (util-linux `script` makes one) is asked, and only a yes saves.
#[cfg(target_os = "linux")]
#[test]
fn at_a_terminal_only_a_yes_saves() {
    use std::io::Write;
    use std::process::Stdio;
    if Command::new("script").arg("--version").output().is_err() {
        eprintln!("not run: this system has no `script`");
        return;
    }
    for (said, saved) in [("y\n", 1), ("n\n", 0), ("\n", 0)] {
        let d = tempfile::tempdir().expect("temp folder");
        let line = format!(
            "'{}' --lang en --aibd /no-aibd",
            env!("CARGO_BIN_EXE_aib-support")
        );
        let mut c = Command::new("script")
            .args(["-qec", &line, "/dev/null"])
            .env("HOME", d.path())
            .env("EZ2_AIB_HOME", d.path().join("aib"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("script runs");
        let mut to = c.stdin.take().expect("stdin");
        to.write_all(said.as_bytes()).expect("typed");
        let out = String::from_utf8_lossy(&c.wait_with_output().expect("ends").stdout).into_owned();
        drop(to);
        assert!(
            out.contains("Save this as a file"),
            "reason: not_asked\n{out}"
        );
        assert_eq!(files(d.path()).len(), saved, "reason: said_{said:?}\n{out}");
    }
}
