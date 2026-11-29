//! `aib-accept-seatorder`: a seat's own account order (IFACE-seat-account-order-08de5-1128 r2;
//! council seatacct, Andy 21:27 / 21:50) accepted on a built aibd, the same on Windows and macOS
//! (the aibd integration test `seat_acct_order.rs` is Unix only).
//!
//! It starts the aibd under test on a work folder of its own (cleared environment, its own AIB
//! home: [`aib_accept::daemon`]), writes the shared fixture's fake `book.json` there with the
//! account-relay plugin on, pairs itself, and walks what the page does:
//!
//! - **S0** `acct_list` says each seat's order as `ordered_with` gives it (the fixture's rows).
//! - **S1** a seat opened with an order naming no account of the brand is refused (400
//!   `order_changed`) and no seat is made.
//! - **S2** a seat opened with its own order uses that order's first account, and the order is
//!   kept for it.
//! - **S3** a user folder page may not change it (403 `page_only`); **S4** an unknown seat is 404.
//! - **S5** every row of the fixture's `seat_acct_order` table on a codex seat (closed codes).
//! - **S6** the built-in page changes it, journalled `account.seat_ordered`; **S7** the same order
//!   again changes nothing and journals nothing; **S8** `null` goes back to the default.
//! - **S9** an archived seat's order goes with it.
//! - **S10** after all of it, the book's accounts and the brands' order are what the fixture wrote
//!   (only `seat_order` / `seats` move).
//!
//! No real account is used: the book is fake, and the seats' sessions are stopped as soon as they
//! are made. Opening a claude / codex seat does start that program if it is on the system PATH,
//! with no login and no account (every home is the run's own; 3e53b N1).
//!
//! Exit: 0 every check passed; 1 a check failed; 2 usage or a broken environment.

use aib_accept::daemon::{self, aib_home, work_root, Aibd};
use aib_accept::{aiwatch, Answer, Receipt};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "aib-accept-seatorder --aibd PATH --fixture PATH [--keep]\n  \
    --aibd     the aibd binary to accept (a build of the head under test)\n  \
    --fixture  crates/aibd/tests/fixtures/seat_acct_order.json of the same tree\n  \
    --keep     keep the work folder (aibd logs, data) and print where it is";

/// The persona the seats are opened with: aibd's built-in one (personas::BUILTIN_UID), listed
/// when there is no cards file, so the run's home needs none (andywin 23:10 persona_missing;
/// 08de5 NOTE-seatorder-accept-fakehome r1 option a). What the run's home holds, all of it:
/// the login shapes ([`LOGIN_SHAPES`]), the account-relay switch, the fixture's book; no cards
/// file. A seat that then cannot start (no program, not allowed) is a `session_error` inside a
/// 201, not a refusal: S2 on only reads HTTP codes and the book.
const PERSONA: &str = "aib000";

struct Args {
    aibd: PathBuf,
    fixture: PathBuf,
    keep: bool,
}

fn parse_args(a: &[String]) -> Result<Args, String> {
    let (mut aibd, mut fixture, mut keep) = (None, None, false);
    let mut it = a.iter();
    while let Some(x) = it.next() {
        match x.as_str() {
            "--aibd" => aibd = it.next().map(PathBuf::from),
            "--fixture" => fixture = it.next().map(PathBuf::from),
            "--keep" => keep = true,
            _ => return Err(format!("unknown argument {x}")),
        }
    }
    let abs = |p: Option<PathBuf>, what: &str| -> Result<PathBuf, String> {
        let p = p.ok_or_else(|| format!("{what} is required"))?;
        std::fs::canonicalize(&p).map_err(|e| format!("{what} {}: {e}", p.display()))
    };
    Ok(Args {
        aibd: abs(aibd, "--aibd")?,
        fixture: abs(fixture, "--fixture")?,
        keep,
    })
}

fn book_path(work: &Path) -> PathBuf {
    aib_home(work)
        .join("state")
        .join("accounts")
        .join("book.json")
}

fn read_book(work: &Path) -> Result<Value, String> {
    let b = std::fs::read(book_path(work)).map_err(|e| format!("read book: {e}"))?;
    serde_json::from_slice(&b).map_err(|e| format!("book: {e}"))
}

/// What the run's own home holds so aibd reads claude and codex as logged in (its
/// `workspace::logged_in`: `.claude.json` with an `oauthAccount` object, `.codex/auth.json`
/// there). Shapes only: no token, no account; nothing is ever sent with them (andywin 22:19,
/// ebab8 NARROW-andywin-ebab8-seatorder-accept-3bdb6d0113: without them S2 is 409
/// not_logged_in).
const LOGIN_SHAPES: [(&str, &str); 2] = [
    (
        ".claude.json",
        "{\"oauthAccount\":{\"note\":\"aib-accept fixture: a shape, no token\"}}\n",
    ),
    (
        ".codex/auth.json",
        "{\"note\":\"aib-accept fixture: a shape, no token\"}\n",
    ),
];

/// The fake book, the plugin switch and [`LOGIN_SHAPES`], in the run's own homes, before aibd
/// starts.
fn prepare(work: &Path, fixture: &Value) -> Result<(), String> {
    let book = book_path(work);
    let switches = aib_home(work)
        .join("state")
        .join("aib-plugin")
        .join("switches.json");
    let logins: Vec<PathBuf> = LOGIN_SHAPES
        .iter()
        .map(|(rel, _)| {
            rel.split('/')
                .fold(daemon::run_home(work), |p, w| p.join(w))
        })
        .collect();
    for d in [book.parent(), switches.parent()]
        .into_iter()
        .chain(logins.iter().map(|p| p.parent()))
        .flatten()
    {
        std::fs::create_dir_all(d).map_err(|e| format!("folder {}: {e}", d.display()))?;
    }
    let b = fixture.get("book").ok_or("fixture has no book")?;
    std::fs::write(&book, b.to_string()).map_err(|e| format!("write book: {e}"))?;
    for (p, (_, body)) in logins.iter().zip(LOGIN_SHAPES) {
        std::fs::write(p, body).map_err(|e| format!("write {}: {e}", p.display()))?;
    }
    std::fs::write(&switches, "{\"account-relay\":\"on\"}\n")
        .map_err(|e| format!("write switches: {e}"))
}

/// The refusal an answer carries (`reason`, else `code`).
fn reason(a: &Answer) -> &str {
    a.json["reason"]
        .as_str()
        .or_else(|| a.json["code"].as_str())
        .unwrap_or("")
}

fn want(a: &Answer, code: u16, why: &str) -> Result<String, String> {
    if a.code == code && reason(a) == why {
        Ok(format!("http {code} {why}"))
    } else {
        Err(format!(
            "want http {code} {why}, got http {} {}",
            a.code, a.json
        ))
    }
}

/// The HTTP status IFACE r2 §4 gives each refusal code.
fn status_of(code: &str) -> u16 {
    match code {
        "seat_not_found" => 404,
        "not_supported" | "order_changed" => 409,
        "page_only" => 403,
        "book_not_written" | "seat_not_read" => 500,
        _ => 400,
    }
}

fn seats_count(d: &Aibd) -> Result<usize, String> {
    let a = d.call("GET", "/api/v1/seats", None, 30)?;
    Ok(a.json["seats"].as_array().map_or(0, Vec::len))
}

fn seat_ordered_events(d: &Aibd) -> Result<usize, String> {
    let a = d.call("GET", "/api/v1/events?limit=500", None, 30)?;
    Ok(a.json["events"].as_array().map_or(0, |e| {
        e.iter()
            .filter(|e| e["type"] == "account.seat_ordered")
            .count()
    }))
}

/// Open a seat through the page; (seat id, session id) on 201.
fn open(d: &Aibd, provider: &str, order: Option<Value>, key: &str) -> Result<Answer, String> {
    let mut body = json!({"type": "seat_open", "provider": provider, "mode": "safe",
                          "persona_uid": PERSONA, "idem_key": key});
    if let Some(o) = order {
        body["account_order"] = o;
    }
    d.act(&body, 60)
}

/// Stop a session the open started (the fake book has no real account behind it).
fn stop(d: &Aibd, opened: &Answer) {
    if let Some(s) = opened.json["session"]["id"].as_str() {
        let _ = d.call("DELETE", &format!("/api/v1/sessions/{s}"), None, 30);
    }
}

fn set(seat: &str, ids: Value) -> Value {
    json!({"type": "seat_acct_order", "seat_id": seat, "ids": ids})
}

fn s0_list(d: &Aibd, fx: &Value, r: &mut Receipt) -> Result<(), String> {
    let a = d.act(&json!({"type": "acct_list"}), 30)?;
    let rows = fx["ordered_with"]
        .as_array()
        .ok_or("fixture: no ordered_with")?;
    for row in rows
        .iter()
        .filter(|w| w["seat"].as_str().is_some_and(|s| s != "s_none"))
    {
        let seat = row["seat"].as_str().unwrap_or_default();
        let got = &a.json["seat_orders"][seat]["order"];
        r.check(
            &format!("S0 acct_list {seat}"),
            if a.code == 200 && *got == row["want"] {
                Ok(format!("{got}"))
            } else {
                Err(format!(
                    "want {}, got http {} {}",
                    row["want"], a.code, a.json
                ))
            },
        );
    }
    Ok(())
}

fn run(args: &Args, work: &Path, r: &mut Receipt) -> Result<(), String> {
    let fx: Value =
        serde_json::from_slice(&std::fs::read(&args.fixture).map_err(|e| format!("fixture: {e}"))?)
            .map_err(|e| format!("fixture: {e}"))?;
    prepare(work, &fx)?;
    let mut d = Aibd::start(&args.aibd, work)?;
    r.pass("start", format!("aibd on {}", d.addr));
    r.pass("pair", d.pair()?);

    s0_list(&d, &fx, r)?;

    // S1: refused before a seat is made
    let before = seats_count(&d)?;
    let a = open(&d, "claude", Some(json!(["claude:zz"])), "aso-bad")?;
    stop(&d, &a);
    let after = seats_count(&d)?;
    r.check(
        "S1 unknown account refused",
        want(&a, 400, "order_changed").and_then(|ok| {
            if before == after {
                Ok(format!("{ok}, seats {before} → {after}"))
            } else {
                Err(format!("{ok} but seats {before} → {after}"))
            }
        }),
    );

    // S2: opened with its own order
    let a = open(&d, "claude", Some(json!(["claude:c3"])), "aso-1")?;
    stop(&d, &a);
    let seat = a.json["seat"]["seat_id"]
        .as_str()
        .ok_or_else(|| format!("open: http {} {}", a.code, a.json))?
        .to_owned();
    let b = read_book(work)?;
    r.check(
        "S2 opened with its order",
        if a.code == 201
            && b["seats"][&seat] == "claude:c3"
            && b["seat_order"][&seat] == json!(["claude:c3"])
        {
            Ok(format!("{seat} uses claude:c3, order kept"))
        } else {
            Err(format!(
                "http {}; book seats {} seat_order {}",
                a.code, b["seats"][&seat], b["seat_order"][&seat]
            ))
        },
    );

    // S3 / S4
    let user = d.pair_form("&to=user")?;
    let a = d.act_as(&user, &set(&seat, json!(["claude:first"])), 30)?;
    r.check("S3 user folder page", want(&a, 403, "page_only"));
    let a = d.act(&set("nope", json!(["claude:first"])), 30)?;
    r.check("S4 unknown seat", want(&a, 404, "seat_not_found"));

    // S5: the fixture's table on a codex seat
    let c = open(&d, "codex", None, "aso-codex")?;
    stop(&d, &c);
    match c.json["seat"]["seat_id"].as_str() {
        None => r.fail("S5 codex seat", format!("open: http {} {}", c.code, c.json)),
        Some(cs) => {
            let rows = fx["seat_acct_order"]
                .as_array()
                .ok_or("fixture: no seat_acct_order")?;
            for (i, row) in rows
                .iter()
                .enumerate()
                .filter(|(_, w)| w["provider"] == "codex")
            {
                let a = d.act(&set(cs, row["ids"].clone()), 30)?;
                let step = format!("S5 row {i} {}", row["ids"]);
                match row["code"].as_str() {
                    Some(code) => r.check(&step, want(&a, status_of(code), code)),
                    None => r.check(
                        &step,
                        if a.code == 200 && a.json["order"] == row["order"] {
                            Ok(format!("order {}", a.json["order"]))
                        } else {
                            Err(format!(
                                "want order {}, got http {} {}",
                                row["order"], a.code, a.json
                            ))
                        },
                    ),
                };
            }
            let others = rows.iter().filter(|w| w["provider"] != "codex").count();
            r.note(
                "S5",
                format!(
                    "{others} rows of other brands (not_supported) need such a seat: unit tests"
                ),
            );
        }
    }

    // S6–S8
    let n0 = seat_ordered_events(&d)?;
    let a = d.act(&set(&seat, json!(["claude:first"])), 30)?;
    let n1 = seat_ordered_events(&d)?;
    r.check(
        "S6 page changes it",
        if a.code == 200 && a.json["order"] == json!(["claude:first", "claude:c3"]) && n1 == n0 + 1
        {
            Ok(format!("order {}, one event", a.json["order"]))
        } else {
            Err(format!("http {} {}; events {n0} → {n1}", a.code, a.json))
        },
    );
    let a = d.act(&set(&seat, json!(["claude:first"])), 30)?;
    let n2 = seat_ordered_events(&d)?;
    r.check(
        "S7 same order again",
        if a.code == 200 && a.json["unchanged"] == json!(true) && n2 == n1 {
            Ok("unchanged, no event".into())
        } else {
            Err(format!("http {} {}; events {n1} → {n2}", a.code, a.json))
        },
    );
    let a = d.act(&set(&seat, Value::Null), 30)?;
    let b = read_book(work)?;
    r.check(
        "S8 null back to default",
        if a.code == 200 && b["seat_order"].get(&seat).is_none() {
            Ok("cleared".into())
        } else {
            Err(format!(
                "http {} {}; seat_order {}",
                a.code, a.json, b["seat_order"]
            ))
        },
    );

    // S9: archived
    let a = d.act(&set(&seat, json!(["claude:c3"])), 30)?;
    if a.code != 200 {
        r.fail(
            "S9 set before archive",
            format!("http {} {}", a.code, a.json),
        );
    }
    let a = d.act(
        &json!({"type": "seat_archive", "seat_id": seat, "idem_key": "aso-arch"}),
        60,
    )?;
    let b = read_book(work)?;
    r.check(
        "S9 archived seat's order goes",
        if a.code == 200 && b["seat_order"].get(&seat).is_none() {
            Ok("cleared at archive".into())
        } else {
            Err(format!(
                "http {} {}; seat_order {}",
                a.code, a.json, b["seat_order"]
            ))
        },
    );

    // S10: nothing else of the book moved
    let fb = &fx["book"];
    r.check(
        "S10 accounts and brand order untouched",
        if b["accounts"] == fb["accounts"] && b["order"] == fb["order"] {
            Ok("accounts and order as the fixture wrote them".into())
        } else {
            Err(format!("accounts {} order {}", b["accounts"], b["order"]))
        },
    );
    d.finish();
    Ok(())
}

fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    if raw.iter().any(|a| a == "-h" || a == "--help") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let args = match parse_args(&raw) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let work = work_root().join(format!("aib-accept-seatorder-{}", std::process::id()));
    if let Err(e) = daemon::home_check(&work) {
        eprintln!("refused: {e}");
        println!("ACCEPT_FAIL environment");
        return ExitCode::from(2);
    }
    if let Err(e) = std::fs::create_dir_all(&work) {
        eprintln!("work folder: {e}");
        return ExitCode::from(2);
    }
    println!(
        "aib-accept-seatorder {} os={} aibd={}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        args.aibd.display()
    );
    let mut r = Receipt::default();
    // ebab8 22:20: no real claude / codex is reached (the seats' login is a fake shape)
    let watch = match aiwatch::Watch::start() {
        Ok(w) => w,
        Err(e) => {
            eprintln!("process list: {e}");
            println!("ACCEPT_FAIL environment");
            return ExitCode::from(2);
        }
    };
    let ran = run(&args, &work, &mut r);
    let (line, none) = watch.finish().line();
    println!("{line}");
    let code = match ran {
        Err(e) => {
            r.fail("environment", e);
            2
        }
        Ok(()) => {
            if !none {
                r.fail("no AI program started", &line);
            }
            if r.failed > 0 {
                1
            } else {
                0
            }
        }
    };
    println!("{}", r.last_line());
    if args.keep || code != 0 {
        println!("kept {}", work.display());
    } else {
        let _ = std::fs::remove_dir_all(&work);
    }
    ExitCode::from(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_refusal_has_the_iface_status() {
        assert_eq!(status_of("seat_order_empty"), 400);
        assert_eq!(status_of("seat_order_duplicate"), 400);
        assert_eq!(status_of("seat_order_too_long"), 400);
        assert_eq!(status_of("order_changed"), 409);
        assert_eq!(status_of("not_supported"), 409);
        assert_eq!(status_of("seat_not_found"), 404);
    }

    #[test]
    fn the_fake_book_lands_in_the_run_s_home_only() {
        let work = std::env::temp_dir().join(format!("aso-test-{}", std::process::id()));
        let fx = json!({"book": {"accounts": [], "order": {}, "seats": {}}});
        prepare(&work, &fx).unwrap();
        assert!(book_path(&work).starts_with(&work));
        let sw = std::fs::read_to_string(
            aib_home(&work)
                .join("state")
                .join("aib-plugin")
                .join("switches.json"),
        )
        .unwrap();
        assert_eq!(sw.trim(), "{\"account-relay\":\"on\"}");
        let home = daemon::run_home(&work);
        let claude: Value =
            serde_json::from_slice(&std::fs::read(home.join(".claude.json")).unwrap()).unwrap();
        assert!(
            claude["oauthAccount"].is_object(),
            "reason: claude_not_read_logged_in"
        );
        assert!(home.join(".codex").join("auth.json").is_file());
        for (_, body) in LOGIN_SHAPES {
            let low = body.to_ascii_lowercase();
            assert!(
                !low.contains("access") && !low.contains("refresh") && !low.contains("key"),
                "reason: shape_holds_a_credential_name {body}"
            );
        }
        let _ = std::fs::remove_dir_all(&work);
    }
}
