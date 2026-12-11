// SPDX-License-Identifier: Apache-2.0
//! The main site's files as one archive (COPY r7 `copyfiles.py` `check_tar`): it holds
//! exactly the files [`super::pick`] picked, plain ones, each once, as long as they were.
//!
//! The host makes it with GNU tar, `--format=gnu --no-recursion --hard-dereference --null
//! --verbatim-files-from -T -`, the names sorted (aeb5c r2 L1: the same files give the same
//! bytes, so the same sha256). Only that format is read: a GNU header (`ustar  \0`), a long
//! name (`L`) before the header it names, plain files (`0`), and the end of two empty
//! blocks or more, nothing after them but empty ones. Anything else — a link, a hard link,
//! a folder, a device, a sparse file, a pax header, a size in base-256, a checksum that
//! does not add up, an archive cut short — stops.
//!
//! The host also writes `--owner=0 --group=0 --numeric-owner --mode=0644`, so each file is
//! read only as mode 0644, owner 0, group 0 (afb95 1b N1, aeb5c 1b L3): another mode
//! (setuid, setgid, sticky, a run bit) or owner stops. Slice 3 unpacks with
//! `--no-same-owner --no-same-permissions` all the same.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

const BLOCK: usize = 512;
const GNU_MAGIC: &[u8; 8] = b"ustar  \0";
/// The one mode a file is read as.
const MODE: u64 = 0o644;

fn octal(field: &[u8]) -> Option<u64> {
    let mut n: u64 = 0;
    let mut digits = 0;
    let mut ended = false;
    for &c in field {
        match c {
            b'0'..=b'7' if !ended => {
                n = n.checked_mul(8)?.checked_add(u64::from(c - b'0'))?;
                digits += 1;
            }
            b' ' if digits == 0 && !ended => {}
            0 | b' ' if digits > 0 => ended = true,
            0 if ended => {}
            _ => return None,
        }
    }
    (digits > 0).then_some(n)
}

fn checksum_holds(h: &[u8]) -> bool {
    let want = match octal(&h[148..156]) {
        Some(n) => n,
        None => return false,
    };
    let sum: u64 = h
        .iter()
        .enumerate()
        .map(|(i, &c)| {
            if (148..156).contains(&i) {
                32
            } else {
                u64::from(c)
            }
        })
        .sum();
    sum == want
}

fn cstr(field: &[u8]) -> &[u8] {
    match field.iter().position(|&c| c == 0) {
        Some(at) => &field[..at],
        None => field,
    }
}

fn blocks(size: u64) -> Option<usize> {
    let s = usize::try_from(size).ok()?;
    s.checked_add(BLOCK - 1).map(|x| x / BLOCK * BLOCK)
}

/// `check_tar`: the archive holds exactly `go` (path → size); its files' bytes, all told.
pub fn check(data: &[u8], go: &BTreeMap<Vec<u8>, u64>) -> Result<u64, &'static str> {
    if !data.len().is_multiple_of(BLOCK) {
        return Err("tar_does_not_read");
    }
    let mut got: BTreeMap<&[u8], u64> = BTreeMap::new();
    let mut long: Option<&[u8]> = None;
    let mut at = 0;
    loop {
        let h = data.get(at..at + BLOCK).ok_or("tar_does_not_read")?;
        if h.iter().all(|&c| c == 0) {
            // the end: two empty blocks or more, then nothing but empty ones
            if long.is_some() || data.len() - at < 2 * BLOCK || data[at..].iter().any(|&c| c != 0) {
                return Err("tar_does_not_read");
            }
            break;
        }
        if &h[257..265] != GNU_MAGIC || !checksum_holds(h) {
            return Err("tar_does_not_read");
        }
        let size = octal(&h[124..136]).ok_or("tar_does_not_read")?;
        let body = at + BLOCK;
        let next = body
            .checked_add(blocks(size).ok_or("tar_does_not_read")?)
            .filter(|&n| n <= data.len())
            .ok_or("tar_does_not_read")?;
        let content = &data[body..body + size as usize];
        match h[156] {
            b'L' => {
                if long.is_some() || cstr(&h[..100]) != b"././@LongLink" {
                    return Err("tar_does_not_read");
                }
                match content.split_last() {
                    Some((0, name)) if !name.is_empty() && !name.contains(&0) => long = Some(name),
                    _ => return Err("tar_does_not_read"),
                }
            }
            b'0' | 0 => {
                let name = long.take().unwrap_or_else(|| cstr(&h[..100]));
                let Some(&want) = go.get(name) else {
                    return Err("tar_has_what_was_not_picked");
                };
                if got.contains_key(name) {
                    return Err("tar_has_what_was_not_picked");
                }
                if size != want {
                    return Err("file_changed_while_read");
                }
                let owner = (octal(&h[108..116]), octal(&h[116..124]));
                if octal(&h[100..108]) != Some(MODE) || owner != (Some(0), Some(0)) {
                    return Err("tar_mode_or_owner_not_ours");
                }
                got.insert(name, size);
            }
            _ => return Err("tar_has_what_was_not_picked"),
        }
        at = next;
    }
    if got.len() != go.len() {
        return Err("tar_not_whole");
    }
    Ok(got.values().sum())
}

#[cfg(test)]
pub(crate) mod tests;
