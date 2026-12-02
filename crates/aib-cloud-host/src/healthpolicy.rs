// SPDX-License-Identifier: Apache-2.0
//! The entry's health exception (ebab8 13:14 乙, 13:24): which name the health block may carry
//! and which reader addresses get through to it. A root file on the host, never in this repo,
//! read by the same rule as the gate's tables (3e53b, f163c 13:14): the folder above, the
//! folder and the file root's, nobody else may write them, the name not followed when it is a
//! link, the file read the one checked, at most [`MAX_BYTES`]. Anything else, and there is no
//! policy: then no block is the exception, and the shield refuses the health block as an
//! unmarked site.

use std::os::unix::fs::MetadataExt;
use std::path::Path;

use aib_cloud::shield::{health_policy, HealthPolicy, HEALTH_DIR};

/// Where the host keeps it.
pub const POLICY: &str = "/etc/ez2/entry-health.policy";

/// Larger than this: no policy.
pub const MAX_BYTES: u64 = 4096;

/// The platform's zones, one root file each (the ones site creation reads).
pub const ZONES: &str = "/etc/ez2/site-create-zones";

/// The host's policy, root's ([`POLICY`]), whose name is outside every platform zone
/// ([`ZONES`]); `None` when either cannot be read or the name is a platform name.
pub fn host() -> Option<HealthPolicy> {
    let p = read(Path::new(POLICY), 0)?;
    let zones = host_zones()?;
    outside_zones(&p.name, &zones).then_some(p)
}

/// The zones in [`ZONES`], each read as the host reads its root policies; `None` when the
/// folder or any file in it cannot be read that way.
fn host_zones() -> Option<Vec<String>> {
    use aib_cloud_host::site_operation_proof::{parse_create_zone, read_host_policy};
    let mut out = Vec::new();
    for e in std::fs::read_dir(ZONES).ok()?.flatten() {
        let name = e.file_name();
        if name.to_str()?.starts_with('.') {
            continue;
        }
        let t = read_host_policy(&e.path(), 0, 254)?;
        out.push(parse_create_zone(&t)?.to_owned());
    }
    Some(out)
}

/// (ebab8 12:52 二, f163c 1627ea29f3 M1, 3e53b 13:50 一) the health name is no platform name:
/// not a zone itself and not under one, so a site's name can never be made the exception.
/// No zones read is no answer (3e53b 132a85d989 L1: an empty folder would let every name
/// through), so it is refused.
pub fn outside_zones(name: &str, zones: &[String]) -> bool {
    !zones.is_empty()
        && !zones
            .iter()
            .any(|z| name == z || name.ends_with(&format!(".{z}")))
}

/// The policy at `path` when it, its folder and the folder above are `owner_uid`'s and
/// written by nobody else, `path` is a plain file (not a link) of at most [`MAX_BYTES`], and
/// its text is a policy ([`health_policy`]); `None` for anything else.
pub fn read(path: &Path, owner_uid: u32) -> Option<HealthPolicy> {
    let kept = |m: &std::fs::Metadata, want_dir: bool| {
        let kind_ok = if want_dir {
            m.file_type().is_dir()
        } else {
            m.file_type().is_file()
        };
        kind_ok && m.uid() == owner_uid && m.mode() & 0o022 == 0
    };
    let safe_dir = |p: &Path| std::fs::symlink_metadata(p).is_ok_and(|m| kept(&m, true));
    let dir = path.parent()?;
    if !dir.parent().is_some_and(safe_dir) || !safe_dir(dir) {
        return None;
    }
    let before = std::fs::symlink_metadata(path).ok()?;
    if !kept(&before, false) || before.len() > MAX_BYTES {
        return None;
    }
    let f = std::fs::File::open(path).ok()?;
    let now = f.metadata().ok()?;
    if now.dev() != before.dev() || now.ino() != before.ino() {
        return None;
    }
    let mut text = String::new();
    std::io::Read::read_to_string(&mut std::io::Read::take(f, MAX_BYTES + 1), &mut text).ok()?;
    if text.len() as u64 > MAX_BYTES {
        return None;
    }
    health_policy(&text)
}

/// The arguments (inside the entry) that list [`HEALTH_DIR`] for [`dir_findings`]: the folder
/// itself, then what is directly in it, each as `<type> <uid> <mode> <name>`.
pub fn dir_listing_args() -> [&'static str; 6] {
    [
        "find",
        HEALTH_DIR,
        "-maxdepth",
        "1",
        "-printf",
        "%y %u %m %f\\n",
    ]
}

/// A health file's name: `ez2-health-`, 24 lower-case hex digits, then `.json` (c2f0b's
/// read-only sheet r2, ebab8 14:07: the one file the host's writer keeps there).
fn health_file_name(n: &str) -> bool {
    n.strip_prefix("ez2-health-")
        .and_then(|r| r.strip_suffix(".json"))
        .is_some_and(|c| c.len() == 24 && c.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
}

/// Who may own the health folder: root, or caddy (the entry held it `caddy:caddy 755` on
/// 12-02, c2f0b r2). caddy is the process that answers on that listener; taken, it already
/// answers anything to anyone, so its writing the folder opens no new way (6770f 14:1x 甲).
/// Read by name (`%u`), not by a number that differs between containers.
const DIR_OWNERS: [&str; 2] = ["root", "caddy"];

/// What the health folder may not be (f163c 13:02, 3e53b 13:03, ebab8 13:14 乙 / 14:07): the
/// folder [`DIR_OWNERS`]' and written by nobody else; in it exactly one entry, a plain file
/// (no link, no folder) root's and written by nobody else, named [`health_file_name`].
/// `listing` is [`dir_listing_args`]' output; anything not read that way is a finding.
/// Empty = as it may be.
pub fn dir_findings(listing: &str) -> Vec<String> {
    let rows: Vec<Vec<&str>> = listing
        .lines()
        .filter(|l| !l.is_empty())
        .map(|l| l.splitn(4, ' ').collect())
        .collect();
    let Some((first, rest)) = rows.split_first() else {
        return vec!["health_dir unreadable".to_owned()];
    };
    let mode_ok = |m: &str| u32::from_str_radix(m, 8).is_ok_and(|v| v & 0o022 == 0);
    let mut out = Vec::new();
    let health = HEALTH_DIR.rsplit('/').next().unwrap_or("");
    match first.as_slice() {
        ["d", owner, m, n] if *n == health && DIR_OWNERS.contains(owner) => {
            if !mode_ok(m) {
                out.push("health_dir writable".to_owned());
            }
        }
        ["d", _, _, n] if *n == health => out.push("health_dir owner".to_owned()),
        _ => return vec!["health_dir unreadable".to_owned()],
    }
    if rest.len() != 1 {
        out.push(format!("health_dir entries {}", rest.len()));
    }
    for r in rest {
        match r.as_slice() {
            ["f", owner, m, n] => {
                if !health_file_name(n) {
                    out.push("health_dir entry_name".to_owned());
                }
                if *owner != "root" {
                    out.push("health_dir entry_not_root".to_owned());
                }
                if !mode_ok(m) {
                    out.push("health_dir entry_writable".to_owned());
                }
            }
            ["l", ..] => out.push("health_dir entry_link".to_owned()),
            [_, _, _, _] => out.push("health_dir entry_not_file".to_owned()),
            _ => out.push("health_dir unreadable".to_owned()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    const GOOD: &str = "name health.example.org\nsource 203.0.113.7/32\n";

    /// `<tmp>/<name>/etc/ez2/entry-health.policy` with `text`, every level 0755 / 0644.
    fn place(name: &str, text: &str) -> (PathBuf, u32) {
        let top = std::env::temp_dir().join(format!("aib-hp-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&top);
        let dir = top.join("etc").join("ez2");
        std::fs::create_dir_all(&dir).unwrap();
        for d in [&top, &top.join("etc"), &dir] {
            std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let f = dir.join("entry-health.policy");
        std::fs::write(&f, text).unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o644)).unwrap();
        let uid = std::fs::metadata(&f).unwrap().uid();
        (f, uid)
    }

    #[test]
    fn the_policy_file_is_read_only_the_trusted_way() {
        let (f, uid) = place("ok", GOOD);
        assert_eq!(
            read(&f, uid).map(|p| p.sources),
            Some(vec!["203.0.113.7/32".to_owned()]),
            "reason: hp_read"
        );
        assert_eq!(read(&f, uid + 1), None, "reason: hp_other_owner");
        let chmod = |p: &Path, m: u32| {
            std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).unwrap()
        };
        chmod(&f, 0o664);
        assert_eq!(read(&f, uid), None, "reason: hp_file_group_writable");
        chmod(&f, 0o646);
        assert_eq!(read(&f, uid), None, "reason: hp_file_other_writable");
        chmod(&f, 0o644);
        let dir = f.parent().unwrap().to_owned();
        chmod(&dir, 0o775);
        assert_eq!(read(&f, uid), None, "reason: hp_dir_writable");
        chmod(&dir, 0o755);
        let above = dir.parent().unwrap().to_owned();
        chmod(&above, 0o777);
        assert_eq!(read(&f, uid), None, "reason: hp_above_writable");
        chmod(&above, 0o755);
        assert!(read(&f, uid).is_some(), "the file reads again");
        // a link in the file's place, to a file that would read
        let (real, _) = place("real", GOOD);
        let (l, _) = place("link", GOOD);
        std::fs::remove_file(&l).unwrap();
        std::os::unix::fs::symlink(&real, &l).unwrap();
        assert_eq!(read(&l, uid), None, "reason: hp_link");
        // too large, even when what it says would read
        let (big, _) = place("big", &format!("{GOOD}{}", "#\n".repeat(3000)));
        assert_eq!(read(&big, uid), None, "reason: hp_too_large");
        // not a policy
        let (bad, _) = place("bad", "name health.example.org\nsource 10.0.0.1/32\n");
        assert_eq!(read(&bad, uid), None, "reason: hp_text_refused");
        assert_eq!(
            read(Path::new("/nonexistent/x/entry-health.policy"), uid),
            None,
            "reason: hp_missing"
        );
    }

    #[test]
    fn the_health_name_is_no_platform_name() {
        let zones = vec!["site.example.test".to_owned(), "pm.example.test".to_owned()];
        assert!(
            outside_zones("health.example.org", &zones),
            "reason: hz_outside"
        );
        for n in [
            "site.example.test",
            "a.site.example.test",
            "x.y.pm.example.test",
        ] {
            assert!(!outside_zones(n, &zones), "reason: hz_platform_name {n}");
        }
        assert!(
            outside_zones("notsite.example.test", &zones),
            "reason: hz_label_boundary"
        );
        assert!(
            !outside_zones("health.example.org", &[]),
            "reason: hz_no_zones_refused"
        );
    }

    #[test]
    fn the_health_folder_holds_one_root_file_of_the_right_name() {
        let good = "d caddy 755 health\nf root 644 ez2-health-5f3a9c0e1b2d4f6a8c7e9b10.json\n";
        assert_eq!(dir_findings(good), Vec::<String>::new(), "reason: hd_ok");
        let root_dir = "d root 755 health\nf root 644 ez2-health-5f3a9c0e1b2d4f6a8c7e9b10.json\n";
        assert_eq!(
            dir_findings(root_dir),
            Vec::<String>::new(),
            "reason: hd_ok_root_dir"
        );
        for name in [
            "ez2-health-s-abc123.json",
            "ez2-health-5f3a9c0e1b2d4f6a8c7e9b1.json",
            "ez2-health-5f3a9c0e1b2d4f6a8c7e9b100.json",
            "ez2-health-5f3a9c0e1b2d4f6a8c7e9b1g.json",
            "ez2-health-5f3a9c0e1b2d4f6a8c7e9b10",
            "ez2-health-5f3a9c0e1b2d4f6a8c7e9b10.json.bak",
        ] {
            assert!(!health_file_name(name), "reason: hd_name_refused {name}");
        }
        for (why, listing, want) in [
            ("empty", "", "health_dir unreadable"),
            ("other_dir", "d root 755 srv\n", "health_dir unreadable"),
            ("dir_other_owner", "d www-data 755 health\nf root 644 ez2-health-5f3a9c0e1b2d4f6a8c7e9b10.json\n", "health_dir owner"),
            ("dir_writable", "d caddy 775 health\nf root 644 ez2-health-5f3a9c0e1b2d4f6a8c7e9b10.json\n", "health_dir writable"),
            ("none", "d caddy 755 health\n", "health_dir entries 0"),
            ("two", "d caddy 755 health\nf root 644 ez2-health-5f3a9c0e1b2d4f6a8c7e9b10.json\nf root 644 ez2-health-0a1b2c3d4e5f60718293a4b5.json\n", "health_dir entries 2"),
            ("name", "d caddy 755 health\nf root 644 secrets.json\n", "health_dir entry_name"),
            ("name_upper", "d caddy 755 health\nf root 644 ez2-health-5F3A9C0E1B2D4F6A8C7E9B10.json\n", "health_dir entry_name"),
            ("file_not_root", "d caddy 755 health\nf caddy 644 ez2-health-5f3a9c0e1b2d4f6a8c7e9b10.json\n", "health_dir entry_not_root"),
            ("file_writable", "d caddy 755 health\nf root 666 ez2-health-5f3a9c0e1b2d4f6a8c7e9b10.json\n", "health_dir entry_writable"),
            ("link", "d caddy 755 health\nl root 777 ez2-health-5f3a9c0e1b2d4f6a8c7e9b10.json\n", "health_dir entry_link"),
            ("subdir", "d caddy 755 health\nd root 755 ez2-health-5f3a9c0e1b2d4f6a8c7e9b10.json\n", "health_dir entry_not_file"),
        ] {
            assert!(
                dir_findings(listing).iter().any(|f| f == want),
                "reason: hd_refused {why} {:?}",
                dir_findings(listing)
            );
        }
    }
}
