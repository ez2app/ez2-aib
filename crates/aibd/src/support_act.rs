//! The problem report for the page ([`aib_support`]): the act `support_preview` gives the whole
//! text, the page shows it and saves the very same text itself. Nothing is written or sent here.
//!
//! aibd hands over what only it has: the version that is running and its built-in plugins. The
//! self-check is run as its own program (`aibd selfcheck --json`), as a person would: it makes
//! itself a subreaper (Linux) or puts itself in a Job (Windows), which the aibd that keeps the
//! seats must not do again. It is not run when the user leaves that part out. The program is
//! started in aib-support's `gather`, not here.

use aib_support::{gather, words::Lang, Choice, Part};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

/// The act's `type`.
pub const KIND: &str = "support_preview";

/// One report at a time: each may start a self-check, which starts programs.
static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Body {
    #[serde(rename = "type")]
    _kind: String,
    /// The page's language.
    lang: String,
    #[serde(default)]
    leave_out: Vec<String>,
    /// The names of plugins AIB does not know too.
    #[serde(default)]
    plugin_names: bool,
}

/// What was asked; `None` when any of it is not understood (nothing is guessed: a part the user
/// wanted out must not be in because its name was misspelt).
fn read(body: Value) -> Option<(Choice, Lang)> {
    let b: Body = serde_json::from_value(body).ok()?;
    let leave_out: Option<Vec<Part>> = b.leave_out.iter().map(|p| Part::from_id(p)).collect();
    let choice = Choice {
        leave_out: leave_out?,
        names: b.plugin_names,
    };
    Some((choice, Lang::of(&b.lang)?))
}

fn preview(choice: &Choice, lang: Lang) -> Value {
    let at = gather::now();
    let (aibd, home) = (
        std::env::current_exe().ok(),
        crate::plugins_page::home_now(),
    );
    let builtin = crate::plugins_page::builtins();
    let source = gather::Source {
        aibd: aibd.as_deref(),
        home: home.as_deref(),
        builtin: Some(&builtin),
        version_line: Some(crate::selfcheck::version_line()),
    };
    let facts = gather::here(source, choice, at);
    let report = aib_support::make(&facts, choice, lang, &gather::account_names());
    json!({"text": report.text(), "file_name": aib_support::save::file_name(at)})
}

fn refuse(status: StatusCode, code: &str, message: &str) -> Response {
    (status, Json(json!({"code": code, "message": message}))).into_response()
}

/// The act: AIB's own page only (`user_page` from [`crate::seat_input::held_as_user_page`]).
pub async fn act(body: Value, user_page: bool) -> Response {
    if user_page {
        return refuse(
            StatusCode::FORBIDDEN,
            "page_only",
            "only AIB's own page makes a problem report",
        );
    }
    let Some((choice, lang)) = read(body) else {
        return refuse(
            StatusCode::BAD_REQUEST,
            "support_fields",
            "not a report this aibd can make",
        );
    };
    let Ok(_one) = ONE.try_lock() else {
        return refuse(
            StatusCode::CONFLICT,
            "support_busy",
            "a report is being made",
        );
    };
    match tokio::task::spawn_blocking(move || preview(&choice, lang)).await {
        Ok(v) => Json(v).into_response(),
        Err(_) => refuse(StatusCode::INTERNAL_SERVER_ERROR, "internal", "not done"),
    }
}

/// `aibd support …` in a terminal: for when the page does not open. Its exit code.
pub fn cli(args: &[&str]) -> u8 {
    aib_support::cli::run(
        args.iter().map(std::ffi::OsString::from),
        std::env::current_exe().ok(),
        Some(&crate::plugins_page::builtins()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_not_understood_is_refused_and_not_guessed() {
        let ok = json!({"type": KIND, "lang": "zh-TW", "leave_out": ["checks"]});
        let (c, l) = read(ok).expect("reason: refused");
        assert_eq!(c.leave_out, [Part::Checks], "reason: part");
        assert!(!c.names, "reason: names_unasked");
        assert_eq!(l, Lang::ZhTw, "reason: lang");
        for (why, bad) in [
            (
                "unknown_key",
                json!({"type": KIND, "lang": "en", "send": true}),
            ),
            (
                "unknown_part",
                json!({"type": KIND, "lang": "en", "leave_out": ["plugin"]}),
            ),
            ("unknown_lang", json!({"type": KIND, "lang": "xx"})),
            ("no_lang", json!({"type": KIND})),
            (
                "names_not_bool",
                json!({"type": KIND, "lang": "en", "plugin_names": "yes"}),
            ),
        ] {
            assert!(read(bad).is_none(), "reason: {why}");
        }
    }
}
