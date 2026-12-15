// SPDX-License-Identifier: Apache-2.0
//! The main site's rows that would go, as the host's PHP wrote them (COPY r7 `read.php`, slice 2
//! of DESIGN-ez2pm-site-copy-rust r2 §8), read strictly. One JSON line a row, every value in
//! base64; PHP opens nothing it does not have to and judges nothing:
//!
//! ```text
//! {"t": "<table>", "r": {"<column>": "<b64>" | null, …}}        a row that goes
//! {"t": "postmeta"|"termmeta", "r": {…}, "v": node}             and its value as it goes, as PHP
//!                                                               opened it ([`super::tree`]; a
//!                                                               value PHP did not open: {"s": …})
//! {"t": "shape", "r": {"name": "<b64>", "sql": "<b64>"}}        a table's own CREATE
//! {"end": {"<table>": n, …}, "left": ["<b64 kind name>", …]}    last: how many of each it wrote,
//!                                                               and the places that stay
//! ```
//!
//! What comes out holds no value that is shown: each table's lines as they came (for the host to
//! hash, and later to write: the same bytes, DESIGN r2 §3), the attachments' rows for
//! [`super::attach`], and what stays under names that may be shown ([`super::names::row_name`]).
//! A line of another shape, a table not on the list, a count that does not add up, anything after
//! the last line: the copy stops. The host's PHP is the site's own program reading the site's
//! own database: its words are taken for nothing (afb95 s2 C5).

use super::b64;
use super::list::List;
use super::names;
use super::secret::Secret;
use super::tree::{self, Node};
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use serde_json::{Map, Value};

/// The tables a row may come from whatever the list says (`read.php`'s `$base`).
pub const BASE: [&str; 7] = [
    "posts",
    "postmeta",
    "terms",
    "termmeta",
    "term_taxonomy",
    "term_relationships",
    "options",
];
/// The tables whose rows carry their value as PHP opened it (`"v"`).
const WITH_VALUE: [&str; 2] = ["postmeta", "termmeta"];
/// The lines of a table's CREATE.
pub const SHAPE: &str = "shape";

/// One postmeta / termmeta row as [`super::attach::Meta`] wants it.
pub struct MetaRow {
    pub table: &'static str,
    pub key: Secret,
    pub value: Node,
}

impl core::fmt::Debug for MetaRow {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "MetaRow({}, key {} bytes)", self.table, self.key.len())
    }
}

/// What the rows say.
pub struct Rows<'a> {
    /// each table's lines, in the order PHP wrote them (its `ORDER BY`), without their `\n`
    pub lines: BTreeMap<String, Vec<&'a [u8]>>,
    pub meta: Vec<MetaRow>,
    /// what stays: a shown name → how many places came to it
    pub left: BTreeMap<String, u64>,
}

impl core::fmt::Debug for Rows<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let n: usize = self.lines.values().map(Vec::len).sum();
        write!(
            f,
            "Rows({} tables, {} lines, {} meta, {} left)",
            self.lines.len(),
            n,
            self.meta.len(),
            self.left.len()
        )
    }
}

impl Rows<'_> {
    /// What would go, as places to look for a known key in (COPY r7 `row_places`): every value
    /// of a column, opened from its base64, under `<table>.<column>`, joined by `\n`, sorted by
    /// name. The lines were read whole by [`read`]; one that no longer reads stops.
    pub fn places(&self) -> Result<Vec<(String, Secret)>, &'static str> {
        let mut out: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        for (t, lines) in &self.lines {
            for line in lines {
                let v: Value = serde_json::from_slice(line).map_err(|_| BAD)?;
                let r = v.get("r").and_then(Value::as_object).ok_or(BAD)?;
                for (k, x) in r {
                    if x.is_null() {
                        continue;
                    }
                    let place = out.entry(alloc::format!("{t}.{k}")).or_default();
                    if !place.is_empty() {
                        place.push(b'\n');
                    }
                    place.extend_from_slice(b64_text(x)?.expose());
                }
            }
        }
        Ok(out.into_iter().map(|(k, v)| (k, Secret::new(v))).collect())
    }
}

const BAD: &str = "rows_do_not_read";

fn b64_text(v: &Value) -> Result<Secret, &'static str> {
    let s = v.as_str().ok_or(BAD)?;
    b64::decode(s.as_bytes()).map(Secret::new).ok_or(BAD)
}

/// The tables a row may name: [`BASE`], the list's own, and [`SHAPE`].
fn known(list: &List, t: &str) -> bool {
    BASE.contains(&t) || t == SHAPE || list.tables.contains_key(t)
}

fn columns(r: &Map<String, Value>) -> Result<(), &'static str> {
    if r.is_empty() {
        return Err(BAD);
    }
    for (k, v) in r {
        let name_ok = !k.is_empty()
            && k.len() <= 64
            && k.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_');
        if !name_ok {
            return Err(BAD);
        }
        if !v.is_null() {
            b64_text(v)?;
        }
    }
    Ok(())
}

fn row<'a>(
    list: &List,
    o: &Map<String, Value>,
    line: &'a [u8],
    out: &mut Rows<'a>,
) -> Result<(), &'static str> {
    let t = o.get("t").and_then(Value::as_str).ok_or(BAD)?;
    if !known(list, t) {
        return Err("rows_table_not_on_the_list");
    }
    let r = o.get("r").and_then(Value::as_object).ok_or(BAD)?;
    columns(r)?;
    let with_value = WITH_VALUE.iter().find(|w| **w == t);
    match (with_value, o.get("v"), o.len()) {
        (Some(&table), Some(v), 3) => {
            let key = r.get("meta_key").map(b64_text).ok_or(BAD)??;
            out.meta.push(MetaRow {
                table,
                key,
                value: tree::from_json(v)?,
            });
        }
        (None, None, 2) => {
            if t == SHAPE && (r.len() != 2 || !r.contains_key("name") || !r.contains_key("sql")) {
                return Err(BAD);
            }
        }
        _ => return Err(BAD),
    }
    out.lines.entry(String::from(t)).or_default().push(line);
    Ok(())
}

fn end(o: &Map<String, Value>, out: &mut Rows<'_>) -> Result<(), &'static str> {
    if o.len() != 2 {
        return Err(BAD);
    }
    let said = o.get("end").and_then(Value::as_object).ok_or(BAD)?;
    if said.len() != out.lines.len() {
        return Err("rows_not_read_whole");
    }
    for (t, n) in said {
        let seen = out.lines.get(t).map(Vec::len);
        if n.as_u64() != seen.map(|s| s as u64) {
            return Err("rows_not_read_whole");
        }
    }
    for l in o.get("left").and_then(Value::as_array).ok_or(BAD)? {
        let name = names::row_name(b64_text(l)?.expose());
        *out.left.entry(name).or_default() += 1;
    }
    Ok(())
}

/// The rows, from PHP's whole output.
pub fn read<'a>(out: &'a [u8], list: &List) -> Result<Rows<'a>, &'static str> {
    let mut rows = Rows {
        lines: BTreeMap::new(),
        meta: Vec::new(),
        left: BTreeMap::new(),
    };
    let body = out.strip_suffix(b"\n").ok_or("rows_not_read_whole")?;
    let mut ended = false;
    for line in body.split(|&c| c == b'\n') {
        if ended {
            return Err(BAD);
        }
        let v: Value = serde_json::from_slice(line).map_err(|_| BAD)?;
        let o = v.as_object().ok_or(BAD)?;
        if o.contains_key("end") {
            end(o, &mut rows)?;
            ended = true;
        } else {
            row(list, o, line, &mut rows)?;
        }
    }
    if !ended {
        return Err("rows_not_read_whole");
    }
    Ok(rows)
}

#[cfg(test)]
mod tests;
