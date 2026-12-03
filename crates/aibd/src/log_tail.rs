//! The last lines of aibd.log for the page (無終端機第 2 段; 3e53b 16:10 point 4, N2; ebab8 15:01).
//!
//! With no console window the page is where a person reads what aibd last said. Every line is
//! masked before the last [`LINES`] are cut (cutting first could split a secret and leave half
//! of it unmasked), and the read starts after the first line break of the last [`READ_MAX`]
//! bytes, so a line cut by the read is dropped whole. Masked: the start-up token and the ctl
//! page credential this aibd has now (their exact text), the value after a pairing or credential
//! key (`code=`, `#code=`, `"code":`, `"short_code":`, `credential`, `Authorization:`), and every
//! format [`crate::secret_mask`] knows.
//!
//! Two files when they differ (3e53b nowin seg1 N2): aibd's own `<data>/aibd.log`, and the one
//! in the default data folder, where aib-start writes (it never reads AIBD_DATA_DIR).

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// The act's `type`.
pub const KIND: &str = "aib_log_tail";

/// How many lines the page is given per file.
pub const LINES: usize = 50;

/// How much of the end of a file is read.
pub const READ_MAX: u64 = 256 * 1024;

/// What replaces a secret.
const HIDDEN: &str = "***";

/// Keys whose value is a secret: the value runs to the next quote, space, `&`, `,`, `;`, `}`
/// or the end of the line. Longer keys first (`#code=` before `code=`).
const KEYS: &[&str] = &[
    "\"page_credential\":\"",
    "\"credential\":\"",
    "\"short_code\":\"",
    "\"code\":\"",
    "page_credential=",
    "credential=",
    "short_code=",
    "#code=",
    "code=",
    "Authorization: ",
    "authorization: ",
];

fn value_end(b: u8) -> bool {
    matches!(b, b'"' | b'\'' | b' ' | b'&' | b',' | b';' | b'}' | b'\\')
}

/// `line` with the exact `secrets` (each at least 8 bytes), every [`KEYS`] value and every
/// [`crate::secret_mask`] format replaced.
pub fn mask_line(line: &str, secrets: &[String]) -> String {
    let mut s = line.to_owned();
    for x in secrets.iter().filter(|x| x.len() >= 8) {
        s = s.replace(x.as_str(), HIDDEN);
    }
    for k in KEYS {
        let mut out = String::with_capacity(s.len());
        let mut rest = s.as_str();
        while let Some(at) = rest.find(k) {
            let (head, tail) = rest.split_at(at + k.len());
            out.push_str(head);
            // `Authorization: Bearer x`: the scheme word goes with the value
            let skip = if k.ends_with(": ") {
                tail.find(' ')
                    .filter(|&n| n > 0 && n < 16)
                    .map_or(0, |n| n + 1)
            } else {
                0
            };
            out.push_str(&tail[..skip]);
            let body = &tail[skip..];
            let n = body.bytes().position(value_end).unwrap_or(body.len());
            if n > 0 {
                out.push_str(HIDDEN);
            }
            rest = &body[n..];
        }
        out.push_str(rest);
        s = out;
    }
    crate::secret_mask::mask(&s).into_owned()
}

/// The last [`LINES`] lines of `text`, each masked first. `cut` says the text starts mid-file,
/// so its first line may be a part and is dropped.
pub fn tail(text: &str, secrets: &[String], cut: bool) -> Vec<String> {
    let body = if cut {
        text.split_once('\n').map_or("", |x| x.1)
    } else {
        text
    };
    let masked: Vec<String> = body
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| mask_line(l, secrets))
        .collect();
    let from = masked.len().saturating_sub(LINES);
    masked[from..].to_vec()
}

/// The last [`READ_MAX`] bytes of `path` and whether the read started mid-file; `None` when
/// there is no such file.
fn read_end(path: &Path) -> Option<(String, bool)> {
    let mut f = std::fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let cut = len > READ_MAX;
    if cut {
        f.seek(SeekFrom::Start(len - READ_MAX)).ok()?;
    }
    let mut b = Vec::new();
    f.take(READ_MAX).read_to_end(&mut b).ok()?;
    Some((String::from_utf8_lossy(&b).into_owned(), cut))
}

/// The secrets this aibd has now in `<data>/run`: the start-up token and the ctl page
/// credential, trimmed (a file not there is skipped).
pub fn current_secrets(data: &Path) -> Vec<String> {
    ["aibd.token", "ctl-page.credential"]
        .iter()
        .filter_map(|n| std::fs::read_to_string(data.join("run").join(n)).ok())
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect()
}

/// One file's lines for the page: `which` is `data` (aibd's own folder) or `start` (the
/// default folder aib-start writes to, listed only when it is another folder).
pub fn files(data: &Path, default: Option<&Path>) -> Vec<(&'static str, Vec<String>)> {
    let secrets = current_secrets(data);
    let mut out = Vec::new();
    let mut one = |which: &'static str, dir: &Path| {
        if let Some((text, cut)) = read_end(&dir.join(crate::logfile::NAME)) {
            out.push((which, tail(&text, &secrets, cut)));
        }
    };
    one("data", data);
    if let Some(d) = default.filter(|d| *d != data) {
        one("start", d);
    }
    out
}

/// The act: AIB's own page only (`user_page` from [`crate::seat_input::held_as_user_page`]).
/// `data` is aibd's data folder; the folder names are not sent, only `data` / `start`.
pub async fn act(data: std::path::PathBuf, user_page: bool) -> Response {
    if user_page {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({
                "code": "page_only",
                "message": "only AIB's own page reads AIB's log",
            })),
        )
            .into_response();
    }
    let got = tokio::task::spawn_blocking(move || {
        let default = crate::platform::default_data_dir();
        files(&data, default.as_deref())
    })
    .await
    .unwrap_or_default();
    let logs: Vec<_> = got
        .into_iter()
        .map(|(which, lines)| json!({ "which": which, "lines": lines }))
        .collect();
    Json(json!({ "logs": logs })).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: &str = "Qm9vdHN0cmFwVG9rZW5WYWx1ZTAxMjM0NTY3ODk";
    const CRED: &str = "pc_7f3a9e1d2b4c6a8e0f1d3b5c7a9e1f2d";

    /// Lines shaped like the ones aibd and aib-start really write (tracing JSON, the
    /// listening line, a pairing exchange, a request header echoed in an error, the page URL).
    fn samples() -> Vec<String> {
        vec![
            format!(r#"{{"timestamp":"2026-12-03T08:00:00Z","level":"INFO","fields":{{"message":"aibd listening","token":"{TOKEN}"}}}}"#),
            format!(r#"{{"level":"INFO","fields":{{"message":"ctl pair kept","credential":"{CRED}"}}}}"#),
            r#"{"level":"INFO","fields":{"message":"pair code made","code":"K7QX-29PM","short_code":"4821"}}"#.to_owned(),
            "aibd ctl web: opening http://127.0.0.1:47770/#code=K7QX-29PM".to_owned(),
            "redeem body code=K7QX-29PM&to=page".to_owned(),
            "bad header Authorization: Bearer abcdef0123456789abcdef0123456789".to_owned(),
            r#"{"level":"WARN","fields":{"message":"seat printed a key","line":"ANTHROPIC_API_KEY=sk-ant-api03-AbCdEfGhIjKlMnOpQrStUv"}}"#.to_owned(),
            format!("ctl-page.credential holds {CRED}"),
            r#"{"level":"INFO","fields":{"message":"aibd stopping: the page asked"}}"#.to_owned(),
        ]
    }

    #[test]
    fn every_secret_in_real_shaped_lines_is_masked_and_the_rest_stays() {
        let secrets = vec![TOKEN.to_owned(), CRED.to_owned()];
        let text = samples().join("\n");
        let out = tail(&text, &secrets, false);
        assert_eq!(out.len(), samples().len(), "reason: all_lines");
        let all = out.join("\n");
        for leak in [
            TOKEN,
            CRED,
            "K7QX-29PM",
            "4821",
            "abcdef0123456789abcdef0123456789",
            "AbCdEfGhIjKlMnOpQrStUv",
        ] {
            assert!(!all.contains(leak), "reason: leaked {leak}: {all}");
        }
        // what a person needs to read stays
        for keep in [
            "aibd listening",
            "#code=***",
            "Authorization: Bearer ***",
            "sk-ant-***",
            "aibd stopping: the page asked",
        ] {
            assert!(all.contains(keep), "reason: kept {keep}: {all}");
        }
    }

    #[test]
    fn lines_are_masked_before_the_last_fifty_are_cut() {
        let secrets = vec![TOKEN.to_owned()];
        let mut lines: Vec<String> = (0..70).map(|i| format!("line {i}")).collect();
        lines.push(format!("last token {TOKEN}"));
        let out = tail(&lines.join("\n"), &secrets, false);
        assert_eq!(out.len(), LINES, "reason: fifty");
        assert_eq!(out[0], "line 21", "reason: the_last_fifty");
        assert_eq!(out[LINES - 1], "last token ***", "reason: masked_last");
    }

    #[test]
    fn a_line_cut_by_the_read_is_dropped_whole() {
        // the read began inside a token: its tail must not reach the page
        let text = format!("{}\nnext line\n", &TOKEN[10..]);
        let out = tail(&text, &[TOKEN.to_owned()], true);
        assert_eq!(out, vec!["next line".to_owned()], "reason: partial_dropped");
    }

    #[test]
    fn the_secrets_are_read_from_the_run_folder() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("run")).unwrap();
        std::fs::write(d.path().join("run/aibd.token"), format!("{TOKEN}\n")).unwrap();
        std::fs::write(d.path().join("run/ctl-page.credential"), CRED).unwrap();
        assert_eq!(
            current_secrets(d.path()),
            vec![TOKEN.to_owned(), CRED.to_owned()],
            "reason: both"
        );
        std::fs::write(d.path().join("aibd.log"), samples().join("\n")).unwrap();
        let got = files(d.path(), None);
        assert_eq!(got.len(), 1, "reason: one_file");
        assert!(!got[0].1.join("\n").contains(TOKEN), "reason: file_masked");
    }

    #[tokio::test]
    async fn a_user_folder_page_may_not_read_the_log() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("aibd.log"), "x\n").unwrap();
        let r = act(d.path().to_path_buf(), true).await;
        assert_eq!(r.status(), StatusCode::FORBIDDEN, "reason: user_page");
        let r = act(d.path().to_path_buf(), false).await;
        assert_eq!(r.status(), StatusCode::OK, "reason: own_page");
    }

    #[test]
    fn the_starters_folder_is_listed_only_when_it_is_another() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        std::fs::write(a.path().join("aibd.log"), "from aibd\n").unwrap();
        std::fs::write(b.path().join("aibd.log"), "from aib-start\n").unwrap();
        assert_eq!(
            files(a.path(), Some(a.path())).len(),
            1,
            "reason: same_folder"
        );
        let two = files(a.path(), Some(b.path()));
        assert_eq!(two.len(), 2, "reason: two_folders");
        assert_eq!(two[1].0, "start");
        assert_eq!(two[1].1, vec!["from aib-start".to_owned()]);
    }
}
