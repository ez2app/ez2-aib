// SPDX-License-Identifier: Apache-2.0
//! `aib-public-leak --hide-words` and scripts/hooks/pre-push on throwaway repositories (was
//! tests/test_check_hide_words.py). Fake names only (vendor-x, xyz-cloud): the real list is
//! private and never in this repo. Unix only: the list's mode is checked, and Windows has none
//! (there a list is refused: `a_list_is_refused_on_windows`).
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const EXE: &str = env!("CARGO_BIN_EXE_aib-public-leak");
#[cfg(unix)]
const ZERO: &str = "0000000000000000000000000000000000000000";
/// Line 1 comment, 2 blank, 3 vendor-x (mixed case on purpose), 4 xyz-cloud, 5 a short entry.
const LIST: &str = "# fake list\n\nVendor-X\nxyz-cloud\nabc\n";

struct Repo {
    tmp: tempfile::TempDir,
    base: String,
}

impl Repo {
    fn new() -> Repo {
        let mut b = Repo {
            tmp: tempfile::tempdir().unwrap(),
            base: String::new(),
        };
        std::fs::create_dir(b.at("repo")).unwrap();
        b.private("words", LIST, 0o600);
        b.git(&["init", "-q", "--bare", b.at("remote.git").to_str().unwrap()]);
        b.git(&["init", "-q", "-b", "main"]);
        b.git(&[
            "remote",
            "add",
            "origin",
            b.at("remote.git").to_str().unwrap(),
        ]);
        b.base = b.commit("README", "hello\n", "base");
        b.git(&["push", "-q", "origin", "main"]);
        b
    }

    fn at(&self, name: &str) -> PathBuf {
        self.tmp.path().join(name)
    }

    fn private(&self, name: &str, text: &str, mode: u32) {
        std::fs::write(self.at(name), text).unwrap();
        chmod(&self.at(name), mode);
    }

    /// A command in the repository that sees neither this machine's git settings nor its lists.
    fn cmd(&self, program: &str) -> Command {
        let mut c = Command::new(program);
        c.current_dir(self.at("repo"));
        for (k, _) in std::env::vars_os() {
            if k.to_string_lossy().starts_with("GIT_") {
                c.env_remove(k);
            }
        }
        c.env("HOME", self.tmp.path())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", self.at("no-gitconfig"))
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
            .env("EZ2_HIDE_WORDS", self.at("words"))
            .env("EZ2_HIDE_WORDS_ALLOW", self.at("allow"));
        c
    }

    fn git(&self, args: &[&str]) -> String {
        let o = self.cmd("git").args(args).output().unwrap();
        assert!(o.status.success(), "git {args:?}: {}", said(&o));
        String::from_utf8(o.stdout).unwrap().trim().to_owned()
    }

    fn write(&self, name: &str, body: &[u8]) {
        let f = self.at("repo").join(name);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, body).unwrap();
        self.git(&["add", "--", name]);
    }

    fn commit(&self, name: &str, text: &str, msg: &str) -> String {
        self.write(name, text.as_bytes());
        self.git(&["commit", "-q", "-m", msg]);
        self.git(&["rev-parse", "HEAD"])
    }

    /// The check as the hook runs it, on main going from `there` to HEAD.
    fn check_from(&self, there: &str, remote: &str) -> (i32, String) {
        let head = self.git(&["rev-parse", "HEAD"]);
        self.check_row(
            &format!("refs/heads/main {head} refs/heads/main {there}"),
            remote,
        )
    }

    /// The same with the row that git gives the hook.
    fn check_row(&self, row: &str, remote: &str) -> (i32, String) {
        use std::io::Write as _;
        let mut p = self
            .cmd(EXE)
            .args(["--hide-words", "--pre-push", remote, "somewhere"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // a run that refuses before it reads the refs closes the pipe first
        let _ = writeln!(p.stdin.take().unwrap(), "{row}");
        let o = p.wait_with_output().unwrap();
        let text = said(&o);
        for s in ["vendor-x", "xyz-cloud"] {
            assert!(
                !text.to_lowercase().contains(s),
                "reason: output_names_the_entry {text}"
            );
        }
        (o.status.code().unwrap(), text)
    }

    fn check(&self) -> (i32, String) {
        self.check_from(&self.base, "origin")
    }

    /// Hooks folder with the repo's own hook and a `cargo` that starts the built check.
    #[cfg(unix)]
    fn hook(&self) -> Command {
        let hooks = self.at("hooks");
        let bin = self.at("bin");
        std::fs::create_dir_all(&hooks).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        let own = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/hooks/pre-push");
        let _ = std::fs::remove_file(hooks.join("pre-push"));
        std::fs::copy(own, hooks.join("pre-push")).unwrap();
        chmod(&hooks.join("pre-push"), 0o755);
        std::fs::write(
            bin.join("cargo"),
            format!(
                "#!/bin/sh\nwhile [ \"$1\" != -- ]; do shift; done\nshift\nexec '{EXE}' \"$@\"\n"
            ),
        )
        .unwrap();
        chmod(&bin.join("cargo"), 0o755);
        self.git(&["config", "core.hooksPath", hooks.to_str().unwrap()]);
        let mut c = self.cmd("git");
        c.args(["push", "origin", "main"])
            .env("PATH", format!("{}:/usr/bin:/bin", bin.display()));
        c
    }
}

fn said(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr)
}

#[cfg(unix)]
fn chmod(p: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[cfg(not(unix))]
fn chmod(_: &Path, _: u32) {}

#[cfg(windows)]
#[test]
fn a_list_is_refused_on_windows() {
    let b = Repo::new();
    b.commit("a.txt", "clean\n", "change");
    assert_eq!(b.check().0, 2, "reason: unchecked_list_was_read");
}

#[test]
fn no_list_skips() {
    let b = Repo::new();
    std::fs::remove_file(b.at("words")).unwrap();
    b.commit("e.txt", "vendor-x\n", "change");
    let (rc, out) = b.check();
    assert_eq!((rc, out.trim()), (0, "hide-words 略過：沒有私有清單"));
}

#[test]
fn bad_usage_is_not_a_pass() {
    for args in [
        &["--hide-words"][..],
        &["--hide-words", "--range"],
        &["--hide-words", "x"],
    ] {
        let o = Command::new(EXE).args(args).output().unwrap();
        assert_eq!(
            o.status.code(),
            Some(2),
            "reason: bad_usage_passed {args:?}"
        );
    }
}

#[cfg(unix)]
mod unix {
    use super::*;

    #[test]
    fn a_ref_with_a_space_in_it_is_read_all_the_same() {
        let b = Repo::new();
        let head = b.commit("e.txt", "vendor-x\n", "change");
        let there = "0".repeat(40);
        for (local, remote) in [
            ("refs/heads/a\u{3000}b", "refs/heads/a\u{3000}b"),
            ("refs/heads/a\u{2028}b", "refs/heads/x"),
            ("refs/heads/a\u{a0}b", "refs/heads/a\u{85}b"),
            ("HEAD@{0 seconds ago}", "refs/heads/x"),
        ] {
            let (rc, out) = b.check_row(&format!("{local} {head} {remote} {there}"), "origin");
            assert_eq!(rc, 1, "reason: ref_with_a_space_passed {local:?} {out}");
        }
        for row in [
            "x",
            "a b c d",
            &format!("a {head} b"),
            &format!("a {head} b c"),
        ] {
            let (rc, out) = b.check_row(row, "origin");
            assert_ne!(rc, 0, "reason: unread_row_passed {row:?} {out}");
        }
    }

    #[test]
    fn a_list_saved_with_a_mark_in_front_keeps_its_first_entry() {
        let b = Repo::new();
        b.private("words", "\u{feff}vendor-x\n", 0o600);
        b.commit("e.txt", "vendor-x\n", "change");
        assert_eq!(b.check().0, 1, "reason: first_entry_lost");
    }

    #[test]
    fn a_list_in_somebody_else_s_home_is_refused_and_not_skipped() {
        let b = Repo::new();
        let o = b
            .cmd(EXE)
            .args(["--hide-words", "--range", "HEAD~0..HEAD"])
            .env("EZ2_HIDE_WORDS", "~nobody/words")
            .output()
            .unwrap();
        assert_eq!(o.status.code(), Some(2), "reason: other_home_skipped");
    }

    #[test]
    fn a_hit_blocks_and_names_only_file_line_and_entry_number() {
        let b = Repo::new();
        b.commit("docs/a.md", "line one\nruns on Vendor-X today\n", "change");
        let (rc, out) = b.check();
        assert_eq!(rc, 1, "reason: hit_did_not_block {out}");
        assert!(out.contains("docs/a.md:2 命中第 3 個詞"), "{out}");
    }

    #[test]
    fn a_clean_push_passes() {
        let b = Repo::new();
        // short entries and parts of longer words are no hit
        b.commit(
            "a.txt",
            "abc ABC vendor-xyz myvendor-x vendor-x2\n",
            "change",
        );
        let (rc, out) = b.check();
        assert_eq!(rc, 0, "{out}");
        assert!(out.contains("hide-words ok:1 "), "{out}");
    }

    #[test]
    fn a_range_is_read_like_a_push() {
        let b = Repo::new();
        b.commit("a.txt", "vendor-x\n", "change");
        for (range, want) in [
            (format!("{}..HEAD", b.base), 1),
            ("HEAD..HEAD".to_owned(), 0),
            ("HEAD".to_owned(), 2),
            ("..HEAD".to_owned(), 2),
            ("nosuchref..HEAD".to_owned(), 2),
        ] {
            let o = b
                .cmd(EXE)
                .args(["--hide-words", "--range", &range])
                .output()
                .unwrap();
            assert_eq!(
                o.status.code(),
                Some(want),
                "reason: range {range} {}",
                said(&o)
            );
        }
    }

    #[test]
    fn the_allow_list_covers_a_whole_hit_only() {
        let b = Repo::new();
        b.private("allow", "# fake allow\nthe vendor-x protocol\n", 0o600);
        b.commit("c.txt", "see The Vendor-X Protocol spec\n", "change");
        assert_eq!(b.check().0, 0, "reason: allowed_phrase_blocked");
        b.commit(
            "c.txt",
            "see the vendor-x protocol, and vendor-x itself\n",
            "change",
        );
        let (rc, out) = b.check();
        assert_eq!(rc, 1, "reason: allow_covers_too_much {out}");
        assert!(out.contains("c.txt:1 命中第 3 個詞"), "{out}");
    }

    #[test]
    fn a_loose_list_is_refused_without_its_content() {
        let b = Repo::new();
        b.commit("d.txt", "nothing\n", "change");
        for mode in [0o644, 0o640, 0o604, 0o601] {
            b.private("words", LIST, mode);
            let (rc, out) = b.check();
            assert_eq!(rc, 2, "reason: loose_list_was_used {mode:o} {out}");
            assert!(out.contains("權限太寬"), "{out}");
        }
        b.private("words", LIST, 0o600);
        b.private("allow", "the vendor-x protocol\n", 0o644);
        assert_eq!(b.check().0, 2, "reason: loose_allow_list_was_used");
    }

    #[test]
    fn a_list_that_is_not_text_is_refused() {
        let b = Repo::new();
        std::fs::write(b.at("words"), b"vendor-x\n\xff\xfe\n").unwrap();
        b.commit("d.txt", "nothing\n", "change");
        assert_eq!(b.check().0, 2, "reason: unreadable_list_passed");
        std::fs::remove_file(b.at("words")).unwrap();
        std::fs::create_dir(b.at("words")).unwrap();
        assert_eq!(b.check().0, 2, "reason: folder_as_list_passed");
    }

    #[test]
    fn a_path_and_a_message_that_hit_never_print_the_entry() {
        let b = Repo::new();
        b.commit(
            "hosts/xyz-cloud/notes.txt",
            "fine\nxyz-cloud again\n",
            "move to XYZ-Cloud",
        );
        let (rc, out) = b.check();
        assert_eq!(rc, 1, "{out}");
        for want in [
            "命中第 4 個詞(檔名",
            "<路徑含私有詞，不印>:2 命中第 4 個詞",
            "commit 訊息第 1 行 命中第 4 個詞",
        ] {
            assert!(out.contains(want), "reason: hit_not_told {want} {out}");
        }
    }

    #[test]
    fn the_name_of_a_new_binary_or_empty_file_is_read() {
        for (name, body) in [
            (
                "assets/vendor-x-logo.png",
                &b"\x89PNG\r\n\x1a\n\x00\x00\xff"[..],
            ),
            ("notes/xyz-cloud.txt", b""),
        ] {
            let b = Repo::new();
            b.write(name, body);
            b.git(&["commit", "-q", "-m", "new"]);
            let (rc, out) = b.check();
            assert_eq!(rc, 1, "reason: file_name_not_read {out}");
            assert!(out.contains("(檔名"), "{out}");
        }
    }

    #[test]
    fn deleting_a_file_that_hit_passes() {
        let b = Repo::new();
        b.commit("notes/xyz-cloud.txt", "", "change");
        b.git(&["push", "-q", "origin", "main"]);
        let pushed = b.git(&["rev-parse", "HEAD"]);
        b.git(&["rm", "-q", "--", "notes/xyz-cloud.txt"]);
        b.git(&["commit", "-q", "-m", "remove"]);
        let (rc, out) = b.check_from(&pushed, "origin");
        assert_eq!(rc, 0, "reason: removing_a_leak_blocked {out}");
    }

    #[test]
    fn a_word_added_then_removed_still_blocks() {
        let b = Repo::new();
        b.commit("f.txt", "vendor-x\n", "change");
        b.commit("f.txt", "gone\n", "change");
        assert_eq!(b.check().0, 1, "reason: history_not_read");
    }

    #[test]
    fn only_commits_the_remote_lacks_are_read() {
        let b = Repo::new();
        // already on the remote: not this push's business
        b.commit("g.txt", "vendor-x\n", "change");
        b.git(&["push", "-q", "origin", "main"]);
        b.commit("g.txt", "vendor-x\nclean line\n", "change");
        let there = b.git(&["rev-parse", "HEAD~1"]);
        assert_eq!(
            b.check_from(&there, "origin").0,
            0,
            "reason: old_commit_read"
        );
        // a bare URL has no remote-tracking refs: the remote's old tip limits the read
        let url = b.at("remote.git");
        assert_eq!(b.check_from(&there, url.to_str().unwrap()).0, 0);
        // a new branch reads only what no remote ref has
        b.git(&["switch", "-q", "-c", "topic"]);
        b.commit("h.txt", "clean\n", "change");
        assert_eq!(b.check_from(ZERO, "origin").0, 0);
        b.commit("h.txt", "clean\nvendor-x\n", "change");
        assert_eq!(
            b.check_from(ZERO, "origin").0,
            1,
            "reason: new_branch_not_read"
        );
    }

    #[test]
    fn a_merge_is_read_only_for_lines_no_parent_has() {
        let b = Repo::new();
        b.git(&["switch", "-q", "-c", "side"]);
        b.commit("m.txt", "side line\n", "change");
        b.git(&["push", "-q", "origin", "side"]);
        b.git(&["switch", "-q", "main"]);
        b.commit("n.txt", "main line\n", "change");
        b.git(&["push", "-q", "origin", "main"]);
        b.git(&["merge", "-q", "--no-edit", "side"]);
        let there = b.git(&["rev-parse", "HEAD~1"]);
        assert_eq!(b.check_from(&there, "origin").0, 0);
        // a line in no parent is read
        b.write("m.txt", b"side line\nvendor-x\n");
        b.git(&["commit", "-q", "--amend", "--no-edit"]);
        let (rc, out) = b.check_from(&there, "origin");
        assert_eq!(rc, 1, "reason: merge_own_line_not_read {out}");
        assert!(out.contains("m.txt:2 命中第 3 個詞"), "{out}");
    }

    #[test]
    fn a_conflict_merge_keeps_a_parents_line_without_a_hit() {
        let b = Repo::new();
        b.commit("k.txt", "one\ntwo\n", "change");
        b.git(&["push", "-q", "origin", "main"]);
        b.git(&["switch", "-q", "-c", "side"]);
        b.commit("k.txt", "vendor-x side\ntwo\n", "change");
        b.git(&["push", "-q", "origin", "side"]);
        b.git(&["switch", "-q", "main"]);
        b.commit("k.txt", "main\ntwo\n", "change");
        b.git(&["push", "-q", "origin", "main"]);
        let there = b.git(&["rev-parse", "HEAD"]);
        assert!(!b
            .cmd("git")
            .args(["merge", "-q", "side"])
            .output()
            .unwrap()
            .status
            .success());
        b.write("k.txt", b"vendor-x side\nmain\ntwo\n");
        b.git(&["commit", "-q", "--no-edit"]);
        // the merge does show a hunk
        assert!(b
            .git(&["diff-tree", "--cc", "--name-only", "HEAD"])
            .contains("k.txt"));
        let (rc, out) = b.check_from(&there, "origin");
        assert_eq!(rc, 0, "reason: a_parents_line_blocked {out}");
    }

    #[test]
    fn the_hook_blocks_a_real_push_and_lets_a_clean_one_through() {
        let b = Repo::new();
        // untracked: the hook finds the check in the tree being pushed
        let src = b.at("repo").join("crates/aib-public-leak/src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("hide_words.rs"), "").unwrap();
        b.commit("i.txt", "uses xyz-cloud\n", "change");
        let o = b.hook().output().unwrap();
        assert!(
            !o.status.success(),
            "reason: hook_let_a_hit_through {}",
            said(&o)
        );
        assert!(said(&o).contains("i.txt:1 命中第 4 個詞"), "{}", said(&o));
        std::fs::remove_file(b.at("words")).unwrap();
        let o = b.hook().output().unwrap();
        assert!(o.status.success(), "{}", said(&o));
        assert!(said(&o).contains("略過：沒有私有清單"), "{}", said(&o));
    }

    /// The old Python check in `tree`, as the repo last had it.
    fn put_old_check(tree: &Path) -> PathBuf {
        let own = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/check-hide-words.py");
        std::fs::create_dir_all(tree.join("scripts")).unwrap();
        let at = tree.join("scripts/check-hide-words.py");
        std::fs::copy(own, &at).unwrap();
        at
    }

    fn no_python() -> bool {
        let there = Command::new("python3").args(["-I", "-c", ""]).output();
        let none = !there.is_ok_and(|o| o.status.success());
        if none {
            eprintln!("skip: no python3 here");
        }
        none
    }

    /// A tree from before the Rust check has the old one: that is asked, only as the repo last had
    /// it, and what it let through and the Rust one does not is refused before.
    #[test]
    fn the_hook_asks_an_old_trees_own_check() {
        if no_python() {
            return;
        }
        let b = Repo::new();
        let old = put_old_check(&b.at("repo"));
        b.commit("j.txt", "uses vendor-x\n", "change");
        let blocked = |c: &mut Command, words: &str, why: &str| {
            let o = c.output().unwrap();
            let ok = !o.status.success() && said(&o).contains(words);
            assert!(ok, "reason: {why} {}", said(&o));
        };
        blocked(
            &mut b.hook(),
            "j.txt:1 命中第 3 個詞",
            "old_check_not_asked",
        );
        // a ref with a space in it: the old one passes over the row
        let mut c = b.cmd("git");
        c.args(["push", "origin", "HEAD@{0 seconds ago}:refs/heads/sp"]);
        blocked(
            &mut c,
            "看不懂 git 給的推送清單",
            "old_check_row_passed_over",
        );
        // spaces of other scripts, which only the old one takes for some
        for name in ["fix\u{3000}a", "fix\u{a0}a", "fix\u{85}a", "fix\u{2028}a"] {
            let mut c = b.cmd("git");
            c.args(["push", "origin", &format!("HEAD:refs/heads/{name}")]);
            blocked(&mut c, "j.txt:1 命中第 3 個詞", "old_check_cuts_a_name");
        }
        blocked(
            b.hook().env("EZ2_HIDE_WORDS_ALLOW", "~nobody/words"),
            "別人的家目錄",
            "old_check_other_home_allow",
        );
        blocked(b.hook().env("HOME", ""), "沒有 HOME", "old_check_no_home");
        blocked(
            b.hook().env("EZ2_HIDE_WORDS", "~nobody/words"),
            "別人的家目錄",
            "old_check_other_home",
        );
        let list = std::fs::read(b.at("words")).unwrap();
        std::fs::write(b.at("words"), [b"\xef\xbb\xbf", &list[..]].concat()).unwrap();
        blocked(&mut b.hook(), "BOM", "old_check_mark");
        // the same list where it is by itself
        let home = b.at("home").join(".ez2-aib/private");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::copy(b.at("words"), home.join("hide-words.txt")).unwrap();
        let from_home = |v: &str| {
            let mut c = b.hook();
            c.env("HOME", b.at("home")).env("EZ2_HIDE_WORDS", v);
            c
        };
        blocked(&mut from_home(""), "BOM", "old_check_mark_at_home");
        let short = "~/.ez2-aib/private/hide-words.txt";
        blocked(&mut from_home(short), "BOM", "old_check_mark_by_tilde");
        std::fs::write(b.at("words"), &list).unwrap();
        std::fs::write(&old, "").unwrap();
        blocked(&mut b.hook(), "不是最後那一版", "any_old_check_asked");
        put_old_check(&b.at("repo"));
        b.write("j.txt", b"clean\n");
        b.git(&["commit", "-q", "--amend", "-am", "change"]);
        let o = b.hook().output().unwrap();
        assert!(o.status.success(), "reason: old_check_blocks {}", said(&o));
    }

    /// Never the old one while there is a Rust one, whether in the tree that is pushed or only in
    /// the main checkout.
    #[test]
    fn the_hook_asks_the_rust_check_first_wherever_it_is() {
        for worktree in [false, true] {
            let b = Repo::new();
            let main = b.at("repo");
            let src = main.join("crates/aib-public-leak/src");
            std::fs::create_dir_all(&src).unwrap();
            std::fs::write(src.join("hide_words.rs"), "").unwrap();
            let mut c = b.hook();
            let from = if worktree {
                b.git(&["worktree", "add", "-q", "-b", "wt", "../wt"]);
                c.current_dir(b.at("wt"));
                b.at("wt")
            } else {
                main
            };
            // one that would say so
            std::fs::write(put_old_check(&from), "").unwrap();
            let o = c.output().unwrap();
            assert!(
                o.status.success() && !said(&o).contains("最後那一版"),
                "reason: old_check_first {worktree} {}",
                said(&o)
            );
        }
    }

    #[test]
    fn the_hook_without_the_check_or_without_cargo_blocks() {
        let b = Repo::new();
        b.commit("j.txt", "clean\n", "change");
        let o = b.hook().output().unwrap();
        assert!(!o.status.success(), "reason: missing_check_passed");
        assert!(
            said(&o).contains("找不到 crates/aib-public-leak"),
            "{}",
            said(&o)
        );
        let src = b.at("repo").join("crates/aib-public-leak/src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("hide_words.rs"), "").unwrap();
        if ["/usr/bin/cargo", "/bin/cargo"]
            .iter()
            .any(|p| Path::new(p).exists())
        {
            eprintln!("skip: this machine has a system cargo; the hook without one did not run");
            return;
        }
        let mut c = b.hook();
        std::fs::remove_file(b.at("bin").join("cargo")).unwrap();
        let o = c.output().unwrap();
        assert!(!o.status.success(), "reason: missing_cargo_passed");
        assert!(said(&o).contains("找不到 cargo"), "{}", said(&o));
    }
}
