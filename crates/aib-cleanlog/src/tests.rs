use super::*;

fn line(kind: &str, result: &str) -> Line {
    let done = matches!(result, "trashed" | "removed");
    Line {
        event: "1795849000-0a1b".into(),
        at: 1_795_849_000,
        host: "this".into(),
        scope: "B".into(),
        kind: kind.into(),
        path: "/Users/someone/Library/Caches/tool/1.0.115".into(),
        by: "page:disk-clean".into(),
        why: "old_version".into(),
        result: result.into(),
        reason: if done { String::new() } else { "in_use".into() },
        bytes: match result {
            "trashed" => Bytes {
                trashed: 4096,
                ..Bytes::default()
            },
            "removed" => Bytes {
                freed: 4096,
                ..Bytes::default()
            },
            _ => Bytes {
                estimated: 4096,
                ..Bytes::default()
            },
        },
        trash_item: if result == "trashed" || (result == "removed" && kind.starts_with("empty")) {
            "1795849000-c_1-0".into()
        } else {
            String::new()
        },
        restore: if result == "trashed" {
            "trash".into()
        } else {
            String::new()
        },
        ..Line::default()
    }
}

/// CL: a line written is the same line read back, in this month's file.
#[test]
fn a_line_written_reads_back_the_same() {
    let t = tempfile::tempdir().expect("tmp");
    let l = line("manual", "trashed");
    let f = append(t.path(), &l).expect("append");
    assert_eq!(f, log_dir(t.path()).join("2026-11.jsonl"));
    let r = read(t.path(), 0);
    assert_eq!(r.unreadable, 0);
    assert_eq!(r.lines, vec![l]);
}

/// CL8: a code off the lists is not written, and a line carrying one is unreadable.
#[test]
fn a_code_off_the_lists_is_refused_and_unreadable() {
    let t = tempfile::tempdir().expect("tmp");
    let mut l = line("manual", "skipped");
    l.reason = "because_i_said".into();
    assert_eq!(append(t.path(), &l), Err("bad_reason"));
    let mut v = to_json(&line("manual", "skipped"));
    v["reason"] = json!("because_i_said");
    assert_eq!(from_json(&v), None, "reason: reason_off_list_read");
    for (k, bad) in [("kind", "wipe"), ("result", "done"), ("scope", "C")] {
        let mut v = to_json(&line("manual", "skipped"));
        v[k] = json!(bad);
        assert_eq!(from_json(&v), None, "reason: {k}_off_list_read");
    }
    // a done item has no reason; a not-done one must have one
    let mut l = line("manual", "trashed");
    l.reason = "in_use".into();
    assert_eq!(check(&l), Some("bad_reason"));
    let mut l = line("patrol", "listed");
    l.reason = String::new();
    assert_eq!(check(&l), Some("bad_reason"));
}

/// L3: moved to the trash carries no freed bytes, deleted no trashed bytes.
#[test]
fn the_three_sizes_stay_apart() {
    let mut l = line("manual", "trashed");
    l.bytes.freed = 1;
    assert_eq!(check(&l), Some("bad_bytes"));
    let mut l = line("empty", "removed");
    l.bytes.trashed = 1;
    assert_eq!(check(&l), Some("bad_bytes"));
    let mut l = line("patrol", "listed");
    l.reason = "merge_not_confirmed".into();
    l.bytes.freed = 1;
    assert_eq!(check(&l), Some("bad_bytes"));
}

/// L4 / CL6: a line that does not read is counted and skipped; the others still read.
#[test]
fn a_bad_line_is_counted_not_taken_as_nothing() {
    let t = tempfile::tempdir().expect("tmp");
    let l = line("manual", "trashed");
    let f = append(t.path(), &l).expect("append");
    let mut text = std::fs::read_to_string(&f).expect("read");
    text.push_str("{not json\n");
    text.push_str("{\"v\":2}\n");
    text.push_str(&to_json(&line("empty", "removed")).to_string());
    text.push('\n');
    std::fs::write(&f, text).expect("write");
    let r = read(t.path(), 0);
    assert_eq!(r.unreadable, 2);
    assert_eq!(r.lines.len(), 2);
}

/// Only lines at `since` or later are read.
#[test]
fn since_cuts_older_lines() {
    let t = tempfile::tempdir().expect("tmp");
    let mut old = line("manual", "trashed");
    old.at = 1_790_000_000; // 2026-09
    old.event = "1790000000-0001".into();
    append(t.path(), &old).expect("old");
    let new = line("manual", "trashed");
    append(t.path(), &new).expect("new");
    assert_eq!(read(t.path(), new.at).lines, vec![new.clone()]);
    assert_eq!(read(t.path(), new.at + 1).lines, vec![]);
    let both = read(t.path(), 0).lines;
    assert_eq!(both, vec![new, old], "reason: newest_first");
}

/// L4: a full file goes on in the month's next one; a month of full files writes nothing more.
#[test]
fn a_full_file_goes_on_in_the_next_and_then_stops() {
    let t = tempfile::tempdir().expect("tmp");
    let l = line("manual", "trashed");
    let dir = log_dir(t.path());
    std::fs::create_dir_all(&dir).expect("dir");
    let big = std::fs::File::create(dir.join("2026-11.jsonl")).expect("f");
    big.set_len(FILE_MAX).expect("len");
    assert_eq!(append(t.path(), &l), Ok(dir.join("2026-11-2.jsonl")));
    for p in 2..=PARTS_MAX {
        // write, not append: Windows refuses set_len on a handle opened for appending
        let f = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join(format!("2026-11-{p}.jsonl")))
            .expect("f");
        f.set_len(FILE_MAX).expect("len");
    }
    assert_eq!(append(t.path(), &l), Err("log_full"));
}

/// A link in place of the log folder, above it, or of a log file: nothing written or read there.
#[cfg(unix)]
#[test]
fn a_link_on_the_way_writes_and_reads_nothing() {
    let t = tempfile::tempdir().expect("tmp");
    let home = t.path().join("home");
    let elsewhere = t.path().join("elsewhere");
    std::fs::create_dir_all(home.join("state")).expect("dir");
    std::fs::create_dir_all(&elsewhere).expect("dir");
    std::os::unix::fs::symlink(&elsewhere, home.join("state/disk-clean")).expect("link");
    assert_eq!(append(&home, &line("manual", "trashed")), Err("link"));
    assert_eq!(std::fs::read_dir(&elsewhere).expect("rd").count(), 0);
    std::fs::create_dir_all(elsewhere.join("log")).expect("dir");
    std::fs::write(
        elsewhere.join("log/2026-11.jsonl"),
        format!("{}\n", to_json(&line("manual", "trashed"))),
    )
    .expect("w");
    assert!(read(&home, 0).lines.is_empty(), "reason: read_through_link");
    // a log file that is a link
    let h2 = t.path().join("h2");
    std::fs::create_dir_all(log_dir(&h2)).expect("dir");
    std::os::unix::fs::symlink(
        elsewhere.join("log/2026-11.jsonl"),
        log_dir(&h2).join("2026-11.jsonl"),
    )
    .expect("link");
    assert_eq!(append(&h2, &line("manual", "trashed")), Err("link"));
    assert!(read(&h2, 0).lines.is_empty());
}

/// Windows: a path is kept as given, `\\?\` and all.
#[test]
fn a_windows_path_is_kept_as_given() {
    let t = tempfile::tempdir().expect("tmp");
    let mut l = line("manual", "trashed");
    l.path = r"\\?\C:\Users\someone\AppData\Local\Temp\x".into();
    append(t.path(), &l).expect("append");
    assert_eq!(read(t.path(), 0).lines[0].path, l.path);
}

/// The month file names: UTC months, the second part `-2`; other names are no log file.
#[test]
fn month_names() {
    assert_eq!(year_month(0), (1970, 1));
    assert_eq!(year_month(1_795_849_000), (2026, 11));
    assert_eq!(year_month(1_798_761_599), (2026, 12)); // 2026-12-31 23:59:59
    assert_eq!(year_month(1_798_761_600), (2027, 1));
    assert_eq!(year_month(951_782_400), (2000, 2)); // 2000-02-29
    assert_eq!(file_name(1_795_849_000, 1), "2026-11.jsonl");
    assert_eq!(file_name(1_795_849_000, 3), "2026-11-3.jsonl");
    assert_eq!(month_of_name("2026-11.jsonl"), Some((2026, 11)));
    assert_eq!(month_of_name("2026-11-9.jsonl"), Some((2026, 11)));
    for bad in [
        "2026-13.jsonl",
        "2026-11-1.jsonl",
        "2026-11-10.jsonl",
        "x.jsonl",
        "2026-11.json",
        // f163c L1: nine bytes cut inside a character
        "2026-1\u{e9}x.jsonl",
        "\u{e9}026-11-2.jsonl",
    ] {
        assert_eq!(month_of_name(bad), None, "{bad}");
    }
}

/// CL5 / CL10: in the trash is not freed; an emptied item is counted once, by the line that moved
/// it in; an emptying of an item moved in before these lines is freed; listed apart.
#[test]
fn totals_count_each_byte_once() {
    let moved = line("manual", "trashed");
    let mut emptied = line("empty", "removed");
    emptied.event = "1795850000-0002".into();
    // still in the trash
    let t = totals(std::slice::from_ref(&moved), |_| true);
    assert_eq!(
        (t.in_trash, t.freed),
        (4096, 0),
        "reason: trash_counted_freed"
    );
    // emptied since: freed once, not twice
    let t = totals(&[moved.clone(), emptied.clone()], |_| false);
    assert_eq!(
        (t.in_trash, t.freed, t.events),
        (0, 4096, 2),
        "reason: counted_twice"
    );
    // gone with no emptying here: neither
    let t = totals(std::slice::from_ref(&moved), |_| false);
    assert_eq!((t.in_trash, t.freed, t.left_trash), (0, 0, 4096));
    // an emptying of an item moved in before the range
    let t = totals(std::slice::from_ref(&emptied), |_| false);
    assert_eq!(t.freed, 4096);
    // listed is not cleaned
    let mut listed = line("patrol", "listed");
    listed.reason = "merge_not_confirmed".into();
    let t = totals(&[listed], |_| false);
    assert_eq!((t.listed, t.freed, t.in_trash), (4096, 0, 0));
}

/// Two writers at once: every line reads back whole.
#[test]
fn lines_from_two_writers_do_not_mix() {
    let t = tempfile::tempdir().expect("tmp");
    let home = t.path().to_path_buf();
    let hs: Vec<_> = (0..4)
        .map(|w| {
            let home = home.clone();
            std::thread::spawn(move || {
                for i in 0..200u32 {
                    let mut l = line("manual", "trashed");
                    l.event = format!("1795849000-{:04x}", w * 1000 + i);
                    l.path = format!("/p/{w}/{i}/{}", "x".repeat(300));
                    append(&home, &l).expect("append");
                }
            })
        })
        .collect();
    for h in hs {
        h.join().expect("join");
    }
    let r = read(&home, 0);
    assert_eq!((r.lines.len(), r.unreadable), (800, 0));
}

/// The level comes from the table by `why`, never from the line: a line that says level 1 for
/// an unknown kind still reads as 3 ("look first").
#[test]
fn the_level_is_the_tables_not_the_lines() {
    assert_eq!(level_of("old_version"), 1);
    assert_eq!(level_of("build_cache"), 2);
    assert_eq!(level_of("red_48h"), 3);
    assert_eq!(level_of("backup"), 4);
    // DECISION-cleanup-catalog r1: an old bundle may be evidence, an unmerged tree is the owner's
    assert_eq!(level_of("old_bundle"), 3);
    assert_eq!(level_of("unmerged_tree"), 4);
    assert_eq!(level_of("never_heard_of"), 3);
    let mut v = to_json(&line("manual", "trashed"));
    assert_eq!(v["level"], json!(1));
    v["why"] = json!("never_heard_of");
    v["level"] = json!(1);
    let l = from_json(&v).expect("line");
    assert_eq!(l.level(), 3, "reason: level_from_line");
    for (w, lv) in LEVELS {
        assert!((1..=4).contains(lv), "{w}");
        assert!(
            LEVELS.iter().filter(|(x, _)| x == w).count() == 1,
            "reason: twice {w}"
        );
    }
}
