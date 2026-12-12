// SPDX-License-Identifier: Apache-2.0
//! `aib-cloud-host customer --site <code> | --tenant <id> --roles <role,…>` — the one
//! command a customer's key reaches. A key is bound to one site or to a customer (all of
//! that tenant's sites, or with `--sites a,b` the listed ones of them); its roles are
//! Ez2.PAGE's (`aib_cloud::customer::Role`). The lines for a customer's keys are written
//! from that customer's roster (`aib_cloud::roster`).
//!
//! Originally:
//! (4.4.1 §1; request grammar: `aib_cloud::customer`). It is meant to be the forced
//! command of that key's entry, with the site code written there by us:
//!
//! ```text
//! command="/usr/local/sbin/aib-cloud-host customer --site site2 --roles editor,publisher,analyst",restrict ssh-ed25519 AAAA… customer
//! ```
//!
//! What the customer typed arrives in `SSH_ORIGINAL_COMMAND`. It is parsed as data, never
//! run; the site is the one on our side of the entry, never one the customer names.
//!
//! Available now: `status` (the site's own checks, no host checks; only the checks and
//! codes `aib_cloud::customer::status_view` names are shown, the rest is one
//! `provider_check` row), `logs` (bounded, masked, the host's name, addresses and paths
//! hidden; `logs wp` is WordPress's own `debug.log`, parsed but not listed yet) and
//! `login-link` (a one-time link for the site's first administrator, standard output
//! alone; `loginlink::customer_link`). `php-reload`, `restart` and `backup` parse but answer "not available yet":
//! the first two change something and wait for the operation journal and the host lock.
//!
//! A customer key (`--tenant`, every site of the customer, owner or admin) may open a site:
//! `site create <domain> [blank]` answers the new site's code and `opening` at once, and the
//! opening goes on in the background ([`crate::sitecreaterun`]); `site <code> status`
//! answers the step it reached until the site is live, then the site's own checks.
//! Refusals are fixed words: `already_opening`, `domain_taken`, `quota_exceeded`;
//! anything of ours that stops it is `unavailable` (exit 3).
//!
//! Every line asks the stopped list first (DESIGN-card-revoke r4 §3f): a list that does not
//! read refuses everyone (`unavailable`, 3); a member with a `member` line, or a key
//! (`--key <64 hex>`, written in the entry) with an `entry` line at its tenant, is refused
//! (`refused`, 2) whatever it asks. In this release a line without `--member` or `--key` is
//! still let through; the next one refuses it.
//!
//! Exit status: as `site verify` for `status`; 0 for `logs`; 2 a refused request;
//! 4 not available yet; 3 could not be done. `logs` for a quarantined site is not run
//! inside the CT: it answers the neutral word `provider_check` and exits 3, the same as
//! when the site's state cannot be read (Andy 11-10: neutral, as `status`).

use std::process::Command;
use std::time::Duration;

use aib_cloud::customer::{
    parse_owner_request, parse_request, parse_roles, OwnerRequest, Request, Role,
};
use aib_cloud::site::spec_from_record;
use aib_cloud::svc;
use aib_cloud::verify;
use serde_json::{json, Value};

use crate::probe::{run_capture, run_capture_bounded};
use crate::quarantinecmd::load_spec;
use crate::sitecreaterun::{Asked, HostOpener, Opener};
use crate::stoplist::Stopped;

const RECORDS: &str = "/var/lib/ez2-cloud/sites";
const FIREWALL_DIR: &str = "/etc/pve/firewall";
/// The host's own list of words a site's log must not carry out (its addresses, the
/// provider's name): one per line, root's, kept on the host and never in this repository.
pub(crate) const HIDE_WORDS: &str = "/etc/ez2-cloud/hide-words";
pub(crate) const HOSTNAME: &str = "/etc/hostname";

/// What of the host is hidden from a site's log (`aib_cloud::svc::HostHide`), from the
/// host's short name (`/etc/hostname`), its full name (`hostname -f`, when it answers)
/// and its list as read. `None` — and so no log — when the short name could not be
/// read, or the list exists but could not be: a log that might name the host is not sent
/// (E6). Without the full name the short one still does (33e28 L3); a host without a
/// list only hides its names, the CT's number and its own paths.
pub(crate) fn host_hide(
    hostname: Option<&str>,
    full: Option<&str>,
    list: Result<Option<&str>, ()>,
    ct: u32,
) -> Option<svc::HostHide> {
    let name = hostname.map(str::trim).filter(|n| !n.is_empty())?;
    let list = list.ok()?.unwrap_or("");
    let full = full.map(str::trim).filter(|n| !n.is_empty());
    Some(svc::HostHide::new(&svc::host_names(name, full), list, ct))
}

/// The lines of a site's log that are sent: at most `wanted`, each through
/// `aib_cloud::svc::send_line` (secrets masked, the host hidden, then cut). `None` — no
/// line at all — when what to hide is not known.
fn log_view(out: &str, wanted: usize, hide: Option<&svc::HostHide>) -> Option<Vec<String>> {
    let hide = hide?;
    Some(
        out.lines()
            .take(wanted)
            .map(|l| svc::send_line(l, hide))
            .collect(),
    )
}

pub(crate) fn read_host_hide(ct: u32) -> Option<svc::HostHide> {
    let name = std::fs::read_to_string(HOSTNAME).ok();
    let mut cmd = Command::new("hostname");
    cmd.arg("-f").env("LC_ALL", "C");
    let full = run_capture(&mut cmd, Duration::from_secs(5)).ok();
    let list = match std::fs::read_to_string(HIDE_WORDS) {
        Ok(t) => Ok(Some(t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(()),
    };
    host_hide(
        name.as_deref(),
        full.as_deref(),
        list.as_ref().map(Option::as_deref).map_err(|_| ()),
        ct,
    )
}

/// Whether a customer's `logs` request may enter their CT.
#[derive(Debug, PartialEq, Eq)]
enum LogsGate {
    /// The site is in normal service.
    Go,
    /// The site is quarantined: its logs are read by us from the host, not handed out
    /// by running a program inside a CT that may be under someone else's control
    /// (33e28, #631 seg. 5 L2). Andy 11-10: the customer is told in neutral words, the
    /// same as `status` — `provider_check`, nothing about a quarantine.
    Quarantined,
    /// The CT's firewall file could not be read, so which of the two is not known. That
    /// is not a reason to go in.
    Unknown,
}

fn logs_gate(ct_fw: Option<&str>) -> LogsGate {
    match ct_fw {
        None => LogsGate::Unknown,
        Some(fw) if aib_cloud::quarantine::is_quarantined(fw) => LogsGate::Quarantined,
        Some(_) => LogsGate::Go,
    }
}

/// Whether a program may be run in the container for its customer ([`LogsGate::Go`]).
pub(crate) fn may_enter(ct: u32) -> bool {
    let fw = std::fs::read_to_string(format!("{FIREWALL_DIR}/{ct}.fw")).ok();
    logs_gate(fw.as_deref()) == LogsGate::Go
}

/// Answer one request for one site. `line` is what the customer sent.
pub fn answer(site: &str, records: &str, line: &str, roles: &[Role]) -> u8 {
    let request = match parse_request(line) {
        Ok(r) => r,
        Err(why) => {
            // a fixed word: what was sent is not echoed
            eprintln!("refused: {}", why.as_str());
            // only what is offered is listed (Andy 11-10: the rest stays hidden)
            eprintln!("requests: status | logs <nginx|php|db> [lines N] [minutes N] | login-link");
            return 2;
        }
    };
    serve(site, records, request, roles)
}

/// Whether any of the key's roles may do what the request is (the table is Ez2.PAGE's:
/// `aib_cloud::customer::Role::may`).
fn permitted(roles: &[Role], request: Request) -> bool {
    roles.iter().any(|r| r.may(request.operation()))
}

/// Answer one parsed request for one site, for a key with these roles.
fn serve(site: &str, records: &str, request: Request, roles: &[Role]) -> u8 {
    if !permitted(roles, request) {
        eprintln!("refused: role_forbidden");
        return 2;
    }
    match request {
        Request::Status => {
            let path = std::path::PathBuf::from(format!("{records}/{site}.json"));
            let (name, _, results) = crate::siteverify::site_checks(&path);
            // the customer's view: a whitelist of checks and codes (aib_cloud::customer)
            println!(
                "{}",
                aib_cloud::customer::status_view(Some(&name), &results)
            );
            verify::exit_code(&results)
        }
        Request::Logs {
            source,
            lines,
            minutes,
        } => {
            let Ok(spec) = load_spec(site, records) else {
                eprintln!("could not read the site record");
                return 3;
            };
            // nothing is run inside a quarantined CT for its customer (Andy 11-10)
            let ct_fw = std::fs::read_to_string(format!("{FIREWALL_DIR}/{}.fw", spec.ct)).ok();
            // Either way the customer is told the same neutral word `status` uses, with
            // the same exit status: a quarantine is not announced to whoever holds the key.
            if logs_gate(ct_fw.as_deref()) != LogsGate::Go {
                eprintln!("provider_check");
                return 3;
            }
            let Ok(argv) = svc::logs_argv(&spec, source, lines, minutes) else {
                eprintln!("could not read the site record");
                return 3;
            };
            let hide = read_host_hide(spec.ct);
            let mut cmd = Command::new(&argv[0]);
            cmd.args(&argv[1..]).env("LC_ALL", "C");
            // the host counts bytes and lines itself: what prints the log runs in the CT
            let wanted = usize::try_from(lines).unwrap_or(usize::MAX);
            match run_capture_bounded(&mut cmd, Duration::from_secs(30), svc::log_bytes_max(lines))
            {
                Ok((out, more)) => {
                    let Some(sent) = log_view(&out, wanted, hide.as_ref()) else {
                        eprintln!("could not read the log");
                        return 3;
                    };
                    for line in sent {
                        println!("{line}");
                    }
                    if more || out.lines().count() > wanted {
                        eprintln!("output cut at the limit");
                    }
                    0
                }
                Err(_) => {
                    eprintln!("could not read the log");
                    3
                }
            }
        }
        Request::LoginLink => {
            let Ok(spec) = load_spec(site, records) else {
                eprintln!("could not read the site record");
                return 3;
            };
            // nothing is run inside a quarantined CT for its customer, as for `logs`; the
            // same neutral word
            let ct_fw = std::fs::read_to_string(format!("{FIREWALL_DIR}/{}.fw", spec.ct)).ok();
            if logs_gate(ct_fw.as_deref()) != LogsGate::Go {
                eprintln!("provider_check");
                return 3;
            }
            let mut paths = crate::sitecreatecmd::HostPaths::host();
            paths.records = std::path::PathBuf::from(records);
            let link = crate::opstore::OpPlace::host().and_then(|place| {
                crate::loginlink::customer_link(
                    &place,
                    &paths,
                    site,
                    &mut crate::sitecreatecmd::HostRunner,
                )
            });
            match link {
                // standard output is the link alone; nothing of it goes anywhere else
                Ok(url) => {
                    println!("{url}");
                    0
                }
                // why stays on the host: the customer reads one word
                Err(_) => {
                    eprintln!("unavailable");
                    3
                }
            }
        }
        // E10 7.6: hidden until its wording is settled (customer::Request::offered)
        Request::CacheFlush => {
            let Ok(spec) = load_spec(site, records) else {
                eprintln!("could not read the site record");
                return 3;
            };
            // nothing is run inside a quarantined CT for its customer, as for `logs`; the
            // same neutral word
            let ct_fw = std::fs::read_to_string(format!("{FIREWALL_DIR}/{}.fw", spec.ct)).ok();
            if logs_gate(ct_fw.as_deref()) != LogsGate::Go {
                eprintln!("provider_check");
                return 3;
            }
            let mut paths = crate::sitecreatecmd::HostPaths::host();
            paths.records = std::path::PathBuf::from(records);
            let done = crate::opstore::OpPlace::host().and_then(|place| {
                crate::cachecmd::customer_clear(
                    &place,
                    &paths,
                    site,
                    &mut crate::sitecreatecmd::HostRunner,
                )
            });
            match done {
                // what each part did, as fixed words
                Ok(cleared) => {
                    println!("{}", cleared.to_json());
                    cleared.exit()
                }
                // why stays on the host: the customer reads one word
                Err(_) => {
                    eprintln!("unavailable");
                    3
                }
            }
        }
        Request::PhpReload | Request::Restart | Request::Backup => {
            eprintln!("not available yet");
            4
        }
    }
}

/// What [`tenant_sites`] read: the tenant's sites, and the records of the folder that did not
/// read at all, by file name (whose they are cannot be told).
#[derive(Debug, Default)]
struct Found {
    sites: Vec<(String, Value)>,
    /// For the host's own journal only ([`note_unread`]): never in an answer, which says how
    /// many (DESIGN-site-seat-read-by-card r2 §8, aeb5c r2 L4).
    unread: Vec<String>,
}

/// The sites whose record names `tenant` outright, as (site code, record); with a `scope`
/// (the key's `--sites` list), only those of them the list names. The record decides, the
/// list only narrows: a code in the list whose record names another tenant, or none, is
/// not this key's, so a mistyped entry cannot reach someone else's site.
///
/// A record that does not read at all (not text, not JSON) names nobody it can be told to be
/// of, so it is passed over and counted, never in the way of every other customer
/// (DESIGN-site-seat-read-by-card r2 §8: one customer's broken file stopped every customer's
/// every request); the answer says how many, so a list is never short without saying so. A
/// record that reads and names this tenant but is not a site's is an error: leaving it out
/// would hide the site from its owner. An unreadable folder is an error.
fn tenant_sites(tenant: &str, scope: Option<&[&str]>, records: &str) -> Result<Found, String> {
    let mut out = Found::default();
    for entry in std::fs::read_dir(records).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().is_none_or(|x| x != "json") {
            continue;
        }
        let rec = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok());
        let Some(rec) = rec else {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
            out.unread.push(name.unwrap_or_default());
            continue;
        };
        // only a tenant the record names outright: a record without one has no tenant
        if aib_cloud::site::record_tenant(&rec) == Some(tenant) {
            let spec = spec_from_record(&rec).map_err(|e| e.to_string())?;
            if scope.is_none_or(|list| list.contains(&spec.code.as_str())) {
                out.sites.push((spec.code, rec));
            }
        }
    }
    out.sites.sort_by(|a, b| a.0.cmp(&b.0));
    out.unread.sort();
    Ok(out)
}

/// [`tenant_sites`], each record that did not read named in the host's journal.
fn read_sites(tenant: &str, scope: Option<&[&str]>, records: &str) -> Result<Found, String> {
    let found = tenant_sites(tenant, scope, records)?;
    note_unread(&found.unread);
    Ok(found)
}

/// The records that did not read, in the host's own journal (the file name is a site's code,
/// never a value); a test does not write the host's journal.
fn note_unread(names: &[String]) {
    #[cfg(not(test))]
    for name in names {
        crate::gate::journal_as("ez2-customer", &format!("site record did not read: {name}"));
    }
    #[cfg(test)]
    let _ = names;
}

/// The answer to `sites`: each site's code and hosts, and how many records of the host did not
/// read (`unread`, 0 too: a list short of them says so).
fn sites_view(tenant: &str, sites: &[(String, Value)], unread: usize) -> Value {
    let list: Vec<Value> = sites
        .iter()
        .map(|(code, rec)| json!({ "site": code, "hosts": rec.get("hosts") }))
        .collect();
    json!({ "tenant_id": tenant, "sites": list, "unread": unread })
}

/// The key's `--sites a,b`: site codes, at least one, none twice. `None` for anything else —
/// a wrong entry is an error, never "every site".
fn parse_scope(list: &str) -> Option<Vec<&str>> {
    let codes: Vec<&str> = list.split(',').collect();
    let ok = codes.iter().all(|c| aib_cloud::site::valid_code(c))
        && codes
            .iter()
            .enumerate()
            .all(|(i, c)| !codes[..i].contains(c));
    ok.then_some(codes)
}

/// Whether a line starts with a word only a customer key's grammar has.
fn is_owner_word(line: &str) -> bool {
    matches!(
        line.split(' ').find(|w| !w.is_empty()),
        Some("sites" | "usage" | "site")
    )
}

/// What the entry answers about a site's SSH keys until the host does them: 3, as a request
/// that cannot be done here (4 is a key change put back once it does; 18992 REVIEW-pr1011 N1).
const SSH_KEY_NOT_YET: u8 = 3;

/// Answer one request of a **customer** key: every site of that tenant (or, with a scope,
/// the listed ones of them), and no other. A site that does not exist, a site that is
/// someone else's and a site outside the scope get the same answer.
pub fn answer_tenant(
    tenant: &str,
    scope: Option<&[&str]>,
    records: &str,
    line: &str,
    roles: &[Role],
) -> u8 {
    answer_tenant_with(tenant, scope, records, line, roles, &mut HostOpener)
}

/// `site <site> status` for a host card, whose site [`crate::cardcall`] has already found in the
/// customer's table with a record naming the customer (DESIGN-site-seat-read-by-card r3 §10.1,
/// aeb5c r1 M1): only that site's record is read, never the folder, so no other record —
/// another customer's, or another of the customer's own — stands in its way.
pub fn status_of_one(tenant: &str, site: &str, records: &str, roles: &[Role]) -> u8 {
    status_of_one_with(tenant, site, records, roles, &mut HostOpener)
}

/// [`status_of_one`] with the openings asked of `opener`.
fn status_of_one_with(
    tenant: &str,
    site: &str,
    records: &str,
    roles: &[Role],
    opener: &mut impl Opener,
) -> u8 {
    if !permitted(roles, Request::Status) {
        eprintln!("refused: role_forbidden");
        return 2;
    }
    let path = std::path::Path::new(records).join(format!("{site}.json"));
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        // a site of theirs still opening has no record yet: how far the opening got
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if let Some(progress) = opener.progress(tenant, site) {
                println!("{progress}");
                return 0;
            }
            eprintln!("refused: tenant_mismatch");
            return 2;
        }
        Err(_) => {
            eprintln!("could not read the site record");
            return 3;
        }
    };
    let Ok(rec) = serde_json::from_str::<Value>(&text) else {
        eprintln!("could not read the site record");
        return 3;
    };
    // asked again here, not only where the card's table was read
    if aib_cloud::site::record_tenant(&rec) != Some(tenant) {
        eprintln!("refused: tenant_mismatch");
        return 2;
    }
    // a site that opened a moment ago: what the opened screen needs (as answer_tenant)
    if let Some(view) = opener.opened(tenant, site) {
        println!("{view}");
        return 0;
    }
    serve(site, records, Request::Status, roles)
}

/// [`answer_tenant`] with the openings asked of `opener` (tests hand in their own).
fn answer_tenant_with(
    tenant: &str,
    scope: Option<&[&str]>,
    records: &str,
    line: &str,
    roles: &[Role],
    opener: &mut impl Opener,
) -> u8 {
    // a list of one site: that member need not name it (4.5 section 4). The line is still
    // a customer key's line afterwards, so the record is asked whose the site is.
    let named;
    let line = match scope {
        Some([only]) if !is_owner_word(line) && !line.trim().is_empty() => {
            named = format!("site {only} {line}");
            named.as_str()
        }
        _ => line,
    };
    let request = match parse_owner_request(line) {
        Ok(r) => r,
        Err(why) => {
            eprintln!("refused: {}", why.as_str());
            eprintln!("requests: sites | usage | site create <domain> [blank] | site <code> status | site <code> logs <nginx|php|db> [lines N] [minutes N] | site <code> login-link");
            // `site <code> domain check|add <name>` is not listed until the host can do it
            // (Andy 11-10: what is not open is not shown)
            return 2;
        }
    };
    if let OwnerRequest::Site { site, request } = request {
        // the role is checked first: a key that may not ask learns nothing about the site
        if !permitted(roles, request) {
            eprintln!("refused: role_forbidden");
            return 2;
        }
        let Ok(Found { sites, .. }) = read_sites(tenant, scope, records) else {
            eprintln!("could not read the site records");
            return 3;
        };
        // a site of theirs that opened a moment ago: its status says so, with what the
        // opened screen needs (f1fae 11-12, E1 N1), until it reads as any site's
        if request == Request::Status && sites.iter().any(|(code, _)| code == site) {
            if let Some(view) = opener.opened(tenant, site) {
                println!("{view}");
                return 0;
            }
        }
        if !sites.iter().any(|(code, _)| code == site) {
            // a site of theirs still opening has no record yet: its status is how far the
            // opening got (the same refusal as any other code when it is not theirs)
            let in_scope = scope.is_none_or(|list| list.contains(&site));
            if request == Request::Status && in_scope {
                if let Some(progress) = opener.progress(tenant, site) {
                    println!("{progress}");
                    return 0;
                }
            }
            eprintln!("refused: tenant_mismatch");
            return 2;
        }
        return serve(site, records, request, roles);
    }
    if !roles.iter().any(|r| r.may(request.operation())) {
        eprintln!("refused: role_forbidden");
        return 2;
    }
    // opening a site is for a key that reaches every site of the customer: a member's
    // key for some of the sites, whatever its roles, would open a site it cannot see on
    // the owner's plan (33e28, #652 M1). The same answer as a role that may not.
    let scoped_create = matches!(request, OwnerRequest::Create { .. }) && scope.is_some();
    if scoped_create {
        eprintln!("refused: role_forbidden");
        return 2;
    }
    // the customer's opening: the code and `opening` at once, the rest in the background
    if let OwnerRequest::Create { name, blank } = request {
        return match opener.create(tenant, name, blank) {
            Asked::Opening(code) => {
                println!("{}", json!({ "site": code, "state": "opening" }));
                0
            }
            Asked::Refused(word, own) => {
                // their own opening of that domain: its code, to follow it
                if let Some(code) = own {
                    println!("{}", json!({ "site": code, "state": "opening" }));
                }
                eprintln!("refused: {word}");
                2
            }
            Asked::Unavailable => {
                eprintln!("unavailable");
                3
            }
        };
    }
    // a site's domains parse and are checked against the roles, and nothing is done yet
    // (PLAN-customer-site-create: the binding comes with the part that does it). The role
    // came first: a key that may not ask learns nothing, not even whether the site named
    // is the customer's.
    let coming_later = matches!(request, OwnerRequest::Domain { .. });
    if coming_later {
        eprintln!("not available yet");
        return 4;
    }
    let Ok(Found { sites, unread }) = read_sites(tenant, scope, records) else {
        eprintln!("could not read the site records");
        return 3;
    };
    // the whole host's count, the same for every customer: a number, never a name (afb95 r2 N2)
    let unread = unread.len();
    // customer SSH keys (P4-a): the role came first, then whose the site is (the same
    // refusal as any other site); what the host does with them comes with the request
    // store and the asking member (DESIGN-p4a-entry r0), until then nothing is done: 3 as
    // the other requests that cannot be done here, as 4 is a key change put back once
    // they are (18992 REVIEW-pr1011 N1)
    if let OwnerRequest::SshKey { site, .. } = request {
        let theirs = sites.iter().any(|(code, _)| code == site);
        if !theirs {
            eprintln!("refused: tenant_mismatch");
            return 2;
        }
        eprintln!("not available yet");
        return SSH_KEY_NOT_YET;
    }
    match request {
        OwnerRequest::Sites => {
            println!("{}", sites_view(tenant, &sites, unread));
            0
        }
        OwnerRequest::Usage => {
            // what the sites are allowed, added up against the plan; what they really use
            // is `site usage` on the host and is not measured for this answer yet
            let mut held = (0u64, 0u64, 0u64);
            for (_, rec) in &sites {
                if let Ok(spec) = spec_from_record(rec) {
                    held.0 += u64::from(spec.limits.cpulimit_x100);
                    held.1 += u64::from(spec.limits.memory_mb);
                }
                held.2 += rec
                    .get("disk_gb")
                    .and_then(Value::as_u64)
                    .unwrap_or(u64::from(aib_cloud::site::START_DISK_GB));
            }
            let plan = aib_cloud::arc::PLAN;
            println!(
                "{}",
                json!({
                    "tenant_id": tenant, "sites": sites.len(), "measured": false, "unread": unread,
                    "plan": { "cores": plan.cores, "memory_mb": plan.memory_mb, "disk_gb": plan.disk_gb },
                    "limits_total": { "cpu_x100": held.0, "memory_mb": held.1, "disk_gb": held.2 },
                })
            );
            0
        }
        OwnerRequest::Site { .. }
        | OwnerRequest::Create { .. }
        | OwnerRequest::Domain { .. }
        | OwnerRequest::SshKey { .. } => 3,
    }
}

/// Whether the records directory named on the command line is taken: any, when run
/// directly (tests, an operator); through sudo only our own.
fn records_taken(under_sudo: bool, records: &str) -> bool {
    !under_sudo || records == RECORDS
}

/// What the customer sent, out of the environment sshd leaves: `SSH_ORIGINAL_COMMAND`, or
/// nothing when they sent no command (an interactive login; refused later as empty).
///
/// Through `sudo` the environment is reset, and the entry's sudoers rule has to keep
/// `SSH_ORIGINAL_COMMAND` and `SSH_CONNECTION`. If it does not, every request would arrive
/// empty and read as "you typed nothing" (33e28, #642 M1). `SSH_CONNECTION` is there for
/// every ssh session, so under sudo its absence says the variables were not kept: `None`.
fn request_line(
    original: Option<String>,
    under_sudo: bool,
    has_connection: bool,
) -> Option<String> {
    match original {
        Some(line) => Some(line),
        None if under_sudo && !has_connection => None,
        None => Some(String::new()),
    }
}

/// `customer --site <code> --roles <r,…>` or `customer --tenant <code> [--sites a,b] --roles <r,…>`:
/// the forced command of a key's entry. Which of the two, the code and the roles are
/// written there by us; a wrong entry is an error here, never a wider right.
pub fn cmd(args: &[String]) -> Result<u8, String> {
    cmd_with(args, &stopped_now)
}

/// The host's stopped list, as only root writes it.
fn stopped_now() -> Result<Stopped, String> {
    let at = crate::stoplist::Place {
        dir: std::path::Path::new(crate::stoplist::DIR),
        owner_uid: 0,
        read_policy: aib_cloud_host::site_operation_proof::read_host_policy,
        wait: &|| {},
    };
    crate::stoplist::read(&at).map_err(|b| b.word().to_owned())
}

/// `SHA256:…` of a key whose sha256 is `hex` (64 lowercase hex).
pub(crate) fn fp_of_hex(hex: &str) -> Option<String> {
    use base64::Engine as _;
    if !aib_cloud::roster::key_hex_ok(hex) {
        return None;
    }
    let raw: Option<Vec<u8>> = (0..32)
        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok())
        .collect();
    Some(format!(
        "SHA256:{}",
        base64::engine::general_purpose::STANDARD_NO_PAD.encode(raw?)
    ))
}

/// Whether this entry line may go on: `Err((exit, word))` when not. The list is read first and
/// must read; then the member (with its tenant) and the key.
fn stop_gate(
    list: Result<Stopped, String>,
    tenant: Option<&str>,
    member: Option<&str>,
    key: Option<&str>,
) -> Result<(), (u8, &'static str)> {
    let list = list.map_err(|_| (3, "unavailable"))?;
    let Some(tenant) = tenant else {
        // a key of one site names no tenant: only the list's reading is asked of it here
        return Ok(());
    };
    line_gate(&list, tenant, member, key)
}

/// The rule of [`stop_gate`] once the list reads, for a line at `tenant`: the member it names
/// stopped there, or the key it names, refuses it. A stop of a computer asks it of every line
/// left in the entry's key file (afb95 REVIEW 0e6a93df0b L1), so both say the same.
pub(crate) fn line_gate(
    list: &Stopped,
    tenant: &str,
    member: Option<&str>,
    key: Option<&str>,
) -> Result<(), (u8, &'static str)> {
    if member.is_some_and(|m| list.member(tenant, m)) {
        return Err((2, "refused"));
    }
    match key.map(fp_of_hex) {
        Some(None) => Err((2, "refused")),
        Some(Some(fp)) if list.entry_key(tenant, &fp) => Err((2, "refused")),
        _ => Ok(()),
    }
}

/// [`cmd`] with the stopped list read by `stopped`.
fn cmd_with(args: &[String], stopped: &dyn Fn() -> Result<Stopped, String>) -> Result<u8, String> {
    let (mut site, mut tenant, mut roles) = (None::<&str>, None::<&str>, None::<&str>);
    let mut member = None::<&str>;
    let mut key = None::<&str>;
    let mut scope = None::<&str>;
    let mut records = RECORDS.to_owned();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--site" => site = Some(it.next().ok_or("--site needs a site code")?.as_str()),
            "--tenant" => tenant = Some(it.next().ok_or("--tenant needs a tenant id")?.as_str()),
            "--sites" => scope = Some(it.next().ok_or("--sites needs a list")?.as_str()),
            "--roles" => roles = Some(it.next().ok_or("--roles needs a list")?.as_str()),
            // given twice, neither is taken (aeb5c N1 on #1010: not the last one silently)
            "--member" if member.is_some() => return Err("--member given twice".to_owned()),
            "--member" => member = Some(it.next().ok_or("--member needs an id")?.as_str()),
            "--key" if key.is_some() => return Err("--key given twice".to_owned()),
            "--key" => key = Some(it.next().ok_or("--key needs a sha256")?.as_str()),
            "--records" => records = it.next().ok_or("--records needs a dir")?.clone(),
            // anything else on our side of the entry is a mistake in the entry itself
            other => return Err(format!("unknown argument {other}")),
        }
    }
    // who the key's member is, written by us in the entry (P4-a); the ssh-key commands read it
    if member.is_some_and(|m| !aib_cloud::site::valid_code(m)) {
        return Err("the member in the key's entry is not valid".to_owned());
    }
    // the key's sha256, written by us in the entry (DESIGN-card-revoke r4 §3f)
    if key.is_some_and(|k| !aib_cloud::roster::key_hex_ok(k)) {
        return Err("the key in the key's entry is not valid".to_owned());
    }
    let roles = roles
        .and_then(parse_roles)
        .ok_or("customer needs --roles <role,…> (set in the key's entry)")?;
    let under_sudo = std::env::var_os("SUDO_UID").is_some();
    // the records directory is ours to name, never the caller's: through sudo this runs as
    // root, and a directory of someone's own making would hand them any CT (33e28, #642 L2)
    if !records_taken(under_sudo, &records) {
        return Err("--records is not taken through sudo".to_owned());
    }
    let Some(line) = request_line(
        std::env::var("SSH_ORIGINAL_COMMAND").ok(),
        under_sudo,
        std::env::var_os("SSH_CONNECTION").is_some(),
    ) else {
        // a fixed word: this is our set-up, not something the customer typed
        eprintln!("entry is not set up");
        return Ok(3);
    };
    let scope = match scope {
        None => None,
        Some(_) if tenant.is_none() => return Err("--sites goes with --tenant".to_owned()),
        Some(list) => Some(parse_scope(list).ok_or("--sites is not a list of site codes")?),
    };
    // a mistake in the entry itself is said as one before the list is read: every way on from
    // here with a good site or tenant code asks the list, the others all end in an error below
    let code_ok = match (site, tenant) {
        (Some(c), None) | (None, Some(c)) => aib_cloud::site::valid_code(c),
        _ => false,
    };
    if code_ok {
        if let Err((rc, word)) = stop_gate(stopped(), tenant, member, key) {
            // the same word whatever was asked: a stop is not explained to the one stopped
            eprintln!("{word}");
            return Ok(rc);
        }
    }
    match (site, tenant) {
        (Some(code), None) if aib_cloud::site::valid_code(code) => {
            Ok(answer(code, &records, &line, &roles))
        }
        (None, Some(code)) if aib_cloud::site::valid_code(code) => Ok(answer_tenant(
            code,
            scope.as_deref(),
            &records,
            &line,
            &roles,
        )),
        (Some(_), Some(_)) => Err("customer takes --site or --tenant, not both".to_owned()),
        (None, None) => Err(
            "customer needs --site <code> or --tenant <id> (set in the key's entry, not by the customer)"
                .to_owned(),
        ),
        _ => Err("the code in the key's entry is not valid".to_owned()),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    const ALL: &[Role] = &[Role::Owner];

    /// E6: a log that might name the host is not sent. Without the host's name, or with a
    /// list that exists but could not be read, there is no log at all; a host without a
    /// list still hides its name and the CT's number.
    /// DESIGN-card-revoke r4 §3f, tests 4, 5, 12, 13: the list unread refuses everyone; a member
    /// or a key on it is refused at its tenant only; in this release a line without them goes on.
    #[test]
    fn every_line_asks_the_stopped_list() {
        use crate::stoplist::tests::FP_A;
        let hex = |fp: &str| -> String {
            use base64::Engine as _;
            base64::engine::general_purpose::STANDARD_NO_PAD
                .decode(fp.strip_prefix("SHA256:").unwrap())
                .unwrap()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect()
        };
        let a = hex(FP_A);
        assert_eq!(
            fp_of_hex(&a).as_deref(),
            Some(FP_A),
            "reason: hex_round_trip"
        );
        let list = |rows: &str| -> Result<Stopped, String> {
            Stopped::parse(format!("ez2-stopped-v1\n{rows}")).ok_or_else(|| "bad".to_owned())
        };
        let on = format!("7 entry t-aaa/{FP_A} ref-1\n7 member t-aaa/m-02 ref-1\n");
        let gate =
            |t: Option<&str>, m: Option<&str>, k: Option<&str>| stop_gate(list(&on), t, m, k);
        assert_eq!(
            gate(Some("t-aaa"), Some("m-01"), Some(&a)),
            Err((2, "refused")),
            "reason: key"
        );
        assert_eq!(
            gate(Some("t-aaa"), Some("m-02"), None),
            Err((2, "refused")),
            "reason: member"
        );
        assert_eq!(
            gate(Some("t-bbb"), Some("m-02"), Some(&a)),
            Ok(()),
            "reason: other_tenant"
        );
        assert_eq!(
            gate(Some("t-aaa"), Some("m-01"), None),
            Ok(()),
            "reason: first_release"
        );
        assert_eq!(gate(None, None, None), Ok(()));
        let unread = stop_gate(Err("x".to_owned()), Some("t-aaa"), Some("m-01"), Some(&a));
        assert_eq!(
            unread,
            Err((3, "unavailable")),
            "reason: unread_refuses_all"
        );
        assert_eq!(
            stop_gate(Err("x".to_owned()), None, None, None),
            Err((3, "unavailable"))
        );
        let line = [
            "--tenant", "t-aaa", "--roles", "owner", "--member", "m-01", "--key", "ABC",
        ]
        .map(str::to_owned);
        assert!(cmd_with(&line, &|| list("")).is_err(), "reason: key_shape");
        let twice = [
            "--tenant",
            "t-aaa",
            "--roles",
            "owner",
            "--key",
            a.as_str(),
            "--key",
            a.as_str(),
        ]
        .map(str::to_owned);
        assert!(cmd_with(&twice, &|| list("")).is_err(), "reason: key_twice");
    }

    #[test]
    fn a_log_is_not_sent_unless_the_host_words_were_read() {
        assert!(host_hide(None, Some("host7.example.net"), Ok(None), 112).is_none());
        assert!(host_hide(Some("  \n"), None, Ok(None), 112).is_none());
        assert!(host_hide(Some("host7"), None, Err(()), 112).is_none());
        // without the full name the short one still does
        let h = host_hide(Some("host7\n"), None, Ok(None), 112).unwrap();
        assert_eq!(
            h.hide("on host7 ct112"),
            ("on [hidden] [hidden]".to_owned(), 2)
        );
        let h = host_hide(Some("host7"), None, Ok(Some("192.0.2.1\n")), 112).unwrap();
        assert_eq!(h.hide("from 192.0.2.1"), ("from [hidden]".to_owned(), 1));
        // the full name and its domain are hidden too
        let h = host_hide(Some("host7"), Some("host7.dc.example.net\n"), Ok(None), 112).unwrap();
        assert_eq!(
            h.hide("via host7.dc.example.net and dc.example.net"),
            ("via [hidden] and [hidden]".to_owned(), 2)
        );
    }

    /// 33e28 L2: what `serve` prints for a log is this list — every line masked and the
    /// host hidden, the host hidden before the cut, and nothing when what to hide is not
    /// known.
    #[test]
    fn every_line_of_a_log_is_masked_and_hidden_before_it_is_sent() {
        let hide = host_hide(Some("host7"), Some("host7.example.net"), Ok(None), 112);
        let mut long = "x".repeat(aib_cloud::svc::LOG_LINE_MAX - 4);
        long.push_str(" host7.example.net");
        let out = format!("password=hunter2 from host7\nok line\n{long}\nnot wanted\n");
        let sent = log_view(&out, 3, hide.as_ref()).unwrap();
        assert_eq!(sent.len(), 3);
        assert_eq!(sent[0], "password=*** from [hidden]");
        assert_eq!(sent[1], "ok line");
        assert!(
            sent[2].ends_with("x [hi"),
            "{}",
            &sent[2][sent[2].len() - 10..]
        );
        // no short name: not one line
        assert!(log_view(&out, 3, host_hide(None, None, Ok(None), 112).as_ref()).is_none());
    }

    /// The tests' host: no opening anywhere, and none may be started.
    struct NoOpening;

    impl Opener for NoOpening {
        fn create(&mut self, _: &str, _: &str, _: bool) -> Asked {
            panic!("an opening was asked for")
        }
        fn progress(&mut self, _: &str, _: &str) -> Option<Value> {
            None
        }
        fn opened(&mut self, _: &str, _: &str) -> Option<Value> {
            None
        }
    }

    /// `answer_tenant` against [`NoOpening`]: the tests never reach the host's openings.
    fn answer_tenant(
        tenant: &str,
        scope: Option<&[&str]>,
        records: &str,
        line: &str,
        roles: &[Role],
    ) -> u8 {
        answer_tenant_with(tenant, scope, records, line, roles, &mut NoOpening)
    }

    /// Answers as told and remembers what it was asked.
    struct Recorder {
        reply: Asked,
        asked: Vec<String>,
        opening: Option<(&'static str, Value)>,
        just_opened: Option<(&'static str, Value)>,
        followed: Vec<String>,
    }

    impl Recorder {
        fn new(reply: Asked) -> Self {
            Recorder {
                reply,
                asked: Vec::new(),
                opening: None,
                just_opened: None,
                followed: Vec::new(),
            }
        }
    }

    impl Opener for Recorder {
        fn create(&mut self, tenant: &str, domain: &str, blank: bool) -> Asked {
            self.asked.push(format!("{tenant} {domain} {blank}"));
            self.reply.clone()
        }
        fn progress(&mut self, tenant: &str, code: &str) -> Option<Value> {
            self.followed.push(format!("{tenant} {code}"));
            let (mine, view) = self.opening.as_ref()?;
            (*mine == code).then(|| view.clone())
        }
        fn opened(&mut self, tenant: &str, code: &str) -> Option<Value> {
            self.followed.push(format!("opened {tenant} {code}"));
            let (mine, view) = self.just_opened.as_ref()?;
            (*mine == code).then(|| view.clone())
        }
    }

    fn record(dir: &std::path::Path, site: &str, ct: u32, tenant: Option<&str>) {
        let mut rec = json!({
            "site": site, "ct": ct, "ip": format!("10.77.0.{}", ct - 100),
            "hosts": format!("{site}.example.net"), "wp": 1, "locale": "zh_TW",
            "created": "2026-11-10T01:00:00Z",
        });
        if let Some(t) = tenant {
            rec["tenant_id"] = json!(t);
        }
        std::fs::write(dir.join(format!("{site}.json")), rec.to_string()).unwrap();
    }

    /// The number of the machine in front and the template's are no site's: a customer's record
    /// with either is one that cannot be read, never a site of theirs.
    #[test]
    fn a_record_with_a_number_kept_for_the_host_is_not_a_site() {
        let dir = std::env::temp_dir().join(format!("aib-kept-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let d = dir.to_str().unwrap();
        for (ct, read) in [
            (112, true),
            (aib_cloud::site::EDGE_CT, false),
            (aib_cloud::site::TEMPLATE_CT, false),
        ] {
            let rec = json!({"site": "site2", "ct": ct, "ip": "10.77.0.12",
                "hosts": "site2.example.net", "wp": 1, "tenant_id": "t-aaa"});
            std::fs::write(dir.join("site2.json"), rec.to_string()).unwrap();
            let got = tenant_sites("t-aaa", None, d);
            assert_eq!(got.is_ok(), read, "reason: ct_{ct}");
            let rc = answer_tenant("t-aaa", None, d, "sites", ALL);
            assert_eq!(rc, if read { 0 } else { 3 }, "reason: answer_{ct}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("aib-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// DESIGN-site-seat-read-by-card r2 §8: a record that does not read at all is no customer's
    /// to be told, so it is counted and passed over, never in the way of every customer.
    #[test]
    fn a_record_that_does_not_read_is_counted_not_in_everyones_way() {
        let dir = scratch("unread");
        record(&dir, "site2", 112, Some("t-aaa"));
        record(&dir, "site3", 113, Some("t-aaa"));
        record(&dir, "site4", 114, Some("t-bbb"));
        std::fs::write(
            dir.join("site7.json"),
            "{\"site\": \"site7\", \"tenant_id\": ",
        )
        .unwrap();
        std::fs::write(dir.join("site8.json"), "").unwrap();
        std::fs::write(dir.join("site9.json"), [0xff, 0xfe, b'{']).unwrap();
        let d = dir.to_str().unwrap();
        let found = tenant_sites("t-aaa", None, d).expect("reason: unread_stops_everyone");
        let codes: Vec<&str> = found.sites.iter().map(|(c, _)| c.as_str()).collect();
        assert_eq!(codes, ["site2", "site3"], "reason: readable_left_out");
        assert_eq!(
            found.unread,
            ["site7.json", "site8.json", "site9.json"],
            "reason: unread_not_counted"
        );
        // every request that lists the folder goes on
        for line in ["sites", "usage"] {
            assert_eq!(answer_tenant("t-aaa", None, d, line, ALL), 0, "{line}");
        }
        // and reaches whose the site is (someone else's: refused, not "could not read")
        assert_eq!(
            answer_tenant("t-aaa", None, d, "site site4 ssh-key list", ALL),
            2
        );
        assert_eq!(answer_tenant("t-bbb", None, d, "sites", ALL), 0);
        // the answer says how many, never which
        let view = sites_view("t-aaa", &found.sites, found.unread.len()).to_string();
        assert!(
            view.contains("\"unread\":3"),
            "reason: unread_not_told {view}"
        );
        assert!(!view.contains("site7") && !view.contains("site9"), "{view}");
        // with nothing unread it still says so
        let none = sites_view("t-aaa", &found.sites, 0).to_string();
        assert!(none.contains("\"unread\":0"), "{none}");
        // a record of theirs that reads but is not a site's is still an error: left out, the
        // site would be hidden from its owner
        let rec = json!({"site": "site5", "ct": aib_cloud::site::EDGE_CT, "ip": "10.77.0.15",
            "hosts": "site5.example.net", "wp": 1, "tenant_id": "t-aaa"});
        std::fs::write(dir.join("site5.json"), rec.to_string()).unwrap();
        assert!(tenant_sites("t-aaa", None, d).is_err());
        assert_eq!(answer_tenant("t-aaa", None, d, "sites", ALL), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// DESIGN-site-seat-read-by-card r3 §10.1: a card's status reads its own site's record only.
    #[test]
    fn a_cards_status_reads_its_own_sites_record_only() {
        let dir = scratch("one");
        record(&dir, "site2", 112, Some("t-aaa"));
        record(&dir, "site4", 114, Some("t-bbb"));
        // another of the customer's own sites that is not a site's, and a file of nobody's
        let rec = json!({"site": "site3", "ct": aib_cloud::site::EDGE_CT, "ip": "10.77.0.13",
            "hosts": "site3.example.net", "wp": 1, "tenant_id": "t-aaa"});
        std::fs::write(dir.join("site3.json"), rec.to_string()).unwrap();
        std::fs::write(dir.join("site7.json"), "{").unwrap();
        let d = dir.to_str().unwrap();
        let opened = json!({"site": "site2", "state": "opened"});
        let mut o = Recorder::new(Asked::Unavailable);
        o.just_opened = Some(("site2", opened.clone()));
        // the folder read whole would stop it (the customer's own record that is not a site's)
        assert_eq!(
            answer_tenant_with("t-aaa", None, d, "site site2 status", ALL, &mut o),
            3
        );
        // its own record only: it reads
        assert_eq!(
            status_of_one_with("t-aaa", "site2", d, ALL, &mut o),
            0,
            "reason: status_reads_whole_folder"
        );
        // the record is asked whose it is again
        assert_eq!(
            status_of_one_with("t-aaa", "site4", d, ALL, &mut o),
            2,
            "reason: status_of_someone_elses"
        );
        // its own record that does not read: could not, never someone else's answer
        std::fs::write(dir.join("site6.json"), "{").unwrap();
        assert_eq!(status_of_one_with("t-aaa", "site6", d, ALL, &mut o), 3);
        // no record yet: how far its opening got, or refused
        assert_eq!(status_of_one_with("t-aaa", "site9", d, ALL, &mut o), 2);
        o.opening = Some(("site9", json!({"site": "site9", "state": "opening"})));
        assert_eq!(status_of_one_with("t-aaa", "site9", d, ALL, &mut o), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Andy 11-10 / 11-11: a key bound to a customer reaches all of that customer's
    /// sites and nobody else's; roles are Ez2.PAGE's.
    #[test]
    fn a_tenant_key_reaches_its_own_sites_only() {
        let dir = std::env::temp_dir().join(format!("aib-tenant-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        record(&dir, "site2", 112, Some("t-aaa"));
        record(&dir, "site3", 113, Some("t-aaa"));
        record(&dir, "site4", 114, Some("t-bbb"));
        let d = dir.to_str().unwrap();
        let mine = tenant_sites("t-aaa", None, d).unwrap().sites;
        let codes: Vec<&str> = mine.iter().map(|(c, _)| c.as_str()).collect();
        assert_eq!(codes, ["site2", "site3"]);
        // a site whose record names no tenant belongs to no customer key, whatever the key is called
        record(&dir, "site5", 115, None);
        assert!(tenant_sites("site5", None, d).unwrap().sites.is_empty());
        assert_eq!(answer_tenant("site5", None, d, "site site5 status", ALL), 2);
        assert_eq!(answer_tenant("t-aaa", None, d, "sites", ALL), 0);
        assert_eq!(answer_tenant("t-aaa", None, d, "usage", ALL), 0);
        // someone else's site and a site that does not exist: the same refusal
        assert_eq!(answer_tenant("t-aaa", None, d, "site site4 status", ALL), 2);
        assert_eq!(answer_tenant("t-aaa", None, d, "site site9 status", ALL), 2);
        // a site key's words are not a tenant key's, and the other way round
        assert_eq!(answer_tenant("t-aaa", None, d, "status", ALL), 2);
        assert_eq!(answer("site2", d, "sites", ALL), 2);
        // roles: a viewer may list, not read usage; an editor may not restart or read logs
        assert_eq!(answer_tenant("t-aaa", None, d, "sites", &[Role::Viewer]), 0);
        assert_eq!(answer_tenant("t-aaa", None, d, "usage", &[Role::Viewer]), 2);
        assert_eq!(answer("site2", d, "restart", &[Role::Editor]), 2);
        assert_eq!(answer("site2", d, "logs nginx", &[Role::Editor]), 2);
        // (the status is named so that the knife on `serve`'s own `4` finds one line)
        let not_yet = 4;
        assert_eq!(
            answer("site2", d, "restart", &[Role::Editor, Role::Publisher]),
            not_yet
        );
        // the role is asked before the site: no way to probe for sites without the right
        assert_eq!(
            answer_tenant("t-aaa", None, d, "site site4 logs nginx", &[Role::Viewer]),
            2
        );
        // records that cannot be read are "could not", never an empty list
        assert_eq!(
            answer_tenant("t-aaa", None, "/nonexistent/aib-tenant", "sites", ALL),
            3
        );
        // Andy 11-11: opening a site. The owner's (and the platform's) key asks the host
        // for it with the customer of the key and the name as sent, and gets the code
        let open = "site create www.example.com";
        let mut opener = Recorder::new(Asked::Opening("s-abc123".to_owned()));
        assert_eq!(
            answer_tenant_with("t-aaa", None, d, open, ALL, &mut opener),
            0
        );
        let blank = "site create example.com blank";
        assert_eq!(
            answer_tenant_with("t-aaa", None, d, blank, &[Role::Admin], &mut opener),
            0
        );
        assert_eq!(
            opener.asked,
            ["t-aaa www.example.com false", "t-aaa example.com true"]
        );
        // opening a site is the owner's: nobody else's key gets as far as asking
        for role in [Role::Editor, Role::Publisher, Role::Analyst, Role::Viewer] {
            assert_eq!(
                answer_tenant_with("t-aaa", None, d, open, &[role], &mut opener),
                2
            );
        }
        // a refusal is the customer's (2), our own trouble is "could not" (3)
        for (reply, rc) in [
            (Asked::Refused("already_opening", None), 2),
            (
                Asked::Refused("already_opening", Some("s-abc123".to_owned())),
                2,
            ),
            (Asked::Refused("domain_taken", None), 2),
            (Asked::Refused("quota_exceeded", None), 2),
            (Asked::Unavailable, 3),
        ] {
            let mut told = Recorder::new(reply);
            assert_eq!(
                answer_tenant_with("t-aaa", None, d, open, ALL, &mut told),
                rc
            );
        }
        // a site's domains parse, the role is asked, and nothing is done yet: the same
        // "not available yet" as a site's restart
        let coming = not_yet;
        let bind = "site site2 domain add shop.example.com";
        assert_eq!(
            answer_tenant("t-aaa", None, d, bind, &[Role::Publisher]),
            coming
        );
        assert_eq!(answer_tenant("t-aaa", None, d, bind, &[Role::Editor]), 2);
        assert_eq!(
            answer_tenant(
                "t-aaa",
                None,
                d,
                "site site2 domain check shop.example.com",
                ALL
            ),
            coming
        );
        // a key for some of the customer's sites opens none, whatever its roles (33e28)
        let mut scoped = Recorder::new(Asked::Opening("s-abc123".to_owned()));
        for scope in [&["site2"][..], &["site2", "site3"][..]] {
            assert_eq!(
                answer_tenant_with("t-aaa", Some(scope), d, open, ALL, &mut scoped),
                2
            );
        }
        assert!(scoped.asked.is_empty());
        // a site is not opened without its address, and nothing else is the customer's to choose
        assert_eq!(answer_tenant("t-aaa", None, d, "site create", ALL), 2);
        assert_eq!(answer_tenant("t-aaa", None, d, "site create site9", ALL), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Customer SSH keys (P4-a, before the request store): a role that may not is refused
    /// first, a site not theirs or outside the key's sites as any other, and theirs answers
    /// "not available yet" (3).
    #[test]
    fn a_site_s_ssh_keys_are_checked_then_not_available_yet() {
        let dir = std::env::temp_dir().join(format!("aib-sshkey-entry-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        record(&dir, "site2", 112, Some("t-aaa"));
        record(&dir, "site3", 113, Some("t-bbb"));
        record(&dir, "site4", 114, Some("t-aaa"));
        let d = dir.to_str().unwrap();
        let mut opener = Recorder::new(Asked::Unavailable);
        for line in [
            "site site2 ssh-key list",
            "site site2 ssh-key request 90",
            "site site2 ssh-key remove",
        ] {
            for role in [Role::Editor, Role::Publisher, Role::Analyst, Role::Viewer] {
                assert_eq!(
                    answer_tenant_with("t-aaa", None, d, line, &[role], &mut opener),
                    2,
                    "reason: ssh_key_role_taken {line} {role:?}"
                );
            }
            assert_eq!(
                answer_tenant_with("t-aaa", None, d, line, &[Role::Admin], &mut opener),
                3,
                "reason: ssh_key_not_3 {line}"
            );
        }
        assert_eq!(
            answer_tenant_with(
                "t-aaa",
                None,
                d,
                "site site3 ssh-key list",
                &[Role::Owner],
                &mut opener
            ),
            2,
            "reason: ssh_key_other_tenant_taken"
        );
        // the same customer's site outside the key's --sites: the same refusal (18992 / afb95
        // REVIEW-pr1011 N1)
        let scope: &[&str] = &["site2"];
        assert_eq!(
            answer_tenant_with(
                "t-aaa",
                Some(scope),
                d,
                "site site4 ssh-key list",
                &[Role::Admin],
                &mut opener
            ),
            2,
            "reason: ssh_key_out_of_scope_taken"
        );
        assert_eq!(
            answer_tenant_with(
                "t-aaa",
                Some(scope),
                d,
                "site site2 ssh-key list",
                &[Role::Admin],
                &mut opener
            ),
            3,
            "reason: ssh_key_in_scope_refused"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// E1: a site of the customer's still opening has no record yet; its status is how far
    /// the opening got, asked with the key's customer. Only `status`, only within the key's
    /// sites, and no opening of theirs is the same refusal as any code not theirs.
    #[test]
    fn a_site_still_opening_answers_how_far_it_got() {
        let dir = std::env::temp_dir().join(format!("aib-opening-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        record(&dir, "site2", 112, Some("t-aaa"));
        let d = dir.to_str().unwrap();
        let mut opener = Recorder::new(Asked::Unavailable);
        let view = json!({ "site": "s-abc123", "state": "opening", "step_done": "clone", "stopped_at": null });
        opener.opening = Some(("s-abc123", view));
        let status = "site s-abc123 status";
        assert_eq!(
            answer_tenant_with("t-aaa", None, d, status, ALL, &mut opener),
            0
        );
        // a viewer may read it too: status is read_private
        assert_eq!(
            answer_tenant_with("t-aaa", None, d, status, &[Role::Viewer], &mut opener),
            0
        );
        // not a code of theirs that is opening: refused as before
        let other = "site s-zzzzzz status";
        assert_eq!(
            answer_tenant_with("t-aaa", None, d, other, ALL, &mut opener),
            2
        );
        assert_eq!(
            opener.followed,
            ["t-aaa s-abc123", "t-aaa s-abc123", "t-aaa s-zzzzzz"]
        );
        // only status; and a key for some of the sites does not reach it
        let logs = "site s-abc123 logs nginx";
        assert_eq!(
            answer_tenant_with("t-aaa", None, d, logs, ALL, &mut opener),
            2
        );
        let scope: &[&str] = &["site2"];
        assert_eq!(
            answer_tenant_with("t-aaa", Some(scope), d, status, ALL, &mut opener),
            2
        );
        assert_eq!(opener.followed.len(), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// E1 N1 (f1fae 11-12): a site of the customer's that opened a moment ago answers
    /// `status` with what the opened screen needs; only `status`, only a site the key
    /// reaches, and asked with the key's customer.
    #[test]
    fn a_site_just_opened_answers_status_with_its_opened_view() {
        let dir = std::env::temp_dir().join(format!("aib-justopened-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        record(&dir, "site2", 112, Some("t-aaa"));
        record(&dir, "site3", 113, Some("t-aaa"));
        let d = dir.to_str().unwrap();
        let mut opener = Recorder::new(Asked::Unavailable);
        let view = json!({ "site": "site2", "state": "open", "step_done": "health", "stopped_at": null,
                           "domain": "site2.example.net", "admins": ["ops"] });
        opener.just_opened = Some(("site2", view));
        assert_eq!(
            answer_tenant_with(
                "t-aaa",
                None,
                d,
                "site site2 status",
                &[Role::Viewer],
                &mut opener
            ),
            0
        );
        assert_eq!(opener.followed, ["opened t-aaa site2"]);
        // not `status`: the opened view is not asked for
        let _ = answer_tenant_with("t-aaa", None, d, "site site2 logs nginx", ALL, &mut opener);
        // a key for other sites of the customer does not reach it
        let scope: &[&str] = &["site3"];
        assert_eq!(
            answer_tenant_with(
                "t-aaa",
                Some(scope),
                d,
                "site site2 status",
                ALL,
                &mut opener
            ),
            2
        );
        assert_eq!(opener.followed, ["opened t-aaa site2"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// E1 N1 (Andy 11-12 04:3x): `login-link` is offered, under either kind of key, to the
    /// owner and the platform only (Andy 11-12: the link signs in as the site's
    /// administrator, more than an editor may do); and it is never issued for a CT whose
    /// state cannot be read.
    #[test]
    fn a_login_link_is_for_a_role_that_may_work_on_the_site() {
        let dir = std::env::temp_dir().join(format!("aib-loginlink-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        record(&dir, "site2", 112, Some("t-aaa"));
        let d = dir.to_str().unwrap();
        for role in [Role::Viewer, Role::Analyst, Role::Publisher, Role::Editor] {
            assert_eq!(answer("site2", d, "login-link", &[role]), 2, "{role:?}");
            assert_eq!(
                answer_tenant("t-aaa", None, d, "site site2 login-link", &[role]),
                2,
                "{role:?}"
            );
        }
        // the role may: here no CT's firewall can be read, so nothing is issued
        assert_eq!(answer("site2", d, "login-link", &[Role::Owner]), 3);
        assert_eq!(
            answer_tenant("t-aaa", None, d, "site site2 login-link", ALL),
            3
        );
        // someone else's site, or none: the same refusal as for any request
        assert_eq!(
            answer_tenant("t-bbb", None, d, "site site2 login-link", ALL),
            2
        );
        assert_eq!(answer("site2", d, "login-link ops", ALL), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Who may only log in to a site by ssh gets no answer to any request, not even a site's
    /// status or the list of sites, and opens no site; an entry written with that role is none.
    #[test]
    fn the_ssh_role_is_answered_nothing() {
        let dir = std::env::temp_dir().join(format!("aib-sshrole-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        record(&dir, "site2", 112, Some("t-aaa"));
        let d = dir.to_str().unwrap();
        let ssh = &[Role::Ssh];
        for ask in [
            "status",
            "logs nginx",
            "backup",
            "php-reload",
            "cache flush",
            "login-link",
            "restart",
        ] {
            assert!(parse_request(ask).is_ok(), "{ask}");
            assert_eq!(answer("site2", d, ask, ssh), 2, "reason: site {ask}");
            let whole = format!("site site2 {ask}");
            assert_eq!(
                answer_tenant("t-aaa", None, d, &whole, ssh),
                2,
                "reason: tenant {ask}"
            );
        }
        for ask in ["sites", "usage"] {
            assert_eq!(
                answer_tenant("t-aaa", None, d, ask, ssh),
                2,
                "reason: {ask}"
            );
        }
        let mut opener = Recorder::new(Asked::Opening("s-abc123".to_owned()));
        let open = "site create www.example.com";
        assert_eq!(
            answer_tenant_with("t-aaa", None, d, open, ssh, &mut opener),
            2
        );
        assert!(opener.asked.is_empty(), "reason: no_site_opened");
        let line = ["--tenant", "t-aaa", "--roles", "ssh"].map(str::to_owned);
        let no = cmd(&line).unwrap_err();
        assert!(no.starts_with("customer needs --roles"), "{no}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// E10 7.6: `cache flush` is for the roles that may edit the site (owner, admin,
    /// editor: it touches no account); and it never runs in a CT whose state cannot be
    /// read.
    #[test]
    fn a_cache_clear_is_for_a_role_that_may_edit_the_site() {
        let dir = std::env::temp_dir().join(format!("aib-cacheflush-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        record(&dir, "site2", 112, Some("t-aaa"));
        let d = dir.to_str().unwrap();
        for role in [Role::Viewer, Role::Analyst, Role::Publisher] {
            assert_eq!(answer("site2", d, "cache flush", &[role]), 2, "{role:?}");
        }
        // the role may: here no CT's firewall can be read, so nothing is run
        for role in [Role::Owner, Role::Admin, Role::Editor] {
            assert_eq!(answer("site2", d, "cache flush", &[role]), 3, "{role:?}");
        }
        assert_eq!(answer("site2", d, "cache flush all", ALL), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// c477a: one member's key may be for some of the customer's sites. The list only
    /// narrows what the records already give.
    #[test]
    fn a_site_list_narrows_a_tenant_key_and_never_widens_it() {
        let dir = std::env::temp_dir().join(format!("aib-scope-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        record(&dir, "site2", 112, Some("t-aaa"));
        record(&dir, "site3", 113, Some("t-aaa"));
        record(&dir, "site4", 114, Some("t-bbb"));
        record(&dir, "site5", 115, None);
        let d = dir.to_str().unwrap();
        let codes = |scope: &[&str]| -> Vec<String> {
            let sites = tenant_sites("t-aaa", Some(scope), d).unwrap().sites;
            sites.into_iter().map(|(c, _)| c).collect()
        };
        assert_eq!(codes(&["site3"]), ["site3"]);
        // someone else's site, a site with no tenant and a site that does not exist, written
        // into the list by mistake: the record decides, the key does not reach them
        assert_eq!(codes(&["site3", "site4", "site5", "site9"]), ["site3"]);
        assert!(codes(&["site4"]).is_empty());
        // outside the list is refused like someone else's, without entering anything
        let scope: &[&str] = &["site3"];
        assert_eq!(answer_tenant("t-aaa", Some(scope), d, "sites", ALL), 0);
        assert_eq!(
            answer_tenant("t-aaa", Some(scope), d, "site site2 status", ALL),
            2
        );
        assert_eq!(
            answer_tenant("t-aaa", Some(scope), d, "site site4 status", ALL),
            2
        );
        // a list of one site: its member asks without naming it, and still reaches no other.
        // (`status` itself enters the site, so the words used here are ones refused before.)
        assert_eq!(answer_tenant("t-aaa", Some(scope), d, "restart", ALL), 4);
        assert_eq!(answer_tenant("t-aaa", Some(scope), d, "stop", ALL), 2);
        assert_eq!(answer_tenant("t-aaa", Some(scope), d, "", ALL), 2);
        // the one site is someone else's: the same refusal as any site not yours
        let theirs: &[&str] = &["site4"];
        assert_eq!(answer_tenant("t-aaa", Some(theirs), d, "restart", ALL), 2);
        // with the whole tenant, or a longer list, the site has to be named
        assert_eq!(answer_tenant("t-aaa", None, d, "restart", ALL), 2);
        let two: &[&str] = &["site2", "site3"];
        assert_eq!(answer_tenant("t-aaa", Some(two), d, "restart", ALL), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_site_list_of_an_entry_is_codes_or_an_error() {
        assert_eq!(parse_scope("site2"), Some(vec!["site2"]));
        assert_eq!(parse_scope("site2,site3"), Some(vec!["site2", "site3"]));
        // empty, an empty item, the same site twice, not a code: an error, never "every site"
        for bad in [
            "",
            "site2,",
            ",site2",
            "site2,site2",
            "site2, site3",
            "*",
            "../site2",
        ] {
            assert_eq!(parse_scope(bad), None, "{bad:?}");
        }
        let args = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        // a list without a customer, and a list that is not one, stop the entry
        assert!(cmd(&args(&[
            "--site", "site2", "--sites", "site2", "--roles", "owner"
        ]))
        .is_err());
        assert!(cmd(&args(&[
            "--tenant", "t-aaa", "--sites", "", "--roles", "owner"
        ]))
        .is_err());
    }

    #[test]
    fn refused_and_not_yet() {
        let dir = "/nonexistent/aib-customer";
        // nothing sent (an interactive login), shell syntax, another site, an unknown word
        for line in [
            "",
            "bash",
            "status; reboot",
            "status site3",
            "logs nginx | nc x 1",
            "stop",
        ] {
            assert_eq!(answer("site2", dir, line, ALL), 2, "{line:?}");
        }
        for line in ["php-reload", "restart", "backup"] {
            assert_eq!(answer("site2", dir, line, ALL), 4, "{line:?}");
        }
        // a request that is fine for a site whose record cannot be read: not done, not green
        assert_eq!(answer("site2", dir, "logs nginx", ALL), 3);
        assert_eq!(answer("site2", dir, "status", ALL), 1);
    }

    /// 33e28, #631 seg. 5 M1: what prints the log runs inside the customer's container.
    #[test]
    fn output_that_does_not_end_is_cut_on_the_host() {
        let sh = |script: &str| {
            let mut cmd = Command::new("sh");
            cmd.args(["-c", script]);
            run_capture_bounded(&mut cmd, Duration::from_secs(20), 10_000)
        };
        // three megabytes where ten thousand bytes were asked for
        let (out, more) = sh("head -c 3000000 /dev/zero | tr '\\0' a").unwrap();
        assert_eq!(out.len(), 10_000);
        assert!(more);
        // a program that never stops is stopped, long before the time is up
        let t0 = std::time::Instant::now();
        let (out, more) = sh("while :; do echo aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa; done").unwrap();
        assert_eq!(out.len(), 10_000);
        assert!(more);
        assert!(t0.elapsed() < Duration::from_secs(10));
        // output under the cap arrives whole; a program that fails is an error
        assert_eq!(
            sh("printf 'a\\nb\\n'").unwrap(),
            ("a\nb\n".to_owned(), false)
        );
        assert!(sh("echo x; exit 3").is_err());
    }

    /// 33e28, #631 seg. 5 L2; Andy 11-10.
    #[test]
    fn a_quarantined_site_is_not_entered_for_its_logs() {
        let quarantined = aib_cloud::quarantine::firewall();
        assert_eq!(logs_gate(Some(&quarantined)), LogsGate::Quarantined);
        let normal = "[OPTIONS]\nenable: 1\npolicy_in: DROP\n\n[RULES]\nGROUP ez2-site-v2\n";
        assert_eq!(logs_gate(Some(normal)), LogsGate::Go);
        // a state that cannot be read is not a reason to go in
        assert_eq!(logs_gate(None), LogsGate::Unknown);
    }

    #[test]
    fn the_site_comes_from_our_side_only() {
        let args = |a: &[&str]| a.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert!(cmd(&args(&[])).is_err());
        assert!(cmd(&args(&["--site", "../etc", "--roles", "owner"])).is_err());
        assert!(cmd(&args(&["--site", "site2", "--roles", "owner", "status"])).is_err());
        assert!(cmd(&args(&["status"])).is_err());
        // an entry without roles, with a role that is not one, or with both scopes gives nothing
        assert!(cmd(&args(&["--site", "site2"])).is_err());
        assert!(cmd(&args(&["--site", "site2", "--roles", "root"])).is_err());
        // the member is ours too: a word that is not an id, or no word, gives nothing
        assert_eq!(
            cmd(&args(&[
                "--site", "site2", "--roles", "owner", "--member", "../m"
            ])),
            Err("the member in the key's entry is not valid".to_owned())
        );
        assert_eq!(
            cmd(&args(&["--site", "site2", "--roles", "owner", "--member"])),
            Err("--member needs an id".to_owned())
        );
        assert_eq!(
            cmd(&args(&[
                "--site", "site2", "--roles", "owner", "--member", "m-01", "--member", "m-02"
            ])),
            Err("--member given twice".to_owned())
        );
        assert!(cmd(&args(&[
            "--tenant", "t-1", "--site", "site2", "--roles", "owner"
        ]))
        .is_err());
        assert!(cmd(&args(&["--tenant", "../x", "--roles", "owner"])).is_err());
    }
    /// 33e28, #642 seg. 4 M1: the entry runs through sudo, which resets the environment.
    #[test]
    fn an_entry_whose_environment_was_not_kept_is_not_an_empty_request() {
        let sent = |s: &str| Some(s.to_owned());
        // what was sent is what is answered, sudo or not
        assert_eq!(request_line(sent("status"), true, true), sent("status"));
        assert_eq!(request_line(sent("status"), false, true), sent("status"));
        // nothing sent (an interactive login): an empty request, to be refused as such
        assert_eq!(request_line(None, true, true), sent(""));
        assert_eq!(request_line(None, false, false), sent(""));
        // through sudo with not even the connection variable: the rule does not keep them
        assert_eq!(request_line(None, true, false), None);
    }

    /// 33e28, #642 seg. 4 L2: through sudo the records are where we say, not where the caller says.
    #[test]
    fn through_sudo_the_records_directory_is_ours_only() {
        assert!(records_taken(false, "/tmp/any"));
        assert!(records_taken(true, RECORDS));
        assert!(!records_taken(true, "/tmp/any"));
        assert!(!records_taken(true, "/var/lib/ez2-cloud/sites/"));
    }
}
