// SPDX-License-Identifier: Apache-2.0
//! Base64 (the standard alphabet, with padding), as PHP's `base64_encode` writes it and
//! Python's `base64.b64decode(validate=True)` read it in COPY r7. Decoding is strict: only
//! the alphabet, whole groups of four, padding only at the end, and the bits a padded group
//! leaves over must be 0 (so one text has one reading).

use alloc::vec::Vec;

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn encode(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        let idx = |s: u32| ALPHABET[((n >> s) & 63) as usize];
        out.push(idx(18));
        out.push(idx(12));
        out.push(if chunk.len() > 1 { idx(6) } else { b'=' });
        out.push(if chunk.len() > 2 { idx(0) } else { b'=' });
    }
    out
}

fn value(c: u8) -> Option<u32> {
    let v = match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => return None,
    };
    Some(u32::from(v))
}

/// `None`: not base64 as PHP writes it.
pub fn decode(text: &[u8]) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(4) {
        return None;
    }
    let groups = text.len() / 4;
    let mut out = Vec::with_capacity(groups * 3);
    for (g, quad) in text.chunks(4).enumerate() {
        let last = g + 1 == groups;
        let pad = quad.iter().rev().take_while(|c| **c == b'=').count();
        if pad > 2 || (pad > 0 && !last) {
            return None;
        }
        let mut n = 0u32;
        for c in &quad[..4 - pad] {
            n = (n << 6) | value(*c)?;
        }
        n <<= 6 * pad as u32;
        let bytes = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
        // the bits a padded group leaves over must be 0
        if (pad == 1 && bytes[2] != 0) || (pad == 2 && (bytes[1] != 0 || bytes[2] != 0)) {
            return None;
        }
        out.extend_from_slice(&bytes[..3 - pad]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_as_php_writes_it() {
        for (raw, b) in [
            (&b""[..], &b""[..]),
            (b"f", b"Zg=="),
            (b"fo", b"Zm8="),
            (b"foo", b"Zm9v"),
            (b"\0\xff\xfe", b"AP/+"),
        ] {
            assert_eq!(encode(raw), b);
            assert_eq!(decode(b).as_deref(), Some(raw));
        }
    }

    #[test]
    fn base64_that_does_not_read_is_none() {
        for bad in [
            &b"Zg="[..],
            b"Zg=a",
            b"Z===",
            b"Zh==",
            b"Zm9=",
            b"Zm9v\n",
            b"Zg==Zg==",
            b"Zm-v",
        ] {
            assert_eq!(decode(bad), None, "{:?}", core::str::from_utf8(bad));
        }
    }
}
