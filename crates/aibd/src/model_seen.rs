//! The models seats on this computer said they run, kept across starts (Andy 11-29 05:52, the
//! third time that night: 「其他的 ai模型數字還是沒出現」; ebab8 05:54). A seat is opened as
//! `opus`; only the seat itself says it runs `claude-opus-5-5`. The page's model picker shows
//! what was said: beside a name a seat was opened as, the model a seat opened so said last
//! (`seen_id`); for a brand aibd has no list of (grok, copilot, agy), the models its seats said.
//!
//! - Nothing here is a table of aibd's: every id is what a seat's own program said
//!   ([`crate::usage::model_of`]), and a name no seat was opened as has no `seen_id`.
//! - Only plain model names are kept ([`crate::usage::model_shape`], 3e53b 11-29 05:00), at most
//!   [`MAX_IDS`] a brand and [`MAX_OPENED`] names; shown, never judged. A seat's start is not
//!   refused or changed by anything here.
//! - Written when a seat says its model ([`said`], from the seat's output), never by a read:
//!   `GET /api/v1/version` only reads the file ([`load`]). The file is aibd's own, in its data
//!   folder ([`FILE`]), owner only; one that is not read is as none.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

/// The file in aibd's data folder.
pub const FILE: &str = "models-seen.json";
/// A file larger than this is not read.
pub const MAX_FILE_BYTES: u64 = 64 * 1024;
/// At most this many models are kept for a brand (the one said longest ago leaves).
pub const MAX_IDS: usize = 16;
/// At most this many names seats were opened as are kept for a brand.
pub const MAX_OPENED: usize = 16;

/// What a seat opened as a name said it runs, and when.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Said {
    pub id: String,
    pub at: String,
}

/// One brand's models.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Brand {
    /// The name a seat was opened as → what it said it runs (the newest saying).
    #[serde(default)]
    pub opened_as: BTreeMap<String, Said>,
    /// Every model a seat of the brand said it runs → when it was first said.
    #[serde(default)]
    pub ids: BTreeMap<String, String>,
    /// Models this account's CLI/server explicitly rejected as unavailable.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub unavailable: BTreeSet<String>,
    /// r41 (9ad07 12-16): what a seat opened with no model (the brand's own default) said it
    /// runs last, so the page can say what 「預設」 is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_said: Option<Said>,
    /// r46 (9ad07 12-18, Andy 「沒有帶出數字版號，這非常重要」): what the brand's CLI's own list
    /// said each name runs (claude's `initialize` `models`: `value` → `resolvedModel`), from the
    /// latest seat start; `at` is when that name's id was first listed as it is. A name the
    /// latest list does not have is not here.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub listed: BTreeMap<String, Said>,
}

/// The file's content.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seen {
    #[serde(default)]
    pub brands: BTreeMap<String, Brand>,
}

/// A name or id that may be kept: a plain model name.
fn plain(s: &str) -> bool {
    crate::usage::model_shape(s).is_some()
}

/// A time as aibd writes one (RFC 3339): at most 40 of digits and `- : . T Z +` (3e53b 06:00
/// N2: a file changed by something else shows no other text as a time).
fn time_shape(s: &str) -> bool {
    (1..=40).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_digit() || b"-:.TZ+".contains(&b))
}

impl Seen {
    /// A seat of `brand`, opened as `opened` (when it was given a model), said it runs `id` at
    /// `at`. Whether anything changed. A brand aibd does not open, or an id (or name) that is
    /// not a plain model name, changes nothing.
    pub fn learn(&mut self, brand: &str, opened: Option<&str>, id: &str, at: &str) -> bool {
        if !aib_seatopen::AIB2_BRANDS.contains(&brand) || !plain(id) {
            return false;
        }
        let b = self.brands.entry(brand.to_owned()).or_default();
        let mut changed = false;
        if b.unavailable.remove(id) {
            changed = true;
        }
        if !b.ids.contains_key(id) {
            b.ids.insert(id.to_owned(), at.to_owned());
            changed = true;
            while b.ids.len() > MAX_IDS {
                let Some(oldest) = b
                    .ids
                    .iter()
                    .min_by(|x, y| x.1.cmp(y.1).then(x.0.cmp(y.0)))
                    .map(|(k, _)| k.clone())
                else {
                    break;
                };
                b.ids.remove(&oldest);
            }
        }
        // no name given: the brand's own default said it
        if opened.is_none() && b.default_said.as_ref().is_none_or(|s| s.id != id) {
            b.default_said = Some(Said {
                id: id.to_owned(),
                at: at.to_owned(),
            });
            changed = true;
        }
        // a name that is the id itself says nothing more
        if let Some(name) = opened.filter(|n| plain(n) && *n != id) {
            let known = b.opened_as.get(name).is_some_and(|s| s.id == id);
            let room = b.opened_as.contains_key(name) || b.opened_as.len() < MAX_OPENED;
            if !known && room {
                b.opened_as.insert(
                    name.to_owned(),
                    Said {
                        id: id.to_owned(),
                        at: at.to_owned(),
                    },
                );
                changed = true;
            }
        }
        changed
    }

    /// `brand`'s CLI listed `rows` (name → id) at `at`: the names it lists now, each with its id;
    /// one it no longer lists is dropped (unknown again), one whose id is unchanged keeps its
    /// time. Not plain names, `default` (that is [`Brand::default_said`]) and past
    /// [`MAX_OPENED`] are left out. Whether anything changed.
    pub fn learn_list(&mut self, brand: &str, rows: &[(String, String)], at: &str) -> bool {
        if !aib_seatopen::AIB2_BRANDS.contains(&brand) {
            return false;
        }
        let b = self.brands.entry(brand.to_owned()).or_default();
        let mut now: BTreeMap<String, Said> = BTreeMap::new();
        for (name, id) in rows {
            if name == LIST_DEFAULT || !plain(name) || !plain(id) || now.len() >= MAX_OPENED {
                continue;
            }
            let kept = b.listed.get(name).filter(|s| s.id == *id).cloned();
            now.insert(
                name.clone(),
                kept.unwrap_or_else(|| Said {
                    id: id.clone(),
                    at: at.to_owned(),
                }),
            );
        }
        if now == b.listed {
            return false;
        }
        b.listed = now;
        true
    }

    /// What was read from a file, with everything that may not be kept left out (a file
    /// edited by hand, or by anything else that can write it, shows nothing that is not a
    /// plain model name of a brand aibd opens).
    fn checked(self) -> Seen {
        let mut out = Seen::default();
        for (brand, b) in self.brands {
            if !aib_seatopen::AIB2_BRANDS.contains(&brand.as_str()) {
                continue;
            }
            let kept = Brand {
                opened_as: b
                    .opened_as
                    .into_iter()
                    .filter(|(n, s)| plain(n) && plain(&s.id) && time_shape(&s.at))
                    .take(MAX_OPENED)
                    .collect(),
                ids: b
                    .ids
                    .into_iter()
                    .filter(|(i, at)| plain(i) && time_shape(at))
                    .take(MAX_IDS)
                    .collect(),
                unavailable: b
                    .unavailable
                    .into_iter()
                    .filter(|i| plain(i))
                    .take(MAX_IDS)
                    .collect(),
                default_said: b.default_said.filter(|s| plain(&s.id) && time_shape(&s.at)),
                listed: b
                    .listed
                    .into_iter()
                    .filter(|(n, s)| plain(n) && plain(&s.id) && time_shape(&s.at))
                    .take(MAX_OPENED)
                    .collect(),
            };
            out.brands.insert(brand, kept);
        }
        out
    }
}

/// The file at `path`, checked; nothing when it is not there, too large, a link, or not read.
pub fn load(path: &Path) -> Seen {
    let Ok(m) = std::fs::symlink_metadata(path) else {
        return Seen::default();
    };
    if !m.is_file() || m.len() > MAX_FILE_BYTES {
        return Seen::default();
    }
    std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice::<Seen>(&b).ok())
        .map(Seen::checked)
        .unwrap_or_default()
}

/// `seen` written to `path`: a new file beside it (owner only on POSIX), renamed over.
pub fn save(path: &Path, seen: &Seen) -> std::io::Result<()> {
    let text = serde_json::to_vec(seen).map_err(std::io::Error::other)?;
    let name = path
        .file_name()
        .ok_or_else(|| std::io::Error::other("no file name"))?
        .to_string_lossy()
        .into_owned();
    let tmp = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    let _ = std::fs::remove_file(&tmp);
    let written = crate::turn_wire::open_new_private(&tmp).and_then(|mut f| {
        use std::io::Write;
        f.write_all(&text)?;
        f.sync_all()
    });
    let renamed = written.and_then(|()| std::fs::rename(&tmp, path));
    if renamed.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    renamed
}

/// Where [`said`] finds a seat's brand and what it was opened as, and the file it writes.
static HOME: OnceLock<(Arc<aib_store::Store>, PathBuf)> = OnceLock::new();
/// One writer at a time.
static WRITING: Mutex<()> = Mutex::new(());

/// aibd started: seats' sayings are kept in `data`'s [`FILE`] from now on.
pub fn install(store: Arc<aib_store::Store>, data: &Path) {
    let _ = HOME.set((store, data.join(FILE)));
}

/// The seat `seat_id` said it runs `model` (its output's own line): kept, with what the seat
/// was opened as. Called from the seat's output reader when a session's model changes, so once
/// a session; nothing happens before [`install`] or for a seat the store does not know.
pub fn said(seat_id: &str, model: &str, first: bool) {
    let Some((store, path)) = HOME.get() else {
        return;
    };
    let Ok(metas) = store.seat_metas() else {
        return;
    };
    let Some(meta) = metas.iter().find(|m| m.seat_id == seat_id) else {
        return;
    };
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let mut seen = load(path);
    let at = crate::sessions::now_rfc3339();
    // DESIGN-model-live r1 §2 (Andy 12-17 「預設」 shown as Fable): only a session's first model
    // line can say what the default runs; a later change (a /model or set_model) never does
    let opened = opened_for(first, meta.model.as_deref(), model);
    if seen.learn(&meta.provider, opened, model, &at) && save(path, &seen).is_err() {
        tracing::warn!("model_seen: the models seats said are not written");
    }
}

/// What a model line is learned as (DESIGN-model-live §2): a session's first line, as what the
/// seat was opened with (none: the brand's default); a later change, as itself, so it is never
/// taken for what the default runs.
pub fn opened_for<'a>(first: bool, opened: Option<&'a str>, model: &'a str) -> Option<&'a str> {
    if first {
        opened
    } else {
        Some(model)
    }
}

/// What `brand`'s CLI itself said its default runs (claude's `initialize` `models` row
/// `default`, DESIGN-model-live r1 §2): kept as the brand's default, the one source the page's
/// 「預設」 reads, over anything a seat said later.
pub fn default_from_list(brand: &str, id: &str) {
    let Some((_, path)) = HOME.get() else {
        return;
    };
    if !aib_seatopen::AIB2_BRANDS.contains(&brand) || !plain(id) {
        return;
    }
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let mut seen = load(path);
    let b = seen.brands.entry(brand.to_owned()).or_default();
    if b.default_said.as_ref().is_some_and(|s| s.id == id) {
        return;
    }
    b.default_said = Some(Said {
        id: id.to_owned(),
        at: crate::sessions::now_rfc3339(),
    });
    if save(path, &seen).is_err() {
        tracing::warn!("model_seen: the default the CLI said is not written");
    }
}

/// What `brand`'s CLI itself listed (claude's `initialize` `models`, each `value` →
/// `resolvedModel`), kept by [`Seen::learn_list`] (r46, 9ad07 12-18).
pub fn list_from(brand: &str, rows: &[(String, String)]) {
    let Some((_, path)) = HOME.get() else {
        return;
    };
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let mut seen = load(path);
    if seen.learn_list(brand, rows, &crate::sessions::now_rfc3339()) && save(path, &seen).is_err() {
        tracing::warn!("model_seen: the models the CLI listed are not written");
    }
}

/// Extract a model id from a CLI/server "model not available / unknown model id" error line.
pub fn parse_unavailable_model(line: &str) -> Option<String> {
    // Copilot: `Execution failed: Model "claude-opus-5.5" is not available.`
    if let Some(rest) = line.split("Model \"").nth(1) {
        if let Some(id) = rest.split('"').next() {
            if rest.contains("is not available") && plain(id) {
                return Some(id.to_owned());
            }
        }
    }
    // Grok: `Error: Couldn't set model 'grok-4.7': Invalid params: "unknown model id"`
    if let Some(rest) = line.split("Couldn't set model '").nth(1) {
        if let Some(id) = rest.split('\'').next() {
            if plain(id) {
                return Some(id.to_owned());
            }
        }
    }
    None
}

/// Record that `model` was rejected as unavailable for `provider` on this account.
pub fn mark_unavailable(provider: &str, model: &str) {
    if !plain(model) || provider.is_empty() {
        return;
    }
    let Some((_, path)) = HOME.get() else {
        return;
    };
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let mut seen = load(path);
    let b = seen.brands.entry(provider.to_owned()).or_default();
    if b.unavailable.insert(model.to_owned()) && save(path, &seen).is_err() {
        tracing::warn!("model_seen: unavailable model not written");
    }
}

/// Clear `model` from `provider`'s unavailable set once a seat succeeds on it.
pub fn clear_unavailable(provider: &str, model: &str) {
    if !plain(model) || provider.is_empty() {
        return;
    }
    let Some((_, path)) = HOME.get() else {
        return;
    };
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let mut seen = load(path);
    if let Some(b) = seen.brands.get_mut(provider) {
        if b.unavailable.remove(model) && save(path, &seen).is_err() {
            tracing::warn!("model_seen: unavailable model clear not written");
        }
    }
}

/// What is kept in `data`'s [`FILE`].
pub fn kept(data: &Path) -> Seen {
    load(&data.join(FILE))
}

/// The word `models_source` has for a brand whose list is the models its seats said.
pub const SOURCE_SEEN: &str = "seen";
/// The list's own name for what a seat opened with no model runs (kept as `default_said`).
pub const LIST_DEFAULT: &str = "default";
/// `seen_source` of a row whose `seen_id` a seat opened as that name said.
pub const SEEN_SAID: &str = "said";
/// `seen_source` of a row whose `seen_id` the brand's CLI's own list gave.
pub const SEEN_CLI_LIST: &str = "cli_list";

/// What a row named `name` runs as, and from where: the newer of what a seat opened as it said
/// and what the CLI's list gave; a seat's own line wins a tie (it is what ran).
pub fn seen_for<'a>(b: &'a Brand, name: &str) -> Option<(&'a Said, &'static str)> {
    let said = b.opened_as.get(name).map(|s| (s, SEEN_SAID));
    let listed = b.listed.get(name).map(|s| (s, SEEN_CLI_LIST));
    match (said, listed) {
        (Some(x), Some(y)) => Some(if y.0.at > x.0.at { y } else { x }),
        (x, y) => x.or(y),
    }
}

/// Adds to every provider row of a version body what `seen` has for it: `seen_id` (and
/// `seen_at`, `seen_source`) on a model row whose id is a name a seat was opened as or the
/// brand's CLI listed ([`seen_for`]); and, for a brand whose
/// list is only its default (`models_source: "default_only"`), a row for each model its seats
/// said that is not listed yet (`source: "seen"`, the newest saying first), `models_source`
/// then [`SOURCE_SEEN`].
pub fn add_to(v: &mut Value, seen: &Seen) {
    let Some(rows) = v["capabilities"]["providers"].as_array_mut() else {
        return;
    };
    for r in rows.iter_mut() {
        let Some(b) = r["id"].as_str().and_then(|brand| seen.brands.get(brand)) else {
            continue;
        };
        let only_default = r["models_source"] == "default_only";
        let Some(models) = r["models"].as_array_mut() else {
            continue;
        };
        for m in models.iter_mut() {
            if let Some(id) = m["id"].as_str().map(str::to_owned) {
                if let Some((s, from)) = seen_for(b, &id) {
                    m["seen_id"] = json!(s.id);
                    m["seen_at"] = json!(s.at);
                    m["seen_source"] = json!(from);
                }
                if b.unavailable.contains(&id) {
                    m["unavailable"] = json!(true);
                }
            }
        }
        if !only_default {
            continue;
        }
        let mut said: Vec<(&String, &String)> = b.ids.iter().collect();
        said.sort_by(|x, y| y.1.cmp(x.1).then(x.0.cmp(y.0)));
        let mut added = false;
        for (id, at) in said {
            // a row is one a seat can be opened with: the name must also be one the open
            // takes (3e53b 06:00 N1: a row listed that the open refuses helps nobody)
            if !aib_seatopen::model_shape(id) || models.iter().any(|m| m["id"] == id.as_str()) {
                continue;
            }
            models.push(json!({"id": id, "label": id, "source": SOURCE_SEEN, "seen_at": at}));
            added = true;
        }
        if added {
            r["models_source"] = json!(SOURCE_SEEN);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Andy 11-29 05:52: a name a seat was opened as shows what that seat said it runs, the
    /// newest saying; a brand with no list shows the models its seats said; nothing is made up
    /// for a name no seat was opened as, and nothing that is not a plain model name is kept.
    #[test]
    fn what_seats_said_they_run_is_kept_by_brand_and_by_the_name_they_were_opened_as() {
        let mut s = Seen::default();
        assert!(s.learn(
            "claude",
            Some("opus"),
            "claude-opus-5",
            "2026-11-28T10:00:00Z"
        ));
        assert!(s.learn(
            "claude",
            Some("opus"),
            "claude-opus-5-5",
            "2026-11-29T05:00:00Z"
        ));
        assert!(
            !s.learn(
                "claude",
                Some("opus"),
                "claude-opus-5-5",
                "2026-11-29T06:00:00Z"
            ),
            "reason: same_saying_written_again"
        );
        assert!(s.learn("claude", None, "claude-haiku-5-5", "2026-11-29T05:01:00Z"));
        assert!(s.learn("grok", None, "grok-4.7", "2026-11-29T05:02:00Z"));
        assert!(s.learn("grok", Some("grok-4.6"), "grok-4.6", "2026-11-29T05:03:00Z"));
        for (brand, opened, id) in [
            ("gemini", None, "gemini-3"),
            ("claude", None, "<script>"),
            ("claude", None, ""),
            ("claude", None, "a\u{202e}b"),
        ] {
            assert!(
                !s.learn(brand, opened, id, "2026-11-29T05:04:00Z"),
                "reason: kept {brand} {id:?}"
            );
        }
        assert!(
            s.learn(
                "claude",
                Some("<b>"),
                "claude-sonnet-5-5",
                "2026-11-29T05:05:00Z"
            ),
            "reason: id_of_an_odd_name_not_kept"
        );
        let c = &s.brands["claude"];
        assert_eq!(
            c.opened_as["opus"].id, "claude-opus-5-5",
            "reason: older_saying_shown"
        );
        assert_eq!(
            c.opened_as.len(),
            1,
            "reason: odd_name_kept {:?}",
            c.opened_as
        );
        assert_eq!(c.ids.len(), 4);
        assert!(
            s.brands["grok"].opened_as.is_empty(),
            "reason: a_name_that_is_the_id_kept"
        );
        assert!(!s.brands.contains_key("gemini"));

        let mut body = json!({"capabilities": {"providers": [
            {"id": "claude", "models_source": "alias", "models": [
                {"id": "opus", "label": "opus", "source": "alias"},
                {"id": "fable", "label": "fable", "source": "alias"}]},
            {"id": "grok", "models_source": "default_only", "models": [
                {"id": "grok-4.6", "label": "grok-4.6", "source": "default", "default": true}]},
            {"id": "copilot", "models_source": "default_only", "models": []},
            {"id": "codex", "models_source": "codex_cache", "models": [{"id": "gpt-6.1-sol"}]}]}});
        s.learn("codex", None, "gpt-6.2-sol", "2026-11-29T05:06:00Z");
        // a model's name a seat said that an open would not take is kept, and not offered
        assert!(s.learn("grok", None, "Grok 4.7 (fast)", "2026-11-29T05:07:00Z"));
        assert!(!aib_seatopen::model_shape("Grok 4.7 (fast)"));
        add_to(&mut body, &s);
        let p = &body["capabilities"]["providers"];
        assert_eq!(
            p[0]["models"][0]["seen_id"], "claude-opus-5-5",
            "reason: no_seen_id"
        );
        assert_eq!(p[0]["models"][0]["seen_at"], "2026-11-29T05:00:00Z");
        assert!(
            p[0]["models"][1].get("seen_id").is_none(),
            "reason: seen_id_made_up"
        );
        assert_eq!(
            p[0]["models"].as_array().unwrap().len(),
            2,
            "reason: listed_brand_grew"
        );
        assert_eq!(p[0]["models_source"], "alias");
        // a brand with only its default: the models its seats said, the default row kept first
        assert_eq!(p[1]["models_source"], SOURCE_SEEN);
        assert_eq!(
            p[1]["models"],
            json!([
                {"id": "grok-4.6", "label": "grok-4.6", "source": "default", "default": true},
                {"id": "grok-4.7", "label": "grok-4.7", "source": "seen",
                 "seen_at": "2026-11-29T05:02:00Z"}]),
            "reason: said_models_not_listed"
        );
        // no seat of it said anything: as it was
        assert_eq!(p[2]["models_source"], "default_only");
        // a brand with a list of its own is not added to
        assert_eq!(
            p[3]["models"].as_array().unwrap().len(),
            1,
            "reason: own_list_grew"
        );
    }

    /// At most [`MAX_IDS`] models a brand, the one said longest ago leaving; the file is read
    /// back as written, and one that holds anything else is read without it.
    #[test]
    fn the_kept_models_are_capped_and_a_file_is_read_checked() {
        let mut s = Seen::default();
        for i in 0..MAX_IDS + 3 {
            s.learn(
                "copilot",
                None,
                &format!("m-{i:02}"),
                &format!("2026-11-29T05:{i:02}:00Z"),
            );
        }
        let ids = &s.brands["copilot"].ids;
        assert_eq!(ids.len(), MAX_IDS, "reason: uncapped");
        assert!(
            !ids.contains_key("m-00") && !ids.contains_key("m-02"),
            "reason: newest_left"
        );
        assert!(ids.contains_key("m-03") && ids.contains_key(&format!("m-{:02}", MAX_IDS + 2)));

        let d = tempfile::tempdir().unwrap();
        let path = d.path().join(FILE);
        assert_eq!(load(&path), Seen::default());
        save(&path, &s).unwrap();
        assert_eq!(load(&path), s, "reason: not_read_back");
        save(&path, &s).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "reason: file_not_private");
        }
        std::fs::write(
            &path,
            r#"{"brands":{"claude":{"opened_as":{"opus":{"id":"<img>","at":"2026-11-29T05:00:00Z"},
                "ok":{"id":"claude-opus-5-5","at":"2026-11-29T05:00:00Z"}},"ids":{"a b":"2026-11-29T05:00:00Z","<x>":"2026-11-29T05:00:00Z"}},
                "other":{"ids":{"m":"2026-11-29T05:00:00Z"}}},"more":1}"#,
        )
        .unwrap();
        let got = load(&path);
        assert_eq!(got.brands.len(), 1, "reason: unknown_brand_read");
        let c = &got.brands["claude"];
        assert_eq!(
            c.opened_as.keys().collect::<Vec<_>>(),
            ["ok"],
            "reason: odd_id_read"
        );
        assert_eq!(
            c.ids.keys().collect::<Vec<_>>(),
            ["a b"],
            "reason: odd_model_read"
        );
        // a time that is not a time's shape: that entry is not read
        std::fs::write(
            &path,
            r#"{"brands":{"grok":{"opened_as":{"fast":{"id":"grok-4.7","at":"<b>now</b>"}},
                "ids":{"grok-4.7":"2026-11-29T05:02:00Z","grok-4.6":"yesterday!"}}}}"#,
        )
        .unwrap();
        let g = load(&path).brands["grok"].clone();
        assert!(g.opened_as.is_empty(), "reason: odd_time_read");
        assert_eq!(
            g.ids.keys().collect::<Vec<_>>(),
            ["grok-4.7"],
            "reason: odd_time_read"
        );
        std::fs::write(&path, vec![b' '; (MAX_FILE_BYTES + 1) as usize]).unwrap();
        assert_eq!(load(&path), Seen::default(), "reason: large_file_read");
        std::fs::write(&path, "not json").unwrap();
        assert_eq!(load(&path), Seen::default());
    }

    #[test]
    fn unavailable_parsed_and_flagged() {
        assert_eq!(
            parse_unavailable_model(
                r#"Execution failed: Model "claude-opus-5.5" is not available."#
            )
            .as_deref(),
            Some("claude-opus-5.5")
        );
        assert_eq!(
            parse_unavailable_model(
                r#"Error: Couldn't set model 'grok-4.7': Invalid params: "unknown model id"."#
            )
            .as_deref(),
            Some("grok-4.7")
        );
        assert_eq!(parse_unavailable_model("normal log line"), None);

        let mut s = Seen::default();
        s.brands
            .entry("copilot".into())
            .or_default()
            .unavailable
            .insert("claude-opus-5.5".into());
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join(FILE);
        save(&path, &s).unwrap();
        let got = load(&path);
        assert!(got.brands["copilot"]
            .unavailable
            .contains("claude-opus-5.5"));

        let mut body = json!({
            "capabilities": {
                "providers": [{
                    "id": "copilot",
                    "models_source": "cli_list",
                    "models": [
                        {"id": "claude-opus-5.5", "label": "Claude Opus 5.5"},
                        {"id": "gpt-5.4", "label": "GPT-5.4"}
                    ]
                }]
            }
        });
        add_to(&mut body, &got);
        let ms = body["capabilities"]["providers"][0]["models"]
            .as_array()
            .unwrap();
        assert_eq!(ms[0]["unavailable"], json!(true));
        assert!(ms[1].get("unavailable").is_none());

        // Succeeding on the model clears unavailable.
        let mut s2 = got;
        assert!(s2.learn("copilot", None, "claude-opus-5.5", "2026-12-14T12:00:00Z"));
        assert!(!s2.brands["copilot"].unavailable.contains("claude-opus-5.5"));
    }

    /// r46 (9ad07 12-18, Andy 「沒有帶出數字版號，這非常重要」): the CLI's own list fills every
    /// name it lists, from the latest seat start; a name it does not list stays unknown; a list
    /// that changes moves the row; the newer of a seat's own line and the list wins (a tie: the
    /// seat's line); nothing is read from a table.
    #[test]
    fn the_clis_own_list_fills_each_row_and_follows_the_latest_list() {
        let t = |h: u8| format!("2026-12-18T{h:02}:00:00Z");
        let pairs = |r: &[(&str, &str)]| -> Vec<(String, String)> {
            r.iter()
                .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
                .collect()
        };
        let first = pairs(&[
            ("default", "claude-opus-5-5"),
            ("opus", "claude-opus-5-5"),
            ("fable", "claude-fable-5-2"),
            ("sonnet", "claude-sonnet-5-5"),
            ("haiku", "claude-haiku-5-5"),
            ("op;us", "claude-opus-6"),
        ]);
        let mut s = Seen::default();
        assert!(
            !s.learn_list("gemini", &first, &t(1)),
            "reason: other_brand_kept"
        );
        // a seat opened as opus said an older id before the list was ever given
        assert!(s.learn("claude", Some("opus"), "claude-opus-5", &t(0)));
        assert!(s.learn_list("claude", &first, &t(1)));
        let names: Vec<&str> = s.brands["claude"]
            .listed
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            names,
            ["fable", "haiku", "opus", "sonnet"],
            "reason: listed_names"
        );
        assert!(
            !s.learn_list("claude", &first, &t(2)),
            "reason: same_list_written_again"
        );
        let body = |s: &Seen| {
            let mut v = json!({"capabilities": {"providers": [
                {"id": "claude", "models_source": "alias", "models": [
                    {"id": "opus", "source": "alias"}, {"id": "fable", "source": "alias"},
                    {"id": "sonnet", "source": "alias"}, {"id": "haiku", "source": "alias"},
                    {"id": "best", "source": "alias"}]}]}});
            add_to(&mut v, s);
            v["capabilities"]["providers"][0]["models"].clone()
        };
        let m = body(&s);
        assert_eq!(
            m[1]["seen_id"], "claude-fable-5-2",
            "reason: list_not_shown"
        );
        assert_eq!(m[1]["seen_source"], SEEN_CLI_LIST);
        assert_eq!(m[1]["seen_at"], t(1));
        // the list (01:00) is newer than the seat's line (00:00)
        assert_eq!(
            m[0]["seen_id"], "claude-opus-5-5",
            "reason: older_seat_line_won"
        );
        assert!(m[4].get("seen_id").is_none(), "reason: missing_row_made_up");

        // the list changes: fable moves, haiku is no longer listed
        let second = pairs(&[
            ("opus", "claude-opus-5-5"),
            ("fable", "claude-fable-5-3"),
            ("sonnet", "claude-sonnet-5-5"),
        ]);
        assert!(s.learn_list("claude", &second, &t(3)));
        let m = body(&s);
        assert_eq!(
            m[1]["seen_id"], "claude-fable-5-3",
            "reason: list_change_not_shown"
        );
        assert_eq!(m[1]["seen_at"], t(3));
        assert_eq!(m[2]["seen_at"], t(1), "reason: unchanged_row_time_moved");
        assert!(m[3].get("seen_id").is_none(), "reason: dropped_row_kept");

        // a seat opened as sonnet says a newer id: it wins; a tie (fable, 03:00) is the seat's
        assert!(s.learn("claude", Some("sonnet"), "claude-sonnet-5-6", &t(4)));
        assert!(s.learn("claude", Some("fable"), "claude-fable-5-2", &t(3)));
        let m = body(&s);
        assert_eq!(
            m[2]["seen_id"], "claude-sonnet-5-6",
            "reason: newer_seat_line_lost"
        );
        assert_eq!(m[2]["seen_source"], SEEN_SAID);
        assert_eq!(
            m[1]["seen_id"], "claude-fable-5-2",
            "reason: tie_went_to_list"
        );
        assert_eq!(m[1]["seen_source"], SEEN_SAID);

        // kept across starts: the file is read back with the list
        let back = serde_json::from_slice::<Seen>(&serde_json::to_vec(&s).unwrap())
            .unwrap()
            .checked();
        assert_eq!(
            back.brands["claude"].listed, s.brands["claude"].listed,
            "reason: listed_not_read_back"
        );
    }

    /// DESIGN-model-live §2 (Andy 12-17: 「預設」 shown as Fable after a /model fable): only a
    /// session's first model line says what the default runs; a later switch never does.
    #[test]
    fn a_switch_after_the_start_does_not_move_the_default() {
        let mut s = Seen::default();
        let at = "2026-12-17T12:00:00Z";
        assert!(s.learn(
            "claude",
            opened_for(true, None, "claude-opus-5-5"),
            "claude-opus-5-5",
            at
        ));
        s.learn(
            "claude",
            opened_for(false, None, "claude-fable-5-2"),
            "claude-fable-5-2",
            at,
        );
        assert_eq!(
            s.brands["claude"]
                .default_said
                .as_ref()
                .map(|d| d.id.as_str()),
            Some("claude-opus-5-5"),
            "reason: switch_moved_the_default"
        );
        // a new seat opened on the default, at its start, still says it
        s.learn(
            "claude",
            opened_for(true, None, "claude-sonnet-5-5"),
            "claude-sonnet-5-5",
            at,
        );
        assert_eq!(
            s.brands["claude"]
                .default_said
                .as_ref()
                .map(|d| d.id.as_str()),
            Some("claude-sonnet-5-5"),
            "reason: start_did_not_say_the_default"
        );
    }
}
