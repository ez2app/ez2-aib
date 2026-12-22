//! AI Dev Flow 5.2.4, the team (FLOW 乙段 5.2 做法 r3b §3; 18992 r1 M1 / L2): which seats write
//! which minor items, with which brand, model, role, persona and second brain, and the two AIs
//! that only review. Every version is a row of `team_plans`, only added to.
//!
//! - `dev_flow_team_propose {project, breakdown_version, seats, reviewer, idem_key}`: the
//!   project's breaker only (its seat token, a member of the talk's thread now), the first
//!   version or a later one (`from_ai`).
//! - `dev_flow_team_edit {project, breakdown_version, seats, reviewer, adds?, idem_key}` (the
//!   built-in page): the person's version. A seat's brand changed with no model ⇒ that brand's
//!   default now ([`crate::model_list`]); a brand that never said one ⇒ `model: null`, the page
//!   says 開了才知道 (r3 L2, nothing made up). `adds` names new roles, personas and second
//!   brains (`new:<name>` in a seat): only written in the plan; 「同意，開始做」 makes them.
//! - `dev_flow_team_restore {project, idem_key}` (the page): 還原 AI 的建議, a new version with
//!   the AI's latest plan.
//! - Each seat is checked (R29): a known brand; a writer's brand opens a seat that changes
//!   files on this machine now ([`no_write`]: `pipe_modes` has `work`, counted live, never
//!   `PIPE_PROVIDERS`; 18992 r1 M1), the reviewer's one that works the flow ([`no_review`], 2.4.5 B
//!   r12b E); a model of
//!   the brand's list; a writer's role not 審查 nor 旁聽, the reviewer's 審查, 驗收 or one the
//!   person added; a persona and a brain of the lists; each minor item of the tree now in one
//!   seat only, and every minor item not put aside in one.
//! - Two review ([`REVIEWS_NEEDED`](crate::dev_flow_steps::REVIEWS_NEEDED) in the merge's own
//!   rule): `reviewer2` is the second, another seat. A plan with none (an older one's, a breaker
//!   that named one) gets one like the first under another name, so a team opened as planned can
//!   pass a task and not only write it.
//! - Read: `GET /api/v1/dev-flow/projects/{id}/team`: the latest version, every version, the
//!   AI's latest, and the lists to choose from with why a brand cannot write here.

use crate::api::AppState;
use crate::config::SessionPolicy;
use crate::dev_flow::{
    body_sha, gate, journal_new, name_ok, not_finished, opened, plugin_on, read_failed, Opened,
    Refused,
};
use crate::dev_flow_api::{
    bad, check_idem, id_ok, kept, kept_text, key_of, parse, refusal_of, replayed, said,
    with_request_id, wrote, Fresh, Said,
};
use crate::dev_flow_brand::{has_now, no_review, no_write, Has};
use crate::dev_flow_seats::Places;
use crate::dev_flow_summary::TreeNow;
use aib_store::flow::{
    layers::Layers, FlowDb, FlowRefused, FlowTable, NewTeamPlan, ReqKey, SplitView, TeamPlanRow,
};
use aib_store::{MessageDb, Store};
use axum::extract::Path as UrlPath;
use axum::http::StatusCode;
use axum::response::Response;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashSet;

/// The breaker proposes the team.
pub const TEAM_PROPOSE: &str = "dev_flow_team_propose";
/// The person's version of the team.
pub const TEAM_EDIT: &str = "dev_flow_team_edit";
/// 還原 AI 的建議.
pub const TEAM_RESTORE: &str = "dev_flow_team_restore";

pub const TEAM_ID_PREFIX: &str = "dfe_";
/// The most writing seats of one team.
pub const SEATS_MAX: usize = 20;
/// The most roles, personas or brains one version adds of each.
pub const ADDS_MAX: usize = 10;
/// A new role's, persona's or brain's name and words, as the lists take them (registry.rs).
pub const ADD_NAME_MAX: usize = crate::registry::NAME_MAX;
pub const ADD_WHAT_MAX: usize = crate::registry::WHAT_MAX;
/// A seat naming what the person adds in this version: this and the add's name.
pub const NEW_PREFIX: &str = "new:";
/// Why a brand reads nothing here (the summary's readers).
pub const NO_READ_ONLY_HERE: &str = "no_read_only_here";
/// The built-in roles a writer may not have (審查, 旁聽).
pub const NOT_FOR_WRITER: [&str; 2] = ["reviewer", "observer"];
/// The built-in roles the reviewer may have (審查, 驗收); a role the person added is fine too.
pub const FOR_REVIEWER: [&str; 2] = ["reviewer", "verifier"];

/// Whether a read-only seat of `brand` opens on this machine now.
pub fn can_read(brand: &str) -> bool {
    aib_seatopen::pipe_modes(brand).contains(&"safe")
}

// ---- who may send what ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TeamAct {
    Propose,
    Edit,
    Restore,
}

impl TeamAct {
    pub const ALL: [TeamAct; 3] = [TeamAct::Propose, TeamAct::Edit, TeamAct::Restore];

    pub fn name(self) -> &'static str {
        match self {
            TeamAct::Propose => TEAM_PROPOSE,
            TeamAct::Edit => TEAM_EDIT,
            TeamAct::Restore => TEAM_RESTORE,
        }
    }

    pub fn of(body: &Value) -> Option<TeamAct> {
        let t = body.get("type").and_then(Value::as_str)?;
        TeamAct::ALL.into_iter().find(|a| a.name() == t)
    }
}

/// Who may send an act of the team.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TeamWho {
    /// The project's breaker, by its seat token.
    Breaker,
    /// The built-in page.
    Page,
}

pub fn who_may(act: TeamAct) -> TeamWho {
    match act {
        TeamAct::Propose => TeamWho::Breaker,
        TeamAct::Edit | TeamAct::Restore => TeamWho::Page,
    }
}

pub fn is_team_act(body: &Value) -> bool {
    TeamAct::of(body).is_some()
}

fn not_breaker() -> Refused {
    Refused::new(
        StatusCode::FORBIDDEN,
        "not_breaker",
        "only the project's breaker, in the talk now, proposes the team",
    )
}

fn page_only() -> Refused {
    Refused::new(
        StatusCode::FORBIDDEN,
        "page_only",
        "this AI Dev Flow act is the built-in page's",
    )
}

fn breaker_only() -> Refused {
    Refused::new(
        StatusCode::FORBIDDEN,
        "breaker_only",
        "the team is proposed by the breaker; the page edits it",
    )
}

// ---- the lists to choose from ----

/// One brand as the team reads it: its models now and its default (none: never said one).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BrandList {
    pub(crate) id: String,
    pub(crate) models: Vec<String>,
    pub(crate) default: Option<String>,
    /// What this machine has of it (r12b E).
    pub(crate) has: Has,
}

impl BrandList {
    fn no_write(&self) -> Option<&'static str> {
        no_write(&self.id, self.has)
    }

    fn no_review(&self) -> Option<&'static str> {
        no_review(&self.id, self.has)
    }
}

/// What a seat may choose from, read when the act comes (aibd's lists, R33).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Lists {
    pub(crate) brands: Vec<BrandList>,
    /// The roles the person added: uid, name, what.
    pub(crate) roles: Vec<(String, String, String)>,
    pub(crate) personas: Vec<(String, String)>,
    pub(crate) brains: Vec<(String, String)>,
    /// The registry or the cards could not be read: their lists are empty for that.
    pub(crate) unread: bool,
}

/// The lists now: the brands' models and defaults (`model_list`, `default_model`), the roles
/// and brains of `registry.json` and the persona cards.
fn lists_now(
    data: &std::path::Path,
    personas: &dyn crate::personas::PersonaSource,
    policy: &SessionPolicy,
) -> Lists {
    let mut unread = false;
    let reg = crate::registry::load(data).unwrap_or_else(|e| {
        tracing::warn!(error = %e, "dev-flow: the team's lists not read");
        unread = true;
        crate::registry::Registry::default()
    });
    let defaults = crate::default_model::now();
    let brands = aib_seatopen::AIB2_BRANDS
        .iter()
        .map(|b| {
            let d = defaults.get(*b).map(String::as_str);
            let own = crate::model_list::own_now(b);
            let (rows, _) = crate::model_list::models_of(b, d, &[], own.as_ref());
            let id_of = |r: &Value| r["id"].as_str().map(str::to_owned);
            BrandList {
                id: (*b).to_owned(),
                models: rows.iter().filter_map(id_of).collect(),
                default: rows.iter().find(|r| r["default"] == true).and_then(id_of),
                has: has_now(b, policy),
            }
        })
        .collect();
    let entries = |l: &[crate::registry::Entry]| {
        l.iter()
            .map(|e| (e.uid.clone(), e.name.clone()))
            .collect::<Vec<_>>()
    };
    let cards = personas.cards().unwrap_or_else(|_| {
        tracing::warn!("dev-flow: the persona cards not read for a team");
        unread = true;
        Vec::new()
    });
    Lists {
        brands,
        unread,
        roles: reg
            .roles
            .iter()
            .map(|e| (e.uid.clone(), e.name.clone(), e.what.clone()))
            .collect(),
        personas: cards.into_iter().map(|c| (c.uid, c.name)).collect(),
        brains: entries(reg.brains.as_slice()),
    }
}

/// The roles to choose from, the built-in six then the person's: who may have which as
/// [`check_plan`]'s own lists say it.
fn role_rows(l: &Lists) -> Vec<Value> {
    let mut roles: Vec<Value> = crate::registry::BUILTIN_ROLES
        .iter()
        .map(|(u, n, w)| {
            json!({
                "uid": u, "name": n, "what": w, "builtin": true,
                "writer": !NOT_FOR_WRITER.contains(u), "reviewer": FOR_REVIEWER.contains(u),
            })
        })
        .collect();
    for (u, n, w) in &l.roles {
        roles.push(json!({
            "uid": u, "name": n, "what": w, "builtin": false, "writer": true, "reviewer": true,
        }));
    }
    roles
}

/// What the breaker's read gives of them (2.4.5, afb95 L1): what a team names its roles,
/// personas and brands by, each with its name and whether it is a writer's or the reviewer's,
/// and nothing else (no words of a role or a card, no brain). `unread`: a list could not be
/// read, so one left out here may still be there.
pub(crate) fn choices_json(l: &Lists) -> Value {
    let roles: Vec<Value> = role_rows(l)
        .iter()
        .map(|r| {
            json!({
                "id": r["uid"], "name": r["name"],
                "writer": r["writer"], "reviewer": r["reviewer"],
            })
        })
        .collect();
    let persona = |(id, name): &(String, String)| json!({ "id": id, "name": name });
    let brand = |b: &BrandList| {
        let (w, r) = (b.no_write().is_none(), b.no_review().is_none());
        json!({ "id": b.id, "writer": w, "reviewer": r })
    };
    json!({
        "roles": roles,
        "personas": l.personas.iter().map(persona).collect::<Vec<_>>(),
        "brands": l.brands.iter().map(brand).collect::<Vec<_>>(),
        "unread": l.unread,
        "data": true,
    })
}

/// [`choices_json`] of the lists now.
pub(crate) fn choices_now(
    data: &std::path::Path,
    personas: &dyn crate::personas::PersonaSource,
    policy: &SessionPolicy,
) -> Value {
    choices_json(&lists_now(data, personas, policy))
}

// ---- the bodies ----

/// A writing seat of the plan.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct SeatPlan {
    name: String,
    brand: String,
    #[serde(default)]
    model: Option<String>,
    role: String,
    persona: String,
    #[serde(default)]
    brain: Option<String>,
    minors: Vec<String>,
}

/// The AI that only reviews.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReviewerPlan {
    name: String,
    brand: String,
    #[serde(default)]
    model: Option<String>,
    role: String,
    persona: String,
    #[serde(default)]
    brain: Option<String>,
}

/// A role, persona or second brain the person adds: its name and one line.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct NewThing {
    name: String,
    #[serde(default)]
    what: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Adds {
    #[serde(default)]
    roles: Vec<NewThing>,
    #[serde(default)]
    personas: Vec<NewThing>,
    #[serde(default)]
    brains: Vec<NewThing>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProposeBody {
    #[serde(rename = "type")]
    _kind: String,
    project: String,
    breakdown_version: i64,
    seats: Vec<SeatPlan>,
    reviewer: ReviewerPlan,
    #[serde(default)]
    reviewer2: Option<ReviewerPlan>,
    idem_key: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EditBody {
    #[serde(rename = "type")]
    _kind: String,
    project: String,
    breakdown_version: i64,
    seats: Vec<SeatPlan>,
    reviewer: ReviewerPlan,
    #[serde(default)]
    reviewer2: Option<ReviewerPlan>,
    #[serde(default)]
    adds: Adds,
    idem_key: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RestoreBody {
    #[serde(rename = "type")]
    _kind: String,
    project: String,
    idem_key: String,
}

impl ProposeBody {
    fn reviewers(&self) -> (&ReviewerPlan, Option<&ReviewerPlan>) {
        (&self.reviewer, self.reviewer2.as_ref())
    }
}

impl EditBody {
    fn reviewers(&self) -> (&ReviewerPlan, Option<&ReviewerPlan>) {
        (&self.reviewer, self.reviewer2.as_ref())
    }
}

/// The body read as a 組隊 proposed (a test's way to ask which keys it takes).
#[cfg(test)]
pub(crate) fn parsed(body: &Value) -> Result<(), Refused> {
    parse::<ProposeBody>(body, PROPOSE_TAKES).map(drop)
}

const PROPOSE_TAKES: &str =
    "type, project, breakdown_version, seats, reviewer, reviewer2, idem_key";
const EDIT_TAKES: &str =
    "type, project, breakdown_version, seats, reviewer, reviewer2, adds, idem_key";
const RESTORE_TAKES: &str = "type, project, idem_key";

// ---- the checks ----

/// A refusal of the plan: 400 with its code, the seat it is about and the value.
fn off(code: &'static str, msg: &str, seat: &str, value: &str) -> Said {
    Ok(with_request_id(
        StatusCode::BAD_REQUEST,
        json!({ "code": code, "message": msg, "seat": seat, "value": value }),
    ))
}

/// What one seat is checked against: the lists and the adds of this version.
struct Check<'a> {
    lists: &'a Lists,
    adds: &'a Adds,
}

impl Check<'_> {
    fn added(list: &[NewThing], v: &str) -> bool {
        v.strip_prefix(NEW_PREFIX)
            .is_some_and(|n| list.iter().any(|t| t.name == n))
    }

    fn person_role(&self, v: &str) -> bool {
        self.lists.roles.iter().any(|(u, _, _)| u == v) || Check::added(&self.adds.roles, v)
    }

    fn builtin_role(v: &str) -> bool {
        crate::registry::BUILTIN_ROLES
            .iter()
            .any(|(u, _, _)| *u == v)
    }

    /// The brand, model, persona and brain of a seat (`writes`: the writer's brand rule):
    /// the model it gets (the brand's default for none; none said: null).
    fn common(
        &self,
        name: &str,
        brand: &str,
        model: Option<&str>,
        persona: &str,
        brain: Option<&str>,
        writes: bool,
    ) -> Result<Value, Said> {
        if !name_ok(name) {
            return Err(off("invalid_request", "a seat has a name", name, name));
        }
        let Some(b) = self.lists.brands.iter().find(|b| b.id == brand) else {
            return Err(off("brand_unknown", "not a brand of AIB", name, brand));
        };
        let (code, message, why) = if writes {
            let msg = "a seat of this brand writes no task on this machine now";
            ("brand_cannot_write", msg, b.no_write())
        } else {
            let msg = "a seat of this brand reviews no task on this machine now";
            ("brand_cannot_review", msg, b.no_review())
        };
        if let Some(why) = why {
            return Err(Ok(with_request_id(
                StatusCode::BAD_REQUEST,
                json!({
                    "code": code,
                    "message": message,
                    "why": why,
                    "seat": name,
                    "value": brand,
                }),
            )));
        }
        let model = match model.filter(|m| !m.is_empty()) {
            Some(m) if b.models.iter().any(|x| x == m) => Some(m.to_owned()),
            Some(m) => return Err(off("model_unknown", "not a model of the brand", name, m)),
            None => b.default.clone(),
        };
        let persona_ok = self.lists.personas.iter().any(|(u, _)| u == persona)
            || Check::added(&self.adds.personas, persona);
        if !persona_ok {
            return Err(off(
                "persona_unknown",
                "not a persona of the list",
                name,
                persona,
            ));
        }
        if let Some(br) = brain {
            let ok = self.lists.brains.iter().any(|(u, _)| u == br)
                || Check::added(&self.adds.brains, br);
            if !ok {
                return Err(off(
                    "brain_unknown",
                    "not a second brain of the list",
                    name,
                    br,
                ));
            }
        }
        Ok(json!({
            "name": name,
            "brand": brand,
            "model": model,
            "model_default": model.is_some() && model == b.default,
            "persona": persona,
            "brain": brain,
        }))
    }
}

fn adds_ok(a: &Adds) -> bool {
    let each = |l: &[NewThing]| {
        let mut names: HashSet<&str> = HashSet::new();
        l.len() <= ADDS_MAX
            && l.iter().all(|t| {
                name_ok(&t.name)
                    && t.name.chars().count() <= ADD_NAME_MAX
                    && t.what.chars().count() <= ADD_WHAT_MAX
                    && !t.what.chars().any(char::is_control)
                    && names.insert(t.name.as_str())
            })
    };
    each(a.roles.as_slice()) && each(a.personas.as_slice()) && each(a.brains.as_slice())
}

fn adds_json(a: &Adds) -> Value {
    let list = |l: &[NewThing]| {
        l.iter()
            .map(|t| json!({ "name": t.name, "what": t.what }))
            .collect::<Vec<_>>()
    };
    json!({
        "roles": list(a.roles.as_slice()),
        "personas": list(a.personas.as_slice()),
        "brains": list(a.brains.as_slice()),
    })
}

/// The minor items of the tree now and those put aside.
fn minors_of(v: &SplitView) -> (Vec<String>, HashSet<String>) {
    let now = TreeNow::of(v);
    let layers = Layers::of(&v.items, &v.broken);
    let minors = v
        .items
        .iter()
        .filter(|i| layers.is_split_minor(i))
        .map(|i| i.id.clone())
        .collect();
    (minors, now.out)
}

/// `name` and a number none of `taken` has, no longer than a name may be.
fn second_name(name: &str, taken: &HashSet<&str>) -> String {
    let room = crate::dev_flow::NAME_MAX - 4;
    let base: String = name.chars().take(room).collect();
    let nth = (2..).map(|n| format!("{} {n}", base.trim_end()));
    let mut free = nth.filter(|x| !taken.contains(x.as_str()));
    free.next().unwrap_or(base)
}

/// The plan as it is read: one of before two reviewed has the second as [`check_plan`] makes it.
fn with_two(mut plan: Value) -> Value {
    if plan["reviewer"].is_object() && !plan["reviewer2"].is_object() {
        let mut second = plan["reviewer"].clone();
        let named = {
            let name = |v: &Value| v["name"].as_str().unwrap_or_default().to_owned();
            let seats = plan["seats"].as_array().into_iter().flatten();
            let mut all: Vec<String> = seats.map(name).collect();
            all.push(name(&second));
            let taken: HashSet<&str> = all.iter().map(String::as_str).collect();
            second_name(&name(&second), &taken)
        };
        second["name"] = json!(named);
        plan["reviewer2"] = second;
    }
    plan
}

/// The plan checked (做法 r3b §3) and as it is written; a refusal answers.
fn check_plan(
    lists: &Lists,
    view: &SplitView,
    seats: &[SeatPlan],
    (reviewer, second): (&ReviewerPlan, Option<&ReviewerPlan>),
    adds: &Adds,
) -> Result<Value, Said> {
    if seats.is_empty() || seats.len() > SEATS_MAX || !adds_ok(adds) {
        return Err(Err(bad(
            "invalid_request",
            "1-20 writing seats; adds of 1-20 character names, each once",
        )));
    }
    let c = Check { lists, adds };
    let mut names: HashSet<&str> = HashSet::new();
    let (minors, aside) = minors_of(view);
    let mut taken: HashSet<&str> = HashSet::new();
    let mut out: Vec<Value> = Vec::with_capacity(seats.len());
    for s in seats {
        if !names.insert(s.name.as_str()) {
            return Err(off("seat_twice", "each seat's name once", &s.name, &s.name));
        }
        let role_ok = (Check::builtin_role(&s.role) || c.person_role(&s.role))
            && !NOT_FOR_WRITER.contains(&s.role.as_str());
        if !role_ok {
            let msg = "a writer's role is not 審查 nor 旁聽";
            return Err(off("role_not_for_writer", msg, &s.name, &s.role));
        }
        let (model, brain) = (s.model.as_deref(), s.brain.as_deref());
        let mut row = c.common(&s.name, &s.brand, model, &s.persona, brain, true)?;
        for m in &s.minors {
            if !minors.contains(m) {
                return Err(off("minor_unknown", "not a minor item now", &s.name, m));
            }
            if !taken.insert(m.as_str()) {
                return Err(off(
                    "minor_twice",
                    "a minor item has one writer",
                    &s.name,
                    m,
                ));
            }
        }
        row["role"] = json!(s.role);
        row["minors"] = json!(s.minors);
        out.push(row);
    }
    if let Some(m) = minors
        .iter()
        .find(|m| !aside.contains(*m) && !taken.contains(m.as_str()))
    {
        return Err(off(
            "minor_unassigned",
            "every minor item has a writer",
            "",
            m,
        ));
    }
    let mut both = Vec::with_capacity(2);
    for r in [Some(reviewer), second].into_iter().flatten() {
        if !names.insert(r.name.as_str()) {
            return Err(off("seat_twice", "each seat's name once", &r.name, &r.name));
        }
        if !FOR_REVIEWER.contains(&r.role.as_str()) && !c.person_role(&r.role) {
            let msg = "the reviewer is 審查, 驗收 or a role the person added";
            return Err(off("role_not_for_reviewer", msg, &r.name, &r.role));
        }
        let (model, brain) = (r.model.as_deref(), r.brain.as_deref());
        let mut rv = c.common(&r.name, &r.brand, model, &r.persona, brain, false)?;
        rv["role"] = json!(r.role);
        both.push(rv);
    }
    let mut both = both.into_iter();
    Ok(with_two(json!({
        "seats": out,
        "reviewer": both.next(),
        "reviewer2": both.next(),
        "adds": adds_json(adds),
    })))
}

// ---- what an answer is made with ----

pub(crate) struct TeamCx<'a> {
    pub(crate) on: bool,
    pub(crate) opened: Opened,
    pub(crate) store: &'a Store,
    pub(crate) msgs: &'a MessageDb,
    pub(crate) lists: &'a Lists,
}

impl TeamCx<'_> {
    fn db(&self) -> Result<std::sync::Arc<FlowDb>, Refused> {
        gate(self.on, self.opened.clone())
    }
}

fn seen(db: &FlowDb, key: &ReqKey) -> Result<Option<Said>, Refused> {
    match db.request(&key.who, &key.req_key).map_err(read_failed)? {
        None => Ok(None),
        Some((sha, first)) if sha == key.body_sha => Ok(Some(replayed(&first))),
        Some(_) => Err(crate::dev_flow_api::idem_conflict()),
    }
}

fn refused_as(r: FlowRefused) -> Said {
    let (status, v) = refusal_of(&r);
    Ok(with_request_id(status, v))
}

fn plan_json(p: &TeamPlanRow) -> Value {
    json!({
        "id": p.id,
        "version": p.version,
        "breakdown_version": p.breakdown_version,
        "plan": serde_json::from_str(&p.plan_json).map_or(Value::Null, with_two),
        "from_ai": p.from_ai,
        "who": p.who,
        "at": p.at,
    })
}

fn plan_done(p: &TeamPlanRow) -> String {
    kept_text(StatusCode::OK, &json!({ "team": plan_json(p) }))
}

/// The breakdown now, or the answer that it changed (409 `breakdown_changed`).
fn view_at(db: &FlowDb, project: &str, version: Option<i64>) -> Result<SplitView, Said> {
    let Some(view) = db.split_view(project).map_err(read_failed).map_err(Err)? else {
        return Err(refused_as(FlowRefused::ProjectMissing));
    };
    let now = view.breakdown.as_ref().map(|b| b.version);
    if now.is_none() || version.is_some_and(|v| Some(v) != now) {
        return Err(Ok(with_request_id(
            StatusCode::CONFLICT,
            json!({
                "code": "breakdown_changed",
                "message": "the breakdown changed since the team was made; read it again",
                "breakdown_version": now,
            }),
        )));
    }
    // a team of a breakdown an older draft made would begin the old work
    crate::dev_flow_split::not_outdated(db, project).map_err(Err)?;
    Ok(view)
}

/// One version written, with its event.
fn write_plan(cx: &TeamCx<'_>, db: &FlowDb, p: NewTeamPlan, key: ReqKey) -> Result<Said, Refused> {
    let w = db.plan_team(p, key, kept, plan_done).map_err(read_failed)?;
    if let aib_store::flow::Wrote::New(row) = &w {
        journal_new(db, cx.store, FlowTable::TeamPlans, &row.id);
    }
    Ok(wrote(w, |p| json!({ "team": plan_json(&p) })))
}

/// `dev_flow_team_propose` from the breaker's token, a member of the talk now.
fn propose_answer(cx: &TeamCx<'_>, seat: &str, body: &Value, fresh: Fresh) -> Said {
    let db = cx.db()?;
    let b: ProposeBody = parse(body, PROPOSE_TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.project) {
        return Err(bad("invalid_request", "project is an id"));
    }
    let who = format!("seat:{seat}");
    let key = key_of(&who, b.idem_key.clone(), body_sha(body), &fresh.now);
    if let Some(first) = seen(&db, &key)? {
        return first;
    }
    let Some(breaker) = crate::dev_flow_split::breaker_of(&db, cx.msgs, cx.store, &b.project)?
    else {
        return Err(not_breaker());
    };
    if breaker.seat != who || !breaker.member {
        return Err(not_breaker());
    }
    let view = match view_at(&db, &b.project, Some(b.breakdown_version)) {
        Ok(v) => v,
        Err(said) => return said,
    };
    let plan = match check_plan(cx.lists, &view, &b.seats, b.reviewers(), &Adds::default()) {
        Ok(p) => p,
        Err(said) => return said,
    };
    let p = NewTeamPlan {
        id: fresh.id,
        project: b.project,
        breakdown_version: b.breakdown_version,
        plan_json: plan.to_string(),
        from_ai: true,
        who,
        at: fresh.now,
    };
    write_plan(cx, &db, p, key)?
}

/// `dev_flow_team_edit` (the page): the person's version.
fn edit_answer(cx: &TeamCx<'_>, who: &str, body: &Value, fresh: Fresh) -> Said {
    let db = cx.db()?;
    let b: EditBody = parse(body, EDIT_TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.project) {
        return Err(bad("invalid_request", "project is an id"));
    }
    let key = key_of(who, b.idem_key.clone(), body_sha(body), &fresh.now);
    if let Some(first) = seen(&db, &key)? {
        return first;
    }
    let view = match view_at(&db, &b.project, Some(b.breakdown_version)) {
        Ok(v) => v,
        Err(said) => return said,
    };
    let plan = match check_plan(cx.lists, &view, &b.seats, b.reviewers(), &b.adds) {
        Ok(p) => p,
        Err(said) => return said,
    };
    let p = NewTeamPlan {
        id: fresh.id,
        project: b.project,
        breakdown_version: b.breakdown_version,
        plan_json: plan.to_string(),
        from_ai: false,
        who: who.to_owned(),
        at: fresh.now,
    };
    write_plan(cx, &db, p, key)?
}

/// `dev_flow_team_restore` (the page): a new version with the AI's latest plan, of the
/// breakdown now (409 `no_ai_team` when the AI gave none).
fn restore_answer(cx: &TeamCx<'_>, who: &str, body: &Value, fresh: Fresh) -> Said {
    let db = cx.db()?;
    let b: RestoreBody = parse(body, RESTORE_TAKES)?;
    check_idem(&b.idem_key)?;
    if !id_ok(&b.project) {
        return Err(bad("invalid_request", "project is an id"));
    }
    let key = key_of(who, b.idem_key.clone(), body_sha(body), &fresh.now);
    if let Some(first) = seen(&db, &key)? {
        return first;
    }
    let plans = db.team_plans(&b.project).map_err(read_failed)?;
    let Some(ai) = plans.iter().rev().find(|p| p.from_ai) else {
        return Ok(with_request_id(
            StatusCode::CONFLICT,
            json!({ "code": "no_ai_team", "message": "the AI has not proposed a team" }),
        ));
    };
    if let Err(said) = view_at(&db, &b.project, Some(ai.breakdown_version)) {
        return said;
    }
    let p = NewTeamPlan {
        id: fresh.id,
        project: b.project,
        breakdown_version: ai.breakdown_version,
        plan_json: ai.plan_json.clone(),
        from_ai: false,
        who: who.to_owned(),
        at: fresh.now,
    };
    write_plan(cx, &db, p, key)?
}

/// The read of the route.
fn read_answer(cx: &TeamCx<'_>, project: &str, places: &Places) -> Said {
    let db = cx.db()?;
    let Some(view) = db.split_view(project).map_err(read_failed)? else {
        return refused_as(FlowRefused::ProjectMissing);
    };
    let plans = db.team_plans(project).map_err(read_failed)?;
    let team = plans.last().map(plan_json);
    let (minors, aside) = minors_of(&view);
    let minor_rows: Vec<Value> = minors
        .iter()
        .filter_map(|m| view.items.iter().find(|i| &i.id == m))
        .map(|i| json!({ "id": i.id, "name": i.name, "deferred": aside.contains(&i.id) }))
        .collect();
    let brands: Vec<Value> = cx
        .lists
        .brands
        .iter()
        .map(|b| {
            let (w, r) = (b.no_write(), b.no_review());
            json!({
                "brand": b.id,
                "models": b.models,
                "default": b.default,
                "write": w.is_none(),
                "why": w,
                "review": r.is_none(),
                "review_why": r,
            })
        })
        .collect();
    let roles = role_rows(cx.lists);
    let pair = |l: &[(String, String)]| {
        l.iter()
            .map(|(u, n)| json!({ "uid": u, "name": n }))
            .collect::<Vec<_>>()
    };
    // of the breakdown there is now: a plan of an older one names small items that are not
    let now = view.breakdown.as_ref().map(|b| b.version);
    let plan = team
        .as_ref()
        .filter(|t| t["breakdown_version"].as_i64() == now);
    let crew = plan.map(|t| crate::dev_flow_crew::opened(&db, cx.store, places, &view, &t["plan"]));
    let crew = crew.transpose().map_err(read_failed)?;
    let free = crate::dev_flow_crew::finished(&db, cx.store, places).map_err(read_failed)?;
    let versions: Vec<Value> = plans
        .iter()
        .map(|p| json!({ "version": p.version, "from_ai": p.from_ai, "who": p.who, "at": p.at }))
        .collect();
    let v = json!({
        "project": project,
        "breakdown_version": view.breakdown.as_ref().map(|b| b.version),
        "team": team,
        "ai_version": plans.iter().rev().find(|p| p.from_ai).map(|p| p.version),
        "versions": versions,
        "brands": brands,
        "roles": roles,
        "personas": pair(cx.lists.personas.as_slice()),
        "brains": pair(cx.lists.brains.as_slice()),
        "minors": minor_rows,
        "opened": crew,
        "finished": free,
    });
    Ok((StatusCode::OK, with_places(v, places)))
}

/// `places`: how many AIs run at once here, how many do, how many wait for one to stop, and how
/// many the team as planned opens (null: none planned).
fn with_places(mut v: Value, p: &Places) -> Value {
    let plan = &v["team"]["plan"];
    let writes = plan["seats"].as_array().map(Vec::len);
    let reviews = crate::dev_flow_crew::REVIEWERS.iter();
    let reviews = reviews.filter(|k| plan[**k].is_object()).count();
    let needs = writes.map(|w| w + reviews);
    let mut places = p.json();
    places["needs"] = json!(needs);
    v["places"] = places;
    v
}

pub(crate) fn page_answer(
    act: TeamAct,
    cx: &TeamCx<'_>,
    key: &str,
    body: &Value,
    fresh: Fresh,
) -> Said {
    match act {
        TeamAct::Propose => Err(breaker_only()),
        TeamAct::Edit => edit_answer(cx, key, body, fresh),
        TeamAct::Restore => restore_answer(cx, key, body, fresh),
    }
}

pub(crate) fn seat_answer(
    act: TeamAct,
    cx: &TeamCx<'_>,
    seat: &str,
    body: &Value,
    fresh: Fresh,
) -> Said {
    match who_may(act) {
        TeamWho::Breaker => propose_answer(cx, seat, body, fresh),
        TeamWho::Page => Err(page_only()),
    }
}

fn fresh_now() -> Option<Fresh> {
    let id = crate::sessions::new_id(TEAM_ID_PREFIX).ok()?;
    Some(Fresh {
        id,
        now: crate::sessions::now_rfc3339(),
    })
}

/// Run `f` with this aibd's context and the lists now, off the async threads.
async fn with_cx(st: &AppState, f: impl FnOnce(&TeamCx<'_>) -> Said + Send + 'static) -> Said {
    let (store, msgs, personas) = (st.store.clone(), st.messages.clone(), st.personas.clone());
    let data = crate::registry::data_of(st);
    let policy = st.policy();
    let got = tokio::task::spawn_blocking(move || {
        let lists = lists_now(&data, &*personas, &policy);
        let cx = TeamCx {
            on: plugin_on(),
            opened: opened(),
            store: &store,
            msgs: &msgs,
            lists: &lists,
        };
        f(&cx)
    })
    .await;
    got.unwrap_or_else(|_| Err(not_finished()))
}

/// A page's act of the team.
pub async fn page_act(st: AppState, page: crate::pairing::PageAccess, body: Value) -> Response {
    let Some(key) = crate::contacts_api::page_key(&crate::guard::Caller::Page(page)) else {
        return Refused::new(
            StatusCode::FORBIDDEN,
            "act_needs_a_paired_page",
            "only a confirmed paired page may act",
        )
        .into_response();
    };
    let Some(act) = TeamAct::of(&body) else {
        return bad("invalid_request", "not an act of the team").into_response();
    };
    let Some(fresh) = fresh_now() else {
        return not_finished().into_response();
    };
    said(with_cx(&st, move |cx| page_answer(act, cx, &key, &body, fresh)).await)
}

/// A seat token's act of the team.
pub async fn seat_act(st: AppState, seat: String, body: Value) -> Response {
    let Some(act) = TeamAct::of(&body) else {
        return bad("invalid_request", "not an act of the team").into_response();
    };
    if who_may(act) == TeamWho::Page {
        return page_only().into_response();
    }
    let Some(fresh) = fresh_now() else {
        return not_finished().into_response();
    };
    said(with_cx(&st, move |cx| seat_answer(act, cx, &seat, &body, fresh)).await)
}

/// `GET /api/v1/dev-flow/projects/{id}/team`.
pub async fn team(
    axum::extract::State(st): axum::extract::State<AppState>,
    UrlPath(id): UrlPath<String>,
) -> Response {
    if !id_ok(&id) {
        return bad("invalid_request", "project is an id").into_response();
    }
    said(read_now(&st, &id).await)
}

/// The team of the project `id` as the page reads it.
pub(crate) async fn read_now(st: &AppState, id: &str) -> Said {
    let (id, places) = (id.to_owned(), Places::now(&st.sessions));
    with_cx(st, move |cx| read_answer(cx, &id, &places)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dev_flow_brand::{NOT_HERE, READ_ONLY_HERE};
    use aib_core::flowrec::event::TEAM_PLANNED;
    use aib_store::flow::{
        DeferAct, DraftLock, DraftRow, NewBreakdown, NewProject, NewRole, Put, Request, Role,
        SplitItem, TalkRow, Wrote, LEVEL_MAJOR, LEVEL_MINOR, LEVEL_OUTLINE, LEVEL_TASK, PERSON,
    };
    use aib_store::{Member, ThreadRow};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    const AT: &str = "2026-12-12T09:00:00.000Z";
    const PAGE: &str = "human:0011223344556677";
    const P: &str = "dfp_team";
    const THREAD: &str = "t_00112233aabbccdd";
    const BREAKER: &str = "seat_bk1";

    struct Here {
        db: Arc<FlowDb>,
        store: Arc<Store>,
        msgs: Arc<MessageDb>,
        lists: Lists,
        n: AtomicUsize,
        _dir: tempfile::TempDir,
    }

    fn key(k: &str) -> ReqKey {
        ReqKey {
            who: PAGE.to_owned(),
            req_key: k.to_owned(),
            body_sha: k.to_owned(),
            at: AT.to_owned(),
        }
    }

    fn split(id: &str, parent: Option<&str>, level: i64) -> SplitItem {
        SplitItem {
            id: id.to_owned(),
            key: id.to_owned(),
            parent: parent.map(str::to_owned),
            level,
            name: format!("做 {id}"),
            how_to_test: format!("{id} 打開還在"),
            est_min: Some(30),
            too_big: false,
        }
    }

    fn talk_kept(t: &TalkRow) -> String {
        t.id.clone()
    }

    fn draft_kept(d: &DraftRow) -> String {
        d.id.clone()
    }

    /// The talk (collector the breaker) and its draft version 1 confirmed, those a test
    /// made kept: what a breakdown is read against in its own write (afb95 REVIEW ef01b0ff7
    /// L1, in INT before 5.2 came).
    fn draft_ready(db: &FlowDb) {
        if db.talk(P).expect("talk").is_none() {
            let t = TalkRow {
                id: "dfc_ready".to_owned(),
                project: P.to_owned(),
                thread_id: "t_00112233aabbccdd".to_owned(),
                collector: format!("seat:{BREAKER}"),
                set_by: PAGE.to_owned(),
                at: AT.to_owned(),
            };
            let talk = db.open_talk(t, key("t-ready"), talk_kept).expect("talk");
            assert!(matches!(talk, Put::New(_)), "reason: talk_not_opened");
        }
        if db.draft(P, 1).expect("draft").is_none() {
            let d = DraftRow {
                id: "dfd_ready".to_owned(),
                project: P.to_owned(),
                version: 0,
                rows_json: String::new(),
                sha256: String::new(),
                made_at: AT.to_owned(),
                lock: None,
            };
            let rows = crate::dev_flow_talk::draft_rows;
            let made = db
                .make_draft(d, key("d-ready"), rows, draft_kept)
                .expect("draft");
            assert!(matches!(made, Put::New(_)), "reason: draft_not_made");
        }
        let d = db.draft(P, 1).expect("draft").expect("reason: no_draft");
        if d.lock.is_none() {
            let lock = DraftLock {
                who: PERSON.to_owned(),
                at: AT.to_owned(),
            };
            let (p, k) = (P.to_owned(), key("l-ready"));
            let locked = db
                .lock_draft(p, 1, d.sha256, lock, k, draft_kept)
                .expect("lock");
            assert!(matches!(locked, Put::New(_)), "reason: draft_not_locked");
        }
    }

    /// The lists of the tests: every brand of AIB, claude with two models and a default, codex
    /// with one model and no default, the others none (they never said one).
    fn lists() -> Lists {
        let brand = |id: &str, models: &[&str], default: Option<&str>| BrandList {
            id: id.to_owned(),
            models: models.iter().map(|m| (*m).to_owned()).collect(),
            default: default.map(str::to_owned),
            has: None,
        };
        Lists {
            brands: vec![
                brand("claude", &["opus", "sonnet"], Some("opus")),
                brand("codex", &["gpt-5"], None),
                brand("grok", &[], None),
                brand("copilot", &[], None),
                brand("agy", &[], None),
            ],
            roles: vec![("rol_1".to_owned(), "整理".to_owned(), String::new())],
            personas: vec![("aib000".to_owned(), "AIB".to_owned())],
            brains: vec![("brn_1".to_owned(), "筆記".to_owned())],
            unread: false,
        }
    }

    // 2.4.5 (afb95 L1) the breaker is given ids and names to choose from, nothing else of them
    #[test]
    fn the_choices_are_ids_and_names_only() {
        let mut l = lists();
        l.roles[0].2 = "what the role does".to_owned();
        let v = choices_json(&l);
        assert_eq!(v["personas"], json!([{ "id": "aib000", "name": "AIB" }]));
        let roles = v["roles"].as_array().expect("roles");
        let mine = json!({ "id": "rol_1", "name": "整理", "writer": true, "reviewer": true });
        assert_eq!(roles.last(), Some(&mine), "reason: more_than_names");
        let said = v.to_string();
        assert!(!said.contains("what the role does") && !said.contains("筆記"));
        let builtin = crate::registry::BUILTIN_ROLES.len();
        assert_eq!(roles.len(), builtin + 1, "reason: no_built_in_role");
        assert_eq!(v["unread"], false);
        l.unread = true;
        assert_eq!(choices_json(&l)["unread"], true, "reason: unread_not_said");
    }

    // 2.4.5 (afb95 L1) on a machine where the person added no role, a team filled in from the
    // choices alone is taken by the real check; a role the choices keep from a writer is not
    #[test]
    fn a_team_made_from_the_choices_alone_is_taken() {
        let mut h = here();
        h.lists.roles.clear();
        let c = choices_json(&h.lists);
        let pick = |list: &str, of: &str, may: bool| {
            let all = c[list].as_array().expect("a list");
            let one = all.iter().find(|r| r[of] == json!(may));
            one.expect("reason: none_to_choose")["id"].clone()
        };
        let propose = |role: Value, k: &str| {
            json!({
                "type": TEAM_PROPOSE, "project": P, "breakdown_version": 1, "idem_key": k,
                "seats": [{
                    "name": "寫一", "brand": pick("brands", "writer", true), "role": role,
                    "persona": c["personas"][0]["id"], "minors": ["s1", "s2"],
                }],
                "reviewer": {
                    "name": "審的", "brand": pick("brands", "reviewer", true),
                    "role": pick("roles", "reviewer", true), "persona": c["personas"][0]["id"],
                },
            })
        };
        let no = h.seat(BREAKER, &propose(pick("roles", "writer", false), "k1"));
        assert_eq!(code(&no).1, "role_not_for_writer");
        ok(h.seat(BREAKER, &propose(pick("roles", "writer", true), "k2")));
    }

    /// A project broken down: majors m1 and m2, minors s1 and s2, tasks t1 and t2; its talk's
    /// thread with the breaker in it.
    fn here() -> Here {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join(aib_store::flow::FLOW_FILE);
        let db = crate::dev_flow::open_at(&path).expect("flow open");
        let store = Arc::new(Store::open(&dir.path().join("aibd.sqlite")).expect("store open"));
        let msgs = Arc::new(MessageDb::open(&dir.path().join("messages.sqlite")).expect("msgs"));
        let p = NewProject {
            id: P.to_owned(),
            name: "Kiwi Orchard".to_owned(),
            station: "draft".to_owned(),
            budget_milli: None,
            ruleset: "builtin:general".to_owned(),
            created_at: AT.to_owned(),
        };
        let req = Request {
            who: PAGE.to_owned(),
            req_key: "p".to_owned(),
            body_sha: "p".to_owned(),
            answer: "{}".to_owned(),
            at: AT.to_owned(),
        };
        db.create_project(p, req).expect("project");
        let t = ThreadRow {
            thread_id: THREAD.to_owned(),
            node: None,
            title: "Kiwi Orchard".to_owned(),
            opened_by: PAGE.to_owned(),
            created: AT.to_owned(),
            created_unix: 1,
            last_unix: 1,
        };
        let m = vec![Member {
            member: format!("seat:{BREAKER}"),
            role: "author".to_owned(),
        }];
        msgs.thread_open(t, m).expect("thread");
        let talk = TalkRow {
            id: "dfc_1".to_owned(),
            project: P.to_owned(),
            thread_id: THREAD.to_owned(),
            collector: format!("seat:{BREAKER}"),
            set_by: PAGE.to_owned(),
            at: AT.to_owned(),
        };
        db.open_talk(talk, key("t"), talk_kept).expect("talk");
        let b = NewBreakdown {
            id: "dfb_1".to_owned(),
            project: P.to_owned(),
            draft_version: 1,
            breaker_row: None,
            tree_json: json!({ "items": [] }).to_string(),
            rows_skipped_json: "[]".to_owned(),
            who: format!("seat:{BREAKER}"),
            at: AT.to_owned(),
            items: vec![
                split("o", None, LEVEL_OUTLINE),
                split("m1", Some("o"), LEVEL_MAJOR),
                split("m2", Some("o"), LEVEL_MAJOR),
                split("s1", Some("m1"), LEVEL_MINOR),
                split("s2", Some("m2"), LEVEL_MINOR),
                split("t1", Some("s1"), LEVEL_TASK),
                split("t2", Some("s2"), LEVEL_TASK),
            ],
            needs: Vec::new(),
        };
        draft_ready(&db);
        let hash = crate::dev_flow_api::sha256_hex;
        let w = db
            .submit_breakdown(b, key("bd"), kept, hash, |b| b.id.clone())
            .expect("breakdown");
        assert!(matches!(w, Wrote::New(_)), "reason: not_broken_down");
        Here {
            db,
            store,
            msgs,
            lists: lists(),
            n: AtomicUsize::new(0),
            _dir: dir,
        }
    }

    impl Here {
        fn cx(&self) -> TeamCx<'_> {
            TeamCx {
                on: true,
                opened: Ok(self.db.clone()),
                store: &self.store,
                msgs: &self.msgs,
                lists: &self.lists,
            }
        }

        fn fresh(&self) -> Fresh {
            let n = self.n.fetch_add(1, Ordering::SeqCst);
            Fresh {
                id: format!("{TEAM_ID_PREFIX}{n}"),
                now: AT.to_owned(),
            }
        }

        fn page(&self, body: &Value) -> Said {
            let act = TeamAct::of(body).expect("reason: not_a_team_act");
            page_answer(act, &self.cx(), PAGE, body, self.fresh())
        }

        fn seat(&self, seat: &str, body: &Value) -> Said {
            let act = TeamAct::of(body).expect("reason: not_a_team_act");
            seat_answer(act, &self.cx(), seat, body, self.fresh())
        }

        fn view(&self) -> Value {
            ok(read_answer(&self.cx(), P, &Places::default()))
        }

        /// The seat a page's `seat_open` sent with `key` made, of `brand`.
        fn open_as(&self, key: &str, id: &str, brand: &str) {
            let seat = aib_store::Seat {
                seat_id: id.to_owned(),
                name: id.to_owned(),
                state: "CREATED".to_owned(),
                revision: 1,
                created_at: AT.to_owned(),
                updated_at: AT.to_owned(),
            };
            let meta = aib_store::SeatMeta {
                seat_id: id.to_owned(),
                provider: brand.to_owned(),
                role: None,
                cwd: "/w".to_owned(),
                model: None,
                model_pinned: false,
                resume_id: None,
                project_uid: Some(P.to_owned()),
                persona_uid: Some("aib000".to_owned()),
                brain_route: None,
                updated_at: AT.to_owned(),
                mode: Some("work".to_owned()),
                axis_id: None,
                cabin: None,
            };
            let event = aib_store::NewEvent {
                event_id: format!("ev_{id}"),
                aggregate_type: "seat".to_owned(),
                aggregate_id: id.to_owned(),
                sequence: 1,
                event_type: "seat.opened".to_owned(),
                correlation_id: None,
                occurred_at: AT.to_owned(),
                payload: json!({}),
            };
            let kept = crate::seats::page_open_kept(key);
            let said = json!({ "seat": { "seat_id": id } });
            let store = &self.store;
            let made = store.create_seat_with_meta(seat, meta, event, Some(kept), 201, said);
            assert!(
                matches!(made, Ok(aib_store::SeatCreate::Created(_))),
                "reason: seat_not_made"
            );
        }

        fn away(&self, id: &str) {
            let ev = format!("ev_a_{id}");
            let gone = self.store.archive_seat(id, ev, AT.to_owned(), "test");
            assert!(gone.is_ok(), "reason: not_put_away");
        }

        fn name(&self, item: &str, role: Role, seat: &str) {
            let r = NewRole {
                id: format!("dfr_{item}_{}_{seat}", role.as_str()),
                item: item.to_owned(),
                role,
                seat: seat.to_owned(),
                active: true,
                set_by: PAGE.to_owned(),
                at: AT.to_owned(),
            };
            let k = key(&r.id);
            let w = self.db.assign(r, k, kept, |_| String::new());
            assert!(matches!(w, Ok(Wrote::New(_))), "reason: not_named");
        }

        fn defer(&self, item: &str) {
            let tree_rev = self.db.project(P).expect("read").expect("p").tree_rev;
            let d = DeferAct {
                id: format!("dfx_{item}"),
                item: item.to_owned(),
                reason: None,
                at: aib_store::flow::DeferAt::Tree(tree_rev),
                who: PERSON.to_owned(),
                close: Vec::new(),
                runs: Vec::new(),
            };
            let k = key(&format!("df{item}"));
            let w = self
                .db
                .defer_item(d, k, kept, |_| String::new(), |_| Vec::new())
                .expect("defer");
            assert!(matches!(w, Wrote::New(_)), "reason: not_deferred");
        }
    }

    fn ok(s: Said) -> Value {
        match s {
            Ok((StatusCode::OK, v)) => v,
            Ok((status, v)) => panic!("answered {status} {v}"),
            Err(r) => panic!("refused {} {}", r.code, r.message),
        }
    }

    fn code(s: &Said) -> (StatusCode, String) {
        match s {
            Ok((status, v)) => (*status, v["code"].as_str().unwrap_or_default().to_owned()),
            Err(r) => (r.status, r.code.to_owned()),
        }
    }

    fn writer(name: &str, brand: &str, minors: &[&str]) -> Value {
        json!({ "name": name, "brand": brand, "role": "author", "persona": "aib000",
                "minors": minors })
    }

    /// One writer of both minor items.
    fn one(brand: &str) -> Value {
        json!([writer("寫一", brand, &["s1", "s2"])])
    }

    fn reviewer(brand: &str) -> Value {
        json!({ "name": "審的", "brand": brand, "role": "reviewer", "persona": "aib000" })
    }

    fn edit(seats: Value, rv: Value, k: &str) -> Value {
        json!({ "type": TEAM_EDIT, "project": P, "breakdown_version": 1, "seats": seats,
                "reviewer": rv, "idem_key": k })
    }

    // DTM1 (18992 r1 M1) a writer's brand opens a seat that changes files here now: pipe_modes
    // has work, counted live; grok is read-only here: 400 brand_cannot_write, why read_only_here
    #[test]
    fn a_writer_is_a_brand_that_writes_on_this_machine() {
        let mut h = here();
        let s = h.page(&edit(one("grok"), reviewer("claude"), "e1"));
        assert_eq!(
            code(&s),
            (StatusCode::BAD_REQUEST, "brand_cannot_write".to_owned())
        );
        let Ok((_, v)) = s else {
            panic!("reason: no_answer");
        };
        let want_why = if cfg!(target_os = "macos") {
            "no_copy_off_another"
        } else {
            READ_ONLY_HERE
        };
        assert_eq!(v["why"], want_why);
        let good = h.page(&edit(one("claude"), reviewer("claude"), "e2"));
        assert_eq!(ok(good)["team"]["version"], 1);
        let row = |v: &Value, id: &str| {
            let all = v["brands"].as_array().expect("brands");
            let one = all.iter().find(|b| b["brand"] == id);
            one.cloned().expect("reason: brand_not_listed")
        };
        let grok = row(&h.view(), "grok");
        assert_eq!(grok["write"], false);
        assert_eq!(grok["why"], want_why);
        // (r12b E) what this machine lacks is said of one that could, and it is not taken
        h.lists.brands[0].has = Some(NOT_HERE);
        let claude = row(&h.view(), "claude");
        assert_eq!(claude["write"], false);
        assert_eq!(claude["review"], false);
        assert_eq!(claude["review_why"], "not_here");
        let Ok((_, v)) = h.page(&edit(one("claude"), reviewer("claude"), "e3")) else {
            panic!("reason: no_answer");
        };
        assert_eq!(v["why"], "not_here", "reason: taken_though_not_here");
    }

    // DTM2 (r12a §0, by platform) a codex seat writes no task anywhere yet (no copy off another's
    // folder), and reviews one where it opens a work seat (macOS)
    #[test]
    fn codex_reviews_where_it_works_and_writes_nowhere() {
        let h = here();
        let s = h.page(&edit(one("codex"), reviewer("claude"), "e1"));
        assert_eq!(code(&s).1, "brand_cannot_write");
        let s = h.page(&edit(one("claude"), reviewer("codex"), "e2"));
        if aib_seatopen::pipe_modes("codex").contains(&"work") {
            assert_eq!(ok(s)["team"]["plan"]["reviewer"]["brand"], "codex");
        } else {
            assert_eq!(code(&s).1, "brand_cannot_review");
        }
    }

    // DTM9 two review, from the start: a plan that names one has a second like it under another
    // name, one that names two keeps both, each checked; a plan of before is read so too, and
    // what is given back is as it is read
    #[test]
    fn two_review_from_the_start() {
        let h = here();
        let v = ok(h.page(&edit(one("claude"), reviewer("claude"), "e1")));
        let plan = &v["team"]["plan"];
        assert_eq!(plan["reviewer"]["name"], "審的");
        assert_eq!(plan["reviewer2"]["name"], "審的 2", "reason: one_reviews");
        assert_eq!(plan["reviewer2"]["brand"], "claude");
        let mut two = edit(one("claude"), reviewer("claude"), "e2");
        two["reviewer2"] = reviewer("claude");
        assert_eq!(code(&h.page(&two)).1, "seat_twice", "reason: one_twice");
        two["reviewer2"]["name"] = json!("另一位");
        two["reviewer2"]["brand"] = json!("grok");
        two["idem_key"] = json!("e3");
        let s = h.page(&two);
        assert_eq!(code(&s).1, "brand_cannot_review", "reason: unchecked");
        two["reviewer2"]["brand"] = json!("claude");
        two["reviewer2"]["role"] = json!("author");
        two["idem_key"] = json!("e4");
        let s = h.page(&two);
        assert_eq!(code(&s).1, "role_not_for_reviewer", "reason: unchecked");
        two["reviewer2"]["role"] = json!("verifier");
        two["idem_key"] = json!("e5");
        let v = ok(h.page(&two));
        assert_eq!(v["team"]["plan"]["reviewer2"]["name"], "另一位");
        // one written before two reviewed; the name it would take is another seat's
        let old = json!({ "seats": [{ "name": "r 2" }], "reviewer": { "name": "r" }, "adds": {} });
        assert_eq!(with_two(old.clone())["reviewer2"]["name"], "r 3");
        assert_eq!(with_two(with_two(old.clone())), with_two(old));
        assert_eq!(with_two(Value::Null), Value::Null);
        let long = "字".repeat(crate::dev_flow::NAME_MAX);
        let second = second_name(&long, &HashSet::from([long.as_str()]));
        assert!(name_ok(&second) && second != long, "reason: name_too_long");
        // how many places the team needs, beside what there is
        let p = crate::dev_flow_seats::Places::of(4, &["seat_a", "seat_b"], &["seat_c"]);
        let v = with_places(h.view(), &p);
        let want = json!({ "max": 4, "used": 2, "queued": 1, "needs": 3 });
        assert_eq!(v["places"], want, "reason: places_unsaid");
        let none = with_places(json!({ "team": null }), &p);
        assert_eq!(none["places"]["needs"], Value::Null);
    }

    /// What `…/team` says of each of the plan: who, how it is, its seat and what is left.
    fn crew(h: &Here, p: &Places) -> Vec<String> {
        let v = ok(read_answer(&h.cx(), P, p));
        let row = |r: &Value| {
            let left = r["left"].as_array().expect("left").iter();
            let left: Vec<&str> = left.filter_map(Value::as_str).collect();
            let t = |k: &str| r[k].as_str().unwrap_or("-").to_owned();
            assert_eq!(r["key"].is_string(), r["state"] == "not_opened", "{r}");
            format!(
                "{} {} {} {}",
                t("who"),
                t("state"),
                t("seat"),
                left.join("+")
            )
        };
        let rows = v["opened"].as_array().expect("reason: not_said").iter();
        rows.map(row).collect()
    }

    fn open_key(h: &Here, who: &str) -> String {
        let v = h.view();
        let mut rows = v["opened"].as_array().expect("rows").iter();
        let row = rows.find(|r| r["who"] == who);
        let key = row.and_then(|r| r["key"].as_str());
        key.expect("reason: no_key_to_open_it_with").to_owned()
    }

    /// Two writers and two reviewers, the first reviewer of another brand than the second (put in
    /// the plan as kept: which brands review is this machine's to say, not every one's).
    fn planned(h: &Here) {
        let two = json!([
            writer("寫一", "claude", &["s1"]),
            writer("寫二", "claude", &["s2"])
        ]);
        ok(h.page(&edit(two, reviewer("claude"), "e1")));
        let team = h.view()["team"].clone();
        let mut plan = team["plan"].clone();
        plan["reviewer"]["brand"] = json!("codex");
        let p = NewTeamPlan {
            id: format!("{TEAM_ID_PREFIX}two"),
            project: P.to_owned(),
            breakdown_version: team["breakdown_version"].as_i64().expect("version"),
            plan_json: plan.to_string(),
            from_ai: false,
            who: PERSON.to_owned(),
            at: AT.to_owned(),
        };
        let w = h.db.plan_team(p, key("two"), kept, |_| String::new());
        assert!(matches!(w, Ok(Wrote::New(_))), "reason: not_planned");
    }

    // DTM21 (DNW78) which place of the plan is opened is what AIB opened for it, not who was named
    // first (試走線 on 0009 L1, L2): the one whose open failed is the one still to open, before and
    // after the page is read again, and one put away is opened anew in its own place
    #[test]
    fn each_place_of_the_plan_is_its_own() {
        let h = here();
        assert_eq!(h.view()["opened"], Value::Null, "reason: none_planned");
        planned(&h);
        let any = Places::default();
        let none = [
            "0 not_opened - t1",
            "1 not_opened - t2",
            "reviewer not_opened - t1+t2",
            "reviewer2 not_opened - t1+t2",
        ];
        assert_eq!(crew(&h, &any), none);
        let keys = ["0", "1", "reviewer", "reviewer2"].map(|w| open_key(&h, w));
        let apart: HashSet<&String> = keys.iter().collect();
        assert_eq!(apart.len(), 4, "reason: one_key_for_two_places");
        // the first reviewer's open failed: every other is opened, and named after
        h.open_as(&keys[0], "seat_w", "claude");
        h.open_as(&keys[1], "seat_x", "claude");
        h.open_as(&keys[3], "seat_q", "claude");
        let unnamed = [
            "0 running seat_w t1",
            "1 running seat_x t2",
            "reviewer not_opened - t1+t2",
            "reviewer2 running seat_q t1+t2",
        ];
        assert_eq!(crew(&h, &any), unnamed, "reason: opened_and_not_known");
        h.name("t1", Role::Write, "seat_w");
        h.name("t2", Role::Write, "seat_x");
        for t in ["t1", "t2"] {
            h.name(t, Role::Review, "seat_q");
        }
        let one_short = [
            "0 running seat_w ",
            "1 running seat_x ",
            "reviewer not_opened - t1+t2",
            "reviewer2 running seat_q ",
        ];
        assert_eq!(crew(&h, &any), one_short, "reason: place_of_another");
        assert_eq!(
            open_key(&h, "reviewer"),
            keys[2],
            "reason: failed_open_used_its_key"
        );
        h.open_as(&keys[2], "seat_r", "codex");
        for t in ["t1", "t2"] {
            h.name(t, Role::Review, "seat_r");
        }
        let p = Places::of(4, &["seat_w", "seat_x"], &["seat_q"]);
        let both = [
            "0 running seat_w ",
            "1 running seat_x ",
            "reviewer not_running seat_r ",
            "reviewer2 no_place seat_q ",
        ];
        assert_eq!(crew(&h, &p), both, "reason: not_said_how_it_is");
        // put away: opened anew in its own place, under a key of its own
        h.away("seat_r");
        assert_eq!(
            crew(&h, &any),
            one_short,
            "reason: put_away_moves_the_other"
        );
        let anew = open_key(&h, "reviewer");
        assert!(!keys.contains(&anew), "reason: the_one_put_away_again");
        h.away("seat_w");
        assert_eq!(
            crew(&h, &any)[0],
            "0 not_opened - t1",
            "reason: writer_put_away"
        );
        h.open_as(&open_key(&h, "0"), "seat_v", "claude");
        assert_eq!(
            crew(&h, &any)[..2],
            ["0 running seat_v t1", "1 running seat_x "]
        );
    }

    // DTM22 (DNW78) those named by hand, or before places had keys, are known by their brand, not
    // by who was named first; what another writes is not taken from it; with no task none is opened
    #[test]
    fn who_was_named_by_hand_is_known_by_its_brand() {
        let h = here();
        planned(&h);
        let any = Places::default();
        h.open_as("k1", "seat_q", "claude");
        h.open_as("k2", "seat_r", "codex");
        h.open_as("k3", "seat_w", "claude");
        for s in ["seat_q", "seat_r"] {
            for t in ["t1", "t2"] {
                h.name(t, Role::Review, s);
            }
        }
        h.name("t1", Role::Write, "seat_w");
        let rows = [
            "0 running seat_w ",
            "1 not_opened - t2",
            "reviewer running seat_r ",
            "reviewer2 running seat_q ",
        ];
        assert_eq!(crew(&h, &any), rows, "reason: known_by_who_was_first");
        // one writes all of it: the second of the plan has nothing left, and is not opened for it
        h.name("t2", Role::Write, "seat_w");
        assert_eq!(crew(&h, &any)[1], "1 taken - ", "reason: taken_from_it");
        // one that writes a task of the team reviews none for it
        h.away("seat_r");
        h.open_as("k4", "seat_x", "codex");
        h.name("t2", Role::Write, "seat_x");
        h.name("t1", Role::Review, "seat_x");
        assert_eq!(crew(&h, &any)[2], "reviewer not_opened - t2");
        // who may be closed for a place: one that runs with nothing left of what it is named for
        h.open_as("k5", "seat_z", "claude");
        h.name("t1", Role::Review, "seat_z");
        let up = Places::of(4, &["seat_q", "seat_z", BREAKER], &[]);
        let v = ok(read_answer(&h.cx(), P, &up));
        assert_eq!(v["finished"], json!([]), "reason: one_with_work_named");
        // put aside, there is nothing to open one for
        h.defer("s1");
        assert_eq!(
            crew(&h, &any)[0],
            "0 no_task - ",
            "reason: opened_for_nothing"
        );
        let v = ok(read_answer(&h.cx(), P, &up));
        let who = v["finished"].as_array().expect("list").iter();
        let who: Vec<&str> = who.filter_map(|s| s["seat"].as_str()).collect();
        assert_eq!(who, ["seat_z"], "reason: who_to_close_unsaid");
    }

    // DTM3 (r3 L2) a brand changed with no model gets its default; one that never said one is
    // null, not made up; a model not of the brand is 400
    #[test]
    fn a_new_brand_gets_its_default_model_or_null() {
        let mut h = here();
        let v = ok(h.page(&edit(one("claude"), reviewer("claude"), "e1")));
        let plan = &v["team"]["plan"];
        assert_eq!(plan["seats"][0]["model"], "opus", "reason: not_the_default");
        assert_eq!(plan["seats"][0]["model_default"], true);
        let said = h.lists.brands[0].default.take();
        let v = ok(h.page(&edit(one("claude"), reviewer("claude"), "e1b")));
        let model = &v["team"]["plan"]["reviewer"]["model"];
        assert_eq!(model, &Value::Null, "reason: model_made_up");
        h.lists.brands[0].default = said;
        let mut w = writer("寫一", "claude", &["s1", "s2"]);
        w["model"] = json!("gpt-5");
        let s = h.page(&edit(json!([w]), reviewer("claude"), "e2"));
        assert_eq!(
            code(&s),
            (StatusCode::BAD_REQUEST, "model_unknown".to_owned())
        );
    }

    // DTM4 (做法 r3b §3) roles: a writer that reviews or only listens is 400; the reviewer
    // that writes is 400; a role the person added is fine for both
    #[test]
    fn roles_fit_the_seat() {
        let h = here();
        let mut w = writer("寫一", "claude", &["s1", "s2"]);
        w["role"] = json!("reviewer");
        let s = h.page(&edit(json!([w]), reviewer("claude"), "e1"));
        assert_eq!(
            code(&s),
            (StatusCode::BAD_REQUEST, "role_not_for_writer".to_owned())
        );
        let mut r = reviewer("claude");
        r["role"] = json!("author");
        let s = h.page(&edit(one("claude"), r, "e2"));
        assert_eq!(
            code(&s),
            (StatusCode::BAD_REQUEST, "role_not_for_reviewer".to_owned())
        );
        let mut r = reviewer("claude");
        r["role"] = json!("rol_1");
        ok(h.page(&edit(one("claude"), r, "e3")));
    }

    // DTM5 (第 7.3 節) a minor item has one writer: in two seats 400 minor_twice; one with none
    // 400 minor_unassigned, unless it is put aside
    #[test]
    fn every_minor_item_has_one_writer() {
        let h = here();
        let two = json!([
            writer("寫一", "claude", &["s1"]),
            writer("寫二", "claude", &["s1", "s2"])
        ]);
        let s = h.page(&edit(two, reviewer("claude"), "e1"));
        assert_eq!(
            code(&s),
            (StatusCode::BAD_REQUEST, "minor_twice".to_owned())
        );
        let s = h.page(&edit(
            json!([writer("寫一", "claude", &["s1"])]),
            reviewer("claude"),
            "e2",
        ));
        assert_eq!(
            code(&s),
            (StatusCode::BAD_REQUEST, "minor_unassigned".to_owned())
        );
        let s = h.page(&edit(
            json!([writer("寫一", "claude", &["t1"])]),
            reviewer("claude"),
            "e3",
        ));
        assert_eq!(
            code(&s),
            (StatusCode::BAD_REQUEST, "minor_unknown".to_owned())
        );
        h.defer("s2");
        ok(h.page(&edit(
            json!([writer("寫一", "claude", &["s1"])]),
            reviewer("claude"),
            "e4",
        )));
    }

    // DTM6 (做法 r3b §3) the breaker proposes; another seat and the page may not; 還原 AI 的建議
    // is a new version with the AI's plan; a persona the person adds is only in the plan
    #[test]
    fn the_breaker_proposes_and_the_person_restores() {
        let h = here();
        let mut body = edit(one("claude"), reviewer("claude"), "p1");
        body["type"] = json!(TEAM_PROPOSE);
        assert_eq!(
            code(&h.page(&body)),
            (StatusCode::FORBIDDEN, "breaker_only".to_owned())
        );
        let other = h.seat("seat_x1", &body);
        assert_eq!(
            code(&other),
            (StatusCode::FORBIDDEN, "not_breaker".to_owned())
        );
        let ai = ok(h.seat(BREAKER, &body));
        assert_eq!(ai["team"]["version"], 1);
        assert_eq!(ai["team"]["from_ai"], true);
        let mut w = writer("寫一", "claude", &["s1", "s2"]);
        w["persona"] = json!("new:阿果");
        let mut e = edit(json!([w]), reviewer("claude"), "e1");
        e["adds"] = json!({ "personas": [{ "name": "阿果", "what": "寫網頁的" }] });
        let mine = ok(h.page(&e));
        assert_eq!(mine["team"]["version"], 2);
        assert_eq!(mine["team"]["plan"]["adds"]["personas"][0]["name"], "阿果");
        assert_eq!(h.lists.personas.len(), 1, "reason: persona_made_before_go");
        let mut no_add = edit(json!([w.clone()]), reviewer("claude"), "e2");
        no_add["seats"][0]["persona"] = json!("new:沒有");
        let s = h.page(&no_add);
        assert_eq!(
            code(&s),
            (StatusCode::BAD_REQUEST, "persona_unknown".to_owned())
        );
        let back = json!({ "type": TEAM_RESTORE, "project": P, "idem_key": "r1" });
        let v = ok(h.page(&back));
        assert_eq!(v["team"]["version"], 3);
        assert_eq!(v["team"]["plan"], ai["team"]["plan"], "reason: not_the_ais");
        let read = h.view();
        assert_eq!(read["ai_version"], 1);
        assert_eq!(
            read["versions"].as_array().map(Vec::len),
            Some(3),
            "reason: version_lost"
        );
        let agg = crate::dev_flow::aggregate_of(P);
        let events = h.store.events_of(&agg, 0, 50).expect("events");
        let planned = events
            .iter()
            .filter(|e| e.event_type == TEAM_PLANNED)
            .count();
        assert_eq!(planned, 3, "reason: version_without_event");
    }

    // DTM7 the acts are on the page's list and the capabilities; the route is listed; a page's
    // propose is 403 breaker_only, a seat's edit 403 page_only
    #[test]
    fn every_team_act_is_listed() {
        for act in TeamAct::ALL {
            assert_eq!(TeamAct::of(&json!({ "type": act.name() })), Some(act));
            assert!(crate::dev_flow_api::ACTS.contains(&act.name()));
            // on the list like the breakdown's: the page's arm answers a propose breaker_only
            assert!(crate::seat_input::PAGE_ACTS.contains(&act.name()));
        }
        assert!(crate::dev_flow_api::READS.contains(&crate::guard::DEV_FLOW_PROJECT_TEAM));
        assert!(crate::guard::ROUTES.contains(&crate::guard::DEV_FLOW_PROJECT_TEAM));
        assert_eq!(breaker_only().status, StatusCode::FORBIDDEN);
        assert_eq!(who_may(TeamAct::Edit), TeamWho::Page);
        assert_eq!(who_may(TeamAct::Propose), TeamWho::Breaker);
    }

    // DTM8 the doc names every act and field of the team (`team_field`)
    #[test]
    fn every_team_act_and_field_in_the_doc_exists() {
        let doc = include_str!("../docs/dev-flow-api.md");
        let takes = [
            (TEAM_PROPOSE, PROPOSE_TAKES),
            (TEAM_EDIT, EDIT_TAKES),
            (TEAM_RESTORE, RESTORE_TAKES),
        ];
        let mut fields = 0;
        for span in doc.split('`').skip(1).step_by(2) {
            let Some(f) = span.strip_prefix("team_field ") else {
                continue;
            };
            let (act, field) = f.split_once('.').expect("reason: field_without_act");
            let t = takes.iter().find(|(a, _)| *a == act);
            let named = t.is_some_and(|(_, w)| w.split(',').any(|x| x.trim() == field));
            assert!(named, "reason: doc_field_missing {act}.{field}");
            fields += 1;
        }
        assert!(fields >= 12, "reason: doc_not_read");
        for (act, _) in takes {
            assert!(
                doc.contains(&format!("`act {act}`")),
                "reason: doc_act_missing {act}"
            );
        }
        assert!(doc.contains("`GET /api/v1/dev-flow/projects/{id}/team`"));
    }
}
