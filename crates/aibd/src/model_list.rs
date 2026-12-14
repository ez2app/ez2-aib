//! A13 (DESIGN-a13-model-list-08de5-1123 r1; f163c REVIEW-a13 r1 0/0/4/2; Andy 11-23 04:4x
//! 「選AI的模組，應該是下拉式的，帶出真實目前的可選ai」): the models the built-in page may offer
//! per brand, on each `capabilities.providers[]` row of `GET /api/v1/version`. Shown only: an
//! open still checks the model (`aib_seatopen::model_shape`).
//!
//! Each brand only from its own source:
//! - codex: the list codex fetched from its account itself, `<codex home>/models_cache.json`
//!   (the codex home: `CODEX_HOME`, else the seats' HOME `.codex`, as `workspace::login_now`);
//!   `visibility: "list"` only. A file outside aibd's folder that a seat can write, so it is
//!   data, not fact (GUIDE same-user threat): opened without following a link and without
//!   waiting (a FIFO answers at once), looked at once open (a plain file), read at most
//!   [`MAX_BYTES`], at most [`MAX_MODELS`] ids of at most [`MAX_ID`] bytes that pass
//!   `model_shape`, labels cut to [`MAX_LABEL`] with no control characters (f163c L1–L3). The
//!   `.codex` folder itself being a link is not refused: what leaks is ids that pass the shape.
//! - claude: its CLI lists no models and keeps no quota on disk; aibd's own aliases
//!   ([`CLAUDE_ALIASES`], one place), said as such ([`ALIAS_WORDS`]).
//! - agy: what `agy models` printed last ([`crate::agy_models`], 12-14), each with its number.
//!
//! The brand's default model first; a model a seat here used in the last 30 days says `used`.
//! A missing, broken, too large or odd codex file is not an error: the default alone
//! (`models_source: "default_only"`).

use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

/// claude's model aliases (its CLI picks the newest of each); a new one is added here only.
pub const CLAUDE_ALIASES: &[&str] = &["fable", "opus", "sonnet", "haiku"];
/// What the page says after an alias (ebab8 05:09 point 1).
pub const ALIAS_WORDS: &str = "aibd 內建別名,不是向帳號查到的";
/// codex's own list, in its home.
pub const CODEX_CACHE: &str = "models_cache.json";
/// `models_source` of a list `agy models` gave.
pub const AGY_CLI: &str = "agy_cli";
pub const MAX_BYTES: u64 = 1_048_576;
pub const MAX_MODELS: usize = 64;
pub const MAX_ID: usize = 128;
pub const MAX_LABEL: usize = 80;

/// What codex's file gave: `(id, label)` in its order, and when codex fetched it. agy's list has
/// the same shape ([`Own`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Codex {
    pub models: Vec<(String, String)>,
    pub fetched_at: Option<String>,
}

/// A brand's own list (codex, agy).
pub type Own = Codex;

const GROK_MODELS: &[(&str, &str)] = &[
    ("grok-4.7", "Grok 4.7"),
    ("grok-4.7-build-fast", "Grok 4.7 Fast"),
    ("grok-4.6", "Grok 4.6"),
    ("grok-4.5", "Grok 4.5"),
];

const COPILOT_MODELS: &[(&str, &str)] = &[
    ("auto", "auto (Copilot 自動選)"),
    ("gpt-6-luna", "GPT-6 Luna"),
    ("gpt-5.6-luna", "GPT-5.6 Luna"),
    ("mai-code-2-flash", "MAI Code 2 Flash"),
    ("mai-code-1.1-flash", "MAI-Code-1.1-Flash"),
    ("claude-haiku-4.5", "Claude Haiku 4.5"),
    ("gpt-4.1", "GPT-4.1"),
    ("gpt-6.1-sol", "GPT-6.1 Sol"),
    ("gpt-6-astra", "GPT-6 Astra"),
    ("gpt-6-sol", "GPT-6 Sol"),
    ("gpt-5.6-sol", "GPT-5.6 Sol"),
    ("claude-opus-5.5", "Claude Opus 5.5"),
    ("claude-sonnet-5.5", "Claude Sonnet 5.5"),
    ("claude-haiku-5.5", "Claude Haiku 5.5"),
    ("claude-fable-5.2", "Claude Fable 5.2"),
    ("gemini-4-argon", "Gemini 4 Argon"),
    ("gemini-3.8-flash", "Gemini 3.8 Flash"),
    ("kimi-k3", "Kimi K3"),
    ("mai-code-2", "MAI Code 2"),
];

/// Read `<home>/.grok/models_cache.json` (`grok` 1.0.100 cache).
pub fn read_grok(home: &Path) -> Option<Own> {
    let p = home.join(".grok").join("models_cache.json");
    let raw = std::fs::read_to_string(&p).ok()?;
    let v: Value = serde_json::from_str(&raw).ok()?;
    let fetched_at = v
        .get("fetched_at")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let map = v.get("models")?.as_object()?;
    let mut models = rows_ok(map.iter().map(|(id, entry)| {
        let name = entry
            .get("info")
            .and_then(|i| i.get("name"))
            .and_then(Value::as_str)
            .unwrap_or(id.as_str());
        (id.as_str(), name)
    }));
    models.sort_by(|a, b| {
        b.0.split('-')
            .take(2)
            .cmp(a.0.split('-').take(2))
            .then_with(|| a.0.len().cmp(&b.0.len()))
            .then_with(|| a.0.cmp(&b.0))
    });
    (!models.is_empty()).then_some(Own { models, fetched_at })
}

/// The list `brand` itself gave, now: codex's file, grok's cache, agy's last answer.
/// Blocking (codex / grok: a file).
pub fn own_now(brand: &str) -> Option<Own> {
    match brand {
        "codex" => codex_home().and_then(|h| read_codex(&h)),
        "grok" => crate::workspace::seat_login_home().and_then(|h| read_grok(&h)),
        "agy" => crate::agy_models::kept(),
        _ => None,
    }
}

/// `(id, name)` rows as the page may show them: ids of a model's shape, each once, at most
/// [`MAX_MODELS`]; a name with nothing left is the id.
pub fn rows_ok<'a>(rows: impl Iterator<Item = (&'a str, &'a str)>) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (id, name) in rows.filter(|(id, _)| id_ok(id)) {
        if out.len() == MAX_MODELS {
            break;
        }
        if out.iter().any(|(i, _)| i == id) {
            continue;
        }
        let name = label_of(name.trim());
        let name = if name.is_empty() { id.to_owned() } else { name };
        out.push((id.to_owned(), name));
    }
    out
}

#[cfg(unix)]
pub(crate) fn open_plain(p: &Path) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK)
        .open(p)
}

#[cfg(windows)]
pub(crate) fn open_plain(p: &Path) -> std::io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    // FILE_FLAG_OPEN_REPARSE_POINT: a link is opened as itself, then refused below
    const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(OPEN_REPARSE_POINT)
        .open(p)
}

/// Once open: a plain file, not a link (Windows: no reparse point). Also seat_worktree's
/// plain_read (afb95 REVIEW 7.1.2 6.1+6.3 L1).
pub(crate) fn plain(m: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE_POINT: u32 = 0x400;
        if m.file_attributes() & REPARSE_POINT != 0 {
            return false;
        }
    }
    m.is_file() && !m.file_type().is_symlink()
}

/// A label as the page may show it: no control characters, no invisible format characters
/// (`format_char`), at most [`MAX_LABEL`] characters.
pub fn label_of(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() && !format_char(*c))
        .take(MAX_LABEL)
        .collect()
}

/// f163c REVIEW-a13code N1: the invisible format characters a label could use to show as
/// another model's name (U+202E turns the rest around): the bidirectional marks, embeddings,
/// overrides and isolates, the zero-width ones, the word joiner, the byte order mark and the
/// soft hyphen.
fn format_char(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{061C}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

fn id_ok(id: &str) -> bool {
    id.len() <= MAX_ID && aib_seatopen::model_shape(id)
}

/// codex's file, read: `visibility: "list"` entries whose `slug` is a model name.
pub fn parse_codex(bytes: &[u8]) -> Option<Codex> {
    let v: Value = serde_json::from_slice(bytes).ok()?;
    let models = v["models"]
        .as_array()?
        .iter()
        .filter(|m| m["visibility"] == "list")
        .filter_map(|m| {
            let id = m["slug"].as_str().filter(|s| id_ok(s))?;
            let label = m["display_name"]
                .as_str()
                .map_or_else(|| id.to_owned(), label_of);
            Some((id.to_owned(), label))
        })
        .take(MAX_MODELS)
        .collect();
    let fetched_at = v["fetched_at"]
        .as_str()
        .filter(|s| s.len() <= 40 && s.bytes().all(|b| b.is_ascii_graphic()))
        .map(str::to_owned);
    Some(Codex { models, fetched_at })
}

/// When the file was last written, and its size: a read is kept while both stay.
type Stamp = (Option<std::time::SystemTime>, u64);

/// The file's bytes, or nothing (see the module note).
fn read_capped(p: &Path) -> Option<(Vec<u8>, Stamp)> {
    let f = open_plain(p).ok()?;
    let m = f.metadata().ok()?;
    if !plain(&m) {
        return None;
    }
    let mut b = Vec::new();
    f.take(MAX_BYTES + 1).read_to_end(&mut b).ok()?;
    if b.len() as u64 > MAX_BYTES {
        return None;
    }
    Some((b, (m.modified().ok(), m.len())))
}

type Seen = (PathBuf, Stamp, Option<Codex>);
/// The last read, kept while the file's time and size are the same (f163c N1).
static LAST: std::sync::Mutex<Option<Seen>> = std::sync::Mutex::new(None);

/// codex's list in `codex_home` (`None`: no usable list).
pub fn read_codex(codex_home: &Path) -> Option<Codex> {
    let p = codex_home.join(CODEX_CACHE);
    let key = std::fs::symlink_metadata(&p)
        .ok()
        .map(|m| (m.modified().ok(), m.len()));
    let mut last = LAST
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let (Some(k), Some((lp, lk, c))) = (key, last.as_ref()) {
        if *lp == p && *lk == k {
            return c.clone();
        }
    }
    let got = read_capped(&p);
    let c = got.as_ref().and_then(|(b, _)| parse_codex(b));
    *last = got.map(|(_, k)| (p, k, c.clone()));
    c
}

/// The codex home seats use (`CODEX_HOME`, else the seats' HOME `.codex`).
pub fn codex_home() -> Option<PathBuf> {
    std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| crate::workspace::seat_login_home().map(|h| h.join(".codex")))
}

/// One brand's list: `(models, models_source)`. `used`: models seats here ran on lately; `own`:
/// the list that brand itself gave ([`own_now`]).
pub fn models_of(
    brand: &str,
    default: Option<&str>,
    used: &[String],
    own: Option<&Own>,
) -> (Vec<Value>, &'static str) {
    let (found, source): (Vec<(String, String, &str)>, &str) = match brand {
        "claude" => (
            CLAUDE_ALIASES
                .iter()
                .map(|a| ((*a).to_owned(), format!("{a}({ALIAS_WORDS})"), "alias"))
                .collect(),
            "alias",
        ),
        "codex" | "agy" => match own {
            Some(c) if !c.models.is_empty() => {
                let of = if brand == "agy" {
                    AGY_CLI
                } else {
                    "codex_cache"
                };
                let row = |(i, l): &(String, String)| (i.clone(), l.clone(), of);
                (c.models.iter().map(row).collect(), of)
            }
            _ => (Vec::new(), "default_only"),
        },
        "grok" => match own {
            Some(c) if !c.models.is_empty() => (
                c.models
                    .iter()
                    .map(|(i, l)| (i.clone(), l.clone(), "grok_cache"))
                    .collect(),
                "grok_cache",
            ),
            _ => (
                GROK_MODELS
                    .iter()
                    .map(|(i, l)| ((*i).to_owned(), (*l).to_owned(), "grok_known"))
                    .collect(),
                "grok_known",
            ),
        },
        "copilot" => (
            COPILOT_MODELS
                .iter()
                .map(|(i, l)| ((*i).to_owned(), (*l).to_owned(), "copilot_known"))
                .collect(),
            "copilot_known",
        ),
        _ => (Vec::new(), "default_only"),
    };
    let mut out: Vec<Value> = Vec::new();
    if let Some(d) = default.filter(|d| id_ok(d)) {
        let mut row = match found.iter().find(|(i, _, _)| i == d) {
            Some((i, l, s)) => json!({"id": i, "label": l, "source": s}),
            None => json!({"id": d, "label": d, "source": "default"}),
        };
        row["default"] = json!(true);
        out.push(row);
    }
    for (i, l, s) in &found {
        if default == Some(i.as_str()) {
            continue;
        }
        out.push(json!({"id": i, "label": l, "source": s}));
    }
    for r in &mut out {
        if r["id"]
            .as_str()
            .is_some_and(|i| used.iter().any(|u| u == i))
        {
            r["used"] = json!(true);
        }
    }
    (out, source)
}

/// Is `model` one of the models the page offers for `brand` now (its list, not the default row)?
/// claude: its aliases; codex: its own cache; agy: what it listed last; grok and copilot have no
/// list in this version, so none (fc7f9 21:12, 3e53b L: a default is set from the list or cleared, nothing else).
pub fn listed(brand: &str, model: &str, own: Option<&Own>) -> bool {
    models_of(brand, None, &[], own)
        .0
        .iter()
        .any(|r| r["id"] == model)
}

/// Adds `default_model`, `models`, `models_source` (codex, agy: `models_fetched_at`) to every
/// provider row of a version body.
pub fn add_to(
    v: &mut Value,
    defaults: &BTreeMap<String, String>,
    used: &BTreeMap<String, Vec<String>>,
    own: &BTreeMap<String, Own>,
) {
    let Some(rows) = v["capabilities"]["providers"].as_array_mut() else {
        return;
    };
    for r in rows.iter_mut() {
        let Some(brand) = r["id"].as_str().map(str::to_owned) else {
            continue;
        };
        let d = defaults.get(&brand).map(String::as_str);
        let none = Vec::new();
        let mine = own.get(&brand);
        let (models, source) = models_of(&brand, d, used.get(&brand).unwrap_or(&none), mine);
        r["default_model"] = json!(d);
        r["models"] = Value::Array(models);
        r["models_source"] = json!(source);
        if source == "codex_cache" || source == AGY_CLI {
            r["models_fetched_at"] = json!(mine.and_then(|c| c.fetched_at.clone()));
        } else if source == "grok_cache" {
            r["models_fetched_at"] = json!(mine.and_then(|c| c.fetched_at.clone()));
        }
    }
}

/// Models seats here ran on since `since` (UTC RFC 3339, as aibd writes `updated_at`: the same
/// shape sorts as text), per brand.
pub fn used_lately(metas: &[aib_store::SeatMeta], since: &str) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for m in metas {
        let recent = m.updated_at.as_str() >= since;
        if let Some(model) = m.model.as_deref().filter(|x| recent && id_ok(x)) {
            let l = out.entry(m.provider.clone()).or_default();
            if !l.iter().any(|x| x == model) {
                l.push(model.to_owned());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;

    /// The real file's shape (11-23, codex 0.167.0), cut down.
    const CACHE: &str = r#"{"fetched_at": "2026-11-22T19:05:37.425139Z", "etag": "x",
      "client_version": "0.167.0", "identity": "acct",
      "models": [
        {"slug": "gpt-6.2-sol", "display_name": "GPT-6.2 Sol", "visibility": "list", "priority": 1},
        {"slug": "gpt-reserve", "display_name": "Reserve", "visibility": "hide", "priority": 2},
        {"slug": "bad slug", "display_name": "x", "visibility": "list"},
        {"slug": "gpt-6-luna", "display_name": "Luna\u0007 with a very long name that goes on and on and on and on and on and on and on", "visibility": "list"}
      ]}"#;

    fn ids(v: &[Value]) -> Vec<&str> {
        v.iter().map(|r| r["id"].as_str().unwrap()).collect()
    }

    /// A13-1: codex's own listed models, hidden and odd ones left out, labels cut.
    #[test]
    fn codex_lists_its_own_shown_models_only() {
        let c = parse_codex(CACHE.as_bytes()).unwrap();
        let got: Vec<&str> = c.models.iter().map(|(i, _)| i.as_str()).collect();
        assert_eq!(
            got,
            ["gpt-6.2-sol", "gpt-6-luna"],
            "reason: hidden_or_bad_listed"
        );
        let luna = &c.models[1].1;
        assert!(
            luna.chars().count() <= MAX_LABEL && !luna.contains('\u{7}'),
            "{luna}"
        );
        assert_eq!(c.fetched_at.as_deref(), Some("2026-11-22T19:05:37.425139Z"));
        let long = format!(
            r#"{{"models": [{{"slug": "{}", "visibility": "list"}}]}}"#,
            "a".repeat(MAX_ID + 1)
        );
        assert!(
            parse_codex(long.as_bytes()).unwrap().models.is_empty(),
            "reason: long_id_listed"
        );
    }

    /// A default may be set to a listed model only (fc7f9 21:12): claude's aliases, codex's own
    /// cache; a brand with no list (grok, copilot, agy) none; a default not in the list is not
    /// taken as listed.
    #[test]
    fn a_default_may_be_set_to_a_listed_model_only() {
        assert!(listed("claude", "sonnet", None));
        assert!(!listed("claude", "foo", None), "reason: unlisted_taken");
        let c = parse_codex(CACHE.as_bytes()).unwrap();
        assert!(listed("codex", "gpt-6.2-sol", Some(&c)));
        assert!(
            !listed("codex", "gpt-reserve", Some(&c)),
            "reason: hidden_taken"
        );
        assert!(
            !listed("codex", "gpt-6.2-sol", None),
            "reason: no_cache_taken"
        );
        for b in ["grok", "copilot", "agy"] {
            assert!(
                !listed(b, "grok-4", None),
                "reason: listless_brand_taken {b}"
            );
        }
    }

    /// AM5 (Andy 12-14): agy's own list goes to the page with its numbers, in its order, the
    /// default first; a default may be one of it, and nothing else.
    #[test]
    fn agys_own_list_is_offered_with_its_numbers() {
        let out = b"gemini-4-neon-high\tGemini 4 Neon (High)\nclaude-opus-5-5-high\tClaude Opus 5.5 (High)\n";
        let own = crate::agy_models::parse(out, "2026-12-14T00:00:00Z").unwrap();
        let (m, s) = models_of("agy", Some("claude-opus-5-5-high"), &[], Some(&own));
        assert_eq!(
            (ids(&m), s),
            (vec!["claude-opus-5-5-high", "gemini-4-neon-high"], AGY_CLI),
            "reason: agy_list_not_offered"
        );
        assert_eq!(m[0]["label"], "Claude Opus 5.5 (High)");
        assert!(listed("agy", "gemini-4-neon-high", Some(&own)));
        assert!(
            !listed("agy", "gemini-9", Some(&own)),
            "reason: unlisted_taken"
        );
        let mut v = json!({"capabilities": {"providers": [{"id": "agy"}, {"id": "other"}]}});
        let all = BTreeMap::from([("agy".to_owned(), own)]);
        add_to(&mut v, &BTreeMap::new(), &BTreeMap::new(), &all);
        let p = &v["capabilities"]["providers"];
        assert_eq!(p[0]["models_source"], AGY_CLI);
        assert_eq!(p[0]["models_fetched_at"], "2026-12-14T00:00:00Z");
        assert_eq!(p[1]["models"], json!([]), "reason: given_to_another_brand");
    }

    /// A13-2: the default first; claude says its list is aibd's aliases; used is marked.
    #[test]
    fn the_default_comes_first_and_aliases_say_so() {
        let (m, s) = models_of("claude", Some("sonnet"), &["opus".into()], None);
        assert_eq!(s, "alias");
        assert_eq!(
            ids(&m),
            ["sonnet", "fable", "opus", "haiku"],
            "reason: default_not_first"
        );
        assert_eq!(m[0]["default"], true);
        assert!(m
            .iter()
            .all(|r| r["source"] == "alias" && r["label"].as_str().unwrap().contains(ALIAS_WORDS)));
        assert_eq!(m[2]["used"], true);
        let c = parse_codex(CACHE.as_bytes()).unwrap();
        let (m, s) = models_of("codex", Some("gpt-6-luna"), &[], Some(&c));
        assert_eq!(
            (ids(&m), s),
            (vec!["gpt-6-luna", "gpt-6.2-sol"], "codex_cache")
        );
    }

    /// A13-3 (ebab8 05:09 point 2): no list, a broken one, or an empty one ⇒ the default alone.
    #[test]
    fn no_codex_list_is_the_default_alone() {
        for c in [None, parse_codex(b"{\"models\": []}").as_ref().cloned()] {
            let (m, s) = models_of("codex", Some("gpt-6-sol"), &[], c.as_ref());
            assert_eq!(
                (ids(&m), s),
                (vec!["gpt-6-sol"], "default_only"),
                "reason: not_default_only"
            );
        }
        assert!(parse_codex(b"{not json").is_none());
        let (m, _) = models_of("codex", None, &[], None);
        assert!(m.is_empty());
    }

    /// A13-4 (f163c L1 L2): a link, a FIFO and a file over the cap give nothing, at once.
    #[cfg(unix)]
    #[test]
    fn a_link_a_fifo_or_a_big_file_gives_nothing() {
        let d = tempfile::tempdir().unwrap();
        let real = d.path().join("real.json");
        std::fs::write(&real, CACHE).unwrap();
        assert!(read_capped(&real).is_some());
        let link = d.path().join("link");
        std::fs::create_dir(&link).unwrap();
        std::os::unix::fs::symlink(&real, link.join(CODEX_CACHE)).unwrap();
        assert!(read_codex(&link).is_none(), "reason: link_followed");
        let fifo = d.path().join("fifo");
        std::fs::create_dir(&fifo).unwrap();
        nix::unistd::mkfifo(&fifo.join(CODEX_CACHE), nix::sys::stat::Mode::S_IRWXU).unwrap();
        let t = std::time::Instant::now();
        assert!(read_codex(&fifo).is_none());
        assert!(
            t.elapsed() < std::time::Duration::from_secs(1),
            "reason: fifo_waited"
        );
        let big = d.path().join("big");
        std::fs::create_dir(&big).unwrap();
        let mut b = CACHE.as_bytes().to_vec();
        b.resize(usize::try_from(MAX_BYTES).unwrap() + 1, b' ');
        std::fs::write(big.join(CODEX_CACHE), b).unwrap();
        assert!(read_codex(&big).is_none(), "reason: over_cap_read");
    }

    /// A13-5: the version rows get the three fields; the old ones stay.
    #[test]
    fn every_provider_row_gets_its_models() {
        let mut v = json!({"capabilities": {"providers": [
            {"id": "claude", "open": true, "modes": ["safe"]},
            {"id": "codex", "open": false, "modes": ["safe"], "reason": "not_logged_in"}]}});
        let d: BTreeMap<String, String> = [("claude".into(), "opus".into())].into();
        let c = parse_codex(CACHE.as_bytes()).unwrap();
        let own = BTreeMap::from([("codex".to_owned(), c)]);
        add_to(&mut v, &d, &BTreeMap::new(), &own);
        let r = &v["capabilities"]["providers"];
        assert_eq!(r[0]["default_model"], "opus");
        assert_eq!(r[0]["models"][0]["id"], "opus");
        assert_eq!(r[1]["models_source"], "codex_cache");
        assert_eq!(r[1]["models_fetched_at"], "2026-11-22T19:05:37.425139Z");
        assert_eq!(r[1]["reason"], "not_logged_in");
        assert_eq!(r[1]["default_model"], Value::Null);
    }

    /// f163c REVIEW-a13code N1: a label shows no character that turns or hides the text.
    #[test]
    fn a_label_has_no_invisible_turn() {
        assert_eq!(label_of("gpt\u{202E}5\u{200B}-mini\u{2066}"), "gpt5-mini");
        assert_eq!(label_of("a\u{0007}b"), "ab");
        assert_eq!(label_of("GPT-5 Codex"), "GPT-5 Codex");
    }

    #[test]
    fn grok_and_copilot_models_are_offered() {
        let (gm, gs) = models_of("grok", None, &[], None);
        assert_eq!(gs, "grok_known");
        assert!(gm.iter().any(|r| r["id"] == "grok-4.7"));

        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join(".grok")).unwrap();
        std::fs::write(
            d.path().join(".grok/models_cache.json"),
            r#"{"fetched_at":"2026-12-14T06:04:05Z","models":{"grok-4.7":{"info":{"name":"Grok 4.7"}}}}"#,
        )
        .unwrap();
        let own = read_grok(d.path()).unwrap();
        let (gm2, gs2) = models_of("grok", None, &[], Some(&own));
        assert_eq!(gs2, "grok_cache");
        assert_eq!(gm2[0]["id"], "grok-4.7");

        let (cm, cs) = models_of("copilot", None, &[], None);
        assert_eq!(cs, "copilot_known");
        assert!(cm.iter().any(|r| r["id"] == "auto"));
        assert!(cm.iter().any(|r| r["id"] == "gpt-5.6-sol"));
    }
}
