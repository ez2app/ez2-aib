//! 「啟用本人驗證」 on the built-in page (Andy 12-01 21:2x: never a `.cmd` to double-click, AIB
//! does it; ebab8 21:30: aibd side by 08de5, the page through fingerAct with 202 + ticket):
//!
//! - `{"type":"owner_key_status"}`: read only, no window. `{"present":false}` when this
//!   computer has no owner key; else `{"present":true,"fingerprint":"SHA256:<base64>",
//!   "hw_backed":bool}`. The fingerprint is the sha256 of `key.pub` (65 bytes, X9.63), the same
//!   value the K sheet's `OWNER_P256_SHA256` holds (in hex there). A key there but not this
//!   account's or not readable is its refusal word (never shown as on).
//! - `{"type":"owner_key_init","ticket"?}`: makes the owner key, the same key `aibd ctl pair-key
//!   init` makes (`<data>/pair-key/key.blob` + `key.pub`), after the owner's check:
//!   - built-in page of this pairing only (the caller refuses the others, as the handoff acts);
//!   - Windows only, at the signed-in user's desktop (`owner_key_not_desktop` elsewhere). On
//!     Windows the owner check is the Hello gesture with no key (B2), so the ticket can be
//!     approved before the key exists; on a Mac the owner check is this key itself and
//!     `aibd install` makes it, so the page is told `owner_key_mac_use_install` (3e53b 1);
//!   - never over a key that is there (`owner_key_exists`), checked before the ask and again
//!     after it. The one exception (N3, c2f0b REVIEW-hello-ngc-name): a key Windows itself cannot
//!     open or whose public key is not `key.pub` (`owner_key_unusable` in the status) is moved
//!     aside to `pair-key.unusable-<secs>` (never deleted) and made again, after the same ticket;
//!   - at most 3 failed or cancelled makes in 10 minutes; the 4th try is `owner_key_rate_limited`
//!     (3e53b 3);
//!   - made by [`crate::touch::make_pair_key`]: written new, the start-up check run on it, and
//!     nothing kept on any failure (a key that signs without the owner is `pair_key_weak`).
//!
//! Nothing of the key but its public fingerprint leaves this module.

use std::path::Path;

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::api::AppState;
use crate::touch::PUBLIC_KEY_LEN;

/// The read.
pub const STATUS: &str = "owner_key_status";
/// The make.
pub const INIT: &str = "owner_key_init";
/// Reads the public key the device reports for a blob, with no window: `Ok(None)` = the device
/// says plainly no such key is there; `Err` = it could not say (busy, locked, …).
pub type Reader = fn(&[u8]) -> Result<Option<[u8; PUBLIC_KEY_LEN]>, ()>;
/// A key whose files are there but the device cannot use (N3): made again from the page.
pub const UNUSABLE: &str = "owner_key_unusable";
/// Failed or cancelled makes kept in [`RATE_WINDOW`] before the next try is refused.
pub const RATE_MAX: usize = 3;
/// 10 minutes (3e53b 3).
pub const RATE_WINDOW: std::time::Duration = std::time::Duration::from_secs(600);
/// The window's operation.
pub const OP: &str = "owner.key_init";
/// What the window says is done, word for word.
pub const DOES: &str =
    "AIB:建立這台電腦的擁有者鑰匙。確認後 Windows Hello 會再跳一次建立鑰匙;鑰匙只存在這台電腦，之後開站與封存用它確認是本人";

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    #[serde(rename = "type")]
    _kind: String,
    #[serde(default)]
    ticket: Option<String>,
}

fn refuse(status: StatusCode, code: &str) -> Response {
    (status, Json(json!({ "code": code }))).into_response()
}

/// `SHA256:` + the unpadded standard base64 of sha256(`key.pub`), as `ssh-keygen -l` writes.
pub fn fingerprint(public: &[u8; PUBLIC_KEY_LEN]) -> String {
    use base64::Engine;
    use sha2::Digest;
    format!(
        "SHA256:{}",
        base64::engine::general_purpose::STANDARD_NO_PAD.encode(sha2::Sha256::digest(public))
    )
}

/// Either key file there (a link counts as there).
pub fn key_there(dir: &Path) -> bool {
    ["key.blob", "key.pub"]
        .iter()
        .any(|n| std::fs::symlink_metadata(dir.join(n)).is_ok())
}

/// The status answer for the key folder `dir`; `hw` says whether a key blob is kept in
/// hardware. `Err` = a key is there but not usable as this account's (its word).
/// `read` (Windows) is the public key the device reports for a blob. Only a key the device says
/// plainly is not there, or whose public key is not `key.pub`, is `owner_key_unusable` (c2f0b
/// N3); a device that could not say is `owner_key_failed` and nothing is decided (3e53b L1).
/// Without `read` (no device to ask without a window) the files are taken as is.
pub fn status_of(
    dir: &Path,
    hw: &dyn Fn(&[u8]) -> bool,
    read: Option<Reader>,
) -> Result<Value, &'static str> {
    if !key_there(dir) {
        return Ok(json!({ "present": false }));
    }
    let k = crate::touch::load(dir)?;
    if let Some(read) = read {
        match read(&k.blob) {
            Ok(Some(p)) if p == k.public => {}
            Ok(_) => return Err(UNUSABLE),
            Err(()) => return Err("owner_key_failed"),
        }
    }
    Ok(json!({
        "present": true,
        "fingerprint": fingerprint(&k.public),
        "hw_backed": hw(&k.blob),
    }))
}

/// Make the key in `dir` (platform free, so its order and refusals are tested everywhere):
/// refused when a key is there; `create` makes the key (it may show the Hello window) and
/// answers its word on failure; then [`crate::touch::make_pair_key`] writes it new and runs
/// the start-up check on `dev`, keeping nothing on failure. `Ok` = the new public key.
pub fn make_in(
    dir: &Path,
    create: impl FnOnce() -> Result<(Vec<u8>, [u8; PUBLIC_KEY_LEN]), &'static str>,
    dev: &dyn crate::touch::KeyDevice,
    delete: impl FnOnce(&[u8]),
) -> Result<[u8; PUBLIC_KEY_LEN], &'static str> {
    if key_there(dir) {
        return Err("owner_key_exists");
    }
    let made_word = std::cell::Cell::new(None::<&'static str>);
    let r = crate::touch::make_pair_key(
        dir,
        || {
            create().map_err(|w| {
                made_word.set(Some(w));
                w.to_owned()
            })
        },
        dev,
        delete,
    );
    match (r, made_word.get()) {
        (Ok(()), _) => crate::touch::load(dir)
            .map(|k| k.public)
            .map_err(|_| "owner_key_failed"),
        (Err(_), Some(w)) => Err(w),
        // written but the start-up check failed (the probe signed without the owner, or the
        // device did not give back the stored key): nothing kept
        (Err(why), None) if why.contains("start-up check") => Err("pair_key_weak"),
        (Err(_), None) => Err("owner_key_failed"),
    }
}

/// Whether one more try may run: fewer than [`RATE_MAX`] of `fails` (when each failed) are
/// within [`RATE_WINDOW`] of `now`.
pub fn rate_ok(fails: &[std::time::Instant], now: std::time::Instant) -> bool {
    fails
        .iter()
        .filter(|t| now.saturating_duration_since(**t) < RATE_WINDOW)
        .count()
        < RATE_MAX
}

static FAILS: std::sync::Mutex<Vec<std::time::Instant>> = std::sync::Mutex::new(Vec::new());

fn rate_here() -> bool {
    let now = std::time::Instant::now();
    let mut f = FAILS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    f.retain(|t| now.saturating_duration_since(*t) < RATE_WINDOW);
    rate_ok(&f, now)
}

fn failed_here() {
    FAILS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(std::time::Instant::now());
}

/// Move an unusable key's folder aside (never deleted): `<dir>.unusable-<secs>`.
pub fn move_aside(dir: &Path, secs: u64) -> Result<(), &'static str> {
    let mut to = dir.as_os_str().to_owned();
    to.push(format!(".unusable-{secs}"));
    if std::fs::symlink_metadata(&to).is_ok() {
        return Err("owner_key_failed");
    }
    std::fs::rename(dir, &to).map_err(|_| "owner_key_failed")
}

/// A Hello error as the page's word.
pub fn hello_word(code: &str) -> &'static str {
    match code {
        "cancel" | "timeout" | "auth_failed" => "finger_cancel",
        "unavailable" => "owner_key_not_desktop",
        "no_biometry" => "owner_key_no_hello",
        "owner_window_still_open" => "owner_window_still_open",
        _ => "owner_key_failed",
    }
}

fn status_code(word: &str) -> StatusCode {
    match word {
        "owner_key_exists"
        | "owner_key_not_desktop"
        | "owner_key_mac_use_install"
        | "owner_key_unusable"
        | "owner_key_no_hello"
        | "owner_window_still_open" => StatusCode::CONFLICT,
        "finger_cancel" => StatusCode::FORBIDDEN,
        "owner_key_rate_limited" => StatusCode::TOO_MANY_REQUESTS,
        "owner_key_unsupported" => StatusCode::NOT_IMPLEMENTED,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

/// Whether the hardware keeps this blob's key.
fn hw_here(blob: &[u8]) -> bool {
    #[cfg(windows)]
    {
        crate::touch::WinHello::hardware_bound(blob)
    }
    // the Secure Enclave
    #[cfg(target_os = "macos")]
    {
        let _ = blob;
        true
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = blob;
        false
    }
}

/// The public key Windows reports for a blob (no window); elsewhere nothing to ask.
fn read_here() -> Option<Reader> {
    #[cfg(windows)]
    {
        Some(|blob: &[u8]| aib_sys::hello_ncrypt::public_key_if_there(blob).map_err(drop))
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Whether the key in `dir` may be made: `Ok(false)` none there, `Ok(true)` an unusable one
/// to move aside (N3); `Err` its word (a usable or half key: exists; a device that could not
/// say: failed, nothing touched).
pub fn there_of(dir: &Path, read: Option<Reader>) -> Result<bool, &'static str> {
    if !key_there(dir) {
        return Ok(false);
    }
    match status_of(dir, &|_| false, read) {
        Ok(_) => Err("owner_key_exists"),
        Err(w) if w == UNUSABLE => Ok(true),
        Err("owner_key_failed") => Err("owner_key_failed"),
        Err(_) => Err("owner_key_exists"),
    }
}

fn there_here(dir: &Path) -> Result<bool, &'static str> {
    there_of(dir, read_here())
}

/// `owner_key_status`.
pub async fn status(st: AppState) -> Response {
    let dir = crate::touch::key_dir(&crate::registry::data_of(&st));
    match tokio::task::spawn_blocking(move || status_of(&dir, &hw_here, read_here())).await {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(why)) => refuse(StatusCode::CONFLICT, why),
        Err(_) => refuse(StatusCode::INTERNAL_SERVER_ERROR, "owner_key_failed"),
    }
}

/// Not at the signed-in user's desktop: the page's word (3e53b 4).
pub fn not_desktop<E>(r: Result<(), E>) -> Result<(), &'static str> {
    r.map_err(|_| "owner_key_not_desktop")
}

/// Where a key can be made from the page now: `Err` = why not.
fn may_make_here() -> Result<(), &'static str> {
    #[cfg(windows)]
    {
        not_desktop(aib_sys::hello::interactive_session())
    }
    #[cfg(target_os = "macos")]
    {
        Err("owner_key_mac_use_install")
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        Err("owner_key_unsupported")
    }
}

/// Make the key here (Windows): a Passport key named `aibd-pair-<32 hex>`, as `pair-key init`.
fn make_here(dir: &Path) -> Result<[u8; PUBLIC_KEY_LEN], &'static str> {
    #[cfg(windows)]
    {
        let mut r = [0u8; 16];
        getrandom::fill(&mut r).map_err(|_| "owner_key_failed")?;
        let name: String = std::iter::once("aibd-pair-".to_string())
            .chain(r.iter().map(|b| format!("{b:02x}")))
            .collect();
        make_in(
            dir,
            || {
                aib_sys::hello_ncrypt::create(name.as_bytes())
                    .map(|public| (name.as_bytes().to_vec(), public))
                    .map_err(|e| hello_word(e.code()))
            },
            &crate::touch::WinHello,
            |blob| {
                let _ = aib_sys::hello_ncrypt::delete(blob);
            },
        )
    }
    #[cfg(not(windows))]
    {
        let _ = dir;
        may_make_here().map(|()| [0u8; PUBLIC_KEY_LEN])
    }
}

/// `owner_key_init {ticket?}` from the built-in page of this pairing (`by` = that page).
pub async fn init(st: AppState, body: Value, by: String) -> Response {
    if serde_json::from_value::<Raw>(body.clone()).is_err() {
        return refuse(StatusCode::BAD_REQUEST, "bad_owner_key_init");
    }
    let ticket = body["ticket"].as_str().map(str::to_owned);
    if let Err(why) = may_make_here() {
        return refuse(status_code(why), why);
    }
    if !rate_here() {
        return refuse(StatusCode::TOO_MANY_REQUESTS, "owner_key_rate_limited");
    }
    let dir = crate::touch::key_dir(&crate::registry::data_of(&st));
    if let Err(why) = there_here(&dir) {
        return refuse(status_code(why), why);
    }
    let a = crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation: OP,
        resource: "this-computer".to_owned(),
        params: serde_json::to_vec(&json!({ "kind": "owner_key_init" })).unwrap_or_default(),
        by: by.clone(),
    };
    let Some(ticket) = ticket else {
        return crate::repos::asked(&a);
    };
    if !crate::owner_ok::approved_for(&ticket, &a) {
        failed_here();
        return crate::repos::not_approved();
    }
    // again after the window: a key made meanwhile is never replaced; an unusable one moved aside
    match there_here(&dir) {
        Err(why) => return refuse(status_code(why), why),
        Ok(true) => {
            let secs = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            if let Err(why) = move_aside(&dir, secs) {
                return refuse(status_code(why), why);
            }
        }
        Ok(false) => {}
    }
    let d2 = dir.clone();
    let made = tokio::task::spawn_blocking(move || make_here(&d2))
        .await
        .unwrap_or(Err("owner_key_failed"));
    let public = match made {
        Ok(p) => p,
        Err(why) => {
            failed_here();
            return refuse(status_code(why), why);
        }
    };
    let fp = fingerprint(&public);
    let hw = crate::touch::load(&dir).is_ok_and(|k| hw_here(&k.blob));
    crate::seats::side_event(
        &st,
        "owner",
        "owner.key_made",
        json!({ "fingerprint": fp, "hw_backed": hw, "by": by }),
    )
    .await;
    Json(json!({ "done": true, "fingerprint": fp, "hw_backed": hw })).into_response()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;
    use crate::touch::tests::FakeDev;

    fn tmp(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!(
            "okey-{tag}-{}-{:08x}",
            std::process::id(),
            getrandom::u32().unwrap()
        ));
        std::fs::create_dir_all(&d).unwrap();
        d.join("pair-key")
    }

    fn dev(probe_ok: bool, public: [u8; PUBLIC_KEY_LEN]) -> FakeDev {
        FakeDev {
            public,
            probe_ok,
            sign_ok: true,
            good_sig: true,
        }
    }

    fn pub_key(b: u8) -> [u8; PUBLIC_KEY_LEN] {
        let mut p = [b; PUBLIC_KEY_LEN];
        p[0] = 4;
        p
    }

    #[test]
    fn fingerprint_is_sha256_base64_unpadded() {
        // sha256 of 65 bytes 0x04 + 64 x 0x00, base64 without '='
        let mut p = [0u8; PUBLIC_KEY_LEN];
        p[0] = 4;
        let f = fingerprint(&p);
        assert!(f.starts_with("SHA256:"), "reason: okey_fp_prefix");
        assert_eq!(f.len(), 7 + 43, "reason: okey_fp_len {f}");
        assert!(!f.contains('='), "reason: okey_fp_unpadded");
        use sha2::Digest;
        let hex: String = sha2::Sha256::digest(p)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        use base64::Engine;
        let back = base64::engine::general_purpose::STANDARD_NO_PAD
            .decode(f.trim_start_matches("SHA256:"))
            .unwrap();
        let back_hex: String = back.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(back_hex, hex, "reason: okey_fp_same_as_k_sheet_hex");
    }

    #[test]
    fn status_says_absent_present_or_the_refusal() {
        let dir = tmp("st");
        assert_eq!(
            status_of(&dir, &|_| true, None).unwrap(),
            json!({ "present": false }),
            "reason: okey_status_absent"
        );
        let p = pub_key(7);
        make_in(&dir, || Ok((b"blob-a".to_vec(), p)), &dev(true, p), |_| {}).unwrap();
        let v = status_of(&dir, &|b| b == b"blob-a", None).unwrap();
        assert_eq!(v["present"], true, "reason: okey_status_present");
        assert_eq!(v["fingerprint"], fingerprint(&p), "reason: okey_status_fp");
        assert_eq!(v["hw_backed"], true, "reason: okey_status_hw");
        // only one of the two files: there, but not usable ⇒ its word, never "on"
        std::fs::remove_file(dir.join("key.blob")).unwrap();
        assert!(
            status_of(&dir, &|_| true, None).is_err(),
            "reason: okey_status_half_key_refused"
        );
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn make_never_over_a_key_and_keeps_nothing_on_failure() {
        let dir = tmp("mk");
        let p = pub_key(9);
        // the Hello window cancelled: its word, nothing written
        assert_eq!(
            make_in(&dir, || Err("finger_cancel"), &dev(true, p), |_| {}),
            Err("finger_cancel"),
            "reason: okey_make_cancel_word"
        );
        assert!(!key_there(&dir), "reason: okey_make_cancel_nothing_kept");
        // a key that signs without the owner: pair_key_weak, nothing kept, the key deleted
        let deleted = std::cell::Cell::new(false);
        assert_eq!(
            make_in(
                &dir,
                || Ok((b"weak".to_vec(), p)),
                &dev(false, p),
                |_| deleted.set(true)
            ),
            Err("pair_key_weak"),
            "reason: okey_make_weak"
        );
        assert!(
            !key_there(&dir) && deleted.get(),
            "reason: okey_make_weak_nothing_kept"
        );
        // made: the public key back
        assert_eq!(
            make_in(&dir, || Ok((b"good".to_vec(), p)), &dev(true, p), |_| {}),
            Ok(p),
            "reason: okey_make_ok"
        );
        // a key there: refused before anything is made, its files byte for byte the same
        let files_before = [sha_of(&dir.join("key.blob")), sha_of(&dir.join("key.pub"))];
        let asked = std::cell::Cell::new(false);
        assert_eq!(
            make_in(
                &dir,
                || {
                    asked.set(true);
                    Ok((b"second".to_vec(), pub_key(3)))
                },
                &dev(true, pub_key(3)),
                |_| {}
            ),
            Err("owner_key_exists"),
            "reason: okey_make_exists"
        );
        assert!(!asked.get(), "reason: okey_make_exists_no_window");
        assert_eq!(
            [sha_of(&dir.join("key.blob")), sha_of(&dir.join("key.pub"))],
            files_before,
            "reason: okey_make_exists_files_unchanged"
        );
        assert_eq!(
            crate::touch::load(&dir).unwrap().public,
            p,
            "reason: okey_make_exists_kept_old"
        );
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn the_window_says_only_what_is_made() {
        assert_eq!(
            crate::owner_ok::plain_words(OP, br#"{"kind":"owner_key_init"}"#).as_deref(),
            Some(DOES),
            "reason: okey_window_words"
        );
        for p in [
            r#"{"kind":"other"}"#,
            r#"{"kind":"owner_key_init","name":"x"}"#,
            "[]",
        ] {
            assert!(
                crate::owner_ok::plain_words(OP, p.as_bytes()).is_none(),
                "reason: okey_window_refuses_other_params {p}"
            );
        }
    }

    fn sha_of(p: &std::path::Path) -> String {
        use sha2::Digest;
        sha2::Sha256::digest(std::fs::read(p).unwrap())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    #[test]
    fn the_window_names_the_owner_key() {
        assert!(
            DOES.starts_with("AIB:建立這台電腦的擁有者鑰匙"),
            "reason: okey_window_names_owner_key"
        );
    }

    #[test]
    fn not_at_the_desktop_is_its_word() {
        assert_eq!(
            not_desktop(Err(())),
            Err("owner_key_not_desktop"),
            "reason: okey_not_desktop"
        );
        assert_eq!(not_desktop::<()>(Ok(())), Ok(()), "reason: okey_desktop_ok");
        assert_eq!(
            status_code("owner_key_not_desktop"),
            StatusCode::CONFLICT,
            "reason: okey_not_desktop_status"
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_mac_is_told_to_use_install() {
        assert_eq!(
            may_make_here(),
            Err("owner_key_mac_use_install"),
            "reason: okey_mac_use_install"
        );
        assert_eq!(
            make_here(std::path::Path::new("/nonexistent-okey")),
            Err("owner_key_mac_use_install"),
            "reason: okey_mac_make_refused"
        );
    }

    #[test]
    fn the_fourth_try_in_ten_minutes_is_refused() {
        let now = std::time::Instant::now();
        let ago = |s: u64| now.checked_sub(std::time::Duration::from_secs(s)).unwrap();
        assert!(rate_ok(&[], now), "reason: okey_rate_first");
        assert!(rate_ok(&[ago(10), ago(20)], now), "reason: okey_rate_third");
        assert!(
            !rate_ok(&[ago(10), ago(20), ago(599)], now),
            "reason: okey_rate_limited"
        );
        assert!(
            rate_ok(&[ago(10), ago(20), ago(600)], now),
            "reason: okey_rate_window_ends"
        );
        assert_eq!(
            status_code("owner_key_rate_limited"),
            StatusCode::TOO_MANY_REQUESTS,
            "reason: okey_rate_status"
        );
    }

    #[test]
    fn a_key_the_device_cannot_use_is_unusable_and_moved_aside() {
        let dir = tmp("n3");
        let p = pub_key(5);
        make_in(&dir, || Ok((b"blob-n".to_vec(), p)), &dev(true, p), |_| {}).unwrap();
        let same: Reader = |_| Ok(Some(pub_key(5)));
        let other: Reader = |_| Ok(Some(pub_key(6)));
        let gone: Reader = |_| Ok(None);
        let busy: Reader = |_| Err(());
        assert_eq!(
            status_of(&dir, &|_| true, Some(same)).unwrap()["present"],
            true,
            "reason: okey_n3_same_ok"
        );
        assert_eq!(
            status_of(&dir, &|_| true, Some(other)),
            Err(UNUSABLE),
            "reason: okey_n3_other_unusable"
        );
        assert_eq!(
            status_of(&dir, &|_| true, Some(gone)),
            Err(UNUSABLE),
            "reason: okey_n3_gone_unusable"
        );
        let before = [sha_of(&dir.join("key.blob")), sha_of(&dir.join("key.pub"))];
        // 3e53b L1: a device that could not say (TPM busy, container locked) never makes a good
        // key look gone: failed, and the folder is not moved
        assert_eq!(
            status_of(&dir, &|_| true, Some(busy)),
            Err("owner_key_failed"),
            "reason: okey_n3_busy_is_not_unusable"
        );
        assert_eq!(
            there_of(&dir, Some(busy)),
            Err("owner_key_failed"),
            "reason: okey_n3_busy_never_moves"
        );
        assert_eq!(
            there_of(&dir, Some(gone)),
            Ok(true),
            "reason: okey_n3_gone_moves"
        );
        assert_eq!(
            there_of(&dir, Some(same)),
            Err("owner_key_exists"),
            "reason: okey_n3_good_kept"
        );
        assert_eq!(
            [sha_of(&dir.join("key.blob")), sha_of(&dir.join("key.pub"))],
            before,
            "reason: okey_n3_busy_untouched"
        );
        move_aside(&dir, 42).unwrap();
        let mut aside = dir.as_os_str().to_owned();
        aside.push(".unusable-42");
        let aside = std::path::PathBuf::from(aside);
        assert!(!key_there(&dir), "reason: okey_n3_moved");
        assert_eq!(
            [
                sha_of(&aside.join("key.blob")),
                sha_of(&aside.join("key.pub"))
            ],
            before,
            "reason: okey_n3_kept_aside"
        );
        // a second move to the same name never replaces the first
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(
            move_aside(&dir, 42),
            Err("owner_key_failed"),
            "reason: okey_n3_no_clobber"
        );
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn hello_words() {
        for (c, w) in [
            ("cancel", "finger_cancel"),
            ("timeout", "finger_cancel"),
            ("unavailable", "owner_key_not_desktop"),
            ("no_biometry", "owner_key_no_hello"),
            ("se_error", "owner_key_failed"),
        ] {
            assert_eq!(hello_word(c), w, "reason: okey_hello_word {c}");
        }
    }
}
