#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
//! afb95 REVIEW-acct-disable-42e4ee1177 M1 ① ④: the real `aibd acct-key`, run with an emptied
//! environment as a seat's program runs its helper, hands no key out of a disabled account's
//! book or a book that does not read, whatever HOME / EZ2_AIB_HOME the environment names: the
//! book is the one of the AIB home in the helper's command. Every case here refuses before the
//! system's key store is asked (no key store is touched).
use std::path::Path;
use std::process::Command;

const ID: &str = "claude:ab12cd34";

/// An AIB home whose book says `book`.
fn home_with(dir: &Path, book: &[u8]) -> std::path::PathBuf {
    let f = dir.join("state").join("accounts").join("book.json");
    std::fs::create_dir_all(f.parent().unwrap()).unwrap();
    std::fs::write(&f, book).unwrap();
    dir.to_path_buf()
}

/// `aibd acct-key <args>` with only the variables given.
fn key(args: &[&std::ffi::OsStr], env: &[(&str, &Path)]) -> (Option<i32>, Vec<u8>, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_aibd"));
    c.env_clear().arg("acct-key").args(args);
    for (k, v) in env {
        c.env(k, v);
    }
    let o = c.output().expect("run aibd");
    (
        o.status.code(),
        o.stdout,
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

#[test]
fn a_disabled_or_unread_book_gives_no_key_whatever_home_the_seat_names() {
    let t = tempfile::tempdir().unwrap();
    let disabled = home_with(
        &t.path().join("named"),
        format!(
            r#"{{"accounts":[{{"id":"{ID}","family":"claude","label":"A","method":"api_key","added_at":1}}],"disabled":{{"{ID}":{{"at":1,"by":"page:ab"}}}}}}"#
        )
        .as_bytes(),
    );
    let broken = home_with(&t.path().join("broken"), b"{not json");
    let id = std::ffi::OsStr::new(ID);
    // the seat's own HOME / EZ2_AIB_HOME name another home whose book does not read: the named
    // home's book decides
    let seat_env = [
        ("HOME", broken.as_path()),
        ("USERPROFILE", broken.as_path()),
        ("EZ2_AIB_HOME", broken.as_path()),
    ];
    let (code, out, err) = key(&[id, disabled.as_os_str()], &seat_env);
    assert_eq!(code, Some(1), "reason: disabled_key_given {err}");
    assert!(out.is_empty(), "reason: disabled_key_given");
    assert!(
        err.contains("account_disabled"),
        "reason: seat_home_chose_the_book {err}"
    );
    // a named home whose book does not read
    let (code, out, err) = key(&[id, broken.as_os_str()], &[]);
    assert_eq!(code, Some(1));
    assert!(out.is_empty());
    assert!(
        err.contains("account_book_unread"),
        "reason: unread_book_gives_key {err}"
    );
    // a helper of an older start names no home: this user's, from the environment
    let (code, _, err) = key(&[id], &[("EZ2_AIB_HOME", disabled.as_path())]);
    assert_eq!(code, Some(1));
    assert!(
        err.contains("account_disabled"),
        "reason: disabled_key_given {err}"
    );
    // M2 (afb95 ec66855e07): a named folder with no book lists no key account
    let empty = t.path().join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let (code, out, err) = key(&[id, empty.as_os_str()], &[]);
    assert_eq!(code, Some(1), "reason: unknown_account_gives_key {err}");
    assert!(out.is_empty());
    assert!(
        err.contains("account_unknown"),
        "reason: unknown_account_gives_key {err}"
    );
    // no home at all
    let (code, _, err) = key(&[id], &[]);
    assert_eq!(code, Some(1));
    assert!(
        err.contains("account_book_unread"),
        "reason: no_home_gives_key {err}"
    );
    // not an id aibd gives
    let (code, _, _) = key(&[std::ffi::OsStr::new("codex:ab12")], &[]);
    assert_eq!(code, Some(2));
}
