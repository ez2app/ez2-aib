//! Each site's own SSH host key (DESIGN-site-container r3 §2b). `pct clone` copies the template's
//! host keys into every site, so without this one site could pass for another. The container's root
//! makes a new ed25519 key (the private half never leaves the container), the other kinds go, and the
//! key counts only once the **running** sshd shows it, asked from inside the container: the host is
//! not let in to port 22 for this. Then the public key goes into the site's record as
//! [`FIELD`], `ssh-ed25519 <base64>`. A record has the field only that way, so two sites whose
//! records differ have different keys.
use std::path::Path;

use base64::Engine as _;
use serde_json::{json, Value};

use crate::sshkeyhost::Exec;
use aib_cloud::site::valid_code;
use aib_cloud::sshkey::valid_ssh_key;

/// The record's field: the whole public key, so a known_hosts line can be made from it.
pub const FIELD: &str = "ssh_hostkey";
const KIND: &str = "ssh-ed25519 ";
/// The wire form of an ed25519 public key: the name's length and the name, 32, the key.
const WIRE_HEAD: &[u8] = b"\0\0\0\x0bssh-ed25519\0\0\0\x20";
const OUT_MAX: usize = 16 * 1024;
const SECS: u64 = 60;

/// Makes the key. `OLD <key>` = each public key there was, `NEW <key>` = the new one read from its
/// private half, `RC=0` only when everything before it worked. The private half is moved in first; a
/// kill anywhere leaves a record without the key, and the next run makes another.
const CT_MAKE: &str = r#"d=/etc/ssh; k=$d/ssh_host_ed25519_key; t=$d/.ez2-hostkey.new
umask 077
for f in "$d"/ssh_host_*_key; do [ -f "$f" ] && [ ! -L "$f" ] || continue
p=$(ssh-keygen -y -P '' -f "$f" </dev/null 2>/dev/null) && echo "OLD $p"; done
rm -f -- "$t" "$t.pub" || { echo RC=stage_failed; exit 0; }
ssh-keygen -q -t ed25519 -N '' -C '' -f "$t" </dev/null >/dev/null 2>&1 || { echo RC=keygen_failed; exit 0; }
p=$(ssh-keygen -y -P '' -f "$t" </dev/null 2>/dev/null) || { echo RC=keygen_failed; exit 0; }
chown 0:0 "$t" "$t.pub" && chmod 0600 "$t" && chmod 0644 "$t.pub" && sync "$t" "$t.pub" || { echo RC=stage_failed; exit 0; }
mv -f -- "$t" "$k" && mv -f -- "$t.pub" "$k.pub" || { echo RC=swap_failed; exit 0; }
for f in "$d"/ssh_host_*_key "$d"/ssh_host_*_key.pub; do
case "$f" in "$k"|"$k.pub") ;; *) rm -f -- "$f" || { echo RC=old_key_left; exit 0; } ;; esac; done
sync "$d" || { echo RC=sync_failed; exit 0; }
if systemctl is-active --quiet ssh.service; then systemctl restart ssh.service || { echo RC=restart_failed; exit 0; }; fi
echo "NEW $p"
echo RC=0"#;

/// The ed25519 key the running sshd shows. Another kind is not asked for: an update of the package may
/// make one again, the site's own, and the connection settings take ed25519 only (design r4 §2b). Port 22 is root's: the site's user cannot answer
/// there. A restarted sshd may need a moment.
const CT_SHOWN: &str = r#"for i in 1 2 3 4 5; do
o=$(ssh-keyscan -T 3 -t ed25519 127.0.0.1 2>/dev/null) && [ -n "$o" ] && break; o=; sleep 1; done
printf '%s\n' "$o"; echo RC=0"#;

/// `ssh-ed25519 <base64>` and nothing else, its base64 one real ed25519 key.
fn key_ok(s: &str) -> bool {
    s.strip_prefix(KIND)
        .and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok())
        .is_some_and(|w| w.len() == WIRE_HEAD.len() + 32 && w.starts_with(WIRE_HEAD))
}

/// The key a site's record names; `None` = the site has no key of its own yet.
pub fn recorded(rec: &Value) -> Option<&str> {
    // integ next-r21d (18992 12-11): this file came twice, the writer here (9c480f2998) and the
    // reader ssh people use (r21d); r21d's rule is kept as it was: valid_ssh_key reads the wire form
    // too, so 9c480f2998's own cases hold, and r21d's knife SP16 still has its line
    let line = rec.get(FIELD)?.as_str()?;
    let key = valid_ssh_key(line).ok()?;
    (line.starts_with("ssh-ed25519 ") && key.line == line).then_some(line)
}

/// The largest record read.
const RECORD_MAX: usize = 256 * 1024;

/// The host key of `code`, when no other site on this host has the same (ssh people, r21d).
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

/// Runs one script in the container and gives its lines back without the last, which must be `RC=0`.
type InCt<'a> = dyn FnMut(&str) -> Result<Vec<u8>, String> + 'a;

fn lines(ct: &mut InCt, script: &str) -> Result<Vec<String>, String> {
    let out = String::from_utf8(ct(script)?).map_err(|_| "hostkey_answer_unread".to_owned())?;
    let mut l: Vec<String> = out.lines().map(|s| s.trim_end().to_owned()).collect();
    match l.pop().as_deref() {
        Some("RC=0") => Ok(l),
        Some(w)
            if w.strip_prefix("RC=")
                .is_some_and(|w| w.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')) =>
        {
            Err(format!("hostkey_{}", &w[3..]))
        }
        _ => Err("hostkey_answer_unread".to_owned()),
    }
}

/// The one ed25519 key the running sshd shows. More than one, none: an error.
fn shown(ct: &mut InCt) -> Result<String, String> {
    let l = lines(ct, CT_SHOWN)?;
    let keys: Vec<&str> = l
        .iter()
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
        .map(|s| s.split_once(' ').map_or("", |(_, k)| k))
        .collect();
    match keys[..] {
        [k] if key_ok(k) => Ok(k.to_owned()),
        [] => Err("hostkey_not_shown".to_owned()),
        _ => Err("hostkey_shown_other".to_owned()),
    }
}

/// Makes the key in the container and has the running sshd show it. `taken` = the other sites' keys.
fn fresh(ct: &mut InCt, taken: &[String]) -> Result<String, String> {
    let l = lines(ct, CT_MAKE)?;
    let (last, before) = l.split_last().ok_or("hostkey_answer_unread")?;
    let new = last
        .strip_prefix("NEW ")
        .filter(|k| key_ok(k))
        .ok_or("hostkey_answer_unread")?;
    let same = |o: &String| {
        o.strip_prefix("OLD ")
            .is_some_and(|o| o.split(' ').take(2).eq(new.split(' ')))
    };
    if before.iter().any(same) || taken.iter().any(|t| t == new) {
        return Err("hostkey_not_new".to_owned());
    }
    if shown(ct)? != new {
        return Err("hostkey_shown_other".to_owned());
    }
    Ok(new.to_owned())
}

/// The keys the other sites' records name. A folder or a record that does not read is an error: a key
/// that could not be compared is not known to be a site's own.
fn others(records: &Path, code: &str) -> Result<Vec<String>, String> {
    let all = crate::sitecreatecmd::read_records(records).ok_or("site_records_unread")?;
    Ok(all
        .iter()
        .filter(|r| r.get("site").and_then(Value::as_str) != Some(code))
        .filter_map(|r| recorded(r).map(str::to_owned))
        .collect())
}

/// Opening a site: the last part of the identity step, before any name leads to the site. The key goes
/// into the opening's record, which the step writes when it is done; [`carry`] takes it on from there.
pub fn create_step(
    runner: &mut impl crate::sitecreatecmd::Runner,
    records: &Path,
    code: &str,
    ct: u32,
    record: &mut Value,
) -> Result<(), String> {
    let taken = others(records, code)?;
    let n = ct.to_string();
    let mut in_ct = |script: &str| {
        let argv: Vec<String> = ["pct", "exec", &n, "--", "/bin/sh", "-c", script]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        runner.run(&argv).map(String::into_bytes)
    };
    record[FIELD] = json!(fresh(&mut in_ct, &taken)?);
    Ok(())
}

/// From the opening's record into the new site's.
pub fn carry(opening: &Value, record: &mut Value) {
    if let Some(k) = recorded(opening) {
        record[FIELD] = json!(k);
    }
}

fn in_site<'a>(exec: &'a dyn Exec, vmid: u32) -> impl FnMut(&str) -> Result<Vec<u8>, String> + 'a {
    let n = vmid.to_string();
    move |script| {
        exec.run(
            &["/usr/sbin/pct", "exec", &n, "--", "/bin/sh", "-c", script],
            b"",
            OUT_MAX,
            SECS,
        )
    }
}

/// The site's record, only when it is this site's and this container's.
fn site_record(records: &Path, code: &str, vmid: u32) -> Result<Value, String> {
    if !aib_cloud::site::valid_code(code) {
        return Err("site_code".to_owned());
    }
    let text = std::fs::read_to_string(records.join(format!("{code}.json")))
        .map_err(|_| "site_record_unread")?;
    let rec: Value = serde_json::from_str(&text).map_err(|_| "site_record_unread")?;
    let its = rec.get("site").and_then(Value::as_str) == Some(code)
        && rec.get("ct").and_then(Value::as_u64) == Some(u64::from(vmid));
    if its {
        Ok(rec)
    } else {
        Err("site_record_other".to_owned())
    }
}

fn own_shown(exec: &dyn Exec, records: &Path, code: &str, vmid: u32) -> Result<bool, String> {
    let rec = site_record(records, code, vmid)?;
    let Some(key) = recorded(&rec) else {
        return Ok(false);
    };
    if others(records, code)?.iter().any(|k| k == key) {
        return Ok(false);
    }
    Ok(shown(&mut in_site(exec, vmid))? == key)
}

/// Asked before anybody is let in: the running sshd shows the key the site's record names, and no other
/// site's record names it. Read only; whatever does not read or answer in time is `false`.
pub fn own_host_key(exec: &dyn Exec, records: &Path, code: &str, vmid: u32) -> bool {
    own_shown(exec, records, code, vmid).unwrap_or(false)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ensured {
    /// it had its own, nothing was changed
    Kept,
    /// a new one: whoever connected before has to take the new connection settings
    Renewed,
}

/// For a site that is there already; the caller holds the host lock. A site whose own key cannot be
/// asked for (the container does not answer) is an error, not a reason to make another.
pub fn ensure_own(
    exec: &dyn Exec,
    records: &Path,
    code: &str,
    vmid: u32,
) -> Result<Ensured, String> {
    let mut rec = site_record(records, code, vmid)?;
    let taken = others(records, code)?;
    let mut ct = in_site(exec, vmid);
    if let Some(key) = recorded(&rec).filter(|k| !taken.iter().any(|t| t == k)) {
        match shown(&mut ct) {
            Ok(k) if k == key => return Ok(Ensured::Kept),
            Ok(_) => {}
            Err(w) if w == "hostkey_shown_other" => {}
            Err(w) => return Err(w),
        }
    }
    rec[FIELD] = json!(fresh(&mut ct, &taken)?);
    crate::sitecreatecmd::write_record(records, code, &rec)?;
    Ok(Ensured::Renewed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::path::PathBuf;

    const CODE: &str = "s-hk1test";
    const CT: u32 = 131;

    fn key(n: u8) -> String {
        let mut w = WIRE_HEAD.to_vec();
        w.extend([n; 32]);
        format!(
            "{KIND}{}",
            base64::engine::general_purpose::STANDARD.encode(w)
        )
    }

    /// A container: the key in its file, the key its sshd shows, the next one it makes.
    struct Ct {
        file: RefCell<String>,
        shows: RefCell<String>,
        next: RefCell<String>,
        /// the restart takes: sshd shows the new file
        restarts: bool,
        /// a second key is shown too
        second: bool,
        make_rc: &'static str,
        dead: bool,
        made: Cell<u32>,
    }

    fn ct(now: &str, next: &str) -> Ct {
        Ct {
            file: RefCell::new(now.to_owned()),
            shows: RefCell::new(now.to_owned()),
            next: RefCell::new(next.to_owned()),
            restarts: true,
            second: false,
            make_rc: "0",
            dead: false,
            made: Cell::new(0),
        }
    }

    impl Ct {
        fn answer(&self, argv: &[&str]) -> Result<String, String> {
            assert_eq!(argv[1..6], ["exec", "131", "--", "/bin/sh", "-c"]);
            assert_eq!(argv.len(), 7);
            if self.dead {
                return Err("timed out".to_owned());
            }
            if argv[6] == CT_SHOWN {
                let more = if self.second {
                    format!("127.0.0.1 {}\n", key(9))
                } else {
                    String::new()
                };
                let k = self.shows.borrow();
                return Ok(format!(
                    "# 127.0.0.1:22 SSH-2.0-OpenSSH\n127.0.0.1 {k}\n{more}RC=0\n"
                ));
            }
            assert_eq!(argv[6], CT_MAKE);
            self.made.set(self.made.get() + 1);
            if self.make_rc != "0" {
                return Ok(format!("RC={}\n", self.make_rc));
            }
            let (old, new) = (self.file.borrow().clone(), self.next.borrow().clone());
            *self.file.borrow_mut() = new.clone();
            if self.restarts {
                *self.shows.borrow_mut() = new.clone();
            }
            Ok(format!("OLD {old} root@template\nNEW {new}\nRC=0\n"))
        }
    }

    impl Exec for Ct {
        fn run(&self, argv: &[&str], _: &[u8], _: usize, secs: u64) -> Result<Vec<u8>, String> {
            assert!(secs <= 60);
            assert_eq!(argv[0], "/usr/sbin/pct");
            self.answer(argv).map(String::into_bytes)
        }
    }

    impl crate::sitecreatecmd::Runner for &Ct {
        fn run(&mut self, argv: &[String]) -> Result<String, String> {
            self.answer(&argv.iter().map(String::as_str).collect::<Vec<_>>())
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("aib-hostkey-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn put(records: &Path, code: &str, ct: u32, key: Option<&str>) {
        let mut rec = json!({"site": code, "ct": ct, "tenant_id": "t-acme1"});
        if let Some(k) = key {
            rec[FIELD] = json!(k);
        }
        crate::sitecreatecmd::write_record(records, code, &rec).unwrap();
    }

    fn saved(records: &Path) -> Option<String> {
        recorded(&site_record(records, CODE, CT).unwrap()).map(str::to_owned)
    }

    #[test]
    fn only_one_whole_ed25519_key_is_a_recorded_key() {
        let good = key(1);
        assert_eq!(recorded(&json!({ FIELD: good })), Some(good.as_str()));
        let long = format!("{good} root@template");
        for bad in [
            "",
            "ssh-ed25519 ",
            "ssh-ed25519 AAAA",
            "ssh-rsa AAAAB3Nz",
            long.as_str(),
        ] {
            assert_eq!(recorded(&json!({ FIELD: bad })), None, "{bad:?}");
        }
        assert_eq!(recorded(&json!({})), None);
    }

    #[test]
    fn a_new_site_gets_a_key_of_its_own_and_its_record_keeps_it() {
        let d = scratch("create");
        put(&d, "s-other", 126, Some(&key(7)));
        let c = ct(&key(1), &key(2));
        let mut opening = json!({"site": CODE});
        create_step(&mut &c, &d, CODE, CT, &mut opening).unwrap();
        assert_eq!(recorded(&opening), Some(key(2).as_str()));
        let mut full = json!({"site": CODE});
        carry(&opening, &mut full);
        assert_eq!(recorded(&full), Some(key(2).as_str()));
        let mut none = json!({});
        carry(&json!({}), &mut none);
        assert_eq!(none, json!({}));
    }

    #[test]
    fn a_key_that_is_the_template_s_or_another_site_s_is_refused() {
        let d = scratch("same");
        put(&d, "s-other", 126, Some(&key(7)));
        for k in [key(1), key(7)] {
            let mut rec = json!({});
            let c = ct(&key(1), &k);
            let e = create_step(&mut &c, &d, CODE, CT, &mut rec).unwrap_err();
            assert_eq!(e, "hostkey_not_new");
            assert_eq!(rec, json!({}));
        }
        // a record that does not read cannot be compared: nothing is made
        std::fs::write(d.join("cut.json"), "{").unwrap();
        let c = ct(&key(1), &key(2));
        let e = create_step(&mut &c, &d, CODE, CT, &mut json!({})).unwrap_err();
        assert_eq!((e.as_str(), c.made.get()), ("site_records_unread", 0));
    }

    #[test]
    fn a_key_the_running_sshd_does_not_show_is_not_recorded() {
        let d = scratch("shown");
        put(&d, CODE, CT, None);
        let mut c = ct(&key(1), &key(2));
        c.restarts = false;
        assert_eq!(
            ensure_own(&c, &d, CODE, CT).unwrap_err(),
            "hostkey_shown_other"
        );
        let mut c = ct(&key(1), &key(2));
        c.second = true;
        assert_eq!(
            ensure_own(&c, &d, CODE, CT).unwrap_err(),
            "hostkey_shown_other"
        );
        let mut c = ct(&key(1), &key(2));
        c.make_rc = "restart_failed";
        assert_eq!(
            ensure_own(&c, &d, CODE, CT).unwrap_err(),
            "hostkey_restart_failed"
        );
        assert_eq!(saved(&d), None);
    }

    #[test]
    fn a_site_there_already_is_renewed_once_and_then_kept() {
        let d = scratch("ensure");
        put(&d, CODE, CT, None);
        let c = ct(&key(1), &key(2));
        assert!(!own_host_key(&c, &d, CODE, CT));
        assert_eq!(ensure_own(&c, &d, CODE, CT), Ok(Ensured::Renewed));
        assert!(own_host_key(&c, &d, CODE, CT));
        assert_eq!(ensure_own(&c, &d, CODE, CT), Ok(Ensured::Kept));
        assert_eq!(c.made.get(), 1);
        let rec = site_record(&d, CODE, CT).unwrap();
        assert_eq!(rec["tenant_id"], "t-acme1", "the rest of the record stays");
        // put back from a backup with the old key: not its own any more, renewed when asked
        *c.shows.borrow_mut() = key(1);
        *c.next.borrow_mut() = key(3);
        assert!(!own_host_key(&c, &d, CODE, CT));
        assert_eq!(ensure_own(&c, &d, CODE, CT), Ok(Ensured::Renewed));
        assert_eq!(saved(&d), Some(key(3)));
    }

    #[test]
    fn a_key_two_records_name_is_nobody_s_own() {
        let d = scratch("twice");
        put(&d, CODE, CT, Some(&key(1)));
        let c = ct(&key(1), &key(2));
        assert!(own_host_key(&c, &d, CODE, CT));
        put(&d, "s-other", 126, Some(&key(1)));
        assert!(!own_host_key(&c, &d, CODE, CT));
        assert_eq!(ensure_own(&c, &d, CODE, CT), Ok(Ensured::Renewed));
        assert!(own_host_key(&c, &d, CODE, CT));
    }

    #[test]
    fn no_answer_or_another_container_is_no_and_makes_nothing() {
        let d = scratch("dead");
        put(&d, CODE, CT, Some(&key(1)));
        let mut c = ct(&key(1), &key(2));
        assert!(!own_host_key(&c, &d, CODE, 132));
        assert_eq!(
            ensure_own(&c, &d, CODE, 132).unwrap_err(),
            "site_record_other"
        );
        assert!(!own_host_key(&c, &d, "../x", CT));
        c.dead = true;
        assert!(!own_host_key(&c, &d, CODE, CT));
        assert_eq!(ensure_own(&c, &d, CODE, CT).unwrap_err(), "timed out");
        assert_eq!(c.made.get(), 0);
        assert_eq!(saved(&d), Some(key(1)));
    }

    // ---- the reader's (r21d, ssh people)
    use crate::stoplist::tests::Scratch;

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
    #[allow(clippy::unwrap_used)]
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
    #[allow(clippy::unwrap_used)]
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
