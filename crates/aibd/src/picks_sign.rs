//! The bytes a rating, a forget and a report are signed over, and each item's own key seed
//! (DECISION-github-picks-ebab8-1128 r3; IFACE-picks-server-08de5-1128 r2 §0 §2–§5;
//! 3e53b PRE-READ-ghpicks-ratings-server: one key per item, so the server cannot tie one
//! computer's ratings together).
//!
//! No key is made or used here (that is the Ed25519 part, after its dependency is read): this
//! is what both sides must agree on byte for byte, checked against 08de5's own fixture
//! (FIXTURE-picks-server-08de5-1128 r2).
//!
//! HMAC-SHA256 (RFC 2104) and HKDF-SHA256 (RFC 5869) are written here on `sha2`, with the RFCs'
//! own test vectors, so no crate is added for them (ebab8 16:06).

use base64::Engine;
use sha2::{Digest, Sha256};

/// Every signed text starts with this and the act's name.
pub const PREFIX: &str = "aib-picks/v1/";
/// The HKDF `info` of an item's key is this and the item's id.
pub const ITEM_KEY_INFO: &str = "aib-picks/v1/item-key/";
/// A nonce's size (IFACE r2 §0).
pub const NONCE_BYTES: usize = 16;

/// URL-safe base64 with no padding (a 32-byte key is 43 characters).
pub fn b64u(b: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// HMAC-SHA256 (RFC 2104).
pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    const BLOCK: usize = 64;
    let mut k = [0u8; BLOCK];
    if key.len() > BLOCK {
        k[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut inner = Sha256::new();
    inner.update(k.map(|b| b ^ 0x36));
    inner.update(data);
    let mut outer = Sha256::new();
    outer.update(k.map(|b| b ^ 0x5c));
    outer.update(inner.finalize());
    outer.finalize().into()
}

/// HKDF-SHA256 (RFC 5869): `len` bytes (at most 255 × 32) from `ikm`, `salt` (empty = 32 zero
/// bytes, as the RFC says) and `info`.
pub fn hkdf_sha256(ikm: &[u8], salt: &[u8], info: &[u8], len: usize) -> Vec<u8> {
    let zero = [0u8; 32];
    let prk = hmac_sha256(if salt.is_empty() { &zero } else { salt }, ikm);
    let mut out = Vec::with_capacity(len);
    let mut t: Vec<u8> = Vec::new();
    let mut n: u8 = 1;
    while out.len() < len && n != 0 {
        let mut m = t.clone();
        m.extend_from_slice(info);
        m.push(n);
        t = hmac_sha256(&prk, &m).to_vec();
        out.extend_from_slice(&t);
        n = n.wrapping_add(1);
    }
    out.truncate(len);
    out
}

/// The 32-byte Ed25519 seed of one item's key, from this computer's install secret: a different
/// item gives an unrelated key; the same item always the same one (one vote, changed in place).
pub fn item_seed(secret: &[u8; 32], item: &str) -> [u8; 32] {
    let info = format!("{ITEM_KEY_INFO}{item}");
    let mut s = [0u8; 32];
    s.copy_from_slice(&hkdf_sha256(secret, &[], info.as_bytes(), 32));
    s
}

/// A server item id: `github:` or `gitlab:` and the repo, lower case (c2f0b §7 16:02).
pub fn item_id(source_url: &str, repo: &str) -> Option<String> {
    let host = if source_url.starts_with("https://github.com/") {
        "github"
    } else if source_url.starts_with("https://gitlab.com/") {
        "gitlab"
    } else {
        return None;
    };
    aib_plugin::picks::url_is_repo(source_url, repo)
        .then(|| format!("{host}:{}", repo.to_ascii_lowercase()))
}

fn lines(act: &str, parts: &[&str]) -> Vec<u8> {
    let mut s = format!("{PREFIX}{act}\n");
    for p in parts {
        s.push_str(p);
        s.push('\n');
    }
    s.into_bytes()
}

/// What one rating is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rate<'a> {
    pub item: &'a str,
    pub commit: &'a str,
    pub stars: u8,
    pub text: &'a str,
    pub aib: &'a str,
    pub platform: &'a str,
    /// The item key's public half, [`b64u`].
    pub key: &'a str,
    pub at: i64,
    pub nonce: &'a [u8; NONCE_BYTES],
}

/// The bytes a rating is signed over (IFACE r2 §2; 10 lines, the text by its sha256).
pub fn rate_bytes(r: &Rate) -> Vec<u8> {
    let text_sum = hex(&Sha256::digest(r.text.as_bytes()));
    lines(
        "rate",
        &[
            r.item,
            r.commit,
            &r.stars.to_string(),
            &text_sum,
            r.aib,
            r.platform,
            r.key,
            &r.at.to_string(),
            &b64u(r.nonce),
        ],
    )
}

/// The bytes a forget of one item key is signed over (IFACE r2 §3).
pub fn forget_bytes(key: &str, at: i64, nonce: &[u8; NONCE_BYTES]) -> Vec<u8> {
    lines("forget", &[key, &at.to_string(), &b64u(nonce)])
}

/// The bytes a report is signed over (IFACE r2 §4).
pub fn report_bytes(
    item: &str,
    review: &str,
    reason: &str,
    key: &str,
    at: i64,
    nonce: &[u8; NONCE_BYTES],
) -> Vec<u8> {
    lines(
        "report",
        &[item, review, reason, key, &at.to_string(), &b64u(nonce)],
    )
}

/// The bytes the server signs a summary over (IFACE r2 §5): the prefix line and the payload.
pub fn summary_bytes(payload: &str) -> Vec<u8> {
    let mut b = format!("{PREFIX}summary\n").into_bytes();
    b.extend_from_slice(payload.as_bytes());
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    /// RFC 4231 test case 2 and RFC 5869 test cases 1 and 3: HMAC and HKDF are the standard
    /// ones, not a look-alike.
    #[test]
    fn hmac_and_hkdf_give_the_rfcs_own_answers() {
        assert_eq!(
            hex(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        let long_key = [0xaau8; 131];
        assert_eq!(
            hex(&hmac_sha256(
                &long_key,
                b"Test Using Larger Than Block-Size Key - Hash Key First"
            )),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
        let okm = hkdf_sha256(
            &[0x0b; 22],
            &unhex("000102030405060708090a0b0c"),
            &unhex("f0f1f2f3f4f5f6f7f8f9"),
            42,
        );
        assert_eq!(
            hex(&okm),
            "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865"
        );
        let okm = hkdf_sha256(&[0x0b; 22], &[], &[], 42);
        assert_eq!(
            hex(&okm),
            "8da4e775a563c18f715f802a063c5a31b8a11f5c5ee1879ec3454e5f3c738d2d9d201395faa4b61a96c8"
        );
    }

    /// 3e53b PRE-READ-ghpicks-ratings-server: one computer's keys for two items are unrelated;
    /// the same item gives the same key again.
    #[test]
    fn each_item_has_its_own_key_and_keeps_it() {
        let s = [0x11u8; 32];
        let a = item_seed(&s, "github:owner/repo");
        assert_eq!(a, item_seed(&s, "github:owner/repo"));
        assert_ne!(a, item_seed(&s, "github:owner/other"));
        // two ids of the same length still give two keys (the id itself goes in, not its size)
        assert_ne!(
            item_seed(&s, "github:owner/aaaa"),
            item_seed(&s, "github:owner/bbbb")
        );
        assert_ne!(a, item_seed(&[0x12u8; 32], "github:owner/repo"));
        assert_ne!(a, s, "reason: the_secret_itself_is_the_key");
        assert_eq!(
            item_id("https://github.com/Owner/Repo", "Owner/Repo").as_deref(),
            Some("github:owner/repo")
        );
        assert_eq!(
            item_id("https://gitlab.com/a/b", "a/b").as_deref(),
            Some("gitlab:a/b")
        );
        assert_eq!(item_id("https://github.com/a/b", "a/c"), None);
        assert_eq!(item_id("https://evil.example/a/b", "a/b"), None);
    }

    /// 08de5 FIXTURE-picks-server r2 (b): the bytes a rating is signed over are the server's
    /// byte for byte (an empty text by the empty string's sum; key and nonce unpadded base64).
    #[test]
    fn a_rating_is_signed_over_the_servers_own_bytes() {
        let nonce = [0x22u8; NONCE_BYTES];
        assert_eq!(b64u(&nonce), "IiIiIiIiIiIiIiIiIiIiIg");
        let r = Rate {
            item: "github:owner/repo",
            commit: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            stars: 4,
            text: "",
            aib: "2.0.0-preview.8",
            platform: "mac",
            key: "0EqyMnQrtKs6E2i9RhXk5tAiSrcaAWuvhSCjMsl3hzc",
            at: 1_795_840_000,
            nonce: &nonce,
        };
        let want = "6169622d7069636b732f76312f726174650a6769746875623a6f776e65722f7265706f0a\
616161616161616161616161616161616161616161616161616161616161616161616161616161610a340a\
653362306334343239386663316331343961666266346338393936666239323432376165343165343634\
396239333463613439353939316237383532623835350a322e302e302d707265766965772e380a6d6163\
0a304571794d6e5172744b7336453269395268586b3574416953726361415775766853436a4d736c3368\
7a630a313739353834303030300a496949694969496949694969496949694969496949670a";
        assert_eq!(hex(&rate_bytes(&r)), want);
        assert!(summary_bytes("{}").starts_with(b"aib-picks/v1/summary\n{"));
        assert_eq!(
            forget_bytes("k", 5, &nonce),
            b"aib-picks/v1/forget\nk\n5\nIiIiIiIiIiIiIiIiIiIiIg\n".to_vec()
        );
        assert_eq!(
            report_bytes("github:a/b", "", "spam", "k", 5, &nonce),
            b"aib-picks/v1/report\ngithub:a/b\n\nspam\nk\n5\nIiIiIiIiIiIiIiIiIiIiIg\n".to_vec()
        );
    }
}
