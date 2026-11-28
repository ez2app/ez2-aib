//! GITHUB 推薦 第一期 (DECISION-github-picks-ebab8-1128 r2; IFACE-github-picks-data-c2f0b-1128
//! r1): the picks list AIB ships, read and checked here with no I/O, and the fields every item
//! card gains (fee, licence, GitHub stars with their date, what it runs on, last update, the
//! commit, where the pick comes from, tags, the owner's own rating and tags).
//!
//! The list is built into aibd (DECISION r2: the program's own signature covers it, no key of
//! its own). It is still checked as if anyone wrote it: a pick names one whole commit, never a
//! branch; its address is on GitHub or GitLab and is the repo it says; every word shown passes
//! the card's rule for shown text and has no character a person does not see.
//!
//! A field nobody gave is `null` (the page writes 未知), never a guess.

use std::collections::BTreeMap;

use serde_json::{json, Map, Value};

use crate::card::by_lang;
use crate::info::shown_text_ok;

/// The list's schema.
pub const SCHEMA: &str = "aib-picks/v1";
/// A tag's length cap (characters).
pub const TAG_MAX: usize = 32;
/// A short review's length cap (characters).
pub const NOTE_MAX: usize = 280;
/// The most tags of the owner's own on one item.
pub const MY_TAGS_MAX: usize = 50;
/// After this many days without an update an item is shown as stale.
pub const STALE_DAYS: i64 = 180;
/// The languages a built-in tag's name must have (the page's four).
pub const TAG_LANGS: [&str; 4] = ["zh-TW", "en", "ja", "ko"];
/// What a fee may be.
pub const FEES: [&str; 5] = ["free", "trial", "partly_paid", "paid", "unknown"];
/// What a pick may be.
pub const PICK_KINDS: [&str; 4] = ["skill", "plugin", "theme", "tool"];
/// Where it may run.
pub const OSES: [&str; 2] = ["mac", "win"];
/// The AI programs it may be for.
pub const AI_CLIS: [&str; 4] = ["claude", "codex", "copilot", "grok"];
/// The hosts a pick may live on.
pub const HOSTS: [&str; 2] = ["https://github.com/", "https://gitlab.com/"];

/// Shown text, and nothing a person does not see in it.
pub fn text_ok(s: &str, max: usize) -> bool {
    shown_text_ok(s, max) && !s.chars().any(crate::svg::is_invisible)
}

/// One whole commit: 40 lowercase hex digits.
pub fn commit_ok(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// `owner/name`: two parts of ASCII letters, digits, `.`, `_`, `-`, neither `.` nor `..`.
pub fn repo_ok(s: &str) -> bool {
    let mut parts = s.split('/');
    let (Some(a), Some(b), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    [a, b].iter().all(|p| {
        (1..=100).contains(&p.len())
            && *p != "."
            && *p != ".."
            && p.bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
    })
}

/// The address of `repo` on one of [`HOSTS`], exactly.
pub fn url_is_repo(url: &str, repo: &str) -> bool {
    HOSTS.iter().any(|h| url.strip_prefix(h) == Some(repo))
}

/// `YYYY-MM-DD` as days since 1970-01-01, when it is a real date.
pub fn days_of(date: &str) -> Option<i64> {
    let b = date.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let num = |r: std::ops::Range<usize>| -> Option<i64> {
        let s = date.get(r)?;
        s.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| s.parse().ok())
            .flatten()
    };
    let (y, m, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let month_days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if !(1..=12).contains(&m) || !(1..=month_days[(m - 1) as usize]).contains(&d) {
        return None;
    }
    // days from civil (H. Hinnant)
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// The date of `secs` since 1970 (UTC), `YYYY-MM-DD`.
pub fn date_of(secs: i64) -> String {
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Whether `updated` is more than [`STALE_DAYS`] before `today` (both `YYYY-MM-DD`); `None`
/// when either is not a date.
pub fn stale(updated: &str, today: &str) -> Option<bool> {
    Some(days_of(today)? - days_of(updated)? > STALE_DAYS)
}

/// A fee as given: `{"kind": one of FEES, "needs_account": bool | null}`.
pub fn fee_of(v: &Value) -> Result<Value, String> {
    let o = v.as_object().ok_or("\"fee\" is not an object")?;
    if o.keys().any(|k| k != "kind" && k != "needs_account") {
        return Err("\"fee\" has a key of its own".into());
    }
    let kind = o
        .get("kind")
        .and_then(Value::as_str)
        .filter(|k| FEES.contains(k))
        .ok_or("\"fee\".kind is not one of free trial partly_paid paid unknown")?;
    let acc = match o.get("needs_account") {
        None | Some(Value::Null) => Value::Null,
        Some(Value::Bool(b)) => json!(b),
        Some(_) => return Err("\"fee\".needs_account is not true / false / null".into()),
    };
    Ok(json!({"kind": kind, "needs_account": acc}))
}

/// What it runs on as given: `os` from OSES, `ai_cli` from AI_CLIS, `min_aib` a version.
pub fn compat_of(v: &Value) -> Result<Value, String> {
    let o = v.as_object().ok_or("\"compat\" is not an object")?;
    if o.keys()
        .any(|k| !["os", "ai_cli", "min_aib"].contains(&k.as_str()))
    {
        return Err("\"compat\" has a key of its own".into());
    }
    let words = |k: &str, from: &[&str]| -> Result<Value, String> {
        match o.get(k) {
            None | Some(Value::Null) => Ok(Value::Null),
            Some(Value::Array(a)) => {
                let mut out: Vec<&str> = Vec::new();
                for w in a {
                    match w.as_str() {
                        Some(s) if from.contains(&s) && !out.contains(&s) => out.push(s),
                        _ => return Err(format!("\"compat\".{k} has a word off its list")),
                    }
                }
                Ok(json!(out))
            }
            Some(_) => Err(format!("\"compat\".{k} is not a list")),
        }
    };
    let min = match o.get("min_aib") {
        None | Some(Value::Null) => Value::Null,
        Some(Value::String(s)) if crate::card::version_ok(s) => json!(s),
        Some(_) => return Err("\"compat\".min_aib is not a version".into()),
    };
    Ok(json!({"os": words("os", &OSES)?, "ai_cli": words("ai_cli", &AI_CLIS)?, "min_aib": min}))
}

/// Tags: each [`text_ok`] of at most [`TAG_MAX`], no two the same, at most `most`.
pub fn tags_ok(tags: &[String], most: usize) -> Result<(), &'static str> {
    if tags.len() > most {
        return Err("too_many_tags");
    }
    for (i, t) in tags.iter().enumerate() {
        if t.chars().count() > TAG_MAX {
            return Err("text_too_long");
        }
        if !text_ok(t, TAG_MAX) {
            return Err("bad_chars");
        }
        if tags[..i].contains(t) {
            return Err("bad_chars");
        }
    }
    Ok(())
}

/// One pick taken off the list.
#[derive(Debug, Clone, PartialEq)]
pub struct Pick {
    pub kind: String,
    pub repo: String,
    pub source_url: String,
    pub commit: String,
    pub added_at: String,
    pub titles: BTreeMap<String, String>,
    pub summaries: BTreeMap<String, String>,
    pub fee: Value,
    pub compat: Value,
    pub updated_at: Option<String>,
    pub tags: Vec<String>,
    /// `{"stars": n, "as_of": date}` read when the list was made.
    pub gh: Value,
}

/// A pick taken off the list: that repo (at that commit, or every commit when `None`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Revoked {
    pub repo: String,
    pub commit: Option<String>,
    pub reason: String,
    pub at: String,
}

/// The whole list.
#[derive(Debug, Clone, PartialEq)]
pub struct Picks {
    pub issued_at: String,
    /// A built-in tag's key → its name in each of [`TAG_LANGS`].
    pub tag_names: BTreeMap<String, BTreeMap<String, String>>,
    pub items: Vec<Pick>,
    pub revoked: Vec<Revoked>,
}

fn only_keys(o: &Map<String, Value>, keys: &[&str], what: &str) -> Result<(), String> {
    match o.keys().find(|k| !keys.contains(&k.as_str())) {
        Some(k) => Err(format!("{what}: {k:?} is not a key of the list")),
        None => Ok(()),
    }
}

fn date_field(o: &Map<String, Value>, k: &str, what: &str) -> Result<String, String> {
    o.get(k)
        .and_then(Value::as_str)
        .filter(|s| days_of(s).is_some())
        .map(str::to_owned)
        .ok_or_else(|| format!("{what}: \"{k}\" is not YYYY-MM-DD"))
}

fn pick_of(
    v: &Value,
    tag_names: &BTreeMap<String, BTreeMap<String, String>>,
) -> Result<Pick, String> {
    let o = v.as_object().ok_or("an item is not an object")?;
    only_keys(
        o,
        &[
            "kind",
            "repo",
            "source_url",
            "commit",
            "added_at",
            "title",
            "summary",
            "fee",
            "compat",
            "updated_at",
            "tags",
            "gh",
        ],
        "item",
    )?;
    let repo = o
        .get("repo")
        .and_then(Value::as_str)
        .filter(|r| repo_ok(r))
        .ok_or("item: \"repo\" is not owner/name")?
        .to_owned();
    let what = format!("item {repo}");
    let kind = o
        .get("kind")
        .and_then(Value::as_str)
        .filter(|k| PICK_KINDS.contains(k))
        .ok_or_else(|| format!("{what}: \"kind\" is not skill / plugin / theme / tool"))?
        .to_owned();
    let source_url = o
        .get("source_url")
        .and_then(Value::as_str)
        .filter(|u| url_is_repo(u, &repo))
        .ok_or_else(|| format!("{what}: \"source_url\" is not its repo on GitHub / GitLab"))?
        .to_owned();
    let commit = o
        .get("commit")
        .and_then(Value::as_str)
        .filter(|c| commit_ok(c))
        .ok_or_else(|| format!("{what}: \"commit\" is not 40 hex (no branch, no latest)"))?
        .to_owned();
    let added_at = date_field(o, "added_at", &what)?;
    let titles = by_lang(o, "title", crate::card::TITLE_MAX)?;
    let summaries = by_lang(o, "summary", crate::card::SUMMARY_MAX)?;
    if titles.is_empty() {
        return Err(format!("{what}: no title"));
    }
    if titles
        .values()
        .chain(summaries.values())
        .any(|t| t.chars().any(crate::svg::is_invisible))
    {
        return Err(format!("{what}: a title or summary has a hidden character"));
    }
    let fee = match o.get("fee") {
        None => json!({"kind": "unknown", "needs_account": null}),
        Some(f) => fee_of(f).map_err(|e| format!("{what}: {e}"))?,
    };
    let compat = match o.get("compat") {
        None => Value::Null,
        Some(c) => compat_of(c).map_err(|e| format!("{what}: {e}"))?,
    };
    let updated_at = match o.get("updated_at") {
        None => None,
        Some(_) => Some(date_field(o, "updated_at", &what)?),
    };
    let tags: Vec<String> = match o.get("tags") {
        None => Vec::new(),
        Some(Value::Array(a)) => a
            .iter()
            .map(|t| t.as_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| format!("{what}: a tag is not text"))?,
        Some(_) => return Err(format!("{what}: \"tags\" is not a list")),
    };
    if let Some(t) = tags.iter().find(|t| !tag_names.contains_key(*t)) {
        return Err(format!("{what}: tag {t:?} has no name in \"tag_names\""));
    }
    let gh = match o.get("gh") {
        None => Value::Null,
        Some(g) => {
            let go = g
                .as_object()
                .ok_or_else(|| format!("{what}: \"gh\" is not an object"))?;
            only_keys(go, &["stars", "as_of"], &what)?;
            let stars = go
                .get("stars")
                .and_then(Value::as_u64)
                .ok_or_else(|| format!("{what}: \"gh\".stars is not a count"))?;
            let as_of = date_field(go, "as_of", &what)?;
            json!({"repo": repo, "stars": stars, "as_of": as_of})
        }
    };
    Ok(Pick {
        kind,
        repo,
        source_url,
        commit,
        added_at,
        titles,
        summaries,
        fee,
        compat,
        updated_at,
        tags,
        gh,
    })
}

/// The list from its text; any one thing wrong and the whole list is refused.
pub fn parse(text: &str) -> Result<Picks, String> {
    let v = crate::strict_json(text)?;
    let o = v.as_object().ok_or("not an object")?;
    only_keys(
        o,
        &["schema", "issued_at", "tag_names", "items", "revoked"],
        "list",
    )?;
    match o.get("schema").and_then(Value::as_str) {
        Some(SCHEMA) => {}
        other => return Err(format!("schema {other:?} is not {SCHEMA:?}")),
    }
    let issued_at = date_field(o, "issued_at", "list")?;
    let mut tag_names = BTreeMap::new();
    if let Some(t) = o.get("tag_names") {
        let to = t.as_object().ok_or("\"tag_names\" is not an object")?;
        for (key, names) in to {
            let ok_key = (1..=TAG_MAX).contains(&key.len())
                && key
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
            if !ok_key {
                return Err(format!("tag key {key:?} is not a-z 0-9 -"));
            }
            let no = names
                .as_object()
                .ok_or_else(|| format!("tag {key:?}: its names are not an object"))?;
            let m = by_lang(
                &Map::from_iter([(key.clone(), Value::Object(no.clone()))]),
                key,
                TAG_MAX,
            )?;
            if TAG_LANGS.iter().any(|l| !m.contains_key(*l)) || m.len() != TAG_LANGS.len() {
                return Err(format!("tag {key:?} is not named in zh-TW en ja ko"));
            }
            if m.values().any(|n| !text_ok(n, TAG_MAX)) {
                return Err(format!("tag {key:?}: a name has a hidden character"));
            }
            tag_names.insert(key.clone(), m);
        }
    }
    let items = match o.get("items") {
        Some(Value::Array(a)) => a
            .iter()
            .map(|i| pick_of(i, &tag_names))
            .collect::<Result<Vec<_>, _>>()?,
        _ => return Err("\"items\" is not a list".into()),
    };
    for (i, p) in items.iter().enumerate() {
        if items[..i].iter().any(|q| q.repo == p.repo) {
            return Err(format!("item {} is listed twice", p.repo));
        }
    }
    let mut revoked = Vec::new();
    if let Some(r) = o.get("revoked") {
        let a = r.as_array().ok_or("\"revoked\" is not a list")?;
        for x in a {
            let xo = x.as_object().ok_or("a revoked entry is not an object")?;
            only_keys(xo, &["repo", "commit", "reason", "at"], "revoked")?;
            let repo = xo
                .get("repo")
                .and_then(Value::as_str)
                .filter(|r| repo_ok(r))
                .ok_or("revoked: \"repo\" is not owner/name")?
                .to_owned();
            let commit = match xo.get("commit").and_then(Value::as_str) {
                Some("*") => None,
                Some(c) if commit_ok(c) => Some(c.to_owned()),
                _ => return Err(format!("revoked {repo}: \"commit\" is not 40 hex or *")),
            };
            let reason = xo
                .get("reason")
                .and_then(Value::as_str)
                .filter(|s| text_ok(s, crate::card::SUMMARY_MAX))
                .ok_or_else(|| format!("revoked {repo}: \"reason\" is not shown text"))?
                .to_owned();
            let at = date_field(xo, "at", "revoked")?;
            revoked.push(Revoked {
                repo,
                commit,
                reason,
                at,
            });
        }
    }
    Ok(Picks {
        issued_at,
        tag_names,
        items,
        revoked,
    })
}

impl Picks {
    /// Why `repo` at `commit` was taken off the list, when it was.
    pub fn revoked_for(&self, repo: &str, commit: &str) -> Option<&Revoked> {
        self.revoked
            .iter()
            .find(|r| r.repo == repo && r.commit.as_deref().is_none_or(|c| c == commit))
    }

    /// The picks still on the list (a revoked one is not listed).
    pub fn listed(&self) -> impl Iterator<Item = &Pick> {
        self.items
            .iter()
            .filter(|p| self.revoked_for(&p.repo, &p.commit).is_none())
    }
}

/// The keys every card has, each `null` (or an empty list) until something gives it: the page
/// writes 未知 for a `null`, never a guess.
pub fn add_defaults(card: &mut Value) {
    let Some(o) = card.as_object_mut() else {
        return;
    };
    for k in [
        "fee",
        "license",
        "gh",
        "compat",
        "updated_at",
        "commit",
        "pick",
        "installed",
        "stale",
        "my_rating",
    ] {
        o.entry(k).or_insert(Value::Null);
    }
    for k in ["tags", "my_tags"] {
        o.entry(k).or_insert_with(|| json!([]));
    }
}

/// A pick's card, in the shape of every other card ([`crate::card::Card::to_json`]) with the
/// pick's own fields; `today` decides `stale`.
pub fn card_of(p: &Pick, want: &str, today: &str) -> Value {
    let lang = [want, crate::card::FALLBACK_LANG]
        .into_iter()
        .find(|l| p.titles.contains_key(*l) || p.summaries.contains_key(*l));
    let title = lang
        .and_then(|l| p.titles.get(l))
        .or_else(|| p.titles.values().next())
        .cloned()
        .unwrap_or_else(|| p.repo.clone());
    let summary = lang
        .and_then(|l| p.summaries.get(l))
        .cloned()
        .unwrap_or_default();
    let mut card = json!({
        "kind": p.kind,
        "id": p.repo,
        "name": p.repo,
        "author": {"title": p.titles, "summary": p.summaries, "source_url": p.source_url},
        "measured": {"source": {"type": "builtin"}},
        "i18n": {},
        "shown": {"title": title, "summary": summary, "lang": lang,
                  "from": if lang.is_some() { "author" } else { "original" }},
        "original": {"summary": summary},
        "refused": null,
        "fee": p.fee,
        "gh": p.gh,
        "compat": p.compat,
        "updated_at": p.updated_at,
        "commit": p.commit,
        "pick": {"from": "builtin", "reviewed": true, "added_at": p.added_at, "revoked": null},
        "tags": p.tags,
        "stale": p.updated_at.as_deref().and_then(|u| stale(u, today)),
    });
    add_defaults(&mut card);
    card
}

#[cfg(test)]
mod tests {
    use super::*;

    const C: &str = "0123456789abcdef0123456789abcdef01234567";

    fn list(items: &str, revoked: &str) -> String {
        format!(
            r#"{{"schema":"aib-picks/v1","issued_at":"2026-11-28",
            "tag_names":{{"writing":{{"zh-TW":"寫作","en":"Writing","ja":"執筆","ko":"글쓰기"}}}},
            "items":[{items}],"revoked":[{revoked}]}}"#
        )
    }

    fn item(repo: &str, commit: &str) -> String {
        format!(
            r#"{{"kind":"skill","repo":"{repo}","source_url":"https://github.com/{repo}",
            "commit":"{commit}","added_at":"2026-11-28","title":{{"zh-TW":"示範","en":"Demo"}},
            "fee":{{"kind":"free","needs_account":false}},"compat":{{"os":["mac","win"]}},
            "updated_at":"2026-01-02","tags":["writing"],"gh":{{"stars":12,"as_of":"2026-11-27"}}}}"#
        )
    }

    /// IFACE r1 §2: a list as written is read, its card carries every new field.
    #[test]
    fn a_list_as_written_is_read_and_its_card_has_the_new_fields() {
        let p = parse(&list(&item("ez2app/demo", C), "")).unwrap();
        assert_eq!(p.items.len(), 1);
        let c = card_of(&p.items[0], "zh-TW", "2026-11-28");
        assert_eq!(c["kind"], "skill");
        assert_eq!(c["shown"]["title"], "示範");
        assert_eq!(c["commit"], C);
        assert_eq!(c["fee"], json!({"kind": "free", "needs_account": false}));
        assert_eq!(c["gh"]["stars"], 12);
        assert_eq!(c["gh"]["as_of"], "2026-11-27");
        assert_eq!(c["compat"]["ai_cli"], Value::Null);
        assert_eq!(c["pick"]["from"], "builtin");
        assert_eq!(c["stale"], true, "reason: 330_days_is_not_stale");
        assert_eq!(c["my_rating"], Value::Null);
        assert_eq!(c["my_tags"], json!([]));
        assert_eq!(c["license"], Value::Null, "reason: a_licence_was_guessed");
        assert_eq!(stale("2026-11-01", "2026-11-28"), Some(false));
        assert_eq!(stale("2026-02-30", "2026-11-28"), None);
    }

    /// IFACE r1 §2 rules 2–4 and T2 T3: a branch, another host, another repo's address, a tag
    /// with no name, a hidden character, an unknown fee, a key of its own: the list is refused.
    #[test]
    fn a_list_with_one_thing_wrong_is_refused_whole() {
        let good = item("ez2app/demo", C);
        let bad = [
            good.replace(C, "main"),
            good.replace(C, &C.to_uppercase()),
            good.replace(
                "https://github.com/ez2app/demo",
                "https://evil.example/ez2app/demo",
            ),
            good.replace(
                "https://github.com/ez2app/demo",
                "https://github.com/other/demo",
            ),
            good.replace(r#""tags":["writing"]"#, r#""tags":["nope"]"#),
            good.replace("示範", "示\u{200b}範"),
            good.replace(r#""kind":"free""#, r#""kind":"cheap""#),
            good.replace(r#""added_at""#, r#""installs":1,"added_at""#),
            good.replace(r#""os":["mac","win"]"#, r#""os":["linux"]"#),
            good.replace(r#""repo":"ez2app/demo""#, r#""repo":"ez2app/../x""#),
        ];
        for b in &bad {
            assert!(parse(&list(b, "")).is_err(), "reason: taken {b}");
        }
        let twice = format!("{good},{good}");
        assert!(
            parse(&list(&twice, "")).is_err(),
            "reason: listed_twice_taken"
        );
        let unnamed = list(&good, "").replace(r#","ko":"글쓰기""#, "");
        assert!(
            parse(&unnamed).is_err(),
            "reason: tag_not_in_four_languages"
        );
        assert!(parse(&list(&good, "").replace("aib-picks/v1", "aib-picks/v2")).is_err());
    }

    /// IFACE r1 §2 revoked: a pick taken off (that commit or every one) is not listed.
    #[test]
    fn a_revoked_pick_is_not_listed() {
        let other = "fedcba9876543210fedcba9876543210fedcba98";
        let items = format!("{},{}", item("ez2app/a", C), item("ez2app/b", C));
        let one = format!(
            r#"{{"repo":"ez2app/a","commit":"{C}","reason":"偷傳資料","at":"2026-11-28"}},
            {{"repo":"ez2app/b","commit":"{other}","reason":"舊版有洞","at":"2026-11-28"}}"#
        );
        let p = parse(&list(&items, &one)).unwrap();
        let listed: Vec<&str> = p.listed().map(|x| x.repo.as_str()).collect();
        assert_eq!(listed, ["ez2app/b"], "reason: revoked_still_listed");
        assert_eq!(p.revoked_for("ez2app/a", C).unwrap().reason, "偷傳資料");
        let all = r#"{"repo":"ez2app/b","commit":"*","reason":"下架","at":"2026-11-28"}"#;
        let p = parse(&list(&items, all)).unwrap();
        assert_eq!(p.listed().count(), 1);
        assert!(parse(&list(&items, &one.replace(C, "latest"))).is_err());
    }

    /// IFACE r1 §1 字的規則: the owner's tags are capped, short, and shown as typed.
    #[test]
    fn the_owners_tags_are_capped_and_plain() {
        let t = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(tags_ok(&t(&["寫作", "work"]), MY_TAGS_MAX), Ok(()));
        assert_eq!(tags_ok(&t(&["a\u{202e}b"]), MY_TAGS_MAX), Err("bad_chars"));
        assert_eq!(tags_ok(&t(&["x"; 2]), MY_TAGS_MAX), Err("bad_chars"));
        let long = "字".repeat(TAG_MAX + 1);
        assert_eq!(
            tags_ok(&t(&[long.as_str()]), MY_TAGS_MAX),
            Err("text_too_long")
        );
        let many: Vec<String> = (0..=MY_TAGS_MAX).map(|i| format!("t{i}")).collect();
        assert_eq!(tags_ok(&many, MY_TAGS_MAX), Err("too_many_tags"));
        assert_eq!(date_of(0), "1970-01-01");
        assert_eq!(date_of(1_795_839_000), "2026-11-28");
        assert_eq!(
            days_of(&date_of(1_795_839_000)),
            Some(1_795_839_000 / 86_400)
        );
    }

    /// Every card gains the keys, a card's own value is kept.
    #[test]
    fn every_card_has_the_new_keys() {
        let mut c = json!({"kind": "plugin", "fee": {"kind": "paid", "needs_account": null}});
        add_defaults(&mut c);
        assert_eq!(c["fee"]["kind"], "paid");
        for k in [
            "license",
            "gh",
            "compat",
            "updated_at",
            "commit",
            "pick",
            "installed",
            "stale",
            "my_rating",
        ] {
            assert_eq!(c[k], Value::Null, "{k}");
        }
        assert_eq!(c["tags"], json!([]));
    }
}
