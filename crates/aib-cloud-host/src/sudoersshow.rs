// SPDX-License-Identifier: Apache-2.0
//! `aib-cloud-host sudoers-show [--user <name>]`: what sudo reads for the gate's account, for a
//! sheet to print and compare (project rule 12-12: no reading of sudoers in a sheet's bash).
//! Read-only; exit 0 whatever is found.
//!
//! ```text
//! include <path>:<line> <text>       an #include / @include / #includedir / @includedir line
//! name <type> <mode> <uid:gid> <size> <sha256|-> <reads|skips> <path>
//!                                    /etc/sudoers, then every entry of /etc/sudoers.d by name
//!                                    (type file|dir|link|other|absent, mode 4 octal digits;
//!                                    absent: `name absent - - - - skips <path>`)
//! rule <path>:<line> <text>          a line that names the user, `site-op-run` or `card-call`
//! rules-cut <n>                      when more than 200 rule lines: how many were not printed
//! nsswitch <text> | nsswitch none    the `sudoers:` line of /etc/nsswitch.conf
//! ```
//! sudo skips a name in an included folder that holds a `.` or ends in `~`: such a file is
//! `skips` and none of its lines is printed; neither are those of anything but a plain file (a
//! link is shown, not followed). Every text is cut at 300 bytes, control characters become `?`,
//! and a path's spaces too. A comment line (`#` not followed by a digit) is not a rule. The
//! root folder is a parameter so tests read a scratch tree. Linux host only.

use std::path::Path;

const USAGE: &str = "sudoers-show [--user <name>]";
pub(crate) const RULES_MAX: usize = 200;
pub(crate) const TEXT_MAX: usize = 300;
/// The largest file hashed and read.
const FILE_MAX: u64 = 1024 * 1024;

const SUDOERS: &str = "/etc/sudoers";
const SUDOERS_D: &str = "/etc/sudoers.d";
const NSSWITCH: &str = "/etc/nsswitch.conf";

/// Control characters as `?`, cut at [`TEXT_MAX`] bytes on a character's edge.
pub(crate) fn clean(s: &str) -> String {
    let mut t: String = s
        .chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect();
    let mut n = TEXT_MAX.min(t.len());
    while !t.is_char_boundary(n) {
        n -= 1;
    }
    t.truncate(n);
    t
}

/// A path as one word: [`clean`], and no spaces.
fn path_word(s: &str) -> String {
    clean(s)
        .chars()
        .map(|c| if c.is_whitespace() { '?' } else { c })
        .collect()
}

/// Whether sudo reads a name in an included folder.
pub(crate) fn sudo_reads(name: &str) -> bool {
    !name.contains('.') && !name.ends_with('~')
}

/// A plain file's bytes, a link not followed, a pipe not waited for.
fn read_plain(p: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    let f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK)
        .open(p)
        .ok()?;
    if !f.metadata().ok()?.is_file() {
        return None;
    }
    let mut b = Vec::new();
    f.take(FILE_MAX + 1).read_to_end(&mut b).ok()?;
    (b.len() as u64 <= FILE_MAX).then_some(b)
}

/// The `name` line of one entry, and its bytes when it is a plain file sudo reads.
fn name_line(real: &Path, shown: &str, reads: bool) -> (String, Option<Vec<u8>>) {
    use std::os::unix::fs::MetadataExt;
    let shown = path_word(shown);
    let Ok(m) = std::fs::symlink_metadata(real) else {
        return (format!("name absent - - - - skips {shown}\n"), None);
    };
    let kind = if m.is_file() {
        "file"
    } else if m.is_dir() {
        "dir"
    } else if m.file_type().is_symlink() {
        "link"
    } else {
        "other"
    };
    let bytes = if m.is_file() { read_plain(real) } else { None };
    let sha = bytes.as_deref().map_or_else(
        || "-".to_owned(),
        |b| {
            use sha2::Digest;
            crate::site_operation_dispatch::hex(&sha2::Sha256::digest(b))
        },
    );
    let line = format!(
        "name {kind} {:04o} {}:{} {} {sha} {} {shown}\n",
        m.mode() & 0o7777,
        m.uid(),
        m.gid(),
        m.len(),
        if reads { "reads" } else { "skips" }
    );
    (line, bytes.filter(|_| reads))
}

/// Whether a line of a sudoers file names `user` (as a word), `site-op-run` or `card-call`.
fn names(line: &str, user: &str) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.');
    line.contains("site-op-run")
        || line.contains("card-call")
        || line.split(|c: char| !word(c)).any(|w| w == user)
}

fn is_include(t: &str) -> bool {
    t.starts_with("#include") || t.starts_with("@include")
}

/// A comment, not a rule: `#` not followed by a digit (`#1000` is a user id).
fn is_comment(t: &str) -> bool {
    t.strip_prefix('#')
        .is_some_and(|rest| !rest.starts_with(|c: char| c.is_ascii_digit()))
}

/// Everything sudo reads for `user` under `root` (`/` on the host).
pub(crate) fn show(root: &Path, user: &str) -> String {
    let real = |p: &str| root.join(p.trim_start_matches('/'));
    let mut names_out = String::new();
    // the files whose lines are read: shown path and bytes
    let mut read: Vec<(String, Vec<u8>)> = Vec::new();
    let (line, bytes) = name_line(&real(SUDOERS), SUDOERS, true);
    names_out.push_str(&line);
    if let Some(b) = bytes {
        read.push((SUDOERS.to_owned(), b));
    }
    let mut entries: Vec<String> = std::fs::read_dir(real(SUDOERS_D))
        .map(|d| {
            d.filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    entries.sort();
    for name in &entries {
        let shown = format!("{SUDOERS_D}/{name}");
        let (line, bytes) = name_line(&real(SUDOERS_D).join(name), &shown, sudo_reads(name));
        names_out.push_str(&line);
        if let Some(b) = bytes {
            read.push((shown, b));
        }
    }
    let (mut includes, mut rules, mut cut) = (String::new(), String::new(), 0usize);
    let (mut n_includes, mut n_rules) = (0usize, 0usize);
    for (shown, bytes) in &read {
        let shown = path_word(shown);
        let text = String::from_utf8_lossy(bytes);
        for (i, l) in text.split('\n').enumerate() {
            let t = l.trim_start();
            if is_include(t) {
                if n_includes < RULES_MAX {
                    n_includes += 1;
                    includes.push_str(&format!("include {shown}:{} {}\n", i + 1, clean(l)));
                }
                continue;
            }
            if is_comment(t) || !names(l, user) {
                continue;
            }
            if n_rules >= RULES_MAX {
                cut += 1;
                continue;
            }
            n_rules += 1;
            rules.push_str(&format!("rule {shown}:{} {}\n", i + 1, clean(l)));
        }
    }
    if cut > 0 {
        rules.push_str(&format!("rules-cut {cut}\n"));
    }
    let ns = read_plain(&real(NSSWITCH))
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .and_then(|t| {
            t.lines()
                .find(|l| l.trim_start().starts_with("sudoers:"))
                .map(|l| format!("nsswitch {}\n", clean(l.trim())))
        })
        .unwrap_or_else(|| "nsswitch none\n".to_owned());
    format!("{includes}{names_out}{rules}{ns}")
}

/// A login name as useradd takes one.
fn user_ok(u: &str) -> bool {
    !u.is_empty()
        && u.len() <= 32
        && u.starts_with(|c: char| c.is_ascii_lowercase() || c == '_')
        && u.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
}

pub(crate) fn parse(args: &[String]) -> Option<String> {
    match args {
        [] => Some("ez2host".to_owned()),
        [flag, u] if flag == "--user" && user_ok(u) => Some(u.clone()),
        _ => None,
    }
}

pub fn cmd(args: &[String]) -> Result<u8, String> {
    let user = parse(args).ok_or(USAGE)?;
    print!("{}", show(Path::new("/"), &user));
    Ok(0)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::stoplist::tests::Scratch;
    use std::fs;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    fn tree() -> Scratch {
        let s = Scratch::new("sudoers");
        fs::create_dir_all(s.0.join("etc/sudoers.d")).unwrap();
        fs::write(
            s.0.join("etc/sudoers"),
            "Defaults env_reset\n# ez2host is not here\nroot ALL=(ALL) ALL\n@includedir /etc/sudoers.d\n",
        )
        .unwrap();
        s
    }

    fn put(s: &Scratch, name: &str, text: &str) {
        let p = s.0.join("etc/sudoers.d").join(name);
        fs::write(&p, text).unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o440)).unwrap();
    }

    const CALL: &str = "ez2host ALL=(root) NOPASSWD: /usr/local/sbin/aib-cloud-host card-call\n";

    #[test]
    fn what_sudo_reads_and_what_it_skips() {
        let s = tree();
        put(&s, "ez2-host-gate", CALL);
        put(&s, "ez2.conf", "ez2host ALL=(ALL) ALL\n");
        put(&s, "ez2-old~", "ez2host ALL=(ALL) ALL\n");
        let out = show(&s.0, "ez2host");
        let m = fs::metadata(s.0.join("etc/sudoers.d/ez2-host-gate")).unwrap();
        let sha = {
            use sha2::Digest;
            crate::site_operation_dispatch::hex(&sha2::Sha256::digest(CALL.as_bytes()))
        };
        let own = format!("{}:{}", m.uid(), m.gid());
        assert!(
            out.contains(&format!(
                "name file 0440 {own} {} {sha} reads /etc/sudoers.d/ez2-host-gate\n",
                CALL.len()
            )),
            "reason: name_line {out}"
        );
        assert!(
            out.contains(" skips /etc/sudoers.d/ez2.conf\n"),
            "reason: dot_skipped {out}"
        );
        assert!(
            out.contains(" skips /etc/sudoers.d/ez2-old~\n"),
            "reason: tilde_skipped {out}"
        );
        let rules: Vec<&str> = out.lines().filter(|l| l.starts_with("rule ")).collect();
        assert_eq!(
            rules,
            [format!(
                "rule /etc/sudoers.d/ez2-host-gate:1 {}",
                CALL.trim_end()
            )],
            "reason: rules_of_read_files_only"
        );
        assert!(
            out.starts_with("include /etc/sudoers:4 @includedir /etc/sudoers.d\n"),
            "reason: include_first {out}"
        );
        assert!(out.ends_with("nsswitch none\n"), "reason: nsswitch_none");
        assert!(sudo_reads("ez2-host-gate") && !sudo_reads("a.b") && !sudo_reads("a~"));
    }

    #[test]
    fn links_folders_and_a_missing_sudoers_are_named_not_read() {
        let s = Scratch::new("sudoers");
        fs::create_dir_all(s.0.join("etc/sudoers.d/sub")).unwrap();
        fs::write(s.0.join("real"), CALL).unwrap();
        std::os::unix::fs::symlink(s.0.join("real"), s.0.join("etc/sudoers.d/linked")).unwrap();
        let out = show(&s.0, "ez2host");
        assert!(
            out.contains("name absent - - - - skips /etc/sudoers\n"),
            "reason: absent {out}"
        );
        assert!(out.contains("name link "), "reason: link {out}");
        assert!(out.contains("name dir "), "reason: dir {out}");
        assert!(!out.contains("rule "), "reason: link_not_followed {out}");
    }

    #[test]
    fn rules_are_capped_cut_and_cleaned() {
        let s = tree();
        let mut many = String::new();
        for n in 0..250 {
            many.push_str(&format!("ez2host ALL=(root) /bin/true {n}\n"));
        }
        put(&s, "many", &many);
        let out = show(&s.0, "ez2host");
        assert_eq!(
            out.lines().filter(|l| l.starts_with("rule ")).count(),
            RULES_MAX,
            "reason: cap"
        );
        assert!(out.contains("rules-cut 50\n"), "reason: cut_said");
        let s = tree();
        let long = format!("ez2host\x1b[31m\tALL {}\r\n", "x".repeat(400));
        put(&s, "long", &long);
        let out = show(&s.0, "ez2host");
        let rule = out.lines().find(|l| l.starts_with("rule ")).unwrap();
        let text = rule.strip_prefix("rule /etc/sudoers.d/long:1 ").unwrap();
        assert_eq!(text.len(), TEXT_MAX, "reason: cut_300");
        assert!(
            text.starts_with("ez2host?[31m?ALL x"),
            "reason: control_replaced {text}"
        );
        assert!(!rule.chars().any(char::is_control), "reason: no_control");
        // a cut never splits a character
        assert_eq!(clean(&"é".repeat(200)).len(), TEXT_MAX);
    }

    #[test]
    fn the_user_as_a_word_and_the_two_commands() {
        assert!(names("ez2host ALL=(root) /x", "ez2host"));
        assert!(names("Defaults:ez2host !requiretty", "ez2host"));
        assert!(
            !names("ez2hostx ALL=(root) /x", "ez2host"),
            "reason: word_only"
        );
        assert!(names(
            "bob ALL=(root) /usr/local/sbin/aib-cloud-host site-op-run",
            "ez2host"
        ));
        assert!(is_comment("# ez2host") && !is_comment("#1000 ALL=(ALL) ALL"));
        let s = tree();
        put(
            &s,
            "c",
            "# ez2host ALL=(ALL) ALL\n#1000 ALL=(root) /x card-call\n",
        );
        let out = show(&s.0, "ez2host");
        let rules: Vec<&str> = out.lines().filter(|l| l.starts_with("rule ")).collect();
        assert_eq!(
            rules,
            ["rule /etc/sudoers.d/c:2 #1000 ALL=(root) /x card-call"]
        );
    }

    #[test]
    fn the_nsswitch_line() {
        let s = tree();
        fs::write(
            s.0.join("etc/nsswitch.conf"),
            "passwd: files\n  sudoers:   files ldap\n",
        )
        .unwrap();
        assert!(show(&s.0, "ez2host").ends_with("nsswitch sudoers:   files ldap\n"));
    }

    #[test]
    fn the_command_line() {
        let v = |s: &[&str]| s.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();
        assert_eq!(parse(&v(&[])), Some("ez2host".into()));
        assert_eq!(parse(&v(&["--user", "www-data"])), Some("www-data".into()));
        let bads: [&[&str]; 5] = [
            &["--user"],
            &["--user", "Root"],
            &["--user", "a b"],
            &["x"],
            &["--user", "a", "b"],
        ];
        for bad in bads {
            assert_eq!(parse(&v(bad)), None, "reason: {bad:?}");
        }
    }
}
