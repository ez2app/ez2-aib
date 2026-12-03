//! W1–W3 (S102 / T23, DESIGN-S102-windows-hello-56cda-1115 r1, plan A, 519d0 11-16 00:01):
//! Windows Hello owner keys — NCrypt with the Microsoft Passport key storage provider,
//! the prompt text set by aibd.
//!
//! This part (W1a) holds what needs no Hello prompt, so it compiles on every platform and
//! its tests run in every receipt:
//! - [`classify`]: an NCrypt `HRESULT` → the 1.x word ([`HelloError::code`]). Cancel and
//!   time-out are `cancel`, never success (WH1).
//! - [`probe_outcome`]: a silent signature that *succeeds* is a weak key (WH5): the key
//!   must ask for the owner every time.
//! - [`session_gate`]: aibd outside the signed-in user's desktop session (session 0, as
//!   when started over ssh, or not the active console) is `unavailable` at once — no prompt
//!   it could never show, no wait for a time-out (a9136 S83 r1, WH7).
//! - [`raw_to_der`] / [`der_to_raw`] and [`ecc_blob_to_x963`] / [`x963_to_ecc_blob`]:
//!   NCrypt / BCrypt speak raw `r‖s` and `BCRYPT_ECCKEY_BLOB`; aib-approve speaks DER and
//!   X9.63 `04‖X‖Y`, as the macOS Secure Enclave does.
//! - [`reason_wide`]: the prompt text as the NUL-terminated UTF-16 that
//!   `NCRYPT_USE_CONTEXT_PROPERTY` takes.
//!
//! The key calls themselves (create / sign / verify) come in W1b, after the W0 owner-present
//! run on the laptop settles the Passport key name and the codes it really returns. Until
//! then the mapping in [`classify`] for "Hello not set up" is the documented one, unverified.

/// What a Windows Hello owner-key call ended in; [`HelloError::code`] is the 1.x word the
/// callers and aib-approve already use for the macOS key.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HelloError {
    #[error("bad argument: {0}")]
    BadArg(&'static str),
    #[error("the owner cancelled, or the prompt timed out")]
    Cancel,
    #[error("Windows Hello is not set up or not available on this machine")]
    NoHello,
    #[error("not in the signed-in user's desktop session (session 0, or not the active console)")]
    Unavailable,
    #[error("Windows Hello refused")]
    AuthFailed,
    #[error("the key signs without asking for the owner")]
    WeakKey,
    #[error("the key could not be probed")]
    KeyProbeFailed,
    #[error("the key is gone or not readable")]
    BadKey,
    #[error("os error 0x{0:08x}")]
    Os(u32),
    /// aibd's own limit passed before the owner answered (S10-3b-2; the Hello window may stay
    /// up until Windows closes it, see [`run_limited`]).
    #[error("the owner did not answer in time")]
    TimedOut,
    /// An earlier Hello window is still up: no second one (S10-3b-2).
    #[error("an earlier Windows Hello window is still open")]
    StillOpen,
    /// An NCrypt step refused with this code (andywin 12-01: the step names where it stopped).
    #[error("{0} failed: os error 0x{1:08x}")]
    Step(&'static str, u32),
}

impl HelloError {
    /// The 1.x word (same words as `presence_macos::SeError::code`, plus `unavailable`).
    pub fn code(&self) -> &'static str {
        match self {
            HelloError::BadArg(_) => "bad_arg",
            HelloError::Cancel => "cancel",
            HelloError::NoHello => "no_biometry",
            HelloError::Unavailable => "unavailable",
            HelloError::AuthFailed => "auth_failed",
            HelloError::WeakKey => "weak_key",
            HelloError::KeyProbeFailed => "key_probe_failed",
            HelloError::BadKey => "corrupt",
            HelloError::Os(_) => "se_error",
            HelloError::TimedOut => "timeout",
            HelloError::StillOpen => "owner_window_still_open",
            HelloError::Step(..) => "se_error",
        }
    }
}

/// An unknown OS code from `step` names the step; cancel, no Hello and the rest stay as
/// [`classify`] gave them.
pub fn at_step(step: &'static str) -> impl Fn(HelloError) -> HelloError {
    move |e| match e {
        HelloError::Os(c) => HelloError::Step(step, c),
        e => e,
    }
}

/// The Passport (NGC) provider's name for aibd's key `blob`: `<user SID>//aibd/pair/<blob>`.
/// A bare name is refused with NTE_INVALID_PARAMETER (0x80090027); the SID-scoped
/// `<SID>//<domain>/<sub>/<name>` form was measured on andywin 12-01 (c2f0b, create +
/// set property only, never finalized). `blob` is aibd's own `aibd-pair-<hex>`.
pub fn ngc_key_name(sid: &str, blob: &str) -> Result<String, HelloError> {
    let sid_ok = sid.len() <= 184
        && sid.starts_with("S-1-")
        && sid[4..].bytes().all(|b| b.is_ascii_digit() || b == b'-');
    let blob_ok = (1..=64).contains(&blob.len())
        && blob
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if !sid_ok {
        return Err(HelloError::BadArg("user sid"));
    }
    if !blob_ok {
        return Err(HelloError::BadKey);
    }
    Ok(format!("{sid}//aibd/pair/{blob}"))
}

/// `HRESULT`s NCrypt returns (values from windows-sys 0.61.2; kept here so the mapping is
/// tested on every platform).
pub mod hr {
    pub const NTE_USER_CANCELLED: u32 = 0x8009_0036;
    /// `HRESULT_FROM_WIN32(ERROR_CANCELLED)`
    pub const WIN32_CANCELLED: u32 = 0x8007_04C7;
    /// `HRESULT_FROM_WIN32(ERROR_TIMEOUT)`: a prompt nobody answered counts as cancel
    pub const WIN32_TIMEOUT: u32 = 0x8007_05B4;
    pub const SCARD_W_CANCELLED_BY_USER: u32 = 0x8010_006E;
    /// the key wants the owner but the call was silent: what a probe hopes for
    pub const NTE_SILENT_CONTEXT: u32 = 0x8009_0022;
    pub const NTE_DEVICE_NOT_FOUND: u32 = 0x8009_0035;
    pub const NTE_DEVICE_NOT_READY: u32 = 0x8009_0030;
    pub const NTE_NOT_SUPPORTED: u32 = 0x8009_0029;
    pub const NTE_BAD_PROVIDER: u32 = 0x8009_0013;
    pub const NTE_PROV_DLL_NOT_FOUND: u32 = 0x8009_001E;
    pub const NTE_NOT_FOUND: u32 = 0x8009_0011;
    pub const NTE_BAD_KEYSET: u32 = 0x8009_0016;
    pub const NTE_NO_KEY: u32 = 0x8009_000D;
    pub const NTE_PERM: u32 = 0x8009_0010;
}

/// A failed NCrypt call's `HRESULT` → its error. Cancel and time-out are [`HelloError::Cancel`]
/// (never a success); a provider or device that is not there is [`HelloError::NoHello`];
/// anything not known is [`HelloError::Os`], which callers treat as a refusal.
pub fn classify(code: u32) -> HelloError {
    match code {
        hr::NTE_USER_CANCELLED
        | hr::WIN32_CANCELLED
        | hr::WIN32_TIMEOUT
        | hr::SCARD_W_CANCELLED_BY_USER => HelloError::Cancel,
        hr::NTE_DEVICE_NOT_FOUND
        | hr::NTE_DEVICE_NOT_READY
        | hr::NTE_NOT_SUPPORTED
        | hr::NTE_BAD_PROVIDER
        | hr::NTE_PROV_DLL_NOT_FOUND => HelloError::NoHello,
        hr::NTE_NOT_FOUND | hr::NTE_BAD_KEYSET | hr::NTE_NO_KEY => HelloError::BadKey,
        hr::NTE_PERM => HelloError::AuthFailed,
        other => HelloError::Os(other),
    }
}

/// Whether an `NCryptOpenKey` `HRESULT` says plainly that no key of that name is there
/// (08de5 owner_key_status, 3e53b L1): only these; a busy TPM, a locked container or anything
/// else says nothing about the key.
pub fn key_absent(code: u32) -> bool {
    matches!(
        code,
        hr::NTE_BAD_KEYSET | hr::NTE_NO_KEY | hr::NTE_NOT_FOUND
    )
}

/// A silent (`NCRYPT_SILENT_FLAG`) test signature's result → whether the key is good: it
/// must refuse with [`hr::NTE_SILENT_CONTEXT`] (it wants the owner). A signature made
/// silently is a weak key; any other failure means the key could not be probed.
pub fn probe_outcome(code: u32) -> Result<(), HelloError> {
    match code {
        hr::NTE_SILENT_CONTEXT => Ok(()),
        0 => Err(HelloError::WeakKey),
        _ => Err(HelloError::KeyProbeFailed),
    }
}

/// 3e53b REVIEW-winfirst M1: the pairing key's `NCRYPT_PIN_CACHE_IS_GESTURE_REQUIRED_PROPERTY`
/// must read 1 (every use asks for the gesture; no signing for a few seconds after the owner
/// answered once). Anything else, or a value that could not be read, is a weak key.
pub fn gesture_required(read: Result<u32, HelloError>) -> Result<(), HelloError> {
    match read {
        Ok(1) => Ok(()),
        _ => Err(HelloError::WeakKey),
    }
}

/// The Passport (NGC) provider's per-key cache property (no `NCRYPT_*` constant names it).
/// Measured on andywin 12-02 (c2f0b ngcdiag v4, Andy present): a key made with it set to
/// [`NGC_CACHE_EVERY_USE`] before `NCryptFinalizeKey` reads 1 after, and a silent signature from
/// another process in the same desktop session is refused (`NTE_SILENT_CONTEXT`) at +1 and +5
/// minutes, while a key made without it (it reads 4) signs silently. RISK-win-hello-once H3.
pub const NGC_CACHE_TYPE: &str = "NgcCacheType";
/// The `NgcCacheType` value that asks for Hello on every use.
pub const NGC_CACHE_EVERY_USE: u32 = 1;

/// 3e53b RISK-win-hello-once option A: the pairing key's `NgcCacheType` must read
/// [`NGC_CACHE_EVERY_USE`]. Anything else, or a value that could not be read (a key made before
/// this check, or by another program), is a weak key: pair again.
pub fn cache_every_use(read: Result<u32, HelloError>) -> Result<(), HelloError> {
    match read {
        Ok(NGC_CACHE_EVERY_USE) => Ok(()),
        _ => Err(HelloError::WeakKey),
    }
}

/// S10-3b-2: `NCRYPT_IMPL_HARDWARE_FLAG` in `NCRYPT_IMPL_TYPE_PROPERTY`.
pub const IMPL_HARDWARE_FLAG: u32 = 1;

/// Whether a key's implementation type says the key is held in hardware (a TPM). Without a
/// TPM, Windows Hello still works with a PIN but the Passport key is a software one (3e53b
/// READ-ap26-r2 L): that key is not hardware-bound. A type that could not be read is not
/// hardware either.
pub fn impl_is_hardware(impl_type: Result<u32, HelloError>) -> bool {
    match impl_type {
        Ok(t) => t & IMPL_HARDWARE_FLAG != 0,
        Err(_) => false,
    }
}

/// S10-3b-2 (3e53b READ-winhello-wiring W2): run `sign` (a blocking NCrypt call that shows the
/// Hello window) in its own thread and give up after `limit` with [`HelloError::TimedOut`].
/// Windows offers no way to close its Hello window from here, so the signing thread goes on
/// until the owner answers or Windows ends it; while it runs, `open` stays set and every new
/// call is [`HelloError::StillOpen`] at once, so the owner never sees two windows.
pub fn run_limited<T: Send + 'static>(
    open: &'static std::sync::atomic::AtomicBool,
    limit: std::time::Duration,
    sign: impl FnOnce() -> Result<T, HelloError> + Send + 'static,
) -> Result<T, HelloError> {
    use std::sync::atomic::Ordering;
    if limit.is_zero() {
        return Err(HelloError::TimedOut);
    }
    if open.swap(true, Ordering::SeqCst) {
        return Err(HelloError::StillOpen);
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("aib-hello-sign".into())
        .spawn(move || {
            let out = sign();
            open.store(false, Ordering::SeqCst);
            let _ = tx.send(out);
        });
    if spawned.is_err() {
        open.store(false, Ordering::SeqCst);
        return Err(HelloError::KeyProbeFailed);
    }
    // one wake-up: the answer or the limit; not a periodic timer (ADR 0005 named exception,
    // as presence_macos::sign_until)
    #[allow(clippy::disallowed_methods)]
    let answered = rx.recv_timeout(limit);
    answered.unwrap_or(Err(HelloError::TimedOut))
}

/// B2 (Andy 11-26 10:1x, DECISION-win-hello-fallback-3e53b-1126): Windows Hello as a gesture
/// only, no key. `UserConsentVerificationResult` (Windows.Security.Credentials.UI) → the
/// outcome: only `Verified` (0) is a yes; cancel is [`HelloError::Cancel`]; no Hello on this
/// machine / for this user / by policy is [`HelloError::NoHello`]; anything else refuses.
pub fn consent_outcome(result: i32) -> Result<(), HelloError> {
    match result {
        0 => Ok(()),
        1..=3 => Err(HelloError::NoHello),
        4 => Err(HelloError::StillOpen),
        5 => Err(HelloError::AuthFailed),
        6 => Err(HelloError::Cancel),
        other => Err(HelloError::Os(other as u32)),
    }
}

/// `UserConsentVerifierAvailability` → whether the gesture can be asked for at all:
/// `Available` (0) only. `DeviceBusy` (4) counts as there (a window is up now).
pub fn consent_available(availability: i32) -> Result<(), HelloError> {
    match availability {
        0 | 4 => Ok(()),
        _ => Err(HelloError::NoHello),
    }
}

/// `WTSGetActiveConsoleSessionId` when no session is attached to the console.
pub const NO_CONSOLE: u32 = 0xFFFF_FFFF;

/// Whether aibd may ask for Windows Hello at all: only from the signed-in user's own
/// desktop, the active console session. Session 0 (services, ssh), no console, or another
/// session ⇒ [`HelloError::Unavailable`] at once. `own` is `None` when the session could not
/// be read, which is unavailable too.
pub fn session_gate(own: Option<u32>, console: u32) -> Result<(), HelloError> {
    match own {
        Some(s) if s != 0 && console != NO_CONSOLE && s == console => Ok(()),
        _ => Err(HelloError::Unavailable),
    }
}

/// One DER INTEGER for a 32-byte unsigned big-endian value.
fn der_int(v: &[u8]) -> Vec<u8> {
    let start = v.iter().position(|&b| b != 0).unwrap_or(v.len() - 1);
    let v = &v[start..];
    let pad = v[0] & 0x80 != 0;
    let mut out = vec![0x02, (v.len() + usize::from(pad)) as u8];
    if pad {
        out.push(0);
    }
    out.extend_from_slice(v);
    out
}

/// NCrypt's raw P-256 signature (`r‖s`, 64 bytes) → DER (`SEQUENCE { INTEGER r, INTEGER s }`).
pub fn raw_to_der(raw: &[u8]) -> Result<Vec<u8>, HelloError> {
    if raw.len() != 64 {
        return Err(HelloError::BadArg("a P-256 signature is 64 bytes"));
    }
    let (r, s) = (der_int(&raw[..32]), der_int(&raw[32..]));
    let mut out = vec![0x30, (r.len() + s.len()) as u8];
    out.extend(r);
    out.extend(s);
    Ok(out)
}

/// One DER INTEGER at the start of `d` → its value left-padded to 32 bytes, and the rest.
fn der_take_int(d: &[u8]) -> Option<([u8; 32], &[u8])> {
    let (&tag, d) = d.split_first()?;
    let (&len, d) = d.split_first()?;
    let len = usize::from(len);
    if tag != 0x02 || len == 0 || len > 33 || d.len() < len {
        return None;
    }
    let (v, rest) = d.split_at(len);
    // minimal: a leading 0 only before a high bit, and a 33rd byte only as that 0
    if len > 1 && v[0] == 0 && v[1] & 0x80 == 0 {
        return None;
    }
    // r and s are positive: a first byte with its high bit set is a negative integer
    if v[0] & 0x80 != 0 {
        return None;
    }
    let v = if len == 33 {
        if v[0] != 0 {
            return None;
        }
        &v[1..]
    } else {
        v
    };
    let mut out = [0u8; 32];
    out[32 - v.len()..].copy_from_slice(v);
    Some((out, rest))
}

/// DER (`SEQUENCE { INTEGER r, INTEGER s }`) → raw `r‖s` for `BCryptVerifySignature`;
/// anything else, or bytes left over, is refused.
pub fn der_to_raw(der: &[u8]) -> Result<[u8; 64], HelloError> {
    let bad = HelloError::BadArg("not a DER P-256 signature");
    let body = match der {
        [0x30, len, body @ ..] if usize::from(*len) == body.len() => body,
        _ => return Err(bad),
    };
    let (r, rest) = der_take_int(body).ok_or_else(|| bad.clone())?;
    let (s, rest) = der_take_int(rest).ok_or_else(|| bad.clone())?;
    if !rest.is_empty() {
        return Err(bad);
    }
    let mut out = [0u8; 64];
    out[..32].copy_from_slice(&r);
    out[32..].copy_from_slice(&s);
    Ok(out)
}

/// `BCRYPT_ECDSA_PUBLIC_P256_MAGIC` ("ECS1", little-endian).
pub const ECS1: u32 = 0x3153_4345;

/// A `BCRYPT_ECCPUBLIC_BLOB` for P-256 (magic, key length 32, X, Y) → X9.63 `04‖X‖Y`.
pub fn ecc_blob_to_x963(blob: &[u8]) -> Result<[u8; 65], HelloError> {
    let bad = HelloError::BadArg("not a P-256 ECCPUBLICBLOB");
    if blob.len() != 72 {
        return Err(bad);
    }
    let word = |i: usize| u32::from_le_bytes([blob[i], blob[i + 1], blob[i + 2], blob[i + 3]]);
    if word(0) != ECS1 || word(4) != 32 {
        return Err(bad);
    }
    let mut out = [0u8; 65];
    out[0] = 0x04;
    out[1..].copy_from_slice(&blob[8..]);
    Ok(out)
}

/// X9.63 `04‖X‖Y` → the `BCRYPT_ECCPUBLIC_BLOB` `BCryptImportKeyPair` takes.
pub fn x963_to_ecc_blob(public: &[u8; 65]) -> Result<[u8; 72], HelloError> {
    if public[0] != 0x04 {
        return Err(HelloError::BadArg("not an uncompressed X9.63 public key"));
    }
    let mut out = [0u8; 72];
    out[..4].copy_from_slice(&ECS1.to_le_bytes());
    out[4..8].copy_from_slice(&32u32.to_le_bytes());
    out[8..].copy_from_slice(&public[1..]);
    Ok(out)
}

/// The prompt text as NUL-terminated UTF-16 (`NCRYPT_USE_CONTEXT_PROPERTY`). aib-approve
/// checks length and characters first; here an empty text or an inner NUL is refused, so
/// the owner never sees a cut-short line.
pub fn reason_wide(reason: &str) -> Result<Vec<u16>, HelloError> {
    if reason.is_empty() {
        return Err(HelloError::BadArg("empty prompt text"));
    }
    if reason.contains('\0') {
        return Err(HelloError::BadArg("prompt text with a NUL"));
    }
    let mut w: Vec<u16> = reason.encode_utf16().collect();
    w.push(0);
    Ok(w)
}

/// [`session_gate`] for this process: its session (`ProcessIdToSessionId`) against the
/// active console session (`WTSGetActiveConsoleSessionId`).
#[cfg(windows)]
pub fn interactive_session() -> Result<(), HelloError> {
    use windows_sys::Win32::System::RemoteDesktop::{
        ProcessIdToSessionId, WTSGetActiveConsoleSessionId,
    };
    let mut own: u32 = 0;
    // SAFETY: `own` is a live u32 the call writes once; the pid is our own; no other pointers.
    let ok = unsafe { ProcessIdToSessionId(std::process::id(), &mut own) };
    // SAFETY: takes no arguments and touches no memory of ours.
    let console = unsafe { WTSGetActiveConsoleSessionId() };
    session_gate((ok != 0).then_some(own), console)
}

/// A fixed P-256 test vector (made once with openssl, 11-25): `PUBLIC` (X9.63) signed
/// `MESSAGE` (SHA-256, ECDSA) as `SIGNATURE` (DER). The Windows BCrypt check and the macOS
/// Security check must both take it and both refuse it changed, so a verifier that says yes to
/// everything, or no to everything, is caught on each platform's test run. Only those two
/// platforms' tests read it: on Linux it would be dead code, an error under the knife cells'
/// `-D warnings` (#898 crate knives Linux 4/4, knives-01-hello WH1 rc 101 with no test run).
#[cfg(all(test, any(windows, target_os = "macos")))]
pub(crate) mod vector {
    pub const MESSAGE: &[u8] = b"aibd/hello-verify/test-vector/v1";
    pub const PUBLIC: [u8; 65] = [
        0x04, 0xc5, 0x81, 0x94, 0xf1, 0xe8, 0xf1, 0xb9, 0xb0, 0x6e, 0xc9, 0x4d, 0xdc, 0xfe, 0xf7,
        0x69, 0x62, 0x79, 0x90, 0x04, 0x49, 0xee, 0x7a, 0x2a, 0xe6, 0xa5, 0x6f, 0x36, 0x05, 0x4d,
        0x6d, 0x88, 0x10, 0x2f, 0x3e, 0x25, 0xce, 0x09, 0x00, 0xb2, 0xb9, 0x16, 0x77, 0xc5, 0x36,
        0xb7, 0xc2, 0xb0, 0xf1, 0x66, 0xb0, 0xda, 0xb1, 0x74, 0xa6, 0x55, 0xc2, 0x6d, 0x8e, 0xc5,
        0x18, 0x75, 0x9f, 0xb6, 0x06,
    ];
    pub const SIGNATURE: [u8; 72] = [
        0x30, 0x46, 0x02, 0x21, 0x00, 0xd8, 0x46, 0xd0, 0x12, 0x25, 0xb7, 0xf5, 0x3f, 0xb0, 0xa0,
        0x75, 0x2b, 0xa2, 0x29, 0x46, 0x09, 0xcd, 0x39, 0x24, 0x68, 0x27, 0xa4, 0xaa, 0x33, 0xce,
        0xf8, 0x4d, 0x37, 0x40, 0x4b, 0x68, 0xd7, 0x02, 0x21, 0x00, 0xce, 0x2d, 0xca, 0x56, 0x97,
        0x10, 0x2a, 0x5c, 0xfa, 0x34, 0x2d, 0xfd, 0xa4, 0xe8, 0x0b, 0xee, 0x71, 0x2e, 0x58, 0x7d,
        0xde, 0xca, 0xaa, 0x31, 0x5b, 0x7e, 0x41, 0x4c, 0xcd, 0x8a, 0x2d, 0x4f,
    ];
}

#[cfg(test)]
mod tests {
    use super::*;
    /// S10-3b-2 (3e53b READ-ap26-r2 L): only the hardware flag makes a key hardware-bound; a
    /// software key or a type that could not be read is not.
    #[test]
    fn a_key_that_does_not_ask_every_time_is_weak() {
        assert_eq!(gesture_required(Ok(1)), Ok(()));
        assert_eq!(gesture_required(Ok(0)), Err(HelloError::WeakKey));
        assert_eq!(gesture_required(Ok(2)), Err(HelloError::WeakKey));
        assert_eq!(
            gesture_required(Err(HelloError::Os(0x8009_0029))),
            Err(HelloError::WeakKey)
        );
    }

    /// andywin 12-01: the Passport provider takes only a SID-scoped name; a bare blob, another
    /// shape of SID, or a blob with a slash is refused here before NCrypt sees it.
    #[test]
    fn the_passport_key_name_is_scoped_to_the_user_sid() {
        let sid = "S-1-5-21-3077321972-4061659188-3401260457-1001";
        assert_eq!(
            ngc_key_name(sid, "aibd-pair-00ff").unwrap(),
            format!("{sid}//aibd/pair/aibd-pair-00ff"),
            "reason: ngc_name_shape"
        );
        for bad in ["", "S-1-5//x", "s-1-5-21", "S-1-5-21-1 "] {
            assert_eq!(
                ngc_key_name(bad, "aibd-pair-00ff"),
                Err(HelloError::BadArg("user sid")),
                "reason: ngc_bad_sid {bad:?}"
            );
        }
        for bad in ["", "a/b", "A", &"a".repeat(65)] {
            assert_eq!(
                ngc_key_name(sid, bad),
                Err(HelloError::BadKey),
                "reason: ngc_bad_blob {bad:?}"
            );
        }
        // an unknown code names its step; a cancel stays a cancel
        assert_eq!(
            at_step("create_persisted_key")(HelloError::Os(0x8009_0027)).to_string(),
            "create_persisted_key failed: os error 0x80090027",
            "reason: step_named"
        );
        assert_eq!(
            at_step("finalize_key")(HelloError::Cancel),
            HelloError::Cancel,
            "reason: cancel_kept"
        );
    }

    /// The Windows code (compiled on Windows only) sets the gesture property before the key is
    /// finalized and reads it back in the probe; read from the source so every receipt machine
    /// checks it (3e53b REVIEW-winfirst M1).
    #[test]
    fn the_passport_key_is_made_and_probed_with_the_gesture_required() {
        let src = include_str!("hello_ncrypt.rs");
        let create = src.find("pub fn create(").unwrap_or(usize::MAX);
        let set = src[create.min(src.len())..]
            .find("NCRYPT_PIN_CACHE_IS_GESTURE_REQUIRED_PROPERTY")
            .map(|i| i + create);
        let fin = src[create.min(src.len())..]
            .find("NCryptFinalizeKey(k.0")
            .map(|i| i + create);
        assert!(
            matches!((set, fin), (Some(s), Some(f)) if s < f),
            "reason: gesture_set_before_finalize"
        );
        // 3e53b condition 2: the making window says what it is, set before the key is finalized
        let made = src.find("pub fn create_described(").unwrap_or(usize::MAX);
        let said = src[made.min(src.len())..]
            .find("NCRYPT_USE_CONTEXT_PROPERTY")
            .map(|i| i + made);
        assert!(
            matches!((said, fin), (Some(s), Some(f)) if s < f),
            "reason: create_text_before_finalize"
        );
        assert!(
            src.contains("pub const CREATE_TEXT: &str = \"AIB:建立這台電腦的擁有者鑰匙\";"),
            "reason: create_text_words"
        );
        let probe = src.find("pub fn probe(").unwrap_or(usize::MAX);
        let end = src[probe.min(src.len())..]
            .find("\n}\n")
            .map_or(src.len(), |i| i + probe);
        assert!(
            src[probe.min(src.len())..end].contains("gesture_required("),
            "reason: probe_reads_gesture"
        );
        // 3e53b REVIEW fc543b4b L1: every signature reads it again, before the window
        let sign = src.find("pub fn sign(").unwrap_or(usize::MAX);
        let body = &src[sign.min(src.len())..];
        let read = body.find("gesture_required(");
        let ctx = body.find("NCRYPT_USE_CONTEXT_PROPERTY");
        assert!(
            matches!((read, ctx), (Some(r), Some(c)) if r < c),
            "reason: sign_reads_gesture_first"
        );
    }

    /// RISK-win-hello-once option A: only `NgcCacheType` 1 (Hello on every use) is good; the
    /// default a key gets without it (4, measured on andywin) and an unreadable value are weak.
    #[test]
    fn a_key_whose_cache_type_is_not_every_use_is_weak() {
        assert_eq!(cache_every_use(Ok(1)), Ok(()));
        assert_eq!(cache_every_use(Ok(4)), Err(HelloError::WeakKey));
        assert_eq!(cache_every_use(Ok(0)), Err(HelloError::WeakKey));
        assert_eq!(cache_every_use(Ok(2)), Err(HelloError::WeakKey));
        assert_eq!(
            cache_every_use(Err(HelloError::Os(0x8009_0029))),
            Err(HelloError::WeakKey)
        );
    }

    /// The Windows code (compiled on Windows only) sets `NgcCacheType` before the key is
    /// finalized, reads it back after, and the probe and every signature read it again before
    /// any window; read from the source so every receipt machine checks it.
    #[test]
    fn the_passport_key_is_made_probed_and_used_with_cache_every_use() {
        let src = include_str!("hello_ncrypt.rs");
        let create = src.find("pub fn create(").unwrap_or(usize::MAX);
        let body = &src[create.min(src.len())..];
        let set = body.find("set_u32(&k, ngc.as_ptr(), NGC_CACHE_EVERY_USE)");
        let fin = body.find("NCryptFinalizeKey(k.0");
        let back = body.find("cache_every_use(read_u32(&k, ngc.as_ptr()))");
        assert!(
            matches!((set, fin, back), (Some(s), Some(f), Some(b)) if s < f && f < b),
            "reason: cache_set_before_finalize_read_after"
        );
        let probe = src.find("pub fn probe(").unwrap_or(usize::MAX);
        let end = src[probe.min(src.len())..]
            .find("\n}\n")
            .map_or(src.len(), |i| i + probe);
        let pb = &src[probe.min(src.len())..end];
        let read = pb.find("cache_every_use(");
        let silent = pb.find("NCRYPT_SILENT_FLAG");
        assert!(
            matches!((read, silent), (Some(r), Some(s)) if r < s),
            "reason: probe_reads_cache_type_first"
        );
        let sign = src.find("pub fn sign(").unwrap_or(usize::MAX);
        let sb = &src[sign.min(src.len())..];
        let read = sb.find("cache_every_use(");
        let ctx = sb.find("NCRYPT_USE_CONTEXT_PROPERTY");
        assert!(
            matches!((read, ctx), (Some(r), Some(c)) if r < c),
            "reason: sign_reads_cache_type_first"
        );
    }

    #[test]
    fn only_the_hardware_flag_is_hardware() {
        assert!(impl_is_hardware(Ok(IMPL_HARDWARE_FLAG)));
        assert!(impl_is_hardware(Ok(IMPL_HARDWARE_FLAG | 2)));
        assert!(!impl_is_hardware(Ok(2)), "reason: software_key");
        assert!(!impl_is_hardware(Ok(0)), "reason: no_flags");
        assert!(
            !impl_is_hardware(Err(HelloError::Os(0x8009_0029))),
            "reason: unreadable"
        );
    }

    /// S10-3b-2: an answer in time comes back; a window nobody answers is TimedOut; while it is
    /// still up a new call is StillOpen (never a second window); once it ends, calls work again.
    #[test]
    #[allow(clippy::disallowed_methods)] // the test waits on its own channels, bounded
    fn a_window_still_up_refuses_a_second_and_ends_cleanly() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::time::Duration;
        static OPEN: AtomicBool = AtomicBool::new(false);
        let quick = run_limited(&OPEN, Duration::from_secs(10), || Ok(7));
        assert_eq!(quick, Ok(7), "reason: answered_in_time");
        assert!(!OPEN.load(Ordering::SeqCst));

        let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
        let slow = run_limited(&OPEN, Duration::from_millis(50), move || {
            let _ = release_rx.recv_timeout(Duration::from_secs(30));
            Ok(1)
        });
        assert_eq!(slow, Err(HelloError::TimedOut), "reason: nobody_answered");
        let second = run_limited(&OPEN, Duration::from_secs(10), || Ok(2));
        assert_eq!(
            second,
            Err(HelloError::StillOpen),
            "reason: no_second_window"
        );

        release_tx.send(()).unwrap();
        let mut cleared = false;
        for _ in 0..300 {
            if !OPEN.load(Ordering::SeqCst) {
                cleared = true;
                break;
            }
            let (_tx, rx) = std::sync::mpsc::channel::<()>();
            let _ = rx.recv_timeout(Duration::from_millis(10));
        }
        assert!(cleared, "reason: window_ended_clears");
        assert_eq!(
            run_limited(&OPEN, Duration::from_secs(10), || Ok(3)),
            Ok(3),
            "reason: works_again"
        );
        assert_eq!(
            run_limited(&OPEN, Duration::ZERO, || Ok(4)),
            Err(HelloError::TimedOut),
            "reason: zero_limit"
        );
    }

    /// WH1: cancel and time-out are `cancel`, never a success; unknown codes stay errors.
    #[test]
    fn cancel_and_timeout_are_cancel_and_unknown_codes_are_errors() {
        for c in [
            hr::NTE_USER_CANCELLED,
            hr::WIN32_CANCELLED,
            hr::WIN32_TIMEOUT,
            hr::SCARD_W_CANCELLED_BY_USER,
        ] {
            assert_eq!(classify(c), HelloError::Cancel, "0x{c:08x}");
            assert_eq!(classify(c).code(), "cancel");
        }
        assert_eq!(classify(hr::NTE_DEVICE_NOT_FOUND).code(), "no_biometry");
        assert_eq!(classify(hr::NTE_PROV_DLL_NOT_FOUND).code(), "no_biometry");
        assert_eq!(classify(hr::NTE_BAD_KEYSET).code(), "corrupt");
        assert_eq!(classify(hr::NTE_PERM).code(), "auth_failed");
        assert_eq!(classify(0x8000_4005), HelloError::Os(0x8000_4005));
        assert_eq!(classify(0x8000_4005).code(), "se_error");
    }

    #[test]
    fn only_no_such_key_is_absent() {
        for c in [hr::NTE_BAD_KEYSET, hr::NTE_NO_KEY, hr::NTE_NOT_FOUND] {
            assert!(key_absent(c), "reason: key_absent_named 0x{c:08x}");
        }
        for c in [
            hr::NTE_DEVICE_NOT_READY,
            hr::NTE_PERM,
            hr::NTE_USER_CANCELLED,
            hr::NTE_BAD_PROVIDER,
            0x8009_0005,
            0x8000_4005,
            0,
        ] {
            assert!(!key_absent(c), "reason: key_absent_only_no_key 0x{c:08x}");
        }
    }

    /// B2: only Verified is a yes; cancel, no Hello, retries used up and unknown values refuse.
    #[test]
    fn only_a_verified_gesture_is_a_yes() {
        assert_eq!(consent_outcome(0), Ok(()));
        for r in 1..=3 {
            assert_eq!(consent_outcome(r).unwrap_err().code(), "no_biometry", "{r}");
        }
        assert_eq!(
            consent_outcome(4).unwrap_err().code(),
            "owner_window_still_open"
        );
        assert_eq!(consent_outcome(5).unwrap_err().code(), "auth_failed");
        assert_eq!(consent_outcome(6).unwrap_err().code(), "cancel");
        assert_eq!(consent_outcome(7).unwrap_err().code(), "se_error");
        assert_eq!(consent_outcome(-1).unwrap_err().code(), "se_error");
        assert_eq!(consent_available(0), Ok(()));
        assert_eq!(consent_available(4), Ok(()));
        for a in [1, 2, 3, 5, -1] {
            assert_eq!(
                consent_available(a).unwrap_err().code(),
                "no_biometry",
                "{a}"
            );
        }
    }

    /// WH5: only a key that refuses a silent signature is good.
    #[test]
    fn a_key_that_signs_silently_is_weak() {
        assert_eq!(probe_outcome(hr::NTE_SILENT_CONTEXT), Ok(()));
        assert_eq!(probe_outcome(0), Err(HelloError::WeakKey));
        assert_eq!(
            probe_outcome(hr::NTE_USER_CANCELLED),
            Err(HelloError::KeyProbeFailed)
        );
    }

    /// WH7 (a9136 S83 r1): session 0, no console, another session or an unreadable session
    /// is `unavailable` at once.
    #[test]
    fn only_the_active_console_session_may_ask_for_hello() {
        assert_eq!(session_gate(Some(1), 1), Ok(()));
        for (own, console) in [
            (Some(0), 0),
            (Some(0), 1),
            (Some(1), NO_CONSOLE),
            (Some(2), 1),
            (None, 1),
        ] {
            assert_eq!(
                session_gate(own, console),
                Err(HelloError::Unavailable),
                "{own:?} {console}"
            );
        }
        assert_eq!(HelloError::Unavailable.code(), "unavailable");
    }

    /// Raw `r‖s` ↔ DER, minimal integers both ways; a bad DER is refused.
    #[test]
    fn signatures_go_between_raw_and_der_exactly() {
        let mut raw = [0u8; 64];
        raw[..32].copy_from_slice(&[0x80; 32]); // high bit: a 0 goes in front
        raw[62] = 0x01; // s = 0x0100: leading zeros dropped
        let der = raw_to_der(&raw).unwrap();
        assert_eq!(&der[..4], &[0x30, 4 + 33 + 2, 0x02, 33]);
        assert_eq!(der[4], 0);
        assert_eq!(&der[der.len() - 4..], &[0x02, 2, 0x01, 0x00]);
        assert_eq!(der_to_raw(&der).unwrap(), raw);
        let zero = raw_to_der(&[0u8; 64]).unwrap();
        assert_eq!(zero, vec![0x30, 6, 0x02, 1, 0, 0x02, 1, 0]);
        assert!(raw_to_der(&[1u8; 63]).is_err());
        let mut extra = der.clone();
        extra.push(0);
        assert!(der_to_raw(&extra).is_err(), "bytes left over");
        assert!(
            der_to_raw(&[0x30, 7, 0x02, 2, 0, 1, 0x02, 1, 1]).is_err(),
            "a needless leading zero"
        );
        assert!(der_to_raw(&[0x31, 6, 0x02, 1, 1, 0x02, 1, 1]).is_err());
        // 5d33a ca33269b L1: 02 01 80 is a negative integer, and with 02 02 00 80 it
        // would be a second encoding of one r; only the padded one is DER
        assert!(
            der_to_raw(&[0x30, 6, 0x02, 1, 0x80, 0x02, 1, 1]).is_err(),
            "a negative integer"
        );
        assert!(der_to_raw(&[0x30, 7, 0x02, 2, 0, 0x80, 0x02, 1, 1]).is_ok());
    }

    /// ECCPUBLICBLOB ↔ X9.63; a wrong magic or length is refused.
    #[test]
    fn public_keys_go_between_the_ncrypt_blob_and_x963() {
        let mut public = [7u8; 65];
        public[0] = 0x04;
        let blob = x963_to_ecc_blob(&public).unwrap();
        assert_eq!(&blob[..8], &[0x45, 0x43, 0x53, 0x31, 32, 0, 0, 0]);
        assert_eq!(ecc_blob_to_x963(&blob).unwrap(), public);
        let mut wrong = blob;
        wrong[0] = 0x46;
        assert!(ecc_blob_to_x963(&wrong).is_err());
        assert!(ecc_blob_to_x963(&blob[..71]).is_err());
        public[0] = 0x02;
        assert!(x963_to_ecc_blob(&public).is_err());
    }

    /// The prompt text is NUL-terminated UTF-16; empty or with a NUL is refused.
    #[test]
    fn the_prompt_text_is_whole_utf16_or_refused() {
        assert_eq!(
            reason_wide("確認 ab").unwrap(),
            vec![0x78BA, 0x8A8D, 0x20, 0x61, 0x62, 0]
        );
        assert!(reason_wide("").is_err());
        assert!(reason_wide("a\0b").is_err());
    }
}
