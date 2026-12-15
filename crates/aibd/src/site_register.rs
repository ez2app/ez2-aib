//! act `site_first_register {code, ticket?}` (IFACE-site-first-6770f-1128 r1 §二; 3e53b 22:1x
//! pre-read M1 / L1–L3): the test container the signed open-a-site sheet made becomes a
//! `managed_hosts` row a partner may later be handed (`test_container`, source `site`, reached
//! through the receipt's server row with the jump user [`crate::site_receipt::HOP_USER`]).
//!
//! - **Nothing connects** and nothing on the hosting machine is written: only the row, after
//!   the owner's fingerprint.
//! - **Every call reads the receipt and the server row again** (with or without a ticket), and
//!   the window is rebuilt from them; the ticket binds that whole window, so a receipt or a row
//!   changed after the ask is a different request and is refused (`approved_for`).
//! - The window shows the container's whole host key fingerprint beside
//!   [`crate::site_receipt::KEY_NOTE`] (the file is a record an AI can change: compare it with
//!   what the signed sheet printed) and the four checks beside
//!   [`crate::site_receipt::CHECKS_NOTE`] (what the receipt says, never checked here).
//! - The container's address is checked against this computer's own addresses now (the guide
//!   does not read them).

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::api::AppState;
use crate::site_receipt::{self as sr, Receipt};
use aib_store::managed_test::ManagedHost;

/// The act.
pub const KIND: &str = "site_first_register";
/// The window's operation.
pub const OP: &str = "host.site_register";
/// What the window says is done, word for word.
pub const DOES: &str = "把開站簽核單建的容器登記成之後可以交給 AI 夥伴管的機器(不是整台主機)";
/// Beside the site's address and tenant (3e53b 2cb1 N1, 22:58): they come from the same file
/// an AI can change.
pub const SITE_NOTE: &str = "站網址與租戶也是收據檔寫的";
/// The source written.
pub const SOURCE: &str = "site";
/// The user a partner logs in as inside the container (a constant, never read from the file;
/// the signed sheet makes it).
pub const CONTAINER_USER: &str = "aibpartner";

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    #[serde(rename = "type")]
    _kind: String,
    code: String,
    #[serde(default)]
    ticket: Option<String>,
}

fn refuse(status: StatusCode, reason: &str, field: Option<&str>) -> Response {
    let mut v = json!({"code": reason});
    if let Some(f) = field {
        v["field"] = json!(f);
    }
    (status, Json(v)).into_response()
}

/// A page that is not the built-in one of this pairing (the same answer as the handoff acts).
pub fn page_only() -> Response {
    crate::managed_host_web::refuse_page_only()
}

/// The built-in page whose pairing was carried over an update (the same answer as the handoff
/// acts): `pair_carried`, so the page says 「重新配對」 and not 「不是內建頁」.
pub fn pair_carried() -> Response {
    crate::managed_host_web::refuse_pair_carried()
}

/// The answer for a refusal: (status, code, field).
pub fn refusal(why: &'static str) -> (StatusCode, &'static str, Option<&'static str>) {
    match why {
        "site_receipt_missing" => (StatusCode::NOT_FOUND, why, None),
        "site_host_not_server" => (StatusCode::CONFLICT, why, None),
        "host_name_taken" | "site_registered" => (StatusCode::CONFLICT, why, None),
        "domain" => (StatusCode::BAD_REQUEST, "site_domain_refused", None),
        "store" | "interfaces_unreadable" => (StatusCode::INTERNAL_SERVER_ERROR, why, None),
        "bad_site_first_register" => (StatusCode::BAD_REQUEST, why, None),
        // a receipt field out of shape (or unreadable): its word
        f => (StatusCode::BAD_REQUEST, "site_receipt_bad", Some(f)),
    }
}

/// The window's parameters: everything the owner checks, word for word.
pub fn window(r: &Receipt, via: &ManagedHost) -> Value {
    let fp = |k: &str| crate::test_host_add::fingerprint(k).unwrap_or_default();
    json!({
        "does": DOES,
        "code": r.code,
        "name": sr::row_name(r),
        "ct": r.container.ct,
        "addr": r.container.addr,
        "port": r.container.port,
        "user": CONTAINER_USER,
        "hostkey": r.container.hostkey,
        "fingerprint": fp(&r.container.hostkey),
        "key_note": sr::KEY_NOTE,
        "via_id": via.id,
        "via_name": via.name,
        "via_addr": via.addr,
        "via_fingerprint": fp(&via.hostkey),
        "hop_user": sr::HOP_USER,
        "domain": r.domain,
        "tenant": r.tenant,
        "site_url": format!("https://{}", r.domain),
        "site_note": SITE_NOTE,
        "sign": r.sign,
        "sign_sha256": r.sign_sha256,
        "checks": {
            "unprivileged": r.checks.unprivileged,
            "no_host_mount": r.checks.no_host_mount,
            "limits": r.checks.limits,
            "isolated": r.checks.isolated,
        },
        "checks_note": sr::CHECKS_NOTE,
    })
}

/// The row written once the owner approved.
pub fn row(
    r: &Receipt,
    via: &ManagedHost,
    id: String,
    key_path: String,
    by: &str,
    now: i64,
) -> ManagedHost {
    ManagedHost {
        id,
        name: sr::row_name(r),
        addr: r.container.addr.clone(),
        port: r.container.port,
        user: CONTAINER_USER.into(),
        hostkey: r.container.hostkey.clone(),
        kind: sr::CONTAINER.into(),
        source: SOURCE.into(),
        key_path,
        added_at: now,
        added_by: by.to_owned(),
        via: Some(via.id.clone()),
        hop_user: Some(sr::HOP_USER.into()),
    }
}

/// The receipt `code` names, checked again (file, shape, parent, server row, addresses), and
/// its server row; a container already listed by name is `host_name_taken`.
pub fn check(
    data: &std::path::Path,
    code: &str,
    rows: &[ManagedHost],
    own: &[std::net::IpAddr],
) -> Result<(Receipt, ManagedHost), &'static str> {
    // 3e53b 382fd L1: the code is checked before it names a file (`../x` probes nothing)
    if !sr::code_ok(code) {
        return Err("bad_site_first_register");
    }
    let file = data.join(sr::DIR).join(format!("{code}.json"));
    if std::fs::symlink_metadata(&file).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) {
        return Err("site_receipt_missing");
    }
    let r = sr::read_one(&file)?;
    let parent = sr::parent(data)?.ok_or("parent")?;
    sr::shape(&r, code, &parent)?;
    let via = sr::against(&r, rows, own)?.clone();
    if sr::registered(&r, &via, rows) {
        return Err("site_registered");
    }
    let name = sr::row_name(&r);
    if rows.iter().any(|h| h.name == name) {
        return Err("host_name_taken");
    }
    // 3e53b 382fd N1: as managed_server, a name aibd's own test machine list holds is taken too
    let list = data
        .join(crate::trusted_hosts::DIR)
        .join(crate::trusted_hosts::FILE);
    if crate::trusted_hosts::load(&list).is_ok_and(|(l, _)| l.iter().any(|x| x.name == name)) {
        return Err("host_name_taken");
    }
    Ok((r, via))
}

/// The answer to every registration: this release hands no site's container to a partner.
pub const CLOSED: &str = "site_register_closed";

/// `site_first_register`: refused, whatever it names (5b560 12-11, from the owner's rule that an
/// AI gets no command line of a host or a container: a partner here could run any command in a
/// site's container). [`register_when_open`] stays until the owner decides whether it goes.
pub async fn register(st: AppState, body: Value, by: String) -> Response {
    let _ = (&st, &body, &by);
    closed()
}

/// [`CLOSED`], before any file is read or any window asked for.
pub fn closed() -> Response {
    refuse(StatusCode::FORBIDDEN, CLOSED, None)
}

/// `site_first_register` for the built-in page `by`, as it was before [`CLOSED`].
#[allow(dead_code)] // kept for the owner's decision; nothing calls it
async fn register_when_open(st: AppState, body: Value, by: String) -> Response {
    let Ok(req) = serde_json::from_value::<Raw>(body) else {
        let (s, c, f) = refusal("bad_site_first_register");
        return refuse(s, c, f);
    };
    let data = crate::registry::data_of(&st);
    let db = st.messages.clone();
    let (d, db2, code) = (data.clone(), db.clone(), req.code.clone());
    let facts = tokio::task::spawn_blocking(move || {
        let rows = db2.managed_host_list().map_err(|_| "store")?;
        let own = crate::host_addr::own_addresses()?;
        check(&d, &code, &rows, &own)
    })
    .await
    .unwrap_or(Err("store"));
    let (r, via) = match facts {
        Ok(f) => f,
        Err(why) => {
            let (s, c, f) = refusal(why);
            return refuse(s, c, f);
        }
    };
    let a = crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation: OP,
        resource: format!("{} → {}", sr::row_name(&r), r.domain),
        params: serde_json::to_vec(&window(&r, &via)).unwrap_or_default(),
        by: by.clone(),
    };
    let Some(ticket) = req.ticket else {
        return crate::repos::asked(&a);
    };
    if !crate::owner_ok::approved_for(&ticket, &a) {
        return crate::repos::not_approved();
    }
    let Some(key) = crate::managed_test::key_for_kind(&data, sr::CONTAINER) else {
        return refuse(StatusCode::INTERNAL_SERVER_ERROR, "store", None);
    };
    let Ok(id) = new_id() else {
        return refuse(StatusCode::INTERNAL_SERVER_ERROR, "store", None);
    };
    let new = row(
        &r,
        &via,
        id.clone(),
        key.to_string_lossy().into_owned(),
        &by,
        now_unix(),
    );
    let saved = tokio::task::spawn_blocking(move || db.managed_host_add(&new))
        .await
        .is_ok_and(|x| x.is_ok());
    if !saved {
        return refuse(StatusCode::INTERNAL_SERVER_ERROR, "store", None);
    }
    crate::seats::side_event(
        &st,
        "host",
        "host.site_registered",
        json!({"id": id, "name": sr::row_name(&r), "via": via.id, "code": r.code, "by": by}),
    )
    .await;
    Json(json!({"done": true, "id": id})).into_response()
}

/// `h_` and 16 hex.
fn new_id() -> Result<String, &'static str> {
    let mut b = [0u8; 8];
    getrandom::fill(&mut b).map_err(|_| "store")?;
    Ok(format!(
        "h_{}",
        b.iter().map(|x| format!("{x:02x}")).collect::<String>()
    ))
}

fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;

    fn fx() -> Value {
        serde_json::from_str(include_str!("site_first.fixtures.json")).unwrap()
    }

    fn receipt() -> Receipt {
        serde_json::from_value(fx()["receipt"].clone()).unwrap()
    }

    fn server() -> ManagedHost {
        let s = &fx()["server"];
        let t = |k: &str| s[k].as_str().unwrap().to_owned();
        ManagedHost {
            id: t("id"),
            name: t("name"),
            addr: t("addr"),
            port: 22,
            user: t("user"),
            hostkey: t("hostkey"),
            kind: t("kind"),
            source: t("source"),
            key_path: "/k".into(),
            added_at: 1,
            added_by: "page:x".into(),
            via: None,
            hop_user: None,
        }
    }

    fn folder() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let sites = d.path().join(sr::DIR);
        std::fs::create_dir_all(&sites).unwrap();
        std::fs::write(sites.join(sr::PARENT_FILE), "example.test\n").unwrap();
        std::fs::write(
            sites.join("s-abc123.json"),
            serde_json::to_vec(&fx()["receipt"]).unwrap(),
        )
        .unwrap();
        d
    }

    /// SR1–SR3 (3e53b M1 / L1 / L3): the window holds every piece the owner compares, the
    /// container's whole fingerprint beside the note that an AI can change the file, the four
    /// checks beside 簽核單收據記載, the server row's id, name and fingerprint, the sheet's name
    /// and SHA-256
    #[test]
    fn the_window_holds_everything_the_owner_compares() {
        let w = window(&receipt(), &server());
        assert_eq!(w["does"], DOES);
        assert!(w["fingerprint"].as_str().unwrap().starts_with("SHA256:"));
        assert_eq!(w["key_note"], sr::KEY_NOTE);
        assert_eq!(w["checks_note"], sr::CHECKS_NOTE);
        assert_eq!(w["via_id"], "srv-1");
        assert_eq!(w["via_name"], "hostbox");
        assert!(w["via_fingerprint"]
            .as_str()
            .unwrap()
            .starts_with("SHA256:"));
        assert_eq!(w["hop_user"], "aibhop");
        assert_eq!(w["user"], CONTAINER_USER);
        assert_eq!(w["site_url"], fx()["site_url"]);
        assert_eq!(w["site_note"], SITE_NOTE);
        assert_eq!(w["name"], "aibtest-s-abc123");
        assert_eq!(w["code"], "s-abc123");
        assert_eq!(w["tenant"], sr::TENANT);
        assert_eq!(w["sign"], "SIGN-site-open-s-abc123.sh");
        assert_eq!(w["sign_sha256"], fx()["receipt"]["sign_sha256"]);
        assert_eq!(w["checks"], fx()["receipt"]["checks"]);
        // the ticket binds the whole window: one piece changed is another request
        let mut r = receipt();
        r.sign_sha256 = "f".repeat(64);
        assert_ne!(window(&r, &server()), w, "reason: sign_sha_not_bound");
        let mut v = server();
        v.hostkey = v.hostkey.replace("AAAAI", "AAAAJ");
        assert_ne!(window(&receipt(), &v), w, "reason: via_key_not_bound");
    }

    /// SR4: the row is a test container of source site, through the receipt's server, with the
    /// constant jump user and container user
    #[test]
    fn the_row_is_a_site_container_through_its_server() {
        let h = row(
            &receipt(),
            &server(),
            "h_1".into(),
            "/p".into(),
            "page:x",
            9,
        );
        assert_eq!(h.kind, sr::CONTAINER);
        assert_eq!(h.source, SOURCE);
        assert_eq!(h.via.as_deref(), Some("srv-1"));
        assert_eq!(h.hop_user.as_deref(), Some(sr::HOP_USER));
        assert_eq!(h.user, CONTAINER_USER);
        assert_eq!(h.name, "aibtest-s-abc123");
        assert_eq!(h.addr, "10.255.0.7");
        assert_eq!(h.hostkey, receipt().container.hostkey);
        assert!(sr::registered(&receipt(), &server(), &[server(), h]));
    }

    /// SR5–SR9 (3e53b L2 / L3): the receipt is read again: missing, out of shape, through a
    /// row that is not a server, at this computer's address, already registered, a name taken
    #[test]
    fn the_receipt_and_the_row_are_read_again_each_call() {
        let d = folder();
        let srv = server();
        let (r, via) = check(d.path(), "s-abc123", std::slice::from_ref(&srv), &[]).unwrap();
        assert_eq!((r.code.as_str(), via.id.as_str()), ("s-abc123", "srv-1"));
        assert_eq!(
            check(d.path(), "s-abc124", std::slice::from_ref(&srv), &[]).map(|_| ()),
            Err("site_receipt_missing")
        );
        assert_eq!(
            check(d.path(), "s-abc123", &[], &[]).map(|_| ()),
            Err("site_host_not_server")
        );
        let own: std::net::IpAddr = "10.255.0.7".parse().unwrap();
        assert_eq!(
            check(d.path(), "s-abc123", std::slice::from_ref(&srv), &[own]).map(|_| ()),
            Err("container_addr")
        );
        let done = row(&r, &srv, "h_1".into(), "/p".into(), "page:x", 9);
        assert_eq!(
            check(d.path(), "s-abc123", &[srv.clone(), done.clone()], &[]).map(|_| ()),
            Err("site_registered")
        );
        let mut other = done;
        other.addr = "10.255.0.9".into();
        assert_eq!(
            check(d.path(), "s-abc123", &[srv.clone(), other], &[]).map(|_| ()),
            Err("host_name_taken")
        );
        // 3e53b 382fd N1: a name aibd's own test machine list holds is taken
        let trusted = d.path().join(crate::trusted_hosts::DIR);
        std::fs::create_dir_all(&trusted).unwrap();
        let list = json!({"hosts": [{"name": "aibtest-s-abc123", "hostname": "192.0.2.30", "port": 22,
            "user": "u", "hostkey": receipt().container.hostkey, "os": "mac"}]});
        std::fs::write(
            trusted.join(crate::trusted_hosts::FILE),
            serde_json::to_vec(&list).unwrap(),
        )
        .unwrap();
        assert_eq!(
            check(d.path(), "s-abc123", std::slice::from_ref(&srv), &[]).map(|_| ()),
            Err("host_name_taken")
        );
        std::fs::remove_file(trusted.join(crate::trusted_hosts::FILE)).unwrap();
        // 3e53b 382fd L1: a code that is not one never names a file
        for bad in [
            "../s-abc123",
            "s-abc123/..",
            "S-ABC123",
            "s-abc12",
            "../../x",
            "s0007",
            "",
        ] {
            assert_eq!(
                check(d.path(), bad, std::slice::from_ref(&srv), &[]).map(|_| ()),
                Err("bad_site_first_register"),
                "reason: code_not_checked_first {bad}"
            );
        }
        // a receipt changed after the ask: read again, refused by its field
        let mut v = fx()["receipt"].clone();
        v["checks"]["isolated"] = json!(false);
        std::fs::write(
            d.path().join(sr::DIR).join("s-abc123.json"),
            serde_json::to_vec(&v).unwrap(),
        )
        .unwrap();
        assert_eq!(
            check(d.path(), "s-abc123", &[srv], &[]).map(|_| ()),
            Err("checks")
        );
    }

    /// Every registration is refused before anything is read, and says why.
    #[test]
    fn no_site_container_is_registered() {
        let r = closed();
        assert_eq!(
            r.status(),
            StatusCode::FORBIDDEN,
            "reason: register_not_refused"
        );
        let src = include_str!("site_register.rs");
        let at = src.find("pub async fn register(").unwrap();
        let body = &src[at..at + src[at..].find("\n}\n").unwrap()];
        assert!(
            body.contains("closed()") && !body.contains("register_when_open("),
            "reason: site_register_open"
        );
    }

    /// SR10: each refusal has its fixed code; a field out of shape is site_receipt_bad with
    /// the field
    #[test]
    fn each_refusal_has_its_code() {
        assert_eq!(refusal("site_receipt_missing").0, StatusCode::NOT_FOUND);
        assert_eq!(refusal("domain").1, "site_domain_refused");
        assert_eq!(refusal("site_registered").0, StatusCode::CONFLICT);
        assert_eq!(
            refusal("container_addr"),
            (
                StatusCode::BAD_REQUEST,
                "site_receipt_bad",
                Some("container_addr")
            )
        );
        let ok: Result<Raw, _> =
            serde_json::from_value(json!({"type": KIND, "code": "s-abc123", "hop_user": "root"}));
        assert!(ok.is_err(), "reason: unknown_field_taken");
    }
}
