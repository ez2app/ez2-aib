//! The last look before a site seat's program starts: every word it is started with is one the owner's
//! grant stands for ([`crate::site_bind::RIGHTS`]: the version and its words are one row). What joins
//! the settings on the way (the folders it may not read, the status line's hook, an account's key
//! helper) is held against aibd's own again here, so nothing else comes in with it.

use crate::site_bind::Rights;
use serde_json::Value;
use std::path::Path;

/// The words are not the ones of the rights' version.
pub const ARGS: &str = "site_start_args";

/// What a word of a start is followed by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Takes {
    Nothing,
    Exactly(&'static str),
    /// Tools of the row, none twice; fewer is less.
    Tools,
    /// The row's settings and what aibd adds to them.
    Settings,
    /// aibd's own file for this conversation.
    TalkFile,
    /// aibd's own file with the mode's words and the persona's.
    PromptFile,
    /// The conversation's id: exactly one word of the row takes it.
    Id,
    /// A model's name; the one word that may be left out.
    Model,
}

/// What aibd itself put in the words of this very start.
struct Own<'a> {
    private: &'a Path,
    /// Folders that must be among those it may not read.
    deny: Vec<String>,
    hooks: Value,
    key_helper: Option<String>,
}

/// A word as it may be written down: its name only.
fn name(w: &str) -> String {
    w.split('=').next().unwrap_or(w).chars().take(40).collect()
}

/// Why these are not the words of `row`; `argv[0]` is the program, looked at elsewhere.
fn refusal(row: &Rights, argv: &[String], own: &Own) -> Option<String> {
    let mut seen: Vec<(&str, Takes, &str)> = Vec::new();
    let mut words = argv.iter().skip(1);
    while let Some(w) = words.next() {
        let Some((flag, takes)) = row.start.iter().find(|(f, _)| f == w) else {
            return Some(format!("unknown:{}", name(w)));
        };
        if seen.iter().any(|s| s.0 == *flag) {
            return Some(format!("twice:{flag}"));
        }
        let value = match takes {
            Takes::Nothing => "",
            _ => match words.next() {
                Some(v) => v.as_str(),
                None => return Some(format!("no_value:{flag}")),
            },
        };
        seen.push((*flag, *takes, value));
    }
    let optional = |t: &Takes| matches!(t, Takes::Id | Takes::Model);
    let missing = |f: &str| !seen.iter().any(|s| s.0 == f);
    if let Some((f, _)) = row.start.iter().find(|(f, t)| !optional(t) && missing(f)) {
        return Some(format!("missing:{f}"));
    }
    let ids: Vec<&str> = seen
        .iter()
        .filter(|s| s.1 == Takes::Id)
        .map(|s| s.2)
        .collect();
    let [id] = ids.as_slice() else {
        return Some("conversation".to_owned());
    };
    seen.iter()
        .find(|(_, takes, v)| {
            let ok = match takes {
                Takes::Nothing => true,
                Takes::Exactly(x) => v == x,
                Takes::Tools => tools_ok(v, row.tools),
                Takes::Settings => settings_ok(v, row.settings, own),
                Takes::TalkFile => {
                    Path::new(v) == crate::seats::talk_config_path(own.private, id).as_path()
                }
                Takes::PromptFile => prompt_ok(Path::new(v), own.private),
                Takes::Id => aib_seatopen::uuid_shape(v),
                Takes::Model => aib_seatopen::model_shape(v),
            };
            !ok
        })
        .map(|s| format!("value:{}", s.0))
}

fn tools_ok(v: &str, row: &[&str]) -> bool {
    let all: Vec<&str> = v.split(',').collect();
    all.iter()
        .enumerate()
        .all(|(i, t)| row.contains(t) && !all[..i].contains(t))
}

fn prompt_ok(p: &Path, private: &Path) -> bool {
    p.parent() == Some(private)
        && p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("work-prompt-") && n.ends_with(".md"))
}

/// The list of folders not to read, taken out of the settings.
fn deny_of(v: &mut Value) -> Option<Vec<String>> {
    v.pointer_mut("/sandbox/filesystem/denyRead")?
        .take()
        .as_array()?
        .iter()
        .map(|x| x.as_str().map(str::to_owned))
        .collect()
}

/// The row's settings to the letter, but for three things: more folders it may not read, aibd's own
/// hook, the key helper of the account this seat is on.
fn settings_ok(text: &str, base: &str, own: &Own) -> bool {
    let read = |t: &str| serde_json::from_str::<Value>(t).ok();
    let (Some(mut now), Some(mut base)) = (read(text), read(base)) else {
        return false;
    };
    let Some(o) = now.as_object_mut() else {
        return false;
    };
    let (hooks, helper) = (o.remove("hooks"), o.remove("apiKeyHelper"));
    if hooks.is_some_and(|h| h != own.hooks) {
        return false;
    }
    if helper != own.key_helper.clone().map(Value::from) {
        return false;
    }
    let (Some(denied), Some(must)) = (deny_of(&mut now), deny_of(&mut base)) else {
        return false;
    };
    must.iter().chain(&own.deny).all(|d| denied.contains(d)) && now == base
}

/// What a site seat may not read, whatever else is named: aibd's own folders and files, written as
/// each of the two steps that put them in writes them
/// ([`crate::seats::deny_trusted_in_work_settings`], [`crate::seats::deny_rest_in_work_settings`]).
fn must_deny(data: &Path) -> Option<Vec<String>> {
    let real = std::fs::canonicalize(data).ok()?;
    let mut all = vec![data.join("trusted")];
    all.extend(crate::seats::WORK_DENY_NAMES.iter().map(|n| real.join(n)));
    all.iter().map(|p| p.to_str().map(str::to_owned)).collect()
}

/// Why `seat`'s program is not started with `argv`; none: it may be.
pub fn start_refusal(sessions: &Path, seat: &str, argv: &[String]) -> Option<String> {
    let exe = std::env::current_exe().ok();
    let exe = exe.as_deref();
    let data = sessions.parent();
    let (Some(exe_s), Some(data_s), Some(row)) = (
        exe.and_then(Path::to_str),
        data.and_then(Path::to_str),
        crate::site_bind::RIGHTS.last(),
    ) else {
        return Some("own_paths".to_owned());
    };
    let Some(mut deny) = data.and_then(must_deny) else {
        return Some("own_paths".to_owned());
    };
    deny.extend(aib_seatopen::home_uid().map(|u| format!("/private/tmp/claude-{u}")));
    let own = Own {
        private: sessions,
        deny,
        hooks: crate::seats::own_gate_hooks(exe_s, data_s),
        key_helper: crate::account_relay::key_helper_for(seat).and_then(|id| {
            crate::account_relay::helper_command(exe?, &id, &crate::plugins_page::home_now()?)
        }),
    };
    refusal(row, argv, &own)
}

// where a site seat runs: its settings hold the sandbox
#[cfg(all(test, unix))]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::site_bind::RIGHTS;
    use crate::site_seat::MODE;

    const ID: &str = "0f8fad5b-d9cb-469f-a165-70867728950e";
    const EXE: &str = "/opt/aibd";
    const HELPER: &str = "\"/opt/aibd\" acct-key claude:two";

    /// A data folder with a seat's own folder in it, reached through a link: the two steps that name
    /// what is not read write it differently.
    struct Data {
        _dir: tempfile::TempDir,
        data: std::path::PathBuf,
        private: std::path::PathBuf,
        cwd: std::path::PathBuf,
    }

    impl Data {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let data = dir.path().join("app data");
            std::fs::create_dir_all(dir.path().join("real/seat-work/seat_a")).unwrap();
            std::os::unix::fs::symlink(dir.path().join("real"), &data).unwrap();
            let (private, cwd) = (data.join("sessions"), data.join("seat-work/seat_a"));
            Self {
                _dir: dir,
                data,
                private,
                cwd,
            }
        }

        fn s(&self) -> &str {
            self.data.to_str().unwrap()
        }

        /// The words as an open (`again`: a reopen) puts them together, by the same functions; `rest`
        /// false: the step that names the rest of the data folder is left out.
        fn put(
            &self,
            (again, rest): (bool, bool),
            model: Option<&str>,
            gate: bool,
            helper: Option<&str>,
        ) -> Vec<String> {
            let make = if again {
                aib_seatopen::resume_argv
            } else {
                aib_seatopen::pipe_argv
            };
            let mut a = make("claude", MODE, model, ID).unwrap();
            assert!(crate::seats::deny_trusted_in_work_settings(
                &mut a,
                self.s()
            ));
            let cwd = self.cwd.to_str().unwrap();
            assert!(!rest || crate::seats::deny_rest_in_work_settings(&mut a, self.s(), cwd));
            let talk = crate::seats::talk_config_path(&self.private, ID);
            a.extend(crate::seats::talk_args_with(
                talk.to_str().unwrap(),
                MODE,
                gate,
            ));
            if gate {
                let g = crate::seats::gate_settings(EXE, self.s());
                assert!(crate::seats::fold_gate_into_work_settings(&mut a, &g));
            }
            let prompt = self.private.join("work-prompt-0011223344556677.md");
            let prompt = prompt.to_str().unwrap();
            assert!(aib_seatopen::add_persona_file("claude", &mut a, prompt));
            if let Some(h) = helper {
                assert!(crate::account_relay::fold_key_helper(&mut a, h, &|_| None));
            }
            a
        }

        fn words(
            &self,
            again: bool,
            model: Option<&str>,
            gate: bool,
            helper: Option<&str>,
        ) -> Vec<String> {
            self.put((again, true), model, gate, helper)
        }

        fn look(&self, argv: &[String], helper: Option<&str>) -> Option<String> {
            let own = Own {
                private: &self.private,
                deny: must_deny(&self.data).unwrap(),
                hooks: crate::seats::own_gate_hooks(EXE, self.s()),
                key_helper: helper.map(str::to_owned),
            };
            refusal(RIGHTS.last().unwrap(), argv, &own)
        }
    }

    #[test]
    fn every_way_a_site_seat_starts_is_let_through() {
        let t = Data::new();
        for (what, a, helper) in [
            ("open", t.words(false, None, false, None), None),
            ("reopen", t.words(true, None, false, None), None),
            ("model", t.words(true, Some("opus"), false, None), None),
            ("status line", t.words(true, None, true, None), None),
            (
                "account",
                t.words(false, Some("opus"), true, Some(HELPER)),
                Some(HELPER),
            ),
        ] {
            assert_eq!(t.look(&a, helper), None, "reason: start_refused {what}");
        }
        // a tool taken from the seat is less, never more
        let mut a = t.words(false, None, false, None);
        crate::perm_apply::drop_tools(&mut a, &["mcp__aibd__site_push"]);
        assert_eq!(t.look(&a, None), None, "reason: start_fewer_tools");
    }

    #[test]
    fn a_word_more_less_or_twice_is_refused() {
        let t = Data::new();
        let good = t.words(false, Some("opus"), false, None);
        for (flag, takes) in RIGHTS.last().unwrap().start {
            let Some(i) = good.iter().position(|w| w == flag) else {
                assert_eq!(*takes, Takes::Id, "reason: word_not_in_a_start {flag}");
                continue;
            };
            let n = if *takes == Takes::Nothing { 1 } else { 2 };
            let mut twice = good.clone();
            twice.extend_from_slice(&good[i..i + n]);
            assert_eq!(
                t.look(&twice, None),
                Some(format!("twice:{flag}")),
                "reason: word_twice {flag}"
            );
            let mut joined = good.clone();
            joined[i] = format!("{flag}=x");
            assert!(
                t.look(&joined, None).is_some(),
                "reason: word_joined {flag}"
            );
            if *takes != Takes::Model {
                let mut less = good.clone();
                less.drain(i..i + n);
                assert!(t.look(&less, None).is_some(), "reason: word_less {flag}");
            }
            if n == 2 {
                let mut other = good.clone();
                other[i + 1] = "-x".into();
                assert_eq!(
                    t.look(&other, None),
                    Some(format!("value:{flag}")),
                    "reason: word_other_value {flag}"
                );
            }
        }
        for more in ["--add-dir", "--dangerously-skip-permissions", "do this"] {
            let mut a = good.clone();
            a.push(more.into());
            assert_eq!(
                t.look(&a, None),
                Some(format!("unknown:{more}")),
                "reason: word_more"
            );
        }
        let mut both = good;
        both.extend(["--resume".to_owned(), ID.to_owned()]);
        assert_eq!(
            t.look(&both, None).as_deref(),
            Some("conversation"),
            "reason: two_conversations"
        );
    }

    #[test]
    fn a_tool_outside_the_version_is_refused() {
        let t = Data::new();
        let mut a = t.words(false, None, false, None);
        let i = a.iter().position(|w| w == "--allowedTools").unwrap() + 1;
        a[i].push_str(",Bash");
        assert_eq!(
            t.look(&a, None).as_deref(),
            Some("value:--allowedTools"),
            "reason: tool_more"
        );
    }

    #[test]
    fn the_settings_hold_the_sandbox_and_only_aibds_own_beside_it() {
        let t = Data::new();
        let good = t.words(false, None, true, Some(HELPER));
        let i = good.iter().position(|w| w == "--settings").unwrap() + 1;
        let with = |f: &dyn Fn(&mut Value)| {
            let mut a = good.clone();
            let mut v: Value = serde_json::from_str(&a[i]).unwrap();
            f(&mut v);
            a[i] = v.to_string();
            t.look(&a, Some(HELPER))
        };
        assert_eq!(with(&|_| {}), None);
        let more = |v: &mut Value| {
            let l = v["sandbox"]["filesystem"]["denyRead"].as_array_mut();
            l.unwrap().push("/x".into());
        };
        assert_eq!(with(&more), None, "reason: settings_more_denied");
        let no = Some("value:--settings".to_owned());
        for (at, value) in [
            ("/sandbox/enabled", Value::from(false)),
            ("/sandbox/failIfUnavailable", Value::from(false)),
            ("/sandbox/allowUnsandboxedCommands", Value::from(true)),
            (
                "/permissions/blockReadsOutsideWorkingDirectories",
                Value::from(false),
            ),
            (
                "/sandbox/filesystem/denyRead",
                serde_json::json!(["/var/folders"]),
            ),
            (
                "/sandbox/filesystem/denyRead",
                serde_json::json!([format!("{}/trusted", t.s())]),
            ),
            ("/hooks/Stop", serde_json::json!([])),
            ("/apiKeyHelper", Value::from("cat /x")),
        ] {
            let got = with(&|v| *v.pointer_mut(at).unwrap() = value.clone());
            assert_eq!(got, no, "reason: settings_changed {at}");
        }
        for (within, key) in [
            ("", "env"),
            ("/sandbox", "excludedCommands"),
            ("/sandbox/filesystem", "allowWrite"),
            ("/permissions", "allow"),
        ] {
            let got = with(&|v| v.pointer_mut(within).unwrap()[key] = serde_json::json!(["x"]));
            assert_eq!(got, no, "reason: settings_more {within} {key}");
        }
        // each of aibd's own folders and files, and the step that names them all
        for d in must_deny(&t.data).unwrap() {
            let less = |v: &mut Value| {
                let l = v["sandbox"]["filesystem"]["denyRead"].as_array_mut();
                l.unwrap().retain(|x| *x != *d);
            };
            assert_eq!(with(&less), no, "reason: own_folder_read {d}");
        }
        assert_eq!(
            t.look(&t.put((false, false), None, false, None), None),
            no,
            "reason: rest_not_named"
        );
        // the helper of an account this seat is not on, and none where it is on one
        assert_eq!(t.look(&good, None), no, "reason: settings_other_account");
        assert_eq!(
            t.look(&t.words(false, None, true, None), Some(HELPER)),
            no,
            "reason: settings_no_account"
        );
    }

    /// The look is the last step: after all that joins the words, before the program starts.
    #[test]
    fn the_look_is_the_last_step_before_the_start() {
        let src = include_str!("seats.rs");
        let at = src.find("pub(crate) async fn start_session(").unwrap();
        let src = &src[at..];
        let find = |s: &str| src.find(s).expect("reason: start_not_looked_at");
        let look = find("crate::site_bind_args::start_refusal(&sessions, &id, &words)");
        for before in ["fold_key_helper(", "deny_read_in_settings(&mut req.argv"] {
            assert!(find(before) < look, "reason: look_too_early {before}");
        }
        let start = find("s.start_gated(Some(seat), req, asked)");
        assert!(look < start, "reason: look_too_late");
        assert!(
            !src[look..start].contains("req.argv"),
            "reason: words_changed_after_the_look"
        );
    }
}
