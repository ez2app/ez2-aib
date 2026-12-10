//! The `site ssh-key` operations not finished (pv21 §5d; afb95 M2 on r1, M1 on r2).
//!
//! One file an operation, `<folder>/<tenant>/<operation>.json` next to the host lock, written and
//! synced before its first change and removed once it is done or cleanly put back. **A record
//! there means not finished**, however the host lock went away: the tenant's next `add` is
//! refused until it is closed. A record names one public key and how that key stood before; never
//! the whole roster, never a private key. A record that cannot be read (`unread:open_record`) is
//! looked at by the host's root: the log's last line of that operation names the key and the
//! site; `site ssh-key remove` takes the key away (a record never stops a remove), and once its
//! lines are gone from both files the record is moved out of the folder by hand (18992 N3).
//!
//! A site taken away by hand, with no record among the removed sites, is never taken as removed: a
//! remove that has to go there stays stuck. The host's root first makes sure the container is
//! really gone, then puts that site's whole record among the removed sites (not its code alone:
//! opening a site reads the same folder for the codes and numbers already used) with none left
//! among the live ones, and asks for the remove again at another site the key opens; with no such
//! site left, `site ssh-key settle` closes the record (18992 N1 on dc54fb3c8b).
//! Linux host only; nothing here is for Windows.

use crate::opstore::{sync_dir, Held};
use aib_cloud::op::valid_op_id;
use aib_cloud::site::valid_code;
use serde_json::{json, Value};
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::Write as _;
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};

/// The folder's name, beside the host lock.
const FOLDER: &str = "ssh-key-open";
/// The largest record read.
const RECORD_MAX: u64 = 256 * 1024;

/// How a key stands in the roster.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyState {
    pub expires: Option<String>,
    pub sites: Vec<String>,
    pub revoked: bool,
}

/// What an add was about to change: the site's two files and hop, and the key in the roster.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddNote {
    pub ticket: String,
    /// `new`, `renew` or `new_site`.
    pub kind: String,
    /// The key in the roster before; `None` when it was not there.
    pub before: Option<KeyState>,
    /// The key in the roster once the add is done.
    pub after: KeyState,
    /// The key's lines in the jump file before.
    pub jump: Vec<String>,
    /// The key's lines in the container's file before.
    pub ct: Vec<String>,
    /// Whether the hop was on before.
    pub hop: bool,
}

/// What the operation was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    Add(AddNote),
    /// The sites it takes the key from.
    Remove(Vec<String>),
}

/// One operation not finished.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Open {
    pub op: String,
    pub tenant: String,
    pub site: String,
    pub fp: String,
    /// The key's base64 word: how its lines are found.
    pub base64: String,
    /// The member it was done for (add) or asked by (remove).
    pub by: String,
    pub act: Act,
}

impl Open {
    /// Every site the operation may have written at.
    pub fn sites(&self) -> Vec<String> {
        match &self.act {
            Act::Add(_) => vec![self.site.clone()],
            Act::Remove(sites) => sites.clone(),
        }
    }

    fn json(&self) -> Value {
        let state =
            |k: &KeyState| json!({"expires": k.expires, "sites": k.sites, "revoked": k.revoked});
        let mut v = json!({
            "v": 1, "op": self.op, "tenant": self.tenant, "site": self.site,
            "fingerprint": self.fp, "key": self.base64, "by": self.by,
        });
        let more = match &self.act {
            Act::Add(a) => json!({
                "action": "add", "ticket": a.ticket, "kind": a.kind,
                "before": a.before.as_ref().map(state), "after": state(&a.after),
                "jump": a.jump, "ct": a.ct, "hop": a.hop,
            }),
            Act::Remove(sites) => json!({"action": "remove", "sites": sites}),
        };
        if let (Some(v), Value::Object(more)) = (v.as_object_mut(), more) {
            v.extend(more);
        }
        v
    }

    /// A record read back; `None` when it is not one, or names another operation or tenant than
    /// its place.
    fn read(text: &str, tenant: &str, op: &str) -> Option<Open> {
        let v: Value = serde_json::from_str(text).ok()?;
        let word = |k: &str| v.get(k)?.as_str().map(str::to_owned);
        if v.get("v")?.as_u64()? != 1 || word("op")? != op || word("tenant")? != tenant {
            return None;
        }
        let act = match v.get("action")?.as_str()? {
            "add" => Act::Add(AddNote {
                ticket: word("ticket")?,
                kind: word("kind")?,
                before: match v.get("before")? {
                    Value::Null => None,
                    b => Some(state_of(b)?),
                },
                after: state_of(v.get("after")?)?,
                jump: words_of(v.get("jump")?)?,
                ct: words_of(v.get("ct")?)?,
                hop: v.get("hop")?.as_bool()?,
            }),
            "remove" => Act::Remove(words_of(v.get("sites")?)?),
            _ => return None,
        };
        let open = Open {
            op: op.to_owned(),
            tenant: tenant.to_owned(),
            site: word("site")?,
            fp: word("fingerprint")?,
            base64: word("key")?,
            by: word("by")?,
            act,
        };
        let whole = open.sites().iter().all(|s| valid_code(s))
            && valid_code(&open.site)
            && !open.base64.is_empty()
            && !open.base64.contains(char::is_whitespace);
        whole.then_some(open)
    }
}

fn words_of(v: &Value) -> Option<Vec<String>> {
    v.as_array()?
        .iter()
        .map(|w| w.as_str().map(str::to_owned))
        .collect()
}

fn state_of(v: &Value) -> Option<KeyState> {
    Some(KeyState {
        expires: match v.get("expires")? {
            Value::Null => None,
            e => Some(e.as_str()?.to_owned()),
        },
        sites: words_of(v.get("sites")?)?,
        revoked: v.get("revoked")?.as_bool()?,
    })
}

/// A tenant's records: each read, or the name of one that is there and cannot be.
pub type Found = Vec<Result<Open, String>>;

/// The folder of records.
#[derive(Debug, Clone)]
pub struct Book {
    root: PathBuf,
}

impl Book {
    /// The folder beside the host lock at `lock`.
    pub fn beside(lock: &Path) -> Book {
        Book {
            root: lock.with_file_name(FOLDER),
        }
    }

    /// The tenant's operations not finished. A record that cannot be read is one all the same
    /// (it holds up its own tenant only); `Err` when the folder itself cannot be read, which
    /// holds up every tenant. No folder yet: none.
    pub fn of_tenant(&self, tenant: &str) -> Result<Found, ()> {
        if !valid_code(tenant) {
            return Err(());
        }
        if list(&self.root)?.is_none() {
            return Ok(Vec::new());
        }
        let Ok(names) = list(&self.root.join(tenant)) else {
            return Ok(vec![Err(tenant.to_owned())]);
        };
        Ok(names
            .unwrap_or_default()
            .into_iter()
            // a record cut before its rename: nothing had been changed yet
            .filter(|n| !is_temp(n))
            .map(|n| self.read_name(tenant, &n).ok_or(n))
            .collect())
    }

    fn read_name(&self, tenant: &str, name: &str) -> Option<Open> {
        use std::io::Read as _;
        let op = name.strip_suffix(".json").filter(|o| valid_op_id(o))?;
        let f = OpenOptions::new()
            .read(true)
            .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK)
            .open(self.root.join(tenant).join(name))
            .ok()?;
        if !f.metadata().is_ok_and(|m| m.is_file()) {
            return None;
        }
        let mut text = String::new();
        f.take(RECORD_MAX + 1).read_to_string(&mut text).ok()?;
        if text.len() as u64 > RECORD_MAX {
            return None;
        }
        Open::read(&text, tenant, op)
    }

    /// The operation `op`'s record, whoever the tenant is; `Err` when the folder, or that record,
    /// cannot be read.
    pub fn find(&self, op: &str) -> Result<Option<Open>, ()> {
        if !valid_op_id(op) {
            return Err(());
        }
        let name = format!("{op}.json");
        for tenant in list(&self.root)?.unwrap_or_default() {
            if !valid_code(&tenant) {
                continue;
            }
            match fs::symlink_metadata(self.root.join(&tenant).join(&name)) {
                Ok(_) => return self.read_name(&tenant, &name).map(Some).ok_or(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return Err(()),
            }
        }
        Ok(None)
    }

    /// Writes a record: a temporary file synced, renamed, both folders synced. Nothing of it is
    /// left when this fails.
    pub fn put(&self, _held: &Held, open: &Open) -> Result<(), String> {
        if !valid_code(&open.tenant) || !valid_op_id(&open.op) {
            return Err("record_name".to_owned());
        }
        let dir = self.root.join(&open.tenant);
        private_folder(&self.root)?;
        private_folder(&dir)?;
        // left by an operation cut before its rename (the host lock is held: none is writing)
        for n in list(&dir).ok().flatten().unwrap_or_default() {
            if is_temp(&n) {
                let _ = fs::remove_file(dir.join(n));
            }
        }
        let path = dir.join(format!("{}.json", open.op));
        let tmp = dir.join(format!(".{}.new", open.op));
        let text = format!("{}\n", open.json());
        let said = |e: std::io::Error| format!("{}: {e}", dir.display());
        let wrote = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)
            .and_then(|mut f| f.write_all(text.as_bytes()).and_then(|()| f.sync_all()))
            .and_then(|()| fs::rename(&tmp, &path))
            .map_err(said)
            .and_then(|()| sync_dir(&dir));
        if wrote.is_err() {
            let _ = fs::remove_file(&tmp);
            let _ = fs::remove_file(&path);
        }
        wrote
    }

    /// Removes a record, the folder synced: a removal that is not could come back after a crash.
    pub fn close(&self, _held: &Held, tenant: &str, op: &str) -> Result<(), String> {
        if !valid_code(tenant) || !valid_op_id(op) {
            return Err("record_name".to_owned());
        }
        let dir = self.root.join(tenant);
        fs::remove_file(dir.join(format!("{op}.json")))
            .map_err(|e| format!("{}: {e}", dir.display()))?;
        sync_dir(&dir)
    }
}

fn is_temp(name: &str) -> bool {
    name.starts_with('.') && name.ends_with(".new")
}

/// The names in a folder, sorted; `Ok(None)` when it is not there, `Err` when it is a link, not a
/// folder, or cannot be read.
fn list(dir: &Path) -> Result<Option<Vec<String>>, ()> {
    match fs::symlink_metadata(dir) {
        Ok(m) if m.is_dir() => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        _ => return Err(()),
    }
    let mut names = Vec::new();
    for e in fs::read_dir(dir).map_err(|_| ())? {
        names.push(
            e.map_err(|_| ())?
                .file_name()
                .to_string_lossy()
                .into_owned(),
        );
    }
    names.sort();
    Ok(Some(names))
}

/// Makes `dir` (0700, its parent synced) when it is not there; one that others can open, or that
/// is not a folder, is refused.
fn private_folder(dir: &Path) -> Result<(), String> {
    match DirBuilder::new().mode(0o700).create(dir) {
        Ok(()) => sync_dir(dir.parent().unwrap_or(Path::new("."))),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            match fs::symlink_metadata(dir) {
                Ok(m) if m.is_dir() && m.permissions().mode() & 0o077 == 0 => Ok(()),
                _ => Err(format!("{}: not a private folder", dir.display())),
            }
        }
        Err(e) => Err(format!("{}: {e}", dir.display())),
    }
}
