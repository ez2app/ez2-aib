// SPDX-License-Identifier: Apache-2.0
//! The pictures of the pages that go (afb95 L1 r5; COPY r7 `copyfiles.py` `att_files`). Of
//! the year / month folders of `uploads` only these files may go: each attachment's own
//! file (`_wp_attached_file`) and, from its sizes (`_wp_attachment_metadata`), its `file`
//! and every size's `file` in the same folder.
//!
//! The sizes come as PHP opened them ([`super::tree`]): nothing here reads PHP's serialize
//! format. A value PHP could not open (a text where the sizes should be) stops the copy
//! (`attachment_sizes_do_not_read`), as `unphp` raising did in r7; a value that opened to
//! something that is not an array, or an array without a text `file`, is passed over, as
//! r7 passed it over.

use super::tree::{Key, Node};
use alloc::collections::BTreeSet;
use alloc::vec::Vec;

/// The meta key of an attachment's own file.
pub const ATTACHED_FILE: &[u8] = b"_wp_attached_file";
/// The meta key of an attachment's sizes.
pub const ATTACHMENT_METADATA: &[u8] = b"_wp_attachment_metadata";

/// One row that goes: its kind of table (read.php's `t`: `postmeta`, `termmeta`, …), its
/// meta key, and its value as PHP opened it. Only `postmeta` rows bring files.
pub struct Meta<'a> {
    pub table: &'a str,
    pub key: &'a [u8],
    pub value: &'a Node,
}

/// The paths (under `wp-content`) of the files of the attachments that go.
#[derive(Default, PartialEq, Eq)]
pub struct Attached(BTreeSet<Vec<u8>>);

impl Attached {
    pub fn contains(&self, path: &[u8]) -> bool {
        self.0.contains(path)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl core::fmt::Debug for Attached {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Attached({} files)", self.0.len())
    }
}

fn field<'n>(items: &'n [(Key, Node)], name: &[u8]) -> Option<&'n Node> {
    items.iter().find_map(|(k, v)| match k {
        Key::Name(n) if n.expose() == name => Some(v),
        _ => None,
    })
}

fn text(node: Option<&Node>) -> Option<&[u8]> {
    match node {
        Some(Node::Text(s)) => Some(s.expose()),
        _ => None,
    }
}

fn uploads(rest: &[&[u8]]) -> Vec<u8> {
    let mut p = b"uploads/".to_vec();
    for r in rest {
        p.extend_from_slice(r);
    }
    p
}

/// `att_files`: the files of these rows' attachments.
pub fn att_files(rows: &[Meta<'_>]) -> Result<Attached, &'static str> {
    let mut out = BTreeSet::new();
    for row in rows.iter().filter(|r| r.table == "postmeta") {
        // r7: `not j["r"]["meta_value"]`: an empty value is passed over
        if matches!(row.value, Node::Text(s) if s.is_empty()) {
            continue;
        }
        if row.key == ATTACHED_FILE {
            if let Node::Text(s) = row.value {
                out.insert(uploads(&[s.expose()]));
            }
        } else if row.key == ATTACHMENT_METADATA {
            let items = match row.value {
                // a row's value is the tree itself, never wrapped as opened
                Node::Text(_) | Node::Opened(_) => return Err("attachment_sizes_do_not_read"),
                Node::Other => continue,
                Node::List(items) => items,
            };
            let Some(file) = text(field(items, b"file")) else {
                continue;
            };
            let here: &[u8] = match file.iter().rposition(|&c| c == b'/') {
                Some(at) => &file[..=at],
                None => b"",
            };
            out.insert(uploads(&[file]));
            if let Some(Node::List(sizes)) = field(items, b"sizes") {
                for (_, size) in sizes {
                    if let Node::List(s) = size {
                        if let Some(f) = text(field(s, b"file")) {
                            if !f.contains(&b'/') {
                                out.insert(uploads(&[here, f]));
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(Attached(out))
}

#[cfg(test)]
mod tests {
    use super::super::secret::Secret;
    use super::*;
    use alloc::vec;

    fn t(s: &str) -> Node {
        Node::Text(Secret::new(s.as_bytes().to_vec()))
    }

    fn k(s: &str) -> Key {
        Key::Name(Secret::new(s.as_bytes().to_vec()))
    }

    fn meta(file: &str, sizes: &[&str]) -> Node {
        Node::List(vec![
            (k("width"), Node::Other),
            (k("file"), t(file)),
            (
                k("sizes"),
                Node::List(
                    sizes
                        .iter()
                        .enumerate()
                        .map(|(i, f)| {
                            (
                                if i % 2 == 0 { k("thumb") } else { Key::Index },
                                Node::List(vec![(k("file"), t(f)), (k("width"), Node::Other)]),
                            )
                        })
                        .collect(),
                ),
            ),
        ])
    }

    fn got(a: &Attached) -> Vec<&str> {
        a.0.iter()
            .map(|p| core::str::from_utf8(p).unwrap())
            .collect()
    }

    #[test]
    fn an_attachment_brings_its_file_and_its_sizes_in_its_folder() {
        let m = meta("2024/05/a.jpg", &["a-150x150.jpg", "a-300x200.jpg"]);
        let own = t("2024/05/a.jpg");
        let rows = [
            Meta {
                table: "postmeta",
                key: ATTACHED_FILE,
                value: &own,
            },
            Meta {
                table: "postmeta",
                key: ATTACHMENT_METADATA,
                value: &m,
            },
        ];
        let a = att_files(&rows).unwrap();
        assert_eq!(
            got(&a),
            [
                "uploads/2024/05/a-150x150.jpg",
                "uploads/2024/05/a-300x200.jpg",
                "uploads/2024/05/a.jpg"
            ]
        );
    }

    #[test]
    fn a_size_with_a_slash_or_not_a_text_is_passed_over() {
        let m = Node::List(vec![
            (k("file"), t("a.jpg")),
            (
                k("sizes"),
                Node::List(vec![
                    (
                        k("x"),
                        Node::List(vec![(k("file"), t("../../wp-config.php"))]),
                    ),
                    (k("y"), Node::List(vec![(k("file"), Node::Other)])),
                    (k("z"), t("a-1.jpg")),
                    (k("w"), Node::List(vec![(k("name"), t("a-2.jpg"))])),
                ]),
            ),
        ]);
        let a = att_files(&[Meta {
            table: "postmeta",
            key: ATTACHMENT_METADATA,
            value: &m,
        }])
        .unwrap();
        // a file with no folder: its sizes sit beside it at the top of uploads
        assert_eq!(got(&a), ["uploads/a.jpg"]);
    }

    #[test]
    fn sizes_php_could_not_open_stop() {
        let raw = t("a:1:{s:4:\"file\";s:5:\"a.jpg\"");
        assert_eq!(
            att_files(&[Meta {
                table: "postmeta",
                key: ATTACHMENT_METADATA,
                value: &raw
            }]),
            Err("attachment_sizes_do_not_read")
        );
        // empty is passed over (r7: `not meta_value`), as are other rows and other shapes
        let empty = t("");
        let own = t("2026/12/draft.png");
        let n = Node::Other;
        let no_file = Node::List(vec![(k("width"), Node::Other)]);
        let rows = [
            Meta {
                table: "postmeta",
                key: ATTACHMENT_METADATA,
                value: &empty,
            },
            Meta {
                table: "postmeta",
                key: ATTACHMENT_METADATA,
                value: &n,
            },
            Meta {
                table: "postmeta",
                key: ATTACHMENT_METADATA,
                value: &no_file,
            },
            Meta {
                table: "postmeta",
                key: b"_thumbnail_id",
                value: &raw,
            },
            Meta {
                table: "termmeta",
                key: ATTACHED_FILE,
                value: &own,
            },
        ];
        assert!(att_files(&rows).unwrap().is_empty());
    }

    #[test]
    fn the_files_are_never_shown() {
        let own = t("2024/05/SECRETfile.jpg");
        let a = att_files(&[Meta {
            table: "postmeta",
            key: ATTACHED_FILE,
            value: &own,
        }])
        .unwrap();
        let shown = alloc::format!("{a:?}");
        assert_eq!(shown, "Attached(1 files)");
        assert!(a.contains(b"uploads/2024/05/SECRETfile.jpg") && a.len() == 1);
    }
}
