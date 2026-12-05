// SPDX-License-Identifier: Apache-2.0
//! The `auth` object of a done record: how the owner was asked this time (3e53b
//! SPEC-consent-auth-field-3e53b-1205). 12-04 23:2x it took coreauthd's log to tell whether a
//! window had been shown at all; the record now says which kind of check, which policy, whether
//! a context was reused, and when the system was asked and answered.
//!
//! Only what is known is written: a key that takes the fingerprint or the login password is
//! `biometry_or_passcode` (macOS does not say which one was given), never `biometry`. No
//! biometric data, context address or token is kept; the window's words only as the first 16
//! hex of their sha256.
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};

/// The record version once `auth` is in it (a record without `auth` stays 1).
pub const RECORD_V: i64 = 2;

/// Which check, under which policy, gives what.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct How {
    /// `se_sign`: a key in the Secure Enclave / Windows Hello signs.
    pub via: &'static str,
    /// The access the key was made with, or `None` when it is not known.
    pub policy: Option<&'static str>,
    /// What the person can have given: `biometry`, `biometry_or_passcode`, `biometry_or_pin`.
    pub method: &'static str,
}

/// A Secure Enclave key whose access is known to be the enrolled fingers only.
pub const SE_BIOMETRY: How = How {
    via: "se_sign",
    policy: Some("biometry_current_set"),
    method: "biometry",
};

/// A Secure Enclave key made to take the fingerprint or the login password.
pub const SE_USER_PRESENCE: How = How {
    via: "se_sign",
    policy: Some("user_presence"),
    method: "biometry_or_passcode",
};

/// A Secure Enclave key whose access is not known here: the wider of the two.
pub const SE_UNKNOWN: How = How {
    via: "se_sign",
    policy: None,
    method: "biometry_or_passcode",
};

/// One ask of the owner, as written into the done record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Auth {
    pub how: How,
    /// When the check was asked for (unix milliseconds).
    pub asked_ms: u64,
    /// When the system answered, yes or no.
    pub answered_ms: u64,
    /// [`sha16`] of the words shown in the window.
    pub prompt_sha16: String,
    /// [`sha16`] of the program that asked (aibd), or `None` when it could not be read.
    pub helper_sha16: Option<String>,
    /// Why there was no yes (cancel, timeout, no key …), `None` for a yes.
    pub error: Option<String>,
}

impl Auth {
    /// The `auth` object. Every ask is a new context with no reuse window (presence_macos makes
    /// a fresh `LAContext` for each signature; Windows keys ask every use).
    pub fn value(&self) -> Value {
        json!({
            "via": self.how.via,
            "policy": self.how.policy,
            "method": self.how.method,
            "fresh_ctx": true,
            "reuse_s": 0,
            "window": Value::Null,
            "asked_ms": self.asked_ms,
            "answered_ms": self.answered_ms,
            "prompt_sha16": self.prompt_sha16,
            "helper_sha16": self.helper_sha16,
            "error": self.error,
        })
    }
}

/// The first 16 hex of the sha256 of `b`.
pub fn sha16(b: &[u8]) -> String {
    let d = Sha256::digest(b);
    d.iter().take(8).map(|x| format!("{x:02x}")).collect()
}

/// Now, unix milliseconds (0 before 1970).
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn auth(how: How, error: Option<&str>) -> Auth {
        Auth {
            how,
            asked_ms: 1_796_400_420_025,
            answered_ms: 1_796_400_421_045,
            prompt_sha16: sha16("窗上的字".as_bytes()),
            helper_sha16: Some(sha16(b"aibd")),
            error: error.map(str::to_owned),
        }
    }

    #[test]
    fn a_key_that_takes_the_password_is_never_written_as_biometry() {
        for how in [SE_USER_PRESENCE, SE_UNKNOWN] {
            let v = auth(how, None).value();
            assert_eq!(
                v["method"], "biometry_or_passcode",
                "reason: not_known_as_finger"
            );
        }
        assert_eq!(auth(SE_BIOMETRY, None).value()["method"], "biometry");
        assert_eq!(auth(SE_UNKNOWN, None).value()["policy"], Value::Null);
    }

    #[test]
    fn the_object_has_every_field_and_both_times() {
        let v = auth(SE_BIOMETRY, Some("cancel")).value();
        let keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        for k in [
            "via",
            "policy",
            "method",
            "fresh_ctx",
            "reuse_s",
            "window",
            "asked_ms",
            "answered_ms",
            "prompt_sha16",
            "helper_sha16",
            "error",
        ] {
            assert!(keys.contains(&k), "reason: field_missing {k}");
        }
        assert_eq!(v["asked_ms"], 1_796_400_420_025_u64);
        assert_eq!(v["answered_ms"], 1_796_400_421_045_u64);
        assert_eq!(v["error"], "cancel");
        assert_eq!(v["fresh_ctx"], true);
        assert_eq!(v["reuse_s"], 0);
    }

    #[test]
    fn sha16_is_sixteen_hex_of_sha256() {
        // sha256("abc") = ba7816bf8f01cfea…
        assert_eq!(sha16(b"abc"), "ba7816bf8f01cfea");
        assert!(now_ms() > 1_700_000_000_000);
    }
}
