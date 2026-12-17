//! The anchor: `old` must occur in the file exactly once, or the knife is
//! ANCHOR-MISSING and the file is not touched (a knife whose anchor drifted away proves
//! nothing; a63ab outline r2, P2-7). Counting is non-overlapping, as Python's `str.count`.
//!
//! Restoring writes the original text back (never cp / mv: an old mtime makes cargo reuse
//! the knifed build) and the file must then read back byte-identical, or the whole run
//! stops (design §7.1 step 2). The file side lives in the runner; this is the pure part.

/// Count of `old` in `text`, non-overlapping (Python `str.count`). An empty anchor is never
/// "exactly once". The one count of the repo: `aib-xtask knife-anchors` and the precheck call this
/// (moved here from xtask in r45, 9ad07 12-17: one rule, not two copies).
pub fn count(text: &str, old: &str) -> usize {
    if old.is_empty() {
        return 0;
    }
    text.matches(old).count()
}

/// CRLF read as LF, as knife.py's text mode reads it (`aib-xtask knife-anchors` counts on this).
pub fn lf(t: &str) -> String {
    t.replace("\r\n", "\n")
}

/// The knifed text, or `Err(count)` when `old` does not occur exactly once.
pub fn apply(text: &str, old: &str, new: &str) -> Result<String, usize> {
    if old.is_empty() {
        return Err(0);
    }
    match count(text, old) {
        1 => Ok(text.replacen(old, new, 1)),
        n => Err(n),
    }
}

/// What to say when `old` is not there only because it goes over a line's end that is CRLF in
/// `text` and LF in the knife file; `""` else. The knife is not put in: the words only say why.
pub fn line_ends(text: &str, old: &str) -> &'static str {
    let lf = old.replace("\r\n", "\n");
    let there = || text.replace("\r\n", "\n").contains(&lf);
    if lf.contains('\n') && !text.contains(old) && there() {
        return "; its lines end in CR LF in one of the two and in LF in the other";
    }
    ""
}

/// The restore is good only when the bytes read back equal the original bytes.
pub fn restored(original: &[u8], read_back: &[u8]) -> bool {
    original == read_back
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exactly_once_is_applied() {
        assert_eq!(
            apply("a\nkill();\nb\n", "kill();\n", ""),
            Ok("a\nb\n".to_string())
        );
    }

    #[test]
    fn missing_or_twice_is_refused_with_the_count() {
        assert_eq!(apply("a\n", "kill();", ""), Err(0));
        assert_eq!(apply("kill(); kill();", "kill();", ""), Err(2));
        assert_eq!(apply("aaaa", "aa", "b"), Err(2)); // non-overlapping, as str.count
        assert_eq!(apply("x", "", "y"), Err(0));
    }

    #[test]
    fn line_ends_that_differ_are_said_and_nothing_else_is() {
        let said = |text: &str, old: &str| !line_ends(text, old).is_empty();
        assert!(said("a\r\nb\r\n", "a\nb"), "reason: crlf_file");
        assert!(said("a\nb\n", "a\r\nb"), "reason: crlf_knife");
        assert_eq!(apply("a\r\nb\r\n", "a\nb", "x"), Err(0));
        // there as it is, one line only, or not there at all
        for (text, old) in [("a\nb\na\nb", "a\nb"), ("a\r\n", "c"), ("a\r\n", "c\nd")] {
            assert!(!said(text, old), "reason: said_for {text:?} {old:?}");
        }
    }

    #[test]
    fn restore_check_is_byte_exact() {
        assert!(restored(b"a\r\n", b"a\r\n"));
        assert!(!restored(b"a\r\n", b"a\n"));
        assert!(!restored(b"a", b"a "));
    }
}
