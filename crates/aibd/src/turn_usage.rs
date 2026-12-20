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
//! - codex (9ad07 12-15; FACTS-codex-turn-usage-18992-1215): its `thread/tokenUsage/updated`
//!   says the thread's running `total` (on through a resume) and the last request's `last`
//!   (one request, not the turn). A turn is its last `total` less the last one before its
//!   `turn/started`; a notice of another turn is not counted (a resume first says the old
//!   turn's again). Cached input and reasoning are parts of input and output: given apart
//!   (`detail`), never added in. No cost (codex says none). Kept under aibd's own `result`
//!   line for the turn ([`crate::codex_wire::Shown`]).

use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

/// The file beside the segments.
pub const FILE: &str = "turn-usage.jsonl";
/// What the page says of a cost.
pub const COST_SAID: &str = "本機估算";

/// r41 🔮 (9ad07 12-16; b58db's 「AIB 算力」): the sign-in way of a turn run on AIB's own
/// compute. Reserved only: nothing writes it yet. It will come from the account aibd's AIB
/// compute relay adds when that relay exists (an account_relay row with this method, its
/// turns recorded as any account's are); until then `acct_add` takes only `oauth` / `api_key`
/// ([`crate::account_relay::asked_add`]) and no turn says it. The page shows it as AIB 算力.
pub const METHOD_AIB_COMPUTE: &str = "aib_compute";

/// Every word `turn_usage.account.method` may hold, the reserved one last.
pub const METHODS: [&str; 3] = ["oauth", "api_key", METHOD_AIB_COMPUTE];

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
    /// Written under aibd's own `result` line made for the turn (codex), not under the
    /// program's line it was heard on.
    shown: bool,
}

impl Pending {
    /// Whether the record goes under aibd's own `result` line made after the heard one.
    pub fn after_shown(&self) -> bool {
        self.shown
    }
}

/// codex's counts, in this order.
const CODEX_KEYS: [&str; 6] = [
    "totalTokens",
    "inputTokens",
    "outputTokens",
    "cachedInputTokens",
    "cacheWriteInputTokens",
    "reasoningOutputTokens",
];

fn codex_counts(v: &Value) -> [u64; 6] {
    CODEX_KEYS.map(|k| v.get(k).and_then(Value::as_u64).unwrap_or(0))
}

fn less(a: [u64; 6], b: [u64; 6]) -> [u64; 6] {
    let mut d = [0u64; 6];
    for (i, x) in d.iter_mut().enumerate() {
        *x = a[i].saturating_sub(b[i]);
    }
    d
}

/// One codex session's thread as heard: the last total before the running turn, that turn,
/// and its last total.
#[derive(Debug, Default, Clone)]
struct CodexRun {
    base: [u64; 6],
    turn: Option<String>,
    end: Option<[u64; 6]>,
}

fn codex_runs() -> &'static Mutex<HashMap<String, CodexRun>> {
    static R: OnceLock<Mutex<HashMap<String, CodexRun>>> = OnceLock::new();
    R.get_or_init(Default::default)
}

/// A stdout line of codex session `session`: the thread's totals are followed; at the running
/// turn's `turn/completed`, that turn's own use (`{input, output, total, detail, models}`),
/// `None` for any other line or a turn that used nothing. Only lines that name one of the three
/// are parsed.
pub fn codex_heard(session: &str, raw: &[u8]) -> Option<Value> {
    let named = |w: &[u8]| raw.windows(w.len()).any(|x| x == w);
    if raw.first() != Some(&b'{')
        || !(named(b"tokenUsage/updated") || named(b"turn/started") || named(b"turn/completed"))
    {
        return None;
    }
    let v = serde_json::from_slice::<Value>(raw).ok()?;
    let method = v.get("method").and_then(Value::as_str)?;
    if !matches!(
        method,
        "thread/tokenUsage/updated" | "turn/started" | "turn/completed"
    ) {
        return None;
    }
    let mut g = codex_runs().lock().unwrap_or_else(|e| e.into_inner());
    let run = g.entry(session.to_owned()).or_default();
    match method {
        "thread/tokenUsage/updated" => {
            let total = codex_counts(v.pointer("/params/tokenUsage/total")?);
            let id = v.pointer("/params/turnId").and_then(Value::as_str);
            match (run.turn.as_deref(), id) {
                (Some(t), Some(i)) if t == i => run.end = Some(total),
                // no turn running: what was used before the next one (a resume's first word)
                (None, _) => run.base = total,
                // another turn's while one runs: not this turn's
                _ => {}
            }
            None
        }
        "turn/started" => {
            run.turn = v
                .pointer("/params/turn/id")
                .and_then(Value::as_str)
                .map(str::to_owned);
            run.end = None;
            None
        }
        "turn/completed" => {
            let ran = run.turn.take();
            let id = v.pointer("/params/turn/id").and_then(Value::as_str);
            let end = run.end.take()?;
            if ran.as_deref() != id {
                return None;
            }
            let d = less(end, run.base);
            run.base = end;
            if d == [0; 6] {
                return None;
            }
            Some(json!({"input": d[1], "output": d[2], "total": d[0],
                "detail": {"cached_input": d[3], "cache_write_input": d[4],
                    "reasoning_output": d[5]},
                "models": {}, "from": "codex"}))
        }
        _ => None,
    }
}

/// A codex turn's record: its use, the account as it was; never a cost.
pub fn codex_record(used: Value, n: i64, seat: &str, at: &str, acct: Option<Value>) -> Value {
    let mut r = used;
    r["n"] = json!(n);
    r["seat"] = json!(seat);
    r["at"] = json!(at);
    r["account"] = acct.unwrap_or(Value::Null);
    r
}

/// A codex stdout line of `session` about to be kept in `dir`: at a turn's end, its record,
/// to go under aibd's own `result` line for it.
pub fn pending_codex(dir: &Path, session: &str, raw: &[u8]) -> Option<Pending> {
    let used = codex_heard(session, raw)?;
    let seat = crate::usage::board().seat_of(session)?;
    let acct = crate::account_relay::turn_account(&seat);
    let at = crate::sessions::now_rfc3339();
    Some(Pending {
        file: dir.join(FILE),
        rec: codex_record(used, 0, &seat, &at, acct),
        shown: true,
    })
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
        shown: false,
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

/// How many hours [`hourly`] gives, the newest last (b58db r42: 7 days).
pub const HOURS: i64 = 168;

/// One turn record `r` added to its hour (its sign-in way one of [`METHODS`], else `other`) in `hours` when its `at` reads and falls in the hours
/// from `lo_h` on (epoch hours). Tokens as the record has them (codex's cached input and
/// reasoning are already inside input and output, never added again); a cost only from a key
/// account's turn (`cost_usd` stays `null` for an hour that has none).
pub fn add_turn(hours: &mut std::collections::BTreeMap<i64, Value>, r: &Value, lo_h: i64) {
    let Some(h) = r["at"]
        .as_str()
        .and_then(crate::revive::unix_of)
        .map(|s| s.div_euclid(3600))
        .filter(|h| *h >= lo_h && *h > 0)
    else {
        return;
    };
    let e = hours.entry(h).or_insert_with(|| {
        json!({"h": h, "input": 0, "output": 0, "cache_read": 0, "cache_write": 0,
            "turns": 0, "cost_usd": null, "methods": {}})
    });
    for k in ["input", "output", "cache_read", "cache_write"] {
        let add = r[k].as_u64().unwrap_or(0);
        e[k] = json!(e[k].as_u64().unwrap_or(0).saturating_add(add));
    }
    e["turns"] = json!(e["turns"].as_u64().unwrap_or(0) + 1);
    if let Some(c) = r["cost_usd"].as_f64().filter(|c| c.is_finite()) {
        let sum = e["cost_usd"].as_f64().unwrap_or(0.0) + c;
        e["cost_usd"] = json!((sum * 10_000.0).round() / 10_000.0);
    }
    let way = r["account"]["method"]
        .as_str()
        .filter(|m| METHODS.contains(m))
        .unwrap_or("other");
    e["methods"][way] = json!(e["methods"][way].as_u64().unwrap_or(0) + 1);
}

/// The body of [`hourly`]: the hours that had a turn, oldest first; `from` the first of them.
pub fn hours_body(seat_id: &str, hours: std::collections::BTreeMap<i64, Value>) -> Value {
    let from = hours.keys().next().copied();
    json!({"seat_id": seat_id, "from": from, "hours": hours.into_values().collect::<Vec<_>>()})
}

#[derive(serde::Deserialize)]
pub struct HourlyQuery {
    by: Option<String>,
}

/// `GET /api/v1/seats/{id}/usage?by=hour` (b58db r42, Token 曲線): this aibd's seat's turns
/// summed by hour over the last [`HOURS`], read from each of its sessions' `turn-usage.jsonl`.
/// Read only, on request (no polling here). The built-in page in this pairing only, as a
/// session's turn usage (afb95 REVIEW-turnusage M1): never a seat's token, a user folder page,
/// a carried pairing or a preview.
pub async fn hourly(
    axum::extract::State(st): axum::extract::State<crate::api::AppState>,
    axum::extract::Path(seat_id): axum::extract::Path<String>,
    axum::extract::Query(q): axum::extract::Query<HourlyQuery>,
    caller: Option<axum::Extension<crate::guard::Caller>>,
) -> axum::response::Response {
    use crate::sessions::ApiError;
    use aib_core::ErrorCode;
    use axum::response::IntoResponse;
    let page_ok = match caller {
        Some(axum::Extension(crate::guard::Caller::Page(p))) => {
            crate::seat_input::page_reads_accounts(&p).await
        }
        _ => false,
    };
    if !page_ok {
        return ApiError::new(
            ErrorCode::PageWriteNotAllowed,
            "a seat's usage is read by the built-in page only",
        )
        .into_response();
    }
    if q.by.as_deref() != Some("hour") {
        return ApiError::new(ErrorCode::InvalidRequest, "by=hour is the one form").into_response();
    }
    let store = st.store.clone();
    let now_h = crate::revive::unix_of(&crate::sessions::now_rfc3339())
        .unwrap_or(0)
        .div_euclid(3600);
    let lo_h = now_h - HOURS + 1;
    let read = tokio::task::spawn_blocking(move || -> aib_store::Result<Option<Value>> {
        if store.seat(&seat_id)?.is_none() {
            return Ok(None);
        }
        let mut hours = std::collections::BTreeMap::new();
        for s in store.sessions_of_seat(&seat_id)? {
            // a session that ended before the window has no turn in it
            if s.ended_at
                .as_deref()
                .and_then(crate::revive::unix_of)
                .is_some_and(|e| e.div_euclid(3600) < lo_h)
            {
                continue;
            }
            let Some(dir) = crate::output_seg::session_dir(&store, &s.session_id) else {
                continue;
            };
            let Ok(text) = std::fs::read_to_string(dir.join(FILE)) else {
                continue;
            };
            for line in text.lines() {
                if let Ok(r) = serde_json::from_str::<Value>(line) {
                    add_turn(&mut hours, &r, lo_h);
                }
            }
        }
        Ok(Some(hours_body(&seat_id, hours)))
    })
    .await;
    match read {
        Ok(Ok(Some(v))) => axum::Json(v).into_response(),
        Ok(Ok(None)) => ApiError::new(ErrorCode::SeatNotFound, "no such seat").into_response(),
        _ => ApiError::new(ErrorCode::Internal, "usage not read").into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// r41 🔮: aib_compute is a word the page may read, not one any account can be added with
    /// today (no data path yet: nothing made up); oauth / api_key stay addable.
    #[test]
    fn aib_compute_is_reserved_and_no_account_is_added_with_it() {
        assert_eq!(METHODS.last(), Some(&"aib_compute"));
        let add = |method: &str| {
            let mut b = json!({"type": "acct_add", "provider": "claude", "label": "A",
                "method": method});
            crate::account_relay::asked_add(&mut b).is_some()
        };
        assert!(
            !add(METHOD_AIB_COMPUTE),
            "reason: aib_compute_account_added"
        );
        assert!(add("oauth"), "reason: oauth_not_addable");
    }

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

    /// codex (FACTS-codex-turn-usage-18992-1215, measured on codex 0.174.0 against a fake
    /// provider): a turn is its last total less the last one before it began; a turn that ran
    /// a tool (two requests) is not cut to its last request; a resume's first notice (the old
    /// turn's again) is not counted; another turn's notice is not; cached input and reasoning
    /// are given apart, never added in.
    #[test]
    fn a_codex_turn_is_its_last_total_less_the_one_before_it() {
        let used = |turn: &str, total: [u64; 6], last: [u64; 6]| {
            let b = |c: [u64; 6]| {
                let mut o = Map::new();
                for (k, x) in CODEX_KEYS.iter().zip(c) {
                    o.insert((*k).into(), json!(x));
                }
                Value::Object(o)
            };
            json!({"method": "thread/tokenUsage/updated", "params": {"threadId": "th",
                "turnId": turn, "tokenUsage": {"total": b(total), "last": b(last),
                "modelContextWindow": 258_400}}})
            .to_string()
        };
        let started =
            |t: &str| json!({"method": "turn/started", "params": {"turn": {"id": t}}}).to_string();
        let done = |t: &str| {
            json!({"method": "turn/completed", "params": {"turn": {"id": t, "status": "completed"}}})
                .to_string()
        };
        let hear = |s: &str, l: &str| codex_heard(s, l.as_bytes());
        let k = |n: u64| [1010 * n, 1000 * n, 10 * n, 100 * n, 0, 3 * n];
        // two turns of one request each: the second is its own, not the thread's
        let s = "s_codex_t1";
        assert_eq!(hear(s, &started("a1")), None);
        assert_eq!(hear(s, &used("a1", k(1), k(1))), None);
        let one = hear(s, &done("a1")).expect("reason: turn_not_said");
        assert_eq!(one["total"], 1010);
        assert_eq!(one["input"], 1000, "reason: cached_added");
        assert_eq!(one["output"], 10, "reason: reasoning_added");
        assert_eq!(one["detail"]["cached_input"], 100);
        assert_eq!(one["detail"]["reasoning_output"], 3);
        hear(s, &started("a2"));
        hear(s, &used("a2", k(3), k(2)));
        assert_eq!(
            hear(s, &done("a2")).unwrap()["total"],
            2020,
            "reason: total_used_as_turn"
        );
        // a turn that ran a tool: two requests, the turn is both
        let s = "s_codex_t2";
        hear(s, &started("b1"));
        hear(
            s,
            &used(
                "b1",
                [1017, 1000, 10, 100, 0, 3],
                [1017, 1000, 10, 100, 0, 3],
            ),
        );
        hear(
            s,
            &used(
                "b1",
                [3044, 3000, 30, 300, 0, 9],
                [2027, 2000, 20, 200, 0, 6],
            ),
        );
        assert_eq!(
            hear(s, &done("b1")).unwrap()["total"],
            3044,
            "reason: tool_turn_undercounted"
        );
        // a resumed thread: its first notice is the old turn's again, then the new turn's
        let s = "s_codex_t3";
        assert_eq!(
            hear(
                s,
                &used(
                    "b1",
                    [3044, 3000, 30, 300, 0, 9],
                    [2027, 2000, 20, 200, 0, 6]
                )
            ),
            None
        );
        hear(s, &started("c1"));
        hear(
            s,
            &used(
                "c1",
                [6081, 6000, 60, 600, 0, 18],
                [3037, 3000, 30, 300, 0, 9],
            ),
        );
        let c = hear(s, &done("c1")).unwrap();
        assert_eq!(c["total"], 3037, "reason: resume_replay_counted");
        // another turn's notice while one runs is not this turn's
        let s = "s_codex_t4";
        hear(s, &started("d1"));
        hear(s, &used("d1", k(1), k(1)));
        hear(s, &used("zz", k(9), k(9)));
        assert_eq!(
            hear(s, &done("d1")).unwrap()["total"],
            1010,
            "reason: other_turn_counted"
        );
        // a turn with no notice says nothing; nor does a line that names none of the three
        hear(s, &started("d2"));
        assert_eq!(hear(s, &done("d2")), None);
        assert_eq!(hear(s, r#"{"method":"item/completed"}"#), None);
        // the record: the account as it was, never a cost, aibd's result line its place
        let key =
            json!({"id": "codex:k1", "label": "Key-X", "method": "api_key", "key_last4": "1234"});
        let r = codex_record(one, 5, "seat_c", "2026-12-15T12:00:00Z", Some(key));
        assert_eq!(r["account"]["label"], "Key-X");
        assert!(r.get("cost_usd").is_none(), "reason: codex_cost_given");
        let out = include_str!("session_output.rs");
        assert!(
            out.contains("crate::turn_usage::pending_codex(&dir, &self.session, without_eol(raw))"),
            "reason: codex_turn_not_heard"
        );
        assert!(
            out.contains("let t = shown_turn.as_ref().filter(|_| result);"),
            "reason: codex_turn_not_under_its_result"
        );
    }

    /// b58db r42 (Token 曲線): a seat's turns summed by hour; only the last 168 hours; a cost
    /// only where a key account's turn had one (else `null`, not 0); sign-in ways counted apart.
    #[test]
    fn a_seats_turns_are_summed_by_hour_over_the_last_168_hours() {
        let h0 = 493_000_i64; // an epoch hour
        let at = |h: i64, s: i64| crate::install::rfc3339(u64::try_from(h * 3600 + s).unwrap());
        let turn = |h: i64, s: i64, i: u64, way: &str| {
            json!({"at": at(h, s), "input": i, "output": 10, "cache_read": 100,
                "cache_write": 5, "account": {"method": way}})
        };
        let lo = h0 - HOURS + 1;
        let mut hours = std::collections::BTreeMap::new();
        let mut key = turn(h0, 60, 7, "api_key");
        key["cost_usd"] = json!(0.25);
        for r in [
            turn(h0, 10, 3, "oauth"),
            key,
            turn(h0 - 2, 0, 1, "aib_compute"),
            turn(h0 - 2, 5, 1, "weird"),
            turn(lo, 0, 9, "oauth"),
            turn(lo - 1, 3599, 50, "oauth"),
            json!({"at": "not a time", "input": 1}),
            json!({"input": 1}),
        ] {
            add_turn(&mut hours, &r, lo);
        }
        let v = hours_body("seat_a", hours);
        assert_eq!(v["seat_id"], "seat_a");
        assert_eq!(v["from"], lo, "reason: from_wrong {v}");
        let rows = v["hours"].as_array().unwrap();
        assert_eq!(rows.len(), 3, "reason: window_or_bad_at_kept {v}");
        let now = &rows[2];
        assert_eq!(now["h"], h0);
        assert_eq!(now["turns"], 2, "reason: turns_not_counted {now}");
        assert_eq!(now["input"], 10, "reason: tokens_not_summed {now}");
        assert_eq!(now["cache_read"], 200, "reason: tokens_not_summed {now}");
        assert_eq!(now["cost_usd"], 0.25, "reason: cost_lost {now}");
        assert_eq!(now["methods"], json!({"oauth": 1, "api_key": 1}));
        let two = &rows[1];
        assert_eq!(
            two["cost_usd"],
            Value::Null,
            "reason: no_cost_said_as_zero {two}"
        );
        assert_eq!(
            two["methods"],
            json!({"aib_compute": 1, "other": 1}),
            "reason: unknown_way_counted_as_known {two}"
        );
        assert_eq!(rows[0]["input"], 9, "reason: window_edge_lost {v}");
        let none = hours_body("seat_b", std::collections::BTreeMap::new());
        assert_eq!(
            none,
            json!({"seat_id": "seat_b", "from": null, "hours": []})
        );
    }

    /// afb95 REVIEW-turnusage M1 again: the hourly read is the built-in page's only (never a
    /// seat's token, a user folder page, a carried pairing or a preview); the page sees the
    /// capability.
    #[test]
    fn the_hourly_usage_is_the_built_in_pages_only() {
        let src = include_str!("turn_usage.rs");
        let at = src.find("pub async fn hourly(").unwrap();
        let body = &src[at..at + src[at..].find("\n}\n").unwrap()];
        let gate = body
            .find(concat!(
                "Some(axum::Extension(crate::guard::Caller::Page(p))) => {\n",
                "            crate::seat_input::page_reads_accounts(&p).await\n        }\n        _ => false,"
            ))
            .expect("reason: other_caller_gets_hourly");
        let refused = body
            .find(concat!(
                "    if !page_ok",
                " {\n        return ApiError::new("
            ))
            .expect("reason: other_caller_gets_hourly");
        let read = body.find("spawn_blocking").unwrap();
        assert!(gate < refused && refused < read, "reason: read_before_gate");
        let guard = include_str!("guard.rs");
        let seat_ok = &guard[guard.find("let ok = (path == SEATS").unwrap()..];
        let seat_ok = &seat_ok[..seat_ok.find("if !ok {").unwrap()];
        assert!(
            !seat_ok.contains("SEAT_USAGE"),
            "reason: seat_token_gets_hourly"
        );
        assert!(
            include_str!("workspace.rs").contains("\"seat_usage_hourly\": true,"),
            "reason: capability_not_said"
        );
    }

    /// The output read gives a turn's use to a page only, never to a seat's token; the
    /// segment writer passes each kept line's `n` on.
    #[test]
    fn the_turn_usage_is_not_given_to_a_seat_token() {
        let src = include_str!("sessions.rs");
        let at = src.find("pub async fn output(").unwrap();
        let body = &src[at..at + src[at..].find("\n}\n").unwrap()];
        // afb95 REVIEW-turnusage M1: the built-in page in this pairing only, by the one test
        let gate = body
            .find(concat!(
                "Some(axum::Extension(crate::guard::Caller::Page(p))) => {\n",
                "            crate::seat_input::page_reads_accounts(&p).await\n        }\n        _ => false,"
            ))
            .expect("reason: seat_token_gets_turn_usage");
        let input = include_str!("seat_input.rs");
        let one = &input[input
            .find("pub async fn page_reads_accounts(")
            .expect("reason: other_page_gets_turn_usage")..];
        assert!(
            one[..one.find("\n}\n").unwrap()].contains(concat!(
                "    !page.preview && !page.carried && !held_as_user_page(",
                "page).await"
            )),
            "reason: other_page_gets_turn_usage"
        );
        let used = body
            .find("if page {\n                        crate::turn_usage::attach(&dir, &mut items);")
            .expect("reason: turn_usage_not_attached");
        assert!(gate < used);
        // b58db 12-15: the turn is written as the result line's record is, just before it,
        // never after the line is out (a page reading on from there would never see it)
        let out = include_str!("session_output.rs");
        // (rustfmt puts `&self` on its own line once the arguments are long: 001c4 r40t4)
        let keep = &out[out.find("    fn keep(").expect("reason: keep_moved")..];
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
