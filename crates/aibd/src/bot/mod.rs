//! Bot seats (the shared bot core plan; the plugin is shown as 「BOT 串接」): seats that no
//! program runs for on this computer. Their letters go by a transport (the Duet seat's GitHub
//! mailbox first, an API next); what every bot shares lives here, and "is this seat a bot" is
//! asked of one table ([`caps`]) instead of a provider word written in many places.
//!
//! - [`caps`]: the capability table.
//! - [`transport`]: the interface every way of sending implements.
//! - [`accounts`]: reading and keeping a bot's keys.
//! - [`health`]: the five-step health check.
//! - [`held`]: answers their conversation did not take yet, kept and tried again.
//! - [`connect`]: the plugin page's shared area, brand tabs and key cards (batch 4).
//! - [`day_cap`]: the daily letter cap of a bot paid by use (an API), kept on disk.
//! - [`email`]: the Email way's sender address (batch 9; sending is later).
//! - [`long_run`]: 「長時間不限制」, the per-bot switch past the hourly cap, and the native cap.
//! - [`loop_guard`]: pauses a seat whose bots answer each other with no person in between.
//! - [`local_folder`]: 「本機資料夾」, the default way: a folder per bot seat under the second
//!   brain's library, inbox and outbox (Muse first, batch 9); the mailbox and Email are fallbacks.
//! - [`transport_codex`], [`codex_pass`], [`ws`]: Dots through the Codex desktop app (batch 8).
//! - [`artifacts`]: the output cards, their allow list and 「Bot 成品」 (batch 6).
//!
//! The mailbox itself still lives in [`crate::duet_mailbox`] and its attachments in
//! [`crate::duet_attach`] until batch 2 moves the shared parts here.

pub mod accounts;
pub mod api_pass;
pub mod artifacts;
pub mod beside;
pub mod caps;
pub mod codex_pass;
pub mod connect;
pub mod connect_codex;
pub mod day_cap;
pub mod email;
pub mod github;
pub mod health;
pub mod held;
pub mod limits;
pub mod local_folder;
pub mod long_run;
pub mod loop_guard;
pub mod queue;
pub mod sync;
pub mod transport;
pub mod transport_api;
pub mod transport_codex;
pub mod words;
pub mod ws;

pub use caps::{is_bot, of, Cap, Via, DUET};
