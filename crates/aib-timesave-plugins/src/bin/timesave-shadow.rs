//! ③ timesave-shadow: which items would say the same again. This version knows one reason only:
//! **nothing at all changed** since a run that passed (the whole project, the toolchain, the
//! system and the settings are the same). What a test really read is not written down yet; until
//! it is, "one other file changed" is "not known", and what is not known is not named.
//!
//! It names; it does not decide. The base judges each one again and, in this version, runs it
//! anyway and compares.

use aib_timesave_api::{serve, Ask, Same};

fn main() {
    std::process::exit(serve(think));
}

fn think(ask: &Ask) -> Vec<Same> {
    let (Some(tree), Some(env)) = (&ask.tree, &ask.env) else {
        return Vec::new();
    };
    ask.items
        .iter()
        .filter_map(|i| {
            let l = i.last.as_ref()?;
            (l.state == "bit" && l.tree.as_ref() == Some(tree) && l.env.as_ref() == Some(env)).then(
                || Same {
                    id: i.id.clone(),
                    row: l.row.clone(),
                },
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use aib_timesave_api::{Item, Last, V};

    #[test]
    fn only_a_pass_on_the_very_same_everything_is_named() {
        let item = |id: &str, state: &str, tree: Option<&str>, env: Option<&str>| Item {
            id: id.into(),
            stage: 0,
            files: vec![],
            needs: vec![],
            secs: None,
            last: Some(Last {
                state: state.into(),
                row: format!("row-{id}"),
                tree: tree.map(Into::into),
                env: env.map(Into::into),
            }),
        };
        let mut never = item("never", "bit", None, None);
        never.last = None;
        let mut ask = Ask {
            v: V,
            root: "/p".into(),
            items: vec![
                item("same", "bit", Some("t"), Some("e")),
                item("red", "miss", Some("t"), Some("e")),
                item("stuck", "norun", Some("t"), Some("e")),
                item("other-tree", "bit", Some("u"), Some("e")),
                item("other-env", "bit", Some("t"), Some("f")),
                item("no-tree", "bit", None, Some("e")),
                never,
            ],
            changed: vec![],
            hosts: vec![],
            tree: Some("t".into()),
            env: Some("e".into()),
        };
        let said = think(&ask);
        assert_eq!(said.len(), 1, "{said:?}");
        assert_eq!(
            (said[0].id.as_str(), said[0].row.as_str()),
            ("same", "row-same")
        );
        // the project itself is not known now: nothing, also where the last one was not known
        ask.tree = None;
        assert!(think(&ask).is_empty());
    }
}
