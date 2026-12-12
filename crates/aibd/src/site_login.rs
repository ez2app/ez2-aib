// SPDX-License-Identifier: Apache-2.0
//! The site card's login without a password (SPEC-site-login-card r7; afb95
//! REVIEW-plan-site-login-card-impl C1–C6): three page acts on an owner card.
//!
//! - [`token_from`]: the one-time token, 43 of the 62 letters and digits, each from one random
//!   byte below 248 (= 62 × 4) so every letter is as likely; the host's `loginlink::token_from`
//!   and the site's plugin take the same shape (`^[A-Za-z0-9]{43}$`).
//! - [`token_sha256`]: what the host is given, the SHA-256 of the token's text in lowercase hex
//!   (the plugin's `hash('sha256', $t)`), never of the random bytes.
//! - [`login_ok`]: a WordPress `user_login` as a plan line may carry it.
//! - [`window_text`]: the owner's window, the fixed words first and the site's display name
//!   last, the only part cut.
//! - [`Recent`]: the last ten logins of each site, kept on this computer as a hint only (a seat
//!   of the same account can change the file; the owner reads the login in the window). Never a
//!   link, a token, a hash or an address.
//!
//! Nothing here is logged: the request log names the act only.

use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use serde::{Deserialize, Serialize};
use sha2::Digest as _;

use crate::api::AppState;
use crate::site_op_web as web;

pub const ADMINS: &str = "site_login_admins";
pub const OPEN: &str = "site_login_open";
pub const RECENT: &str = "site_login_recent";

/// Every act of this module, for `seat_input::PAGE_ACTS`.
pub const ACTS: [&str; 3] = [ADMINS, OPEN, RECENT];

/// The owner's window for one login.
pub const OP: &str = "site.login_open";

/// The token's letters, as the host's and the plugin's.
const ALPHABET: &[u8; 62] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
/// The token's length: about 256 bits.
pub const TOKEN_LEN: usize = 43;
/// A byte is taken only below this (62 × 4), so `% 62` favours no letter.
const BYTE_BELOW: u8 = 248;
/// How many times the system is asked for more bytes before giving up.
const FILLS_MAX: usize = 8;

/// The longest `user_login` WordPress keeps.
pub const LOGIN_MAX: usize = 60;
/// The site's display name in the window, cut here (characters).
pub const NAME_MAX: usize = 16;

/// Rows kept per site.
pub const RECENT_MAX: usize = 10;
/// The only `why` of a row that did not log in.
pub const WHYS: [&str; 4] = [
    "finger_cancelled",
    "host_unreachable",
    "not_admin",
    "link_failed",
];
/// The only `from` today: the owner's host page (`seat:<id>` is kept for later).
pub const FROM_PAGE: &str = "host_page";

/// The file the rows are kept in, under aibd's data folder, owner only.
pub const RECENT_FILE: &str = "site-login-recent.json";

/// A token from `fill` (the system's random bytes; a test gives its own): `None` when the
/// system gave no bytes, or too few usable ones after [`FILLS_MAX`] asks.
pub fn token_from(mut fill: impl FnMut(&mut [u8]) -> Result<(), ()>) -> Option<String> {
    let mut out = String::with_capacity(TOKEN_LEN);
    for _ in 0..FILLS_MAX {
        let mut buf = [0u8; 64];
        fill(&mut buf).ok()?;
        for b in buf {
            if b < BYTE_BELOW {
                out.push(char::from(ALPHABET[usize::from(b % 62)]));
                if out.len() == TOKEN_LEN {
                    return Some(out);
                }
            }
        }
    }
    None
}

/// A token from the system's random bytes.
pub fn new_token() -> Option<String> {
    token_from(|b| getrandom::fill(b).map_err(|_| ()))
}

/// The token's shape, as the plugin takes it.
pub fn token_ok(t: &str) -> bool {
    t.len() == TOKEN_LEN && t.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// SHA-256 of the token's text, lowercase hex.
pub fn token_sha256(token: &str) -> String {
    let d = sha2::Sha256::digest(token.as_bytes());
    d.iter().map(|b| format!("{b:02x}")).collect()
}

/// A WordPress `user_login` as a plan line carries it: letters, digits and `_ . @ -`, 1–60.
pub fn login_ok(login: &str) -> bool {
    (1..=LOGIN_MAX).contains(&login.len())
        && login
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'@' | b'-'))
}

/// The owner's window: the site and the login (aibd's own record, already checked) first; the
/// display name, a word the site can change, last and alone cut ([`crate::owner_ok`]'s rule).
pub fn window_text(domain: &str, code: &str, login: &str, name: &str) -> String {
    let site = format!("{domain}({code})");
    let who = format!("帳號 {login}");
    let name = crate::owner_ok::object_shown(name);
    crate::owner_ok::fixed_then_cut(&["登入網站後台", &site, &who], name.trim(), NAME_MAX)
}

/// The page's `site_login_admins` / `site_login_recent` body.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteRaw {
    #[serde(rename = "type")] // the act's type
    _kind: String,
    pub host_id: String,
    pub site_code: String,
}

/// The page's `site_login_open` body: no hash, no token, no link (any of them ⇒ refused).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpenRaw {
    #[serde(rename = "type")] // the act's type: site_login_open
    _kind: String,
    pub host_id: String,
    pub site_code: String,
    pub login: String,
    pub ticket: Option<String>,
}

/// One login, kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    /// RFC 3339
    pub at: String,
    pub login: String,
    pub name: String,
    pub from: String,
    pub ok: bool,
    /// one of [`WHYS`] when not `ok`
    pub why: Option<String>,
}

impl Row {
    /// Only what a row may hold: a login of [`login_ok`], a `why` of [`WHYS`], a known `from`.
    pub fn ok_shape(&self) -> bool {
        login_ok(&self.login)
            && self.name.chars().count() <= 200
            && self.from == FROM_PAGE
            && self.at.len() <= 40
            && match &self.why {
                None => self.ok,
                Some(w) => !self.ok && WHYS.contains(&w.as_str()),
            }
    }
}

/// Every site's rows, newest last; key `<host_id> <site_code>`.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recent(pub std::collections::BTreeMap<String, Vec<Row>>);

fn key(host_id: &str, site: &str) -> String {
    format!("{host_id} {site}")
}

impl Recent {
    /// The file read; a missing or unreadable one is empty (a hint, not a record).
    pub fn load(data: &std::path::Path) -> Recent {
        std::fs::read(data.join(RECENT_FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, data: &std::path::Path) -> std::io::Result<()> {
        let b = serde_json::to_vec(self).map_err(std::io::Error::other)?;
        crate::platform::write_private_file(&data.join(RECENT_FILE), &b)
    }

    /// A row added; the site keeps its newest [`RECENT_MAX`]. A row of another shape is dropped.
    pub fn push(&mut self, host_id: &str, site: &str, row: Row) {
        if !row.ok_shape() {
            return;
        }
        let rows = self.0.entry(key(host_id, site)).or_default();
        rows.push(row);
        let over = rows.len().saturating_sub(RECENT_MAX);
        rows.drain(..over);
    }

    /// The site's rows, newest first, only those of [`Row::ok_shape`].
    pub fn rows(&self, host_id: &str, site: &str) -> Vec<Row> {
        let rows = self.0.get(&key(host_id, site)).cloned().unwrap_or_default();
        let mut rows: Vec<Row> = rows.into_iter().filter(Row::ok_shape).collect();
        let over = rows.len().saturating_sub(RECENT_MAX);
        rows.drain(..over);
        rows.reverse();
        rows
    }

    /// The login used last that worked, for the page's default.
    pub fn last(&self, host_id: &str, site: &str) -> Option<String> {
        self.rows(host_id, site)
            .into_iter()
            .find(|r| r.ok)
            .map(|r| r.login)
    }
}

// ---- the host: one plan, the owner's signature over its bytes, then the link ----------------

/// The signed plan's action word: written here only (afb95 r4 L1); [`plan_line`] is the only line
/// that carries it to the host.
const ACTION: &str = "login-link";
/// The first line of the bytes the owner signs for a v3 plan (the host's `signing_payload`).
const V3: &str = "ez2-site-op-v3";
/// The one line that asks the host for a login plan: the hash of a token [`open`] made itself
/// a moment before, never a hash from anywhere else.
fn plan_line(code: &str, token: &str, login: &str) -> Option<String> {
    (crate::site_op_sign::site_code_ok(code) && token_ok(token) && login_ok(login))
        .then(|| format!("site-plan {ACTION} {code} {} {login}", token_sha256(token)))
}

/// The line that carries the owner's signature of the plan to the host.
fn apply_line(plan_id: &str, der: &[u8]) -> String {
    let proof = crate::site_op_sign::apply_body(plan_id, der);
    format!("site-apply {proof}")
}

/// The line that asks how the operation `op` stands.
fn status_line(op: &str) -> String {
    format!("site-op-status {op}")
}

/// The gate's answer to [`plan_line`] (signedplan `answer`): its lines in this order, each
/// `key value`, `plan_sha256` the same as `plan_id`.
const ANSWER_KEYS: [&str; 12] = [
    "plan_id",
    "plan_sha256",
    "tenant",
    "serial",
    "action",
    "target",
    "nonce",
    "expires_at",
    "member",
    "domain",
    "token_sha256",
    "login",
];

/// A login plan as the gate answered it, read strictly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginPlan {
    pub plan_id: String,
    pub tenant: String,
    pub serial: String,
    pub target: String,
    pub nonce: String,
    pub expires_at: u64,
    pub member: String,
    pub domain: String,
    pub token_sha256: String,
    pub login: String,
}

fn lower_hex(s: &str, n: usize) -> bool {
    s.len() == n && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The gate's lines read as a login plan; anything else is `site_op_plan_unreadable`.
pub fn parse_answer(lines: &[String]) -> Result<LoginPlan, &'static str> {
    const BAD: &str = "site_op_plan_unreadable";
    if lines.len() != ANSWER_KEYS.len() {
        return Err(BAD);
    }
    let mut v = Vec::new();
    for (l, k) in lines.iter().zip(ANSWER_KEYS) {
        let x = l
            .strip_prefix(k)
            .and_then(|r| r.strip_prefix(' '))
            .filter(|x| !x.is_empty() && x.bytes().all(|b| b.is_ascii_graphic()))
            .ok_or(BAD)?;
        v.push(x);
    }
    let [id, sha, tenant, serial, action, target, nonce, expires, member, domain, hash, login] =
        v[..]
    else {
        return Err(BAD);
    };
    let shaped = lower_hex(id, 64)
        && sha == id
        && (1..=32).contains(&tenant.len())
        && tenant
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && lower_hex(serial, 16)
        && action == ACTION
        && crate::site_op_sign::site_code_ok(target)
        && lower_hex(nonce, 64)
        && expires.bytes().all(|b| b.is_ascii_digit())
        && (1..=64).contains(&member.len())
        && crate::site_op_sign::domain_ok(domain)
        && lower_hex(hash, 64)
        && login_ok(login);
    let expires_at = expires.parse().ok().filter(|_| shaped).ok_or(BAD)?;
    Ok(LoginPlan {
        plan_id: id.into(),
        tenant: tenant.into(),
        serial: serial.into(),
        target: target.into(),
        nonce: nonce.into(),
        expires_at,
        member: member.into(),
        domain: domain.into(),
        token_sha256: hash.into(),
        login: login.into(),
    })
}

/// The bytes the owner signs and the gate verifies (`site_operation_proof::signing_payload`,
/// LoginLink): every signed line of the plan in its order, then its id, nonce and end. The
/// `login` line's place is the host half's to pin (001c4's vector, r25).
pub fn payload(p: &LoginPlan) -> String {
    format!(
        "{V3}\n{}\n{}\n{ACTION}\n{}\nmember {}\ndomain {}\ntoken_sha256 {}\nlogin {}\n{}\n{}\n{}\n",
        p.tenant,
        p.serial,
        p.target,
        p.member,
        p.domain,
        p.token_sha256,
        p.login,
        p.plan_id,
        p.nonce,
        p.expires_at
    )
}

/// What `owner_ok::signing_allowed` lets the owner's key sign for [`OP`]: a v3 login plan only.
pub fn signs_login(msg: &[u8]) -> bool {
    let mut l = msg.split(|b| *b == b'\n');
    l.next() == Some(V3.as_bytes()) && l.nth(2) == Some(ACTION.as_bytes()) && msg.ends_with(b"\n")
}

/// The plan may be signed now: not past its end, and no longer-lived than the gate allows.
fn fresh(p: &LoginPlan, now: u64) -> bool {
    p.expires_at > now && p.expires_at <= now + crate::site_op_sign::MAX_VALIDITY
}

/// One token waiting for its window, in memory only (never written, never logged).
struct Kept {
    host_id: String,
    domain: String,
    name: String,
    plan: LoginPlan,
    token: String,
    /// dropped at this unix second (afb95 C4): the plan's end or the ticket's life, the sooner
    until: u64,
}

fn kept() -> &'static std::sync::Mutex<Vec<Kept>> {
    static K: std::sync::OnceLock<std::sync::Mutex<Vec<Kept>>> = std::sync::OnceLock::new();
    K.get_or_init(Default::default)
}

/// Kept for `host_id`, the same site and login's earlier one dropped.
fn keep(k: Kept, now: u64) {
    let mut g = kept().lock().unwrap_or_else(|e| e.into_inner());
    g.retain(|x| {
        x.until > now
            && !(x.host_id == k.host_id
                && x.plan.target == k.plan.target
                && x.plan.login == k.plan.login)
    });
    g.push(k);
}

/// The kept one for this site and login, taken out: once only.
fn take(host_id: &str, code: &str, login: &str, now: u64) -> Option<Kept> {
    let mut g = kept().lock().unwrap_or_else(|e| e.into_inner());
    g.retain(|x| x.until > now);
    let i = g
        .iter()
        .position(|x| x.host_id == host_id && x.plan.target == code && x.plan.login == login)?;
    Some(g.swap_remove(i))
}

/// The owner's window for one kept plan: the same ask when it is raised and when its ticket is
/// used, so the ticket is bound to this plan's id (its every byte; afb95 §3) and to the site
/// and login.
fn ask_of(host_id: &str, k: &Kept, by: &str) -> crate::owner_ok::Ask {
    crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation: OP,
        resource: format!("ez2:{host_id}:login:{}", k.domain),
        params: json!({
            "host_id": host_id,
            "site_code": k.plan.target,
            "domain": k.domain,
            "login": k.plan.login,
            "name": k.name,
            "plan_id": k.plan.plan_id,
        })
        .to_string()
        .into_bytes(),
        by: by.to_owned(),
    }
}

/// The window's words for [`OP`] from its params (`owner_ok::plain_words`), each read again.
pub fn plain_words(v: &Value) -> Option<String> {
    let domain = v["domain"]
        .as_str()
        .filter(|d| crate::site_op_sign::domain_ok(d))?;
    let code = v["site_code"]
        .as_str()
        .filter(|c| crate::site_op_sign::site_code_ok(c))?;
    let login = v["login"].as_str().filter(|l| login_ok(l))?;
    Some(window_text(domain, code, login, v["name"].as_str()?))
}

/// One administrator as the host lists them ([`crate::site_card_read`] read the line).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Admin {
    pub login: String,
    pub name: String,
}

/// The administrators the host lists, and whether the site has more than that.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub admins: Vec<Admin>,
    pub more: bool,
}

impl Listed {
    /// The name of `login` as listed. A login not in a list that was cut is `not_listed`: the
    /// host did not say it is no administrator (aeb5c 12-12 L2).
    fn name_of(self, login: &str) -> Result<String, &'static str> {
        let no = if self.more { "not_listed" } else { "not_admin" };
        let mut admins = self.admins.into_iter();
        admins.find(|a| a.login == login).map(|a| a.name).ok_or(no)
    }

    /// What `site_login_admins` answers. The login used last is named only when listed.
    fn answer(&self, last: Option<String>) -> Value {
        let last = last.filter(|l| self.admins.iter().any(|a| &a.login == l));
        json!({"admins": self.admins, "last": last, "more": self.more})
    }
}

/// The host's list ([`crate::site_card_read::Read::Admins`]: each login's shape looked at, once
/// each), the names as a window may show them. No e-mail and no user number is ever read.
pub fn admins_of(read: crate::site_card_read::Read) -> Result<Listed, &'static str> {
    use crate::site_card_read::Read;
    let (list, more) = match read {
        Read::Admins(list, more) => (list, more),
        Read::No { code, .. } => return Err(code),
        _ => return Err("site_op_unreadable"),
    };
    let shown = |n: &str| crate::owner_ok::object_shown(n).chars().take(200).collect();
    let admins = list
        .into_iter()
        .map(|(login, name)| Admin {
            login,
            name: shown(&name),
        })
        .collect();
    Ok(Listed { admins, more })
}

/// The site's administrators asked of the host now: `entry site <code> login-admins` on the owner
/// card, the line both sides share ([`aib_cloud::entryline::line`]).
async fn admins_now(st: &AppState, host_id: &str, code: &str) -> Result<Listed, &'static str> {
    let site = aib_cloud::entryline::Code8::new(code).ok_or("site_op_bad_target")?;
    let ask = aib_cloud::entryline::EntryAsk::LoginAdmins;
    web::ask_entry_waiting(st, host_id.to_owned(), site, ask)
        .await
        .and_then(admins_of)
}

/// The site's domain and whether it runs, from the owner card's own `sites` list (afb95 C3:
/// never the plan's word alone).
fn domain_of(rows: &Value, code: &str) -> Result<String, &'static str> {
    let row = rows
        .as_array()
        .and_then(|a| a.iter().find(|r| r["site_code"] == code))
        .ok_or("site_op_bad_target")?;
    if row["state"] != "running" {
        return Err("site_stopped");
    }
    row["domain"]
        .as_str()
        .filter(|d| crate::site_op_sign::domain_ok(d))
        .map(str::to_owned)
        .ok_or("site_op_bad_target")
}

/// The page's word for a gate's no (its LG_E table): signed plans not opened for this customer
/// are `login_closed`; a host not reached is `host_unreachable`.
fn said(why: &'static str) -> &'static str {
    match why {
        "ops_closed" | "not_open_yet" => "login_closed",
        "ez2_unreachable" | "ez2_timeout" | "ez2_no_endpoint" => "host_unreachable",
        w => w,
    }
}

/// One [`record`] at a time: two logins at once would each write their own file (afb95 N3).
static RECORDING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A row for [`Recent`], written now; a failure to write is not the login's failure.
fn record(st: &AppState, host_id: &str, k: &Kept, why: Option<&str>) {
    let _one = RECORDING.lock().unwrap_or_else(|e| e.into_inner());
    let data = crate::registry::data_of(st);
    let mut r = Recent::load(&data);
    r.push(
        host_id,
        &k.plan.target,
        Row {
            at: crate::install::rfc3339(web::now_unix()),
            login: k.plan.login.clone(),
            name: k.name.clone(),
            from: FROM_PAGE.into(),
            ok: why.is_none(),
            why: why.map(str::to_owned),
        },
    );
    let _ = r.save(&data);
}

/// The three acts (the built-in page in this pairing only; `seat_input` checks that before).
pub async fn act(st: AppState, body: Value, by: String) -> Response {
    match body.get("type").and_then(Value::as_str) {
        Some(ADMINS) => admins(st, body).await,
        Some(OPEN) => open(st, body, by).await,
        Some(RECENT) => recent(st, body).await,
        _ => web::refuse("ez2_body"),
    }
}

/// `site_login_admins {host_id, site_code}` ⇒ `{admins, last, more}`.
pub async fn admins(st: AppState, body: Value) -> Response {
    let Ok(req) = serde_json::from_value::<SiteRaw>(body) else {
        return web::refuse("ez2_body");
    };
    let list = match admins_now(&st, &req.host_id, &req.site_code).await {
        Ok(l) => l,
        Err(why) => return web::refuse(said(why)),
    };
    let last = Recent::load(&crate::registry::data_of(&st))
        .last(&req.host_id, &req.site_code);
    Json(list.answer(last)).into_response()
}

/// `site_login_recent {host_id, site_code}` ⇒ `{rows}`, newest first.
pub async fn recent(st: AppState, body: Value) -> Response {
    let Ok(req) = serde_json::from_value::<SiteRaw>(body) else {
        return web::refuse("ez2_body");
    };
    if !crate::site_op_sign::site_code_ok(&req.site_code) {
        return web::refuse("site_op_bad_target");
    }
    let rows = Recent::load(&crate::registry::data_of(&st)).rows(&req.host_id, &req.site_code);
    Json(json!({"rows": rows})).into_response()
}

/// `site_login_open {host_id, site_code, login, ticket?}` (fingerAct). Without a ticket: the
/// site's domain from the card's own list, the login one the host lists now, a token made here,
/// the gate's plan for its hash, kept, then 202 + the owner's window over the plan's bytes.
/// With it: the kept plan taken once, signed, applied, waited for; only a `succeeded` gives the
/// link, once, `no-store`.
pub async fn open(st: AppState, body: Value, by: String) -> Response {
    let Ok(req) = serde_json::from_value::<OpenRaw>(body) else {
        return web::refuse("ez2_body");
    };
    if !login_ok(&req.login) || !crate::site_op_sign::site_code_ok(&req.site_code) {
        return web::refuse("site_op_bad_target");
    }
    let now = web::now_unix();
    if let Some(ticket) = &req.ticket {
        return finish(&st, &req, ticket, &by, now).await;
    }
    let Some(sites) = crate::ez2_host::command("sites", None) else {
        return web::refuse("store");
    };
    let domain = match web::ask_gate_waiting(&st, req.host_id.clone(), sites).await {
        Ok(l) => domain_of(&crate::ez2_host::sites_of(&l), &req.site_code),
        Err(why) => Err(why),
    };
    let domain = match domain {
        Ok(d) => d,
        Err(why) => return web::refuse(said(why)),
    };
    let name = match admins_now(&st, &req.host_id, &req.site_code).await {
        Ok(l) => l.name_of(&req.login),
        Err(why) => Err(why),
    };
    let name = match name {
        Ok(n) => n,
        Err(why) => return web::refuse(said(why)),
    };
    let Some(token) = new_token() else {
        return web::refuse("store");
    };
    let Some(line) = plan_line(&req.site_code, &token, &req.login) else {
        return web::refuse("site_op_bad_target");
    };
    let lines = match web::ask_gate_waiting(&st, req.host_id.clone(), line).await {
        Ok(l) => l,
        Err(why) => return web::refuse(said(why)),
    };
    let plan = match parse_answer(&lines) {
        Ok(p) => p,
        Err(why) => return web::refuse(said(why)),
    };
    // afb95 C3: the plan is for this site, its domain the card's own, this login and this token
    let same = plan.target == req.site_code
        && plan.domain == domain
        && plan.login == req.login
        && plan.token_sha256 == token_sha256(&token);
    if !same || !fresh(&plan, now) {
        return web::refuse("site_op_plan_unreadable");
    }
    let until = plan.expires_at.min(now + crate::owner_ok::TICKET_SECS + 30);
    let k = Kept {
        host_id: req.host_id.clone(),
        domain,
        name,
        plan,
        token,
        until,
    };
    let a = ask_of(&req.host_id, &k, &by);
    let msg = payload(&k.plan).into_bytes();
    keep(k, now);
    web::asked(&a, msg)
}

/// Why the second send takes no token.
#[derive(Debug, PartialEq)]
enum NotTaken {
    /// the ticket is not answered yet: nothing taken
    Pending,
    /// nothing kept for this site and login: the link was given already
    Given,
}

/// The token for this site and login, taken out unless the ticket is still `pending`.
fn take_unless_pending(
    pending: bool,
    host_id: &str,
    code: &str,
    login: &str,
    now: u64,
) -> Result<Kept, NotTaken> {
    // a ticket not answered yet is sent again later: the token stays (afb95 REVIEW L1)
    if pending {
        return Err(NotTaken::Pending);
    }
    // a second send of the same ticket finds nothing: the link is given once (afb95 C1)
    take(host_id, code, login, now).ok_or(NotTaken::Given)
}

/// The owner has not answered `ticket` yet.
fn pending(ticket: &str, by: &str) -> bool {
    matches!(
        crate::owner_ok::state(ticket, by),
        crate::owner_ok::State::Pending
    )
}

/// The second send: the token leaves the store here whatever happens next (afb95 C4, C6).
async fn finish(st: &AppState, req: &OpenRaw, ticket: &str, by: &str, now: u64) -> Response {
    let k = match take_unless_pending(
        pending(ticket, by),
        &req.host_id,
        &req.site_code,
        &req.login,
        now,
    ) {
        Ok(k) => k,
        Err(NotTaken::Pending) => return crate::repos::not_approved(),
        Err(NotTaken::Given) => return web::refuse("login_given"),
    };
    let a = ask_of(&req.host_id, &k, by);
    let Some(der) = crate::owner_ok::approved_signed_for(ticket, &a) else {
        record(st, &req.host_id, &k, Some("finger_cancelled"));
        return crate::repos::not_approved();
    };
    if !crate::owner_ok::verify(payload(&k.plan).as_bytes(), &der) {
        return web::refuse("site_op_bad_signature");
    }
    let line = apply_line(&k.plan.plan_id, &der);
    let started = match web::ask_gate_waiting(st, req.host_id.clone(), line).await {
        Ok(l) => web::operation_of(&l),
        Err(why) => {
            record(st, &req.host_id, &k, Some("host_unreachable"));
            return web::refuse(said(why));
        }
    };
    let Some((op, state)) = started else {
        record(st, &req.host_id, &k, Some("link_failed"));
        return web::refuse("link_failed");
    };
    let data = crate::registry::data_of(st);
    let host = req.host_id.clone();
    let done = tokio::task::spawn_blocking(move || wait_done(&data, &host, &op, state)).await;
    if !matches!(done, Ok(Ok(()))) {
        record(st, &req.host_id, &k, Some("link_failed"));
        return web::refuse("link_failed");
    }
    record(st, &req.host_id, &k, None);
    let url = format!("https://{}/?ez2_otl={}", k.domain, k.token);
    (
        StatusCode::OK,
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({"url": url, "expires_at": k.plan.expires_at})),
    )
        .into_response()
}

/// The operation `op` asked about until it ends: only `succeeded` is yes (afb95 C6), on
/// [`crate::timers::SITE_LOGIN_STEP`].
fn wait_done(
    data: &std::path::Path,
    host_id: &str,
    op: &str,
    first: String,
) -> Result<(), &'static str> {
    let line = status_line(op);
    let t = crate::timers::SITE_LOGIN_STEP.begin(None);
    let mut state = first;
    loop {
        match state.as_str() {
            "succeeded" => return Ok(()),
            "queued" | "running" => {}
            _ => return Err("link_failed"),
        }
        if !t.tick() {
            return Err("link_failed");
        }
        state = match web::gate_once(data, host_id, &line) {
            Ok(l) => match web::operation_of(&l) {
                Some((o, s)) if o == op => s,
                _ => return Err("link_failed"),
            },
            Err("ez2_too_fast") => state,
            Err(why) => return Err(why),
        };
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;
    use serde_json::json;

    #[test]
    fn a_token_is_43_letters_each_byte_below_248() {
        // bytes 0..=255 in turn: 248..=255 are skipped, the rest taken % 62
        let mut next = 0u8;
        let t = token_from(|b| {
            for x in b.iter_mut() {
                *x = next;
                next = next.wrapping_add(1);
            }
            Ok(())
        })
        .unwrap();
        assert!(token_ok(&t), "reason: login_token_alphabet");
        assert!(t.starts_with("ABCDEFGHIJ"), "reason: login_token_alphabet");
        // only bytes ≥ 248: never a letter, and after FILLS_MAX asks no token
        assert_eq!(
            token_from(|b| {
                b.fill(250);
                Ok(())
            }),
            None,
            "reason: login_token_alphabet"
        );
        // 248 % 62 == 0: a byte 248 taken would make 'A' likelier
        let mut first = true;
        let t = token_from(|b| {
            b.fill(if first { 248 } else { 1 });
            first = false;
            Ok(())
        })
        .unwrap();
        assert_eq!(t, "B".repeat(TOKEN_LEN), "reason: login_token_alphabet");
        assert_eq!(token_from(|_| Err(())), None);
        let a = new_token().unwrap();
        assert!(token_ok(&a) && a != new_token().unwrap());
    }

    #[test]
    fn the_hash_is_of_the_token_s_text() {
        // sha256("abc"), the textbook vector
        assert_eq!(
            token_sha256("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            "reason: login_hash_of_text"
        );
    }

    #[test]
    fn a_login_is_wordpress_s_shape_only() {
        for good in ["admin", "a.b-c_d@e.f", &"x".repeat(LOGIN_MAX)] {
            assert!(login_ok(good), "reason: login_field_shape {good}");
        }
        for bad in [
            "",
            "a b",
            "a\nb",
            "管理員",
            &"x".repeat(LOGIN_MAX + 1),
            "a;b",
        ] {
            assert!(!login_ok(bad), "reason: login_field_shape {bad}");
        }
    }

    #[test]
    fn the_window_says_the_fixed_words_first_and_cuts_only_the_name() {
        let long = "名".repeat(NAME_MAX + 5);
        let w = window_text("shop.example.com", "abcd2345", "admin", &long);
        assert!(
            w.starts_with("登入網站後台 · shop.example.com(abcd2345) · 帳號 admin · "),
            "reason: login_window_name_first"
        );
        assert!(w.ends_with('…') && w.matches('名').count() == NAME_MAX);
    }

    #[test]
    fn bodies_carry_no_hash_token_or_link() {
        let open = |extra: &str| {
            let t = format!(
                r#"{{"type":"site_login_open","host_id":"z_a1","site_code":"abcd2345","login":"admin"{extra}}}"#
            );
            serde_json::from_str::<OpenRaw>(&t)
        };
        assert!(open("").is_ok());
        assert!(open(r#","ticket":"t1""#).is_ok());
        for bad in [
            r#","token_sha256":"00""#,
            r#","token":"x""#,
            r#","url":"https://x""#,
        ] {
            assert!(open(bad).is_err(), "reason: login_hash_from_body {bad}");
        }
        let site = r#"{"type":"site_login_recent","host_id":"z_a1","site_code":"abcd2345"}"#;
        assert!(serde_json::from_str::<SiteRaw>(site).is_ok());
    }

    fn row(i: usize, ok: bool) -> Row {
        Row {
            at: format!("2026-12-11T00:00:{i:02}Z"),
            login: format!("u{i}"),
            name: "Name".into(),
            from: FROM_PAGE.into(),
            ok,
            why: (!ok).then(|| "not_admin".into()),
        }
    }

    #[test]
    fn each_site_keeps_its_newest_ten_and_nothing_else() {
        let mut r = Recent::default();
        for i in 0..13 {
            r.push("z_a1", "abcd2345", row(i, i != 12));
        }
        r.push("z_a1", "other234", row(1, true));
        let rows = r.rows("z_a1", "abcd2345");
        // ten, written out: a test that reads RECENT_MAX back would agree with any value
        assert_eq!(rows.len(), 10, "reason: login_recent_kept");
        assert_eq!(rows[0].login, "u12", "reason: login_recent_kept");
        assert_eq!(r.last("z_a1", "abcd2345").as_deref(), Some("u11"));
        // a row of another shape is not kept: a why not listed, a link for a login
        let mut bad = row(1, false);
        bad.why = Some("https://x/?ez2_otl=abc".into());
        r.push("z_a1", "abcd2345", bad);
        let mut bad = row(1, true);
        bad.login = "https://x/?ez2_otl=abc".into();
        r.push("z_a1", "abcd2345", bad);
        assert_eq!(
            r.rows("z_a1", "abcd2345")[0].login,
            "u12",
            "reason: login_recent_kept"
        );
        // the file never has a field a row does not
        // afb95 M1: a work seat never reads the file
        assert!(
            crate::seats::WORK_DENY_NAMES.contains(&RECENT_FILE),
            "reason: login_recent_readable"
        );
        let json = serde_json::to_string(&r).unwrap();
        assert!(
            !json.contains("ez2_otl") && !json.contains("url"),
            "reason: login_recent_kept"
        );
        let dir = std::env::temp_dir().join(format!("aibd-login-recent-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        r.save(&dir).unwrap();
        assert_eq!(Recent::load(&dir), r);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    const ID: &str = "1111111111111111111111111111111111111111111111111111111111111111";
    const NONCE: &str = "2222222222222222222222222222222222222222222222222222222222222222";

    fn answer(token: &str, login: &str) -> Vec<String> {
        [
            format!("plan_id {ID}"),
            format!("plan_sha256 {ID}"),
            "tenant acmetrade".into(),
            "serial 0123456789abcdef".into(),
            "action login-link".into(),
            "target abcd2345".into(),
            format!("nonce {NONCE}"),
            "expires_at 1600".into(),
            "member m-01".into(),
            "domain shop.example.com".into(),
            format!("token_sha256 {}", token_sha256(token)),
            format!("login {login}"),
        ]
        .to_vec()
    }

    #[test]
    fn the_plan_line_carries_the_hash_of_the_token_made_here_only() {
        let t = "A".repeat(TOKEN_LEN);
        let l = plan_line("abcd2345", &t, "admin").unwrap();
        assert_eq!(
            l,
            format!("site-plan login-link abcd2345 {} admin", token_sha256(&t)),
            "reason: login_hash_of_text"
        );
        // a hash given where the token goes is no token: no line
        assert!(
            plan_line("abcd2345", &token_sha256(&t), "admin").is_none(),
            "reason: login_hash_from_body"
        );
        assert!(
            plan_line("abcd2345", &t, "a b").is_none(),
            "reason: login_field_shape"
        );
        assert!(plan_line("ABCD2345", &t, "admin").is_none());
    }

    /// afb95 r4 L1: the plan's word is written once in aibd's sources, and only `plan_line`
    /// builds a `site-plan` line with it.
    #[test]
    fn only_one_place_in_aibd_writes_the_login_plan() {
        let word = ["login", "-link"].concat();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut at = Vec::new();
        let mut stack = vec![dir];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    let src = std::fs::read_to_string(&p).unwrap();
                    let code = src.split("#[cfg(test)]").next().unwrap_or("");
                    for l in code.lines().filter(|l| !l.trim_start().starts_with("//")) {
                        if l.contains(&word) {
                            at.push(format!("{}: {}", p.display(), l.trim()));
                        }
                    }
                }
            }
        }
        assert_eq!(at.len(), 1, "reason: login_plan_elsewhere {at:?}");
        assert!(
            at[0].contains("const ACTION"),
            "reason: login_plan_elsewhere {at:?}"
        );
        let src = include_str!("site_login.rs");
        let code = src.split("#[cfg(test)]").next().unwrap();
        assert_eq!(
            code.matches("site-plan {ACTION}").count(),
            1,
            "reason: login_plan_elsewhere"
        );
    }

    #[test]
    fn the_gate_s_answer_is_read_strictly_and_signed_as_the_host_signs_it() {
        let t = "B".repeat(TOKEN_LEN);
        let p = parse_answer(&answer(&t, "admin")).unwrap();
        assert_eq!(p.login, "admin");
        assert_eq!(p.token_sha256, token_sha256(&t));
        assert_eq!(
            payload(&p),
            format!(
                "ez2-site-op-v3\nacmetrade\n0123456789abcdef\nlogin-link\nabcd2345\nmember m-01\ndomain shop.example.com\ntoken_sha256 {}\nlogin admin\n{ID}\n{NONCE}\n1600\n",
                token_sha256(&t)
            ),
            "reason: login_payload_v3"
        );
        assert!(
            signs_login(payload(&p).as_bytes()),
            "reason: login_payload_v3"
        );
        assert!(
            !signs_login(b"ez2-site-op-v3\nacmetrade\n0123456789abcdef\nssh-key-add\nx\n"),
            "reason: login_payload_v3"
        );
        assert!(
            !signs_login(b"ez2-site-op-v1\nacmetrade\n0123456789abcdef\nlogin-link\nx\n"),
            "reason: login_payload_v3"
        );
        // every line shaped, in its order, nothing more
        for (i, bad) in [
            (
                1,
                "plan_sha256 3333333333333333333333333333333333333333333333333333333333333333",
            ),
            (4, "action ssh-key-add"),
            (9, "domain shop example"),
            (10, "token_sha256 00"),
            (11, "login a;b"),
            (7, "expires_at -1"),
        ] {
            let mut a = answer(&t, "admin");
            a[i] = bad.into();
            assert!(parse_answer(&a).is_err(), "reason: login_field_shape {bad}");
        }
        let mut a = answer(&t, "admin");
        a.push("url https://x/".into());
        assert!(parse_answer(&a).is_err(), "reason: login_field_shape");
        a.truncate(11);
        assert!(parse_answer(&a).is_err(), "reason: login_field_shape");
        // the owner's key signs this and the site operation's text, nothing else
        assert!(
            crate::owner_ok::signing_allowed(OP, payload(&p).as_bytes()),
            "reason: login_signing_refused"
        );
        assert!(!crate::owner_ok::signing_allowed(
            OP,
            b"ez2-site-op-v1\nx\n"
        ));
        assert!(
            !crate::owner_ok::signing_allowed(crate::site_op_web::OP, payload(&p).as_bytes()),
            "reason: login_signed_elsewhere"
        );
    }

    /// 5b560 12-12: the two halves of one click, joined. Each line here is made by the code the card
    /// runs and is the host's `login-asks.txt` (which the host's own tests read); each answer is the
    /// host's file, through the same cleaning, and is enough for the next step.
    #[test]
    fn one_click_is_said_and_heard_as_the_host_says_and_hears_it() {
        macro_rules! host {
            ($f:literal) => {
                include_str!(concat!("../../aib-cloud-host/fixtures/site-ops/", $f))
                    .replace("\r\n", "\n")
            };
        }
        let heard = |t: &str| crate::ez2_host::clean(t.as_bytes());
        let (code, login) = ("abcd2345", "Ops.Admin@shop-1");
        let asks = host!("login-asks.txt");
        let asks: Vec<&str> = asks.lines().collect();
        // 1. the site's domain
        let sites = crate::ez2_host::command("sites", None);
        assert_eq!(sites.as_deref(), Some(asks[0]), "reason: joined_sites");
        let rows = crate::ez2_host::sites_of(&heard(&host!("sites-owner.txt")));
        let domain = domain_of(&rows, code).expect("reason: joined_domain");
        // 2. the administrators
        let ask = aib_cloud::entryline::EntryAsk::LoginAdmins;
        let site = aib_cloud::entryline::Code8::new(code).unwrap();
        let line = aib_cloud::entryline::line(&site, &ask);
        assert_eq!(line.as_deref(), Some(asks[1]), "reason: joined_admins_line");
        let text = host!("login-admins.txt");
        let read = crate::site_card_read::read(&ask, text.as_bytes(), Some(0));
        let list = read.and_then(admins_of).expect("reason: joined_admins");
        assert!(
            list.admins.iter().any(|a| a.login == login),
            "reason: joined_admins"
        );
        // 3. the plan, and the bytes the owner signs
        let line = plan_line(code, &"A".repeat(TOKEN_LEN), login);
        assert_eq!(line.as_deref(), Some(asks[2]), "reason: joined_plan_line");
        let plan = parse_answer(&heard(&host!("plan-login-link.txt")));
        let plan = plan.expect("reason: joined_plan");
        assert_eq!(
            (plan.target.as_str(), &plan.domain, plan.login.as_str()),
            (code, &domain, login),
            "reason: joined_plan"
        );
        assert_eq!(
            payload(&plan),
            host!("payload-login-link.txt"),
            "reason: joined_payload"
        );
        // 4. the proof
        assert_eq!(
            apply_line(&plan.plan_id, &[1, 2, 3]),
            asks[3],
            "reason: joined_apply_line"
        );
        // 5. the operation asked about until it succeeded
        let ended = heard(&host!("status-login-link-succeeded.txt"));
        let (op, state) = web::operation_of(&ended).expect("reason: joined_status");
        assert_eq!(state, "succeeded", "reason: joined_status");
        assert_eq!(status_line(&op), asks[4], "reason: joined_status_line");
        assert_eq!(asks.len(), 5, "reason: joined_lines");
    }

    #[test]
    fn administrators_are_read_strictly_and_their_names_cleaned() {
        use aib_cloud::entryline::EntryAsk;
        let read = |out: &str, rc| {
            crate::site_card_read::read(&EntryAsk::LoginAdmins, out.as_bytes(), Some(rc))
        };
        // the host's own answer (aib-cloud-host loginlink writes this file's bytes)
        let text = include_str!("../../aib-cloud-host/fixtures/site-ops/login-admins.txt");
        let got = read(text, 0).and_then(admins_of);
        let row = |login: &str, name: &str| Admin {
            login: login.into(),
            name: name.into(),
        };
        assert_eq!(
            got,
            Ok(Listed {
                admins: vec![
                    row("ops", "Ops Person"),
                    row("Ops.Admin@shop-1", "管理員")
                ],
                more: false
            }),
            "reason: login_admins_fixture"
        );
        let hidden = read("admins ok count=1 cut=yes\nlogin ops a\u{202e}b\n", 0);
        let name = admins_of(hidden.unwrap()).unwrap().admins[0].name.clone();
        assert!(!name.contains('\u{202e}'), "reason: login_name_hidden");
        assert_eq!(
            read("unavailable\n", 3).and_then(admins_of),
            Err("site_unavailable"),
            "reason: login_admins_unavailable"
        );
        assert_eq!(
            read("gate_refused\n", 2),
            Err("ez2_refused"),
            "reason: login_old_host_word"
        );
        for (bad, rc) in [
            (text, 3),
            ("admins ok count=1 cut=no\n", 0),
            ("admins ok count=1 cut=no\nlogin ops\n", 0),
            ("admins ok count=1 cut=no\nadmin ops Ops\n", 0),
            ("admins ok count=1 cut=no\nlogin a;b Ops\n", 0),
            ("admins ok count=1 cut=no\nlogin ops Ops", 0),
            ("admins ok count=1 cut=no\nlogin ops A\nlogin b B\n", 0),
            ("admins ok count=2 cut=no\nlogin ops A\nlogin ops B\n", 0),
            ("admins ok count=1 cut=maybe\nlogin ops A\n", 0),
            ("unavailable\n", 0),
        ] {
            assert!(
                read(bad, rc).is_err(),
                "reason: login_field_shape {rc} {bad:?}"
            );
        }
        let many = |n: usize| {
            let rows: String = (0..n).map(|i| format!("login u{i} n\n")).collect();
            format!("admins ok count={n} cut=yes\n{rows}")
        };
        assert!(read(&many(50), 0).is_ok(), "reason: login_fifty");
        assert!(read(&many(51), 0).is_err(), "reason: login_fifty_one");
        // the gate's lines as aibd keeps them: A-Z and `@` on a login plan's login only
        let kept = crate::ez2_host::clean(b"login Mary@x.co\ndomain A@b.co\n");
        assert_eq!(kept[0], "login Mary@x.co", "reason: login_field_shape");
        assert_eq!(kept[1], "domain b.co");
    }

    /// aeb5c 12-12 L2: the host lists fifty and says there are more; that word reaches the page,
    /// and a login it did not list is not called "no administrator".
    #[test]
    fn a_list_that_was_cut_says_so_and_calls_nobody_no_administrator() {
        let listed = |cut: &str| {
            let out = format!("admins ok count=1 cut={cut}\nlogin ops Ops\n");
            let ask = aib_cloud::entryline::EntryAsk::LoginAdmins;
            crate::site_card_read::read(&ask, out.as_bytes(), Some(0))
                .and_then(admins_of)
                .expect("reason: login_more_read")
        };
        let last = |l: &str| Some(l.to_owned());
        let ops = json!([{"login": "ops", "name": "Ops"}]);
        assert_eq!(
            listed("yes").answer(last("zoe")),
            json!({"admins": ops, "last": null, "more": true}),
            "reason: login_more_not_said"
        );
        assert_eq!(
            listed("no").answer(last("ops")),
            json!({"admins": ops, "last": "ops", "more": false}),
            "reason: login_more_not_said"
        );
        for cut in ["yes", "no"] {
            let name = listed(cut).name_of("ops");
            assert_eq!(name.as_deref(), Ok("Ops"), "reason: login_listed_name");
        }
        assert_eq!(
            listed("yes").name_of("zoe"),
            Err("not_listed"),
            "reason: login_cut_not_admin"
        );
        assert_eq!(
            listed("no").name_of("zoe"),
            Err("not_admin"),
            "reason: login_whole_not_listed"
        );
    }

    #[test]
    fn the_domain_is_the_card_s_own_and_a_stopped_site_is_refused() {
        let rows = json!([
            {"domain": "shop.example.com", "state": "running", "site_code": "abcd2345"},
            {"domain": "old.example.com", "state": "stopped", "site_code": "efgh2345"},
        ]);
        assert_eq!(
            domain_of(&rows, "abcd2345").as_deref(),
            Ok("shop.example.com")
        );
        assert_eq!(domain_of(&rows, "efgh2345"), Err("site_stopped"));
        assert_eq!(domain_of(&rows, "zzzz2345"), Err("site_op_bad_target"));
        assert_eq!(said("ops_closed"), "login_closed");
        assert_eq!(
            said("not_open_yet"),
            "login_closed",
            "reason: login_closed_word"
        );
        assert_eq!(said("ez2_unreachable"), "host_unreachable");
    }

    fn kept_one(login: &str, until: u64) -> Kept {
        let t = "C".repeat(TOKEN_LEN);
        Kept {
            host_id: "z_t1".into(),
            domain: "shop.example.com".into(),
            name: "Andy".into(),
            plan: parse_answer(&answer(&t, login)).unwrap(),
            token: t,
            until,
        }
    }

    /// afb95 C1 / C4: a token is taken once; one past its time is gone.
    #[test]
    fn a_kept_token_is_taken_once_and_dropped_at_its_time() {
        keep(kept_one("taken1", 200), 100);
        assert!(take("z_t1", "abcd2345", "taken1", 150).is_some());
        assert!(
            take("z_t1", "abcd2345", "taken1", 150).is_none(),
            "reason: login_cached"
        );
        keep(kept_one("late1", 200), 100);
        assert!(
            take("z_t1", "abcd2345", "late1", 200).is_none(),
            "reason: login_cached"
        );
        // another login of the same site is another token
        keep(kept_one("one1", 200), 100);
        assert!(take("z_t1", "abcd2345", "two1", 150).is_none());
    }

    /// afb95 REVIEW L1: a ticket not answered yet leaves the token where it is; once answered
    /// the token is taken, and only once.
    #[test]
    fn a_pending_ticket_leaves_the_token_kept() {
        // the store is one for the whole process: the test beside this one drops what ends by 200
        keep(kept_one("wait1", 1000), 100);
        assert_eq!(
            take_unless_pending(true, "z_t1", "abcd2345", "wait1", 150).err(),
            Some(NotTaken::Pending),
            "reason: login_token_dropped_pending"
        );
        assert!(
            take_unless_pending(false, "z_t1", "abcd2345", "wait1", 150).is_ok(),
            "reason: login_token_dropped_pending"
        );
        assert_eq!(
            take_unless_pending(false, "z_t1", "abcd2345", "wait1", 150).err(),
            Some(NotTaken::Given),
            "reason: login_cached"
        );
    }

    /// the ticket is bound to the plan (its id: every byte, afb95 §3), the site and the login
    #[test]
    fn the_ticket_is_bound_to_the_plan_the_site_and_the_login() {
        let k = kept_one("admin", 200);
        let a = ask_of("z_t1", &k, "page:01");
        let v: Value = serde_json::from_slice(&a.params).unwrap();
        for (key, want) in [
            ("host_id", "z_t1"),
            ("site_code", "abcd2345"),
            ("login", "admin"),
            ("plan_id", ID),
            ("domain", "shop.example.com"),
        ] {
            assert_eq!(v[key], want, "reason: login_params_unbound {key}");
        }
        assert_eq!(a.operation, OP);
        let w = crate::owner_ok::plain_words(OP, &a.params).unwrap();
        assert!(
            w.starts_with("登入網站後台 · shop.example.com(abcd2345) · 帳號 admin · "),
            "reason: login_window_name_first {w}"
        );
    }

    /// The order of the second send, read from the source: the ticket's signature before the
    /// apply, a `succeeded` before the link, the link `no-store`, and nothing logged.
    #[test]
    fn the_link_comes_after_the_signature_and_the_end_only() {
        let src = include_str!("site_login.rs").replace("\r\n", "\n");
        let code = src.split("#[cfg(test)]").next().unwrap();
        let fin = &code[code.find("async fn finish(").unwrap()..];
        let fin = &fin[..fin.find("\n}\n").unwrap()];
        let at = |w: &str| fin.find(w).unwrap_or(usize::MAX);
        assert!(
            at("approved_signed_for(") < at("apply_line("),
            "reason: login_plan_without_ticket"
        );
        assert!(
            at("wait_done(") < at("ez2_otl="),
            "reason: login_before_finger"
        );
        // afb95 C4: the token leaves the store before the ticket is looked at
        assert!(
            at("take_unless_pending(") < at("approved_signed_for("),
            "reason: login_token_kept"
        );
        // afb95 REVIEW L1: the ticket's own state is what is handed in, as it is
        let flat: String = fin.split_whitespace().collect();
        assert!(
            flat.contains("take_unless_pending(pending(ticket,by),&req.host_id,"),
            "reason: login_pending_not_handed_in"
        );
        assert!(
            flat.contains("Err(NotTaken::Pending)=>returncrate::repos::not_approved(),"),
            "reason: login_pending_wrong_answer"
        );
        // afb95 C3: the plan is this site's, its domain the card's own, this login and token
        let op = &code[code.find("pub async fn open(").unwrap()..];
        let op = &op[..op.find("\n}\n").unwrap()];
        for w in [
            "plan.target == req.site_code",
            "&& plan.domain == domain",
            "&& plan.login == req.login",
            "&& plan.token_sha256 == token_sha256(&token)",
        ] {
            assert!(op.contains(w), "reason: login_domain_not_own {w}");
        }
        assert!(
            at("CACHE_CONTROL, \"no-store\"") < usize::MAX,
            "reason: login_cached"
        );
        for w in ["tracing::", "println!", "eprintln!", "log::", "journal"] {
            assert!(!code.contains(w), "reason: login_url_logged {w}");
        }
        let wait = &code[code.find("fn wait_done(").unwrap()..];
        let wait = &wait[..wait.find("\n}\n").unwrap()];
        assert!(
            wait.contains("\"succeeded\" => return Ok(())"),
            "reason: login_before_finger"
        );
    }

    /// afb95 C2: the three acts on the built-in page in this pairing only.
    #[test]
    fn the_acts_are_the_built_in_page_s_only() {
        let src = include_str!("seat_input.rs").replace("\r\n", "\n");
        let arm = &src[src.find("Some(crate::site_login::ADMINS").unwrap()..];
        let arm = &arm[..arm.find("crate::site_login::act(").unwrap()];
        assert!(
            arm.contains(
                "if held_as_user_page(&page).await || page.carried /* login card: page only */ {"
            ) && arm.contains("return crate::ez2_host::refuse_page_only();"),
            "reason: login_not_page_only"
        );
        for a in ACTS {
            assert!(
                !crate::ctl_read::may_be_listed(a) && !crate::ctl_read::CTL_READ_ACTS.contains(&a),
                "reason: login_not_page_only {a}"
            );
        }
    }
}
