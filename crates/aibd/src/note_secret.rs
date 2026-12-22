//! Whether words hold what looks like a password or a key ([`secret`]): a note with one is not
//! told to a seat by itself ([`crate::seat_brief`]). It errs on the side of yes: a note left out
//! costs one line less, one let out has gone to another company. It cannot know every form, so
//! it is no reason to write a password in a note.
//!
//! A git commit, a sha256, a branch's name, a path and a sentence about a password are none.

use regex::Regex;
use std::sync::OnceLock;

/// How far after a name its value is looked for, in characters.
const NEAR: usize = 60;

struct Rules {
    /// Names whose value is a secret whatever it looks like.
    strong: Regex,
    /// Names that are also ordinary words: their value must look like one.
    weak: Regex,
    /// `key` on its own: a longer value.
    key: Regex,
    /// What stands between a name and its value, right after the name or a few words on.
    sep: Regex,
    /// `Authorization` and its kinds.
    auth: Regex,
    /// A web or database address with a password in it.
    address: Regex,
    /// The start of a key the companies give out.
    known: Regex,
}

fn rules() -> Option<&'static Rules> {
    static R: OnceLock<Option<Rules>> = OnceLock::new();
    R.get_or_init(|| {
        let r = |s: &str| Regex::new(s).ok();
        Some(Rules {
            strong: r(
                r"(?i)password|passwd|passphrase|passcode|pwd|(?-u:\b)pin(?-u:\b)|(?-u:\b)otp(?-u:\b)|密碼|密码|帳密|账密|口令|通行碼|通行码|驗證碼|验证码|認證碼|认证码|パスワード|暗証番号|비밀번호|암호",
            )?,
            weak: r(
                r"(?i)(?-u:\b)pass(?-u:\b)|secret|token|credential|(api|access|private|signing|auth)[ _-]?key|金鑰|金钥|密鑰|密钥|鑰匙|钥匙|憑證|凭证|授權碼|授权码|キー|トークン|토큰|인증키",
            )?,
            key: r(r"(?i)((?-u:\b)|[_-])key(?-u:\b)")?,
            sep: r(r"=>|->|[:=→|是為为]")?,
            auth: r(
                r#"(?i)(?-u:\b)(bearer\s+[!-~]{8,}|basic\s+[A-Za-z0-9+/_-]{8,}=|basic\s+[A-Za-z0-9+/_-]*[0-9][A-Za-z0-9+/_-]{5,}|authorization["'`]?\s*[:=]\s*["'`]?[!-~]*[0-9][!-~]{5,})"#,
            )?,
            address: r(r"://[^\s/@]*:([^\s@]+)@|://[^\s/@:]{16,}@")?,
            known: r(
                r"(?-u:\b)(sk[-_]|rk_live_|pk_live_|xai-|gsk_|hf_|npm_|pypi-|glpat-|gh[pousr]_|github_pat_|xox[a-z]-|xapp-|AIza|ya29\.|AKIA|ASIA|SG\.|shp[a-z]{2}_|whsec_|dop_v1_|AGE-SECRET-KEY-|eyJ)[A-Za-z0-9_-]{12,}",
            )?,
        })
    })
    .as_ref()
}

/// Whether `t` holds what looks like a password or a key.
pub fn secret(t: &str) -> bool {
    // no rule: no note goes out
    let Some(r) = rules() else { return true };
    let t = plain(t);
    t.contains("PRIVATE KEY")
        || r.known.is_match(&t)
        || r.auth.is_match(&t)
        || r.address.captures_iter(&t).any(|c| {
            // `host:3000/@x` is a port and a path
            c.get(1).is_none_or(|p| {
                let port = p.as_str().trim_start_matches(|c: char| c.is_ascii_digit());
                port.len() == p.as_str().len() || !port.starts_with('/')
            })
        })
        || named(r, &t)
        || t.split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=')))
            .any(random)
}

/// The full-width letters, digits and most signs as the plain ones, and what shows nothing left out.
fn plain(t: &str) -> String {
    t.chars()
        .filter(|c| !matches!(c, '\u{200B}'..='\u{200F}' | '\u{2060}' | '\u{FEFF}' | '\r'))
        .map(|c| match c {
            // these end a sentence
            '，' | '；' | '！' | '？' => c,
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            '\u{3000}' => ' ',
            c => c,
        })
        .collect()
}

/// A name with its value after it.
fn named(r: &Rules, t: &str) -> bool {
    let after = |re: &Regex, ok: &dyn Fn(&str, By) -> bool| {
        re.find_iter(t).any(|m| {
            let rest = near(&t[m.end()..]);
            let sep = r.sep.find(rest);
            words(rest).enumerate().any(|(n, (at, w))| {
                let by = match sep {
                    Some(s) if s.end() <= at && n_after(rest, s.end(), at) => {
                        if rest[s.end()..at].chars().all(is_dress) {
                            By::Sign
                        } else {
                            By::SignFar
                        }
                    }
                    _ if n == 0 => By::Nothing,
                    _ => By::Later,
                };
                !w.contains("://") && ok(w, by)
            })
        })
    };
    let digit = |w: &str| w.chars().any(|c| c.is_ascii_digit());
    let letter = |w: &str| w.chars().any(|c| c.is_ascii_alphabetic());
    let odd = |w: &str| w.chars().any(|c| !c.is_ascii_alphabetic());
    after(&r.strong, &|w, by| match by {
        By::Sign | By::SignFar => w.len() >= 4,
        By::Nothing => w.len() >= 4 && digit(w),
        By::Later => w.len() >= 6 && digit(w) && letter(w),
    }) || after(&r.weak, &|w, by| match by {
        By::Sign => w.len() >= 6 && odd(w),
        By::SignFar => w.len() >= 8 && digit(w),
        By::Nothing => w.len() >= 8 && digit(w) && letter(w),
        By::Later => false,
    }) || after(&r.key, &|w, by| match by {
        By::Sign | By::SignFar => w.len() >= 8 && digit(w),
        By::Nothing => {
            w.len() >= 16 && digit(w) && letter(w) && w.chars().all(|c| c.is_ascii_alphanumeric())
        }
        By::Later => false,
    })
}

/// How a value stands to its name.
#[derive(Clone, Copy)]
enum By {
    /// Right after `:`, `=`, 是 and the like.
    Sign,
    /// The first after such a sign, with words between.
    SignFar,
    /// The first after the name, no sign between.
    Nothing,
    /// One further on.
    Later,
}

/// Whether the word at `at` is the first one after `from`.
fn n_after(rest: &str, from: usize, at: usize) -> bool {
    words(&rest[from..])
        .next()
        .is_some_and(|(i, _)| from + i == at)
}

/// What follows a name: to the end of its sentence, or the next line when there is nothing on
/// this one.
fn near(rest: &str) -> &str {
    let end = rest.char_indices().nth(NEAR).map_or(rest.len(), |(i, _)| i);
    let rest = &rest[..end];
    let line = rest.find('\n').map_or(rest.len(), |i| {
        if rest[..i].chars().any(|c| !is_dress(c) && !is_sep(c)) {
            i
        } else {
            let from = i + 1;
            let next = rest[from..].trim_start_matches(|c: char| c.is_whitespace());
            let skipped = rest.len() - next.len();
            next.find('\n').map_or(rest.len(), |n| skipped + n)
        }
    });
    let line = &rest[..line];
    &line[..line.find(['。', '；', '，']).unwrap_or(line.len())]
}

fn is_sep(c: char) -> bool {
    matches!(c, ':' | '=' | '>' | '-' | '→' | '|' | '是' | '為' | '为')
}

/// Quotes, brackets and marks around a word.
fn is_dress(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '"' | '\''
                | '`'
                | '*'
                | '|'
                | '('
                | ')'
                | '['
                | ']'
                | '{'
                | '}'
                | '<'
                | '>'
                | '-'
                | '「'
                | '」'
                | '『'
                | '』'
                | ','
                | ';'
        )
}

/// The plain words in `s` and where each starts, their marks taken off.
fn words(s: &str) -> impl Iterator<Item = (usize, &str)> {
    s.split(|c: char| !c.is_ascii_graphic()).filter_map(|w| {
        let cut = |c: char| is_dress(c) || matches!(c, ':' | '=' | '.');
        let w = w.trim_start_matches(cut).trim_end_matches(cut);
        // `w` is a part of `s`: how far in it starts
        (!w.is_empty()).then(|| (w.as_ptr() as usize - s.as_ptr() as usize, w))
    })
}

/// A run of letters and digits that nobody writes by hand.
fn random(w: &str) -> bool {
    let has = |w: &str, f: fn(&char) -> bool| w.chars().any(|c| f(&c));
    let mixed = |w: &str| {
        has(w, char::is_ascii_uppercase)
            && has(w, char::is_ascii_lowercase)
            && has(w, char::is_ascii_digit)
    };
    let parts = || w.split(['/', '+', '=']);
    // a key as long as a cloud's, `/` and `+` in it; a path's parts are words
    (w.len() >= 40 && parts().any(|p| p.len() >= 6 && mixed(p)))
        || parts().any(|p| {
            let digits = p.chars().filter(char::is_ascii_digit).count();
            (p.len() >= 24 && mixed(p) && digits >= 2)
                // hexadecimal: 40 is a commit and 64 a file's sha256
                || (p.len() >= 32
                    && !matches!(p.len(), 40 | 64)
                    && p.chars().all(|c| c.is_ascii_hexdigit())
                    && has(p, char::is_ascii_digit)
                    && has(p, char::is_ascii_alphabetic))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (All of them made up here; those that start as a real one does are put together.)
    #[test]
    fn what_looks_like_a_password_or_a_key_is_one() {
        for yes in [
            // names and signs
            "password: fake-word-1",
            "password: fakefakefake",
            "Password=「fakeword」",
            "MYSQL_PASSWORD=fake_1234",
            "{\"password\": \"fakeword\"}",
            "**密碼**：fake1234",
            "| 密碼 | fake1234 |",
            "密碼：fake1234",
            "密码：fake1234",
            "密碼是 fake1234",
            "密碼是fakeword",
            "密碼 fake1234",
            "密碼fake1234",
            "帳號 someone / 密碼 fake22",
            "帳密：someone/fake22",
            "密碼：改成 Fake12345",
            "密碼（家裡 Wi-Fi）：fake1234",
            "密碼：\n\n- fake1234",
            "密碼＝ｆａｋｅ１２３４",
            "密\u{200B}碼：fake1234",
            "PIN：123456",
            "PIN 1234",
            "驗證碼 123456",
            "パスワード: fake1234",
            "비밀번호: fake1234",
            // weaker names
            "API_KEY=\"0f9e8d7c6b5a\"",
            "設定 `token` = fake123def456",
            "token fake123def456",
            "金鑰：fake123def456",
            "金钥：換成 fake123def456",
            "client_secret: fake-123",
            "key: 0f9e8d7c0f9e8d7c0f9e8d7c0f9e8d7c",
            "key 是 0f9e8d7c0f9e8d7c",
            // in an address or a header
            "postgres://someone:fakeword@db.example.com/x",
            "redis://:fakeword@example.com:6379",
            "https://example.com/a 和 https://someone:fa/ke@example.com",
            "Authorization: Bearer fakefakefake",
            "用 bearer 0f9e8d7c0f9e",
            "Authorization: Basic ZmFrZTpmYWtl==",
            // by their looks
            "-----BEGIN OPENSSH PRIVATE KEY-----",
            concat!("用 sk-", "fakefakefakefakefake 測"),
            concat!("AI", "zaFAKEFAKEFAKEFAKEFAKEFAKE"),
            concat!("xa", "i-fakefakefakefakefake"),
            concat!("gh", "p_fakefakefakefakefake"),
            concat!("git", "hub_pat_fakefakefakefake"),
            concat!("AK", "IAFAKEFAKEFAKEFAKE"),
            "Fak3Fak3Fak3Fak3Fak3Fak3Fak3Fak3Fak3Fak3Fak3",
            "看 Fake/FAKE1fake+FAKE2fake/FAKE3fake+FAKE4 這個",
            "0f9e8d7c0f9e8d7c0f9e8d7c0f9e8d7c",
        ] {
            assert!(secret(yes), "reason: let_out {yes}");
        }
    }

    #[test]
    fn a_sentence_a_path_and_a_commit_are_none() {
        for no in [
            "密碼：之後再改",
            "密码：之后再改",
            "密碼欄位要改成必填，見第 1234 項",
            "密碼：****",
            "token 用完了，password 欄位要改成必填",
            "這週 token 用了 1234567 個",
            "secret: rotation",
            "token: https://example.com/a1b2c3",
            "key: value",
            "monkey: banana1234",
            "spinner: 123456",
            "看 https://example.com/ez2/aib/blob/main/crates/aibd/src/seat_brief.rs#L10",
            "開 http://localhost:3000/@vite/client",
            "git@github.com:ez2app/ez2-aib.git",
            "提交 0123456789abcdef0123456789abcdef01234567",
            "sha256 0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            "claude-wip-brain-notes-1223-and-a-long-name-of-a-branch-with-dashes",
            "ez2app/ez2/aib/blob/main/crates/aibd/src/seats/more/and/more",
            "the task-force-of-the-long-name and a basic knowledge",
            "2026-12-23 04:10 開會，下午 3 點",
        ] {
            assert!(!secret(no), "reason: kept_for_nothing {no}");
        }
    }
}
