//! Bash-parity verification for `read_sh` (DESIGN-swift-knife-08de5-1129 r4 §10.2).
//!
//! Places a temporary fake `python3` in `PATH` that intercepts `scripts/knife.py` calls
//! and prints their exact `(file, old, new, expect_fail, cmd)` as JSON lines without
//! mutating any file or running any test, then compares byte-for-byte with `read_sh::parse_sh`.

#[cfg(unix)]
use crate::read_sh::{parse_sh, ShItem};
#[cfg(unix)]
use crate::runner::TempRoot;
#[cfg(unix)]
use std::fs;
use std::path::Path;

/// One parsed `(file, old, new, expect_fail, cmd)` tuple for parity comparison.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedTuple {
    pub file: String,
    pub old: String,
    pub new: String,
    pub expect_fail: String,
    pub cmd: Vec<String>,
}

/// Compare `read_sh::parse_sh` against running `bash` with a fake `python3` in `PATH`.
/// Returns `Ok(count)` if every knife matches byte-for-byte, or `Err(diff)` otherwise.
#[cfg(unix)]
pub fn verify_bash_parity(sh_path: &Path) -> Result<usize, String> {
    use std::os::unix::fs::PermissionsExt;

    let sh_text =
        fs::read_to_string(sh_path).map_err(|e| format!("read {}: {e}", sh_path.display()))?;
    let items = parse_sh(&sh_text);
    let mut from_rust = Vec::new();
    for item in &items {
        match item {
            ShItem::Knife(k) => from_rust.push(ParsedTuple {
                file: k.file.clone(),
                old: k.old.clone(),
                new: k.new.clone(),
                expect_fail: k.expect_fail.clone(),
                cmd: k.cmd.clone(),
            }),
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
    let out_jsonl = tmp.path.join("bash-knives.jsonl");

    // Fake `python3` shim: locates real python3 (if needed? No, POSIX sh + awk/printf or real python3
    // via absolute path? Even simpler: delegate to `/usr/bin/python3` ONLY to serialize argv as JSON!).
    let real_py = if Path::new("/usr/bin/python3").exists() {
        "/usr/bin/python3"
    } else {
        "python3"
    };
    let shim = format!(
        "#!/bin/sh\nexec \"{real_py}\" -c 'import json,sys\na=sys.argv[1:]\nif \"scripts/knife.py\" not in a: sys.exit(0)\ni=a.index(\"scripts/knife.py\")+1\nrest=a[i:]\nsep=rest.index(\"--\")\nbef,cmd=rest[:sep],rest[sep+1:]\nef=\"\"\npos=[]\nj=0\nwhile j<len(bef):\n if bef[j]==\"--expect-fail\": ef=bef[j+1]; j+=2\n else: pos.append(bef[j]); j+=1\nwith open(sys.argv[1],\"a\") as f:\n f.write(json.dumps({{\"file\":pos[0],\"old\":pos[1],\"new\":pos[2],\"expect_fail\":ef,\"cmd\":cmd}})+\"\\n\")\n' \"{}\" \"$@\"\n",
        out_jsonl.display()
    );
    let fake_py = bin_dir.join("python3");
    fs::write(&fake_py, shim).map_err(|e| format!("write fake python3: {e}"))?;
    fs::set_permissions(&fake_py, fs::Permissions::from_mode(0o755))
        .map_err(|e| format!("chmod fake python3: {e}"))?;

    let old_path = std::env::var("PATH").unwrap_or_default();
    let new_path = format!("{}:{old_path}", bin_dir.display());
    let status = std::process::Command::new("bash")
        .arg(sh_path)
        .env("PATH", new_path)
        .output()
        .map_err(|e| format!("bash spawn: {e}"))?;

    let raw_jsonl = fs::read_to_string(&out_jsonl).unwrap_or_default();
    tmp.cleanup();

    if !status.status.success() {
        return Err(format!(
            "bash failed ({}): {}",
            status.status,
            String::from_utf8_lossy(&status.stderr)
        ));
    }

    let mut from_bash = Vec::new();
    for (idx, line) in raw_jsonl.lines().enumerate() {
        let v: serde_json::Value =
            serde_json::from_str(line).map_err(|e| format!("bad jsonl at {}: {e}", idx + 1))?;
        let cmd = v["cmd"]
            .as_array()
            .ok_or_else(|| "missing cmd array".to_owned())?
            .iter()
            .filter_map(|x| x.as_str().map(str::to_owned))
            .collect();
        from_bash.push(ParsedTuple {
            file: v["file"].as_str().unwrap_or_default().to_owned(),
            old: v["old"].as_str().unwrap_or_default().to_owned(),
            new: v["new"].as_str().unwrap_or_default().to_owned(),
            expect_fail: v["expect_fail"].as_str().unwrap_or_default().to_owned(),
            cmd,
        });
    }

    if from_rust.len() != from_bash.len() {
        return Err(format!(
            "count mismatch: read_sh={} vs bash={}",
            from_rust.len(),
            from_bash.len()
        ));
    }
    for (i, (r, b)) in from_rust.iter().zip(from_bash.iter()).enumerate() {
        if r != b {
            return Err(format!(
                "mismatch at knife #{}: read_sh={r:?} vs bash={b:?}",
                i + 1
            ));
        }
    }
    Ok(from_rust.len())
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
}
