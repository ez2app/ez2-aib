//! 「結束 AIB」(無終端機第 2 段; Andy 12-03 14:5x「先解決不要再開任何的 終端機 也可以用」;
//! 3e53b REVIEW-win-no-console-plan-r0 M1 and 16:10).
//!
//! With no console window there is no Ctrl+C: the page's button is how a person ends aibd. It
//! is one act, `{"type":"aib_quit"}` on `POST /api/v1/act`, so it inherits that route's checks
//! in [`crate::guard`]: the bearer credential (never a public path), the Host of this machine
//! and port, a same-origin Origin. The act itself takes only a confirmed page credential of the
//! built-in page (not a user folder page, not a seat, not the start-up token) and a JSON body,
//! so a cross-site form (`text/plain`, no custom header) never reaches it. It writes one line to
//! aibd.log (which pairing asked, never the credential) and then stops aibd the way a signal
//! does ([`crate::server::run`]): sessions stopped, pairing carried, token file removed.

use crate::pairing::PageAccess;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;

/// The act's `type`.
pub const KIND: &str = "aib_quit";

static ASKED: std::sync::LazyLock<tokio::sync::Notify> =
    std::sync::LazyLock::new(tokio::sync::Notify::new);

/// Ends when a page asks aibd to quit. Only a server already waiting is woken
/// ([`tokio::sync::Notify::notify_waiters`]): an ask leaves nothing behind for one started later.
pub async fn asked() {
    ASKED.notified().await;
}

/// How many times [`ask`] ran in this process: a test of a real aibd sees that no refused caller
/// asked, where "aibd still answers" cannot (it serves until its sessions have stopped).
static ASKS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Wake every server waiting in [`asked`].
pub fn ask() {
    ASKS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    ASKED.notify_waiters();
}

/// [`ask`]'s count so far in this process.
pub fn times_asked() -> u64 {
    ASKS.load(std::sync::atomic::Ordering::SeqCst)
}

/// A page asked aibd to quit in this process: health's `quitting` (12-04, f163c / ebab8 00:16).
/// One way: once true it stays true (the count only grows); a bool, never the count or who
/// (3e53b 00:2x conditions 1 and 4). Shown on pages only, never a reason to skip a check.
pub fn quitting() -> bool {
    times_asked() > 0
}

/// Tests elsewhere in the crate count an ask without waking anyone (a wake-up would end
/// [`tests::a_waiting_server_is_woken_and_a_later_one_is_not`]'s "later" waiter early).
#[cfg(test)]
pub(crate) fn count_an_ask_for_a_test() {
    ASKS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
}

/// How a pairing is named in the log: the first 8 bytes of its digest (the credential is never
/// logged, and its digest whole is not needed to tell two pages apart).
pub fn page_tag(page: &PageAccess) -> String {
    let short: String = page.digest[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("page:{short}")
}

/// The act. `user_page` is whether the credential (or the page served now) is a user folder
/// page ([`crate::seat_input::held_as_user_page`]).
pub fn act(page: &PageAccess, user_page: bool) -> Response {
    if user_page {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({
                "code": "page_only",
                "message": "only AIB's own page may end AIB",
            })),
        )
            .into_response();
    }
    tracing::info!(
        by = page_tag(page).as_str(),
        carried = page.carried,
        "aibd quit asked by the page"
    );
    ask();
    (StatusCode::ACCEPTED, Json(json!({ "quitting": true }))).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(user: bool) -> PageAccess {
        PageAccess {
            digest: [7u8; 32],
            confirmed: true,
            user_page: user,
            carried: false,
            preview: false,
        }
    }

    #[tokio::test]
    async fn a_waiting_server_is_woken_and_a_later_one_is_not() {
        let waiting = tokio::spawn(asked());
        // the spawned task registers before the ask: yield until it has run once
        tokio::task::yield_now().await;
        let r = act(&page(false), false);
        assert_eq!(r.status(), StatusCode::ACCEPTED, "reason: accepted");
        waiting.await.unwrap();
        // health's quitting: true after the ask, and it stays true (3e53b condition 4)
        assert!(quitting(), "reason: quitting_after_the_ask");
        let again = act(&page(false), false);
        assert_eq!(
            again.status(),
            StatusCode::ACCEPTED,
            "reason: accepted_again"
        );
        assert!(quitting(), "reason: quitting_stays_true");
        // nothing stays asked for a server that starts waiting afterwards
        let later = tokio::spawn(asked());
        tokio::task::yield_now().await;
        assert!(!later.is_finished(), "reason: not_sticky");
        later.abort();
    }

    #[test]
    fn a_user_folder_page_may_not_end_aib() {
        let r = act(&page(true), true);
        assert_eq!(r.status(), StatusCode::FORBIDDEN, "reason: user_page");
    }

    #[test]
    fn the_log_names_the_pairing_by_a_short_digest_only() {
        assert_eq!(page_tag(&page(false)), "page:0707070707070707");
    }
}
