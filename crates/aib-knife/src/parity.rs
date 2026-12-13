//! Bash-parity verification for `read_sh` (DESIGN-swift-knife-08de5-1129 r4 §10.2).
//!
//! Places stand-ins for `python3` and `cargo` first in `PATH` that write down the words they were
//! given (a knife's, a control's) without changing any file or running any test, then compares
//! word for word with `read_sh::parse_sh`.

#[cfg(unix)]
use crate::read_sh::{parse_knife_py_tokens, parse_sh, ShItem};
#[cfg(unix)]
use crate::runner::TempRoot;
#[cfg(unix)]
use crate::spec::Knife;
#[cfg(unix)]
use std::fs;
use std::path::Path;

/// What a stand-in of `name` writes: its name, how many words it was given, each word, a NUL after
/// each (no word of a command line holds one). It runs nothing.
#[cfg(unix)]
const STAND_IN: &str =
    "#!/bin/sh\nprintf '%s\\0' \"${0##*/}\" \"$#\" \"$@\" >> \"$AIB_KNIFE_PARITY\"\n";

/// The calls the stand-ins wrote: (name, words).
#[cfg(unix)]
fn calls_of(raw: &str) -> Result<Vec<(String, Vec<String>)>, String> {
    let mut words = raw.split_terminator('\0');
    let mut out = Vec::new();
    while let Some(name) = words.next() {
        let n: usize = words
            .next()
            .and_then(|n| n.parse().ok())
            .ok_or("a stand-in's count does not read")?;
        let args: Vec<String> = words.by_ref().take(n).map(str::to_owned).collect();
        if args.len() != n {
            return Err("a stand-in's words are cut short".into());
        }
        out.push((name.to_owned(), args));
    }
    Ok(out)
}

/// Compare `read_sh::parse_sh` against running `bash` with stand-ins for `python3` and `cargo` first
/// in `PATH`: every knife and every control, word for word and in order. `Ok(knives)` or the first
/// difference.
#[cfg(unix)]
pub fn verify_bash_parity(sh_path: &Path) -> Result<usize, String> {
    use std::os::unix::fs::PermissionsExt;

    let sh_text =
        fs::read_to_string(sh_path).map_err(|e| format!("read {}: {e}", sh_path.display()))?;
    let (mut knives, mut controls) = (Vec::new(), Vec::new());
    for item in parse_sh(&sh_text) {
        match item {
            // the name is this reader's own (its number and line)
            ShItem::Knife(k) => knives.push(Knife {
                name: String::new(),
                ..k
            }),
            ShItem::Control { cmd, .. } => controls.push(cmd),
            ShItem::Unparseable { line, why, .. } => {
                return Err(format!("read_sh unparseable at line {line}: {why}"));
            }
            ShItem::NonKnifeAction { line, raw } => {
                return Err(format!("read_sh non-knife action at line {line}: {raw}"));
            }
            // bash leaves at the same line: the counts below say whether it did
            ShItem::EndsHere { .. } => {}
        }
    }

    let tmp = TempRoot::create("aib-knife-parity").map_err(|e| format!("temp root: {e}"))?;
    let bin_dir = tmp.path.join("bin");
    fs::create_dir_all(&bin_dir).map_err(|e| format!("mkdir bin: {e}"))?;
    let said = tmp.path.join("calls");
    for name in ["python3", "cargo"] {
        let f = bin_dir.join(name);
        fs::write(&f, STAND_IN).map_err(|e| format!("write stand-in {name}: {e}"))?;
        fs::set_permissions(&f, fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("chmod stand-in {name}: {e}"))?;
    }

    let old_path = std::env::var("PATH").unwrap_or_default();
    let status = std::process::Command::new("bash")
        .arg(sh_path)
        .env("PATH", format!("{}:{old_path}", bin_dir.display()))
        .env("AIB_KNIFE_PARITY", &said)
        .output()
        .map_err(|e| format!("bash spawn: {e}"))?;
    let raw = fs::read_to_string(&said).unwrap_or_default();
    tmp.cleanup();
    if !status.status.success() {
        return Err(format!(
            "bash failed ({}): {}",
            status.status,
            String::from_utf8_lossy(&status.stderr)
        ));
    }

    let (mut bash_knives, mut bash_controls) = (Vec::new(), Vec::new());
    for (name, words) in calls_of(&raw)? {
        if name == "cargo" {
            bash_controls.push([vec![name], words].concat());
        } else if words.iter().any(|w| w == "scripts/knife.py") {
            bash_knives.push(parse_knife_py_tokens(&words, String::new())?);
        }
    }
    same("knife", &knives, &bash_knives)?;
    same("control", &controls, &bash_controls)?;
    Ok(knives.len())
}

#[cfg(unix)]
fn same<T: PartialEq + std::fmt::Debug>(what: &str, r: &[T], b: &[T]) -> Result<(), String> {
    if r.len() != b.len() {
        return Err(format!(
            "{what} count mismatch: read_sh={} vs bash={}",
            r.len(),
            b.len()
        ));
    }
    match r.iter().zip(b).position(|(r, b)| r != b) {
        None => Ok(()),
        Some(i) => Err(format!(
            "mismatch at {what} #{}: read_sh={:?} vs bash={:?}",
            i + 1,
            r[i],
            b[i]
        )),
    }
}

#[cfg(not(unix))]
pub fn verify_bash_parity(_sh_path: &Path) -> Result<usize, String> {
    Err("bash parity check is Unix-only".into())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn matches_bash_on_real_page_knives_script() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let sh = manifest
            .parent()
            .unwrap()
            .join("aibd/knives/knives-ez2card-fc7f9.sh");
        let sh_text = std::fs::read_to_string(&sh).unwrap();
        let expected = sh_text
            .lines()
            .filter(|line| {
                let t = line.trim_start();
                t.starts_with("k ") || t.starts_with("kc ")
            })
            .count();
        assert!(
            expected > 0,
            "expected at least 1 knife in {}",
            sh.display()
        );
        let n = verify_bash_parity(&sh).expect("bash parity should match byte-for-byte");
        assert_eq!(n, expected);
    }

    /// A control is compared word for word, not run; a cargo call that is no control is seen.
    #[test]
    fn a_control_is_compared_and_not_run() {
        let t = TempRoot::create("aib-knife-test").unwrap();
        let f = t.path.join("k.sh");
        let control = "cargo run -q --locked -p aib-xtask -- knife-control --name X0 \
                       --mark a.rs '// \"q\" $x' --run 'test a::=3' -- cargo test";
        let knife = "python3 -I scripts/knife.py a.rs 'x' $'y\\n' --expect-fail t -- cargo test";
        std::fs::write(&f, format!("set -eu\n{control}\n{knife}\n")).unwrap();
        assert_eq!(verify_bash_parity(&f), Ok(1));
        assert_eq!(
            calls_of("cargo\x002\0a b\0\0python3\x000\0"),
            Ok(vec![
                ("cargo".to_owned(), vec!["a b".to_owned(), String::new()]),
                ("python3".to_owned(), Vec::new())
            ])
        );
        assert!(calls_of("cargo\x002\0a\0").is_err(), "cut_short");
    }
}
