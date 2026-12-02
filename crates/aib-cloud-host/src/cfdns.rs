// SPDX-License-Identifier: Apache-2.0
//! The DNS step of opening a site (B5, [`aib_cloud::sitecreate::CreateStep::Dns`]): find
//! the customer's zone at Cloudflare, read what is under the site's names, add the
//! proxied records carrying the site's mark, and read them back. Every judgement is
//! [`aib_cloud::sitedns`]'s; this file asks and writes down.
//!
//! * **The key.** [`CLOUDFLARE_ENV`] (root only), the same file and names as the
//!   hand-run DNS tools: `CF_AUTH_EMAIL`, `CF_GLOBAL_KEY`, and `CF_ORIGIN_IPV4`, the
//!   host's own address the records point at. Optional `CF_ENTRY_NAME` (E6 S5): when it is
//!   set together with `CF_ENTRY_ACCOUNT` (the account the entry name is in), a zone in
//!   that same account gets CNAMEs to that one name instead of A records, and an add is
//!   checked against exactly that name ([`aib_cloud::sitedns::allowed_with`]). A zone in
//!   another account would get error 1014 from Cloudflare (PLAN-e6 question 15), a name
//!   with a record that is not the site's would be refused: those get A records, and the
//!   opening record says why (`dns.entry_skipped`). Without both settings: A records.
//!   The key is handed to `curl` on its standard
//!   input (`curl -K -`): it is never in an argument list, never printed, never in the
//!   ledger, the record or an error.
//! * **Only the allowed calls.** Every call is written out and checked by
//!   [`aib_cloud::sitedns::allowed`] before it is made; one that is not on the list is
//!   refused here and nothing leaves the host.
//! * **One ledger line per call** ([`CF_LEDGER`]): when, which site, the method and path,
//!   Cloudflare's status — or `refused`. A ledger that cannot be opened stops the call.
//! * **Journal.** Before the first add the opening record says which names are being
//!   added (`dns.adding`); after the read-back it says done (`dns.done`). A step stopped in
//!   between is carried on safely: the records carry the site's mark, so asking again
//!   finds them and adds nothing twice.
//! * **Whose zone.** The opening record's `tenant_id`; that customer's roster under
//!   [`ROSTERS`] and its `cloudflare_accounts`. No customer, no roster or no accounts is
//!   "cannot tell" ([`aib_cloud::sitedns::OWNER_UNKNOWN`]).

use std::fs;
use std::io::Write;
use std::path::Path;
use std::time::Duration;

use aib_cloud::site::{record_tenant, SiteSpec};
use aib_cloud::sitedns::{self, CfCall, DnsPlan, Zone};
use serde_json::{json, Value};

use crate::sitecreatecmd::{HostPaths, Runner};

/// The Cloudflare key of this host and the address the records point at.
pub const CLOUDFLARE_ENV: &str = "/etc/ez2-cloud/cloudflare.env";
/// The customers' rosters, one `<tenant_id>.json` each.
pub const ROSTERS: &str = "/etc/ez2-cloud/rosters";
/// One line per Cloudflare call.
pub const CF_LEDGER: &str = "/var/log/ez2-cloud/cloudflare.jsonl";
/// Where the calls go.
const API: &str = "https://api.cloudflare.com/client/v4";
/// A records listing longer than this many pages is not read (2000 records).
const MAX_PAGES: u32 = 40;
/// Right after an add the listing's count and its pages can disagree for a moment.
const LISTING_TRIES: u32 = 3;
const LISTING_WAIT: Duration = Duration::from_secs(1);
/// The key is missing from the host or is not a key.
pub const KEY_UNSET: &str = "cloudflare_key_unset";
/// The setting naming the one entry name the records point at as CNAMEs (E6 S5).
pub const ENTRY_KEY: &str = "CF_ENTRY_NAME";
/// The setting naming the Cloudflare account the entry name is in: a zone gets the CNAME
/// only when it is in this same account (c477a S5 L1, error 1014). Not set: no CNAME.
pub const ENTRY_ACCOUNT_KEY: &str = "CF_ENTRY_ACCOUNT";

/// The key. Not `Debug`, not `Display`: it is only ever written into curl's input.
pub struct Creds {
    how: How,
}

/// Which key the calls carry.
enum How {
    /// the host's key, for every zone it can see ([`CLOUDFLARE_ENV`])
    Global { email: String, key: String },
    /// one zone's own token ([`ZONE_TOKENS`]); `zone` is its file's name without `.env`
    Token { value: String, zone: String },
}

/// The folder of one-zone tokens, beside [`CLOUDFLARE_ENV`] (DESIGN-cf-zone-token-6770f-1129,
/// 3e53b pre-read): `<zone>.env` there holds `CF_API_TOKEN`, a token for that one zone, and a
/// site whose name ends in `.<zone>` (or is it) makes every call with it instead of the
/// host's key. **The file's name is what it may be used for**: `b.example.env` is used by
/// `a.b.example` too. Whether the customer may touch the zone's account is still the
/// roster's to say. The host's own settings (`CF_ORIGIN_IPV4`, the entry name) stay in
/// [`CLOUDFLARE_ENV`], and a `CF_API_TOKEN` written there is not read.
pub const ZONE_TOKENS: &str = "cloudflare.d";
/// A zone's token file, or its folder, is not root's own plain file of mode 600: the site's
/// calls are not made, and never with the host's key instead.
pub const TOKEN_FILE_REFUSED: &str = "cloudflare_token_file_refused";
/// A token file longer than this is not read.
const TOKEN_FILE_MAX: u64 = 4096;

/// `KEY=value` from an env file, `export ` and quotes taken off; empty is absent.
fn env_get(text: &str, key: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .map(|l| l.strip_prefix("export ").unwrap_or(l).trim_start())
        .filter_map(|l| l.strip_prefix(key)?.strip_prefix('='))
        .map(|v| v.trim().trim_matches(|c| c == '"' || c == '\'').to_owned())
        .find(|v| !v.is_empty())
}

/// Safe inside a quoted curl configuration value: nothing that ends the value or the line.
fn plain(v: &str) -> bool {
    !v.is_empty()
        && v.len() <= 254
        && v.bytes()
            .all(|c| c.is_ascii_graphic() && c != b'"' && c != b'\\')
}

/// The key and the origin from [`CLOUDFLARE_ENV`]'s text. What is wrong is said by name,
/// never by value.
pub fn creds_from(text: &str) -> Result<(Creds, Option<String>), String> {
    let email = env_get(text, "CF_AUTH_EMAIL")
        .filter(|e| plain(e) && e.contains('@'))
        .ok_or_else(|| format!("{KEY_UNSET}: CF_AUTH_EMAIL is not set or not an address"))?;
    let key = env_get(text, "CF_GLOBAL_KEY")
        .filter(|k| (32..=64).contains(&k.len()) && k.bytes().all(|c| c.is_ascii_alphanumeric()))
        .ok_or_else(|| format!("{KEY_UNSET}: CF_GLOBAL_KEY is not set or not a key"))?;
    Ok((
        Creds {
            how: How::Global { email, key },
        },
        env_get(text, "CF_ORIGIN_IPV4"),
    ))
}

/// The zone names a site's token file may carry, longest first: `host` itself and every
/// ending of it of at least two labels. A name that is not lower-case letters, digits, `.`
/// and `-` has none (the name becomes a file name).
fn zone_names(host: &str) -> Vec<&str> {
    let plain = !host.is_empty()
        && host.len() <= 253
        && !host.contains("..")
        && host
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'.' || c == b'-');
    let mut out = Vec::new();
    if !plain {
        return out;
    }
    let mut rest = host;
    loop {
        if rest.contains('.') && !rest.starts_with(['.', '-']) && !rest.ends_with('.') {
            out.push(rest);
        }
        match rest.split_once('.') {
            Some((_, tail)) => rest = tail,
            None => break,
        }
    }
    out
}

#[cfg(test)]
thread_local! {
    /// Tests only: the user [`me`] answers on this thread.
    static TEST_ME: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) };
}

/// The effective user (the owner of `/proc/self`; Linux, like the rest of the host side).
fn me() -> Option<u32> {
    use std::os::unix::fs::MetadataExt;
    #[cfg(test)]
    if let Some(u) = TEST_ME.with(std::cell::Cell::get) {
        return Some(u);
    }
    fs::metadata("/proc/self").ok().map(|m| m.uid())
}

/// Is a file's owner this user?
fn mine(owner: u32, me: u32) -> bool {
    owner == me
}

/// `host`'s zone token from the folder `dir`, when a file there is named after one of
/// [`zone_names`]: `Ok(None)` when there is no folder or no such file. Once the folder is
/// there nothing is passed over in silence: a folder or a file that is not `me`'s own, a
/// folder others may write, a file that is a link, not a plain file or not mode 600, or one
/// without a token is an error, and the caller makes no call (never the host's key instead).
/// The file is judged on the handle it is read from.
fn zone_token(dir: &Path, host: &str, me: Option<u32>) -> Result<Option<Creds>, String> {
    use std::io::Read;
    use std::os::unix::fs::MetadataExt;
    let refused = |what: &str, why: &str| format!("{TOKEN_FILE_REFUSED}: {what}: {why}");
    let folder = match fs::symlink_metadata(dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(refused(ZONE_TOKENS, &e.kind().to_string())),
        Ok(m) => m,
    };
    let me = me.ok_or_else(|| refused(ZONE_TOKENS, "this user could not be told"))?;
    if !folder.is_dir() {
        return Err(refused(ZONE_TOKENS, "not a folder"));
    }
    if !mine(folder.uid(), me) || folder.mode() & 0o022 != 0 {
        return Err(refused(
            ZONE_TOKENS,
            "another user's, or others may write it",
        ));
    }
    for zone in zone_names(host) {
        let name = format!("{zone}.env");
        let path = dir.join(&name);
        let seen = match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(refused(&name, &e.kind().to_string())),
            Ok(m) => m,
        };
        if !seen.is_file() {
            return Err(refused(&name, "not a plain file"));
        }
        let mut file = fs::File::open(&path).map_err(|e| refused(&name, &e.kind().to_string()))?;
        let held = file
            .metadata()
            .map_err(|e| refused(&name, &e.kind().to_string()))?;
        if !held.is_file() || held.dev() != seen.dev() || held.ino() != seen.ino() {
            return Err(refused(&name, "changed while it was opened"));
        }
        if held.mode() & 0o7777 != 0o600 {
            return Err(refused(&name, "not mode 600"));
        }
        if !mine(held.uid(), me) {
            return Err(refused(&name, "another user's"));
        }
        if held.len() > TOKEN_FILE_MAX {
            return Err(refused(&name, "too long"));
        }
        let mut text = String::new();
        file.read_to_string(&mut text)
            .map_err(|e| refused(&name, &e.kind().to_string()))?;
        let value = env_get(&text, "CF_API_TOKEN")
            .filter(|t| {
                (40..=128).contains(&t.len())
                    && t.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
            })
            .ok_or_else(|| {
                format!("{KEY_UNSET}: CF_API_TOKEN is not set or not a token in {name}")
            })?;
        return Ok(Some(Creds {
            how: How::Token {
                value,
                zone: zone.to_owned(),
            },
        }));
    }
    Ok(None)
}

/// The key `host`'s calls carry, and the host's own address: `host`'s zone token when its
/// file is in [`ZONE_TOKENS`] beside `env_file`, else the host's key from `text`
/// (`env_file`'s text). A token file that is refused is an error, not a reason to use the
/// host's key.
pub fn creds_for(
    env_file: &Path,
    host: &str,
    text: &str,
) -> Result<(Creds, Option<String>), String> {
    match zone_token(&env_file.with_file_name(ZONE_TOKENS), host, me())? {
        Some(token) => Ok((token, env_get(text, "CF_ORIGIN_IPV4"))),
        None => creds_from(text),
    }
}

/// curl's configuration for one call, fed on its standard input.
fn curl_config(creds: &Creds, call: &CfCall, body: Option<&str>) -> String {
    let auth = match &creds.how {
        How::Global { email, key } => {
            format!("header = \"X-Auth-Email: {email}\"\nheader = \"X-Auth-Key: {key}\"\n")
        }
        How::Token { value, .. } => format!("header = \"Authorization: Bearer {value}\"\n"),
    };
    let mut c = format!(
        "silent\nproto = \"=https\"\nmax-time = 30\nrequest = \"{}\"\nurl = \"{API}{}\"\n{auth}header = \"Content-Type: application/json\"\nwrite-out = \"\\n%{{http_code}}\"\n",
        call.method(),
        call.path(),
    );
    if let Some(b) = body {
        c.push_str(&format!(
            "data = \"{}\"\n",
            b.replace('\\', "\\\\").replace('"', "\\\"")
        ));
    }
    c
}

/// The argument list: nothing but the program and "read the rest from standard input".
pub fn curl_argv() -> Vec<String> {
    // ebab8 06:19: the full path (HostRunner gives it an empty environment), no curlrc,
    // https only, no proxy; the rest still only from standard input
    [
        crate::dns_check::CURL,
        "--proto",
        "=https",
        "--noproxy",
        "*",
        "-K",
        "-",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect()
}

/// Cloudflare through a runner, for one site.
pub struct Cf<'a, R: Runner> {
    runner: &'a mut R,
    creds: Creds,
    ledger: &'a Path,
    site: &'a str,
    /// The host's entry name, when set: an add may then be a CNAME to it.
    entry: Option<String>,
}

impl<'a, R: Runner> Cf<'a, R> {
    pub fn new(runner: &'a mut R, creds: Creds, ledger: &'a Path, site: &'a str) -> Self {
        Cf {
            runner,
            creds,
            ledger,
            site,
            entry: None,
        }
    }

    /// The host's entry name (E6 S5): the one name a CNAME add may point at.
    pub fn with_entry(mut self, entry: Option<String>) -> Self {
        self.entry = entry;
        self
    }

    fn ledger_line(
        &self,
        file: &mut fs::File,
        call: &CfCall,
        outcome: Value,
    ) -> Result<(), String> {
        let mut line = json!({
            "at": crate::probe::unix_now(),
            "site": self.site,
            "method": call.method(),
            "path": call.path(),
            "outcome": outcome,
        });
        // a zone token's calls say so, and which file's it was: never its value or a path
        if let How::Token { zone, .. } = &self.creds.how {
            line["by"] = json!("zone_token");
            line["zone_file"] = json!(zone);
        }
        writeln!(file, "{line}")
            .and_then(|()| file.sync_data())
            .map_err(|e| format!("{}: {e}", self.ledger.display()))
    }

    /// Make one call: Cloudflare's HTTP status (0 when none came) and its answer
    /// (`null` when it was not JSON). A call not on the list, a ledger that cannot be
    /// written or a runner that cannot run curl is an error and is not made.
    pub fn call(&mut self, call: &CfCall, body: Option<&str>) -> Result<(u16, Value), String> {
        if let Some(dir) = self.ledger.parent() {
            fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let mut file = open_ledger(self.ledger)?;
        if !sitedns::allowed_with(call.method(), &call.path(), body, self.entry.as_deref()) {
            self.ledger_line(&mut file, call, json!("refused"))?;
            return Err(format!(
                "{}: {} {} is not one of the allowed calls",
                sitedns::CALL_NOT_ALLOWED,
                call.method(),
                call.path()
            ));
        }
        let config = curl_config(&self.creds, call, body);
        let out = self.runner.run_input(&curl_argv(), config.as_bytes());
        let (http, answer) = match &out {
            Ok(text) => {
                let (payload, code) = text.rsplit_once('\n').unwrap_or(("", text));
                (
                    code.trim().parse::<u16>().unwrap_or(0),
                    serde_json::from_str(payload).unwrap_or(Value::Null),
                )
            }
            Err(_) => (0, Value::Null),
        };
        self.ledger_line(&mut file, call, json!(http))?;
        match out {
            Ok(_) => Ok((http, answer)),
            Err(e) => Err(format!("{}: curl: {e}", sitedns::UNREADABLE)),
        }
    }
}

fn open_ledger(path: &Path) -> Result<fs::File, String> {
    use std::os::unix::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .append(true)
        .create(true)
        .mode(0o600)
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn success(answer: &Value) -> bool {
    answer.get("success") == Some(&Value::Bool(true))
}

/// The customer's Cloudflare accounts, from the opening record's customer and their roster.
pub(crate) fn customer_accounts(paths: &HostPaths, record: &Value) -> Result<Vec<String>, String> {
    let unknown = |why: String| format!("{}: {why}", sitedns::OWNER_UNKNOWN);
    let tenant = record_tenant(record)
        .ok_or_else(|| unknown("the opening record names no customer".to_owned()))?;
    let file = paths.rosters.join(format!("{tenant}.json"));
    let text = fs::read_to_string(&file)
        .map_err(|e| unknown(format!("{}: {}", file.display(), e.kind())))?;
    let records = paths
        .records
        .to_str()
        .ok_or_else(|| unknown("the records directory is not text".to_owned()))?;
    let codes = crate::rostercmd::site_codes(records).map_err(unknown)?;
    let codes: Vec<&str> = codes.iter().map(String::as_str).collect();
    let roster = aib_cloud::roster::parse(&text, &codes)
        .map_err(|b| unknown(format!("{}: {}", file.display(), b.as_str())))?;
    if roster.tenant_id != tenant {
        return Err(unknown(format!(
            "{} is not {tenant}'s roster",
            file.display()
        )));
    }
    roster
        .cloudflare_accounts
        .ok_or_else(|| unknown(format!("{} names no Cloudflare account", file.display())))
}

/// What the ledger names a call of [`find_owner`] by: there is no site code yet.
pub const OWNER_LEDGER_SITE: &str = "owner-find";

/// The customer's roster, `None` when there is no file for them.
fn tenant_roster(
    paths: &HostPaths,
    tenant: &str,
) -> Result<Option<aib_cloud::roster::Roster>, String> {
    let file = paths.rosters.join(format!("{tenant}.json"));
    let text = match fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(format!(
                "{}: {}: {}",
                sitedns::OWNER_UNKNOWN,
                file.display(),
                e.kind()
            ))
        }
    };
    let records = paths.records.to_str().ok_or_else(|| {
        format!(
            "{}: the records directory is not text",
            sitedns::OWNER_UNKNOWN
        )
    })?;
    let codes = crate::rostercmd::site_codes(records)
        .map_err(|e| format!("{}: {e}", sitedns::OWNER_UNKNOWN))?;
    let codes: Vec<&str> = codes.iter().map(String::as_str).collect();
    let roster = aib_cloud::roster::parse(&text, &codes).map_err(|b| {
        format!(
            "{}: {}: {}",
            sitedns::OWNER_UNKNOWN,
            file.display(),
            b.as_str()
        )
    })?;
    if tenant != roster.tenant_id {
        return Err(format!(
            "{}: {} is not {tenant}'s roster",
            sitedns::OWNER_UNKNOWN,
            file.display()
        ));
    }
    Ok(Some(roster))
}

/// Whether the host itself must find the account of `tenant`'s first site
/// (DESIGN-roster-in-first-site-6770f-1129 1, 5): only when they have no roster, or one
/// that names no Cloudflare account. A roster that names accounts is never added to here.
pub(crate) fn owner_needed(paths: &HostPaths, tenant: &str) -> Result<bool, String> {
    Ok(tenant_roster(paths, tenant)?.is_none_or(|r| r.cloudflare_accounts.is_none()))
}

/// The Cloudflare accounts every other customer's roster names. A roster that cannot be
/// read makes the answer unknown: an account may be another customer's.
pub(crate) fn others_accounts(paths: &HostPaths, tenant: &str) -> Result<Vec<String>, String> {
    let unknown = |why: String| format!("{}: {why}", sitedns::OWNER_UNKNOWN);
    let dir = fs::read_dir(&paths.rosters)
        .map_err(|e| unknown(format!("{}: {}", paths.rosters.display(), e.kind())));
    let dir = match dir {
        Ok(d) => d,
        Err(_) if !paths.rosters.exists() => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut out = Vec::new();
    for entry in dir {
        let name = entry
            .map_err(|e| unknown(e.kind().to_string()))?
            .file_name();
        let name = name
            .to_str()
            .ok_or_else(|| unknown("a roster's name is not text".to_owned()))?;
        let Some(other) = name.strip_suffix(".json") else {
            continue;
        };
        if other == tenant || other.starts_with('.') {
            continue;
        }
        let roster =
            tenant_roster(paths, other)?.ok_or_else(|| unknown(format!("{name} went away")))?;
        out.extend(roster.cloudflare_accounts.unwrap_or_default());
    }
    out.sort();
    out.dedup();
    Ok(out)
}

/// The name servers the public DNS names for `name`, asked by this host (`dig`, else
/// `host`); `None` when neither answered.
fn public_servers(runner: &mut impl Runner, name: &str) -> Option<Vec<String>> {
    let tidy = |l: &str| l.trim().trim_end_matches('.').to_ascii_lowercase();
    if let Ok(out) = runner.run(&["dig", "+short", "NS", name].map(str::to_owned)) {
        let v: Vec<String> = out.lines().map(tidy).filter(|l| !l.is_empty()).collect();
        if !v.is_empty() {
            return Some(v);
        }
    }
    let out = runner
        .run(&["host", "-t", "NS", name].map(str::to_owned))
        .ok()?;
    let v: Vec<String> = out
        .lines()
        .filter_map(|l| l.split(" name server ").nth(1))
        .map(tidy)
        .filter(|l| !l.is_empty())
        .collect();
    (!v.is_empty()).then_some(v)
}

/// The zone and account of `tenant`'s first site of `domain`, found by this host from the
/// name alone ([`sitedns::pick_owner`]); what the plan and the opening record keep. Every
/// question is a read; nothing here can be told an account.
pub(crate) fn find_owner<R: Runner>(
    runner: &mut R,
    paths: &HostPaths,
    domain: &str,
    tenant: &str,
) -> Result<Value, String> {
    let text = fs::read_to_string(&paths.cloudflare)
        .map_err(|e| format!("{KEY_UNSET}: {}: {}", paths.cloudflare.display(), e.kind()))?;
    let (creds, _) = creds_for(&paths.cloudflare, domain, &text)?;
    let mut others = others_accounts(paths, tenant)?;
    // the platform's own account is never a customer's: a name under the entry's zone
    // (or any zone of that account) stops at account_of_another_customer (f163c roster M1)
    if let Some(own) = env_get(&text, ENTRY_ACCOUNT_KEY).filter(|a| !a.is_empty()) {
        others.push(own);
    }
    let names = sitedns::zone_candidates(domain);
    let mut found = Vec::new();
    {
        let mut cf = Cf::new(runner, creds, &paths.cf_ledger, OWNER_LEDGER_SITE);
        for name in &names {
            let (http, answer) = cf.call(&CfCall::FindZones { name: name.clone() }, None)?;
            if http == 401 || http == 403 {
                return Err(format!("{}: the zones of {name}", sitedns::KEY_REFUSED));
            }
            found.push(if http == 200 {
                sitedns::found_zones_from(&answer)
            } else {
                None
            });
        }
    }
    let public: std::collections::HashMap<&str, Option<Vec<String>>> = names
        .iter()
        .map(|n| (n.as_str(), public_servers(runner, n)))
        .collect();
    let ask = |n: &str| public.get(n).cloned().flatten();
    let owner =
        sitedns::pick_owner(domain, &found, &ask, &others).map_err(|w| format!("{w}: {domain}"))?;
    Ok(json!({
        "zone": owner.zone.name,
        "account": owner.zone.account,
        "account_name": sitedns::account_name_shown(&owner.account_name),
    }))
}

/// The roster the DNS step of a first site writes (under the host lock, [`crate::opstore`]:
/// one operation at a time on the host, so two first sites cannot both find an account
/// free and write it; f163c roster L1): the opening found its account
/// (`roster_new`, from the plan), this host finds it again now and the two must be the same
/// account; then the customer's roster gets that one account (a new file, or the field
/// added to a roster without one, nothing else of it changed), and is read back strictly.
/// `Ok(None)` when there is nothing to write (no `roster_new`, or the roster names accounts
/// by now: it is then used as it is). The answer is what the opening record keeps.
pub(crate) fn write_first_roster<R: Runner>(
    runner: &mut R,
    paths: &HostPaths,
    domain: &str,
    record: &Value,
) -> Result<Option<Value>, String> {
    let Some(planned) = record.get("roster_new").filter(|v| v.is_object()) else {
        return Ok(None);
    };
    let tenant = record_tenant(record).ok_or_else(|| {
        format!(
            "{}: the opening record names no customer",
            sitedns::OWNER_UNKNOWN
        )
    })?;
    if !owner_needed(paths, tenant)? {
        return Ok(None);
    }
    let now = find_owner(runner, paths, domain, tenant)?;
    if now["account"] != planned["account"] || now["zone"] != planned["zone"] {
        return Err(format!(
            "plan_changed: the zone of {domain} is not in the account the plan found any more; nothing was written"
        ));
    }
    let account = now["account"].as_str().ok_or("plan_changed: no account")?;
    let file = paths.rosters.join(format!("{tenant}.json"));
    let (doc, made) = match fs::read_to_string(&file) {
        Ok(text) => {
            let mut v: Value = serde_json::from_str(&text)
                .map_err(|e| format!("{}: {}: {e}", sitedns::OWNER_UNKNOWN, file.display()))?;
            if v.get("cloudflare_accounts").is_some() {
                return Ok(None);
            }
            v["cloudflare_accounts"] = json!([account]);
            (v, false)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (
            json!({"tenant_id": tenant, "cloudflare_accounts": [account], "members": []}),
            true,
        ),
        Err(e) => {
            return Err(format!(
                "{}: {}: {}",
                sitedns::OWNER_UNKNOWN,
                file.display(),
                e.kind()
            ))
        }
    };
    let text = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())? + "\n";
    write_roster_file(paths, &file, &text, made)?;
    // read back as the DNS step reads it: the account must be the one written
    let back = tenant_roster(paths, tenant)?.and_then(|r| r.cloudflare_accounts);
    if back.as_deref() != Some(&[account.to_owned()][..]) {
        return Err(format!(
            "{}: {} does not read back as written",
            sitedns::OWNER_UNKNOWN,
            file.display()
        ));
    }
    Ok(Some(json!({
        "file": file.display().to_string(),
        "made": made,
        "sha256": crate::opstore::sha256_hex(text.as_bytes())?,
        "account": account,
    })))
}

/// What abandoning a first site does with the roster its dns step wrote
/// (`roster_made`; DESIGN-roster-in-first-site-6770f-1129 7): taken back only while it is
/// as written and the customer has no other site, opened or being opened; a new roster is
/// removed, an added field is taken out again. The answer is the word the record keeps;
/// what cannot be read stops the step.
pub(crate) fn take_back_roster(
    paths: &HostPaths,
    code: &str,
    record: &Value,
) -> Result<Value, String> {
    let Some(made) = record.get("roster_made").filter(|v| v.is_object()) else {
        return Ok(Value::Null);
    };
    let tenant = record_tenant(record).ok_or("the opening record names no customer")?;
    for dir in [&paths.records, &paths.creating, &paths.opened] {
        let all = crate::sitecreatecmd::read_records(dir)
            .ok_or_else(|| format!("{} could not be read", dir.display()))?;
        if all.iter().any(|r| {
            record_tenant(r) == Some(tenant) && r.get("site").and_then(Value::as_str) != Some(code)
        }) {
            return Ok(json!("kept_other_site"));
        }
    }
    let file = paths.rosters.join(format!("{tenant}.json"));
    let text = match fs::read_to_string(&file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(json!("gone")),
        Err(e) => return Err(format!("{}: {e}", file.display())),
    };
    if Some(crate::opstore::sha256_hex(text.as_bytes())?.as_str()) != made["sha256"].as_str() {
        return Ok(json!("kept_changed"));
    }
    if made["made"] == true {
        fs::remove_file(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        return Ok(json!("removed"));
    }
    let mut v: Value =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
    if let Some(o) = v.as_object_mut() {
        o.remove("cloudflare_accounts");
    }
    let text = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())? + "\n";
    write_roster_file(paths, &file, &text, false)?;
    Ok(json!("field_taken_out"))
}

/// A roster written whole through a file beside it: a new one only when none is there
/// (another writer's file is never replaced), an existing one keeping its mode.
fn write_roster_file(paths: &HostPaths, file: &Path, text: &str, made: bool) -> Result<(), String> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    fs::create_dir_all(&paths.rosters).map_err(|e| format!("{}: {e}", paths.rosters.display()))?;
    let mode = if made {
        0o600
    } else {
        fs::metadata(file)
            .map_err(|e| format!("{}: {e}", file.display()))?
            .permissions()
            .mode()
            & 0o777
    };
    let tmp = file.with_extension("json.tmp");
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
    if made {
        // a hard link fails when the name is taken: a roster made meanwhile is kept
        fs::hard_link(&tmp, file).map_err(|e| format!("{}: {e}", file.display()))?;
        let _ = fs::remove_file(&tmp);
    } else {
        fs::rename(&tmp, file).map_err(|e| format!("{}: {e}", file.display()))?;
        // the mode given at open is masked by the umask: the roster's own is set again
        // (f163c roster L2)
        fs::set_permissions(file, fs::Permissions::from_mode(mode))
            .map_err(|e| format!("{}: {e}", file.display()))?;
    }
    Ok(())
}

/// Every zone the customer's accounts have under the names a zone of `domain` may have.
pub(crate) fn customer_zones<R: Runner>(
    cf: &mut Cf<'_, R>,
    accounts: &[String],
    domain: &str,
) -> Result<Vec<Zone>, String> {
    let mut zones = Vec::new();
    for account in accounts {
        for name in sitedns::zone_candidates(domain) {
            let call = CfCall::ListZones {
                account: account.clone(),
                name,
            };
            let (http, answer) = cf.call(&call, None)?;
            match sitedns::zones_from(&answer) {
                Some(z) if http == 200 => zones.extend(z),
                _ => {
                    return Err(format!(
                        "{}: the zones of an account named by the roster could not be listed (http {http})",
                        sitedns::failure_word(http, true)
                    ))
                }
            }
        }
    }
    Ok(zones)
}

/// The zone's whole records listing, or `None` when it could not be read whole.
// a named exception to ADR 0005: a short wait between two reads of Cloudflare's listing,
// in a one-shot host command that has no timer loop of its own
#[allow(clippy::disallowed_methods)]
pub(crate) fn listing<R: Runner>(
    cf: &mut Cf<'_, R>,
    zone: &str,
) -> Result<Option<Vec<sitedns::Record>>, String> {
    for attempt in 0..LISTING_TRIES {
        if attempt > 0 {
            std::thread::sleep(LISTING_WAIT);
        }
        let mut pages = Vec::new();
        let mut page = 1;
        loop {
            let call = CfCall::ListRecords {
                zone: zone.to_owned(),
                page,
            };
            let (http, answer) = cf.call(&call, None)?;
            if http == 401 {
                return Err(format!("{}: records listing", sitedns::KEY_REFUSED));
            }
            let Some(p) = sitedns::records_page(&answer).filter(|_| http == 200) else {
                break;
            };
            let last = p.total_pages.max(1);
            pages.push(p);
            if page >= last || page >= MAX_PAGES {
                break;
            }
            page += 1;
        }
        if let Some(all) = sitedns::whole_listing(&pages) {
            return Ok(Some(all));
        }
    }
    Ok(None)
}

/// The DNS step. `record` is the opening record; it is written before the first add and
/// after the read-back.
pub fn dns_step(
    runner: &mut impl Runner,
    paths: &HostPaths,
    spec: &SiteSpec,
    record: &mut Value,
) -> Result<(), String> {
    let text = fs::read_to_string(&paths.cloudflare)
        .map_err(|e| format!("{KEY_UNSET}: {}: {}", paths.cloudflare.display(), e.kind()))?;
    let domain = spec.hosts.first().cloned().ok_or("the site has no name")?;
    let (creds, origin) = creds_for(&paths.cloudflare, &domain, &text)?;
    let entry = env_get(&text, ENTRY_KEY);
    if entry
        .as_deref()
        .is_some_and(|e| !aib_cloud::edge::valid_domain(e))
    {
        return Err(format!(
            "{}: {ENTRY_KEY} is not a domain name",
            sitedns::ENTRY_UNSET
        ));
    }
    // the address is needed either way: a zone the entry is passed over for gets A records
    let origin = origin.filter(|o| sitedns::valid_origin(o)).ok_or_else(|| {
        format!(
            "{}: CF_ORIGIN_IPV4 is not set or not a public address",
            sitedns::ORIGIN_UNSET
        )
    })?;
    let entry_account = env_get(&text, ENTRY_ACCOUNT_KEY);
    // a first site whose plan found its account: the roster is written now, before any add
    if let Some(made) = write_first_roster(runner, paths, &domain, record)? {
        record["roster_made"] = made;
        let opening = &paths.creating;
        crate::sitecreatecmd::write_record(opening, &spec.code, record)?;
    }
    let accounts = customer_accounts(paths, record)?;
    let mut cf = Cf::new(runner, creds, &paths.cf_ledger, &spec.code).with_entry(entry.clone());
    let zones = customer_zones(&mut cf, &accounts, &domain)?;
    let zone = sitedns::pick_zone(&domain, Some(accounts.as_slice()), Some(zones.as_slice()))
        .map_err(|w| format!("{w}: {domain}"))?;
    let (http, ssl) = cf.call(
        &CfCall::SslMode {
            zone: zone.id.clone(),
        },
        None,
    )?;
    if http == 401 {
        return Err(format!("{}: SSL mode", sitedns::KEY_REFUSED));
    }
    sitedns::ssl_mode(&ssl).map_err(|w| format!("{w}: the SSL mode of {}", zone.name))?;
    let names: Vec<&str> = spec.hosts.iter().map(String::as_str).collect();
    let before = listing(&mut cf, &zone.id)?;
    // Customer operations set this in their host-owned opening record. The DNS
    // step runs under the opening lock; only a recorded DNS attempt may resume.
    if record["customer_site_operation"] == true && record.get("dns").is_none() {
        sitedns::require_unused_names(&zone.name, &names, before.as_deref()).map_err(|code| {
            format!("{code}: a requested DNS name is occupied or cannot be checked")
        })?;
    }
    let (target, entry_skipped) = sitedns::target_for(
        &zone,
        &names,
        before.as_deref().unwrap_or(&[]),
        &spec.code,
        &origin,
        entry.as_deref(),
        entry_account.as_deref(),
    );
    let add = match sitedns::plan_to(&zone.name, &names, before.as_deref(), &spec.code, target) {
        DnsPlan::Done => Vec::new(),
        DnsPlan::Stop(w) => return Err(format!("{w}: {} in zone {}", names.join(","), zone.name)),
        DnsPlan::Add(list) => list,
    };
    if !add.is_empty() {
        record["dns"] = json!({
            "zone": zone.name,
            "adding": add.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
            "kind": target.kind(),
            "entry_skipped": entry_skipped,
            "at": crate::probe::unix_now(),
        });
        crate::sitecreatecmd::write_record(&paths.creating, &spec.code, record)?;
        for r in &add {
            let (http, answer) = cf.call(
                &CfCall::AddRecord {
                    zone: zone.id.clone(),
                },
                Some(r.body().as_str()),
            )?;
            if http != 200 || !success(&answer) {
                return Err(format!(
                    "{}: the add of {} was not answered as done (http {http}); whether it is there is not known, carrying on looks again",
                    sitedns::NOT_CONFIRMED, r.name
                ));
            }
        }
        let after = listing(&mut cf, &zone.id)?;
        let read_back = sitedns::plan_to(&zone.name, &names, after.as_deref(), &spec.code, target);
        if read_back != DnsPlan::Done {
            return Err(format!(
                "{}: {} did not read back as written in zone {}",
                sitedns::NOT_CONFIRMED,
                names.join(","),
                zone.name
            ));
        }
    }
    record["dns"] = json!({
        "zone": zone.name,
        "names": names,
        "entry_skipped": entry_skipped,
        "done": crate::probe::unix_now(),
    });
    crate::sitecreatecmd::write_record(&paths.creating, &spec.code, record)
}

/// Removing an abandoned opening's DNS: the address records under `names` that carry the
/// site's mark, and nothing else (the rule of removing a site, #669), in the customer's
/// zone of `domain`. Each delete is one [`sitedns::delete_of`] gave for a record of a
/// whole listing taken just before; afterwards the zone is listed again and none may be
/// left. A zone that cannot be found or read is "could not tell" and stops.
pub fn remove_marked(
    runner: &mut impl Runner,
    paths: &HostPaths,
    code: &str,
    domain: &str,
    names: &[&str],
    record: &Value,
) -> Result<(), String> {
    let text = fs::read_to_string(&paths.cloudflare)
        .map_err(|e| format!("{KEY_UNSET}: {}: {}", paths.cloudflare.display(), e.kind()))?;
    let (creds, _) = creds_for(&paths.cloudflare, domain, &text)?;
    let accounts = customer_accounts(paths, record)?;
    let mut cf = Cf::new(runner, creds, &paths.cf_ledger, code);
    let zones = customer_zones(&mut cf, &accounts, domain)?;
    let zone = sitedns::pick_zone(domain, Some(accounts.as_slice()), Some(zones.as_slice()))
        .map_err(|w| format!("{w}: {domain}"))?;
    if !names.iter().all(|n| sitedns::in_zone(n, &zone.name)) {
        return Err(format!(
            "{}: {} in zone {}",
            sitedns::NAME_OUTSIDE_ZONE,
            names.join(","),
            zone.name
        ));
    }
    let before = listing(&mut cf, &zone.id)?
        .ok_or_else(|| format!("{}: the records of {}", sitedns::UNREADABLE, zone.name))?;
    for r in sitedns::marked_to_remove(names, &before, code) {
        let d = sitedns::delete_of(&zone.id, r, code)
            .ok_or_else(|| format!("{}: {} {}", sitedns::CALL_NOT_ALLOWED, r.kind, r.name))?;
        let (http, answer) = cf.call(&CfCall::Delete(d), None)?;
        if http != 200 || !success(&answer) {
            return Err(format!(
                "{}: the delete of {} {} was not answered as done (http {http}); carrying on looks again",
                DNS_NOT_REMOVED, r.kind, r.name
            ));
        }
    }
    let after = listing(&mut cf, &zone.id)?
        .ok_or_else(|| format!("{}: the records of {}", sitedns::UNREADABLE, zone.name))?;
    let left = sitedns::marked_to_remove(names, &after, code);
    if left.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{DNS_NOT_REMOVED}: {} record(s) with the mark of {code} are still in zone {}",
            left.len(),
            zone.name
        ))
    }
}

/// A delete was not answered as done, or a marked record is still listed after it.
pub const DNS_NOT_REMOVED: &str = "dns_not_removed";

/// `site verify` S15 (E6 D1): whether every address record under the site's names goes
/// through Cloudflare's proxy, judged by [`sitedns::proxied`]. Reads only: the zones of the
/// customer's accounts and the zone's records, two of the calls [`sitedns::allowed`] lists,
/// each with its ledger line like every call here. Anything that keeps it from reading the
/// whole zone is an error, which verify reports as unchecked, never as a pass. One zone
/// per site, the zone of its first name: a site with a name outside it (a second domain
/// on another zone) is [`sitedns::MULTI_ZONE`] without its records being read.
/// Only `site verify` calls this; a customer's status never does (c477a, S11 M1).
pub fn proxied_names(
    runner: &mut impl Runner,
    paths: &HostPaths,
    spec: &SiteSpec,
    record: &Value,
) -> Result<sitedns::Proxied, String> {
    let text = fs::read_to_string(&paths.cloudflare)
        .map_err(|e| format!("{KEY_UNSET}: {}: {}", paths.cloudflare.display(), e.kind()))?;
    let domain = spec.hosts.first().cloned().ok_or("the site has no name")?;
    let (creds, _) = creds_for(&paths.cloudflare, &domain, &text)?;
    let accounts = customer_accounts(paths, record)?;
    let mut cf = Cf::new(runner, creds, &paths.cf_ledger, &spec.code);
    let zones = customer_zones(&mut cf, &accounts, &domain)?;
    let zone = sitedns::pick_zone(&domain, Some(accounts.as_slice()), Some(zones.as_slice()))
        .map_err(|w| format!("{w}: {domain}"))?;
    let names: Vec<&str> = spec.hosts.iter().map(String::as_str).collect();
    if names.iter().any(|n| !sitedns::in_zone(n, &zone.name)) {
        return Ok(sitedns::Proxied::Unchecked(sitedns::MULTI_ZONE));
    }
    let all = listing(&mut cf, &zone.id)?;
    Ok(sitedns::proxied(&names, all.as_deref()))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const ACC: &str = "0123456789abcdef0123456789abcdef";
    const OTHER: &str = "fedcba9876543210fedcba9876543210";
    const ZID: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const RID: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const KEY: &str = "0123456789abcdef0123456789abcdef01234";
    const ORIGIN: &str = "192.0.2.10";
    const CODE: &str = "s-dns5ab";
    const DOMAIN: &str = "shop.example.com";

    /// A Cloudflare that answers from a list of records it keeps, and remembers every
    /// configuration it was fed.
    struct FakeCf {
        fed: Vec<String>,
        argv: Vec<Vec<String>>,
        zones: Value,
        ssl: &'static str,
        records: Vec<Value>,
        /// adds are answered but not kept
        lose_adds: bool,
        /// the zone listing is refused with this status
        zones_http: u16,
        /// deletes are answered but not done
        lose_deletes: bool,
        /// what the public DNS names as the name servers of any name; `None`: no answer
        public_ns: Option<&'static str>,
    }

    impl FakeCf {
        fn new() -> Self {
            FakeCf {
                fed: Vec::new(),
                argv: Vec::new(),
                zones: json!([{"id": ZID, "name": "example.com", "status": "active", "account": {"id": ACC, "name": "Acme Ltd"}, "name_servers": ["ada.ns.cloudflare.com", "bob.ns.cloudflare.com"]}]),
                ssl: "full",
                records: vec![
                    json!({"id": RID, "type": "MX", "name": "example.com", "content": "mail.example.com", "proxied": false, "comment": null}),
                ],
                lose_adds: false,
                zones_http: 200,
                lose_deletes: false,
                public_ns: Some("ada.ns.cloudflare.com.\nbob.ns.cloudflare.com.\n"),
            }
        }
        fn deletes(&self) -> usize {
            self.fed
                .iter()
                .filter(|c| c.contains("request = \"DELETE\""))
                .count()
        }
        fn adds(&self) -> usize {
            self.fed
                .iter()
                .filter(|c| c.contains("request = \"POST\""))
                .count()
        }
    }

    fn config_value<'a>(config: &'a str, key: &str) -> Option<&'a str> {
        config.lines().find_map(|l| {
            l.strip_prefix(key)?
                .strip_prefix(" = \"")?
                .strip_suffix('"')
        })
    }

    impl Runner for FakeCf {
        fn run(&mut self, argv: &[String]) -> Result<String, String> {
            self.argv.push(argv.to_vec());
            match (argv.first().map(String::as_str), self.public_ns) {
                (Some("dig"), Some(ns)) => Ok(ns.to_owned()),
                _ => Err("not answered".to_owned()),
            }
        }
        fn run_input(&mut self, argv: &[String], input: &[u8]) -> Result<String, String> {
            let config = String::from_utf8(input.to_vec()).unwrap();
            self.argv.push(argv.to_vec());
            self.fed.push(config.clone());
            let url = config_value(&config, "url").unwrap().to_owned();
            let path = url.strip_prefix(API).unwrap();
            let method = config_value(&config, "request").unwrap();
            let (code, body) = if path.starts_with("/zones?") {
                if self.zones_http != 200 {
                    (
                        self.zones_http,
                        json!({"success": false, "errors": [{"code": 9109}]}),
                    )
                } else {
                    let name = path
                        .split("name=")
                        .nth(1)
                        .unwrap()
                        .split('&')
                        .next()
                        .unwrap();
                    // FindZones names no account: every account the key reaches answers
                    let acc = path
                        .split("account.id=")
                        .nth(1)
                        .map(|a| a.split('&').next().unwrap());
                    let list: Vec<Value> = self
                        .zones
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter(|z| {
                            z["name"] == name && acc.is_none_or(|a| z["account"]["id"] == a)
                        })
                        .cloned()
                        .collect();
                    (200, json!({"success": true, "result": list}))
                }
            } else if path.ends_with("/settings/ssl") {
                (
                    200,
                    json!({"success": true, "result": {"id": "ssl", "value": self.ssl}}),
                )
            } else if method == "DELETE" {
                let id = path.rsplit('/').next().unwrap().to_owned();
                if !self.lose_deletes {
                    self.records.retain(|r| r["id"] != id.as_str());
                }
                (200, json!({"success": true, "result": {"id": id}}))
            } else if method == "POST" {
                let data = config_value(&config, "data").unwrap().replace("\\\"", "\"");
                let mut rec: Value = serde_json::from_str(&data).unwrap();
                rec["id"] = json!(format!("{:032x}", self.records.len() + 7));
                if !self.lose_adds {
                    self.records.push(rec.clone());
                }
                (200, json!({"success": true, "result": rec}))
            } else {
                let n = self.records.len();
                (
                    200,
                    json!({"success": true, "result": self.records,
                    "result_info": {"page": 1, "total_pages": 1, "total_count": n}}),
                )
            };
            Ok(format!("{body}\n{code}"))
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("aib-cfdns-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn paths(root: &Path) -> HostPaths {
        let p = HostPaths {
            creating: root.join("creating"),
            lxc_conf: root.join("lxc"),
            firewall: root.join("firewall"),
            secrets: root.join("secrets"),
            site_admins: root.join("site-admins"),
            setup: root.join("ez2-site-setup"),
            package: root.join("wp-package"),
            package_conf: root.join("wp-package.conf"),
            records: root.join("records"),
            sites_list: root.join("sites.list"),
            keys: root.join("keys.env"),
            opened: root.join("opened"),
            cloudflare: root.join("cloudflare.env"),
            rosters: root.join("rosters"),
            cf_ledger: root.join("log").join("cloudflare.jsonl"),
        };
        for d in [&p.creating, &p.records, &p.rosters] {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(
            &p.cloudflare,
            format!("CF_AUTH_EMAIL=\"ops@example.test\"\nexport CF_GLOBAL_KEY={KEY}\nCF_ORIGIN_IPV4={ORIGIN}\n"),
        )
        .unwrap();
        fs::write(
            p.rosters.join("t-aaa.json"),
            json!({"tenant_id": "t-aaa", "cloudflare_accounts": [ACC], "members": []}).to_string(),
        )
        .unwrap();
        p
    }

    fn spec() -> SiteSpec {
        SiteSpec::new(
            CODE,
            131,
            41,
            &[DOMAIN],
            true,
            "zh_TW",
            aib_cloud::site::Limits::START,
        )
        .unwrap()
    }

    fn opening() -> Value {
        json!({"site": CODE, "ct": 131, "hosts": DOMAIN, "tenant_id": "t-aaa", "step": "licenses"})
    }

    fn ledger(p: &HostPaths) -> Vec<Value> {
        fs::read_to_string(&p.cf_ledger)
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    fn saved(p: &HostPaths) -> Value {
        serde_json::from_str(&fs::read_to_string(p.creating.join(format!("{CODE}.json"))).unwrap())
            .unwrap()
    }

    /// The zone's records for removing: this site's marked address records under both
    /// names, another site's, an unmarked one, the mail record.
    fn marked_zone() -> FakeCf {
        let mut cf = FakeCf::new();
        let mark = format!("ez2:site:{CODE}");
        cf.records.extend([
            json!({"id": "c1c1c1c1c1c1c1c1c1c1c1c1c1c1c1c1", "type": "A", "name": DOMAIN, "content": ORIGIN, "proxied": true, "comment": mark}),
            json!({"id": "c2c2c2c2c2c2c2c2c2c2c2c2c2c2c2c2", "type": "AAAA", "name": format!("www.{DOMAIN}"), "content": "2001:db8::1", "proxied": true, "comment": mark}),
            json!({"id": "c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3", "type": "A", "name": DOMAIN, "content": "192.0.2.20", "proxied": true, "comment": "ez2:site:s-other1"}),
            json!({"id": "c4c4c4c4c4c4c4c4c4c4c4c4c4c4c4c4", "type": "A", "name": format!("www.{DOMAIN}"), "content": "192.0.2.30", "proxied": false, "comment": null}),
        ]);
        cf
    }

    fn www() -> String {
        format!("www.{DOMAIN}")
    }

    #[test]
    fn only_this_sites_marked_address_records_are_removed() {
        let root = scratch("rm");
        let p = paths(&root);
        let mut cf = marked_zone();
        let w = www();
        remove_marked(&mut cf, &p, CODE, DOMAIN, &[DOMAIN, &w], &opening()).unwrap();
        assert_eq!(cf.deletes(), 2);
        let ids: Vec<&str> = cf
            .records
            .iter()
            .map(|r| r["id"].as_str().unwrap())
            .collect();
        assert_eq!(
            ids,
            [
                RID,
                "c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3c3",
                "c4c4c4c4c4c4c4c4c4c4c4c4c4c4c4c4"
            ]
        );
        // every call is in the ledger; the key is in none of it
        assert_eq!(ledger(&p).len(), cf.fed.len());
        assert!(!fs::read_to_string(&p.cf_ledger).unwrap().contains(KEY));
        // asked again there is nothing left to delete
        remove_marked(&mut cf, &p, CODE, DOMAIN, &[DOMAIN, &w], &opening()).unwrap();
        assert_eq!(cf.deletes(), 2);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_delete_that_does_not_take_is_not_removed() {
        let root = scratch("rmlost");
        let p = paths(&root);
        let mut cf = marked_zone();
        cf.lose_deletes = true;
        let err = remove_marked(&mut cf, &p, CODE, DOMAIN, &[DOMAIN], &opening()).unwrap_err();
        assert!(err.starts_with(DNS_NOT_REMOVED), "{err}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_zone_that_cannot_be_read_removes_nothing() {
        let root = scratch("rmzone");
        let p = paths(&root);
        let mut cf = marked_zone();
        cf.zones_http = 403;
        assert!(remove_marked(&mut cf, &p, CODE, DOMAIN, &[DOMAIN], &opening()).is_err());
        assert_eq!(cf.deletes(), 0);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_name_outside_the_zone_removes_nothing() {
        let root = scratch("rmout");
        let p = paths(&root);
        let mut cf = marked_zone();
        let err = remove_marked(
            &mut cf,
            &p,
            CODE,
            DOMAIN,
            &[DOMAIN, "shop.example.net"],
            &opening(),
        )
        .unwrap_err();
        assert!(err.starts_with(sitedns::NAME_OUTSIDE_ZONE), "{err}");
        assert_eq!(cf.deletes(), 0);
        let _ = fs::remove_dir_all(&root);
    }

    /// E6 S5: the host's entry name is a setting; tests use a documentation name.
    const ENTRY: &str = "entry.example.net";

    #[test]
    fn a_sites_marked_cname_is_removed_and_no_other() {
        let root = scratch("rmcname");
        let p = paths(&root);
        let mut cf = marked_zone();
        let mark = format!("ez2:site:{CODE}");
        cf.records.extend([
            json!({"id": "c5c5c5c5c5c5c5c5c5c5c5c5c5c5c5c5", "type": "CNAME", "name": www(), "content": ENTRY, "proxied": true, "comment": mark}),
            json!({"id": "c6c6c6c6c6c6c6c6c6c6c6c6c6c6c6c6", "type": "CNAME", "name": www(), "content": ENTRY, "proxied": true, "comment": "ez2:site:s-other1"}),
            json!({"id": "c7c7c7c7c7c7c7c7c7c7c7c7c7c7c7c7", "type": "CNAME", "name": DOMAIN, "content": "elsewhere.example.net", "proxied": false, "comment": null}),
        ]);
        let w = www();
        remove_marked(&mut cf, &p, CODE, DOMAIN, &[DOMAIN, &w], &opening()).unwrap();
        // this site's A, AAAA and CNAME go; another site's and the unmarked CNAME stay
        assert_eq!(cf.deletes(), 3);
        let ids: Vec<&str> = cf
            .records
            .iter()
            .map(|r| r["id"].as_str().unwrap())
            .collect();
        assert!(
            !ids.contains(&"c5c5c5c5c5c5c5c5c5c5c5c5c5c5c5c5"),
            "{ids:?}"
        );
        assert!(ids.contains(&"c6c6c6c6c6c6c6c6c6c6c6c6c6c6c6c6"), "{ids:?}");
        assert!(ids.contains(&"c7c7c7c7c7c7c7c7c7c7c7c7c7c7c7c7"), "{ids:?}");
        let _ = fs::remove_dir_all(&root);
    }

    /// The host's settings with an entry name and, if given, the entry's account.
    fn entry_env(entry: &str, account: Option<&str>) -> String {
        let mut t = format!(
            "CF_AUTH_EMAIL=\"ops@example.test\"\nexport CF_GLOBAL_KEY={KEY}\nCF_ORIGIN_IPV4={ORIGIN}\nCF_ENTRY_NAME={entry}\n"
        );
        if let Some(a) = account {
            t.push_str(&format!("CF_ENTRY_ACCOUNT={a}\n"));
        }
        t
    }

    #[test]
    fn a_zone_the_entry_cannot_serve_gets_a_records_and_says_why() {
        for (account, why) in [
            (Some(OTHER), sitedns::ENTRY_SKIPPED_OTHER_ACCOUNT),
            (None, sitedns::ENTRY_SKIPPED_NO_ACCOUNT),
        ] {
            let root = scratch("entryskip");
            let p = paths(&root);
            fs::write(&p.cloudflare, entry_env(ENTRY, account)).unwrap();
            let mut cf = FakeCf::new();
            let mut rec = opening();
            dns_step(&mut cf, &p, &spec(), &mut rec).unwrap();
            assert_eq!(cf.adds(), 1, "{why}");
            let added = cf.records.last().unwrap();
            assert_eq!(added["type"], "A", "{why}");
            assert_eq!(added["content"], ORIGIN, "{why}");
            // read back as done, and the opening record says why there is no CNAME
            assert!(rec["dns"]["done"].is_u64(), "{why}");
            assert_eq!(rec["dns"]["entry_skipped"], why);
            assert_eq!(saved(&p)["dns"]["entry_skipped"], why);
            let _ = fs::remove_dir_all(&root);
        }
    }

    #[test]
    fn a_host_with_an_entry_name_adds_cnames_to_it() {
        let root = scratch("entry");
        let p = paths(&root);
        // the entry name and its account, the zone in that same account
        fs::write(&p.cloudflare, entry_env(ENTRY, Some(ACC))).unwrap();
        let mut cf = FakeCf::new();
        let mut rec = opening();
        dns_step(&mut cf, &p, &spec(), &mut rec).unwrap();
        assert_eq!(cf.adds(), 1);
        let added = cf.records.last().unwrap();
        assert_eq!(added["type"], "CNAME");
        assert_eq!(added["name"], DOMAIN);
        assert_eq!(added["content"], ENTRY);
        assert_eq!(added["proxied"], true);
        assert_eq!(added["comment"], format!("ez2:site:{CODE}"));
        assert!(rec["dns"]["done"].is_u64());
        assert_eq!(rec["dns"]["entry_skipped"], Value::Null);
        assert!(ledger(&p).iter().all(|l| l["outcome"] == 200));
        // asked again: nothing more
        dns_step(&mut cf, &p, &spec(), &mut rec).unwrap();
        assert_eq!(cf.adds(), 1);
        // an entry setting that is not a name asks nothing
        fs::write(&p.cloudflare, entry_env("not_a_name", Some(ACC))).unwrap();
        let mut fresh = FakeCf::new();
        let e = dns_step(&mut fresh, &p, &spec(), &mut opening()).unwrap_err();
        assert!(e.starts_with(sitedns::ENTRY_UNSET), "{e}");
        assert!(fresh.fed.is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_free_name_gets_one_proxied_marked_record_read_back() {
        let root = scratch("add");
        let p = paths(&root);
        let mut cf = FakeCf::new();
        let mut rec = opening();
        dns_step(&mut cf, &p, &spec(), &mut rec).unwrap();
        assert_eq!(cf.adds(), 1);
        let added = cf.records.last().unwrap();
        assert_eq!(added["name"], DOMAIN);
        assert_eq!(added["type"], "A");
        assert_eq!(added["content"], ORIGIN);
        assert_eq!(added["proxied"], true);
        assert_eq!(added["comment"], format!("ez2:site:{CODE}"));
        // the mail record is where it was
        assert_eq!(cf.records[0]["type"], "MX");
        assert_eq!(rec["dns"]["zone"], "example.com");
        assert!(rec["dns"]["done"].is_u64());
        assert_eq!(saved(&p)["dns"], rec["dns"]);
        // one ledger line per call: two zone listings (shop.example.com, example.com), the
        // SSL mode, the listing, the add, the listing again
        let lines = ledger(&p);
        assert_eq!(lines.len(), cf.fed.len());
        assert_eq!(lines.len(), 6);
        assert!(lines
            .iter()
            .all(|l| l["site"] == CODE && l["outcome"] == 200));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_key_is_never_in_an_argument_the_ledger_or_the_record() {
        let root = scratch("key");
        let p = paths(&root);
        let mut cf = FakeCf::new();
        let mut rec = opening();
        dns_step(&mut cf, &p, &spec(), &mut rec).unwrap();
        assert!(cf.argv.iter().all(|a| *a == curl_argv()));
        // ebab8 06:19: full path, no curlrc first
        assert_eq!(curl_argv()[0], crate::dns_check::CURL);
        assert!(cf
            .fed
            .iter()
            .all(|c| c.contains(&format!("X-Auth-Key: {KEY}"))));
        assert!(!fs::read_to_string(&p.cf_ledger).unwrap().contains(KEY));
        assert!(!rec.to_string().contains(KEY));
        assert!(!fs::read_to_string(p.creating.join(format!("{CODE}.json")))
            .unwrap()
            .contains(KEY));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn asked_again_the_step_adds_nothing() {
        let root = scratch("again");
        let p = paths(&root);
        let mut cf = FakeCf::new();
        dns_step(&mut cf, &p, &spec(), &mut opening()).unwrap();
        dns_step(&mut cf, &p, &spec(), &mut opening()).unwrap();
        assert_eq!(cf.adds(), 1);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_name_that_answers_elsewhere_is_left_alone() {
        let root = scratch("taken");
        let p = paths(&root);
        let mut cf = FakeCf::new();
        cf.records.push(json!({"id": RID, "type": "CNAME", "name": DOMAIN, "content": "shop.vendor.example.net", "proxied": false, "comment": null}));
        let e = dns_step(&mut cf, &p, &spec(), &mut opening()).unwrap_err();
        assert!(e.starts_with(sitedns::NAME_TAKEN), "{e}");
        assert_eq!(cf.adds(), 0);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_customer_opening_never_adds_over_an_existing_apex_record() {
        let root = scratch("customer-apex-occupied");
        let p = paths(&root);
        let mut cf = FakeCf::new();
        let mut spec = spec();
        spec.hosts = vec!["example.com".into()];
        cf.records.push(json!({
            "id": RID, "type": "A", "name": "example.com", "content": ORIGIN,
            "proxied": true, "comment": null
        }));
        let before = cf.records.clone();
        let mut rec = opening();
        rec["customer_site_operation"] = json!(true);
        let error = dns_step(&mut cf, &p, &spec, &mut rec).unwrap_err();
        assert!(error.starts_with(sitedns::NAME_TAKEN), "{error}");
        assert_eq!(cf.adds(), 0);
        assert_eq!(cf.records, before);
        assert!(rec.get("dns").is_none());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_zone_of_another_account_is_not_found() {
        let root = scratch("other");
        let p = paths(&root);
        let mut cf = FakeCf::new();
        cf.zones = json!([{"id": ZID, "name": "example.com", "status": "active", "account": {"id": OTHER}}]);
        let e = dns_step(&mut cf, &p, &spec(), &mut opening()).unwrap_err();
        assert!(e.starts_with(sitedns::ZONE_NOT_FOUND), "{e}");
        // and none at all: the same word
        cf.zones = json!([]);
        let e2 = dns_step(&mut cf, &p, &spec(), &mut opening()).unwrap_err();
        assert_eq!(e, e2);
        assert_eq!(cf.adds(), 0);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_customer_without_accounts_cannot_be_told() {
        let root = scratch("owner");
        let p = paths(&root);
        let mut cf = FakeCf::new();
        let mut no_tenant = opening();
        no_tenant.as_object_mut().unwrap().remove("tenant_id");
        let e = dns_step(&mut cf, &p, &spec(), &mut no_tenant).unwrap_err();
        assert!(e.starts_with(sitedns::OWNER_UNKNOWN), "{e}");
        fs::write(
            p.rosters.join("t-aaa.json"),
            json!({"tenant_id": "t-aaa", "members": []}).to_string(),
        )
        .unwrap();
        let e = dns_step(&mut cf, &p, &spec(), &mut opening()).unwrap_err();
        assert!(e.starts_with(sitedns::OWNER_UNKNOWN), "{e}");
        // a roster file under the customer's name that is another customer's
        fs::write(
            p.rosters.join("t-aaa.json"),
            json!({"tenant_id": "t-bbb", "cloudflare_accounts": [ACC], "members": []}).to_string(),
        )
        .unwrap();
        let e = dns_step(&mut cf, &p, &spec(), &mut opening()).unwrap_err();
        assert!(e.starts_with(sitedns::OWNER_UNKNOWN), "{e}");
        // nothing was asked of Cloudflare
        assert!(cf.fed.is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn access_taken_away_says_so() {
        let root = scratch("revoked");
        let p = paths(&root);
        let mut cf = FakeCf::new();
        cf.zones_http = 403;
        let e = dns_step(&mut cf, &p, &spec(), &mut opening()).unwrap_err();
        assert!(e.starts_with(sitedns::ACCESS_REVOKED), "{e}");
        cf.zones_http = 401;
        let e = dns_step(&mut cf, &p, &spec(), &mut opening()).unwrap_err();
        assert!(e.starts_with(sitedns::KEY_REFUSED), "{e}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_flexible_ssl_mode_stops_before_any_record() {
        let root = scratch("ssl");
        let p = paths(&root);
        let mut cf = FakeCf::new();
        cf.ssl = "flexible";
        let e = dns_step(&mut cf, &p, &spec(), &mut opening()).unwrap_err();
        assert!(e.starts_with(sitedns::SSL_MODE_NOT_FULL), "{e}");
        assert_eq!(cf.adds(), 0);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn an_add_that_does_not_read_back_is_not_done_and_was_journaled() {
        let root = scratch("lost");
        let p = paths(&root);
        let mut cf = FakeCf::new();
        cf.lose_adds = true;
        let mut rec = opening();
        let e = dns_step(&mut cf, &p, &spec(), &mut rec).unwrap_err();
        assert!(e.starts_with(sitedns::NOT_CONFIRMED), "{e}");
        // the record said what was being added before the add went out
        let s = saved(&p);
        assert_eq!(s["dns"]["adding"], json!([DOMAIN]));
        assert!(s["dns"].get("done").is_none());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn no_key_or_no_origin_asks_nothing() {
        let root = scratch("nokey");
        let p = paths(&root);
        let mut cf = FakeCf::new();
        for (text, word) in [
            ("CF_GLOBAL_KEY=x\nCF_ORIGIN_IPV4=192.0.2.10\n", KEY_UNSET),
            ("CF_AUTH_EMAIL=ops@example.test\nCF_ORIGIN_IPV4=192.0.2.10\n", KEY_UNSET),
            (&*format!("CF_AUTH_EMAIL=\"a\\\"b@example.test\"\nCF_GLOBAL_KEY={KEY}\nCF_ORIGIN_IPV4=192.0.2.10\n"), KEY_UNSET),
            (&*format!("CF_AUTH_EMAIL=ops@example.test\nCF_GLOBAL_KEY={KEY}\n"), sitedns::ORIGIN_UNSET),
            (&*format!("CF_AUTH_EMAIL=ops@example.test\nCF_GLOBAL_KEY={KEY}\nCF_ORIGIN_IPV4=10.0.0.2\n"), sitedns::ORIGIN_UNSET),
        ] {
            fs::write(&p.cloudflare, text).unwrap();
            let e = dns_step(&mut cf, &p, &spec(), &mut opening()).unwrap_err();
            assert!(e.starts_with(word), "{e}");
            assert!(!e.contains(KEY), "{e}");
        }
        fs::remove_file(&p.cloudflare).unwrap();
        let e = dns_step(&mut cf, &p, &spec(), &mut opening()).unwrap_err();
        assert!(e.starts_with(KEY_UNSET), "{e}");
        assert!(cf.fed.is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    const TOKEN: &str = "tok_0123456789abcdefghijABCDEFGHIJ-0123456789";
    const TOKEN2: &str = "tok_shop0123456789abcdefghijABCDEFGHIJ-0123";

    /// The token folder beside the key file, this test's own, with one zone's file in it.
    /// The thread's [`me`] is whoever owns the scratch folder (the test's own user).
    fn token_file(p: &HostPaths, zone: &str, text: &str, mode: u32) -> PathBuf {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let dir = p.cloudflare.with_file_name(ZONE_TOKENS);
        fs::create_dir_all(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        let f = dir.join(format!("{zone}.env"));
        fs::write(&f, text).unwrap();
        fs::set_permissions(&f, fs::Permissions::from_mode(mode)).unwrap();
        TEST_ME.with(|m| m.set(Some(fs::metadata(&dir).unwrap().uid())));
        f
    }

    /// On the host (Linux) this user is told without being given: the owner of a folder this
    /// test just made.
    #[cfg(target_os = "linux")]
    #[test]
    fn this_user_is_told_on_the_host() {
        use std::os::unix::fs::MetadataExt;
        let root = scratch("zme");
        TEST_ME.with(|m| m.set(None));
        assert_eq!(
            me(),
            Some(fs::metadata(&root).unwrap().uid()),
            "reason: effective_user_not_told"
        );
        let _ = fs::remove_dir_all(&root);
    }

    /// DESIGN-cf-zone-token: a site whose zone has a token file makes every call with the
    /// token, the host's key in none; the calls are told apart in the ledger; the token is
    /// in no argument, ledger line or record.
    #[test]
    fn a_zone_s_token_file_is_what_every_call_of_its_site_carries() {
        let root = scratch("ztok");
        let p = paths(&root);
        // the file also holds a global key: the token is used (ebab8 11-29)
        token_file(
            &p,
            "example.com",
            &format!("CF_GLOBAL_KEY={KEY}\nexport CF_API_TOKEN=\"{TOKEN}\"\n"),
            0o600,
        );
        let mut cf = FakeCf::new();
        let mut rec = opening();
        dns_step(&mut cf, &p, &spec(), &mut rec).unwrap();
        assert!(cf.adds() >= 1, "reason: nothing_added");
        assert!(cf.argv.iter().all(|a| *a == curl_argv()));
        assert!(
            cf.fed
                .iter()
                .all(|c| c.contains(&format!("header = \"Authorization: Bearer {TOKEN}\"\n"))),
            "reason: a_call_without_the_token"
        );
        assert!(
            !cf.fed.iter().any(|c| c.contains("X-Auth")),
            "reason: the_host_key_sent_beside_a_zone_token"
        );
        let lines = ledger(&p);
        assert_eq!(lines.len(), cf.fed.len());
        assert!(
            lines
                .iter()
                .all(|l| l["by"] == "zone_token" && l["zone_file"] == "example.com"),
            "reason: token_calls_not_told_apart {lines:?}"
        );
        for kept in [
            fs::read_to_string(&p.cf_ledger).unwrap(),
            rec.to_string(),
            saved(&p).to_string(),
        ] {
            assert!(!kept.contains(TOKEN), "reason: token_written_down");
        }
        let _ = fs::remove_dir_all(&root);
    }

    /// No token folder, a folder without this zone's file, a `CF_API_TOKEN` in the host's own
    /// file: the host's key as before, and the ledger's lines as before.
    #[test]
    fn without_a_zone_token_file_the_host_s_key_is_used_as_before() {
        for case in ["no_folder", "another_zone", "token_in_the_host_file"] {
            let root = scratch(&format!("zold-{case}"));
            let p = paths(&root);
            match case {
                "another_zone" => {
                    token_file(&p, "example.org", &format!("CF_API_TOKEN={TOKEN}\n"), 0o600);
                }
                "token_in_the_host_file" => {
                    let old = fs::read_to_string(&p.cloudflare).unwrap();
                    fs::write(&p.cloudflare, format!("{old}CF_API_TOKEN={TOKEN}\n")).unwrap();
                }
                _ => {}
            }
            let mut cf = FakeCf::new();
            dns_step(&mut cf, &p, &spec(), &mut opening()).unwrap();
            assert!(
                cf.fed
                    .iter()
                    .all(|c| c.contains(&format!("X-Auth-Key: {KEY}")) && !c.contains("Bearer")),
                "reason: host_key_not_used {case}"
            );
            assert!(
                ledger(&p).iter().all(|l| l.get("by").is_none()),
                "reason: ledger_line_changed {case}"
            );
            let _ = fs::remove_dir_all(&root);
        }
    }

    /// A token file or folder that is not this user's own plain file of mode 600 stops the
    /// site's calls: none is made, and never with the host's key (3e53b pre-read a, L1). What
    /// is said names the file, never the token.
    #[test]
    fn a_token_file_that_is_refused_is_never_replaced_by_the_host_s_key() {
        use std::os::unix::fs::PermissionsExt;
        let good = format!("CF_API_TOKEN={TOKEN}\n");
        for case in [
            "mode_644",
            "mode_640",
            "a_link",
            "a_folder",
            "folder_a_link",
            "folder_others_write",
            "another_user",
            "no_token_in_it",
            "not_a_token",
            "too_long",
        ] {
            let root = scratch(&format!("zbad-{case}"));
            let p = paths(&root);
            let dir = p.cloudflare.with_file_name(ZONE_TOKENS);
            let f = token_file(&p, "example.com", &good, 0o600);
            let mut want = TOKEN_FILE_REFUSED;
            let why = match case {
                "mode_644" | "mode_640" => "not mode 600",
                "a_link" | "a_folder" => "not a plain file",
                "folder_a_link" => "not a folder",
                "folder_others_write" | "another_user" => "another user's, or others may write it",
                "too_long" => "too long",
                _ => "CF_API_TOKEN is not set or not a token",
            };
            match case {
                "mode_644" => fs::set_permissions(&f, fs::Permissions::from_mode(0o644)).unwrap(),
                "mode_640" => fs::set_permissions(&f, fs::Permissions::from_mode(0o640)).unwrap(),
                "a_link" => {
                    let real = root.join("elsewhere.env");
                    fs::rename(&f, &real).unwrap();
                    std::os::unix::fs::symlink(&real, &f).unwrap();
                }
                "a_folder" => {
                    fs::remove_file(&f).unwrap();
                    fs::create_dir(&f).unwrap();
                }
                "folder_a_link" => {
                    let real = root.join("elsewhere.d");
                    fs::rename(&dir, &real).unwrap();
                    std::os::unix::fs::symlink(&real, &dir).unwrap();
                }
                "folder_others_write" => {
                    fs::set_permissions(&dir, fs::Permissions::from_mode(0o770)).unwrap();
                }
                "another_user" => TEST_ME.with(|m| m.set(m.get().map(|u| u + 1))),
                "no_token_in_it" => {
                    fs::write(&f, format!("CF_GLOBAL_KEY={KEY}\n")).unwrap();
                    want = KEY_UNSET;
                }
                "not_a_token" => {
                    fs::write(&f, "CF_API_TOKEN=short\n").unwrap();
                    want = KEY_UNSET;
                }
                _ => fs::write(&f, format!("{good}{}", "#".repeat(5000))).unwrap(),
            }
            let mut cf = FakeCf::new();
            let e = dns_step(&mut cf, &p, &spec(), &mut opening()).unwrap_err();
            assert!(e.starts_with(want), "reason: not_refused {case}: {e}");
            assert!(
                e.contains(why),
                "reason: refused_for_another_reason {case}: {e}"
            );
            assert!(
                cf.fed.is_empty(),
                "reason: a_call_made_after_a_refused_token_file {case}"
            );
            assert!(
                !e.contains(TOKEN) && !e.contains(KEY),
                "reason: key_said {case}"
            );
            // the other ways in refuse the same
            let w = www();
            let e =
                remove_marked(&mut cf, &p, CODE, DOMAIN, &[DOMAIN, &w], &opening()).unwrap_err();
            assert!(
                e.starts_with(want),
                "reason: remove_not_refused {case}: {e}"
            );
            assert!(cf.fed.is_empty(), "reason: remove_called {case}");
            let _ = fs::remove_dir_all(&root);
        }
    }

    /// On the token's way a call that fails is not made again with the host's key (3e53b
    /// pre-read a): the error stands and every call fed carried the token.
    #[test]
    fn a_token_call_that_fails_is_not_tried_again_with_the_host_s_key() {
        let root = scratch("zfail");
        let p = paths(&root);
        token_file(&p, "example.com", &format!("CF_API_TOKEN={TOKEN}\n"), 0o600);
        let mut cf = FakeCf::new();
        cf.zones_http = 403;
        let e = dns_step(&mut cf, &p, &spec(), &mut opening()).unwrap_err();
        assert!(!e.contains(TOKEN), "reason: token_said {e}");
        assert!(!cf.fed.is_empty(), "reason: nothing_asked");
        assert!(
            cf.fed
                .iter()
                .all(|c| c.contains("Bearer") && !c.contains("X-Auth")),
            "reason: retried_with_the_host_key"
        );
        assert_eq!(cf.adds(), 0);
        let _ = fs::remove_dir_all(&root);
    }

    /// The roster still says whose the zone's account is (3e53b pre-read L3): a customer whose
    /// roster names no account gets no call at all, token file or not.
    #[test]
    fn a_zone_token_does_not_speak_for_a_customer_the_roster_does_not_name() {
        let root = scratch("zroster");
        let p = paths(&root);
        token_file(&p, "example.com", &format!("CF_API_TOKEN={TOKEN}\n"), 0o600);
        fs::write(
            p.rosters.join("t-aaa.json"),
            json!({"tenant_id": "t-aaa", "members": []}).to_string(),
        )
        .unwrap();
        let mut cf = FakeCf::new();
        let e = dns_step(&mut cf, &p, &spec(), &mut opening()).unwrap_err();
        assert!(e.starts_with(sitedns::OWNER_UNKNOWN), "{e}");
        assert_eq!(cf.adds(), 0, "reason: written_without_the_roster");
        assert!(cf.fed.is_empty(), "reason: asked_without_the_roster");
        // an account the roster names but the zone is not in: nothing is written either
        fs::write(
            p.rosters.join("t-aaa.json"),
            json!({"tenant_id": "t-aaa", "cloudflare_accounts": [OTHER], "members": []})
                .to_string(),
        )
        .unwrap();
        assert!(dns_step(&mut cf, &p, &spec(), &mut opening()).is_err());
        assert_eq!(cf.adds(), 0, "reason: written_into_another_account_s_zone");
        let _ = fs::remove_dir_all(&root);
    }

    /// The longest ending named by a file is the one used; a name of one label, or one that
    /// could not be a file name, has no token file.
    #[test]
    fn the_token_file_is_picked_by_the_site_s_name_longest_ending_first() {
        assert_eq!(zone_names("a.b.example"), ["a.b.example", "b.example"]);
        assert_eq!(
            zone_names("shop.example.com"),
            ["shop.example.com", "example.com"]
        );
        for none in [
            "example",
            "",
            "a..b",
            "A.example",
            "a/../b.example",
            "a.b_c",
            ".example.com",
        ] {
            assert!(
                zone_names(none)
                    .iter()
                    .all(|z| !z.contains("..") && !z.contains('/')),
                "{none}"
            );
        }
        assert!(zone_names("example").is_empty() && zone_names("a..b.c").is_empty());
        assert!(zone_names("A.example").is_empty() && zone_names("a/b.example").is_empty());
        assert_eq!(zone_names("-a.b.example"), ["b.example"]);
        let root = scratch("zpick");
        let p = paths(&root);
        token_file(&p, "example.com", &format!("CF_API_TOKEN={TOKEN}\n"), 0o600);
        token_file(
            &p,
            "shop.example.com",
            &format!("CF_API_TOKEN={TOKEN2}\n"),
            0o600,
        );
        let mut cf = FakeCf::new();
        dns_step(&mut cf, &p, &spec(), &mut opening()).unwrap();
        assert!(
            cf.fed.iter().all(|c| c.contains(TOKEN2)),
            "reason: shorter_ending_used"
        );
        assert!(ledger(&p)
            .iter()
            .all(|l| l["zone_file"] == "shop.example.com"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_call_off_the_list_is_refused_and_written_down() {
        let root = scratch("refused");
        let p = paths(&root);
        let mut fake = FakeCf::new();
        let (creds, _) = creds_from(&fs::read_to_string(&p.cloudflare).unwrap()).unwrap();
        let mut cf = Cf::new(&mut fake, creds, &p.cf_ledger, CODE);
        let odd = CfCall::ListZones {
            account: ACC.to_owned(),
            name: "example.com&per_page=1".to_owned(),
        };
        let e = cf.call(&odd, None).unwrap_err();
        assert!(e.starts_with(sitedns::CALL_NOT_ALLOWED), "{e}");
        // an add without the site's mark
        let e = cf
            .call(
                &CfCall::AddRecord { zone: ZID.to_owned() },
                Some(json!({"type": "A", "name": DOMAIN, "content": ORIGIN, "proxied": true, "ttl": 1, "comment": "x"}).to_string().as_str()),
            )
            .unwrap_err();
        assert!(e.starts_with(sitedns::CALL_NOT_ALLOWED), "{e}");
        assert!(fake.fed.is_empty());
        let lines = ledger(&p);
        assert_eq!(lines.len(), 2);
        assert!(lines.iter().all(|l| l["outcome"] == "refused"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_ledger_that_cannot_be_written_stops_the_call() {
        let root = scratch("ledger");
        let mut p = paths(&root);
        // the ledger's place is a directory
        fs::create_dir_all(root.join("log").join("cloudflare.jsonl")).unwrap();
        p.cf_ledger = root.join("log").join("cloudflare.jsonl");
        let mut cf = FakeCf::new();
        assert!(dns_step(&mut cf, &p, &spec(), &mut opening()).is_err());
        assert!(cf.fed.is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_body_with_quotes_reaches_curl_as_written() {
        let (creds, _) = creds_from(&format!(
            "CF_AUTH_EMAIL=ops@example.test\nCF_GLOBAL_KEY={KEY}\n"
        ))
        .unwrap();
        let body = r#"{"comment":"a\"b\\c"}"#;
        let c = curl_config(
            &creds,
            &CfCall::AddRecord {
                zone: ZID.to_owned(),
            },
            Some(body),
        );
        assert!(
            c.contains(r#"data = "{\"comment\":\"a\\\"b\\\\c\"}""#),
            "{c}"
        );
        assert_eq!(c.lines().filter(|l| l.starts_with("data")).count(), 1);
    }

    #[test]
    fn s15_reads_the_zone_and_writes_nothing() {
        let root = scratch("s15");
        let mut p = paths(&root);
        let mut cf = FakeCf::new();
        cf.records.push(json!({"id": "d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1d1", "type": "A", "name": DOMAIN, "content": ORIGIN, "proxied": true, "comment": null}));
        assert_eq!(
            proxied_names(&mut cf, &p, &spec(), &opening()),
            Ok(sitedns::Proxied::All)
        );
        cf.records[1]["proxied"] = json!(false);
        assert_eq!(
            proxied_names(&mut cf, &p, &spec(), &opening()),
            Ok(sitedns::Proxied::Grey(vec![DOMAIN.to_owned()]))
        );
        // only listings were asked for
        assert_eq!((cf.adds(), cf.deletes()), (0, 0));
        assert!(cf.fed.iter().all(|c| c.contains("request = \"GET\"")));
        // the account's zones cannot be listed: an error, which verify shows as unchecked
        cf.zones_http = 403;
        let err = proxied_names(&mut cf, &p, &spec(), &opening()).unwrap_err();
        assert!(err.starts_with(sitedns::ACCESS_REVOKED), "{err}");
        // no key on the host: nothing is asked
        cf.zones_http = 200;
        let asked = cf.fed.len();
        p.cloudflare = root.join("nosuch.env");
        let err = proxied_names(&mut cf, &p, &spec(), &opening()).unwrap_err();
        assert!(err.starts_with(KEY_UNSET), "{err}");
        assert_eq!(cf.fed.len(), asked);
        // a second domain on another zone: unchecked, and that zone is not listed
        p.cloudflare = root.join("cloudflare.env");
        let two = SiteSpec::new(
            CODE,
            131,
            41,
            &[DOMAIN, "shop.example.org"],
            true,
            "zh_TW",
            aib_cloud::site::Limits::START,
        )
        .unwrap();
        let listed = cf.fed.iter().filter(|c| c.contains("/dns_records")).count();
        assert_eq!(
            proxied_names(&mut cf, &p, &two, &opening()),
            Ok(sitedns::Proxied::Unchecked(sitedns::MULTI_ZONE))
        );
        assert_eq!(
            cf.fed.iter().filter(|c| c.contains("/dns_records")).count(),
            listed
        );
        let _ = fs::remove_dir_all(&root);
    }

    // ------------------------------------------------ a first site's roster (roster-in-open)

    const NEW_T: &str = "t-bbb";

    fn first_opening() -> Value {
        json!({"site": CODE, "ct": 131, "hosts": DOMAIN, "tenant_id": NEW_T, "step": "licenses",
               "roster_new": {"zone": "example.com", "account": ACC, "account_name": "Acme Ltd"}})
    }

    /// A first site's owner is found from the name alone: no call names an account.
    #[test]
    fn a_first_site_s_owner_is_found_from_the_name_alone() {
        let root = scratch("ro-find");
        let p = paths(&root);
        fs::remove_file(p.rosters.join("t-aaa.json")).unwrap();
        let mut cf = FakeCf::new();
        assert!(owner_needed(&p, NEW_T).unwrap());
        let got = find_owner(&mut cf, &p, DOMAIN, NEW_T).unwrap();
        assert_eq!(got["account"], ACC);
        assert_eq!(got["zone"], "example.com");
        assert_eq!(got["account_name"], "Acme Ltd");
        assert!(
            cf.fed.iter().all(|c| !c.contains("account.id")),
            "a FindZones call named an account"
        );
        assert!(ledger(&p).iter().all(|l| l["site"] == OWNER_LEDGER_SITE));
    }

    /// The stops: the zone is in another customer's account; the public DNS does not
    /// delegate the name to it; the public DNS did not answer; no zone at all.
    #[test]
    fn a_first_site_s_owner_stops_rather_than_guess() {
        let root = scratch("ro-stops");
        let p = paths(&root);
        // t-aaa's roster names ACC: the zone is another customer's
        let e = find_owner(&mut FakeCf::new(), &p, DOMAIN, NEW_T).unwrap_err();
        assert!(e.starts_with(sitedns::ACCOUNT_OF_ANOTHER), "{e}");
        fs::remove_file(p.rosters.join("t-aaa.json")).unwrap();
        let mut cf = FakeCf::new();
        cf.public_ns = Some("ns1.elsewhere.example.\nns2.elsewhere.example.\n");
        let e = find_owner(&mut cf, &p, DOMAIN, NEW_T).unwrap_err();
        assert!(e.starts_with(sitedns::ZONE_NOT_DELEGATED), "{e}");
        let mut cf = FakeCf::new();
        cf.public_ns = None;
        let e = find_owner(&mut cf, &p, DOMAIN, NEW_T).unwrap_err();
        assert!(e.starts_with(sitedns::ZONE_NOT_DELEGATED), "{e}");
        let mut cf = FakeCf::new();
        cf.zones = json!([]);
        let e = find_owner(&mut cf, &p, DOMAIN, NEW_T).unwrap_err();
        assert!(e.starts_with(sitedns::ZONE_NOT_FOUND), "{e}");
    }

    /// A roster file under one customer's name that says it is another's is not used: the
    /// owner is unknown, never taken from it.
    #[test]
    fn a_roster_that_names_another_customer_is_not_used() {
        let root = scratch("ro-other-id");
        let p = paths(&root);
        fs::copy(
            p.rosters.join("t-aaa.json"),
            p.rosters.join(format!("{NEW_T}.json")),
        )
        .unwrap();
        let e = owner_needed(&p, NEW_T).unwrap_err();
        assert!(e.starts_with(sitedns::OWNER_UNKNOWN), "{e}");
        assert!(e.contains("is not t-bbb's roster"), "{e}");
    }

    /// A roster that names accounts is used as it is: the host never adds one to it.
    #[test]
    fn a_roster_that_names_accounts_is_never_added_to() {
        let root = scratch("ro-named");
        let p = paths(&root);
        assert!(!owner_needed(&p, "t-aaa").unwrap());
        let before = fs::read(p.rosters.join("t-aaa.json")).unwrap();
        let mut rec = first_opening();
        rec["tenant_id"] = json!("t-aaa");
        assert_eq!(
            write_first_roster(&mut FakeCf::new(), &p, DOMAIN, &rec).unwrap(),
            None
        );
        assert_eq!(fs::read(p.rosters.join("t-aaa.json")).unwrap(), before);
    }

    /// The dns step of a first site writes the roster before any add, with the one account
    /// found again; a new roster has that account and no member, mode 600.
    #[test]
    fn the_dns_step_of_a_first_site_writes_its_roster_first() {
        use std::os::unix::fs::PermissionsExt;
        let root = scratch("ro-write");
        let p = paths(&root);
        fs::remove_file(p.rosters.join("t-aaa.json")).unwrap();
        let mut cf = FakeCf::new();
        let mut rec = first_opening();
        dns_step(&mut cf, &p, &spec(), &mut rec).unwrap();
        let file = p.rosters.join(format!("{NEW_T}.json"));
        let roster: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(
            roster,
            json!({"tenant_id": NEW_T, "cloudflare_accounts": [ACC], "members": []})
        );
        assert_eq!(
            fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(rec["roster_made"]["made"], true);
        assert_eq!(rec["roster_made"]["account"], ACC);
        assert_eq!(saved(&p)["roster_made"], rec["roster_made"]);
        assert!(rec["dns"]["done"].is_u64());
        // the first add comes after the roster was written: every FindZones is before it
        let first_post = cf
            .fed
            .iter()
            .position(|c| c.contains("request = \"POST\""))
            .unwrap();
        assert!(cf.fed[first_post..]
            .iter()
            .all(|c| !c.contains("&status=active\"")));
    }

    /// A dns step that stops after the roster was written has already kept `roster_made` in
    /// the opening record, so abandoning the site can take the roster back.
    #[test]
    fn a_dns_step_stopped_after_the_roster_still_keeps_what_it_wrote() {
        let root = scratch("ro-write-stop");
        let p = paths(&root);
        fs::remove_file(p.rosters.join("t-aaa.json")).unwrap();
        let mut cf = FakeCf::new();
        cf.ssl = "flexible";
        let mut rec = first_opening();
        assert!(dns_step(&mut cf, &p, &spec(), &mut rec).is_err());
        assert!(p.rosters.join(format!("{NEW_T}.json")).exists());
        assert_eq!(saved(&p)["roster_made"]["made"], true);
        assert_eq!(saved(&p)["roster_made"]["account"], ACC);
    }

    /// A roster without the field gets that one field; nothing else of it changes, its
    /// mode stays.
    #[test]
    fn a_roster_without_accounts_gets_only_the_field() {
        use std::os::unix::fs::PermissionsExt;
        let root = scratch("ro-field");
        let p = paths(&root);
        fs::remove_file(p.rosters.join("t-aaa.json")).unwrap();
        let file = p.rosters.join(format!("{NEW_T}.json"));
        fs::write(
            &file,
            json!({"tenant_id": NEW_T, "members": [], "emails": ["a@example.test"]}).to_string(),
        )
        .unwrap();
        // group-writable: a umask of 022 alone would take that away (f163c roster L2)
        fs::set_permissions(&file, fs::Permissions::from_mode(0o664)).unwrap();
        let made = write_first_roster(&mut FakeCf::new(), &p, DOMAIN, &first_opening())
            .unwrap()
            .unwrap();
        assert_eq!(made["made"], false);
        let roster: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(
            roster,
            json!({"tenant_id": NEW_T, "members": [], "emails": ["a@example.test"], "cloudflare_accounts": [ACC]})
        );
        assert_eq!(
            fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o664
        );
    }

    /// The account found at the dns step is not the plan's: nothing is written, no add made.
    #[test]
    fn an_owner_that_moved_since_the_plan_writes_nothing() {
        let root = scratch("ro-moved");
        let p = paths(&root);
        fs::remove_file(p.rosters.join("t-aaa.json")).unwrap();
        let mut cf = FakeCf::new();
        let mut rec = first_opening();
        rec["roster_new"]["account"] = json!(OTHER);
        let e = dns_step(&mut cf, &p, &spec(), &mut rec).unwrap_err();
        assert!(e.starts_with("plan_changed"), "{e}");
        assert!(!p.rosters.join(format!("{NEW_T}.json")).exists());
        assert_eq!(cf.adds(), 0);
    }

    /// Abandoning a first site takes its roster back only as written and only while the
    /// customer has no other site.
    #[test]
    fn abandoning_a_first_site_takes_its_roster_back_as_written() {
        let root = scratch("ro-back");
        let p = paths(&root);
        fs::remove_file(p.rosters.join("t-aaa.json")).unwrap();
        let file = p.rosters.join(format!("{NEW_T}.json"));
        let mut rec = first_opening();
        rec["roster_made"] = write_first_roster(&mut FakeCf::new(), &p, DOMAIN, &rec)
            .unwrap()
            .unwrap();
        // another site of the customer's being opened: kept
        fs::write(
            p.creating.join("s-other9.json"),
            json!({"site": "s-other9", "tenant_id": NEW_T}).to_string(),
        )
        .unwrap();
        assert_eq!(take_back_roster(&p, CODE, &rec).unwrap(), "kept_other_site");
        fs::remove_file(p.creating.join("s-other9.json")).unwrap();
        // this opening's own record is not another site
        fs::write(p.creating.join(format!("{CODE}.json")), rec.to_string()).unwrap();
        // changed since: kept
        let as_written = fs::read_to_string(&file).unwrap();
        fs::write(&file, as_written.replace("[]", "[ ]")).unwrap();
        assert_eq!(take_back_roster(&p, CODE, &rec).unwrap(), "kept_changed");
        fs::write(&file, &as_written).unwrap();
        assert_eq!(take_back_roster(&p, CODE, &rec).unwrap(), "removed");
        assert!(!file.exists());
        assert_eq!(take_back_roster(&p, CODE, &rec).unwrap(), "gone");
        // a field added is taken out, the rest stays
        fs::write(
            &file,
            json!({"tenant_id": NEW_T, "members": [], "emails": ["a@example.test"]}).to_string(),
        )
        .unwrap();
        rec["roster_made"] = write_first_roster(&mut FakeCf::new(), &p, DOMAIN, &rec)
            .unwrap()
            .unwrap();
        assert_eq!(take_back_roster(&p, CODE, &rec).unwrap(), "field_taken_out");
        let back: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(
            back,
            json!({"tenant_id": NEW_T, "members": [], "emails": ["a@example.test"]})
        );
        // an opening that wrote no roster: nothing
        assert_eq!(take_back_roster(&p, CODE, &opening()).unwrap(), Value::Null);
    }

    /// The platform's own account (the entry's) is never written into a customer's
    /// roster: a name under one of its zones stops (f163c roster M1).
    #[test]
    fn the_platform_s_own_account_is_never_a_customer_s() {
        let root = scratch("ro-own");
        let p = paths(&root);
        fs::remove_file(p.rosters.join("t-aaa.json")).unwrap();
        let mut env = fs::read_to_string(&p.cloudflare).unwrap();
        env.push_str(&format!("CF_ENTRY_ACCOUNT={ACC}\n"));
        fs::write(&p.cloudflare, env).unwrap();
        let e = find_owner(&mut FakeCf::new(), &p, DOMAIN, NEW_T).unwrap_err();
        assert!(e.starts_with(sitedns::ACCOUNT_OF_ANOTHER), "{e}");
        let e = write_first_roster(&mut FakeCf::new(), &p, DOMAIN, &first_opening()).unwrap_err();
        assert!(e.starts_with(sitedns::ACCOUNT_OF_ANOTHER), "{e}");
        assert!(!p.rosters.join(format!("{NEW_T}.json")).exists());
    }
}
