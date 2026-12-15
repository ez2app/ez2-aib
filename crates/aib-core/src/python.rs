//! What counts as Python (R1), one list for `aib-xtask no-new-python` and for what AIB reads of a
//! hand-in (FLOW 2.1.5 做法 r2 §2): a file's name, its first line, and what a link leads to. Read
//! the same on every platform: a link made on Windows is judged on a Mac too (afb95 r2 L2).

use alloc::string::String;

/// What counts as Python (compared without case: Windows checkouts keep `.PY` as written).
const EXTS: &[&str] = &[".py", ".pyw", ".pyi"];

/// The file `path` is Python by its name.
pub fn is_python(path: &str) -> bool {
    let l = path.to_ascii_lowercase();
    EXTS.iter().any(|e| l.ends_with(e))
}

/// What a file's first line says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirstLine {
    /// `#!` and a program that runs Python.
    Python,
    Other,
    /// `#!`, and its line goes on past what was read.
    CutShort,
}

/// The first line of a file whose first bytes are `bytes`; `whole`: there are no more.
pub fn first_line(bytes: &[u8], whole: bool) -> FirstLine {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let Some(line) = bytes.strip_prefix(b"#!") else {
        return FirstLine::Other;
    };
    let line = match line.iter().position(|b| matches!(b, b'\n' | b'\r')) {
        Some(end) => &line[..end],
        None if whole => line,
        None => return FirstLine::CutShort,
    };
    let line = String::from_utf8_lossy(line).to_ascii_lowercase();
    let mut words = line.split(|c: char| c.is_whitespace() || c == '/' || c == '\\');
    if words.any(runs_python) {
        FirstLine::Python
    } else {
        FirstLine::Other
    }
}

/// A word of a `#!` line, in lower case, names a program that runs Python.
fn runs_python(word: &str) -> bool {
    let word = word.strip_suffix(".exe").unwrap_or(word);
    word.contains("python") || word.contains("pypy") || matches!(word, "uv" | "uvx" | "pipx")
}

/// The link at `at` (its path in the repository, `/` between folders) to `to` leads to Python, or
/// out of the repository: an absolute path (`/`, `\`, `C:`, `\\host`), more `..` than folders
/// above it, or `..` after a name (that name may be a link itself: where it leads is not read).
pub fn link_refused(at: &str, to: &str) -> bool {
    let drive = matches!(to.as_bytes(), [d, b':', ..] if d.is_ascii_alphabetic());
    if drive || to.starts_with(['/', '\\']) {
        return true;
    }
    let mut above = at.matches('/').count();
    let mut last = "";
    for part in to.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." if above == 0 || !last.is_empty() => return true,
            ".." => above -= 1,
            name => last = name,
        }
    }
    is_python(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_python_by_its_end_in_any_case() {
        for yes in ["a.py", "x/Tool.PY", "a.pyw", "stubs/a.PyI"] {
            assert!(is_python(yes), "reason: python_missed {yes}");
        }
        for no in ["a.rs", "py", "a.py.txt", "a.pyc", "happy"] {
            assert!(!is_python(no), "reason: not_python {no}");
        }
    }

    #[test]
    fn a_first_line_that_runs_python_is_python() {
        for yes in [
            "#!/usr/bin/env python3\nprint(1)\n",
            "#!/usr/bin/python",
            "#!/usr/bin/env -S uv run --script\n",
            "#! C:\\Tools\\PyPy3.exe -u\r\n",
            "\u{feff}#!/usr/bin/env python\n",
        ] {
            let got = first_line(yes.as_bytes(), true);
            assert_eq!(got, FirstLine::Python, "reason: python_line_missed {yes}");
        }
        for no in [
            "#!/bin/sh\npython3 x\n",
            "#!/usr/bin/env bash\n",
            "#!/usr/bin/suv\n",
            "# python\n",
            "",
        ] {
            let got = first_line(no.as_bytes(), true);
            assert_eq!(got, FirstLine::Other, "reason: not_a_python_line {no}");
        }
    }

    /// afb95 r2 L1: a `#!` line with no end in what was read is not taken as nothing.
    #[test]
    fn a_first_line_cut_short_is_not_told() {
        let got = first_line(b"#!/bin/sh   ", false);
        assert_eq!(got, FirstLine::CutShort, "reason: cut_line_told");
        assert_eq!(first_line(b"#!/bin/sh\nx", false), FirstLine::Other);
        assert_eq!(first_line(b"fn main() {", false), FirstLine::Other);
    }

    /// afb95 r2 L2: the same answer on every platform, from the link's own folder.
    #[test]
    fn a_link_to_python_or_out_of_the_repository_is_refused() {
        for (at, to) in [
            ("run", "tools/x.py"),
            ("run", "tools\\X.PY"),
            ("run", "/etc/hosts"),
            ("run", "\\\\host\\share"),
            ("run", "c:\\x"),
            ("run", "C:x"),
            ("run", "../x"),
            ("a/run", "../../x"),
            ("a/run", "..\\..\\x"),
            ("a/b/run", "c/../x"),
        ] {
            assert!(link_refused(at, to), "reason: link_missed {at} {to}");
        }
        for (at, to) in [
            ("run", "tools/x.rs"),
            ("a/run", "../x"),
            ("a/b/run", "..\\../x/./y"),
            ("run", "./happy"),
        ] {
            assert!(!link_refused(at, to), "reason: good_link_refused {at} {to}");
        }
    }
}
