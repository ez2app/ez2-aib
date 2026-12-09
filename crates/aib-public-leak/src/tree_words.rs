//! Private words that must not be in the public tree at all (5b560 12-08, after the
//! preview.18 receipt RCPT-verify-pv18-git-mac-win-5b560-1208 found them on main).
//!
//! The diff gate (`scan`) only reads what a change adds, against a secret denylist; words that
//! were already on main stay. This walks every file of a tree instead. The words themselves are
//! not written here (that would put them in the public tree): only their FNV-1a 64 hashes are,
//! and the tests build the words from pieces.
//!
//! A word is a run of ASCII letters and digits, compared lowercased; `host\<w>`, `<w>@x` and
//! `by human <w>` all hold the word, a longer run that only starts with it does not.

use std::path::{Path, PathBuf};

/// FNV-1a 64 of each blocked word (lowercase ASCII). Add a word: put its hash here and a
/// test that builds it from pieces.
pub const BLOCKED: [u64; 3] = [
    fnv1a64(b"andy\x00imkt", 4),
    fnv1a64(b"a\x000983", 1),
    // a test machine's real account name (18992 REVIEW #950 M1, 5b560 12-08 L1)
    fnv1a64(b"sho\x00whu", 3),
];

/// The one line allowed to hold a blocked word: (path with `/`, FNV-1a 64 of the whole line).
/// It is the 1.x leak test's own block regex; the file is Python, and changing Python needs
/// the owner's word (docs/policy/python-exceptions.txt), so the line stays as it is (5b560 12-08
/// 「這是擋字清單本身，可留」). The same line anywhere else, or another line of that file, is
/// still reported.
pub const ALLOWED_LINES: [(&str, u64); 1] = [(
    "aib/tests/test-heat-shot-oss-abb89-1015.py",
    0x9c49_bd6c_0dc3_0411,
)];

fn allowed(rel: &str, line: &str) -> bool {
    let h = fnv1a64(line.as_bytes(), usize::MAX);
    ALLOWED_LINES.iter().any(|(p, lh)| *p == rel && *lh == h)
}

/// Names never read (a directory or a file): git's own, build output (target, a local Python
/// run's __pycache__, which holds the home path), installed packages.
pub const SKIP_DIRS: [&str; 4] = [".git", "target", "node_modules", "__pycache__"];

/// FNV-1a 64 of `bytes` with the byte at `cut` left out (so the words above are written in two
/// pieces and never appear whole in this file).
pub const fn fnv1a64(bytes: &[u8], cut: usize) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut i = 0;
    while i < bytes.len() {
        if i != cut {
            h ^= bytes[i] as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        i += 1;
    }
    h
}

fn hash_word(w: &str) -> u64 {
    let lower = w.to_ascii_lowercase();
    fnv1a64(lower.as_bytes(), usize::MAX)
}

/// 1-based line numbers of `text` that hold a blocked word.
pub fn blocked_lines(text: &str) -> Vec<usize> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let hit = line
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|w| !w.is_empty() && BLOCKED.contains(&hash_word(w)));
        if hit {
            out.push(n + 1);
        }
    }
    out
}

/// Every `path:line` under `root` that holds a blocked word, sorted. Files that are not UTF-8
/// are read lossily (a word in a binary still counts). Directories in `SKIP_DIRS` and symbolic
/// links are not followed.
pub fn scan_tree(root: &Path) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut stack: Vec<PathBuf> = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let rd = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for ent in rd {
            let ent = ent.map_err(|e| format!("{}: {e}", dir.display()))?;
            let ft = ent
                .file_type()
                .map_err(|e| format!("{}: {e}", ent.path().display()))?;
            let p = ent.path();
            // a worktree's `.git` is a file naming the main clone's path: skipped like the dir
            let name = ent.file_name();
            if ft.is_symlink() || SKIP_DIRS.iter().any(|s| name == *s) {
                continue;
            }
            if ft.is_dir() {
                stack.push(p);
            } else if ft.is_file() {
                let bytes = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
                let text = String::from_utf8_lossy(&bytes);
                let rel = p.strip_prefix(root).unwrap_or(&p).display().to_string();
                let rel_slash = rel.replace('\\', "/");
                let lines: Vec<&str> = text.lines().collect();
                for n in blocked_lines(&text) {
                    if !allowed(&rel_slash, lines[n - 1]) {
                        out.push(format!("{rel}:{n}"));
                    }
                }
            }
        }
    }
    out.sort();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words() -> [String; 3] {
        [
            ["andy", "imkt"].concat(),
            ["a0", "983"].concat(),
            ["sho", "whu"].concat(),
        ]
    }

    #[test]
    fn each_blocked_word_is_found_where_it_stands_alone_and_not_inside_a_longer_word() {
        for w in words() {
            assert_eq!(blocked_lines(&format!("x\nhost\\{w}\ny")), vec![2], "{w}");
            assert_eq!(
                blocked_lines(&format!("by human {w} (touchid)")),
                vec![1],
                "{w}"
            );
            assert_eq!(blocked_lines(&w.to_ascii_uppercase()), vec![1], "{w} upper");
            assert_eq!(
                blocked_lines(&format!("{w}2 x{w}")),
                Vec::<usize>::new(),
                "{w} longer"
            );
            assert_eq!(
                blocked_lines(&w[..w.len() - 1]),
                Vec::<usize>::new(),
                "{w} shorter"
            );
        }
        assert_eq!(blocked_lines("<user> example aibtest"), Vec::<usize>::new());
    }

    /// 18992 REVIEW #950 M1: the test machine's account name is blocked as a path and in a
    /// list, a longer run that starts with it is not, and it is never written whole here.
    #[test]
    fn a_test_machines_account_name_is_blocked_like_the_others() {
        let m = &words()[2];
        assert_eq!(blocked_lines(&format!("/Users/{m}/seat-work/x")), vec![1]);
        assert_eq!(blocked_lines(&format!("ok\nx|{m}|/Users/")), vec![2]);
        assert_eq!(blocked_lines(&format!("{m}s {m}2")), Vec::<usize>::new());
        assert_eq!(blocked_lines("show hu"), Vec::<usize>::new());
    }

    #[test]
    fn the_tree_walk_reads_nested_files_and_skips_git_target_and_node_modules() {
        let root = std::env::temp_dir().join(format!("aib-tree-words-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let w = &words()[0];
        for (rel, body) in [
            ("a/b/c.txt", format!("ok\nuser {w}\n")),
            ("top.rs", "fine\n".to_string()),
            ("sub/.git", format!("gitdir: /Users/{w}/x\n")),
            (".git/config", format!("{w}\n")),
            ("target/x.txt", format!("{w}\n")),
            ("web/node_modules/y.js", format!("{w}\n")),
            ("aib/x/__pycache__/m.pyc", format!("/Users/{w}/m.py\n")),
        ] {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, body).unwrap();
        }
        let got = scan_tree(&root).unwrap();
        let _ = std::fs::remove_dir_all(&root);
        let want = format!("a{s}b{s}c.txt:2", s = std::path::MAIN_SEPARATOR);
        assert_eq!(got, vec![want]);
    }

    #[test]
    fn only_the_listed_line_of_the_listed_file_is_allowed() {
        let root = std::env::temp_dir().join(format!("aib-tree-allow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let [w, _, m] = &words();
        let regex_line = format!(
            r#"        bad = re.compile(r"Andy|{w}|{m}|/Users/|ez2-ai-b|worktrees/|AndyMini""#
        );
        for (rel, body) in [
            (
                "aib/tests/test-heat-shot-oss-abb89-1015.py",
                format!("x\n{regex_line}\nname = '{w}'\n"),
            ),
            ("other/t.py", format!("{regex_line}\n")),
        ] {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, body).unwrap();
        }
        let got = scan_tree(&root).unwrap();
        let _ = std::fs::remove_dir_all(&root);
        let s = std::path::MAIN_SEPARATOR;
        let want = vec![
            format!("aib{s}tests{s}test-heat-shot-oss-abb89-1015.py:3"),
            format!("other{s}t.py:1"),
        ];
        assert_eq!(got, want);
    }

    #[test]
    fn the_public_tree_holds_no_blocked_word() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let got = scan_tree(&repo).unwrap();
        assert!(
            got.is_empty(),
            "blocked private word at: {}",
            got.join(", ")
        );
    }
}
