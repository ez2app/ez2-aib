//! ① timesave-grade: which items to run first, so a red one is seen early. It only orders: every
//! item still runs, and the base keeps the stages (a test never goes ahead of its build).

use aib_timesave_api::{serve, Ask, Rank, RankWhy};
use std::collections::BTreeSet;

fn main() {
    std::process::exit(serve(think));
}

/// Red last time, then what this change touches, then what never ran, then the rest; inside each
/// the quick ones first, and those of the same length as they were listed.
fn think(ask: &Ask) -> Vec<Rank> {
    let changed: BTreeSet<&str> = ask.changed.iter().map(String::as_str).collect();
    let mut order: Vec<(u8, u64, usize, RankWhy)> = ask
        .items
        .iter()
        .enumerate()
        .map(|(n, i)| {
            let why = match &i.last {
                Some(l) if !matches!(l.state.as_str(), "bit" | "unsure") => RankWhy::LastRed,
                _ if i.files.iter().any(|f| changed.contains(f.as_str())) => RankWhy::Touched,
                None => RankWhy::New,
                Some(_) => RankWhy::Rest,
            };
            let first = match why {
                RankWhy::LastRed => 0,
                RankWhy::Touched => 1,
                RankWhy::New => 2,
                RankWhy::Rest => 3,
            };
            // milliseconds; not known counts as long
            let long = i
                .secs
                .filter(|s| s.is_finite() && *s >= 0.0)
                .map_or(u64::MAX, |s| (s * 1000.0) as u64);
            (first, long, n, why)
        })
        .collect();
    order.sort_by_key(|(first, long, n, _)| (*first, *long, *n));
    order
        .into_iter()
        .zip(0_u32..)
        .map(|((_, _, n, why), rank)| Rank {
            id: ask.items[n].id.clone(),
            rank,
            why,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use aib_timesave_api::{Item, Last, V};

    fn item(id: &str, last: Option<&str>, secs: Option<f64>, file: &str) -> Item {
        Item {
            id: id.into(),
            stage: 0,
            files: vec![file.into()],
            needs: vec![],
            secs,
            last: last.map(|s| Last {
                state: s.into(),
                row: "r".into(),
                tree: None,
                env: None,
            }),
        }
    }

    #[test]
    fn red_last_time_comes_first_then_touched_then_new_then_quick() {
        let ask = Ask {
            v: V,
            root: "/p".into(),
            items: vec![
                item("slow", Some("bit"), Some(9.0), "a"),
                item("quick", Some("bit"), Some(1.0), "b"),
                item("new", None, None, "c"),
                item("touched", Some("bit"), Some(5.0), "src/d.ts"),
                item("red", Some("miss"), Some(20.0), "e"),
                item("stuck", Some("norun"), Some(2.0), "f"),
            ],
            changed: vec!["src/d.ts".into()],
            hosts: vec![],
            tree: None,
            env: None,
        };
        let r = think(&ask);
        let ids: Vec<&str> = r.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["stuck", "red", "touched", "new", "quick", "slow"]);
        assert_eq!(r[0].why, RankWhy::LastRed);
        assert_eq!(r[2].why, RankWhy::Touched);
        // every item, once
        assert_eq!(r.len(), ask.items.len());
    }
}
