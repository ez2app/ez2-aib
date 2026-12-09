//! r9-3 AI 登入 hover 帳號卡 (5b560 MOCK-acct-hover-5b560-1209; aeb5c / 39ac5 asked; afb95
//! OPINION-login-hover-account-card-afb95-1209 C1–C8): who each provider's program is logged in
//! as, masked, and the plan its own login file names. `POST /api/v1/act {"type":"account_who"}`.
//!
//! - claude (C1, C2): `<config>/.claude.json`'s `oauthAccount` only: `emailAddress`,
//!   `organizationType`, `organizationRateLimitTier` (field names measured by 5b560 12-09, names
//!   only). Its credentials (the Mac keychain, `.credentials.json`) are never read: they come out
//!   whole, tokens and all.
//! - codex (C3–C5): `auth.json` has its tokens beside `id_token`, so the file is read whole: a
//!   plain file opened without following a link, at most [`AUTH_MAX`], parsed into a struct of
//!   `tokens.id_token` alone; of the token only its middle part (the payload) is decoded with the
//!   tree's base64, at most [`PAYLOAD_MAX`], into `email` and the auth claim's
//!   `chatgpt_plan_type`; every buffer and the token are zeroed once read. The signature is not
//!   checked (no JWT crate, nothing asked of OpenAI): the page says the plan is what the login file
//!   says.
//! - The email leaves aibd masked only ([`mask_email`], C6); a plan word only when it is
//!   `[a-z0-9_]{1,32}` ([`word_ok`]). Nothing of either is logged (C7); the answer is kept in
//!   memory [`CACHE_SECS`], never written; the built-in page of this pairing only.
//! - gemini, copilot, grok: `null` (their login is not read here).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::response::{IntoResponse, Response};
use axum::Json;
use base64::Engine;
use serde::Deserialize;
use serde_json::{json, Value};
use zeroize::Zeroize;

pub const KIND: &str = "account_who";
/// codex's `auth.json` at most (C3).
pub const AUTH_MAX: u64 = 16 * 1024;
/// An `id_token`'s decoded payload at most (C5).
pub const PAYLOAD_MAX: usize = 8 * 1024;
/// `.claude.json` at most: it holds the projects' settings too, no secret (C1).
pub const CLAUDE_JSON_MAX: u64 = 8 * 1024 * 1024;
/// An answer is kept in memory this long (C7), never written.
pub const CACHE_SECS: u64 = 60;
/// The page's providers; only claude and codex are read.
pub const PROVIDERS: [&str; 5] = ["claude", "codex", "gemini", "copilot", "grok"];

/// A plan word as a login file writes it: `[a-z0-9_]{1,32}` (C5), anything else is not read.
pub fn word_ok(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// C6: the first 2 characters before `@` (1 when fewer than 4), `***`, then `@` and the domain;
/// `None` for anything that is not an address of that shape.
pub fn mask_email(e: &str) -> Option<String> {
    let (local, domain) = e.split_once('@')?;
    let n = local.chars().count();
    let local_ok = n > 0 && !local.chars().any(|c| c.is_control() || c.is_whitespace());
    let domain_ok = (1..=253).contains(&domain.len())
        && domain.contains('.')
        && domain
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
    if !local_ok || !domain_ok {
        return None;
    }
    let shown = usize::from(n >= 2) + usize::from(n >= 4);
    let head: String = local.chars().take(shown).collect();
    Some(format!("{head}***@{}", domain.to_ascii_lowercase()))
}

/// One provider's `who`: `null` when nothing usable was read.
fn who(email: Option<&str>, plan: Option<&str>, tier: Option<&str>, at: &str) -> Value {
    let email_masked = email.and_then(mask_email);
    let plan = plan.filter(|p| word_ok(p));
    let tier = tier.filter(|t| word_ok(t));
    if email_masked.is_none() && plan.is_none() && tier.is_none() {
        return Value::Null;
    }
    json!({"email_masked": email_masked, "plan": plan, "tier": tier, "observed_at": at})
}

/// A plain file (not a link), opened without following one (a link fails to open, or opens as
/// itself and is then not a plain file) and judged on that same handle, at most `max` bytes; its
/// bytes in a buffer zeroed when dropped.
pub(crate) fn read_plain(p: &Path, max: u64) -> Option<zeroize::Zeroizing<Vec<u8>>> {
    let mut f = crate::send_back::open_nofollow(p).ok()?;
    let meta = f.metadata().ok()?;
    if !meta.file_type().is_file() || meta.len() > max {
        return None;
    }
    let mut buf = zeroize::Zeroizing::new(Vec::with_capacity(meta.len() as usize));
    let mut limited = (&mut f).take(max + 1);
    limited.read_to_end(&mut buf).ok()?;
    (buf.len() as u64 <= max).then_some(buf)
}

#[derive(Deserialize)]
struct ClaudeJson {
    #[serde(rename = "oauthAccount")]
    oauth: Option<OAuthAccount>,
}

#[derive(Deserialize)]
struct OAuthAccount {
    #[serde(rename = "emailAddress")]
    email: Option<String>,
    #[serde(rename = "organizationType")]
    plan: Option<String>,
    #[serde(rename = "organizationRateLimitTier")]
    tier: Option<String>,
}

/// claude's `who` from its `.claude.json` (C1): `oauthAccount` only.
pub fn claude_who(claude_json: &Path, at: &str) -> Value {
    let Some(buf) = read_plain(claude_json, CLAUDE_JSON_MAX) else {
        return Value::Null;
    };
    let Ok(ClaudeJson { oauth: Some(o) }) = serde_json::from_slice::<ClaudeJson>(&buf) else {
        return Value::Null;
    };
    who(o.email.as_deref(), o.plan.as_deref(), o.tier.as_deref(), at)
}

/// `auth.json` as far as it is read: `tokens.id_token` and nothing else (C3).
#[derive(Deserialize)]
struct CodexAuth {
    tokens: Option<CodexTokens>,
}

#[derive(Deserialize)]
struct CodexTokens {
    id_token: Option<String>,
}

#[derive(Deserialize)]
struct IdPayload {
    email: Option<String>,
    #[serde(rename = "https://api.openai.com/auth")]
    auth: Option<AuthClaim>,
}

#[derive(Deserialize)]
struct AuthClaim {
    chatgpt_plan_type: Option<String>,
}

/// codex's `who` from its `auth.json` (C3–C5): the id token's payload only, the token and every
/// buffer zeroed.
pub fn codex_who(auth_json: &Path, at: &str) -> Value {
    let Some(buf) = read_plain(auth_json, AUTH_MAX) else {
        return Value::Null;
    };
    let Ok(CodexAuth {
        tokens: Some(CodexTokens {
            id_token: Some(mut token),
        }),
    }) = serde_json::from_slice::<CodexAuth>(&buf)
    else {
        return Value::Null;
    };
    drop(buf);
    let payload = payload_of(&token);
    token.zeroize();
    let Some(mut raw) = payload else {
        return Value::Null;
    };
    let read = serde_json::from_slice::<IdPayload>(&raw);
    raw.zeroize();
    let Ok(p) = read else {
        return Value::Null;
    };
    let plan = p.auth.and_then(|a| a.chatgpt_plan_type);
    who(p.email.as_deref(), plan.as_deref(), None, at)
}

/// The middle part of a token `a.b.c`, decoded (URL-safe, no padding), at most [`PAYLOAD_MAX`];
/// the header and the signature are not looked at.
fn payload_of(token: &str) -> Option<Vec<u8>> {
    let mid = token.split('.').nth(1)?;
    // unpadded base64 of n characters decodes to n * 3 / 4 bytes: at most PAYLOAD_MAX
    let fits = mid.len() <= PAYLOAD_MAX * 4 / 3;
    if mid.is_empty() || !fits {
        return None;
    }
    base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(mid)
        .ok()
}

/// The files read for the first account of each: claude's `.claude.json` (in
/// `CLAUDE_CONFIG_DIR` when set, else in the home), codex's `auth.json` (in `CODEX_HOME`, else
/// `<home>/.codex`).
pub fn files(home: &Path, var: impl Fn(&str) -> Option<String>) -> (PathBuf, PathBuf) {
    let set = |k: &str| var(k).map(PathBuf::from).filter(|p| p.is_absolute());
    let claude = set("CLAUDE_CONFIG_DIR")
        .unwrap_or_else(|| home.to_path_buf())
        .join(".claude.json");
    let codex = set("CODEX_HOME")
        .unwrap_or_else(|| home.join(".codex"))
        .join("auth.json");
    (claude, codex)
}

/// The answer for these files: `{providers: {claude: {who}, codex: {who}, others: null}}`.
pub fn answer(claude_json: &Path, auth_json: &Path, at: &str) -> Value {
    let mut providers = serde_json::Map::new();
    for p in PROVIDERS {
        let v = match p {
            "claude" => json!({ "who": claude_who(claude_json, at) }),
            "codex" => json!({ "who": codex_who(auth_json, at) }),
            "gemini" | "copilot" | "grok" => Value::Null,
            _ => Value::Null,
        };
        providers.insert(p.to_owned(), v);
    }
    json!({ "providers": providers })
}

/// The last answer and when it was made (C7: memory only).
static CACHE: Mutex<Option<(Instant, Value)>> = Mutex::new(None);

/// The cached answer dropped: a login changed by aibd itself (acct_logout) is read again.
pub fn forget() {
    *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// A cached answer while younger than [`CACHE_SECS`].
pub fn fresh(cached: Option<&(Instant, Value)>, now: Instant) -> Option<Value> {
    let (at, v) = cached?;
    (now.saturating_duration_since(*at) < Duration::from_secs(CACHE_SECS)).then(|| v.clone())
}

/// `{"type":"account_who"}`: read only; nothing of the caller's is used. The caller has checked
/// the page (built-in, this pairing, not carried).
pub async fn page_act() -> Response {
    let now = Instant::now();
    let cached = {
        let g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        fresh(g.as_ref(), now)
    };
    if let Some(v) = cached {
        return Json(v).into_response();
    }
    let got = tokio::task::spawn_blocking(|| {
        let at = crate::sessions::now_rfc3339();
        let Some(home) = crate::workspace::seat_login_home() else {
            return json!({ "providers": {} });
        };
        let (claude, codex) = files(&home, |k| std::env::var(k).ok());
        answer(&claude, &codex, &at)
    })
    .await
    .unwrap_or_else(|_| json!({ "providers": {} }));
    *CACHE.lock().unwrap_or_else(|e| e.into_inner()) = Some((now, got.clone()));
    Json(got).into_response()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const AT: &str = "2026-12-09T05:00:00Z";
    const EMAIL: &str = "pat.sample@example.com";

    fn b64(v: &Value) -> String {
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(v.to_string())
    }

    fn token(payload: &Value) -> String {
        format!(
            "{}.{}.c2lnbmF0dXJl",
            b64(&json!({"alg": "RS256"})),
            b64(payload)
        )
    }

    fn codex_file(dir: &Path, payload: &Value) -> PathBuf {
        let p = dir.join("auth.json");
        let body = json!({"auth_mode": "chatgpt", "OPENAI_API_KEY": null, "last_refresh": "x",
            "tokens": {"id_token": token(payload), "access_token": "ACCESS-SECRET-1",
                "refresh_token": "REFRESH-SECRET-2", "account_id": "acct-3"}});
        std::fs::write(&p, body.to_string()).unwrap();
        p
    }

    fn claude_file(dir: &Path, oauth: &Value) -> PathBuf {
        let p = dir.join(".claude.json");
        let body = json!({"numStartups": 3, "projects": {"/x": {"allowedTools": []}},
            "oauthAccount": oauth});
        std::fs::write(&p, body.to_string()).unwrap();
        p
    }

    /// AW1 (C6): the first 2 characters, `***`, the domain; 1 when the name is shorter than 4, none
    /// when it is one character (9ad07 N1);
    /// the last character before `@` never shown; not an address ⇒ none.
    #[test]
    fn an_email_is_masked_to_two_characters_and_the_domain() {
        assert_eq!(
            mask_email(EMAIL).as_deref(),
            Some("pa***@example.com"),
            "reason: mask_shape"
        );
        assert_eq!(
            mask_email("abc@x.io").as_deref(),
            Some("a***@x.io"),
            "reason: short_name_two"
        );
        assert_eq!(
            mask_email("a@x.io").as_deref(),
            Some("***@x.io"),
            "reason: one_letter_shown"
        );
        assert_eq!(
            mask_email("abcd@x.io").as_deref(),
            Some("ab***@x.io"),
            "reason: four_one"
        );
        let m = mask_email(EMAIL).unwrap();
        assert!(!m.contains("e@"), "reason: last_before_at_shown {m}");
        for bad in [
            "no-at",
            "@x.io",
            "a@",
            "a@nodot",
            "a b@x.io",
            "a@x.io<script>",
        ] {
            assert!(mask_email(bad).is_none(), "reason: not_an_address {bad}");
        }
    }

    /// AW2 (C1, C2): claude's oauthAccount only: the masked email, the organization's type and
    /// rate tier as words; a word of another shape is not read; nothing else of the file.
    #[test]
    fn claude_is_read_from_its_oauth_account_only() {
        let d = tempfile::tempdir().unwrap();
        let p = claude_file(
            d.path(),
            &json!({"emailAddress": EMAIL, "organizationType": "claude_max",
                "organizationRateLimitTier": "default_claude_max_20x",
                "planDisplayName": "Claude Max 20x", "fullName": "Pat Sample",
                "organizationName": "Example Org"}),
        );
        let w = claude_who(&p, AT);
        assert_eq!(
            w["email_masked"], "pa***@example.com",
            "reason: claude_leaked"
        );
        assert_eq!(w["plan"], "claude_max", "reason: plan_not_read");
        assert_eq!(w["tier"], "default_claude_max_20x", "reason: tier_not_read");
        assert_eq!(w["observed_at"], AT);
        let s = w.to_string();
        for leaked in [EMAIL, "Pat Sample", "Example Org", "Claude Max 20x"] {
            assert!(!s.contains(leaked), "reason: claude_leaked {leaked} {s}");
        }
        let p = claude_file(
            d.path(),
            &json!({"emailAddress": EMAIL, "organizationType": "Claude Max!"}),
        );
        assert!(
            claude_who(&p, AT)["plan"].is_null(),
            "reason: plan_shape_taken"
        );
        let p = claude_file(d.path(), &Value::Null);
        assert!(claude_who(&p, AT).is_null(), "reason: no_account_who");
    }

    /// AW3 (C3–C5): codex's id token payload only: the masked email and the plan word; the
    /// access / refresh tokens and the id token itself never in the answer.
    #[test]
    fn codex_is_read_from_its_id_token_payload_only() {
        let d = tempfile::tempdir().unwrap();
        let payload = json!({"email": EMAIL, "name": "Pat Sample",
            "https://api.openai.com/auth": {"chatgpt_plan_type": "plus", "user_id": "user-9"}});
        let p = codex_file(d.path(), &payload);
        let w = codex_who(&p, AT);
        assert_eq!(
            w["email_masked"], "pa***@example.com",
            "reason: email_not_read"
        );
        assert_eq!(w["plan"], "plus", "reason: plan_not_read");
        assert!(w["tier"].is_null());
        let s = w.to_string();
        let tok = token(&payload);
        for leaked in [
            EMAIL,
            "ACCESS-SECRET-1",
            "REFRESH-SECRET-2",
            "Pat Sample",
            "user-9",
            tok.as_str(),
            tok.split('.').nth(1).unwrap(),
        ] {
            assert!(!s.contains(leaked), "reason: codex_leaked {s}");
        }
        let p = codex_file(
            d.path(),
            &json!({"email": EMAIL,
                "https://api.openai.com/auth": {"chatgpt_plan_type": "Pro Plan"}}),
        );
        assert!(
            codex_who(&p, AT)["plan"].is_null(),
            "reason: plan_shape_taken"
        );
    }

    /// AW4 (C3, C5): a link, a file over its size, a payload over its size, a token of another
    /// shape: nothing read.
    #[test]
    fn a_link_or_a_file_too_big_is_not_read() {
        let d = tempfile::tempdir().unwrap();
        let p = codex_file(d.path(), &json!({"email": EMAIL}));
        assert!(!codex_who(&p, AT).is_null());
        #[cfg(unix)]
        {
            let link = d.path().join("link.json");
            std::os::unix::fs::symlink(&p, &link).unwrap();
            assert!(codex_who(&link, AT).is_null(), "reason: link_read");
        }
        let big = d.path().join("big.json");
        let pad = "x".repeat(AUTH_MAX as usize);
        let body = json!({"pad": pad, "tokens": {"id_token": token(&json!({"email": EMAIL}))}});
        std::fs::write(&big, body.to_string()).unwrap();
        assert!(codex_who(&big, AT).is_null(), "reason: big_read");
        let huge = json!({"email": EMAIL, "pad": "y".repeat(PAYLOAD_MAX)});
        let p = codex_file(d.path(), &huge);
        assert!(codex_who(&p, AT).is_null(), "reason: big_payload_read");
        assert!(payload_of("onlyonepart").is_none(), "reason: shape_read");
        assert!(payload_of("a..c").is_none(), "reason: empty_payload_read");
    }

    /// AW5: the files are where each program reads them; the others are null; an answer is kept
    /// a minute, no longer.
    #[test]
    fn the_files_the_answer_and_the_minute() {
        let home = if cfg!(windows) { r"C:\Users\u" } else { "/u" };
        let env = |pairs: Vec<(&'static str, String)>| {
            move |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone())
        };
        let (c, x) = files(Path::new(home), env(vec![]));
        assert_eq!(c, Path::new(home).join(".claude.json"));
        assert_eq!(x, Path::new(home).join(".codex").join("auth.json"));
        let cfg = if cfg!(windows) { r"C:\c" } else { "/c" };
        let (c, x) = files(
            Path::new(home),
            env(vec![
                ("CLAUDE_CONFIG_DIR", cfg.into()),
                ("CODEX_HOME", cfg.into()),
                ("HOME", "relative".into()),
            ]),
        );
        assert_eq!(c, Path::new(cfg).join(".claude.json"), "reason: claude_dir");
        assert_eq!(x, Path::new(cfg).join("auth.json"), "reason: codex_home");
        let d = tempfile::tempdir().unwrap();
        let a = answer(&d.path().join("none1"), &d.path().join("none2"), AT);
        for p in PROVIDERS {
            assert!(
                a["providers"].get(p).is_some(),
                "reason: provider_missing {p}"
            );
        }
        assert!(a["providers"]["claude"]["who"].is_null());
        assert!(a["providers"]["grok"].is_null());
        let t = Instant::now();
        let kept = (t, json!({"n": 1}));
        assert!(fresh(Some(&kept), t + Duration::from_secs(CACHE_SECS - 1)).is_some());
        assert!(
            fresh(Some(&kept), t + Duration::from_secs(CACHE_SECS)).is_none(),
            "reason: kept_past_minute"
        );
    }

    /// AW6 (C3): what is parsed of `auth.json` is `tokens.id_token` alone; a second field (an
    /// access or refresh token) in that struct turns this red.
    #[test]
    fn only_the_id_token_is_parsed_of_codex_auth() {
        let src = include_str!("account_who.rs");
        let start = src.find("struct CodexTokens {").unwrap();
        let body = &src[start..start + src[start..].find('}').unwrap()];
        let fields: Vec<&str> = body
            .lines()
            .skip(1)
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with("//"))
            .collect();
        assert_eq!(
            fields,
            ["id_token: Option<String>,"],
            "reason: more_than_id_token"
        );
        let start = src.find("struct CodexAuth {").unwrap();
        let body = &src[start..start + src[start..].find('}').unwrap()];
        assert_eq!(
            body.lines()
                .skip(1)
                .filter(|l| !l.trim().is_empty())
                .count(),
            1,
            "reason: more_than_tokens"
        );
    }
}
