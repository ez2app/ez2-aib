// SPDX-License-Identifier: Apache-2.0
//! Which files of a plugin or theme are handed to the AI on the owner's computer (IFACE-host-site-ai
//! r1 b; afb95 M1, M3, L4). Pure: names and bytes in, yes or no out.
//!
//! * **Only code and text**, by the list [`EXTS`]. Pictures, fonts and archives are left out; a push
//!   does not remove what its package does not hold, so they stay on the site.
//! * **Never** a hidden name, `wp-config*`, `node_modules`, or a file an AI program takes for its own
//!   orders when it opens a folder ([`orders_an_ai`]): a site that was broken into would otherwise
//!   tell the owner's AI what to do.
//! * **Not data**: under `cache`, `logs`, `uploads` and the like a text file may be a customer's.
//! * **What was taken can be pushed back**: the names keep to the push package's rules, and to what
//!   both a Mac and Windows can write ([`portable`], [`twins`]).
//! * **A file that looks like it holds a secret is not handed out at all** ([`holds_secret`]). Not
//!   masked: a masked file pushed back would break the site. The search does not find every secret.

use std::collections::{BTreeMap, BTreeSet};

/// What is taken for code or text.
const EXTS: [&str; 23] = [
    "php", "phtml", "inc", "js", "mjs", "cjs", "jsx", "ts", "tsx", "vue", "css", "scss", "sass",
    "less", "json", "html", "htm", "twig", "txt", "md", "xml", "po", "pot",
];
/// Of those, what may be somebody's data when it lies in one of [`DATA_DIRS`].
const DATA_EXTS: [&str; 6] = ["json", "html", "htm", "txt", "md", "xml"];
const DATA_DIRS: [&str; 10] = [
    "cache", "caches", "log", "logs", "backup", "backups", "uploads", "upload", "tmp", "temp",
];

/// A file name an AI program reads as instructions by itself, whatever its case: `CLAUDE.md`,
/// `CLAUDE.local.md`, `AGENTS.md`, `AGENTS.override.md`, `GEMINI.md`, ….
fn orders_an_ai(lower: &str) -> bool {
    let Some(stem) = lower.strip_suffix(".md") else {
        return false;
    };
    stem == "copilot-instructions"
        || matches!(
            stem.split('.').next(),
            Some("claude" | "agents" | "agent" | "gemini" | "grok")
        )
}

/// Whether both a Mac and Windows can write the name as it is.
fn portable(seg: &str) -> bool {
    let stem = seg.split('.').next().unwrap_or("").to_ascii_lowercase();
    let device = matches!(stem.as_str(), "con" | "prn" | "aux" | "nul")
        || (stem.len() == 4
            && (stem.starts_with("com") || stem.starts_with("lpt"))
            && stem.ends_with(|c: char| c.is_ascii_digit()));
    !device
        && !seg.ends_with(['.', ' '])
        && !seg.contains(['<', '>', ':', '"', '|', '?', '*'])
        && seg.chars().all(|c| !c.is_control())
}

/// Whether a file at `path` (`<slug>/…`) is one to hand out, by its name alone.
pub fn by_name(path: &str) -> bool {
    let segs: Vec<String> = path.split('/').map(str::to_ascii_lowercase).collect();
    let Some((name, dirs)) = segs.split_last() else {
        return false;
    };
    let Some((_, ext)) = name.rsplit_once('.') else {
        return false;
    };
    EXTS.contains(&ext)
        && segs
            .iter()
            .all(|s| !s.starts_with('.') && s != "node_modules")
        && !name.starts_with("wp-config")
        && !orders_an_ai(name)
        && path.split('/').all(portable)
        && !(DATA_EXTS.contains(&ext)
            && dirs.iter().skip(1).any(|d| DATA_DIRS.contains(&d.as_str())))
}

/// The names and folders that differ from another one by case alone: on a Mac or Windows one of
/// the two would land on the other. Every one of such a set, lower-cased.
pub fn twins<'a>(paths: impl Iterator<Item = &'a str>) -> BTreeSet<String> {
    let mut seen: BTreeMap<String, &str> = BTreeMap::new();
    let mut out = BTreeSet::new();
    for p in paths {
        let ends = p.match_indices('/').map(|(i, _)| i).chain([p.len()]);
        for end in ends {
            let (part, low) = (&p[..end], p[..end].to_lowercase());
            if *seen.entry(low.clone()).or_insert(part) != part {
                out.insert(low);
            }
        }
    }
    out
}

/// Whether `path` or one of its folders is in `twins`.
pub fn has_twin(path: &str, twins: &BTreeSet<String>) -> bool {
    let low = path.to_lowercase();
    let mut ends = low.match_indices('/').map(|(i, _)| i).chain([low.len()]);
    ends.any(|end| twins.contains(&low[..end]))
}

/// Keys of well-known services: how they start, and how many letters, digits, `_` or `-` follow.
const STARTS: [(&[u8], usize); 17] = [
    (b"AKIA", 16),
    (b"ASIA", 16),
    (b"AIza", 30),
    (b"sk_live_", 16),
    (b"sk_test_", 16),
    (b"rk_live_", 16),
    (b"whsec_", 16),
    (b"sk-", 20),
    (b"ghp_", 20),
    (b"gho_", 20),
    (b"ghs_", 20),
    (b"github_pat_", 20),
    (b"glpat-", 16),
    (b"xoxb-", 16),
    (b"xoxp-", 16),
    (b"SG.", 20),
    (b"ya29.", 20),
];
/// What a secret is called, anywhere in a name.
const NAMES: [&[u8]; 4] = [b"key", b"secret", b"password", b"token"];
/// The shortest fixed text after such a name that counts.
const VALUE_MIN: usize = 16;

fn word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    let rest = hay.get(from..)?;
    rest.windows(needle.len())
        .position(|w| w == needle)
        .map(|i| from + i)
}

/// Whether the text after a secret's name is one somebody made up by machine: long, in one piece,
/// letters and digits together or case that keeps changing. `my_plugin_settings_title` is a name.
/// Small letters alone count too when nothing parts them, or as four words of four: the passwords
/// Google gives an app (afb95).
fn made_up(v: &[u8]) -> bool {
    // the field names Advanced Custom Fields writes under `key` in every theme that uses it
    let acf: [&[u8]; 3] = [b"field_", b"group_", b"layout_"];
    let field = |b: &u8| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_';
    let small = |w: &[u8]| w.iter().all(u8::is_ascii_lowercase);
    let fours: Vec<&[u8]> = v.split(|b| *b == b' ').collect();
    if fours.len() == 4 && fours.iter().all(|w| w.len() == 4 && small(w)) {
        return true;
    }
    if v.len() >= VALUE_MIN && small(v) {
        return true;
    }
    if v.len() < VALUE_MIN
        || !v.iter().all(|b| word(*b) || b"+/=.~!@#$%^&*:".contains(b))
        || (acf.iter().any(|p| v.starts_with(p)) && v.iter().all(field))
    {
        return false;
    }
    let letters: Vec<u8> = v.iter().copied().filter(u8::is_ascii_alphabetic).collect();
    let turns = letters
        .windows(2)
        .filter(|w| w[0].is_ascii_lowercase() != w[1].is_ascii_lowercase())
        .count();
    // `someLongSettingName` turns twice a word, at most once in three letters
    let mixed = turns >= 5 && turns * 3 > letters.len();
    (!letters.is_empty() && v.iter().any(u8::is_ascii_digit)) || mixed
}

/// The quoted text given to the name that ends at or after `at`: `name = '…'`, `'name' => "…"`,
/// `name: "…"`, `define('NAME', '…')`.
fn given(text: &[u8], at: usize) -> Option<&[u8]> {
    let skip = |mut i: usize, ok: &dyn Fn(u8) -> bool| {
        while text.get(i).is_some_and(|b| ok(*b)) {
            i += 1;
        }
        i
    };
    let blank = |b: u8| matches!(b, b' ' | b'\t' | b'\r' | b'\n');
    let i = skip(at, &word);
    let i = skip(i, &|b| matches!(b, b'\'' | b'"' | b']' | b'\\'));
    let i = skip(i, &blank);
    let sep = skip(i, &|b| matches!(b, b'=' | b'>' | b':' | b','));
    if sep == i {
        return None;
    }
    let i = skip(sep, &blank);
    let i = skip(i, &|b| b == b'\\');
    let quote = *text.get(i).filter(|b| matches!(b, b'\'' | b'"' | b'`'))?;
    let rest = &text[i + 1..];
    let end = rest
        .iter()
        .take(4096)
        .position(|b| *b == quote || *b == b'\\')?;
    Some(&rest[..end])
}

/// Whether a file looks like it holds a secret (afb95 M1): a private key, a key of a well-known
/// service, or a made-up text under a secret's name.
pub fn holds_secret(text: &[u8]) -> bool {
    let mut at = 0;
    while let Some(i) = find(text, b"-----BEGIN ", at) {
        let line = &text[i..text.len().min(i + 64)];
        if find(line, b"PRIVATE KEY", 0).is_some() {
            return true;
        }
        at = i + 1;
    }
    for (start, more) in STARTS {
        let mut at = 0;
        while let Some(i) = find(text, start, at) {
            let tail = &text[i + start.len()..];
            let n = tail.iter().take_while(|b| word(**b)).count();
            let begins = i == 0 || !word(text[i - 1]);
            // `sk-` starts many a CSS class: a key has digits
            let digits = tail[..n].iter().any(u8::is_ascii_digit);
            if begins && n >= more && digits {
                return true;
            }
            at = i + 1;
        }
    }
    let low = text.to_ascii_lowercase();
    NAMES.iter().any(|name| {
        let mut at = 0;
        while let Some(i) = find(&low, name, at) {
            at = i + name.len();
            if given(text, at).is_some_and(made_up) {
                return true;
            }
        }
        false
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn code_and_text_by_their_names() {
        for yes in [
            "foo/foo.php",
            "foo/Readme.TXT",
            "foo/src/app.tsx",
            "foo/cache/class-cache.php",
            "foo/inc/logs/view.js",
            "foo/languages/foo-zh_TW.po",
            "cache/readme.txt",
            "foo/claude/a.md",
            "foo/agents-list.md",
            "foo/common.php",
        ] {
            assert!(by_name(yes), "reason: {yes}");
        }
        for no in [
            "foo/logo.png",
            "foo/logo.svg",
            "foo/font.woff2",
            "foo/LICENSE",
            "foo/dump.sql",
            "foo/old.php.bak",
            "foo/key.pem",
            "foo/x.phar",
            "foo/.env.php",
            "foo/.claude/settings.json",
            "foo/wp-config.php",
            "foo/WP-Config-old.php",
            "foo/node_modules/a/index.js",
            "foo/cache/orders.json",
            "foo/a/Logs/b/mail.txt",
            "foo/uploads/list.xml",
        ] {
            assert!(!by_name(no), "reason: {no}");
        }
    }

    /// afb95 M3: a file an AI program obeys by itself is not brought onto the owner's computer.
    #[test]
    fn what_an_ai_takes_for_orders_stays_on_the_site() {
        for no in [
            "foo/CLAUDE.md",
            "foo/claude.md",
            "foo/sub/Claude.local.md",
            "foo/AGENTS.md",
            "foo/agents.override.md",
            "foo/AGENT.md",
            "foo/Gemini.MD",
            "foo/GROK.md",
            "foo/copilot-instructions.md",
        ] {
            assert!(!by_name(no), "reason: {no}");
        }
    }

    #[test]
    fn only_names_both_systems_can_write() {
        for no in [
            "foo/aux.php",
            "foo/COM1.js",
            "foo/a:b.php",
            "foo/what?.php",
            "foo/dir./a.php",
            "foo/dir /a.php",
            "foo/a\u{85}.php",
        ] {
            assert!(!by_name(no), "reason: {no:?}");
        }
        let all = [
            "foo/Lib/a.php",
            "foo/lib/b.php",
            "foo/readme.md",
            "foo/README.md",
            "foo/x.php",
        ];
        let t = twins(all.into_iter());
        let alone: Vec<&str> = all.into_iter().filter(|p| !has_twin(p, &t)).collect();
        assert_eq!(alone, ["foo/x.php"]);
        assert!(twins(["foo/a/x.php", "foo/a/y.php"].into_iter()).is_empty());
    }

    // put together here, so that this file holds none itself
    fn made(parts: &[&str]) -> Vec<u8> {
        parts.concat().into_bytes()
    }

    #[test]
    fn a_secret_is_seen() {
        let v = "q8Zr2Lm9Xc4Tn7Vb";
        for (what, text) in [
            ("pem", made(&["x\n-----BEGIN ", "RSA PRIVATE KEY-----\n"])),
            ("aws", made(&["a AK", "IA", "ABCDEFGH12345678 b"])),
            ("stripe", made(&["'sk_", "live_", v, "'"])),
            ("openai", made(&["\"sk", "-proj-", v, v, "\""])),
            ("github", made(&["gh", "p_", v, v])),
            ("assign", made(&["$api_Key = '", v, "';"])),
            ("array", made(&["'client_secret'  =>\n  \"", v, "\","])),
            ("json", made(&["{\"accessToken\": \"", v, "\"}"])),
            ("define", made(&["define( 'SMTP_PASSWORD', '", v, "' );"])),
            ("index", made(&["$o['token'] = '", v, "';"])),
            ("compare", made(&["if ($token === '", v, "')"])),
            ("letters", made(&["key: 'qZrLmXcTnVbQwErT'"])),
            ("app", made(&["'smtp_password' => 'abcd", "efghijklmnop'"])),
            (
                "app_fours",
                made(&["'password' => 'abcd ", "efgh ijkl mnop'"]),
            ),
            ("not_acf", made(&["'key' => 'field_", v, "'"])),
            ("in_json", made(&["\"{\\\"key\\\":\\\"", v, "\\\"}\""])),
        ] {
            assert!(holds_secret(&text), "reason: {what}");
        }
    }

    #[test]
    fn ordinary_code_is_not_a_secret() {
        for (what, text) in [
            ("public", "-----BEGIN PUBLIC KEY-----".to_owned()),
            ("name", "'api_key' => 'my_plugin_settings_title'".into()),
            ("short", "'token' => 'a1b2c3'".into()),
            ("fifteen", "'token' => 'a1b2c3d4e5f6a7b'".into()),
            (
                "variable",
                "$token = get_option('my_plugin_2_option_name');".into(),
            ),
            ("acf", "'key' => 'field_5f1a2b3c4d5e6',".into()),
            (
                "words",
                "'password' => __('Enter 16 characters or more')".into(),
            ),
            (
                "css",
                ".task-list-item-checkbox-wrapper{} .sk-folding-cube-large-item{}".into(),
            ),
            ("small", "'key' => 'fifteenletterss'".into()),
            ("fives", "'password' => 'enter your new word'".into()),
            ("camel", "key:'someLongSettingName'".into()),
            ("none", "echo 'q8Zr2Lm9Xc4Tn7Vb';".into()),
        ] {
            assert!(!holds_secret(text.as_bytes()), "reason: {what}");
        }
    }
}
