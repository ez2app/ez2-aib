// SPDX-License-Identifier: Apache-2.0
//! `site-code-list <code>` and `site-code-get <code> <plugin|theme> <slug>`: the code of a site's own
//! plugins and themes, for the AI on the owner's computer to read (IFACE-host-site-ai r1 b).
//!
//! ```text
//! code-list ok rows=<n> other=<n>
//! code <plugin|theme> <slug> <version|unknown> <yes|no> <files> <bytes>
//!
//! code-get ok
//! tree_sha256 <every file of the folder, also those not handed out>
//! files <n>            in the package
//! skipped <n>          no code or text, or a name that is not taken
//! withheld <n>         looks like it holds a secret
//! withheld-file <path>
//! bytes <n>            of the package
//! sha256 <of the package>
//! tar64 <the package, base64, on one line>
//! ```
//! Anything else is one line: `code-get absent | too_big | bad_name | changed | too_often | unread`.
//!
//! * **Read only, as the site's own user**, in the two folders of plugins and themes. The path is the
//!   host's; who asks gives a slug.
//! * **What the container prints is not believed** (afb95 M3): its tar is read with the push
//!   package's own rules, every file must have the sum listed before, and the package sent is written
//!   here, in the shape a push takes. Which files: [`crate::site_code_pick`].
//! * All or nothing: past a limit nothing is sent. At most [`PER_HOUR`] packages a site and hour.
//! * The answer is printable text, so the gate hands it on as any other.
//!
//! Linux host only; nothing here is for Windows.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use base64::Engine as _;
use sha2::{Digest, Sha256};

use crate::site_code_pick as pick;
use crate::site_push_host::{self as push, FILES_SH};
use crate::site_push_run::{printed, sums};
use crate::site_push_tar as tar;

/// The most of one file that is handed out.
const FILE_MAX: u64 = 2 * 1024 * 1024;
/// Packages of one site in an hour (afb95).
const PER_HOUR: usize = 20;
/// What a listing may be: some 60000 files with ordinary names.
const LIST_MAX: usize = 16 * 1024 * 1024;
const LIST_SECS: u64 = 120;
const TAR_SECS: u64 = 300;

/// Every entry below `$2` in `$1`: type, links, size, name, NUL after each.
const ENTRIES_SH: &str = r#"cd "$1" || exit 4; exec find "$2" -printf '%y %n %s %p\0'"#;
/// The named entries of `$1` as a tar, names on standard input, NUL after each.
const TAR_SH: &str =
    r#"cd "$1" || exit 4; exec tar -c --format=ustar --no-recursion --null -T - -f -"#;
/// Each folder of plugins and themes: kind, name, version as its own file says it, files, bytes;
/// NUL after each. A link is not a folder here.
const FOLDERS_SH: &str = r#"cd "$1" || exit 4
for k in plugin theme; do
  [ -d "${k}s" ] || continue
  for d in "${k}s"/*/; do
    d="${d%/}"; [ -d "$d" ] && [ ! -L "$d" ] || continue
    v=
    if [ $k = theme ]; then set -- "$d/style.css"; else set -- "$d"/*.php; fi
    for f in "$@"; do
      [ -f "$f" ] && [ ! -L "$f" ] || continue
      h=$(head -c 8192 -- "$f" | tr -d '\000\r')
      printf '%s\n' "$h" | grep -qiE "^[[:space:]/*#@]*$k name:" || continue
      v=$(printf '%s\n' "$h" | sed -nE 's/^[[:space:]\/*#@]*[Vv]ersion:[[:space:]]*([^[:space:]]*).*/\1/p' | head -n 1)
      break
    done
    n=$(find "$d" -type f -printf '%s\n' | awk '{b+=$1} END {printf "%d %.0f", NR, b}') || exit 5
    printf '%s\0%s\0%s\0%s\0' $k "${d#*/}" "$v" "$n"
  done
done"#;

/// One thing asked of a site's code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask<'a> {
    List,
    Get { kind: &'a str, slug: &'a str },
}

impl<'a> Ask<'a> {
    /// A folder of the two, by a name a push takes.
    pub fn get(kind: &'a str, slug: &'a str) -> Option<Self> {
        (matches!(kind, "plugin" | "theme")
            && aib_cloud_host::site_operation_proof::slug_ok(slug)
            // not one that reads as an option
            && !slug.starts_with('-'))
        .then_some(Ask::Get { kind, slug })
    }
}

/// Why there is no package.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum No {
    Absent,
    TooBig,
    BadName,
    Changed,
    TooOften,
    Unread,
}

impl No {
    fn word(self) -> &'static str {
        match self {
            No::Absent => "absent",
            No::TooBig => "too_big",
            No::BadName => "bad_name",
            No::Changed => "changed",
            No::TooOften => "too_often",
            No::Unread => "unread",
        }
    }
}

/// A step in the site's container, as the site's user: the words, what it reads, the most it may
/// print, its seconds. `Err`: it failed, or printed more.
type Step<'a> = &'a mut dyn FnMut(&[&str], &[u8], usize, u64) -> Result<Vec<u8>, ()>;

fn hex(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

/// One file as the container lists it.
struct Listed {
    path: String,
    size: u64,
    links: u64,
}

/// The regular files of a listing; `None` when it is not one [`ENTRIES_SH`] prints.
fn listed(out: &[u8]) -> Option<Vec<Listed>> {
    let mut v = Vec::new();
    for rec in out.strip_suffix(b"\0")?.split(|b| *b == 0) {
        let rec = std::str::from_utf8(rec).ok()?;
        let [kind, links, size, path] = rec.splitn(4, ' ').collect::<Vec<_>>()[..] else {
            return None;
        };
        if kind == "f" {
            v.push(Listed {
                path: path.to_owned(),
                size: size.parse().ok()?,
                links: links.parse().ok()?,
            });
        }
    }
    Some(v)
}

/// The folders above `paths` and the paths, each once, in order: folders with a `/` at the end.
fn with_folders<'a>(paths: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut all = std::collections::BTreeSet::new();
    for p in paths {
        all.extend(p.match_indices('/').map(|(i, _)| p[..=i].to_owned()));
        all.insert(p.to_owned());
    }
    all.into_iter().collect()
}

/// What is handed out of one folder.
#[derive(Debug, PartialEq, Eq)]
struct Package {
    tree: String,
    files: usize,
    skipped: usize,
    withheld: Vec<String>,
    tar: Vec<u8>,
}

/// The package of `<dir>/<slug>`.
fn get(dir: &str, slug: &str, step: Step) -> Result<Package, No> {
    let sh = |script| ["sh", "-c", script, "sh", dir, slug];
    let out = step(&sh(FILES_SH), b"", LIST_MAX, LIST_SECS).map_err(|()| No::Unread)?;
    if out == b"ABSENT" {
        return Err(No::Absent);
    }
    let all = sums(&out, slug).map_err(|_| No::BadName)?;
    let tree = hex(&printed(&all));
    let out = step(&sh(ENTRIES_SH), b"", LIST_MAX, LIST_SECS).map_err(|()| No::Unread)?;
    let list = listed(&out).ok_or(No::BadName)?;
    let sum_of: BTreeMap<&str, &str> = all.iter().map(|(n, s)| (&**n, &**s)).collect();
    if list.len() != all.len() || !list.iter().all(|l| sum_of.contains_key(&*l.path)) {
        return Err(No::Changed);
    }
    let twins = pick::twins(list.iter().map(|l| &*l.path));
    let take: Vec<&Listed> = list
        .iter()
        .filter(|l| {
            l.links == 1
                && pick::by_name(&l.path)
                && !pick::has_twin(&l.path, &twins)
                && tar::takes(&l.path, slug)
        })
        .collect();
    let bytes = take.iter().fold(0u64, |n, l| n.saturating_add(l.size));
    if take.len() > tar::MAX_FILES
        || bytes > tar::MAX_BYTES
        || take.iter().any(|l| l.size > FILE_MAX)
    {
        return Err(No::TooBig);
    }
    let mut p = Package {
        tree,
        files: 0,
        skipped: list.len() - take.len(),
        withheld: Vec::new(),
        tar: Vec::new(),
    };
    let asked: std::collections::BTreeSet<&str> = take.iter().map(|l| &*l.path).collect();
    // a folder of pictures alone is an empty package, not an error
    let mut raw = Vec::new();
    if !take.is_empty() {
        let names = with_folders(asked.iter().copied());
        // a header and padding for each, and the record at the end, beside the files' own bytes
        let room = bytes + 1024 * (names.len() as u64 + 64);
        let names = names.join("\0") + "\0";
        let room = usize::try_from(room).map_err(|_| No::TooBig)?;
        let ask = ["sh", "-c", TAR_SH, "sh", dir];
        raw = step(&ask, names.as_bytes(), room, TAR_SECS).map_err(|()| No::Unread)?;
    }
    let mut keep: BTreeMap<String, &[u8]> = BTreeMap::new();
    if !raw.is_empty() {
        let read = tar::read(&raw, slug).map_err(|_| No::Changed)?;
        for e in read.entries.iter().filter(|e| !e.dir) {
            let body = &raw[e.start..e.start + e.len];
            // what was listed, and nothing that was not asked for
            if !asked.contains(&*e.path) || sum_of.get(&*e.path) != Some(&&*hex(body)) {
                return Err(No::Changed);
            }
            if pick::holds_secret(body) {
                p.withheld.push(e.path.clone());
            } else {
                keep.insert(e.path.clone(), body);
            }
        }
    }
    if keep.len() + p.withheld.len() != take.len() {
        return Err(No::Changed);
    }
    p.files = keep.len();
    p.withheld.sort();
    let mut names = with_folders(keep.keys().map(String::as_str));
    if names.is_empty() {
        names.push(format!("{slug}/"));
    }
    let items = names
        .iter()
        .map(|n| (&**n, keep.get(n).copied().unwrap_or(b"")));
    p.tar = tar::write(items).ok_or(No::BadName)?;
    Ok(p)
}

fn package_text(p: &Package) -> String {
    let mut out = format!(
        "code-get ok\ntree_sha256 {}\nfiles {}\nskipped {}\nwithheld {}\n",
        p.tree,
        p.files,
        p.skipped,
        p.withheld.len()
    );
    for w in &p.withheld {
        out.push_str(&format!("withheld-file {w}\n"));
    }
    out.push_str(&format!(
        "bytes {}\nsha256 {}\ntar64 ",
        p.tar.len(),
        hex(&p.tar)
    ));
    base64::engine::general_purpose::STANDARD.encode_string(&p.tar, &mut out);
    out.push('\n');
    out
}

/// A version as the site's own file says it: 20 of letters, digits, `.`, `+`, `-` at most.
fn version(v: &str) -> &str {
    let ok = (1..=20).contains(&v.len())
        && v.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".+-".contains(&b));
    if ok {
        v
    } else {
        "unknown"
    }
}

/// The folders, told which are in use. `None` when the container printed something else.
fn list_text(out: &[u8], active: &dyn Fn(&str, &str) -> bool) -> Option<String> {
    let text = String::from_utf8_lossy(out);
    let words: Vec<&str> = match text.strip_suffix('\0') {
        Some(t) => t.split('\0').collect(),
        None if text.is_empty() => Vec::new(),
        None => return None,
    };
    let (mut rows, mut other) = (Vec::new(), 0);
    if !words.len().is_multiple_of(4) {
        return None;
    }
    for w in words.chunks(4) {
        let (kind, slug) = (w[0], w[1]);
        let (files, bytes) = w[3].split_once(' ')?;
        let (files, bytes): (u64, u64) = (files.parse().ok()?, bytes.parse().ok()?);
        // a name a push does not take could not be brought back
        if Ask::get(kind, slug).is_none() {
            other += 1;
            continue;
        }
        let on = if active(kind, slug) { "yes" } else { "no" };
        let v = version(w[2]);
        rows.push(format!("code {kind} {slug} {v} {on} {files} {bytes}\n"));
    }
    rows.sort();
    let head = format!("code-list ok rows={} other={other}\n", rows.len());
    Some(head + &rows.concat())
}

/// What WordPress says is in use: `active_plugins` (a JSON list, or an object once one was
/// removed) and the theme with its parent.
fn in_use(plugins: &[u8], themes: [&[u8]; 2]) -> Option<(Vec<String>, Vec<String>)> {
    let v: serde_json::Value = serde_json::from_slice(plugins).ok()?;
    let files: Vec<&serde_json::Value> = match &v {
        serde_json::Value::Array(a) => a.iter().collect(),
        serde_json::Value::Object(o) => o.values().collect(),
        _ => return None,
    };
    let slugs = files
        .iter()
        .filter_map(|f| f.as_str()?.split_once('/').map(|(slug, _)| slug.to_owned()))
        .collect();
    let mut t = Vec::new();
    for b in themes {
        t.push(std::str::from_utf8(b).ok()?.trim().to_owned());
    }
    Some((slugs, t))
}

/// How one option of the site is read: without loading a plugin or a theme.
const OPTION: [&str; 7] = [
    "env",
    "WP_CLI_CONFIG_PATH=/dev/null",
    "WP_CLI_PACKAGES_DIR=/nonexistent",
    push::WP_CLI,
    "--skip-packages",
    "--skip-plugins",
    "--skip-themes",
];

fn list(root: &str, step: Step) -> Result<String, No> {
    let content = format!("{root}/wp-content");
    let ask = ["sh", "-c", FOLDERS_SH, "sh", &content];
    let out = step(&ask, b"", LIST_MAX, LIST_SECS).map_err(|()| No::Unread)?;
    let path = format!("--path={root}");
    let mut opt = |name: &str, json: bool| {
        let mut a = OPTION.to_vec();
        a.extend([&*path, "option", "get", name]);
        if json {
            a.push("--format=json");
        }
        step(&a, b"", 256 * 1024, LIST_SECS).map_err(|()| No::Unread)
    };
    let plugins = opt("active_plugins", true)?;
    let (sheet, template) = (opt("stylesheet", false)?, opt("template", false)?);
    let (p, t) = in_use(&plugins, [&sheet, &template]).ok_or(No::Unread)?;
    let active = |kind: &str, slug: &str| {
        let l = if kind == "theme" { &t } else { &p };
        l.iter().any(|s| s == slug)
    };
    list_text(&out, &active).ok_or(No::Unread)
}

/// One more package of the site in this hour, or not. Root's own folder, one file a site.
fn counted(dir: &Path, code: &str, now: u64) -> Result<(), No> {
    use std::os::unix::fs::DirBuilderExt;
    let made = match std::fs::symlink_metadata(dir) {
        Ok(m) => m.is_dir(),
        Err(_) => std::fs::DirBuilder::new().mode(0o700).create(dir).is_ok(),
    };
    if !made {
        return Err(No::Unread);
    }
    let _lock = crate::site_operation_worker::take_lock(&dir.join(".lock")).ok_or(No::Unread)?;
    let text = match std::fs::read_to_string(dir.join(code)) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(_) => return Err(No::Unread),
    };
    let mut kept = Vec::new();
    for l in text.lines() {
        let t: u64 = l.parse().map_err(|_| No::Unread)?;
        if now.saturating_sub(t) < 3600 {
            kept.push(t);
        }
    }
    if kept.len() >= PER_HOUR {
        return Err(No::TooOften);
    }
    kept.push(now);
    let text: String = kept.iter().map(|t| format!("{t}\n")).collect();
    crate::site_operation_worker::replace(dir, code, &text, 0o600).map_err(|_| No::Unread)
}

/// The count's folder.
const COUNTS: &str = "/var/lib/aib-cloud/site-code";

/// What is asked of the code of the site `site`, whose code of 8 is `code`.
pub fn run(site: &str, code: &str, ask: Ask, now: u64) -> (String, u8) {
    let word = match ask {
        Ask::List => "code-list",
        Ask::Get { .. } => "code-get",
    };
    let done = crate::quarantinecmd::load_spec(site, crate::sitecreatecmd::RECORDS)
        .map_err(|_| No::Unread)
        .and_then(|spec| {
            if !crate::customercmd::may_enter(spec.ct) {
                return Err(No::Unread);
            }
            let mut step = |cmd: &[&str], input: &[u8], max: usize, secs: u64| {
                let a = push::in_site(spec.ct, site, cmd);
                let mut c = push::command(&a);
                let t = Duration::from_secs(secs);
                match crate::probe::run_bytes_input(&mut c, t, max, input) {
                    Ok((out, false)) => Ok(out),
                    _ => Err(()),
                }
            };
            let root = format!("/var/www/{site}");
            match ask {
                Ask::List => list(&root, &mut step),
                Ask::Get { kind, slug } => {
                    counted(Path::new(COUNTS), code, now)?;
                    let dir = format!("{root}/wp-content/{kind}s");
                    get(&dir, slug, &mut step).map(|p| package_text(&p))
                }
            }
        });
    match done {
        Ok(text) => (text, 0),
        Err(no) => {
            let rc = if no == No::Unread { 3 } else { 2 };
            (format!("{word} {}\n", no.word()), rc)
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::process::Command;

    /// A folder of plugins of the test's own, read by the scripts themselves.
    struct Site(PathBuf);

    // the tests that read a folder need GNU find and tar
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    impl Site {
        fn new(name: &str) -> Site {
            let d = std::env::temp_dir().join(format!("aib-code-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&d);
            let s = Site(d);
            s.put(
                "foo/foo.php",
                "<?php\n/*\n * Plugin Name: Foo\n * Version: 1.2.3-b4\n */\n",
            );
            s.put("foo/inc/a.js", "let a = 1;");
            s.put("foo/img/logo.png", "png");
            s
        }

        fn put(&self, name: &str, body: &str) {
            let p = self.0.join("plugins").join(name);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, body).unwrap();
        }

        fn dir(&self) -> String {
            self.0.join("plugins").to_str().unwrap().to_owned()
        }

        /// As [`run`]'s step, here.
        fn step(cmd: &[&str], input: &[u8], max: usize, secs: u64) -> Result<Vec<u8>, ()> {
            let mut c = Command::new(cmd[0]);
            c.args(&cmd[1..]).env("LC_ALL", "C");
            match crate::probe::run_bytes_input(&mut c, Duration::from_secs(secs), max, input) {
                Ok((out, false)) => Ok(out),
                _ => Err(()),
            }
        }

        fn get(&self) -> Result<Package, No> {
            get(&self.dir(), "foo", &mut Self::step)
        }
    }

    impl Drop for Site {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    fn names(p: &Package) -> Vec<String> {
        let r = tar::read(&p.tar, "foo").unwrap();
        let files = r.entries.iter().filter(|e| !e.dir);
        files.map(|e| e.path.clone()).collect()
    }

    /// GNU find and tar, as in the container.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_code_comes_in_a_package_a_push_takes() {
        let s = Site::new("good");
        let p = s.get().unwrap();
        assert_eq!(names(&p), ["foo/foo.php", "foo/inc/a.js"]);
        assert_eq!((p.files, p.skipped, p.withheld.len()), (2, 1, 0));
        let r = tar::read(&p.tar, "foo").unwrap();
        let a = r.entries.iter().find(|e| e.path == "foo/inc/a.js").unwrap();
        assert_eq!(&p.tar[a.start..a.start + a.len], b"let a = 1;");
        assert_eq!(s.get().unwrap(), p, "reason: the same again");
        // a picture is not in the package, and is in the tree's sum
        s.put("foo/img/logo.png", "other");
        let q = s.get().unwrap();
        assert!(q.tar == p.tar && q.tree != p.tree, "reason: tree_is_all");
        let gone = get(&s.dir(), "bar", &mut Site::step);
        assert_eq!(gone, Err(No::Absent));
        // only pictures: a package with nothing in it
        s.put("bar/a.png", "x");
        let b = get(&s.dir(), "bar", &mut Site::step).unwrap();
        assert_eq!((b.files, b.skipped), (0, 1));
        assert_eq!(tar::read(&b.tar, "bar").unwrap().files, 0);
    }

    /// afb95 M1: the whole file stays, is named, and counts in the tree's sum.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_file_with_a_secret_is_named_and_not_sent() {
        let s = Site::new("secret");
        let v = "q8Zr2Lm9Xc4Tn7Vb";
        s.put(
            "foo/inc/mail.php",
            &format!("<?php $smtp_password = '{v}';"),
        );
        let p = s.get().unwrap();
        assert_eq!(
            p.withheld,
            ["foo/inc/mail.php"],
            "reason: secret_not_withheld"
        );
        assert_eq!(names(&p), ["foo/foo.php", "foo/inc/a.js"]);
        assert!(!String::from_utf8_lossy(&p.tar).contains(v));
        let t = package_text(&p);
        assert!(t.contains("\nwithheld 1\nwithheld-file foo/inc/mail.php\nbytes "));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn links_and_second_names_are_left_out() {
        let s = Site::new("links");
        let d = s.0.join("plugins/foo");
        fs::write(s.0.join("outside.php"), "<?php // outside").unwrap();
        std::os::unix::fs::symlink(s.0.join("outside.php"), d.join("soft.php")).unwrap();
        fs::hard_link(s.0.join("outside.php"), d.join("hard.php")).unwrap();
        std::os::unix::fs::symlink(&s.0, d.join("up")).unwrap();
        s.put("foo/README.md", "a");
        s.put("foo/readme.md", "b");
        let p = s.get().unwrap();
        assert_eq!(
            names(&p),
            ["foo/foo.php", "foo/inc/a.js"],
            "reason: second_name_sent"
        );
        // the folder itself a link: nothing of where it points
        std::os::unix::fs::symlink(&d, s.0.join("plugins/bar")).unwrap();
        let r = get(&s.dir(), "bar", &mut Site::step);
        assert_eq!(r, Err(No::Unread));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn past_a_limit_nothing_is_sent() {
        let s = Site::new("big");
        let max = usize::try_from(FILE_MAX).unwrap();
        s.put("foo/big.js", &"a".repeat(max));
        assert_eq!(s.get().unwrap().files, 3);
        s.put("foo/big.js", &"a".repeat(max + 1));
        assert_eq!(s.get(), Err(No::TooBig), "reason: past_limit_sent");
        // a picture of that size is no matter
        fs::rename(
            s.0.join("plugins/foo/big.js"),
            s.0.join("plugins/foo/big.png"),
        )
        .unwrap();
        assert_eq!(s.get().unwrap().files, 2);
    }

    /// afb95 M3: the container answers; what it says later must be what it said first.
    #[test]
    fn a_tar_that_is_not_what_was_listed_is_refused() {
        let body = b"<?php // a";
        let list = printed(&[("foo/a.php".to_owned(), hex(body))]);
        let entries = b"d 2 4096 foo\0f 1 10 foo/a.php\0".to_vec();
        let said = |items: &[(&str, &[u8])], entries: &[u8]| {
            let t = tar::write(items.iter().copied()).unwrap();
            let mut answers = vec![t, entries.to_vec(), list.clone()];
            get("/x", "foo", &mut |_, _, _, _| answers.pop().ok_or(()))
        };
        let good: [(&str, &[u8]); 2] = [("foo/", b""), ("foo/a.php", body)];
        assert_eq!(said(&good, &entries).unwrap().files, 1);
        let other: [(&str, &[u8]); 2] = [("foo/", b""), ("foo/a.php", b"<?php // b")];
        let more: [(&str, &[u8]); 3] = [good[0], good[1], ("foo/b.php", body)];
        for (what, items) in [
            ("bytes", &other[..]),
            ("one_more", &more[..]),
            ("one_less", &good[..1]),
        ] {
            assert_eq!(said(items, &entries), Err(No::Changed), "reason: {what}");
        }
        let two = b"f 1 10 foo/a.php\0f 1 10 foo/b.php\0";
        assert_eq!(said(&good, two), Err(No::Changed), "reason: listing");
        assert_eq!(said(&good, b"f 1 foo"), Err(No::BadName), "reason: shape");
    }

    #[test]
    fn the_answer_reads_back_as_the_package() {
        let p = Package {
            tree: "ab".into(),
            files: 1,
            skipped: 2,
            withheld: Vec::new(),
            tar: vec![0, 255, 10],
        };
        let sum = hex(&p.tar);
        assert_eq!(
            package_text(&p),
            format!("code-get ok\ntree_sha256 ab\nfiles 1\nskipped 2\nwithheld 0\nbytes 3\nsha256 {sum}\ntar64 AP8K\n")
        );
    }

    /// The script itself: the version out of the plugin's own file, a link left out.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_folders_with_their_versions() {
        let s = Site::new("list");
        s.put("Big_Name/x.php", "<?php");
        s.put(
            "bar/bar.php",
            "<?php /* Plugin Name: Bar\nVersion: <b>9</b> */",
        );
        s.put("hello.php", "<?php /* Plugin Name: Hello */");
        let t = s.0.join("themes/shop");
        fs::create_dir_all(&t).unwrap();
        fs::write(
            t.join("style.css"),
            "/*\nTheme Name: Shop\nVersion: 2.0\n*/",
        )
        .unwrap();
        std::os::unix::fs::symlink(&t, s.0.join("themes/linked")).unwrap();
        let content = s.0.to_str().unwrap().to_owned();
        let mut step = |cmd: &[&str], i: &[u8], max: usize, secs: u64| {
            if cmd[0] == "sh" {
                assert_eq!(cmd[4], "/r/wp-content");
                return Site::step(&["sh", "-c", FOLDERS_SH, "sh", &content], i, max, secs);
            }
            Ok(match cmd[10] {
                "active_plugins" => br#"{"1":"foo/foo.php","3":"hello.php"}"#.to_vec(),
                _ => b"shop\n".to_vec(),
            })
        };
        let css = fs::metadata(t.join("style.css")).unwrap().len();
        let bar = fs::metadata(s.0.join("plugins/bar/bar.php")).unwrap().len();
        let php = fs::metadata(s.0.join("plugins/foo/foo.php")).unwrap().len();
        assert_eq!(
            list("/r", &mut step).unwrap(),
            format!(
                "code-list ok rows=3 other=1\n\
                 code plugin bar unknown no 1 {bar}\n\
                 code plugin foo 1.2.3-b4 yes 3 {}\n\
                 code theme shop 2.0 yes 1 {css}\n",
                php + 13
            ),
            "reason: version_not_read"
        );
    }

    #[test]
    fn a_list_that_is_cut_or_unread_is_not_a_short_one() {
        let no = |_: &str, _: &str| false;
        assert_eq!(
            list_text(b"", &no).unwrap(),
            "code-list ok rows=0 other=0\n"
        );
        for bad in [
            &b"plugin\0foo\0"[..],
            b"plugin\0foo\x001\x003 4",
            b"a\0b\0c\0d\0",
        ] {
            assert_eq!(list_text(bad, &no), None, "reason: {bad:?}");
        }
        assert_eq!(in_use(b"false", [b"a", b"b"]), None);
        let mut broken = |cmd: &[&str], _: &[u8], _: usize, _: u64| {
            if cmd[0] == "sh" {
                Ok(Vec::new())
            } else {
                Err(())
            }
        };
        assert_eq!(list("/r", &mut broken), Err(No::Unread));
    }

    #[test]
    fn twenty_packages_an_hour() {
        let s = Site::new("rate");
        let d = s.0.join("counts");
        for i in 0..20 {
            assert_eq!(counted(&d, "abcd2345", 1000 + i), Ok(()), "reason: {i}");
        }
        assert_eq!(counted(&d, "abcd2345", 1020), Err(No::TooOften));
        assert_eq!(
            counted(&d, "qrst6723", 1020),
            Ok(()),
            "reason: another site"
        );
        assert_eq!(counted(&d, "abcd2345", 4600), Ok(()), "reason: an hour on");
        assert_eq!(counted(&d, "abcd2345", 4600), Err(No::TooOften));
        fs::write(d.join("abcd2345"), "junk\n").unwrap();
        assert_eq!(counted(&d, "abcd2345", 9999), Err(No::Unread));
    }
}
