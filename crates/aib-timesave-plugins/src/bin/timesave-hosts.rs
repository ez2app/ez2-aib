//! ④ timesave-hosts: which machine runs which item, when there is more than one. The longest
//! first, each to the machine that would be free soonest. With one machine it has nothing to say.
//! It picks only from the machines the base lists (who may be used, and what it costs, is the
//! base's question).

use aib_timesave_api::{serve, Ask, Place};

fn main() {
    std::process::exit(serve(think));
}

/// Items without a known time count as the middle one of those with a time (1 s when none has).
fn think(ask: &Ask) -> Vec<Place> {
    let hosts: Vec<_> = ask.hosts.iter().filter(|h| h.slots > 0).collect();
    if hosts.len() < 2 {
        return Vec::new();
    }
    let known = |s: Option<f64>| s.filter(|s| s.is_finite() && *s >= 0.0);
    let mut times: Vec<f64> = ask.items.iter().filter_map(|i| known(i.secs)).collect();
    times.sort_by(f64::total_cmp);
    let middle = times.get(times.len() / 2).copied().unwrap_or(1.0);
    let mut items: Vec<(f64, usize)> = ask
        .items
        .iter()
        .enumerate()
        .map(|(n, i)| (known(i.secs).unwrap_or(middle), n))
        .collect();
    items.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut busy = vec![0.0_f64; hosts.len()];
    let mut out = vec![String::new(); ask.items.len()];
    for (secs, n) in items {
        let mut best = 0;
        for h in 1..hosts.len() {
            if busy[h] < busy[best] {
                best = h;
            }
        }
        busy[best] += secs / f64::from(hosts[best].slots);
        out[n] = hosts[best].name.clone();
    }
    ask.items
        .iter()
        .zip(out)
        .map(|(i, host)| Place {
            id: i.id.clone(),
            host,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use aib_timesave_api::{Host, Item, V};

    #[test]
    fn the_long_ones_are_spread_and_one_machine_is_left_alone() {
        let item = |id: &str, secs: Option<f64>| Item {
            id: id.into(),
            stage: 0,
            files: vec![],
            needs: vec![],
            secs,
            last: None,
        };
        let host = |name: &str, slots| Host {
            name: name.into(),
            slots,
        };
        let mut ask = Ask {
            v: V,
            root: "/p".into(),
            items: vec![
                item("a", Some(1.0)),
                item("b", Some(10.0)),
                item("c", Some(9.0)),
                item("d", None),
            ],
            changed: vec![],
            hosts: vec![host("here", 1), host("second", 1), host("off", 0)],
            tree: None,
            env: None,
        };
        let p = think(&ask);
        assert_eq!(p.len(), 4, "every item once");
        let at = |id: &str| p.iter().find(|x| x.id == id).unwrap().host.clone();
        assert_ne!(at("b"), at("c"), "reason: both_long_on_one");
        assert!(p.iter().all(|x| x.host != "off"), "reason: sent_to_no_slot");
        ask.hosts.truncate(1);
        assert!(think(&ask).is_empty());
    }
}
