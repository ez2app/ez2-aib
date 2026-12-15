//! The 「對話討論」 item a 遇事不決 started from a thread hangs on when the page names none
//! (DESIGN-r40-council-autoitem-18992-1215 r4; 9ad07 12-15, afb95 REVIEW r3 + 12-16).
//!
//! - The project: the flow item the thread's `node` names, its project; else the default
//!   「共同對話」 (made the first time). A project is never deleted in the flow file; an item
//!   leaves the tree now only by 重拆, so "still there" is [`FlowDb::in_tree_now`].
//! - The item: the newest `chat_item` mark ([`aib_store::flow::MARK_CHAT_ITEM`]) of that value ("" the default's) whose item is
//!   still in the tree now; else a new one, put aside and marked in the same transaction
//!   ([`FlowDb::add_chat_item`]) so nothing ever takes it as a task.
//! - Its keys carry a generation, the count of marks of that value (afb95 M1): a make cut short
//!   replays the same row; once the item is made the count moves on, so an item gone from the
//!   tree is made again, not replayed.
//! - "Already there" is read from the marks first; a key's `who` is the page's, so two paired
//!   devices opening at the same moment may each make one; from the next opening on both read
//!   the newest mark (afb95 N1).
//! - Hidden from the tree and the project list (9ad07 Q1: r40b draws none): [`FlowDb::chat_hidden`].

use crate::dev_flow::{body_sha, gate, opened, plugin_on, read_failed, Opened, Refused};
use crate::dev_flow_api::{item_json, kept, kept_text, key_of, wrote};
use aib_store::flow::{FlowDb, ItemRow, NewItem};
use aib_store::Store;
use serde_json::json;

/// The default project's name.
pub const DEFAULT_PROJECT: &str = "共同對話";
/// The item's name.
pub const ITEM_NAME: &str = "對話討論";
/// Why it is put aside (the page's 略過 field).
pub const SKIP_WHY: &str = "對話討論:遇事不決用，不是開發任務";

/// The item found or made: its id, its project, whether it was made now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatItem {
    pub item: String,
    pub project: String,
    pub made: bool,
}

/// The project of `node` when it names a flow item not in the default project; none: the
/// default.
fn project_of_node(db: &FlowDb, node: Option<&str>) -> Result<Option<String>, Refused> {
    let Some(n) = node.filter(|n| !n.is_empty()) else {
        return Ok(None);
    };
    let Some(row) = db.item(n).map_err(read_failed)? else {
        return Ok(None);
    };
    let (_, defaults) = db.chat_hidden().map_err(read_failed)?;
    Ok((!defaults.contains(&row.project)).then_some(row.project))
}

/// Find or make the 「對話討論」 item for a thread whose node is `node`, as `who` (the page's
/// key), at `now`. Blocking.
pub fn chat_item_for(
    store: &Store,
    who: &str,
    node: Option<&str>,
    now: &str,
) -> Result<ChatItem, Refused> {
    chat_item_in(plugin_on(), opened(), store, who, node, now)
}

/// [`chat_item_for`] with the plugin's switch and the flow file given (a test gives its own).
fn chat_item_in(
    on: bool,
    opened: Opened,
    store: &Store,
    who: &str,
    node: Option<&str>,
    now: &str,
) -> Result<ChatItem, Refused> {
    let db = gate(on, opened.clone())?;
    let of_node = project_of_node(&db, node)?;
    let value = of_node.clone().unwrap_or_default();
    let marks = db.chat_marks(&value).map_err(read_failed)?;
    let generation = marks.len();
    if let Some(last) = marks.last() {
        if db.in_tree_now(&last.item).map_err(read_failed)? {
            return Ok(ChatItem {
                item: last.item.clone(),
                project: last.project.clone(),
                made: false,
            });
        }
    }
    let project = match (of_node, marks.last()) {
        (Some(p), _) => p,
        // the default project made before (projects are never deleted)
        (None, Some(last)) => last.project.clone(),
        (None, None) => {
            let id = crate::sessions::new_id(crate::dev_flow::PROJECT_ID_PREFIX)
                .map_err(|_| crate::dev_flow::not_finished())?;
            let body = json!({
                "type": crate::dev_flow::CREATE,
                "name": DEFAULT_PROJECT,
                "idem_key": format!("chat:project:default:{generation}"),
            });
            let v =
                crate::dev_flow::create_answer(on, opened, store, who, &body, id, now.to_owned())?;
            v["project"]["id"]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(crate::dev_flow::not_finished)?
        }
    };
    let id = crate::sessions::new_id(crate::dev_flow_api::ITEM_ID_PREFIX)
        .map_err(|_| crate::dev_flow::not_finished())?;
    let it = NewItem {
        id,
        project: project.clone(),
        parent: None,
        name: ITEM_NAME.to_owned(),
        how_to_test: String::new(),
        est_min: None,
    };
    let asked = json!({"chat_of": value, "project": project});
    let key = key_of(
        who,
        format!("chat:item:{project}:{generation}"),
        body_sha(&asked),
        now,
    );
    let done = |row: &ItemRow| {
        kept_text(
            axum::http::StatusCode::OK,
            &json!({ "item": item_json(row) }),
        )
    };
    let w = db
        .add_chat_item(it, &value, SKIP_WHY, key, kept, done)
        .map_err(read_failed)?;
    let made = matches!(w, aib_store::flow::Wrote::New(_));
    let (status, v) = wrote(w, |row| json!({ "item": item_json(&row) }))?;
    let item = v["item"]["id"].as_str().map(str::to_owned);
    match item {
        Some(item) if status.is_success() => Ok(ChatItem {
            item,
            project,
            made,
        }),
        _ => Err(Refused::new(
            status,
            "chat_item",
            "the 對話討論 item was not made",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    const AT: &str = "2026-12-16T09:00:00.000Z";
    const WHO: &str = "human:0011223344556677";
    const OTHER: &str = "human:ffeeddccbbaa9988";

    struct Here {
        db: Arc<FlowDb>,
        store: Store,
        dir: tempfile::TempDir,
    }

    fn here() -> Here {
        let dir = tempfile::tempdir().expect("tempdir");
        let db = crate::dev_flow::open_at(&dir.path().join(aib_store::flow::FLOW_FILE))
            .expect("flow open");
        let store = Store::open(&dir.path().join("aibd.sqlite")).expect("store open");
        Here { db, store, dir }
    }

    fn find(h: &Here, who: &str, node: Option<&str>) -> ChatItem {
        chat_item_in(true, Ok(h.db.clone()), &h.store, who, node, AT).expect("chat item")
    }

    fn project(h: &Here, name: &str, key: &str) -> String {
        let body = json!({"type": crate::dev_flow::CREATE, "name": name, "idem_key": key});
        let id = crate::sessions::new_id(crate::dev_flow::PROJECT_ID_PREFIX).unwrap();
        let v = crate::dev_flow::create_answer(
            true,
            Ok(h.db.clone()),
            &h.store,
            WHO,
            &body,
            id,
            AT.to_owned(),
        )
        .expect("project");
        v["project"]["id"].as_str().unwrap().to_owned()
    }

    /// 重拆: a breakdown of `project` at `version`, so its items before are not in the tree now.
    fn broken_down(h: &Here, project: &str, version: i64) {
        let c = rusqlite::Connection::open(h.dir.path().join(aib_store::flow::FLOW_FILE)).unwrap();
        c.execute(
            "INSERT INTO breakdowns (id, project, version, draft_version, tree_json,
               rows_skipped_json, who, at) VALUES (?1, ?2, ?3, 1, '[]', '[]', 't', ?4)",
            rusqlite::params![format!("bd_{project}_{version}"), project, version, AT],
        )
        .unwrap();
    }

    /// DESIGN-r40-council-autoitem r4: made once, put aside, marked and hidden; a node's own
    /// project gets its own, not the node; gone from the tree (重拆) it is made again once, for
    /// the default and another project alike (afb95 M1); another device reads the marks (N1).
    #[test]
    fn a_threads_chat_item_is_made_once_per_project_and_again_after_a_new_breakdown() {
        let h = here();
        let a = find(&h, WHO, None);
        assert!(a.made, "reason: not_made");
        assert_eq!(
            find(&h, WHO, None),
            ChatItem {
                made: false,
                ..a.clone()
            },
            "reason: made_again"
        );
        let row = h.db.item(&a.item).unwrap().unwrap();
        assert!(row.skip_at.is_some(), "reason: not_put_aside");
        assert_eq!(row.skip_why.as_deref(), Some(SKIP_WHY));
        assert_eq!(row.name, ITEM_NAME);
        assert_eq!(
            h.db.project(&a.project).unwrap().unwrap().name,
            DEFAULT_PROJECT
        );
        // another device: it reads the mark, makes nothing (N1)
        assert_eq!(
            find(&h, OTHER, None).item,
            a.item,
            "reason: other_device_made"
        );
        // a node in another project: that project's own, not the node itself
        let p = project(&h, "別的專案", "p1");
        let n = aib_store::flow::NewItem {
            id: crate::sessions::new_id(crate::dev_flow_api::ITEM_ID_PREFIX).unwrap(),
            project: p.clone(),
            parent: None,
            name: "寫程式".into(),
            how_to_test: "跑".into(),
            est_min: None,
        };
        let node = n.id.clone();
        let k = key_of(WHO, "n1".into(), "s".into(), AT);
        h.db.add_item(n, k, kept, |_| String::new()).unwrap();
        let b = find(&h, WHO, Some(&node));
        assert!(b.made, "reason: not_made");
        assert_ne!(b.item, node, "reason: node_itself");
        assert_eq!(b.project, p, "reason: not_the_nodes_project");
        assert_ne!(b.item, a.item, "reason: one_for_all");
        // a node that is the default's own item: the default's
        assert_eq!(find(&h, WHO, Some(&a.item)).item, a.item);
        // hidden: both items, and the default project only
        let (items, projects) = h.db.chat_hidden().unwrap();
        assert!(
            items.contains(&a.item) && items.contains(&b.item),
            "reason: not_hidden"
        );
        assert!(
            projects.contains(&a.project) && !projects.contains(&p),
            "reason: not_hidden"
        );
        // M1: 重拆, then two openings: made again once, not the old one, the same project
        for (old, node) in [(&a, None), (&b, Some(node.as_str()))] {
            broken_down(&h, &old.project, 1);
            let again = find(&h, WHO, node);
            assert!(again.made, "reason: gone_item_replayed");
            assert_ne!(again.item, old.item, "reason: gone_item_replayed");
            assert_eq!(again.project, old.project);
            assert_eq!(
                find(&h, WHO, node),
                ChatItem {
                    made: false,
                    ..again.clone()
                },
                "reason: made_again"
            );
        }
    }

    /// afb95 N1: two devices opening the first time at once may each make a default project;
    /// the next opening of either reads the newest mark, one item from then on.
    #[test]
    fn two_devices_at_once_end_on_one_item() {
        let h = here();
        // the first device made its project and was cut short before its item
        let cut = project(&h, DEFAULT_PROJECT, "chat:project:default:0");
        let other = find(&h, OTHER, None);
        assert!(other.made);
        assert_ne!(other.project, cut, "reason: another_devices_key_replayed");
        let first = find(&h, WHO, None);
        assert_eq!(first.item, other.item, "reason: not_one_item");
        assert!(!first.made);
    }
}
