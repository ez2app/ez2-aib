//! 暫時提權 (DESIGN-perm-four-18992-1219-r4 §一 6): each time a seat asked for, or was given, a
//! higher permission for a time, one row: from where, to where, how long, what the owner signed,
//! and how it ended.
//!
//! A seat that is to go down when its turn ends has a row in `perm_lower` from the press on, so an
//! aibd that ends meanwhile does it at its next start.
//!
//! Tables only ever added (an older aibd never reads them). Written only by aibd. What the
//! fields mean and when a row may move is aibd's (`aibd::perm_raise`); here a row moves only
//! from the state its writer read ([`MessageDb::raise_move`]). The row is a record a program of
//! this user can write: what it may give is bound by the signature in it, never by the row.

use crate::{MessageDb, Result, StoreError};
use rusqlite::{params, Connection, OptionalExtension};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS perm_raise (
    raise_id    TEXT PRIMARY KEY,
    seat_id     TEXT NOT NULL,
    state       TEXT NOT NULL,
    from_base   TEXT NOT NULL,
    from_items  TEXT NOT NULL,
    to_base     TEXT NOT NULL,
    to_items    TEXT NOT NULL,
    target_json TEXT,
    why         TEXT NOT NULL,
    why_sha     TEXT NOT NULL,
    words       TEXT,
    hold        TEXT,
    asked_at    INTEGER NOT NULL,
    at          INTEGER,
    latest      INTEGER,
    took_at     INTEGER,
    until       INTEGER,
    seen_at     INTEGER,
    now_base    TEXT,
    now_items   TEXT,
    ticket      TEXT,
    sig         TEXT,
    by          TEXT,
    over_why    TEXT,
    over_at     INTEGER
);
CREATE INDEX IF NOT EXISTS perm_raise_seat ON perm_raise (seat_id, asked_at);
CREATE UNIQUE INDEX IF NOT EXISTS perm_raise_one_open ON perm_raise (seat_id) WHERE state != 'over';
CREATE TABLE IF NOT EXISTS perm_lower (
    seat_id     TEXT PRIMARY KEY,
    base        TEXT NOT NULL,
    items       TEXT NOT NULL,
    why         TEXT NOT NULL,
    at          INTEGER NOT NULL
);
";

/// Add the tables when one is missing (every open; nothing when they are there).
pub(crate) fn add_tables(conn: &Connection) -> Result<()> {
    conn.execute_batch(SCHEMA)?;
    Ok(())
}

/// The states of a row. At most one of a seat's rows is not `over`.
pub const RAISE_STATES: [&str; 6] = ["asked", "waiting", "on", "parked", "unstopped", "over"];

/// A seat that goes down to `base` with `items` when its turn ends (unix seconds: since when).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermLower {
    pub seat_id: String,
    pub base: String,
    pub items: String,
    pub why: String,
    pub at: i64,
}

/// One raise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermRaise {
    pub raise_id: String,
    pub seat_id: String,
    pub state: String,
    pub from_base: String,
    pub from_items: String,
    pub to_base: String,
    pub to_items: String,
    pub target_json: Option<String>,
    /// The seat's own reason (one line); never in the window or in an event.
    pub why: String,
    pub why_sha: String,
    /// The window's own words, which the signature is checked against.
    pub words: Option<String>,
    pub hold: Option<String>,
    /// Unix seconds, all of them.
    pub asked_at: i64,
    pub at: Option<i64>,
    pub latest: Option<i64>,
    pub took_at: Option<i64>,
    pub until: Option<i64>,
    pub seen_at: Option<i64>,
    /// What it really held when aibd closed.
    pub now_base: Option<String>,
    pub now_items: Option<String>,
    pub ticket: Option<String>,
    pub sig: Option<String>,
    pub by: Option<String>,
    pub over_why: Option<String>,
    pub over_at: Option<i64>,
}

const COLS: &str = "raise_id, seat_id, state, from_base, from_items, to_base, to_items, \
                    target_json, why, why_sha, words, hold, asked_at, at, latest, took_at, \
                    until, seen_at, now_base, now_items, ticket, sig, by, over_why, over_at";

fn from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<PermRaise> {
    Ok(PermRaise {
        raise_id: r.get(0)?,
        seat_id: r.get(1)?,
        state: r.get(2)?,
        from_base: r.get(3)?,
        from_items: r.get(4)?,
        to_base: r.get(5)?,
        to_items: r.get(6)?,
        target_json: r.get(7)?,
        why: r.get(8)?,
        why_sha: r.get(9)?,
        words: r.get(10)?,
        hold: r.get(11)?,
        asked_at: r.get(12)?,
        at: r.get(13)?,
        latest: r.get(14)?,
        took_at: r.get(15)?,
        until: r.get(16)?,
        seen_at: r.get(17)?,
        now_base: r.get(18)?,
        now_items: r.get(19)?,
        ticket: r.get(20)?,
        sig: r.get(21)?,
        by: r.get(22)?,
        over_why: r.get(23)?,
        over_at: r.get(24)?,
    })
}

fn checked(r: &PermRaise) -> Result<()> {
    let key = |s: &str| crate::ranks::key_ok(s);
    let ok = key(&r.raise_id)
        && key(&r.seat_id)
        && key(&r.from_base)
        && key(&r.to_base)
        && RAISE_STATES.contains(&r.state.as_str());
    if ok {
        Ok(())
    } else {
        Err(StoreError::Invalid("perm_raise row"))
    }
}

fn insert(c: &Connection, r: &PermRaise) -> rusqlite::Result<usize> {
    c.execute(
        &format!(
            "INSERT INTO perm_raise ({COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10,
             ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25)"
        ),
        params![
            r.raise_id,
            r.seat_id,
            r.state,
            r.from_base,
            r.from_items,
            r.to_base,
            r.to_items,
            r.target_json,
            r.why,
            r.why_sha,
            r.words,
            r.hold,
            r.asked_at,
            r.at,
            r.latest,
            r.took_at,
            r.until,
            r.seen_at,
            r.now_base,
            r.now_items,
            r.ticket,
            r.sig,
            r.by,
            r.over_why,
            r.over_at
        ],
    )
}

impl MessageDb {
    /// A new row. `false`: the seat has one that is not over.
    pub fn raise_put(&self, r: &PermRaise) -> Result<bool> {
        checked(r)?;
        let r = r.clone();
        self.write(move |c| {
            let open: i64 = c.query_row(
                "SELECT count(*) FROM perm_raise WHERE seat_id = ?1 AND state != 'over'",
                params![r.seat_id],
                |x| x.get(0),
            )?;
            Ok(open == 0 && insert(c, &r)? == 1)
        })
    }

    /// Write `to` over the row its writer read as `was`: nothing when its state moved meanwhile.
    /// Who asked, from where, to where and why never change.
    pub fn raise_move(&self, was: &str, to: &PermRaise) -> Result<bool> {
        checked(to)?;
        let (was, r) = (was.to_owned(), to.clone());
        self.write(move |c| {
            let n = c.execute(
                "UPDATE perm_raise SET state = ?3, words = ?4, hold = ?5, at = ?6, latest = ?7,
                 took_at = ?8, until = ?9, seen_at = ?10, now_base = ?11, now_items = ?12,
                 ticket = ?13, sig = ?14, by = ?15, over_why = ?16, over_at = ?17
                 WHERE raise_id = ?1 AND state = ?2",
                params![
                    r.raise_id,
                    was,
                    r.state,
                    r.words,
                    r.hold,
                    r.at,
                    r.latest,
                    r.took_at,
                    r.until,
                    r.seen_at,
                    r.now_base,
                    r.now_items,
                    r.ticket,
                    r.sig,
                    r.by,
                    r.over_why,
                    r.over_at
                ],
            )?;
            Ok(n == 1)
        })
    }

    /// One row moves from `was` to `end` and another, over already, is put beside it: both or
    /// neither.
    pub fn raise_replace(&self, was: &str, end: &PermRaise, put: &PermRaise) -> Result<bool> {
        checked(end)?;
        checked(put)?;
        if end.state != "over" || !matches!(put.state.as_str(), "over" | "unstopped") {
            return Err(StoreError::Invalid(
                "the first ends; the second is over or unstopped",
            ));
        }
        let (was, e, p) = (was.to_owned(), end.clone(), put.clone());
        self.write(move |c| {
            let tx = c.transaction()?;
            let n = tx.execute(
                "UPDATE perm_raise SET state = 'over', over_why = ?3, over_at = ?4
                 WHERE raise_id = ?1 AND state = ?2",
                params![e.raise_id, was, e.over_why, e.over_at],
            )?;
            if n != 1 {
                return Ok(false);
            }
            insert(&tx, &p)?;
            tx.commit()?;
            Ok(true)
        })
    }

    /// The seat is to go down: written over an earlier one of it.
    pub fn lower_put(&self, l: &PermLower) -> Result<()> {
        if !crate::ranks::key_ok(&l.seat_id) || !crate::ranks::key_ok(&l.base) {
            return Err(StoreError::Invalid("perm_lower row"));
        }
        let l = l.clone();
        self.write(move |c| {
            c.execute(
                "INSERT OR REPLACE INTO perm_lower (seat_id, base, items, why, at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![l.seat_id, l.base, l.items, l.why, l.at],
            )?;
            Ok(())
        })
    }

    /// It went down (or the person chose otherwise since).
    pub fn lower_done(&self, seat: &str) -> Result<()> {
        let seat = seat.to_owned();
        self.write(move |c| {
            c.execute("DELETE FROM perm_lower WHERE seat_id = ?1", params![seat])?;
            Ok(())
        })
    }

    /// Every seat that is still to go down.
    pub fn lowers(&self) -> Result<Vec<PermLower>> {
        let c = self.read()?;
        let mut st =
            c.prepare("SELECT seat_id, base, items, why, at FROM perm_lower ORDER BY at")?;
        let rows = st.query_map([], |r| {
            Ok(PermLower {
                seat_id: r.get(0)?,
                base: r.get(1)?,
                items: r.get(2)?,
                why: r.get(3)?,
                at: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// The rows not over, of every seat.
    pub fn raises_open(&self) -> Result<Vec<PermRaise>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!(
            "SELECT {COLS} FROM perm_raise WHERE state != 'over' ORDER BY asked_at, raise_id"
        ))?;
        let rows = st.query_map([], from_row)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// The seat's row that is not over.
    pub fn raise_open(&self, seat: &str) -> Result<Option<PermRaise>> {
        let c = self.read()?;
        Ok(c.query_row(
            &format!("SELECT {COLS} FROM perm_raise WHERE seat_id = ?1 AND state != 'over'"),
            params![seat],
            from_row,
        )
        .optional()?)
    }

    /// The seat's rows asked for since `since` (unix seconds), newest first; at most 50.
    pub fn raises_since(&self, seat: &str, since: i64) -> Result<Vec<PermRaise>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!(
            "SELECT {COLS} FROM perm_raise WHERE seat_id = ?1 AND asked_at > ?2
             ORDER BY asked_at DESC, rowid DESC LIMIT 50"
        ))?;
        let rows = st.query_map(params![seat, since], from_row)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// The rows of every seat that were over at or after `since` (unix seconds), newest first; at
    /// most 50: what the page says of a raise that came to nothing.
    pub fn raises_over_since(&self, since: i64) -> Result<Vec<PermRaise>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!(
            "SELECT {COLS} FROM perm_raise WHERE state = 'over' AND over_at >= ?1
             ORDER BY over_at DESC, rowid DESC LIMIT 50"
        ))?;
        let rows = st.query_map(params![since], from_row)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// [`Self::raise_kept`] of every seat, newest first: what the page offers 「現在收回」 for.
    pub fn raises_kept(&self) -> Result<Vec<PermRaise>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!(
            "SELECT {COLS} FROM perm_raise WHERE over_why = 'kept'
             ORDER BY over_at DESC, rowid DESC"
        ))?;
        let rows = st.query_map([], from_row)?;
        let mut seen = std::collections::BTreeSet::new();
        let mut last = Vec::new();
        for r in rows {
            let r = r?;
            if seen.insert(r.seat_id.clone()) {
                last.push(r);
            }
        }
        Ok(last)
    }

    /// The seat's last 「一直開著」 that took effect: what 「現在收回」 goes back by.
    pub fn raise_kept(&self, seat: &str) -> Result<Option<PermRaise>> {
        let c = self.read()?;
        Ok(c.query_row(
            &format!(
                "SELECT {COLS} FROM perm_raise WHERE seat_id = ?1 AND over_why = 'kept'
                 ORDER BY over_at DESC, rowid DESC LIMIT 1"
            ),
            params![seat],
            from_row,
        )
        .optional()?)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // test code: a panic is the failure report
mod tests {
    use super::*;

    fn row(id: &str, seat: &str, at: i64) -> PermRaise {
        PermRaise {
            raise_id: id.into(),
            seat_id: seat.into(),
            state: "asked".into(),
            from_base: "safe".into(),
            from_items: "{}".into(),
            to_base: "dgrs".into(),
            to_items: "{}".into(),
            target_json: None,
            why: "要看外面的資料夾".into(),
            why_sha: "ab".into(),
            words: None,
            hold: None,
            asked_at: at,
            at: None,
            latest: None,
            took_at: None,
            until: None,
            seen_at: None,
            now_base: None,
            now_items: None,
            ticket: None,
            sig: None,
            by: None,
            over_why: None,
            over_at: None,
        }
    }

    #[test]
    fn a_seat_to_go_down_is_kept_until_it_went() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("messages.sqlite");
        let low = |seat: &str, base: &str, at| PermLower {
            seat_id: seat.into(),
            base: base.into(),
            items: "{}".into(),
            why: "taken_back".into(),
            at,
        };
        let db = MessageDb::open(&file).unwrap();
        db.lower_put(&low("s1", "work", 5)).unwrap();
        db.lower_put(&low("s2", "safe", 4)).unwrap();
        db.lower_put(&low("s1", "safe", 5)).unwrap();
        drop(db);
        let db = MessageDb::open(&file).unwrap();
        assert_eq!(
            db.lowers().unwrap(),
            [low("s2", "safe", 4), low("s1", "safe", 5)],
            "reason: not_kept_or_twice"
        );
        db.lower_done("s1").unwrap();
        assert_eq!(db.lowers().unwrap(), [low("s2", "safe", 4)]);
        assert!(db.lower_put(&low("", "safe", 1)).is_err());
    }

    #[test]
    fn one_open_row_a_seat_and_it_moves_only_from_what_was_read() {
        let d = tempfile::tempdir().unwrap();
        let db = MessageDb::open(&d.path().join("messages.sqlite")).unwrap();
        let a = row("pr_1", "s1", 10);
        assert!(db.raise_put(&a).unwrap());
        assert!(
            !db.raise_put(&row("pr_2", "s1", 11)).unwrap(),
            "reason: two_open_rows"
        );
        assert!(db.raise_put(&row("pr_3", "s2", 11)).unwrap());
        let mut on = a.clone();
        on.state = "on".into();
        on.until = Some(99);
        assert!(
            !db.raise_move("waiting", &on).unwrap(),
            "reason: moved_from_another_state"
        );
        assert_eq!(db.raise_open("s1").unwrap().unwrap().state, "asked");
        assert!(db.raise_move("asked", &on).unwrap());
        assert_eq!(db.raise_open("s1").unwrap(), Some(on.clone()));
        on.state = "over".into();
        on.over_why = Some("kept".into());
        on.over_at = Some(50);
        assert!(db.raise_move("on", &on).unwrap());
        assert_eq!(db.raise_open("s1").unwrap(), None);
        assert_eq!(db.raise_kept("s1").unwrap(), Some(on));
        assert_eq!(db.raise_kept("s2").unwrap(), None);
        assert_eq!(db.raises_open().unwrap().len(), 1);
        assert!(db.raise_put(&row("pr_4", "s1", 60)).unwrap());
        let ids: Vec<String> = db
            .raises_since("s1", 10)
            .unwrap()
            .into_iter()
            .map(|r| r.raise_id)
            .collect();
        assert_eq!(ids, ["pr_4"], "reason: older_ones_counted");
        // one row takes another's place in one write: shut all the while
        let ask = db.raise_open("s1").unwrap().unwrap();
        let (mut end, mut shut) = (ask.clone(), row("pr_6", "s1", 61));
        end.state = "over".into();
        shut.state = "unstopped".into();
        assert!(
            !db.raise_replace("on", &end, &shut).unwrap(),
            "reason: replaced_from_another_state"
        );
        assert_eq!(db.raise_open("s1").unwrap(), Some(ask));
        assert!(db.raise_replace("asked", &end, &shut).unwrap());
        assert_eq!(db.raise_open("s1").unwrap(), Some(shut.clone()));
        shut.state = "asked".into();
        assert!(
            db.raise_replace("unstopped", &end, &shut).is_err(),
            "reason: an_ask_took_its_place"
        );
        let mut odd = row("pr_5", "s3", 1);
        odd.state = "high".into();
        assert!(db.raise_put(&odd).is_err(), "reason: odd_state_taken");
    }
}
