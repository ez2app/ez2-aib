#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![allow(clippy::disallowed_methods)] // the shared harness polls on a plain sleep
#![cfg(unix)]

//! r9-3 帳號卡 (afb95 OPINION-login-hover-account-card-afb95-1209 C6, C7): through the real route,
//! the built-in page of this pairing gets each provider's login masked; a user folder page and a
//! pairing carried over an update are refused; neither the email nor any token is in the answer.
//! The login files are a scratch folder's, named by `CLAUDE_CONFIG_DIR` / `CODEX_HOME` once the
//! daemon is up (never the HOME the harness may share with a real login): the one test here.

#[path = "support/seat_input_harness.rs"]
mod harness;
use base64::Engine;
use harness::Daemon;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::Path;

const EMAIL: &str = "pat.sample@example.com";

async fn who(d: &Daemon, cred: &str) -> harness::Reply {
    let body = json!({"type": "account_who"}).to_string();
    d.call("POST", "/api/v1/act", Some(cred), Some(&body)).await
}

/// The pairing carried over an update (S89-pair-carry), as tests/seat_next_send.rs writes it.
fn put_carry(dir: &Path, cred: &str) {
    let running = aibd::pair_carry::exe().unwrap().1;
    let list = [aibd::pairing::CarriedCred {
        digest: Sha256::digest(cred.as_bytes()).into(),
        user_page: false,
        left: 3600,
    }];
    let doc = aibd::pair_carry::document(
        &list,
        &"0".repeat(64),
        &running,
        aibd::pair_carry::now_unix() - 5,
    );
    let path = aibd::pair_carry::path(&dir.join("data"));
    aibd::platform::write_private_file(&path, doc.to_string().as_bytes()).unwrap();
}

fn logins(dir: &Path) -> String {
    let b64 = |v: &Value| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(v.to_string());
    let payload = json!({"email": EMAIL,
        "https://api.openai.com/auth": {"chatgpt_plan_type": "pro"}});
    let id_token = format!("{}.{}.c2ln", b64(&json!({"alg": "RS256"})), b64(&payload));
    let codex = dir.join("codex");
    let claude = dir.join("claude");
    std::fs::create_dir_all(&codex).unwrap();
    std::fs::create_dir_all(&claude).unwrap();
    std::fs::write(
        codex.join("auth.json"),
        json!({"tokens": {"id_token": id_token, "access_token": "ACCESS-SECRET-1",
            "refresh_token": "REFRESH-SECRET-2"}})
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        claude.join(".claude.json"),
        json!({"oauthAccount": {"emailAddress": EMAIL, "organizationType": "claude_max",
            "organizationRateLimitTier": "default_claude_max_20x"}})
        .to_string(),
    )
    .unwrap();
    std::env::set_var("CLAUDE_CONFIG_DIR", &claude);
    std::env::set_var("CODEX_HOME", &codex);
    id_token
}

#[tokio::test(flavor = "multi_thread")]
async fn the_built_in_page_gets_the_logins_masked_and_no_other_page_does() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Daemon::start(dir.path()).await;
    let id_token = logins(&dir.path().join("logins"));
    let cred = d.page(true).await;
    let r = who(&d, &cred).await;
    assert_eq!(r.code, 200, "{}", r.body);
    let p = &r.json["providers"];
    assert_eq!(
        (
            p["claude"]["who"]["email_masked"].as_str(),
            p["claude"]["who"]["plan"].as_str(),
            p["codex"]["who"]["email_masked"].as_str(),
            p["codex"]["who"]["plan"].as_str()
        ),
        (
            Some("pa***@example.com"),
            Some("claude_max"),
            Some("pa***@example.com"),
            Some("pro")
        ),
        "reason: who_not_answered {}",
        r.body
    );
    assert!(p["grok"].is_null(), "{}", r.body);
    for leaked in [
        EMAIL,
        "ACCESS-SECRET-1",
        "REFRESH-SECRET-2",
        id_token.as_str(),
        id_token.split('.').nth(1).unwrap(),
    ] {
        assert!(!r.body.contains(leaked), "reason: login_leaked");
    }
    // a user folder page reads none
    let user = d.page_form(true, "&to=user").await;
    let r = who(&d, &user).await;
    assert_eq!(
        (r.code, r.json["code"].as_str()),
        (403, Some("page_only")),
        "reason: user_page_reached {}",
        r.body
    );
    // a pairing carried over an update reads none and says so
    let later = d.page(true).await;
    d.shutdown().await;
    put_carry(dir.path(), &later);
    let mut d = Daemon::start(dir.path()).await;
    logins(&dir.path().join("logins"));
    let r = who(&d, &later).await;
    assert_eq!(
        (r.code, r.json["code"].as_str()),
        (403, Some("pair_carried")),
        "reason: carried_reached {}",
        r.body
    );
    d.shutdown().await;
}
