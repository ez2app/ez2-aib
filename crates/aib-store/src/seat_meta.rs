//! What reviving a seat needs (A11 S37): provider, role, cwd, model, resume
//! id, project and persona, written with the seat in one transaction so a
//! seat that exists can always be revived (1.x lost a cabin because only a
//! periodic snapshot carried this). The resume id comes later, when the CLI
//! reports it: one UPDATE plus a `seat.resume_id_filled` event, without a
//! seat revision (Seat is the API contract; a9136 11-13).

use crate::IdemKey;
use crate::{insert_event, NewEvent, Result, Seat, SeatCreate, Store, StoreError};
use rusqlite::{params, OptionalExtension, Row, Transaction};

/// A seat's revive data. `resume_id: None` means pending (not reported yet);
/// `Some("")` is refused, an empty string never stands for a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeatMeta {
    pub seat_id: String,
    pub provider: String,
    pub role: Option<String>,
    pub cwd: String,
    pub model: Option<String>,
    /// The model was chosen by hand (revive must pass it again).
    pub model_pinned: bool,
    pub resume_id: Option<String>,
    pub project_uid: Option<String>,
    pub persona_uid: Option<String>,
    pub brain_route: Option<String>,
    pub updated_at: String,
    /// `dgrs` / `safe` (migration 0005; `None` for a seat opened before it).
    pub mode: Option<String>,
    /// The main line the seat works on (Andy 11-14; the axis table is 2240e's).
    pub axis_id: Option<String>,
    /// The cabin the seat was opened in.
    pub cabin: Option<String>,
}

/// The part of a seat's row a brand switch reads and writes ([`Store::set_brand`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrandRow {
    pub provider: String,
    pub model: Option<String>,
    pub pinned: bool,
    pub resume_id: Option<String>,
}

impl BrandRow {
    pub fn of(m: &SeatMeta) -> BrandRow {
        BrandRow {
            provider: m.provider.clone(),
            model: m.model.clone(),
            pinned: m.model_pinned,
            resume_id: m.resume_id.clone(),
        }
    }
}

/// What [`Store::fill_resume_id`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResumeFill {
    /// Written now, with its event.
    Filled,
    /// Already this value: nothing written (a retry).
    AlreadySet,
    /// Already another value: nothing written.
    Conflict { existing: String },
    /// The seat has no revive data: nothing written.
    NoMeta,
}

/// Each persona and the newest start of a session of its seats that had a process.
const LAST_OPEN: &str = "SELECT m.persona_uid, MAX(x.started_at) FROM seat_meta m
     JOIN sessions x ON x.seat_id = m.seat_id
     WHERE m.persona_uid IS NOT NULL AND x.pid > 0
     GROUP BY m.persona_uid";

const COLS: &str = "seat_id, provider, role, cwd, model, model_pinned, resume_id, \
                    project_uid, persona_uid, brain_route, updated_at, mode, axis_id, cabin";

fn meta_of(r: &Row<'_>) -> rusqlite::Result<SeatMeta> {
    Ok(SeatMeta {
        seat_id: r.get(0)?,
        provider: r.get(1)?,
        role: r.get(2)?,
        cwd: r.get(3)?,
        model: r.get(4)?,
        model_pinned: r.get(5)?,
        resume_id: r.get(6)?,
        project_uid: r.get(7)?,
        persona_uid: r.get(8)?,
        brain_route: r.get(9)?,
        updated_at: r.get(10)?,
        mode: r.get(11)?,
        axis_id: r.get(12)?,
        cabin: r.get(13)?,
    })
}

/// Insert `m` for `seat_id` inside the seat's transaction.
pub(crate) fn insert_meta(tx: &Transaction<'_>, seat_id: &str, m: &SeatMeta) -> Result<()> {
    if m.seat_id != seat_id {
        return Err(StoreError::Invalid(
            "seat meta must belong to the seat it is written with",
        ));
    }
    if m.resume_id.as_deref() == Some("") {
        return Err(StoreError::Invalid(
            "an empty resume id is not a value; use None (pending)",
        ));
    }
    tx.execute(
        &format!(
            "INSERT INTO seat_meta ({COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)"
        ),
        params![
            m.seat_id,
            m.provider,
            m.role,
            m.cwd,
            m.model,
            m.model_pinned,
            m.resume_id,
            m.project_uid,
            m.persona_uid,
            m.brain_route,
            m.updated_at,
            m.mode,
            m.axis_id,
            m.cabin,
        ],
    )?;
    Ok(())
}

impl Store {
    /// Create a seat together with its revive data (see
    /// [`Store::create_seat`] for `event`, `idem`, `status`, `response`).
    /// One transaction: if `meta` is refused, nothing is written and the
    /// error is returned (the seat did not open).
    pub fn create_seat_with_meta(
        &self,
        seat: Seat,
        meta: SeatMeta,
        event: NewEvent,
        idem: Option<IdemKey>,
        status: u16,
        response: serde_json::Value,
    ) -> Result<SeatCreate> {
        self.create_seat_inner(seat, Some(meta), event, idem, status, response)
    }

    /// Record the resume id the CLI reported, once: an UPDATE plus a
    /// `seat.resume_id_filled` event (next sequence of the seat, assigned
    /// here) in one transaction. The event payload does not carry the id.
    pub fn fill_resume_id(
        &self,
        seat_id: &str,
        resume_id: &str,
        event_id: &str,
        occurred_at: &str,
    ) -> Result<ResumeFill> {
        if resume_id.is_empty() {
            return Err(StoreError::Invalid("an empty resume id is not a value"));
        }
        let (seat_id, resume_id) = (seat_id.to_string(), resume_id.to_string());
        let (event_id, occurred_at) = (event_id.to_string(), occurred_at.to_string());
        self.write(move |c| {
            let tx = c.transaction()?;
            let have: Option<Option<String>> = tx
                .query_row(
                    "SELECT resume_id FROM seat_meta WHERE seat_id = ?1",
                    params![seat_id],
                    |r| r.get(0),
                )
                .optional()?;
            let Some(have) = have else {
                return Ok(ResumeFill::NoMeta);
            };
            match have {
                Some(h) if h == resume_id => return Ok(ResumeFill::AlreadySet),
                Some(h) => return Ok(ResumeFill::Conflict { existing: h }),
                None => {}
            }
            tx.execute(
                "UPDATE seat_meta SET resume_id = ?2, updated_at = ?3 WHERE seat_id = ?1",
                params![seat_id, resume_id, occurred_at],
            )?;
            let last: i64 = tx.query_row(
                "SELECT COALESCE(MAX(sequence), 0) FROM events WHERE aggregate_id = ?1",
                params![seat_id],
                |r| r.get(0),
            )?;
            insert_event(
                &tx,
                &NewEvent {
                    event_id,
                    aggregate_type: "seat".into(),
                    aggregate_id: seat_id.clone(),
                    sequence: last + 1,
                    event_type: "seat.resume_id_filled".into(),
                    correlation_id: None,
                    occurred_at,
                    payload: serde_json::json!({ "field": "resume_id" }),
                },
            )?;
            tx.commit()?;
            Ok(ResumeFill::Filled)
        })
    }

    /// 1a93b 11-21 (519d0 06:45 point 2): the seat runs on `model` from its next start (a seat
    /// whose usage ran out is moved to another model and goes on in the same conversation).
    /// Pinned: a restart keeps it. One `seat.model_set` event in the same transaction. Answers
    /// whether the seat had revive data.
    pub fn set_model(
        &self,
        seat_id: &str,
        model: &str,
        event_id: &str,
        occurred_at: &str,
    ) -> Result<bool> {
        let said = serde_json::json!({ "model": model });
        self.set_model_said(seat_id, model, said, event_id, occurred_at)
    }

    /// [`Store::set_model`] with the `seat.model_set` event's payload given (a live switch says
    /// `{seat, from, to, by, restart: false}`, DESIGN-model-live r1).
    pub fn set_model_said(
        &self,
        seat_id: &str,
        model: &str,
        said: serde_json::Value,
        event_id: &str,
        occurred_at: &str,
    ) -> Result<bool> {
        if model.is_empty() {
            return Err(StoreError::Invalid("an empty model is not a value"));
        }
        let (seat_id, model) = (seat_id.to_string(), model.to_string());
        let (event_id, occurred_at) = (event_id.to_string(), occurred_at.to_string());
        self.write(move |c| {
            let tx = c.transaction()?;
            let n = tx.execute(
                "UPDATE seat_meta SET model = ?2, model_pinned = 1, updated_at = ?3 WHERE seat_id = ?1",
                params![seat_id, model, occurred_at],
            )?;
            if n == 0 {
                return Ok(false);
            }
            let last: i64 = tx.query_row(
                "SELECT COALESCE(MAX(sequence), 0) FROM events WHERE aggregate_id = ?1",
                params![seat_id],
                |r| r.get(0),
            )?;
            insert_event(
                &tx,
                &NewEvent {
                    event_id,
                    aggregate_type: "seat".into(),
                    aggregate_id: seat_id.clone(),
                    sequence: last + 1,
                    event_type: "seat.model_set".into(),
                    correlation_id: None,
                    occurred_at,
                    payload: said,
                },
            )?;
            tx.commit()?;
            Ok(true)
        })
    }

    /// A live switch that did not take puts back exactly what the seat had (r45 pv8, aeb5c
    /// 12-18: a seat on its brand's default stays on it, unpinned): `model` (`None`: the
    /// default) and `pinned` as they were. One `seat.model_set` event with `said` in the same
    /// transaction. Whether the seat is there.
    pub fn restore_model_said(
        &self,
        seat_id: &str,
        model: Option<&str>,
        pinned: bool,
        said: serde_json::Value,
        event_id: &str,
        occurred_at: &str,
    ) -> Result<bool> {
        if model == Some("") {
            return Err(StoreError::Invalid("an empty model is not a value"));
        }
        let (seat_id, model) = (seat_id.to_string(), model.map(str::to_string));
        let (event_id, occurred_at) = (event_id.to_string(), occurred_at.to_string());
        self.write(move |c| {
            let tx = c.transaction()?;
            let n = tx.execute(
                "UPDATE seat_meta SET model = ?2, model_pinned = ?3, updated_at = ?4 WHERE seat_id = ?1",
                params![seat_id, model, pinned, occurred_at],
            )?;
            if n == 0 {
                return Ok(false);
            }
            let last: i64 = tx.query_row(
                "SELECT COALESCE(MAX(sequence), 0) FROM events WHERE aggregate_id = ?1",
                params![seat_id],
                |r| r.get(0),
            )?;
            insert_event(
                &tx,
                &NewEvent {
                    event_id,
                    aggregate_type: "seat".into(),
                    aggregate_id: seat_id.clone(),
                    sequence: last + 1,
                    event_type: "seat.model_set".into(),
                    correlation_id: None,
                    occurred_at,
                    payload: said,
                },
            )?;
            tx.commit()?;
            Ok(true)
        })
    }

    /// r41 perm.switch (9ad07 12-16): the seat runs in `mode` from its next start, only when it
    /// is in `expected` now (another change meanwhile: `Ok(false)`, nothing written). One
    /// `seat.mode_set {from, to}` event in the same transaction.
    pub fn set_mode(
        &self,
        seat_id: &str,
        mode: &str,
        expected: &str,
        event_id: &str,
        occurred_at: &str,
    ) -> Result<bool> {
        if mode.is_empty() || expected.is_empty() {
            return Err(StoreError::Invalid("an empty mode is not a value"));
        }
        let (seat_id, mode, expected) =
            (seat_id.to_string(), mode.to_string(), expected.to_string());
        let (event_id, occurred_at) = (event_id.to_string(), occurred_at.to_string());
        self.write(move |c| {
            let tx = c.transaction()?;
            let n = tx.execute(
                "UPDATE seat_meta SET mode = ?2, updated_at = ?4 WHERE seat_id = ?1 AND mode = ?3",
                params![seat_id, mode, expected, occurred_at],
            )?;
            if n == 0 {
                return Ok(false);
            }
            let last: i64 = tx.query_row(
                "SELECT COALESCE(MAX(sequence), 0) FROM events WHERE aggregate_id = ?1",
                params![seat_id],
                |r| r.get(0),
            )?;
            insert_event(
                &tx,
                &NewEvent {
                    event_id,
                    aggregate_type: "seat".into(),
                    aggregate_id: seat_id.clone(),
                    sequence: last + 1,
                    event_type: "seat.mode_set".into(),
                    correlation_id: None,
                    occurred_at,
                    payload: serde_json::json!({ "from": expected, "to": mode }),
                },
            )?;
            tx.commit()?;
            Ok(true)
        })
    }

    /// r43 seat_brand_set (18992 DESIGN-seat-brand-set r1, afb95 L4): the seat's brand, model,
    /// its pin and the kept conversation, written only from `from` exactly as read (another
    /// change meanwhile: `Ok(false)`, nothing written). Going back writes `to` → `from` the
    /// same way, so it can only reach the row as it was. One `seat.brand_set {from, to, back}`
    /// event (brands only, no model or id) in the same transaction.
    pub fn set_brand(
        &self,
        seat_id: &str,
        from: &BrandRow,
        to: &BrandRow,
        back: bool,
        event_id: &str,
        occurred_at: &str,
    ) -> Result<bool> {
        if to.provider.is_empty() || from.provider.is_empty() {
            return Err(StoreError::Invalid("an empty brand is not a value"));
        }
        let (seat_id, from, to) = (seat_id.to_string(), from.clone(), to.clone());
        let (event_id, occurred_at) = (event_id.to_string(), occurred_at.to_string());
        self.write(move |c| {
            let tx = c.transaction()?;
            let n = tx.execute(
                "UPDATE seat_meta SET provider = ?2, model = ?3, model_pinned = ?4, resume_id = ?5, \
                 updated_at = ?6 WHERE seat_id = ?1 AND provider = ?7 AND model IS ?8 \
                 AND model_pinned = ?9 AND resume_id IS ?10",
                params![
                    seat_id,
                    to.provider,
                    to.model,
                    to.pinned,
                    to.resume_id,
                    occurred_at,
                    from.provider,
                    from.model,
                    from.pinned,
                    from.resume_id
                ],
            )?;
            if n == 0 {
                return Ok(false);
            }
            let last: i64 = tx.query_row(
                "SELECT COALESCE(MAX(sequence), 0) FROM events WHERE aggregate_id = ?1",
                params![seat_id],
                |r| r.get(0),
            )?;
            insert_event(
                &tx,
                &NewEvent {
                    event_id,
                    aggregate_type: "seat".into(),
                    aggregate_id: seat_id.clone(),
                    sequence: last + 1,
                    event_type: "seat.brand_set".into(),
                    correlation_id: None,
                    occurred_at,
                    payload: serde_json::json!({ "from": from.provider, "to": to.provider, "back": back }),
                },
            )?;
            tx.commit()?;
            Ok(true)
        })
    }

    /// §8 8b-2 (6770f, DESIGN-merge r1 §4a-3 / §4b-1): a seat opened or revived takes the
    /// persona / brain a merge set for its next open. A field given `None` keeps the seat's
    /// own. One `seat.identity_switched {persona_from, persona_to, brain_switched, batch_id}`
    /// event in the same transaction (the brain's route is not written into the event).
    /// Answers whether the seat had a row.
    pub fn switch_identity(
        &self,
        seat_id: &str,
        persona: Option<&str>,
        brain_route: Option<&str>,
        batch_id: &str,
        event_id: &str,
        occurred_at: &str,
    ) -> Result<bool> {
        if persona.is_none() && brain_route.is_none() {
            return Err(StoreError::Invalid("a persona or a brain to switch to"));
        }
        if persona.is_some_and(str::is_empty) || brain_route.is_some_and(str::is_empty) {
            return Err(StoreError::Invalid(
                "an empty persona or brain is not a value",
            ));
        }
        let (seat_id, persona, brain) = (
            seat_id.to_string(),
            persona.map(str::to_string),
            brain_route.map(str::to_string),
        );
        let (batch_id, event_id, occurred_at) = (
            batch_id.to_string(),
            event_id.to_string(),
            occurred_at.to_string(),
        );
        self.write(move |c| {
            let tx = c.transaction()?;
            let from: Option<Option<String>> = tx
                .query_row(
                    "SELECT persona_uid FROM seat_meta WHERE seat_id = ?1",
                    params![seat_id],
                    |r| r.get(0),
                )
                .optional()?;
            let Some(from) = from else {
                return Ok(false);
            };
            tx.execute(
                "UPDATE seat_meta SET persona_uid = COALESCE(?2, persona_uid), \
                 brain_route = COALESCE(?3, brain_route), updated_at = ?4 WHERE seat_id = ?1",
                params![seat_id, persona, brain, occurred_at],
            )?;
            let last: i64 = tx.query_row(
                "SELECT COALESCE(MAX(sequence), 0) FROM events WHERE aggregate_id = ?1",
                params![seat_id],
                |r| r.get(0),
            )?;
            insert_event(
                &tx,
                &NewEvent {
                    event_id,
                    aggregate_type: "seat".into(),
                    aggregate_id: seat_id.clone(),
                    sequence: last + 1,
                    event_type: "seat.identity_switched".into(),
                    correlation_id: None,
                    occurred_at,
                    payload: serde_json::json!({
                        "persona_from": from,
                        "persona_to": persona,
                        "brain_switched": brain.is_some(),
                        "batch_id": batch_id,
                    }),
                },
            )?;
            tx.commit()?;
            Ok(true)
        })
    }

    /// seat_clear (1a93b DESIGN-seat-clear r1 §5 step 4): put `new` in place of `old` (the id
    /// read before the clear; `None` = none was kept), with a `seat.resume_id_swapped` event
    /// that does not carry either id. `false` (nothing written) when the seat has no revive row
    /// or holds another id now.
    pub fn swap_resume_id(
        &self,
        seat_id: &str,
        old: Option<&str>,
        new: &str,
        event_id: &str,
        occurred_at: &str,
    ) -> Result<bool> {
        if new.is_empty() {
            return Err(StoreError::Invalid("an empty resume id is not a value"));
        }
        let (seat_id, new) = (seat_id.to_string(), new.to_string());
        let old = old.map(str::to_string);
        let (event_id, occurred_at) = (event_id.to_string(), occurred_at.to_string());
        self.write(move |c| {
            let tx = c.transaction()?;
            let n = tx.execute(
                "UPDATE seat_meta SET resume_id = ?2, updated_at = ?3 WHERE seat_id = ?1 AND resume_id IS ?4",
                params![seat_id, new, occurred_at, old],
            )?;
            if n == 0 {
                return Ok(false);
            }
            let last: i64 = tx.query_row(
                "SELECT COALESCE(MAX(sequence), 0) FROM events WHERE aggregate_id = ?1",
                params![seat_id],
                |r| r.get(0),
            )?;
            insert_event(
                &tx,
                &NewEvent {
                    event_id,
                    aggregate_type: "seat".into(),
                    aggregate_id: seat_id.clone(),
                    sequence: last + 1,
                    event_type: "seat.resume_id_swapped".into(),
                    correlation_id: None,
                    occurred_at,
                    payload: serde_json::json!({ "field": "resume_id" }),
                },
            )?;
            tx.commit()?;
            Ok(true)
        })
    }

    pub fn seat_meta(&self, seat_id: &str) -> Result<Option<SeatMeta>> {
        let c = self.read()?;
        Ok(c.query_row(
            &format!("SELECT {COLS} FROM seat_meta WHERE seat_id = ?1"),
            params![seat_id],
            meta_of,
        )
        .optional()?)
    }

    /// Every seat's revive data, in seat order (oldest seat first, as
    /// [`Store::seats`]); a seat without any is not listed.
    pub fn seat_metas(&self) -> Result<Vec<SeatMeta>> {
        let c = self.read()?;
        let cols = COLS
            .split(", ")
            .map(|k| format!("m.{k}"))
            .collect::<Vec<_>>()
            .join(", ");
        let mut st = c.prepare(&format!(
            "SELECT {cols} FROM seat_meta m JOIN seats s ON s.seat_id = m.seat_id
             ORDER BY s.created_at, s.seat_id"
        ))?;
        let rows = st.query_map([], meta_of)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// When each persona last began work (9ad07 DESIGN-r40-pick-recent §資料, Andy 12-16 「最近開過」):
    /// the newest `started_at` of a session that started (a process, `pid` > 0: not one still
    /// queued nor one that failed to spawn) of any of its seats; a persona none of whose seats
    /// ever started is not listed. `started_at` is aibd's UTC RFC 3339, so the newest is the
    /// greatest.
    pub fn persona_last_open(&self) -> Result<std::collections::BTreeMap<String, String>> {
        let c = self.read()?;
        let mut st = c.prepare(LAST_OPEN)?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// The seat a revived one continues (A11 S41 rule 6): the newest other
    /// seat with the same resume id, never `except` itself.
    pub fn previous_seat_with_resume(
        &self,
        resume_id: &str,
        except: &str,
    ) -> Result<Option<SeatMeta>> {
        let c = self.read()?;
        let cols = COLS
            .split(", ")
            .map(|k| format!("m.{k}"))
            .collect::<Vec<_>>()
            .join(", ");
        Ok(c.query_row(
            &format!(
                "SELECT {cols} FROM seat_meta m JOIN seats s ON s.seat_id = m.seat_id
                 WHERE m.resume_id = ?1 AND m.seat_id != ?2
                 ORDER BY s.created_at DESC, m.seat_id DESC LIMIT 1"
            ),
            params![resume_id, except],
            meta_of,
        )
        .optional()?)
    }
}
