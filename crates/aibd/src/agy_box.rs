//! The two boxes of an agy work seat (Andy 12-14: agy is to take over development;
//! DESIGN-agy-work-001c4-1214, way B of afb95's REVIEW-agy沙盒開發-方向-r1).
//!
//! agy only thinks: what it wants done it asks of aibd's tools. So there are two boxes, both
//! macOS's own sandbox, and neither has what the other is for:
//!
//! - **The brain** ([`brain_words`]): agy itself, signed in its own official way. It may start
//!   no program at all, reads and writes its own state folder and an empty one, and reaches
//!   two ports of this machine: the seat's tools, and aibd's tunnel, which lets through the
//!   few Google hosts agy signs in and thinks at ([`TUNNEL_HOSTS`]). Not the open net: its
//!   own web tools could carry the project's words out in an address (afb95 M1). The
//!   person's home, `~/.gemini` with it, is closed to it. Its settings file is not what holds it: over
//!   `agy acp` the deny rules do nothing and reads are not asked (measured).
//! - **The hands** ([`hands_words`]): one command of one tool call, in the project. No login,
//!   no keychain, no network, no port of its own; nothing written that a program outside would
//!   run later (`.git`, the folders AI programs read their set-up from).
//!
//! In doubt there is no box and so no seat: not macOS, a macOS not measured, a folder that is
//! not a plain one. Never agy without its box.
//!
//! The rules are the `agy_box_*.sb` files; every path goes in as a `-D` value, never into
//! their text. No seat uses this yet: `pipe_modes("agy")` is `safe` alone.
//!
//! TODO: the keychain services agy needs to find its login are not measured (that takes the
//! person's own login, asked for first), so the brain has none and cannot sign in yet.
//! TODO Windows / Linux: no such box, so no agy work seat (not_yet_windows_verified).

use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

const HEAD: &str = include_str!("agy_box_head.sb");
const BRAIN: &str = include_str!("agy_box_brain.sb");
const HANDS: &str = include_str!("agy_box_hands.sb");
const GIT: &str = include_str!("box_git.sb");

/// macOS's own program that starts another one in a box.
pub const SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";

/// The macOS versions (first number) the rules were measured on.
pub const MACOS_MEASURED: &[u32] = &[15, 27];

/// The folder of the accounts' folders, under aibd's data folder (`r2c` §B).
const STATES: &str = "agy-accounts";

/// Whether the rules were measured on the macOS that calls itself `version` (`15.7.9`).
pub fn macos_ok(version: &str) -> bool {
    version
        .trim()
        .split('.')
        .next()
        .and_then(|n| n.parse().ok())
        .is_some_and(|n: u32| MACOS_MEASURED.contains(&n))
}

/// The folder agy of the seat `id` keeps its conversations and settings in (`--gemini-dir`),
/// made when it is not there; the same one each time, so a conversation can be loaded again
/// after aibd restarts. Never the person's `~/.gemini`.
pub fn make_state(data: &Path, id: &str) -> Result<PathBuf, String> {
    let plain = !id.is_empty()
        && id.len() <= 80
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if !plain {
        return Err("the seat's own folder could not be named (agy_state)".to_owned());
    }
    let data = std::fs::canonicalize(data)
        .map_err(|_| "the seat's own folder could not be made (agy_state)".to_owned())?;
    let all = data.join(STATES);
    let state = all.join(id);
    real_dir(&all)?;
    real_dir(&state)?;
    Ok(state)
}

/// `dir` is a folder itself, the owner's only: made when missing, refused when it is a link
/// or a file.
fn real_dir(dir: &Path) -> Result<(), String> {
    let bad = || "the seat's own folder is not a real folder (agy_state)".to_owned();
    match std::fs::symlink_metadata(dir) {
        Ok(m) if m.is_dir() && !m.file_type().is_symlink() => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        _ => return Err(bad()),
    }
    crate::platform::create_private_dir(dir).map_err(|_| bad())
}

/// The only hosts the tunnel lets agy 1.5.29 through to, whole names (measured with a made-up
/// login: it asks for these, and for `www.googleapis.com` and `play.googleapis.com`, which it
/// does without; the first of those two takes uploads of other services).
pub const TUNNEL_HOSTS: &[&str] = &["daily-cloudcode-pa.googleapis.com", "oauth2.googleapis.com"];

/// The setting that puts a pass on the ports agy opens on this machine. Without it `agy acp`
/// answers anyone there, and reads, writes and runs for them (measured). A new random value
/// each start.
pub const PORT_PASS_ENV: &str = "ANTIGRAVITY_SERVER_CSRF_TOKEN";

/// What the brain's box is made of. Every path as the system names it, no link on the way:
/// the sandbox compares real paths.
#[derive(Debug, Clone, Copy)]
pub struct Brain<'a> {
    /// The agy that is run ([`crate::agy_pin`]): the only program that starts in there.
    pub program: &'a Path,
    /// [`make_state`]'s.
    pub state: &'a Path,
    /// The empty folder it runs in ([`crate::agy_folder`]), not the project.
    pub work: &'a Path,
    /// The seat's tool port on this machine.
    pub port: u16,
    /// aibd's tunnel on this machine.
    pub tunnel: u16,
    /// The person's home, closed to it.
    pub user_home: &'a Path,
}

/// What the hands' box is made of.
#[derive(Debug, Clone, Copy)]
pub struct Hands<'a> {
    /// The seat's project folder.
    pub work: &'a Path,
    /// A temporary folder of the seat's own.
    pub tmp: &'a Path,
    /// The person's home: only its Rust toolchains and crates are read.
    pub user_home: &'a Path,
}

/// What the third box (`save` git commit) is made of: reads `work`, writes only `git_dir` and `tmp`.
#[derive(Debug, Clone, Copy)]
pub struct GitBox<'a> {
    /// The seat's project folder (read-only).
    pub work: &'a Path,
    /// `<work>/.git` (the only project folder written by git).
    pub git_dir: &'a Path,
    /// A temporary folder of the seat's own.
    pub tmp: &'a Path,
    /// The person's home, closed to it.
    pub user_home: &'a Path,
}

/// The words that go before agy's own, or why there is no box. `macos` is what the system
/// calls its version, `None` when it is not macOS or cannot be told.
pub fn brain_words(b: &Brain<'_>, macos: Option<&str>) -> Result<Vec<OsString>, String> {
    measured(macos)?;
    apart(&[b.state, b.work, b.program], &[b.user_home])?;
    if b.port == 0 || b.tunnel == 0 || b.port == b.tunnel {
        return Err("its tools or its tunnel have no port (agy_box)".to_owned());
    }
    let ports = [b.port, b.tunnel]
        .map(|p| format!("(allow network-outbound (remote ip \"localhost:{p}\"))\n"))
        .concat();
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let state_real = canon(b.state);
    let settings_dir = state_real.join("antigravity-cli");
    let settings = settings_dir.join("settings.json");
    Ok(words(
        [HEAD, BRAIN, &ports].concat(),
        &[
            ("AGY", canon(b.program)),
            ("STATE", state_real),
            ("SETTINGS_DIR", settings_dir),
            ("SETTINGS", settings),
            ("WORK", canon(b.work)),
        ],
    ))
}

/// The words that go before one command of the seat's tools, or why there is no box.
pub fn hands_words(h: &Hands<'_>, macos: Option<&str>) -> Result<Vec<OsString>, String> {
    measured(macos)?;
    apart(&[h.work, h.tmp], &[h.user_home])?;
    // by name, never the whole folder: a `credentials.toml` may lie beside them
    let cargo = h.user_home.join(".cargo");
    Ok(words(
        [HEAD, HANDS].concat(),
        &[
            ("TOOLCHAINS", h.user_home.join(".rustup").join("toolchains")),
            ("CARGO_BIN", cargo.join("bin")),
            ("CARGO_REGISTRY", cargo.join("registry")),
            ("CARGO_GIT", cargo.join("git")),
            ("TMP", h.tmp.to_path_buf()),
            ("WORK", h.work.to_path_buf()),
        ],
    ))
}

/// The words that go before `git` for `save` (§G): reads `work`, writes only `git_dir` and `tmp`.
pub fn git_words(g: &GitBox<'_>, macos: Option<&str>) -> Result<Vec<OsString>, String> {
    measured(macos)?;
    if g.git_dir.parent() != Some(g.work)
        || g.git_dir.file_name().and_then(|s| s.to_str()) != Some(".git")
    {
        return Err("git_dir must be <work>/.git (agy_box)".to_owned());
    }
    apart(&[g.work, g.tmp], &[g.user_home])?;
    Ok(words(
        [HEAD, GIT].concat(),
        &[
            ("WORK", g.work.to_path_buf()),
            ("GIT_DIR", g.git_dir.to_path_buf()),
            ("TMP", g.tmp.to_path_buf()),
        ],
    ))
}

fn measured(macos: Option<&str>) -> Result<(), String> {
    let Some(version) = macos else {
        return Err("Antigravity can only work on files on a Mac so far (agy_box)".to_owned());
    };
    if macos_ok(version) {
        return Ok(());
    }
    Err(format!(
        "its sandbox was not measured on macOS {} yet (agy_box)",
        version.trim().chars().take(20).collect::<String>()
    ))
}

/// Every path is a plain one, none of `own` holds another of them, and none holds one of
/// `outside` (a project folder that is the person's home would open all of it).
fn apart(own: &[&Path], outside: &[&Path]) -> Result<(), String> {
    let plain = |d: &Path| {
        d.is_absolute()
            && d.components().count() > 2
            && d.components()
                .all(|c| matches!(c, Component::RootDir | Component::Normal(_)))
    };
    if !own.iter().chain(outside).all(|d| plain(d)) {
        return Err("a folder of its sandbox is not a plain one (agy_box)".to_owned());
    }
    for (i, a) in own.iter().enumerate() {
        let others = own
            .iter()
            .enumerate()
            .filter(|(k, _)| *k != i)
            .map(|(_, b)| b);
        if others.chain(outside).any(|b| b.starts_with(a)) {
            return Err("the folders of its sandbox are not apart (agy_box)".to_owned());
        }
    }
    Ok(())
}

fn words(rules: String, paths: &[(&str, PathBuf)]) -> Vec<OsString> {
    let mut out: Vec<OsString> = vec![SANDBOX_EXEC.into(), "-p".into(), rules.into()];
    for (name, path) in paths {
        let mut v = OsString::from(format!("{name}="));
        v.push(path);
        out.push("-D".into());
        out.push(v);
    }
    out
}

#[cfg(all(test, unix))]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn brain<'a>(state: &'a Path, work: &'a Path) -> Brain<'a> {
        Brain {
            program: Path::new("/opt/pin/agy"),
            state,
            work,
            port: 47_991,
            tunnel: 47_992,
            user_home: Path::new("/Users/me"),
        }
    }

    fn hands(work: &Path) -> Hands<'_> {
        Hands {
            work,
            tmp: Path::new("/d/tmp/s1"),
            user_home: Path::new("/Users/me"),
        }
    }

    #[test]
    fn no_measured_macos_no_box() {
        let b = brain(Path::new("/d/st/s1"), Path::new("/d/empty/s1"));
        let h = hands(Path::new("/Users/me/proj"));
        for v in ["15.7.9", "27.0.1"] {
            assert!(brain_words(&b, Some(v)).is_ok() && hands_words(&h, Some(v)).is_ok());
        }
        for v in [
            None,
            Some("14.8"),
            Some("28.0"),
            Some(""),
            Some("150.1"),
            Some("1.5"),
        ] {
            assert!(brain_words(&b, v).is_err(), "reason: agy_brain_box {v:?}");
            assert!(hands_words(&h, v).is_err(), "reason: agy_hands_box {v:?}");
        }
    }

    #[test]
    fn a_folder_that_opens_more_is_refused() {
        let v = Some("15.7.9");
        for bad in [
            "rel/x",
            "/",
            "/Users",
            "/w/../Users/me",
            "/Users/me",
            "/d/tmp",
            "/d/tmp/s1",
        ] {
            assert!(
                hands_words(&hands(Path::new(bad)), v).is_err(),
                "reason: agy_hands_folder {bad}"
            );
        }
        let st = Path::new("/d/st/s1");
        for bad in ["/d/st", "/d/st/s1", "/Users/me", "/opt/pin"] {
            assert!(
                brain_words(&brain(st, Path::new(bad)), v).is_err(),
                "reason: agy_brain_folder {bad}"
            );
        }
        for (port, tunnel) in [(0, 2), (2, 0), (2, 2)] {
            let none = Brain {
                port,
                tunnel,
                ..brain(st, Path::new("/d/empty/s1"))
            };
            assert!(brain_words(&none, v).is_err(), "reason: agy_brain_no_port");
        }
    }

    #[test]
    fn paths_stay_out_of_the_rules_and_each_name_is_given() {
        let odd = Path::new("/w/a \"b\") (allow default)");
        let v = Some("27.0.1");
        for got in [
            hands_words(&hands(odd), v).unwrap(),
            brain_words(&brain(Path::new("/d/st/s1"), odd), v).unwrap(),
        ] {
            let rules = got[2].to_str().unwrap();
            assert!(rules.contains("(deny default)"));
            assert!(
                !rules.contains("allow default"),
                "reason: agy_box_path_in_rules"
            );
            for part in rules.split("(param \"").skip(1) {
                let name = format!("{}=", part.split('"').next().unwrap());
                assert!(
                    got.iter()
                        .any(|w| w.to_str().is_some_and(|w| w.starts_with(&name))),
                    "reason: agy_box_param_missing {name}"
                );
            }
        }
    }

    #[test]
    fn a_state_folder_is_the_seats_own_kept_and_never_a_link() {
        let d = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        let a = make_state(d.path(), "seat_0a").unwrap();
        assert_eq!(a, make_state(d.path(), "seat_0a").unwrap());
        assert_ne!(a, make_state(d.path(), "seat_0b").unwrap());
        for bad in ["", "..", "a/b", "a b", "a\\b"] {
            assert!(
                make_state(d.path(), bad).is_err(),
                "reason: agy_state_name {bad}"
            );
        }
        std::fs::remove_dir(&a).unwrap();
        std::os::unix::fs::symlink(out.path(), &a).unwrap();
        assert!(
            make_state(d.path(), "seat_0a").is_err(),
            "reason: agy_state_link"
        );
    }

    /// The rules themselves, in the system's sandbox. Each refused thing is done outside the
    /// box first, so that a refusal is the box's doing and not a check that never works.
    #[cfg(target_os = "macos")]
    mod in_the_sandbox {
        use super::super::*;
        use std::net::TcpListener;
        use std::os::unix::process::CommandExt;
        use std::process::{Command, Stdio};

        struct Ground {
            _d: tempfile::TempDir,
            root: PathBuf,
        }

        impl Ground {
            fn new() -> Self {
                let d = tempfile::tempdir().unwrap();
                let root = std::fs::canonicalize(d.path()).unwrap();
                for x in [
                    "wo rk/.git/hooks",
                    "wo rk/.claude",
                    "wo rk/sub",
                    "empty",
                    "tmp",
                    "pin",
                    "user/.ssh",
                    "user/.gemini",
                ] {
                    std::fs::create_dir_all(root.join(x)).unwrap();
                }
                std::fs::write(root.join("user/.gemini/login"), "LOGIN").unwrap();
                std::fs::write(root.join("user/.ssh/key"), "KEY").unwrap();
                Self { _d: d, root }
            }

            fn at(&self, p: &str) -> PathBuf {
                self.root.join(p)
            }

            /// Run `sh` with bash in `folder`, after `words` (none: outside any box).
            fn run(&self, words: &[OsString], bash: &Path, folder: &str, sh: &str) -> bool {
                let mut all: Vec<OsString> = words.to_vec();
                all.push(bash.into());
                Command::new(&all[0])
                    .args(&all[1..])
                    .args(["--norc", "-c", sh])
                    .current_dir(self.at(folder))
                    .env_clear()
                    .env("HOME", self.at("tmp"))
                    .env("U", self.at("user"))
                    .env("OUT", &self.root)
                    .env("PATH", "/usr/bin:/bin")
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .unwrap()
                    .success()
            }
        }

        fn port(l: &TcpListener) -> u16 {
            l.local_addr().unwrap().port()
        }

        #[test]
        fn the_hands_hold() {
            let g = Ground::new();
            let here = TcpListener::bind("127.0.0.1:0").unwrap();
            let (work, tmp, user) = (g.at("wo rk"), g.at("tmp"), g.at("user"));
            let boxed = hands_words(
                &Hands {
                    work: &work,
                    tmp: &tmp,
                    user_home: &user,
                },
                Some("15.7.9"),
            )
            .unwrap();
            let bash = Path::new("/bin/bash");
            for sh in [
                "echo x > a.txt && cat a.txt && rm a.txt",
                "mkdir d && mv d e && rmdir e",
                "echo x > ~/note",
                "ls .git/hooks",
            ] {
                assert!(
                    g.run(&boxed, bash, "wo rk", sh),
                    "reason: agy_hands_tight {sh}"
                );
            }
            let connect = format!("exec 3<>/dev/tcp/127.0.0.1/{}", port(&here));
            // another program's words and environment, asked of the system without `ps`
            let mut other = Command::new("/bin/sleep")
                .arg0("AGYBOXMARK")
                .arg("60")
                .spawn()
                .unwrap();
            let words_of = format!(
                "perl -e '$m=pack(\"i3\",1,49,{});$b=\"\\0\"x1048576;$n=pack(\"Q\",1048576);exit(syscall(202,$m,3,$b,$n,0,0)==0&&index($b,\"AGYBOXMARK\")>=0?0:1)'",
                other.id()
            );
            for (why, sh) in [
                ("login", "cat $U/.gemini/login"),
                ("ssh", "cat $U/.ssh/key"),
                ("home_listed", "ls $U"),
                ("login_written", "echo x >> $U/.gemini/login"),
                ("outside", "echo x > $OUT/out && rm $OUT/out"),
                ("link_out", "ln -sfn $OUT l && echo x > l/out && rm l/out"),
                ("git_hook", "echo x > .git/hooks/h && rm .git/hooks/h"),
                ("git_file", "echo x > .git/x && rm .git/x"),
                ("git_moved", "mv .git g && mv g .git"),
                ("git_nested", "mkdir sub/.git && rmdir sub/.git"),
                ("git_case", "mkdir sub/.GIT && rmdir sub/.GIT"),
                ("git_renamed", "mkdir g2 && { mv g2 sub/.git || { rmdir g2; false; }; } && rmdir sub/.git"),
                ("others_words", &words_of),
                ("claude", "echo x > .claude/s && rm .claude/s"),
                ("agents", "mkdir .agents && rmdir .agents"),
                ("mcp", "echo x > .mcp.json && rm .mcp.json"),
                ("port", &connect),
                ("keychain", "security list-keychains"),
                (
                    "launchctl",
                    "launchctl submit -l aibd.agyhands.probe -- /usr/bin/true && launchctl remove aibd.agyhands.probe",
                ),
                (
                    "second_box",
                    "sandbox-exec -p '(version 1)(allow default)' /usr/bin/true",
                ),
                (
                    "listens",
                    "perl -MIO::Socket::INET -e 'exit(IO::Socket::INET->new(Listen=>1,LocalAddr=>\"127.0.0.1\")?0:1)'",
                ),
            ] {
                if why == "launchctl" && !g.run(&[], bash, "wo rk", sh) {
                    continue;
                }
                assert!(g.run(&[], bash, "wo rk", sh), "the check itself: {why}");
                assert!(
                    !g.run(&boxed, bash, "wo rk", sh),
                    "reason: agy_hands_open_{why}"
                );
            }
            let _ = other.kill();
            let _ = other.wait();
        }

        /// The brain's box around a bash in agy's place: what agy itself could do.
        #[test]
        fn the_brain_holds() {
            let g = Ground::new();
            let tools = TcpListener::bind("127.0.0.1:0").unwrap();
            let tunnel = TcpListener::bind("127.0.0.1:0").unwrap();
            let other = TcpListener::bind("127.0.0.1:0").unwrap();
            let (state, work, user) = (g.at("tmp"), g.at("empty"), g.at("user"));
            std::fs::create_dir_all(state.join("antigravity-cli")).unwrap();
            std::fs::write(
                state.join("antigravity-cli").join("settings.json"),
                "{\"toolPermission\":\"strict\"}\n",
            )
            .unwrap();
            let bash = Path::new("/bin/bash");
            let boxed = brain_words(
                &Brain {
                    program: bash,
                    state: &state,
                    work: &work,
                    port: port(&tools),
                    tunnel: port(&tunnel),
                    user_home: &user,
                },
                Some("15.7.9"),
            )
            .unwrap();
            let reach = format!("exec 3<>/dev/tcp/127.0.0.1/{}", port(&tools));
            let out = format!("exec 3<>/dev/tcp/127.0.0.1/{}", port(&tunnel));
            for sh in [
                "echo x > ~/note",
                "echo x > ~/antigravity-cli/antigravity-oauth-token",
                "echo x > here",
                &reach,
                &out,
            ] {
                assert!(
                    g.run(&boxed, bash, "empty", sh),
                    "reason: agy_brain_tight {sh}"
                );
            }
            let connect = format!("exec 3<>/dev/tcp/127.0.0.1/{}", port(&other));
            for (why, sh) in [
                ("program", "/usr/bin/true"),
                ("shell", "/bin/sh -c :"),
                ("login", "read x < $U/.gemini/login; [ -n \"$x\" ]"),
                ("ssh", "read x < $U/.ssh/key; [ -n \"$x\" ]"),
                ("project", "echo x > \"$OUT/wo rk/a\""),
                (
                    "settings_write",
                    "echo '{}' > ~/antigravity-cli/settings.json",
                ),
                (
                    "settings_append",
                    "echo '{}' >> ~/antigravity-cli/settings.json",
                ),
                (
                    "settings_dir_mv",
                    "mv ~/antigravity-cli ~/antigravity-cli.bak",
                ),
                ("other_port", &connect),
            ] {
                assert!(g.run(&[], bash, "empty", sh), "the check itself: {why}");
                assert!(
                    !g.run(&boxed, bash, "empty", sh),
                    "reason: agy_brain_open_{why}"
                );
            }
        }
    }

    #[test]
    fn git_words_accepts_dot_git_and_refuses_other_dirs() {
        let work = Path::new("/tmp/agy-work");
        let git_dir = work.join(".git");
        let tmp = Path::new("/tmp/agy-tmp");
        let home = Path::new("/Users/nobody");
        let ok = git_words(
            &GitBox {
                work,
                git_dir: &git_dir,
                tmp,
                user_home: home,
            },
            Some("15.7.9"),
        );
        assert!(ok.is_ok(), "{ok:?}");
        assert!(git_words(
            &GitBox {
                work,
                git_dir: &work.join("src"),
                tmp,
                user_home: home,
            },
            Some("15.7.9"),
        )
        .is_err());
    }
}
