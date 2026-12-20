//! What a plugin says about itself besides what it runs (Andy 11-27 22:26:「每一個外掛也要有版本、
//! 開發者與對應資訊」; DESIGN-plugins-perf-clean-ebab8-1127 §A, 3e53b PRE-READ r1 A): who made
//! it, where it lives, its licence, the systems it is for, the permissions it says it needs, and
//! the day it was last updated. Every field may be left out (an older file lists with "—"); a
//! field that is there and cannot be read makes the file not understood, as any known field does.
//!
//! All of it is shown, none of it is believed: `developer` is the plugin's own word (a third
//! party may write "Ez2"; built-in is decided by aibd from where the plugin comes from, never
//! from here), and `permissions` is what the plugin *says* it needs (aibd decides every power
//! by its own code and reads this field for nothing). Text is checked so it cannot draw itself
//! as something else: length caps, no control characters and no direction controls (a
//! right-to-left override shows `exe.txt` as `txt.exe`).

use serde_json::{Map, Value};

pub const DEVELOPER_MAX: usize = 64;
pub const LICENSE_MAX: usize = 64;
pub const HOMEPAGE_MAX: usize = 200;
pub const PERMISSIONS_MAX: usize = 16;
/// One permission word's length cap.
pub const PERMISSION_WORD_MAX: usize = 64;

/// The systems a plugin may say it is for.
/// Linux since the claudebot design §6.11 (Andy 12-20: every program runs on macOS, Windows and
/// Linux).
pub const PLATFORMS: [&str; 3] = ["macos", "windows", "linux"];

/// The permission words this AIB knows how to say in words. A word not in it is shown as
/// "unknown", and the plugin is still listed (3e53b PRE-READ A).
pub const PERMISSIONS: [&str; 8] = [
    "accounts.relay",
    // r41 #13 aib-brain-lib: looks for libraries in the home folder; sets the library (owner)
    "files.read.home",
    "library.set",
    "hosts.read",
    // 「AIB 主機」 writes the space limit aib-lease picks by (afb95 spec r2 review N6)
    "limits.write",
    "processes.priority",
    "files.delete.listed",
    "seats.close.idle",
];

/// What a plugin says about itself (each `None` / empty = not said).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Info {
    pub developer: Option<String>,
    /// `https://` only, its host plain ASCII ([`homepage_ok`]).
    pub homepage: Option<String>,
    pub license: Option<String>,
    pub platforms: Vec<String>,
    /// As written; whether each is known is [`permission_known`].
    pub permissions: Vec<String>,
    /// `YYYY-MM-DD`, a real day.
    pub updated: Option<String>,
    /// The title in each language the maker wrote (`titles`: `{"<lang>": "…"}`,
    /// [`crate::card`]); empty = only the name.
    pub titles: std::collections::BTreeMap<String, String>,
    /// The summary in each language the maker wrote (`summaries`).
    pub summaries: std::collections::BTreeMap<String, String>,
    /// One of AIB's own icons ([`crate::card::ICONS`]); a name not on that list is left out,
    /// and the page draws the name's first letter (DECISION-itemcard §十一).
    pub icon: Option<String>,
}

/// A direction control (U+202A–U+202E, U+2066–U+2069, and the marks U+200E, U+200F, U+061C):
/// it turns the text around it when shown.
pub fn is_direction_control(c: char) -> bool {
    matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}' | '\u{061C}')
}

/// Shown text: 1 to `max` characters, trimmed, no control character, no direction control.
pub fn shown_text_ok(s: &str, max: usize) -> bool {
    let n = s.chars().count();
    n > 0
        && n <= max
        && s.trim() == s
        && !s.chars().any(char::is_control)
        && !s.chars().any(is_direction_control)
}

/// `https://<host>[/<path>]`: the host is ASCII letters, digits, `.` and `-` (no `@`, no port, no
/// user, no other script: `xn--` names show as written), the rest printable ASCII; at most
/// [`HOMEPAGE_MAX`].
pub fn homepage_ok(s: &str) -> bool {
    if s.len() > HOMEPAGE_MAX || !s.bytes().all(|b| b.is_ascii_graphic()) {
        return false;
    }
    let Some(rest) = s.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    !host.is_empty()
        && !host.starts_with(['.', '-'])
        && !host.ends_with(['.', '-'])
        && !host.contains("..")
        && host.contains('.')
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}

/// `YYYY-MM-DD`, a day that is in the calendar.
pub fn day_ok(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let num = |r: std::ops::Range<usize>| -> Option<u32> {
        let part = s.get(r)?;
        part.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| part.parse().ok())?
    };
    let (Some(y), Some(m), Some(d)) = (num(0..4), num(5..7), num(8..10)) else {
        return false;
    };
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    y >= 2000 && (1..=days).contains(&d)
}

/// Is a permission word one this AIB can say in words?
pub fn permission_known(word: &str) -> bool {
    PERMISSIONS.contains(&word)
}

/// A permission word as written: `a-z 0-9 . _ -`, 1 to [`PERMISSION_WORD_MAX`].
fn permission_word_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= PERMISSION_WORD_MAX
        && s.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'_' || b == b'-'
        })
}

fn opt_text(
    o: &Map<String, Value>,
    f: &str,
    ok: impl Fn(&str) -> bool,
) -> Result<Option<String>, String> {
    match o.get(f) {
        None => Ok(None),
        Some(v) => match v.as_str() {
            Some(s) if ok(s) => Ok(Some(s.to_string())),
            _ => Err(format!("\"{f}\" is not text this AIB shows")),
        },
    }
}

fn opt_words(o: &Map<String, Value>, f: &str, max: usize) -> Result<Vec<String>, String> {
    let Some(v) = o.get(f) else {
        return Ok(Vec::new());
    };
    let a = v
        .as_array()
        .ok_or_else(|| format!("\"{f}\" is not a list"))?;
    if a.len() > max {
        return Err(format!("\"{f}\" has more than {max}"));
    }
    let mut out: Vec<String> = Vec::new();
    for w in a {
        let w = w
            .as_str()
            .ok_or_else(|| format!("\"{f}\" has a value that is not text"))?;
        if out.iter().any(|x| x == w) {
            return Err(format!("\"{f}\": {w:?} comes twice"));
        }
        out.push(w.to_string());
    }
    Ok(out)
}

/// The fields of [`Info`] from a plugin's file object.
pub fn read(o: &Map<String, Value>) -> Result<Info, String> {
    let platforms = opt_words(o, "platforms", PLATFORMS.len())?;
    if let Some(p) = platforms.iter().find(|p| !PLATFORMS.contains(&p.as_str())) {
        return Err(format!(
            "\"platforms\": {p:?} is not macos, windows or linux"
        ));
    }
    let permissions = opt_words(o, "permissions", PERMISSIONS_MAX)?;
    if let Some(p) = permissions.iter().find(|p| !permission_word_ok(p)) {
        return Err(format!("\"permissions\": {p:?} is not a-z 0-9 . _ -"));
    }
    Ok(Info {
        developer: opt_text(o, "developer", |s| shown_text_ok(s, DEVELOPER_MAX))?,
        homepage: opt_text(o, "homepage", homepage_ok)?,
        license: opt_text(o, "license", |s| shown_text_ok(s, LICENSE_MAX))?,
        platforms,
        permissions,
        updated: opt_text(o, "updated", day_ok)?,
        titles: crate::card::by_lang(o, "titles", crate::card::TITLE_MAX)?,
        summaries: crate::card::by_lang(o, "summaries", crate::card::SUMMARY_MAX)?,
        icon: crate::card::icon_of(o),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn of(v: Value) -> Result<Info, String> {
        read(v.as_object().unwrap())
    }

    #[test]
    fn nothing_said_is_nothing_shown() {
        assert_eq!(of(json!({})).unwrap(), Info::default());
    }

    #[test]
    fn every_field_is_read_when_it_is_what_aib_shows() {
        let i = of(json!({
            "developer": "Ez2", "homepage": "https://ez2.app/aib", "license": "MIT",
            "platforms": ["macos", "windows"],
            "permissions": ["files.delete.listed", "made.up"], "updated": "2026-11-27"
        }))
        .unwrap();
        assert_eq!(i.developer.as_deref(), Some("Ez2"));
        assert_eq!(i.homepage.as_deref(), Some("https://ez2.app/aib"));
        assert_eq!(i.platforms, ["macos", "windows"]);
        // an unknown permission word is kept, shown as unknown; the plugin still lists
        assert_eq!(i.permissions, ["files.delete.listed", "made.up"]);
        assert!(permission_known("files.delete.listed"));
        assert!(!permission_known("made.up"));
        assert_eq!(i.updated.as_deref(), Some("2026-11-27"));
    }

    #[test]
    fn text_that_would_draw_itself_as_something_else_is_refused() {
        // A1: a right-to-left override, an isolate, a mark, a control character
        for bad in [
            "Ez2\u{202E}gpj.exe",
            "Ez2\u{2067}x",
            "Ez2\u{200F}",
            "Ez2\u{061C}",
            "Ez2\u{0007}",
            "Ez2\nInc",
        ] {
            assert!(
                of(json!({ "developer": bad })).is_err(),
                "reason: direction_or_control_taken {bad:?}"
            );
            assert!(of(json!({ "license": bad })).is_err());
        }
        assert!(of(json!({ "developer": "x".repeat(DEVELOPER_MAX + 1) })).is_err());
        assert!(of(json!({ "developer": "x".repeat(DEVELOPER_MAX) })).is_ok());
        assert!(of(json!({ "developer": " Ez2" })).is_err());
        assert!(of(json!({ "developer": "" })).is_err());
        assert!(of(json!({ "developer": 2 })).is_err());
    }

    #[test]
    fn a_homepage_is_https_on_a_plain_host_only() {
        for good in [
            "https://ez2.app",
            "https://ez2.app/aib?x=1#a",
            "https://xn--fsq.example",
        ] {
            assert!(homepage_ok(good), "reason: refused {good}");
        }
        for bad in [
            "http://ez2.app",
            "https://user@ez2.app",
            "https://ez2.app@evil.example/",
            "https://ez2.app:8443/",
            "https://localhost",
            "https://ez2..app",
            "https://.ez2.app",
            "https://例子.app",
            "javascript:alert(1)",
            "https://ez2.app/ a",
        ] {
            assert!(!homepage_ok(bad), "reason: taken {bad}");
        }
        assert!(!homepage_ok(&format!(
            "https://ez2.app/{}",
            "a".repeat(HOMEPAGE_MAX)
        )));
    }

    #[test]
    fn a_day_is_a_real_day() {
        assert!(day_ok("2026-11-27"));
        assert!(day_ok("2028-02-29"));
        for bad in [
            "2026-02-29",
            "2026-13-01",
            "2026-11-31",
            "2026-1-27",
            "26-11-27",
            "2026/11/27",
            "+026-11-27",
        ] {
            assert!(!day_ok(bad), "reason: taken {bad}");
        }
    }

    #[test]
    fn platforms_and_permissions_are_bounded_lists() {
        assert!(of(json!({ "platforms": ["solaris"] })).is_err());
        assert!(of(json!({ "platforms": ["macos", "windows", "linux"] })).is_ok());
        assert!(of(json!({ "platforms": ["macos", "macos"] })).is_err());
        assert!(of(json!({ "platforms": "macos" })).is_err());
        let many: Vec<String> = (0..=PERMISSIONS_MAX).map(|i| format!("p{i}")).collect();
        assert!(of(json!({ "permissions": many })).is_err());
        assert!(of(json!({ "permissions": ["Files.Delete"] })).is_err());
        assert!(of(json!({ "permissions": ["a\u{202E}b"] })).is_err());
    }
}
