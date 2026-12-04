//! The owner-approval agent run by aibd itself (6770f PLAN-consent-frontdoor r9, first part:
//! F1 + F2a; FINDING-consent-frontdoor-writable-3e53b-1204). launchd starts
//! `<aibd> <aibd> consent run-once` and nothing in the 1.x tree is run: the window and what runs
//! after the finger come from one program, and one copy of the bytes.
//!
//! - **One read, one copy** (3e53b r0 M1, r8 1): [`aib_consent::prepare::prepare`] reads the SIGN
//!   sheet with `O_NOFOLLOW`, hashes, lints and copies the same bytes; [`Ready::staged_bytes`]
//!   reads the copy again against that sha256. Those bytes are the window's and the run's: they go
//!   into [`Job::script`] and bash reads them from a pipe (`/dev/fd/<n>`). No path is opened
//!   after the check.
//! - **The window comes from the bytes only** ([`window`], F2a): sha256 (first 16, 3e53b L2), the
//!   sheet's name, the sheet's own `# 目的:` line marked as the sheet's words (f163c N), and its
//!   `HOST=` lines. Nothing in the request reaches it.
//! - **The finger:** the owner key aibd already checks ([`crate::touch::presence_here`]) signs the
//!   full sha256 and the request id ([`binding`]); the window text is the key's `localizedReason`.
//!   No owner key ⇒ nothing runs (`owner_key_needed`), never the 1.x dialog.
//! - **SIGN only** (r8: 431 of 431 readable records on the Mac were SIGN sheets): any other kind
//!   is `not_allowed` / [`SIGN_ONLY`] in the done record, which `aib consent ask` hands back to
//!   the seat that asked (3e53b r8 2).
//! - **Stop while running:** the supervisor asks with `<aibd> <aibd> consent ask-stop`
//!   ([`ask_stop`]): the finger means stop (exit 0), anything else keeps waiting.
//!
//! Not a defence against a same-account program replacing aibd itself (PLAN F3, Andy to decide);
//! what it gives is that the window and the run can no longer be told apart by the tree's files.

use aib_consent::prepare::{self, Ready};
use aib_consent::queue::{self, Decision, Detail, Handler, Queue};
use aib_consent::request::{self, Kind};
use aib_consent::supervise::{self, Job};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The done-record word for a request of any other kind than a SIGN sheet.
pub const SIGN_ONLY: &str = "only_sign_in_2x";
/// sha256 hex digits in the window (3e53b r0 L2: 16 or more).
pub const WINDOW_SHA: usize = 16;
/// The longest the finger window stays open.
pub const ASK_LIMIT: Duration = Duration::from_secs(300);
/// Lines of the sheet looked at for `# 目的:` and `HOST=`.
const HEAD_LINES: usize = 60;
/// `HOST=` lines shown at most.
const HOSTS_MAX: usize = 3;
/// The PATH a sheet runs with (1.x `SAFE_PATH`).
const SAFE_PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin:/opt/homebrew/bin:/usr/local/bin";

/// sha256 of `b` in lower-case hex.
pub fn sha_hex(b: &[u8]) -> String {
    crate::owner_method::sha256_hex(b)
}

fn head(bytes: &[u8]) -> impl Iterator<Item = &str> {
    std::str::from_utf8(bytes)
        .unwrap_or("")
        .lines()
        .take(HEAD_LINES)
}

/// The sheet's own `# 目的:` line, cleaned (or that it has none).
pub fn purpose(bytes: &[u8]) -> String {
    head(bytes)
        .find_map(|l| {
            let t = l.trim_start_matches('#').trim_start();
            (l.starts_with('#') && t.starts_with("目的"))
                .then(|| t.trim_start_matches("目的").trim_start_matches([':', ':']))
        })
        .map(|t| prepare::plain(t, 80))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "(單子沒寫 # 目的:)".to_owned())
}

/// The values of the sheet's `HOST=` lines (f163c N: not taken out of REMOTE commands).
pub fn hosts(bytes: &[u8]) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for l in head(bytes) {
        if let Some(h) = l.strip_prefix("HOST=") {
            let h = prepare::plain(h.trim_matches(['"', '\'']), 60);
            if !h.is_empty() && !v.contains(&h) {
                v.push(h);
            }
        }
    }
    v.truncate(HOSTS_MAX);
    v
}

/// What the finger window says: only from `name` (a checked SIGN file name) and the bytes.
pub fn window(name: &str, bytes: &[u8]) -> String {
    let sha = sha_hex(bytes);
    let hosts = hosts(bytes);
    let hosts = if hosts.is_empty() {
        "單子沒寫 HOST=".to_owned()
    } else {
        hosts.join("、")
    };
    format!(
        "執行簽核單 {name}\nsha256 前 16:{}\n單子自己寫的:{}\n要連的主機:{hosts}\n跟審查席公布的 sha 對不上、或不是你在等的單,就取消。",
        &sha[..WINDOW_SHA],
        purpose(bytes)
    )
}

/// What the owner key signs: the full sha256 and the request id.
pub fn binding(sha: &str, rid: &str) -> Vec<u8> {
    format!("aibd-consent-run\n{sha}\n{rid}\n").into_bytes()
}

/// The SIGN file name of a request (`bash <…>/SIGN-….sh`), or `None`.
pub fn sign_name(req: &Map<String, Value>) -> Option<String> {
    let path = req.get("argv")?.as_array()?.get(1)?.as_str()?;
    let name = Path::new(path).file_name()?.to_str()?;
    request::sign_name_ok(name).then(|| name.to_owned())
}

/// Asks the owner; `Ok` only for the finger.
pub trait Ask {
    fn ask(&self, reason: &str, msg: &[u8]) -> Result<(), &'static str>;
}

impl Ask for crate::touch::SharedPresence {
    fn ask(&self, reason: &str, msg: &[u8]) -> Result<(), &'static str> {
        crate::touch::Presence::ask_until(&**self, reason, msg, ASK_LIMIT)
    }
}

/// No owner key: every request is refused with why.
pub struct NoKey(pub &'static str);

impl Ask for NoKey {
    fn ask(&self, _: &str, _: &[u8]) -> Result<(), &'static str> {
        Err(self.0)
    }
}

/// What an approved request takes to the run: the checked bytes, their sha256 and the copy's
/// folder (kept until the run ends).
pub struct Approved {
    pub bytes: Vec<u8>,
    pub sha: String,
    _ready: Ready,
}

/// The handler of `consent run-once` in aibd.
pub struct Runner<A: Ask> {
    pub ask: A,
    pub home: PathBuf,
    pub state_root: PathBuf,
    /// The program asked to stop a run (`<aibd> <aibd> consent ask-stop`).
    pub ask_stop: Vec<String>,
    /// `LANG` / `EZ2_AIB_LOCALE` passed on to the sheet.
    pub locale: Vec<(String, String)>,
    /// Durations of the supervisor (tests make them short).
    pub tick: Duration,
}

fn detail(m: Map<String, Value>) -> Detail {
    m.into_iter().collect()
}

fn why(w: &str) -> Detail {
    vec![("why".to_owned(), Value::from(w))]
}

impl<A: Ask> Handler for Runner<A> {
    type Run = Approved;

    fn decide(&mut self, req: &mut Map<String, Value>) -> Result<Decision<Approved>, String> {
        let ready = match prepare::prepare(req, &self.home, queue::unix_now()) {
            Ok(r) => r,
            Err(stop) => return Ok(Decision::Record(stop.result.into(), detail(stop.detail))),
        };
        if ready.kind != Kind::SignScript {
            return Ok(Decision::Record("not_allowed".into(), why(SIGN_ONLY)));
        }
        let Some(name) = sign_name(req) else {
            return Ok(Decision::Record("invalid".into(), why("sign_name")));
        };
        // the bytes checked against the sha prepare took: these are shown and run, never the path
        let bytes = match ready.staged_bytes() {
            Ok(Some(b)) => b.program,
            Ok(None) => return Ok(Decision::Record("failed".into(), why("staged_missing"))),
            Err(r) => return Ok(Decision::Record("failed".into(), why(r.code))),
        };
        let sha = sha_hex(&bytes);
        let rid = req
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let mut d = detail(ready.lint_rec.clone());
        d.push(("sha256".into(), Value::from(sha.clone())));
        d.push(("runner".into(), Value::from("aibd")));
        match self.ask.ask(&window(&name, &bytes), &binding(&sha, &rid)) {
            Ok(()) => Ok(Decision::Execute(
                d,
                Approved {
                    bytes,
                    sha,
                    _ready: ready,
                },
            )),
            Err(w) => {
                d.push(("why".into(), Value::from(w)));
                Ok(Decision::Record("denied".into(), d))
            }
        }
    }

    fn execute(
        &mut self,
        q: &Queue,
        rid: &str,
        req: &Map<String, Value>,
        run: Approved,
        extra: Detail,
    ) -> std::io::Result<()> {
        let log = q.done().join(format!("{rid}.log"));
        std::fs::create_dir_all(q.done())?;
        let started = queue::unix_now();
        let mut env = vec![
            ("HOME".to_owned(), self.home.display().to_string()),
            (
                "PATH".to_owned(),
                format!("{SAFE_PATH}:{}", self.home.join(".local/bin").display()),
            ),
            (
                "EZ2_AIB_STATE_ROOT".to_owned(),
                self.state_root.display().to_string(),
            ),
        ];
        env.extend(self.locale.iter().cloned());
        let job = Job {
            id: rid.to_owned(),
            argv: vec!["/bin/bash".into(), supervise::SCRIPT_ARG.into()],
            env,
            cwd: self.home.clone(),
            log: log.clone(),
            state: q.state_path(rid),
            stop_request: q.stop_path(rid),
            ask: self.ask_stop.clone(),
            quiet: supervise::quiet_period(None),
            ask_after: supervise::ASK_AFTER_DEFAULT,
            ask_every: supervise::ASK_EVERY_DEFAULT,
            hard: supervise::HARD_DEFAULT,
            grace: supervise::GRACE_DEFAULT,
            ask_limit: supervise::ASK_LIMIT_DEFAULT,
            tick: self.tick,
            script: Some(run.bytes),
        };
        let rec = supervise::supervise(&job);
        q.cleanup_running(rid);
        let mut d = extra;
        let rc = rec.get("rc").and_then(Value::as_i64);
        let result = match rec.get("result").and_then(Value::as_str) {
            Some("exited") if rc == Some(0) => "ok",
            Some("exited") => "rc_nonzero",
            Some("stopped") => "stopped",
            Some("hard_timeout") => "timeout",
            _ => "failed",
        };
        if result == "failed" {
            let w = rec.get("why").and_then(Value::as_str).unwrap_or("?");
            d.push((
                "why".into(),
                json!(format!("supervise:{}", prepare::plain(w, 80))),
            ));
        }
        d.push(("rc".into(), rc.map_or(Value::Null, Value::from)));
        d.push(("started".into(), json!(started.floor() as i64)));
        d.push(("ended".into(), json!(queue::unix_now().floor() as i64)));
        d.push(("log".into(), json!(log.display().to_string())));
        d.push(("sha256".into(), json!(run.sha)));
        let tail: Vec<Value> = rec
            .get("tail")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .take(3)
                    .map(|x| json!(prepare::plain(x, 300)))
                    .collect()
            })
            .unwrap_or_default();
        d.push(("tail".into(), Value::Array(tail)));
        let mut sup = Map::new();
        for k in ["stopped_by", "kill_needed", "stop_errors", "asks", "signal"] {
            if let Some(v) = rec.get(k).filter(|v| {
                !matches!(v, Value::Null | Value::Bool(false))
                    && v.as_array().is_none_or(|a| !a.is_empty())
                    && v.as_i64() != Some(0)
            }) {
                sup.insert(k.into(), v.clone());
            }
        }
        d.push((
            "supervised".into(),
            if sup.is_empty() {
                Value::Bool(true)
            } else {
                Value::Object(sup)
            },
        ));
        queue::record(q, rid, result, Some(req), &d, queue::unix_now()).map(|_| ())
    }
}

/// `consent ask-stop --id <id> --why <quiet|long|request> …`: the finger means stop (0).
pub fn ask_stop(ask: &dyn Ask, args: &[&str]) -> u8 {
    let get = |k: &str| {
        args.windows(2)
            .find(|w| w[0] == k)
            .map(|w| w[1])
            .unwrap_or("")
    };
    let id = get("--id");
    if !request::id_ok(id) {
        return 2;
    }
    let because = match get("--why") {
        "quiet" => "很久沒有輸出",
        "long" => "跑很久了",
        "request" => "有席位請你停",
        _ => "",
    };
    let reason = format!("要停下簽核單 {id} 嗎?{because}\n按指紋 = 停下整組行程;取消 = 繼續等。");
    match ask.ask(&reason, format!("aibd-consent-stop\n{id}\n").as_bytes()) {
        Ok(()) => 0,
        Err(_) => 1,
    }
}

/// Whether `p` is this aibd (the second argument of the agent's command must be).
#[cfg(target_os = "macos")]
pub fn is_self(p: &str) -> bool {
    let me = std::env::current_exe().and_then(std::fs::canonicalize);
    let it = std::fs::canonicalize(p);
    matches!((me, it), (Ok(a), Ok(b)) if a == b)
}

/// `<aibd> <aibd> consent run-once` under launchd: one pass over the inbox.
#[cfg(target_os = "macos")]
pub fn run_once_here(aibd: &Path) -> u8 {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return 2;
    };
    let state_root = std::env::var_os("EZ2_AIB_STATE_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".ez2-aib"));
    let Some(data) = crate::platform::default_data_dir() else {
        return 2;
    };
    let locale = ["LANG", "EZ2_AIB_LOCALE"]
        .iter()
        .filter_map(|k| std::env::var(k).ok().map(|v| ((*k).to_owned(), v)))
        .collect();
    let a = aibd.display().to_string();
    let ask_stop = vec![a.clone(), a, "consent".into(), "ask-stop".into()];
    let q = Queue::new(&state_root);
    let n = match crate::touch::presence_here(&data) {
        Ok(p) => queue::run_once(
            &q,
            &mut Runner {
                ask: p,
                home,
                state_root,
                ask_stop,
                locale,
                tick: Duration::from_millis(500),
            },
            &mut queue::SystemClock,
            queue::LOCK_RETRY_S,
        ),
        Err(w) => {
            tracing::warn!(why = w, "consent: no owner key, every request is refused");
            queue::run_once(
                &q,
                &mut Runner {
                    ask: NoKey("owner_key_needed"),
                    home,
                    state_root,
                    ask_stop,
                    locale,
                    tick: Duration::from_millis(500),
                },
                &mut queue::SystemClock,
                queue::LOCK_RETRY_S,
            )
        }
    };
    match n {
        Ok(_) => 0,
        Err(e) => {
            tracing::warn!(error = %e, "consent: run-once failed");
            1
        }
    }
}

/// `<aibd> <aibd> consent ask-stop …`.
#[cfg(target_os = "macos")]
pub fn ask_stop_here(args: &[&str]) -> u8 {
    let Some(data) = crate::platform::default_data_dir() else {
        return 2;
    };
    match crate::touch::presence_here(&data) {
        Ok(p) => ask_stop(&p, args),
        Err(_) => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct Finger {
        yes: bool,
        seen: RefCell<Vec<(String, Vec<u8>)>>,
    }

    impl Ask for Finger {
        fn ask(&self, reason: &str, msg: &[u8]) -> Result<(), &'static str> {
            self.seen.borrow_mut().push((reason.into(), msg.into()));
            if self.yes {
                Ok(())
            } else {
                Err("pair_touch_denied")
            }
        }
    }

    // lint-clean as aib-consent prepare's own sample (rehearsal header, pipefail)
    const SHEET: &str = "#!/bin/bash\n# 可丟環境: ct-900 收據: r.json\n# 目的:把 s018 站封存\nHOST=eu02\nset -euo pipefail\nprintf hi > \"$HOME/out.txt\"\n";

    #[test]
    fn the_window_is_made_from_the_bytes_only() {
        let w = window("SIGN-x-1204.sh", SHEET.as_bytes());
        let sha = sha_hex(SHEET.as_bytes());
        assert!(w.contains(&sha[..WINDOW_SHA]), "reason: sha16 {w}");
        assert!(!w.contains(&sha[..WINDOW_SHA + 1]));
        assert!(
            w.contains("單子自己寫的:把 s018 站封存"),
            "reason: purpose {w}"
        );
        assert!(w.contains("要連的主機:eu02"), "reason: host {w}");
        assert!(w.contains("SIGN-x-1204.sh"));
        let mut changed = SHEET.as_bytes().to_vec();
        changed.push(b'\n');
        assert_ne!(window("SIGN-x-1204.sh", &changed), w, "reason: one_byte");
        let none = window("SIGN-y.sh", b"set -eu\nssh root@x true\n");
        assert!(none.contains("單子沒寫 # 目的") && none.contains("單子沒寫 HOST="));
    }

    #[test]
    fn hosts_come_from_host_lines_not_from_commands() {
        let b = b"HOST=a\nREMOTE=\"ssh root@b\"\nHOST='a'\nHOST=c\nHOST=d\nHOST=e\n";
        assert_eq!(hosts(b), ["a", "c", "d"], "reason: host_lines");
    }

    /// A home with a SIGN sheet in `~/.ez2-aib/pending` and a request for it.
    fn setup(body: &str) -> (tempfile::TempDir, PathBuf, Map<String, Value>) {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().to_path_buf();
        let pending = home.join(".ez2-aib/pending");
        std::fs::create_dir_all(&pending).unwrap();
        let sheet = pending.join("SIGN-t-6770f-1204.sh");
        std::fs::write(&sheet, body).unwrap();
        let req: Map<String, Value> = serde_json::from_value(json!({
            "argv": ["bash", sheet.display().to_string()],
            "summary": "請求裡的字不會上窗 PLEASE-SHOW-ME",
            "strong": true, "seat": "6770f", "t": queue::unix_now() as i64, "id": "r1"
        }))
        .unwrap();
        (d, home, req)
    }

    fn runner(ask: Finger, home: &Path) -> Runner<Finger> {
        Runner {
            ask,
            home: home.to_path_buf(),
            state_root: home.join(".ez2-aib"),
            ask_stop: vec!["/usr/bin/false".into()],
            locale: Vec::new(),
            tick: Duration::from_millis(20),
        }
    }

    #[test]
    fn nothing_from_the_request_reaches_the_window() {
        let (_d, home, mut req) = setup(SHEET);
        let mut r = runner(
            Finger {
                yes: false,
                ..Finger::default()
            },
            &home,
        );
        let got = r.decide(&mut req).unwrap();
        let seen = r.ask.seen.borrow();
        assert_eq!(seen.len(), 1, "reason: asked_once");
        assert!(
            !seen[0].0.contains("PLEASE-SHOW-ME"),
            "reason: no_request_words"
        );
        let signed = String::from_utf8_lossy(&seen[0].1).into_owned();
        assert!(
            signed.contains(&sha_hex(SHEET.as_bytes())) && signed.contains("r1"),
            "reason: binding {signed}"
        );
        assert!(
            matches!(got, Decision::Record(ref w, _) if w == "denied"),
            "reason: denied"
        );
    }

    #[test]
    fn only_sign_sheets_are_taken() {
        let (_d, home, mut req) = setup(SHEET);
        req.insert("argv".into(), json!(["aib", "now"]));
        let mut r = runner(
            Finger {
                yes: true,
                ..Finger::default()
            },
            &home,
        );
        match r.decide(&mut req).unwrap() {
            Decision::Record(w, d) => {
                assert_eq!(w, "not_allowed");
                assert_eq!(d, why(SIGN_ONLY), "reason: sign_only");
            }
            Decision::Execute(..) => panic!("ran a non-SIGN request"),
        }
        assert!(r.ask.seen.borrow().is_empty(), "reason: not_asked");
    }

    #[test]
    fn what_runs_is_the_bytes_shown_even_when_the_file_changes_after() {
        let (_d, home, mut req) = setup(SHEET);
        let mut r = runner(
            Finger {
                yes: true,
                ..Finger::default()
            },
            &home,
        );
        let Decision::Execute(extra, run) = r.decide(&mut req).unwrap() else {
            panic!("not approved");
        };
        let shown = r.ask.seen.borrow()[0].0.clone();
        // after the finger: the sheet and its copy are changed on disk
        let sheet = home.join(".ez2-aib/pending/SIGN-t-6770f-1204.sh");
        std::fs::write(&sheet, "printf swapped > \"$HOME/out.txt\"\n").unwrap();
        let q = Queue::new(&home.join(".ez2-aib"));
        r.execute(&q, "r1", &req, run, extra).unwrap();
        let out = std::fs::read_to_string(home.join("out.txt")).unwrap();
        assert_eq!(out.trim(), "hi", "reason: ran_the_shown_bytes");
        let rec: Value =
            serde_json::from_slice(&std::fs::read(q.done().join("r1.json")).unwrap()).unwrap();
        assert_eq!(rec["result"], "ok");
        assert_eq!(
            rec["sha256"],
            sha_hex(SHEET.as_bytes()),
            "reason: recorded_sha"
        );
        assert!(shown.contains(&sha_hex(SHEET.as_bytes())[..WINDOW_SHA]));
        assert_eq!(rec["runner"], "aibd");
    }

    #[test]
    fn no_owner_key_runs_nothing() {
        let (_d, home, mut req) = setup(SHEET);
        let mut r = Runner {
            ask: NoKey("owner_key_needed"),
            home: home.clone(),
            state_root: home.join(".ez2-aib"),
            ask_stop: Vec::new(),
            locale: Vec::new(),
            tick: Duration::from_millis(20),
        };
        match r.decide(&mut req).unwrap() {
            Decision::Record(w, d) => {
                assert_eq!(w, "denied", "reason: no_key");
                assert!(d.contains(&("why".to_owned(), json!("owner_key_needed"))));
            }
            Decision::Execute(..) => panic!("ran without an owner key"),
        }
    }

    #[test]
    fn ask_stop_is_a_stop_only_on_the_finger() {
        let yes = Finger {
            yes: true,
            ..Finger::default()
        };
        assert_eq!(
            ask_stop(&yes, &["--id", "r1", "--why", "quiet"]),
            0,
            "reason: finger_stops"
        );
        assert!(yes.seen.borrow()[0].0.contains("r1"));
        let no = Finger::default();
        assert_eq!(
            ask_stop(&no, &["--id", "r1", "--why", "long"]),
            1,
            "reason: cancel_waits"
        );
        assert_eq!(
            ask_stop(&yes, &["--id", "../x", "--why", "long"]),
            2,
            "reason: bad_id"
        );
    }
}
