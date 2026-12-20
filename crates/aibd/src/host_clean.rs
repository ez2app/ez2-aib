//! 「AIB 主機」's clean plan (plugin spec r4b §8; 9ad07 12-15): `act host_clean_plan {host}` only
//! lists, it deletes nothing.
//!
//! - `host: "local"`: the built-in plugin `disk-clean`'s own scan (`clean_scan`: the same table,
//!   the same ids; a clean goes through its `clean_apply`, the owner's fingerprint and its 7-day
//!   trash). Not a second table.
//! - A hosts-file test machine: the sampler's fixed remote loop ([`crate::host_sampler::REMOTE_LOOP`],
//!   word `p`) on a short connection of its own (its `du` / `find` may take tens of seconds and
//!   must not hold the 5 s sample rounds), checked by `ssh -G` first as every sampler connection,
//!   at most [`PLAN_LIMIT`]. v1 lists two kinds under `~/wt.noindex` only, paths fixed in the
//!   remote command: finished build output `tgt-*` (no file changed within 24 h, no process whose
//!   command line names it, and no `IN-USE-BY-*.txt` whose ids the lease holds or queues) and
//!   delivered bundles `*.bundle` older than 7 days. Caches are not listed (another account's).
//!   [`NEVER`] is never listed, whatever the remote says.
//! - The built-in page only; one plan at a time. Real deleting is its own commit (afb95 first).

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::api::AppState;

pub const PLAN: &str = "host_clean_plan";
/// The local computer, whose plan is disk-clean's.
pub const LOCAL: &str = "local";
/// A remote plan's answer by then, or its ssh is killed.
pub const PLAN_LIMIT: Duration = Duration::from_secs(120);
/// Never listed on a test machine (9ad07 12-15): a seat's kept receipts and drafts, the runner's
/// own folder (another account's, status only). A name starting with one of these is left out.
pub const NEVER: [&str; 3] = ["rv-18992-", "drafts-18992", "_work"];
/// `kind` of finished build output.
pub const BUILD_TMP: &str = "build_tmp";
/// `kind` of a delivered bundle.
pub const BUNDLE: &str = "bundle";
/// The shortest word of an `IN-USE-BY-*.txt` taken as an id.
pub const ID_MIN: usize = 6;

/// One entry the plan lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub kind: &'static str,
    pub name: String,
    pub kb: u64,
}

/// A remote plan: what is listed, what was left and why, whether the lease was read.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Plan {
    pub rows: Vec<Row>,
    pub skipped: Vec<(String, &'static str)>,
    pub lease_read: bool,
}

fn name_ok(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 128
        && n.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// Never listed ([`NEVER`]).
pub fn never(name: &str) -> bool {
    NEVER.iter().any(|p| name.starts_with(p))
}

/// The `p` round's lines ⇒ the plan. The lease's answer may come cut into several lines (the
/// reader cuts at 512 bytes): the lines after `AIBP lease` up to the next `AIBP` are its rest.
pub fn read_plan(lines: &[String]) -> Plan {
    let mut lease = String::new();
    let mut in_lease = false;
    let mut tgts: Vec<(String, Option<u64>, bool, bool)> = Vec::new();
    let mut inuse: Vec<(String, String)> = Vec::new();
    let mut bundles: Vec<(String, Option<u64>)> = Vec::new();
    for l in lines {
        if let Some(rest) = l.strip_prefix("AIBP lease") {
            lease.push_str(rest.trim());
            in_lease = true;
            continue;
        }
        let Some(rest) = l.strip_prefix("AIBP ") else {
            if in_lease {
                lease.push_str(l);
            }
            continue;
        };
        in_lease = false;
        let w: Vec<&str> = rest.split_whitespace().collect();
        match w.as_slice() {
            ["tgt", name, kb, recent, used] => tgts.push((
                (*name).to_owned(),
                kb.parse().ok(),
                *recent != "0",
                *used != "0",
            )),
            ["inuse", name, ids @ ..] => inuse.push(((*name).to_owned(), ids.join(" "))),
            ["bundle", name, kb] => bundles.push(((*name).to_owned(), kb.parse().ok())),
            _ => {}
        }
    }
    let lease_read = !lease.is_empty();
    let mut plan = Plan {
        lease_read,
        ..Plan::default()
    };
    for (name, kb, recent, used) in tgts {
        if !name_ok(&name) || never(&name) {
            continue;
        }
        let held = inuse.iter().filter(|(n, _)| *n == name).any(|(_, ids)| {
            // the lease not read: an IN-USE file is taken as held
            !lease_read
                || ids
                    .split_whitespace()
                    .filter(|t| t.len() >= ID_MIN)
                    .any(|t| lease.contains(t))
        });
        let why = if recent {
            Some("changed_within_24h")
        } else if used {
            Some("process_uses")
        } else if held {
            Some("lease_holds")
        } else if kb.is_none() {
            Some("size_not_read")
        } else {
            None
        };
        match (why, kb) {
            (None, Some(kb)) => plan.rows.push(Row {
                kind: BUILD_TMP,
                name,
                kb,
            }),
            (Some(w), _) => plan.skipped.push((name, w)),
            (None, None) => plan.skipped.push((name, "size_not_read")),
        }
    }
    for (name, kb) in bundles {
        if !name_ok(&name) || never(&name) {
            continue;
        }
        match kb {
            Some(kb) => plan.rows.push(Row {
                kind: BUNDLE,
                name,
                kb,
            }),
            None => plan.skipped.push((name, "size_not_read")),
        }
    }
    plan
}

/// The act's answer for a remote plan.
pub fn plan_json(host: &str, p: &Plan) -> Value {
    let gb = |kb: u64| (kb as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0;
    let total: u64 = p.rows.iter().map(|r| r.kb).sum();
    json!({
        "done": true, "dry": true, "host": host, "deletes": false,
        "rows": p.rows.iter().map(|r| json!({"kind": r.kind, "name": r.name, "kb": r.kb,
                                             "size_gb": gb(r.kb)})).collect::<Vec<_>>(),
        "skipped": p.skipped.iter().map(|(n, w)| json!({"name": n, "why": w})).collect::<Vec<_>>(),
        "total_gb": gb(total),
        "lease_read": p.lease_read,
    })
}

fn refuse(status: StatusCode, reason: &str) -> Response {
    (
        status,
        Json(json!({"code": "refused", "reason": reason,
            "request_id": crate::guard::request_id()})),
    )
        .into_response()
}

/// `host_clean_plan`'s body: the host's nickname or `"local"`; nothing else read.
pub fn asked_plan(body: &Value) -> Option<String> {
    let o = body.as_object()?;
    if o.keys()
        .any(|k| !matches!(k.as_str(), "type" | "host" | "idem_key"))
    {
        return None;
    }
    let h = o.get("host")?.as_str()?;
    (!h.is_empty() && h.chars().count() <= crate::host_plugin::NAME_MAX).then(|| h.to_owned())
}

static RUNNING: AtomicBool = AtomicBool::new(false);

/// One remote plan (blocking): the hosts file's machine named `name`.
fn remote_plan(name: &str) -> Result<Plan, &'static str> {
    // r41 #8: a preview connects to no host (host_sampler::hosts_for)
    if crate::preview::is_preview() {
        return Err("preview_no_hosts");
    }
    let (_, cfg) = aib_lease::hosts::load_config().map_err(|_| "no_hosts_file")?;
    let h = cfg
        .into_iter()
        .find(|h| h.name == name && h.ssh != "local")
        .ok_or("no_such_host")?;
    if h.os == "windows" {
        return Err(crate::host_sampler::NOT_WINDOWS);
    }
    let ssh = crate::host_ssh::system_ssh().map_err(|_| crate::hosts::NO_SYSTEM_SSH)?;
    let jump = h.jump.as_deref();
    crate::host_sampler::read_config(&ssh, &h, jump)?;
    let mut conn = crate::host_sampler::Conn::open(crate::host_sampler::ssh_cmd(&ssh, &h, jump))
        .ok_or(crate::host_sampler::NOT_STARTED)?;
    let got = conn.ask(b"p\n", PLAN_LIMIT, &crate::timers::HOST_PLAN_WAIT);
    match got {
        Ok((lines, _)) => Ok(read_plan(&lines)),
        Err(crate::host_sampler::GONE) => Err(conn.ended_why()),
        Err(w) => Err(w),
    }
}

/// `act host_clean_plan {host}` (the caller checks the page).
pub async fn plan_act(st: AppState, body: Value) -> Response {
    let Some(host) = asked_plan(&body) else {
        return refuse(StatusCode::BAD_REQUEST, "bad_host_clean_plan");
    };
    if host == LOCAL {
        // disk-clean's own scan: the same table and ids its clean_apply takes
        return crate::disk_clean::scan_act(&st).await;
    }
    if !crate::host_plugin::on(&st).await {
        return refuse(StatusCode::CONFLICT, "plugin_off");
    }
    if RUNNING
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return refuse(StatusCode::CONFLICT, "plan_running");
    }
    let h = host.clone();
    let got = tokio::task::spawn_blocking(move || remote_plan(&h)).await;
    RUNNING.store(false, Ordering::SeqCst);
    match got {
        Ok(Ok(p)) => Json(plan_json(&host, &p)).into_response(),
        Ok(Err(why @ ("no_hosts_file" | "no_such_host" | "preview_no_hosts"))) => {
            refuse(StatusCode::NOT_FOUND, why)
        }
        Ok(Err(why)) => {
            let mut v = json!({"done": false, "dry": true, "host": host, "why": why});
            v["request_id"] = json!(crate::guard::request_id());
            (StatusCode::BAD_GATEWAY, Json(v)).into_response()
        }
        Err(_) => refuse(StatusCode::INTERNAL_SERVER_ERROR, "plan_failed"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(s: &str) -> Vec<String> {
        s.lines().map(str::to_owned).collect()
    }

    /// 9ad07 12-15: a test machine's plan lists finished build output (nothing changed in 24 h,
    /// no process names it, the lease holds none of its IN-USE ids) and old bundles; the seat's
    /// kept receipts and drafts and the runner's folder are never listed; with the lease not read
    /// an IN-USE file is taken as held; nothing is deleted.
    #[test]
    fn a_host_clean_plan_lists_finished_build_output_and_old_bundles_only() {
        let p = read_plan(&lines(
            "AIBP lease {\"state\":\"busy\",\"lease\":{\"run_id\":\"r-abc123\"\nmore\":1}}\n\
             AIBP tgt tgt-done 2097152 0 0\n\
             AIBP tgt tgt-new 4 1 0\n\
             AIBP tgt tgt-run 4 0 1\n\
             AIBP tgt tgt-held 4 0 0\n\
             AIBP inuse tgt-held run-id: r-abc123 seat 18992\n\
             AIBP tgt tgt-gone 4 0 0\n\
             AIBP inuse tgt-gone run-id: r-zzz999\n\
             AIBP tgt tgt-nosize x 0 0\n\
             AIBP tgt rv-18992-kept 4 0 0\n\
             AIBP tgt _work 4 0 0\n\
             AIBP tgt bad/name 4 0 0\n\
             AIBP bundle old.bundle 100\n\
             AIBP bundle drafts-18992.bundle 100\n\
             AIBP bundle rv-18992-a.bundle 100",
        ));
        assert!(p.lease_read);
        let listed: Vec<(&str, &str)> = p.rows.iter().map(|r| (r.kind, r.name.as_str())).collect();
        assert_eq!(
            listed,
            vec![
                (BUILD_TMP, "tgt-done"),
                (BUILD_TMP, "tgt-gone"),
                (BUNDLE, "old.bundle")
            ],
            "reason: rows_wrong {p:?}"
        );
        let why = |n: &str| p.skipped.iter().find(|(x, _)| x == n).map(|(_, w)| *w);
        assert_eq!(
            why("tgt-new"),
            Some("changed_within_24h"),
            "reason: recent_listed"
        );
        assert_eq!(why("tgt-run"), Some("process_uses"), "reason: used_listed");
        assert_eq!(why("tgt-held"), Some("lease_holds"), "reason: held_listed");
        assert_eq!(why("tgt-nosize"), Some("size_not_read"));
        for n in [
            "rv-18992-kept",
            "_work",
            "bad/name",
            "drafts-18992.bundle",
            "rv-18992-a.bundle",
        ] {
            assert!(
                !p.rows.iter().any(|r| r.name == n) && why(n).is_none(),
                "reason: never_listed_shown {n}"
            );
        }
        // the lease cut over two lines is read whole: its id on the second piece still holds
        let cut = read_plan(&lines(
            "AIBP lease {\"queue\":[\"r-q\nueued77\"]}\nAIBP tgt tgt-q 4 0 0\nAIBP inuse tgt-q r-queued77",
        ));
        assert_eq!(
            cut.skipped,
            vec![("tgt-q".to_owned(), "lease_holds")],
            "reason: cut_lease_not_joined"
        );
        // the lease not read: an IN-USE file holds, one without is listed
        let blind = read_plan(&lines(
            "AIBP lease \nAIBP tgt tgt-a 4 0 0\nAIBP inuse tgt-a r-whatever\nAIBP tgt tgt-b 4 0 0",
        ));
        assert!(!blind.lease_read);
        assert_eq!(
            blind.skipped,
            vec![("tgt-a".to_owned(), "lease_holds")],
            "reason: unread_lease_listed"
        );
        assert_eq!(blind.rows.len(), 1);
        // the answer says it deletes nothing
        let v = plan_json("andymini", &p);
        assert_eq!(
            (v["dry"].clone(), v["deletes"].clone()),
            (json!(true), json!(false))
        );
        assert_eq!(v["rows"][0]["size_gb"], 2.0);
        // the act's body
        assert_eq!(
            asked_plan(&json!({"type": PLAN, "host": "andymini"})),
            Some("andymini".into())
        );
        for bad in [
            json!({}),
            json!({"host": ""}),
            json!({"host": 3}),
            json!({"host": "a", "path": "/"}),
        ] {
            assert_eq!(asked_plan(&bad), None, "reason: bad_plan_read {bad}");
        }
    }

    /// The `p` word of the fixed remote loop, run by this computer's own shell over a made-up
    /// `~/wt.noindex`: old build output and an old bundle listed, a new one and a fresh bundle not.
    #[cfg(unix)]
    #[test]
    fn the_remote_plan_word_lists_from_a_made_up_home() {
        let d = tempfile::tempdir().unwrap();
        let w = d.path().join("wt.noindex");
        for t in ["tgt-old", "tgt-new"] {
            std::fs::create_dir_all(w.join(t)).unwrap();
            std::fs::write(w.join(t).join("f"), "x").unwrap();
        }
        std::fs::write(w.join("old.bundle"), vec![0u8; 4096]).unwrap();
        // 9ad07 12-15: only the two shapes are listed; other old things in the same folder
        // (another seat's folder, a cache, a picture) never are, whatever their age
        for o in ["xb-aeb5c/pw", ".codex/cache"] {
            std::fs::create_dir_all(w.join(o)).unwrap();
            std::fs::write(w.join(o).join("f"), "x").unwrap();
        }
        std::fs::write(w.join("wallpaper.jpg"), "j").unwrap();
        std::fs::write(w.join("new.bundle"), "n").unwrap();
        let old = std::time::SystemTime::now() - Duration::from_secs(9 * 86_400);
        for p in [
            w.join("tgt-old").join("f"),
            w.join("tgt-old"),
            w.join("old.bundle"),
            w.join("xb-aeb5c").join("pw").join("f"),
            w.join("xb-aeb5c").join("pw"),
            w.join("xb-aeb5c"),
            w.join(".codex").join("cache").join("f"),
            w.join(".codex").join("cache"),
            w.join(".codex"),
            w.join("wallpaper.jpg"),
        ] {
            std::fs::File::options()
                .write(true)
                .open(&p)
                .or_else(|_| std::fs::File::open(&p))
                .unwrap()
                .set_modified(old)
                .unwrap();
        }
        // the same fixed loop, with HOME the made-up one (the connection clears the rest)
        let mut sh = std::process::Command::new("/bin/sh");
        sh.args(["-c", "HOME=\"$1\"; export HOME; eval \"$2\"", "sh"])
            .arg(d.path())
            .arg(crate::host_sampler::REMOTE_LOOP);
        let mut c = crate::host_sampler::Conn::open(sh).expect("sh started");
        let (got, _) = c
            .ask(
                b"p\n",
                Duration::from_secs(30),
                &crate::timers::HOST_PLAN_WAIT,
            )
            .expect("reason: plan_round");
        let p = read_plan(&got);
        let names: Vec<&str> = p.rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["tgt-old", "old.bundle"],
            "reason: remote_plan_wrong {got:?}"
        );
        assert_eq!(
            p.skipped,
            vec![("tgt-new".to_owned(), "changed_within_24h")],
            "{got:?}"
        );
    }
}
