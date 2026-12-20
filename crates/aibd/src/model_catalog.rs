//! r41 (9ad07 12-16, Andy 選甲): the model catalogue the page reads to show
//! 「Fable 5.2(claude-fable-5-2)」. Added to each `capabilities.providers[]` row of
//! `GET /api/v1/version` after [`crate::model_list::add_to`] and [`crate::model_seen::add_to`];
//! nothing is renamed or removed (R14: the API only grows).
//!
//! Per model row:
//! - `alias`: the name a claude row is (fable, opus …; its CLI picks the newest of each), else null;
//! - `model_id`: the id the row runs as. An alias row: what a seat opened as that name said it
//!   runs (`seen_id`), null when no seat said it. Any other row: its id;
//! - `version_label`: what a customer reads. A claude id said by a seat is read by one rule
//!   ([`claude_label`], `claude-fable-5-2` → `Fable 5.2`); any other row keeps the label its
//!   list gave. Null when there is no id to read it from;
//! - `latest`: an alias row is always the newest of its family (its CLI picks it); any other
//!   row with a version is latest when no row of the same family ([`family`]) has a higher one.
//!
//! Per provider row:
//! - `default_resolves {model, model_id, version_label}`: what 「預設」 runs as. A default set
//!   for the brand: that row's model and id. None set: what a seat opened with no model said
//!   last ([`crate::model_seen::Brand::default_said`]); nothing said: all null;
//! - `catalog_as_of`: only for a list that is aibd's own table (grok, copilot, one place in
//!   `model_list.rs`): the day that table was last checked ([`KNOWN_AS_OF`]).
//!
//! Andy 11-29 05:52 (seat persona rule): version numbers come only from what a seat's own
//! program said or what a brand's own list gave; no table of claude ids is kept here.

use serde_json::{json, Value};

/// The day the grok / copilot lists in `model_list.rs` were last checked (8c946c3ea21).
pub const KNOWN_AS_OF: &str = "2026-12-15";

/// The `models_source` words of a list that is aibd's own table.
pub const TABLE_SOURCES: [&str; 2] = ["grok_known", "copilot_known"];

/// A claude model id as a customer reads it: `claude-<family>-<major>[-<minor>][-<yyyymmdd>]`
/// → `<Family> <major>[.<minor>]`. Anything else: `None`.
pub fn claude_label(id: &str) -> Option<String> {
    let rest = id.strip_prefix("claude-")?;
    let mut parts = rest.split('-');
    let fam = parts
        .next()
        .filter(|f| !f.is_empty() && f.bytes().all(|b| b.is_ascii_lowercase()))?;
    let nums: Vec<&str> = parts.collect();
    let num = |s: &&str| !s.is_empty() && s.len() <= 3 && s.bytes().all(|b| b.is_ascii_digit());
    let ver: Vec<&str> = match nums.as_slice() {
        [a] if num(a) => vec![*a],
        [a, b] if num(a) && num(b) => vec![*a, *b],
        [a, d] if num(a) && d.len() == 8 && d.bytes().all(|b| b.is_ascii_digit()) => vec![*a],
        [a, b, d] if num(a) && num(b) && d.len() == 8 && d.bytes().all(|b| b.is_ascii_digit()) => {
            vec![*a, *b]
        }
        _ => return None,
    };
    let mut f = fam.chars();
    let head = f.next()?.to_ascii_uppercase();
    Some(format!("{head}{} {}", f.as_str(), ver.join(".")))
}

/// A `-` part that is a version: digits, maybe with dots between them (`4.7`, `5`).
fn version_part(p: &str) -> bool {
    !p.is_empty()
        && !p.starts_with('.')
        && !p.ends_with('.')
        && !p.contains("..")
        && p.bytes().all(|b| b.is_ascii_digit() || b == b'.')
}

/// The id with its version parts left out: rows of one family differ only in their version
/// (`gpt-6-luna` and `gpt-5.6-luna` are `gpt-luna`).
pub fn family(id: &str) -> String {
    id.split('-')
        .filter(|p| !version_part(p))
        .collect::<Vec<_>>()
        .join("-")
}

/// The id's version, number by number in order (`gpt-5.6-luna` → `[5, 6]`); empty: none.
pub fn version_of(id: &str) -> Vec<u64> {
    id.split('-')
        .filter(|p| version_part(p))
        .flat_map(|p| p.split('.'))
        .filter_map(|n| n.parse::<u64>().ok())
        .collect()
}

/// The catalogue fields, added to every provider row of a version body (see the module).
pub fn add_to(v: &mut Value, seen: &crate::model_seen::Seen) {
    let Some(rows) = v["capabilities"]["providers"].as_array_mut() else {
        return;
    };
    for r in rows.iter_mut() {
        let brand = r["id"].as_str().unwrap_or("").to_owned();
        let from_table = r["models_source"]
            .as_str()
            .is_some_and(|s| TABLE_SOURCES.contains(&s));
        // read before `models` borrows the row mutably
        let default = r["default_model"].as_str().map(str::to_owned);
        let Some(models) = r["models"].as_array_mut() else {
            continue;
        };
        for m in models.iter_mut() {
            let id = m["id"].as_str().unwrap_or("").to_owned();
            let is_alias = brand == "claude" && m["source"] == "alias";
            let model_id = if is_alias {
                m["seen_id"].as_str().map(str::to_owned)
            } else {
                Some(id.clone())
            };
            let label = match (&model_id, is_alias) {
                (None, _) => None,
                (Some(mid), true) => Some(claude_label(mid).unwrap_or_else(|| mid.clone())),
                (Some(mid), false) => claude_label(mid)
                    .or_else(|| m["label"].as_str().map(str::to_owned))
                    .or_else(|| Some(mid.clone())),
            };
            m["alias"] = if is_alias { json!(id) } else { Value::Null };
            m["model_id"] = json!(model_id);
            m["version_label"] = json!(label);
        }
        // latest: an alias always; any other row, the highest version of its family
        let marks: Vec<bool> = models
            .iter()
            .map(|m| {
                // an alias is the newest of its family once a seat said which that is; before,
                // nothing is said (9ad07 12-16: no 「最新」 with no number)
                if m["alias"].is_string() {
                    return m["model_id"].is_string();
                }
                let id = m["id"].as_str().unwrap_or("");
                let mine = version_of(id);
                if mine.is_empty() {
                    return false;
                }
                let fam = family(id);
                !models.iter().any(|o| {
                    let oid = o["id"].as_str().unwrap_or("");
                    !o["alias"].is_string() && family(oid) == fam && version_of(oid) > mine
                })
            })
            .collect();
        for (m, latest) in models.iter_mut().zip(marks) {
            m["latest"] = json!(latest);
        }
        let resolves = match default {
            Some(d) => {
                let row = models.iter().find(|m| m["id"] == d.as_str());
                let mid = row.and_then(|m| m["model_id"].as_str().map(str::to_owned));
                let lab = row.and_then(|m| m["version_label"].as_str().map(str::to_owned));
                json!({"model": d, "model_id": mid, "version_label": lab})
            }
            None => match seen
                .brands
                .get(&brand)
                .and_then(|b| b.default_said.as_ref())
            {
                Some(s) => json!({"model": null, "model_id": s.id,
                    "version_label": claude_label(&s.id).unwrap_or_else(|| s.id.clone())}),
                None => json!({"model": null, "model_id": null, "version_label": null}),
            },
        };
        r["default_resolves"] = resolves;
        r["catalog_as_of"] = if from_table {
            json!(KNOWN_AS_OF)
        } else {
            Value::Null
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_claude_id_reads_as_its_family_and_number() {
        assert_eq!(
            claude_label("claude-fable-5-2").as_deref(),
            Some("Fable 5.2")
        );
        assert_eq!(claude_label("claude-opus-5-5").as_deref(), Some("Opus 5.5"));
        assert_eq!(claude_label("claude-haiku-5").as_deref(), Some("Haiku 5"));
        assert_eq!(
            claude_label("claude-sonnet-4-5-20250929").as_deref(),
            Some("Sonnet 4.5")
        );
        // not a claude id, or not the shape: nothing made up
        assert_eq!(claude_label("fable"), None);
        assert_eq!(claude_label("gpt-6-luna"), None);
        assert_eq!(claude_label("claude-opus"), None);
        assert_eq!(claude_label("claude-opus-x-5"), None);
        assert_eq!(claude_label("claude-Opus-5-5"), None);
    }

    #[test]
    fn a_family_is_the_id_without_its_version() {
        assert_eq!(family("gpt-6-luna"), "gpt-luna");
        assert_eq!(family("gpt-5.6-luna"), "gpt-luna");
        assert_eq!(family("grok-4.7-build-fast"), "grok-build-fast");
        assert_eq!(family("kimi-k3"), "kimi-k3");
        assert_eq!(version_of("gpt-5.6-luna"), vec![5, 6]);
        assert_eq!(version_of("gpt-6-luna"), vec![6]);
        assert!(version_of("gpt-6-luna") > version_of("gpt-5.6-luna"));
        assert!(version_of("auto").is_empty());
    }

    fn body(provider: Value) -> Value {
        json!({"capabilities": {"providers": [provider]}})
    }

    #[test]
    fn an_alias_shows_the_id_a_seat_said_and_nothing_when_none_did() {
        let mut v = body(
            json!({"id": "claude", "models_source": "alias", "default_model": "fable",
            "models": [
                {"id": "fable", "label": "fable", "source": "alias", "default": true, "seen_id": "claude-fable-5-2"},
                {"id": "opus", "label": "opus", "source": "alias"}
            ]}),
        );
        add_to(&mut v, &crate::model_seen::Seen::default());
        let p = &v["capabilities"]["providers"][0];
        let m = &p["models"];
        assert_eq!(m[0]["alias"], "fable");
        assert_eq!(m[0]["model_id"], "claude-fable-5-2");
        assert_eq!(m[0]["version_label"], "Fable 5.2");
        assert_eq!(m[0]["latest"], true);
        assert_eq!(m[1]["model_id"], Value::Null);
        assert_eq!(m[1]["latest"], false, "reason: latest_with_no_number");
        assert_eq!(m[1]["version_label"], Value::Null);
        assert_eq!(p["default_resolves"]["model"], "fable");
        assert_eq!(p["default_resolves"]["model_id"], "claude-fable-5-2");
        assert_eq!(p["default_resolves"]["version_label"], "Fable 5.2");
        assert_eq!(p["catalog_as_of"], Value::Null);
    }

    #[test]
    fn latest_is_the_highest_of_each_family_only() {
        let mut v = body(json!({"id": "copilot", "models_source": "copilot_known",
        "models": [
            {"id": "gpt-5.6-luna", "label": "GPT-5.6 Luna", "source": "copilot_known"},
            {"id": "gpt-6-luna", "label": "GPT-6 Luna", "source": "copilot_known"},
            {"id": "gpt-4.1", "label": "GPT-4.1", "source": "copilot_known"},
            {"id": "auto", "label": "auto", "source": "copilot_known"}
        ]}));
        add_to(&mut v, &crate::model_seen::Seen::default());
        let p = &v["capabilities"]["providers"][0];
        let m = &p["models"];
        assert_eq!(m[0]["latest"], false);
        assert_eq!(m[1]["latest"], true);
        assert_eq!(m[2]["latest"], true);
        assert_eq!(m[3]["latest"], false);
        assert_eq!(m[1]["alias"], Value::Null);
        assert_eq!(m[1]["model_id"], "gpt-6-luna");
        assert_eq!(m[1]["version_label"], "GPT-6 Luna");
        assert_eq!(p["catalog_as_of"], KNOWN_AS_OF);
        assert_eq!(p["default_resolves"]["model_id"], Value::Null);
    }

    #[test]
    fn with_no_default_set_the_default_is_what_a_seat_opened_without_one_said() {
        let mut seen = crate::model_seen::Seen::default();
        assert!(seen.learn("claude", None, "claude-opus-5-5", "2026-12-16T00:00:00Z"));
        let mut v = body(
            json!({"id": "claude", "models_source": "alias", "default_model": null,
            "models": [{"id": "opus", "label": "opus", "source": "alias"}]}),
        );
        add_to(&mut v, &seen);
        let d = &v["capabilities"]["providers"][0]["default_resolves"];
        assert_eq!(d["model"], Value::Null);
        assert_eq!(d["model_id"], "claude-opus-5-5");
        assert_eq!(d["version_label"], "Opus 5.5");
    }
}
