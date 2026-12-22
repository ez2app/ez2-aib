// SPDX-License-Identifier: Apache-2.0
//! Reads what a report is made of, on this computer only: aibd's own version and self-check (by
//! running it), the plugin area's files, and the system's version. Nothing else is opened.
//!
//! aibd asks for the same for its page, and hands over what it has itself ([`Source`]).

use crate::{Check, Choice, Facts, Part, Plugin};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Where a report's facts come from.
#[derive(Default)]
pub struct Source<'a> {
    /// The program to ask.
    pub aibd: Option<&'a Path>,
    /// The AIB home.
    pub home: Option<&'a Path>,
    /// The plugins built into aibd, which only aibd knows.
    pub builtin: Option<&'a [aib_plugin::Manifest]>,
    /// The version of the aibd that is running, when it asks itself: its file may already be a
    /// newer one. `None`: the program is asked.
    pub version_line: Option<String>,
}

/// Now, in Unix seconds.
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Everything a report needs. A self-check the user leaves out is not run: it starts programs
/// and takes seconds.
pub fn here(from: Source, choice: &Choice, at: u64) -> Facts {
    let Source { aibd, home, .. } = from;
    let version_line = from.version_line.or_else(|| {
        let said = run(aibd?, &["--version"])?;
        said.lines().next().map(str::to_owned)
    });
    // its exit code is 1 when a row failed: that report is the one worth having
    let checks = aibd
        .filter(|_| !choice.leave_out.contains(&Part::Checks))
        .and_then(|a| run(a, &["selfcheck", "--json"]))
        .and_then(|t| checks_of(&t));
    let builtin = from.builtin.unwrap_or_default();
    let area = home
        .map(|h| plugins_in(h, &[], builtin))
        .unwrap_or_default();
    // the built-in ones are there also when the folder cannot be read, but not without a home:
    // their switches are in it
    let builtins_read = home.is_some() && from.builtin.is_some();
    Facts {
        at,
        version_line,
        system: system(),
        plugins: (area.folders_read || builtins_read).then_some(area.plugins),
        builtins_read,
        folders_read: area.folders_read,
        not_plugins: area.not_plugins,
        checks,
    }
}

/// What this account is called, wherever the system says it: the names [`crate::make`] looks for
/// in plugin names.
pub fn account_names() -> Vec<String> {
    let home = std::env::home_dir();
    let folder = home.as_deref().and_then(|h| h.file_name());
    ["USER", "LOGNAME", "USERNAME"]
        .iter()
        .filter_map(std::env::var_os)
        .chain(folder.map(Into::into))
        .map(|n| n.to_string_lossy().into_owned())
        .collect()
}

/// `aibd` beside this program. Not looked for anywhere else: a program of that name on `PATH`
/// may be another one.
pub fn aibd_beside(exe: &Path) -> Option<PathBuf> {
    let p = exe.with_file_name(if cfg!(windows) { "aibd.exe" } else { "aibd" });
    p.is_file().then_some(p)
}

/// The rows of `aibd selfcheck --json`; `None` when the text is no such list. Each row's
/// `detail` is a sentence and is not read.
pub fn checks_of(text: &str) -> Option<Vec<Check>> {
    let rows: Value = serde_json::from_str(text).ok()?;
    rows.as_array()?.iter().map(check_of).collect()
}

fn check_of(row: &Value) -> Option<Check> {
    let word = |k: &str| row.get(k).and_then(Value::as_str).map(str::to_owned);
    Some(Check {
        name: word("name")?,
        status: word("status")?,
        notes: crate::NOTES
            .iter()
            .filter_map(|k| Some(((*k).to_owned(), word(k)?)))
            .collect(),
    })
}

/// The plugin area as read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Area {
    /// The built-in ones first, then the folders.
    pub plugins: Vec<Plugin>,
    /// `false`: the folder is there and cannot be read.
    pub folders_read: bool,
    /// Folders that are no plugin.
    pub not_plugins: usize,
}

/// The plugins built into aibd (`builtin`) and those under `<home>/plugins`. `known`: the names
/// in AIB's catalog. A folder of a built-in plugin's name is not that plugin and is not run, so
/// it is neither known nor shown as one that can.
pub fn plugins_in(home: &Path, known: &[&str], builtin: &[aib_plugin::Manifest]) -> Area {
    let dir = aib_plugin::plugins_dir(home);
    let found = aib_plugin::find(&dir);
    let switches = aib_plugin::read_switches(&aib_plugin::switches_file(home));
    let on = |m| {
        let set = switches.as_ref().ok()?;
        Some(aib_plugin::switched_on(m, set))
    };
    let mut area = Area {
        plugins: Vec::new(),
        folders_read: found.is_ok(),
        not_plugins: 0,
    };
    for m in builtin {
        area.plugins.push(Plugin {
            name: m.name.clone(),
            version: m.version.clone(),
            on: on(m),
            runs: "builtin".to_owned(),
            known: true,
        });
    }
    for f in found.iter().flatten() {
        let Ok(m) = &f.manifest else {
            area.not_plugins += 1;
            continue;
        };
        let taken = builtin.iter().any(|b| b.name == m.name);
        // every command it names has to be runnable: the first that is not says why
        let folder = dir.join(&f.folder);
        let no = m.commands.iter().find_map(|c| {
            aib_plugin::runnable(m, &folder, &switches, &c.name, cfg!(windows)).err()
        });
        let runs = match no {
            _ if taken => "name_of_builtin",
            Some(no) => no.word(),
            None => "ok",
        };
        area.plugins.push(Plugin {
            name: m.name.clone(),
            version: m.version.clone(),
            on: on(m),
            runs: runs.to_owned(),
            known: !taken && known.contains(&m.name.as_str()),
        });
    }
    area
}

/// The system's name and version, by its own means.
pub fn system() -> Option<(String, Option<String>)> {
    if cfg!(target_os = "macos") {
        let v = run(Path::new("/usr/bin/sw_vers"), &["-productVersion"])?;
        return Some(("macos".to_owned(), Some(v.trim().to_owned())));
    }
    if cfg!(windows) {
        // std looks beside this program and in the system folder before PATH, never in the
        // current folder
        let said = run(Path::new("cmd.exe"), &["/d", "/c", "ver"])?;
        return Some(("windows".to_owned(), Some(windows_version(&said)?)));
    }
    let text = std::fs::read_to_string("/etc/os-release").ok()?;
    Some((os_release(&text, "ID")?, os_release(&text, "VERSION_ID")))
}

/// The number in `Microsoft Windows [Version 10.0.26100.1]`, whatever the words around it.
fn windows_version(said: &str) -> Option<String> {
    said.split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .find(|w| w.matches('.').count() >= 2)
        .map(str::to_owned)
}

fn os_release(text: &str, key: &str) -> Option<String> {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .find(|(k, _)| *k == key)
        .map(|(_, v)| v.trim().trim_matches(['"', '\'']).to_owned())
}

/// What `program` printed, whatever its exit code; `None` when it did not start or was killed.
/// Its error output is not read. The self-check has its own limits, so none is set here.
fn run(program: &Path, args: &[&str]) -> Option<String> {
    let mut c = std::process::Command::new(program);
    c.args(args).stdin(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: aibd has no console, so each child would open one on the screen
        c.creation_flags(0x0800_0000);
    }
    let out = c.output().ok()?;
    out.status.code()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rows_sentence_is_never_read() {
        let text = r#"[{"name":"config","status":"ok","detail":"data dir /Users/sam/x",
            "starter_sha256":"00","reason":"observed_clean"}]"#;
        let c = checks_of(text).expect("a list");
        assert_eq!(c.len(), 1);
        assert_eq!(
            c[0].notes,
            [("reason".to_owned(), "observed_clean".to_owned())]
        );
        assert!(!format!("{c:?}").contains("sam"), "reason: sentence_read");
    }

    #[test]
    fn what_is_no_list_of_rows_is_not_read_as_an_empty_one() {
        for t in ["", "not json", "{}", r#"[{"name":"config"}]"#] {
            assert_eq!(checks_of(t), None, "reason: {t}");
        }
    }

    #[test]
    fn the_windows_number_is_found_in_any_language() {
        for t in [
            "\r\nMicrosoft Windows [Version 10.0.26100.1]\r\n",
            "Windows [版本 10.0.26100.1]",
        ] {
            assert_eq!(
                windows_version(t).as_deref(),
                Some("10.0.26100.1"),
                "reason: {t}"
            );
        }
        assert_eq!(windows_version("nothing"), None);
    }

    #[test]
    fn os_release_is_read_by_its_exact_keys() {
        let t = "PRETTY_NAME=\"Debian 13\"\nVERSION_ID='13'\nID=debian\n";
        assert_eq!(os_release(t, "ID").as_deref(), Some("debian"));
        assert_eq!(os_release(t, "VERSION_ID").as_deref(), Some("13"));
    }

    #[test]
    fn folders_that_are_no_plugin_are_counted_and_not_named() {
        let d = tempfile::tempdir().expect("temp folder");
        let plugins = aib_plugin::plugins_dir(d.path());
        std::fs::create_dir_all(plugins.join("Customer Project")).expect("folder");
        let area = plugins_in(d.path(), &[], &[]);
        assert_eq!(
            (area.plugins, area.not_plugins),
            (Vec::new(), 1),
            "reason: not_counted"
        );
    }

    #[test]
    fn a_plugin_is_known_only_by_the_name_it_was_given_as_known() {
        let d = tempfile::tempdir().expect("temp folder");
        for n in ["ours", "theirs"] {
            plugin_on_disk(d.path(), n, &["go"], &["go"]);
        }
        let area = plugins_in(d.path(), &["ours"], &[]);
        assert_eq!(area.not_plugins, 0, "reason: plugin_not_read");
        let known: Vec<_> = area
            .plugins
            .iter()
            .map(|p| (p.name.as_str(), p.known))
            .collect();
        assert_eq!(known, [("ours", true), ("theirs", false)]);
    }

    /// A plugin of `bins`, switched on; only the ones in `good` have a file and its sum.
    fn plugin_on_disk(home: &Path, name: &str, bins: &[&str], good: &[&str]) {
        let p = aib_plugin::plugins_dir(home).join(name);
        std::fs::create_dir_all(&p).expect("folder");
        let commands: Vec<Value> = bins
            .iter()
            .map(|b| serde_json::json!({"name": b, "bin": b}))
            .collect();
        let sums: serde_json::Map<String, Value> = good
            .iter()
            .map(|b| ((*b).to_owned(), aib_plugin::sha256_hex(b"x").into()))
            .collect();
        for b in good {
            std::fs::write(aib_plugin::exe_path(&p, b, cfg!(windows)), "x").expect("program");
        }
        let m = serde_json::json!({"schema": aib_plugin::SCHEMA, "name": name,
            "version": "1.0.0", "summary": "x", "paid": false, "default": "on",
            "commands": commands, "sha256": sums});
        std::fs::write(p.join("aib-plugin.json"), m.to_string()).expect("file");
    }

    #[test]
    fn every_command_has_to_run_and_every_strange_folder_counts() {
        let d = tempfile::tempdir().expect("temp folder");
        plugin_on_disk(d.path(), "both", &["a", "b"], &["a", "b"]);
        plugin_on_disk(d.path(), "half", &["a", "b"], &["a"]);
        for n in ["one", "two"] {
            std::fs::create_dir_all(aib_plugin::plugins_dir(d.path()).join(n)).expect("folder");
        }
        let area = plugins_in(d.path(), &[], &[]);
        let runs: Vec<_> = area.plugins.iter().map(|p| p.runs.as_str()).collect();
        assert_eq!(runs, ["ok", "no_sum"], "reason: runs");
        assert_eq!(area.not_plugins, 2, "reason: count");
    }

    #[test]
    fn a_folder_of_a_builtins_name_is_not_that_plugin() {
        let d = tempfile::tempdir().expect("temp folder");
        plugin_on_disk(d.path(), "ours", &["a"], &["a"]);
        let ours = serde_json::json!({"schema": aib_plugin::SCHEMA, "name": "ours",
            "version": "2.0.0", "summary": "x", "paid": false, "default": "on"});
        let ours = aib_plugin::parse_builtin(&ours.to_string(), "ours").expect("built in");
        let got: Vec<_> = plugins_in(d.path(), &["ours"], std::slice::from_ref(&ours))
            .plugins
            .into_iter()
            .map(|p| (p.version, p.on, p.runs, p.known))
            .collect();
        let want = [
            ("2.0.0", "builtin", true),
            ("1.0.0", "name_of_builtin", false),
        ]
        .map(|(v, runs, known)| (v.to_owned(), Some(true), runs.to_owned(), known));
        assert_eq!(got, want, "reason: builtin_name");
        // the built-in ones are there also when the folder cannot be read
        let d = tempfile::tempdir().expect("temp folder");
        std::fs::write(aib_plugin::plugins_dir(d.path()), "x").expect("file");
        let area = plugins_in(d.path(), &[], &[ours]);
        assert!(!area.folders_read, "reason: folders_read");
        assert_eq!(area.plugins.len(), 1, "reason: builtins_lost");
    }

    #[test]
    fn switches_or_a_plugin_area_that_cannot_be_read_are_not_guessed() {
        let d = tempfile::tempdir().expect("temp folder");
        plugin_on_disk(d.path(), "ours", &["a"], &["a"]);
        let set = aib_plugin::switches_file(d.path());
        std::fs::create_dir_all(set.parent().expect("folder")).expect("folder");
        std::fs::write(set, "not json").expect("file");
        let p = &plugins_in(d.path(), &[], &[]).plugins[0];
        assert_eq!(p.on, None, "reason: switch_guessed");
        assert_eq!(p.runs, "switches_unread", "reason: runs");
        let d = tempfile::tempdir().expect("temp folder");
        std::fs::write(aib_plugin::plugins_dir(d.path()), "x").expect("file");
        let mut from = Source {
            home: Some(d.path()),
            ..Source::default()
        };
        let f = here(from, &Choice::default(), 7);
        assert_eq!(f.plugins, None, "reason: area_guessed");
        // aibd's own are still said, and that the folders were not read
        from = Source {
            home: Some(d.path()),
            builtin: Some(&[]),
            version_line: Some("aibd 0.2.0 linux-x86_64".into()),
            aibd: None,
        };
        let f = here(from, &Choice::default(), 7);
        assert_eq!(f.plugins, Some(Vec::new()), "reason: builtins_lost");
        assert!(
            f.builtins_read && !f.folders_read,
            "reason: which_part_unread"
        );
        assert_eq!(
            f.version_line.as_deref(),
            Some("aibd 0.2.0 linux-x86_64"),
            "reason: own_version"
        );
    }

    #[test]
    fn with_nothing_to_ask_every_part_is_unread() {
        let from = Source {
            builtin: Some(&[]),
            ..Source::default()
        };
        let f = here(from, &Choice::default(), 7);
        assert_eq!(f.at, 7, "reason: time");
        assert_eq!(
            (f.version_line, f.plugins, f.checks),
            (None, None, None),
            "reason: guessed"
        );
        assert!(!f.builtins_read && !f.folders_read, "reason: said_read");
    }

    #[test]
    fn only_an_aibd_that_is_there_is_beside_it() {
        let d = tempfile::tempdir().expect("temp folder");
        let me = d.path().join("aib-support");
        assert_eq!(aibd_beside(&me), None, "reason: none_there");
        let name = if cfg!(windows) { "aibd.exe" } else { "aibd" };
        let p = d.path().join(name);
        std::fs::create_dir(&p).expect("folder");
        assert_eq!(aibd_beside(&me), None, "reason: a_folder");
        std::fs::remove_dir(&p).expect("gone");
        std::fs::write(&p, "x").expect("file");
        assert_eq!(aibd_beside(&me), Some(p), "reason: not_found");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn this_linux_is_read_with_its_version_when_it_has_one() {
        let text = std::fs::read_to_string("/etc/os-release").expect("os-release");
        let want = os_release(&text, "ID").map(|id| (id, os_release(&text, "VERSION_ID")));
        assert!(want.is_some(), "reason: no_id");
        assert_eq!(system(), want, "reason: system");
    }
}
