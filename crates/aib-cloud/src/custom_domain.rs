// SPDX-License-Identifier: Apache-2.0
//! Custom domain validation & cross-tenant parent/child conflict checks
//! (`PLAN-custom-domain-6770f-1202` #2, `SPEC-custom-domain-boundary-3e53b-1202` §2.4–§2.5, §8).
//!
//! Pure `#![no_std]` + `alloc` logic: no I/O, no network, no external crates.

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::public_suffix_icann::ICANN_RULES;

pub const MAX_DOMAIN_LEN: usize = 253;
pub const MAX_LABEL_LEN: usize = 63;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DomainReject {
    Empty,
    TooLong,
    NonAscii,
    Wildcard,
    Punycode,
    IpLiteral,
    InvalidSyntax,
    PlatformZone,
    PublicSuffix,
    ParentChildConflict,
}

impl DomainReject {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Empty => "domain_empty",
            Self::TooLong => "domain_too_long",
            Self::NonAscii => "domain_non_ascii",
            Self::Wildcard => "domain_wildcard",
            Self::Punycode => "domain_punycode",
            Self::IpLiteral => "domain_ip_literal",
            Self::InvalidSyntax => "domain_invalid_syntax",
            Self::PlatformZone => "domain_platform_zone",
            Self::PublicSuffix => "domain_public_suffix",
            Self::ParentChildConflict => "domain_taken",
        }
    }
}

fn looks_like_ipv4(s: &str) -> bool {
    let mut count = 0usize;
    for part in s.split('.') {
        count += 1;
        if count > 4
            || part.is_empty()
            || part.len() > 3
            || !part.bytes().all(|b| b.is_ascii_digit())
        {
            return false;
        }
        if part.parse::<u8>().is_err() {
            return false;
        }
    }
    count == 4
}

fn looks_like_ipv6(s: &str) -> bool {
    let inner = s
        .strip_prefix('[')
        .and_then(|t| t.strip_suffix(']'))
        .unwrap_or(s);
    inner.contains(':')
        && inner
            .bytes()
            .all(|b| b.is_ascii_hexdigit() || b == b':' || b == b'.')
}

/// Normalizes and validates an ASCII custom domain against syntax, IP, punycode, wildcard,
/// platform zone, and official ICANN Public Suffix List rules.
pub fn normalize_and_validate_domain(
    raw: &str,
    platform_zones: &[&str],
) -> Result<String, DomainReject> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(DomainReject::Empty);
    }
    if !trimmed.is_ascii() {
        return Err(DomainReject::NonAscii);
    }
    if trimmed.contains('*') {
        return Err(DomainReject::Wildcard);
    }
    if looks_like_ipv4(trimmed) || looks_like_ipv6(trimmed) {
        return Err(DomainReject::IpLiteral);
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.len() > MAX_DOMAIN_LEN {
        return Err(DomainReject::TooLong);
    }

    let labels: Vec<&str> = lower.split('.').collect();
    if labels.len() < 2 {
        return Err(DomainReject::InvalidSyntax);
    }
    for &lbl in &labels {
        if lbl.is_empty() || lbl.len() > MAX_LABEL_LEN {
            return Err(DomainReject::InvalidSyntax);
        }
        if lbl.starts_with("xn--") {
            return Err(DomainReject::Punycode);
        }
        let bytes = lbl.as_bytes();
        if bytes.first() == Some(&b'-') || bytes.last() == Some(&b'-') {
            return Err(DomainReject::InvalidSyntax);
        }
        if !bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
        {
            return Err(DomainReject::InvalidSyntax);
        }
    }

    // 3e53b L1 (ebab8 06:12): a real top-level label is letters only (`xn--` is refused above).
    // An all-digit last label is a short IPv4 form a resolver reads as an address (`127.1`,
    // `1.2.3`); any other non-letter last label is no domain.
    let top = labels[labels.len() - 1].as_bytes();
    if top.iter().all(u8::is_ascii_digit) {
        return Err(DomainReject::IpLiteral);
    }
    if !top.iter().all(u8::is_ascii_lowercase) {
        return Err(DomainReject::InvalidSyntax);
    }

    for &zone_raw in platform_zones {
        let z = zone_raw.trim().trim_end_matches('.').to_ascii_lowercase();
        if z.is_empty() {
            continue;
        }
        if lower == z || is_strict_subdomain(&lower, &z) {
            return Err(DomainReject::PlatformZone);
        }
    }

    if is_icann_public_suffix(&labels) {
        return Err(DomainReject::PublicSuffix);
    }

    Ok(lower)
}

fn is_strict_subdomain(child: &str, parent: &str) -> bool {
    child.len() > parent.len() + 1
        && child.ends_with(parent)
        && child.as_bytes()[child.len() - parent.len() - 1] == b'.'
}

/// Returns `true` if `a` and `b` are equal or one is a subdomain of the other.
pub fn is_parent_or_child(a: &str, b: &str) -> bool {
    let a_low = a.trim().trim_end_matches('.').to_ascii_lowercase();
    let b_low = b.trim().trim_end_matches('.').to_ascii_lowercase();
    if a_low.is_empty() || b_low.is_empty() {
        return false;
    }
    a_low == b_low || is_strict_subdomain(&a_low, &b_low) || is_strict_subdomain(&b_low, &a_low)
}

/// Full check for a custom domain registration: syntax/deny list + cross-tenant parent/child check.
pub fn check_custom_domain(
    raw: &str,
    platform_zones: &[&str],
    other_tenant_domains: &[&str],
) -> Result<String, DomainReject> {
    let domain = normalize_and_validate_domain(raw, platform_zones)?;
    if other_tenant_domains
        .iter()
        .any(|existing| is_parent_or_child(&domain, existing))
    {
        return Err(DomainReject::ParentChildConflict);
    }
    Ok(domain)
}

fn psl_matches(domain_labels: &[&str], rule_labels: &[&str]) -> bool {
    if domain_labels.len() < rule_labels.len() {
        return false;
    }
    let offset = domain_labels.len() - rule_labels.len();
    for (d, r) in domain_labels[offset..].iter().zip(rule_labels.iter()) {
        if *r != "*" && *d != *r {
            return false;
        }
    }
    true
}

/// Evaluates the official ICANN Public Suffix List snapshot (`ICANN_RULES`) and returns the
/// prevailing public suffix label count (`>= 1`).
pub fn icann_suffix_len(domain_labels: &[&str]) -> usize {
    let mut best_exception: Option<usize> = None;
    let mut best_normal: usize = 1; // implicit "*" rule

    for &rule in ICANN_RULES {
        if let Some(exc) = rule.strip_prefix('!') {
            let r_labels: Vec<&str> = exc.split('.').collect();
            if psl_matches(domain_labels, &r_labels) {
                let len = r_labels.len().saturating_sub(1);
                if best_exception.is_none_or(|cur| len > cur) {
                    best_exception = Some(len);
                }
            }
        } else {
            let r_labels: Vec<&str> = rule.split('.').collect();
            if psl_matches(domain_labels, &r_labels) && r_labels.len() > best_normal {
                best_normal = r_labels.len();
            }
        }
    }

    best_exception.unwrap_or(best_normal)
}

/// Evaluates the official ICANN Public Suffix List snapshot (`ICANN_RULES`).
/// Returns `true` if `domain_labels` itself is a public suffix (not a registrable domain).
pub fn is_icann_public_suffix(domain_labels: &[&str]) -> bool {
    domain_labels.len() <= icann_suffix_len(domain_labels)
}

/// Returns `Ok(true)` if `raw` is a valid custom domain AND is an apex/registrable domain
/// (`eTLD + 1`, e.g. `ez2.pm` or `brand.com.tw`), `Ok(false)` for subdomains (`www.ez2.pm`).
pub fn is_apex_domain(raw: &str, platform_zones: &[&str]) -> Result<bool, DomainReject> {
    let domain = normalize_and_validate_domain(raw, platform_zones)?;
    let labels: Vec<&str> = domain.split('.').collect();
    Ok(labels.len() == icann_suffix_len(&labels) + 1)
}

pub fn format_domain_error(err: DomainReject) -> String {
    err.code().to_string()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const ZONES: &[&str] = &["sonar-inc.dev", "ez2.app"];

    #[test]
    fn valid_custom_domains_succeed() {
        assert_eq!(
            check_custom_domain("ez2.pm", ZONES, &[]),
            Ok("ez2.pm".to_string())
        );
        assert_eq!(
            check_custom_domain("  Shop.Example.COM ", ZONES, &["other.net"]),
            Ok("shop.example.com".to_string())
        );
        assert_eq!(
            check_custom_domain("my-store.com.tw", ZONES, &[]),
            Ok("my-store.com.tw".to_string())
        );
    }

    #[test]
    fn rejects_ip_wildcard_non_ascii_punycode_and_bad_syntax() {
        assert_eq!(
            check_custom_domain("", ZONES, &[]),
            Err(DomainReject::Empty)
        );
        assert_eq!(
            check_custom_domain("192.0.2.1", ZONES, &[]),
            Err(DomainReject::IpLiteral)
        );
        assert_eq!(
            check_custom_domain("2001:db8::1", ZONES, &[]),
            Err(DomainReject::IpLiteral)
        );
        // 3e53b L1: short IPv4 forms and a non-letter top-level label
        for short in ["127.1", "1.2.3", "10.0.1", "example.123", "0x7f.1"] {
            assert_eq!(
                check_custom_domain(short, ZONES, &[]),
                Err(DomainReject::IpLiteral),
                "reason: l1_numeric_top {short}"
            );
        }
        for bad in ["example.c0m", "example.co-m"] {
            assert_eq!(
                check_custom_domain(bad, ZONES, &[]),
                Err(DomainReject::InvalidSyntax),
                "reason: l1_letters_top {bad}"
            );
        }
        assert_eq!(
            check_custom_domain("*.example.com", ZONES, &[]),
            Err(DomainReject::Wildcard)
        );
        assert_eq!(
            check_custom_domain("測試.example.com", ZONES, &[]),
            Err(DomainReject::NonAscii)
        );
        assert_eq!(
            check_custom_domain("xn--bcher-kva.example", ZONES, &[]),
            Err(DomainReject::Punycode)
        );
        assert_eq!(
            check_custom_domain("sub.xn--fiqs8s.example.com", ZONES, &[]),
            Err(DomainReject::Punycode)
        );
        assert_eq!(
            check_custom_domain("-bad.example.com", ZONES, &[]),
            Err(DomainReject::InvalidSyntax)
        );
        let too_long = alloc::format!("{}.example.com", "a".repeat(245));
        assert_eq!(
            check_custom_domain(&too_long, ZONES, &[]),
            Err(DomainReject::TooLong)
        );
    }

    #[test]
    fn rejects_platform_zone_and_subdomains() {
        assert_eq!(
            check_custom_domain("sonar-inc.dev", ZONES, &[]),
            Err(DomainReject::PlatformZone)
        );
        assert_eq!(
            check_custom_domain("shop.sonar-inc.dev", ZONES, &[]),
            Err(DomainReject::PlatformZone)
        );
        assert_eq!(
            check_custom_domain("a.b.ez2.app", ZONES, &[]),
            Err(DomainReject::PlatformZone)
        );
    }

    #[test]
    fn psl_exact_wildcard_and_exception_rules() {
        // Exact rule: com.tw is a public suffix; my.com.tw is registrable.
        assert_eq!(
            check_custom_domain("com.tw", ZONES, &[]),
            Err(DomainReject::PublicSuffix)
        );
        assert_eq!(
            check_custom_domain("my.com.tw", ZONES, &[]),
            Ok("my.com.tw".to_string())
        );
        // Wildcard rule in ICANN PSL: *.ck -> foo.ck is a public suffix; site.foo.ck is registrable.
        assert_eq!(
            check_custom_domain("foo.ck", ZONES, &[]),
            Err(DomainReject::PublicSuffix)
        );
        assert_eq!(
            check_custom_domain("site.foo.ck", ZONES, &[]),
            Ok("site.foo.ck".to_string())
        );
        // Apex domain detection (SPEC-custom-domain-fields §1.1)
        assert_eq!(is_apex_domain("ez2.pm", ZONES), Ok(true));
        assert_eq!(is_apex_domain("brand.com.tw", ZONES), Ok(true));
        assert_eq!(is_apex_domain("www.ez2.pm", ZONES), Ok(false));
        assert_eq!(is_apex_domain("shop.brand.com.tw", ZONES), Ok(false));
        // Exception rule in ICANN PSL: *.kobe.jp + !city.kobe.jp -> a.kobe.jp rejected, city.kobe.jp allowed.
        assert_eq!(
            check_custom_domain("a.kobe.jp", ZONES, &[]),
            Err(DomainReject::PublicSuffix)
        );
        assert_eq!(
            check_custom_domain("city.kobe.jp", ZONES, &[]),
            Ok("city.kobe.jp".to_string())
        );
    }

    #[test]
    fn cross_tenant_parent_child_conflict_both_directions() {
        // Tenant A verified shop.x.com -> Tenant B cannot take x.com or shop.x.com or sub.shop.x.com
        assert_eq!(
            check_custom_domain("x.com", ZONES, &["shop.x.com"]),
            Err(DomainReject::ParentChildConflict)
        );
        assert_eq!(
            check_custom_domain("shop.x.com", ZONES, &["shop.x.com"]),
            Err(DomainReject::ParentChildConflict)
        );
        // Reverse: Tenant A verified x.com -> Tenant B cannot take shop.x.com
        assert_eq!(
            check_custom_domain("shop.x.com", ZONES, &["x.com"]),
            Err(DomainReject::ParentChildConflict)
        );
        // Sibling subdomain check: a.x.com vs b.x.com is NOT parent/child (if x.com isn't taken)
        assert_eq!(
            check_custom_domain("b.x.com", ZONES, &["a.x.com"]),
            Ok("b.x.com".to_string())
        );
    }
}
