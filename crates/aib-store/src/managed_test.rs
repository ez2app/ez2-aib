//! Snapshot storage for A5 managed test hosts (`kind=test`): stores normalized SHA-256 line
//! hashes of `~/.ssh/authorized_keys` so `revoke` can diff before/after (`HM18`).
//!
//! `managed_hosts` (DESIGN-hostmode-3e53b-1123 §2 / 13.2 / 13.7; B3 slice 1, IFACE-host-handoff-
//! c2f0b-1128): the machines handed to a partner. Only aibd writes it, and only after the owner's
//! verification (slice 2); a row holds the pinned address and host key, so a connection never
//! reads `~/.ssh/config` or any host list again. Same file, a table that is only ever added.

use crate::{params, Connection, MessageDb, OptionalExtension, Result, StoreError};

pub(crate) fn add_tables(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS test_host_snapshots (
            host_name TEXT PRIMARY KEY,
            lines_json TEXT NOT NULL,
            updated_at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS managed_hosts (
            id TEXT PRIMARY KEY,
            name TEXT NOT NULL UNIQUE,
            addr TEXT NOT NULL,
            port INTEGER NOT NULL,
            user TEXT NOT NULL,
            hostkey TEXT NOT NULL,
            kind TEXT NOT NULL CHECK (kind IN ('test_container', 'server')),
            source TEXT NOT NULL CHECK (source IN ('trusted', 'manual')),
            key_path TEXT NOT NULL,
            added_at INTEGER NOT NULL,
            added_by TEXT NOT NULL
        );",
    )?;
    Ok(())
}

/// One machine handed to a partner (a `managed_hosts` row).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagedHost {
    pub id: String,
    pub name: String,
    /// The pinned address (an IP literal), never a name to resolve again.
    pub addr: String,
    pub port: u16,
    pub user: String,
    /// The whole pinned host key line (`ssh-ed25519 <base64>`).
    pub hostkey: String,
    /// `test_container` (a test container this flow made, the only kind ever handed to a
    /// partner) / `server` (never handed over: 3e53b PRE-READ-host-b2b4 r1 closed comparison).
    pub kind: String,
    /// `trusted` / `manual`.
    pub source: String,
    pub key_path: String,
    pub added_at: i64,
    pub added_by: String,
}

const HOST_COLS: &str =
    "id, name, addr, port, user, hostkey, kind, source, key_path, added_at, added_by";

fn host_of(r: &rusqlite::Row<'_>) -> rusqlite::Result<ManagedHost> {
    let port: i64 = r.get(3)?;
    Ok(ManagedHost {
        id: r.get(0)?,
        name: r.get(1)?,
        addr: r.get(2)?,
        port: u16::try_from(port).unwrap_or(0),
        user: r.get(4)?,
        hostkey: r.get(5)?,
        kind: r.get(6)?,
        source: r.get(7)?,
        key_path: r.get(8)?,
        added_at: r.get(9)?,
        added_by: r.get(10)?,
    })
}

impl MessageDb {
    /// Add a handed-over machine; a name or id already there is refused (`host_name_taken`).
    pub fn managed_host_add(&self, h: &ManagedHost) -> Result<()> {
        if h.id.is_empty() || h.name.is_empty() || h.addr.is_empty() || h.port == 0 {
            return Err(StoreError::Invalid("managed_host_fields"));
        }
        let h = h.clone();
        self.write(move |conn| {
            let taken: Option<String> = conn
                .query_row(
                    "SELECT id FROM managed_hosts WHERE id = ?1 OR name = ?2",
                    params![h.id, h.name],
                    |r| r.get(0),
                )
                .optional()?;
            if taken.is_some() {
                return Err(StoreError::Invalid("host_name_taken"));
            }
            conn.execute(
                &format!("INSERT INTO managed_hosts ({HOST_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)"),
                params![
                    h.id,
                    h.name,
                    h.addr,
                    i64::from(h.port),
                    h.user,
                    h.hostkey,
                    h.kind,
                    h.source,
                    h.key_path,
                    h.added_at,
                    h.added_by
                ],
            )?;
            Ok(())
        })
    }

    /// Every handed-over machine, by name.
    pub fn managed_host_list(&self) -> Result<Vec<ManagedHost>> {
        let conn = self.read()?;
        let mut st = conn.prepare(&format!(
            "SELECT {HOST_COLS} FROM managed_hosts ORDER BY name"
        ))?;
        let rows = st.query_map([], host_of)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// One handed-over machine by id.
    pub fn managed_host_get(&self, id: &str) -> Result<Option<ManagedHost>> {
        let conn = self.read()?;
        Ok(conn
            .query_row(
                &format!("SELECT {HOST_COLS} FROM managed_hosts WHERE id = ?1"),
                [id],
                host_of,
            )
            .optional()?)
    }

    /// Take a handed-over machine off the list; `false` when it was not there.
    pub fn managed_host_remove(&self, id: &str) -> Result<bool> {
        let id = id.to_owned();
        self.write(move |conn| {
            Ok(conn.execute("DELETE FROM managed_hosts WHERE id = ?1", [id])? > 0)
        })
    }

    pub fn test_host_snapshot_set(
        &self,
        host_name: &str,
        lines: &[String],
        now: i64,
    ) -> Result<()> {
        if host_name.is_empty() {
            return Err(StoreError::Invalid("empty_host_name"));
        }
        let host = host_name.to_owned();
        let json = serde_json::to_string(lines).map_err(|_| StoreError::Invalid("lines_json"))?;
        self.write(move |conn| {
            conn.execute(
                "INSERT INTO test_host_snapshots (host_name, lines_json, updated_at)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(host_name) DO UPDATE SET lines_json = excluded.lines_json, updated_at = excluded.updated_at",
                params![host, json, now],
            )?;
            Ok(())
        })
    }

    pub fn test_host_snapshot_get(&self, host_name: &str) -> Result<Option<Vec<String>>> {
        let conn = self.read()?;
        let raw: Option<String> = conn
            .query_row(
                "SELECT lines_json FROM test_host_snapshots WHERE host_name = ?1",
                [host_name],
                |r| r.get(0),
            )
            .optional()?;
        match raw {
            Some(s) => {
                let parsed: Vec<String> =
                    serde_json::from_str(&s).map_err(|_| StoreError::Invalid("lines_json"))?;
                Ok(Some(parsed))
            }
            None => Ok(None),
        }
    }

    pub fn test_host_snapshot_del(&self, host_name: &str) -> Result<bool> {
        let host = host_name.to_owned();
        self.write(move |conn| {
            let n = conn.execute(
                "DELETE FROM test_host_snapshots WHERE host_name = ?1",
                [host],
            )?;
            Ok(n > 0)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> (tempfile::TempDir, MessageDb) {
        let d = tempfile::tempdir().expect("tempdir");
        let m = MessageDb::open(&d.path().join("m.db")).expect("open");
        (d, m)
    }

    fn host(id: &str, name: &str) -> ManagedHost {
        ManagedHost {
            id: id.into(),
            name: name.into(),
            addr: "192.0.2.10".into(),
            port: 22,
            user: "tester".into(),
            hostkey: "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIExample".into(),
            kind: "test_container".into(),
            source: "trusted".into(),
            key_path: "/d/trusted/partner_test_ed25519".into(),
            added_at: 1,
            added_by: "page:00".into(),
        }
    }

    /// B3 slice 1: a row goes in once, reads back as written, a second row with the same name or
    /// id is refused, and taking it away leaves nothing.
    #[test]
    fn a_managed_host_is_added_once_read_back_and_taken_away() {
        let (_d, m) = db();
        assert!(m.managed_host_list().unwrap().is_empty());
        let a = host("h_a", "lin-macmini");
        m.managed_host_add(&a).unwrap();
        assert_eq!(m.managed_host_list().unwrap(), vec![a.clone()]);
        assert_eq!(m.managed_host_get("h_a").unwrap(), Some(a.clone()));
        for dup in [host("h_b", "lin-macmini"), host("h_a", "other")] {
            assert!(
                matches!(
                    m.managed_host_add(&dup),
                    Err(StoreError::Invalid("host_name_taken"))
                ),
                "reason: duplicate_added {dup:?}"
            );
        }
        let mut bad = host("h_c", "x");
        bad.kind = "laptop".into();
        assert!(m.managed_host_add(&bad).is_err(), "reason: kind_unchecked");
        assert!(m.managed_host_remove("h_a").unwrap());
        assert!(!m.managed_host_remove("h_a").unwrap());
        assert!(m.managed_host_list().unwrap().is_empty());
    }
}
