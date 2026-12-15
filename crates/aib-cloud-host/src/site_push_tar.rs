// SPDX-License-Identifier: Apache-2.0
//! The push package as root reads it (PLAN-site-pv19 r26 §3, IFACE-site-push r1 §3): the plain
//! ustar aibd's `site_seat::pack` makes, checked again here before a byte of it reaches a site,
//! because the gate account's stage and the owner's Mac are taken on their word for nothing.
//!
//! - Only regular files (`0`) and folders (`5`), each header's checksum right, sizes in octal,
//!   then the two zero blocks and nothing after them.
//! - Every name is under `<slug>/`: no absolute name, no empty / `.` / `..` part, no control
//!   bytes or `\`, at most [`DEPTH_MAX`] deep; never `.htaccess`, `.user.ini`, `php.ini`,
//!   `wp-config.php` or `*.phar` (aibd's REFUSED_NAMES); no name twice.
//! - At most [`MAX_FILES`] files, [`MAX_BYTES`] together, [`FILE_MAX_BYTES`] a file (aibd's limits,
//!   counted again).
//!
//! Whatever is refused names one word; nothing here touches a disk.

/// aibd `site_seat::PACK_MAX_FILES`.
pub const MAX_FILES: usize = 8000;
/// aibd `site_seat::PACK_MAX_BYTES` (the files' bytes, not the tar's).
pub const MAX_BYTES: u64 = 64 * 1024 * 1024;
/// aibd `site_seat::FILE_MAX_BYTES`.
pub const FILE_MAX_BYTES: u64 = 16 * 1024 * 1024;
/// aibd `site_seat::DEPTH_MAX`.
pub const DEPTH_MAX: usize = 16;
/// aibd `site_seat::SEG_MAX`.
pub const SEG_MAX: usize = 128;
const REFUSED_NAMES: [&str; 4] = [".htaccess", ".user.ini", "php.ini", "wp-config.php"];

/// One entry: its path inside the package and, for a file, where its bytes are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub dir: bool,
    /// `start..start + len` of the tar's bytes (0, 0 for a folder)
    pub start: usize,
    pub len: usize,
}

/// What a package holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    pub entries: Vec<Entry>,
    pub files: usize,
    pub bytes: u64,
}

fn octal(field: &[u8]) -> Option<u64> {
    // digits, then NUL or blanks to the end (what ustar writers put)
    let end = field
        .iter()
        .position(|&b| b == 0 || b == b' ')
        .unwrap_or(field.len());
    if end == 0 || field[end..].iter().any(|&b| b != 0 && b != b' ') {
        return None;
    }
    let digits = &field[..end];
    if !digits.iter().all(|b| (b'0'..=b'7').contains(b)) || digits.len() > 11 {
        return None;
    }
    u64::from_str_radix(std::str::from_utf8(digits).ok()?, 8).ok()
}

fn cstr(field: &[u8]) -> Option<&str> {
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    if field[end..].iter().any(|&b| b != 0) {
        return None;
    }
    std::str::from_utf8(&field[..end]).ok()
}

fn seg_ok(seg: &str) -> bool {
    !seg.is_empty()
        && seg != "."
        && seg != ".."
        && seg.len() <= SEG_MAX
        && !seg
            .bytes()
            .any(|c| c == 0 || c == b'/' || c == b'\\' || c < 0x20 || c == 0x7f)
        && !REFUSED_NAMES.contains(&seg)
        && !seg.to_ascii_lowercase().ends_with(".phar")
}

/// A name's parts under `<slug>/`, or why not.
fn path_ok(path: &str, slug: &str, dir: bool) -> Result<String, &'static str> {
    let p = if dir {
        path.strip_suffix('/').ok_or("push_pkg_bad")?
    } else {
        path
    };
    let mut parts = p.split('/');
    if parts.next() != Some(slug) {
        return Err("push_pkg_bad");
    }
    let rest: Vec<&str> = parts.collect();
    if rest.len() + 1 > DEPTH_MAX || !rest.iter().all(|s| seg_ok(s)) {
        return Err("push_pkg_bad");
    }
    if !dir && rest.is_empty() {
        // a file named just `<slug>` (a mu-plugin's loader is not a push of this kind)
        return Err("push_pkg_bad");
    }
    Ok(p.to_owned())
}

/// Whether [`read`] takes a file of this name, and a ustar header holds it.
pub fn takes(path: &str, slug: &str) -> bool {
    path_ok(path, slug, false).is_ok() && split(path).is_some()
}

/// A name as a header's prefix and name.
fn split(path: &str) -> Option<(&str, &str)> {
    if path.len() <= 100 {
        return Some(("", path));
    }
    path.rmatch_indices('/')
        .map(|(i, _)| (&path[..i], &path[i + 1..]))
        .find(|(prefix, name)| prefix.len() <= 155 && (1..=100).contains(&name.len()))
}

/// A package of these names and bytes, in the order given; a name with a `/` at its end is a
/// folder. The same bytes aibd's `site_seat::pack` makes of them: modes ours, owners and times 0.
/// `None` for a name no header holds.
pub fn write<'a>(items: impl Iterator<Item = (&'a str, &'a [u8])>) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    for (path, body) in items {
        let dir = path.ends_with('/');
        let (prefix, name) = split(path)?;
        let mut h = [0u8; 512];
        h[..name.len()].copy_from_slice(name.as_bytes());
        h[345..345 + prefix.len()].copy_from_slice(prefix.as_bytes());
        let mode = if dir { 0o755 } else { 0o644 };
        for (at, len, v) in [
            (100, 8, mode),
            (108, 8, 0),
            (116, 8, 0),
            (124, 12, body.len()),
            (136, 12, 0),
        ] {
            let digits = format!("{v:0w$o}", w = len - 1);
            h[at..at + len - 1].copy_from_slice(digits.as_bytes());
        }
        h[148..156].copy_from_slice(b"        ");
        h[156] = if dir { b'5' } else { b'0' };
        h[257..263].copy_from_slice(b"ustar\0");
        h[263..265].copy_from_slice(b"00");
        let sum: u64 = h.iter().map(|&b| u64::from(b)).sum();
        h[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        out.extend_from_slice(&h);
        out.extend_from_slice(body);
        out.resize(out.len().div_ceil(512) * 512, 0);
    }
    out.resize(out.len() + 1024, 0);
    Some(out)
}

/// Reads `tar` as a package of `slug`'s folder, or names why it is refused.
pub fn read(tar: &[u8], slug: &str) -> Result<Read, &'static str> {
    const BAD: &str = "push_pkg_bad";
    if !tar.len().is_multiple_of(512) || tar.len() < 1024 {
        return Err(BAD);
    }
    let mut at = 0;
    let mut entries: Vec<Entry> = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    let (mut files, mut bytes) = (0usize, 0u64);
    loop {
        let h = tar.get(at..at + 512).ok_or(BAD)?;
        if h.iter().all(|&b| b == 0) {
            // the end: two zero blocks, and nothing after them but zeros (writers pad to a record)
            let rest = &tar[at..];
            if rest.len() < 1024 || rest.iter().any(|&b| b != 0) {
                return Err(BAD);
            }
            break;
        }
        let want = octal(&h[148..156]).ok_or(BAD)?;
        let sum: u64 = h
            .iter()
            .enumerate()
            .map(|(i, &b)| {
                if (148..156).contains(&i) {
                    32
                } else {
                    u64::from(b)
                }
            })
            .sum();
        if sum != want || &h[257..263] != b"ustar\0" || &h[263..265] != b"00" {
            return Err(BAD);
        }
        let dir = match h[156] {
            b'0' | 0 => false,
            b'5' => true,
            _ => return Err(BAD),
        };
        let name = cstr(&h[..100]).ok_or(BAD)?;
        let prefix = cstr(&h[345..500]).ok_or(BAD)?;
        let full = if prefix.is_empty() {
            name.to_owned()
        } else {
            format!("{prefix}/{name}")
        };
        let size = octal(&h[124..136]).ok_or(BAD)?;
        if dir && size != 0 {
            return Err(BAD);
        }
        let path = path_ok(&full, slug, dir)?;
        if !seen.insert(path.clone()) {
            return Err(BAD);
        }
        let start = at + 512;
        if !dir {
            files += 1;
            bytes += size;
            if size > FILE_MAX_BYTES {
                return Err("push_too_big");
            }
            if files > MAX_FILES || bytes > MAX_BYTES {
                return Err("push_too_big");
            }
        }
        let len = usize::try_from(size).map_err(|_| BAD)?;
        let next = start
            .checked_add(len.div_ceil(512) * 512)
            .filter(|n| *n <= tar.len())
            .ok_or(BAD)?;
        entries.push(Entry {
            path,
            dir,
            start: if dir { 0 } else { start },
            len,
        });
        at = next;
    }
    // every entry's folders are in the package (aibd packs each one): nothing lands in a folder
    // the package did not name
    for e in &entries {
        let mut p = e.path.as_str();
        while let Some((parent, _)) = p.rsplit_once('/') {
            if !seen.contains(parent) {
                return Err(BAD);
            }
            p = parent;
        }
    }
    if !seen.contains(slug) {
        return Err(BAD);
    }
    Ok(Read {
        entries,
        files,
        bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// aibd's header, written the same way (site_seat.rs `header`).
    fn header(out: &mut Vec<u8>, path: &str, size: u64, kind: u8) {
        let p = path.as_bytes();
        let (prefix, name): (&[u8], &[u8]) = if p.len() <= 100 {
            (&[], p)
        } else {
            let cut = (0..p.len())
                .rev()
                .find(|&i| p[i] == b'/' && i <= 155 && p.len() - i - 1 <= 100)
                .unwrap();
            (&p[..cut], &p[cut + 1..])
        };
        let mut h = [0u8; 512];
        h[..name.len()].copy_from_slice(name);
        let oct = |h: &mut [u8; 512], at: usize, len: usize, v: u64| {
            let s = format!("{v:0w$o}", w = len - 1);
            h[at..at + len - 1].copy_from_slice(s.as_bytes());
        };
        oct(&mut h, 100, 8, if kind == b'5' { 0o755 } else { 0o644 });
        oct(&mut h, 108, 8, 0);
        oct(&mut h, 116, 8, 0);
        oct(&mut h, 124, 12, size);
        oct(&mut h, 136, 12, 0);
        h[148..156].copy_from_slice(b"        ");
        h[156] = kind;
        h[257..263].copy_from_slice(b"ustar\0");
        h[263..265].copy_from_slice(b"00");
        h[345..345 + prefix.len()].copy_from_slice(prefix);
        let sum: u64 = h.iter().map(|&b| u64::from(b)).sum();
        h[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        out.extend_from_slice(&h);
    }

    fn tar(items: &[(&str, &[u8], u8)]) -> Vec<u8> {
        let mut t = Vec::new();
        for (p, data, kind) in items {
            header(&mut t, p, data.len() as u64, *kind);
            t.extend_from_slice(data);
            t.resize(t.len().div_ceil(512) * 512, 0);
        }
        t.resize(t.len() + 1024, 0);
        t
    }

    fn good() -> Vec<u8> {
        tar(&[
            ("my-tools/", b"", b'5'),
            ("my-tools/inc/", b"", b'5'),
            ("my-tools/inc/a.php", b"<?php // a", b'0'),
            ("my-tools/my-tools.php", b"<?php /* Plugin Name: x */", b'0'),
        ])
    }

    #[test]
    fn aibds_package_reads_with_its_entries_and_bytes() {
        let t = good();
        let r = read(&t, "my-tools").unwrap_or_else(|e| panic!("reason: pkg_good_refused {e}"));
        assert_eq!((r.files, r.bytes), (2, 10 + 26), "reason: pkg_counts");
        let a = r
            .entries
            .iter()
            .find(|e| e.path == "my-tools/inc/a.php")
            .unwrap();
        assert_eq!(
            &t[a.start..a.start + a.len],
            b"<?php // a",
            "reason: pkg_bytes_at"
        );
        // a long name split into prefix and name reads back whole
        let long = format!("my-tools/{}/f.php", "d".repeat(120));
        let t = tar(&[
            ("my-tools/", b"", b'5'),
            (&format!("my-tools/{}/", "d".repeat(120)), b"", b'5'),
            (&long, b"x", b'0'),
        ]);
        let r = read(&t, "my-tools").unwrap_or_else(|e| panic!("reason: pkg_prefix_refused {e}"));
        assert!(
            r.entries.iter().any(|e| e.path == long),
            "reason: pkg_prefix_name"
        );
    }

    /// r26 §3: links, `..`, absolute names, the refused names, another slug's folder, a file in a
    /// folder the package did not name: each refused, each beside the good package.
    #[test]
    fn what_could_land_outside_the_slug_or_run_as_config_is_refused() {
        assert!(read(&good(), "my-tools").is_ok());
        let one = |p: &str, kind: u8| {
            let mut items: Vec<(&str, &[u8], u8)> = vec![("my-tools/", b"", b'5')];
            items.push((p, b"x", kind));
            read(&tar(&items), "my-tools")
        };
        assert!(one("my-tools/ok.php", b'0').is_ok());
        for (p, kind, why) in [
            ("my-tools/l", b'2', "pkg_symlink"),
            ("my-tools/h", b'1', "pkg_hardlink"),
            ("my-tools/c", b'3', "pkg_device"),
            ("/my-tools/x.php", b'0', "pkg_absolute"),
            ("my-tools/.htaccess", b'0', "pkg_htaccess"),
            ("my-tools/.user.ini", b'0', "pkg_user_ini"),
            ("my-tools/wp-config.php", b'0', "pkg_wp_config"),
            ("my-tools/x.PHAR", b'0', "pkg_phar"),
            ("my-tools/a\\b.php", b'0', "pkg_backslash"),
            ("my-tools/./x.php", b'0', "pkg_dot"),
            ("my-tools//x.php", b'0', "pkg_empty_part"),
            ("my-tools/sub/x.php", b'0', "pkg_unnamed_folder"),
            ("my-tools", b'0', "pkg_slug_as_file"),
        ] {
            assert_eq!(one(p, kind), Err("push_pkg_bad"), "reason: {why}");
        }
        // the same name twice
        let t = tar(&[
            ("my-tools/", b"", b'5'),
            ("my-tools/a", b"1", b'0'),
            ("my-tools/a", b"2", b'0'),
        ]);
        assert_eq!(
            read(&t, "my-tools"),
            Err("push_pkg_bad"),
            "reason: pkg_twice"
        );
        // `..` named as a folder of its own, so only the part check can refuse it
        let t = tar(&[
            ("my-tools/", b"", b'5'),
            ("my-tools/../", b"", b'5'),
            ("my-tools/../x.php", b"x", b'0'),
        ]);
        assert_eq!(
            read(&t, "my-tools"),
            Err("push_pkg_bad"),
            "reason: pkg_dotdot"
        );
        // another slug with its own folder: only the slug check refuses it
        let t = tar(&[
            ("my-tools/", b"", b'5'),
            ("other/", b"", b'5'),
            ("other/x.php", b"x", b'0'),
        ]);
        assert_eq!(
            read(&t, "my-tools"),
            Err("push_pkg_bad"),
            "reason: pkg_other_slug"
        );
        // an empty package (the end blocks only): no slug folder, nothing to push
        let t = tar(&[]);
        assert_eq!(
            read(&t, "my-tools"),
            Err("push_pkg_bad"),
            "reason: pkg_empty"
        );
        // a folder only, without the slug's folder
        let t = tar(&[("my-tools/inc/", b"", b'5')]);
        assert_eq!(
            read(&t, "my-tools"),
            Err("push_pkg_bad"),
            "reason: pkg_no_slug_folder"
        );
        let t = tar(&[("my-tools/", b"", b'5'), ("my-tools/inc/", b"", b'5')]);
        assert!(read(&t, "my-tools").is_ok(), "reason: pkg_folders_only");
        // no folder for the slug itself
        let t = tar(&[("my-tools/a", b"1", b'0')]);
        assert_eq!(
            read(&t, "my-tools"),
            Err("push_pkg_bad"),
            "reason: pkg_no_slug_folder"
        );
        // one part deeper than aibd packs (DEPTH_MAX parts with the slug is the most), beside the most
        let deep = format!("my-tools/{}x.php", "d/".repeat(DEPTH_MAX - 1));
        let most = format!("my-tools/{}y.php", "d/".repeat(DEPTH_MAX - 2));
        let mut items: Vec<(String, Vec<u8>, u8)> = vec![("my-tools/".into(), vec![], b'5')];
        for i in 1..DEPTH_MAX {
            items.push((format!("my-tools/{}", "d/".repeat(i)), vec![], b'5'));
        }
        items.push((most, b"y".to_vec(), b'0'));
        {
            let refs: Vec<(&str, &[u8], u8)> = items
                .iter()
                .map(|(p, d, k)| (p.as_str(), d.as_slice(), *k))
                .collect();
            assert!(
                read(&tar(&refs), "my-tools").is_ok(),
                "reason: pkg_depth_edge"
            );
        }
        items.push((deep, b"x".to_vec(), b'0'));
        let refs: Vec<(&str, &[u8], u8)> = items
            .iter()
            .map(|(p, d, k)| (p.as_str(), d.as_slice(), *k))
            .collect();
        assert_eq!(
            read(&tar(&refs), "my-tools"),
            Err("push_pkg_bad"),
            "reason: pkg_too_deep"
        );
    }

    #[test]
    fn a_broken_or_padded_tar_is_refused() {
        let t = good();
        let mut bad = t.clone();
        bad[101] ^= 1; // the mode changes (read nowhere else), the checksum does not
        assert_eq!(
            read(&bad, "my-tools"),
            Err("push_pkg_bad"),
            "reason: pkg_checksum"
        );
        let mut tail = t.clone();
        tail.extend_from_slice(&[0u8; 511]);
        tail.push(1);
        assert_eq!(
            read(&tail, "my-tools"),
            Err("push_pkg_bad"),
            "reason: pkg_after_end"
        );
        let mut zeros = t.clone();
        zeros.extend_from_slice(&[0u8; 512 * 18]);
        assert!(
            read(&zeros, "my-tools").is_ok(),
            "reason: pkg_record_padding"
        );
        assert_eq!(
            read(&t[..t.len() - 512], "my-tools"),
            Err("push_pkg_bad"),
            "reason: pkg_one_end_block"
        );
        // a size running past the end
        let mut cut = tar(&[("my-tools/", b"", b'5'), ("my-tools/a", &[7u8; 600], b'0')]);
        cut.truncate(512 * 3);
        cut.extend_from_slice(&[0u8; 1024]);
        assert_eq!(
            read(&cut, "my-tools"),
            Err("push_pkg_bad"),
            "reason: pkg_size_past_end"
        );
    }

    #[test]
    fn the_limits_are_aibds_counted_again() {
        let big = vec![b'x'; (FILE_MAX_BYTES + 1) as usize];
        let t = tar(&[("my-tools/", b"", b'5'), ("my-tools/big", &big, b'0')]);
        assert_eq!(
            read(&t, "my-tools"),
            Err("push_too_big"),
            "reason: pkg_file_too_big"
        );
        let edge = vec![b'x'; FILE_MAX_BYTES as usize];
        let t = tar(&[("my-tools/", b"", b'5'), ("my-tools/big", &edge, b'0')]);
        assert!(read(&t, "my-tools").is_ok(), "reason: pkg_file_edge");
        let names: Vec<String> = (0..=MAX_FILES).map(|i| format!("my-tools/f{i}")).collect();
        let mut items: Vec<(&str, &[u8], u8)> = vec![("my-tools/", b"", b'5')];
        items.extend(names.iter().map(|n| (n.as_str(), &b""[..], b'0')));
        assert_eq!(
            read(&tar(&items), "my-tools"),
            Err("push_too_big"),
            "reason: pkg_too_many_files"
        );
        items.pop();
        assert!(
            read(&tar(&items), "my-tools").is_ok(),
            "reason: pkg_files_edge"
        );
        // four full files and one byte more: past the package's bytes, each file within its own
        let full = vec![b'x'; FILE_MAX_BYTES as usize];
        let names: Vec<String> = (0..4).map(|i| format!("my-tools/f{i}")).collect();
        let mut items: Vec<(&str, &[u8], u8)> = vec![("my-tools/", b"", b'5')];
        items.extend(names.iter().map(|n| (n.as_str(), full.as_slice(), b'0')));
        assert!(
            read(&tar(&items), "my-tools").is_ok(),
            "reason: pkg_bytes_edge"
        );
        items.push(("my-tools/one-more", b"x", b'0'));
        assert_eq!(
            read(&tar(&items), "my-tools"),
            Err("push_too_big"),
            "reason: pkg_bytes_over"
        );
    }
}
