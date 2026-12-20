//! Bot seats (the shared bot core plan; the plugin is shown as 「BOT 串接」): seats that no
//! program runs for on this computer. Their letters go by a transport (the Duet seat's GitHub
//! mailbox first, an API next); what every bot shares lives here, and "is this seat a bot" is
//! asked of one table ([`caps`]) instead of a provider word written in many places.
//!
//! - [`caps`]: the capability table.
//! - [`transport`]: the interface every way of sending implements.
//! - [`accounts`]: reading and keeping a bot's keys.
//! - [`health`]: the five-step health check.
//! - [`connect`]: the plugin page's shared area, brand tabs and key cards (batch 4).
//! - [`transport_codex`], [`codex_pass`], [`ws`]: Dots through the Codex desktop app (batch 8).
//!
//! The mailbox itself still lives in [`crate::duet_mailbox`] and its attachments in
//! [`crate::duet_attach`] until batch 2 moves the shared parts here.

pub mod accounts;
pub mod api_pass;
pub mod caps;
pub mod codex_pass;
pub mod connect;
pub mod connect_codex;
pub mod github;
pub mod health;
pub mod limits;
pub mod queue;
pub mod sync;
pub mod transport;
pub mod transport_api;
pub mod transport_codex;
pub mod ws;

pub use caps::{is_bot, of, Cap, Via, DUET};
