//! FLOW 2.4.5 B 誰該動就叫誰 in the file (version [`V_CALLS`]; 做法 r5 §1, §3; 18992 r2c/r4b,
//! aeb5c r3/r4): what each seat is called to do now. The judgement is aibd's (`dev_flow_now`):
//! this part keeps it, and says which letter has still to go.
//!
//! - A row of `seat_calls` turns one call `on` or `off`; a call is its [`CallKey`], and it is on
//!   when its last row says so. A call that no longer holds gets an `off`; holding again it is a
//!   new `on`, so a new letter (its send key is the row's id): no reason has to be listed.
//! - [`FlowDb::calls_turn`] judges and writes under the file's write lock: nothing the judgement
//!   read changes before its rows are there.
//! - `seat_calls_sent`: the letter of an `on` row is in the message library. Written after it is
//!   there, never before, so a stop between the two sends the same key again.
//! - `head_seen`: a reviewer found the work changed after the done was handed in, and the head
//!   it has now (the done's own head again: it was put back).

use super::*;

/// The call holds from this row on.
pub const CALL_ON: &str = "on";
/// The call is taken back.
pub const CALL_OFF: &str = "off";
/// The seat is told by a letter.
pub const CALL_LETTER: &str = "letter";
/// The seat was told in the answer to its own ticket: no letter.
pub const CALL_REPLY: &str = "reply";
/// Why a row was written: the judgement.
pub const CALL_WHY_TURN: &str = "turn";
/// Why a row was written: the plugin was switched off.
pub const CALL_WHY_PLUGIN_OFF: &str = "plugin_off";
/// Why a row was written: the seat was started again and is told again.
pub const CALL_WHY_CALLED_BACK: &str = "called_back";
/// Why a row was written: the seat, started again after a stop, was told of this before. Its
/// letter says so: what is done is not done again.
pub const CALL_WHY_AGAIN: &str = "again";
/// Why a row was written: the plugin was switched off and on since. Its letter waits for the
/// person: what a plugin that was off let lie is not made up for.
pub const CALL_WHY_WAS_OFF: &str = "was_off";
/// Why a row was written: its project had not moved for long. Its letter waits for the person.
pub const CALL_WHY_OLD: &str = "old";

/// What a seat is called to do: the act on the item, the ticket it is about (none: no ticket
/// yet) and the item's last step (none: not claimed yet).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct CallKey {
    pub item: String,
    pub act: String,
    pub about: Option<String>,
    pub step: Option<String>,
}

/// One row of `seat_calls`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallRow {
    pub id: String,
    pub seat: String,
    pub key: CallKey,
    pub state: String,
    pub how: String,
    pub why: String,
    pub at: String,
}

/// A call the judgement wants on; `id` is its row's when it is a new one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallWant {
    pub id: String,
    pub key: CallKey,
    pub how: String,
    pub why: String,
}

/// What a turn left: the seat's calls on now (oldest first), and the rows this turn wrote.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CallTurn {
    pub on: Vec<CallRow>,
    pub opened: Vec<String>,
    pub closed: Vec<String>,
}

/// A seat named for an item now, and as what (3.3.7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedRow {
    pub item: String,
    pub role: Role,
    pub seat: String,
}

/// One row of `head_seen`: `head` is what the writer's branch was at for the done `done`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeadSeenRow {
    pub id: String,
    pub done: String,
    pub head: String,
    pub at: String,
}

const CALL_SELECT: &str =
    "SELECT c.id, c.seat, c.item, c.act, c.about, c.step, c.state, c.how, c.why, c.at
     FROM seat_calls c";

/// The row is an `on` and its call's last one.
pub(super) const CALL_IS_ON: &str = "c.state = 'on' AND c.rowid = (
    SELECT MAX(d.rowid) FROM seat_calls d
    WHERE d.seat = c.seat AND d.item = c.item AND d.act = c.act
      AND d.about IS c.about AND d.step IS c.step)";

fn call_from(r: &Row<'_>) -> rusqlite::Result<CallRow> {
    Ok(CallRow {
        id: r.get(0)?,
        seat: r.get(1)?,
        key: CallKey {
            item: r.get(2)?,
            act: r.get(3)?,
            about: r.get(4)?,
            step: r.get(5)?,
        },
        state: r.get(6)?,
        how: r.get(7)?,
        why: r.get(8)?,
        at: r.get(9)?,
    })
}

pub(super) fn calls_on_in(c: &Connection, seat: &str) -> rusqlite::Result<Vec<CallRow>> {
    let sql = format!("{CALL_SELECT} WHERE c.seat = ?1 AND {CALL_IS_ON} ORDER BY c.rowid");
    let mut st = c.prepare(&sql)?;
    let rows = st.query_map(params![seat], call_from)?;
    rows.collect()
}

/// The task itself, and the tasks of its project.
const OF_ITEM: &str = "= ?1";
const OF_PROJECT: &str = "IN (SELECT id FROM items WHERE project =
    (SELECT project FROM items WHERE id = ?1))";
const THE_PROJECT: &str = "(SELECT project FROM items WHERE id = ?1)";

/// When one of the items `of` (with `item`) last moved: whatever a seat, the person or AIB did
/// that can give someone their turn. A table added later for such a thing is to be added here.
fn moved_in(c: &Connection, of: &str, item: &str) -> rusqlite::Result<Option<String>> {
    let sql = format!(
        "SELECT MAX(at) FROM (
             SELECT MAX(at) AS at FROM steps WHERE item {of}
             UNION ALL SELECT MAX(at) FROM tickets WHERE item {of}
             UNION ALL SELECT MAX(at) FROM item_roles WHERE item {of}
             UNION ALL SELECT MAX(at) FROM item_testers WHERE item {of}
             UNION ALL SELECT MAX(at) FROM item_sendbacks WHERE item {of}
             UNION ALL SELECT MAX(at) FROM defers WHERE item {of}
             UNION ALL SELECT MAX(at) FROM item_prereqs WHERE item {of}
             UNION ALL SELECT MAX(at) FROM item_marks WHERE item {of}
             UNION ALL SELECT MAX(at) FROM afterclean_marks WHERE item {of}
             UNION ALL SELECT MAX(at) FROM guard_answers WHERE item {of}
             UNION ALL SELECT MAX(at) FROM cell_reports WHERE item {of}
             UNION ALL SELECT MAX(at) FROM resource_marks WHERE item {of}
             UNION ALL SELECT MAX(a.at) FROM wait_answers a JOIN waits w ON w.id = a.wait
                 WHERE w.item {of}
             UNION ALL SELECT MAX(at) FROM project_folders WHERE project = {THE_PROJECT}
             UNION ALL SELECT MAX(at) FROM rulebook_assigns WHERE project = {THE_PROJECT}
             UNION ALL SELECT MAX(last_alive) FROM spans WHERE kind = 'work'
                 AND run IN (SELECT 'task:' || id FROM items WHERE id {of}))"
    );
    c.query_row(&sql, params![item], |r| r.get(0))
}

fn insert_call(tx: &Transaction<'_>, r: &CallRow) -> rusqlite::Result<usize> {
    tx.execute(
        "INSERT INTO seat_calls (id, seat, item, act, about, step, state, how, why, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            r.id,
            r.seat,
            r.key.item,
            r.key.act,
            r.key.about,
            r.key.step,
            r.state,
            r.how,
            r.why,
            r.at
        ],
    )
}

/// The `off` of the call `on` (its id names the row it ends: a row is ended once).
fn end_call(tx: &Transaction<'_>, on: &CallRow, why: &str, at: &str) -> rusqlite::Result<usize> {
    let off = CallRow {
        id: format!("{}:{CALL_OFF}", on.id),
        state: CALL_OFF.to_owned(),
        why: why.to_owned(),
        at: at.to_owned(),
        ..on.clone()
    };
    insert_call(tx, &off)
}

/// The rows that bring the seat's calls from `on` to `want`, each wanted call once; what is in
/// both is left as it is.
fn turn_in(
    tx: &Transaction<'_>,
    seat: &str,
    on: &[CallRow],
    want: Vec<CallWant>,
    at: &str,
) -> rusqlite::Result<CallTurn> {
    let mut out = CallTurn::default();
    for c in on {
        if !want.iter().any(|w| w.key == c.key) {
            end_call(tx, c, CALL_WHY_TURN, at)?;
            out.closed.push(c.id.clone());
        }
    }
    let mut had: BTreeSet<CallKey> = on.iter().map(|c| c.key.clone()).collect();
    for w in want {
        if !had.insert(w.key.clone()) {
            continue;
        }
        let row = CallRow {
            id: w.id,
            seat: seat.to_owned(),
            key: w.key,
            state: CALL_ON.to_owned(),
            how: w.how,
            why: w.why,
            at: at.to_owned(),
        };
        insert_call(tx, &row)?;
        out.opened.push(row.id);
    }
    Ok(out)
}

thread_local! {
    /// This thread judges a turn: the writer waits for it, so a write from it would never end.
    static JUDGING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// [`JUDGING`] while it lives.
struct Judging;

impl Judging {
    fn begin() -> Judging {
        JUDGING.with(|j| j.set(true));
        Judging
    }
}

impl Drop for Judging {
    fn drop(&mut self) {
        JUDGING.with(|j| j.set(false));
    }
}

/// Whether this thread judges a turn now ([`FlowDb`]'s writer refuses its writes then).
pub(crate) fn judging() -> bool {
    JUDGING.with(std::cell::Cell::get)
}

impl FlowDb {
    /// One turn of `seat`'s calls. `judge` is given the calls on now and says the ones wanted;
    /// it runs on this thread while the file's write lock is held, so what it reads stays so
    /// until the rows are written. It only reads: a write from it is refused. None: something
    /// could not be read, and the rows stay as they are (R25).
    pub fn calls_turn(
        &self,
        seat: &str,
        at: &str,
        judge: impl FnOnce(&[CallRow]) -> Result<Option<Vec<CallWant>>>,
    ) -> Result<Option<CallTurn>> {
        if judging() {
            return Err(StoreError::Invalid("seat_calls: a turn inside a turn"));
        }
        let (on_tx, on_rx) = mpsc::sync_channel::<Vec<CallRow>>(1);
        let (want_tx, want_rx) = mpsc::sync_channel::<Vec<CallWant>>(1);
        let (seat, at) = (seat.to_owned(), at.to_owned());
        let wrote = self.write_later(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let on = calls_on_in(&tx, &seat)?;
            if on_tx.send(on.clone()).is_err() {
                return Ok(None);
            }
            // nothing wanted was said (not read, or the judge ended early): nothing is written
            let Ok(want) = want_rx.recv() else {
                return Ok(None);
            };
            let mut out = turn_in(&tx, &seat, &on, want, &at)?;
            out.on = calls_on_in(&tx, &seat)?;
            tx.commit()?;
            Ok(Some(out))
        })?;
        if let Ok(on) = on_rx.recv() {
            let said = {
                let _judging = Judging::begin();
                judge(&on)
            };
            match said {
                Ok(Some(want)) => {
                    // the writer gone: its own answer below says so
                    let _ = want_tx.send(want);
                }
                Ok(None) => drop(want_tx),
                Err(e) => {
                    drop(want_tx);
                    let _ = wrote.recv();
                    return Err(e);
                }
            }
        }
        wrote.recv().map_err(|_| StoreError::WriterGone)?
    }

    /// The seat's calls on now, oldest first.
    pub fn calls_on(&self, seat: &str) -> Result<Vec<CallRow>> {
        let c = self.read()?;
        Ok(calls_on_in(&c, seat)?)
    }

    /// The call row `id` while its call is on by it.
    pub fn call_on(&self, id: &str) -> Result<Option<CallRow>> {
        let c = self.read()?;
        let sql = format!("{CALL_SELECT} WHERE c.id = ?1 AND {CALL_IS_ON}");
        Ok(c.query_row(&sql, params![id], call_from).optional()?)
    }

    /// The seat's calls on whose letter is not in the message library yet, oldest first.
    pub fn calls_unsent(&self, seat: &str) -> Result<Vec<CallRow>> {
        let c = self.read()?;
        let sql = format!(
            "{CALL_SELECT} WHERE c.seat = ?1 AND c.how = 'letter' AND {CALL_IS_ON}
               AND NOT EXISTS (SELECT 1 FROM seat_calls_sent s WHERE s.call = c.id)
             ORDER BY c.rowid"
        );
        let mut st = c.prepare(&sql)?;
        let rows = st.query_map(params![seat], call_from)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Whether the call `key` of `seat` would be on for the first time since the plugin was
    /// switched off: the seat's last row is that end, and the task has not moved since.
    pub fn off_since(&self, seat: &str, key: &CallKey) -> Result<bool> {
        let c = self.read()?;
        let sql = format!("{CALL_SELECT} WHERE c.seat = ?1 ORDER BY c.rowid DESC LIMIT 1");
        let last = c.query_row(&sql, params![seat], call_from).optional()?;
        let Some(off) = last.filter(|r| r.why == CALL_WHY_PLUGIN_OFF) else {
            return Ok(false);
        };
        let moved = moved_in(&c, OF_ITEM, &key.item)?;
        Ok(moved.is_none_or(|at| at <= off.at))
    }

    /// When the task last moved ([`moved_in`]). None: never.
    pub fn moved_at(&self, item: &str) -> Result<Option<String>> {
        Ok(moved_in(&*self.read()?, OF_ITEM, item)?)
    }

    /// [`FlowDb::moved_at`] of whichever task of `item`'s project moved last.
    pub fn project_moved_at(&self, item: &str) -> Result<Option<String>> {
        Ok(moved_in(&*self.read()?, OF_PROJECT, item)?)
    }

    /// The letter of the call row `call` is in the message library (said once; again is nothing).
    pub fn call_sent(&self, call: &str, at: &str) -> Result<()> {
        let (call, at) = (call.to_owned(), at.to_owned());
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let had: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM seat_calls_sent WHERE call = ?1)",
                params![call],
                |r| r.get(0),
            )?;
            if !had {
                tx.execute(
                    "INSERT INTO seat_calls_sent (call, at) VALUES (?1, ?2)",
                    params![call, at],
                )?;
            }
            tx.commit()?;
            Ok(())
        })
    }

    /// Why the letter of the call row `call` did not go; `None`: it went, or is asked of nobody
    /// any more. Whether that is news. Kept while aibd runs: a start sends what is unsent again,
    /// and says it anew.
    pub fn call_untold(&self, call: &str, why: Option<&'static str>) -> bool {
        let mut all = self.untold.lock().unwrap_or_else(PoisonError::into_inner);
        match why {
            Some(w) => all.insert(call.to_owned(), w) != Some(w),
            None => all.remove(call).is_some(),
        }
    }

    /// The calls on now whose letter did not go, each with why, oldest first.
    pub fn calls_untold(&self) -> Result<Vec<(CallRow, &'static str)>> {
        let all = {
            let kept = self.untold.lock().unwrap_or_else(PoisonError::into_inner);
            kept.clone()
        };
        let mut out = Vec::new();
        for (id, why) in all {
            if let Some(row) = self.call_on(&id)? {
                out.push((row, why));
            }
        }
        out.sort_by(|a, b| (&a.0.at, &a.0.id).cmp(&(&b.0.at, &b.0.id)));
        Ok(out)
    }

    /// When the letter of the call row `call` went into the message library; none: not yet.
    pub fn call_sent_at(&self, call: &str) -> Result<Option<String>> {
        let c = self.read()?;
        Ok(c.query_row(
            "SELECT at FROM seat_calls_sent WHERE call = ?1",
            params![call],
            |r| r.get(0),
        )
        .optional()?)
    }

    /// The seat told last that `item` came back by the 不對 `verdict`: its call's letter is in the
    /// message library, or the answer to its own ticket said it. None: nobody yet.
    pub fn told_of_back(&self, item: &str, verdict: &str) -> Result<Option<String>> {
        let c = self.read()?;
        Ok(c.query_row(
            "SELECT c.seat FROM seat_calls c
             WHERE c.item = ?1 AND c.state = ?3 AND c.act IN ('claim', 'done')
               AND (c.how = ?4
                    OR EXISTS(SELECT 1 FROM seat_calls_sent s WHERE s.call = c.id))
               AND c.step = (SELECT id FROM steps WHERE item = ?1 AND ticket = ?2
                             ORDER BY rowid LIMIT 1)
             ORDER BY c.rowid DESC LIMIT 1",
            params![item, verdict, CALL_ON, CALL_REPLY],
            |r| r.get(0),
        )
        .optional()?)
    }

    /// Every seat named in a role of an item now.
    pub fn seats_named(&self) -> Result<Vec<String>> {
        let c = self.read()?;
        let mut st = c.prepare(
            "SELECT DISTINCT r.seat FROM item_roles r
             WHERE r.active = 1
               AND r.rowid = (SELECT MAX(q.rowid) FROM item_roles q
                              WHERE q.item = r.item AND q.role = r.role AND q.seat = r.seat)
             UNION
             SELECT t.seat FROM item_testers t
             WHERE t.active = 1
               AND t.rowid = (SELECT MAX(q.rowid) FROM item_testers q WHERE q.item = t.item)
             ORDER BY 1",
        )?;
        let rows = st.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Every seat with a call on.
    pub fn seats_called(&self) -> Result<Vec<String>> {
        let c = self.read()?;
        let sql = format!("SELECT DISTINCT c.seat FROM seat_calls c WHERE {CALL_IS_ON} ORDER BY 1");
        let mut st = c.prepare(&sql)?;
        let rows = st.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Every call on of `seat` (none: of every seat) taken back because of `why`; how many.
    pub fn calls_end(&self, seat: Option<&str>, why: &str, at: &str) -> Result<usize> {
        self.end_calls(seat, &[], why, at)
    }

    /// [`FlowDb::calls_end`] of `seat`, the rows `stay` left as they are.
    pub fn calls_end_but(&self, seat: &str, stay: &[String], why: &str, at: &str) -> Result<usize> {
        self.end_calls(Some(seat), stay, why, at)
    }

    fn end_calls(&self, seat: Option<&str>, stay: &[String], why: &str, at: &str) -> Result<usize> {
        let (seat, why, at) = (seat.map(str::to_owned), why.to_owned(), at.to_owned());
        let stay = stay.to_vec();
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let mut on: Vec<CallRow> = {
                let sql = format!(
                    "{CALL_SELECT} WHERE (?1 IS NULL OR c.seat = ?1) AND {CALL_IS_ON}
                     ORDER BY c.rowid"
                );
                let mut st = tx.prepare(&sql)?;
                let rows = st.query_map(params![seat], call_from)?;
                rows.collect::<rusqlite::Result<_>>()?
            };
            on.retain(|r| !stay.contains(&r.id));
            for r in &on {
                end_call(&tx, r, &why, &at)?;
            }
            tx.commit()?;
            Ok(on.len())
        })
    }

    /// Keep the head a reviewer found for a done; `false`: the last row of that done says it
    /// already, and nothing is written.
    pub fn head_seen(&self, r: HeadSeenRow) -> Result<bool> {
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if head_seen_in(&tx, &r.done)?.as_deref() == Some(r.head.as_str()) {
                return Ok(false);
            }
            tx.execute(
                "INSERT INTO head_seen (id, done, head, at) VALUES (?1, ?2, ?3, ?4)",
                params![r.id, r.done, r.head, r.at],
            )?;
            tx.commit()?;
            Ok(true)
        })
    }

    /// The head seen last for a done; none: no reviewer found it changed.
    pub fn head_seen_of(&self, done: &str) -> Result<Option<String>> {
        let c = self.read()?;
        Ok(head_seen_in(&c, done)?)
    }

    /// The items whose latest done `seat` wrote (the done's own `writer`, else who filed it),
    /// named to write them still or not, the one handed in first first.
    pub fn items_done_by(&self, seat: &str) -> Result<Vec<String>> {
        let c = self.read()?;
        let mut st = c.prepare(
            "SELECT t.item FROM tickets t
             LEFT JOIN ticket_checks k ON k.ticket = t.id
             WHERE t.kind = ?2
               AND t.rowid = (SELECT MAX(u.rowid) FROM tickets u
                              WHERE u.item = t.item AND u.kind = ?2)
               AND COALESCE(CASE WHEN json_valid(k.checks)
                                 THEN json_extract(k.checks, '$.writer.value') END, t.who) = ?1
             ORDER BY t.rowid",
        )?;
        let rows = st.query_map(params![seat, TicketKind::Done.as_str()], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// The items `seat` is named on now in any role, in every project, in the order named; one it
    /// both writes and reviews twice.
    pub fn items_named(&self, seat: &str) -> Result<Vec<String>> {
        let c = self.read()?;
        let mut st = c.prepare(
            "SELECT r.item FROM item_roles r
             WHERE r.seat = ?1 AND r.active = 1
               AND r.rowid = (SELECT MAX(q.rowid) FROM item_roles q
                              WHERE q.item = r.item AND q.role = r.role AND q.seat = r.seat)
             ORDER BY r.rowid",
        )?;
        let rows = st.query_map(params![seat], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Who is named for what in `project` now, in the order named (3.3.7). A role of another word
    /// is of none here.
    pub fn named_in(&self, project: &str) -> Result<Vec<NamedRow>> {
        let c = self.read()?;
        let mut st = c.prepare(
            "SELECT r.item, r.role, r.seat FROM items i CROSS JOIN item_roles r
             WHERE i.project = ?1 AND r.item = i.id AND r.active = 1
               AND r.rowid = (SELECT MAX(q.rowid) FROM item_roles q
                              WHERE q.item = r.item AND q.role = r.role AND q.seat = r.seat)
             ORDER BY r.rowid",
        )?;
        let rows = st.query_map(params![project], |r| {
            Ok((r.get(0)?, r.get::<_, String>(1)?, r.get(2)?))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (item, role, seat) = row?;
            if let Some(role) = Role::parse(&role) {
                out.push(NamedRow { item, role, seat });
            }
        }
        Ok(out)
    }

    /// The items `seat` is named for now as `role`, in every project, in the order named.
    pub fn items_of_seat(&self, seat: &str, role: Role) -> Result<Vec<String>> {
        let c = self.read()?;
        let mut st = c.prepare(
            "SELECT r.item FROM item_roles r
             WHERE r.seat = ?1 AND r.role = ?2 AND r.active = 1
               AND r.rowid = (SELECT MAX(q.rowid) FROM item_roles q
                              WHERE q.item = r.item AND q.role = r.role AND q.seat = r.seat)
             ORDER BY r.rowid",
        )?;
        let rows = st.query_map(params![seat, role.as_str()], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }
}

fn head_seen_in(c: &Connection, done: &str) -> rusqlite::Result<Option<String>> {
    c.query_row(
        "SELECT head FROM head_seen WHERE done = ?1 ORDER BY rowid DESC LIMIT 1",
        params![done],
        |r| r.get(0),
    )
    .optional()
}
