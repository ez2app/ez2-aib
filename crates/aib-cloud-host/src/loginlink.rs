// SPDX-License-Identifier: Apache-2.0
//! `site login-link <domain> [--login <user>]`: a one-time link that **logs straight in**
//! to the site's dashboard (Andy 11-11 23:1x: 「一次性登入連結 應該是直接登入，而不是 跳轉到改密碼」).
//! The identity step of `site create` puts the must-load plugin in place
//! ([`ensure_mu_plugin`]); an opened site's answer names this command for the caller to
//! run next and never carries a link itself (ebb36 L1, f1fae 11-11).
//!
//! The rules, from f1fae's reviewed bash version (`SIGN-eu02-e1a-loginlink-f1fae-1111.sh`):
//!
//! - The site carries one must-load plugin, [`MU_PLUGIN`] (this crate's
//!   `ez2-onetime-login.php`, the same bytes as that script's, [`MU_PLUGIN_SHA256`]). It is
//!   written only when no file of that name is there, and read back; a different file of
//!   that name is left alone and nothing is issued (`mu_plugin_differs`).
//! - The link is `https://<domain>/?ez2_otl=<token>`: 43 letters and digits from this
//!   host's random source ([`token_from`]). The site is given **only `sha256(token)`**, on
//!   standard input (never an argument), and keeps it as a transient for [`LINK_SECONDS`].
//!   The plugin deletes the key before it logs anyone in and goes on only when its own
//!   delete removed it (two requests at once: one wins, c477a N1 / ebb36 L2), so a link
//!   works once; it logs in
//!   only a user who can `manage_options`, and goes to the dashboard.
//! - Only an administrator gets a link: anyone else is refused before anything is written,
//!   with the fixed code `login_not_admin` (`login_unknown` for a login the site does not have).
//! - The whole link goes to standard output only, for the caller to keep (on the Mac:
//!   `~/.ez2-aib/private/`, 0600). It is in no argument, no error, no journal: the
//!   operation journal says that a link was issued, on which site and when; standard error
//!   says for whom. Standard output is one line, the link: the caller writes it to its
//!   private file and never tees it into a log or a receipt.
//!
//! The login card (SPEC-site-login-card-39ac5-1211 r8 §二.2, §七) uses the same plugin and the
//! same program by two more ways in:
//!
//! - **A signed `login-link` plan** ([`signed_on_host`]): aibd made the token on the Mac and the
//!   owner signed a v3 plan with only its hash and the login. Root's worker checks the site's
//!   `home`, that the login is an administrator, then keeps **the plan's hash** as the transient
//!   (the same [`mint_program`], the hash on standard input). This host never sees that token
//!   and makes none for it. The journal is the one of a link: command, domain, site, login,
//!   seconds; never the hash. The result says `domain` and `expires_at` (Unix seconds).
//! - **`entry site <code> login-admins`** ([`admins`]): read only, the site's users who can
//!   `manage_options`, at most [`ADMINS_MAX`]. The answer is a first line
//!   `admins ok count=<n> cut=<yes|no>` and then `n` lines `login <user_login> <display name>`;
//!   a login out of [`proof::login_ok`]'s shape is left out, a name loses its control and
//!   direction characters and is cut to [`NAME_MAX`] characters (the login stands in for an
//!   empty one). No e-mail and no user id. Anything else is `unavailable`.
//! - **N3**: the plugin writes one line when a link is used or refused after its key was taken,
//!   `ez2-otl at=<UTC> login=<user_login> outcome=<used|refused-unknown|refused-not-admin>`,
//!   through PHP's `error_log()` into the site's own error log (the host's `logs web` /
//!   `logs wp`). Never the token, never the hash.

use std::fs;
use std::path::Path;

use aib_cloud::site::SiteSpec;
use serde_json::{json, Value};

use crate::cardcall::Planned;
use crate::opstore;
use crate::signedrun::Signed;
use crate::site_operation_worker::Done;
use crate::sitecreatecmd::{HostPaths, Runner};
use crate::siteidentity::{in_ct, wp};
use aib_cloud_host::site_operation_proof as proof;

/// The must-load plugin, byte for byte what the site gets.
pub const MU_PLUGIN: &str = include_str!("ez2-onetime-login.php");
/// Its SHA-256. Since the login card (N3) the plugin writes one audit line; the reviewed bash
/// version's is [`MU_PLUGIN_SHA256_BEFORE`].
pub const MU_PLUGIN_SHA256: &str =
    "b8348ee2dfdbe4f4aa528f39f706f6da86de9111154729c61a0b7f027e180b23";
/// The reviewed plugin before its audit line (f1fae 11-11): ours, and replaced by
/// [`MU_PLUGIN`] where it is found ([`MuState::Older`]).
pub const MU_PLUGIN_SHA256_BEFORE: &str =
    "a1c5b4dcf2e99dfb2a05188739e2e6d113bac2064447ffa209ead8dda7f85a0f";
/// How long an unused link works, in seconds (the plugin trusts the transient's expiry).
pub const LINK_SECONDS: u32 = 600;
/// The command in the operation journal.
pub const COMMAND: &str = "site.login-link";
/// Letters of a token, and how many (the plugin takes exactly `[A-Za-z0-9]{43}`).
const TOKEN_ALPHABET: &[u8; 62] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
pub const TOKEN_LEN: usize = 43;

/// Looks for the plugin as the site's user: `none`, or `sha256sum`'s line.
pub(crate) const LOOK: &str = "if [ -e \"$1\" ]; then sha256sum \"$1\"; else echo none; fi";
/// Writes the plugin from standard input as the site's user, whole or not at all.
pub(crate) const WRITE: &str = "mkdir -p \"$1\" && cat > \"$2.tmp\" && mv \"$2.tmp\" \"$2\"";

/// The plugin's place in the site.
pub fn mu_plugin_dir(code: &str) -> String {
    format!("/var/www/{code}/wp-content/mu-plugins")
}

/// The plugin file in the site.
pub fn mu_plugin_path(code: &str) -> String {
    format!("{}/ez2-onetime-login.php", mu_plugin_dir(code))
}

/// A login that may stand inside a program text: what the login rule makes (lower-case
/// letters, digits, `.`, `_`, `-`). Anything else is refused before a program is made.
pub fn usable_login(login: &str) -> bool {
    (1..=60).contains(&login.len())
        && login
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
}

/// A token from random bytes: only bytes that fall evenly on the alphabet are used.
/// `None` when the bytes run out first.
pub fn token_from(bytes: &[u8]) -> Option<String> {
    let even = 256 - 256 % TOKEN_ALPHABET.len();
    let s: String = bytes
        .iter()
        .filter(|b| usize::from(**b) < even)
        .map(|b| char::from(TOKEN_ALPHABET[usize::from(*b) % TOKEN_ALPHABET.len()]))
        .take(TOKEN_LEN)
        .collect();
    (s.len() == TOKEN_LEN).then_some(s)
}

/// What the site is given for a token: its SHA-256, lower hex.
pub fn token_hash(token: &str) -> Result<String, String> {
    opstore::sha256_hex(token.as_bytes())
}

/// A login that may stand inside a single-quoted program text: a WordPress login's shape
/// ([`proof::login_ok`]), no quote and no backslash in it. [`usable_login`] is narrower and
/// stays the rule for the logins this host picks itself.
fn program_login(login: &str) -> bool {
    proof::login_ok(login)
}

/// Read-only: is `login` an administrator of the site? Answers `admin`, `not_admin` or
/// `no_such_login`. `None` for a login that is not [`program_login`].
pub fn admin_program(login: &str) -> Option<String> {
    program_login(login).then(|| {
        format!(
            "$u = get_user_by('login', '{login}'); if (!$u) {{ echo \"no_such_login\\n\"; return; }} echo user_can($u, 'manage_options') ? \"admin\\n\" : \"not_admin\\n\";"
        )
    })
}

/// The program that keeps a hash read from standard input as the key of a transient that
/// names `login`'s id, reads it back, and answers `issued <home>/`. It asks again whether
/// `login` is an administrator. `None` for a login that is not [`program_login`].
pub fn mint_program(login: &str) -> Option<String> {
    program_login(login).then(|| {
        format!(
            "$h = trim(stream_get_contents(STDIN)); if (!preg_match('/^[0-9a-f]{{64}}$/', $h)) {{ echo \"bad_input\\n\"; return; }} $u = get_user_by('login', '{login}'); if (!$u || !user_can($u, 'manage_options')) {{ echo \"not_admin\\n\"; return; }} $k = 'ez2_otl_' . $h; set_transient($k, $u->ID, {LINK_SECONDS}); if ((int) get_transient($k) !== (int) $u->ID) {{ echo \"not_stored\\n\"; return; }} echo 'issued ' . home_url('/') . \"\\n\";"
        )
    })
}

/// The link for `domain` and `token`.
pub fn link(domain: &str, token: &str) -> String {
    format!("https://{domain}/?ez2_otl={token}")
}

/// Where the plugin stands in a site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MuState {
    /// No file of that name.
    None,
    /// This crate's plugin, byte for byte.
    Same,
    /// Another file of that name: left alone.
    Differs,
    /// Our reviewed plugin before its audit line ([`MU_PLUGIN_SHA256_BEFORE`]): written over.
    Older,
}

pub(crate) fn as_site(spec: &SiteSpec, rest: &[&str]) -> Vec<String> {
    let mut v = vec!["sudo", "-u", spec.code.as_str()];
    v.extend_from_slice(rest);
    in_ct(spec.ct, &v)
}

/// Read-only: the plugin in the site, as the site's user.
pub fn mu_state(runner: &mut impl Runner, spec: &SiteSpec) -> Result<MuState, String> {
    let path = mu_plugin_path(&spec.code);
    let said = runner
        .run(&as_site(spec, &["sh", "-c", LOOK, "sh", &path]))
        .map_err(|e| format!("mu_plugin_unchecked: {e}"))?;
    let said = said.trim();
    if said == "none" {
        return Ok(MuState::None);
    }
    match said.split_whitespace().next() {
        Some(sha) if sha == MU_PLUGIN_SHA256 => Ok(MuState::Same),
        Some(sha) if sha == MU_PLUGIN_SHA256_BEFORE => Ok(MuState::Older),
        Some(sha) if sha.len() == 64 && sha.bytes().all(|b| b.is_ascii_hexdigit()) => {
            Ok(MuState::Differs)
        }
        _ => Err("mu_plugin_unchecked: the site's answer is not a fingerprint".to_owned()),
    }
}

/// The plugin in place: written when none is there, or ours before its audit line is, and
/// read back; the same one is left as it is; another one stops (`mu_plugin_differs`).
/// Answers `written` or `same`.
pub fn ensure_mu_plugin(runner: &mut impl Runner, spec: &SiteSpec) -> Result<&'static str, String> {
    match mu_state(runner, spec)? {
        MuState::Same => return Ok("same"),
        MuState::Differs => {
            return Err(format!(
                "mu_plugin_differs: another {} is in the site; it was left alone",
                mu_plugin_path(&spec.code)
            ))
        }
        MuState::None | MuState::Older => {}
    }
    let dir = mu_plugin_dir(&spec.code);
    let path = mu_plugin_path(&spec.code);
    runner
        .run_input(
            &as_site(spec, &["sh", "-c", WRITE, "sh", &dir, &path]),
            MU_PLUGIN.as_bytes(),
        )
        .map_err(|e| format!("mu_plugin_not_written: {e}"))?;
    let back = runner
        .run(&as_site(spec, &["sha256sum", &path]))
        .map_err(|e| format!("mu_plugin_not_written: read back: {e}"))?;
    if back.split_whitespace().next() != Some(MU_PLUGIN_SHA256) {
        return Err("mu_plugin_not_written: it reads back otherwise".to_owned());
    }
    Ok("written")
}

/// Read-only checks before anything is written: the site answers for `domain`, `login`
/// is one of its administrators, and the plugin is not another one.
pub fn check(
    runner: &mut impl Runner,
    spec: &SiteSpec,
    domain: &str,
    login: &str,
) -> Result<(), String> {
    let program = admin_program(login).ok_or("login_unusable: not a login this host makes")?;
    let home = runner
        .run(&wp(spec, &["option", "get", "home"]))
        .map_err(|e| format!("login_link_unchecked: home: {e}"))?;
    let want = format!("https://{domain}");
    if home.trim().trim_end_matches('/') != want {
        return Err(format!(
            "site_address_differs: {} does not answer for {domain}",
            spec.code
        ));
    }
    let said = runner
        .run(&wp(spec, &["eval", &program]))
        .map_err(|e| format!("login_link_unchecked: {login}: {e}"))?;
    match said.trim() {
        "admin" => {}
        "not_admin" => {
            return Err(format!(
                "login_not_admin: {login} is not an administrator of {domain}"
            ))
        }
        "no_such_login" => return Err(format!("login_unknown: {domain} has no {login}")),
        _ => return Err(format!("login_link_unchecked: {login}: an unknown answer")),
    }
    if mu_state(runner, spec)? == MuState::Differs {
        return Err(format!(
            "mu_plugin_differs: another {} is in the site; it was left alone",
            mu_plugin_path(&spec.code)
        ));
    }
    Ok(())
}

/// The link, made: the plugin in place, a token from this host's random source, its hash
/// kept by the site. Answers the whole link; no error carries the token (the site never
/// sees it).
pub fn issue(
    runner: &mut impl Runner,
    spec: &SiteSpec,
    domain: &str,
    login: &str,
) -> Result<String, String> {
    let program = mint_program(login).ok_or("login_unusable: not a login this host makes")?;
    ensure_mu_plugin(runner, spec)?;
    let token = token_from(&runner.random(4 * TOKEN_LEN)?)
        .ok_or("login_link_failed: not enough random bytes for a token")?;
    let hash = token_hash(&token).map_err(|e| format!("login_link_failed: {e}"))?;
    let said = runner
        .run_input(&wp(spec, &["eval", &program]), hash.as_bytes())
        .map_err(|e| format!("login_link_failed: {login}: {e}"))?;
    let said = said.trim();
    if said == "not_admin" {
        return Err(format!(
            "login_not_admin: {login} is not an administrator of {domain}"
        ));
    }
    let Some(home) = said.strip_prefix("issued ") else {
        return Err(format!("login_link_failed: {login}: the key was not kept"));
    };
    if home.trim_end_matches('/') != format!("https://{domain}") {
        return Err(format!(
            "site_address_differs: {} does not answer for {domain}",
            spec.code
        ));
    }
    Ok(link(domain, &token))
}

/// The site whose first name is `domain`, from the site records under `records`.
pub fn site_of(records: &Path, domain: &str) -> Result<SiteSpec, String> {
    let list = crate::sitecreatecmd::read_records(records)
        .ok_or_else(|| format!("site_unknown: {} could not be read", records.display()))?;
    let rec = list
        .iter()
        .find(|r| {
            r.get("hosts")
                .and_then(Value::as_str)
                .and_then(|h| h.split(',').next())
                .map(str::trim)
                == Some(domain)
        })
        .ok_or_else(|| format!("site_unknown: no site record names {domain} first"))?;
    aib_cloud::site::spec_from_record(rec).map_err(|e| format!("site_unknown: {e:?}"))
}

/// The first of the host's first administrators: the default login.
pub fn first_admin(site_admins: &Path) -> Result<String, String> {
    let text = fs::read_to_string(site_admins).ok();
    crate::siteidentity::admins(text.as_deref())
        .ok()
        .and_then(|a| a.into_iter().next())
        .map(|(_, login)| login)
        .ok_or_else(|| {
            format!(
                "login_unknown: no first administrator in {}",
                site_admins.display()
            )
        })
}

/// One link as an operation on the domain's target (an unfinished opening holds it back):
/// the checks under the lock change nothing, so a refusal leaves no journal; the plan has
/// the domain, the site and the login, never the link. `approval` is who stands behind it
/// ([`opstore::BY_LOCAL_ROOT`] on the host, [`opstore::BY_CUSTOMER_KEY`] for the
/// customer's own request).
pub fn issue_op<R: Runner>(
    place: &opstore::OpPlace,
    domain: &str,
    login: &str,
    paths: &HostPaths,
    runner: &mut R,
    approval: &str,
) -> Result<String, String> {
    let on = crate::sitecreatecmd::target(domain);
    opstore::run_op_prepared(
        place,
        COMMAND,
        &on,
        approval,
        crate::probe::unix_now(),
        // the runner goes through the prepared input: one closure holds it at a time
        move || {
            let spec = site_of(&paths.records, domain)?;
            check(runner, &spec, domain, login)?;
            let plan = json!({
                "command": COMMAND,
                "domain": domain,
                "site": spec.code,
                "login": login,
                "seconds": LINK_SECONDS,
            });
            Ok(Some((plan, (spec, runner))))
        },
        |_, (spec, runner): (SiteSpec, &mut R)| issue(runner, &spec, domain, login),
    )?
    .ok_or_else(|| "login_link_failed: nothing was issued".to_owned())
}

/// The login a customer's link is for: the first administrator the site's opening made
/// (its opening record, kept under [`HostPaths::opened`]), or for a site not opened that
/// way the host's first one ([`first_admin`]).
pub fn customer_login(paths: &HostPaths, code: &str) -> Result<String, String> {
    let kept = paths.opened.join(format!("{code}.json"));
    match fs::read_to_string(&kept) {
        Ok(text) => {
            let rec: Value = serde_json::from_str(&text)
                .map_err(|e| format!("login_unknown: {}: {e}", kept.display()))?;
            crate::sitecreatecmd::link_login(&rec)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => first_admin(&paths.site_admins),
        Err(e) => Err(format!("login_unknown: {}: {e}", kept.display())),
    }
}

/// The customer's `login-link` for their site `code` (Andy 11-12 04:3x): the link for the
/// site's first name and [`customer_login`], as an operation the customer key approves.
/// The site is the one the key's entry or the customer's record names, never a domain the
/// customer typed. Answers the whole link; the caller prints it alone.
pub fn customer_link<R: Runner>(
    place: &opstore::OpPlace,
    paths: &HostPaths,
    code: &str,
    runner: &mut R,
) -> Result<String, String> {
    if !aib_cloud::site::valid_code(code) {
        return Err(format!("site_unknown: {code:?} is not a site code"));
    }
    let path = paths.records.join(format!("{code}.json"));
    let rec: Value = fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .ok_or_else(|| format!("site_unknown: {} could not be read", path.display()))?;
    let spec =
        aib_cloud::site::spec_from_record(&rec).map_err(|e| format!("site_unknown: {e:?}"))?;
    if spec.code != code {
        return Err(format!("site_unknown: {} is not {code}'s", path.display()));
    }
    let domain = spec
        .hosts
        .first()
        .ok_or_else(|| format!("site_unknown: {code} has no name"))?;
    let login = customer_login(paths, code)?;
    if !usable_login(&login) {
        return Err("login_unusable: not a login this host makes".to_owned());
    }
    issue_op(
        place,
        domain,
        &login,
        paths,
        runner,
        opstore::BY_CUSTOMER_KEY,
    )
}

/// The words a signed link may end with; anything else is `login_link_failed`.
const SIGNED_CODES: [&str; 7] = [
    "login_not_admin",
    "login_unknown",
    "login_unusable",
    "site_address_differs",
    "site_unknown",
    "mu_plugin_differs",
    "mu_plugin_not_written",
];

/// The fixed word of an error of this module (the part before `:`); why stays on the host.
fn signed_code(e: &str) -> &'static str {
    let word = e.split(':').next().unwrap_or_default();
    SIGNED_CODES
        .iter()
        .find(|c| **c == word)
        .copied()
        .unwrap_or("login_link_failed")
}

/// A token's hash as a plan signs it: 64 of lower hex.
fn hash_ok(h: &str) -> bool {
    h.len() == 64
        && h.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The plan's hash kept by the site, as [`issue`] keeps a token's: the plugin in place, the same
/// [`mint_program`], the hash on standard input and never in an argument. No token is made: the
/// one this hash is of never comes to this host.
pub fn keep_hash(
    runner: &mut impl Runner,
    spec: &SiteSpec,
    domain: &str,
    login: &str,
    token_sha256: &str,
) -> Result<(), String> {
    let program = mint_program(login).ok_or("login_unusable: not a login of a site")?;
    if !hash_ok(token_sha256) {
        return Err("login_unusable: the plan's hash is not one".to_owned());
    }
    ensure_mu_plugin(runner, spec)?;
    let answer = runner
        .run_input(&wp(spec, &["eval", &program]), token_sha256.as_bytes())
        .map_err(|e| format!("login_link_failed: {login}: {e}"))?;
    let answer = answer.trim();
    if answer == "not_admin" {
        return Err(format!(
            "login_not_admin: {login} is not an administrator of {domain}"
        ));
    }
    let Some(kept) = answer.strip_prefix("issued ") else {
        return Err(format!("login_link_failed: {login}: the key was not kept"));
    };
    let want = format!("https://{domain}");
    if kept.trim_end_matches('/') != want {
        return Err(format!(
            "site_address_differs: {} does not answer for {domain}",
            spec.code
        ));
    }
    Ok(())
}

/// A signed link as an operation on the domain's target, approved by the customer's own
/// signature as the customer's `login-link` is ([`opstore::BY_CUSTOMER_KEY`]): the site whose
/// first name is `domain` must be root's `site`; [`check`] before anything is written (the
/// site's `home`, the login an administrator, the plugin not another one); then [`keep_hash`].
/// The journal has the domain, the site, the login and the seconds, never the hash.
#[allow(clippy::too_many_arguments)]
pub fn signed_op<R: Runner>(
    place: &opstore::OpPlace,
    paths: &HostPaths,
    runner: &mut R,
    site: &str,
    domain: &str,
    login: &str,
    token_sha256: &str,
    now: u64,
) -> Done {
    // refused before a journal is opened: a refusal holds nothing back
    if !proof::login_ok(login) || !hash_ok(token_sha256) {
        return Done::Failed("login_unusable");
    }
    let on = crate::sitecreatecmd::target(domain);
    // the owner's own signature stands behind it, as the customer key does for `login-link`
    let approval = opstore::BY_CUSTOMER_KEY;
    let kept = opstore::run_op_prepared(
        place,
        COMMAND,
        &on,
        approval,
        now,
        move || {
            let spec = site_of(&paths.records, domain)?;
            if spec.code != site {
                return Err(format!("site_unknown: {domain} is not {site}'s first name"));
            }
            check(runner, &spec, domain, login)?;
            let plan = json!({
                "command": COMMAND,
                "domain": domain,
                "site": spec.code,
                "login": login,
                "seconds": LINK_SECONDS,
            });
            Ok(Some((plan, (spec, runner))))
        },
        |_, (spec, runner): (SiteSpec, &mut R)| {
            keep_hash(runner, &spec, domain, login, token_sha256)
        },
    );
    match kept {
        Ok(Some(())) => Done::Succeeded(vec![
            ("domain", domain.to_owned()),
            ("expires_at", (now + u64::from(LINK_SECONDS)).to_string()),
        ]),
        Ok(None) => Done::Failed("login_link_failed"),
        Err(e) => Done::Failed(signed_code(&e)),
    }
}

/// A signed `login-link` plan on this host (root's worker, its signature, card and site
/// checked by [`crate::signedrun::check`]): the card asked again, then [`signed_op`] with the
/// plan's site, domain, login and hash.
pub fn signed_on_host(signed: &Signed, card: Option<&Planned>) -> Done {
    if crate::site_operation_worker::card_still(card).is_err() {
        return Done::Failed(crate::cardcall::CARD_STOPPED);
    }
    let Ok(place) = opstore::OpPlace::host() else {
        return Done::Failed("unavailable");
    };
    signed_op(
        &place,
        &HostPaths::host(),
        &mut crate::sitecreatecmd::HostRunner,
        signed.site(),
        signed.domain(),
        signed.login(),
        signed.token_sha256(),
        crate::probe::unix_now(),
    )
}

/// The most administrators `login-admins` lists.
pub const ADMINS_MAX: usize = 50;
/// The most characters of a display name listed.
pub const NAME_MAX: usize = 80;

/// Read-only: the site's users who can `manage_options`, at most [`ADMINS_MAX`] + 1 (one more
/// tells a longer list from one that long), each `admin` or `other`, its login, and its display
/// name in base64 (at most 400 bytes of it), tab between. `get_users` asks for the capability
/// (WordPress 5.9 and later) and each user is asked again.
pub fn admins_program() -> String {
    let n = ADMINS_MAX + 1;
    format!(
        "foreach (get_users(array('capability' => 'manage_options', 'number' => {n}, 'orderby' => 'login')) as $u) {{ echo (user_can($u, 'manage_options') ? 'admin' : 'other') . \"\\t\" . $u->user_login . \"\\t\" . base64_encode(substr((string) $u->display_name, 0, 400)) . \"\\n\"; }}"
    )
}

/// A character a name shown to a person may not carry: control, and the invisible ones that
/// turn or hide text.
fn hidden_char(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{061C}'
                | '\u{200B}'..='\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2060}'..='\u{2064}'
                | '\u{2066}'..='\u{2069}'
                | '\u{FEFF}'
                | '\u{FFFD}'
        )
}

/// A display name as it is listed: one line, blanks made single, no hidden characters, at most
/// [`NAME_MAX`] characters. Not base64, or empty: `login` stands in.
fn shown_name(b64: &str, login: &str) -> String {
    use base64::Engine as _;
    let raw = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .unwrap_or_default();
    let text = String::from_utf8_lossy(&raw);
    let kept: String = text
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| !hidden_char(*c))
        .collect();
    let name: String = kept
        .split(' ')
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(NAME_MAX)
        .collect();
    let name = name.trim_end().to_owned();
    if name.is_empty() {
        login.to_owned()
    } else {
        name
    }
}

/// The administrators listed, and whether there were more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Admins {
    pub list: Vec<(String, String)>,
    pub cut: bool,
}

/// What [`admins_program`] said, read: only `admin` rows, only logins of their shape. A line out
/// of shape and the list is not believed at all. `cut` when the site gave more rows than
/// [`ADMINS_MAX`] (it was asked for one more), whatever rows were left out after: the site was
/// not read to the end (aeb5c L1).
pub fn admins_read(said: &str) -> Result<Admins, String> {
    let mut list = Vec::new();
    let mut rows = 0usize;
    for line in said.lines() {
        let [is, login, name] = line.split('\t').collect::<Vec<_>>()[..] else {
            return Err("login_admins_unread: a line out of shape".to_owned());
        };
        let admin = match is {
            "admin" => true,
            "other" => false,
            _ => return Err("login_admins_unread: a line out of shape".to_owned()),
        };
        rows += 1;
        if !admin || !proof::login_ok(login) || list.len() == ADMINS_MAX {
            continue;
        }
        list.push((login.to_owned(), shown_name(name, login)));
    }
    Ok(Admins {
        list,
        cut: rows > ADMINS_MAX,
    })
}

/// Read-only, as the site's user through its own command line: [`admins_program`], read.
pub fn admins(runner: &mut impl Runner, spec: &SiteSpec) -> Result<Admins, String> {
    let said = runner
        .run(&wp(spec, &["eval", &admins_program()]))
        .map_err(|e| format!("login_admins_unread: {e}"))?;
    admins_read(&said)
}

/// The answer of `login-admins` (the module's head says its lines).
pub fn admins_answer(a: &Admins) -> String {
    let cut = if a.cut { "yes" } else { "no" };
    let mut out = format!("admins ok count={} cut={cut}\n", a.list.len());
    for (login, name) in &a.list {
        out.push_str(&format!("login {login} {name}\n"));
    }
    out
}

/// `site login-link <domain> [--login <user>]` on this host. Writing (a transient, and the
/// plugin when it is missing): run only as a reviewed, approved operation (see
/// [`opstore::BY_LOCAL_ROOT`]). Standard output is the link and nothing else.
pub fn cmd(args: &[String]) -> Result<u8, String> {
    let domain = args
        .first()
        .filter(|a| !a.starts_with("--"))
        .ok_or("needs <domain>")?;
    let domain = crate::sitecreatecmd::domain_arg(domain)?;
    let mut login = None;
    let mut it = args[1..].iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--login" => login = Some(it.next().ok_or("--login needs a user")?.clone()),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    let paths = HostPaths::host();
    let login = match login {
        Some(l) => l,
        None => first_admin(&paths.site_admins)?,
    };
    if !usable_login(&login) {
        return Err("login_unusable: not a login this host makes".to_owned());
    }
    let place = opstore::OpPlace::host()?;
    let url = issue_op(
        &place,
        &domain,
        &login,
        &paths,
        &mut crate::sitecreatecmd::HostRunner,
        opstore::BY_LOCAL_ROOT,
    )?;
    eprintln!("login link issued once for {login} on {domain} (one use, {LINK_SECONDS} s); the link is on standard output only");
    println!("{url}");
    Ok(0)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    const DOMAIN: &str = "new.example.test";

    fn spec() -> SiteSpec {
        SiteSpec::new(
            "s-lltest",
            131,
            41,
            &[DOMAIN],
            true,
            "zh_TW",
            aib_cloud::site::Limits::START,
        )
        .unwrap()
    }

    /// A site: its home, its users (login, administrator?), the plugin file, the transients.
    struct Wp {
        calls: Vec<String>,
        fed: Vec<(String, Vec<u8>)>,
        home: String,
        users: Vec<(String, bool)>,
        mu: Option<Vec<u8>>,
        /// what a write leaves (a disk that changes it): `None` keeps what was given
        mu_written_as: Option<Vec<u8>>,
        transients: BTreeMap<String, String>,
        /// what `sha256sum` says of the plugin instead of its own bytes' hash
        mu_sha: Option<String>,
    }

    impl Wp {
        fn new() -> Self {
            Wp {
                calls: Vec::new(),
                fed: Vec::new(),
                home: format!("https://{DOMAIN}"),
                users: vec![("ops".to_owned(), true), ("editor".to_owned(), false)],
                mu: None,
                mu_written_as: None,
                transients: BTreeMap::new(),
                mu_sha: None,
            }
        }

        fn sha_line(&self, path: &str) -> Option<String> {
            self.mu.as_ref().map(|b| {
                let sha = self.mu_sha.clone();
                let sha = sha.unwrap_or_else(|| opstore::sha256_hex(b).unwrap());
                format!("{sha}  {path}\n")
            })
        }

        fn user(&self, program: &str) -> Option<&(String, bool)> {
            self.users
                .iter()
                .find(|(l, _)| program.contains(&format!("get_user_by('login', '{l}')")))
        }
    }

    impl Runner for Wp {
        fn run(&mut self, argv: &[String]) -> Result<String, String> {
            let line = argv.join(" ");
            self.calls.push(line.clone());
            let last = argv.last().cloned().unwrap_or_default();
            if argv.iter().any(|a| a == LOOK) {
                return Ok(self.sha_line(&last).unwrap_or_else(|| "none\n".to_owned()));
            }
            if argv
                .get(argv.len().saturating_sub(2))
                .is_some_and(|a| a == "sha256sum")
            {
                return self.sha_line(&last).ok_or("no file".to_owned());
            }
            if line.ends_with("option get home") {
                return Ok(format!("{}\n", self.home));
            }
            if argv.iter().any(|a| a == "eval") && last.contains("get_users(") {
                use base64::Engine as _;
                let mut out = String::new();
                for (l, admin) in &self.users {
                    let is = if *admin { "admin" } else { "other" };
                    let name =
                        base64::engine::general_purpose::STANDARD.encode(format!("Name of {l}"));
                    out.push_str(&format!("{is}\t{l}\t{name}\n"));
                }
                return Ok(out);
            }
            if argv.iter().any(|a| a == "eval") {
                return Ok(match self.user(&last) {
                    None => "no_such_login\n",
                    Some((_, true)) => "admin\n",
                    Some((_, false)) => "not_admin\n",
                }
                .to_owned());
            }
            Ok(String::new())
        }

        fn run_input(&mut self, argv: &[String], input: &[u8]) -> Result<String, String> {
            let line = argv.join(" ");
            self.calls.push(line.clone());
            self.fed.push((line, input.to_vec()));
            if argv.iter().any(|a| a == WRITE) {
                self.mu_sha = None;
                self.mu = Some(self.mu_written_as.clone().unwrap_or_else(|| input.to_vec()));
                return Ok(String::new());
            }
            let program = argv.last().cloned().unwrap_or_default();
            let h = String::from_utf8_lossy(input).trim().to_owned();
            if h.len() != 64 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Ok("bad_input\n".to_owned());
            }
            match self.user(&program) {
                Some((l, true)) => {
                    let l = l.clone();
                    self.transients.insert(format!("ez2_otl_{h}"), l);
                    Ok(format!("issued {}/\n", self.home))
                }
                _ => Ok("not_admin\n".to_owned()),
            }
        }

        fn random(&mut self, n: usize) -> Result<Vec<u8>, String> {
            Ok((0..n)
                .map(|i| u8::try_from((i * 37 + 11) % 251).unwrap())
                .collect())
        }
    }

    fn token_of(url: &str) -> &str {
        url.strip_prefix(&format!("https://{DOMAIN}/?ez2_otl="))
            .unwrap()
    }

    /// The plugin in the repository is the reviewed one, byte for byte.
    #[test]
    fn the_mu_plugin_is_the_reviewed_one() {
        assert_eq!(
            opstore::sha256_hex(MU_PLUGIN.as_bytes()).unwrap(),
            MU_PLUGIN_SHA256
        );
        assert!(MU_PLUGIN.starts_with("<?php\n"));
        assert!(MU_PLUGIN.ends_with("}, 1);\n"));
    }

    /// The plugin logs in only an administrator, deletes the key before it logs in, and
    /// goes to the dashboard: a direct login, not a password reset.
    #[test]
    fn the_mu_plugin_logs_in_only_an_administrator_once() {
        let at = |s: &str| MU_PLUGIN.find(s).unwrap_or_else(|| panic!("{s}"));
        let shape = at("preg_match('/^[A-Za-z0-9]{43}$/', $t)");
        let hashed = at("$key = 'ez2_otl_' . hash('sha256', $t);");
        let deleted = at("if (!delete_transient($key)) { return; }");
        let admin = at("if (!$u || !user_can($u, 'manage_options')) { return; }");
        let cookie = at("wp_set_auth_cookie($u->ID, false, is_ssl());");
        let to = at("wp_safe_redirect(admin_url());");
        assert!(
            shape < hashed && hashed < deleted && deleted < admin && admin < cookie && cookie < to
        );
        for not in [
            "retrievepassword",
            "rp_key",
            "get_password_reset_key",
            "wp-login.php",
        ] {
            assert!(!MU_PLUGIN.contains(not), "{not}");
        }
    }

    #[test]
    fn tokens_are_even_and_43_long() {
        assert_eq!(token_from(&[0u8; 42]), None);
        let t = token_from(&(0u8..=255).collect::<Vec<_>>()).unwrap();
        assert_eq!(t.len(), TOKEN_LEN);
        assert!(t.bytes().all(|b| b.is_ascii_alphanumeric()));
        // bytes past the even cut are skipped, not folded onto the first letters
        assert_eq!(token_from(&[250u8; 200]), None);
    }

    /// The site gets the token's hash on standard input and nothing else: the token is in
    /// no argument, and the key it keeps is the hash of the token in the link.
    #[test]
    fn the_token_is_never_in_an_argument_and_the_site_gets_only_its_hash() {
        let mut site = Wp::new();
        let url = issue(&mut site, &spec(), DOMAIN, "ops").unwrap();
        let token = token_of(&url);
        assert_eq!(token.len(), TOKEN_LEN);
        assert!(token.bytes().all(|b| b.is_ascii_alphanumeric()));
        assert!(
            !site.calls.iter().any(|c| c.contains(token)),
            "the token in an argument"
        );
        assert!(!site
            .fed
            .iter()
            .any(|(_, i)| String::from_utf8_lossy(i).contains(token)));
        let key = format!("ez2_otl_{}", opstore::sha256_hex(token.as_bytes()).unwrap());
        assert_eq!(site.transients.get(&key).map(String::as_str), Some("ops"));
        assert_eq!(site.transients.len(), 1);
        // and the plugin was put in and read back
        assert_eq!(site.mu.as_deref(), Some(MU_PLUGIN.as_bytes()));
    }

    /// The program asks again for an administrator, keeps the key ten minutes and reads it
    /// back before it says `issued`.
    #[test]
    fn the_mint_program_checks_the_administrator_and_keeps_the_key_ten_minutes() {
        let p = mint_program("ops").unwrap();
        assert!(p.contains("stream_get_contents(STDIN)"));
        assert!(p.contains("preg_match('/^[0-9a-f]{64}$/', $h)"));
        assert!(p.contains("if (!$u || !user_can($u, 'manage_options')) {"));
        assert!(p.contains("set_transient($k, $u->ID, 600);"));
        let kept = p.find("set_transient(").unwrap();
        let back = p.find("(int) get_transient($k) !== (int) $u->ID").unwrap();
        let said = p.find("echo 'issued '").unwrap();
        assert!(kept < back && back < said);
        assert!(admin_program("ops")
            .unwrap()
            .contains("user_can($u, 'manage_options')"));
        let long = "a".repeat(61);
        for bad in ["", "O'x", "a b", "a');", "a\\b", long.as_str()] {
            assert!(mint_program(bad).is_none(), "{bad}");
            assert!(admin_program(bad).is_none(), "{bad}");
        }
        // a WordPress login's shape (the login card's), wider than the logins this host picks
        for good in ["Ops", "Ops.Admin@shop-1"] {
            assert!(mint_program(good).is_some(), "{good}");
            assert!(!usable_login(good), "{good}");
        }
    }

    /// Not an administrator: refused with a fixed code, before anything is written.
    #[test]
    fn a_login_that_is_not_an_administrator_is_refused_with_a_fixed_code() {
        let mut site = Wp::new();
        let err = check(&mut site, &spec(), DOMAIN, "editor").unwrap_err();
        assert!(err.starts_with("login_not_admin: "), "{err}");
        assert!(site.fed.is_empty() && site.transients.is_empty() && site.mu.is_none());
        let err = check(&mut site, &spec(), DOMAIN, "nobody").unwrap_err();
        assert!(err.starts_with("login_unknown: "), "{err}");
        // the mint itself refuses as well, with the same code
        let err = issue(&mut site, &spec(), DOMAIN, "editor").unwrap_err();
        assert!(err.starts_with("login_not_admin: "), "{err}");
        assert!(site.transients.is_empty());
        assert!(check(&mut Wp::new(), &spec(), DOMAIN, "ops").is_ok());
    }

    #[test]
    fn a_site_answering_for_another_address_gets_no_link() {
        let mut site = Wp::new();
        site.home = "https://other.example.test".to_owned();
        let err = check(&mut site, &spec(), DOMAIN, "ops").unwrap_err();
        assert!(err.starts_with("site_address_differs: "), "{err}");
        assert!(site.fed.is_empty());
        let err = issue(&mut site, &spec(), DOMAIN, "ops").unwrap_err();
        assert!(err.starts_with("site_address_differs: "), "{err}");
    }

    /// Another file of the plugin's name is left alone and nothing is issued.
    #[test]
    fn a_different_mu_plugin_is_left_alone() {
        let mut site = Wp::new();
        site.mu = Some(b"<?php // the customer's own\n".to_vec());
        let err = check(&mut site, &spec(), DOMAIN, "ops").unwrap_err();
        assert!(err.starts_with("mu_plugin_differs: "), "{err}");
        let err = issue(&mut site, &spec(), DOMAIN, "ops").unwrap_err();
        assert!(err.starts_with("mu_plugin_differs: "), "{err}");
        assert_eq!(
            site.mu.as_deref(),
            Some(&b"<?php // the customer's own\n"[..])
        );
        assert!(site.fed.is_empty() && site.transients.is_empty());
        // the same plugin is left as it is
        let mut site = Wp::new();
        site.mu = Some(MU_PLUGIN.as_bytes().to_vec());
        assert_eq!(ensure_mu_plugin(&mut site, &spec()).unwrap(), "same");
        assert!(site.fed.is_empty());
    }

    #[test]
    fn a_mu_plugin_that_reads_back_otherwise_stops() {
        let mut site = Wp::new();
        site.mu_written_as = Some(b"<?php\n".to_vec());
        let err = issue(&mut site, &spec(), DOMAIN, "ops").unwrap_err();
        assert!(err.starts_with("mu_plugin_not_written: "), "{err}");
        assert!(site.transients.is_empty());
        let mut site = Wp::new();
        assert_eq!(ensure_mu_plugin(&mut site, &spec()).unwrap(), "written");
        let (cmd, input) = &site.fed[0];
        assert!(
            cmd.starts_with("pct exec 131 -- sudo -u s-lltest sh -c "),
            "{cmd}"
        );
        assert!(cmd.ends_with(" sh /var/www/s-lltest/wp-content/mu-plugins /var/www/s-lltest/wp-content/mu-plugins/ez2-onetime-login.php"));
        assert_eq!(input, MU_PLUGIN.as_bytes());
    }

    /// An opened site's link is for the first administrator the identity made.
    #[test]
    fn the_opened_sites_link_is_for_the_first_administrator() {
        let rec = json!({ "admins": ["ops", "ops2"] });
        assert_eq!(crate::sitecreatecmd::link_login(&rec).unwrap(), "ops");
        // what the opening answers is the command, never a link (ebb36 L1)
        let next = crate::sitecreatecmd::login_link_next(DOMAIN, "ops");
        assert_eq!(
            next,
            "aib-cloud-host site login-link new.example.test --login ops"
        );
        assert!(!next.contains("ez2_otl") && !next.contains("https://"));
        for none in [json!({}), json!({ "admins": [] }), json!({ "admins": [7] })] {
            let err = crate::sitecreatecmd::link_login(&none).unwrap_err();
            assert!(err.starts_with("login_unknown: "), "{err}");
        }
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("aib-ll-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn place(d: &Path) -> opstore::OpPlace {
        fs::write(d.join("boot_id"), "0f0e0d0c-0b0a-4908-8706-050403020100\n").unwrap();
        let me = d.join("proc").join(std::process::id().to_string());
        fs::create_dir_all(&me).unwrap();
        let filler = (3..22).map(|i| i.to_string()).collect::<Vec<_>>().join(" ");
        fs::write(
            me.join("stat"),
            format!(
                "{} (aib-cloud-host) {filler} 4242 0 0\n",
                std::process::id()
            ),
        )
        .unwrap();
        fs::create_dir_all(d.join("ops")).unwrap();
        opstore::OpPlace {
            ops_dir: d.join("ops"),
            lock: opstore::LockPaths {
                lock: d.join("host.lock"),
                proc_root: d.join("proc"),
                boot_id: d.join("boot_id"),
            },
            fingerprint: "f".repeat(64),
        }
    }

    fn paths(d: &Path) -> HostPaths {
        fs::create_dir_all(d.join("records")).unwrap();
        let rec = aib_cloud::site::record(&spec(), "2026-11-11T00:00:00Z");
        fs::write(d.join("records").join("s-lltest.json"), rec.to_string()).unwrap();
        fs::write(d.join("site-admins"), "# first\nops@example.test\n").unwrap();
        HostPaths {
            creating: d.join("creating"),
            lxc_conf: d.join("lxc"),
            firewall: d.join("firewall"),
            secrets: d.join("secrets"),
            site_admins: d.join("site-admins"),
            setup: d.join("setup"),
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

    /// As an operation: the journal says a link was issued and never carries it; a refusal
    /// leaves no journal at all, so nothing is held back.
    #[test]
    fn the_journal_says_a_link_was_issued_and_never_carries_it() {
        let d = scratch("op");
        let place = place(&d);
        let paths = paths(&d);
        assert_eq!(first_admin(&paths.site_admins).unwrap(), "ops");
        let mut site = Wp::new();
        let err = issue_op(
            &place,
            DOMAIN,
            "editor",
            &paths,
            &mut site,
            opstore::BY_LOCAL_ROOT,
        )
        .unwrap_err();
        assert!(err.starts_with("login_not_admin: "), "{err}");
        assert_eq!(fs::read_dir(&place.ops_dir).unwrap().count(), 0);
        let err = issue_op(
            &place,
            "other.example.test",
            "ops",
            &paths,
            &mut site,
            opstore::BY_LOCAL_ROOT,
        )
        .unwrap_err();
        assert!(err.starts_with("site_unknown: "), "{err}");
        let url = issue_op(
            &place,
            DOMAIN,
            "ops",
            &paths,
            &mut site,
            opstore::BY_LOCAL_ROOT,
        )
        .unwrap();
        let token = token_of(&url).to_owned();
        let mut journals = String::new();
        for e in fs::read_dir(&place.ops_dir).unwrap() {
            journals.push_str(&fs::read_to_string(e.unwrap().path()).unwrap());
        }
        assert!(
            journals.contains(COMMAND) && journals.contains("\"verified\""),
            "{journals}"
        );
        assert!(!journals.contains(&token) && !journals.contains("ez2_otl"));
    }

    /// E1 N1 (Andy 11-12 04:3x): the customer's own request gets the link of the site its
    /// key reaches, for the administrator the opening made, approved by the customer key.
    #[test]
    fn a_customer_s_link_is_for_their_site_s_first_administrator() {
        let d = scratch("cust");
        let place = place(&d);
        let paths = paths(&d);
        // a site not opened by the customer: the host's first administrator
        assert_eq!(customer_login(&paths, "s-lltest").unwrap(), "ops");
        // an opened one: the first administrator its opening made, not the host's
        fs::create_dir_all(&paths.opened).unwrap();
        fs::write(
            paths.opened.join("s-lltest.json"),
            json!({ "admins": ["editor", "ops"] }).to_string(),
        )
        .unwrap();
        assert_eq!(customer_login(&paths, "s-lltest").unwrap(), "editor");
        let mut site = Wp::new();
        // `editor` is no administrator of the site: refused before anything is written
        let err = customer_link(&place, &paths, "s-lltest", &mut site).unwrap_err();
        assert!(err.starts_with("login_not_admin: "), "{err}");
        fs::write(
            paths.opened.join("s-lltest.json"),
            json!({ "admins": ["ops", "editor"] }).to_string(),
        )
        .unwrap();
        let url = customer_link(&place, &paths, "s-lltest", &mut site).unwrap();
        assert!(
            url.starts_with(&format!("https://{DOMAIN}/?ez2_otl=")),
            "{url}"
        );
        let mut journals = String::new();
        for e in fs::read_dir(&place.ops_dir).unwrap() {
            journals.push_str(&fs::read_to_string(e.unwrap().path()).unwrap());
        }
        assert!(
            journals.contains(opstore::BY_CUSTOMER_KEY) && journals.contains("\"verified\""),
            "{journals}"
        );
        assert!(!journals.contains(token_of(&url)));
        // a site with no record is no site
        let err = customer_link(&place, &paths, "s-none", &mut site).unwrap_err();
        assert!(err.starts_with("site_unknown: "), "{err}");
    }

    /// N3 (afb95 r4): the plugin writes one line once the key is taken, before it looks at the
    /// user, with the time, the login and what became of it; never the token or its hash.
    #[test]
    fn the_mu_plugin_writes_one_audit_line_without_the_token() {
        assert_eq!(MU_PLUGIN.matches("error_log(").count(), 1);
        let line = MU_PLUGIN
            .lines()
            .find(|l| l.contains("error_log("))
            .unwrap();
        for has in [
            "ez2-otl at=",
            "gmdate(",
            " login=",
            "$who",
            " outcome=",
            "$how",
        ] {
            assert!(line.contains(has), "reason: audit_has {has}");
        }
        for not in ["$t", "$key", "hash(", "$_GET", "$uid", "ez2_otl"] {
            assert!(!line.contains(not), "reason: audit_without {not}");
        }
        let at = |s: &str| MU_PLUGIN.find(s).unwrap_or_else(|| panic!("{s}"));
        let deleted = at("if (!delete_transient($key)) { return; }");
        let audit = at("error_log(");
        let admin = at("if (!$u || !user_can($u, 'manage_options')) { return; }");
        assert!(deleted < audit && audit < admin, "reason: audit_order");
        for word in ["'used'", "'refused-unknown'", "'refused-not-admin'"] {
            assert!(MU_PLUGIN.contains(word), "reason: outcome {word}");
        }
        // the login only in a login's letters: nothing a log line could be cut with
        assert!(
            MU_PLUGIN.contains("preg_replace('/[^A-Za-z0-9_.@-]/', '?', (string) $u->user_login)")
        );
    }

    /// Our plugin before its audit line is written over; another one is still left alone.
    #[test]
    fn an_older_reviewed_plugin_is_replaced() {
        assert_ne!(MU_PLUGIN_SHA256, MU_PLUGIN_SHA256_BEFORE);
        let mut site = Wp::new();
        site.mu = Some(b"<?php // the reviewed one before N3\n".to_vec());
        site.mu_sha = Some(MU_PLUGIN_SHA256_BEFORE.to_owned());
        assert_eq!(
            mu_state(&mut site, &spec()).unwrap(),
            MuState::Older,
            "reason: older_plugin_known"
        );
        assert!(check(&mut site, &spec(), DOMAIN, "ops").is_ok());
        assert_eq!(ensure_mu_plugin(&mut site, &spec()).unwrap(), "written");
        assert_eq!(site.mu.as_deref(), Some(MU_PLUGIN.as_bytes()));
        let mut site = Wp::new();
        site.mu = Some(b"<?php // another\n".to_vec());
        site.mu_sha = Some("c".repeat(64));
        assert_eq!(mu_state(&mut site, &spec()).unwrap(), MuState::Differs);
    }

    const PLAN_HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    /// SPEC-site-login-card r8 §七: a signed plan's hash is kept as the transient, given on
    /// standard input; it is in no argument, and no token is made for it.
    #[test]
    fn a_signed_login_keeps_the_plans_hash_on_standard_input() {
        let mut site = Wp::new();
        site.users.push(("Ops.Admin@shop-1".to_owned(), true));
        for login in ["ops", "Ops.Admin@shop-1"] {
            keep_hash(&mut site, &spec(), DOMAIN, login, PLAN_HASH)
                .unwrap_or_else(|e| panic!("reason: hash_kept {login}: {e}"));
            let key = format!("ez2_otl_{PLAN_HASH}");
            assert_eq!(site.transients.get(&key).map(String::as_str), Some(login));
        }
        assert_eq!(site.transients.len(), 1);
        assert!(
            !site.calls.iter().any(|c| c.contains(PLAN_HASH)),
            "reason: hash_in_argv"
        );
        let fed: Vec<_> = site
            .fed
            .iter()
            .filter(|(_, i)| i.as_slice() == PLAN_HASH.as_bytes())
            .collect();
        assert_eq!(fed.len(), 2, "reason: hash_on_stdin");
        assert!(fed.iter().all(|(c, _)| c.contains(" eval ")));
        assert_eq!(site.mu.as_deref(), Some(MU_PLUGIN.as_bytes()));
        // not an administrator, or a hash out of its shape: nothing kept
        let mut site = Wp::new();
        let err = keep_hash(&mut site, &spec(), DOMAIN, "editor", PLAN_HASH).unwrap_err();
        assert!(err.starts_with("login_not_admin: "), "{err}");
        let upper = PLAN_HASH.to_uppercase();
        let err = keep_hash(&mut site, &spec(), DOMAIN, "ops", &upper).unwrap_err();
        assert!(err.starts_with("login_unusable: "), "{err}");
        assert!(site.transients.is_empty());
        // the site answering for another address
        let mut site = Wp::new();
        site.home = "https://other.example.test".to_owned();
        let err = keep_hash(&mut site, &spec(), DOMAIN, "ops", PLAN_HASH).unwrap_err();
        assert!(err.starts_with("site_address_differs: "), "{err}");
    }

    /// The signed link as an operation: checked before anything is written (a refusal leaves no
    /// journal), journaled without the hash, the end said in Unix seconds.
    #[test]
    fn a_signed_login_is_journaled_without_the_hash() {
        let d = scratch("signed");
        let place = place(&d);
        let paths = paths(&d);
        let now = 1_800_000_000;
        let run = |site: &mut Wp, code: &str, login: &str, hash: &str| {
            signed_op(&place, &paths, site, code, DOMAIN, login, hash, now)
        };
        let upper = PLAN_HASH.to_uppercase();
        for (code, login, hash, want) in [
            ("s-lltest", "editor", PLAN_HASH, "login_not_admin"),
            ("s-lltest", "nobody", PLAN_HASH, "login_unknown"),
            ("s-other1", "ops", PLAN_HASH, "site_unknown"),
            ("s-lltest", "a b", PLAN_HASH, "login_unusable"),
            ("s-lltest", "ops", upper.as_str(), "login_unusable"),
        ] {
            let mut site = Wp::new();
            let done = run(&mut site, code, login, hash);
            assert_eq!(done, Done::Failed(want), "reason: {code} {login}");
            assert!(site.transients.is_empty());
        }
        let mut site = Wp::new();
        site.home = "https://other.example.test".to_owned();
        let done = run(&mut site, "s-lltest", "ops", PLAN_HASH);
        assert_eq!(done, Done::Failed("site_address_differs"));
        assert_eq!(fs::read_dir(&place.ops_dir).unwrap().count(), 0);
        let mut site = Wp::new();
        let done = run(&mut site, "s-lltest", "ops", PLAN_HASH);
        assert_eq!(
            done,
            Done::Succeeded(vec![
                ("domain", DOMAIN.to_owned()),
                ("expires_at", "1800000600".to_owned()),
            ])
        );
        let key = format!("ez2_otl_{PLAN_HASH}");
        assert_eq!(site.transients.get(&key).map(String::as_str), Some("ops"));
        let mut journals = String::new();
        for e in fs::read_dir(&place.ops_dir).unwrap() {
            journals.push_str(&fs::read_to_string(e.unwrap().path()).unwrap());
        }
        assert!(
            journals.contains(COMMAND) && journals.contains(opstore::BY_CUSTOMER_KEY),
            "{journals}"
        );
        assert!(!journals.contains(PLAN_HASH), "reason: hash_in_journal");
    }

    fn b64(s: &str) -> String {
        use base64::Engine as _;
        base64::engine::general_purpose::STANDARD.encode(s)
    }

    /// `login-admins`: only those who can manage the site, only logins of their shape, names one
    /// clean line each; at most fifty.
    #[test]
    fn the_admins_listed_are_those_who_manage_options_only() {
        let sixty = "a".repeat(60);
        let said = format!(
            "admin\tops\t{}\nother\teditor\t{}\nadmin\tOps.Admin@shop-1\t{}\nadmin\t{}\t{}\nadmin\t{sixty}\t\nadmin\tb ad\t{}\nadmin\tq'x\t{}\n",
            b64("Ops Person"),
            b64("Ed"),
            b64("A\u{202E}b\nc\t\u{200B}d"),
            "a".repeat(61),
            b64("too long"),
            b64("blank"),
            b64("quote"),
        );
        let a = admins_read(&said).unwrap();
        assert_eq!(
            a.list,
            [
                ("ops".to_owned(), "Ops Person".to_owned()),
                ("Ops.Admin@shop-1".to_owned(), "Ab c d".to_owned()),
                (sixty.clone(), sixty.clone()),
            ],
            "reason: admins_only"
        );
        assert!(!a.cut);
        assert_eq!(
            admins_answer(&a).lines().next(),
            Some("admins ok count=3 cut=no")
        );
        assert!(admins_answer(&a).contains("\nlogin ops Ops Person\n"));
        // the same bytes aibd's `site_login` test reads: neither end can change them alone
        let two = admins_read(&format!(
            "admin\tops\t{}\nadmin\tOps.Admin@shop-1\t{}\n",
            b64("Ops Person"),
            b64("管理員")
        ));
        assert_eq!(
            admins_answer(&two.unwrap()),
            include_str!("../fixtures/site-ops/login-admins.txt"),
            "reason: fixture_login_admins"
        );
        // a name is cut, a name of nothing but hidden characters is the login
        let long = format!("admin\tops\t{}\n", b64(&"x".repeat(200)));
        assert_eq!(
            admins_read(&long).unwrap().list[0].1.chars().count(),
            NAME_MAX
        );
        let none = format!("admin\tops\t{}\n", b64("\u{202E}\u{200B}"));
        assert_eq!(admins_read(&none).unwrap().list[0].1, "ops");
        // a line out of shape: the list is not believed
        for bad in ["admin\tops\n", "boss\tops\tx\n", "admin\tops\tx\ty\n"] {
            assert!(admins_read(bad).is_err(), "reason: shape {bad:?}");
        }
        // fifty, and fifty-one
        let rows = |n: usize| -> String {
            (0..n)
                .map(|i| format!("admin\tu{i}\t{}\n", b64("n")))
                .collect()
        };
        let fifty = admins_read(&rows(50)).unwrap();
        assert_eq!(
            (fifty.list.len(), fifty.cut),
            (50, false),
            "reason: fifty_not_cut"
        );
        let more = admins_read(&rows(51)).unwrap();
        assert_eq!(
            (more.list.len(), more.cut),
            (50, true),
            "reason: fifty_one_cut"
        );
        assert!(
            admins_answer(&more).starts_with("admins ok count=50 cut=yes\n"),
            "reason: fifty_one_said_cut"
        );
    }

    /// The site gave all it was asked for (fifty-one rows): the list is cut even when a row is
    /// left out, an `other` or a login out of shape (aeb5c L1). Fifty rows with one left out
    /// is the whole site.
    #[test]
    fn fifty_one_rows_are_a_cut_list_whatever_is_left_out() {
        let rows = |n: usize, odd: &str| -> String {
            let mut s: String = (0..n - 1)
                .map(|i| format!("admin\tu{i}\t{}\n", b64("n")))
                .collect();
            s.push_str(odd);
            s
        };
        for odd in ["other\teditor\tRWQ=\n", "admin\tb ad\tbg==\n"] {
            let full = admins_read(&rows(51, odd)).unwrap();
            assert_eq!(
                (full.list.len(), full.cut),
                (50, true),
                "reason: fifty_one_rows_cut {odd:?}"
            );
            let whole = admins_read(&rows(50, odd)).unwrap();
            assert_eq!(
                (whole.list.len(), whole.cut),
                (49, false),
                "reason: fifty_rows_whole {odd:?}"
            );
        }
    }

    /// Read only, as the site's user, through the site's own command line; the program asks
    /// for the capability and asks each user again.
    #[test]
    fn the_admins_are_read_as_the_site_without_writing() {
        let p = admins_program();
        assert!(
            p.contains("get_users(array('capability' => 'manage_options', 'number' => 51,"),
            "reason: asks_capability"
        );
        assert!(p.contains("user_can($u, 'manage_options') ? 'admin' : 'other'"));
        assert!(!p.contains("user_email") && !p.contains("->ID"));
        let mut site = Wp::new();
        let a = admins(&mut site, &spec()).unwrap();
        assert_eq!(a.list, [("ops".to_owned(), "Name of ops".to_owned())]);
        assert!(site.fed.is_empty() && site.transients.is_empty() && site.mu.is_none());
        assert!(
            site.calls[0].starts_with("pct exec 131 -- sudo -u s-lltest -H "),
            "{}",
            site.calls[0]
        );
    }
}
