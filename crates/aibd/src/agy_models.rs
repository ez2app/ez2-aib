//! The models agy can run now, asked from agy itself (Andy 12-14: 「開席時，要能選到 對應的 agy
//! 最新對應的模型與數字版本」).
//!
//! `agy models` prints one model a line, `<id>\t<name>` (measured 12-14: 20 rows, e.g.
//! `claude-opus-5-5-high` and `Claude Opus 5.5 (High)`); `--model <id>` takes the id. It reads
//! the list of the account that is logged in and runs no turn.
//!
//! - Only the program a seat would run is asked ([`crate::agy_pin`]), in the environment a
//!   login gets: the same HOME, no browser; its working folder is an empty one of aibd's
//!   ([`FOLDER`], 001c4 12-14), never a project. Only when agy can be opened here (logged in): asked
//!   without a login it could start one.
//! - Asked off the request: a page that reads `GET /api/v1/version` gets the list kept here and,
//!   when that is older than [`FRESH`], a new asking begins. A list that changed is journalled
//!   ([`CHANGED`], how many and nothing else), and the page reads the version again. Nothing is
//!   asked while no page looks.
//! - What it prints is data: at most [`crate::model_list::MAX_MODELS`] ids that pass
//!   `model_shape`, names without control characters. Shown only: an open still checks the model.
//! - No answer, an error or an empty list keeps the list there was.
//!
//! The list is the first account's; agy has one account here in this version.

use crate::model_list::Own;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The journal event of a list that changed: `{provider, count}`.
pub const CHANGED: &str = "models.changed";
/// A list this young is not asked again (the page reads the version at every open of the
/// brand's row).
pub const FRESH: Duration = Duration::from_secs(60);
/// The empty folder under the data folder that `agy models` runs in.
pub const FOLDER: &str = "agy-models";

struct Kept {
    list: Option<Own>,
    /// when agy was last asked, whatever it answered
    asked: Option<Instant>,
    asking: bool,
}

static KEPT: Mutex<Kept> = Mutex::new(Kept {
    list: None,
    asked: None,
    asking: false,
});

fn lock() -> std::sync::MutexGuard<'static, Kept> {
    KEPT.lock().unwrap_or_else(|e| e.into_inner())
}

/// The list agy gave last.
pub fn kept() -> Option<Own> {
    lock().list.clone()
}

/// Is it time to ask? One asking at a time, and not within [`FRESH`] of the last.
fn due(k: &Kept, now: Instant) -> bool {
    if k.asking {
        return false;
    }
    k.asked
        .is_none_or(|at| now.saturating_duration_since(at) >= FRESH)
}

/// `agy models`' output: the lines `<id>\t<name>`; any other line (`Fetching available models...`)
/// is not a model. `None` when there is none.
pub fn parse(out: &[u8], now: &str) -> Option<Own> {
    let text = String::from_utf8_lossy(out);
    let rows = text.lines().filter_map(|l| l.split_once('\t'));
    let models = crate::model_list::rows_ok(rows);
    (!models.is_empty()).then(|| Own {
        models,
        fetched_at: Some(now.to_owned()),
    })
}

/// Keeps what an asking gave; whether the models are others than before.
fn take(k: &mut Kept, got: Option<Own>) -> bool {
    k.asking = false;
    let Some(got) = got else {
        return false;
    };
    let other = k.list.as_ref().map(|l| &l.models) != Some(&got.models);
    k.list = Some(got);
    other
}

/// Ask `prog` now. Blocking, at most [`crate::timers::AGY_MODELS_WAIT`].
fn ask(prog: &Path, pass: &[String], dir: &Path) -> Option<Own> {
    std::fs::create_dir_all(dir).ok()?;
    let env = crate::provider_login::env_of(pass);
    let mut cmd = crate::provider_login::command(prog, &["models"], &env);
    cmd.current_dir(dir);
    let (code, out) = crate::gh_view::run_timed(cmd, &crate::timers::AGY_MODELS_WAIT, None);
    (code == Some(0))
        .then(|| parse(&out, &crate::sessions::now_rfc3339()))
        .flatten()
}

/// Asks again off the request when the list is not [`FRESH`]. `open`: agy can be opened here.
pub fn look_again(st: &crate::api::AppState, open: bool) {
    // 預覽試跑: a GET that looks starts no program and journals nothing while dry
    let agy_while_dry = crate::dryrun::on();
    if !open || agy_while_dry {
        return;
    }
    let (Some(prog), Some(dir)) = (
        crate::provider_login::program_of(st, "agy"),
        crate::workspace::data_file(FOLDER),
    ) else {
        return;
    };
    {
        let mut k = lock();
        let now = Instant::now();
        if !due(&k, now) {
            return;
        }
        k.asking = true;
        k.asked = Some(now);
    }
    let (pass, store) = (st.policy().env.clone(), st.store.clone());
    tokio::task::spawn_blocking(move || {
        let got = ask(&crate::agy_pin::program_for_seat(&prog), &pass, &dir);
        if got.is_none() {
            tracing::info!("agy gave no list of models: the one there was is kept");
        }
        let count = got.as_ref().map_or(0, |g| g.models.len());
        if take(&mut lock(), got) {
            journal(&store, count);
        }
    });
}

fn journal(store: &aib_store::Store, count: usize) {
    let Ok(id) = crate::sessions::new_id("ev_") else {
        return;
    };
    let ev = aib_store::NewEvent {
        event_id: id.clone(),
        aggregate_type: "models".into(),
        aggregate_id: id,
        sequence: 1,
        event_type: CHANGED.into(),
        correlation_id: None,
        occurred_at: crate::sessions::now_rfc3339(),
        payload: serde_json::json!({"provider": "agy", "count": count}),
    };
    if store.append(vec![ev]).is_err() {
        tracing::warn!("agy: the changed list of models is not journalled");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAID: &[u8] = b"Fetching available models...\ngemini-4-neon-high\tGemini 4 Neon (High)\nclaude-opus-5-5-high\tClaude Opus 5.5 (High)\r\n-x\tNo\na b\tNo\ngemini-4-neon-high\tAgain\n\tNo id\n";

    fn none() -> Kept {
        Kept {
            list: None,
            asked: None,
            asking: false,
        }
    }

    /// AM1: the ids and the names with their numbers, in agy's order; what is not a model line,
    /// not a model's shape, or there already is left out.
    #[test]
    fn the_lines_agy_prints_are_its_models() {
        let got = parse(SAID, "2026-12-14T00:00:00Z").unwrap();
        let want = [
            ("gemini-4-neon-high", "Gemini 4 Neon (High)"),
            ("claude-opus-5-5-high", "Claude Opus 5.5 (High)"),
        ]
        .map(|(i, l)| (i.to_owned(), l.to_owned()));
        assert_eq!(got.models, want, "reason: agy_lines_read_wrong");
        assert_eq!(got.fetched_at.as_deref(), Some("2026-12-14T00:00:00Z"));
        for empty in [&b""[..], b"Please sign in first\n"] {
            assert!(parse(empty, "x").is_none(), "reason: list_made_up");
        }
    }

    /// AM2: a failed asking keeps the list; the same list again is no change; another one is.
    #[test]
    fn a_failed_asking_keeps_the_list_and_only_another_one_is_a_change() {
        let mut k = none();
        k.asking = true;
        assert!(take(&mut k, parse(SAID, "a")), "reason: first_not_told");
        assert!(!k.asking, "reason: asking_for_ever");
        k.asking = true;
        assert!(!take(&mut k, None));
        assert!(
            k.list.is_some() && !k.asking,
            "reason: list_lost_on_failure"
        );
        assert!(
            !take(&mut k, parse(SAID, "b")),
            "reason: same_list_told_again"
        );
        assert_eq!(k.list.as_ref().unwrap().fetched_at.as_deref(), Some("b"));
        assert!(
            take(&mut k, parse(b"gemini-5\tGemini 5\n", "c")),
            "reason: new_list_not_told"
        );
    }

    /// AM3: one asking at a time, and none within a minute of the last, answered or not.
    #[test]
    fn it_is_not_asked_twice_at_once_nor_at_every_look() {
        let (mut k, now) = (none(), Instant::now());
        assert!(due(&k, now), "reason: never_asked");
        k.asking = true;
        assert!(!due(&k, now), "reason: two_at_once");
        k.asking = false;
        k.asked = Some(now);
        assert!(!due(&k, now + FRESH / 2), "reason: asked_at_every_look");
        assert!(due(&k, now + FRESH), "reason: never_asked_again");
    }

    /// AM4: a program's answer is read through the real runner, in the folder given; an exit other
    /// than 0 is no list.
    #[cfg(unix)]
    #[test]
    fn the_program_is_run_with_its_one_word_and_a_failure_is_no_list() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("agy");
        for (code, some) in [(0, true), (1, false)] {
            let said = format!(
                "#!/bin/sh\n[ \"$*\" = models ] || exit 9\n[ \"${{PWD##*/}}\" = empty ] || exit 8\nprintf 'gemini-5\\tGemini 5\\n'\nexit {code}\n"
            );
            std::fs::write(&p, said).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            let dir = d.path().join("empty");
            assert_eq!(ask(&p, &[], &dir).is_some(), some, "reason: exit_{code}");
        }
    }
}
