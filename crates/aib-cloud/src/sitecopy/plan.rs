// SPDX-License-Identifier: Apache-2.0
//! The plan of a copy (DESIGN r2 §2, §3): what `--plan` prints and `--apply` makes again
//! under the host's lock, to go on only when the two are the same, word for word.
//!
//! A plan holds no value of a site (§4): only counts, sha256s, the names of what stays
//! (LEFT, already shown as [`super::names`] shows them), the places passed over (EXEMPT),
//! how many keys were found, and the limits. The main site's sha256s are one per table and
//! one for the files' archive (afb95 r2 N1): never one per row or per value, so the plan
//! says nothing about a row a reader could test a guess against.
//!
//! Its JSON is made one way only ([`Plan::to_json`]: the members sorted, no spaces), and
//! read back strictly ([`parse`]): a member that is not known, a sha256 that is not 64
//! small hex letters, a name outside its letters is an error.

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use serde_json::{json, Map, Value};

pub const FORMAT: &str = "ez2-stage-copy-plan-1";

/// The most bytes of the main site's rows read into memory: more stops, never cut.
pub const MAX_ROWS_BYTES: u64 = 256 * 1024 * 1024;
/// The most bytes of the main site's files' archive read into memory: more stops.
pub const MAX_TAR_BYTES: u64 = 1024 * 1024 * 1024;

/// A sha256 as 64 small hex letters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sha(String);

impl Sha {
    pub fn new(hex: &str) -> Result<Sha, &'static str> {
        if hex.len() == 64
            && hex
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        {
            Ok(Sha(String::from(hex)))
        } else {
            Err("plan_does_not_read")
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A table (its rows) or the files (how many): a count and one sha256 over all of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub n: u64,
    pub sha256: Sha,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// The test site's code.
    pub test: String,
    /// Which two sites (afb95 / aeb5c 1b L1 L2, DESIGN r1 §2): the main site's code, each
    /// site's CT, WordPress and database program versions; a reviewer reads off the plan
    /// what is copied over what.
    pub main_code: String,
    pub main_ct: u64,
    pub test_ct: u64,
    pub main_wp: String,
    pub test_wp: String,
    pub main_db: String,
    pub test_db: String,
    /// The test site's trial export (`--no-data`): its bytes; and its `SELECT 1`: what it read.
    pub try_dump_bytes: u64,
    pub try_query: u64,
    /// aib-cloud-host's version.
    pub program: String,
    pub list_sha256: Sha,
    /// The main site's tables that go: rows, and one sha256 of each table as read.
    pub main: BTreeMap<String, Part>,
    /// The main site's files that go: how many, their bytes, the archive's sha256.
    pub files: Part,
    pub files_bytes: u64,
    /// The test site as its sum gives it (a check that it is the one planned on, not a
    /// defence: §3).
    pub test_sum: BTreeMap<String, Part>,
    pub left: BTreeMap<String, u64>,
    pub exempt: Vec<String>,
    pub keys: u64,
    pub constants: u64,
    pub max_rows_bytes: u64,
    pub max_tar_bytes: u64,
}

const KEYS: [&str; 24] = [
    "format",
    "test",
    "main_code",
    "main_ct",
    "test_ct",
    "main_wp",
    "test_wp",
    "main_db",
    "test_db",
    "try_dump_bytes",
    "try_query",
    "program",
    "list_sha256",
    "main",
    "files",
    "files_bytes",
    "test_sum",
    "left",
    "exempt",
    "keys",
    "constants",
    "max_rows_bytes",
    "max_tar_bytes",
    "sha256s",
];

fn code_ok(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

fn program_ok(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".+-".contains(&c))
}

/// A WordPress or database program version (`6.7.1`, `10.11.6-MariaDB-0+deb12u1`).
fn version_ok(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".+-_~".contains(&c))
}

/// A Proxmox CT number.
fn ct_ok(n: u64) -> bool {
    (100..=999_999_999).contains(&n)
}

fn table_ok(s: &str) -> bool {
    (1..=64).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

/// A LEFT name or an EXEMPT place: what `names` and the fixed words of `pick` / `keys`
/// can make, no more.
fn shown_ok(s: &str) -> bool {
    (1..=240).contains(&s.len())
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b" _.:/,()<>#*-".contains(&c))
}

fn part(p: &Part) -> Value {
    json!({"n": p.n, "sha256": p.sha256.as_str()})
}

fn parts(m: &BTreeMap<String, Part>) -> Value {
    Value::Object(m.iter().map(|(k, p)| (k.clone(), part(p))).collect())
}

impl Plan {
    /// How many sha256s the plan holds: one per table of each site, the archive's, the
    /// list's. Written into the plan, and checked when it is read.
    pub fn sha256s(&self) -> u64 {
        (self.main.len() + self.test_sum.len() + 2) as u64
    }

    /// The plan's one JSON (members sorted, no spaces).
    pub fn to_json(&self) -> String {
        let v = json!({
            "format": FORMAT,
            "test": self.test,
            "main_code": self.main_code,
            "main_ct": self.main_ct,
            "test_ct": self.test_ct,
            "main_wp": self.main_wp,
            "test_wp": self.test_wp,
            "main_db": self.main_db,
            "test_db": self.test_db,
            "try_dump_bytes": self.try_dump_bytes,
            "try_query": self.try_query,
            "program": self.program,
            "list_sha256": self.list_sha256.as_str(),
            "main": parts(&self.main),
            "files": part(&self.files),
            "files_bytes": self.files_bytes,
            "test_sum": parts(&self.test_sum),
            "left": self.left,
            "exempt": self.exempt,
            "keys": self.keys,
            "constants": self.constants,
            "max_rows_bytes": self.max_rows_bytes,
            "max_tar_bytes": self.max_tar_bytes,
            "sha256s": self.sha256s(),
        });
        v.to_string()
    }
}

fn u(o: &Map<String, Value>, k: &str) -> Result<u64, &'static str> {
    o.get(k).and_then(Value::as_u64).ok_or("plan_does_not_read")
}

fn s<'v>(
    o: &'v Map<String, Value>,
    k: &str,
    ok: fn(&str) -> bool,
) -> Result<&'v str, &'static str> {
    o.get(k)
        .and_then(Value::as_str)
        .filter(|x| ok(x))
        .ok_or("plan_does_not_read")
}

fn read_part(v: &Value) -> Result<Part, &'static str> {
    let o = v.as_object().ok_or("plan_does_not_read")?;
    if o.len() != 2 {
        return Err("plan_does_not_read");
    }
    Ok(Part {
        n: u(o, "n")?,
        sha256: Sha::new(
            o.get("sha256")
                .and_then(Value::as_str)
                .ok_or("plan_does_not_read")?,
        )?,
    })
}

fn read_parts(v: Option<&Value>) -> Result<BTreeMap<String, Part>, &'static str> {
    let o = v.and_then(Value::as_object).ok_or("plan_does_not_read")?;
    let mut out = BTreeMap::new();
    for (k, p) in o {
        if !table_ok(k) {
            return Err("plan_does_not_read");
        }
        out.insert(k.clone(), read_part(p)?);
    }
    Ok(out)
}

/// A plan, read back strictly.
pub fn parse(text: &str) -> Result<Plan, &'static str> {
    let v: Value = serde_json::from_str(text).map_err(|_| "plan_does_not_read")?;
    let o = v.as_object().ok_or("plan_does_not_read")?;
    if o.len() != KEYS.len() || o.keys().any(|k| !KEYS.contains(&k.as_str())) {
        return Err("plan_does_not_read");
    }
    if o.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err("plan_does_not_read");
    }
    let mut left = BTreeMap::new();
    for (k, n) in o
        .get("left")
        .and_then(Value::as_object)
        .ok_or("plan_does_not_read")?
    {
        if !shown_ok(k) {
            return Err("plan_does_not_read");
        }
        left.insert(k.clone(), n.as_u64().ok_or("plan_does_not_read")?);
    }
    let mut exempt = Vec::new();
    for x in o
        .get("exempt")
        .and_then(Value::as_array)
        .ok_or("plan_does_not_read")?
    {
        exempt.push(String::from(
            x.as_str()
                .filter(|x| shown_ok(x))
                .ok_or("plan_does_not_read")?,
        ));
    }
    let plan = Plan {
        test: String::from(s(o, "test", code_ok)?),
        main_code: String::from(s(o, "main_code", code_ok)?),
        main_ct: Some(u(o, "main_ct")?)
            .filter(|n| ct_ok(*n))
            .ok_or("plan_does_not_read")?,
        test_ct: Some(u(o, "test_ct")?)
            .filter(|n| ct_ok(*n))
            .ok_or("plan_does_not_read")?,
        main_wp: String::from(s(o, "main_wp", version_ok)?),
        test_wp: String::from(s(o, "test_wp", version_ok)?),
        main_db: String::from(s(o, "main_db", version_ok)?),
        test_db: String::from(s(o, "test_db", version_ok)?),
        // the trial export wrote something, and SELECT 1 read 1: a plan says the test site
        // answered, never only that it was asked (afb95 / aeb5c 1c L1)
        try_dump_bytes: Some(u(o, "try_dump_bytes")?)
            .filter(|n| *n > 0)
            .ok_or("plan_does_not_read")?,
        try_query: Some(u(o, "try_query")?)
            .filter(|n| *n == 1)
            .ok_or("plan_does_not_read")?,
        program: String::from(s(o, "program", program_ok)?),
        list_sha256: Sha::new(
            o.get("list_sha256")
                .and_then(Value::as_str)
                .ok_or("plan_does_not_read")?,
        )?,
        main: read_parts(o.get("main"))?,
        files: read_part(o.get("files").ok_or("plan_does_not_read")?)?,
        files_bytes: u(o, "files_bytes")?,
        test_sum: read_parts(o.get("test_sum"))?,
        left,
        exempt,
        keys: u(o, "keys")?,
        constants: u(o, "constants")?,
        max_rows_bytes: u(o, "max_rows_bytes")?,
        max_tar_bytes: u(o, "max_tar_bytes")?,
    };
    if u(o, "sha256s")? != plan.sha256s() || plan.to_json() != text {
        return Err("plan_does_not_read");
    }
    Ok(plan)
}

/// `--apply`: the plan made again under the lock against the one the sheet holds. Equal
/// word for word, or why not (every one of these is exit 30: make the READ sheet again).
pub fn same(planned: &Plan, now: &Plan) -> Result<(), &'static str> {
    if planned.to_json() == now.to_json() {
        return Ok(());
    }
    if planned.test != now.test
        || planned.main_code != now.main_code
        || planned.main_ct != now.main_ct
        || planned.test_ct != now.test_ct
        || (&planned.main_wp, &planned.test_wp) != (&now.main_wp, &now.test_wp)
        || (&planned.main_db, &planned.test_db) != (&now.main_db, &now.test_db)
        || planned.program != now.program
        || planned.list_sha256 != now.list_sha256
        || planned.max_rows_bytes != now.max_rows_bytes
        || planned.max_tar_bytes != now.max_tar_bytes
    {
        return Err("plan_not_this_one");
    }
    if now.keys > planned.keys || now.constants > planned.constants {
        return Err("key_added_after_plan");
    }
    if planned.test_sum != now.test_sum
        || (planned.try_dump_bytes, planned.try_query) != (now.try_dump_bytes, now.try_query)
    {
        return Err("test_changed_after_plan");
    }
    let counts = |p: &Plan| -> (Vec<(String, u64)>, u64, u64) {
        (
            p.main.iter().map(|(k, x)| (k.clone(), x.n)).collect(),
            p.files.n,
            p.files_bytes,
        )
    };
    if counts(planned) == counts(now)
        && planned.left == now.left
        && planned.exempt == now.exempt
        && planned.keys == now.keys
        && planned.constants == now.constants
    {
        return Err("main_changed_same_counts");
    }
    Err("main_changed_after_plan")
}

#[cfg(test)]
mod tests;
