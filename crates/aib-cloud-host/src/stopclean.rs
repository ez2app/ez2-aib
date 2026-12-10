// SPDX-License-Identifier: Apache-2.0
//! Cleaning up after a stopped key, under the host lock (DESIGN-stop-computer-member r3 §4 step 8,
//! §5a). It is shut out already ([`crate::stopkeys`]); what is left is the roster, the containers'
//! files and the hop. The steps at a site are those of `site ssh-key remove`
//! ([`crate::sshkeycmd::remove`]); its tests hold the tests of this file too, with their host.
//! Linux host only; nothing here is for Windows.

use crate::opstore::Held;
use crate::sshkeycmd::{
    close_records, ct_in_turn, key_of, log_line, note, refused, revoke_at, roster_of, CmdBad,
    Cutting, Removed, SshHost,
};
use crate::sshkeyopen::{Book, Found, Open};

/// Cleans up after a key on the stopped list (DESIGN-stop-computer-member r3 §4 step 8, §5a): the
/// roster writes it revoked and its lines go from the containers, as a remove does, but nobody is
/// asked who wants it: the line on the list is what it goes by. `marked`: the sites it was shut
/// out of ([`crate::stopmarks`]); an add killed half-way may have left its line at one the roster
/// does not name.
///
/// The timer does this again every minute until it ends well, so what is already as it should be
/// is not written again, and a site's connections are cut only when a line went just now.
/// Done only with `ct_skipped` 0: a stopped container's file still holds the line.
pub fn clean_stopped(
    host: &mut dyn SshHost,
    held: &Held,
    tenant: &str,
    fp: &str,
    marked: &[String],
    now: &str,
) -> Result<Removed, CmdBad> {
    let r = clean_steps(host, held, tenant, fp, marked, now);
    let result = match &r {
        Ok(d) => d.log_word(),
        Err(e) => e.word(),
    };
    let line = log_line(now, "stop", "-", "-", fp, "-", &result);
    host.log(&line);
    r
}

fn clean_steps(
    host: &mut dyn SshHost,
    held: &Held,
    tenant: &str,
    fp: &str,
    marked: &[String],
    now: &str,
) -> Result<Removed, CmdBad> {
    let roster = roster_of(host, tenant)?;
    let book = Book::beside(&held.paths().lock);
    let open = book.of_tenant(tenant).unwrap_or_default();
    let listed = key_of(&roster, fp);
    let mut sites: Vec<String> = marked.to_vec();
    sites.extend(listed.iter().flat_map(|k| k.1.clone()));
    sites.extend(
        open.iter()
            .flatten()
            .filter(|o| o.fp == fp)
            .flat_map(Open::sites),
    );
    sites.sort();
    sites.dedup();
    let mut failed: Option<String> = None;
    let mut done = Removed::default();
    let new_roster = match listed.as_ref().and_then(|k| k.1.first()) {
        Some(code) => {
            aib_cloud::sshkeyplan::plan_finish_remove(&roster, Some(tenant), code, fp, now)
                .map_err(|b| refused(b.as_str()))?
        }
        None => roster.clone(),
    };
    let text = serde_json::to_string_pretty(&new_roster).map_err(|_| refused("roster_unread"))?;
    let codes: Vec<&str> = sites.iter().map(String::as_str).collect();
    let read = aib_cloud::roster::parse(&text, &codes).map_err(|_| refused("roster_unread"))?;
    if new_roster != roster
        && host
            .write_roster(held, tenant, &format!("{text}\n"))
            .is_err()
    {
        note(&mut failed, "roster_write");
    }
    let body = match listed {
        Some((b, _)) => Some(b),
        None => body_of(
            host,
            held,
            tenant,
            fp,
            &sites,
            &open,
            &mut failed,
            &mut done,
        ),
    };
    if let Some(base64) = body {
        done.ct_skipped = 0; // counted by revoke_at from here
        for code in &sites {
            revoke_at(
                host,
                held,
                &read,
                tenant,
                code,
                &base64,
                &open,
                now,
                Cutting::WhenALineWent,
                &mut failed,
                &mut done,
            );
        }
    }
    close_records(&book, held, tenant, fp, &mut failed, &mut done);
    match failed {
        None => Ok(done),
        Some(w) => Err(CmdBad::Stuck(w)),
    }
}

/// The body of a key the roster does not have: from the record of its add, else from a container's
/// file. `None` when no file holds it, which is all there is to clean.
#[allow(clippy::too_many_arguments)]
fn body_of(
    host: &mut dyn SshHost,
    held: &Held,
    tenant: &str,
    fp: &str,
    sites: &[String],
    open: &Found,
    failed: &mut Option<String>,
    done: &mut Removed,
) -> Option<String> {
    if let Some(o) = open.iter().flatten().find(|o| o.fp == fp) {
        return Some(o.base64.clone());
    }
    for code in sites {
        let site = match host.site_ssh(code) {
            Ok(Some(s)) if s.tenant == tenant => s,
            Ok(None) if host.site_removed(code) => continue,
            _ => {
                note(failed, "site_record");
                continue;
            }
        };
        match ct_in_turn(host, held, site.vmid, code) {
            Ok(Some(lines)) => {
                let body = lines
                    .iter()
                    .flat_map(|l| l.split_ascii_whitespace())
                    .find(|w| crate::jumpfile::fingerprints(w).iter().any(|f| f == fp));
                if let Some(b) = body {
                    return Some(b.to_owned());
                }
            }
            Ok(None) => done.ct_skipped += 1,
            Err(_) => note(failed, "ct_keys"),
        }
    }
    None
}
