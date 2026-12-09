// SPDX-License-Identifier: Apache-2.0
//! `aib-cloud-host edge domain preflight <name> --ip <our ipv4>` and
//! `edge domain add | rm <site> <name> [--ip <our ipv4>] --plan` (4.4.1 §6.2 / §12).
//! Looks the name up with `dig` (A, AAAA, CAA), reads the edge configuration and the
//! site's records, asks `aib_cloud::edge` and prints. **Nothing is changed**: `add` / `rm`
//! refuse without `--plan`, as applying needs the operation journal and the host lock.
//!
//! A lookup that fails (no `dig`, a timeout, a resolver error) is "could not look", never
//! "no such record": the domain is then not ready.
//!
//! `edge cf-only --plan | --check [--builtin] [--accept-diff] [--fw <file>]` (E6 C3, sheet H8): 80 / 443 of
//! the edge only from Cloudflare. Fetches Cloudflare's IPv4 list (or takes the one in the
//! code with `--builtin`), checks it with `aib_cloud::cfonly`, and prints the edge CT's
//! firewall file as it would be with the set and the two rules put in, plus what the file
//! on disk says now, with the edge's network cards (`pct config`) and the cluster switch.
//! A fetched list that differs from the built-in one gives no steps (rc 2) without
//! `--accept-diff`. `--check` reads back only: rc 0 when the file holds exactly that and
//! the firewall applies to every card, 1 when not. **Nothing is written**: the file is
//! changed by a sign sheet.

use std::fs;
use std::process::Command;
use std::time::Duration;

use aib_cloud::cfonly;
use aib_cloud::edge::{self, Action, Dns, NotReady};
use aib_cloud::quarantine;
use aib_cloud::site::SiteSpec;
use serde_json::{json, Value};

use crate::probe::run_capture;
use crate::quarantinecmd::{load_record, load_spec};

const RECORDS: &str = "/var/lib/ez2-cloud/sites";
const QUARANTINE_RECORDS: &str = "/var/lib/ez2-cloud/quarantine";
/// The certificate authority the edge uses, as CAA records name it.
const CA: &str = "letsencrypt.org";

/// The answer lines of `dig +short`: `None` when the output carries a resolver error
/// (lines starting with `;`), otherwise the non-empty lines.
pub fn dig_lines(out: &str) -> Option<Vec<&str>> {
    let lines: Vec<&str> = out
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if lines.iter().any(|l| l.starts_with(';')) {
        return None;
    }
    Some(lines)
}

/// Addresses out of `dig +short A|AAAA` lines: a CNAME chain prints its names (ending in
/// a dot) before the addresses; those are dropped.
pub fn addresses(lines: &[&str]) -> Vec<String> {
    lines
        .iter()
        .filter(|l| !l.ends_with('.'))
        .map(|l| (*l).to_owned())
        .collect()
}

/// CAA records out of `dig +short CAA` lines (`0 issue "letsencrypt.org"`) as
/// `<tag> <value>`.
pub fn caa_records(lines: &[&str]) -> Vec<String> {
    lines
        .iter()
        .filter_map(|l| {
            let mut parts = l.splitn(3, ' ');
            let _flags = parts.next()?;
            Some(format!("{} {}", parts.next()?, parts.next()?))
        })
        .collect()
}

/// Where CAA is looked for: the name, then each parent down to the registrable-looking
/// two labels. The closest set that exists is the one that counts.
pub fn caa_candidates(name: &str) -> Vec<String> {
    let labels: Vec<&str> = name.split('.').collect();
    (0..labels.len().saturating_sub(1))
        .map(|i| labels[i..].join("."))
        .collect()
}

fn dig(kind: &str, name: &str) -> Option<String> {
    let mut cmd = Command::new("dig");
    cmd.args(["+short", "+time=3", "+tries=2", kind, name])
        .env("LC_ALL", "C");
    run_capture(&mut cmd, Duration::from_secs(10)).ok()
}

/// Look a name up. Every part that could not be looked up is `None`.
fn lookup(name: &str) -> Dns {
    // only a name that is a domain name is handed to the resolver
    if !edge::valid_domain(name) {
        return Dns {
            a: None,
            aaaa: None,
            caa: None,
        };
    }
    let answer =
        |kind: &str, n: &str| dig(kind, n).and_then(|o| dig_lines(&o).map(|l| addresses(&l)));
    let mut caa: Option<Vec<String>> = Some(Vec::new());
    for candidate in caa_candidates(name) {
        match dig("CAA", &candidate).as_deref().and_then(dig_lines) {
            None => {
                caa = None;
                break;
            }
            Some(lines) if !lines.is_empty() => {
                caa = Some(caa_records(&lines));
                break;
            }
            Some(_) => {}
        }
    }
    Dns {
        a: answer("A", name),
        aaaa: answer("AAAA", name),
        caa,
    }
}

/// (ANS-s6-platform-block) `edge domain add`: the platform's own domains are never a site's.
/// `list`: the text of the platform-domains file; not read, or not read whole, plans nothing.
fn platform_refuses(name: &str, list: Option<&str>) -> Result<(), String> {
    let ours = list
        .and_then(aib_cloud::sitecreate::platform_domains)
        .ok_or("the platform's own domains could not be read; nothing was planned")?;
    if aib_cloud::sitecreate::is_platform(name, &ours) {
        return Err(format!("domain {name} is one of the platform's own"));
    }
    Ok(())
}

fn not_ready_code(n: NotReady) -> &'static str {
    match n {
        NotReady::Name => "not_a_domain_name",
        NotReady::LookupFailed => "lookup_failed",
        NotReady::NoA => "no_a_record",
        NotReady::AElsewhere => "a_record_elsewhere",
        NotReady::HasAaaa => "has_aaaa_record",
        NotReady::CaaForbids => "caa_forbids_our_ca",
    }
}

/// One action of an add / rm plan as JSON; the edge configuration is shown as this
/// site's block only.
pub fn action_json(spec: &SiteSpec, action: &Action) -> Value {
    match action {
        Action::WriteCaddyfile { text } => json!({
            "do": "write_edge_block",
            "block": quarantine::caddy_block_text(text, &spec.code).ok(),
        }),
        Action::WriteRecordHosts(hosts) => json!({ "do": "write_record_hosts", "hosts": hosts }),
        Action::VerifyServes(name) => json!({ "do": "verify_serves", "name": name }),
        Action::VerifyGone(name) => json!({ "do": "verify_gone", "name": name }),
        Action::CertificateStays(name) => json!({ "do": "certificate_stays", "name": name }),
    }
}

fn valid_ipv4(ip: &str) -> bool {
    ip.parse::<std::net::Ipv4Addr>().is_ok()
}

/// Gets a page; the host's is `curl`, tests hand in their own (no network in tests).
pub trait Fetch {
    fn get(&mut self, url: &str) -> Result<String, String>;
}

/// The real host: `curl` over https only, failing on an HTTP error.
pub struct Curl;

impl Fetch for Curl {
    fn get(&mut self, url: &str) -> Result<String, String> {
        // ebab8 06:19: the crate's one curl (full path, empty environment), no curlrc, no proxy
        let mut cmd = crate::dns_check::curl_cmd();
        cmd.args([
            "-fsS",
            "--proto",
            "=https",
            "--noproxy",
            "*",
            "--max-time",
            "20",
            "--max-filesize",
            "1048576",
            url,
        ]);
        run_capture(&mut cmd, Duration::from_secs(30))
    }
}

/// What `edge cf-only` reads on the host; `None` where it could not be read.
pub struct EdgeFacts {
    /// The edge CT's firewall file.
    pub fw: Option<String>,
    /// `pct config <edge CT>`: its network cards.
    pub pct_config: Option<String>,
    /// The cluster firewall file.
    pub cluster_fw: Option<String>,
}

/// The switches of `edge cf-only`.
#[derive(Debug, Clone, Copy, Default)]
pub struct CfOpts {
    /// Take the list in the code, fetch nothing.
    pub builtin: bool,
    /// Read back only.
    pub check: bool,
    /// A fetched list that differs from the built-in one has been looked at.
    pub accept_diff: bool,
}

/// What the person who signs H8 must know; printed with every plan.
fn plan_notes() -> Vec<String> {
    vec![
        format!(
            "after the sign sheet: run `pve-firewall compile` and confirm PVEFW-{}-{} is in its output, then `edge cf-only --check` must give rc 0",
            aib_cloud::site::EDGE_CT,
            cfonly::IPSET
        ),
        "IPv6 is blocked whole: the drop has no source and the set is IPv4 only (the edge has no public IPv6 path; a proxied AAAA would need ips-v6 first)".to_owned(),
        "the drop also stops hosts and CTs on the internal bridge calling the edge on 80 / 443; our own calls enter the edge with pct exec to 127.0.0.1".to_owned(),
        "nic_firewall_off / fw_* / cluster_* in found_now are not fixed by this file: fix them first, or the rules do not apply".to_owned(),
    ]
}

/// What a `--check` that is not clean says last, and the usage line too (ebab8 12-03 12:55, 3e53b
/// 12:50): under plan A (Andy 12-02 04:46 / 10:07) the edge keeps 80 / 443 open to everyone and
/// the Cloudflare-only rule sits in every platform block (`edge shield`), because a firewall rule
/// cannot see the name asked for and would drop a customer's own domain and its certificate
/// checks. So this firewall set is left off on purpose there, and its non-zero check is expected:
/// never wire it into monitoring as a regression.
pub const ROUTE_A_NOTE: &str = "plan A: the edge firewall keeps 80 / 443 open on purpose and the guard is in each platform block (edge shield --check); a non-zero cf-only check is expected there, not a regression";

/// `edge cf-only`: the plan (or the read-back) from what was read on the host. A fetched
/// list that fails the check is refused, never replaced by the built-in one behind the
/// person's back; one that differs from the built-in one gives no steps (rc 2) until
/// `--accept-diff` says it was looked at (c477a L1). The read-back counts the cards and
/// the cluster switch too (c477a M1): a clean file behind a card without the firewall is
/// not "only Cloudflare".
pub fn cf_only(
    fetch: &mut dyn Fetch,
    opts: CfOpts,
    facts: &EdgeFacts,
) -> Result<(Value, u8), String> {
    let known = cfonly::builtin_ranges().map_err(|e| e.to_string())?;
    let ranges = if opts.builtin {
        known.clone()
    } else {
        let text = fetch.get(cfonly::SOURCE_URL)?;
        cfonly::parse_ranges(&text).map_err(|e| format!("{}: {e}", cfonly::SOURCE_URL))?
    };
    let (added, dropped) = cfonly::difference(&known, &ranges);
    let source = if opts.builtin {
        "builtin"
    } else {
        cfonly::SOURCE_URL
    };
    let fw = facts.fw.as_deref();
    let mut now =
        cfonly::firewall_applies(facts.pct_config.as_deref(), fw, facts.cluster_fw.as_deref());
    now.extend(cfonly::readback(fw.unwrap_or_default(), &ranges));
    if opts.check {
        let rc = u8::from(!now.is_empty());
        let mut doc = json!({
            "check": "edge cf-only", "ok": now.is_empty(), "found": now, "source": source,
            "added_to_builtin": added, "dropped_from_builtin": dropped,
        });
        if rc != 0 {
            doc["note"] = json!(ROUTE_A_NOTE);
        }
        return Ok((doc, rc));
    }
    // c477a N2: the plan edits the edge's own file; it does not make one
    let fw = fw.ok_or(
        "the edge CT's firewall file could not be read: this plan only edits an existing file",
    )?;
    let text = cfonly::apply(fw, &ranges);
    let after = cfonly::readback(&text, &ranges);
    if !after.is_empty() {
        return Err(format!(
            "the planned file would not read back: {}",
            after.join(", ")
        ));
    }
    let needs_ack = !added.is_empty() || !dropped.is_empty();
    let mut doc = json!({
        "plan": "edge cf-only",
        "level": "L2",
        "source": source,
        "ranges": ranges.len(),
        "added_to_builtin": added,
        "dropped_from_builtin": dropped,
        "needs_ack": needs_ack,
        "found_now": now,
        "notes": plan_notes(),
    });
    if needs_ack && !opts.accept_diff {
        doc["refused"] = json!("the fetched list differs from the built-in one: look at added_to_builtin / dropped_from_builtin, then run again with --accept-diff (and update BUILTIN_V4 in a PR)");
        return Ok((doc, 2));
    }
    doc["steps"] = json!([{ "do": "write_edge_firewall", "text": text }, { "do": "read_back" }]);
    Ok((doc, 0))
}

fn cmd_cf_only(args: &[String]) -> Result<u8, String> {
    let usage = format!(
        "edge cf-only --plan | --check [--builtin] [--accept-diff] [--fw <file>]\n({ROUTE_A_NOTE})"
    );
    let mut fw_path = format!("/etc/pve/firewall/{}.fw", aib_cloud::site::EDGE_CT);
    let (mut plan, mut opts) = (false, CfOpts::default());
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--plan" => plan = true,
            "--check" => opts.check = true,
            "--builtin" => opts.builtin = true,
            "--accept-diff" => opts.accept_diff = true,
            "--fw" => fw_path = it.next().ok_or("--fw needs a file")?.clone(),
            _ => return Err(usage.to_owned()),
        }
    }
    if plan == opts.check {
        return Err(usage.to_owned());
    }
    let edge_ct = aib_cloud::site::EDGE_CT.to_string();
    let mut pct = Command::new("pct");
    pct.args(["config", edge_ct.as_str()]).env("LC_ALL", "C");
    let facts = EdgeFacts {
        fw: fs::read_to_string(&fw_path).ok(),
        pct_config: run_capture(&mut pct, Duration::from_secs(10)).ok(),
        cluster_fw: fs::read_to_string("/etc/pve/firewall/cluster.fw").ok(),
    };
    let (doc, rc) = cf_only(&mut Curl, opts, &facts)?;
    println!(
        "{}",
        serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?
    );
    Ok(rc)
}

/// `edge shield --check | --apply` (plan A, Andy 12-02 10:0x; ebab8 10:07 1-2): `--apply`
/// puts every platform block of the entry in the guarded shape with the snippet and the
/// catch-all, validated, reloaded and read back (the old file back when not clean);
/// `--check` reads back only, rc 0 when nothing is found. The firewall is not touched: it
/// opens only after `--check` gives rc 0, by its own sheet, and closes first on the way back.
fn cmd_shield(args: &[String]) -> Result<u8, String> {
    let usage = "edge shield --check [--file - | /run/ez2-shield.XXXXXX] | --apply\n(--file: - for standard input, or a file on this host made by mktemp /run/ez2-shield.XXXXXX; read whole, at most 1 MiB, not empty; only read, the live entry not touched; rc 0 nothing found, 1 found, 2 usage, 3 the input not read)";
    let apply = match args {
        [a] if a == "--check" => false,
        [a] if a == "--apply" => true,
        [a, f, p] if a == "--check" && f == "--file" => {
            let from = shield_file_path(p).ok_or(usage)?;
            let read = shield_input(from, &mut std::io::stdin().lock());
            let (doc, rc) = shield_file_body(
                from,
                read,
                crate::site_operation_worker::host_own_live,
                &mut crate::sitecreatecmd::HostRunner,
            )?;
            println!(
                "{}",
                serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?
            );
            return Ok(rc);
        }
        _ => return Err(usage.to_owned()),
    };
    let paths = crate::opstore::LockPaths::host()?;
    let op = crate::opstore::op_id(crate::probe::unix_now(), crate::opstore::random4()?);
    let (doc, rc) = shield_run(
        apply,
        (&paths, &op, std::process::id()),
        crate::site_operation_worker::host_own_live,
        &mut crate::sitecreatecmd::HostRunner,
    )?;
    println!(
        "{}",
        serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?
    );
    Ok(rc)
}

/// [`cmd_shield`] with its host lock, tables and runner handed in: the whole of `--apply`
/// (reading the tables, writing, validating, reloading, reading back and its own put-back)
/// and of `--check` runs holding the host lock, so no site is opened, archived or removed
/// in between (3e53b M4, ebab8 12:14); held by another operation ⇒ refused, nothing read or
/// changed. The tables lock is not taken here (see [`crate::opstore::under_lock`] for the order).
fn shield_run(
    apply: bool,
    lock: (&crate::opstore::LockPaths, &str, u32),
    own_of: impl FnOnce() -> Option<Vec<(String, String)>>,
    runner: &mut impl crate::sitecreatecmd::Runner,
) -> Result<(serde_json::Value, u8), String> {
    let (p, op, pid) = lock;
    crate::opstore::under_lock(p, op, pid, || shield_body(apply, own_of, runner))
}

fn shield_body(
    apply: bool,
    own_of: impl FnOnce() -> Option<Vec<(String, String)>>,
    runner: &mut impl crate::sitecreatecmd::Runner,
) -> Result<(serde_json::Value, u8), String> {
    let own =
        own_of().ok_or("the tables or site-domains could not be read; nothing was looked at")?;
    if apply {
        let backup = crate::sitelive::shield_apply(runner, &own)?;
        Ok((
            json!({ "apply": "edge shield", "changed": backup.is_some(), "backup": backup, "own_live": own,
                    "next": "run `edge shield --check` now: --apply reads the text back only, --check also reads it as Caddy adapts it" }),
            0,
        ))
    } else {
        let left = crate::sitelive::shield_check(runner, &own);
        let rc = u8::from(!left.is_empty());
        Ok((
            json!({ "check": "edge shield", "ok": left.is_empty(), "found": left, "own_live": own }),
            rc,
        ))
    }
}

/// At most this many bytes are read for `edge shield --check --file` (ebab8 12:57); more is
/// refused (`file_too_large`, rc 3), never cut.
pub const SHIELD_FILE_MAX: u64 = 1 << 20;

/// What `edge shield --check --file` takes (ebab8 12-05 12:57): `-` (standard input, fd 0,
/// never reopened as /dev/stdin), or a file on this host named as `mktemp
/// /run/ez2-shield.XXXXXX` names it (f163c N2 on 4013f9c2db: no other host file, so root
/// running it cannot have any file read and pieces of it shown in the findings). Anything
/// else is usage (rc 2). Not a path in the edge container: the gate does not go and read one.
fn shield_file_path(p: &str) -> Option<&str> {
    (p == "-" || crate::sitelive::shield_temp_shaped(p)).then_some(p)
}

/// The text `edge shield --check --file <from>` checks: `stdin` for `-`, else the host file
/// (opened without waiting and without following a link, 3e53b N1; a regular file only), read whole within [`SHIELD_FILE_MAX`].
/// `Err` is the finding: `file_unreadable`, `file_too_large`, `file_empty`, `file_not_text`.
fn shield_input(from: &str, stdin: &mut impl std::io::Read) -> Result<Vec<u8>, &'static str> {
    use std::io::Read;
    let mut buf = Vec::new();
    let n = if from == "-" {
        stdin
            .take(SHIELD_FILE_MAX + 1)
            .read_to_end(&mut buf)
            .map_err(|_| "file_unreadable")?
    } else {
        use std::os::unix::fs::OpenOptionsExt;
        let f = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(nix::libc::O_NONBLOCK | nix::libc::O_NOFOLLOW)
            .open(from)
            .map_err(|_| "file_unreadable")?;
        if !f.metadata().map_err(|_| "file_unreadable")?.is_file() {
            return Err("file_unreadable");
        }
        f.take(SHIELD_FILE_MAX + 1)
            .read_to_end(&mut buf)
            .map_err(|_| "file_unreadable")?
    };
    if n as u64 > SHIELD_FILE_MAX {
        return Err("file_too_large");
    }
    if buf.iter().all(u8::is_ascii_whitespace) {
        return Err("file_empty");
    }
    Ok(buf)
}

/// `edge shield --check --file <host path> | -` (ebab8 12-05 12:57 / 13:05 甲 b, 3e53b
/// CHECKLIST 3-4, 7): [`crate::sitelive::shield_check_text`] on what was read, the live
/// tables, health policy and platform list beside it (`health_from: live`). Only reads the
/// entry: no host lock, the entry's file not touched. The output names the input (`file`)
/// and the sha256 and size of the bytes read. rc 0 nothing found, 1 found, 3 not read.
fn shield_file_body(
    from: &str,
    read: Result<Vec<u8>, &'static str>,
    own_of: impl FnOnce() -> Option<Vec<(String, String)>>,
    runner: &mut impl crate::sitecreatecmd::Runner,
) -> Result<(serde_json::Value, u8), String> {
    let read = read.and_then(|b| String::from_utf8(b).map_err(|_| "file_not_text"));
    let text = match read {
        Ok(t) => t,
        Err(what) => {
            return Ok((
                json!({ "check": "edge shield", "file": from, "ok": false, "found": [what] }),
                3,
            ))
        }
    };
    let own =
        own_of().ok_or("the tables or site-domains could not be read; nothing was looked at")?;
    let left = crate::sitelive::shield_check_text(
        runner,
        &own,
        crate::healthpolicy::host().as_ref(),
        &crate::sitelive::platform_list(),
        &text,
    );
    let rc = u8::from(!left.is_empty());
    Ok((
        json!({ "check": "edge shield", "file": from, "ok": left.is_empty(), "found": left,
                "own_live": own, "health_from": "live",
                "bytes": text.len(), "sha256": hex_sha256(text.as_bytes()) }),
        rc,
    ))
}

/// The sha256 of `b`, lowercase hex.
fn hex_sha256(b: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

pub fn cmd(args: &[String]) -> Result<u8, String> {
    let usage = format!("edge domain preflight <name> --ip <our ipv4> | edge domain add|rm <site> <name> [--ip <our ipv4>] --plan | edge cf-only --plan | --check [--builtin] [--accept-diff] [--fw <file>] | edge shield --check [--file - | /run/ez2-shield.XXXXXX] | --apply\n(cf-only: {ROUTE_A_NOTE})");
    if args.first().map(String::as_str) == Some("cf-only") {
        return cmd_cf_only(&args[1..]);
    }
    if args.first().map(String::as_str) == Some("shield") {
        return cmd_shield(&args[1..]);
    }
    if args.first().map(String::as_str) != Some("domain") {
        return Err(usage.to_owned());
    }
    let sub = args
        .get(1)
        .map(String::as_str)
        .ok_or_else(|| usage.clone())?;
    let mut positional: Vec<&str> = Vec::new();
    let mut ip: Option<&str> = None;
    let mut plan_only = false;
    let mut records = RECORDS.to_owned();
    let mut qdir = QUARANTINE_RECORDS.to_owned();
    let mut it = args[2..].iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--ip" => {
                ip = Some(
                    it.next()
                        .ok_or("--ip needs the edge's public IPv4")?
                        .as_str(),
                )
            }
            "--plan" => plan_only = true,
            "--records" => records = it.next().ok_or("--records needs a dir")?.clone(),
            "--quarantine-records" => {
                qdir = it.next().ok_or("--quarantine-records needs a dir")?.clone();
            }
            p if !p.starts_with('-') => positional.push(p),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    if ip.is_some_and(|i| !valid_ipv4(i)) {
        return Err("--ip is not an IPv4 address".to_owned());
    }
    match (sub, positional.as_slice()) {
        ("preflight", [name]) => {
            let ip = ip.ok_or("preflight needs --ip <the edge's public IPv4>")?;
            let found = edge::preflight(name, &lookup(name), ip, CA);
            let codes: Vec<&str> = found.iter().map(|n| not_ready_code(*n)).collect();
            println!(
                "{}",
                json!({ "domain": name, "ready": found.is_empty(), "not_ready": codes })
            );
            Ok(u8::from(!found.is_empty()))
        }
        ("add" | "rm", [code, name]) => {
            if !plan_only {
                return Err(
                    "only --plan is available: applying needs the operation journal and the host lock, which are not wired yet"
                        .to_owned(),
                );
            }
            let spec = load_spec(code, &records)?;
            let caddyfile = crate::probe::edge_caddyfile()?;
            let actions = if sub == "add" {
                platform_refuses(name, crate::sitelive::platform_text().as_deref())?;
                let ip = ip.ok_or("add needs --ip <the edge's public IPv4> for the preflight")?;
                let ready = edge::preflight(name, &lookup(name), ip, CA);
                if !ready.is_empty() {
                    let codes: Vec<&str> = ready.iter().map(|n| not_ready_code(*n)).collect();
                    return Err(format!("domain {name} is not ready: {}", codes.join(", ")));
                }
                let ct_fw = match fs::read_to_string(format!("/etc/pve/firewall/{}.fw", spec.ct)) {
                    Ok(t) => t,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
                    Err(e) => return Err(format!("firewall file of CT {}: {e}", spec.ct)),
                };
                let record = load_record(code, &qdir)?;
                edge::add_plan(&spec, name, &ready, &caddyfile, &ct_fw, record.as_ref())
            } else {
                edge::rm_plan(&spec, name, &caddyfile)
            }
            .map_err(|e| e.to_string())?;
            let doc = json!({
                "plan": format!("edge domain {sub}"),
                "site": spec.code,
                "domain": name,
                "level": "L2",
                "steps": actions.iter().map(|a| action_json(&spec, a)).collect::<Vec<_>>(),
            });
            println!(
                "{}",
                serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?
            );
            Ok(0)
        }
        _ => Err(usage.to_owned()),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    /// (ANS-s6-platform-block) `edge domain add` refuses the platform's own names, and plans
    /// nothing without the list read whole.
    #[test]
    fn domain_add_refuses_the_platform_s_own_names() {
        let list = Some("# ours\nez2.page\n");
        assert!(
            platform_refuses("shop.example", list).is_ok(),
            "reason: add_other_ok"
        );
        for n in ["ez2.page", "www.ez2.page", "a.ez2.page"] {
            assert!(
                platform_refuses(n, list).is_err(),
                "reason: add_platform {n}"
            );
        }
        assert!(
            platform_refuses("shop.example", None).is_err(),
            "reason: add_list_unread"
        );
        assert!(
            platform_refuses("shop.example", Some("https://x\n")).is_err(),
            "reason: add_list_bad"
        );
    }

    /// A runner that must never be asked: the shield is refused before it looks.
    struct NoRunner;

    impl crate::sitecreatecmd::Runner for NoRunner {
        fn run(&mut self, argv: &[String]) -> Result<String, String> {
            panic!("reason: shield_ran_while_locked {argv:?}");
        }
    }

    /// `edge shield --check --file <host path> | -` (ebab8 12:57): what it takes, how it reads
    /// (whole, within 1 MiB, not empty), and the result: the input named with its sha256, the
    /// health policy the live one, rc 3 when not read, the tables not read then.
    #[test]
    fn shield_check_file_input_and_result() {
        for good in ["-", "/run/ez2-shield.aB3dE9", "/run/ez2-shield.000000"] {
            assert_eq!(
                shield_file_path(good),
                Some(good),
                "reason: file_path_ok {good}"
            );
        }
        for bad in [
            "",
            "/",
            "--",
            "cand.caddy",
            "/etc/shadow",
            "/root/s6-cand_r8.caddy",
            "/run/ez2-shield.aB3dE",
            "/run/ez2-shield.aB3dE9x",
            "/run/ez2-shield.aB3d-9",
            "/run/ez2-shield.aB3dE9/x",
            "/run/../run/ez2-shield.aB3dE9",
            "/tmp/../etc/caddy/Caddyfile",
            "/tmp//cand",
            "/tmp/cand caddy",
            "/tmp/cand;id",
            "/tmp/$(id)",
            "/tmp/cand\n",
            "-/x",
        ] {
            assert_eq!(
                shield_file_path(bad),
                None,
                "reason: file_path_refused {bad:?}"
            );
        }
        assert!(
            shield_file_path(&format!("/{}", "a".repeat(255))).is_none(),
            "reason: file_path_long"
        );
        // standard input: whole, within the bound, not empty
        let text = "# x\n{\n}\n";
        let mut i = std::io::Cursor::new(text.as_bytes().to_vec());
        assert_eq!(
            shield_input("-", &mut i),
            Ok(text.as_bytes().to_vec()),
            "reason: stdin_read"
        );
        let max = usize::try_from(SHIELD_FILE_MAX).unwrap();
        let mut at = std::io::Cursor::new(vec![b'#'; max]);
        assert_eq!(
            shield_input("-", &mut at).map(|b| b.len()),
            Ok(max),
            "reason: stdin_at_max"
        );
        let mut over = std::io::Cursor::new(vec![b'#'; max + 1]);
        assert_eq!(
            shield_input("-", &mut over),
            Err("file_too_large"),
            "reason: stdin_over_max"
        );
        for empty in ["", "\n \t\n"] {
            let mut e = std::io::Cursor::new(empty.as_bytes().to_vec());
            assert_eq!(
                shield_input("-", &mut e),
                Err("file_empty"),
                "reason: stdin_empty {empty:?}"
            );
        }
        // a host file: read whole; a folder or nothing there is not read; stdin not touched
        let d = std::env::temp_dir().join(format!("aib-shieldfile-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let f = d.join("cand.caddy");
        fs::write(&f, text).unwrap();
        let mut untouched = std::io::Cursor::new(b"stdin".to_vec());
        assert_eq!(
            shield_input(f.to_str().unwrap(), &mut untouched),
            Ok(text.as_bytes().to_vec()),
            "reason: host_file_read"
        );
        assert_eq!(untouched.position(), 0, "reason: host_file_not_stdin");
        assert_eq!(
            shield_input(d.to_str().unwrap(), &mut untouched),
            Err("file_unreadable"),
            "reason: host_dir"
        );
        // a FIFO put there is no file: not waited on, not read as empty
        let fifo = d.join("fifo");
        nix::unistd::mkfifo(&fifo, nix::sys::stat::Mode::from_bits_truncate(0o600)).unwrap();
        assert_eq!(
            shield_input(fifo.to_str().unwrap(), &mut untouched),
            Err("file_unreadable"),
            "reason: host_fifo"
        );
        // a link is not followed (3e53b N1), even to a file that reads
        let link = d.join("link");
        std::os::unix::fs::symlink(&f, &link).unwrap();
        assert_eq!(
            shield_input(link.to_str().unwrap(), &mut untouched),
            Err("file_unreadable"),
            "reason: host_link"
        );
        assert_eq!(
            shield_input(d.join("none").to_str().unwrap(), &mut untouched),
            Err("file_unreadable"),
            "reason: host_missing"
        );
        fs::write(&f, vec![b'#'; max + 1]).unwrap();
        assert_eq!(
            shield_input(f.to_str().unwrap(), &mut untouched),
            Err("file_too_large"),
            "reason: host_over_max"
        );
        let _ = fs::remove_dir_all(&d);
        // not read: rc 3, the input named, the tables and the entry not looked at
        for (read, what) in [
            (Err("file_too_large"), "file_too_large"),
            (Ok(vec![0xff, 0xfe, b'\n']), "file_not_text"),
        ] {
            let (doc, rc) =
                shield_file_body("-", read, || panic!("reason: tables_read"), &mut NoRunner)
                    .unwrap();
            assert_eq!(rc, 3, "reason: not_read_rc3 {doc}");
            assert_eq!(doc["file"], "-", "reason: not_read_named");
            assert_eq!(doc["ok"], false, "reason: not_read_not_ok");
            assert_eq!(doc["found"][0], what, "reason: not_read_word");
        }
        // read: the text's findings, the input named with its sha256, the health policy live's
        struct Gone;
        impl crate::sitecreatecmd::Runner for Gone {
            fn run(&mut self, argv: &[String]) -> Result<String, String> {
                let a = argv.join(" ");
                assert!(
                    !a.contains("/etc/caddy/Caddyfile"),
                    "reason: file_live_read {a}"
                );
                Err("no".to_owned())
            }
        }
        let (doc, rc) = shield_file_body(
            "-",
            Ok(text.as_bytes().to_vec()),
            || Some(Vec::new()),
            &mut Gone,
        )
        .unwrap();
        assert_eq!(rc, 1, "reason: read_found_rc1 {doc}");
        assert_eq!(doc["file"], "-", "reason: read_named");
        assert_eq!(doc["health_from"], "live", "reason: read_health_live");
        assert_eq!(doc["bytes"], text.len(), "reason: read_bytes");
        assert_eq!(
            doc["sha256"], "be783a07b90863cf1df1345c8add0681bed72793cba75822d7ce0fcb824abbb7",
            "reason: read_sha256"
        );
        assert!(
            doc["found"]
                .as_array()
                .is_some_and(|f| f.iter().any(|x| x == "adapt unreadable")),
            "reason: read_adapt_unreadable {doc}"
        );
        assert!(
            shield_file_body("-", Ok(text.as_bytes().to_vec()), || None, &mut Gone).is_err(),
            "reason: read_tables_unread_err"
        );
    }

    /// 3e53b M4 / ebab8 12:14: `edge shield --apply` and `--check` take the host lock first;
    /// held by another live operation ⇒ refused with "nothing was changed", the tables not
    /// read, the entry not looked at, the holder's lock file as it was.
    #[test]
    fn shield_is_refused_while_another_operation_holds_the_host_lock() {
        let d = std::env::temp_dir().join(format!(
            "aib-edgecmd-shieldlock-{}-{}",
            std::process::id(),
            crate::probe::unix_now()
        ));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("proc/4242")).unwrap();
        fs::create_dir_all(d.join("proc/5151")).unwrap();
        let filler = (3..22).map(|i| i.to_string()).collect::<Vec<_>>().join(" ");
        fs::write(
            d.join("proc/4242/stat"),
            format!("4242 (aib-cloud-host) {filler} 77 0 0\n"),
        )
        .unwrap();
        fs::write(
            d.join("proc/5151/stat"),
            format!("5151 (aib-cloud-host) {filler} 88 0 0\n"),
        )
        .unwrap();
        let boot = "0f0e0d0c-0b0a-4908-8706-050403020100";
        fs::write(d.join("boot_id"), format!("{boot}\n")).unwrap();
        let p = crate::opstore::LockPaths {
            lock: d.join("host.lock"),
            proc_root: d.join("proc"),
            boot_id: d.join("boot_id"),
        };
        let held = format!(
            "{{\"op\":\"20261110T120000Z-0a0b0c0d\",\"pid\":4242,\"start_time\":77,\"boot_id\":\"{boot}\"}}\n"
        );
        fs::write(&p.lock, &held).unwrap();
        for apply in [true, false] {
            let mut read = false;
            let r = shield_run(
                apply,
                (&p, "20261110T120100Z-1a1b1c1d", 5151),
                || {
                    read = true;
                    Some(Vec::new())
                },
                &mut NoRunner,
            );
            assert!(
                !read && r.as_ref().is_err_and(|e| e.contains("nothing was changed")),
                "reason: shield_not_refused_while_locked apply={apply} {r:?}"
            );
            assert_eq!(
                fs::read_to_string(&p.lock).unwrap(),
                held,
                "reason: shield_lock_holder_kept"
            );
        }
        let _ = fs::remove_dir_all(&d);
    }

    /// A fetch that answers from a string and counts its calls.
    struct Fake(Result<String, String>, usize);

    impl Fetch for Fake {
        fn get(&mut self, url: &str) -> Result<String, String> {
            assert_eq!(url, cfonly::SOURCE_URL);
            self.1 += 1;
            self.0.clone()
        }
    }

    /// A list in the documentation ranges: tests never carry a real address.
    const SAMPLE: &str = "192.0.2.0/24\n198.51.100.0/24\n";
    const EDGE_FW: &str = "[OPTIONS]\nenable: 1\n\n[RULES]\nGROUP ez2-edge-v1\n";

    const EDGE_CFG: &str =
        "hostname: edge\nnet0: name=eth0,bridge=vmbr1,firewall=1\nunprivileged: 1\n";
    const CLUSTER: &str = "[OPTIONS]\nenable: 1\npolicy_in: DROP\n";

    fn facts(fw: &str) -> EdgeFacts {
        EdgeFacts {
            fw: Some(fw.to_owned()),
            pct_config: Some(EDGE_CFG.to_owned()),
            cluster_fw: Some(CLUSTER.to_owned()),
        }
    }

    const PLAN: CfOpts = CfOpts {
        builtin: false,
        check: false,
        accept_diff: true,
    };
    const CHECK: CfOpts = CfOpts {
        builtin: false,
        check: true,
        accept_diff: false,
    };

    #[test]
    fn a_fetched_list_is_checked_and_its_change_shown() {
        let mut f = Fake(Ok(SAMPLE.into()), 0);
        let (doc, rc) = cf_only(&mut f, PLAN, &facts(EDGE_FW)).unwrap();
        assert_eq!((rc, f.1), (0, 1));
        assert_eq!(
            doc["added_to_builtin"],
            json!(["192.0.2.0/24", "198.51.100.0/24"])
        );
        assert_eq!(doc["dropped_from_builtin"].as_array().unwrap().len(), 15);
        assert_eq!(doc["found_now"], json!(["set_missing", "rules_not_first"]));
        assert!(doc["notes"][0]
            .as_str()
            .unwrap()
            .contains("PVEFW-101-ez2-cloudflare-v4"));
        let text = doc["steps"][0]["text"].as_str().unwrap();
        // the planned file read back with --check is clean
        let mut again = Fake(Ok(SAMPLE.into()), 0);
        assert_eq!(cf_only(&mut again, CHECK, &facts(text)).unwrap().1, 0);
        assert_eq!(cf_only(&mut again, CHECK, &facts(EDGE_FW)).unwrap().1, 1);
        // a clean file behind a card without the firewall is not ok (c477a M1)
        let mut open = facts(text);
        open.pct_config = Some(format!("{EDGE_CFG}net1: name=eth1,bridge=vmbr0\n"));
        let (doc, rc) = cf_only(&mut again, CHECK, &open).unwrap();
        assert_eq!((rc, doc["found"].clone()), (1, json!(["nic_firewall_off"])));
        // not clean: the plan A note is the last word (ebab8 12-03 12:55); clean: no note
        assert_eq!(
            doc["note"],
            json!(ROUTE_A_NOTE),
            "reason: note_when_not_clean"
        );
        let (clean, rc) = cf_only(&mut again, CHECK, &facts(text)).unwrap();
        assert_eq!(
            (rc, clean.get("note")),
            (0, None),
            "reason: no_note_when_clean"
        );
        // the built-in list never fetches
        let mut none = Fake(Err("offline".into()), 0);
        let builtin = CfOpts {
            builtin: true,
            ..CfOpts::default()
        };
        assert_eq!(cf_only(&mut none, builtin, &facts(EDGE_FW)).unwrap().1, 0);
        assert_eq!(none.1, 0);
        // no firewall file of the edge: no plan, a reason
        let mut gone = facts(EDGE_FW);
        gone.fw = None;
        assert!(cf_only(&mut none, builtin, &gone).is_err());
    }

    #[test]
    fn a_changed_list_needs_accept_diff() {
        let mut f = Fake(Ok(SAMPLE.into()), 0);
        let (doc, rc) = cf_only(&mut f, CfOpts::default(), &facts(EDGE_FW)).unwrap();
        assert_eq!(rc, 2);
        assert_eq!(doc["needs_ack"], json!(true));
        assert!(doc.get("steps").is_none() && doc["refused"].is_string());
        // the built-in list has nothing to accept
        let builtin = CfOpts {
            builtin: true,
            ..CfOpts::default()
        };
        let (doc, rc) = cf_only(&mut f, builtin, &facts(EDGE_FW)).unwrap();
        assert_eq!((rc, doc["needs_ack"].clone()), (0, json!(false)));
        assert!(doc["steps"].is_array());
    }

    #[test]
    fn a_bad_or_missing_fetch_is_refused_not_replaced() {
        for answer in [
            Ok(String::new()),
            Ok("0.0.0.0/0\n".into()),
            Ok("<html>".into()),
            Err("timeout".into()),
        ] {
            let mut f = Fake(answer, 0);
            assert!(cf_only(&mut f, PLAN, &facts(EDGE_FW)).is_err());
        }
    }

    #[test]
    fn dig_output() {
        assert_eq!(dig_lines("203.0.113.10\n"), Some(vec!["203.0.113.10"]));
        assert_eq!(dig_lines(""), Some(Vec::new()));
        // a resolver error is not an empty answer
        assert_eq!(
            dig_lines(";; communications error to 192.0.2.53#53: timed out\n"),
            None
        );
        assert_eq!(
            dig_lines("203.0.113.10\n;; Truncated, retrying in TCP mode.\n"),
            None
        );
        // a CNAME chain: names first, then the addresses
        let lines = dig_lines("shops.example.net.\nedge.example.net.\n203.0.113.10\n").unwrap();
        assert_eq!(addresses(&lines), ["203.0.113.10"]);
        // a CNAME that leads nowhere is "no A record"
        assert!(addresses(&dig_lines("gone.example.net.\n").unwrap()).is_empty());
    }

    #[test]
    fn caa_output_and_where_it_is_looked_for() {
        let lines = dig_lines(
            "0 issue \"letsencrypt.org\"\n0 iodef \"mailto:x@example.test\"\n128 issuewild \";\"\n",
        )
        .unwrap();
        assert_eq!(
            caa_records(&lines),
            [
                "issue \"letsencrypt.org\"",
                "iodef \"mailto:x@example.test\"",
                "issuewild \";\""
            ]
        );
        assert_eq!(
            caa_candidates("shop.a.example.test"),
            ["shop.a.example.test", "a.example.test", "example.test"]
        );
        assert_eq!(caa_candidates("example.test"), ["example.test"]);
        // what the pure check makes of it
        let dns = Dns {
            a: Some(vec!["203.0.113.10".to_owned()]),
            aaaa: Some(Vec::new()),
            caa: Some(caa_records(&lines)),
        };
        assert!(edge::preflight("shop.example.test", &dns, "203.0.113.10", CA).is_empty());
    }

    #[test]
    fn usage_and_gates() {
        let args = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert!(cmd(&args(&[])).is_err());
        assert!(cmd(&args(&["domain"])).is_err());
        assert!(cmd(&args(&["domain", "preflight", "shop.example.test"]))
            .unwrap_err()
            .contains("--ip"));
        assert!(cmd(&args(&[
            "domain",
            "preflight",
            "x.test",
            "--ip",
            "not-an-ip"
        ]))
        .is_err());
        // add / rm change nothing: without --plan they refuse before reading anything
        for sub in ["add", "rm"] {
            let err = cmd(&args(&[
                "domain",
                sub,
                "site2",
                "shop.example.test",
                "--ip",
                "203.0.113.10",
            ]))
            .unwrap_err();
            assert!(err.contains("only --plan"), "{err}");
        }
        assert!(cmd(&args(&["domain", "add", "site2", "--plan"])).is_err());
        assert!(cmd(&args(&["domain", "purge", "site2", "x.test", "--plan"])).is_err());
        // a name that is not a domain name is not ready, whatever DNS says (no lookup made
        // can turn it into one)
        assert_eq!(
            cmd(&args(&[
                "domain",
                "preflight",
                "*.example.test",
                "--ip",
                "203.0.113.10"
            ])),
            Ok(1)
        );
    }
}
