#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the harness polls on a plain sleep
#![cfg(unix)]

//! r21d (5b560 12-11, 第 11 格): a 管理網站 seat's own token reaches its site tools. aibd's start
//! gives a site seat a host-only token (`seat_token::issue_mode(seat, "site")`, seats.rs
//! start_session), and the host seat gate refused every act outside the host seat's six with
//! `host_seat_tools_only` before the site seat gate was asked: `site_list` / `site_status` /
//! `site_push_list` never ran from a real site seat. Here, through aibd's own door:
//! - the bound seat's token: `site_list` is 200 with its one site; an act outside the site list
//!   (`host_exec`, `seat_send`) is 403 `site_seat_tools_only`; the token still reaches nothing
//!   but `POST /act` (`GET /seats` 403);
//! - a site seat an older aibd opened (its site kept, no grant): `site_list` is refused
//!   `site_not_bound` by the site tools themselves, not `host_seat_tools_only`;
//! - the page's 重開 of the bound seat passes the page gate (`PageOwner::Site`, not `no_mode`)
//!   and reaches the seat's start, where the host is asked; the token the next start gives
//!   reaches `site_list` again and the earlier one is gone.
//!
//! What is real and what stands in. Real: aibd (the harness daemon), the guard, both act gates,
//! `site_seat::seat_act` with `site_bind::may_now`, the page pairing, `seat_restart` through
//! `repos::dgrs_restart_gate` and `revive::restart` into `seats::start_session`. Stand-ins, as
//! `site_bind_page.rs` does:
//! - the seat record and its grant are written as the page's open writes them (seats.rs: the
//!   store's seat with mode `site` in its own `seat-work/<seat>` folder, then
//!   `site_seat::set_seat_held` + `site_bind::keep`), the grant from `site_bind::offer` with a
//!   signature the test owner's `verify` takes. The page's own open cannot be walked: before any
//!   window it asks the host (`seats::site_open_check` → `ez2_host::site_on_card` →
//!   `ez2_host::gate_read`), which runs `/usr/bin/ssh` (`test_host_web::programs`, a fixed path)
//!   to the Ez2 entry; no test host answers there.
//! - the seat's token is issued with `seat_token::tokens().issue_mode(seat, "site")`, the very
//!   call of aibd's start (seats.rs start_session, `S89-talk-1`), not `issue`. aibd's own start
//!   of a site seat never gets that far in a test: its first step is `site_bind::start`, which
//!   asks the same host through the same ssh (`site_bind::host_says`). Missing seam: a test hook
//!   for the host's answer at start (`site_bind::start_by` takes one, but `start_session` calls
//!   `site_bind::start`), or a settable ssh program in `test_host_web::programs`. With either,
//!   the restart below would start the seat and the provider's `AIB_SEAT_TOKEN_FILE` (the fake writes
//!   it to `fake-provider-env.log` in the seat's folder) would be the token used here.
//! - the customer's owner card is a row in `<data>/ez2host/hosts.json` with no endpoint file:
//!   `site_list` needs the card only (`Need::Card`, no host asked), and a start's host ask ends at
//!   `ez2_no_endpoint`, which is how the restart is seen to reach the host step.
//!
//! Its own binary: the owner is set once, before aibd starts.

#[path = "support/seat_input_harness.rs"]
mod harness;
use aib_store::{NewEvent, Seat, SeatMeta, Store};
use harness::{data_path, Daemon, Reply};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

/// Says yes to every window, counts them, and takes the test grant's signature as the owner's.
struct Yes(Arc<AtomicUsize>);

impl aibd::touch::Presence for Yes {
    fn ask(&self, _reason: &str, _msg: &[u8]) -> Result<(), &'static str> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
    fn verify(&self, _msg: &[u8], sig: &[u8]) -> bool {
        sig == SIG
    }
}

/// Lets every window open.
struct Open;

impl aibd::owner_ok::WindowGate for Open {
    fn open(&self) -> Result<(), &'static str> {
        Ok(())
    }
    fn closed(&self, _yes: bool) {}
}

const AT: &str = "2026-12-11T00:00:00.000Z";
/// The signature the test owner's key "made" on the bound seat's grant.
const SIG: &[u8] = &[7, 7, 7];
/// The bound seat, and the seat an older aibd opened (its site kept, no grant).
const BOUND: &str = "seat_siter21d";
const OLDER: &str = "seat_siteold";
/// A plain work seat of the same cabin: the seat a letter from a site seat would reach.
const PLAIN: &str = "seat_plainr21d";
const SITE: &str = "abcd2345";
const DOMAIN: &str = "shop.flower.example";
const CUSTOMER: &str = "first";

async fn act(d: &Daemon, cred: &str, body: Value) -> Reply {
    d.call("POST", "/api/v1/act", Some(cred), Some(&body.to_string()))
        .await
}

/// The seat's own folder, as aibd names it (`seats::seat_home` under the data folder's
/// `sessions`): a site seat's record must name it, or its tools are `site_seat_folder`.
fn own_folder(data: &Path, seat: &str) -> PathBuf {
    let home = aibd::seats::seat_home(&data.join("sessions"), seat);
    std::fs::create_dir_all(&home).unwrap();
    home
}

/// A 管理網站 seat's record as the page's open writes it: mode `site`, in its own folder, the
/// harness's persona (so a restart finds it).
fn site_seat(store: &Store, id: &str, cwd: &Path) {
    seat_of_mode(store, id, cwd, aibd::site_seat::MODE);
}

/// A seat's record with its mode, in its own folder.
fn seat_of_mode(store: &Store, id: &str, cwd: &Path, mode: &str) {
    store
        .create_seat_with_meta(
            Seat {
                seat_id: id.into(),
                name: id.into(),
                state: "CREATED".into(),
                revision: 1,
                created_at: AT.into(),
                updated_at: AT.into(),
            },
            SeatMeta {
                seat_id: id.into(),
                provider: "claude".into(),
                role: None,
                cwd: cwd.to_str().unwrap().into(),
                model: None,
                model_pinned: false,
                resume_id: None,
                project_uid: None,
                persona_uid: Some("un0eba".into()),
                brain_route: None,
                updated_at: AT.into(),
                mode: Some(mode.into()),
                axis_id: None,
                cabin: None,
            },
            NewEvent {
                event_id: format!("ev_{id}"),
                aggregate_type: "seat".into(),
                aggregate_id: id.into(),
                sequence: 1,
                event_type: "seat.created".into(),
                correlation_id: None,
                occurred_at: AT.into(),
                payload: json!({}),
            },
            None,
            201,
            json!({}),
        )
        .unwrap();
}

fn held() -> aibd::site_seat::Held {
    aibd::site_seat::Held {
        customer: CUSTOMER.into(),
        site: SITE.into(),
        domain: DOMAIN.into(),
    }
}

/// What the open keeps after the owner's yes (seats.rs, before the seat starts): the site its
/// tools take, then the signed grant.
fn bind(data: &Path, seat: &str) {
    let (grant, ask) =
        aibd::site_bind::offer(&held(), "claude", Some(seat), "page:r21d".into(), 1).unwrap();
    let kept = aibd::site_bind::Kept {
        grant,
        ticket: "t-r21d".into(),
        resource: ask.resource,
        by: ask.by,
        sig: SIG.to_vec(),
    };
    aibd::site_seat::set_seat_held(data, seat, &held()).unwrap();
    aibd::site_bind::keep(data, &kept).unwrap();
}

/// The customer's owner card on this computer, unexpired; no endpoint file (no host is reached).
fn owner_card(data: &Path) {
    let dir = data.join(aibd::ez2_host::DIR);
    std::fs::create_dir_all(&dir).unwrap();
    let rows = json!([{
        "id": "z_a", "code": "0a1b2c3d4e5f6071", "customer": CUSTOMER, "role": "owner",
        "key_id": "ez2s-0a1b2c3d4e5f6071-test", "expires_at": 4_102_444_800_u64, "ca_fp": "",
    }]);
    std::fs::write(dir.join("hosts.json"), rows.to_string()).unwrap();
}

/// The acts outside a site seat's list, the letter first: a letter to a plain seat is the line
/// out that matters (afb95 r21d add1); then the host seat's own tool. Each is asserted on its own.
fn outside() -> [Value; 2] {
    [
        json!({"type": "seat_send", "to": PLAIN, "text": "r21d-words"}),
        json!({"type": "host_exec", "host": "mh_r21d", "command": "uptime"}),
    ]
}

/// The token reaches its site tools and nothing else.
async fn reaches_its_site_tools(d: &Daemon, token: &str, when: &str) {
    let r = act(d, token, json!({"type": "site_list"})).await;
    assert_ne!(
        r.json["code"], "host_seat_tools_only",
        "reason: site_tools_refused_as_host_{when} {}",
        r.body
    );
    assert_eq!(r.code, 200, "reason: site_list_failed_{when} {}", r.body);
    assert_eq!(
        r.json["sites"][0]["site"], SITE,
        "reason: site_list_other_site_{when} {}",
        r.body
    );
    for body in outside() {
        let r = act(d, token, body.clone()).await;
        assert_eq!(
            r.code, 403,
            "reason: outside_act_let_by_{when} {body} {}",
            r.body
        );
        assert_eq!(
            r.json["code"], "site_seat_tools_only",
            "reason: outside_act_other_answer_{when} {body} {}",
            r.body
        );
    }
    // the owner's-words reads a host seat keeps are a site seat's too
    let r = act(d, token, json!({"type": "message_inbox"})).await;
    assert_eq!(r.code, 200, "reason: inbox_refused_{when} {}", r.body);
    // the guard: a site seat's token is host-only, /act alone
    let r = d.call("GET", "/api/v1/seats", Some(token), None).await;
    assert_eq!(
        r.code, 403,
        "reason: site_token_listed_seats_{when} {}",
        r.body
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_site_seats_own_token_reaches_its_site_tools_and_nothing_else() {
    let n = Arc::new(AtomicUsize::new(0));
    aibd::owner_ok::set_presence(Arc::new(Yes(n.clone())), Arc::new(Open));
    let dir = Box::leak(Box::new(tempfile::tempdir().unwrap()));
    std::env::set_var("CLAUDE_CONFIG_DIR", dir.path().join("claude-config"));
    // aibd's own data folder (the harness keeps it there and links `<dir>/data` to it)
    let data = data_path(dir.path());
    std::fs::create_dir_all(&data).unwrap();
    let (bound_home, older_home) = (own_folder(&data, BOUND), own_folder(&data, OLDER));
    {
        let store = Store::open(&data.join("aibd.sqlite")).unwrap();
        site_seat(&store, BOUND, &bound_home);
        site_seat(&store, OLDER, &older_home);
        let plain_home = own_folder(&data, PLAIN);
        seat_of_mode(&store, PLAIN, &plain_home, "safe");
    }
    bind(&data, BOUND);
    // an older aibd kept the seat's site and wrote no grant
    aibd::site_seat::set_seat_held(&data, OLDER, &held()).unwrap();
    owner_card(&data);
    let d = Daemon::start(dir.path()).await;
    let page = d.page(true).await;

    // the token aibd's start gives a site seat (seats.rs start_session: issue_mode by its mode;
    // see the file's head for why the start itself cannot run here)
    let first = aibd::seat_token::tokens()
        .issue_mode(BOUND, aibd::site_seat::MODE)
        .unwrap();
    reaches_its_site_tools(&d, &first, "first").await;

    // a seat opened by an older aibd: its tools say it is not bound, not that it is a host seat
    let older = aibd::seat_token::tokens()
        .issue_mode(OLDER, aibd::site_seat::MODE)
        .unwrap();
    let r = act(&d, &older, json!({"type": "site_list"})).await;
    assert_ne!(
        r.json["code"], "host_seat_tools_only",
        "reason: older_seat_refused_as_host {}",
        r.body
    );
    assert_eq!(
        r.json["code"], "site_not_bound",
        "reason: older_seat_not_site_not_bound {} {}",
        r.code, r.body
    );

    // the page's 重開: past the page gate (a site seat's owner signed its right once: no ask, no
    // no_mode) and into the seat's start, which asks the host about the right: no endpoint here
    let r = act(
        &d,
        &page,
        json!({"type": "seat_restart", "seat_id": BOUND, "idem_key": "r21d-restart-1"}),
    )
    .await;
    for word in [
        "no_mode",
        "host_seat_tools_only",
        "seat_running",
        "seat_not_found",
    ] {
        assert_ne!(
            r.json["code"], word,
            "reason: restart_refused_before_start {word} {}",
            r.body
        );
    }
    assert!(
        r.code == 409
            && r.json["code"] == "restart_refused"
            && r.json["message"] == "ez2_no_endpoint",
        "reason: restart_not_at_the_host_step {} {}",
        r.code,
        r.body
    );
    assert_eq!(
        n.load(Ordering::SeqCst),
        0,
        "reason: restart_asked_the_owner"
    );

    // the token a start that went on would give (a new one each start): the earlier is gone,
    // the new one reaches the site tools as the first did
    let second = aibd::seat_token::tokens()
        .issue_mode(BOUND, aibd::site_seat::MODE)
        .unwrap();
    let r = act(&d, &first, json!({"type": "site_list"})).await;
    assert_eq!(r.code, 401, "reason: earlier_token_still_works {}", r.body);
    reaches_its_site_tools(&d, &second, "second").await;
}
