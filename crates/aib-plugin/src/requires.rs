//! `requires_aib`: which AIB a plugin needs (DESIGN-four-plugins-delta-1222-r3 §2).
//!
//! Two forms, both "at least": `>=X.Y.Z` or `>=X.Y.Z-preview.N`, and the 1.x files' bare
//! `X.Y.Z`. Compared as versions are, never as text: `preview.9` is before `preview.25`, and
//! `0.2.0-preview.25` is before `0.2.0`. Anything else is not guessed at: the plugin is listed
//! and not run, with the reason (a range this AIB cannot read may be the one it is outside of).

use std::cmp::Ordering;

/// This AIB, as the plugin's file is asked about it.
pub const AIB: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, PartialEq, Eq)]
enum Part {
    Number(u64),
    Word(String),
}

#[derive(Debug, PartialEq, Eq)]
struct Version {
    core: [u64; 3],
    /// The parts after `-`; empty = a release.
    pre: Vec<Part>,
}

/// A plain number: digits, no leading zero, fits.
fn number(s: &str) -> Option<u64> {
    let plain = !s.is_empty()
        && s.bytes().all(|b| b.is_ascii_digit())
        && (s.len() == 1 || !s.starts_with('0'));
    plain.then(|| s.parse().ok()).flatten()
}

fn version(s: &str) -> Option<Version> {
    let (core, pre) = match s.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (s, None),
    };
    let nums: Vec<u64> = core.split('.').map(number).collect::<Option<_>>()?;
    let part = |w: &str| -> Option<Part> {
        if w.bytes().all(|b| b.is_ascii_digit()) {
            return number(w).map(Part::Number);
        }
        w.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            .then(|| Part::Word(w.to_owned()))
    };
    Some(Version {
        core: nums.try_into().ok()?,
        pre: match pre {
            None => Vec::new(),
            Some(p) => p
                .split('.')
                .map(|w| (!w.is_empty()).then(|| part(w)).flatten())
                .collect::<Option<_>>()?,
        },
    })
}

fn order(a: &Version, b: &Version) -> Ordering {
    let pre = || match (a.pre.is_empty(), b.pre.is_empty()) {
        (true, true) => Ordering::Equal,
        // a release is after every preview of it
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => {
            for (x, y) in a.pre.iter().zip(&b.pre) {
                let o = match (x, y) {
                    (Part::Number(x), Part::Number(y)) => x.cmp(y),
                    (Part::Word(x), Part::Word(y)) => x.cmp(y),
                    (Part::Number(_), Part::Word(_)) => Ordering::Less,
                    (Part::Word(_), Part::Number(_)) => Ordering::Greater,
                };
                if o != Ordering::Equal {
                    return o;
                }
            }
            a.pre.len().cmp(&b.pre.len())
        }
    };
    a.core.cmp(&b.core).then_with(pre)
}

/// Does AIB `have` meet `want`? `Err`: `want` (or `have`) is not a version this reader knows.
pub fn met(want: &str, have: &str) -> Result<bool, String> {
    let least = want.strip_prefix(">=").unwrap_or(want).trim();
    let w = version(least).ok_or_else(|| format!("requires_aib {want:?} is not >=X.Y.Z"))?;
    let h = version(have).ok_or_else(|| format!("this AIB's version {have:?} is not read"))?;
    Ok(order(&h, &w) != Ordering::Less)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_by_number_not_as_text() {
        for (want, have, ok) in [
            (">=0.2.0-preview.9", "0.2.0-preview.25", true),
            (">=0.2.0-preview.25", "0.2.0-preview.9", false),
            (">=0.2.0-preview.25", "0.2.0-preview.25", true),
            (">=0.2.0-preview.26", "0.2.0-preview.25", false),
            (">=0.2.0", "0.2.0-preview.25", false),
            (">=0.2.0-preview.25", "0.2.0", true),
            (">=0.10.0", "0.9.9", false),
            (">=0.9.9", "0.10.0", true),
            ("0.1.6", "0.2.0-preview.25", true),
            (">= 0.2.0-preview", "0.2.0-preview.1", true),
            (">=0.2.0-alpha", "0.2.0-1", false),
        ] {
            assert_eq!(met(want, have), Ok(ok), "reason: {want} on {have}");
        }
    }

    #[test]
    fn a_form_it_does_not_know_is_an_error_not_a_yes() {
        for bad in [
            "",
            ">=",
            ">=2",
            ">=0.2",
            "<=0.2.0",
            "^0.2.0",
            ">=0.2.0 <0.3.0",
            ">=0.2.0-",
            ">=0.2.0-preview.",
            ">=0.2.0-preview.01",
            ">=0.2.0+build",
            ">=00.2.0",
            ">=0.2.x",
            ">=99999999999999999999.0.0",
            "any",
        ] {
            assert!(
                met(bad, "0.2.0-preview.25").is_err(),
                "reason: taken {bad:?}"
            );
        }
        assert!(met(">=0.1.0", AIB).is_ok(), "reason: own_version_unread");
    }
}
