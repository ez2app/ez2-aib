//! r41 #13 (Andy 12-16 23:5x, 9ad07; afb95 REVIEW-r41-13-brain-lib-plan + appendices 1–3): the
//! second-brain library the owner chose through the aib-brain-lib plugin. One row (`id = 1`).
//! Nothing in it is trusted as it is: a seat can write this file too, so the row keeps the
//! owner's signed message and signature, and aibd checks both every time it reads the row
//! (`aibd::brain_lib`). Made with `CREATE TABLE IF NOT EXISTS`, no numbered migration.

use crate::{params, Connection, MessageDb, OptionalExtension, Result};

/// The row as stored. `path` is the path's own bytes (never normalised); `params` is the
/// signed message; `ticket`, `resource` and `by_key` rebuild what was approved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrainLibraryRow {
    pub path: Vec<u8>,
    pub set_at: i64,
    pub event_id: String,
    pub ticket: String,
    pub by_key: String,
    pub resource: String,
    pub params: Vec<u8>,
    pub sig: Vec<u8>,
}

pub(crate) fn add_tables(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS brain_library (
            id INTEGER PRIMARY KEY CHECK (id = 1),
            path BLOB NOT NULL,
            set_at INTEGER NOT NULL,
            event_id TEXT NOT NULL,
            ticket TEXT NOT NULL,
            by_key TEXT NOT NULL,
            resource TEXT NOT NULL,
            params BLOB NOT NULL,
            sig BLOB NOT NULL
        );",
    )?;
    Ok(())
}

impl MessageDb {
    /// The owner's library row, if there is one.
    pub fn brain_library(&self) -> Result<Option<BrainLibraryRow>> {
        let c = self.read()?;
        let row = c
            .query_row(
                "SELECT path, set_at, event_id, ticket, by_key, resource, params, sig
                 FROM brain_library WHERE id = 1",
                [],
                |r| {
                    Ok(BrainLibraryRow {
                        path: r.get(0)?,
                        set_at: r.get(1)?,
                        event_id: r.get(2)?,
                        ticket: r.get(3)?,
                        by_key: r.get(4)?,
                        resource: r.get(5)?,
                        params: r.get(6)?,
                        sig: r.get(7)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    /// Writes the one row (replacing the one before).
    pub fn brain_library_set(&self, row: BrainLibraryRow) -> Result<()> {
        self.write(move |c| {
            c.execute(
                "INSERT OR REPLACE INTO brain_library
                 (id, path, set_at, event_id, ticket, by_key, resource, params, sig)
                 VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    row.path,
                    row.set_at,
                    row.event_id,
                    row.ticket,
                    row.by_key,
                    row.resource,
                    row.params,
                    row.sig
                ],
            )?;
            Ok(())
        })
    }

    /// Removes the row (back to the built-in default); whether there was one.
    pub fn brain_library_clear(&self) -> Result<bool> {
        self.write(|c| Ok(c.execute("DELETE FROM brain_library WHERE id = 1", [])? > 0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(p: &[u8]) -> BrainLibraryRow {
        BrainLibraryRow {
            path: p.to_vec(),
            set_at: 1_700_000_000,
            event_id: "ev_1".into(),
            ticket: "tk_1".into(),
            by_key: "page:ab".into(),
            resource: "第二大腦庫改成 x".into(),
            params: b"m".to_vec(),
            sig: b"s".to_vec(),
        }
    }

    #[test]
    fn the_library_row_is_one_row_kept_byte_for_byte_and_cleared_only_once() {
        let d = tempfile::tempdir().unwrap();
        let db = MessageDb::open(&d.path().join("m.db")).unwrap();
        assert_eq!(db.brain_library().unwrap(), None);
        // NFD bytes kept as they are (afb95: never normalised)
        let nfd = "/h/Cafe\u{301}".as_bytes();
        db.brain_library_set(row(nfd)).unwrap();
        db.brain_library_set(row(b"/h/two")).unwrap();
        assert_eq!(db.brain_library().unwrap(), Some(row(b"/h/two")));
        db.brain_library_set(row(nfd)).unwrap();
        assert_eq!(db.brain_library().unwrap().unwrap().path, nfd);
        assert!(db.brain_library_clear().unwrap());
        assert!(!db.brain_library_clear().unwrap(), "reason: cleared_twice");
        assert_eq!(db.brain_library().unwrap(), None);
    }
}
