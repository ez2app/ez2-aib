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
    /// latest logged-in seat start; `at` is when that name's id was first listed as it is. A name
    /// the latest list does not have is not here. Shown only (afb95 H1): nothing but the version
    /// body reads it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub cli_list: BTreeMap<String, Said>,
    /// The account (aibd's code for it, never a path) whose seat gave [`Brand::cli_list`]: the
    /// version body shows the list only while that is the account a new seat takes (afb95 H2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cli_list_by: Option<String>,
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

/// A name a CLI's list gives (afb95 H3): 1 to 32 of `a-z 0-9 . _ - [ ]`.
fn alias_shape(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-[]".contains(&b))
}

/// An id a claude list gives (afb95 H3): `claude-` then 1 to 60 of `a-z 0-9 . -`.
fn claude_id_shape(s: &str) -> bool {
    s.strip_prefix("claude-").is_some_and(|r| {
        (1..=60).contains(&r.len())
            && r.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b".-".contains(&b))
    })
}

/// A row of `brand`'s CLI list that may be kept: its name an alias, its id a plain model name
/// (claude's: [`claude_id_shape`]).
fn list_row_ok(brand: &str, name: &str, id: &str) -> bool {
    alias_shape(name) && plain(id) && (brand != "claude" || claude_id_shape(id))
}

/// An account as aibd names one (`claude:first`, never a path): 1 to 64 of `a-z A-Z 0-9 : _ -`.
fn account_shape(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b":_-".contains(&b))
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

    /// `brand`'s CLI, in a logged-in seat of account `by`, listed `rows` (name → id) at `at`:
    /// the names it lists now, each with its id; one it no longer lists is dropped (unknown
    /// again), one whose id is unchanged keeps its time; another account's list starts afresh.
    /// `default` (that is [`Brand::default_said`]), a row of another shape (afb95 H3: left out,
    /// never cut) and past [`MAX_OPENED`] are left out. Whether anything changed.
    pub fn learn_list(
        &mut self,
        brand: &str,
        by: Option<&str>,
        rows: &[(String, String)],
        at: &str,
    ) -> bool {
        if !aib_seatopen::AIB2_BRANDS.contains(&brand) {
            return false;
        }
        let by = by.filter(|a| account_shape(a)).map(str::to_owned);
        let b = self.brands.entry(brand.to_owned()).or_default();
        let same_account = b.cli_list_by == by;
        let mut now: BTreeMap<String, Said> = BTreeMap::new();
        for (name, id) in rows {
            if name == LIST_DEFAULT || !list_row_ok(brand, name, id) || now.len() >= MAX_OPENED {
                continue;
            }
            let kept = b
                .cli_list
                .get(name)
                .filter(|s| same_account && s.id == *id)
                .cloned();
            now.insert(
                name.clone(),
                kept.unwrap_or_else(|| Said {
                    id: id.clone(),
                    at: at.to_owned(),
                }),
            );
        }
        if now == b.cli_list && same_account {
            return false;
        }
        b.cli_list = now;
        b.cli_list_by = by;
        true
    }

    /// `brand`'s CLI answered with no login, a failed one, or an error (afb95 H4): its list is
    /// not believed, and every row it gave is unknown again. Whether anything changed.
    pub fn forget_list(&mut self, brand: &str) -> bool {
        let Some(b) = self.brands.get_mut(brand) else {
            return false;
        };
        let had = !b.cli_list.is_empty() || b.cli_list_by.is_some();
        b.cli_list.clear();
        b.cli_list_by = None;
        had
    }

    /// The lists of an account other than the one a new seat of the brand takes now
    /// (`now_for(brand)`) are not shown (afb95 H2): left out of this copy, the file untouched.
    /// Each brand whose list is left out, and why ([`WHY_NO_ACCOUNT`] when either side names
    /// no account, else [`WHY_ACCOUNT_DIFFERS`]; 9ad07 12-18: never silent).
    pub fn only_account(
        &mut self,
        now_for: impl Fn(&str) -> Option<String>,
    ) -> Vec<(String, &'static str)> {
        let mut hidden = Vec::new();
        for (brand, b) in &mut self.brands {
            let now = now_for(brand.as_str());
            if !b.cli_list.is_empty() && b.cli_list_by != now {
                b.cli_list.clear();
                let why = if now.is_none() || b.cli_list_by.is_none() {
                    WHY_NO_ACCOUNT
                } else {
                    WHY_ACCOUNT_DIFFERS
                };
                hidden.push((brand.clone(), why));
            }
        }
        hidden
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
                cli_list: b
                    .cli_list
                    .into_iter()
                    .filter(|(n, s)| list_row_ok(&brand, n, &s.id) && time_shape(&s.at))
                    .take(MAX_OPENED)
                    .collect(),
                cli_list_by: b.cli_list_by.filter(|a| account_shape(a)),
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

/// The journal's event when a brand's list is not believed, a row of it is left out, or the
/// version body hides it, with why (9ad07 12-18: never guessed, never silent).
pub const LIST_UNKNOWN: &str = "model.list.unknown";

/// What `brand`'s CLI itself listed (claude's `initialize` `models`, each `value` →
/// `resolvedModel`) in a seat of account `by`: kept by [`Seen::learn_list`] when the seat is
/// logged in (`login` Ok), else every row unknown again ([`Seen::forget_list`]) and the journal
/// says why ([`LIST_UNKNOWN`]) (r46, 9ad07 12-18; afb95 H4), with `keys`, the names of the
/// answer's account fields present ([`crate::seat_skills::account_keys`]).
pub fn list_from(
    brand: &str,
    by: Option<&str>,
    login: Result<(), &'static str>,
    rows: &[(String, String)],
    keys: &[&'static str],
) {
    let Some((store, path)) = HOME.get() else {
        return;
    };
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let mut seen = load(path);
    let changed = match login {
        Ok(()) => seen.learn_list(brand, by, rows, &crate::sessions::now_rfc3339()),
        Err(_) => seen.forget_list(brand),
    };
    for line in list_lines(brand, login, rows, changed, keys) {
        journal_unknown(store, line);
    }
    if changed && save(path, &seen).is_err() {
        tracing::warn!("model_seen: the models the CLI listed are not written");
    }
}

fn journal_unknown(store: &aib_store::Store, payload: Value) {
    let Ok(id) = crate::sessions::new_id("ev_") else {
        return;
    };
    let ev = aib_store::NewEvent {
        event_id: id.clone(),
        aggregate_type: "models".into(),
        aggregate_id: id,
        sequence: 1,
        event_type: LIST_UNKNOWN.into(),
        correlation_id: None,
        occurred_at: crate::sessions::now_rfc3339(),
        payload,
    };
    if store.append(vec![ev]).is_err() {
        tracing::warn!("model_seen: the list gone unknown is not journalled");
    }
}

/// Adds to every provider row of a version body a row for each model a seat of the brand is set
/// to (`set_to`: its recorded model, [`crate::model_list::used_lately`]) that the body does not
/// list yet, when the brand's CLI itself listed that id as its own row (name = resolved id; r45
/// pv8, 9ad07 12-18: the model a seat runs always shows its version and can be marked as in
/// use). Source [`SEEN_CLI_LIST`]; never a family guess; the CLI's other ids stay out (r46); a
/// list of another account is not in `seen` here ([`Seen::only_account`]).
pub fn add_set_rows(v: &mut Value, seen: &Seen, set_to: &BTreeMap<String, Vec<String>>) {
    let Some(rows) = v["capabilities"]["providers"].as_array_mut() else {
        return;
    };
    for r in rows.iter_mut() {
        let Some(brand) = r["id"].as_str().map(str::to_owned) else {
            continue;
        };
        let (Some(b), Some(ids)) = (seen.brands.get(&brand), set_to.get(&brand)) else {
            continue;
        };
        let Some(models) = r["models"].as_array_mut() else {
            continue;
        };
        for id in ids {
            let listed = models.iter().any(|m| m["id"] == id.as_str());
            let Some(s) = b.cli_list.get(id).filter(|s| s.id == *id && !listed) else {
                continue;
            };
            models.push(json!({"id": id, "label": id, "source": SEEN_CLI_LIST,
                "seen_id": s.id, "seen_at": s.at, "seen_source": SEEN_CLI_LIST, "used": true}));
        }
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

/// A list's account is not the one a new seat takes now (the why of a [`LIST_UNKNOWN`] line).
pub const WHY_ACCOUNT_DIFFERS: &str = "account_differs";
/// A list's seat, or a new seat now, names no account.
pub const WHY_NO_ACCOUNT: &str = "no_account_recorded";
/// A row's id is not of its brand's shape ([`list_row_ok`]); only its alias is said.
pub const WHY_ID_SHAPE: &str = "id_shape";
/// Most rows left out for their shape journalled from one list.
pub const MAX_DROPPED_JOURNAL: usize = 4;

/// The names of `rows` left out for their shape (afb95 H3), at most [`MAX_DROPPED_JOURNAL`]: a
/// name that is not an alias is said as "" (an id, or anything odd, is never journalled).
fn shape_dropped(brand: &str, rows: &[(String, String)]) -> Vec<String> {
    rows.iter()
        .filter(|(n, id)| n != LIST_DEFAULT && !list_row_ok(brand, n, id))
        .map(|(n, _)| {
            if alias_shape(n) {
                n.clone()
            } else {
                String::new()
            }
        })
        .take(MAX_DROPPED_JOURNAL)
        .collect()
}

/// Why a row of the CLI's answer is journalled when aibd's reading of the answer left it out
/// (`seat_skills::models_of`: its value or resolved model of another shape, or past the most
/// rows kept; 9ad07 pv8, FACTS-pv8-real-model-list r3 (d)1).
pub const WHY_ROW_SHAPE: &str = "row_shape";

/// One journal line for each row of `names` (as `seat_skills::models_left_out` gives them) the
/// answer's reading left out, at most [`MAX_DROPPED_JOURNAL`]: an alias name, else "".
fn left_out_lines(brand: &str, names: &[String]) -> Vec<Value> {
    names[..names.len().min(MAX_DROPPED_JOURNAL)]
        .iter()
        .map(|n| {
            let alias = if alias_shape(n) { n.as_str() } else { "" };
            json!({"provider": brand, "why": WHY_ROW_SHAPE, "alias": alias})
        })
        .collect()
}

/// Journals the rows of `brand`'s answer its reading left out ([`left_out_lines`]).
pub fn rows_left_out(brand: &str, names: &[String]) {
    let Some((store, _)) = HOME.get() else {
        return;
    };
    for line in left_out_lines(brand, names) {
        journal_unknown(store, line);
    }
}

/// What one start's answer journals (9ad07 12-18: never silent): a list not believed (`why`,
/// and whether one was there), or each row left out for its shape. A list refused for
/// `no_token_source` also says which account fields were there (`keys`: names of a fixed list
/// only, never a value; afb95 REVIEW-H4-login-shape-pv8 C3, 9ad07 12-18: one preview try
/// tells the real shape).
fn list_lines(
    brand: &str,
    login: Result<(), &'static str>,
    rows: &[(String, String)],
    had: bool,
    keys: &[&'static str],
) -> Vec<Value> {
    match login {
        Err(why) => {
            let mut line = json!({"provider": brand, "why": why, "had_list": had});
            if why == "no_token_source" {
                line["account_keys"] = json!(keys);
            }
            vec![line]
        }
        Ok(()) => shape_dropped(brand, rows)
            .into_iter()
            .map(|alias| json!({"provider": brand, "why": WHY_ID_SHAPE, "alias": alias}))
            .collect(),
    }
}

/// The lists the version body hid, and why, as last journalled.
static HIDDEN_SAID: Mutex<BTreeMap<String, &'static str>> = Mutex::new(BTreeMap::new());

/// Of `hidden`, those not journalled already for the same why (a list shown again is said
/// again when it is hidden again).
fn hidden_fresh(
    said: &mut BTreeMap<String, &'static str>,
    hidden: &[(String, &'static str)],
) -> Vec<(String, &'static str)> {
    said.retain(|b, _| hidden.iter().any(|(h, _)| h == b));
    hidden
        .iter()
        .filter(|(b, why)| said.insert(b.clone(), *why) != Some(*why))
        .cloned()
        .collect()
}

/// The version body hid these lists ([`Seen::only_account`]): each journalled once a reason.
pub fn journal_hidden(hidden: &[(String, &'static str)]) {
    let Some((store, _)) = HOME.get() else {
        return;
    };
    let fresh = hidden_fresh(
        &mut HIDDEN_SAID.lock().unwrap_or_else(|e| e.into_inner()),
        hidden,
    );
    for (brand, why) in fresh {
        journal_unknown(store, json!({"provider": brand, "why": why}));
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
pub fn seen_row_of<'a>(b: &'a Brand, name: &str) -> Option<(&'a Said, &'static str)> {
    let said = b.opened_as.get(name).map(|s| (s, SEEN_SAID));
    let listed = b.cli_list.get(name).map(|s| (s, SEEN_CLI_LIST));
    match (said, listed) {
        (Some(x), Some(y)) => Some(if y.0.at > x.0.at { y } else { x }),
        (x, y) => x.or(y),
    }
}

/// Adds to every provider row of a version body what `seen` has for it: `seen_id` (and
/// `seen_at`, `seen_source`) on a model row whose id is a name a seat was opened as or the
/// brand's CLI listed ([`seen_row_of`]); and, for a brand whose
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
                if let Some((s, from)) = seen_row_of(b, &id) {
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
        let me = Some("claude:first");
        let mut s = Seen::default();
        assert!(
            !s.learn_list("gemini", me, &first, &t(1)),
            "reason: other_brand_kept"
        );
        // a seat opened as opus said an older id before the list was ever given
        assert!(s.learn("claude", Some("opus"), "claude-opus-5", &t(0)));
        assert!(s.learn_list("claude", me, &first, &t(1)));
        let names: Vec<&str> = s.brands["claude"]
            .cli_list
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            names,
            ["fable", "haiku", "opus", "sonnet"],
            "reason: listed_names"
        );
        assert!(
            !s.learn_list("claude", me, &first, &t(2)),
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
        assert!(s.learn_list("claude", me, &second, &t(3)));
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
            back.brands["claude"].cli_list, s.brands["claude"].cli_list,
            "reason: listed_not_read_back"
        );
        assert_eq!(back.brands["claude"].cli_list_by.as_deref(), me);
    }

    /// afb95 H2–H4: a list is its account's (another account's starts afresh, and is shown only
    /// while it is the account a new seat takes); a row of another shape is left out, never
    /// cut; an answer with no login makes every row unknown again.
    #[test]
    fn every_list_left_unshown_says_why() {
        let rows = |r: &[(&str, &str)]| -> Vec<(String, String)> {
            r.iter()
                .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
                .collect()
        };
        let mut s = Seen::default();
        assert!(s.learn_list(
            "claude",
            Some("claude:first"),
            &rows(&[("fable", "claude-fable-5-2")]),
            "2026-12-18T01:00:00Z"
        ));
        // hidden: why it is, per side
        let hid = |s: &Seen, now: Option<&str>| {
            let now = now.map(str::to_owned);
            s.clone().only_account(move |_| now.clone())
        };
        assert_eq!(
            hid(&s, Some("claude:ab12")),
            [("claude".to_owned(), WHY_ACCOUNT_DIFFERS)],
            "reason: differs_not_said"
        );
        assert_eq!(
            hid(&s, None),
            [("claude".to_owned(), WHY_NO_ACCOUNT)],
            "reason: none_now_not_said"
        );
        assert!(
            hid(&s, Some("claude:first")).is_empty(),
            "reason: shown_said_hidden"
        );
        let mut none_then = Seen::default();
        none_then.learn_list(
            "claude",
            None,
            &rows(&[("fable", "claude-fable-5-2")]),
            "2026-12-18T01:00:00Z",
        );
        assert_eq!(
            hid(&none_then, Some("claude:first")),
            [("claude".to_owned(), WHY_NO_ACCOUNT)],
            "reason: none_then_not_said"
        );
        // journalled once a reason; again when the reason changes or after it showed
        let mut said = BTreeMap::new();
        let differs = [("claude".to_owned(), WHY_ACCOUNT_DIFFERS)];
        let no_acct = [("claude".to_owned(), WHY_NO_ACCOUNT)];
        assert_eq!(
            hidden_fresh(&mut said, &differs),
            differs,
            "reason: first_not_said"
        );
        assert!(
            hidden_fresh(&mut said, &differs).is_empty(),
            "reason: said_each_read"
        );
        assert_eq!(
            hidden_fresh(&mut said, &no_acct),
            no_acct,
            "reason: new_why_not_said"
        );
        assert!(hidden_fresh(&mut said, &[]).is_empty());
        assert_eq!(
            hidden_fresh(&mut said, &no_acct),
            no_acct,
            "reason: hidden_again_not_said"
        );
        // a list not believed: always a line, with whether one was there
        let lines = list_lines("claude", Err("not_logged_in"), &[], false, &[]);
        assert_eq!(
            lines,
            [json!({"provider": "claude", "why": "not_logged_in", "had_list": false})],
            "reason: not_believed_silent"
        );
        // rows left out for their shape: the alias only, never the id; `default` and good rows not
        let odd = rows(&[
            ("fable", "claude-fable-5-2"),
            ("opus[1m]", "claude-opus-5-5[1m]"),
            ("o p", "claude-x y"),
            ("default", "Default (recommended)"),
        ]);
        let lines = list_lines("claude", Ok(()), &odd, true, &[]);
        assert_eq!(
            lines,
            [
                json!({"provider": "claude", "why": WHY_ID_SHAPE, "alias": "opus[1m]"}),
                json!({"provider": "claude", "why": WHY_ID_SHAPE, "alias": ""}),
            ],
            "reason: dropped_row_not_said"
        );
        assert!(
            !serde_json::to_string(&lines)
                .unwrap()
                .contains("claude-opus-5-5[1m]"),
            "reason: id_journalled"
        );
        let many: Vec<(String, String)> = (0..10)
            .map(|i| (format!("a{i}"), format!("gpt-{i}")))
            .collect();
        assert_eq!(
            list_lines("claude", Ok(()), &many, true, &[]).len(),
            MAX_DROPPED_JOURNAL,
            "reason: dropped_not_capped"
        );
    }

    #[test]
    fn a_list_is_its_accounts_of_its_shape_and_only_from_a_login() {
        let t = |h: u8| format!("2026-12-18T{h:02}:00:00Z");
        let rows = |r: &[(&str, &str)]| -> Vec<(String, String)> {
            r.iter()
                .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
                .collect()
        };
        let long_id = format!("claude-{}", "a".repeat(61));
        let long_name = "a".repeat(33);
        let mut s = Seen::default();
        assert!(s.learn_list(
            "claude",
            Some("claude:first"),
            &rows(&[
                ("fable", "claude-fable-5-2"),
                ("opus", "gpt-6"),
                ("sonnet", long_id.as_str()),
                (long_name.as_str(), "claude-sonnet-5-5"),
                ("opus[1m]", "claude-opus-5-5"),
            ]),
            &t(1)
        ));
        let names: Vec<&str> = s.brands["claude"]
            .cli_list
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(names, ["fable", "opus[1m]"], "reason: odd_row_kept");
        // another account's list, the same rows: starts afresh (its own time)
        assert!(
            s.learn_list(
                "claude",
                Some("claude:ab12"),
                &rows(&[("fable", "claude-fable-5-2")]),
                &t(2)
            ),
            "reason: other_account_list_not_taken"
        );
        assert_eq!(
            s.brands["claude"].cli_list["fable"].at,
            t(2),
            "reason: other_accounts_time_kept"
        );
        assert_eq!(
            s.brands["claude"].cli_list_by.as_deref(),
            Some("claude:ab12")
        );
        // shown only while that is the account a new seat takes
        let mut shown = s.clone();
        shown.only_account(|_| Some("claude:first".to_owned()));
        assert!(
            shown.brands["claude"].cli_list.is_empty(),
            "reason: other_accounts_list_shown"
        );
        let mut shown = s.clone();
        shown.only_account(|_| Some("claude:ab12".to_owned()));
        assert_eq!(
            shown.brands["claude"].cli_list.len(),
            1,
            "reason: own_accounts_list_hidden"
        );
        // an answer with no login: every row unknown again
        assert!(s.forget_list("claude"), "reason: logged_out_list_kept");
        assert!(s.brands["claude"].cli_list.is_empty());
        assert!(!s.forget_list("claude"));
        let answer = |token: Option<&str>, sub: &str| {
            json!({"type": "control_response", "response": {"subtype": sub, "request_id": "x",
                "response": {"account": {"tokenSource": token}}}})
        };
        assert_eq!(
            crate::seat_skills::login_of(&answer(Some("oauth"), "success")),
            Ok(()),
            "reason: login_not_taken"
        );
        for (v, why) in [
            (answer(Some("none"), "success"), "not_logged_in"),
            (answer(Some(""), "success"), "no_token_source"),
            (answer(None, "success"), "no_token_source"),
            (answer(Some("oauth"), "error"), "error_answer"),
        ] {
            assert_eq!(
                crate::seat_skills::login_of(&v),
                Err(why),
                "reason: logged_out_taken {why}"
            );
        }
    }

    /// 9ad07 pv8 (FACTS-pv8-real-model-list r3 (d)1): a row of the answer that aibd's reading
    /// leaves out (a resolved model of another shape, an odd value, or past the most kept) is
    /// journalled by its alias name, or "" for anything else; at most four; a kept row never.
    #[test]
    fn a_row_the_answer_reading_leaves_out_is_said_by_its_name_only() {
        let mut rows = vec![
            json!({"value": "opus", "resolvedModel": "claude-opus-5-5"}),
            json!({"value": "fable", "resolvedModel": "claude-fable-5-2[1m]"}),
            json!({"value": "Odd Value!", "resolvedModel": "claude-x"}),
            json!({"value": 7, "resolvedModel": "claude-y"}),
        ];
        for i in 0..20 {
            rows.push(json!({"value": format!("m{i}"), "resolvedModel": format!("claude-m{i}")}));
        }
        let v = json!({"type": "control_response", "response": {"subtype": "success",
            "request_id": "x", "response": {"models": rows}}});
        let kept = crate::seat_skills::models_of(&v);
        assert_eq!(kept.len(), 20);
        let out = crate::seat_skills::models_left_out(&v);
        assert_eq!(
            out,
            ["fable", "Odd Value!", "", "m19"],
            "reason: left_out_not_named"
        );
        assert_eq!(kept.len() + out.len(), 24, "reason: left_out_not_named");
        let lines = left_out_lines("claude", &out);
        assert_eq!(
            lines,
            [
                json!({"provider": "claude", "why": WHY_ROW_SHAPE, "alias": "fable"}),
                json!({"provider": "claude", "why": WHY_ROW_SHAPE, "alias": ""}),
                json!({"provider": "claude", "why": WHY_ROW_SHAPE, "alias": ""}),
                json!({"provider": "claude", "why": WHY_ROW_SHAPE, "alias": "m19"}),
            ],
            "reason: left_out_not_said"
        );
        let many: Vec<String> = (0..9).map(|i| format!("x{i}")).collect();
        assert_eq!(
            left_out_lines("claude", &many).len(),
            MAX_DROPPED_JOURNAL,
            "reason: left_out_not_capped"
        );
        let ok = json!({"type": "control_response", "response": {"subtype": "success",
            "request_id": "x", "response": {"models": [
                {"value": "opus", "resolvedModel": "claude-opus-5-5"}]}}});
        assert!(
            crate::seat_skills::models_left_out(&ok).is_empty(),
            "reason: kept_row_said"
        );
        // each answer read is said so (heard)
        let src = include_str!("seat_skills.rs").replace("\r\n", "\n");
        assert!(
            src.contains(concat!(
                "    crate::model_seen::rows_left_out",
                "(\"claude\", &models_left_out(&v));\n"
            )),
            "reason: left_out_not_said"
        );
    }

    /// afb95 REVIEW-H4-login-shape-pv8 C3 (9ad07 12-18): a list refused for no_token_source
    /// says which account fields of a fixed list were there, names only: never a value, never a
    /// name off the list; another why says none.
    #[test]
    fn a_refused_login_says_which_listed_account_fields_were_there() {
        let v = json!({"type": "control_response", "response": {"subtype": "success",
            "request_id": "x", "response": {"account": {"tokenSource": "",
            "email": "zz@example.invalid", "subscriptionType": "zz-sub", "zzOddKey": "zz-v"}}}});
        let login = crate::seat_skills::login_of(&v);
        assert_eq!(login, Err("no_token_source"));
        let keys = crate::seat_skills::account_keys(&v);
        let lines = list_lines("claude", login, &[], false, &keys);
        assert_eq!(
            lines[0]["account_keys"],
            json!(["tokenSource", "subscriptionType", "email"]),
            "reason: keys_not_said"
        );
        let said = json!(lines).to_string();
        assert!(
            !said.contains("zz"),
            "reason: odd_key_or_value_journalled {said}"
        );
        let out = json!({"type": "control_response", "response": {"subtype": "success",
            "request_id": "x", "response": {"account": {"tokenSource": "none",
            "apiProvider": "firstParty"}}}});
        let keys = crate::seat_skills::account_keys(&out);
        let lines = list_lines(
            "claude",
            crate::seat_skills::login_of(&out),
            &[],
            false,
            &keys,
        );
        assert!(
            lines[0].get("account_keys").is_none(),
            "reason: keys_on_another_why"
        );
    }

    /// afb95 REVIEW-H4-login-shape-pv8 C2: what a login answer journals is a fixed why only,
    /// never a value of its account.
    #[test]
    fn a_login_answer_journals_its_why_and_never_its_account() {
        for account in [
            json!({"subscriptionType": "zz-sub-value", "email": "zz@example.invalid"}),
            json!({"tokenSource": "none", "organization": "zz-org-value"}),
            json!({"tokenSource": "", "apiKeySource": "zz-key-source"}),
        ] {
            let v = json!({"type": "control_response", "response": {"subtype": "success",
                "request_id": "x", "response": {"account": account}}});
            let login = crate::seat_skills::login_of(&v);
            let keys = crate::seat_skills::account_keys(&v);
            let said = format!(
                "{login:?} {}",
                json!(list_lines("claude", login, &[], true, &keys))
            );
            assert!(
                !said.contains("zz"),
                "reason: account_value_journalled {said}"
            );
        }
    }

    /// r45 pv8 (9ad07 12-18): the model a seat is set to gets a row with its version when the
    /// CLI listed that id as its own row; nothing for an id no seat is set to, an id the CLI did
    /// not list as itself, a row already there, or another account's list.
    #[test]
    fn the_model_a_seat_is_set_to_shows_its_version_from_the_clis_own_row() {
        let t = |h: u8| format!("2026-12-18T{h:02}:00:00Z");
        let rows: Vec<(String, String)> = [
            ("opus", "claude-opus-5-5"),
            ("claude-fable-5-2", "claude-fable-5-2"),
            ("claude-opus-4-8", "claude-opus-4-8"),
            ("claude-sonnet-5", "claude-sonnet-5-5"),
        ]
        .iter()
        .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
        .collect();
        let mut s = Seen::default();
        assert!(s.learn_list("claude", Some("claude:ab12"), &rows, &t(1)));
        let body = || {
            json!({"capabilities": {"providers": [{"id": "claude", "models_source": "alias",
                "models": [{"id": "opus", "label": "opus", "source": "alias"},
                           {"id": "fable", "label": "fable", "source": "alias"}]}]}})
        };
        let set_to: BTreeMap<String, Vec<String>> = [(
            "claude".to_owned(),
            vec![
                "claude-fable-5-2".to_owned(),
                "opus".to_owned(),
                "claude-sonnet-5".to_owned(),
                "claude-haiku-9".to_owned(),
            ],
        )]
        .into_iter()
        .collect();
        let mut view = s.clone();
        view.only_account(|_| Some("claude:ab12".to_owned()));
        let mut v = body();
        add_to(&mut v, &view);
        add_set_rows(&mut v, &view, &set_to);
        crate::model_catalog::add_to(&mut v, &view);
        let m = v["capabilities"]["providers"][0]["models"]
            .as_array()
            .unwrap()
            .clone();
        let ids: Vec<&str> = m.iter().filter_map(|r| r["id"].as_str()).collect();
        assert_eq!(
            ids,
            ["opus", "fable", "claude-fable-5-2"],
            "reason: set_row_missing_or_extra"
        );
        assert_eq!(
            m[2]["version_label"], "Fable 5.2",
            "reason: set_row_without_version"
        );
        assert_eq!(m[2]["source"], SEEN_CLI_LIST);
        assert_eq!(m[2]["used"], true, "reason: set_row_not_marked_used");
        // a row already there, the CLI's own, is not added again (afb95 REVIEW-r45pv8c9 R1)
        add_set_rows(&mut v, &view, &set_to);
        let again: Vec<&str> = v["capabilities"]["providers"][0]["models"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|r| r["id"].as_str())
            .collect();
        assert_eq!(
            again,
            ["opus", "fable", "claude-fable-5-2"],
            "reason: set_row_added_twice"
        );
        // another account's list adds nothing
        let mut other = s.clone();
        other.only_account(|_| Some("claude:cd34".to_owned()));
        let mut v = body();
        add_set_rows(&mut v, &other, &set_to);
        assert_eq!(
            v["capabilities"]["providers"][0]["models"]
                .as_array()
                .unwrap()
                .len(),
            2,
            "reason: other_accounts_row_added"
        );
        // and the version body adds them, after the CLI's rows and before the catalogue's words
        let src = include_str!("workspace.rs").replace("\r\n", "\n");
        assert!(
            src.contains(concat!(
                "    crate::model_seen::add_set_rows",
                "(&mut body, &seen, &used);\n"
            )),
            "reason: set_row_missing_or_extra"
        );
    }

    /// afb95 H1: the CLI's list is shown only: no source file but this one names it (the version
    /// body is filled here), so no gate, bill or model choice reads it.
    #[test]
    fn only_the_version_body_reads_the_clis_list() {
        let mut stack = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
        let mut found = Vec::new();
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    stack.push(p);
                    continue;
                }
                if p.extension().and_then(|x| x.to_str()) != Some("rs")
                    || p.file_name().and_then(|x| x.to_str()) == Some("model_seen.rs")
                {
                    continue;
                }
                let text = std::fs::read_to_string(&p).unwrap_or_default();
                for word in ["cli_list", "seen_source", "seen_row_of(", "SEEN_CLI_LIST"] {
                    if text.contains(word) {
                        found.push(format!("{} {word}", p.display()));
                    }
                }
            }
        }
        assert!(found.is_empty(), "reason: list_read_elsewhere {found:?}");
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
