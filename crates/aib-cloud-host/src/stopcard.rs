// SPDX-License-Identifier: Apache-2.0
//! Stopping one host card (DESIGN-card-revoke r4 §3a):
//!
//! ```text
//! stop card <serial> --computer <c-…> --customer <word> (--ref <word> | --list)
//! ```
//! 1. its `serial` line on the stopped list, read back: from then on the gate lets nobody in on it;
//! 2. only then its binding at the gate taken out, so that a host put back to a version that reads
//!    no list does not let it in either. Never the other way round.
//!
//! The binding is taken out only when the card's file names the sheet's computer and that
//! computer's file the sheet's customer: a serial one letter off is somebody else's card. Then the
//! list is written all the same (that card is stopped too, and nothing takes a line off the list),
//! the binding stays, and it ends with 8 so the sheet stops. A serial the host has no card of is
//! listed too (a card registered later is refused by its line) and ends with 4, never 0: the real
//! one may still be open.
//!
//! Another card of the same computer, and the customer's SSH keys, are not touched. Run again with
//! the same sheet it writes no line twice and ends what was left.
//!
//! `stop computer` and `stop member` stop every card of the computers that go with them
//! ([`stop_cards_of`], §3b): their serials in one write, then each binding. A card's file that is
//! not read may be theirs: it is named and ends with 8, never taken for none. Run again, the same
//! command ends what was left; `stop resume` does not take bindings out. Linux host only; nothing
//! here is for Windows.

use crate::cards::{Card, Computer};
use crate::cardwrite::Bind;
use crate::gate::{hex_code, name_ok, Bound};
use crate::stoplist::{computer_ok, Kind, Stopped};
use crate::stopwhom::{computers_of_whom, Whom, WhomHost};

/// What a card's stop needs of the host.
pub trait CardHost {
    /// The card's file; `Ok(None)` when there is none, `Err` when one is there and is not read.
    fn card(&self, serial: &str) -> Result<Option<Card>, String>;
    /// The computer's file, the same way.
    fn computer_file(&self, id: &str) -> Result<Option<Computer>, String>;
    fn stopped_list(&self) -> Result<Stopped, String>;
    /// The serial of every card there is a file of.
    fn serials(&self) -> Result<Vec<String>, String>;
    /// Lines on the stopped list, read back.
    fn list_rows(&mut self, rows: &[(Kind, String)], why: &str) -> Result<(), String>;
    /// The same, and sshd's list of revoked keys made again under the list's lock
    /// ([`crate::revokedkeys::remake`]): `Ok(Err(word))` the lines are there and that list is not.
    fn list_lost(
        &mut self,
        rows: &[(Kind, String)],
        why: &str,
    ) -> Result<Result<(), String>, String>;
}

/// What the sheet says the card is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sheet {
    pub serial: String,
    pub computer: String,
    pub customer: String,
}

impl Sheet {
    /// `None` when a part is out of shape.
    pub fn of(serial: &str, computer: &str, customer: &str) -> Option<Sheet> {
        (hex_code(serial) && computer_ok(computer) && name_ok(customer)).then(|| Sheet {
            serial: serial.to_owned(),
            computer: computer.to_owned(),
            customer: customer.to_owned(),
        })
    }
}

/// What the host's files say of the sheet's card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// The card, its computer and customer as the sheet says.
    Card(Card),
    /// No card of that serial on this host.
    Unknown,
    /// A file is there and could not be read.
    Unread(String),
    /// The card is somebody else's, or its computer: what the files say instead.
    NotAsSheet(String),
}

/// How far one card's stop came.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardEnded {
    pub serial: String,
    pub found: Found,
    /// The `serial` line is on the list.
    pub listed: bool,
    /// The gate: `free` nothing bound to it, `same` still bound to its key, `other` to another
    /// key or the book is not to be trusted, `None` not looked at.
    pub bound: Option<&'static str>,
    /// Why it is not done, the first of it.
    pub why: Option<String>,
}

impl CardEnded {
    /// 0 listed and nothing bound, 4 listed and no such card here, 8 not all of it.
    pub fn exit_code(&self) -> u8 {
        match (&self.why, &self.found) {
            (Some(_), _) => 8,
            (None, Found::Unknown) => 4,
            (None, _) => 0,
        }
    }

    pub fn state(&self) -> &'static str {
        match self.exit_code() {
            0 => "done",
            4 => "unknown",
            _ => "may_get_in",
        }
    }

    pub fn json(&self) -> serde_json::Value {
        let (found, said) = match &self.found {
            Found::Card(c) => ("card", Some(c.computer.clone())),
            Found::Unknown => ("unknown", None),
            Found::Unread(w) => ("unread", Some(w.clone())),
            Found::NotAsSheet(w) => ("not_as_sheet", Some(w.clone())),
        };
        serde_json::json!({
            "serial": self.serial, "state": self.state(), "found": found, "said": said,
            "listed": self.listed, "bound": self.bound, "why": self.why,
        })
    }
}

/// Reads the card's file and its computer's, and holds them to the sheet.
pub fn look(host: &dyn CardHost, sheet: &Sheet) -> Found {
    let card = match host.card(&sheet.serial) {
        Err(w) => return Found::Unread(w),
        Ok(None) => return Found::Unknown,
        Ok(Some(c)) => c,
    };
    if card.computer != sheet.computer {
        return Found::NotAsSheet(format!("computer {}", card.computer));
    }
    match host.computer_file(&card.computer) {
        Err(w) => Found::Unread(w),
        Ok(None) => Found::NotAsSheet("no_computer_file".to_owned()),
        Ok(Some(m)) if m.customer != sheet.customer => {
            Found::NotAsSheet(format!("customer {}", m.customer))
        }
        Ok(Some(_)) => Found::Card(card),
    }
}

fn bound_word(b: Bound) -> &'static str {
    match b {
        Bound::Free => "free",
        Bound::Same => "same",
        Bound::No => "other",
    }
}

/// `--list`: what would be done, nothing written.
pub fn show(host: &dyn CardHost, bind: Result<&dyn Bind, &str>, sheet: &Sheet) -> CardEnded {
    let found = look(host, sheet);
    let bound = match (&found, bind) {
        (Found::Card(c), Ok(b)) => Some(bound_word(b.look(&c.serial, &c.key))),
        _ => None,
    };
    let why = match &found {
        Found::Unread(w) => Some(format!("unread:{w}")),
        Found::NotAsSheet(w) => Some(format!("not_as_sheet:{w}")),
        _ => None,
    };
    CardEnded {
        serial: sheet.serial.clone(),
        listed: host.stopped_list().is_ok_and(|l| l.serial(&sheet.serial)),
        found,
        bound,
        why,
    }
}

/// The card's line on the list first, then its binding.
pub fn stop_card(
    host: &mut dyn CardHost,
    bind: Result<&dyn Bind, &str>,
    sheet: &Sheet,
    why: &str,
) -> CardEnded {
    let mut e = CardEnded {
        serial: sheet.serial.clone(),
        found: Found::Unknown,
        listed: false,
        bound: None,
        why: None,
    };
    if let Err(w) = host.list_rows(&[(Kind::Serial, sheet.serial.clone())], why) {
        // its binding stays: a line that is not there is not to be stood in for
        e.found = look(host, sheet);
        e.why = Some(format!("unlisted:{w}"));
        return e;
    }
    e.listed = true;
    e.found = look(host, sheet);
    let card = match &e.found {
        Found::Card(c) => c.clone(),
        Found::Unknown => return e,
        Found::Unread(w) => {
            e.why = Some(format!("unread:{w}"));
            return e;
        }
        Found::NotAsSheet(w) => {
            e.why = Some(format!("not_as_sheet:{w}"));
            return e;
        }
    };
    match unbind(bind, &card) {
        Ok(b) => e.bound = Some(b),
        Err((b, w)) => {
            e.bound = b;
            e.why = Some(w);
        }
    }
    e
}

/// The cards of the computers that go with `whom`; one whose file is not read is there as
/// [`Found::Unread`], and so is a folder or a computer that could not be read.
pub fn cards_of<H: CardHost + WhomHost>(host: &H, whom: &Whom) -> Vec<CardEnded> {
    let unread = |serial: &str, w: String| CardEnded {
        serial: serial.to_owned(),
        found: Found::Unread(w.clone()),
        listed: false,
        bound: None,
        why: Some(format!("unread:{w}")),
    };
    let (computers, left) = computers_of_whom(host, whom);
    let mut out: Vec<CardEnded> = left.into_iter().map(|w| unread("", w)).collect();
    let serials = match host.serials() {
        Ok(s) => s,
        Err(w) => {
            out.push(unread("", w));
            return out;
        }
    };
    for s in serials {
        match host.card(&s) {
            Ok(Some(c)) if computers.contains(&c.computer) => out.push(CardEnded {
                serial: s,
                found: Found::Card(c),
                listed: false,
                bound: None,
                why: None,
            }),
            Ok(_) => {}
            Err(w) => out.push(unread(&s, w)),
        }
    }
    out
}

/// `--list`: the cards that would go, and how each is bound.
pub fn show_cards_of<H: CardHost + WhomHost>(
    host: &H,
    bind: Result<&dyn Bind, &str>,
    whom: &Whom,
) -> Vec<CardEnded> {
    let list = host.stopped_list().ok();
    let mut cards = cards_of(host, whom);
    for e in &mut cards {
        e.listed = list.as_ref().is_some_and(|l| l.serial(&e.serial));
        if let (Found::Card(c), Ok(b)) = (&e.found, bind) {
            e.bound = Some(bound_word(b.look(&c.serial, &c.key)));
        }
    }
    cards
}

/// Every card of the computers that go with `whom`: the serials in one write, then each binding.
pub fn stop_cards_of<H: CardHost + WhomHost>(
    host: &mut H,
    bind: Result<&dyn Bind, &str>,
    whom: &Whom,
    why: &str,
) -> Vec<CardEnded> {
    let mut cards = cards_of(host, whom);
    let rows: Vec<(Kind, String)> = cards
        .iter()
        .filter(|e| matches!(e.found, Found::Card(_)))
        .map(|e| (Kind::Serial, e.serial.clone()))
        .collect();
    if rows.is_empty() {
        return cards;
    }
    if let Err(w) = host.list_rows(&rows, why) {
        for e in cards.iter_mut().filter(|e| e.why.is_none()) {
            e.why = Some(format!("unlisted:{w}"));
        }
        return cards;
    }
    for e in cards.iter_mut() {
        let Found::Card(c) = &e.found else {
            continue;
        };
        e.listed = true;
        match unbind(bind, c) {
            Ok(b) => e.bound = Some(b),
            Err((b, w)) => {
                e.bound = b;
                e.why = Some(w);
            }
        }
    }
    cards
}

/// The connection keys of the cards found, once each.
pub fn keys_of(cards: &[CardEnded]) -> Vec<String> {
    let mut keys: Vec<String> = cards
        .iter()
        .filter_map(|e| match &e.found {
            Found::Card(c) => Some(c.key.clone()),
            _ => None,
        })
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

/// Every other computer's card of one of `keys`: who is shut out with a lost computer, since a
/// `key` line stops the key on every card (DESIGN-card-revoke r4 §2, §3c). A card's file that is
/// not read is said too.
pub fn shared_with<H: CardHost>(host: &H, keys: &[String], id: &str) -> Vec<serde_json::Value> {
    let serials = match host.serials() {
        Ok(s) => s,
        Err(w) => return vec![serde_json::json!({ "unread": w })],
    };
    let mut out = Vec::new();
    for s in serials {
        match host.card(&s) {
            Ok(Some(c)) if c.computer != id && keys.contains(&c.key) => {
                let customer = host
                    .computer_file(&c.computer)
                    .ok()
                    .flatten()
                    .map(|m| m.customer);
                out.push(serde_json::json!({
                    "serial": s, "computer": c.computer, "customer": customer,
                }));
            }
            Ok(_) => {}
            Err(w) => out.push(serde_json::json!({ "serial": s, "unread": w })),
        }
    }
    out
}

/// The binding out and read back; the word of what was there.
#[allow(clippy::type_complexity)]
fn unbind(
    bind: Result<&dyn Bind, &str>,
    c: &Card,
) -> Result<&'static str, (Option<&'static str>, String)> {
    let b = bind.map_err(|w| (None, format!("gate_account:{w}")))?;
    match b.look(&c.serial, &c.key) {
        Bound::Free => Ok("free"),
        Bound::No => Err((Some("other"), "bound_otherwise".to_owned())),
        Bound::Same => {
            if b.unbind(&c.serial, &c.key) && b.look(&c.serial, &c.key) == Bound::Free {
                Ok("same")
            } else {
                Err((Some("same"), "binding_kept".to_owned()))
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::stoplist::tests::{FP_A, FP_B};
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    const SERIAL: &str = "00000000000000aa";
    const OFF: &str = "00000000000000ab";
    const OFF2: &str = "00000000000000ad";
    const C1: &str = "c-00000000000000c1";
    const C2: &str = "c-00000000000000c2";

    /// The host's files, the list and the gate's book, in memory.
    #[derive(Default)]
    struct Fake {
        cards: BTreeMap<String, Result<Card, String>>,
        computers: BTreeMap<String, Computer>,
        list: Vec<(Kind, String)>,
        unlistable: bool,
        book: RefCell<BTreeMap<String, String>>,
        stuck: bool,
        /// What happened, in order.
        done: RefCell<Vec<String>>,
    }

    fn card(serial: &str, computer: &str, key: &str) -> Card {
        Card {
            serial: serial.to_owned(),
            computer: computer.to_owned(),
            key: key.to_owned(),
            ca: FP_B.to_owned(),
            cert_end: 1,
        }
    }

    fn computer(id: &str, customer: &str) -> Computer {
        Computer {
            id: id.to_owned(),
            customer: customer.to_owned(),
            member: "m-01".to_owned(),
            role: "owner".to_owned(),
            owner: format!("sha256:{}", "0".repeat(64)),
            end: 1,
        }
    }

    /// Two cards of one key, two customers (DESIGN-card-revoke r4 §2).
    fn two() -> Fake {
        let mut f = Fake::default();
        f.cards.insert(SERIAL.into(), Ok(card(SERIAL, C1, FP_A)));
        f.cards.insert(OFF.into(), Ok(card(OFF, C2, FP_A)));
        f.computers.insert(C1.into(), computer(C1, "ez2pm"));
        f.computers.insert(C2.into(), computer(C2, "jiangneng"));
        f.book.borrow_mut().insert(SERIAL.into(), FP_A.into());
        f.book.borrow_mut().insert(OFF.into(), FP_A.into());
        f
    }

    impl CardHost for Fake {
        fn card(&self, serial: &str) -> Result<Option<Card>, String> {
            self.cards.get(serial).cloned().transpose()
        }
        fn computer_file(&self, id: &str) -> Result<Option<Computer>, String> {
            Ok(self.computers.get(id).cloned())
        }
        fn stopped_list(&self) -> Result<Stopped, String> {
            let text: String = self
                .list
                .iter()
                .map(|(_, v)| format!("7 serial {v} ref-1\n"))
                .collect();
            Stopped::parse(format!("ez2-stopped-v1\n{text}")).ok_or_else(|| "bad".into())
        }
        fn serials(&self) -> Result<Vec<String>, String> {
            Ok(self.cards.keys().cloned().collect())
        }
        fn list_lost(
            &mut self,
            rows: &[(Kind, String)],
            why: &str,
        ) -> Result<Result<(), String>, String> {
            self.list_rows(rows, why)?;
            self.done.borrow_mut().push("remake".into());
            Ok(Ok(()))
        }
        fn list_rows(&mut self, rows: &[(Kind, String)], _: &str) -> Result<(), String> {
            if self.unlistable {
                return Err("list_unwritten".into());
            }
            self.done.borrow_mut().push("list".into());
            for r in rows {
                if !self.list.contains(r) {
                    self.list.push(r.clone());
                }
            }
            Ok(())
        }
    }

    impl WhomHost for Fake {
        fn list_whom(&mut self, whom: &Whom, why: &str) -> Result<(), String> {
            self.list_rows(&[whom.row()], why)
        }
        fn computers(&self) -> Result<Vec<String>, String> {
            Ok(self.computers.keys().cloned().collect())
        }
        fn computer(&self, id: &str) -> Result<Option<Computer>, String> {
            Ok(self.computers.get(id).cloned())
        }
        fn tenant_word(&self, customer: &str) -> Option<String> {
            Some(format!("t-{customer}"))
        }
        fn whom_done(&self, _: &Whom) -> bool {
            false
        }
        fn set_whom_done(&mut self, _: &Whom) -> bool {
            true
        }
    }

    impl Bind for Fake {
        fn look(&self, serial: &str, key: &str) -> Bound {
            match self.book.borrow().get(serial) {
                None => Bound::Free,
                Some(k) if k == key => Bound::Same,
                Some(_) => Bound::No,
            }
        }
        fn bind(&self, _: &str, _: &str) -> bool {
            false
        }
        fn unbind(&self, serial: &str, _: &str) -> bool {
            self.done.borrow_mut().push("unbind".into());
            !self.stuck && self.book.borrow_mut().remove(serial).is_some()
        }
    }

    fn sheet(serial: &str, computer: &str, customer: &str) -> Sheet {
        Sheet::of(serial, computer, customer).unwrap()
    }

    fn stop(f: &mut Fake, s: &Sheet) -> CardEnded {
        let book = Fake {
            book: RefCell::new(f.book.borrow().clone()),
            stuck: f.stuck,
            ..Fake::default()
        };
        let e = stop_card(f, Ok(&book as &dyn Bind), s, "ref-1");
        *f.book.borrow_mut() = book.book.into_inner();
        f.done.borrow_mut().extend(book.done.into_inner());
        e
    }

    /// Test 1: the card is listed, then unbound; the other customer's card of the same key stays.
    #[test]
    fn a_card_is_listed_then_unbound_and_no_other() {
        let mut f = two();
        let e = stop(&mut f, &sheet(SERIAL, C1, "ez2pm"));
        assert_eq!(e.exit_code(), 0, "{e:?}");
        assert_eq!(*f.done.borrow(), ["list", "unbind"], "reason: list_first");
        assert_eq!(
            f.list,
            [(Kind::Serial, SERIAL.to_owned())],
            "reason: serial_only"
        );
        assert!(!f.book.borrow().contains_key(SERIAL), "reason: unbound");
        assert!(f.book.borrow().contains_key(OFF), "reason: other_card_kept");
        let again = stop(&mut f, &sheet(SERIAL, C1, "ez2pm"));
        assert_eq!((again.exit_code(), again.bound), (0, Some("free")));
        assert_eq!(f.list.len(), 1, "reason: no_line_twice");
    }

    /// Test 2: the binding is not taken out: 8; run again once it can be, 0.
    #[test]
    fn a_binding_kept_is_8_until_run_again() {
        let mut f = two();
        f.stuck = true;
        let e = stop(&mut f, &sheet(SERIAL, C1, "ez2pm"));
        assert_eq!((e.exit_code(), e.listed), (8, true), "{e:?}");
        assert_eq!(e.why.as_deref(), Some("binding_kept"));
        f.stuck = false;
        assert_eq!(stop(&mut f, &sheet(SERIAL, C1, "ez2pm")).exit_code(), 0);
    }

    /// Test 14: a serial one letter off is listed and is not 0; one that is another customer's
    /// card is listed and keeps its binding.
    #[test]
    fn a_serial_not_as_the_sheet_says_is_never_0() {
        let mut f = two();
        let e = stop(&mut f, &sheet("00000000000000ac", C1, "ez2pm"));
        assert_eq!((e.exit_code(), e.listed, e.state()), (4, true, "unknown"));
        for s in [
            sheet(OFF, C1, "ez2pm"),
            sheet(SERIAL, C1, "jiangneng"),
            sheet(SERIAL, C2, "ez2pm"),
        ] {
            let e = stop(&mut f, &s);
            assert_eq!(e.exit_code(), 8, "{s:?}");
            assert!(e.why.unwrap().starts_with("not_as_sheet:"), "{s:?}");
        }
        assert_eq!(f.book.borrow().len(), 2, "reason: nothing_unbound");
        assert!(!f.done.borrow().iter().any(|d| d == "unbind"));
    }

    /// The list could not be written: the binding is not touched; a card file that is not read
    /// is not taken for none.
    #[test]
    fn nothing_unbound_before_the_list() {
        let mut f = two();
        f.unlistable = true;
        let e = stop(&mut f, &sheet(SERIAL, C1, "ez2pm"));
        assert_eq!((e.exit_code(), e.listed), (8, false));
        assert!(f.done.borrow().is_empty(), "reason: list_first");
        let mut f = two();
        f.cards.insert(SERIAL.into(), Err("card_unread".into()));
        let e = stop(&mut f, &sheet(SERIAL, C1, "ez2pm"));
        assert_eq!(
            (e.exit_code(), e.listed),
            (8, true),
            "reason: unread_is_not_unknown"
        );
        assert_eq!(e.state(), "may_get_in");
    }

    /// A binding of another key is not taken out, and it is not done; without the gate's account
    /// the list is still written.
    #[test]
    fn a_binding_of_another_key_or_no_gate_is_8() {
        let mut f = two();
        f.book.borrow_mut().insert(SERIAL.into(), FP_B.into());
        let e = stop(&mut f, &sheet(SERIAL, C1, "ez2pm"));
        assert_eq!((e.exit_code(), e.bound), (8, Some("other")));
        let mut f = two();
        let e = stop_card(
            &mut f,
            Err("no_store"),
            &sheet(SERIAL, C1, "ez2pm"),
            "ref-1",
        );
        assert_eq!((e.exit_code(), e.listed), (8, true));
        assert_eq!(e.why.as_deref(), Some("gate_account:no_store"));
    }

    /// Test b: a computer's every card goes, in one write, and no card of another computer; a member's
    /// cards are those of their computers at that tenant.
    #[test]
    fn a_computer_takes_its_cards_with_it() {
        let mut f = two();
        f.cards.insert(OFF2.into(), Ok(card(OFF2, C1, FP_B)));
        f.book.borrow_mut().insert(OFF2.into(), FP_B.into());
        let book = Fake {
            book: RefCell::new(f.book.borrow().clone()),
            ..Fake::default()
        };
        let e = stop_cards_of(
            &mut f,
            Ok(&book as &dyn Bind),
            &Whom::Computer(C1.into()),
            "ref-1",
        );
        let serials: Vec<&str> = e.iter().map(|e| e.serial.as_str()).collect();
        assert_eq!(serials, [SERIAL, OFF2], "reason: its_cards_only");
        assert!(e.iter().all(|e| e.exit_code() == 0), "{e:?}");
        assert_eq!(f.done.borrow().len(), 1, "reason: one_write");
        assert_eq!(f.list.len(), 2);
        assert_eq!(
            book.book.borrow().keys().collect::<Vec<_>>(),
            [OFF],
            "reason: other_kept"
        );
        let member = Whom::Member {
            tenant: "t-jiangneng".into(),
            member: "m-01".into(),
        };
        let e = cards_of(&f, &member);
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].serial, OFF, "reason: member_at_its_tenant");
    }

    /// A card's file that is not read may be theirs: named, 8; the others are stopped all the same.
    #[test]
    fn a_card_file_unread_is_named_not_skipped() {
        let mut f = two();
        f.cards.insert(OFF2.into(), Err("card_unread".into()));
        let e = stop_cards_of(
            &mut f,
            Ok(&two() as &dyn Bind),
            &Whom::Computer(C1.into()),
            "ref-1",
        );
        let unread = e.iter().find(|e| e.serial == OFF2).unwrap();
        assert_eq!(unread.exit_code(), 8, "reason: unread_is_said");
        let ok = e.iter().find(|e| e.serial == SERIAL).unwrap();
        assert_eq!((ok.exit_code(), ok.listed), (0, true));
    }

    /// Test 7: a lost computer's keys, and the other customers whose cards have them.
    #[test]
    fn a_lost_computer_says_who_goes_with_its_key() {
        let mut f = two();
        f.cards.insert(OFF2.into(), Ok(card(OFF2, C1, FP_B)));
        let cards = cards_of(&f, &Whom::Computer(C1.into()));
        let keys = keys_of(&cards);
        assert_eq!(keys, [FP_A, FP_B], "reason: every_card_key_once");
        let also = shared_with(&f, &keys, C1);
        assert_eq!(also.len(), 1, "reason: not_its_own_cards");
        assert_eq!(also[0]["serial"], OFF);
        assert_eq!(also[0]["customer"], "jiangneng");
        assert!(shared_with(&f, &[FP_B.to_owned()], C1).is_empty());
    }

    /// `--list` writes nothing and says what it found.
    #[test]
    fn show_writes_nothing() {
        let f = two();
        let e = show(&f, Ok(&f as &dyn Bind), &sheet(SERIAL, C1, "ez2pm"));
        assert_eq!((e.exit_code(), e.bound, e.listed), (0, Some("same"), false));
        assert!(f.done.borrow().is_empty() && f.list.is_empty());
        let e = show(&f, Ok(&f as &dyn Bind), &sheet(OFF, C1, "ez2pm"));
        assert_eq!(e.exit_code(), 8);
        assert!(Sheet::of("0000000000000AA", C1, "ez2pm").is_none());
        assert!(Sheet::of(SERIAL, "c-1", "ez2pm").is_none());
    }
}
