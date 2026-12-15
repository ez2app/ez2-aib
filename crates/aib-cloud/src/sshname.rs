// SPDX-License-Identifier: Apache-2.0
//! The name a customer gives a person let into a site by ssh (DESIGN-gate-signed-ops §12.4). It is
//! what the owner reads in the fingerprint window, so it holds no character that hides, turns the
//! text round or joins to the one before, and no two people of one customer read alike.
//!
//! Asked only when a person is **added**. A roster is read without it: a later change of the rule
//! must not make an old roster unreadable.
//!
//! What it cannot tell: letters that look alike (`l` and `I`).

use alloc::string::String;

/// The most characters a name has.
pub const MAX_CHARS: usize = 24;

/// Between the words of a name: shown, and left out when two names are compared.
fn joins(c: char) -> bool {
    matches!(c, ' ' | '-' | '.' | '_')
}

/// A letter, digit or character of a script we take. The kana are written out: the block also
/// holds marks that join to the character before (U+3099, U+309A).
fn letter(c: char) -> bool {
    matches!(c,
        'a'..='z' | 'A'..='Z' | '0'..='9'
        | '\u{c0}'..='\u{d6}' | '\u{d8}'..='\u{f6}' | '\u{f8}'..='\u{17f}'
        | '\u{3041}'..='\u{3096}' | '\u{309d}'..='\u{309e}'
        | '\u{30a1}'..='\u{30fa}' | '\u{30fc}'..='\u{30fe}'
        | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}'
        | '\u{ac00}'..='\u{d7a3}')
}

/// Whether `name` may be given. Nothing is cut or rewritten: it is this one or none.
pub fn valid(name: &str) -> bool {
    let spaced = name.starts_with(' ') || name.ends_with(' ') || name.contains("  ");
    !spaced
        && name.chars().count() <= MAX_CHARS
        && name.chars().all(|c| letter(c) || joins(c))
        && name.chars().any(letter)
}

/// Whether two names read alike: the same but for spaces, `-`, `.`, `_` and capitals.
pub fn alike(a: &str, b: &str) -> bool {
    let key = |s: &str| -> String {
        s.chars()
            .filter(|c| !joins(*c))
            .flat_map(char::to_lowercase)
            .collect()
    };
    key(a) == key(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_one_to_24_characters_of_the_scripts_taken() {
        let long = "林".repeat(24);
        for ok in [
            "a",
            "花店小林",
            "花店 小林",
            "J. Müller-Łuk",
            "ソニー",
            "ゆき_2",
            "홍길동",
            &long,
        ] {
            assert!(valid(ok), "reason: {ok:?}");
        }
        let longer = "林".repeat(25);
        for bad in [
            "",
            " ",
            "-",
            "._-",
            &longer,
            " a",
            "a ",
            "a  b",
            "a\nb",
            "a\tb",
            "a\u{0}",
            "a\u{200b}b",
            "a\u{202e}b",
            "a\u{2066}b",
            "a\u{feff}",
            "Ａ",
            "１",
            "か\u{3099}",
            "か\u{309a}",
            "\u{309b}",
            "e\u{301}",
            "a\u{a0}b",
            "a\u{3000}b",
            "×",
            "÷",
            "a/b",
            "<b>",
            "a\"b",
            "😀",
            "・",
            "а",
        ] {
            assert!(!valid(bad), "reason: {bad:?}");
        }
    }

    #[test]
    fn two_names_that_read_alike_are_one() {
        for other in [
            "花店 小林",
            "花店.小林",
            "花店-小林",
            "花店_小林",
            "花店小林",
        ] {
            assert!(alike("花店小林", other), "reason: {other}");
        }
        assert!(alike("Anna É", "anna é"), "reason: capitals");
        assert!(!alike("花店小林", "花店小森"), "reason: another");
        assert!(!alike("ann", "anna"), "reason: longer");
    }
}
