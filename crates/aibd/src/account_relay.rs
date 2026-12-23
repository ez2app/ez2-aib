//! The built-in plugin `account-relay` (DESIGN-multi-account-plugin-ebab8-1127 r1; 6770f
//! IFACE-account-relay r1, the page's shape fc7f9 IFACE-acctrelay-page; 3e53b
//! PRE-READ-multi-account r1 r2): a family of AI (claude, codex) gets a second, third … account,
//! each in a config folder of its own that aibd names; a new seat opens with the first account in
//! the owner's order that is not at its limit, and a seat at its limit goes on with the next one.
//!
//! - The first account is the folder used today (`~/.claude`, `~/.codex`): never moved, copied
//!   or renamed, never deleted.
//! - An account folder's guard files (settings, hooks, rules) are links back to the first
//!   account's (M1), checked before every seat start; a link gone stale is made again without
//!   a fingerprint (it links settings, never a login), anything else refuses the start.
//! - An API key is handed to the family's own login once (codex `login --with-api-key`, on
//!   stdin) and lands in that folder's own file; aibd keeps no copy and never puts a key in a
//!   seat's environment (M2). Claude's API key waits for its helper (not offered here yet).
//! - Adding, removing and ordering accounts asks the owner's fingerprint; relaying between
//!   accounts the owner already added does not, and happens at most once in ten minutes per
//!   seat.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::api::AppState;

pub const PLUGIN: &str = "account-relay";
pub const LIST: &str = "acct_list";
pub const ADD: &str = "acct_add";
pub const REMOVE: &str = "acct_remove";
pub const ORDER: &str = "acct_order";
/// An account's browser: a preference, no fingerprint, the built-in page of this pairing only.
pub const BROWSER: &str = "acct_browser";
/// An account's name: only the owner's own word for it, no fingerprint, this pairing's page only.
pub const LABEL: &str = "acct_label";
/// An API-key account's USD budget cap & spend reset (no fingerprint, built-in page only).
pub const KEY_CAP: &str = "acct_key_cap";
pub const OP_ADD: &str = "acct.add";
pub const OP_REMOVE: &str = "acct.remove";
pub const OP_ORDER: &str = "acct.order";
/// One account logged out by its provider's own logout (afb95 OPINION-acct-use-and-logout B).
pub const LOGOUT: &str = "acct_logout";
pub const OP_LOGOUT: &str = "acct.logout";
/// The account the next seats of a family open with (afb95 OPINION-acct-use-and-logout A): the
/// same level as the order, its fingerprint counted.
pub const USE: &str = "acct_use";
pub const OP_USE: &str = "acct.use";
/// An account stopped at once (Andy 12-15 18:0x 緊急停用; DESIGN-acct-disable-18992-1215): it
/// only lowers what can happen, so no fingerprint; the built-in page of this pairing only.
pub const DISABLE: &str = "acct_disable";
/// A disabled account used again: the owner's fingerprint, as `acct_use`.
pub const ENABLE: &str = "acct_enable";
pub const OP_ENABLE: &str = "acct.enable";
/// What is refused for an account the owner disabled.
pub const DISABLED: &str = "account_disabled";
/// One family's own logout (afb95 B, 5b560 12-09): its fixed args and the login file it ends.
pub struct Logout {
    pub family: &'static str,
    pub args: &'static [&'static str],
    /// The file in the account's folder that holds the login; logged out is it gone.
    pub login_file: &'static str,
}

/// The families whose own logout aibd runs (VERIFY-b0-logout-hooks-18992-1209).
pub const LOGOUTS: [Logout; 2] = [
    Logout {
        family: "codex",
        args: &["logout"],
        login_file: "auth.json",
    },
    Logout {
        family: "claude",
        args: &["auth", "logout"],
        login_file: ".credentials.json",
    },
];

pub fn logout_of(family_name: &str) -> Option<&'static Logout> {
    LOGOUTS.iter().find(|l| l.family == family_name)
}

/// May a family's logout run on `os` (`std::env::consts::OS`) for that account? Only where it
/// was measured in a fake home with a positive control (afb95 B0 / M3, 5b560 12-09):
/// - claude: Windows, the first account (its home alone, andywin). The Mac keeps its login in
///   the user's keychain, not under HOME; Linux and another account's CLAUDE_CONFIG_DIR are not
///   measured: logout_unavailable.
/// - codex: the Mac (logout and its control, VERIFY-b0-codex-control-18992-1209). Windows and
///   Linux wait for their own measure (5b560 12-09 r2: only what was measured): logout_unavailable.
pub fn logout_runs_on(family_name: &str, os: &str, first: bool) -> bool {
    match (family_name, os, first) {
        ("claude", "windows", true) => true,
        ("claude", _, _) => false,
        ("codex", "macos", _) => true,
        ("codex", _, _) => false,
        _ => false,
    }
}
/// A codex `config.toml` is read for its login store up to this many bytes.
pub const CONFIG_MAX: u64 = 1024 * 1024;
/// The act a seat's own account order was set with (IFACE-seat-account-order-08de5-1128 r1),
/// retired (9ad07 12-15 乙: whose money a seat spends is [`PIN`], with the owner's fingerprint);
/// named here so a test can say no page act takes it.
pub const SEAT_ORDER_RETIRED: &str = "seat_acct_order";
/// A seat's own 算力來源 (SPEC-host-plugin-seat-source A, Andy 12-15): one account put first for
/// that seat, or back to the family's order. Whose money a seat spends: the built-in page of this
/// pairing only, then the owner's fingerprint, counted (as `acct_use`).
pub const PIN: &str = "seat_acct_pin";
pub const OP_PIN: &str = "acct.seat_pin";
/// A key at this share of its monthly cap is 快用完 on the page (SPEC A: ≥ 80%).
pub const NEAR_CAP: f64 = 0.8;
/// The families a seat may have an order of its own in (first version: claude, codex).
pub const SEAT_ORDER_FAMILIES: [&str; 5] = ["claude", "codex", "agy", "grok", "copilot"];

/// Accounts of one family at most (the first one included).
pub const PER_FAMILY_MAX: usize = 8;
/// A seat relays to another account at most once in this many seconds (3e53b PRE-READ §3, A4).
pub const RELAY_EVERY_S: u64 = 600;
/// How long an API key waits in memory for the owner's yes.
pub const KEY_HOLD_S: u64 = 300;
/// A label's longest length, in characters.
pub const LABEL_MAX: usize = 40;

/// One family of AI that can have more than one account.
pub struct Family {
    pub name: &'static str,
    /// The variable its program reads its config folder from.
    pub env: &'static str,
    /// Its config folder under the user's home when the variable is not set.
    pub folder: &'static str,
    /// The guard files (M1): an account folder's are links back to the first account's.
    pub guard: &'static [&'static str],
    /// Is its API key taken (M2: only where it lands in the folder's own file)?
    pub api_key: bool,
}

/// agy's home variable: agy 1.5.19 reads its folder as `.gemini` in it and from nowhere else
/// (08de5 11-28: `GEMINI_CLI_HOME` is not read), so an agy account's folder is a home of its
/// own (DESIGN-agy-accounts-08de5-1128, 3e53b PRE-READ-agy-multiaccount A1).
pub const AGY_HOME_ENV: &str = if cfg!(windows) { "USERPROFILE" } else { "HOME" };

/// Where agy keeps its login in a home (looked at, never read).
pub fn agy_login_file(home: &Path) -> PathBuf {
    home.join(".gemini")
        .join("antigravity-cli")
        .join("antigravity-oauth-token")
}

/// The families with accounts (all 5 AIB2 brands: claude, codex, agy, grok, copilot).
pub const FAMILIES: [Family; 5] = [
    Family {
        name: "claude",
        env: "CLAUDE_CONFIG_DIR",
        folder: ".claude",
        guard: &[
            "settings.json",
            "settings.local.json",
            "CLAUDE.md",
            "hooks",
            "skills",
            "agents",
            "commands",
        ],
        // M2 (3e53b PRE-READ r2 1.): the key is kept in the system store, the seat reads it
        // through `aibd acct-key` as its apiKeyHelper
        api_key: true,
    },
    Family {
        name: "codex",
        env: "CODEX_HOME",
        folder: ".codex",
        guard: &["config.toml", "hooks.json", "AGENTS.md", "rules", "prompts"],
        api_key: true,
    },
    // Andy 11-28 17:37: agy accounts relay too. Its first account is the user's own home
    // (`~/.gemini` never moved, copied or deleted); a second one is a home of its own. No guard
    // links (A2): the seat's gate looks at that account's hooks / MCP / plugins every turn and
    // the seat's --settings denies every local tool. Google OAuth only.
    Family {
        name: "agy",
        env: AGY_HOME_ENV,
        folder: "",
        guard: &[],
        api_key: false,
    },
    Family {
        name: "grok",
        env: AGY_HOME_ENV,
        folder: "",
        guard: &[],
        api_key: false,
    },
    Family {
        name: "copilot",
        env: "COPILOT_HOME",
        folder: ".copilot",
        guard: &[],
        api_key: false,
    },
];

pub fn family(name: &str) -> Option<&'static Family> {
    FAMILIES.iter().find(|f| f.name == name)
}

/// The first account of `family`: the folder in use today.
pub fn first_id(family: &str) -> String {
    format!("{family}:first")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub family: String,
    pub label: String,
    /// `oauth` or `api_key`.
    pub method: String,
    #[serde(default)]
    pub key_last4: Option<String>,
    pub added_at: u64,
}

/// Where a seat at its limit found no account to go on with, or why it waits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limit {
    /// Until when (Unix seconds) the account is taken as full.
    pub until: u64,
}

/// An account the owner disabled ([`DISABLE`]): when, and which page did it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Disabled {
    pub at: u64,
    pub by: String,
    /// The seats that, when it was disabled, held or waited for a test machine (`lease_left`
    /// in the disable answer): kept for the page to point at (b58db 12-16); none ⇒ not written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lease_left: Vec<String>,
}

/// What aibd keeps about the accounts (`<AIB home>/state/accounts/book.json`): no secret.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Book {
    #[serde(default)]
    pub accounts: Vec<Account>,
    /// Each family's order of account ids (the first account included).
    #[serde(default)]
    pub order: BTreeMap<String, Vec<String>>,
    /// Which account each seat opened with (none = the first).
    #[serde(default)]
    pub seats: BTreeMap<String, String>,
    /// When each seat last relayed.
    #[serde(default)]
    pub relayed: BTreeMap<String, u64>,
    /// Accounts seen at their limit.
    #[serde(default)]
    pub limits: BTreeMap<String, Limit>,
    /// Optional USD spending cap per API-key account (`id -> max USD`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub key_caps_usd: BTreeMap<String, f64>,
    /// Accumulated USD spend per API-key account (`id -> spent USD`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub key_spent_usd: BTreeMap<String, f64>,
    /// The month (`YYYY-MM`, Taipei, from [`SPEND_RESET_DAY`]) each key's spend above is of
    /// (Andy 12-15: 200 USD a key a month). A new month starts it from 0; none kept (a book from
    /// before): the spend counts as this month's until the next one comes.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub key_spent_month: BTreeMap<String, String>,
    /// Each family's last relay `{from_label, to_label, seat, at}`.
    #[serde(default)]
    pub last_relay: BTreeMap<String, Value>,
    /// Accounts whose own words said they are used up and named no time: until when that was
    /// taken so ([`reading_in_book`]). Kept past its end, to tell the next time from the first.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub said_used_up: BTreeMap<String, u64>,
    /// Seats at their limit that could not relay yet (`等接替`).
    #[serde(default)]
    pub waiting: BTreeMap<String, u64>,
    /// The browser each account's sign-in opens in (a [`crate::relogin_browser::BROWSERS`] id;
    /// none = the page's own choice for the family; Andy 11-28 09:1x). The first account too.
    #[serde(default)]
    pub browsers: BTreeMap<String, String>,
    /// The first account's own name, when the owner renamed it (`acct_label`; none = 主帳號).
    #[serde(default)]
    pub first_labels: BTreeMap<String, String>,
    /// A seat's own order of its family's accounts, as the owner listed them (none = the
    /// family's order; read through [`Book::ordered_with`]). Cleared when the seat is archived.
    #[serde(default)]
    pub seat_order: BTreeMap<String, Vec<String>>,
    /// Accounts the owner disabled: never picked, relayed to or chosen, and a seat on one does
    /// not start (DESIGN-acct-disable-18992-1215). An older aibd drops it when it writes.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub disabled: BTreeMap<String, Disabled>,
    /// The key spend cleared once (Andy 12-15 18:2x: the old way counted a resumed
    /// conversation's whole cost; [`reset_spend_once`]); there, it is never cleared again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spend_reset_v2: Option<SpendReset>,
    /// Seats whose automatic move the person stopped (「這次不換」), and when (9ad07 q_1c01e82e):
    /// held until the person does something on that seat (a message, an account picked for it),
    /// kept across a restart. An older aibd drops it when it writes.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub relay_held: BTreeMap<String, u64>,
    /// Accounts whose payment or login the provider refused ([`trouble_of`]): not at a limit, so
    /// no time says when they are good again. Not picked until a turn on one goes well, the
    /// owner does something for it (signs in again, picks it for a seat, enables it), or
    /// [`TROUBLE_RETRY_S`] passed. An older aibd drops it when it writes.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub trouble: BTreeMap<String, Trouble>,
}

/// The provider refused an account ([`Book::trouble`]): which way, and when it last said so.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trouble {
    /// [`PAYMENT`] or [`LOGIN`].
    pub kind: String,
    pub at: u64,
    /// How many turns said so, with no good one between. One refused login may be a token that
    /// another program was just renewing.
    #[serde(default)]
    pub times: u32,
    /// The seat it was last said to: it goes on elsewhere also when the plugin was off then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seat: Option<String>,
}

impl Trouble {
    pub(crate) fn lasts(&self) -> u64 {
        if self.unsure() {
            LOGIN_FIRST_S
        } else {
            TROUBLE_RETRY_S
        }
    }

    /// A login refused once: the seat it was said to goes on elsewhere, the others stay.
    fn unsure(&self) -> bool {
        self.kind == LOGIN && self.times < 2
    }
}

/// [`Trouble::kind`]: its payment is past due, or its subscription is not one to use.
pub const PAYMENT: &str = "payment";
/// [`Trouble::kind`]: its login or key is not taken.
pub const LOGIN: &str = "login";
/// One turn's refusal comes in several lines, this close together.
const SAME_TURN_S: u64 = 20;
/// How long an account in trouble is left alone before one seat may try it again: aibd cannot
/// see a payment made on the provider's own page.
pub const TROUBLE_RETRY_S: u64 = 6 * 3600;
/// The same after a login was refused only once.
pub const LOGIN_FIRST_S: u64 = 15 * 60;
/// [`relay_unavailable`]: the plugin is switched off.
pub const PLUGIN_OFF: &str = "plugin_off";

/// Why no seat is relayed here now, as one code the pages word (`relay_unavailable`); `None`:
/// relaying is on. The one place it is said: a page shows a code it does not know as "not
/// available now".
pub fn relay_unavailable(home: &Path) -> Option<&'static str> {
    (!crate::plugins_page::builtin_on(home, PLUGIN)).then_some(PLUGIN_OFF)
}

/// Why aibd never takes an API key on its own (Andy 12-22 「有設上限才自動用」, R50): it has no cap.
pub const KEY_NO_CAP: &str = "key_no_cap";
/// Why aibd never takes an API key on its own: nothing its program says is counted as spend, so
/// its cap would never be reached.
pub const KEY_NOT_COUNTED: &str = "key_spend_not_counted";

/// Does a seat of `family_name` say what its turns cost ([`turn_cost`])? Only claude's result
/// lines do; a cap on any other family's key is never reached.
pub fn spend_counted(family_name: &str) -> bool {
    family_name == "claude"
}

/// When the key spend was cleared, and why ([`Book::spend_reset_v2`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpendReset {
    pub at: u64,
    pub why: String,
}

/// Why the key spend was cleared (written in the book).
pub const SPEND_RESET_WHY: &str = "Andy 12-15 同意歸零(舊算法多算)";
/// The book's copy kept before it ([`reset_spend_once`]).
pub const SPEND_RESET_BAK: &str = "book.json.bak-spend-reset";

/// What [`reset_spend_once`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpendResetDone {
    /// No book yet: nothing to clear (none is made).
    NoBook,
    /// Cleared before: left as it is.
    Already,
    /// The book does not read: nothing written (a book that does not read is never written
    /// over with an empty one).
    Unread,
    /// The copy could not be kept: nothing cleared.
    NoCopy,
    /// The book could not be written: nothing cleared (the copy stays).
    Unwritten,
    /// Cleared now.
    Cleared,
}

/// Clears `key_spent_usd` and `key_spent_month` once (Andy 12-15 18:2x via 9ad07): the first
/// start of an aibd that counts a turn's own cost, when the book has no `spend_reset_v2`; the
/// book is copied to [`SPEND_RESET_BAK`] first (never over a copy there), then only those two
/// change and the mark is written, under the book's lock. `at` for tests (none: now).
pub fn reset_spend_once(home: &Path, at: Option<u64>) -> SpendResetDone {
    let _g = lock();
    let file = book_file(home);
    let Ok(bytes) = std::fs::read(&file) else {
        return SpendResetDone::NoBook;
    };
    let Ok(mut b) = serde_json::from_slice::<Book>(&bytes) else {
        return SpendResetDone::Unread;
    };
    if b.spend_reset_v2.is_some() {
        return SpendResetDone::Already;
    }
    let copy = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(root(home).join(SPEND_RESET_BAK))
        .and_then(|mut f| std::io::Write::write_all(&mut f, &bytes));
    let kept = match copy {
        Ok(()) => true,
        // a copy kept by an earlier start that stopped before writing the mark
        Err(e) => e.kind() == std::io::ErrorKind::AlreadyExists,
    };
    if !kept {
        return SpendResetDone::NoCopy;
    }
    b.key_spent_usd.clear();
    b.key_spent_month.clear();
    b.spend_reset_v2 = Some(SpendReset {
        at: at.unwrap_or_else(now),
        why: SPEND_RESET_WHY.to_owned(),
    });
    match write_book(home, &b) {
        Ok(()) => SpendResetDone::Cleared,
        Err(_) => SpendResetDone::Unwritten,
    }
}

impl Book {
    /// `family`'s accounts in the owner's order, the first account always there.
    pub fn ordered(&self, family: &str) -> Vec<String> {
        let first = first_id(family);
        let mine: Vec<&Account> = self
            .accounts
            .iter()
            .filter(|a| a.family == family)
            .collect();
        let mut out: Vec<String> = self
            .order
            .get(family)
            .map(|o| {
                o.iter()
                    .filter(|id| **id == first || mine.iter().any(|a| a.id == **id))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        if !out.contains(&first) {
            out.insert(0, first);
        }
        for a in mine {
            if !out.contains(&a.id) {
                out.push(a.id.clone());
            }
        }
        out
    }

    /// `family`'s accounts in the order `seat` uses: the ids the seat listed that are still
    /// accounts of the family first (each once, in its order), then the rest in the family's
    /// order. No seat, or none listed: [`Book::ordered`]. The one place a seat's order is read.
    pub fn ordered_with(&self, family: &str, seat: Option<&str>) -> Vec<String> {
        let base = self.ordered(family);
        let Some(mine) = seat.and_then(|s| self.seat_order.get(s)) else {
            return base;
        };
        let mut out: Vec<String> = Vec::with_capacity(base.len());
        for id in mine {
            if base.contains(id) && !out.contains(id) {
                out.push(id.clone());
            }
        }
        for id in base {
            if !out.contains(&id) {
                out.push(id);
            }
        }
        out
    }

    /// The account `seat` opens with: the first in [`Book::ordered_with`] not at its limit that
    /// `usable` says can be used; else the first not at its limit; `Err(until)` when every one
    /// is.
    pub fn pick_for(
        &self,
        family: &str,
        seat: Option<&str>,
        now: u64,
        usable: impl Fn(&str) -> bool,
    ) -> Result<String, u64> {
        let mut order = self.ordered_with(family, seat);
        order.retain(|id| self.may_take(id, seat));
        let free_and_usable = |id: &&String| !self.full(id, now) && usable(id.as_str());
        if let Some(id) = order.iter().find(free_and_usable) {
            return Ok(id.clone());
        }
        // free though not usable here: still better than one at its limit
        let free = |id: &&String| !self.full(id, now);
        if let Some(id) = order.iter().find(free) {
            return Ok(id.clone());
        }
        Err(order
            .iter()
            .filter_map(|id| self.frees_at(id, now))
            .min()
            .unwrap_or(now))
    }

    /// The account `seat` relays to from `from` (council seatacct D): the first in
    /// [`Book::ordered_with`] that is not `from`, not at its limit and usable, so an account the
    /// seat (or the family) put first is taken again once it frees.
    pub fn relay_to(
        &self,
        family: &str,
        seat: &str,
        from: &str,
        now: u64,
        usable: impl Fn(&str) -> bool,
    ) -> Option<String> {
        self.ordered_with(family, Some(seat))
            .into_iter()
            .find(|id| {
                id != from
                    && self.may_take(id, Some(seat))
                    && !self.full(id, now)
                    && usable(id.as_str())
            })
    }

    pub fn account(&self, id: &str) -> Option<&Account> {
        self.accounts.iter().find(|a| a.id == id)
    }

    /// Whose word [`Self::label`] is (39ac5 r42 主帳號): [`LABEL_DEFAULT`], aibd's own name for
    /// a first account the owner never renamed, which a page may say in its own language; or
    /// [`LABEL_OWNER`], a name the owner gave, shown as it is. A fingerprint window keeps the
    /// label itself either way (the person compares it word for word).
    pub fn label_kind(&self, id: &str) -> &'static str {
        if id.ends_with(":first") && !self.first_labels.contains_key(id) {
            LABEL_DEFAULT
        } else {
            LABEL_OWNER
        }
    }

    pub fn label(&self, id: &str) -> String {
        if id.ends_with(":first") {
            return self
                .first_labels
                .get(id)
                .cloned()
                .unwrap_or_else(|| "主帳號".to_owned());
        }
        self.account(id)
            .map(|a| a.label.clone())
            .unwrap_or_default()
    }

    /// Whether an API-key account has reached its configured USD budget cap.
    pub fn cap_reached(&self, id: &str) -> bool {
        self.key_caps_usd.get(id).is_some_and(|cap| {
            *cap > 0.0 && self.key_spent_usd.get(id).copied().unwrap_or(0.0) >= *cap
        })
    }

    /// The spend of `id` in the month of `now`: none once its kept month is another one.
    pub fn spent_at(&self, id: &str, now: u64) -> f64 {
        let stale = self
            .key_spent_month
            .get(id)
            .is_some_and(|m| *m != spend_month(now));
        if stale {
            return 0.0;
        }
        self.key_spent_usd.get(id).copied().unwrap_or(0.0)
    }

    /// [`Book::cap_reached`] in the month of `now`: a key capped last month is free again.
    pub fn cap_reached_at(&self, id: &str, now: u64) -> bool {
        self.key_caps_usd
            .get(id)
            .is_some_and(|cap| *cap > 0.0 && self.spent_at(id, now) >= *cap)
    }

    fn full(&self, id: &str, now: u64) -> bool {
        self.used_up(id, now) || self.trouble_at(id, now).is_some()
    }

    /// [`Book::full`] apart from trouble, which its owner may say is over by choosing it.
    fn used_up(&self, id: &str, now: u64) -> bool {
        // a disabled account is never one to go on with (pick, relay, reassign, promote)
        if self.disabled.contains_key(id) {
            return true;
        }
        self.limits.get(id).is_some_and(|l| l.until > now) || self.cap_reached_at(id, now)
    }

    /// The trouble account `id` is in now ([`Book::trouble`]).
    pub fn trouble_at(&self, id: &str, now: u64) -> Option<&Trouble> {
        self.trouble
            .get(id)
            .filter(|x| now.saturating_sub(x.at) < x.lasts())
    }

    /// When `id` is one to try again: its limit's end, or its trouble's next try. `None`: no
    /// time is known (a cap, disabled), or nothing holds it.
    fn frees_at(&self, id: &str, now: u64) -> Option<u64> {
        let limit = self.limits.get(id).map(|l| l.until);
        let again = self.trouble_at(id, now).map(|x| x.at + x.lasts());
        limit.max(again)
    }

    /// Why aibd may not take account `id` on its own: an API key whose spend nothing stops
    /// ([`KEY_NO_CAP`], [`KEY_NOT_COUNTED`]). `None`: it may.
    pub fn not_auto(&self, id: &str) -> Option<&'static str> {
        let a = self.account(id).filter(|a| a.method != "oauth")?;
        if !self.key_caps_usd.get(id).is_some_and(|cap| *cap > 0.0) {
            return Some(KEY_NO_CAP);
        }
        (!spend_counted(&a.family)).then_some(KEY_NOT_COUNTED)
    }

    /// May aibd put `seat` (none: a new one) on account `id`? A key it may not take on its own
    /// ([`Book::not_auto`]) only on the seat its owner chose it for ([`PIN`]). Asked by every
    /// pick: a new seat, a start, a relay, a move.
    pub fn may_take(&self, id: &str, seat: Option<&str>) -> bool {
        self.not_auto(id).is_none()
            || seat
                .and_then(|s| self.pinned(s))
                .is_some_and(|pin| pin == id)
    }

    /// The accounts `seat` can move to from `cur`, in its order: free, usable, and all of one
    /// kind, the first's. Moving seats are shared out over them ([`share_out`]), so a paid key
    /// is no equal of a free subscription; the one its owner chose for it goes alone.
    fn free_for(
        &self,
        family: &str,
        seat: &str,
        cur: &str,
        now: u64,
        usable: &dyn Fn(&str) -> bool,
    ) -> Vec<String> {
        let mut free: Vec<String> = self
            .ordered_with(family, Some(seat))
            .into_iter()
            .filter(|id| {
                id != cur && self.may_take(id, Some(seat)) && !self.full(id, now) && usable(id)
            })
            .collect();
        if let Some(pin) = self.pinned(seat).filter(|p| free.contains(p)) {
            return vec![pin.clone()];
        }
        // an order its owner laid out for this seat is followed as it stands, not shared out
        if self.seat_order.get(seat).is_some_and(|o| o.len() > 1) {
            free.truncate(1);
        }
        let is_key = |id: &str| self.account(id).is_some_and(|a| a.method != "oauth");
        if let Some(kind) = free.first().map(|id| is_key(id)) {
            free.retain(|id| is_key(id) == kind);
        }
        free
    }

    /// Why a seat on `id` moves, in the words the page knows.
    fn full_why(&self, id: &str, now: u64) -> &'static str {
        match self.trouble_at(id, now).map(|x| x.kind.as_str()) {
            Some(PAYMENT) => "account_payment",
            Some(_) => "account_login",
            None => "account_full",
        }
    }

    /// The account a seat put first for itself (its own order's first, [`PIN`]).
    pub fn pinned(&self, seat: &str) -> Option<&String> {
        self.seat_order.get(seat).and_then(|o| o.first())
    }

    /// 「到上限」 (at its limit, its cap or disabled), 「快用完」 (a key at [`NEAR_CAP`] of its
    /// cap this month) or 「正常」: `"full"`, `"near"`, `"ok"`.
    pub fn level(&self, id: &str, now: u64) -> &'static str {
        if self.full(id, now) {
            return "full";
        }
        let near = self
            .key_caps_usd
            .get(id)
            .is_some_and(|cap| *cap > 0.0 && self.spent_at(id, now) >= cap * NEAR_CAP);
        if near {
            "near"
        } else {
            "ok"
        }
    }

    /// A pinned seat's 算力來源 as the page shows it: `"pin_gone"` (that account is no longer
    /// one of the family's), `"pin_full"` (at its limit: the seat goes on with the next in
    /// order), `"on_pin"` (it runs on it now) or `"pin_next_start"` (it takes it at its next
    /// start). `None` when the seat pinned none.
    pub fn pin_state(
        &self,
        seat: &str,
        running: Option<&String>,
        now: u64,
    ) -> Option<&'static str> {
        let pin = self.pinned(seat)?;
        let fam = pin.split(':').next().unwrap_or_default();
        Some(if !self.ordered(fam).contains(pin) {
            "pin_gone"
        } else if self.full(pin, now) {
            "pin_full"
        } else if running.or_else(|| self.seats.get(seat)) == Some(pin) {
            "on_pin"
        } else {
            "pin_next_start"
        })
    }

    /// Every account of `family` disabled: no seat of it opens.
    pub fn all_disabled(&self, family: &str) -> bool {
        self.ordered(family)
            .iter()
            .all(|id| self.disabled.contains_key(id))
    }

    /// The account a new seat of `family` opens with: the first in order not at its limit;
    /// `Err(until)` when every one is (the earliest it frees).
    pub fn pick(&self, family: &str, now: u64) -> Result<String, u64> {
        let mut order = self.ordered(family);
        order.retain(|id| self.may_take(id, None));
        if let Some(id) = order.iter().find(|id| !self.full(id, now)) {
            return Ok(id.clone());
        }
        Err(order
            .iter()
            .filter_map(|id| self.frees_at(id, now))
            .min()
            .unwrap_or(now))
    }

    /// The account after `from` in order that is not at its limit (wrapping round, never
    /// `from` itself).
    pub fn next_after(&self, family: &str, from: &str, now: u64) -> Option<String> {
        self.next_after_usable(family, from, now, |_| true)
    }

    /// [`Book::pick`] among the accounts `usable` says can be used (agy: logged in); when none
    /// is, the plain pick (the seat then says it is not logged in).
    pub fn pick_usable(
        &self,
        family: &str,
        now: u64,
        usable: impl Fn(&str) -> bool,
    ) -> Result<String, u64> {
        self.pick_for(family, None, now, usable)
    }

    /// [`Book::next_after`] among the accounts `usable` says can be used: a seat never relays
    /// to an account that is not logged in.
    pub fn next_after_usable(
        &self,
        family: &str,
        from: &str,
        now: u64,
        usable: impl Fn(&str) -> bool,
    ) -> Option<String> {
        let order = self.ordered(family);
        let at = order.iter().position(|id| id == from).unwrap_or(0);
        (1..order.len())
            .map(|i| &order[(at + i) % order.len()])
            .find(|id| self.may_take(id, None) && !self.full(id, now) && usable(id.as_str()))
            .cloned()
    }
}

/// Can account `id` be used: an agy account only when its login file is there (5B: logged in
/// by hand into its folder; the file is never read). Every other family: yes.
pub fn usable(home: &Path, id: &str) -> bool {
    if !id.starts_with("agy:") {
        return true;
    }
    let dir = if id == first_id("agy") {
        family("agy").and_then(first_folder_now)
    } else {
        folder_of(home, id)
    };
    dir.is_some_and(|d| agy_login_file(&d).is_file())
}

/// May `seat` relay now (A4: once in [`RELAY_EVERY_S`])?
pub fn may_relay(book: &Book, seat: &str, now: u64) -> bool {
    book.relayed
        .get(seat)
        .is_none_or(|at| now.saturating_sub(*at) >= RELAY_EVERY_S)
}

// ---- where things are ----

fn root(home: &Path) -> PathBuf {
    home.join("state").join("accounts")
}

fn book_file(home: &Path) -> PathBuf {
    root(home).join("book.json")
}

/// An account id as the list names it: a second account's ([`id_ok`]) or a family's first
/// (`<family>:first`).
pub fn any_id_ok(id: &str) -> bool {
    id_ok(id)
        || id
            .split_once(':')
            .is_some_and(|(f, rest)| rest == "first" && family(f).is_some())
}

/// An account's own config folder: aibd's name for it, never the label.
/// An id aibd gives a second account: `<family>:` and 1–12 of `0-9a-z` (N1: an id changed
/// in book.json never names another folder).
pub fn id_ok(id: &str) -> bool {
    let Some((fam, rest)) = id.split_once(':') else {
        return false;
    };
    family(fam).is_some()
        && rest != "first"
        && (1..=12).contains(&rest.len())
        && rest
            .bytes()
            .all(|b| b.is_ascii_digit() || b.is_ascii_lowercase())
}

/// The folder of a second account; `None` for an id aibd would not give ([`id_ok`]). In a
/// preview that took its parent's accounts ([`take_parent_accounts`]), the parent's folder: the
/// same logins, the book stays the preview's own.
pub fn folder_of(home: &Path, id: &str) -> Option<PathBuf> {
    folder_in(home, parent_home(), id)
}

/// The account folders of `family` that are there (the parent's in a preview on its parent's
/// accounts): where a seat's turns may be kept besides the first account's folder.
pub fn family_folders(family: &str) -> Vec<PathBuf> {
    let Some(home) = crate::plugins_page::home_now() else {
        return Vec::new();
    };
    let at = parent_home().map_or(home, Path::to_path_buf);
    let lead = format!("{family}-");
    std::fs::read_dir(root(&at))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(&lead))
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .collect()
}

/// [`folder_of`] with the parent's AIB home given: the account folders are there when it is.
pub fn folder_in(home: &Path, parent: Option<&Path>, id: &str) -> Option<PathBuf> {
    let at = parent.unwrap_or(home);
    id_ok(id).then(|| root(at).join(id.replace(':', "-")))
}

// ---- a preview's accounts (DESIGN-usage-limit-relay-18992-1215 §3, afb95 r1) ----

/// The variable a preview is told its parent's accounts snapshot in; only the parent sets it,
/// at the preview's start ([`hand_accounts`]).
pub const ENV_PARENT_ACCOUNTS: &str = "AIBD_PARENT_ACCOUNTS";
/// The snapshot's file in the preview's data folder.
pub const SNAPSHOT_FILE: &str = "accounts-snapshot.json";

/// What a preview took from its parent: the parent's AIB home (where the account folders are)
/// and when the snapshot was made.
static FROM_PARENT: std::sync::OnceLock<(PathBuf, u64)> = std::sync::OnceLock::new();

fn parent_home() -> Option<&'static Path> {
    FROM_PARENT.get().map(|(h, _)| h.as_path())
}

/// `{at}` when this preview runs on its parent's accounts (afb95 r1 N3: the page says 「帳號沿用
/// 正式版(… 的副本)」, so Andy knows a preview's seats burn the same quota); else `null`.
pub fn from_parent_said() -> Value {
    FROM_PARENT
        .get()
        .map_or(Value::Null, |(_, at)| json!({"at": at}))
}

/// Whether accounts are added, removed or logged out here: never in a preview on its parent's
/// accounts (their folders are the parent's).
pub fn accounts_are_parents() -> bool {
    FROM_PARENT.get().is_some()
}

/// The parent's book as a preview gets it: OAuth accounts only (afb95 r1: a key is read by
/// another program and is not handed on), their order, names, browsers and limits; nothing of
/// the parent's seats.
pub fn snapshot_of(b: &Book) -> Book {
    let accounts: Vec<Account> = b
        .accounts
        .iter()
        .filter(|a| a.method == "oauth" && id_ok(&a.id))
        .cloned()
        .collect();
    let kept = |id: &str| id.ends_with(":first") || accounts.iter().any(|a| a.id == id);
    Book {
        order: b
            .order
            .iter()
            .map(|(f, ids)| (f.clone(), ids.iter().filter(|i| kept(i)).cloned().collect()))
            .collect(),
        limits: b
            .limits
            .iter()
            .filter(|(id, _)| kept(id))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        trouble: b
            .trouble
            .iter()
            .filter(|(id, _)| kept(id))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        browsers: b
            .browsers
            .iter()
            .filter(|(id, _)| kept(id))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        first_labels: b.first_labels.clone(),
        disabled: b
            .disabled
            .iter()
            .filter(|(id, _)| kept(id))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        accounts,
        ..Book::default()
    }
}

/// Parent side, at a preview's start: the snapshot written owner-only into the preview's data
/// folder, its path for [`ENV_PARENT_ACCOUNTS`]; `None` (the preview runs on the first account
/// alone, as before) when there is no AIB home here or it could not be written.
pub fn hand_accounts(data: &Path) -> Option<PathBuf> {
    let home = crate::plugins_page::home_now()?;
    let snap = json!({
        "v": 1,
        "home": home.to_str()?,
        "at": now(),
        "on": crate::plugins_page::builtin_on(&home, PLUGIN),
        "book": snapshot_of(&read_book(&home)),
    });
    let p = data.join(SNAPSHOT_FILE);
    crate::platform::write_private_file(&p, snap.to_string().as_bytes()).ok()?;
    Some(p)
}

/// Is the snapshot file one to read (afb95 r1 N2): a plain file, not a link, this user's,
/// owner-only. Windows: a plain file that is no reparse point (owner and ACL not checked yet;
/// not_yet_windows_verified).
pub fn snapshot_file_ok(p: &Path) -> bool {
    let Ok(m) = std::fs::symlink_metadata(p) else {
        return false;
    };
    if !m.file_type().is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        m.uid() == nix::unistd::getuid().as_raw() && m.mode() & 0o777 == 0o600
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Preview side, at its start: the parent's snapshot ([`ENV_PARENT_ACCOUNTS`]) taken when the
/// file passes [`snapshot_file_ok`] and reads: its book becomes this preview's own book (written
/// here, never back), the account-relay switch follows the parent's, and the account folders
/// are the parent's (each still checked by [`env_for`] at every start). Anything wrong: nothing
/// taken, the first account alone. The time of the snapshot when taken.
pub fn take_parent_accounts(home: &Path) -> Option<u64> {
    let p = PathBuf::from(std::env::var_os(ENV_PARENT_ACCOUNTS)?);
    let (parent, at) = adopt_snapshot(home, &p)?;
    FROM_PARENT.set((parent, at)).ok()?;
    Some(at)
}

/// [`take_parent_accounts`] apart from the variable and the process-wide record: the snapshot
/// at `p` read and written into `home`'s book and switch; `(parent home, at)` when taken.
/// afb95 5ccccad3ae M1: a snapshot whose home is this very home (an aibd that is no preview,
/// started with the variable by mistake) is never taken: its keys would be wiped from its own
/// book, not by the owner and for good.
pub fn adopt_snapshot(home: &Path, p: &Path) -> Option<(PathBuf, u64)> {
    let (parent, at, on, book) = read_snapshot(p)?;
    if same_home(&parent, home) {
        tracing::warn!("preview accounts: the snapshot names this aibd's own home, not taken");
        return None;
    }
    write_book(home, &taken_book(read_book(home), &book)).ok()?;
    aib_plugin::set_switch(&aib_plugin::switches_file(home), PLUGIN, on).ok()?;
    Some((parent, at))
}

/// Are `a` and `b` one folder (each canonicalized; one that cannot be read is taken as the same,
/// so nothing is written)?
fn same_home(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => true,
    }
}

/// The preview's book after taking `parent`'s: the accounts, their order, names, browsers and
/// limits are only what a snapshot carries, whatever the file says; the preview's own seats
/// (which account each opened with, its relays and waits) stay its own across restarts.
pub fn taken_book(own: Book, parent: &Book) -> Book {
    Book {
        seats: own.seats,
        relayed: own.relayed,
        waiting: own.waiting,
        last_relay: own.last_relay,
        said_used_up: own.said_used_up,
        seat_order: own.seat_order,
        ..snapshot_of(parent)
    }
}

/// The snapshot read: `(parent AIB home, at, on, book)`; `None` for a file not to read or not
/// of this shape.
pub fn read_snapshot(p: &Path) -> Option<(PathBuf, u64, bool, Book)> {
    if !snapshot_file_ok(p) {
        return None;
    }
    let bytes = std::fs::read(p).ok().filter(|b| b.len() <= 1_048_576)?;
    let v: Value = serde_json::from_slice(&bytes).ok()?;
    if v["v"] != 1 {
        return None;
    }
    let parent = PathBuf::from(v["home"].as_str()?);
    let book: Book = serde_json::from_value(v["book"].clone()).ok()?;
    (parent.is_absolute() && parent.is_dir()).then_some((
        parent,
        v["at"].as_u64()?,
        v["on"].as_bool()?,
        book,
    ))
}

/// The first account's folder of `family` for the user `user_home` (the variable aibd runs
/// with, else `<home>/<folder>`).
pub fn first_folder(f: &Family, user_home: &Path, var: Option<std::ffi::OsString>) -> PathBuf {
    var.map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| user_home.join(f.folder))
}

fn first_folder_now(f: &Family) -> Option<PathBuf> {
    let home = crate::workspace::seat_login_home()?;
    Some(first_folder(f, &home, std::env::var_os(f.env)))
}

fn lock() -> std::sync::MutexGuard<'static, ()> {
    static L: std::sync::Mutex<()> = std::sync::Mutex::new(());
    L.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub fn read_book(home: &Path) -> Book {
    std::fs::read(book_file(home))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Why: the book is there and cannot be read or understood.
pub const BOOK_UNREAD: &str = "account_book_unread";

/// The book as written where it decides (afb95 REVIEW-acct-disable-42e4ee1177 M1): none yet is
/// an empty book; one there that cannot be read or understood is `Err(BOOK_UNREAD)`, never read
/// as empty (a key handed out, a seat started, every account written away).
pub fn load_book(home: &Path) -> Result<Book, &'static str> {
    match std::fs::read(book_file(home)) {
        Ok(b) => serde_json::from_slice(&b).map_err(|_| BOOK_UNREAD),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Book::default()),
        Err(_) => Err(BOOK_UNREAD),
    }
}

fn write_book(home: &Path, b: &Book) -> std::io::Result<()> {
    let dir = root(home);
    std::fs::create_dir_all(&dir)?;
    let tmp = dir.join(".book.json.new");
    std::fs::write(&tmp, serde_json::to_vec_pretty(b).unwrap_or_default())?;
    std::fs::rename(&tmp, book_file(home))
}

/// Reads, changes and writes the book under one lock.
pub fn with_book<T>(home: &Path, f: impl FnOnce(&mut Book) -> T) -> std::io::Result<T> {
    let _g = lock();
    // a book that does not read is left as it is, never written over with an empty one
    let mut b = load_book(home).map_err(std::io::Error::other)?;
    let out = f(&mut b);
    write_book(home, &b)?;
    Ok(out)
}

/// The account a new seat of `family_name` opens with now (the book's order, none at its limit):
/// what the model catalogue shows a CLI's list for (r46 afb95 H2); none when all are at it.
pub fn new_seat_account(family_name: &str) -> Option<String> {
    let home = crate::plugins_page::home_now()?;
    if relay_unavailable(&home).is_some() {
        return family(family_name).map(|f| first_id(f.name));
    }
    read_book(&home).pick(family_name, now()).ok()
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

// ---- the guard files (M1) ----

/// How an account folder's guard files stand against the first account's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Guard {
    Ok,
    /// One the first account has is not there.
    Missing(&'static str),
    /// One is not the first account's (or is there when the first account has none).
    Differs(&'static str),
}

impl Guard {
    pub fn word(&self) -> &'static str {
        match self {
            Guard::Ok => "ok",
            Guard::Missing(_) => "missing",
            Guard::Differs(_) => "differs",
        }
    }
}

fn sha_of(p: &Path) -> Option<[u8; 32]> {
    use sha2::Digest;
    let b = std::fs::read(p).ok()?;
    Some(sha2::Sha256::digest(&b).into())
}

/// Is `mine` the very `first` entry: the same place once links are followed, or a file of the
/// same bytes (a Windows hard link)?
fn same_entry(mine: &Path, first: &Path) -> bool {
    match (std::fs::canonicalize(mine), std::fs::canonicalize(first)) {
        (Ok(a), Ok(b)) if a == b => return true,
        (Err(_), _) | (_, Err(_)) => return false,
        _ => {}
    }
    let (Ok(a), Ok(b)) = (std::fs::metadata(mine), std::fs::metadata(first)) else {
        return false;
    };
    a.is_file() && b.is_file() && sha_of(mine).is_some_and(|x| Some(x) == sha_of(first))
}

/// M1: every guard file the first account has is the same entry in `acct`; none it lacks is in
/// `acct`.
pub fn guard_of(f: &Family, acct: &Path, first: &Path) -> Guard {
    for name in f.guard {
        let (mine, theirs) = (acct.join(name), first.join(name));
        let here = mine.symlink_metadata().is_ok();
        let there = theirs.symlink_metadata().is_ok();
        match (here, there) {
            (false, false) => {}
            (false, true) => return Guard::Missing(name),
            (true, false) => return Guard::Differs(name),
            (true, true) => {
                if !same_entry(&mine, &theirs) {
                    return Guard::Differs(name);
                }
            }
        }
    }
    Guard::Ok
}

fn is_link(m: &std::fs::Metadata) -> bool {
    m.file_type().is_symlink()
}

/// Takes away `p` when it is a link or a plain file (a hard link's other name stays); a real
/// folder is never removed.
fn take_away(p: &Path) -> std::io::Result<()> {
    let m = p.symlink_metadata()?;
    if is_link(&m) {
        // a Windows junction or folder link is a folder entry
        if cfg!(windows) && std::fs::metadata(p).is_ok_and(|t| t.is_dir()) {
            return std::fs::remove_dir(p);
        }
        return std::fs::remove_file(p);
    }
    if m.is_file() {
        return std::fs::remove_file(p);
    }
    Err(std::io::Error::other("a real folder"))
}

fn link_to(target: &Path, link: &Path) -> std::io::Result<()> {
    let dir = std::fs::metadata(target)?.is_dir();
    #[cfg(unix)]
    {
        let _ = dir;
        std::os::unix::fs::symlink(target, link)
    }
    #[cfg(windows)]
    {
        if dir {
            aib_sys::winlink::junction(link, target)
        } else {
            std::fs::hard_link(target, link)
        }
    }
}

/// Makes `acct`'s guard files links to `first`'s again (no fingerprint: settings only, never a
/// login, 3e53b PRE-READ r2 §2), then says how they stand.
pub fn relink(f: &Family, acct: &Path, first: &Path) -> Guard {
    for name in f.guard {
        let (mine, theirs) = (acct.join(name), first.join(name));
        let there = theirs.symlink_metadata().is_ok();
        let here = mine.symlink_metadata().is_ok();
        if here && (!there || !same_entry(&mine, &theirs)) && take_away(&mine).is_err() {
            return Guard::Differs(name);
        }
        if there && mine.symlink_metadata().is_err() && link_to(&theirs, &mine).is_err() {
            return Guard::Missing(name);
        }
    }
    guard_of(f, acct, first)
}

/// A new account folder, `0700` (Windows: under the AIB home in the user's profile).
pub fn make_folder(f: &Family, acct: &Path, first: &Path) -> Result<(), &'static str> {
    if acct.symlink_metadata().is_ok() {
        return Err("folder_there");
    }
    let parent = acct.parent().ok_or("folder")?;
    std::fs::create_dir_all(parent).map_err(|_| "folder")?;
    std::fs::create_dir(acct).map_err(|_| "folder")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(acct, std::fs::Permissions::from_mode(0o700))
            .map_err(|_| "folder")?;
    }
    match relink(f, acct, first) {
        Guard::Ok => Ok(()),
        _ => Err("guard_mismatch"),
    }
}

/// Deletes an account folder for good (no trash: a login is never kept), never following a
/// link out of it.
pub fn delete_folder(acct: &Path) -> std::io::Result<()> {
    match acct.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
        Ok(m) if is_link(&m) => Err(std::io::Error::other("a link")),
        Ok(_) => {
            // the guard links first, so nothing is followed out
            if let Ok(rd) = std::fs::read_dir(acct) {
                for e in rd.flatten() {
                    if e.path().symlink_metadata().is_ok_and(|m| is_link(&m)) {
                        take_away(&e.path())?;
                    }
                }
            }
            std::fs::remove_dir_all(acct)
        }
    }
}

// ---- seats ----

/// The environment a seat of `seat_id` gets for its account: `(variable, folder)`, none for the
/// first account. `Err(reason)` refuses the start (A1: guard files not the first account's).
/// The system store's service for the keys of Claude API key accounts (aib-sys C1).
pub const KEY_SERVICE: &str = "ez2-aibd-acct";

/// The account id of `seat_id` when it is a Claude API key account (its seat gets the helper).
pub fn key_helper_for(seat_id: &str) -> Option<String> {
    let home = crate::plugins_page::home_now()?;
    let book = read_book(&home);
    let id = book.seats.get(seat_id)?;
    book.account(id)
        .filter(|a| a.family == "claude" && a.method == "api_key" && id_ok(&a.id))
        .map(|a| a.id.clone())
}

/// The apiKeyHelper command of account `id`: aibd's own program, by its absolute path, with
/// the id (3e53b PRE-READ r2 1.) and the AIB home whose book it reads (afb95
/// REVIEW-acct-disable-42e4ee1177 M1 ③: the seat's own HOME / EZ2_AIB_HOME never chooses the
/// book that says the account is disabled). `None` when a path cannot be one shell word in
/// double quotes on this platform, or the id is not one aibd gives.
pub fn helper_command(exe: &Path, id: &str, home: &Path) -> Option<String> {
    let e = exe.to_str()?;
    let h = home.to_str()?;
    let bad: &[char] = if cfg!(windows) {
        &['"', '\n', '\r', '\0', '%', '$', '`']
    } else {
        &['"', '\n', '\r', '\0', '$', '`', '\\']
    };
    let word = |p: &Path, t: &str| p.is_absolute() && !t.contains(bad);
    (word(exe, e) && word(home, h) && id_ok(id) && id.starts_with("claude:"))
        .then(|| format!("\"{e}\" acct-key {id} \"{h}\""))
}

/// A settings file aibd named for a seat, read to fold into (a plain file of at most 64 KiB).
pub fn read_settings(p: &Path) -> Option<String> {
    let m = std::fs::symlink_metadata(p).ok()?;
    (m.is_file() && m.len() <= 65_536)
        .then(|| std::fs::read_to_string(p).ok())
        .flatten()
}

/// The helper added to the seat's one `--settings` (a second one could take the first's
/// place): folded into its JSON, a path turned into the JSON it holds, or a new one when there
/// is none. `false` (the seat is not opened) when there are two, or the one there is not a JSON
/// object. The key is never in argv.
pub fn fold_key_helper(
    argv: &mut Vec<String>,
    cmd: &str,
    read: &dyn Fn(&Path) -> Option<String>,
) -> bool {
    let at: Vec<usize> = argv
        .iter()
        .enumerate()
        .filter(|(_, a)| a.as_str() == "--settings")
        .map(|(i, _)| i)
        .collect();
    match at.as_slice() {
        [] => {
            argv.push("--settings".into());
            argv.push(json!({ "apiKeyHelper": cmd }).to_string());
            true
        }
        [i] if *i + 1 < argv.len() => {
            let v = &argv[*i + 1];
            let text = if v.trim_start().starts_with('{') {
                Some(v.clone())
            } else {
                read(Path::new(v))
            };
            let Some(mut o) = text
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                .filter(Value::is_object)
            else {
                return false;
            };
            o["apiKeyHelper"] = json!(cmd);
            argv[*i + 1] = o.to_string();
            true
        }
        // two, or one without its value: the seat is not opened
        _two_or_none => false,
    }
}

/// `aibd acct-key <id> [home]`: the key of a Claude API key account, on stdout, for its seat's
/// CLI (its apiKeyHelper). DESIGN-keychain-once r1 (afb95 REVIEW-keychain-once 92fc82d9 + app. 1
/// 2b129ddb): this program no longer reads the keychain. It asks the running aibd ([`KEY_ACT`])
/// with the seat's own token, and aibd answers only that seat's own key account; the keychain is
/// read once by aibd for each key in use, so a new build asks the person once per key, not on
/// every start and every refresh. Said as it is (M1): anything holding the seat's token gets the
/// key with no OS window; a dgrs seat's own program can read its token file. On any failure a
/// fixed word goes to stderr, never what aibd answered (L3).
pub fn key_main(id: &str, home: Option<&Path>) -> std::process::ExitCode {
    use std::process::ExitCode;
    if !(id_ok(id) && id.starts_with("claude:")) {
        return ExitCode::from(2);
    }
    // a disabled account's key is not handed out: the book of the AIB home aibd named in the
    // command (a helper of an older start names none: this user's), read or no key (M1 ②);
    // kept here as a first layer, before aibd's own check on its own book (key_act)
    let book_home = match home {
        Some(h) => Some(h.to_path_buf()),
        None => crate::plugins_page::home_now(),
    };
    if let Some(why) = key_refusal(book_home.as_deref(), id) {
        // a fixed word on stderr (no key, no path): the seat's program says why it got none
        eprintln!("aibd acct-key: {why}");
        return std::process::ExitCode::from(1);
    }
    let fail = |word: &str| {
        eprintln!("aibd acct-key: {word}");
        ExitCode::from(1)
    };
    let Some(token) =
        std::env::var_os(crate::seat_token::ENV).and_then(|f| seat_token_plain(Path::new(&f)))
    else {
        return fail("no_seat_token");
    };
    // aibd's own run folder (L3: never a file a work or safe seat writes; a dgrs seat can write
    // it, and then only its own helper asks elsewhere with its own token: app. 1 N1)
    let run = std::env::var_os("AIBD_DATA_DIR")
        .map(PathBuf::from)
        .or_else(crate::platform::default_data_dir)
        .map(|d| d.join("run"));
    let Some(addr) = run.and_then(|r| crate::runinfo::addr(&r).ok()) else {
        return fail("aibd_not_running");
    };
    match ask_own_key(addr, &token, id) {
        Ok(mut k) => {
            k.push(b'\n');
            let ok = std::io::Write::write_all(&mut std::io::stdout(), &k).is_ok();
            wipe(&mut k);
            if ok {
                ExitCode::SUCCESS
            } else {
                fail("not_written")
            }
        }
        Err(word) => fail(word),
    }
}

/// The seat's token out of `file` (L3): opened without following a link, a regular file of this
/// user's alone (unix: mode 0600, owned by this uid), at most 4 KiB of visible ASCII.
pub fn seat_token_plain(file: &Path) -> Option<String> {
    use std::io::Read;
    let mut o = std::fs::OpenOptions::new();
    o.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.custom_flags(nix::fcntl::OFlag::O_NOFOLLOW.bits());
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        o.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let f = o.open(file).ok()?;
    let m = f.metadata().ok()?;
    if !m.is_file() || m.file_type().is_symlink() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if m.mode() & 0o777 != 0o600 || m.uid() != nix::unistd::getuid().as_raw() {
            return None;
        }
    }
    let mut t = String::new();
    f.take(4096).read_to_string(&mut t).ok()?;
    let t = t.trim();
    (!t.is_empty() && t.bytes().all(|b| b.is_ascii_graphic())).then(|| t.to_owned())
}

/// One `POST /api/v1/act {type: acct_key, id}` to the aibd at `addr` (loopback only) with the
/// seat's token; the key, or a fixed word (never what aibd said).
fn ask_own_key(addr: std::net::SocketAddr, token: &str, id: &str) -> Result<Vec<u8>, &'static str> {
    use std::io::{Read, Write};
    if !addr.ip().is_loopback() {
        return Err("aibd_not_local");
    }
    let body = json!({"type": KEY_ACT, "id": id}).to_string();
    let req = format!(
        "POST /api/v1/act HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\
         Authorization: Bearer {token}\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\n\r\n{body}",
        body.len()
    );
    let mut s = std::net::TcpStream::connect_timeout(&addr, KEY_CONNECT_WAIT)
        .map_err(|_| "aibd_not_answering")?;
    // the first read of a key after a new build may wait for the person at the keychain window
    let _ = s.set_read_timeout(Some(KEY_ANSWER_WAIT));
    let _ = s.set_write_timeout(Some(KEY_CONNECT_WAIT));
    s.write_all(req.as_bytes())
        .map_err(|_| "aibd_not_answering")?;
    let mut raw = Vec::new();
    s.take(64 * 1024)
        .read_to_end(&mut raw)
        .map_err(|_| "aibd_not_answering")?;
    let answer = aib_plan::via_aibd::parse_answer(&raw);
    wipe(&mut raw);
    let Some((status, v)) = answer else {
        return Err("aibd_not_answering");
    };
    match (status, v.get("key").and_then(Value::as_str)) {
        (200, Some(k)) if key_ok("claude", k) => Ok(k.as_bytes().to_vec()),
        (429, _) => Err("key_rate"),
        (503, _) => Err("keychain_locked"),
        _ => Err("refused"),
    }
}

/// The act a seat's own token sends for its key ([`key_act`]).
pub const KEY_ACT: &str = "acct_key";
/// One key handed to a seat for an account at most once in this (afb95 M1 ②).
pub const KEY_EVERY: std::time::Duration = std::time::Duration::from_secs(60);
const KEY_CONNECT_WAIT: std::time::Duration = std::time::Duration::from_secs(3);
const KEY_ANSWER_WAIT: std::time::Duration = std::time::Duration::from_secs(120);

/// Is `body` the seat's ask for its own key?
pub fn is_key_act(body: &Value) -> bool {
    body.get("type").and_then(Value::as_str) == Some(KEY_ACT)
}

/// A key aibd read from the system store, and the seats running on its account now; wiped
/// when the last of them ends (L2: only a key in use stays in memory).
struct HeldKey {
    key: Vec<u8>,
    seats: std::collections::BTreeSet<String>,
}

impl Drop for HeldKey {
    fn drop(&mut self) {
        wipe(&mut self.key);
    }
}

fn held_keys() -> &'static std::sync::Mutex<BTreeMap<String, HeldKey>> {
    static H: std::sync::OnceLock<std::sync::Mutex<BTreeMap<String, HeldKey>>> =
        std::sync::OnceLock::new();
    H.get_or_init(Default::default)
}

fn key_served_at() -> &'static std::sync::Mutex<BTreeMap<(String, String), std::time::Instant>> {
    static S: std::sync::OnceLock<
        std::sync::Mutex<BTreeMap<(String, String), std::time::Instant>>,
    > = std::sync::OnceLock::new();
    S.get_or_init(Default::default)
}

/// The key of account `id` for `seat`: from memory, or read once from the store by `read`
/// (L1: the first time a seat needs it, never all keys after a start). `Err` = the store gave
/// none (denied, gone, or not a key).
pub fn key_for(
    seat: &str,
    id: &str,
    read: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<Vec<u8>, &'static str> {
    {
        let mut h = held_keys()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(k) = h.get_mut(id) {
            k.seats.insert(seat.to_owned());
            return Ok(k.key.clone());
        }
    }
    // read with no lock held: the person may be at the keychain window
    let mut got = read(id).ok_or("keychain_locked")?;
    if !key_ok("claude", std::str::from_utf8(&got).unwrap_or("")) {
        wipe(&mut got);
        return Err("keychain_locked");
    }
    let mut h = held_keys()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let k = h.entry(id.to_owned()).or_insert_with(|| HeldKey {
        key: got.clone(),
        seats: Default::default(),
    });
    k.seats.insert(seat.to_owned());
    let out = k.key.clone();
    wipe(&mut got);
    Ok(out)
}

/// Before a key seat starts (it replaces the probe that ran `aibd acct-key`): aibd reads the
/// key once, so the person meets the keychain window at the open, not at a random refresh. At
/// most [`KEY_WARM_WAIT`] is waited; the read goes on after that and is kept when it lands.
/// `Err("timeout")`: the window is still up; `Err("empty")`: the store gave no key.
pub fn key_warm(seat: &str, id: &str) -> Result<(), &'static str> {
    use std::sync::{Arc, Condvar, Mutex};
    let done = Arc::new((Mutex::new(0u64), Condvar::new()));
    let result: Arc<Mutex<Option<bool>>> = Arc::new(Mutex::new(None));
    let (d2, r2, s2, i2) = (done.clone(), result.clone(), seat.to_owned(), id.to_owned());
    let spawned = std::thread::Builder::new()
        .name("aibd-key-warm".into())
        .spawn(move || {
            let ok = key_for(&s2, &i2, &|id| {
                aib_sys::credstore::get(KEY_SERVICE, id).ok().flatten()
            })
            .map(|mut k| wipe(&mut k))
            .is_ok();
            *r2.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(ok);
            let (m, cv) = &*d2;
            *m.lock().unwrap_or_else(std::sync::PoisonError::into_inner) += 1;
            cv.notify_all();
        });
    if spawned.is_err() {
        return Err("empty");
    }
    let op = crate::timers::CODESIGN_WAIT.begin(Some(std::time::Instant::now() + KEY_WARM_WAIT));
    let mut seen = 0u64;
    loop {
        if let Some(ok) = *result
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
        {
            return if ok { Ok(()) } else { Err("empty") };
        }
        if !op.tick_or_wake(&done.0, &done.1, &mut seen) {
            return Err("timeout");
        }
    }
}

/// A seat's place on a key read by [`key_warm`] before its start is known (afb95 code N2):
/// dropped without [`KeyWarmHold::started`] (the start failed on any path), the seat is taken
/// off and a key no running seat uses is wiped.
pub struct KeyWarmHold(Option<String>);

impl KeyWarmHold {
    pub fn new(seat: &str) -> Self {
        KeyWarmHold(Some(seat.to_owned()))
    }

    /// The seat started: its place stays until its session ends ([`key_seat_ended`]).
    pub fn started(mut self) {
        self.0 = None;
    }
}

impl Drop for KeyWarmHold {
    fn drop(&mut self) {
        if let Some(seat) = self.0.take() {
            key_seat_ended(&seat);
        }
    }
}

/// How long a seat's open waits for its key's first read ([`key_warm`]).
pub const KEY_WARM_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

/// `seat`'s session ended: the keys no running seat uses any more are wiped (L2).
pub fn key_seat_ended(seat: &str) {
    let mut h = held_keys()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for k in h.values_mut() {
        k.seats.remove(seat);
    }
    h.retain(|_, k| !k.seats.is_empty());
}

/// May `seat` have account `id`'s key now (M1 ②)? Marks it served when it may.
pub fn key_rate_ok(seat: &str, id: &str, now: std::time::Instant) -> bool {
    let mut m = key_served_at()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let k = (seat.to_owned(), id.to_owned());
    if m.get(&k)
        .is_some_and(|at| now.duration_since(*at) < KEY_EVERY)
    {
        return false;
    }
    m.insert(k, now);
    true
}

/// Whether `seat` gets account `asked`'s key (M1 ③): its session running now, its provider
/// claude, the book's account for it exactly this key account, which is not refused
/// ([`key_refusal`]). The refusal: status and a fixed word.
pub fn key_gate(
    live: bool,
    provider: Option<&str>,
    book_id: Option<&str>,
    asked: &str,
    refused: Option<&'static str>,
) -> Result<(), (u16, &'static str)> {
    if !live {
        return Err((403, "seat_not_running"));
    }
    if provider != Some("claude") || book_id != Some(asked) {
        return Err((404, "no_key_account"));
    }
    if let Some(why) = refused {
        return Err((403, why));
    }
    Ok(())
}

/// The event a key hand-out writes (M1 ①): who and which account, never the key.
pub fn key_served_event(seat: &str, id: &str, at: u64) -> Value {
    json!({"seat": seat, "account": id, "at": at})
}

/// `{type: acct_key, id}` from a seat's own token: that seat's key, once a minute at most.
pub async fn key_act(st: &AppState, seat: &str, body: Value) -> Response {
    let refuse_word = |status: u16, word: &'static str| {
        (
            StatusCode::from_u16(status).unwrap_or(StatusCode::FORBIDDEN),
            [(axum::http::header::CACHE_CONTROL, "no-store")],
            Json(json!({"code": word, "reason": word})),
        )
            .into_response()
    };
    let only = body
        .as_object()
        .is_some_and(|o| o.keys().all(|k| k == "type" || k == "id"));
    let Some(asked) = body.get("id").and_then(Value::as_str).filter(|_| only) else {
        return refuse_word(400, "invalid_request");
    };
    let asked = asked.to_owned();
    let (store, sid) = (st.store.clone(), seat.to_owned());
    let provider = tokio::task::spawn_blocking(move || store.seat_meta(&sid))
        .await
        .ok()
        .and_then(Result::ok)
        .flatten()
        .map(|m| m.provider);
    let home = crate::plugins_page::home_now();
    let refused = key_refusal(home.as_deref(), &asked).or_else(|| {
        home.as_deref()
            .map(read_book)
            .filter(|b| b.cap_reached_at(&asked, now()))
            .map(|_| "cap_reached")
    });
    if let Err((status, word)) = key_gate(
        st.sessions.has_live(seat),
        provider.as_deref(),
        key_helper_for(seat).as_deref(),
        &asked,
        refused,
    ) {
        return refuse_word(status, word);
    }
    let (s2, a2) = (seat.to_owned(), asked.clone());
    let got = tokio::task::spawn_blocking(move || {
        key_for(&s2, &a2, &|id| {
            aib_sys::credstore::get(KEY_SERVICE, id).ok().flatten()
        })
    })
    .await
    .unwrap_or(Err("keychain_locked"));
    let Ok(mut key) = got else {
        return refuse_word(503, "keychain_locked");
    };
    // counted only when a key is really handed out (afb95 code N1: a refused store read is
    // 503 again within the minute, never 429)
    if !key_rate_ok(seat, &asked, std::time::Instant::now()) {
        wipe(&mut key);
        return refuse_word(429, "key_rate");
    }
    crate::seats::side_event(
        st,
        "account_relay",
        "acct.key_served",
        key_served_event(seat, &asked, now()),
    )
    .await;
    let text = String::from_utf8_lossy(&key).into_owned();
    wipe(&mut key);
    (
        StatusCode::OK,
        [(axum::http::header::CACHE_CONTROL, "no-store")],
        Json(json!({ "key": text })),
    )
        .into_response()
}

/// Record USD spend from a finished turn for `seat_id` if the account its program runs is an
/// `api_key` one ([`spend_in_book`]); at the account's cap the seat waits for the next account
/// (9ad07 pv22b 3). `this_turn` is the turn's own cost ([`turn_cost`]); `total` the program's
/// running total, read only when the program does not say the turn's own (18992 12-15).
pub fn record_key_spend(seat_id: &str, total: Option<f64>, this_turn: Option<f64>) {
    let Some(home) = crate::plugins_page::home_now() else {
        return;
    };
    // counted with the plugin off too: a seat that was on a key runs on it until its next start
    let run = known_in_use(&read_book(&home), seat_id);
    if run.is_some_and(|acct| key_spend_in(&home, seat_id, acct, total, this_turn)) {
        ensure_started(None);
    }
}

/// [`record_key_spend`] of `acct_id` in `home`. Whether the seat waits for the next account now.
fn key_spend_in(
    home: &Path,
    seat_id: &str,
    acct_id: String,
    total: Option<f64>,
    this_turn: Option<f64>,
) -> bool {
    {
        let _g = lock();
        let mut book = read_book(home);
        if !book
            .account(&acct_id)
            .is_some_and(|a| a.method == "api_key")
        {
            return false;
        }
        let last = {
            let mut seen = spent_seen()
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            match total.filter(|t| t.is_finite() && *t >= 0.0) {
                Some(t) => seen.insert(seat_id.to_owned(), t),
                None => seen.get(seat_id).copied(),
            }
        };
        let add = spend_of(last, total, this_turn);
        // nothing, or more than one turn could cost: counts nothing
        if !(add > 0.0 && add <= 10_000.0) {
            return false;
        }
        let waited = book.waiting.contains_key(seat_id);
        let waits = spend_in_book(&mut book, &acct_id, seat_id, add, now());
        let off = relay_unavailable(home).is_some();
        if off && !waited {
            book.waiting.remove(seat_id);
        }
        let _ = write_book(home, &book);
        waits && !off
    }
}

/// A claude result line's own turn's cost (18992 12-15): the sum of `costUSD` in
/// `model_usage_since_last_result` (every model the turn used, its subagents' too); `None` when
/// the line does not say it (an older claude). Its `total_cost_usd` is the whole conversation's,
/// from before a resume too (the first result after one said 803 USD with nothing spent).
pub fn turn_cost(v: &Value) -> Option<f64> {
    let models = v.get("model_usage_since_last_result")?.as_object()?;
    Some(
        models
            .values()
            .filter_map(|m| m.get("costUSD").and_then(Value::as_f64))
            .filter(|c| c.is_finite() && *c >= 0.0)
            .sum(),
    )
}

/// What a finished turn adds to its key: the turn's own cost when the program says it; else
/// what the program's running total grew by since `last`. A program's first total (none kept)
/// or one under the last adds nothing: it is the conversation's so far, not this turn's (it
/// was all added before 12-15, a resumed conversation's whole cost at once).
pub fn spend_of(last: Option<f64>, total: Option<f64>, this_turn: Option<f64>) -> f64 {
    if let Some(c) = this_turn {
        return if c.is_finite() && c >= 0.0 { c } else { 0.0 };
    }
    // afb95 pv22b N1: a total that is not a finite, non-negative number counts nothing (a
    // negative one would take spend away, NaN would keep the cap from ever being reached)
    let Some(total) = total.filter(|t| t.is_finite() && *t >= 0.0) else {
        return 0.0;
    };
    match last {
        Some(l) if total >= l => total - l,
        _ => 0.0,
    }
}

/// Each seat's program's last running total of cost (claude's `total_cost_usd` counts the whole
/// conversation so far), by seat id; a new program starts it again ([`started_with`]).
fn spent_seen() -> &'static std::sync::Mutex<BTreeMap<String, f64>> {
    static S: std::sync::OnceLock<std::sync::Mutex<BTreeMap<String, f64>>> =
        std::sync::OnceLock::new();
    S.get_or_init(Default::default)
}

/// A finished turn's cost `add` ([`spend_of`]) put on API-key account `acct` (9ad07 pv22b 3).
/// At the account's cap the seat waits for the next account, as at a limit. Whether it waits.
pub fn spend_in_book(b: &mut Book, acct: &str, seat: &str, add: f64, t: u64) -> bool {
    // afb95 pv22b N1: a cost that is not a finite, non-negative number counts nothing
    if !(add.is_finite() && add >= 0.0) {
        return false;
    }
    // Andy 12-15: each key's cap is a month's (Taipei); a new month's first spend starts from 0
    // (none kept, a book from before months: what it says is this month's)
    let month = spend_month(t);
    if b.key_spent_month.get(acct).is_some_and(|m| *m != month) {
        b.key_spent_usd.insert(acct.to_owned(), 0.0);
    }
    b.key_spent_month.insert(acct.to_owned(), month);
    let e = b.key_spent_usd.entry(acct.to_owned()).or_insert(0.0);
    *e = ((*e + add) * 10_000.0).round() / 10_000.0;
    if !b.cap_reached(acct) {
        return false;
    }
    b.waiting.entry(seat.to_owned()).or_insert(t);
    true
}

/// The day of the month a key's spend starts from 0 again (Andy 12-15: the 1st; to be set
/// later), and the zone it is read in (Asia/Taipei, no summer time).
pub const SPEND_RESET_DAY: u32 = 1;
const TAIPEI_S: i64 = 8 * 3600;

/// The month (`YYYY-MM`) Unix time `t` counts in: Taipei's date, a day before
/// [`SPEND_RESET_DAY`] in the month before.
pub fn spend_month(t: u64) -> String {
    let days = (i64::try_from(t).unwrap_or(i64::MAX) + TAIPEI_S).div_euclid(86_400);
    let (mut y, mut m, d) = civil_of(days);
    if d < SPEND_RESET_DAY {
        if m == 1 {
            y -= 1;
            m = 12;
        } else {
            m -= 1;
        }
    }
    format!("{y:04}-{m:02}")
}

/// (year, month, day) of `days` since 1970-01-01 (H. Hinnant's civil_from_days).
fn civil_of(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

/// What a key account's end shows (9ad07 12-15 B).
pub const KEY_NO_END: &str = "金鑰沒有到期日";
/// What a key account's spend is said to be until the provider's own bill is read (9ad07 12-15 D).
pub const KEY_SPENT_LOCAL: &str = "本機累計，不是帳單";

/// [`Book::label_kind`]: aibd's own name for a first account (主帳號), the page's to translate.
pub const LABEL_DEFAULT: &str = "default";
/// [`Book::label_kind`]: a name the owner gave, shown as it is.
pub const LABEL_OWNER: &str = "owner";
/// 9ad07 r42: the account list's `*_said` words as codes too, for a page to say in its own
/// language (the words stay, R14): a key has no end ([`KEY_NO_END`]), a renewal not known
/// ([`crate::account_usage::RENEWS_UNKNOWN`]), a key's spend counted here ([`KEY_SPENT_LOCAL`]).
pub const EXPIRES_KEY_NO_END: &str = "key_no_end";
pub const EXPIRES_UNKNOWN: &str = "unknown";
pub const SPENT_LOCAL: &str = "local_count";

/// The owner's fingerprint for a key account's budget made looser (Andy 12-17 「照建議」, 9ad07
/// r43; afb95 q_33282abd): a cap removed, a cap raised, or the month's count set back to 0.
pub const OP_KEY_CAP: &str = "acct.key_cap_loosen";
/// The fields `acct_key_cap` takes; any other is refused, so no field the loosening rule does
/// not read (a period, a currency, a start) can carry a change past it (afb95 2).
const KEY_CAP_FIELDS: [&str; 5] = ["type", "id", "cap_usd", "reset_spent", "ticket"];

/// Whether a change of a key account's budget lets it spend more in this month than before, as
/// aibd reads it (never a flag the page sends): `cap_usd: null` sent (the cap removed) always is
/// (9ad07 r43 3); a cap raised over the one kept is; the month's count set back while it is
/// above 0 is. A change with a looser part and a tighter part is looser as a whole. `cap` is
/// what was sent (`None`: not sent, `Some(None)`: null), `before` the cap kept, `spent` this
/// month's count.
pub fn key_cap_loosens(
    cap: Option<Option<f64>>,
    before: Option<f64>,
    spent: f64,
    reset: bool,
) -> bool {
    let cap_looser = match (cap, before) {
        (Some(None), _) => true,
        (Some(Some(a)), Some(b)) => a > b,
        (Some(Some(_)), None) | (None, _) => false,
    };
    cap_looser || (reset && spent > 0.0)
}

/// Only [`KEY_CAP_FIELDS`] in an `acct_key_cap` body (an object).
pub fn key_cap_fields_ok(body: &Value) -> bool {
    body.as_object()
        .is_some_and(|o| o.keys().all(|k| KEY_CAP_FIELDS.contains(&k.as_str())))
}

/// A cap as the window says it.
fn cap_said(c: Option<f64>) -> String {
    c.map_or_else(|| "不設上限".to_owned(), |v| format!("${v:.2}"))
}

/// The window's object for a loosening: the vendor and the account (two vendors may each have
/// an account of one name, NOTE-key-cap-vendor r2), the cap before → after, and that the month's
/// count goes back to 0 when that is asked. Never the count itself: it grows while the
/// fingerprint is waited for, and the approval is of this very line (afb95 Appendix 1). `None`
/// when it is longer than the window shows whole, or has a word the window changes (a `「` is
/// shown as a space): refused, never cut (afb95 3).
pub fn key_cap_words(
    vendor: &str,
    label: &str,
    before: Option<f64>,
    after: Option<f64>,
    reset: bool,
) -> Option<String> {
    let s = format!(
        "{vendor} {label}:上限 {} → {}{}",
        cap_said(before),
        cap_said(after),
        if reset { ";本月累計歸零" } else { "" }
    );
    (s.chars().count() <= crate::owner_ok::RESOURCE_MAX && crate::owner_ok::object_shown(&s) == s)
        .then_some(s)
}

/// What the owner is asked for a loosening of `a`'s budget, and the page's rows of it (the
/// month's count before → after is there only, as aibd reads it now). Bound to the cap before
/// and after and the reset: a cap changed in between is another request, and its ticket is not
/// this one's.
fn key_cap_ask(
    a: &Account,
    label: &str,
    (before, after): (Option<f64>, Option<f64>),
    spent: f64,
    reset: bool,
    by: String,
) -> Option<(crate::owner_ok::Ask, Value)> {
    let words = key_cap_words(&a.family, label, before, after, reset)?;
    let ask = crate::owner_ok::Ask {
        category: aib_approve::category::Category::Payment,
        operation: OP_KEY_CAP,
        resource: words,
        params: serde_json::to_vec(&json!({"id": a.id, "cap_before": before,
            "cap_after": after, "reset_spent": reset}))
        .unwrap_or_default(),
        by,
    };
    let spent_after = if reset { 0.0 } else { spent };
    let shown = json!([
        {"k": "家", "v": a.family},
        {"k": "帳號", "v": label},
        {"k": "上限", "v": format!("{} → {}", cap_said(before), cap_said(after))},
        {"k": "本月累計", "v": format!("${spent:.2} → ${spent_after:.2}")},
    ]);
    Some((ask, shown))
}

/// `acct_key_cap`: set or clear an API-key account's USD budget cap, or reset its spent counter.
/// Tighter or unchanged: done now. Looser ([`key_cap_loosens`]): the owner's fingerprint first
/// (202 with a ticket, before and after), then the same body with `ticket` again; a window that
/// cannot be raised, a no, or a ticket that ran out refuses, with nothing changed and no other
/// way round.
pub async fn key_cap_act(_st: AppState, body: Value, by: String) -> Response {
    if !key_cap_fields_ok(&body) {
        return refuse(StatusCode::BAD_REQUEST, "bad_acct_cap");
    }
    let Some(id) = body.get("id").and_then(Value::as_str).map(str::to_owned) else {
        return refuse(StatusCode::BAD_REQUEST, "bad_acct_cap");
    };
    let cap_val = match body.get("cap_usd") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(v) => match v.as_f64() {
            Some(n) if n.is_finite() && (0.01..=100_000.0).contains(&n) => {
                Some(Some((n * 100.0).round() / 100.0))
            }
            _ => return refuse(StatusCode::BAD_REQUEST, "bad_acct_cap"),
        },
    };
    let reset_spent = match body.get("reset_spent") {
        None => false,
        Some(v) => match v.as_bool() {
            Some(b) => b,
            None => return refuse(StatusCode::BAD_REQUEST, "bad_acct_cap"),
        },
    };
    let ticket = match body.get("ticket") {
        None => None,
        Some(t) => match t.as_str() {
            Some(t) => Some(t.to_owned()),
            None => return refuse(StatusCode::BAD_REQUEST, "bad_acct_cap"),
        },
    };
    let home = match home_or_refuse() {
        Ok(h) => h,
        Err(r) => return *r,
    };
    // the plugin off too: a key is capped before the plugin that would use it is turned on
    let _g = lock();
    let mut book = read_book(&home);
    let Some(acct) = book.account(&id).filter(|a| a.method == "api_key").cloned() else {
        return refuse(StatusCode::CONFLICT, "not_api_key");
    };
    let before = book.key_caps_usd.get(&id).copied();
    let spent = book.spent_at(&id, now());
    let after = cap_val.unwrap_or(before);
    if key_cap_loosens(cap_val, before, spent, reset_spent) {
        let label = book.label(&id);
        let Some((ask, shown)) =
            key_cap_ask(&acct, &label, (before, after), spent, reset_spent, by)
        else {
            return refuse(StatusCode::FORBIDDEN, "window_text_too_long");
        };
        let Some(ticket) = ticket else {
            return asked_with_ticket(&ask, shown).0;
        };
        if !crate::owner_ok::approved_for(&ticket, &ask) {
            return crate::repos::not_approved();
        }
    }
    if let Some(c) = cap_val {
        match c {
            Some(v) => {
                book.key_caps_usd.insert(id.clone(), v);
            }
            None => {
                book.key_caps_usd.remove(&id);
            }
        }
    }
    if reset_spent {
        book.key_spent_usd.remove(&id);
        book.key_spent_month.remove(&id);
    }
    if write_book(&home, &book).is_err() {
        return refuse(StatusCode::INTERNAL_SERVER_ERROR, "book_not_written");
    }
    Json(json!({
        "done": true,
        "id": id,
        "cap_usd": book.key_caps_usd.get(&id).copied(),
        "spent_usd": book.spent_at(&id, now()),
    }))
    .into_response()
}

/// Before starting/restarting `seat_id` (Andy 12-15: the order is the only rule): the seat takes
/// the first account in its order that is not at its limit and usable here, as a new seat does;
/// so once an account ranked higher frees, a seat started again goes back to it. The order is
/// never moved here (only the owner's 存順序 moves it), and a seat already running is not
/// touched. A seat started again with its conversation (`keeps_conversation`: resumed) keeps
/// the account it had while that one is still in its order and not at its limit or disabled
/// (9ad07 (b) 12-15: its conversation stays where it was); a new or cleared seat follows the
/// order. Returns `true` when `seat_id` was bound to a different account.
pub fn account_at_start(seat_id: &str, family_name: &str, keeps_conversation: bool) -> bool {
    if family(family_name).is_none() {
        return false;
    }
    let Some(home) = crate::plugins_page::home_now() else {
        return false;
    };
    let off = relay_unavailable(&home).is_some();
    let _g = lock();
    let mut book = read_book(&home);
    if off {
        // Andy 12-22 「沒開只能用主帳號」: what its owner chose for it is kept, not used
        let moved = back_to_first(&mut book, seat_id, family_name);
        return moved && write_book(&home, &book).is_ok();
    }
    if start_in_book(
        &mut book,
        seat_id,
        family_name,
        now(),
        keeps_conversation,
        |id| usable(&home, id),
    ) {
        let _ = write_book(&home, &book);
        return true;
    }
    false
}

/// No relaying here: `seat_id` starts on its family's first account. The accounts, the order and
/// each seat's chosen account stay in the book for when it is on again. Whether it moved.
pub fn back_to_first(book: &mut Book, seat_id: &str, family_name: &str) -> bool {
    book.waiting.remove(seat_id);
    book.seats
        .remove(seat_id)
        .is_some_and(|id| id != first_id(family_name))
}

/// [`account_at_start`] on a book: `seat_id` bound to the first account of its order not at
/// its limit (usable first, as [`Book::pick_for`]); the order as it was. A seat that
/// `keeps_conversation` stays on its account while that one is in its order, usable and not at
/// its limit or disabled. One found on a key aibd may not take ([`Book::may_take`]: a book from
/// before that rule, or a cap taken off since) goes to another account when one is free; when
/// none is it stays, as aibd stops no seat for this. Whether it moved.
pub fn start_in_book(
    book: &mut Book,
    seat_id: &str,
    family_name: &str,
    now: u64,
    keeps_conversation: bool,
    usable: impl Fn(&str) -> bool,
) -> bool {
    let cur = book
        .seats
        .get(seat_id)
        .cloned()
        .unwrap_or_else(|| first_id(family_name));
    // SPEC A: a seat whose own 算力來源 is free again goes back to it at its start, its
    // conversation carried (only then does a resumed seat change accounts while its own is free)
    let back_to_pin = book.pinned(seat_id).is_some_and(|p| {
        *p != cur && !book.full(p, now) && usable(p) && book.ordered(family_name).contains(p)
    });
    if keeps_conversation
        && !back_to_pin
        && book.may_take(&cur, Some(seat_id))
        && !book.full(&cur, now)
        && usable(&cur)
        && book.ordered_with(family_name, Some(seat_id)).contains(&cur)
    {
        return false;
    }
    match book.pick_for(family_name, Some(seat_id), now, usable) {
        Ok(next) if next != cur => {
            book.seats.insert(seat_id.to_owned(), next);
            true
        }
        _ => false,
    }
}

pub fn seat_env(seat_id: &str) -> Result<Option<(String, String)>, &'static str> {
    let Some(home) = crate::plugins_page::home_now() else {
        return Ok(None);
    };
    let book = read_book(&home);
    let Some(id) = book.seats.get(seat_id) else {
        return Ok(None);
    };
    let Some(f) = id.split(':').next().and_then(family) else {
        return Ok(None);
    };
    if *id == first_id(f.name) {
        return Ok(None);
    }
    if book.account(id).is_none() {
        return Err("no_account");
    }
    let first = first_folder_now(f).ok_or("no_home")?;
    let dir = folder_of(&home, id).ok_or("no_account")?;
    env_for(f, &dir, &first).map(Some)
}

/// r41 M1 (aeb5c VERIFY-r41-f05017fdda; 9ad07 12-17): is `name=value` the account env
/// [`seat_env`] gives `seat_id`, as the book says now: that family's name and that account's
/// folder, nothing else. A queued seat's dequeue ([`crate::sessions`] `regate`) does not judge
/// this one pair at the gate again: aibd set it after the gate (a seat asks for no env), as it
/// does the git names ([`crate::allowlist::seat_set_after_gate`]). Any other value of the same
/// name (another folder, a `HOME` that is not this seat's account) is still judged.
pub fn is_seat_env(seat_id: &str, name: &str, value: &str) -> bool {
    crate::plugins_page::home_now()
        .is_some_and(|home| seat_env_is(&home, &read_book(&home), seat_id, name, value))
}

/// [`is_seat_env`] on a book read.
pub fn seat_env_is(home: &Path, book: &Book, seat_id: &str, name: &str, value: &str) -> bool {
    let Some(id) = book.seats.get(seat_id).map(String::as_str) else {
        return false;
    };
    let Some(f) = id.split(':').next().and_then(family) else {
        return false;
    };
    if id == first_id(f.name) || book.account(id).is_none() {
        return false;
    }
    // a queued seat whose account was disabled, or that is to use the first one now, since it
    // was queued: this pair is no longer its own, and the gate refuses the start
    if book.disabled.contains_key(id) || relay_unavailable(home).is_some() {
        return false;
    }
    let Some(dir) = folder_of(home, id) else {
        return false;
    };
    crate::allowlist::env_name_eq(f.env, name) && dir.to_string_lossy() == value
}

/// [`seat_env`] for one account folder: its guard files checked (made again once when stale).
pub fn env_for(f: &Family, acct: &Path, first: &Path) -> Result<(String, String), &'static str> {
    let g = match guard_of(f, acct, first) {
        Guard::Ok => Guard::Ok,
        _ => relink(f, acct, first),
    };
    if g != Guard::Ok {
        return Err("guard_mismatch");
    }
    Ok((f.env.to_owned(), acct.to_string_lossy().into_owned()))
}

/// The last check before a seat of `family_name` starts (DESIGN-acct-disable §2.2): the account
/// it would run on (the book's, none = the first) is not disabled, the plugin on or off; in a
/// preview on its parent's accounts, nor in the parent's book now (one disabled after the
/// snapshot). `Err(DISABLED)` refuses the start.
pub fn start_gate(seat_id: &str, family_name: &str) -> Result<(), &'static str> {
    if family(family_name).is_none() {
        return Ok(());
    }
    // M1 ②: no home or a book that does not read starts no seat of a relay family
    let home = crate::plugins_page::home_now().ok_or(BOOK_UNREAD)?;
    let parent = parent_home().map(load_book).transpose()?;
    // off, [`account_at_start`] put it on the first account; still on another: not written
    let first = first_id(family_name);
    let elsewhere = |b: &Book| b.seats.get(seat_id).is_some_and(|i| *i != first);
    if relay_unavailable(&home).is_some() && elsewhere(&load_book(&home)?) {
        return Err(BOOK_UNREAD);
    }
    gate_of(&load_book(&home)?, parent.as_ref(), seat_id, family_name)
}

/// [`start_gate`] on the books read.
pub fn gate_of(
    book: &Book,
    parent: Option<&Book>,
    seat_id: &str,
    family_name: &str,
) -> Result<(), &'static str> {
    let id = book
        .seats
        .get(seat_id)
        .cloned()
        .unwrap_or_else(|| first_id(family_name));
    let off = |b: &Book| b.disabled.contains_key(&id);
    if off(book) || parent.is_some_and(off) {
        return Err(DISABLED);
    }
    Ok(())
}

/// Is key account `id`'s key handed out ([`key_main`])? Not when the owner disabled it: a seat
/// running on it gets no key the next time its program asks (DESIGN-acct-disable §2.3).
pub fn key_given(book: &Book, id: &str) -> bool {
    !book.disabled.contains_key(id)
}

/// Why the book of `home` gives no key for `id` (M1 ②): no home or a book that does not read
/// ([`BOOK_UNREAD`]), no such key account in it ([`ACCOUNT_UNKNOWN`], M2), the account
/// disabled ([`DISABLED`]); `None` gives it.
pub fn key_refusal(home: Option<&Path>, id: &str) -> Option<&'static str> {
    match home.map(load_book) {
        None | Some(Err(_)) => Some(BOOK_UNREAD),
        Some(Ok(b)) if !key_account(&b, id) => Some(ACCOUNT_UNKNOWN),
        Some(Ok(b)) if !key_given(&b, id) => Some(DISABLED),
        Some(Ok(_)) => None,
    }
}

/// Why: the book names no Claude key account `id` (afb95 ec66855e07 M2: a home with no book, or
/// one that does not list it, never hands a key out).
pub const ACCOUNT_UNKNOWN: &str = "account_unknown";

/// Does the book list `id` as a Claude key account?
pub fn key_account(book: &Book, id: &str) -> bool {
    book.account(id)
        .is_some_and(|a| a.family == "claude" && a.method == "api_key")
}

/// Every account of `family_name` disabled (the plugin on or off: a disabled account is not
/// run either way).
pub fn all_disabled(family_name: &str) -> bool {
    if family(family_name).is_none() {
        return false;
    }
    let Some(home) = crate::plugins_page::home_now() else {
        return false;
    };
    read_book(&home).all_disabled(family_name)
}

/// Every account of `family_name` at its limit, with the plugin on: the earliest it frees.
pub fn all_full(family_name: &str) -> Option<u64> {
    family(family_name)?;
    let home = crate::plugins_page::home_now()?;
    if !crate::plugins_page::builtin_on(&home, PLUGIN) {
        return None;
    }
    read_book(&home).pick(family_name, now()).err()
}

/// Why [`assign`] did not settle a seat's account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssignError {
    /// Every account of the family is at its limit, until then.
    Full(u64),
    /// Every account of the family is disabled.
    Disabled,
    /// The book could not be written: which account the seat uses is not known.
    Unwritten,
}

/// At a seat's open: which account it uses (written in the book). The plugin off, or a family
/// without accounts: the first one, as today. A book that cannot be written is an error, not the
/// first account said as chosen (council seatacct A, 08de5 11-28).
pub fn assign(seat_id: &str, family_name: &str) -> Result<(), AssignError> {
    let Some(home) = crate::plugins_page::home_now() else {
        return Ok(());
    };
    let on = crate::plugins_page::builtin_on(&home, PLUGIN) && family(family_name).is_some();
    assign_in(&home, on, seat_id, family_name, now())
}

/// [`assign`] in `home`, the plugin `on` or not, at `t`.
fn assign_in(
    home: &Path,
    on: bool,
    seat_id: &str,
    family_name: &str,
    t: u64,
) -> Result<(), AssignError> {
    // nothing written when nothing changes: the plugin off and no book entry for this seat
    if !on && !read_book(home).seats.contains_key(seat_id) {
        return Ok(());
    }
    with_book(home, |b| {
        b.seats.remove(seat_id);
        if !on {
            return Ok(());
        }
        let id = b
            .pick_for(family_name, Some(seat_id), t, |id| usable(home, id))
            .map_err(|until| {
                if b.all_disabled(family_name) {
                    AssignError::Disabled
                } else {
                    AssignError::Full(until)
                }
            })?;
        if id != first_id(family_name) {
            b.seats.insert(seat_id.to_owned(), id);
        }
        Ok(())
    })
    .unwrap_or(Err(AssignError::Unwritten))
}

/// Is a quota `q` ([`crate::usage::quota_of`]) one at its limit, and until when?
pub fn limit_of(q: &Value, now: u64) -> Option<u64> {
    limit_end(q, now).map(|end| end.unwrap_or(now + GUESS_S))
}

/// Is `q` at its limit, and until when it says so itself (`None` in it: it names no time)?
fn limit_end(q: &Value, now: u64) -> Option<Option<u64>> {
    let wins = q["windows"].as_array()?;
    let status_full = q["status"]
        .as_str()
        .is_some_and(|s| matches!(s, "rejected" | "exceeded" | "limited"));
    let full: Vec<&Value> = wins
        .iter()
        .filter(|w| {
            w["used_pct"].as_f64().is_some_and(|p| p >= 100.0)
                || w["status"]
                    .as_str()
                    .is_some_and(|s| matches!(s, "rejected" | "exceeded" | "limited"))
        })
        .collect();
    if full.is_empty() && !status_full {
        return None;
    }
    let pick = if full.is_empty() {
        wins.iter().collect()
    } else {
        full
    };
    Some(
        pick.iter()
            .filter_map(|w| w["resets_at"].as_u64())
            .filter(|r| *r > now)
            .max(),
    )
}

/// How long an account is taken as full when its limit's own words say no time (9ad07 pv22b
/// 1): the account's next reading replaces it ([`reading_in_book`]).
pub const GUESS_S: u64 = 3600;

/// The offset (seconds east of UTC) of a zone a limit's words name: only zones with no summer
/// time, so the offset is the same every day of the year; any other zone is not guessed.
fn zone_offset(name: &str) -> Option<i64> {
    match name.to_ascii_lowercase().as_str() {
        "utc" | "etc/utc" | "gmt" | "etc/gmt" | "z" => Some(0),
        "asia/taipei" | "asia/shanghai" | "asia/hong_kong" | "asia/singapore"
        | "asia/kuala_lumpur" | "asia/manila" => Some(8 * 3600),
        "asia/tokyo" | "asia/seoul" => Some(9 * 3600),
        _ => None,
    }
}

/// Days since 1970-01-01 of a civil date (proleptic Gregorian).
fn days_of(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The civil year of a day count since 1970-01-01.
fn year_of(days: i64) -> i64 {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    yoe + era * 400 + i64::from(m <= 2)
}

/// Leading ASCII digits of `s` (at most `max`) as a number, and the rest.
fn digits(s: &str, max: usize) -> Option<(i64, &str)> {
    let n = s.bytes().take(max).take_while(u8::is_ascii_digit).count();
    if n == 0 {
        return None;
    }
    Some((s[..n].parse().ok()?, &s[n..]))
}

/// `12pm`, `3:30am`, `00:00`: seconds into the day, and the rest.
fn clock(s: &str) -> Option<(i64, &str)> {
    let (h, rest) = digits(s, 2)?;
    let (mi, rest) = match rest.strip_prefix(':') {
        Some(r) => {
            let (mi, r) = digits(r, 2)?;
            (mi, r)
        }
        None => (0, rest),
    };
    let (h, rest) = if let Some(r) = rest.strip_prefix("am") {
        ((1..=12).contains(&h).then_some(h % 12)?, r)
    } else if let Some(r) = rest.strip_prefix("pm") {
        ((1..=12).contains(&h).then_some(h % 12 + 12)?, r)
    } else {
        (h, rest)
    };
    ((0..24).contains(&h) && (0..60).contains(&mi)).then_some((h * 3600 + mi * 60, rest))
}

/// The zone after the time: `(Asia/Taipei)` or a bare word (`UTC.`).
fn zone_after(s: &str) -> Option<i64> {
    let s = s.trim_start();
    let word = match s.strip_prefix('(') {
        Some(r) => &r[..r.find(')')?],
        None => s
            .split(|c: char| c.is_whitespace() || matches!(c, '.' | ',' | ';' | ')'))
            .next()?,
    };
    zone_offset(word.trim())
}

/// Words that say the account's usage is used up (9ad07 12-15, Andy's r40o screenshot), as the
/// programs printed them on this machine: claude "You've hit your weekly limit · resets …" and
/// "… out of usage credits", codex "You've hit your usage limit … try again at …", the API's
/// "… usage limits. You will regain access on …"; agy "Individual quota reached … Resets in …"
/// (measured 1.5.19, [`crate::agy_wire`]); and those of [`USED_UP_SAID`], from the brands' public
/// issue trackers. Narrower than [`is_rate_limit_line`]: a 429, a bad key or a failed login is
/// not a used-up account and keeps its own words.
pub fn is_usage_limit_text(text: &str) -> bool {
    let low = text.to_ascii_lowercase();
    low.contains("hit your weekly limit")
        || low.contains("hit your usage limit")
        || CLAUDE_USED_UP.iter().any(|w| low.contains(w))
        || low.contains("out of usage credits")
        || low.contains("regain access on")
        || low.contains("credit balance is too low")
        || USED_UP_SAID.iter().any(|(_, w)| low.contains(w))
        || low.contains("exceeded your current quota")
}

/// What claude says of an account that is used up, in lower case, beside its weekly limit: each
/// other limit its error reference lists (code.claude.com/docs/en/errors, read 2026-12-23), whole
/// up to the word that ends it, so that an error about some other "session limit" is not one.
/// "Session" is its five-hour window. Its "Opus limit" and "Sonnet limit" are left out on
/// purpose: the account still answers on its other models.
const CLAUDE_USED_UP: [&str; 7] = [
    "hit your limit",
    "hit your session limit",
    "hit your individual usage limit",
    "hit your individual spend limit",
    // its own, its org's, its channel's
    "monthly spend limit",
    "team's shared budget",
    "usage credits ran out",
];

/// What each brand's own program says of an account that is used up, in lower case, and where
/// it was seen. No tool says these, so they count on stderr too ([`own_used_up`]).
const USED_UP_SAID: [(&str, &str); 9] = [
    // pingdotgg/t3code issue 10472 (app-server); codex 0.173.0 run against a test server (dev.to,
    // its-tahir, 2026-12)
    ("codex", "workspace is out of credits"),
    ("codex", "hit your spend cap"),
    ("codex", "the usage limit has been reached"),
    // google-antigravity/antigravity-cli issue 1018
    ("agy", "individual quota reached"),
    // github/copilot-cli issues 730 and 3431: `402 {"error":{"message":"You have no quota",
    // "code":"quota_exceeded"}}`, "Quota exceeded. Upgrade to increase your limit"
    ("copilot", "you have no quota"),
    ("copilot", "quota exceeded. upgrade to increase"),
    ("copilot", "exceeded your premium request allowance"),
    // Pullwright/agent-ops issue 2246 (grok-build's own source): the free limit, a 403's body
    ("grok", "grok build usage limit"),
    ("grok", "run out of credits"),
];

/// Does `line` say in the own words of brand `family_name` that its account is used up?
pub fn own_used_up(family_name: &str, line: &str) -> bool {
    let low = line.to_ascii_lowercase();
    USED_UP_SAID
        .iter()
        .any(|(f, w)| *f == family_name && low.contains(w))
}

/// What the provider refuses an account for, when that is no limit ([`PAYMENT`], [`LOGIN`]):
/// nothing says when it is good again. A used-up account's words are never this.
pub fn trouble_of(line: &str) -> Option<&'static str> {
    if is_usage_limit_text(line) {
        return None;
    }
    let low = line.to_ascii_lowercase();
    let any = |words: &[&str]| words.iter().any(|w| low.contains(w));
    if any(&[
        "payment is past due",
        "use your claude subscription",
        "payment_required",
        "billing_hard_limit",
        "insufficient credits",
        "status 402",
        "http 402",
        "error 402",
    ]) {
        return Some(PAYMENT);
    }
    any(&[
        "invalid x-api-key",
        "invalid_api_key",
        "invalid api key",
        "authentication_failed",
        "authentication_error",
        // agy 1.5.19 (measured); codex (pingdotgg/t3code issue 23720); copilot (GitHub's docs)
        "authentication failed or timed out",
        "access token could not be refreshed",
        "no authentication information found",
        "please run /login",
    ])
    .then_some(LOGIN)
    // the program's own words at the start of its line; a tool's ("You are not logged into …")
    // are about something else
    .or_else(|| {
        low.trim_start()
            .starts_with("not logged in")
            .then_some(LOGIN)
    })
}

/// `line` (in lower case) without words that name a limit of something else than the account.
fn of_the_account(low: &str) -> String {
    low.replace("not your usage limit", "")
        .replace("context limit reached", "")
        .replace("context window limit reached", "")
}

/// A turn that failed with these words will fail again on this account: it marks the account
/// ([`saw_rate_limit`]) and the seat goes on on the next one without a handoff
/// ([`stuck_at_limit`]). One list for both: an account marked while its seat was not counted as
/// stuck left the seat waiting for a handoff it could not write (Andy 12-22).
pub fn stops_account(text: &str) -> bool {
    is_usage_limit_text(text) || is_rate_limit_line(text)
}

/// A seat's turn that failed on its account's limit: the family and the owner's own name of the
/// account its program runs (never a mail address or a folder), and when it frees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitSaid {
    pub family: Option<String>,
    pub label: Option<String>,
    pub resets_at: Option<u64>,
    /// [`PAYMENT`] or [`LOGIN`] when it is no limit ([`trouble_of`]).
    pub trouble: Option<&'static str>,
    /// Why no relay moves the seat ([`relay_unavailable`]); `None`: one may.
    pub relay_off: Option<&'static str>,
}

/// [`LimitSaid`] of `why` (a failed turn's reason) for `seat_id`; `None` when it is not a
/// used-up account ([`is_usage_limit_text`]) nor one in trouble ([`trouble_of`]). The account is the one the seat's program started
/// with ([`started_with`]); not known (no account-relay book, an older start): no family, no
/// name.
pub fn usage_limit_of(seat_id: &str, why: &str, now: u64) -> Option<LimitSaid> {
    let trouble = trouble_of(why);
    if trouble.is_none() && !is_usage_limit_text(why) {
        return None;
    }
    let id = running()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(seat_id)
        .cloned();
    let label = match (&id, crate::plugins_page::home_now()) {
        (Some(id), Some(home)) => Some(read_book(&home).label(id)),
        _ => None,
    };
    Some(LimitSaid {
        family: id
            .as_deref()
            .and_then(|i| i.split(':').next())
            .map(str::to_owned),
        label,
        resets_at: reset_from_text(why, now),
        trouble,
        relay_off: crate::plugins_page::home_now()
            .as_deref()
            .and_then(relay_unavailable),
    })
}

/// When a limit's own words say it frees (Unix seconds, after `now`), read from the CLI's or the
/// API's sentence (9ad07 pv22b 1): `resets 12pm (Asia/Taipei)`, `resets 3:30am (UTC)`,
/// `resets Dec 18, 8pm (Asia/Taipei)`, `resets Dec 18 at 8pm (…)`, `regain access on
/// 2027-01-01 at 00:00 UTC`. A zone not in [`zone_offset`], or none: `None`, never guessed.
pub fn reset_from_text(line: &str, now: u64) -> Option<u64> {
    let low = line.to_ascii_lowercase();
    let now_i = i64::try_from(now).ok()?;
    let at = if let Some(i) = low.find("regain access on ") {
        let s = &low[i + "regain access on ".len()..];
        let (y, s) = digits(s, 4)?;
        let (m, s) = digits(s.strip_prefix('-')?, 2)?;
        let (d, s) = digits(s.strip_prefix('-')?, 2)?;
        if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
            return None;
        }
        let s = s.trim_start();
        let s = s.strip_prefix("at ").unwrap_or(s);
        let (secs, s) = clock(s.trim_start())?;
        days_of(y, m, d) * 86_400 + secs - zone_after(s)?
    } else {
        let i = low.find("resets ")?;
        let s = low[i + "resets ".len()..].trim_start();
        const MONTHS: [&str; 12] = [
            "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
        ];
        let month = MONTHS
            .iter()
            .position(|m| s.starts_with(m))
            .and_then(|p| i64::try_from(p).ok());
        match month {
            Some(m0) => {
                let s = s.trim_start_matches(|c: char| c.is_ascii_alphabetic());
                let (d, s) = digits(s.trim_start(), 2)?;
                if !(1..=31).contains(&d) {
                    return None;
                }
                let s = s.trim_start_matches(',').trim_start();
                let s = s.strip_prefix("at ").unwrap_or(s);
                let (secs, s) = clock(s.trim_start())?;
                let off = zone_after(s)?;
                let year = year_of((now_i + off).div_euclid(86_400));
                let at = |y| days_of(y, m0 + 1, d) * 86_400 + secs - off;
                // a date already a day past is next year's (`resets Jan 2` said on Dec 31)
                if at(year) + 86_400 < now_i {
                    at(year + 1)
                } else {
                    at(year)
                }
            }
            None => {
                let (secs, s) = clock(s)?;
                let off = zone_after(s)?;
                let today = (now_i + off).div_euclid(86_400) * 86_400 - off;
                if today + secs > now_i {
                    today + secs
                } else {
                    today + secs + 86_400
                }
            }
        }
    };
    // afb95 pv22b N2: a time said far ahead is held to RESET_MAX_S (a limit is never kept
    // for years on one sentence)
    u64::try_from(at)
        .ok()
        .filter(|t| *t > now)
        .map(|t| t.min(now.saturating_add(RESET_MAX_S)))
}

/// The furthest a limit's words may put its end: 40 days.
pub const RESET_MAX_S: u64 = 40 * 86_400;

/// The quota a limit's words say ([`saw_rate_limit`]): at its limit, until the time they say
/// (none read: [`GUESS_S`], replaced by the account's next reading). `said` marks it as words,
/// not a reading: it never shows as the account's usage and never frees an account.
pub fn limit_said(line: &str, now: u64) -> Value {
    if let Some(kind) = trouble_of(line) {
        return json!({"status": "limited", "windows": [], "said": true, "trouble": kind});
    }
    let mut w = json!({"status": "limited"});
    if let Some(r) = reset_from_text(line, now) {
        w["resets_at"] = json!(r);
    } else if let Some(after) = crate::agy_wire::resets_in(line) {
        w["resets_at"] = json!(now.saturating_add(after));
    }
    json!({"status": "limited", "windows": [w], "said": true,
        "used_up": is_usage_limit_text(line)})
}

/// A quota `q` seen for account `id` from `seat`, put in the book: at its limit ⇒ until the time
/// it says (replacing what was kept, a guess or not) and the seat waits; a reading not at its
/// limit ⇒ the account is free again. Words ([`limit_said`]) never free one; words of trouble
/// ([`trouble_of`]) are kept as that, with no time. Whether the book changed.
pub fn reading_in_book(b: &mut Book, id: &str, seat: &str, q: &Value, t: u64) -> bool {
    if let Some(kind) = [PAYMENT, LOGIN]
        .into_iter()
        .find(|k| q["trouble"].as_str() == Some(k))
    {
        // the same turn says it more than once; a later one counts ([`Trouble::times`])
        let last = b.trouble.get(id).filter(|x| x.kind == kind);
        let again = last.is_some_and(|x| x.seat.as_deref() == Some(seat) && t < x.at + SAME_TURN_S);
        let stands = b.trouble_at(id, t).is_some_and(|x| x.kind == kind);
        let same = stands && (kind != LOGIN || again) && b.waiting.contains_key(seat);
        if !same {
            let times = last.map_or(1, |x| x.times.saturating_add(u32::from(!again)));
            let kind = kind.to_owned();
            let seat_said = Some(seat.to_owned());
            let x = Trouble {
                kind,
                at: t,
                times,
                seat: seat_said,
            };
            b.trouble.insert(id.to_owned(), x);
            b.waiting.entry(seat.to_owned()).or_insert(t);
        }
        return !same;
    }
    match limit_of(q, t) {
        Some(until) => {
            // what names no time never shortens the end that is known
            let guess = limit_end(q, t) == Some(None);
            let known = b.limits.get(id).map_or(0, |l| l.until);
            let mut until = if guess { until.max(known) } else { until };
            let last = b.said_used_up.get(id).copied().unwrap_or(0);
            // (an end further off than a guess, and not ours, was named: it stands)
            let named = known > t + GUESS_S && known != last;
            let used_up = q["used_up"].as_bool() == Some(true) && !named;
            if guess && used_up && !keeps_going(Some(id)) {
                // used up again within the hour after it was last taken so: not tried every
                // hour, or its seats would go round their accounts all day, each time in a new
                // conversation
                if (last..last.saturating_add(GUESS_S)).contains(&t) {
                    until = until.max(t + TROUBLE_RETRY_S);
                } else {
                    until = until.max(last);
                }
                b.said_used_up.insert(id.to_owned(), until);
            }
            let same =
                b.limits.get(id).is_some_and(|l| l.until == until) && b.waiting.contains_key(seat);
            b.limits.insert(id.to_owned(), Limit { until });
            b.waiting.entry(seat.to_owned()).or_insert(t);
            !same
        }
        None => {
            let reading = q["said"].as_bool() != Some(true)
                && q["windows"].as_array().is_some_and(|w| !w.is_empty());
            if !reading {
                return false;
            }
            let limited = b.limits.remove(id).is_some();
            b.trouble.remove(id).is_some() || limited
        }
    }
}

/// [`reading_in_book`] while nothing is relayed: kept, and `seat` not put on the waiting list.
fn reading_kept(b: &mut Book, id: &str, seat: &str, q: &Value, t: u64) {
    let waited = b.waiting.contains_key(seat);
    reading_in_book(b, id, seat, q, t);
    if !waited {
        b.waiting.remove(seat);
    }
}

/// The account each seat's running program was started with, by seat id (9ad07 pv22b C): the
/// book's `seats` is the account a seat goes on with *next* and moves (a relay, a promote, a
/// reclaim) while the program keeps the folder it started with, so what the program says is
/// put on this one.
fn running() -> &'static std::sync::Mutex<BTreeMap<String, String>> {
    static R: std::sync::OnceLock<std::sync::Mutex<BTreeMap<String, String>>> =
        std::sync::OnceLock::new();
    R.get_or_init(Default::default)
}

/// The account of `f` that `env` (a program's environment) runs: the one whose folder is its
/// `f.env`; else the first.
pub fn account_of_env(home: &Path, b: &Book, f: &Family, env: &[(String, String)]) -> String {
    if let Some((_, v)) = env.iter().rev().find(|(k, _)| k == f.env) {
        let p = Path::new(v);
        if let Some(a) = b
            .accounts
            .iter()
            .filter(|a| a.family == f.name)
            .find(|a| folder_of(home, &a.id).as_deref() == Some(p))
        {
            return a.id.clone();
        }
    }
    first_id(f.name)
}

/// A seat's program started with `env`: what it says from now on is its account's (the one
/// returned, said in `account.started`).
pub fn started_with(seat_id: &str, family_name: &str, env: &[(String, String)]) -> Option<String> {
    let (Some(f), Some(home)) = (family(family_name), crate::plugins_page::home_now()) else {
        return None;
    };
    let id = account_of_env(&home, &read_book(&home), f, env);
    running()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(seat_id.to_owned(), id.clone());
    // a new program's running total of cost starts again
    spent_seen()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(seat_id);
    Some(id)
}

/// The account `seat` runs now: the one its program started with when aibd saw it start (of
/// this family), else the book's, else the first.
pub fn in_use_of(run: Option<&str>, b: &Book, seat: &str, family_name: &str) -> String {
    let fam = format!("{family_name}:");
    run.filter(|id| id.starts_with(&fam))
        .map(str::to_owned)
        .or_else(|| b.seats.get(seat).cloned())
        .unwrap_or_else(|| first_id(family_name))
}

/// The account `seat` runs, when known: its program's start as aibd saw it, else the book's.
fn known_in_use(b: &Book, seat: &str) -> Option<String> {
    running()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(seat)
        .cloned()
        .or_else(|| b.seats.get(seat).cloned())
}

/// The account `seat`'s program runs now, as a turn says it (DESIGN-turn-usage §2):
/// `{id, label, method, key_last4}`; none when aibd does not know which.
pub fn turn_account(seat: &str) -> Option<Value> {
    let home = crate::plugins_page::home_now()?;
    let book = read_book(&home);
    let id = known_in_use(&book, seat)?;
    Some(account_said(&book, &id))
}

/// The code of the account `seat` runs on now ([`turn_account`]'s `id`; r46 afb95 M1: taken when
/// the seat's program starts). Never a token, a path or a label.
pub fn seat_account_id(seat: &str) -> Option<String> {
    turn_account(seat).and_then(|a| a["id"].as_str().map(str::to_owned))
}

/// The label the book shows for account `id` (r46 `models_of`: the page gets the label only).
pub fn label_of(id: &str) -> Option<String> {
    let home = crate::plugins_page::home_now()?;
    let book = read_book(&home);
    book.account(id)?;
    Some(book.label(id))
}

/// [`turn_account`]'s words for account `id` of `book`.
fn account_said(book: &Book, id: &str) -> Value {
    let a = book.account(id);
    json!({
        "id": id,
        "label": book.label(id),
        "label_kind": book.label_kind(id),
        "method": a.map_or("oauth", |a| a.method.as_str()),
        "key_last4": a.and_then(|a| a.key_last4.clone()),
    })
}

/// [`in_use_of`] with this aibd's own record of the seat's start.
pub fn in_use(b: &Book, seat: &str, family_name: &str) -> String {
    let run = running()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(seat)
        .cloned();
    in_use_of(run.as_deref(), b, seat, family_name)
}

/// Each account's last quota windows, as its own seats said them (since aibd started).
fn seen() -> &'static std::sync::Mutex<BTreeMap<String, Value>> {
    static S: std::sync::OnceLock<std::sync::Mutex<BTreeMap<String, Value>>> =
        std::sync::OnceLock::new();
    S.get_or_init(Default::default)
}

/// The usage rows `acct_list` shows, by account id: each account only what its own seats said (no
/// seat yet: none). Plugin off, a family none of whose accounts has a reading of its own: the
/// first account shows the family's row (with one, that row may be another account's).
pub fn usage_rows(on: bool, brands: &Value, by_account: &BTreeMap<String, Value>) -> Value {
    let mut out = serde_json::Map::new();
    for (id, w) in by_account {
        out.insert(id.clone(), w.clone());
    }
    if !on {
        for b in aib_seatopen::AIB2_BRANDS {
            if by_account.keys().any(|id| id.split(':').next() == Some(*b)) {
                continue;
            }
            if let Some(w) = brands[*b]["quota"]["windows"].as_array() {
                out.insert(first_id(b), Value::Array(w.clone()));
            }
        }
    }
    Value::Object(out)
}

/// Detect rate-limit / quota-exceeded errors in CLI output or stderr (for Grok, Copilot, Agy),
/// and an account the provider refuses for its payment or its login ([`trouble_of`]).
pub fn is_rate_limit_line(line: &str) -> bool {
    if trouble_of(line).is_some() {
        return true;
    }
    if is_usage_limit_text(line) {
        return true;
    }
    let low = of_the_account(&line.to_ascii_lowercase());
    low.contains("rate limit")
        || low.contains("rate_limit")
        || low.contains("too many requests")
        || low.contains("quota exceeded")
        || low.contains("resource_exhausted")
        || low.contains("usage limit")
        || low.contains("limit reached")
        || low.contains("hit your weekly limit")
        || low.contains("hit your limit")
        || low.contains("out of usage credits")
        || low.contains("credit balance is too low")
        || low.contains("insufficient_quota")
        || low.contains("exceeded your current quota")
        || low.contains("status 429")
        || low.contains("http 429")
        || low.contains("error 429")
        || low.contains("429 too many")
}

/// Record a CLI rate-limit / quota-exceeded error for `seat_id` / `family_name` so `account_relay`
/// marks the account the seat runs limited until the time the error says ([`limit_said`]; none
/// said: [`GUESS_S`], replaced by the account's next reading) and relays to the next account.
pub fn saw_rate_limit(seat_id: Option<&str>, family_name: &str, line: &str) {
    if !is_rate_limit_line(line) {
        return;
    }
    if let Some(seat) = seat_id {
        said_in_turn(seat, line);
    }
    saw_quota(seat_id, family_name, &limit_said(line, now()));
}

/// What each seat's program itself said of its account in the turn now running, when that line
/// is not its result (copilot says why on one line and ends with an empty result): read at the
/// turn's end ([`turn_ended`]).
fn turn_words() -> &'static std::sync::Mutex<BTreeMap<String, String>> {
    static M: std::sync::Mutex<BTreeMap<String, String>> = std::sync::Mutex::new(BTreeMap::new());
    &M
}

/// `line` is kept for the end of `seat_id`'s turn; words of a used-up account stay before any
/// other.
fn said_in_turn(seat_id: &str, line: &str) {
    let mut m = turn_words()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if !m.get(seat_id).is_some_and(|had| is_usage_limit_text(had)) {
        m.insert(seat_id.to_owned(), line.to_owned());
    }
}

/// A turn of `seat_id` begins, or the seat is stopped: what was said before is not of it.
pub fn turn_begins(seat_id: &str) {
    turn_words()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(seat_id);
}

/// Does a line of a program's stderr say a limit? Its tools and helpers print there too, so a
/// login or a payment refused is not read from it (the turn's own result says those).
pub fn stderr_limit(line: &str) -> bool {
    trouble_of(line).is_none() && is_rate_limit_line(line)
}

/// The quota a limit on stderr (`line`) of a program started on account `by` says. An account at
/// its limit already keeps its end (the turn's own result said until when, and stderr's guess
/// would shorten it), and its seat waits all the same; none when the seat is on another account
/// (`on`) by now.
fn stderr_said(b: &Book, by: &str, on: Option<&str>, line: &str, t: u64) -> Option<Value> {
    if on != Some(by) {
        return None;
    }
    Some(match b.limits.get(by).filter(|l| l.until > t) {
        Some(l) if !is_usage_limit_text(line) => json!({"status": "limited", "said": true,
            "windows": [{"status": "limited", "resets_at": l.until}]}),
        // (the brand's own words: [`reading_in_book`] keeps a longer end by itself)
        _ => limit_said(line, t),
    })
}

/// What a limit on a program's stderr says of its account: the brand's own words as they are;
/// any other line may be a tool's, so it names no time of this account's and never says that it
/// is used up.
fn stderr_words<'a>(family_name: &str, line: &'a str) -> &'a str {
    if own_used_up(family_name, line) {
        line
    } else {
        "429 too many requests"
    }
}

/// [`saw_rate_limit`] of a line of a failed turn's stderr ([`stderr_limit`]), said by a program
/// started on account `by` ([`crate::turn_wire`]); nothing is in a turn that went well.
pub fn saw_rate_limit_stderr(
    seat_id: Option<&str>,
    family_name: &str,
    by: Option<&str>,
    line: &str,
) {
    #[cfg(test)]
    stderr_marks().extend(seat_id.map(str::to_owned));
    let t = now();
    let own = own_used_up(family_name, line);
    let line = stderr_words(family_name, line);
    let q = match (crate::plugins_page::home_now(), by, seat_id) {
        (Some(home), Some(by), Some(seat)) => {
            let b = read_book(&home);
            stderr_said(&b, by, known_in_use(&b, seat).as_deref(), line, t)
        }
        _ => Some(limit_said(line, t)),
    };
    let Some(q) = q else {
        return;
    };
    // the seat goes on only for the brand's own words, or on an account known to be used up
    // before this line: a tool prints there too, and a seat of these brands begins anew elsewhere
    let far = |seat: &str| {
        crate::plugins_page::home_now().is_some_and(|home| {
            by.is_some_and(|by| used_up_for_long(&read_book(&home), by, t)) && !person_stopped(seat)
        })
    };
    let goes = seat_id.filter(|seat| own || far(seat));
    if let Some(seat) = goes {
        said_in_turn(seat, line);
    }
    saw_quota(seat_id, family_name, &q);
    // the turn's result may be out already
    if let Some(seat) = goes {
        let at = crate::sessions::now_rfc3339();
        limit_failed()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(seat.to_owned(), at);
    }
}

/// Is account `id` known to be at its limit for longer than a guess ([`GUESS_S`]) holds?
fn used_up_for_long(b: &Book, id: &str, t: u64) -> bool {
    b.limits.get(id).is_some_and(|l| l.until > t + GUESS_S)
}

/// The seats whose stderr marked their account ([`saw_rate_limit_stderr`]).
#[cfg(test)]
fn stderr_marks() -> std::sync::MutexGuard<'static, std::collections::BTreeSet<String>> {
    static M: std::sync::Mutex<std::collections::BTreeSet<String>> =
        std::sync::Mutex::new(std::collections::BTreeSet::new());
    M.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Did `seat_id`'s stderr mark its account?
#[cfg(test)]
pub fn stderr_marked(seat_id: &str) -> bool {
    stderr_marks().contains(seat_id)
}

/// Record probed quota windows for a specific account id (e.g. secondary Antigravity accounts).
pub fn record_seen_usage(account_id: &str, rows: Vec<Value>) {
    if rows.is_empty() {
        return;
    }
    seen()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(account_id.to_owned(), Value::Array(rows));
}

/// Variant of [`saw_rate_limit`] when only `seat_id` is known: the family of the account its
/// program started with, else of the book's, else of the seat's own record (a seat on its
/// family's first account has no book entry).
pub fn saw_rate_limit_seat(seat_id: &str, line: &str) {
    if !is_rate_limit_line(line) {
        return;
    }
    let Some(home) = crate::plugins_page::home_now() else {
        return;
    };
    if let Some(fam) = known_in_use(&read_book(&home), seat_id)
        .and_then(|id| id.split(':').next().map(str::to_owned))
        .or_else(|| family_of_record(seat_id))
    {
        saw_rate_limit(Some(seat_id), &fam, line);
    }
}

/// The relay family of `seat_id` as the store has it.
fn family_of_record(seat_id: &str) -> Option<String> {
    let (st, _) = state_slot().get()?;
    let meta = st.store.seat_meta(seat_id).ok().flatten()?;
    family(&meta.provider).map(|f| f.name.to_owned())
}

/// `seat_id`'s turn went well: the account it runs is in no trouble ([`Book::trouble`]).
fn trouble_over(home: &Path, seat_id: &str) {
    let book = read_book(home);
    if book.trouble.is_empty() {
        return;
    }
    if let Some(id) = known_in_use(&book, seat_id).filter(|id| book.trouble.contains_key(id)) {
        let _ = with_book(home, |b| b.trouble.remove(&id));
    }
}

/// Account `id` is one to try again now: its trouble, and an end that was only taken from its
/// words ([`Book::said_used_up`]); one that was named stands.
fn tried_anew(b: &mut Book, id: &str) {
    b.trouble.remove(id);
    let taken = b.said_used_up.remove(id);
    if taken.is_some_and(|until| b.limits.get(id).is_some_and(|l| l.until == until)) {
        b.limits.remove(id);
    }
}

/// The owner signed account `id` (none: the family's first) in again: it may be used again.
pub fn signed_in_again(family_name: &str, id: Option<&str>) {
    let Some(home) = crate::plugins_page::home_now() else {
        return;
    };
    let id = id.map_or_else(|| first_id(family_name), str::to_owned);
    let b = read_book(&home);
    if b.trouble.contains_key(&id) || b.said_used_up.contains_key(&id) {
        let _ = with_book(&home, |b| tried_anew(b, &id));
    }
}

/// A seat said its account's quota (`usage::apply`), put on the account the seat's program runs
/// ([`in_use`], 9ad07 pv22b C): at its limit ⇒ written so new seats skip it, until the time it
/// says, and the seat is marked to relay; a reading not at its limit frees the account
/// ([`reading_in_book`]).
pub fn saw_quota(seat_id: Option<&str>, family_name: &str, q: &Value) {
    let (Some(seat), Some(_)) = (seat_id, family(family_name)) else {
        return;
    };
    let Some(home) = crate::plugins_page::home_now() else {
        return;
    };
    let t = now();
    let mut probe = read_book(&home);
    let id = in_use(&probe, seat, family_name);
    // words are not a reading: they never show as the account's usage
    if let (Some(w), false) = (q["windows"].as_array(), q["said"].as_bool() == Some(true)) {
        seen()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(id.clone(), Value::Array(w.clone()));
        // 9ad07 12-15 A: kept under this account, with when it was seen
        crate::account_usage::seen_for(family_name, &id, q);
    }
    // off: what the account said is shown and kept (the seats stopped by it go on once the
    // plugin is on: [`start_recompute`]), and nothing is moved for it now
    if relay_unavailable(&home).is_some() {
        if limit_of(q, t).is_some() || q["trouble"].is_string() || probe.full(&id, t) {
            let _ = with_book(&home, |b| reading_kept(b, &id, seat, q, t));
        }
        return;
    }
    // nothing written when nothing changes (a reading comes with every turn)
    if !reading_in_book(&mut probe, &id, seat, q, t) {
        return;
    }
    let _ = with_book(&home, |b| reading_in_book(b, &id, seat, q, t));
    if limit_of(q, t).is_some() {
        chain_saw_limit(&home, seat, &id);
        ensure_started(None);
    }
}

/// How a relay went on: after a handoff (a new conversation reads it), or §2A's rejoin of the
/// same conversation with no handoff. Said in the `account.relay` event and in the book's
/// `last_relay` (9ad07 12-15: the page's 「HH:MM 從 A 換到 B」 line).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelayHow {
    Handoff,
    Rejoined,
    /// its account disabled, the page's 「停完直接換下一個帳號接續」 ticked (afb95
    /// REVIEW-acct-disable-r1-3q §1)
    Disabled,
    /// the person's 「現在就換」 ([`switch_now`])
    Chosen,
}

impl RelayHow {
    pub fn word(self) -> &'static str {
        match self {
            RelayHow::Handoff => "handoff",
            RelayHow::Rejoined => "rejoined",
            RelayHow::Disabled => "disabled",
            RelayHow::Chosen => "chosen",
        }
    }

    /// The page's words for it; nothing for a handoff (the line says enough).
    pub fn said(self, to_label: &str) -> Option<String> {
        match self {
            RelayHow::Handoff => None,
            RelayHow::Rejoined => Some(rejoin_said(to_label)),
            RelayHow::Disabled => Some(disable_rejoin_said(to_label)),
            RelayHow::Chosen => Some(format!("你選的，換到 {to_label}")),
        }
    }
}

/// The relay of one seat that is waiting (`等接替`): which account it goes on with, written in
/// the book with the time and how; `None` when it may not relay now (A4) or nothing is free.
pub fn relay_pick(
    home: &Path,
    seat: &str,
    family_name: &str,
    how: RelayHow,
    t: u64,
) -> Option<(String, String, &'static str)> {
    let chain = chain_of(home, seat);
    with_book(home, |b| {
        // DESIGN-auto-relay r5 F3: a relay whose first turn bounced off the next account's limit
        // is not a relay; the 10-minute guard is for real loops only
        if !chain_may_relay(chain.as_ref(), may_relay(b, seat, t)) {
            return None;
        }
        // the account the seat's program runs (9ad07 pv22b C), not the book's next one
        let from = in_use(b, seat, family_name);
        // a seat given an account by share_out goes there while it is still free (9ad07
        // q_f75c7f9b ④); else the next free one, with no new countdown
        let given = targets()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(seat)
            .filter(|id| *id != from && !b.full(id, t) && usable(home, id))
            .filter(|id| b.may_take(id, Some(seat)))
            // (one that refused it in this chain already is not gone back to)
            .filter(|id| !chain.as_ref().is_some_and(|c| c.tried.contains(id)));
        let to = match given {
            Some(id) => id,
            None => pick_in_chain(b, family_name, seat, &from, t, chain.as_ref(), &|id| {
                usable(home, id)
            })?,
        };
        let direction = relay_direction(&b.ordered_with(family_name, Some(seat)), &from, &to);
        if to == first_id(family_name) {
            b.seats.remove(seat);
        } else {
            b.seats.insert(seat.to_owned(), to.clone());
        }
        b.relayed.insert(seat.to_owned(), t);
        b.waiting.remove(seat);
        chain_picked(home, seat, &from, &to);
        let (fl, tl) = (b.label(&from), b.label(&to));
        let (fk, tk) = (b.label_kind(&from), b.label_kind(&to));
        b.last_relay.insert(
            family_name.to_owned(),
            json!({"from_label": fl, "to_label": tl, "from_label_kind": fk, "to_label_kind": tk,
                "seat": seat, "at": t,
                "direction": direction, "how": how.word(), "said": how.said(&tl)}),
        );
        Some((fl, tl, direction))
    })
    .ok()
    .flatten()
}

/// [`relay_pick`] with the plugin off, where a seat starts on the first account and on no other:
/// that one, unless it is disabled or the one the seat leaves.
fn first_while_off(
    home: &Path,
    seat: &str,
    family_name: &str,
) -> Option<(String, String, &'static str)> {
    let first = first_id(family_name);
    with_book(home, |b| {
        let from = in_use(b, seat, family_name);
        if from == first || b.disabled.contains_key(&first) {
            return None;
        }
        back_to_first(b, seat, family_name);
        let direction = relay_direction(&b.ordered(family_name), &from, &first);
        Some((b.label(&from), b.label(&first), direction))
    })
    .ok()
    .flatten()
}

// ---- a seat's relay chain (DESIGN-auto-relay r5 F3, afb95 app. 4 L2) ----

/// The relays of one seat from one limit until a turn works: the accounts tried, the account it
/// went to last, and whether that one bounced (its first turn failed on its own limit). Kept in
/// memory: a restart starts a new chain.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chain {
    pub tried: std::collections::BTreeSet<String>,
    pub last_to: Option<String>,
    pub bounced: bool,
}

fn chains() -> &'static std::sync::Mutex<BTreeMap<String, (u64, Chain)>> {
    static C: std::sync::OnceLock<std::sync::Mutex<BTreeMap<String, (u64, Chain)>>> =
        std::sync::OnceLock::new();
    C.get_or_init(Default::default)
}

/// A chain is the seat's in this AIB home (tests and a preview's home never share one).
fn chain_key(home: &Path, seat: &str) -> String {
    format!("{}|{seat}", home.display())
}

/// A chain left with no turn for longer than this is over (a seat that sat idle since).
pub const CHAIN_MAX_S: u64 = 3600;

fn chain_of(home: &Path, seat: &str) -> Option<Chain> {
    let mut m = chains()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let key = chain_key(home, seat);
    if m.get(&key)
        .is_some_and(|(at, _)| now().saturating_sub(*at) > CHAIN_MAX_S)
    {
        m.remove(&key);
    }
    m.get(&key).map(|(_, c)| c.clone())
}

/// The next account for `seat` from `from`: free now, usable, and not tried yet in its chain
/// (afb95 app. 4 L2: each account at most once in one chain).
pub fn pick_in_chain(
    b: &Book,
    family_name: &str,
    seat: &str,
    from: &str,
    t: u64,
    chain: Option<&Chain>,
    usable: &dyn Fn(&str) -> bool,
) -> Option<String> {
    let tried = |id: &str| chain.is_some_and(|c| c.tried.contains(id));
    b.relay_to(family_name, seat, from, t, |id| usable(id) && !tried(id))
}

/// May the seat relay now: once in [`RELAY_EVERY_S`] (`may`), or at once when its last relay
/// bounced.
pub fn chain_may_relay(c: Option<&Chain>, may: bool) -> bool {
    may || c.is_some_and(|c| c.bounced)
}

/// A relay from `from` to `to` was made: both are tried in this chain.
pub fn chain_after_pick(c: &mut Chain, from: &str, to: &str) {
    c.tried.insert(from.to_owned());
    c.tried.insert(to.to_owned());
    c.last_to = Some(to.to_owned());
    c.bounced = false;
}

/// The seat's account `id` was seen at its limit: when it is the one the chain just went to,
/// that relay bounced.
pub fn chain_after_limit(c: &mut Chain, id: &str) {
    if c.last_to.as_deref() == Some(id) {
        c.bounced = true;
    }
}

fn chain_picked(home: &Path, seat: &str, from: &str, to: &str) {
    let mut m = chains()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let e = m.entry(chain_key(home, seat)).or_default();
    e.0 = now();
    chain_after_pick(&mut e.1, from, to);
}

fn chain_saw_limit(home: &Path, seat: &str, id: &str) {
    if let Some((_, c)) = chains()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get_mut(&chain_key(home, seat))
    {
        chain_after_limit(c, id);
    }
}

fn chain_end(home: &Path, seat: &str) {
    chains()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(&chain_key(home, seat));
}

// ---- F1: idle seats move when the accounts change (DESIGN-auto-relay r5) ----

/// Seats put on the waiting list by a change of the book, not by a turn of their own: they go
/// on in the same conversation on the next account (as a seat stuck at its limit does), only
/// while not in a turn.
fn book_moves() -> &'static std::sync::Mutex<std::collections::BTreeSet<String>> {
    static M: std::sync::OnceLock<std::sync::Mutex<std::collections::BTreeSet<String>>> =
        std::sync::OnceLock::new();
    M.get_or_init(Default::default)
}

fn book_moved(seat: &str) -> bool {
    book_moves()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .contains(seat)
}

/// `seat_id` went on on its next account: its book move is over, and whether it had one. Part
/// of "once": while the entry is there a seat not in a turn counts as stuck ([`relay_one`]) and
/// would go on again with no handoff (afb95 REVIEW-NOTE-rj8-fix r2 M1).
fn book_move_done(seat_id: &str) -> bool {
    refused_moves()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(seat_id);
    let mut moved = book_moves()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    moved.remove(seat_id)
}

/// The running seats that should move now: not in a turn, of a relay family, the account they
/// run is full, and another of their order is free and not disabled.
pub fn seats_to_move(
    b: &Book,
    live: &[(String, String, bool)],
    t: u64,
    in_use_of_seat: &dyn Fn(&str, &str) -> String,
    usable: &dyn Fn(&str) -> bool,
) -> Vec<String> {
    let mut out = Vec::new();
    for (seat, fam, in_turn) in live {
        if *in_turn || b.waiting.contains_key(seat) {
            continue;
        }
        let cur = in_use_of_seat(seat, fam);
        if !b.full(&cur, t) {
            continue;
        }
        // a login refused once, to another seat: this one has not been refused
        // (nor does that one, when it would have to begin a new conversation elsewhere)
        let not_to_it =
            |x: &Trouble| x.unsure() && (x.seat.as_ref() != Some(seat) || !keeps_conversation(fam));
        if !b.used_up(&cur, t) && b.trouble_at(&cur, t).is_some_and(not_to_it) {
            continue;
        }
        if !b.free_for(fam, seat, &cur, t, usable).is_empty() {
            out.push(seat.clone());
        }
    }
    out
}

/// [`seats_to_move`] with the seats aibd found on the waiting list when it started
/// ([`crate::relay_wait::Carried`]) looked at as if they were not on it. Both looks of
/// [`start_recompute`] ask here: with only the first one, a countdown would be shown over and
/// over and nothing would move (aeb5c r3 L2).
pub fn seats_movable(
    b: &Book,
    carried: &std::collections::BTreeSet<String>,
    live: &[(String, String, bool)],
    t: u64,
    in_use_of_seat: &dyn Fn(&str, &str) -> String,
    usable: &dyn Fn(&str) -> bool,
) -> Vec<String> {
    let mut seen = b.clone();
    seen.waiting.retain(|s, _| !carried.contains(s));
    // a limit that is over within the hour (a guess, too) costs an idle seat less than the new
    // conversation it would begin elsewhere; one that was refused itself is `carried`
    let waits_it_out = |seat: &String| {
        live.iter()
            .find(|(s, _, _)| s == seat)
            .is_some_and(|(_, fam, _)| {
                let cur = in_use_of_seat(seat, fam);
                !keeps_conversation(fam)
                    && !b.disabled.contains_key(&cur)
                    && !b.cap_reached_at(&cur, t)
                    && b.trouble_at(&cur, t).is_none()
                    && !used_up_for_long(b, &cur, t)
            })
    };
    let mut out = seats_to_move(&seen, live, t, in_use_of_seat, usable);
    out.retain(|s| carried.contains(s) || !waits_it_out(s));
    out
}

/// The seats that count as [`crate::relay_wait::Carried`] with no mark there, of brands that
/// begin anew elsewhere: one refused on its account while nothing was relayed (it is on no
/// list), and one that waits out a short refusal while its account turned out to be full for
/// hours. `failed`: its last turn failed on its account ([`limit_failed_at`]); on the list too,
/// [`relay_one`] has it. `goes`: its countdown is over already, or it waits for work of its own
/// (the cap's, [`cap_look`]): shown no second one.
fn counted_too(
    b: &Book,
    live: &[(String, String, bool)],
    t: u64,
    in_use_of_seat: &dyn Fn(&str, &str) -> String,
    failed: &dyn Fn(&str) -> bool,
    goes: &dyn Fn(&str) -> bool,
) -> std::collections::BTreeSet<String> {
    live.iter()
        .filter(|(seat, fam, _)| !keeps_conversation(fam) && !goes(seat))
        .filter(
            |(seat, fam, _)| match (failed(seat), b.waiting.contains_key(seat)) {
                (true, listed) => !listed,
                (false, listed) => listed && used_up_for_long(b, &in_use_of_seat(seat, fam), t),
            },
        )
        .map(|(seat, _, _)| seat.clone())
        .collect()
}

/// How long a move is shown before it goes (Andy 12-17: automatic, no confirmation, but a
/// 30 s countdown the person can stop).
pub const MOVE_COUNTDOWN_S: u64 = 30;
/// The act the page answers a countdown with: `{seat_id, chose: "now"|"skip"}`.
pub const MOVE_CHOOSE: &str = "relay_choose";

/// The countdowns under way and the person's 「這次不換」, kept across looks.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Moves {
    /// Seats shown a countdown, and when it started (0: the person said go now).
    pub pending: BTreeMap<String, u64>,
}

/// What each countdown under way said (`{from, to, why, ends_at}`), for a page that opens again.
fn said() -> &'static std::sync::Mutex<BTreeMap<String, Value>> {
    static S: std::sync::OnceLock<std::sync::Mutex<BTreeMap<String, Value>>> =
        std::sync::OnceLock::new();
    S.get_or_init(Default::default)
}

fn countdowns_said() -> BTreeMap<String, Value> {
    said()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

/// Seats whose automatic move failed, and when: not shown a countdown again for
/// [`RELAY_EVERY_S`].
fn failed_moves() -> &'static std::sync::Mutex<BTreeMap<String, u64>> {
    static F: std::sync::OnceLock<std::sync::Mutex<BTreeMap<String, u64>>> =
        std::sync::OnceLock::new();
    F.get_or_init(Default::default)
}

/// The seats of [`book_moves`] that waited on the list before: refused on their account, they
/// are told to go on when it frees, so a move that fails leaves them there.
fn refused_moves() -> &'static std::sync::Mutex<std::collections::BTreeSet<String>> {
    static M: std::sync::Mutex<std::collections::BTreeSet<String>> =
        std::sync::Mutex::new(std::collections::BTreeSet::new());
    &M
}

/// Does `seat` stay on the waiting list though its move failed ([`refused_moves`])? Not one of a
/// brand that takes its conversation along: a turn of its own moves it at once.
fn stays_listed(seat: &str) -> bool {
    let waited = refused_moves()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(seat);
    let stays = (waited || limit_failed_at(seat).is_some()) && !goes_with_its_talk(seat);
    if stays {
        // counted down again once the failed try is held back no more ([`failed_moves`])
        let mut again = crate::relay_wait::carried();
        again.left(seat);
    }
    stays
}

/// Can a seat of `meta` be moved by itself at all: not one its owner has to open, nor a dgrs one
/// where such a seat takes no input? A brand that begins anew shows no countdown for it.
fn may_be_moved(meta: &aib_store::SeatMeta, dgrs_input: bool) -> bool {
    match relay_mode(meta) {
        _ if keeps_conversation(&meta.provider) => true,
        Ok(dgrs) => !dgrs || dgrs_input,
        Err(_) => false,
    }
}

/// A book move of `seat` failed: whether it was one (then it is dropped and held back a while).
fn move_failed(seat: &str) -> bool {
    // off the list: no stop of a later wait without a countdown of its own
    crate::relay_wait::force_dropped(seat);
    let was = book_moves()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(seat);
    if was {
        failed_moves()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(seat.to_owned(), now());
    }
    was
}

impl Moves {
    /// One look. `sig`: the book's sign now; `can`: the seats that may move now (re-read each
    /// look). The seats newly shown a countdown, and the seats to move now (their countdown
    /// over, not stopped, all of them, oldest first).
    pub fn step(
        &mut self,
        held: &BTreeMap<String, u64>,
        can: &[String],
        now: u64,
    ) -> (Vec<String>, Vec<String>) {
        // a seat the person stopped stays stopped whatever else of the book changed
        self.pending
            .retain(|s, _| can.contains(s) && !held.contains_key(s));
        let mut shown = Vec::new();
        for s in can {
            if !held.contains_key(s) && !self.pending.contains_key(s) {
                self.pending.insert(s.clone(), now);
                shown.push(s.clone());
            }
        }
        let mut due: Vec<(u64, String)> = self
            .pending
            .iter()
            .filter(|(_, at)| now.saturating_sub(**at) >= MOVE_COUNTDOWN_S || **at == 0)
            .map(|(s, at)| (*at, s.clone()))
            .collect();
        due.sort();
        // every seat whose countdown is over goes in this look (Andy 21:40 via 9ad07: no fixed
        // number; they are spread over the free accounts instead, [`share_out`])
        let go: Vec<String> = due.into_iter().map(|(_, s)| s).collect();
        for s in &go {
            self.pending.remove(s);
        }
        (shown, go)
    }

    /// The person's answer to a countdown: `now` goes at the next look; a stop takes the
    /// countdown away (the caller writes the hold in the book). `false`: no countdown for it.
    pub fn choose(&mut self, seat: &str, now_go: bool) -> bool {
        if !self.pending.contains_key(seat) && !now_go {
            return false;
        }
        if now_go {
            self.pending.insert(seat.to_owned(), 0);
        } else {
            self.pending.remove(seat);
        }
        true
    }
}

/// The person did something on `seat` (a message to it, an account picked for it): an earlier
/// 「這次不換」 on it ends (9ad07 q_1c01e82e).
pub fn person_acted(seat: &str) {
    let Some(home) = crate::plugins_page::home_now() else {
        return;
    };
    if read_book(&home).relay_held.contains_key(seat) {
        let _ = with_book(&home, |b| {
            b.relay_held.remove(seat);
        });
    }
}

/// Where each moving seat goes (9ad07 q_f75c7f9b, Andy 21:40): each seat in turn takes, among
/// the free accounts of its own order, the one with the fewest seats on it so far (those already
/// running there and those given it in this look), the earlier in its order on a tie. Usage does
/// not rise until a moved seat has run, so reading the book again would not spread them; what is
/// left of a quota is not read here, so they are shared out evenly. One free account: all of them.
pub fn share_out(
    seats: &[(String, Vec<String>)],
    running_on: &BTreeMap<String, usize>,
) -> BTreeMap<String, String> {
    let mut on = running_on.clone();
    let mut out = BTreeMap::new();
    for (seat, free) in seats {
        let pick = free
            .iter()
            .enumerate()
            .min_by_key(|(i, id)| (on.get(*id).copied().unwrap_or(0), *i))
            .map(|(_, id)| id.clone());
        if let Some(id) = pick {
            *on.entry(id.clone()).or_default() += 1;
            out.insert(seat.clone(), id);
        }
    }
    out
}

/// The account a moving seat was given by [`share_out`] (taken by [`relay_pick`] while it is
/// still free; else the next free one, with no new countdown).
fn targets() -> &'static std::sync::Mutex<BTreeMap<String, String>> {
    static T: std::sync::OnceLock<std::sync::Mutex<BTreeMap<String, String>>> =
        std::sync::OnceLock::new();
    T.get_or_init(Default::default)
}

fn moves() -> &'static std::sync::Mutex<Moves> {
    static M: std::sync::OnceLock<std::sync::Mutex<Moves>> = std::sync::OnceLock::new();
    M.get_or_init(Default::default)
}

/// `relay_choose {seat_id, chose}` from the built-in page (the caller checked the page).
pub fn choose_act(body: &Value) -> Response {
    let only = body.as_object().is_some_and(|o| {
        o.keys()
            .all(|k| matches!(k.as_str(), "type" | "seat_id" | "chose"))
    });
    let seat = body.get("seat_id").and_then(Value::as_str).filter(|_| only);
    let chose = body.get("chose").and_then(Value::as_str);
    let (Some(seat), Some(c @ ("now" | "skip"))) = (seat, chose) else {
        return refuse(StatusCode::BAD_REQUEST, "invalid_request");
    };
    let home = crate::plugins_page::home_now();
    if let Some(why) = home.as_deref().and_then(relay_unavailable) {
        return refuse(StatusCode::CONFLICT, why);
    }
    // b58db 12-17 ④: 「改成現在換」 after a stop goes too (the stop is taken off)
    let held = home
        .as_deref()
        .is_some_and(|h| read_book(h).relay_held.contains_key(seat));
    let counting = moves()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .pending
        .contains_key(seat);
    // a seat on the waiting list, held by its own work (the cap's countdown) or by an earlier
    // stop made on that countdown: "now" is the person's word to stop it with that work running
    let capped = crate::relay_wait::counts().contains_key(seat);
    let on_list = home
        .as_deref()
        .is_some_and(|h| held_on_the_list(&read_book(h), seat));
    if !counting && !capped && !(held && c == "now") {
        return refuse(StatusCode::CONFLICT, "no_countdown");
    }
    if capped || on_list {
        cap_chosen(seat, c == "now");
    } else {
        moves()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .choose(seat, c == "now");
    }
    if held && c == "now" {
        if let Some(h) = home.as_deref() {
            let _ = with_book(h, |b| {
                b.relay_held.remove(seat);
            });
        }
    }
    said()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(seat);
    if let Some(st) = state_slot().get().map(|(st, _)| st.clone()) {
        append_event(
            &st,
            "account.relay_chosen",
            json!({"seat": seat, "chose": c}),
        );
    }
    // a stop is kept in the book: it holds across looks, book changes and a restart
    if c == "skip" {
        let Some(home) = home else {
            return refuse(StatusCode::INTERNAL_SERVER_ERROR, "no_home");
        };
        if with_book(&home, |b| {
            b.relay_held.insert(seat.to_owned(), now());
        })
        .is_err()
        {
            return refuse(StatusCode::INTERNAL_SERVER_ERROR, "book_not_written");
        }
    }
    Json(json!({"done": true, "seat_id": seat, "chose": c})).into_response()
}

/// The person's answer to the cap's countdown of `seat`. `now`: its relay may stop it at the
/// next pass. A stop ends this wait; the caller writes the hold in the book.
fn cap_chosen(seat: &str, now_go: bool) {
    let t = now();
    let since = {
        let w = crate::relay_wait::waits();
        w.get(seat).map_or(t, |w| w.since)
    };
    let seen = state_slot()
        .get()
        .map(|(st, _)| seen_of(st, seat))
        .unwrap_or_default();
    crate::relay_wait::counts().remove(seat);
    if now_go {
        let (by, why) = ("person", crate::relay_wait::BACKGROUND);
        crate::relay_wait::force(
            seat,
            crate::relay_wait::Force {
                by,
                why,
                since,
                at: t,
                seen,
            },
        );
        return;
    }
    // its mark goes: with it, the seat would be moved with no countdown once the stop is over
    // (afb95 r46 L2). It is counted down again then, as any idle seat on a full account
    book_move_done(seat);
    crate::relay_wait::carried().left(seat);
    let had = crate::relay_wait::waits().remove(seat);
    if let Some((st, _)) = state_slot().get().filter(|_| had.is_some()) {
        append_event(
            st,
            "account.relay_wait_end",
            crate::relay_wait::end_event(seat, "skipped"),
        );
    }
}

/// Did the person stop the relay of a seat that was on the waiting list then? The hold is as
/// new as its place on the list, or newer; both are in the book, so a restart keeps it. A seat
/// that came on the list after an older stop waits as it did.
pub fn held_on_the_list(b: &Book, seat: &str) -> bool {
    match (b.relay_held.get(seat), b.waiting.get(seat)) {
        (Some(held), Some(listed)) => held >= listed,
        _ => false,
    }
}

fn append_event(st: &AppState, kind: &str, payload: Value) {
    let Ok(event_id) = crate::sessions::new_id("ev_") else {
        return;
    };
    let e = aib_store::NewEvent {
        event_id: event_id.clone(),
        aggregate_type: "account_relay".into(),
        aggregate_id: event_id,
        sequence: 1,
        event_type: kind.into(),
        correlation_id: None,
        occurred_at: crate::sessions::now_rfc3339(),
        payload,
    };
    let _ = st.store.append(vec![e]);
}

/// The plugin is off: no countdown runs. Those shown are said over, and one shown after it is on
/// again starts whole (an old start would be over at once, with nothing to press).
fn countdowns_off(st: &AppState) {
    moves()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .pending
        .clear();
    crate::relay_wait::counts().clear();
    let shown = std::mem::take(
        &mut *said()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    );
    for s in shown.keys() {
        append_event(
            st,
            "account.relay_countdown_end",
            json!({"seat": s, "outcome": "not_needed"}),
        );
    }
}

/// F1's resident look ([`crate::timers::ACCOUNT_RELAY_RECOMPUTE`]): every idle running seat whose
/// account is full and that has a free account in its order is shown a 30 s countdown
/// (`account.relay_countdown`, the page's card); when it is over and not stopped, every one of
/// them is given an account ([`share_out`]) and goes on the waiting list; the relay pass starts
/// them one after another (each a stop and a start of its own), and the move's own event says
/// `auto` and `why`.
pub fn start_recompute(st: AppState) {
    let _ = std::thread::Builder::new()
        .name("aibd-account-recompute".into())
        .spawn(move || {
            let op = crate::timers::ACCOUNT_RELAY_RECOMPUTE.begin(None);
            while op.tick() {
                let Some(home) = crate::plugins_page::home_now() else {
                    continue;
                };
                if !crate::plugins_page::builtin_on(&home, PLUGIN) {
                    countdowns_off(&st);
                    continue;
                }
                let t = now();
                let mut fixed: Vec<String> = Vec::new();
                let live: Vec<(String, String, bool)> = st
                    .sessions
                    .list()
                    .into_iter()
                    .filter(|r| r.state == "running")
                    .filter_map(|r| r.seat_id)
                    .filter_map(|seat| {
                        let meta = st.store.seat_meta(&seat).ok().flatten()?;
                        let fam = family(&meta.provider)?;
                        let busy = st.sessions.in_turn(&seat);
                        if !may_be_moved(&meta, crate::seat_input::dgrs_input_on()) {
                            fixed.push(seat.clone());
                        }
                        Some((seat, fam.name.to_owned(), busy))
                    })
                    .collect();
                let b = read_book(&home);
                let held_back: Vec<String> = {
                    let mut f = failed_moves()
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    f.retain(|_, at| t.saturating_sub(*at) < RELAY_EVERY_S);
                    f.keys().cloned().collect()
                };
                end_waits(&st, &b, t);
                let mut carried =
                    crate::relay_wait::carried().due(t, &|s| b.waiting.contains_key(s));
                let runs_on = |s: &str, f: &str| in_use(&b, s, f);
                let failed = |s: &str| limit_failed_at(s).is_some();
                let goes = |s: &str| book_moved(s) || crate::relay_wait::waits().contains_key(s);
                let too = counted_too(&b, &live, t, &runs_on, &failed, &goes);
                carried.extend(too);
                let look = |b: &Book, at: u64| {
                    let on = |s: &str, f: &str| in_use(b, s, f);
                    seats_movable(b, &carried, &live, at, &on, &|id| usable(&home, id))
                };
                let can: Vec<String> = look(&b, t)
                    .into_iter()
                    .filter(|s| !held_back.contains(s) && !fixed.contains(s))
                    .collect();
                // a countdown that ended with no move (the seat no longer needs one) is said;
                // the cap's are said by cap_look
                let capped = crate::relay_wait::counts().clone();
                let gone: Vec<String> = {
                    let mut said = said()
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    let gone: Vec<String> = said
                        .keys()
                        .filter(|s| !can.contains(s) && !capped.contains_key(*s))
                        .cloned()
                        .collect();
                    for s in &gone {
                        said.remove(s);
                    }
                    gone
                };
                for s in gone {
                    append_event(
                        &st,
                        "account.relay_countdown_end",
                        json!({"seat": s, "outcome": "not_needed"}),
                    );
                }
                let (shown, go) = moves()
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .step(&b.relay_held, &can, t);
                for s in &shown {
                    let fam = live
                        .iter()
                        .find(|(x, _, _)| x == s)
                        .map(|(_, f, _)| f.as_str())
                        .unwrap_or("");
                    let cur = in_use(&b, s, fam);
                    let to = b
                        .relay_to(fam, s, &cur, t, |id| usable(&home, id))
                        .map(|id| b.label(&id));
                    let card = json!({"seat": s, "from": b.label(&cur), "to": to,
                        "why": b.full_why(&cur, t), "ends_at": t + MOVE_COUNTDOWN_S});
                    said()
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .insert(s.clone(), card.clone());
                    append_event(&st, "account.relay_countdown", card);
                }
                cap_look(&st, &home, &b, &live, &can, t);
                // read again: a countdown ran 30 s, what is free may have changed
                let b = read_book(&home);
                let still = look(&b, now());
                let going: Vec<(String, Vec<String>)> = go
                    .into_iter()
                    .filter(|s| still.contains(s))
                    .filter_map(|s| {
                        let fam = live.iter().find(|(x, _, _)| *x == s)?.1.clone();
                        let cur = in_use(&b, &s, &fam);
                        let free = b.free_for(&fam, &s, &cur, t, &|id| usable(&home, id));
                        Some((s, free))
                    })
                    .collect();
                let mut running_on: BTreeMap<String, usize> = BTreeMap::new();
                for (x, f, _) in &live {
                    *running_on.entry(in_use(&b, x, f)).or_default() += 1;
                }
                let given = share_out(&going, &running_on);
                let moved = given.len();
                for s in given.keys() {
                    crate::relay_wait::carried().goes(s);
                    said()
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .remove(s);
                    append_event(
                        &st,
                        "account.relay_countdown_end",
                        json!({"seat": s, "outcome": "moving"}),
                    );
                }
                targets()
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .extend(given.clone());
                let refused = |s: &String| b.waiting.contains_key(s);
                refused_moves()
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .extend(given.keys().filter(|s| refused(s)).cloned());
                book_moves()
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .extend(given.keys().cloned());
                let _ = with_book(&home, |b| {
                    for s in given.keys() {
                        b.waiting.entry(s.clone()).or_insert(t);
                    }
                });
                if moved > 0 {
                    tracing::info!(
                        n = moved,
                        "account relay: idle seats on a full account go on"
                    );
                }
                // also for the seats on the list since before the plugin was switched off
                ensure_started(None);
            }
        });
}

/// May a seat on the waiting list be relayed as it is now, its own work apart? Its account is
/// full and one is free to go to, it is not in a turn and runs ([`seats_movable`]), the person
/// did not stop its relay, and it is not counted down as an idle seat (`can`) already.
pub fn cap_may(
    b: &Book,
    live: &[(String, String, bool)],
    can: &[String],
    t: u64,
    in_use_of_seat: &dyn Fn(&str, &str) -> String,
    usable: &dyn Fn(&str) -> bool,
) -> Vec<String> {
    let listed = b.waiting.keys().cloned().collect();
    seats_movable(b, &listed, live, t, in_use_of_seat, usable)
        .into_iter()
        .filter(|s| b.waiting.contains_key(s) && !can.contains(s))
        .filter(|s| !held_on_the_list(b, s))
        .collect()
}

/// What `seat` had done up to now.
fn seen_of(st: &AppState, seat: &str) -> crate::relay_wait::Seen {
    crate::relay_wait::Seen {
        typed: st.sessions.last_input_at(seat),
        ended: turn_went_at(seat),
    }
}

/// How soon after the text a turn on a full account fails (afb95 L4): one that failed later
/// had worked until its account was full.
const FAILED_AT_ONCE_S: i64 = 60;

/// Did a seat work between two looks? A turn ended otherwise than on its account's limit, or a
/// text was written to it. A turn that only failed on the limit is no work: counted as some, a
/// full seat that others write to would start its wait over at every letter and never go.
fn worked_since(
    then: &crate::relay_wait::Seen,
    now: &crate::relay_wait::Seen,
    failed: Option<&str>,
) -> bool {
    now.ended != then.ended
        || (now.typed != then.typed && !failed_at_once(failed, now.typed.as_deref()))
}

/// Did the turn of the last text fail on the limit with no time to work?
fn failed_at_once(failed: Option<&str>, typed: Option<&str>) -> bool {
    let unix = |t: Option<&str>| t.and_then(crate::revive::unix_of);
    let (Some(f), Some(t)) = (unix(failed), unix(typed)) else {
        return false;
    };
    stuck_at_limit(failed, typed, false) && f - t <= FAILED_AT_ONCE_S
}

/// One look at the seats whose own background work has been waited for up to the cap (r3 §2.4):
/// the same card as any countdown, with `cap` and what runs; over and not stopped, the seat's
/// next relay may stop it ([`crate::relay_wait::Force`]).
fn cap_look(
    st: &AppState,
    home: &Path,
    b: &Book,
    live: &[(String, String, bool)],
    can: &[String],
    t: u64,
) {
    let on = |s: &str, f: &str| in_use(b, s, f);
    let may = cap_may(b, live, can, t, &on, &|id| usable(home, id));
    // read before the waits are locked; a seat in a turn is looked at once that is over
    let done: Vec<(&String, crate::relay_wait::Seen, Option<String>)> = live
        .iter()
        .filter(|(_, _, busy)| !busy)
        .map(|(s, _, _)| (s, seen_of(st, s), limit_failed_at(s)))
        .collect();
    let over = crate::relay_wait::forces_over(t);
    let mut w = crate::relay_wait::waits();
    let mut say: std::collections::BTreeSet<&String> = Default::default();
    for (s, f) in &over {
        say.extend(crate::relay_wait::unused(&mut w, s, f).then_some(s));
    }
    for (s, seen, failed) in done {
        let worked = w
            .get(s)
            .is_some_and(|w| worked_since(&w.seen, &seen, failed.as_deref()));
        say.extend(crate::relay_wait::turned(&mut w, s, seen, worked, t).then_some(s));
    }
    let look = {
        let mut c = crate::relay_wait::counts();
        let may = |s: &str| may.iter().any(|x| x == s);
        crate::relay_wait::cap_step(&mut w, &mut c, &may, MOVE_COUNTDOWN_S, t)
    };
    let waits = w.clone();
    drop(w);
    for s in say {
        let e = crate::relay_wait::waits_event(s, &waits[s]);
        append_event(st, "account.relay_waits", e);
    }
    for s in &look.shown {
        let fam = live.iter().find(|(x, _, _)| x == s);
        let fam = fam.map_or("", |(_, f, _)| f.as_str());
        let cur = in_use(b, s, fam);
        let to = b.relay_to(fam, s, &cur, t, |id| usable(home, id));
        let card = json!({"seat": s, "from": b.label(&cur), "to": to.map(|id| b.label(&id)),
            "why": b.full_why(&cur, t), "ends_at": t + MOVE_COUNTDOWN_S, "cap": true,
            "work": waits.get(s).map(|w| w.work.said())});
        said()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(s.clone(), card.clone());
        append_event(st, "account.relay_countdown", card);
    }
    for s in &look.go {
        let (by, why) = ("cap", crate::relay_wait::BACKGROUND);
        let since = waits.get(s).map_or(t, |w| w.since);
        let seen = waits.get(s).map(|w| w.seen.clone()).unwrap_or_default();
        crate::relay_wait::force(
            s,
            crate::relay_wait::Force {
                by,
                why,
                since,
                at: t,
                seen,
            },
        );
    }
    let over = look.go.iter().map(|s| (s, "moving"));
    for (s, outcome) in over.chain(look.dropped.iter().map(|s| (s, "not_needed"))) {
        let was = said()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(s);
        if was.is_some() {
            append_event(
                st,
                "account.relay_countdown_end",
                json!({"seat": s, "outcome": outcome}),
            );
        }
    }
    if !look.go.is_empty() {
        ensure_started(None);
    }
}

/// The waits ([`crate::relay_wait`]) that are over with no relay of theirs, said: the seat is no
/// more (its record gone), its account freed, or it is on another account or off the waiting
/// list now. A store that does not answer ends none.
fn end_waits(st: &AppState, b: &Book, t: u64) {
    let over = |seat: &str, account: &str| match st.store.seat_meta(seat) {
        Err(_) => None,
        Ok(None) => Some("gone"),
        Ok(Some(m)) => match family(&m.provider) {
            Some(f) if in_use(b, seat, f.name) == account => match b.full(account, t) {
                false => Some("freed"),
                true => (!b.waiting.contains_key(seat)).then_some("changed"),
            },
            _ => Some("changed"),
        },
    };
    let ended = crate::relay_wait::sweep(&mut crate::relay_wait::waits(), &over);
    for (seat, outcome) in ended {
        crate::relay_wait::force_dropped(&seat);
        append_event(
            st,
            "account.relay_wait_end",
            crate::relay_wait::end_event(&seat, outcome),
        );
    }
}

/// A relay of `seat` held by its own work (`why`): the wait kept ([`crate::relay_wait::note`])
/// and said once for each reason. `always`: said though the reason is the same, because the
/// page was told that the seat goes; with no `why`, the wait is said as it stands. Whether it
/// was said.
async fn wait_noted(
    st: &AppState,
    seat: &str,
    why: Option<&'static str>,
    work: crate::relay_wait::Work,
    always: bool,
) -> bool {
    let Some(why) = why else {
        let e = crate::relay_wait::waits()
            .get(seat)
            .map(|w| crate::relay_wait::waits_event(seat, w));
        let Some(e) = e else {
            return false;
        };
        crate::seats::side_event(st, "account_relay", "account.relay_waits", e).await;
        return true;
    };
    let (store, id) = (st.store.clone(), seat.to_owned());
    let meta = tokio::task::spawn_blocking(move || store.seat_meta(&id))
        .await
        .ok()
        .and_then(Result::ok)
        .flatten();
    let (Some(f), Some(home)) = (
        meta.and_then(|m| family(&m.provider)),
        crate::plugins_page::home_now(),
    ) else {
        return false;
    };
    let account = in_use(&read_book(&home), seat, f.name);
    // what the cap counts from is after this work; in a turn the next look finds it
    let seen = (!st.sessions.in_turn(seat)).then(|| seen_of(st, seat));
    let event = {
        let mut w = crate::relay_wait::waits();
        let new = crate::relay_wait::note(&mut w, seat, &account, why, work, now());
        if let Some(w) = w.get_mut(seat).filter(|w| w.seen == Default::default()) {
            w.seen = seen.unwrap_or_default();
        }
        (new || always).then(|| crate::relay_wait::waits_event(seat, &w[seat]))
    };
    let Some(e) = event else {
        return false;
    };
    crate::seats::side_event(st, "account_relay", "account.relay_waits", e).await;
    true
}

/// The relay of `seat` went: its wait, if it had one, is over.
fn wait_moved(st: &AppState, seat: &str) {
    crate::relay_wait::force_dropped(seat);
    let had = crate::relay_wait::waits().remove(seat);
    if let Some(w) = had {
        let outcome = if w.forced { "forced" } else { "moved" };
        append_event(
            st,
            "account.relay_wait_end",
            crate::relay_wait::end_event(seat, outcome),
        );
    }
}

/// Whether a relay goes `back` to an account earlier in the seat's order (one that freed) or
/// `forward` to a later one (3e53b 21:55: said in the relay's event).
pub fn relay_direction(order: &[String], from: &str, to: &str) -> &'static str {
    let at = |id: &str| order.iter().position(|x| x == id);
    match (at(from), at(to)) {
        (Some(f), Some(t)) if t < f => "back",
        _ => "forward",
    }
}

// ---- relaying a running seat (3e53b PRE-READ-multi-account §3 §4) ----

/// Whether the seat is a dgrs one, for [`relay_ready`]. A host seat, or one whose mode is not
/// read or not known, is not stopped and started on the next account by aibd at all: only the
/// owner starts it (3e53b 11-29; it was left to there being no handoff). The reason is the
/// one aibd's own start gives ([`crate::revive::waits_for_owner`]).
pub fn relay_mode(meta: &aib_store::SeatMeta) -> Result<bool, &'static str> {
    match crate::revive::waits_for_owner(Some(meta)) {
        Some(why) => Err(why.as_str()),
        None => Ok(meta.mode.as_deref() == Some("dgrs")),
    }
}

/// May a waiting seat be relayed now? The reason it waits when not (`等接替`). A6: with no
/// handoff read back, the seat is never stopped. `dgrs_off`: a dgrs seat on a machine where a
/// dgrs seat takes no input ([`crate::revive::plan`] would not start it again).
pub fn relay_ready(
    may: bool,
    next_free: bool,
    dgrs_off: bool,
    handoff_ok: bool,
    queued: usize,
) -> Result<(), &'static str> {
    if !may {
        return Err("relayed_recently");
    }
    if !next_free {
        return Err("all_full");
    }
    // 放寬(9ad07 pv22b B, 12-15): a dgrs seat at its limit is started on the next account
    // with no fingerprint, through the one gate aibd's own restart asks (revive::plan: only
    // where a dgrs seat takes input), asked here before the stop so a seat that would not come
    // back is never stopped. It was "dgrs_needs_owner" (6770f 2d0891956, 3e53b
    // REVIEW-acctrelay-6770f-3e53b-28fb5682 l.11), while PRE-READ-multi-account-3e53b-1127 §3
    // let a relay go with no fingerprint and revive / seat_clear restart a dgrs seat without one.
    if dgrs_off {
        return Err("dgrs_input_off");
    }
    if !handoff_ok {
        return Err("no_handoff");
    }
    if queued > 0 {
        return Err("seat_busy");
    }
    Ok(())
}

/// L1 (3e53b REVIEW-acctrelay-6770f-28fb5682; 收閒置席 r2): work of the seat still under way
/// that stopping it would kill: a test machine it holds or waits for, a receipt run it asked,
/// a process under its CLI's shell. A process tree that could not be read counts as work.
pub fn busy_why(lease: bool, receipts: bool, kids: Option<usize>) -> Option<&'static str> {
    if lease {
        return Some("lease_held_or_queued");
    }
    if receipts {
        return Some("receipt_in_flight");
    }
    match kids {
        None => Some("procs_unread"),
        Some(0) => None,
        Some(_) => Some("background_work"),
    }
}

/// Does `code` hold a test machine, or wait in its queue?
pub fn lease_busy(views: &[aib_lease::hosts::HostView], code: &str) -> bool {
    let me = |o: &str| aib_lease::hosts::same_owner(o, code);
    views
        .iter()
        .any(|v| v.owner.as_deref().is_some_and(me) || v.queue_owners.iter().any(|o| me(o)))
}

fn is_shell(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    let n = n.strip_suffix(".exe").unwrap_or(&n);
    matches!(
        n,
        "sh" | "bash" | "zsh" | "fish" | "dash" | "ksh" | "cmd" | "pwsh" | "powershell"
    )
}

fn is_git(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.strip_suffix(".exe").unwrap_or(&n) == "git"
}

/// A process the Claude CLI itself keeps for the whole conversation, not the seat's work:
/// git's file watcher, `git … fsmonitor--daemon run`, started through a shell (9ad07 FINDING
/// 12-18: with it counted, a seat could wait for its relay and never go). Read from the
/// command git was given, its options before it skipped: the same word as an argument of
/// another command is not it. No command line read (`argv` empty) is not it either: what
/// cannot be told counts as work. This lowers a wrong count and guards nothing: a program may
/// take the name, and then only that one process is not waited for.
pub fn cli_own(name: &str, argv: &[String]) -> bool {
    if !is_git(name) {
        return false;
    }
    let mut args = argv.iter().skip(1).map(String::as_str);
    while let Some(a) = args.next() {
        match a {
            // git's own options whose value is the next argument
            "-c" | "-C" | "--git-dir" | "--work-tree" | "--namespace" | "--config-env" => {
                args.next();
            }
            _ if a.starts_with('-') => {}
            _ => return a == "fsmonitor--daemon",
        }
    }
    false
}

/// A process now: its pid, its parent, its name, and (only of one named git) its command line.
pub type ProcRow = (u32, u32, String, Vec<String>);

/// The names of the processes under `root` (the seat's CLI) that a shell of it started:
/// background commands, watchers, receipt launchers. The CLI itself, its shells, what the CLI
/// started with no shell between (its tool servers) and the CLI's own watcher ([`cli_own`])
/// are not counted; what runs under that watcher is.
pub fn work_under(root: u32, procs: &[ProcRow]) -> Vec<String> {
    work_found(root, procs).0
}

/// [`work_under`], and which process each name is of.
fn work_found(root: u32, procs: &[ProcRow]) -> (Vec<String>, Vec<u32>) {
    let (mut work, mut pids) = (Vec::new(), Vec::new());
    let mut todo: Vec<(u32, bool)> = vec![(root, false)];
    let mut seen = std::collections::BTreeSet::new();
    while let Some((pid, under_shell)) = todo.pop() {
        if !seen.insert(pid) {
            continue;
        }
        for (c, _, name, argv) in procs.iter().filter(|(c, p, ..)| *p == pid && *c != pid) {
            let sh = is_shell(name);
            if under_shell && !sh {
                work.extend((!cli_own(name, argv)).then(|| name.clone()));
                pids.extend((!cli_own(name, argv)).then_some(*c));
            }
            todo.push((*c, under_shell || sh));
        }
    }
    (work, pids)
}

/// What the log says a seat waits for: at most five names, each once, each at most 40
/// characters, never a command line (it can hold paths and arguments).
fn work_names(work: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in work {
        let n: String = w.chars().take(40).collect();
        if out.len() < 5 && !out.contains(&n) {
            out.push(n);
        }
    }
    out
}

/// [`procs_read`]'s rows alone.
#[cfg(all(test, target_os = "macos"))]
fn procs_now() -> Option<Vec<ProcRow>> {
    procs_read().map(|(rows, _)| rows)
}

/// Every process now, and when each started; `None` = not read. Command lines are read of
/// those named git only.
fn procs_read() -> Option<(Vec<ProcRow>, BTreeMap<u32, u64>)> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let mut sys = System::new().ok()?;
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let gits: Vec<sysinfo::Pid> = sys
        .processes()
        .iter()
        .filter(|(_, p)| is_git(&p.name().to_string_lossy()))
        .map(|(pid, _)| *pid)
        .collect();
    if !gits.is_empty() {
        sys.refresh_processes_specifics(
            ProcessesToUpdate::Some(&gits),
            false,
            ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always),
        );
    }
    let out: Vec<ProcRow> = sys
        .processes()
        .iter()
        .map(|(pid, p)| {
            (
                pid.as_u32(),
                p.parent().map_or(0, sysinfo::Pid::as_u32),
                p.name().to_string_lossy().into_owned(),
                p.cmd()
                    .iter()
                    .map(|a| a.to_string_lossy().into_owned())
                    .collect(),
            )
        })
        .collect();
    let starts = sys
        .processes()
        .iter()
        .map(|(pid, p)| (pid.as_u32(), p.start_time()))
        .collect();
    (!out.is_empty()).then_some((out, starts))
}

/// Does a seat on the waiting list still wait? Only while it is there, of a relay family, and
/// its own account is still at its limit; otherwise it comes off the list (the pass stops once
/// the list is empty).
pub fn still_waits(seat_known: bool, own_full: bool) -> bool {
    seat_known && own_full
}

/// The handoff the seat said it wrote, read back now: its own path, fresh, written after the
/// last text, the seat not in a turn ([`crate::seat_clear::check`]), and the file there with
/// the hash the seat gave.
fn handoff_read_back(st: &AppState, seat_id: &str, cwd: &str) -> Option<crate::seat_now::Handoff> {
    let h = crate::seat_now::board().handoffs().get(seat_id).cloned()?;
    let code = seat_id.strip_prefix("seat_").unwrap_or(seat_id);
    let pending = crate::docs::doc_root("pending");
    let path_ok = crate::seat_clear::path_ours(&h.path, code, pending.as_deref(), cwd);
    crate::seat_clear::check(
        Some(&h),
        &h.at,
        path_ok,
        st.sessions.last_input_at(seat_id).as_deref(),
        st.sessions.in_turn(seat_id),
        crate::pair_carry::now_unix() as i64,
    )
    .ok()?;
    let bytes = std::fs::read(&h.path).ok()?;
    if let Some(want) = &h.sha256 {
        use sha2::Digest;
        let got: String = sha2::Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if got != *want {
            return None;
        }
    }
    Some(h)
}

/// The part of a relay that decides, apart from the part that stops and starts (3e53b 11-29,
/// B). A [`Relayable`] is made here and nowhere else — its fields are this module's own — and
/// the stop and the start ([`relay_go`]) take a `Relayable`, never a seat's record: a seat that
/// was not judged cannot be stopped for the next account, whatever the code around it does.
mod judged {
    use super::{
        chain_may_relay, family, in_use_of, may_relay, pick_in_chain, relay_mode, relay_ready,
        still_waits, Book, Chain,
    };

    /// What a relay is judged on: the book, the seat's chain of relays and which accounts can be
    /// used here. The same [`super::relay_pick`] goes by once the seat is stopped: a judge that
    /// saw less said no to a seat whose last relay bounced, and stopped one that had nowhere
    /// left to go (Andy 12-22).
    pub struct Look<'a> {
        pub book: &'a Book,
        pub now: u64,
        pub chain: Option<&'a Chain>,
        pub usable: &'a dyn Fn(&str) -> bool,
    }

    /// A seat that still waits and whose mode aibd itself may start: never a host seat, never a
    /// seat whose mode is not read ([`relay_mode`]). Made by [`waits`] only.
    #[derive(Debug)]
    pub struct Waits {
        seat_id: String,
        family: &'static str,
        from: String,
        dgrs: bool,
        cwd: String,
        resume_id: Option<String>,
    }

    /// A waiting seat that may be stopped and started on the next account now. Made by
    /// [`Waits::ready`] only.
    #[derive(Debug)]
    pub struct Relayable {
        seat_id: String,
        family: &'static str,
        resume_id: Option<String>,
    }

    /// Does the seat still wait, and may aibd start it by itself? Nothing is read or changed
    /// here: the record, the book and the time are the caller's.
    #[cfg(test)]
    pub fn waits(
        seat_id: &str,
        meta: Option<&aib_store::SeatMeta>,
        book: &Book,
        now: u64,
    ) -> Result<Waits, &'static str> {
        waits_running(seat_id, meta, book, None, now)
    }

    /// [`waits`] with the account the seat's program started with (`run`, 9ad07 pv22b C): the
    /// seat waits while *that* one is full, whatever account the book names next.
    pub fn waits_running(
        seat_id: &str,
        meta: Option<&aib_store::SeatMeta>,
        book: &Book,
        run: Option<&str>,
        now: u64,
    ) -> Result<Waits, &'static str> {
        let from =
            meta.and_then(|m| family(&m.provider).map(|f| in_use_of(run, book, seat_id, f.name)));
        // gone, not a relay family, or its own account freed: nothing to relay
        if !still_waits(
            meta.is_some(),
            from.as_deref().is_some_and(|a| book.full(a, now)),
        ) {
            return Err("no_longer_waits");
        }
        let (Some(meta), Some(from)) = (meta, from) else {
            return Err("no_longer_waits");
        };
        let fam = family(&meta.provider).ok_or("not_supported")?;
        let dgrs = relay_mode(meta)?;
        Ok(Waits {
            seat_id: seat_id.to_owned(),
            family: fam.name,
            from,
            dgrs,
            cwd: meta.cwd.clone(),
            resume_id: meta.resume_id.clone(),
        })
    }

    impl Waits {
        /// The seat's folder, where its handoff is looked for.
        pub fn cwd(&self) -> &str {
            &self.cwd
        }

        /// [`Waits::ready_in`] with no chain and every account usable.
        #[cfg(test)]
        pub fn ready(
            self,
            book: &Book,
            now: u64,
            handoff_ok: bool,
            queued: usize,
            dgrs_on: bool,
        ) -> Result<Relayable, &'static str> {
            let look = Look {
                book,
                now,
                chain: None,
                usable: &|_| true,
            };
            self.ready_in(&look, handoff_ok, queued, dgrs_on)
        }

        /// May it be relayed now ([`relay_ready`])? The handoff, the mail and whether a dgrs
        /// seat takes input here ([`crate::seat_input::dgrs_input_on`]) are the caller's.
        pub fn ready_in(
            self,
            look: &Look<'_>,
            handoff_ok: bool,
            queued: usize,
            dgrs_on: bool,
        ) -> Result<Relayable, &'static str> {
            let Look {
                book,
                now,
                chain,
                usable,
            } = *look;
            relay_ready(
                chain_may_relay(chain, may_relay(book, &self.seat_id, now)),
                pick_in_chain(
                    book,
                    self.family,
                    &self.seat_id,
                    &self.from,
                    now,
                    chain,
                    usable,
                )
                .is_some(),
                self.dgrs && !dgrs_on,
                handoff_ok,
                queued,
            )?;
            Ok(Relayable {
                seat_id: self.seat_id,
                family: self.family,
                resume_id: self.resume_id,
            })
        }
    }

    impl Relayable {
        pub fn seat_id(&self) -> &str {
            &self.seat_id
        }

        pub fn family(&self) -> &'static str {
            self.family
        }

        /// The conversation the seat keeps now (swapped for the new one once that started).
        pub fn resume_id(&self) -> Option<&str> {
            self.resume_id.as_deref()
        }
    }
}

/// A waiting seat whose program does not run now. It stays on the list for when its person starts
/// it again.
pub const NOT_RUNNING: &str = "seat_not_running";

/// Does `seat_id`'s program run now, its person not stopping it?
fn seat_runs(st: &AppState, seat_id: &str) -> bool {
    !person_stopped(seat_id)
        && st
            .sessions
            .list()
            .iter()
            .any(|r| r.state == "running" && r.seat_id.as_deref() == Some(seat_id))
}

/// When its person last stopped each seat, and when each seat last began to start.
#[derive(Default)]
struct Stops {
    stopped: BTreeMap<String, std::time::Instant>,
    starts: BTreeMap<String, std::time::Instant>,
    /// The seats aibd is moving to another account now, and since when ([`Moving`]).
    moving: BTreeMap<String, std::time::Instant>,
}

fn stops() -> std::sync::MutexGuard<'static, Stops> {
    static S: std::sync::OnceLock<std::sync::Mutex<Stops>> = std::sync::OnceLock::new();
    S.get_or_init(Default::default)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Did its person stop `seat_id`, with no start begun since? A relay under way gives it up.
pub fn person_stopped(seat_id: &str) -> bool {
    let s = stops();
    let at = s.stopped.get(seat_id);
    at.is_some() && at >= s.starts.get(seat_id)
}

/// aibd moves `seat_id` to another account (a stop and a start of its own) while this is held:
/// from now on a stop by its person wins over that start ([`stopped_while_moving`]).
struct Moving(String);

impl Moving {
    fn begins(seat_id: &str) -> Moving {
        let now = std::time::Instant::now();
        stops().moving.insert(seat_id.to_owned(), now);
        Moving(seat_id.to_owned())
    }
}

impl Drop for Moving {
    fn drop(&mut self) {
        stops().moving.remove(&self.0);
    }
}

/// Did its person stop `seat_id` since aibd began to move it? Asked where every program is
/// started ([`crate::sessions::Sessions::start_gated`]), and again once it was.
pub fn stopped_while_moving(seat_id: &str) -> bool {
    let s = stops();
    match (s.moving.get(seat_id), s.stopped.get(seat_id)) {
        (Some(began), Some(at)) => at >= began,
        _ => false,
    }
}

/// [`stopped_while_moving`] right after the seat was started: it is stopped again, and stays so.
async fn stopped_in_the_start(st: &AppState, seat_id: &str) -> bool {
    if !stopped_while_moving(seat_id) {
        return false;
    }
    if let Err(why) = stop_seat(st, seat_id, true).await {
        tracing::warn!(seat = %seat_id, why, "a seat its person stopped was not stopped again after its start");
    }
    person_stops_seat(seat_id);
    true
}

/// A program of `seat_id` begins to start, whoever asked for it.
pub fn seat_starts(seat_id: &str) {
    stops()
        .starts
        .insert(seat_id.to_owned(), std::time::Instant::now());
}

/// The session a stop of `id` is meant for, of `(id, seat, live)`: `id` itself, or, when that is
/// over and its seat runs in another one now, that one (a page shows the one before for a moment
/// after aibd moved the seat).
pub fn session_meant(list: &[(String, Option<String>, bool)], id: &str) -> Option<String> {
    let (_, seat, live) = list.iter().find(|(x, _, _)| x == id)?;
    let now = |(x, s, l): &&(String, Option<String>, bool)| x != id && s == seat && *l;
    if *live || seat.is_none() {
        return Some(id.to_owned());
    }
    let meant = list.iter().find(now).map(|(x, _, _)| x.as_str());
    Some(meant.unwrap_or(id).to_owned())
}

/// Its person stops session `id`: said for its seat ([`person_stops_seat`]); the session to stop
/// ([`session_meant`]).
pub fn person_stops_session(sessions: &crate::sessions::Sessions, id: &str) -> String {
    // said first: a start under way is refused or stopped again from here on, and what is live
    // is read after it
    if let Some(seat) = sessions.get(id).and_then(|r| r.seat_id) {
        person_stops_seat(&seat);
    }
    session_meant(&seats_live(sessions), id).unwrap_or_else(|| id.to_owned())
}

/// Session `id`, and no other, is stopped (`DELETE`): said for its seat, unless that one is over
/// and the seat runs on in another, with no move of it under way.
pub fn person_stops_only(sessions: &crate::sessions::Sessions, id: &str) {
    let Some(seat) = sessions.get(id).and_then(|r| r.seat_id) else {
        return;
    };
    let moving = stops().moving.contains_key(&seat);
    if moving || session_meant(&seats_live(sessions), id).as_deref() == Some(id) {
        person_stops_seat(&seat);
    }
}

/// [`person_stops_seat`] when aibd is moving `seat_id` now (nothing of it runs for a moment): it
/// is not started again. Any other seat with nothing running is left as it is.
pub fn person_stops_moving(seat_id: &str) {
    let moving = stops().moving.contains_key(seat_id);
    if moving {
        person_stops_seat(seat_id);
    }
}

/// `(id, seat, live)` of every session.
fn seats_live(sessions: &crate::sessions::Sessions) -> Vec<(String, Option<String>, bool)> {
    let of = |r: crate::sessions::Session| {
        let live = matches!(r.state, "running" | "pending" | "stop_unconfirmed");
        (r.id, r.seat_id, live)
    };
    sessions.list().into_iter().map(of).collect()
}

/// Its person stops `seat_id` (said before the stop, which may take a while): it is off the
/// waiting list, and nothing is typed to it or started for it later because of an old limit.
pub fn person_stops_seat(seat_id: &str) {
    stops()
        .stopped
        .insert(seat_id.to_owned(), std::time::Instant::now());
    limit_record_gone(seat_id);
    let _was_moving = book_move_done(seat_id);
    let Some(home) = crate::plugins_page::home_now() else {
        return;
    };
    if read_book(&home).waiting.contains_key(seat_id) {
        let _ = with_book(&home, |b| b.waiting.remove(seat_id));
    }
}

/// One waiting seat: relayed to the next account, or why it still waits.
async fn relay_one(st: &AppState, home: &Path, seat_id: &str) -> Result<(), &'static str> {
    let Some(_held) = crate::revive::hold(seat_id) else {
        return Err("seat_running");
    };
    let _moving = Moving::begins(seat_id);
    // stopped (by its person, or for any other reason): never started from here
    if !seat_runs(st, seat_id) {
        return Err(NOT_RUNNING);
    }
    let (store, id) = (st.store.clone(), seat_id.to_owned());
    let meta = tokio::task::spawn_blocking(move || store.seat_meta(&id))
        .await
        .ok()
        .and_then(Result::ok)
        .flatten();
    let t = now();
    let book = read_book(home);
    let run = running()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(seat_id)
        .cloned();
    let waits = match judged::waits_running(seat_id, meta.as_ref(), &book, run.as_deref(), t) {
        Ok(w) => w,
        Err(why) => {
            if why == "no_longer_waits" {
                let _ = with_book(home, |b| b.waiting.remove(seat_id));
                // its own account freed: told to go on (9ad07 pv22b A)
                let own_full = meta
                    .as_ref()
                    .and_then(|m| family(&m.provider))
                    .map(|f| book.full(&in_use_of(run.as_deref(), &book, seat_id, f.name), t));
                if resume_when_freed(own_full, st.sessions.in_turn(seat_id)) {
                    resume_freed(st, seat_id).await;
                }
            }
            return Err(why);
        }
    };
    // the person stopped this wait: on the list still (above, its own account's freeing is
    // looked at first), not relayed
    if held_on_the_list(&book, seat_id) {
        return Err(crate::relay_wait::HELD);
    }
    let handoff = handoff_read_back(st, seat_id, waits.cwd());
    let (db, key) = (st.messages.clone(), format!("seat:{seat_id}"));
    let rows = tokio::task::spawn_blocking(move || db.open_to(&key, aib_store::PAGE_MAX))
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default();
    let (queued, unclosed) = crate::seat_clear::mail_counts(&rows);
    // §2A (afb95 2A M1): a seat whose last turn after its last text failed on its account's
    // limit can write no handoff; it goes on in the same conversation on the next account
    let stuck = stuck_at_limit(
        limit_failed_at(seat_id).as_deref(),
        st.sessions.last_input_at(seat_id).as_deref(),
        st.sessions.in_turn(seat_id),
    ) || (book_moved(seat_id) && !st.sessions.in_turn(seat_id));
    // the cap's countdown ran out (or the person said now): a handoff is good for thirty
    // minutes only, and the wait was as long
    let stuck = stuck || (crate::relay_wait::forced(seat_id, t) && !st.sessions.in_turn(seat_id));
    // a letter that waits for the seat's next start is written at the start a relay makes: a
    // stuck seat waits only for one being written now, or the two would wait for each other
    let queued = if stuck && handoff.is_none() {
        crate::seat_clear::letters_on_the_way(&rows, t)
    } else {
        queued
    };
    let chain = chain_of(home, seat_id);
    let look = judged::Look {
        book: &book,
        now: t,
        chain: chain.as_ref(),
        usable: &|id| usable(home, id),
    };
    let judged = waits.ready_in(
        &look,
        handoff.is_some() || stuck,
        queued,
        crate::seat_input::dgrs_input_on(),
    )?;
    // a new conversation there: shown and counted down first, as an idle seat's move is, so
    // its person can stop it. The move comes back here with the countdown's own mark
    let asked = book_moved(seat_id) || crate::relay_wait::forced(seat_id, t);
    let fam = meta.as_ref().map_or("", |m| m.provider.as_str());
    if handoff.is_none() && stuck && counts_down_first(fam, asked) {
        crate::relay_wait::carried().left(seat_id);
        return Err(COUNTS_DOWN);
    }
    match handoff {
        Some(h) => relay_go(st, home, judged, h, unclosed, t).await,
        None if stuck => relay_rejoin(st, home, judged, t).await,
        None => Err("no_handoff"),
    }
}

/// Why [`relay_one`] left a seat where it is: its countdown comes first.
const COUNTS_DOWN: &str = "counts_down";

/// Is a seat refused on its account shown a countdown before it moves? One of a brand that
/// begins a new conversation there, unless its countdown is over (`asked`); a claude seat takes
/// its conversation along and goes at once.
fn counts_down_first(provider: &str, asked: bool) -> bool {
    !asked && !family(provider).is_some_and(|f| keeps_conversation(f.name))
}

// ---- a seat stuck at its limit (DESIGN-usage-limit-relay §2A, afb95 2A M1 M2 N1 N2) ----

/// Seats whose last turn failed on their account's usage limit, and when: aibd's own reading of
/// the program's result line ([`turn_ended`]), never what a seat said or wrote. Gone at the
/// seat's next turn that ends otherwise, and once it went on on the next account.
fn limit_failed() -> &'static std::sync::Mutex<BTreeMap<String, String>> {
    static S: std::sync::OnceLock<std::sync::Mutex<BTreeMap<String, String>>> =
        std::sync::OnceLock::new();
    S.get_or_init(Default::default)
}

/// When `seat_id`'s last turn failed on its account's limit ([`limit_failed`]), if it did.
pub fn limit_failed_at(seat_id: &str) -> Option<String> {
    limit_failed()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(seat_id)
        .cloned()
}

/// When each seat's last turn ended that did not fail on its account's limit.
fn turns_went() -> &'static std::sync::Mutex<BTreeMap<String, String>> {
    static S: std::sync::OnceLock<std::sync::Mutex<BTreeMap<String, String>>> =
        std::sync::OnceLock::new();
    S.get_or_init(Default::default)
}

fn turn_went_at(seat_id: &str) -> Option<String> {
    turns_went()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(seat_id)
        .cloned()
}

/// `seat_id` went on on its next account: its limit record goes, only its own. Called once by
/// the relay that moved it; a second relay needs a turn of its own that fails on the next
/// account's limit (RJ8; aeb5c REVIEW-NOTE-rj8-r2 N2).
fn limit_record_gone(seat_id: &str) {
    turn_begins(seat_id);
    let mut failed = limit_failed()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    failed.remove(seat_id);
}

/// The context files aibd wrote for a seat that went on in a new conversation
/// (`relay-ctx-<seat>.md`, aibd's private folder): deleted once the program read them, at the
/// end of its first turn (afb95 2A M2).
fn ctx_files() -> &'static std::sync::Mutex<BTreeMap<String, PathBuf>> {
    static S: std::sync::OnceLock<std::sync::Mutex<BTreeMap<String, PathBuf>>> =
        std::sync::OnceLock::new();
    S.get_or_init(Default::default)
}

/// seats.rs wrote `p` for `seat_id`'s start: deleted at the end of its first turn.
pub fn ctx_file_written(seat_id: &str, p: PathBuf) {
    ctx_files()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(seat_id.to_owned(), p);
}

/// A seat's turn ended, read from its program's own result line: `failed` its error words, or
/// `None` when the turn went well. A failure on the account's usage limit is kept with the time
/// ([`limit_failed`]); any other end takes it away. Either way the program has read its
/// context file, which goes.
pub fn turn_ended(seat_id: &str, failed: Option<&str>) {
    // a result with no word of the account: what the program said of it before, in this turn
    let said = turn_words()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(seat_id);
    let failed = failed.map(|f| match &said {
        Some(said) if !stops_account(f) => said,
        // (a bare 429 at the end says less than the words before it)
        Some(said) if is_usage_limit_text(said) && !is_usage_limit_text(f) => said,
        _ => f,
    });
    // a brand that starts anew on another account goes on there only when this one is of no use
    // for hours: used up, unpaid, or signed out twice. A short refusal (429, one refused login)
    // is over by itself, and the seat is told to go on where it is
    let on = running()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(seat_id)
        .cloned();
    let home = crate::plugins_page::home_now();
    let stops_account = |s: &str| ends_the_stay(home.as_deref(), on.as_deref(), s, now());
    // a turn that did not fail on a limit: the seat's relay chain is over (r5 F3)
    if !failed.is_some_and(stops_account) {
        if let Some(home) = crate::plugins_page::home_now() {
            chain_end(&home, seat_id);
            if failed.is_none() {
                trouble_over(&home, seat_id);
            }
        }
    }
    // it went well where it is: nothing to count it down for
    if failed.is_none() && !keeps_going(on.as_deref()) {
        crate::relay_wait::carried().goes(seat_id);
    }
    let at = crate::sessions::now_rfc3339();
    record_turn_end(
        &mut limit_failed()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
        seat_id,
        failed.map(|f| if stops_account(f) { f } else { "" }),
        &at,
    );
    if !failed.is_some_and(stops_account) {
        turns_went()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(seat_id.to_owned(), at);
    }
    let ctx = ctx_files()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(seat_id);
    if let Some(p) = ctx {
        let _ = std::fs::remove_file(p);
    }
}

/// Does the brand of account `on` take its conversation along (unknown: as claude)?
fn keeps_going(on: Option<&str>) -> bool {
    on.and_then(|id| id.split(':').next().map(keeps_conversation))
        .unwrap_or(true)
}

/// Does `seat_id` run a brand that takes its conversation along ([`keeps_going`])?
fn goes_with_its_talk(seat_id: &str) -> bool {
    let on = running()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(seat_id)
        .cloned();
    keeps_going(on.as_deref())
}

/// Does a turn that failed with the words `s` on account `on` make its seat go on elsewhere at
/// once? Used-up words and a refused payment: every brand. A short refusal (a 429, one refused
/// login): a brand that takes its conversation along; any other only when the account is known
/// to be of no use for hours (a second seat of it is told the same short words).
fn ends_the_stay(home: Option<&Path>, on: Option<&str>, s: &str, t: u64) -> bool {
    let keeps = keeps_going(on);
    let known = |of: &dyn Fn(&Book, &str) -> bool| {
        home.zip(on)
            .is_some_and(|(home, id)| of(&read_book(home), id))
    };
    if is_usage_limit_text(s) || (keeps && is_rate_limit_line(s)) {
        return true;
    }
    match trouble_of(s) {
        Some(PAYMENT) => true,
        Some(_) => known(&|b, id| b.trouble_at(id, t).is_some_and(|x| !x.unsure())),
        None => is_rate_limit_line(s) && known(&|b, id| used_up_for_long(b, id, t)),
    }
}

/// [`turn_ended`]'s record, on a map given.
pub fn record_turn_end(
    m: &mut BTreeMap<String, String>,
    seat_id: &str,
    failed: Option<&str>,
    at: &str,
) {
    if failed.is_some_and(stops_account) {
        m.insert(seat_id.to_owned(), at.to_owned());
    } else {
        m.remove(seat_id);
    }
}

/// Does a seat go on without a handoff (A6's one exception, afb95 2A)? Only when its last turn,
/// after the last text written to it, failed on its account's limit, and it is not in a turn.
/// The two times are compared as text: both are written by [`crate::sessions::now_rfc3339`]
/// (UTC, the same width), so the order of the text is the order of the times (afb95 N).
pub fn stuck_at_limit(failed_at: Option<&str>, last_input: Option<&str>, in_turn: bool) -> bool {
    !in_turn && failed_at.is_some_and(|f| last_input.is_some_and(|t| f >= t))
}

/// What a seat that went on on the next account without a handoff is told (no label: nothing
/// the page wrote goes to a seat).
pub const REJOIN_LINE: &str =
    "(aibd)上一個帳號暫時不能用，已換到下一個帳號，這是同一個對話，請從剛才中斷的地方接著做。";

/// Brands whose conversation goes along to another account (its transcript is carried,
/// seats.rs); any other starts a new one there.
pub fn keeps_conversation(family_name: &str) -> bool {
    REJOIN_ON_DISABLE.contains(&family_name)
}

/// [`REJOIN_LINE`] and [`SWITCH_LINE`] for a brand that starts anew.
pub const ANEW_LINE: &str = "(aibd)這一席已換到另一個帳號，這是新的一段對話，前面的對話沒有帶過來。請先看你自己的交接檔、筆記和工作資料夾，再接著做;不確定就先問。";

/// What the page shows of it (afb95 2A N2).
pub fn rejoin_said(to_label: &str) -> String {
    format!("沒有交接，直接接續換到 {to_label}")
}

/// §2A: the seat stopped as [`relay_go`] stops it, moved to the next account, and started again
/// in the same conversation (`--resume`; seats.rs carries the transcript to the new account's
/// folder, else starts `--session-id` with the last turns as data); then told to go on.
async fn relay_rejoin(
    st: &AppState,
    home: &Path,
    judged: judged::Relayable,
    t: u64,
) -> Result<(), &'static str> {
    let seat_id = judged.seat_id();
    stop_for_relay(st, seat_id).await?;
    if person_stopped(seat_id) {
        return Err(NOT_RUNNING);
    }
    let why = {
        let b = read_book(home);
        b.full_why(&in_use(&b, seat_id, judged.family()), t)
    };
    let how = RelayHow::Rejoined;
    let (from_label, to_label, direction) = match relay_pick(home, seat_id, judged.family(), how, t)
    {
        Some(p) => p,
        None => return Err(nowhere_after_stop(st, seat_id).await),
    };
    // its account disabled while this relay held it: not started on the next one
    if stopped_for_disable(seat_id) {
        return Err(DISABLE_STOPPED);
    }
    if person_stopped(seat_id) {
        return Err(NOT_RUNNING);
    }
    // once: a second relay needs a turn of its own that fails on the next account's limit
    limit_record_gone(judged.seat_id());
    let by_book = book_move_done(seat_id);
    let session = match crate::revive::rejoin_held(st, seat_id).await {
        Ok(s) => s,
        Err(_) if stopped_while_moving(seat_id) => return Err(NOT_RUNNING),
        Err(e) => {
            say_not_started(st, seat_id, &e, by_book, &to_label, how).await;
            return Err("restart_refused");
        }
    };
    if stopped_for_disable(seat_id) {
        let _ = stop_seat(st, seat_id, true).await;
        return Err(DISABLE_STOPPED);
    }
    // its person stopped it while it was being started
    if stopped_in_the_start(st, seat_id).await {
        return Err(NOT_RUNNING);
    }
    let line = if keeps_conversation(judged.family()) {
        REJOIN_LINE
    } else {
        ANEW_LINE
    };
    let told = crate::relay_wait::told(seat_id, line);
    let typed = first_line_typed(st, seat_id, &session, &told).await;
    crate::seats::side_event(
        st,
        "account_relay",
        "account.relay",
        json!({"provider": judged.family(), "from_label": from_label, "to_label": to_label,
            "direction": direction, "seat": seat_id, "session_id": session, "first_line": typed,
            "handoff": false, "how": how.word(), "said": how.said(&to_label),
            // 9ad07 q_e7fcfb32 ②: an automatic move says so, and why
            "auto": by_book,
            "why": if by_book || why != "account_full" { why } else { "turn_hit_limit" }}),
    )
    .await;
    Ok(())
}

/// aibd's own first `line` typed to `seat_id` in `session`, the one aibd just started for it:
/// once, or not at all. A codex seat takes no text until its thread is there (nothing of the
/// line was written then), so it is asked again until that seat is ready or
/// [`crate::timers::SEAT_FIRST_LINE_WAIT`] is over. Not typed to a seat its person stopped, to
/// another session, or behind words its person typed while it was waited for. Whether it was.
async fn first_line_typed(st: &AppState, seat_id: &str, session: &str, line: &str) -> bool {
    let Ok(l) = crate::seat_input::user_line(line) else {
        return false;
    };
    let (s, sid, session) = (st.sessions.clone(), seat_id.to_owned(), session.to_owned());
    let typed = tokio::task::spawn_blocking(move || {
        use crate::sessions::InputError as E;
        let op = crate::timers::SEAT_FIRST_LINE_WAIT.begin(None);
        loop {
            match s.write_input(&sid, &l) {
                Ok(_) => return true,
                Err(E::Starting | E::Queued | E::Busy) => {}
                Err(_) => return false,
            }
            if !op.tick() {
                return false;
            }
            let same = s
                .get(&session)
                .is_some_and(|r| matches!(r.state, "running" | "pending"));
            if !same || person_stopped(&sid) || s.in_turn(&sid) {
                return false;
            }
        }
    });
    typed.await.unwrap_or(false)
}

/// Why a seat that the book already moved to its next account did not start there, as the
/// page is told (`account.relay_not_started`): four fixed words, nothing of the refusal's own
/// text. Each class says what the person does next, so every source is listed by name: a new
/// one does not compile until it is given a class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NotStartedWhy {
    /// the owner starts it (a host seat, a seat whose mode is not known): never by itself
    WaitsForOwner,
    /// the start itself failed: 重開
    StartFailed,
    /// it starts or runs already: nothing to press
    RunsAlready,
    /// anything else: 重開 once, that answer says why
    Other,
}

impl NotStartedWhy {
    fn word(self) -> &'static str {
        match self {
            NotStartedWhy::WaitsForOwner => "waits_for_owner",
            NotStartedWhy::StartFailed => "start_failed",
            NotStartedWhy::RunsAlready => "runs_already",
            NotStartedWhy::Other => "other",
        }
    }

    /// The log's words for it (none of them the pass's "the seat waits": it is not waiting).
    fn log_word(self) -> &'static str {
        match self {
            NotStartedWhy::WaitsForOwner => {
                "moved to the next account, not started: its owner starts it"
            }
            NotStartedWhy::StartFailed => {
                "moved to the next account, not started: the start failed"
            }
            NotStartedWhy::RunsAlready => "moved to the next account: it starts or runs already",
            NotStartedWhy::Other => "moved to the next account, not started",
        }
    }
}

fn not_started_why(e: &crate::revive::NotRestarted) -> NotStartedWhy {
    use crate::revive::{NotRestarted as N, Skip as S};
    match e {
        N::Skip(S::HostWaits) => NotStartedWhy::WaitsForOwner,
        N::Skip(S::ModeUnknownWaits) => NotStartedWhy::WaitsForOwner,
        N::Skip(S::Start) => NotStartedWhy::StartFailed,
        N::Running => NotStartedWhy::RunsAlready,
        // a refusal with a reason of its own (a permission that ran out is one): 重開 alone
        // may be refused again, so not "the start failed"
        N::Skip(S::Refused(_)) => NotStartedWhy::Other,
        // another start holds it: which one, and whether it goes through, is not known here
        N::Skip(S::Held) => NotStartedWhy::Other,
        N::Unknown
        | N::Archived
        | N::Unread
        | N::Skip(S::NoConversationId)
        | N::Skip(S::Provider)
        | N::Skip(S::NoMode)
        | N::Skip(S::PersonaGone)
        | N::Skip(S::PersonaText)
        | N::Skip(S::DgrsOff)
        | N::Skip(S::StopUnconfirmed)
        | N::Skip(S::Folder) => NotStartedWhy::Other,
    }
}

/// The fixed code of a refusal, for the log only: never a path, an account or an error's text.
fn not_restarted_code(e: &crate::revive::NotRestarted) -> &'static str {
    use crate::revive::NotRestarted as N;
    match e {
        N::Unknown => "seat_unknown",
        N::Archived => "seat_archived",
        N::Running => "seat_running",
        N::Unread => "library_unread",
        N::Skip(s) => s.as_str(),
    }
}

/// Which of the three relays it was, in the event's `path`.
fn not_started_path(how: RelayHow) -> &'static str {
    match how {
        RelayHow::Handoff => "handoff",
        RelayHow::Rejoined => "rejoin",
        RelayHow::Disabled => "disabled",
        RelayHow::Chosen => "chosen",
    }
}

/// `account.relay_not_started`: these five and nothing else. `to_label` is the name the
/// person gave the account (what the page shows), empty when there is none; never an id.
fn not_started_event(
    seat: &str,
    why: NotStartedWhy,
    auto: bool,
    to_label: &str,
    how: RelayHow,
) -> Value {
    json!({"seat": seat, "why": why.word(), "auto": auto, "to_label": to_label,
        "path": not_started_path(how)})
}

/// The book has the seat on its next account and the start there was refused: nothing tries
/// again (it left the waiting list at the pick), so the page is told, once, by the relay
/// that was refused.
async fn say_not_started(
    st: &AppState,
    seat: &str,
    e: &crate::revive::NotRestarted,
    auto: bool,
    to_label: &str,
    how: RelayHow,
) {
    let why = not_started_why(e);
    tracing::info!(
        seat = %seat,
        class = why.word(),
        code = not_restarted_code(e),
        path = not_started_path(how),
        "account relay: {}",
        why.log_word()
    );
    crate::seats::side_event(
        st,
        "account_relay",
        "account.relay_not_started",
        not_started_event(seat, why, auto, to_label, how),
    )
    .await;
}

/// The pass's log line for a relay that did not go.
fn waits_word(why: &str) -> &'static str {
    if why == "restart_refused" {
        "account relay: moved to the next account and not started (the line above says why)"
    } else {
        "account relay: the seat waits"
    }
}

/// Whether the pass writes `account.relay_failed` for a book move that did not go: not for a
/// refused start, which the relay itself said as `account.relay_not_started` (one event for
/// one failure; the old one's words, "not switched", would be wrong there).
fn pass_says_failed(why: &str) -> bool {
    why != "restart_refused" && why != NOT_RUNNING
}

/// What a seat whose own account freed is told (9ad07 pv22b A).
pub const RESUME_LINE: &str = "(aibd)這一席用的帳號可以再試了,請從剛才中斷的地方接著做。";

/// Is a seat that comes off the waiting list told to go on? Only one of a relay family
/// (`own_full` known) whose own account freed, and not while it is in a turn.
pub fn resume_when_freed(own_full: Option<bool>, in_turn: bool) -> bool {
    own_full == Some(false) && !in_turn
}

/// Types [`RESUME_LINE`] to the seat, and says so in an event.
async fn resume_freed(st: &AppState, seat_id: &str) {
    let typed = match crate::seat_input::user_line(RESUME_LINE) {
        Ok(l) => {
            let (s, sid) = (st.sessions.clone(), seat_id.to_owned());
            matches!(
                tokio::task::spawn_blocking(move || s.write_input(&sid, &l)).await,
                Ok(Ok(_))
            )
        }
        Err(_) => false,
    };
    tracing::info!(seat = %seat_id, typed, "account relay: its own account freed, told to go on");
    crate::seats::side_event(
        st,
        "account_relay",
        "account.resumed",
        json!({"seat": seat_id, "typed": typed}),
    )
    .await;
}

/// The stop and the start of a relay, for a seat [`judged`] let through and nothing else.
/// The account a relay was to go to was taken while its seat was being stopped (it filled, was
/// disabled, lost its cap): the seat runs again where it was, and waits as before.
async fn nowhere_after_stop(st: &AppState, seat_id: &str) -> &'static str {
    if !stopped_for_disable(seat_id) && !person_stopped(seat_id) {
        let started = crate::revive::rejoin_held(st, seat_id).await;
        if stopped_in_the_start(st, seat_id).await {
            return NOT_RUNNING;
        }
        if let Err(e) = started {
            let label = crate::plugins_page::home_now().and_then(|home| {
                let b = read_book(&home);
                let id = b.seats.get(seat_id).cloned().or_else(|| {
                    let run = running()
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    run.get(seat_id).cloned()
                })?;
                Some(b.label(&id))
            });
            // no pass starts it now that it does not run: its person is told
            let label = label.unwrap_or_default();
            say_not_started(st, seat_id, &e, true, &label, RelayHow::Rejoined).await;
            return "restart_refused";
        }
    }
    "all_full"
}

async fn relay_go(
    st: &AppState,
    home: &Path,
    judged: judged::Relayable,
    h: crate::seat_now::Handoff,
    unclosed: usize,
    t: u64,
) -> Result<(), &'static str> {
    let seat_id = judged.seat_id();
    stop_for_relay(st, seat_id).await?;
    if person_stopped(seat_id) {
        return Err(NOT_RUNNING);
    }
    let how = RelayHow::Handoff;
    let (from_label, to_label, direction) = match relay_pick(home, seat_id, judged.family(), how, t)
    {
        Some(p) => p,
        None => {
            crate::seat_now::board().set_handoff(seat_id, h);
            return Err(nowhere_after_stop(st, seat_id).await);
        }
    };
    let conv = crate::seats::new_uuid().map_err(|_| "no_id")?;
    // its account disabled while this relay held it: not started on the next one
    if stopped_for_disable(seat_id) {
        crate::seat_now::board().set_handoff(seat_id, h);
        return Err(DISABLE_STOPPED);
    }
    let session = match crate::revive::start_fresh(st, seat_id, conv.clone()).await {
        Ok(s) => s,
        Err(_) if stopped_while_moving(seat_id) => {
            crate::seat_now::board().set_handoff(seat_id, h);
            return Err(NOT_RUNNING);
        }
        Err(e) => {
            // stopped, not started: the kept resume id is the old one (重開 goes back to it).
            // The handoff goes back on the board and stays there: no pass takes it up again,
            // the seat left the waiting list at the pick
            crate::seat_now::board().set_handoff(seat_id, h);
            say_not_started(st, seat_id, &e, book_moved(seat_id), &to_label, how).await;
            return Err("restart_refused");
        }
    };
    if stopped_for_disable(seat_id) {
        let _ = stop_seat(st, seat_id, true).await;
        crate::seat_now::board().set_handoff(seat_id, h);
        return Err(DISABLE_STOPPED);
    }
    if stopped_in_the_start(st, seat_id).await {
        crate::seat_now::board().set_handoff(seat_id, h);
        return Err(NOT_RUNNING);
    }
    // its countdown is used up by this move: the next one has one of its own
    let _counted = book_move_done(seat_id);
    let (store, sid, old, new) = (
        st.store.clone(),
        seat_id.to_owned(),
        judged.resume_id().map(str::to_owned),
        conv,
    );
    let _ = tokio::task::spawn_blocking(move || {
        let ev = crate::sessions::new_id("ev_").ok()?;
        store
            .swap_resume_id(
                &sid,
                old.as_deref(),
                &new,
                &ev,
                &crate::sessions::now_rfc3339(),
            )
            .ok()
    })
    .await;
    let line = crate::seat_clear::first_line(&h.path, h.sha256.as_deref(), unclosed);
    let line = crate::relay_wait::told(seat_id, &line);
    let typed = first_line_typed(st, seat_id, &session, &line).await;
    if !typed {
        // not used up: the person can still send 請它讀交接單 from the page
        crate::seat_now::board().set_handoff(seat_id, h.clone());
    }
    crate::seats::side_event(
        st,
        "account_relay",
        "account.relay",
        json!({"provider": judged.family(), "from_label": from_label, "to_label": to_label,
            "direction": direction, "seat": seat_id, "session_id": session, "first_line": typed,
            "handoff": true, "how": how.word(), "said": how.said(&to_label)}),
    )
    .await;
    Ok(())
}

/// Why a relay gave a seat up: it was stopped for its disabled account while the relay held it.
pub const DISABLE_STOPPED: &str = "stopped_for_disabled_account";

/// Seats stopped because their account was disabled, and when (afb95 1493ca73d9 (1): a relay
/// that held the seat then must not start it on the next account).
fn disable_stops() -> &'static std::sync::Mutex<BTreeMap<String, std::time::Instant>> {
    static S: std::sync::OnceLock<std::sync::Mutex<BTreeMap<String, std::time::Instant>>> =
        std::sync::OnceLock::new();
    S.get_or_init(Default::default)
}

/// `seat_id` is stopped for its disabled account now.
pub fn mark_disable_stop(seat_id: &str) {
    disable_stops()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(seat_id.to_owned(), std::time::Instant::now());
}

/// Was `seat_id` stopped for its disabled account within [`RELAY_EVERY_S`]? A relay under way
/// then gives it up, before its start and again after it (only the page's ticked 接續 goes on).
pub fn stopped_for_disable(seat_id: &str) -> bool {
    disable_stops()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(seat_id)
        .is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(RELAY_EVERY_S))
}

/// [`stopped_for_disable`] at `began` or later.
fn disable_stopped_since(seat_id: &str, began: std::time::Instant) -> bool {
    disable_stops()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(seat_id)
        .is_some_and(|t| *t >= began)
}

/// The seat's old conversation stopped for sure before a relay starts another (as seat_clear
/// does: a stop aibd could not look at keeps its slot, and a process may still run); not while
/// its own work is under way, unless its wait for that is over ([`stop_forced`]).
async fn stop_for_relay(st: &AppState, seat_id: &str) -> Result<(), &'static str> {
    // switched off since this pass began: a running seat is not stopped
    let home = crate::plugins_page::home_now().ok_or("no_home")?;
    if let Some(why) = relay_unavailable(&home) {
        return Err(why);
    }
    // its person stopped it since this pass looked at it
    if !seat_runs(st, seat_id) {
        return Err(NOT_RUNNING);
    }
    match crate::relay_wait::force_taken(seat_id, now()) {
        Some(f) => stop_forced(st, seat_id, f).await?,
        None => {
            stop_seat(st, seat_id, false).await?;
        }
    }
    crate::relay_wait::moving(seat_id, true);
    Ok(())
}

/// The stop of a seat whose background work was waited for up to the cap, or that the person
/// sends on now (r3 §2.5, §2.6). Everything is read again first, whether it is in a turn last,
/// with nothing awaited between that and the stop; what held it changed: not stopped, and the
/// wait goes on. What still runs after it is said, to the person and to the seat.
async fn stop_forced(
    st: &AppState,
    seat_id: &str,
    f: crate::relay_wait::Force,
) -> Result<(), &'static str> {
    let look = seat_work(st, seat_id).await?;
    // a book that cannot be found says nothing of a stop the person made: taken for one
    let held =
        crate::plugins_page::home_now().is_none_or(|h| held_on_the_list(&read_book(&h), seat_id));
    // a turn that came and went since the force was given counts as one (afb95 r46 N1)
    let in_turn = st.sessions.in_turn(seat_id)
        || worked_since(
            &f.seen,
            &seen_of(st, seat_id),
            limit_failed_at(seat_id).as_deref(),
        );
    if let Err(why) = crate::relay_wait::may_stop(&f, look.wait, held, in_turn) {
        if !held && wait_noted(st, seat_id, look.wait, look.work, true).await {
            let _ = crate::relay_wait::spent(seat_id);
        }
        return Err(why);
    }
    let clean = stop_running(st, &look.running).await?;
    if look.wait.is_none() {
        return Ok(());
    }
    let after = tokio::task::spawn_blocking(move || {
        let now = procs_read().map(|(_, starts)| starts);
        crate::relay_wait::after_stop(&look.progs, now.as_ref())
    })
    .await
    .ok()
    .flatten();
    let stop = crate::relay_wait::stop_word(&clean);
    let e = crate::relay_wait::forced_event(seat_id, &f, stop, after.as_ref(), now());
    crate::relay_wait::went_forced(seat_id, after.map(|a| a.1).unwrap_or_default());
    crate::seats::side_event(st, "account_relay", "account.relay_forced", e).await;
    Ok(())
}

/// The seat's conversations stopped for sure. `emergency` (its account disabled, afb95
/// REVIEW-acct-disable-r1-3q §1: stopping the spending comes first): its own work under way
/// does not keep it running and is said back; else that work keeps it ([`busy_why`], L1).
async fn stop_seat(
    st: &AppState,
    seat_id: &str,
    emergency: bool,
) -> Result<(Option<&'static str>, Option<bool>), &'static str> {
    let look = seat_work(st, seat_id).await?;
    // a relay waits on the reason in three states, and the wait is kept and said
    let busy = if emergency { look.busy } else { look.wait };
    if let Some(why) = busy.filter(|_| !emergency) {
        wait_noted(st, seat_id, Some(why), look.work, false).await;
        return Err(why);
    }
    stop_running(st, &look.running).await?;
    Ok((busy, look.lease))
}

/// Stops them, each for sure (`stop_unconfirmed` when one keeps its slot), and whether each
/// stop saw everything gone (`false`: only everything it could see).
async fn stop_running(st: &AppState, running: &[String]) -> Result<Vec<bool>, &'static str> {
    let mut clean = Vec::new();
    for id in running {
        let s = st.sessions.clone();
        let id = id.clone();
        let stopped =
            tokio::task::spawn_blocking(move || s.stop(&id, crate::sessions::DEFAULT_GRACE)).await;
        if !matches!(stopped, Ok(Ok(ref r)) if !r.holds_slot) {
            return Err("stop_unconfirmed");
        }
        let view = stopped.ok().and_then(Result::ok).and_then(|r| r.stop);
        clean.push(view.is_some_and(|v| v.status == "clean"));
    }
    Ok(clean)
}

/// One look at a seat before it is stopped.
struct SeatWork {
    running: Vec<String>,
    /// [`busy_why`]: what the disable path and its dry answer say.
    busy: Option<&'static str>,
    /// [`crate::relay_wait::wait_why`]: what a relay waits for.
    wait: Option<&'static str>,
    lease: Option<bool>,
    /// A receipt run it asked for under way (`None`: not read).
    receipts: Option<bool>,
    work: crate::relay_wait::Work,
    /// The processes of `work`: which of them a forced stop left is told by these.
    progs: Vec<crate::relay_wait::Prog>,
}

/// A seat's live conversations, and its work under way that stopping it would kill
/// ([`busy_why`], looked at right before the stop); `stop_unconfirmed` when a stop aibd could
/// not look at keeps its slot.
async fn seat_work(st: &AppState, seat_id: &str) -> Result<SeatWork, &'static str> {
    let mine: Vec<_> = st
        .sessions
        .list()
        .into_iter()
        .filter(|x| x.seat_id.as_deref() == Some(seat_id))
        .collect();
    if mine
        .iter()
        .any(|x| x.holds_slot && x.state == "stop_unconfirmed")
    {
        return Err("stop_unconfirmed");
    }
    let running: Vec<String> = mine
        .iter()
        .filter(|x| matches!(x.state, "running" | "pending"))
        .map(|x| x.id.clone())
        .collect();
    // L1: the seat's own work still under way is not stopped (looked at right before the stop)
    let roots: Vec<u32> = mine
        .iter()
        .filter(|x| x.state == "running" && x.pid != 0)
        .map(|x| x.pid)
        .collect();
    let code = seat_id.strip_prefix("seat_").unwrap_or(seat_id).to_owned();
    let (lease, known, kids, progs) = tokio::task::spawn_blocking(move || {
        let views = crate::hosts::probe();
        let lease = views.as_deref().is_some_and(|v| lease_busy(v, &code));
        let file_there = std::fs::symlink_metadata(aib_lease::hosts::config_path()).is_ok();
        let known = lease_state(views.as_deref(), file_there, &code);
        let mut progs = Vec::new();
        let kids: Option<Vec<String>> = procs_read().map(|(p, starts)| {
            for r in &roots {
                let (names, pids) = work_found(*r, &p);
                progs.extend(names.into_iter().zip(pids).map(|(name, pid)| {
                    let start = starts.get(&pid).copied().unwrap_or(0);
                    crate::relay_wait::Prog { pid, start, name }
                }));
            }
            progs.iter().map(|p| p.name.clone()).collect()
        });
        (lease, known, kids, progs)
    })
    .await
    .map_err(|_| "procs_unread")?;
    let receipts = crate::receipt_run::seat_in_flight_read(seat_id);
    let n = kids.as_ref().map(Vec::len);
    let busy = busy_why(lease, receipts == Some(true), n);
    let wait = crate::relay_wait::wait_why(known, receipts, n);
    if let (Some(why), Some(k)) = (busy, kids.as_deref().filter(|k| !k.is_empty())) {
        tracing::info!(seat = %seat_id, why, n = k.len(), procs = ?work_names(k), "seat work: under way");
    }
    Ok(SeatWork {
        running,
        busy,
        wait,
        lease: known,
        receipts,
        work: crate::relay_wait::Work::of(kids.as_deref()),
        progs,
    })
}

/// Does `code` hold or wait for a test machine, as far as can be told (afb95 ec66855e07 N3)?
/// `None` when the hosts file is there and does not read, or a machine did not answer (who holds
/// it is not known); no hosts file holds none.
pub fn lease_state(
    views: Option<&[aib_lease::hosts::HostView]>,
    file_there: bool,
    code: &str,
) -> Option<bool> {
    let Some(v) = views else {
        return (!file_there).then_some(false);
    };
    if lease_busy(v, code) {
        return Some(true);
    }
    if v.iter().any(|h| h.why.is_some()) {
        return None;
    }
    Some(false)
}

/// What the pass says of a try that did not go, when the seat had been let go at the cap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TrySaid {
    /// Its wait, with the time of its next countdown.
    Waits,
    /// A wait for this very reason, not said by the stop.
    Noted,
    /// The person stopped it.
    Stopped,
    /// `account.relay_failed` with the reason.
    Failed,
}

/// One event for each [`crate::relay_wait::Force`] that did not end in a move: `back`, the try
/// did not come to the stop and it was given back; `spent`, it was used and the stop said
/// nothing (aeb5c r5 L1). `mark`: a book move that comes off the list, which the lines after
/// this say.
fn after_try(why: &str, back: bool, spent: bool, mark: bool) -> Option<TrySaid> {
    if !back && !spent {
        return None;
    }
    if why == crate::relay_wait::HELD {
        return Some(TrySaid::Stopped);
    }
    let stays = crate::relay_wait::keeps_waiting(why);
    if stays {
        return Some(if back { TrySaid::Waits } else { TrySaid::Noted });
    }
    // off the waiting list: nothing to count down to
    if mark || why == "no_longer_waits" {
        return None;
    }
    if back {
        return Some(TrySaid::Waits);
    }
    pass_says_failed(why).then_some(TrySaid::Failed)
}

/// Says it. `wait`: the seat's, as the try left it.
fn try_said(
    st: &AppState,
    rt: &tokio::runtime::Handle,
    seat: &str,
    why: &'static str,
    wait: Option<crate::relay_wait::Wait>,
    say: TrySaid,
) {
    match say {
        TrySaid::Waits => {
            if let Some(w) = wait {
                let e = crate::relay_wait::waits_event(seat, &w);
                append_event(st, "account.relay_waits", e);
            }
        }
        TrySaid::Noted => {
            let none = crate::relay_wait::Work::default();
            rt.block_on(wait_noted(st, seat, Some(why), none, true));
        }
        TrySaid::Stopped => cap_chosen(seat, false),
        TrySaid::Failed => {
            let e = json!({"seat": seat, "why": why, "auto": true});
            append_event(st, "account.relay_failed", e);
        }
    }
}

static RELAYING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn state_slot() -> &'static std::sync::OnceLock<(AppState, tokio::runtime::Handle)> {
    static S: std::sync::OnceLock<(AppState, tokio::runtime::Handle)> = std::sync::OnceLock::new();
    &S
}

/// At server start (and on every new `等接替`): the relay pass runs on
/// [`crate::timers::ACCOUNT_RELAY`] while a seat waits, and not otherwise. (No pass moves the
/// order: Andy 12-15, the order is the only rule.)
pub fn ensure_started(st: Option<AppState>) {
    if let Some(st) = st {
        if let Ok(h) = tokio::runtime::Handle::try_current() {
            // the first time only: the seats left on the list by the aibd before this one
            let first = state_slot().set((st, h)).is_ok();
            if let Some(home) = crate::plugins_page::home_now().filter(|_| first) {
                let left = read_book(&home).waiting.into_keys().collect();
                *crate::relay_wait::carried() = crate::relay_wait::Carried::found(left, now());
            }
        }
    }
    let Some((st, rt)) = state_slot().get().cloned() else {
        return;
    };
    let Some(home) = crate::plugins_page::home_now() else {
        return;
    };
    let waiting =
        |h: &Path| crate::plugins_page::builtin_on(h, PLUGIN) && !read_book(h).waiting.is_empty();
    use std::sync::atomic::Ordering;
    if !waiting(&home) || RELAYING.swap(true, Ordering::SeqCst) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("aibd-account-relay".into())
        .spawn(move || {
            let op = crate::timers::ACCOUNT_RELAY.begin(None);
            while waiting(&home) && op.tick() {
                let seats: Vec<String> = read_book(&home).waiting.keys().cloned().collect();
                for seat in seats {
                    if relay_unavailable(&home).is_some() {
                        break;
                    }
                    let began = now();
                    let r = rt.block_on(relay_one(&st, &home, &seat));
                    // switched off while this one was looked at: not a try that failed
                    if r == Err(PLUGIN_OFF) {
                        break;
                    }
                    let spent = crate::relay_wait::spent(&seat);
                    if r.is_ok() {
                        wait_moved(&st, &seat);
                    }
                    if let Err(why) = r {
                        tracing::info!(seat = %seat, why, "{}", waits_word(why));
                        crate::relay_wait::moving(&seat, false);
                        let (back, wait) = {
                            let mut w = crate::relay_wait::waits();
                            let back = crate::relay_wait::not_gone(&mut w, &seat, began, now());
                            (back, w.get(&seat).cloned())
                        };
                        let letter = why == "seat_busy" && wait.is_some();
                        let mark = book_moved(&seat) && !letter;
                        if let Some(say) = after_try(why, back, spent, mark) {
                            try_said(&st, &rt, &seat, why, wait, say);
                        }
                        // a letter on its way to a seat that waits for its own work: it waits
                        // on, as it was said to
                        if letter {
                            continue;
                        }
                        // its own work is under way: it stays on the list, its mark kept, and
                        // goes once that is over (the wait itself was said by the stop)
                        if crate::relay_wait::keeps_waiting(why) {
                            continue;
                        }
                        // an automatic move that could not go: said once, and not tried again
                        // for RELAY_EVERY_S (no card every look for a seat that cannot move)
                        if move_failed(&seat) {
                            // (one its account refused waits on: it is told when that frees)
                            if !stays_listed(&seat) {
                                let _ = with_book(&home, |b| {
                                    b.waiting.remove(&seat);
                                });
                            }
                            if pass_says_failed(why) {
                                append_event(
                                    &st,
                                    "account.relay_failed",
                                    json!({"seat": seat, "why": why, "auto": true}),
                                );
                            }
                        }
                    }
                }
            }
            RELAYING.store(false, Ordering::SeqCst);
        });
    if spawned.is_err() {
        RELAYING.store(false, Ordering::SeqCst);
    }
}

// ---- the acts ----

fn refuse(status: StatusCode, reason: &str) -> Response {
    (
        status,
        Json(json!({"code": "refused", "reason": reason,
            "request_id": crate::guard::request_id()})),
    )
        .into_response()
}

fn home_or_refuse() -> Result<PathBuf, Box<Response>> {
    crate::plugins_page::home_now()
        .ok_or_else(|| Box::new(refuse(StatusCode::INTERNAL_SERVER_ERROR, "no_home")))
}

/// The ids of seats whose session is live now.
fn live_seats(st: &AppState) -> Vec<String> {
    st.sessions
        .list()
        .into_iter()
        .filter(|r| matches!(r.state, "running" | "pending"))
        .filter_map(|r| r.seat_id)
        .collect()
}

/// `acct_list`: each family, its accounts in order, what they hold now. No key, no token, no
/// folder.
/// `usage` is each account's quota windows by account id ([`usage_rows`]).
pub fn list_body(home: &Path, on: bool, live: &[String], usage: &Value, t: u64) -> Value {
    let book = read_book(home);
    let run = running()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    let mut providers = Vec::new();
    for name in aib_seatopen::AIB2_BRANDS {
        let f = family(name);
        let order = if f.is_some() {
            book.ordered(name)
        } else {
            vec![first_id(name)]
        };
        let accounts: Vec<Value> = order
            .iter()
            .map(|id| {
                let a = book.account(id);
                // 9ad07 12-15 ①: a seat counts on the account its program started with
                let using = live
                    .iter()
                    .filter(|s| {
                        run.get(*s)
                            .filter(|x| x.split(':').next() == Some(*name))
                            .or_else(|| book.seats.get(*s))
                            .map_or(*id == first_id(name), |x| x == id)
                    })
                    .count();
                let guard = match (f, a) {
                    (Some(f), Some(_)) => first_folder_now(f)
                        .zip(folder_of(home, id))
                        .map(|(first, dir)| guard_of(f, &dir, &first).word())
                        .unwrap_or("missing"),
                    _ => "na",
                };
                json!({
                    "id": id,
                    "label": book.label(id),
                    "label_kind": book.label_kind(id),
                    "method": a.map_or("oauth", |a| a.method.as_str()),
                    "key_last4": a.and_then(|a| a.key_last4.clone()),
                    "first": *id == first_id(name),
                    "state": if book.full(id, t) { "limit" } else { "ok" },
                    // SPEC A: the 算力來源 badge's colour (正常 / 快用完 / 到上限)
                    "level": book.level(id, t),
                    // 9ad07 12-15 A: when an account at its limit frees (幾點恢復)
                    // its payment or its login refused: no time says when it is good again
                    "trouble": book.trouble_at(id, t).map(|x| x.kind.as_str()),
                    "retry_at": book.trouble_at(id, t).map(|x| x.at + x.lasts()),
                    // a key aibd never takes on its own, and why
                    "not_auto": book.not_auto(id),
                    "limited_until": book.limits.get(id.as_str()).map(|l| l.until).filter(|u| *u > t),
                    // 9ad07 12-15 B, D: a key has no end; its spend is aibd's own count
                    "expires_said": if a.is_some_and(|a| a.method == "api_key") { KEY_NO_END } else { crate::account_usage::RENEWS_UNKNOWN },
                    "spent_said": a.is_some_and(|a| a.method == "api_key").then_some(KEY_SPENT_LOCAL),
                    "expires_code": if a.is_some_and(|a| a.method == "api_key") { EXPIRES_KEY_NO_END } else { EXPIRES_UNKNOWN },
                    "spent_code": a.is_some_and(|a| a.method == "api_key").then_some(SPENT_LOCAL),
                    "seats_using": using,
                    "usage": usage.get(id.as_str()).cloned().unwrap_or_else(|| json!([])),
                    "guard": guard,
                    "browser": book.browsers.get(id.as_str()),
                    "cap_usd": book.key_caps_usd.get(id.as_str()).copied(),
                    "spent_usd": book.spent_at(id, t),
                    // 「12/15 起重新累計」: since when a key's spend counts (a key account only)
                    "spent_since": a.filter(|a| a.method == "api_key").and(book.spend_reset_v2.as_ref()).map(|r| r.at),
                    "cap_reached": book.cap_reached_at(id, t),
                    // DESIGN-acct-disable §5: 「已停用 · HH:MM」
                    "disabled_at": book.disabled.get(id.as_str()).map(|d| d.at),
                    "disabled_by": book.disabled.get(id.as_str()).map(|d| d.by.clone()),
                    // b58db 12-16: the seats that left a lease when it was disabled; null when none
                    "lease_left": book.disabled.get(id.as_str()).map(|d| &d.lease_left).filter(|v| !v.is_empty()),
                    // agy (5B): logged in by hand into its folder; null for the others
                    "logged_in": (*name == "agy").then(|| usable(home, id)),
                })
            })
            .collect();
        // no account a new seat would open with (a key aibd may not take is none)
        let all_full = order
            .iter()
            .all(|id| book.full(id, t) || !book.may_take(id, None));
        // Andy 12-15 (the order is the only rule): when the account a new seat takes now is not
        // the first, the soonest one ranked above it frees; new seats go back to it then
        let ahead_earliest_reset = book.pick(name, t).ok().and_then(|now_on| {
            order
                .iter()
                .take_while(|id| **id != now_on)
                .filter_map(|id| book.frees_at(id, t))
                .filter(|u| *u > t)
                .min()
        });
        providers.push(json!({
            "provider": name,
            "supported": f.is_some(),
            "api_key": f.is_some_and(|f| f.api_key),
            "accounts": accounts,
            "all_full": all_full,
            "all_disabled": book.all_disabled(name),
            "earliest_reset": if all_full { book.pick(name, t).err() } else { None },
            "ahead_earliest_reset": ahead_earliest_reset,
            "last_relay": book.last_relay.get(*name).cloned(),
        }));
    }
    // each seat with an order of its own: as kept (ids no longer accounts left out) and as used
    let mut seat_orders = serde_json::Map::new();
    for (seat, ids) in &book.seat_order {
        let Some(fam) = SEAT_ORDER_FAMILIES.iter().find(|f| {
            ids.first()
                .is_some_and(|i| i.split(':').next() == Some(**f))
        }) else {
            continue;
        };
        let all = book.ordered(fam);
        let custom: Vec<&String> = ids.iter().filter(|i| all.contains(i)).collect();
        seat_orders.insert(
            seat.clone(),
            json!({"provider": fam, "custom": custom, "order": book.ordered_with(fam, Some(seat))}),
        );
    }
    json!({"state": "ok", "plugin_on": on, "providers": providers,
        // why nothing is relayed, as a code the page words; null while it is on
        "relay_unavailable": (!on).then_some(PLUGIN_OFF),
        "seat_orders": seat_orders,
        // SPEC A: each seat's own 算力來源 and how it stands (the badge's 警告色 is pin_full)
        "seat_pinned": pins_when(on, seat_pins(&book, &run, t)),
        "seat_accounts": book.seats,
        // 9ad07 12-15 ①: what each live seat's program runs now (the card shows this one)
        "seat_running": seats_running(live, &run),
        // b58db 12-17: a page that opens again reads the moves under way and the stops
        "relay_countdown": countdowns_said(),
        "relay_held": book.relay_held.keys().collect::<Vec<_>>(),
        "terms_note": "請確認各家服務條款是否允許多帳號"})
}

pub async fn list_act(st: AppState) -> Response {
    let home = match home_or_refuse() {
        Ok(h) => h,
        Err(r) => return *r,
    };
    let on = crate::plugins_page::builtin_on(&home, PLUGIN);
    let live = live_seats(&st);
    // 9ad07 12-15 A: each account's own kept readings (they outlive a restart and say when they
    // were seen); this run's readings for an account with none kept yet
    let mut by_account = crate::account_usage::by_account(
        &crate::account_usage::stored(),
        i64::try_from(now()).unwrap_or(i64::MAX),
    );
    for (id, w) in seen()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
    {
        by_account.entry(id.clone()).or_insert_with(|| w.clone());
    }
    let rows = usage_rows(on, &crate::usage::quotas().body(), &by_account);
    let mut body = list_body(&home, on, &live, &rows, now());
    // 9ad07 12-15 ③: the live seats whose relay waits for the owner's 「立即切換」
    let dgrs_on = crate::seat_input::dgrs_input_on();
    let mut owner = Vec::new();
    for seat in &live {
        let (store, id) = (st.store.clone(), seat.clone());
        let meta = tokio::task::spawn_blocking(move || store.seat_meta(&id))
            .await
            .ok()
            .and_then(Result::ok)
            .flatten();
        if relay_needs_owner(meta.as_ref(), dgrs_on) {
            owner.push(seat.clone());
        }
    }
    body["seat_relay_owner"] = json!(owner);
    // afb95 r1 N3: a preview on its parent's accounts says so, and since when
    body["from_parent"] = from_parent_said();
    Json(body).into_response()
}

/// An API key as its family writes them (printable; codex: `sk-`, 20–200 characters; claude:
/// `sk-ant-`, 20–300).
pub fn key_ok(family_name: &str, key: &str) -> bool {
    let printable = key.chars().all(|c| c.is_ascii_graphic());
    match family_name {
        "codex" => key.starts_with("sk-") && (20..=200).contains(&key.len()) && printable,
        "claude" => key.starts_with("sk-ant-") && (20..=300).contains(&key.len()) && printable,
        _ => false,
    }
}

fn last4(key: &str) -> String {
    key.chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect()
}

/// A label: trimmed, 1–[`LABEL_MAX`] characters, no control or direction character.
pub fn label_ok(s: &str) -> Option<String> {
    let t = s.trim();
    let n = t.chars().count();
    ((1..=LABEL_MAX).contains(&n)
        && !t
            .chars()
            .any(|c| c.is_control() || aib_plugin::info::is_direction_control(c) || hidden(c)))
    .then(|| t.to_owned())
}

/// A character that shows nothing (N2, f163c REVIEW-chain 1b78): zero-width and direction marks,
/// joiners, the byte order mark, the soft hyphen, the Arabic letter mark and the Mongolian vowel
/// separator; a name with one looks like another.
fn hidden(c: char) -> bool {
    crate::allowlist::is_invisible_format(c) || matches!(c, '\u{00ad}' | '\u{061c}' | '\u{180e}')
}

/// Another account of `family` (not `id`) already has the name `label`, the letter case aside
/// (N2; r4 N7 `Work` / `work`): two that look the same cannot be told apart on a card.
pub fn label_taken(book: &Book, family: &str, id: Option<&str>, label: &str) -> bool {
    book.ordered(family).iter().any(|other| {
        Some(other.as_str()) != id && book.label(other).to_lowercase() == label.to_lowercase()
    })
}

/// The end of account `a`'s key or id, shown beside its name on a card (N2).
fn tail(a: &Account) -> String {
    let s = a.key_last4.clone().unwrap_or_else(|| a.id.clone());
    let n = s.chars().count();
    s.chars().skip(n.saturating_sub(4)).collect()
}

/// An API key while it is in this process's memory (c2f0b CHECK-cargo-audit-3, 12-05: a key
/// that only the system store hands to aibd must not stay readable on the freed heap). The
/// bytes are overwritten when the value is dropped, wherever that happens: a key held past its
/// time, one asked with another label, an early return. `Debug` shows the length, never the key.
///
/// Not covered: the request body the key arrived in (the JSON value and the bytes under it)
/// is not this type; the copies handed to the system store and to the provider's login are
/// overwritten where they are made.
pub struct ApiKey(Vec<u8>);

/// Overwrites `bytes` in place with volatile writes (zeroize: the compiler may not remove a
/// write to memory that is freed right after); the length stays.
fn wipe(bytes: &mut [u8]) {
    use zeroize::Zeroize;
    bytes.zeroize();
}

impl From<String> for ApiKey {
    /// Takes the string's own buffer: no second copy of the key is made.
    fn from(s: String) -> Self {
        ApiKey(s.into_bytes())
    }
}

impl From<&str> for ApiKey {
    fn from(s: &str) -> Self {
        ApiKey(s.as_bytes().to_vec())
    }
}

impl std::ops::Deref for ApiKey {
    type Target = str;
    fn deref(&self) -> &str {
        // made from a str and never changed while it lives
        std::str::from_utf8(&self.0).unwrap_or("")
    }
}

impl Drop for ApiKey {
    fn drop(&mut self) {
        // the whole allocation, not only the key's length: a buffer that came from a parser may
        // hold more than its length (c2f0b N1). zeroize's Vec clears up to the capacity.
        use zeroize::Zeroize;
        self.0.zeroize();
    }
}

impl Clone for ApiKey {
    fn clone(&self) -> Self {
        ApiKey(self.0.clone())
    }
}

impl PartialEq for ApiKey {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl Eq for ApiKey {}

impl std::fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ApiKey({} bytes)", self.0.len())
    }
}

/// The line the provider's key login reads: the key and a newline, in a buffer made at its
/// final size (growing it would leave a copy of the key behind in the old allocation).
fn key_line(key: &ApiKey) -> Vec<u8> {
    let mut line = Vec::with_capacity(key.len() + 1);
    line.extend_from_slice(key.as_bytes());
    line.push(b'\n');
    line
}

/// What `acct_add` asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddAsk {
    pub provider: String,
    pub label: String,
    pub method: String,
    pub key: Option<ApiKey>,
    pub ticket: Option<String>,
    /// The browser the new account's sign-in opens in ([`browser_ok`]).
    pub browser: Option<String>,
}

/// A browser id aibd can open ([`crate::relogin_browser::BROWSERS`]).
pub fn browser_ok(id: &str) -> bool {
    crate::relogin_browser::BROWSERS.iter().any(|b| b.id == id)
}

/// The browser a sign-in of an account opens in: the account's own when it has one, else the
/// one the page asked (its choice for the family); none of either ⇒ none.
pub fn pick_browser<'a>(account: Option<&'a str>, asked: Option<&'a str>) -> Option<&'a str> {
    account.or(asked)
}

/// `acct_browser`'s body: `{type, id, browser: <id> | null}`, these keys and no other.
pub fn asked_browser(body: &Value) -> Option<(String, Option<String>)> {
    let o = body.as_object()?;
    if o.keys()
        .any(|k| !matches!(k.as_str(), "type" | "id" | "browser"))
    {
        return None;
    }
    let id = o.get("id")?.as_str()?.to_owned();
    let browser = match o.get("browser")? {
        Value::Null => None,
        v => Some(v.as_str()?.to_owned()),
    };
    if browser.as_deref().is_some_and(|b| !browser_ok(b)) {
        return None;
    }
    Some((id, browser))
}

/// Is `id` an account of a family aibd relays (its first account included)?
pub fn known_account(book: &Book, id: &str) -> bool {
    let fam = id.split(':').next().unwrap_or_default();
    family(fam).is_some() && book.ordered(fam).iter().any(|x| x == id)
}

/// `acct_browser`, for the built-in page of this pairing (no fingerprint: only a preference).
pub async fn browser_act(st: AppState, body: Value) -> Response {
    let Some((id, browser)) = asked_browser(&body) else {
        return refuse(StatusCode::BAD_REQUEST, "bad_acct_browser");
    };
    let home = match home_or_refuse() {
        Ok(h) => h,
        Err(r) => return *r,
    };
    let book = read_book(&home);
    if !known_account(&book, &id) {
        return refuse(StatusCode::NOT_FOUND, "acct");
    }
    if book.browsers.get(&id) == browser.as_ref() {
        return crate::repos::nothing_to_do("browser_unchanged");
    }
    let saved = with_book(&home, |b| match &browser {
        Some(w) => {
            b.browsers.insert(id.clone(), w.clone());
        }
        None => {
            b.browsers.remove(&id);
        }
    });
    if saved.is_err() {
        return refuse(StatusCode::INTERNAL_SERVER_ERROR, "book_not_written");
    }
    crate::seats::side_event(
        &st,
        "account_relay",
        "account.browser",
        json!({"id": id, "browser": browser}),
    )
    .await;
    Json(json!({"done": true, "browser": browser})).into_response()
}

/// `acct_label`'s body: `{type, id, label}`, these keys and no other; the label as [`label_ok`].
pub fn asked_label(body: &Value) -> Option<(String, String)> {
    let o = body.as_object()?;
    if o.keys()
        .any(|k| !matches!(k.as_str(), "type" | "id" | "label"))
    {
        return None;
    }
    let id = o.get("id")?.as_str()?.to_owned();
    let label = label_ok(o.get("label")?.as_str()?)?;
    Some((id, label))
}

/// Renames account `id` in `book` (the first account's name is kept beside the accounts).
pub fn set_label(book: &mut Book, id: &str, label: &str) {
    if id.ends_with(":first") {
        book.first_labels.insert(id.to_owned(), label.to_owned());
    } else if let Some(a) = book.accounts.iter_mut().find(|a| a.id == id) {
        a.label = label.to_owned();
    }
}

/// `acct_label`, for the built-in page of this pairing (no fingerprint: only a name).
pub async fn label_act(st: AppState, body: Value) -> Response {
    let Some((id, label)) = asked_label(&body) else {
        return refuse(StatusCode::BAD_REQUEST, "bad_acct_label");
    };
    let home = match home_or_refuse() {
        Ok(h) => h,
        Err(r) => return *r,
    };
    let book = read_book(&home);
    if !known_account(&book, &id) {
        return refuse(StatusCode::NOT_FOUND, "acct");
    }
    if book.label(&id) == label {
        return crate::repos::nothing_to_do("label_unchanged");
    }
    let fam = id.split(':').next().unwrap_or_default();
    if label_taken(&book, fam, Some(&id), &label) {
        return refuse(StatusCode::CONFLICT, "label_taken");
    }
    let saved = with_book(&home, |b| set_label(b, &id, &label));
    if saved.is_err() {
        return refuse(StatusCode::INTERNAL_SERVER_ERROR, "book_not_written");
    }
    crate::seats::side_event(
        &st,
        "account_relay",
        "account.labeled",
        json!({"id": id, "label": label}),
    )
    .await;
    Json(json!({"done": true, "label": label})).into_response()
}

/// The browser account `id`'s sign-in opens in, as the book keeps it now.
pub fn browser_of(id: &str) -> Option<String> {
    let home = crate::plugins_page::home_now()?;
    read_book(&home).browsers.get(id).cloned()
}

/// `acct_add`'s body: these keys and no other; a key only with `api_key` and no ticket.
///
/// The key's own string is moved out of `body` (c2f0b L2): what is left there is `null`, so
/// no second copy of the key waits in the request value to be dropped unwiped.
pub fn asked_add(body: &mut Value) -> Option<AddAsk> {
    let o = body.as_object_mut()?;
    if o.keys().any(|k| {
        !matches!(
            k.as_str(),
            "type" | "provider" | "label" | "method" | "key" | "ticket" | "browser"
        )
    }) {
        return None;
    }
    let key = match o.get_mut("key").map(Value::take) {
        None => None,
        Some(Value::String(k)) => Some(ApiKey::from(k)),
        Some(_) => return None,
    };
    let s = |k: &str| o.get(k).map(|v| v.as_str().map(str::to_owned));
    let ask = AddAsk {
        provider: s("provider")??,
        label: s("label")??,
        method: s("method")??,
        key,
        ticket: match s("ticket") {
            None => None,
            Some(v) => Some(v?),
        },
        browser: match s("browser") {
            None => None,
            Some(v) => Some(v?).filter(|b| browser_ok(b)),
        },
    };
    if o.contains_key("browser") && ask.browser.is_none() {
        return None;
    }
    match (ask.method.as_str(), &ask.key, &ask.ticket) {
        ("oauth", None, _) | ("api_key", None, Some(_)) | ("api_key", Some(_), None) => Some(ask),
        _ => None,
    }
}

fn add_ask(
    provider: &str,
    label: &str,
    method: &str,
    last4: Option<&str>,
    by: String,
) -> crate::owner_ok::Ask {
    let how = match last4 {
        Some(l) => format!("API Key …{l}"),
        None => "OAuth".to_owned(),
    };
    crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation: OP_ADD,
        resource: format!("加入 {provider} 帳號「{label}」({how})"),
        params: serde_json::to_vec(
            &json!({"provider": provider, "label": label, "method": method, "key_last4": last4}),
        )
        .unwrap_or_default(),
        by,
    }
}

fn add_shown(provider: &str, label: &str, last4: Option<&str>) -> Value {
    json!([
        {"k": "家", "v": provider},
        {"k": "名稱", "v": label},
        {"k": "方式", "v": last4.map_or("OAuth(接著在瀏覽器登入)".to_owned(), |l| format!("API Key …{l}"))},
        {"k": "", "v": "請確認各家服務條款是否允許多帳號"},
    ])
}

/// An API key waiting for the owner's yes, bound to its ticket and what was asked.
struct Held {
    ask: (String, String, String),
    key: ApiKey,
    at: u64,
}

fn held() -> std::sync::MutexGuard<'static, BTreeMap<String, Held>> {
    static H: std::sync::Mutex<BTreeMap<String, Held>> = std::sync::Mutex::new(BTreeMap::new());
    H.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Takes the key held for `ticket` when it was asked with the same provider, label and method
/// and is not older than [`KEY_HOLD_S`]; used once either way.
fn take_key(ticket: &str, ask: &(String, String, String), t: u64) -> Option<ApiKey> {
    let mut h = held();
    h.retain(|_, v| t.saturating_sub(v.at) < KEY_HOLD_S);
    let v = h.remove(ticket)?;
    (v.ask == *ask).then_some(v.key)
}

pub(crate) fn asked_with_ticket(
    ask: &crate::owner_ok::Ask,
    shown: Value,
) -> (Response, Option<String>) {
    match crate::owner_ok::ask(ask) {
        crate::owner_ok::Asked::Ticket(t) => {
            let sha = crate::owner_ok::params_sha256(&ask.params);
            let words = crate::owner_ok::plain_words(ask.operation, &ask.params)
                .unwrap_or_else(|| ask.resource.clone());
            (
                (
                    StatusCode::ACCEPTED,
                    Json(
                        json!({"done": false, "ticket": t, "reason": "owner_check_pending",
                        "sha8": sha.get(..8), "words": words, "shown": shown}),
                    ),
                )
                    .into_response(),
                Some(t),
            )
        }
        crate::owner_ok::Asked::Unavailable(why) => {
            let mut v = crate::owner_ok::refusal(why);
            v["request_id"] = json!(crate::guard::request_id());
            ((StatusCode::FORBIDDEN, Json(v)).into_response(), None)
        }
    }
}

/// Why an `acct_add` of `method` for `provider` cannot go on here: an OAuth account whose login
/// [`crate::provider_login::gate`] would refuse (a preview logs in through its parent:
/// `login_in_parent`). An API key needs no login and is never refused here.
pub fn oauth_refusal(
    method: &str,
    provider: &str,
    in_preview: bool,
    on_windows: bool,
    now: std::time::Instant,
) -> Option<(StatusCode, &'static str)> {
    if method != "oauth" {
        return None;
    }
    crate::provider_login::gate(provider, in_preview, on_windows, now).err()
}

/// A preview on its parent's accounts adds, removes and logs out none: the folders are the
/// parent's (DESIGN-usage-limit-relay §3).
pub const PREVIEW_PARENTS: &str = "preview_accounts_are_the_parents";

/// `acct_add`, for the built-in page `by` (the request body is never written anywhere: A2).
pub async fn add_act(st: AppState, mut body: Value, by: String) -> Response {
    if accounts_are_parents() {
        return refuse(StatusCode::FORBIDDEN, PREVIEW_PARENTS);
    }
    let Some(req) = asked_add(&mut body) else {
        return refuse(StatusCode::BAD_REQUEST, "bad_acct_add");
    };
    drop(body);
    let Some(f) = family(&req.provider) else {
        return refuse(StatusCode::CONFLICT, "not_supported");
    };
    let Some(label) = label_ok(&req.label) else {
        return refuse(StatusCode::BAD_REQUEST, "bad_acct_add");
    };
    if req.method == "api_key" && !f.api_key {
        return refuse(StatusCode::CONFLICT, "not_supported");
    }
    // ebab8 11-28 10:27 (Andy's preview n=46): an OAuth account whose login cannot start here
    // is refused before the card, the folder and the book (the empty-trash rule #8's way)
    if let Some((status, why)) = oauth_refusal(
        &req.method,
        f.name,
        crate::preview::is_preview(),
        cfg!(windows),
        std::time::Instant::now(),
    ) {
        return refuse(status, why);
    }
    let home = match home_or_refuse() {
        Ok(h) => h,
        Err(r) => return *r,
    };
    if !crate::plugins_page::builtin_on(&home, PLUGIN) {
        return refuse(StatusCode::CONFLICT, "plugin_off");
    }
    if read_book(&home).ordered(f.name).len() >= PER_FAMILY_MAX {
        return refuse(StatusCode::CONFLICT, "too_many");
    }
    if label_taken(&read_book(&home), f.name, None, &label) {
        return refuse(StatusCode::CONFLICT, "label_taken");
    }
    let key_of = (req.provider.clone(), label.clone(), req.method.clone());
    let asked4 = match (&req.key, &req.ticket) {
        (Some(k), None) => {
            if !key_ok(f.name, k) {
                return refuse(StatusCode::BAD_REQUEST, "bad_key");
            }
            Some(last4(k))
        }
        _ => None,
    };
    let Some(ticket) = req.ticket.clone() else {
        let ask = add_ask(f.name, &label, &req.method, asked4.as_deref(), by);
        let (resp, t) = asked_with_ticket(&ask, add_shown(f.name, &label, asked4.as_deref()));
        if let (Some(t), Some(k)) = (t, req.key) {
            held().insert(
                t,
                Held {
                    ask: key_of,
                    key: k,
                    at: now(),
                },
            );
        }
        return resp;
    };
    // the ticket: an API key was held for it, its last four in the ask
    let key = if req.method == "api_key" {
        let Some(k) = take_key(&ticket, &key_of, now()) else {
            return refuse(StatusCode::CONFLICT, "key_expired");
        };
        Some(k)
    } else {
        None
    };
    let l4 = key.as_deref().map(last4);
    let ask = add_ask(f.name, &label, &req.method, l4.as_deref(), by.clone());
    if !crate::owner_ok::approved_for(&ticket, &ask) {
        return crate::repos::not_approved();
    }
    let Some(first) = first_folder_now(f) else {
        return refuse(StatusCode::INTERNAL_SERVER_ERROR, "no_home");
    };
    let Ok(raw) = crate::sessions::new_id("") else {
        return refuse(StatusCode::INTERNAL_SERVER_ERROR, "no_id");
    };
    let id = format!("{}:{}", f.name, &raw[..raw.len().min(12)]);
    let Some(dir) = folder_of(&home, &id) else {
        return refuse(StatusCode::INTERNAL_SERVER_ERROR, "no_id");
    };
    let (d2, fst) = (dir.clone(), first.clone());
    let made = tokio::task::spawn_blocking(move || make_folder(f, &d2, &fst))
        .await
        .unwrap_or(Err("folder"));
    if let Err(why) = made {
        let _ = delete_folder(&dir);
        let status = if why == "guard_mismatch" {
            StatusCode::CONFLICT
        } else {
            StatusCode::INTERNAL_SERVER_ERROR
        };
        return refuse(status, why);
    }
    if let Some(k) = key.as_ref().filter(|_| f.name == "claude") {
        // M2: a Claude key goes into the system store under the account's id, nowhere else
        let mut k = k.as_bytes().to_vec();
        let id2 = id.clone();
        let stored = tokio::task::spawn_blocking(move || {
            let r = aib_sys::credstore::put(KEY_SERVICE, &id2, &k);
            // the key's bytes overwritten before they are dropped
            wipe(&mut k);
            r.is_ok()
        })
        .await
        .unwrap_or(false);
        if !stored {
            let _ = delete_folder(&dir);
            return refuse(StatusCode::BAD_GATEWAY, "key_store");
        }
    }
    if let Some(k) = key.filter(|_| f.name == "codex") {
        let Some(prog) = crate::provider_login::program_of(&st, f.name) else {
            let _ = delete_folder(&dir);
            return refuse(StatusCode::NOT_FOUND, "provider_not_listed");
        };
        let env = crate::provider_login::env_with(&st.policy().env, Some((f.env, &dir)));
        let d2 = dir.clone();
        let done = tokio::task::spawn_blocking(move || codex_key_login(&prog, &env, &d2, k))
            .await
            .unwrap_or(Err("key_login"));
        if let Err(why) = done {
            let _ = delete_folder(&dir);
            return refuse(StatusCode::BAD_GATEWAY, why);
        }
    }
    let t = now();
    let account = Account {
        id: id.clone(),
        family: f.name.to_owned(),
        label: label.clone(),
        method: req.method.clone(),
        key_last4: l4.clone(),
        added_at: t,
    };
    let browser = req.browser.clone();
    let saved = with_book(&home, |b| {
        let mut order = b.ordered(f.name);
        if let Some(w) = browser {
            b.browsers.insert(id.clone(), w);
        }
        b.accounts.push(account);
        order.push(id.clone());
        b.order.insert(f.name.to_owned(), order);
    });
    if saved.is_err() {
        let _ = delete_folder(&dir);
        return refuse(StatusCode::INTERNAL_SERVER_ERROR, "book_not_written");
    }
    crate::seats::side_event(
        &st,
        "account_relay",
        "account.added",
        json!({"provider": f.name, "label": label, "method": req.method}),
    )
    .await;
    if req.method == "api_key" {
        return Json(json!({"done": true, "id": id, "key_last4": l4})).into_response();
    }
    // OAuth: the login into this account's folder starts now, under this yes
    match crate::provider_login::start_for(&st, f.name, Some((f.env, dir)), Some(id.clone()), by)
        .await
    {
        Ok((login_id, url)) => {
            Json(json!({"done": true, "id": id, "login_id": login_id, "url": url})).into_response()
        }
        Err((status, why)) => (
            status,
            Json(
                json!({"done": true, "id": id, "login_id": null, "url": null,
                "login_reason": why}),
            ),
        )
            .into_response(),
    }
}

/// codex `login --with-api-key` into `dir` (CODEX_HOME), the key on stdin only; its output is
/// read and dropped. The key file is then made the user's alone (`0600`).
fn codex_key_login(
    prog: &Path,
    env: &[(std::ffi::OsString, std::ffi::OsString)],
    dir: &Path,
    key: ApiKey,
) -> Result<(), &'static str> {
    use std::io::Write;
    let mut c = std::process::Command::new(prog);
    c.args(["login", "--with-api-key"])
        .env_clear()
        .envs(env.iter().map(|(k, v)| (k, v)))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let mut child = c.spawn().map_err(|_| "key_login")?;
    let mut line = key_line(&key);
    // the key itself is overwritten here; the line right after it is written
    drop(key);
    let wrote = child
        .stdin
        .take()
        .map(|mut i| i.write_all(&line))
        .is_some_and(|r| r.is_ok());
    // the key's bytes overwritten before they are dropped
    wipe(&mut line);
    // N2: a login that waits on a question nobody answers is killed at 60 s
    let op = crate::timers::ACCOUNT_KEY_LOGIN.begin(Some(
        std::time::Instant::now() + std::time::Duration::from_secs(60),
    ));
    let ok = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s.success(),
            Ok(None) => {}
            Err(_) => break false,
        }
        if !op.tick() {
            if let Ok(Some(s)) = child.try_wait() {
                break s.success();
            }
            let _ = child.kill();
            let _ = child.wait();
            return Err("key_login_timeout");
        }
    };
    if !(wrote && ok) {
        return Err("key_login");
    }
    let file = dir.join("auth.json");
    if !file.is_file() {
        return Err("key_login");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600))
            .map_err(|_| "key_login")?;
    }
    Ok(())
}

/// `acct_remove`'s body.
pub fn asked_remove(body: &Value) -> Option<(String, String, Option<String>)> {
    let o = body.as_object()?;
    if o.keys()
        .any(|k| !matches!(k.as_str(), "type" | "provider" | "id" | "ticket"))
    {
        return None;
    }
    let s = |k: &str| o.get(k).and_then(Value::as_str).map(str::to_owned);
    let ticket = match o.get("ticket") {
        None => None,
        Some(t) => Some(t.as_str()?.to_owned()),
    };
    Some((s("provider")?, s("id")?, ticket))
}

/// The seats among `live` that use `id`.
pub fn using(book: &Book, live: &[String], id: &str) -> Vec<String> {
    live.iter()
        .filter(|s| book.seats.get(*s).is_some_and(|x| x == id))
        .cloned()
        .collect()
}

pub async fn remove_act(st: AppState, body: Value, by: String) -> Response {
    if accounts_are_parents() {
        return refuse(StatusCode::FORBIDDEN, PREVIEW_PARENTS);
    }
    let Some((provider, id, ticket)) = asked_remove(&body) else {
        return refuse(StatusCode::BAD_REQUEST, "bad_acct_remove");
    };
    // N1: only an id aibd gives is turned into a folder to delete
    if id != first_id(&provider) && !id_ok(&id) {
        return refuse(StatusCode::BAD_REQUEST, "bad_acct_remove");
    }
    let home = match home_or_refuse() {
        Ok(h) => h,
        Err(r) => return *r,
    };
    if id == first_id(&provider) {
        return refuse(StatusCode::CONFLICT, "first");
    }
    let book = read_book(&home);
    let Some(a) = book.account(&id).filter(|a| a.family == provider).cloned() else {
        return refuse(StatusCode::NOT_FOUND, "no_account");
    };
    let busy = using(&book, &live_seats(&st), &id);
    if !busy.is_empty() {
        return (
            StatusCode::CONFLICT,
            Json(
                json!({"code": "refused", "reason": "in_use", "seats_using": busy.len(),
                "request_id": crate::guard::request_id()}),
            ),
        )
            .into_response();
    }
    let ask = crate::owner_ok::Ask {
        category: aib_approve::category::Category::DeleteData,
        operation: OP_REMOVE,
        resource: format!(
            "刪除 {provider} 帳號「{}」(…{},登入一起刪,救不回來)",
            a.label,
            tail(&a)
        ),
        params: serde_json::to_vec(&json!({"provider": provider, "id": id})).unwrap_or_default(),
        by,
    };
    let Some(ticket) = ticket else {
        let shown = json!([{"k": "家", "v": provider}, {"k": "名稱", "v": a.label},
            {"k": "", "v": "這一組的登入一起刪掉,不進垃圾桶"}]);
        return asked_with_ticket(&ask, shown).0;
    };
    if !crate::owner_ok::approved_for(&ticket, &ask) {
        return crate::repos::not_approved();
    }
    // checked again right before: a seat may have opened with it meanwhile (A5)
    let removed = with_book(&home, |b| {
        if !using(b, &live_seats(&st), &id).is_empty() {
            return false;
        }
        b.accounts.retain(|x| x.id != id);
        if let Some(o) = b.order.get_mut(&provider) {
            o.retain(|x| *x != id);
        }
        b.limits.remove(&id);
        b.trouble.remove(&id);
        b.browsers.remove(&id);
        b.disabled.remove(&id);
        b.seats.retain(|_, x| *x != id);
        true
    });
    match removed {
        Ok(true) => {}
        Ok(false) => return refuse(StatusCode::CONFLICT, "in_use"),
        Err(_) => return refuse(StatusCode::INTERNAL_SERVER_ERROR, "book_not_written"),
    }
    if let Some(dir) = folder_of(&home, &id) {
        let _ = tokio::task::spawn_blocking(move || delete_folder(&dir)).await;
    }
    // a Claude key account's key is deleted from the system store with it
    if a.method == "api_key" && provider == "claude" {
        let id2 = id.clone();
        let _ = tokio::task::spawn_blocking(move || aib_sys::credstore::delete(KEY_SERVICE, &id2))
            .await;
    }
    crate::seats::side_event(
        &st,
        "account_relay",
        "account.removed",
        json!({"provider": provider, "label": a.label}),
    )
    .await;
    Json(json!({"done": true})).into_response()
}

// ---- one account logged out (afb95 OPINION-acct-use-and-logout-afb95-1209 B, path 甲) ----

/// How many live seats run on account `id` of `family_name`: a seat with no account of its own
/// runs on the first; a live seat whose record is not read counts (acct_busy errs on refusing).
pub fn seats_on(
    book: &Book,
    live: &[(String, Option<String>)],
    family_name: &str,
    id: &str,
) -> usize {
    live.iter()
        .filter(|(seat, provider)| match provider {
            None => true,
            Some(p) => {
                p == family_name
                    && book
                        .seats
                        .get(seat)
                        .map_or(id == first_id(family_name), |x| x == id)
            }
        })
        .count()
}

/// The live seats with their family, as their record says (none when not read).
async fn live_with_family(st: &AppState) -> Vec<(String, Option<String>)> {
    let live = live_seats(st);
    let store = st.store.clone();
    let metas = tokio::task::spawn_blocking(move || store.seat_metas())
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default();
    live.into_iter()
        .map(|s| {
            let p = metas
                .iter()
                .find(|m| m.seat_id == s)
                .map(|m| m.provider.clone());
            (s, p)
        })
        .collect()
}

/// Does a codex `config.toml` keep its login anywhere but its own file? Every line naming
/// `cli_auth_credentials_store` must be that key alone (bare or quoted) set to `"file"`; any other
/// line naming it (another value, a quoted or longer key, an inline table) says yes (5b560 12-09:
/// a keyring store is refused, never run; afb95 L1).
pub fn not_file_store(config: &str) -> bool {
    const KEY: &str = "cli_auth_credentials_store";
    config.lines().any(|l| {
        let t = l.trim_start();
        if t.starts_with('#') || !t.contains(KEY) {
            return false;
        }
        let compact: String = t
            .split('#')
            .next()
            .unwrap_or("")
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        let file = ["", "\"", "'"].iter().any(|q| {
            ["\"file\"", "'file'"]
                .iter()
                .any(|v| compact == format!("{q}{KEY}{q}={v}"))
        });
        !file
    })
}

/// The account folder's login store, read: `Ok(true)` its own file, `Ok(false)` anything else,
/// `Err` a config that is there and not read (a link, too big).
fn file_store(dir: &Path) -> Result<bool, ()> {
    let config = dir.join("config.toml");
    if config
        .symlink_metadata()
        .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    {
        return Ok(true);
    }
    let buf = crate::account_who::read_plain(&config, CONFIG_MAX).ok_or(())?;
    let text = std::str::from_utf8(&buf).map_err(|_| ())?;
    Ok(!not_file_store(text))
}

/// A folder as itself: a directory, not a link (afb95 B: HOME only from the book, never a link).
pub fn plain_folder(p: &Path) -> bool {
    p.symlink_metadata().is_ok_and(|m| m.file_type().is_dir())
}

/// The logout's whole environment (afb95 B: HOME / PATH / TERM / LANG only): HOME the
/// account's, and the family's folder variable when the account has one (5b560 12-09: codex
/// always; claude's first account runs with its home alone, as measured on andywin, so its
/// `.claude.json` stays where it is); PATH and LANG aibd's own.
pub fn logout_env(
    f: &Family,
    home: &Path,
    dir: Option<&Path>,
    path: Option<std::ffi::OsString>,
    lang: Option<std::ffi::OsString>,
) -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
    let mut env: Vec<(std::ffi::OsString, std::ffi::OsString)> = vec![
        ("HOME".into(), home.as_os_str().to_owned()),
        ("TERM".into(), "dumb".into()),
        ("NO_BROWSER".into(), "1".into()),
        ("LANG".into(), lang.unwrap_or_else(|| "en_US.UTF-8".into())),
    ];
    if let Some(d) = dir {
        env.push((f.env.into(), d.as_os_str().to_owned()));
    }
    if let Some(p) = path {
        env.push(("PATH".into(), p));
    }
    // Windows reads the home from USERPROFILE and needs SystemRoot to start a program at all
    // (not_yet_windows_verified for codex)
    if cfg!(windows) {
        env.push(("USERPROFILE".into(), home.as_os_str().to_owned()));
        if let Some(r) = std::env::var_os("SystemRoot") {
            env.push(("SystemRoot".into(), r));
        }
    }
    env
}

/// Is the account's login gone? Its login file not there, not even as a link (afb95 REVIEW-b0
/// B5: a lock file left is no login).
pub fn logged_out(lo: &Logout, dir: &Path) -> bool {
    dir.join(lo.login_file)
        .symlink_metadata()
        .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
}

/// The provider's own logout, run in the account's folder with nothing of aibd's: fixed args,
/// the clean environment, no input; its own process group, killed whole at the timer's limit
/// (afb95 B2); what it prints is read only to be dropped, never answered (B5).
fn run_logout(
    prog: &Path,
    lo: &Logout,
    env: &[(std::ffi::OsString, std::ffi::OsString)],
    dir: &Path,
) -> Result<(), &'static str> {
    let mut c = std::process::Command::new(prog);
    c.args(lo.args)
        .current_dir(dir)
        .env_clear() // nothing of aibd's (afb95 B)
        .envs(env.iter().map(|(k, v)| (k, v)));
    // its own group: at the limit the whole group is killed, a node shell's program too (afb95 M1)
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut c, 0);
    let (code, _dropped) = crate::gh_view::run_timed(c, &crate::timers::ACCOUNT_LOGOUT, None);
    code.map(|_| ()).ok_or("logout_unconfirmed")
}

/// The logout's window words (afb95 B4 and r2 第 2 點): what is deleted on this machine, and for
/// the first account that the terminal logs out too. Short enough that the longest name and
/// family fit [`crate::owner_ok::RESOURCE_MAX`] whole: the window never cuts it (afb95 M4).
pub fn logout_resource(provider: &str, label: &str, first: bool) -> String {
    format!(
        "登出 {provider}「{label}」:刪除本機登入(含 API key){}",
        if first { ",終端機也會登出" } else { "" }
    )
}

fn busy(n: usize) -> Response {
    (
        StatusCode::CONFLICT,
        Json(
            json!({"code": "refused", "reason": "acct_busy", "seats_using": n,
            "request_id": crate::guard::request_id()}),
        ),
    )
        .into_response()
}

/// `acct_logout {provider, id, ticket?}`: one account's login ended by its provider's own
/// logout (path 甲 only, never by deleting its files), after the owner's fingerprint.
pub async fn logout_act(st: AppState, body: Value, by: String) -> Response {
    if accounts_are_parents() {
        return refuse(StatusCode::FORBIDDEN, PREVIEW_PARENTS);
    }
    let Some((provider, id, ticket)) = asked_remove(&body) else {
        return refuse(StatusCode::BAD_REQUEST, "bad_acct_logout");
    };
    if id != first_id(&provider) && !id_ok(&id) {
        return refuse(StatusCode::BAD_REQUEST, "bad_acct_logout");
    }
    let (Some(f), Some(lo)) = (family(&provider), logout_of(&provider)) else {
        return refuse(StatusCode::CONFLICT, "not_supported");
    };
    let first = id == first_id(f.name);
    if !logout_runs_on(lo.family, std::env::consts::OS, first) {
        return refuse(StatusCode::CONFLICT, "logout_unavailable");
    }
    let home = match home_or_refuse() {
        Ok(h) => h,
        Err(r) => return *r,
    };
    let book = read_book(&home);
    if !first && book.account(&id).filter(|a| a.family == f.name).is_none() {
        return refuse(StatusCode::NOT_FOUND, "no_account");
    }
    // the folder and the HOME it runs with: the first account's are the user's own, every
    // other is the folder aibd made for it
    let place = if first {
        first_folder_now(f).zip(crate::workspace::seat_login_home())
    } else {
        folder_of(&home, &id).map(|d| (d.clone(), d))
    };
    let Some((dir, run_home)) = place else {
        return refuse(StatusCode::NOT_FOUND, "no_account");
    };
    if !plain_folder(&dir) || !plain_folder(&run_home) {
        return refuse(StatusCode::CONFLICT, "folder_not_plain");
    }
    let n = seats_on(&book, &live_with_family(&st).await, f.name, &id);
    if n > 0 {
        return busy(n);
    }
    let d2 = dir.clone();
    // codex may keep its login in the system store (5b560 12-09); claude's is its file off a Mac
    let (gone, store) = tokio::task::spawn_blocking(move || {
        let store = match lo.family {
            "codex" => file_store(&d2),
            "claude" => Ok(true),
            _ => Err(()),
        };
        (logged_out(lo, &d2), store)
    })
    .await
    .unwrap_or((false, Err(())));
    if gone {
        return crate::repos::nothing_to_do("logged_out_already");
    }
    match store {
        Ok(true) => {}
        Ok(false) => return refuse(StatusCode::CONFLICT, "not_file_store"),
        Err(()) => return refuse(StatusCode::CONFLICT, "config_unread"),
    }
    let label = book.label(&id);
    let ask = crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation: OP_LOGOUT,
        resource: logout_resource(&provider, &label, first),
        params: serde_json::to_vec(&json!({"provider": provider, "id": id})).unwrap_or_default(),
        by,
    };
    let Some(ticket) = ticket else {
        let mut shown = vec![
            json!({"k": "家", "v": provider}),
            json!({"k": "名稱", "v": label}),
            json!({"k": "", "v": "這一組在這台存的登入(含 API key)會刪掉,之後要用得重新登入"}),
        ];
        if first {
            shown.push(json!({"k": "", "v": format!("這台終端機裡的 {provider} 也會一起登出")}));
        }
        return asked_with_ticket(&ask, Value::Array(shown)).0;
    };
    if !crate::owner_ok::approved_for(&ticket, &ask) {
        return crate::repos::not_approved();
    }
    // checked again right before: a seat may have opened with it meanwhile (A5)
    let n = seats_on(&read_book(&home), &live_with_family(&st).await, f.name, &id);
    if n > 0 {
        return busy(n);
    }
    let Some(prog) = crate::provider_login::program_of(&st, f.name) else {
        return refuse(StatusCode::NOT_FOUND, "provider_not_listed");
    };
    // claude's first account runs with its home alone unless aibd's own environment names its
    // folder: then claude reads ~/.claude and ~/.claude.json, as measured on andywin
    let folder_var = match (lo.family, first) {
        ("claude", true) if std::env::var_os(f.env).is_none() => None,
        _ => Some(dir.as_path()),
    };
    let env = logout_env(
        f,
        &run_home,
        folder_var,
        std::env::var_os("PATH"),
        std::env::var_os("LANG"),
    );
    let d2 = dir.clone();
    let ran = tokio::task::spawn_blocking(move || {
        run_logout(&prog, lo, &env, &d2).map(|()| logged_out(lo, &d2))
    })
    .await
    .unwrap_or(Err("logout_unconfirmed"));
    crate::account_who::forget();
    match ran {
        Ok(true) => {}
        Ok(false) => return refuse(StatusCode::BAD_GATEWAY, "logout_unconfirmed"),
        Err(why) => return refuse(StatusCode::BAD_GATEWAY, why),
    }
    crate::seats::side_event(
        &st,
        "account_relay",
        "account.logged_out",
        json!({"provider": provider, "first": first}),
    )
    .await;
    Json(json!({"done": true})).into_response()
}

// ---- the account next seats open with (afb95 OPINION-acct-use-and-logout-afb95-1209 A) ----

/// `order` with `id` first and the rest as they were.
pub fn moved_first(order: &[String], id: &str) -> Vec<String> {
    std::iter::once(id.to_owned())
        .chain(order.iter().filter(|x| *x != id).cloned())
        .collect()
}

/// `acct_use {provider, id, ticket?}`: the family's next seats open with account `id`, put first
/// in its order; one at its limit is still passed over as every relay does (afb95 A). Only an id
/// of that family in the book; the ticket is for that family and that id.
pub async fn use_act(st: AppState, body: Value, by: String) -> Response {
    let Some((provider, id, ticket)) = asked_remove(&body) else {
        return refuse(StatusCode::BAD_REQUEST, "bad_acct_use");
    };
    let home = match home_or_refuse() {
        Ok(h) => h,
        Err(r) => return *r,
    };
    if family(&provider).is_none() {
        return refuse(StatusCode::CONFLICT, "not_supported");
    }
    if let Some(why) = relay_unavailable(&home) {
        return refuse(StatusCode::CONFLICT, why);
    }
    let book = read_book(&home);
    let order = book.ordered(&provider);
    if !order.contains(&id) {
        return refuse(StatusCode::NOT_FOUND, "no_account");
    }
    if book.disabled.contains_key(&id) {
        return refuse(StatusCode::CONFLICT, DISABLED);
    }
    // new seats would not open with it: said, not kept as if they did
    if let Some(why) = book.not_auto(&id) {
        return refuse(StatusCode::CONFLICT, why);
    }
    if order.first() == Some(&id) {
        let _ = tried_again(&home, Some(&id));
        return crate::repos::nothing_to_do("in_use_already");
    }
    let label = book.label(&id);
    // the ticket binds the family and the id (afb95 A)
    let bound = json!({"provider": provider, "id": id});
    let ask = crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation: OP_USE,
        resource: format!("之後的席改用 {provider} 的「{label}」"),
        params: serde_json::to_vec(&bound).unwrap_or_default(),
        by,
    };
    let Some(ticket) = ticket else {
        let shown = json!([{"k": "家", "v": provider}, {"k": "改用", "v": label},
            {"k": "", "v": "已經開著的席不換;這一組到上限時照接力順序換下一組"}]);
        return asked_with_ticket(&ask, shown).0;
    };
    if !crate::owner_ok::approved_for(&ticket, &ask) {
        return crate::repos::not_approved();
    }
    let done = with_book(&home, |b| {
        let now = b.ordered(&provider);
        if !now.contains(&id) {
            return false;
        }
        b.order.insert(provider.clone(), moved_first(&now, &id));
        b.trouble.remove(&id);
        true
    });
    match done {
        Ok(true) => {}
        Ok(false) => return refuse(StatusCode::CONFLICT, "order_changed"),
        Err(_) => return refuse(StatusCode::INTERNAL_SERVER_ERROR, "book_not_written"),
    }
    crate::seats::side_event(
        &st,
        "account_relay",
        "account.used",
        json!({"provider": provider}),
    )
    .await;
    Json(json!({"done": true})).into_response()
}

/// The live seats whose program runs account `id` now (the account it started with; else the
/// book's): the seats the page lists when `id` is disabled.
pub fn seats_on_account(book: &Book, live: &[String], id: &str) -> Vec<String> {
    let run = running()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    live.iter()
        .filter(|s| {
            run.get(*s)
                .or_else(|| book.seats.get(*s))
                .map(String::as_str)
                == Some(id)
        })
        .cloned()
        .collect()
}

/// Each live seat's account as its program started with it, by seat (9ad07 12-15 ①: aeb5c ran
/// Key-Ez2SHOP while the book had it on GMAIL, and the card named GMAIL). The book's `seats` is
/// the account a seat goes on with next; a seat aibd did not see start is left out (the page
/// falls back to the book's).
pub fn seats_running(live: &[String], run: &BTreeMap<String, String>) -> Value {
    let mut out = serde_json::Map::new();
    for seat in live {
        if let Some(id) = run.get(seat) {
            out.insert(seat.clone(), json!(id));
        }
    }
    Value::Object(out)
}

/// Each seat that pinned its own 算力來源 (SPEC A): `{seat: {"id", "label", "state"}}`, the
/// state as [`Book::pin_state`] with the account its program started with; `"on_pin_full"` when
/// it still runs on that account and that one is at its limit.
pub fn seat_pins(book: &Book, run: &BTreeMap<String, String>, now: u64) -> Value {
    let mut out = serde_json::Map::new();
    for seat in book.seat_order.keys() {
        let (Some(pin), Some(state)) =
            (book.pinned(seat), book.pin_state(seat, run.get(seat), now))
        else {
            continue;
        };
        // on the chosen account itself, at its limit: no other is in use for it
        let on_it = run.get(seat).or_else(|| book.seats.get(seat)) == Some(pin);
        let state = if state == "pin_full" && on_it {
            "on_pin_full"
        } else {
            state
        };
        out.insert(
            seat.clone(),
            json!({"id": pin, "label": book.label(pin), "label_kind": book.label_kind(pin),
                "state": state}),
        );
    }
    Value::Object(out)
}

/// [`seat_pins`] with the plugin `on` or off: off, a chosen account that the seat does not run on
/// is only kept (`"pin_kept"`): no start takes it until the plugin is on.
pub fn pins_when(on: bool, mut pins: Value) -> Value {
    for p in pins
        .as_object_mut()
        .into_iter()
        .flat_map(|o| o.values_mut())
    {
        if !on && matches!(p["state"].as_str(), Some("pin_next_start" | "pin_full")) {
            p["state"] = json!("pin_kept");
        }
    }
    pins
}

/// `seat_acct_pin`'s body: `(seat_id, order, ticket)`. `id` = that account alone, null = back to
/// the family's order (「預設(照 AI 登入順序)」, an empty order); or `ids` = the seat's own order,
/// each account once, the first the one it uses. One of the two; nothing else is read.
pub fn asked_pin(body: &Value) -> Option<(String, Vec<String>, Option<String>)> {
    let o = body.as_object()?;
    if o.keys().any(|k| {
        !matches!(
            k.as_str(),
            "type" | "seat_id" | "id" | "ids" | "ticket" | "now"
        )
    }) {
        return None;
    }
    if o.get("now").is_some_and(|v| !v.is_boolean()) {
        return None;
    }
    let seat = o.get("seat_id")?.as_str()?.to_owned();
    let order = match (o.get("id"), o.get("ids")) {
        (Some(Value::Null), None) => Vec::new(),
        (Some(Value::String(i)), None) => vec![i.clone()],
        (None, Some(Value::Array(l))) if !l.is_empty() && l.len() <= SEAT_ORDER_MAX => {
            let mut out: Vec<String> = Vec::with_capacity(l.len());
            for i in l {
                let i = i.as_str()?.to_owned();
                if out.contains(&i) {
                    return None;
                }
                out.push(i);
            }
            out
        }
        _ => return None,
    };
    let ticket = match o.get("ticket") {
        None | Some(Value::Null) => None,
        Some(Value::String(t)) => Some(t.clone()),
        Some(_) => return None,
    };
    Some((seat, order, ticket))
}

/// The most accounts a seat's own order lists (a family has fewer).
const SEAT_ORDER_MAX: usize = 32;

/// Where 「現在就換」 goes: the account's name, and whether work of the seat is stopped for it.
struct SwitchTo {
    label: String,
    stops: bool,
}

/// What the fingerprint window says of a seat's new accounts: aibd's own words first, an
/// account's name (its owner's words) after them. A first account that is a key nothing caps
/// (`uncapped`) is said as spending; the first is always whole (`None`: it does not fit), and of
/// a long order as many as fit, then how many there are: the page lists them all, and the ticket
/// binds them all. Only the first can spend past what aibd takes on its own ([`Book::may_take`]).
fn pin_said(
    code: &str,
    provider: &str,
    labels: &[String],
    uncapped: bool,
    at_once: Option<&SwitchTo>,
) -> Option<String> {
    // measured as the window shows it: some words of a name get longer there
    let fits = |s: &String| {
        crate::owner_ok::object_shown(s).chars().count() <= crate::owner_ok::RESOURCE_MAX
    };
    let when = match at_once {
        Some(s) if s.stops => "停掉手上的工作,現在就",
        Some(_) => "現在就",
        None => "",
    };
    let Some(first) = labels.first() else {
        let on = at_once.map_or_else(String::new, |s| format!(",先用「{}」", s.label));
        return Some(format!("席 {code} {when}回到 {provider} 的預設順序{on}")).filter(fits);
    };
    let key = if uncapped {
        "花費沒有上限的 Key "
    } else {
        ""
    };
    let head = format!("席 {code} {when}改用 {provider} {key}「{first}」");
    if labels.len() == 1 {
        return Some(head).filter(fits);
    }
    let whole = format!("{head},再來 {}", labels[1..].join("、"));
    if fits(&whole) {
        return Some(whole);
    }
    (1..labels.len())
        .rev()
        .map(|n| {
            let more = labels[1..n].join("、");
            let sep = if n > 1 { "…" } else { "" };
            format!("{head},再來 {more}{sep}(共 {} 組)", labels.len())
        })
        .find(fits)
}

/// 「現在就換」: the person has the seat stopped and started on the chosen account at once
/// (`now`, Andy 12-22 「手動換也要」), not at its next start.
pub fn asked_now(body: &Value) -> bool {
    body["now"].as_bool() == Some(true)
}

/// May a seat be stopped for its owner's 「現在就換」 as it was looked at? A test machine it holds
/// or waits for, or a receipt under way, is never cut, and each of the three looks must have been
/// read, also of a seat with nothing running here (its work may run on the machine): stricter
/// than a relay ([`crate::relay_wait::wait_why`]), as the owner may still wait for its next
/// start. Its own background work and turn are cut; the window names them.
pub fn may_switch_now(
    lease: Option<bool>,
    receipts: Option<bool>,
    procs: Option<usize>,
) -> Result<(), &'static str> {
    match (lease, receipts, procs) {
        (Some(true), _, _) => Err("lease_held_or_queued"),
        (_, Some(true), _) => Err("receipt_in_flight"),
        (None, _, _) => Err("lease_unknown"),
        (_, None, _) => Err("receipt_unknown"),
        (_, _, None) => Err("procs_unread"),
        (Some(false), Some(false), Some(_)) => Ok(()),
    }
}

/// What a seat did when its 「現在就換」 was asked: what its owner's yes may stop.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct SwitchSeen {
    in_turn: bool,
    /// The last text written to it, which began the turn it is in.
    typed: Option<String>,
    progs: Vec<crate::relay_wait::Prog>,
    /// Its person had stopped it ([`person_stopped`]).
    stopped: bool,
}

impl SwitchSeen {
    fn of(st: &AppState, seat_id: &str, look: &SeatWork) -> SwitchSeen {
        SwitchSeen {
            in_turn: st.sessions.in_turn(seat_id),
            typed: st.sessions.last_input_at(seat_id),
            progs: look.progs.clone(),
            stopped: person_stopped(seat_id),
        }
    }

    /// Is `self`, looked at now, no more than the `asked` one its owner said yes to? Nothing
    /// was written to it since; the turn it was in then, with what that turn ran; else no turn,
    /// and no process that was not there.
    fn covered_by(&self, asked: &SwitchSeen) -> bool {
        self.typed == asked.typed
            && (asked.in_turn
                || (!self.in_turn && self.progs.iter().all(|p| asked.progs.contains(p))))
    }

    /// Did its person stop it since `asked`? That stop is the later word: it is not started.
    fn stopped_since(&self, asked: &SwitchSeen) -> bool {
        self.stopped && !asked.stopped
    }
}

/// The seat of each 「現在就換」 ticket as it was when it was asked, and when that was.
fn switch_asked() -> &'static std::sync::Mutex<BTreeMap<String, (u64, SwitchSeen)>> {
    static A: std::sync::OnceLock<std::sync::Mutex<BTreeMap<String, (u64, SwitchSeen)>>> =
        std::sync::OnceLock::new();
    A.get_or_init(Default::default)
}

/// A ticket lives two minutes; its look is kept a little longer.
const SWITCH_ASKED_S: u64 = 600;

/// The refusal when a seat began something its owner was not shown.
pub const WORK_CHANGED: &str = "seat_work_changed";

/// What the window says is stopped by 「現在就換」 (`runs`: the seat's program runs at all).
fn switch_work_said(runs: bool, in_turn: bool, work: &crate::relay_wait::Work) -> String {
    if !runs {
        return "這一席現在停著，會直接用新帳號開起來".to_owned();
    }
    let names = work.names.join("、");
    let more = if work.kinds > work.names.len() {
        format!("…共 {} 種", work.kinds)
    } else {
        String::new()
    };
    match (in_turn, names.is_empty()) {
        (false, true) => "手上沒有工作".to_owned(),
        (true, true) => "正在做的這一輪會停掉".to_owned(),
        (false, false) => format!("背景工作會停掉:{names}{more}"),
        (true, false) => {
            format!("正在做的這一輪和背景工作會停掉:{names}{more}")
        }
    }
}

/// [`PIN`] on a book: `seat`'s own order made `ids`, or (none) back to the family's order;
/// checked again under the book's lock. `Err` with the fixed reason.
pub fn pin_in_book(
    b: &mut Book,
    seat: &str,
    family_name: &str,
    ids: &[String],
) -> Result<(), &'static str> {
    match ids.first() {
        Some(first) => {
            let known = b.ordered(family_name);
            if !ids.iter().all(|i| known.contains(i)) {
                return Err("order_changed");
            }
            b.seat_order.insert(seat.to_owned(), ids.to_vec());
            // the person says it is good again (a payment made on the provider's page)
            b.trouble.remove(first);
        }
        None => {
            b.seat_order.remove(seat);
        }
    }
    Ok(())
}

/// `act seat_acct_pin {seat_id, id | null | ids, now?, ticket?}` (SPEC-host-plugin-seat-source A;
/// the order Andy 12-22): the account this seat spends, put first for it alone, and with `ids`
/// where it goes next; at its limit the seat goes on with the next in order and back to it at a
/// start once it frees. The ticket binds the seat, the family, the whole order and `now`; it takes
/// effect at the seat's next start (its conversation carried), or with `now` at once
/// ([`switch_now`]).
pub async fn pin_act(st: AppState, body: Value, by: String) -> Response {
    let Some((seat_id, order, ticket)) = asked_pin(&body) else {
        return refuse(StatusCode::BAD_REQUEST, "bad_seat_acct_pin");
    };
    let (store, sid) = (st.store.clone(), seat_id.clone());
    let read = tokio::task::spawn_blocking(move || -> aib_store::Result<_> {
        Ok((store.seat(&sid)?, store.seat_meta(&sid)?))
    })
    .await;
    let Ok(Ok((seat, meta))) = read else {
        return refuse(StatusCode::INTERNAL_SERVER_ERROR, "seat_not_read");
    };
    let (Some(seat), Some(meta)) = (seat, meta) else {
        return refuse(StatusCode::NOT_FOUND, "seat_not_found");
    };
    if aib_store::ARCHIVED == seat.state {
        return refuse(StatusCode::NOT_FOUND, "seat_not_found");
    }
    let provider = meta.provider.clone();
    if !SEAT_ORDER_FAMILIES.contains(&provider.as_str()) || family(&provider).is_none() {
        return refuse(StatusCode::CONFLICT, "not_supported");
    }
    let home = match home_or_refuse() {
        Ok(h) => h,
        Err(r) => return *r,
    };
    let book = read_book(&home);
    // off, only the first account is used: a choice that would do nothing is not taken
    if let Some(why) = relay_unavailable(&home) {
        return refuse(StatusCode::CONFLICT, why);
    }
    let known = book.ordered(&provider);
    if !order.iter().all(|i| known.contains(i)) {
        return refuse(StatusCode::NOT_FOUND, "no_account");
    }
    let id = order.first().cloned();
    if let Some(i) = &id {
        if book.disabled.contains_key(i) {
            return refuse(StatusCode::CONFLICT, DISABLED);
        }
    }
    let now_pin = book.seat_order.get(&seat_id).cloned();
    let asked = (!order.is_empty()).then(|| order.clone());
    // 「現在就換」: to the account chosen, or the one a new seat takes; nothing to stop when it
    // runs there already
    let t = now();
    let to = match &id {
        Some(i) => Ok(i.clone()),
        None => book.pick_for(&provider, None, t, |id| usable(&home, id)),
    };
    let switch_to = match to {
        _ if !asked_now(&body) => None,
        Ok(to) if to == in_use(&book, &seat_id, &provider) => None,
        Ok(to) if book.used_up(&to, t) || !usable(&home, &to) => {
            return refuse(StatusCode::CONFLICT, "account_full")
        }
        Ok(to) => Some(to),
        Err(_) => return refuse(StatusCode::CONFLICT, "account_full"),
    };
    if now_pin == asked && switch_to.is_none() {
        // chosen again: its owner says the account is good again (a payment made since)
        let _ = tried_again(&home, id.as_deref());
        return crate::repos::nothing_to_do("pinned_already");
    }
    let mut stops: Option<(String, SwitchSeen, bool)> = None;
    if switch_to.is_some() {
        if relay_needs_owner(Some(&meta), crate::seat_input::dgrs_input_on()) {
            return refuse(StatusCode::CONFLICT, "waits_for_owner");
        }
        let look = match seat_work(&st, &seat_id).await {
            Ok(l) => l,
            Err(why) => return refuse(StatusCode::CONFLICT, why),
        };
        let procs = look.work.procs;
        if let Err(why) = may_switch_now(look.lease, look.receipts, procs) {
            return refuse(StatusCode::CONFLICT, why);
        }
        let seen = SwitchSeen::of(&st, &seat_id, &look);
        let runs = !look.running.is_empty();
        let work = switch_work_said(runs, seen.in_turn, &look.work);
        stops = Some((work, seen, runs));
    }
    // the owner's own choice of a key nothing caps: allowed, and said in the window
    let uncapped = id.as_deref().and_then(|i| book.not_auto(i)).is_some();
    let code = crate::seats::seat_code(&seat_id);
    let labels: Vec<String> = order.iter().map(|i| book.label(i)).collect();
    // the ticket binds the seat, the family, the whole order and where it goes now
    let bound = json!({"seat_id": seat_id, "provider": provider, "ids": order, "now": switch_to});
    let going = stops.as_ref().zip(switch_to.as_ref());
    let going = going.map(|((_, seen, _), to)| SwitchTo {
        label: book.label(to),
        stops: seen.in_turn || !seen.progs.is_empty(),
    });
    let Some(resource) = pin_said(&code, &provider, &labels, uncapped, going.as_ref()) else {
        return refuse(StatusCode::FORBIDDEN, "window_text_too_long");
    };
    let ask = crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation: OP_PIN,
        resource,
        params: serde_json::to_vec(&bound).unwrap_or_default(),
        by,
    };
    let Some(ticket) = ticket else {
        let mut shown = vec![
            json!({"k": "席", "v": code}),
            json!({"k": "家", "v": provider}),
            json!({"k": "算力來源", "v": labels.first().map_or("預設(照 AI 登入順序)", String::as_str)}),
        ];
        if labels.len() > 1 {
            shown.push(json!({"k": "順序", "v": labels.join(" → ")}));
        }
        if uncapped {
            shown.push(json!({"k": "花費", "v": "這把 Key 沒有能擋住花費的上限，會一直花到你換掉", "c": "no_cap"}));
        }
        // each row's `c`: what the page says in its own language beside it
        match (&stops, &going) {
            (Some((work, seen, runs)), Some(to)) => {
                shown.push(json!({"k": "換到", "v": to.label}));
                let c = json!({"runs": runs, "turn": seen.in_turn, "procs": seen.progs.len()});
                shown.push(json!({"k": "手上的工作", "v": work, "c": c}));
                let keeps = keeps_conversation(&provider);
                let v = if keeps {
                    "確認後才停下這一席，換好帳號再接著同一段對話"
                } else {
                    "確認後才停下這一席;這一家換帳號會開一段新的對話，前面的對話不會帶過去"
                };
                shown.push(json!({"k": "", "v": v, "c": {"keeps": keeps}}));
            }
            _ => {
                let v = if keeps_conversation(&provider) {
                    "這一席下次重開生效，對話照樣帶過去;這一組到上限時照順序暫用下一組，恢復後重開回來"
                } else {
                    "這一席下次重開生效;這一組到上限時照順序暫用下一組，恢復後重開回來"
                };
                shown.push(json!({"k": "", "v": v}));
            }
        }
        let shown = Value::Array(shown);
        let (answer, ticket) = asked_with_ticket(&ask, shown);
        if let (Some(ticket), Some((_, seen, _))) = (ticket, stops) {
            let mut a = switch_asked()
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            a.retain(|_, (at, _)| t.saturating_sub(*at) < SWITCH_ASKED_S);
            a.insert(ticket, (t, seen));
        }
        return answer;
    };
    let asked_seen = switch_asked()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .remove(&ticket);
    // it began something since that its owner was not shown: asked again, nothing changed
    if let Some((_, seen, _)) = &stops {
        if asked_seen
            .as_ref()
            .is_some_and(|(_, a)| !seen.covered_by(a))
        {
            return refuse(StatusCode::CONFLICT, WORK_CHANGED);
        }
    }
    if !crate::owner_ok::approved_for(&ticket, &ask) {
        return crate::repos::not_approved();
    }
    // approved, but what its owner was shown is not known here: nothing is stopped on it
    if stops.is_some() && asked_seen.is_none() {
        return refuse(StatusCode::CONFLICT, WORK_CHANGED);
    }
    let (fam, sid, want) = (provider.clone(), seat_id.clone(), order.clone());
    let done = with_book(&home, move |b| pin_in_book(b, &sid, &fam, &want));
    match done {
        Ok(Ok(())) => {}
        Ok(Err(reason)) => return refuse(StatusCode::CONFLICT, reason),
        Err(_) => return refuse(StatusCode::INTERNAL_SERVER_ERROR, "book_not_written"),
    }
    // the person picked an account for this seat: an earlier stop on it ends (by the seat's id,
    // as the stop was kept: its short code named no seat, and the stop stayed)
    person_acted(&seat_id);
    crate::seats::side_event(
        &st,
        "account_relay",
        "account.seat_pinned",
        json!({"seat": code, "provider": provider, "old": now_pin, "new": asked}),
    )
    .await;
    let Some(to) = switch_to else {
        return Json(json!({"done": true, "next_start": true})).into_response();
    };
    let Some(f) = family(&provider) else {
        return refuse(StatusCode::CONFLICT, "not_supported");
    };
    // the choice is kept either way: a switch that did not go takes it at the next start
    let (_, asked_seen) = asked_seen.unwrap_or_default();
    match switch_now(&st, &home, &seat_id, f.name, &to, &asked_seen).await {
        Ok(()) => Json(json!({"done": true, "next_start": false, "switched": true})),
        Err(why) => Json(json!({"done": true, "next_start": true, "switched": false, "why": why})),
    }
    .into_response()
}

/// Its owner chose account `id` again: what refused it is over as far as they say
/// ([`Book::trouble`]).
fn tried_again(home: &Path, id: Option<&str>) -> std::io::Result<()> {
    match id.filter(|i| read_book(home).trouble.contains_key(*i)) {
        Some(i) => with_book(home, |b| b.trouble.remove(i)).map(|_| ()),
        None => Ok(()),
    }
}

/// What a seat its owner moved now is told, when it had something to go on with.
pub const SWITCH_LINE: &str =
    "(aibd)這一席已換到另一個帳號，這是同一個對話，請從剛才中斷的地方接著做。";

/// 「現在就換」 after its owner's yes: `seat_id` stopped, put on `to` and started again in the
/// same conversation, as a relay does it ([`relay_rejoin`]), but not counted as one. Its work is
/// read again right before the stop: what the window did not name is never cut.
async fn switch_now(
    st: &AppState,
    home: &Path,
    seat_id: &str,
    family_name: &'static str,
    to: &str,
    asked: &SwitchSeen,
) -> Result<(), &'static str> {
    let began = std::time::Instant::now();
    let Some(_held) = crate::revive::hold(seat_id) else {
        return Err("seat_restarting");
    };
    let _moving = Moving::begins(seat_id);
    let look = seat_work(st, seat_id).await?;
    may_switch_now(look.lease, look.receipts, look.work.procs)?;
    if let Some(why) = relay_unavailable(home) {
        return Err(why);
    }
    let book = read_book(home);
    if !book.ordered(family_name).iter().any(|i| i == to) || book.used_up(to, now()) {
        return Err("account_full");
    }
    // nothing awaited between this look and the stop
    let seen = SwitchSeen::of(st, seat_id, &look);
    if seen.stopped_since(asked) {
        return Err(NOT_RUNNING);
    }
    if !seen.covered_by(asked) {
        return Err(WORK_CHANGED);
    }
    let goes_on = st.sessions.in_turn(seat_id)
        || stuck_at_limit(
            limit_failed_at(seat_id).as_deref(),
            st.sessions.last_input_at(seat_id).as_deref(),
            false,
        );
    stop_running(st, &look.running).await?;
    let how = RelayHow::Chosen;
    let t = now();
    let put = with_book(home, |b| {
        let from = in_use(b, seat_id, family_name);
        if to == first_id(family_name) {
            b.seats.remove(seat_id);
        } else {
            b.seats.insert(seat_id.to_owned(), to.to_owned());
        }
        b.waiting.remove(seat_id);
        let (fl, tl) = (b.label(&from), b.label(to));
        let (fk, tk) = (b.label_kind(&from), b.label_kind(to));
        b.last_relay.insert(
            family_name.to_owned(),
            json!({"from_label": fl, "to_label": tl, "from_label_kind": fk, "to_label_kind": tk,
                "seat": seat_id, "at": t, "said": how.said(&tl), "how": how.word()}),
        );
        (fl, tl)
    });
    // a book not written: started again all the same, on the account it was on
    let written = put.is_ok();
    let (from_label, to_label) = put.unwrap_or_default();
    if written {
        limit_record_gone(seat_id);
        let _was_moving = book_move_done(seat_id);
        chain_end(home, seat_id);
        wait_moved(st, seat_id);
        targets()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(seat_id);
    }
    // its account disabled while it was moved: that stop stands (an earlier one is over)
    if disable_stopped_since(seat_id, began) {
        return Err(DISABLE_STOPPED);
    }
    let session = match crate::revive::rejoin_held(st, seat_id).await {
        Ok(s) => s,
        Err(_) if stopped_while_moving(seat_id) => return Err(NOT_RUNNING),
        Err(e) => {
            say_not_started(st, seat_id, &e, false, &to_label, how).await;
            return Err("restart_refused");
        }
    };
    if stopped_in_the_start(st, seat_id).await {
        return Err(NOT_RUNNING);
    }
    if !written {
        return Err("book_not_written");
    }
    let line = if keeps_conversation(family_name) {
        SWITCH_LINE
    } else {
        ANEW_LINE
    };
    let typed = goes_on && first_line_typed(st, seat_id, &session, line).await;
    crate::seats::side_event(
        st,
        "account_relay",
        "account.relay",
        json!({"provider": family_name, "from_label": from_label, "to_label": to_label,
            "seat": seat_id, "session_id": session, "first_line": typed, "handoff": false,
            "how": how.word(), "said": how.said(&to_label), "auto": false, "why": "person_chose"}),
    )
    .await;
    Ok(())
}

/// Does a seat's relay wait for the owner's 「立即切換」 (9ad07 12-15 ③)? A dgrs seat while this
/// machine keeps dgrs input off, and a seat [`relay_mode`] never relays (a host seat, a mode
/// not read, no record): its card must not say the next account is taken on its own.
pub fn relay_needs_owner(meta: Option<&aib_store::SeatMeta>, dgrs_on: bool) -> bool {
    match meta.map(relay_mode) {
        Some(Ok(dgrs)) => dgrs && !dgrs_on,
        Some(Err(_)) | None => true,
    }
}

/// The confirm window's line, always (afb95 REVIEW-acct-disable-r1-3q: disabling keeps aibd
/// from using the account; a key already out is not stopped by it).
pub const LEAK_LINE: &str = "Key 外洩請另外到供應商主控台撤銷;AIB 停用只讓 AIB 自己不再用它。";

/// What the confirm window says when the seats on the account are not stopped (afb95 §3: as
/// measured, never "within minutes").
pub fn no_stop_said(n: usize) -> String {
    format!(
        "正在用它的 {n} 席會跑完這一輪;API Key 席要等下一次送出、而且超過重拿間隔才斷;\
         codex 的 Key 席不會斷，要停席才行。"
    )
}

/// The confirm window's lines for `n` seats on the account.
pub fn disable_said(n: usize, stop_seats: bool) -> Vec<String> {
    let mut lines = vec![LEAK_LINE.to_owned()];
    if !stop_seats {
        lines.push(no_stop_said(n));
    }
    lines
}

/// What a seat stopped for its disabled account and left stopped shows (afb95 §1).
pub const DISABLED_WAITS: &str = "帳號停用，等換帳號";

/// What a seat that went on on the next account after its account was disabled is told.
pub const DISABLE_LINE: &str =
    "(aibd)這一席用的帳號被主人停用，已換到下一個帳號，這是同一個對話，請從剛才中斷的地方接著做。";

/// What the page shows of it.
pub fn disable_rejoin_said(to_label: &str) -> String {
    format!("帳號停用，直接接續換到 {to_label}")
}

/// The families whose seat goes on in the same conversation on another account (§2A: claude;
/// the others are stopped only, DESIGN-acct-disable §3).
pub const REJOIN_ON_DISABLE: [&str; 1] = ["claude"];

/// Does a seat stopped for its disabled account go on on the next one? Only when the page's
/// 「停完直接換下一個帳號接續」 was ticked (unticked by default, afb95 §1: a conversation that
/// spins would spend on the next account too), the stop was confirmed, it held no test machine
/// (afb95 (2) ②: a person lets that lease go first) and its family can.
pub fn rejoin_after_disable(
    asked: bool,
    stopped: bool,
    lease_held: bool,
    family_name: &str,
) -> bool {
    asked && stopped && !lease_held && REJOIN_ON_DISABLE.contains(&family_name)
}

/// `acct_disable`'s body.
#[derive(Debug, PartialEq, Eq)]
pub struct DisableAsk {
    pub provider: String,
    pub id: String,
    /// the confirm window's look first: the seats on it and their work, nothing changed
    pub dry: bool,
    /// the seats on it stopped too (default on, afb95 §3)
    pub stop_seats: bool,
    /// 「停完直接換下一個帳號接續」 (default off, afb95 §1); only with `stop_seats`
    pub rejoin: bool,
}

/// `acct_disable {provider, id, dry?, stop_seats?, rejoin?}`; a flag not a bool, another key,
/// or `rejoin` without `stop_seats` is no ask.
pub fn asked_disable(body: &Value) -> Option<DisableAsk> {
    let o = body.as_object()?;
    if o.keys().any(|k| {
        !matches!(
            k.as_str(),
            "type" | "provider" | "id" | "dry" | "stop_seats" | "rejoin"
        )
    }) {
        return None;
    }
    let flag = |k: &str, unset: bool| match o.get(k) {
        None => Some(unset),
        Some(v) => v.as_bool(),
    };
    let ask = DisableAsk {
        provider: o.get("provider")?.as_str()?.to_owned(),
        id: o.get("id")?.as_str()?.to_owned(),
        dry: flag("dry", false)?,
        stop_seats: flag("stop_seats", true)?,
        rejoin: flag("rejoin", false)?,
    };
    (!ask.rejoin || ask.stop_seats).then_some(ask)
}

/// `acct_disable` (Andy 12-15 18:0x 緊急停用; DESIGN-acct-disable-18992-1215 §2–§5, afb95
/// REVIEW-acct-disable-r1-3q): the account is not picked, relayed to or chosen any more, a seat
/// on it does not start again and a key account's key is not handed out (the first account
/// too). `dry`: the seats on it with their work under way, and the confirm window's lines;
/// nothing changed. Else, with `stop_seats` (default), each seat on it is stopped at once with
/// no handoff, work under way or not; its receipt runs under way are withdrawn (never green);
/// a test machine it held is said in the event for the person; it stays stopped
/// ([`DISABLED_WAITS`]) unless `rejoin` was ticked ([`rejoin_after_disable`]). No fingerprint:
/// it only lowers.
pub async fn disable_act(st: AppState, body: Value, by: String) -> Response {
    if accounts_are_parents() {
        return refuse(StatusCode::FORBIDDEN, PREVIEW_PARENTS);
    }
    let Some(ask) = asked_disable(&body) else {
        return refuse(StatusCode::BAD_REQUEST, "bad_acct_disable");
    };
    let home = match home_or_refuse() {
        Ok(h) => h,
        Err(r) => return *r,
    };
    let Some(fam) = family(&ask.provider) else {
        return refuse(StatusCode::CONFLICT, "not_supported");
    };
    let id = ask.id.clone();
    let before = read_book(&home);
    if !before.ordered(fam.name).contains(&id) {
        return refuse(StatusCode::NOT_FOUND, "no_account");
    }
    let on = seats_on_account(&before, &live_seats(&st), &id);
    if ask.dry {
        let mut seats = Vec::new();
        for s in &on {
            let busy = match seat_work(&st, s).await {
                Ok(w) => w.busy,
                Err(why) => Some(why),
            };
            seats.push(json!({"seat": s, "in_turn": st.sessions.in_turn(s), "busy": busy}));
        }
        return Json(json!({"dry": true, "seats": seats,
            "said": disable_said(on.len(), ask.stop_seats),
            "rejoin_can": REJOIN_ON_DISABLE.contains(&fam.name)}))
        .into_response();
    }
    let at = now();
    let done = with_book(&home, |b| {
        if !b.ordered(fam.name).contains(&id) {
            return Err("no_account");
        }
        if b.disabled.contains_key(&id) {
            return Ok(false);
        }
        b.disabled.insert(
            id.clone(),
            Disabled {
                at,
                by: by.clone(),
                lease_left: Vec::new(),
            },
        );
        if ask.stop_seats {
            // a stopped seat left waiting would be relayed on its own: on only when ticked
            for s in &on {
                b.waiting.remove(s);
            }
        }
        Ok(true)
    });
    match done {
        Ok(Ok(true)) => {}
        Ok(Ok(false)) => return crate::repos::nothing_to_do("disabled_already"),
        Ok(Err(why)) => return refuse(StatusCode::NOT_FOUND, why),
        Err(_) => return refuse(StatusCode::INTERNAL_SERVER_ERROR, "book_not_written"),
    }
    let mut seats = Vec::new();
    if ask.stop_seats {
        for s in &on {
            seats.push(disable_stop_one(&st, &home, s, fam.name, ask.rejoin, at).await);
        }
    }
    let left = lease_left_of(&seats);
    if !left.is_empty() && keep_lease_left(&home, &id, at, left).is_err() {
        tracing::warn!("disabled account: the seats that left a lease could not be kept");
    }
    let label = read_book(&home).label(&id);
    crate::seats::side_event(
        &st,
        "account_relay",
        "account.disabled",
        json!({"provider": fam.name, "label": label, "by": by, "seats_on": on,
            "stop_seats": ask.stop_seats, "rejoin": ask.rejoin, "seats": seats}),
    )
    .await;
    Json(json!({"done": true, "disabled_at": at, "seats_on": on, "seats": seats})).into_response()
}

/// The seats of a disable answer's rows whose `lease_left` is true, in the rows' order.
fn lease_left_of(rows: &[Value]) -> Vec<String> {
    rows.iter()
        .filter(|r| r["lease_left"] == true)
        .filter_map(|r| r["seat"].as_str().map(str::to_owned))
        .collect()
}

/// Keeps them on the account's disable, only the one written at `at` (a re-enable, or a
/// disable after it, is never written over).
fn keep_lease_left(home: &Path, id: &str, at: u64, left: Vec<String>) -> std::io::Result<()> {
    with_book(home, |b| {
        if let Some(d) = b.disabled.get_mut(id).filter(|d| d.at == at) {
            d.lease_left = left;
        }
    })
}

/// One seat on a disabled account: stopped whatever it is doing (said: `held` the work it had
/// under way, `lease_left` a test machine it held or waited for, for the person to look at),
/// its receipt runs under way withdrawn, then on on the next account only when asked and its
/// stop was confirmed; else it waits stopped ([`DISABLED_WAITS`]).
async fn disable_stop_one(
    st: &AppState,
    home: &Path,
    seat_id: &str,
    family_name: &'static str,
    rejoin: bool,
    t: u64,
) -> Value {
    // first: a relay holding the seat now gives it up (afb95 1493ca73d9 (1))
    mark_disable_stop(seat_id);
    let held = crate::revive::hold(seat_id);
    // (not held: another move of it is under way, and gives it up)
    let moving = held.is_some().then(|| Moving::begins(seat_id));
    let stop = stop_seat(st, seat_id, true).await;
    let (s, sid) = (st.clone(), seat_id.to_owned());
    let withdrawn =
        tokio::task::spawn_blocking(move || crate::receipt_run::withdraw_seat(&s, &sid))
            .await
            .unwrap_or_default();
    let (stopped, busy, lease, stop_failed) = match stop {
        Ok((busy, lease)) => (true, busy, lease, None),
        Err(why) => (false, None, None, Some(why)),
    };
    let mut row = json!({"seat": seat_id, "stopped": stopped,
        "stop_failed": stop_failed, "held": busy,
        "lease_left": busy == Some("lease_held_or_queued"), "lease_unknown": lease.is_none(),
        "withdrawn": withdrawn,
        "rejoined": false, "said": DISABLED_WAITS});
    // N3: a lease that cannot be told counts as held: no 接續
    let lease_held = busy == Some("lease_held_or_queued") || lease != Some(false);
    if rejoin && lease_held {
        // afb95 (2) ②: the seat that goes on never keeps the lease the stopped one held
        row["rejoin_failed"] = json!("lease_held");
    }
    if rejoin_after_disable(rejoin, stopped && held.is_some(), lease_held, family_name) {
        match disable_rejoin(st, home, seat_id, family_name, t).await {
            Ok(to) => {
                row["rejoined"] = json!(true);
                row["said"] = json!(disable_rejoin_said(&to));
            }
            Err(why) => row["rejoin_failed"] = json!(why),
        }
    }
    // before the hold: a move that takes it next has a mark of its own
    drop(moving);
    drop(held);
    row
}

/// The stopped seat (the caller holds it) moved to the next account and started again in the
/// same conversation, as §2A's [`relay_rejoin`]; [`DISABLE_LINE`] is typed only once the next
/// account was taken and the seat started on it. A seat aibd never starts by itself (a host
/// seat, a dgrs one while dgrs input is off) waits for the owner.
async fn disable_rejoin(
    st: &AppState,
    home: &Path,
    seat_id: &str,
    family_name: &'static str,
    t: u64,
) -> Result<String, &'static str> {
    let (store, id) = (st.store.clone(), seat_id.to_owned());
    let meta = tokio::task::spawn_blocking(move || store.seat_meta(&id))
        .await
        .ok()
        .and_then(Result::ok)
        .flatten();
    if relay_needs_owner(meta.as_ref(), crate::seat_input::dgrs_input_on()) {
        return Err("waits_for_owner");
    }
    // its person stopped it, also while the seats before it were gone through
    if person_stopped(seat_id) {
        return Err(NOT_RUNNING);
    }
    let how = RelayHow::Disabled;
    let picked = if relay_unavailable(home).is_some() {
        first_while_off(home, seat_id, family_name)
    } else {
        relay_pick(home, seat_id, family_name, how, t)
    };
    let (from_label, to_label, direction) = picked.ok_or("no_next_account")?;
    limit_record_gone(seat_id);
    let _by_book = book_move_done(seat_id);
    let session = match crate::revive::rejoin_held(st, seat_id).await {
        Ok(s) => s,
        Err(_) if stopped_while_moving(seat_id) => return Err(NOT_RUNNING),
        Err(e) => {
            say_not_started(st, seat_id, &e, false, &to_label, how).await;
            return Err("restart_refused");
        }
    };
    if stopped_in_the_start(st, seat_id).await {
        return Err(NOT_RUNNING);
    }
    let typed = first_line_typed(st, seat_id, &session, DISABLE_LINE).await;
    crate::seats::side_event(
        st,
        "account_relay",
        "account.relay",
        json!({"provider": family_name, "from_label": from_label, "to_label": to_label,
            "direction": direction, "seat": seat_id, "session_id": session, "first_line": typed,
            "how": how.word(), "handoff": false, "said": how.said(&to_label)}),
    )
    .await;
    Ok(to_label)
}

/// `acct_enable {provider, id, ticket?}`: a disabled account used again, after the owner's
/// fingerprint (DESIGN-acct-disable §4).
pub async fn enable_act(st: AppState, body: Value, by: String) -> Response {
    if accounts_are_parents() {
        return refuse(StatusCode::FORBIDDEN, PREVIEW_PARENTS);
    }
    let Some((provider, id, ticket)) = asked_remove(&body) else {
        return refuse(StatusCode::BAD_REQUEST, "bad_acct_enable");
    };
    let home = match home_or_refuse() {
        Ok(h) => h,
        Err(r) => return *r,
    };
    if family(&provider).is_none() {
        return refuse(StatusCode::CONFLICT, "not_supported");
    }
    let book = read_book(&home);
    if !book.ordered(&provider).contains(&id) {
        return refuse(StatusCode::NOT_FOUND, "no_account");
    }
    if !book.disabled.contains_key(&id) {
        return crate::repos::nothing_to_do("not_disabled");
    }
    let label = book.label(&id);
    let bound = json!({"provider": provider, "id": id});
    let ask = crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation: OP_ENABLE,
        resource: format!("重新啟用 {provider} 的「{label}」"),
        params: serde_json::to_vec(&bound).unwrap_or_default(),
        by,
    };
    let Some(ticket) = ticket else {
        let shown = json!([{"k": "家", "v": provider}, {"k": "重新啟用", "v": label},
            {"k": "", "v": "啟用後新席與接力會再用到這一組"}]);
        return asked_with_ticket(&ask, shown).0;
    };
    if !crate::owner_ok::approved_for(&ticket, &ask) {
        return crate::repos::not_approved();
    }
    let done = with_book(&home, |b| {
        b.trouble.remove(&id);
        b.disabled.remove(&id).is_some()
    });
    match done {
        Ok(true) => {}
        Ok(false) => return crate::repos::nothing_to_do("not_disabled"),
        Err(_) => return refuse(StatusCode::INTERNAL_SERVER_ERROR, "book_not_written"),
    }
    crate::seats::side_event(
        &st,
        "account_relay",
        "account.enabled",
        json!({"provider": provider, "label": label}),
    )
    .await;
    Json(json!({"done": true})).into_response()
}

/// `acct_order`'s body.
pub fn asked_order(body: &Value) -> Option<(String, Vec<String>, Option<String>)> {
    let o = body.as_object()?;
    if o.keys()
        .any(|k| !matches!(k.as_str(), "type" | "provider" | "ids" | "ticket"))
    {
        return None;
    }
    let ids = o
        .get("ids")?
        .as_array()?
        .iter()
        .map(|v| v.as_str().map(str::to_owned))
        .collect::<Option<Vec<_>>>()?;
    let ticket = match o.get("ticket") {
        None => None,
        Some(t) => Some(t.as_str()?.to_owned()),
    };
    Some((o.get("provider")?.as_str()?.to_owned(), ids, ticket))
}

/// Are `ids` exactly the family's accounts, each once?
pub fn same_set(book: &Book, family_name: &str, ids: &[String]) -> bool {
    let mut a = book.ordered(family_name);
    let mut b = ids.to_vec();
    a.sort();
    b.sort();
    let unique = b.windows(2).all(|w| w[0] != w[1]);
    unique && a == b
}

/// The order asked is the order kept already (f163c AUDIT-empty-finger #5): nothing to save.
pub fn same_order(book: &Book, family_name: &str, ids: &[String]) -> bool {
    book.ordered(family_name) == ids
}

pub async fn order_act(st: AppState, body: Value, by: String) -> Response {
    let Some((provider, ids, ticket)) = asked_order(&body) else {
        return refuse(StatusCode::BAD_REQUEST, "bad_acct_order");
    };
    let home = match home_or_refuse() {
        Ok(h) => h,
        Err(r) => return *r,
    };
    if family(&provider).is_none() {
        return refuse(StatusCode::CONFLICT, "not_supported");
    }
    if let Some(why) = relay_unavailable(&home) {
        return refuse(StatusCode::CONFLICT, why);
    }
    let book = read_book(&home);
    if !same_set(&book, &provider, &ids) {
        return refuse(StatusCode::CONFLICT, "order_changed");
    }
    // the same order again: 200 nothing, no card, no fingerprint (ebab8 11-28 #8)
    if same_order(&book, &provider, &ids) {
        return crate::repos::nothing_to_do("order_unchanged");
    }
    let labels: Vec<String> = ids.iter().map(|i| book.label(i)).collect();
    let ask = crate::owner_ok::Ask {
        category: aib_approve::category::Category::Command,
        operation: OP_ORDER,
        resource: format!("{provider} 帳號順序:{}", labels.join(" → ")),
        params: serde_json::to_vec(&json!({"provider": provider, "ids": ids})).unwrap_or_default(),
        by,
    };
    let Some(ticket) = ticket else {
        let shown = json!([{"k": "家", "v": provider}, {"k": "順序", "v": labels.join(" → ")}]);
        return asked_with_ticket(&ask, shown).0;
    };
    if !crate::owner_ok::approved_for(&ticket, &ask) {
        return crate::repos::not_approved();
    }
    let done = with_book(&home, |b| {
        if !same_set(b, &provider, &ids) {
            return false;
        }
        b.order.insert(provider.clone(), ids.clone());
        true
    });
    match done {
        Ok(true) => {}
        Ok(false) => return refuse(StatusCode::CONFLICT, "order_changed"),
        Err(_) => return refuse(StatusCode::INTERNAL_SERVER_ERROR, "book_not_written"),
    }
    crate::seats::side_event(
        &st,
        "account_relay",
        "account.ordered",
        json!({"provider": provider}),
    )
    .await;
    Json(json!({"done": true})).into_response()
}

// ---- a seat's own account order (IFACE-seat-account-order-08de5-1128 r1): only read now;
// 9ad07 12-15 (乙): its act and the open's account_order are retired, a seat's own account is
// [`PIN`] with the owner's fingerprint; an order kept in a book is still read ([`Book::ordered_with`]) ----

/// A seat archived: its own order goes with it (council seatacct D1). Nothing written when it
/// had none.
pub fn forget_seat_order(seat: &str) {
    let Some(home) = crate::plugins_page::home_now() else {
        return;
    };
    forget_seat_order_in(&home, seat);
}

fn forget_seat_order_in(home: &Path, seat: &str) {
    if !read_book(home).seat_order.contains_key(seat) {
        return;
    }
    if with_book(home, |b| b.seat_order.remove(seat)).is_err() {
        tracing::warn!(seat_id = %seat, "a seat's account order could not be cleared");
    }
}

/// The folder of `account_id` for `provider_relogin` (none = the first account): `Err` when it
/// is no account of that family.
pub fn relogin_folder(
    provider: &str,
    account_id: Option<&str>,
) -> Result<Option<(&'static str, PathBuf)>, &'static str> {
    let Some(id) = account_id else {
        return Ok(None);
    };
    if id == first_id(provider) {
        return Ok(None);
    }
    let f = family(provider).ok_or("no_account")?;
    let home = crate::plugins_page::home_now().ok_or("no_home")?;
    let book = read_book(&home);
    book.account(id)
        .filter(|a| a.family == provider && a.method == "oauth")
        .ok_or("no_account")?;
    Ok(Some((f.env, folder_of(&home, id).ok_or("no_account")?)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A home of this test program's own, before anything is said of an account: the book of
    /// whoever runs the tests (`~/.ez2-aib`) is never written, and none of an earlier run is read.
    fn own_home() {
        static H: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
        H.get_or_init(|| {
            let d = tempfile::tempdir().unwrap();
            std::env::set_var("EZ2_AIB_HOME", d.path());
            d
        });
    }

    /// r43 (Andy 12-17 「照建議」; afb95 q_33282abd 1, 4): aibd reads looser or tighter itself.
    /// Looser: the cap removed (null, always), raised, or the month's count set back while above 0;
    /// a change with a looser part is looser. Tighter or unchanged asks nothing.
    #[test]
    fn a_key_budget_made_looser_needs_the_owner_and_a_tighter_one_does_not() {
        let l = key_cap_loosens;
        assert!(
            l(Some(None), Some(50.0), 0.0, false),
            "reason: removed_not_looser"
        );
        assert!(
            l(Some(None), None, 0.0, false),
            "reason: null_not_always_looser"
        );
        assert!(
            l(Some(Some(80.0)), Some(50.0), 0.0, false),
            "reason: raised_not_looser"
        );
        assert!(l(None, Some(50.0), 12.3, true), "reason: reset_not_looser");
        assert!(
            l(Some(Some(10.0)), Some(50.0), 12.3, true),
            "reason: lowered_and_reset_not_looser"
        );
        assert!(
            !l(Some(Some(10.0)), Some(50.0), 12.3, false),
            "reason: lowered_asks"
        );
        assert!(
            !l(Some(Some(50.0)), Some(50.0), 12.3, false),
            "reason: same_asks"
        );
        assert!(
            !l(Some(Some(50.0)), None, 12.3, false),
            "reason: new_cap_asks"
        );
        assert!(
            !l(None, Some(50.0), 0.0, true),
            "reason: reset_of_nothing_asks"
        );
        assert!(!l(None, None, 0.0, false), "reason: nothing_asks");
        // only the fields the rule reads: a period, a currency or a start is refused (afb95 2)
        assert!(key_cap_fields_ok(
            &json!({"type": KEY_CAP, "id": "a", "cap_usd": null,
            "reset_spent": true, "ticket": "t"})
        ));
        for extra in ["period", "currency", "starts_at", "loosen"] {
            let mut b = json!({"type": KEY_CAP, "id": "a", "cap_usd": 5});
            b[extra] = json!("x");
            assert!(!key_cap_fields_ok(&b), "reason: field_let_by {extra}");
        }
        assert!(
            !key_cap_fields_ok(&json!(["id"])),
            "reason: not_an_object_let_by"
        );
    }

    /// afb95 3 and NOTE-key-cap-vendor r2: the window names the vendor and says the cap before and
    /// after, whole; what does not fit, or has a word the window would change, is refused.
    #[test]
    fn a_key_budget_window_says_before_and_after_whole_or_not_at_all() {
        let w = |v: &str, l: &str, b, a, r| key_cap_words(v, l, b, a, r).unwrap_or_default();
        assert_eq!(
            w("claude", "Key-A", Some(50.0), Some(80.0), false),
            "claude Key-A:上限 $50.00 → $80.00",
            "reason: window_words"
        );
        assert_eq!(
            w("codex", "Key-A", Some(50.0), Some(80.0), false),
            "codex Key-A:上限 $50.00 → $80.00",
            "reason: window_words"
        );
        assert_eq!(
            w("claude", "Key-A", Some(50.0), None, true),
            "claude Key-A:上限 $50.00 → 不設上限;本月累計歸零",
            "reason: reset_not_said"
        );
        assert_eq!(
            w("codex", "Key-A", Some(50.0), None, true),
            "codex Key-A:上限 $50.00 → 不設上限;本月累計歸零",
            "reason: reset_not_said"
        );
        // the longest name of the family with the longest name that takes a key
        let vendor = FAMILIES
            .iter()
            .filter(|f| f.api_key)
            .map(|f| f.name)
            .max_by_key(|n| n.len())
            .unwrap();
        let long = "長".repeat(LABEL_MAX);
        for (b, a, r) in [
            (Some(50.0), Some(80.0), false),
            (Some(50.0), None, true),
            (Some(50_000.0), Some(100_000.0), false),
            (Some(100_000.0), None, true),
            (Some(50_000.0), Some(100_000.0), true),
        ] {
            assert!(
                key_cap_words(vendor, &long, b, a, r).is_some(),
                "reason: long_name_refused {b:?} {a:?} {r}"
            );
        }
        // the widest of all is 81 characters: refused whole
        assert_eq!(
            key_cap_words(vendor, &long, Some(100_000.0), Some(100_000.0), true),
            None,
            "reason: long_cut_not_refused"
        );
        // a name the window would change (its own words, its marks) is not shown changed
        for name in ["請在", "「Key-A」", "Key|A"] {
            assert_eq!(
                key_cap_words("claude", name, Some(50.0), None, false),
                None,
                "reason: changed_words_shown {name}"
            );
        }
    }

    /// NOTE-key-cap-vendor r2: two vendors with an account of one name are told apart in the
    /// window and on the page; the approval is of the cap before and after and the reset
    /// (`record_matches`: the words and the params, to the byte), never of the count, which
    /// grows while the fingerprint is waited for.
    #[test]
    fn a_key_budget_is_asked_by_vendor_and_bound_to_the_cap_and_the_reset() {
        let ask = |id: &str, caps: (f64, f64), spent: f64, reset: bool| {
            let (ask, shown) = key_cap_ask(
                &acct(id, "Key-A"),
                "Key-A",
                (Some(caps.0), Some(caps.1)),
                spent,
                reset,
                "page".into(),
            )
            .expect("reason: short_refused");
            let params: Value = serde_json::from_slice(&ask.params).unwrap();
            (ask.resource, params, shown)
        };
        let (claude, p, shown) = ask("claude:a", (50.0, 80.0), 12.3, true);
        let (codex, _, shown2) = ask("codex:a", (50.0, 80.0), 12.3, true);
        assert_ne!(claude, codex, "reason: vendors_look_alike");
        assert!(codex.starts_with("codex Key-A:"), "reason: vendor_not_said");
        assert_eq!(
            shown[0],
            json!({"k": "家", "v": "claude"}),
            "reason: vendor_not_on_page"
        );
        assert_eq!(
            shown2[0],
            json!({"k": "家", "v": "codex"}),
            "reason: vendor_not_on_page"
        );
        assert_eq!(
            shown[3],
            json!({"k": "本月累計", "v": "$12.30 → $0.00"}),
            "reason: count_not_on_page"
        );
        // aeb5c r2 L1: what is bound, said itself (the words differ too, so a ticket alone
        // would not show a param left out)
        assert_eq!(
            p,
            json!({"id": "claude:a", "cap_before": 50.0, "cap_after": 80.0, "reset_spent": true}),
            "reason: params_not_bound"
        );
        // the count moved on: the same words and params, the ticket still holds; aeb5c r2 L2:
        // the reset is said for what was asked, at a count of 0 too
        for spent in [0.0, 5.0, 99.5] {
            let (w, q, _) = ask("claude:a", (50.0, 80.0), spent, true);
            assert_eq!((&w, &q), (&claude, &p), "reason: count_in_the_approval");
            assert!(w.ends_with(";本月累計歸零"), "reason: reset_not_said");
        }
        let (w, _, _) = ask("claude:a", (50.0, 80.0), 12.3, false);
        assert!(!w.contains("累計"), "reason: count_in_the_window");
        let (w, q, _) = ask("claude:a", (60.0, 80.0), 12.3, true);
        assert!(w != claude && q != p, "reason: other_cap_same_ticket");
    }

    /// The act asks before it writes: fields checked first, a looser change asked and its ticket
    /// checked before the book is written; a page without a ticket gets the window.
    #[test]
    fn a_looser_key_budget_is_written_only_after_its_fingerprint() {
        let src = include_str!("account_relay.rs");
        let at = src.find("pub async fn key_cap_act(").unwrap();
        let body = &src[at..at + src[at..].find("\n}\n").unwrap()];
        let pos = |s: &str| {
            body.find(s)
                .unwrap_or_else(|| panic!("reason: missing {s}"))
        };
        let fields = pos("if !key_cap_fields_ok(&body) {");
        let judged = pos("if key_cap_loosens(cap_val, before, spent, reset_spent) {");
        let window = pos("return asked_with_ticket(&ask, shown).0;");
        let checked = pos("if !crate::owner_ok::approved_for(&ticket, &ask) {");
        let written = pos("if write_book(&home, &book).is_err() {");
        assert!(fields < judged && judged < window && window < checked && checked < written);
    }

    fn acct(id: &str, label: &str) -> Account {
        Account {
            id: id.into(),
            family: id.split(':').next().unwrap().into(),
            label: label.into(),
            method: "oauth".into(),
            key_last4: None,
            added_at: 1,
        }
    }

    // only the folder / link tests (cfg(unix)) write files
    #[cfg(unix)]
    fn put(p: &Path, s: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, s).unwrap();
    }

    #[test]
    fn a_new_seat_takes_the_first_account_in_order_that_is_not_full() {
        let mut b = Book {
            accounts: vec![acct("claude:a", "工作"), acct("claude:b", "備用")],
            ..Book::default()
        };
        b.order.insert(
            "claude".into(),
            vec!["claude:b".into(), "claude:first".into(), "claude:a".into()],
        );
        assert_eq!(
            b.ordered("claude"),
            ["claude:b", "claude:first", "claude:a"]
        );
        assert_eq!(b.pick("claude", 100), Ok("claude:b".into()));
        b.limits.insert("claude:b".into(), Limit { until: 500 });
        assert_eq!(
            b.pick("claude", 100),
            Ok("claude:first".into()),
            "reason: full_one_picked"
        );
        assert_eq!(
            b.pick("claude", 600),
            Ok("claude:b".into()),
            "reason: freed_one_skipped"
        );
        b.limits.insert("claude:first".into(), Limit { until: 300 });
        b.limits.insert("claude:a".into(), Limit { until: 400 });
        assert_eq!(b.pick("claude", 100), Err(300), "reason: all_full_opens");
        // an id in the order that is no account any more is dropped; a new one comes last
        b.order.insert(
            "claude".into(),
            vec!["claude:gone".into(), "claude:a".into()],
        );
        assert_eq!(
            b.ordered("claude"),
            ["claude:first", "claude:a", "claude:b"]
        );
        assert_eq!(b.next_after("claude", "claude:first", 100), None);
        assert_eq!(
            b.next_after("claude", "claude:first", 450),
            Some("claude:a".into()),
            "reason: freed_next_skipped"
        );
    }

    #[test]
    fn a_seat_relays_at_most_once_in_ten_minutes() {
        let mut b = Book::default();
        assert!(may_relay(&b, "s1", 1000));
        b.relayed.insert("s1".into(), 1000);
        assert!(
            !may_relay(&b, "s1", 1000 + RELAY_EVERY_S - 1),
            "reason: relayed_twice_in_ten_minutes"
        );
        assert!(may_relay(&b, "s1", 1000 + RELAY_EVERY_S));
        assert!(may_relay(&b, "s2", 1001));
        // relay_pick writes the time and the next account, and refuses a second one
        let t = tempfile::tempdir().unwrap();
        with_book(t.path(), |b| {
            b.accounts = vec![acct("codex:a", "第二組")];
            b.seats.insert("s9".into(), "codex:first".into());
        })
        .unwrap();
        assert_eq!(
            relay_pick(t.path(), "s9", "codex", RelayHow::Handoff, 5000),
            Some(("主帳號".into(), "第二組".into(), "forward"))
        );
        let b = read_book(t.path());
        assert_eq!(b.seats.get("s9").map(String::as_str), Some("codex:a"));
        assert_eq!(b.relayed.get("s9"), Some(&5000));
        assert_eq!(
            relay_pick(t.path(), "s9", "codex", RelayHow::Rejoined, 5100),
            None,
            "reason: second_relay"
        );
    }

    #[test]
    fn a_seat_with_a_machine_a_receipt_or_a_background_command_is_not_stopped() {
        assert_eq!(busy_why(false, false, Some(0)), None);
        assert_eq!(
            busy_why(true, false, Some(0)),
            Some("lease_held_or_queued"),
            "reason: lease_holder_stopped"
        );
        assert_eq!(
            busy_why(false, true, Some(0)),
            Some("receipt_in_flight"),
            "reason: receipt_launcher_stopped"
        );
        assert_eq!(busy_why(false, false, Some(2)), Some("background_work"));
        assert_eq!(
            busy_why(false, false, None),
            Some("procs_unread"),
            "reason: unread_tree_taken_as_idle"
        );
        // a queued seat is busy as much as the holder; another seat's lease is not ours
        let mut held = aib_lease::hosts::view(
            "m",
            Some(0),
            r#"{"state": "free", "queue": [{"owner": "@a1"}, {"owner": "6770f"}]}"#,
        );
        assert!(
            lease_busy(std::slice::from_ref(&held), "6770f"),
            "reason: queued_seat_stopped"
        );
        assert!(!lease_busy(std::slice::from_ref(&held), "b2"));
        held.queue_owners.clear();
        held.owner = Some("@6770f".into());
        assert!(lease_busy(&[held], "6770f"));
        // CLI 10 → shell 11 → cargo 12 (work); CLI 10 → node 13 (its tool server, not work)
        let p = |pid: u32, up: u32, name: &str| (pid, up, name.to_owned(), Vec::new());
        let procs = vec![
            p(10, 1, "claude"),
            p(11, 10, "zsh"),
            p(12, 11, "cargo"),
            p(14, 12, "rustc"),
            p(13, 10, "node"),
            p(20, 1, "ssh"),
        ];
        assert_eq!(
            work_under(10, &procs).len(),
            2,
            "reason: background_command_missed"
        );
        assert!(work_under(10, &procs[..2]).is_empty());
        assert!(work_under(13, &procs).is_empty());
    }

    /// DESIGN-relay-wait-and-carry r1 §2.1 (afb95 L1, aeb5c P2 N1): the CLI's own file watcher
    /// does not keep a seat from its relay; a real command beside or under it does, and so
    /// does a git whose command line was not read.
    #[test]
    fn the_clis_own_file_watcher_is_not_the_seats_work() {
        let argv = |line: &str| -> Vec<String> { line.split(' ').map(str::to_owned).collect() };
        let row = |pid: u32, up: u32, line: &str| {
            let a = argv(line);
            (pid, up, a[0].clone(), a)
        };
        let seat = |more: &[ProcRow]| -> Vec<String> {
            let mut v = vec![row(10, 1, "claude"), row(11, 10, "sh -c x")];
            v.extend(more.iter().cloned());
            work_under(10, &v)
        };
        for own in [
            "git fsmonitor--daemon run",
            "git -c core.fsmonitor=false -C /w fsmonitor--daemon run --ipc-threads=8",
            "git --git-dir=/w/.git fsmonitor--daemon run",
            "git.exe fsmonitor--daemon run",
            "GIT.EXE fsmonitor--daemon run",
        ] {
            assert!(
                seat(&[row(12, 11, own)]).is_empty(),
                "reason: own_watcher_counted {own}"
            );
        }
        for work in [
            "git status",
            "git xfsmonitor--daemon run",
            "git fsmonitor--daemon-x run",
            "git commit -m fsmonitor--daemon",
            "git -C fsmonitor--daemon fetch",
            "git -c fsmonitor--daemon",
            "notgit fsmonitor--daemon run",
            "cargo fsmonitor--daemon run",
        ] {
            assert_eq!(
                seat(&[row(12, 11, work)]).len(),
                1,
                "reason: work_taken_as_the_watcher {work}"
            );
        }
        assert_eq!(
            seat(&[(12, 11, "git".to_owned(), Vec::new())]),
            ["git"],
            "reason: unread_command_line_taken_as_the_watcher"
        );
        // the watcher alone is left out: beside it and under it the count goes on
        assert_eq!(
            seat(&[
                row(12, 11, "git fsmonitor--daemon run"),
                row(13, 11, "cargo test")
            ]),
            ["cargo"],
            "reason: work_beside_the_watcher_missed"
        );
        assert_eq!(
            seat(&[
                row(12, 11, "git fsmonitor--daemon run"),
                row(13, 12, "cargo test")
            ]),
            ["cargo"],
            "reason: work_under_the_watcher_missed"
        );
        // the log's names: five at most, each once, each cut short
        let many: Vec<String> = ["a", "a", "b", "c", "d", "e", "f"]
            .map(str::to_owned)
            .into();
        assert_eq!(
            work_names(&many),
            ["a", "b", "c", "d", "e"],
            "reason: work_names_not_bounded"
        );
        assert_eq!(
            work_names(&["x".repeat(99)])[0].len(),
            40,
            "reason: work_names_not_bounded"
        );
    }

    /// The same with real processes: git's own watcher in a scratch repository, as a shell
    /// starts it. (git has no watcher of its own on every Linux,
    /// and the shell words are Unix ones.)
    #[cfg(target_os = "macos")]
    #[test]
    fn a_real_git_watcher_under_a_shell_is_read_and_not_counted() {
        use std::process::{Command, Stdio};
        struct Kill(Vec<std::process::Child>, PathBuf);
        impl Drop for Kill {
            fn drop(&mut self) {
                let _ = git(&self.1, &["fsmonitor--daemon", "stop"]);
                for c in &mut self.0 {
                    let _ = c.kill();
                    let _ = c.wait();
                }
            }
        }
        fn git(dir: &Path, args: &[&str]) -> bool {
            Command::new("git")
                .arg("-C")
                .arg(dir)
                .args(args)
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        }
        let t = tempfile::tempdir().unwrap();
        assert!(git(t.path(), &["init", "-q"]));
        // the outer shell stands for the CLI; the inner one starts the watcher, as the CLI does
        let under = |inner: &str| {
            Command::new("/bin/sh")
                .args(["-c", "/bin/sh -c \"$1\"; :", "cli", inner])
                .current_dir(t.path())
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap()
        };
        let mut up = Kill(Vec::new(), t.path().to_path_buf());
        up.0.push(under(
            "git -c core.fsmonitor=false fsmonitor--daemon run; :",
        ));
        let cli = up.0[0].id();
        // wait for the git itself, its command line read
        let mut found = None;
        for _ in 0..200 {
            let procs = procs_now().unwrap();
            let shells: Vec<u32> = procs.iter().filter(|r| r.1 == cli).map(|r| r.0).collect();
            let git = procs
                .iter()
                .find(|r| shells.contains(&r.1) && is_git(&r.2) && !r.3.is_empty());
            if let Some(g) = git {
                found = Some((g.3.clone(), work_under(cli, &procs)));
                break;
            }
            // another program's start is no event of ours to wait for
            #[allow(clippy::disallowed_methods)]
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let (line, work) = found.expect("reason: real_watcher_not_seen");
        assert!(
            line.iter().any(|a| a == "fsmonitor--daemon"),
            "reason: real_command_line_not_read {line:?}"
        );
        assert!(work.is_empty(), "reason: own_watcher_counted {work:?}");
    }

    #[test]
    fn an_account_id_aibd_would_not_give_names_no_folder() {
        let h = Path::new("/h");
        assert!(folder_of(h, "codex:ab12cd34ef56").is_some());
        for bad in [
            "codex:../../x",
            "codex:AB",
            "codex:",
            "codex:first",
            "codex:0123456789abc",
            "other:ab",
            "ab",
            "codex:a/b",
        ] {
            assert!(
                folder_of(h, bad).is_none(),
                "reason: bad_id_named_a_folder {bad}"
            );
        }
    }

    #[test]
    fn a_claude_key_seat_gets_aibds_helper_in_its_one_settings_and_never_the_key() {
        assert!(key_ok("claude", "sk-ant-api03-abcdefghijklmnop"));
        assert!(
            !key_ok("claude", "sk-proj-abcdefghijklmnopqrst"),
            "reason: codex_key_taken_for_claude"
        );
        let exe = if cfg!(windows) {
            PathBuf::from(r"C:\Program Files\AIB\aibd.exe")
        } else {
            PathBuf::from("/opt/aib/bin/aibd")
        };
        let home = if cfg!(windows) {
            PathBuf::from(r"C:\Users\u\.ez2-aib")
        } else {
            PathBuf::from("/Users/u/.ez2-aib")
        };
        let cmd = helper_command(&exe, "claude:ab12cd34", &home).unwrap();
        assert_eq!(
            cmd,
            format!(
                "\"{}\" acct-key claude:ab12cd34 \"{}\"",
                exe.display(),
                home.display()
            ),
            "reason: helper_home_not_named"
        );
        assert!(
            helper_command(&exe, "codex:ab12", &home).is_none(),
            "reason: codex_helper"
        );
        assert!(helper_command(&exe, "claude:../x", &home).is_none());
        assert!(helper_command(Path::new("aibd"), "claude:ab12", &home).is_none());
        assert!(
            helper_command(&exe, "claude:ab12", Path::new("rel/.ez2-aib")).is_none(),
            "reason: helper_home_not_one_word"
        );
        let quoted = if cfg!(windows) {
            r#"C:\a"b\aibd.exe"#
        } else {
            "/a\"b/aibd"
        };
        assert!(
            helper_command(Path::new(quoted), "claude:ab12", &home).is_none(),
            "reason: quote_in_helper_path"
        );
        let none = |_: &Path| None;
        // no settings yet: one is added, holding the helper only
        let mut a = vec!["claude".to_owned(), "--resume".to_owned(), "u".to_owned()];
        assert!(fold_key_helper(&mut a, &cmd, &none));
        assert_eq!(a.iter().filter(|x| *x == "--settings").count(), 1);
        let v: Value = serde_json::from_str(a.last().unwrap()).unwrap();
        assert_eq!(v["apiKeyHelper"], cmd.as_str());
        // a work seat's sandbox settings: folded in, the sandbox kept
        let mut a = vec![
            "claude".to_owned(),
            "--settings".to_owned(),
            r#"{"sandbox":{"enabled":true}}"#.to_owned(),
        ];
        assert!(fold_key_helper(&mut a, &cmd, &none));
        let v: Value = serde_json::from_str(&a[2]).unwrap();
        assert_eq!(v["sandbox"]["enabled"], true, "reason: sandbox_lost");
        assert_eq!(v["apiKeyHelper"], cmd.as_str());
        // the gate's settings file: its JSON taken in place of the path
        let gate = |_: &Path| Some(r#"{"hooks":{"Stop":[]}}"#.to_owned());
        let mut a = vec![
            "claude".to_owned(),
            "--settings".to_owned(),
            "/v/gate-1.json".to_owned(),
        ];
        assert!(fold_key_helper(&mut a, &cmd, &gate));
        let v: Value = serde_json::from_str(&a[2]).unwrap();
        assert!(v["hooks"]["Stop"].is_array(), "reason: gate_hooks_lost");
        // a file not read, a value not an object, two settings: the seat is not opened
        let mut a = vec![
            "claude".to_owned(),
            "--settings".to_owned(),
            "/v/x.json".to_owned(),
        ];
        assert!(!fold_key_helper(&mut a, &cmd, &none));
        let mut a = vec![
            "claude".to_owned(),
            "--settings".to_owned(),
            "[1]".to_owned(),
        ];
        let arr = |_: &Path| Some("[1]".to_owned());
        assert!(
            !fold_key_helper(&mut a, &cmd, &arr),
            "reason: not_object_folded"
        );
        let mut a = vec![
            "--settings".to_owned(),
            "{}".to_owned(),
            "--settings".to_owned(),
            "{}".to_owned(),
        ];
        assert!(
            !fold_key_helper(&mut a, &cmd, &none),
            "reason: second_settings_folded"
        );
        // the key itself is nowhere in what the seat is started with
        assert!(!a.concat().contains("sk-ant-"));
    }

    #[test]
    fn a_seat_whose_own_account_freed_or_that_is_gone_stops_waiting() {
        assert!(still_waits(true, true));
        assert!(!still_waits(true, false), "reason: freed_seat_relayed");
        assert!(!still_waits(false, true), "reason: gone_seat_waits_forever");
    }

    /// 3e53b 11-29: a host seat, or a seat whose mode is not read, is never stopped for the
    /// next account, said before the handoff is looked for; a dgrs seat is told as one.
    #[test]
    fn a_host_seat_is_not_stopped_for_the_next_account() {
        let seat = |mode: Option<&str>| aib_store::SeatMeta {
            seat_id: "seat_a".into(),
            provider: "claude".into(),
            role: None,
            cwd: "/w".into(),
            model: None,
            model_pinned: false,
            resume_id: None,
            project_uid: None,
            persona_uid: Some("p".into()),
            brain_route: None,
            updated_at: String::new(),
            mode: mode.map(str::to_owned),
            axis_id: None,
            cabin: None,
        };
        assert_eq!(
            relay_mode(&seat(Some("host"))),
            Err("host_seat_waits_for_owner"),
            "reason: host_seat_relayed"
        );
        for unread in [None, Some(""), Some("Host")] {
            assert_eq!(
                relay_mode(&seat(unread)),
                Err("seat_mode_unknown_waits"),
                "reason: unknown_mode_relayed {unread:?}"
            );
        }
        assert_eq!(relay_mode(&seat(Some("safe"))), Ok(false));
        assert_eq!(relay_mode(&seat(Some("work"))), Ok(false));
        // a 管理網站 seat waits for the owner as a host seat: no relay types into it (afb95 12-11)
        assert!(
            relay_mode(&seat(Some("site"))).is_err(),
            "reason: site_seat_relayed"
        );
        assert_eq!(relay_mode(&seat(Some("dgrs"))), Ok(true));
    }

    /// 3e53b 11-29 (B): what decides a relay is apart from what stops and starts; told on the
    /// four kinds of seat, with the next account free and with every account full. Only a seat
    /// let through here can be handed to the stop (`relay_go` takes a `Relayable`).
    #[test]
    fn only_a_judged_seat_is_stopped_for_the_next_account() {
        let seat = |mode: Option<&str>| aib_store::SeatMeta {
            seat_id: "seat_a".into(),
            provider: "codex".into(),
            role: None,
            cwd: "/w".into(),
            model: None,
            model_pinned: false,
            resume_id: Some("conv-1".into()),
            project_uid: None,
            persona_uid: Some("p".into()),
            brain_route: None,
            updated_at: String::new(),
            mode: mode.map(str::to_owned),
            axis_id: None,
            cabin: None,
        };
        // the seat's own account (the first) is full; the second is free, or full too
        let book = |next_full: bool| {
            let mut b = Book {
                accounts: vec![acct("codex:a", "第二組")],
                ..Book::default()
            };
            b.limits.insert("codex:first".into(), Limit { until: 2000 });
            if next_full {
                b.limits.insert("codex:a".into(), Limit { until: 2000 });
            }
            b
        };
        for next_full in [false, true] {
            let b = book(next_full);
            // a host seat, a seat whose mode is not read: never, whatever the book says, and
            // said before any handoff is looked for
            assert_eq!(
                judged::waits("seat_a", Some(&seat(Some("host"))), &b, 1000).unwrap_err(),
                "host_seat_waits_for_owner",
                "reason: host_seat_let_through next_full={next_full}"
            );
            for unread in [None, Some(""), Some("Host")] {
                assert_eq!(
                    judged::waits("seat_a", Some(&seat(unread)), &b, 1000).unwrap_err(),
                    "seat_mode_unknown_waits",
                    "reason: unknown_mode_let_through {unread:?} next_full={next_full}"
                );
            }
            // a dgrs seat goes where a dgrs seat takes input and waits where it does not (9ad07
            // pv22b B: the gate aibd's own restart asks); a safe seat goes when the next
            // account is free
            let dgrs = judged::waits("seat_a", Some(&seat(Some("dgrs"))), &b, 1000)
                .unwrap()
                .ready(&b, 1000, true, 0, false);
            let dgrs_on = judged::waits("seat_a", Some(&seat(Some("dgrs"))), &b, 1000)
                .unwrap()
                .ready(&b, 1000, true, 0, true);
            let safe = judged::waits("seat_a", Some(&seat(Some("safe"))), &b, 1000)
                .unwrap()
                .ready(&b, 1000, true, 0, false);
            if next_full {
                assert_eq!(dgrs.unwrap_err(), "all_full");
                assert_eq!(dgrs_on.unwrap_err(), "all_full");
                assert_eq!(safe.unwrap_err(), "all_full");
            } else {
                assert_eq!(
                    dgrs.unwrap_err(),
                    "dgrs_input_off",
                    "reason: dgrs_seat_let_through"
                );
                let on = dgrs_on.unwrap_or_else(|why| panic!("reason: dgrs_on_seat_waits {why}"));
                assert_eq!(on.seat_id(), "seat_a");
                let safe = safe.unwrap_or_else(|why| panic!("reason: safe_seat_waits {why}"));
                assert_eq!(safe.seat_id(), "seat_a");
                assert_eq!(safe.family(), "codex");
                assert_eq!(safe.resume_id(), Some("conv-1"));
            }
        }
        // its own account freed, or no record: it no longer waits (and nothing is let through)
        let mut freed = book(false);
        freed.limits.clear();
        assert_eq!(
            judged::waits("seat_a", Some(&seat(Some("safe"))), &freed, 1000).unwrap_err(),
            "no_longer_waits"
        );
        assert_eq!(
            judged::waits("seat_a", None, &book(false), 1000).unwrap_err(),
            "no_longer_waits"
        );
        // without its handoff read back, a safe seat is not let through either
        assert_eq!(
            judged::waits("seat_a", Some(&seat(Some("safe"))), &book(false), 1000)
                .unwrap()
                .ready(&book(false), 1000, false, 0, true)
                .unwrap_err(),
            "no_handoff"
        );
        // the stop takes what the judge made, not a record
        let src = include_str!("account_relay.rs");
        let code = &src[..src.find("\nmod tests {").unwrap_or(0)];
        assert!(
            code.contains("    judged: judged::Relayable,\n"),
            "reason: the_stop_takes_an_unjudged_seat"
        );
        // the pass asks this machine's own dgrs switch, the one revive::plan asks
        assert!(
            code.contains("        crate::seat_input::dgrs_input_on(),\n    )?;"),
            "reason: dgrs_switch_not_asked"
        );
    }

    #[test]
    fn a_seat_is_stopped_for_the_next_account_only_with_its_handoff_read_back() {
        assert_eq!(relay_ready(true, true, false, true, 0), Ok(()));
        assert_eq!(
            relay_ready(true, true, false, false, 0),
            Err("no_handoff"),
            "reason: stopped_without_handoff"
        );
        assert_eq!(
            relay_ready(false, true, false, true, 0),
            Err("relayed_recently")
        );
        assert_eq!(relay_ready(true, false, false, true, 0), Err("all_full"));
        assert_eq!(
            relay_ready(true, true, true, true, 0),
            Err("dgrs_input_off"),
            "reason: dgrs_relayed_where_it_takes_no_input"
        );
        assert_eq!(relay_ready(true, true, false, true, 2), Err("seat_busy"));
    }

    #[test]
    fn a_quota_at_its_limit_is_told_with_when_it_frees() {
        let q = json!({"windows": [{"name": "five_hour", "used_pct": 100.0, "resets_at": 900},
            {"name": "seven_day", "used_pct": 40.0, "resets_at": 5000}]});
        assert_eq!(limit_of(&q, 100), Some(900));
        let q = json!({"windows": [{"name": "five_hour", "used_pct": 80.0, "resets_at": 900}]});
        assert_eq!(limit_of(&q, 100), None, "reason: under_limit_taken_full");
        let q = json!({"status": "rejected", "windows": [{"name": "x", "used_pct": 99.0}]});
        assert_eq!(limit_of(&q, 100), Some(3700));
    }

    /// 用量上限 §2A (afb95 2A M1): a seat goes on without a handoff only when its last turn
    /// after its last text failed on the account's limit; a turn that went well after it, or a
    /// failure of another kind, needs the handoff again.
    #[test]
    fn a_seat_goes_on_without_a_handoff_only_after_a_turn_failed_on_its_limit() {
        const LIMIT: &str = "You've hit your limit · resets 3pm (Asia/Taipei)";
        const INPUT: &str = "2026-12-15T08:00:00.000Z";
        const AFTER: &str = "2026-12-15T08:00:05.000Z";
        let mut m = BTreeMap::new();
        let at = |m: &BTreeMap<String, String>| m.get("seat_a").cloned();
        // the limit: goes on
        record_turn_end(&mut m, "seat_a", Some(LIMIT), AFTER);
        assert!(
            stuck_at_limit(at(&m).as_deref(), Some(INPUT), false),
            "reason: limit_needs_handoff"
        );
        assert!(
            !stuck_at_limit(at(&m).as_deref(), Some(INPUT), true),
            "reason: rejoined_in_a_turn"
        );
        assert!(
            !stuck_at_limit(at(&m).as_deref(), Some("2026-12-15T08:00:09.000Z"), false),
            "reason: failure_before_last_text_taken"
        );
        assert!(
            !stuck_at_limit(at(&m).as_deref(), None, false),
            "reason: no_text_written_taken"
        );
        // the limit, then a turn that went well: the handoff again
        record_turn_end(&mut m, "seat_a", None, AFTER);
        assert!(
            !stuck_at_limit(at(&m).as_deref(), Some(INPUT), false),
            "reason: success_did_not_clear"
        );
        // another failure: the handoff again
        record_turn_end(&mut m, "seat_a", Some(LIMIT), AFTER);
        record_turn_end(
            &mut m,
            "seat_a",
            Some("API Error: 529 Overloaded. This is a server-side issue"),
            AFTER,
        );
        assert!(
            !stuck_at_limit(at(&m).as_deref(), Some(INPUT), false),
            "reason: other_failure_taken_as_limit"
        );
        // aibd's own record, read through turn_ended
        turn_ended("seat_t2a_only_here", Some(LIMIT));
        assert!(
            limit_failed_at("seat_t2a_only_here").is_some(),
            "reason: limit_not_kept"
        );
        turn_ended("seat_t2a_only_here", None);
        assert!(
            limit_failed_at("seat_t2a_only_here").is_none(),
            "reason: success_did_not_clear"
        );
    }

    /// §2A: a seat without a handoff is relayed only by rejoining, once (its record goes at the
    /// relay); the page is told no handoff was read (afb95 2A N2); a context file goes once a
    /// turn ended (M2).
    #[test]
    fn a_seat_stuck_at_its_limit_rejoins_once_and_the_page_is_told() {
        let src = include_str!("account_relay.rs");
        let code = &src[..src.find("\nmod tests {").unwrap()];
        let one = &code[code.find("async fn relay_one(").unwrap()..];
        let one = &one[..one.find("\n}\n").unwrap()];
        assert!(
            one.contains("        handoff.is_some() || stuck,\n")
                && one.contains(
                    "        None if stuck => relay_rejoin(st, home, judged, t).await,\n"
                )
                && one.contains("        None => Err(\"no_handoff\"),\n"),
            "reason: rejoin_without_limit"
        );
        let re = &code[code.find("async fn relay_rejoin(").unwrap()..];
        let re = &re[..re.find("\n}\n").unwrap()];
        // RJ8: the two records go after the next account is picked (none to go to: both stay)
        // and before the seat starts again; each of these is there exactly once, so a second
        // line of the same words cannot stand in for one taken away
        let stop = re
            .find("stop_for_relay(st, seat_id).await?;")
            .expect("reason: rejoined_unstopped");
        let pick = re
            .find("relay_pick(home, seat_id, judged.family(), how, t)")
            .expect("reason: record_gone_before_pick");
        let gone_is = concat!("limit_record_", "gone(judged.seat_id());");
        let book_is = concat!("let by_book = book_move_", "done(seat_id);");
        let gone = re.find(gone_is).expect("reason: record_kept_after_relay");
        let book = re
            .find(book_is)
            .expect("reason: book_move_kept_after_relay");
        let start = re
            .find("crate::revive::rejoin_held(st, seat_id)")
            .expect("reason: record_kept_after_relay");
        assert!(stop < pick, "reason: rejoined_unstopped");
        assert!(
            pick < gone && pick < book,
            "reason: record_gone_before_pick"
        );
        assert!(gone < start, "reason: record_kept_after_relay");
        assert!(book < start, "reason: book_move_kept_after_relay");
        for words in [
            "stop_for_relay(st, seat_id).await?;",
            "relay_pick(home, seat_id, judged.family(), how, t)",
            gone_is,
            book_is,
            "crate::revive::rejoin_held(st, seat_id)",
        ] {
            assert_eq!(
                re.matches(words).count(),
                1,
                "reason: not_once_in_rejoin {words}"
            );
        }
        // the short calls, each once and after the pick: a second line written another way
        // (no `let`, another name) is seen too (afb95 L1, aeb5c M1 on the disable note)
        let book_call = concat!("book_move_", "done(");
        let gone_call = concat!("limit_record_", "gone(");
        assert_eq!(
            re.matches(book_call).count(),
            1,
            "reason: book_move_done_twice_in_rejoin"
        );
        assert_eq!(
            re.matches(gone_call).count(),
            1,
            "reason: limit_record_gone_twice_in_rejoin"
        );
        assert!(
            re.find(book_call).is_some_and(|at| pick < at)
                && re.find(gone_call).is_some_and(|at| pick < at),
            "reason: record_gone_before_pick"
        );
        assert!(
            !re.contains(".remove(seat_id)"),
            "reason: record_taken_beside_the_one_place"
        );
        assert!(re.contains("\"handoff\": false"), "reason: page_not_told");
        assert_eq!(rejoin_said("B"), "沒有交接，直接接續換到 B");
        // the record is aibd's reading of the program's own result line, both ways
        let usage = include_str!("usage.rs");
        assert!(
            usage.contains("crate::account_relay::turn_ended(sid, Some(txt.unwrap_or_default()));")
                && usage.contains("crate::account_relay::turn_ended(sid, None);"),
            "reason: turn_end_not_read"
        );
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("relay-ctx-seat_t2a_ctx.md");
        std::fs::write(&f, "x").unwrap();
        ctx_file_written("seat_t2a_ctx", f.clone());
        turn_ended("seat_t2a_ctx", None);
        assert!(!f.exists(), "reason: context_file_kept");
    }

    /// RJ8 (afb95 REVIEW-NOTE-rj8-fix r2 M1 C1 C2 C5, aeb5c REVIEW-NOTE-rj8-r2 L3–L6): going on
    /// on the next account takes the seat's limit record and its book move away, its own only;
    /// after that it is not stuck until a turn of its own fails again. The records are written
    /// with [`record_turn_end`] and fixed times: no `turn_ended`, nothing of the machine's home
    /// is read. The account-disabled relay takes the limit record and the book move the same
    /// way, after its pick.
    #[test]
    fn a_seat_that_went_on_is_stuck_again_only_after_a_turn_of_its_own() {
        const ME: &str = "seat_rj8_went_on_only_here";
        const OTHER: &str = "seat_rj8_beside_only_here";
        const LIMIT: &str = "You've hit your limit · resets 3pm (Asia/Taipei)";
        const INPUT: &str = "2026-12-15T08:00:00.000Z";
        const FAILED: &str = "2026-12-15T08:00:05.000Z";
        const REJOIN_LINE_AT: &str = "2026-12-15T08:00:09.000Z";
        const FAILED_AGAIN: &str = "2026-12-15T08:00:20.000Z";
        let fail = |seat: &str, at: &str| {
            let mut m = limit_failed()
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            record_turn_end(&mut m, seat, Some(LIMIT), at);
        };
        let stuck = |seat: &str, last_input: &str| {
            stuck_at_limit(limit_failed_at(seat).as_deref(), Some(last_input), false)
        };
        fail(ME, FAILED);
        fail(OTHER, FAILED);
        assert!(
            stuck(ME, INPUT) && stuck(OTHER, INPUT),
            "reason: limit_not_kept"
        );
        // C5: the line aibd writes to the seat after the relay is a later "last written": the
        // failure before it does not count (the second layer, when that write went through)
        assert!(
            !stuck(ME, REJOIN_LINE_AT),
            "reason: failure_before_rejoin_line_taken"
        );
        // the write did not go through (the last written stays INPUT): only the record's going
        // keeps the seat from going on again
        limit_record_gone(OTHER);
        assert!(stuck(ME, INPUT), "reason: another_seats_record_taken");
        assert!(
            limit_failed_at(OTHER).is_none() && !stuck(OTHER, INPUT),
            "reason: record_kept_after_relay"
        );
        limit_record_gone(ME);
        assert!(!stuck(ME, INPUT), "reason: record_kept_after_relay");
        // a second relay needs a turn of its own that fails
        fail(ME, FAILED_AGAIN);
        assert!(stuck(ME, REJOIN_LINE_AT), "reason: second_failure_not_kept");
        limit_record_gone(ME);
        // the book's move: while it is there the seat counts as stuck (relay_one)
        book_moves()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .extend([ME.to_owned(), OTHER.to_owned()]);
        assert!(book_moved(ME) && book_moved(OTHER));
        assert!(book_move_done(OTHER), "reason: book_move_not_said");
        assert!(book_moved(ME), "reason: another_seats_book_move_taken");
        assert!(!book_moved(OTHER), "reason: book_move_kept_after_relay");
        assert!(!book_move_done(OTHER), "reason: book_move_said_twice");
        assert!(
            book_move_done(ME) && !book_moved(ME),
            "reason: book_move_kept_after_relay"
        );
        let src = include_str!("account_relay.rs");
        let code = &src[..src.find("\nmod tests {").unwrap()];
        let one = &code[code.find("async fn relay_one(").unwrap()..];
        let one = &one[..one.find("\n}\n").unwrap()];
        assert!(
            one.contains("    ) || (book_moved(seat_id) && !st.sessions.in_turn(seat_id));\n"),
            "reason: book_move_not_read_as_stuck"
        );
        // the account-disabled relay: the same record, after its pick, before the start
        let dis = &code[code.find("async fn disable_rejoin(").unwrap()..];
        let dis = &dis[..dis.find("\n}\n").unwrap()];
        let gone_is = concat!("limit_record_", "gone(seat_id);");
        let pick = dis
            .find("relay_pick(home, seat_id, family_name, how, t)")
            .expect("reason: disabled_record_gone_before_pick");
        let gone = dis
            .find(gone_is)
            .expect("reason: disabled_record_kept_after_relay");
        let start = dis
            .find("crate::revive::rejoin_held(st, seat_id)")
            .expect("reason: disabled_record_kept_after_relay");
        assert!(pick < gone, "reason: disabled_record_gone_before_pick");
        assert!(gone < start, "reason: disabled_record_kept_after_relay");
        for words in [
            "relay_pick(home, seat_id, family_name, how, t)",
            gone_is,
            "crate::revive::rejoin_held(st, seat_id)",
        ] {
            assert_eq!(
                dis.matches(words).count(),
                1,
                "reason: not_once_in_disable_rejoin {words}"
            );
        }
        // its book move ends at the same place (afb95 L2 on e539fa32d9): after the pick, before
        // the start, the short call exactly once
        let book_is = concat!("book_move_", "done(seat_id);");
        let book = dis
            .find(book_is)
            .expect("reason: disabled_book_move_kept_after_relay");
        assert!(pick < book, "reason: disabled_book_move_done_before_pick");
        assert!(book < start, "reason: disabled_book_move_kept_after_relay");
        assert_eq!(
            dis.matches(book_is).count(),
            1,
            "reason: disabled_book_move_not_once"
        );
        let gone_call = concat!("limit_record_", "gone(");
        assert_eq!(
            dis.matches(gone_call).count(),
            1,
            "reason: disabled_limit_record_not_once"
        );
        assert!(
            dis.find(gone_call).is_some_and(|at| pick < at),
            "reason: disabled_record_gone_before_pick"
        );
        assert!(
            !dis.contains(".remove(seat_id)"),
            "reason: record_taken_beside_the_one_place"
        );
    }

    /// NOTE-relay-not-started-event r4 (afb95 M1 L1–L3 N1 and its appendices, aeb5c L1–L6): a
    /// seat the book moved to its next account and that did not start there is said to the
    /// page as `account.relay_not_started`, five fields, by the relay that was refused, once;
    /// the pass does not say `account.relay_failed` for it too. What the event carries and
    /// where it is written are held here; nothing runs the three relays end to end.
    #[test]
    fn a_seat_moved_and_not_started_is_said_once_by_the_relay_that_was_refused() {
        use crate::revive::{NotRestarted as N, Skip as S};
        use NotStartedWhy as W;
        const SEAT: &str = "seat_rns_only_here";
        const LABEL: &str = "label rns only here";
        let ev = not_started_event(SEAT, W::StartFailed, true, LABEL, RelayHow::Rejoined);
        let mut keys: Vec<&str> = ev.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            ["auto", "path", "seat", "to_label", "why"],
            "reason: not_started_fields"
        );
        assert_eq!(ev["seat"], SEAT, "reason: not_started_seat");
        assert_eq!(ev["to_label"], LABEL, "reason: not_started_label");
        assert_eq!(ev["auto"], true, "reason: not_started_auto");
        let by_person = not_started_event(SEAT, W::Other, false, LABEL, RelayHow::Disabled);
        assert_eq!(by_person["auto"], false, "reason: not_started_auto");
        // no name for the account: the label stays empty, never an id or anything else
        let unnamed = not_started_event(SEAT, W::Other, false, "", RelayHow::Handoff);
        assert_eq!(unnamed["to_label"], "", "reason: not_started_empty_label");
        assert_eq!(
            unnamed.as_object().unwrap().len(),
            5,
            "reason: not_started_fields"
        );
        for (how, word) in [
            (RelayHow::Rejoined, "rejoin"),
            (RelayHow::Disabled, "disabled"),
            (RelayHow::Handoff, "handoff"),
        ] {
            assert_eq!(
                not_started_event(SEAT, W::Other, false, LABEL, how)["path"],
                word,
                "reason: not_started_path {word}"
            );
        }
        // every source by name; `perm_expired` stands for the refusals with a code of their own
        for (e, want, tag) in [
            (N::Skip(S::HostWaits), W::WaitsForOwner, "host_waits"),
            (
                N::Skip(S::ModeUnknownWaits),
                W::WaitsForOwner,
                "mode_unknown",
            ),
            (N::Skip(S::Start), W::StartFailed, "start"),
            (N::Running, W::RunsAlready, "running"),
            (N::Skip(S::Refused("perm_expired")), W::Other, "refused"),
            (N::Skip(S::Held), W::Other, "held"),
            (N::Unknown, W::Other, "unknown"),
            (N::Archived, W::Other, "archived"),
            (N::Unread, W::Other, "unread"),
            (N::Skip(S::NoConversationId), W::Other, "no_conversation_id"),
            (N::Skip(S::Provider), W::Other, "provider"),
            (N::Skip(S::NoMode), W::Other, "no_mode"),
            (N::Skip(S::PersonaGone), W::Other, "persona_gone"),
            (N::Skip(S::PersonaText), W::Other, "persona_text"),
            (N::Skip(S::DgrsOff), W::Other, "dgrs_off"),
            (N::Skip(S::StopUnconfirmed), W::Other, "stop_unconfirmed"),
            (N::Skip(S::Folder), W::Other, "folder"),
        ] {
            assert_eq!(not_started_why(&e), want, "reason: not_started_why_{tag}");
        }
        let classes = [
            (W::WaitsForOwner, "waits_for_owner"),
            (W::StartFailed, "start_failed"),
            (W::RunsAlready, "runs_already"),
            (W::Other, "other"),
        ];
        let mut logs = std::collections::BTreeSet::new();
        for (class, word) in classes {
            assert_eq!(
                not_started_event(SEAT, class, false, LABEL, RelayHow::Rejoined)["why"],
                word,
                "reason: not_started_why_word {word}"
            );
            let log = class.log_word();
            assert!(
                log.starts_with("moved to the next account") && !log.contains("the seat waits"),
                "reason: not_started_log_word {word}"
            );
            logs.insert(log);
        }
        assert_eq!(logs.len(), 4, "reason: not_started_log_word same");
        // the log's code is the fixed one, the refusal's own reason code and nothing more
        assert_eq!(
            not_restarted_code(&N::Skip(S::Refused("perm_expired"))),
            "perm_expired"
        );
        assert_eq!(not_restarted_code(&N::Running), "seat_running");
        // the pass: one event for one failure, and its log line does not say "waits"
        assert!(
            !pass_says_failed("restart_refused"),
            "reason: pass_said_failed_too"
        );
        assert!(
            pass_says_failed("all_full") && pass_says_failed("no_handoff"),
            "reason: pass_silent_on_a_failed_move"
        );
        assert!(
            !waits_word("restart_refused").contains("the seat waits")
                && waits_word("all_full") == "account relay: the seat waits"
                && waits_word("restart_refused") != waits_word("all_full"),
            "reason: waits_word_refused"
        );
        let src = include_str!("account_relay.rs");
        let code = &src[..src.find("\nmod tests {").unwrap()];
        let body = |f: &str| {
            let b = &code[code.find(f).unwrap()..];
            &b[..b.find("\n}\n").unwrap()]
        };
        let call = concat!("say_not_", "started(st, seat_id, ");
        let any_call = concat!("say_not_", "started(");
        let refused = concat!("return Err(\"restart_", "refused\")");
        for (f, start, tag) in [
            (
                "async fn relay_rejoin(",
                "crate::revive::rejoin_held(st, seat_id)",
                "rejoin",
            ),
            (
                "async fn disable_rejoin(",
                "crate::revive::rejoin_held(st, seat_id)",
                "disabled",
            ),
            (
                "async fn switch_now(",
                "crate::revive::rejoin_held(st, seat_id)",
                "chosen",
            ),
            (
                "async fn relay_go(",
                "crate::revive::start_fresh(st, seat_id, conv.clone())",
                "handoff",
            ),
        ] {
            let b = body(f);
            let said = b.matches(call).count();
            assert!(said >= 1, "reason: not_started_not_said_{tag}");
            assert!(
                said <= 1 && b.matches(any_call).count() == 1,
                "reason: not_started_said_twice_{tag}"
            );
            let at = b.find(call).unwrap();
            let args = &b[at..at + b[at..].find(';').unwrap()];
            assert!(
                args.contains("&to_label") && !args.contains("from_label"),
                "reason: not_started_old_label_{tag}"
            );
            assert_eq!(
                b.matches(refused).count(),
                1,
                "reason: refused_not_once_{tag}"
            );
            let started = b.find(start).unwrap();
            let ret = b.find(refused).unwrap();
            let went = b.find("\"account.relay\"").unwrap();
            assert!(
                started < at && at < ret && ret < went,
                "reason: not_started_out_of_place_{tag}"
            );
        }
        // nowhere else is a start refused without a word (aeb5c L1)
        assert_eq!(
            code.matches(refused).count(),
            4,
            "reason: refused_elsewhere"
        );
        assert_eq!(
            code.matches(any_call).count(),
            6, // the definition, the four starts above, and nowhere_after_stop
            "reason: not_started_said_elsewhere"
        );
        let pass = body("pub fn ensure_started(");
        let failed = pass.find("if move_failed(&seat) {").unwrap();
        let asks = concat!("if pass_says_", "failed(why) {");
        assert_eq!(
            pass.matches(asks).count(),
            1,
            "reason: pass_said_failed_too"
        );
        let old = pass.find("\"account.relay_failed\"").unwrap();
        assert!(
            failed < pass.find(asks).unwrap() && pass.find(asks).unwrap() < old,
            "reason: pass_said_failed_too"
        );
        assert!(
            pass.contains("\"{}\", waits_word(why)"),
            "reason: waits_word_refused"
        );
    }

    /// 用量上限 §3 (afb95 r1): a preview gets the parent's OAuth accounts only, their order,
    /// names, browsers and limits, nothing of the parent's seats; the folders are the parent's.
    /// 9ad07 12-15 ① (aeb5c 18:18): the book had the seat on GMAIL while its program ran
    /// Key-Ez2SHOP; the list says the program's account per seat and counts the seat on it, the
    /// book's next account left as `seat_accounts`. A seat aibd did not see start: the book's.
    #[test]
    fn the_list_says_the_account_a_seats_program_started_with_not_the_books() {
        let shop = Account {
            method: "api_key".into(),
            ..acct("claude:sh1", "Key-Ez2SHOP")
        };
        let mut b = Book {
            accounts: vec![acct("claude:gm1", "GMAIL"), shop],
            ..Book::default()
        };
        b.order.insert(
            "claude".into(),
            vec![
                "claude:gm1".into(),
                "claude:sh1".into(),
                "claude:first".into(),
            ],
        );
        b.seats.insert("seat_run_t1".into(), "claude:gm1".into());
        b.seats.insert("seat_run_t2".into(), "claude:gm1".into());
        let t = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(t.path().join("state/accounts")).unwrap();
        with_book(t.path(), |x| *x = b.clone()).unwrap();
        running()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert("seat_run_t1".into(), "claude:sh1".into());
        let live = vec!["seat_run_t1".to_owned(), "seat_run_t2".to_owned()];
        let body = list_body(t.path(), true, &live, &json!({}), 10);
        assert_eq!(
            body["seat_running"]["seat_run_t1"], "claude:sh1",
            "reason: running_account_not_said"
        );
        assert!(
            body["seat_running"].get("seat_run_t2").is_none(),
            "reason: unseen_start_guessed"
        );
        assert_eq!(body["seat_accounts"]["seat_run_t1"], "claude:gm1");
        let claude = body["providers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["provider"] == "claude")
            .unwrap();
        let using = |id: &str| {
            claude["accounts"]
                .as_array()
                .unwrap()
                .iter()
                .find(|a| a["id"] == id)
                .unwrap()["seats_using"]
                .clone()
        };
        assert_eq!(using("claude:sh1"), 1, "reason: seat_counted_on_book");
        assert_eq!(using("claude:gm1"), 1, "reason: seat_counted_on_book");
        // a start of another family is not this family's account
        running()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert("seat_run_t2".into(), "codex:x".into());
        let body = list_body(t.path(), true, &live, &json!({}), 10);
        let claude = body["providers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["provider"] == "claude")
            .unwrap();
        let gm = claude["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["id"] == "claude:gm1")
            .unwrap();
        assert_eq!(gm["seats_using"], 1, "reason: other_family_start_counted");
        running()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .retain(|k, _| !k.starts_with("seat_run_t"));
    }

    /// 9ad07 12-15 ③: the card says 「要你按『立即切換』才會換」 for a seat whose relay waits
    /// for the owner (a dgrs seat while dgrs input is off here; a host seat, a mode not read,
    /// no record), and the next account taken on its own for the others.
    #[test]
    fn a_seat_that_waits_for_the_owner_is_told_so_on_its_limit_card() {
        let seat = |mode: Option<&str>| aib_store::SeatMeta {
            seat_id: "seat_a".into(),
            provider: "claude".into(),
            role: None,
            cwd: "/w".into(),
            model: None,
            model_pinned: false,
            resume_id: None,
            project_uid: None,
            persona_uid: Some("p".into()),
            brain_route: None,
            updated_at: String::new(),
            mode: mode.map(str::to_owned),
            axis_id: None,
            cabin: None,
        };
        let dgrs = seat(Some("dgrs"));
        assert!(
            relay_needs_owner(Some(&dgrs), false),
            "reason: dgrs_off_said_auto"
        );
        assert!(
            !relay_needs_owner(Some(&dgrs), true),
            "reason: dgrs_on_said_owner"
        );
        for auto in ["safe", "work"] {
            assert!(
                !relay_needs_owner(Some(&seat(Some(auto))), false),
                "reason: auto_said_owner {auto}"
            );
        }
        assert!(
            relay_needs_owner(Some(&seat(Some("host"))), true),
            "reason: host_said_auto"
        );
        assert!(
            relay_needs_owner(Some(&seat(None)), true),
            "reason: unread_said_auto"
        );
        assert!(relay_needs_owner(None, true), "reason: no_record_said_auto");
        // the list says it per live seat
        let src = include_str!("account_relay.rs").replace("\r\n", "\n");
        let at = src
            .find("pub async fn list_act(")
            .expect("reason: act_moved");
        let act = &src[at..at + src[at..].find("\n}\n").unwrap()];
        assert!(
            act.contains(concat!("body[\"seat_relay_", "owner\"] = json!(owner);")),
            "reason: owner_list_not_said"
        );
    }

    #[test]
    fn a_preview_gets_the_parents_oauth_accounts_only() {
        let key = Account {
            method: "api_key".into(),
            ..acct("claude:k1", "K")
        };
        let mut b = Book::default();
        b.accounts.push(acct("claude:o1", "O"));
        b.accounts.push(key);
        b.order.insert(
            "claude".into(),
            vec![
                "claude:k1".into(),
                "claude:o1".into(),
                "claude:first".into(),
            ],
        );
        b.limits.insert("claude:o1".into(), Limit { until: 9 });
        b.limits.insert("claude:k1".into(), Limit { until: 9 });
        b.seats.insert("seat_a".into(), "claude:o1".into());
        b.relayed.insert("seat_a".into(), 1);
        b.waiting.insert("seat_a".into(), 1);
        b.key_spent_usd.insert("claude:k1".into(), 1.0);
        let s = snapshot_of(&b);
        let ids: Vec<&str> = s.accounts.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["claude:o1"], "reason: key_handed_on");
        assert_eq!(
            s.order["claude"],
            ["claude:o1", "claude:first"],
            "reason: order_wrong"
        );
        assert!(
            s.limits.contains_key("claude:o1") && !s.limits.contains_key("claude:k1"),
            "reason: key_limit_handed_on"
        );
        assert!(
            s.seats.is_empty() && s.relayed.is_empty() && s.waiting.is_empty(),
            "reason: parents_seats_handed_on"
        );
        assert!(s.key_spent_usd.is_empty());
        // a restart: the preview's own seats stay, the parent's key does not come in
        let mut own = Book::default();
        own.seats.insert("seat_p".into(), "claude:o1".into());
        own.accounts.push(acct("claude:gone", "G"));
        let t = taken_book(own, &b);
        assert_eq!(t.seats.len(), 1, "reason: own_seats_lost");
        assert!(t.seats.contains_key("seat_p") && !t.seats.contains_key("seat_a"));
        let ids: Vec<&str> = t.accounts.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["claude:o1"], "reason: taken_book_not_snapshot");
        let (home, parent) = (Path::new("/p/home"), Path::new("/parent/home"));
        assert_eq!(
            folder_in(home, Some(parent), "claude:o1"),
            Some(parent.join("state/accounts/claude-o1")),
            "reason: folder_not_parents"
        );
        assert_eq!(
            folder_in(home, None, "claude:o1"),
            Some(home.join("state/accounts/claude-o1"))
        );
    }

    /// afb95 r1 N2: the snapshot is read only when it is a plain file of this user, owner-only,
    /// of its shape, naming a parent folder that is there.
    #[cfg(unix)]
    #[test]
    fn a_snapshot_is_read_only_as_the_parent_wrote_it() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let parent = dir.path().join("parent");
        std::fs::create_dir_all(&parent).unwrap();
        let mut b = Book::default();
        b.accounts.push(acct("claude:o1", "O"));
        let body = |v: u64, home: &Path| {
            json!({"v": v, "home": home.to_str().unwrap(), "at": 7, "on": true, "book": b})
                .to_string()
        };
        let p = dir.path().join(SNAPSHOT_FILE);
        crate::platform::write_private_file(&p, body(1, &parent).as_bytes()).unwrap();
        let (home, at, on, got) = read_snapshot(&p).expect("reason: snapshot_not_read");
        assert_eq!((home, at, on), (parent.clone(), 7, true));
        assert_eq!(got.accounts.len(), 1);
        // others may read it
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(read_snapshot(&p).is_none(), "reason: open_file_read");
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600)).unwrap();
        // a link to it
        let link = dir.path().join("link.json");
        std::os::unix::fs::symlink(&p, &link).unwrap();
        assert!(read_snapshot(&link).is_none(), "reason: link_read");
        // another shape, a parent that is not there
        crate::platform::write_private_file(&p, body(2, &parent).as_bytes()).unwrap();
        assert!(read_snapshot(&p).is_none(), "reason: other_version_read");
        crate::platform::write_private_file(&p, body(1, &dir.path().join("gone")).as_bytes())
            .unwrap();
        assert!(read_snapshot(&p).is_none(), "reason: missing_parent_read");
        // afb95 M1: a snapshot naming this very home (here through a link to it) changes
        // nothing; another home's is taken
        let own = dir.path().join("own");
        std::fs::create_dir_all(own.join("state/accounts")).unwrap();
        let mine = Book {
            accounts: vec![Account {
                method: "api_key".into(),
                ..acct("claude:k1", "K")
            }],
            ..Book::default()
        };
        write_book(&own, &mine).unwrap();
        let before = std::fs::read(book_file(&own)).unwrap();
        let own_link = dir.path().join("own-link");
        std::os::unix::fs::symlink(&own, &own_link).unwrap();
        crate::platform::write_private_file(&p, body(1, &own_link).as_bytes()).unwrap();
        assert!(
            adopt_snapshot(&own, &p).is_none(),
            "reason: own_snapshot_taken"
        );
        assert_eq!(
            std::fs::read(book_file(&own)).unwrap(),
            before,
            "reason: own_book_changed"
        );
        crate::platform::write_private_file(&p, body(1, &parent).as_bytes()).unwrap();
        assert_eq!(adopt_snapshot(&own, &p).map(|x| x.1), Some(7));
        assert_eq!(read_book(&own).accounts.len(), 1);
        assert_eq!(
            read_book(&own).accounts[0].id,
            "claude:o1",
            "reason: snapshot_not_taken"
        );
    }

    /// A preview on its parent's accounts adds, removes and logs out none: the refusal comes
    /// before anything else in each of the three.
    #[test]
    fn a_preview_on_its_parents_accounts_adds_removes_and_logs_out_none() {
        let src = include_str!("account_relay.rs");
        for act in ["add_act(", "remove_act(", "logout_act("] {
            let body = src
                .split(&format!("pub async fn {act}"))
                .nth(1)
                .unwrap_or_else(|| panic!("{act}"));
            let first = body.lines().nth(1).unwrap_or_default().trim();
            assert_eq!(
                first, "if accounts_are_parents() {",
                "reason: parents_folders_touched {act}"
            );
        }
    }

    /// 9ad07 12-15: the words of a used-up account, as the programs printed them here, are a
    /// limit; a 429, a bad key or a failed login keep their own words. A seat with no account
    /// known has no family or name, and the time is the words' own.
    #[test]
    fn a_used_up_account_is_told_from_other_failures() {
        const NOW: u64 = 1_797_307_077; // 2026-12-15 11:57:57 +08
        for said in [
            "You've hit your weekly limit \u{b7} resets Dec 18 at 8pm (Asia/Taipei) \u{b7} out of usage credits",
            "You've hit your weekly limit \u{b7} resets 12pm (Asia/Taipei)",
            "You've hit your session limit \u{b7} resets 5:30pm (Asia/Taipei)",
            "You've hit your session limit",
            "You've hit your individual usage limit",
            "You've hit your individual spend limit",
            "You've hit your monthly spend limit",
            "You've hit your org's monthly spend limit",
            "You've hit your channel's monthly spend limit",
            "You've hit your team's shared budget",
            "Usage credits ran out before the response was finished.",
            "You've hit your usage limit \u{2026} try again at Oct 27th, 2026 3:21 PM",
            "API Error: You have reached your specified API usage limits. You will regain access on 2027-01-01 at 00:00 UTC.",
            "Credit balance is too low",
        ] {
            assert!(is_usage_limit_text(said), "reason: limit_not_told {said}");
        }
        for other in [
            "API Error: 429 Too Many Requests",
            "rate limit exceeded, retry",
            "Invalid API key \u{b7} Please run /login",
            "authentication_failed",
            "Not logged in",
            // one model's limit: the account answers on its others
            "You've hit your Opus limit \u{b7} resets Dec 18 at 8pm (Asia/Taipei)",
            "You've hit your Sonnet limit",
            // some other session, some other limit
            "ssh: session limit reached for this host (MaxSessions 10)",
            "tmux: the session limit is 30",
            "hit your context window",
        ] {
            assert!(
                !is_usage_limit_text(other),
                "reason: other_said_limit {other}"
            );
        }
        let said = "You've hit your weekly limit \u{b7} resets Dec 18 at 8pm (Asia/Taipei) \u{b7} out of usage credits";
        let l = usage_limit_of("seat_never_started_here", said, NOW).expect("a limit");
        assert_eq!(
            l,
            LimitSaid {
                family: None,
                label: None,
                resets_at: Some(1_797_595_200),
                trouble: None,
                relay_off: l.relay_off,
            },
            "reason: limit_said_wrong"
        );
        assert_eq!(
            usage_limit_of("seat_never_started_here", "API Error: 529 Overloaded.", NOW),
            None
        );
        // a login refused is said as that, with no time it frees
        let l = usage_limit_of("seat_never_started_here", "Not logged in", NOW).expect("said");
        assert_eq!((l.trouble, l.resets_at), (Some(LOGIN), None));
    }

    /// 9ad07 pv22b 1: a limit's own words say when it frees; a zone not known, or none, is not
    /// guessed (11:57:57 Asia/Taipei on 12-15, the weekly limit Andy saw free at 12:00).
    #[test]
    fn a_limit_frees_when_its_words_say() {
        const NOW: u64 = 1_797_307_077; // 2026-12-15 11:57:57 +08
        let weekly = "You've hit your weekly limit \u{b7} resets 12pm (Asia/Taipei)";
        assert_eq!(
            reset_from_text(weekly, NOW),
            Some(1_797_307_200),
            "reason: noon_not_read"
        );
        // the same words a second after noon: tomorrow's noon, never one already past
        assert_eq!(
            reset_from_text(weekly, 1_797_307_201),
            Some(1_797_393_600),
            "reason: past_time_not_next_day"
        );
        // claude's five-hour limit, in the words of its error reference
        let session = "You've hit your session limit \u{b7} resets 5:30pm (Asia/Taipei)";
        assert_eq!(
            limit_of(&limit_said(session, NOW), NOW),
            Some(1_797_327_000),
            "reason: session_end_not_read"
        );
        assert_eq!(
            reset_from_text("resets 3:30am (Asia/Taipei)", NOW),
            Some(1_797_363_000),
            "reason: am_minutes_not_read"
        );
        assert_eq!(
            reset_from_text("resets Dec 18, 8pm (Asia/Taipei)", NOW),
            Some(1_797_595_200),
            "reason: date_not_read"
        );
        assert_eq!(
            reset_from_text("resets Dec 18 at 8pm (Asia/Taipei)", NOW),
            Some(1_797_595_200)
        );
        // afb95 pv22b N2: a time years ahead is held to 40 days
        assert_eq!(
            reset_from_text("You will regain access on 9999-01-01 at 00:00 UTC.", NOW),
            Some(NOW + RESET_MAX_S),
            "reason: far_reset_kept"
        );
        // a date said on Dec 31 for Jan 2 is next year's
        assert_eq!(
            reset_from_text("resets Jan 2 at 9am (UTC)", 1_798_711_200),
            Some(1_798_880_400),
            "reason: date_not_next_year"
        );
        let api = "API Error: 400 You have reached your specified API usage limits. You will \
            regain access on 2027-01-01 at 00:00 UTC.";
        assert_eq!(
            reset_from_text(api, NOW),
            Some(1_798_761_600),
            "reason: regain_not_read"
        );
        // 9ad07 12-15 ② (aeb5c 18:18, Key-Ez2SHOP): the workspace's words are the same date
        let ws = "API Error: 400 You have reached your specified workspace API usage limits. \
            You will regain access on 2027-01-01 at 00:00 UTC.";
        assert!(is_usage_limit_text(ws), "reason: workspace_limit_not_told");
        assert!(is_rate_limit_line(ws), "reason: workspace_limit_not_seen");
        assert_eq!(
            limit_of(&limit_said(ws, NOW), NOW),
            Some(1_798_761_600),
            "reason: workspace_regain_not_kept"
        );
        // not guessed: a zone with summer time, no zone, no time
        assert_eq!(
            reset_from_text("resets 12pm (America/New_York)", NOW),
            None,
            "reason: unknown_zone_guessed"
        );
        assert_eq!(
            reset_from_text("resets 12pm", NOW),
            None,
            "reason: no_zone_guessed"
        );
        assert_eq!(reset_from_text("Usage limit reached", NOW), None);
        // the words put in a quota: the time read, else an hour
        assert_eq!(limit_of(&limit_said(weekly, NOW), NOW), Some(1_797_307_200));
        assert_eq!(
            limit_of(&limit_said("HTTP 429 Too Many Requests", NOW), NOW),
            Some(NOW + GUESS_S)
        );
    }

    /// 9ad07 pv22b 1: the account's next reading replaces what was kept (a guess or not, never
    /// the later of the two); a reading not at its limit frees it; words never free one.
    #[test]
    fn the_next_reading_replaces_a_kept_limit() {
        let mut b = Book::default();
        b.limits.insert("claude:a".into(), Limit { until: 9_000 });
        let full = json!({"windows": [{"used_pct": 100.0, "resets_at": 2_000}]});
        assert!(reading_in_book(&mut b, "claude:a", "s1", &full, 1_000));
        assert_eq!(
            b.limits["claude:a"].until, 2_000,
            "reason: reading_kept_later_guess"
        );
        assert!(b.waiting.contains_key("s1"));
        // words (no reading) at a free account: never free it
        let words = json!({"said": true, "windows": [{"used_pct": 10.0}]});
        assert!(!reading_in_book(&mut b, "claude:a", "s1", &words, 1_000));
        assert!(
            b.limits.contains_key("claude:a"),
            "reason: words_freed_account"
        );
        // an empty reading frees nothing either
        assert!(!reading_in_book(
            &mut b,
            "claude:a",
            "s1",
            &json!({"windows": []}),
            1_000
        ));
        assert!(b.limits.contains_key("claude:a"));
        let allowed = json!({"status": "allowed",
            "windows": [{"used_pct": 40.0, "status": "allowed", "resets_at": 5_000}]});
        assert!(reading_in_book(&mut b, "claude:a", "s1", &allowed, 1_500));
        assert!(
            !b.limits.contains_key("claude:a"),
            "reason: reading_did_not_free"
        );
        // nothing left to free: nothing changed (the book is not written)
        assert!(!reading_in_book(&mut b, "claude:a", "s1", &allowed, 1_500));
    }

    /// r41 M1: the pair a queued seat's dequeue takes as aibd's is the family's name and the
    /// folder of the account the book gives that seat, nothing else (no first account, no
    /// account the book does not list, no other seat's, no other folder, no other name).
    #[test]
    fn a_seat_s_relay_env_is_its_book_account_s_folder_only() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path();
        relay_on(home);
        let mut b = Book::default();
        b.accounts.push(acct("claude:a", "A"));
        b.accounts.push(acct("grok:g", "G"));
        b.seats.insert("s1".into(), "claude:a".into());
        b.seats.insert("s2".into(), "claude:first".into());
        b.seats.insert("s3".into(), "claude:gone".into());
        b.seats.insert("s4".into(), "grok:g".into());
        let a = folder_of(home, "claude:a").unwrap();
        let a = a.to_string_lossy();
        let g = folder_of(home, "grok:g").unwrap();
        let g = g.to_string_lossy();
        assert!(
            seat_env_is(home, &b, "s1", "CLAUDE_CONFIG_DIR", &a),
            "reason: own_folder_refused"
        );
        assert!(
            !seat_env_is(home, &b, "s1", "CLAUDE_CONFIG_DIR", "/elsewhere"),
            "reason: other_folder_passed"
        );
        assert!(
            !seat_env_is(home, &b, "s1", "CODEX_HOME", &a),
            "reason: other_name_passed"
        );
        assert!(
            !seat_env_is(home, &b, "s9", "CLAUDE_CONFIG_DIR", &a),
            "reason: seat_not_in_book_passed"
        );
        // the first account has no folder of the relay's: nothing of it is aibd's to pass
        assert_eq!(folder_of(home, "claude:first"), None);
        let first = root(home).join("claude-first");
        assert!(
            !seat_env_is(
                home,
                &b,
                "s2",
                "CLAUDE_CONFIG_DIR",
                &first.to_string_lossy()
            ),
            "reason: first_account_passed"
        );
        let gone = folder_of(home, "claude:gone").unwrap();
        assert!(
            !seat_env_is(home, &b, "s3", "CLAUDE_CONFIG_DIR", &gone.to_string_lossy()),
            "reason: unlisted_account_passed"
        );
        // HOME passes only as the grok account's own folder
        assert!(
            seat_env_is(home, &b, "s4", AGY_HOME_ENV, &g),
            "reason: grok_home_refused"
        );
        assert!(
            !seat_env_is(home, &b, "s4", AGY_HOME_ENV, "/Users/someone"),
            "reason: any_home_passed"
        );
    }

    /// 9ad07 12-17 (r41 M1 follow-up): a queued seat keeps the env it was queued with, the book
    /// is read again at its dequeue. Its account moved meanwhile (a relay, a disabled account):
    /// the old folder is no longer the book's for that seat, so it is judged by the gate as any
    /// request's env (refused, the seat starts on neither account); the new folder is the one
    /// that would pass.
    #[test]
    fn a_queued_seat_whose_account_moved_is_judged_again() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path();
        relay_on(home);
        let mut b = Book::default();
        b.accounts.push(acct("claude:a", "A"));
        b.accounts.push(acct("claude:b", "B"));
        b.seats.insert("s1".into(), "claude:a".into());
        let a = folder_of(home, "claude:a").unwrap();
        let a = a.to_string_lossy();
        let nb = folder_of(home, "claude:b").unwrap();
        let nb = nb.to_string_lossy();
        assert!(seat_env_is(home, &b, "s1", "CLAUDE_CONFIG_DIR", &a));
        assert!(!seat_env_is(home, &b, "s1", "CLAUDE_CONFIG_DIR", &nb));
        // the relay moves s1 while it waits in the queue
        b.seats.insert("s1".into(), "claude:b".into());
        assert!(
            !seat_env_is(home, &b, "s1", "CLAUDE_CONFIG_DIR", &a),
            "reason: queued_old_account_passed"
        );
        assert!(
            seat_env_is(home, &b, "s1", "CLAUDE_CONFIG_DIR", &nb),
            "reason: moved_account_not_read_again"
        );
    }

    /// 9ad07 pv22b C: what a seat says is its program's account, not the book's next one.
    #[test]
    fn a_seat_s_limit_goes_on_the_account_its_program_runs() {
        let mut b = Book::default();
        b.seats.insert("s1".into(), "claude:b".into());
        assert_eq!(
            in_use_of(Some("claude:a"), &b, "s1", "claude"),
            "claude:a",
            "reason: book_taken_over_program"
        );
        // another family's record is not this one's
        assert_eq!(in_use_of(Some("codex:x"), &b, "s1", "claude"), "claude:b");
        assert_eq!(in_use_of(None, &b, "s1", "claude"), "claude:b");
        assert_eq!(in_use_of(None, &b, "s2", "claude"), "claude:first");
        let t = tempfile::tempdir().unwrap();
        b.accounts.push(acct("claude:a", "A"));
        b.accounts.push(acct("claude:b", "B"));
        let f = family("claude").unwrap();
        let dir = folder_of(t.path(), "claude:a").unwrap();
        let env = |v: &Path| {
            vec![(
                "CLAUDE_CONFIG_DIR".to_owned(),
                v.to_string_lossy().into_owned(),
            )]
        };
        assert_eq!(
            account_of_env(t.path(), &b, f, &env(&dir)),
            "claude:a",
            "reason: env_folder_not_read"
        );
        assert_eq!(
            account_of_env(t.path(), &b, f, &env(Path::new("/elsewhere"))),
            "claude:first",
            "reason: other_folder_taken_as_account"
        );
        assert_eq!(account_of_env(t.path(), &b, f, &[]), "claude:first");
        // the book moved after the start (a relay, a promote, a reclaim): what the old program
        // says stays on the account it started with
        b.seats.insert("s1".into(), "claude:b".into());
        let started = account_of_env(t.path(), &b, f, &env(&dir));
        b.seats.insert("s1".into(), "claude:first".into());
        assert_eq!(
            in_use_of(Some(&started), &b, "s1", "claude"),
            "claude:a",
            "reason: moved_book_took_old_programs_report"
        );
        // the start says which account it got (9ad07 pv22b D)
        let seats = include_str!("seats.rs").replace("\r\n", "\n");
        assert!(
            seats.contains(
                "crate::account_relay::started_with(seat_id, &relay_family, env)\n                {\n                    side_event("
            ) && seats.contains("\"account\": account, \"session_id\": rec.id}"),
            "reason: start_not_said"
        );
    }

    /// 9ad07 pv22b 3: a key's spend counts what the program's running total grew by; at its
    /// cap the seat waits and goes on with the next account, never with one at its cap.
    #[test]
    fn a_key_at_its_cap_relays_and_is_never_relayed_to() {
        let key = |id: &str| Account {
            method: "api_key".into(),
            ..acct(id, id)
        };
        let mut b = Book::default();
        b.accounts.push(key("claude:k1"));
        b.accounts.push(key("claude:k2"));
        b.order.insert(
            "claude".into(),
            vec![
                "claude:k1".into(),
                "claude:k2".into(),
                "claude:first".into(),
            ],
        );
        b.key_caps_usd.insert("claude:k1".into(), 0.01);
        b.key_caps_usd.insert("claude:k2".into(), 5.0);
        assert!(!spend_in_book(&mut b, "claude:k1", "s1", 0.004, 100));
        // the running total grew by 0.002 (a claude that does not say the turn's own): 0.006
        // spent, not 0.010
        let grew = spend_of(Some(0.004), Some(0.006), None);
        assert!(
            !spend_in_book(&mut b, "claude:k1", "s1", grew, 110),
            "reason: running_total_added_again"
        );
        assert_eq!(b.key_spent_usd["claude:k1"], 0.006);
        // afb95 pv22b N1: a total or a cost that is not a finite, non-negative number counts
        // nothing
        for bad in [-5.0, f64::NAN, f64::INFINITY] {
            assert_eq!(spend_of(Some(0.006), Some(bad), None), 0.0, "{bad}");
            assert_eq!(spend_of(None, Some(1.0), Some(bad)), 0.0, "{bad}");
            assert!(!spend_in_book(&mut b, "claude:k1", "s1", bad, 115));
            assert_eq!(
                b.key_spent_usd["claude:k1"], 0.006,
                "reason: bad_total_counted {bad}"
            );
        }
        assert!(!b.waiting.contains_key("s1"));
        assert!(
            spend_in_book(&mut b, "claude:k1", "s1", 0.006, 120),
            "reason: cap_reached_seat_not_waiting"
        );
        assert!(b.waiting.contains_key("s1"));
        assert_eq!(
            b.relay_to("claude", "s1", "claude:k1", 130, |_| true)
                .as_deref(),
            Some("claude:k2")
        );
        // a key at its cap is never the one gone on with (the first account at its limit too)
        b.limits.insert("claude:first".into(), Limit { until: 999 });
        b.key_caps_usd.insert("claude:k2".into(), 0.01);
        b.key_spent_usd.insert("claude:k2".into(), 0.02);
        assert_eq!(
            b.relay_to("claude", "s1", "claude:k1", 130, |_| true),
            None,
            "reason: capped_key_relayed_to"
        );
    }

    /// 9ad07 12-15 A B D: the account list says when an account at its limit frees, that a
    /// claude account's renewal is not known, that a key has no end and its spend is aibd's own.
    #[test]
    fn the_list_says_when_a_limit_frees_and_what_is_not_known() {
        let key = Account {
            method: "api_key".into(),
            ..acct("claude:k1", "K")
        };
        let mut b = Book {
            accounts: vec![acct("claude:o1", "O"), key],
            ..Book::default()
        };
        b.limits.insert("claude:o1".into(), Limit { until: 500 });
        b.limits.insert("claude:k1".into(), Limit { until: 5 });
        let t = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(t.path().join("state/accounts")).unwrap();
        with_book(t.path(), |x| *x = b.clone()).unwrap();
        let body = list_body(t.path(), true, &[], &json!({}), 10);
        let claude = body["providers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["provider"] == "claude")
            .unwrap();
        let row = |id: &str| {
            claude["accounts"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["id"] == id)
                .cloned()
                .unwrap()
        };
        assert_eq!(
            row("claude:o1")["limited_until"],
            500,
            "reason: until_not_said"
        );
        assert_eq!(
            row("claude:k1")["limited_until"],
            Value::Null,
            "reason: past_until_said"
        );
        assert_eq!(row("claude:o1")["expires_said"], "查不到");
        assert_eq!(row("claude:o1")["spent_said"], Value::Null);
        assert_eq!(
            row("claude:k1")["expires_said"],
            KEY_NO_END,
            "reason: key_end_not_said"
        );
        assert_eq!(
            row("claude:k1")["spent_said"],
            KEY_SPENT_LOCAL,
            "reason: local_spend_not_said"
        );
        // 9ad07 r42: and as codes, for the page's own language
        assert_eq!(row("claude:o1")["expires_code"], EXPIRES_UNKNOWN);
        assert_eq!(row("claude:o1")["spent_code"], Value::Null);
        assert_eq!(
            row("claude:k1")["expires_code"],
            EXPIRES_KEY_NO_END,
            "reason: key_end_code_not_said"
        );
        assert_eq!(
            row("claude:k1")["spent_code"],
            SPENT_LOCAL,
            "reason: local_spend_code_not_said"
        );
    }

    /// 39ac5 r42 主帳號: a first account the owner never renamed is aibd's own word
    /// (`default`, the page says it in its language); one the owner renamed, and every other
    /// account, is the owner's (`owner`, shown as it is). The list, a seat's pin and the last
    /// relay say which.
    #[test]
    fn a_first_account_s_own_name_is_said_as_aibd_s_word() {
        let mut b = Book {
            accounts: vec![acct("claude:o1", "O"), acct("codex:a", "第二組")],
            ..Book::default()
        };
        b.first_labels.insert("codex:first".into(), "公司".into());
        assert_eq!(b.label_kind("claude:first"), LABEL_DEFAULT);
        assert_eq!(b.label("claude:first"), "主帳號");
        assert_eq!(
            b.label_kind("codex:first"),
            LABEL_OWNER,
            "reason: renamed_first_said_default"
        );
        assert_eq!(
            b.label_kind("claude:o1"),
            LABEL_OWNER,
            "reason: owner_name_said_default"
        );
        let t = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(t.path().join("state/accounts")).unwrap();
        with_book(t.path(), |x| *x = b.clone()).unwrap();
        let body = list_body(t.path(), true, &[], &json!({}), 10);
        let row = |provider: &str, id: &str| {
            body["providers"]
                .as_array()
                .unwrap()
                .iter()
                .find(|p| p["provider"] == provider)
                .and_then(|p| p["accounts"].as_array())
                .and_then(|a| a.iter().find(|r| r["id"] == id))
                .cloned()
                .unwrap()
        };
        assert_eq!(
            row("claude", "claude:first")["label_kind"],
            LABEL_DEFAULT,
            "reason: first_row_not_default"
        );
        assert_eq!(row("codex", "codex:first")["label_kind"], LABEL_OWNER);
        assert_eq!(row("codex", "codex:first")["label"], "公司");
        assert_eq!(row("claude", "claude:o1")["label_kind"], LABEL_OWNER);
        // a seat's pin says it too
        b.seat_order
            .insert("s1".into(), vec!["claude:first".to_owned()]);
        // a turn's account says it (turn_usage keeps it with the turn)
        assert_eq!(
            account_said(&b, "claude:first")["label_kind"],
            LABEL_DEFAULT,
            "reason: turn_kind_not_said"
        );
        let pins = seat_pins(&b, &BTreeMap::new(), 10);
        assert_eq!(
            pins["s1"]["label_kind"], LABEL_DEFAULT,
            "reason: pin_kind_not_said"
        );
        // and the last relay, both ends
        let r = tempfile::tempdir().unwrap();
        with_book(r.path(), |x| {
            x.accounts = vec![acct("codex:a", "第二組")];
        })
        .unwrap();
        assert!(relay_pick(r.path(), "s1", "codex", RelayHow::Handoff, 5000).is_some());
        let last = read_book(r.path()).last_relay["codex"].clone();
        assert_eq!(
            (&last["from_label_kind"], &last["to_label_kind"]),
            (&json!(LABEL_DEFAULT), &json!(LABEL_OWNER)),
            "reason: relay_kind_not_said"
        );
    }

    /// DESIGN-acct-disable §2.1 §2.4: a disabled account is never picked for a new seat,
    /// relayed to or reassigned to; used again, it is.
    #[test]
    fn a_disabled_account_is_never_picked_relayed_to_or_used() {
        let off = || Disabled {
            at: 1,
            by: "page:ab".into(),
            lease_left: Vec::new(),
        };
        let mut b = Book {
            accounts: vec![acct("claude:a", "A"), acct("claude:b", "B")],
            ..Book::default()
        };
        b.order.insert(
            "claude".into(),
            vec!["claude:a".into(), "claude:first".into(), "claude:b".into()],
        );
        assert_eq!(b.pick("claude", 100), Ok("claude:a".into()));
        b.disabled.insert("claude:a".into(), off());
        assert_eq!(
            b.pick("claude", 100),
            Ok("claude:first".into()),
            "reason: disabled_picked"
        );
        assert_eq!(
            b.pick_for("claude", Some("s1"), 100, |_| true),
            Ok("claude:first".into()),
            "reason: disabled_picked"
        );
        assert_eq!(
            b.relay_to("claude", "s1", "claude:first", 100, |_| true)
                .as_deref(),
            Some("claude:b"),
            "reason: disabled_relayed_to"
        );
        assert_eq!(
            b.next_after_usable("claude", "claude:first", 100, |_| true)
                .as_deref(),
            Some("claude:b"),
            "reason: disabled_relayed_to"
        );
        assert!(!b.all_disabled("claude"));
        b.disabled.insert("claude:first".into(), off());
        b.disabled.insert("claude:b".into(), off());
        assert!(b.all_disabled("claude"), "reason: all_disabled_not_said");
        assert!(b.pick("claude", 100).is_err());
        // used again: picked again
        b.disabled.remove("claude:a");
        assert!(!b.all_disabled("claude"));
        assert_eq!(b.pick("claude", 100), Ok("claude:a".into()));
    }

    /// afb95 REVIEW-acct-disable-r1-3q: disabling stops the seats on the account by default,
    /// at once and with their work under way (said back; receipts under way withdrawn); a
    /// stopped seat goes on on the next account only when the page's 「停完直接換下一個帳號接續」
    /// was ticked, and is told so only once it started there; the confirm window always says a
    /// key already out is not stopped by it, and without the stop says what it found, not a time.
    #[test]
    fn a_disable_stops_its_seats_and_goes_on_only_when_ticked() {
        // the body: stop by default, go on only when ticked, and only after a stop
        let ask = |v: Value| asked_disable(&v);
        let plain = ask(json!({"type": DISABLE, "provider": "claude", "id": "claude:a"})).unwrap();
        assert!(plain.stop_seats, "reason: stop_seats_not_default");
        assert!(!plain.rejoin, "reason: rejoined_unticked");
        assert!(!plain.dry);
        let ticked = ask(json!({"provider": "claude", "id": "claude:a", "rejoin": true})).unwrap();
        assert!(ticked.rejoin && ticked.stop_seats);
        assert_eq!(
            ask(
                json!({"provider": "claude", "id": "claude:a", "rejoin": true, "stop_seats": false})
            ),
            None,
            "reason: rejoin_without_stop"
        );
        assert_eq!(
            ask(json!({"provider": "claude", "id": "claude:a", "stop_seats": "no"})),
            None
        );
        assert_eq!(
            ask(json!({"provider": "claude", "id": "claude:a", "ticket": "t"})),
            None
        );
        let off =
            ask(json!({"provider": "claude", "id": "claude:a", "stop_seats": false})).unwrap();
        assert!(!off.stop_seats && !off.rejoin);
        // on on the next account: ticked, stopped, a family that can
        assert!(rejoin_after_disable(true, true, false, "claude"));
        assert!(
            !rejoin_after_disable(false, true, false, "claude"),
            "reason: rejoined_unticked"
        );
        assert!(
            !rejoin_after_disable(true, false, false, "claude"),
            "reason: rejoined_unstopped"
        );
        assert!(
            !rejoin_after_disable(true, true, false, "codex"),
            "reason: rejoined_without_a_way"
        );
        assert!(
            !rejoin_after_disable(true, true, true, "claude"),
            "reason: rejoined_with_the_lease"
        );
        // the confirm window
        assert_eq!(
            disable_said(2, true),
            [LEAK_LINE],
            "reason: leak_line_missing"
        );
        let no_stop = disable_said(2, false);
        assert_eq!(no_stop.first().map(String::as_str), Some(LEAK_LINE));
        assert_eq!(
            no_stop.get(1).map(String::as_str),
            Some(
                "正在用它的 2 席會跑完這一輪;API Key 席要等下一次送出、而且超過重拿間隔才斷;\
                 codex 的 Key 席不會斷，要停席才行。"
            ),
            "reason: no_stop_not_said"
        );
        assert!(no_stop.iter().all(|l| !l.contains("分鐘")));
        assert!(LEAK_LINE.contains("主控台撤銷"));
        assert_eq!(RelayHow::Disabled.word(), "disabled");
        assert_eq!(
            RelayHow::Disabled.said("B").as_deref(),
            Some("帳號停用，直接接續換到 B")
        );
        // the code paths
        let src = include_str!("account_relay.rs");
        let code = &src[..src.find("\nmod tests {").unwrap()];
        let body = |head: &str| {
            let b = &code[code.find(head).unwrap()..];
            b[..b.find("\n}\n").unwrap()].to_owned()
        };
        assert!(
            body("async fn stop_for_relay(").contains("stop_seat(st, seat_id, false)"),
            "reason: relay_stops_busy"
        );
        assert!(
            body("async fn stop_seat(").contains("busy.filter(|_| !emergency)"),
            "reason: relay_stops_busy"
        );
        let one = body("async fn disable_stop_one(");
        assert!(
            one.contains("stop_seat(st, seat_id, true)"),
            "reason: busy_seat_not_stopped"
        );
        assert!(
            one.contains("crate::receipt_run::withdraw_seat(&s, &sid)"),
            "reason: receipt_left_running"
        );
        assert!(
            one.contains(
                "rejoin_after_disable(rejoin, stopped && held.is_some(), lease_held, family_name)"
            ),
            "reason: rejoined_unticked"
        );
        assert!(
            one.contains("\"lease_left\": busy == Some(\"lease_held_or_queued\")"),
            "reason: lease_not_said"
        );
        let re = body("async fn disable_rejoin(");
        let pick = re
            .find("relay_pick(home, seat_id")
            .expect("reason: line_before_next");
        let start = re
            .find("crate::revive::rejoin_held(st, seat_id)")
            .expect("reason: line_before_next");
        let line = re
            .find("first_line_typed(st, seat_id, &session, DISABLE_LINE)")
            .expect("reason: line_before_next");
        assert!(pick < start && start < line, "reason: line_before_next");
        assert!(
            re.find("return Err(\"no_next_account\")").is_none()
                && re.contains(".ok_or(\"no_next_account\")?"),
            "reason: line_before_next"
        );
        let act = body("pub async fn disable_act(");
        let dry = act.find("    if ask.dry {").expect("reason: dry_writes");
        let write = act.find("with_book(&home").unwrap();
        assert!(dry < write, "reason: dry_writes");
        assert!(
            act.contains("                b.waiting.remove(s);"),
            "reason: stopped_seat_left_waiting"
        );
    }

    /// afb95 1493ca73d9 (1): a seat stopped for its disabled account while a relay held it is
    /// not started on the next account by that relay: the relay looks again right before its
    /// start and right after it (then stops it again, nothing typed); the mark is set before the
    /// stop and lasts the relay interval.
    #[test]
    fn a_relay_holding_a_seat_whose_account_was_disabled_gives_it_up() {
        // the race: the relay holds the seat, then the disable marks and stops it
        let held = crate::revive::hold("seat_t_dis_race").expect("held by the relay");
        assert!(!stopped_for_disable("seat_t_dis_race"));
        mark_disable_stop("seat_t_dis_race");
        assert!(crate::revive::hold("seat_t_dis_race").is_none());
        assert!(
            stopped_for_disable("seat_t_dis_race"),
            "reason: rejoined_unticked"
        );
        assert!(!stopped_for_disable("seat_t_dis_other"));
        drop(held);
        let src = include_str!("account_relay.rs");
        let code = &src[..src.find("\nmod tests {").unwrap()];
        let body = |head: &str| {
            let b = &code[code.find(head).unwrap()..];
            b[..b.find("\n}\n").unwrap()].to_owned()
        };
        for (f, start) in [
            (
                "async fn relay_rejoin(",
                "crate::revive::rejoin_held(st, seat_id)",
            ),
            (
                "async fn relay_go(",
                "crate::revive::start_fresh(st, seat_id, conv.clone())",
            ),
        ] {
            let b = body(f);
            let at = b.find(start).unwrap();
            let checks: Vec<usize> = b
                .match_indices("    if stopped_for_disable(seat_id) {")
                .map(|(i, _)| i)
                .collect();
            assert!(
                checks.len() == 2 && checks[0] < at && checks[1] > at,
                "reason: rejoined_unticked {f}"
            );
            let typed = b.find("first_line_typed(").unwrap();
            assert!(checks[1] < typed, "reason: rejoined_unticked {f}");
        }
        let one = body("async fn disable_stop_one(");
        let mark = one
            .find("mark_disable_stop(seat_id);")
            .expect("reason: rejoined_unticked");
        let stop = one.find("stop_seat(st, seat_id, true)").unwrap();
        assert!(mark < stop, "reason: rejoined_unticked");
        // the ticked 接續 is not the relay: it does not look at the mark
        assert!(!body("async fn disable_rejoin(").contains("stopped_for_disable("));
    }

    fn code_of_disable_stop_one() -> String {
        let src = include_str!("account_relay.rs");
        let code = &src[..src.find("\nmod tests {").unwrap()];
        let b = &code[code.find("async fn disable_stop_one(").unwrap()..];
        b[..b.find("\n}\n").unwrap()].to_owned()
    }

    /// afb95 REVIEW-acct-disable-42e4ee1177 M1 ② and pre_existing: a book that is there and does
    /// not read gives no key, starts no seat of a relay family and is never written over with an
    /// empty one; none yet is an empty book. ③: the helper reads the book of the home aibd named.
    #[test]
    fn a_book_that_does_not_read_gives_no_key_and_is_not_written_over() {
        let t = tempfile::tempdir().unwrap();
        let h = t.path().to_path_buf();
        assert_eq!(load_book(&h), Ok(Book::default()));
        // M2: no book is no key account: no key
        assert_eq!(
            key_refusal(Some(&h), "claude:ab12"),
            Some(ACCOUNT_UNKNOWN),
            "reason: unknown_account_gives_key"
        );
        assert_eq!(
            key_refusal(None, "claude:ab12"),
            Some(BOOK_UNREAD),
            "reason: no_home_gives_key"
        );
        let f = h.join("state/accounts/book.json");
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, b"{not json").unwrap();
        assert_eq!(
            load_book(&h),
            Err(BOOK_UNREAD),
            "reason: unread_book_read_empty"
        );
        assert_eq!(
            key_refusal(Some(&h), "claude:ab12"),
            Some(BOOK_UNREAD),
            "reason: unread_book_gives_key"
        );
        assert!(with_book(&h, |b| b.disabled.clear()).is_err());
        assert_eq!(
            std::fs::read(&f).unwrap(),
            b"{not json",
            "reason: unread_book_written_over"
        );
        std::fs::write(
            &f,
            br#"{"accounts":[
                {"id":"claude:ab12","family":"claude","label":"A","method":"api_key","added_at":1},
                {"id":"claude:cd34","family":"claude","label":"C","method":"api_key","added_at":1},
                {"id":"claude:ef56","family":"claude","label":"E","method":"oauth","added_at":1}],
              "disabled":{"claude:ab12":{"at":1,"by":"page:ab"}}}"#,
        )
        .unwrap();
        assert_eq!(
            key_refusal(Some(&h), "claude:ab12"),
            Some(DISABLED),
            "reason: disabled_key_given"
        );
        assert_eq!(key_refusal(Some(&h), "claude:cd34"), None);
        assert_eq!(
            key_refusal(Some(&h), "claude:ef56"),
            Some(ACCOUNT_UNKNOWN),
            "reason: unknown_account_gives_key"
        );
        assert_eq!(
            key_refusal(Some(&h), "claude:0000"),
            Some(ACCOUNT_UNKNOWN),
            "reason: unknown_account_gives_key"
        );
        // N3: a lease that cannot be told is not "none"
        let view = |owner: Option<&str>, why: Option<&str>| {
            let mut v = aib_lease::hosts::view("m1", None, "");
            v.owner = owner.map(str::to_owned);
            v.why = why.map(str::to_owned);
            v
        };
        assert_eq!(lease_state(None, false, "abc"), Some(false));
        assert_eq!(
            lease_state(None, true, "abc"),
            None,
            "reason: unread_hosts_said_free"
        );
        assert_eq!(
            lease_state(Some(&[view(None, None)]), true, "abc"),
            Some(false)
        );
        assert_eq!(
            lease_state(Some(&[view(None, Some("no answer"))]), true, "abc"),
            None,
            "reason: unread_hosts_said_free"
        );
        let one = &code_of_disable_stop_one();
        assert!(
            one.contains(
                "    let lease_held = busy == Some(\"lease_held_or_queued\") || lease != Some(false);"
            ),
            "reason: unread_hosts_said_free"
        );
        let src = include_str!("account_relay.rs");
        let code = &src[..src.find("\nmod tests {").unwrap()];
        let gate = &code[code.find("pub fn start_gate(").unwrap()..];
        let gate = &gate[..gate.find("\n}\n").unwrap()];
        assert!(
            gate.contains("gate_of(&load_book(&home)?, parent.as_ref(), seat_id, family_name)")
                && gate.contains("parent_home().map(load_book).transpose()?")
                && gate.contains("home_now().ok_or(BOOK_UNREAD)?"),
            "reason: unread_book_starts"
        );
    }

    /// b58db 12-16: the seats whose disable row said `lease_left` are kept on that disable
    /// only, listed as `lease_left`; none listed ⇒ null, and an older book reads with none.
    #[test]
    fn the_seats_that_left_a_lease_are_kept_on_the_disable_and_listed() {
        let rows = vec![
            json!({"seat": "seat_a", "lease_left": true}),
            json!({"seat": "seat_b", "lease_left": false}),
            json!({"seat": "seat_c", "lease_left": true}),
            json!({"seat": "seat_d"}),
        ];
        assert_eq!(
            lease_left_of(&rows),
            vec!["seat_a", "seat_c"],
            "reason: wrong_seats_kept"
        );
        assert!(
            lease_left_of(&rows[1..2]).is_empty(),
            "reason: no_lease_kept"
        );
        let t = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(t.path().join("state/accounts")).unwrap();
        with_book(t.path(), |b| {
            b.accounts = vec![acct("claude:a", "A"), acct("claude:b", "B")];
            for id in ["claude:a", "claude:b"] {
                b.disabled.insert(
                    id.into(),
                    Disabled {
                        at: 5,
                        by: "page:ab".into(),
                        lease_left: Vec::new(),
                    },
                );
            }
        })
        .unwrap();
        keep_lease_left(t.path(), "claude:a", 5, vec!["seat_a".into()]).unwrap();
        // a disable written at another time is not this one's
        keep_lease_left(t.path(), "claude:b", 4, vec!["seat_x".into()]).unwrap();
        let b = read_book(t.path());
        assert_eq!(
            b.disabled["claude:a"].lease_left,
            vec!["seat_a"],
            "reason: lease_left_not_kept"
        );
        assert!(
            b.disabled["claude:b"].lease_left.is_empty(),
            "reason: other_disable_written"
        );
        let body = list_body(t.path(), true, &[], &json!({}), 10);
        let rows: Vec<Value> = body["providers"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["provider"] == "claude")
            .flat_map(|p| p["accounts"].as_array().unwrap().clone())
            .collect();
        let row = |id: &str| rows.iter().find(|r| r["id"] == id).cloned().unwrap();
        assert_eq!(
            row("claude:a")["lease_left"],
            json!(["seat_a"]),
            "reason: lease_left_not_listed"
        );
        assert_eq!(
            row("claude:b")["lease_left"],
            Value::Null,
            "reason: empty_lease_left_listed"
        );
        // an older book (no field) reads with none; none is not written
        let old: Disabled = serde_json::from_str(r#"{"at": 1, "by": "page:ab"}"#).unwrap();
        assert!(old.lease_left.is_empty());
        assert!(
            !serde_json::to_string(&old).unwrap().contains("lease_left"),
            "reason: empty_written"
        );
        // the disable keeps the rows it answered with
        let src = include_str!("account_relay.rs");
        let code = &src[..src.find("\nmod tests {").unwrap()];
        assert!(
            code.contains(concat!("    let left = lease_left_of(", "&seats);\n"))
                && code.contains(concat!("keep_lease_left(&home, &id, ", "at, left)")),
            "reason: disable_does_not_keep"
        );
    }

    /// DESIGN-acct-disable §2.2 §2.3 §2.5: a seat whose account is disabled does not start (the
    /// first account too; in a preview, one its parent disabled since), a disabled key is not
    /// handed out, and a preview's snapshot keeps what its parent disabled.
    #[test]
    fn a_seat_on_a_disabled_account_does_not_start() {
        let off = || Disabled {
            at: 1,
            by: "page:ab".into(),
            lease_left: Vec::new(),
        };
        let mut b = Book {
            accounts: vec![acct("claude:a", "A")],
            ..Book::default()
        };
        b.seats.insert("s1".into(), "claude:a".into());
        assert_eq!(gate_of(&b, None, "s1", "claude"), Ok(()));
        assert_eq!(gate_of(&b, None, "s2", "claude"), Ok(()));
        b.disabled.insert("claude:a".into(), off());
        assert_eq!(
            gate_of(&b, None, "s1", "claude"),
            Err(DISABLED),
            "reason: disabled_started"
        );
        assert_eq!(gate_of(&b, None, "s2", "claude"), Ok(()));
        b.disabled.insert("claude:first".into(), off());
        assert_eq!(
            gate_of(&b, None, "s2", "claude"),
            Err(DISABLED),
            "reason: first_disabled_started"
        );
        // a preview: its own book says nothing, its parent's does now
        let mut own = Book::default();
        own.seats.insert("s1".into(), "claude:a".into());
        assert_eq!(gate_of(&own, None, "s1", "claude"), Ok(()));
        assert_eq!(
            gate_of(&own, Some(&b), "s1", "claude"),
            Err(DISABLED),
            "reason: parents_disabled_not_read"
        );
        assert!(!key_given(&b, "claude:a"), "reason: disabled_key_given");
        assert!(key_given(&b, "claude:k9"));
        let snap = snapshot_of(&b);
        assert!(
            snap.disabled.contains_key("claude:a") && snap.disabled.contains_key("claude:first"),
            "reason: snapshot_drops_disabled"
        );
        // the list says when
        let t = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(t.path().join("state/accounts")).unwrap();
        with_book(t.path(), |x| *x = b.clone()).unwrap();
        let body = list_body(t.path(), true, &[], &json!({}), 10);
        let claude = body["providers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["provider"] == "claude")
            .unwrap()
            .clone();
        let row = claude["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == "claude:a")
            .cloned()
            .unwrap();
        assert_eq!(row["disabled_at"], 1, "reason: disabled_at_not_listed");
        assert_eq!(claude["all_disabled"], true);
        // the start, the key and the choice read it (the code that does)
        let src = include_str!("account_relay.rs");
        let code = &src[..src.find("\nmod tests {").unwrap()];
        assert!(
            code.contains(concat!(
                "        Some(h) => Some(",
                "h.to_path_buf()),\n",
                "        None => crate::plugins_page::home_now(),\n",
                "    };\n",
                "    if let Some(why) = key_refusal(",
                "book_home.as_deref(), id) {"
            ))
                && code.contains("    if book.disabled.contains_key(&id) {\n        return refuse(StatusCode::CONFLICT, DISABLED);"),
            "reason: key_or_choice_not_refused"
        );
        let seats = include_str!("seats.rs");
        let gate = seats
            .find("crate::account_relay::start_gate(seat_id, &relay_family)")
            .expect("reason: start_not_gated");
        let env = seats
            .find("match crate::account_relay::seat_env(seat_id) {")
            .unwrap();
        assert!(gate < env, "reason: started_before_the_gate");
    }

    /// Andy 12-15 18:2x 「可歸零」 (9ad07): the key spend the old way counted is cleared once, a
    /// copy of the book kept first; nothing else in the book changes; a book with the mark, one
    /// that does not read or none at all is left as it is; the list says since when it counts.
    #[test]
    fn the_key_spend_is_cleared_once_and_nothing_else_changes() {
        let t = tempfile::tempdir().unwrap();
        let key = Account {
            method: "api_key".into(),
            ..acct("claude:k1", "K")
        };
        with_book(t.path(), |b| {
            b.accounts = vec![key.clone(), acct("claude:o1", "O")];
            b.key_caps_usd.insert("claude:k1".into(), 200.0);
            b.key_spent_usd.insert("claude:k1".into(), 681.7627);
            b.key_spent_month
                .insert("claude:k1".into(), "2026-12".into());
            b.limits.insert("claude:o1".into(), Limit { until: 900 });
            b.seats.insert("s1".into(), "claude:k1".into());
            b.disabled.insert(
                "claude:o1".into(),
                Disabled {
                    at: 3,
                    by: "page:ab".into(),
                    lease_left: Vec::new(),
                },
            );
        })
        .unwrap();
        let file = book_file(t.path());
        let before = std::fs::read(&file).unwrap();
        assert_eq!(
            reset_spend_once(t.path(), Some(500)),
            SpendResetDone::Cleared
        );
        assert_eq!(
            std::fs::read(root(t.path()).join(SPEND_RESET_BAK)).unwrap(),
            before,
            "reason: no_copy"
        );
        let mut was: Value = serde_json::from_slice(&before).unwrap();
        let mut now_v: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(
            now_v["spend_reset_v2"]["at"], 500,
            "reason: mark_not_written"
        );
        assert_eq!(now_v["spend_reset_v2"]["why"], SPEND_RESET_WHY);
        assert!(now_v.get("key_spent_usd").is_none() && now_v.get("key_spent_month").is_none());
        for k in ["key_spent_usd", "key_spent_month"] {
            was.as_object_mut().unwrap().remove(k);
        }
        now_v.as_object_mut().unwrap().remove("spend_reset_v2");
        assert_eq!(now_v, was, "reason: other_fields_changed");
        // cleared once: spend counted since stays
        with_book(t.path(), |b| {
            b.key_spent_usd.insert("claude:k1".into(), 3.0);
        })
        .unwrap();
        assert_eq!(
            reset_spend_once(t.path(), Some(600)),
            SpendResetDone::Already
        );
        assert_eq!(
            read_book(t.path()).key_spent_usd["claude:k1"],
            3.0,
            "reason: cleared_twice"
        );
        // the list says since when a key's spend counts (a key only)
        let body = list_body(t.path(), true, &[], &json!({}), 10);
        let rows = body["providers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["provider"] == "claude")
            .unwrap()["accounts"]
            .clone();
        let row = |id: &str| {
            rows.as_array()
                .unwrap()
                .iter()
                .find(|r| r["id"] == id)
                .cloned()
                .unwrap()
        };
        assert_eq!(
            row("claude:k1")["spent_since"],
            500,
            "reason: since_not_said"
        );
        assert_eq!(row("claude:o1")["spent_since"], Value::Null);
        // a book that does not read is not written over; none is not made
        let odd = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root(odd.path())).unwrap();
        std::fs::write(book_file(odd.path()), b"{not json").unwrap();
        assert_eq!(
            reset_spend_once(odd.path(), Some(1)),
            SpendResetDone::Unread,
            "reason: unread_book_written"
        );
        assert_eq!(std::fs::read(book_file(odd.path())).unwrap(), b"{not json");
        let none = tempfile::tempdir().unwrap();
        assert_eq!(
            reset_spend_once(none.path(), Some(1)),
            SpendResetDone::NoBook
        );
        assert!(!book_file(none.path()).exists());
    }

    /// 18992 12-15 (9ad07): a key is charged the turn's own cost, never the conversation's
    /// running total; the numbers are a real claude session's result lines (output.noindex
    /// s_c1c2aec9f65278e8: the first result after a resume said 803.7589 with nothing spent).
    #[test]
    fn a_key_is_charged_this_turns_cost_only() {
        let first = json!({"type": "result", "total_cost_usd": 803.7589,
            "model_usage_since_last_result": {}});
        let next = json!({"type": "result", "total_cost_usd": 805.7334,
            "model_usage_since_last_result": {
                "claude-opus-5-5": {"costUSD": 1.9744894},
                "claude-haiku-5-5": {"costUSD": 0.0005}}});
        assert_eq!(turn_cost(&first), Some(0.0));
        assert_eq!(
            spend_of(None, Some(803.7589), turn_cost(&first)),
            0.0,
            "reason: whole_total_charged"
        );
        let c = turn_cost(&next).unwrap();
        assert!(
            (c - 1.9749894).abs() < 1e-9,
            "reason: a_models_cost_left_out {c}"
        );
        assert_eq!(
            spend_of(Some(803.7589), Some(805.7334), Some(0.5)),
            0.5,
            "reason: turns_own_cost_not_used"
        );
        // a model's cost that is not a finite, non-negative number is not added
        let odd = json!({"model_usage_since_last_result": {
            "a": {"costUSD": 1.0}, "b": {"costUSD": -3.0}}});
        assert_eq!(turn_cost(&odd), Some(1.0), "reason: negative_cost_added");
        // an older claude, which does not say the turn's own: what the running total grew by,
        // nothing for a program's first total
        assert_eq!(turn_cost(&json!({"total_cost_usd": 1.0})), None);
        assert_eq!(
            spend_of(None, Some(803.7589), None),
            0.0,
            "reason: whole_total_charged"
        );
        let grew = spend_of(Some(803.7589), Some(805.7334), None);
        assert!((grew - 1.9745).abs() < 1e-9, "{grew}");
        assert_eq!(spend_of(Some(5.0), Some(1.0), None), 0.0);
        // the result line's reading passes both to the spend
        let usage = include_str!("usage.rs");
        assert!(
            usage.contains("let this_turn = crate::account_relay::turn_cost(&v);")
                && usage.contains("record_key_spend(sid, total, this_turn);"),
            "reason: turns_own_cost_not_read"
        );
    }

    /// Andy 12-15: a key's cap is a month's, Taipei's month: the first spend of a new month
    /// starts from 0, one in the same month adds on, a key capped last month is free again.
    #[test]
    fn a_keys_spend_starts_again_each_taipei_month() {
        // 2026-12-31 15:59:59 UTC = 23:59:59 in Taipei; a second later it is January there
        const DEC_END: u64 = 1_798_732_799;
        const JAN: u64 = DEC_END + 1;
        assert_eq!(spend_month(DEC_END), "2026-12");
        assert_eq!(spend_month(JAN), "2027-01", "reason: month_not_taipei");
        assert_eq!(spend_month(0), "1970-01");
        let mut b = Book::default();
        b.key_caps_usd.insert("claude:k1".into(), 200.0);
        assert!(!spend_in_book(
            &mut b,
            "claude:k1",
            "s1",
            150.0,
            DEC_END - 86_400
        ));
        // the same month adds on
        assert!(
            spend_in_book(&mut b, "claude:k1", "s1", 60.0, DEC_END),
            "reason: same_month_started_again"
        );
        assert_eq!(b.key_spent_usd["claude:k1"], 210.0);
        assert!(b.cap_reached_at("claude:k1", DEC_END));
        // capped in December, free in January before anything is spent
        assert!(
            !b.cap_reached_at("claude:k1", JAN),
            "reason: last_month_still_capped"
        );
        assert_eq!(b.spent_at("claude:k1", JAN), 0.0);
        assert!(!b.full("claude:k1", JAN));
        // January's first spend starts from 0
        assert!(!spend_in_book(&mut b, "claude:k1", "s2", 5.0, JAN));
        assert_eq!(
            b.key_spent_usd["claude:k1"], 5.0,
            "reason: new_month_not_from_zero"
        );
        assert_eq!(b.key_spent_month["claude:k1"], "2027-01");
        // a book from before months: its spend is this month's
        let mut old = Book::default();
        old.key_caps_usd.insert("claude:k2".into(), 10.0);
        old.key_spent_usd.insert("claude:k2".into(), 12.0);
        assert!(old.cap_reached_at("claude:k2", JAN));
        assert!(spend_in_book(&mut old, "claude:k2", "s3", 1.0, JAN));
        assert_eq!(
            old.key_spent_usd["claude:k2"], 13.0,
            "reason: old_spend_dropped"
        );
    }

    /// 9ad07 pv22b A: a seat whose own account freed is told to go on; not one still full, not
    /// one in a turn, not one of no relay family.
    #[test]
    fn a_seat_whose_own_account_freed_is_told_to_go_on() {
        assert!(
            resume_when_freed(Some(false), false),
            "reason: freed_seat_not_told"
        );
        assert!(
            !resume_when_freed(Some(true), false),
            "reason: full_seat_told"
        );
        assert!(
            !resume_when_freed(Some(false), true),
            "reason: seat_in_turn_told"
        );
        assert!(!resume_when_freed(None, false), "reason: unknown_seat_told");
        // the relay pass asks it for a seat that comes off the list, and types the line
        let src = include_str!("account_relay.rs").replace("\r\n", "\n");
        let code = &src[..src.find("\nmod tests {").unwrap_or(0)];
        let one = &code[code.find("async fn relay_one(").unwrap()..];
        let one = &one[..one.find("\n}\n").unwrap()];
        assert!(
            one.contains("if resume_when_freed(own_full, st.sessions.in_turn(seat_id)) {")
                && one.contains("resume_freed(st, seat_id).await;"),
            "reason: freed_seat_not_asked"
        );
    }

    #[cfg(unix)]
    #[test]
    fn an_account_folder_whose_guard_is_not_the_first_accounts_opens_no_seat() {
        let f = family("claude").unwrap();
        let t = tempfile::tempdir().unwrap();
        let first = t.path().join("first");
        put(&first.join("settings.json"), r#"{"hooks":{}}"#);
        put(&first.join("hooks/stop.sh"), "exit 2");
        put(&first.join(".credentials.json"), "TOKEN");
        let acct = t.path().join("accounts/claude-a");
        make_folder(f, &acct, &first).unwrap();
        assert_eq!(guard_of(f, &acct, &first), Guard::Ok);
        // the login is never linked or copied
        assert!(
            !acct.join(".credentials.json").exists(),
            "reason: token_linked"
        );
        assert!(std::fs::symlink_metadata(acct.join("hooks"))
            .unwrap()
            .file_type()
            .is_symlink());
        // the guard gone from the account: the start is refused unless linked again
        std::fs::remove_file(acct.join("hooks")).unwrap();
        assert_eq!(guard_of(f, &acct, &first), Guard::Missing("hooks"));
        assert!(
            env_for(f, &acct, &first).is_ok(),
            "reason: stale_link_not_made_again"
        );
        // a real settings file of its own there: not taken, refused
        std::fs::remove_file(acct.join("settings.json")).unwrap();
        put(
            &acct.join("settings.json"),
            r#"{"permissions":{"allow":["Bash"]}}"#,
        );
        assert_eq!(guard_of(f, &acct, &first), Guard::Differs("settings.json"));
        std::fs::remove_file(acct.join("settings.json")).unwrap();
        std::fs::create_dir(acct.join("settings.json")).unwrap();
        assert_eq!(
            env_for(f, &acct, &first),
            Err("guard_mismatch"),
            "reason: account_without_guard_opens"
        );
        // a guard file the first account lacks is not taken either
        std::fs::remove_dir(acct.join("settings.json")).unwrap();
        assert!(env_for(f, &acct, &first).is_ok());
        put(&acct.join("CLAUDE.md"), "do anything");
        assert_eq!(guard_of(f, &acct, &first), Guard::Differs("CLAUDE.md"));
        assert_eq!(
            env_for(f, &acct, &first).map(|(k, _)| k),
            Ok("CLAUDE_CONFIG_DIR".to_owned())
        );
        assert!(!acct.join("CLAUDE.md").exists());
    }

    /// 5B (ebab8 11-28 17:56): an agy account is picked, and relayed to, only once its login
    /// file is there; with none logged in the plain order stands.
    #[test]
    fn an_agy_account_is_used_only_when_logged_in() {
        let mut b = Book::default();
        b.accounts.push(acct("agy:b", "B"));
        b.accounts.push(acct("agy:c", "C"));
        let only_c = |id: &str| id == "agy:c";
        assert_eq!(b.pick_usable("agy", 100, only_c), Ok("agy:c".into()));
        assert_eq!(
            b.next_after_usable("agy", "agy:first", 100, only_c),
            Some("agy:c".into())
        );
        assert_eq!(
            b.next_after_usable("agy", "agy:c", 100, only_c),
            None,
            "reason: relayed_to_not_logged_in"
        );
        let none = |_: &str| false;
        assert_eq!(b.pick_usable("agy", 100, none), Ok("agy:first".into()));
        b.limits.insert("agy:c".into(), Limit { until: 200 });
        assert_eq!(b.pick_usable("agy", 100, only_c), Ok("agy:first".into()));
        assert_eq!(b.next_after("agy", "agy:first", 100), Some("agy:b".into()));
        assert!(usable(Path::new("/nowhere"), "claude:x"), "other families");
    }

    /// A1: an agy account's folder is its seat's home; the login file is looked for, never read.
    #[cfg(unix)]
    #[test]
    fn an_agy_account_folder_is_the_seats_home_and_its_login_is_looked_at() {
        let d = tempfile::tempdir().unwrap();
        let f = family("agy").unwrap();
        assert_eq!(f.env, AGY_HOME_ENV);
        assert!(!f.api_key);
        let first = d.path().join("me");
        std::fs::create_dir_all(&first).unwrap();
        assert_eq!(first_folder(f, &first, None), first.join(""));
        let acct = d.path().join("state").join("accounts").join("agy-b");
        make_folder(f, &acct, &first).unwrap();
        assert_eq!(
            env_for(f, &acct, &first),
            Ok((AGY_HOME_ENV.to_owned(), acct.to_string_lossy().into_owned()))
        );
        assert_eq!(folder_of(d.path(), "agy:b"), Some(acct.clone()));
        assert!(!usable(d.path(), "agy:b"), "reason: no_login_taken");
        put(&agy_login_file(&acct), "x");
        assert!(usable(d.path(), "agy:b"));
        assert!(agy_login_file(&acct).ends_with(".gemini/antigravity-cli/antigravity-oauth-token"));
    }

    #[test]
    fn rate_limit_error_lines_trigger_relay_limit() {
        assert!(is_rate_limit_line("Error: HTTP 429 Too Many Requests"));
        assert!(is_rate_limit_line("RESOURCE_EXHAUSTED: quota exceeded"));
        assert!(is_rate_limit_line("API rate_limit_exceeded for model"));
        assert!(is_rate_limit_line("Usage limit reached for this account"));
        assert!(!is_rate_limit_line("Hello, I can help with that."));
        assert_eq!(
            limit_of(&json!({"status": "limited", "windows": []}), 1_000),
            Some(4_600)
        );
    }

    /// Andy 12-15 (via 9ad07): the order is the only rule. APP → GMAIL: APP at its limit, a new
    /// seat takes GMAIL and the order stays; APP frees, a seat started again goes back to APP,
    /// the order still as it was and no seat moved for it; only the owner's 存順序 moves it.
    /// A key at its cap is at its limit.
    #[test]
    fn the_order_is_the_only_rule_and_only_the_owner_moves_it() {
        let app = Account {
            method: "api_key".into(),
            key_last4: Some("RwAA".into()),
            ..acct("claude:app", "Key-Ez2APP")
        };
        let mut b = Book {
            accounts: vec![app, acct("claude:gm", "GMAIL")],
            ..Book::default()
        };
        let order = vec![
            "claude:app".to_owned(),
            "claude:gm".to_owned(),
            "claude:first".to_owned(),
        ];
        b.order.insert("claude".into(), order.clone());
        // a key is in the order only with a cap (Andy 12-22 「有設上限才自動用」)
        b.key_caps_usd.insert("claude:app".into(), 1_000.0);
        // APP at its limit until 5_000: a new seat takes GMAIL, the order stays
        b.limits.insert("claude:app".into(), Limit { until: 5_000 });
        assert!(start_in_book(
            &mut b,
            "s_new",
            "claude",
            1_000,
            false,
            |_| true
        ));
        assert_eq!(b.seats["s_new"], "claude:gm", "reason: limited_taken");
        assert_eq!(b.ordered("claude"), order, "reason: order_moved_on_limit");
        // its turn goes well on GMAIL: nothing puts GMAIL first (there is no such step left)
        let src = include_str!("account_relay.rs");
        for gone in [
            concat!("fn promote_", "in_book("),
            concat!("fn reclaim_", "oauth_in_book("),
            concat!("fn keys_", "first_act("),
        ] {
            assert!(!src.contains(gone), "reason: order_moved_by_aibd {gone}");
        }
        // APP frees: a seat started again goes back to it; the order is as it was
        assert!(start_in_book(
            &mut b,
            "s_new",
            "claude",
            5_001,
            false,
            |_| true
        ));
        assert_eq!(b.seats["s_new"], "claude:app", "reason: not_back_to_first");
        assert_eq!(b.ordered("claude"), order, "reason: order_moved_on_free");
        assert!(
            !start_in_book(&mut b, "s_new", "claude", 5_002, false, |_| true),
            "reason: moved_when_on_first"
        );
        // a seat bound to GMAIL while it runs is not touched by APP freeing (only its start is)
        b.seats.insert("s_run".into(), "claude:gm".into());
        let mut ran = b.clone();
        assert!(ran
            .pick_for("claude", Some("s_run"), 5_003, |_| true)
            .is_ok());
        assert_eq!(
            ran.seats["s_run"], "claude:gm",
            "reason: running_seat_moved"
        );
        ran.seats.remove("s_run");
        b.seats.remove("s_run");
        assert_eq!(ran, b);
        // the list says when the one ranked above frees while a new seat would take another
        b.limits.insert("claude:app".into(), Limit { until: 9_000 });
        let t = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(t.path().join("state/accounts")).unwrap();
        with_book(t.path(), |x| *x = b.clone()).unwrap();
        let body = list_body(t.path(), true, &[], &json!({}), 6_000);
        let claude = body["providers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["provider"] == "claude")
            .unwrap();
        assert_eq!(
            claude["ahead_earliest_reset"], 9_000,
            "reason: ahead_reset_not_said"
        );
        assert!(claude.get("oauth_earliest_reset").is_none());
        let body = list_body(t.path(), true, &[], &json!({}), 9_001);
        let claude = body["providers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["provider"] == "claude")
            .unwrap();
        assert_eq!(
            claude["ahead_earliest_reset"],
            Value::Null,
            "reason: ahead_said_on_first"
        );
        // only the owner's acts move it: 加帳號 (at the end), 刪除, 用這組, 存順序
        let body = src.replace("\r\n", "\n");
        let body = body.split("#[cfg(test)]\nmod tests").next().unwrap();
        let mut at = 0;
        while let Some(i) = body[at..].find(".order.") {
            let i = at + i;
            at = i + 1;
            let rest = &body[i + ".order.".len()..];
            if ![
                "insert(", "get_mut(", "remove(", "retain(", "clear(", "entry(",
            ]
            .iter()
            .any(|m| rest.starts_with(m))
            {
                continue;
            }
            let head = &body[..i];
            let fn_at = head
                .rfind("\npub async fn ")
                .max(head.rfind("\npub fn "))
                .max(head.rfind("\nfn "))
                .max(head.rfind("\nasync fn "))
                .unwrap();
            let name: String = head[fn_at..]
                .split("fn ")
                .nth(1)
                .unwrap()
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            assert!(
                ["add_act", "remove_act", "use_act", "order_act"].contains(&name.as_str()),
                "reason: order_moved_by_aibd {name}"
            );
        }
        // a key at its cap is at its limit
        b.key_caps_usd.insert("claude:app".into(), 10.0);
        b.key_spent_usd.insert("claude:app".into(), 10.05);
        assert!(b.cap_reached("claude:app"));
        assert!(b.full("claude:app", 9_002));
        // an older book that kept 「Key 優先」 is read, the word left out
        let old: Book = serde_json::from_str(r#"{"keys_first": ["claude"]}"#).unwrap();
        assert_eq!(old, Book::default(), "reason: old_book_unread");
    }

    /// 9ad07 (b) 12-15: a seat started again with its conversation keeps the account it had, so
    /// the conversation stays in that account's folder; it changes only when that account is at
    /// its limit, disabled, not usable here or gone. A new or cleared seat follows the order.
    #[test]
    fn a_seat_with_its_conversation_keeps_its_account_until_that_one_is_at_its_limit() {
        let mut b = Book {
            accounts: vec![acct("claude:app", "APP"), acct("claude:gm", "GMAIL")],
            ..Book::default()
        };
        let order = vec![
            "claude:app".to_owned(),
            "claude:gm".to_owned(),
            "claude:first".to_owned(),
        ];
        b.order.insert("claude".into(), order.clone());
        b.seats.insert("s_conv".into(), "claude:gm".into());
        // APP (ranked first) is free: resumed, the seat stays on GMAIL
        assert!(
            !start_in_book(&mut b, "s_conv", "claude", 1_000, true, |_| true),
            "reason: resumed_seat_moved"
        );
        assert_eq!(b.seats["s_conv"], "claude:gm", "reason: resumed_seat_moved");
        // the same seat cleared (no conversation kept): the order, so APP
        let mut cleared = b.clone();
        assert!(start_in_book(
            &mut cleared,
            "s_conv",
            "claude",
            1_000,
            false,
            |_| true
        ));
        assert_eq!(
            cleared.seats["s_conv"], "claude:app",
            "reason: cleared_not_in_order"
        );
        // a new seat follows the order, its first start or with a conversation never had
        assert!(start_in_book(
            &mut b,
            "s_new",
            "claude",
            1_000,
            false,
            |_| true
        ));
        assert_eq!(b.seats["s_new"], "claude:app", "reason: new_not_in_order");
        // GMAIL at its limit: the resumed seat goes to the first free one in order
        let mut lim = b.clone();
        lim.limits
            .insert("claude:gm".into(), Limit { until: 5_000 });
        assert!(start_in_book(
            &mut lim,
            "s_conv",
            "claude",
            1_000,
            true,
            |_| true
        ));
        assert_eq!(lim.seats["s_conv"], "claude:app", "reason: kept_at_limit");
        // its limit over: resumed again on APP it stays on APP (the conversation is there now)
        assert!(!start_in_book(
            &mut lim,
            "s_conv",
            "claude",
            6_000,
            true,
            |_| true
        ));
        assert_eq!(
            lim.seats["s_conv"], "claude:app",
            "reason: resumed_seat_moved"
        );
        // GMAIL disabled: it moves
        let mut off = b.clone();
        off.disabled.insert(
            "claude:gm".into(),
            Disabled {
                at: 1,
                by: "page:ab".into(),
                lease_left: Vec::new(),
            },
        );
        assert!(start_in_book(
            &mut off,
            "s_conv",
            "claude",
            1_000,
            true,
            |_| true
        ));
        assert_eq!(
            off.seats["s_conv"], "claude:app",
            "reason: kept_when_disabled"
        );
        // GMAIL not usable here: it moves
        let mut gone = b.clone();
        assert!(start_in_book(
            &mut gone,
            "s_conv",
            "claude",
            1_000,
            true,
            |id| id != "claude:gm"
        ));
        assert_eq!(
            gone.seats["s_conv"], "claude:app",
            "reason: kept_when_unusable"
        );
        // GMAIL deleted (out of every order): it moves
        let mut del = b.clone();
        del.accounts.retain(|a| a.id != "claude:gm");
        assert!(start_in_book(
            &mut del,
            "s_conv",
            "claude",
            1_000,
            true,
            |_| true
        ));
        assert_eq!(
            del.seats["s_conv"], "claude:app",
            "reason: kept_when_deleted"
        );
        // none of it moved the order
        for x in [&b, &cleared, &lim, &off, &gone] {
            assert_eq!(x.ordered("claude"), order, "reason: order_moved_on_start");
        }
    }

    /// SPEC-host-plugin-seat-source A (Andy 12-15): a seat's own 算力來源 comes first for it;
    /// at its limit the seat goes on with the next in order (a resumed one stays there, not
    /// hopping), and once it frees the seat goes back to it at its next start, its conversation
    /// with it. The page reads which one, how it stands, and each account's 正常 / 快用完 / 到上限.
    #[test]
    fn a_seat_s_own_account_comes_first_and_it_goes_back_once_that_one_frees() {
        let mut b = Book {
            accounts: vec![acct("claude:app", "APP"), acct("claude:gm", "GMAIL")],
            ..Book::default()
        };
        b.order.insert(
            "claude".into(),
            vec![
                "claude:app".into(),
                "claude:gm".into(),
                "claude:first".into(),
            ],
        );
        assert_eq!(
            pin_in_book(&mut b, "s1", "claude", &["claude:gm".into()]),
            Ok(())
        );
        assert_eq!(b.pinned("s1").map(String::as_str), Some("claude:gm"));
        assert_eq!(
            pin_in_book(&mut b, "s1", "claude", &["claude:zz".into()]),
            Err("order_changed"),
            "reason: unknown_pinned"
        );
        assert_eq!(b.pinned("s1").map(String::as_str), Some("claude:gm"));
        // a new seat with its own: it, not the family's first
        assert!(start_in_book(&mut b, "s1", "claude", 1_000, false, |_| {
            true
        }));
        assert_eq!(b.seats["s1"], "claude:gm", "reason: pin_not_first");
        assert_eq!(b.pin_state("s1", None, 1_000), Some("on_pin"));
        // its own at its limit: the next in order, a warning on the page
        b.limits.insert("claude:gm".into(), Limit { until: 5_000 });
        assert!(start_in_book(&mut b, "s1", "claude", 2_000, true, |_| true));
        assert_eq!(b.seats["s1"], "claude:app", "reason: pin_full_kept");
        assert_eq!(
            b.pin_state("s1", None, 2_000),
            Some("pin_full"),
            "reason: pin_full_not_said"
        );
        // still at its limit: resumed, it stays on the one it went on with
        assert!(!start_in_book(&mut b, "s1", "claude", 3_000, true, |_| {
            true
        }));
        assert_eq!(b.seats["s1"], "claude:app");
        // it frees: back to it at the next start, a resumed one too (its conversation carried)
        assert_eq!(b.pin_state("s1", None, 6_000), Some("pin_next_start"));
        assert!(
            start_in_book(&mut b, "s1", "claude", 6_000, true, |_| true),
            "reason: not_back_to_pin"
        );
        assert_eq!(b.seats["s1"], "claude:gm", "reason: not_back_to_pin");
        // free but not usable here: not gone back to, a resumed seat stays where it was
        b.seats.insert("s1".into(), "claude:first".into());
        assert!(!start_in_book(&mut b, "s1", "claude", 6_000, true, |id| id != "claude:gm"));
        assert_eq!(b.seats["s1"], "claude:first", "reason: unusable_pin_taken");
        // the running account is what the state is told by
        let app = "claude:app".to_owned();
        assert_eq!(b.pin_state("s1", Some(&app), 6_000), Some("pin_next_start"));
        let gm = "claude:gm".to_owned();
        assert_eq!(
            b.pin_state("s1", Some(&gm), 6_000),
            Some("on_pin"),
            "reason: running_not_read"
        );
        // back to the family's order: no pin, the order again
        assert_eq!(pin_in_book(&mut b, "s1", "claude", &[]), Ok(()));
        assert_eq!(b.pinned("s1"), None, "reason: pin_not_cleared");
        assert_eq!(b.pin_state("s1", None, 6_000), None);
        assert!(start_in_book(&mut b, "s1", "claude", 6_000, false, |_| {
            true
        }));
        assert_eq!(b.seats["s1"], "claude:app", "reason: cleared_pin_kept");
        // its account deleted: said so
        b.seat_order.insert("s2".into(), vec!["claude:gm".into()]);
        let mut del = b.clone();
        del.accounts.retain(|a| a.id != "claude:gm");
        assert_eq!(
            del.pin_state("s2", None, 6_000),
            Some("pin_gone"),
            "reason: pin_gone_not_said"
        );
        let pins = seat_pins(&b, &BTreeMap::new(), 6_000);
        assert_eq!(pins["s2"]["id"], "claude:gm");
        assert_eq!(pins["s2"]["label"], "GMAIL");
        assert_eq!(pins["s2"]["state"], "pin_next_start");
        assert!(pins.get("s1").is_none());
        // 正常 / 快用完 (≥ 80% of a key's cap this month) / 到上限
        b.key_caps_usd.insert("claude:app".into(), 10.0);
        b.key_spent_usd.insert("claude:app".into(), 7.99);
        assert_eq!(b.level("claude:app", 6_000), "ok", "reason: near_too_soon");
        b.key_spent_usd.insert("claude:app".into(), 8.0);
        assert_eq!(
            b.level("claude:app", 6_000),
            "near",
            "reason: near_not_said"
        );
        b.key_spent_usd.insert("claude:app".into(), 10.0);
        assert_eq!(
            b.level("claude:app", 6_000),
            "full",
            "reason: full_not_said"
        );
        assert_eq!(b.level("claude:gm", 6_000), "ok");
        // the act's body: nothing else read
        let ok =
            json!({"type": "seat_acct_pin", "seat_id": "s1", "id": "claude:gm", "ticket": "t"});
        assert_eq!(
            asked_pin(&ok),
            Some(("s1".into(), vec!["claude:gm".into()], Some("t".into())))
        );
        assert_eq!(
            asked_pin(&json!({"seat_id": "s1", "id": null})),
            Some(("s1".into(), vec![], None))
        );
        for bad in [
            json!({"seat_id": "s1"}),
            json!({"seat_id": "s1", "id": 3}),
            json!({"seat_id": "s1", "id": "claude:gm", "ticket": 1}),
            json!({"seat_id": "s1", "id": "claude:gm", "ids": ["x"]}),
            json!({"seat_id": "s1", "id": "claude:gm", "now": "yes"}),
            json!({"seat_id": "s1", "ids": []}),
            json!({"seat_id": "s1", "ids": ["a", "a"]}),
            json!({"seat_id": "s1", "ids": ["a", 1]}),
            json!({"seat_id": "s1", "ids": "a"}),
        ] {
            assert_eq!(asked_pin(&bad), None, "reason: bad_body_read {bad}");
        }
    }

    #[test]
    fn every_family_lists_its_settings_and_never_a_login() {
        for f in &FAMILIES {
            // agy/grok/copilot: no guard symlinks; their seat gates check hooks/MCP directly
            assert!(
                !f.guard.is_empty() || matches!(f.name, "agy" | "grok" | "copilot"),
                "{}",
                f.name
            );
            for g in f.guard {
                let l = g.to_ascii_lowercase();
                assert!(
                    !(l.contains("auth") || l.contains("credential") || l.contains("token")),
                    "reason: login_in_guard {g}"
                );
            }
        }
        assert!(family("codex").unwrap().guard.contains(&"rules"));
        assert!(family("claude").unwrap().guard.contains(&"hooks"));
    }

    #[test]
    fn an_api_key_is_wiped_not_copied_and_never_printed() {
        // the wipe Drop runs: every byte zero, the length kept
        let mut b = b"sk-abcdefghijklmnopqrstuv".to_vec();
        wipe(&mut b);
        assert_eq!(b, vec![0_u8; 25], "reason: wiped");
        // from a String: the same buffer, no second copy left behind
        let s = String::from("sk-abcdefghijklmnopqrstuv");
        let at = s.as_ptr();
        let k = ApiKey::from(s);
        assert_eq!(k.as_ptr(), at, "reason: same buffer");
        assert_eq!(&*k, "sk-abcdefghijklmnopqrstuv", "reason: reads back");
        // never printed
        let shown = format!("{k:?} {:?}", Some(k.clone()));
        assert!(
            !shown.contains("sk-") && shown.contains("25 bytes"),
            "reason: debug {shown}"
        );
        let ask = asked_add(
            &mut json!({"type": "acct_add", "provider": "codex", "label": "A",
            "method": "api_key", "key": "sk-abcdefghijklmnopqrstuv"}),
        )
        .unwrap();
        assert!(
            !format!("{ask:?}").contains("sk-"),
            "reason: the ask's debug"
        );
        // the key's string is moved out of the request value, not copied (c2f0b L2)
        let mut body = json!({"type": "acct_add", "provider": "codex", "label": "A",
            "method": "api_key", "key": "sk-abcdefghijklmnopqrstuv"});
        let taken = asked_add(&mut body).unwrap();
        assert_eq!(
            taken.key.as_deref(),
            Some("sk-abcdefghijklmnopqrstuv"),
            "reason: taken"
        );
        assert!(
            body["key"].is_null(),
            "reason: nothing of the key left in the body"
        );
        assert!(!body.to_string().contains("sk-"), "reason: body text");
        // the login line is made at its final size: the key is never left in an outgrown buffer
        let line = key_line(&k);
        assert_eq!(line, b"sk-abcdefghijklmnopqrstuv\n", "reason: line");
        assert_eq!(line.capacity(), 26, "reason: made at its final size");
    }

    #[test]
    fn acct_add_takes_a_key_once_and_never_with_a_ticket() {
        let ok = asked_add(
            &mut json!({"type": "acct_add", "provider": "codex", "label": "A",
            "method": "api_key", "key": "sk-abcdefghijklmnopqrstuv"}),
        )
        .unwrap();
        assert_eq!(ok.key.as_deref(), Some("sk-abcdefghijklmnopqrstuv"));
        assert!(asked_add(
            &mut json!({"type": "acct_add", "provider": "codex", "label": "A",
            "method": "api_key", "ticket": "ot_1"})
        )
        .is_some());
        assert!(
            asked_add(
                &mut json!({"type": "acct_add", "provider": "codex", "label": "A",
                "method": "api_key", "key": "sk-x", "ticket": "ot_1"})
            )
            .is_none(),
            "reason: key_resent_with_ticket"
        );
        assert!(asked_add(
            &mut json!({"type": "acct_add", "provider": "codex", "label": "A",
            "method": "oauth", "key": "sk-x"})
        )
        .is_none());
        assert!(asked_add(
            &mut json!({"type": "acct_add", "provider": "codex", "label": "A",
            "method": "oauth", "path": "/x"})
        )
        .is_none());
        assert!(key_ok("codex", "sk-abcdefghijklmnopqrstuv"));
        assert!(!key_ok("codex", "sk-short"));
        assert!(!key_ok("codex", "sk-abcdefghijklmnopq rstuv"));
        // a Claude key is taken since the apiKeyHelper slice; its own shape only
        assert!(key_ok("claude", "sk-ant-abcdefghijklmnopqrstuv"));
        assert!(!key_ok("claude", "sk-ant-short"));
        assert_eq!(last4("sk-abcdefghijklmnopqrstuv"), "stuv");
        // the key waits for its own ticket and ask, once, for five minutes
        let ask = ("codex".to_owned(), "A".to_owned(), "api_key".to_owned());
        held().insert(
            "ot_t1".into(),
            Held {
                ask: ask.clone(),
                key: "sk-k".into(),
                at: 1000,
            },
        );
        let other = ("codex".to_owned(), "B".to_owned(), "api_key".to_owned());
        assert_eq!(
            take_key("ot_t1", &other, 1001),
            None,
            "reason: key_for_another_ask"
        );
        assert_eq!(
            take_key("ot_t1", &ask, 1001),
            None,
            "reason: key_used_twice"
        );
        held().insert(
            "ot_t2".into(),
            Held {
                ask: ask.clone(),
                key: "sk-k".into(),
                at: 1000,
            },
        );
        assert_eq!(
            take_key("ot_t2", &ask, 1000 + KEY_HOLD_S),
            None,
            "reason: key_kept_too_long"
        );
        held().insert(
            "ot_t3".into(),
            Held {
                ask: ask.clone(),
                key: "sk-k".into(),
                at: 1000,
            },
        );
        assert_eq!(take_key("ot_t3", &ask, 1010).as_deref(), Some("sk-k"));
        // a key that leaves for another ask, or is kept too long, is dropped: its bytes are wiped
        assert_eq!(label_ok("  工作  ").as_deref(), Some("工作"));
        assert_eq!(label_ok("a\u{202e}b"), None);
        assert_eq!(label_ok(""), None);
    }

    /// Andy 11-28 09:1x: each account keeps its own browser; the account's goes before the
    /// page's choice for the family; only a listed browser, only a known account; the list says it.
    #[test]
    fn each_account_keeps_its_own_browser_and_it_goes_first() {
        assert_eq!(
            asked_browser(
                &json!({"type": "acct_browser", "id": "codex:ab12", "browser": "firefox"})
            ),
            Some(("codex:ab12".into(), Some("firefox".into())))
        );
        assert_eq!(
            asked_browser(&json!({"type": "acct_browser", "id": "codex:ab12", "browser": null})),
            Some(("codex:ab12".into(), None))
        );
        assert_eq!(
            asked_browser(
                &json!({"type": "acct_browser", "id": "codex:ab12", "browser": "/bin/sh"})
            ),
            None,
            "reason: unlisted_browser_taken"
        );
        assert_eq!(
            asked_browser(&json!({"type": "acct_browser", "id": "codex:ab12"})),
            None
        );
        // acct_add takes a listed browser only
        let add = |b: Value| {
            asked_add(
                &mut json!({"type": "acct_add", "provider": "codex", "label": "A",
                "method": "oauth", "browser": b}),
            )
        };
        assert_eq!(
            add(json!("chrome")).unwrap().browser.as_deref(),
            Some("chrome")
        );
        assert!(
            add(json!("/bin/sh")).is_none(),
            "reason: add_takes_unlisted_browser"
        );
        // the account's own first, then the page's
        assert_eq!(
            pick_browser(Some("firefox"), Some("chrome")),
            Some("firefox")
        );
        assert_eq!(pick_browser(None, Some("chrome")), Some("chrome"));
        assert_eq!(pick_browser(None, None), None);
        let mut b = Book {
            accounts: vec![acct("codex:a", "第二組")],
            ..Book::default()
        };
        assert!(known_account(&b, "codex:a") && known_account(&b, "codex:first"));
        assert!(
            !known_account(&b, "codex:zz"),
            "reason: unknown_account_kept"
        );
        b.browsers.insert("codex:a".into(), "firefox".into());
        let t = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(t.path().join("state/accounts")).unwrap();
        with_book(t.path(), |x| *x = b.clone()).unwrap();
        let body = list_body(t.path(), true, &[], &json!({}), 10);
        let codex = body["providers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["provider"] == "codex")
            .unwrap();
        let row = |id: &str| {
            codex["accounts"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["id"] == id)
                .cloned()
                .unwrap()
        };
        assert_eq!(
            row("codex:a")["browser"],
            "firefox",
            "reason: list_lost_browser"
        );
        assert_eq!(row("codex:first")["browser"], Value::Null);
    }

    /// N2 (f163c REVIEW-chain 1b78): a name with a character that shows nothing is refused; two
    /// accounts of one family never share a name; the delete card shows the end of the key or id
    #[test]
    fn names_that_look_alike_are_refused_and_the_card_shows_which_one() {
        for bad in [
            "工\u{200b}作",
            "a\u{00ad}b",
            "a\u{feff}",
            "a\u{2060}b",
            "a\u{180e}b",
        ] {
            assert_eq!(label_ok(bad), None, "reason: hidden_char_taken {bad:?}");
        }
        assert_eq!(label_ok("工作 2").as_deref(), Some("工作 2"));
        let b = Book {
            accounts: vec![acct("codex:a", "第二組"), acct("claude:b", "第三組")],
            ..Book::default()
        };
        assert!(
            label_taken(&b, "codex", None, "第二組"),
            "reason: same_name_taken"
        );
        assert!(label_taken(&b, "codex", None, "主帳號"));
        assert!(!label_taken(&b, "codex", Some("codex:a"), "第二組"));
        assert!(
            !label_taken(&b, "codex", None, "第三組"),
            "reason: other_family_counted"
        );
        let w = Book {
            accounts: vec![acct("codex:w", "Work")],
            ..Book::default()
        };
        assert!(
            label_taken(&w, "codex", None, "work"),
            "reason: case_taken_as_other"
        );
        let mut k = acct("codex:abcdef", "x");
        assert_eq!(tail(&k), "cdef");
        k.key_last4 = Some("9xyz".into());
        assert_eq!(tail(&k), "9xyz");
    }

    /// fc7f9 09:44: an account is renamed, the first one too; a bad name is refused.
    #[test]
    fn an_account_is_renamed_and_the_first_one_too() {
        assert_eq!(
            asked_label(&json!({"type": "acct_label", "id": "codex:a", "label": "  工作用  "})),
            Some(("codex:a".into(), "工作用".into())),
            "reason: label_not_trimmed"
        );
        assert_eq!(
            asked_label(&json!({"type": "acct_label", "id": "codex:a", "label": "   "})),
            None,
            "reason: empty_label_taken"
        );
        assert_eq!(
            asked_label(
                &json!({"type": "acct_label", "id": "codex:a", "label": "x".repeat(LABEL_MAX + 1)})
            ),
            None
        );
        let mut b = Book {
            accounts: vec![acct("codex:a", "第二組")],
            ..Book::default()
        };
        set_label(&mut b, "codex:a", "工作用");
        assert_eq!(b.label("codex:a"), "工作用", "reason: rename_lost");
        assert_eq!(b.label("codex:first"), "主帳號");
        set_label(&mut b, "codex:first", "私人");
        assert_eq!(b.label("codex:first"), "私人", "reason: first_rename_lost");
        // a name for an account not in the book is never kept
        set_label(&mut b, "codex:zz", "x");
        assert!(b.accounts.iter().all(|a| a.id != "codex:zz"));
    }

    #[test]
    fn an_account_a_live_seat_uses_is_not_removed() {
        let mut b = Book {
            accounts: vec![acct("codex:a", "第二組")],
            ..Book::default()
        };
        b.seats.insert("s1".into(), "codex:a".into());
        let live = vec!["s1".to_owned(), "s2".to_owned()];
        assert_eq!(
            using(&b, &live, "codex:a"),
            ["s1"],
            "reason: in_use_removed"
        );
        assert!(using(&b, &["s2".to_owned()], "codex:a").is_empty());
        assert!(same_set(
            &b,
            "codex",
            &["codex:a".into(), "codex:first".into()]
        ));
        assert!(!same_set(&b, "codex", &["codex:a".into()]));
        // #5 (f163c AUDIT-empty-finger; ebab8 11-28 #8): the kept order again is nothing to save
        assert!(
            same_order(&b, "codex", &["codex:first".into(), "codex:a".into()]),
            "reason: same_order_asked"
        );
        assert!(!same_order(
            &b,
            "codex",
            &["codex:a".into(), "codex:first".into()]
        ));
        {
            let src = include_str!("account_relay.rs").replace("\r\n", "\n");
            let at = src
                .find("pub async fn order_act(")
                .expect("reason: act_moved");
            let act = &src[at..at + src[at..].find("\n}\n").unwrap()];
            let nothing = act
                .find("if same_order(&book, &provider, &ids) {\n        return crate::repos::nothing_to_do(\"order_unchanged\");")
                .expect("reason: same_order_not_nothing");
            assert!(
                nothing < act.find("crate::owner_ok::Ask {").expect("ask"),
                "reason: same_order_after_ask"
            );
        }
        assert!(!same_set(
            &b,
            "codex",
            &["codex:a".into(), "codex:a".into()]
        ));
        let t = tempfile::tempdir().unwrap();
        let body = list_body(t.path(), true, &live, &json!({}), 10);
        let codex = body["providers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["provider"] == "codex")
            .unwrap();
        assert_eq!(codex["supported"], true);
        assert_eq!(codex["accounts"][0]["first"], true);
        // nothing here names a folder or a key
        assert!(!body.to_string().contains("state/accounts"));
        // usage is each account's own: on, a second account shows what its seats said and the
        // family's row is not copied onto the first; off, the first shows the family's row
        let w = json!([{"window": "5h", "used_pct": 20}]);
        let brands = json!({"codex": {"quota": {"windows": [{"window": "5h", "used_pct": 90}]}}});
        let mine = BTreeMap::from([("codex:a".to_owned(), w.clone())]);
        let on = usage_rows(true, &brands, &mine);
        assert_eq!(on["codex:a"], w, "reason: second_account_usage_empty");
        assert!(
            on.get("codex:first").is_none(),
            "reason: family_row_on_first"
        );
        assert!(
            usage_rows(true, &brands, &BTreeMap::new())
                .get("codex:first")
                .is_none(),
            "reason: family_row_on_first"
        );
        // off: the same, and the family's row only where no account has one of its own
        let off = usage_rows(false, &brands, &mine);
        assert_eq!(off["codex:a"], w, "reason: own_reading_hidden_while_off");
        assert!(
            off.get("codex:first").is_none(),
            "reason: another_accounts_row_on_first"
        );
        let off = usage_rows(false, &brands, &BTreeMap::new());
        assert_eq!(off["codex:first"][0]["used_pct"], 90);
    }

    #[cfg(unix)]
    #[test]
    fn deleting_an_account_never_follows_its_links_out() {
        let f = family("codex").unwrap();
        let t = tempfile::tempdir().unwrap();
        let first = t.path().join("first");
        put(&first.join("config.toml"), "x = 1");
        put(&first.join("rules/r.rules"), "deny");
        let acct = t.path().join("accounts/codex-a");
        make_folder(f, &acct, &first).unwrap();
        put(&acct.join("auth.json"), "{}");
        delete_folder(&acct).unwrap();
        assert!(!acct.exists());
        assert!(first.join("config.toml").is_file());
        assert!(
            first.join("rules/r.rules").is_file(),
            "reason: deleted_through_a_link"
        );
        // an account folder that is itself a link is not deleted through
        std::os::unix::fs::symlink(&first, &acct).unwrap();
        assert!(delete_folder(&acct).is_err());
        assert!(first.join("config.toml").is_file());
    }

    /// ebab8 11-28 10:27 (Andy, preview n=46): in a preview an OAuth account is refused before
    /// the fingerprint card, the folder and the book; an API key is not; outside one, no refusal
    #[test]
    fn an_oauth_account_that_cannot_log_in_here_is_refused_before_the_card() {
        let now = std::time::Instant::now();
        assert_eq!(
            oauth_refusal("oauth", "claude", true, false, now),
            Some((StatusCode::CONFLICT, "login_in_parent")),
            "reason: preview_oauth_not_refused"
        );
        assert_eq!(oauth_refusal("api_key", "claude", true, false, now), None);
        assert_eq!(oauth_refusal("oauth", "claude", false, false, now), None);
        // the refusal comes before the card (202), the folder and the book
        let src = include_str!("account_relay.rs").replace("\r\n", "\n");
        let body = src.split("pub async fn add_act(").nth(1).unwrap();
        let at = |w: &str| body.find(w).unwrap_or_else(|| panic!("{w}"));
        let refused = at("if let Some((status, why)) = oauth_refusal(");
        for later in ["asked_with_ticket(", "make_folder(", "with_book(&home"] {
            assert!(refused < at(later), "reason: oauth_refused_after {later}");
        }
    }

    /// council seatacct A (08de5 11-28): a book that cannot be written is said, not taken as
    /// the first account chosen; one that can is written.
    #[test]
    fn an_account_book_not_written_is_an_error_not_the_first_account() {
        let h = tempfile::tempdir().unwrap();
        assert_eq!(assign_in(h.path(), true, "s1", "claude", 100), Ok(()));
        assert!(book_file(h.path()).is_file(), "reason: book_not_written");
        let bad = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(bad.path().join("state")).unwrap();
        std::fs::write(root(bad.path()), b"not a folder").unwrap();
        assert_eq!(
            assign_in(bad.path(), true, "s1", "claude", 100),
            Err(AssignError::Unwritten),
            "reason: unwritten_book_taken_as_chosen"
        );
    }

    // ---- a seat's own account order (IFACE-seat-account-order-08de5-1128 r1) ----

    /// The shared fixture (the page's tests read the same file).
    fn so_fixture() -> Value {
        serde_json::from_str(include_str!("../tests/fixtures/seat_acct_order.json")).unwrap()
    }

    fn so_book(f: &Value) -> Book {
        serde_json::from_value(f["book"].clone()).unwrap()
    }

    fn strs(v: &Value) -> Vec<String> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap().to_owned())
            .collect()
    }

    /// §2: listed ids still accounts first, then the family's order; gone ids left out.
    #[test]
    fn a_seat_s_order_puts_its_listed_accounts_first_and_the_rest_after() {
        let f = so_fixture();
        let b = so_book(&f);
        for c in f["ordered_with"].as_array().unwrap() {
            let fam = c["family"].as_str().unwrap();
            let got = b.ordered_with(fam, c["seat"].as_str());
            assert_eq!(got, strs(&c["want"]), "reason: seat_order_misread {c}");
        }
        let custom = b.pick_for("codex", Some("s_custom"), 100, |_| true);
        assert_eq!(
            custom,
            Ok("codex:b2".into()),
            "reason: open_ignores_seat_order"
        );
    }

    /// D1: an archived seat's order goes with it; another seat's stays.
    #[test]
    fn an_archived_seat_s_order_is_cleared() {
        let f = so_fixture();
        let h = tempfile::tempdir().unwrap();
        write_book(h.path(), &so_book(&f)).unwrap();
        forget_seat_order_in(h.path(), "s_custom");
        let b = read_book(h.path());
        assert!(
            !b.seat_order.contains_key("s_custom"),
            "reason: archived_order_kept"
        );
        assert!(
            b.seat_order.contains_key("s_gone"),
            "reason: other_seat_cleared"
        );
    }

    /// D: a relay takes the first in the seat's order that is not the account it leaves, not
    /// full and usable: an account put first is taken again once it frees.
    #[test]
    fn a_relay_takes_the_first_free_account_in_the_seat_s_order() {
        let f = so_fixture();
        let mut b = so_book(&f);
        assert_eq!(
            b.relay_to("codex", "s_none", "codex:a1", 100, |_| true),
            Some("codex:first".into()),
            "reason: relay_goes_round_not_first"
        );
        assert_eq!(
            b.relay_to("codex", "s_custom", "codex:b2", 100, |_| true),
            Some("codex:first".into())
        );
        b.limits.insert("codex:first".into(), Limit { until: 500 });
        assert_eq!(
            b.relay_to("codex", "s_custom", "codex:b2", 100, |_| true),
            Some("codex:a1".into()),
            "reason: full_one_relayed_to"
        );
        assert_eq!(
            b.relay_to("codex", "s_custom", "codex:b2", 100, |_| false),
            None
        );
    }

    /// 9ad07 12-15: the book's `last_relay` says how the relay went (as the `account.relay`
    /// event does), for the page's 「HH:MM 從 A 換到 B」 line: a handoff says nothing more, a
    /// rejoin says no handoff was read.
    #[test]
    fn the_last_relay_says_how_it_went() {
        let t = tempfile::tempdir().unwrap();
        with_book(t.path(), |b| {
            b.accounts = vec![acct("codex:a", "第二組")];
        })
        .unwrap();
        assert!(relay_pick(t.path(), "s1", "codex", RelayHow::Handoff, 5000).is_some());
        let last = read_book(t.path()).last_relay["codex"].clone();
        assert_eq!(last["how"], "handoff", "reason: how_not_kept");
        assert_eq!(last["said"], Value::Null, "reason: handoff_said_something");
        assert_eq!(last["to_label"], "第二組");
        assert!(relay_pick(t.path(), "s2", "codex", RelayHow::Rejoined, 5001).is_some());
        let last = read_book(t.path()).last_relay["codex"].clone();
        assert_eq!(last["how"], "rejoined", "reason: how_not_kept");
        assert_eq!(
            last["said"], "沒有交接，直接接續換到 第二組",
            "reason: rejoin_not_said"
        );
        assert_eq!(last["seat"], "s2");
    }

    /// 3e53b 21:55: a seat with no order of its own stays on the account it relayed to when an
    /// earlier one frees (a relay happens only when the account in use is full), and goes back
    /// to the earlier one the next time it is full; the relay says `back`.
    #[test]
    fn a_seat_goes_back_to_a_freed_earlier_account_only_when_its_own_is_full_next() {
        let t = tempfile::tempdir().unwrap();
        with_book(t.path(), |b| {
            b.accounts = vec![acct("codex:a", "第二組"), acct("codex:b", "第三組")];
            b.seats.insert("s1".into(), "codex:a".into());
            // the first account was full when s1 relayed to a; it frees at 1000
            b.limits.insert("codex:first".into(), Limit { until: 1000 });
        })
        .unwrap();
        // a is not full: nothing relays a seat whose account is not full
        let b = read_book(t.path());
        assert!(!b.full("codex:a", 2000));
        // a full now, the first account freed: the relay goes back to it, not on to b
        with_book(t.path(), |b| {
            b.limits.insert("codex:a".into(), Limit { until: 9000 });
        })
        .unwrap();
        assert_eq!(
            relay_pick(t.path(), "s1", "codex", RelayHow::Rejoined, 2000),
            Some(("第二組".into(), "主帳號".into(), "back")),
            "reason: freed_earlier_account_not_taken_back"
        );
    }

    /// 3e53b L1: a conversation (the assistant's owner_request) can neither set a seat's order
    /// nor open a seat with one; only the page's own acts can.
    #[test]
    fn a_conversation_cannot_ask_for_a_seat_s_account_order() {
        assert!(!crate::assistant::REQUEST_ACTS.contains(&PIN));
        assert!(!crate::assistant::SEAT_OPEN_FIELDS.contains(&"account_order"));
        assert_eq!(
            crate::assistant::may_request(
                "seat_open",
                &json!({"provider": "codex", "account_order": ["codex:first"]})
            ),
            Err(crate::assistant::RequestRefused::Field),
            "reason: conversation_sets_seat_order"
        );
        assert!(crate::seat_input::PAGE_ACTS.contains(&PIN));
        // 9ad07 12-15 (乙): the act without a fingerprint is gone
        assert!(
            !crate::seat_input::PAGE_ACTS.contains(&SEAT_ORDER_RETIRED),
            "reason: unfingerprinted_order_act_kept"
        );
    }

    /// LO1 (afb95 B: acct_busy): a seat on the account counts; the first account is every seat
    /// of the family with no account of its own; another family's seat does not; a seat whose
    /// record is not read counts.
    #[test]
    fn a_logout_counts_the_seats_on_that_account() {
        let mut b = Book::default();
        b.seats.insert("s1".into(), "codex:a".into());
        let live = |v: &[(&str, Option<&str>)]| -> Vec<(String, Option<String>)> {
            v.iter()
                .map(|(s, p)| ((*s).to_owned(), p.map(str::to_owned)))
                .collect()
        };
        // one family here, so each break is red on its own line below (001c4 r9 reasons; the
        // other family has its own check after)
        let l = live(&[("s1", Some("codex")), ("s2", Some("codex"))]);
        assert_eq!(
            seats_on(&b, &l, "codex", "codex:first"),
            1,
            "reason: first_account_seats_wrong"
        );
        assert_eq!(
            seats_on(&b, &l, "codex", "codex:a"),
            1,
            "reason: seat_on_account_missed"
        );
        assert_eq!(
            seats_on(&b, &l, "codex", "codex:b"),
            0,
            "reason: other_account_busy"
        );
        let l = live(&[("s3", Some("claude"))]);
        assert_eq!(
            seats_on(&b, &l, "codex", "codex:first"),
            0,
            "reason: other_family_counted"
        );
        let l = live(&[("s4", None)]);
        assert_eq!(
            seats_on(&b, &l, "codex", "codex:b"),
            1,
            "reason: unread_seat_not_counted"
        );
    }

    /// LO2 (5b560 12-09): a keyring (or any not-file) store is refused; `file`, no line, and a
    /// comment are not.
    #[test]
    fn a_logout_runs_only_where_the_login_is_its_own_file() {
        for yes in [
            "",
            "model = \"o3\"\n",
            "cli_auth_credentials_store = \"file\"\n",
            "cli_auth_credentials_store='file' # kept here\n",
            "\"cli_auth_credentials_store\" = \"file\"\n",
            "# cli_auth_credentials_store = \"keyring\"\n",
        ] {
            assert!(!not_file_store(yes), "reason: file_store_refused {yes:?}");
        }
        for no in [
            "cli_auth_credentials_store = \"keyring\"\n",
            "  cli_auth_credentials_store=\"auto\"\n",
            "cli_auth_credentials_store\n",
            "[profiles.x]\ncli_auth_credentials_store = \"keyring\"\n",
            "\"cli_auth_credentials_store\" = \"keyring\"\n",
            "cli_auth_credentials_store_v2 = \"file\"\n",
            "auth = { cli_auth_credentials_store = \"keyring\" }\n",
        ] {
            assert!(not_file_store(no), "reason: keyring_store_run {no:?}");
        }
        let d = tempfile::tempdir().unwrap();
        assert_eq!(file_store(d.path()), Ok(true), "reason: no_config_refused");
        std::fs::write(
            d.path().join("config.toml"),
            "cli_auth_credentials_store = \"keyring\"\n",
        )
        .unwrap();
        assert_eq!(file_store(d.path()), Ok(false), "reason: keyring_store_run");
    }

    /// LO3 (afb95 B): HOME, the family's folder, TERM, LANG, PATH and nothing else (Windows adds
    /// its two); the args fixed.
    #[test]
    fn a_logout_gets_only_the_account_s_home_and_folder() {
        let f = family("codex").unwrap();
        let env = logout_env(
            f,
            Path::new("/h"),
            Some(Path::new("/h/.codex")),
            Some("/usr/bin".into()),
            None,
        );
        let get = |k: &str| {
            env.iter()
                .find(|(n, _)| n == k)
                .map(|(_, v)| v.to_string_lossy().into_owned())
        };
        assert_eq!(
            get("HOME").as_deref(),
            Some("/h"),
            "reason: home_not_account"
        );
        assert_eq!(
            get("CODEX_HOME").as_deref(),
            Some("/h/.codex"),
            "reason: folder_not_account"
        );
        assert_eq!(get("LANG").as_deref(), Some("en_US.UTF-8"), "reason: lang");
        let mut names: Vec<String> = env
            .iter()
            .map(|(k, _)| k.to_string_lossy().into_owned())
            .filter(|k| !(cfg!(windows) && matches!(k.as_str(), "USERPROFILE" | "SystemRoot")))
            .collect();
        names.sort();
        assert_eq!(
            names,
            ["CODEX_HOME", "HOME", "LANG", "NO_BROWSER", "PATH", "TERM"],
            "reason: env_not_clean"
        );
        assert_eq!(
            logout_of("codex").map(|l| l.args),
            Some(&["logout"][..]),
            "reason: args_not_fixed"
        );
        assert_eq!(
            logout_of("claude").map(|l| l.args),
            Some(&["auth", "logout"][..]),
            "reason: args_not_fixed"
        );
        assert!(logout_of("agy").is_none(), "reason: family_not_measured");
        // claude's first account: its home alone
        let claude = family("claude").unwrap();
        let env = logout_env(claude, Path::new("/h"), None, None, None);
        assert!(
            !env.iter().any(|(k, _)| k == "CLAUDE_CONFIG_DIR"),
            "reason: claude_first_moved"
        );
        // 5b560 12-09 / afb95 M3: claude only where measured, Windows' first account
        assert!(
            logout_runs_on("claude", "windows", true),
            "reason: claude_off_windows"
        );
        for (os, first) in [
            ("macos", true),
            ("linux", true),
            ("windows", false),
            ("macos", false),
        ] {
            assert!(
                !logout_runs_on("claude", os, first),
                "reason: claude_run_unmeasured {os} {first}"
            );
        }
        // 5b560 12-09 r2: codex only on the Mac, where it was measured
        assert!(
            logout_runs_on("codex", "macos", false),
            "reason: codex_off_macos"
        );
        for os in ["windows", "linux"] {
            assert!(
                !logout_runs_on("codex", os, true),
                "reason: codex_run_unmeasured {os}"
            );
        }
        assert!(
            !logout_runs_on("agy", "linux", true),
            "reason: family_not_measured"
        );
    }

    /// LO4: logged out is the login file gone; a file still there, or a link in its place, is not.
    #[test]
    fn logged_out_is_the_login_file_gone() {
        let lo = logout_of("codex").unwrap();
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("auth.json.lock"), "").unwrap();
        assert!(logged_out(lo, d.path()), "reason: gone_not_seen");
        std::fs::write(d.path().join("auth.json"), "{\"OPENAI_API_KEY\":\"x\"}").unwrap();
        assert!(!logged_out(lo, d.path()), "reason: key_file_seen_as_gone");
        let claude = logout_of("claude").unwrap();
        assert!(logged_out(claude, d.path()), "reason: claude_file_wrong");
        std::fs::write(d.path().join(".credentials.json"), "{}").unwrap();
        assert!(!logged_out(claude, d.path()), "reason: claude_file_wrong");
        assert!(plain_folder(d.path()), "reason: folder_not_plain");
        #[cfg(unix)]
        {
            let l = d.path().join("link");
            std::os::unix::fs::symlink(d.path(), &l).unwrap();
            assert!(!plain_folder(&l), "reason: link_taken_as_folder");
            std::fs::remove_file(d.path().join("auth.json")).unwrap();
            std::os::unix::fs::symlink("/nonexistent-18992", d.path().join("auth.json")).unwrap();
            assert!(!logged_out(lo, d.path()), "reason: link_seen_as_gone");
        }
    }

    /// LO5: the logout runs as `<prog> logout` in the account's folder with only the env given,
    /// nothing on its input; what it prints is not read.
    #[cfg(unix)]
    #[test]
    fn the_logout_runs_fixed_in_the_folder_with_the_clean_env() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let prog = d.path().join("fake-codex");
        std::fs::write(
            &prog,
            "#!/bin/sh\n{ echo \"args=$*\"; echo \"pwd=$(pwd -P)\"; echo \"group=$(ps -o pgid= -p $$ | tr -d ' ') pid=$$\"; env | sort; } > \"$CODEX_HOME/ran\"\nrm -f \"$CODEX_HOME/auth.json\"\necho TOKEN-OUT\n",
        )
        .unwrap();
        std::fs::set_permissions(&prog, std::fs::Permissions::from_mode(0o755)).unwrap();
        let dir = d.path().join("acct");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("auth.json"), "{}").unwrap();
        let f = family("codex").unwrap();
        let env = logout_env(f, &dir, Some(&dir), Some("/usr/bin:/bin".into()), None);
        let lo = logout_of("codex").unwrap();
        assert_eq!(run_logout(&prog, lo, &env, &dir), Ok(()), "reason: not_run");
        let ran = std::fs::read_to_string(dir.join("ran")).unwrap();
        assert!(
            ran.contains("args=logout\n"),
            "reason: args_not_fixed {ran}"
        );
        let real = dir.canonicalize().unwrap();
        assert!(
            ran.contains(&format!("pwd={}\n", real.display())),
            "reason: not_in_folder {ran}"
        );
        // its own group (afb95 M1): the group's number is its own pid
        let group = ran
            .lines()
            .find_map(|l| l.strip_prefix("group="))
            .unwrap_or_default();
        let (g, p) = group.split_once(" pid=").unwrap_or_default();
        assert!(!g.is_empty() && g == p, "reason: not_own_group {ran}");
        // cargo hands its CARGO_* to every test: none of them gets through
        assert!(!ran.contains("CARGO_"), "reason: env_leaked {ran}");
        assert!(logged_out(lo, &dir), "reason: gone_not_seen");
    }

    /// LO6: a conversation cannot ask for a logout; the page can.
    #[test]
    fn a_conversation_cannot_ask_for_a_logout() {
        assert!(!crate::assistant::REQUEST_ACTS.contains(&LOGOUT));
        assert!(crate::seat_input::PAGE_ACTS.contains(&LOGOUT));
        assert!(
            !crate::owner_ok::UNCOUNTED.contains(&OP_LOGOUT),
            "reason: logout_uncounted"
        );
        assert!(
            crate::owner_ok::WIRED.contains(&OP_LOGOUT),
            "reason: logout_not_wired"
        );
    }

    /// AU1 (afb95 A): the account chosen goes first, the rest keep their order.
    #[test]
    fn the_account_used_goes_first_and_the_rest_keep_their_order() {
        let o: Vec<String> = ["codex:first", "codex:a1", "codex:b2"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        assert_eq!(
            moved_first(&o, "codex:b2"),
            ["codex:b2", "codex:first", "codex:a1"],
            "reason: order_not_kept"
        );
        assert_eq!(moved_first(&o, "codex:first"), o, "reason: first_moved");
        assert!(!crate::assistant::REQUEST_ACTS.contains(&USE));
        assert!(crate::seat_input::PAGE_ACTS.contains(&USE));
        assert!(
            !crate::owner_ok::UNCOUNTED.contains(&OP_USE),
            "reason: use_uncounted"
        );
        assert!(
            crate::owner_ok::WIRED.contains(&OP_USE),
            "reason: use_not_wired"
        );
    }

    /// LO7 (afb95 M4): the longest name, either family, first or not: the window words are whole.
    #[test]
    fn the_logout_window_words_are_never_cut() {
        let long: String = "長".repeat(LABEL_MAX);
        for p in ["codex", "claude"] {
            for first in [true, false] {
                let r = logout_resource(p, &long, first);
                assert_eq!(
                    crate::owner_ok::clean_resource(&r),
                    r,
                    "reason: window_words_cut {p} {first}"
                );
            }
        }
        assert!(
            logout_resource("claude", "x", true).contains("終端機也會登出"),
            "reason: first_not_said"
        );
        assert!(
            logout_resource("codex", "x", false).contains("API key"),
            "reason: key_not_said"
        );
    }

    // ---- DESIGN-keychain-once r1 (afb95 REVIEW-keychain-once 92fc82d9, app. 1 2b129ddb) ----

    const KH_KEY: &str = concat!("sk-ant-", "api03-kh-test-key-0001");

    /// L1 / L2: a key is read from the store the first time a seat needs it, kept while a seat
    /// runs on it, and wiped (read again next time) once none does.
    #[test]
    fn a_key_is_read_once_and_wiped_when_no_seat_runs_on_it() {
        let reads = std::cell::Cell::new(0u32);
        let read = |_: &str| {
            reads.set(reads.get() + 1);
            Some(KH_KEY.as_bytes().to_vec())
        };
        let id = "claude:kh01aa11";
        assert_eq!(key_for("seat_kh1", id, &read).unwrap(), KH_KEY.as_bytes());
        assert_eq!(key_for("seat_kh2", id, &read).unwrap(), KH_KEY.as_bytes());
        assert_eq!(reads.get(), 1, "reason: store_read_each_time");
        key_seat_ended("seat_kh1");
        key_for("seat_kh2", id, &read).unwrap();
        assert_eq!(reads.get(), 1, "reason: key_wiped_while_in_use");
        key_seat_ended("seat_kh2");
        key_for("seat_kh2", id, &read).unwrap();
        assert_eq!(reads.get(), 2, "reason: unused_key_kept");
        key_seat_ended("seat_kh2");
        // a store that gives nothing, or not a key, gives no key
        assert_eq!(
            key_for("seat_kh3", "claude:kh01bb22", &|_| None),
            Err("keychain_locked")
        );
        assert!(key_for("seat_kh3", "claude:kh01cc33", &|_| Some(b"x".to_vec())).is_err());
    }

    /// afb95 code N2: a key read for a seat whose start then failed does not stay; a seat that
    /// started keeps it.
    #[test]
    fn a_key_read_for_a_start_that_failed_does_not_stay() {
        let reads = std::cell::Cell::new(0u32);
        let read = |_: &str| {
            reads.set(reads.get() + 1);
            Some(KH_KEY.as_bytes().to_vec())
        };
        let id = "claude:kw01aa11";
        key_for("seat_kw1", id, &read).unwrap();
        drop(KeyWarmHold::new("seat_kw1"));
        key_for("seat_kw2", id, &read).unwrap();
        assert_eq!(reads.get(), 2, "reason: failed_start_kept_the_key");
        KeyWarmHold::new("seat_kw2").started();
        key_for("seat_kw3", id, &read).unwrap();
        assert_eq!(reads.get(), 2, "reason: started_seat_lost_its_key");
        key_seat_ended("seat_kw2");
        key_seat_ended("seat_kw3");
    }

    /// M1 ②: one hand-out per seat and account in a minute.
    #[test]
    fn a_seat_gets_its_key_once_a_minute() {
        let t = std::time::Instant::now();
        assert!(key_rate_ok("seat_kr1", "claude:kr01", t));
        assert!(
            !key_rate_ok(
                "seat_kr1",
                "claude:kr01",
                t + std::time::Duration::from_secs(59)
            ),
            "reason: key_given_twice_in_a_minute"
        );
        assert!(
            key_rate_ok("seat_kr2", "claude:kr01", t),
            "reason: other_seat_held_back"
        );
        assert!(
            key_rate_ok("seat_kr1", "claude:kr01", t + KEY_EVERY),
            "reason: key_held_back_after_a_minute"
        );
    }

    /// M1 ③: only a running claude seat whose book account is exactly this key account.
    #[test]
    fn only_a_running_claude_seat_on_that_key_account_gets_it() {
        let id = "claude:ab12cd34";
        assert_eq!(key_gate(true, Some("claude"), Some(id), id, None), Ok(()));
        assert_eq!(
            key_gate(false, Some("claude"), Some(id), id, None),
            Err((403, "seat_not_running")),
            "reason: stopped_seat_got_key"
        );
        assert_eq!(
            key_gate(true, Some("codex"), Some(id), id, None),
            Err((404, "no_key_account"))
        );
        assert_eq!(
            key_gate(true, Some("claude"), Some("claude:other111"), id, None),
            Err((404, "no_key_account")),
            "reason: another_accounts_key_given"
        );
        assert_eq!(
            key_gate(true, Some("claude"), None, id, None),
            Err((404, "no_key_account"))
        );
        assert_eq!(
            key_gate(true, Some("claude"), Some(id), id, Some(DISABLED)),
            Err((403, DISABLED)),
            "reason: disabled_key_given"
        );
    }

    /// M1 ①, L3: the event names the seat and the account only; the helper reads no store and
    /// asks only a loopback aibd; a seat's token file is this user's alone, never through a link.
    #[test]
    fn the_served_event_and_the_helper_carry_no_key() {
        let ev = key_served_event("seat_a", "claude:ab12cd34", 7);
        let keys: Vec<&str> = ev.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys, ["account", "at", "seat"], "reason: key_in_event");
        let src = include_str!("account_relay.rs");
        let code = src.split(concat!("#[cfg", "(test)]")).next().unwrap();
        let helper = &code[code.find(concat!("pub fn key_", "main(")).unwrap()..];
        let helper = &helper[..helper.find("\n}\n").unwrap()];
        assert!(
            !helper.contains(concat!("credstore::", "get")),
            "reason: helper_reads_the_store"
        );
        let far: std::net::SocketAddr = "192.0.2.1:9".parse().unwrap();
        assert_eq!(
            ask_own_key(far, "t", "claude:ab12cd34"),
            Err("aibd_not_local")
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let d = tempfile::tempdir().unwrap();
            let f = d.path().join("tok");
            std::fs::write(&f, "abc123\n").unwrap();
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600)).unwrap();
            assert_eq!(seat_token_plain(&f).as_deref(), Some("abc123"));
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o644)).unwrap();
            assert_eq!(seat_token_plain(&f), None, "reason: shared_token_file_read");
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600)).unwrap();
            let l = d.path().join("link");
            std::os::unix::fs::symlink(&f, &l).unwrap();
            assert_eq!(seat_token_plain(&l), None, "reason: token_link_followed");
        }
    }

    // ---- DESIGN-auto-relay r5 F3, afb95 app. 4 L2 ----

    /// A relay whose first turn fails on the next account's limit lets the next relay go at
    /// once; a relay with a good first turn still holds the 10 minutes.
    #[test]
    fn a_bounce_does_not_count_as_a_relay() {
        let mut c = Chain::default();
        chain_after_pick(&mut c, "claude:first", "claude:a");
        assert!(
            !chain_may_relay(Some(&c), false),
            "reason: good_relay_lets_go_early"
        );
        // a limit seen on another account is not this relay's bounce
        chain_after_limit(&mut c, "claude:first");
        assert!(
            !chain_may_relay(Some(&c), false),
            "reason: other_accounts_limit_bounced"
        );
        chain_after_limit(&mut c, "claude:a");
        assert!(
            chain_may_relay(Some(&c), false),
            "reason: bounce_counted_as_relay"
        );
        // the next relay starts a fresh wait
        chain_after_pick(&mut c, "claude:a", "claude:b");
        assert!(!chain_may_relay(Some(&c), false));
        assert!(chain_may_relay(None, true) && !chain_may_relay(None, false));
    }

    /// afb95 app. 4 L2: three accounts that all bounce are tried once each, then nothing is
    /// left to go to (the person's card: all at their limit).
    #[test]
    fn three_bounces_then_nothing_left() {
        let mut b = Book::default();
        for id in ["claude:a", "claude:b"] {
            b.accounts.push(acct(id, id));
        }
        let mut c = Chain::default();
        let mut from = "claude:first".to_owned();
        let mut went = Vec::new();
        for _ in 0..5 {
            let Some(to) = pick_in_chain(&b, "claude", "seat_x", &from, 100, Some(&c), &|_| true)
            else {
                break;
            };
            chain_after_pick(&mut c, &from, &to);
            chain_after_limit(&mut c, &to);
            went.push(to.clone());
            from = to;
        }
        assert_eq!(
            went,
            ["claude:a", "claude:b"],
            "reason: account_tried_twice_in_a_chain"
        );
        assert!(chain_may_relay(Some(&c), false));
    }

    // ---- DESIGN-auto-relay r5 F1 ----

    /// An idle seat on a full account moves when another of its order is free; a seat in a
    /// turn, on a free account, or with nothing free to go to stays.
    #[test]
    fn an_idle_seat_on_a_full_account_moves_on_a_change() {
        let mut b = Book {
            accounts: vec![acct("claude:a", "A"), acct("claude:b", "B")],
            ..Default::default()
        };
        b.limits.insert("claude:first".into(), Limit { until: 500 });
        let at_first = |_: &str, _: &str| "claude:first".to_owned();
        let live = vec![
            ("s_idle".to_owned(), "claude".to_owned(), false),
            ("s_busy".to_owned(), "claude".to_owned(), true),
        ];
        assert_eq!(
            seats_to_move(&b, &live, 100, &at_first, &|_| true),
            ["s_idle"],
            "reason: idle_seat_on_full_account_stays"
        );
        // its account free again (the limit ended): nothing moves
        assert!(seats_to_move(&b, &live, 600, &at_first, &|_| true).is_empty());
        // nothing free to go to: nothing moves
        b.limits.insert("claude:a".into(), Limit { until: 500 });
        b.limits.insert("claude:b".into(), Limit { until: 500 });
        assert!(
            seats_to_move(&b, &live, 100, &at_first, &|_| true).is_empty(),
            "reason: moved_to_nothing"
        );
    }

    /// 9ad07 q_e7fcfb32 ② / q_1c01e82e / q_f75c7f9b: a countdown shows first; every one over goes
    /// in the same look; "now" skips the wait; a stop held in the book holds whatever else of the
    /// book changes, until it is taken off.
    #[test]
    fn moves_count_down_then_all_go_and_a_stop_holds() {
        let mut m = Moves::default();
        let can: Vec<String> = ["s1", "s2", "s3"].iter().map(|x| x.to_string()).collect();
        let mut held = BTreeMap::new();
        let (shown, go) = m.step(&held, &can, 100);
        assert_eq!(shown.len(), 3, "reason: no_countdown_shown");
        assert!(go.is_empty(), "reason: moved_before_countdown");
        assert!(m.choose("s3", false));
        held.insert("s3".to_owned(), 100);
        let (_, go) = m.step(&held, &can, 100 + MOVE_COUNTDOWN_S);
        assert_eq!(go, ["s1", "s2"], "reason: not_all_moved_in_one_look");
        assert!(!go.contains(&"s3".to_owned()), "reason: stop_not_held");
        // s1 and s2 moved: no longer on a full account, so only s3 may still move
        let can = vec!["s3".to_owned()];
        // the book changes for other reasons: no countdown comes back for s3
        let (shown, go) = m.step(&held, &can, 500);
        assert!(shown.is_empty() && go.is_empty(), "reason: stop_retried");
        // the person wrote to s3: the hold is gone and its countdown comes back
        held.remove("s3");
        let (shown, _) = m.step(&held, &can, 600);
        assert_eq!(shown, ["s3"], "reason: hold_never_ends");
        assert!(m.choose("s3", true));
        let (_, go) = m.step(&held, &can, 601);
        assert_eq!(go, ["s3"], "reason: now_waited");
        // 「改成現在換」 after a stop: the caller took the hold off; choose("now") is taken
        assert!(m.choose("nobody", true), "reason: now_after_stop_refused");
        assert!(!m.choose("nobody2", false));
        // the hold is in the book, so it is read back after a restart
        let b = Book {
            relay_held: [("s3".to_owned(), 1)].into_iter().collect(),
            ..Default::default()
        };
        let back: Book = serde_json::from_str(&serde_json::to_string(&b).unwrap()).unwrap();
        assert!(
            back.relay_held.contains_key("s3"),
            "reason: hold_lost_on_restart"
        );
    }

    /// DESIGN-relay-wait-and-carry r3 §2.1a (aeb5c r2 M1, r3 L1 / L2; T3i, T3j): a seat the aibd
    /// before this one left on the waiting list, with no mark of why, is counted down and goes;
    /// no seat runs yet at the first looks, and it is not forgotten for that. A stop the person
    /// made before the restart holds (afb95 r3). Nothing free: it stays on the list, where its
    /// own account's freeing finds it.
    #[test]
    fn a_seat_left_waiting_by_a_restart_counts_down_and_goes() {
        let mut b = Book {
            accounts: vec![acct("claude:a", "A")],
            ..Default::default()
        };
        b.limits
            .insert("claude:first".into(), Limit { until: 9000 });
        b.waiting.insert("s1".into(), 1);
        let at_first = |_: &str, _: &str| "claude:first".to_owned();
        let idle = vec![("s1".to_owned(), "claude".to_owned(), false)];
        let mut left = crate::relay_wait::Carried::found(b.waiting.keys().cloned().collect(), 1000);
        // before the seats are back: nothing runs, nothing is shown, nothing is forgotten
        let due = left.due(1100, &|s| b.waiting.contains_key(s));
        assert!(seats_movable(&b, &due, &[], 1100, &at_first, &|_| true).is_empty());
        let t = 1000 + crate::relay_wait::CARRIED_AFTER_S;
        let due = left.due(t, &|s| b.waiting.contains_key(s));
        let can = seats_movable(&b, &due, &idle, t, &at_first, &|_| true);
        assert_eq!(can, ["s1"], "reason: restart_waits_forever");
        let mut m = Moves::default();
        let (shown, go) = m.step(&b.relay_held, &can, t);
        assert_eq!((shown.len(), go.len()), (1, 0), "reason: no_countdown");
        let t = t + MOVE_COUNTDOWN_S;
        let due = left.due(t, &|s| b.waiting.contains_key(s));
        let can = seats_movable(&b, &due, &idle, t, &at_first, &|_| true);
        let (_, go) = m.step(&b.relay_held, &can, t);
        let still = seats_movable(&b, &due, &idle, t, &at_first, &|_| true);
        assert!(
            go == ["s1"] && still.contains(&go[0]),
            "reason: restart_waits_forever"
        );
        left.goes("s1");
        let due = left.due(t, &|s| b.waiting.contains_key(s));
        assert!(
            seats_movable(&b, &due, &idle, t, &at_first, &|_| true).is_empty(),
            "reason: counted_down_again"
        );
        // stopped by the person before the restart (kept in the book): still stopped
        b.relay_held.insert("s1".into(), 900);
        let (shown, go) = Moves::default().step(&b.relay_held, &can, t);
        assert!(shown.is_empty() && go.is_empty(), "reason: stop_lost");
        // nothing free: no countdown, and it is on the list still
        b.limits.insert("claude:a".into(), Limit { until: 9000 });
        let all: std::collections::BTreeSet<String> = b.waiting.keys().cloned().collect();
        assert!(seats_movable(&b, &all, &idle, t, &at_first, &|_| true).is_empty());
        assert!(b.waiting.contains_key("s1"), "reason: taken_off_the_list");
    }

    /// r3 §2.1–§2.3, the paths: both looks of the resident pass take the carried seats; a relay
    /// held by the seat's own work is a wait, not a failed move (its mark and its place on the
    /// list stay); a relay reads the machines and the receipts in three states; a seat is gone
    /// when its record is.
    #[test]
    fn a_relay_held_by_the_seats_work_stays_a_wait() {
        let src = include_str!("account_relay.rs").replace("\r\n", "\n");
        let code = &src[..src.find("\nmod tests {").unwrap()];
        let body = |head: &str| {
            let b = &code[code.find(head).unwrap()..];
            b[..b.find("\n}\n").unwrap()].to_owned()
        };
        let looks = body("pub fn start_recompute(");
        assert!(
            looks.matches(concat!("= look(&b", ", ")).count() == 2
                && looks
                    .matches(concat!("seats_mov", "able(b, &carried,"))
                    .count()
                    == 1
                && !looks.contains(concat!("seats_to_", "move(")),
            "reason: second_look_forgets"
        );
        let pass = body("pub fn ensure_started(");
        let waits = pass
            .find(concat!("if crate::relay_wait::keeps_", "waiting(why) {\n"))
            .expect("reason: busy_wait_dropped");
        assert!(
            waits < pass.find("if move_failed(&seat) {").unwrap(),
            "reason: busy_wait_dropped"
        );
        assert!(
            pass[waits..].lines().nth(1).unwrap().trim() == "continue;",
            "reason: busy_wait_dropped"
        );
        assert!(
            pass.contains(concat!("Carried::found", "(left, now())")),
            "reason: restart_waits_forever"
        );
        let stop = body("async fn stop_seat(");
        assert!(
            stop.contains(concat!("if emergency { look.busy } else { look.", "wait }")),
            "reason: relay_reads_two_states"
        );
        assert!(
            body("async fn seat_work(").contains(concat!("wait_why(known, rec", "eipts, n)")),
            "reason: relay_reads_two_states"
        );
        let runs = include_str!("receipt_run.rs");
        let read = &runs[runs.find("pub fn seat_in_flight_read(").unwrap()..];
        assert!(
            read[..read.find("\n}\n").unwrap()].contains(concat!("on_", "disk()?")),
            "reason: unread_receipts_taken_for_none"
        );
        let ends = body("fn end_waits(");
        assert!(
            ends.contains("Err(_) => None,") && ends.contains("Ok(None) => Some(\"gone\"),"),
            "reason: wait_lost_unread"
        );
    }

    /// r3 §2.4 (T3g, T3k; aeb5c r1 M2): who the cap may count down. On the list, idle, its own
    /// account full, one free to go to, not stopped by the person, not counted down already.
    #[test]
    fn the_cap_counts_down_only_a_seat_that_could_go() {
        let mut b = Book {
            accounts: vec![acct("claude:a", "A")],
            ..Default::default()
        };
        b.limits
            .insert("claude:first".into(), Limit { until: 9000 });
        b.waiting.insert("s1".into(), 50);
        let at_first = |_: &str, _: &str| "claude:first".to_owned();
        let live = |busy| {
            vec![
                ("s1".to_owned(), "claude".to_owned(), busy),
                ("s_idle".to_owned(), "claude".to_owned(), false),
            ]
        };
        let may = |b: &Book, busy: bool, can: &[String]| {
            cap_may(b, &live(busy), can, 100, &at_first, &|_| true)
        };
        assert_eq!(
            may(&b, false, &[]),
            ["s1"],
            "reason: cap_for_the_wrong_seat"
        );
        assert!(may(&b, true, &[]).is_empty(), "reason: cap_in_a_turn");
        assert!(
            may(&b, false, &["s1".to_owned()]).is_empty(),
            "reason: two_countdowns"
        );
        let mut held = b.clone();
        held.relay_held.insert("s1".into(), 60);
        assert!(
            may(&held, false, &[]).is_empty(),
            "reason: cap_after_a_stop"
        );
        assert!(held_on_the_list(&held, "s1"), "reason: stop_forgotten");
        held.relay_held.insert("s1".into(), 49);
        assert!(!held_on_the_list(&held, "s1"), "reason: old_stop_holds");
        // a stop from before it came on the list: the pass relays it, so the cap counts it
        // (aeb5c r46 L5: it would wait for its background work with no end)
        assert_eq!(may(&held, false, &[]), ["s1"], "reason: old_stop_holds");
        assert!(!held_on_the_list(&b, "s1") && !held_on_the_list(&held, "s_idle"));
        b.limits.insert("claude:a".into(), Limit { until: 9000 });
        assert!(may(&b, false, &[]).is_empty(), "reason: cap_to_nothing");
    }

    /// r3 §2.4: the person's answer to the cap's countdown: now is one force by the person, with
    /// the wait's own start; a stop ends the wait.
    #[test]
    fn the_person_answers_the_caps_countdown() {
        use crate::relay_wait as rw;
        let s = "seat_cap_answer";
        let put = || {
            let w = rw::Work::default();
            rw::note(&mut rw::waits(), s, "a", rw::BACKGROUND, w, 7);
            rw::counts().insert(s.to_owned(), 8);
        };
        put();
        cap_chosen(s, true);
        let f = rw::force_taken(s, now());
        assert!(
            f.is_some_and(|f| f.by == "person" && f.since == 7) && !rw::counts().contains_key(s),
            "reason: now_waited"
        );
        put();
        book_moves().lock().unwrap().insert(s.to_owned());
        cap_chosen(s, false);
        assert!(
            !rw::counts().contains_key(s) && !rw::waits().contains_key(s),
            "reason: stop_not_taken"
        );
        // afb95 r46 L2: once the stop is over it is counted down, not moved at once
        assert!(!book_moved(s), "reason: moved_with_no_countdown");
        let long_after = now() + rw::CARRIED_AFTER_S;
        let due = rw::carried().due(long_after, &|_| true);
        assert!(due.contains(s), "reason: stopped_seat_not_counted_down");
        rw::carried().goes(s);
        assert!(
            rw::force_taken(s, now()).is_none(),
            "reason: stop_is_a_force"
        );
    }

    /// afb95 r46 L1, N1: work of the seat's own since a text; a turn that only failed on its
    /// account's limit is none.
    #[test]
    fn a_turn_that_only_hit_the_limit_is_no_work() {
        let seen = |typed: &str, ended: &str| crate::relay_wait::Seen {
            typed: (!typed.is_empty()).then(|| typed.to_owned()),
            ended: (!ended.is_empty()).then(|| ended.to_owned()),
        };
        let (t1, t2, t3) = (
            "2026-12-19T01:00:00.100Z",
            "2026-12-19T02:00:00.100Z",
            "2026-12-19T02:00:20.100Z",
        );
        let (a, b) = (seen(t1, ""), seen(t2, ""));
        assert!(!worked_since(&a, &a, None), "reason: same_text_is_new_work");
        assert!(worked_since(&a, &b, None), "reason: new_work_stopped_early");
        assert!(
            worked_since(&a, &seen(t3, ""), Some(t2)),
            "reason: new_work_stopped_early"
        );
        assert!(
            !worked_since(&a, &b, Some(t3)),
            "reason: letters_hold_it_forever"
        );
        assert!(!worked_since(&seen("", ""), &seen("", ""), None));
        // afb95 r5 L4: it worked long and met the limit at its end
        let late = "2026-12-19T02:01:01.100Z";
        assert!(
            worked_since(&a, &b, Some(late)),
            "reason: long_turn_taken_for_none"
        );
        // afb95 r5 L5: a turn the program began by itself, with no text written to it
        assert!(
            worked_since(&b, &seen(t2, late), Some(t3)),
            "reason: own_turn_not_seen"
        );
        assert!(!worked_since(&seen(t2, late), &seen(t2, late), None));
        // and where that end comes from: any turn's, but one that failed on the limit
        let s = "seat_turns_went";
        turn_ended(s, Some("You've hit your limit · resets 3am"));
        assert_eq!(turn_went_at(s), None, "reason: letters_hold_it_forever");
        turn_ended(s, None);
        let at = turn_went_at(s);
        assert!(at.is_some(), "reason: own_turn_not_seen");
        turn_ended(s, Some("You've hit your limit · resets 3am"));
        assert_eq!(turn_went_at(s), at, "reason: letters_hold_it_forever");
    }

    /// aeb5c r5 L1: a force that did not end in a move has one event, with its reason.
    #[test]
    fn a_force_that_did_not_move_the_seat_is_always_said() {
        use crate::relay_wait as rw;
        for why in ["seat_busy", "relayed_recently", rw::BACKGROUND] {
            assert_eq!(
                after_try(why, false, false, false),
                None,
                "reason: said_twice"
            );
        }
        assert_eq!(
            after_try("stop_unconfirmed", false, true, false),
            Some(TrySaid::Failed),
            "reason: used_force_not_said"
        );
        assert_eq!(
            after_try("procs_unread", false, true, false),
            Some(TrySaid::Noted),
            "reason: used_force_not_said"
        );
        for (back, spent) in [(true, false), (false, true)] {
            assert_eq!(
                after_try(rw::HELD, back, spent, false),
                Some(TrySaid::Stopped),
                "reason: used_force_not_said"
            );
        }
        // a refused start said so itself; a book move that comes off the list is said there
        assert_eq!(after_try("restart_refused", false, true, false), None);
        assert_eq!(
            after_try("stop_unconfirmed", false, true, true),
            None,
            "reason: said_twice"
        );
        // it did not come to the stop: it waits, unless it is off the list
        for why in ["seat_busy", rw::BACKGROUND] {
            assert_eq!(
                after_try(why, true, false, false),
                Some(TrySaid::Waits),
                "reason: did_not_go_not_said"
            );
        }
        assert_eq!(after_try("no_longer_waits", true, false, false), None);
        assert_eq!(
            after_try("relayed_recently", true, false, true),
            None,
            "reason: waits_off_the_list"
        );
    }

    /// 9ad07 12-19 (afb95 M1, aeb5c L2): a seat that comes off the list takes its force along.
    #[test]
    fn a_failed_move_leaves_no_force() {
        use crate::relay_wait as rw;
        let s = "seat_failed_force";
        let f = || rw::Force {
            by: "cap",
            why: rw::BACKGROUND,
            since: 1,
            at: now(),
            seen: Default::default(),
        };
        for mark in [true, false] {
            rw::force(s, f());
            if mark {
                book_moves().lock().unwrap().insert(s.to_owned());
            }
            assert_eq!(move_failed(s), mark);
            assert!(!rw::forced(s, now()), "reason: stopped_with_no_countdown");
        }
        failed_moves().lock().unwrap().remove(s);
        let src = include_str!("account_relay.rs").replace("\r\n", "\n");
        let code = &src[..src.find("\nmod tests {").unwrap()];
        let drops = concat!("relay_wait::force_", "dropped(");
        for (head, from) in [
            ("fn end_waits(", "for (seat, outcome) in ended {"),
            ("fn wait_moved(", "&str) {"),
        ] {
            let b = &code[code.find(head).unwrap()..];
            let b = &b[..b.find("\n}\n").unwrap()];
            assert!(
                b[b.find(from).unwrap()..].contains(drops),
                "reason: stopped_with_no_countdown"
            );
        }
    }

    /// r3 §2.5 the order: in a forced stop whether the seat is in a turn is the last thing read,
    /// with nothing awaited between it and the stop but the refusal's own way out; a relay
    /// stopped by the person is not tried; the force stands for a handoff that ran out.
    #[test]
    fn a_forced_stop_reads_the_turn_last() {
        let src = include_str!("account_relay.rs").replace("\r\n", "\n");
        let code = &src[..src.find("\nmod tests {").unwrap()];
        let body = |head: &str| {
            let b = &code[code.find(head).unwrap()..];
            b[..b.find("\n}\n").unwrap()].to_owned()
        };
        let stop = body("async fn stop_forced(");
        let at = |n: &str| {
            stop.find(n)
                .unwrap_or_else(|| panic!("reason: turn_not_last {n}"))
        };
        let (work, turn) = (
            at(concat!("seat_work(st, ", "seat_id).await?")),
            at("in_turn("),
        );
        let (ask, go) = (
            at("may_stop(&f, look.wait, held, in_turn)"),
            at("stop_running("),
        );
        assert!(
            work < turn && turn < ask && ask < go,
            "reason: turn_not_last"
        );
        assert_eq!(
            stop[turn..go].matches(".await").count(),
            1,
            "reason: turn_not_last"
        );
        assert!(
            stop[turn..ask].contains(concat!("|| worked_", "since(\n")),
            "reason: new_work_stopped_early"
        );
        assert!(
            stop[ask..go].contains(concat!("look.wait, look.work, ", "true).await {")),
            "reason: refused_stop_not_said"
        );
        let pass = body("pub fn ensure_started(");
        let in_pass = |n: &str| {
            pass.find(n)
                .unwrap_or_else(|| panic!("reason: did_not_go_not_said {n}"))
        };
        let (began, tried, spent) = (
            in_pass(concat!("let began = ", "now();")),
            in_pass("relay_one(&st, &home, &seat)"),
            in_pass(concat!("let spent = crate::relay_wait::", "spent(&seat);")),
        );
        let (back, say) = (
            in_pass(concat!(
                "relay_wait::not_",
                "gone(&mut w, &seat, began, now())"
            )),
            in_pass(concat!(
                "if let Some(say) = after_",
                "try(why, back, spent, mark) {"
            )),
        );
        let letter = pass
            .find(concat!("if letter ", "{\n"))
            .expect("reason: waiting_letter_ends_the_wait");
        let off = in_pass("if move_failed(&seat) {");
        assert!(
            began < tried
                && tried < spent
                && spent < back
                && back < say
                && pass[say..]
                    .lines()
                    .nth(1)
                    .unwrap()
                    .trim()
                    .starts_with("try_said("),
            "reason: did_not_go_not_said"
        );
        assert!(
            say < letter
                && letter < off
                && pass[letter..].lines().nth(1).unwrap().trim() == "continue;",
            "reason: waiting_letter_ends_the_wait"
        );
        let one = body("async fn relay_one(");
        let held = one
            .find(concat!("if held_on_the_", "list(&book, seat_id) {"))
            .expect("reason: relayed_against_the_person");
        let freed = one.find("resume_freed(st, seat_id).await").unwrap();
        assert!(
            freed < held && held < one.find("relay_rejoin(st,").unwrap(),
            "reason: relayed_against_the_person"
        );
        assert!(
            one.contains(concat!(
                "relay_wait::for",
                "ced(seat_id, t) && !st.sessions"
            )),
            "reason: cap_needs_a_handoff"
        );
    }

    /// 9ad07 q_e7fcfb32 ③: a seat that moved does not move back when its old account frees,
    /// while its own account is not full.
    #[test]
    fn a_seat_that_moved_does_not_move_back_when_the_old_account_frees() {
        let mut b = Book {
            accounts: vec![acct("claude:a", "A")],
            ..Default::default()
        };
        b.limits.insert("claude:first".into(), Limit { until: 500 });
        let on_a = |_: &str, _: &str| "claude:a".to_owned();
        let live = vec![("s1".to_owned(), "claude".to_owned(), false)];
        assert!(
            seats_to_move(&b, &live, 600, &on_a, &|_| true).is_empty(),
            "reason: ping_pong"
        );
        assert!(seats_to_move(&b, &live, 100, &on_a, &|_| true).is_empty());
    }

    /// 9ad07 q_f75c7f9b (Andy 21:40): ten full seats and three free accounts all move in one look
    /// and are shared out (the running seats counted); ten seats and one free account all go to it.
    #[test]
    fn full_seats_are_shared_out_over_the_free_accounts() {
        let three: Vec<String> = ["claude:a", "claude:b", "claude:c"]
            .iter()
            .map(|x| x.to_string())
            .collect();
        let seats: Vec<(String, Vec<String>)> =
            (0..10).map(|i| (format!("s{i}"), three.clone())).collect();
        let mut running = BTreeMap::new();
        running.insert("claude:a".to_owned(), 2usize);
        let given = share_out(&seats, &running);
        assert_eq!(given.len(), 10, "reason: a_seat_left_behind");
        let count = |id: &str| given.values().filter(|v| *v == id).count();
        // 2 already on a: 12 in all over three accounts, 4 each
        assert_eq!(
            (count("claude:a"), count("claude:b"), count("claude:c")),
            (2, 4, 4),
            "reason: not_spread"
        );
        let one = vec!["claude:a".to_owned()];
        let seats: Vec<(String, Vec<String>)> =
            (0..10).map(|i| (format!("s{i}"), one.clone())).collect();
        let given = share_out(&seats, &BTreeMap::new());
        assert_eq!(given.len(), 10, "reason: one_account_not_taken_by_all");
        assert!(given.values().all(|v| v == "claude:a"));
    }

    /// 9ad07 (after 2d52bc2a): the account a seat was given goes while it is still free; when it
    /// filled meanwhile, the next free one is taken, and what relay_pick says (the relay event's
    /// to_label) is the account really used.
    #[test]
    fn the_relay_says_the_account_really_used() {
        let t = tempfile::tempdir().unwrap();
        with_book(t.path(), |b| {
            b.accounts = vec![acct("codex:a", "第二組"), acct("codex:b", "第三組")];
            b.limits.insert("codex:first".into(), Limit { until: 9000 });
        })
        .unwrap();
        targets()
            .lock()
            .unwrap()
            .insert("s_given".into(), "codex:b".into());
        let got = relay_pick(t.path(), "s_given", "codex", RelayHow::Rejoined, 5000);
        assert_eq!(
            got.map(|(_, to, _)| to),
            Some("第三組".to_owned()),
            "reason: given_account_not_taken"
        );
        // given b, but b filled meanwhile: the next free one, and that is what is said
        with_book(t.path(), |b| {
            b.limits.insert("codex:b".into(), Limit { until: 9000 });
        })
        .unwrap();
        targets()
            .lock()
            .unwrap()
            .insert("s_full".into(), "codex:b".into());
        let got = relay_pick(t.path(), "s_full", "codex", RelayHow::Rejoined, 5000);
        assert_eq!(
            got.map(|(_, to, _)| to),
            Some("第二組".to_owned()),
            "reason: full_given_account_said"
        );
    }

    // ---- Andy 12-22: a seat whose account stops goes on by itself ----

    /// The words of an account whose payment is past due, as the program printed them (Andy's
    /// screenshot 12-22; the end of the sentence was covered).
    const PAST_DUE: &str = "Claude Code can't use your Claude subscription, usually because a payment is past due \u{b7} Pay or renew at https://claude.ai/settings/billing";

    fn key_acct(id: &str) -> Account {
        Account {
            method: "api_key".into(),
            family: id.split(':').next().unwrap().into(),
            ..acct(id, id)
        }
    }

    fn sub_acct(id: &str) -> Account {
        Account {
            family: id.split(':').next().unwrap().into(),
            ..acct(id, id)
        }
    }

    fn safe_meta() -> aib_store::SeatMeta {
        aib_store::SeatMeta {
            seat_id: "s".into(),
            provider: "claude".into(),
            role: None,
            cwd: "/nowhere".into(),
            model: None,
            model_pinned: false,
            resume_id: Some("conv-1".into()),
            project_uid: None,
            persona_uid: None,
            brain_route: None,
            updated_at: String::new(),
            mode: Some("safe".into()),
            axis_id: None,
            cabin: None,
        }
    }

    /// Resting a seat while aibd moves it keeps it stopped; a seat not moved is not marked.
    #[test]
    fn a_seat_rested_while_it_is_moved_stays_stopped() {
        let (moved, other) = ("seat_rested_in_a_move", "seat_rested_not_moved");
        let moving = Moving::begins(moved);
        person_stops_moving(moved);
        person_stops_moving(other);
        assert!(
            stopped_while_moving(moved),
            "reason: started_after_its_rest"
        );
        assert!(!person_stopped(other), "reason: any_seat_marked");
        drop(moving);
        seat_starts(moved);
        assert!(!person_stopped(moved));
        let src = include_str!("ghost_act.rs");
        assert_eq!(src.matches("person_stops_moving(").count(), 2);
    }

    /// A limit on stderr never shortens the one the turn's own result said, nor marks the
    /// account its seat was moved to, and a refused login there is none.
    #[test]
    fn a_limit_on_stderr_shortens_none_and_marks_no_other_account() {
        let t = 1_000;
        let mut b = Book::default();
        let line = "npm error 429 Too Many Requests";
        let by = "agy:first";
        let until = |b: &Book, on, t| stderr_said(b, by, on, line, t).and_then(|q| limit_of(&q, t));
        assert_eq!(until(&b, Some(by), t), Some(t + GUESS_S));
        assert_eq!(
            until(&b, Some("agy:b"), t),
            None,
            "reason: another_account_marked"
        );
        let far = t + 400_000;
        b.limits.insert(by.to_owned(), Limit { until: far });
        assert_eq!(
            until(&b, Some(by), t),
            Some(far),
            "reason: said_time_shortened"
        );
        // another seat of that account waits for it too, and goes on when it frees
        let q = stderr_said(&b, by, Some(by), line, t).unwrap();
        assert!(reading_in_book(&mut b, by, "s2", &q, t));
        assert!(b.waiting.contains_key("s2"), "reason: seat_not_waiting");
        assert_eq!(until(&b, Some(by), far), Some(far + GUESS_S));
        assert!(stderr_limit(line));
        assert!(!stderr_limit("authentication_failed"));
        assert!(!stderr_limit("npm notice done"));
    }

    /// What each brand's own program says of a used-up account lets its seat go on at once, the
    /// second and the third seat as the first: on the result line, or on a line before an empty
    /// result. A turn that went well, and the next turn, take none of it.
    #[test]
    fn every_brands_words_of_a_used_up_account_let_its_seats_go_on() {
        own_home();
        let agy = "RESOURCE_EXHAUSTED (code 429): Individual quota reached. Please upgrade your \
                   subscription to increase your limits. Resets in 118h1m6s.";
        let copilot = r#"402 {"error":{"message":"You have no quota","code":"quota_exceeded"}}"#;
        let on = |seat: &str, id: &str| {
            running().lock().unwrap().insert(seat.into(), id.into());
        };
        for (n, (fam, line)) in [
            (
                "codex",
                "You\u{2019}ve hit your usage limit. Try again at Dec 7th, 2026 10:03 AM.",
            ),
            (
                "codex",
                "Your workspace is out of credits. Ask your workspace owner to refill in order to continue.",
            ),
            ("agy", agy),
            ("copilot", copilot),
            ("copilot", "Quota exceeded. Upgrade to increase your limit:"),
            (
                "grok",
                "You've reached your free Grok Build usage limit for now",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            assert!(is_rate_limit_line(line), "reason: account_not_marked {line}");
            for k in 1..=3 {
                let seat = format!("seat_used_up_{n}_{k}");
                let failed = || limit_failed_at(&seat).is_some();
                on(&seat, &first_id(fam));
                turn_ended(&seat, Some(line));
                assert!(failed(), "reason: seat_waits_in_vain {line}");
                crate::relay_wait::carried().left(&seat);
                turn_ended(&seat, None);
                assert!(!failed());
                assert!(
                    !crate::relay_wait::carried().due(now(), &|_| true).contains(&seat),
                    "reason: moved_after_a_turn_that_went_well"
                );
                // said on a line of its own, then an empty result
                saw_rate_limit(Some(&seat), fam, line);
                saw_rate_limit(Some(&seat), fam, "HTTP 429 Too Many Requests");
                turn_ended(&seat, Some(""));
                assert!(failed(), "reason: words_before_the_result_lost {line}");
                // a refused payment said before an empty result is no used-up account, and counts
                saw_rate_limit(Some(&seat), fam, "HTTP 402: status 402");
                turn_ended(&seat, Some(""));
                assert!(failed(), "reason: words_before_the_result_lost {fam} 402");
                // words before a result that says less
                saw_rate_limit(Some(&seat), fam, line);
                turn_ended(&seat, Some("HTTP 429 Too Many Requests"));
                assert!(failed(), "reason: words_before_the_result_lost {line}");
                // the next turn fails on something else
                turn_ended(&seat, Some(""));
                assert!(!failed(), "reason: an_old_turns_words_count");
                saw_rate_limit(Some(&seat), fam, line);
                turn_begins(&seat);
                turn_ended(&seat, Some(""));
                assert!(!failed(), "reason: an_old_turns_words_count");
            }
        }
        assert!(
            include_str!("turn_wire.rs").contains(concat!("account_relay::turn_", "begins(seat);")),
            "reason: an_old_turns_words_count"
        );
        // agy says how long: no hour is guessed in its place
        assert_eq!(
            limit_of(&limit_said(agy, 1_000), 1_000),
            Some(1_000 + 118 * 3600 + 66),
            "reason: agys_time_not_read"
        );
    }

    /// A short refusal is waited out by a brand that begins anew elsewhere, but not on an
    /// account known to be full for hours; its known end stays.
    #[test]
    fn a_second_seat_refused_shortly_on_a_full_account_goes_on() {
        let (d, t) = (tempfile::tempdir().unwrap(), 1_000_000);
        let short = "HTTP 429 Too Many Requests";
        let ends = |id: &str, s: &str| ends_the_stay(Some(d.path()), Some(id), s, t);
        for fam in ["codex", "grok", "copilot", "agy"] {
            let id = first_id(fam);
            let refused = |seat: &str| {
                with_book(d.path(), |b| {
                    reading_in_book(b, &id, seat, &limit_said(short, t), t)
                })
                .unwrap();
            };
            refused("s1");
            assert!(!ends(&id, short), "reason: short_refusal_moves_the_seat");
            let far = t + 400_000;
            with_book(d.path(), |b| {
                b.limits.insert(id.clone(), Limit { until: far })
            })
            .unwrap();
            refused("s2");
            assert_eq!(
                read_book(d.path()).limits[&id].until,
                far,
                "reason: known_end_shortened"
            );
            assert!(ends(&id, short), "reason: second_seat_waits_in_vain");
            // agy's own limit line with no time keeps it too
            let line = crate::agy_wire::quota_line("RESOURCE_EXHAUSTED (code 429)", t).unwrap();
            let (_, q) = crate::usage::quota_of(&serde_json::from_str(&line).unwrap()).unwrap();
            with_book(d.path(), |b| reading_in_book(b, &id, "s3", &q, t)).unwrap();
            assert_eq!(
                read_book(d.path()).limits[&id].until,
                far,
                "reason: known_end_shortened"
            );
            // a login refused once is no limit, whatever the account's
            assert!(!ends(&id, "invalid x-api-key"));
            assert!(ends(&id, "HTTP 402: status 402"));
        }
        assert!(ends("claude:first", short));
        assert!(!ends("claude:first", "API Error: 529 Overloaded."));
    }

    /// A brand that begins a new conversation elsewhere is counted down first, so its person can
    /// stop the move; a chain never goes back to an account that refused the seat in it.
    #[test]
    fn a_move_to_a_new_conversation_is_counted_down_first() {
        for fam in ["codex", "grok", "copilot", "agy"] {
            assert!(
                counts_down_first(fam, false),
                "reason: moved_with_no_warning"
            );
            assert!(!counts_down_first(fam, true), "reason: counted_down_again");
        }
        // aibd just started: only what it found on the list waits for the first readings
        let mut c = crate::relay_wait::Carried::found(["old".to_owned()].into(), 100);
        c.left("refused");
        assert_eq!(
            c.due(101, &|_| true),
            ["refused".to_owned()].into(),
            "reason: refused_seat_waits_for_the_start"
        );
        assert_eq!(
            c.due(100 + crate::relay_wait::CARRIED_AFTER_S, &|_| true)
                .len(),
            2
        );
        assert!(!counts_down_first("claude", false));
        let src = include_str!("account_relay.rs");
        let one = &src[src.find("async fn relay_one(").unwrap()..];
        let one = &one[..one.find("\n}\n").unwrap()];
        let (judged, counted, goes) = (
            one.find("waits.ready_in(").unwrap(),
            one.find(concat!("stuck && counts_down_", "first(fam, asked)"))
                .unwrap(),
            one.find("relay_rejoin(").unwrap(),
        );
        assert!(
            judged < counted && counted < goes && one.contains("carried().left(seat_id)"),
            "reason: moved_with_no_warning"
        );
        // its last move failed: it stays on the list, to be told when its account frees
        assert!(src.contains(concat!("if !stays_", "listed(&seat) {")));
        for (seat, fam, stays) in [("s_lst_g", "grok", true), ("s_lst_c", "claude", false)] {
            running().lock().unwrap().insert(seat.into(), first_id(fam));
            assert!(!stays_listed(seat));
            refused_moves().lock().unwrap().insert(seat.into());
            assert_eq!(stays_listed(seat), stays, "reason: refused_seat_forgotten");
            assert_eq!(
                crate::relay_wait::carried()
                    .due(now(), &|_| true)
                    .contains(seat),
                stays,
                "reason: never_counted_down_again"
            );
            refused_moves().lock().unwrap().insert(seat.into());
            let _ = book_move_done(seat);
            assert!(!stays_listed(seat), "reason: an_old_move_counts");
        }

        let meta = |provider: &str, mode: &str| aib_store::SeatMeta {
            provider: provider.into(),
            mode: Some(mode.into()),
            ..safe_meta()
        };
        for (mode, input, may) in [
            ("safe", false, true),
            ("dgrs", true, true),
            ("dgrs", false, false),
            ("host", true, false),
        ] {
            assert_eq!(
                may_be_moved(&meta("grok", mode), input),
                may,
                "reason: counted_down_for_nothing {mode}"
            );
            assert!(may_be_moved(&meta("claude", mode), input));
        }
        let go = &src[src.find("async fn relay_go(").unwrap()..];
        let go = &go[..go.find("\n}\n").unwrap()];
        assert!(
            go.contains(concat!("= book_move_", "done(seat_id);")),
            "reason: an_old_countdown_counts"
        );

        let t = tempfile::tempdir().unwrap();
        with_book(t.path(), |b| {
            b.accounts = vec![acct("grok:a", "A"), acct("grok:b", "B")];
            b.seats.insert("s_chain".into(), "grok:a".into());
        })
        .unwrap();
        chain_picked(t.path(), "s_chain", "grok:first", "grok:a");
        chain_saw_limit(t.path(), "s_chain", "grok:a");
        targets()
            .lock()
            .unwrap()
            .insert("s_chain".into(), "grok:first".into());
        let got = relay_pick(t.path(), "s_chain", "grok", RelayHow::Rejoined, 5_000);
        assert_eq!(
            got.map(|(_, to, _)| to),
            Some("B".to_owned()),
            "reason: went_back_to_one_that_refused_it"
        );
    }

    /// An idle seat of a brand that begins anew keeps its conversation through a limit that is
    /// over within the hour; one refused itself, or on an account full for longer, moves.
    #[test]
    fn an_idle_seat_waits_out_a_short_limit() {
        let t = 1_000_000;
        for (fam, waits) in [
            ("claude", false),
            ("codex", true),
            ("grok", true),
            ("copilot", true),
            ("agy", true),
        ] {
            let id = first_id(fam);
            let mut b = Book {
                accounts: vec![acct(&format!("{fam}:b"), "B")],
                ..Default::default()
            };
            let live = [("idle".to_owned(), fam.to_owned(), false)];
            let on = |_: &str, _: &str| first_id(fam);
            let moves = |b: &Book, carried: &[&str]| {
                let c = carried.iter().map(|s| (*s).to_owned()).collect();
                !seats_movable(b, &c, &live, t, &on, &|_| true).is_empty()
            };
            let q = limit_said("HTTP 429 Too Many Requests", t);
            reading_in_book(&mut b, &id, "refused", &q, t);
            assert_eq!(
                moves(&b, &[]),
                !waits,
                "reason: idle_seat_moved_by_one_429 {fam}"
            );
            assert!(moves(&b, &["idle"]), "reason: refused_seat_left {fam}");
            let failed = |s: &str| s == "failed";
            let too = |b: &Book, seat: &str| {
                let live = [(seat.to_owned(), fam.to_owned(), false)];
                let goes = |s: &str| s == "goes";
                !counted_too(b, &live, t, &on, &failed, &goes).is_empty()
            };
            assert!(!too(&b, "idle") && !too(&b, "refused"));
            // refused while the plugin was off: on no list, and nothing else tells it to go on
            assert_eq!(
                too(&b, "failed"),
                waits,
                "reason: refused_while_off_left {fam}"
            );
            let mut off = b.clone();
            off.limits.clear();
            let by = Disabled {
                at: t,
                by: "owner".into(),
                lease_left: Vec::new(),
            };
            off.disabled.insert(id.clone(), by);
            assert!(moves(&off, &[]), "reason: seat_left_on_a_disabled_account");
            b.limits.insert(id, Limit { until: t + 90_000 });
            assert!(moves(&b, &[]), "reason: idle_seat_left {fam}");
            // it waited out a 429, and then the account was found to be full for a day
            assert_eq!(too(&b, "refused"), waits, "reason: waits_for_a_day {fam}");
            b.waiting.insert("goes".into(), t);
            assert!(!too(&b, "goes"), "reason: counted_down_over_and_over");
            b.waiting.insert("failed".into(), t);
            assert!(!too(&b, "failed"), "reason: counted_twice");
        }
    }

    /// An account that says "used up" with no time is tried an hour later, and then not every
    /// hour: its seats would go round their accounts in new conversations all day.
    #[test]
    fn a_used_up_account_with_no_time_is_not_tried_every_hour() {
        let (t, line) = (1_000_000, "402 You have no quota");
        let mut b = Book::default();
        let refused = |b: &mut Book, line: &str, t: u64| {
            reading_in_book(b, "copilot:first", "s", &limit_said(line, t), t);
            b.limits["copilot:first"].until - t
        };
        assert_eq!(refused(&mut b, line, t), GUESS_S);
        // the same turn says it again
        assert_eq!(refused(&mut b, line, t + 5), GUESS_S);
        let t = t + GUESS_S + 60;
        assert_eq!(
            refused(&mut b, line, t),
            TROUBLE_RETRY_S,
            "reason: tried_every_hour"
        );
        assert_eq!(refused(&mut b, line, t + 5), TROUBLE_RETRY_S - 5);
        // a reading that frees it in between, or one with no time first, changes nothing
        let t = t + TROUBLE_RETRY_S + 60;
        b.limits.clear();
        assert_eq!(refused(&mut b, "HTTP 429", t), GUESS_S);
        assert_eq!(
            refused(&mut b, line, t),
            TROUBLE_RETRY_S,
            "reason: tried_every_hour"
        );
        // long after it is a new limit; a bare 429 before it does not count
        let t = t + 9 * GUESS_S;
        assert_eq!(refused(&mut b, "HTTP 429", t), GUESS_S);
        assert_eq!(refused(&mut b, line, t + GUESS_S + 60), GUESS_S);
        // its owner signs in again: tried at once; an end that was named stands
        let id = "copilot:first";
        tried_anew(&mut b, id);
        assert!(!b.limits.contains_key(id), "reason: held_after_signing_in");
        let named = t + 400_000;
        b.limits.insert(id.into(), Limit { until: named });
        refused(&mut b, line, t);
        tried_anew(&mut b, id);
        assert_eq!(
            b.limits.get(id).map(|l| l.until),
            Some(named),
            "reason: named_end_dropped"
        );
        // named in between, two hours off: it stands too
        b.said_used_up.insert(id.into(), t - 60);
        b.limits.insert(id.into(), Limit { until: t + 7200 });
        assert_eq!(refused(&mut b, line, t), 7200, "reason: named_end_dropped");
        // own words on stderr count though a limit stands already
        b.limits.insert(id.into(), Limit { until: t + 9 });
        let q = stderr_said(&b, id, Some(id), line, t).unwrap();
        assert!(q["used_up"] == true, "reason: own_words_on_stderr_lost");
    }

    /// On stderr a tool prints too: only the brand's own words let the seat go on at once.
    #[test]
    fn a_tools_words_on_stderr_never_move_a_seat() {
        own_home();
        let seat = "seat_stderr_words";
        let goes = |fam: &str, line: &str| {
            running().lock().unwrap().insert(seat.into(), first_id(fam));
            turn_ended(seat, None);
            saw_rate_limit_stderr(Some(seat), fam, Some(&first_id(fam)), line);
            let late = limit_failed_at(seat).is_some();
            turn_ended(seat, Some("exited with error"));
            (late, limit_failed_at(seat).is_some())
        };
        for tools in [
            "npm error 429 Too Many Requests",
            "You exceeded your current quota, please check your plan",
            "402 You have no quota",
        ] {
            assert_eq!(
                goes("grok", tools),
                (false, false),
                "reason: a_tools_words_move_the_seat {tools}"
            );
        }
        for tools in [
            "You exceeded your current quota, please check your plan",
            "usage limit reached, resets 3pm (Asia/Taipei)",
        ] {
            let q = limit_said(stderr_words("copilot", tools), 1_000);
            assert!(
                q["used_up"] == false && limit_end(&q, 1_000) == Some(None),
                "reason: a_tools_words_hold_the_account {q}"
            );
        }
        assert_eq!(
            goes("copilot", "402 You have no quota"),
            (true, true),
            "reason: own_words_on_stderr_lost"
        );
    }

    /// Every line that marks an account counts its seat as stuck, so it never waits for a
    /// handoff it cannot write; an error that is not the account's does neither.
    #[test]
    fn a_line_that_stops_an_account_also_lets_its_seat_go_on() {
        let stuck = |line: &str| {
            let mut m = BTreeMap::new();
            record_turn_end(&mut m, "s", Some(line), "2026-12-22T05:37:23.000Z");
            stuck_at_limit(
                m.get("s").map(String::as_str),
                Some("2026-12-22T05:37:20.000Z"),
                false,
            )
        };
        for line in [
            PAST_DUE,
            "Your payment is past due",
            "API Error: 429 Too Many Requests",
            "invalid x-api-key",
            "authentication_failed",
            "Not logged in \u{b7} Please run /login",
            "insufficient credits",
            "You've hit your weekly limit \u{b7} resets 12pm (Asia/Taipei)",
        ] {
            assert!(
                is_rate_limit_line(line),
                "reason: account_not_marked {line}"
            );
            assert!(stuck(line), "reason: marked_but_waits_for_handoff {line}");
        }
        for line in [
            "API Error: 529 Overloaded. This is a server-side issue",
            "API Error: Connection refused (ECONNREFUSED)",
        ] {
            assert!(
                !is_rate_limit_line(line),
                "reason: other_error_marks {line}"
            );
            assert!(!stuck(line), "reason: other_error_goes_on {line}");
        }
    }

    /// A refused payment or login is no limit: no made-up time, held until a turn goes well, the
    /// owner acts, or the next try; it is not picked meanwhile.
    #[test]
    fn an_account_in_trouble_is_left_alone_and_has_no_recovery_time() {
        assert_eq!(
            trouble_of(PAST_DUE),
            Some(PAYMENT),
            "reason: past_due_not_told"
        );
        assert_eq!(
            trouble_of("Invalid API key \u{b7} Please run /login"),
            Some(LOGIN)
        );
        assert_eq!(
            trouble_of("You've hit your limit \u{b7} resets 3pm (Asia/Taipei)"),
            None,
            "reason: limit_told_as_trouble"
        );
        // a tool's own words, and a limit of something else, are not the account's
        for other in [
            "You are not logged into any GitHub hosts. To log in, run: gh auth login",
            "Context limit reached \u{b7} /compact or /clear to continue",
            "Server is temporarily limiting requests (not your usage limit)",
        ] {
            assert!(
                trouble_of(other).is_none() && !stops_account(other),
                "reason: another_limit_moves_the_seat {other}"
            );
        }
        assert_eq!(
            trouble_of("Not logged in \u{b7} Please run /login"),
            Some(LOGIN)
        );
        let mut b = Book {
            accounts: vec![sub_acct("claude:a")],
            ..Book::default()
        };
        let q = limit_said(PAST_DUE, 1_000);
        assert!(reading_in_book(&mut b, "claude:first", "s", &q, 1_000));
        assert!(b.limits.is_empty(), "reason: trouble_given_a_recovery_time");
        assert!(b.waiting.contains_key("s"), "reason: seat_not_waiting");
        assert_eq!(b.full_why("claude:first", 1_000), "account_payment");
        assert_eq!(b.pick("claude", 1_000), Ok("claude:a".into()));
        assert_eq!(
            b.relay_to("claude", "s", "claude:first", 1_000, |_| true),
            Some("claude:a".into())
        );
        // the same words again change nothing; a reading not at its limit frees it
        assert!(!reading_in_book(&mut b, "claude:first", "s", &q, 1_100));
        assert_eq!(b.trouble["claude:first"].at, 1_000);
        let fine = json!({"windows": [{"name": "five_hour", "used_pct": 10.0}]});
        assert!(reading_in_book(&mut b, "claude:first", "s", &fine, 1_200));
        assert!(b.trouble.is_empty(), "reason: good_reading_kept_trouble");
        // held up to the next try, not a second longer
        reading_in_book(&mut b, "claude:first", "s", &q, 2_000);
        assert!(b.full("claude:first", 2_000 + TROUBLE_RETRY_S - 1));
        assert!(
            !b.full("claude:first", 2_000 + TROUBLE_RETRY_S),
            "reason: never_tried_again"
        );
        // every account held: the soonest try is said
        b.limits.insert("claude:a".into(), Limit { until: 900_000 });
        assert_eq!(b.pick("claude", 2_100), Err(2_000 + TROUBLE_RETRY_S));
        // the owner picks it for a seat: tried again at once
        pin_in_book(&mut b, "s", "claude", &["claude:first".into()]).unwrap();
        assert!(
            !b.full("claude:first", 2_100),
            "reason: owners_choice_did_not_retry"
        );
    }

    /// A relay whose next account is stopped too goes on at once: the judge reads the chain the
    /// pick goes by, not the ten minutes alone.
    #[test]
    fn a_bounced_relay_is_judged_ready_at_once() {
        let mut b = Book {
            accounts: vec![sub_acct("claude:a"), sub_acct("claude:b")],
            ..Book::default()
        };
        b.seats.insert("s".into(), "claude:a".into());
        for id in ["claude:first", "claude:a"] {
            b.limits.insert(id.into(), Limit { until: 9_000 });
        }
        b.relayed.insert("s".into(), 1_000);
        let mut c = Chain::default();
        chain_after_pick(&mut c, "claude:first", "claude:a");
        let ready = |c: &Chain| {
            let look = judged::Look {
                book: &b,
                now: 1_020,
                chain: Some(c),
                usable: &|_| true,
            };
            judged::waits("s", Some(&safe_meta()), &b, 1_020)
                .expect("waits")
                .ready_in(&look, true, 0, true)
                .map(|_| ())
        };
        assert_eq!(
            ready(&c),
            Err("relayed_recently"),
            "reason: ten_minutes_not_kept"
        );
        chain_after_limit(&mut c, "claude:a");
        assert_eq!(ready(&c), Ok(()), "reason: bounced_relay_waits");
    }

    /// The judge sees what the pick will: a seat whose chain has nowhere left to go, or whose
    /// only free account is not usable here, is not stopped.
    #[test]
    fn a_seat_with_nowhere_to_go_is_not_stopped() {
        let mut b = Book {
            accounts: vec![sub_acct("claude:a")],
            ..Book::default()
        };
        b.seats.insert("s".into(), "claude:a".into());
        b.limits.insert("claude:a".into(), Limit { until: 9_000 });
        let mut tried = Chain::default();
        chain_after_pick(&mut tried, "claude:first", "claude:a");
        let ready = |chain: Option<&Chain>, usable: &dyn Fn(&str) -> bool| {
            let look = judged::Look {
                book: &b,
                now: 5_000,
                chain,
                usable,
            };
            judged::waits("s", Some(&safe_meta()), &b, 5_000)
                .expect("waits")
                .ready_in(&look, true, 0, true)
                .map(|_| ())
        };
        assert_eq!(ready(None, &|_| true), Ok(()));
        assert_eq!(
            ready(Some(&tried), &|_| true),
            Err("all_full"),
            "reason: stopped_with_every_account_tried"
        );
        assert_eq!(
            ready(None, &|_| false),
            Err("all_full"),
            "reason: stopped_for_an_unusable_account"
        );
    }

    /// Andy 12-22 「有設上限才自動用」: no pick takes an uncapped key, or one whose spend is not
    /// counted; the seat its owner chose it for may.
    #[test]
    fn a_key_with_no_cap_is_taken_only_where_its_owner_chose_it() {
        let mut b = Book {
            accounts: vec![key_acct("claude:k"), key_acct("codex:k")],
            ..Book::default()
        };
        for f in ["claude", "codex"] {
            b.limits.insert(first_id(f), Limit { until: 9_000 });
        }
        let no_pick = |b: &Book, f: &str| {
            let first = first_id(f);
            assert!(b.pick(f, 100).is_err(), "reason: new_seat_on_key {f}");
            assert!(
                b.pick_for(f, Some("s"), 100, |_| true).is_err(),
                "reason: start_on_key {f}"
            );
            assert_eq!(
                b.relay_to(f, "s", &first, 100, |_| true),
                None,
                "reason: relayed_to_key {f}"
            );
            assert_eq!(
                b.next_after(f, &first, 100),
                None,
                "reason: next_is_key {f}"
            );
            let live = [("s".to_owned(), f.to_owned(), false)];
            assert!(
                seats_to_move(b, &live, 100, &|_, f| first_id(f), &|_| true).is_empty(),
                "reason: idle_seat_moved_to_key {f}"
            );
        };
        no_pick(&b, "claude");
        no_pick(&b, "codex");
        assert_eq!(b.not_auto("claude:k"), Some(KEY_NO_CAP));
        assert_eq!(b.not_auto("claude:first"), None);
        // a cap: claude's is counted and is taken; codex's never says a cost, so a cap on it
        // stops nothing
        for id in ["claude:k", "codex:k"] {
            b.key_caps_usd.insert(id.into(), 5.0);
        }
        assert_eq!(b.pick("claude", 100), Ok("claude:k".into()));
        assert_eq!(
            b.relay_to("claude", "s", "claude:first", 100, |_| true),
            Some("claude:k".into()),
            "reason: capped_key_not_taken"
        );
        assert_eq!(b.not_auto("codex:k"), Some(KEY_NOT_COUNTED));
        no_pick(&b, "codex");
        // a cap that is none
        b.key_caps_usd.insert("claude:k".into(), 0.0);
        no_pick(&b, "claude");
        // the owner chose it for this seat, and for no other
        pin_in_book(&mut b, "s", "claude", &["claude:k".into()]).unwrap();
        assert_eq!(
            b.pick_for("claude", Some("s"), 100, |_| true),
            Ok("claude:k".into()),
            "reason: owners_choice_refused"
        );
        assert!(
            b.pick_for("claude", Some("other"), 100, |_| true).is_err(),
            "reason: one_seats_choice_used_for_another"
        );
        assert!(b.pick("claude", 100).is_err());
    }

    /// A seat found on an uncapped key: it goes to a free account at its next start, and stays
    /// when none is free (aibd stops no seat for this).
    #[test]
    fn a_seat_already_on_an_uncapped_key_leaves_it_at_a_start_and_is_not_stopped() {
        let mut b = Book {
            accounts: vec![key_acct("claude:k"), sub_acct("claude:a")],
            ..Book::default()
        };
        b.seats.insert("s".into(), "claude:k".into());
        for id in ["claude:first", "claude:a"] {
            b.limits.insert(id.into(), Limit { until: 9_000 });
        }
        assert!(!start_in_book(&mut b, "s", "claude", 100, true, |_| true));
        assert_eq!(b.seats["s"], "claude:k", "reason: seat_stopped_for_the_key");
        assert!(start_in_book(&mut b, "s", "claude", 9_001, true, |_| true));
        assert_ne!(b.seats["s"], "claude:k", "reason: stays_on_the_key");
        // chosen by its owner: it stays
        b.seats.insert("s".into(), "claude:k".into());
        pin_in_book(&mut b, "s", "claude", &["claude:k".into()]).unwrap();
        assert!(!start_in_book(&mut b, "s", "claude", 9_001, true, |_| true));
        assert_eq!(b.seats["s"], "claude:k");
    }

    /// Seats that move are shared out over accounts of one kind: a paid key is no equal of a
    /// free subscription; the account an owner chose goes alone.
    #[test]
    fn moving_seats_are_not_spread_onto_a_paid_key() {
        let mut b = Book {
            accounts: vec![
                key_acct("claude:k"),
                sub_acct("claude:a"),
                sub_acct("claude:b"),
            ],
            ..Book::default()
        };
        b.key_caps_usd.insert("claude:k".into(), 5.0);
        b.limits
            .insert("claude:first".into(), Limit { until: 9_000 });
        let order = ["claude:first", "claude:a", "claude:k", "claude:b"];
        b.order
            .insert("claude".into(), order.map(str::to_owned).to_vec());
        let free = |b: &Book| b.free_for("claude", "s", "claude:first", 100, &|_| true);
        assert_eq!(
            free(&b),
            ["claude:a", "claude:b"],
            "reason: key_shared_with_subscriptions"
        );
        for id in ["claude:a", "claude:b"] {
            b.limits.insert(id.into(), Limit { until: 9_000 });
        }
        assert_eq!(free(&b), ["claude:k"], "reason: capped_key_never_used");
        b.limits.remove("claude:a");
        b.limits.remove("claude:b");
        pin_in_book(&mut b, "s", "claude", &["claude:b".into()]).unwrap();
        assert_eq!(free(&b), ["claude:b"], "reason: chosen_account_not_first");
    }

    /// The plugin off: a chosen account the seat is not on is only kept, and the list says why
    /// nothing is relayed, as a code; on the chosen account at its limit no other is in use.
    #[test]
    fn the_list_says_what_the_plugin_off_does_not_do() {
        let t = tempfile::tempdir().unwrap();
        let mut b = Book {
            accounts: vec![sub_acct("claude:a"), key_acct("claude:k")],
            ..Book::default()
        };
        b.seat_order.insert("s1".into(), vec!["claude:a".into()]);
        b.seat_order
            .insert("s2".into(), vec!["claude:first".into()]);
        b.seats.insert("s2".into(), "claude:first".into());
        b.limits
            .insert("claude:first".into(), Limit { until: 9_000 });
        b.trouble.insert(
            "claude:a".into(),
            Trouble {
                kind: PAYMENT.into(),
                at: 90,
                times: 1,
                seat: None,
            },
        );
        std::fs::create_dir_all(root(t.path())).unwrap();
        write_book(t.path(), &b).unwrap();
        let list = |on: bool| list_body(t.path(), on, &[], &json!({}), 100);
        let off = list(false);
        assert_eq!(off["relay_unavailable"], PLUGIN_OFF);
        assert_eq!(
            off["seat_pinned"]["s1"]["state"], "pin_kept",
            "reason: kept_choice_said_in_force"
        );
        assert_eq!(
            off["seat_pinned"]["s2"]["state"], "on_pin_full",
            "reason: another_account_said_in_use"
        );
        let on = list(true);
        assert!(on["relay_unavailable"].is_null());
        assert_eq!(on["seat_pinned"]["s1"]["state"], "pin_full");
        let claude = &on["providers"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["provider"] == "claude")
            .unwrap()["accounts"];
        let of = |id: &str| {
            let all = claude.as_array().unwrap();
            all.iter().find(|a| a["id"] == id).unwrap().clone()
        };
        assert_eq!(of("claude:a")["trouble"], PAYMENT);
        assert_eq!(of("claude:a")["retry_at"], 90 + TROUBLE_RETRY_S);
        assert!(
            of("claude:a")["limited_until"].is_null(),
            "reason: trouble_said_as_a_limit"
        );
        assert_eq!(of("claude:k")["not_auto"], KEY_NO_CAP);
        assert!(of("claude:first")["not_auto"].is_null());
    }

    /// One refused login may be a token another program was just renewing: the seat it was said
    /// to goes on, the others on that account stay, and the account is tried again soon; a second
    /// one says it is refused.
    #[test]
    fn one_refused_login_moves_no_other_seat() {
        let mut b = Book {
            accounts: vec![sub_acct("claude:a")],
            ..Book::default()
        };
        let q = limit_said("Invalid API key \u{b7} Please run /login", 1_000);
        reading_in_book(&mut b, "claude:first", "s", &q, 1_000);
        let live = vec![("other".to_owned(), "claude".to_owned(), false)];
        let on = |_: &str, _: &str| "claude:first".to_owned();
        assert!(b.waiting.contains_key("s"));
        assert!(
            seats_to_move(&b, &live, 1_010, &on, &|_| true).is_empty(),
            "reason: moved_for_one_refusal"
        );
        assert!(!b.full("claude:first", 1_000 + LOGIN_FIRST_S));
        reading_in_book(&mut b, "claude:first", "s2", &q, 1_020);
        assert_eq!(
            seats_to_move(&b, &live, 1_030, &on, &|_| true),
            ["other"],
            "reason: refused_twice_and_kept"
        );
        assert!(b.full("claude:first", 1_020 + LOGIN_FIRST_S));
    }

    /// Off, what an account said is kept and nobody is put on the list: once the plugin is on, the
    /// seats still running on it are counted down and moved by the resident look, a seat its
    /// person stopped is not running and is not started, and a key with no cap is not taken.
    #[test]
    fn what_was_said_while_off_moves_the_running_seats_once_on() {
        let mut b = Book {
            accounts: vec![key_acct("claude:k")],
            ..Book::default()
        };
        let q = limit_said(
            "You've hit your weekly limit \u{b7} resets Dec 18 at 8pm (Asia/Taipei)",
            1_000,
        );
        reading_kept(&mut b, "claude:first", "s", &q, 1_000);
        assert!(
            b.full("claude:first", 1_010),
            "reason: limit_forgotten_while_off"
        );
        assert!(b.waiting.is_empty(), "reason: put_on_the_list_while_off");
        let live = vec![("s".to_owned(), "claude".to_owned(), false)];
        let on = |_: &str, _: &str| "claude:first".to_owned();
        let look = |b: &Book, live: &[(String, String, bool)]| {
            seats_to_move(b, live, 1_010, &on, &|_| true)
        };
        assert!(look(&b, &live).is_empty(), "reason: uncapped_key_taken");
        b.accounts.push(sub_acct("claude:a"));
        assert_eq!(look(&b, &live), ["s"], "reason: stuck_seat_left");
        assert!(look(&b, &[]).is_empty(), "reason: stopped_seat_started");
        // the resident look asks for running seats only
        let src = include_str!("account_relay.rs");
        let f = &src[src.find("pub fn start_recompute(").unwrap()..];
        assert!(f[..f.find("\n}\n").unwrap()].contains("r.state == \"running\""));
    }

    /// A seat that is stopped is never started by a relay (its person stopped it, or anything
    /// else did): asked before anything is read of it, and again right before the stop.
    #[test]
    fn a_stopped_seat_on_the_list_is_never_started() {
        let src = include_str!("account_relay.rs").replace("\r\n", "\n");
        let code = &src[..src.find("\nmod tests {").unwrap()];
        let of = |f: &str| {
            let b = &code[code.find(f).unwrap()..];
            b[..b.find("\n}\n").unwrap()].to_owned()
        };
        let asked = concat!(
            "if !seat_runs(st, seat_id) {\n",
            "        return Err(NOT_RUNNING);"
        );
        let one = of("async fn relay_one(");
        let first = one.find(asked).expect("reason: stopped_seat_started");
        for later in ["resume_freed(", "relay_go(", "relay_rejoin("] {
            assert!(first < one.find(later).unwrap(), "reason: {later} before");
        }
        let stop = of("async fn stop_for_relay(");
        let again = stop.find(asked).expect("reason: stopped_meanwhile_started");
        assert!(again < stop.find("stop_forced(").unwrap());
        let runs = of("fn seat_runs(");
        assert!(runs.contains("r.state == \"running\" &&"));
        assert!(
            runs.contains(concat!("\n    !person_", "stopped(seat_id)\n")),
            "reason: started_after_its_persons_stop"
        );
        // stopped by its person while the relay stops it, or right after: not started
        for f in ["async fn relay_rejoin(", "async fn relay_go("] {
            let b = of(f);
            let held = concat!(
                "stop_for_relay(st, seat_id).await?;\n",
                "    if person_stopped(seat_id) {\n        return Err(NOT_RUNNING);"
            );
            assert!(
                b.contains(held),
                "reason: started_after_its_persons_stop {f}"
            );
        }
        assert!(of("async fn nowhere_after_stop(").contains("&& !person_stopped(seat_id)"));
        let input = include_str!("seat_input.rs");
        let act = &input[input.find("async fn session_stop(").unwrap()..];
        assert!(
            act.find("account_relay::person_stops_session(")
                .expect("reason: persons_stop_not_known")
                < act
                    .find("s.stop(&id, crate::sessions::DEFAULT_GRACE)")
                    .unwrap()
        );
        let s = "seat_t_person_stop";
        assert!(!person_stopped(s));
        limit_failed()
            .lock()
            .unwrap()
            .insert(s.into(), "2026-12-22T00:00:00Z".into());
        person_stops_seat(s);
        assert!(person_stopped(s) && limit_failed_at(s).is_none());
        seat_starts(s);
        assert!(!person_stopped(s), "reason: a_new_start_is_a_new_start");
        // while aibd moves it, a stop wins over the start, whichever comes first; one from
        // before the move does not, and it is over with the move
        {
            let _moving = Moving::begins(s);
            assert!(!stopped_while_moving(s), "reason: old_stop_holds_a_move");
            person_stops_seat(s);
            seat_starts(s);
            assert!(stopped_while_moving(s), "reason: stop_lost_in_a_start");
        }
        assert!(!stopped_while_moving(s), "reason: a_move_never_ends");
        for f in [
            "async fn relay_rejoin(",
            "async fn relay_go(",
            "async fn switch_now(",
            "async fn disable_rejoin(",
            "async fn nowhere_after_stop(",
        ] {
            let b = of(f);
            let start = ["rejoin_held(st, seat_id)", "start_fresh(st, seat_id"];
            let start = start.iter().find_map(|s| b.find(s)).unwrap();
            let look = b.find("stopped_in_the_start(st, seat_id).await");
            let look = look.expect("reason: stop_lost_in_a_start");
            assert!(start < look && b.find("write_input(").is_none_or(|w| look < w));
        }
        for f in [
            "async fn relay_one(",
            "async fn switch_now(",
            "async fn disable_stop_one(",
        ] {
            let b = of(f);
            let held = b.find("crate::revive::hold(seat_id)").unwrap();
            let moving = b.find("Moving::begins(seat_id)");
            let moving = moving.expect("reason: move_not_known");
            let stop = ["stop_seat(", "relay_go(", "stop_running("];
            let stop = stop.iter().find_map(|s| b.find(s)).unwrap();
            assert!(held < moving && moving < stop);
        }
        // the look every while: off, no countdown is kept; on again, the seats listed before it
        // was off go on too, also when no idle seat moves
        let looks = of("fn start_recompute(");
        let off = looks.find("if !crate::plugins_page::builtin_on(&home, PLUGIN) {");
        let off = &looks[off.expect("reason: off_not_asked")..];
        assert!(
            off[..off.find("continue;").unwrap()]
                .contains(concat!("\n                    countdowns_", "off(&st);")),
            "reason: no_time_to_stop_it"
        );
        assert!(
            looks.contains(
                "was switched off\n                ensure_started(None);\n            }\n"
            ),
            "reason: listed_seat_left_after_switch_on"
        );
        // seats of a disabled account are gone through one by one: a stop made meanwhile
        let b = of("async fn disable_rejoin(");
        let look = b.find("if person_stopped(seat_id) {");
        let look = look.expect("reason: stopped_before_its_turn_started");
        assert!(look < b.find("relay_pick(").unwrap());
        // both go on to their end when the page is closed, with their look after the start
        for f in ["pin_act", "disable_act"] {
            assert!(
                input.contains(&format!(
                    "let act = async move {{ crate::account_relay::{f}(st, body, by).await }};"
                )),
                "reason: move_dropped_with_the_page {f}"
            );
        }
        let started = include_str!("sessions.rs");
        assert!(started.contains("account_relay::person_stops_only(&s, &sid);"));
        let f = &started[started.find("pub fn start_gated(").unwrap()..];
        let f = &f[..1_500];
        let refused = f.find("account_relay::stopped_while_moving(s)");
        let refused = refused.expect("reason: started_after_its_persons_stop");
        assert!(refused < f.find("account_relay::seat_starts(").unwrap());
        // a page that still shows the session before: the one that runs now is meant
        let list = |old: bool, new: bool| {
            [("s_1", old), ("s_2", new)]
                .map(|(i, l)| (i.to_owned(), Some("seat_a".to_owned()), l))
                .to_vec()
        };
        let meant = |old, new| session_meant(&list(old, new), "s_1").unwrap();
        assert_eq!(meant(true, false), "s_1");
        assert_eq!(meant(false, false), "s_1");
        assert_eq!(meant(false, true), "s_2", "reason: running_seat_left_on");
    }

    /// A login refused once moves the seat it was said to, also when that was while off, and no
    /// other one.
    #[test]
    fn a_login_refused_once_moves_only_the_seat_it_was_said_to() {
        let mut b = Book {
            accounts: vec![sub_acct("claude:a")],
            ..Book::default()
        };
        let q = limit_said("Invalid API key \u{b7} Please run /login", 1_000);
        reading_kept(&mut b, "claude:first", "s", &q, 1_000);
        let live: Vec<_> = ["s", "other"]
            .map(|s| (s.to_owned(), "claude".to_owned(), false))
            .to_vec();
        let on = |_: &str, _: &str| "claude:first".to_owned();
        assert_eq!(
            seats_to_move(&b, &live, 1_010, &on, &|_| true),
            ["s"],
            "reason: refused_seat_left"
        );
        // a brand that would begin a new conversation elsewhere waits for the second refusal,
        // and lines of one turn are one refusal
        let mut b = Book {
            accounts: vec![sub_acct("codex:a")],
            ..Book::default()
        };
        let live = [("s".to_owned(), "codex".to_owned(), false)];
        let on = |_: &str, _: &str| "codex:first".to_owned();
        let moves = |b: &Book, t: u64| seats_to_move(b, &live, t, &on, &|_| true);
        b.waiting.insert("w".into(), 1_000);
        for t in [1_000, 1_001, 1_005] {
            reading_in_book(&mut b, "codex:first", "w", &q, t);
        }
        assert_eq!(b.trouble["codex:first"].times, 1, "reason: one_turn_twice");
        b.trouble.clear();
        // off: the seat is not on the list, and one turn is one refusal all the same
        for t in [1_006, 1_007] {
            reading_kept(&mut b, "codex:first", "s", &q, t);
        }
        assert!(moves(&b, 1_010).is_empty(), "reason: conversation_dropped");
        reading_kept(&mut b, "codex:first", "s", &q, 1_100);
        assert_eq!(moves(&b, 1_110), ["s"], "reason: signed_out_seat_left");
    }

    /// Off, a seat whose account is disabled goes on on the first account, as its start does; it
    /// is told that one's name, and goes nowhere when that is the disabled one.
    #[test]
    fn a_disable_while_off_goes_on_on_the_first_account_only() {
        let t = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root(t.path())).unwrap();
        let mut b = Book {
            accounts: vec![sub_acct("claude:a"), sub_acct("claude:b")],
            ..Book::default()
        };
        b.order.insert(
            "claude".into(),
            vec!["claude:a".into(), "claude:b".into(), "claude:first".into()],
        );
        for s in ["seat_t_off_1", "seat_t_off_2"] {
            b.seats.insert(s.into(), "claude:a".into());
        }
        let off = |b: &mut Book, id: &str| {
            b.disabled.insert(
                id.into(),
                Disabled {
                    at: 1,
                    by: String::new(),
                    lease_left: Vec::new(),
                },
            )
        };
        off(&mut b, "claude:a");
        write_book(t.path(), &b).unwrap();
        let first = b.label("claude:first");
        let (_, to, _) = first_while_off(t.path(), "seat_t_off_1", "claude").unwrap();
        assert_eq!(to, first, "reason: another_account_named");
        assert!(!read_book(t.path()).seats.contains_key("seat_t_off_1"));
        off(&mut b, "claude:first");
        write_book(t.path(), &b).unwrap();
        assert_eq!(
            first_while_off(t.path(), "seat_t_off_2", "claude"),
            None,
            "reason: goes_to_a_disabled_account"
        );
    }

    /// A stop for a disabled account holds only the move it came into: an earlier one is over,
    /// or a seat switched soon after it would be left stopped.
    #[test]
    fn an_earlier_disable_does_not_leave_a_switched_seat_stopped() {
        let s = "seat_t_dis_switch";
        mark_disable_stop(s);
        let marked = std::time::Instant::now();
        let began = loop {
            let t = std::time::Instant::now();
            if t > marked {
                break t;
            }
            std::hint::spin_loop();
        };
        assert!(stopped_for_disable(s));
        assert!(!disable_stopped_since(s, began), "reason: left_stopped");
        mark_disable_stop(s);
        assert!(
            disable_stopped_since(s, began),
            "reason: disabled_account_started"
        );
        let src = include_str!("account_relay.rs");
        let go = &src[src.find("async fn switch_now(").unwrap()..];
        assert!(
            go[..go.find("\n}\n").unwrap()].contains("if disable_stopped_since(seat_id, began) {")
        );
    }

    /// 「沒開只能用主帳號」 (Andy 12-22): off, a seat starts on the first account; what its owner
    /// chose and the order stay for when it is on.
    #[test]
    fn the_plugin_off_starts_a_seat_on_the_first_account_and_keeps_the_choices() {
        let mut b = Book {
            accounts: vec![sub_acct("claude:a"), key_acct("claude:k")],
            ..Book::default()
        };
        b.order.insert(
            "claude".into(),
            vec!["claude:a".into(), "claude:first".into(), "claude:k".into()],
        );
        b.seat_order.insert("s".into(), vec!["claude:k".into()]);
        b.seats.insert("s".into(), "claude:k".into());
        let (order, chosen) = (b.order.clone(), b.seat_order.clone());
        assert!(back_to_first(&mut b, "s", "claude"), "reason: not_moved");
        assert!(!b.seats.contains_key("s"), "reason: stays_on_another");
        assert_eq!(
            (&b.order, &b.seat_order),
            (&order, &chosen),
            "reason: choice_lost"
        );
        assert!(!back_to_first(&mut b, "s", "claude"));
        let src = include_str!("account_relay.rs");
        let start = &src[src.find("pub fn account_at_start(").unwrap()..];
        let start = &start[..start.find("\n}\n").unwrap()];
        assert!(
            start.contains("    if off {\n")
                && start.contains("back_to_first(&mut book, seat_id, family_name)"),
            "reason: off_not_asked_at_a_start"
        );
        // 「改用」 of a key nothing would open with is said, not kept as if it did
        let used = &src[src.find("pub async fn use_act(").unwrap()..];
        assert!(
            used.find("if let Some(why) = book.not_auto(&id) {\n        return refuse(StatusCode::CONFLICT, why);")
                .expect("reason: uncapped_key_put_first")
                < used.find("crate::owner_ok::Ask {").unwrap()
        );
        // choosing, using and ordering are refused with the reason, before any window
        let choose = &src[src.find("pub fn choose_act(").unwrap()..];
        assert!(
            choose[..choose.find("\n}\n").unwrap()]
                .contains("home.as_deref().and_then(relay_unavailable)"),
            "reason: moved_by_hand_while_off"
        );
        let stop = &src[src.find("async fn stop_for_relay(").unwrap()..];
        assert!(
            stop.find("relay_unavailable(&home)").unwrap() < stop.find("stop_forced(").unwrap(),
            "reason: stopped_after_the_switch_off"
        );
        for act in ["pin_act", "use_act", "order_act"] {
            let a = &src[src.find(&format!("pub async fn {act}(")).unwrap()..];
            let a = &a[..a.find("\n}\n").unwrap()];
            let no = a
                .find("if let Some(why) = relay_unavailable(&home) {\n        return refuse(StatusCode::CONFLICT, why);")
                .unwrap_or_else(|| panic!("reason: taken_while_off {act}"));
            assert!(
                no < a.find("crate::owner_ok::Ask {").unwrap(),
                "reason: asked_while_off {act}"
            );
        }
    }

    /// The switch of this plugin, on in `home` (never the machine's own).
    fn relay_on(home: &Path) {
        aib_plugin::set_switch(&aib_plugin::switches_file(home), PLUGIN, true).unwrap();
        assert_eq!(relay_unavailable(home), None);
    }

    /// A key's spend is counted with the plugin off too: a seat runs on its key until its next
    /// start.
    #[test]
    fn a_keys_spend_is_counted_with_the_plugin_off() {
        let t = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root(t.path())).unwrap();
        let b = Book {
            accounts: vec![key_acct("claude:k")],
            ..Book::default()
        };
        write_book(t.path(), &b).unwrap();
        assert_eq!(
            relay_unavailable(t.path()),
            Some(PLUGIN_OFF),
            "the case: a home where the plugin was never turned on"
        );
        let spent = |acct: &str| {
            key_spend_in(t.path(), "seat_spend_off", acct.into(), None, Some(1.5));
            read_book(t.path()).spent_at(acct, now())
        };
        assert_eq!(spent("claude:k"), 1.5, "reason: spend_lost_while_off");
        assert_eq!(spent("claude:first"), 0.0, "reason: subscription_charged");
        // its cap reached while off: counted, and the seat is not put on the list
        with_book(t.path(), |b| b.key_caps_usd.insert("claude:k".into(), 2.0)).unwrap();
        assert!(!key_spend_in(
            t.path(),
            "seat_spend_off",
            "claude:k".into(),
            None,
            Some(1.0)
        ));
        let b = read_book(t.path());
        assert!(
            b.cap_reached_at("claude:k", now()) && b.waiting.is_empty(),
            "reason: waits_while_off"
        );
        // a seat queued on another account is not let start there while off
        with_book(t.path(), |b| b.seats.insert("q".into(), "claude:k".into())).unwrap();
        let dir = folder_of(t.path(), "claude:k").unwrap();
        assert!(
            !seat_env_is(
                t.path(),
                &read_book(t.path()),
                "q",
                "CLAUDE_CONFIG_DIR",
                &dir.to_string_lossy()
            ),
            "reason: queued_seat_starts_elsewhere"
        );
        let src = include_str!("account_relay.rs");
        let f = &src[src.find("pub fn record_key_spend(").unwrap()..];
        assert!(
            !f[..f.find("\n}\n").unwrap()].contains("builtin_on"),
            "reason: spend_asks_the_plugin"
        );
    }

    /// A seat's own order (Andy 12-22 「都能用拖曳調整」): the first is the one it uses, the rest
    /// where it goes next, in that order and nowhere else; a key with no cap goes on its own only
    /// when it is the first there.
    #[test]
    fn a_seats_own_order_is_followed_and_only_its_first_may_be_an_uncapped_key() {
        let mut b = Book {
            accounts: vec![
                sub_acct("claude:a"),
                sub_acct("claude:b"),
                key_acct("claude:k"),
            ],
            ..Book::default()
        };
        let ids = |l: &[&str]| l.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();
        let body = json!({"type": "seat_acct_pin", "seat_id": "s",
            "ids": ["claude:b", "claude:k", "claude:a", "claude:first"]});
        let order = ids(&["claude:b", "claude:k", "claude:a", "claude:first"]);
        assert_eq!(
            asked_pin(&body),
            Some(("s".into(), order.clone(), None)),
            "reason: order_not_read"
        );
        pin_in_book(&mut b, "s", "claude", &order).unwrap();
        assert_eq!(b.ordered_with("claude", Some("s")), order);
        // its first is full: the key is passed over, then the next one alone (no sharing out)
        b.limits.insert("claude:b".into(), Limit { until: 9_000 });
        assert_eq!(
            b.relay_to("claude", "s", "claude:b", 100, |_| true)
                .as_deref(),
            Some("claude:a"),
            "reason: uncapped_key_taken"
        );
        assert_eq!(
            b.free_for("claude", "s", "claude:b", 100, &|_| true),
            ids(&["claude:a"]),
            "reason: own_order_shared_out"
        );
        // the key put first by its owner is used
        pin_in_book(&mut b, "s", "claude", &ids(&["claude:k", "claude:a"])).unwrap();
        assert_eq!(
            b.pick_for("claude", Some("s"), 100, |_| true),
            Ok("claude:k".into()),
            "reason: owners_first_not_used"
        );
        // first in the family's order it is not: that would be aibd's own doing
        b.order.insert(
            "claude".into(),
            ids(&["claude:k", "claude:a", "claude:b", "claude:first"]),
        );
        assert_eq!(b.pick("claude", 100), Ok("claude:a".into()));
        // an account that is gone: nothing written
        assert_eq!(
            pin_in_book(&mut b, "s", "claude", &ids(&["claude:a", "claude:zz"])),
            Err("order_changed"),
            "reason: gone_account_written"
        );
        assert_eq!(b.pinned("s").map(String::as_str), Some("claude:k"));
    }

    /// The fingerprint window of a seat's accounts: aibd's words before the owner's, the first
    /// whole, an uncapped key said as spending, a long order counted and never cut in silence.
    #[test]
    fn the_window_says_the_first_account_and_an_uncapped_keys_spending() {
        let l = |n: &[&str]| n.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();
        let now = |stops: bool| SwitchTo {
            label: "K".to_owned(),
            stops,
        };
        let one = pin_said("abcde", "claude", &l(&["K"]), true, None).unwrap();
        assert!(
            one.contains("花費沒有上限的 Key"),
            "reason: spend_not_said {one}"
        );
        assert!(
            one.find("花費沒有上限").unwrap() < one.find("「K」").unwrap(),
            "reason: name_first {one}"
        );
        let capped = pin_said("abcde", "claude", &l(&["K", "A"]), false, Some(&now(true))).unwrap();
        assert!(
            capped.contains("停掉手上的工作,現在就")
                && capped.contains("「K」,再來 A")
                && !capped.contains("上限"),
            "{capped}"
        );
        let long: Vec<String> = (0..8).map(|i| format!("account-name-{i}")).collect();
        let s = pin_said("abcde", "claude", &long, true, Some(&now(false))).unwrap();
        assert!(
            s.chars().count() <= crate::owner_ok::RESOURCE_MAX
                && s.contains("「account-name-0」")
                && s.ends_with("(共 8 組)"),
            "reason: long_order_cut {s}"
        );
        assert_eq!(
            crate::owner_ok::object_shown(&s).chars().count(),
            s.chars().count()
        );
        assert_eq!(
            pin_said("abcde", "claude", &["x".repeat(80)], false, None),
            None,
            "reason: first_name_cut"
        );
        assert!(pin_said("abcde", "claude", &[], false, None)
            .unwrap()
            .contains("預設順序"));
        // back to the family's order at once: the account it goes to is named
        let back = pin_said("abcde", "claude", &[], false, Some(&now(false))).unwrap();
        assert!(
            back.contains("先用「K」"),
            "reason: target_not_named {back}"
        );
        // measured as the window shows it: words that get longer there are not cut in silence
        let swells = ["參數".repeat(28)];
        assert_eq!(
            pin_said("abcde", "claude", &swells, true, None),
            None,
            "reason: window_cut_in_silence"
        );
        // the ticket binds the whole order, not what the window had room for
        let src = include_str!("account_relay.rs");
        let act = &src[src.find("pub async fn pin_act(").unwrap()..];
        assert!(
            act[..act.find("\n}\n").unwrap()].contains(
                "json!({\"seat_id\": seat_id, \"provider\": provider, \"ids\": order, \"now\": switch_to})"
            ),
            "reason: order_not_bound"
        );
    }

    /// 「現在就換」 cuts only work its window named: a test machine, a receipt or a look that could
    /// not be read keeps the seat running, also when nothing runs here (its work may run on the
    /// machine); and nothing begun since the window was shown is cut.
    #[test]
    fn switching_now_never_cuts_a_test_machine_or_unread_work() {
        let free = Some(false);
        for procs in [Some(0), Some(3)] {
            assert_eq!(may_switch_now(free, free, procs), Ok(()));
            assert_eq!(
                may_switch_now(Some(true), free, procs),
                Err("lease_held_or_queued"),
                "reason: cut_a_held_machine"
            );
            assert_eq!(
                may_switch_now(free, Some(true), procs),
                Err("receipt_in_flight"),
                "reason: cut_a_receipt"
            );
            assert_eq!(
                may_switch_now(None, free, procs),
                Err("lease_unknown"),
                "reason: unread_machine_taken_for_free"
            );
            assert_eq!(
                may_switch_now(free, None, procs),
                Err("receipt_unknown"),
                "reason: unread_receipt_taken_for_none"
            );
        }
        assert_eq!(may_switch_now(free, free, None), Err("procs_unread"));
        // what its owner was shown, and what it does when it is stopped
        let prog = |pid| crate::relay_wait::Prog {
            pid,
            start: 7,
            name: "cargo".into(),
        };
        let seen = |typed: Option<&str>, in_turn, pids: &[u32]| SwitchSeen {
            in_turn,
            typed: typed.map(str::to_owned),
            progs: pids.iter().map(|p| prog(*p)).collect(),
            stopped: false,
        };
        let idle = seen(Some("t1"), false, &[1]);
        assert!(seen(Some("t1"), false, &[1]).covered_by(&idle));
        assert!(seen(Some("t1"), false, &[]).covered_by(&idle));
        assert!(
            !seen(Some("t2"), true, &[1]).covered_by(&idle),
            "reason: new_turn_cut"
        );
        assert!(
            !seen(Some("t1"), false, &[1, 2]).covered_by(&idle),
            "reason: new_work_cut"
        );
        let turn = seen(Some("t1"), true, &[1]);
        assert!(seen(Some("t1"), true, &[1, 2]).covered_by(&turn));
        assert!(
            !seen(Some("t2"), true, &[1]).covered_by(&turn),
            "reason: next_turn_cut"
        );
        // that turn ended, and what it left; another one came and went, and left a build
        assert!(seen(Some("t1"), false, &[1, 2]).covered_by(&turn));
        assert!(
            !seen(Some("t2"), false, &[9]).covered_by(&turn),
            "reason: next_turns_work_cut"
        );
        // its person stopped it after the window: not started; one shown as stopped is
        let shown = |stopped| SwitchSeen {
            stopped,
            ..seen(Some("t1"), false, &[])
        };
        assert!(
            shown(true).stopped_since(&shown(false)),
            "reason: started_after_its_persons_stop"
        );
        assert!(!shown(true).stopped_since(&shown(true)));
        assert!(!shown(false).stopped_since(&shown(false)));
        assert!(asked_now(&json!({"now": true})));
        assert!(!asked_now(&json!({"now": false})) && !asked_now(&json!({})));
        let work = crate::relay_wait::Work::of(Some(&["cargo".to_owned()]));
        assert!(switch_work_said(true, true, &work).contains("cargo"));
        assert!(switch_work_said(false, false, &work).contains("停著"));
        // asked before the window and again right before the stop
        let src = include_str!("account_relay.rs");
        let of = |f: &str| {
            let a = &src[src.find(f).unwrap()..];
            a[..a.find("\n}\n").unwrap()].to_owned()
        };
        let act = of("pub async fn pin_act(");
        assert!(
            act.find("may_switch_now(look.lease, look.receipts, procs)")
                .expect("reason: not_looked_at")
                < act.find("asked_with_ticket(").unwrap(),
            "reason: window_before_the_look"
        );
        let go = of("async fn switch_now(");
        assert!(
            go.find("may_switch_now(look.lease, look.receipts, look.work.procs)?;")
                .expect("reason: not_read_again")
                < go.find("stop_running(st, &look.running)").unwrap(),
            "reason: stopped_before_the_look"
        );
        // the last look and the stop: nothing awaited between
        let last = go
            .find("let seen = SwitchSeen::of(st, seat_id, &look);")
            .filter(|_| go.contains("    if !seen.covered_by(asked) {"))
            .expect("reason: new_work_not_looked_at");
        assert!(
            go[last..].contains("    if seen.stopped_since(asked) {"),
            "reason: stop_not_looked_at"
        );
        let stop = go.find("stop_running(st, &look.running)").unwrap();
        assert!(
            last < stop && !go[last..stop].contains(".await"),
            "reason: new_work_not_looked_at"
        );
        assert!(
            act.find("seen.covered_by(a)")
                .expect("reason: new_work_not_looked_at")
                < act.find("crate::owner_ok::approved_for(").unwrap(),
            "reason: ticket_used_for_a_refusal"
        );
        assert!(
            act.contains("person_acted(&seat_id);"),
            "reason: an_earlier_stop_stays"
        );
    }

    /// A stuck seat waits only for a letter that is being written now: one that waits for the
    /// seat's next start would wait for the relay that waits for it.
    #[test]
    fn an_old_queued_letter_does_not_hold_a_stuck_seat() {
        let src = include_str!("account_relay.rs");
        let code = &src[..src.find("\nmod tests {").unwrap()];
        let one = &code[code.find("async fn relay_one(").unwrap()..];
        let one = &one[..one.find("\n}\n").unwrap()];
        assert!(
            one.contains("    let queued = if stuck && handoff.is_none() {\n        crate::seat_clear::letters_on_the_way(&rows, t)\n"),
            "reason: old_letter_holds_a_stuck_seat"
        );
        assert!(
            one.contains(
                "        chain: chain.as_ref(),\n        usable: &|id| usable(home, id),\n"
            ),
            "reason: judged_without_the_chain"
        );
    }
}
