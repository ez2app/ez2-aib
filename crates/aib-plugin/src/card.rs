//! The one card a plugin, a theme and a skill each show (Andy 11-28 08:3x:「所有的外掛、佈景、skill
//! 等等,除了他的主體,都應該要有個可多語系的 顯示標題、顯示簡述、來源網址、開發作者」;
//! DECISION-itemcard-council-ebab8-1128 §一 1, §六 1).
//!
//! The card is read from the thing's own file and nowhere else, so it travels with it:
//! - a plugin: `aib-plugin.json` ([`of_plugin`], its fields read by [`crate::info`]);
//! - a theme: `theme.json` (`aib-theme/v1`, [`read_theme`]);
//! - a skill: the `metadata:` of its `SKILL.md` front matter ([`of_skill`]; the front matter
//!   itself is checked by aibd's skills page).
//!
//! What the maker wrote is shown and believed for nothing (as [`crate::info`]): a title may say
//! anything, `source_url` is where the maker *says* it lives. What AIB itself measured (where
//! the thing was found, its text's sum, how many scripts it holds) is a separate part of the
//! card ([`Measured`]), so the page can show the two apart (3e53b PRE-READ-item-card GS33).
//!
//! The shown language goes: the user's language → `en` → the thing's own name and summary, so a
//! card is never blank. A machine translation is not part of this card (DECISION §五 4: made
//! only when the owner asks, kept apart).

use std::collections::BTreeMap;

use serde_json::{json, Map, Value};

use crate::info::{self, Info};

/// A title's length cap (characters).
pub const TITLE_MAX: usize = 80;
/// A summary's length cap (characters).
pub const SUMMARY_MAX: usize = 300;
/// The most languages one field may have.
pub const LANGS_MAX: usize = 16;
/// A language tag's length cap.
pub const LANG_MAX: usize = 16;
/// A version's length cap.
pub const VERSION_MAX: usize = 32;
/// The language a card is shown in when the page names none (this AIB's own language).
pub const DEFAULT_LANG: &str = "zh-TW";
/// The language tried after the user's.
pub const FALLBACK_LANG: &str = "en";
/// A theme file's schema.
pub const THEME_SCHEMA: &str = "aib-theme/v1";

/// What the card is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Plugin,
    Theme,
    Skill,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Plugin => "plugin",
            Kind::Theme => "theme",
            Kind::Skill => "skill",
        }
    }
}

/// Where AIB found the thing (measured, not said).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Built into aibd.
    Builtin,
    /// On this machine: in AIB's own folder for its kind, or a copy in the AI program's folder
    /// (both are `local` to the page, IFACE-itemcard-page-fc7f9-1128 r0).
    Local,
}

impl Source {
    pub fn word(self) -> &'static str {
        match self {
            Source::Builtin => "builtin",
            Source::Local => "local",
        }
    }
}

/// What AIB measured of the thing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Measured {
    pub source: Source,
    /// Files in its folder (0 for a plugin or theme read from one file).
    pub files: usize,
    /// How many of them are scripts or executables (a skill's `scripts/` is run by the AI that
    /// follows it, DECISION §四 2).
    pub scripts: usize,
    /// The whole folder's content sum (paths and bytes), when it was read whole.
    pub tree: Option<String>,
    /// Hidden characters found (M6: a text with any is refused; a count is shown for one that
    /// was already there).
    pub invisible: usize,
    /// Front-matter keys refused (M1), shown, never in effect.
    pub wants: Vec<String>,
}

impl Measured {
    /// A thing read from one file: nothing counted.
    pub fn of_file(source: Source) -> Measured {
        Measured {
            source,
            files: 0,
            scripts: 0,
            tree: None,
            invisible: 0,
            wants: Vec::new(),
        }
    }
}

/// One card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub kind: Kind,
    /// The folder's / file's name (already checked by the caller's name rule).
    pub id: String,
    /// The summary as the thing itself has it (a plugin's `summary`, a skill's `description`).
    pub original_summary: String,
    pub version: Option<String>,
    /// Who made it, its title and summary by language, and the rest it says of itself.
    pub info: Info,
}

/// The title and summary the page shows for one language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub title: String,
    pub summary: String,
    /// The language they are in; `None` = the thing's own name and summary.
    pub lang: Option<String>,
}

/// A language tag: `ab` or `abc`, then `-` parts of 2 to 8 letters or digits (`zh-TW`,
/// `zh-Hant-TW`, `es-419`); at most [`LANG_MAX`].
pub fn lang_ok(s: &str) -> bool {
    if s.is_empty() || s.len() > LANG_MAX {
        return false;
    }
    let mut parts = s.split('-');
    let first = parts.next().unwrap_or("");
    (2..=3).contains(&first.len())
        && first.bytes().all(|b| b.is_ascii_lowercase())
        && parts.all(|p| (2..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric()))
}

/// A version as shown: printable ASCII, no space, 1 to [`VERSION_MAX`].
pub fn version_ok(s: &str) -> bool {
    (1..=VERSION_MAX).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_graphic())
}

/// The field `f` of `o` as `{"<lang>": "<text>"}`: each tag [`lang_ok`], each text shown text of
/// at most `max`, at most [`LANGS_MAX`] languages. Not there = empty; there and not that = error.
pub fn by_lang(
    o: &Map<String, Value>,
    f: &str,
    max: usize,
) -> Result<BTreeMap<String, String>, String> {
    let Some(v) = o.get(f) else {
        return Ok(BTreeMap::new());
    };
    let m = v
        .as_object()
        .ok_or_else(|| format!("\"{f}\" is not {{\"<lang>\": \"<text>\"}}"))?;
    if m.len() > LANGS_MAX {
        return Err(format!("\"{f}\" has more than {LANGS_MAX} languages"));
    }
    let mut out = BTreeMap::new();
    for (lang, t) in m {
        if !lang_ok(lang) {
            return Err(format!("\"{f}\": {lang:?} is not a language tag"));
        }
        match t.as_str() {
            Some(s) if info::shown_text_ok(s, max) => {
                out.insert(lang.clone(), s.to_string());
            }
            _ => return Err(format!("\"{f}\".{lang} is not text this AIB shows")),
        }
    }
    Ok(out)
}

impl Card {
    /// The title and summary in `want`, else in [`FALLBACK_LANG`], else the thing's own: one
    /// language for both, so a title and its summary are never in two languages; a language
    /// that has only one of the two gives the thing's own for the other.
    pub fn shown(&self, want: &str) -> Shown {
        let i = &self.info;
        let lang = [want, FALLBACK_LANG]
            .into_iter()
            .find(|l| i.titles.contains_key(*l) || i.summaries.contains_key(*l));
        let pick = |m: &BTreeMap<String, String>, own: &str| {
            lang.and_then(|l| m.get(l))
                .cloned()
                .unwrap_or_else(|| own.to_string())
        };
        Shown {
            title: pick(&i.titles, &self.id),
            summary: pick(&i.summaries, &self.original_summary),
            lang: lang.map(str::to_string),
        }
    }

    /// The card as the page reads it (IFACE-itemcard-page-fc7f9-1128 r0: `author` is what the
    /// maker wrote, each key left out when not said; `measured` is AIB's own; `i18n` is kept
    /// translations, none in this version). `shown` is the words already picked for `want`.
    /// `refused` is why aibd will not turn the thing on or write it (a word from the caller).
    pub fn to_json(&self, want: &str, m: &Measured, refused: Option<&str>) -> Value {
        let s = self.shown(want);
        let i = &self.info;
        let mut author = Map::new();
        let mut put = |k: &str, v: Value| {
            let said = match &v {
                Value::Null => false,
                Value::Array(a) => !a.is_empty(),
                Value::Object(o) => !o.is_empty(),
                _ => true,
            };
            if said {
                author.insert(k.to_owned(), v);
            }
        };
        put("title", json!(i.titles));
        put("summary", json!(i.summaries));
        put("by", json!(i.developer));
        put("source_url", json!(i.homepage));
        put("version", json!(self.version));
        put("updated", json!(i.updated));
        put("license", json!(i.license));
        put("platforms", json!(i.platforms));
        put(
            "permissions",
            Value::Array(
                i.permissions
                    .iter()
                    .map(|w| json!({"word": w, "known": info::permission_known(w)}))
                    .collect(),
            ),
        );
        let tree8: Option<String> = m.tree.as_ref().map(|t| t.chars().take(8).collect());
        let mut card = json!({
            "kind": self.kind.word(),
            "id": self.id,
            "name": self.id,
            "author": author,
            "measured": {
                "source": {"type": m.source.word()},
                "files": m.files, "scripts": m.scripts, "tree8": tree8,
                "local_changed": false, "wants": m.wants, "invisible": m.invisible,
            },
            "i18n": {},
            "shown": {
                "title": s.title, "summary": s.summary, "lang": s.lang,
                "from": if s.lang.is_some() { "author" } else { "original" },
            },
            "original": {"summary": self.original_summary},
            "refused": refused,
        });
        // a name off the list is not said at all (the page draws the first letter)
        if let Some(i) = &self.info.icon {
            card["icon"] = json!(i);
        }
        // GITHUB 推薦 (IFACE-github-picks-data-c2f0b-1128 r1 §1): every card has the new keys
        crate::picks::add_defaults(&mut card);
        card
    }
}

/// AIB's own icons (DECISION-itemcard-council-ebab8-1128 §十一; the page draws each as its own
/// inline SVG, fc7f9 holds the same list). Nothing is downloaded and no maker's SVG or picture
/// is taken: an item only names one of these.
pub const ICONS: &[&str] = &[
    "chart", "broom", "thermo", "key", "book", "code", "globe", "brush", "shield", "bolt",
    "folder", "console", "chat", "search", "image", "music", "clock", "calendar", "mail", "cloud",
    "lock", "gear", "star", "puzzle",
];

/// The icon an item names, when it is one of [`ICONS`]; anything else (another name, not a
/// string, a path, a URL, SVG text) is left out, not refused: the card is still shown.
pub fn icon_of(o: &Map<String, Value>) -> Option<String> {
    o.get("icon")
        .and_then(Value::as_str)
        .filter(|w| ICONS.contains(w))
        .map(str::to_owned)
}

/// A plugin's card, from its file as [`crate::parse`] read it.
pub fn of_plugin(m: &crate::Manifest) -> Card {
    Card {
        kind: Kind::Plugin,
        id: m.name.clone(),
        original_summary: m.summary.clone(),
        version: Some(m.version.clone()),
        info: m.info.clone(),
    }
}

/// A theme's card from its `theme.json`: `schema_version` is [`THEME_SCHEMA`], `theme_id` a
/// plugin-style name; `summary` and `version` may be left out; the rest are the plugin file's
/// field names ([`crate::info::read`]).
pub fn read_theme(text_json: &str) -> Result<Card, String> {
    let v = crate::strict_json(text_json)?;
    let o = v.as_object().ok_or("not an object")?;
    match o.get("schema_version").and_then(Value::as_str) {
        Some(THEME_SCHEMA) => {}
        other => return Err(format!("schema_version {other:?} is not {THEME_SCHEMA:?}")),
    }
    let id = o
        .get("theme_id")
        .and_then(Value::as_str)
        .filter(|s| crate::name_ok(s))
        .ok_or("\"theme_id\" is not a-z 0-9 -")?
        .to_string();
    let summary = match o.get("summary") {
        None => String::new(),
        Some(s) => s
            .as_str()
            .filter(|s| info::shown_text_ok(s, SUMMARY_MAX))
            .ok_or("\"summary\" is not text this AIB shows")?
            .to_string(),
    };
    let version = match o.get("version") {
        None => None,
        Some(s) => Some(
            s.as_str()
                .filter(|s| version_ok(s))
                .ok_or("\"version\" is not a version")?
                .to_string(),
        ),
    };
    Ok(Card {
        kind: Kind::Theme,
        id,
        original_summary: summary,
        version,
        info: info::read(o)?,
    })
}

/// A skill's card. `metadata` is its front matter's `metadata:` as `key ⇒ value` (one line each,
/// already unquoted); the keys read are `title.<lang>`, `summary.<lang>`, `author`,
/// `source_url`, `version`, `updated`, `platforms` (space-separated); others are left alone, as
/// a plugin file's unknown fields are. `license` is the front matter's own key.
pub fn of_skill(
    name: &str,
    description: &str,
    license: Option<&str>,
    metadata: &BTreeMap<String, String>,
) -> Result<Card, String> {
    let mut o = Map::new();
    let mut titles = Map::new();
    let mut summaries = Map::new();
    for (k, v) in metadata {
        let v = Value::from(v.as_str());
        if let Some(l) = k.strip_prefix("title.") {
            titles.insert(l.to_string(), v);
        } else if let Some(l) = k.strip_prefix("summary.") {
            summaries.insert(l.to_string(), v);
        } else {
            match k.as_str() {
                "author" => {
                    o.insert("developer".into(), v);
                }
                "source_url" => {
                    o.insert("homepage".into(), v);
                }
                "updated" => {
                    o.insert("updated".into(), v);
                }
                "icon" => {
                    o.insert("icon".into(), v);
                }
                "platforms" => {
                    let words: Vec<Value> =
                        metadata[k].split_whitespace().map(Value::from).collect();
                    o.insert("platforms".into(), Value::Array(words));
                }
                _ => {}
            }
        }
    }
    if !titles.is_empty() {
        o.insert("titles".into(), Value::Object(titles));
    }
    if !summaries.is_empty() {
        o.insert("summaries".into(), Value::Object(summaries));
    }
    if let Some(l) = license {
        o.insert("license".into(), Value::from(l));
    }
    let version = match metadata.get("version") {
        None => None,
        Some(s) if version_ok(s) => Some(s.clone()),
        Some(_) => return Err("metadata version is not a version".into()),
    };
    Ok(Card {
        kind: Kind::Skill,
        id: name.to_string(),
        original_summary: description.to_string(),
        version,
        info: info::read(&o)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn a_language_tag_is_a_short_plain_tag() {
        for good in ["en", "zh-TW", "zh-Hant-TW", "es-419", "yue"] {
            assert!(lang_ok(good), "reason: refused {good}");
        }
        for bad in [
            "",
            "e",
            "EN",
            "zh_TW",
            "zh-",
            "-en",
            "zh-T",
            "en-\u{202E}x",
            "abcd",
            "zh-Hant-TW-x-abcdef",
        ] {
            assert!(!lang_ok(bad), "reason: taken {bad:?}");
        }
    }

    /// DESIGN §A: the user's language → en → the thing's own; one language for title and summary.
    #[test]
    fn the_shown_words_fall_back_to_english_then_to_the_things_own() {
        let c = of_skill(
            "ship",
            "Push chains",
            None,
            &meta(&[
                ("title.zh-TW", "推送串"),
                ("title.en", "Ship"),
                ("summary.en", "Push it"),
            ]),
        )
        .unwrap();
        let zh = c.shown("zh-TW");
        assert_eq!(
            (zh.title.as_str(), zh.lang.as_deref()),
            ("推送串", Some("zh-TW"))
        );
        // zh-TW has no summary: the skill's own, not the English one (one language per pair)
        assert_eq!(zh.summary, "Push chains");
        let ja = c.shown("ja");
        assert_eq!(
            (ja.title.as_str(), ja.summary.as_str()),
            ("Ship", "Push it")
        );
        assert_eq!(ja.lang.as_deref(), Some("en"));
        let bare = of_skill("ship", "Push chains", None, &BTreeMap::new()).unwrap();
        let s = bare.shown("zh-TW");
        assert_eq!(
            (s.title.as_str(), s.summary.as_str(), s.lang),
            ("ship", "Push chains", None)
        );
        let j = bare.to_json("zh-TW", &Measured::of_file(Source::Local), None);
        assert_eq!(j["shown"]["from"], "original");
        // nothing said: no key in `author` (the page tells "not said" by the key being absent)
        assert_eq!(j["author"], json!({}));
    }

    #[test]
    fn a_skills_metadata_maps_to_the_plugin_files_fields() {
        let c = of_skill(
            "ship",
            "d",
            Some("MIT"),
            &meta(&[
                ("author", "Ez2"),
                ("source_url", "https://github.com/ez2app/skills"),
                ("version", "1.2.0"),
                ("updated", "2026-11-28"),
                ("platforms", "macos windows"),
                ("something.else", "left alone"),
            ]),
        )
        .unwrap();
        assert_eq!(c.info.developer.as_deref(), Some("Ez2"));
        assert_eq!(
            c.info.homepage.as_deref(),
            Some("https://github.com/ez2app/skills")
        );
        assert_eq!(c.info.license.as_deref(), Some("MIT"));
        assert_eq!(c.info.platforms, ["macos", "windows"]);
        assert_eq!(c.version.as_deref(), Some("1.2.0"));
        let mut m = Measured::of_file(Source::Local);
        m.scripts = 2;
        m.tree = Some("0123456789abcdef".into());
        let j = c.to_json("en", &m, None);
        // GS33: what the maker says and what AIB measured are two parts
        assert_eq!(
            j["author"]["source_url"],
            "https://github.com/ez2app/skills"
        );
        assert_eq!(j["author"]["by"], "Ez2");
        assert_eq!(j["measured"]["source"]["type"], "local");
        assert_eq!(j["measured"]["scripts"], 2);
        assert_eq!(j["measured"]["tree8"], "01234567");
        assert_eq!(
            (j["kind"].as_str(), j["name"].as_str()),
            (Some("skill"), Some("ship"))
        );
    }

    #[test]
    fn card_words_that_would_draw_themselves_as_something_else_are_refused() {
        for (k, v) in [
            ("title.en", "Ship\u{202E}exe.txt"),
            ("summary.en", "a\u{0007}"),
            ("title.en", " lead"),
            ("source_url", "http://example.com"),
            ("source_url", "https://u@example.com"),
            ("updated", "2026-02-30"),
            ("platforms", "solaris"),
            ("version", "1 2"),
            ("title.EN", "x"),
        ] {
            assert!(
                of_skill("s", "d", None, &meta(&[(k, v)])).is_err(),
                "reason: taken {k}={v:?}"
            );
        }
        assert!(of_skill(
            "s",
            "d",
            None,
            &meta(&[("title.en", "x".repeat(TITLE_MAX + 1).as_str())])
        )
        .is_err());
        assert!(of_skill(
            "s",
            "d",
            None,
            &meta(&[("title.en", "x".repeat(TITLE_MAX).as_str())])
        )
        .is_ok());
    }

    #[test]
    fn a_plugin_file_gives_its_card_with_titles_by_language() {
        let text = r#"{"schema":"aib-plugin/v1","name":"demo","version":"1.0.0","summary":"s",
            "paid":false,"default":"on","commands":[{"name":"run","bin":"bin/demo"}],
            "titles":{"zh-TW":"示範"},"summaries":{"zh-TW":"示範用"}}"#;
        let m = crate::parse(text, "demo").unwrap();
        let c = of_plugin(&m);
        let s = c.shown("zh-TW");
        assert_eq!((s.title.as_str(), s.summary.as_str()), ("示範", "示範用"));
        assert_eq!(c.shown("fr").title, "demo");
        let bad = text.replace(r#""zh-TW":"示範"}"#, "\"zh-TW\":\"示\u{202e}範\"}");
        assert!(crate::parse(&bad, "demo").is_err());
        let not_map = text.replace(r#"{"zh-TW":"示範"}"#, r#""示範""#);
        assert!(crate::parse(&not_map, "demo").is_err());
    }

    #[test]
    fn a_theme_file_gives_its_card_and_the_shipped_theme_reads() {
        let c = read_theme(include_str!("../../../aib/themes/aib-default.json")).unwrap();
        assert_eq!((c.kind, c.id.as_str()), (Kind::Theme, "aib-default"));
        let t = r#"{"schema_version":"aib-theme/v1","theme_id":"night","summary":"Dark",
            "version":"2.0","titles":{"zh-TW":"夜"},"developer":"Ez2"}"#;
        let c = read_theme(t).unwrap();
        assert_eq!(c.shown("zh-TW").title, "夜");
        assert_eq!(c.info.developer.as_deref(), Some("Ez2"));
        assert!(read_theme(&t.replace("aib-theme/v1", "aib-theme/v2")).is_err());
        assert!(read_theme(&t.replace("\"night\"", "\"Night\"")).is_err());
        assert!(read_theme(&t.replace("\"Ez2\"", "\"Ez2\\u202e\"")).is_err());
        // a key twice is an error, not the last one
        assert!(read_theme(&t.replace(
            "\"version\":\"2.0\"",
            "\"version\":\"2.0\",\"version\":\"3\""
        ))
        .is_err());
    }

    /// DECISION-itemcard §十一: only a name on AIB's own list is said; any other name, a path, a
    /// URL, SVG text or a non-string is left out and the card is still read.
    #[test]
    fn an_icon_is_only_one_of_aibs_own() {
        assert_eq!(ICONS.len(), 24);
        let mut seen = ICONS.to_vec();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), ICONS.len(), "reason: icon_twice");
        let of = |v: Value| {
            let mut o = Map::new();
            o.insert("icon".into(), v);
            icon_of(&o)
        };
        assert_eq!(of(json!("broom")).as_deref(), Some("broom"));
        for bad in [
            json!("Broom"),
            json!("made-up"),
            json!("https://example.com/i.png"),
            json!("<svg onload=x>"),
            json!("../broom"),
            json!(["broom"]),
            json!(1),
        ] {
            assert_eq!(of(bad.clone()), None, "reason: taken {bad}");
        }
        let c = of_skill("s", "d", None, &meta(&[("icon", "book")])).unwrap();
        let j = c.to_json("zh-TW", &Measured::of_file(Source::Local), None);
        assert_eq!(j["icon"], "book");
        let c = of_skill("s", "d", None, &meta(&[("icon", "nope")])).unwrap();
        let j = c.to_json("zh-TW", &Measured::of_file(Source::Local), None);
        assert!(j.get("icon").is_none(), "reason: off_list_icon_said");
    }
}
