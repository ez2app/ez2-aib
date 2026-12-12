//! FLOW 2.4.6 收據 in the file (version [`V_TESTERS`]; 做法 r9 §2, §3): what became of each receipt
//! run a seat asked for of one of its heads, kept beside aibd's own list of runs (which drops the
//! old ones): a cell that asks for a receipt is judged by these rows, the same after a start.
//! Only added to. What a row is worth is aibd's to say; what it read is kept as aibd wrote it.

use super::*;

/// The state of the row of the person's words: the seat asks once more.
pub const AGAIN: &str = "again";
/// The state of a request the runner did not take (its reason in `why`).
pub const REFUSED: &str = "refused";
/// The state of a run under way when aibd's own list of runs did not read.
pub const UNREAD: &str = "unread";

/// One row of `receipt_rows`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiptRow {
    pub id: String,
    pub seat: String,
    pub head: String,
    /// The run's id; of an [`AGAIN`] its own.
    pub run: String,
    pub state: String,
    pub why: Option<String>,
    /// What aibd read in the receipt, as JSON; none: nothing was read.
    pub read: Option<String>,
    pub at: String,
}

impl ReceiptRow {
    /// Asked for and not ended.
    pub fn under_way(&self) -> bool {
        stage(&self.state) < ENDED
    }
}

const ENDED: u8 = 3;

/// How far a run has come: what is told late of an earlier one changes nothing. That its list no
/// longer had it, or did not read, is put right by how it really ended.
fn stage(state: &str) -> u8 {
    match state {
        "asking" => 0,
        "waiting_owner" => 1,
        "running" => 2,
        "lost" | UNREAD => ENDED,
        _ => ENDED + 1,
    }
}

/// The receipt a report named, as it was read then ([`FlowDb::cell_report`] keeps it).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReportRun {
    pub run: String,
    pub head: String,
    pub host: String,
    pub os: String,
    pub passed: i64,
    pub failed: i64,
    pub skipped: i64,
    pub knives: i64,
    pub bit: i64,
    pub out_sha: String,
}

const RECEIPT_SELECT: &str = "SELECT id, seat, head, run, state, why, read, at FROM receipt_rows";

fn receipt_from(r: &Row<'_>) -> rusqlite::Result<ReceiptRow> {
    Ok(ReceiptRow {
        id: r.get(0)?,
        seat: r.get(1)?,
        head: r.get(2)?,
        run: r.get(3)?,
        state: r.get(4)?,
        why: r.get(5)?,
        read: r.get(6)?,
        at: r.get(7)?,
    })
}

fn put_in(c: &Connection, r: &ReceiptRow) -> rusqlite::Result<()> {
    c.execute(
        "INSERT INTO receipt_rows (id, seat, head, run, state, why, read, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![r.id, r.seat, r.head, r.run, r.state, r.why, r.read, r.at],
    )?;
    Ok(())
}

/// The receipt the report `report` named, kept with it.
pub(super) fn report_run_in(
    c: &Connection,
    report: &str,
    r: &ReportRun,
    at: &str,
) -> rusqlite::Result<()> {
    c.execute(
        "INSERT INTO cell_report_runs (report, run, head, host, os, passed, failed, skipped,
                                       knives, bit, out_sha, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            report, r.run, r.head, r.host, r.os, r.passed, r.failed, r.skipped, r.knives, r.bit,
            r.out_sha, at
        ],
    )?;
    Ok(())
}

impl FlowDb {
    /// What became of a run; `false`: the last row of that run says the same already (a start
    /// tells them all again), or that it came further (two threads tell of one run).
    pub fn receipt_put(&self, r: ReceiptRow) -> Result<bool> {
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let last = tx
                .query_row(
                    &format!("{RECEIPT_SELECT} WHERE seat = ?1 AND run = ?2 ORDER BY rowid DESC"),
                    params![r.seat, r.run],
                    receipt_from,
                )
                .optional()?;
            // one refused is in no list, so its number is given to the next one asked for
            let last = last.filter(|l| l.state != REFUSED);
            let same = |l: &ReceiptRow| l.state == r.state && l.why == r.why && l.read == r.read;
            let past = |l: &ReceiptRow| stage(&l.state) > stage(&r.state) && r.at <= l.at;
            if last.is_some_and(|l| same(&l) || past(&l)) {
                return Ok(false);
            }
            put_in(&tx, &r)?;
            tx.commit()?;
            Ok(true)
        })
    }

    /// The person's words to ask once more, in one IMMEDIATE transaction: the task's last step
    /// still `step`, and the last row of the head still `seen` (a run asked for meanwhile, or the
    /// button pressed twice): else 409 `step_moved`, nothing kept.
    pub fn receipt_again(
        &self,
        r: ReceiptRow,
        at: (String, String),
        seen: Option<String>,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&ReceiptRow) -> String + Send + 'static,
    ) -> Result<Wrote<ReceiptRow>> {
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            let (item, step) = &at;
            let last = tx
                .query_row(
                    "SELECT id FROM receipt_rows WHERE seat = ?1 AND head = ?2
                     ORDER BY rowid DESC LIMIT 1",
                    params![r.seat, r.head],
                    |r| r.get::<_, String>(0),
                )
                .optional()?;
            if last_step_in(&tx, item)?.as_ref() != Some(step) || last != seen {
                return refused(tx, &key, keep, FlowRefused::StepMoved);
            }
            put_in(&tx, &r)?;
            keep_in(&tx, &key, &answer(&r))?;
            tx.commit()?;
            Ok(Wrote::New(r))
        })
    }

    /// Every row of the head `head` of `seat`, oldest first.
    pub fn receipts_of(&self, seat: &str, head: &str) -> Result<Vec<ReceiptRow>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!(
            "{RECEIPT_SELECT} WHERE seat = ?1 AND head = ?2 ORDER BY rowid"
        ))?;
        let rows = st.query_map(params![seat, head], receipt_from)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// The last row of each run of `seat`, oldest first.
    pub fn receipts_last(&self, seat: &str) -> Result<Vec<ReceiptRow>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!(
            "{RECEIPT_SELECT} WHERE rowid IN
             (SELECT MAX(rowid) FROM receipt_rows WHERE seat = ?1 GROUP BY run) ORDER BY rowid"
        ))?;
        let rows = st.query_map(params![seat], receipt_from)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// The last row of each run of any seat that is under way, oldest first.
    pub fn receipts_under_way(&self) -> Result<Vec<ReceiptRow>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!(
            "{RECEIPT_SELECT} WHERE rowid IN
             (SELECT MAX(rowid) FROM receipt_rows GROUP BY seat, run) ORDER BY rowid"
        ))?;
        let rows = st.query_map([], receipt_from)?;
        let mut rows = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        rows.retain(ReceiptRow::under_way);
        Ok(rows)
    }

    /// The receipt the report `report` named; none: it named none.
    pub fn report_run(&self, report: &str) -> Result<Option<ReportRun>> {
        let c = self.read()?;
        Ok(report_run_of(&c, report)?)
    }
}

/// [`FlowDb::report_run`], in the caller's transaction.
pub(super) fn report_run_of(c: &Connection, report: &str) -> rusqlite::Result<Option<ReportRun>> {
    let q = "SELECT run, head, host, os, passed, failed, skipped, knives, bit, out_sha
             FROM cell_report_runs WHERE report = ?1";
    c.query_row(q, params![report], |r| {
        Ok(ReportRun {
            run: r.get(0)?,
            head: r.get(1)?,
            host: r.get(2)?,
            os: r.get(3)?,
            passed: r.get(4)?,
            failed: r.get(5)?,
            skipped: r.get(6)?,
            knives: r.get(7)?,
            bit: r.get(8)?,
            out_sha: r.get(9)?,
        })
    })
    .optional()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn private(p: &Path) -> io::Result<()> {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(p)
            .map(|_| ())
    }

    fn row(id: &str, run: &str, state: &str) -> ReceiptRow {
        ReceiptRow {
            id: id.into(),
            seat: "seat_w1".into(),
            head: "h1".into(),
            run: run.into(),
            state: state.into(),
            why: None,
            read: None,
            at: "t".into(),
        }
    }

    // TRC1 (2.4.6 做法 r9 §3) what became of a run is kept once however often it is told, each
    // change of it a row; another head's and another seat's are not among them, and none is changed
    #[test]
    fn what_became_of_a_run_is_kept_once() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = FlowDb::open(&d.path().join(FLOW_FILE), &private).expect("open");
        assert!(db.receipt_put(row("r1", "a", "running")).expect("put"));
        assert!(!db.receipt_put(row("r2", "a", "running")).expect("put"));
        assert!(db.receipt_put(row("r3", "b", "running")).expect("put"));
        assert!(db.receipt_put(row("r4", "a", "red")).expect("put"));
        let other = ReceiptRow {
            head: "h2".into(),
            ..row("r5", "c", "running")
        };
        assert!(db.receipt_put(other).expect("put"));
        let ids = |rows: Vec<ReceiptRow>| rows.into_iter().map(|r| r.id).collect::<Vec<_>>();
        let of = db.receipts_of("seat_w1", "h1").expect("read");
        assert_eq!(ids(of), ["r1", "r3", "r4"], "reason: told_twice");
        let last = db.receipts_last("seat_w1").expect("read");
        assert_eq!(ids(last), ["r3", "r4", "r5"], "reason: not_the_last");
        assert!(db.receipts_of("seat_w2", "h1").expect("read").is_empty());
        let c = Connection::open(d.path().join(FLOW_FILE)).expect("raw");
        assert!(c.execute("DELETE FROM receipt_rows", []).is_err());
    }

    // TRC2 (18992 on f50593369 L2) two threads tell of one run, and the earlier word comes last:
    // how it ended stays; one only taken for lost is put right by how it ended
    #[test]
    fn a_word_that_comes_late_changes_nothing() {
        let d = tempfile::tempdir().expect("tempdir");
        let db = FlowDb::open(&d.path().join(FLOW_FILE), &private).expect("open");
        let put = |id: &str, run: &str, state: &str| {
            let new = db.receipt_put(row(id, run, state));
            new.expect("put")
        };
        assert!(put("r1", "a", "running"));
        assert!(!put("r2", "a", "waiting_owner"), "reason: asked_after_run");
        assert!(put("r3", "a", "red"));
        assert!(!put("r4", "a", "waiting_owner"), "reason: waits_after_end");
        assert!(!put("r5", "a", "lost"), "reason: lost_after_end");
        assert!(put("r6", "b", "asking"));
        assert!(put("r7", "c", "running"));
        let on = db.receipts_under_way().expect("read");
        let on: Vec<String> = on.into_iter().map(|r| r.run).collect();
        assert_eq!(on, ["b", "c"], "reason: ended_is_under_way");
        assert!(put("r8", "c", UNREAD));
        assert!(put("r9", "c", "done"), "reason: end_not_heard");
        assert_eq!(db.receipts_under_way().expect("read").len(), 1);
        // the number of one refused, or of one the list let go of, is another run's
        assert!(put("s1", "e", REFUSED));
        assert!(put("s2", "e", REFUSED), "reason: refused_again_unsaid");
        let next = put("s3", "e", "waiting_owner");
        assert!(next, "reason: number_given_again");
        let later = ReceiptRow {
            at: "u".into(),
            ..row("s4", "a", "waiting_owner")
        };
        assert!(db.receipt_put(later).expect("put"), "reason: later_run");
    }
}
