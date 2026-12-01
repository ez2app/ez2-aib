//! A Windows access list read as SDDL (what `icacls /save` writes, in UTF-16): SIDs, never account
//! names. andywin r13 (11-30): the computer's name is Chinese, `icacls` prints names in the console
//! code page (CP950), aibd read them as UTF-8, and the garbled name it then gave back to `icacls
//! /remove` matched no account (exit 1332) and never equalled the owner's own name, so a key that
//! was the owner's alone was called open. Plain text here so it is tested on every system.

/// One access entry: its type (`A` allow, `D` deny, `OA`, `OD` …), its flags and its SID as SDDL
/// writes it (`S-1-…` or a two-letter alias such as `SY`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ace<'a> {
    pub kind: &'a str,
    pub flags: &'a str,
    pub sid: &'a str,
}

/// The DACL's entries (`D:` up to `S:` or the end). `None`: no DACL, or an entry not of the
/// six-field shape.
pub fn dacl_aces(sddl: &str) -> Option<Vec<Ace<'_>>> {
    let d = &sddl[sddl.find("D:")? + 2..];
    let d = d.find("S:").map_or(d, |i| &d[..i]);
    let mut out = Vec::new();
    for part in d.split('(').skip(1) {
        let ace = part.split(')').next()?;
        let f: Vec<&str> = ace.split(';').collect();
        if f.len() < 6 {
            return None;
        }
        out.push(Ace {
            kind: f[0],
            flags: f[1],
            sid: f[5],
        });
    }
    Some(out)
}

/// The numeric SID of an SDDL SID: `S-1-…` as it is, a well-known alias as its number; `None`
/// for an alias not listed (it is then never guessed at).
pub fn full_sid(sid: &str) -> Option<String> {
    if sid.starts_with("S-1-") {
        return Some(sid.to_owned());
    }
    let n = match sid {
        "SY" => "S-1-5-18",
        "BA" => "S-1-5-32-544",
        "BU" => "S-1-5-32-545",
        "BG" => "S-1-5-32-546",
        "AU" => "S-1-5-11",
        "WD" => "S-1-1-0",
        "CO" => "S-1-3-0",
        "CG" => "S-1-3-1",
        "OW" => "S-1-3-4",
        "LS" => "S-1-5-19",
        "NS" => "S-1-5-20",
        "IU" => "S-1-5-4",
        "SU" => "S-1-5-6",
        "AN" => "S-1-5-7",
        "PS" => "S-1-5-10",
        "NU" => "S-1-5-2",
        "AC" => "S-1-15-2-1",
        _ => return None,
    };
    Some(n.to_owned())
}

/// The owner's numeric SID (`O:` up to the next `G:` / `D:` / `S:` or the end); `None` when the
/// string has no owner or an alias not listed (3e53b SID review L1: another account as owner can
/// rewrite the list, so a list with no owner read is not judged good).
pub fn owner_sid(sddl: &str) -> Option<String> {
    let o = &sddl[sddl.find("O:")? + 2..];
    let end = ["G:", "D:", "S:"]
        .iter()
        .filter_map(|m| o.find(m))
        .min()
        .unwrap_or(o.len());
    full_sid(&o[..end])
}

/// `sddl` with its owner and every entry's SID as a number: an alias in [`full_sid`]'s list as
/// that number, any other alias as `resolve` gives it (on Windows the OS: the aliases relative to
/// the computer or its domain, `LA` the built-in Administrator, have no fixed number; #909 CI,
/// ebab8 12-01 09:17). An alias neither knows is left as it is, and the judging below refuses it.
pub fn numeric(sddl: &str, resolve: impl Fn(&str) -> Option<String>) -> String {
    let num = |s: &str| -> String {
        if s.starts_with("S-1-") {
            return s.to_owned();
        }
        full_sid(s)
            .or_else(|| resolve(s))
            .filter(|n| n.starts_with("S-1-"))
            .unwrap_or_else(|| s.to_owned())
    };
    let (head, list) = sddl.split_at(sddl.find("D:").unwrap_or(sddl.len()));
    let head = match head.strip_prefix("O:") {
        Some(o) => {
            let end = o.find("G:").unwrap_or(o.len());
            let g = &o[end..];
            let g = match g.strip_prefix("G:") {
                Some(gs) => format!("G:{}", num(gs)),
                None => g.to_owned(),
            };
            format!("O:{}{g}", num(&o[..end]))
        }
        None => head.to_owned(),
    };
    let mut parts = list.split('(');
    let mut out = format!("{head}{}", parts.next().unwrap_or(""));
    for p in parts {
        out.push('(');
        match p.split_once(')') {
            Some((ace, tail)) => {
                let mut f: Vec<String> = ace.split(';').map(str::to_owned).collect();
                if let Some(sid) = f.get_mut(5) {
                    *sid = num(sid);
                }
                out.push_str(&f.join(";"));
                out.push(')');
                out.push_str(tail);
            }
            None => out.push_str(p),
        }
    }
    out
}

fn is_allow(kind: &str) -> bool {
    matches!(kind, "A" | "OA" | "XA" | "ZA")
}

/// Owner-only: the owner is `me` (a numeric SID), and at least one entry, every entry allowing
/// `me` and nobody else. `Err` says what was there, by SID.
pub fn owner_only(sddl: &str, me: &str) -> Result<(), String> {
    if !owner_sid(sddl).is_some_and(|o| o.eq_ignore_ascii_case(me)) {
        return Err(format!("not owned by this account: {sddl}"));
    }
    let aces = dacl_aces(sddl).ok_or_else(|| format!("no access list read: {sddl}"))?;
    let mine = |a: &Ace<'_>| {
        is_allow(a.kind) && full_sid(a.sid).is_some_and(|s| s.eq_ignore_ascii_case(me))
    };
    if !aces.is_empty() && aces.iter().all(mine) {
        Ok(())
    } else {
        Err(format!("not owner-only ({} entries): {sddl}", aces.len()))
    }
}

/// The numeric SIDs, other than `me`, that have an entry (to take away after the owner's own
/// grant). `Err`: an entry whose SID is an alias not listed in [`full_sid`].
pub fn others(sddl: &str, me: &str) -> Result<Vec<String>, String> {
    let aces = dacl_aces(sddl).ok_or_else(|| format!("no access list read: {sddl}"))?;
    let mut out: Vec<String> = Vec::new();
    for a in aces {
        let s = full_sid(a.sid).ok_or_else(|| format!("unknown SID alias {}", a.sid))?;
        if !s.eq_ignore_ascii_case(me) && !out.contains(&s) {
            out.push(s);
        }
    }
    Ok(out)
}

/// OpenSSH's rule for a private key on Windows (partner key renew M5): the owner and every allow
/// entry are `me`, SYSTEM or Administrators. `None`: nothing read (no owner or no entries).
pub fn owner_system_admins(sddl: &str, me: &str) -> Option<bool> {
    let trusted = |s: &str| s.eq_ignore_ascii_case(me) || s == "S-1-5-18" || s == "S-1-5-32-544";
    let owner = owner_sid(sddl)?;
    let aces = dacl_aces(sddl)?;
    if aces.is_empty() {
        return None;
    }
    Some(
        trusted(&owner)
            && aces
                .iter()
                .filter(|a| is_allow(a.kind))
                .all(|a| full_sid(a.sid).is_some_and(|s| trusted(&s))),
    )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;

    const ME: &str = "S-1-5-21-1-2-3-1001";

    /// r13: the owner's alone is judged by SID (whatever the account's name is in any code
    /// page); another reader, an inherited one, or none at all is not.
    #[test]
    fn owner_only_is_judged_by_sid() {
        assert!(owner_only(&format!("O:{ME}D:PAI(A;;FA;;;{ME})"), ME).is_ok());
        assert!(owner_only(&format!("O:{ME}G:{ME}D:PAI(A;OICI;FA;;;{ME})"), ME).is_ok());
        assert!(owner_only(&format!("O:{ME}D:PAI(A;;FA;;;{ME})(A;;FR;;;WD)"), ME).is_err());
        assert!(owner_only(&format!("O:{ME}D:AI(A;ID;FA;;;{ME})(A;ID;FA;;;SY)"), ME).is_err());
        assert!(
            owner_only(&format!("O:{ME}D:PAI"), ME).is_err(),
            "nobody at all"
        );
        assert!(owner_only(&format!("O:{ME}D:PAI(D;;FA;;;{ME})"), ME).is_err());
        assert!(owner_only("O:SY", ME).is_err());
    }

    /// 3e53b SID review L1: the list alone is not enough; the owner must be this account (another
    /// owner can rewrite the list), and a string with no owner is not judged good.
    #[test]
    fn owner_only_needs_this_account_as_owner() {
        let list = format!("D:PAI(A;;FA;;;{ME})");
        assert!(owner_only(&list, ME).is_err(), "reason: no_owner_taken");
        for other in ["BA", "SY", "S-1-5-21-1-2-3-1002", "ZZ"] {
            assert!(
                owner_only(&format!("O:{other}{list}"), ME).is_err(),
                "reason: owner_{other}_taken"
            );
        }
        assert_eq!(owner_sid(&format!("O:{ME}G:SY{list}")).as_deref(), Some(ME));
        assert_eq!(owner_sid("O:BAD:PAI").as_deref(), Some("S-1-5-32-544"));
    }

    /// r13: what set_owner_only takes away is said by numeric SID (`icacls /remove *S-1-…`),
    /// never by a name read back from icacls; an alias not known stops it.
    #[test]
    fn the_others_are_numeric_sids() {
        let s = format!(
            "O:{ME}D:PAI(A;;FA;;;{ME})(A;;FA;;;SY)(A;;FA;;;BA)(A;;FR;;;S-1-5-21-9-9-9-500)"
        );
        assert_eq!(
            others(&s, ME).unwrap(),
            ["S-1-5-18", "S-1-5-32-544", "S-1-5-21-9-9-9-500"]
        );
        assert!(others(&format!("D:PAI(A;;FA;;;{ME})"), ME)
            .unwrap()
            .is_empty());
        assert!(others(&format!("D:PAI(A;;FA;;;{ME})(A;;FA;;;ZZ)"), ME).is_err());
    }

    /// #909 CI (ebab8 12-01 09:17): on the built-in Administrator the owner and the entry read
    /// `LA`, which has no fixed number; with the number the OS gives it the file is this
    /// account's alone; an alias the OS does not know stays and is refused; numbers and listed
    /// aliases are written as numbers.
    #[test]
    fn a_computer_relative_alias_is_judged_by_the_number_the_os_gives_it() {
        const ADMIN: &str = "S-1-5-21-7-8-9-500";
        let os = |a: &str| (a == "LA").then(|| ADMIN.to_owned());
        let raw = "O:LAG:SYD:PAI(A;;FA;;;LA)";
        assert!(
            owner_only(raw, ADMIN).is_err(),
            "reason: alias_unread_before"
        );
        let n = numeric(raw, os);
        assert_eq!(
            n,
            format!("O:{ADMIN}G:S-1-5-18D:PAI(A;;FA;;;{ADMIN})"),
            "reason: rewritten"
        );
        assert!(owner_only(&n, ADMIN).is_ok(), "reason: admin_alone");
        assert!(
            others(&n, ADMIN).unwrap().is_empty(),
            "reason: admin_others"
        );
        // the same alias for another account is somebody else
        assert!(owner_only(&n, ME).is_err(), "reason: la_is_not_me");
        // a default list on that account: SYSTEM and Administrators are taken away by number
        let n = numeric("O:LAD:PAI(A;;FA;;;SY)(A;;FA;;;BA)(A;;FA;;;LA)", os);
        assert_eq!(
            others(&n, ADMIN).unwrap(),
            ["S-1-5-18", "S-1-5-32-544"],
            "reason: default_list"
        );
        // not known to the OS: left, and refused
        let n = numeric("O:LAD:PAI(A;;FA;;;ZZ)", |_| None);
        assert_eq!(n, "O:LAD:PAI(A;;FA;;;ZZ)", "reason: unknown_left");
        assert!(owner_only(&n, ADMIN).is_err() && others(&n, ADMIN).is_err());
        // a resolver that answers something not a SID is not taken
        let n = numeric("O:LAD:PAI(A;;FA;;;LA)", |_| {
            Some("Administrator".to_owned())
        });
        assert_eq!(n, "O:LAD:PAI(A;;FA;;;LA)", "reason: name_not_sid");
        assert!(
            owner_only(&n, ADMIN).is_err(),
            "reason: name_not_sid_refused"
        );
        // nothing to change
        let s = format!("O:{ME}D:PAI(A;OICI;FA;;;{ME})");
        assert_eq!(numeric(&s, os), s, "reason: numbers_kept");
    }

    /// M5: the user folder's default list (owner, SYSTEM, Administrators) passes like OpenSSH
    /// lets it; one more reader does not; a deny entry is not a reader; nothing read ⇒ None.
    #[test]
    fn reach_key_list_is_judged_like_openssh() {
        let default = format!("O:{ME}G:{ME}D:PAI(A;;FA;;;SY)(A;;FA;;;BA)(A;;FA;;;{ME})");
        assert_eq!(owner_system_admins(&default, ME), Some(true));
        let long = format!("O:BAD:(A;;FA;;;S-1-5-18)(A;;FA;;;S-1-5-32-544)(A;ID;FA;;;{ME})");
        assert_eq!(owner_system_admins(&long, ME), Some(true));
        for other in ["BU", "WD", "AU", "S-1-5-21-1-2-3-1002"] {
            let s = format!("O:{ME}D:PAI(A;;FA;;;{ME})(A;;FR;;;{other})");
            assert_eq!(owner_system_admins(&s, ME), Some(false), "{other}");
        }
        let deny = format!("O:SYD:PAI(D;;FA;;;WD)(A;;FA;;;{ME})");
        assert_eq!(owner_system_admins(&deny, ME), Some(true));
        assert_eq!(owner_system_admins("O:SY", ME), None);
    }

    /// 3e53b SID review L1: OpenSSH's rule judges the owner too: me / SYSTEM / Administrators
    /// pass, anyone else does not, and no owner read is nothing read.
    #[test]
    fn reach_key_owner_is_me_system_or_admins() {
        let list = format!("D:PAI(A;;FA;;;{ME})");
        for ok in [ME, "SY", "BA", "S-1-5-18"] {
            assert_eq!(
                owner_system_admins(&format!("O:{ok}{list}"), ME),
                Some(true),
                "reason: owner_{ok}_refused"
            );
        }
        for other in ["BU", "WD", "S-1-5-21-1-2-3-1002"] {
            assert_eq!(
                owner_system_admins(&format!("O:{other}{list}"), ME),
                Some(false),
                "reason: owner_{other}_taken"
            );
        }
        assert_eq!(
            owner_system_admins(&list, ME),
            None,
            "reason: no_owner_read"
        );
    }
}
