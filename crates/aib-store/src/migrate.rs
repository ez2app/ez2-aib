//! Minimal migration runner over embedded `.sql` files.

use crate::{Result, StoreError};
use rusqlite::{params, Connection, OptionalExtension};

pub struct Migration {
    pub version: i64,
    pub name: &'static str,
    pub sql: &'static str,
}

/// All migrations this build knows, in order. Never edit an entry that has
/// shipped; add a new one.
///
/// A new migration that rebuilds a table again (`CREATE TABLE <t>_NNNN` … `DROP TABLE <t>` …
/// `RENAME TO <t>`, like 0006–0008 for seat_meta) moves every knife anchored in the previous
/// rebuild's definition: a test that runs through the new one no longer sees it (#913 round 2:
/// 0008 left aibd.yml M5 and knives-seat-host-c2f0b.sh SH1–SH5 on 0007 MISS with rc 0). Stop
/// such a test at `MIGRATIONS[..K]` or move the knives in the same commit; `aib-xtask
/// knife-anchors` prints a `knife-migrations:` WARN for each knife left behind.
pub const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "events",
        sql: include_str!("../../../migrations/0001_events.sql"),
    },
    Migration {
        version: 2,
        name: "seats",
        sql: include_str!("../../../migrations/0002_seats.sql"),
    },
    Migration {
        version: 3,
        name: "sessions",
        sql: include_str!("../../../migrations/0003_sessions.sql"),
    },
    Migration {
        version: 4,
        name: "seat_meta",
        sql: include_str!("../../../migrations/0004_seat_meta.sql"),
    },
    Migration {
        version: 5,
        name: "seat_open",
        sql: include_str!("../../../migrations/0005_seat_open.sql"),
    },
    Migration {
        version: 6,
        name: "seat_work",
        sql: include_str!("../../../migrations/0006_seat_work.sql"),
    },
    Migration {
        version: 7,
        name: "seat_host",
        sql: include_str!("../../../migrations/0007_seat_host.sql"),
    },
    Migration {
        version: 8,
        name: "seat_site",
        sql: include_str!("../../../migrations/0008_seat_site.sql"),
    },
];

/// FNV-1a 64-bit: detects edits to an applied migration. Not a security hash.
fn checksum(sql: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in sql.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

pub fn apply(conn: &mut Connection, migrations: &[Migration]) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
             version    INTEGER PRIMARY KEY,
             name       TEXT NOT NULL,
             checksum   TEXT NOT NULL,
             applied_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
         );",
    )?;
    let max_known = migrations.iter().map(|m| m.version).max().unwrap_or(0);
    let max_applied: i64 = conn.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
        [],
        |r| r.get(0),
    )?;
    if max_applied > max_known {
        return Err(StoreError::UnknownMigration(max_applied));
    }
    for m in migrations {
        let sum = checksum(m.sql);
        let have: Option<String> = conn
            .query_row(
                "SELECT checksum FROM schema_migrations WHERE version = ?1",
                params![m.version],
                |r| r.get(0),
            )
            .optional()?;
        match have {
            Some(s) if s == sum => continue,
            Some(_) => {
                return Err(StoreError::MigrationChecksum {
                    version: m.version,
                    name: m.name.to_string(),
                })
            }
            None => {
                let tx = conn.transaction()?;
                tx.execute_batch(m.sql)?;
                tx.execute(
                    "INSERT INTO schema_migrations (version, name, checksum) VALUES (?1, ?2, ?3)",
                    params![m.version, m.name, sum],
                )?;
                tx.commit()?;
                tracing::info!(version = m.version, name = m.name, "migration applied");
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;

    /// 0006 (W1, 0eed7 a2cd0ccc4 H): a database at 0005 keeps every seat_meta row and its
    /// index when seat_meta is rebuilt, and then takes a work seat.
    #[test]
    fn rebuilding_seat_meta_for_work_keeps_its_rows() {
        let mut c = Connection::open_in_memory().unwrap();
        apply(&mut c, &MIGRATIONS[..5]).unwrap();
        c.execute_batch(
            "INSERT INTO seats (seat_id, name, state, created_at, updated_at)
                 VALUES ('seat_a', 'a', 'CREATED', 't', 't');
             INSERT INTO seat_meta (seat_id, provider, cwd, model_pinned, resume_id,
                                    updated_at, mode, cabin)
                 VALUES ('seat_a', 'claude', '/w', 1, 'r1', 't', 'safe', 'dab9');",
        )
        .unwrap();
        assert!(c.execute("UPDATE seat_meta SET mode = 'work'", []).is_err());
        // up to 0006 only: 0007 rebuilds seat_meta again, and a run through it would hide what
        // 0006 itself did (#904 round 5: knives-03 MG1 MISSES rc 0 on the full list)
        apply(&mut c, &MIGRATIONS[..6]).unwrap();
        let row: (String, String, i64, String, String) = c
            .query_row(
                "SELECT cwd, resume_id, model_pinned, mode, cabin FROM seat_meta
                 WHERE seat_id = 'seat_a'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(
            row,
            ("/w".into(), "r1".into(), 1, "safe".into(), "dab9".into()),
            "reason: rows_lost"
        );
        let idx: i64 = c
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'index' AND name = 'seat_meta_resume'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(idx, 1, "reason: index_lost");
        assert!(
            c.execute("UPDATE seat_meta SET mode = 'work'", []).is_ok(),
            "reason: work_refused"
        );
        assert!(c.execute("UPDATE seat_meta SET mode = 'root'", []).is_err());
    }

    /// 0007 (ebab8 11-29 10:19: Andy's approved host open was a 500 on 0006's CHECK): a
    /// database at 0006 keeps every seat_meta row whole and its index as defined, and then
    /// takes a host seat; any other word is still refused (3e53b REVIEW-hostdb L1: a row of
    /// each mode 0006 took and a NULL one, every column a value of its own).
    #[test]
    fn rebuilding_seat_meta_for_host_keeps_its_rows() {
        let mut c = Connection::open_in_memory().unwrap();
        apply(&mut c, &MIGRATIONS[..6]).unwrap();
        for (i, mode) in [Some("dgrs"), Some("safe"), Some("work"), None]
            .into_iter()
            .enumerate()
        {
            let id = format!("seat_{i}");
            c.execute(
                "INSERT INTO seats (seat_id, name, state, created_at, updated_at)
                     VALUES (?1, ?1, 'CREATED', 't', 't')",
                [&id],
            )
            .unwrap();
            let v = |k: &str| format!("{k}-{i}");
            c.execute(
                "INSERT INTO seat_meta (seat_id, provider, role, cwd, model, model_pinned,
                                        resume_id, project_uid, persona_uid, brain_route,
                                        updated_at, mode, axis_id, cabin)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                rusqlite::params![
                    id,
                    v("prov"),
                    v("role"),
                    v("/cwd"),
                    v("model"),
                    i64::try_from(i % 2).unwrap(),
                    v("resume"),
                    v("proj"),
                    v("persona"),
                    v("brain"),
                    v("at"),
                    mode,
                    v("axis"),
                    v("cabin"),
                ],
            )
            .unwrap();
        }
        let all = |c: &Connection| -> Vec<Vec<rusqlite::types::Value>> {
            let mut st = c
                .prepare("SELECT * FROM seat_meta ORDER BY seat_id")
                .unwrap();
            let n = st.column_count();
            st.query_map([], |r| (0..n).map(|k| r.get(k)).collect())
                .unwrap()
                .collect::<std::result::Result<_, _>>()
                .unwrap()
        };
        let index = |c: &Connection| -> Option<String> {
            c.query_row(
                "SELECT sql FROM sqlite_master WHERE type = 'index' AND name = 'seat_meta_resume'",
                [],
                |r| r.get(0),
            )
            .optional()
            .unwrap()
        };
        let (rows, idx) = (all(&c), index(&c));
        assert_eq!(rows.len(), 4);
        assert!(idx.is_some());
        assert!(
            c.execute(
                "UPDATE seat_meta SET mode = 'host' WHERE seat_id = 'seat_3'",
                []
            )
            .is_err(),
            "reason: 0006_already_took_host"
        );
        apply(&mut c, MIGRATIONS).unwrap();
        assert_eq!(all(&c), rows, "reason: rows_lost");
        assert_eq!(index(&c), idx, "reason: index_lost");
        assert!(
            c.execute(
                "UPDATE seat_meta SET mode = 'host' WHERE seat_id = 'seat_3'",
                []
            )
            .is_ok(),
            "reason: host_refused"
        );
        for word in ["root", "HOST", "host ", ""] {
            assert!(
                c.execute(
                    "UPDATE seat_meta SET mode = ?1 WHERE seat_id = 'seat_0'",
                    [word]
                )
                .is_err(),
                "reason: other_mode_let_in {word:?}"
            );
        }
    }

    /// 0008 (管理網站, DESIGN-jn-siteseat r2): a database at 0007 keeps its seat_meta rows and
    /// index, then takes a site seat; any other word is still refused.
    #[test]
    fn rebuilding_seat_meta_for_site_keeps_its_rows() {
        let mut c = Connection::open_in_memory().unwrap();
        apply(&mut c, &MIGRATIONS[..7]).unwrap();
        for (i, mode) in [Some("dgrs"), Some("safe"), Some("work"), Some("host"), None]
            .into_iter()
            .enumerate()
        {
            let id = format!("seat_{i}");
            c.execute(
                "INSERT INTO seats (seat_id, name, state, created_at, updated_at)
                     VALUES (?1, ?1, 'CREATED', 't', 't')",
                [&id],
            )
            .unwrap();
            c.execute(
                "INSERT INTO seat_meta (seat_id, provider, cwd, model_pinned, resume_id,
                                        updated_at, mode, cabin)
                     VALUES (?1, 'claude', ?2, 1, ?3, 't', ?4, 'c')",
                rusqlite::params![id, format!("/w{i}"), format!("r{i}"), mode],
            )
            .unwrap();
        }
        let all = |c: &Connection| -> Vec<(String, String, Option<String>)> {
            let mut st = c
                .prepare("SELECT seat_id, cwd, mode FROM seat_meta ORDER BY seat_id")
                .unwrap();
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .unwrap()
                .collect::<std::result::Result<_, _>>()
                .unwrap()
        };
        let rows = all(&c);
        assert!(
            c.execute(
                "UPDATE seat_meta SET mode = 'site' WHERE seat_id = 'seat_4'",
                []
            )
            .is_err(),
            "reason: 0007_already_took_site"
        );
        apply(&mut c, MIGRATIONS).unwrap();
        assert_eq!(all(&c), rows, "reason: rows_lost");
        let idx: i64 = c
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'index' AND name = 'seat_meta_resume'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(idx, 1, "reason: index_lost");
        assert!(
            c.execute(
                "UPDATE seat_meta SET mode = 'site' WHERE seat_id = 'seat_4'",
                []
            )
            .is_ok(),
            "reason: site_refused"
        );
        for word in ["root", "SITE", "site ", ""] {
            assert!(
                c.execute(
                    "UPDATE seat_meta SET mode = ?1 WHERE seat_id = 'seat_0'",
                    [word]
                )
                .is_err(),
                "reason: other_mode_let_in {word:?}"
            );
        }
    }
}
