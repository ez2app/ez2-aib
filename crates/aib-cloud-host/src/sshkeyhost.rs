//! The Linux host as `site ssh-key` and the sweep see it: [`RealHost`], the one
//! [`SshHost`] that touches the machine (customer ssh P2a-2 / P2b-2; P2a-0 interface r1 §7b /
//! §7c, r4 §J–§N, r5, r5b; 5b560 12-10 split: 18992 the flow, 001c4 this file).
//!
//! What it reads and writes, and how:
//! - the site record `RECORDS/<code>.json` and the tenant's roster `ROSTERS/<tenant>.json`:
//!   read with a cap without following a link; written whole (a temporary file next to it,
//!   created new, synced, renamed, the folder synced) keeping the old file's owner and mode,
//!   then read back word for word;
//! - the jump account's key file: P2a-1 ([`crate::sshkeywrite`]), root:root 0644;
//! - the site user's key file **inside the container**: only through `pct exec` with the text
//!   on standard input; the container's own shell stages, renames and reports one `RC=` word
//!   (r1 §7b: the host never reads or writes the container's root file system by its path).
//!   What the container answers is a consistency check, never the boundary (r7 N1): the
//!   boundary is the host's root-owned jump file;
//! - the hop: the record's `hop` and the container's firewall file
//!   (`aib_cloud::site::spec_firewall`), both written, then waited for until the compiled
//!   rules say the same (`iptables-save`, the container's `veth<ct>i0-IN` chain). A hop that
//!   does not come on in time is put back off; one that does not go off is left off in the
//!   files and reported (narrowing is never undone);
//! - sessions: the one jump account's processes on the host (`pkill -u ez2j-<code>`, never a
//!   wide pkill), and inside the container the ssh connections from the host address only.
//!
//! Every program is run by its full path, with an empty environment but a fixed PATH, its
//! output capped and its time bounded ([`SysExec`]). Every wait goes through a child
//! `sleep` (ADR 0005: this command has no timer registry).
//!
//! Not proven on a Proxmox host yet (the production host is never a test bed): the `iptables-save` chain name and
//! rule shape, `pct exec` exit codes and `ss` inside the site image are written from the
//! Proxmox documentation and the existing host code; the tests run against a fake [`Exec`].
//! On Windows nothing here is built.

#![allow(dead_code)] // the command line wires this in with site ssh-key (P2a-2) and the sweep

use crate::jumpfile::{self, JumpLock, LockBad, TakenOut};
use crate::opstore::Held;
use crate::sshkeycmd::{LoginBad, SiteSsh, SshHost};
use crate::sshkeywrite::{read_before, Before, KeyLines, Owner, SshKeygen, WriteBad};
use crate::stopkeys::{Jump, KeyStopHost};
use crate::stoplist::{self, Stopped};
use crate::stopmarks::{self, Stage};
use crate::stopwhom::{self, Whom, WhomHost};
use aib_cloud::site::{spec_firewall, spec_from_record, valid_code, HOP_RULE};
use aib_cloud::sshkey::{jump_account, HOP_FROM, JUMP_ACCOUNT_PREFIX, JUMP_GROUP, NOLOGIN};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The ssh-key log (P2a-0 r1 §8).
pub const SSH_KEY_LOG: &str = "/var/log/ez2-cloud/ssh-key.log";
/// The largest record, roster or firewall file read.
pub const FILE_MAX: u64 = 1024 * 1024;
/// The largest container key file read (as the host's, P2a-1).
pub const CT_KEYS_MAX: usize = 256 * 1024;
/// How long the compiled firewall may take to follow the file (pve-firewall's round is about
/// ten seconds, sitecreatecmd's `firewall_step`).
pub const FW_WAIT_SECS: u32 = 40;

/// How often a turn is asked for again when another claim landed in between.
const CLAIM_TRIES: u32 = 4;

const PCT: &str = "/usr/sbin/pct";
const SSHD: &str = "/usr/sbin/sshd";
const USERADD: &str = "/usr/sbin/useradd";
const IPTABLES_SAVE: &str = "/usr/sbin/iptables-save";
const SH: &str = "/bin/sh";
const SLEEP: &str = "/bin/sleep";

/// Runs one program: `argv[0]` by its full path, `input` on its standard input, at most
/// `cap` bytes of standard output kept. `Ok` only on exit 0 within `secs`.
pub trait Exec {
    fn run(&self, argv: &[&str], input: &[u8], cap: usize, secs: u64) -> Result<Vec<u8>, String>;
}

/// The host's [`Exec`]: an empty environment but a fixed PATH and `LC_ALL=C`, its own
/// process group killed at the end ([`crate::probe::run_bytes_input`]).
pub struct SysExec;

impl Exec for SysExec {
    fn run(&self, argv: &[&str], input: &[u8], cap: usize, secs: u64) -> Result<Vec<u8>, String> {
        let (program, args) = argv.split_first().ok_or("no program")?;
        let mut cmd = crate::dns_check::host_command(program);
        cmd.args(args)
            .env_clear()
            .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
            .env("LC_ALL", "C");
        let (out, more) =
            crate::probe::run_bytes_input(&mut cmd, Duration::from_secs(secs), cap, input)?;
        if more {
            return Err(format!("{program}: more than {cap} bytes"));
        }
        Ok(out)
    }
}

/// Where the host keeps what this touches; tests point it at a scratch folder.
#[derive(Debug, Clone)]
pub struct HostPaths {
    pub records: PathBuf,
    /// The records of the sites removed.
    pub removed: PathBuf,
    pub rosters: PathBuf,
    pub firewall: PathBuf,
    pub keys_dir: PathBuf,
    pub dropin: PathBuf,
    pub passwd: PathBuf,
    pub group: PathBuf,
    pub log: PathBuf,
    /// The stopped list's folder; the jump files' lock is in it too.
    pub stopped: PathBuf,
    /// What is still to be cut, when the disk cannot be written ([`crate::stopowed::RUN_DIR`]).
    pub stop_run: PathBuf,
    /// `/etc/ez2`: whose computer is whose ([`crate::cards`]).
    pub etc: PathBuf,
    /// The entry's key file ([`crate::entryfile::FILE`]).
    pub entry: PathBuf,
}

impl HostPaths {
    /// The real host's files.
    pub fn host() -> Self {
        HostPaths {
            records: PathBuf::from(crate::rostercmd::RECORDS),
            removed: PathBuf::from(crate::sitecreatecmd::REMOVED_RECORDS),
            rosters: PathBuf::from(crate::cfdns::ROSTERS),
            firewall: PathBuf::from("/etc/pve/firewall"),
            keys_dir: PathBuf::from(aib_cloud::sshkey::KEYS_DIR),
            dropin: PathBuf::from(aib_cloud::sshkey::JUMP_DROPIN_PATH),
            passwd: PathBuf::from("/etc/passwd"),
            group: PathBuf::from("/etc/group"),
            log: PathBuf::from(SSH_KEY_LOG),
            stopped: PathBuf::from(stoplist::DIR),
            stop_run: PathBuf::from(crate::stopowed::RUN_DIR),
            etc: PathBuf::from("/etc/ez2"),
            entry: PathBuf::from(crate::entryfile::FILE),
        }
    }
}

/// The Linux host.
pub struct RealHost<E: Exec = SysExec> {
    pub paths: HostPaths,
    pub exec: E,
    /// Who owns the jump key files (root on the host).
    pub owner: Owner,
    /// How a key line is checked before it is written (ssh-keygen on the host).
    pub lines: Box<dyn KeyLines>,
    /// Seconds the compiled firewall may take.
    pub fw_wait: u32,
    /// The turn each site's next container write has ([`CT_CLAIM`]); one write uses it up.
    pub turns: BTreeMap<String, u64>,
    /// How the stopped list is read (only root's, in root's folders, on the host).
    pub read_policy: fn(&Path, u32, usize) -> Option<String>,
}

impl RealHost<SysExec> {
    /// The host as it is.
    pub fn host() -> Self {
        RealHost {
            paths: HostPaths::host(),
            exec: SysExec,
            owner: Owner::ROOT,
            lines: Box::new(SshKeygen),
            fw_wait: FW_WAIT_SECS,
            turns: BTreeMap::new(),
            read_policy: aib_cloud_host::site_operation_proof::read_host_policy,
        }
    }
}

/// A file read whole without following a link, at most `max` bytes; `None` when absent.
fn read_capped(path: &Path, max: u64) -> Result<Option<Vec<u8>>, &'static str> {
    if fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err("file_is_link");
    }
    let f = match OpenOptions::new()
        .read(true)
        .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK)
        .open(path)
    {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("file_unreadable"),
    };
    let m = f.metadata().map_err(|_| "file_unreadable")?;
    if !m.file_type().is_file() {
        return Err("file_not_regular");
    }
    let mut bytes = Vec::new();
    f.take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "file_unreadable")?;
    if bytes.len() as u64 > max {
        return Err("file_too_big");
    }
    Ok(Some(bytes))
}

/// Writes `bytes` at `path` whole: a new temporary file next to it (refused when one is
/// there), the old file's owner and mode (0644 root's when there was none), synced, renamed,
/// the folder synced, read back word for word.
fn swap_whole(path: &Path, bytes: &[u8], op: &str) -> Result<(), &'static str> {
    let (uid, gid, mode) = match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_file() => (m.uid(), m.gid(), m.mode() & 0o7777),
        Ok(_) => return Err("file_not_regular"),
        // a new file: owned as its folder (root's on the host), 0644
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let dir = fs::metadata(path.parent().unwrap_or(Path::new(".")))
                .map_err(|_| "file_unreadable")?;
            (dir.uid(), dir.gid(), 0o644)
        }
        Err(_) => return Err("file_unreadable"),
    };
    path.file_name().ok_or("file_unreadable")?;
    let tmp = crate::sshkeywrite::temp_path(path, op);
    let mut f = match OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(nix::libc::O_NOFOLLOW)
        .open(&tmp)
    {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Err("temp_exists"),
        Err(_) => return Err("stage_failed"),
    };
    let staged = f
        .write_all(bytes)
        .and_then(|()| std::os::unix::fs::fchown(&f, Some(uid), Some(gid)))
        .and_then(|()| f.set_permissions(fs::Permissions::from_mode(mode)))
        .and_then(|()| f.sync_all());
    drop(f);
    if staged.is_err() {
        let _ = fs::remove_file(&tmp);
        return Err("stage_failed");
    }
    if fs::rename(&tmp, path).is_err() {
        let _ = fs::remove_file(&tmp);
        return Err("swap_failed");
    }
    let _ = File::open(path.parent().unwrap_or(Path::new("."))).and_then(|d| d.sync_all());
    match read_capped(path, FILE_MAX) {
        Ok(Some(back)) if back == bytes => Ok(()),
        _ => Err("readback_differs"),
    }
}

/// Puts what [`Before`] says back at `path` (removes it when it was absent), read back.
fn put_back_whole(path: &Path, before: &Before, op: &str) -> Result<(), ()> {
    match before {
        Before::Absent => match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err(()),
        },
        Before::Was(bytes) => swap_whole(path, bytes, op).map_err(|_| ()),
    }
}

/// The firewall file as site create writes it (`sitecreatecmd::firewall_step`: a temporary
/// file and a rename; the cluster file system keeps its own owner and mode), read back.
/// Two writers are kept apart by the host lock every caller holds, not by the file (afb95
/// #1013 N4).
fn write_firewall(path: &Path, text: &str) -> Result<(), &'static str> {
    let name = path.file_name().ok_or("fw_unwritable")?.to_string_lossy();
    let tmp = path.with_file_name(format!(".{name}.tmp"));
    fs::write(&tmp, text)
        .and_then(|()| fs::rename(&tmp, path))
        .map_err(|_| "fw_unwritable")?;
    match fs::read_to_string(path) {
        Ok(back) if back == text => Ok(()),
        _ => Err("fw_readback_differs"),
    }
}

/// The container's key file read by its own shell: `RC=absent`, `RC=not_a_file` (a link, a
/// folder: never followed), or the file's first bytes and a last line `RC=<head's exit>`.
const CT_READ: &str = r#"f="/etc/ssh/authorized_keys/$1"
if [ ! -e "$f" ] && [ ! -L "$f" ]; then printf 'RC=absent\n'; exit 0; fi
if [ -L "$f" ] || [ ! -f "$f" ]; then printf 'RC=not_a_file\n'; exit 0; fi
head -c 262145 -- "$f"; r=$?
printf '\nRC=%s\n' "$r""#;

/// The number of the container's last turn (`TURN=0` when there was none yet). A turn is one
/// write's right to the key file: `<number> <operation>`, the number only ever going up, kept in
/// a folder only the container's root can open (afb95 on the pv21 proposal, M1 and L4).
const CT_TURN: &str = r#"s=/var/lib/ez2-ssh-key; f="$s/$1.turn"
if [ ! -e "$f" ] && [ ! -L "$f" ]; then echo TURN=0; exit 0; fi
if [ -L "$f" ] || [ ! -f "$f" ]; then echo RC=turn_unread; exit 0; fi
n=; read -r n o < "$f"
case "$n" in ''|*[!0-9]*) echo RC=turn_unread ;; *) echo "TURN=$n" ;; esac"#;

/// Takes the next turn. `$1` = the site, the number read before, the new number, the operation.
/// Only while the number is still the one read: a claim that lands late never takes the turn
/// back from a later one (`turn_moved`). The folder and its lock are made here and nowhere else;
/// one that others could open is refused, since whoever can open the lock can hold it and keep a
/// key from being taken away. The temporary files of earlier writes go: none of them has the turn.
/// The number is on the disk before it is the turn (18992 L1). A turn file that cannot be read
/// all the same (`turn_unread`) is never taken as 0, or a late claim could match: the host's root
/// repairs it by hand, with no `site ssh-key` running, by writing `<date +%s> repaired` into
/// `/var/lib/ez2-ssh-key/<site>.turn` in the container, a number above any turn there was.
const CT_CLAIM: &str = r#"set -- $1
s=/var/lib/ez2-ssh-key; d=/etc/ssh/authorized_keys; f="$s/$1.turn"; t="$s/.$1.$3.$4"
[ "$#" = 4 ] || { echo RC=turn_failed; exit 0; }
command -v flock >/dev/null 2>&1 || { echo RC=no_flock; exit 0; }
umask 077
[ -e "$s" ] || [ -L "$s" ] || mkdir -m 700 "$s" 2>/dev/null
o=$(ls -ldn "$s" 2>/dev/null | tr -s ' ' | cut -d ' ' -f 1,3)
case "$o" in "drwx------ 0"|"drwx------"[.@]" 0") ;; *) echo RC=turn_dir_unsafe; exit 0 ;; esac
(
flock -w 10 9 || { echo RC=turn_busy; exit 0; }
n=0
if [ -e "$f" ] || [ -L "$f" ]; then n=; [ ! -f "$f" ] || read -r n o < "$f"; fi
[ "$n" = "$2" ] || { echo RC=turn_moved; exit 0; }
if ! echo "$3 $4" > "$t" || ! sync "$t" || ! mv -f "$t" "$f"; then rm -f "$t"; echo RC=turn_failed; exit 0; fi
sync "$s" || { echo RC=turn_failed; exit 0; }
for x in "$d/.$1.ez2new" "$d/.$1."*.ez2new; do if [ -f "$x" ] && [ ! -L "$x" ]; then rm -f "$x"; fi; done
echo RC=0
) 9>>"$s/$1.lock" || echo RC=turn_failed"#;

/// The container's key file written by its own shell from standard input: staged new (no
/// clobber), root:root 0644, renamed; one `RC=` word back. `$1` = the site, the text's length,
/// its SHA-256, and the turn ([`CT_CLAIM`]: number, operation). When this program is ended in the
/// middle, the shell in the container goes on and reads the end of its input as any other end, so
/// only a staged file that is the whole text is renamed (`input_cut`, afb95 on sheet 2b r9 M1),
/// and only while the turn is still this write's: one that lands after a later claim changes
/// nothing (`turn_lost`). The text is on the disk before the rename, the rename before `RC=0`; a
/// rename that may not be there after a power cut is `sync_failed` (18992 N2).
const CT_WRITE: &str = r#"set -- $1
d=/etc/ssh/authorized_keys; f="$d/$1"; t="$d/.$1.$4.$5.ez2new"; s=/var/lib/ez2-ssh-key
if [ ! -d "$d" ] || [ -L "$d" ]; then echo RC=key_dir_unsafe; exit 0; fi
if [ -e "$t" ] || [ -L "$t" ]; then echo RC=temp_exists; exit 0; fi
if [ -L "$f" ]; then echo RC=key_file_is_link; exit 0; fi
if [ -e "$f" ] && [ ! -f "$f" ]; then echo RC=key_file_not_regular; exit 0; fi
umask 022
if ! (set -C; cat > "$t"); then rm -f -- "$t"; echo RC=stage_failed; exit 0; fi
n=$(wc -c < "$t"); h=$(sha256sum < "$t"); h=${h%% *}
if [ "$#" != 5 ] || [ "$((n))" != "$2" ] || [ "$h" != "$3" ]; then rm -f -- "$t"; echo RC=input_cut; exit 0; fi
if ! chown 0:0 "$t" || ! chmod 0644 "$t" || ! sync "$t"; then rm -f -- "$t"; echo RC=stage_failed; exit 0; fi
(
flock -w 10 9 || { rm -f -- "$t"; echo RC=turn_busy; exit 0; }
n=; o=; read -r n o < "$s/$1.turn"
if [ "$n $o" != "$4 $5" ]; then rm -f -- "$t"; echo RC=turn_lost; exit 0; fi
if ! mv -f -- "$t" "$f"; then rm -f -- "$t"; echo RC=swap_failed; exit 0; fi
sync "$d" || { echo RC=sync_failed; exit 0; }
echo RC=0
) 9<"$s/$1.lock" || { rm -f -- "$t"; echo RC=turn_lost; }"#;

/// Inside the container: end the ssh connections from the host address (the hop), then say how
/// many **of those** are still there. A connection is told by the host's end of it (address and
/// port). One that came in after the first look is not counted: the key files were written
/// before, so it is another live key's (as [`HOST_NONE_LEFT`] does on the host). A connection `ss`
/// names no process for is not killed, so it is still there and counted. `NOSS` when the
/// container has no `ss`. An sshd behind a socket open to both protocols has the host as
/// `[::ffff:<address>]` (measured with ss 6.1 and 6.15: the filter finds it, the text differs;
/// 18992 N4). `SSFAIL` when `ss` fails or a line has no host end: never "none left".
const CT_DISCONNECT: &str = r#"command -v ss >/dev/null 2>&1 || { echo NOSS; exit 0; }
set -f
q="state established ( sport = :22 ) dst $1"
ends() { printf '%s\n' "$1" | sed 's/\[::ffff:\([0-9.]*\)\]/\1/g' | tr -s ' \t' '\n\n' | grep -F -- "$2:"; }
a=$(ss -Htnp $q 2>/dev/null) || { echo SSFAIL; exit 0; }
e=$(ends "$a" "$1")
[ "$(printf '%s\n' "$a" | grep -c .)" = "$(printf '%s\n' "$e" | grep -c .)" ] || { echo SSFAIL; exit 0; }
p=$(printf '%s\n' "$a" | grep -o 'pid=[0-9]*' | cut -d= -f2 | sort -u)
[ -z "$p" ] || kill -KILL $p 2>/dev/null
[ -z "$e" ] || sleep 1
b=$(ss -Htn $q 2>/dev/null) || { echo SSFAIL; exit 0; }
b=" $(echo $(ends "$b" "$1")) "
n=0
for c in $e; do case "$b" in *" $c "*) n=$((n + 1)) ;; esac; done
echo "LEFT=$n""#;

/// The one account's processes on the host, killed, and once more any that came in between
/// the look and the kill (afb95 #1013 r2 N1); says which they were (`PIDS=` and none when there
/// were none).
const HOST_KILL: &str = r#"p=$(pgrep -u "$1"); r=$?
[ "$r" -le 1 ] || exit "$r"
p=$(echo $p)
[ -z "$p" ] || kill -KILL $p 2>/dev/null
q=$(pgrep -u "$1"); q=$(echo $q)
[ -z "$q" ] || kill -KILL $q 2>/dev/null
echo "PIDS=$p $q""#;
/// `$1` = the account and the processes HOST_KILL ended: exit 0 when none of those is still
/// the account's. A session that came in after the kill (another member; the key files were
/// already written) is not counted (afb95 #1013 N2).
const HOST_NONE_LEFT: &str = r#"set -- $1; n=$1; shift
for p; do [ -d "/proc/$p" ] && [ "$(stat -c %U "/proc/$p" 2>/dev/null)" = "$n" ] && exit 1; done
exit 0"#;

impl<E: Exec> RealHost<E> {
    fn record_path(&self, code: &str) -> PathBuf {
        self.paths.records.join(format!("{code}.json"))
    }

    fn jump_path(&self, code: &str) -> PathBuf {
        self.paths.keys_dir.join(jump_account(code))
    }

    /// The stopped list, read for `f`; no lock.
    fn read_stopped(&self) -> Result<Stopped, stoplist::Bad> {
        stoplist::read(&stoplist::Place {
            dir: &self.paths.stopped,
            owner_uid: self.owner.uid,
            read_policy: self.read_policy,
            wait: &|| {},
        })
    }

    fn jump_lock(&self) -> Result<JumpLock, LockBad> {
        JumpLock::take(&self.paths.stopped, &|| self.wait_a_bit())
    }

    /// Under the jump files' lock: no line of somebody whose sponsor or member is stopped. The roster
    /// the lines were made from is already written.
    fn none_barred(&self, tenant: &str, text: &str) -> Result<(), &'static str> {
        let keys: Vec<String> = text.lines().flat_map(jumpfile::fingerprints).collect();
        if keys.is_empty() {
            return Ok(());
        }
        let list = self.read_stopped().map_err(stoplist::Bad::word)?;
        let roster = self.roster_text(tenant).ok().flatten();
        let roster = roster
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .ok_or("roster_unread")?;
        let barred = stopwhom::barred(self, &roster, tenant, &list)?;
        if keys.iter().any(|k| barred.contains(k)) {
            return Err("sponsor_stopped");
        }
        Ok(())
    }

    fn cards(&self) -> crate::cards::Place<'_> {
        crate::cards::Place {
            etc: &self.paths.etc,
            rosters: &self.paths.rosters,
            stopped: stoplist::Place {
                dir: &self.paths.stopped,
                owner_uid: self.owner.uid,
                read_policy: self.read_policy,
                wait: &|| {},
            },
            owner_uid: self.owner.uid,
            read_policy: self.read_policy,
        }
    }

    /// Adds lines to the stopped list, read back.
    fn list_rows(&self, what: &[(stoplist::Kind, String)], why: &str) -> Result<(), String> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| "clock".to_owned())?
            .as_secs();
        let at = stoplist::Place {
            dir: &self.paths.stopped,
            owner_uid: self.owner.uid,
            read_policy: self.read_policy,
            wait: &|| self.wait_a_bit(),
        };
        stoplist::add(&at, now, what, why)
            .map(|_| ())
            .map_err(|b| b.word().to_owned())
    }

    fn wait_a_bit(&self) {
        let _ = self.exec.run(&[SLEEP, "0.1"], b"", 0, 5);
    }

    /// Ends the jump account's processes on the host, that one account's; `Ok` once those are
    /// gone, or when there is no such account. Needs no host lock.
    fn cut_jump(&self, code: &str) -> Result<(), String> {
        let name = jump_account(code);
        if self.passwd_entry(&name)?.is_some() {
            let out = self
                .sh(HOST_KILL, &name, b"", 256 * 1024, 20)
                .map_err(|_| "disconnect_failed".to_owned())?;
            let out = String::from_utf8_lossy(&out);
            let pids = out
                .trim_end()
                .strip_prefix("PIDS=")
                .ok_or("disconnect_failed")?
                .trim();
            if !pids.bytes().all(|b| b.is_ascii_digit() || b == b' ') {
                return Err("disconnect_failed".to_owned());
            }
            let killed = format!("{name} {pids}");
            let mut gone = pids.is_empty();
            for _ in 0..5 {
                if gone {
                    break;
                }
                if self.sh(HOST_NONE_LEFT, &killed, b"", 0, 20).is_ok() {
                    gone = true;
                    break;
                }
                self.wait_a_second();
            }
            if !gone {
                return Err("disconnect_failed".to_owned());
            }
        }
        Ok(())
    }

    fn wait_a_second(&self) {
        let _ = self.exec.run(&[SLEEP, "1"], b"", 0, 5);
    }

    fn sh(
        &self,
        script: &str,
        arg: &str,
        input: &[u8],
        cap: usize,
        secs: u64,
    ) -> Result<Vec<u8>, String> {
        self.exec
            .run(&[SH, "-c", script, "sh", arg], input, cap, secs)
    }

    fn ct_sh(
        &self,
        vmid: u32,
        script: &str,
        arg: &str,
        input: &[u8],
        cap: usize,
    ) -> Result<Vec<u8>, String> {
        let ct = vmid.to_string();
        self.exec.run(
            &[PCT, "exec", &ct, "--", SH, "-c", script, "sh", arg],
            input,
            cap,
            60,
        )
    }

    fn ct_running(&self, vmid: u32) -> Result<bool, String> {
        let out = self
            .exec
            .run(&[PCT, "status", &vmid.to_string()], b"", 4096, 30)?;
        Ok(String::from_utf8_lossy(&out).trim() == "status: running")
    }

    /// The record's text and its JSON.
    fn record(&self, code: &str) -> Result<Option<Value>, String> {
        if !valid_code(code) {
            return Err("site_code".to_owned());
        }
        let Some(bytes) = read_capped(&self.record_path(code), FILE_MAX).map_err(str::to_owned)?
        else {
            return Ok(None);
        };
        serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|_| "site_record_unread".to_owned())
    }

    /// `ez2j-<code>`'s passwd line split, `None` when there is none.
    fn passwd_entry(&self, name: &str) -> Result<Option<Vec<String>>, String> {
        let text =
            fs::read_to_string(&self.paths.passwd).map_err(|_| "passwd_unread".to_owned())?;
        Ok(text
            .lines()
            .map(|l| l.split(':').map(str::to_owned).collect::<Vec<_>>())
            .find(|f| f.len() == 7 && f[0] == name))
    }

    fn jump_gid(&self) -> Result<Option<String>, String> {
        let text = fs::read_to_string(&self.paths.group).map_err(|_| "group_unread".to_owned())?;
        Ok(text
            .lines()
            .map(|l| l.split(':').collect::<Vec<_>>())
            .find(|f| f.len() == 4 && f[0] == JUMP_GROUP)
            .map(|f| f[2].to_owned()))
    }

    /// Whether the account is as add makes it: group ez2jump, shell nologin.
    fn jump_account_ok(&self, name: &str) -> Result<Option<bool>, String> {
        let Some(e) = self.passwd_entry(name)? else {
            return Ok(None);
        };
        let gid = self.jump_gid()?;
        Ok(Some(
            gid.as_deref() == Some(e[3].as_str()) && e[6] == NOLOGIN,
        ))
    }

    /// Whether the compiled rules let the host into the container's 22.
    fn hop_in_force(&self, vmid: u32) -> Result<bool, String> {
        let out = self
            .exec
            .run(&[IPTABLES_SAVE, "-t", "filter"], b"", 8 << 20, 30)?;
        let chain = format!("-A veth{vmid}i0-IN ");
        let src = format!("-s {HOP_FROM}/32 ");
        Ok(String::from_utf8_lossy(&out)
            .lines()
            .any(|l| l.starts_with(&chain) && l.contains(&src) && l.contains("--dport 22 ")))
    }

    fn wait_hop(&self, vmid: u32, on: bool) -> Result<bool, String> {
        for _ in 0..self.fw_wait {
            if self.hop_in_force(vmid)? == on {
                return Ok(true);
            }
            self.wait_a_second();
        }
        Ok(self.hop_in_force(vmid)? == on)
    }

    /// Hop on or off: record, firewall file, the compiled rules.
    fn hop(&mut self, held: &Held, code: &str, on: bool) -> Result<(), String> {
        let rec = self.record(code)?.ok_or("site_unknown")?;
        let old = spec_from_record(&rec).map_err(|_| "site_record_unread".to_owned())?;
        let fw_path = self.paths.firewall.join(format!("{}.fw", old.ct));
        let fw_old = fs::read_to_string(&fw_path).map_err(|_| "fw_unread".to_owned())?;
        // a firewall file that is not what the record asks for (a quarantine, a hand edit)
        // is not ours to rewrite; going off, the record still loses its hop, so the hop does
        // not come back when the quarantine ends (afb95 #1013 L1)
        if fw_old != spec_firewall(&old) {
            if on || rec.get("hop").is_none() {
                return Err("fw_not_as_record".to_owned());
            }
            let mut new = rec.clone();
            new.as_object_mut()
                .ok_or("site_record_unread")?
                .remove("hop");
            let text = serde_json::to_string_pretty(&new).map_err(|_| "site_record_unread")? + "\n";
            swap_whole(&self.record_path(code), text.as_bytes(), held.op())
                .map_err(|w| format!("hop_failed: fw_not_as_record, record not off: {w}"))?;
            return Err("hop_failed: fw_not_as_record (record off)".to_owned());
        }
        let mut new = rec.clone();
        let obj = new.as_object_mut().ok_or("site_record_unread")?;
        if on {
            obj.insert("hop".to_owned(), Value::Bool(true));
        } else {
            obj.remove("hop");
        }
        let spec = spec_from_record(&new).map_err(|_| "site_record_unread".to_owned())?;
        let fw_new = spec_firewall(&spec);
        debug_assert_eq!(fw_new.lines().any(|l| l == HOP_RULE), on);
        let rec_path = self.record_path(code);
        let rec_before = read_capped(&rec_path, FILE_MAX)
            .map_err(str::to_owned)?
            .map_or(Before::Absent, Before::Was);
        let text = serde_json::to_string_pretty(&new).map_err(|_| "site_record_unread")? + "\n";
        if new != rec {
            swap_whole(&rec_path, text.as_bytes(), held.op())
                .map_err(|w| format!("hop_failed: {w}"))?;
        }
        if fw_new != fw_old {
            if let Err(w) = write_firewall(&fw_path, &fw_new) {
                let back = write_firewall(&fw_path, &fw_old).is_ok()
                    && put_back_whole(&rec_path, &rec_before, held.op()).is_ok();
                return Err(format!(
                    "hop_failed: {w}{}",
                    if back { "" } else { " (not put back)" }
                ));
            }
        }
        if self.wait_hop(old.ct, on)? {
            return Ok(());
        }
        if on {
            // not in force in time: back off, both files
            let back = write_firewall(&fw_path, &fw_old).is_ok()
                && put_back_whole(&rec_path, &rec_before, held.op()).is_ok();
            return Err(format!(
                "hop_failed: not_in_force{}",
                if back { "" } else { " (not put back)" }
            ));
        }
        // off in the files and not yet in the rules: left off, said
        Err("hop_failed: not_in_force".to_owned())
    }

    fn check_ct_text(&self, text: &str) -> Result<(), WriteBad> {
        if text.contains(['\r', '\0']) {
            return Err(WriteBad::Refused("key_text_bad_char"));
        }
        if !text.is_empty() && !text.ends_with('\n') {
            return Err(WriteBad::Refused("key_text_unended"));
        }
        if text.len() > CT_KEYS_MAX {
            return Err(WriteBad::Refused("key_file_too_big"));
        }
        if text.lines().any(|l| !self.lines.reads(l)) {
            return Err(WriteBad::Refused("keygen_rejects_line"));
        }
        Ok(())
    }

    /// Writes with the turn taken for it; without one nothing is written (`no_turn`).
    fn ct_write_raw(
        &mut self,
        held: &Held,
        vmid: u32,
        code: &str,
        text: &str,
    ) -> Result<(), &'static str> {
        use sha2::Digest;
        let turn = self.turns.remove(code).ok_or("no_turn")?;
        let sum: String = sha2::Sha256::digest(text.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let what = format!("{code} {} {sum} {turn} {}", text.len(), held.op());
        let out = self
            .ct_sh(vmid, CT_WRITE, &what, text.as_bytes(), 256)
            .map_err(|_| "ct_exec_failed")?;
        match String::from_utf8_lossy(&out).trim() {
            "RC=0" => Ok(()),
            "RC=key_dir_unsafe" => Err("key_dir_unsafe"),
            "RC=temp_exists" => Err("temp_exists"),
            "RC=key_file_is_link" => Err("key_file_is_link"),
            "RC=key_file_not_regular" => Err("key_file_not_regular"),
            "RC=stage_failed" => Err("stage_failed"),
            "RC=input_cut" => Err("input_cut"),
            "RC=turn_busy" => Err("turn_busy"),
            "RC=turn_lost" => Err("turn_lost"),
            "RC=swap_failed" => Err("swap_failed"),
            "RC=sync_failed" => Err("sync_failed"),
            _ => Err("ct_exec_failed"),
        }
    }
}

/// The lines of a file's text (none for an empty one).
fn lines_of(text: &str) -> Vec<String> {
    text.lines().map(str::to_owned).collect()
}

fn text_of(lines: &[String]) -> String {
    lines.iter().map(|l| format!("{l}\n")).collect()
}

impl<E: Exec> SshHost for RealHost<E> {
    fn site_ssh(&self, code: &str) -> Result<Option<SiteSsh>, String> {
        let Some(rec) = self.record(code)? else {
            return Ok(None);
        };
        let spec = spec_from_record(&rec).map_err(|_| "site_record_unread".to_owned())?;
        let tenant = aib_cloud::site::record_tenant(&rec)
            .ok_or("site_no_tenant")?
            .to_owned();
        Ok(Some(SiteSsh {
            tenant,
            vmid: spec.ct,
            ct_addr: spec.ip(),
            hop_on: spec.hop,
        }))
    }

    fn site_removed(&self, code: &str) -> bool {
        if !matches!(self.record(code), Ok(None)) {
            return false;
        }
        let path = self.paths.removed.join(format!("{code}.json"));
        read_capped(&path, FILE_MAX)
            .ok()
            .flatten()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .is_some_and(|v| v.get("site").and_then(Value::as_str) == Some(code))
    }

    fn roster_text(&self, tenant: &str) -> Result<Option<String>, String> {
        if !valid_code(tenant) {
            return Err("tenant_id".to_owned());
        }
        let path = self.paths.rosters.join(format!("{tenant}.json"));
        match read_capped(&path, FILE_MAX).map_err(str::to_owned)? {
            None => Ok(None),
            Some(b) => String::from_utf8(b)
                .map(Some)
                .map_err(|_| "roster_unread".to_owned()),
        }
    }

    fn write_roster(&mut self, held: &Held, tenant: &str, text: &str) -> Result<Before, WriteBad> {
        if !valid_code(tenant) {
            return Err(WriteBad::Refused("tenant_id"));
        }
        let path = self.paths.rosters.join(format!("{tenant}.json"));
        let before = read_capped(&path, FILE_MAX)
            .map_err(WriteBad::Refused)?
            .map_or(Before::Absent, Before::Was);
        match swap_whole(&path, text.as_bytes(), held.op()) {
            Ok(()) => Ok(before),
            Err(w @ ("temp_exists" | "stage_failed" | "file_not_regular" | "file_unreadable")) => {
                Err(WriteBad::Refused(w))
            }
            Err(w) => match put_back_whole(&path, &before, held.op()) {
                Ok(()) => Err(WriteBad::RolledBack(w)),
                Err(()) => Err(WriteBad::Stuck(w, path)),
            },
        }
    }

    fn put_back_roster(&mut self, held: &Held, tenant: &str, before: &Before) -> Result<(), ()> {
        if !valid_code(tenant) {
            return Err(());
        }
        put_back_whole(
            &self.paths.rosters.join(format!("{tenant}.json")),
            before,
            held.op(),
        )
    }

    fn jump_accounts(&self) -> Result<Vec<String>, String> {
        let text =
            fs::read_to_string(&self.paths.passwd).map_err(|_| "passwd_unread".to_owned())?;
        let mut codes: Vec<String> = text
            .lines()
            .filter_map(|l| l.split(':').next()?.strip_prefix(JUMP_ACCOUNT_PREFIX))
            .filter(|c| valid_code(c))
            .map(str::to_owned)
            .collect();
        codes.sort();
        codes.dedup();
        Ok(codes)
    }

    fn ensure_jump_account(&mut self, _held: &Held, code: &str) -> Result<(), String> {
        if !valid_code(code) {
            return Err("site_code".to_owned());
        }
        let name = jump_account(code);
        match self.jump_account_ok(&name)? {
            Some(true) => return Ok(()),
            Some(false) => return Err("jump_account_differs".to_owned()),
            None => {}
        }
        if self.jump_gid()?.is_none() {
            return Err("no_jump_group".to_owned());
        }
        self.exec
            .run(
                &[
                    USERADD,
                    "--system",
                    "--no-create-home",
                    "--home-dir",
                    "/nonexistent",
                    "--shell",
                    NOLOGIN,
                    "--gid",
                    JUMP_GROUP,
                    &name,
                ],
                b"",
                4096,
                30,
            )
            .map_err(|_| "useradd_failed".to_owned())?;
        match self.jump_account_ok(&name)? {
            Some(true) => Ok(()),
            _ => Err("jump_account_differs".to_owned()),
        }
    }

    fn sshd_t(&self, user: Option<&str>) -> Result<String, String> {
        let c;
        let mut argv = vec![SSHD, "-T"];
        if let Some(u) = user {
            if !u
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.' || b == b'_')
            {
                return Err("sshd_user".to_owned());
            }
            c = format!("user={u},host=x,addr=127.0.0.1");
            argv.extend(["-C", &c]);
        }
        let out = self
            .exec
            .run(&argv, b"", 1 << 20, 30)
            .map_err(|_| "sshd_t_failed".to_owned())?;
        String::from_utf8(out).map_err(|_| "sshd_t_failed".to_owned())
    }

    fn sshd_v_host(&self) -> Result<String, String> {
        let out = self
            .sh(r#""$1" -V 2>&1; exit 0"#, SSHD, b"", 4096, 20)
            .map_err(|_| "sshd_v_failed".to_owned())?;
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    fn sshd_v_ct(&self, vmid: u32) -> Result<String, String> {
        let out = self
            .ct_sh(vmid, r#""$1" -V 2>&1; exit 0"#, SSHD, b"", 4096)
            .map_err(|_| "ct_sshd_v_failed".to_owned())?;
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    /// Not written yet: no site is ready, so nothing is added (the next commits).
    fn site_login(&self, _code: &str, _site: &SiteSsh) -> Result<(), LoginBad> {
        Err(LoginBad::CtNotReady)
    }

    fn jump_dropin(&self) -> Result<Option<String>, String> {
        match read_capped(&self.paths.dropin, 64 * 1024).map_err(str::to_owned)? {
            None => Ok(None),
            Some(b) => String::from_utf8(b)
                .map(Some)
                .map_err(|_| "dropin_unread".to_owned()),
        }
    }

    fn read_jump_keys(&self, code: &str) -> Result<Before, &'static str> {
        if !valid_code(code) {
            return Err("site_code");
        }
        read_before(&self.jump_path(code))
    }

    fn stopped(&self) -> Result<Stopped, String> {
        self.read_stopped().map_err(|b| b.word().to_owned())
    }

    fn take_out_jump_key(
        &mut self,
        held: &Held,
        code: &str,
        base64: &str,
    ) -> Result<TakenOut, WriteBad> {
        if !valid_code(code) {
            return Err(WriteBad::Refused("site_code"));
        }
        let keys = jumpfile::fingerprints(base64);
        if keys.is_empty() {
            return Err(WriteBad::Refused("bad_key"));
        }
        let path = self.jump_path(code);
        match self.jump_lock() {
            Ok(lock) => jumpfile::take_out(&lock, &path, &keys, self.owner, held.op()),
            Err(b @ LockBad::Busy) => Err(WriteBad::Refused(b.word())),
            Err(b @ LockBad::Unopened) => {
                jumpfile::take_out_bare(&path, &keys, self.owner, held.op())?;
                Err(WriteBad::Stuck(b.word(), path))
            }
        }
    }

    fn write_jump_keys(&mut self, held: &Held, code: &str, text: &str) -> Result<Before, WriteBad> {
        if !valid_code(code) {
            return Err(WriteBad::Refused("site_code"));
        }
        let path = self.jump_path(code);
        // whose site it is says which stopped keys count; a text without a key lets nobody in, and
        // emptying the file of a site whose record is gone must work
        let tenant = match self.site_ssh(code) {
            Ok(Some(s)) => s.tenant,
            _ if text.lines().all(|l| jumpfile::fingerprints(l).is_empty()) => String::new(),
            _ => return Err(WriteBad::Refused("site_record")),
        };
        let lock = self.jump_lock().map_err(|b| WriteBad::Refused(b.word()))?;
        self.none_barred(&tenant, text).map_err(WriteBad::Refused)?;
        let r = jumpfile::write_whole(
            &lock,
            held,
            &path,
            text,
            &tenant,
            &|| self.read_stopped(),
            self.owner,
            self.lines.as_ref(),
        );
        drop(lock);
        if matches!(r, Err(WriteBad::Refused("temp_exists"))) {
            // the flow only gets the word; the path goes in the log for whoever clears it
            let temp = crate::sshkeywrite::temp_path(&path, held.op());
            let now = crate::sshkeycmd::time_of_op(held.op()).unwrap_or_else(|| "-".to_owned());
            self.log(&format!(
                "{now} action=temp_exists site={code} path={}",
                temp.display()
            ));
        }
        r
    }

    fn put_back_jump_keys(&mut self, held: &Held, code: &str, before: &Before) -> Result<(), ()> {
        if !valid_code(code) {
            return Err(());
        }
        let Ok(Some(site)) = self.site_ssh(code) else {
            return Err(());
        };
        let lock = self.jump_lock().map_err(|_| ())?;
        jumpfile::put_back(
            &lock,
            held,
            &self.jump_path(code),
            before,
            &site.tenant,
            &|| self.read_stopped(),
            self.owner,
        )
    }

    fn read_ct_keys(&self, vmid: u32, code: &str) -> Result<Option<Vec<String>>, String> {
        if !valid_code(code) {
            return Err("site_code".to_owned());
        }
        if !self.ct_running(vmid)? {
            return Ok(None);
        }
        let out = self
            .ct_sh(vmid, CT_READ, code, b"", CT_KEYS_MAX + 64)
            .map_err(|_| "ct_keys_unread".to_owned())?;
        if out == b"RC=absent\n" {
            return Ok(Some(Vec::new()));
        }
        if out == b"RC=not_a_file\n" {
            return Err("key_file_is_link".to_owned());
        }
        let body = out.strip_suffix(b"\nRC=0\n").ok_or("ct_keys_unread")?;
        if body.len() > CT_KEYS_MAX {
            return Err("key_file_too_big".to_owned());
        }
        let text = std::str::from_utf8(body).map_err(|_| "ct_keys_unread".to_owned())?;
        Ok(Some(lines_of(text)))
    }

    fn claim_ct(&mut self, held: &Held, vmid: u32, code: &str) -> Result<bool, String> {
        if !valid_code(code) {
            return Err("site_code".to_owned());
        }
        self.turns.remove(code);
        if !self.ct_running(vmid)? {
            return Ok(false);
        }
        for _ in 0..CLAIM_TRIES {
            let out = self
                .ct_sh(vmid, CT_TURN, code, b"", 256)
                .map_err(|_| "turn_unread".to_owned())?;
            let last: u64 = String::from_utf8_lossy(&out)
                .trim()
                .strip_prefix("TURN=")
                .and_then(|n| n.parse().ok())
                .ok_or("turn_unread")?;
            let next = last.checked_add(1).ok_or("turn_unread")?;
            let what = format!("{code} {last} {next} {}", held.op());
            let out = self
                .ct_sh(vmid, CT_CLAIM, &what, b"", 256)
                .map_err(|_| "turn_failed".to_owned())?;
            match String::from_utf8_lossy(&out).trim() {
                "RC=0" => {
                    self.turns.insert(code.to_owned(), next);
                    return Ok(true);
                }
                // a claim of an operation that was cut landed in between: read again
                "RC=turn_moved" => {}
                "RC=no_flock" => return Err("no_flock".to_owned()),
                "RC=turn_dir_unsafe" => return Err("turn_dir_unsafe".to_owned()),
                "RC=turn_busy" => return Err("turn_busy".to_owned()),
                _ => return Err("turn_failed".to_owned()),
            }
        }
        Err("turn_moved".to_owned())
    }

    fn write_ct_keys(
        &mut self,
        held: &Held,
        vmid: u32,
        code: &str,
        text: &str,
    ) -> Result<(), WriteBad> {
        if !valid_code(code) {
            return Err(WriteBad::Refused("site_code"));
        }
        self.check_ct_text(text)?;
        let before = match self.read_ct_keys(vmid, code) {
            Ok(Some(l)) => l,
            Ok(None) => return Err(WriteBad::Refused("ct_not_running")),
            Err(_) => return Err(WriteBad::Refused("ct_keys_unread")),
        };
        let where_ = PathBuf::from(format!("ct{vmid}:/etc/ssh/authorized_keys/{code}"));
        match self.ct_write_raw(held, vmid, code, text) {
            Ok(()) => {}
            Err(w @ "swap_failed") => return Err(WriteBad::RolledBack(w)),
            // renamed, but a power cut may bring the old lines back: never "done"
            Err(w @ "sync_failed") => return Err(WriteBad::Stuck(w, where_)),
            // no answer (pct exec timed out or was killed): the swap may have happened, so
            // only a file still as it was is "nothing written"; anything else is read back and
            // put back below (18992 #1013 L1). It may also still happen: the next turn is taken
            // first, and when it cannot be, nobody knows what the file will be
            Err(w @ "ct_exec_failed") => {
                if self.claim_ct(held, vmid, code) != Ok(true) {
                    return Err(WriteBad::Stuck(w, where_));
                }
                if self.read_ct_keys(vmid, code).ok().flatten().as_ref() == Some(&before) {
                    return Err(WriteBad::Refused(w));
                }
            }
            Err(w) => return Err(WriteBad::Refused(w)),
        }
        if self.read_ct_keys(vmid, code).ok().flatten() == Some(lines_of(text)) {
            return Ok(());
        }
        let old = text_of(&before);
        if self.claim_ct(held, vmid, code) == Ok(true)
            && self.ct_write_raw(held, vmid, code, &old).is_ok()
            && self.read_ct_keys(vmid, code).ok().flatten() == Some(before)
        {
            Err(WriteBad::RolledBack("readback_differs"))
        } else {
            Err(WriteBad::Stuck("readback_differs", where_))
        }
    }

    fn hop_on(&mut self, held: &Held, code: &str) -> Result<(), String> {
        self.hop(held, code, true)
    }

    fn hop_off(&mut self, held: &Held, code: &str) -> Result<(), String> {
        self.hop(held, code, false)
    }

    fn hop_state(&self, code: &str) -> Result<Option<bool>, String> {
        let rec = self.record(code)?.ok_or("site_unknown")?;
        let spec = spec_from_record(&rec).map_err(|_| "site_record_unread".to_owned())?;
        let fw = fs::read_to_string(self.paths.firewall.join(format!("{}.fw", spec.ct)))
            .map_err(|_| "fw_unread".to_owned())?;
        let same = fw == spec_firewall(&spec) && self.hop_in_force(spec.ct)? == spec.hop;
        Ok(same.then_some(spec.hop))
    }

    fn clear_temps(
        &mut self,
        _held: &Held,
        tenant: &str,
        code: &str,
        op: &str,
    ) -> Result<(), String> {
        if !valid_code(tenant) || !valid_code(code) || !aib_cloud::op::valid_op_id(op) {
            return Err("temp_name".to_owned());
        }
        for path in [
            self.paths.rosters.join(format!("{tenant}.json")),
            self.jump_path(code),
            self.record_path(code),
        ] {
            let tmp = crate::sshkeywrite::temp_path(&path, op);
            match fs::symlink_metadata(&tmp) {
                Ok(m) if m.file_type().is_file() => {
                    fs::remove_file(&tmp).map_err(|_| "temp_left".to_owned())?;
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                _ => return Err("temp_left".to_owned()),
            }
        }
        Ok(())
    }

    fn disconnect(&mut self, code: &str, vmid: u32) -> Result<(), String> {
        if !valid_code(code) {
            return Err("site_code".to_owned());
        }
        self.cut_jump(code)?;
        // 0: no container (an orphan jump account, the sweep); Proxmox numbers start at 100
        if vmid == 0 || !self.ct_running(vmid)? {
            return Ok(());
        }
        let out = self
            .ct_sh(vmid, CT_DISCONNECT, HOP_FROM, b"", 256)
            .map_err(|_| "disconnect_failed".to_owned())?;
        match String::from_utf8_lossy(&out).trim() {
            "LEFT=0" => Ok(()),
            "NOSS" => Err("disconnect_failed: ct_no_ss".to_owned()),
            "SSFAIL" => Err("disconnect_failed: ct_ss_failed".to_owned()),
            _ => Err("disconnect_failed".to_owned()),
        }
    }

    fn log(&mut self, line: &str) {
        let dir = self.paths.log.parent().unwrap_or(Path::new("/"));
        let _ = fs::DirBuilder::new().recursive(true).create(dir);
        if let Ok(mut f) = OpenOptions::new()
            .append(true)
            .create(true)
            .mode(0o640)
            .custom_flags(nix::libc::O_NOFOLLOW)
            .open(&self.paths.log)
        {
            let _ = f.write_all(format!("{line}\n").as_bytes());
        }
    }
}

/// sshd's list of revoked keys, in `/etc/ez2` (`RevokedKeys /etc/ez2/revoked.krl`).
const REVOKED_KEYS: &str = "revoked.krl";

/// The name a stop's temporary files carry in the place of an operation's: under the jump files'
/// lock one that is there was left by a stop that was killed.
const STOP_OP: &str = "stop";

impl<E: Exec> WhomHost for RealHost<E> {
    fn list_whom(&mut self, whom: &Whom, why: &str) -> Result<(), String> {
        self.list_rows(&[whom.row()], why)
    }

    fn computers(&self) -> Result<Vec<String>, String> {
        let dir = self.paths.etc.join("computers");
        let read = || -> std::io::Result<Vec<String>> {
            fs::read_dir(&dir)?
                .map(|n| Ok(n?.file_name().to_string_lossy().into_owned()))
                .collect()
        };
        match read() {
            // whatever else is there is nobody's: a computer's card only names one of these
            Ok(mut n) => {
                n.retain(|n| stoplist::computer_ok(n));
                n.sort();
                Ok(n)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(_) => Err("computers_unread".to_owned()),
        }
    }

    fn computer(&self, id: &str) -> Result<Option<crate::cards::Computer>, String> {
        let path = self.paths.etc.join("computers").join(id);
        match self.cards().computer(id) {
            Some(c) => Ok(Some(c)),
            None => match fs::symlink_metadata(path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                _ => Err("computer_unread".to_owned()),
            },
        }
    }

    fn tenant_word(&self, customer: &str) -> Option<String> {
        self.cards().tenant(customer)
    }

    fn whom_done(&self, whom: &Whom) -> bool {
        stopmarks::whom_done(&self.paths.stopped, whom)
    }

    fn set_whom_done(&mut self, whom: &Whom) -> bool {
        stopmarks::set_whom_done(&self.paths.stopped, whom)
    }
}

impl<E: Exec> crate::stopcard::CardHost for RealHost<E> {
    fn card(&self, serial: &str) -> Result<Option<crate::cards::Card>, String> {
        let path = self.paths.etc.join("cards").join(serial);
        match self.cards().card(serial) {
            Some(c) => Ok(Some(c)),
            None => match fs::symlink_metadata(path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                _ => Err("card_unread".to_owned()),
            },
        }
    }

    fn serials(&self) -> Result<Vec<String>, String> {
        let dir = self.paths.etc.join("cards");
        let read = || -> std::io::Result<Vec<String>> {
            fs::read_dir(&dir)?
                .map(|n| Ok(n?.file_name().to_string_lossy().into_owned()))
                .collect()
        };
        match read() {
            // whatever else is there is no card: a serial is only ever one of these
            Ok(mut n) => {
                n.retain(|n| crate::gate::hex_code(n));
                n.sort();
                Ok(n)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(_) => Err("cards_unread".to_owned()),
        }
    }

    fn computer_file(&self, id: &str) -> Result<Option<crate::cards::Computer>, String> {
        WhomHost::computer(self, id)
    }

    fn stopped_list(&self) -> Result<Stopped, String> {
        self.read_stopped().map_err(|b| b.word().to_owned())
    }

    fn list_rows(&mut self, rows: &[(stoplist::Kind, String)], why: &str) -> Result<(), String> {
        RealHost::list_rows(self, rows, why)
    }

    fn list_lost(
        &mut self,
        rows: &[(stoplist::Kind, String)],
        why: &str,
    ) -> Result<Result<(), String>, String> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| "clock".to_owned())?
            .as_secs();
        let at = stoplist::Place {
            dir: &self.paths.stopped,
            owner_uid: self.owner.uid,
            read_policy: self.read_policy,
            wait: &|| self.wait_a_bit(),
        };
        let krl = self.paths.etc.join(REVOKED_KEYS);
        let keygen = |words: &[&str]| -> Option<String> {
            let mut argv = vec![crate::sshkeywrite::SSH_KEYGEN];
            argv.extend_from_slice(words);
            let out = self.exec.run(&argv, b"", 4 * 1024 * 1024, 30).ok()?;
            String::from_utf8(out).ok()
        };
        stoplist::add_then(
            &at,
            now,
            rows,
            why,
            |_| true,
            |s| crate::revokedkeys::remake(s, &krl, &keygen).map_err(str::to_owned),
        )
        .map_err(|b| b.word().to_owned())
    }
}

impl<E: Exec> crate::stopentry::EntryHost for RealHost<E> {
    fn take_entry(&mut self, tenant: &str, fp: &str) -> Result<usize, String> {
        let lock = crate::entryfile::EntryLock::take(&self.paths.stopped, &|| self.wait_a_bit())?;
        // under the lock a temporary file of ours was left by a stop that was killed
        let tmp = crate::sshkeywrite::temp_path(&self.paths.entry, STOP_OP);
        if fs::symlink_metadata(&tmp).is_ok_and(|m| m.file_type().is_file()) {
            let _ = fs::remove_file(&tmp);
        }
        crate::entryfile::take_out(&lock, &self.paths.entry, tenant, fp, self.owner, STOP_OP)
            .map(|t| t.lines)
            .map_err(|e| match e {
                WriteBad::Refused(w) | WriteBad::RolledBack(w) | WriteBad::Stuck(w, _) => {
                    w.to_owned()
                }
            })
    }

    fn entry_in(&self, tenant: &str, fp: &str) -> Result<bool, String> {
        crate::entryfile::still_in(&self.paths.entry, tenant, fp).map_err(str::to_owned)
    }

    fn member_entries(
        &self,
        tenant: &str,
        member: &str,
    ) -> Result<Vec<crate::entryfile::EntryLine>, String> {
        crate::entryfile::member_keys(&self.paths.entry, tenant, member).map_err(str::to_owned)
    }
}

impl<E: Exec> KeyStopHost for RealHost<E> {
    fn listed(&self, tenant: &str, key: &str) -> bool {
        self.read_stopped().map_or(true, |l| l.ssh_key(tenant, key))
    }

    fn list_keys(&mut self, tenant: &str, keys: &[String], why: &str) -> Result<(), String> {
        let what: Vec<(stoplist::Kind, String)> = keys
            .iter()
            .map(|k| (stoplist::Kind::SshKey, format!("{tenant}/{k}")))
            .collect();
        self.list_rows(&what, why)
    }

    fn accounts(&self) -> Result<Vec<String>, String> {
        self.jump_accounts()
    }

    fn tenant_of(&self, site: &str) -> Result<Option<String>, String> {
        // the tenant alone: a record whose other parts are out of shape still says whose it is
        self.record(site)?
            .map(|r| {
                aib_cloud::site::record_tenant(&r)
                    .map(str::to_owned)
                    .ok_or_else(|| "site_no_tenant".to_owned())
            })
            .transpose()
    }

    fn keys_at(&self, site: &str) -> Result<Vec<String>, String> {
        Ok(match read_before(&self.jump_path(site))? {
            Before::Absent => Vec::new(),
            Before::Was(b) => String::from_utf8_lossy(&b)
                .lines()
                .flat_map(jumpfile::fingerprints)
                .collect(),
        })
    }

    fn jump(&self) -> Result<Jump, String> {
        match self.jump_lock() {
            Ok(l) => Ok(Jump {
                lock: Some(l),
                word: None,
            }),
            Err(b @ LockBad::Busy) => Err(b.word().to_owned()),
            // the one in memory keeps two stops apart, and what is owed can still be written there
            Err(b @ LockBad::Unopened) => {
                let _ = fs::DirBuilder::new()
                    .mode(0o700)
                    .create(&self.paths.stop_run);
                let wait = || self.wait_a_bit();
                match JumpLock::take(&self.paths.stop_run, &wait) {
                    Err(b @ LockBad::Busy) => Err(b.word().to_owned()),
                    l => Ok(Jump {
                        lock: l.ok(),
                        word: Some(b.word()),
                    }),
                }
            }
        }
    }

    fn take_out(
        &mut self,
        jump: &Jump,
        site: &str,
        keys: &[String],
    ) -> Result<Vec<String>, String> {
        if !valid_code(site) {
            return Err("site_code".to_owned());
        }
        let path = self.jump_path(site);
        let word = |e: WriteBad| match e {
            WriteBad::Refused(w) | WriteBad::RolledBack(w) | WriteBad::Stuck(w, _) => w.to_owned(),
        };
        match &jump.lock {
            Some(lock) => {
                let tmp = crate::sshkeywrite::temp_path(&path, STOP_OP);
                if fs::symlink_metadata(&tmp).is_ok_and(|m| m.file_type().is_file()) {
                    let _ = fs::remove_file(&tmp);
                }
                jumpfile::take_out(lock, &path, keys, self.owner, STOP_OP)
            }
            None => jumpfile::take_out_bare(&path, keys, self.owner, STOP_OP),
        }
        .map(|t| t.keys)
        .map_err(word)
    }

    fn cut(&mut self, site: &str) -> Result<(), String> {
        if !valid_code(site) {
            return Err("site_code".to_owned());
        }
        self.cut_jump(site)
    }

    fn pause(&mut self) {
        self.wait_a_second();
        self.wait_a_second();
    }

    fn now(&self) -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
    }

    fn owed_at(&self) -> (PathBuf, PathBuf) {
        (self.paths.stopped.clone(), self.paths.stop_run.clone())
    }

    fn key_at(&self, stage: Stage, tenant: &str, key: &str) -> bool {
        stopmarks::key_at(&self.paths.stopped, stage, tenant, key)
    }

    fn set_key(&mut self, stage: Stage, tenant: &str, key: &str) -> bool {
        stopmarks::set_key(&self.paths.stopped, stage, tenant, key)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::opstore::{with_held, LockPaths};
    use serde_json::json;
    use std::cell::RefCell;
    use std::collections::VecDeque;

    /// Answers in the order given; every call is kept (argv joined by a space, then the input).
    #[derive(Default)]
    struct Fake {
        answers: RefCell<VecDeque<Result<Vec<u8>, String>>>,
        calls: RefCell<Vec<(String, String)>>,
        /// The last argument of every call, whole.
        lasts: RefCell<Vec<String>>,
    }

    impl Fake {
        fn then(self, a: &str) -> Self {
            self.answers
                .borrow_mut()
                .push_back(Ok(a.as_bytes().to_vec()));
            self
        }
        /// The container running, its turn read as 7 and the next one taken.
        fn claimed(self) -> Self {
            self.then("status: running\n")
                .then("TURN=7\n")
                .then("RC=0\n")
        }
        fn fail(self) -> Self {
            self.answers
                .borrow_mut()
                .push_back(Err("exit 1".to_owned()));
            self
        }
        fn calls(&self) -> Vec<String> {
            self.calls.borrow().iter().map(|c| c.0.clone()).collect()
        }
    }

    impl Exec for Fake {
        fn run(
            &self,
            argv: &[&str],
            input: &[u8],
            _cap: usize,
            _secs: u64,
        ) -> Result<Vec<u8>, String> {
            if argv == [SLEEP, "0.1"] {
                stoplist::tests::short_wait();
                return Ok(Vec::new());
            }
            self.lasts
                .borrow_mut()
                .push(argv.last().copied().unwrap_or_default().to_owned());
            // the scripts are long: the program and the last argument say which call it was
            let short: Vec<&str> = argv
                .iter()
                .map(|a| {
                    if a.contains('\n') || a.len() > 40 {
                        "<script>"
                    } else {
                        a
                    }
                })
                .collect();
            self.calls
                .borrow_mut()
                .push((short.join(" "), String::from_utf8_lossy(input).into_owned()));
            if argv == [SLEEP, "1"] {
                return Ok(Vec::new());
            }
            self.answers
                .borrow_mut()
                .pop_front()
                .unwrap_or_else(|| Err("no answer".to_owned()))
        }
    }

    struct AllRead;
    impl KeyLines for AllRead {
        fn reads(&self, line: &str) -> bool {
            line.contains("ssh-ed25519 ")
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "aib-sshkeyhost-{name}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&d);
        for s in ["sites", "rosters", "fw", "keys", "log", "proc", "stopped"] {
            fs::create_dir_all(d.join(s)).unwrap();
        }
        stoplist::tests::empty(&d.join("stopped"));
        fs::set_permissions(d.join("keys"), fs::Permissions::from_mode(0o755)).unwrap();
        d
    }

    fn host(d: &Path, fake: Fake) -> RealHost<Fake> {
        RealHost {
            paths: HostPaths {
                records: d.join("sites"),
                removed: d.join("removed"),
                rosters: d.join("rosters"),
                firewall: d.join("fw"),
                keys_dir: d.join("keys"),
                dropin: d.join("40-ez2-jump.conf"),
                passwd: d.join("passwd"),
                group: d.join("group"),
                log: d.join("log/ssh-key.log"),
                stopped: d.join("stopped"),
                stop_run: d.join("run"),
                etc: d.join("etc"),
                entry: d.join("ez2-entry/authorized_keys"),
            },
            exec: fake,
            owner: {
                let m = fs::metadata(d).unwrap();
                Owner {
                    uid: m.uid(),
                    gid: m.gid(),
                }
            },
            lines: Box::new(AllRead),
            fw_wait: 3,
            // the container writes below are asked for on their own
            turns: BTreeMap::from([("site3".to_owned(), 7)]),
            read_policy: stoplist::tests::plain,
        }
    }

    /// The operation [`locked`] holds the lock as.
    const OP: &str = "20261210T010000Z-5a5b5c5f";

    /// Run `f` holding a host lock in `d`.
    fn locked<T>(d: &Path, f: impl FnOnce(&Held) -> T) -> T {
        let p = LockPaths {
            lock: d.join("host.lock"),
            proc_root: d.join("proc"),
            boot_id: d.join("boot_id"),
        };
        fs::write(&p.boot_id, "0b0b0b0b-0000-4000-8000-000000000003\n").unwrap();
        let pid = 4323;
        let pd = p.proc_root.join(pid.to_string());
        fs::create_dir_all(&pd).unwrap();
        let mut stat = format!("{pid} (aib-cloud-host) S");
        for _ in 0..18 {
            stat.push_str(" 0");
        }
        stat.push_str(" 77 0 0\n");
        fs::write(pd.join("stat"), stat).unwrap();
        let mut out = None;
        with_held(&p, OP, pid, |h| {
            out = Some(f(h));
            Ok(())
        })
        .unwrap();
        out.unwrap()
    }

    fn rec(hop: bool) -> Value {
        let mut v = json!({"site":"site3","ct":112,"ip":"10.77.0.12","hosts":"site3.example.net","wp":1,"locale":"zh_TW","created":"2026-11-09T03:33:11Z","template":900,"fw_group":"ez2-site-v2","tenant_id":"t-aaa"});
        if hop {
            v["hop"] = Value::Bool(true);
        }
        v
    }

    fn put_site(d: &Path, hop: bool) {
        let r = rec(hop);
        fs::write(
            d.join("sites/site3.json"),
            serde_json::to_string_pretty(&r).unwrap() + "\n",
        )
        .unwrap();
        let spec = spec_from_record(&r).unwrap();
        fs::write(d.join("fw/112.fw"), spec_firewall(&spec)).unwrap();
    }

    const RULE: &str = "-A veth112i0-IN -s 10.77.0.1/32 -p tcp -m tcp --dport 22 -j ACCEPT\n";

    #[test]
    fn the_site_is_read_from_its_record_and_an_unknown_code_is_none() {
        let d = scratch("site");
        put_site(&d, true);
        let h = host(&d, Fake::default());
        assert_eq!(
            h.site_ssh("site3").unwrap(),
            Some(SiteSsh {
                tenant: "t-aaa".into(),
                vmid: 112,
                ct_addr: "10.77.0.12".into(),
                hop_on: true
            })
        );
        assert_eq!(h.site_ssh("site9").unwrap(), None);
        assert!(h.site_ssh("../etc").is_err());
        let mut r = rec(false);
        r.as_object_mut().unwrap().remove("tenant_id");
        fs::write(d.join("sites/site4.json"), r.to_string()).unwrap();
        assert_eq!(h.site_ssh("site4").unwrap_err(), "site_no_tenant");
    }

    #[test]
    fn the_container_s_keys_come_only_with_their_rc_line_and_a_stopped_one_is_none() {
        let d = scratch("ctread");
        let k = "from=\"10.77.0.1\",restrict,pty,expiry-time=\"202701010000Z\" ssh-ed25519 AAAA";
        let fake = Fake::default()
            .then("status: running\n")
            .then(&format!("{k}\n\nRC=0\n"))
            .then("status: running\n")
            .then("RC=absent\n")
            .then("status: running\n")
            .then(&format!("{k}\n")) // cut short: no RC line
            .then("status: running\n")
            .then(&format!("{k}\n\nRC=1\n"))
            .then("status: running\n")
            .then("RC=not_a_file\n")
            .then("status: stopped\n");
        let h = host(&d, fake);
        assert_eq!(
            h.read_ct_keys(112, "site3").unwrap(),
            Some(vec![k.to_owned()])
        );
        assert_eq!(h.read_ct_keys(112, "site3").unwrap(), Some(vec![]));
        assert!(h.read_ct_keys(112, "site3").is_err());
        assert!(h.read_ct_keys(112, "site3").is_err());
        assert_eq!(
            h.read_ct_keys(112, "site3").unwrap_err(),
            "key_file_is_link"
        );
        assert_eq!(h.read_ct_keys(112, "site3").unwrap(), None);
        let calls = h.exec.calls();
        assert_eq!(calls[0], "/usr/sbin/pct status 112");
        assert_eq!(
            calls[1],
            "/usr/sbin/pct exec 112 -- /bin/sh -c <script> sh site3"
        );
    }

    #[test]
    fn the_container_file_is_written_by_the_container_from_stdin_and_read_back() {
        let d = scratch("ctwrite");
        let k = "from=\"10.77.0.1\",restrict,pty,expiry-time=\"202701010000Z\" ssh-ed25519 AAAA";
        let old = format!("{k} old\n");
        let fake = Fake::default()
            .then("status: running\n")
            .then(&format!("{old}\nRC=0\n"))
            .then("RC=0\n")
            .then("status: running\n")
            .then(&format!("{k}\n\nRC=0\n"));
        let mut h = host(&d, fake);
        let text = format!("{k}\n");
        locked(&d, |held| h.write_ct_keys(held, 112, "site3", &text)).unwrap();
        let calls = h.exec.calls.borrow();
        assert!(calls[2]
            .0
            .starts_with("/usr/sbin/pct exec 112 -- /bin/sh -c <script> sh "));
        assert_eq!(calls[2].1, text, "the text goes on standard input");
        drop(calls);
        let sum = crate::opstore::sha256_hex(text.as_bytes()).unwrap();
        assert_eq!(
            h.exec.lasts.borrow()[2],
            format!("site3 {} {sum} 7 {OP}", text.len()),
            "the site, the length, the SHA-256 and the turn go with it"
        );
        // read back otherwise: the old file goes back, rolled back
        let fake = Fake::default()
            .then("status: running\n")
            .then(&format!("{old}\nRC=0\n"))
            .then("RC=0\n")
            .then("status: running\n")
            .then("something else\n\nRC=0\n")
            .claimed()
            .then("RC=0\n")
            .then("status: running\n")
            .then(&format!("{old}\nRC=0\n"));
        let mut h = host(&d, fake);
        assert_eq!(
            locked(&d, |held| h.write_ct_keys(held, 112, "site3", &text)),
            Err(WriteBad::RolledBack("readback_differs"))
        );
        assert_eq!(
            h.exec.calls.borrow()[8].1,
            old,
            "the old text was written back"
        );
        // refused before anything: a line ssh-keygen does not read, a stopped container
        let mut h = host(&d, Fake::default());
        assert_eq!(
            locked(&d, |held| h.write_ct_keys(held, 112, "site3", "garbage\n")),
            Err(WriteBad::Refused("keygen_rejects_line"))
        );
        assert!(h.exec.calls().is_empty());
        let mut h = host(&d, Fake::default().then("status: stopped\n"));
        assert_eq!(
            locked(&d, |held| h.write_ct_keys(held, 112, "site3", &text)),
            Err(WriteBad::Refused("ct_not_running"))
        );
        let mut h = host(
            &d,
            Fake::default()
                .then("status: running\n")
                .then("\nRC=0\n")
                .then("RC=temp_exists\n"),
        );
        assert_eq!(
            locked(&d, |held| h.write_ct_keys(held, 112, "site3", &text)),
            Err(WriteBad::Refused("temp_exists"))
        );
        let mut h = host(
            &d,
            Fake::default()
                .then("status: running\n")
                .then("\nRC=0\n")
                .then("RC=key_file_not_regular\n"),
        );
        assert_eq!(
            locked(&d, |held| h.write_ct_keys(held, 112, "site3", &text)),
            Err(WriteBad::Refused("key_file_not_regular"))
        );
    }

    #[test]
    fn a_container_write_with_no_answer_is_read_to_know_whether_it_happened() {
        let d = scratch("ctnoanswer");
        let k = "from=\"10.77.0.1\",restrict,pty,expiry-time=\"202701010000Z\" ssh-ed25519 AAAA";
        let old = format!("{k} old\n");
        let text = format!("{k}\n");
        // no answer, the file as it was: nothing written
        let fake = Fake::default()
            .then("status: running\n")
            .then(&format!("{old}\nRC=0\n"))
            .then("")
            .claimed()
            .then("status: running\n")
            .then(&format!("{old}\nRC=0\n"));
        let mut h = host(&d, fake);
        assert_eq!(
            locked(&d, |held| h.write_ct_keys(held, 112, "site3", &text)),
            Err(WriteBad::Refused("ct_exec_failed"))
        );
        assert_eq!(h.exec.calls().len(), 8, "nothing written back");
        // no answer, and the next turn cannot be taken: the write may still land
        let fake = Fake::default()
            .then("status: running\n")
            .then(&format!("{old}\nRC=0\n"))
            .then("")
            .then("status: running\n")
            .fail();
        let mut h = host(&d, fake);
        assert!(matches!(
            locked(&d, |held| h.write_ct_keys(held, 112, "site3", &text)),
            Err(WriteBad::Stuck("ct_exec_failed", _))
        ));
        // no answer, but the new file is in: written
        let fake = Fake::default()
            .then("status: running\n")
            .then(&format!("{old}\nRC=0\n"))
            .fail()
            .claimed()
            .then("status: running\n")
            .then(&format!("{text}\nRC=0\n"))
            .then("status: running\n")
            .then(&format!("{text}\nRC=0\n"));
        let mut h = host(&d, fake);
        locked(&d, |held| h.write_ct_keys(held, 112, "site3", &text)).unwrap();
        // no answer, the file neither: the old one goes back
        let fake = Fake::default()
            .then("status: running\n")
            .then(&format!("{old}\nRC=0\n"))
            .fail()
            .claimed()
            .then("status: running\n")
            .then("half\n\nRC=0\n")
            .then("status: running\n")
            .then("half\n\nRC=0\n")
            .claimed()
            .then("RC=0\n")
            .then("status: running\n")
            .then(&format!("{old}\nRC=0\n"));
        let mut h = host(&d, fake);
        assert_eq!(
            locked(&d, |held| h.write_ct_keys(held, 112, "site3", &text)),
            Err(WriteBad::RolledBack("readback_differs"))
        );
        assert_eq!(
            h.exec.calls.borrow()[13].1,
            old,
            "the old text was written back"
        );
    }

    #[test]
    fn the_hop_goes_off_in_the_record_the_firewall_file_and_the_rules() {
        let d = scratch("hopoff");
        put_site(&d, true);
        let fake = Fake::default().then(RULE).then(""); // still on, then off
        let mut h = host(&d, fake);
        locked(&d, |held| h.hop_off(held, "site3")).unwrap();
        let r: Value =
            serde_json::from_str(&fs::read_to_string(d.join("sites/site3.json")).unwrap()).unwrap();
        assert!(r.get("hop").is_none());
        assert_eq!(r["tenant_id"], "t-aaa", "the rest of the record is kept");
        let fw = fs::read_to_string(d.join("fw/112.fw")).unwrap();
        assert!(!fw.lines().any(|l| l == HOP_RULE));
        assert_eq!(fw, spec_firewall(&spec_from_record(&rec(false)).unwrap()));
        assert_eq!(
            h.exec
                .calls()
                .iter()
                .filter(|c| c.starts_with(IPTABLES_SAVE))
                .count(),
            2
        );
        // and on again
        let mut h = host(&d, Fake::default().then(RULE));
        locked(&d, |held| h.hop_on(held, "site3")).unwrap();
        assert!(fs::read_to_string(d.join("fw/112.fw"))
            .unwrap()
            .lines()
            .any(|l| l == HOP_RULE));
    }

    /// What settle reads: the hop only when record, firewall file and rules say the same.
    #[test]
    fn the_hop_is_known_only_when_the_record_the_file_and_the_rules_agree() {
        let d = scratch("hopstate");
        for hop in [true, false] {
            put_site(&d, hop);
            let on = host(&d, Fake::default().then(RULE)).hop_state("site3");
            assert_eq!(on, Ok(hop.then_some(true)), "rules on, record {hop}");
            let off = host(&d, Fake::default().then("")).hop_state("site3");
            assert_eq!(off, Ok((!hop).then_some(false)), "rules off, record {hop}");
        }
        // record off, rules off, the file still with its rule
        let on = spec_firewall(&spec_from_record(&rec(true)).unwrap());
        fs::write(d.join("fw/112.fw"), on).unwrap();
        let h = host(&d, Fake::default().then(""));
        assert_eq!(h.hop_state("site3"), Ok(None));
    }

    /// Only that operation's three names go, and only regular files: a link is left and said.
    #[test]
    fn only_the_operation_s_own_temporary_files_are_cleared() {
        const OP: &str = "20261210T080000Z-00000001";
        const OTHER: &str = "20261210T080000Z-00000002";
        let d = scratch("temps");
        put_site(&d, false);
        let mut h = host(&d, Fake::default());
        let names = |op: &str| {
            [
                h.paths.rosters.join("t-aaa.json"),
                h.jump_path("site3"),
                h.record_path("site3"),
            ]
            .map(|p| crate::sshkeywrite::temp_path(&p, op))
        };
        let (mine, others) = (names(OP), names(OTHER));
        for p in mine.iter().chain(&others) {
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, "x").unwrap();
        }
        locked(&d, |held| h.clear_temps(held, "t-aaa", "site3", OP)).unwrap();
        assert!(mine.iter().all(|p| !p.exists()));
        assert!(others.iter().all(|p| p.exists()));
        std::os::unix::fs::symlink(&others[0], &mine[1]).unwrap();
        let r = locked(&d, |held| h.clear_temps(held, "t-aaa", "site3", OP));
        assert_eq!(r, Err("temp_left".to_owned()));
        assert!(others[0].exists());
        let r = locked(&d, |held| h.clear_temps(held, "t-aaa", "site3", "../x"));
        assert_eq!(r, Err("temp_name".to_owned()));
    }

    #[test]
    fn a_hop_that_does_not_come_on_is_put_back_and_one_not_going_off_stays_off() {
        let d = scratch("hopwait");
        put_site(&d, false);
        let rec0 = fs::read(d.join("sites/site3.json")).unwrap();
        let fw0 = fs::read(d.join("fw/112.fw")).unwrap();
        let mut h = host(&d, Fake::default().then("").then("").then("").then(""));
        let e = locked(&d, |held| h.hop_on(held, "site3")).unwrap_err();
        assert_eq!(e, "hop_failed: not_in_force");
        assert_eq!(fs::read(d.join("sites/site3.json")).unwrap(), rec0);
        assert_eq!(fs::read(d.join("fw/112.fw")).unwrap(), fw0);
        put_site(&d, true);
        let mut h = host(
            &d,
            Fake::default().then(RULE).then(RULE).then(RULE).then(RULE),
        );
        assert!(locked(&d, |held| h.hop_off(held, "site3")).is_err());
        assert!(
            !fs::read_to_string(d.join("fw/112.fw"))
                .unwrap()
                .contains(HOP_RULE),
            "left off"
        );
    }

    #[test]
    fn a_firewall_file_not_as_the_record_says_is_not_touched() {
        let d = scratch("hopquar");
        put_site(&d, true);
        let q = "[OPTIONS]\nenable: 1\npolicy_in: DROP\npolicy_out: DROP\n\n[RULES]\n";
        fs::write(d.join("fw/112.fw"), q).unwrap();
        let rec0 = fs::read(d.join("sites/site3.json")).unwrap();
        let mut h = host(&d, Fake::default());
        assert_eq!(
            locked(&d, |held| h.hop_on(held, "site3")).unwrap_err(),
            "fw_not_as_record"
        );
        assert_eq!(fs::read_to_string(d.join("fw/112.fw")).unwrap(), q);
        assert_eq!(fs::read(d.join("sites/site3.json")).unwrap(), rec0);
        assert!(h.exec.calls().is_empty());
        // going off: the firewall file stays, the record loses its hop and says so
        assert_eq!(
            locked(&d, |held| h.hop_off(held, "site3")).unwrap_err(),
            "hop_failed: fw_not_as_record (record off)"
        );
        assert_eq!(fs::read_to_string(d.join("fw/112.fw")).unwrap(), q);
        let r: Value =
            serde_json::from_str(&fs::read_to_string(d.join("sites/site3.json")).unwrap()).unwrap();
        assert!(r.get("hop").is_none());
        assert_eq!(r["tenant_id"], "t-aaa", "the rest of the record is kept");
        assert!(h.exec.calls().is_empty());
        // off already: nothing to do there, still not ours
        assert_eq!(
            locked(&d, |held| h.hop_off(held, "site3")).unwrap_err(),
            "fw_not_as_record"
        );
    }

    #[test]
    fn only_the_one_account_and_the_hop_s_connections_are_cut() {
        let d = scratch("disc");
        fs::write(
            d.join("passwd"),
            "root:x:0:0::/root:/bin/bash\nez2j-site3:x:998:997::/nonexistent:/usr/sbin/nologin\n",
        )
        .unwrap();
        let fake = Fake::default()
            .then("PIDS=4001 4002 \n") // the kill
            .then("") // none of those left
            .then("status: running\n")
            .then("LEFT=0\n");
        let mut h = host(&d, fake);
        h.disconnect("site3", 112).unwrap();
        let calls = h.exec.calls();
        assert_eq!(calls[0], "/bin/sh -c <script> sh ez2j-site3");
        assert_eq!(
            calls[1], "/bin/sh -c <script> sh ez2j-site3 4001 4002",
            "only the processes that were killed are looked for"
        );
        assert_eq!(
            calls[3],
            "/usr/sbin/pct exec 112 -- /bin/sh -c <script> sh 10.77.0.1"
        );
        assert!(HOST_KILL.contains("pgrep -u \"$1\""));
        // none there: nothing to look for again
        let mut h = host(&d, Fake::default().then("PIDS=\n"));
        h.disconnect("site3", 0).unwrap();
        assert_eq!(h.exec.calls().len(), 1);
        // a kill that does not say what it ended is a failure
        let mut h = host(&d, Fake::default().then(""));
        assert_eq!(h.disconnect("site3", 0).unwrap_err(), "disconnect_failed");
        let mut h = host(&d, Fake::default().then("PIDS=4001;x\n"));
        assert_eq!(h.disconnect("site3", 0).unwrap_err(), "disconnect_failed");
        // a session that stays is a failure; no account means nothing on the host to end
        let mut h = host(
            &d,
            Fake::default()
                .then("PIDS=4001\n")
                .fail()
                .fail()
                .fail()
                .fail()
                .fail(),
        );
        assert_eq!(h.disconnect("site3", 112).unwrap_err(), "disconnect_failed");
        let mut h = host(
            &d,
            Fake::default().then("status: running\n").then("LEFT=1\n"),
        );
        assert_eq!(h.disconnect("site9", 113).unwrap_err(), "disconnect_failed");
        assert_eq!(h.exec.calls()[0], "/usr/sbin/pct status 113");
        let mut h = host(&d, Fake::default().then("status: running\n").then("NOSS\n"));
        assert!(h.disconnect("site9", 113).unwrap_err().contains("ct_no_ss"));
        let mut h = host(
            &d,
            Fake::default().then("status: running\n").then("SSFAIL\n"),
        );
        assert_eq!(
            h.disconnect("site9", 113).unwrap_err(),
            "disconnect_failed: ct_ss_failed"
        );
    }

    /// A script as the container's shell runs it, with `before` in front (shell functions in
    /// place of programs), `arg` as `$1` and `input` on its standard input.
    fn run_script(before: &str, script: &str, arg: &str, input: &[u8]) -> String {
        use std::process::{Command, Stdio};
        let mut c = Command::new("/bin/sh")
            .args(["-c", &format!("{before}\n{script}"), "sh", arg])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        // a script that ends before reading its input closes the pipe: not this test's matter
        let _ = c.stdin.take().unwrap().write_all(input);
        let out = c.wait_with_output().unwrap();
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }

    /// CT_DISCONNECT with `ss` answering `first`, then `second` (each the body of a shell
    /// function), and `kill` / `sleep` only written down: the word it says, what it killed.
    fn cut(name: &str, first: &str, second: &str) -> (String, String) {
        let d = scratch(name);
        let (n, k) = (d.join("looked"), d.join("killed"));
        let before = format!(
            "ss() {{ if [ -e '{n}' ]; then {second}; else : > '{n}'; {first}; fi; }}\nkill() {{ echo \"$*\" >> '{k}'; }}\nsleep() {{ :; }}",
            n = n.display(),
            k = k.display()
        );
        let said = run_script(&before, CT_DISCONNECT, HOP_FROM, b"");
        (said, fs::read_to_string(k).unwrap_or_default())
    }

    #[test]
    fn a_container_whose_ss_fails_is_never_none_left() {
        const ONE: &str = "echo '0 0 10.77.0.16:22 10.77.0.1:4001 users:((\"sshd\",pid=71,fd=4))'";
        let fails = |n, a, b| cut(n, a, b).0;
        assert_eq!(fails("ss1", "return 1", "return 1"), "SSFAIL");
        assert_eq!(fails("ss5", "return 1", ":"), "SSFAIL", "the first look");
        assert_eq!(fails("ss2", ONE, "return 1"), "SSFAIL", "the second look");
        assert_eq!(
            fails("ss3", "echo '0 0 somewhere:22 elsewhere:9'", ":"),
            "SSFAIL",
            "a line that does not say the host's end"
        );
        assert_eq!(fails("ss4", ":", ":"), "LEFT=0", "no connection at all");
    }

    #[test]
    fn only_the_connections_just_cut_are_looked_for_again() {
        // two connections (one with two processes); the container's own address starts like
        // the host's
        const TWO: &str = "echo '0 0 10.77.0.16:22 10.77.0.1:4001 users:((\"sshd\",pid=72,fd=4),(\"sshd\",pid=71,fd=4))'; echo '0 0 10.77.0.16:22 10.77.0.1:4002 users:((\"sshd\",pid=73,fd=4))'";
        let (said, killed) = cut("cut1", TWO, ":");
        assert_eq!(said, "LEFT=0");
        assert_eq!(killed, "-KILL 71 72 73\n");
        // another key's connection came in meanwhile: not a failure, not killed
        let (said, killed) = cut("cut2", TWO, "echo '0 0 10.77.0.16:22 10.77.0.1:40021'");
        assert_eq!(said, "LEFT=0");
        assert_eq!(killed, "-KILL 71 72 73\n");
        // one of those just cut is still there, next to a new one
        let (said, _) = cut(
            "cut3",
            TWO,
            "echo '0 0 10.77.0.16:22 10.77.0.1:5000'; echo '0 0 10.77.0.16:22 10.77.0.1:4002'",
        );
        assert_eq!(said, "LEFT=1");
        // the same two on a socket open to both protocols, one of them still there
        const BOTH: &str = "echo '0 0 [::ffff:10.77.0.16]:22 [::ffff:10.77.0.1]:4001 users:((\"sshd\",pid=71,fd=4))'; echo '0 0 [::ffff:10.77.0.16]:22 [::ffff:10.77.0.1]:4002 users:((\"sshd\",pid=73,fd=4))'";
        let (said, killed) = cut("cut5", BOTH, ":");
        assert_eq!(said, "LEFT=0");
        assert_eq!(killed, "-KILL 71 73\n");
        let (said, _) = cut(
            "cut6",
            BOTH,
            "echo '0 0 [::ffff:10.77.0.16]:22 [::ffff:10.77.0.1]:4002'",
        );
        assert_eq!(said, "LEFT=1");
        // ss names no process: nothing to kill, still there
        const BARE: &str = "echo '0 0 10.77.0.16:22 10.77.0.1:4001'";
        let (said, killed) = cut("cut4", BARE, BARE);
        assert_eq!(said, "LEFT=1");
        assert_eq!(killed, "");
    }

    /// What the container has and this machine may not: root's files are this user's, `flock`
    /// always gets its lock; a Mac may only have `shasum`, and its `sync` takes no file.
    const AS_ROOT: &str = "chown() { :; }\nflock() { :; }\ncommand -v sha256sum >/dev/null 2>&1 || sha256sum() { shasum -a 256; }\n[ \"$(uname)\" = Linux ] || sync() { :; }\nls() { command ls \"$@\" | tr -s ' ' | sed \"s/ $(id -u) / 0 /\"; }";

    /// `script` as site3's container runs it, its two folders in `d`.
    fn in_ct(d: &Path, before: &str, script: &str, arg: &str, input: &str) -> String {
        let mine = script
            .replace(
                "=/etc/ssh/authorized_keys",
                &format!("='{}'", d.join("keys").display()),
            )
            .replace(
                "=/var/lib/ez2-ssh-key",
                &format!("='{}'", d.join("turns").display()),
            );
        assert!(!mine.contains("=/etc/") && !mine.contains("=/var/lib/"));
        run_script(
            &format!("{AS_ROOT}\n{before}"),
            &mine,
            arg,
            input.as_bytes(),
        )
    }

    /// CT_WRITE's argument for `text` in the turn `turn`.
    fn write_arg(text: &str, turn: &str) -> String {
        let sum = crate::opstore::sha256_hex(text.as_bytes()).unwrap();
        format!("site3 {} {sum} {turn}", text.len())
    }

    /// The names in the key folder.
    fn key_names(d: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(d.join("keys"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn the_container_renames_only_the_whole_text() {
        let d = scratch("ctwhole");
        let f = d.join("keys/site3");
        let (old, text) = ("old line\n", "line one\nline two\n");
        fs::write(&f, old).unwrap();
        assert_eq!(in_ct(&d, "", CT_CLAIM, "site3 0 1 op-a", ""), "RC=0");
        let turn = "1 op-a";
        // nothing came, half came, the same length of something else, no length and sum given
        for (arg, input) in [
            (write_arg(text, turn), ""),
            (write_arg(text, turn), "line one\n"),
            (write_arg(text, turn), "line one\nline 2wo\n"),
            ("site3".to_owned(), text),
        ] {
            assert_eq!(
                in_ct(&d, "", CT_WRITE, &arg, input),
                "RC=input_cut",
                "{input:?}"
            );
            assert_eq!(fs::read_to_string(&f).unwrap(), old, "{input:?}");
            assert_eq!(key_names(&d), ["site3"], "{input:?}: no temporary file");
        }
        let write = |x: &str| in_ct(&d, "", CT_WRITE, &write_arg(x, turn), x);
        assert_eq!(write(text), "RC=0");
        assert_eq!(fs::read_to_string(&f).unwrap(), text);
        assert_eq!(fs::metadata(&f).unwrap().mode() & 0o7777, 0o644);
        // the last key gone: an empty file that is meant to be empty
        assert_eq!(write(""), "RC=0");
        assert_eq!(fs::read_to_string(&f).unwrap(), "");
        assert_eq!(key_names(&d), ["site3"]);
    }

    #[test]
    fn a_container_write_that_lands_after_a_later_turn_changes_nothing() {
        let d = scratch("ctlate");
        let f = d.join("keys/site3");
        fs::write(&f, "A\nB\n").unwrap();
        let claim = |arg: &str| in_ct(&d, "", CT_CLAIM, arg, "");
        let write = |x: &str, turn: &str| in_ct(&d, "", CT_WRITE, &write_arg(x, turn), x);
        // no turn was ever taken: nothing is written
        assert_eq!(write("A\n", "1 op-a"), "RC=turn_lost");
        assert_eq!(in_ct(&d, "", CT_TURN, "site3", ""), "TURN=0");
        assert_eq!(claim("site3 0 1 op-a"), "RC=0");
        assert_eq!(in_ct(&d, "", CT_TURN, "site3", ""), "TURN=1");
        // a temporary file op-a left, one of the version before, and somebody's link
        for n in [".site3.1.op-a.ez2new", ".site3.ez2new", ".site4.ez2new"] {
            fs::write(d.join("keys").join(n), "x").unwrap();
        }
        std::os::unix::fs::symlink("/nowhere", d.join("keys/.site3.l.ez2new")).unwrap();
        // op-b takes the key A out
        assert_eq!(claim("site3 1 2 op-b"), "RC=0");
        assert_eq!(
            key_names(&d),
            [".site3.l.ez2new", ".site4.ez2new", "site3"],
            "only this site's own plain temporary files go"
        );
        assert_eq!(write("B\n", "2 op-b"), "RC=0");
        // op-a's write lands now, then its claim: neither changes anything
        assert_eq!(write("A\nB\n", "1 op-a"), "RC=turn_lost");
        assert_eq!(claim("site3 0 1 op-a"), "RC=turn_moved");
        assert_eq!(claim("site3 1 2 op-a"), "RC=turn_moved");
        // the same number under another name is not the turn either
        assert_eq!(write("A\nB\n", "2 op-a"), "RC=turn_lost");
        assert_eq!(fs::read_to_string(&f).unwrap(), "B\n");
        assert_eq!(in_ct(&d, "", CT_TURN, "site3", ""), "TURN=2");
        assert_eq!(key_names(&d), [".site3.l.ez2new", ".site4.ez2new", "site3"]);
        // the lock is held by another for too long: said, nothing written
        let busy = "flock() { return 1; }";
        let arg = write_arg("A\n", "2 op-b");
        assert_eq!(in_ct(&d, busy, CT_WRITE, &arg, "A\n"), "RC=turn_busy");
        assert_eq!(
            in_ct(&d, busy, CT_CLAIM, "site3 2 3 op-c", ""),
            "RC=turn_busy"
        );
        assert_eq!(fs::read_to_string(&f).unwrap(), "B\n");
        // a turn file nobody can read gives no turn
        fs::write(d.join("turns/site3.turn"), "x\n").unwrap();
        assert_eq!(in_ct(&d, "", CT_TURN, "site3", ""), "RC=turn_unread");
        assert_eq!(claim("site3 0 1 op-c"), "RC=turn_moved");
        // an empty one neither; repaired as CT_CLAIM says, turns go on and the late claim does not
        fs::write(d.join("turns/site3.turn"), "").unwrap();
        assert_eq!(in_ct(&d, "", CT_TURN, "site3", ""), "RC=turn_unread");
        assert_eq!(claim("site3 0 1 op-c"), "RC=turn_moved");
        fs::write(d.join("turns/site3.turn"), "1765350000 repaired\n").unwrap();
        assert_eq!(in_ct(&d, "", CT_TURN, "site3", ""), "TURN=1765350000");
        assert_eq!(claim("site3 2 3 op-c"), "RC=turn_moved");
        assert_eq!(claim("site3 1765350000 1765350001 op-d"), "RC=0");
        assert_eq!(write("A\n", "1765350001 op-d"), "RC=0");
    }

    /// The text reaches the disk before the rename, the rename before `RC=0`; a `sync` that fails
    /// is never `RC=0` (18992 L1, N2).
    #[test]
    fn a_turn_and_a_key_file_are_on_the_disk_before_they_are_said() {
        let d = scratch("ctsync");
        let (f, turn) = (d.join("keys/site3"), d.join("turns/site3.turn"));
        fs::write(&f, "old\n").unwrap();
        // what is synced, and the file's text at that moment; the sync of `bad` fails
        let sync = |of: &Path, bad: &str| {
            format!(
                "sync() {{ echo \"${{1##*/}}|$(cat '{}' 2>/dev/null)\" >> '{}'; [ \"${{1##*/}}\" != '{bad}' ]; }}",
                of.display(),
                d.join("synced").display()
            )
        };
        let synced = || {
            let t = fs::read_to_string(d.join("synced")).unwrap_or_default();
            let _ = fs::remove_file(d.join("synced"));
            t
        };
        let claim = |arg: &str, bad: &str| in_ct(&d, &sync(&turn, bad), CT_CLAIM, arg, "");
        assert_eq!(claim("site3 0 1 op-a", ""), "RC=0");
        assert_eq!(synced(), ".site3.1.op-a|\nturns|1 op-a\n");
        // the text is not on the disk: the turn stays, nothing is left beside it
        assert_eq!(claim("site3 1 2 op-b", ".site3.2.op-b"), "RC=turn_failed");
        assert_eq!(fs::read_to_string(&turn).unwrap(), "1 op-a\n");
        assert!(!d.join("turns/.site3.2.op-b").exists());
        // the rename is not: no turn is given, the number may have gone up
        assert_eq!(claim("site3 1 2 op-b", "turns"), "RC=turn_failed");
        assert_eq!(claim("site3 2 3 op-c", ""), "RC=0");
        synced();
        let write =
            |x: &str, bad: &str| in_ct(&d, &sync(&f, bad), CT_WRITE, &write_arg(x, "3 op-c"), x);
        assert_eq!(write("new\n", ".site3.3.op-c.ez2new"), "RC=stage_failed");
        assert_eq!(fs::read_to_string(&f).unwrap(), "old\n");
        assert_eq!(key_names(&d), ["site3"]);
        synced();
        assert_eq!(write("new\n", ""), "RC=0");
        assert_eq!(synced(), ".site3.3.op-c.ez2new|old\nkeys|new\n");
        assert_eq!(write("newer\n", "keys"), "RC=sync_failed");
        assert_eq!(fs::read_to_string(&f).unwrap(), "newer\n");
    }

    #[test]
    fn only_root_can_open_the_container_s_turn_folder() {
        let d = scratch("ctturndir");
        let s = d.join("turns");
        let claim = |before: &str| in_ct(&d, before, CT_CLAIM, "site3 0 1 op-a", "");
        let mode = |p: &Path| fs::metadata(p).unwrap().mode() & 0o7777;
        // one that others can open, one that is a link, one that is not root's
        fs::create_dir(&s).unwrap();
        fs::set_permissions(&s, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(claim(""), "RC=turn_dir_unsafe");
        fs::set_permissions(&s, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(
            claim("ls() { echo 'drwx------ 2 1000 1000 64 Dec 10 12:00 x'; }"),
            "RC=turn_dir_unsafe"
        );
        fs::remove_dir(&s).unwrap();
        fs::create_dir(d.join("else")).unwrap();
        std::os::unix::fs::symlink(d.join("else"), &s).unwrap();
        assert_eq!(claim(""), "RC=turn_dir_unsafe");
        assert_eq!(fs::read_dir(d.join("else")).unwrap().count(), 0);
        fs::remove_file(&s).unwrap();
        // made by the claim: the folder, the lock and the turn are its owner's alone
        assert_eq!(claim(""), "RC=0");
        assert_eq!(mode(&s), 0o700);
        assert_eq!(mode(&s.join("site3.lock")), 0o600);
        assert_eq!(mode(&s.join("site3.turn")), 0o600);
    }

    #[test]
    fn a_turn_is_read_taken_and_used_up_by_one_write() {
        let d = scratch("turn");
        // another claim landed in between once: read again
        let fake = Fake::default()
            .then("status: running\n")
            .then("TURN=3\n")
            .then("RC=turn_moved\n")
            .then("TURN=4\n")
            .then("RC=0\n");
        let mut h = host(&d, fake);
        assert_eq!(locked(&d, |held| h.claim_ct(held, 112, "site3")), Ok(true));
        assert_eq!(h.exec.lasts.borrow()[4], format!("site3 4 5 {OP}"));
        assert_eq!(h.turns.get("site3"), Some(&5));
        // a stopped container, and every answer that is not a turn: the old turn is gone too
        let mut h = host(&d, Fake::default().then("status: stopped\n"));
        assert_eq!(locked(&d, |held| h.claim_ct(held, 112, "site3")), Ok(false));
        assert!(h.turns.is_empty());
        for (turn, said, word) in [
            ("RC=turn_unread\n", "", "turn_unread"),
            ("TURN=18446744073709551615\n", "", "turn_unread"),
            ("TURN=1\n", "RC=no_flock\n", "no_flock"),
            ("TURN=1\n", "RC=turn_dir_unsafe\n", "turn_dir_unsafe"),
            ("TURN=1\n", "RC=turn_busy\n", "turn_busy"),
            ("TURN=1\n", "", "turn_failed"),
        ] {
            let fake = Fake::default()
                .then("status: running\n")
                .then(turn)
                .then(said);
            let mut h = host(&d, fake);
            assert_eq!(
                locked(&d, |held| h.claim_ct(held, 112, "site3")),
                Err(word.to_owned())
            );
            assert!(h.turns.is_empty(), "{word}");
        }
        // without a turn nothing is sent to be written
        let mut h = host(
            &d,
            Fake::default()
                .then("status: running\n")
                .then("\nRC=0\n")
                .then("RC=0\n"),
        );
        h.turns.clear();
        assert_eq!(
            locked(&d, |held| h.write_ct_keys(
                held,
                112,
                "site3",
                "ssh-ed25519 AAAA\n"
            )),
            Err(WriteBad::Refused("no_turn"))
        );
        assert_eq!(h.exec.calls().len(), 2);
    }

    #[test]
    fn a_cut_container_write_is_refused_as_nothing_written() {
        let d = scratch("ctcut");
        let mut h = host(
            &d,
            Fake::default()
                .then("status: running\n")
                .then("\nRC=0\n")
                .then("RC=input_cut\n"),
        );
        assert_eq!(
            locked(&d, |held| h.write_ct_keys(
                held,
                112,
                "site3",
                "ssh-ed25519 AAAA\n"
            )),
            Err(WriteBad::Refused("input_cut"))
        );
    }

    /// Removed is said only by the record among the removed ones, never by a live record that is
    /// not there (18992 M1 on dc990f13dd).
    #[test]
    fn a_site_is_removed_only_when_its_record_says_so() {
        let d = scratch("removed");
        let h = host(&d, Fake::default());
        assert!(!h.site_removed("site9"), "reason: absent_taken_as_removed");
        fs::create_dir(d.join("removed")).unwrap();
        let gone = d.join("removed/site9.json");
        for other in ["", "{}", r#"{"site": "site8"}"#] {
            fs::write(&gone, other).unwrap();
            assert!(!h.site_removed("site9"), "{other:?}");
        }
        fs::write(&gone, r#"{"site": "site9"}"#).unwrap();
        assert!(h.site_removed("site9"));
        assert!(!h.site_removed("../site9"));
        // a live record, readable or not, comes first
        fs::write(d.join("sites/site9.json"), "x").unwrap();
        assert!(!h.site_removed("site9"), "reason: live_taken_as_removed");
    }

    #[test]
    fn a_container_rename_not_on_the_disk_is_never_done() {
        let d = scratch("ctunsynced");
        let fake = Fake::default()
            .then("status: running\n")
            .then("\nRC=0\n")
            .then("RC=sync_failed\n");
        let mut h = host(&d, fake);
        assert_eq!(
            locked(&d, |held| h.write_ct_keys(
                held,
                112,
                "site3",
                "ssh-ed25519 AAAA\n"
            )),
            Err(WriteBad::Stuck(
                "sync_failed",
                PathBuf::from("ct112:/etc/ssh/authorized_keys/site3")
            ))
        );
    }

    #[test]
    fn the_jump_account_is_made_once_in_the_jump_group_with_no_shell() {
        let d = scratch("acct");
        fs::write(d.join("group"), "root:x:0:\nez2jump:x:997:\n").unwrap();
        fs::write(d.join("passwd"), "root:x:0:0::/root:/bin/bash\n").unwrap();
        // useradd is faked: the test writes what it would have
        let mut h = host(&d, Fake::default().then(""));
        let p = d.join("passwd");
        let e = locked(&d, |held| h.ensure_jump_account(held, "site3")).unwrap_err();
        assert_eq!(
            e, "jump_account_differs",
            "useradd said 0 but nothing reads back"
        );
        assert_eq!(
            h.exec.calls()[0],
            "/usr/sbin/useradd --system --no-create-home --home-dir /nonexistent --shell /usr/sbin/nologin --gid ez2jump ez2j-site3"
        );
        fs::write(
            &p,
            "root:x:0:0::/root:/bin/bash\nez2j-site3:x:998:997::/nonexistent:/usr/sbin/nologin\n",
        )
        .unwrap();
        let mut h = host(&d, Fake::default());
        locked(&d, |held| h.ensure_jump_account(held, "site3")).unwrap();
        assert!(h.exec.calls().is_empty(), "there already: nothing run");
        // the right group but a shell: not as add makes it either
        fs::write(&p, "ez2j-site3:x:998:997::/nonexistent:/bin/bash\n").unwrap();
        let mut h = host(&d, Fake::default());
        assert_eq!(
            locked(&d, |held| h.ensure_jump_account(held, "site3")).unwrap_err(),
            "jump_account_differs"
        );
        fs::write(&p, "ez2j-site3:x:998:100::/nonexistent:/bin/bash\n").unwrap();
        let mut h = host(&d, Fake::default());
        assert_eq!(
            locked(&d, |held| h.ensure_jump_account(held, "site3")).unwrap_err(),
            "jump_account_differs"
        );
        assert_eq!(h.jump_accounts().unwrap(), ["site3"]);
    }

    #[test]
    fn the_roster_is_written_whole_and_put_back() {
        let d = scratch("roster");
        let p = d.join("rosters/t-aaa.json");
        fs::write(&p, "{\"old\":1}\n").unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o640)).unwrap();
        let mut h = host(&d, Fake::default());
        let before = locked(&d, |held| h.write_roster(held, "t-aaa", "{\"new\":2}\n")).unwrap();
        assert_eq!(fs::read_to_string(&p).unwrap(), "{\"new\":2}\n");
        assert_eq!(
            fs::metadata(&p).unwrap().mode() & 0o7777,
            0o640,
            "the old mode is kept"
        );
        locked(&d, |held| h.put_back_roster(held, "t-aaa", &before)).unwrap();
        assert_eq!(fs::read_to_string(&p).unwrap(), "{\"old\":1}\n");
        assert_eq!(
            h.roster_text("t-aaa").unwrap().as_deref(),
            Some("{\"old\":1}\n")
        );
        // a temporary file of an operation that was cut does not stop this one; one of its own does
        fs::write(d.join("rosters/.t-aaa.json.ez2new"), "x").unwrap();
        fs::write(d.join("rosters/.t-aaa.json.op-cut.ez2new"), "x").unwrap();
        locked(&d, |held| h.write_roster(held, "t-aaa", "{}\n")).unwrap();
        locked(&d, |held| h.put_back_roster(held, "t-aaa", &before)).unwrap();
        fs::write(d.join(format!("rosters/.t-aaa.json.{OP}.ez2new")), "x").unwrap();
        assert_eq!(
            locked(&d, |held| h.write_roster(held, "t-aaa", "{}\n")).unwrap_err(),
            WriteBad::Refused("temp_exists")
        );
        assert_eq!(fs::read_to_string(&p).unwrap(), "{\"old\":1}\n");
    }

    #[test]
    fn the_log_gets_one_line_per_call() {
        let d = scratch("log");
        let mut h = host(&d, Fake::default());
        h.log("a");
        h.log("b");
        assert_eq!(
            fs::read_to_string(d.join("log/ssh-key.log")).unwrap(),
            "a\nb\n"
        );
    }

    /// The real files: a remove takes the key's line out while the lock is free, says busy while
    /// another holds it, and without the lock's file takes it out all the same but is not done.
    #[test]
    fn a_jump_line_goes_out_under_the_jump_files_own_lock() {
        const BODY: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIAEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEB";
        let d = scratch("jumplock");
        let mut h = host(&d, Fake::default());
        let f = d.join("keys/ez2j-site3");
        let text = format!("# kept\nrestrict ssh-ed25519 {BODY}\n");
        fs::write(&f, &text).unwrap();
        let other =
            JumpLock::take(&d.join("stopped"), &stoplist::tests::short_wait).map_err(LockBad::word);
        assert_eq!(
            locked(&d, |held| h.take_out_jump_key(held, "site3", BODY)),
            Err(WriteBad::Refused("jump_busy")),
            "reason: written_past_the_holder"
        );
        assert_eq!(fs::read_to_string(&f).unwrap(), text);
        drop(other.unwrap());
        let got = locked(&d, |held| h.take_out_jump_key(held, "site3", BODY)).unwrap();
        assert_eq!((got.lines, got.left), (1, vec!["# kept".to_owned()]));
        assert_eq!(fs::read_to_string(&f).unwrap(), "# kept\n");
        fs::write(&f, &text).unwrap();
        h.paths.stopped = d.join("none");
        assert_eq!(
            locked(&d, |held| h.take_out_jump_key(held, "site3", BODY)),
            Err(WriteBad::Stuck("jump_lock", f.clone())),
            "reason: said_done_without_the_lock"
        );
        assert_eq!(
            fs::read_to_string(&f).unwrap(),
            "# kept\n",
            "reason: held_back_without_the_lock"
        );
    }

    /// A stop of one key on real files, with no host lock anywhere: the line, the list, the cut of
    /// that one account twice, the marks; a temporary file a killed stop left does not stop it, a
    /// link in its place does. The timer's next run does nothing.
    #[test]
    fn a_stopped_key_goes_out_of_the_real_files_without_the_host_lock() {
        const BODY: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIAEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEB";
        let key = jumpfile::fingerprints(BODY).remove(0);
        let keys = [key.clone()];
        let d = scratch("stopkey");
        put_site(&d, true);
        fs::write(
            d.join("passwd"),
            "ez2j-site3:x:998:997::/nonexistent:/usr/sbin/nologin\n",
        )
        .unwrap();
        let f = d.join("keys/ez2j-site3");
        let text = format!("# kept\nrestrict ssh-ed25519 {BODY}\n");
        fs::write(&f, &text).unwrap();
        let temp = d.join("keys/.ez2j-site3.stop.ez2new");
        std::os::unix::fs::symlink(d.join("elsewhere"), &temp).unwrap();
        let none = BTreeMap::new();
        // who is in is cut though the line stays
        let mut h = host(
            &d,
            Fake::default()
                .then("PIDS=4001 \n")
                .then("")
                .then("PIDS=\n"),
        );
        let left = crate::stopkeys::block(&mut h, "t-aaa", &keys, &none, "ticket-1");
        assert_eq!(left.len(), 1, "{left:?}");
        assert_eq!(left[0].word, "temp_exists", "reason: link_taken_away");
        assert!(h.read_stopped().unwrap().ssh_key("t-aaa", &key));

        fs::remove_file(&temp).unwrap();
        fs::write(&temp, "half").unwrap();
        let mut h = host(
            &d,
            Fake::default()
                .then("PIDS=4001 \n")
                .then("")
                .then("PIDS=\n"),
        );
        let left = crate::stopkeys::block(&mut h, "t-aaa", &keys, &none, "ticket-1");
        assert_eq!(left, [], "reason: left_temp_stops_the_stop");
        assert_eq!(fs::read_to_string(&f).unwrap(), "# kept\n");
        let cuts = h.exec.calls();
        assert_eq!(
            cuts.iter().filter(|c| c.ends_with(" ez2j-site3")).count(),
            2,
            "reason: not_cut_twice {cuts:?}"
        );
        let (disk, run) = h.owed_at();
        let at = crate::stopowed::Places {
            disk: &disk,
            run: &run,
        };
        let cause = crate::stopowed::Cause::SshKey(key.clone());
        let of = crate::stopowed::Of {
            tenant: "t-aaa",
            site: "site3",
            cause: &cause,
        };
        assert!(!crate::stopowed::seen(at, of).unwrap().due);
        assert!(h.key_at(Stage::Blocked, "t-aaa", &key));

        let mut h = host(&d, Fake::default());
        let left = crate::stopkeys::block(&mut h, "t-aaa", &keys, &none, "ticket-1");
        assert_eq!(
            (left, h.exec.calls()),
            (vec![], vec![]),
            "reason: cut_again"
        );

        // the lock held by another: not written past it; its file not to be had: taken out all the
        // same, and not said to be done
        fs::write(&f, &text).unwrap();
        let other =
            JumpLock::take(&d.join("stopped"), &stoplist::tests::short_wait).map_err(LockBad::word);
        assert_eq!(h.jump().err(), Some("jump_busy".to_owned()));
        assert_eq!(fs::read_to_string(&f).unwrap(), text);
        drop(other.unwrap());
        h.paths.stopped = d.join("none");
        let jump = h.jump().unwrap();
        assert!(jump.lock.is_some(), "reason: two_stops_at_once");
        assert_eq!(
            jump.word,
            Some("jump_lock"),
            "reason: stop_said_done_without_the_lock"
        );
        assert_eq!(h.take_out(&jump, "site3", &keys), Ok(vec![key.clone()]));
        assert_eq!(fs::read_to_string(&f).unwrap(), "# kept\n");
        // neither lock
        fs::write(&f, &text).unwrap();
        h.paths.stop_run = d.join("none/none");
        let jump = h.jump().unwrap();
        assert!(jump.lock.is_none() && jump.word.is_some());
        assert_eq!(h.take_out(&jump, "site3", &keys), Ok(vec![key.clone()]));
        assert_eq!(
            fs::read_to_string(&f).unwrap(),
            "# kept\n",
            "reason: stop_held_back_without_the_lock"
        );
    }

    /// Under the lock, whoever made the text: nobody's line whose sponsor, or whose sponsor's member,
    /// was stopped meanwhile; a computer that does not read may be one. The others' lines are written.
    #[test]
    fn a_line_is_not_written_once_its_sponsor_is_stopped() {
        const BODY: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIAEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEB";
        const C: &str = "c-00000000000000c1";
        let d = scratch("barred");
        put_site(&d, true);
        for s in ["computers", "site-tenants"] {
            fs::create_dir_all(d.join("etc").join(s)).unwrap();
        }
        fs::write(d.join("etc/site-tenants/cust"), "t-aaa\n").unwrap();
        let file = d.join("etc/computers").join(C);
        let computer = crate::cards::Computer {
            id: C.to_owned(),
            customer: "cust".to_owned(),
            member: "o1".to_owned(),
            role: "owner".to_owned(),
            owner: format!("sha256:{}", "a".repeat(64)),
            end: 1_900_000_000,
        };
        let roster = json!({"tenant_id": "t-aaa", "members": [
            {"identity_id": "u-00000000000000d1", "sponsor": C,
             "keys": [{"public_key": format!("ssh-ed25519 {BODY}")}]}]});
        fs::write(d.join("rosters/t-aaa.json"), roster.to_string()).unwrap();
        let text = format!("restrict ssh-ed25519 {BODY}\n");
        let jump = d.join("keys/ez2j-site3");
        let mut h = host(&d, Fake::default());
        for (word, row) in [
            (None, None),
            (None, Some("member t-aaa/o2")),
            (None, Some("computer c-00000000000000c2")),
            (Some("sponsor_stopped"), Some("computer c-00000000000000c1")),
            (Some("sponsor_stopped"), Some("member t-aaa/o1")),
            (Some("computer_unread"), None),
        ] {
            let _ = fs::remove_file(&jump);
            let unread = word == Some("computer_unread");
            let whole = computer.text();
            fs::write(&file, if unread { "half" } else { &whole }).unwrap();
            let rows = row.map_or(String::new(), |r| format!("7 {r} ref-1\n"));
            fs::write(d.join("stopped/list"), format!("ez2-stopped-v1\n{rows}")).unwrap();
            let got = locked(&d, |held| h.write_jump_keys(held, "site3", &text));
            match word {
                None => assert!(got.is_ok(), "reason: others_kept_out {row:?}"),
                Some(w) => assert_eq!(
                    got.unwrap_err(),
                    WriteBad::Refused(w),
                    "reason: sponsor_not_asked {row:?}"
                ),
            }
            assert_eq!(jump.exists(), word.is_none());
        }
        // and its marks and files as the stop reads them
        fs::write(&file, computer.text()).unwrap();
        fs::write(d.join("etc/computers/.new"), "x").unwrap();
        assert_eq!(h.computers(), Ok(vec![C.to_owned()]));
        assert_eq!(h.computer(C), Ok(Some(computer)));
        assert_eq!(h.computer("c-00000000000000c2"), Ok(None));
        let whom = [
            Whom::Computer(C.to_owned()),
            Whom::Member {
                tenant: "t-aaa".to_owned(),
                member: "o1".to_owned(),
            },
        ];
        for w in &whom {
            h.list_whom(w, "ref-1").unwrap();
            assert!(w.listed(&h.read_stopped().unwrap()));
            assert!(!h.whom_done(w));
            assert!(h.set_whom_done(w) && h.whom_done(w));
        }
    }

    #[test]
    fn a_jump_write_stopped_by_a_temp_file_logs_that_file_s_path() {
        let d = scratch("jumptemp");
        let mut h = host(&d, Fake::default());
        let temp = d.join(format!("keys/.ez2j-site3.{OP}.ez2new"));
        fs::write(&temp, "x").unwrap();
        assert_eq!(
            locked(&d, |held| h.write_jump_keys(held, "site3", "")).unwrap_err(),
            WriteBad::Refused("temp_exists")
        );
        assert_eq!(
            fs::read_to_string(d.join("log/ssh-key.log")).unwrap(),
            format!(
                "2026-12-10T01:00:00Z action=temp_exists site=site3 path={}\n",
                temp.display()
            )
        );
        fs::remove_file(&temp).unwrap();
        locked(&d, |held| h.write_jump_keys(held, "site3", "")).unwrap();
        assert_eq!(
            fs::read_to_string(d.join("log/ssh-key.log")).unwrap(),
            format!(
                "2026-12-10T01:00:00Z action=temp_exists site=site3 path={}\n",
                temp.display()
            )
        );
    }

    #[test]
    fn a_lock_taken_elsewhere_gives_its_held_only_to_its_own_live_holder() {
        let d = scratch("heldby");
        let p = LockPaths {
            lock: d.join("host.lock"),
            proc_root: d.join("proc"),
            boot_id: d.join("boot_id"),
        };
        locked(&d, |_| {
            let op = "20261210T010000Z-5a5b5c5f";
            assert!(crate::opstore::held_by(&p, op, 4323).is_ok());
            assert!(crate::opstore::held_by(&p, "20261210T010000Z-00000000", 4323).is_err());
            assert!(crate::opstore::held_by(&p, op, 4324).is_err());
            // the holder gone (its /proc entry): no Held
            let stat = d.join("proc/4323/stat");
            let keep = fs::read(&stat).unwrap();
            fs::remove_file(&stat).unwrap();
            assert!(crate::opstore::held_by(&p, op, 4323).is_err());
            fs::write(&stat, keep).unwrap();
        });
        assert!(crate::opstore::held_by(&p, "20261210T010000Z-5a5b5c5f", 4323).is_err());
    }
}
