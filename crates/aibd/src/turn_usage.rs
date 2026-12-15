//! What each turn of a seat used, and on which account (Andy 12-15 18:1x via 9ad07;
//! DESIGN-turn-usage-18992-1215): read from claude's own `result` line as it comes, kept beside
//! the session's output segments (`turn-usage.jsonl`, one line a turn, under the `n` of that
//! result line) and given to the page with the output it reads. Never written into the output
//! itself, never into the seat's own context; a seat's token is not given it.
//!
//! - The turn's tokens: `model_usage_since_last_result` (every model the turn used, its
//!   subagents' too), else the line's `usage` (the main model only).
//! - The account: the one the seat's program started with (a program does not change accounts
//!   while it runs: a relay starts another), its name, sign-in way and a key's last four, as
//!   they were then.
//! - The cost: a key account's only, the turn's own ([`crate::account_relay::turn_cost`]), said
//!   as aibd's own reckoning (本機估算).

use serde_json::{json, Map, Value};
use std::path::Path;

/// The file beside the segments.
pub const FILE: &str = "turn-usage.jsonl";
/// What the page says of a cost.
pub const COST_SAID: &str = "本機估算";

/// The four counts of one model's (or a turn's) use.
fn counts(m: &Value, keys: [&str; 4]) -> [u64; 4] {
    keys.map(|k| m.get(k).and_then(Value::as_u64).unwrap_or(0))
}

const SINCE_KEYS: [&str; 4] = [
    "inputTokens",
    "outputTokens",
    "cacheReadInputTokens",
    "cacheCreationInputTokens",
];
const USAGE_KEYS: [&str; 4] = [
    "input_tokens",
    "output_tokens",
    "cache_read_input_tokens",
    "cache_creation_input_tokens",
];

fn shown(c: [u64; 4]) -> Value {
    json!({"input": c[0], "output": c[1], "cache_read": c[2], "cache_write": c[3]})
}

/// A claude `result` line's own turn's tokens: `{input, output, cache_read, cache_write,
/// models}`; `None` for a line that is not one, or a turn that used nothing (the first result
/// after a resume says `{}`).
pub fn of_result(v: &Value) -> Option<Value> {
    if v.get("type").and_then(Value::as_str) != Some("result") {
        return None;
    }
    let mut total = [0u64; 4];
    let mut models = Map::new();
    match v
        .get("model_usage_since_last_result")
        .and_then(Value::as_object)
    {
        Some(per) => {
            for (name, m) in per {
                let c = counts(m, SINCE_KEYS);
                for (t, x) in total.iter_mut().zip(c) {
                    *t = t.saturating_add(x);
                }
                models.insert(name.clone(), shown(c));
            }
        }
        // an older claude: the main model's only
        None => total = counts(v.get("usage")?, USAGE_KEYS),
    }
    if total == [0; 4] {
        return None;
    }
    let mut o = shown(total);
    o["models"] = Value::Object(models);
    Some(o)
}

/// The record of one turn: its tokens, the account `acct` (`{id, label, method, key_last4}`)
/// and, for a key account, the turn's own cost.
pub fn record_of(v: &Value, n: i64, seat: &str, at: &str, acct: Option<Value>) -> Option<Value> {
    let mut r = of_result(v)?;
    r["n"] = json!(n);
    r["seat"] = json!(seat);
    r["at"] = json!(at);
    let key = acct
        .as_ref()
        .is_some_and(|a| a["method"].as_str() == Some("api_key"));
    if key {
        if let Some(c) = crate::account_relay::turn_cost(v) {
            r["cost_usd"] = json!((c * 10_000.0).round() / 10_000.0);
        }
    }
    r["account"] = acct.unwrap_or(Value::Null);
    Some(r)
}

/// A turn's record, made before its result line is stored; its `n` is set as it is written.
pub struct Pending {
    file: std::path::PathBuf,
    rec: Value,
}

/// A stdout line of session `session` about to be kept in `dir`: when it is claude's own
/// `result` line, its turn, to be written beside the segments. Off the async runtime and
/// before the output lock (the account is read here); a line that is not one costs a byte look.
pub fn pending(dir: &Path, session: &str, raw: &[u8]) -> Option<Pending> {
    if raw.first() != Some(&b'{') || !raw.windows(15).any(|w| w == b"\"type\":\"result\"") {
        return None;
    }
    let v = serde_json::from_slice::<Value>(raw).ok()?;
    let seat = crate::usage::board().seat_of(session)?;
    let acct = crate::account_relay::turn_account(&seat);
    let at = crate::sessions::now_rfc3339();
    let rec = record_of(&v, 0, &seat, &at, acct)?;
    Some(Pending {
        file: dir.join(FILE),
        rec,
    })
}

impl Pending {
    /// Written under the result line's `n`, just before the line itself is (b58db 12-15: a
    /// page that reads the line, and only reads on after it, finds its turn there).
    pub fn write(&self, n: i64) {
        let mut r = self.rec.clone();
        r["n"] = json!(n);
        let _ = append(&self.file, &r);
    }
}

/// One line added, the file owner-only when it is made.
fn append(p: &Path, r: &Value) -> std::io::Result<()> {
    let mut o = std::fs::OpenOptions::new();
    o.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let mut f = o.open(p)?;
    let mut line = r.to_string().into_bytes();
    line.push(b'\n');
    std::io::Write::write_all(&mut f, &line)
}

/// The turns kept in `dir` for records `lo ..= hi`, by `n`; what the page is given of each
/// (the account's id is aibd's own and is left out).
pub fn read(dir: &Path, lo: i64, hi: i64) -> std::collections::BTreeMap<i64, Value> {
    let mut out = std::collections::BTreeMap::new();
    let Ok(text) = std::fs::read_to_string(dir.join(FILE)) else {
        return out;
    };
    for line in text.lines() {
        let Ok(mut r) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let Some(n) = r["n"].as_i64().filter(|n| (lo..=hi).contains(n)) else {
            continue;
        };
        if let Some(a) = r.get_mut("account").and_then(Value::as_object_mut) {
            a.remove("id");
        }
        if r.get("cost_usd").is_some() {
            r["cost_said"] = json!(COST_SAID);
        }
        for k in ["n", "seat"] {
            if let Some(o) = r.as_object_mut() {
                o.remove(k);
            }
        }
        out.insert(n, r);
    }
    out
}

/// Each output item of `items` that is a turn's end gets its `turn_usage` (the page's read).
pub fn attach(dir: &Path, items: &mut [Value]) {
    let n_of = |v: Option<&Value>| v.and_then(|x| x["n"].as_i64());
    let (Some(lo), Some(hi)) = (n_of(items.first()), n_of(items.last())) else {
        return;
    };
    let kept = read(dir, lo, hi);
    if kept.is_empty() {
        return;
    }
    for it in items.iter_mut() {
        // only on a result line: a turn written for a line whose own write then failed names
        // an `n` the next line takes
        let result = it["payload"]["line"]
            .as_str()
            .is_some_and(|l| l.contains("\"type\":\"result\""));
        if !result {
            continue;
        }
        if let Some(u) = it["n"].as_i64().and_then(|n| kept.get(&n)) {
            it["turn_usage"] = u.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A real session's result lines (output.noindex s_c1c2aec9f65278e8): the first after a
    /// resume used nothing, the next says its own turn, every model of it.
    #[test]
    fn a_turns_usage_is_its_own_not_the_conversations() {
        let first = json!({"type": "result", "total_cost_usd": 803.7589,
            "usage": {"input_tokens": 0, "output_tokens": 0},
            "model_usage_since_last_result": {}});
        assert_eq!(of_result(&first), None, "reason: empty_turn_kept");
        let next = json!({"type": "result", "total_cost_usd": 805.7334,
            "usage": {"input_tokens": 40, "output_tokens": 29540},
            "modelUsage": {"claude-opus-5-5": {"inputTokens": 389481}},
            "model_usage_since_last_result": {
                "claude-opus-5-5": {"inputTokens": 40, "outputTokens": 29540,
                    "cacheReadInputTokens": 4174607, "cacheCreationInputTokens": 68576,
                    "costUSD": 1.9744894},
                "claude-haiku-5-5": {"inputTokens": 7, "outputTokens": 3,
                    "cacheReadInputTokens": 0, "cacheCreationInputTokens": 0,
                    "costUSD": 0.0001}}});
        let u = of_result(&next).unwrap();
        assert_eq!(u["input"], 47, "reason: a_models_use_left_out");
        assert_eq!(u["output"], 29543);
        assert_eq!(u["cache_read"], 4174607);
        assert_eq!(u["cache_write"], 68576, "reason: cache_write_left_out");
        assert_eq!(u["models"]["claude-haiku-5-5"]["output"], 3);
        // an older claude: the line's usage
        let old = json!({"type": "result", "usage": {"input_tokens": 5, "output_tokens": 6,
            "cache_read_input_tokens": 7, "cache_creation_input_tokens": 8}});
        let o = of_result(&old).unwrap();
        assert_eq!(
            (o["input"].clone(), o["cache_write"].clone()),
            (json!(5), json!(8)),
            "reason: older_usage_not_read"
        );
        assert_eq!(
            of_result(&json!({"type": "assistant", "usage": {"input_tokens": 1}})),
            None
        );
    }

    /// The account the turn ran on is kept with it as it was; a cost only for a key account,
    /// said as aibd's own; the page is not given the account's id.
    #[test]
    fn a_turn_says_its_account_and_a_keys_cost_only() {
        let line = json!({"type": "result", "model_usage_since_last_result": {
            "m": {"inputTokens": 1, "outputTokens": 2, "costUSD": 0.25}}});
        let key = json!({"id": "claude:k1", "label": "Key-Ez2APP", "method": "api_key",
            "key_last4": "9xyz"});
        let oauth = json!({"id": "claude:first", "label": "主帳號", "method": "oauth",
            "key_last4": null});
        let k = record_of(&line, 7, "s1", "2026-12-15T10:00:00Z", Some(key)).unwrap();
        assert_eq!(k["cost_usd"], 0.25, "reason: key_cost_missing");
        let o = record_of(&line, 9, "s1", "2026-12-15T10:01:00Z", Some(oauth)).unwrap();
        assert!(o.get("cost_usd").is_none(), "reason: oauth_cost_given");
        let dir = tempfile::tempdir().unwrap();
        append(&dir.path().join(FILE), &k).unwrap();
        append(&dir.path().join(FILE), &o).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.path().join(FILE))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o077, 0, "reason: others_may_read");
        }
        // a turn written for a line whose own write failed: its `n` went to the next line
        let lost = record_of(&line, 8, "s1", "2026-12-15T10:00:30Z", None).unwrap();
        append(&dir.path().join(FILE), &lost).unwrap();
        let at =
            |n: i64, line: &str| json!({"n": n, "payload": {"stream": "stdout", "line": line}});
        let result = r#"{"type":"result","subtype":"success"}"#;
        let mut items = vec![
            at(6, "x"),
            at(7, result),
            at(8, r#"{"type":"assistant"}"#),
            at(9, result),
        ];
        attach(dir.path(), &mut items);
        assert!(items[0].get("turn_usage").is_none());
        assert!(
            items[2].get("turn_usage").is_none(),
            "reason: turn_on_another_line"
        );
        let t = &items[1]["turn_usage"];
        assert_eq!(t["account"]["label"], "Key-Ez2APP");
        assert_eq!(t["account"]["key_last4"], "9xyz");
        assert!(t["account"].get("id").is_none(), "reason: account_id_given");
        assert_eq!(t["cost_said"], COST_SAID);
        assert_eq!(items[3]["turn_usage"]["account"]["method"], "oauth");
        assert!(items[3]["turn_usage"].get("cost_said").is_none());
        // only the records read
        let mut later = vec![at(9, result)];
        attach(dir.path(), &mut later);
        assert!(later[0].get("turn_usage").is_some());
        let mut none = vec![at(1, result), at(5, result)];
        attach(dir.path(), &mut none);
        assert!(none.iter().all(|i| i.get("turn_usage").is_none()));
    }

    /// The output read gives a turn's use to a page only, never to a seat's token; the
    /// segment writer passes each kept line's `n` on.
    #[test]
    fn the_turn_usage_is_not_given_to_a_seat_token() {
        let src = include_str!("sessions.rs");
        let at = src.find("pub async fn output(").unwrap();
        let body = &src[at..at + src[at..].find("\n}\n").unwrap()];
        let gate = body
            .find("let page = matches!(caller, Some(axum::Extension(crate::guard::Caller::Page(_))));")
            .expect("reason: seat_token_gets_turn_usage");
        let used = body
            .find("if page {\n                        crate::turn_usage::attach(&dir, &mut items);")
            .expect("reason: turn_usage_not_attached");
        assert!(gate < used);
        // b58db 12-15: the turn is written as the result line's record is, just before it,
        // never after the line is out (a page reading on from there would never see it)
        let out = include_str!("session_output.rs");
        let keep = &out[out.find("    fn keep(&self").unwrap()..];
        let keep = &keep[..keep.find("\n    }\n").unwrap()];
        assert!(
            keep.contains("w.append_then(") && keep.contains("t.write(n);"),
            "reason: turn_written_after_its_line"
        );
        assert!(
            out.contains("crate::turn_usage::pending(&dir, &self.session, without_eol(raw))"),
            "reason: turn_not_heard"
        );
    }
}
