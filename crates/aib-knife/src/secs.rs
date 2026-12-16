//! Seconds a script took, written back into `crates/aib-knife/knife-secs.tsv` (PV22 甲段 A8,
//! ASSIGN-pv22-timesave 9ad07 12-15: 「knife-secs.tsv 要拿實測的秒數回灌」).
//!
//! The table is `<seconds>\t<path>` a line (`#` lines and blank lines left as they are), what
//! `aib-xtask knife-shards plan` reads to give the CI cells even turns. `aib-knife run
//! --secs-tsv <file>` puts the seconds of each script that ran green this time into it:
//!
//! - only a script that is ALL-BIT with nothing taken from the resume ledger (`reused=0`) says how
//!   long a normal run takes; a red, a stop or a bite from the ledger says nothing about it (the
//!   same rule as `knife-shards secs`: green runs only);
//! - a script already in the table keeps its line and its place, only its number changes; a
//!   script not in it gets a line, among the others in path byte order; every other line stays
//!   byte for byte;
//! - a table that cannot be read is not written (never a guess).
//!
//! The table is no evidence of anything: a wrong number only makes the cells less even.

/// One script's seconds as the table holds them: whole seconds, at least 1.
pub fn whole_secs(secs: f64) -> u64 {
    if secs.is_finite() && secs > 1.0 {
        secs.ceil() as u64
    } else {
        1
    }
}

/// `table` with `measured` (path, seconds) put in, and one line per change
/// (`SECS <path> <old>-><new>`, `SECS <path> new <n>`). `Err` when a line of the table is not
/// `<seconds>\t<path>`, a comment or blank, or a path is in it twice.
pub fn refresh(table: &str, measured: &[(String, u64)]) -> Result<(String, Vec<String>), String> {
    let mut lines: Vec<String> = table.lines().map(str::to_owned).collect();
    let mut at: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for (i, l) in lines.iter().enumerate() {
        let t = l.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let Some((n, p)) = l.split_once('\t') else {
            return Err(format!("line {}: not <seconds>\\t<path>: {l}", i + 1));
        };
        if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) || p.is_empty() {
            return Err(format!("line {}: not <seconds>\\t<path>: {l}", i + 1));
        }
        if at.insert(p.to_owned(), i).is_some() {
            return Err(format!("line {}: {p} is in the table twice", i + 1));
        }
    }
    let mut said = Vec::new();
    for (path, secs) in measured {
        if path.is_empty() || path.contains('\t') || path.contains('\n') {
            return Err(format!("not a path for the table: {path:?}"));
        }
        let line = format!("{secs}\t{path}");
        match at.get(path) {
            Some(&i) => {
                if lines[i] != line {
                    let old = lines[i].split_once('\t').map_or("", |(n, _)| n).to_owned();
                    said.push(format!("SECS {path} {old}->{secs}"));
                    lines[i] = line;
                }
            }
            None => {
                // among the data lines, before the first one whose path sorts after it
                let pos = at
                    .range::<str, _>((
                        std::ops::Bound::Excluded(path.as_str()),
                        std::ops::Bound::Unbounded,
                    ))
                    .map(|(_, &i)| i)
                    .min()
                    .unwrap_or(lines.len());
                lines.insert(pos, line);
                for v in at.values_mut() {
                    if *v >= pos {
                        *v += 1;
                    }
                }
                at.insert(path.clone(), pos);
                said.push(format!("SECS {path} new {secs}"));
            }
        }
    }
    let mut out = lines.join("\n");
    if !out.is_empty() && (table.ends_with('\n') || table.is_empty()) {
        out.push('\n');
    }
    Ok((out, said))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(v: &[(&str, u64)]) -> Vec<(String, u64)> {
        v.iter().map(|(p, s)| ((*p).to_owned(), *s)).collect()
    }

    #[test]
    fn a_measured_script_changes_only_its_number_and_a_new_one_goes_in_path_order() {
        let t = "# head\n10\ta.sh\n20\tc.sh\n\n30\te.sh\n";
        // the same number: nothing changes, nothing said
        let (o, s) = refresh(t, &m(&[("c.sh", 20)])).unwrap();
        assert_eq!((o.as_str(), s.len()), (t, 0), "same_number");
        // another number: only that line
        let (o, s) = refresh(t, &m(&[("c.sh", 25)])).unwrap();
        assert_eq!(o, "# head\n10\ta.sh\n25\tc.sh\n\n30\te.sh\n", "changed");
        assert_eq!(s, vec!["SECS c.sh 20->25".to_owned()], "changed_said");
        // a new script: before the first path that sorts after it
        let (o, s) = refresh(t, &m(&[("d.sh", 7)])).unwrap();
        assert_eq!(
            o, "# head\n10\ta.sh\n20\tc.sh\n\n7\td.sh\n30\te.sh\n",
            "new_between"
        );
        assert_eq!(s, vec!["SECS d.sh new 7".to_owned()], "new_said");
        let (o, _) = refresh(t, &m(&[("f.sh", 1)])).unwrap();
        assert!(o.ends_with("30\te.sh\n1\tf.sh\n"), "new_last {o:?}");
        let (o, _) = refresh(t, &m(&[("0.sh", 1)])).unwrap();
        assert_eq!(
            o, "# head\n1\t0.sh\n10\ta.sh\n20\tc.sh\n\n30\te.sh\n",
            "new_first"
        );
        // two new ones, and one that is there
        let (o, s) = refresh(t, &m(&[("b.sh", 2), ("a.sh", 11), ("bb.sh", 3)])).unwrap();
        assert_eq!(
            o, "# head\n11\ta.sh\n2\tb.sh\n3\tbb.sh\n20\tc.sh\n\n30\te.sh\n",
            "several"
        );
        assert_eq!(s.len(), 3, "several_said");
    }

    #[test]
    fn a_table_that_cannot_be_read_is_not_written() {
        assert!(
            refresh("10 a.sh\n", &m(&[("a.sh", 1)])).is_err(),
            "space_not_tab"
        );
        assert!(
            refresh("x\ta.sh\n", &m(&[("a.sh", 1)])).is_err(),
            "not_a_number"
        );
        assert!(refresh("1\ta.sh\n2\ta.sh\n", &m(&[])).is_err(), "twice");
        assert!(refresh("\ta.sh\n", &m(&[])).is_err(), "no_number");
        assert!(refresh("1\t\n", &m(&[])).is_err(), "no_path");
        assert!(
            refresh("1\ta.sh\n", &m(&[("b\tc", 1)])).is_err(),
            "tab_in_path"
        );
        assert!(
            refresh("# only\n", &m(&[("a.sh", 1)])).is_ok(),
            "comment_only_ok"
        );
        assert_eq!(
            refresh("", &m(&[("a.sh", 4)])).unwrap().0,
            "4\ta.sh\n",
            "empty_table"
        );
    }

    #[test]
    fn seconds_are_whole_and_at_least_one() {
        assert_eq!(whole_secs(0.0), 1, "zero");
        assert_eq!(whole_secs(0.4), 1, "under_one");
        assert_eq!(whole_secs(1.0), 1, "one");
        assert_eq!(whole_secs(1.2), 2, "up");
        assert_eq!(whole_secs(59.0), 59, "whole");
        assert_eq!(whole_secs(f64::NAN), 1, "nan");
    }
}
