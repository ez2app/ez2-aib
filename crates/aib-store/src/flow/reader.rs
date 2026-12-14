//! FLOW 3.3.7 (做法 r1; 18992, aeb5c): a read connection is kept after its use and lent again.
//! SQLite reads the whole schema (143 tables, triggers and indexes) on the first query of every new
//! connection; with one opened for each read that was about 80% of the time (001c4's sample of
//! 83027e205, a debug build).
//!
//! An idle connection has no open transaction, so its next query sees what was written since.

use rusqlite::Connection;
use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The most read connections kept; one over this is closed.
pub(super) const IDLE_MAX: usize = 8;

/// The read connections nobody has now.
#[derive(Default)]
pub(super) struct Idle {
    conns: Mutex<Vec<Connection>>,
    /// Of this file: how often one was asked for, and how many were opened.
    lent: AtomicU64,
    opened: AtomicU64,
}

impl Idle {
    /// An idle connection, or the one `open` makes. The lock is held to take one only: opening
    /// and closing are outside it (18992 N1).
    pub(super) fn lend(
        &self,
        open: impl FnOnce() -> rusqlite::Result<Connection>,
    ) -> rusqlite::Result<Reader<'_>> {
        self.lent.fetch_add(1, Ordering::Relaxed);
        let kept = self.conns().pop();
        let conn = match kept {
            Some(c) => c,
            None => {
                let c = open()?;
                self.opened.fetch_add(1, Ordering::Relaxed);
                c
            }
        };
        Ok(Reader {
            conn: Some(conn),
            idle: self,
        })
    }

    fn take_back(&self, c: Connection) {
        // one left in a transaction would read the old state for the next who has it
        if !c.is_autocommit() {
            return;
        }
        let over = {
            let mut idle = self.conns();
            if idle.len() < IDLE_MAX {
                idle.push(c);
                None
            } else {
                Some(c)
            }
        };
        drop(over);
    }

    /// Close every idle one: before the writer's is closed, so that the last to close can write
    /// `-wal` back into the file (a read-only one cannot).
    pub(super) fn close(&self) {
        let all = std::mem::take(&mut *self.conns());
        drop(all);
    }

    /// (asked for, opened) since the file was opened.
    pub(super) fn counts(&self) -> (u64, u64) {
        let n = |a: &AtomicU64| a.load(Ordering::Relaxed);
        (n(&self.lent), n(&self.opened))
    }

    fn conns(&self) -> MutexGuard<'_, Vec<Connection>> {
        self.conns.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A read connection, given back when dropped. No pragma, attached file or temporary table on it:
/// the next who has it would find them (aeb5c).
pub(super) struct Reader<'a> {
    /// There until it is dropped.
    conn: Option<Connection>,
    idle: &'a Idle,
}

impl Deref for Reader<'_> {
    type Target = Connection;

    fn deref(&self) -> &Connection {
        self.conn.as_ref().expect("there until it is dropped")
    }
}

impl DerefMut for Reader<'_> {
    fn deref_mut(&mut self) -> &mut Connection {
        self.conn.as_mut().expect("there until it is dropped")
    }
}

impl Drop for Reader<'_> {
    fn drop(&mut self) {
        if let Some(c) = self.conn.take() {
            self.idle.take_back(c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{io, FlowDb, Path, FLOW_FILE};
    use super::IDLE_MAX;

    fn private(p: &Path) -> io::Result<()> {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(p)
            .map(|_| ())
    }

    fn open(d: &tempfile::TempDir) -> FlowDb {
        match FlowDb::open(&d.path().join(FLOW_FILE), &private) {
            Ok(db) => db,
            Err(e) => panic!("open: {e}"),
        }
    }

    fn count(c: &rusqlite::Connection) -> i64 {
        c.query_row("SELECT COUNT(*) FROM requests", [], |r| r.get(0))
            .expect("count")
    }

    fn one_more(db: &FlowDb, key: &'static str) {
        let wrote = db.write(move |c| {
            let sql = "INSERT INTO requests VALUES ('page:1', ?1, 'sha', '{}', 'at')";
            Ok(c.execute(sql, [key])?)
        });
        assert_eq!(wrote.expect("write"), 1);
    }

    fn idle(db: &FlowDb) -> usize {
        db.idle.conns().len()
    }

    // FRD1 a hundred reads one after another are one connection
    #[test]
    fn reads_one_after_another_open_one_connection() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open(&d);
        for _ in 0..100 {
            assert_eq!(count(&db.read().expect("read")), 0);
        }
        assert_eq!(db.read_counts(), (100, 1), "reason: opened_again");
    }

    // FRD2 what is written while a connection is idle is seen by the next who has it
    #[test]
    fn an_idle_connection_sees_what_was_written_since() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open(&d);
        assert_eq!(count(&db.read().expect("read")), 0);
        one_more(&db, "k1");
        assert_eq!(count(&db.read().expect("read")), 1, "reason: old_state");
        assert_eq!(db.read_counts().1, 1);
    }

    // FRD3 one given back in a transaction is closed: BEGIN by hand, for a Transaction dropped
    // rolls back by itself (aeb5c L2)
    #[test]
    fn one_left_in_a_transaction_is_not_lent_again() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open(&d);
        {
            let c = db.read().expect("read");
            c.execute_batch("BEGIN").expect("begin");
            assert_eq!(count(&c), 0);
        }
        one_more(&db, "k1");
        assert_eq!(count(&db.read().expect("read")), 1, "reason: old_state");
        assert_eq!(db.read_counts().1, 2, "reason: lent_in_a_transaction");
    }

    // FRD4 twelve at the same moment, on twelve threads: each has its own, and 8 are kept
    #[test]
    fn no_more_than_eight_are_kept() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open(&d);
        let all_have_one = std::sync::Barrier::new(IDLE_MAX + 4);
        std::thread::scope(|s| {
            for _ in 0..IDLE_MAX + 4 {
                s.spawn(|| {
                    let c = db.read().expect("read");
                    assert_eq!(count(&c), 0);
                    all_have_one.wait();
                });
            }
        });
        let opened = db.read_counts().1;
        assert_eq!(opened, 12, "reason: one_lent_twice_or_opened_for_nothing");
        assert_eq!(idle(&db), IDLE_MAX, "reason: kept_without_end");
    }

    // FRD5 closed after reads and writes: nothing is left in -wal, and the file can be deleted
    // (Windows refuses that while a connection is open)
    #[test]
    fn a_file_closed_after_reads_leaves_no_wal() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = open(&d);
        one_more(&db, "k1");
        assert_eq!(count(&db.read().expect("read")), 1);
        assert_eq!(idle(&db), 1, "precondition: one is idle");
        let file = d.path().join(FLOW_FILE);
        let wal = d.path().join(format!("{FLOW_FILE}-wal"));
        let size = |p: &Path| std::fs::metadata(p).map_or(0, |m| m.len());
        assert!(size(&wal) > 0, "precondition: the write is in -wal");
        drop(db);
        assert_eq!(size(&wal), 0, "reason: left_in_wal");
        std::fs::remove_file(&file).expect("reason: still_open");
    }
}
