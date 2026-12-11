// SPDX-License-Identifier: Apache-2.0
//! Copying the main site's content onto its test site (`aib-cloud-host site copy-main`,
//! DESIGN-ez2pm-site-copy-rust-18992-1211 r2): the parts that need no host. Bytes in, an
//! answer out; the host half (reading the sites, writing, the plan's lock) is
//! aib-cloud-host's.
//!
//! What was the reviewed Python and PHP of COPY r7 (MOD r7, now `-VOID`) is moved here rule
//! for rule:
//! - [`list`]: the list of what may go (`ez2-stage-copy-list-1`, LIST r6), read strictly;
//! - [`secret`]: a value read from a site is a [`secret::Secret`]: it is never printed;
//! - [`names`]: a name as it may be shown (`<odd>`, `<long>`);
//! - [`tree`]: a value as PHP opened it (`unserialize` / `json_decode` stay PHP's: afb95 r1
//!   L1), handed over as a JSON tree whose texts are base64;
//! - [`keys`]: the known keys, looked for in what would go (K_NAME, k_like, the key
//!   exemption list, the ways a value may be written);
//! - [`attach`]: the files of the attachments that go;
//! - [`pick`]: which of the main site's files go, which stay (LEFT);
//! - [`tar`]: the archive of them holds exactly those;
//! - [`rows`]: the rows that would go, as the host's PHP wrote them (slice 2);
//! - [`plan`]: the plan `--plan` prints and `--apply` makes again, compared word for word.
//!
//! Every error is a fixed code (`&'static str`): no error carries a value or a name read
//! from a site (aeb5c r1 M1).
//!
//! Where this is stricter than r7 (it stops where r7 went on; never the other way):
//! - an attachment's metadata that PHP opened to a text (a stored string inside a stored
//!   string) stops with `attachment_sizes_do_not_read`; r7's `unphp` gave bytes, not a
//!   dict, and passed the row over (aeb5c 1b N1);
//! - a users line is exactly its three fields (aeb5c 1a L2);
//! - a text PHP opened (`{"o": …}` in the tree) is never passed over at an exempt place,
//!   even when it opened to a plain text (afb95 1a L1); r7 got the same by `looks_stored`
//!   on the text before opening;
//! - each key must be found in its own source (r7 looked in all of them together);
//! - an archive's file of a mode other than 0644 or an owner or group other than 0 stops.

pub mod attach;
pub mod b64;
pub mod keys;
pub mod list;
pub mod names;
pub mod pick;
pub mod plan;
pub mod rows;
pub mod secret;
pub mod tar;
pub mod tree;
