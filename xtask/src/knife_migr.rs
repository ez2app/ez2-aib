//! `knife-anchors`' third line, `knife-migrations:`: a knife anchored in `migrations/NNNN_*.sql`
//! on a table that a later migration rebuilds (`DROP TABLE <table>`) only bites if its test stops
//! between the two: a test that runs through the later migration sees the later definition, and
//! the knife MISSES with rc 0 (#913 round 2: 0008 rebuilt seat_meta, M5 and SH1–SH5 anchored in
//! 0007 went quiet; #904 round 5 the same for 0006 / MG1; f163c DRAFT-devdoc-migration-knives 2).
//!
//! What is read, for each knife whose FILE is `migrations/<digits>_*.sql`:
//! - the table: the last `CREATE TABLE <name>` before the anchor in that file, a trailing
//!   `_<digits>` taken off (`seat_meta_0007` is `seat_meta`);
//! - the later migrations (sorted file order) that `DROP TABLE` that table;
//! - the test: `--expect-fail`'s last `::` part, `fn <name>(` in the files its `cargo test -p`
//!   command reaches; each `MIGRATIONS[..K]` in its body is a stop after the K-th migration, any
//!   other use of the list or none at all is a run through every migration.
//!
//! A WARN when no stop K is at or past the anchor's migration and before the first later rebuild.
//! Only a warning: the exit code is the anchor check's. A knife whose test cannot be found is
//! counted as not checked, not warned.

use std::path::Path;

/// `NNNN` of `migrations/NNNN_name.sql`.
fn number(file: &str) -> Option<u32> {
    let name = file.strip_prefix("migrations/")?;
    if name.contains('/') || !name.ends_with(".sql") {
        return None;
    }
    let d: String = name.chars().take_while(char::is_ascii_digit).collect();
    if d.is_empty() || !name[d.len()..].starts_with('_') {
        return None;
    }
    d.parse().ok()
}

fn ident(s: &str) -> String {
    s.trim_start_matches(['"', '`', '['])
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect()
}

/// The word after `kw` (case-insensitive, `kw` with single spaces), `IF [NOT] EXISTS` skipped.
fn names_after(text: &str, kw: &str) -> Vec<(usize, String)> {
    let up = text.to_ascii_uppercase();
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = up[from..].find(kw) {
        let at = from + i;
        from = at + kw.len();
        let before_ok = at == 0 || !up.as_bytes()[at - 1].is_ascii_alphanumeric();
        if !before_ok {
            continue;
        }
        let mut rest = text[from..].trim_start();
        for skip in ["IF NOT EXISTS", "IF EXISTS"] {
            if rest.len() >= skip.len() && rest[..skip.len()].eq_ignore_ascii_case(skip) {
                rest = rest[skip.len()..].trim_start();
            }
        }
        let n = ident(rest);
        if !n.is_empty() {
            out.push((at, n));
        }
    }
    out
}

/// `seat_meta_0007` ⇒ `seat_meta`.
fn base_table(name: &str) -> String {
    match name.rsplit_once('_') {
        Some((b, d)) if !b.is_empty() && !d.is_empty() && d.chars().all(|c| c.is_ascii_digit()) => {
            b.to_string()
        }
        _ => name.to_string(),
    }
}

/// The table the anchor at byte `pos` sits under.
pub fn table_at(sql: &str, pos: usize) -> Option<String> {
    names_after(sql, "CREATE TABLE ")
        .into_iter()
        .rfind(|(at, _)| *at <= pos)
        .map(|(_, n)| base_table(&n))
}

/// `sql` with each `--` comment (to the end of its line) turned into spaces of the same byte
/// length, so offsets stay.
fn uncommented(sql: &str) -> String {
    let mut out = String::with_capacity(sql.len());
    for line in sql.split_inclusive('\n') {
        match line.find("--") {
            Some(i) => {
                out.push_str(&line[..i]);
                let tail = &line[i..];
                let nl = tail.ends_with('\n');
                out.extend(std::iter::repeat_n(' ', tail.len() - usize::from(nl)));
                if nl {
                    out.push('\n');
                }
            }
            None => out.push_str(line),
        }
    }
    out
}

/// Is the anchor at byte `pos` inside a `CREATE TABLE` / `CREATE [UNIQUE] INDEX` statement? Only
/// a definition is replaced by a later rebuild; what a statement like `INSERT … SELECT … FROM`
/// did to the rows is carried through it (#913's 0007 `FROM seat_meta;` knife still bites after
/// 0008).
pub fn in_definition(sql: &str, pos: usize) -> bool {
    // `--` comments blanked byte for byte first: a `;` in a comment ends no statement
    let bare = uncommented(sql);
    let start = bare[..pos].rfind(';').map_or(0, |i| i + 1);
    let stmt: String = bare[start..]
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_uppercase();
    ["CREATE TABLE ", "CREATE INDEX ", "CREATE UNIQUE INDEX "]
        .iter()
        .any(|k| stmt.starts_with(k))
}

/// Does `sql` drop `table`?
pub fn drops(sql: &str, table: &str) -> bool {
    names_after(sql, "DROP TABLE ")
        .iter()
        .any(|(_, n)| n.eq_ignore_ascii_case(table))
}

/// What definition the anchor at byte `pos` sits in.
#[derive(Debug, PartialEq, Eq)]
pub enum Def {
    /// `CREATE TABLE <t>` (a `_<digits>` suffix taken off)
    Table(String),
    /// `CREATE [UNIQUE] INDEX <name> ON <table>`: the table from its own `ON`, not the last
    /// `CREATE TABLE` above it (f163c REVIEW-migrknife L1: a migration of several tables)
    Index { name: String, table: String },
}

/// The definition statement holding `pos`, or `None` when it is no `CREATE TABLE` / `INDEX`.
pub fn definition_at(sql: &str, pos: usize) -> Option<Def> {
    if !in_definition(sql, pos) {
        return None;
    }
    let bare = uncommented(sql);
    let start = bare[..pos].rfind(';').map_or(0, |i| i + 1);
    let end = bare[pos..].find(';').map_or(bare.len(), |i| pos + i);
    let stmt = &bare[start..end];
    let up = stmt.to_ascii_uppercase();
    if up.trim_start().starts_with("CREATE TABLE ") {
        return table_at(sql, pos).map(Def::Table);
    }
    let name = names_after(stmt, "INDEX ").into_iter().next()?.1;
    // the word ON alone (f163c N1 on b785fe40c8: an index named like `x_on` is no ON)
    let words: Vec<&str> = stmt.split_whitespace().collect();
    let at = words.iter().position(|w| w.eq_ignore_ascii_case("ON"))?;
    let on = ident(words.get(at + 1)?);
    Some(Def::Index {
        name,
        table: base_table(&on),
    })
}

/// Does `sql` take `d` away again: the table dropped, or for an index the index itself dropped
/// (f163c N1: a migration that only drops and makes the index again also moves its knives)?
pub fn rebuilds(sql: &str, d: &Def) -> bool {
    match d {
        Def::Table(t) => drops(sql, t),
        Def::Index { name, table } => {
            drops(sql, table)
                || names_after(sql, "DROP INDEX ")
                    .iter()
                    .any(|(_, n)| n.eq_ignore_ascii_case(name))
        }
    }
}

/// The body of `fn name(` in `text`, braces matched.
pub fn fn_body<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let pat = format!("fn {name}(");
    let mut from = 0;
    let start = loop {
        let i = from + text[from..].find(&pat)?;
        let ok = i == 0 || !text.as_bytes()[i - 1].is_ascii_alphanumeric();
        if ok {
            break i;
        }
        from = i + pat.len();
    };
    let open = start + text[start..].find('{')?;
    let mut depth = 0usize;
    for (j, c) in text[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&text[open..=open + j]);
                }
            }
            _ => {}
        }
    }
    None
}

/// Where a test stops in the migration list: each `MIGRATIONS[..K]`; `total` for any other use or
/// none.
pub fn stops(body: &str, total: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut whole = false;
    let mut from = 0;
    while let Some(i) = body[from..].find("MIGRATIONS") {
        let at = from + i + "MIGRATIONS".len();
        from = at;
        let rest = &body[at..];
        if let Some(r) = rest.strip_prefix("[..") {
            let d: String = r.chars().take_while(char::is_ascii_digit).collect();
            if !d.is_empty() && r[d.len()..].starts_with(']') {
                if let Ok(k) = d.parse() {
                    out.push(k);
                    continue;
                }
            }
        }
        whole = true;
    }
    if whole || out.is_empty() {
        out.push(total);
    }
    out
}

/// One knife's verdict.
#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    /// not anchored in a migration, or no later migration rebuilds its table
    NotConcerned,
    /// a stop sees the anchor's migration as it is
    Ok,
    /// `(table, the first later migration that rebuilds it, the test's stops)`
    Warn(String, String, Vec<usize>),
    /// its test was not found
    NotChecked,
}

/// `migs`: every `migrations/*.sql` (relative path, text), sorted.
/// `test_body` is asked only for a knife on a rebuilt table.
pub fn judge(
    file: &str,
    old: &str,
    migs: &[(String, String)],
    test_body: impl FnOnce() -> Option<String>,
) -> Verdict {
    let Some(n) = number(file) else {
        return Verdict::NotConcerned;
    };
    let Some(idx) = migs.iter().position(|(f, _)| f == file) else {
        return Verdict::NotConcerned;
    };
    let Some(pos) = migs[idx].1.find(old) else {
        return Verdict::NotConcerned;
    };
    let Some(def) = definition_at(&migs[idx].1, pos) else {
        return Verdict::NotConcerned;
    };
    let table = match &def {
        Def::Table(t) => t.clone(),
        Def::Index { name, table } => format!("{table} (index {name})"),
    };
    let later = migs
        .iter()
        .enumerate()
        .skip(idx + 1)
        .find(|(_, (f, t))| number(f).is_some_and(|m| m > n) && rebuilds(t, &def));
    let Some((lidx, (lfile, _))) = later else {
        return Verdict::NotConcerned;
    };
    let Some(body) = test_body() else {
        return Verdict::NotChecked;
    };
    // MIGRATIONS[..K] runs the first K files: the anchor's is in when K > idx, the rebuild is
    // not while K <= lidx
    let ks = stops(&body, migs.len());
    if ks.iter().any(|&k| k > idx && k <= lidx) {
        Verdict::Ok
    } else {
        Verdict::Warn(table, lfile.clone(), ks)
    }
}

/// The migrations in the order `MIGRATIONS` runs them, LF: `MIGRATIONS[..K]` is the first K of
/// this list. The order is read from `crates/aib-store/src/migrate.rs` (each
/// `include_str!("…/migrations/<file>")`), so a `.sql` in the folder that is not in the list (a
/// draft, a renamed leftover) moves no index (3e53b REVIEW-pv17b1-gaps N1). Without that file,
/// the numbered `migrations/NNNN_*.sql`, sorted.
pub fn read_migrations(root: &Path) -> Vec<(String, String)> {
    let read = |name: &str| {
        std::fs::read_to_string(root.join("migrations").join(name))
            .ok()
            .map(|t| (format!("migrations/{name}"), t.replace("\r\n", "\n")))
    };
    if let Ok(rs) = std::fs::read_to_string(root.join("crates/aib-store/src/migrate.rs")) {
        let listed = listed_migrations(&rs);
        if !listed.is_empty() {
            return listed.iter().filter_map(|n| read(n)).collect();
        }
    }
    let mut names: Vec<String> = std::fs::read_dir(root.join("migrations"))
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| e.file_name().to_str().map(str::to_owned))
                .filter(|n| number(&format!("migrations/{n}")).is_some())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names.iter().filter_map(|n| read(n)).collect()
}

/// The file names `include_str!("…/migrations/<file>")` names in `rs`, in order.
pub fn listed_migrations(rs: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = rs[from..].find("include_str!(\"") {
        let at = from + i + "include_str!(\"".len();
        from = at;
        let Some(end) = rs[at..].find('"') else { break };
        let path = &rs[at..at + end];
        if let Some((_, name)) = path.rsplit_once("migrations/") {
            if name.ends_with(".sql") && !name.contains('/') {
                out.push(name.to_owned());
            }
        }
    }
    out
}

/// The body of the test `cmd` runs as `expect`, from the files its target reaches.
pub fn find_test(root: &Path, cmd: &[String], expect: &str) -> Option<String> {
    let (pkg, target) = crate::knife_testname::target(cmd)?;
    let dir = crate::knife_testname::packages(root).remove(&pkg)?;
    let name = expect.rsplit("::").next().unwrap_or(expect);
    crate::knife_testname::files_of(&dir, &target)
        .into_iter()
        .filter_map(|f| std::fs::read_to_string(f).ok())
        .find_map(|t| fn_body(&t, name).map(str::to_owned))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn migs() -> Vec<(String, String)> {
        vec![
            (
                "migrations/0001_a.sql".into(),
                "CREATE TABLE t (\n    x TEXT CHECK (x IN ('a')),\n    y TEXT\n);\n".into(),
            ),
            (
                "migrations/0002_b.sql".into(),
                "CREATE TABLE t_0002 (\n    x TEXT CHECK (x IN ('a', 'b')),\n    y TEXT\n);\nINSERT INTO t_0002 SELECT * FROM t;\nDROP TABLE t;\nALTER TABLE t_0002 RENAME TO t;\n".into(),
            ),
            (
                "migrations/0003_c.sql".into(),
                "CREATE TABLE u (z TEXT);\n".into(),
            ),
        ]
    }

    #[test]
    fn a_test_through_the_rebuild_is_warned() {
        let m = migs();
        let body = "{ apply(&mut c, &MIGRATIONS).unwrap(); }";
        assert_eq!(
            judge("migrations/0001_a.sql", "CHECK (x IN ('a'))", &m, || Some(
                body.to_string()
            )),
            Verdict::Warn("t".into(), "migrations/0002_b.sql".into(), vec![3])
        );
        let all = "{ let db = Store::open(p).unwrap(); }";
        assert!(matches!(
            judge("migrations/0001_a.sql", "y TEXT", &m, || Some(
                all.to_string()
            )),
            Verdict::Warn(..)
        ));
        let past = "{ apply(&mut c, &MIGRATIONS[..2]).unwrap(); }";
        assert!(matches!(
            judge("migrations/0001_a.sql", "y TEXT", &m, || Some(
                past.to_string()
            )),
            Verdict::Warn(..)
        ));
    }

    #[test]
    fn a_test_that_stops_between_is_ok() {
        let m = migs();
        let body = "{ apply(&mut c, &MIGRATIONS[..1]).unwrap(); x(); apply(&mut c, &MIGRATIONS[..3]).unwrap(); }";
        assert_eq!(
            judge("migrations/0001_a.sql", "CHECK (x IN ('a'))", &m, || Some(
                body.to_string()
            )),
            Verdict::Ok
        );
    }

    #[test]
    fn the_last_rebuild_and_other_tables_are_not_concerned() {
        let m = migs();
        let all = "{ apply(&mut c, &MIGRATIONS).unwrap(); }";
        // 0002's own definition is the one in effect
        assert_eq!(
            judge(
                "migrations/0002_b.sql",
                "CHECK (x IN ('a', 'b'))",
                &m,
                || Some(all.to_string())
            ),
            Verdict::NotConcerned
        );
        assert_eq!(
            judge("migrations/0003_c.sql", "z TEXT", &m, || Some(
                all.to_string()
            )),
            Verdict::NotConcerned
        );
        assert_eq!(
            judge("crates/x/src/lib.rs", "z", &m, || Some(all.to_string())),
            Verdict::NotConcerned
        );
    }

    #[test]
    fn rows_carried_by_a_copy_are_not_a_definition() {
        let m = migs();
        let all = "{ apply(&mut c, &MIGRATIONS).unwrap(); }";
        assert_eq!(
            judge("migrations/0002_b.sql", "SELECT * FROM t;", &m, || Some(
                all.to_string()
            )),
            Verdict::NotConcerned
        );
        let sql = "-- head; a comment\nCREATE TABLE t (x);\nINSERT INTO t2\n    SELECT x\n    FROM t;\nCREATE INDEX i ON t (x);\n";
        assert!(in_definition(sql, sql.find("(x)").unwrap()));
        assert!(!in_definition(sql, sql.find("FROM t").unwrap()));
        assert!(in_definition(sql, sql.find("ON t").unwrap()));
    }

    #[test]
    fn an_index_is_judged_by_its_own_on_table_and_by_a_drop_of_itself() {
        // two tables in one migration: the index is on the first, the last CREATE TABLE is another
        let m = vec![
            (
                "migrations/0001_a.sql".into(),
                "CREATE TABLE t (x TEXT);\nCREATE TABLE u (y TEXT);\nCREATE INDEX t_x ON t (x);\n"
                    .to_string(),
            ),
            (
                "migrations/0002_b.sql".into(),
                "DROP TABLE u;\nCREATE TABLE u (y TEXT, z TEXT);\n".to_string(),
            ),
            (
                "migrations/0003_c.sql".into(),
                "DROP INDEX t_x;\nCREATE INDEX t_x ON t (x) WHERE x IS NOT NULL;\n".to_string(),
            ),
        ];
        let named_on = "CREATE TABLE t (x);\nCREATE TABLE u (y);\nCREATE INDEX u_on ON t (x);\n";
        assert_eq!(
            definition_at(named_on, named_on.find("ON t").unwrap()),
            Some(Def::Index {
                name: "u_on".into(),
                table: "t".into()
            })
        );
        let sql = &m[0].1;
        assert_eq!(
            definition_at(sql, sql.find("ON t").unwrap()),
            Some(Def::Index {
                name: "t_x".into(),
                table: "t".into()
            })
        );
        let all = "{ apply(&mut c, &MIGRATIONS).unwrap(); }";
        // 0002 rebuilds u, not t: not the index's rebuild; 0003 drops the index itself
        assert_eq!(
            judge(
                "migrations/0001_a.sql",
                "CREATE INDEX t_x ON t (x);",
                &m,
                || Some(all.to_string())
            ),
            Verdict::Warn(
                "t (index t_x)".into(),
                "migrations/0003_c.sql".into(),
                vec![3]
            )
        );
        let stop = "{ apply(&mut c, &MIGRATIONS[..2]).unwrap(); }";
        assert_eq!(
            judge(
                "migrations/0001_a.sql",
                "CREATE INDEX t_x ON t (x);",
                &m,
                || Some(stop.to_string())
            ),
            Verdict::Ok
        );
    }

    #[test]
    fn a_test_not_found_is_not_checked_not_warned() {
        assert_eq!(
            judge("migrations/0001_a.sql", "y TEXT", &migs(), || None),
            Verdict::NotChecked
        );
    }

    #[test]
    fn the_table_is_the_last_create_before_the_anchor_without_its_suffix() {
        let sql =
            "CREATE TABLE IF NOT EXISTS a (x);\nCREATE TABLE seat_meta_0007 (\n  mode TEXT\n);";
        assert_eq!(
            table_at(sql, sql.find("mode").unwrap()).as_deref(),
            Some("seat_meta")
        );
        assert_eq!(
            table_at(sql, sql.find("(x)").unwrap()).as_deref(),
            Some("a")
        );
        assert!(drops("drop table if exists \"seat_meta\";", "seat_meta"));
        assert!(!drops("DROP TABLE seat_meta_old;", "seat_meta"));
        assert!(!drops("DROP INDEX seat_meta_resume;", "seat_meta"));
    }

    #[test]
    fn a_fn_body_is_brace_matched_and_named_exactly() {
        let t = "fn ab_c() { 1 }\nfn c() { if x { y } }\n";
        assert_eq!(fn_body(t, "c"), Some("{ if x { y } }"));
        assert_eq!(fn_body(t, "ab_c"), Some("{ 1 }"));
        assert_eq!(fn_body(t, "b_c"), None);
    }

    #[test]
    fn stops_read_each_slice_and_any_other_use_as_all() {
        assert_eq!(stops("MIGRATIONS[..5] MIGRATIONS[..6]", 8), vec![5, 6]);
        assert_eq!(stops("MIGRATIONS[..5] apply(&MIGRATIONS)", 8), vec![5, 8]);
        assert_eq!(stops("nothing", 8), vec![8]);
        assert_eq!(stops("MIGRATIONS[..=5]", 8), vec![8]);
    }

    #[test]
    fn the_order_is_migrate_rs_list_not_the_folder() {
        let rs = r#"Migration { version: 1, sql: include_str!("../../../migrations/0001_a.sql") },
            Migration { version: 2, sql: include_str!("../../../migrations/0002_b.sql") },
            other: include_str!("../x/y.txt")"#;
        assert_eq!(listed_migrations(rs), vec!["0001_a.sql", "0002_b.sql"]);
        let d = std::env::temp_dir().join(format!("knife-migr-order-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("migrations")).unwrap();
        std::fs::create_dir_all(d.join("crates/aib-store/src")).unwrap();
        for f in ["0001_a.sql", "0001b_draft.sql", "0002_b.sql"] {
            std::fs::write(d.join("migrations").join(f), "CREATE TABLE t (x);\n").unwrap();
        }
        // a draft beside the listed files moves no index
        std::fs::write(d.join("crates/aib-store/src/migrate.rs"), rs).unwrap();
        let got: Vec<String> = read_migrations(&d).into_iter().map(|(f, _)| f).collect();
        assert_eq!(got, vec!["migrations/0001_a.sql", "migrations/0002_b.sql"]);
        // no migrate.rs: the numbered files, sorted (0001b_draft has no NNNN_ number)
        std::fs::remove_file(d.join("crates/aib-store/src/migrate.rs")).unwrap();
        let got: Vec<String> = read_migrations(&d).into_iter().map(|(f, _)| f).collect();
        assert_eq!(got, vec!["migrations/0001_a.sql", "migrations/0002_b.sql"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn number_reads_only_top_level_numbered_sql() {
        assert_eq!(number("migrations/0007_seat_host.sql"), Some(7));
        assert_eq!(number("migrations/x/0007_a.sql"), None);
        assert_eq!(number("migrations/README.md"), None);
        assert_eq!(number("migrations/seat.sql"), None);
    }
}
