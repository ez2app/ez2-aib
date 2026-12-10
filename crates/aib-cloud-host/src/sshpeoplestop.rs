// SPDX-License-Identifier: Apache-2.0
//! Stopping a person let in by ssh, once their owner signed it (DECISION-ssh-simple-first): their key
//! goes on the stopped list, its lines go, and every connection open at the site is cut
//! ([`crate::stopcmd`]). Nothing is waited for: the host lock only for what is cleaned up after. The
//! same stop may be signed again at any time. Linux host only; nothing here is for Windows.

use crate::signedrun::Signed;
use crate::site_operation_worker::Done;
use crate::sshkeycmd::time_of_op;
use crate::sshpeoplelog::Line;
use crate::stopcmd::{stop_keys, At, Ended, StopHost};
use crate::stopline::nowhere;
use serde_json::Value;

/// The word on the stopped list: an owner's signature, no sheet.
const WHY: &str = "signed";

/// Who is stopped, as signed.
#[derive(Debug, Clone)]
pub struct Ask {
    pub tenant: String,
    pub domain: String,
    /// Who signed, and at which computer.
    pub member: String,
    pub computer: String,
    pub user: String,
    /// As it is signed.
    pub name: String,
    pub fingerprint: String,
}

impl Ask {
    /// `None` when the plan is another one.
    pub fn of(s: &Signed, computer: &str) -> Option<Ask> {
        (s.action() == crate::signedplan::USER_STOP).then(|| Ask {
            tenant: s.tenant().to_owned(),
            domain: s.domain().to_owned(),
            member: s.member().to_owned(),
            computer: computer.to_owned(),
            user: s.line("user").to_owned(),
            name: s.line("name").to_owned(),
            fingerprint: s.fingerprint().to_owned(),
        })
    }
}

/// Stops them. `log`: the customer's log, after the stop, which does not wait for it.
pub fn stop(
    host: &mut dyn StopHost,
    at: &At,
    ask: &Ask,
    log: &dyn Fn(&str, &Line) -> Result<(), ()>,
) -> Done {
    // a key of somebody else's is not what was read before it was signed; a roster that does not
    // read keeps nobody in
    let others = match host.roster_text(&ask.tenant) {
        Ok(Some(t)) => serde_json::from_str::<Value>(&t)
            .is_ok_and(|r| owner_of(&r, &ask.fingerprint).is_some_and(|id| id != ask.user)),
        _ => false,
    };
    if others || nowhere(host, at, &ask.tenant, &ask.fingerprint) {
        return Done::Failed("user_unknown");
    }
    let key = (ask.tenant.clone(), ask.fingerprint.clone());
    let ended = stop_keys(host, at, &[key], WHY);
    let now = time_of_op(at.op).unwrap_or_else(|| "-".to_owned());
    let line = Line {
        at: &now,
        member: &ask.member,
        computer: &ask.computer,
        action: "stop",
        domain: &ask.domain,
        name: &ask.name,
        fingerprint: &ask.fingerprint,
    };
    if log(&ask.tenant, &line).is_err() {
        host.log(&format!(
            "{now} action=stop tenant={} customer_log=unwritten",
            ask.tenant
        ));
    }
    done_of(&ended)
}

fn owner_of<'r>(roster: &'r Value, fp: &str) -> Option<&'r str> {
    let has = |m: &&Value| {
        let keys = m.get("keys").and_then(Value::as_array);
        keys.into_iter()
            .flatten()
            .any(|k| k.get("fingerprint").and_then(Value::as_str) == Some(fp))
    };
    let members = roster.get("members")?.as_array()?;
    members.iter().find(has)?.get("identity_id")?.as_str()
}

/// Shut out and cut is stopped, whatever the timer still has to clean up. `stop_not_cut`: nothing new
/// comes in, and only a connection may still be open.
fn done_of(ended: &[Ended]) -> Done {
    let mut open = ended.iter().flat_map(|e| &e.open).peekable();
    if ended.is_empty() {
        Done::NeedsRecovery("stop_not_finished")
    } else if open.peek().is_none() {
        Done::Succeeded(Vec::new())
    } else if open.all(|l| l.word.starts_with("disconnect_failed")) {
        Done::NeedsRecovery("stop_not_cut")
    } else {
        Done::NeedsRecovery("stop_not_finished")
    }
}

/// On this host.
pub fn on_host(ask: &Ask) -> Done {
    let (Ok(lock), Ok(random)) = (crate::opstore::LockPaths::host(), crate::opstore::random4())
    else {
        return Done::Failed("unavailable");
    };
    let at = At {
        lock: &lock,
        // the plan's operation id is the gate account's to choose: never root's clock
        op: &crate::opstore::op_id(crate::probe::unix_now(), random),
        pid: std::process::id(),
    };
    let dir = std::path::Path::new(crate::sshpeoplelog::DIR);
    let log = |tenant: &str, line: &Line| crate::sshpeoplelog::add(dir, tenant, line);
    stop(&mut crate::sshkeyhost::RealHost::host(), &at, ask, &log)
}
