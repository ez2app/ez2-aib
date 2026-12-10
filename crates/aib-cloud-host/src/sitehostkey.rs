// SPDX-License-Identifier: Apache-2.0
//! A site's own ssh host key, out of root's record of the site (`ssh_hostkey`, site container
//! design r4 §2b). Two sites with one host key look the same to whoever connects: nobody is let
//! into either until each has its own. Linux host only.

use aib_cloud::site::valid_code;
use aib_cloud::sshkey::valid_ssh_key;
use serde_json::Value;
use std::path::Path;

/// The largest record read.
const RECORD_MAX: usize = 256 * 1024;

/// The record's host key as the site container's checks wrote it: `ssh-ed25519 <base64>`.
pub fn recorded(record: &Value) -> Option<&str> {
    let line = record.get("ssh_hostkey")?.as_str()?;
    let key = valid_ssh_key(line).ok()?;
    (line.starts_with("ssh-ed25519 ") && key.line == line).then_some(line)
}

/// The host key of `code`, when no other site on this host has the same.
pub fn own(
    records: &Path,
    code: &str,
    read: &dyn Fn(&Path, usize) -> Option<String>,
) -> Result<String, &'static str> {
    const UNREAD: &str = "hostkey_unread";
    let record = |p: &Path| {
        let text = read(p, RECORD_MAX)?;
        serde_json::from_str::<Value>(&text).ok()
    };
    if !valid_code(code) {
        return Err(UNREAD);
    }
    let mine = record(&records.join(format!("{code}.json"))).ok_or(UNREAD)?;
    let mine = recorded(&mine).ok_or("hostkey_missing")?.to_owned();
    for e in std::fs::read_dir(records).map_err(|_| UNREAD)? {
        let path = e.map_err(|_| UNREAD)?.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let Some(other) = name.strip_suffix(".json").filter(|c| valid_code(c)) else {
            continue;
        };
        // a record that cannot be read may be the one with the same key
        if other != code && recorded(&record(&path).ok_or(UNREAD)?) == Some(mine.as_str()) {
            return Err("hostkey_shared");
        }
    }
    Ok(mine)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::stoplist::tests::Scratch;
    use serde_json::json;

    const A: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAABAgMEBQYHCAkKCwwNDg8QERITFBUWFxgZGhscHR4f";
    const B: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIP8BAgMEBQYHCAkKCwwNDg8QERITFBUWFxgZGhscHR4f";
    const SK: &str =
        "sk-ssh-ed25519@openssh.com AAAAGnNrLXNzaC1lZDI1NTE5QG9wZW5zc2guY29tAAAAIAABAgMEBQYHCAkKCwwNDg8QERITFBUWFxgZGhscHR4fAAAABHNzaDo=";

    fn plain(p: &Path, max: usize) -> Option<String> {
        crate::stoplist::tests::plain(p, 0, max)
    }

    #[test]
    fn a_host_key_is_one_whole_ed25519_line() {
        let of = |v: Value| recorded(&json!({ "ssh_hostkey": v })).map(str::to_owned);
        assert_eq!(of(json!(A)).as_deref(), Some(A));
        for bad in [
            format!("{A} root@host"),
            format!("{A}\n"),
            format!(" {A}"),
            A.replace(' ', "  "),
            A[..60].to_owned(),
            SK.to_owned(),
        ] {
            assert_eq!(of(json!(bad)), None, "reason: {bad:?}");
        }
        assert_eq!(of(json!(null)), None);
        assert_eq!(recorded(&json!({})), None);
    }

    #[test]
    fn a_key_two_sites_have_is_neither_s() {
        let d = Scratch::new("hostkey");
        let put = |n: &str, v: &str| std::fs::write(d.0.join(n), v).unwrap();
        let rec = |k: &str| json!({ "ssh_hostkey": k }).to_string();
        let own = |c: &str| own(&d.0, c, &plain);
        put("site1.json", &rec(A));
        put("site2.json", &rec(B));
        put("site3.json", "{}");
        put("site4.json.old", &rec(A));
        assert_eq!(own("site1").as_deref(), Ok(A));
        assert_eq!(own("site3"), Err("hostkey_missing"));
        assert_eq!(own("site9"), Err("hostkey_unread"));
        assert_eq!(own("../site1"), Err("hostkey_unread"));
        put("site5.json", &rec(A));
        assert_eq!(own("site1"), Err("hostkey_shared"));
        assert_eq!(own("site5"), Err("hostkey_shared"));
        assert_eq!(own("site2").as_deref(), Ok(B));
        put("site5.json", "{");
        assert_eq!(own("site1"), Err("hostkey_unread"), "reason: may_be_it");
    }
}
