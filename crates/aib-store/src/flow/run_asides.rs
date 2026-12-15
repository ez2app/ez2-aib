//! FLOW 2.1.5 這一條不算 in the file (version [`V_RUN_ASIDES`]; 做法 打錯的測試指令由人放行): the runs
//! of a test command the person set aside, each with why. Only added to. It is of one run: the same
//! command run again is judged anew. It makes nothing green.
//!
//! And from when a seat's runs are counted for a task ([`FlowDb::runs_begin`]): not from its last
//! claim, which it files itself, so that a red one would be gone by a claim filed again (afb95 on
//! 7ce3fe60a L1).

use super::custom::said;
use super::*;

/// One run the person set aside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunAsideRow {
    pub id: String,
    pub item: String,
    /// Which run it is, as aibd names it: when it began and which command it is.
    pub run: String,
    /// The command as it is kept, its secrets masked.
    pub command: String,
    /// What it came to: `red` or `unheard`.
    pub result: String,
    /// The person's words.
    pub why: String,
    pub by: String,
    pub at: String,
}

/// From when the runs of a seat are a task's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunsBegin {
    /// The first claim filed since the seat was last named to write the task.
    pub claim: String,
    pub claimed_at: String,
    /// When the last done sent back by anyone but the seat itself was filed: by a review of it that
    /// failed, the person's 不對, its tester's `not_ok`. Whoever sent it back saw the runs it has.
    pub back_at: Option<String>,
    /// That done.
    pub back: Option<String>,
}

impl RunsBegin {
    /// The later of the two.
    pub fn at(&self) -> &str {
        let back = self.back_at.as_deref().unwrap_or_default();
        back.max(self.claimed_at.as_str())
    }
}

/// Each of the three names the done it sent back, whose time is taken and not its own: a red run
/// since that done was filed is on no ticket yet, and nobody saw it (18992 on 71c7e47d8 L1).
const BACK_SQL: &str = "SELECT d.id, d.at FROM tickets d
     WHERE d.item = ?1 AND d.kind = 'done' AND d.id IN (
    SELECT k.about FROM tickets t
      JOIN ticket_checks k ON k.ticket = t.id AND k.verdict = 'fail'
     WHERE t.item = ?1 AND t.kind = 'review' AND t.who <> ?2
    UNION ALL SELECT done_ticket FROM item_sendbacks WHERE item = ?1
    UNION ALL SELECT rd.done FROM cell_reports r JOIN report_dones rd ON rd.report = r.id
     WHERE r.item = ?1 AND r.result = 'not_ok' AND r.seat <> ?2)
     ORDER BY d.at DESC, d.rowid DESC LIMIT 1";

impl FlowDb {
    /// The runs of `item` the person set aside, the first said first.
    pub fn run_asides(&self, item: &str) -> Result<Vec<RunAsideRow>> {
        let c = self.read()?;
        let mut st = c.prepare(
            "SELECT id, item, run, command, result, why, by, at FROM run_asides
             WHERE item = ?1 ORDER BY rowid",
        )?;
        let rows = st.query_map([item], |r| {
            Ok(RunAsideRow {
                id: r.get(0)?,
                item: r.get(1)?,
                run: r.get(2)?,
                command: r.get(3)?,
                result: r.get(4)?,
                why: r.get(5)?,
                by: r.get(6)?,
                at: r.get(7)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// From when the runs of `seat`, which writes `item`, are the task's; none: it filed no claim
    /// since it was named. A seat that wrote it before and is named again begins again: what it ran
    /// between was of another task (18992 on 做法 r2 L2).
    pub fn runs_begin(&self, item: &str, seat: &str) -> Result<Option<RunsBegin>> {
        let c = self.read()?;
        let named: Option<String> = c
            .query_row(
                "SELECT at FROM item_roles
                 WHERE item = ?1 AND role = ?2 AND seat = ?3 AND active = 1
                 ORDER BY rowid DESC LIMIT 1",
                params![item, Role::Write.as_str(), seat],
                |r| r.get(0),
            )
            .optional()?;
        let Some(named) = named else {
            return Ok(None);
        };
        let claim: Option<(String, String)> = c
            .query_row(
                "SELECT id, at FROM tickets
                 WHERE item = ?1 AND kind = ?2 AND at >= ?3 AND who IN (?4, ?5)
                 ORDER BY rowid LIMIT 1",
                params![item, TicketKind::Claim.as_str(), named, seat, PERSON],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((claim, claimed_at)) = claim else {
            return Ok(None);
        };
        let back: Option<(String, String)> = c
            .query_row(BACK_SQL, params![item, seat], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?;
        let (back, back_at) = back.unzip();
        Ok(Some(RunsBegin {
            claim,
            claimed_at,
            back_at,
            back,
        }))
    }

    /// The person's word on one run, in one IMMEDIATE transaction. Said already of this run: 409
    /// `run_set_aside`, nothing more kept.
    pub fn run_aside(
        &self,
        r: RunAsideRow,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&RunAsideRow) -> String + Send + 'static,
    ) -> Result<Wrote<RunAsideRow>> {
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            if item_in(&tx, &r.item)?.is_none() {
                return refused(tx, &key, keep, FlowRefused::ItemMissing);
            }
            if done_in(&tx, &r.item)? {
                return refused(tx, &key, keep, FlowRefused::ItemDone);
            }
            if aside_in(&tx, &r.item)? {
                return refused(tx, &key, keep, FlowRefused::ItemDeferred);
            }
            let there: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM run_asides WHERE item = ?1 AND run = ?2)",
                params![r.item, r.run],
                |r| r.get(0),
            )?;
            if there {
                let why = said(409, "run_set_aside", "this run is set aside already", false);
                return refused(tx, &key, keep, why);
            }
            tx.execute(
                "INSERT INTO run_asides (id, item, run, command, result, why, by, at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![r.id, r.item, r.run, r.command, r.result, r.why, r.by, r.at],
            )?;
            keep_in(&tx, &key, &answer(&r))?;
            tx.commit()?;
            Ok(Wrote::New(r))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    const T: [&str; 6] = ["t0", "t1", "t2", "t3", "t4", "t5"];

    struct Flow {
        _dir: tempfile::TempDir,
        path: PathBuf,
        db: FlowDb,
    }

    fn private(p: &Path) -> std::io::Result<()> {
        let new = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(p);
        new.map(|_| ())
    }

    fn open_at(p: &Path) -> FlowDb {
        match FlowDb::open(p, &private) {
            Ok(db) => db,
            Err(e) => panic!("open: {e}"),
        }
    }

    /// Task `i1`, `seat_w` named to write it at `t0`.
    fn flow() -> Flow {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join(FLOW_FILE);
        let db = open_at(&path);
        let f = Flow {
            _dir: dir,
            path,
            db,
        };
        f.raw()
            .execute_batch(
                "INSERT INTO projects (id, name, station, ruleset, rev, tree_rev, created_at)
                 VALUES ('p1', 'P', 'draft', 'builtin:general', 1, 1, 't');
                 INSERT INTO items (id, project, level, ord, name, how_to_test, rev)
                 VALUES ('i1', 'p1', 1, 1, 'Plum', 'look', 1);",
            )
            .expect("task");
        f.named("seat_w", T[0]);
        f
    }

    impl Flow {
        fn raw(&self) -> Connection {
            Connection::open(&self.path).expect("raw")
        }

        fn named(&self, seat: &str, at: &str) {
            let sql = "INSERT INTO item_roles (id, item, role, seat, active, set_by, at)
                       VALUES (?1, 'i1', 'write', ?2, 1, 'page:1', ?3)";
            let id = format!("w-{seat}-{at}");
            let n = self.raw().execute(sql, params![id, seat, at]);
            n.expect("named");
        }

        fn ticket(&self, id: &str, kind: &str, who: &str, at: &str) {
            let sql = "INSERT INTO tickets (id, project, item, kind, who, body, at)
                       VALUES (?1, 'p1', 'i1', ?2, ?3, '{}', ?4)";
            let n = self.raw().execute(sql, params![id, kind, who, at]);
            n.expect("ticket");
        }

        /// `who`'s review of `about`, which failed.
        fn failed(&self, id: &str, who: &str, about: &str, at: &str) {
            self.ticket(id, "review", who, at);
            let sql = "INSERT INTO ticket_checks (ticket, item, about, verdict, checks, at)
                       VALUES (?1, 'i1', ?2, 'fail', '{}', ?3)";
            let n = self.raw().execute(sql, params![id, about, at]);
            n.expect("check");
        }

        fn not_ok(&self, id: &str, seat: &str, about: &str, at: &str) {
            let sql = "INSERT INTO cell_reports
                         (id, step, item, cell, version, result, said, seat, at)
                       VALUES (?1, 's1', 'i1', 'c', 1, 'not_ok', 'x', ?2, ?3)";
            let n = self.raw().execute(sql, params![id, seat, at]);
            n.expect("report");
            let sql = "INSERT INTO report_dones (report, done) VALUES (?1, ?2)";
            let n = self.raw().execute(sql, params![id, about]);
            n.expect("its done");
        }

        fn from(&self, seat: &str) -> Option<String> {
            let b = self.db.runs_begin("i1", seat).expect("read");
            b.map(|b| b.at().to_owned())
        }

        fn aside(&self, id: &str, run: &str) -> String {
            let r = RunAsideRow {
                id: id.into(),
                item: "i1".into(),
                run: run.into(),
                command: "cargo test -p plumm".into(),
                result: "red".into(),
                why: "a typo".into(),
                by: "page:1".into(),
                at: T[5].into(),
            };
            let key = ReqKey {
                who: "page:1".into(),
                req_key: id.into(),
                body_sha: "sha".into(),
                at: T[5].into(),
            };
            let w = self.db.run_aside(r, key, |_| None, |_| String::new());
            match w.expect("write") {
                Wrote::New(_) => "new".into(),
                Wrote::Refused(FlowRefused::Answer { body, .. }) => body,
                other => format!("{other:?}"),
            }
        }
    }

    // RAS1 (afb95 on 7ce3fe60a L1) a claim filed again begins nothing; the work sent back by
    // another does, from when the done it sent back was filed: what ran since is on no ticket yet
    // (18992 on 71c7e47d8 L1)
    #[test]
    fn a_seats_runs_count_from_its_first_claim_or_the_last_done_sent_back() {
        let f = flow();
        assert_eq!(f.from("seat_w"), None, "reason: before_a_claim");
        f.ticket("c1", "claim", "seat_w", T[1]);
        f.ticket("c2", "claim", "seat_w", T[2]);
        assert_eq!(f.from("seat_w").as_deref(), Some(T[1]), "reason: washed");
        f.ticket("d1", "done", "seat_w", T[2]);
        // its own 自查, its own not_ok, and a review of the plan are no one else's look at the work
        f.failed("r0", "seat_w", "d1", T[5]);
        f.not_ok("n0", "seat_w", "d1", T[5]);
        f.failed("r1", "seat_b", "c2", T[5]);
        assert_eq!(f.from("seat_w").as_deref(), Some(T[1]), "reason: by_itself");
        f.failed("r2", "seat_b", "d1", T[5]);
        assert_eq!(f.from("seat_w").as_deref(), Some(T[2]), "reason: reviewed");
        f.ticket("d2", "done", "seat_w", T[3]);
        assert_eq!(f.from("seat_w").as_deref(), Some(T[2]), "reason: not_back");
        f.not_ok("n1", "seat_t", "d2", T[5]);
        assert_eq!(f.from("seat_w").as_deref(), Some(T[3]), "reason: tested");
        f.ticket("d3", "done", "seat_w", T[4]);
        let no = "INSERT INTO item_sendbacks
                    (id, project, item, done_ticket, lines, saw, told, at)
                  VALUES ('b1', 'p1', 'i1', 'd3', '1', 'x', 0, 't5')";
        f.raw().execute(no, []).expect("不對");
        assert_eq!(f.from("seat_w").as_deref(), Some(T[4]), "reason: you_said");
    }

    // RAS2 (18992 on 做法 r2 L2) another seat's claim is not the new writer's, and one that writes
    // it again begins at its claim since
    #[test]
    fn a_seat_named_again_counts_from_its_claim_since() {
        let f = flow();
        f.ticket("c1", "claim", "seat_w", T[1]);
        f.named("seat_x", T[2]);
        assert_eq!(f.from("seat_x"), None, "reason: anothers_claim");
        f.ticket("c2", "claim", "seat_x", T[3]);
        assert_eq!(f.from("seat_x").as_deref(), Some(T[3]));
        f.named("seat_w", T[4]);
        assert_eq!(f.from("seat_w"), None, "reason: from_its_time_before");
        f.ticket("c3", "claim", PERSON, T[5]);
        let from = f.from("seat_w");
        assert_eq!(from.as_deref(), Some(T[5]), "reason: filed_for_it");
    }

    // RAS3 a run is set aside once, kept as it was said, and never changed or taken out
    #[test]
    fn a_run_is_set_aside_once_and_for_good() {
        let f = flow();
        assert_eq!(f.aside("a1", "t1/k"), "new");
        let same = f.aside("a1", "t1/k");
        assert_eq!(same, "Replayed(\"\")", "reason: another_row");
        let again = f.aside("a2", "t1/k");
        assert!(again.contains("run_set_aside"), "reason: twice {again}");
        assert_eq!(f.aside("a3", "t2/k"), "new", "reason: of_the_command");
        let all = f.db.run_asides("i1").expect("read");
        let runs: Vec<&str> = all.iter().map(|r| r.run.as_str()).collect();
        assert_eq!(runs, ["t1/k", "t2/k"]);
        assert_eq!(all[0].why, "a typo");
        for sql in ["UPDATE run_asides SET why = 'x'", "DELETE FROM run_asides"] {
            assert!(f.raw().execute(sql, []).is_err(), "reason: rewritten {sql}");
        }
    }

    // RAS4 a version 27 file opens with the table, its rows kept
    #[test]
    fn a_version_27_file_gets_the_table() {
        let f = flow();
        let Flow { _dir, path, db } = f;
        drop(db);
        let c = Connection::open(&path).expect("raw");
        c.execute_batch("DROP TABLE run_asides").expect("drop");
        c.pragma_update(None, "user_version", V_TESTERS)
            .expect("back to 27");
        drop(c);
        let db = open_at(&path);
        assert!(db.item("i1").expect("read").is_some(), "reason: rows_lost");
        assert_eq!(db.run_asides("i1").expect("read"), []);
    }
}
