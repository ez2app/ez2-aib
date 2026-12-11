// SPDX-License-Identifier: Apache-2.0
//! A name as it may be shown: never one that could be a key, a code or a telephone
//! number. COPY r7's two rules, word for word:
//! - [`row_name`] is `common.php`'s `c_name` (a row's place, `<kind> <name>`: an option's,
//!   a meta key's): only `[A-Za-z0-9_.:/ -]{1,160}`, else `<odd>`; more than six digits in
//!   the name ⇒ `<long>`; a run of 16 or more letters and digits holding a digit ⇒ `<long>`.
//! - [`file_name`] is `copyfiles.py`'s `shown` (a file's or a folder's name): the same,
//!   over `[A-Za-z0-9_.-]{1,120}`.

use alloc::string::String;

/// Every run of 16 or more ASCII letters and digits that holds a digit, as `<long>`
/// (the regex `(?=[A-Za-z0-9]*[0-9])[A-Za-z0-9]{16,}`: a match can only start where a run
/// starts, since both of its conditions only get weaker further in).
fn long_runs(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_alphanumeric() {
            let end = b[i..]
                .iter()
                .position(|c| !c.is_ascii_alphanumeric())
                .map_or(b.len(), |n| i + n);
            let run = &s[i..end];
            if run.len() >= 16 && run.bytes().any(|c| c.is_ascii_digit()) {
                out.push_str("<long>");
            } else {
                out.push_str(run);
            }
            i = end;
        } else {
            out.push(char::from(b[i]));
            i += 1;
        }
    }
    out
}

fn digits(s: &str) -> usize {
    s.bytes().filter(u8::is_ascii_digit).count()
}

/// `c_name`: `<kind> <name>` as it may be shown.
pub fn row_name(s: &[u8]) -> String {
    let ok = (1..=160).contains(&s.len())
        && s.iter()
            .all(|c| c.is_ascii_alphanumeric() || b"_.:/ -".contains(c));
    let Ok(s) = core::str::from_utf8(s) else {
        return String::from("<odd>");
    };
    if !ok {
        return String::from("<odd>");
    }
    // PHP's `strpos( $s, " " ) ? …`: a space at 0 is false, so the whole is the name
    let (kind, name) = match s.find(' ') {
        Some(at) if at > 0 => (&s[..at], &s[at + 1..]),
        _ => ("", s),
    };
    let joined = if digits(name) > 6 {
        format!("{kind} <long>")
    } else {
        format!("{kind} {}", long_runs(name))
    };
    String::from(joined.trim_matches(|c: char| c == ' '))
}

/// `shown`: a file's or a folder's name as it may be shown.
pub fn file_name(s: &[u8]) -> String {
    let ok = (1..=120).contains(&s.len())
        && s.iter()
            .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(c));
    match core::str::from_utf8(s) {
        Ok(s) if ok => {
            if digits(s) > 6 {
                String::from("<long>")
            } else {
                long_runs(s)
            }
        }
        _ => String::from("<odd>"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_name_is_shown_as_c_name_shows_it() {
        for (raw, want) in [
            (&b"option blogname"[..], "option blogname"),
            (
                b"option stackable_global_color_schemes",
                "option stackable_global_color_schemes",
            ),
            (b"option x_0123456789", "option <long>"),
            (b"option ab12cd34ef56gh78ij", "option <long>"),
            (
                b"option abcdefghijklmnopqrstuvwxyz_x",
                "option abcdefghijklmnopqrstuvwxyz_x",
            ),
            (b"postmeta key\xe4", "<odd>"),
            (b"option a\"b", "<odd>"),
            (b"", "<odd>"),
            (b"users row", "users row"),
            (b"option abcdefghijklmnop1_x", "option <long>_x"),
            (b" lead", "lead"),
        ] {
            assert_eq!(row_name(raw), want, "{:?}", core::str::from_utf8(raw));
        }
        assert_eq!(row_name(&[b'a'; 161]), "<odd>");
    }

    #[test]
    fn a_file_name_is_shown_as_shown_shows_it() {
        for (raw, want) in [
            (&b"index.php"[..], "index.php"),
            (b"2026", "2026"),
            (b"photo-1234567.jpg", "<long>"),
            (b"a1b2c3d4e5f6g7h8i.png", "<long>"),
            (b"abcdefghijklmno1.png", "<long>.png"),
            (b"abcdefghijklmn1.png", "abcdefghijklmn1.png"),
            (b"two words", "<odd>"),
            (b"", "<odd>"),
        ] {
            assert_eq!(file_name(raw), want, "{:?}", core::str::from_utf8(raw));
        }
    }
}
