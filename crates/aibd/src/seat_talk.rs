//! 重開 with a choice (Andy 12-22: 全新開 or 接回舊席): a stopped seat started on a new
//! conversation of its own, or on the one it left last. The same seat either way: its id, folder,
//! permission, persona and brain stay.
//!
//! - **New** ([`anew`]): the persona as its card is now is what the conversation begins with. What was
//!   said before is not brought along and not deleted: the conversation left is remembered
//!   ([`crate::seat_persona::Record::past`]).
//! - **Back** ([`back`]): claude only (the other brands' starts are new conversations anyway), and
//!   only what claude still has: one nothing was said in is passed over (claude keeps no file of
//!   it). None there, or not known which, it is refused with which of the two and nothing
//!   changes, never a new one in its place.
//!
//! Asked only through `seat_restart` ([`crate::seat_input`]), behind the same gates as a plain one:
//! the built-in page, no carried pairing, the owner's window for a dgrs seat. Unlike 清對話 there is
//! no handoff to have first: the person chose it, and can go back.
//!
//! PENDING SECURITY REVIEW, not final.

use crate::api::AppState;
use crate::revive::{hold, restart_held, start_fresh, NotRestarted, Skip};
use serde_json::{json, Value};

/// What `talk` of a `seat_restart` asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Talk {
    /// Not said: as a restart always was (claude goes on with its conversation).
    AsItWas,
    New,
    Back,
}

/// `talk` of the body; `None`: a word aibd does not know (refused, never read as another).
pub fn asked(body: &Value) -> Option<Talk> {
    match body.get("talk") {
        None => Some(Talk::AsItWas),
        Some(Value::String(s)) if s == "new" => Some(Talk::New),
        Some(Value::String(s)) if s == "back" => Some(Talk::Back),
        Some(_) => None,
    }
}

const RUNNING: NotRestarted = NotRestarted::Running;

fn refused(why: &'static str) -> NotRestarted {
    NotRestarted::Skip(Skip::Refused(why))
}

/// Put `new` in the place of the conversation the seat keeps (`old`). `false`: not written.
async fn swap(st: &AppState, seat_id: &str, old: Option<String>, new: String) -> bool {
    let (store, id) = (st.store.clone(), seat_id.to_owned());
    tokio::task::spawn_blocking(move || {
        let ev = crate::sessions::new_id("ev_").ok()?;
        let at = crate::sessions::now_rfc3339();
        store
            .swap_resume_id(&id, old.as_deref(), &new, &ev, &at)
            .ok()
    })
    .await
    .ok()
    .flatten()
    .unwrap_or(false)
}

/// The conversation just left can be gone back to, also one from before they were remembered.
async fn remember(st: &AppState, meta: &aib_store::SeatMeta) {
    if meta.provider != "claude" {
        return;
    }
    let (dir, meta) = (st.sessions.private_dir().to_path_buf(), meta.clone());
    let _ = tokio::task::spawn_blocking(move || {
        if let Some(conv) = &meta.resume_id {
            let at = crate::sessions::now_rfc3339();
            crate::seat_persona::left(&dir, &meta.seat_id, conv, &at);
        }
        let files = Files::of(&crate::seats::claude_folders(), &meta.cwd);
        crate::seat_persona::make_room(&dir, &meta.seat_id, |c| files.last_written(c).is_some());
    })
    .await;
}

/// Where claude keeps what was said in one seat's folder, in every account's folder.
pub struct Files(Vec<std::path::PathBuf>);

impl Files {
    pub fn of(folders: &[std::path::PathBuf], cwd: &str) -> Self {
        let mut v: Vec<_> = folders
            .iter()
            .map(|c| crate::revive::claude_dir_for(c, cwd))
            .collect();
        v.dedup();
        Self(v)
    }

    /// When conversation `conv` was last written; none: claude does not have it.
    pub fn last_written(&self, conv: &str) -> Option<std::time::SystemTime> {
        if !aib_seatopen::uuid_shape(conv) {
            return None;
        }
        let name = format!("{conv}.jsonl");
        self.0
            .iter()
            .filter_map(|d| std::fs::metadata(d.join(&name)).ok())
            .filter(std::fs::Metadata::is_file)
            .map(|m| m.modified().unwrap_or(std::time::UNIX_EPOCH))
            .max()
    }
}

async fn meta_of(st: &AppState, seat_id: &str) -> Result<aib_store::SeatMeta, NotRestarted> {
    let (store, id) = (st.store.clone(), seat_id.to_owned());
    match tokio::task::spawn_blocking(move || store.seat_meta(&id)).await {
        Ok(Ok(Some(m))) => Ok(m),
        Ok(Ok(None)) => Err(NotRestarted::Unknown),
        _ => Err(NotRestarted::Unread),
    }
}

/// Start a stopped seat on a new conversation; its session id, and whether the seat keeps the
/// new conversation (its next start goes on in it, not in the old one).
pub async fn anew(st: &AppState, seat_id: &str, by: Value) -> Result<(String, bool), NotRestarted> {
    let _held = hold(seat_id).ok_or(RUNNING)?;
    let was = meta_of(st, seat_id).await?;
    let conv = crate::seats::new_uuid().map_err(|_| NotRestarted::Unread)?;
    // refused here: nothing was changed, and the seat still keeps the one it had
    let session = start_fresh(st, seat_id, conv.clone()).await?;
    // not swapped: it runs, and its next start picks the old one up again
    let kept = swap(st, seat_id, was.resume_id.clone(), conv).await;
    remember(st, &was).await;
    // the person called it back, as with a plain restart
    crate::dev_flow_resume::called_back(st, seat_id).await;
    // a restart as any other to who reads the journal (a card of a failed one goes)
    crate::seats::side_event(
        st,
        "rejoin",
        "seat.restarted",
        json!({"seat_id": seat_id, "session_id": session, "by": by, "talk": "new", "kept": kept}),
    )
    .await;
    Ok((session, kept))
}

/// The conversation left last that claude still has, in any folder a seat may use.
fn left_last(dir: &std::path::Path, seat_id: &str, cwd: &str) -> Result<String, &'static str> {
    let past = crate::seat_persona::read_checked(dir, seat_id)
        .map_err(|_| "conversations_unreadable")?
        .map(|r| r.past)
        .filter(|p| !p.is_empty())
        .ok_or("no_conversation_to_go_back_to")?;
    let files = Files::of(&crate::seats::claude_folders(), cwd);
    past.into_iter()
        .map(|b| b.conv)
        .find(|c| files.last_written(c).is_some())
        .ok_or("conversation_gone")
}

/// Start a stopped claude seat on the conversation it left last; its session id.
pub async fn back(st: &AppState, seat_id: &str, by: Value) -> Result<String, NotRestarted> {
    let _held = hold(seat_id).ok_or(RUNNING)?;
    let runs =
        st.sessions.list().iter().any(|s| {
            s.seat_id.as_deref() == Some(seat_id) && matches!(s.state, "running" | "pending")
        });
    if runs {
        return Err(RUNNING);
    }
    let meta = meta_of(st, seat_id).await?;
    if meta.provider != "claude" {
        return Err(refused("brand_begins_anew"));
    }
    let (dir, id) = (st.sessions.private_dir().to_path_buf(), seat_id.to_owned());
    let cwd = meta.cwd.clone();
    let conv = tokio::task::spawn_blocking(move || left_last(&dir, &id, &cwd))
        .await
        .map_err(|_| NotRestarted::Unread)?
        .map_err(refused)?;
    let was = meta.resume_id.clone();
    if !swap(st, seat_id, was.clone(), conv.clone()).await {
        return Err(refused("conversation_not_kept"));
    }
    match restart_held(st, seat_id, by).await {
        Ok(session) => {
            remember(st, &meta).await;
            Ok(session)
        }
        Err(e) => {
            // not started: the seat keeps the conversation it had
            if let Some(was) = was {
                swap(st, seat_id, Some(conv), was).await;
            }
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_aibd_does_not_know_is_not_another() {
        for (body, want) in [
            (json!({}), Some(Talk::AsItWas)),
            (json!({"talk": "new"}), Some(Talk::New)),
            (json!({"talk": "back"}), Some(Talk::Back)),
            (json!({"talk": "New"}), None),
            (json!({"talk": null}), None),
            (json!({"talk": true}), None),
        ] {
            assert_eq!(asked(&body), want, "reason: talk {body}");
        }
    }
}
