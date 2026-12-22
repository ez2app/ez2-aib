//! The two tools a model of an API seat has: it may look at the seat's own folder and read a text
//! file in it. Nothing is written, nothing is run, and nothing outside of that folder is opened.
//!
//! - From the seat's folder each step down is one name in an open folder and never goes through a
//!   link, so a folder put in place of another meanwhile leads nowhere else.
//! - What was opened is what is looked at: a plain file with no second name, small enough, text.
//! - A name that begins with a dot, or that keys are usually kept under, is not there for it.
//! - What went wrong is one word of [`No`]. No path of this computer is ever in an answer: it goes
//!   to another company.

use super::chat::{Call, ARGS_MAX};
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::Path;

/// The largest file read.
const FILE_MAX: u64 = 512 * 1024;
/// The most of a file in one answer.
const GIVE_MAX: usize = 16 * 1024;
/// The most rows of a folder.
const ROWS_MAX: usize = 500;
/// The most steps down.
const DEEP: usize = 32;

/// Why there is nothing to give.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum No {
    /// No such tool.
    Tool,
    /// What was asked is not as the tool takes it.
    Args,
    /// Not a way inside the folder.
    Outside,
    /// A link, a file with a second name, or not a plain file or folder.
    Link,
    /// A name that is not shown.
    Hidden,
    TooBig,
    NotText,
    NotFound,
}

impl No {
    pub fn code(self) -> &'static str {
        match self {
            No::Tool => "no_such_tool",
            No::Args => "bad_arguments",
            No::Outside => "outside",
            No::Link => "link",
            No::Hidden => "hidden",
            No::TooBig => "too_big",
            No::NotText => "not_text",
            No::NotFound => "not_found",
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListArgs {
    #[serde(default)]
    path: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadArgs {
    path: String,
    start_line: Option<usize>,
    end_line: Option<usize>,
}

/// What `call` gives for the seat whose folder is `root`: JSON text.
pub fn give(root: &Path, call: &Call) -> String {
    match answer(root, call) {
        Ok(v) => v,
        Err(no) => json!({"error": no.code()}),
    }
    .to_string()
}

fn answer(root: &Path, call: &Call) -> Result<Value, No> {
    let args = match call.args.trim() {
        "" => "{}",
        a if a.len() <= ARGS_MAX => a,
        _ => return Err(No::Args),
    };
    match call.name.as_str() {
        "files_list" => {
            let a: ListArgs = serde_json::from_str(args).map_err(|_| No::Args)?;
            let mut rows = at::list(root, &steps(&a.path)?)?;
            rows.retain(|r| shown(&r.name).is_ok());
            rows.sort_by(|a, b| a.name.cmp(&b.name));
            let mut long = 0;
            let some: Vec<Value> = rows
                .iter()
                .take(ROWS_MAX)
                .map(|r| match r.size {
                    Some(n) => json!({"name": r.name, "bytes": n}),
                    None => json!({"name": r.name, "folder": true}),
                })
                .take_while(|r| {
                    long += r.to_string().len() + 1;
                    long <= GIVE_MAX
                })
                .collect();
            Ok(json!({"more": some.len() < rows.len(), "files": some}))
        }
        "file_read" => {
            let a: ReadArgs = serde_json::from_str(args).map_err(|_| No::Args)?;
            let way = steps(&a.path)?;
            let (name, dirs) = way.split_last().ok_or(No::Args)?;
            let text = text_of(at::read(root, dirs, name)?)?;
            lines(&text, a.start_line, a.end_line)
        }
        _ => Err(No::Tool),
    }
}

/// One entry of a folder; `size`: a file's.
struct Row {
    name: String,
    size: Option<u64>,
}

/// The way down that `path` is, one name after another.
fn steps(path: &str) -> Result<Vec<&str>, No> {
    let path = path.strip_suffix('/').unwrap_or(path);
    let path = path.strip_prefix("./").unwrap_or(path);
    if path.is_empty() || path == "." {
        return Ok(Vec::new());
    }
    let way: Vec<&str> = path.split('/').collect();
    if way.len() > DEEP {
        return Err(No::Outside);
    }
    for name in &way {
        // `..` is not one either
        if !aib_sys::winhold::name_ok(name) {
            return Err(No::Outside);
        }
        shown(name)?;
    }
    Ok(way)
}

/// Whether a name is one that is shown.
fn shown(name: &str) -> Result<(), No> {
    let low = name.to_lowercase();
    let keys = [".pem", ".key", ".p12", ".pfx", ".ppk", ".kdbx"];
    // some disks take a name with an unseen character in it for the one without
    let odd = |c| crate::skills_page::is_invisible(c) || ('\u{206A}'..='\u{206F}').contains(&c);
    if name.chars().any(odd)
        || low.starts_with('.')
        || low.starts_with("id_")
        || keys.iter().any(|k| low.ends_with(k))
    {
        return Err(No::Hidden);
    }
    Ok(())
}

fn text_of(bytes: Vec<u8>) -> Result<String, No> {
    if bytes.len() as u64 > FILE_MAX {
        return Err(No::TooBig);
    }
    String::from_utf8(bytes)
        .ok()
        .filter(|t| !t.contains('\0'))
        .ok_or(No::NotText)
}

/// The lines asked for, both ends counted from one and taken in.
fn lines(text: &str, from: Option<usize>, to: Option<usize>) -> Result<Value, No> {
    let from = from.unwrap_or(1);
    let to = to.unwrap_or(usize::MAX);
    if from == 0 || to < from {
        return Err(No::Args);
    }
    let all = text.lines().count();
    let some: Vec<&str> = text
        .split_inclusive('\n')
        .skip(from - 1)
        .take(to - from + usize::from(to < usize::MAX))
        .collect();
    let some = some.concat();
    // as it is written into the answer, where one sign can be six
    let long = |t: &str| Value::from(t).to_string().len();
    let mut max = GIVE_MAX - 128;
    let mut kept = some.clone();
    while long(&kept) > GIVE_MAX {
        kept = crate::agy_hands::truncate_head_tail(&some, max);
        max = max * 3 / 4;
    }
    Ok(json!({"text": kept, "lines": all, "cut": kept != some}))
}

/// What the system said, as one of ours.
fn why(e: &std::io::Error) -> No {
    match e.kind() {
        std::io::ErrorKind::NotFound => No::NotFound,
        _ => No::Link,
    }
}

#[cfg(unix)]
mod at {
    use super::{why, No, Row, FILE_MAX};
    use nix::dir::Dir;
    use nix::fcntl::{openat, AtFlags, OFlag};
    use nix::sys::stat::{fstatat, Mode, SFlag};
    use std::io::Read;
    use std::os::fd::{AsFd, OwnedFd};
    use std::os::unix::fs::MetadataExt;
    use std::path::Path;

    const DIR: OFlag = OFlag::O_RDONLY
        .union(OFlag::O_DIRECTORY)
        .union(OFlag::O_NOFOLLOW)
        .union(OFlag::O_CLOEXEC);

    fn down(root: &Path, way: &[&str]) -> Result<OwnedFd, No> {
        let no = |e: nix::errno::Errno| why(&e.into());
        let mut at = nix::fcntl::open(root, DIR, Mode::empty()).map_err(no)?;
        for name in way {
            at = openat(&at, *name, DIR, Mode::empty()).map_err(no)?;
        }
        Ok(at)
    }

    pub fn list(root: &Path, way: &[&str]) -> Result<Vec<Row>, No> {
        let fd = down(root, way)?;
        let again = fd.try_clone().map_err(|e| why(&e))?;
        let mut dir = Dir::from_fd(again).map_err(|e| why(&e.into()))?;
        let mut out = Vec::new();
        for e in dir.iter() {
            let e = e.map_err(|e| why(&e.into()))?;
            let Ok(name) = e.file_name().to_str() else {
                continue;
            };
            let Ok(st) = fstatat(fd.as_fd(), name, AtFlags::AT_SYMLINK_NOFOLLOW) else {
                continue;
            };
            let kind = SFlag::from_bits_truncate(st.st_mode) & SFlag::S_IFMT;
            let size = match kind {
                SFlag::S_IFREG => Some(u64::try_from(st.st_size).unwrap_or(0)),
                SFlag::S_IFDIR => None,
                _ => continue,
            };
            out.push(Row {
                name: name.to_owned(),
                size,
            });
        }
        Ok(out)
    }

    pub fn read(root: &Path, way: &[&str], name: &str) -> Result<Vec<u8>, No> {
        let at = down(root, way)?;
        // a pipe put there would make a plain open wait for ever
        let flags = OFlag::O_RDONLY | OFlag::O_NOFOLLOW | OFlag::O_CLOEXEC | OFlag::O_NONBLOCK;
        let fd = openat(&at, name, flags, Mode::empty()).map_err(|e| why(&e.into()))?;
        let f = std::fs::File::from(fd);
        let m = f.metadata().map_err(|e| why(&e))?;
        if !m.is_file() || m.nlink() != 1 {
            return Err(No::Link);
        }
        let mut b = Vec::new();
        f.take(FILE_MAX + 1)
            .read_to_end(&mut b)
            .map_err(|e| why(&e))?;
        Ok(b)
    }
}

/// The folders on the way are held open ([`aib_sys::winhold`]): nobody can put another in their
/// place until this is done. An empty one can still be made to lead elsewhere, so each entry is
/// opened under it, which looks where it really is.
#[cfg(windows)]
mod at {
    use super::{why, No, Row, FILE_MAX};
    use aib_sys::winhold::{plain_dir, plain_file, Held, READ};
    use std::io::Read;
    use std::path::Path;

    fn down(root: &Path, way: &[&str]) -> Result<Vec<Held>, No> {
        let mut held = vec![Held::root(root).map_err(|e| why(&e))?];
        for name in way {
            let next = held
                .last()
                .ok_or(No::NotFound)?
                .down(name.as_ref())
                .map_err(|e| why(&e))?;
            held.push(next);
        }
        Ok(held)
    }

    pub fn list(root: &Path, way: &[&str]) -> Result<Vec<Row>, No> {
        let held = down(root, way)?;
        let at = held.last().ok_or(No::NotFound)?;
        let mut p = root.to_path_buf();
        p.extend(way);
        let mut out = Vec::new();
        for e in std::fs::read_dir(p).map_err(|e| why(&e))? {
            let e = e.map_err(|e| why(&e))?;
            let Ok(name) = e.file_name().into_string() else {
                continue;
            };
            let Ok((_, m)) = at.entry(name.as_ref(), READ) else {
                continue;
            };
            let size = if plain_file(&m) {
                Some(m.len())
            } else if plain_dir(&m) {
                None
            } else {
                continue;
            };
            out.push(Row { name, size });
        }
        Ok(out)
    }

    pub fn read(root: &Path, way: &[&str], name: &str) -> Result<Vec<u8>, No> {
        let held = down(root, way)?;
        let at = held.last().ok_or(No::NotFound)?;
        let (f, m) = at.entry(name.as_ref(), READ).map_err(|e| why(&e))?;
        if !plain_file(&m) || aib_sys::attachfile::links(&f).map_err(|e| why(&e))? != 1 {
            return Err(No::Link);
        }
        let mut b = Vec::new();
        f.take(FILE_MAX + 1)
            .read_to_end(&mut b)
            .map_err(|e| why(&e))?;
        Ok(b)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // test code: a panic is the failure report
mod tests {
    use super::*;

    fn ask(root: &Path, name: &str, args: &Value) -> Value {
        let call = Call {
            id: "c".into(),
            name: name.into(),
            args: args.to_string(),
        };
        let said = give(root, &call);
        let here = root.to_string_lossy();
        assert!(!said.contains(&*here), "reason: path_told {said}");
        serde_json::from_str(&said).unwrap()
    }

    fn read(root: &Path, path: &str) -> Value {
        ask(root, "file_read", &json!({"path": path}))
    }

    /// A seat's folder `seat` with a neighbour's file beside it.
    fn seat() -> (tempfile::TempDir, std::path::PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap().join("seat");
        std::fs::create_dir_all(root.join("附件/深")).unwrap();
        std::fs::write(root.join("附件/a.txt"), "一\n二\n三\n").unwrap();
        std::fs::write(d.path().join("other.txt"), "不是你的").unwrap();
        (d, root)
    }

    #[test]
    fn a_text_file_and_its_lines_are_given() {
        let (_d, r) = seat();
        let all = json!({"text": "一\n二\n三\n", "lines": 3, "cut": false});
        for p in ["附件/a.txt", "./附件/a.txt"] {
            assert_eq!(read(&r, p), all, "{p}");
        }
        let some = |from: Value, to: Value| {
            let a = json!({"path": "附件/a.txt", "start_line": from, "end_line": to});
            ask(&r, "file_read", &a)
        };
        assert_eq!(some(json!(2), json!(2))["text"], "二\n");
        assert_eq!(some(json!(2), json!(null))["text"], "二\n三\n");
        assert_eq!(some(json!(null), json!(1))["text"], "一\n");
        assert_eq!(some(json!(9), json!(null))["text"], "");
        for (a, b) in [(0, 1), (3, 2)] {
            assert_eq!(some(json!(a), json!(b))["error"], "bad_arguments");
        }
        std::fs::write(r.join("long.txt"), format!("頭{}尾", "a".repeat(40_000))).unwrap();
        let v = read(&r, "long.txt");
        let t = v["text"].as_str().unwrap();
        assert!(t.len() <= GIVE_MAX && t.starts_with('頭') && t.ends_with('尾'));
        assert_eq!(v["cut"], true, "reason: cut_and_not_said");
        std::fs::write(r.join("odd.txt"), "\u{1}".repeat(16_000)).unwrap();
        let v = read(&r, "odd.txt");
        assert!(v.to_string().len() < GIVE_MAX + 100, "reason: too_long");
        assert_eq!(v["cut"], true);
    }

    #[test]
    fn a_folder_is_listed_without_what_is_not_shown() {
        let (_d, r) = seat();
        for n in [".env", "id_rsa", "a.pem", "b.md"] {
            std::fs::write(r.join(n), "x").unwrap();
        }
        assert_eq!(
            ask(&r, "files_list", &json!({})),
            json!({"files": [{"name": "b.md", "bytes": 1}, {"name": "附件", "folder": true}],
                "more": false}),
            "reason: shown"
        );
        let v = ask(&r, "files_list", &json!({"path": "附件"}));
        assert_eq!(v["files"].as_array().unwrap().len(), 2);
        assert_eq!(
            ask(&r, "files_list", &json!({"path": "無"}))["error"],
            "not_found"
        );
        for i in 0..=ROWS_MAX {
            std::fs::write(r.join(format!("附件/深/{i}")), "").unwrap();
        }
        let v = ask(&r, "files_list", &json!({"path": "附件/深"}));
        assert_eq!(v["files"].as_array().unwrap().len(), ROWS_MAX);
        assert_eq!(v["more"], true, "reason: more_not_said");
        std::fs::create_dir(r.join("寬")).unwrap();
        for i in 0..400 {
            let name = format!("寬/{i}{}", "字".repeat(70));
            std::fs::write(r.join(name), "").unwrap();
        }
        let v = ask(&r, "files_list", &json!({"path": "寬"}));
        assert!(v.to_string().len() < GIVE_MAX + 100, "reason: too_long");
        assert!(v["files"].as_array().unwrap().len() > 50 && v["more"] == true);
    }

    #[test]
    fn a_way_out_of_the_folder_is_refused() {
        let (d, r) = seat();
        let whole = d.path().join("other.txt").to_string_lossy().into_owned();
        for p in [
            "../other.txt",
            "附件/../../other.txt",
            "附件/../附件/a.txt",
            whole.as_str(),
            "/etc/hosts",
            "C:/Windows/win.ini",
            "..\\other.txt",
            "附件//a.txt",
            "附件/a.txt:more",
            "附件/a.txt.",
            "附件/a.txt ",
            "a\nb",
        ] {
            assert_eq!(read(&r, p)["error"], "outside", "reason: went_out {p}");
        }
        let deep = vec!["a"; DEEP + 1].join("/");
        assert_eq!(read(&r, &deep)["error"], "outside");
    }

    #[test]
    fn names_that_are_not_shown_are_not_read() {
        let (_d, r) = seat();
        std::fs::create_dir(r.join(".git")).unwrap();
        for p in [
            ".env",
            ".git/config",
            "附件/.x",
            "ID_ed25519",
            "a.PEM",
            "a.key",
            "a.\u{212a}ey",
            "a.p12",
            "a.pfx",
            "a.ppk",
            "a.kdbx",
            "\u{206a}.env",
            "\u{200c}.env",
        ] {
            let _ = std::fs::write(r.join(p), "x");
            assert_eq!(read(&r, p)["error"], "hidden", "reason: read_anyway {p}");
        }
    }

    #[test]
    fn only_a_small_text_file_is_given() {
        let (_d, r) = seat();
        let n = usize::try_from(FILE_MAX).unwrap();
        std::fs::write(r.join("just"), "a".repeat(n)).unwrap();
        assert_eq!(read(&r, "just")["cut"], true);
        std::fs::write(r.join("big"), "a".repeat(n + 1)).unwrap();
        assert_eq!(read(&r, "big")["error"], "too_big");
        std::fs::write(r.join("bin"), [0xff, 0xfe, 0x00]).unwrap();
        std::fs::write(r.join("nul"), "a\0b").unwrap();
        for p in ["bin", "nul"] {
            assert_eq!(read(&r, p)["error"], "not_text");
        }
        assert_eq!(read(&r, "附件")["error"], "link", "reason: a_folder_read");
        assert_eq!(read(&r, "no")["error"], "not_found");
    }

    #[test]
    fn what_is_asked_must_be_as_the_tool_takes_it() {
        let (_d, r) = seat();
        assert_eq!(
            ask(&r, "file_write", &json!({"path": "a"}))["error"],
            "no_such_tool"
        );
        for a in [
            json!({}),
            json!({"path": ""}),
            json!({"path": 1}),
            json!({"path": "附件/a.txt", "write": "x"}),
            json!({"path": "附件/a.txt", "start_line": -1}),
            json!([]),
        ] {
            assert_eq!(
                ask(&r, "file_read", &a)["error"],
                "bad_arguments",
                "reason: taken {a}"
            );
        }
        let empty = Call {
            id: "c".into(),
            name: "files_list".into(),
            args: String::new(),
        };
        assert!(give(&r, &empty).contains("附件"));
    }

    #[cfg(unix)]
    #[test]
    fn nothing_is_read_through_a_link_or_a_second_name() {
        use std::os::unix::fs::symlink;
        let (d, r) = seat();
        let other = d.path().join("other.txt");
        let third = d.path().join("third.txt");
        std::fs::write(&third, "x").unwrap();
        symlink(&third, r.join("soft")).unwrap();
        std::fs::hard_link(&other, r.join("hard")).unwrap();
        symlink(d.path(), r.join("out")).unwrap();
        for p in ["soft", "hard", "out/other.txt"] {
            assert_eq!(read(&r, p)["error"], "link", "reason: followed {p}");
        }
        let v = ask(&r, "files_list", &json!({"path": "out"}));
        assert_eq!(v["error"], "link", "reason: listed_through_a_link");
        let v = ask(&r, "files_list", &json!({})).to_string();
        assert!(!v.contains("soft") && !v.contains("out"), "{v}");
        // the seat's folder itself put elsewhere
        let moved = d.path().join("moved");
        symlink(&r, &moved).unwrap();
        assert_eq!(read(&moved, "附件/a.txt")["error"], "link");
    }

    #[cfg(unix)]
    #[test]
    #[allow(clippy::disallowed_methods)] // a test's own wait, not a timer of aibd's
    fn a_pipe_does_not_hold_it_up() {
        let (_d, r) = seat();
        nix::unistd::mkfifo(&r.join("p"), nix::sys::stat::Mode::S_IRWXU).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(read(&r, "p")["error"].clone()));
        let said = rx.recv_timeout(std::time::Duration::from_secs(5));
        assert_eq!(said.expect("reason: it_waits"), "link");
    }
}
