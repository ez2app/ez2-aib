// SPDX-License-Identifier: Apache-2.0
//! The shapes a value must have to be put in a report. None of them can hold a path, an e-mail
//! address or a sentence: no `/`, `\`, `@` or space is ever let through. A run of letters and
//! digits longer than any word of the program's (what a key or a digest looks like) is refused
//! too; a short word or a short secret has nothing to tell it by, so what keeps those out is that
//! only fixed places are read ([`crate::gather`]).

/// The longest run of letters and digits a value may hold.
const RUN_MAX: usize = 19;

/// A run no fixed code has and every key does.
fn has_long_run(s: &str) -> bool {
    s.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|run| run.len() > RUN_MAX)
}

fn of(s: &str, max: usize, ok: impl Fn(u8) -> bool) -> Option<String> {
    (!s.is_empty() && s.len() <= max && s.bytes().all(ok) && !has_long_run(s)).then(|| s.to_owned())
}

/// A fixed code of the program's: `failed:tree_not_clean`, `macos-aarch64`, `sum_differs`.
pub fn code(s: &str) -> Option<String> {
    of(s, 60, |b| {
        b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b':' | b'-')
    })
}

/// A system's version: one to five numbers with dots (`27.1`, `10.0.26100.1`), or one day
/// (`20261222`, as a rolling system names itself).
pub fn digits(s: &str) -> Option<String> {
    let parts: Vec<&str> = s.split('.').collect();
    let most = if parts.len() == 1 { 8 } else { 6 };
    (parts.len() <= 5
        && parts
            .iter()
            .all(|p| (1..=most).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit())))
    .then(|| s.to_owned())
}

/// A version: one to three numbers of at most three digits, and after a `-` one of the usual
/// words with or without a number (`0.2.0-preview.25`), at most seven digits in all. More of
/// them can be a phone or a card, other words can be a customer.
pub fn version(s: &str) -> Option<String> {
    let number = |p: &str| (1..=3).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit());
    let (head, tail) = s.split_once('-').map_or((s, None), |(h, t)| (h, Some(t)));
    let parts: Vec<&str> = head.split('.').collect();
    let tail_ok = tail.is_none_or(|t| {
        let (word, n) = t.split_once('.').map_or((t, None), |(w, n)| (w, Some(n)));
        ["alpha", "beta", "preview", "pre", "rc"].contains(&word) && n.is_none_or(number)
    });
    let few = s.bytes().filter(u8::is_ascii_digit).count() <= 7;
    (few && parts.len() <= 3 && parts.into_iter().all(number) && tail_ok).then(|| s.to_owned())
}

/// A local candidate's label, `pv<n>-r<n>` (aibd's `LOCAL_LABEL`); any other text is somebody's
/// own words.
pub fn label(s: &str) -> Option<String> {
    let number = |p: &str| (1..=4).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit());
    let (a, b) = s.strip_prefix("pv")?.split_once("-r")?;
    (number(a) && number(b)).then(|| s.to_owned())
}

/// A plugin's name, at most 40 long, that holds none of `users`, what this account is called:
/// neither whole nor a part of three letters or more, `-` and spaces aside (`Sam Lee` is in
/// `samlee-notes` and in `lee-tools`).
pub fn plugin_name(s: &str, users: &[String]) -> Option<String> {
    let plain = |t: &str| -> String {
        t.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    };
    let name = plain(s);
    let holds = users.iter().any(|u| {
        u.split(|c: char| !c.is_alphanumeric())
            .chain([u.as_str()])
            .map(plain)
            .any(|part| part.chars().count() >= 3 && name.contains(&part) || part == name)
    });
    (aib_plugin::name_ok(s) && s.len() <= 40 && !has_long_run(s) && !holds).then(|| s.to_owned())
}

/// `2026-12-22T13:58:00Z` (Howard Hinnant's `civil_from_days`).
pub fn utc(secs: u64) -> String {
    let (y, m, d) = date(secs);
    let s = secs % 86_400;
    let (hh, mm, ss) = (s / 3600, s / 60 % 60, s % 60);
    format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z")
}

/// `20261222-135800Z`, for the file's name.
pub fn utc_name(secs: u64) -> String {
    utc(secs).replace(['-', ':'], "").replace('T', "-")
}

fn date(secs: u64) -> (u64, u64, u64) {
    let z = secs / 86_400 + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + u64::from(m <= 2), m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_an_address_a_sentence_or_a_key_has_no_shape() {
        for s in [
            "/Users/someone/x",
            "c:\\users\\someone",
            "someone@example.com",
            "could not open it",
            "sk-ant-abcdefghij0123456789",
            "0123456789abcdef0123456789abcdef",
            "",
        ] {
            assert_eq!(code(s), None, "reason: code_let_through {s}");
            assert_eq!(version(s), None, "reason: version_let_through {s}");
            assert_eq!(digits(s), None, "reason: digits_let_through {s}");
            assert_eq!(label(s), None, "reason: label_let_through {s}");
            assert_eq!(plugin_name(s, &[]), None, "reason: name_let_through {s}");
        }
        for s in [
            "1.0.0-abcdefghij0123456789",
            "1.0.0-acme",
            "4111.1111.1111.1111",
            "0912.345.678",
            "10.0.0.20",
        ] {
            assert_eq!(version(s), None, "reason: not_a_version {s}");
        }
    }

    #[test]
    fn the_programs_own_values_keep_theirs() {
        for s in [
            "failed:tree_not_clean",
            "failed:own_ids:permission_denied",
            "macos-aarch64",
            "sum_differs",
            "unverified",
        ] {
            assert_eq!(code(s).as_deref(), Some(s), "reason: code_refused {s}");
        }
        for s in ["0.2.0-preview.25", "1.0.0", "2.1-beta"] {
            assert_eq!(
                version(s).as_deref(),
                Some(s),
                "reason: version_refused {s}"
            );
        }
        assert_eq!(digits("10.0.26100.1").as_deref(), Some("10.0.26100.1"));
        assert_eq!(label("pv19-r1").as_deref(), Some("pv19-r1"));
        for s in ["pv19-acme", "pv19-release"] {
            assert_eq!(label(s), None, "reason: label_free_text {s}");
        }
    }

    #[test]
    fn a_name_that_holds_this_accounts_name_is_not_shown() {
        let users = ["Sam Lee".to_owned(), "slee7".to_owned()];
        assert_eq!(
            plugin_name("my-tool", &users).as_deref(),
            Some("my-tool"),
            "reason: refused"
        );
        for s in ["samlee", "sam-lee-notes", "lee-tools", "x-slee7"] {
            assert_eq!(plugin_name(s, &users), None, "reason: user_name {s}");
        }
    }

    #[test]
    fn times_are_utc() {
        assert_eq!(utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(utc(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(utc(1_798_761_599), "2026-12-31T23:59:59Z");
        assert_eq!(utc_name(1_798_761_599), "20261231-235959Z");
    }

    #[test]
    fn each_shape_ends_where_it_says() {
        assert!(code(&"ab_".repeat(20)).is_some(), "reason: code_60");
        assert_eq!(code(&"ab_".repeat(21)), None, "reason: code_63");
        assert_eq!(code("example.com"), None, "reason: code_site");
        assert!(digits("1.2.3.4.123456").is_some(), "reason: digits_most");
        assert_eq!(digits("1.2.3.4.5.6"), None, "reason: digits_six_parts");
        assert_eq!(digits("1.1234567"), None, "reason: digits_seven_long");
        assert!(digits("20261222").is_some(), "reason: digits_a_day");
        assert_eq!(digits("202612221"), None, "reason: digits_nine_long");
        assert!(version("1.45.120-rc.1").is_some(), "reason: version_seven");
        assert_eq!(version("091.234.567"), None, "reason: version_phone");
        assert_eq!(version("912.345.6-rc.7"), None, "reason: version_eight");
        assert_eq!(version("1.0.0-rc.acme"), None, "reason: version_word");
        assert_eq!(version("1.0.0-rc.1234"), None, "reason: version_long_tail");
        assert_eq!(label("pv12345-r1"), None, "reason: label_long");
        let name = "ab-".repeat(13);
        assert!(
            plugin_name(&format!("{name}a"), &[]).is_some(),
            "reason: name_40"
        );
        assert_eq!(
            plugin_name(&format!("{name}ab"), &[]),
            None,
            "reason: name_41"
        );
    }

    #[test]
    fn an_account_name_is_found_joined_up_and_a_short_one_whole() {
        let users = ["J. R. Li".to_owned(), "bo".to_owned()];
        for s in ["jrli-notes", "bo"] {
            assert_eq!(plugin_name(s, &users), None, "reason: user_name {s}");
        }
        assert!(plugin_name("book", &users).is_some(), "reason: too_much");
    }
}
