//! The signature of a first-party plugin bundle (18992 DESIGN-plugin-sig r0, afb95 REVIEW-plugin-sig
//! r0 d63022d6: no M; L1–L3 here, L4 with the helper in step 4). Step 1 of the plugin boundary
//! (DESIGN-cockpit-rust-plugin r1 §M1 / M5): generic, it names no plugin and no paid feature.
//!
//! - **What is signed**: `manifest.json` (its bytes as read), with `manifest.sig` the raw 64-byte
//!   ed25519 signature over [`DOMAIN`] ‖ manifest (afb95 L1: a signature made for anything else
//!   with the same key is not a plugin's). Checked with `verify_strict`.
//! - **The key**: [`PUBLIC`], a constant of aibd's source; never a file or an environment
//!   variable. The private half is the owner's, used when a release is signed; no seat holds it
//!   and nothing in this repository signs. Until the owner puts the release key in, [`PUBLIC`]
//!   is all zeros, which `verify_strict` never accepts: no bundle loads. No switch, feature or
//!   debug build skips the check; the test key lives under `#[cfg(test)]` only.
//! - **Checked at every load, never cached** ([`load`]): the folder is no link; the manifest and
//!   its signature are read without following a link and verified before the manifest is parsed;
//!   the manifest's id is the one asked for (L2) and known to this aibd, at or above its floor
//!   ([`MIN_PLUGIN`]; an id not there is refused, never read as floor 0: L3, N1); every file in
//!   the folder is listed and every listed file is there, read once into memory and its length
//!   and SHA-256 checked. A link or a special file anywhere is refused.
//! - **The bytes served are the bytes checked** (afb95 M5): [`Loaded`] keeps every file's bytes;
//!   a page is served from them ([`Loaded::file`]), never opened again. A path swapped under the
//!   folder after the walk cannot bring other bytes in: what is kept is what hashed right.
//! - **Limits** (N2): manifest [`MANIFEST_MAX`], one file [`FILE_MAX`], [`FILES_MAX`] files,
//!   [`TOTAL_MAX`] in all, folders [`DEPTH_MAX`] deep (afb95 r0-code N2). A listed file is read
//!   to its listed length and no further: one longer than listed is a changed file (afb95
//!   r0-code N4), the cap itself is the manifest's.
//! - **Installing** (afb95 r0-code N1): a bundle goes in a folder nobody opens in Finder or
//!   Explorer; a `.DS_Store` or `desktop.ini` they leave is a file the manifest does not list,
//!   and the bundle is refused (`plugin_file_unlisted`). The check is not loosened for them.
//! - **Refusals** name a code only ([`Refusal::code`]); nothing of the manifest is said back (N3).
//! - The bundle's aibd range (N1): the plugin API it was built for ([`PLUGIN_API`]), not aibd's
//!   version string (preview.21 named r40–r42 alike).

use ed25519_dalek::{Signature, VerifyingKey};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

/// What a plugin's signature is over, before the manifest (afb95 L1).
pub const DOMAIN: &[u8] = b"aib-plugin-sig/v1\0";
/// The release key's public half. All zeros until the owner puts the release key in: no
/// bundle loads until then.
pub const PUBLIC: [u8; 32] = [0; 32];
/// The plugin API this aibd offers; a bundle names the range it takes (`api: {min, max}`).
pub const PLUGIN_API: u64 = 1;
/// Each plugin id this aibd knows and the lowest version it loads (N1: no going back to an
/// older signed bundle). An id not here is refused (L3). Empty until the first plugin ships.
pub const MIN_PLUGIN: &[(&str, (u64, u64, u64))] = &[];
pub const MANIFEST_MAX: u64 = 1 << 20;
pub const FILE_MAX: u64 = 8 << 20;
pub const FILES_MAX: usize = 512;
/// How many folders deep a bundle's walk goes (afb95 r0-code N2); deeper refuses it.
pub const DEPTH_MAX: usize = 32;
pub const TOTAL_MAX: u64 = 32 << 20;
pub const MANIFEST: &str = "manifest.json";
pub const SIG: &str = "manifest.sig";

/// Why a bundle is not loaded: a fixed code, nothing of the bundle (N3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The folder, the manifest or the signature could not be read safely (a link, missing).
    Unsafe,
    SigBad,
    ManifestBad,
    IdMismatch,
    IdUnknown,
    VersionFloor,
    ApiRange,
    FileUnlisted,
    FileChanged,
    TooBig,
}

impl Refusal {
    pub fn code(self) -> &'static str {
        match self {
            Refusal::Unsafe => "plugin_path_unsafe",
            Refusal::SigBad => "plugin_sig_bad",
            Refusal::ManifestBad => "plugin_manifest_bad",
            Refusal::IdMismatch => "plugin_id_mismatch",
            Refusal::IdUnknown => "plugin_id_unknown",
            Refusal::VersionFloor => "plugin_version_floor",
            Refusal::ApiRange => "plugin_api_range",
            Refusal::FileUnlisted => "plugin_file_unlisted",
            Refusal::FileChanged => "plugin_file_changed",
            Refusal::TooBig => "plugin_too_big",
        }
    }
}

/// The helper a bundle names (started in step 4, checked by its running code hash there).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Helper {
    pub path: String,
    pub cdhash_macos: Option<String>,
}

/// A bundle that verified: its id and version, every file's bytes as checked, its helper.
#[derive(Debug)]
pub struct Loaded {
    pub id: String,
    pub version: (u64, u64, u64),
    pub helper: Option<Helper>,
    files: BTreeMap<String, Vec<u8>>,
}

impl Loaded {
    /// A listed file's bytes, as they were when they were checked.
    pub fn file(&self, path: &str) -> Option<&[u8]> {
        self.files.get(path).map(Vec::as_slice)
    }

    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }
}

/// Load the bundle in `dir` for plugin `id`, checked as the module says, with the release key.
pub fn load(dir: &Path, id: &str) -> Result<Loaded, Refusal> {
    load_with(dir, id, &PUBLIC, MIN_PLUGIN)
}

fn load_with(
    dir: &Path,
    id: &str,
    key: &[u8; 32],
    floors: &[(&str, (u64, u64, u64))],
) -> Result<Loaded, Refusal> {
    let m = std::fs::symlink_metadata(dir).map_err(|_| Refusal::Unsafe)?;
    if is_link(&m) || !m.is_dir() {
        return Err(Refusal::Unsafe);
    }
    let manifest = read_plain(&dir.join(MANIFEST), MANIFEST_MAX)?;
    let sig = read_plain(&dir.join(SIG), 64)?;
    if !verify(key, &manifest, &sig) {
        return Err(Refusal::SigBad);
    }
    let v: Value = serde_json::from_slice(&manifest).map_err(|_| Refusal::ManifestBad)?;
    let man = Manifest::of(&v).ok_or(Refusal::ManifestBad)?;
    if man.id != id {
        return Err(Refusal::IdMismatch);
    }
    let Some((_, floor)) = floors.iter().find(|(k, _)| *k == man.id) else {
        return Err(Refusal::IdUnknown);
    };
    if man.version < *floor {
        return Err(Refusal::VersionFloor);
    }
    if !(man.api.0..=man.api.1).contains(&PLUGIN_API) {
        return Err(Refusal::ApiRange);
    }
    if man.files.len() > FILES_MAX {
        return Err(Refusal::TooBig);
    }
    let listed: BTreeMap<&str, (u64, &str)> = man
        .files
        .iter()
        .map(|(p, l, h)| (p.as_str(), (*l, h.as_str())))
        .collect();
    if listed.len() != man.files.len() {
        return Err(Refusal::ManifestBad);
    }
    let mut found = Vec::new();
    walk(dir, "", 0, &mut found)?;
    for p in &found {
        if !listed.contains_key(p.as_str()) {
            return Err(Refusal::FileUnlisted);
        }
    }
    let mut files = BTreeMap::new();
    let mut total = 0u64;
    for (p, (len, sha)) in &listed {
        if *len > FILE_MAX {
            return Err(Refusal::TooBig);
        }
        total = total.saturating_add(*len);
        if total > TOTAL_MAX {
            return Err(Refusal::TooBig);
        }
        // to its listed length and no further (N4): a longer file is a changed one
        let bytes = read_plain(&dir.join(p), *len).map_err(|_| Refusal::FileChanged)?;
        if bytes.len() as u64 != *len || hex(&Sha256::digest(&bytes)) != *sha {
            return Err(Refusal::FileChanged);
        }
        files.insert((*p).to_owned(), bytes);
    }
    Ok(Loaded {
        id: man.id,
        version: man.version,
        helper: man.helper,
        files,
    })
}

/// [`DOMAIN`] ‖ `manifest` verified strictly with `key` (a key that is no point, all zeros, or
/// of small order verifies nothing).
fn verify(key: &[u8; 32], manifest: &[u8], sig: &[u8]) -> bool {
    let Ok(k) = VerifyingKey::from_bytes(key) else {
        return false;
    };
    let Ok(s) = Signature::from_slice(sig) else {
        return false;
    };
    let mut signed = Vec::with_capacity(DOMAIN.len() + manifest.len());
    signed.extend_from_slice(DOMAIN);
    signed.extend_from_slice(manifest);
    k.verify_strict(&signed, &s).is_ok()
}

struct Manifest {
    id: String,
    version: (u64, u64, u64),
    api: (u64, u64),
    files: Vec<(String, u64, String)>,
    helper: Option<Helper>,
}

impl Manifest {
    /// Strict: only the known keys, each of its type; any other is no manifest.
    fn of(v: &Value) -> Option<Manifest> {
        let o = v.as_object()?;
        let keys = ["schema", "id", "version", "api", "files", "helper"];
        if o.keys().any(|k| !keys.contains(&k.as_str())) {
            return None;
        }
        if o.get("schema")?.as_str()? != "aib-plugin-sig/v1" {
            return None;
        }
        let id = o.get("id")?.as_str()?;
        if id.is_empty()
            || id.len() > 64
            || !id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return None;
        }
        let version = semver(o.get("version")?.as_str()?)?;
        let api = o.get("api")?.as_object()?;
        let api = (api.get("min")?.as_u64()?, api.get("max")?.as_u64()?);
        let mut files = Vec::new();
        for f in o.get("files")?.as_array()? {
            let f = f.as_object()?;
            let path = f.get("path")?.as_str()?;
            let sha = f.get("sha256")?.as_str()?;
            if !path_ok(path)
                || path == MANIFEST
                || path == SIG
                || sha.len() != 64
                || !sha
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            {
                return None;
            }
            files.push((path.to_owned(), f.get("len")?.as_u64()?, sha.to_owned()));
        }
        let helper = match o.get("helper") {
            None | Some(Value::Null) => None,
            Some(h) => {
                let h = h.as_object()?;
                let path = h.get("path")?.as_str()?;
                if !path_ok(path) || !files.iter().any(|(p, _, _)| p == path) {
                    return None;
                }
                let cd = match h.get("cdhash_macos") {
                    None | Some(Value::Null) => None,
                    Some(c) => Some(cdhash_ok(c.as_str()?)?.to_owned()),
                };
                Some(Helper {
                    path: path.to_owned(),
                    cdhash_macos: cd,
                })
            }
        };
        Some(Manifest {
            id: id.to_owned(),
            version,
            api,
            files,
            helper,
        })
    }
}

/// A CDHash as `csops` gives it: 40 lowercase hex digits (afb95 r0-code N3); anything else
/// makes no manifest.
fn cdhash_ok(c: &str) -> Option<&str> {
    (c.len() == 40 && c.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))).then_some(c)
}

/// `a.b.c`, three plain numbers.
fn semver(s: &str) -> Option<(u64, u64, u64)> {
    let mut it = s.split('.');
    let mut n = || -> Option<u64> {
        let p = it.next()?;
        (!p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
            .then(|| p.parse().ok())
            .flatten()
    };
    let v = (n()?, n()?, n()?);
    it.next().is_none().then_some(v)
}

/// A bundle path: relative, `/`-separated, each part a plain name (no `.`, `..`, empty part,
/// `\`, `:` or control character).
pub fn path_ok(p: &str) -> bool {
    !p.is_empty()
        && p.len() <= 255
        && !p.starts_with('/')
        && p.split('/').all(|seg| {
            !seg.is_empty()
                && seg != "."
                && seg != ".."
                && !seg.contains(['\\', ':'])
                && !seg.chars().any(char::is_control)
        })
}

/// Every file under `dir` (relative, `/`), the manifest and its signature at the top left out; a
/// link or a special file anywhere refuses the bundle.
fn walk(dir: &Path, rel: &str, depth: usize, out: &mut Vec<String>) -> Result<(), Refusal> {
    if depth > DEPTH_MAX {
        return Err(Refusal::TooBig);
    }
    for e in std::fs::read_dir(dir).map_err(|_| Refusal::Unsafe)? {
        let e = e.map_err(|_| Refusal::Unsafe)?;
        let name = e.file_name();
        let name = name.to_str().ok_or(Refusal::FileUnlisted)?;
        let p = if rel.is_empty() {
            name.to_owned()
        } else {
            format!("{rel}/{name}")
        };
        let m = std::fs::symlink_metadata(e.path()).map_err(|_| Refusal::Unsafe)?;
        if is_link(&m) {
            return Err(Refusal::Unsafe);
        }
        if m.is_dir() {
            walk(&e.path(), &p, depth + 1, out)?;
        } else if m.is_file() {
            if rel.is_empty() && (p == MANIFEST || p == SIG) {
                continue;
            }
            out.push(p);
            if out.len() > FILES_MAX {
                return Err(Refusal::TooBig);
            }
        } else {
            return Err(Refusal::Unsafe);
        }
    }
    Ok(())
}

/// A link, as the house rule reads one (brain_note `refused_as_link`, 11-26: std's
/// `is_symlink` only; 0x400 alone is a cloud placeholder, not a link). The bytes are hashed
/// either way: what is kept is what the manifest signed.
fn is_link(m: &std::fs::Metadata) -> bool {
    m.file_type().is_symlink()
}

/// A plain file's bytes, opened without following a link (Windows: the reparse point itself,
/// refused), at most `max` bytes (more: [`Refusal::TooBig`]).
fn read_plain(p: &PathBuf, max: u64) -> Result<Vec<u8>, Refusal> {
    let mut o = std::fs::OpenOptions::new();
    o.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.custom_flags(nix::fcntl::OFlag::O_NOFOLLOW.bits());
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        o.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let f = o.open(p).map_err(|_| Refusal::Unsafe)?;
    let m = f.metadata().map_err(|_| Refusal::Unsafe)?;
    if is_link(&m) || !m.is_file() {
        return Err(Refusal::Unsafe);
    }
    let mut bytes = Vec::new();
    f.take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Refusal::Unsafe)?;
    if bytes.len() as u64 > max {
        return Err(Refusal::TooBig);
    }
    Ok(bytes)
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use serde_json::json;

    const SEED: [u8; 32] = [7; 32];
    const FLOORS: &[(&str, (u64, u64, u64))] =
        &[("demo-plug", (1, 2, 0)), ("other-plug", (0, 0, 1))];

    fn key() -> SigningKey {
        SigningKey::from_bytes(&SEED)
    }

    fn public() -> [u8; 32] {
        key().verifying_key().to_bytes()
    }

    /// A bundle of `files` for `id` at `version`, signed over DOMAIN ‖ manifest.
    fn bundle(dir: &Path, id: &str, version: &str, files: &[(&str, &[u8])]) -> Vec<u8> {
        std::fs::create_dir_all(dir).unwrap();
        let list: Vec<Value> = files
            .iter()
            .map(|(p, b)| {
                let f = dir.join(p);
                std::fs::create_dir_all(f.parent().unwrap()).unwrap();
                std::fs::write(&f, b).unwrap();
                json!({"path": p, "len": b.len(), "sha256": hex(&Sha256::digest(b))})
            })
            .collect();
        let man = json!({"schema": "aib-plugin-sig/v1", "id": id, "version": version,
            "api": {"min": 1, "max": 1}, "files": list, "helper": null});
        let bytes = serde_json::to_vec(&man).unwrap();
        std::fs::write(dir.join(MANIFEST), &bytes).unwrap();
        sign(dir, &bytes, true);
        bytes
    }

    fn sign(dir: &Path, manifest: &[u8], with_domain: bool) {
        let mut m = Vec::new();
        if with_domain {
            m.extend_from_slice(DOMAIN);
        }
        m.extend_from_slice(manifest);
        std::fs::write(dir.join(SIG), key().sign(&m).to_bytes()).unwrap();
    }

    fn load_t(dir: &Path, id: &str) -> Result<Loaded, Refusal> {
        load_with(dir, id, &public(), FLOORS)
    }

    #[test]
    fn a_signed_bundle_loads_and_keeps_the_bytes_it_checked() {
        let d = tempfile::tempdir().unwrap();
        let b = d.path().join("demo-plug");
        bundle(
            &b,
            "demo-plug",
            "1.2.0",
            &[("index.html", b"<p>hi</p>"), ("js/a.js", b"1")],
        );
        let l = load_t(&b, "demo-plug").expect("reason: good_bundle_refused");
        assert_eq!(l.version, (1, 2, 0));
        assert_eq!(l.file("js/a.js"), Some(&b"1"[..]));
        // a change on disk after the load is not what is served (afb95 M5)
        std::fs::write(b.join("index.html"), b"<p>other</p>").unwrap();
        assert_eq!(
            l.file("index.html"),
            Some(&b"<p>hi</p>"[..]),
            "reason: served_from_disk"
        );
        // and the next load sees it changed
        assert_eq!(load_t(&b, "demo-plug").unwrap_err(), Refusal::FileChanged);
    }

    /// afb95 L1 / M1: only a signature over DOMAIN ‖ manifest with this key; the release key
    /// as it is now (all zeros) loads nothing.
    #[test]
    fn only_a_plugin_signature_of_the_key_verifies() {
        let d = tempfile::tempdir().unwrap();
        let b = d.path().join("demo-plug");
        let man = bundle(&b, "demo-plug", "1.2.0", &[("index.html", b"x")]);
        assert!(load_t(&b, "demo-plug").is_ok());
        sign(&b, &man, false);
        assert_eq!(
            load_t(&b, "demo-plug").unwrap_err(),
            Refusal::SigBad,
            "reason: no_domain_verified"
        );
        sign(&b, &man, true);
        assert_eq!(
            load_with(&b, "demo-plug", &[9; 32], FLOORS).unwrap_err(),
            Refusal::SigBad,
            "reason: other_key_verified"
        );
        assert_eq!(
            load_with(&b, "demo-plug", &PUBLIC, FLOORS).unwrap_err(),
            Refusal::SigBad,
            "reason: zero_key_verified"
        );
        // the manifest changed by one byte after signing
        let mut bad = man.clone();
        let last = bad.len() - 1;
        bad[last] = b' ';
        std::fs::write(b.join(MANIFEST), &bad).unwrap();
        assert_eq!(load_t(&b, "demo-plug").unwrap_err(), Refusal::SigBad);
    }

    /// afb95 L2 / L3 / N1: the id is the one asked for and one this aibd knows, at its floor.
    #[test]
    fn a_bundle_loads_only_as_its_own_known_id_at_or_above_its_floor() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("other-plug");
        // A's bundle put in B's folder (asked as other-plug)
        bundle(&a, "demo-plug", "1.2.0", &[("index.html", b"x")]);
        assert_eq!(
            load_t(&a, "other-plug").unwrap_err(),
            Refusal::IdMismatch,
            "reason: id_not_bound"
        );
        let u = d.path().join("nobody-plug");
        bundle(&u, "nobody-plug", "9.9.9", &[("index.html", b"x")]);
        assert_eq!(
            load_t(&u, "nobody-plug").unwrap_err(),
            Refusal::IdUnknown,
            "reason: unknown_id_loaded"
        );
        let old = d.path().join("demo-plug");
        bundle(&old, "demo-plug", "1.1.9", &[("index.html", b"x")]);
        assert_eq!(
            load_t(&old, "demo-plug").unwrap_err(),
            Refusal::VersionFloor,
            "reason: old_version_loaded"
        );
        bundle(&old, "demo-plug", "1.10.0", &[("index.html", b"x")]);
        assert!(
            load_t(&old, "demo-plug").is_ok(),
            "reason: newer_version_refused"
        );
    }

    #[test]
    fn a_file_not_listed_a_link_or_a_changed_file_refuses_the_bundle() {
        let d = tempfile::tempdir().unwrap();
        let b = d.path().join("demo-plug");
        bundle(
            &b,
            "demo-plug",
            "1.2.0",
            &[("index.html", b"x"), ("js/a.js", b"1")],
        );
        std::fs::write(b.join("js/extra.js"), b"2").unwrap();
        assert_eq!(
            load_t(&b, "demo-plug").unwrap_err(),
            Refusal::FileUnlisted,
            "reason: extra_file_loaded"
        );
        std::fs::remove_file(b.join("js/extra.js")).unwrap();
        std::fs::write(b.join("js/a.js"), b"9").unwrap();
        assert_eq!(
            load_t(&b, "demo-plug").unwrap_err(),
            Refusal::FileChanged,
            "reason: changed_file_loaded"
        );
        std::fs::write(b.join("js/a.js"), b"1").unwrap();
        assert!(load_t(&b, "demo-plug").is_ok());
        #[cfg(unix)]
        {
            let out = d.path().join("outside.txt");
            std::fs::write(&out, b"x").unwrap();
            std::fs::remove_file(b.join("index.html")).unwrap();
            std::os::unix::fs::symlink(&out, b.join("index.html")).unwrap();
            assert_eq!(
                load_t(&b, "demo-plug").unwrap_err(),
                Refusal::Unsafe,
                "reason: link_followed"
            );
        }
    }

    /// N2: one file, the count and the total are capped.
    #[test]
    fn a_bundle_too_big_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let b = d.path().join("demo-plug");
        let big = vec![b'a'; (FILE_MAX + 1) as usize];
        bundle(&b, "demo-plug", "1.2.0", &[("big.bin", &big)]);
        assert_eq!(
            load_t(&b, "demo-plug").unwrap_err(),
            Refusal::TooBig,
            "reason: big_file_loaded"
        );
        let many = d.path().join("many");
        let names: Vec<String> = (0..=FILES_MAX).map(|i| format!("f{i}")).collect();
        let files: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b"x"[..])).collect();
        bundle(&many, "demo-plug", "1.2.0", &files);
        assert_eq!(
            load_t(&many, "demo-plug").unwrap_err(),
            Refusal::TooBig,
            "reason: many_files_loaded"
        );
        // r0-code N2: folders deeper than DEPTH_MAX (empty ones) refuse it; as deep loads
        let deep = d.path().join("deep");
        bundle(&deep, "demo-plug", "1.2.0", &[("index.html", b"x")]);
        let mut at = deep.clone();
        for _ in 0..DEPTH_MAX {
            at = at.join("d");
        }
        std::fs::create_dir_all(&at).unwrap();
        assert!(
            load_t(&deep, "demo-plug").is_ok(),
            "reason: depth_max_refused"
        );
        std::fs::create_dir(at.join("d")).unwrap();
        assert_eq!(
            load_t(&deep, "demo-plug").unwrap_err(),
            Refusal::TooBig,
            "reason: deep_folders_walked"
        );
        // r0-code N4: a file longer than listed is a changed file, read no further
        let long = d.path().join("long");
        bundle(&long, "demo-plug", "1.2.0", &[("index.html", b"x")]);
        std::fs::write(long.join("index.html"), b"xy").unwrap();
        assert_eq!(
            load_t(&long, "demo-plug").unwrap_err(),
            Refusal::FileChanged,
            "reason: long_file_loaded"
        );
    }

    #[test]
    fn a_manifest_path_or_field_out_of_shape_is_no_manifest() {
        for p in [
            "", "/abs", "a/../b", "./a", "a//b", "a\\b", "c:x", "a/\u{1}",
        ] {
            assert!(!path_ok(p), "reason: path_taken {p:?}");
        }
        assert!(path_ok("js/a.js") && path_ok("index.html"));
        assert_eq!(semver("1.2.3"), Some((1, 2, 3)));
        for v in ["1.2", "1.2.3.4", "1.2.x", "v1.2.3", ""] {
            assert_eq!(semver(v), None, "reason: version_taken {v}");
        }
        let ok = json!({"schema": "aib-plugin-sig/v1", "id": "demo-plug", "version": "1.2.0",
            "api": {"min": 1, "max": 1}, "files": [], "helper": null});
        assert!(Manifest::of(&ok).is_some());
        let mut extra = ok.clone();
        extra["run"] = json!("x");
        assert!(Manifest::of(&extra).is_none(), "reason: unknown_key_taken");
        // r0-code N3: a helper's CDHash is 40 lowercase hex digits
        let helper = |cd: &str| {
            let mut m = ok.clone();
            m["files"] = json!([{"path": "bin/h", "len": 1, "sha256": "0".repeat(64)}]);
            m["helper"] = json!({"path": "bin/h", "cdhash_macos": cd});
            Manifest::of(&m)
        };
        let good = "0123456789abcdef0123456789abcdef01234567";
        assert!(helper(good).is_some(), "reason: good_cdhash_refused");
        for cd in [
            &good[..39],
            &good.to_uppercase()[..],
            "0123456789abcdef0123456789abcdef0123456g",
        ] {
            assert!(helper(cd).is_none(), "reason: cdhash_taken {cd}");
        }
        // N3: a refusal says a code, nothing of the manifest
        assert_eq!(Refusal::ManifestBad.code(), "plugin_manifest_bad");
    }

    /// M1: no key but [`PUBLIC`] outside tests, the signature checked before the manifest is
    /// read, and no switch that skips it.
    #[test]
    fn outside_tests_only_the_release_key_verifies_and_nothing_skips_it() {
        let src = include_str!("plugin_sig.rs");
        let code = src.split("#[cfg(test)]").next().unwrap();
        assert!(code.contains(concat!("load_with(dir, id, &", "PUBLIC, MIN_PLUGIN)")));
        let at = |s: &str| {
            code.find(s)
                .unwrap_or_else(|| panic!("reason: missing {s}"))
        };
        assert!(
            at(concat!("if !verify(key, &", "manifest, &sig) {"))
                < at(concat!("serde_json::from_slice(&", "manifest)")),
            "reason: parsed_before_verified"
        );
        for word in ["env::var", "cfg(debug_assertions)", "AIBD_PLUGIN", "skip"] {
            let hits = code.matches(word).count();
            // "skip" appears in the module doc's "No switch … skips the check" only
            let allowed = usize::from(word == "skip");
            assert!(hits <= allowed, "reason: skip_switch {word}");
        }
    }
}
