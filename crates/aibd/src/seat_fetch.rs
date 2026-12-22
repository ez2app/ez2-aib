//! G8 (DECISION-council-cutover-519d0-1121 §2; DESIGN-g4-7b81e-1121; 5d33a PREREAD-g4 3, L1,
//! L2): aibd brings one commit of a registered repo into a seat's copy of it, as FETCH_HEAD
//! only (no branch of the copy moves; the seat cherry-picks or switches itself). The seat's own
//! git cannot: it has no transport and the repo is outside its folder.
//!
//! `{type: "seat_fetch", seat_id?, sha}` from the built-in page (the body names the seat) or
//! from a seat's token (the seat is the token's; a body naming another seat is refused). No
//! fingerprint: it reads the registered repo and writes only the seat's own copy. At most
//! [`PER_MINUTE`] a seat.
//!
//! Both repositories are read as data first ([`repo_safe`]: plain `.git` folder, listed config
//! keys only, no alternates or attributes), and git runs with aibd's fixed environment (no
//! system or user config, hooks at aibd's empty folder, only the file transport). The commit
//! must already be in the registered repo (a seat's work gets there by 送回倉).
//!
//! AI Dev Flow 2.4.5 B (做法 r10): a copy off another seat's folder takes a commit from that
//! folder, and only the heads [`crate::dev_flow_now::brings`] gives that seat now: others' work
//! its claimed task needs, passed and merged there. Its folder's HEAD must hold the commit still,
//! and no commit between the claim's head and it may touch a file a session loads as settings.
//! Which of the two a copy is, its base file says ([`crate::seat_worktree::base_of`]): one way is
//! never tried for the other. This holds the seat's tools and the page; it does not hold a program
//! of the same user of this computer.
use crate::api::AppState;
use crate::dev_flow_now::Bring;
use crate::seat_worktree::{base_holds, base_of, git, loads_as_settings, names_taken_in};
use crate::seat_worktree::{repo_safe, CannotCheck};
use axum::{http::StatusCode, response::IntoResponse, response::Response, Json};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const FETCH: &str = "seat_fetch";
/// Fetches a seat may ask in a minute (5d33a PREREAD-g4 3); the next is 429.
pub const PER_MINUTE: usize = 30;
/// What git runs on the registered repo's side: fixed here, so a commit that no branch
/// names can be asked for without changing that repo's own config (5d33a L1).
pub const UPLOAD_PACK: &str = "git -c uploadpack.allowAnySHA1InWant=true upload-pack";

/// A seat token's act body is this one.
pub fn is_seat_act(body: &Value) -> bool {
    body.get("type").and_then(Value::as_str) == Some(FETCH)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    #[serde(rename = "type")]
    _kind: String,
    seat_id: Option<String>,
    sha: String,
}

/// Why a fetch was refused (the page's word) and its status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum No {
    Shape,
    RepoUnsafe,
    CopyUnsafe,
    NotInRepo,
    /// Not a head the seat's claimed task needs, passed and merged (2.4.5 B).
    NotMerged,
    /// The claim's head was not read when it was filed: nothing to count from.
    NoClaimHead,
    /// It brings a change of a file a session loads as settings: the person's to look at.
    Settings,
    /// The copy came off another folder than the one the project is worked in.
    AnotherFolder,
    /// The flow's file was not read.
    Unread,
    Failed,
}

impl No {
    pub fn word(self) -> &'static str {
        match self {
            No::Shape => "fetch_sha_shape",
            No::RepoUnsafe => "repo_unsafe",
            No::CopyUnsafe => "copy_unsafe",
            No::NotInRepo => "fetch_not_in_repo",
            No::NotMerged => "fetch_not_merged",
            No::NoClaimHead => "fetch_no_claim_head",
            No::Settings => "fetch_settings",
            No::AnotherFolder => "another_folder",
            No::Unread => "fetch_not_read",
            No::Failed => "fetch_failed",
        }
    }
    /// What the seat does next: some are the same however often it is asked again.
    fn says(self) -> &'static str {
        match self {
            No::NotMerged => {
                "nothing was fetched: it is not a head the task you claimed needs, passed and \
                 merged; read task_read's bring and use one of its heads"
            }
            No::NoClaimHead => {
                "nothing was fetched: the head at your claim was not read, so what this brings \
                 cannot be checked; stop and tell the person, and do not bring it in another way"
            }
            No::Settings => {
                "nothing was fetched: it changes files an AI loads as settings, which the person \
                 reads first; stop and tell the person, and do not bring it in another way"
            }
            No::AnotherFolder => {
                "nothing was fetched: your copy came off another folder than the one the project \
                 is worked in now; stop and tell the person, and do not bring it in another way"
            }
            No::Unread => "nothing was fetched: what you may bring was not read; try once more",
            _ => "nothing was fetched",
        }
    }
    fn status(self) -> StatusCode {
        match self {
            No::Shape => StatusCode::BAD_REQUEST,
            No::NotInRepo => StatusCode::NOT_FOUND,
            _ => StatusCode::CONFLICT,
        }
    }
}

/// Brings `sha` of the registered repo `repo` into the copy `copy` (FETCH_HEAD only).
pub fn fetch_into(copy: &Path, repo: &Path, sha: &str, hooks: &Path) -> Result<(), No> {
    if !crate::send_back::sha_ok(sha) {
        return Err(No::Shape);
    }
    repo_safe(repo).map_err(|_| No::RepoUnsafe)?;
    repo_safe(copy).map_err(|_| No::CopyUnsafe)?;
    let kind = git(repo, hooks, &["cat-file", "-t", sha]).map_err(|_| No::NotInRepo)?;
    if kind != "commit" {
        return Err(No::NotInRepo);
    }
    let from = repo.to_string_lossy().into_owned();
    git(
        copy,
        hooks,
        &[
            "-c",
            "protocol.file.allow=always",
            "fetch",
            "-q",
            "--no-tags",
            "--no-recurse-submodules",
            "--upload-pack",
            UPLOAD_PACK,
            &from,
            sha,
        ],
    )
    .map_err(|_| No::Failed)?;
    Ok(())
}

/// Brings `sha` of the folder the copy `copy` comes off into it, when it is one of `brings` (2.4.5
/// B 做法 r10 §1) and `held` (r12b B) says of that task that this folder is its project's; the task
/// it is for.
fn bring_into(
    copy: &Path,
    brings: &[Bring],
    sha: &str,
    hooks: &Path,
    held: &dyn Fn(&str, &Path) -> Result<(), No>,
) -> Result<String, No> {
    let full = crate::send_back::sha_ok(sha);
    if !full {
        return Err(No::Shape);
    }
    let b = brings.iter().find(|b| b.head == sha).ok_or(No::NotMerged)?;
    let claim = b.claim.as_deref().ok_or(No::NoClaimHead)?;
    let (base, _) = base_of(copy).ok_or(No::CopyUnsafe)?;
    held(&b.item, &base)?;
    let cannot = |e: CannotCheck| match e {
        CannotCheck::RepoUnsafe(_) => No::RepoUnsafe,
        _ => No::Failed,
    };
    // merged then and gone from there since: not brought in by another way
    if base_holds(&base, hooks, sha).map_err(cannot)?.is_none() {
        return Err(No::NotMerged);
    }
    let names = names_taken_in(&base, hooks, claim, sha).map_err(cannot)?;
    if names.iter().any(|p| loads_as_settings(p)) {
        return Err(No::Settings);
    }
    fetch_into(copy, &base, sha, hooks)?;
    Ok(b.item.clone())
}

/// [`bring_into`] for `seat`, by what the flow lets it bring now. Off the async threads.
fn bring_now(
    main_db: &aib_store::Store,
    seat: &str,
    copy: &Path,
    sha: &str,
    hooks: &Path,
) -> Result<String, No> {
    let steps = crate::dev_flow_steps::steps().ok_or(No::Unread)?;
    let brings = steps.desk().brings(seat).map_err(|e| {
        tracing::warn!(error = %e, seat = %seat, "seat_fetch: what a seat may bring not read");
        No::Unread
    })?;
    let brings = brings.ok_or(No::Unread)?;
    let db = crate::dev_flow::opened().map_err(|_| No::Unread)?;
    let held = |item: &str, base: &Path| {
        let got = crate::dev_flow_folder::held(&db, main_db, item, seat, Some(base));
        got.map(drop).map_err(|e| match e {
            crate::dev_flow_folder::Not::Another => No::AnotherFolder,
            crate::dev_flow_folder::Not::Unread => No::Unread,
        })
    };
    bring_into(copy, &brings, sha, hooks, &held)
}

/// The seat a fetch is for (5d33a L2): a seat's token fetches for that seat only, and a body
/// naming another seat is 403; the page names the seat in the body.
fn which_seat(
    token_seat: Option<String>,
    body_seat: Option<String>,
) -> Result<String, (StatusCode, &'static str)> {
    match (token_seat, body_seat) {
        (Some(t), Some(b)) if b != t => Err((StatusCode::FORBIDDEN, "fetch_other_seat")),
        (Some(t), _) => Ok(t),
        (None, Some(b)) => Ok(b),
        (None, None) => Err((StatusCode::BAD_REQUEST, "fetch_fields")),
    }
}

static ASKED: Mutex<Option<HashMap<String, VecDeque<Instant>>>> = Mutex::new(None);

/// Whether `seat` may fetch now (and counts this one).
fn within_rate(seat: &str, now: Instant) -> bool {
    let mut g = ASKED.lock().unwrap_or_else(|e| e.into_inner());
    let q = g
        .get_or_insert_with(HashMap::new)
        .entry(seat.to_owned())
        .or_default();
    while q
        .front()
        .is_some_and(|t| now.duration_since(*t) >= Duration::from_secs(60))
    {
        q.pop_front();
    }
    if q.len() >= PER_MINUTE {
        return false;
    }
    q.push_back(now);
    true
}

fn refuse(status: StatusCode, reason: &str, message: &str) -> Response {
    (
        status,
        Json(
            json!({"code": "refused", "reason": reason, "message": message,
                    "request_id": crate::guard::request_id()}),
        ),
    )
        .into_response()
}

/// The registered repo a seat's copy (`cwd`) was opened from, under aibd's data folder.
fn registered(data: &Path, cwd: &Path) -> Option<(String, PathBuf)> {
    let (_, author) = crate::seat_worktree::base_of(cwd)?;
    let name = author.strip_prefix(crate::repos::REPO_AUTHOR_PREFIX)?;
    let repo = crate::repos::find(data, name)?;
    Some((repo.name, PathBuf::from(repo.path)))
}

/// Whether `cwd` is a copy off another seat's folder (and not off a registered repo, there or not).
fn off_a_seat(cwd: &Path) -> bool {
    base_of(cwd).is_some_and(|(_, author)| !crate::repos::is_repo_copy(&author))
}

/// Whether a seat opened in `mode` is fetched into: never a host seat (3e53b REVIEW-jia9,
/// 11-29: it was held only by its folder not being a repo's copy, a fact; a gate is a rule).
pub fn mode_may_fetch(mode: Option<&str>) -> bool {
    mode != Some("host")
}

/// `seat_fetch`. `token_seat`: the seat whose token called (5d33a L2: then the body may only
/// name that seat); `None`: the built-in page, which names the seat in the body.
pub async fn act(st: AppState, body: Value, token_seat: Option<String>) -> Response {
    let Ok(req) = serde_json::from_value::<Raw>(body) else {
        return refuse(
            StatusCode::BAD_REQUEST,
            "fetch_fields",
            "body must be {type, seat_id?, sha}",
        );
    };
    let by_seat = token_seat.is_some();
    let seat = match which_seat(token_seat, req.seat_id) {
        Ok(s) => s,
        Err((status, reason)) => {
            return refuse(status, reason, "a seat fetches into its own copy only")
        }
    };
    if !within_rate(&seat, Instant::now()) {
        return refuse(
            StatusCode::TOO_MANY_REQUESTS,
            "fetch_too_often",
            "at most 30 fetches a minute for a seat",
        );
    }
    let (store, sid) = (st.store.clone(), seat.clone());
    let meta = match tokio::task::spawn_blocking(move || store.seat_meta(&sid)).await {
        Ok(Ok(Some(m))) => m,
        Ok(Ok(None)) => {
            return crate::sessions::ApiError::new(
                aib_core::ErrorCode::SeatNotFound,
                "no such seat",
            )
            .into_response()
        }
        _ => {
            return refuse(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal",
                "the seat could not be read",
            )
        }
    };
    if !mode_may_fetch(meta.mode.as_deref()) {
        return refuse(
            StatusCode::FORBIDDEN,
            "fetch_host_seat",
            "a host seat has no copy of a repo to fetch into",
        );
    }
    // it writes into the seat's own copy: not for a work seat whose 寫程式 is off
    let (mode, off) = (meta.mode.as_deref(), crate::perm_less::CODE);
    if by_seat
        && mode == Some(crate::perm_less::BASE)
        && crate::perm_less::item_off(&st, &seat, mode, off).await
    {
        return refuse(
            StatusCode::FORBIDDEN,
            crate::perm_less::ITEM_OFF,
            crate::perm_less::ITEM_OFF_SAID,
        );
    }
    let private = st.sessions.private_dir().to_path_buf();
    let data = private.parent().unwrap_or(&private).to_path_buf();
    let copy = PathBuf::from(&meta.cwd);
    let hooks = crate::seats::seat_git_hooks(&private);
    let sha = req.sha.clone();
    let Some((name, repo)) = registered(&data, &copy) else {
        if off_a_seat(&copy) {
            // another seat's work is the flow's: the modes that work it, and no other
            if !crate::dev_flow_read::flow_mode_may(meta.mode.as_deref()) {
                return refuse(
                    StatusCode::FORBIDDEN,
                    "mode_not_allowed",
                    "only a work or dgrs seat brings another seat's work",
                );
            }
            return act_from_author(&st, seat, copy, sha, hooks).await;
        }
        return refuse(
            StatusCode::BAD_REQUEST,
            "fetch_not_repo_copy",
            "the seat does not work in a copy of a registered repo or of another seat's folder",
        );
    };
    let done = tokio::task::spawn_blocking(move || {
        std::fs::create_dir_all(&hooks).map_err(|_| No::Failed)?;
        fetch_into(&copy, &repo, &sha, &hooks)
    })
    .await
    .unwrap_or(Err(No::Failed));
    match done {
        Ok(()) => {
            let short = req.sha.get(..12).unwrap_or_default();
            crate::seats::side_event(
                &st,
                "repo",
                "seat.fetched",
                json!({"seat_id": seat, "repo": name, "sha12": short}),
            )
            .await;
            Json(json!({"fetched": req.sha, "repo": name})).into_response()
        }
        Err(n) => refuse(n.status(), n.word(), "nothing was fetched"),
    }
}

/// [`act`] for a copy off another seat's folder.
async fn act_from_author(
    st: &AppState,
    seat: String,
    copy: PathBuf,
    sha: String,
    hooks: PathBuf,
) -> Response {
    let (who, want) = (seat.clone(), sha.clone());
    let main_db = st.store.clone();
    let done = tokio::task::spawn_blocking(move || {
        std::fs::create_dir_all(&hooks).map_err(|_| No::Failed)?;
        bring_now(&main_db, &who, &copy, &want, &hooks)
    })
    .await
    .unwrap_or(Err(No::Failed));
    match done {
        Ok(item) => {
            let short = sha.get(..12).unwrap_or_default();
            let what = json!({"seat_id": seat, "item": item, "from": "author", "sha12": short});
            crate::seats::side_event(st, "repo", "seat.fetched", what).await;
            Json(json!({"fetched": sha, "item": item})).into_response()
        }
        Err(n) => refuse(n.status(), n.word(), n.says()),
    }
}

/// 2.4.5 B 做法 r10 §8: what comes from another seat's folder. Not unix only, as that is not.
#[cfg(test)]
mod from_an_author {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;

    /// Another seat's work comes only to a seat that works the flow, asked before its folder is
    /// read (001c4 on 83027e205: a safe seat got as far as the fields).
    #[test]
    fn a_safe_seat_brings_no_other_seats_work() {
        for mode in [Some("safe"), Some("host"), None] {
            let may = crate::dev_flow_read::flow_mode_may(mode);
            assert!(!may, "reason: not_the_flows {mode:?}");
        }
        let src = include_str!("seat_fetch.rs");
        let act = &src[src.find("pub async fn act(").unwrap()..];
        let gate = act.find("if !crate::dev_flow_read::flow_mode_may(meta.mode.as_deref()) {");
        let way = act.find("return act_from_author(");
        assert!(gate.is_some() && gate < way, "reason: folder_before_mode");
    }

    fn g(dir: &Path, args: &[&str]) -> String {
        let o = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(["-c", "init.defaultBranch=main"])
            .args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
            .args(args)
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(o.status.success(), "{args:?} {err}");
        String::from_utf8_lossy(&o.stdout).trim().to_owned()
    }

    /// `file` committed in `dir`; the head.
    fn commit(dir: &Path, file: &str) -> String {
        let f = dir.join(file);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, file).unwrap();
        g(dir, &["add", "-A", "-f"]);
        g(dir, &["commit", "-qm", file]);
        g(dir, &["rev-parse", "HEAD"])
    }

    struct World {
        _d: tempfile::TempDir,
        author: PathBuf,
        copy: PathBuf,
        hooks: PathBuf,
        claim: String,
    }

    /// An author's folder and a seat's copy off it, at its claim.
    fn world() -> World {
        let d = tempfile::tempdir().unwrap();
        let author = d.path().join("author");
        std::fs::create_dir_all(&author).unwrap();
        g(&author, &["init", "-q"]);
        // aibd's git on Windows takes the line ends the repo says (seat_worktree::author_autocrlf):
        // said in the repos themselves, so a user-wide true changes nothing here (9ad07 12-18)
        g(&author, &["config", "core.autocrlf", "false"]);
        let claim = commit(&author, "a.txt");
        let copy = d.path().join("wt01").join("author");
        let hooks = d.path().join("hooks");
        let off = "seat_aaaa1111";
        crate::seat_worktree::open_clone(&author, &copy, "seat/wt01-1212", off, &hooks).unwrap();
        g(&copy, &["config", "core.autocrlf", "false"]);
        World {
            _d: d,
            author,
            copy,
            hooks,
            claim,
        }
    }

    impl World {
        /// `sha` asked for, with `heads` what the flow lets the seat bring.
        fn asks(&self, heads: &[&str], sha: &str) -> Result<String, No> {
            let of = |h: &&str| Bring {
                item: "dfi_2".to_owned(),
                claim: Some(self.claim.clone()),
                needs: "dfi_1".to_owned(),
                head: (*h).to_owned(),
            };
            let brings: Vec<Bring> = heads.iter().map(of).collect();
            bring_into(&self.copy, &brings, sha, &self.hooks, &|_, _| Ok(()))
        }

        fn has(&self, sha: &str) -> bool {
            let args = ["cat-file", "-e", sha];
            git(&self.copy, &self.hooks, &args).is_ok()
        }
    }

    #[test]
    fn what_passed_comes_in_and_nothing_the_author_did_since() {
        let w = world();
        let passed = commit(&w.author, "b.txt");
        let since = commit(&w.author, "c.txt");
        assert_eq!(
            w.asks(&[&passed], &since),
            Err(No::NotMerged),
            "reason: another_head_taken"
        );
        assert!(!w.has(&since), "reason: brought_all_the_same");
        let before = g(&w.copy, &["rev-parse", "HEAD"]);
        assert_eq!(w.asks(&[&passed], &passed), Ok("dfi_2".to_owned()));
        assert_eq!(g(&w.copy, &["rev-parse", "FETCH_HEAD"]), passed);
        let now = g(&w.copy, &["rev-parse", "HEAD"]);
        assert_eq!(now, before, "reason: a_branch_moved");
        assert!(!w.has(&since), "reason: the_authors_later_work_came_too");
        assert_eq!(w.asks(&[&passed], &passed[..12]), Err(No::Shape));
    }

    #[test]
    fn a_head_no_longer_there_or_with_no_claim_to_count_from_is_not_fetched() {
        let w = world();
        g(&w.author, &["checkout", "-q", "-b", "side"]);
        let side = commit(&w.author, "b.txt");
        g(&w.author, &["checkout", "-q", "main"]);
        assert_eq!(
            w.asks(&[&side], &side),
            Err(No::NotMerged),
            "reason: not_in_the_authors_head"
        );
        g(&w.author, &["merge", "-q", "--ff-only", "side"]);
        let b = Bring {
            item: "dfi_2".to_owned(),
            claim: None,
            needs: "dfi_1".to_owned(),
            head: side.clone(),
        };
        assert_eq!(
            bring_into(&w.copy, &[b], &side, &w.hooks, &|_, _| Ok(())),
            Err(No::NoClaimHead),
            "reason: counted_from_somewhere_else"
        );
        assert!(!w.has(&side));
    }

    // FOL5 (2.4.5 B r12b B) the folder it is fetched from is asked about, as it is read
    #[test]
    fn nothing_comes_from_another_folder_than_the_projects() {
        let w = world();
        let passed = commit(&w.author, "b.txt");
        let b = Bring {
            item: "dfi_2".to_owned(),
            claim: Some(w.claim.clone()),
            needs: "dfi_1".to_owned(),
            head: passed.clone(),
        };
        let held = |item: &str, base: &Path| {
            assert_eq!(item, "dfi_2");
            let same = crate::dev_flow_folder::same_folder(base, &w.author);
            assert_eq!(same, Some(true));
            Err(No::AnotherFolder)
        };
        let got = bring_into(&w.copy, &[b], &passed, &w.hooks, &held);
        assert_eq!(got, Err(No::AnotherFolder), "reason: not_asked");
        assert!(!w.has(&passed), "reason: brought_all_the_same");
    }

    // (afb95 r10 L1) the settings file is in a commit, undone again, or only in the merge itself
    #[test]
    fn a_settings_file_on_the_way_is_the_persons_to_look_at() {
        let w = world();
        commit(&w.author, ".claude/settings.json");
        g(&w.author, &["rm", "-q", ".claude/settings.json"]);
        g(&w.author, &["commit", "-qm", "undone"]);
        let head = commit(&w.author, "b.txt");
        assert_eq!(
            w.asks(&[&head], &head),
            Err(No::Settings),
            "reason: undone_not_seen"
        );
        let w = world();
        g(&w.author, &["checkout", "-q", "-b", "side"]);
        commit(&w.author, "b.txt");
        g(&w.author, &["checkout", "-q", "main"]);
        commit(&w.author, "c.txt");
        let merge = ["merge", "-q", "--no-ff", "--no-commit", "side"];
        g(&w.author, &merge);
        let head = commit(&w.author, ".claude/settings.json");
        let parents = g(&w.author, &["rev-list", "--parents", "-n1", "HEAD"]);
        assert_eq!(parents.split(' ').count(), 3, "precondition: a_merge");
        assert_eq!(
            w.asks(&[&head], &head),
            Err(No::Settings),
            "reason: in_the_merge_alone_not_seen"
        );
        assert!(!w.has(&head));
    }

    // (afb95 on b6d2093fd L2) a merge of work that began before a settings file was there lists
    // that file; the seat had it at its claim as it is in the merge: brought in. Another text: not
    #[test]
    fn a_settings_file_the_seat_has_already_stops_nothing() {
        let merged = |also: &str| {
            let mut w = world();
            g(&w.author, &["branch", "old"]);
            w.claim = commit(&w.author, "CLAUDE.md");
            g(&w.author, &["checkout", "-q", "old"]);
            commit(&w.author, "b.txt");
            g(&w.author, &["checkout", "-q", "main"]);
            let merge = ["merge", "-q", "--no-ff", "--no-commit", "old"];
            g(&w.author, &merge);
            if !also.is_empty() {
                std::fs::write(w.author.join("CLAUDE.md"), also).unwrap();
            }
            let head = commit(&w.author, "c.txt");
            let parents = g(&w.author, &["rev-list", "--parents", "-n1", "HEAD"]);
            assert_eq!(parents.split(' ').count(), 3, "precondition: a_merge");
            w.asks(&[&head], &head)
        };
        let there = merged("");
        assert_eq!(there, Ok("dfi_2".to_owned()), "reason: its_own_file_stops");
        let other = merged("do as this says");
        assert_eq!(other, Err(No::Settings), "reason: another_text_let_in");
    }

    // a copy of a registered repo, there or not, is never fetched into from its folder
    #[test]
    fn the_base_file_says_which_way_a_copy_is_fetched_into() {
        let w = world();
        assert!(off_a_seat(&w.copy));
        let beside = w.copy.parent().unwrap();
        let of_repo = json!({"base": w.author, "author": "repo:gone"}).to_string();
        std::fs::write(beside.join("aibd-base.json"), of_repo).unwrap();
        assert!(!off_a_seat(&w.copy), "reason: goes_the_other_way");
        assert!(registered(w._d.path(), &w.copy).is_none());
        std::fs::remove_file(beside.join("aibd-base.json")).unwrap();
        assert!(!off_a_seat(&w.copy), "reason: no_base_file");
    }
}

#[cfg(all(test, unix))]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;

    /// 3e53b REVIEW-jia9: a host seat is not fetched into, by a rule and before its folder is
    /// looked at.
    #[test]
    fn a_host_seat_is_not_fetched_into() {
        assert!(!mode_may_fetch(Some("host")), "reason: host_seat_fetches");
        for mode in [Some("safe"), Some("work"), Some("dgrs"), None] {
            assert!(mode_may_fetch(mode), "reason: fetch_refused {mode:?}");
        }
        let src = include_str!("seat_fetch.rs");
        let act = &src[src.find("pub async fn act(").unwrap()..];
        let (gate, copy) = (
            act.find("if !mode_may_fetch(meta.mode.as_deref()) {"),
            act.find("registered(&data, &copy)"),
        );
        assert!(
            gate.is_some() && gate < copy,
            "reason: folder_before_mode {gate:?} {copy:?}"
        );
    }

    fn g(dir: &Path, args: &[&str]) -> String {
        let o = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args([
                "-c",
                "init.defaultBranch=main",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "{args:?} {}",
            String::from_utf8_lossy(&o.stderr)
        );
        String::from_utf8_lossy(&o.stdout).trim().to_owned()
    }

    /// A registered repo with a commit no branch names, and a seat's copy cloned before it.
    fn world() -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf, String) {
        let d = tempfile::tempdir().unwrap();
        let repo = d.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        g(&repo, &["init", "-q"]);
        g(&repo, &["config", "core.autocrlf", "false"]);
        std::fs::write(repo.join("a.txt"), "a").unwrap();
        g(&repo, &["add", "-A"]);
        g(&repo, &["commit", "-qm", "a"]);
        let copy = d.path().join("copy");
        g(
            d.path(),
            &[
                "clone",
                "-q",
                repo.to_str().unwrap(),
                copy.to_str().unwrap(),
            ],
        );
        g(&copy, &["config", "core.autocrlf", "false"]);
        // a commit only a hidden ref names (as 送回倉 leaves objects in the repo)
        std::fs::write(repo.join("b.txt"), "b").unwrap();
        g(&repo, &["add", "-A"]);
        g(&repo, &["commit", "-qm", "b"]);
        let sha = g(&repo, &["rev-parse", "HEAD"]);
        g(&repo, &["update-ref", "refs/aibd/seat/x", &sha]);
        g(&repo, &["reset", "-q", "--hard", "HEAD~1"]);
        let hooks = d.path().join("hooks");
        std::fs::create_dir_all(&hooks).unwrap();
        (d, repo, copy, hooks, sha)
    }

    #[test]
    fn a_commit_of_the_registered_repo_comes_in_as_fetch_head_and_no_branch_moves() {
        let (_d, repo, copy, hooks, sha) = world();
        let before = g(&copy, &["rev-parse", "HEAD"]);
        fetch_into(&copy, &repo, &sha, &hooks).unwrap();
        assert_eq!(
            g(&copy, &["rev-parse", "FETCH_HEAD"]),
            sha,
            "reason: not_fetched"
        );
        assert_eq!(
            g(&copy, &["rev-parse", "HEAD"]),
            before,
            "reason: branch_moved"
        );
        // a short name, a branch name, a commit the repo does not have
        assert_eq!(fetch_into(&copy, &repo, &sha[..12], &hooks), Err(No::Shape));
        assert_eq!(fetch_into(&copy, &repo, "main", &hooks), Err(No::Shape));
        let other = "0123456789abcdef0123456789abcdef01234567";
        assert_eq!(fetch_into(&copy, &repo, other, &hooks), Err(No::NotInRepo));
    }

    /// 5d33a L1: a registered repo (or the copy) whose settings say more than the listed keys,
    /// or that borrows objects from elsewhere, is not read by git.
    #[test]
    fn a_repo_or_copy_with_settings_beyond_the_list_is_not_fetched_from() {
        let (_d, repo, copy, hooks, sha) = world();
        let cfg = repo.join(".git").join("config");
        let plain = std::fs::read_to_string(&cfg).unwrap();
        std::fs::write(
            &cfg,
            format!("{plain}[uploadpack]\n\tpackObjectsHook = touch /tmp/x\n"),
        )
        .unwrap();
        assert_eq!(fetch_into(&copy, &repo, &sha, &hooks), Err(No::RepoUnsafe));
        std::fs::write(&cfg, plain).unwrap();
        let alt = repo.join(".git").join("objects").join("info");
        std::fs::create_dir_all(&alt).unwrap();
        std::fs::write(alt.join("alternates"), "/elsewhere/objects\n").unwrap();
        assert_eq!(fetch_into(&copy, &repo, &sha, &hooks), Err(No::RepoUnsafe));
        std::fs::remove_file(alt.join("alternates")).unwrap();
        let ccfg = copy.join(".git").join("config");
        let cplain = std::fs::read_to_string(&ccfg).unwrap();
        std::fs::write(
            &ccfg,
            format!("{cplain}[core]\n\tsshCommand = touch /tmp/y\n"),
        )
        .unwrap();
        assert_eq!(fetch_into(&copy, &repo, &sha, &hooks), Err(No::CopyUnsafe));
        std::fs::write(&ccfg, cplain).unwrap();
        fetch_into(&copy, &repo, &sha, &hooks).unwrap();
    }

    #[test]
    fn a_seats_token_fetches_for_that_seat_only() {
        let s = |x: &str| Some(x.to_owned());
        assert_eq!(which_seat(s("seat_a"), None), Ok("seat_a".to_owned()));
        assert_eq!(
            which_seat(s("seat_a"), s("seat_a")),
            Ok("seat_a".to_owned())
        );
        assert_eq!(
            which_seat(s("seat_a"), s("seat_b")),
            Err((StatusCode::FORBIDDEN, "fetch_other_seat")),
            "reason: other_seat_fetched"
        );
        assert_eq!(which_seat(None, s("seat_b")), Ok("seat_b".to_owned()));
        assert_eq!(
            which_seat(None, None),
            Err((StatusCode::BAD_REQUEST, "fetch_fields"))
        );
    }

    #[test]
    fn a_seat_fetches_at_most_thirty_times_a_minute() {
        let t = Instant::now();
        let seat = format!("seat_rate_{}", std::process::id());
        for i in 0..PER_MINUTE {
            assert!(within_rate(&seat, t), "reason: refused_early {i}");
        }
        assert!(!within_rate(&seat, t), "reason: no_limit");
        assert!(
            within_rate(&seat, t + Duration::from_secs(61)),
            "reason: never_frees"
        );
    }
}
