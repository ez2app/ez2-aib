//! A merge whose aibd was ended midway (killed, a crash, the machine off). Its batch stayed
//! `run`: no undo takes a `run` batch, so what the run had done could not be put back.
//!
//! - When aibd starts (one aibd runs on a machine, and this is done under its lock) a batch
//!   still `run` is the last run's. With no step, or every step
//!   put back, nothing is left of it: `failed`. Else it gets one last
//!   step, [`OP`], that says it stopped midway, and is handed to the owner as `partial_undo`,
//!   which `merge_undo` takes. Nothing is put back by itself, and no file is touched here.
//! - A `pending` step may or may not have been made. A copy of notes writes its manifest once
//!   its folder name is taken and before the rename, and its hidden folder has a name the step
//!   says ([`staging`]), so an undo can tell each case ([`take_back_pending`]).

use crate::merge_notes::{self, Copied, TookBack};
use aib_store::registry_archive::MergeStep;
use aib_store::MessageDb;
use serde_json::{json, Value};
use std::path::Path;

/// The step that says a batch stopped midway: it changes nothing itself. `pending` until an
/// undo of the batch has gone through its steps.
pub const OP: &str = "stopped_midway";

/// Hand a batch found `run` at start to the owner. `true` = the store took it.
pub fn hand_back(db: &MessageDb, batch_id: &str) -> bool {
    let Ok(steps) = db.merge_steps(batch_id) else {
        return false;
    };
    if steps.iter().all(|s| s.op != OP && s.state == "undone") {
        return matches!(db.merge_batch_state(batch_id, "failed"), Ok(true));
    }
    // aibd may have been ended between this step and the state below: one mark is enough
    if !steps.iter().any(|s| s.op == OP) {
        let mark = MergeStep {
            batch_id: batch_id.to_string(),
            seq: i64::try_from(steps.len()).unwrap_or(i64::MAX),
            op: OP.to_string(),
            target: "aibd".to_string(),
            before_json: "{}".to_string(),
            planned_after_json: "{}".to_string(),
            state: "pending".to_string(),
        };
        if db.merge_step_pending(mark).is_err() {
            return false;
        }
    }
    matches!(db.merge_batch_state(batch_id, "partial_undo"), Ok(true))
}

/// How many steps of a batch that stopped midway may still have to go back; `None` = it did
/// not stop midway, or an undo went through it since.
pub fn left(steps: &[MergeStep]) -> Option<usize> {
    steps.iter().find(|s| s.op == OP && s.state == "pending")?;
    Some(
        steps
            .iter()
            .filter(|s| s.op != OP && s.state != "undone")
            .count(),
    )
}

/// The hidden folder a step's copy is made in, inside the kept brain.
pub fn staging(batch_id: &str, seq: i64) -> String {
    format!(".merge-staging-{batch_id}-{seq}")
}

/// A `notes_copy` step's planned `after`: all an undo needs of a copy cut midway.
pub fn plan(keep: &str, keep_route: &str, route: &str, batch_id: &str, seq: i64) -> Value {
    json!({
        "copied": true,
        "into": keep,
        "route": keep_route,
        "tag": route,
        "staging": staging(batch_id, seq),
    })
}

/// Make the copy a step planned (`after`, [`plan`]): the notes in its hidden folder, then the
/// manifest, then the rename. Ended at any of them, [`take_back_pending`] can tell. `seen` is
/// called between the last two (for the tests).
pub fn copy(
    src: &Path,
    keep_dir: &Path,
    library: &Path,
    after: &Value,
    manifest: &Path,
    seen: impl FnOnce(),
) -> Result<Copied, &'static str> {
    let word = |k: &str| after[k].as_str().ok_or("notes_copy_failed");
    let (route, tag, hidden) = (word("route")?, word("tag")?, word("staging")?);
    merge_notes::copy_as(src, keep_dir, tag, library, hidden, |c| {
        merge_notes::write_manifest(manifest, route, c)?;
        seen();
        Ok(())
    })
    .inspect_err(|_| {
        let _ = std::fs::remove_file(manifest);
    })
}

/// Whether the kept brain has a copy from `tag` that no manifest lists. Its folder name is taken
/// just before the manifest is written, so an empty one is that and is removed.
fn unlisted_copy(keep: &Path, tag: &str, manifests: &Path) -> bool {
    let listed: Vec<String> = std::fs::read_dir(manifests)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| merge_notes::read_manifest(&e.path()))
        .map(|(_, c)| c.folder)
        .collect();
    let base = merge_notes::copy_name(tag);
    let mut found = false;
    for e in std::fs::read_dir(keep).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let ours = name.strip_prefix(&base).is_some_and(|n| {
            n.is_empty()
                || n.strip_prefix('-')
                    .is_some_and(|n| n.parse::<u32>().is_ok())
        });
        if ours && !listed.contains(&name) && std::fs::remove_dir(e.path()).is_err() {
            found = true;
        }
    }
    found
}

/// What an undo found of a `notes_copy` step left `pending`.
#[derive(Debug, PartialEq, Eq)]
pub enum Pending {
    /// Taken back (nothing at all, when the copy was not in place yet).
    Took(TookBack),
    /// The library, the kept brain or the manifest could not be read: try again.
    Unread,
    /// A copy may be there and nothing says which: a step of an aibd that wrote its manifest
    /// last, or the machine went off and the disk has the rename but not the manifest.
    Unknown,
}

/// Take back a copy whose step is `pending`: `keep_dir` finds the kept brain by route key.
pub fn take_back_pending(
    after: &Value,
    manifest: &Path,
    undo_dir: &Path,
    keep_dir: impl Fn(&str) -> Option<std::path::PathBuf>,
) -> Pending {
    let (Some(route), Some(hidden)) = (after["route"].as_str(), after["staging"].as_str()) else {
        return Pending::Unknown; // an older aibd's step
    };
    let Some(keep) = keep_dir(route) else {
        return Pending::Unread;
    };
    let whole = match std::fs::read(manifest) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return Pending::Unread,
        // half a manifest: the rename comes only after the whole of it is on the disk
        Ok(_) => merge_notes::read_manifest(manifest),
    };
    let took = match whole {
        Some((_, c)) => merge_notes::take_back(&keep, &c, undo_dir),
        None => {
            let hidden_there = std::fs::symlink_metadata(keep.join(hidden)).is_ok();
            let tag = after["tag"].as_str().unwrap_or_default();
            let left = manifest
                .parent()
                .is_some_and(|m| unlisted_copy(&keep, tag, m));
            // the hidden folder is there: it was not renamed, so that copy is not this step's
            if left && !hidden_there {
                return Pending::Unknown;
            }
            TookBack::default()
        }
    };
    if merge_notes::remove_staging(&keep, hidden) {
        Pending::Took(took)
    } else {
        Pending::Unread
    }
}

/// The entry an undo lists for [`Pending::Unknown`].
pub fn unknown_entry(target: &str) -> Value {
    json!({
        "target": target,
        "kind": "notes_maybe_left",
        "why": "這一步做到一半就停了，留下的大腦裡可能有一個 merged-from- 開頭的資料夾，請自己看一下",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use aib_store::registry_archive::MergeBatch;

    fn db() -> (tempfile::TempDir, MessageDb) {
        let d = tempfile::tempdir().unwrap();
        let m = MessageDb::open(&d.path().join("m.db")).unwrap();
        m.merge_batch_begin(MergeBatch {
            batch_id: "mb_1".into(),
            kind: "brain".into(),
            by_key: "page:test".into(),
            at: 1,
            state: "run".into(),
            plan_json: "{}".into(),
            plan_sha: "0".repeat(64),
            keep_until: None,
        })
        .unwrap();
        (d, m)
    }

    fn step(m: &MessageDb, seq: i64, op: &str) {
        m.merge_step_pending(MergeStep {
            batch_id: "mb_1".into(),
            seq,
            op: op.into(),
            target: "b_two".into(),
            before_json: "{}".into(),
            planned_after_json: "{}".into(),
            state: "pending".into(),
        })
        .unwrap();
    }

    #[test]
    fn a_cut_batch_gets_one_mark_even_when_the_start_itself_was_cut() {
        let (_d, m) = db();
        step(&m, 0, "archive");
        // the start before this one wrote the mark and was ended
        step(&m, 1, OP);
        assert!(hand_back(&m, "mb_1"));
        let steps = m.merge_steps("mb_1").unwrap();
        assert_eq!(steps.len(), 2, "reason: marked_twice");
        assert_eq!(left(&steps), Some(1), "reason: mark_counted");
        // an undo that went through it: no longer said to have stopped midway
        assert!(m.merge_batch_state("mb_1", "undoing").unwrap());
        assert!(m.merge_step_state("mb_1", 1, "undone").unwrap());
        assert_eq!(left(&m.merge_steps("mb_1").unwrap()), None);
    }

    #[test]
    fn a_copy_cut_between_its_manifest_and_its_rename_is_taken_back() {
        let t = tempfile::tempdir().unwrap();
        let (src, keep) = (t.path().join("two"), t.path().join("one"));
        let (mpath, undo) = (t.path().join("m").join("0.json"), t.path().join("undo"));
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&keep).unwrap();
        std::fs::write(src.join("a.md"), "a").unwrap();
        let after = plan("b_one", "rk", "rk-two", "mb_1", 0);
        let hidden = keep.join(staging("mb_1", 0));
        let names = |d: &Path| std::fs::read_dir(d).map_or(0, Iterator::count);
        // a real copy, looked at and undone at the very moment before its rename
        let r = copy(&src, &keep, t.path(), &after, &mpath, || {
            assert!(
                merge_notes::read_manifest(&mpath).is_some(),
                "reason: no_manifest_before_the_rename"
            );
            assert!(
                hidden.join("a.md").is_file(),
                "reason: hidden_folder_not_as_planned"
            );
            assert_eq!(
                names(&keep.join("merged-from-rk-two")),
                0,
                "reason: renamed_first"
            );
            assert_eq!(
                take_back_pending(&after, &mpath, &undo, |_| Some(keep.clone())),
                Pending::Took(TookBack {
                    gone: 1,
                    ..TookBack::default()
                })
            );
            assert_eq!(names(&keep), 0, "reason: half_copy_left");
        });
        // (and the copy whose folder went away under it fails whole)
        assert!(r.is_err());
        assert_eq!((names(&keep), names(&src)), (0, 1));
    }

    #[test]
    fn notes_wait_while_a_brain_is_copied_and_archived() {
        let src = include_str!("merge_acts.rs").replace("\r\n", "\n");
        let hold = src.find("(kind == \"brain\").then(crate::brain_note::hold)");
        let run = src.find("let ran = run_steps(");
        assert!(
            hold.is_some_and(|h| run.is_some_and(|r| h < r)),
            "reason: note_between_copy_and_archive"
        );
    }

    #[test]
    fn a_pending_copy_is_taken_back_from_what_it_left_and_never_guessed() {
        let t = tempfile::tempdir().unwrap();
        let keep = t.path().join("keep");
        let (mpath, undo) = (t.path().join("m.json"), t.path().join("undo"));
        let hidden = staging("mb_1", 0);
        let after = plan("b_one", "rk", "rk-two", "mb_1", 0);
        let find = |_: &str| Some(keep.clone());
        // an older aibd's step says neither: not called undone
        assert_eq!(
            take_back_pending(&json!({"into": "b_one"}), &mpath, &undo, find),
            Pending::Unknown,
            "reason: guessed"
        );
        assert_eq!(
            take_back_pending(&after, &mpath, &undo, |_| None),
            Pending::Unread
        );
        // half a hidden folder and half a manifest: nothing was in place yet
        std::fs::create_dir_all(keep.join(&hidden).join("sub")).unwrap();
        std::fs::write(keep.join(&hidden).join("a.md"), "a").unwrap();
        std::fs::write(&mpath, "{\"folder\": \"merged-fr").unwrap();
        std::fs::write(keep.join("mine.md"), "mine").unwrap();
        // the name was taken and nothing put there yet
        std::fs::create_dir(keep.join("merged-from-rk-two")).unwrap();
        assert_eq!(
            take_back_pending(&after, &mpath, &undo, find),
            Pending::Took(TookBack::default())
        );
        let left: Vec<_> = std::fs::read_dir(&keep)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(left, vec!["mine.md"], "reason: half_copy_left");
        // renamed, and the manifest never reached the disk: said, not called undone
        std::fs::remove_file(&mpath).unwrap();
        let there = keep.join("merged-from-rk-two-2");
        std::fs::create_dir(&there).unwrap();
        std::fs::write(there.join("a.md"), "a").unwrap();
        assert_eq!(
            take_back_pending(&after, &mpath, &undo, find),
            Pending::Unknown,
            "reason: copy_left_unsaid"
        );
        // one a manifest lists is another merge's
        let c = Copied {
            folder: "merged-from-rk-two-2".into(),
            files: vec![],
        };
        merge_notes::write_manifest(&t.path().join("other.json"), "rk", &c).unwrap();
        assert_eq!(
            take_back_pending(&after, &mpath, &undo, find),
            Pending::Took(TookBack::default())
        );
        assert!(there.join("a.md").is_file());
        std::fs::remove_dir_all(&there).unwrap();
        // a name that is not a hidden folder of a merge is never removed
        std::fs::create_dir(keep.join("notes")).unwrap();
        let other = json!({"route": "rk", "staging": "notes"});
        assert_eq!(
            take_back_pending(&other, &mpath, &undo, find),
            Pending::Unread
        );
        assert!(keep.join("notes").is_dir(), "reason: other_folder_removed");
    }
}
