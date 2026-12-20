//! Bot seats (「Bot 席位」, the shared bot core plan): seats that no program runs for on this
//! computer. Their letters go by a transport (the Duet seat's GitHub mailbox first, an API
//! next); what every bot shares lives here, and "is this seat a bot" is asked of one table
//! ([`caps`]) instead of a provider word written in many places.
//!
//! Batch 1 of the plan: the table and its answers. The mailbox itself still lives in
//! [`crate::duet_mailbox`] and its attachments in [`crate::duet_attach`]; nothing they do
//! changes.

pub mod caps;

pub use caps::{is_bot, of, Cap, Transport, DUET};
