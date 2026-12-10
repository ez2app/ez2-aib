// SPDX-License-Identifier: Apache-2.0
//! `aib-cloud-host card-check --all`: whether every card the host lets in today would still come
//! in by root's own files (DESIGN-gate-roster r5 §5). Read-only; run before the program that
//! asks those files is put in place, and after a card is registered.
//!
//! It counts from the gate's **bindings** (`/var/lib/ez2-host-gate/serials`), never from the new
//! files: a card whose files were forgotten is not in them. A binding without a card is a
//! failure whatever the reason: the binding has no end, so an ended card and a forgotten one look
//! the same, and the ended one's binding is for a sheet to remove by name.
//!
//! One line a card: `ok <serial> <customer> <computer> end=<unix>` or `bad <serial> <word>`; then
//! a line for a site whose record does not say its customer's tenant; then
//! `cards <n> bad <m>`. Exit 0 only when there is a card and nothing is bad.
//! Linux host only; nothing here is for Windows.

use crate::cardcall::{self, At, Planned};
use crate::gate::{self, hex_code, Bound, Serials};
use crate::{cards, stoplist};
use std::collections::BTreeSet;
use std::fmt::Write as _;

/// Every binding's name and the key it holds (`None`: not one the gate would take).
fn bindings(book: &Serials) -> Option<Vec<(String, Option<String>)>> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(book.dir).ok()? {
        let name = e.ok()?.file_name().to_string_lossy().into_owned();
        // a bind cut short leaves its temporary name; it lets nobody in
        if name.starts_with(".tmp-") {
            continue;
        }
        // the gate's own reading decides: owner, mode, one line
        let key = Some(&name)
            .filter(|n| hex_code(n))
            .and_then(|n| book.held(n))
            .filter(|k| book.look(&name, k) == Bound::Same);
        out.push((name, key));
    }
    out.sort();
    Some(out)
}

/// One binding: the card is there with the same key, and a plan of it would be let through.
fn one(at: &At, serial: &str, key: Option<&str>, now: u64) -> Result<cards::Who, &'static str> {
    let key = key.ok_or("binding_unread")?;
    let card = at.cards.card(serial).ok_or("card_unknown")?;
    if card.key != key {
        return Err("other_key");
    }
    let computer = at
        .cards
        .computer(&card.computer)
        .ok_or("computer_unknown")?;
    let who = cards::who_planned(&at.cards, serial, &computer.customer, now)?;
    if who.computer.role == "owner" {
        let p = Planned {
            customer: computer.customer,
            serial: serial.to_owned(),
            code: None,
            signed: true,
            member: None,
        };
        cardcall::planned(at, &p, now)?;
    }
    Ok(who)
}

pub fn all(at: &At, book: &Serials, now: u64) -> (String, u8) {
    let mut out = String::new();
    let Some(found) = bindings(book) else {
        return ("bad - bindings_unread\ncards 0 bad 1\n".to_owned(), 1);
    };
    match stoplist::read(&at.cards.stopped) {
        Err(e) => {
            let _ = writeln!(out, "bad - {}", e.word());
        }
        Ok(s) if s.half_full() => out.push_str("note the stopped list is half full\n"),
        Ok(_) => {}
    }
    let (mut bad, mut customers) = (0usize, BTreeSet::new());
    for (serial, key) in &found {
        match one(at, serial, key.as_deref(), now) {
            Ok(w) => {
                let end = w.computer.end.min(w.card.cert_end);
                let (c, id) = (&w.computer.customer, &w.computer.id);
                let _ = writeln!(out, "ok {serial} {c} {id} end={end}");
                customers.insert((c.clone(), w.tenant));
            }
            Err(why) => {
                bad += 1;
                // a name that is not a serial is not printed as it is
                let s = if hex_code(serial) { serial } else { "-" };
                let _ = writeln!(out, "bad {s} {why}");
            }
        }
    }
    for (customer, tenant) in &customers {
        let Some((mine, _)) = gate::own_table(at.tables, customer, at.rule) else {
            bad += 1;
            let _ = writeln!(out, "bad - table_unread {customer}");
            continue;
        };
        for row in &mine {
            if let Err(why) = cardcall::record_is(at, row, tenant) {
                bad += 1;
                let _ = writeln!(out, "bad - {why} {customer} {}", row.code);
            }
        }
    }
    let _ = writeln!(out, "cards {} bad {bad}", found.len());
    (out, u8::from(bad > 0 || found.is_empty()))
}

pub fn cmd(args: &[String]) -> Result<u8, String> {
    if args != ["--all"] {
        return Err("card-check --all".to_owned());
    }
    let uid = crate::site_operation_worker::store_uid()?;
    let (out, rc) = all(
        &cardcall::host(uid),
        &Serials::live(uid),
        crate::probe::unix_now(),
    );
    print!("{out}");
    Ok(rc)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::cardcall::tests::{Host, NOW, SERIAL};
    use crate::stoplist::tests::{FP_A, FP_B};
    use crate::stoplist::Kind;
    use std::fs;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    fn bind(h: &Host, serial: &str, key: &str) {
        let dir = h.0 .0.join("gate/serials");
        fs::create_dir_all(&dir).unwrap();
        for d in [h.0 .0.join("gate"), dir.clone()] {
            fs::set_permissions(d, fs::Permissions::from_mode(0o700)).unwrap();
        }
        fs::write(dir.join(serial), format!("{key}\n")).unwrap();
        fs::set_permissions(dir.join(serial), fs::Permissions::from_mode(0o600)).unwrap();
    }

    fn check(h: &Host, now: u64) -> (String, u8) {
        let dir = h.0 .0.join("gate/serials");
        let book = Serials {
            dir: &dir,
            owner_uid: fs::metadata(&h.0 .0).unwrap().uid(),
            bind_new: false,
        };
        h.with(|at| all(at, &book, now))
    }

    #[test]
    fn every_binding_needs_its_card() {
        let h = Host::new();
        h.owner_key(1);
        // no folder, then an empty one: nothing was shown to be right
        assert_eq!(check(&h, NOW).1, 1);
        bind(&h, SERIAL, FP_A);
        let good = format!(
            "ok {SERIAL} acmetrade c-00000000000000aa end={}\ncards 1 bad 0\n",
            NOW + 500
        );
        assert_eq!(check(&h, NOW), (good, 0));
        bind(&h, "00000000000000ff", FP_B);
        let (out, rc) = check(&h, NOW);
        assert_eq!(rc, 1);
        assert!(
            out.contains("bad 00000000000000ff card_unknown\n") && out.ends_with("cards 2 bad 1\n"),
            "reason: {out}"
        );
        let dir = h.0 .0.join("gate/serials");
        fs::remove_file(dir.join("00000000000000ff")).unwrap();
        fs::remove_file(dir.join(SERIAL)).unwrap();
        assert_eq!(check(&h, NOW), ("cards 0 bad 0\n".to_owned(), 1));
    }

    /// The folder is the gate account's: what it may put there neither holds root up nor is read.
    #[test]
    fn a_link_or_a_pipe_in_the_gates_folder_is_only_unread() {
        let h = Host::new();
        h.owner_key(1);
        bind(&h, SERIAL, FP_A);
        let p = h.0 .0.join("gate/serials").join(SERIAL);
        let unread = format!("bad {SERIAL} binding_unread\ncards 1 bad 1\n");
        // a link to a file that would be taken
        let good = h.0 .0.join("good");
        fs::rename(&p, &good).unwrap();
        std::os::unix::fs::symlink(&good, &p).unwrap();
        assert_eq!(check(&h, NOW), (unread.clone(), 1), "reason: link");
        fs::remove_file(&p).unwrap();
        std::os::unix::fs::symlink("/dev/zero", &p).unwrap();
        assert_eq!(check(&h, NOW), (unread.clone(), 1), "reason: device");
        fs::remove_file(&p).unwrap();
        let made = std::process::Command::new("mkfifo")
            .args(["-m", "600"])
            .arg(&p)
            .status();
        assert!(made.unwrap().success());
        assert_eq!(check(&h, NOW), (unread.clone(), 1), "reason: pipe");
        // longer than a fingerprint, its first bytes one
        fs::remove_file(&p).unwrap();
        bind(&h, SERIAL, &format!("{FP_A}\n{}", "x".repeat(4096)));
        assert_eq!(check(&h, NOW), (unread, 1), "reason: long");
    }

    /// Anything that would turn the card away is found here first.
    #[test]
    fn what_would_turn_a_card_away_is_named() {
        let says = |h: &Host, now: u64, word: &str| {
            let (out, rc) = check(h, now);
            assert!(rc == 1 && out.contains(word), "reason: {word}: {out}");
        };
        let new = || {
            let h = Host::new();
            h.owner_key(1);
            bind(&h, SERIAL, FP_A);
            h
        };
        let h = new();
        bind(&h, SERIAL, FP_B);
        says(&h, NOW, "other_key");
        fs::set_permissions(
            h.0 .0.join("gate/serials").join(SERIAL),
            fs::Permissions::from_mode(0o644),
        )
        .unwrap();
        says(&h, NOW, "binding_unread");
        says(&new(), NOW + 500, "computer_ended");
        let h = new();
        h.card("owner");
        says(&h, NOW, "other_owner_key");
        let h = new();
        h.member(serde_json::json!(["viewer"]), serde_json::json!("tenant"));
        says(&h, NOW, "role_forbidden");
        let h = new();
        h.with(|at| {
            let what = [(Kind::Serial, SERIAL.to_owned())];
            stoplist::add(&at.cards.stopped, NOW, &what, "ref-1")
        })
        .unwrap();
        says(&h, NOW, "serial_stopped");
        let h = new();
        fs::remove_file(h.0 .0.join("stopped").join(stoplist::LIST)).unwrap();
        says(&h, NOW, "stopped_list_unread");
        let h = new();
        h.record("sites/s-abcd23.json", "t-bbb");
        says(&h, NOW, "bad - record_of_another acmetrade abcd2345\n");
    }
}
