//! The owner notices of Ez2 Managed Cloud. The host's root side writes one file per operation into
//! `ready`; [`round`] sends it, [`done`] moves it to `sent`. Who gets a mail comes only from the
//! host's own list, what it says only from [`letter`]'s fixed texts.
#![cfg_attr(test, allow(clippy::unwrap_used))]

pub mod letter;
pub mod notice;
pub mod ses;
pub mod tried;

#[cfg(unix)]
pub mod done;
#[cfg(unix)]
pub mod files;
#[cfg(unix)]
pub mod round;
