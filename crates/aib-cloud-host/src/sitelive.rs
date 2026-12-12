// SPDX-License-Identifier: Apache-2.0
//! `site create --continue` (B4): the licences, the entry and the health check — the three
//! steps from which a failure **keeps** the site for a person
//! ([`aib_cloud::sitecreate::after_failure`]): an activation at a vendor is used up, and from
//! the entry on the site can be reached. Everything runs through the opening's [`Runner`],
//! so the tests hand in a recorder and nothing here touches a host.
//!
//! **Licences.** Only what the vendor itself answers counts; a "valid" the site stores by
//! itself does not. The host cannot reach the SEOPress vendor: it is asked from inside the
//! site (the plugin's own store address and item number, the site's own home address).
//! SEOPress is activated only when the key in the site is the template's key (the key file
//! on the host, read into memory and compared there — never an argument, never a line of
//! output); a site holding another key is left for a person. FlyingPress and Fluent Forms
//! Pro are not activated here (TODO: both have pitfalls the hand-run script works around —
//! FlyingPress clears its stored key on a failed activation), and the two Freemius plugins
//! activate themselves on the first back-office visit: all three are listed as left for a
//! person, which does not stop the opening. A blank site has no paid plugins.
//!
//! **Entry.** Before anything is changed the container's firewall must be live, not only
//! written: its compiled chain must jump to the site's group (c477a, B2 L1). The site's
//! block (`# site:<code>`, the white-label import) is added to the entry's configuration
//! only when neither its marker nor any of its names is there yet; the new file is written
//! beside the old one, validated, the old one kept as a backup, then swapped in and the
//! entry reloaded — a reload that fails puts the backup back. Every other site must answer
//! after as it did before (the removal's rule: an answer that cannot be had is not "the
//! same").
//!
//! **Health.** From the entry, by the site's own name, the site software's REST address
//! (`https://<name>/wp-json/`) is asked: the answer must be 200, or 401 when a plugin asks
//! visitors to sign in first, and carry the site's own mark — the link header the site
//! software sends for its own address (`<https://<name>/wp-json/>`), which only a site whose
//! address the identity step set sends. The front page is not asked: the template has a
//! plugin that takes the link header off pages (e1a 11-12: 200 with no link at all), while
//! the REST address still sends it. A site that still uses plain links (`?rest_route=`)
//! answers without the mark and is kept for a person. Then the opening
//! becomes a site: the record is written as a full record
//! ([`aib_cloud::site::record`]), the site is added to the export list, and the opening
//! record moves to `sites-opened/<code>.json` (root only): the licences left for a person,
//! what B3 left for later and the administrators are not in the full record.
//!
//! [`Runner`]: crate::sitecreatecmd::Runner

use std::fs;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use aib_cloud::site::{caddy_block_upstream, caddy_marker, SiteSpec};
use aib_cloud::sitedefaults::{
    license_after, license_before, license_by_status, License, LicenseStep,
};
use serde_json::{json, Value};

use crate::sitecreatecmd::{HostPaths, Runner};
use crate::siteidentity::wp;

/// The paid plugins' keys of the template, on the host.
pub const KEYS: &str = "/etc/ez2-cloud/wp-package-keys.env";
/// The export list: one line per site, `<code> <ct> <site folder>`.
pub const SITES_LIST: &str = "/etc/ez2-cloud/sites.list";
/// The entry's container and its configuration: the same as the suspend / restore commands'.
use crate::probe::{CADDYFILE, EDGE_CT};
/// Where the new configuration is written before it is validated and swapped in.
const CADDYFILE_NEW: &str = "/etc/caddy/Caddyfile.ez2-new";
/// The template's SEOPress key, by its name in [`KEYS`].
pub(crate) const SEOPRESS_KEY: &str = "SEOPRESS_PRO_LICENSE_KEY";

fn owned(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|s| (*s).to_owned()).collect()
}

fn first_host(spec: &SiteSpec) -> Result<&str, String> {
    spec.hosts
        .first()
        .map(String::as_str)
        .ok_or_else(|| "the site has no name".to_owned())
}

// ------------------------------------------------------------------ licences

/// The value of `key` in an env file (`KEY=value`, quotes taken off). `None` when the key
/// is not there or is empty.
pub fn env_value(text: &str, key: &str) -> Option<String> {
    text.lines()
        .filter_map(|l| l.trim().strip_prefix(key)?.strip_prefix('='))
        .map(|v| v.trim().trim_matches(|c| c == '"' || c == '\'').to_owned())
        .find(|v| !v.is_empty())
}

/// What the site said when it asked the SEOPress vendor: the first `SP ` line. `SP none` (no
/// key in the site) and anything not understood are `Unknown`, never "not active".
pub fn seopress_answer(out: &str) -> License {
    let Some(line) = out.lines().find(|l| l.starts_with("SP ")) else {
        return License::Unknown;
    };
    let field = |name: &str| {
        line.split_whitespace()
            .find_map(|w| w.strip_prefix(name)?.strip_prefix('='))
    };
    let Some(status) = field("license") else {
        return License::Unknown;
    };
    let left = field("left").and_then(|n| n.parse::<u64>().ok());
    license_by_status(Some(status), left)
}

/// The question the site sends its vendor (the hand-run licence script's, unchanged): the
/// plugin's own store address and item number, the site's own home address.
pub(crate) const SP_PROBE: &str = r#"$k=trim((string)get_option("seopress_pro_license_key")); if($k===""){echo "SP none\n";return;} $r=wp_remote_post(STORE_URL_SEOPRESS,["timeout"=>15,"body"=>["edd_action"=>"check_license","license"=>$k,"item_id"=>ITEM_ID_SEOPRESS,"url"=>get_option("home")]]); if(is_wp_error($r)||200!==wp_remote_retrieve_response_code($r)){echo "SP unknown\n";return;} $d=json_decode(wp_remote_retrieve_body($r),true); if(!is_array($d)||!isset($d["license"])){echo "SP unknown\n";return;} echo "SP license=".preg_replace("/[^a-z_]/","",(string)$d["license"])." left=".preg_replace("/[^0-9a-z]/","",(string)($d["activations_left"]??"na"))."\n";"#;

/// One paid plugin after the licence step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The vendor has this site as activated.
    Done,
    /// Not done here and not a failure of the opening: a person finishes it (the word says
    /// what).
    Person(&'static str),
}

impl Outcome {
    fn word(&self) -> &'static str {
        match self {
            Outcome::Done => "done",
            Outcome::Person(w) => w,
        }
    }
}

/// Is the key in the site the template's? Both are compared in memory; neither is printed.
pub(crate) fn same_key(site: &str, template: &str) -> bool {
    !site.is_empty() && site.as_bytes() == template.as_bytes()
}

fn seopress(
    runner: &mut impl Runner,
    paths: &HostPaths,
    spec: &SiteSpec,
) -> Result<Outcome, String> {
    let keys = fs::read_to_string(&paths.keys)
        .map_err(|e| format!("license_unknown: {}: {e}", paths.keys.display()))?;
    let template = env_value(&keys, SEOPRESS_KEY).ok_or_else(|| {
        format!(
            "license_unknown: {} has no SEOPress key",
            paths.keys.display()
        )
    })?;
    let site = runner
        .run(&wp(spec, &["option", "get", "seopress_pro_license_key"]))
        .map_err(|e| format!("license_unknown: the site's SEOPress key could not be read: {e}"))?;
    if !same_key(site.trim(), &template) {
        // another key, or none: not ours to activate
        return Ok(Outcome::Person("seopress:key_not_the_template's"));
    }
    // no answer is "unknown", never "not active"
    fn ask(runner: &mut impl Runner, spec: &SiteSpec) -> License {
        seopress_answer(
            &runner
                .run(&wp(spec, &["eval", SP_PROBE]))
                .unwrap_or_default(),
        )
    }
    match license_before(ask(runner, spec)) {
        LicenseStep::Done => Ok(Outcome::Done),
        LicenseStep::Stop(code) => Err(format!("{code}: SEOPress")),
        LicenseStep::Activate => {
            let call_ok = runner
                .run(&wp(spec, &["seopress-pro", "license", "activate"]))
                .is_ok();
            license_after(call_ok, ask(runner, spec))
                .map(|()| Outcome::Done)
                .map_err(|code| format!("{code}: SEOPress"))
        }
    }
}

/// The licence step: SEOPress activated (or a reason it is a person's), the other paid
/// plugins listed as left for a person. Written into the opening record as `licences`.
/// An error is a stop: the site is kept.
pub fn licences_step(
    runner: &mut impl Runner,
    paths: &HostPaths,
    spec: &SiteSpec,
    record: &mut Value,
) -> Result<(), String> {
    if !spec.wp {
        record["licences"] = json!({});
        return Ok(());
    }
    let sp = seopress(runner, paths, spec)?;
    record["licences"] = json!({
        "seopress": sp.word(),
        // TODO(B4+): in-site activation, with the hand-run script's guards
        "flyingpress": Outcome::Person("flyingpress:activate_by_hand").word(),
        "fluentformpro": Outcome::Person("fluentformpro:activate_by_hand").word(),
        // the template's own small program does it on the first back-office visit
        "freemius": Outcome::Person("freemius:first_back_office_visit").word(),
    });
    Ok(())
}

// ------------------------------------------------------------------ entry

/// Is the container's firewall live: does its compiled inbound chain jump to the site's
/// group? `rules` is `iptables -S veth<ct>i0-IN`.
pub fn firewall_compiled(rules: &str, group: &str) -> bool {
    let jump = format!("-j GROUP-{group}-IN");
    rules.lines().any(|l| {
        l.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .ends_with(&jump)
    })
}

/// The entry's configuration with the site's block added. `Ok(None)`: the block is already
/// there exactly as it would be written (a step that ran and was not recorded). Any other
/// trace of the site — its marker with another block, one of its names on another line —
/// is refused: the entry is not changed around something nobody planned.
pub fn edge_with_site(caddyfile: &str, spec: &SiteSpec) -> Result<Option<String>, String> {
    let block = caddy_block_upstream(spec, &spec.ip());
    edge_with_block(caddyfile, &spec.code, &spec.hosts, &block)
}

/// [`edge_with_site`] for any site block: `block` (its `# site:<code>` line first) naming
/// `hosts`.
fn edge_with_block(
    caddyfile: &str,
    code: &str,
    hosts: &[String],
    block: &str,
) -> Result<Option<String>, String> {
    if caddyfile.contains(block) {
        return Ok(None);
    }
    let marker = caddy_marker(code);
    if caddyfile.lines().any(|l| l.trim_end() == marker) {
        return Err(format!(
            "the entry already has a block for {code} that is not this one"
        ));
    }
    for host in hosts {
        let named = caddyfile.lines().any(|l| {
            !l.trim_start().starts_with('#')
                && l.split(|c: char| c.is_whitespace() || c == ',' || c == '{')
                    .any(|w| w == host)
        });
        if named {
            return Err(format!("{host} is already on the entry"));
        }
    }
    // plan A (DESIGN 6c §2.5): the catch-all stays the file's last block, so a new site goes
    // in front of it; a file without one gets the block at its end as before
    let catchall = aib_cloud::shield::CATCHALL_BLOCK;
    if caddyfile.matches(catchall).count() == 1 {
        let (before, after) = caddyfile.split_once(catchall).unwrap_or((caddyfile, ""));
        let mut out = before.trim_end().to_owned();
        out.push_str("\n\n");
        out.push_str(block);
        out.push('\n');
        out.push_str(catchall);
        out.push_str(after);
        return Ok(Some(out));
    }
    let mut out = caddyfile.to_owned();
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out.push('\n');
    out.push_str(block);
    Ok(Some(out))
}

/// Plan A's read-back (Andy 12-02 10:0x, DESIGN 6c): the entry's configuration as it is,
/// block by block ([`aib_cloud::shield::findings`]: each finding names its block), then as
/// Caddy reads it (`caddy adapt`, nothing loaded): what makes the peer's address something
/// else, and the route shape. Empty = guarded. `own_live`: live own-domain site codes, the
/// only blocks reached directly. Anything not read is a finding, never a pass.
pub fn shield_check(runner: &mut impl Runner, own_live: &[(String, String)]) -> Vec<String> {
    shield_check_with(runner, own_live, crate::healthpolicy::host().as_ref())
}

/// [`shield_check`] with the health policy given (`None`: no exception). With the health block
/// in the file, the folder it serves is read too ([`crate::healthpolicy::dir_findings`]).
pub fn shield_check_with(
    runner: &mut impl Runner,
    own_live: &[(String, String)],
    health: Option<&aib_cloud::shield::HealthPolicy>,
) -> Vec<String> {
    shield_check_full(runner, own_live, health, &platform_list())
}

/// [`shield_check_with`] with the platform's own domains given (a `# ez2:own` block's names).
pub fn shield_check_full(
    runner: &mut impl Runner,
    own_live: &[(String, String)],
    health: Option<&aib_cloud::shield::HealthPolicy>,
    platform: &[String],
) -> Vec<String> {
    let text = match runner.run(&edge(&["cat", CADDYFILE])) {
        Ok(t) => t,
        Err(_) => return vec!["entry unreadable".to_owned()],
    };
    let adapted = runner
        .run(&edge(&[
            "caddy",
            "adapt",
            "--config",
            CADDYFILE,
            "--adapter",
            "caddyfile",
        ]))
        .ok();
    shield_read(runner, own_live, health, platform, &text, adapted)
}

/// Where `edge shield --check --file` puts the text it was given inside the edge container,
/// for `caddy adapt` only (`mktemp`: 0600, root's), and takes it away again.
pub const SHIELD_TEMP_TEMPLATE: &str = "/run/ez2-shield.XXXXXX";

/// (ebab8 12-05 12:57 / 13:05 甲 b, `edge shield --check --file <host path> | -`) The
/// read-back of [`shield_check_full`] on a text given (a candidate before it is put in),
/// never on the live entry: the text check on `text` itself, then `caddy adapt` in the edge
/// container on a copy of it there (3e53b CHECKLIST 7: `mktemp` [`SHIELD_TEMP_TEMPLATE`],
/// the text on `dd`'s standard input, adapt that file, the file removed; never
/// `--config /dev/stdin`, which the unprivileged container refuses to reopen). The health
/// policy, the health folder, the tables and the platform list are the live host's. Nothing
/// of the entry is written; a copy that could not be made is `adapt unreadable`.
pub fn shield_check_text(
    runner: &mut impl Runner,
    own_live: &[(String, String)],
    health: Option<&aib_cloud::shield::HealthPolicy>,
    platform: &[String],
    text: &str,
) -> Vec<String> {
    let adapted = adapt_copy(runner, text);
    shield_read(runner, own_live, health, platform, text, adapted)
}

/// Is `p` a name `mktemp` [`SHIELD_TEMP_TEMPLATE`] gives: `/run/ez2-shield.` and 6 letters or
/// digits, nothing else?
pub fn shield_temp_shaped(p: &str) -> bool {
    p.strip_prefix("/run/ez2-shield.")
        .is_some_and(|x| x.len() == 6 && x.bytes().all(|b| b.is_ascii_alphanumeric()))
}

/// `caddy adapt` on a copy of `text` in the edge container, the copy removed whatever came
/// of it; `None` when the copy was not made or adapt did not succeed.
fn adapt_copy(runner: &mut impl Runner, text: &str) -> Option<String> {
    let made = runner.run(&edge(&["mktemp", SHIELD_TEMP_TEMPLATE])).ok()?;
    let tmp = made.trim_end_matches('\n');
    // a path of another shape is not ours: nothing is fed to it and it is not removed
    if !shield_temp_shaped(tmp) {
        return None;
    }
    let of = format!("of={tmp}");
    let adapted = runner
        .run_input(&edge(&["dd", &of, "status=none"]), text.as_bytes())
        .ok()
        .and_then(|_| {
            runner
                .run(&edge(&[
                    "caddy",
                    "adapt",
                    "--config",
                    tmp,
                    "--adapter",
                    "caddyfile",
                ]))
                .ok()
        });
    let _ = runner.run(&edge(&["rm", "-f", "--", tmp]));
    adapted
}

/// The read-back of `text` as read and as Caddy adapted it (`adapted`: adapt's output).
fn shield_read(
    runner: &mut impl Runner,
    own_live: &[(String, String)],
    health: Option<&aib_cloud::shield::HealthPolicy>,
    platform: &[String],
    text: &str,
    adapted: Option<String>,
) -> Vec<String> {
    let own: Vec<aib_cloud::shield::OwnLive<'_>> = own_live
        .iter()
        .map(|(c, d)| (c.as_str(), d.as_str()))
        .collect();
    let mut out: Vec<String> = aib_cloud::shield::findings_full(text, &own, health, platform)
        .into_iter()
        .map(|f| format!("{} {}", f.at, f.what))
        .collect();
    match adapted.and_then(|j| serde_json::from_str::<Value>(&j).ok()) {
        Some(v) => {
            let exempt = aib_cloud::shield::own_hosts(&own);
            out.extend(
                crate::owndomain_entry::shield_findings_with(&v, &exempt, health)
                    .into_iter()
                    .map(|w| format!("adapt {w}")),
            );
        }
        None => out.push("adapt unreadable".to_owned()),
    }
    if health.is_some() && has_keep(text) {
        out.extend(health_dir(runner));
    }
    out
}

/// The platform's own domains ([`crate::sitecreatecmd::PLATFORM_DOMAINS`], read whole), for
/// a block under `# ez2:own` (ANS-s6-platform-block). Not read: empty, so such a block is
/// refused and the entry with it is not guarded; files without one read as before.
pub fn platform_list() -> Vec<String> {
    platform_list_from(std::path::Path::new(crate::sitecreatecmd::PLATFORM_DOMAINS))
}

/// At most this many bytes of the platform list are read (the own-domain request's bound);
/// a longer file is no list (ebab8 23:2x on f163c N1).
pub const PLATFORM_LIST_MAX: u64 = 4096;

/// [`platform_list`] from `path`: read whole within [`PLATFORM_LIST_MAX`], or empty.
pub fn platform_list_from(path: &std::path::Path) -> Vec<String> {
    platform_text_from(path)
        .and_then(|t| aib_cloud::sitecreate::platform_domains(&t))
        .unwrap_or_default()
}

/// The platform list's text as [`platform_list`] reads it, for a caller that parses it itself
/// (`edge domain add`, 3e53b r3 N1: one bounded reader for every reader of the list).
pub fn platform_text() -> Option<String> {
    platform_text_from(std::path::Path::new(crate::sitecreatecmd::PLATFORM_DOMAINS))
}

/// The text of `path` when it is a regular file read whole within [`PLATFORM_LIST_MAX`];
/// otherwise `None`. Opened without waiting (f163c r3 N3: a FIFO put there would hold the
/// reader), and what was opened must be a regular file.
pub fn platform_text_from(path: &std::path::Path) -> Option<String> {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    let f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(nix::libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    if !f.metadata().ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    let n = f
        .take(PLATFORM_LIST_MAX + 1)
        .read_to_string(&mut text)
        .ok()?;
    (n as u64 <= PLATFORM_LIST_MAX).then_some(text)
}

/// Does the file hold the health block's marker?
fn has_keep(text: &str) -> bool {
    text.lines()
        .any(|l| l.trim_end() == aib_cloud::shield::KEEP_MARKER)
}

/// The health folder as it may be ([`crate::healthpolicy::dir_findings`]); not read = a finding.
fn health_dir(runner: &mut impl Runner) -> Vec<String> {
    match runner.run(&edge(&crate::healthpolicy::dir_listing_args())) {
        Ok(l) => crate::healthpolicy::dir_findings(&l),
        Err(_) => vec!["health_dir unreadable".to_owned()],
    }
}

/// Plan A, the entry half (Andy's order, ebab8 10:07 1: every platform block guarded and
/// read back before the firewall opens): every `# site:` block not in `own_live` put in the
/// guarded shape, the snippet and the catch-all in ([`aib_cloud::shield::guard_blocks`]),
/// written as [`edge_write`] writes (validated, the old file kept, reloaded, put back on a
/// failed reload), then read back with [`aib_cloud::shield::findings`]; a read-back that is
/// not clean puts the old file back. `Ok(None)`: already guarded, nothing written. The
/// firewall is not touched here.
pub fn shield_apply(
    runner: &mut impl Runner,
    own_live: &[(String, String)],
) -> Result<Option<String>, String> {
    shield_apply_with(runner, own_live, crate::healthpolicy::host().as_ref())
}

/// [`shield_apply`] with the health policy given (`None`: no exception, and a health block
/// stays an unmarked site, so nothing is written). With the health block in the plan, the
/// folder it serves must be as it may be before anything is written.
pub fn shield_apply_with(
    runner: &mut impl Runner,
    own_live: &[(String, String)],
    health: Option<&aib_cloud::shield::HealthPolicy>,
) -> Result<Option<String>, String> {
    let own: Vec<aib_cloud::shield::OwnLive<'_>> = own_live
        .iter()
        .map(|(c, d)| (c.as_str(), d.as_str()))
        .collect();
    let text = runner
        .run(&edge(&["cat", CADDYFILE]))
        .map_err(|e| format!("the entry configuration could not be read: {e}"))?;
    let planned = aib_cloud::shield::guard_blocks_with(&text, &own, health)
        .ok_or("the entry configuration is not blocks this can read; nothing was changed")?;
    let left = aib_cloud::shield::findings_full(&planned, &own, health, &platform_list());
    let mut names: Vec<String> = left
        .iter()
        .map(|f| format!("{} {}", f.at, f.what))
        .collect();
    if health.is_some() && has_keep(&planned) {
        names.extend(health_dir(runner));
    }
    if !names.is_empty() {
        return Err(format!(
            "the planned configuration would not be guarded; nothing was changed: {}",
            names.join(", ")
        ));
    }
    if planned == text {
        return Ok(None);
    }
    let backup = edge_write(runner, &planned)?;
    let back = runner.run(&edge(&["cat", CADDYFILE])).unwrap_or_default();
    let left = aib_cloud::shield::findings_full(&back, &own, health, &platform_list());
    if back != planned || !left.is_empty() {
        let put = edge_put_back(runner, &backup);
        return Err(format!(
            "the entry did not read back guarded; the old configuration from {backup} {}",
            if put {
                "is back"
            } else {
                "could NOT be put back"
            }
        ));
    }
    Ok(Some(backup))
}

/// An own domain's site going live on the entry: what [`golive_entry`] needs, read by root.
pub struct OwnGo<'a> {
    /// the host's site code (`s-…`): the block's marker
    pub site: &'a str,
    pub domain: &'a str,
    /// the domain, then `www.<domain>` when the owner signed with_www
    pub names: &'a [String],
    /// the site's container address
    pub upstream: &'a str,
    /// 32 hex, fresh for this go-live
    pub nonce: &'a str,
}

/// How [`golive_entry`] ended.
#[derive(Debug, PartialEq, Eq)]
pub enum GoLiveEnd {
    /// the own block on the entry, no one-time block, step 0 clean with the site counted
    /// live, the site answering by every name with its certificate
    Live,
    /// the entry is the file from before go-live, read back (`code` for the page)
    Failed(&'static str, String),
    /// the entry may still hold the one-time block or the own block: a person looks
    Left(String),
}

/// [`golive_entry`] holding the host lock (f163c M1, 3e53b L8): no site opened, archived or
/// removed and no `edge shield` between reading the entry and the last read-back, the way
/// back included. Held by another operation ⇒ `host_busy`, nothing looked at. The tables
/// lock is not held here: the claim before and the books after take it each for one short
/// write, outside this (the order: [`crate::opstore::under_lock`]). A lock that could not
/// be given back after the run is [`GoLiveEnd::Left`]: a person looks at the entry and the lock.
pub fn golive_locked(
    lock: (&crate::opstore::LockPaths, &str, u32),
    still: &dyn Fn() -> Result<(), &'static str>,
    go: impl FnOnce() -> GoLiveEnd,
) -> GoLiveEnd {
    let (p, op, pid) = lock;
    // the card again, now that the lock is held: it may have been stopped while this waited
    let go = || match still() {
        Ok(()) => go(),
        Err(code) => GoLiveEnd::Failed(code, "the card may not any more".to_owned()),
    };
    match crate::opstore::under_lock(p, op, pid, || Ok(go())) {
        Ok(end) => end,
        Err(e) if e.starts_with("done, but") => GoLiveEnd::Left(e),
        Err(e) => GoLiveEnd::Failed("host_busy", e),
    }
}

/// Go-live on the entry (SPEC-custom-domain-fields §4.2, plan A; ebab8 10:47 / 10:48, f163c
/// L2, 3e53b L5). Before anything is written: no one-time block left on the entry, and the
/// file planned at the end (the own block in front of the catch-all, never an `http://`
/// block of its own: Caddy answers its names on 80 with 308 to https) is guarded with this
/// site counted live. Then the one-time block goes on; root fetches it back through the
/// public DNS for every name; and from there **every** way on takes it off again: not
/// reached, the planned file not written or not read back as written, step 0 not clean
/// after it, no answer by a name ⇒ the file from before go-live is put back and read back
/// ([`GoLiveEnd::Failed`]), or a person is told it could not be ([`GoLiveEnd::Left`]).
/// Killed in between, the one-time block stays: [`aib_cloud::shield::findings`] names it,
/// so step 0 refuses every go-live after it until a person takes it off.
pub fn golive_entry(
    runner: &mut impl Runner,
    get: &mut dyn crate::owndomain_entry::GetHttp,
    go: &OwnGo<'_>,
    own_live: &[(String, String)],
) -> GoLiveEnd {
    golive_entry_with(
        runner,
        get,
        go,
        own_live,
        crate::healthpolicy::host().as_ref(),
    )
}

/// [`golive_entry`] with the health policy given: the check before anything is written and
/// step 0 after it read the entry with the same policy (f163c 20:47 M1: without it an entry
/// holding the health block refuses every go-live with `health_without_policy`).
pub fn golive_entry_with(
    runner: &mut impl Runner,
    get: &mut dyn crate::owndomain_entry::GetHttp,
    go: &OwnGo<'_>,
    own_live: &[(String, String)],
    health: Option<&aib_cloud::shield::HealthPolicy>,
) -> GoLiveEnd {
    use crate::owndomain_entry::{own_site_block, reach_block};
    let text = match runner.run(&edge(&["cat", CADDYFILE])) {
        Ok(t) => t,
        Err(e) => {
            return GoLiveEnd::Failed(
                "unavailable",
                format!("the entry configuration could not be read: {e}"),
            )
        }
    };
    let left = aib_cloud::shield::reach_left(&text);
    if !left.is_empty() {
        return GoLiveEnd::Failed(
            "reach_left",
            format!(
                "a one-time block is on the entry already: {}",
                left.join(", ")
            ),
        );
    }
    let (Some(reach), Some(own_block)) = (
        reach_block(go.names, go.nonce),
        own_site_block(go.site, go.names, go.upstream),
    ) else {
        return GoLiveEnd::Failed(
            "unavailable",
            "the site's names, code or address make no block".to_owned(),
        );
    };
    let Some(with) = aib_cloud::shield::with_reach(&text, go.site, &reach) else {
        return GoLiveEnd::Failed(
            "unavailable",
            "the one-time block cannot go in front of the catch-all".to_owned(),
        );
    };
    let planned = match edge_with_block(&text, go.site, go.names, &own_block) {
        Ok(Some(t)) => t,
        Ok(None) => {
            return GoLiveEnd::Failed(
                "unavailable",
                "the own block is on the entry already".to_owned(),
            )
        }
        Err(e) => return GoLiveEnd::Failed("already_used", e),
    };
    let mut live = own_live.to_vec();
    live.push((go.site.to_owned(), go.domain.to_owned()));
    let own: Vec<aib_cloud::shield::OwnLive<'_>> =
        live.iter().map(|(c, d)| (c.as_str(), d.as_str())).collect();
    let unguarded = aib_cloud::shield::findings_full(&planned, &own, health, &platform_list());
    if go.names.first().map(String::as_str) != Some(go.domain) || !unguarded.is_empty() {
        let names: Vec<String> = unguarded
            .iter()
            .map(|f| format!("{} {}", f.at, f.what))
            .collect();
        return GoLiveEnd::Failed(
            "platform_not_shielded",
            format!(
                "the planned entry would not be guarded: {}",
                names.join(", ")
            ),
        );
    }
    // 1. the one-time block on (a failed write puts the old file back itself)
    let before = match edge_write(runner, &with) {
        Ok(b) => b,
        Err(e) if e.contains(NOT_PUT_BACK) => return GoLiveEnd::Left(e),
        Err(e) => return GoLiveEnd::Failed("unavailable", e),
    };
    // 2.–5., each way out of them through the one way back (ebab8 10:47 / 10:48: the
    // one-time block never stays)
    match golive_on(runner, get, go, &planned, &live, health) {
        Ok(()) => GoLiveEnd::Live,
        Err((code, why)) => golive_undo(runner, &before, &text, code, &why),
    }
}

/// Go-live once the one-time block is on: 2. root fetches it back through the public DNS,
/// every name (3e53b L11); 3. one write takes it off and puts the own block on (the file
/// with the one-time block kept under its own name), read back as planned; 4. step 0 again,
/// the one-time block gone (f163c L2); 5. the certificate and an answer by every name: the
/// domain with the site's own mark, `www.` with any answer (the site sends it on).
fn golive_on(
    runner: &mut impl Runner,
    get: &mut dyn crate::owndomain_entry::GetHttp,
    go: &OwnGo<'_>,
    planned: &str,
    live: &[(String, String)],
    health: Option<&aib_cloud::shield::HealthPolicy>,
) -> Result<(), (&'static str, String)> {
    crate::owndomain_entry::reach_ok(get, go.names, go.nonce)
        .map_err(|c| (c, "the owner's records do not reach the entry".to_owned()))?;
    edge_write_kept_as(runner, planned, "-reach").map_err(|e| ("unavailable", e))?;
    let back = runner.run(&edge(&["cat", CADDYFILE])).unwrap_or_default();
    if back != planned {
        return Err((
            "unavailable",
            "the entry did not read back as planned".to_owned(),
        ));
    }
    let again = shield_check_with(runner, live, health);
    if !again.is_empty() {
        return Err(("platform_not_shielded", again.join(", ")));
    }
    for (i, name) in go.names.iter().enumerate() {
        let check: fn(&str, &str) -> Result<(), String> =
            if i == 0 { health_answer } else { answered };
        asked_until(runner, name, "/wp-json/", check).map_err(|e| ("health_failed", e))?;
    }
    Ok(())
}

/// Any status line at all over https by the name: its certificate holds.
fn answered(headers: &str, host: &str) -> Result<(), String> {
    if headers.lines().any(|l| l.starts_with("HTTP/")) {
        Ok(())
    } else {
        Err(format!("health: {host} answered nothing"))
    }
}

/// Go-live's way back: the file from before it (`before`, its text `text`) in place and
/// read back as it was.
fn golive_undo(
    runner: &mut impl Runner,
    before: &str,
    text: &str,
    code: &'static str,
    why: &str,
) -> GoLiveEnd {
    if !edge_put_back(runner, before) {
        return GoLiveEnd::Left(format!(
            "{why}; the file from before go-live ({before}) {NOT_PUT_BACK}"
        ));
    }
    match runner.run(&edge(&["cat", CADDYFILE])) {
        Ok(back) if back == text => GoLiveEnd::Failed(
            code,
            format!("{why}; the file from before go-live ({before}) is back"),
        ),
        _ => GoLiveEnd::Left(format!(
            "{why}; the file from before go-live ({before}) was put back but does not read back as it was"
        )),
    }
}

/// Every other site's first name and its answer through the entry, by name, sorted.
/// `None`: no answer (the removal's rule: that stops the work).
pub fn others(runner: &mut impl Runner, records: &Path, code: &str) -> Vec<(String, Option<u16>)> {
    let Ok(entries) = fs::read_dir(records) else {
        return vec![(format!("(the records in {})", records.display()), None)];
    };
    let mut names = Vec::new();
    for e in entries.flatten() {
        let file = e.file_name().to_string_lossy().into_owned();
        if !file.ends_with(".json") || file == format!("{code}.json") {
            continue;
        }
        let first = fs::read_to_string(e.path())
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| {
                v.get("hosts").and_then(Value::as_str).and_then(|h| {
                    h.split(|c: char| c == ',' || c.is_whitespace())
                        .find(|x| !x.is_empty())
                        .map(str::to_owned)
                })
            });
        names.push(first.unwrap_or_else(|| format!("(record {file})")));
    }
    names.sort();
    names
        .into_iter()
        .map(|h| {
            let code = if aib_cloud::edge::valid_domain(&h) {
                runner
                    .run(&curl_status(&h))
                    .ok()
                    .and_then(|c| c.trim().parse::<u16>().ok())
                    .filter(|c| *c != 0)
            } else {
                None
            };
            (h, code)
        })
        .collect()
}

fn curl_status(host: &str) -> Vec<String> {
    let resolve = format!("{host}:443:127.0.0.1");
    let url = format!("https://{host}/");
    edge(&[
        "curl",
        "-s",
        "-o",
        "/dev/null",
        "-m",
        "10",
        "-w",
        "%{http_code}",
        "--resolve",
        &resolve,
        &url,
    ])
}

/// Every other site answers as before. An answer that could not be had, then or now, is
/// not "the same".
pub fn same_answers(
    before: &[(String, Option<u16>)],
    now: &[(String, Option<u16>)],
) -> Result<(), String> {
    if let Some((h, _)) = before.iter().chain(now).find(|(_, c)| c.is_none()) {
        return Err(format!("another site could not be asked: {h}"));
    }
    if before != now {
        let show = |v: &[(String, Option<u16>)]| {
            v.iter()
                .map(|(h, c)| format!("{h}={}", c.unwrap_or(0)))
                .collect::<Vec<_>>()
                .join(" ")
        };
        return Err(format!(
            "another site does not answer as before: before {} now {}",
            show(before),
            show(now)
        ));
    }
    Ok(())
}

fn edge(rest: &[&str]) -> Vec<String> {
    let mut v = owned(&["pct", "exec", EDGE_CT, "--"]);
    v.extend(rest.iter().map(|s| (*s).to_owned()));
    v
}

/// Write `text` as the entry's configuration: beside the old one, validated, the old one
/// kept, swapped in, reloaded; a failed reload puts the old one back and reloads that.
/// Put `backup` back as the entry's configuration and reload it. `true` when both went.
fn edge_put_back(runner: &mut impl Runner, backup: &str) -> bool {
    let back = runner.run(&edge(&["cp", "-a", backup, CADDYFILE]));
    let again = runner.run(&edge(&["systemctl", "reload", "caddy"]));
    back.is_ok() && again.is_ok()
}

/// Every `edge_write` keeps the configuration it replaced as `Caddyfile.bak-<time>` in the
/// entry's container, and nothing here removes them (TODO, with the removal's backups:
/// keep the newest few, by a reviewed cleaning rule). Returns that backup's path.
fn edge_write(runner: &mut impl Runner, text: &str) -> Result<String, String> {
    edge_write_kept_as(runner, text, "")
}

/// [`edge_write`], the replaced configuration kept as `Caddyfile.bak-<time><tag>`: go-live
/// writes twice within a second or so, and its second backup must not take the first's name.
fn edge_write_kept_as(runner: &mut impl Runner, text: &str, tag: &str) -> Result<String, String> {
    // a block importing the cf-only snippet brings the snippet (ebab8 13:14 甲 2)
    let text = &aib_cloud::shield::with_snippet_where_imported(text).ok_or(
        "the new entry configuration cannot be read as blocks; nothing was written".to_owned(),
    )?;
    let write_new = format!("umask 022; cat > {CADDYFILE_NEW}");
    runner
        .run_input(&edge(&["sh", "-c", &write_new]), text.as_bytes())
        .map_err(|e| format!("the new entry configuration could not be written: {e}"))?;
    // the health log made Caddy's before a root validate can make it root's (90856 12-03)
    if let Some(prep) = aib_cloud::shield::health_log_prepare(text) {
        if let Err(e) = runner.run(&edge(&["sh", "-c", &prep])) {
            let _ = runner.run(&edge(&["rm", "-f", CADDYFILE_NEW]));
            return Err(format!(
                "the health log could not be made Caddy's; nothing was changed: {e}"
            ));
        }
    }
    if let Err(e) = runner.run(&edge(&[
        "caddy",
        "validate",
        "--config",
        CADDYFILE_NEW,
        "--adapter",
        "caddyfile",
    ])) {
        let _ = runner.run(&edge(&["rm", "-f", CADDYFILE_NEW]));
        return Err(format!(
            "the new entry configuration is not valid; nothing was changed: {e}"
        ));
    }
    let backup = format!("{CADDYFILE}.bak-{}{tag}", crate::probe::unix_now());
    runner
        .run(&edge(&["cp", "-a", CADDYFILE, &backup]))
        .map_err(|e| format!("the entry configuration could not be kept as {backup}: {e}"))?;
    runner
        .run(&edge(&["mv", "-f", CADDYFILE_NEW, CADDYFILE]))
        .map_err(|e| format!("the new entry configuration could not be put in place: {e}"))?;
    if let Err(e) = runner.run(&edge(&["systemctl", "reload", "caddy"])) {
        let back = edge_put_back(runner, &backup);
        return Err(format!(
            "the entry did not reload; the old configuration from {backup} {}: {e}",
            if back { "is back" } else { NOT_PUT_BACK }
        ));
    }
    Ok(backup)
}

/// What [`edge_write`]'s error says when the old configuration did not go back.
const NOT_PUT_BACK: &str = "could NOT be put back";

/// The entry step: the firewall live, the site's block added, every other site the same.
pub fn edge_step(
    runner: &mut impl Runner,
    paths: &HostPaths,
    spec: &SiteSpec,
) -> Result<(), String> {
    let chain = format!("veth{}i0-IN", spec.ct);
    let rules = runner
        .run(&owned(&["iptables", "-S", &chain]))
        .map_err(|e| format!("firewall_not_live: {chain} could not be read: {e}"))?;
    if !firewall_compiled(&rules, &spec.fw_group) {
        return Err(format!(
            "firewall_not_live: {chain} does not jump to GROUP-{}-IN yet; the entry was not changed",
            spec.fw_group
        ));
    }
    let now = runner
        .run(&edge(&["cat", CADDYFILE]))
        .map_err(|e| format!("the entry configuration could not be read: {e}"))?;
    let Some(text) = edge_with_site(&now, spec)? else {
        return Ok(());
    };
    let before = others(runner, &paths.records, &spec.code);
    same_answers(&before, &before)?;
    let backup = edge_write(runner, &text)?;
    let after = runner
        .run(&edge(&["cat", CADDYFILE]))
        .map_err(|e| format!("the entry configuration could not be read back: {e}"))?;
    if edge_with_site(&after, spec)?.is_some() {
        return Err("the entry configuration read back has no block for the site".to_owned());
    }
    let Err(changed) = same_answers(&before, &others(runner, &paths.records, &spec.code)) else {
        return Ok(());
    };
    // the new block changed another site: the old configuration goes back at once, and the
    // other sites are asked again (33e28, B4 M1)
    if !edge_put_back(runner, &backup) {
        return Err(format!(
            "{changed}; the old configuration from {backup} could NOT be put back"
        ));
    }
    let again = match same_answers(&before, &others(runner, &paths.records, &spec.code)) {
        Ok(()) => "the other sites answer as before again".to_owned(),
        Err(e) => format!("and still: {e}"),
    };
    Err(format!(
        "{changed}; the old configuration from {backup} is back and the site's block is off the entry, {again}"
    ))
}

// ------------------------------------------------------------------ health

/// Does the answer of the REST address (status line and headers, as `curl -D -` prints
/// them) say 200, or 401 (sign in first), with the site's own mark for `host`?
pub fn health_answer(headers: &str, host: &str) -> Result<(), String> {
    let status = headers
        .lines()
        .find(|l| l.starts_with("HTTP/"))
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|c| c.parse::<u16>().ok());
    if !matches!(status, Some(200 | 401)) {
        return Err(format!(
            "health: {host} answered {}",
            status.map_or("nothing".to_owned(), |c| c.to_string())
        ));
    }
    let mark = format!("<https://{host}/wp-json/>");
    let marked = headers.lines().any(|l| {
        l.split_once(':')
            .is_some_and(|(k, v)| k.trim().eq_ignore_ascii_case("link") && v.contains(&mark))
    });
    if marked {
        Ok(())
    } else {
        Err(format!(
            "health: {host} answered without its own mark {mark}"
        ))
    }
}

/// UTC date and time of `epoch` (`2026-11-11T04:14:39Z`), the records' form.
pub fn iso_utc(epoch: u64) -> String {
    let epoch = i64::try_from(epoch).unwrap_or(i64::MAX);
    let days = epoch.div_euclid(86_400);
    let secs = epoch.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        secs / 3600,
        (secs / 60) % 60,
        secs % 60
    )
}

/// The export list with the site's line added; the same list when it is there already.
/// A line for the code with other values is refused.
pub fn list_with_site(list: &str, spec: &SiteSpec) -> Result<String, String> {
    let line = format!("{} {} /var/www/{}", spec.code, spec.ct, spec.code);
    for l in list.lines() {
        if l.split_whitespace().next() == Some(spec.code.as_str()) {
            return if l.split_whitespace().collect::<Vec<_>>().join(" ") == line {
                Ok(list.to_owned())
            } else {
                Err(format!(
                    "the export list already has another line for {}: {l}",
                    spec.code
                ))
            };
        }
    }
    let mut out = list.to_owned();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(&line);
    out.push('\n');
    Ok(out)
}

fn write_new(path: &Path, text: &str, mode: u32) -> Result<(), String> {
    let dir = path.parent().ok_or("a file with no folder")?;
    let name = path
        .file_name()
        .ok_or("a file with no name")?
        .to_string_lossy()
        .into_owned();
    let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    let _ = fs::remove_file(&tmp);
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(&tmp)
        .map_err(|e| format!("{}: {e}", tmp.display()))?;
    f.write_all(text.as_bytes())
        .and_then(|()| f.sync_all())
        .map_err(|e| format!("{}: {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))?;
    let back = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if back == text {
        Ok(())
    } else {
        Err(format!("{}: read back differs", path.display()))
    }
}

/// How many times the health step asks the site before it stops.
pub const HEALTH_TRIES: u32 = 13;
/// The pause between two asks (12 pauses: about three minutes).
pub const HEALTH_PAUSE_SECS: &str = "15";

/// The health step, and the opening made a site: answer with the mark; the full record
/// written; the export list; the opening record moved to the opened ones. A full record already there for
/// another site is refused.
pub fn health_step(
    runner: &mut impl Runner,
    paths: &HostPaths,
    spec: &SiteSpec,
    opening: &Value,
) -> Result<(), String> {
    let created_at = started_at(opening);
    let host = first_host(spec)?;
    asked_until(runner, host, "/wp-json/", health_answer)?;
    let path = paths.records.join(format!("{}.json", spec.code));
    let mut record = aib_cloud::site::record(spec, &iso_utc(created_at));
    // the customer the opening was for owns the site: their key sees it from now on
    if let Some(tenant) = aib_cloud::site::record_tenant(opening) {
        record["tenant_id"] = json!(tenant);
    }
    crate::sitehostkey::carry(opening, &mut record);
    crate::siteinfocmd::carry_disk(opening, &mut record);
    let text = serde_json::to_string_pretty(&record).map_err(|e| e.to_string())? + "\n";
    match fs::read_to_string(&path) {
        Ok(there) if there == text => {}
        Ok(_) => {
            return Err(format!(
                "{}: a record that is not this opening's is there",
                path.display()
            ))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => write_new(&path, &text, 0o644)?,
        Err(e) => return Err(format!("{}: {e}", path.display())),
    }
    let list = match fs::read_to_string(&paths.sites_list) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("{}: {e}", paths.sites_list.display())),
    };
    let new_list = list_with_site(&list, spec)?;
    if new_list != list {
        write_new(&paths.sites_list, &new_list, 0o644)?;
    }
    // what the full record does not carry (the licences left for a person, what B3 left for
    // later, the administrators) stays on the host beside it, root only (33e28, B4 M2)
    fs::create_dir_all(&paths.opened).map_err(|e| format!("{}: {e}", paths.opened.display()))?;
    let kept = paths.opened.join(format!("{}.json", spec.code));
    let opened = serde_json::to_string_pretty(opening).map_err(|e| e.to_string())? + "\n";
    write_new(&kept, &opened, 0o600)?;
    let opening = paths.creating.join(format!("{}.json", spec.code));
    match fs::remove_file(&opening) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("{}: {e}", opening.display())),
    }
}

/// Ask `https://<host><path>` from the entry (by name, to itself) until `check` takes the
/// answer's status line and headers. The entry gets the site's certificate a while after it
/// reloads (audit 11-12 #3): the site is asked again at a fixed pause, about three minutes
/// in all, before the step stops on the last answer.
fn asked_until(
    runner: &mut impl Runner,
    host: &str,
    path: &str,
    check: fn(&str, &str) -> Result<(), String>,
) -> Result<(), String> {
    let resolve = format!("{host}:443:127.0.0.1");
    let url = format!("https://{host}{path}");
    let mut last = None;
    for attempt in 0..HEALTH_TRIES {
        if attempt > 0 {
            runner
                .run(&owned(&["sleep", HEALTH_PAUSE_SECS]))
                .map_err(|e| format!("health: pause: {e}"))?;
        }
        let answered = runner
            .run(&edge(&[
                "curl",
                "-s",
                "-o",
                "/dev/null",
                "-D",
                "-",
                "-m",
                "20",
                "--resolve",
                &resolve,
                &url,
            ]))
            .map_err(|e| format!("health: {host} could not be asked: {e}"))
            .and_then(|headers| check(&headers, host));
        match answered {
            Ok(()) => {
                last = None;
                break;
            }
            Err(e) => last = Some(e),
        }
    }
    match last {
        Some(why) => Err(format!(
            "{why} (asked {HEALTH_TRIES} times, {HEALTH_PAUSE_SECS} s apart)"
        )),
        None => Ok(()),
    }
}

/// What a person still has to do for an opened site, from its opening record: what B3 left
/// for later and every licence not done.
pub fn pending_of(record: &Value) -> Vec<String> {
    let mut out: Vec<String> = record
        .get("later")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    if let Some(licences) = record.get("licences").and_then(Value::as_object) {
        out.extend(
            licences
                .iter()
                .filter_map(|(name, w)| Some((name, w.as_str()?)))
                .filter(|(_, w)| *w != "done")
                .map(|(name, w)| format!("licence {name}: {w}")),
        );
    }
    out
}

/// The time an opening started, from its record (`started_at`); now when it has none.
pub fn started_at(record: &Value) -> u64 {
    record
        .get("started_at")
        .and_then(Value::as_u64)
        .unwrap_or_else(crate::probe::unix_now)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    fn spec() -> SiteSpec {
        SiteSpec::new(
            "s-b4test",
            131,
            41,
            &["b4.example.test"],
            true,
            "zh_TW",
            aib_cloud::site::Limits::START,
        )
        .unwrap()
    }

    fn scratch(name: &str) -> HostPaths {
        let d = std::env::temp_dir().join(format!("aib-b4-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        for sub in ["creating", "records", "secrets", "lxc", "firewall"] {
            fs::create_dir_all(d.join(sub)).unwrap();
        }
        fs::write(d.join("keys.env"), "SEOPRESS_PRO_LICENSE_KEY=\"tmplkey\"\n").unwrap();
        HostPaths {
            creating: d.join("creating"),
            lxc_conf: d.join("lxc"),
            firewall: d.join("firewall"),
            secrets: d.join("secrets"),
            site_admins: d.join("site-admins"),
            setup: PathBuf::from("/usr/local/sbin/ez2-site-setup"),
            package: d.join("wp-package"),
            package_conf: d.join("wp-package.conf"),
            records: d.join("records"),
            sites_list: d.join("sites.list"),
            keys: d.join("keys.env"),
            opened: d.join("opened"),
            cloudflare: d.join("cloudflare.env"),
            rosters: d.join("rosters"),
            cf_ledger: d.join("cloudflare.jsonl"),
        }
    }

    /// A host answering from a script; every command remembered.
    struct Host<F: FnMut(&[String]) -> Result<String, String>> {
        calls: Vec<String>,
        fed: Vec<String>,
        answer: F,
    }

    impl<F: FnMut(&[String]) -> Result<String, String>> Runner for Host<F> {
        fn run(&mut self, argv: &[String]) -> Result<String, String> {
            self.calls.push(argv.join(" "));
            (self.answer)(argv)
        }
        fn run_input(&mut self, argv: &[String], input: &[u8]) -> Result<String, String> {
            self.calls.push(argv.join(" "));
            self.fed.push(String::from_utf8_lossy(input).into_owned());
            (self.answer)(argv)
        }
    }

    fn host<F: FnMut(&[String]) -> Result<String, String>>(answer: F) -> Host<F> {
        Host {
            calls: Vec::new(),
            fed: Vec::new(),
            answer,
        }
    }

    // ---- licences

    #[test]
    fn a_key_file_value_is_read_without_its_quotes() {
        let t = "# keys\nOTHER=x\nSEOPRESS_PRO_LICENSE_KEY='abc'\n";
        assert_eq!(
            env_value(t, "SEOPRESS_PRO_LICENSE_KEY").as_deref(),
            Some("abc")
        );
        assert_eq!(
            env_value("SEOPRESS_PRO_LICENSE_KEY=\n", "SEOPRESS_PRO_LICENSE_KEY"),
            None
        );
        assert_eq!(
            env_value(
                "SEOPRESS_PRO_LICENSE_KEY_OLD=x\n",
                "SEOPRESS_PRO_LICENSE_KEY"
            ),
            None
        );
    }

    #[test]
    fn only_the_vendor_s_own_words_count_for_seopress() {
        assert_eq!(
            seopress_answer("SP license=valid left=3\n"),
            License::Active
        );
        assert_eq!(
            seopress_answer("noise\nSP license=site_inactive left=2\n"),
            License::Inactive
        );
        assert_eq!(
            seopress_answer("SP license=site_inactive left=0\n"),
            License::Quota
        );
        assert_eq!(
            seopress_answer("SP license=expired left=na\n"),
            License::NotValid
        );
        assert_eq!(seopress_answer("SP none\n"), License::Unknown);
        assert_eq!(seopress_answer("SP unknown\n"), License::Unknown);
        assert_eq!(seopress_answer(""), License::Unknown);
    }

    /// A site whose key is `key` and whose vendor says `before`, then `after` once the
    /// activation ran.
    fn sp_site(
        key: &'static str,
        before: &'static str,
        after: &'static str,
    ) -> impl FnMut(&[String]) -> Result<String, String> {
        let mut activated = false;
        move |argv: &[String]| {
            let a = argv.join(" ");
            if a.contains("option get seopress_pro_license_key") {
                Ok(format!("{key}\n"))
            } else if a.contains("license activate") {
                activated = true;
                Ok(String::new())
            } else if a.contains(" eval ") {
                Ok(if activated { after } else { before }.to_owned())
            } else {
                Err(format!("unexpected: {a}"))
            }
        }
    }

    #[test]
    fn seopress_is_activated_when_the_site_holds_the_template_s_key() {
        let paths = scratch("sp-ok");
        let mut h = host(sp_site(
            "tmplkey",
            "SP license=site_inactive left=5\n",
            "SP license=valid left=4\n",
        ));
        let mut rec = json!({});
        licences_step(&mut h, &paths, &spec(), &mut rec).unwrap();
        assert_eq!(rec["licences"]["seopress"], "done");
        assert_eq!(
            rec["licences"]["flyingpress"],
            "flyingpress:activate_by_hand"
        );
        assert!(h
            .calls
            .iter()
            .any(|c| c.ends_with("seopress-pro license activate")));
        // the template's key is never an argument
        assert!(h.calls.iter().all(|c| !c.contains("tmplkey")));
    }

    #[test]
    fn another_key_in_the_site_is_left_for_a_person_and_nothing_is_activated() {
        let paths = scratch("sp-other");
        let mut h = host(sp_site(
            "someone-elses",
            "SP license=site_inactive left=5\n",
            "",
        ));
        let mut rec = json!({});
        licences_step(&mut h, &paths, &spec(), &mut rec).unwrap();
        assert_eq!(
            rec["licences"]["seopress"],
            "seopress:key_not_the_template's"
        );
        assert!(h.calls.iter().all(|c| !c.contains("license activate")));
    }

    #[test]
    fn no_room_left_or_no_answer_stops_with_the_vendor_s_word() {
        let paths = scratch("sp-quota");
        let mut h = host(sp_site("tmplkey", "SP license=site_inactive left=0\n", ""));
        let e = licences_step(&mut h, &paths, &spec(), &mut json!({})).unwrap_err();
        assert!(e.starts_with("license_quota"), "{e}");
        let mut h = host(sp_site("tmplkey", "SP unknown\n", ""));
        let e = licences_step(&mut h, &paths, &spec(), &mut json!({})).unwrap_err();
        assert!(e.starts_with("license_unknown"), "{e}");
        assert!(h.calls.iter().all(|c| !c.contains("license activate")));
    }

    #[test]
    fn an_activation_the_vendor_does_not_confirm_is_a_failure() {
        let paths = scratch("sp-after");
        let mut h = host(sp_site(
            "tmplkey",
            "SP license=site_inactive left=5\n",
            "SP license=site_inactive left=5\n",
        ));
        let e = licences_step(&mut h, &paths, &spec(), &mut json!({})).unwrap_err();
        assert!(e.starts_with("license_inactive"), "{e}");
    }

    #[test]
    fn a_blank_site_has_no_licences() {
        let paths = scratch("sp-blank");
        let blank = SiteSpec::new(
            "s-b4blnk",
            131,
            41,
            &["b4.example.test"],
            false,
            "zh_TW",
            aib_cloud::site::Limits::START,
        )
        .unwrap();
        let mut h = host(|a: &[String]| Err(format!("unexpected: {}", a.join(" "))));
        let mut rec = json!({});
        licences_step(&mut h, &paths, &blank, &mut rec).unwrap();
        assert_eq!(rec["licences"], json!({}));
        assert!(h.calls.is_empty());
    }

    // ---- entry

    #[test]
    fn a_firewall_is_live_only_when_its_chain_jumps_to_the_group() {
        let live = "-N veth131i0-IN\n-A veth131i0-IN -j GROUP-ez2-site-v1-IN\n";
        assert!(firewall_compiled(live, "ez2-site-v1"));
        assert!(!firewall_compiled("-N veth131i0-IN\n", "ez2-site-v1"));
        assert!(!firewall_compiled(live, "ez2-site-v2"));
    }

    const OTHER: &str = "(ez2_whitelabel) {\n}\n\n# site:site1\nhost-site1.example.test {\n\timport ez2_whitelabel\n}\n";

    /// Plan A: a new site's block goes in front of the catch-all, which stays the last block,
    /// and the guarded file stays guarded.
    #[test]
    fn a_new_block_goes_before_the_catch_all() {
        let s = spec();
        let base = aib_cloud::shield::with_guard(OTHER).unwrap();
        let text = edge_with_site(&base, &s).unwrap().unwrap();
        assert!(
            text.trim_end()
                .ends_with(aib_cloud::shield::CATCHALL_BLOCK.trim_end()),
            "reason: catchall_still_last"
        );
        assert_eq!(
            text.matches("# site:s-b4test").count(),
            1,
            "reason: block_once"
        );
        assert!(
            text.find("# site:s-b4test") < text.find("# ez2 catch-all"),
            "reason: block_before_catchall"
        );
        let left: Vec<_> =
            aib_cloud::shield::findings(&text, &[("site1", "host-site1.example.test")])
                .into_iter()
                .map(|f| (f.at, f.what))
                .collect();
        assert_eq!(left, [], "reason: still_guarded");
        assert_eq!(
            edge_with_site(&text, &s).unwrap(),
            None,
            "reason: second_add_nothing"
        );
    }

    #[test]
    fn the_site_s_block_is_added_once_and_nothing_else_moves() {
        let s = spec();
        let text = edge_with_site(OTHER, &s).unwrap().unwrap();
        assert!(text.starts_with(OTHER));
        assert!(text.contains("# site:s-b4test\nb4.example.test {\n\timport ez2_whitelabel\n"));
        assert!(text.contains("reverse_proxy 10.77.0.41:80"));
        // already there as it would be written: nothing to do
        assert_eq!(edge_with_site(&text, &s).unwrap(), None);
    }

    #[test]
    fn a_marker_or_a_name_already_on_the_entry_is_refused() {
        let s = spec();
        let marked = format!("{OTHER}\n# site:s-b4test\nold.example.test {{\n}}\n");
        assert!(edge_with_site(&marked, &s).is_err());
        let named = format!("{OTHER}\n# site:x\nb4.example.test, www.x.test {{\n}}\n");
        assert!(edge_with_site(&named, &s).is_err());
        // a comment naming it does not count
        let comment = format!("{OTHER}\n# was b4.example.test once\n");
        assert!(edge_with_site(&comment, &s).unwrap().is_some());
    }

    #[test]
    fn other_sites_must_answer_as_before_and_no_answer_is_never_the_same() {
        let a = |c| vec![("x.test".to_owned(), c)];
        assert!(same_answers(&a(Some(200)), &a(Some(200))).is_ok());
        assert!(same_answers(&a(Some(200)), &a(Some(502))).is_err());
        assert!(same_answers(&a(None), &a(None)).is_err());
        assert!(same_answers(&[], &[]).is_ok());
    }

    /// An entry that keeps its configuration in memory; `reload_ok` decides the reload,
    /// `answers` what the other site says through it.
    fn entry(
        firewall: &'static str,
        reload_ok: bool,
        mut answers: Vec<&'static str>,
    ) -> impl FnMut(&[String]) -> Result<String, String> {
        let mut file = OTHER.to_owned();
        let mut new: Option<String> = None;
        let mut backup: Option<String> = None;
        let mut reloads = 0;
        move |argv: &[String]| {
            let a = argv.join(" ");
            if a.starts_with("iptables -S veth131i0-IN") {
                return Ok(firewall.to_owned());
            }
            if a.contains("curl") && a.contains("%{http_code}") {
                return Ok(if answers.len() > 1 {
                    answers.remove(0)
                } else {
                    answers[0]
                }
                .to_owned());
            }
            if a.ends_with("cat /etc/caddy/Caddyfile") {
                return Ok(file.clone());
            }
            if a.contains("caddy validate") {
                return Ok(String::new());
            }
            if a.contains("cp -a /etc/caddy/Caddyfile /etc/caddy/Caddyfile.bak-") {
                backup = Some(file.clone());
                return Ok(String::new());
            }
            if a.contains("mv -f") {
                file = new.take().ok_or("no new file")?;
                return Ok(String::new());
            }
            if a.contains("Caddyfile.bak-") && a.ends_with("/etc/caddy/Caddyfile") {
                file = backup.clone().ok_or("no backup")?;
                return Ok(String::new());
            }
            if a.contains("systemctl reload caddy") {
                reloads += 1;
                return if reload_ok || reloads > 1 {
                    Ok(String::new())
                } else {
                    Err("reload failed".to_owned())
                };
            }
            if a.contains("cat > /etc/caddy/Caddyfile.ez2-new") {
                new = Some(String::new());
                return Ok(String::new());
            }
            if a.contains("rm -f") {
                return Ok(String::new());
            }
            Err(format!("unexpected: {a}"))
        }
    }

    /// The entry as the shield functions see it: the file, the new file being written, the
    /// kept copy, what `caddy adapt` gives, whether reload works, and a change `mv` makes to
    /// what lands (a read-back that is not what was written).
    struct ShieldEntry {
        file: String,
        new: Option<String>,
        backup: Option<String>,
        adapt: Option<String>,
        reload_ok: bool,
        spoil: Option<(&'static str, &'static str)>,
        calls: Vec<String>,
        health_dir: Option<String>,
    }

    impl ShieldEntry {
        fn new(file: &str) -> Self {
            ShieldEntry {
                file: file.to_owned(),
                new: None,
                backup: None,
                adapt: Some("{}".to_owned()),
                reload_ok: true,
                spoil: None,
                calls: Vec::new(),
                health_dir: None,
            }
        }
    }

    impl Runner for ShieldEntry {
        fn run(&mut self, argv: &[String]) -> Result<String, String> {
            let a = argv.join(" ");
            self.calls.push(a.clone());
            if a.ends_with("cat /etc/caddy/Caddyfile") {
                return Ok(self.file.clone());
            }
            if a.contains("find /srv/health") {
                return self
                    .health_dir
                    .clone()
                    .ok_or_else(|| "find failed".to_owned());
            }
            if a.contains("caddy adapt") {
                return self.adapt.clone().ok_or_else(|| "adapt failed".to_owned());
            }
            if a.contains("caddy validate") || a.contains("rm -f") || a.contains("runuser -u caddy")
            {
                return Ok(String::new());
            }
            if a.contains("cp -a /etc/caddy/Caddyfile /etc/caddy/Caddyfile.bak-") {
                self.backup = Some(self.file.clone());
                return Ok(String::new());
            }
            if a.contains("mv -f") {
                let mut n = self.new.take().ok_or("no new file")?;
                if let Some((from, to)) = self.spoil {
                    n = n.replacen(from, to, 1);
                }
                self.file = n;
                return Ok(String::new());
            }
            if a.contains("Caddyfile.bak-") && a.ends_with("/etc/caddy/Caddyfile") {
                self.file = self.backup.clone().ok_or("no backup")?;
                return Ok(String::new());
            }
            if a.contains("systemctl reload caddy") {
                return if self.reload_ok
                    || self.calls.iter().filter(|c| c.contains("reload")).count() > 1
                {
                    Ok(String::new())
                } else {
                    Err("reload failed".to_owned())
                };
            }
            Err(format!("unexpected: {a}"))
        }
        fn run_input(&mut self, argv: &[String], input: &[u8]) -> Result<String, String> {
            self.calls.push(argv.join(" "));
            self.new = Some(String::from_utf8_lossy(input).into_owned());
            Ok(String::new())
        }
    }

    const OLD_ENTRY: &str = "{\n\temail x@example.test\n}\n\n(ez2_whitelabel) {\n\theader -Server\n}\n\n# site:site1\nsite1.example.test {\n\timport ez2_whitelabel\n\treverse_proxy 10.77.0.41:80\n}\n\n# site:s-ownown\nown.example {\n\timport ez2_whitelabel\n\treverse_proxy 10.77.0.42:80\n}\n";

    /// Plan A (ebab8 10:07 1): every platform block guarded, written the checked way, read
    /// back clean; a live own domain's block left as it is; a second apply writes nothing.
    #[test]
    fn shield_apply_guards_every_platform_block_and_reads_back() {
        let own = vec![("s-ownown".to_owned(), "own.example".to_owned())];
        let mut h = ShieldEntry::new(OLD_ENTRY);
        let backup = shield_apply(&mut h, &own).expect("apply");
        assert!(backup.is_some(), "reason: shield_written");
        assert_eq!(
            aib_cloud::shield::findings(&h.file, &[("s-ownown", "own.example")]),
            [],
            "reason: shield_clean"
        );
        assert!(
            h.file.contains(
                "own.example {\n\timport ez2_whitelabel\n\treverse_proxy 10.77.0.42:80\n}\n"
            ),
            "reason: shield_own_untouched"
        );
        let order: Vec<&str> = h
            .calls
            .iter()
            .filter_map(|c| {
                [
                    "caddy validate",
                    "Caddyfile.bak-",
                    "mv -f",
                    "systemctl reload",
                ]
                .into_iter()
                .find(|w| c.contains(w))
            })
            .collect();
        assert_eq!(
            order,
            [
                "caddy validate",
                "Caddyfile.bak-",
                "mv -f",
                "systemctl reload"
            ],
            "reason: shield_order"
        );
        let before = h.calls.len();
        assert_eq!(
            shield_apply(&mut h, &own),
            Ok(None),
            "reason: shield_twice_nothing"
        );
        assert_eq!(h.calls.len(), before + 1, "reason: shield_twice_reads_only");
        // the own site, once not live, is guarded too
        let mut all = ShieldEntry::new(OLD_ENTRY);
        shield_apply(&mut all, &[]).expect("apply all");
        assert_eq!(
            aib_cloud::shield::findings(&all.file, &[]),
            [],
            "reason: shield_all"
        );
    }

    /// A reload that fails, or a file that does not read back as written and guarded, puts
    /// the old file back.
    #[test]
    fn shield_apply_puts_the_old_file_back_when_it_does_not_hold() {
        let mut h = ShieldEntry::new(OLD_ENTRY);
        h.reload_ok = false;
        assert!(
            shield_apply(&mut h, &[]).is_err(),
            "reason: shield_reload_err"
        );
        assert_eq!(h.file, OLD_ENTRY, "reason: shield_reload_back");
        let mut h = ShieldEntry::new(OLD_ENTRY);
        h.spoil = Some(("\t\timport ez2_cf_only\n", ""));
        let e = shield_apply(&mut h, &[]).unwrap_err();
        assert!(
            e.contains("did not read back guarded"),
            "reason: shield_readback_err {e}"
        );
        assert_eq!(h.file, OLD_ENTRY, "reason: shield_readback_back");
    }

    /// The read-back names each block that is not guarded; what cannot be read is a finding,
    /// and an adapt output with no servers is one too.
    #[test]
    fn shield_check_names_blocks_and_never_passes_what_it_could_not_read() {
        let mut h = ShieldEntry::new(OLD_ENTRY);
        let left = shield_check(&mut h, &[("s-ownown".to_owned(), "own.example".to_owned())]);
        assert!(
            left.contains(&"site1 block_not_guarded".to_owned()),
            "reason: check_names {left:?}"
        );
        assert!(
            !left.iter().any(|l| l.starts_with("s-ownown")),
            "reason: check_own_exempt"
        );
        shield_apply(&mut h, &[]).unwrap();
        assert_eq!(
            shield_check(&mut h, &[]),
            ["adapt no_http_servers"],
            "reason: check_only_adapt_left"
        );
        h.adapt = Some(r#"{"apps":{"http":{"servers":{"s":{"trusted_proxies":{}}}}}}"#.to_owned());
        assert!(
            shield_check(&mut h, &[]).contains(&"adapt trusted_proxies".to_owned()),
            "reason: check_adapt_words"
        );
        h.adapt = None;
        assert!(
            shield_check(&mut h, &[]).contains(&"adapt unreadable".to_owned()),
            "reason: check_adapt_unreadable"
        );
        struct Gone;
        impl Runner for Gone {
            fn run(&mut self, _: &[String]) -> Result<String, String> {
                Err("no".to_owned())
            }
        }
        assert!(
            shield_check(&mut Gone, &[]).contains(&"entry unreadable".to_owned()),
            "reason: check_entry_unreadable"
        );
    }

    /// (ebab8 12-05 12:57 / 13:05 甲 b, 3e53b CHECKLIST 3-4, 7) `--file`: the text check reads
    /// the text given and `caddy adapt` a copy of it made in the edge container through `dd`'s
    /// standard input (never /dev/stdin), removed after; the live entry is not read or written.
    #[test]
    fn shield_check_text_reads_only_the_text_given() {
        #[derive(Default)]
        struct Edge {
            mktemp: Option<String>,
            adapt_ok: bool,
            fed: Vec<u8>,
            calls: Vec<String>,
        }
        impl Runner for Edge {
            fn run(&mut self, argv: &[String]) -> Result<String, String> {
                let a = argv.join(" ");
                self.calls.push(a.clone());
                if a.ends_with(" mktemp /run/ez2-shield.XXXXXX") {
                    return self.mktemp.clone().ok_or_else(|| "no".to_owned());
                }
                if a.contains(" caddy adapt --config /run/ez2-shield.aB3dE9 --adapter caddyfile") {
                    return if self.adapt_ok {
                        Ok("{}".to_owned())
                    } else {
                        Err("adapt failed".to_owned())
                    };
                }
                if a.ends_with(" rm -f -- /run/ez2-shield.aB3dE9") {
                    return Ok(String::new());
                }
                Err(format!("not expected: {a}"))
            }
            fn run_input(&mut self, argv: &[String], input: &[u8]) -> Result<String, String> {
                let a = argv.join(" ");
                self.calls.push(format!("{a} <input"));
                if a.ends_with(" dd of=/run/ez2-shield.aB3dE9 status=none") {
                    self.fed = input.to_vec();
                    return Ok(String::new());
                }
                Err(format!("not expected: {a}"))
            }
        }
        let mut guarded = ShieldEntry::new(OLD_ENTRY);
        shield_apply(&mut guarded, &[]).unwrap();
        let mut h = Edge {
            mktemp: Some("/run/ez2-shield.aB3dE9\n".to_owned()),
            adapt_ok: true,
            ..Edge::default()
        };
        assert_eq!(
            shield_check_text(&mut h, &[], None, &[], &guarded.file),
            ["adapt no_http_servers"],
            "reason: text_guarded {:?}",
            h.calls
        );
        assert_eq!(h.fed, guarded.file.as_bytes(), "reason: text_fed_whole");
        assert_eq!(
            h.calls
                .iter()
                .map(|c| c.rsplit(" -- ").next().unwrap_or(""))
                .collect::<Vec<_>>(),
            [
                "mktemp /run/ez2-shield.XXXXXX",
                "dd of=/run/ez2-shield.aB3dE9 status=none <input",
                "caddy adapt --config /run/ez2-shield.aB3dE9 --adapter caddyfile",
                "/run/ez2-shield.aB3dE9",
            ],
            "reason: text_copy_adapt_remove {:?}",
            h.calls
        );
        assert!(
            h.calls
                .iter()
                .all(|c| !c.contains("/dev/stdin") && !c.contains("/etc/caddy/Caddyfile")),
            "reason: text_no_stdin_reopen_no_live {:?}",
            h.calls
        );
        // the findings are the text's
        assert!(
            shield_check_text(&mut h, &[], None, &[], OLD_ENTRY)
                .contains(&"site1 block_not_guarded".to_owned()),
            "reason: text_findings_are_the_texts"
        );
        // adapt failing: a finding, and the copy is removed all the same
        h.adapt_ok = false;
        h.calls.clear();
        assert!(
            shield_check_text(&mut h, &[], None, &[], &guarded.file)
                .contains(&"adapt unreadable".to_owned()),
            "reason: text_adapt_failed_finding"
        );
        assert!(
            h.calls
                .last()
                .is_some_and(|c| c.ends_with(" rm -f -- /run/ez2-shield.aB3dE9")),
            "reason: text_removed_after_failed_adapt {:?}",
            h.calls
        );
        // mktemp saying something else: nothing fed, nothing removed, adapt unreadable
        for said in [
            None,
            Some("/etc/caddy/Caddyfile\n"),
            Some("/run/ez2-shield.aB3dE9 x\n"),
        ] {
            h.mktemp = said.map(str::to_owned);
            h.calls.clear();
            assert!(
                shield_check_text(&mut h, &[], None, &[], &guarded.file)
                    .contains(&"adapt unreadable".to_owned())
                    && h.calls.len() == 1,
                "reason: text_mktemp_untrusted {said:?} {:?}",
                h.calls
            );
        }
        // the live check reads the live entry as before
        let mut live = ShieldEntry::new(&guarded.file);
        let _ = shield_check_full(&mut live, &[], None, &[]);
        assert!(
            live.calls
                .iter()
                .any(|c| c.ends_with("cat /etc/caddy/Caddyfile"))
                && live
                    .calls
                    .iter()
                    .any(|c| c.contains("adapt --config /etc/caddy/Caddyfile ")),
            "reason: live_still_reads_entry {:?}",
            live.calls
        );
    }

    /// (ANS-s6-platform-block) The platform's own block, guarded and under its mark, keeps the
    /// entry guarded once its names are on the platform list; without the list it is refused.
    #[test]
    fn shield_check_reads_the_platform_block_with_the_platform_list() {
        let mut h = ShieldEntry::new(OLD_ENTRY);
        shield_apply(&mut h, &[]).unwrap();
        let own = "# ez2:own ez2page\nez2.page, *.ez2.page {\n\timport ez2_whitelabel\n\troute {\n\t\timport ez2_cf_only\n\t\treverse_proxy 10.77.0.124:80\n\t}\n}\n\n";
        h.file = h.file.replace(
            aib_cloud::shield::CATCHALL_BLOCK,
            &format!("{own}{}", aib_cloud::shield::CATCHALL_BLOCK),
        );
        let ours = vec!["ez2.page".to_owned()];
        assert_eq!(
            shield_check_full(&mut h, &[], None, &ours),
            ["adapt no_http_servers"],
            "reason: own_block_guarded_with_list"
        );
        let left = shield_check_full(&mut h, &[], None, &[]);
        assert!(
            left.contains(&"ez2page own_names_not_platform".to_owned()),
            "reason: own_block_without_list {left:?}"
        );
        // the list as the host reads it: whole and within its bound, else none
        let dir = std::env::temp_dir().join(format!("ez2own-list-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("platform-domains");
        std::fs::write(&f, "# ours\nez2.page\n").unwrap();
        assert_eq!(platform_list_from(&f), ours, "reason: list_read");
        let long = format!("ez2.page\n{}", "# pad\n".repeat(700));
        assert!(long.len() as u64 > PLATFORM_LIST_MAX);
        std::fs::write(&f, long).unwrap();
        assert!(platform_list_from(&f).is_empty(), "reason: list_too_long");
        assert!(
            platform_list_from(&dir.join("absent")).is_empty(),
            "reason: list_absent"
        );
        // not a regular file: a FIFO is not waited on, a folder is no list (f163c r3 N3)
        let fifo = dir.join("fifo");
        nix::unistd::mkfifo(&fifo, nix::sys::stat::Mode::from_bits_truncate(0o600)).unwrap();
        assert!(platform_text_from(&fifo).is_none(), "reason: list_fifo");
        assert!(platform_list_from(&fifo).is_empty(), "reason: list_fifo");
        assert!(platform_text_from(&dir).is_none(), "reason: list_folder");
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn with_other_record(paths: &HostPaths) {
        fs::write(
            paths.records.join("site1.json"),
            r#"{"site":"site1","hosts":"host-site1.example.test,ez2.example.test"}"#,
        )
        .unwrap();
    }

    #[test]
    fn the_entry_is_changed_only_when_the_firewall_is_live() {
        let paths = scratch("edge-fw");
        with_other_record(&paths);
        let mut h = host(entry("-N veth131i0-IN\n", true, vec!["200"]));
        let e = edge_step(&mut h, &paths, &spec()).unwrap_err();
        assert!(e.starts_with("firewall_not_live"), "{e}");
        assert!(h.calls.iter().all(|c| !c.contains("Caddyfile")));
    }

    #[test]
    fn the_entry_step_adds_the_block_and_the_other_site_still_answers() {
        let paths = scratch("edge-ok");
        with_other_record(&paths);
        let mut h = host(entry(
            "-A veth131i0-IN -j GROUP-ez2-site-v1-IN\n",
            true,
            vec!["200"],
        ));
        // the fake keeps the fed text as the new file
        edge_step_fed(&mut h, &paths).unwrap();
        assert_eq!(h.fed.len(), 1);
        assert!(h.fed[0].contains("# site:s-b4test"));
        // (ebab8 13:14 甲 2) an entry from before the shield has no snippet: the new block
        // imports it, so the written file brings it once, and nothing else of the shield
        let snippet = aib_cloud::site::caddy_cf_only_snippet();
        assert!(
            !OTHER.contains("ez2_cf_only"),
            "the fake entry is from before the shield"
        );
        assert_eq!(
            h.fed[0].matches(snippet.as_str()).count(),
            1,
            "reason: new_block_brings_the_snippet"
        );
        assert!(
            !h.fed[0].contains(aib_cloud::shield::CATCHALL_BLOCK),
            "reason: no_catch_all_with_the_snippet"
        );
        let order: Vec<&str> = h
            .calls
            .iter()
            .filter_map(|c| {
                [
                    "caddy validate",
                    "cp -a /etc/caddy/Caddyfile /etc/caddy/Caddyfile.bak",
                    "mv -f",
                    "systemctl reload",
                ]
                .into_iter()
                .find(|w| c.contains(w))
            })
            .collect();
        assert_eq!(
            order,
            [
                "caddy validate",
                "cp -a /etc/caddy/Caddyfile /etc/caddy/Caddyfile.bak",
                "mv -f",
                "systemctl reload"
            ]
        );
    }

    /// (ebab8 14:22, c2f0b r5 L) once the shield is on, an archived site's block is the
    /// suspended shape behind the same guard, and the next site's opening asks every record,
    /// the archived one too, from inside the entry: the guard lets the loopback through, so
    /// the archived site's 503 is an answer, and the opening goes on.
    #[test]
    fn an_archived_site_s_503_by_the_loopback_is_an_answer_and_the_opening_goes_on() {
        // the archived block imports the guard, and the guard lets the loopback through
        let archived = aib_cloud::site::SiteSpec::new(
            "site9",
            119,
            19,
            &["host-site9.example.test"],
            true,
            "zh_TW",
            aib_cloud::site::Limits::TEST_TIER,
        )
        .unwrap();
        let block = aib_cloud::site::caddy_block_suspended(&archived, "/srv/errors/suspended.html");
        assert!(
            block.contains("\troute {\n\t\timport ez2_cf_only\n") && block.contains("status 503"),
            "reason: archived_block_guarded"
        );
        let guard = aib_cloud::site::caddy_cf_only_snippet();
        let not_cf = guard
            .lines()
            .find(|l| l.contains("@not_cf not remote_ip"))
            .unwrap_or("");
        assert!(
            not_cf.split_whitespace().any(|w| w == "127.0.0.1/32"),
            "reason: guard_lets_the_loopback_through"
        );
        let paths = scratch("edge-archived");
        with_other_record(&paths);
        fs::write(
            paths.records.join("site9.json"),
            r#"{"site":"site9","hosts":"host-site9.example.test","state":"archived"}"#,
        )
        .unwrap();
        // records sorted: site1 then site9; before and after the write, 200 and 503
        let mut h = host(entry(
            "-A veth131i0-IN -j GROUP-ez2-site-v1-IN\n",
            true,
            vec!["200", "503", "200", "503"],
        ));
        edge_step_fed(&mut h, &paths).expect("reason: archived_503_lets_the_opening_go_on");
        assert!(
            h.calls
                .iter()
                .any(|c| c.contains("--resolve host-site9.example.test:443:127.0.0.1")),
            "reason: archived_site_asked_by_the_loopback"
        );
        let mut again = host(entry("", true, vec!["200", "503"]));
        assert_eq!(
            others(&mut again, &paths.records, "s-b4test"),
            [
                ("host-site1.example.test".to_owned(), Some(200)),
                ("host-site9.example.test".to_owned(), Some(503)),
            ],
            "reason: archived_503_is_an_answer"
        );
    }

    #[test]
    fn a_failed_reload_puts_the_old_configuration_back() {
        let paths = scratch("edge-reload");
        with_other_record(&paths);
        let mut h = host(entry(
            "-A veth131i0-IN -j GROUP-ez2-site-v1-IN\n",
            false,
            vec!["200"],
        ));
        let e = edge_step_fed(&mut h, &paths).unwrap_err();
        assert!(e.contains("did not reload") && e.contains("is back"), "{e}");
        assert_eq!(
            h.calls
                .iter()
                .filter(|c| c.contains("systemctl reload"))
                .count(),
            2
        );
        assert!(h
            .calls
            .iter()
            .any(|c| c.contains("cp -a /etc/caddy/Caddyfile.bak-")));
    }

    #[test]
    fn another_site_that_answers_differently_after_is_a_failure() {
        let paths = scratch("edge-other");
        with_other_record(&paths);
        let mut h = host(entry(
            "-A veth131i0-IN -j GROUP-ez2-site-v1-IN\n",
            true,
            vec!["200", "502"],
        ));
        let e = edge_step_fed(&mut h, &paths).unwrap_err();
        assert!(e.contains("does not answer as before"), "{e}");
    }

    #[test]
    fn a_block_that_changes_another_site_is_taken_off_the_entry_again() {
        let paths = scratch("edge-back");
        with_other_record(&paths);
        // before 200, with the block 502, with the old configuration back 200
        let mut h = host(entry(
            "-A veth131i0-IN -j GROUP-ez2-site-v1-IN\n",
            true,
            vec!["200", "502", "200"],
        ));
        let e = edge_step_fed(&mut h, &paths).unwrap_err();
        assert!(e.contains("does not answer as before"), "{e}");
        assert!(
            e.contains("is back") && e.contains("answer as before again"),
            "{e}"
        );
        assert!(h
            .calls
            .iter()
            .any(|c| c.contains("cp -a /etc/caddy/Caddyfile.bak-")));
        assert_eq!(
            h.calls
                .iter()
                .filter(|c| c.contains("systemctl reload"))
                .count(),
            2
        );
        assert_eq!(
            h.calls
                .iter()
                .filter(|c| c.contains("%{http_code}"))
                .count(),
            3
        );
    }

    #[test]
    fn what_a_person_still_has_to_do_comes_from_the_record() {
        let rec = json!({
            "later": ["fp_site_key: F1 is not open", "setup_log: x stays in the container"],
            "licences": {"seopress": "done", "freemius": "freemius:first_back_office_visit"},
        });
        assert_eq!(
            pending_of(&rec),
            [
                "fp_site_key: F1 is not open",
                "setup_log: x stays in the container",
                "licence freemius: freemius:first_back_office_visit",
            ]
        );
        assert!(pending_of(&json!({})).is_empty());
    }

    /// The fake entry needs what was fed to `cat >`: hand it over before `mv`.
    fn edge_step_fed<F: FnMut(&[String]) -> Result<String, String>>(
        h: &mut Host<F>,
        paths: &HostPaths,
    ) -> Result<(), String> {
        struct Bridge<'a, F: FnMut(&[String]) -> Result<String, String>> {
            inner: &'a mut Host<F>,
            fed: Option<String>,
            file: Option<String>,
        }
        impl<F: FnMut(&[String]) -> Result<String, String>> Runner for Bridge<'_, F> {
            fn run(&mut self, argv: &[String]) -> Result<String, String> {
                let a = argv.join(" ");
                if a.contains("mv -f") {
                    self.inner.calls.push(a);
                    self.file = self.fed.take();
                    return if self.file.is_some() {
                        Ok(String::new())
                    } else {
                        Err("no new file".to_owned())
                    };
                }
                if a.ends_with("cat /etc/caddy/Caddyfile") {
                    if let Some(f) = &self.file {
                        self.inner.calls.push(a);
                        return Ok(f.clone());
                    }
                }
                if a.contains("Caddyfile.bak-")
                    && a.ends_with("/etc/caddy/Caddyfile")
                    && !a.contains("cp -a /etc/caddy/Caddyfile /")
                {
                    self.file = None;
                }
                self.inner.run(argv)
            }
            fn run_input(&mut self, argv: &[String], input: &[u8]) -> Result<String, String> {
                self.fed = Some(String::from_utf8_lossy(input).into_owned());
                self.inner.run_input(argv, input)
            }
        }
        let mut b = Bridge {
            inner: h,
            fed: None,
            file: None,
        };
        edge_step(&mut b, paths, &spec())
    }

    // ---- health

    #[test]
    fn health_needs_200_and_the_site_s_own_mark() {
        let ok = "HTTP/2 200 \r\ncontent-type: text/html\r\nlink: <https://b4.example.test/wp-json/>; rel=\"https://api.w.org/\"\r\n";
        assert!(health_answer(ok, "b4.example.test").is_ok());
        let other = ok.replace("b4.example.test/wp-json", "template.example.test/wp-json");
        assert!(health_answer(&other, "b4.example.test").is_err());
        let code = ok.replace("HTTP/2 200", "HTTP/2 503");
        assert!(health_answer(&code, "b4.example.test").is_err());
        assert!(health_answer("", "b4.example.test").is_err());
        // a page with no link header at all (the template's plugin takes it off pages)
        let bare = "HTTP/2 200 \r\ncontent-type: text/html\r\n";
        assert!(health_answer(bare, "b4.example.test").is_err());
    }

    /// e1a 11-12: the REST address of a site whose plugin asks visitors to sign in first
    /// answers 401 and still carries the mark — that site is up; a 403 or a 401 without the
    /// mark is not, and the address asked is the REST address, not the front page.
    #[test]
    fn health_asks_the_rest_address_and_takes_401_with_the_mark() {
        let signin = "HTTP/2 401 \r\ncontent-type: application/json\r\nlink: <https://b4.example.test/wp-json/>; rel=\"https://api.w.org/\"\r\n";
        assert!(health_answer(signin, "b4.example.test").is_ok());
        assert!(health_answer(&signin.replace(" 401 ", " 403 "), "b4.example.test").is_err());
        let unmarked = "HTTP/2 401 \r\ncontent-type: application/json\r\n";
        assert!(health_answer(unmarked, "b4.example.test").is_err());
        let paths = scratch("health-rest");
        let s = spec();
        let mut h = host(|argv: &[String]| {
            if argv.iter().any(|a| a == "https://b4.example.test/wp-json/") {
                Ok(
                    "HTTP/2 401\r\nlink: <https://b4.example.test/wp-json/>; rel=\"x\"\r\n"
                        .to_owned(),
                )
            } else {
                Ok("HTTP/2 200\r\ncontent-type: text/html\r\n".to_owned())
            }
        });
        health_step(&mut h, &paths, &s, &json!({"started_at": 1})).unwrap();
        assert!(paths.records.join("s-b4test.json").exists());
    }

    #[test]
    fn records_carry_a_utc_date() {
        assert_eq!(iso_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_utc(1_794_379_200), "2026-11-11T06:40:00Z");
    }

    #[test]
    fn the_export_list_gets_one_line_and_keeps_its_comments() {
        let s = spec();
        let list = "# comment\nsite1 110 /var/www/site1\n";
        let out = list_with_site(list, &s).unwrap();
        assert_eq!(
            out,
            "# comment\nsite1 110 /var/www/site1\ns-b4test 131 /var/www/s-b4test\n"
        );
        assert_eq!(list_with_site(&out, &s).unwrap(), out);
        assert!(list_with_site("s-b4test 999 /var/www/x\n", &s).is_err());
    }

    /// A customer's opening: the full record names the customer, so their key sees the site;
    /// an opening that names none gives the record none (never the site's own code).
    #[test]
    fn the_customer_of_the_opening_owns_the_site() {
        let paths = scratch("health-tenant");
        let s = spec();
        let mut h = host(|_: &[String]| {
            Ok("HTTP/2 200\r\nlink: <https://b4.example.test/wp-json/>; rel=\"https://api.w.org/\"\r\n".to_owned())
        });
        let key =
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAILK/JPZx85tar1/lgiJqSA3k5avArA4RAZ091XWRkGh5";
        let opening = json!({
            "started_at": 1_794_379_200_u64, "step": "health", "tenant_id": "t-acme1",
            "ssh_hostkey": key, "disk_gb": 20,
        });
        health_step(&mut h, &paths, &s, &opening).unwrap();
        let rec: Value =
            serde_json::from_str(&fs::read_to_string(paths.records.join("s-b4test.json")).unwrap())
                .unwrap();
        assert_eq!(aib_cloud::site::record_tenant(&rec), Some("t-acme1"));
        assert_eq!(crate::sitehostkey::recorded(&rec), Some(key));
        assert_eq!(rec["disk_gb"], 20, "reason: site_disk");
        assert!(aib_cloud::site::record_gaps(&rec).is_empty());
    }

    #[test]
    fn a_healthy_site_becomes_a_full_record_on_the_list_and_its_opening_goes() {
        let paths = scratch("health-ok");
        let s = spec();
        fs::write(paths.creating.join("s-b4test.json"), "{}").unwrap();
        fs::write(&paths.sites_list, "site1 110 /var/www/site1\n").unwrap();
        let mut h = host(|_: &[String]| {
            Ok("HTTP/2 200\r\nlink: <https://b4.example.test/wp-json/>; rel=\"https://api.w.org/\"\r\n".to_owned())
        });
        let opening = json!({
            "started_at": 1_794_379_200_u64,
            "step": "health",
            "admins": ["owner"],
            "later": ["fp_site_key: F1 is not open"],
            "licences": {"seopress": "done", "flyingpress": "flyingpress:activate_by_hand"},
        });
        health_step(&mut h, &paths, &s, &opening).unwrap();
        let rec: Value =
            serde_json::from_str(&fs::read_to_string(paths.records.join("s-b4test.json")).unwrap())
                .unwrap();
        assert!(
            aib_cloud::site::record_gaps(&rec).is_empty(),
            "{:?}",
            aib_cloud::site::record_gaps(&rec)
        );
        assert_eq!(rec["created"], "2026-11-11T06:40:00Z");
        assert!(fs::read_to_string(&paths.sites_list)
            .unwrap()
            .ends_with("s-b4test 131 /var/www/s-b4test\n"));
        assert!(!paths.creating.join("s-b4test.json").exists());
        // what the full record does not carry stays beside it, root only (33e28, B4 M2)
        let kept = paths.opened.join("s-b4test.json");
        let back: Value = serde_json::from_str(&fs::read_to_string(&kept).unwrap()).unwrap();
        assert_eq!(back, opening);
        assert_eq!(
            fs::metadata(&kept).unwrap().permissions().mode() & 0o777,
            0o600
        );
        // again: the same record is there, nothing changes
        fs::write(paths.creating.join("s-b4test.json"), "{}").unwrap();
        health_step(&mut h, &paths, &s, &opening).unwrap();
    }

    #[test]
    fn an_unhealthy_site_keeps_its_opening_and_gets_no_record() {
        let paths = scratch("health-bad");
        let s = spec();
        fs::write(paths.creating.join("s-b4test.json"), "{}").unwrap();
        let mut h = host(|_: &[String]| Ok("HTTP/2 502\r\n".to_owned()));
        assert!(health_step(&mut h, &paths, &s, &json!({"started_at": 1})).is_err());
        assert!(paths.creating.join("s-b4test.json").exists());
        assert!(!paths.records.join("s-b4test.json").exists());
        assert!(!paths.sites_list.exists());
    }

    /// The certificate comes a while after the entry reloads: health asks again at a
    /// fixed pause and goes on once the site answers; one that never answers stops after
    /// the last try with the last answer (audit 11-12 #3).
    #[test]
    fn health_asks_again_until_the_certificate_is_there() {
        let paths = scratch("health-later");
        let s = spec();
        let mut asked = 0;
        let mut h = host(move |argv: &[String]| {
            if argv[0] == "sleep" {
                return Ok(String::new());
            }
            asked += 1;
            if asked < 4 {
                Err("curl: (35) TLS connect error".to_owned())
            } else {
                Ok(
                    "HTTP/2 200\r\nlink: <https://b4.example.test/wp-json/>; rel=\"x\"\r\n"
                        .to_owned(),
                )
            }
        });
        health_step(&mut h, &paths, &s, &json!({"started_at": 1})).unwrap();
        let pauses = h.calls.iter().filter(|c| *c == "sleep 15").count();
        assert_eq!(pauses, 3, "{:#?}", h.calls);
        assert!(paths.records.join("s-b4test.json").exists());
        // never answers: every try, then the last answer
        let paths = scratch("health-never");
        let mut h = host(|argv: &[String]| {
            if argv[0] == "sleep" {
                Ok(String::new())
            } else {
                Err("curl: (35) TLS connect error".to_owned())
            }
        });
        let err = health_step(&mut h, &paths, &s, &json!({"started_at": 1})).unwrap_err();
        assert!(err.contains("could not be asked"), "{err}");
        assert!(err.contains("asked 13 times"), "{err}");
        assert_eq!(h.calls.iter().filter(|c| c.contains("curl")).count(), 13);
        assert_eq!(h.calls.iter().filter(|c| *c == "sleep 15").count(), 12);
    }

    #[test]
    fn a_record_for_the_code_that_is_not_this_one_is_refused() {
        let paths = scratch("health-taken");
        let s = spec();
        fs::write(
            paths.records.join("s-b4test.json"),
            "{\"site\":\"s-b4test\",\"ct\":1}\n",
        )
        .unwrap();
        let mut h = host(|_: &[String]| {
            Ok("HTTP/2 200\r\nlink: <https://b4.example.test/wp-json/>; rel=\"x\"\r\n".to_owned())
        });
        assert!(health_step(&mut h, &paths, &s, &json!({"started_at": 1})).is_err());
    }

    /// (ebab8 13:22 一) the snippet lets 127.0.0.1/32 and ::1/128 through, nothing else of 127/8:
    /// every place the host asks a site from inside the entry names the loopback by its literal
    /// address. A name (`localhost`, the container's own name → 127.0.1.1 on Debian) or another
    /// address would be aborted by the guard, seen only on the host; this turns red first.
    #[test]
    fn every_call_from_inside_the_entry_names_the_loopback_literally() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut resolves = 0;
        for e in fs::read_dir(&dir).unwrap() {
            let p = e.unwrap().path();
            if p.extension().and_then(|x| x.to_str()) != Some("rs") {
                continue;
            }
            let all = fs::read_to_string(&p).unwrap();
            let code = all.split("\n#[cfg(test)]").next().unwrap_or("");
            let lines: Vec<&str> = code
                .lines()
                .filter(|l| !l.trim_start().starts_with("//"))
                .collect();
            let n_resolve = lines.iter().filter(|l| l.contains("\"--resolve\"")).count();
            let n_literal = lines
                .iter()
                .filter(|l| l.contains(":443:127.0.0.1\")") || l.contains(":443:[::1]\")"))
                .count();
            for l in &lines {
                assert!(
                    !l.contains(":443:")
                        || l.contains(":443:127.0.0.1\")")
                        || l.contains(":443:[::1]\")"),
                    "reason: resolve_not_literal_loopback {}: {l}",
                    p.display()
                );
            }
            assert_eq!(
                n_resolve,
                n_literal,
                "reason: resolve_not_literal_loopback {}",
                p.display()
            );
            if n_resolve > 0 {
                for l in &lines {
                    for bad in ["localhost", "127.0.1.1", "://127."] {
                        assert!(
                            !l.contains(bad),
                            "reason: entry_call_by_name {}: {l}",
                            p.display()
                        );
                    }
                }
            }
            resolves += n_resolve;
        }
        // sitelive others() and health step, the removal's comparison
        assert!(resolves >= 3, "reason: resolve_sites_found {resolves}");
    }

    /// The entry's writer for [`edge_write_kept_as`]: every call's arguments joined by spaces;
    /// the call holding `fail` fails.
    struct EdgeLog {
        calls: Vec<String>,
        fail: &'static str,
    }

    impl Runner for EdgeLog {
        fn run(&mut self, argv: &[String]) -> Result<String, String> {
            let line = argv.join(" ");
            self.calls.push(line.clone());
            if !self.fail.is_empty() && line.contains(self.fail) {
                return Err("fake failure".to_owned());
            }
            Ok(String::new())
        }
        fn run_input(&mut self, argv: &[String], _input: &[u8]) -> Result<String, String> {
            self.run(argv)
        }
    }

    /// (3e53b / c2f0b M2, 12-03) the look at a health log already there, run for real: a plain
    /// file of the owner, 0640, one link passes; a link, a second hard link, another owner
    /// (root's, as a root validate would leave it), another mode or no file stops, and nothing
    /// is changed. Linux only: GNU `stat -c`, as in the entry.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_health_log_already_there_passes_only_as_caddys_plain_file() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let id = |a: &str| {
            let o = std::process::Command::new("id").arg(a).output().unwrap();
            String::from_utf8(o.stdout).unwrap().trim().to_owned()
        };
        // (ebab8 12-03 11:09) the owner is checked by number: lin runs as a uid with no name,
        // where `id -un` prints nothing and `stat %U` prints UNKNOWN
        let (uid, gid): (u32, u32) = (id("-u").parse().unwrap(), id("-g").parse().unwrap());
        let base = std::env::temp_dir().join(format!("healthlog-look-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        struct Wipe(std::path::PathBuf);
        impl Drop for Wipe {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let dir = Wipe(base);
        let names = dir.0.as_path().join("names.log");
        std::fs::write(&names, "").unwrap();
        let owned = std::fs::metadata(&names).unwrap();
        assert_eq!(
            (owned.uid(), owned.gid()),
            (uid, gid),
            "reason: test_file_is_ours_by_number"
        );
        // the check compares numbers (pv15, c2f0b c1355 N1): no name is looked up at all
        let (user, group) = (uid.to_string(), gid.to_string());
        let look = |f: &std::path::Path, user: &str| {
            let script = format!(
                "f='{}'; {}",
                f.display(),
                aib_cloud::shield::health_log_check(user, &group)
            );
            let o = std::process::Command::new("sh")
                .args(["-c", &script])
                .output()
                .unwrap();
            (
                o.status.code(),
                String::from_utf8_lossy(&o.stderr).into_owned(),
            )
        };
        let ok = dir.0.as_path().join("ok.log");
        std::fs::write(&ok, "").unwrap();
        std::fs::set_permissions(&ok, std::fs::Permissions::from_mode(0o640)).unwrap();
        assert_eq!(look(&ok, &user).0, Some(0), "reason: plain_file_passes");
        let before = std::fs::metadata(&ok).unwrap();
        let link = dir.0.as_path().join("link.log");
        std::os::unix::fs::symlink(&ok, &link).unwrap();
        let (rc, why) = look(&link, &user);
        assert_eq!(rc, Some(1), "reason: symlink_refused");
        assert!(
            why.contains("nothing was changed"),
            "reason: symlink_says_why {why}"
        );
        let hard = dir.0.as_path().join("hard.log");
        std::fs::hard_link(&ok, &hard).unwrap();
        assert_eq!(look(&hard, &user).0, Some(1), "reason: hardlink_refused");
        std::fs::remove_file(&hard).unwrap();
        // a file of another owner than the one asked for (in the entry: root's, as a root
        // validate leaves it, when caddy is asked for); the test may itself run as root
        assert_eq!(
            look(&ok, &uid.wrapping_add(1).to_string()).0,
            Some(1),
            "reason: other_owner_refused"
        );
        let wide = dir.0.as_path().join("wide.log");
        std::fs::write(&wide, "").unwrap();
        std::fs::set_permissions(&wide, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(look(&wide, &user).0, Some(1), "reason: other_mode_refused");
        assert_eq!(
            look(&dir.0.as_path().join("none.log"), &user).0,
            Some(1),
            "reason: missing_refused"
        );
        let after = std::fs::metadata(&ok).unwrap();
        assert_eq!(
            (before.permissions().mode(), after.len()),
            (after.permissions().mode(), 0),
            "reason: look_changes_nothing"
        );
    }

    /// (90856 12-03 10:3x) the health log is made Caddy's before the root validate, only when
    /// the new configuration keeps it; a failure there changes nothing and validates nothing.
    #[test]
    fn the_entry_writer_makes_the_health_log_caddys_before_it_validates() {
        let log = aib_cloud::shield::HEALTH_LOG.join("\n");
        let with = format!("(ez2_whitelabel) {{\n}}\n\nh.example.test {{\n\timport ez2_whitelabel\n{log}\n\trespond 404\n}}\n");
        let mut r = EdgeLog {
            calls: Vec::new(),
            fail: "",
        };
        edge_write_kept_as(&mut r, &with, "").expect("reason: with_log_written");
        let prep = r.calls.iter().position(|c| c.contains("runuser -u caddy"));
        let validate = r.calls.iter().position(|c| c.contains("caddy validate"));
        assert!(
            prep.is_some() && validate.is_some() && prep < validate,
            "reason: sl_prep_before_validate {:?}",
            r.calls
        );
        let mut r = EdgeLog {
            calls: Vec::new(),
            fail: "runuser -u caddy",
        };
        assert!(
            edge_write_kept_as(&mut r, &with, "").is_err(),
            "reason: sl_prep_failure_refused"
        );
        assert!(
            !r.calls.iter().any(|c| c.contains("caddy validate")
                || c.contains("mv -f")
                || c.contains("reload")),
            "reason: sl_prep_failure_changes_nothing {:?}",
            r.calls
        );
        assert!(
            r.calls.last().is_some_and(|c| c.contains("rm -f")),
            "reason: sl_prep_failure_removes_new {:?}",
            r.calls
        );
        let without = with.replace(&format!("{log}\n"), "");
        let mut r = EdgeLog {
            calls: Vec::new(),
            fail: "",
        };
        edge_write_kept_as(&mut r, &without, "").expect("reason: without_log_written");
        assert!(
            !r.calls.iter().any(|c| c.contains("ez2-health.log")),
            "reason: sl_no_log_no_prep {:?}",
            r.calls
        );
    }

    #[test]
    /// (ebab8 13:14 乙) the shield with the host's health policy: the health block as the entry
    /// had it (R5B) is guarded by its readers when its folder is as it may be; otherwise, or
    /// with no policy, nothing is written.
    fn shield_apply_keeps_the_health_block_only_for_its_readers() {
        let r5b = "health.example.org {\n\timport ez2_whitelabel\n\tencode zstd gzip\n\t# kept by hand\n\thandle /.well-known/ez2-health-*.json {\n\t\troot * /srv/health\n\t\turi strip_prefix /.well-known\n\t\tfile_server\n\t}\n\trespond 404\n}\n";
        let entry = format!("{OLD_ENTRY}\n{r5b}");
        let own = vec![("s-ownown".to_owned(), "own.example".to_owned())];
        let p =
            aib_cloud::shield::health_policy("name health.example.org\nsource 203.0.113.7/32\n")
                .unwrap();
        let good = "d caddy 755 health\nf root 644 ez2-health-5f3a9c0e1b2d4f6a8c7e9b10.json\n";
        let mut h = ShieldEntry::new(&entry);
        h.health_dir = Some(good.to_owned());
        shield_apply_with(&mut h, &own, Some(&p)).expect("apply with the policy");
        assert!(
            h.file.contains("# ez2:keep health\nhealth.example.org {\n\timport ez2_whitelabel\n\tlog {\n\t\toutput file /var/log/caddy/ez2-health.log {\n\t\t\troll_size 1MiB\n\t\t\troll_keep 3\n\t\t\tmode 0640\n\t\t}\n\t\tformat json\n\t}\n\troute {\n\t\timport ez2_health_src\n")
                && h.file.contains("(ez2_health_src) {\n\t@not_src not remote_ip 203.0.113.7/32\n"),
            "reason: sl_health_guarded {}",
            h.file
        );
        let left: Vec<String> = shield_check_with(&mut h, &own, Some(&p))
            .into_iter()
            .filter(|f| !f.starts_with("adapt "))
            .collect();
        assert_eq!(left, Vec::<String>::new(), "reason: sl_health_reads_clean");
        // the folder not as it may be: nothing written, and the check names it
        let writes = |h: &ShieldEntry| h.calls.iter().filter(|c| c.contains("mv -f")).count();
        for (why, listing, want) in [
            (
                "two_files",
                Some("d caddy 755 health\nf root 644 ez2-health-5f3a9c0e1b2d4f6a8c7e9b10.json\nf root 644 x.json\n"),
                "health_dir entries 2",
            ),
            ("unread", None, "health_dir unreadable"),
        ] {
            let mut h = ShieldEntry::new(&entry);
            h.health_dir = listing.map(str::to_owned);
            let e = shield_apply_with(&mut h, &own, Some(&p)).unwrap_err();
            assert!(
                e.contains(want) && writes(&h) == 0 && h.file == entry,
                "reason: sl_health_dir_refused {why} {e}"
            );
        }
        let mut h = ShieldEntry::new(&entry);
        h.health_dir = Some(good.to_owned());
        shield_apply_with(&mut h, &own, Some(&p)).unwrap();
        h.health_dir = Some(
            "d caddy 755 health\nl root 777 ez2-health-5f3a9c0e1b2d4f6a8c7e9b10.json\n".to_owned(),
        );
        assert!(
            shield_check_with(&mut h, &own, Some(&p)).contains(&"health_dir entry_link".to_owned()),
            "reason: sl_health_check_reads_the_folder"
        );
        // no policy: the health block is an unmarked site, nothing written
        let mut h = ShieldEntry::new(&entry);
        h.health_dir = Some(good.to_owned());
        let e = shield_apply_with(&mut h, &own, None).unwrap_err();
        assert!(
            e.contains("health.example.org unmarked_site") && writes(&h) == 0,
            "reason: sl_no_policy_nothing_written {e}"
        );
    }

    // ------------------------------------------------------------------ go-live

    const GO_SITE1: &str = "{\n\temail x@example.test\n}\n\n(ez2_whitelabel) {\n\theader -Server\n}\n\n# site:site1\nsite1.example.test {\n\timport ez2_whitelabel\n\treverse_proxy 10.77.0.41:80\n}\n";
    const ADAPT_CLEAN: &str = r#"{"apps":{"http":{"servers":{"srv0":{"routes":[]}}}}}"#;
    const ADAPT_FORGED: &str = r#"{"apps":{"http":{"servers":{"srv0":{"listener_wrappers":[{"wrapper":"proxy_protocol"}],"routes":[]}}}}}"#;
    const NONCE: &str = "0123456789abcdef0123456789abcdef";

    /// The entry for go-live: the file shared with the fetch (it answers the nonce only while
    /// the one-time block is really in the file), every kept copy by its path, and the faults
    /// a test sets.
    struct GoEntry {
        file: std::rc::Rc<std::cell::RefCell<String>>,
        new: Option<String>,
        kept: Vec<(String, String)>,
        written: Vec<String>,
        calls: Vec<String>,
        validates: usize,
        validate_fails_at: usize,
        moves: usize,
        forged_from_move: usize,
        status: &'static str,
        put_back_ok: bool,
        health_dir: Option<String>,
    }

    impl GoEntry {
        fn new(file: &str) -> Self {
            GoEntry {
                file: std::rc::Rc::new(std::cell::RefCell::new(file.to_owned())),
                new: None,
                kept: Vec::new(),
                written: Vec::new(),
                calls: Vec::new(),
                validates: 0,
                validate_fails_at: 0,
                moves: 0,
                forged_from_move: 0,
                status: "200",
                put_back_ok: true,
                health_dir: None,
            }
        }
        fn now(&self) -> String {
            self.file.borrow().clone()
        }
    }

    impl Runner for GoEntry {
        fn run(&mut self, argv: &[String]) -> Result<String, String> {
            self.calls.push(argv.join(" "));
            let a: Vec<&str> = argv.iter().map(String::as_str).collect();
            let rest = match a.as_slice() {
                ["pct", "exec", "101", "--", rest @ ..] => rest,
                ["sleep", _] => return Ok(String::new()),
                _ => return Err(format!("unexpected: {}", argv.join(" "))),
            };
            match rest {
                ["cat", f] if *f == CADDYFILE => Ok(self.now()),
                ["find", ..] => self
                    .health_dir
                    .clone()
                    .ok_or_else(|| "find failed".to_owned()),
                ["caddy", "adapt", ..] => {
                    let forged = self.forged_from_move > 0 && self.moves >= self.forged_from_move;
                    Ok(if forged { ADAPT_FORGED } else { ADAPT_CLEAN }.to_owned())
                }
                ["caddy", "validate", ..] => {
                    self.validates += 1;
                    if self.validates == self.validate_fails_at {
                        Err("not valid".to_owned())
                    } else {
                        Ok(String::new())
                    }
                }
                ["rm", "-f", _] | ["systemctl", "reload", "caddy"] => Ok(String::new()),
                ["sh", "-c", c] if c.contains("runuser -u caddy") => Ok(String::new()),
                ["cp", "-a", from, to] if *from == CADDYFILE => {
                    self.kept.push(((*to).to_owned(), self.now()));
                    Ok(String::new())
                }
                ["cp", "-a", from, to] if *to == CADDYFILE => {
                    let back = self
                        .kept
                        .iter()
                        .find(|(p, _)| p.as_str() == *from)
                        .map(|(_, t)| t.clone());
                    match back {
                        Some(t) if self.put_back_ok => {
                            *self.file.borrow_mut() = t;
                            Ok(String::new())
                        }
                        _ => Err("cp failed".to_owned()),
                    }
                }
                ["mv", "-f", _, _] => {
                    self.moves += 1;
                    let n = self.new.take().ok_or("no new file")?;
                    *self.file.borrow_mut() = n;
                    Ok(String::new())
                }
                ["curl", .., resolve, url] => {
                    let host = resolve.split(':').next().unwrap_or("");
                    if !url.starts_with(&format!("https://{host}/")) {
                        return Err("curl asked another name".to_owned());
                    }
                    Ok(if host.starts_with("www.") {
                        "HTTP/2 301\r\nlocation: https://own.example/\r\n".to_owned()
                    } else {
                        format!(
                            "HTTP/2 {}\r\nlink: <https://{host}/wp-json/>; rel=\"x\"\r\n",
                            self.status
                        )
                    })
                }
                _ => Err(format!("unexpected: {}", argv.join(" "))),
            }
        }
        fn run_input(&mut self, argv: &[String], input: &[u8]) -> Result<String, String> {
            self.calls.push(argv.join(" "));
            let t = String::from_utf8_lossy(input).into_owned();
            self.written.push(t.clone());
            self.new = Some(t);
            Ok(String::new())
        }
    }

    /// The fetch through the public DNS: the nonce back only for a name on the one-time
    /// block that is in the entry's file right now (`reaches = false`: the owner's records
    /// point elsewhere).
    struct Fetch {
        file: std::rc::Rc<std::cell::RefCell<String>>,
        reaches: bool,
        asked: Vec<String>,
    }

    impl crate::owndomain_entry::GetHttp for Fetch {
        fn get(&mut self, url: &str) -> Result<String, String> {
            self.asked.push(url.to_owned());
            let (host, path) = url
                .strip_prefix("http://")
                .and_then(|r| r.split_once('/'))
                .ok_or("bad url")?;
            let nonce = path.rsplit('/').next().unwrap_or("");
            let f = self.file.borrow();
            let on = f.contains(&format!("http://{host}"))
                && f.contains(&format!("ez2-reach/{nonce} {{"));
            if self.reaches && on {
                Ok(nonce.to_owned())
            } else {
                Err("refused".to_owned())
            }
        }
    }

    fn go_start() -> String {
        aib_cloud::shield::guard_blocks(GO_SITE1, &[]).unwrap()
    }

    fn go_names() -> Vec<String> {
        vec!["own.example".to_owned(), "www.own.example".to_owned()]
    }

    fn go_run(h: &mut GoEntry, reaches: bool) -> (GoLiveEnd, Vec<String>) {
        let names = go_names();
        let go = OwnGo {
            site: "s-ownown",
            domain: "own.example",
            names: &names,
            upstream: "10.77.0.42",
            nonce: NONCE,
        };
        let mut f = Fetch {
            file: h.file.clone(),
            reaches,
            asked: Vec::new(),
        };
        let end = golive_entry_with(h, &mut f, &go, &[], None);
        (end, f.asked)
    }

    /// f163c 20:47 M1: an entry holding the guarded health block (policy r4 and the first
    /// guard sheet on the host) goes live when go-live reads it with the host's policy, the
    /// check before the writes and step 0 after them alike; without the policy it is refused
    /// before anything is written (`health_without_policy`), never let through.
    #[test]
    fn golive_entry_reads_the_entry_with_the_health_policy() {
        let r5b = "health.example.org {\n\timport ez2_whitelabel\n\tencode zstd gzip\n\thandle /.well-known/ez2-health-*.json {\n\t\troot * /srv/health\n\t\turi strip_prefix /.well-known\n\t\tfile_server\n\t}\n\trespond 404\n}\n";
        let p = aib_cloud::shield::health_policy("name health.example.org\nsource 192.0.2.1/32\n")
            .unwrap();
        let start =
            aib_cloud::shield::guard_blocks_with(&format!("{GO_SITE1}\n{r5b}"), &[], Some(&p))
                .expect("guarded with the health block");
        assert!(
            start.contains("# ez2:keep health\nhealth.example.org {"),
            "reason: golive_health_fixture {start}"
        );
        let names = go_names();
        let go = OwnGo {
            site: "s-ownown",
            domain: "own.example",
            names: &names,
            upstream: "10.77.0.42",
            nonce: NONCE,
        };
        let good = "d caddy 755 health\nf root 644 ez2-health-5f3a9c0e1b2d4f6a8c7e9b10.json\n";
        let mut h = GoEntry::new(&start);
        h.health_dir = Some(good.to_owned());
        let mut f = Fetch {
            file: h.file.clone(),
            reaches: true,
            asked: Vec::new(),
        };
        let end = golive_entry_with(&mut h, &mut f, &go, &[], Some(&p));
        assert_eq!(end, GoLiveEnd::Live, "reason: golive_health_live");
        let now = h.now();
        assert!(
            now.contains("# site:s-ownown\nown.example, www.own.example {\n")
                && now.contains("# ez2:keep health\nhealth.example.org {"),
            "reason: golive_health_both_kept {now}"
        );
        assert_eq!(
            aib_cloud::shield::findings_with(&now, &[("s-ownown", "own.example")], Some(&p)),
            [],
            "reason: golive_health_guarded_after"
        );
        assert!(
            h.calls.iter().any(|c| c.contains("find /srv/health")),
            "reason: golive_health_step0_reads_folder"
        );
        // without the policy: refused before any write, the entry as it was
        let mut h = GoEntry::new(&start);
        h.health_dir = Some(good.to_owned());
        let mut f = Fetch {
            file: h.file.clone(),
            reaches: true,
            asked: Vec::new(),
        };
        let end = golive_entry_with(&mut h, &mut f, &go, &[], None);
        assert!(
            matches!(&end, GoLiveEnd::Failed("platform_not_shielded", why) if why.contains("health_without_policy")),
            "reason: golive_health_no_policy_refused {end:?}"
        );
        assert!(
            h.written.is_empty() && h.now() == start,
            "reason: golive_health_no_policy_nothing_written"
        );
    }

    /// ebab8 10:47 / 10:48, f163c L2, 3e53b L5 / L11: the one-time block goes on, both
    /// names are fetched back while it is there, then one write takes it off and puts the
    /// own block on (both names, no `http://` block: Caddy's own 308 on 80), step 0 runs
    /// again after that, and every name answers by its certificate.
    #[test]
    fn golive_entry_takes_the_one_time_block_off_and_goes_live() {
        let start = go_start();
        let mut h = GoEntry::new(&start);
        let (end, asked) = go_run(&mut h, true);
        assert_eq!(end, GoLiveEnd::Live, "reason: golive_entry_live");
        let now = h.now();
        assert_eq!(
            aib_cloud::shield::reach_left(&now),
            [] as [&str; 0],
            "reason: golive_reach_off"
        );
        assert_eq!(h.written.len(), 2, "reason: golive_two_writes");
        assert!(
            h.written[0]
                .contains("# ez2 reach:s-ownown\nhttp://own.example, http://www.own.example {"),
            "reason: golive_reach_was_on"
        );
        assert_eq!(
            asked,
            [
                format!("http://own.example/.well-known/ez2-reach/{NONCE}"),
                format!("http://www.own.example/.well-known/ez2-reach/{NONCE}"),
            ],
            "reason: golive_both_names_fetched"
        );
        assert!(
            now.contains("# site:s-ownown\nown.example, www.own.example {\n"),
            "reason: golive_own_block_both_names"
        );
        assert!(!now.contains("http://"), "reason: golive_no_http_block");
        assert_eq!(
            aib_cloud::shield::findings(&now, &[("s-ownown", "own.example")]),
            [],
            "reason: golive_guarded_after"
        );
        // ebab8 12:28 three: the check runs in this process, through the runner, never as
        // another aib-cloud-host (which would take the host lock and refuse this one)
        assert!(
            h.calls.iter().all(|c| !c.contains("aib-cloud-host")),
            "reason: golive_check_in_process {:?}",
            h.calls
        );
        let second_move = h
            .calls
            .iter()
            .enumerate()
            .filter(|(_, c)| c.contains("mv -f"))
            .map(|(i, _)| i)
            .nth(1)
            .expect("two moves");
        assert!(
            h.calls[second_move..]
                .iter()
                .any(|c| c.contains("caddy adapt")),
            "reason: golive_step0_after_off"
        );
        // the two kept copies never share a name: the first is the file before go-live
        assert_eq!(h.kept.len(), 2, "reason: golive_two_kept");
        assert_ne!(h.kept[0].0, h.kept[1].0, "reason: golive_kept_names");
        assert_eq!(h.kept[0].1, start, "reason: golive_first_kept_is_before");
        for name in go_names() {
            assert!(
                h.calls
                    .iter()
                    .any(|c| c.contains(&format!("--resolve {name}:443:127.0.0.1"))),
                "reason: golive_asked_by {name}"
            );
        }
    }

    /// Every way on after the one-time block is on takes it off: the file from before
    /// go-live is back, to the byte.
    #[test]
    fn golive_entry_puts_the_file_before_back_on_every_failure() {
        let start = go_start();
        // the owner's records do not reach the entry
        let mut h = GoEntry::new(&start);
        let (end, _) = go_run(&mut h, false);
        assert!(
            matches!(end, GoLiveEnd::Failed("dns_not_reaching", _)),
            "reason: golive_off_dns {end:?}"
        );
        assert_eq!(h.now(), start, "reason: golive_back_dns");
        // the planned file is not valid
        let mut h = GoEntry::new(&start);
        h.validate_fails_at = 2;
        let (end, _) = go_run(&mut h, true);
        assert!(
            matches!(end, GoLiveEnd::Failed("unavailable", _)),
            "reason: golive_off_write {end:?}"
        );
        assert_eq!(h.now(), start, "reason: golive_back_write");
        // step 0 is not clean once the one-time block is off
        let mut h = GoEntry::new(&start);
        h.forged_from_move = 2;
        let (end, _) = go_run(&mut h, true);
        assert!(
            matches!(end, GoLiveEnd::Failed("platform_not_shielded", _)),
            "reason: golive_off_step0 {end:?}"
        );
        assert_eq!(h.now(), start, "reason: golive_back_step0");
        // the site does not answer by its name
        let mut h = GoEntry::new(&start);
        h.status = "502";
        let (end, _) = go_run(&mut h, true);
        assert!(
            matches!(end, GoLiveEnd::Failed("health_failed", _)),
            "reason: golive_off_health {end:?}"
        );
        assert_eq!(h.now(), start, "reason: golive_back_health");
        // the file cannot be put back: a person is told, never a plain failure
        let mut h = GoEntry::new(&start);
        h.put_back_ok = false;
        let (end, _) = go_run(&mut h, false);
        assert!(
            matches!(end, GoLiveEnd::Left(_)),
            "reason: golive_left_told {end:?}"
        );
    }

    /// One left behind (a go-live killed in between): nothing is written on top of it.
    /// f163c M1 / 3e53b L8: go-live runs holding the host lock; held by another live
    /// operation ⇒ host_busy and go-live not started; free ⇒ it runs with the lock on and
    /// the lock is gone after.
    #[test]
    fn golive_runs_holding_the_host_lock() {
        let d = std::env::temp_dir().join(format!(
            "aib-sitelive-golivelock-{}-{}",
            std::process::id(),
            crate::probe::unix_now()
        ));
        let _ = std::fs::remove_dir_all(&d);
        let filler = (3..22).map(|i| i.to_string()).collect::<Vec<_>>().join(" ");
        for (pid, start) in [(4242, 77), (5151, 88)] {
            std::fs::create_dir_all(d.join(format!("proc/{pid}"))).unwrap();
            std::fs::write(
                d.join(format!("proc/{pid}/stat")),
                format!("{pid} (aib-cloud-host) {filler} {start} 0 0\n"),
            )
            .unwrap();
        }
        let boot = "0f0e0d0c-0b0a-4908-8706-050403020100";
        std::fs::write(d.join("boot_id"), format!("{boot}\n")).unwrap();
        let p = crate::opstore::LockPaths {
            lock: d.join("host.lock"),
            proc_root: d.join("proc"),
            boot_id: d.join("boot_id"),
        };
        let me = "20261110T120100Z-1a1b1c1d";
        let held = format!(
            "{{\"op\":\"20261110T120000Z-0a0b0c0d\",\"pid\":4242,\"start_time\":77,\"boot_id\":\"{boot}\"}}\n"
        );
        std::fs::write(&p.lock, &held).unwrap();
        let mut ran = false;
        let end = golive_locked((&p, me, 5151), &|| Ok(()), || {
            ran = true;
            GoLiveEnd::Live
        });
        assert!(
            !ran && matches!(end, GoLiveEnd::Failed("host_busy", _)),
            "reason: golive_ran_while_locked {end:?}"
        );
        assert_eq!(
            std::fs::read_to_string(&p.lock).unwrap(),
            held,
            "reason: golive_holder_kept"
        );
        std::fs::remove_file(&p.lock).unwrap();
        let end = golive_locked((&p, me, 5151), &|| Ok(()), || {
            if p.lock.exists() {
                GoLiveEnd::Live
            } else {
                GoLiveEnd::Failed("x", "no lock".to_owned())
            }
        });
        assert_eq!(end, GoLiveEnd::Live, "reason: golive_holds_the_lock");
        assert!(!p.lock.exists(), "reason: golive_gives_the_lock_back");
        // a card stopped while it waited for the lock: asked with the lock held, nothing is done
        let (asked, mut ran) = (std::cell::Cell::new(false), false);
        let still = || {
            asked.set(p.lock.exists());
            Err("card_stopped")
        };
        let end = golive_locked((&p, me, 5151), &still, || {
            ran = true;
            GoLiveEnd::Live
        });
        assert!(
            asked.get() && !ran && matches!(end, GoLiveEnd::Failed("card_stopped", _)),
            "reason: golive_of_a_stopped_card {end:?}"
        );
        assert!(!p.lock.exists(), "reason: golive_refused_gives_it_back");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn golive_entry_refuses_a_one_time_block_left_behind() {
        let reach =
            crate::owndomain_entry::reach_block(&["old.example".to_owned()], NONCE).unwrap();
        let left = aib_cloud::shield::with_reach(&go_start(), "s-oldold", &reach).unwrap();
        let mut h = GoEntry::new(&left);
        let (end, asked) = go_run(&mut h, true);
        assert!(
            matches!(end, GoLiveEnd::Failed("reach_left", _)),
            "reason: golive_reach_left {end:?}"
        );
        assert!(
            h.written.is_empty() && asked.is_empty(),
            "reason: golive_reach_left_nothing"
        );
        assert_eq!(h.now(), left, "reason: golive_reach_left_untouched");
    }
}
