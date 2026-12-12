//! FLOW 3.3.6 兩種樹的層級 (做法 r2, r3): what an item is in its project's tree, the one place
//! that says it. A tree by hand has three layers (小項目, 任務, 子任務); a broken-down one has
//! four (總綱, 大項目, 小項目, 任務). Every count of tasks and every choice of the next one reads
//! [`Layers`], never an item's level. Two reads go by the level alone, as they are of a
//! breakdown's own items, whose levels are its layers: `majors_left` (one major item stays) and
//! the view of a breakdown's tasks and what they need (`dev_flow_split::view_json`).

use super::*;

/// What an item is in its tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    Outline,
    Major,
    Minor,
    Task,
    Subtask,
}

impl Layer {
    /// The layer at `level`; none: no layer of such a tree, and nothing is guessed.
    pub fn of(level: i64, broken_down: bool) -> Option<Layer> {
        match (broken_down, level) {
            (true, LEVEL_OUTLINE) => Some(Layer::Outline),
            (true, LEVEL_MAJOR) => Some(Layer::Major),
            (true, LEVEL_MINOR) => Some(Layer::Minor),
            (true, LEVEL_TASK) => Some(Layer::Task),
            (false, 1) => Some(Layer::Minor),
            (false, 2) => Some(Layer::Task),
            (false, 3) => Some(Layer::Subtask),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Layer::Outline => "outline",
            Layer::Major => "major",
            Layer::Minor => "minor",
            Layer::Task => "task",
            Layer::Subtask => "subtask",
        }
    }
}

/// The projects broken down, read with the items they are asked of.
pub type Broken = BTreeSet<String>;

pub(super) fn broken_in(c: &Connection) -> rusqlite::Result<Broken> {
    let mut st = c.prepare("SELECT DISTINCT project FROM breakdowns")?;
    let rows = st.query_map([], |r| r.get(0))?;
    rows.collect()
}

/// `items` (a project's tree, or every item of the file) read as layers.
pub struct Layers<'a> {
    items: &'a [ItemRow],
    broken: &'a Broken,
    by_id: BTreeMap<&'a str, &'a ItemRow>,
    /// The items something sits under.
    over: BTreeSet<&'a str>,
}

impl<'a> Layers<'a> {
    pub fn of(items: &'a [ItemRow], broken: &'a Broken) -> Layers<'a> {
        Layers {
            items,
            broken,
            by_id: items.iter().map(|i| (i.id.as_str(), i)).collect(),
            over: items.iter().filter_map(|i| i.parent.as_deref()).collect(),
        }
    }

    pub fn layer(&self, i: &ItemRow) -> Option<Layer> {
        Layer::of(i.level, self.broken.contains(&i.project))
    }

    /// A task: nothing sits under it and, in a broken-down tree, it is at the task layer (a main
    /// or small item still empty there is none). By hand a small item with nothing under it is
    /// worked itself, so it is one.
    pub fn is_task(&self, i: &ItemRow) -> bool {
        let broken = self.broken.contains(&i.project);
        let at = !broken || self.layer(i) == Some(Layer::Task);
        at && !self.over.contains(i.id.as_str())
    }

    /// The tasks, in the order of the items.
    pub fn tasks(&self) -> impl Iterator<Item = &'a ItemRow> + '_ {
        self.items.iter().filter(|i| self.is_task(i))
    }

    /// `i` and every item above it, nearest first.
    pub fn up(&self, i: &'a ItemRow) -> Vec<&'a ItemRow> {
        let mut out = vec![i];
        let mut at = i.parent.as_deref();
        while let Some(p) = at.and_then(|p| self.by_id.get(p)) {
            if out.len() > self.items.len() {
                break;
            }
            out.push(p);
            at = p.parent.as_deref();
        }
        out
    }

    /// Put aside, itself or an item above it: skipped, or 先不做 on the page (`aside`, as
    /// [`FlowDb::aside_now`] reads it).
    pub fn out(&self, i: &'a ItemRow, aside: &BTreeSet<String>) -> bool {
        let up = self.up(i);
        up.iter()
            .any(|x| x.skip_at.is_some() || aside.contains(&x.id))
    }

    /// A small item of a broken-down tree: what a team plan names its seats for, and whose 怎麼試
    /// the person confirms. By hand there is neither.
    pub fn is_split_minor(&self, i: &ItemRow) -> bool {
        self.broken.contains(&i.project) && self.layer(i) == Some(Layer::Minor)
    }

    /// The tasks a 「完成幾個/共幾個」 counts: not put aside.
    pub fn counted(&self, aside: &BTreeSet<String>) -> Vec<&'a ItemRow> {
        self.tasks().filter(|i| !self.out(i, aside)).collect()
    }

    /// The main item `i` is worked under: the major item of a broken-down tree (the item itself
    /// above one), else the item at the top.
    pub fn main(&self, i: &'a ItemRow) -> &'a ItemRow {
        let up = self.up(i);
        let major = up.iter().find(|x| self.layer(x) == Some(Layer::Major));
        let broken = self.broken.contains(&i.project);
        let top = if broken { Some(&i) } else { up.last() };
        major.or(top).copied().unwrap_or(i)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, parent: Option<&str>, level: i64) -> ItemRow {
        ItemRow {
            id: id.into(),
            project: "p1".into(),
            parent: parent.map(Into::into),
            level,
            ord: 1,
            name: id.into(),
            how_to_test: String::new(),
            est_min: None,
            skip_at: None,
            skip_why: None,
            ruleset: None,
            extra_rules: None,
            rev: 1,
            tests: Vec::new(),
        }
    }

    fn ids(list: &[&ItemRow]) -> Vec<String> {
        list.iter().map(|i| i.id.clone()).collect()
    }

    // DLY1 (3.3.6) a level names a layer by the kind of tree, and none where there is none
    #[test]
    fn a_level_is_a_layer_of_its_own_kind_of_tree() {
        let hand: Vec<_> = (0..=4).map(|l| Layer::of(l, false)).collect();
        let want = [
            None,
            Some(Layer::Minor),
            Some(Layer::Task),
            Some(Layer::Subtask),
            None,
        ];
        assert_eq!(hand, want, "reason: by_hand_layers");
        let broken: Vec<_> = (0..=5).map(|l| Layer::of(l, true)).collect();
        let want = [
            None,
            Some(Layer::Outline),
            Some(Layer::Major),
            Some(Layer::Minor),
            Some(Layer::Task),
            None,
        ];
        assert_eq!(broken, want, "reason: broken_down_layers");
    }

    // DLY2 (3.3.6) what is a task: nothing under it, and the task layer where there is one; the
    // counted ones leave out what is put aside, itself or above it
    #[test]
    fn a_task_has_nothing_under_it_and_is_at_the_task_layer_of_a_broken_down_tree() {
        let mut hand = vec![
            item("s1", None, 1),
            item("s2", None, 1),
            item("t1", Some("s1"), 2),
            item("t2", Some("s1"), 2),
            item("u1", Some("t1"), 3),
        ];
        let none = Broken::new();
        let l = Layers::of(&hand, &none);
        let got: Vec<&ItemRow> = l.tasks().collect();
        assert_eq!(ids(&got), ["s2", "t2", "u1"], "reason: by_hand_tasks");
        let aside = BTreeSet::from(["t1".to_owned()]);
        assert_eq!(ids(&l.counted(&aside)), ["s2", "t2"], "reason: aside_above");
        hand[0].skip_at = Some("t".into());
        let l = Layers::of(&hand, &none);
        let nothing = BTreeSet::new();
        assert_eq!(ids(&l.counted(&nothing)), ["s2"], "reason: skipped_above");
        let broken = vec![
            item("o", None, 1),
            item("m1", Some("o"), 2),
            item("m2", Some("o"), 2),
            item("s3", Some("m1"), 3),
            item("s4", Some("m1"), 3),
            item("t3", Some("s3"), 4),
        ];
        let p1 = Broken::from(["p1".to_owned()]);
        let l = Layers::of(&broken, &p1);
        let got: Vec<&ItemRow> = l.tasks().collect();
        assert_eq!(ids(&got), ["t3"], "reason: an_empty_item_is_a_task");
        let minors = broken.iter().filter(|i| l.is_split_minor(i));
        let minors: Vec<&ItemRow> = minors.collect();
        assert_eq!(ids(&minors), ["s3", "s4"], "reason: not_its_small_items");
        let l = Layers::of(&hand, &none);
        let any = hand.iter().any(|i| l.is_split_minor(i));
        assert!(!any, "reason: one_by_hand_named");
    }

    // DLY3 (3.3.6 r3) the main item: the major one of a broken-down tree, the top one by hand
    #[test]
    fn the_main_item_is_the_major_one_of_a_broken_down_tree() {
        let items = vec![
            item("a", None, 1),
            item("b", Some("a"), 2),
            item("c", Some("b"), 3),
            item("d", Some("c"), 4),
        ];
        let p1 = Broken::from(["p1".to_owned()]);
        let l = Layers::of(&items, &p1);
        assert_eq!(l.main(&items[3]).id, "b", "reason: not_the_major_item");
        assert_eq!(l.main(&items[0]).id, "a", "reason: above_a_major_item");
        let none = Broken::new();
        let l = Layers::of(&items[..3], &none);
        assert_eq!(l.main(&items[2]).id, "a", "reason: by_hand_not_the_top");
    }
}
