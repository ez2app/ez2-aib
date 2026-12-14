//! The person's category folders of the project and AI pickers (DESIGN-分類夾正式版-9ad07-1215
//! r2, two reviews passed: 18992, afb95): folders in folders, which project or persona sits in
//! which folder, their order and pins. One page's (`tab`) whole tree has one `rev`; every
//! write names the rev it read and is refused when the tree moved since.
//!
//! In the message library's own file as tables that are only ever added (an older aibd never
//! reads them; the main database gets no migration, see `messages.rs`). Written only through
//! the message library's writer thread. The time is given by the caller (ADR 0005: no clock
//! read here), so a test moves it.

use crate::{MessageDb, Result, StoreError};
use rusqlite::{params, Connection, Transaction};
use std::collections::{BTreeMap, BTreeSet};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS nav_folders (
    folder_id    TEXT PRIMARY KEY,
    tab          TEXT NOT NULL,
    parent_id    TEXT,
    name         TEXT NOT NULL,
    ord          INTEGER NOT NULL,
    pinned       INTEGER NOT NULL DEFAULT 0,
    deleted_unix INTEGER,
    undo         TEXT NOT NULL DEFAULT '{}',
    updated      TEXT NOT NULL
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS nav_folders_parent ON nav_folders (tab, parent_id, ord);
CREATE TABLE IF NOT EXISTS nav_folder_items (
    tab       TEXT NOT NULL,
    item_key  TEXT NOT NULL,
    folder_id TEXT,
    ord       INTEGER NOT NULL,
    pinned    INTEGER NOT NULL DEFAULT 0,
    updated   TEXT NOT NULL,
    PRIMARY KEY (tab, item_key)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS nav_folder_rev (
    tab TEXT PRIMARY KEY,
    rev INTEGER NOT NULL
) WITHOUT ROWID;
";

/// Add the tables when they are missing (every open; nothing when they are there).
pub(crate) fn add_tables(conn: &Connection) -> Result<()> {
    conn.execute_batch(SCHEMA)?;
    Ok(())
}

/// The two pages that have folders.
pub const TABS: [&str; 2] = ["proj", "ai"];
/// The most folders of one page that are not deleted.
pub const FOLDERS_MAX: usize = 200;
/// The deepest a folder sits: a top folder is 1.
pub const DEPTH_MAX: usize = 4;
/// The most rows of one page naming a project or persona that still exists.
pub const ITEMS_MAX: usize = 5000;
/// How long a deleted folder can be brought back.
pub const KEEP_DELETED_S: i64 = 7 * 24 * 3600;

/// One folder as the page reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavFolder {
    pub folder_id: String,
    pub parent_id: Option<String>,
    pub name: String,
    pub ord: i64,
    pub pinned: bool,
}

/// One project or persona placed by the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavItem {
    pub item_key: String,
    /// `None`: not in a folder (its place among the page's own list).
    pub folder_id: Option<String>,
    pub ord: i64,
    pub pinned: bool,
}

/// A page's whole tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavTree {
    pub tab: String,
    pub rev: i64,
    /// Not deleted; by parent, then order.
    pub folders: Vec<NavFolder>,
    /// By folder, then order.
    pub items: Vec<NavItem>,
}

/// Where a moved or new thing goes among its new siblings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// After the last.
    End,
    /// Before the first.
    First,
    /// Right after this sibling (a folder id, or an item key for items).
    After(String),
}

/// One change of a page's tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NavChange {
    Add {
        folder_id: String,
        parent_id: Option<String>,
        name: String,
        place: Place,
    },
    Rename {
        folder_id: String,
        name: String,
    },
    Move {
        folder_id: String,
        parent_id: Option<String>,
        place: Place,
    },
    Pin {
        folder_id: String,
        pinned: bool,
    },
    Delete {
        folder_id: String,
    },
    Restore {
        folder_id: String,
    },
    Put {
        item_key: String,
        folder_id: Option<String>,
        place: Option<Place>,
        pinned: Option<bool>,
    },
}

/// What a change came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NavWrite {
    /// Written; the page's tree is at `rev` now.
    Done { rev: i64 },
    /// Nothing written: the tree is at `rev`, not the one the change read.
    Stale { rev: i64 },
    /// Nothing written: why, as the word the page shows.
    Refused(&'static str),
}

/// Which item keys name a project or persona that exists (in use or archived: an archived
/// persona can come back, and its place with it). `None`: aibd cannot tell, so every row counts
/// as existing and none is cleared.
pub type Exists = Option<BTreeSet<String>>;

#[derive(Debug, Clone)]
struct FRow {
    id: String,
    parent: Option<String>,
    name: String,
    ord: i64,
    pinned: bool,
    deleted: Option<i64>,
    undo: String,
    dirty: bool,
}

#[derive(Debug, Clone)]
struct IRow {
    key: String,
    folder: Option<String>,
    ord: i64,
    pinned: bool,
    dirty: bool,
    gone: bool,
}

struct Tree {
    f: BTreeMap<String, FRow>,
    i: BTreeMap<String, IRow>,
}

fn tab_ok(tab: &str) -> bool {
    TABS.contains(&tab)
}

fn rev_of(c: &Connection, tab: &str) -> Result<i64> {
    let r: Option<i64> = c
        .query_row(
            "SELECT rev FROM nav_folder_rev WHERE tab = ?1",
            params![tab],
            |r| r.get(0),
        )
        .map(Some)
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            e => Err(e),
        })?;
    Ok(r.unwrap_or(0))
}

fn load(c: &Connection, tab: &str) -> Result<Tree> {
    let mut f = BTreeMap::new();
    let mut st = c.prepare(
        "SELECT folder_id, parent_id, name, ord, pinned, deleted_unix, undo FROM nav_folders
         WHERE tab = ?1",
    )?;
    for r in st.query_map(params![tab], |r| {
        Ok(FRow {
            id: r.get(0)?,
            parent: r.get(1)?,
            name: r.get(2)?,
            ord: r.get(3)?,
            pinned: r.get::<_, i64>(4)? != 0,
            deleted: r.get(5)?,
            undo: r.get(6)?,
            dirty: false,
        })
    })? {
        let r = r?;
        f.insert(r.id.clone(), r);
    }
    let mut i = BTreeMap::new();
    let mut st =
        c.prepare("SELECT item_key, folder_id, ord, pinned FROM nav_folder_items WHERE tab = ?1")?;
    for r in st.query_map(params![tab], |r| {
        Ok(IRow {
            key: r.get(0)?,
            folder: r.get(1)?,
            ord: r.get(2)?,
            pinned: r.get::<_, i64>(3)? != 0,
            dirty: false,
            gone: false,
        })
    })? {
        let r = r?;
        i.insert(r.key.clone(), r);
    }
    Ok(Tree { f, i })
}

impl Tree {
    fn live(&self, id: &str) -> bool {
        self.f.get(id).is_some_and(|r| r.deleted.is_none())
    }

    fn live_count(&self) -> usize {
        self.f.values().filter(|r| r.deleted.is_none()).count()
    }

    /// 1 for a top folder; `None` when the chain is broken or loops (a bad file: refuse).
    fn depth(&self, id: &str) -> Option<usize> {
        let mut d = 0;
        let mut at = Some(id.to_owned());
        while let Some(x) = at {
            d += 1;
            if d > FOLDERS_MAX + 1 {
                return None;
            }
            let r = self.f.get(&x)?;
            at = r.parent.clone();
        }
        Some(d)
    }

    /// The live folders right under `parent`, in order.
    fn kids(&self, parent: Option<&str>) -> Vec<String> {
        let mut v: Vec<&FRow> = self
            .f
            .values()
            .filter(|r| r.deleted.is_none() && r.parent.as_deref() == parent)
            .collect();
        v.sort_by(|a, b| a.ord.cmp(&b.ord).then(a.id.cmp(&b.id)));
        v.into_iter().map(|r| r.id.clone()).collect()
    }

    /// How many levels the folder and its live folders under it take (1 = no folder under it).
    fn height(&self, id: &str) -> usize {
        1 + self
            .kids(Some(id))
            .iter()
            .map(|k| self.height(k))
            .max()
            .unwrap_or(0)
    }

    /// `id` is `of` or under it.
    fn under(&self, id: &str, of: &str) -> bool {
        let mut at = Some(id.to_owned());
        let mut n = 0;
        while let Some(x) = at {
            if x == of {
                return true;
            }
            n += 1;
            if n > FOLDERS_MAX + 1 {
                return true;
            }
            at = self.f.get(&x).and_then(|r| r.parent.clone());
        }
        false
    }

    fn order_folders(
        &mut self,
        parent: Option<&str>,
        mut ids: Vec<String>,
        moved: &str,
        place: &Place,
    ) -> std::result::Result<(), &'static str> {
        ids.retain(|x| x != moved);
        let at = match place {
            Place::End => ids.len(),
            Place::First => 0,
            Place::After(a) => ids
                .iter()
                .position(|x| x == a)
                .map(|p| p + 1)
                .ok_or("folder_place_bad")?,
        };
        ids.insert(at, moved.to_owned());
        for (n, id) in ids.iter().enumerate() {
            if let Some(r) = self.f.get_mut(id) {
                if r.ord != n as i64 || r.parent.as_deref() != parent {
                    r.ord = n as i64;
                    r.parent = parent.map(str::to_owned);
                    r.dirty = true;
                }
            }
        }
        Ok(())
    }

    /// The items in `folder`, in order (not cleared ones).
    fn items_in(&self, folder: Option<&str>) -> Vec<String> {
        let mut v: Vec<&IRow> = self
            .i
            .values()
            .filter(|r| !r.gone && r.folder.as_deref() == folder)
            .collect();
        v.sort_by(|a, b| a.ord.cmp(&b.ord).then(a.key.cmp(&b.key)));
        v.into_iter().map(|r| r.key.clone()).collect()
    }

    fn order_items(
        &mut self,
        folder: Option<&str>,
        mut keys: Vec<String>,
        moved: &str,
        place: &Place,
    ) -> std::result::Result<(), &'static str> {
        keys.retain(|x| x != moved);
        let at = match place {
            Place::End => keys.len(),
            Place::First => 0,
            Place::After(a) => keys
                .iter()
                .position(|x| x == a)
                .map(|p| p + 1)
                .ok_or("folder_place_bad")?,
        };
        keys.insert(at, moved.to_owned());
        for (n, k) in keys.iter().enumerate() {
            if let Some(r) = self.i.get_mut(k) {
                if r.ord != n as i64 || r.folder.as_deref() != folder {
                    r.ord = n as i64;
                    r.folder = folder.map(str::to_owned);
                    r.dirty = true;
                }
            }
        }
        Ok(())
    }

    /// Move every live folder and item now in `from` to the end of `to`; their ids.
    fn empty_into(&mut self, from: &str, to: Option<&str>) -> (Vec<String>, Vec<String>) {
        let fs = self.kids(Some(from));
        for id in &fs {
            let sibs = self.kids(to);
            let _ = self.order_folders(to, sibs, id, &Place::End);
        }
        let is = self.items_in(Some(from));
        for k in &is {
            let sibs = self.items_in(to);
            let _ = self.order_items(to, sibs, k, &Place::End);
        }
        (fs, is)
    }
}

fn apply(
    t: &mut Tree,
    ch: &NavChange,
    now: i64,
    exists: &Exists,
) -> std::result::Result<(), &'static str> {
    match ch {
        NavChange::Add {
            folder_id,
            parent_id,
            name,
            place,
        } => {
            if t.f.contains_key(folder_id) {
                return Err("folder_exists");
            }
            if let Some(p) = parent_id {
                if !t.live(p) {
                    return Err("folder_not_found");
                }
            }
            if t.live_count() >= FOLDERS_MAX {
                return Err("folder_too_many");
            }
            let pd = parent_id
                .as_deref()
                .map(|p| t.depth(p))
                .unwrap_or(Some(0))
                .ok_or("folder_not_found")?;
            if pd + 1 > DEPTH_MAX {
                return Err("folder_too_deep");
            }
            t.f.insert(
                folder_id.clone(),
                FRow {
                    id: folder_id.clone(),
                    parent: parent_id.clone(),
                    name: name.clone(),
                    ord: i64::MAX,
                    pinned: false,
                    deleted: None,
                    undo: "{}".into(),
                    dirty: true,
                },
            );
            let sibs = t.kids(parent_id.as_deref());
            t.order_folders(parent_id.as_deref(), sibs, folder_id, place)
        }
        NavChange::Rename { folder_id, name } => {
            let r =
                t.f.get_mut(folder_id)
                    .filter(|r| r.deleted.is_none())
                    .ok_or("folder_not_found")?;
            r.name = name.clone();
            r.dirty = true;
            Ok(())
        }
        NavChange::Pin { folder_id, pinned } => {
            let r =
                t.f.get_mut(folder_id)
                    .filter(|r| r.deleted.is_none())
                    .ok_or("folder_not_found")?;
            r.pinned = *pinned;
            r.dirty = true;
            Ok(())
        }
        NavChange::Move {
            folder_id,
            parent_id,
            place,
        } => {
            if !t.live(folder_id) {
                return Err("folder_not_found");
            }
            if let Some(p) = parent_id {
                if !t.live(p) {
                    return Err("folder_not_found");
                }
                if t.under(p, folder_id) {
                    return Err("folder_loop");
                }
            }
            let pd = parent_id
                .as_deref()
                .map(|p| t.depth(p))
                .unwrap_or(Some(0))
                .ok_or("folder_not_found")?;
            if pd + t.height(folder_id) > DEPTH_MAX {
                return Err("folder_too_deep");
            }
            let sibs = t.kids(parent_id.as_deref());
            t.order_folders(parent_id.as_deref(), sibs, folder_id, place)
        }
        NavChange::Delete { folder_id } => {
            if !t.live(folder_id) {
                return Err("folder_not_found");
            }
            let parent = t.f[folder_id].parent.clone();
            let (fs, is) = t.empty_into(folder_id, parent.as_deref());
            let r = t.f.get_mut(folder_id).ok_or("folder_not_found")?;
            r.deleted = Some(now);
            r.undo = serde_json::json!({"parent": parent, "folders": fs, "items": is}).to_string();
            r.dirty = true;
            Ok(())
        }
        NavChange::Restore { folder_id } => {
            let r = t.f.get(folder_id).ok_or("folder_not_found")?;
            if r.deleted.is_none() {
                return Err("folder_not_deleted");
            }
            if t.live_count() >= FOLDERS_MAX {
                return Err("folder_too_many");
            }
            let undo: serde_json::Value = serde_json::from_str(&r.undo).unwrap_or_default();
            let was = undo["parent"].as_str().map(str::to_owned);
            // its parent gone too: back at the top (18992 L4, afb95 M3)
            let to = was.clone().filter(|p| t.live(p));
            let d = to
                .as_deref()
                .map(|p| t.depth(p))
                .unwrap_or(Some(0))
                .ok_or("folder_not_found")?
                + 1;
            if d > DEPTH_MAX {
                return Err("folder_too_deep");
            }
            // only what still sits where the delete put it comes back
            let back_f: Vec<String> = undo["folders"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str())
                .filter(|id| t.live(id) && t.f[*id].parent == was)
                .map(str::to_owned)
                .collect();
            if back_f.iter().any(|k| d + t.height(k) > DEPTH_MAX) {
                return Err("folder_too_deep");
            }
            let back_i: Vec<String> = undo["items"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str())
                .filter(|k| t.i.get(*k).is_some_and(|r| !r.gone && r.folder == was))
                .map(str::to_owned)
                .collect();
            {
                let r = t.f.get_mut(folder_id).ok_or("folder_not_found")?;
                r.deleted = None;
                r.undo = "{}".into();
                r.parent = to.clone();
                r.dirty = true;
            }
            let sibs = t.kids(to.as_deref());
            t.order_folders(to.as_deref(), sibs, folder_id, &Place::End)?;
            for k in &back_f {
                let sibs = t.kids(Some(folder_id));
                t.order_folders(Some(folder_id), sibs, k, &Place::End)?;
            }
            for k in &back_i {
                let sibs = t.items_in(Some(folder_id));
                t.order_items(Some(folder_id), sibs, k, &Place::End)?;
            }
            Ok(())
        }
        NavChange::Put {
            item_key,
            folder_id,
            place,
            pinned,
        } => {
            if let Some(f) = folder_id {
                if !t.live(f) {
                    return Err("folder_not_found");
                }
            }
            if !t.i.contains_key(item_key) {
                let counts = |t: &Tree| {
                    t.i.values()
                        .filter(|r| !r.gone && exists.as_ref().is_none_or(|e| e.contains(&r.key)))
                        .count()
                };
                if counts(t) >= ITEMS_MAX {
                    return Err("folder_items_too_many");
                }
                // full of rows naming what no longer exists: those go first (18992 L1, afb95 M1)
                let live_rows = t.i.values().filter(|r| !r.gone).count();
                if live_rows >= ITEMS_MAX {
                    if let Some(e) = exists {
                        for r in t.i.values_mut() {
                            if !e.contains(&r.key) {
                                r.gone = true;
                            }
                        }
                    }
                }
                t.i.insert(
                    item_key.clone(),
                    IRow {
                        key: item_key.clone(),
                        folder: folder_id.clone(),
                        ord: i64::MAX,
                        pinned: false,
                        dirty: true,
                        gone: false,
                    },
                );
                let sibs = t.items_in(folder_id.as_deref());
                t.order_items(
                    folder_id.as_deref(),
                    sibs,
                    item_key,
                    place.as_ref().unwrap_or(&Place::End),
                )?;
            } else {
                let now_in = t.i[item_key].folder.clone();
                if now_in != *folder_id || place.is_some() {
                    let sibs = t.items_in(folder_id.as_deref());
                    t.order_items(
                        folder_id.as_deref(),
                        sibs,
                        item_key,
                        place.as_ref().unwrap_or(&Place::End),
                    )?;
                }
            }
            if let Some(p) = pinned {
                let r = t.i.get_mut(item_key).ok_or("folder_not_found")?;
                r.pinned = *p;
                r.dirty = true;
            }
            Ok(())
        }
    }
}

fn save(tx: &Transaction<'_>, tab: &str, t: &Tree, when: &str) -> Result<()> {
    for r in t.f.values().filter(|r| r.dirty) {
        tx.execute(
            "INSERT INTO nav_folders (folder_id, tab, parent_id, name, ord, pinned, deleted_unix, undo, updated)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT (folder_id) DO UPDATE SET parent_id = ?3, name = ?4, ord = ?5,
               pinned = ?6, deleted_unix = ?7, undo = ?8, updated = ?9",
            params![r.id, tab, r.parent, r.name, r.ord, r.pinned as i64, r.deleted, r.undo, when],
        )?;
    }
    for r in t.i.values() {
        if r.gone {
            tx.execute(
                "DELETE FROM nav_folder_items WHERE tab = ?1 AND item_key = ?2",
                params![tab, r.key],
            )?;
        } else if r.dirty {
            tx.execute(
                "INSERT INTO nav_folder_items (tab, item_key, folder_id, ord, pinned, updated)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT (tab, item_key) DO UPDATE SET folder_id = ?3, ord = ?4, pinned = ?5,
                   updated = ?6",
                params![tab, r.key, r.folder, r.ord, r.pinned as i64, when],
            )?;
        }
    }
    Ok(())
}

impl MessageDb {
    /// A page's tree: the folders not deleted and the placed items.
    pub fn nav_folders(&self, tab: &str) -> Result<NavTree> {
        if !tab_ok(tab) {
            return Err(StoreError::Invalid("tab is proj or ai"));
        }
        let c = self.read()?;
        let rev = rev_of(&c, tab)?;
        let t = load(&c, tab)?;
        let mut folders: Vec<NavFolder> =
            t.f.values()
                .filter(|r| r.deleted.is_none())
                .map(|r| NavFolder {
                    folder_id: r.id.clone(),
                    parent_id: r.parent.clone(),
                    name: r.name.clone(),
                    ord: r.ord,
                    pinned: r.pinned,
                })
                .collect();
        folders.sort_by(|a, b| a.parent_id.cmp(&b.parent_id).then(a.ord.cmp(&b.ord)));
        let mut items: Vec<NavItem> =
            t.i.values()
                .map(|r| NavItem {
                    item_key: r.key.clone(),
                    folder_id: r.folder.clone(),
                    ord: r.ord,
                    pinned: r.pinned,
                })
                .collect();
        items.sort_by(|a, b| a.folder_id.cmp(&b.folder_id).then(a.ord.cmp(&b.ord)));
        Ok(NavTree {
            tab: tab.to_owned(),
            rev,
            folders,
            items,
        })
    }

    /// Make one change to a page's tree read at `if_rev`, at `now_unix` (`when` is the same
    /// time as text, for the rows). A folder deleted longer than [`KEEP_DELETED_S`] ago is
    /// cleared first. Names and keys are checked by the caller (aibd's `nav_folders`).
    pub fn nav_folders_change(
        &self,
        tab: &str,
        if_rev: i64,
        change: NavChange,
        now_unix: i64,
        when: &str,
        exists: Exists,
    ) -> Result<NavWrite> {
        if !tab_ok(tab) {
            return Err(StoreError::Invalid("tab is proj or ai"));
        }
        let tab = tab.to_owned();
        let when = when.to_owned();
        self.write(move |c| {
            let tx = c.transaction()?;
            let rev = rev_of(&tx, &tab)?;
            if rev != if_rev {
                return Ok(NavWrite::Stale { rev });
            }
            tx.execute(
                "DELETE FROM nav_folders WHERE tab = ?1 AND deleted_unix IS NOT NULL
                   AND deleted_unix <= ?2",
                params![tab, now_unix - KEEP_DELETED_S],
            )?;
            let mut t = load(&tx, &tab)?;
            if let Err(why) = apply(&mut t, &change, now_unix, &exists) {
                // the clearing above is not kept either: a refused change writes nothing
                return Ok(NavWrite::Refused(why));
            }
            save(&tx, &tab, &t, &when)?;
            let rev = rev + 1;
            tx.execute(
                "INSERT INTO nav_folder_rev (tab, rev) VALUES (?1, ?2)
                 ON CONFLICT (tab) DO UPDATE SET rev = ?2",
                params![tab, rev],
            )?;
            tx.commit()?;
            Ok(NavWrite::Done { rev })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 24 * 3600;

    fn db() -> (tempfile::TempDir, MessageDb) {
        let d = tempfile::tempdir().expect("tempdir");
        let m = MessageDb::open(&d.path().join("m.db")).expect("open");
        (d, m)
    }

    struct T {
        m: MessageDb,
        tab: &'static str,
        now: i64,
        exists: Exists,
    }

    impl T {
        fn rev(&self) -> i64 {
            self.m.nav_folders(self.tab).unwrap().rev
        }
        fn go(&self, ch: NavChange) -> NavWrite {
            self.m
                .nav_folders_change(self.tab, self.rev(), ch, self.now, "t", self.exists.clone())
                .unwrap()
        }
        fn add(&self, id: &str, parent: Option<&str>) -> NavWrite {
            self.go(NavChange::Add {
                folder_id: id.into(),
                parent_id: parent.map(Into::into),
                name: format!("n {id}"),
                place: Place::End,
            })
        }
        fn put(&self, key: &str, folder: Option<&str>) -> NavWrite {
            self.go(NavChange::Put {
                item_key: key.into(),
                folder_id: folder.map(Into::into),
                place: None,
                pinned: None,
            })
        }
        fn tree(&self) -> NavTree {
            self.m.nav_folders(self.tab).unwrap()
        }
        fn parent(&self, id: &str) -> Option<Option<String>> {
            self.tree()
                .folders
                .into_iter()
                .find(|f| f.folder_id == id)
                .map(|f| f.parent_id)
        }
        fn item_in(&self, key: &str) -> Option<Option<String>> {
            self.tree()
                .items
                .into_iter()
                .find(|i| i.item_key == key)
                .map(|i| i.folder_id)
        }
    }

    fn t() -> (tempfile::TempDir, T) {
        let (d, m) = db();
        (
            d,
            T {
                m,
                tab: "ai",
                now: 1_000 * DAY,
                exists: None,
            },
        )
    }

    fn done(w: NavWrite) -> bool {
        matches!(w, NavWrite::Done { .. })
    }

    /// Design 1: each change is written, the rev goes up one per write, and the tree reads back.
    #[test]
    fn each_change_is_written_and_the_rev_goes_up_by_one() {
        let (_d, t) = t();
        assert_eq!(t.rev(), 0);
        assert!(done(t.add("nf_a", None)));
        assert!(done(t.add("nf_b", Some("nf_a"))));
        assert_eq!(t.rev(), 2);
        assert!(done(t.go(NavChange::Rename {
            folder_id: "nf_a".into(),
            name: "x".into()
        })));
        assert!(done(t.go(NavChange::Pin {
            folder_id: "nf_a".into(),
            pinned: true
        })));
        assert!(done(t.put("prs_1", Some("nf_b"))));
        assert_eq!(t.rev(), 5);
        let tr = t.tree();
        let a = tr.folders.iter().find(|f| f.folder_id == "nf_a").unwrap();
        assert_eq!((a.name.as_str(), a.pinned), ("x", true));
        assert_eq!(t.parent("nf_b"), Some(Some("nf_a".into())));
        assert_eq!(t.item_in("prs_1"), Some(Some("nf_b".into())));
        // the other page is its own tree
        assert_eq!(t.m.nav_folders("proj").unwrap().rev, 0);
    }

    /// Design 2: a change read at an old rev writes nothing.
    #[test]
    fn a_change_read_at_an_old_rev_writes_nothing() {
        let (_d, t) = t();
        assert!(done(t.add("nf_a", None)));
        let w =
            t.m.nav_folders_change(
                "ai",
                0,
                NavChange::Rename {
                    folder_id: "nf_a".into(),
                    name: "y".into(),
                },
                t.now,
                "t",
                None,
            )
            .unwrap();
        assert_eq!(w, NavWrite::Stale { rev: 1 }, "reason: stale_rev_written");
        assert_eq!(t.tree().folders[0].name, "n nf_a");
        assert_eq!(t.rev(), 1);
    }

    /// Design 4 (depth): the fourth level is taken, the fifth refused; a move counts the folders
    /// under the moved one.
    #[test]
    fn the_fourth_level_is_taken_and_the_fifth_refused() {
        let (_d, t) = t();
        assert!(done(t.add("nf_1", None)));
        assert!(done(t.add("nf_2", Some("nf_1"))));
        assert!(done(t.add("nf_3", Some("nf_2"))));
        assert!(done(t.add("nf_4", Some("nf_3"))), "reason: fourth_refused");
        assert_eq!(
            t.add("nf_5", Some("nf_4")),
            NavWrite::Refused("folder_too_deep"),
            "reason: fifth_taken"
        );
        assert!(done(t.add("nf_x", None)));
        assert!(done(t.add("nf_y", Some("nf_x"))));
        // nf_x (2 levels) under nf_3 (level 3) would reach 5
        assert_eq!(
            t.go(NavChange::Move {
                folder_id: "nf_x".into(),
                parent_id: Some("nf_3".into()),
                place: Place::End
            }),
            NavWrite::Refused("folder_too_deep"),
            "reason: moved_too_deep"
        );
        assert!(done(t.go(NavChange::Move {
            folder_id: "nf_x".into(),
            parent_id: Some("nf_2".into()),
            place: Place::End
        })));
    }

    /// Design 4 (count): the 200th folder is taken, the 201st refused.
    #[test]
    fn the_200th_folder_is_taken_and_the_201st_refused() {
        let (_d, t) = t();
        for n in 0..200 {
            assert!(
                done(t.add(&format!("nf_{n}"), None)),
                "reason: refused_below_max {n}"
            );
        }
        assert_eq!(
            t.add("nf_over", None),
            NavWrite::Refused("folder_too_many"),
            "reason: over_max_taken"
        );
    }

    /// Design 4 (loop): a folder is not moved under itself.
    #[test]
    fn a_folder_is_not_moved_under_itself() {
        let (_d, t) = t();
        assert!(done(t.add("nf_a", None)));
        assert!(done(t.add("nf_b", Some("nf_a"))));
        for to in ["nf_a", "nf_b"] {
            assert_eq!(
                t.go(NavChange::Move {
                    folder_id: "nf_a".into(),
                    parent_id: Some(to.into()),
                    place: Place::End
                }),
                NavWrite::Refused("folder_loop"),
                "reason: loop_taken {to}"
            );
        }
    }

    /// Design 4 (items): with every row naming what exists, the 5000th is taken and the 5001st
    /// refused; full of rows naming what is gone, those are cleared first; an archived persona
    /// counts as existing and keeps its row (18992 L1, afb95 M1).
    #[test]
    fn the_item_limit_counts_what_exists_and_clears_only_what_is_gone() {
        let (_d, mut t) = t();
        let mut all: BTreeSet<String> = (0..5000).map(|n| format!("prs_{n}")).collect();
        all.insert("prs_new".into());
        t.exists = Some(all.clone());
        // fill straight in, one write: 5000 rows by the API would be a slow test
        t.m.write(|c| {
            let tx = c.transaction()?;
            for n in 0..5000 {
                tx.execute(
                    "INSERT INTO nav_folder_items (tab, item_key, folder_id, ord, pinned, updated)
                     VALUES ('ai', ?1, NULL, ?2, 0, 't')",
                    params![format!("prs_{n}"), n as i64],
                )?;
            }
            tx.commit()?;
            Ok(())
        })
        .unwrap();
        assert_eq!(
            t.put("prs_new", None),
            NavWrite::Refused("folder_items_too_many"),
            "reason: over_max_taken"
        );
        // one existing row placed again is a move, not a new row
        assert!(done(t.put("prs_7", None)), "reason: move_refused_when_full");
        // prs_0 is gone; prs_1 is archived (still exists)
        all.remove("prs_0");
        t.exists = Some(all);
        assert!(done(t.put("prs_new", None)), "reason: gone_row_not_cleared");
        assert_eq!(t.item_in("prs_0"), None, "reason: gone_row_kept");
        assert!(t.item_in("prs_1").is_some(), "reason: archived_row_cleared");
        assert_eq!(
            t.tree().items.len(),
            5000,
            "reason: more_than_gone_cleared"
        );
    }

    /// Design 4: with aibd unable to tell what exists, no row is cleared.
    #[test]
    fn nothing_is_cleared_when_aibd_cannot_tell_what_exists() {
        let (_d, t) = t();
        t.m.write(|c| {
            let tx = c.transaction()?;
            for n in 0..5000 {
                tx.execute(
                    "INSERT INTO nav_folder_items (tab, item_key, folder_id, ord, pinned, updated)
                     VALUES ('ai', ?1, NULL, ?2, 0, 't')",
                    params![format!("prs_{n}"), n as i64],
                )?;
            }
            tx.commit()?;
            Ok(())
        })
        .unwrap();
        assert_eq!(
            t.put("prs_new", None),
            NavWrite::Refused("folder_items_too_many")
        );
        assert_eq!(t.tree().items.len(), 5000);
    }

    /// Design 5: a delete moves what was in the folder up one level; a restore takes back what
    /// still sits there; a restore whose parent is gone goes to the top.
    #[test]
    fn a_delete_moves_its_contents_up_and_a_restore_takes_them_back() {
        let (_d, t) = t();
        assert!(done(t.add("nf_a", None)));
        assert!(done(t.add("nf_b", Some("nf_a"))));
        assert!(done(t.add("nf_c", Some("nf_b"))));
        assert!(done(t.put("prs_1", Some("nf_b"))));
        assert!(done(t.put("prs_2", Some("nf_b"))));
        assert!(done(t.go(NavChange::Delete {
            folder_id: "nf_b".into()
        })));
        assert_eq!(t.parent("nf_b"), None, "reason: deleted_still_listed");
        assert_eq!(
            t.parent("nf_c"),
            Some(Some("nf_a".into())),
            "reason: kid_not_moved_up"
        );
        assert_eq!(
            t.item_in("prs_1"),
            Some(Some("nf_a".into())),
            "reason: item_not_moved_up"
        );
        // the person put prs_2 elsewhere since: it stays there
        assert!(done(t.put("prs_2", None)));
        assert!(done(t.go(NavChange::Restore {
            folder_id: "nf_b".into()
        })));
        assert_eq!(t.parent("nf_b"), Some(Some("nf_a".into())));
        assert_eq!(
            t.parent("nf_c"),
            Some(Some("nf_b".into())),
            "reason: kid_not_back"
        );
        assert_eq!(
            t.item_in("prs_1"),
            Some(Some("nf_b".into())),
            "reason: item_not_back"
        );
        assert_eq!(
            t.item_in("prs_2"),
            Some(None),
            "reason: moved_item_pulled_back"
        );
        // parent gone: the top
        assert!(done(t.go(NavChange::Delete {
            folder_id: "nf_c".into()
        })));
        assert!(done(t.go(NavChange::Delete {
            folder_id: "nf_b".into()
        })));
        assert!(done(t.go(NavChange::Restore {
            folder_id: "nf_c".into()
        })));
        assert_eq!(t.parent("nf_c"), Some(None), "reason: not_at_top");
    }

    /// Design 5 (afb95 M3): a restore checks the depth again.
    #[test]
    fn a_restore_checks_the_depth_again() {
        let (_d, t) = t();
        assert!(done(t.add("nf_1", None)));
        assert!(done(t.add("nf_2", Some("nf_1"))));
        assert!(done(t.add("nf_3", Some("nf_2"))));
        assert!(done(t.add("nf_4", Some("nf_3"))));
        // delete level 3: nf_4 comes up to level 3
        assert!(done(t.go(NavChange::Delete {
            folder_id: "nf_3".into()
        })));
        assert!(done(t.add("nf_5", Some("nf_4"))));
        // nf_3 back at level 3 would take nf_4 (with nf_5 under it) to level 4 and 5
        assert_eq!(
            t.go(NavChange::Restore {
                folder_id: "nf_3".into()
            }),
            NavWrite::Refused("folder_too_deep"),
            "reason: restore_not_checked"
        );
    }

    /// Design 5: kept six days, cleared at eight (the time is the caller's, ADR 0005).
    #[test]
    fn a_deleted_folder_is_kept_six_days_and_cleared_at_eight() {
        let (_d, mut t) = t();
        assert!(done(t.add("nf_a", None)));
        assert!(done(t.add("nf_b", None)));
        assert!(done(t.go(NavChange::Delete {
            folder_id: "nf_a".into()
        })));
        assert!(done(t.go(NavChange::Delete {
            folder_id: "nf_b".into()
        })));
        t.now += 6 * DAY;
        assert!(
            done(t.go(NavChange::Restore {
                folder_id: "nf_a".into()
            })),
            "reason: cleared_too_soon"
        );
        t.now += 2 * DAY;
        assert_eq!(
            t.go(NavChange::Restore {
                folder_id: "nf_b".into()
            }),
            NavWrite::Refused("folder_not_found"),
            "reason: kept_too_long"
        );
    }

    /// Design 4: a folder of the other page is not found here.
    #[test]
    fn a_folder_of_the_other_page_is_not_found_here() {
        let (_d, t) = t();
        assert!(done(t.add("nf_a", None)));
        let w =
            t.m.nav_folders_change(
                "proj",
                0,
                NavChange::Put {
                    item_key: "p1".into(),
                    folder_id: Some("nf_a".into()),
                    place: None,
                    pinned: None,
                },
                t.now,
                "t",
                None,
            )
            .unwrap();
        assert_eq!(
            w,
            NavWrite::Refused("folder_not_found"),
            "reason: other_tab_taken"
        );
    }

    /// Order: after names a sibling; first and end; an unknown sibling is refused.
    #[test]
    fn a_place_puts_it_among_its_siblings() {
        let (_d, t) = t();
        for id in ["nf_a", "nf_b", "nf_c"] {
            assert!(done(t.add(id, None)));
        }
        assert!(done(t.go(NavChange::Move {
            folder_id: "nf_c".into(),
            parent_id: None,
            place: Place::First
        })));
        assert!(done(t.go(NavChange::Move {
            folder_id: "nf_a".into(),
            parent_id: None,
            place: Place::After("nf_b".into())
        })));
        let ids: Vec<String> = t.tree().folders.into_iter().map(|f| f.folder_id).collect();
        assert_eq!(ids, ["nf_c", "nf_b", "nf_a"]);
        assert_eq!(
            t.go(NavChange::Move {
                folder_id: "nf_a".into(),
                parent_id: None,
                place: Place::After("nf_zz".into())
            }),
            NavWrite::Refused("folder_place_bad")
        );
    }

    /// 18992 L2: the tables are made on a new file and on a file already at the schema version,
    /// and an open of a file that has them keeps their rows.
    #[test]
    fn the_tables_are_made_on_a_new_and_on_an_old_file() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("m.db");
        {
            let m = MessageDb::open(&p).unwrap();
            let t = T {
                m,
                tab: "proj",
                now: DAY,
                exists: None,
            };
            assert!(done(t.add("nf_a", None)));
        }
        // an older file: at the schema version, without these tables
        {
            let c = Connection::open(&p).unwrap();
            c.execute_batch(
                "DROP TABLE nav_folders; DROP TABLE nav_folder_items; DROP TABLE nav_folder_rev;",
            )
            .unwrap();
        }
        let m = MessageDb::open(&p).unwrap();
        assert_eq!(
            m.nav_folders("proj").unwrap().rev,
            0,
            "reason: tables_not_made_on_old_file"
        );
        let t = T {
            m,
            tab: "proj",
            now: DAY,
            exists: None,
        };
        assert!(done(t.add("nf_b", None)));
        drop(t);
        let m = MessageDb::open(&p).unwrap();
        assert_eq!(
            m.nav_folders("proj").unwrap().folders.len(),
            1,
            "reason: rows_lost_on_open"
        );
    }
}
