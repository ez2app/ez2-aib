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
//! rule <path>:<line> <text>          every line of a file read that is not a comment, an include
//!                                    or blank: a user's, a %group's, an alias's, `ALL`'s rule
//!                                    and every Defaults alike (reviews 12-12: a rule that does
//!                                    not name the user still gives it rights)
//! rules-cut <n>                      when more than 200 rule lines: how many were not printed
//! groups <user> uid=<n|unknown> gid=<n|unknown> primary=<g|#gid|unknown> also=<g,…|none>
//!                                    the user's ids and the groups /etc/passwd and /etc/group put
//!                                    it in, so a `%g`, `%#gid` or `#uid` rule can be read against
//!                                    them (not those of LDAP / sssd: see the nsswitch line)
//! nsswitch <text> | nsswitch none    the `sudoers:` line of /etc/nsswitch.conf
//! ```
//! sudo skips a name in an included folder that holds a `.` or ends in `~`: such a file is
//! `skips` and none of its lines is printed; neither are those of anything but a plain file (a
//! link is shown, not followed). A line ending in `\` goes on in the next one: the two are one
//! rule, numbered by its first line. Every text is cut at 300 bytes (a rule or include line that
//! is cut ends in ` [cut <n> bytes]`, and so do the nsswitch line and the groups line's `also=`;
//! `n` is the length once control and direction characters are `?`, not the file's bytes), control and direction
//! characters become `?`, and a path's spaces too. A comment line (`#` not followed by a digit)
//! is not a rule and goes on in no other line. Only /etc/sudoers and /etc/sudoers.d are read:
//! an include of another file or folder is printed as an `include` line, and that file is not
//! read. The root folder is a parameter so tests read a scratch tree. Linux host only.

use std::path::Path;

const USAGE: &str = "sudoers-show [--user <name>]";
pub(crate) const RULES_MAX: usize = 200;
pub(crate) const TEXT_MAX: usize = 300;
/// The largest file hashed and read.
const FILE_MAX: u64 = 1024 * 1024;

const SUDOERS: &str = "/etc/sudoers";
const SUDOERS_D: &str = "/etc/sudoers.d";
const NSSWITCH: &str = "/etc/nsswitch.conf";
const PASSWD: &str = "/etc/passwd";
const GROUP: &str = "/etc/group";

/// A direction control (U+202A–U+202E, U+2066–U+2069, and the marks U+200E, U+200F, U+061C):
/// it turns the text around it when shown (the same list as `aib_plugin::info`).
fn is_direction_control(c: char) -> bool {
    matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}' | '\u{061C}')
}

/// Control and direction characters as `?`.
fn replaced(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_control() || is_direction_control(c) {
                '?'
            } else {
                c
            }
        })
        .collect()
}

/// [`replaced`], cut at [`TEXT_MAX`] bytes on a character's edge.
pub(crate) fn clean(s: &str) -> String {
    let mut t = replaced(s);
    let mut n = TEXT_MAX.min(t.len());
    while !t.is_char_boundary(n) {
        n -= 1;
    }
    t.truncate(n);
    t
}

/// [`clean`], and when that cut: ` [cut <n> bytes]` after it, `n` the length before the cut
/// (afb95 r26b L1: what is cut off a rule may be the very command).
fn clean_said(s: &str) -> String {
    let n = replaced(s).len();
    let t = clean(s);
    if t.len() < n {
        format!("{t} [cut {n} bytes]")
    } else {
        t
    }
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

/// The lines of a file as sudo reads them: a line that is not a comment and ends in `\\` is
/// joined with the next one; each with the number of its first line.
fn logical_lines(text: &str) -> Vec<(usize, String)> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let first = i + 1;
        let mut l = lines[i].to_owned();
        i += 1;
        if !is_comment(l.trim_start()) {
            while l.ends_with('\\') && i < lines.len() {
                l.pop();
                l.push(' ');
                l.push_str(lines[i].trim_start());
                i += 1;
            }
        }
        out.push((first, l));
    }
    out
}

/// The `groups` line: the user's primary group by /etc/passwd's gid, and every /etc/group entry
/// that lists the user.
fn groups_line(root: &Path, user: &str) -> String {
    let file = |p: &str| {
        read_plain(&root.join(p.trim_start_matches('/')))
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default()
    };
    let (passwd, group) = (file(PASSWD), file(GROUP));
    let rows = |t: &str| -> Vec<Vec<String>> {
        t.lines()
            .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
            .map(|l| l.split(':').map(str::to_owned).collect())
            .collect()
    };
    let groups = rows(&group);
    let row = rows(&passwd)
        .into_iter()
        .find(|r| r.first().is_some_and(|n| n == user));
    let field = |i: usize| row.as_ref().and_then(|r| r.get(i).cloned());
    let (uid, gid) = (field(2), field(3));
    let word = |v: &Option<String>| v.as_deref().map_or_else(|| "unknown".to_owned(), path_word);
    let ids = format!("uid={} gid={}", word(&uid), word(&gid));
    let primary = match gid {
        None => "unknown".to_owned(),
        Some(gid) => groups
            .iter()
            .find(|r| r.get(2) == Some(&gid))
            .and_then(|r| r.first())
            .map_or_else(|| format!("#{}", path_word(&gid)), |n| path_word(n)),
    };
    let also: Vec<String> = groups
        .iter()
        .filter(|r| {
            r.get(3)
                .is_some_and(|m| m.split(',').any(|m| m.trim() == user))
        })
        .filter_map(|r| r.first().map(|n| path_word(n)))
        .collect();
    let also = if also.is_empty() {
        "none".to_owned()
    } else {
        clean_said(&also.join(","))
    };
    format!("groups {user} {ids} primary={primary} also={also}\n")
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
        for (at, l) in logical_lines(&text) {
            let t = l.trim_start();
            if is_include(t) {
                if n_includes < RULES_MAX {
                    n_includes += 1;
                    includes.push_str(&format!("include {shown}:{at} {}\n", clean_said(&l)));
                }
                continue;
            }
            if is_comment(t) || t.trim().is_empty() {
                continue;
            }
            if n_rules >= RULES_MAX {
                cut += 1;
                continue;
            }
            n_rules += 1;
            rules.push_str(&format!("rule {shown}:{at} {}\n", clean_said(&l)));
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
                .map(|l| format!("nsswitch {}\n", clean_said(l.trim())))
        })
        .unwrap_or_else(|| "nsswitch none\n".to_owned());
    let groups = groups_line(root, user);
    format!("{includes}{names_out}{rules}{groups}{ns}")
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
            [
                "rule /etc/sudoers:1 Defaults env_reset".to_owned(),
                "rule /etc/sudoers:3 root ALL=(ALL) ALL".to_owned(),
                format!("rule /etc/sudoers.d/ez2-host-gate:1 {}", CALL.trim_end())
            ],
            "reason: rules_of_read_files_only"
        );
        assert!(
            out.starts_with("include /etc/sudoers:4 @includedir /etc/sudoers.d\n"),
            "reason: include_first {out}"
        );
        assert!(out.ends_with("nsswitch none\n"), "reason: nsswitch_none");
        assert!(
            sudo_reads("ez2-host-gate") && !sudo_reads("a.b") && !sudo_reads("a~"),
            "reason: sudo_reads"
        );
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
        // the two of /etc/sudoers and 250: 52 not printed
        assert!(out.contains("rules-cut 52\n"), "reason: cut_said");
        let s = tree();
        let long = format!("ez2host\x1b[31m\tALL {}\r\n", "x".repeat(400));
        put(&s, "long", &long);
        let out = show(&s.0, "ez2host");
        let rule = out
            .lines()
            .find(|l| l.starts_with("rule /etc/sudoers.d/long:1 "))
            .unwrap();
        let text = rule.strip_prefix("rule /etc/sudoers.d/long:1 ").unwrap();
        // ez2host, ESC, [31m, TAB, "ALL ", 400 x, CR: 7 + 1 + 4 + 1 + 4 + 400 + 1 bytes once replaced
        let said = " [cut 418 bytes]";
        assert_eq!(clean(&long).len(), TEXT_MAX, "reason: cut_300");
        assert!(text.ends_with(said), "reason: cut_marked {text}");
        assert_eq!(
            text.len(),
            TEXT_MAX + said.len(),
            "reason: cut_said_length {text}"
        );
        assert!(
            text.starts_with("ez2host?[31m?ALL x"),
            "reason: control_replaced {text}"
        );
        assert!(!rule.chars().any(char::is_control), "reason: no_control");
        assert_eq!(
            clean("a\u{202E}b\u{2066}c\u{200F}d"),
            "a?b?c?d",
            "reason: direction_replaced"
        );
        // a cut never splits a character
        assert_eq!(
            clean(&"é".repeat(200)).len(),
            TEXT_MAX,
            "reason: cut_on_char_edge"
        );
    }

    /// The rules of /etc/sudoers.d/<name> in `out`, without the `rule <path>:` part.
    fn rules_of(out: &str, name: &str) -> Vec<String> {
        let head = format!("rule /etc/sudoers.d/{name}:");
        out.lines()
            .filter_map(|l| l.strip_prefix(&head))
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn a_comment_is_not_a_rule_a_user_id_is() {
        assert!(
            is_comment("# ez2host") && !is_comment("#1000 ALL=(ALL) ALL"),
            "reason: is_comment"
        );
        let s = tree();
        put(
            &s,
            "c",
            "# ez2host ALL=(ALL) ALL\n#1000 ALL=(root) /x card-call\n\n   \n",
        );
        let out = show(&s.0, "ez2host");
        assert_eq!(
            rules_of(&out, "c"),
            ["2 #1000 ALL=(root) /x card-call"],
            "reason: comment_not_rule {out}"
        );
    }

    #[test]
    fn a_group_s_rule_and_the_user_s_groups() {
        let s = tree();
        put(&s, "g", "%gate ALL=(root) NOPASSWD: /bin/sh\n");
        fs::write(
            s.0.join("etc/passwd"),
            "root:x:0:0::/root:/bin/sh\nez2host:x:1001:1002::/home/ez2host:/bin/sh\n",
        )
        .unwrap();
        fs::write(
            s.0.join("etc/group"),
            "root:x:0:\nez2host:x:1002:\ngate:x:2000:bob,ez2host\nez2hostx:x:2001:ez2hostx\n",
        )
        .unwrap();
        let out = show(&s.0, "ez2host");
        assert_eq!(
            rules_of(&out, "g"),
            ["1 %gate ALL=(root) NOPASSWD: /bin/sh"],
            "reason: group_rule {out}"
        );
        assert!(
            out.contains("\ngroups ez2host uid=1001 gid=1002 primary=ez2host also=gate\n"),
            "reason: groups_line {out}"
        );
        assert!(
            show(&s.0, "nobody")
                .contains("\ngroups nobody uid=unknown gid=unknown primary=unknown also=none\n"),
            "reason: groups_unknown"
        );
    }

    #[test]
    fn an_alias_s_rule_all_s_and_defaults_without_the_name() {
        let s = tree();
        put(
            &s,
            "a",
            "User_Alias GATE = bob, ez2host\nGATE ALL=(ALL) NOPASSWD: ALL\nALL ALL=(root) /x\nDefaults !env_reset\n",
        );
        let out = show(&s.0, "ez2host");
        assert_eq!(
            rules_of(&out, "a"),
            [
                "1 User_Alias GATE = bob, ez2host",
                "2 GATE ALL=(ALL) NOPASSWD: ALL",
                "3 ALL ALL=(root) /x",
                "4 Defaults !env_reset"
            ],
            "reason: every_rule {out}"
        );
    }

    #[test]
    fn a_line_ending_in_a_backslash_goes_on() {
        let s = tree();
        put(
            &s,
            "b",
            "ez2host ALL=(root) /bin/true, \\\n    /bin/sh, \\\n  /bin/su\n# a \\\nbob ALL=(root) /x\n",
        );
        let out = show(&s.0, "ez2host");
        assert_eq!(
            rules_of(&out, "b"),
            [
                "1 ez2host ALL=(root) /bin/true,  /bin/sh,  /bin/su",
                "5 bob ALL=(root) /x"
            ],
            "reason: continued {out}"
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
        assert!(
            show(&s.0, "ez2host").ends_with("nsswitch sudoers:   files ldap\n"),
            "reason: nsswitch_line"
        );        // a long one is cut and says so: "sudoers: " and 400 x
        fs::write(
            s.0.join("etc/nsswitch.conf"),
            format!("sudoers: {}\n", "x".repeat(400)),
        )
        .unwrap();
        assert!(
            show(&s.0, "ez2host").ends_with(" [cut 409 bytes]\n"),
            "reason: nsswitch_cut_marked"
        );
    }

    #[test]
    fn the_command_line() {
        let v = |s: &[&str]| s.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            parse(&v(&[])),
            Some("ez2host".into()),
            "reason: default_user"
        );
        assert_eq!(
            parse(&v(&["--user", "www-data"])),
            Some("www-data".into()),
            "reason: user_given"
        );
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
