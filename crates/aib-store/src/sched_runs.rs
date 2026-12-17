//! Seat schedules' runs (r46; DESIGN-seat-schedule-9ad07-1218 §5, r1, r2 S1 S2): one row per
//! run a schedule had, missed, or was pressed for, in the messages library.
//!
//! - `run_key` is unique: a schedule's run is `<id>|<local date>|<HH:MM>` (afb95 S1), so the
//!   same run is had at most once whatever the clock, the time zone or a repeated hour does; a
//!   missed batch is `<id>|missed|…`, a manual run `<id>|manual|…`.
//! - The row is written before the sentence is sent (`sending`) and finished after it (r1): a
//!   row left at `sending` counts as a run.
//! - What was typed is never kept: the schedule id and the first 12 hex of its SHA-256 only.

use crate::{params, Connection, MessageDb, OptionalExtension, Result};

/// The states a run row takes.
pub const SENDING: &str = "sending";
pub const SENT: &str = "sent";
pub const DONE: &str = "done";
pub const WAITING: &str = "waiting";
pub const NOT_SENT: &str = "not_sent";
pub const MISSED: &str = "missed";
/// The states that count toward a schedule's n times (a manual run never does).
pub const COUNTED: [&str; 4] = [SENDING, SENT, DONE, WAITING];
/// A page of runs.
pub const RUNS_PAGE: usize = 20;

/// One run row.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SchedRun {
    pub row_id: i64,
    pub sched_id: String,
    pub seat_id: String,
    pub run_key: String,
    /// when it was due (unix seconds; a manual run: when it was pressed)
    pub due_at: i64,
    /// the local date and time of the slot (`YYYY-MM-DD`, `HH:MM`)
    pub local_day: String,
    pub slot: String,
    pub state: String,
    pub why: String,
    pub manual: bool,
    /// a missed row: how many times passed with no run
    pub missed: u32,
    /// a missed row whose schedule runs once after (S2)
    pub catch_up: bool,
    pub text_sha12: String,
    pub session_id: String,
    pub began_at: i64,
    pub ended_at: Option<i64>,
}

pub(crate) fn add_tables(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS seat_schedule_runs (
            row_id INTEGER PRIMARY KEY AUTOINCREMENT,
            sched_id TEXT NOT NULL,
            seat_id TEXT NOT NULL,
            run_key TEXT NOT NULL UNIQUE,
            due_at INTEGER NOT NULL,
            local_day TEXT NOT NULL,
            slot TEXT NOT NULL,
            state TEXT NOT NULL,
            why TEXT NOT NULL DEFAULT '',
            manual INTEGER NOT NULL DEFAULT 0,
            missed INTEGER NOT NULL DEFAULT 0,
            catch_up INTEGER NOT NULL DEFAULT 0,
            text_sha12 TEXT NOT NULL DEFAULT '',
            session_id TEXT NOT NULL DEFAULT '',
            began_at INTEGER NOT NULL,
            ended_at INTEGER
        );
        CREATE INDEX IF NOT EXISTS seat_schedule_runs_of ON seat_schedule_runs(sched_id, row_id);",
    )?;
    Ok(())
}

const COLS: &str = "row_id, sched_id, seat_id, run_key, due_at, local_day, slot, state, why, \
                    manual, missed, catch_up, text_sha12, session_id, began_at, ended_at";

fn row_of(r: &rusqlite::Row<'_>) -> rusqlite::Result<SchedRun> {
    Ok(SchedRun {
        row_id: r.get(0)?,
        sched_id: r.get(1)?,
        seat_id: r.get(2)?,
        run_key: r.get(3)?,
        due_at: r.get(4)?,
        local_day: r.get(5)?,
        slot: r.get(6)?,
        state: r.get(7)?,
        why: r.get(8)?,
        manual: r.get::<_, i64>(9)? != 0,
        missed: u32::try_from(r.get::<_, i64>(10)?).unwrap_or(u32::MAX),
        catch_up: r.get::<_, i64>(11)? != 0,
        text_sha12: r.get(12)?,
        session_id: r.get(13)?,
        began_at: r.get(14)?,
        ended_at: r.get(15)?,
    })
}

impl MessageDb {
    /// Write a run row first: `Some(row_id)`, or `None` when its `run_key` was had already
    /// (that run is not had again, S1).
    pub fn sched_run_begin(&self, run: SchedRun) -> Result<Option<i64>> {
        self.write(move |c| {
            let n = c.execute(
                "INSERT OR IGNORE INTO seat_schedule_runs (sched_id, seat_id, run_key, due_at,
                    local_day, slot, state, why, manual, missed, catch_up, text_sha12,
                    session_id, began_at, ended_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                params![
                    run.sched_id,
                    run.seat_id,
                    run.run_key,
                    run.due_at,
                    run.local_day,
                    run.slot,
                    run.state,
                    run.why,
                    i64::from(run.manual),
                    i64::from(run.missed),
                    i64::from(run.catch_up),
                    run.text_sha12,
                    run.session_id,
                    run.began_at,
                    run.ended_at,
                ],
            )?;
            Ok((n == 1).then(|| c.last_insert_rowid()))
        })
    }

    /// A run row's end: its state, why, when it ended and the session it went to.
    pub fn sched_run_end(
        &self,
        row_id: i64,
        state: &str,
        why: &str,
        ended_at: Option<i64>,
        session_id: &str,
    ) -> Result<()> {
        let (state, why, session) = (state.to_owned(), why.to_owned(), session_id.to_owned());
        self.write(move |c| {
            c.execute(
                "UPDATE seat_schedule_runs SET state = ?2, why = ?3, ended_at = ?4,
                    session_id = CASE WHEN ?5 = '' THEN session_id ELSE ?5 END
                 WHERE row_id = ?1",
                params![row_id, state, why, ended_at, session],
            )?;
            Ok(())
        })
    }

    /// The latest due time of a schedule's runs and missed rows (manual runs left out): where
    /// its next look starts.
    pub fn sched_last_due(&self, sched_id: &str) -> Result<Option<i64>> {
        let c = self.read()?;
        let due = c
            .query_row(
                "SELECT MAX(due_at) FROM seat_schedule_runs WHERE sched_id = ?1 AND manual = 0",
                params![sched_id],
                |r| r.get::<_, Option<i64>>(0),
            )
            .optional()?;
        Ok(due.flatten())
    }

    /// How many runs of a schedule count toward its n times ([`COUNTED`], manual ones never).
    pub fn sched_counted(&self, sched_id: &str) -> Result<u32> {
        let c = self.read()?;
        let n: i64 = c.query_row(
            "SELECT COUNT(*) FROM seat_schedule_runs
             WHERE sched_id = ?1 AND manual = 0 AND state IN (?2, ?3, ?4, ?5)",
            params![sched_id, COUNTED[0], COUNTED[1], COUNTED[2], COUNTED[3]],
            |r| r.get(0),
        )?;
        Ok(u32::try_from(n).unwrap_or(u32::MAX))
    }

    /// A schedule's rows still going on: waiting for its seat's turn to end, or sent and its
    /// turn not over yet.
    pub fn sched_open(&self, sched_id: &str) -> Result<Vec<SchedRun>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!(
            "SELECT {COLS} FROM seat_schedule_runs
             WHERE sched_id = ?1 AND state IN (?2, ?3) ORDER BY row_id"
        ))?;
        let rows = st
            .query_map(params![sched_id, WAITING, SENT], row_of)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// One page of a schedule's runs, newest first, before `before` (a row id) when given.
    pub fn sched_runs_page(&self, sched_id: &str, before: Option<i64>) -> Result<Vec<SchedRun>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!(
            "SELECT {COLS} FROM seat_schedule_runs
             WHERE sched_id = ?1 AND row_id < ?2 ORDER BY row_id DESC LIMIT ?3"
        ))?;
        let rows = st
            .query_map(
                params![
                    sched_id,
                    before.unwrap_or(i64::MAX),
                    i64::try_from(RUNS_PAGE).unwrap_or(20)
                ],
                row_of,
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> (tempfile::TempDir, MessageDb) {
        let d = tempfile::tempdir().unwrap();
        let m = MessageDb::open(&d.path().join("messages.sqlite")).unwrap();
        (d, m)
    }

    fn run(key: &str, due: i64, state: &str, manual: bool) -> SchedRun {
        SchedRun {
            sched_id: "sc_a".into(),
            seat_id: "seat_a".into(),
            run_key: key.into(),
            due_at: due,
            local_day: "2026-12-21".into(),
            slot: "09:00".into(),
            state: state.into(),
            manual,
            began_at: due,
            ..SchedRun::default()
        }
    }

    /// S1: a run key is had once; counted runs leave manual ones and the ones not sent out;
    /// the last due leaves manual runs out; open runs are the sent and waiting ones, by hand
    /// or not; a page is newest first, 20 at most.
    #[test]
    fn a_run_key_is_had_once_and_only_real_runs_count() {
        let (_d, m) = db();
        let a = m
            .sched_run_begin(run("sc_a|2026-12-21|09:00", 100, SENDING, false))
            .unwrap();
        assert!(a.is_some());
        assert_eq!(
            m.sched_run_begin(run("sc_a|2026-12-21|09:00", 100, SENDING, false))
                .unwrap(),
            None,
            "reason: key_had_twice"
        );
        let b = m
            .sched_run_begin(run("sc_a|2026-12-22|09:00", 200, SENDING, false))
            .unwrap();
        m.sched_run_end(b.unwrap(), NOT_SENT, "seat_not_running", Some(201), "")
            .unwrap();
        let hand = m
            .sched_run_begin(run("sc_a|manual|300|x", 300, SENT, true))
            .unwrap();
        let w = m
            .sched_run_begin(run("sc_a|2026-12-23|09:00", 250, WAITING, false))
            .unwrap();
        assert_eq!(m.sched_counted("sc_a").unwrap(), 2, "reason: counted_wrong");
        assert_eq!(
            m.sched_last_due("sc_a").unwrap(),
            Some(250),
            "reason: manual_moves_last"
        );
        assert_eq!(m.sched_last_due("sc_b").unwrap(), None);
        m.sched_run_end(a.unwrap(), SENT, "", None, "ses_1")
            .unwrap();
        let open: Vec<i64> = m
            .sched_open("sc_a")
            .unwrap()
            .iter()
            .map(|r| r.row_id)
            .collect();
        // a run sent by hand is followed to its end too
        assert_eq!(open, vec![a.unwrap(), hand.unwrap(), w.unwrap()]);
        for i in 0..30 {
            m.sched_run_begin(run(&format!("sc_a|manual|{i}"), 400 + i, SENT, true))
                .unwrap();
        }
        let p = m.sched_runs_page("sc_a", None).unwrap();
        assert_eq!(p.len(), RUNS_PAGE);
        assert!(p.windows(2).all(|w| w[0].row_id > w[1].row_id));
        let next = m
            .sched_runs_page("sc_a", Some(p[RUNS_PAGE - 1].row_id))
            .unwrap();
        assert_eq!(next.len(), 34 - RUNS_PAGE);
        let first = m.sched_runs_page("sc_a", Some(a.unwrap() + 1)).unwrap();
        assert_eq!(first[0].session_id, "ses_1");
        assert_eq!(first[0].state, SENT);
    }
}
