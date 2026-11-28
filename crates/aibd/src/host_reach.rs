//! 「AIB 連得上那台」(the guide's `host_reach` step; Andy 11-28 21:38 「這些要完成」;
//! DESIGN-host-steps-6770f-1128 r0 B2, IFACE-host-reach-6770f-1128 r0): a read-only check that
//! aibd reaches each test machine it already trusts, its answer kept with the time.
//!
//! - Only the machines of aibd's own pinned list (`<data>/trusted/hosts.json`, written only
//!   through the owner's fingerprint by `receipt.host_add`); never `~/.ssh/config` or
//!   `~/.ez2-aib/hosts.json`.
//! - Through the delegate key's ssh already reviewed ([`crate::receipt_link::SshLink`]: `-F none`,
//!   the pinned host key, no agent, no forwarding, a connect timeout, killed at its limit). On a
//!   test machine that key's line is `restrict,command="<aib-receipt-gate>"`: whatever is sent,
//!   only the gate answers.
//! - The one line sent is [`PROBE`], `status` of a run id that is never made: the gate only reads
//!   that run's files (none: `state none`), makes nothing and starts nothing. Its exact answer
//!   [`EXPECT`] says at once that the network is there, the host key is the pinned one, aibd's key
//!   is taken and the gate is installed.
//! - What is kept (`<data>/trusted/reach.json`) and answered is a machine's list name, a closed
//!   code, the time and how long it took: never its address, user or key path.
//! - The guide's GET only reads what was kept: it never connects (it waits for nothing).

use crate::receipt_runner::Link;
use crate::trusted_hosts::TrustedHost;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// The page act.
pub const KIND: &str = "host_reach";
/// Where the answers are kept, in `<data>/trusted/`.
pub const FILE: &str = "reach.json";
/// The line said to each machine: `status` of a run that is never made (the gate's run id shape:
/// `web-<5>-<9 hex>`).
pub const PROBE: &str = "status web-reach-000000000";
/// The gate's answer to [`PROBE`], exactly.
pub const EXPECT: &[u8] = b"OK status\nstate none\n";
/// The longest one machine may take, seconds.
pub const WAIT_S: u64 = 20;
/// The largest `reach.json` read.
const MAX_FILE: u64 = 64 * 1024;

/// One machine's last check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Seen {
    /// `ok` / `no_key` / `no_answer` / `refused` / `unexpected`.
    pub code: String,
    /// Unix seconds.
    pub at: u64,
    /// From the ssh's start to its end.
    pub ms: u64,
    /// The gate's own code, when it refused (`ERR <code>`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate_code: Option<String>,
}

/// The closed codes.
pub const CODES: [&str; 5] = ["ok", "no_key", "no_answer", "refused", "unexpected"];

fn gate_code_ok(s: &str) -> bool {
    (1..=40).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
}

/// What a machine's answer says: `ready` is [`Link::ready`] (the key and ssh are there), `out`
/// what it printed (nothing: it did not answer in time or could not be reached).
pub fn code_of(ready: bool, out: &[u8]) -> (&'static str, Option<String>) {
    if !ready {
        return ("no_key", None);
    }
    if out.is_empty() {
        return ("no_answer", None);
    }
    if out == EXPECT {
        return ("ok", None);
    }
    if let Some(rest) = out.strip_prefix(b"ERR ") {
        let code = std::str::from_utf8(rest)
            .ok()
            .map(str::trim_end)
            .filter(|c| gate_code_ok(c))
            .map(str::to_owned);
        return ("refused", code);
    }
    ("unexpected", None)
}

/// Checks `hosts` (only `name` when given) one after the other through `link`, at `now`.
pub fn check(
    link: &dyn Link,
    hosts: &[TrustedHost],
    name: Option<&str>,
    now: u64,
) -> Vec<(String, Seen)> {
    let ready = link.ready();
    hosts
        .iter()
        .filter(|h| name.is_none_or(|n| n == h.name))
        .map(|h| {
            let t = Instant::now();
            let out = if ready {
                link.say(h, PROBE, None, WAIT_S)
            } else {
                Vec::new()
            };
            let (code, gate_code) = code_of(ready, &out);
            let ms = u64::try_from(t.elapsed().as_millis()).unwrap_or(u64::MAX);
            (
                h.name.clone(),
                Seen {
                    code: code.to_owned(),
                    at: now,
                    ms,
                    gate_code,
                },
            )
        })
        .collect()
}

/// `<data>/trusted/reach.json`.
pub fn file(data: &Path) -> PathBuf {
    data.join(crate::trusted_hosts::DIR).join(FILE)
}

/// The kept answers; none yet is an empty map; `Err`: there but not readable as the file aibd
/// writes (too big, not a plain file, another shape).
pub fn read(p: &Path) -> Result<BTreeMap<String, Seen>, ()> {
    let meta = match std::fs::symlink_metadata(p) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(_) => return Err(()),
        Ok(m) => m,
    };
    if !meta.is_file() || meta.len() > MAX_FILE {
        return Err(());
    }
    let bytes = std::fs::read(p).map_err(|_| ())?;
    let m: BTreeMap<String, Seen> = serde_json::from_slice(&bytes).map_err(|_| ())?;
    if m.values().any(|s| !CODES.contains(&s.code.as_str())) {
        return Err(());
    }
    Ok(m)
}

/// The kept answers with `new` on top, only for the machines still on the list (`names`): one
/// taken off the list leaves no row.
pub fn merged(
    old: BTreeMap<String, Seen>,
    new: Vec<(String, Seen)>,
    names: &[&str],
) -> BTreeMap<String, Seen> {
    let mut m = old;
    m.extend(new);
    m.retain(|k, _| names.contains(&k.as_str()));
    m
}

/// Writes `m` to `p` whole (a temporary file renamed over it).
pub fn write(p: &Path, m: &BTreeMap<String, Seen>) -> std::io::Result<()> {
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(m)?)?;
    std::fs::rename(&tmp, p)
}

/// The guide's `host_reach` step from the machines on the list (`names`) and what was kept
/// (`None`: it could not be read): `(done, why, next_act, reach_at)`.
pub fn guide_word(names: &[&str], seen: Option<&BTreeMap<String, Seen>>) -> Word {
    if names.is_empty() {
        return (Some(false), "after_add", None, None);
    }
    let Some(seen) = seen else {
        return (None, "source_error", None, None);
    };
    let at = names
        .iter()
        .filter_map(|n| seen.get(*n))
        .filter(|s| s.code == "ok")
        .map(|s| s.at)
        .max();
    match at {
        Some(at) => (Some(true), "ok", None, Some(at)),
        None => (Some(false), "not_yet", Some("check_reach"), None),
    }
}

/// The guide's `host_reach` step: `(done, why, next_act, reach_at)`.
pub type Word = (
    Option<bool>,
    &'static str,
    Option<&'static str>,
    Option<u64>,
);

/// [`guide_word`] from `<data>`: the pinned list's names and the kept answers (a list or a file
/// there but unreadable: `source_error`).
pub fn guide_facts(data: &Path) -> Word {
    let list = data
        .join(crate::trusted_hosts::DIR)
        .join(crate::trusted_hosts::FILE);
    let hosts = match std::fs::symlink_metadata(&list) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(_) => return (None, "source_error", None, None),
        Ok(_) => match crate::trusted_hosts::load(&list) {
            Ok((h, _)) => h,
            Err(_) => return (None, "source_error", None, None),
        },
    };
    let names: Vec<&str> = hosts.iter().map(|h| h.name.as_str()).collect();
    let seen = read(&file(data)).ok();
    guide_word(&names, seen.as_ref())
}

/// The act's answer for the machines checked.
pub fn answer(rows: &[(String, Seen)]) -> Value {
    let hosts: Vec<Value> = rows
        .iter()
        .map(|(name, s)| {
            let mut v = json!({"name": name, "code": s.code, "at": s.at, "ms": s.ms});
            if let Some(g) = &s.gate_code {
                v["gate_code"] = json!(g);
            }
            v
        })
        .collect();
    json!({"state": "ok", "hosts": hosts})
}

/// The body asks all machines or one by `name`; nothing else.
pub fn asked(body: &Value) -> Result<Option<String>, ()> {
    let o = body.as_object().ok_or(())?;
    if o.keys().any(|k| k != "type" && k != "name") {
        return Err(());
    }
    match o.get("name") {
        None => Ok(None),
        Some(Value::String(n)) if (1..=32).contains(&n.len()) => Ok(Some(n.clone())),
        Some(_) => Err(()),
    }
}

/// One round at a time: a second ask waits for the first.
static ROUND: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn refuse(status: axum::http::StatusCode, code: &str) -> axum::response::Response {
    use axum::response::IntoResponse;
    (status, axum::Json(json!({"code": code}))).into_response()
}

/// `host_reach` (the built-in page only; the gate is in `seat_input`).
pub async fn act(st: &crate::api::AppState, body: &Value) -> axum::response::Response {
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    let Ok(name) = asked(body) else {
        return refuse(StatusCode::BAD_REQUEST, "bad_host_reach");
    };
    let data = crate::registry::data_of(st);
    let _round = ROUND.lock().await;
    let got = tokio::task::spawn_blocking(move || {
        let list = data
            .join(crate::trusted_hosts::DIR)
            .join(crate::trusted_hosts::FILE);
        let hosts = match std::fs::symlink_metadata(&list) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(_) => return Err("list_error"),
            Ok(_) => match crate::trusted_hosts::load(&list) {
                Ok((h, _)) => h,
                Err(_) => return Err("list_error"),
            },
        };
        if hosts.is_empty() {
            return Ok(json!({"state": "no_hosts", "hosts": []}));
        }
        if let Some(n) = &name {
            if !hosts.iter().any(|h| &h.name == n) {
                return Err("host_not_in_list");
            }
        }
        let ssh = crate::host_ssh::system_ssh().unwrap_or_default();
        let link = crate::receipt_link::SshLink::new(data.clone(), ssh);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let rows = check(&link, &hosts, name.as_deref(), now);
        let names: Vec<&str> = hosts.iter().map(|h| h.name.as_str()).collect();
        let p = file(&data);
        let old = read(&p).unwrap_or_default();
        // a file that cannot be written loses this round's record only; the answer still goes
        let _ = write(&p, &merged(old, rows.clone(), &names));
        Ok(answer(&rows))
    })
    .await;
    match got {
        Ok(Ok(v)) => axum::Json(v).into_response(),
        Ok(Err("host_not_in_list")) => refuse(StatusCode::NOT_FOUND, "host_not_in_list"),
        Ok(Err(_)) => axum::Json(json!({"state": "list_error", "hosts": []})).into_response(),
        Err(_) => refuse(StatusCode::INTERNAL_SERVER_ERROR, "host_reach_failed"),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;
    use std::sync::Mutex;

    struct Fake {
        ready: bool,
        out: Vec<u8>,
        said: Mutex<Vec<(String, String)>>,
    }

    impl Link for Fake {
        fn ready(&self) -> bool {
            self.ready
        }
        fn say(&self, h: &TrustedHost, line: &str, stdin: Option<&Path>, secs: u64) -> Vec<u8> {
            assert!(stdin.is_none(), "reason: probe_sends_input");
            assert_eq!(secs, WAIT_S);
            self.said
                .lock()
                .unwrap()
                .push((h.name.clone(), line.to_owned()));
            self.out.clone()
        }
    }

    fn host(name: &str) -> TrustedHost {
        TrustedHost {
            name: name.into(),
            hostname: "10.0.0.5".into(),
            port: 22,
            user: "u".into(),
            hostkey: "ssh-ed25519 AAAA".into(),
            os: "macos".into(),
        }
    }

    fn fake(ready: bool, out: &[u8]) -> Fake {
        Fake {
            ready,
            out: out.to_vec(),
            said: Mutex::new(Vec::new()),
        }
    }

    /// B2: only the gate's exact answer to the probe is `ok`; a refusal keeps a clean gate code
    /// only; nothing, or no key, is said as such.
    #[test]
    fn only_the_gate_s_exact_answer_is_reached() {
        assert_eq!(code_of(true, EXPECT), ("ok", None));
        assert_eq!(code_of(true, b""), ("no_answer", None));
        assert_eq!(code_of(false, EXPECT), ("no_key", None));
        assert_eq!(
            code_of(true, b"ERR verb_unknown\n"),
            ("refused", Some("verb_unknown".into()))
        );
        assert_eq!(code_of(true, b"ERR Bad Code!\n"), ("refused", None));
        assert_eq!(
            code_of(true, b"OK status\nstate done\n"),
            ("unexpected", None),
            "reason: any_answer_reached"
        );
        assert_eq!(code_of(true, b"Last login: x\n"), ("unexpected", None));
    }

    /// B2: each machine (or the one named) gets the one fixed line, nothing on its input; no
    /// key ⇒ nothing is said to anyone.
    #[test]
    fn each_machine_is_asked_the_fixed_line_only() {
        let hosts = [host("lin-mini"), host("andymini")];
        let f = fake(true, EXPECT);
        let rows = check(&f, &hosts, None, 7);
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|(_, s)| s.code == "ok" && s.at == 7));
        assert_eq!(
            *f.said.lock().unwrap(),
            vec![
                ("lin-mini".to_owned(), PROBE.to_owned()),
                ("andymini".to_owned(), PROBE.to_owned())
            ]
        );
        let one = fake(true, EXPECT);
        assert_eq!(check(&one, &hosts, Some("andymini"), 7).len(), 1);
        assert_eq!(one.said.lock().unwrap()[0].0, "andymini");
        let off = fake(false, EXPECT);
        let rows = check(&off, &hosts, None, 7);
        assert!(rows.iter().all(|(_, s)| s.code == "no_key"));
        assert!(
            off.said.lock().unwrap().is_empty(),
            "reason: said_without_key"
        );
    }

    /// B2: what is kept follows the list (a machine taken off leaves no row) and is read back;
    /// a file of another shape is unreadable, never half read.
    #[test]
    fn the_kept_answers_follow_the_list() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join(FILE);
        assert_eq!(read(&p), Ok(BTreeMap::new()));
        let seen = |code: &str, at: u64| Seen {
            code: code.into(),
            at,
            ms: 5,
            gate_code: None,
        };
        let old = BTreeMap::from([
            ("gone".to_owned(), seen("ok", 1)),
            ("a".to_owned(), seen("no_answer", 1)),
        ]);
        let m = merged(old, vec![("a".into(), seen("ok", 9))], &["a", "b"]);
        assert_eq!(
            m.keys().collect::<Vec<_>>(),
            ["a"],
            "reason: removed_machine_kept"
        );
        assert_eq!(m["a"].code, "ok");
        write(&p, &m).unwrap();
        assert_eq!(read(&p), Ok(m));
        std::fs::write(&p, br#"{"a":{"code":"maybe","at":1,"ms":1}}"#).unwrap();
        assert_eq!(read(&p), Err(()), "reason: unknown_code_read");
        std::fs::write(
            &p,
            br#"{"a":{"code":"ok","at":1,"ms":1,"addr":"10.0.0.5"}}"#,
        )
        .unwrap();
        assert_eq!(read(&p), Err(()));
    }

    /// B2: the guide's step: done once a machine on the list was last reached; a check never
    /// made or failed sends to the check; no machine yet waits for host_add.
    #[test]
    fn the_guide_step_is_done_once_a_listed_machine_was_reached() {
        let seen = |code: &str, at: u64| Seen {
            code: code.into(),
            at,
            ms: 5,
            gate_code: None,
        };
        assert_eq!(
            guide_word(&[], None),
            (Some(false), "after_add", None, None)
        );
        assert_eq!(guide_word(&["a"], None), (None, "source_error", None, None));
        let none = BTreeMap::new();
        assert_eq!(
            guide_word(&["a"], Some(&none)),
            (Some(false), "not_yet", Some("check_reach"), None)
        );
        let m = BTreeMap::from([
            ("a".to_owned(), seen("no_answer", 3)),
            ("off".to_owned(), seen("ok", 4)),
        ]);
        assert_eq!(
            guide_word(&["a"], Some(&m)).1,
            "not_yet",
            "reason: failed_or_unlisted_counted"
        );
        let m = BTreeMap::from([
            ("a".to_owned(), seen("no_answer", 3)),
            ("b".to_owned(), seen("ok", 8)),
        ]);
        assert_eq!(
            guide_word(&["a", "b"], Some(&m)),
            (Some(true), "ok", None, Some(8))
        );
    }

    /// IFACE-host-reach r0: the shared fixtures are what the act answers, field for field.
    #[test]
    fn the_fixtures_are_the_act_s_answers() {
        let f: Value =
            serde_json::from_str(include_str!("host_reach.fixtures.json")).expect("json");
        let rows = vec![
            (
                "lin-mini".to_owned(),
                Seen {
                    code: "ok".into(),
                    at: 1_795_870_000,
                    ms: 812,
                    gate_code: None,
                },
            ),
            (
                "andymini".to_owned(),
                Seen {
                    code: "refused".into(),
                    at: 1_795_870_000,
                    ms: 640,
                    gate_code: Some("bad_words".into()),
                },
            ),
        ];
        assert_eq!(f["checked"], answer(&rows));
        assert_eq!(f["no_hosts"]["state"], "no_hosts");
        for h in f["checked"]["hosts"].as_array().unwrap() {
            assert!(CODES.contains(&h["code"].as_str().unwrap()));
        }
    }

    /// The body is the type and maybe one name; anything else is refused.
    #[test]
    fn the_ask_is_all_or_one_name() {
        assert_eq!(asked(&json!({"type": KIND})), Ok(None));
        assert_eq!(
            asked(&json!({"type": KIND, "name": "lin-mini"})),
            Ok(Some("lin-mini".into()))
        );
        assert_eq!(asked(&json!({"type": KIND, "addr": "10.0.0.5"})), Err(()));
        assert_eq!(asked(&json!({"type": KIND, "name": 3})), Err(()));
    }
}
