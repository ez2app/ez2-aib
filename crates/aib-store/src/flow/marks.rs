//! FLOW 2.4.5 B 合回只合審過的 (做法 r8 §1; afb95 L3): what each seat had in hand, when, read
//! from what was written and never from how the items look now. An item put aside, moved, given
//! to another seat or taken away keeps its marks.

use super::*;

/// What a mark says of its item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkOf {
    /// The seat claimed it: in its hand from here.
    Claim,
    /// The seat handed it in: out of its hand.
    Done,
    /// It was sent back: in the hand of the seat that handed it in last.
    Back,
}

/// One mark, in the order written. `head` is the copy's head AIB kept with the ticket; none for
/// a [`MarkOf::Back`], and for a ticket whose head was not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeatMark {
    pub of: MarkOf,
    pub item: String,
    pub seat: String,
    pub head: Option<String>,
    /// A [`MarkOf::Claim`] let go of when the project moved to another folder, its head left
    /// behind: the task's work is not counted from it (aibd says so; as read here, no).
    pub let_go: bool,
}

/// A claim or a done as read, with its time.
struct Filed {
    mark: SeatMark,
    at: String,
}

/// `backs` (item, time) put among `filed`, each as early as it can have been: after the item's
/// last done no later than it, and before the first ticket no earlier than it. One with no done
/// before it sends nothing back (the item is in hand already).
fn with_backs(filed: Vec<Filed>, backs: Vec<(String, String)>) -> Vec<SeatMark> {
    let mut put: BTreeMap<usize, Vec<SeatMark>> = BTreeMap::new();
    for (item, at) in backs {
        let last = filed
            .iter()
            .rposition(|f| f.mark.of == MarkOf::Done && f.mark.item == item && f.at <= at);
        let Some(last) = last else {
            continue;
        };
        let until = filed.iter().position(|f| f.at >= at).unwrap_or(filed.len());
        let back = SeatMark {
            of: MarkOf::Back,
            seat: filed[last].mark.seat.clone(),
            item,
            head: None,
            let_go: false,
        };
        put.entry(until.max(last + 1)).or_default().push(back);
    }
    let mut out = Vec::with_capacity(filed.len());
    for (i, f) in filed.into_iter().enumerate() {
        out.extend(put.remove(&i).unwrap_or_default());
        out.push(f.mark);
    }
    out.extend(put.into_values().flatten());
    out
}

impl FlowDb {
    /// Every claim, done and send-back of the file, of every project and seat, in the order
    /// written. A ticket's seat is the writer AIB kept with it, else who filed it.
    pub fn seat_marks(&self) -> Result<Vec<SeatMark>> {
        let mut c = self.read()?;
        // one moment for both lists
        let tx = c.transaction()?;
        let filed = {
            let mut st = tx.prepare(
                "SELECT t.kind, t.item,
                        COALESCE(CASE WHEN json_valid(k.checks)
                                      THEN json_extract(k.checks, '$.writer.value') END, t.who),
                        k.head, t.at
                 FROM tickets t LEFT JOIN ticket_checks k ON k.ticket = t.id
                 WHERE t.kind IN (?1, ?2) ORDER BY t.rowid",
            )?;
            let done = TicketKind::Done.as_str();
            let rows = st.query_map(params![TicketKind::Claim.as_str(), done], |r| {
                let kind: String = r.get(0)?;
                Ok(Filed {
                    mark: SeatMark {
                        of: if kind == done {
                            MarkOf::Done
                        } else {
                            MarkOf::Claim
                        },
                        item: r.get(1)?,
                        seat: r.get(2)?,
                        head: r.get(3)?,
                        let_go: false,
                    },
                    at: r.get(4)?,
                })
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        // the cells a task goes back to keep their kind as their key in every rulebook. Out of
        // the claim is no way back: the claim's own mark says it, also in the millisecond of a done
        let backs = {
            let mut st = tx.prepare(
                "SELECT item, at FROM steps
                 WHERE to_cell IN ('plan', 'code') AND from_cell <> 'claim' ORDER BY rowid",
            )?;
            let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()?
        };
        Ok(with_backs(filed, backs))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filed(of: MarkOf, item: &str, at: &str) -> Filed {
        Filed {
            mark: SeatMark {
                of,
                item: item.into(),
                seat: "a".into(),
                head: Some("h".into()),
                let_go: false,
            },
            at: at.into(),
        }
    }

    // DNW-M1 (afb95 r8 L3) a send-back of the same millisecond as its done comes after it, and
    // before every ticket that is not earlier; one with no done before it is none
    #[test]
    fn a_send_back_is_put_after_its_done_and_as_early_as_it_can_be() {
        let of = |v: Vec<SeatMark>| -> Vec<(MarkOf, String)> {
            v.into_iter().map(|m| (m.of, m.item)).collect()
        };
        let list = || {
            vec![
                filed(MarkOf::Claim, "1", "t1"),
                filed(MarkOf::Done, "1", "t2"),
                filed(MarkOf::Claim, "2", "t2"),
                filed(MarkOf::Done, "2", "t4"),
            ]
        };
        let one = |i: &str| i.to_owned();
        let back = |at: &str| with_backs(list(), vec![("1".into(), at.into())]);
        let want = [
            (MarkOf::Claim, one("1")),
            (MarkOf::Done, one("1")),
            (MarkOf::Back, one("1")),
            (MarkOf::Claim, one("2")),
            (MarkOf::Done, one("2")),
        ];
        assert_eq!(of(back("t2")), want, "reason: a_back_lost_at_the_same_time");
        let third = of(back("t3"));
        assert_eq!(third[3], (MarkOf::Back, one("1")), "reason: back_misplaced");
        assert_eq!(of(back("t9"))[4], (MarkOf::Back, one("1")));
        let before = with_backs(list(), vec![("2".into(), "t3".into())]);
        assert_eq!(before.len(), 4, "reason: a_back_with_no_done");
    }
}
