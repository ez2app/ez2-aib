//! r46 ④ 出事叫醒 (DESIGN-r46-msg-need-wake-18992-1218 r2 §2, afb95 REVIEW §5-4): what went wrong
//! for a seat, once per key, so aibd wakes it at most [`ALARM_TIMES`] times and then shows a
//! card. Only codes are kept: a run id, a refusal word, a thread id, a seat id, times. Never an
//! output, a letter or a post's text. Same file as the threads, a table that is only ever added.

use crate::{params, Connection, MessageDb, Result, StoreError};

/// How many times one alarm wakes its seat.
pub const ALARM_TIMES: i64 = 3;
/// The kinds of alarm.
pub const ALARM_KINDS: [&str; 2] = ["receipt", "called"];
/// The open alarms one read lists, at most.
pub const ALARMS_MAX: u32 = 200;

pub(crate) fn add_tables(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS alarms (
            key TEXT PRIMARY KEY,
            kind TEXT NOT NULL CHECK (kind IN ('receipt', 'called')),
            owner_seat TEXT NOT NULL,
            code TEXT NOT NULL,
            since INTEGER NOT NULL,
            last_at INTEGER,
            times INTEGER NOT NULL DEFAULT 0,
            cleared_at INTEGER
        );
        CREATE INDEX IF NOT EXISTS alarms_open ON alarms (cleared_at, since);",
    )?;
    Ok(())
}

/// One alarm (an `alarms` row).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alarm {
    pub key: String,
    /// One of [`ALARM_KINDS`].
    pub kind: String,
    pub owner_seat: String,
    /// The refusal word or state of a receipt, the thread id of a call.
    pub code: String,
    /// When it went wrong (unix seconds).
    pub since: i64,
    /// When aibd last woke the seat for it.
    pub last_at: Option<i64>,
    /// How many times aibd woke the seat for it.
    pub times: i64,
    pub cleared_at: Option<i64>,
}

fn alarm_of(r: &rusqlite::Row<'_>) -> rusqlite::Result<Alarm> {
    Ok(Alarm {
        key: r.get(0)?,
        kind: r.get(1)?,
        owner_seat: r.get(2)?,
        code: r.get(3)?,
        since: r.get(4)?,
        last_at: r.get(5)?,
        times: r.get(6)?,
        cleared_at: r.get(7)?,
    })
}

const COLS: &str = "key, kind, owner_seat, code, since, last_at, times, cleared_at";

impl MessageDb {
    /// Raise `key` once: `true` when it is new; a key already there (open or cleared) is kept as
    /// it is.
    pub fn alarm_raise(
        &self,
        key: &str,
        kind: &str,
        owner_seat: &str,
        code: &str,
        since: i64,
    ) -> Result<bool> {
        if !ALARM_KINDS.contains(&kind) || key.is_empty() || owner_seat.is_empty() {
            return Err(StoreError::Invalid("alarm_fields"));
        }
        let (key, kind, owner, code) = (
            key.to_owned(),
            kind.to_owned(),
            owner_seat.to_owned(),
            code.to_owned(),
        );
        self.write(move |conn| {
            let n = conn.execute(
                "INSERT OR IGNORE INTO alarms (key, kind, owner_seat, code, since, times)
                 VALUES (?1, ?2, ?3, ?4, ?5, 0)",
                params![key, kind, owner, code, since],
            )?;
            Ok(n == 1)
        })
    }

    /// Clear the open alarms of `kind` for `owner_seat` whose key starts with `prefix`; how
    /// many.
    pub fn alarm_clear(
        &self,
        kind: &str,
        owner_seat: &str,
        prefix: &str,
        at: i64,
    ) -> Result<usize> {
        let (kind, owner, prefix) = (kind.to_owned(), owner_seat.to_owned(), prefix.to_owned());
        self.write(move |conn| {
            Ok(conn.execute(
                "UPDATE alarms SET cleared_at = ?4 WHERE cleared_at IS NULL AND kind = ?1
                 AND owner_seat = ?2 AND substr(key, 1, length(?3)) = ?3",
                params![kind, owner, prefix, at],
            )?)
        })
    }

    /// aibd woke the seat for `key` at `at`: one more time.
    pub fn alarm_rang(&self, key: &str, at: i64) -> Result<bool> {
        let key = key.to_owned();
        self.write(move |conn| {
            let n = conn.execute(
                "UPDATE alarms SET times = times + 1, last_at = ?2
                 WHERE key = ?1 AND cleared_at IS NULL",
                params![key, at],
            )?;
            Ok(n == 1)
        })
    }

    /// The open alarms, oldest first, at most [`ALARMS_MAX`].
    pub fn alarms_open(&self) -> Result<Vec<Alarm>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!(
            "SELECT {COLS} FROM alarms WHERE cleared_at IS NULL ORDER BY since, key LIMIT ?1"
        ))?;
        let rows = st.query_map(params![ALARMS_MAX], alarm_of)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// One alarm by key (open or cleared).
    pub fn alarm(&self, key: &str) -> Result<Option<Alarm>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!("SELECT {COLS} FROM alarms WHERE key = ?1"))?;
        let mut rows = st.query_map(params![key], alarm_of)?;
        Ok(rows.next().transpose()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A key is raised once; woken counts; a clear by kind, seat and prefix takes only those.
    #[test]
    fn an_alarm_is_raised_once_counted_and_cleared_by_its_owner_and_prefix() {
        let d = tempfile::tempdir().unwrap();
        let db = MessageDb::open(&d.path().join("messages.sqlite")).unwrap();
        assert!(db
            .alarm_raise("called:t_1:seat_a:q_1", "called", "seat_a", "t_1", 10)
            .unwrap());
        assert!(!db
            .alarm_raise("called:t_1:seat_a:q_1", "called", "seat_a", "t_1", 99)
            .unwrap());
        assert!(db
            .alarm_raise("called:t_2:seat_a:q_2", "called", "seat_a", "t_2", 11)
            .unwrap());
        assert!(db
            .alarm_raise("receipt:web-1", "receipt", "seat_a", "red", 12)
            .unwrap());
        assert!(db.alarm_raise("bad", "other", "seat_a", "x", 1).is_err());
        assert!(db.alarm_rang("receipt:web-1", 20).unwrap());
        let a = db.alarm("receipt:web-1").unwrap().unwrap();
        assert_eq!((a.times, a.last_at), (1, Some(20)));
        assert_eq!(
            db.alarm("called:t_1:seat_a:q_1").unwrap().unwrap().since,
            10
        );
        // another seat, another kind or another thread is not cleared
        assert_eq!(
            db.alarm_clear("called", "seat_b", "called:t_1:", 30)
                .unwrap(),
            0
        );
        assert_eq!(
            db.alarm_clear("receipt", "seat_a", "called:t_1:", 30)
                .unwrap(),
            0
        );
        assert_eq!(
            db.alarm_clear("called", "seat_a", "called:t_1:", 30)
                .unwrap(),
            1
        );
        let open: Vec<String> = db
            .alarms_open()
            .unwrap()
            .into_iter()
            .map(|a| a.key)
            .collect();
        assert_eq!(open, ["called:t_2:seat_a:q_2", "receipt:web-1"]);
        assert!(
            !db.alarm_rang("called:t_1:seat_a:q_1", 40).unwrap(),
            "a cleared alarm rang"
        );
    }
}
