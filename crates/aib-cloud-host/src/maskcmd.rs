// SPDX-License-Identifier: Apache-2.0
//! `aib-cloud-host ct mask` — run by the container runtime as a site CT starts
//! (`lxc.hook.mount`, after the lxcfs hook), to cover what the CT would otherwise read of
//! the machine underneath (4.4.1 §23; what and why: `aib_cloud::mask`).
//!
//! The runtime calls it inside the container's mount namespace, before the root is
//! switched: the host's files are still reachable, and what is mounted under
//! `$LXC_ROOTFS_MOUNT` is what the container will see.
//!
//! * `/proc/cpuinfo` is covered by the text `aib_cloud::mask::cpuinfo` makes, and
//!   `/sys/devices/system/cpu` by the directory `mask::cpu_dir` describes, both with as
//!   many processors as the CT's configuration gives it.
//! * Under `/sys` everything but `mask::SYS_KEEP` is covered, and under `/proc` every
//!   entry of `mask::PROC_HIDE`: a directory by an empty directory, a file by an empty
//!   file. A symbolic link is never mounted over (it could lead out of the container).
//!
//! * The CT's own user-namespace limit is set to 0 (`mask::USERNS_LIMIT`), written while
//!   `/proc/sys` can still be written; the host reads it back and tries it from outside.
//!
//! **It never stops a site from starting** and **writes nothing on the host**: it runs as
//! the container's root (host uid 100000 for an unprivileged CT, shared by every such CT),
//! so it only mounts, read-only, what the host's root prepared before the start
//! (`ct mask-prepare`, under `mask::PREPARED`). Whether the covers are in place is measured
//! by the host's root from outside (`ct mask-measure`: the CT's mount table and what its
//! `/proc/cpuinfo` really reads), never taken from anything the hook or the CT says
//! (r5 mask_unchecked 12-01: the hook could neither read `/etc/pve` nor write `/run`).
//!
//! Limits, stated plainly: the covers are mounts inside the CT's own namespace, so the
//! CT's root can take them off again; they hold against the site's users. And see
//! `aib_cloud::mask` for what no mount can cover.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use aib_cloud::mask;

use crate::probe::run_quiet;

const PVE_CONF: &str = "/etc/pve/lxc";

pub fn cmd(args: &[String]) -> Result<u8, String> {
    match args.first().map(String::as_str) {
        // the runtime appends its own words (name, section, hook type): not read
        Some("mask") => {
            let name = std::env::var("LXC_NAME").unwrap_or_default();
            let rootfs = std::env::var("LXC_ROOTFS_MOUNT").unwrap_or_default();
            // the runtime may keep stderr; nothing is written anywhere else
            match apply(&name, &rootfs) {
                Ok(n) => eprintln!("aib-cloud-host ct mask: {name}: {n} covers"),
                Err(why) => eprintln!("aib-cloud-host ct mask: {name}: NOT MASKED {why}"),
            }
            Ok(0)
        }
        // the host's root, before a start: the files the hook mounts
        Some("mask-prepare") => {
            let ct = args
                .get(1)
                .and_then(|a| mask::valid_ct_name(a))
                .ok_or("mask-prepare needs <ct>")?;
            let n = prepare(ct, Path::new(mask::PREPARED), Path::new(PVE_CONF))?;
            println!("prepared {n} files for CT {ct}");
            Ok(0)
        }
        // the host's root, a running CT: `ok <n>` or `NOT MASKED <why>`, measured
        Some("mask-measure") => {
            let ct = args
                .get(1)
                .and_then(|a| mask::valid_ct_name(a))
                .ok_or("mask-measure needs <ct>")?;
            print!("{}", measured(ct));
            Ok(0)
        }
        // what installing the mask writes, printed from the one constant each: the line for
        // the CT's configuration and the wrapper it names. Prints; changes nothing.
        Some("mask-line") => {
            println!("{}", mask::HOOK_LINE);
            Ok(0)
        }
        Some("mask-wrapper") => {
            print!("{}", mask::HOOK_WRAPPER);
            Ok(0)
        }
        // the host's root: measured from outside and written down (crate::maskcheck)
        Some("mask-check") => {
            let ct = args
                .get(1)
                .and_then(|a| mask::valid_ct_name(a))
                .ok_or("mask-check needs <ct>")?;
            crate::maskcheck::check_one(ct)
        }
        Some("mask-check-all") => crate::maskcheck::check_all(),
        // the sites' ports on the bridge isolated from each other (crate::netisolate)
        Some("net-isolate") => match args.get(1).map(String::as_str) {
            Some("--check") if args.len() == 2 => crate::netisolate::check_here(),
            Some("--watch") if args.len() == 2 => crate::netisolate::watch_here(),
            _ => Err("net-isolate takes --check or --watch".to_owned()),
        },
        Some("mask-status") => {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            print!(
                "{}",
                crate::maskcheck::status(Path::new(mask::RESULT_DIR), now)
            );
            Ok(0)
        }
        Some("mask-prepare-all") => crate::maskcheck::prepare_all(),
        // what installing the check writes: the boot service and the timer (prints only)
        Some("mask-units") => {
            print!(
                "# ez2-mask-prepare.service\n{}\n# ez2-mask-check.service\n{}\n# ez2-mask-check.timer\n{}",
                mask::PREPARE_SERVICE,
                mask::CHECK_SERVICE,
                mask::CHECK_TIMER
            );
            Ok(0)
        }
        _ => Err(
            "ct needs: mask (run by the container runtime, see aib_cloud::mask::HOOK_LINE) | mask-prepare <ct> | mask-measure <ct> | mask-prepare-all | mask-check <ct> | mask-check-all | mask-status | mask-line | mask-wrapper | mask-units (print what installing the mask writes) | net-isolate --check | --watch (the sites' bridge ports isolated, the round written down; --watch follows the bridge's events)"
                .to_owned(),
        ),
    }
}

/// Where the container's root is being put together, checked: an existing directory,
/// given as an absolute path, that is not the host's root — and we must be in a mount
/// namespace other than the host's, or every cover below would land on the host itself.
fn checked_root(rootfs: &str) -> Result<PathBuf, String> {
    if !rootfs.starts_with('/') {
        return Err("LXC_ROOTFS_MOUNT is not an absolute path".to_owned());
    }
    let root = fs::canonicalize(rootfs).map_err(|e| format!("{rootfs}: {e}"))?;
    if root == Path::new("/") || !root.is_dir() {
        return Err(format!("{rootfs} is not a container root"));
    }
    // process 1's namespace is not readable from inside an unprivileged CT (r5): what we
    // can read is our own user-id map, which is the whole range only outside a container
    own_namespace(fs::read_to_string("/proc/self/uid_map").ok().as_deref())?;
    Ok(root)
}

/// Inside a container's user namespace: the user-id map is known and is not the host's
/// whole range (`0 0 4294967295`). A privileged CT, or the host itself, is refused: the
/// covers are only made where they cannot land on the host.
fn own_namespace(uid_map: Option<&str>) -> Result<(), String> {
    let Some(map) = uid_map else {
        return Err("user-id map could not be read".to_owned());
    };
    let mut rows = 0;
    for line in map.lines().filter(|l| !l.trim().is_empty()) {
        let f: Vec<&str> = line.split_whitespace().collect();
        // every row is three numbers; a row that starts at the host's uid 0 maps the host's
        // root in: not a container of ours (c2f0b ctmask3 L2)
        if f.len() != 3 || !f.iter().all(|n| n.parse::<u64>().is_ok()) {
            return Err("user-id map not understood".to_owned());
        }
        if f[1] == "0" {
            return Err("running in the host's user namespace".to_owned());
        }
        rows += 1;
    }
    if rows == 0 {
        return Err("user-id map is empty".to_owned());
    }
    Ok(())
}

/// Writes `0` into the user-namespace limit at `limit` and reads it back. Only called after
/// [`checked_root`] said we are in a container's user namespace; even if not, the host's
/// limit cannot be changed from uid 100000 (no capability there) and the write is refused.
fn close_userns(limit: &Path) -> Result<(), String> {
    fs::write(limit, "0\n").map_err(|e| format!("userns limit: {e}"))?;
    let back = fs::read_to_string(limit).map_err(|e| format!("userns limit: {e}"))?;
    match mask::userns_closed(Some(&back)) {
        Some(true) => Ok(()),
        _ => Err(format!("userns limit reads {:?}", back.trim())),
    }
}

/// `root`/`rel` when that is a real path under `root` — no symbolic link anywhere on the
/// way (a link could lead back out to the host) — and whether it is a directory.
fn target(root: &Path, rel: &str) -> Option<(PathBuf, bool)> {
    let path = root.join(rel);
    let real = fs::canonicalize(&path).ok()?;
    (real == path).then(|| {
        let dir = real.is_dir();
        (real, dir)
    })
}

/// The names in a directory, sorted; none when it cannot be read.
fn names(dir: &Path) -> Vec<String> {
    let mut found: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    found.sort();
    found
}

/// Everything to cover under `/sys` (as paths below the container's root): walk from the
/// top, asking [`mask::sys_step`] at each directory that leads to something kept.
fn sys_covers(root: &Path) -> Vec<String> {
    let mut cover = Vec::new();
    let mut open = vec![String::new()];
    while let Some(dir) = open.pop() {
        let listing = names(&root.join("sys").join(&dir));
        let refs: Vec<&str> = listing.iter().map(String::as_str).collect();
        let step = mask::sys_step(&dir, &refs);
        cover.extend(step.cover.into_iter().map(|p| format!("sys/{p}")));
        open.extend(step.descend);
    }
    cover.sort();
    cover
}

/// A read-only bind: mounted, then made read-only (a bind cannot be read-only in one
/// call); a cover that stays writable is a failure (`ct mask-measure` counts only ro).
fn bind(source: &Path, over: &Path) -> Result<(), String> {
    let mount = |args: &[&str]| {
        let mut cmd = Command::new("mount");
        cmd.arg("-n").args(args);
        match run_quiet(&mut cmd, Duration::from_secs(5)) {
            Ok(status) if status.success() => Ok(()),
            Ok(status) => Err(format!("mount over {}: {status}", over.display())),
            Err(e) => Err(format!("mount over {}: {e}", over.display())),
        }
    };
    let (src, dst) = (source.to_string_lossy(), over.to_string_lossy());
    mount(&["--bind", &src, &dst])?;
    mount(&["-o", "remount,bind,ro", &dst])
}

/// Put the covers in place; the number of mounts made. Everything that can be covered is
/// covered even when one of them fails; the first failure is what is reported.
fn apply(name: &str, rootfs: &str) -> Result<usize, String> {
    let ct = mask::valid_ct_name(name).ok_or("LXC_NAME is not a container id")?;
    let root = checked_root(rootfs)?;
    // only what the host's root prepared; nothing read from /etc/pve, nothing written
    let state = PathBuf::from(format!("{}/{ct}", mask::PREPARED));
    let (empty_dir, empty_file, cpuinfo, cpu_dir) = (
        state.join("empty"),
        state.join("none"),
        state.join("cpuinfo"),
        state.join("cpu"),
    );
    for p in [&empty_dir, &empty_file, &cpuinfo, &cpu_dir] {
        if !p.exists() {
            return Err(format!("{} not prepared", p.display()));
        }
    }
    // b-2: prepared by an older binary (before the update's prepare-all), the pressure
    // covers are skipped and said; everything else is still covered
    let psi0 = state.join("psi0");
    let psi0 = psi0.exists().then_some(psi0);

    let mut made = 0;
    // the CT's own user-namespace limit, while /proc/sys can still be written (see
    // mask::USERNS_LIMIT); a failure here is said and the covers are still made
    let mut first_failure: Option<String> = close_userns(Path::new(mask::USERNS_LIMIT)).err();
    let mut cover = |rel: &str, with: Option<&Path>| {
        // a path the container does not have, or a link, gets no cover
        let Some((over, dir)) = target(&root, rel) else {
            return;
        };
        let source = with.unwrap_or(if dir {
            empty_dir.as_path()
        } else {
            empty_file.as_path()
        });
        match bind(source, &over) {
            Ok(()) => made += 1,
            Err(why) => {
                first_failure.get_or_insert(why);
            }
        }
    };
    cover("proc/cpuinfo", Some(cpuinfo.as_path()));
    cover("sys/devices/system/cpu", Some(cpu_dir.as_path()));
    for rel in sys_covers(&root) {
        cover(&rel, None);
    }
    for name in mask::PROC_HIDE {
        cover(&format!("proc/{name}"), None);
    }
    for rel in mask::EXTRA_HIDE {
        cover(rel, None);
    }
    match &psi0 {
        Some(p) => {
            for name in mask::PROC_PSI {
                cover(&format!("proc/{name}"), Some(p.as_path()));
            }
        }
        None => {
            first_failure.get_or_insert(format!("{}/psi0 not prepared", state.display()));
        }
    }
    match first_failure {
        None => Ok(made),
        Some(why) => Err(why),
    }
}

/// The host's root, before CT `ct` starts: the files the hook mounts, rebuilt from
/// nothing under `<base>/<ct>` (the processor count may have changed): the CT's
/// `cpuinfo` and processor directory for the `cores:` of its configuration, an empty file
/// and an empty directory. Directories 0755, files 0644: readable by the container's
/// root, writable by none of them. The number of files written.
pub fn prepare(ct: u32, base: &Path, conf_dir: &Path) -> Result<usize, String> {
    let host = fs::read_to_string("/proc/cpuinfo").map_err(|e| format!("cpuinfo: {e}"))?;
    prepare_from(ct, base, conf_dir, &host)
}

/// [`prepare`] with the host's `cpuinfo` given.
fn prepare_from(ct: u32, base: &Path, conf_dir: &Path, host: &str) -> Result<usize, String> {
    use std::os::unix::fs::PermissionsExt;
    let conf = fs::read_to_string(conf_dir.join(format!("{ct}.conf")))
        .map_err(|e| format!("conf: {e}"))?;
    let cores = mask::conf_cores(&conf).ok_or("no cores: in the container's configuration")?;
    let text = mask::cpuinfo(host, cores).ok_or("the host's cpuinfo could not be rebuilt")?;
    let (files, dirs) = mask::cpu_dir(cores).ok_or("no processor directory for that count")?;
    let at = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    let dir_mode =
        |p: &Path| fs::set_permissions(p, fs::Permissions::from_mode(0o755)).map_err(|e| at(p, e));
    let file = |p: &Path, body: &str| {
        fs::write(p, body)
            .and_then(|()| fs::set_permissions(p, fs::Permissions::from_mode(0o644)))
            .map_err(|e| at(p, e))
    };
    fs::create_dir_all(base).map_err(|e| at(base, e))?;
    dir_mode(base)?;
    let new = base.join(format!("{ct}.new"));
    let _ = fs::remove_dir_all(&new);
    fs::create_dir(&new).map_err(|e| at(&new, e))?;
    dir_mode(&new)?;
    let mut n = 0;
    let empty = new.join("empty");
    fs::create_dir(&empty).map_err(|e| at(&empty, e))?;
    dir_mode(&empty)?;
    file(&new.join("none"), "")?;
    file(&new.join("cpuinfo"), &text)?;
    file(&new.join("psi0"), mask::PSI_ZERO)?;
    n += 3;
    let cpu = new.join("cpu");
    fs::create_dir(&cpu).map_err(|e| at(&cpu, e))?;
    dir_mode(&cpu)?;
    for d in &dirs {
        let p = cpu.join(d);
        fs::create_dir_all(&p).map_err(|e| at(&p, e))?;
        dir_mode(&p)?;
    }
    for (name, content) in &files {
        file(&cpu.join(name), content)?;
        n += 1;
    }
    let live = base.join(ct.to_string());
    let old = base.join(format!("{ct}.old"));
    let _ = fs::remove_dir_all(&old);
    if live.exists() {
        fs::rename(&live, &old).map_err(|e| at(&live, e))?;
    }
    fs::rename(&new, &live).map_err(|e| at(&new, e))?;
    let _ = fs::remove_dir_all(&old);
    Ok(n)
}

/// [`measure`] as the text `site verify` and `still_masked` judge: `ok <n>` or
/// `NOT MASKED <why>`.
pub(crate) fn measured(ct: u32) -> String {
    match measure(ct) {
        Ok(n) => mask::result_ok(n),
        Err(why) => format!("NOT MASKED {why}\n"),
    }
}

/// The host's root, CT `ct` running: what must be covered worked out from the CT's own
/// tree, then each point found in its own mount table — the topmost mount there is the
/// prepared file, read-only, on the prepared files' device — and its `/proc/cpuinfo` read
/// through its root. Nothing the hook or the CT says is used.
fn measure(ct: u32) -> Result<usize, String> {
    use std::os::unix::fs::MetadataExt;
    let mut cmd = Command::new("lxc-info");
    cmd.args(["-n", &ct.to_string(), "-pH"]);
    let pid = crate::probe::run_capture(&mut cmd, Duration::from_secs(10))
        .ok()
        .and_then(|o| o.trim().parse::<u32>().ok())
        .filter(|p| *p > 1)
        .ok_or("CT is not running (no init pid)")?;
    let table = fs::read_to_string(format!("/proc/{pid}/mountinfo"))
        .map_err(|e| format!("mountinfo: {e}"))?;
    let seen = fs::read_to_string(format!("/proc/{pid}/root/proc/cpuinfo"))
        .map_err(|e| format!("the CT's cpuinfo: {e}"))?;
    let prepared = PathBuf::from(format!("{}/{ct}", mask::PREPARED));
    let want = fs::read_to_string(prepared.join("cpuinfo"))
        .map_err(|e| format!("prepared cpuinfo: {e}"))?;
    let dev = fs::metadata(&prepared)
        .map_err(|e| format!("prepared: {e}"))?
        .dev();
    // the CT's tree through its root; never canonicalized (the magic link resolves to the
    // host's own `/`, c2f0b ctmask3 M1)
    let root = PathBuf::from(format!("/proc/{pid}/root"));
    let expected = expected_covers(&root);
    judge(ct, &table, &seen, &want, &expected, &dev_text(dev))
}

/// `major:minor` as the mount table writes a device.
fn dev_text(dev: u64) -> String {
    let major = ((dev >> 8) & 0xfff) | ((dev >> 32) & !0xfff);
    let minor = (dev & 0xff) | ((dev >> 12) & !0xff);
    format!("{major}:{minor}")
}

/// Every point the hook covers in the tree under `root` (`/proc/<pid>/root`), as the CT
/// sees it (`/proc/cpuinfo`, …), with the prepared name that covers it: what [`apply`]
/// mounts, worked out again from outside. A point that is not there, or is a link, is not
/// asked for (the hook does not cover it either).
fn expected_covers(root: &Path) -> Vec<(String, &'static str)> {
    let kind = |rel: &str| -> Option<bool> {
        let m = fs::symlink_metadata(root.join(rel)).ok()?;
        (!m.file_type().is_symlink()).then(|| m.is_dir())
    };
    let mut want = Vec::new();
    let mut add = |rel: &str, with: Option<&'static str>| {
        if let Some(dir) = kind(rel) {
            let by = with.unwrap_or(if dir { "empty" } else { "none" });
            want.push((format!("/{rel}"), by));
        }
    };
    add("proc/cpuinfo", Some("cpuinfo"));
    add("sys/devices/system/cpu", Some("cpu"));
    for rel in sys_covers(root) {
        add(&rel, None);
    }
    for name in mask::PROC_HIDE {
        add(&format!("proc/{name}"), None);
    }
    for rel in mask::EXTRA_HIDE {
        add(rel, None);
    }
    for name in mask::PROC_PSI {
        add(&format!("proc/{name}"), Some("psi0"));
    }
    want
}

/// From a CT's mount table (`/proc/<pid>/mountinfo`): each expected point's topmost mount
/// is `<PREPARED>/<ct>/<name>` (the whole path), read-only, on device `dev`; and the CT's
/// `/proc/cpuinfo` reads the prepared text. The number of points, or the first that is not.
pub(crate) fn judge(
    ct: u32,
    table: &str,
    seen: &str,
    want: &str,
    expected: &[(String, &str)],
    dev: &str,
) -> Result<usize, String> {
    if expected.is_empty() {
        return Err("nothing to cover found in the CT".to_owned());
    }
    // the topmost mount at each point: the last line for it
    let mut top: std::collections::HashMap<&str, (&str, &str, &str)> =
        std::collections::HashMap::new();
    for line in table.lines() {
        let f: Vec<&str> = line.split(' ').collect();
        if let (Some(d), Some(r), Some(point), Some(opts)) =
            (f.get(2), f.get(3), f.get(4), f.get(5))
        {
            top.insert(point, (d, r, opts));
        }
    }
    for (point, name) in expected {
        let source = format!("{}/{ct}/{name}", mask::PREPARED);
        match top.get(point.as_str()) {
            Some((d, r, opts)) if *r == source && *d == dev => {
                if !opts.split(',').any(|o| o == "ro") {
                    return Err(format!("{point} is covered writable"));
                }
            }
            Some(_) => return Err(format!("{point} is not covered by {source}")),
            None => return Err(format!("{point} is not covered")),
        }
    }
    if seen != want {
        return Err("the CT's /proc/cpuinfo is not the prepared text".to_owned());
    }
    Ok(expected.len())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("aib-mask-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::canonicalize(dir).unwrap()
    }

    #[test]
    fn the_userns_limit_is_written_as_0_and_read_back() {
        let dir = scratch("userns");
        let limit = dir.join("max_user_namespaces");
        fs::write(&limit, "63289\n").unwrap();
        assert_eq!(close_userns(&limit), Ok(()));
        assert_eq!(fs::read_to_string(&limit).unwrap(), "0\n");
        // cannot be written: said, not taken as done
        let err = close_userns(&dir.join("none/max_user_namespaces")).unwrap_err();
        assert!(err.starts_with("userns limit: "), "{err}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn nothing_is_mounted_on_the_host_or_through_a_link() {
        // run from a test we are not in a container's user namespace: refused before any mount
        let root = scratch("root");
        let why = checked_root(root.to_str().unwrap()).unwrap_err();
        assert!(
            why.contains("user"),
            "a test process is not inside a container: {why}"
        );
        // the rule itself (r5: process 1's namespace is not readable from inside a CT)
        assert_eq!(
            own_namespace(Some("         0     100000      65536\n")),
            Ok(())
        );
        assert!(own_namespace(Some("         0          0 4294967295\n")).is_err());
        // any row that maps the host's uid 0 in, or a row that is not three numbers
        assert!(own_namespace(Some("0 100000 65536\n65536 0 1\n")).is_err());
        assert!(own_namespace(Some("0 100000\n")).is_err());
        assert!(own_namespace(Some("0 100000 x\n")).is_err());
        assert_eq!(
            own_namespace(Some("0 100000 1000\n1000 1000 1\n1001 101001 64535\n")),
            Ok(())
        );
        assert!(own_namespace(Some("")).is_err());
        assert!(own_namespace(None).is_err());
        assert!(checked_root("/").is_err());
        assert!(checked_root("relative/path").is_err());
        assert!(checked_root("/nonexistent/aib-mask").is_err());
        assert!(apply("113", "/").is_err());
        assert!(apply("../113", root.to_str().unwrap()).is_err());

        // targets: real paths only, and what kind they are
        fs::create_dir_all(root.join("sys/firmware")).unwrap();
        fs::create_dir_all(root.join("proc")).unwrap();
        fs::write(root.join("proc/mdstat"), "x").unwrap();
        assert_eq!(
            target(&root, "sys/firmware"),
            Some((root.join("sys/firmware"), true))
        );
        assert_eq!(
            target(&root, "proc/mdstat"),
            Some((root.join("proc/mdstat"), false))
        );
        assert_eq!(target(&root, "proc/cmdline"), None);
        // a link in the container's tree that leads out is not followed
        let outside = scratch("outside");
        std::os::unix::fs::symlink(&outside, root.join("sys/class")).unwrap();
        fs::create_dir_all(outside.join("dmi")).unwrap();
        assert_eq!(target(&root, "sys/class/dmi"), None);
        assert_eq!(target(&root, "sys/class"), None);
        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&outside);
    }

    #[test]
    fn the_walk_under_sys_covers_all_but_what_is_kept() {
        let root = scratch("sys");
        for d in [
            "sys/firmware/dmi",
            "sys/block",
            "sys/devices/pci0000:00/0000:00:01.1/nvme",
            "sys/devices/pci0000:40",
            "sys/devices/system/cpu/cpu0",
            "sys/devices/system/node/node0",
            "sys/devices/virtual/dmi/id",
            "sys/devices/virtual/net/eth0",
            "sys/class/net",
            "sys/class/hwmon",
            "sys/fs/cgroup/system.slice",
            "sys/fs/ext4/dm-13",
        ] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        assert_eq!(
            sys_covers(&root),
            [
                "sys/block",
                "sys/class/hwmon",
                "sys/devices/pci0000:00",
                "sys/devices/pci0000:40",
                "sys/devices/system/node",
                "sys/devices/virtual/dmi",
                "sys/firmware",
                "sys/fs/ext4",
            ]
        );
        let _ = fs::remove_dir_all(&root);
        // the entry point takes one word and never fails a start
        let args = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert!(cmd(&args(&[])).is_err());
        assert!(cmd(&args(&["unmask"])).is_err());
    }
    /// 3e53b 12-01: the wrapper never fails a start and names nothing it writes; the
    /// hook runs as the container's root and must leave nothing on the host.
    #[test]
    fn the_wrapper_writes_nothing_and_never_fails_a_start() {
        let w = mask::HOOK_WRAPPER;
        assert!(w.ends_with("\nexit 0\n"));
        for bad in ["rm ", "> /", ">>", "/run/", "mkdir", "chown", "chmod"] {
            assert!(!w.contains(bad), "{bad:?} in the wrapper");
        }
        let dir = std::env::temp_dir().join(format!("aib-mask-wrap-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let script = dir.join("hook");
        fs::write(
            &script,
            w.replace(
                "/usr/local/sbin/aib-cloud-host",
                "/nonexistent/aib-cloud-host",
            ),
        )
        .unwrap();
        for name in ["113", "", "../113", "a b"] {
            let ok = std::process::Command::new("/bin/sh")
                .arg(&script)
                .env("LXC_NAME", name)
                .status()
                .unwrap()
                .success();
            assert!(ok, "{name:?}");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    fn table(lines: &[&str]) -> String {
        lines.iter().map(|l| format!("{l}\n")).collect()
    }

    /// 3e53b / c2f0b 12-01: masked only by what the host's root sees in the CT, every
    /// point it must cover (c2f0b ctmask3 M1), the whole source path and device (L1).
    #[test]
    fn masked_is_measured_from_the_ct_s_own_mount_table() {
        let p = "/var/lib/ez2-host-state/mask/115";
        let lxcfs =
            "61 40 0:57 /proc/cpuinfo /proc/cpuinfo rw,nosuid,nodev,relatime - fuse.lxcfs lxcfs rw";
        let cpu = format!(
            "70 40 252:1 {p}/cpuinfo /proc/cpuinfo ro,relatime - ext4 /dev/mapper/pve-root rw"
        );
        let fw = format!(
            "71 40 252:1 {p}/empty /sys/firmware ro,relatime - ext4 /dev/mapper/pve-root rw"
        );
        let md =
            format!("72 40 252:1 {p}/none /proc/mdstat ro,relatime - ext4 /dev/mapper/pve-root rw");
        let exp: Vec<(String, &str)> = vec![
            ("/proc/cpuinfo".to_owned(), "cpuinfo"),
            ("/sys/firmware".to_owned(), "empty"),
            ("/proc/mdstat".to_owned(), "none"),
        ];
        let good = table(&[lxcfs, &cpu, &fw, &md]);
        assert_eq!(judge(115, &good, "m\n", "m\n", &exp, "252:1"), Ok(3));
        // the text the CT reads is not the prepared one
        assert!(judge(115, &good, "host cpu\n", "m\n", &exp, "252:1").is_err());
        // one point the hook could not cover (its bind failed): not masked, not "ok 2"
        assert!(judge(115, &table(&[lxcfs, &cpu, &fw]), "m", "m", &exp, "252:1").is_err());
        // a cover left writable
        let rw = fw.replace("ro,relatime", "rw,relatime");
        assert!(judge(
            115,
            &table(&[lxcfs, &cpu, &rw, &md]),
            "m",
            "m",
            &exp,
            "252:1"
        )
        .is_err());
        // the prepared cpuinfo under lxcfs, not over it
        assert!(judge(
            115,
            &table(&[&cpu, lxcfs, &fw, &md]),
            "m",
            "m",
            &exp,
            "252:1"
        )
        .is_err());
        // another CT's prepared files, a longer path that only contains ours, another device
        assert!(judge(116, &good, "m", "m", &exp, "252:1").is_err());
        let other = cpu.replace("/mask/115/", "/mask/1150/");
        assert!(judge(
            115,
            &table(&[lxcfs, &other, &fw, &md]),
            "m",
            "m",
            &exp,
            "252:1"
        )
        .is_err());
        let longer = cpu.replace(" /var/lib/", " /x/var/lib/");
        assert!(judge(
            115,
            &table(&[lxcfs, &longer, &fw, &md]),
            "m",
            "m",
            &exp,
            "252:1"
        )
        .is_err());
        assert!(judge(115, &good, "m", "m", &exp, "252:2").is_err());
        // the wrong kind of cover (an empty file over a directory)
        let kind = fw.replace("/empty ", "/none ");
        assert!(judge(
            115,
            &table(&[lxcfs, &cpu, &kind, &md]),
            "m",
            "m",
            &exp,
            "252:1"
        )
        .is_err());
        // nothing expected is never "masked"
        assert!(judge(115, &good, "m", "m", &[], "252:1").is_err());
        assert_eq!(dev_text(0xfc01), "252:1");
    }

    #[test]
    fn the_points_to_cover_are_worked_out_from_the_ct_s_tree() {
        let root = scratch("expect");
        for d in ["sys/firmware/dmi", "sys/devices/system/cpu/cpu0", "proc"] {
            fs::create_dir_all(root.join(d)).unwrap();
        }
        fs::write(root.join("proc/cpuinfo"), "x").unwrap();
        fs::write(root.join("proc/mdstat"), "x").unwrap();
        std::os::unix::fs::symlink("/", root.join("proc/kcore")).unwrap();
        fs::create_dir_all(root.join("proc/pressure")).unwrap();
        for f in ["io", "memory", "cpu"] {
            fs::write(root.join("proc/pressure").join(f), "x").unwrap();
        }
        let got = expected_covers(&root);
        // b-2: the pressure points come last, so a CT measured "not masked" at one of them
        // has every other point covered (f163c N1)
        let n = got.len();
        assert_eq!(
            got[n - 2..]
                .iter()
                .map(|(p, k)| (p.as_str(), *k))
                .collect::<Vec<_>>(),
            [
                ("/proc/pressure/io", "psi0"),
                ("/proc/pressure/memory", "psi0")
            ],
            "reason: psi_last {got:?}"
        );
        // b-2: host-wide io and memory pressure covered by the zero text; cpu is the CT's own
        assert!(
            got.contains(&("/proc/pressure/io".to_owned(), "psi0"))
                && got.contains(&("/proc/pressure/memory".to_owned(), "psi0")),
            "reason: psi_expected {got:?}"
        );
        assert!(
            !got.iter()
                .any(|(p, _)| p == "/proc/pressure/cpu" || p == "/proc/pressure"),
            "reason: psi_cpu_left {got:?}"
        );
        assert!(got.contains(&("/proc/cpuinfo".to_owned(), "cpuinfo")));
        assert!(got.contains(&("/sys/devices/system/cpu".to_owned(), "cpu")));
        assert!(got.contains(&("/sys/firmware".to_owned(), "empty")));
        assert!(
            got.contains(&("/proc/mdstat".to_owned(), "none")),
            "{got:?}"
        );
        // a link is not asked for, a missing point neither
        assert!(!got
            .iter()
            .any(|(p, _)| p == "/proc/kcore" || p == "/proc/cmdline"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn prepared_files_are_readable_by_all_and_rebuilt_whole() {
        use std::os::unix::fs::PermissionsExt;
        let base = scratch("prep");
        let conf = scratch("conf");
        fs::write(
            conf.join("131.conf"),
            "arch: amd64\ncores: 2\nmemory: 512\n",
        )
        .unwrap();
        let host =
            "processor\t: 0\nvendor_id\t: GenuineIntel\nmodel name\t: Real CPU\nflags\t\t: fpu\n\n";
        let n = prepare_from(131, &base, &conf, host).unwrap();
        assert!(n >= 2);
        let live = base.join("131");
        for (p, want) in [
            (live.clone(), 0o755),
            (live.join("empty"), 0o755),
            (live.join("cpu"), 0o755),
            (live.join("none"), 0o644),
            (live.join("cpuinfo"), 0o644),
            (live.join("psi0"), 0o644),
        ] {
            let mode = fs::metadata(&p).unwrap().permissions().mode() & 0o7777;
            assert_eq!(mode, want, "{}", p.display());
        }
        assert!(!fs::read_to_string(live.join("cpuinfo"))
            .unwrap()
            .contains("Real CPU"));
        assert_eq!(
            fs::read_to_string(live.join("psi0")).unwrap(),
            aib_cloud::mask::PSI_ZERO,
            "reason: psi0_zero"
        );
        // a second start rebuilds: nothing of the last one stays, no .new / .old left
        fs::write(live.join("stale"), "x").unwrap();
        prepare_from(131, &base, &conf, host).unwrap();
        assert!(!live.join("stale").exists());
        assert!(!base.join("131.new").exists() && !base.join("131.old").exists());
        // no cores: nothing prepared
        fs::write(conf.join("132.conf"), "arch: amd64\n").unwrap();
        assert!(prepare_from(132, &base, &conf, host).is_err());
        assert!(!base.join("132").exists());
        let _ = fs::remove_dir_all(&base);
        let _ = fs::remove_dir_all(&conf);
    }
}
