// SPDX-License-Identifier: Apache-2.0
//! Where the site-op worker's own words go (pv15; ebab8 12-03 13:43, 3e53b / c2f0b L on
//! d94da20ad8): the gate starts the worker with stdin, stdout and stderr all `/dev/null`
//! ([`crate::site_operation_dispatch::HostWorker`]), so a reason the worker printed (the
//! archive's missing suspension page, go-live's refusals, `ENTRY LEFT`, a panic) reached no
//! one. The worker now opens `results/<op>.err` itself and sends its stderr there.
//!
//! - Made only in a results folder that is a real folder of root that no one else can write
//!   (no group or other write), new, root's, 0600, never through a link. Otherwise nothing is
//!   made and the worker goes on as before: the operation matters more than its note.
//! - At the end the file is cut to [`ERR_MAX`] bytes and masked ([`mask`]: addresses and
//!   domain names), then put back in place; an empty one is removed.
//! - Nothing reads the results folder as a list: every reader joins one operation id
//!   (`site-op-status`, `state_of`, `stop_code`, the busy check reads the gate's `ops/`), and
//!   `<op>.err` is never an operation id ([`crate::site_operation_dispatch::op_id_ok`]).

use std::io::Read;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

/// At most this much of the worker's stderr is kept.
pub const ERR_MAX: u64 = 8 * 1024;

/// What a cut file ends with.
pub const CUT_NOTE: &str = "\n[cut at 8 KiB]\n";

fn err_name(op: &str) -> String {
    format!("{op}.err")
}

/// The results folder is root's own: a real folder (not a link), owned by `root_uid`, with
/// no group or other write.
fn folder_ok(results: &Path, root_uid: u32) -> bool {
    std::fs::symlink_metadata(results)
        .is_ok_and(|m| m.file_type().is_dir() && m.uid() == root_uid && m.mode() & 0o022 == 0)
}

/// `<results>/<op>.err` made new for this run, or `None`: not an operation id, a folder that
/// is not root's own ([`folder_ok`]), or a file already there (a second run of the same id).
pub fn open(results: &Path, op: &str, root_uid: u32) -> Option<std::fs::File> {
    if !crate::site_operation_dispatch::op_id_ok(op) || !folder_ok(results, root_uid) {
        return None;
    }
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(nix::libc::O_NOFOLLOW)
        .open(results.join(err_name(op)))
        .ok()
}

/// Cut, masked and put back in place ([`crate::site_operation_worker::replace`], 0600); an
/// empty one removed. Read without following a link.
pub fn finish(results: &Path, op: &str) {
    let path: PathBuf = results.join(err_name(op));
    let Ok(f) = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(nix::libc::O_NOFOLLOW)
        .open(&path)
    else {
        return;
    };
    let mut bytes = Vec::new();
    if f.take(ERR_MAX + 1).read_to_end(&mut bytes).is_err() {
        return;
    }
    let cut = bytes.len() as u64 > ERR_MAX;
    bytes.truncate(usize::try_from(ERR_MAX).unwrap_or(usize::MAX));
    let mut text = mask(&String::from_utf8_lossy(&bytes));
    if text.trim().is_empty() {
        let _ = std::fs::remove_file(&path);
        return;
    }
    if cut {
        text.push_str(CUT_NOTE);
    }
    let _ = crate::site_operation_worker::replace(results, &err_name(op), &text, 0o600);
}

/// A word that is an IPv4 address (`a.b.c.d`, each 0–255).
fn is_v4(w: &str) -> bool {
    let parts: Vec<&str> = w.split('.').collect();
    parts.len() == 4
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.len() <= 3 && p.parse::<u8>().is_ok())
}

/// A word that looks like an IPv6 address: hex digits and at least two colons, nothing else
/// (a dotted tail allowed), and `::`, seven colons or a letter `a`–`f` in it — so a time of
/// day (`13:42:51`) is not one (c2f0b N1).
fn is_v6(w: &str) -> bool {
    let colons = w.matches(':').count();
    colons >= 2
        && w.bytes().any(|b| b.is_ascii_hexdigit())
        && w.bytes()
            .all(|b| b.is_ascii_hexdigit() || b == b':' || b == b'.')
        && (w.contains("::") || colons >= 7 || w.bytes().any(|b| b.is_ascii_alphabetic()))
}

/// A word that is a domain name: two labels or more of letters, digits and `-`, the last all
/// letters (two or more).
fn is_domain(w: &str) -> bool {
    let labels: Vec<&str> = w.split('.').collect();
    labels.len() >= 2
        && labels
            .iter()
            .all(|l| !l.is_empty() && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
        && labels
            .last()
            .is_some_and(|t| t.len() >= 2 && t.bytes().all(|b| b.is_ascii_alphabetic()))
}

/// The host part of a word masked: an IPv4 address becomes `x.x.x.x`, an IPv6 one `x:x::x`, a
/// domain name `<name>`; one with colons that is not IPv6 (`name:443`, `name:443:10.0.0.1`)
/// is masked piece by piece. `None`: nothing in it to mask.
fn mask_host(h: &str) -> Option<String> {
    if h.is_empty() {
        return None;
    }
    if is_v4(h) {
        return Some("x.x.x.x".to_owned());
    }
    if is_v6(h) {
        return Some("x:x::x".to_owned());
    }
    if is_domain(&h.to_ascii_lowercase()) {
        return Some("<name>".to_owned());
    }
    if h.contains(':') {
        let joined = h
            .split(':')
            .map(|p| mask_host(p).unwrap_or_else(|| p.to_owned()))
            .collect::<Vec<_>>()
            .join(":");
        return (joined != h).then_some(joined);
    }
    None
}

/// One word (its trailing `. : ,` already off) masked (3e53b / c2f0b L1): a `scheme://` is
/// kept, then what comes before the first `/` is the host part ([`mask_host`]) and the rest a
/// path, kept — so `https://<name>/wp-json/`, `x.x.x.x/24` and `x:x::x/64`, while a path that
/// starts with `/` (`/srv/errors/suspended.html`) has no host part and stays whole; a site
/// code or an operation id stays.
fn mask_word(core: &str) -> Option<String> {
    let (scheme, rest) = match core.find("://") {
        Some(i) => core.split_at(i + 3),
        None => ("", core),
    };
    let (host, path) = match rest.find('/') {
        Some(i) => rest.split_at(i),
        None => (rest, ""),
    };
    let masked = mask_host(host)?;
    Some(format!("{scheme}{masked}{path}"))
}

/// `text` with every address and domain name masked; words are cut at blanks and at
/// `" ' ( ) , ; < > [ ] { } = @` so a name inside quotes, after `=` or after `user@` is found
/// too.
pub fn mask(text: &str) -> String {
    const CUTS: &[char] = &[
        '"', '\'', '(', ')', ',', ';', '<', '>', '[', ']', '{', '}', '=', '@',
    ];
    let mut out = String::with_capacity(text.len());
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        if !word.is_empty() {
            let core = word.trim_end_matches(['.', ':', ',']);
            match mask_word(core) {
                Some(m) => {
                    out.push_str(&m);
                    out.push_str(&word[core.len()..]);
                }
                None => out.push_str(word),
            }
            word.clear();
        }
    };
    for c in text.chars() {
        if c.is_whitespace() || CUTS.contains(&c) {
            flush(&mut word, &mut out);
            out.push(c);
        } else {
            word.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    const OP: &str = "20261203T050000Z-0123abcd";

    struct Dir(PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn dir(tag: &str) -> Dir {
        let d = std::env::temp_dir().join(format!("worker-err-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o755)).unwrap();
        Dir(d)
    }

    /// The uid this test runs as: the owner of a file it just made (lin runs as a uid with
    /// no name, so no name is looked up).
    fn me() -> u32 {
        let p = std::env::temp_dir().join(format!("worker-err-me-{}", std::process::id()));
        std::fs::write(&p, "").unwrap();
        let u = std::fs::metadata(&p).unwrap().uid();
        let _ = std::fs::remove_file(&p);
        u
    }

    #[test]
    fn the_err_file_is_made_new_root_only_and_only_in_roots_own_folder() {
        let d = dir("open");
        let f = open(&d.0, OP, me()).expect("reason: err_made");
        drop(f);
        let m = std::fs::symlink_metadata(d.0.join(format!("{OP}.err"))).unwrap();
        assert!(m.file_type().is_file(), "reason: err_plain_file");
        assert_eq!(m.mode() & 0o777, 0o600, "reason: err_mode_0600");
        // a second run of the same id makes nothing (the file is there)
        assert!(open(&d.0, OP, me()).is_none(), "reason: err_not_made_twice");
        // not an operation id
        assert!(
            open(&d.0, "not-an-op", me()).is_none(),
            "reason: err_op_id_only"
        );
        // a folder of someone else
        let other = dir("other");
        assert!(
            open(&other.0, OP, me().wrapping_add(1)).is_none(),
            "reason: err_folder_owner"
        );
        // a folder others can write
        for wide in [0o775, 0o757] {
            std::fs::set_permissions(&other.0, std::fs::Permissions::from_mode(wide)).unwrap();
            assert!(
                open(&other.0, OP, me()).is_none(),
                "reason: err_folder_writable {wide:o}"
            );
        }
        // the folder named through a link
        let link = std::env::temp_dir().join(format!("worker-err-link-{}", std::process::id()));
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(&d.0, &link).unwrap();
        let op2 = "20261203T050001Z-0123abcd";
        let through = open(&link, op2, me());
        let _ = std::fs::remove_file(&link);
        assert!(through.is_none(), "reason: err_folder_link");
        // a link already where the file goes is never followed
        let target = d.0.join("elsewhere");
        let op3 = "20261203T050002Z-0123abcd";
        std::os::unix::fs::symlink(&target, d.0.join(format!("{op3}.err"))).unwrap();
        assert!(open(&d.0, op3, me()).is_none(), "reason: err_no_follow");
        assert!(!target.exists(), "reason: err_link_target_untouched");
    }

    #[test]
    fn the_err_file_is_cut_masked_and_an_empty_one_removed() {
        let d = dir("finish");
        let p = d.0.join(format!("{OP}.err"));
        std::fs::write(
            &p,
            "archive s-aaaaaa: platform_not_shielded: suspension page not ready: \"pct\" exited 1: \
             test failed for /srv/errors/suspended.html\ngo-live s-aaaaaa: health_failed: shop.example.test \
             203.0.113.7 2001:db8::7 op 20261203T050000Z-0123abcd\n",
        )
        .unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600)).unwrap();
        finish(&d.0, OP);
        let t = std::fs::read_to_string(&p).unwrap();
        assert!(
            t.contains("/srv/errors/suspended.html") && t.contains("s-aaaaaa"),
            "reason: err_keeps_paths_and_codes {t}"
        );
        assert!(
            !t.contains("shop.example.test")
                && !t.contains("203.0.113.7")
                && !t.contains("2001:db8"),
            "reason: err_masks_names_and_addresses {t}"
        );
        assert!(
            t.contains("health_failed: <name> x.x.x.x x:x::x op 20261203T050000Z-0123abcd"),
            "reason: err_mask_shape {t}"
        );
        assert_eq!(
            std::fs::metadata(&p).unwrap().mode() & 0o777,
            0o600,
            "reason: err_stays_0600"
        );
        // longer than the cap: cut, and says so
        std::fs::write(&p, "a ".repeat(10_000)).unwrap();
        finish(&d.0, OP);
        let t = std::fs::read_to_string(&p).unwrap();
        assert_eq!(
            t.len() as u64,
            ERR_MAX + CUT_NOTE.len() as u64,
            "reason: err_cut_to_max"
        );
        assert!(t.ends_with(CUT_NOTE), "reason: err_cut_said");
        // nothing said: no file left
        std::fs::write(&p, "\n").unwrap();
        finish(&d.0, OP);
        assert!(!p.exists(), "reason: err_empty_removed");
    }

    #[test]
    fn masking_takes_addresses_and_names_and_leaves_the_rest() {
        assert_eq!(
            mask("to=shop.example.test, from 'a.b.co': 10.0.0.1:443"),
            "to=<name>, from '<name>': x.x.x.x:443",
            "reason: mask_names_in_quotes_and_after_equals"
        );
        assert_eq!(
            mask("ip 192.0.2.10."),
            "ip x.x.x.x.",
            "reason: mask_v4_tail_kept"
        );
        assert_eq!(
            mask("Caddyfile.bak-1796274730 vm-115-disk-0 s-hxmmjb 0.5s /srv/errors/suspended.html"),
            "Caddyfile.bak-1796274730 vm-115-disk-0 s-hxmmjb 0.5s /srv/errors/suspended.html",
            "reason: mask_leaves_non_names"
        );
        // (3e53b / c2f0b L1) a URL's host, a range's address, a user's domain
        assert_eq!(
            mask("GET https://shop.example.test/wp-json/ http://203.0.113.7:8080/x"),
            "GET https://<name>/wp-json/ http://x.x.x.x:8080/x",
            "reason: mask_url_host"
        );
        assert_eq!(
            mask("allow 203.0.113.0/24 and 2001:db8::/64"),
            "allow x.x.x.x/24 and x:x::x/64",
            "reason: mask_cidr"
        );
        assert_eq!(
            mask("ssh root@shop.example.test resolve shop.example.test:443:127.0.0.1"),
            "ssh root@<name> resolve <name>:443:x.x.x.x",
            "reason: mask_user_and_resolve"
        );
        // (c2f0b N1) a time of day is not an address
        assert_eq!(
            mask("at 13:42:51 and 05:00:00"),
            "at 13:42:51 and 05:00:00",
            "reason: mask_time_kept"
        );
    }
}
