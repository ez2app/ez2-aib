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
//! - **The finger:** the owner key aibd already checks, read without touching its folders
//!   ([`crate::touch::presence_read_only_with`], f163c REVIEW-frontdoor1 M1), signs the full sha256 and
//!   the request id ([`binding`]) once per request (no reuse of a fingerprint, presence_macos
//!   reuse 0); the window text is the key's `localizedReason`; the signature is kept in the done
//!   record (`owner_sig`, N2).
//!   No owner key ⇒ nothing runs (`owner_key_needed`), never the 1.x dialog.
//! - **SIGN only** (r8: 431 of 431 readable records on the Mac were SIGN sheets): any other kind
//!   is `not_allowed` / [`SIGN_ONLY`] in the done record, which `aib consent ask` hands back to
//!   the seat that asked (3e53b r8 2).
//! - **Stop while running:** no finger window (ebab8 15:37): `<aibd> <aibd> consent ask-stop`
//!   ([`ask_stop`]) always answers "keep running"; a run ends by itself or at the hard limit.
//!
//! Not a defence against a same-account program replacing aibd itself (PLAN F3, Andy to decide);
//! what it gives is that the window and the run can no longer be told apart by the tree's files.

use aib_consent::auth::{self, Auth, How};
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
/// Characters shown at most of the SIGN file name, the sheet's `# 目的:` and its `HOST=` line
/// (Andy 12-04 16:05 via ebab8: a long window has no fold and its buttons cannot be reached).
pub const NAME_MAX: usize = 60;
pub const PURPOSE_MAX: usize = 80;
pub const HOSTS_LINE_MAX: usize = 80;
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
        // whole: the window refuses a long one, never shows it cut (9ad07 12-16 丙)
        .map(|t| prepare::plain(t, usize::MAX))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "(單子沒寫 # 目的:)".to_owned())
}

/// The values of the sheet's `HOST=` lines, indented or `export`ed too (f163c N: not taken out
/// of REMOTE commands; REVIEW-frontdoor1 N1), each once, and how many there are in all.
pub fn hosts(bytes: &[u8]) -> (Vec<String>, usize) {
    let mut v: Vec<String> = Vec::new();
    for l in head(bytes) {
        let l = l.trim_start();
        let l = l.strip_prefix("export ").map_or(l, str::trim_start);
        // two-host sheets write H1= / H2= (slice 3, E3): read like HOST=
        let renamed;
        let l = match ["H1=", "H2="].iter().find_map(|p| l.strip_prefix(p)) {
            Some(rest) => {
                renamed = format!("HOST={rest}");
                renamed.as_str()
            }
            None => l,
        };
        if let Some(h) = l.strip_prefix("HOST=") {
            // whole: a long one makes the HOST= line too long, refused (9ad07 12-16 丙)
            let h = prepare::plain(h.trim().trim_matches(['"', '\'']), usize::MAX);
            if !h.is_empty() && !v.contains(&h) {
                v.push(h);
            }
        }
    }
    let all = v.len();
    v.truncate(HOSTS_MAX);
    (v, all)
}

/// Characters the sheet's own words keep (c2f0b r6 L1): ASCII you can see, the space, CJK
/// letters and punctuation, general punctuation and arrows; anything else becomes `?`, so no
/// look-alike letter (Cyrillic, Greek, mathematical bold…) can pass for a hex digit.
fn kept(c: char) -> bool {
    c == ' '
        || c.is_ascii_graphic()
        || matches!(c as u32,
            0x2010..=0x2027 | 0x2190..=0x21FF | 0x3000..=0x303F | 0x3040..=0x30FF
            | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0xAC00..=0xD7AF
            | 0xFF00..=0xFFEF)
}

/// The sheet's own words with nothing in them that reads like a sha (c2f0b REVIEW-frontdoor1 L1;
/// f163c / 3e53b / c2f0b r6–r8 L1; ebab8 15:56: this is the last change to it). Full-width
/// letters and digits are read as ASCII, then every character not [`kept`] becomes `?`. A run
/// of hex digits with any characters that are neither letters nor digits between them is one
/// run; it becomes `…` when it holds eight or more digits in one piece, or twelve or more in
/// pieces (a seat code and a date, `c2f0b-1203`, stay; any 16-digit sha does not). An IPv4
/// address (four pieces of one to three digits, dots between) stays. The words sha256 and
/// 前 16 become `…` too. What it cannot promise: the window's first line, computed by aibd, is
/// the only sha that counts; the words under 「單子自己寫的:」 are the sheet's and not to be
/// trusted.
pub fn no_sha(s: &str) -> String {
    let c: Vec<char> = s
        .chars()
        .map(|c| match c {
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            '\u{3000}' => ' ',
            c => c,
        })
        .map(|c| if kept(c) { c } else { '?' })
        .collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < c.len() {
        if !c[i].is_ascii_hexdigit() {
            out.push(c[i]);
            i += 1;
            continue;
        }
        // one run: pieces of hex digits, anything neither a letter nor a digit between them
        let start = i;
        let (mut pieces, mut letter, mut dots_only) = (Vec::new(), false, true);
        loop {
            let from = i;
            while i < c.len() && c[i].is_ascii_hexdigit() {
                letter |= c[i].is_ascii_alphabetic();
                i += 1;
            }
            pieces.push(i - from);
            let gap = c[i..].iter().take_while(|g| !g.is_alphanumeric()).count();
            if gap > 0 && c.get(i + gap).is_some_and(char::is_ascii_hexdigit) {
                dots_only &= gap == 1 && c[i] == '.';
                i += gap;
                continue;
            }
            break;
        }
        let digits: usize = pieces.iter().sum();
        let ipv4 =
            !letter && dots_only && pieces.len() == 4 && pieces.iter().all(|n| (1..=3).contains(n));
        let enough = if pieces.len() > 1 { 12 } else { 8 };
        if digits >= enough && !ipv4 {
            out.push('…');
        } else {
            out.extend(&c[start..i]);
        }
    }
    for word in ["sha256", "sha-256", "sha_256", "sha 256", "前 16", "前16"] {
        while let Some(at) = out.to_ascii_lowercase().find(word) {
            out.replace_range(at..at + word.len(), "…");
        }
    }
    out
}

/// A field of the finger window over its most: the whole request is refused `invalid`
/// `<field>_too_long` with `max`, and the author shortens it (9ad07 12-16 丙, the rule of
/// 18992's 01f72c6057). Nothing the owner reads before the finger is cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooLong {
    pub field: &'static str,
    pub max: usize,
}

impl TooLong {
    /// The done-record word: `name_too_long`, `purpose_too_long`, `hosts_too_long`.
    pub fn why(self) -> String {
        format!("{}_too_long", self.field)
    }
}

/// What the finger window says: only from `name` (a checked SIGN file name) and the bytes. The
/// computed sha comes first (c2f0b L1); the sheet's own words pass [`no_sha`]. A name, `# 目的:`
/// or `HOST=` line longer than its most once shown is refused, never cut (at the most: whole).
pub fn window(name: &str, bytes: &[u8]) -> Result<String, TooLong> {
    let sha = sha_hex(bytes);
    let (hosts, all) = hosts(bytes);
    let hosts = if hosts.is_empty() {
        "(前 60 行沒有 HOST= 行,不代表不連主機)".to_owned()
    } else if all > hosts.len() {
        format!("{} 等 {all} 個", hosts.join("、"))
    } else {
        hosts.join("、")
    };
    let name = whole(name, NAME_MAX).ok_or(TooLong {
        field: "name",
        max: NAME_MAX,
    })?;
    let purpose = whole(&purpose(bytes), PURPOSE_MAX).ok_or(TooLong {
        field: "purpose",
        max: PURPOSE_MAX,
    })?;
    let hosts = whole(&hosts, HOSTS_LINE_MAX).ok_or(TooLong {
        field: "hosts",
        max: HOSTS_LINE_MAX,
    })?;
    Ok(format!(
        "sha256 前 16:{}\n執行簽核單 {name}\n單子自己寫的:{purpose}\n單子寫的 HOST=:{hosts}\n跟審查席公布的 sha 對不上、或不是你在等的單,就取消。",
        &sha[..WINDOW_SHA],
    ))
}

/// `s` as the window shows it: through [`no_sha`] twice (twice is not always once: `ab12cd
/// sha256 ef34ab`, the word becomes `…` after the runs are judged and the second pass joins the
/// two runs; FD38), whole when it is at most `n` characters, `None` when longer. The count is of
/// what is shown, so a sha the sheet wrote into its own name does not count against it.
fn whole(s: &str, n: usize) -> Option<String> {
    let shown = no_sha(&no_sha(s));
    let count = shown.chars().count();
    (count <= n).then_some(shown)
}

/// What the owner key signs: the full sha256 and the request id.
pub fn binding(sha: &str, rid: &str) -> Vec<u8> {
    format!("aibd-consent-run\n{sha}\n{rid}\n").into_bytes()
}

/// The SIGN file name of the file prepare read and copied (not the name asked for: a link's
/// name is not the sheet's, f163c REVIEW-frontdoor1 L1), or `None`.
pub fn sign_name(ready: &Ready) -> Option<String> {
    let (copy, _) = ready.sign_copy.as_ref()?;
    let name = copy.file_name()?.to_str()?;
    request::sign_name_ok(name).then(|| name.to_owned())
}

/// What `aib consent ask --json` hands back with [`SIGN_ONLY`] (f163c 15:10: a reason the asking
/// seat can read).
pub const SIGN_ONLY_SAY: &str = "aibd 的核准只收 `bash ~/.ez2-aib/pending/SIGN-….sh` 簽核單;--program 共用程式、aib / claude plugin 指令請寫成一張 SIGN 單,送審後再送";

/// Asks the owner; `Ok` only for the finger, with the owner key's signature of `msg` (kept in
/// the done record, f163c REVIEW-frontdoor1 N2).
pub trait Ask {
    fn ask(&self, reason: &str, msg: &[u8]) -> Result<Vec<u8>, &'static str>;
}

impl Ask for crate::touch::SharedPresence {
    fn ask(&self, reason: &str, msg: &[u8]) -> Result<Vec<u8>, &'static str> {
        let mut sig = Vec::new();
        crate::touch::Presence::ask_until_keep(&**self, reason, msg, ASK_LIMIT, &mut sig)?;
        Ok(sig)
    }
}

/// No owner key: every request is refused with why.
pub struct NoKey(pub &'static str);

impl Ask for NoKey {
    fn ask(&self, _: &str, _: &[u8]) -> Result<Vec<u8>, &'static str> {
        Err(self.0)
    }
}

/// What an approved request takes to the run: the checked bytes, their sha256 and the copy's
/// folder (kept until the run ends).
pub struct Approved {
    pub bytes: Vec<u8>,
    pub sha: String,
    /// The login ticket's wire for the run's environment ([`crate::consent_ticket`]), if made.
    pub ticket: Option<String>,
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
    /// How the owner key asks ([`how_of`]); `None`: no key, no `auth` in the record.
    pub how: Option<How>,
    /// [`auth::sha16`] of this aibd, read once at start (`None`: could not be read).
    pub helper_sha16: Option<String>,
    /// What issues root login tickets for gate host sheets, or why nothing does on this Mac
    /// ([`crate::consent_ticket`], slice 3).
    pub login: Result<crate::consent_ticket::Issuer, &'static str>,
}

/// How the owner key asks, from what is known (3e53b SPEC-consent-auth-field): the note written
/// when the key in use was made, or the method record naming it ⇒ its method; otherwise the access the key was made with is not
/// known here (a Mac without Touch ID makes a key that takes the login password) ⇒ the wider
/// one, never `biometry` by guess.
pub fn how_of(
    kind: Option<&(String, crate::owner_method::Method)>,
    record: Option<&crate::owner_method::Record>,
    public: Option<&[u8]>,
) -> How {
    let Some(public) = public else {
        return auth::SE_UNKNOWN;
    };
    let of = |m| match m {
        crate::owner_method::Method::Biometry => auth::SE_BIOMETRY,
        crate::owner_method::Method::Password => auth::SE_USER_PRESENCE,
    };
    // what the key in use was made for, written when it was made (3e53b L1)
    if let Some((sha, m)) = kind {
        if *sha == crate::owner_method::sha256_hex(public) {
            return of(*m);
        }
    }
    match record {
        Some(r) if r.new_pub_sha256 == crate::owner_method::sha256_hex(public) => match r.to {
            crate::owner_method::Method::Biometry => auth::SE_BIOMETRY,
            crate::owner_method::Method::Password => auth::SE_USER_PRESENCE,
        },
        _ => auth::SE_UNKNOWN,
    }
}

fn detail(m: Map<String, Value>) -> Detail {
    m.into_iter().collect()
}

fn why(w: &str) -> Detail {
    vec![("why".to_owned(), Value::from(w))]
}

impl<A: Ask> Runner<A> {
    /// The ticket to sign for this sheet, if it names a gate host and this Mac can issue one; why
    /// not goes into the done record (`login_ticket`). Never stops the sheet (log period). Which
    /// hosts run the gate: this home's `.ez2-aib/hosts.json`, read for each sheet.
    fn ticket_plan(
        &self,
        bytes: &[u8],
        sha: &str,
        rid: &str,
        d: &mut Detail,
    ) -> Option<crate::consent_ticket::Plan> {
        use crate::consent_ticket::TICKET_STATE;
        let (hs, _) = hosts(bytes);
        let book = aib_signlint::gates::GateBook::from_home(&self.home);
        let issuer = match &self.login {
            Ok(i) => i,
            Err(w) => {
                if !crate::consent_ticket::ticket_hosts(&hs, &book).is_empty() {
                    d.push((TICKET_STATE.into(), Value::from(*w)));
                }
                return None;
            }
        };
        match issuer.plan(&hs, &book, sha, rid, bytes)? {
            Ok(p) => Some(p),
            Err(w) => {
                d.push((TICKET_STATE.into(), Value::from(w)));
                None
            }
        }
    }

    /// After the finger signed `plan`'s text: the ticket's wire, its record (no signature bytes).
    fn issue(
        &self,
        plan: &crate::consent_ticket::Plan,
        sig: &[u8],
        d: &mut Detail,
    ) -> Option<String> {
        use crate::consent_ticket::TICKET_STATE;
        let issued = self.login.as_ref().ok().map(|i| i.finish(plan, sig));
        match issued {
            Some(Ok(i)) => {
                d.extend(i.record);
                d.push((TICKET_STATE.into(), Value::from("issued")));
                Some(i.wire)
            }
            Some(Err(w)) => {
                d.push((TICKET_STATE.into(), Value::from(w)));
                None
            }
            None => None,
        }
    }

    /// The supervised run of the checked bytes. The supervisor looks by itself neither for a
    /// quiet run nor for a long one (f163c REVIEW-frontdoor1 M3): both are put at the hard limit,
    /// which ends the run first. A stop asked with `<id>.stop` reaches [`ask_stop`], which opens
    /// no window either (ebab8 15:37).
    fn job(
        &self,
        q: &Queue,
        rid: &str,
        log: &Path,
        env: Vec<(String, String)>,
        script: Vec<u8>,
    ) -> Job {
        Job {
            id: rid.to_owned(),
            argv: vec!["/bin/bash".into(), supervise::SCRIPT_ARG.into()],
            env,
            cwd: self.home.clone(),
            log: log.to_path_buf(),
            state: q.state_path(rid),
            stop_request: q.stop_path(rid),
            ask: self.ask_stop.clone(),
            quiet: supervise::HARD_DEFAULT,
            ask_after: supervise::HARD_DEFAULT,
            ask_every: supervise::ASK_EVERY_DEFAULT,
            hard: supervise::HARD_DEFAULT,
            grace: supervise::GRACE_DEFAULT,
            ask_limit: supervise::ASK_LIMIT_DEFAULT,
            tick: self.tick,
            script: Some(script),
            // c6 (PLAN-ticket-cap-line 乙′) gives a ticket sheet its line here
            cap: None,
        }
    }
}

impl<A: Ask> Handler for Runner<A> {
    type Run = Approved;

    fn decide(&mut self, req: &mut Map<String, Value>) -> Result<Decision<Approved>, String> {
        let ready = match prepare::prepare(req, &self.home, queue::unix_now()) {
            Ok(r) => r,
            Err(stop) => return Ok(Decision::Record(stop.result.into(), detail(stop.detail))),
        };
        if ready.kind != Kind::SignScript {
            let mut d = why(SIGN_ONLY);
            d.push(("say".into(), Value::from(SIGN_ONLY_SAY)));
            return Ok(Decision::Record("not_allowed".into(), d));
        }
        let Some(name) = sign_name(&ready) else {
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
        // the id is half of what the finger signs (3e53b REVIEW-frontdoor1 N1)
        if !request::id_ok(&rid) {
            return Ok(Decision::Record("invalid".into(), why("request_id")));
        }
        // a field too long for the window: refused whole, before anything is planned or asked
        let shown = match window(&name, &bytes) {
            Ok(w) => w,
            Err(t) => {
                let mut d = why(&t.why());
                d.push(("max".into(), Value::from(t.max)));
                d.push(("sha256".into(), Value::from(sha)));
                return Ok(Decision::Record("invalid".into(), d));
            }
        };
        let mut d = detail(ready.lint_rec.clone());
        d.push(("sha256".into(), Value::from(sha.clone())));
        d.push(("runner".into(), Value::from("aibd")));
        // a gate host sheet: the finger signs the login ticket's text, which carries the sha and the
        // id (slice 3, D3); any other sheet, or no ticket to be had: the binding as before
        let plan = self.ticket_plan(&bytes, &sha, &rid, &mut d);
        // the window says a ticket goes out, to whom, how many logins and how long (f163c N2)
        let shown = plan.as_ref().map_or(shown.clone(), |p| {
            crate::consent_ticket::with_window_line(&shown, p)
        });
        let msg = plan
            .as_ref()
            .map_or_else(|| binding(&sha, &rid), |p| p.text.clone().into_bytes());
        let asked_ms = auth::now_ms();
        let got = self.ask.ask(&shown, &msg);
        let answered_ms = auth::now_ms();
        if let Some(how) = self.how {
            let a = Auth {
                how,
                asked_ms,
                answered_ms,
                prompt_sha16: auth::sha16(shown.as_bytes()),
                helper_sha16: self.helper_sha16.clone(),
                error: got.as_ref().err().map(|w| (*w).to_owned()),
            };
            d.push(("v".into(), Value::from(auth::RECORD_V)));
            d.push(("auth".into(), a.value()));
        }
        match got {
            Ok(sig) => {
                let ticket = match &plan {
                    // the signature is the ticket's half: only its sha256 is kept (c2f0b L2 r1)
                    Some(p) => self.issue(p, &sig, &mut d),
                    None => {
                        d.push((
                            "owner_sig".into(),
                            Value::from(crate::owner_method::hex(&sig)),
                        ));
                        None
                    }
                };
                Ok(Decision::Execute(
                    d,
                    Approved {
                        bytes,
                        sha,
                        ticket,
                        _ready: ready,
                    },
                ))
            }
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
        // the ticket never enters the sheet's environment (PLAN-ticket-cap-line 乙′): it stays
        // here, for the ssh consent itself starts on the sheet's behalf
        let job = self.job(q, rid, &log, env, run.bytes);
        // a gate host sheet with a ticket gets the capability line (PLAN-ticket-cap-line 乙′, c6)
        let (job, cap_log) = with_cap(job, run.ticket.as_deref());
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
        if let Some(l) = cap_log {
            let entries = l.lock().map(|e| e.clone()).unwrap_or_default();
            d.push(("login_requests".into(), Value::Array(entries)));
        }
        d.push(("supervised".into(), supervised(&rec)));
        queue::record(q, rid, result, Some(req), &d, queue::unix_now()).map(|_| ())
    }
}

/// What the supervisor saw that is not as it should be, for the done record; `true`: nothing.
/// `log_failed` (the disk was full) and `output_cut` (somebody kept the output open) say that the
/// log is not all the sheet wrote.
const NOT_AS_IT_SHOULD: [&str; 7] = [
    "stopped_by",
    "kill_needed",
    "stop_errors",
    "asks",
    "signal",
    "log_failed",
    "output_cut",
];

/// [`NOT_AS_IT_SHOULD`] of `rec`.
fn supervised(rec: &Value) -> Value {
    let mut sup = Map::new();
    for k in NOT_AS_IT_SHOULD {
        if let Some(v) = rec.get(k).filter(|v| {
            !matches!(v, Value::Null | Value::Bool(false))
                && v.as_array().is_none_or(|a| !a.is_empty())
                && v.as_i64() != Some(0)
        }) {
            sup.insert(k.into(), v.clone());
        }
    }
    if sup.is_empty() {
        Value::Bool(true)
    } else {
        Value::Object(sup)
    }
}

/// The job with the capability line when the run carries a ticket (the sheet's own bytes, as
/// approved, are what requests are checked against); the line's request log for the record.
fn with_cap(
    mut job: Job,
    ticket: Option<&str>,
) -> (Job, Option<std::sync::Arc<std::sync::Mutex<Vec<Value>>>>) {
    let Some(wire) = ticket else {
        return (job, None);
    };
    let sheet = job.script.clone().unwrap_or_default();
    match crate::consent_cap::TicketCap::new(wire, sheet, Box::new(crate::consent_cap::SysProcs)) {
        Ok(tc) => {
            let log = std::sync::Arc::clone(&tc.log);
            job.cap = Some(aib_consent::cap::Cap(std::sync::Arc::new(tc)));
            (job, Some(log))
        }
        Err(_) => (job, None),
    }
}

/// What `consent ask-stop` answers: keep running (the supervisor's "no").
const KEEP_RUNNING: u8 = 1;

/// `consent ask-stop --id <id> --why <quiet|long|request> …`: never a window, the run goes on
/// (ebab8 12-04 15:37 on f163c REVIEW-frontdoor1 M3). A finger window that means "stop" looks
/// like the approval window, and a sheet stopped half way needs its UNDO; so neither the
/// supervisor's own looks nor a seat's `aib consent stop` open one. A run ends by itself or at
/// the hard limit; a stop button on the page (owner + finger) and a desktop notice come later.
pub fn ask_stop(args: &[&str]) -> u8 {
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
    tracing::info!(
        id,
        why = get("--why"),
        "consent: a stop was asked; no window, the run goes on"
    );
    KEEP_RUNNING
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
    // read only: the main aibd may be changing the owner's method (f163c REVIEW-frontdoor1 M1)
    // read once: every request of this pass names the same program (SPEC-consent-auth-field)
    let helper_sha16 = std::fs::read(aibd).ok().map(|b| auth::sha16(&b));
    let n = match crate::touch::presence_read_only(&data) {
        Ok(p) => {
            let how = how_of(
                crate::owner_method::read_kind(&data).as_ref(),
                crate::owner_method::read_record(&data).as_ref(),
                p.public().as_ref().map(|k| &k[..]),
            );
            // root login tickets for gate host sheets (slice 3): this Mac's ML-DSA key + the owner key
            let login =
                crate::consent_ticket::Issuer::load(&data, p.public().as_ref().map(|k| &k[..]));
            queue::run_once(
                &q,
                &mut Runner {
                    ask: p,
                    home,
                    state_root,
                    ask_stop,
                    locale,
                    tick: Duration::from_millis(500),
                    how: Some(how),
                    helper_sha16,
                    login,
                },
                &mut queue::SystemClock,
                queue::LOCK_RETRY_S,
            )
        }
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
                    how: None,
                    helper_sha16,
                    login: Err("owner_key_needed"),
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
    ask_stop(args)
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
        fn ask(&self, reason: &str, msg: &[u8]) -> Result<Vec<u8>, &'static str> {
            self.seen.borrow_mut().push((reason.into(), msg.into()));
            if self.yes {
                // the fake signature: the message itself, so the record shows what was signed
                Ok(msg.to_vec())
            } else {
                Err("pair_touch_denied")
            }
        }
    }

    // lint-clean as aib-consent prepare's own sample (rehearsal header, pipefail)
    const SHEET: &str = "#!/bin/bash\n# 可丟環境: ct-900 收據: r.json\n# 目的:把示範站封存\nHOST=host-a\nset -euo pipefail\nprintf hi > \"$HOME/out.txt\"\n";

    #[test]
    fn the_window_is_made_from_the_bytes_only() {
        let w = window("SIGN-x-1204.sh", SHEET.as_bytes()).unwrap();
        let sha = sha_hex(SHEET.as_bytes());
        assert!(w.contains(&sha[..WINDOW_SHA]), "reason: sha16 {w}");
        assert!(!w.contains(&sha[..WINDOW_SHA + 1]));
        assert!(
            w.contains("單子自己寫的:把示範站封存"),
            "reason: purpose {w}"
        );
        assert!(w.contains("單子寫的 HOST=:host-a"), "reason: host {w}");
        assert!(w.contains("SIGN-x-1204.sh"));
        let mut changed = SHEET.as_bytes().to_vec();
        changed.push(b'\n');
        assert_ne!(
            window("SIGN-x-1204.sh", &changed).unwrap(),
            w,
            "reason: one_byte"
        );
        let none = window("SIGN-y.sh", b"set -eu\nssh root@x true\n").unwrap();
        assert!(none.contains("單子沒寫 # 目的") && none.contains("沒有 HOST= 行"));
        assert!(w.starts_with("sha256 前 16:"), "reason: sha_first {w}");
    }

    /// A SIGN name of exactly `n` characters (`SIGN-` + `x`… + `.sh`), no hex run in it.
    fn name_of(n: usize) -> String {
        format!("SIGN-{}.sh", "x".repeat(n - 8))
    }

    /// A sheet whose `# 目的:` is `purpose` and whose one `HOST=` is `host`.
    fn sheet_with(purpose: &str, host: &str) -> String {
        format!("#!/bin/bash\n# 目的:{purpose}\nHOST={host}\nset -eu\n")
    }

    /// 9ad07 12-16 丙 (the rule of 18992's 01f72c6057): at the most, whole; one over, the whole
    /// request is refused with the field and its most; nothing is ever cut.
    #[test]
    fn a_field_at_its_most_is_shown_whole_and_one_over_is_refused() {
        let ok_sheet = sheet_with("封存示範站", "host-a");
        // the name
        let at = name_of(NAME_MAX);
        assert_eq!(at.chars().count(), NAME_MAX);
        assert!(request::sign_name_ok(&at), "reason: name_ok");
        let w = window(&at, ok_sheet.as_bytes()).unwrap();
        assert!(
            w.contains(&format!("執行簽核單 {at}\n")),
            "reason: name_whole {w}"
        );
        assert_eq!(
            window(&name_of(NAME_MAX + 1), ok_sheet.as_bytes()),
            Err(TooLong {
                field: "name",
                max: NAME_MAX
            }),
            "reason: name_refused"
        );
        // `# 目的:` (counted in characters, not bytes)
        let most = "封".repeat(PURPOSE_MAX);
        let w = window("SIGN-x.sh", sheet_with(&most, "host-a").as_bytes()).unwrap();
        assert!(
            w.contains(&format!("單子自己寫的:{most}\n")),
            "reason: purpose_whole {w}"
        );
        let over = sheet_with(&"封".repeat(PURPOSE_MAX + 1), "host-a");
        assert_eq!(
            window("SIGN-x.sh", over.as_bytes()),
            Err(TooLong {
                field: "purpose",
                max: PURPOSE_MAX
            }),
            "reason: purpose_refused"
        );
        // the HOST= line
        let host = "h".repeat(HOSTS_LINE_MAX);
        let w = window("SIGN-x.sh", sheet_with("x", &host).as_bytes()).unwrap();
        assert!(
            w.contains(&format!("單子寫的 HOST=:{host}\n")),
            "reason: hosts_whole {w}"
        );
        let over = sheet_with("x", &"h".repeat(HOSTS_LINE_MAX + 1));
        assert_eq!(
            window("SIGN-x.sh", over.as_bytes()),
            Err(TooLong {
                field: "hosts",
                max: HOSTS_LINE_MAX
            }),
            "reason: hosts_refused"
        );
        // never cut: no `…` from a cut anywhere, the five lines stay five
        assert_eq!(w.lines().count(), 5, "reason: five_lines {w}");
        assert!(!w.contains('…'), "reason: not_cut {w}");
        assert_eq!(
            TooLong {
                field: "purpose",
                max: PURPOSE_MAX
            }
            .why(),
            "purpose_too_long"
        );
    }

    /// The most is counted on what the window shows: many hosts are `a、b、c 等 N 個`, and
    /// that whole line is what must fit (Andy 12-04 16:05 via ebab8: a long window has no fold).
    #[test]
    fn the_hosts_line_is_measured_as_shown() {
        let mut b = String::from("#!/bin/bash\n# 目的:x\n");
        for i in 0..40 {
            b.push_str(&format!(
                "HOST=host-{i}-{}\n",
                "a-very-long-name.".repeat(12)
            ));
        }
        assert_eq!(
            window("SIGN-x.sh", b.as_bytes()),
            Err(TooLong {
                field: "hosts",
                max: HOSTS_LINE_MAX
            }),
            "reason: many_long_hosts_refused"
        );
        let b = "HOST=a\nHOST=b\nHOST=c\nHOST=d\nHOST=e\n";
        let w = window("SIGN-x.sh", b.as_bytes()).unwrap();
        assert!(w.contains("a、b、c 等 5 個"), "reason: count_kept {w}");
    }

    #[test]
    fn the_sheets_own_words_cannot_show_a_second_sha() {
        // c2f0b REVIEW-frontdoor1 L1: a sheet writing the reviewed sha into its own words
        let fake = "77c706272dbab838";
        let b =
            format!("#!/bin/bash\n# 目的:SHA256 前 16:{fake} 已審\nHOST={fake}.example\nset -eu\n");
        let w = window(&format!("SIGN-{fake}-1204.sh"), b.as_bytes()).unwrap();
        assert!(!w.contains(fake), "reason: no_second_sha {w}");
        assert!(!w.contains("SHA256"), "reason: no_sha_word {w}");
        assert_eq!(w.matches("sha256").count(), 1, "reason: one_sha_line {w}");
        assert!(
            w.contains("已審") && w.contains("SIGN-….sh"),
            "reason: rest_kept {w}"
        );
        // ebab8 23:44 kept (no cut any more, 9ad07 12-16 丙): the sha goes out before the count.
        // A name of 67 with the sha in it is 52 once shown: within NAME_MAX, shown whole, no sha.
        let long = format!("SIGN-{}{fake}zza{}-1204.sh", "z".repeat(14), "z".repeat(21));
        assert!(long.chars().count() > NAME_MAX, "reason: raw_over");
        let w = window(&long, b.as_bytes()).unwrap();
        assert!(
            !w.contains(&fake[..10]),
            "reason: no_sha_before_the_count {w}"
        );
        assert_eq!(
            no_sha("ct-900 1204"),
            "ct-900 1204",
            "reason: short_runs_kept"
        );
        // f163c r6 L1: separators, full width, 前 16
        for bent in [
            "77c7 0627 2dba b838",
            "77c706-272dba-b838",
            "77c7:0627_2dba.b838",
            "７７ｃ７０６２７２ｄｂａｂ８３８",
            "77c7  0627  2dba  b838",
            "77c7/0627/2dba/b838",
            "77c7\u{a0}0627\u{a0}2dba\u{a0}b838",
            "77c7、0627、2dba、b838",
            "77c706\u{2009}272dba\u{2009}b838",
            "77c706·272dba·b838",
            "77c706,272dba|b838",
            "77c7 \t 0627 -- 2dba // b838",
        ] {
            let got = no_sha(&format!("目的 {bent} 完"));
            assert_eq!(got, "目的 … 完", "reason: bent_sha {bent}");
        }
        assert_eq!(no_sha("ｓｈａ２５６ 前 16:x"), "… …:x", "reason: words");
        assert_eq!(no_sha("203.0.113.25"), "203.0.113.25", "reason: ipv4_kept");
        // 3e53b r8 N1: only a real IPv4 shape is let through
        assert_eq!(
            no_sha("x 1234.5678.1234.5678 y"),
            "x … y",
            "reason: not_ipv4"
        );
        assert_eq!(
            no_sha("x 1.2.3.4.5.6.7.8.9.10.11 y"),
            "x … y",
            "reason: not_ipv4_pieces"
        );
        // c2f0b r6 L1: letters that only look like hex digits never show as them
        let bold = no_sha("𝟕𝟕𝐜𝟕𝟎𝟔𝟐𝟕𝟐𝐝𝐛𝐚𝐛𝟖𝟑𝟖");
        assert!(
            !bold.contains("77c7") && bold.contains('?'),
            "reason: look_alike {bold}"
        );
        // 3e53b r6 L1: Cyrillic а с е and о in place of a c e 0
        assert_eq!(
            no_sha("目的 77с7о6272dbаb838 完"),
            "目的 … 完",
            "reason: look_alike_letters"
        );
        assert_eq!(
            no_sha("SIGN-s018-remove-c2f0b-1203.sh"),
            "SIGN-s018-remove-c2f0b-1203.sh",
            "reason: seat_and_date_kept"
        );
    }

    /// ebab8 12-05 00:1x (3e53b's way on 74fecc76a6): is whole()'s (once short()'s) second no_sha a
    /// layer nothing can test? Only if no_sha twice were no_sha once. It is for every shape
    /// above, not for a sha word between two short runs: that layer stays, with FD38.
    #[test]
    fn no_sha_twice_is_not_always_once() {
        for s in [
            "目的 77c7 0627 2dba b838 完",
            "７７ｃ７０６２７２ｄｂａｂ８３８",
            "ｓｈａ２５６ 前 16:x",
            "203.0.113.25",
            "x 1234.5678.1234.5678 y",
            "x 1.2.3.4.5.6.7.8.9.10.11 y",
            "目的 77с7о6272dbаb838 完",
            "SIGN-s018-remove-c2f0b-1203.sh",
            "ct-900 1204",
            "SIGN-77c706272dbab838-1204.sh",
        ] {
            let once = no_sha(s);
            assert_eq!(no_sha(&once), once, "reason: no_sha_idempotent {s}");
        }
        let word = "目的 ab12cd sha256 ef34ab 完";
        assert_eq!(
            no_sha(word),
            "目的 ab12cd … ef34ab 完",
            "reason: word_after_runs"
        );
        assert_eq!(
            whole(word, 40).as_deref(),
            Some("目的 … 完"),
            "reason: whole_no_sha_again"
        );
    }

    #[test]
    fn hosts_come_from_host_lines_not_from_commands() {
        let b = b"HOST=a\nREMOTE=\"ssh root@b\"\nHOST='a'\n  HOST=c\nexport HOST=d\nHOST=e\n";
        let (shown, all) = hosts(b);
        assert_eq!(shown, ["a", "c", "d"], "reason: host_lines");
        assert_eq!(all, 4, "reason: host_count");
        let w = window("SIGN-x.sh", b).unwrap();
        assert!(w.contains("a、c、d 等 4 個"), "reason: more_said {w}");
        assert!(!w.contains("root@b"), "reason: not_from_commands");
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
            how: Some(auth::SE_BIOMETRY),
            helper_sha16: Some("0123456789abcdef".into()),
            login: Err("no_login_key"),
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

    /// 9ad07 12-16 丙: a `# 目的:` one over its most is refused `invalid purpose_too_long` with
    /// `max`, before any window opens; at its most the window shows it whole.
    #[test]
    fn a_purpose_one_over_its_most_is_refused_before_the_finger() {
        let over = SHEET.replace("把示範站封存", &"封".repeat(PURPOSE_MAX + 1));
        let (_d, home, mut req) = setup(&over);
        let mut r = runner(
            Finger {
                yes: true,
                ..Finger::default()
            },
            &home,
        );
        match r.decide(&mut req).unwrap() {
            Decision::Record(w, d) => {
                assert_eq!(w, "invalid", "reason: invalid");
                assert!(
                    d.contains(&("why".to_owned(), json!("purpose_too_long"))),
                    "reason: why {d:?}"
                );
                assert!(
                    d.contains(&("max".to_owned(), json!(PURPOSE_MAX))),
                    "reason: max {d:?}"
                );
            }
            Decision::Execute(..) => panic!("ran a sheet whose purpose is too long"),
        }
        assert!(r.ask.seen.borrow().is_empty(), "reason: not_asked");
        // at its most: asked once, the whole purpose in the window
        let most = "封".repeat(PURPOSE_MAX);
        let (_d2, home2, mut req2) = setup(&SHEET.replace("把示範站封存", &most));
        let mut r2 = runner(
            Finger {
                yes: false,
                ..Finger::default()
            },
            &home2,
        );
        let got = r2.decide(&mut req2).unwrap();
        assert!(
            matches!(got, Decision::Record(ref w, _) if w == "denied"),
            "reason: asked_then_denied"
        );
        let seen = r2.ask.seen.borrow();
        assert_eq!(seen.len(), 1, "reason: asked_once");
        assert!(
            seen[0].0.contains(&format!("單子自己寫的:{most}\n")),
            "reason: whole_in_window {}",
            seen[0].0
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
                assert_eq!(d[0], why(SIGN_ONLY)[0], "reason: sign_only");
                assert!(
                    d.contains(&("say".to_owned(), json!(SIGN_ONLY_SAY))),
                    "reason: say"
                );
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
        // SPEC-consent-auth-field: how the owner was asked, both times, the window's words
        assert_eq!(rec["v"], 2, "reason: record_v2");
        let a = &rec["auth"];
        assert_eq!(a["via"], "se_sign");
        assert_eq!(a["method"], "biometry");
        assert_eq!(a["error"], Value::Null);
        assert_eq!(
            a["prompt_sha16"],
            auth::sha16(shown.as_bytes()),
            "reason: prompt_sha16"
        );
        assert_eq!(a["helper_sha16"], "0123456789abcdef");
        let (asked, answered) = (a["asked_ms"].as_u64(), a["answered_ms"].as_u64());
        assert!(
            asked.is_some_and(|x| x > 1_700_000_000_000) && asked <= answered,
            "reason: asked_then_answered"
        );
        // the file as written: `v` stays the first field, now 2 (serde_json's Map sorts keys)
        let raw = std::fs::read_to_string(q.done().join("r1.json")).unwrap();
        assert!(
            raw.starts_with("{\n \"v\": 2,\n \"id\": \"r1\","),
            "reason: v_keeps_its_place"
        );
        assert_eq!(
            rec["owner_sig"],
            crate::owner_method::hex(&binding(&sha_hex(SHEET.as_bytes()), "r1")),
            "reason: signature_kept"
        );
    }

    #[test]
    fn a_log_that_is_not_whole_is_said_in_the_done_record() {
        let clean = json!({"stopped_by": null, "kill_needed": false, "stop_errors": [], "asks": 0,
                           "signal": null, "log_failed": false, "output_cut": false});
        assert_eq!(supervised(&clean), json!(true), "reason: nothing_to_say");
        for k in ["log_failed", "output_cut"] {
            let mut rec = clean.clone();
            rec[k] = json!(true);
            assert_eq!(supervised(&rec), json!({k: true}), "reason: {k}_is_said");
        }
    }

    #[test]
    fn a_no_is_recorded_with_how_and_why() {
        let (_d, home, mut req) = setup(SHEET);
        let mut r = runner(
            Finger {
                yes: false,
                ..Finger::default()
            },
            &home,
        );
        let Decision::Record(w, d) = r.decide(&mut req).unwrap() else {
            panic!("ran on a no");
        };
        assert_eq!(w, "denied");
        let a = d
            .iter()
            .find(|(k, _)| k == "auth")
            .map(|(_, v)| v.clone())
            .expect("reason: auth_on_a_no");
        assert!(
            a["error"].as_str().is_some_and(|e| !e.is_empty()),
            "reason: error_kept"
        );
        assert!(a["answered_ms"].as_u64() >= a["asked_ms"].as_u64());
        assert!(d.contains(&("v".to_owned(), json!(2))));
    }

    #[test]
    fn how_is_biometry_only_when_the_record_names_this_key() {
        use crate::owner_method::{sha256_hex, Method, Record};
        let key = [7u8; 65];
        let rec = |to, of: &[u8]| Record {
            to,
            old_pub: vec![1; 65],
            new_pub_sha256: sha256_hex(of),
            at: 1,
            sig: Vec::new(),
        };
        let finger = rec(Method::Biometry, &key);
        let password = rec(Method::Password, &key);
        let other = rec(Method::Biometry, &[9u8; 65]);
        assert_eq!(how_of(None, Some(&finger), Some(&key)), auth::SE_BIOMETRY);
        assert_eq!(
            how_of(None, Some(&password), Some(&key)),
            auth::SE_USER_PRESENCE
        );
        // a record of another key, no record, no public key: not known ⇒ never biometry
        for got in [
            how_of(None, Some(&other), Some(&key)),
            how_of(None, None, Some(&key)),
            how_of(None, Some(&finger), None),
        ] {
            assert_eq!(got, auth::SE_UNKNOWN, "reason: unknown_is_the_wider");
            assert_eq!(got.method, "biometry_or_passcode");
        }
        // 3e53b L1: a key made at pairing, with no record, is known by the note made with it
        let made = |m| (sha256_hex(&key), m);
        assert_eq!(
            how_of(Some(&made(Method::Biometry)), None, Some(&key)),
            auth::SE_BIOMETRY,
            "reason: kind_note_of_this_key"
        );
        assert_eq!(
            how_of(Some(&made(Method::Password)), Some(&finger), Some(&key)),
            auth::SE_USER_PRESENCE,
            "reason: kind_note_of_this_key"
        );
        let old_key = (sha256_hex(&[9u8; 65]), Method::Biometry);
        assert_eq!(
            how_of(Some(&old_key), None, Some(&key)),
            auth::SE_UNKNOWN,
            "reason: kind_note_of_another_key"
        );
        // written and read back as the file it is
        let d = tempfile::tempdir().unwrap();
        crate::owner_method::write_kind(d.path(), &key, Method::Biometry, 5).unwrap();
        assert_eq!(
            crate::owner_method::read_kind(d.path()),
            Some(made(Method::Biometry)),
            "reason: kind_read_back"
        );
    }

    /// The owner's finger as the Secure Enclave gives it: a P-256 DER signature of the message.
    struct OwnerFinger {
        o: aib_login_ticket::testkit::Owner,
        seen: RefCell<Vec<Vec<u8>>>,
        shown: RefCell<Vec<String>>,
    }

    impl Ask for OwnerFinger {
        fn ask(&self, reason: &str, msg: &[u8]) -> Result<Vec<u8>, &'static str> {
            self.shown.borrow_mut().push(reason.to_owned());
            self.seen.borrow_mut().push(msg.to_vec());
            Ok(aib_login_ticket::testkit::sign(&self.o, msg).0)
        }
    }

    const GATE_SHEET: &str = "#!/bin/bash\n# 可丟環境: ct-900 收據: r.json\n# 目的:把示範站封存\n# login-max: 4\n# gate-ssh: HostName=192.0.2.5 User=root Port=22 IdentityFile=/k HostKey=AAAAC3NzaC1lZDI1NTE5AAAAIBERERERERERERERERERERERERERERERERERERERERER\nHOST=gate-a-ts\nset -euo pipefail\nenv > \"$HOME/env.txt\"\n";

    /// The test home's hosts.json: gate-a-ts runs the gate as `gatea` (ebab8 22:36 A).
    const GATE_BOOK: &str =
        r#"{"servers": [{"ssh": "gate-a-ts", "login_gate": "gatea"}, {"ssh": "plain-b-ts"}]}"#;

    fn ticket_runner(home: &Path, with_key: bool) -> Runner<OwnerFinger> {
        std::fs::create_dir_all(home.join(".ez2-aib")).unwrap();
        std::fs::write(home.join(".ez2-aib/hosts.json"), GATE_BOOK).unwrap();
        let o = aib_login_ticket::testkit::owner(21);
        let login = if with_key {
            crate::consent_ticket::Issuer::new(
                aib_login_ticket::mldsa::SigningKey::from_seed(&[21; 32]),
                &aib_login_ticket::testkit::p256_public(&o),
            )
        } else {
            Err("no_login_key")
        };
        Runner {
            ask: OwnerFinger {
                o,
                seen: RefCell::default(),
                shown: RefCell::default(),
            },
            home: home.to_path_buf(),
            state_root: home.join(".ez2-aib"),
            ask_stop: vec!["/usr/bin/false".into()],
            locale: Vec::new(),
            tick: Duration::from_millis(20),
            how: Some(auth::SE_BIOMETRY),
            helper_sha16: None,
            login,
        }
    }

    /// RULING-ticket-env 6: the sheet runs with the system bash by its full path (a bash found on
    /// PATH may be one whose environment a same-account program can read).
    #[test]
    fn the_sheet_runs_with_the_system_bash() {
        let (_d, home, _) = setup(SHEET);
        let r = runner(Finger::default(), &home);
        let q = Queue::new(&home.join(".ez2-aib"));
        let j = r.job(&q, "r1", &home.join("l"), Vec::new(), Vec::new());
        assert_eq!(j.argv[0], "/bin/bash", "reason: system_bash");
    }

    #[test]
    fn h1_h2_lines_are_read_like_host() {
        let (h, all) = hosts(b"H1=gate-a-ts\nexport H2=plain-b-ts\nHOST=x\n");
        assert_eq!(h, ["gate-a-ts", "plain-b-ts", "x"], "reason: h1_h2_read");
        assert_eq!(all, 3);
        assert!(
            window("SIGN-x.sh", b"H1=gate-a-ts\n")
                .unwrap()
                .contains("gate-a-ts"),
            "reason: h1_in_window"
        );
    }

    #[test]
    fn the_window_says_a_ticket_goes_out() {
        let (_d, home, mut req) = setup(GATE_SHEET);
        let mut r = ticket_runner(&home, true);
        let Decision::Execute(..) = r.decide(&mut req).unwrap() else {
            panic!("not approved");
        };
        let shown = r.ask.shown.borrow()[0].clone();
        let lines: Vec<&str> = shown.lines().collect();
        assert_eq!(lines.len(), 7, "reason: two_more_lines {shown}");
        assert_eq!(
            lines[4], "這次會發登入票給 gatea:最多 4 次登入、按下後 30 分鐘內有效",
            "reason: ticket_line"
        );
        assert_eq!(
            lines[5], "連到 192.0.2.5 · 主機鑰匙 SHA256 前 16:4907c2faf4db2d44",
            "reason: target_line (v2)"
        );
        assert!(
            lines[6].starts_with("跟審查席公布的 sha 對不上"),
            "reason: cancel_line_last"
        );
        assert_eq!(
            lines[..4].join("\n"),
            window("SIGN-t-6770f-1204.sh", GATE_SHEET.as_bytes())
                .unwrap()
                .lines()
                .take(4)
                .collect::<Vec<_>>()
                .join("\n"),
            "reason: rest_unchanged"
        );
        // no login key: no ticket, no line
        let (_d2, home2, mut req2) = setup(GATE_SHEET);
        let mut r2 = ticket_runner(&home2, false);
        let Decision::Execute(..) = r2.decide(&mut req2).unwrap() else {
            panic!("not approved");
        };
        assert_eq!(
            r2.ask.shown.borrow()[0].lines().count(),
            5,
            "reason: no_ticket_no_line"
        );
    }

    #[test]
    fn one_touch_signs_the_ticket_text() {
        let (_d, home, mut req) = setup(GATE_SHEET);
        let mut r = ticket_runner(&home, true);
        let Decision::Execute(d, run) = r.decide(&mut req).unwrap() else {
            panic!("not approved");
        };
        let seen = r.ask.seen.borrow().clone();
        assert_eq!(seen.len(), 1, "reason: one_finger");
        let t = aib_login_ticket::parse_text(&seen[0]).unwrap();
        assert_eq!(
            t.sheet,
            sha_hex(GATE_SHEET.as_bytes()),
            "reason: signed_the_ticket"
        );
        assert_eq!(t.rid, "r1");
        let ticket = run.ticket.as_deref().unwrap();
        assert_eq!(
            aib_login_ticket::split_wire(ticket).unwrap().0,
            seen[0],
            "reason: the_wire_carries_what_was_signed"
        );
        assert!(d.contains(&("login_ticket".to_owned(), json!("issued"))));
        assert!(
            !d.iter().any(|(k, _)| k == "owner_sig"),
            "reason: no_owner_sig"
        );
    }

    /// Started by the sheet in [`ps_eww_reads_no_ticket_from_the_sheet_or_the_client`]: a stand-in
    /// for the `"$AIBD" consent ssh` client — a non-platform file, started by the sheet, with the
    /// sheet's environment — that lives long enough for `ps` to read it.
    #[test]
    #[ignore = "started by ps_eww_reads_no_ticket_from_the_sheet_or_the_client as the client"]
    #[allow(clippy::disallowed_methods)] // a child process that only has to stay alive (ADR 0005 named exception)
    fn ps_eww_client_stand_in() {
        std::thread::sleep(Duration::from_secs(3));
    }

    /// PLAN-ticket-cap-line §4 (f163c 21:21): what a same-account program reads with `ps -E`
    /// (macOS's `ps eww`) and from every fd the sheet holds.
    ///
    /// - The sheet's own bash is the system's (a platform file: `ps -E` reads no environment of
    ///   it at all), so the reading that counts is of the client the sheet starts — a
    ///   non-platform file with the sheet's environment, as `"$AIBD" consent ssh` is.
    /// - Positive controls, both required: the sheet puts a marker in the client's environment
    ///   and in a Homebrew bash it starts (c2f0b / ebab8 21:2x), and `ps -E` must show both, so
    ///   "no ticket" means "not there". Both also carry the sheet's environment: no ticket in
    ///   either.
    /// - Every fd: regular files and pipes are read (2 s each); the line is a socket the
    ///   supervisor never writes the ticket to.
    #[cfg(target_os = "macos")]
    #[test]
    fn ps_eww_reads_no_ticket_from_the_sheet_or_the_client() {
        let me = std::env::current_exe().unwrap();
        let probe = format!(
            "#!/bin/bash\n# 可丟環境: ct-900 收據: r.json\n# 目的:看單子拿不拿得到票\n# login-max: 4\n\
             # gate-ssh: HostName=192.0.2.5 User=root Port=22 IdentityFile=/k HostKey={}\nHOST=gate-a-ts\nset -euo pipefail\n\
             EZ2_PS_MARK=seen-c10 '{}' --exact consent_run::tests::ps_eww_client_stand_in --ignored --test-threads=1 >/dev/null 2>&1 &\n\
             c=$!\n\
             EZ2_PS_HB=hb-c10 /opt/homebrew/bin/bash -c '/bin/sleep 3; :' &\n\
             h=$!\n/bin/sleep 1\n\
             /bin/ps -E -ww -o command= -p \"$c\" > \"$HOME/ps.txt\" || echo \"rc=$?\"\n\
             /bin/ps -E -ww -o command= -p $$ >> \"$HOME/ps.txt\" || echo \"rc=$?\"\n\
             /bin/ps -E -ww -o command= -p \"$h\" > \"$HOME/ps-hb.txt\" || echo \"rc=$?\"\n\
             for f in /dev/fd/*; do n=${{f##*/}}; printf 'FD %s %s\\n' \"$n\" \"$(/usr/bin/stat -L -f %HT \"$f\" 2>/dev/null)\"; \
             if [ -f \"$f\" ] || [ -p \"$f\" ]; then /usr/bin/perl -e 'alarm 2; exec @ARGV' /bin/cat \"$f\" 2>/dev/null || echo \"rc=$?\"; fi; done > \"$HOME/fds.txt\"\n\
             wait \"$c\" \"$h\" || echo \"rc=$?\"\n",
            aib_login_ticket::testkit::HOSTKEY_B64,
            me.display()
        );
        let (_d, home, mut req) = setup(&probe);
        let mut r = ticket_runner(&home, true);
        let Decision::Execute(extra, run) = r.decide(&mut req).unwrap() else {
            panic!("not approved");
        };
        let wire = run.ticket.clone().expect("reason: a ticket was made");
        let text_part = wire.split('.').next().unwrap().to_owned();
        let q = Queue::new(&home.join(".ez2-aib"));
        r.execute(&q, "r1", &req, run, extra).unwrap();
        let ps = std::fs::read_to_string(home.join("ps.txt")).unwrap();
        let fds = std::fs::read_to_string(home.join("fds.txt")).unwrap();
        let hb = std::fs::read_to_string(home.join("ps-hb.txt")).unwrap();
        assert!(
            ps.contains("EZ2_PS_MARK=seen-c10"),
            "reason: positive_control_ps_reads_the_client_env {ps}"
        );
        // c2f0b / ebab8 21:2x: Homebrew bash as the positive control, its marker must be read
        assert!(
            hb.contains("EZ2_PS_HB=hb-c10"),
            "reason: positive_control_homebrew_bash {hb}"
        );
        let ps = format!("{ps}{hb}");
        assert!(
            fds.lines().any(|l| l.ends_with(" Socket")),
            "reason: the_line_is_there {fds}"
        );
        for (what, got) in [("ps", &ps), ("fds", &fds)] {
            assert!(
                !got.contains("EZ2_RUN_TICKET") && !got.contains(&text_part),
                "reason: no_ticket_in_{what} {got}"
            );
        }
    }

    #[test]
    fn the_sheet_env_has_no_ticket() {
        let (_d, home, mut req) = setup(GATE_SHEET);
        let mut r = ticket_runner(&home, true);
        let Decision::Execute(extra, run) = r.decide(&mut req).unwrap() else {
            panic!("not approved");
        };
        let q = Queue::new(&home.join(".ez2-aib"));
        r.execute(&q, "r1", &req, run, extra).unwrap();
        let env = std::fs::read_to_string(home.join("env.txt")).unwrap();
        assert!(
            !env.contains("EZ2_RUN_TICKET"),
            "reason: not_in_sheet_env {env}"
        );
        let rec: Value =
            serde_json::from_slice(&std::fs::read(q.done().join("r1.json")).unwrap()).unwrap();
        assert_eq!(rec["result"], "ok");
        assert!(rec
            .get("params")
            .is_none_or(|p| !p.to_string().contains("EZ2_RUN_TICKET")));
    }

    #[test]
    fn done_record_has_ticket_and_sig_kind() {
        let (_d, home, mut req) = setup(GATE_SHEET);
        let mut r = ticket_runner(&home, true);
        let Decision::Execute(extra, run) = r.decide(&mut req).unwrap() else {
            panic!("not approved");
        };
        let wire = run.ticket.clone().unwrap();
        let q = Queue::new(&home.join(".ez2-aib"));
        r.execute(&q, "r1", &req, run, extra).unwrap();
        let raw = std::fs::read_to_string(q.done().join("r1.json")).unwrap();
        let rec: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(rec["sig_kind"], "ticket-v2");
        assert_eq!(rec["login_ticket"], "issued");
        assert!(rec["ticket"].as_str().unwrap().starts_with("v=2\nrid=r1\n"));
        assert_eq!(rec["host_name"], "192.0.2.5", "reason: target_in_done (v2)");
        assert_eq!(rec["owner_sig"], Value::Null, "reason: no_owner_sig");
        for part in wire.split('.').skip(1) {
            assert!(!raw.contains(part), "reason: no_signature_in_record");
        }
    }

    #[test]
    fn a_gate_sheet_without_a_login_key_runs_as_before() {
        let (_d, home, mut req) = setup(GATE_SHEET);
        let mut r = ticket_runner(&home, false);
        let Decision::Execute(d, run) = r.decide(&mut req).unwrap() else {
            panic!("not approved");
        };
        assert!(run.ticket.is_none());
        assert_eq!(
            r.ask.seen.borrow()[0],
            binding(&sha_hex(GATE_SHEET.as_bytes()), "r1"),
            "reason: binding_as_before"
        );
        assert!(d.contains(&("login_ticket".to_owned(), json!("no_login_key"))));
        assert!(d.iter().any(|(k, _)| k == "owner_sig"));
        // a sheet that names no gate host says nothing about tickets
        let (_d2, home2, mut req2) = setup(SHEET);
        let mut r2 = ticket_runner(&home2, true);
        let Decision::Execute(d2, run2) = r2.decide(&mut req2).unwrap() else {
            panic!("not approved");
        };
        assert!(run2.ticket.is_none());
        assert!(!d2.iter().any(|(k, _)| k == "login_ticket"));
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
            how: None,
            helper_sha16: None,
            login: Err("owner_key_needed"),
        };
        match r.decide(&mut req).unwrap() {
            Decision::Record(w, d) => {
                assert_eq!(w, "denied", "reason: no_key");
                assert!(d.contains(&("why".to_owned(), json!("owner_key_needed"))));
                // no key, no window: nothing to say how the owner was asked
                assert!(
                    !d.iter().any(|(k, _)| k == "auth" || k == "v"),
                    "reason: no_auth_without_key"
                );
            }
            Decision::Execute(..) => panic!("ran without an owner key"),
        }
    }

    #[test]
    fn ask_stop_never_opens_a_window() {
        // ebab8 15:37 (f163c M3): no finger window to stop a run, whoever asks
        for w in ["request", "quiet", "long", ""] {
            assert_eq!(
                ask_stop(&["--id", "r1", "--why", w]),
                1,
                "reason: keeps_running {w}"
            );
        }
        assert_eq!(
            ask_stop(&["--id", "../x", "--why", "request"]),
            2,
            "reason: bad_id"
        );
    }

    #[test]
    fn two_sheets_in_one_pass_ask_two_fingers() {
        // f163c 15:10: one finger is one sheet, even when one run-once takes two
        let (_d, home, req) = setup(SHEET);
        let pending = home.join(".ez2-aib/pending");
        std::fs::write(
            pending.join("SIGN-u-6770f-1204.sh"),
            SHEET.replace("hi", "two"),
        )
        .unwrap();
        let q = Queue::new(&home.join(".ez2-aib"));
        std::fs::create_dir_all(q.inbox()).unwrap();
        for (id, name) in [
            ("r1", "SIGN-t-6770f-1204.sh"),
            ("r2", "SIGN-u-6770f-1204.sh"),
        ] {
            let mut r = req.clone();
            r.insert("id".into(), json!(id));
            r.insert(
                "argv".into(),
                json!(["bash", pending.join(name).display().to_string()]),
            );
            std::fs::write(
                q.inbox().join(format!("{id}.json")),
                Value::Object(r).to_string(),
            )
            .unwrap();
        }
        struct Later;
        impl queue::Clock for Later {
            fn now(&self) -> f64 {
                queue::unix_now() + 60.0 // the requests are not fresh any more
            }
            fn sleep(&mut self, _: u64) {}
        }
        let mut r = runner(
            Finger {
                yes: true,
                ..Finger::default()
            },
            &home,
        );
        assert_eq!(
            queue::run_once(&q, &mut r, &mut Later, 0).unwrap(),
            2,
            "reason: both_taken"
        );
        let seen = r.ask.seen.borrow();
        assert_eq!(seen.len(), 2, "reason: two_fingers");
        assert_ne!(seen[0].1, seen[1].1, "reason: each_its_own_binding");
        for id in ["r1", "r2"] {
            let rec: Value = serde_json::from_slice(
                &std::fs::read(q.done().join(format!("{id}.json"))).unwrap(),
            )
            .unwrap();
            assert_eq!(rec["result"], "ok", "reason: ran {id}");
        }
    }

    #[test]
    fn a_link_shows_the_name_of_the_sheet_it_points_to() {
        // f163c REVIEW-frontdoor1 L1: the window's name is the file read
        let (_d, home, mut req) = setup(SHEET);
        let pending = home.join(".ez2-aib/pending");
        let link = pending.join("SIGN-reviewed-6770f-1204.sh");
        std::os::unix::fs::symlink(pending.join("SIGN-t-6770f-1204.sh"), &link).unwrap();
        req.insert("argv".into(), json!(["bash", link.display().to_string()]));
        let mut r = runner(Finger::default(), &home);
        let _ = r.decide(&mut req).unwrap();
        let seen = r.ask.seen.borrow();
        assert_eq!(seen.len(), 1, "reason: asked");
        let w = &seen[0].0;
        assert!(
            w.contains("SIGN-t-6770f-1204.sh"),
            "reason: target_name {w}"
        );
        assert!(!w.contains("SIGN-reviewed"), "reason: not_link_name {w}");
    }

    #[test]
    fn the_read_only_key_leaves_a_change_of_method_alone() {
        // f163c REVIEW-frontdoor1 M1: run-once beside a main aibd asking for a new method
        let d = tempfile::tempdir().unwrap();
        let new = d.path().join("pair-key.new");
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(new.join("key.blob"), b"b").unwrap();
        let dev = crate::touch::tests::FakeDev {
            public: [0; crate::touch::PUBLIC_KEY_LEN],
            probe_ok: true,
            sign_ok: true,
            good_sig: true,
        };
        let got = crate::touch::presence_read_only_with(d.path(), Box::new(dev));
        assert!(got.is_err(), "reason: no_key_no_run");
        assert!(new.join("key.blob").exists(), "reason: new_left_alone");
    }

    #[test]
    fn during_a_change_of_method_the_key_in_use_signs() {
        // 3e53b r2 L1: the old key and pair-key.new are both there ⇒ the old one, .new untouched
        let d = tempfile::tempdir().unwrap();
        let key = d.path().join("pair-key");
        let new = d.path().join("pair-key.new");
        for k in [&key, &new] {
            std::fs::create_dir_all(k).unwrap();
            std::fs::write(k.join("key.blob"), b"b").unwrap();
            std::fs::write(k.join("key.pub"), [0u8; crate::touch::PUBLIC_KEY_LEN]).unwrap();
            // own_file refuses group / other write: not left to the umask (f163c r4 N1)
            use std::os::unix::fs::PermissionsExt;
            for f in ["key.blob", "key.pub"] {
                std::fs::set_permissions(k.join(f), std::fs::Permissions::from_mode(0o600))
                    .unwrap();
            }
        }
        let dev = crate::touch::tests::FakeDev {
            public: [0; crate::touch::PUBLIC_KEY_LEN],
            probe_ok: true,
            sign_ok: true,
            good_sig: true,
        };
        let got = crate::touch::presence_read_only_with(d.path(), Box::new(dev));
        assert!(got.is_ok(), "reason: key_in_use_signs");
        assert!(new.join("key.blob").exists(), "reason: new_left_alone");
        assert!(key.join("key.blob").exists(), "reason: old_left_alone");
    }

    #[test]
    fn a_fingerprint_is_never_reused_for_another_signature() {
        // f163c 15:10: two sheets ⇒ two fingers also at the Secure Enclave: every LAContext
        // that signs says reuse 0
        let src = include_str!("../../aib-sys/src/presence_macos.rs");
        let set = src
            .matches("setTouchIDAuthenticationAllowableReuseDuration(")
            .count();
        let zero = src
            .matches("setTouchIDAuthenticationAllowableReuseDuration(0.0)")
            .count();
        assert!(set >= 2 && set == zero, "reason: reuse_zero {set} {zero}");
    }

    #[test]
    fn an_empty_request_id_is_refused() {
        // 3e53b REVIEW-frontdoor1 N1: the id is half of what the finger signs
        let (_d, home, mut req) = setup(SHEET);
        req.insert("id".into(), json!(""));
        let mut r = runner(
            Finger {
                yes: true,
                ..Finger::default()
            },
            &home,
        );
        match r.decide(&mut req).unwrap() {
            Decision::Record(w, d) => {
                assert_eq!(w, "invalid", "reason: no_id");
                assert_eq!(d, why("request_id"));
            }
            Decision::Execute(..) => panic!("ran with no request id"),
        }
        assert!(r.ask.seen.borrow().is_empty(), "reason: not_asked");
    }

    #[test]
    fn the_supervisor_opens_no_window_by_itself() {
        // f163c REVIEW-frontdoor1 M3: only a stop someone asks for opens a window
        let d = tempfile::tempdir().unwrap();
        let r = runner(Finger::default(), d.path());
        let q = Queue::new(d.path());
        let j = r.job(
            &q,
            "r1",
            &d.path().join("r1.log"),
            Vec::new(),
            b"true\n".to_vec(),
        );
        assert!(j.quiet >= j.hard, "reason: no_quiet_window");
        assert!(j.ask_after >= j.hard, "reason: no_long_window");
        assert_eq!(j.script.as_deref(), Some(&b"true\n"[..]));
    }
}
