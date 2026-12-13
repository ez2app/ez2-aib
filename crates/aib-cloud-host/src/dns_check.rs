// SPDX-License-Identifier: Apache-2.0
//! Dual-resolver DoH checks for custom-domain ownership (TXT) and address/CNAME
//! resolution (`PLAN-custom-domain-6770f-1202` #5, `SPEC-custom-domain-boundary-3e53b-1202` §3, §8).
//!
//! Queries two independent public DoH resolvers (`cloudflare-dns.com` and `dns.google`)
//! via `curl --max-time` (HTTP 200 + JSON only). Both resolvers must succeed and agree.

use std::collections::BTreeSet;
use std::process::Command;

use serde_json::Value;

pub const DOH_CLOUDFLARE: &str = "https://cloudflare-dns.com/dns-query";
pub const DOH_GOOGLE: &str = "https://dns.google/resolve";
pub const DEFAULT_TIMEOUT_SECS: u64 = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DnsQueryError {
    ExecFailed(String),
    HttpStatus(u16),
    InvalidJson,
    DnsRcode(i64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TxtCheckResult {
    pub ok: bool,
    pub cloudflare_ok: bool,
    pub google_ok: bool,
    /// some `_ez2-verify` TXT value was answered (right or wrong): tells `wrong_value` from
    /// `missing` (SPEC-custom-domain-fields §3)
    pub any_value: bool,
    pub cloudflare_err: Option<DnsQueryError>,
    pub google_err: Option<DnsQueryError>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AddrSet {
    pub cnames: Vec<String>,
    pub a: Vec<String>,
    pub aaaa: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddrCheckResult {
    pub both_ok: bool,
    pub cloudflare: Option<AddrSet>,
    pub google: Option<AddrSet>,
    pub common_a: Vec<String>,
    pub common_aaaa: Vec<String>,
    pub cloudflare_err: Option<DnsQueryError>,
    pub google_err: Option<DnsQueryError>,
}

/// The system curl (f163c L1): never one found through a PATH someone else set.
pub(crate) const CURL: &str = "/usr/bin/curl";

/// `curl -q` by its full path with nothing from the caller's environment but a fixed PATH
/// and the C locale; every other flag is the caller's.
pub(crate) fn curl_cmd() -> Command {
    let mut c = Command::new(CURL);
    // f163c L1: no curlrc, given here so no caller can leave it out (it only works first)
    c.arg("-q");
    c.env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
        .env("LC_ALL", "C");
    c
}

/// A host command by its argument list's first word: [`CURL`] gets [`curl_cmd`]'s empty
/// environment (ebab8 06:19: one way into curl in this crate), anything else as it is.
#[allow(dead_code)] // the gate binary has no runner
pub(crate) fn host_command(program: &str) -> Command {
    if program == CURL {
        curl_cmd()
    } else {
        Command::new(program)
    }
}

/// Fetches a DoH JSON response using `curl --max-time <timeout_secs>`.
/// Accepts only HTTP 200 with a valid JSON body.
pub fn curl_doh_get(url: &str, timeout_secs: u64) -> Result<Value, DnsQueryError> {
    // 3e53b L2 + f163c L1: root runs this; the system curl by its full path, an empty
    // environment but a fixed PATH (no proxy, no CURL_HOME), no ~/.curlrc, https only, bounded
    let out = curl_cmd()
        .args([
            "--proto",
            "=https",
            "--noproxy",
            "*",
            "-sS",
            "--max-time",
            &timeout_secs.to_string(),
            "--max-filesize",
            "65536",
            "-H",
            "Accept: application/dns-json",
            "-w",
            "\n%{http_code}",
            url,
        ])
        .output()
        .map_err(|e| DnsQueryError::ExecFailed(e.to_string()))?;

    if !out.status.success() {
        return Err(DnsQueryError::ExecFailed(
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let (body, code_str) = text.rsplit_once('\n').ok_or(DnsQueryError::InvalidJson)?;
    let code: u16 = code_str
        .trim()
        .parse()
        .map_err(|_| DnsQueryError::InvalidJson)?;
    if code != 200 {
        return Err(DnsQueryError::HttpStatus(code));
    }
    let json: Value = serde_json::from_str(body).map_err(|_| DnsQueryError::InvalidJson)?;
    if let Some(status) = json.get("Status").and_then(Value::as_i64) {
        if status != 0 {
            return Err(DnsQueryError::DnsRcode(status));
        }
    } else {
        return Err(DnsQueryError::InvalidJson);
    }
    Ok(json)
}

fn unquote_txt_data(raw: &str) -> String {
    let s = raw.trim();
    if !s.starts_with('"') {
        return s.to_owned();
    }
    let mut out = String::new();
    let mut in_quotes = false;
    let mut escaped = false;
    for ch in s.chars() {
        if escaped {
            out.push(ch);
            escaped = false;
            continue;
        }
        match ch {
            '\\' if in_quotes => escaped = true,
            '"' => in_quotes = !in_quotes,
            _ if in_quotes => out.push(ch),
            _ => {}
        }
    }
    out
}

fn extract_txt_values(json: &Value) -> Vec<String> {
    json.get("Answer")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter(|ans| ans.get("type").and_then(Value::as_u64) == Some(16))
                .filter_map(|ans| ans.get("data").and_then(Value::as_str))
                .map(unquote_txt_data)
                .collect()
        })
        .unwrap_or_default()
}

fn normalize_rr_name(name: &str) -> String {
    name.trim().trim_end_matches('.').to_ascii_lowercase()
}

/// Expands CNAME chains (up to 8 hops, cycle-safe) and collects `A` (type 1) or `AAAA` (type 28)
/// addresses from a DoH JSON `Answer` array.
fn collect_addrs_from_answer(
    json: &Value,
    domain: &str,
    want_type: u64,
) -> (Vec<String>, Vec<String>) {
    let answers = json
        .get("Answer")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    let mut cur = normalize_rr_name(domain);
    let mut visited = BTreeSet::new();
    let mut cnames = Vec::new();
    visited.insert(cur.clone());

    for _ in 0..8 {
        let next = answers.iter().find_map(|ans| {
            if ans.get("type").and_then(Value::as_u64) != Some(5) {
                return None;
            }
            let rr_name = ans.get("name").and_then(Value::as_str)?;
            if normalize_rr_name(rr_name) != cur {
                return None;
            }
            ans.get("data")
                .and_then(Value::as_str)
                .map(normalize_rr_name)
        });
        let Some(target) = next else { break };
        if !visited.insert(target.clone()) {
            break;
        }
        cnames.push(target.clone());
        cur = target;
    }

    let mut addrs = Vec::new();
    for ans in answers {
        if ans.get("type").and_then(Value::as_u64) != Some(want_type) {
            continue;
        }
        let Some(rr_name) = ans.get("name").and_then(Value::as_str) else {
            continue;
        };
        let norm_rr = normalize_rr_name(rr_name);
        if norm_rr == cur || visited.contains(&norm_rr) {
            if let Some(ip) = ans.get("data").and_then(Value::as_str) {
                let ip = ip.trim().to_owned();
                if !ip.is_empty() && !addrs.contains(&ip) {
                    addrs.push(ip);
                }
            }
        }
    }
    (cnames, addrs)
}

/// Verifies `_ez2-verify.<domain>` TXT == `<token>` on both Cloudflare and Google DoH (the bare
/// token: SPEC-custom-domain-fields §1.2, aibd takes no `=`; the record name is the version).
pub fn verify_txt_dual_with<F>(domain: &str, token: &str, mut fetch: F) -> TxtCheckResult
where
    F: FnMut(&str) -> Result<Value, DnsQueryError>,
{
    let host = format!("_ez2-verify.{}", normalize_rr_name(domain));
    let expected = token.trim().to_owned();
    let mut any = false;
    let cf_url = format!("{DOH_CLOUDFLARE}?name={host}&type=TXT");
    let gg_url = format!("{DOH_GOOGLE}?name={host}&type=TXT");

    let mut seen = |v: &Value| {
        let vals = extract_txt_values(v);
        any |= !vals.is_empty();
        vals.iter().any(|t| t == &expected)
    };
    let (cf_ok, cf_err) = match fetch(&cf_url) {
        Ok(v) => (seen(&v), None),
        Err(e) => (false, Some(e)),
    };
    let (gg_ok, gg_err) = match fetch(&gg_url) {
        Ok(v) => (seen(&v), None),
        Err(e) => (false, Some(e)),
    };

    TxtCheckResult {
        ok: cf_ok && gg_ok,
        cloudflare_ok: cf_ok,
        google_ok: gg_ok,
        any_value: any,
        cloudflare_err: cf_err,
        google_err: gg_err,
    }
}

/// Queries `A` and `AAAA` (expanding any CNAME chain) on both Cloudflare and Google DoH.
pub fn resolve_addr_dual_with<F>(domain: &str, mut fetch: F) -> AddrCheckResult
where
    F: FnMut(&str) -> Result<Value, DnsQueryError>,
{
    let norm = normalize_rr_name(domain);
    let mut query_one = |base: &str| -> Result<AddrSet, DnsQueryError> {
        let a_json = fetch(&format!("{base}?name={norm}&type=A"))?;
        let (cnames_a, a) = collect_addrs_from_answer(&a_json, &norm, 1);

        let aaaa_json = fetch(&format!("{base}?name={norm}&type=AAAA"))?;
        let (cnames_aaaa, aaaa) = collect_addrs_from_answer(&aaaa_json, &norm, 28);

        let mut cnames = cnames_a;
        for c in cnames_aaaa {
            if !cnames.contains(&c) {
                cnames.push(c);
            }
        }
        Ok(AddrSet { cnames, a, aaaa })
    };

    let (cf_res, cf_err) = match query_one(DOH_CLOUDFLARE) {
        Ok(s) => (Some(s), None),
        Err(e) => (None, Some(e)),
    };
    let (gg_res, gg_err) = match query_one(DOH_GOOGLE) {
        Ok(s) => (Some(s), None),
        Err(e) => (None, Some(e)),
    };

    let (common_a, common_aaaa) = match (&cf_res, &gg_res) {
        (Some(cf), Some(gg)) => {
            let ca =
                cf.a.iter()
                    .filter(|ip| gg.a.contains(ip))
                    .cloned()
                    .collect();
            let caaaa = cf
                .aaaa
                .iter()
                .filter(|ip| gg.aaaa.contains(ip))
                .cloned()
                .collect();
            (ca, caaaa)
        }
        _ => (Vec::new(), Vec::new()),
    };

    AddrCheckResult {
        both_ok: cf_res.is_some()
            && gg_res.is_some()
            && (!common_a.is_empty() || !common_aaaa.is_empty()),
        cloudflare: cf_res,
        google: gg_res,
        common_a,
        common_aaaa,
        cloudflare_err: cf_err,
        google_err: gg_err,
    }
}

pub fn verify_txt_dual(domain: &str, token: &str) -> TxtCheckResult {
    verify_txt_dual_with(domain, token, |url| curl_doh_get(url, DEFAULT_TIMEOUT_SECS))
}

pub fn resolve_addr_dual(domain: &str) -> AddrCheckResult {
    resolve_addr_dual_with(domain, |url| curl_doh_get(url, DEFAULT_TIMEOUT_SECS))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;

    /// ebab8 06:19: in this crate curl is started only through [`curl_cmd`] (by its full path,
    /// with an empty environment); no other file names it to `Command::new`, and no runner
    /// (`Runner for …`) starts a program by itself.
    ///
    /// Also: no file but this one writes `Command::new(program)` (the word a caller hands in,
    /// as `observe` in siteverify did — f163c L on c1cd469710).
    ///
    /// What this text scan does NOT catch (ebab8 06:54: say so): a function outside a runner
    /// that gives `Command::new` a program held under another name or built at run time
    /// (`let p = …; Command::new(p)`, f163c K7), a `Command` made in another crate, and a
    /// shell (`sh -c "curl …"`). Those need a reviewer, or `clippy::disallowed_types` on
    /// `std::process::Command` with probe / dns_check as the only exceptions.
    #[test]
    fn curl_is_started_only_through_curl_cmd() {
        let c = curl_cmd();
        assert_eq!(c.get_program(), CURL);
        assert_eq!(
            c.get_args().next(),
            Some("-q".as_ref()),
            "reason: curl_q_first"
        );
        let envs: Vec<_> = c.get_envs().map(|(k, _)| k.to_owned()).collect();
        assert_eq!(envs.len(), 2, "reason: curl_env_only_path_and_locale");
        assert_eq!(host_command(CURL).get_program(), CURL);
        assert_eq!(host_command("pct").get_envs().count(), 0);
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut seen = 0;
        for e in std::fs::read_dir(&src).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_none_or(|x| x != "rs")
                || p.file_name().is_some_and(|n| n == "dns_check.rs")
            {
                continue;
            }
            seen += 1;
            let text = std::fs::read_to_string(&p).unwrap();
            assert!(
                !text.contains("Command::new(program)"),
                "reason: program_word_through_host_command {}",
                p.display()
            );
            for (at, _) in text.match_indices("Command::new(") {
                let end = text[at..].find(')').map_or(text.len(), |e| at + e);
                let call = &text[at..end];
                // f163c M1: CURL / Curl too
                assert!(
                    !call.to_ascii_lowercase().contains("curl"),
                    "reason: curl_outside_curl_cmd {}: {call}",
                    p.display()
                );
            }
        }
        assert!(seen > 50, "reason: curl_scan_read_the_sources {seen}");
        // f163c M1: the host runner (cfdns hands it curl with the Cloudflare key) starts every
        // program through host_command, never Command::new itself
        let runner = std::fs::read_to_string(src.join("sitecreatecmd.rs")).unwrap();
        let at = runner.find("impl Runner for HostRunner {").unwrap();
        let body = &runner[at..at + runner[at..].find("\n}\n").unwrap()];
        assert_eq!(
            (
                body.matches("host_command(").count(),
                body.matches("Command::new(").count()
            ),
            (2, 0),
            "reason: host_runner_through_host_command"
        );
        // f163c L (ecffeacea4): no runner of the crate starts a program by itself (a program
        // handed in as a word could be curl); test fakes start nothing
        let mut runners = 0;
        for e in std::fs::read_dir(&src).unwrap() {
            let p = e.unwrap().path();
            if p.file_name().is_some_and(|n| n == "dns_check.rs") {
                continue;
            }
            let text = std::fs::read_to_string(&p).unwrap_or_default();
            for (at, _) in text.match_indices("Runner for ") {
                // the impl's own closing brace: its line's indent
                let line = text[..at].rfind('\n').map_or(0, |i| i + 1);
                let indent: String = text[line..at].chars().take_while(|c| *c == ' ').collect();
                let close = format!("\n{indent}}}\n");
                let end = text[at..].find(&close).map_or(text.len(), |e| at + e);
                runners += 1;
                assert!(
                    !text[at..end].contains("Command::new("),
                    "reason: runner_through_host_command {}",
                    p.display()
                );
            }
        }
        // every runner impl in src today (test fakes too; sitelive's ShieldEntry and Gone for
        // plan A, GoEntry for go-live and EdgeLog for the entry writer are fakes that start
        // nothing, and edgecmd's NoRunner for the host lock, which panics if asked); one more or
        // one less = look again; maskcheck's Host is a fake too (6770f 12-04), and so is
        // netisolate's Bridge (6770f 12-05: it answers `bridge` from a set, starts nothing);
        // shield --file's sitelive Edge and edgecmd Gone are fakes too (6770f 12-05: answers
        // from fields, start nothing); sitehostkey's Ct is a fake too (9ad07 12-11: answers the
        // container's key from a field, starts nothing)
        assert_eq!(runners, 37, "reason: runner_scan_found_them");
    }

    #[test]
    fn txt_requires_both_resolvers_to_see_matching_token() {
        let token = "deadbeef1234";
        let ok_json = json!({
            "Status": 0,
            "Answer": [{"name": "_ez2-verify.ez2.pm.", "type": 16, "data": "\"deadbeef1234\""}]
        });
        let res = verify_txt_dual_with("ez2.pm", token, |_| Ok(ok_json.clone()));
        assert!(res.ok);
        assert!(res.cloudflare_ok && res.google_ok);

        // Only Cloudflare sees it, Google returns NXDOMAIN (rcode 3) -> must fail
        let res_one = verify_txt_dual_with("ez2.pm", token, |url| {
            if url.starts_with(DOH_CLOUDFLARE) {
                Ok(ok_json.clone())
            } else {
                Err(DnsQueryError::DnsRcode(3))
            }
        });
        assert!(!res_one.ok);
        assert!(res_one.cloudflare_ok);
        assert!(!res_one.google_ok);

        // Wrong token -> must fail
        let wrong_json = json!({
            "Status": 0,
            "Answer": [{"name": "_ez2-verify.ez2.pm.", "type": 16, "data": "\"ez2v1=wrong\""}]
        });
        let res_wrong = verify_txt_dual_with("ez2.pm", token, |_| Ok(wrong_json.clone()));
        assert!(!res_wrong.ok);
        assert!(res_wrong.any_value, "reason: txt_wrong_value_seen");
        // the old prefixed form is a wrong value now (the bare token only)
        let old = json!({
            "Status": 0,
            "Answer": [{"name": "_ez2-verify.ez2.pm.", "type": 16, "data": "\"ez2v1=deadbeef1234\""}]
        });
        assert!(!verify_txt_dual_with("ez2.pm", token, |_| Ok(old.clone())).ok);
        // nothing answered at all: no value seen
        let none = json!({ "Status": 0 });
        let r = verify_txt_dual_with("ez2.pm", token, |_| Ok(none.clone()));
        assert!(!r.ok && !r.any_value, "reason: txt_missing_not_seen");

        // Timeout / curl exec failure on one resolver -> must fail
        let res_timeout = verify_txt_dual_with("ez2.pm", token, |url| {
            if url.starts_with(DOH_GOOGLE) {
                Ok(ok_json.clone())
            } else {
                Err(DnsQueryError::ExecFailed("Operation timed out".into()))
            }
        });
        assert!(!res_timeout.ok);
    }

    #[test]
    fn txt_unquotes_split_chunks() {
        let split_json = json!({
            "Status": 0,
            "Answer": [{"name": "_ez2-verify.ez2.pm", "type": 16, "data": "\"abc\" \"123\""}]
        });
        let res = verify_txt_dual_with("ez2.pm", "abc123", |_| Ok(split_json.clone()));
        assert!(res.ok);
    }

    #[test]
    fn addr_expands_cname_chain_and_checks_both_resolvers() {
        let a_resp = json!({
            "Status": 0,
            "Answer": [
                {"name": "shop.example.com.", "type": 5, "data": "edge.example.net."},
                {"name": "edge.example.net.", "type": 1, "data": "192.0.2.10"}
            ]
        });
        let aaaa_resp = json!({
            "Status": 0,
            "Answer": [
                {"name": "shop.example.com.", "type": 5, "data": "edge.example.net."},
                {"name": "edge.example.net.", "type": 28, "data": "2001:db8::10"}
            ]
        });

        let res = resolve_addr_dual_with("shop.example.com", |url| {
            if url.contains("type=AAAA") {
                Ok(aaaa_resp.clone())
            } else {
                Ok(a_resp.clone())
            }
        });
        assert!(res.both_ok);
        assert_eq!(res.common_a, vec!["192.0.2.10"]);
        assert_eq!(res.common_aaaa, vec!["2001:db8::10"]);
        assert_eq!(res.cloudflare.unwrap().cnames, vec!["edge.example.net"]);

        // Resolver HTTP 500 on one side -> both_ok is false
        let res_err = resolve_addr_dual_with("shop.example.com", |url| {
            if url.starts_with(DOH_GOOGLE) {
                Err(DnsQueryError::HttpStatus(500))
            } else if url.contains("type=AAAA") {
                Ok(aaaa_resp.clone())
            } else {
                Ok(a_resp.clone())
            }
        });
        assert!(!res_err.both_ok);
        assert!(res_err.common_a.is_empty());
    }

    #[test]
    fn cname_cycle_terminates_safely() {
        let cyc = json!({
            "Status": 0,
            "Answer": [
                {"name": "a.example.com", "type": 5, "data": "b.example.com"},
                {"name": "b.example.com", "type": 5, "data": "a.example.com"}
            ]
        });
        let (cnames, addrs) = collect_addrs_from_answer(&cyc, "a.example.com", 1);
        assert_eq!(cnames, vec!["b.example.com"]);
        assert!(addrs.is_empty());
    }
}
