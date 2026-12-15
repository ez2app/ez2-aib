//! The passwords and tokens in a command, written `***` before the record is kept
//! (2.1.5 做法 r3 §2, afb95 r3 L6). Read as text, the way a shell splits words: it knows the
//! usual ways a secret is given on a command line, and no others (`redis-cli -a …` is one it
//! does not know); the length rule of [`super::scrub`] still holds for the rest.

/// What a secret is written as.
const MASK: &str = "***";

/// How deep a command inside a quoted word inside a command is read; deeper is masked whole.
const DEPTH: usize = 8;

/// The programs whose `-p` is a password (`psql -p` is a port, `cargo test -p` a package).
const PASS_P: [&str; 6] = [
    "mysql",
    "mysqldump",
    "mysqladmin",
    "mariadb",
    "mariadb-dump",
    "sshpass",
];

/// A name holding one of these names a secret.
const NAMES: [&str; 5] = ["password", "passwd", "secret", "token", "key"];

/// A flag ending in one of these takes a secret as its next word.
const FLAGS: [&str; 7] = [
    "password",
    "passwd",
    "secret",
    "token",
    "api-key",
    "apikey",
    "access-key",
];

/// curl's flags of one letter that take nothing, so `-u` may stand behind them (`-su`).
const CURL_BARE: [char; 14] = [
    's', 'S', 'k', 'L', 'f', 'v', 'i', 'I', 'g', 'N', 'G', '4', '6', 'j',
];

/// What the next word is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Next {
    Any,
    /// A secret.
    Value,
    /// What an `Authorization:` header says: a scheme and then the secret, or the secret.
    Header,
    /// `curl -u`: `user:password`, or a user alone.
    User,
    /// `curl -b`: cookies (`name=value`), or a file's name.
    Cookie,
    /// `=` with blanks around it, after `$env:NAME` (PowerShell).
    Assign,
}

/// `text` with its secrets masked.
pub(super) fn secrets(text: &str) -> String {
    masked(&json(text), 0)
}

/// `value` masked; a `$` before a `(` stays, so what is run in its place is still seen to be.
fn hide(value: &str) -> &str {
    if value == "$" || value.contains(MASK) {
        value
    } else {
        MASK
    }
}

fn masked(text: &str, depth: usize) -> String {
    if depth > DEPTH {
        return MASK.to_owned();
    }
    // a header's line in quotes: all it holds
    if let Some(name) = text.get(..7).filter(|n| n.eq_ignore_ascii_case("cookie:")) {
        return format!("{name} {MASK}");
    }
    let mut out = String::with_capacity(text.len());
    let mut next = Next::Any;
    let (mut pass_p, mut curl, mut ssh, mut shell) = (false, false, false, false);
    for (word, w) in pieces(text) {
        if !word {
            out.push_str(w);
            // another command begins (`2>&1` is none)
            if w.contains([';', '|', '&', '\n']) && !w.contains('>') {
                next = Next::Any;
                (pass_p, curl, ssh, shell) = (false, false, false, false);
            }
            continue;
        }
        let bare = w.trim_matches(['"', '\'']);
        let low = bare.to_ascii_lowercase();
        // a command of its own in a quoted word: `bash -lc '…'`, `ssh host '…'`
        let script = std::mem::replace(&mut shell, false) || ssh;
        match std::mem::replace(&mut next, Next::Any) {
            Next::Value if !low.starts_with("--") => {
                out.push_str(hide(w));
                continue;
            }
            Next::Cookie => {
                out.push_str(if bare.contains('=') { MASK } else { w });
                continue;
            }
            Next::Header if scheme(&low) => {
                out.push_str(w);
                next = Next::Value;
                continue;
            }
            Next::Header => {
                out.push_str(hide(w));
                continue;
            }
            Next::User => {
                out.push_str(if bare.contains(':') { MASK } else { w });
                continue;
            }
            Next::Assign if low == "=" => {
                out.push_str(w);
                next = Next::Value;
                continue;
            }
            Next::Any | Next::Value | Next::Assign => {}
        }
        match program(&low) {
            "curl" => curl = true,
            "ssh" => (ssh, pass_p) = (true, false),
            p if PASS_P.contains(&p) => pass_p = true,
            _ => {}
        }
        if pass_p && bare.starts_with("-p") {
            pass_p = false;
            if bare == "-p" {
                out.push_str(w);
                next = Next::Value;
            } else {
                out.push_str("-p");
                out.push_str(MASK);
            }
            continue;
        }
        if let Some((flag, user)) = login(bare).filter(|_| curl) {
            if user.is_empty() {
                out.push_str(w);
                next = Next::User;
                continue;
            }
            if user.contains(':') {
                out.push_str(flag);
                out.push_str(MASK);
                continue;
            }
        }
        if curl && (bare == "-b" || bare == "--cookie") {
            out.push_str(w);
            next = Next::Cookie;
            continue;
        }
        let jar = ["--cookie=", "-b"].iter().find(|f| bare.starts_with(**f));
        if let Some(flag) = jar.filter(|f| curl && bare[f.len()..].contains('=')) {
            out.push_str(flag);
            out.push_str(MASK);
            continue;
        }
        // one with a blank in it is read inside its quotes, below
        let jar = low.strip_prefix("cookie:").unwrap_or_default();
        if !jar.is_empty() && !jar.contains(char::is_whitespace) {
            out.push_str("Cookie:");
            out.push_str(MASK);
            continue;
        }
        if let Some(said) = low.strip_prefix("authorization:") {
            if said.is_empty() || scheme(said) {
                out.push_str(w);
                next = if said.is_empty() {
                    Next::Header
                } else {
                    Next::Value
                };
                continue;
            }
            if !said.contains(char::is_whitespace) {
                out.push_str("Authorization:");
                out.push_str(MASK);
                continue;
            }
        }
        // `X-Api-Key: …`; `key::` is a test's name
        if low.ends_with(':') && !low.ends_with("::") && names_one(&low) {
            out.push_str(w);
            next = Next::Header;
            continue;
        }
        if low.starts_with('$') && !low.contains('=') && names_one(&low) {
            out.push_str(w);
            next = Next::Assign;
            continue;
        }
        if takes_one(&low) {
            out.push_str(w);
            next = Next::Value;
            continue;
        }
        shell = runs_text(&low);
        let blank = w.contains(char::is_whitespace);
        if let Some(said) = assigned(w).filter(|_| !(script && blank)) {
            out.push_str(&said);
            continue;
        }
        if blank {
            quoted(&mut out, w, depth);
        } else {
            out.push_str(&no_login(w));
        }
    }
    out
}

/// `word` with each `name=value` of a secret's masked, up to a `&`; none: there is none, or one
/// stands behind a blank and is read as a command's words are.
fn assigned(word: &str) -> Option<String> {
    let mut out = String::with_capacity(word.len());
    let mut from = 0;
    for (at, _) in word.match_indices('=') {
        let head = &word[..at];
        if at < from || !names_one(&last_name(head).to_ascii_lowercase()) {
            continue;
        }
        if head.contains(char::is_whitespace) {
            return None;
        }
        let value = &word[at + 1..];
        let quoted = value.starts_with(['"', '\'']);
        let end = value.find('&').filter(|_| !quoted).unwrap_or(value.len());
        out.push_str(&no_login(&word[from..=at]));
        out.push_str(hide(&value[..end]));
        // the quote the whole word is in stays closed
        let q = head.chars().next().filter(|c| matches!(c, '"' | '\''));
        out.extend(q.filter(|_| end == value.len()));
        from = at + 1 + end;
    }
    out.push_str(&no_login(&word[from..]));
    (from > 0).then_some(out)
}

/// `"name":"value"` of a secret's masked, wherever it stands (`\"` too), a number's as well.
fn json(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("\":") {
        let (before, after) = rest.split_at(at + 2);
        out.push_str(before);
        rest = after;
        let name = last_name(before[..at].trim_end_matches('\\'));
        let value = after.trim_start();
        let close = if value.starts_with("\\\"") {
            "\\\""
        } else {
            "\""
        };
        if !names_one(&name.to_ascii_lowercase()) {
            continue;
        }
        let digits = value.find(|c: char| !(c.is_ascii_digit() || matches!(c, '-' | '.')));
        let digits = digits.unwrap_or(value.len());
        let (value, end) = match value.strip_prefix(close) {
            Some(v) if close == "\"" => (v, closes(v, close)),
            Some(v) => (v, v.find(close)),
            None if digits > 0 => (value, Some(digits)),
            None => continue,
        };
        out.push_str(&after[..after.len() - value.len()]);
        out.push_str(MASK);
        rest = &value[end.unwrap_or(value.len())..];
    }
    out.push_str(rest);
    out
}

/// curl's `-u` or `--user=` at the start of `word`, and what is joined to it.
fn login(word: &str) -> Option<(&str, &str)> {
    if word == "--user" {
        return Some((word, ""));
    }
    if let Some(user) = word.strip_prefix("--user=") {
        return Some(("--user=", user));
    }
    let letters = word.strip_prefix('-')?;
    let user = letters.trim_start_matches(CURL_BARE).strip_prefix('u')?;
    Some((&word[..word.len() - user.len()], user))
}

/// `text` as words (`true`) and what is between them (`false`), in order and whole. A quoted
/// part belongs to its word, blanks and all; one never closed runs to the end.
fn pieces(text: &str) -> Vec<(bool, &str)> {
    let mut out = Vec::new();
    let (mut start, mut word) = (0, false);
    let (mut quote, mut escaped) = (None, false);
    for (i, c) in text.char_indices() {
        let plain = quote.is_none() && !escaped;
        let between = plain && (c.is_whitespace() || ";|&<>()".contains(c));
        if word == between && i > start {
            out.push((word, &text[start..i]));
            start = i;
        }
        word = !between;
        if escaped {
            escaped = false;
            continue;
        }
        match quote {
            Some(q) if c == q => quote = None,
            Some('"') | None if c == '\\' => escaped = true,
            None if c == '"' || c == '\'' => quote = Some(c),
            _ => {}
        }
    }
    if start < text.len() {
        out.push((word, &text[start..]));
    }
    out
}

/// A word with blanks in it: what each of its quotes holds is read as a command is.
fn quoted(out: &mut String, word: &str, depth: usize) {
    let mut rest = word;
    while let Some(at) = rest.find(['"', '\'']) {
        let (before, from) = rest.split_at(at);
        out.push_str(&no_login(before));
        let (q, inside) = from.split_at(1);
        out.push_str(q);
        let end = closes(inside, q).unwrap_or(inside.len());
        out.push_str(&masked(&inside[..end], depth + 1));
        rest = &inside[end..];
        if let Some(after) = rest.strip_prefix(q) {
            out.push_str(q);
            rest = after;
        }
    }
    out.push_str(&no_login(rest));
}

/// Where the quote `q` closes in `inside`; a `\"` does not close a `"`.
fn closes(inside: &str, q: &str) -> Option<usize> {
    let mut escaped = false;
    for (i, _) in inside.char_indices() {
        if escaped {
            escaped = false;
        } else if inside[i..].starts_with(q) {
            return Some(i);
        } else if q == "\"" && inside[i..].starts_with('\\') {
            escaped = true;
        }
    }
    None
}

/// The program a word names: no folder, no `.exe`.
fn program(low: &str) -> &str {
    let name = low.rsplit(['/', '\\']).next().unwrap_or(low);
    name.strip_suffix(".exe").unwrap_or(name)
}

fn scheme(low: &str) -> bool {
    matches!(low, "bearer" | "basic" | "token")
}

/// A secret's name; `DB_PASS` and `MYSQL_PWD` are, `bypass` and the shell's own `PWD` are not.
fn names_one(low: &str) -> bool {
    let end = low.trim_end_matches(':').rsplit(['_', '-', '.']).next();
    let short = end == Some("pass") || (end == Some("pwd") && low.trim_end_matches(':') != "pwd");
    short || NAMES.iter().any(|n| low.contains(n))
}

/// A flag whose next word is a secret.
fn takes_one(low: &str) -> bool {
    let name = low.trim_start_matches('-');
    name.len() < low.len()
        && !name.contains('=')
        && !name.starts_with("no-")
        && FLAGS.iter().any(|f| name.ends_with(f))
}

/// A flag whose next word is a command: `-c`, `-lc`, PowerShell's `-Command`, cmd's `/c`.
fn runs_text(low: &str) -> bool {
    let short = low.strip_prefix('-').unwrap_or("");
    let letters = short.chars().all(|c| c.is_ascii_lowercase());
    low == "-command" || low == "/c" || (letters && short.ends_with('c'))
}

/// The name a `=` is after: the last run of a name's letters.
fn last_name(head: &str) -> &str {
    head.rsplit(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')))
        .next()
        .unwrap_or("")
}

/// `://user:password@` without the two.
fn no_login(word: &str) -> String {
    let mut out = String::with_capacity(word.len());
    let mut rest = word;
    while let Some(at) = rest.find("://") {
        let (before, after) = rest.split_at(at + 3);
        out.push_str(before);
        let end = after
            .find(['/', '?', '#', '"', '\''])
            .unwrap_or(after.len());
        let host = &after[..end];
        let login = host.rfind('@').filter(|a| host[..*a].contains(':'));
        rest = match login {
            Some(a) => {
                out.push_str(MASK);
                &after[a..]
            }
            None => after,
        };
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::secrets;

    /// Each way a secret is given: it is gone, and what stands beside it is not.
    #[test]
    fn a_secret_on_a_command_line_is_masked_whole() {
        for (given, kept) in [
            ("mysql -phunter2 shop", "mysql -p*** shop"),
            (
                "sudo /usr/bin/mysql -u a -p hunter2 shop",
                "sudo /usr/bin/mysql -u a -p *** shop",
            ),
            (
                "sshpass -phunter2 ssh -p 22 h 'cargo test -p aibd'",
                "sshpass -p*** ssh -p 22 h 'cargo test -p aibd'",
            ),
            ("a --password hunter2 b", "a --password *** b"),
            ("a --password=hunter2 b", "a --password=*** b"),
            ("a --token 'hunter2 x' b", "a --token *** b"),
            ("a -Token hunter2", "a -Token ***"),
            ("curl -u bob:hunter2 https://x.y", "curl -u *** https://x.y"),
            ("curl -ubob:hunter2 https://x.y", "curl -u*** https://x.y"),
            (
                "curl -H 'Authorization: Bearer hunter2' x",
                "curl -H 'Authorization: Bearer ***' x",
            ),
            (
                "curl -H \"X-Api-Key: hunter2\" x",
                "curl -H \"X-Api-Key: ***\" x",
            ),
            (
                "git clone https://bob:hunter2@x.y/z",
                "git clone https://***@x.y/z",
            ),
            (
                "DB_PASSWORD='hunter2 b' cargo test",
                "DB_PASSWORD=*** cargo test",
            ),
            ("my_secret=hunter2;cargo test", "my_secret=***;cargo test"),
            (
                "env \"API_KEY=hunter2 b\" cargo test",
                "env \"API_KEY=***\" cargo test",
            ),
            (
                "bash -lc 'TOKEN=hunter2 cargo test'",
                "bash -lc 'TOKEN=*** cargo test'",
            ),
            (
                "ssh h \"TOKEN=hunter2 cargo test\"",
                "ssh h \"TOKEN=*** cargo test\"",
            ),
            (
                "$env:API_TOKEN = 'hunter2'; cargo test",
                "$env:API_TOKEN = ***; cargo test",
            ),
            ("echo don't; PASSWORD=hunter2", "echo don't; PASSWORD=***"),
            // 18992, afb95 on dd2055918
            ("a --env=DB_PASSWORD=hunter2 b", "a --env=DB_PASSWORD=*** b"),
            ("a 'x?a=1&token=hunter2'", "a 'x?a=1&token=***'"),
            ("a 'key=hunter2&b=2'", "a 'key=***&b=2'"),
            (
                "a '{\"password\":\"hunter2\"}'",
                "a '{\"password\":\"***\"}'",
            ),
            (
                "a \"{\\\"a_token\\\": \\\"hunter2\\\"}\"",
                "a \"{\\\"a_token\\\": \\\"***\\\"}\"",
            ),
            ("MYSQL_PWD=hunter2 a", "MYSQL_PWD=*** a"),
            ("DB_PASS=hunter2 a", "DB_PASS=*** a"),
            ("curl -su bob:hunter2 x", "curl -su *** x"),
            ("curl -subob:hunter2 x", "curl -su*** x"),
            (
                "curl -H 'Cookie: sid=hunter2; b=c' x",
                "curl -H 'Cookie: ***' x",
            ),
            ("curl -b 'sid=hunter2' x", "curl -b *** x"),
            // afb95, 18992 on 26759c2bf
            ("curl -b'sid=hunter2' x", "curl -b*** x"),
            ("curl --cookie=sid=hunter2 x", "curl --cookie=*** x"),
            ("curl -H 'Cookie:sid=hunter2' x", "curl -H Cookie:*** x"),
            (
                "a https://bob:hunter2@x.y/?token=hunter2",
                "a https://***@x.y/?token=***",
            ),
            (
                "a '{\"password\":12345,\"b\":1}'",
                "a '{\"password\":***,\"b\":1}'",
            ),
            (
                "a '{\"password\":\"hun\\\"ter2\"}'",
                "a '{\"password\":\"***\"}'",
            ),
        ] {
            assert_eq!(secrets(given), kept, "reason: secret_kept {given}");
        }
    }

    /// What only looks like one is left as it was written.
    #[test]
    fn a_command_with_no_secret_is_left_as_it_is() {
        for c in [
            "cargo test -p aibd",
            "cargo test -p aibd -- key:: 2>&1",
            "psql -p 5432 shop",
            "mysql -P 3306 shop",
            "curl -u bob https://x.y",
            "curl -b jar.txt https://x.y",
            "PWD=/a OLDPWD=/b bypass=1 a",
            "a --password $(cat f) b",
            "a '{\"name\":\"b\"}' 'x?a=1&b=2'",
            "git clone ssh://git@x.y/z",
            "bash -lc 'cd \"a b\" && cargo test'",
            "echo \"a \\\"b c\\\" d\" 'e' f\\ g",
            "\"C:\\Program Files\\x.exe\" /c \"cargo test\"",
            "測試 '一 二' \"三",
            "",
        ] {
            assert_eq!(secrets(c), c, "reason: plain_words_masked");
        }
    }

    /// Quotes in quotes do not go on for ever.
    #[test]
    fn quotes_in_quotes_are_masked_past_a_depth() {
        let mut c = "a b".to_owned();
        for n in 0..40 {
            c = match n % 2 {
                0 => format!("'x {c}'"),
                _ => format!("\"x {c}\""),
            };
        }
        assert!(secrets(&c).len() <= c.len(), "reason: grown");
        let many = "'a \"".repeat(50_000);
        assert!(!secrets(&many).is_empty());
    }
}
