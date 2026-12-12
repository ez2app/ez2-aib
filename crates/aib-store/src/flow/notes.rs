//! FLOW 3.3.3 記一筆 in the file (version [`V_NOTES`]; 3.3 做法 r3 §4, its 補 r4, r4a and r5):
//! what the person writes down on an item for the AI that works it, and what became of it.
//!
//! - `notes`: the person's words, only added. `note_sent`: a note handed to a seat in an answer,
//!   a row each time, with the conversation (`session`) the seat was in. `note_acks`: how the
//!   seat says it took the note, once a note and seat.
//! - **Who gets a note**: the seat that writes the task now (the latest named), a task not done
//!   and not put aside; the note is on the task or on an item above it. A seat named later gets
//!   it too: whom it goes to is read when it goes, never kept.
//! - **How often**: at most [`NOTE_TIMES`] times in one conversation until it is answered: the
//!   answer carrying it may be lost on the way. A conversation known to be another one starts
//!   again; one not known (its id not reported yet) is taken as the same.
//! - [`FlowDb::notes_take`] picks and writes in one transaction: two answers at once never both
//!   count a note as the same time.
//! - `note_wakes`: a letter that told an idle seat notes wait for it, a row each; its id names
//!   the seat, the notes it was for and which time it is ([`NOTE_WAKES`] at most). A note more
//!   is another lot, counted anew.

use super::*;

/// The longest note, in characters.
pub const NOTE_TEXT_MAX: usize = 2000;
/// The most notes one answer carries, and the most characters of them.
pub const NOTES_AT_ONCE: usize = 5;
pub const NOTES_CHARS: usize = 4000;
/// How many times a note goes to a seat in one conversation while it is not answered.
pub const NOTE_TIMES: usize = 2;
/// How many letters tell a seat of the same notes while it takes none of them.
pub const NOTE_WAKES: usize = 3;

/// One note, the person's words as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteRow {
    pub id: String,
    pub project: String,
    pub item: String,
    pub text: String,
    pub by: String,
    pub at: String,
}

/// A note to write: its project is the item's, its time the request's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewNote {
    pub id: String,
    pub item: String,
    pub text: String,
    pub by: String,
}

/// A note put in an answer to a seat, for the `times`th time in all; `again`: it was in this
/// conversation already.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteGiven {
    pub note: NoteRow,
    pub times: usize,
    pub again: bool,
}

/// How a seat says it took a note, on its 回頭看單 `lookback`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteAck {
    pub note: String,
    pub seat: String,
    pub how: String,
    pub lookback: String,
    pub at: String,
}

/// What became of a note with one seat: when it was first handed to it, and its answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteWith {
    pub seat: String,
    pub sent_at: String,
    pub ack: Option<NoteAck>,
}

/// The notes that wait for a seat: `task` one it works, `lot` what names these notes together,
/// `told` how many letters told it of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotesWaiting {
    pub task: String,
    pub notes: Vec<String>,
    pub lot: String,
    pub told: usize,
}

const NOTE_SELECT: &str = "SELECT n.id, n.project, n.item, n.text, n.by, n.at FROM notes n";

fn note_from(r: &Row<'_>) -> rusqlite::Result<NoteRow> {
    Ok(NoteRow {
        id: r.get(0)?,
        project: r.get(1)?,
        item: r.get(2)?,
        text: r.get(3)?,
        by: r.get(4)?,
        at: r.get(5)?,
    })
}

/// `item` and every item above it; none: one of them is put aside, or is not there.
fn chain_in(c: &Connection, item: &str) -> rusqlite::Result<Option<Vec<String>>> {
    let mut out: Vec<String> = Vec::new();
    let mut at = Some(item.to_owned());
    while let Some(id) = at {
        let row: Option<(Option<String>, bool)> = c
            .query_row(
                "SELECT parent, skip_at IS NOT NULL FROM items WHERE id = ?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((parent, false)) = row else {
            return Ok(None);
        };
        if out.contains(&id) {
            return Ok(None);
        }
        out.push(id);
        at = parent;
    }
    Ok(Some(out))
}

/// The tasks `seat` writes now, not done nor put aside, each with what is above it (itself the
/// first).
fn tasks_of_writer_in(c: &Connection, seat: &str) -> rusqlite::Result<Vec<Vec<String>>> {
    let named: Vec<String> = {
        let sql = "SELECT DISTINCT item FROM item_roles WHERE seat = ?1 AND role = ?2";
        let mut st = c.prepare(sql)?;
        let rows = st.query_map(params![seat, Role::Write.as_str()], |r| r.get(0))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    let mut out = Vec::new();
    for item in named {
        if writer_in(c, &item)?.as_deref() != Some(seat) || done_in(c, &item)? {
            continue;
        }
        out.extend(chain_in(c, &item)?);
    }
    Ok(out)
}

/// The items whose notes `seat` gets now: [`tasks_of_writer_in`] and what is above each.
fn items_of_writer_in(c: &Connection, seat: &str) -> rusqlite::Result<BTreeSet<String>> {
    let tasks = tasks_of_writer_in(c, seat)?;
    Ok(tasks.into_iter().flatten().collect())
}

/// Whether it is `seat`'s turn at the task `item`: begun, or called to it. One that waits for
/// what it needs is neither, and no letter is sent for its notes: they go with its first act.
fn at_work_in(c: &Connection, seat: &str, item: &str) -> rusqlite::Result<bool> {
    let sql = "SELECT EXISTS(SELECT 1 FROM steps WHERE item = ?1)";
    let begun: bool = c.query_row(sql, params![item], |r| r.get(0))?;
    let called = || calls::calls_on_in(c, seat);
    Ok(begun || called()?.iter().any(|w| w.key.item == item))
}

/// The notes on `items` that `seat` has not answered, oldest first, each with how many times it
/// was handed to the seat: in all, and in the conversation `session`.
fn open_in(
    c: &Connection,
    seat: &str,
    session: Option<&str>,
    items: &BTreeSet<String>,
) -> rusqlite::Result<Vec<(NoteRow, usize, usize)>> {
    let mut st = c.prepare(&format!(
        "{NOTE_SELECT} WHERE n.item = ?1
           AND NOT EXISTS (SELECT 1 FROM note_acks a WHERE a.note = n.id AND a.seat = ?2)"
    ))?;
    let mut notes: Vec<NoteRow> = Vec::new();
    for item in items {
        let rows = st.query_map(params![item, seat], note_from)?;
        notes.extend(rows.collect::<rusqlite::Result<Vec<_>>>()?);
    }
    notes.sort_by(|a, b| (&a.at, &a.id).cmp(&(&b.at, &b.id)));
    let mut st = c.prepare("SELECT session FROM note_sent WHERE note = ?1 AND seat = ?2")?;
    let mut out = Vec::with_capacity(notes.len());
    for n in notes {
        let rows = st.query_map(params![n.id, seat], |r| r.get::<_, Option<String>>(0))?;
        let all: Vec<Option<String>> = rows.collect::<rusqlite::Result<_>>()?;
        // another conversation only when both ids are known and differ
        let other = |s: &&Option<String>| matches!((s, session), (Some(a), Some(b)) if a != b);
        let here = all.iter().filter(|s| !other(s)).count();
        out.push((n, all.len(), here));
    }
    Ok(out)
}

/// What one answer carries of `open`: those not handed in this conversation first, then those
/// handed fewer than [`NOTE_TIMES`] times, within the two limits.
fn picked(mut open: Vec<(NoteRow, usize, usize)>) -> Vec<NoteGiven> {
    open.retain(|(_, _, here)| *here < NOTE_TIMES);
    open.sort_by_key(|(_, _, here)| *here > 0);
    open.truncate(fits(open.iter().map(|(n, _, _)| n)));
    let given = open.into_iter().map(|(note, all, here)| NoteGiven {
        note,
        times: all + 1,
        again: here > 0,
    });
    given.collect()
}

/// How many of `notes`, from the first, go in one answer with their words: [`NOTES_AT_ONCE`]
/// and [`NOTES_CHARS`]; one alone always goes.
pub fn fits<'a>(notes: impl Iterator<Item = &'a NoteRow>) -> usize {
    let (mut n, mut chars) = (0, 0);
    for r in notes {
        chars += r.text.chars().count();
        if n == NOTES_AT_ONCE || (chars > NOTES_CHARS && n > 0) {
            break;
        }
        n += 1;
    }
    n
}

/// Keeps how a seat took a note, once: another sheet that named it was first, and its answer
/// stays.
pub(super) fn ack_in(tx: &Transaction<'_>, a: &NoteAck) -> rusqlite::Result<usize> {
    tx.execute(
        "INSERT INTO note_acks (note, seat, how, lookback, at)
         SELECT ?1, ?2, ?3, ?4, ?5
         WHERE NOT EXISTS (SELECT 1 FROM note_acks WHERE note = ?1 AND seat = ?2)",
        params![a.note, a.seat, a.how, a.lookback, a.at],
    )
}

impl NotesWaiting {
    /// The id of the letter that tells `seat` of them next, and what its send key ends with.
    pub fn next_id(&self, seat: &str) -> String {
        format!("{seat}:{}:{}", self.lot, self.told + 1)
    }
}

impl FlowDb {
    /// Write a note on an item of the tree now (one of a breakdown before is [`ItemMissing`]: no
    /// card shows it and no seat writes it), neither done nor put aside (itself or above it).
    ///
    /// [`ItemMissing`]: FlowRefused::ItemMissing
    pub fn add_note(
        &self,
        n: NewNote,
        key: ReqKey,
        keep: Keep,
        answer: impl FnOnce(&NoteRow) -> String + Send + 'static,
    ) -> Result<Wrote<NoteRow>> {
        self.write(move |c| {
            let tx = c.transaction()?;
            if let Some(w) = replay(&tx, &key)? {
                return Ok(w);
            }
            let Some(item) = item_in(&tx, &n.item)? else {
                return refused(tx, &key, keep, FlowRefused::ItemMissing);
            };
            let now = current_items_in(&tx, &item.project)?;
            if !now.iter().any(|i| i.id == item.id) {
                return refused(tx, &key, keep, FlowRefused::ItemMissing);
            }
            if chain_in(&tx, &item.id)?.is_none() {
                return refused(tx, &key, keep, FlowRefused::AlreadySkipped);
            }
            if done_in(&tx, &item.id)? {
                return refused(tx, &key, keep, FlowRefused::ItemDone);
            }
            let row = NoteRow {
                id: n.id,
                project: item.project,
                item: item.id,
                text: n.text,
                by: n.by,
                at: key.at.clone(),
            };
            tx.execute(
                "INSERT INTO notes (id, project, item, text, by, at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![row.id, row.project, row.item, row.text, row.by, row.at],
            )?;
            keep_in(&tx, &key, &answer(&row))?;
            tx.commit()?;
            Ok(Wrote::New(row))
        })
    }

    /// The notes the answer to `seat` carries now, written as handed to it in the same
    /// transaction. Empty: none is due, and nothing is written.
    pub fn notes_take(
        &self,
        seat: &str,
        session: Option<&str>,
        at: &str,
    ) -> Result<Vec<NoteGiven>> {
        let (seat, at) = (seat.to_owned(), at.to_owned());
        let session = session.map(str::to_owned);
        self.write(move |c| {
            let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let items = items_of_writer_in(&tx, &seat)?;
            let due = picked(open_in(&tx, &seat, session.as_deref(), &items)?);
            for g in &due {
                tx.execute(
                    "INSERT INTO note_sent (id, note, seat, session, at)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![
                        format!("{}:{seat}:{}", g.note.id, g.times),
                        g.note.id,
                        seat,
                        session,
                        at
                    ],
                )?;
            }
            tx.commit()?;
            Ok(due)
        })
    }

    /// The notes on `item` and above it that were not handed to `seat` in this conversation.
    /// Only of a task whose notes [`FlowDb::notes_take`] gives it: never waiting for one that
    /// no answer will carry.
    pub fn notes_unseen(
        &self,
        seat: &str,
        session: Option<&str>,
        item: &str,
    ) -> Result<Vec<NoteRow>> {
        let c = self.read()?;
        if writer_in(&c, item)?.as_deref() != Some(seat) || done_in(&c, item)? {
            return Ok(Vec::new());
        }
        let items = chain_in(&c, item)?
            .unwrap_or_default()
            .into_iter()
            .collect();
        let open = open_in(&c, seat, session, &items)?;
        let unseen = open.into_iter().filter(|(_, _, here)| *here == 0);
        Ok(unseen.map(|(n, _, _)| n).collect())
    }

    /// The notes `seat` was not handed in this conversation, of the tasks it is its turn at;
    /// none: no such note.
    pub fn notes_waiting(&self, seat: &str, session: Option<&str>) -> Result<Option<NotesWaiting>> {
        let c = self.read()?;
        let mut tasks = Vec::new();
        for t in tasks_of_writer_in(&c, seat)? {
            let Some(task) = t.first() else {
                continue;
            };
            if at_work_in(&c, seat, task)? {
                tasks.push(t);
            }
        }
        let items: BTreeSet<String> = tasks.iter().flatten().cloned().collect();
        let open = open_in(&c, seat, session, &items)?;
        let fresh = open.into_iter().filter(|(_, _, here)| *here == 0);
        let due: Vec<NoteRow> = fresh.map(|(n, _, _)| n).collect();
        let Some(first) = due.first() else {
            return Ok(None);
        };
        let of = tasks.iter().find(|t| t.contains(&first.item));
        let Some(task) = of.and_then(|t| t.first()).cloned() else {
            return Ok(None);
        };
        let mut notes: Vec<String> = due.into_iter().map(|n| n.id).collect();
        notes.sort();
        let mut lot = sha256_hex(&notes.join("\n"));
        lot.truncate(16);
        let told: i64 = c.query_row(
            "SELECT COUNT(*) FROM note_wakes WHERE seat = ?1 AND substr(id, 1, length(?2)) = ?2",
            params![seat, format!("{seat}:{lot}:")],
            |r| r.get(0),
        )?;
        Ok(Some(NotesWaiting {
            task,
            notes,
            lot,
            told: usize::try_from(told).unwrap_or(NOTE_WAKES),
        }))
    }

    /// Keeps that a letter told `seat` of the notes `w`, its next time; whether it was not kept
    /// before (two looks at once name the same one).
    pub fn note_woken(&self, seat: &str, w: &NotesWaiting, at: &str) -> Result<bool> {
        let (id, seat, at) = (w.next_id(seat), seat.to_owned(), at.to_owned());
        self.write(move |c| {
            let n = c.execute(
                "INSERT INTO note_wakes (id, seat, at)
                 SELECT ?1, ?2, ?3 WHERE NOT EXISTS (SELECT 1 FROM note_wakes WHERE id = ?1)",
                params![id, seat, at],
            )?;
            Ok(n == 1)
        })
    }

    /// The seats a note on `item` goes to: the writers of it and of what is under it.
    pub fn writers_under(&self, item: &str) -> Result<BTreeSet<String>> {
        let c = self.read()?;
        let named: Vec<String> = {
            let mut st = c.prepare("SELECT DISTINCT seat FROM item_roles WHERE role = ?1")?;
            let rows = st.query_map(params![Role::Write.as_str()], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let mut out = BTreeSet::new();
        for seat in named {
            let tasks = tasks_of_writer_in(&c, &seat)?;
            if tasks.iter().flatten().any(|i| i == item) {
                out.insert(seat);
            }
        }
        Ok(out)
    }

    /// The project's notes handed to `seat` and not answered by it, oldest first.
    pub fn notes_unanswered(&self, seat: &str, project: &str) -> Result<Vec<NoteRow>> {
        let c = self.read()?;
        let mut st = c.prepare(&format!(
            "{NOTE_SELECT} WHERE n.project = ?1
               AND EXISTS (SELECT 1 FROM note_sent s WHERE s.note = n.id AND s.seat = ?2)
               AND NOT EXISTS (SELECT 1 FROM note_acks a WHERE a.note = n.id AND a.seat = ?2)
             ORDER BY n.at, n.id"
        ))?;
        let rows = st.query_map(params![project, seat], note_from)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// The notes on `item`, oldest first, each with what became of it with every seat it was
    /// handed to.
    pub fn notes_on(&self, item: &str) -> Result<Vec<(NoteRow, Vec<NoteWith>)>> {
        let c = self.read()?;
        let notes: Vec<NoteRow> = {
            let mut st = c.prepare(&format!("{NOTE_SELECT} WHERE n.item = ?1 ORDER BY n.rowid"))?;
            let rows = st.query_map(params![item], note_from)?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let mut st = c.prepare(
            "SELECT s.seat, MIN(s.at), a.how, a.lookback, a.at FROM note_sent s
             LEFT JOIN note_acks a ON a.note = s.note AND a.seat = s.seat
             WHERE s.note = ?1 GROUP BY s.seat ORDER BY MIN(s.rowid)",
        )?;
        let mut out = Vec::with_capacity(notes.len());
        for n in notes {
            let rows = st.query_map(params![n.id], |r| {
                let seat: String = r.get(0)?;
                let how: Option<String> = r.get(2)?;
                let ack = match how {
                    Some(how) => Some(NoteAck {
                        note: n.id.clone(),
                        seat: seat.clone(),
                        how,
                        lookback: r.get(3)?,
                        at: r.get(4)?,
                    }),
                    None => None,
                };
                Ok(NoteWith {
                    seat,
                    sent_at: r.get(1)?,
                    ack,
                })
            })?;
            let with = rows.collect::<rusqlite::Result<Vec<_>>>()?;
            out.push((n, with));
        }
        Ok(out)
    }
}
