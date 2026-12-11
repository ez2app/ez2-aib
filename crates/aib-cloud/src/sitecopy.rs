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
//! - [`plan`]: the plan `--plan` prints and `--apply` makes again, compared word for word.
//!
//! Every error is a fixed code (`&'static str`): no error carries a value or a name read
//! from a site (aeb5c r1 M1).

pub mod attach;
pub mod b64;
pub mod keys;
pub mod list;
pub mod names;
pub mod pick;
pub mod plan;
pub mod secret;
pub mod tar;
pub mod tree;
