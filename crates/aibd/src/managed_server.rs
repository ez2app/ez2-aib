//! `managed_host_add {from:"manual"}`: the owner registers a managed server (the hosting machine
//! itself) so that aibd may check it is reached (ebab8 11-28 21:56 派工; DESIGN-host-steps-6770f-
//! 1128 r1 B2; 3e53b PRE-READ-host-b2b4 r1). A server row is **only ever reached**:
//!
//! - It is written `kind = server`, `source = manual`, its key the reach key
//!   ([`crate::host_reach::REACH_KEY`]). Handing to a partner, assigning to a seat and host_exec
//!   take `kind == test_container` only (closed comparisons, `managed_test::handoff_target`): a
//!   server is never offered, assigned or run on.
//! - **Nothing connects** here: the act registers and shows the line the owner's signed sheet is
//!   to put on the server ([`crate::host_reach::reach_line`]); writing it there is a host change,
//!   that sheet and its own fingerprint (not this act).
//! - **The host key is never taken on first sight**: when the owner's own `~/.ssh/known_hosts`
//!   already holds the server's ed25519 key (read only, through the system's `ssh-keygen -F`),
//!   that is the key, and one sent that differs is refused. When this machine never knew the
//!   server, the key sent is used only once the owner has seen its whole SHA256 fingerprint in
//!   the window, which says so.
//! - The window lists the address, port, user, the host key's fingerprint, whether this machine
//!   already knew it, and what is done: registered only, a server, checked for reach only.
//! - The built-in page in this pairing only (the gate is `seat_input`'s for managed_host_*).

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::api::AppState;
use crate::trusted_hosts::TrustedHost;

/// The add's `from` for a server.
pub const FROM: &str = "manual";
/// The window's operation.
pub const OP_ADD: &str = "host.server_add";
/// The kind written: a server, never a handoff target.
pub const KIND: &str = "server";
/// What the window says is done, word for word.
pub const DOES: &str = "只登記給檢查連線用;AI 不能跑指令、不能交給夥伴";
/// Beside a host key this machine's `known_hosts` already held (3e53b 22:00 condition 1: a file
/// any AI of this account can write, so a hint only, never trust).
pub const KNOWN_NOTE: &str = "這是你電腦裡的紀錄,AI 也改得到,請跟主機商後台 / 簽核單收據對一次";
/// Beside a reach line with no `from=` (this machine has no fixed address; ebab8 / 3e53b 22:05).
pub const FROM_NOTE: &str = "這把鑰匙沒鎖來源位址,因為這台的對外位址會變;它只能印一行 OK";
/// Beside a host key this machine never knew.
pub const UNKNOWN_NOTE: &str =
    "你這台電腦沒認過這台主機,請自己把完整 SHA256 指紋跟主機商後台 / 簽核單收據對一次";

/// The body of a server add.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManualRaw {
    #[serde(rename = "type")]
    _kind: String,
    pub from: String,
    pub name: String,
    /// The address, an IP literal (pinned: never a name resolved again).
    pub hostname: String,
    pub port: u16,
    pub user: String,
    /// `ssh-ed25519 <base64>`: needed only when this machine never knew the server.
    #[serde(default)]
    pub hostkey: Option<String>,
    /// This machine's address as the server sees it, for the reach line's `from=`.
    #[serde(default)]
    pub reach_from: Option<String>,
    #[serde(default)]
    pub ticket: Option<String>,
}

/// Whether `body` is a server add (its `from` is [`FROM`]).
pub fn is_manual(body: &Value) -> bool {
    body.get("from").and_then(Value::as_str) == Some(FROM)
}

/// The entry a server add names, checked as aibd's own list checks a machine (name, address,
/// port, user), its address an IP literal; `Err` the field refused.
pub fn entry(r: &ManualRaw) -> Result<TrustedHost, &'static str> {
    if r.from != FROM {
        return Err("add_body");
    }
    if r.hostname.parse::<std::net::IpAddr>().is_err() {
        return Err("host_addr_not_ip");
    }
    if !crate::trusted_hosts::name_ok(&r.name) {
        return Err("bad_name");
    }
    if r.port == 0 {
        return Err("bad_port");
    }
    if !crate::trusted_hosts::user_ok(&r.user) {
        return Err("bad_user");
    }
    if let Some(from) = &r.reach_from {
        if !crate::receipt_link::from_ok(from) {
            return Err("bad_reach_from");
        }
    }
    Ok(TrustedHost {
        name: r.name.clone(),
        hostname: r.hostname.clone(),
        port: r.port,
        user: r.user.clone(),
        // the key is chosen after the owner's known hosts are read ([`key_choice`])
        hostkey: String::new(),
        os: "linux".into(),
    })
}

/// The ed25519 key `ssh-keygen -F` found in the owner's known hosts (`out` its output), as
/// `ssh-ed25519 <base64>`; none when it has none. A revoked mark refuses.
pub fn known_key(out: &str) -> Result<Option<String>, &'static str> {
    let mut found = None;
    for line in out.lines() {
        let l = line.trim();
        if l.starts_with("@revoked") {
            return Err("host_key_revoked");
        }
        if l.is_empty() || l.starts_with('#') || l.starts_with('@') {
            continue;
        }
        let mut w = l.split_whitespace();
        let (_hosts, kind, blob) = (w.next(), w.next(), w.next());
        if kind == Some("ssh-ed25519") {
            if let Some(b) = blob {
                let k = format!("ssh-ed25519 {b}");
                if found.as_ref().is_some_and(|f| *f != k) {
                    return Err("host_key_conflict");
                }
                found = Some(k);
            }
        }
    }
    Ok(found)
}

/// The host key to pin and whether this machine already knew it: the known one wins and one
/// sent that differs is refused; a key sent for a server never known is taken only as shown.
pub fn key_choice(
    known: Option<String>,
    sent: Option<&str>,
) -> Result<(String, bool), &'static str> {
    match (known, sent) {
        (Some(k), Some(s)) if k != s.trim() => Err("host_key_mismatch"),
        (Some(k), _) => Ok((k, true)),
        (None, Some(s)) => Ok((s.trim().to_owned(), false)),
        (None, None) => Err("host_key_needed"),
    }
}

/// `ssh-keygen -F <host> -f <known_hosts>` (the system's, absolute; nothing else read, nothing
/// connected); the port is `[addr]:port` unless 22.
fn lookup(keygen: &std::path::Path, known: &std::path::Path, h: &TrustedHost) -> String {
    let host = if h.port == 22 {
        h.hostname.clone()
    } else {
        format!("[{}]:{}", h.hostname, h.port)
    };
    if std::fs::symlink_metadata(known).is_err() {
        return String::new();
    }
    crate::host_ssh::system_env(&mut std::process::Command::new(keygen))
        .args(["-F", &host, "-f"])
        .arg(known)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

/// The window's parameters: everything the owner checks, word for word.
pub fn window(h: &TrustedHost, known: bool, line: Option<&str>) -> Value {
    let mut v = json!({
        "name": h.name, "hostname": h.hostname, "port": h.port, "user": h.user,
        "hostkey": h.hostkey,
        "fingerprint": crate::test_host_add::fingerprint(&h.hostkey).unwrap_or_default(),
        "key_known": known,
        "key_source": if known { KNOWN_NOTE } else { UNKNOWN_NOTE },
        "kind": KIND,
        "does": DOES,
    });
    if let Some(l) = line {
        v["reach_line"] = json!(l);
        let locked = l.contains(",from=\"");
        v["from_locked"] = json!(locked);
        if !locked {
            v["from_note"] = json!(FROM_NOTE);
        }
    }
    v
}

/// The servers of `rows` as machines to reach (a closed comparison: `kind == server`).
pub fn servers(rows: &[aib_store::managed_test::ManagedHost]) -> Vec<TrustedHost> {
    rows.iter()
        .filter(|r| r.kind == KIND)
        .map(|r| TrustedHost {
            name: r.name.clone(),
            hostname: r.addr.clone(),
            port: r.port,
            user: r.user.clone(),
            hostkey: r.hostkey.clone(),
            os: "linux".into(),
        })
        .collect()
}

fn refuse(status: StatusCode, reason: &str) -> Response {
    (status, Json(json!({"code": reason}))).into_response()
}

fn status_of(why: &str) -> StatusCode {
    match why {
        "store"
        | "system_dir_unreadable"
        | "keygen_failed"
        | "key_unsafe"
        | "interfaces_unreadable" => StatusCode::INTERNAL_SERVER_ERROR,
        "host_name_taken" | "host_key_mismatch" | "host_key_conflict" | "host_key_revoked" => {
            StatusCode::CONFLICT
        }
        _ => StatusCode::BAD_REQUEST,
    }
}

/// `managed_host_add {from:"manual"}` for the built-in page `by`.
pub async fn add(st: AppState, body: Value, by: String) -> Response {
    let Ok(req) = serde_json::from_value::<ManualRaw>(body) else {
        return refuse(StatusCode::BAD_REQUEST, "add_body");
    };
    let h = match entry(&req) {
        Ok(h) => h,
        Err(why) => return refuse(status_of(why), why),
    };
    let data = crate::registry::data_of(&st);
    let db = st.messages.clone();
    let (d, db2, sent, from) = (
        data.clone(),
        db.clone(),
        req.hostkey.clone(),
        req.reach_from.clone(),
    );
    let facts = tokio::task::spawn_blocking(move || {
        let taken_here = db2
            .managed_host_list()
            .map_err(|_| "store")?
            .iter()
            .any(|x| x.name == h.name);
        let list = d
            .join(crate::trusted_hosts::DIR)
            .join(crate::trusted_hosts::FILE);
        let taken_there = crate::trusted_hosts::load(&list)
            .map(|(l, _)| l.iter().any(|x| x.name == h.name))
            .unwrap_or(false);
        if taken_here || taken_there {
            return Err("host_name_taken");
        }
        // the address refusal rules of a managed host (hostmode §2: private or public only)
        let ip: std::net::IpAddr = h.hostname.parse().map_err(|_| "host_addr_not_ip")?;
        let own = crate::host_addr::own_addresses()?;
        crate::host_addr::host_ok(ip, &own).map_err(|_| "host_addr_refused")?;
        let (_, keygen) = crate::test_host_web::programs()?;
        let known_file = crate::test_host_web::owner()
            .map(|(home, _)| std::path::Path::new(&home).join(".ssh").join("known_hosts"))
            .unwrap_or_default();
        let known = known_key(&lookup(&keygen, &known_file, &h))?;
        let (key, was_known) = key_choice(known, sent.as_deref())?;
        if !crate::trusted_hosts::hostkey_ok(&key) {
            return Err("bad_hostkey");
        }
        let h = TrustedHost { hostkey: key, ..h };
        let public = crate::host_reach::reach_key(&d, &keygen)?;
        let line = Some(crate::host_reach::reach_line(&public, from.as_deref())?);
        Ok((h, was_known, line))
    })
    .await
    .unwrap_or(Err("store"));
    let (h, known, line) = match facts {
        Ok(f) => f,
        Err(why) => return refuse(status_of(why), why),
    };
    let a = crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation: OP_ADD,
        resource: format!("{}@{}:{}", h.user, h.hostname, h.port),
        params: serde_json::to_vec(&window(&h, known, line.as_deref())).unwrap_or_default(),
        by: by.clone(),
    };
    let Some(ticket) = req.ticket else {
        return crate::repos::asked(&a);
    };
    if !crate::owner_ok::approved_for(&ticket, &a) {
        return crate::repos::not_approved();
    }
    let key_path = data
        .join(crate::trusted_hosts::DIR)
        .join(crate::host_reach::REACH_KEY);
    let row = aib_store::managed_test::ManagedHost {
        id: match new_id() {
            Ok(i) => i,
            Err(why) => return refuse(status_of(why), why),
        },
        name: h.name.clone(),
        addr: h.hostname.clone(),
        port: h.port,
        user: h.user.clone(),
        hostkey: h.hostkey.clone(),
        kind: KIND.into(),
        source: FROM.into(),
        key_path: key_path.to_string_lossy().into_owned(),
        added_at: now_unix(),
        added_by: by.clone(),
        via: None,
        hop_user: None,
    };
    let id = row.id.clone();
    let saved = tokio::task::spawn_blocking(move || db.managed_host_add(&row))
        .await
        .is_ok_and(|r| r.is_ok());
    if !saved {
        return refuse(StatusCode::INTERNAL_SERVER_ERROR, "store");
    }
    crate::seats::side_event(
        &st,
        "host",
        "host.server_added",
        json!({"id": id, "name": h.name, "key_known": known, "by": by}),
    )
    .await;
    let mut v = json!({"done": true, "id": id});
    if let Some(l) = line {
        v["reach_line"] = json!(l);
    }
    Json(v).into_response()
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

    const KEY: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
    const OTHER: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB";

    fn raw(v: Value) -> ManualRaw {
        serde_json::from_value(v).unwrap()
    }

    fn body() -> Value {
        json!({"type": "managed_host_add", "from": "manual", "name": "srv-a",
               "hostname": "192.0.2.20", "port": 22, "user": "aibreach"})
    }

    /// ebab8 21:56 condition 3 / 6: a server is an IP literal with a list name, port and user;
    /// a name to resolve, an option-like word or anything more is refused.
    #[test]
    fn a_server_is_an_address_a_port_and_a_user_only() {
        let h = entry(&raw(body())).unwrap();
        assert_eq!(
            (
                h.name.as_str(),
                h.hostname.as_str(),
                h.port,
                h.user.as_str()
            ),
            ("srv-a", "192.0.2.20", 22, "aibreach")
        );
        let mut b = body();
        b["hostname"] = json!("host.example");
        assert_eq!(
            entry(&raw(b)),
            Err("host_addr_not_ip"),
            "reason: name_resolved_later"
        );
        let mut b = body();
        b["user"] = json!("-oProxyCommand=x");
        assert_eq!(entry(&raw(b)), Err("bad_user"));
        let mut b = body();
        b["name"] = json!("Srv A");
        assert_eq!(entry(&raw(b)), Err("bad_name"));
        let mut b = body();
        b["port"] = json!(0);
        assert_eq!(entry(&raw(b)), Err("bad_port"));
        let mut b = body();
        b["reach_from"] = json!("192.0.2.*");
        assert_eq!(entry(&raw(b)), Err("bad_reach_from"));
        let mut b = body();
        b["kind"] = json!("test_container");
        assert!(
            serde_json::from_value::<ManualRaw>(b).is_err(),
            "reason: kind_from_page"
        );
        assert!(is_manual(&body()));
        assert!(!is_manual(&json!({"from": "trusted"})));
    }

    /// ebab8 21:56 condition 2: the key this machine already knew wins; one sent that differs
    /// is refused; a key never known is taken only as sent (and the window says so); none at
    /// all is asked for.
    #[test]
    fn the_host_key_is_never_taken_on_first_sight_silently() {
        assert_eq!(key_choice(Some(KEY.into()), None), Ok((KEY.into(), true)));
        assert_eq!(
            key_choice(Some(KEY.into()), Some(KEY)),
            Ok((KEY.into(), true))
        );
        assert_eq!(
            key_choice(Some(KEY.into()), Some(OTHER)),
            Err("host_key_mismatch"),
            "reason: sent_key_over_known"
        );
        assert_eq!(
            key_choice(None, Some(OTHER)),
            Ok((OTHER.into(), false)),
            "reason: unknown_key_said_known"
        );
        assert_eq!(key_choice(None, None), Err("host_key_needed"));
        let w = window(
            &TrustedHost {
                hostkey: KEY.into(),
                ..entry(&raw(body())).unwrap()
            },
            false,
            None,
        );
        assert_eq!(w["key_known"], false);
        assert!(w["fingerprint"].as_str().unwrap().starts_with("SHA256:"));
        assert_eq!(w["key_source"], UNKNOWN_NOTE);
        let k = window(
            &TrustedHost {
                hostkey: KEY.into(),
                ..entry(&raw(body())).unwrap()
            },
            true,
            None,
        );
        // known is a hint only: the window says an AI can change that record too
        assert_eq!(k["key_source"], KNOWN_NOTE, "reason: known_said_trusted");
        assert!(KNOWN_NOTE.contains("AI 也改得到"));
        assert_eq!(w["kind"], "server");
        assert_eq!(w["does"], DOES);
        // a reach line with no from= is said so in the window (ebab8 / 3e53b 22:05)
        let open = window(
            &entry(&raw(body())).unwrap(),
            true,
            Some("restrict,command=\"echo OK reach\" k"),
        );
        assert_eq!(open["from_locked"], false);
        assert_eq!(open["from_note"], FROM_NOTE, "reason: unlocked_line_unsaid");
        let shut = window(
            &entry(&raw(body())).unwrap(),
            true,
            Some("restrict,command=\"echo OK reach\",from=\"100.64.0.7\" k"),
        );
        assert_eq!(shut["from_locked"], true);
        assert!(shut.get("from_note").is_none());
        assert!(DOES.contains("AI 不能跑指令") && DOES.contains("不能交給夥伴"));
    }

    /// What `ssh-keygen -F` prints: comments skipped, the ed25519 line taken, two different
    /// ed25519 keys or a revoked mark refused, other key types not taken.
    #[test]
    fn the_known_key_is_read_from_ssh_keygen_s_answer() {
        let out = format!("# Host 192.0.2.20 found: line 3\n192.0.2.20 {KEY}\n");
        assert_eq!(known_key(&out), Ok(Some(KEY.into())));
        let hashed = format!("# Host 192.0.2.20 found: line 9\n|1|c2FsdA==|aGFzaA== {KEY}\n");
        assert_eq!(known_key(&hashed), Ok(Some(KEY.into())));
        assert_eq!(known_key(""), Ok(None));
        assert_eq!(
            known_key("192.0.2.20 ssh-rsa AAAAB3NzaC1yc2E\n"),
            Ok(None),
            "reason: other_type_taken"
        );
        assert_eq!(
            known_key(&format!("192.0.2.20 {KEY}\n192.0.2.20 {OTHER}\n")),
            Err("host_key_conflict")
        );
        assert_eq!(
            known_key(&format!("@revoked 192.0.2.20 {KEY}\n192.0.2.20 {KEY}\n")),
            Err("host_key_revoked"),
            "reason: revoked_key_taken"
        );
    }

    /// ebab8 21:56 condition 5: a server added by hand is a machine host_reach checks and never
    /// a handoff candidate; only `kind == server` rows are reached as servers.
    #[test]
    fn a_manual_server_is_reached_and_never_handed_over() {
        let row = |name: &str, kind: &str| aib_store::managed_test::ManagedHost {
            id: format!("h_{name}"),
            name: name.into(),
            addr: "192.0.2.20".into(),
            port: 22,
            user: "aibreach".into(),
            hostkey: KEY.into(),
            kind: kind.into(),
            source: "manual".into(),
            key_path: "/d/trusted/reach_ed25519".into(),
            added_at: 1,
            added_by: "page:x".into(),
            via: None,
            hop_user: None,
        };
        let rows = vec![row("srv-a", "server"), row("aibtest-1", "test_container")];
        let s = servers(&rows);
        assert_eq!(
            s.iter().map(|h| h.name.as_str()).collect::<Vec<_>>(),
            ["srv-a"],
            "reason: container_reached_as_server"
        );
        let offered = crate::managed_host_web::container_candidates(&rows);
        assert!(
            !offered.to_string().contains("srv-a"),
            "reason: server_offered"
        );
    }
}
