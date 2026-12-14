// SPDX-License-Identifier: Apache-2.0
//! A value read from a site: a row's field, a file's bytes, a known key. It may be a
//! person's or a key, so it is never shown (aeb5c r1 M1, afb95 r1 L2): `Debug` says its
//! length only, and there is no `Display`. What a value is for — to be hashed, searched for
//! or written into the test site — goes through [`Secret::expose`], by name, so a review
//! can find every place that touches the bytes.

use alloc::vec::Vec;
use core::fmt;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Secret(Vec<u8>);

impl Secret {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The bytes themselves: only to be hashed, searched for or written into the test
    /// site; never into a text that is shown.
    pub fn expose(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Secret({} bytes)", self.0.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::ToString;

    #[test]
    fn a_secret_shows_its_length_only() {
        let s = Secret::new(b"sk-live-UNIQUE-7f3a9".to_vec());
        let shown = format!("{s:?} {:?}", alloc::vec![s.clone()]);
        assert!(!shown.contains("UNIQUE"), "{shown}");
        assert_eq!(format!("{s:?}"), "Secret(20 bytes)".to_string());
        assert_eq!(s.expose(), b"sk-live-UNIQUE-7f3a9");
    }
}
