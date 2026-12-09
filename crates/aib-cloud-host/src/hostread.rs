// SPDX-License-Identifier: Apache-2.0
//! What the host reads for [`aib_cloud::hostcap::judge`] (SPEC-hostcap-reader-6770f-1205 r2):
//! parsers here are pure and tested on the shapes the files have; the reading itself is thin.
//!
//! Every number not read, or read in a shape not understood, leaves its field `None`, which the
//! judgement refuses as `host_unread`. Only the policy file's absence turns the judgement off.
use aib_cloud::hostcap::{self, Ask, HostView, Policy, Stop};
use std::collections::BTreeSet;
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// The host's lines (root 0644). Absent = not judged; anything else wrong = refused.
pub const POLICY_FILE: &str = "/etc/ez2-cloud/hostcap.policy";

/// The policy as found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PolicyState {
    /// No file: this line is not judged (ebab8 01:15, condition 1).
    #[default]
    Absent,
    /// There, but unreadable, malformed, not root's or writable by others: refuse.
    Bad,
    Set(Policy),
}

/// `key=value` lines, `#` comments and blank lines skipped; every key once, all eight there,
/// nothing else. The pressure line may be `off`.
pub fn policy_from(text: &str) -> Option<Policy> {
    let mut p = Policy::START;
    let mut seen = BTreeSet::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (k, v) = line.split_once('=')?;
        let (k, v) = (k.trim(), v.trim());
        if !seen.insert(k.to_owned()) {
            return None;
        }
        match k {
            "mem_ratio_milli" => p.mem_ratio_milli = v.parse().ok()?,
            "cpu_ratio_milli" => p.cpu_ratio_milli = v.parse().ok()?,
            "disk_ratio_milli" => p.disk_ratio_milli = v.parse().ok()?,
            "reserve_mem_bytes" => p.reserve_mem_bytes = v.parse().ok()?,
            "reserve_cpu_milli" => p.reserve_cpu_milli = v.parse().ok()?,
            "mem_used_stop_pct" => p.mem_used_stop_pct = v.parse().ok()?,
            "pool_stop_pct" => p.pool_stop_pct = v.parse().ok()?,
            "psi_mem_some60_stop_centi" => {
                p.psi_mem_some60_stop_centi = if v == "off" {
                    None
                } else {
                    Some(v.parse().ok()?)
                }
            }
            _ => return None,
        }
    }
    (seen.len() == 8).then_some(p)
}

/// The policy file's state from its metadata and text: `None` metadata = absent.
pub fn policy_state(owner_mode: Option<(u32, u32, bool)>, text: Option<&str>) -> PolicyState {
    let Some((uid, mode, plain)) = owner_mode else {
        return PolicyState::Absent;
    };
    if uid != 0 || !plain || mode & 0o022 != 0 {
        return PolicyState::Bad;
    }
    match text.and_then(policy_from) {
        Some(p) => PolicyState::Set(p),
        None => PolicyState::Bad,
    }
}

/// `/proc/meminfo`: (MemTotal, MemAvailable) in bytes.
pub fn meminfo(text: &str) -> (Option<u64>, Option<u64>) {
    let field = |name: &str| {
        text.lines().find_map(|l| {
            let rest = l.strip_prefix(name)?.strip_prefix(':')?;
            let kb = rest.trim().strip_suffix(" kB")?.trim();
            kb.parse::<u64>().ok()?.checked_mul(1024)
        })
    };
    (field("MemTotal"), field("MemAvailable"))
}

/// `/proc/cpuinfo`: threads in thousandths (`processor` lines × 1000); 0 lines = `None`.
pub fn cpu_threads_milli(text: &str) -> Option<u64> {
    let n = text
        .lines()
        .filter(|l| l.split(':').next().is_some_and(|k| k.trim() == "processor"))
        .count();
    (n > 0).then(|| u64::try_from(n).ok()?.checked_mul(1000))?
}

/// `/proc/pressure/memory`: `some avg60` in hundredths.
pub fn psi_some60_centi(text: &str) -> Option<u32> {
    let some = text.lines().find(|l| l.starts_with("some "))?;
    let v = some
        .split_whitespace()
        .find_map(|w| w.strip_prefix("avg60="))?;
    hostcap::percent_centi(v)
}

/// `/etc/pve/storage.cfg`: the `lvmthin: local-lvm` section's `vgname` and `thinpool`.
pub fn local_lvm(text: &str) -> Option<(String, String)> {
    let mut inside = false;
    let (mut vg, mut pool) = (None, None);
    for line in text.lines() {
        if !line.starts_with(char::is_whitespace) && !line.trim().is_empty() {
            inside = line.trim() == "lvmthin: local-lvm";
            continue;
        }
        if inside {
            let mut w = line.split_whitespace();
            match (w.next(), w.next(), w.next()) {
                (Some("vgname"), Some(v), None) => vg = Some(v.to_owned()),
                (Some("thinpool"), Some(v), None) => pool = Some(v.to_owned()),
                _ => {}
            }
        }
    }
    let ok = |s: &String| {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.+".contains(&b))
    };
    Some((vg.filter(ok)?, pool.filter(ok)?))
}

/// One `lvs --noheadings --units b --nosuffix -o lv_size,data_percent,metadata_percent` line:
/// (size bytes, data hundredths, metadata hundredths); fields trimmed (f163c N2).
pub fn lvs_pool(line: &str) -> Option<(u64, u32, u32)> {
    let mut w = line.split_whitespace();
    let (s, d, m) = (w.next()?, w.next()?, w.next()?);
    if w.next().is_some() {
        return None;
    }
    Some((
        s.parse().ok()?,
        hostcap::percent_centi(d)?,
        hostcap::percent_centi(m)?,
    ))
}

/// What one CT or VM hands out: memory bytes, CPU thousandths, bytes on the local-lvm pool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Guest {
    pub mem: u64,
    pub cpu: u64,
    pub disk: u64,
    pub template: bool,
}

/// A PVE guest conf's first section (a `[snapshot]` header ends it). `vm` takes CPU as cores ×
/// sockets (3e53b SPEC r0 L3). Volumes count only on `local-lvm` (r1 N1); a bind mount
/// (`mpN: /path,…`) is 0 bytes; a volume whose size is not understood is `None`.
pub fn guest(text: &str, vm: bool, host_milli: u64) -> Option<Guest> {
    let mut kv: Vec<(&str, &str)> = Vec::new();
    for line in text.lines() {
        if line.starts_with('[') {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            kv.push((k.trim(), v.trim()));
        }
    }
    let get = |k: &str| kv.iter().find(|(a, _)| *a == k).map(|(_, v)| *v);
    let mem = hostcap::ct_mem_bytes(get("memory"))?;
    let cpu = if vm {
        let cores = get("cores").map_or(Some(1), |c| c.parse::<u64>().ok())?;
        let sockets = get("sockets").map_or(Some(1), |c| c.parse::<u64>().ok())?;
        let n = cores.checked_mul(sockets)?.to_string();
        hostcap::ct_cpu_milli(Some(&n), get("cpulimit"), host_milli)?
    } else {
        hostcap::ct_cpu_milli(get("cores"), get("cpulimit"), host_milli)?
    };
    let mut disk = 0u64;
    for (k, v) in &kv {
        let numbered = |p: &str| k.strip_prefix(p).is_some_and(|n| n.parse::<u8>().is_ok());
        // unused volumes, EFI and TPM state sit on the pool too (f163c hostread L2)
        let volume = *k == "rootfs"
            || numbered("mp")
            || numbered("unused")
            || (vm && (*k == "efidisk0" || *k == "tpmstate0"))
            || (vm
                && ["scsi", "virtio", "sata", "ide"]
                    .iter()
                    .any(|p| k.strip_prefix(p).is_some_and(|n| n.parse::<u8>().is_ok())));
        if !volume {
            continue;
        }
        let first = v.split(',').next().unwrap_or("");
        if first.starts_with('/') || first == "none" || v.contains("media=cdrom") {
            continue; // a bind mount, an empty drive or a CD: nothing on the pool
        }
        if !first.starts_with("local-lvm:") {
            continue;
        }
        let size = v.split(',').find_map(|o| o.strip_prefix("size="))?;
        disk = disk.checked_add(hostcap::size_bytes(size)?)?;
    }
    Some(Guest {
        mem,
        cpu,
        disk,
        template: get("template") == Some("1"),
    })
}

/// Sums the guests that are not templates and not in the platform table (ebab8 01:10), each
/// checked; one guest not understood leaves all three sums `None`.
pub fn handed(
    guests: &[(u32, Option<Guest>)],
    platform: &BTreeSet<u32>,
) -> (Option<u64>, Option<u64>, Option<u64>) {
    let sum = || {
        let (mut m, mut c, mut d) = (0u64, 0u64, 0u64);
        for (id, g) in guests {
            let g = (*g)?;
            if g.template || platform.contains(id) {
                continue;
            }
            m = m.checked_add(g.mem)?;
            c = c.checked_add(g.cpu)?;
            d = d.checked_add(g.disk)?;
        }
        Some((m, c, d))
    };
    match sum() {
        Some((m, c, d)) => (Some(m), Some(c), Some(d)),
        None => (None, None, None),
    }
}

/// The view from what was read; sites still being opened (no conf yet) add `opening` × START.
#[allow(clippy::too_many_arguments)]
pub fn view(
    meminfo_text: Option<&str>,
    cpuinfo_text: Option<&str>,
    pressure_text: Option<&str>,
    pool: Option<(u64, u32, u32)>,
    guests: Option<&[(u32, Option<Guest>)]>,
    platform: Option<&BTreeSet<u32>>,
    opening: usize,
    start: hostcap::Ask,
) -> HostView {
    let (total, avail) = meminfo_text.map_or((None, None), meminfo);
    let threads = cpuinfo_text.and_then(cpu_threads_milli);
    let (mut m, mut c, mut d) = match (guests, platform) {
        (Some(g), Some(p)) => handed(g, p),
        _ => (None, None, None),
    };
    let n = u64::try_from(opening).ok();
    let add = |v: Option<u64>, each: u64| v?.checked_add(n?.checked_mul(each)?);
    m = add(m, start.mem_bytes);
    c = add(c, start.cpu_milli);
    d = add(d, start.disk_bytes);
    HostView {
        mem_total_bytes: total,
        mem_available_bytes: avail,
        cpu_threads_milli: threads,
        pool_bytes: pool.map(|p| p.0),
        handed_mem_bytes: m,
        handed_cpu_milli: c,
        handed_disk_bytes: d,
        pool_data_centi: pool.map(|p| p.1),
        pool_meta_centi: pool.map(|p| p.2),
        psi_mem_some60_centi: pressure_text.and_then(psi_some60_centi),
    }
}

/// Where the judgement's refusals and `off` are noted (SPEC r2 §2; 3e53b reviewed the outlet).
pub const NOTE_DIR: &str = "/var/log/ez2-cloud";
pub const NOTE_FILE: &str = "hostcap.jsonl";
/// The note is not written past this size (logrotate keeps it under).
pub const NOTE_MAX: u64 = 1 << 20;
/// The same stop is noted at most once in this many seconds (3e53b SPEC r0 L1).
pub const NOTE_EVERY_S: u64 = 600;

const LXC: &str = "/etc/pve/lxc";
const QEMU: &str = "/etc/pve/qemu-server";
const STORAGE: &str = "/etc/pve/storage.cfg";
/// Reading /etc/pve gets this long; a read still running from before is not doubled (r1 N2).
const PVE_READ_S: u64 = 5;
static PVE_READING: AtomicBool = AtomicBool::new(false);

/// Everything the judgement takes, as this host found it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostSeen {
    pub policy: PolicyState,
    pub view: HostView,
    /// What one new site holds; `None` when it could not be told.
    pub ask: Option<Ask>,
    /// A read of /etc/pve from before had not come back (detail `pve_read_stuck`).
    pub stuck: bool,
    /// Guests whose conf was not understood (their numbers, for the note only).
    pub unread_guests: Vec<u32>,
}

/// The judgement: `None` = not judged (no policy file).
pub fn judged(h: &HostSeen) -> Option<Result<(), Stop>> {
    match h.policy {
        PolicyState::Absent => None,
        PolicyState::Bad => Some(Err(Stop::Policy)),
        PolicyState::Set(p) => Some(match h.ask {
            _ if h.stuck => Err(Stop::Unread),
            Some(ask) => hostcap::judge(&p, &h.view, &ask),
            None => Err(Stop::Unread),
        }),
    }
}

/// The detail code noted for a judgement: `off`, a stop's code, or `pve_read_stuck`.
pub fn note_code(h: &HostSeen) -> Option<&'static str> {
    match judged(h) {
        None => Some("off"),
        Some(Ok(())) => None,
        Some(Err(_)) if h.stuck => Some("pve_read_stuck"),
        Some(Err(s)) => Some(s.code()),
    }
}

/// The policy file as found: its absence read with `symlink_metadata`, so a dangling link is a
/// link, not an absence (3e53b SPEC r2 L1); opened without following links, checked on the fd.
pub fn read_policy(path: &Path) -> PolicyState {
    read_policy_as(path, 0)
}

/// [`read_policy`] with the owner it must have (root on the host; the tests' own user).
pub fn read_policy_as(path: &Path, want_uid: u32) -> PolicyState {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return PolicyState::Absent,
        Err(_) => return PolicyState::Bad,
        Ok(m) if !m.file_type().is_file() => return PolicyState::Bad,
        Ok(_) => {}
    }
    let Ok(mut f) = fs::OpenOptions::new()
        .read(true)
        .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK)
        .open(path)
    else {
        return PolicyState::Bad;
    };
    let Ok(m) = f.metadata() else {
        return PolicyState::Bad;
    };
    // a file longer than this is not read in part (3e53b hostread N1)
    if m.len() > 4096 {
        return PolicyState::Bad;
    }
    let mut text = String::new();
    let read = (&mut f).take(4096).read_to_string(&mut text).is_ok();
    policy_state(
        Some((
            // 0 when the owner is the one wanted, as policy_state takes root
            u32::from(m.uid() != want_uid),
            m.mode() & 0o7777,
            m.file_type().is_file(),
        )),
        read.then_some(text.as_str()),
    )
}

/// Reads this host. Nothing but the policy file is read while it is absent.
pub fn read_here(opening_cts: &[Option<u32>]) -> HostSeen {
    let policy = read_policy(Path::new(POLICY_FILE));
    if policy == PolicyState::Absent {
        return HostSeen::default();
    }
    let proc = |p: &str| fs::read_to_string(p).ok();
    let cpuinfo = proc("/proc/cpuinfo");
    let host_milli = cpuinfo.as_deref().and_then(cpu_threads_milli);
    let platform = fs::read_to_string(crate::maskcheck::PLATFORM_CTS)
        .ok()
        .map(|t| crate::maskcheck::platform_cts(&t));
    let (pve, stuck) = read_pve(host_milli.unwrap_or(0));
    let (guests, storage) = pve.unzip();
    let pool = storage
        .flatten()
        .and_then(|(vg, pool)| lvs(&format!("{vg}/{pool}")));
    let unread_guests = guests
        .iter()
        .flatten()
        .filter(|(_, g)| g.is_none())
        .map(|(id, _)| *id)
        .collect();
    let ask = guests.as_deref().and_then(start_ask);
    // an opening whose CT has a conf already is counted there, not twice
    let opening = opening_cts
        .iter()
        .filter(|c| match (c, guests.as_deref()) {
            (Some(c), Some(g)) => !g.iter().any(|(id, _)| id == c),
            _ => true,
        })
        .count();
    let view = view(
        proc("/proc/meminfo").as_deref(),
        cpuinfo.as_deref(),
        proc("/proc/pressure/memory").as_deref(),
        pool,
        guests.as_deref(),
        platform.as_ref(),
        opening,
        ask.unwrap_or(Ask {
            mem_bytes: 0,
            cpu_milli: 0,
            disk_bytes: 0,
        }),
    );
    HostSeen {
        policy,
        view,
        ask,
        stuck,
        unread_guests,
    }
}

type Guests = Vec<(u32, Option<Guest>)>;
type PveRead = (Option<(Guests, Option<(String, String)>)>, bool);

/// The guest confs and storage.cfg, read on a thread that gets [`PVE_READ_S`]; a read still
/// running from an earlier call is not doubled: then nothing is read and `stuck` is true.
// a named exception to ADR 0005 (recv_timeout): a one-shot read inside a plan, which has no
// timer loop of its own; /etc/pve can hang when pmxcfs does (3e53b SPEC r0 N2)
#[allow(clippy::disallowed_methods)]
fn read_pve(host_milli: u64) -> PveRead {
    if PVE_READING.swap(true, Ordering::SeqCst) {
        return (None, true);
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("hostread-pve".into())
        .spawn(move || {
            // the flag is cleared however the read ends, a panic included (f163c hostread N1)
            struct Clear;
            impl Drop for Clear {
                fn drop(&mut self) {
                    PVE_READING.store(false, Ordering::SeqCst);
                }
            }
            let _clear = Clear;
            let got = guests_in(Path::new(LXC), false, host_milli).and_then(|mut g| {
                g.extend(guests_in(Path::new(QEMU), true, host_milli)?);
                Some(g)
            });
            let storage = fs::read_to_string(STORAGE).ok().and_then(|t| local_lvm(&t));
            let _ = tx.send(got.map(|g| (g, storage)));
        });
    if spawned.is_err() {
        PVE_READING.store(false, Ordering::SeqCst);
        return (None, false);
    }
    match rx.recv_timeout(Duration::from_secs(PVE_READ_S)) {
        Ok(got) => (got, false),
        Err(_) => (None, true),
    }
}

/// `<id>.conf` in `dir`, each read as [`guest`]; `None` when the folder cannot be listed.
fn guests_in(dir: &Path, vm: bool, host_milli: u64) -> Option<Guests> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir).ok()? {
        let e = e.ok()?;
        let name = e.file_name();
        let Some(id) = name.to_str().and_then(|n| n.strip_suffix(".conf")) else {
            continue;
        };
        let Ok(id) = id.parse::<u32>() else { continue };
        let g = fs::read_to_string(e.path())
            .ok()
            .and_then(|t| guest(&t, vm, host_milli));
        out.push((id, g));
    }
    Some(out)
}

/// The thin pool's line from `lvs`, LC_ALL=C, 10 s.
fn lvs(target: &str) -> Option<(u64, u32, u32)> {
    let mut cmd = crate::dns_check::host_command("lvs");
    cmd.env("LC_ALL", "C").args([
        "--noheadings",
        "--units",
        "b",
        "--nosuffix",
        "-o",
        "lv_size,data_percent,metadata_percent",
        target,
    ]);
    let out = crate::probe::run_capture(&mut cmd, Duration::from_secs(10)).ok()?;
    let mut lines = out.lines().filter(|l| !l.trim().is_empty());
    let one = lines.next()?;
    lines.next().is_none().then(|| lvs_pool(one))?
}

/// One new site: START's memory and CPU on the root disk of the template a site is cloned
/// from ([`aib_cloud::site::TEMPLATE_CT`]); other templates are not looked at (f163c hostread
/// L1). `None` when that template is not there, not a template, or has no disk on the pool.
pub fn start_ask(guests: &[(u32, Option<Guest>)]) -> Option<Ask> {
    let t = guests
        .iter()
        .find(|(id, _)| *id == aib_cloud::site::TEMPLATE_CT)?
        .1
        .filter(|g| g.template && g.disk > 0)?;
    let l = aib_cloud::site::Limits::START;
    Some(Ask {
        mem_bytes: u64::from(l.memory_mb) * 1024 * 1024,
        cpu_milli: u64::from(l.cpulimit_x100) * 10,
        disk_bytes: t.disk,
    })
}

/// Notes `h` in `dir/NOTE_FILE` when it is `off` or a refusal. A stop the same as the last
/// line's within [`NOTE_EVERY_S`] is not written again; only the last line is compared, so two
/// stops that alternate are each written (3e53b hostread N3). Only the page's path calls this,
/// never the CLI plan (3e53b SPEC r0 L2). Returns whether a line was written; a note not
/// written changes nothing in the plan.
pub fn note(dir: &Path, h: &HostSeen, now: u64, want_uid: u32) -> bool {
    let Some(code) = note_code(h) else {
        return false;
    };
    let dir_ok = fs::symlink_metadata(dir)
        .is_ok_and(|m| m.file_type().is_dir() && m.uid() == want_uid && m.mode() & 0o022 == 0);
    if !dir_ok {
        return false;
    }
    let Ok(mut f) = fs::OpenOptions::new()
        .read(true)
        .append(true)
        .create(true)
        .mode(0o640)
        .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK)
        .open(dir.join(NOTE_FILE))
    else {
        return false;
    };
    let Ok(m) = f.metadata() else { return false };
    if !m.file_type().is_file()
        || m.uid() != want_uid
        || m.nlink() != 1
        || m.mode() & 0o022 != 0
        || m.len() > NOTE_MAX
    {
        return false;
    }
    // the last line: the same stop within NOTE_EVERY_S is not written again
    let from = m.len().saturating_sub(512);
    let mut tail = String::new();
    if f.seek(SeekFrom::Start(from)).is_ok() {
        let _ = (&mut f).take(512).read_to_string(&mut tail);
    }
    if let Some(last) = tail
        .lines()
        .last()
        .and_then(|l| serde_json::from_str::<serde_json::Value>(l).ok())
    {
        let same = last["stop"].as_str() == Some(code);
        let at = last["at"].as_u64().unwrap_or(0);
        if same && now.saturating_sub(at) < NOTE_EVERY_S {
            return false;
        }
    }
    let mut line = serde_json::json!({"at": now, "stop": code});
    if !h.unread_guests.is_empty() {
        line["unread_guests"] = serde_json::json!(h.unread_guests);
    }
    let text = format!("{line}\n");
    f.write_all(text.as_bytes()).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1 << 30;
    const HOST: u64 = 12_000;

    #[test]
    fn the_policy_is_off_only_when_its_file_is_absent() {
        let full = "mem_ratio_milli=1500\ncpu_ratio_milli=3000\ndisk_ratio_milli=2000\n\
                    reserve_mem_bytes=6442450944\nreserve_cpu_milli=2000\nmem_used_stop_pct=75\n\
                    pool_stop_pct=80\npsi_mem_some60_stop_centi=off\n";
        assert_eq!(policy_from(full), Some(Policy::START));
        assert_eq!(policy_state(None, None), PolicyState::Absent);
        assert_eq!(
            policy_state(Some((0, 0o644, true)), Some(full)),
            PolicyState::Set(Policy::START)
        );
        // ebab8 01:15 condition 1: every other wrong state refuses
        for (meta, text, why) in [
            (Some((0, 0o664, true)), Some(full), "group_writable"),
            (Some((0, 0o646, true)), Some(full), "other_writable"),
            (Some((1000, 0o644, true)), Some(full), "not_root"),
            (Some((0, 0o644, false)), Some(full), "not_plain"),
            (Some((0, 0o644, true)), None, "unreadable"),
            (
                Some((0, 0o644, true)),
                Some("mem_ratio_milli=1500\n"),
                "short",
            ),
        ] {
            assert_eq!(policy_state(meta, text), PolicyState::Bad, "reason: {why}");
        }
        let twice = format!("{full}pool_stop_pct=80\n");
        assert_eq!(policy_from(&twice), None, "reason: key_twice");
        let extra = format!("{full}other=1\n");
        assert_eq!(policy_from(&extra), None, "reason: unknown_key");
        let psi = full.replace("=off", "=1000");
        assert_eq!(
            policy_from(&psi).unwrap().psi_mem_some60_stop_centi,
            Some(1000)
        );
    }

    #[test]
    fn host_files_are_read_in_their_shapes() {
        let mi =
            "MemTotal:       65739420 kB\nMemFree:         1000 kB\nMemAvailable:   58000000 kB\n";
        assert_eq!(
            meminfo(mi),
            (Some(65_739_420 * 1024), Some(58_000_000 * 1024))
        );
        assert_eq!(
            meminfo("MemTotal: 5 kB\n"),
            (Some(5120), None),
            "reason: no_available"
        );
        let ci = "processor\t: 0\nmodel name\t: x\n\nprocessor\t: 1\n";
        assert_eq!(cpu_threads_milli(ci), Some(2000));
        assert_eq!(cpu_threads_milli("model name: x\n"), None);
        let psi = "some avg10=0.00 avg60=1.25 avg300=0.10 total=123\nfull avg10=0.00 avg60=0.00 avg300=0.00 total=0\n";
        assert_eq!(psi_some60_centi(psi), Some(125));
        assert_eq!(psi_some60_centi("full avg60=1.00\n"), None);
        let sc = "dir: local\n\tpath /var/lib/vz\n\nlvmthin: local-lvm\n\tthinpool data\n\tvgname pve\n\tcontent rootdir,images\n";
        assert_eq!(local_lvm(sc), Some(("pve".into(), "data".into())));
        assert_eq!(
            local_lvm("lvmthin: other\n\tthinpool data\n\tvgname pve\n"),
            None
        );
        assert_eq!(
            local_lvm("lvmthin: local-lvm\n\tthinpool d;x\n\tvgname pve\n"),
            None
        );
        assert_eq!(
            lvs_pool("  404849164288   2.18   1.50\n"),
            Some((404_849_164_288, 218, 150))
        );
        assert_eq!(
            lvs_pool("  404849164288   2.18\n"),
            None,
            "reason: lvs_short"
        );
        assert_eq!(
            lvs_pool("  404849164288      \n"),
            None,
            "reason: lvs_empty_percent"
        );
    }

    #[test]
    fn guests_count_at_their_worst_and_only_on_the_pool() {
        let ct = "arch: amd64\ncores: 2\ncpulimit: 2\nmemory: 1024\n\
                  rootfs: local-lvm:vm-115-disk-0,size=16G\nunused0: local-lvm:vm-115-disk-9,size=2G\n\
                  mp0: /srv/share,mp=/share\nmp1: other-store:vm-115-disk-1,size=100G\n\
                  [snap1]\nmemory: 99999\n";
        assert_eq!(
            guest(ct, false, HOST),
            Some(Guest {
                mem: GIB,
                cpu: 2000,
                disk: 18 * GIB,
                template: false
            }),
            "reason: bind_mount_zero_other_store_not_counted"
        );
        let unsure = "memory: 1024\nrootfs: local-lvm:vm-1-disk-0,size=16 G\n";
        assert_eq!(guest(unsure, false, HOST), None, "reason: size_unread");
        let vm = "cores: 2\nsockets: 2\nmemory: 2048\nscsi0: local-lvm:vm-200-disk-0,size=32G\nide2: none,media=cdrom\n\
                  efidisk0: local-lvm:vm-200-disk-1,efitype=4m,size=4M\n\
                  tpmstate0: local-lvm:vm-200-disk-2,size=4M\n";
        assert_eq!(
            guest(vm, true, HOST),
            Some(Guest {
                mem: 2 * GIB,
                cpu: 4000,
                disk: 32 * GIB + 8 * 1024 * 1024,
                template: false
            }),
            "reason: vm_cores_times_sockets"
        );
        let tpl = "memory: 512\nrootfs: local-lvm:base-900-disk-0,size=8G\ntemplate: 1\n";
        let platform: BTreeSet<u32> = [101].into();
        let g = |t: &str| guest(t, false, HOST);
        let all = [(115, g(ct)), (101, g(ct)), (900, g(tpl))];
        assert_eq!(
            handed(&all, &platform),
            (Some(GIB), Some(2000), Some(18 * GIB)),
            "reason: platform_and_template_not_summed"
        );
        let bad = [(115, g(ct)), (116, None)];
        assert_eq!(
            handed(&bad, &platform),
            (None, None, None),
            "reason: one_unread_all_unread"
        );
    }

    #[test]
    fn opening_sites_count_at_the_start_plan() {
        let start = hostcap::Ask {
            mem_bytes: GIB,
            cpu_milli: 2000,
            disk_bytes: 16 * GIB,
        };
        let g = [(
            115u32,
            Some(Guest {
                mem: GIB,
                cpu: 2000,
                disk: 16 * GIB,
                template: false,
            }),
        )];
        let p = BTreeSet::new();
        let v = view(None, None, None, None, Some(&g), Some(&p), 2, start);
        assert_eq!(v.handed_mem_bytes, Some(3 * GIB));
        assert_eq!(v.handed_cpu_milli, Some(6000));
        assert_eq!(v.handed_disk_bytes, Some(48 * GIB));
        assert_eq!(v.mem_total_bytes, None);
        let v = view(None, None, None, None, Some(&g), None, 0, start);
        assert_eq!(v.handed_mem_bytes, None, "reason: platform_table_unread");
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("aib-hostread-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&d, fs::Permissions::from_mode(0o755)).unwrap();
        d
    }

    fn me() -> u32 {
        fs::metadata(".").unwrap().uid()
    }

    #[test]
    fn a_dangling_link_is_no_absent_policy() {
        let d = scratch("policy");
        let p = d.join("hostcap.policy");
        assert_eq!(read_policy_as(&p, me()), PolicyState::Absent);
        std::os::unix::fs::symlink(d.join("nowhere"), &p).unwrap();
        assert_eq!(
            read_policy_as(&p, me()),
            PolicyState::Bad,
            "reason: dangling_link_absent"
        );
        fs::remove_file(&p).unwrap();
        fs::write(&p, "mem_ratio_milli=1500\n").unwrap();
        assert_eq!(
            read_policy_as(&p, me()),
            PolicyState::Bad,
            "reason: not_root_or_short"
        );
        use std::os::unix::fs::PermissionsExt;
        let full = "mem_ratio_milli=1500\ncpu_ratio_milli=3000\ndisk_ratio_milli=2000\n\
                    reserve_mem_bytes=6442450944\nreserve_cpu_milli=2000\nmem_used_stop_pct=75\n\
                    pool_stop_pct=80\npsi_mem_some60_stop_centi=off\n";
        fs::write(&p, full).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(
            read_policy_as(&p, me()),
            PolicyState::Set(Policy::START),
            "reason: policy_read"
        );
        assert_eq!(
            read_policy_as(&p, me() + 1),
            PolicyState::Bad,
            "reason: policy_of_another"
        );
        fs::set_permissions(&p, fs::Permissions::from_mode(0o664)).unwrap();
        assert_eq!(
            read_policy_as(&p, me()),
            PolicyState::Bad,
            "reason: policy_group_writable"
        );
        fs::set_permissions(&p, fs::Permissions::from_mode(0o644)).unwrap();
        fs::write(&p, format!("{full}{}", "#".repeat(4097 - full.len()))).unwrap();
        assert_eq!(
            read_policy_as(&p, me()),
            PolicyState::Bad,
            "reason: policy_too_long"
        );
        let _ = fs::remove_dir_all(&d);
    }

    fn refused() -> HostSeen {
        HostSeen {
            policy: PolicyState::Bad,
            ..HostSeen::default()
        }
    }

    #[test]
    fn the_note_is_one_line_per_stop_per_ten_minutes() {
        let d = scratch("note");
        let lines = || {
            fs::read_to_string(d.join(NOTE_FILE))
                .unwrap_or_default()
                .lines()
                .count()
        };
        for i in 0..100 {
            note(&d, &refused(), 1_000 + i, me());
        }
        assert_eq!(lines(), 1, "reason: note_flood");
        // another stop is written; the same one again after NOTE_EVERY_S
        assert!(
            note(&d, &HostSeen::default(), 1_200, me()),
            "reason: off_noted"
        );
        assert!(note(&d, &refused(), 1_200 + NOTE_EVERY_S, me()));
        assert_eq!(lines(), 3);
        let text = fs::read_to_string(d.join(NOTE_FILE)).unwrap();
        assert!(text.contains("\"stop\":\"host_policy\"") && text.contains("\"stop\":\"off\""));
        // a judgement that passes is not noted
        let pass = HostSeen {
            policy: PolicyState::Set(Policy {
                mem_ratio_milli: 1000,
                ..Policy::START
            }),
            ..HostSeen::default()
        };
        assert_eq!(
            note_code(&pass),
            Some("host_unread"),
            "reason: no_ask_unread"
        );
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn the_note_is_not_written_where_it_could_be_bent() {
        use std::os::unix::fs::PermissionsExt;
        let d = scratch("bent");
        fs::set_permissions(&d, fs::Permissions::from_mode(0o775)).unwrap();
        assert!(!note(&d, &refused(), 1, me()), "reason: group_writable_dir");
        fs::set_permissions(&d, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(!note(&d, &refused(), 1, me() + 1), "reason: dir_of_another");
        std::os::unix::fs::symlink(d.join("elsewhere"), d.join(NOTE_FILE)).unwrap();
        assert!(!note(&d, &refused(), 1, me()), "reason: note_is_link");
        assert!(!d.join("elsewhere").exists());
        fs::remove_file(d.join(NOTE_FILE)).unwrap();
        fs::write(
            d.join(NOTE_FILE),
            vec![b'x'; usize::try_from(NOTE_MAX).unwrap() + 1],
        )
        .unwrap();
        assert!(!note(&d, &refused(), 1, me()), "reason: note_full");
        fs::write(d.join(NOTE_FILE), "").unwrap();
        fs::set_permissions(d.join(NOTE_FILE), fs::Permissions::from_mode(0o666)).unwrap();
        assert!(!note(&d, &refused(), 1, me()), "reason: note_others_write");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn a_stuck_read_is_noted_as_such_and_a_new_site_is_the_template_s_size() {
        let stuck = HostSeen {
            policy: PolicyState::Set(Policy::START),
            stuck: true,
            ..HostSeen::default()
        };
        assert_eq!(judged(&stuck), Some(Err(Stop::Unread)));
        assert_eq!(note_code(&stuck), Some("pve_read_stuck"));
        let t = |disk, template| {
            Some(Guest {
                mem: GIB,
                cpu: 2000,
                disk,
                template,
            })
        };
        let ask = start_ask(&[(115, t(16 * GIB, false)), (900, t(8 * GIB, true))]).unwrap();
        assert_eq!(ask.disk_bytes, 8 * GIB);
        assert_eq!(ask.mem_bytes, GIB);
        assert_eq!(ask.cpu_milli, 2000);
        assert_eq!(
            start_ask(&[(900, t(8 * GIB, true)), (901, t(32 * GIB, true))]).map(|a| a.disk_bytes),
            Some(8 * GIB),
            "reason: other_template_ignored"
        );
        assert_eq!(
            start_ask(&[(115, t(16 * GIB, false))]),
            None,
            "reason: no_template"
        );
    }
}
