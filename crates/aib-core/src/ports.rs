//! Port traits implemented outside the core. Phase 0 fixes the shape of the
//! human-presence proof; process trees, data directories, secrets and
//! notifications live in `aibd::platform` and get core traits once their
//! signatures stop moving.

use alloc::vec::Vec;

/// Proof that a real person was present for one specific operation (spec 9.2).
/// Phase 0 only fixes the shape; there is no implementation and no Risk 3
/// operation until one exists on each OS.
pub trait HumanPresence {
    type Error: core::error::Error;
    /// `digest` binds actor, operation, resource, parameters, nonce and expiry.
    fn prove(&self, prompt: &str, digest: &[u8; 32]) -> Result<Vec<u8>, Self::Error>;
}

/// A clock that keeps counting while the computer sleeps, in milliseconds since this boot
/// (FLOW 1.1 做法 r2 M3). AI Dev Flow measures a span's length with it, never with the wall
/// clock (which a person can move) nor with a clock that stops in sleep (Rust's `Instant` on a
/// Mac): a night asleep must show as a gap. aib-sys reads the OS (macOS `CLOCK_MONOTONIC`,
/// Linux `CLOCK_BOOTTIME`, Windows `QueryInterruptTime`); tests give one they move by hand.
pub trait BootClock: Send + Sync {
    /// Milliseconds since this boot, sleep included; `None` when the OS gives none.
    fn boot_ms(&self) -> Option<u64>;
}
