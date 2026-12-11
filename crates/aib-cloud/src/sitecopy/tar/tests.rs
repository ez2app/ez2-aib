// SPDX-License-Identifier: Apache-2.0
//! COPY r7 tests2.py's archive checks, on archives made as GNU tar makes them: [`gnu`]
//! writes the same bytes as GNU tar 1.35 does ([`REAL`], checked below).

use super::*;
use alloc::vec;

const LONG: &str = "plugins/good/dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd/ffffffffffffffffffffffffffffffffffffffffffffffffff.php";

/// The two files of the real archive: a name longer than 100 and a short one.
fn two() -> Vec<(Vec<u8>, Vec<u8>)> {
    vec![
        (LONG.as_bytes().to_vec(), b"long one\n".to_vec()),
        (b"plugins/good/a.php".to_vec(), b"hi\n".to_vec()),
    ]
}

fn field(h: &mut [u8], at: usize, len: usize, v: u64) {
    let s = alloc::format!("{v:0w$o}", w = len - 1);
    h[at..at + len - 1].copy_from_slice(s.as_bytes());
}

fn header(name: &[u8], size: u64, kind: u8, mtime: u64) -> Vec<u8> {
    let mut h = vec![0u8; BLOCK];
    h[..name.len().min(100)].copy_from_slice(&name[..name.len().min(100)]);
    h[100..107].copy_from_slice(b"0000644");
    h[108..115].copy_from_slice(b"0000000");
    h[116..123].copy_from_slice(b"0000000");
    field(&mut h, 124, 12, size);
    field(&mut h, 136, 12, mtime);
    h[156] = kind;
    h[257..265].copy_from_slice(GNU_MAGIC);
    let sum: u64 = h.iter().map(|&c| u64::from(c)).sum::<u64>() + 8 * 32;
    let c = alloc::format!("{sum:06o}");
    h[148..154].copy_from_slice(c.as_bytes());
    h[154] = 0;
    h[155] = b' ';
    h
}

fn pad(v: &mut Vec<u8>) {
    while !v.len().is_multiple_of(BLOCK) {
        v.push(0);
    }
}

/// An archive of these files, with this kind for each, as GNU tar writes one.
pub(crate) fn gnu_kinds(files: &[(Vec<u8>, Vec<u8>)], kind: u8) -> Vec<u8> {
    let mut out = Vec::new();
    for (name, body) in files {
        if name.len() > 100 {
            out.extend(header(b"././@LongLink", name.len() as u64 + 1, b'L', 0));
            out.extend_from_slice(name);
            out.push(0);
            pad(&mut out);
        }
        out.extend(header(name, body.len() as u64, kind, 1_700_000_000));
        out.extend_from_slice(body);
        pad(&mut out);
    }
    out.extend(vec![0u8; 2 * BLOCK]);
    while out.len() % 10240 != 0 {
        out.push(0);
    }
    out
}

pub(crate) fn gnu(files: &[(Vec<u8>, Vec<u8>)]) -> Vec<u8> {
    gnu_kinds(files, b'0')
}

pub(crate) fn sizes(files: &[(Vec<u8>, Vec<u8>)]) -> BTreeMap<Vec<u8>, u64> {
    files
        .iter()
        .map(|(n, b)| (n.clone(), b.len() as u64))
        .collect()
}

/// GNU tar 1.35 (`--format=gnu --no-recursion --hard-dereference --null --verbatim-files-from
/// --owner=0 --group=0 --numeric-owner --mtime=@1700000000 --mode=0644`) of the two files of
/// [`two`], 10240 bytes: each block that is not empty, as (where, its bytes up to the last non-zero one).
const REAL: [(usize, &str); 6] = [
    (0, "2e2f2e2f404c6f6e674c696e6b00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000030303030363434003030303030303000303030303030300030303030303030303230310030303030303030303030300030303737363400204c0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000075737461722020"),
    (512, "706c7567696e732f676f6f642f6464646464646464646464646464646464646464646464646464646464646464646464646464646464646464646464646464646464646464646464642f66666666666666666666666666666666666666666666666666666666666666666666666666666666666666666666666666662e706870"),
    (1024, "706c7567696e732f676f6f642f6464646464646464646464646464646464646464646464646464646464646464646464646464646464646464646464646464646464646464646464642f66666666666666666666666666666666666666666666666666663030303036343400303030303030300030303030303030003030303030303030303131003134353234373730343030003033313334350020300000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000075737461722020"),
    (1536, "6c6f6e67206f6e650a"),
    (2048, "706c7567696e732f676f6f642f612e706870000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000003030303036343400303030303030300030303030303030003030303030303030303033003134353234373730343030003031313330320020300000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000075737461722020"),
    (2560, "68690a"),
];
const REAL_LEN: usize = 10240;

fn real() -> Vec<u8> {
    let mut out = vec![0u8; REAL_LEN];
    for (at, hex) in REAL {
        let b = hex.as_bytes();
        for i in 0..b.len() / 2 {
            out[at + i] =
                u8::from_str_radix(core::str::from_utf8(&b[2 * i..2 * i + 2]).unwrap(), 16)
                    .unwrap();
        }
    }
    out
}

#[test]
fn the_archives_here_are_gnu_tars_own() {
    assert_eq!(gnu(&two()), real());
}

#[test]
fn gnu_tars_archive_of_what_was_picked_is_whole() {
    assert_eq!(check(&real(), &sizes(&two())), Ok(12));
}

#[test]
fn an_archive_cut_short_does_not_read() {
    let t = real();
    for cut in [
        t.len() / 3,
        3 * BLOCK,
        4 * BLOCK + 512,
        5 * BLOCK,
        6 * BLOCK,
        7 * BLOCK,
        7 * BLOCK + 1,
        0,
    ] {
        assert_eq!(
            check(&t[..cut], &sizes(&two())),
            Err("tar_does_not_read"),
            "{cut}"
        );
    }
}

#[test]
fn a_file_more_than_was_picked_or_one_less() {
    let mut fewer = sizes(&two());
    fewer.remove(&b"plugins/good/a.php"[..]);
    assert_eq!(check(&real(), &fewer), Err("tar_has_what_was_not_picked"));
    let one = gnu(&two()[..1]);
    assert_eq!(check(&one, &sizes(&two())), Err("tar_not_whole"));
    let twice = gnu(&[two()[1].clone(), two()[1].clone()]);
    let mut a = BTreeMap::new();
    a.insert(b"plugins/good/a.php".to_vec(), 3);
    assert_eq!(check(&twice, &a), Err("tar_has_what_was_not_picked"));
}

#[test]
fn a_file_that_changed_meanwhile() {
    let mut f = two();
    f[1].1 = b"longer than before, by far".to_vec();
    assert_eq!(
        check(&gnu(&f), &sizes(&two())),
        Err("file_changed_while_read")
    );
}

#[test]
fn a_link_a_hard_link_a_device_a_folder_or_a_pax_header_is_not_picked() {
    let one = &two()[1..];
    for kind in *b"1234567SxgKD" {
        assert_eq!(
            check(&gnu_kinds(one, kind), &sizes(one)),
            Err("tar_has_what_was_not_picked"),
            "{}",
            kind as char
        );
    }
}

#[test]
fn a_way_out_is_not_picked() {
    let f = vec![(b"../x".to_vec(), b"x".to_vec())];
    assert_eq!(
        check(&gnu(&f), &sizes(&two())),
        Err("tar_has_what_was_not_picked")
    );
}

#[test]
fn a_header_that_does_not_add_up_or_another_format_does_not_read() {
    let mut t = real();
    t[2048 + 10] ^= 1;
    assert_eq!(check(&t, &sizes(&two())), Err("tar_does_not_read"));
    let mut t = real();
    t[2048 + 262] = 0; // "ustar\0": POSIX, not GNU
    assert_eq!(check(&t, &sizes(&two())), Err("tar_does_not_read"));
    let mut t = real();
    t[2048 + 124] = 0x80; // a size in base-256
    assert_eq!(check(&t, &sizes(&two())), Err("tar_does_not_read"));
    let mut t = real();
    t[REAL_LEN - 1] = 1; // something after the end
    assert_eq!(check(&t, &sizes(&two())), Err("tar_does_not_read"));
    // a long name with no header after it
    let mut t = real()[..1024].to_vec();
    t.extend(vec![0u8; 2 * BLOCK]);
    assert_eq!(check(&t, &sizes(&two())), Err("tar_does_not_read"));
}

#[test]
fn the_sizes_are_read_as_gnu_writes_them() {
    assert_eq!(octal(b"00000000201\0"), Some(129));
    assert_eq!(octal(b"007764\0 "), Some(0o7764));
    assert_eq!(octal(b"   12 \0\0"), Some(0o12));
    for bad in [
        &b"\0\0\0\0"[..],
        b"0008\0",
        b"12 3\0",
        b"\x80\0\0\0\0\0\0\0\0\0\0\x05",
        b"",
    ] {
        assert_eq!(octal(bad), None, "{bad:?}");
    }
}

/// `t` with the header at `at` given `field` (an octal field's 7 digits), its checksum made again.
fn with_field(
    mut t: Vec<u8>,
    at: usize,
    field: core::ops::Range<usize>,
    digits: &[u8; 7],
) -> Vec<u8> {
    let h = &mut t[at..at + BLOCK];
    h[field.start..field.start + 7].copy_from_slice(digits);
    h[148..156].copy_from_slice(b"        ");
    let sum: u64 = h.iter().map(|&c| u64::from(c)).sum();
    let c = alloc::format!("{sum:06o}");
    h[148..154].copy_from_slice(c.as_bytes());
    h[154] = 0;
    h[155] = b' ';
    t
}

#[test]
fn a_file_of_another_mode_or_owner_stops() {
    // afb95 1b N1, aeb5c 1b L3: only 0644, owner 0, group 0, as the host writes it
    for (field, digits) in [
        (100..108, b"0004644"), // setuid
        (100..108, b"0002644"), // setgid
        (100..108, b"0001644"), // sticky
        (100..108, b"0000755"), // a run bit
        (100..108, b"0000600"),
        (108..116, b"0000041"), // owner 33
        (116..124, b"0000041"), // group 33
    ] {
        let t = with_field(real(), 2048, field.clone(), digits);
        assert_eq!(
            check(&t, &sizes(&two())),
            Err("tar_mode_or_owner_not_ours"),
            "{field:?} {}",
            core::str::from_utf8(digits).unwrap()
        );
    }
    // the same fields made again as they were read
    let t = with_field(real(), 2048, 100..108, b"0000644");
    assert_eq!(check(&t, &sizes(&two())), Ok(12));
}
