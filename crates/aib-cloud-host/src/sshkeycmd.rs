//! `site ssh-key list | add | remove` on the host (P2a-2; P2a-0 r1 §4 / §7, r2–r5b), and
//! `drop_site` for site-remove / archive (P2b).
//!
//! Everything the command does to the host goes through [`SshHost`]: the flow here (what is
//! read, checked, written, read back, and put back in which order) is tested against a fake;
//! the real host ([`SshHost`] for the Linux host: `pct exec`, the site record's `hop` and
//! its firewall file, `useradd`, `sshd -T` / `-V`, ending connections) is shared with the
//! sweep (P2b-2). Linux host only; nothing here is for Windows.

#![allow(dead_code)] // the command line and the real host come in the next commits

use crate::opstore::Held;
use crate::sshkeywrite::{Before, WriteBad};

/// What the host knows of one site for its keys (001c4's P2b-2 ask).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteSsh {
    /// The tenant the site record names.
    pub tenant: String,
    /// The container.
    pub vmid: u32,
    /// The container's address on the bridge (the jump lines' `permitopen`).
    pub ct_addr: String,
    /// Whether the record says the host may reach the container's 22 (`hop: true`).
    pub hop_on: bool,
}

/// The host, as `site ssh-key` and the sweep see it. Every method that changes something
/// takes [`Held`]: it runs only under the host lock. Errors are a fixed word or a short
/// reason for the log; nothing of a key's body or a token is put in them.
pub trait SshHost {
    /// The site's record: `Ok(None)` when there is no such site, `Err` when it cannot be read.
    fn site_ssh(&self, code: &str) -> Result<Option<SiteSsh>, String>;
    /// The tenant's roster text (`ROSTERS/<tenant>.json`); `Ok(None)` when there is none.
    fn roster_text(&self, tenant: &str) -> Result<Option<String>, String>;
    /// Writes the tenant's roster whole (temporary file, rename, read back), keeping what was
    /// there for [`SshHost::put_back_roster`].
    fn write_roster(&mut self, held: &Held, tenant: &str, text: &str) -> Result<Before, WriteBad>;
    /// Puts the roster back as it was, read back.
    fn put_back_roster(&mut self, held: &Held, tenant: &str, before: &Before) -> Result<(), ()>;
    /// Every `ez2j-*` account in the host's passwd (add's step 3 and the sweep read the same).
    fn jump_accounts(&self) -> Result<Vec<String>, String>;
    /// Makes `ez2j-<code>` (group `ez2jump`, shell nologin, no password) if it is not there;
    /// `Ok` once it is, read back.
    fn ensure_jump_account(&mut self, held: &Held, code: &str) -> Result<(), String>;
    /// `sshd -T`, for `user` (`-C user=<u>,host=x,addr=127.0.0.1`) or for the host as a whole.
    fn sshd_t(&self, user: Option<&str>) -> Result<String, String>;
    /// `sshd -V` on the host (stderr and stdout together).
    fn sshd_v_host(&self) -> Result<String, String>;
    /// `sshd -V` inside the container.
    fn sshd_v_ct(&self, vmid: u32) -> Result<String, String>;
    /// Whether the host's jump block is installed: `None` = no file, else its text.
    fn jump_dropin(&self) -> Result<Option<String>, String>;
    /// The jump account's key file as it is ([`crate::sshkeywrite::read_before`]).
    fn read_jump_keys(&self, code: &str) -> Result<Before, &'static str>;
    /// Writes the jump account's key file whole ([`crate::sshkeywrite::write_key_file`]).
    fn write_jump_keys(&mut self, held: &Held, code: &str, text: &str) -> Result<Before, WriteBad>;
    /// Puts the jump account's key file back ([`crate::sshkeywrite::put_back`]).
    fn put_back_jump_keys(&mut self, held: &Held, code: &str, before: &Before) -> Result<(), ()>;
    /// The site user's key file inside the container, line by line (`pct exec`, read with a
    /// cap and an RC trailer); `Ok(None)` when the container is not running.
    fn read_ct_keys(&self, vmid: u32, code: &str) -> Result<Option<Vec<String>>, String>;
    /// Writes the site user's key file inside the container, by the container itself
    /// (`pct exec … sh` with the text on stdin: temporary file, rename, read back); never
    /// through the container's root path from the host.
    fn write_ct_keys(
        &mut self,
        held: &Held,
        vmid: u32,
        code: &str,
        text: &str,
    ) -> Result<(), WriteBad>;
    /// Turns the hop on (record `hop: true` and its firewall rule), read back.
    fn hop_on(&mut self, held: &Held, code: &str) -> Result<(), String>;
    /// Turns the hop off, read back.
    fn hop_off(&mut self, held: &Held, code: &str) -> Result<(), String>;
    /// Ends the jump account's sshd sessions on the host (that one account, never a wide
    /// pkill) and the site user's sessions from the host address inside the container; `Ok`
    /// once none are left.
    fn disconnect(&mut self, code: &str, vmid: u32) -> Result<(), String>;
    /// One line of `SSH_KEY_LOG` (r1 §8).
    fn log(&mut self, line: &str);
}

/// Why `drop_site` stopped: what site-remove / archive maps to 4 or 7 (P2a-0 r1 §4, r3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DropBad {
    /// Stopped with the site as it was (exit 4).
    RolledBack(&'static str),
    /// Stopped half way: a person looks (exit 7).
    Stuck(&'static str),
}

impl DropBad {
    /// The exit code site-remove / archive ends with.
    pub fn exit_code(&self) -> i32 {
        match self {
            DropBad::RolledBack(_) => 4,
            DropBad::Stuck(_) => 7,
        }
    }

    /// The word for the log (`rolledback:<w>` / `stuck:<w>`).
    pub fn word(&self) -> String {
        match self {
            DropBad::RolledBack(w) => format!("rolledback:{w}"),
            DropBad::Stuck(w) => format!("stuck:{w}"),
        }
    }
}

/// Takes a site's keys away before the site is removed or archived (P2a-0 r3: roster →
/// empty jump file read back → hop off → disconnect → remove the account → disconnect again
/// and read back no process → container disconnect). The caller holds the host lock.
///
/// A shell for now (P2a-0 r1 §4: P2b writes its callers and knives against it): it does
/// nothing and says so.
pub fn drop_site(_held: &Held, _code: &str) -> Result<(), DropBad> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drop_that_stops_names_its_exit_code() {
        assert_eq!(DropBad::RolledBack("hop_failed").exit_code(), 4);
        assert_eq!(DropBad::Stuck("disconnect_failed").exit_code(), 7);
        assert_eq!(DropBad::Stuck("x").word(), "stuck:x");
        assert_eq!(DropBad::RolledBack("x").word(), "rolledback:x");
    }
}
