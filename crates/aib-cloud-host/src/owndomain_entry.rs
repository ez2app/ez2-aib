//! An owner's own domain on the entry (6c, the part both ways share: DESIGN-owndomain-6c-shield
//! r1). Text only and one fetch: nothing here writes the entry's config, reloads Caddy or
//! touches a firewall — go-live ([`crate::sitelive::golive_entry`], plan A) and the sheets do.
//!
//! - [`reach_block`]: the one-time block that answers only `/.well-known/ez2-reach/<nonce>`
//!   and drops everything else (3e53b 6c M2: two `handle`s, so `abort` cannot run first).
//! - [`reach_ok`]: root fetches it back through the public DNS (no `--resolve`) for every name
//!   of the site (`www` too, 3e53b L11): the owner's records really reach the entry, or
//!   `dns_not_reaching`.
//! - [`own_site_block`]: the site block with the upstream's limits (3e53b 6c M3.1), never the
//!   platform's Cloudflare-only snippet.
//! - [`noncf_conn_limit`]: the host nft rule text for a per-address connection cap on 80 / 443
//!   from outside Cloudflare (M3.2) — generated and checked here, applied by no code.
//! - [`shield_findings`]: go-live step 0's look at `caddy adapt` JSON (plan A): every host's
//!   route reaches the guard first, as caddy v2.11.9 adapts `import ez2_cf_only` (fixtures in
//!   `testdata/caddy-adapt-v2.11.9`); a route with no host only drops the connection.

use std::time::Duration;

use aib_cloud::shield::{HealthPolicy, HEALTH_DIR};
use serde_json::Value;

/// The path the one-time file is answered on.
pub const REACH_PATH: &str = "/.well-known/ez2-reach/";
/// Most connections the entry opens to one own-domain site.
pub const UPSTREAM_MAX_CONNS: u32 = 32;
/// How long the entry waits to connect to the site.
pub const UPSTREAM_DIAL_SECS: u32 = 5;
/// How long the entry waits for the site's response headers.
pub const UPSTREAM_HEADER_SECS: u32 = 30;
/// Most connections one address outside Cloudflare may hold on 80 / 443 at once.
#[allow(dead_code)] // the second sheet's part (the connection limit): no caller in go-live
pub const NONCF_CONN_LIMIT: u32 = 64;

/// A fresh nonce: 128 bits as 32 lowercase hex.
pub fn nonce_hex(raw: [u8; 16]) -> String {
    raw.iter().map(|b| format!("{b:02x}")).collect()
}

fn nonce_ok(n: &str) -> bool {
    n.len() == 32
        && n.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The site's names: the domain alone, or the domain and `www.<domain>` (with_www), each a
/// domain (3e53b L11: every name the site will answer is checked, not the first only). A pair
/// whose first name already starts with `www.` is refused (f163c L1: `www.x` + `www.www.x`).
fn names_ok(names: &[String]) -> bool {
    match names {
        [d] => aib_cloud::edge::valid_domain(d),
        [d, w] => {
            aib_cloud::edge::valid_domain(d) && !d.starts_with("www.") && *w == format!("www.{d}")
        }
        _ => false,
    }
}

/// The one-time block: `http://<name>` for each of the site's names answers the nonce on its
/// path only.
pub fn reach_block(names: &[String], nonce: &str) -> Option<String> {
    if !names_ok(names) || !nonce_ok(nonce) {
        return None;
    }
    let hosts: Vec<String> = names.iter().map(|n| format!("http://{n}")).collect();
    Some(format!(
        "{} {{\n\thandle {REACH_PATH}{nonce} {{\n\t\trespond \"{nonce}\" 200\n\t}}\n\thandle {{\n\t\tabort\n\t}}\n}}\n",
        hosts.join(", ")
    ))
}

/// Gets a URL over plain http (the one-time file has no certificate yet).
pub trait GetHttp {
    fn get(&mut self, url: &str) -> Result<String, String>;
}

/// Root's `/usr/bin/curl`: empty environment, no ~/.curlrc, http only, no redirect, no proxy, small and bounded.
pub struct CurlHttp;

impl GetHttp for CurlHttp {
    fn get(&mut self, url: &str) -> Result<String, String> {
        // f163c L1: full path, empty environment but PATH (dns_check::curl_cmd)
        let mut cmd = crate::dns_check::curl_cmd();
        cmd.args([
            "-fsS",
            "--proto",
            "=http",
            "--noproxy",
            "*",
            "--max-time",
            "10",
            "--max-filesize",
            "256",
            url,
        ]);
        crate::probe::run_capture(&mut cmd, Duration::from_secs(15))
    }
}

/// The one-time file fetched back through the public DNS says the nonce, for every name of
/// the site (3e53b L11: a `www` not pointed here would go live without a certificate): the
/// owner's records reach this entry. Anything else (no answer, another body, a redirect, one
/// name of two) = `dns_not_reaching`; the names after a failed one are not fetched.
pub fn reach_ok(get: &mut dyn GetHttp, names: &[String], nonce: &str) -> Result<(), &'static str> {
    if !names_ok(names) || !nonce_ok(nonce) {
        return Err("dns_not_reaching");
    }
    for n in names {
        match get.get(&format!("http://{n}{REACH_PATH}{nonce}")) {
            Ok(body) if body.trim_end() == nonce => {}
            _ => return Err("dns_not_reaching"),
        }
    }
    Ok(())
}

/// An own domain's site block: its names, the upstream with its limits; never the platform's
/// Cloudflare-only snippet (its visitors come straight).
pub fn own_site_block(code: &str, names: &[String], upstream: &str) -> Option<String> {
    let ip: std::net::Ipv4Addr = upstream.parse().ok()?;
    if !aib_cloud::site::valid_code(code)
        || names.is_empty()
        || names.len() > 2
        || !names.iter().all(|n| aib_cloud::edge::valid_domain(n))
        || !ip.is_private()
    {
        return None;
    }
    Some(format!(
        "# site:{code}\n{} {{\n\timport ez2_whitelabel\n\treverse_proxy {ip}:80 {{\n\t\ttransport http {{\n\t\t\tdial_timeout {UPSTREAM_DIAL_SECS}s\n\t\t\tresponse_header_timeout {UPSTREAM_HEADER_SECS}s\n\t\t\tmax_conns_per_host {UPSTREAM_MAX_CONNS}\n\t\t}}\n\t}}\n}}\n",
        names.join(", ")
    ))
}

/// The nft rule text: on 80 / 443, a source outside Cloudflare's ranges holding more than
/// [`NONCF_CONN_LIMIT`] connections is dropped; Cloudflare's ranges are not counted (it is
/// one big source). Text only; `None` for a list that is not IPv4 CIDRs.
#[allow(dead_code)] // the second sheet's part (the connection limit): no caller in go-live
pub fn noncf_conn_limit(cf_v4: &[String]) -> Option<String> {
    if cf_v4.is_empty() {
        return None;
    }
    for r in cf_v4 {
        let (a, len) = r.split_once('/')?;
        a.parse::<std::net::Ipv4Addr>().ok()?;
        len.parse::<u8>().ok().filter(|l| (8..=32).contains(l))?;
    }
    Some(format!(
        "tcp dport {{ 80, 443 }} ip saddr != {{ {} }} ct state new meter ez2_noncf {{ ip saddr ct count over {NONCF_CONN_LIMIT} }} drop\n",
        cf_v4.join(", ")
    ))
}

fn walk<'a>(v: &'a Value, out: &mut Vec<&'a Value>) {
    out.push(v);
    match v {
        Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
        Value::Object(o) => o.values().for_each(|x| walk(x, out)),
        _ => {}
    }
}

/// Handlers that never answer a request: they may come before the guard.
const QUIET_HANDLERS: [&str; 3] = ["headers", "vars", "encode"];

/// The guard as `caddy adapt` writes `import ez2_cf_only` (caddy v2.11.9, 90856 12-02): a
/// subroute whose first route is `not remote_ip <BUILTIN_V4> <LOOPBACK>` → abort, nothing else
/// on it: the ranges in the snippet's order, as adapt keeps them (ebab8 13:14 甲, f163c 13:14
/// 1: the entry's own loopback is in the snippet, so the guard Caddy reads holds it too).
fn is_guard(h: &Value) -> bool {
    let cf: Vec<Value> = aib_cloud::cfonly::BUILTIN_V4
        .iter()
        .chain(aib_cloud::site::LOOPBACK.iter())
        .map(|r| Value::from(*r))
        .collect();
    guard_of(h, cf)
}

/// A subroute whose first route is `not remote_ip <ranges>` → abort, nothing else on it.
fn guard_of(h: &Value, ranges: Vec<Value>) -> bool {
    let want = serde_json::json!({
        "handle": [{"abort": true, "handler": "static_response"}],
        "match": [{"not": [{"remote_ip": {"ranges": ranges}}]}]
    });
    h.get("handler").and_then(Value::as_str) == Some("subroute")
        && h.get("routes")
            .and_then(Value::as_array)
            .and_then(|r| r.first())
            == Some(&want)
}

/// The health guard as adapt writes `import ez2_health_src`: [`guard_of`] the policy's
/// addresses, in its order.
fn is_health_guard(h: &Value, p: &HealthPolicy) -> bool {
    guard_of(
        h,
        p.sources.iter().map(|s| Value::from(s.as_str())).collect(),
    )
}

/// The health route as Caddy reads the guarded health block (ebab8 13:14 乙; the six handlers
/// 90856 adapted from R5B 12-02): it reaches the health guard before anything that could
/// answer, and everything in it is one of those handlers: `headers`, `encode`, `vars` with the
/// root [`HEALTH_DIR`], `rewrite` stripping `/.well-known` only, `file_server` with no listing,
/// a 404 (or the guard's abort); its only path matcher is the one health path and its only
/// address matcher the policy's. Anything else: not the health route.
fn health_route_ok(route: &Value, p: &HealthPolicy) -> bool {
    if !guarded_route_by(route, &|h| is_health_guard(h, p)) {
        return false;
    }
    let mut all = Vec::new();
    walk(route, &mut all);
    let sources: Vec<Value> = p.sources.iter().map(|s| Value::from(s.as_str())).collect();
    let path = serde_json::json!([HEALTH_PATH]);
    all.iter().all(|v| {
        let Some(o) = v.as_object() else {
            return true;
        };
        let handler_ok = match o.get("handler").and_then(Value::as_str) {
            None | Some("subroute" | "headers" | "encode") => true,
            Some("vars") => o.len() == 2 && o.get("root") == Some(&Value::from(HEALTH_DIR)),
            Some("rewrite") => {
                o.len() == 2 && o.get("strip_path_prefix") == Some(&Value::from("/.well-known"))
            }
            Some("file_server") => !o.contains_key("browse"),
            Some("static_response") => {
                (o.len() == 2 && o.get("abort") == Some(&Value::Bool(true)))
                    || (o.len() == 2 && o.get("status_code") == Some(&Value::from(404)))
            }
            Some(_) => false,
        };
        let root_ok = o.get("root").is_none_or(|r| r.as_str() == Some(HEALTH_DIR));
        let path_ok = o.get("path").is_none_or(|x| *x == path);
        let ip_ok = o
            .get("remote_ip")
            .is_none_or(|r| r.get("ranges") == Some(&Value::Array(sources.clone())));
        // f163c nit: matchers only of the kinds above (host, the path, the readers' `not`)
        let match_ok = o
            .get("match")
            .is_none_or(|m| m.as_array().is_some_and(|ms| ms.iter().all(matcher_ok)));
        handler_ok && root_ok && path_ok && ip_ok && match_ok
    })
}

/// A matcher set the health route may hold: `host`, `path`, or a `not` of `remote_ip` only;
/// `expression`, `query`, a `not` of anything else and every other kind are refused.
fn matcher_ok(m: &Value) -> bool {
    m.as_object().is_some_and(|o| {
        o.iter().all(|(k, v)| match k.as_str() {
            "host" | "path" => true,
            "not" => v.as_array().is_some_and(|n| {
                n.iter().all(|x| {
                    x.as_object()
                        .is_some_and(|xo| xo.len() == 1 && xo.contains_key("remote_ip"))
                })
            }),
            _ => false,
        })
    })
}

/// The one path the health block answers.
const HEALTH_PATH: &str = "/.well-known/ez2-health-*.json";

/// A host's route reaches the guard before anything that could answer: one subroute, its
/// routes in order with no matcher of their own, only quiet handlers until the guard.
fn guarded_route(route: &Value) -> bool {
    guarded_route_by(route, &is_guard)
}

/// [`guarded_route`] with the guard told by `guard`.
fn guarded_route_by(route: &Value, guard: &dyn Fn(&Value) -> bool) -> bool {
    let is_guard = guard;
    let only_host = route
        .get("match")
        .and_then(Value::as_array)
        .is_some_and(|m| {
            m.len() == 1
                && m[0]
                    .as_object()
                    .is_some_and(|o| o.len() == 1 && o.contains_key("host"))
        });
    let Some([sub]) = route
        .get("handle")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
    else {
        return false;
    };
    if !only_host || sub.get("handler").and_then(Value::as_str) != Some("subroute") {
        return false;
    }
    for r in sub
        .get("routes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if r.get("match").is_some() {
            return false;
        }
        for h in r
            .get("handle")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if is_guard(h) {
                return true;
            }
            let quiet = h
                .get("handler")
                .and_then(Value::as_str)
                .is_some_and(|n| QUIET_HANDLERS.contains(&n));
            if !quiet {
                return false;
            }
        }
    }
    false
}

/// A route with no host only drops the connection (the catch-all), nothing else.
fn abort_only(route: &Value) -> bool {
    let abort = serde_json::json!({"abort": true, "handler": "static_response"});
    if route.get("match").is_some() {
        return false;
    }
    match route
        .get("handle")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
    {
        Some([h]) if *h == abort => true,
        Some([h]) => {
            h.get("handler").and_then(Value::as_str) == Some("subroute")
                && h.get("routes").and_then(Value::as_array).is_some_and(|rs| {
                    !rs.is_empty()
                        && rs.iter().all(|r| {
                            r.get("match").is_none()
                                && r.get("handle").and_then(Value::as_array).map(Vec::as_slice)
                                    == Some(&[abort.clone()][..])
                        })
                })
        }
        _ => false,
    }
}

/// Go-live step 0 on `caddy adapt` JSON (plan A): what keeps the platform's blocks from being
/// only Cloudflare's, as Caddy itself reads the file. Empty = guarded. 3e53b 6c L1: a
/// `proxy_protocol` listener wrapper, `trusted_proxies` anywhere or a `client_ip` matcher
/// makes the source address forgeable or reinterpreted. Then every route of every server:
/// a host's route (unless every name on it is in `exempt_hosts`, the live own domains'
/// names) must reach the guard first ([`guarded_route`], `route <names> not_guarded`); a
/// route with no host may only drop the connection (`route unhosted answers`).
#[cfg(test)]
pub fn shield_findings(adapted: &Value, exempt_hosts: &[String]) -> Vec<String> {
    shield_findings_with(adapted, exempt_hosts, None)
}

/// [`shield_findings`] with the host's health policy: the route whose only name is the
/// policy's must be [`health_route_ok`] (`route <name> health_not_guarded`), never the
/// platform guard's shape and never left out. No policy: that route is a platform route.
pub fn shield_findings_with(
    adapted: &Value,
    exempt_hosts: &[String],
    health: Option<&HealthPolicy>,
) -> Vec<String> {
    let mut all = Vec::new();
    walk(adapted, &mut all);
    let mut out = Vec::new();
    if all
        .iter()
        .any(|v| v.get("wrapper").and_then(Value::as_str) == Some("proxy_protocol"))
    {
        out.push("proxy_protocol".to_owned());
    }
    if all.iter().any(|v| v.get("trusted_proxies").is_some()) {
        out.push("trusted_proxies".to_owned());
    }
    if all.iter().any(|v| v.get("client_ip").is_some()) {
        out.push("client_ip".to_owned());
    }
    let Some(servers) = adapted
        .pointer("/apps/http/servers")
        .and_then(Value::as_object)
        .filter(|s| !s.is_empty())
    else {
        out.push("no_http_servers".to_owned());
        return out;
    };
    for server in servers.values() {
        for route in server
            .get("routes")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let hosts: Vec<&str> = route
                .get("match")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|m| m.get("host").and_then(Value::as_array))
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            if hosts.is_empty() {
                if !abort_only(route) {
                    out.push("route unhosted answers".to_owned());
                }
                continue;
            }
            if let Some(p) = health.filter(|p| hosts == [p.name.as_str()]) {
                if !health_route_ok(route, p) {
                    out.push(format!("route {} health_not_guarded", p.name));
                }
                continue;
            }
            if hosts.iter().all(|h| exempt_hosts.iter().any(|e| e == h)) {
                continue;
            }
            if !guarded_route(route) {
                out.push(format!("route {} not_guarded", hosts.join(",")));
            }
        }
    }
    out
}

/// The entry's catch-all (DESIGN 6c §2.5, 3e53b L3): a Host no site names gets its
/// connection dropped, never another site's page or a default one. Last in the file, after
/// any one-time block; no `tls internal` (a name without a certificate fails the handshake).
#[allow(dead_code)] // go-live checks the catch-all with shield::findings; this one has no caller
pub const CATCHALL_BLOCK: &str = aib_cloud::shield::CATCHALL_BLOCK;

/// The catch-all is the file's last site block, there once, with no response of its own, and
/// `tls internal` appears nowhere in the whole file (f163c L3); `false` for anything else.
#[allow(dead_code)] // go-live checks the catch-all with shield::findings; this one has no caller
pub fn catchall_last(caddyfile: &str) -> bool {
    caddyfile.matches(CATCHALL_BLOCK).count() == 1
        && caddyfile.trim_end().ends_with(CATCHALL_BLOCK.trim_end())
        && !caddyfile.contains("tls internal")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const N: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn the_reach_block_answers_its_path_and_drops_the_rest() {
        let b = reach_block(&one("own.example"), N).unwrap();
        assert_eq!(
            b,
            format!("http://own.example {{\n\thandle /.well-known/ez2-reach/{N} {{\n\t\trespond \"{N}\" 200\n\t}}\n\thandle {{\n\t\tabort\n\t}}\n}}\n"),
            "reason: reach_block_shape"
        );
        // M2: abort only inside its own handle, after the nonce's
        let at_respond = b.find("respond").unwrap();
        let at_abort = b.find("abort").unwrap();
        assert!(at_respond < at_abort, "reason: reach_respond_first");
        assert!(!b.contains("\tabort\n}"), "reason: reach_no_bare_abort");
        for (d, n) in [
            ("own.example\n{", N),
            ("own.example", "0123"),
            ("own.example", "0123456789ABCDEF0123456789ABCDEF"),
            ("own.example", "0123456789abcdef0123456789abcdeg"),
        ] {
            assert_eq!(
                reach_block(&one(d), n),
                None,
                "reason: reach_block_refused {d:?} {n}"
            );
        }
        assert_eq!(nonce_hex([0xab; 16]), "ab".repeat(16));
    }

    struct Answer(Result<String, String>, Vec<String>);
    impl GetHttp for Answer {
        fn get(&mut self, url: &str) -> Result<String, String> {
            self.1.push(url.to_owned());
            self.0.clone()
        }
    }

    #[test]
    fn reach_is_only_the_nonce_back() {
        let mut ok = Answer(Ok(format!("{N}\n")), Vec::new());
        assert_eq!(
            reach_ok(&mut ok, &one("own.example"), N),
            Ok(()),
            "reason: reach_ok"
        );
        assert_eq!(
            ok.1,
            [format!("http://own.example/.well-known/ez2-reach/{N}")],
            "reason: reach_url"
        );
        for body in [
            Ok("".to_owned()),
            Ok("ffffffffffffffffffffffffffffffff".to_owned()),
            Ok(format!("<html>{N}</html>")),
            Err("curl: (6) Could not resolve host".to_owned()),
        ] {
            let mut a = Answer(body.clone(), Vec::new());
            assert_eq!(
                reach_ok(&mut a, &one("own.example"), N),
                Err("dns_not_reaching"),
                "reason: reach_not {body:?}"
            );
        }
        let mut never = Answer(Ok(N.to_owned()), Vec::new());
        assert_eq!(
            reach_ok(&mut never, &one("own.example/x"), N),
            Err("dns_not_reaching")
        );
        assert!(never.1.is_empty(), "reason: reach_bad_name_not_fetched");
    }

    fn one(d: &str) -> Vec<String> {
        vec![d.to_owned()]
    }

    /// Answers by URL: the names listed answer the nonce, any other is not reached.
    struct ByName(Vec<&'static str>, Vec<String>);
    impl GetHttp for ByName {
        fn get(&mut self, url: &str) -> Result<String, String> {
            self.1.push(url.to_owned());
            let host = url.trim_start_matches("http://").split('/').next().unwrap();
            if self.0.contains(&host) {
                Ok(format!("{N}\n"))
            } else {
                Err("curl: (7) Failed to connect".to_owned())
            }
        }
    }

    /// 3e53b L11 (ebab8 06:54): with_www checks both names, the block listens on both.
    #[test]
    fn with_www_both_names_are_fetched_back() {
        let both = vec!["own.example".to_owned(), "www.own.example".to_owned()];
        let b = reach_block(&both, N).unwrap();
        assert!(
            b.starts_with("http://own.example, http://www.own.example {\n"),
            "reason: reach_block_both_names {b}"
        );
        let mut ok = ByName(vec!["own.example", "www.own.example"], Vec::new());
        assert_eq!(reach_ok(&mut ok, &both, N), Ok(()), "reason: reach_both_ok");
        assert_eq!(
            ok.1,
            [
                format!("http://own.example/.well-known/ez2-reach/{N}"),
                format!("http://www.own.example/.well-known/ez2-reach/{N}"),
            ],
            "reason: reach_both_fetched"
        );
        // www not pointed here: the main name alone is not enough
        let mut main_only = ByName(vec!["own.example"], Vec::new());
        assert_eq!(
            reach_ok(&mut main_only, &both, N),
            Err("dns_not_reaching"),
            "reason: reach_www_not_reaching"
        );
        // only the domain and its own www, two at most
        for names in [
            vec![],
            vec!["own.example".to_owned(), "shop.own.example".to_owned()],
            vec!["www.own.example".to_owned(), "own.example".to_owned()],
            vec![
                "own.example".to_owned(),
                "www.own.example".to_owned(),
                "www.www.own.example".to_owned(),
            ],
            vec![
                "www.own.example".to_owned(),
                "www.www.own.example".to_owned(),
            ],
        ] {
            assert_eq!(
                reach_block(&names, N),
                None,
                "reason: reach_names_refused {names:?}"
            );
            let mut never = ByName(vec!["own.example", "www.own.example"], Vec::new());
            assert_eq!(reach_ok(&mut never, &names, N), Err("dns_not_reaching"));
            assert!(
                never.1.is_empty(),
                "reason: reach_bad_names_not_fetched {names:?}"
            );
        }
    }

    /// 3e53b L3: the catch-all only drops, and only last.
    #[test]
    fn the_catch_all_drops_unknown_hosts_and_comes_last() {
        assert!(CATCHALL_BLOCK.contains(":80, :443 {\n\tabort\n}"));
        assert!(!CATCHALL_BLOCK.contains("respond") && !CATCHALL_BLOCK.contains("reverse_proxy"));
        let site = own_site_block("abcdefgh", &one("own.example"), "10.0.0.5").unwrap();
        let reach = reach_block(&one("new.example"), N).unwrap();
        let good = format!("{site}{reach}{CATCHALL_BLOCK}");
        assert!(catchall_last(&good), "reason: catchall_last_ok");
        for (bad, why) in [
            (
                format!("{site}{CATCHALL_BLOCK}{reach}"),
                "catchall_not_last",
            ),
            (format!("{site}{reach}"), "catchall_missing"),
            (
                format!("{CATCHALL_BLOCK}{site}{CATCHALL_BLOCK}"),
                "catchall_twice",
            ),
            (
                format!("{site}tls internal\n{CATCHALL_BLOCK}"),
                "catchall_tls_internal",
            ),
        ] {
            assert!(!catchall_last(&bad), "reason: {why}");
        }
    }

    #[test]
    fn an_own_site_block_carries_its_limits_and_no_cf_snippet() {
        let names = vec!["own.example".to_owned(), "www.own.example".to_owned()];
        let b = own_site_block("s-abcdef", &names, "10.77.0.17").unwrap();
        assert!(
            b.starts_with("# site:s-abcdef\nown.example, www.own.example {\n"),
            "reason: own_block_head"
        );
        for want in [
            "max_conns_per_host 32",
            "dial_timeout 5s",
            "response_header_timeout 30s",
            "reverse_proxy 10.77.0.17:80",
        ] {
            assert!(b.contains(want), "reason: own_block_limit {want}");
        }
        assert!(!b.contains("ez2_cf_only"), "reason: own_block_no_cf_only");
        for (code, ns, up) in [
            ("s-abcdef", vec![], "10.77.0.17"),
            (
                "s-abcdef",
                vec!["a.example", "b.example", "c.example"],
                "10.77.0.17",
            ),
            ("s-abcdef", vec!["own.example"], "203.0.113.7"),
            ("../x", vec!["own.example"], "10.77.0.17"),
            ("s-abcdef", vec!["own.example {"], "10.77.0.17"),
        ] {
            let ns: Vec<String> = ns.into_iter().map(str::to_owned).collect();
            assert_eq!(
                own_site_block(code, &ns, up),
                None,
                "reason: own_block_refused {code} {ns:?} {up}"
            );
        }
    }

    #[test]
    fn the_noncf_cap_is_text_for_v4_ranges_only() {
        let r = noncf_conn_limit(&["173.245.48.0/20".to_owned(), "103.21.244.0/22".to_owned()]) // ip-literal-ok: Cloudflare 官方 ips-v4
            .unwrap();
        assert_eq!(
            r,
            "tcp dport { 80, 443 } ip saddr != { 173.245.48.0/20, 103.21.244.0/22 } ct state new meter ez2_noncf { ip saddr ct count over 64 } drop\n", // ip-literal-ok: Cloudflare 官方 ips-v4
            "reason: noncf_rule"
        );
        for bad in [
            vec![],
            vec!["173.245.48.0".to_owned()], // ip-literal-ok: Cloudflare 官方 ips-v4
            vec!["2400:cb00::/32".to_owned()], // ip-literal-ok: 故意的壞值(IPv6 段,只收 IPv4)
            vec!["173.245.48.0/40".to_owned()], // ip-literal-ok: Cloudflare 官方 ips-v4
            vec!["173.245.48.0/20 } accept".to_owned()], // ip-literal-ok: Cloudflare 官方 ips-v4
        ] {
            assert_eq!(
                noncf_conn_limit(&bad),
                None,
                "reason: noncf_refused {bad:?}"
            );
        }
    }

    /// A fixture from `testdata/caddy-adapt-v2.11.9` as caddy v2.11.9 wrote it (90856 13:34,
    /// the snippet with the loopback): each `"__CF_RANGES__"` element stands for Cloudflare's
    /// fifteen ranges in BUILTIN_V4's order (the repo keeps no third-party address in JSON);
    /// everything else, the loopback's two ranges included, is Caddy's own text.
    fn adapted(name: &str) -> Value {
        let text = match name {
            "1" => include_str!("../testdata/caddy-adapt-v2.11.9/1-platform-guarded.json"),
            "2" => include_str!("../testdata/caddy-adapt-v2.11.9/2-own-domain-reach-catchall.json"),
            _ => include_str!("../testdata/caddy-adapt-v2.11.9/3-wildcard-guarded.json"),
        };
        let cf = serde_json::to_string(&aib_cloud::cfonly::BUILTIN_V4).unwrap();
        let cf = cf.trim_start_matches('[').trim_end_matches(']');
        serde_json::from_str(&text.replace("\"__CF_RANGES__\"", cf)).unwrap()
    }

    /// Every guard's `remote_ip` ranges in the fixture.
    fn fixture_ranges(v: &Value) -> Vec<Vec<String>> {
        let mut all = Vec::new();
        walk(v, &mut all);
        all.iter()
            .filter_map(|x| x.pointer("/remote_ip/ranges").and_then(Value::as_array))
            .map(|r| {
                r.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .collect()
    }

    /// The fixture with every guard's ranges set to `ranges`.
    fn adapted_with(name: &str, ranges: &[String]) -> Value {
        fn set(v: &mut Value, ranges: &[String]) {
            match v {
                Value::Object(o) => {
                    if let Some(r) = o.get_mut("remote_ip").and_then(|r| r.get_mut("ranges")) {
                        *r = serde_json::json!(ranges);
                    }
                    o.values_mut().for_each(|x| set(x, ranges));
                }
                Value::Array(a) => a.iter_mut().for_each(|x| set(x, ranges)),
                _ => {}
            }
        }
        let mut v = adapted(name);
        set(&mut v, ranges);
        v
    }

    /// (ebab8 13:14 甲, f163c 13:14 1 / 13:29 M1, 3e53b 13:33) Caddy's own reading of the
    /// snippet with the entry's loopback holds Cloudflare's ranges then 127.0.0.1/32 and
    /// ::1/128, word for word and in order, checked against the constants (not the snippet's
    /// text, so a snippet and a check wrong the same way cannot both pass); that is the guard;
    /// Cloudflare's ranges alone, or one private range more, are not.
    #[test]
    fn step0_reads_the_snippet_with_the_loopback_as_the_guard() {
        let want: Vec<String> = aib_cloud::cfonly::BUILTIN_V4
            .iter()
            .chain(["127.0.0.1/32", "::1/128"].iter())
            .map(|s| (*s).to_owned())
            .collect();
        for name in ["1", "2", "3"] {
            let got = fixture_ranges(&adapted(name));
            assert!(
                !got.is_empty() && got.iter().all(|r| *r == want),
                "reason: step0_fixture_is_caddys_loopback_guard {name} {got:?}"
            );
        }
        assert_eq!(
            shield_findings(&adapted("1"), &[]),
            Vec::<String>::new(),
            "reason: step0_loopback_guard_read"
        );
        let cf_only: Vec<String> = want[..want.len() - 2].to_vec();
        let mut wider = want.clone();
        wider.push("10.0.0.0/8".to_owned());
        for (why, ranges) in [("cf_only", cf_only), ("private_more", wider)] {
            assert!(
                !shield_findings(&adapted_with("1", &ranges), &[]).is_empty(),
                "reason: step0_other_ranges_not_the_guard {why}"
            );
        }
    }

    const GUARD: &str = "/apps/http/servers/srv0/routes/0/handle/0/routes/0/handle/1";

    /// Plan A step 0 on Caddy's own reading (caddy v2.11.9 adapt of the block functions'
    /// output): the three platform shapes, a live own domain left out, a wildcard name.
    #[test]
    fn step0_reads_the_guard_as_caddy_adapts_it() {
        assert_eq!(
            shield_findings(&adapted("1"), &[]),
            Vec::<String>::new(),
            "reason: step0_platform_clean"
        );
        let own = vec![
            "own.example.net".to_owned(),
            "www.own.example.net".to_owned(),
        ];
        assert_eq!(
            shield_findings(&adapted("2"), &own),
            Vec::<String>::new(),
            "reason: step0_own_exempt"
        );
        assert_eq!(
            shield_findings(&adapted("2"), &[]),
            [
                "route own.example.net,www.own.example.net not_guarded",
                "route own.example.net,www.own.example.net not_guarded"
            ],
            "reason: step0_own_not_live_checked"
        );
        // a block is left out only when every name on it is a live own domain's
        assert_eq!(
            shield_findings(&adapted("2"), &own[..1]),
            [
                "route own.example.net,www.own.example.net not_guarded",
                "route own.example.net,www.own.example.net not_guarded"
            ],
            "reason: step0_exempt_needs_every_name"
        );
        // a wildcard name reads guarded here; the text check refuses it (aib_cloud::shield)
        assert_eq!(
            shield_findings(&adapted("3"), &[]),
            Vec::<String>::new(),
            "reason: step0_wildcard_shape"
        );
    }

    #[test]
    fn step0_refuses_every_way_round_the_guard() {
        let site5 = "route site5.example.test,www.site5.example.test not_guarded".to_owned();
        let mut v = adapted("1");
        v.pointer_mut(&format!("{GUARD}/routes"))
            .unwrap()
            .as_array_mut()
            .unwrap()
            .remove(0);
        assert_eq!(
            shield_findings(&v, &[]),
            std::slice::from_ref(&site5),
            "reason: step0_guard_removed"
        );
        let mut v = adapted("1");
        v.pointer_mut(&format!("{GUARD}/routes/0/match/0/not/0/remote_ip/ranges"))
            .unwrap()
            .as_array_mut()
            .unwrap()
            .pop();
        assert_eq!(
            shield_findings(&v, &[]),
            std::slice::from_ref(&site5),
            "reason: step0_range_short"
        );
        let mut v = adapted("1");
        v.pointer_mut("/apps/http/servers/srv0/routes/0/handle/0/routes/0/handle")
            .unwrap()
            .as_array_mut()
            .unwrap()
            .insert(0, json!({"handler": "static_response", "body": "x"}));
        assert_eq!(
            shield_findings(&v, &[]),
            std::slice::from_ref(&site5),
            "reason: step0_answer_first"
        );
        let mut v = adapted("1");
        v.pointer_mut("/apps/http/servers/srv0/routes/0/handle/0/routes/0")
            .unwrap()
            .as_object_mut()
            .unwrap()
            .insert("match".into(), json!([{"path": ["/x/*"]}]));
        assert_eq!(
            shield_findings(&v, &[]),
            std::slice::from_ref(&site5),
            "reason: step0_guard_behind_matcher"
        );
        let mut v = adapted("1");
        v.pointer_mut("/apps/http/servers/srv0/routes/0/match/0")
            .unwrap()
            .as_object_mut()
            .unwrap()
            .insert("path".into(), json!(["/a"]));
        assert_eq!(
            shield_findings(&v, &[]),
            [site5],
            "reason: step0_host_route_partial"
        );
        let mut v = adapted("1");
        v.pointer_mut("/apps/http/servers/srv1/routes")
            .unwrap()
            .as_array_mut()
            .unwrap()
            .push(json!({"handle": [{"handler": "reverse_proxy"}]}));
        assert_eq!(
            shield_findings(&v, &[]),
            ["route unhosted answers"],
            "reason: step0_unhosted_answers"
        );
        assert_eq!(
            shield_findings(&json!({}), &[]),
            ["no_http_servers"],
            "reason: step0_nothing_read"
        );
        let bad = json!({"apps": {"http": {"servers": {"srv0": {
            "listener_wrappers": [{"wrapper": "proxy_protocol"}],
            "trusted_proxies": {"source": "static", "ranges": ["0.0.0.0/0"]},
            "routes": [{"match": [{"client_ip": {"ranges": ["203.0.113.4/32"]}}], "handle": [{"abort": true, "handler": "static_response"}]}]
        }}}}});
        assert_eq!(
            shield_findings(&bad, &[]),
            [
                "proxy_protocol",
                "trusted_proxies",
                "client_ip",
                "route unhosted answers"
            ],
            "reason: step0_l1_found"
        );
    }

    fn health_p() -> HealthPolicy {
        aib_cloud::shield::health_policy(
            "name health.example.org\nsource 203.0.113.7/32\nsource 198.51.100.9/32\n",
        )
        .unwrap()
    }

    /// The guarded health block as Caddy reads it: caddy v2.11.9's own adapt of
    /// `testdata/caddy-adapt-v2.11.9/4-health-guarded.Caddyfile` (90856 14:00), byte for byte;
    /// it holds no Cloudflare range (the health block imports no cf-only snippet).
    fn health_adapted() -> Value {
        serde_json::from_str(include_str!(
            "../testdata/caddy-adapt-v2.11.9/4-health-guarded.json"
        ))
        .unwrap()
    }

    /// (ebab8 13:14 乙, 3e53b 12:53 三 / 四) Caddy's reading of the health block: it is let
    /// through only with the policy, behind the policy's readers, and only in the health shape.
    #[test]
    fn step0_reads_the_health_route_only_with_the_policy_and_its_shape() {
        let p = health_p();
        let v = health_adapted();
        assert_eq!(
            shield_findings_with(&v, &[], Some(&p)),
            Vec::<String>::new(),
            "reason: health_route_clean"
        );
        let bad = vec!["route health.example.org health_not_guarded".to_owned()];
        assert_eq!(
            shield_findings(&v, &[]),
            ["route health.example.org not_guarded"],
            "reason: health_route_without_policy"
        );
        let other = HealthPolicy {
            sources: vec!["203.0.113.7/32".to_owned()],
            ..p.clone()
        };
        assert_eq!(
            shield_findings_with(&v, &[], Some(&other)),
            bad,
            "reason: health_route_other_readers"
        );
        const FS: &str =
            "/apps/http/servers/srv0/routes/0/handle/0/routes/0/handle/1/routes/2/handle/0/routes/0/handle";
        type Spoil = Box<dyn Fn(&mut Value)>;
        let cases: Vec<(&str, Spoil)> = vec![
            (
                "browse",
                Box::new(|v| {
                    v.pointer_mut(&format!("{FS}/2")).unwrap()["browse"] = serde_json::json!({})
                }),
            ),
            (
                "root",
                Box::new(|v| v.pointer_mut(&format!("{FS}/0")).unwrap()["root"] = "/".into()),
            ),
            (
                "proxy",
                Box::new(|v| {
                    v.pointer_mut(FS).unwrap().as_array_mut().unwrap().push(serde_json::json!({"handler": "reverse_proxy", "upstreams": [{"dial": "10.77.0.9:80"}]}))
                }),
            ),
            (
                "path",
                Box::new(|v| {
                    *v.pointer_mut("/apps/http/servers/srv0/routes/0/handle/0/routes/0/handle/1/routes/2/match/0/path/0").unwrap() = "/*".into()
                }),
            ),
            (
                "answer",
                Box::new(|v| {
                    *v.pointer_mut("/apps/http/servers/srv0/routes/0/handle/0/routes/0/handle/1/routes/3/handle/0/status_code").unwrap() = 200.into()
                }),
            ),
            (
                "cf_guard",
                Box::new(|v| {
                    // the platform guard's ranges, as Caddy reads them (testdata 1)
                    let cf = adapted("1")
                        .pointer("/apps/http/servers/srv0/routes/0/handle/0/routes/0/handle/1/routes/0/match/0/not/0/remote_ip/ranges")
                        .unwrap()
                        .clone();
                    *v.pointer_mut("/apps/http/servers/srv0/routes/0/handle/0/routes/0/handle/1/routes/0/match/0/not/0/remote_ip/ranges").unwrap() = cf;
                }),
            ),
            (
                "guard_gone",
                Box::new(|v| {
                    v.pointer_mut(
                        "/apps/http/servers/srv0/routes/0/handle/0/routes/0/handle/1/routes",
                    )
                    .unwrap()
                    .as_array_mut()
                    .unwrap()
                    .remove(0);
                }),
            ),
            (
                "expression",
                Box::new(|v| {
                    v.pointer_mut("/apps/http/servers/srv0/routes/0/handle/0/routes/0/handle/1/routes/2/match/0")
                        .unwrap()["expression"] = "true".into()
                }),
            ),
            (
                "not_path",
                Box::new(|v| {
                    v.pointer_mut("/apps/http/servers/srv0/routes/0/handle/0/routes/0/handle/1/routes/2/match")
                        .unwrap()
                        .as_array_mut()
                        .unwrap()
                        .push(serde_json::json!({"not": [{"path": ["/x"]}]}))
                }),
            ),
        ];
        for (why, f) in cases {
            let mut w = health_adapted();
            f(&mut w);
            assert_ne!(w, health_adapted(), "the mutation applies {why}");
            assert_eq!(
                shield_findings_with(&w, &[], Some(&p)),
                bad,
                "reason: health_route_refused {why}"
            );
        }
    }
}
