//! Whole rounds over real folders, with a stand-in for SES.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]
use std::fs;
use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use aib_cloud_mail::done::done;
use aib_cloud_mail::files;
use aib_cloud_mail::round::{round, Ended, Places, Report, World};
use aib_cloud_mail::ses::Answer;
use aib_cloud_mail::tried;

const T0: i64 = 1_800_000_000;
const A: &str = "a@example.com";
const B: &str = "b@example.com";

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::set_permissions(self.0.join("own/tried"), fs::Permissions::from_mode(0o700));
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// How the fake SES answers a mail: the address and the mail's number.
type Answerer = Box<dyn FnMut(&str, usize) -> Answer>;

struct Fake {
    now: i64,
    mails: Vec<(String, String)>,
    log: Vec<String>,
    answer: Answerer,
    /// seconds one call takes
    takes: i64,
}

impl World for Fake {
    fn now(&self) -> i64 {
        self.now
    }
    fn pause(&mut self) {}
    fn send(&mut self, to: &str, _subject: &str, text: &str) -> Answer {
        self.mails.push((to.into(), text.into()));
        self.now += self.takes;
        (self.answer)(to, self.mails.len())
    }
    fn log(&mut self, line: &str) {
        self.log.push(line.into());
    }
}

fn ok() -> Fake {
    with(|_, n| Answer::Sent(format!("id-{n}")))
}

fn with(f: impl FnMut(&str, usize) -> Answer + 'static) -> Fake {
    Fake {
        now: T0,
        mails: vec![],
        log: vec![],
        answer: Box::new(f),
        takes: 0,
    }
}

fn put(path: &Path, text: &str) {
    fs::write(path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o640)).unwrap();
}

fn set(owners: &[&str]) -> (Dir, Places, PathBuf) {
    static N: AtomicU32 = AtomicU32::new(0);
    let d = std::env::temp_dir().join(format!(
        "ez2-mail-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    for s in ["ready", "sent", "to", "own"] {
        fs::create_dir_all(d.join(s)).unwrap();
    }
    put(
        &d.join("to/c0testtest000"),
        &owners.iter().map(|o| format!("{o}\n")).collect::<String>(),
    );
    let me = fs::metadata(&d).unwrap().uid();
    let p = Places {
        ready: d.join("ready"),
        owners: d.join("to"),
        own: d.join("own"),
        root: me,
        me,
    };
    (Dir(d.clone()), p, d.join("sent"))
}

fn notice(p: &Places, op: &str) {
    put(
        &p.ready.join(format!("{op}.json")),
        &format!(
            r#"{{"v":1,"op":"{op}","tenant":"c0testtest000","at":"2026-12-10T09:05Z","by":"Owner","computer":"a1b2","items":[{{"event":"ssh-user-add","domain":"shop.example.com","name":"Florist","key8":"Ab+/1234","until":"2027-03-01T00:00Z"}}]}}"#
        ),
    );
}

fn go(p: &Places, w: &mut Fake) -> Report {
    match round(p, w).unwrap() {
        Ended::Done(r) => r,
        Ended::Busy => panic!("busy"),
    }
}

fn whys(r: &Report) -> Vec<&str> {
    r.alerts.iter().map(|a| a.why.as_str()).collect()
}

#[test]
fn one_mail_for_each_owner_once_then_it_moves() {
    let (_d, p, sent) = set(&[A, B]);
    notice(&p, "20261210T060000Z-00000001");
    let mut w = ok();
    assert_eq!(done(&p, &sent, T0).unwrap(), 0, "nothing was sent yet");
    let r = go(&p, &mut w);
    assert_eq!((r.waiting, r.sent, r.alerts.len()), (1, 2, 0));
    for _ in 0..5 {
        w.now += 3600;
        go(&p, &mut w);
    }
    assert_eq!(
        w.mails.iter().map(|m| m.0.as_str()).collect::<Vec<_>>(),
        [A, B]
    );
    assert_eq!(done(&p, &sent, w.now).unwrap(), 1);
    assert!(
        sent.join("20261210T060000Z-00000001.json").exists()
            && !p.ready.join("20261210T060000Z-00000001.json").exists()
    );
    assert!(
        w.log
            .iter()
            .all(|l| !l.contains('@') && !l.contains("Florist")),
        "{:?}",
        w.log
    );
}

#[test]
fn records_that_cannot_be_written_send_nothing_and_alert() {
    let (_d, p, _s) = set(&[A]);
    notice(&p, "20261210T060000Z-00000001");
    let t = p.own.join("tried");
    files::private_dir(&t).unwrap();
    fs::set_permissions(&t, fs::Permissions::from_mode(0o500)).unwrap();
    if fs::write(t.join("probe"), "").is_ok() {
        panic!("this test cannot run as root");
    }
    let mut w = ok();
    for _ in 0..5 {
        let r = go(&p, &mut w);
        assert_eq!(whys(&r), ["record-not-written"]);
        w.now += 60;
    }
    assert_eq!(w.mails.len(), 0);
}

#[test]
fn killed_after_sending_sends_again_only_after_the_gap() {
    let (_d, p, _s) = set(&[A]);
    notice(&p, "20261210T060000Z-00000001");
    // the kill: the call went out, nothing after it ran
    let mut w = with(|_, _| panic!("killed"));
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| round(&p, &mut w))).is_err());
    let mut w = ok();
    w.now = T0 + 59;
    go(&p, &mut w);
    assert_eq!(w.mails.len(), 0, "inside the gap");
    w.now = T0 + 60;
    go(&p, &mut w);
    assert_eq!(w.mails.len(), 1, "not left out either");
}

#[test]
fn a_record_that_does_not_read_waits_an_hour_and_alerts() {
    for how in ["text", "link", "open"] {
        let (d, p, sent) = set(&[A]);
        notice(&p, "20261210T060000Z-00000001");
        let f = p
            .own
            .join("tried")
            .join(tried::name("20261210T060000Z-00000001", A));
        files::private_dir(&p.own.join("tried")).unwrap();
        let good = format!(r#"{{"v":1,"state":"sent","n":1,"at":{T0},"why":"id"}}"#);
        match how {
            "text" => put(&f, "{"),
            "link" => {
                put(&d.0.join("elsewhere"), &good);
                fs::set_permissions(d.0.join("elsewhere"), fs::Permissions::from_mode(0o600))
                    .unwrap();
                symlink(d.0.join("elsewhere"), &f).unwrap();
            }
            _ => {
                put(&f, &good);
                fs::set_permissions(&f, fs::Permissions::from_mode(0o666)).unwrap();
            }
        }
        assert_eq!(
            done(&p, &sent, T0).unwrap(),
            0,
            "{how}: the root side does not take it for sent"
        );
        let mut w = ok();
        assert_eq!(whys(&go(&p, &mut w)), ["record-not-read"], "{how}");
        w.now = T0 + 3599;
        assert_eq!(whys(&go(&p, &mut w)), ["record-not-read"], "{how}");
        assert_eq!(w.mails.len(), 0, "{how}");
        w.now = T0 + 3600;
        go(&p, &mut w);
        assert_eq!(w.mails.len(), 1, "{how}");
        w.now += 60;
        assert!(go(&p, &mut w).alerts.is_empty(), "{how}: over once sent");
    }
}

#[test]
fn one_owner_fails_only_that_one_is_sent_again() {
    let (_d, p, sent) = set(&[A, B]);
    notice(&p, "20261210T060000Z-00000001");
    let mut w = with(|to, n| {
        if to == A && n == 1 {
            Answer::Hold {
                why: "message-rejected".into(),
                all: false,
            }
        } else {
            Answer::Sent("id".into())
        }
    });
    assert_eq!(whys(&go(&p, &mut w)), ["message-rejected"]);
    assert_eq!(done(&p, &sent, w.now).unwrap(), 0);
    w.now += 3600;
    go(&p, &mut w);
    assert_eq!(
        w.mails.iter().map(|m| m.0.as_str()).collect::<Vec<_>>(),
        [A, B, A]
    );
    assert_eq!(done(&p, &sent, w.now).unwrap(), 1);
}

#[test]
fn a_suspended_account_is_one_call_a_round_and_goes_on_by_itself() {
    let (_d, p, _s) = set(&[A, B]);
    for i in 1..=3 {
        notice(&p, &format!("20261210T060000Z-0000000{i}"));
    }
    let mut w = with(|_, n| {
        if n <= 1 {
            Answer::Hold {
                why: "account-suspended".into(),
                all: true,
            }
        } else {
            Answer::Sent("id".into())
        }
    });
    assert_eq!(whys(&go(&p, &mut w)), ["account-suspended"]);
    assert_eq!(w.mails.len(), 1);
    w.now += 3600;
    go(&p, &mut w);
    assert_eq!(
        w.mails.len(),
        7,
        "all six, after the first call that failed"
    );
}

#[test]
fn too_many_requests_ends_the_round() {
    let (_d, p, _s) = set(&[A, B]);
    notice(&p, "20261210T060000Z-00000001");
    let mut w = with(|_, _| Answer::Retry("too-many".into()));
    assert!(
        go(&p, &mut w).alerts.is_empty(),
        "passes by itself; the hour in ready is the alert"
    );
    assert_eq!(w.mails.len(), 1);
}

#[test]
fn no_list_an_empty_one_or_a_wrong_line_sends_nothing() {
    for (text, why) in [
        (None, "no-owner-list"),
        (Some(""), "owner-list-empty"),
        (Some("a@example.com\nnobody\n"), "owner-list-line"),
        (Some("a@example.com\n\n"), "owner-list-line"),
    ] {
        let (_d, p, sent) = set(&[A]);
        notice(&p, "20261210T060000Z-00000001");
        let f = p.owners.join("c0testtest000");
        match text {
            None => fs::remove_file(&f).unwrap(),
            Some(t) => put(&f, t),
        }
        let mut w = ok();
        assert_eq!(whys(&go(&p, &mut w)), [why]);
        assert_eq!(w.mails.len(), 0);
        assert_eq!(
            done(&p, &sent, T0).unwrap(),
            0,
            "{why}: nobody is not everybody"
        );
    }
    let (_d, p, _s) = set(&[A]);
    notice(&p, "20261210T060000Z-00000001");
    fs::set_permissions(
        p.owners.join("c0testtest000"),
        fs::Permissions::from_mode(0o666),
    )
    .unwrap();
    assert_eq!(whys(&go(&p, &mut ok())), ["owner-list-not-read"]);
}

#[test]
fn an_owner_added_later_gets_it_too_and_one_taken_out_does_not() {
    let (_d, p, sent) = set(&[A]);
    notice(&p, "20261210T060000Z-00000001");
    let mut w = ok();
    go(&p, &mut w);
    put(&p.owners.join("c0testtest000"), &format!("{B}\n"));
    assert_eq!(
        done(&p, &sent, T0).unwrap(),
        0,
        "the owner of now was not sent it"
    );
    go(&p, &mut w);
    assert_eq!(
        w.mails.iter().map(|m| m.0.as_str()).collect::<Vec<_>>(),
        [A, B]
    );
    assert_eq!(done(&p, &sent, T0).unwrap(), 1);
}

#[test]
fn a_bad_notice_stays_and_does_not_stop_the_others() {
    let (_d, p, sent) = set(&[A]);
    put(
        &p.ready.join("20261210T060000Z-00000001.json"),
        r#"{"v":1,"to":"x@example.com"}"#,
    );
    put(&p.ready.join("note.txt"), "x");
    notice(&p, "20261210T060000Z-00000002");
    let mut w = ok();
    assert_eq!(
        whys(&go(&p, &mut w)),
        ["unknown-file-in-ready", "notice-not-read"]
    );
    assert_eq!(w.mails.len(), 1);
    assert_eq!(done(&p, &sent, T0).unwrap(), 1);
    assert!(p.ready.join("20261210T060000Z-00000001.json").exists());
}

#[test]
fn two_at_once_one_does_nothing() {
    let (_d, p, _s) = set(&[A]);
    notice(&p, "20261210T060000Z-00000001");
    let f = fs::File::create(p.own.join("lock")).unwrap();
    f.lock().unwrap();
    let mut w = ok();
    assert_eq!(round(&p, &mut w).unwrap(), Ended::Busy);
    assert_eq!(w.mails.len(), 0);
    assert!(
        !p.own.join("last-ok").exists(),
        "the one at work says when it is done"
    );
}

#[test]
fn a_round_is_at_most_20_mails_and_begins_none_after_40_seconds() {
    let (_d, p, _s) = set(&[A]);
    for i in 10..35 {
        notice(&p, &format!("20261210T060000Z-000000{i}"));
    }
    let mut w = ok();
    go(&p, &mut w);
    assert_eq!(w.mails.len(), 20);
    let (_d, p, _s) = set(&[A]);
    for i in 10..35 {
        notice(&p, &format!("20261210T060000Z-000000{i}"));
    }
    let mut w = ok();
    w.takes = 20;
    go(&p, &mut w);
    assert_eq!(w.mails.len(), 2);
}
