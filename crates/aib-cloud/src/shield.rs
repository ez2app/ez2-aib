// SPDX-License-Identifier: Apache-2.0
//! The entry's guard for plan A (DESIGN 6c, Andy 12-02 10:0x "先A,A守住"): with the edge's
//! firewall open on 80 / 443 for owners' own domains, every platform site block drops what
//! did not come through Cloudflare itself. Pure text over the entry's Caddyfile:
//!
//! * [`findings`]: what keeps the file from being guarded, each naming the block it is in.
//!   Empty = guarded. A platform block that does not open with the guard, a snippet that
//!   is missing or holds other ranges than [`crate::cfonly::BUILTIN_V4`], a site with no
//!   `# site:` marker, a wildcard name, a catch-all that is not the file's last block, and
//!   anything that makes the peer's address something else than the direct peer
//!   (`trusted_proxies`, `proxy_protocol`, `client_ip`) or hands out certificates for any
//!   name (`on_demand`, `tls internal`).
//! * [`with_guard`]: the file with the snippet put before the first site and the catch-all
//!   last; the platform blocks themselves are made by [`crate::site::caddy_platform_block`].
//!
//! * [`with_reach`]: go-live's one-time block, marked `# ez2 reach:<code>`, put in front of
//!   the catch-all; go-live takes it out again by putting the file before it back. While one
//!   is in the file
//!   [`findings`] names it (`reach_left`): go-live takes it out on every way it ends, so one
//!   found by a check is one left behind (ebab8 10:47 / 10:48).
//!
//! Only own-domain sites that are live (`site-domains`) are left out of the block check: they
//! are reached directly, by design. Which ones, and their names, come from the tables, never
//! from the file (3e53b M1): a block marked with a live own site's code is left out only when
//! its names are exactly that row's domain, or the domain and its `www.` name. Every other
//! `# site:` block is a platform block.

use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec::Vec;

use crate::site::{caddy_cf_only_snippet, CF_ONLY};

/// The entry's last block (DESIGN 6c §2.5, 3e53b L3): a Host no site names, or the bare
/// address, gets its connection dropped, never a site's page or a default one.
pub const CATCHALL_BLOCK: &str = "# ez2 catch-all\n:80, :443 {\n\tabort\n}\n";

/// The snippet that lets only the health reader's addresses through (ebab8 13:14 乙).
pub const HEALTH_SRC: &str = "ez2_health_src";

/// The line above the one block the health exception may be: it never counts by itself, only
/// with the host policy's name on the block and the block in [`HEALTH_INNER`]'s shape
/// (3e53b 12:53 二: a marker that vouches for itself is a way out of the guard).
pub const KEEP_MARKER: &str = "# ez2:keep health";

/// The health block's lines below `import ez2_whitelabel`, at the site level, as the entry
/// held them on 12-02 (R5B, line by line and in order; its one comment line is not kept):
/// one fixed path into one fixed folder, everything else 404.
pub const HEALTH_INNER: [&str; 7] = [
    "\tencode zstd gzip",
    "\thandle /.well-known/ez2-health-*.json {",
    "\t\troot * /srv/health",
    "\t\turi strip_prefix /.well-known",
    "\t\tfile_server",
    "\t}",
    "\trespond 404",
];

/// The one access log the guarded health block may keep, right below its `import
/// ez2_whitelabel` and word for word (ebab8 21:23, c2f0b / 3e53b 21:2x 甲): who asked the
/// health name and was let through or refused, the address Caddy saw and the request's headers
/// (`Cf-Connecting-Ip` among them), into one root-chosen file, three of 1 MiB kept. Any other
/// `log` (another output, another format, a line more or less) is no health block.
pub const HEALTH_LOG: [&str; 8] = [
    "\tlog {",
    "\t\toutput file /var/log/caddy/ez2-health.log {",
    "\t\t\troll_size 1MiB",
    "\t\t\troll_keep 3",
    "\t\t\tmode 0640",
    "\t\t}",
    "\t\tformat json",
    "\t}",
];

/// The file [`HEALTH_LOG`] writes; the same path as its `output file` line.
pub const HEALTH_LOG_FILE: &str = "/var/log/caddy/ez2-health.log";

/// The user Caddy runs as in the entry, who owns [`HEALTH_LOG_FILE`].
pub const HEALTH_LOG_USER: &str = "caddy";

/// (90856 12-03 10:3x, caddy v2.11.9 measured; 3e53b / c2f0b M1-M2, ebab8 10:35) What the
/// entry's writers run inside the entry before `caddy validate` when the new configuration
/// keeps [`HEALTH_LOG`]: `validate` runs as root and opens the log, so a missing file would be
/// made root's and the reload after it refused (`permission denied`), and every later reload
/// too. A missing file is made by Caddy's own user (umask 037: 0640); root writes, chowns and
/// chmods nothing in that folder, which Caddy's user can write (a link it put there would
/// carry root's change elsewhere). A file already there is looked at without following a
/// link and must be a plain file, Caddy's, 0640, one link; anything else stops the write with
/// why, and nothing is mended. `None` when the configuration has no health log: nothing runs.
///
/// Left open (c2f0b L, next version): between this look and validate's open, Caddy's user
/// could still put a link in the file's place; validate only opens it to create, writing
/// nothing, and that needs Caddy's user in the entry already taken.
pub fn health_log_prepare(caddyfile: &str) -> Option<String> {
    caddyfile.contains(HEALTH_LOG_FILE).then(|| {
        let u = HEALTH_LOG_USER;
        alloc::format!(
            "f={HEALTH_LOG_FILE}; u=$(id -u {u}) && g=$(id -g {u}) || {{ echo \"no {u} account in the entry; nothing was changed\" >&2; exit 1; }}; if [ ! -e \"$f\" ] && [ ! -L \"$f\" ]; then runuser -u {u} -- sh -c 'umask 037; : >> \"$1\"' sh \"$f\" || exit 1; fi; {}",
            health_log_check("$u", "$g")
        )
    })
}

/// The look at `$f` [`health_log_prepare`] ends with: not a link, a plain file, owned by the
/// numbers `uid:gid`, mode 0640, one link; else a reason on stderr and exit 1. `stat` without
/// `-L` reads the name itself, never what a link points at. The owner is compared by number,
/// never by name (c2f0b c1355 N1, pv15): two uids without a name both print `UNKNOWN`, and a
/// name compare would take the one for the other. `uid` / `gid` go inside double quotes:
/// numbers, or the shell's own `$u` / `$g` that [`health_log_prepare`] sets from `id`.
pub fn health_log_check(uid: &str, gid: &str) -> String {
    alloc::format!(
        "if [ -L \"$f\" ] || [ ! -f \"$f\" ] || [ \"$(stat -c '%u:%g %a %h' -- \"$f\")\" != \"{uid}:{gid} 640 1\" ]; then echo \"health log $f is not a plain file of {uid}:{gid}, 0640, one link; nothing was changed\" >&2; exit 1; fi"
    )
}

/// The one folder the health block serves.
pub const HEALTH_DIR: &str = "/srv/health";

/// At most this many reader addresses.
pub const HEALTH_SOURCES_MAX: usize = 8;

/// The host's health policy (a root file on the host, never in this repo): the one name the
/// health block may carry and the reader addresses let through to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HealthPolicy {
    pub name: String,
    pub sources: Vec<String>,
}

/// An address a health reader may not be: private, shared, loopback, link-local, benchmark,
/// multicast or reserved, the unspecified range, or Cloudflare's (ebab8 13:24, f163c 13:14).
fn source_refused(a: u32) -> bool {
    let within = |net: u32, prefix: u32| a & u32::MAX.checked_shl(32 - prefix).unwrap_or(0) == net;
    let special = [
        (0x0000_0000, 8),  // 0/8
        (0x0A00_0000, 8),  // 10/8
        (0x6440_0000, 10), // 100.64/10
        (0x7F00_0000, 8),  // 127/8
        (0xA9FE_0000, 16), // 169.254/16
        (0xAC10_0000, 12), // 172.16/12
        (0xC000_0000, 24), // 192.0.0/24
        (0xC0A8_0000, 16), // 192.168/16
        (0xC612_0000, 15), // 198.18/15
        (0xE000_0000, 3),  // 224/3: multicast, reserved, broadcast
    ];
    special.iter().any(|(n, p)| within(*n, *p))
        || crate::cfonly::builtin_ranges().map_or(true, |rs| rs.iter().any(|r| r.holds(a)))
}

/// The policy file's text: blank and `#` lines, one `name <domain>`, and one to
/// [`HEALTH_SOURCES_MAX`] `source <a.b.c.d>/32`, each address once and none refused by
/// [`source_refused`]. Anything else, anywhere, and the whole file is no policy (`None`).
pub fn health_policy(text: &str) -> Option<HealthPolicy> {
    let mut name: Option<String> = None;
    let mut sources: Vec<String> = Vec::new();
    for line in text.lines() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        match line.split(' ').collect::<Vec<_>>().as_slice() {
            ["name", n] if name.is_none() && crate::edge::valid_domain(n) => {
                name = Some((*n).to_owned());
            }
            ["source", s] => {
                let a = s.strip_suffix("/32").and_then(crate::cfonly::v4)?;
                if source_refused(a) || sources.iter().any(|x| x == s) {
                    return None;
                }
                sources.push((*s).to_owned());
            }
            _ => return None,
        }
    }
    if sources.is_empty() || sources.len() > HEALTH_SOURCES_MAX {
        return None;
    }
    Some(HealthPolicy {
        name: name?,
        sources,
    })
}

/// The `(ez2_health_src)` snippet: everything but the policy's addresses dropped. Unlike the
/// cf-only snippet it lets no loopback through (3e53b 13:50 二, f163c M2): nothing in this repo
/// asks the health name from inside the entry, so the narrowest guard is the readers alone. Who
/// reads it from outside the repo (a monitor, the host itself) is not measured yet (c2f0b's
/// read-only sheet); do not copy the loopback in from the cf-only snippet without that.
pub fn health_snippet(p: &HealthPolicy) -> String {
    alloc::format!(
        "({HEALTH_SRC}) {{\n\t@not_src not remote_ip {}\n\tabort @not_src\n}}\n",
        p.sources.join(" ")
    )
}

/// The health block's body when guarded: the white-label import, [`HEALTH_LOG`] or nothing,
/// then one route opening with the health guard and holding [`HEALTH_INNER`] one level deeper,
/// nothing else. Without the log is the shape before 12-02 21:23 and still holds.
fn health_guarded(body: &[&str]) -> bool {
    let with_log = health_guarded_lines(true);
    let without = health_guarded_lines(false);
    [with_log, without]
        .iter()
        .any(|want| body.len() == want.len() && body.iter().zip(want).all(|(a, b)| a == b))
}

/// The guarded health body's lines, with [`HEALTH_LOG`] or without it.
fn health_guarded_lines(log: bool) -> Vec<String> {
    let mut want: Vec<String> = alloc::vec!["\timport ez2_whitelabel".to_owned()];
    if log {
        want.extend(HEALTH_LOG.iter().map(|l| (*l).to_owned()));
    }
    want.push("\troute {".to_owned());
    want.push(alloc::format!("\t\timport {HEALTH_SRC}"));
    want.extend(HEALTH_INNER.iter().map(|l| alloc::format!("\t{l}")));
    want.push("\t}".to_owned());
    want
}

/// The health block's body as the entry held it before (R5B): the white-label import then
/// [`HEALTH_INNER`], comment lines aside.
fn health_unguarded(body: &[&str]) -> bool {
    let kept: Vec<&str> = body
        .iter()
        .copied()
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect();
    kept.first() == Some(&"\timport ez2_whitelabel") && kept[1..] == HEALTH_INNER[..]
}
/// The line before go-live's one-time block, the site's code after it.
pub const REACH_MARK: &str = "# ez2 reach:";

/// (ebab8 21:45 / 21:47, ANS-s6-platform-block) The line above a block of the platform's own,
/// its name after it (`# ez2:own ez2page`): no customer's site, so not `# site:` (every
/// by-code path leaves it alone) and never unmarked. It must be in the guarded shape, and
/// every name on it one of the platform's own domains ([`own_block_names`]).
pub const OWN_MARK: &str = "# ez2:own ";

/// The name after [`OWN_MARK`]: lowercase letters, digits and `-`, 1 to 32.
fn own_name(l: &str) -> Option<&str> {
    let n = l.strip_prefix(OWN_MARK)?.trim_end();
    let ok = (1..=32).contains(&n.len())
        && n.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    ok.then_some(n)
}

/// The words on a [`OWN_MARK`] block's first line as written (no scheme or port taken off).
fn own_words(head: &str) -> Vec<&str> {
    head.trim_end_matches('{')
        .split([' ', ','])
        .filter(|w| !w.is_empty())
        .collect()
}

/// Are all the names on a [`OWN_MARK`] block's first line the platform's own (`platform`:
/// the host's platform-domains, read whole; empty = none, and the block is refused)? A plain
/// name is on the list word for word (ebab8 23:2x on 3e53b N1: a name under a listed domain,
/// `shop0123.ez2.page`, would take a tenant's traffic; the whole subdomain is only `*.`); a
/// wildcard only `*.` right before a listed name exactly (3e53b 21:46: `*.ez2.page`, never
/// `*.*.ez2.page`, `*`, or a wildcard under a domain not on the list).
fn own_block_names(head: &str, platform: &[String]) -> bool {
    // the words as written, nothing taken off (ebab8 23:2x on f163c N2): with a scheme or a port
    // (`http://ez2.page` opens a site without TLS, `ez2.page:8443` another listener) a word is
    // no listed name word for word, so the block is refused
    let names: Vec<&str> = own_words(head);
    !names.is_empty()
        && names.iter().all(|n| match n.strip_prefix("*.") {
            Some(rest) => !rest.contains('*') && platform.iter().any(|p| p == rest),
            None => !n.contains('*') && platform.iter().any(|p| p == n),
        })
}

/// One thing that keeps the entry from being guarded: `at` is the site code, the line or
/// the snippet it was found in; `what` a fixed word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub at: String,
    pub what: &'static str,
}

fn found(at: &str, what: &'static str) -> Finding {
    Finding {
        at: at.to_owned(),
        what,
    }
}

/// Words that make the source address something else than the direct peer, or give a
/// certificate to any name asked for: refused anywhere in the file.
const REFUSED_WORDS: [(&str, &str); 5] = [
    ("trusted_proxies", "trusted_proxies"),
    ("proxy_protocol", "proxy_protocol"),
    ("client_ip", "client_ip"),
    ("on_demand", "on_demand"),
    ("tls internal", "tls_internal"),
];

/// (3e53b L1 on 50924f2047, pv15) An `import` of anything but a snippet this file defines
/// itself (`(<name>) {`): Caddy takes any other name as a file or a glob, which brings lines
/// none of these checks reads — a `log`, a refused word — so it is a finding of its own. A
/// bare `import` is one too. [`CF_ONLY`] and [`HEALTH_SRC`] are left to their own findings.
fn imports_outside(caddyfile: &str) -> bool {
    let defined: Vec<&str> = caddyfile.lines().filter_map(snippet_name).collect();
    caddyfile.lines().any(|l| {
        let Some(rest) = l.trim().strip_prefix("import") else {
            return false;
        };
        if !(rest.is_empty() || rest.starts_with(char::is_whitespace)) {
            return false;
        }
        let target = rest
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_matches('"');
        // the guard's own two snippets have their own findings when they are missing
        !defined.contains(&target) && target != CF_ONLY && target != HEALTH_SRC
    })
}

/// The name a line defines as a snippet: `(<name>)` then `{`, read loosely (c2f0b / f163c L1
/// on 17f2b2fe81, ebab8 14:00): indented or not, any blanks around `{` or none, a `#` comment
/// after it. A name with a blank in it is none.
fn snippet_name(line: &str) -> Option<&str> {
    let t = line.trim();
    let t = t.split_once('#').map_or(t, |(code, _)| code).trim_end();
    let (name, after) = t.strip_prefix('(')?.split_once(')')?;
    (!name.is_empty() && !name.contains(char::is_whitespace) && after.trim() == "{").then_some(name)
}

/// A `log` directive's line, wherever it stands: `log`, `log {`, `log <name> {`.
fn is_log_line(l: &str) -> bool {
    let t = l.trim();
    t == "log" || t.starts_with("log ") || t.starts_with("log\t")
}

/// The lines of one top-level block, from its first line to the `}` at column 0.
struct Block<'a> {
    marker: Option<&'a str>,
    /// the comment line right above is [`OWN_MARK`] with a name
    own: Option<&'a str>,
    /// the comment line right above is [`KEEP_MARKER`]: counts only with the policy's name
    /// and the exact shape, never by itself
    keep: bool,
    reach: Option<&'a str>,
    head: &'a str,
    body: Vec<&'a str>,
}

/// The file's top-level blocks in order; `None` when a block never closes (refused whole).
fn blocks(caddyfile: &str) -> Option<Vec<Block<'_>>> {
    let mut out = Vec::new();
    let mut marker = None;
    let mut own = None;
    let mut keep = false;
    let mut reach = None;
    let mut it = caddyfile.lines();
    while let Some(l) = it.next() {
        if l.trim().is_empty() {
            continue;
        }
        if l.starts_with('#') {
            marker = l.strip_prefix("# site:").map(str::trim_end);
            own = own_name(l);
            keep = l.trim_end() == KEEP_MARKER;
            reach = l.strip_prefix(REACH_MARK).map(str::trim_end);
            continue;
        }
        if l.starts_with(char::is_whitespace) {
            return None;
        }
        let head = l.trim_end();
        let mut body = Vec::new();
        if head.ends_with('{') {
            loop {
                let b = it.next()?;
                if b == "}" {
                    break;
                }
                body.push(b);
            }
        }
        out.push(Block {
            marker,
            own,
            keep,
            reach,
            head,
            body,
        });
        marker = None;
        own = None;
        keep = false;
        reach = None;
    }
    Some(out)
}

/// A live own-domain site as the tables give it: (site code, main domain).
pub type OwnLive<'a> = (&'a str, &'a str);

/// The names on a site block's first line, as Caddy's host matcher holds them: no scheme,
/// no port.
fn head_names(head: &str) -> Vec<&str> {
    let mut out = Vec::new();
    for w in head.trim_end_matches('{').split([' ', ',']) {
        let w = w.trim();
        let w = w.split_once("://").map_or(w, |(_, r)| r);
        let w = w.rsplit_once(':').map_or(w, |(h, _)| h);
        if !w.is_empty() {
            out.push(w);
        }
    }
    out
}

/// Is `# site:<code>` in `caddyfile` once (f163c / ebab8 10:37: an own site's marker on two
/// blocks leaves out neither)?
fn marked_once(caddyfile: &str, code: &str) -> bool {
    caddyfile
        .lines()
        .filter(|l| l.strip_prefix("# site:").map(str::trim_end) == Some(code))
        .count()
        == 1
}

/// Is the block marked `code` with first line `head` a live own domain's, left out of the
/// guard? Only when the tables give that code once, its marker is in the file once, and the
/// block names exactly its domain, or the domain and `www.<domain>` (3e53b M1: one name more
/// is a platform name unguarded).
fn own_exempt(caddyfile: &str, own_live: &[OwnLive<'_>], code: &str, head: &str) -> bool {
    if !marked_once(caddyfile, code) {
        return false;
    }
    let mut rows = own_live.iter().filter(|(c, _)| *c == code);
    let (Some((_, domain)), None) = (rows.next(), rows.next()) else {
        return false;
    };
    let www = alloc::format!("www.{domain}");
    let Some(names) = own_site_names(head) else {
        return false;
    };
    names == [*domain] || names == [*domain, www.as_str()]
}

/// The names on an own site's first line, written as the site serves them: a bare name, or
/// with `https://` and / or `:443` (3e53b M1). Any other scheme or port (f163c r3 N2:
/// `http://<domain>` serves it without TLS, `<domain>:8443` is another site) ⇒ `None`, so the
/// block is not left out as the own site's.
fn own_site_names(head: &str) -> Option<Vec<&str>> {
    own_words(head)
        .into_iter()
        .map(|w| {
            let w = w.strip_prefix("https://").unwrap_or(w);
            let w = w.strip_suffix(":443").unwrap_or(w);
            (!w.contains(':') && !w.contains('/')).then_some(w)
        })
        .collect()
}

/// The names the tables give the live own sites (domain and `www.` name each): the routes
/// Caddy's own reading leaves out. Never read from the file.
pub fn own_hosts(own_live: &[OwnLive<'_>]) -> Vec<String> {
    let mut out = Vec::new();
    for (_, d) in own_live {
        out.push((*d).to_owned());
        out.push(alloc::format!("www.{d}"));
    }
    out
}

/// Is this top-level block a site (not the global options, a snippet or the catch-all)?
fn is_site(b: &Block<'_>) -> bool {
    !(b.head == "{" || b.head.starts_with('(') || b.head == ":80, :443 {")
}

/// A platform block's body: the white-label import, then one route opening with the guard
/// and closing the block; nothing else at the site level. Inside the route the braces never
/// close more than they opened (3e53b L2: a `}` at any indent that ends the route early puts
/// what follows at the site level).
fn guarded(body: &[&str]) -> bool {
    let guard = alloc::format!("\t\timport {CF_ONLY}");
    let shape = matches!(body, ["\timport ez2_whitelabel", "\troute {", g, inner @ .., "\t}"]
        if *g == guard && inner.iter().all(|l| l.starts_with("\t\t") || l.is_empty()));
    // the route's lines: the guard line and what follows it, to the route's own `}`
    shape && braces_hold(&body[2..body.len() - 1])
}

/// (ebab8 12-05 13:05 甲, RULINGS-ebab8-1205-1305-shield) A `# ez2:own` block's body: the
/// guarded shape ([`guarded`]), or exactly one line before it, the block's own certificate
/// given by hand ([`own_tls_line`]). Never a block under `# site:` or the health block.
fn own_guarded(body: &[&str]) -> bool {
    match body {
        [first, rest @ ..] if own_tls_line(first) => guarded(rest),
        _ => guarded(body),
    }
}

/// Is `l` exactly `\ttls /etc/caddy/<dir>/origin.crt /etc/caddy/<dir>/origin.key`, `<dir>`
/// 1 to 32 of lowercase letters, digits and `-` and the same in both paths? No other
/// argument, no `{` block, no other spacing, no other folder or file name.
fn own_tls_line(l: &str) -> bool {
    let Some(rest) = l.strip_prefix("\ttls /etc/caddy/") else {
        return false;
    };
    let Some((dir, key)) = rest.split_once("/origin.crt /etc/caddy/") else {
        return false;
    };
    let dir_ok = (1..=32).contains(&dir.len())
        && dir
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    dir_ok && key.strip_suffix("/origin.key") == Some(dir)
}

/// The lines' braces, counted outside quotes, never go below zero and end at zero.
fn braces_hold(lines: &[&str]) -> bool {
    let mut depth: i64 = 0;
    for l in lines {
        let mut quoted = false;
        let mut escaped = false;
        for ch in l.chars() {
            match ch {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => quoted = !quoted,
                '{' if !quoted => depth += 1,
                '}' if !quoted => depth -= 1,
                _ => {}
            }
            if depth < 0 {
                return false;
            }
        }
    }
    depth == 0
}

/// What keeps `caddyfile` from being guarded; empty = guarded. `own_live`: the codes of
/// own-domain sites that are live, the only `# site:` blocks not checked for the guard.
pub fn findings(caddyfile: &str, own_live: &[OwnLive<'_>]) -> Vec<Finding> {
    findings_with(caddyfile, own_live, None)
}

/// [`findings`] with the host's health policy (`None`: no policy, or one that could not be
/// read: then no block is the health exception). The one block above [`KEEP_MARKER`] is
/// left out of the platform check only when it names exactly the policy's name, is in the
/// guarded health shape, the marker is in the file once, and `(ez2_health_src)` holds the
/// policy's addresses exactly and comes first; anything else about it is a finding.
pub fn findings_with(
    caddyfile: &str,
    own_live: &[OwnLive<'_>],
    health: Option<&HealthPolicy>,
) -> Vec<Finding> {
    findings_full(caddyfile, own_live, health, &[])
}

/// [`findings_with`] with the host's platform domains (`/etc/ez2-cloud/platform-domains`,
/// read whole; empty when not read): a block under [`OWN_MARK`] is the platform's own, not
/// unmarked, when it is in the guarded shape, one hand-given `tls` line before it allowed
/// ([`own_guarded`]; else `own_block_not_guarded`), and every name
/// on it is on that list (else `own_names_not_platform`; a wildcard only `*.<listed>`).
pub fn findings_full(
    caddyfile: &str,
    own_live: &[OwnLive<'_>],
    health: Option<&HealthPolicy>,
    platform: &[String],
) -> Vec<Finding> {
    let mut out = Vec::new();
    for (word, what) in REFUSED_WORDS {
        if caddyfile.contains(word) {
            out.push(found("caddyfile", what));
        }
    }
    if imports_outside(caddyfile) {
        out.push(found("caddyfile", "import_outside_file"));
    }
    let snippet = caddy_cf_only_snippet();
    let head = alloc::format!("({CF_ONLY}) {{");
    match (
        caddyfile.matches(snippet.as_str()).count(),
        caddyfile.lines().filter(|l| l.trim_end() == head).count(),
    ) {
        (1, 1) => {}
        (_, 0) => out.push(found(CF_ONLY, "snippet_missing")),
        _ => out.push(found(CF_ONLY, "snippet_differs")),
    }
    let hs_head = alloc::format!("({HEALTH_SRC}) {{");
    let hs_heads = caddyfile
        .lines()
        .filter(|l| l.trim_end() == hs_head)
        .count();
    let keeps = caddyfile
        .lines()
        .filter(|l| l.trim_end() == KEEP_MARKER)
        .count();
    if keeps > 1 {
        out.push(found("health", "keep_marker_twice"));
    }
    if hs_heads > 0 || keeps > 0 {
        let differs = |p: &HealthPolicy| {
            caddyfile.matches(health_snippet(p).as_str()).count() != 1 || hs_heads != 1
        };
        match health {
            None => out.push(found(HEALTH_SRC, "health_without_policy")),
            Some(p) if differs(p) => out.push(found(HEALTH_SRC, "health_snippet_differs")),
            Some(_) => {}
        }
    }
    let Some(all) = blocks(caddyfile) else {
        out.push(found("caddyfile", "unreadable"));
        return out;
    };
    let snippet_at = all.iter().position(|b| b.head == head);
    let hs_at = all.iter().position(|b| b.head == hs_head);
    let mut health_log = 0;
    for (i, b) in all.iter().enumerate() {
        if !is_site(b) {
            continue;
        }
        let names = b.head.trim_end_matches('{').trim_end();
        let own_ok = b.own.is_some() && own_block_names(b.head, platform);
        if names.contains('*') && !own_ok {
            out.push(found(names, "wildcard_site"));
        }
        if let Some(code) = b.reach {
            out.push(found(code, "reach_left"));
            continue;
        }
        if let Some(name) = b.own {
            if !own_ok {
                out.push(found(name, "own_names_not_platform"));
            }
            if !own_guarded(&b.body) {
                out.push(found(name, "own_block_not_guarded"));
            }
            if snippet_at.is_some_and(|at| at > i) {
                out.push(found(name, "snippet_after_site"));
            }
            continue;
        }
        if b.marker.is_none() && b.keep {
            let accepted = keeps == 1
                && health.is_some_and(|p| head_names(b.head) == [p.name.as_str()])
                && health_guarded(&b.body);
            if accepted && b.body.contains(&HEALTH_LOG[0]) {
                health_log += 1;
            }
            if !accepted {
                out.push(found(names, "keep_not_accepted"));
            } else if hs_at.is_none_or(|s| s > i) {
                out.push(found(names, "health_snippet_after_site"));
            }
            continue;
        }
        let Some(code) = b.marker else {
            out.push(found(names, "unmarked_site"));
            continue;
        };
        if snippet_at.is_some_and(|s| s > i) {
            out.push(found(code, "snippet_after_site"));
        }
        if !guarded(&b.body) && !own_exempt(caddyfile, own_live, code, b.head) {
            let listed = own_live.iter().any(|(c, _)| *c == code);
            let what = if !listed {
                "block_not_guarded"
            } else if marked_once(caddyfile, code) {
                "own_names_differ"
            } else {
                "own_marker_twice"
            };
            out.push(found(code, what));
        }
    }
    // the one access log is the accepted health block's (3e53b 21:2x: a log in ez2_whitelabel
    // or any other block, the global options included, is refused)
    if caddyfile.lines().filter(|l| is_log_line(l)).count() > health_log {
        out.push(found("caddyfile", "log_outside_health"));
    }
    let catchall_last = caddyfile.matches(CATCHALL_BLOCK).count() == 1
        && caddyfile.trim_end().ends_with(CATCHALL_BLOCK.trim_end());
    if !catchall_last {
        out.push(found("catch-all", "catchall_not_last"));
    }
    out
}

/// `caddyfile` with the snippet (put before the first site, or replaced in place when it
/// holds other ranges) and the catch-all as the last block. The site blocks are not
/// touched; `None` when the file cannot be read as blocks.
pub fn with_guard(caddyfile: &str) -> Option<String> {
    put_snippet(caddyfile, true)
}

/// (ebab8 13:14 甲 2) What the entry's writers send: a file where some block imports
/// [`CF_ONLY`] gets the snippet (before the first site, or the old one replaced in place)
/// when it does not hold the current one exactly once; anything else is left byte for byte,
/// the catch-all included (adding that is the shield's own apply). A block made by
/// [`crate::site::caddy_platform_block`] — a new site, a suspension page, a quarantine —
/// imports the snippet, and an entry from before the shield has none: Caddy refuses the
/// whole file ("File to import not found"), so every creation, archive and restore would
/// stop at its validate. `None` when the file cannot be read as blocks.
pub fn with_snippet_where_imported(caddyfile: &str) -> Option<String> {
    let import = alloc::format!("import {CF_ONLY}");
    if !caddyfile.lines().any(|l| l.trim() == import) {
        return Some(caddyfile.to_owned());
    }
    let snippet = caddy_cf_only_snippet();
    let head = alloc::format!("({CF_ONLY}) {{");
    if caddyfile.matches(snippet.as_str()).count() == 1
        && caddyfile.lines().filter(|l| l.trim_end() == head).count() == 1
    {
        return Some(caddyfile.to_owned());
    }
    put_snippet(caddyfile, false)
}

fn put_snippet(caddyfile: &str, catchall: bool) -> Option<String> {
    blocks(caddyfile)?;
    let head = alloc::format!("({CF_ONLY}) {{");
    // the file's lines without the old snippet (and the catch-all for the guard); `at` =
    // where a site (or its comment lines) begins first, or where the old snippet stood
    let text = if catchall {
        caddyfile.replace(CATCHALL_BLOCK, "")
    } else {
        caddyfile.to_owned()
    };
    let mut kept: Vec<&str> = Vec::new();
    let mut at: Option<usize> = None;
    let mut comments_from: Option<usize> = None;
    let mut it = text.lines();
    while let Some(l) = it.next() {
        if l.trim_end() == head {
            for b in it.by_ref() {
                if b == "}" {
                    break;
                }
            }
            at.get_or_insert(kept.len());
            continue;
        }
        if l.starts_with('#') || l.trim().is_empty() {
            if l.starts_with('#') {
                comments_from.get_or_insert(kept.len());
            }
            kept.push(l);
            continue;
        }
        let starts_site = l != "{" && !l.starts_with('(');
        if starts_site {
            at.get_or_insert(comments_from.unwrap_or(kept.len()));
        }
        comments_from = None;
        kept.push(l);
        if l.trim_end().ends_with('{') {
            for b in it.by_ref() {
                kept.push(b);
                if b == "}" {
                    break;
                }
            }
        }
    }
    let at = at.unwrap_or(kept.len());
    let snippet = caddy_cf_only_snippet();
    let mut out = String::new();
    for l in &kept[..at] {
        out.push_str(l);
        out.push('\n');
    }
    if !out.is_empty() && !out.ends_with("\n\n") {
        out.push('\n');
    }
    out.push_str(&snippet);
    out.push('\n');
    for l in kept[at..].iter().skip_while(|l| l.trim().is_empty()) {
        out.push_str(l);
        out.push('\n');
    }
    let mut out = out.trim_end().to_owned();
    if catchall {
        out.push_str("\n\n");
        out.push_str(CATCHALL_BLOCK);
    } else {
        out.push('\n');
    }
    Some(out)
}

/// `caddyfile` with every `# site:` block not left out by `own_live` (see [`findings`]) put in the guarded shape, its
/// own lines kept as they are, one level deeper inside the route (an upstream a blue-green
/// restore changed stays the one it is), then [`with_guard`]. A block already guarded is
/// left as it is. `None` when the file cannot be read as blocks.
pub fn guard_blocks(caddyfile: &str, own_live: &[OwnLive<'_>]) -> Option<String> {
    guard_blocks_with(caddyfile, own_live, None)
}

/// [`guard_blocks`] with the host's health policy: the one unmarked block that names exactly
/// the policy's name and holds the health lines as the entry had them (R5B, comment lines
/// aside) gets [`KEEP_MARKER`] above it and the health guard instead of Cloudflare's, its lines
/// one level deeper in the route, and `(ez2_health_src)` goes right after the cf-only snippet.
/// Any other shape under that name is left as it is, so [`findings_with`] names it and the
/// apply is refused. No policy: nothing is made the health block.
pub fn guard_blocks_with(
    caddyfile: &str,
    own_live: &[OwnLive<'_>],
    health: Option<&HealthPolicy>,
) -> Option<String> {
    blocks(caddyfile)?;
    let mut out = String::new();
    let mut code: Option<&str> = None;
    let mut keep = false;
    let mut it = caddyfile.lines();
    while let Some(l) = it.next() {
        let head = !(l.trim().is_empty()
            || l.starts_with('#')
            || !l.trim_end().ends_with('{')
            || l.starts_with(char::is_whitespace));
        if !head {
            out.push_str(l);
            out.push('\n');
        }
        if l.starts_with('#') {
            code = l.strip_prefix("# site:").map(str::trim_end);
            keep = l.trim_end() == KEEP_MARKER;
            continue;
        }
        if !head {
            continue;
        }
        let mut body: Vec<&str> = Vec::new();
        for b in it.by_ref() {
            if b == "}" {
                break;
            }
            body.push(b);
        }
        let health_name =
            code.is_none() && health.is_some_and(|p| head_names(l) == [p.name.as_str()]);
        if health_name && !health_guarded(&body) && health_unguarded(&body) {
            if !keep {
                out.push_str(KEEP_MARKER);
                out.push('\n');
            }
            out.push_str(l);
            out.push('\n');
            for h in health_guarded_lines(true) {
                out.push_str(&h);
                out.push('\n');
            }
            out.push_str("}\n");
            code = None;
            keep = false;
            continue;
        }
        out.push_str(l);
        out.push('\n');
        let platform = code.is_some_and(|c| !own_exempt(caddyfile, own_live, c, l.trim_end()));
        if platform && !guarded(&body) {
            out.push_str("\timport ez2_whitelabel\n\troute {\n");
            out.push_str(&alloc::format!("\t\timport {CF_ONLY}\n"));
            for b in body.iter().filter(|b| **b != "\timport ez2_whitelabel") {
                if !b.is_empty() {
                    out.push('\t');
                }
                out.push_str(b);
                out.push('\n');
            }
            out.push_str("\t}\n");
        } else {
            for b in &body {
                out.push_str(b);
                out.push('\n');
            }
        }
        out.push_str("}\n");
        code = None;
        keep = false;
    }
    let out = with_guard(&out)?;
    match health {
        Some(p) if out.lines().any(|l| l.trim_end() == KEEP_MARKER) => put_health_snippet(&out, p),
        _ => Some(out),
    }
}

/// `text` (the cf-only snippet in it once) with any `(ez2_health_src)` block and the blank
/// line after it taken out, and the policy's one put right after the cf-only snippet.
fn put_health_snippet(text: &str, p: &HealthPolicy) -> Option<String> {
    let hs_head = alloc::format!("({HEALTH_SRC}) {{");
    let mut kept = String::new();
    let mut it = text.lines().peekable();
    while let Some(l) = it.next() {
        if l.trim_end() == hs_head {
            for b in it.by_ref() {
                if b == "}" {
                    break;
                }
            }
            if it.peek().is_some_and(|n| n.trim().is_empty()) {
                it.next();
            }
            continue;
        }
        kept.push_str(l);
        kept.push('\n');
    }
    let cf = caddy_cf_only_snippet();
    let at = kept.find(cf.as_str())? + cf.len();
    Some(alloc::format!(
        "{}\n{}{}",
        &kept[..at],
        health_snippet(p),
        &kept[at..]
    ))
}

/// The sites whose one-time block is in `caddyfile`, by the code on its mark line.
pub fn reach_left(caddyfile: &str) -> Vec<&str> {
    caddyfile
        .lines()
        .filter_map(|l| l.strip_prefix(REACH_MARK).map(str::trim_end))
        .collect()
}

/// `caddyfile` with go-live's one-time `block` for `code`, marked, right before the
/// catch-all (which stays last). `None` when another one-time block is there already (one
/// left behind is a person's to look at, never a second one on top), the catch-all is not
/// the last block once, the block is not one top-level block, or the file cannot be read.
pub fn with_reach(caddyfile: &str, code: &str, block: &str) -> Option<String> {
    blocks(caddyfile)?;
    let one = blocks(block)?;
    if one.len() != 1 || block.starts_with('#') || !reach_left(caddyfile).is_empty() {
        return None;
    }
    if code.is_empty() || !code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return None;
    }
    if caddyfile.matches(CATCHALL_BLOCK).count() != 1
        || !caddyfile.trim_end().ends_with(CATCHALL_BLOCK.trim_end())
    {
        return None;
    }
    let (before, after) = caddyfile.split_once(CATCHALL_BLOCK)?;
    let mut out = before.trim_end().to_owned();
    out.push_str("\n\n");
    out.push_str(REACH_MARK);
    out.push_str(code);
    out.push('\n');
    out.push_str(block.trim_end());
    out.push_str("\n\n");
    out.push_str(CATCHALL_BLOCK);
    out.push_str(after);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::site::{caddy_block_suspended, caddy_block_upstream, Limits, SiteSpec};

    fn spec(code: &str, host: &str) -> SiteSpec {
        SiteSpec::new(code, 112, 12, &[host], true, "zh_TW", Limits::TEST_TIER).unwrap()
    }

    const HEAD: &str = "{\n\temail x@example.test\n}\n\n(ez2_whitelabel) {\n\theader -Server\n\thandle_errors {\n\t\trespond \"x\"\n\t}\n}\n";

    fn file(blocks: &[String]) -> String {
        let mut f = alloc::format!("{HEAD}\n{}\n", caddy_cf_only_snippet());
        for b in blocks {
            f.push_str(b);
            f.push('\n');
        }
        f.push_str(CATCHALL_BLOCK);
        f
    }

    fn whats(f: &[Finding]) -> Vec<(&str, &str)> {
        f.iter().map(|x| (x.at.as_str(), x.what)).collect()
    }

    #[test]
    fn every_platform_shape_is_guarded_and_the_file_reads_clean() {
        let a = spec("site2", "a.example.test");
        let b = spec("site3", "b.example.test");
        let f = file(&[
            caddy_block_upstream(&a, "10.77.0.12"),
            caddy_block_suspended(&b, "/srv/errors/suspended.html"),
            crate::quarantine::caddy_block(&spec("site4", "c.example.test"), "/srv/q/q.html"),
        ]);
        assert_eq!(
            whats(&findings(&f, &[])),
            [],
            "reason: clean_file_has_findings"
        );
        // the guard is the route's first line, the white-label import stays at the site level
        assert!(
            caddy_block_upstream(&a, "10.77.0.12")
                .starts_with("# site:site2\na.example.test {\n\timport ez2_whitelabel\n\troute {\n\t\timport ez2_cf_only\n"),
            "reason: block_shape"
        );
        // the snippet is the dated list, whole
        let s = caddy_cf_only_snippet();
        for r in crate::cfonly::BUILTIN_V4 {
            assert!(s.contains(r), "reason: snippet_range {r}");
        }
        assert!(s.ends_with("\tabort @not_cf\n}\n"), "reason: snippet_abort");
        // (ebab8 13:14 甲) the entry's own loopback is let through, as the last words of the
        // one remote_ip line, and nothing wider: no private range the customers' CTs sit in
        let line = s.lines().find(|l| l.contains("remote_ip")).unwrap_or("");
        assert!(
            line.ends_with(" 127.0.0.1/32 ::1/128"),
            "reason: snippet_loopback {line}"
        );
        let words: Vec<&str> = line.split_whitespace().skip(3).collect();
        assert_eq!(
            words.len(),
            crate::cfonly::BUILTIN_V4.len() + 2,
            "reason: snippet_only_cf_and_loopback {line}"
        );
        for w in ["10.", "172.16.", "192.168.", "127.0.0.0/8", "0.0.0.0"] {
            assert!(
                !words.iter().any(|x| x.starts_with(w)),
                "reason: snippet_no_private {w}"
            );
        }
    }

    #[test]
    fn one_block_without_the_guard_is_named() {
        let a = spec("site2", "a.example.test");
        let old = "# site:s-oldold\nold.example.test {\n\timport ez2_whitelabel\n\treverse_proxy 10.77.0.20:80\n}\n";
        let f = file(&[caddy_block_upstream(&a, "10.77.0.12"), old.to_owned()]);
        assert_eq!(
            whats(&findings(&f, &[])),
            [("s-oldold", "block_not_guarded")],
            "reason: unguarded_block_named"
        );
        // a live own-domain site is reached directly, by design
        assert_eq!(
            whats(&findings(&f, &[("s-oldold", "old.example.test")])),
            [],
            "reason: own_live_exempt"
        );
        // the guard moved after something that answers is not the guard
        let late = caddy_block_upstream(&a, "10.77.0.12").replace(
            "\troute {\n\t\timport ez2_cf_only\n\t\theader {",
            "\troute {\n\t\theader {",
        );
        let late = late.replace("\t}\n}\n", "\t\timport ez2_cf_only\n\t}\n}\n");
        assert_eq!(
            whats(&findings(&file(&[late]), &[])),
            [("site2", "block_not_guarded")],
            "reason: guard_not_first"
        );
        // something answering at the site level, outside the route
        let outside = caddy_block_upstream(&a, "10.77.0.12").replace(
            "\timport ez2_whitelabel\n",
            "\timport ez2_whitelabel\n\trespond \"hi\"\n",
        );
        assert_eq!(
            whats(&findings(&file(&[outside]), &[])),
            [("site2", "block_not_guarded")],
            "reason: site_level_answer"
        );
        // the route closed after the guard and something answering after it, at the site level
        let between = caddy_block_upstream(&a, "10.77.0.12").replace(
            "\t\timport ez2_cf_only\n",
            "\t\timport ez2_cf_only\n\t}\n\trespond \"hi\"\n\troute {\n",
        );
        assert_eq!(
            whats(&findings(&file(&[between]), &[])),
            [("site2", "block_not_guarded")],
            "reason: answer_between_routes"
        );
        // a line at the site's indent inside the route: the guarded shape is exact, not only
        // what Caddy would read the same
        let shallow = caddy_block_upstream(&a, "10.77.0.12").replace(
            "\t\timport ez2_cf_only\n",
            "\t\timport ez2_cf_only\n\trespond \"hi\"\n",
        );
        assert_eq!(
            whats(&findings(&file(&[shallow]), &[])),
            [("site2", "block_not_guarded")],
            "reason: site_indent_inside_route"
        );
    }

    #[test]
    fn the_snippet_must_be_there_once_with_the_dated_ranges() {
        let a = caddy_block_upstream(&spec("site2", "a.example.test"), "10.77.0.12");
        let f = file(core::slice::from_ref(&a));
        let gone = f.replace(&caddy_cf_only_snippet(), "");
        assert_eq!(
            whats(&findings(&gone, &[])),
            [("ez2_cf_only", "snippet_missing")],
            "reason: snippet_missing"
        );
        let last = alloc::format!(
            " {}",
            crate::cfonly::BUILTIN_V4[crate::cfonly::BUILTIN_V4.len() - 1]
        );
        let other = f.replace(&last, "");
        assert_eq!(
            whats(&findings(&other, &[])),
            [("ez2_cf_only", "snippet_differs")],
            "reason: snippet_ranges"
        );
        let after = f.replace(&caddy_cf_only_snippet(), "").replace(
            CATCHALL_BLOCK,
            &alloc::format!("{}\n{CATCHALL_BLOCK}", caddy_cf_only_snippet()),
        );
        assert!(
            whats(&findings(&after, &[])).contains(&("site2", "snippet_after_site")),
            "reason: snippet_after_site"
        );
    }

    const OWN: &str = "# ez2:own ez2page\nez2.page, *.ez2.page {\n\timport ez2_whitelabel\n\troute {\n\t\timport ez2_cf_only\n\t\treverse_proxy 10.77.0.124:80\n\t}\n}\n";

    fn ours() -> Vec<String> {
        alloc::vec!["ez2.page".to_owned()]
    }

    /// (ebab8 12-05 13:05 甲, 3e53b CHECKLIST-shield-own-tls-file) An own block may have one
    /// line before the white-label import, its certificate given by hand in one fixed shape;
    /// a customer's block may not, and no other tls line, place or shape counts.
    #[test]
    fn an_own_block_may_name_its_own_certificate_in_one_line() {
        let a = caddy_block_upstream(&spec("site2", "a.example.test"), "10.77.0.12");
        let tls = "\ttls /etc/caddy/ez2page/origin.crt /etc/caddy/ez2page/origin.key\n";
        let with = |line: &str| {
            file(&[
                a.clone(),
                OWN.replace(
                    "\timport ez2_whitelabel\n",
                    &alloc::format!("{line}\timport ez2_whitelabel\n"),
                ),
            ])
        };
        // positive control: the line read as before (only the guarded shape) is refused
        let f = with(tls);
        let own_tls = OWN.replace(
            "\timport ez2_whitelabel\n",
            &alloc::format!("{tls}\timport ez2_whitelabel\n"),
        );
        let body: Vec<&str> = own_tls.lines().skip(2).take_while(|l| *l != "}").collect();
        assert!(!guarded(&body), "reason: owntls_positive_control");
        assert!(own_guarded(&body), "reason: owntls_body_ok");
        assert_eq!(
            whats(&findings_full(&f, &[], None, &ours())),
            [],
            "reason: owntls_ok"
        );
        // the S6 shape (fc7f9 shieldchk cand.caddy): two own blocks, each its own folder
        let list: Vec<String> = [
            "ez2.page",
            "www.ez2.page",
            "ownsite.example",
            "www.ownsite.example",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        let two = file(&[a.clone(), S6_OWN.to_owned()]);
        assert_eq!(
            whats(&findings_full(&two, &[], None, &list)),
            [],
            "reason: owntls_s6_candidate"
        );
        // every other shape, place or count of a tls line is refused
        let not = |g: &str, why: &str| {
            assert!(
                whats(&findings_full(g, &[], None, &ours()))
                    .contains(&("ez2page", "own_block_not_guarded")),
                "reason: {why}"
            );
        };
        for (line, why) in [
            (
                "\ttls /etc/caddy/ez2page/origin.crt /etc/caddy/other/origin.key\n",
                "owntls_two_dirs",
            ),
            (
                "\ttls /etc/caddy/../origin.crt /etc/caddy/../origin.key\n",
                "owntls_dotdot",
            ),
            (
                "\ttls /etc/caddy/ez2.page/origin.crt /etc/caddy/ez2.page/origin.key\n",
                "owntls_dot_dir",
            ),
            (
                "\ttls /etc/caddy/EZ2/origin.crt /etc/caddy/EZ2/origin.key\n",
                "owntls_upper_dir",
            ),
            (
                "\ttls /etc/caddy//origin.crt /etc/caddy//origin.key\n",
                "owntls_empty_dir",
            ),
            (
                "\ttls /etc/caddy/a/b/origin.crt /etc/caddy/a/b/origin.key\n",
                "owntls_nested_dir",
            ),
            (
                "\ttls /etc/ssl/ez2page/origin.crt /etc/ssl/ez2page/origin.key\n",
                "owntls_other_root",
            ),
            (
                "\ttls /etc/ssl/ez2page/origin.crt /etc/caddy/ez2page/origin.key\n",
                "owntls_cert_other_root",
            ),
            (
                "\ttls /etc/caddy/ez2page/cert.pem /etc/caddy/ez2page/origin.key\n",
                "owntls_other_file",
            ),
            (
                "\ttls  /etc/caddy/ez2page/origin.crt /etc/caddy/ez2page/origin.key\n",
                "owntls_two_spaces",
            ),
            (
                "\ttls /etc/caddy/ez2page/origin.crt /etc/caddy/ez2page/origin.key \n",
                "owntls_trailing_space",
            ),
            (
                "\ttls\t/etc/caddy/ez2page/origin.crt /etc/caddy/ez2page/origin.key\n",
                "owntls_tab",
            ),
            (
                "    tls /etc/caddy/ez2page/origin.crt /etc/caddy/ez2page/origin.key\n",
                "owntls_spaces_indent",
            ),
            (
                "\ttls /etc/caddy/ez2page/origin.crt /etc/caddy/ez2page/origin.key x\n",
                "owntls_third_arg",
            ),
            (
                "\ttls /etc/caddy/ez2page/origin.crt /etc/caddy/ez2page/origin.key {\n\t}\n",
                "owntls_block",
            ),
            ("\ttls {\n\t}\n", "owntls_bare_block"),
            ("\ttls ops@example.test\n", "owntls_email"),
            ("\ttls /etc/caddy/ez2page/origin.crt\n", "owntls_one_path"),
            (&alloc::format!("{tls}{tls}"), "owntls_twice"),
            (
                &alloc::format!("{tls}\theader -Server\n"),
                "owntls_and_another_line",
            ),
        ] {
            not(&with(line), why);
        }
        // the right line in the wrong place: after the import, or after the route (inside the route
        // any `\t\t` line is the route's, as before: Caddy's adapt refuses a tls there)
        not(
            &file(&[
                a.clone(),
                OWN.replace("\troute {\n", &alloc::format!("{tls}\troute {{\n")),
            ]),
            "owntls_after_import",
        );
        not(
            &file(&[
                a.clone(),
                OWN.replace("\t}\n}\n", &alloc::format!("\t}}\n{tls}}}\n")),
            ]),
            "owntls_after_route",
        );
        // a customer's block with the very same line stays refused
        let site = a.replace(
            "\timport ez2_whitelabel\n",
            "\ttls /etc/caddy/site2/origin.crt /etc/caddy/site2/origin.key\n\timport ez2_whitelabel\n",
        );
        assert_ne!(site, a, "reason: owntls_site_fixture_changed");
        assert!(
            whats(&findings_full(&file(&[site]), &[], None, &ours()))
                .contains(&("site2", "block_not_guarded")),
            "reason: owntls_site_refused"
        );
    }

    /// fc7f9 shieldchk-fc7f9-1205 own.txt (S6 r7's two own blocks, sha da0442afc8a6b09f).
    /// (inline: the crate's sources read no file, not even in tests; boundary.rs, #532 M4)
    const S6_OWN: &str = "# ez2:own ez2page\nez2.page, www.ez2.page, *.ez2.page {\n\ttls /etc/caddy/ez2page/origin.crt /etc/caddy/ez2page/origin.key\n\timport ez2_whitelabel\n\troute {\n\t\timport ez2_cf_only\n\t\theader {\n\t\t\t-Server\n\t\t\t-Via\n\t\t\t-X-Powered-By\n\t\t\tStrict-Transport-Security \"max-age=31536000\"\n\t\t\tX-Content-Type-Options nosniff\n\t\t\tReferrer-Policy strict-origin-when-cross-origin\n\t\t}\n\t\t@wwwpage host www.ez2.page\n\t\tredir @wwwpage https://ez2.page{uri} permanent\n\t\t@landing {\n\t\t\thost ez2.page\n\t\t\tpath / /privacy /consent /terms /pricing /demo /themes /admin-preview /robots.txt\n\t\t}\n\t\treverse_proxy @landing 10.77.0.24:4318\n\t\treverse_proxy 10.77.0.24:4317\n\t}\n}\n\n# ez2:own ownsite\nownsite.example, www.ownsite.example {\n\ttls /etc/caddy/ownsite/origin.crt /etc/caddy/ownsite/origin.key\n\timport ez2_whitelabel\n\troute {\n\t\timport ez2_cf_only\n\t\theader {\n\t\t\t-Server\n\t\t\t-Via\n\t\t\t-X-Powered-By\n\t\t\tStrict-Transport-Security \"max-age=31536000\"\n\t\t\tX-Content-Type-Options nosniff\n\t\t\tReferrer-Policy strict-origin-when-cross-origin\n\t\t}\n\t\t@www host www.ownsite.example\n\t\tredir @www https://ownsite.example{uri} permanent\n\t\treverse_proxy 10.77.0.24:4317\n\t}\n}\n";

    #[test]
    fn a_platform_block_of_our_own_is_read_with_its_mark() {
        let a = caddy_block_upstream(&spec("site2", "a.example.test"), "10.77.0.12");
        let f = file(&[a.clone(), OWN.to_owned()]);
        // positive control (ebab8 21:45): read as before this mark, the block is unmarked and
        // the whole entry refused, so every own-domain go-live and edge shield stops
        let before = f.replace("# ez2:own ez2page\n", "# platform:ez2page\n");
        assert_eq!(
            whats(&findings_full(&before, &[], None, &ours())),
            [
                ("ez2.page, *.ez2.page", "wildcard_site"),
                ("ez2.page, *.ez2.page", "unmarked_site")
            ],
            "reason: own_positive_control"
        );
        assert_eq!(
            whats(&findings_full(&f, &[], None, &ours())),
            [],
            "reason: own_block_clean"
        );
        // a mark whose name is out of shape is no mark
        let bad = f.replace("# ez2:own ez2page\n", "# ez2:own EZ2 page\n");
        assert!(
            whats(&findings_full(&bad, &[], None, &ours()))
                .contains(&("ez2.page, *.ez2.page", "unmarked_site")),
            "reason: own_name_shape"
        );
        // not in the guarded shape
        let open = f.replace(
            "\t\timport ez2_cf_only\n\t\treverse_proxy 10.77.0.124",
            "\t\treverse_proxy 10.77.0.124",
        );
        assert!(
            whats(&findings_full(&open, &[], None, &ours()))
                .contains(&("ez2page", "own_block_not_guarded")),
            "reason: own_not_guarded"
        );
        // names: a wildcard only right under a listed domain; a plain name on the list word for
        // word (ebab8 23:2x), never one under a listed domain; a list not read refuses all
        for (head, why) in [
            ("ez2.page, *.other.example {", "own_wild_unlisted"),
            ("ez2.page, *.*.ez2.page {", "own_wild_two_levels"),
            ("* {", "own_wild_bare"),
            ("ez2.page, shop.example {", "own_plain_unlisted"),
            ("ez2.page, shop0123.ez2.page {", "own_plain_under_listed"),
            ("www.ez2.page {", "own_www_unlisted"),
            ("http://ez2.page {", "own_scheme"),
            ("ez2.page:8443 {", "own_port"),
            ("https://ez2.page, *.ez2.page {", "own_scheme_https"),
        ] {
            let g = f.replace("ez2.page, *.ez2.page {", head);
            assert!(
                whats(&findings_full(&g, &[], None, &ours()))
                    .contains(&("ez2page", "own_names_not_platform")),
                "reason: {why}"
            );
        }
        // the list ebab8 23:2x set: both domains and their www names, each word for word
        let list: Vec<String> = [
            "ez2.page",
            "www.ez2.page",
            "ownsite.example",
            "www.ownsite.example",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        let two = f.replace(
            "ez2.page, *.ez2.page {",
            "ez2.page, www.ez2.page, *.ez2.page, ownsite.example, www.ownsite.example {",
        );
        assert_eq!(
            whats(&findings_full(&two, &[], None, &list)),
            [],
            "reason: own_listed_names_ok"
        );
        let sub = f.replace(
            "ez2.page, *.ez2.page {",
            "ownsite.example, shop.ownsite.example {",
        );
        assert!(
            whats(&findings_full(&sub, &[], None, &list))
                .contains(&("ez2page", "own_names_not_platform")),
            "reason: own_plain_under_listed_ownsite"
        );
        let unread = findings_full(&f, &[], None, &[]);
        let w = whats(&unread);
        assert!(
            w.contains(&("ez2page", "own_names_not_platform"))
                && w.contains(&("ez2.page, *.ez2.page", "wildcard_site")),
            "reason: own_list_unread {w:?}"
        );
        // a customer's block with a wildcard stays refused, the platform list or not
        let wild = a.replace("a.example.test {", "*.ez2.page {");
        assert!(
            whats(&findings_full(&file(&[wild]), &[], None, &ours()))
                .contains(&("*.ez2.page", "wildcard_site")),
            "reason: site_wildcard_still_refused"
        );
        // the shield's own apply and every by-code writer leave it byte for byte
        let g = guard_blocks_with(&f, &[], None).unwrap();
        assert!(g.contains(OWN), "reason: own_kept_by_guard");
    }

    #[test]
    fn names_the_guard_cannot_cover_are_refused() {
        let a = caddy_block_upstream(&spec("site2", "a.example.test"), "10.77.0.12");
        let wild = a.replace("a.example.test {", "*.example.test {");
        assert!(
            whats(&findings(&file(&[wild]), &[])).contains(&("*.example.test", "wildcard_site")),
            "reason: wildcard"
        );
        let bare = "other.example.test {\n\treverse_proxy 10.77.0.30:80\n}\n".to_owned();
        assert_eq!(
            whats(&findings(&file(&[a.clone(), bare]), &[])),
            [("other.example.test", "unmarked_site")],
            "reason: unmarked"
        );
        for (word, what) in REFUSED_WORDS {
            let f = file(core::slice::from_ref(&a)).replace(
                "\temail x@example.test\n",
                &alloc::format!("\temail x@example.test\n\t{word}\n"),
            );
            assert!(
                whats(&findings(&f, &[])).contains(&("caddyfile", what)),
                "reason: refused_word {word}"
            );
        }
    }

    #[test]
    fn the_catch_all_is_the_last_block_once() {
        let a = caddy_block_upstream(&spec("site2", "a.example.test"), "10.77.0.12");
        let f = file(core::slice::from_ref(&a));
        let no = f.replace(CATCHALL_BLOCK, "");
        assert_eq!(
            whats(&findings(&no, &[])),
            [("catch-all", "catchall_not_last")],
            "reason: catchall_missing"
        );
        let early = no.replace(
            "# site:site2",
            &alloc::format!("{CATCHALL_BLOCK}\n# site:site2"),
        );
        assert_eq!(
            whats(&findings(&early, &[])),
            [("catch-all", "catchall_not_last")],
            "reason: catchall_early"
        );
        let twice = alloc::format!("{f}\n{CATCHALL_BLOCK}");
        assert_eq!(
            whats(&findings(&twice, &[])),
            [("catch-all", "catchall_not_last")],
            "reason: catchall_twice"
        );
    }

    #[test]
    fn with_guard_puts_the_snippet_first_and_the_catch_all_last() {
        let a = caddy_block_upstream(&spec("site2", "a.example.test"), "10.77.0.12");
        let bare = alloc::format!("{HEAD}\n{a}");
        let g = with_guard(&bare).unwrap();
        assert_eq!(whats(&findings(&g, &[])), [], "reason: with_guard_clean");
        assert!(g.starts_with(HEAD), "reason: head_kept");
        assert_eq!(with_guard(&g).unwrap(), g, "reason: with_guard_twice_same");
        // an old snippet with other ranges is replaced where it stands
        let last = alloc::format!(
            " {}",
            crate::cfonly::BUILTIN_V4[crate::cfonly::BUILTIN_V4.len() - 1]
        );
        let old = g.replace(&last, "");
        // the range taken out was there, or the next line proves nothing (3e53b / f163c L on
        // aead5860e1)
        assert_ne!(old, g, "reason: old_snippet_differs");
        assert_eq!(with_guard(&old).unwrap(), g, "reason: old_snippet_replaced");
        // a catch-all in the middle goes last
        let mid = g.replace(CATCHALL_BLOCK, "").replace(
            "# site:site2",
            &alloc::format!("{CATCHALL_BLOCK}\n# site:site2"),
        );
        assert_eq!(
            whats(&findings(&with_guard(&mid).unwrap(), &[])),
            [],
            "reason: catchall_moved"
        );
        assert_eq!(
            with_guard("x {\n\tabort\n"),
            None,
            "reason: unclosed_refused"
        );
    }

    /// (ebab8 13:14 甲 2) a writer's file: the snippet comes with the first block that
    /// imports it, nothing else changes (no catch-all, no other block guarded).
    #[test]
    fn a_block_that_imports_the_snippet_brings_the_snippet_and_nothing_else() {
        let old = "# site:site1\nsite1.example.test {\n\timport ez2_whitelabel\n\treverse_proxy 10.77.0.41:80\n}\n";
        let unmarked = "health.example.org {\n\timport ez2_whitelabel\n\trespond 404\n}\n";
        let pre = alloc::format!("{HEAD}\n{unmarked}\n{old}");
        // nothing imports it: byte for byte
        assert_eq!(
            with_snippet_where_imported(&pre).unwrap(),
            pre,
            "reason: no_import_untouched"
        );
        // a new site on an entry from before the shield: the snippet once, before the first
        // site; the head, the other blocks and their order as they were; no catch-all
        let new = caddy_block_upstream(&spec("site2", "a.example.test"), "10.77.0.12");
        let f = alloc::format!("{pre}\n{new}");
        let w = with_snippet_where_imported(&f).unwrap();
        let snippet = caddy_cf_only_snippet();
        assert_eq!(
            w.matches(snippet.as_str()).count(),
            1,
            "reason: snippet_brought"
        );
        assert_eq!(
            w.replacen(&alloc::format!("{snippet}\n"), "", 1),
            f,
            "reason: only_the_snippet_added"
        );
        assert!(
            w.find(snippet.as_str()) < w.find("health.example.org"),
            "reason: snippet_before_the_first_site"
        );
        assert!(!w.contains(CATCHALL_BLOCK), "reason: no_catch_all_added");
        assert!(
            whats(&findings(&w, &[])).contains(&("health.example.org", "unmarked_site"))
                && whats(&findings(&w, &[])).contains(&("site1", "block_not_guarded")),
            "reason: others_not_guarded"
        );
        // (ebab8 13:22 二) the snippet there is not the shield applied: the check still names
        // every old block and the missing catch-all, and the new block is not among them
        assert_eq!(
            whats(&findings(&w, &[])),
            [
                ("health.example.org", "unmarked_site"),
                ("site1", "block_not_guarded"),
                ("catch-all", "catchall_not_last"),
            ],
            "reason: snippet_there_is_not_guarded"
        );
        // the current snippet already there: byte for byte; an old one: replaced in place
        assert_eq!(
            with_snippet_where_imported(&w).unwrap(),
            w,
            "reason: snippet_twice_same"
        );
        let old_snippet = w.replace(" 127.0.0.1/32 ::1/128", "");
        assert_eq!(
            with_snippet_where_imported(&old_snippet).unwrap(),
            w,
            "reason: old_snippet_replaced_in_place"
        );
        assert_eq!(
            with_snippet_where_imported("x {\n\timport ez2_cf_only\n"),
            None,
            "reason: unclosed_refused"
        );
    }

    #[test]
    fn guard_blocks_wraps_old_blocks_and_keeps_their_lines() {
        let old = "# site:site1\nsite1.example.test {\n\timport ez2_whitelabel\n\theader {\n\t\t-Server\n\t}\n\treverse_proxy 10.77.0.41:80\n}\n";
        let own = "# site:s-ownown\nown.example {\n\timport ez2_whitelabel\n\treverse_proxy 10.77.0.42:80\n}\n";
        let new = caddy_block_upstream(&spec("site2", "a.example.test"), "10.77.0.12");
        let f = alloc::format!("{HEAD}\n{old}\n{own}\n{new}");
        let g = guard_blocks(&f, &[("s-ownown", "own.example")]).unwrap();
        assert_eq!(
            whats(&findings(&g, &[("s-ownown", "own.example")])),
            [],
            "reason: guarded_after"
        );
        assert!(
            g.contains("# site:site1\nsite1.example.test {\n\timport ez2_whitelabel\n\troute {\n\t\timport ez2_cf_only\n\t\theader {\n\t\t\t-Server\n\t\t}\n\t\treverse_proxy 10.77.0.41:80\n\t}\n}\n"),
            "reason: old_lines_kept_deeper {g}"
        );
        assert!(g.contains(own), "reason: own_live_untouched");
        assert!(g.contains(&new), "reason: guarded_untouched");
        assert_eq!(
            guard_blocks(&g, &[("s-ownown", "own.example")]).unwrap(),
            g,
            "reason: twice_same"
        );
        // the own site, once not live, is a platform-shaped block to guard
        assert_eq!(
            whats(&findings(&g, &[])),
            [("s-ownown", "block_not_guarded")],
            "reason: own_not_live_checked"
        );
    }

    /// 3e53b M1: a block marked with a live own site's code is left out only with the names
    /// the tables give it (the domain, or the domain and its `www.` name), never by the names
    /// it carries itself; a code the tables give twice is not left out.
    #[test]
    fn an_own_block_is_left_out_only_with_the_tables_names() {
        let own_block = |names: &str| {
            alloc::format!("# site:s-ownown\n{names} {{\n\timport ez2_whitelabel\n\treverse_proxy 10.77.0.42:80\n}}\n")
        };
        let own = [("s-ownown", "own.example")];
        for names in [
            "own.example",
            "own.example, www.own.example",
            "https://own.example:443",
            "https://own.example, www.own.example:443",
        ] {
            assert_eq!(
                whats(&findings(&file(&[own_block(names)]), &own)),
                [],
                "reason: own_names_match {names}"
            );
        }
        for names in [
            "own.example, a.example.test",
            "a.example.test",
            "www.own.example",
            "own.example, www.own.example, www.own.example",
            "own.example, shop.own.example",
            // f163c r3 N2: plain HTTP or another port is not the own site
            "http://own.example",
            "own.example:8443",
            "own.example, http://www.own.example",
            "https://own.example:8443",
        ] {
            assert_eq!(
                whats(&findings(&file(&[own_block(names)]), &own)),
                [("s-ownown", "own_names_differ")],
                "reason: own_names_differ {names}"
            );
        }
        assert_eq!(
            whats(&findings(
                &file(&[own_block("own.example")]),
                &[("s-ownown", "else.example")]
            )),
            [("s-ownown", "own_names_differ")],
            "reason: own_table_domain_differs"
        );
        assert_eq!(
            whats(&findings(
                &file(&[own_block("own.example")]),
                &[("s-ownown", "own.example"), ("s-ownown", "own.example")]
            )),
            [("s-ownown", "own_names_differ")],
            "reason: own_code_twice"
        );
        // guard_blocks guards a block whose names are not the table's, and leaves a matching one
        let f = file(&[own_block("own.example, a.example.test")]);
        let g = guard_blocks(&f, &own).unwrap();
        assert_eq!(whats(&findings(&g, &own)), [], "reason: own_differ_guarded");
        assert!(
            g.contains("own.example, a.example.test {\n\timport ez2_whitelabel\n\troute {\n\t\timport ez2_cf_only\n"),
            "reason: own_differ_wrapped {g}"
        );
        let f = file(&[own_block("own.example")]);
        assert_eq!(
            guard_blocks(&f, &own).unwrap(),
            f,
            "reason: own_match_untouched"
        );
        // the same own marker on two blocks: neither is left out, both named
        let twice = file(&[own_block("own.example"), own_block("own.example")]);
        assert_eq!(
            whats(&findings(&twice, &own)),
            [
                ("s-ownown", "own_marker_twice"),
                ("s-ownown", "own_marker_twice")
            ],
            "reason: own_marker_twice"
        );
        let g = guard_blocks(&twice, &own).unwrap();
        assert_eq!(whats(&findings(&g, &own)), [], "reason: own_twice_guarded");
        assert_eq!(
            g.matches("\t\timport ez2_cf_only\n").count(),
            2,
            "reason: own_twice_both_wrapped"
        );
        assert_eq!(
            own_hosts(&own),
            ["own.example", "www.own.example"],
            "reason: own_hosts_from_table"
        );
    }

    /// 3e53b L2: a `}` inside the route that closes it early puts what follows at the site
    /// level; the text check counts the braces, not only the indent.
    #[test]
    fn a_route_closed_early_is_not_guarded() {
        let a = caddy_block_upstream(&spec("site2", "a.example.test"), "10.77.0.12");
        let early = a.replace(
            "\t\timport ez2_cf_only\n",
            "\t\timport ez2_cf_only\n\t\t}\n\t\trespond \"hi\"\n\t\troute {\n",
        );
        assert_eq!(
            whats(&findings(&file(&[early]), &[])),
            [("site2", "block_not_guarded")],
            "reason: route_closed_early"
        );
        let open = a.replace(
            "\t\timport ez2_cf_only\n",
            "\t\timport ez2_cf_only\n\t\thandle {\n",
        );
        assert_eq!(
            whats(&findings(&file(&[open]), &[])),
            [("site2", "block_not_guarded")],
            "reason: route_left_open"
        );
        // a brace inside quotes is text
        let quoted = a.replace(
            "\t\timport ez2_cf_only\n",
            "\t\timport ez2_cf_only\n\t\theader X-A \"}\"\n",
        );
        assert_eq!(
            whats(&findings(&file(&[quoted]), &[])),
            [],
            "reason: quoted_brace"
        );
    }

    // ---- 乙: the health block, only the policy's readers (ebab8 13:14 乙, 13:24) ----

    const R5B: &str = "health.example.org {\n\timport ez2_whitelabel\n\tencode zstd gzip\n\t# a comment the entry had\n\thandle /.well-known/ez2-health-*.json {\n\t\troot * /srv/health\n\t\turi strip_prefix /.well-known\n\t\tfile_server\n\t}\n\trespond 404\n}\n";

    fn policy() -> HealthPolicy {
        health_policy(
            "# readers\nname health.example.org\nsource 203.0.113.7/32\nsource 198.51.100.9/32\n",
        )
        .unwrap()
    }

    /// The entry before the shield: the health block as it was (R5B) and one platform site.
    fn pre_entry() -> String {
        let old = "# site:site1\nsite1.example.test {\n\timport ez2_whitelabel\n\treverse_proxy 10.77.0.41:80\n}\n";
        alloc::format!("{HEAD}\n{R5B}\n{old}")
    }

    #[test]
    fn the_health_policy_takes_one_name_and_only_public_single_addresses() {
        let p = policy();
        assert_eq!(p.name, "health.example.org", "reason: policy_name");
        assert_eq!(
            p.sources,
            ["203.0.113.7/32", "198.51.100.9/32"],
            "reason: policy_sources"
        );
        let base = "name health.example.org\n";
        // one address inside Cloudflare's first range, from the list the code keeps
        let net = crate::cfonly::BUILTIN_V4[0].split('/').next().unwrap();
        let cf_one = alloc::format!("source {}.1/32\n", net.rsplit_once('.').unwrap().0);
        for (why, extra) in [
            ("no_source", ""),
            ("not_32", "source 203.0.113.0/24\n"),
            ("no_prefix", "source 203.0.113.7\n"),
            ("private_10", "source 10.1.2.3/32\n"),
            ("private_172", "source 172.20.0.5/32\n"),
            ("private_192", "source 192.168.1.5/32\n"),
            ("loopback", "source 127.0.0.1/32\n"),
            ("shared", "source 100.64.0.9/32\n"),
            ("link_local", "source 169.254.1.1/32\n"),
            ("zero", "source 0.0.0.0/32\n"),
            ("multicast", "source 224.0.0.1/32\n"), // ip-literal-ok: reserved multicast sample, refused
            ("cloudflare", cf_one.as_str()),
            ("leading_zero", "source 203.0.113.07/32\n"),
            ("twice", "source 203.0.113.7/32\nsource 203.0.113.7/32\n"),
            ("unknown_line", "source 203.0.113.7/32\nallow all\n"),
            (
                "two_names",
                "source 203.0.113.7/32\nname other.example.org\n",
            ),
            ("v6", "source 2001:db8::1/128\n"),
            ("source_space", "source 203.0.113.7/32 {\n"),
            ("source_brace", "source 203.0.113.7/32{\n"),
            ("source_tab", "source\t203.0.113.7/32\n"),
            (
                "name_space",
                "source 203.0.113.7/32\nname health.example.org x\n",
            ),
        ] {
            assert_eq!(
                health_policy(&alloc::format!("{base}{extra}")),
                None,
                "reason: policy_refused {why}"
            );
        }
        assert_eq!(
            health_policy("source 203.0.113.7/32\n"),
            None,
            "reason: policy_refused no_name"
        );
        for (why, name) in [
            ("brace", "health.example.org{"),
            ("brace_alone", "{"),
            ("upper", "Health.example.org"),
            ("underscore", "health_x.example.org"),
            ("one_label", "health"),
            ("trailing_dot", "health.example.org."),
        ] {
            assert_eq!(
                health_policy(&alloc::format!("name {name}\nsource 203.0.113.7/32\n")),
                None,
                "reason: policy_name_refused {why}"
            );
        }
        assert_eq!(
            health_policy("name *.example.org\nsource 203.0.113.7/32\n"),
            None,
            "reason: policy_refused wildcard_name"
        );
        let nine: String = (1..=9)
            .map(|i| alloc::format!("source 203.0.113.{i}/32\n"))
            .collect();
        assert_eq!(
            health_policy(&alloc::format!("{base}{nine}")),
            None,
            "reason: policy_refused too_many"
        );
    }

    #[test]
    fn an_import_of_anything_but_a_snippet_of_the_file_is_a_finding() {
        let g = with_guard(&alloc::format!(
            "{HEAD}\n{}",
            caddy_block_upstream(&spec("site2", "a.example.test"), "10.77.0.12")
        ))
        .unwrap();
        assert_eq!(
            whats(&findings(&g, &[])),
            [],
            "reason: import_snippets_clean"
        );
        for (from, to, why) in [
            (
                "\timport ez2_whitelabel\n",
                "\timport /etc/caddy/more.caddy\n",
                "file",
            ),
            ("\timport ez2_whitelabel\n", "\timport conf.d/*\n", "glob"),
            ("\timport ez2_whitelabel\n", "\timport\n", "bare"),
            (
                "\timport ez2_whitelabel\n",
                "\timport ez2_whitelabel2\n",
                "undefined",
            ),
            (
                "\timport ez2_whitelabel\n",
                "\t\timport\text.caddy\n",
                "tab",
            ),
        ] {
            assert!(g.contains(from), "reason: import_fixture_has {why}");
            let bad = g.replacen(from, to, 1);
            assert!(
                whats(&findings(&bad, &[])).contains(&("caddyfile", "import_outside_file")),
                "reason: import_outside_found {why}"
            );
        }
        // (c2f0b / f163c L1) the snippet defined another way still counts as the file's own
        for (def, why) in [
            ("(ez2_whitelabel){\n", "no_blank"),
            ("\t(ez2_whitelabel)   {\n", "indent_blanks"),
            ("(ez2_whitelabel) { # white label\n", "comment"),
        ] {
            let loose = g.replacen("(ez2_whitelabel) {\n", def, 1);
            assert_ne!(loose, g, "reason: import_def_fixture {why}");
            assert!(
                !whats(&findings(&loose, &[])).contains(&("caddyfile", "import_outside_file")),
                "reason: import_def_loose {why}"
            );
        }
        let quoted = g.replacen(
            "\timport ez2_whitelabel\n",
            "\timport \"ez2_whitelabel\"\n",
            1,
        );
        assert!(
            !whats(&findings(&quoted, &[])).contains(&("caddyfile", "import_outside_file")),
            "reason: import_quoted_snippet"
        );
        // a word that only begins with import is not an import
        let other = g.replacen(
            "\timport ez2_whitelabel\n",
            "\timport ez2_whitelabel\n\timports none\n",
            1,
        );
        assert!(
            !whats(&findings(&other, &[])).contains(&("caddyfile", "import_outside_file")),
            "reason: import_word_only"
        );
    }

    #[test]
    fn the_health_log_is_made_caddys_before_a_root_validate_and_only_when_kept() {
        let p = policy();
        let g = guard_blocks_with(&pre_entry(), &[], Some(&p)).unwrap();
        assert!(
            HEALTH_LOG[1].contains(HEALTH_LOG_FILE),
            "reason: health_log_file_is_the_output"
        );
        let prep = health_log_prepare(&g).expect("reason: prep_with_log");
        assert_eq!(
            prep,
            "f=/var/log/caddy/ez2-health.log; u=$(id -u caddy) && g=$(id -g caddy) || { echo \"no caddy account in the entry; nothing was changed\" >&2; exit 1; }; if [ ! -e \"$f\" ] && [ ! -L \"$f\" ]; then runuser -u caddy -- sh -c 'umask 037; : >> \"$1\"' sh \"$f\" || exit 1; fi; if [ -L \"$f\" ] || [ ! -f \"$f\" ] || [ \"$(stat -c '%u:%g %a %h' -- \"$f\")\" != \"$u:$g 640 1\" ]; then echo \"health log $f is not a plain file of $u:$g, 0640, one link; nothing was changed\" >&2; exit 1; fi",
            "reason: prep_shape"
        );
        // root makes, chowns, chmods nothing in Caddy's folder (3e53b / c2f0b M1)
        for root_write in ["install ", "chown", "chmod", "touch", "> \"$f\"", "rm "] {
            assert!(
                !prep.contains(root_write),
                "reason: root_writes_nothing {root_write}"
            );
        }
        let old = g.replacen(&(HEALTH_LOG.join("\n") + "\n"), "", 1);
        assert_eq!(
            health_log_prepare(&old),
            None,
            "reason: no_log_nothing_touched"
        );
        assert_eq!(
            health_log_prepare(&pre_entry()),
            None,
            "reason: pre_entry_untouched"
        );
    }

    #[test]
    fn the_health_block_keeps_one_access_log_of_one_shape_and_no_other_log_is_let_in() {
        let p = policy();
        let g = guard_blocks_with(&pre_entry(), &[], Some(&p)).unwrap();
        let log = HEALTH_LOG.join("\n") + "\n";
        assert!(g.contains(&log), "reason: health_log_written");
        // the shape guarded before 12-02 21:23 (no log) still holds
        let old = g.replacen(&log, "", 1);
        assert_eq!(
            whats(&findings_with(&old, &[], Some(&p))),
            [],
            "reason: health_without_log_clean"
        );
        assert_eq!(
            guard_blocks_with(&old, &[], Some(&p)).unwrap(),
            old,
            "reason: health_without_log_left"
        );
        for (from, to, why) in [
            ("\t\tformat json\n", "\t\tformat json\n\t\tlevel DEBUG\n", "log_line_more"),
            ("\t\tformat json\n", "", "log_line_less"),
            ("\t\tformat json\n", "\t\tformat console\n", "log_format_other"),
            ("/var/log/caddy/ez2-health.log", "/tmp/ez2-health.log", "log_path_other"),
            (
                "\t\toutput file /var/log/caddy/ez2-health.log {\n\t\t\troll_size 1MiB\n\t\t\troll_keep 3\n\t\t\tmode 0640\n\t\t}\n",
                "\t\toutput discard\n",
                "log_output_discard",
            ),
            ("\t\toutput file", "\t\toutput net", "log_output_net"),
            ("roll_size 1MiB", "roll_size 1GiB", "log_roll_size"),
            ("roll_keep 3", "roll_keep 300", "log_roll_keep"),
            ("mode 0640", "mode 0666", "log_mode"),
            ("\tlog {\n", "\tlog_skip\n\tlog {\n", "log_skip"),
            ("\tlog {\n", "\tlog {\n\t}\n\tlog {\n", "log_twice"),
        ] {
            assert_eq!(g.matches(from).count(), 1, "reason: anchor {why}");
            let bad = g.replacen(from, to, 1);
            assert!(
                whats(&findings_with(&bad, &[], Some(&p)))
                    .contains(&("health.example.org", "keep_not_accepted")),
                "reason: {why} refused"
            );
        }
        // a log anywhere else: in the white-label snippet every site imports, the global
        // options, another site's block; with the health log kept or without it
        let wl = "(ez2_whitelabel) {\n";
        let sites = "# site:site1\nsite1.example.test {\n";
        assert_eq!(g.matches(wl).count(), 1, "reason: anchor whitelabel");
        assert_eq!(g.matches(sites).count(), 1, "reason: anchor site1");
        assert!(g.starts_with("{\n"), "reason: anchor global");
        for base in [&g, &old] {
            for (from, to, why) in [
                (wl, "(ez2_whitelabel) {\n\tlog\n", "log_in_whitelabel"),
                (
                    wl,
                    "(ez2_whitelabel) {\n\tlog {\n\t\toutput file /var/log/caddy/ez2-health.log\n\t}\n",
                    "log_block_in_whitelabel",
                ),
                ("{\n", "{\n\tlog default {\n\t\toutput stdout\n\t}\n", "log_in_global"),
                (sites, "# site:site1\nsite1.example.test {\n\tlog\n", "log_in_site"),
            ] {
                let bad = base.replacen(from, to, 1);
                assert!(
                    whats(&findings_with(&bad, &[], Some(&p)))
                        .contains(&("caddyfile", "log_outside_health")),
                    "reason: {why} refused"
                );
            }
        }
        // the health log does not make a log elsewhere count: no policy, no health log
        assert!(
            whats(&findings(&g, &[])).contains(&("caddyfile", "log_outside_health")),
            "reason: health_log_needs_the_policy"
        );
    }

    #[test]
    fn the_health_block_is_guarded_by_its_readers_and_nothing_else_is_let_out() {
        let p = policy();
        let g = guard_blocks_with(&pre_entry(), &[], Some(&p)).unwrap();
        assert_eq!(
            whats(&findings_with(&g, &[], Some(&p))),
            [],
            "reason: health_guarded_clean {g}"
        );
        assert!(
            g.contains("# ez2:keep health\nhealth.example.org {\n\timport ez2_whitelabel\n\tlog {\n\t\toutput file /var/log/caddy/ez2-health.log {\n\t\t\troll_size 1MiB\n\t\t\troll_keep 3\n\t\t\tmode 0640\n\t\t}\n\t\tformat json\n\t}\n\troute {\n\t\timport ez2_health_src\n\t\tencode zstd gzip\n\t\thandle /.well-known/ez2-health-*.json {\n\t\t\troot * /srv/health\n\t\t\turi strip_prefix /.well-known\n\t\t\tfile_server\n\t\t}\n\t\trespond 404\n\t}\n}\n"),
            "reason: health_block_shape {g}"
        );
        assert_eq!(g.matches("\tlog {").count(), 1, "reason: health_log_once");
        assert_eq!(
            g.matches("(ez2_health_src) {\n\t@not_src not remote_ip 203.0.113.7/32 198.51.100.9/32\n\tabort @not_src\n}\n").count(),
            1,
            "reason: health_snippet_once"
        );
        assert!(
            g.find("(ez2_health_src)") > g.find("(ez2_cf_only)")
                && g.find("(ez2_health_src)") < g.find("health.example.org {"),
            "reason: health_snippet_before_the_block"
        );
        assert_eq!(
            guard_blocks_with(&g, &[], Some(&p)).unwrap(),
            g,
            "reason: health_guard_twice_same"
        );
        // no policy (none, or one that could not be read): nothing is the exception
        assert_eq!(
            guard_blocks(&pre_entry(), &[])
                .map(|x| whats(&findings(&x, &[]))
                    .contains(&("health.example.org", "unmarked_site"))),
            Some(true),
            "reason: no_policy_health_unmarked"
        );
        let f = findings(&g, &[]);
        let w = whats(&f);
        assert!(
            w.contains(&("ez2_health_src", "health_without_policy"))
                && w.contains(&("health.example.org", "keep_not_accepted")),
            "reason: no_policy_keep_refused {w:?}"
        );
    }

    /// 3e53b 12:53 四: each way out of the exception is refused.
    #[test]
    fn the_keep_marker_never_vouches_for_itself() {
        let p = policy();
        let g = guard_blocks_with(&pre_entry(), &[], Some(&p)).unwrap();
        let refused = |text: &str, pol: &HealthPolicy| findings_with(text, &[], Some(pol));
        let has =
            |f: &[Finding], at: &str, what: &str| f.iter().any(|x| x.at == at && x.what == what);
        // a name the policy does not give
        let other = HealthPolicy {
            name: "other.example.org".to_owned(),
            ..p.clone()
        };
        assert!(
            has(
                &refused(&g, &other),
                "health.example.org",
                "keep_not_accepted"
            ),
            "reason: keep_other_name"
        );
        let n = guard_blocks_with(&pre_entry(), &[], Some(&other)).unwrap();
        assert!(
            !n.contains(KEEP_MARKER)
                && whats(&findings_with(&n, &[], Some(&other)))
                    .contains(&("health.example.org", "unmarked_site")),
            "reason: keep_not_made_for_other_name"
        );
        // the marker twice
        let twice = g.replace(
            "# site:site1\n",
            "# ez2:keep health\nother.example.org {\n\trespond 200\n}\n\n# site:site1\n",
        );
        let w = refused(&twice, &p);
        assert!(
            has(&w, "health", "keep_marker_twice")
                && has(&w, "health.example.org", "keep_not_accepted")
                && has(&w, "other.example.org", "keep_not_accepted"),
            "reason: keep_twice {w:?}"
        );
        // the path made wider, a listing, one more handler, a line taken out
        for (why, from, to) in [
            (
                "wildcard_path",
                "handle /.well-known/ez2-health-*.json {",
                "handle /* {",
            ),
            (
                "browse",
                "\t\t\tfile_server\n",
                "\t\t\tfile_server browse\n",
            ),
            (
                "proxy",
                "\t\trespond 404\n",
                "\t\treverse_proxy 10.77.0.9:80\n\t\trespond 404\n",
            ),
            ("root", "root * /srv/health", "root * /"),
            ("no_404", "\t\trespond 404\n", ""),
        ] {
            let bad = g.replace(from, to);
            assert_ne!(bad, g, "the mutation applies {why}");
            assert!(
                has(
                    &refused(&bad, &p),
                    "health.example.org",
                    "keep_not_accepted"
                ),
                "reason: keep_shape {why}"
            );
            // and the apply never makes such a block the exception
            let pre =
                pre_entry().replace(from.trim_start_matches('\t'), to.trim_start_matches('\t'));
            assert_ne!(
                pre,
                pre_entry(),
                "the mutation applies to the old shape {why}"
            );
            let made = guard_blocks_with(&pre, &[], Some(&p)).unwrap();
            assert!(
                !made.contains(KEEP_MARKER),
                "reason: keep_not_made_for_shape {why}"
            );
        }
        // other readers in the snippet than the policy's
        let more = HealthPolicy {
            sources: alloc::vec!["203.0.113.7/32".to_owned()],
            ..p.clone()
        };
        assert!(
            has(
                &refused(&g, &more),
                "ez2_health_src",
                "health_snippet_differs"
            ),
            "reason: health_snippet_other_readers"
        );
    }

    const REACH: &str = "http://own.example, http://www.own.example {\n\thandle /.well-known/ez2-reach/0123 {\n\t\trespond \"0123\" 200\n\t}\n\thandle {\n\t\tabort\n\t}\n}\n";

    /// ebab8 10:47 / 10:48: the one-time block goes in front of the catch-all, marked; while
    /// it is there the check names it.
    #[test]
    fn a_reach_block_is_named_while_it_is_there() {
        let a = caddy_block_upstream(&spec("site2", "a.example.test"), "10.77.0.12");
        let f = file(&[a]);
        let with = with_reach(&f, "s-ownown", REACH).expect("with_reach");
        assert!(
            with.ends_with(&alloc::format!(
                "\n\n{REACH_MARK}s-ownown\n{REACH}\n{CATCHALL_BLOCK}"
            )),
            "reason: reach_before_catchall"
        );
        assert_eq!(reach_left(&with), ["s-ownown"], "reason: reach_listed");
        assert_eq!(
            whats(&findings(&with, &[])),
            [("s-ownown", "reach_left")],
            "reason: reach_named"
        );
        assert_eq!(reach_left(&f), [] as [&str; 0], "reason: none_left");
        // one left behind: never a second on top; a bad code or block is refused
        assert_eq!(
            with_reach(&with, "s-other", REACH),
            None,
            "reason: reach_twice"
        );
        assert_eq!(with_reach(&f, "s own", REACH), None, "reason: reach_code");
        assert_eq!(
            with_reach(&f, "s-ownown", &alloc::format!("{REACH}{REACH}")),
            None,
            "reason: reach_one_block"
        );
        let no_catchall = f.replace(CATCHALL_BLOCK, "");
        assert_eq!(
            with_reach(&no_catchall, "s-ownown", REACH),
            None,
            "reason: reach_needs_catchall"
        );
        // the guard leaves it as it is (it is not a platform block) and still names it
        let g = guard_blocks(&with, &[]).expect("guard_blocks");
        assert!(g.contains(REACH), "reason: reach_not_wrapped");
        assert_eq!(
            whats(&findings(&g, &[])),
            [("s-ownown", "reach_left")],
            "reason: reach_named_after_guard"
        );
    }
}
