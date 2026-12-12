//! 網站綁定 AI (SPEC-site-bind-check r2; the owner, 12-11: 「不能被綁死在那個角色，同樣權限的AI還是能開發的」):
//! the right to work on one customer's one site, given to one seat by one fingerprint.
//!
//! The fingerprint signs a [`Grant`]. Before the seat's program starts, what is true now is held
//! against it ([`check`]): the same ⇒ it starts and nobody is asked. What the right is: the site,
//! the customer, the brand and what such a seat can do ([`RIGHTS`]). Not in it, so free to change:
//! the persona, the seat's name, its model, the customer's card.
//!
//! A program of the same account can change or remove these files, but cannot sign a new grant: a
//! changed one does not start. Taking a grant back here ([`unbind`]) can be undone by such a
//! program; what holds against it is the host's own refusal.

use crate::owner_ok::{self, Ask};
use crate::site_bind_args::Takes;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The seat has no grant, or it was taken back.
pub const NOT_BOUND: &str = "site_not_bound";
/// The grant does not stand for what is true now.
pub const CHANGED: &str = "site_bind_changed";
/// No new fingerprint helps the seat: the grant is not one the owner signed, or it is for another
/// customer. It is ended, and another AI is bound: its chat may hold another customer's matters.
pub const REBIND: &str = "site_bind_rebind";
/// The end of it could not be written down.
pub const NOT_OFF: &str = "site_bind_not_off";
/// The grant is there and cannot be read.
pub const UNREAD: &str = "site_bind_unread";
/// The right ended while the program was being started, and the program could not be stopped.
pub const STILL_RUNS: &str = "site_bind_still_runs";
/// The owner's operation: one AI manages one site (reads, cache flush; pushes still need a window).
pub const OP_OPEN: &str = "seat.open_site";
/// The grants, one file a seat, under the data folder's [`crate::site_seat::DIR`].
const DIR: &str = "grants";
/// The shape of [`Grant`].
const V: u8 = 1;
/// The largest grant file read.
const MAX_FILE: u64 = 16 * 1024;

/// What a site seat can do, as one version of it: the tools its program is let use, and every word
/// the program is started with ([`crate::site_bind_args`]).
#[derive(Debug, Clone, Copy)]
pub struct Rights {
    pub v: u32,
    pub tools: &'static [&'static str],
    pub start: &'static [(&'static str, Takes)],
    pub settings: &'static str,
}

/// The versions; the last row is now's. A change of the tools, the words or the sandbox is a new row,
/// never an edit of an old one: a grant names the version its owner agreed to, and the page says what
/// was added and what went.
pub const RIGHTS: &[Rights] = &[
    Rights {
        v: 1,
        tools: TOOLS_1,
        start: START_1,
        settings: SETTINGS_1,
    },
    // 18992 12-12: what its site was given, uses and runs, read only (site_info)
    Rights {
        v: 2,
        tools: TOOLS_2,
        start: START_1,
        settings: SETTINGS_1,
    },
];

const TOOLS_1: &[&str] = &[
    "mcp__aibd__seat_inbox",
    "mcp__aibd__thread_list",
    "mcp__aibd__thread_view",
    "mcp__aibd__site_list",
    "mcp__aibd__site_status",
    "mcp__aibd__site_logs",
    "mcp__aibd__site_push",
    "mcp__aibd__site_push_list",
    "mcp__aibd__site_push_undo",
    "mcp__aibd__site_cache_flush",
    "Read",
    "Glob",
    "Grep",
    "Edit",
    "Write",
];
const TOOLS_2: &[&str] = &[
    "mcp__aibd__seat_inbox",
    "mcp__aibd__thread_list",
    "mcp__aibd__thread_view",
    "mcp__aibd__site_list",
    "mcp__aibd__site_status",
    "mcp__aibd__site_logs",
    "mcp__aibd__site_info",
    "mcp__aibd__site_push",
    "mcp__aibd__site_push_list",
    "mcp__aibd__site_push_undo",
    "mcp__aibd__site_cache_flush",
    "Read",
    "Glob",
    "Grep",
    "Edit",
    "Write",
];
const START_1: &[(&str, Takes)] = &[
    ("-p", Takes::Nothing),
    ("--input-format", Takes::Exactly("stream-json")),
    ("--output-format", Takes::Exactly("stream-json")),
    ("--verbose", Takes::Nothing),
    ("--setting-sources", Takes::Exactly("")),
    ("--strict-mcp-config", Takes::Nothing),
    ("--restricted", Takes::Nothing),
    ("--tools", Takes::Exactly("Read,Glob,Grep,Edit,Write")),
    ("--permission-mode", Takes::Exactly("dontAsk")),
    ("--permission-prompts", Takes::Exactly("none")),
    ("--settings", Takes::Settings),
    ("--session-id", Takes::Id),
    ("--resume", Takes::Id),
    ("--model", Takes::Model),
    ("--mcp-config", Takes::TalkFile),
    ("--allowedTools", Takes::Tools),
    ("--append-system-prompt-file", Takes::PromptFile),
];
const SETTINGS_1: &str = r#"{"sandbox":{"enabled":true,"failIfUnavailable":true,"allowUnsandboxedCommands":false,"filesystem":{"denyRead":["/var/folders"]}},"permissions":{"blockReadsOutsideWorkingDirectories":true}}"#;

/// Now's version of [`RIGHTS`].
pub fn rights_now() -> u32 {
    RIGHTS.last().map_or(0, |r| r.v)
}

/// What the owner signed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grant {
    pub v: u8,
    pub id: String,
    pub at: u64,
    pub customer: String,
    pub site: String,
    pub domain: String,
    pub seat: String,
    pub provider: String,
    pub rights: u32,
}

impl Grant {
    /// The site as the seat's tools take it.
    pub fn held(&self) -> crate::site_seat::Held {
        crate::site_seat::Held {
            customer: self.customer.clone(),
            site: self.site.clone(),
            domain: self.domain.clone(),
        }
    }
    /// The ask its fingerprint answers. `resource` is the window's line for the person.
    pub fn ask(&self, resource: String, by: String) -> Ask {
        Ask {
            category: aib_approve::category::Category::Command,
            operation: OP_OPEN,
            resource,
            params: serde_json::to_vec(self).unwrap_or_default(),
            by,
        }
    }
}

/// A grant as kept: with what its signature is checked by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Kept {
    pub grant: Grant,
    pub ticket: String,
    pub resource: String,
    pub by: String,
    pub sig: Vec<u8>,
}

impl Kept {
    /// Whether the owner's key signed this very grant.
    fn signed(&self, verify: &dyn Fn(&[u8], &[u8]) -> bool) -> bool {
        // one line each in what is signed: a line break would let one field pass for the next
        let one_line = |s: &str| !s.contains(['\n', '\r']);
        self.grant.v == V
            && !self.sig.is_empty()
            && one_line(&self.ticket)
            && one_line(&self.resource)
            && one_line(&self.by)
            && verify(
                &owner_ok::binding(
                    &self.ticket,
                    &self.grant.ask(self.resource.clone(), self.by.clone()),
                ),
                &self.sig,
            )
    }
}

/// The grant's site now, the host asked for this check (never an earlier answer). The host says that
/// the card sees the site, and its domain; whose card it is, is this computer's own record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Host {
    /// An unexpired card, kept here as this customer's, lists the site, running, at this domain.
    Lists { customer: String, domain: String },
    /// It said no, or there is no card to ask with: its code.
    No(&'static str),
}

/// What is true now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Now {
    pub seat: String,
    pub provider: String,
    pub rights: u32,
    pub host: Host,
}

/// One thing that is not as the owner agreed to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Change {
    pub what: &'static str,
    pub was: String,
    pub now: String,
}

/// Whether the seat may start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Nothing changed: it starts, nobody is asked.
    Same,
    /// It does not start; whether a new fingerprint on what is true now would do: [`mended`]. Empty:
    /// the grant itself cannot be trusted, so nothing it says is shown as what was agreed.
    Changed(Vec<Change>),
    /// It does not start and no fingerprint helps: the code says what has to be done first.
    Blocked(&'static str),
    /// It does not start: not known. No fingerprint goes past it.
    Unread(&'static str),
}

/// The host's own no, or no card to ask with: a fingerprint changes none of it. Every other word
/// (not reached, too fast, cut off) is "not known".
const BLOCKED: [&str; 7] = [
    "ez2_refused",
    "site_not_yours",
    "not_registered",
    "ez2_no_owner_card",
    "site_card_expired",
    "site_stopped",
    "site_not_on_card",
];

/// Whether a code of [`may_now`] says that the right ended, so the seat is stopped; not that it is
/// not known.
pub fn ended(code: &str) -> Option<&'static str> {
    [NOT_BOUND, CHANGED]
        .into_iter()
        .chain(BLOCKED)
        .find(|c| *c == code)
}

/// Holds `now` against the grant. The host first: while it says no or nothing, no fingerprint is
/// offered, whatever else changed.
pub fn check(kept: &Kept, now: &Now, verify: &dyn Fn(&[u8], &[u8]) -> bool) -> Verdict {
    let (customer, domain) = match &now.host {
        Host::Lists { customer, domain } => (customer, domain),
        Host::No(c) if BLOCKED.contains(c) => return Verdict::Blocked(c),
        Host::No(c) => return Verdict::Unread(c),
    };
    if !kept.signed(verify) {
        return Verdict::Changed(Vec::new());
    }
    let g = &kept.grant;
    let (was_rights, now_rights) = (g.rights.to_string(), now.rights.to_string());
    let changes: Vec<Change> = [
        ("customer", &g.customer, customer),
        ("domain", &g.domain, domain),
        ("seat", &g.seat, &now.seat),
        ("provider", &g.provider, &now.provider),
        ("rights", &was_rights, &now_rights),
    ]
    .into_iter()
    .filter(|(_, was, is)| was != is)
    .map(|(what, was, is)| Change {
        what,
        was: was.clone(),
        now: is.clone(),
    })
    .collect();
    if changes.is_empty() {
        Verdict::Same
    } else {
        Verdict::Changed(changes)
    }
}

/// Whether a new fingerprint on the same seat mends these changes: the grant is the owner's own, for
/// this seat and customer (and so the site, which is in it), and only the rest moved.
pub fn mended(changes: &[Change]) -> bool {
    !changes.is_empty()
        && changes
            .iter()
            .all(|c| ["domain", "provider", "rights"].contains(&c.what))
}

/// Whether `seat` may use a tool on `held` now, by what this computer knows: its grant stands, for
/// this seat, brand, site and version, and the customer's card is here and not expired. The very
/// grant that was looked at. The host is asked at every start, not at every tool.
pub fn may(
    data: &Path,
    seat: &str,
    provider: &str,
    held: &crate::site_seat::Held,
    now: u64,
    verify: &dyn Fn(&[u8], &[u8]) -> bool,
) -> Result<Grant, &'static str> {
    let kept = of_seat(data, seat)?;
    let g = &kept.grant;
    let same = kept.signed(verify)
        && g.seat == seat
        && g.provider == provider
        && g.rights == rights_now()
        && g.customer == held.customer
        && g.site == held.site
        && g.domain == held.domain;
    if !same {
        return Err(CHANGED);
    }
    crate::ez2_host::card_of(data, &g.customer, now)?;
    Ok(kept.grant)
}

/// What a tool needs of the host before it runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    /// Nothing here: it asks no host, or goes through the customer's card itself (a push).
    Card,
    /// A read on the entry's own key: the host's yes of the last [`FRESH_SECS`] will do.
    Read,
    /// It changes the site on the entry's own key: the host is asked first, every time.
    Act,
}

/// How long the host's yes holds for a read.
pub const FRESH_SECS: u64 = 300;

/// When the host last said yes, by grant: on the clock that only runs forward, which may stand still
/// while the computer sleeps, and on the wall's.
type Yes = std::collections::HashMap<String, (std::time::Instant, u64)>;

static YES: std::sync::Mutex<Option<Yes>> = std::sync::Mutex::new(None);

/// Whether a yes said at `said` still holds: young on both clocks, and neither went back.
fn fresh(said: (std::time::Instant, u64), mono: std::time::Instant, wall: u64) -> bool {
    mono.checked_duration_since(said.0)
        .is_some_and(|d| d.as_secs() < FRESH_SECS)
        && wall.checked_sub(said.1).is_some_and(|d| d < FRESH_SECS)
}

/// Asks the host, through the customer's card, about the grant's site now.
pub fn host_says(data: &Path, g: &Grant, now: u64) -> Host {
    let got = crate::ez2_host::card_of(data, &g.customer, now)
        .and_then(|row| crate::ez2_host::site_on_card(data, &row.id, &g.site));
    match got {
        Ok((customer, domain)) => Host::Lists { customer, domain },
        Err(c) => Host::No(c),
    }
}

/// [`Need`] met, or why not. A no of the host ends its earlier yes; when it is not reached, an
/// earlier yes that is too old is not used.
fn host_stands(
    yes: &mut Yes,
    g: &Grant,
    need: Need,
    (mono, wall): (std::time::Instant, u64),
    ask: &dyn Fn() -> Host,
) -> Result<(), &'static str> {
    let held = yes.get(&g.id).is_some_and(|y| fresh(*y, mono, wall));
    if need == Need::Card || (need == Need::Read && held) {
        return Ok(());
    }
    let why = match ask() {
        Host::Lists { customer, domain } if customer == g.customer && domain == g.domain => {
            yes.insert(g.id.clone(), (mono, wall));
            return Ok(());
        }
        Host::Lists { .. } => CHANGED,
        Host::No(c) if BLOCKED.contains(&c) => c,
        Host::No(c) => return Err(c),
    };
    yes.remove(&g.id);
    Err(why)
}

fn with_yes<T>(f: impl FnOnce(&mut Yes) -> T) -> T {
    let mut all = YES.lock().unwrap_or_else(|e| e.into_inner());
    f(all.get_or_insert_with(Yes::new))
}

/// Writes back only what this call learnt: one that lived on the earlier yes writes nothing, so it
/// does not bring that yes back after another call of the seat was told no.
fn keep_yes(
    id: &str,
    was: Option<(std::time::Instant, u64)>,
    is: Option<(std::time::Instant, u64)>,
    ok: bool,
) {
    match is {
        None => with_yes(|all| all.remove(id)),
        Some(y) if ok && was != is => with_yes(|all| all.insert(id.to_owned(), y)),
        Some(_) => None,
    };
}

/// [`may`], then what the tool needs of the host: for a seat's own call.
pub fn may_now(
    data: &Path,
    seat: &str,
    provider: &str,
    held: &crate::site_seat::Held,
    need: Need,
) -> Result<(), &'static str> {
    let wall = crate::site_seat::now();
    let g = may(data, seat, provider, held, wall, &owner_ok::verify)?;
    // a copy for the question: no other seat waits for this one's host
    let was = with_yes(|all| all.get(&g.id).copied());
    let mut mine: Yes = was.map(|y| (g.id.clone(), y)).into_iter().collect();
    let at = (std::time::Instant::now(), wall);
    let got = host_stands(&mut mine, &g, need, at, &|| host_says(data, &g, wall));
    keep_yes(&g.id, was, mine.get(&g.id).copied(), got.is_ok());
    got
}

/// A grant written for a window that is open: its seat's id was made here, and is the id of no seat
/// until the owner said yes.
struct Offer {
    ticket: String,
    grant: Grant,
    resource: String,
    by: String,
    /// The seat that is there already and gets a new grant; none: a seat not made yet.
    again: Option<String>,
}

/// In memory only: a restart of aibd ends them all.
static OFFERS: std::sync::Mutex<Vec<Offer>> = std::sync::Mutex::new(Vec::new());

/// How long an offer is looked for; the ticket itself ends sooner ([`owner_ok`]).
const OFFER_SECS: u64 = 900;

fn offers() -> std::sync::MutexGuard<'static, Vec<Offer>> {
    OFFERS.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the owner's window says of a grant: the brand, the site, the customer. No persona: it is no
/// part of the right.
fn resource_of(g: &Grant) -> String {
    owner_ok::fixed_then_name(&[&g.provider, "管理網站", &g.domain], &g.customer)
}

/// The grant for a seat not made yet, or for the seat `again`, with the ask its fingerprint answers.
pub fn offer(
    held: &crate::site_seat::Held,
    provider: &str,
    again: Option<&str>,
    by: String,
    now: u64,
) -> Result<(Grant, Ask), &'static str> {
    let id = |p| crate::sessions::new_id(p).map_err(|_| "internal");
    let g = Grant {
        v: V,
        id: id("bind_")?,
        at: now,
        customer: held.customer.clone(),
        site: held.site.clone(),
        domain: held.domain.clone(),
        seat: again.map_or_else(|| id("seat_"), |s| Ok(s.to_owned()))?,
        provider: provider.to_owned(),
        rights: rights_now(),
    };
    let ask = g.ask(resource_of(&g), by);
    Ok((g, ask))
}

/// Remembers the offer its window was opened for.
pub fn offered(ticket: &str, grant: Grant, ask: &Ask, again: Option<&str>, now: u64) {
    let mut all = offers();
    all.retain(|o| now.saturating_sub(o.grant.at) < OFFER_SECS);
    all.push(Offer {
        ticket: ticket.to_owned(),
        grant,
        resource: ask.resource.clone(),
        by: ask.by.clone(),
        again: again.map(str::to_owned),
    });
}

/// The grant the owner signed with this ticket, for one seat: the offer is used up whatever comes of
/// it. `held`, `provider` and `again` are what is asked for now: a yes to a new seat is none to a
/// seat that is there, nor the other way round.
pub fn taken(
    ticket: &str,
    held: &crate::site_seat::Held,
    provider: &str,
    again: Option<&str>,
    by: &str,
    sign: &dyn Fn(&str, &Ask) -> Option<Vec<u8>>,
) -> Option<Kept> {
    let o = {
        let mut all = offers();
        let i = all.iter().position(|o| o.ticket == ticket)?;
        all.remove(i)
    };
    let g = &o.grant;
    let same = o.by == by
        && o.again.as_deref() == again
        && g.provider == provider
        && g.customer == held.customer
        && g.site == held.site
        && g.domain == held.domain
        && g.rights == rights_now();
    if !same {
        return None;
    }
    let sig = sign(ticket, &g.ask(o.resource.clone(), o.by.clone())).filter(|s| !s.is_empty())?;
    Some(Kept {
        grant: o.grant,
        ticket: o.ticket,
        resource: o.resource,
        by: o.by,
        sig,
    })
}

/// [`check`] for `seat` now, the host asked: what every start of a site seat goes through.
pub fn start(data: &Path, seat: &str, provider: &str) -> Result<Verdict, &'static str> {
    let now = crate::site_seat::now();
    start_by(data, seat, provider, &|g| host_says(data, g, now))
}

/// [`start`] with the host's word from `host`.
pub fn start_by(
    data: &Path,
    seat: &str,
    provider: &str,
    host: &dyn Fn(&Grant) -> Host,
) -> Result<Verdict, &'static str> {
    let kept = of_seat(data, seat)?;
    let now = Now {
        seat: seat.to_owned(),
        provider: provider.to_owned(),
        rights: rights_now(),
        host: host(&kept.grant),
    };
    Ok(check(&kept, &now, &owner_ok::verify))
}

/// The site a new grant of `seat` would be for, as the host says it now; only where a fingerprint
/// helps ([`mended`], else [`REBIND`]): nothing changed ⇒ `site_bind_same`, the host's no or no
/// answer ⇒ its code.
pub fn renewed(
    old: &Kept,
    seat: &str,
    provider: &str,
    host: Host,
    verify: &dyn Fn(&[u8], &[u8]) -> bool,
) -> Result<crate::site_seat::Held, &'static str> {
    let now = Now {
        seat: seat.to_owned(),
        provider: provider.to_owned(),
        rights: rights_now(),
        host,
    };
    match (check(old, &now, verify), now.host) {
        (Verdict::Changed(c), _) if !mended(&c) => Err(REBIND),
        (Verdict::Changed(_), Host::Lists { customer, domain }) => Ok(crate::site_seat::Held {
            customer,
            site: old.grant.site.clone(),
            domain,
        }),
        (Verdict::Blocked(c) | Verdict::Unread(c), _) | (_, Host::No(c)) => Err(c),
        (Verdict::Same, _) => Err(crate::site_bind_page::SAME),
    }
}

/// Whether the grant of its seat is still the very one a start was checked against (`was`): the host
/// may take its time to answer, and the owner may take the right back meanwhile.
pub fn still(data: &Path, was: Option<&Kept>) -> Result<(), &'static str> {
    let was = was.ok_or(UNREAD)?;
    if of_seat(data, &was.grant.seat)? == *was {
        Ok(())
    } else {
        Err(CHANGED)
    }
}

/// The code a start is refused with; `None`: it may start.
pub fn refused(v: &Result<Verdict, &'static str>) -> Option<&'static str> {
    match v {
        Ok(Verdict::Same) => None,
        Ok(Verdict::Changed(_)) => Some(CHANGED),
        Ok(Verdict::Blocked(c) | Verdict::Unread(c)) => Some(*c),
        Err(c) => Some(*c),
    }
}

/// A code of [`refused`], as its own word for the page; another start's code is not one.
pub fn start_code(code: &str) -> Option<&'static str> {
    const NOT_KNOWN: [&str; 4] = [
        "ez2_unreachable",
        "ez2_timeout",
        "ez2_too_fast",
        "ez2_no_endpoint",
    ];
    const HERE: [&str; 7] = [
        NOT_BOUND,
        CHANGED,
        UNREAD,
        STILL_RUNS,
        "site_role_file",
        crate::site_seat::FOLDER,
        crate::site_bind_args::ARGS,
    ];
    HERE.into_iter()
        .chain(BLOCKED)
        .chain(NOT_KNOWN)
        .find(|c| *c == code)
}

fn dir(data: &Path) -> PathBuf {
    data.join(crate::site_seat::DIR).join(DIR)
}

fn name_ok(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

fn file(data: &Path, seat: &str) -> Result<PathBuf, &'static str> {
    if name_ok(seat) {
        Ok(dir(data).join(format!("{seat}.json")))
    } else {
        Err("seat")
    }
}

fn off_file(data: &Path, id: &str) -> Result<PathBuf, &'static str> {
    if name_ok(id) {
        Ok(dir(data).join(format!("{id}.off")))
    } else {
        Err("grant")
    }
}

/// Keeps a grant just signed: written whole beside itself, then renamed over.
pub fn keep(data: &Path, kept: &Kept) -> Result<(), &'static str> {
    off_file(data, &kept.grant.id)?;
    let f = file(data, &kept.grant.seat)?;
    let d = dir(data);
    std::fs::create_dir_all(&d).map_err(|_| "store")?;
    let tmp = d.join(format!(".{}.{}", kept.grant.seat, std::process::id()));
    let text = serde_json::to_vec(kept).map_err(|_| "store")?;
    std::fs::write(&tmp, text).map_err(|_| "store")?;
    std::fs::rename(&tmp, &f).map_err(|_| "store")
}

/// The grant of `seat`: [`NOT_BOUND`] when it has none or it was taken back, [`UNREAD`]
/// when the file is there and cannot be read as one.
pub fn of_seat(data: &Path, seat: &str) -> Result<Kept, &'static str> {
    let f = file(data, seat)?;
    match std::fs::metadata(&f) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(NOT_BOUND),
        Ok(m) if m.is_file() && m.len() <= MAX_FILE => {}
        _ => return Err(UNREAD),
    }
    let kept: Kept = std::fs::read(&f)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .ok_or(UNREAD)?;
    let off = off_file(data, &kept.grant.id).map_err(|_| UNREAD)?;
    match off.try_exists() {
        Ok(false) => Ok(kept),
        Ok(true) => Err(NOT_BOUND),
        Err(_) => Err(UNREAD),
    }
}

/// Held while a grant is replaced or taken back: one of the two is first, and the other sees it.
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn one() -> std::sync::MutexGuard<'static, ()> {
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Puts `new` in the place of its seat's grant `old`, with the site its tools take: only while `old`
/// is still the seat's (taken back meanwhile ⇒ it stays so). The old id is marked off first, so there
/// is never a moment with two; when the rest fails the seat has none.
pub fn keep_again(data: &Path, old: &Kept, new: &Kept) -> Result<(), &'static str> {
    let _one = one();
    if of_seat(data, &old.grant.seat)? != *old {
        return Err(CHANGED);
    }
    crate::site_seat::set_seat_held(data, &old.grant.seat, &new.grant.held())?;
    std::fs::write(off_file(data, &old.grant.id)?, b"").map_err(|_| "store")?;
    keep(data, new)
}

/// The tools added and the tools gone between two versions; none when a version is not in `all`.
pub fn rights_diff(
    all: &[Rights],
    was: u32,
    now: u32,
) -> Option<(Vec<&'static str>, Vec<&'static str>)> {
    let of = |v| all.iter().find(|r| r.v == v).map(|r| r.tools);
    let (was, now) = (of(was)?, of(now)?);
    let not_in = |a: &[&'static str], b: &[&'static str]| {
        a.iter().filter(|t| !b.contains(t)).copied().collect()
    };
    Some((not_in(now, was), not_in(was, now)))
}

/// Takes the grant of `seat` back on this computer. Its id is marked first, so a grant file put
/// back later is still off; the file goes also when that mark cannot be written, and either of the
/// two ends the right. No fingerprint: it only takes away.
pub fn unbind(data: &Path, seat: &str) -> Result<(), &'static str> {
    let _one = one();
    let marked = match of_seat(data, seat) {
        Ok(kept) => off_file(data, &kept.grant.id).is_ok_and(|f| std::fs::write(f, b"").is_ok()),
        // its id is not known: the file alone goes
        Err(UNREAD) => false,
        Err(c) => return Err(c),
    };
    let gone = std::fs::remove_file(file(data, seat)?).is_ok();
    if marked || gone {
        Ok(())
    } else {
        Err(NOT_OFF)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Stands in for the owner's key: "signs" by hashing.
    fn sign(msg: &[u8]) -> Vec<u8> {
        crate::site_seat::sha256_hex(msg).into_bytes()
    }
    fn verify(msg: &[u8], sig: &[u8]) -> bool {
        sign(msg) == sig
    }

    fn kept() -> Kept {
        kept_at(1)
    }

    /// The owner's yes to what a seat could do at `rights`.
    fn kept_at(rights: u32) -> Kept {
        let grant = Grant {
            v: V,
            id: "g_1".into(),
            at: 1,
            customer: "c-1".into(),
            site: "abcd2345".into(),
            domain: "shop.flower.example".into(),
            seat: "seat_a".into(),
            provider: "claude".into(),
            rights,
        };
        let (ticket, resource, by) = ("t1", "claude shop.flower.example", "page:p1");
        let sig = sign(&owner_ok::binding(
            ticket,
            &grant.ask(resource.into(), by.into()),
        ));
        Kept {
            grant,
            ticket: ticket.into(),
            resource: resource.into(),
            by: by.into(),
            sig,
        }
    }

    fn now() -> Now {
        Now {
            seat: "seat_a".into(),
            provider: "claude".into(),
            rights: 1,
            host: Host::Lists {
                customer: "c-1".into(),
                domain: "shop.flower.example".into(),
            },
        }
    }

    #[test]
    fn nothing_changed_starts_unasked() {
        assert_eq!(
            check(&kept(), &now(), &verify),
            Verdict::Same,
            "reason: bind_same_refused"
        );
    }

    #[test]
    fn each_change_is_named_with_both_sides() {
        let host = |c: &str, d: &str| Host::Lists {
            customer: c.into(),
            domain: d.into(),
        };
        let site = "shop.flower.example";
        for (n, what, was, is) in [
            (
                Now {
                    host: host("c-2", site),
                    ..now()
                },
                "customer",
                "c-1",
                "c-2",
            ),
            (
                Now {
                    host: host("c-1", "store.flower.example"),
                    ..now()
                },
                "domain",
                site,
                "store.flower.example",
            ),
            (
                Now {
                    seat: "seat_b".into(),
                    ..now()
                },
                "seat",
                "seat_a",
                "seat_b",
            ),
            (
                Now {
                    provider: "codex".into(),
                    ..now()
                },
                "provider",
                "claude",
                "codex",
            ),
            (Now { rights: 2, ..now() }, "rights", "1", "2"),
        ] {
            assert_eq!(
                check(&kept(), &n, &verify),
                Verdict::Changed(vec![Change {
                    what,
                    was: was.into(),
                    now: is.into()
                }]),
                "reason: bind_change_{what}"
            );
        }
    }

    #[test]
    fn a_grant_edited_after_the_fingerprint_is_not_trusted() {
        let edits: [fn(&mut Kept); 9] = [
            |k| k.grant.customer = "c-2".into(),
            |k| k.grant.site = "qrst6723".into(),
            |k| k.grant.domain = "x.example".into(),
            |k| k.grant.seat = "seat_b".into(),
            |k| k.grant.rights = 2,
            |k| k.grant.at = 2,
            |k| k.ticket = "t2".into(),
            |k| k.by = "page:p2".into(),
            |k| k.sig.clear(),
        ];
        for (i, edit) in edits.iter().enumerate() {
            let mut k = kept();
            edit(&mut k);
            assert_eq!(
                check(&k, &now(), &|m, s| s.is_empty() || verify(m, s)),
                Verdict::Changed(Vec::new()),
                "reason: bind_edit_trusted {i}"
            );
        }
    }

    #[test]
    fn no_fingerprint_where_it_would_not_help() {
        let at = |c| Now {
            host: Host::No(c),
            rights: 2,
            ..now()
        };
        for c in BLOCKED {
            assert_eq!(
                check(&kept(), &at(c), &verify),
                Verdict::Blocked(c),
                "reason: bind_blocked {c}"
            );
        }
        for c in ["ez2_unreachable", "ez2_timeout", "a_new_word"] {
            assert_eq!(
                check(&kept(), &at(c), &verify),
                Verdict::Unread(c),
                "reason: bind_unread {c}"
            );
        }
    }

    #[test]
    fn a_tool_needs_the_grant_and_the_card() {
        let d = tempfile::tempdir().unwrap();
        let k = kept_at(rights_now());
        let held = crate::site_seat::Held {
            customer: "c-1".into(),
            site: "abcd2345".into(),
            domain: "shop.flower.example".into(),
        };
        let ask = |seat: &str, provider: &str, h: &crate::site_seat::Held, now: u64| {
            may(d.path(), seat, provider, h, now, &verify).map(|g| g.id)
        };
        crate::ez2_host::test_cards(d.path(), &[("z_a", "c-1", "owner", 100)]);
        assert_eq!(
            ask("seat_a", "claude", &held, 50),
            Err(NOT_BOUND),
            "reason: tool_unbound"
        );
        keep(d.path(), &k).unwrap();
        assert_eq!(
            ask("seat_a", "claude", &held, 50),
            Ok("g_1".into()),
            "reason: tool_refused"
        );
        assert_eq!(
            ask("seat_a", "codex", &held, 50),
            Err(CHANGED),
            "reason: tool_other_brand"
        );
        for h in [
            crate::site_seat::Held {
                customer: "c-2".into(),
                ..held.clone()
            },
            crate::site_seat::Held {
                site: "qrst6723".into(),
                ..held.clone()
            },
            crate::site_seat::Held {
                domain: "x.example".into(),
                ..held.clone()
            },
        ] {
            assert_eq!(
                ask("seat_a", "claude", &h, 50),
                Err(CHANGED),
                "reason: tool_other_site {h:?}"
            );
        }
        // another seat's grant copied under this one's name
        std::fs::copy(
            file(d.path(), "seat_a").unwrap(),
            file(d.path(), "seat_c").unwrap(),
        )
        .unwrap();
        assert_eq!(
            ask("seat_c", "claude", &held, 50),
            Err(CHANGED),
            "reason: tool_copied_grant"
        );
        assert_eq!(
            ask("seat_a", "claude", &held, 100),
            Err("site_card_expired"),
            "reason: tool_after_expiry"
        );
        // a renewed card of the same customer: no new fingerprint
        crate::ez2_host::test_cards(d.path(), &[("z_b", "c-1", "owner", 900)]);
        assert_eq!(
            ask("seat_a", "claude", &held, 100),
            Ok("g_1".into()),
            "reason: tool_renewed_card"
        );
        crate::ez2_host::test_cards(d.path(), &[("z_c", "c-2", "owner", 900)]);
        assert_eq!(
            ask("seat_a", "claude", &held, 100),
            Err("ez2_no_owner_card"),
            "reason: tool_without_card"
        );
        unbind(d.path(), "seat_a").unwrap();
        assert_eq!(
            ask("seat_a", "claude", &held, 50),
            Err(NOT_BOUND),
            "reason: tool_after_unbind"
        );
    }

    /// A read lives on a yes of the last five minutes, a change asks every time; a no ends the yes.
    #[test]
    fn the_hosts_yes_is_young_or_asked_again() {
        use std::time::{Duration, Instant};
        let g = kept().grant;
        let (t0, w0) = (Instant::now(), 1_000_000);
        let at = |mono: u64, wall: u64| (t0 + Duration::from_secs(mono), w0 + wall);
        let lists = |d: &str| Host::Lists {
            customer: "c-1".into(),
            domain: d.into(),
        };
        let yes_host = lists("shop.flower.example");
        let asked = std::cell::Cell::new(0);
        let run = |yes: &mut Yes, need, when, host: &Host| {
            asked.set(0);
            let got = host_stands(yes, &g, need, when, &|| {
                asked.set(asked.get() + 1);
                host.clone()
            });
            (got, asked.get())
        };
        let off = Host::No("ez2_unreachable");
        let said = || Yes::from([(g.id.clone(), (t0, w0))]);
        let cases = [
            ("card_asks", Need::Card, at(9999, 9999), &off, Ok(()), 0),
            ("young_asks", Need::Read, at(299, 299), &off, Ok(()), 0),
            (
                "old_yes_used",
                Need::Read,
                at(300, 300),
                &off,
                Err("ez2_unreachable"),
                1,
            ),
            // the computer slept: one clock stood still
            (
                "slept",
                Need::Read,
                at(5, 600),
                &off,
                Err("ez2_unreachable"),
                1,
            ),
            (
                "wall_set_back",
                Need::Read,
                at(600, 5),
                &off,
                Err("ez2_unreachable"),
                1,
            ),
            (
                "act_on_old_yes",
                Need::Act,
                at(1, 1),
                &off,
                Err("ez2_unreachable"),
                1,
            ),
            ("act_refused", Need::Act, at(1, 1), &yes_host, Ok(()), 1),
        ];
        for (why, need, when, host, want, n) in cases {
            assert_eq!(
                run(&mut said(), need, when, host),
                (want, n),
                "reason: yes_{why}"
            );
        }
        // the wall clock went back behind the yes
        assert!(
            !fresh((t0, w0), t0 + Duration::from_secs(5), w0 - 1),
            "reason: yes_back_in_time"
        );
        for (host, want) in [
            (Host::No("ez2_refused"), "ez2_refused"),
            (Host::No("site_stopped"), "site_stopped"),
            (lists("store.flower.example"), CHANGED),
        ] {
            let mut yes = said();
            assert_eq!(run(&mut yes, Need::Act, at(1, 1), &host), (Err(want), 1));
            assert_eq!(
                run(&mut yes, Need::Read, at(2, 2), &off),
                (Err("ez2_unreachable"), 1),
                "reason: yes_after_no {want}"
            );
        }
    }

    /// Two calls of one seat at once: the one that lived on the earlier yes ends after the other was
    /// told no.
    #[test]
    fn an_earlier_yes_does_not_come_back_after_a_no() {
        let y = Some((std::time::Instant::now(), 5));
        let held = || with_yes(|all| all.get("g_race").copied());
        keep_yes("g_race", None, y, true);
        assert_eq!(held(), y, "reason: yes_not_kept");
        keep_yes("g_race", y, None, false);
        keep_yes("g_race", y, y, true);
        assert_eq!(held(), None, "reason: yes_came_back");
    }

    /// One fingerprint, one seat, the one aibd made the id for; a no leaves nothing to use.
    #[test]
    fn one_fingerprint_opens_one_seat() {
        let held = crate::site_seat::Held {
            customer: "c-1".into(),
            site: "abcd2345".into(),
            domain: "shop.flower.example".into(),
        };
        let yes = |t: &str, a: &Ask| Some(sign(&owner_ok::binding(t, a)));
        let put = |ticket: &str| {
            let (g, ask) = offer(&held, "claude", None, "page:p1".into(), 10).unwrap();
            offered(ticket, g.clone(), &ask, None, 10);
            g
        };
        let g = put("one_t1");
        let k =
            taken("one_t1", &held, "claude", None, "page:p1", &yes).expect("reason: offer_refused");
        assert_eq!(k.grant, g, "reason: offer_other_seat");
        assert!(k.signed(&verify), "reason: offer_not_signed");
        assert_eq!(
            taken("one_t1", &held, "claude", None, "page:p1", &yes),
            None,
            "reason: offer_used_twice"
        );
        assert_ne!(put("one_t2").seat, g.seat, "reason: offer_same_seat");
        // the owner said no, then the same ticket is tried as a yes
        assert_eq!(
            taken("one_t2", &held, "claude", None, "page:p1", &|_, _| None),
            None
        );
        assert_eq!(
            taken("one_t2", &held, "claude", None, "page:p1", &yes),
            None,
            "reason: offer_after_no"
        );
        // a window with no key behind it signs nothing
        put("one_t3");
        assert_eq!(
            taken("one_t3", &held, "claude", None, "page:p1", &|_, _| Some(
                Vec::new()
            )),
            None,
            "reason: offer_unsigned"
        );
        put("one_t4");
        let other = crate::site_seat::Held {
            domain: "x.example".into(),
            ..held.clone()
        };
        assert_eq!(
            taken("one_t4", &other, "claude", None, "page:p1", &yes),
            None,
            "reason: offer_other_site"
        );
        put("one_t5");
        assert_eq!(
            taken("one_t5", &held, "claude", None, "page:p2", &yes),
            None,
            "reason: offer_other_page"
        );
        // a yes to a new seat is not used on one that is there, nor the other way round
        put("one_t6");
        let again = |t: &str, seat| taken(t, &held, "claude", seat, "page:p1", &yes);
        assert_eq!(
            again("one_t6", Some("seat_a")),
            None,
            "reason: offer_new_as_again"
        );
        for (t, seat) in [("one_t7", None), ("one_t8", Some("seat_b"))] {
            let (g, ask) = offer(&held, "claude", Some("seat_a"), "page:p1".into(), 10).unwrap();
            assert_eq!(g.seat, "seat_a", "reason: again_other_seat");
            offered(t, g, &ask, Some("seat_a"), 10);
            assert_eq!(again(t, seat), None, "reason: again_for_another");
        }
    }

    #[test]
    fn a_tool_told_no_ends_the_seat_and_not_known_does_not() {
        for c in [NOT_BOUND, CHANGED, "site_card_expired", "site_not_yours"] {
            assert_eq!(ended(c), Some(c), "reason: no_not_an_end");
        }
        for c in ["ez2_unreachable", "ez2_too_fast", UNREAD] {
            assert_eq!(ended(c), None, "reason: not_known_an_end");
        }
    }

    #[test]
    fn a_new_fingerprint_only_where_it_helps() {
        let k = kept_at(rights_now());
        let (g, provider) = (k.grant.clone(), k.grant.provider.clone());
        let lists = |domain: &str| Host::Lists {
            customer: g.customer.clone(),
            domain: domain.to_owned(),
        };
        let ask = |h| renewed(&k, &g.seat, &provider, h, &verify);
        assert_eq!(
            ask(lists(&g.domain)),
            Err("site_bind_same"),
            "reason: renew_same"
        );
        let new = ask(lists("new.example")).expect("reason: renew_refused");
        assert_eq!(
            (new.site, new.domain),
            (g.site.clone(), "new.example".into())
        );
        for c in ["site_not_yours", "ez2_timeout"] {
            assert_eq!(ask(Host::No(c)), Err(c), "reason: renew_past_the_host");
        }
        // the old chat does not go along to another customer, nor on a grant nobody signed
        let other = Host::Lists {
            customer: "c-2".into(),
            domain: "new.example".into(),
        };
        assert_eq!(ask(other), Err(REBIND), "reason: renew_other_customer");
        let mut edited = kept();
        edited.grant.site = "qrst6723".into();
        assert_eq!(
            renewed(&edited, "seat_a", "claude", lists("new.example"), &verify),
            Err(REBIND),
            "reason: renew_unsigned"
        );
        assert_eq!(
            renewed(&k, "seat_b", "claude", lists("new.example"), &verify),
            Err(REBIND),
            "reason: renew_other_seat"
        );
    }

    /// 解除 pressed while the new fingerprint was looked at: it stays ended.
    #[test]
    fn a_grant_taken_back_meanwhile_is_not_replaced() {
        let d = tempfile::tempdir().unwrap();
        let old = kept();
        keep(d.path(), &old).unwrap();
        let mut new = old.clone();
        new.grant.id = "g_2".into();
        unbind(d.path(), "seat_a").unwrap();
        assert_eq!(
            keep_again(d.path(), &old, &new),
            Err(NOT_BOUND),
            "reason: replaced_after_the_end"
        );
        assert_eq!(of_seat(d.path(), "seat_a"), Err(NOT_BOUND));
    }

    #[test]
    fn the_grant_goes_also_when_its_mark_cannot_be_written() {
        let d = tempfile::tempdir().unwrap();
        let k = kept();
        keep(d.path(), &k).unwrap();
        // a link to nowhere at the mark's place: not there for a look, and cannot be written
        #[cfg(unix)]
        std::os::unix::fs::symlink(
            d.path().join("no/where"),
            off_file(d.path(), "g_1").unwrap(),
        )
        .unwrap();
        assert_eq!(unbind(d.path(), "seat_a"), Ok(()));
        assert!(
            !file(d.path(), "seat_a").unwrap().exists(),
            "reason: grant_left_without_a_mark"
        );
    }

    /// Taken back or replaced while the host was asked: the start that was checked is none any more.
    #[test]
    fn a_right_that_ended_on_the_way_starts_nothing() {
        let d = tempfile::tempdir().unwrap();
        let old = kept();
        keep(d.path(), &old).unwrap();
        assert_eq!(still(d.path(), Some(&old)), Ok(()), "reason: still_there");
        assert_eq!(still(d.path(), None), Err(UNREAD), "reason: still_of_none");
        let mut new = old.clone();
        new.grant.id = "g_2".into();
        keep_again(d.path(), &old, &new).unwrap();
        assert_eq!(
            still(d.path(), Some(&old)),
            Err(CHANGED),
            "reason: still_by_another"
        );
        unbind(d.path(), "seat_a").unwrap();
        assert_eq!(
            still(d.path(), Some(&new)),
            Err(NOT_BOUND),
            "reason: still_after_the_end"
        );
    }

    #[test]
    fn a_new_grant_ends_the_old_one() {
        let d = tempfile::tempdir().unwrap();
        let old = kept();
        keep(d.path(), &old).unwrap();
        let mut new = old.clone();
        new.grant.id = "g_2".into();
        keep_again(d.path(), &old, &new).unwrap();
        assert_eq!(of_seat(d.path(), "seat_a"), Ok(new));
        // the old file put back
        keep(d.path(), &old).unwrap();
        assert_eq!(
            of_seat(d.path(), "seat_a"),
            Err(NOT_BOUND),
            "reason: old_grant_back"
        );
    }

    #[test]
    fn a_grant_that_cannot_be_read_can_be_taken_back() {
        let d = tempfile::tempdir().unwrap();
        keep(d.path(), &kept()).unwrap();
        std::fs::write(file(d.path(), "seat_a").unwrap(), b"{").unwrap();
        assert_eq!(of_seat(d.path(), "seat_a"), Err(UNREAD));
        unbind(d.path(), "seat_a").unwrap();
        assert_eq!(
            of_seat(d.path(), "seat_a"),
            Err(NOT_BOUND),
            "reason: unread_stays"
        );
    }

    #[test]
    fn what_was_added_and_what_went() {
        let row = |v, tools| Rights {
            v,
            tools,
            start: &[],
            settings: "",
        };
        let t = [row(1, &["a", "b"]), row(2, &["b", "c"])];
        assert_eq!(
            rights_diff(&t, 1, 2),
            Some((vec!["c"], vec!["a"])),
            "reason: diff_wrong"
        );
        assert_eq!(rights_diff(&t, 9, 2), None, "reason: diff_unknown_version");
    }

    #[test]
    fn kept_read_back_and_taken_back() {
        let d = tempfile::tempdir().unwrap();
        let k = kept();
        assert_eq!(of_seat(d.path(), "seat_a"), Err(NOT_BOUND));
        keep(d.path(), &k).unwrap();
        assert_eq!(of_seat(d.path(), "seat_a"), Ok(k.clone()));
        assert_eq!(of_seat(d.path(), "../seat_a"), Err("seat"));
        unbind(d.path(), "seat_a").unwrap();
        assert_eq!(of_seat(d.path(), "seat_a"), Err(NOT_BOUND));
        // the same file put back
        keep(d.path(), &k).unwrap();
        assert_eq!(
            of_seat(d.path(), "seat_a"),
            Err(NOT_BOUND),
            "reason: bind_put_back"
        );
        std::fs::write(file(d.path(), "seat_b").unwrap(), b"{").unwrap();
        assert_eq!(
            of_seat(d.path(), "seat_b"),
            Err(UNREAD),
            "reason: bind_broken_file"
        );
    }

    /// The words of a start, the sandbox among them, are part of what the owner agreed to: changed means a
    /// new row of [`RIGHTS`] (so every grant is confirmed again) and a new line in this list.
    #[test]
    fn the_sandbox_is_the_one_of_the_rights_version() {
        const BY_VERSION: &[(u32, &str)] = &[
            (
                1,
                "a44ed3d1598a8b247b49cd4749951baf16b6e43fc73abce71edcb23078958cb9",
            ),
            // the same start; one tool more
            (
                2,
                "a44ed3d1598a8b247b49cd4749951baf16b6e43fc73abce71edcb23078958cb9",
            ),
        ];
        let settings =
            aib_seatopen::pipe::folder_settings_for(crate::site_seat::MODE, Some(501), true)
                .unwrap();
        let id = "0f8fad5b-d9cb-469f-a165-70867728950e";
        let mut words =
            aib_seatopen::pipe_argv("claude", crate::site_seat::MODE, None, id).unwrap();
        let i = words.iter().position(|w| w == "--settings").unwrap();
        words[i + 1] = settings;
        let now = crate::site_seat::sha256_hex(words.join("\n").as_bytes());
        assert_eq!(
            BY_VERSION.last(),
            Some(&(rights_now(), now.as_str())),
            "reason: bind_sandbox_version"
        );
    }

    /// Two personas, one right: what the program is started with differs in the file that holds the
    /// persona's text and in nothing else.
    #[test]
    fn another_persona_changes_only_the_text_it_is_told() {
        let of = |file: &str| {
            let id = "0f8fad5b-d9cb-469f-a165-70867728950e";
            let mode = crate::site_seat::MODE;
            let mut a = aib_seatopen::pipe_argv("claude", mode, None, id).unwrap();
            a.extend(crate::seats::talk_args_with("/tmp/x.json", mode, false));
            assert!(aib_seatopen::pipe::add_persona_file("claude", &mut a, file));
            a
        };
        let (one, two) = (of("/d/persona-a.md"), of("/d/persona-b.md"));
        let differ: Vec<_> = one.iter().zip(&two).filter(|(x, y)| x != y).collect();
        assert_eq!(one.len(), two.len());
        assert_eq!(differ.len(), 1, "reason: persona_changes_the_right");
        assert_eq!(differ[0].0, "/d/persona-a.md");
    }

    /// The list a site seat really gets is the last row: changed without a new row ⇒ red.
    #[test]
    fn the_rights_are_the_tools_a_site_seat_gets() {
        let a = crate::seats::talk_args_with("/tmp/x.json", crate::site_seat::MODE, false);
        let i = a.iter().position(|w| w == "--allowedTools").unwrap();
        let tools = RIGHTS.last().unwrap().tools;
        assert_eq!(a[i + 1], tools.join(","), "reason: bind_rights_version");
        assert!(
            RIGHTS.windows(2).all(|w| w[0].v < w[1].v),
            "reason: bind_rights_order"
        );
        // what a grant of the version before says is new: one reading tool, nothing gone
        assert_eq!(
            rights_diff(RIGHTS, 1, 2),
            Some((vec!["mcp__aibd__site_info"], vec![])),
            "reason: bind_rights_added"
        );
    }
}
