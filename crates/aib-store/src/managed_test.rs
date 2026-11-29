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
            source TEXT NOT NULL CHECK (source IN ('trusted', 'manual', 'site')),
            key_path TEXT NOT NULL,
            added_at INTEGER NOT NULL,
            added_by TEXT NOT NULL,
            via TEXT,
            hop_user TEXT,
            CHECK ((via IS NULL AND hop_user IS NULL)
                OR (via IS NOT NULL AND hop_user IS NOT NULL AND kind = 'test_container'))
        );
        CREATE TABLE IF NOT EXISTS host_exec_log (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            at INTEGER NOT NULL,
            seat_id TEXT NOT NULL,
            host_id TEXT NOT NULL,
            command TEXT NOT NULL,
            rc INTEGER,
            stopped TEXT
        );
        CREATE INDEX IF NOT EXISTS host_exec_log_seat ON host_exec_log (seat_id, id);
        CREATE TABLE IF NOT EXISTS seat_hosts (
            seat_id TEXT NOT NULL,
            host_id TEXT NOT NULL,
            assigned_at INTEGER NOT NULL,
            assigned_by TEXT NOT NULL,
            PRIMARY KEY (seat_id, host_id)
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
    /// `trusted` / `manual` / `site` (a test container the signed open-a-site flow made, B4).
    pub source: String,
    pub key_path: String,
    pub added_at: i64,
    pub added_by: String,
    /// A test container reached through a jump: the jump's row id (a `server` row, read
    /// again each run); `None` = reached straight (IFACE-host-handoff r1).
    pub via: Option<String>,
    /// The jump's user for this container (`aibhop`), with `via` only.
    pub hop_user: Option<String>,
}

/// The most of a command a `host_exec_log` row keeps.
pub const LOG_COMMAND_MAX: usize = 2048;
/// The most rows `host_exec_log_of` gives.
pub const LOG_LIST_MAX: usize = 20;

/// One `host_exec` run as it is kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostExecLog {
    pub at: i64,
    pub seat_id: String,
    pub host_id: String,
    pub command: String,
    /// The exit code; `None` when there was none (stopped, or it did not start).
    pub rc: Option<i64>,
    /// Why it was stopped (`timeout` / `taken_back` / `seat_closed`), `None` when it ended.
    pub stopped: Option<String>,
}

const HOST_COLS: &str =
    "id, name, addr, port, user, hostkey, kind, source, key_path, added_at, added_by, via, hop_user";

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
        via: r.get(11)?,
        hop_user: r.get(12)?,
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
            // a jump is a server row already there (closed comparison), never another container
            if let Some(v) = &h.via {
                let k: Option<String> = conn
                    .query_row("SELECT kind FROM managed_hosts WHERE id = ?1", [v], |r| r.get(0))
                    .optional()?;
                if k.as_deref() != Some("server") {
                    return Err(StoreError::Invalid("via_not_a_server"));
                }
            }
            conn.execute(
                &format!("INSERT INTO managed_hosts ({HOST_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)"),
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
                    h.added_by,
                    h.via,
                    h.hop_user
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

    /// B3 slice 3: the managed hosts a host seat may run on, written once when the seat is
    /// opened (after the owner's fingerprint); a seat that has rows is never given more here.
    pub fn seat_hosts_set(
        &self,
        seat_id: &str,
        host_ids: &[String],
        now: i64,
        by: &str,
    ) -> Result<()> {
        if seat_id.is_empty() || host_ids.is_empty() || host_ids.iter().any(String::is_empty) {
            return Err(StoreError::Invalid("seat_hosts_fields"));
        }
        let (sid, ids, by) = (seat_id.to_owned(), host_ids.to_vec(), by.to_owned());
        self.write(move |conn| {
            let had: i64 = conn.query_row(
                "SELECT COUNT(*) FROM seat_hosts WHERE seat_id = ?1",
                [&sid],
                |r| r.get(0),
            )?;
            if had > 0 {
                return Err(StoreError::Invalid("seat_hosts_already_set"));
            }
            for h in &ids {
                conn.execute(
                    "INSERT INTO seat_hosts (seat_id, host_id, assigned_at, assigned_by) VALUES (?1, ?2, ?3, ?4)",
                    params![sid, h, now, by],
                )?;
            }
            Ok(())
        })
    }

    /// The managed host ids assigned to `seat_id`, in order.
    pub fn seat_hosts_of(&self, seat_id: &str) -> Result<Vec<String>> {
        let conn = self.read()?;
        let mut st =
            conn.prepare("SELECT host_id FROM seat_hosts WHERE seat_id = ?1 ORDER BY host_id")?;
        let rows = st.query_map([seat_id], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// One `host_exec` run (B3 slice 4; 3e53b PRE-READ r1 N1): the command's first
    /// [`LOG_COMMAND_MAX`] bytes (cut on a character) and how it ended, never its output.
    pub fn host_exec_log_add(&self, e: &HostExecLog) -> Result<i64> {
        let mut command = e.command.clone();
        if command.len() > LOG_COMMAND_MAX {
            let mut cut = LOG_COMMAND_MAX;
            while !command.is_char_boundary(cut) {
                cut -= 1;
            }
            command.truncate(cut);
        }
        let e = HostExecLog {
            command,
            ..e.clone()
        };
        self.write(move |conn| {
            conn.execute(
                "INSERT INTO host_exec_log (at, seat_id, host_id, command, rc, stopped) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![e.at, e.seat_id, e.host_id, e.command, e.rc, e.stopped],
            )?;
            Ok(conn.last_insert_rowid())
        })
    }

    /// A run's row finished: its exit code and how it ended (`None`: by itself).
    pub fn host_exec_log_end(&self, id: i64, rc: Option<i64>, stopped: Option<&str>) -> Result<()> {
        let stopped = stopped.map(str::to_owned);
        self.write(move |conn| {
            let n = conn.execute(
                "UPDATE host_exec_log SET rc = ?2, stopped = ?3 WHERE id = ?1",
                params![id, rc, stopped],
            )?;
            if n == 1 {
                Ok(())
            } else {
                Err(StoreError::Invalid("host_exec_log_row"))
            }
        })
    }

    /// The ids of `seat_id`'s rows still saying `running` (a run going, or one an earlier aibd
    /// left), oldest first, at most [`LOG_LIST_MAX`] (host seat swap r1, 3e53b L2).
    pub fn host_exec_log_running_of(&self, seat_id: &str, running: &str) -> Result<Vec<i64>> {
        let n = i64::try_from(LOG_LIST_MAX).unwrap_or(1);
        let conn = self.read()?;
        let mut st = conn.prepare(
            "SELECT id FROM host_exec_log WHERE seat_id = ?1 AND stopped = ?2 ORDER BY id LIMIT ?3",
        )?;
        let rows = st.query_map(params![seat_id, running, n], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<Vec<i64>>>()?)
    }

    /// At start: every row still saying `running` was left by an earlier aibd (no run of this
    /// one has begun), so it says `left` instead; how many (3e53b L2: never `running` for ever).
    pub fn host_exec_log_mark_left(&self, running: &str, left: &str) -> Result<usize> {
        let (running, left) = (running.to_owned(), left.to_owned());
        self.write(move |conn| {
            Ok(conn.execute(
                "UPDATE host_exec_log SET stopped = ?2 WHERE stopped = ?1 AND rc IS NULL",
                params![running, left],
            )?)
        })
    }

    /// A seat's latest runs, newest first, at most [`LOG_LIST_MAX`].
    pub fn host_exec_log_of(&self, seat_id: &str, limit: usize) -> Result<Vec<HostExecLog>> {
        let n = i64::try_from(limit.clamp(1, LOG_LIST_MAX)).unwrap_or(1);
        let conn = self.read()?;
        let mut st = conn.prepare(
            "SELECT at, seat_id, host_id, command, rc, stopped FROM host_exec_log WHERE seat_id = ?1 ORDER BY id DESC LIMIT ?2",
        )?;
        let rows = st.query_map(params![seat_id, n], |r| {
            Ok(HostExecLog {
                at: r.get(0)?,
                seat_id: r.get(1)?,
                host_id: r.get(2)?,
                command: r.get(3)?,
                rc: r.get(4)?,
                stopped: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// A host taken back: it leaves every seat it was assigned to; the seats it left.
    pub fn seat_hosts_drop_host(&self, host_id: &str) -> Result<Vec<String>> {
        let id = host_id.to_owned();
        self.write(move |conn| {
            let seats: Vec<String> = {
                let mut st = conn.prepare("SELECT seat_id FROM seat_hosts WHERE host_id = ?1")?;
                let rows = st.query_map([&id], |r| r.get::<_, String>(0))?;
                rows.collect::<rusqlite::Result<Vec<_>>>()?
            };
            conn.execute("DELETE FROM seat_hosts WHERE host_id = ?1", [&id])?;
            Ok(seats)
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
            via: None,
            hop_user: None,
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

    /// Host seat swap r1 (3e53b L2): a row an earlier aibd left saying running is found by its
    /// seat and, at start, says `left` instead; a finished row and another seat's are untouched.
    #[test]
    fn a_run_an_earlier_aibd_left_running_is_marked_at_start() {
        let (_d, m) = db();
        let row = |seat: &str, rc: Option<i64>, stopped: Option<&str>| HostExecLog {
            at: 1,
            seat_id: seat.into(),
            host_id: "h_1".into(),
            command: "sleep 9".into(),
            rc,
            stopped: stopped.map(Into::into),
        };
        let a = m
            .host_exec_log_add(&row("seat_a", None, Some("running")))
            .unwrap();
        m.host_exec_log_add(&row("seat_a", Some(0), None)).unwrap();
        m.host_exec_log_add(&row("seat_a", None, Some("timeout")))
            .unwrap();
        let b = m
            .host_exec_log_add(&row("seat_b", None, Some("running")))
            .unwrap();
        assert_eq!(
            m.host_exec_log_running_of("seat_a", "running").unwrap(),
            [a]
        );
        assert_eq!(
            m.host_exec_log_running_of("seat_b", "running").unwrap(),
            [b]
        );
        assert_eq!(
            m.host_exec_log_mark_left("running", "aibd_stopped")
                .unwrap(),
            2
        );
        let st: Vec<Option<String>> = m
            .host_exec_log_of("seat_a", 9)
            .unwrap()
            .into_iter()
            .map(|r| r.stopped)
            .collect();
        assert_eq!(
            st,
            [Some("timeout".into()), None, Some("aibd_stopped".into())]
        );
        assert!(m
            .host_exec_log_running_of("seat_b", "running")
            .unwrap()
            .is_empty());
        assert_eq!(
            m.host_exec_log_mark_left("running", "aibd_stopped")
                .unwrap(),
            0
        );
    }

    /// B3 slice 4 (3e53b N1): a run keeps the command's first 2 KB, never more; a seat
    /// reads its own runs, newest first, at most 20.
    #[test]
    fn a_run_keeps_the_command_start_and_how_it_ended_only() {
        let (_d, m) = db();
        let long = format!("{}é{}", "a".repeat(LOG_COMMAND_MAX - 1), "b".repeat(5000));
        for i in 0..25 {
            m.host_exec_log_add(&HostExecLog {
                at: i,
                seat_id: if i == 3 {
                    "seat_b".into()
                } else {
                    "seat_a".into()
                },
                host_id: "h_1".into(),
                command: if i == 24 {
                    long.clone()
                } else {
                    format!("echo {i}")
                },
                rc: if i == 24 { None } else { Some(0) },
                stopped: (i == 24).then(|| "timeout".into()),
            })
            .unwrap();
        }
        let a = m.host_exec_log_of("seat_a", 99).unwrap();
        assert_eq!(a.len(), LOG_LIST_MAX, "reason: more_rows_than_the_cap");
        assert_eq!(a[0].at, 24, "reason: not_newest_first");
        assert!(
            a[0].command.len() <= LOG_COMMAND_MAX,
            "reason: command_kept_whole"
        );
        assert!(a[0].command.starts_with("aaa") && !a[0].command.contains('b'));
        assert_eq!(a[0].stopped.as_deref(), Some("timeout"));
        assert!(
            a.iter().all(|e| e.seat_id == "seat_a"),
            "reason: another_seat_read"
        );
        assert_eq!(m.host_exec_log_of("seat_b", 5).unwrap().len(), 1);
    }

    /// IFACE-host-handoff r1: a container's jump is a server row already listed, given with
    /// its jump user; a server never has a jump; a container made by the site flow is `site`.
    #[test]
    fn a_container_jumps_only_through_a_listed_server() {
        let (_d, m) = db();
        let mut hop = host("h_hop", "hop");
        hop.kind = "server".into();
        hop.source = "manual".into();
        m.managed_host_add(&hop).unwrap();
        let mut c = host("h_c1", "c1");
        c.source = "site".into();
        c.via = Some("h_hop".into());
        c.hop_user = Some("aibhop".into());
        m.managed_host_add(&c).unwrap();
        let back = m.managed_host_get("h_c1").unwrap().unwrap();
        assert_eq!(back.via.as_deref(), Some("h_hop"));
        assert_eq!(back.hop_user.as_deref(), Some("aibhop"));
        assert_eq!(back.source, "site");
        // through a container, or a row not there: refused
        let mut c2 = host("h_c2", "c2");
        c2.via = Some("h_c1".into());
        c2.hop_user = Some("aibhop".into());
        assert!(
            m.managed_host_add(&c2).is_err(),
            "reason: jump_through_a_container"
        );
        c2.via = Some("h_none".into());
        assert!(
            m.managed_host_add(&c2).is_err(),
            "reason: jump_through_nothing"
        );
        // a jump without its user, or a server with a jump
        c2.via = Some("h_hop".into());
        c2.hop_user = None;
        assert!(
            m.managed_host_add(&c2).is_err(),
            "reason: jump_without_user"
        );
        let mut s2 = host("h_s2", "s2");
        s2.kind = "server".into();
        s2.via = Some("h_hop".into());
        s2.hop_user = Some("aibhop".into());
        assert!(
            m.managed_host_add(&s2).is_err(),
            "reason: server_with_a_jump"
        );
    }

    /// B3 slice 3: a seat's hosts are written once (a second write never adds one), read back,
    /// and a host taken back leaves every seat.
    #[test]
    fn a_seat_gets_its_hosts_once_and_loses_one_taken_back() {
        let (_d, m) = db();
        let ids = vec!["h_a".to_owned(), "h_b".to_owned()];
        assert!(
            m.seat_hosts_set("seat_1", &[], 1, "page:00").is_err(),
            "reason: no_hosts_set"
        );
        m.seat_hosts_set("seat_1", &ids, 1, "page:00").unwrap();
        assert!(
            matches!(
                m.seat_hosts_set("seat_1", &["h_c".to_owned()], 2, "page:00"),
                Err(StoreError::Invalid("seat_hosts_already_set"))
            ),
            "reason: host_added_after_open"
        );
        assert_eq!(m.seat_hosts_of("seat_1").unwrap(), ids);
        m.seat_hosts_set("seat_2", &["h_a".to_owned()], 1, "page:00")
            .unwrap();
        let left = m.seat_hosts_drop_host("h_a").unwrap();
        assert_eq!(left.len(), 2, "reason: host_kept_by_a_seat");
        assert_eq!(m.seat_hosts_of("seat_1").unwrap(), vec!["h_b".to_owned()]);
        assert!(m.seat_hosts_of("seat_2").unwrap().is_empty());
    }
}
