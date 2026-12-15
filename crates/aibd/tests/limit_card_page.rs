#![allow(clippy::unwrap_used)] // test code: a panic is the failure report

//! 9ad07 12-15 (aeb5c 18:18): the limit card of a seat named GMAIL while the seat's program ran
//! Key-Ez2SHOP, and said 「已自動輪替」 for a seat whose relay waits for the owner. This reads
//! `apps/web/dist/ws.js`'s `limitCardHtml`: the account is the one `acct_list` says the
//! program started with (`seat_running`) before the book's (`seat_accounts`), and a seat in
//! `seat_relay_owner` is told to press 「立即切換」 instead.

use std::path::Path;

fn card() -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/web/dist/ws.js");
    let js = std::fs::read_to_string(p).unwrap().replace("\r\n", "\n");
    let at = js
        .find("function limitCardHtml(")
        .expect("reason: card_moved");
    js[at..at + js[at..].find("\n  }\n").unwrap()].to_owned()
}

#[test]
fn the_limit_card_names_the_running_account_and_who_switches() {
    let c = card();
    let run = c
        .find("S.ar.d.seat_running[seatId]")
        .expect("reason: running_account_not_read");
    let book = c
        .find("S.ar.d.seat_accounts[seatId]")
        .expect("reason: book_account_not_read");
    assert!(run < book, "reason: book_before_running");
    assert!(
        c.contains("S.ar.d.seat_relay_owner.includes(seatId)"),
        "reason: owner_seats_not_read"
    );
    assert!(
        c.contains("byOwner ? L.ownerTitle : L.relayTitle"),
        "reason: owner_seat_said_auto"
    );
    assert!(
        c.contains("byOwner ? L.ownerFoot : L.relayFoot"),
        "reason: owner_seat_said_auto"
    );
    assert!(
        c.contains("ownerFoot: '這一席不會自動換帳號，要你按「立即切換」才會換'"),
        "reason: owner_words_changed"
    );
}

#[test]
fn the_page_keeps_the_running_accounts_and_the_owner_seats_of_the_list() {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/web/dist/ws.js");
    let js = std::fs::read_to_string(p).unwrap();
    assert!(
        js.contains("seat_running: r && r.seat_running && typeof r.seat_running === 'object'"),
        "reason: running_accounts_dropped"
    );
    assert!(
        js.contains(
            "seat_relay_owner: r && Array.isArray(r.seat_relay_owner) ? r.seat_relay_owner : []"
        ),
        "reason: owner_seats_dropped"
    );
}
