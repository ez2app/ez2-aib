// SPDX-License-Identifier: Apache-2.0
//! knifeguard — with the time-saving plugin on, a seat's knife runs go through
//! `aib-xtask knife-fleet` (DESIGN-r45-knife-fleet-receipt-001c4-1217 §11, afb95 REVIEW-r45-knife-fleet
//! appendix 1; Andy 12-17 20:3x 「強制所有跑刀，如果有開啟外掛，就強制跑」).
//!
//! **A seat belt against a slip, not a wall.** A command written into another file and run, the
//! knife engine called by its own name, a script on a test machine, `xargs bash`, `make`,
//! `find -exec` (afb95 L3): none are seen. The check that
//! counts is the receipt (merge checks the PLAN, every knife's ledger row and SHA256SUMS).
//!
//! The switch: `timesave-fleet` in `~/.ez2-aib/state/aib-plugin/switches.json`. `"on"` forces;
//! no key, `"off"`, no file or a file not read ⇒ not forced (§11.1, afb95 answer 6: the wrong way
//! is "slower", never "less checked"). knifeguard's own failure (the switch file broken, the command
//! not split) lets this one rule pass and is logged; sheetguard runs as its own hook and is not
//! touched (afb95 L1).

use crate::keyguard::words;

/// The plugin switch's key.
pub const SWITCH: &str = "timesave-fleet";

/// What the refusal says (§11.2, word for word).
pub const REFUSAL: &str = "knifeguard: 省時外掛開著，跑刀一律經 aib-xtask knife-fleet(分片 / 快取 / baseline 一次 / 帳本)。要回舊跑法：在外掛頁把「多機智配」關掉。";

/// The switch from the text of switches.json (None = no file). Err = a file that is not read
/// (the caller logs it and treats it as off).
pub fn switch_on(text: Option<&str>) -> Result<bool, String> {
    let Some(t) = text else {
        return Ok(false);
    };
    let v: serde_json::Value =
        serde_json::from_str(t).map_err(|e| format!("switches.json: {e}"))?;
    let m = v
        .as_object()
        .ok_or_else(|| "switches.json: not an object".to_owned())?;
    Ok(m.get(SWITCH).and_then(serde_json::Value::as_str) == Some("on"))
}

/// What knifeguard says about one command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Pass,
    /// the piece that runs knives outside knife-fleet
    Block(String),
    /// knifeguard could not read something: this rule lets it through, and it is logged
    PassNotRead(String),
}

/// A knife script by its path: `crates/<c>/knives/<k>.sh`, or `<…>/knives/knives-<k>.sh`.
pub fn is_knife_script(w: &str) -> bool {
    let p = w.trim_start_matches("./").replace('\\', "/");
    let c: Vec<&str> = p.split('/').collect();
    let n = c.len();
    if n < 2 || c[n - 2] != "knives" || !c[n - 1].ends_with(".sh") {
        return false;
    }
    c[n - 1].starts_with("knives-") || (n >= 4 && c[n - 4] == "crates")
}

/// A knife script by its name alone (`knives-x.sh`, after `cd …/knives`).
pub fn is_knife_name(w: &str) -> bool {
    !w.contains(['/', '\\']) && w.starts_with("knives-") && w.ends_with(".sh")
}

fn base(w: &str) -> &str {
    w.rsplit(['/', '\\']).next().unwrap_or(w)
}

/// The program and its arguments, with variables in front and `env` / `timeout` / `nohup` / …
/// taken off.
fn program(words_in: &[String]) -> Option<(String, Vec<String>)> {
    let mut w: Vec<String> = words_in.to_vec();
    loop {
        let first = w.first()?.clone();
        if let Some((k, _)) = first.split_once('=') {
            if !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                w.remove(0);
                continue;
            }
        }
        match base(&first) {
            "env" | "command" | "exec" | "nohup" | "nice" | "time" | "builtin" | "caffeinate" => {
                w.remove(0);
                while w.first().is_some_and(|x| x.starts_with('-')) {
                    w.remove(0);
                }
            }
            "timeout" | "gtimeout" => {
                w.remove(0);
                while w.first().is_some_and(|x| x.starts_with('-')) {
                    w.remove(0);
                }
                if !w.is_empty() {
                    w.remove(0);
                }
            }
            _ => break,
        }
    }
    let first = w.first()?.clone();
    Some((first, w[1..].to_vec()))
}

/// Splits a command text into pieces (the sheetguard splitter).
pub type Splitter = dyn Fn(&str) -> Result<Vec<Vec<String>>, String>;

/// ssh's options that take a value (OpenSSH 9), to find where the remote command starts.
const SSH_VAL: &str = "BbcDEeFIiJLlmOoPpQRSWw";

/// `ssh [opts] dest cmd…` ⇒ the remote command as one text.
fn ssh_remote(args: &[String]) -> Option<String> {
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--" {
            i += 1;
            break;
        }
        if !a.starts_with('-') {
            break;
        }
        if let Some(c) = a.chars().nth(1) {
            if SSH_VAL.contains(c) && a.len() == 2 {
                i += 1;
            }
        }
        i += 1;
    }
    // args[i] is the destination
    let rest = args.get(i + 1..)?;
    (!rest.is_empty()).then(|| rest.join(" "))
}

/// The value of `--what` in `aib lease acquire …`.
fn lease_what(args: &[String]) -> Option<String> {
    if args.first().map(String::as_str) != Some("lease") || !args.iter().any(|a| a == "acquire") {
        return None;
    }
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--what" {
            return it.next().cloned();
        }
        if let Some(v) = a.strip_prefix("--what=") {
            return Some(v.to_owned());
        }
    }
    None
}

/// One piece (its words): the reason it runs knives outside knife-fleet, or None.
/// `split` splits a remote command text into pieces (the sheetguard splitter).
pub fn piece_runs_knives(
    w: &[String],
    split: &Splitter,
    depth: usize,
) -> Result<Option<String>, String> {
    let Some((prog, args)) = program(w) else {
        return Ok(None);
    };
    let b = base(&prog);
    if is_knife_script(&prog) || (prog.starts_with("./") && is_knife_name(&prog[2..])) {
        return Ok(Some(format!("runs {prog}")));
    }
    if matches!(b, "bash" | "sh" | "zsh" | "dash" | "ksh" | "source" | ".") {
        // `bash -n` only reads the syntax
        let opts: Vec<&String> = args.iter().take_while(|a| a.starts_with('-')).collect();
        if opts.iter().any(|o| o.as_str() == "-n") {
            return Ok(None);
        }
        // afb95 L1: `bash -c '…'` is split like ssh's remote command (the same 3 levels)
        let dash_c = opts
            .iter()
            .any(|o| !o.starts_with("--") && o[1..].contains('c'));
        if dash_c {
            let Some(text) = args.get(opts.len()) else {
                return Ok(None);
            };
            if depth >= 3 {
                return Ok(None);
            }
            for p in split(text)? {
                if let Some(r) = piece_runs_knives(&p, split, depth + 1)? {
                    return Ok(Some(format!("{b} -c: {r}")));
                }
            }
            return Ok(None);
        }
        // afb95 L2: after `cd …/knives`, a lone `knives-*.sh` is a knife script too
        if let Some(k) = args.iter().find(|a| is_knife_script(a) || is_knife_name(a)) {
            return Ok(Some(format!("{b} {k}")));
        }
        return Ok(None);
    }
    // `python3 -I scripts/knife.py …`, and the same words after the Rust knife program
    if b.starts_with("python") || matches!(b, "aib-knife" | "aib-knife.exe") {
        if let Some(k) = args
            .iter()
            .find(|a| base(a) == "knife.py" && a.replace('\\', "/").ends_with("scripts/knife.py"))
        {
            return Ok(Some(format!("{b} {k}")));
        }
        return Ok(None);
    }
    if b == "aib" {
        if let Some(what) = lease_what(&args) {
            let about_knives = what.contains("knives") || what.contains('刀');
            if about_knives && !what.starts_with("knife-fleet:") {
                return Ok(Some(format!(
                    "aib lease acquire --what {what:?} (a knife run's lease starts with knife-fleet:)"
                )));
            }
        }
        return Ok(None);
    }
    if b == "ssh" && depth < 3 {
        if let Some(remote) = ssh_remote(&args) {
            for p in split(&remote)? {
                if let Some(r) = piece_runs_knives(&p, split, depth + 1)? {
                    return Ok(Some(format!("on the other machine: {r}")));
                }
            }
        }
    }
    Ok(None)
}

/// The whole check. `switch` = [`switch_on`]; `pieces` = the sheetguard splitter on the command.
pub fn check(
    cmd: &str,
    switch: Result<bool, String>,
    pieces: Result<Vec<Vec<String>>, String>,
    split: &Splitter,
) -> Outcome {
    let on = match switch {
        Ok(on) => on,
        Err(e) => return Outcome::PassNotRead(e),
    };
    if !on || !mentions(cmd) {
        return Outcome::Pass;
    }
    let pieces = match pieces {
        Ok(p) => p,
        Err(e) => return Outcome::PassNotRead(format!("command not split: {e}")),
    };
    for w in &pieces {
        match piece_runs_knives(w, split, 0) {
            Ok(Some(r)) => return Outcome::Block(r),
            Ok(None) => {}
            Err(e) => return Outcome::PassNotRead(format!("remote command not split: {e}")),
        }
    }
    Outcome::Pass
}

/// Only a command that names one of these is split (the others pass with no work).
pub fn mentions(cmd: &str) -> bool {
    cmd.contains("knives") || cmd.contains("knife.py") || cmd.contains("lease")
}

/// A word list from one text, for tests and callers without the splitter.
pub fn simple_split(text: &str) -> Result<Vec<Vec<String>>, String> {
    Ok(vec![words(text)?])
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // test code: a panic is the failure report
mod tests {
    use super::*;

    fn run(cmd: &str, on: bool) -> Outcome {
        check(
            cmd,
            Ok(on),
            crate::sheetguard::pieces_of(cmd),
            &crate::sheetguard::pieces_of,
        )
    }

    fn blocked(cmd: &str) -> bool {
        matches!(run(cmd, true), Outcome::Block(_))
    }

    #[test]
    fn knife_runs_outside_the_fleet_are_refused() {
        assert!(blocked("bash crates/aibd/knives/knives-x.sh"), "kn1_bash");
        assert!(
            blocked("cd r && timeout 600 bash crates/aibd/knives/knives-x.sh"),
            "kn2_timeout"
        );
        assert!(
            blocked("ssh host-c-seat 'cd r && bash crates/aib-seathook/knives/k.sh'"),
            "kn3_ssh"
        );
        assert!(
            blocked("python3 -I scripts/knife.py a.rs 'x' 'y' --expect-fail t -- cargo test"),
            "kn4_knife_py"
        );
        for prog in ["aib-knife", "/tmp/k/aib-knife", "timeout 9 aib-knife.exe"] {
            let cmd = format!("{prog} scripts/knife.py a.rs x y --expect-fail t -- cargo test");
            assert!(blocked(&cmd), "kn4_knife_rust {prog}");
        }
        assert!(
            blocked("ssh host-c-seat 'cd r && aib-knife scripts/knife.py a.rs x y -- true'"),
            "kn4_knife_rust_ssh"
        );
        assert!(
            blocked("aib lease acquire --owner x --what \"knives x\" --run-id r"),
            "kn5_lease"
        );
        assert!(blocked("./xtask/knives/knives-affected.sh"), "kn6_direct");
        assert!(
            blocked("KNIFE_ENGINE=e bash klr.sh clone sha crates/aibd/knives/knives-a.sh"),
            "kn7_helper"
        );
        assert!(
            blocked("aib lease acquire --what=跑刀 --run-id r"),
            "kn8_lease_zh"
        );
        assert!(
            blocked("bash -c 'bash crates/aibd/knives/knives-x.sh'"),
            "kn9_bash_c"
        );
        assert!(
            blocked("zsh -lc 'cd r && timeout 9 sh crates/a/knives/k.sh'"),
            "kn10_zsh_lc"
        );
        assert!(
            blocked("cd crates/aibd/knives && bash knives-x.sh"),
            "kn11_lone_name"
        );
        assert!(
            blocked("cd crates/aibd/knives && ./knives-x.sh"),
            "kn12_lone_path"
        );
    }

    #[test]
    fn reading_checking_and_the_fleet_pass() {
        for c in [
            "cargo run -q -p aib-xtask -- knife-fleet run --plan p --host h --repo r --ledger l",
            "grep -n FD27 crates/aibd/knives/knives-x.sh",
            "cat crates/aibd/knives/knives-x.sh",
            "sed -n '1,20p' crates/aibd/knives/knives-x.sh",
            "head -5 crates/aibd/knives/knives-x.sh",
            "shasum -a 256 crates/aibd/knives/knives-x.sh",
            "diff crates/aibd/knives/a.sh crates/aibd/knives/knives-x.sh",
            "bash -n crates/aibd/knives/knives-x.sh",
            "aib lease acquire --what \"knife-fleet: 12 knives\" --run-id r",
            "aib lease acquire --what \"tests only\" --run-id r",
            "ssh host-c-seat 'grep -c BIT crates/aibd/knives/knives-x.sh'",
            "bash scripts/other.sh crates/aibd/knives-notes.txt",
            "bash -c 'grep -c BIT crates/aibd/knives/knives-x.sh'",
            "bash -c 'bash -n knives-x.sh'",
            "bash notes-knives.sh",
        ] {
            assert_eq!(run(c, true), Outcome::Pass, "{c}");
        }
    }

    #[test]
    fn with_the_switch_off_nothing_is_refused() {
        assert_eq!(
            run("bash crates/aibd/knives/knives-x.sh", false),
            Outcome::Pass
        );
        assert!(!switch_on(None).unwrap(), "no file");
        assert!(!switch_on(Some("{}")).unwrap(), "no key");
        assert!(
            !switch_on(Some(r#"{"timesave-fleet":"off"}"#)).unwrap(),
            "off"
        );
        assert!(
            switch_on(Some(r#"{"timesave-fleet":"on","x":"on"}"#)).unwrap(),
            "on"
        );
        assert!(!switch_on(Some(r#"{"x":"on"}"#)).unwrap(), "another key on");
    }

    #[test]
    fn its_own_failure_lets_this_rule_pass() {
        // afb95 L1: a broken switch file, a command not split ⇒ pass, said
        let sw = switch_on(Some("{not json"));
        assert!(sw.is_err());
        assert!(matches!(
            check("bash crates/a/knives/k.sh", sw, Ok(vec![]), &simple_split),
            Outcome::PassNotRead(_)
        ));
        assert!(matches!(
            check(
                "bash crates/a/knives/k.sh '",
                Ok(true),
                Err("quote".into()),
                &simple_split
            ),
            Outcome::PassNotRead(_)
        ));
    }

    #[test]
    fn knife_script_paths() {
        assert!(is_knife_script("crates/aibd/knives/k.sh"));
        assert!(is_knife_script("./crates/aibd/knives/k.sh"));
        assert!(is_knife_script("/r/xtask/knives/knives-a.sh"));
        assert!(
            !is_knife_script("xtask/knives/a.sh"),
            "not crates, not knives-"
        );
        assert!(!is_knife_script("crates/aibd/knives/k.txt"));
        assert!(!is_knife_script("crates/aibd/src/knives.sh"));
        assert!(is_knife_name("knives-x.sh"));
        assert!(
            !is_knife_name("a/knives-x.sh"),
            "a path is is_knife_script's"
        );
        assert!(!is_knife_name("knives-x.txt"));
    }
}
