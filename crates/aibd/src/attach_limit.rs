//! How many attachments one text carries (Andy 12-18: 「截圖上限開放至8張，也要有一個設定頁，
//! 如果超過，要跳出限置頁可設定」; DESIGN-attach8-drafts-18992 一–三, 9ad07 go 12-18).
//!
//! `POST /api/v1/act`, from the built-in page in this pairing only (the gate of
//! [`crate::talk_limit::page_may_move`]; a seat's token, a user folder page and a carried
//! pairing are refused):
//! - `{"type":"attach_limit_set","max":N}`: N from [`MIN`] to [`CEILING`]. Written to
//!   `<data>/attach-limit.json`, kept over a restart, each move journaled as `attach.limit.set`
//!   (from, to, by, at).
//! - `{"type":"attach_limit_status"}`: the number now, its bounds and the byte limits that stay.
//!
//! `GET /api/v1/version` lists the same under `capabilities.attach`, so the page holds a text to
//! it before it sends. aibd holds it too, as the second line: a `seat_input`'s `media` (pictures,
//! long texts and files together) and a `thread_send`'s `media` and `images` together past the
//! number are refused 400 `too_many_attachments` with `max` and `got` ([`check`]), before any is
//! read. The bytes stay as they were: a picture the page keeps is at most
//! [`crate::media::PUT_MAX`], a seat's own picture [`crate::media::SEAT_IMAGE_MAX`] and its post's
//! [`crate::media::SEAT_IMAGES_TOTAL_MAX`] in all, a seat's 10-minute rate
//! [`crate::media::SEAT_IMAGES_PER_WINDOW`] / [`crate::media::SEAT_BYTES_PER_WINDOW`].
//!
//! Like the message limit this is a size, not a security line: a missing, unreadable, linked,
//! foreign or out-of-bounds file is [`DEFAULT`].

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

use crate::api::AppState;

pub const SET: &str = "attach_limit_set";
pub const STATUS: &str = "attach_limit_status";
pub const FILE: &str = "attach-limit.json";
pub const SCHEMA: &str = "aib-attach-limit/v1";
/// Attachments one text carries when nothing else is set.
pub const DEFAULT: usize = 8;
/// The fewest the page may set.
pub const MIN: usize = 1;
/// The most the page may set: [`crate::media::ATTACH_MAX`] (12 pictures of 12 MiB a text stay
/// well under the media folder's [`crate::media::KEEP_BYTES`]).
pub const CEILING: usize = crate::media::ATTACH_MAX;
/// The refusal's code.
pub const TOO_MANY: &str = "too_many_attachments";

/// Whether `n` is a number the page may set.
pub fn in_bounds(n: usize) -> bool {
    (MIN..=CEILING).contains(&n)
}

/// The number in `data`; [`DEFAULT`] when missing, a link, too large, not this shape or out of
/// bounds.
pub fn read(data: &Path) -> usize {
    let file = data.join(FILE);
    let ok = std::fs::symlink_metadata(&file).is_ok_and(|m| m.is_file() && m.len() <= 4096);
    ok.then(|| std::fs::read(&file).ok())
        .flatten()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .filter(|v| v["schema"] == SCHEMA)
        .and_then(|v| v["max"].as_u64())
        .and_then(|n| usize::try_from(n).ok())
        .filter(|n| in_bounds(*n))
        .unwrap_or(DEFAULT)
}

/// The number this aibd starts with: its data folder's, else [`DEFAULT`].
pub fn load() -> usize {
    crate::bridge_cfg::dir()
        .map(|d| read(&d))
        .unwrap_or(DEFAULT)
}

/// Write the number, who moved it and when.
pub fn write(data: &Path, max: usize, by: &str, at: u64) -> Result<(), &'static str> {
    let file = data.join(FILE);
    if std::fs::symlink_metadata(&file).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err("attach_limit_store");
    }
    let body = serde_json::to_vec(&json!({"schema": SCHEMA, "max": max, "by": by, "at": at}))
        .map_err(|_| "attach_limit_store")?;
    crate::platform::write_private_file(&file, &body).map_err(|_| "attach_limit_store")
}

/// This aibd's number; 0 = not read yet.
static NOW: AtomicUsize = AtomicUsize::new(0);

/// The number now: the data folder's, read on first use.
pub fn max() -> usize {
    match NOW.load(Ordering::Relaxed) {
        0 => {
            let n = load();
            match NOW.compare_exchange(0, n, Ordering::Relaxed, Ordering::Relaxed) {
                Ok(_) => n,
                Err(set) => set,
            }
        }
        n => n,
    }
}

/// The page moved the number; the number it was.
fn set_now(n: usize) -> usize {
    let was = max();
    NOW.store(n, Ordering::Relaxed);
    was
}

/// `{max}` of a set body (nothing else taken), when in bounds.
pub fn parse(body: &Value) -> Option<usize> {
    let o = body.as_object()?;
    if o.keys().any(|k| k != "type" && k != "max") {
        return None;
    }
    let n = usize::try_from(o.get("max")?.as_u64()?).ok()?;
    in_bounds(n).then_some(n)
}

/// How many entries a body's list holds (not a list: 0, its own parse refuses it).
pub fn count(v: Option<&Value>) -> usize {
    v.and_then(Value::as_array).map_or(0, Vec::len)
}

/// `Err((max, got))` when the lists `vs` hold more than `max` entries together.
pub fn over(vs: &[Option<&Value>], max: usize) -> Result<(), (usize, usize)> {
    let got: usize = vs.iter().map(|v| count(*v)).sum();
    if got > max {
        Err((max, got))
    } else {
        Ok(())
    }
}

/// The 400 a text past the number gets: `{code: too_many_attachments, max, got}`.
pub fn too_many(max: usize, got: usize) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({"code": TOO_MANY, "max": max, "got": got,
            "message": format!("a text carries at most {max} attachments; this one has {got}"),
            "request_id": crate::guard::request_id()})),
    )
        .into_response()
}

/// A body's lists `vs` held to the number now; the refusal when past it.
pub fn check(vs: &[Option<&Value>]) -> Option<Response> {
    over(vs, max()).err().map(|(m, g)| too_many(m, g))
}

/// What the page shows and the version lists: the number, its bounds and the bytes that stay.
pub fn status_of(max: usize) -> Value {
    json!({
        "max": max,
        "min": MIN,
        "ceiling": CEILING,
        "default": DEFAULT,
        "image_bytes": crate::media::PUT_MAX,
        "seat_image_bytes": crate::media::SEAT_IMAGE_MAX,
        "seat_images_total_bytes": crate::media::SEAT_IMAGES_TOTAL_MAX,
        "seat_images_max": crate::media::SEAT_IMAGES_MAX,
        "seat_images_per_window": crate::media::SEAT_IMAGES_PER_WINDOW,
        "seat_bytes_per_window": crate::media::SEAT_BYTES_PER_WINDOW,
        "seat_window_s": crate::media::SEAT_IMAGE_WINDOW_S,
    })
}

fn refuse(status: StatusCode, reason: &str, message: &str) -> Response {
    let code = match status {
        StatusCode::BAD_REQUEST => "invalid_request",
        StatusCode::INTERNAL_SERVER_ERROR => "internal",
        _ => "forbidden",
    };
    (
        status,
        Json(json!({"code": code, "reason": reason, "message": message,
            "request_id": crate::guard::request_id()})),
    )
        .into_response()
}

/// `attach_limit_set`, for the built-in page `by` (`page:<pair>`).
pub async fn set(st: AppState, body: Value, by: String) -> Response {
    let Some(n) = parse(&body) else {
        return refuse(
            StatusCode::BAD_REQUEST,
            "attach_limit_body",
            "body must be {type, max: 1 to 12}",
        );
    };
    let Some(data) = crate::bridge_cfg::dir() else {
        return refuse(
            StatusCode::FORBIDDEN,
            "attach_limit_off",
            "aibd has no data folder for the setting here",
        );
    };
    let at = crate::pair_carry::now_unix();
    let b2 = by.clone();
    let wrote = tokio::task::spawn_blocking(move || write(&data, n, &b2, at)).await;
    if !matches!(wrote, Ok(Ok(()))) {
        return refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            "attach_limit_store",
            "the setting could not be written",
        );
    }
    let from = set_now(n);
    crate::seats::side_event(
        &st,
        SET,
        "attach.limit.set",
        json!({"from": from, "to": n, "by": by, "at": at}),
    )
    .await;
    let mut out = status_of(n);
    out["done"] = json!(true);
    out["from"] = json!(from);
    Json(out).into_response()
}

/// `attach_limit_status`, for the built-in page.
pub async fn status() -> Response {
    Json(status_of(max())).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_number_and_its_body() {
        assert_eq!(DEFAULT, 8);
        assert_eq!(CEILING, 12);
        for n in [1, 8, 12] {
            assert!(in_bounds(n), "reason: in_bounds_refused {n}");
            assert_eq!(parse(&json!({"type": SET, "max": n})), Some(n));
        }
        for n in [0, 13, 100] {
            assert!(!in_bounds(n), "reason: out_of_bounds_taken {n}");
            assert_eq!(
                parse(&json!({"type": SET, "max": n})),
                None,
                "reason: out_of_bounds_parsed {n}"
            );
        }
        assert_eq!(parse(&json!({"type": SET})), None);
        assert_eq!(parse(&json!({"type": SET, "max": "8"})), None);
        assert_eq!(parse(&json!({"type": SET, "max": -1})), None);
        assert_eq!(
            parse(&json!({"type": SET, "max": 8, "bytes": 1})),
            None,
            "reason: extra_key_taken"
        );
        let s = status_of(3);
        assert_eq!(s["max"], 3);
        assert_eq!(s["min"], 1);
        assert_eq!(s["ceiling"], 12);
        assert_eq!(s["image_bytes"], 12 * 1024 * 1024);
        assert_eq!(s["seat_images_total_bytes"], 9 * 1024 * 1024);
        assert_eq!(s["seat_images_per_window"], 12, "reason: rate_moved");
        assert_eq!(s["seat_bytes_per_window"], 36 * 1024 * 1024);
    }

    /// The lists of one text are counted together, and the number holds on both sides: as many
    /// as the number is taken, one more is refused with the number and the count.
    #[test]
    fn attachments_are_counted_together_against_the_number() {
        let (a, b) = (json!(["x", "x"]), json!(["y"]));
        assert_eq!(over(&[Some(&a), Some(&b)], 3), Ok(()));
        assert_eq!(
            over(&[Some(&a), Some(&b)], 2),
            Err((2, 3)),
            "reason: lists_not_added"
        );
        assert_eq!(over(&[Some(&a), None], 2), Ok(()));
        assert_eq!(over(&[None, None], 1), Ok(()));
        let eight = Value::Array(vec![json!("x"); 8]);
        let nine = Value::Array(vec![json!("x"); 9]);
        assert_eq!(over(&[Some(&eight)], 8), Ok(()), "reason: max_refused");
        assert_eq!(
            over(&[Some(&nine)], 8),
            Err((8, 9)),
            "reason: past_max_taken"
        );
        // not a list: its own parse refuses it
        assert_eq!(count(Some(&json!("x"))), 0);
        assert_eq!(count(Some(&json!({"a": 1}))), 0);
    }

    /// The number written is the number read after a restart; a missing, foreign, linked or
    /// out-of-bounds file is the default.
    #[test]
    fn kept_over_a_restart() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(read(d.path()), DEFAULT);
        write(d.path(), 3, "page:00", 1).unwrap();
        assert_eq!(read(d.path()), 3, "reason: number_not_kept");
        write(d.path(), 12, "page:00", 2).unwrap();
        assert_eq!(read(d.path()), 12);
        std::fs::write(d.path().join(FILE), r#"{"schema":"x","max":5}"#).unwrap();
        assert_eq!(read(d.path()), DEFAULT, "reason: foreign_file_read");
        let ours = |n: i64| format!(r#"{{"schema":"{SCHEMA}","max":{n}}}"#);
        std::fs::write(d.path().join(FILE), ours(13)).unwrap();
        assert_eq!(read(d.path()), DEFAULT, "reason: past_ceiling_read");
        std::fs::write(d.path().join(FILE), ours(0)).unwrap();
        assert_eq!(read(d.path()), DEFAULT, "reason: zero_read");
        std::fs::write(d.path().join(FILE), ours(5)).unwrap();
        assert_eq!(read(d.path()), 5);
        std::fs::write(d.path().join(FILE), "not json").unwrap();
        assert_eq!(read(d.path()), DEFAULT);
        let mut big = ours(5).into_bytes();
        big.resize(5000, b' ');
        std::fs::write(d.path().join(FILE), big).unwrap();
        assert_eq!(read(d.path()), DEFAULT, "reason: large_file_read");
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_file_is_neither_read_nor_written_through() {
        let d = tempfile::tempdir().unwrap();
        let other = d.path().join("other.json");
        std::fs::write(&other, format!(r#"{{"schema":"{SCHEMA}","max":5}}"#)).unwrap();
        std::os::unix::fs::symlink(&other, d.path().join(FILE)).unwrap();
        assert_eq!(read(d.path()), DEFAULT, "reason: link_read");
        assert_eq!(write(d.path(), 3, "page:00", 1), Err("attach_limit_store"));
        assert!(
            std::fs::read_to_string(&other)
                .unwrap()
                .contains("\"max\":5"),
            "reason: written_through_link"
        );
    }
}
