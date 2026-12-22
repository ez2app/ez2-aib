//! `aib-xtask invisible-chars [ROOT]` (Andy 12-22: Python that AIB 2.0 needs is rewritten in Rust;
//! was `aib/tests/test-invisible-chars-d07f9-1021.py`).
//!
//! No tracked source or text file may hold a character nobody sees: zero width (U+200B-200F),
//! direction (U+202A-202E), U+2060-2069 and U+FEFF. In a review they do not show, and inside a text
//! or a pattern they change what it means without a word. Write the escape instead.
//!
//! Rust, web and workflow files are read too; the Python one left those out. A file that is no clean
//! UTF-8 is read as far as it goes and not left out. Not read yet: `.cjs`, where a web test holds ten
//! of them (12-22).
//!
//! Prints `file:line:U+XXXX` for each, then `test invisible_chars ... ok` or `... FAILED` (the form a
//! knife reads). exit: 0 none, 1 some, 2 could not check (git lists no file: nothing was looked at).

use crate::ip_literals::tracked_files;
use std::path::Path;

const EXTS: [&str; 15] = [
    "py", "js", "json", "md", "sh", "swift", "rs", "toml", "yml", "yaml", "html", "css", "ts",
    "mjs", "kt",
];

fn unseen(c: char) -> bool {
    matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
}

/// Line and character. A line ends at `\n`, `\r\n` or `\r`.
fn scan(text: &str) -> Vec<(usize, char)> {
    let (mut line, mut last, mut out) = (1, ' ', Vec::new());
    for c in text.chars() {
        if c == '\r' || (c == '\n' && last != '\r') {
            line += 1;
        } else if unseen(c) {
            out.push((line, c));
        }
        last = c;
    }
    out
}

/// The report and the exit code.
fn check(root: &Path) -> Result<(String, u8), String> {
    use std::fmt::Write as _;
    let files = tracked_files(root)?;
    if files.is_empty() {
        return Err("git lists no file here: nothing would be checked".to_owned());
    }
    let (mut out, mut read, mut hits) = (String::new(), 0, 0);
    for f in files {
        if !f.extension().is_some_and(|e| EXTS.iter().any(|x| e == *x)) {
            continue;
        }
        let full = root.join(&f);
        if !full.is_file() {
            continue; // taken away and not committed yet, or a link to a folder
        }
        let raw = std::fs::read(&full).map_err(|e| format!("{}: {e}", f.display()))?;
        read += 1;
        for (line, c) in scan(&String::from_utf8_lossy(&raw)) {
            hits += 1;
            let _ = writeln!(out, "{}:{line}:U+{:04X}", f.display(), u32::from(c));
        }
    }
    let _ = writeln!(
        out,
        "invisible-chars: {read} files read, {hits} characters nobody sees"
    );
    let word = if hits == 0 { "ok" } else { "FAILED" };
    let _ = writeln!(out, "test invisible_chars ... {word}");
    Ok((out, u8::from(hits > 0)))
}

pub fn run(args: &[String]) -> u8 {
    let root = match args {
        [] => ".",
        [one] if !one.starts_with('-') => one.as_str(),
        _ => {
            eprintln!("usage: aib-xtask invisible-chars [ROOT]");
            return 2;
        }
    };
    match check(Path::new(root)) {
        Ok((text, rc)) => {
            print!("{text}");
            rc
        }
        Err(e) => {
            eprintln!("invisible-chars: {e}");
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn repo(files: &[(&str, &[u8])]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (name, body) in files {
            std::fs::write(dir.path().join(name), body).unwrap();
        }
        for args in [&["init", "-q"][..], &["add", "-A"]] {
            let mut c = Command::new("git");
            let ok = c.arg("-C").arg(dir.path()).args(args).status().unwrap();
            assert!(ok.success());
        }
        dir
    }

    #[test]
    fn every_edge_of_each_range() {
        for (c, is) in [
            (0x200a, false),
            (0x200b, true),
            (0x200f, true),
            (0x2010, false),
            (0x2029, false),
            (0x202a, true),
            (0x202e, true),
            (0x202f, false),
            (0x205f, false),
            (0x2060, true),
            (0x2069, true),
            (0x206a, false),
            (0xfeff, true),
            (0xfefe, false),
            (0x20, false),
        ] {
            let c = char::from_u32(c).unwrap();
            assert_eq!(unseen(c), is, "{:04X}", u32::from(c));
        }
    }

    #[test]
    fn a_hidden_one_is_named_by_file_and_line() {
        let dir = repo(&[
            ("a.py", "1\r\n2\r3\nx\u{202e}y\n".as_bytes()),
            ("b.rs", b"\xff\n\xe2\x80\x8b\n"), // no clean UTF-8 before it
            ("c.md", b"fine\n"),
            ("d.bin", "\u{202e}".as_bytes()),
        ]);
        let (text, rc) = check(dir.path()).unwrap();
        assert_eq!(rc, 1);
        assert!(
            text.starts_with("a.py:4:U+202E\nb.rs:2:U+200B\ninvisible-chars: 3 files read, 2 "),
            "{text}"
        );
        assert!(
            text.ends_with("test invisible_chars ... FAILED\n"),
            "{text}"
        );
        let clean = repo(&[("c.md", b"fine\n")]);
        let (text, rc) = check(clean.path()).unwrap();
        assert_eq!(rc, 0, "{text}");
        assert!(text.ends_with("test invisible_chars ... ok\n"), "{text}");
    }

    #[test]
    fn nothing_looked_at_is_not_clean() {
        assert!(check(repo(&[]).path()).is_err());
        let dir = tempfile::tempdir().unwrap();
        assert!(check(dir.path()).is_err(), "no git here");
    }
}
