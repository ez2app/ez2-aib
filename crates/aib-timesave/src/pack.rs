//! The four plugins as folders the plugin area takes: `<out>/<name>/aib-plugin.json` and
//! `bin/<name>`, with the sum of that very program written in. Nothing is installed here.

use crate::ask::PLUGINS;
use serde_json::{json, Value};
use std::path::Path;

const CARDS: [(&str, &str); 4] = [
    (
        "timesave-grade",
        include_str!("../../aib-timesave-plugins/plugins/timesave-grade.json"),
    ),
    (
        "timesave-precheck",
        include_str!("../../aib-timesave-plugins/plugins/timesave-precheck.json"),
    ),
    (
        "timesave-shadow",
        include_str!("../../aib-timesave-plugins/plugins/timesave-shadow.json"),
    ),
    (
        "timesave-hosts",
        include_str!("../../aib-timesave-plugins/plugins/timesave-hosts.json"),
    ),
];

/// `aib-plugin.json` of plugin `name` for the program `exe`.
pub fn manifest(name: &str, exe: &[u8]) -> Result<String, String> {
    let card = CARDS
        .iter()
        .find(|(n, _)| *n == name)
        .ok_or_else(|| format!("no plugin {name}"))?
        .1;
    let mut v: Value = serde_json::from_str(card).map_err(|e| format!("{name}: {e}"))?;
    let bin = format!("bin/{name}");
    v["schema"] = json!(aib_plugin::SCHEMA);
    v["name"] = json!(name);
    v["version"] = json!(env!("CARGO_PKG_VERSION"));
    v["requires_aib"] = json!(format!(">={}", env!("CARGO_PKG_VERSION")));
    v["paid"] = json!(false);
    v["default"] = json!("on");
    v["commands"] = json!([{"name": name, "bin": bin}]);
    v["sha256"] = json!({bin: aib_plugin::sha256_hex(exe)});
    let text = format!("{v:#}\n");
    // what is written is what the plugin area reads
    aib_plugin::parse(&text, name).map_err(|e| format!("{name}: {e}"))?;
    Ok(text)
}

/// The plugins `names` from the built programs in `bins` to folders under `out` (which must not
/// have them yet).
pub fn pack(bins: &Path, out: &Path, names: &[&str]) -> Result<(), String> {
    let end = std::env::consts::EXE_SUFFIX;
    for name in names {
        if !PLUGINS.contains(name) {
            return Err(format!("no plugin {name}"));
        }
        let from = bins.join(format!("{name}{end}"));
        let e = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
        let exe = std::fs::read(&from).map_err(|x| e(&from, x))?;
        let text = manifest(name, &exe)?;
        let dir = out.join(name);
        if dir.symlink_metadata().is_ok() {
            return Err(format!("{} is there already", dir.display()));
        }
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).map_err(|x| e(&bin, x))?;
        // a copy keeps the right to be run
        let to = bin.join(format!("{name}{end}"));
        std::fs::copy(&from, &to).map_err(|x| e(&to, x))?;
        let file = dir.join("aib-plugin.json");
        std::fs::write(&file, text).map_err(|x| e(&file, x))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_card_reads_in_four_languages_and_names_its_own_program() {
        for name in PLUGINS {
            let t = manifest(name, b"x").unwrap();
            let m = aib_plugin::parse(&t, name).unwrap();
            assert_eq!(m.commands.len(), 1);
            assert_eq!(
                m.sha256.values().next().unwrap(),
                &aib_plugin::sha256_hex(b"x")
            );
            let c = aib_plugin::card::of_plugin(&m);
            for l in ["en", "zh-TW", "ja", "ko"] {
                assert_eq!(c.shown(l).lang.as_deref(), Some(l), "{name}");
            }
        }
    }
}
