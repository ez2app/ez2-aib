//! A bot's health check (shared bot core plan §4, batch 4; 1.x `aib bot ping`): the five
//! steps of [`Step`] in order, and the first one that does not pass says in plain words where it
//! is stuck.
//!
//! 1. [`Step::Settings`]: what the bot needs is set (the mailbox repository and pull request, or
//!    the bot's API key).
//! 2. [`Step::Credentials`]: the token or key is taken (GitHub is asked with the very token
//!    whether it sees the mailbox repository and may write to it).
//! 3. [`Step::Send`]: a letter went out.
//! 4. [`Step::Seen`]: the other side has it (the bot's 👀, the letter read).
//! 5. [`Step::Reply`]: a reply came back.
//!
//! Steps 3 to 5 are read from what the transport already did (the mailbox's state file), so a
//! check sends nothing and costs nothing; a fresh test letter is the queue's to send. In a
//! [`Health`], `ok: None` with a reason is "not yet" (a letter not read yet: nothing is wrong so
//! far), and `ok: None` with none is "not reached" (an earlier step did not pass).

use std::path::Path;

use serde_json::{json, Value};

use super::caps::Cap;
use super::transport::{Health, Step, StepResult};

/// What the page calls a step.
pub fn title(step: Step) -> &'static str {
    match step {
        Step::Settings => "設定在不在",
        Step::Credentials => "金鑰或授權有效",
        Step::Send => "信寄得出去",
        Step::Seen => "對方收到了（👀 或已讀）",
        Step::Reply => "回覆回來了",
    }
}

/// How one step came out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Pass,
    /// Not passed: the reason word ([`say`] puts it in plain words).
    Fail(&'static str),
    /// Not yet: nothing is wrong so far, it has to wait (a letter not read yet).
    Wait(&'static str),
    /// An earlier step did not pass.
    NotRun,
}

impl Outcome {
    fn result(self, step: Step) -> StepResult {
        let (ok, why) = match self {
            Outcome::Pass => (Some(true), None),
            Outcome::Fail(r) => (Some(false), Some(r.to_owned())),
            Outcome::Wait(r) => (None, Some(r.to_owned())),
            Outcome::NotRun => (None, None),
        };
        StepResult { step, ok, why }
    }
}

/// A reason word in plain words, for the page.
pub fn say(reason: &str) -> &'static str {
    match reason {
        "mailbox_not_set" => "還沒填信箱 repo 和 PR 號碼",
        "mailbox_settings_unreadable" => "信箱設定檔讀不懂，請重新設定",
        "no_token" => "這台還沒有 GitHub 通行碼",
        "mailbox_no_authors" => "信箱設定還沒填允許回信的 GitHub 帳號（authors，填 bot 回信用的帳號）；填好之前不送信、也不收回信",
        "repo_not_private" => "信箱 repo 不是私人 repo，信件內容別人看得到，所以不送信、也不收信；請把它改成私人",
        "key_missing" => "還沒存這家的 API 金鑰",
        "key_file_too_open" => "金鑰檔別人也讀得到，所以沒讀；請改成只有你能讀，或重存一次",
        "key_unreadable" => "存著的金鑰讀不懂，請重存一次",
        "not_wired" => "這家還沒接上，之後的批次才會開",
        "token" => "GitHub 不收這張通行碼，可能過期或被撤銷了",
        "access" => "通行碼沒勾到信箱 repo",
        "no_write" => "通行碼看得到信箱 repo，但不能留言",
        "unreachable" => "連不上 GitHub（網路或 GitHub 暫時有狀況），不是通行碼的問題",
        "auth_later" => "金鑰已存；實際打一次 API 要等這家的送法接上",
        "api_not_set" => "還沒設定這家的網址和模型",
        "key_refused" => "對方不接受這把金鑰，可能打錯、過期或被停用",
        "busy" => "對方忙線或暫時故障，金鑰本身沒問題，稍後再測",
        "refused" => "對方拒絕了這次檢查，多半是網址設錯",
        "no_answer" => "連不上對方（網路，或網址設錯）",
        "api_reply_in_chat" => "金鑰有效；送一句話給這一席，回覆就會出現在對話裡",
        "never_sent" => "還沒寄過信；開一席或送一句話後再測",
        "not_seen" => "信寄出了，對方還沒標 👀（通常 1 分鐘內）",
        "seen_late" => "信寄出很久了，對方一直沒標 👀，它可能沒在讀信箱",
        "no_reply" => "對方讀了，還在等回覆",
        "reply_late" => "對方讀了很久都沒回",
        "state_unreadable" => "信箱的狀態檔讀不懂",
        // the Codex desktop transport's own words (batch 8)
        other => super::transport_codex::say(other),
    }
}

/// The five steps, run in order: settings, then credentials (never asked without settings),
/// then what the traffic says; after the first that does not pass the rest are not reached.
pub fn chain(
    settings: Outcome,
    credentials: impl FnOnce() -> Outcome,
    traffic: impl FnOnce() -> [Outcome; 3],
) -> Health {
    let mut out = [Outcome::NotRun; 5];
    out[0] = settings;
    if out[0] == Outcome::Pass {
        out[1] = credentials();
    }
    if out[1] == Outcome::Pass {
        for (i, o) in traffic().into_iter().enumerate() {
            out[2 + i] = o;
            if o != Outcome::Pass {
                break;
            }
        }
    }
    Health {
        steps: Step::ALL
            .iter()
            .zip(out)
            .map(|(s, o)| o.result(*s))
            .collect(),
    }
}

/// The first step that is not passed: failed, or waiting.
pub fn stuck(h: &Health) -> Option<&StepResult> {
    h.steps.iter().find(|s| s.ok != Some(true))
}

/// The page's answer: each step with its state and words, and one line on the whole.
pub fn report(bot: &str, h: &Health) -> Value {
    let steps: Vec<Value> = h
        .steps
        .iter()
        .map(|s| {
            let state = match (s.ok, &s.why) {
                (Some(true), _) => "pass",
                (Some(false), _) => "fail",
                (None, Some(_)) => "wait",
                (None, None) => "not_run",
            };
            let words = match (s.ok, &s.why) {
                (Some(true), _) => "過了",
                (_, Some(r)) => say(r),
                (_, None) => "前一段沒過，這段沒測",
            };
            json!({"step": s.step.word(), "title": title(s.step), "state": state,
                "reason": s.why, "say": words})
        })
        .collect();
    let line = match stuck(h) {
        None => "五段都過了".to_owned(),
        Some(s) => {
            let why = s.why.as_deref().map_or("沒過（原因不明）", say);
            if s.ok.is_none() {
                format!("目前在「{}」等：{why}", title(s.step))
            } else {
                format!("卡在「{}」：{why}", title(s.step))
            }
        }
    };
    json!({"bot": bot, "ok": stuck(h).is_none(), "steps": steps, "line": line})
}

/// Steps 3 to 5 of a mailbox bot from its state at `now` (unix seconds): the newest letter still
/// open says whether it was seen and answered; with none open, letters out and replies in say it.
pub fn mailbox_traffic(st: &crate::duet_mailbox::State, cap: &Cap, now: i64) -> [Outcome; 3] {
    use Outcome::{Fail, Pass, Wait};
    let newest = st.rows.values().filter(|r| r.at > 0).max_by_key(|r| r.at);
    match newest {
        None if st.tally.letters_out == 0 && st.posted.is_empty() => {
            [Wait("never_sent"), Outcome::NotRun, Outcome::NotRun]
        }
        None => {
            if st.tally.replies_in > 0 || !st.woke.is_empty() {
                [Pass, Pass, Pass]
            } else {
                // posted, nothing open is known to be read, and nothing came back yet
                [Pass, Wait("not_seen"), Outcome::NotRun]
            }
        }
        Some(r) => {
            let age = now.saturating_sub(r.at);
            if !r.read {
                let o = if age > i64::try_from(cap.stale_secs).unwrap_or(i64::MAX) {
                    Fail("seen_late")
                } else {
                    Wait("not_seen")
                };
                [Pass, o, Outcome::NotRun]
            } else if age > i64::try_from(cap.reply_secs).unwrap_or(i64::MAX) {
                [Pass, Pass, Fail("reply_late")]
            } else {
                [Pass, Pass, Wait("no_reply")]
            }
        }
    }
}

/// Whether GitHub's answer about the mailbox repository says it is private (anything else,
/// an unread answer included, is not).
pub fn said_private(answer: &Result<(u16, Vec<u8>), &'static str>) -> bool {
    let Ok((200, body)) = answer else {
        return false;
    };
    serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .is_some_and(|v| v["private"].as_bool() == Some(true))
}

/// GitHub's answer to "may this token write to the mailbox repository" as a step 2 outcome.
pub fn github_auth(status: Result<(u16, Vec<u8>), &'static str>) -> Outcome {
    match status {
        Err(_) => Outcome::Fail("unreachable"),
        Ok((s, answer)) => match crate::pr_api::can_push(s, &answer) {
            Ok(()) => Outcome::Pass,
            Err(crate::pr_api::GH_REFUSED) => Outcome::Fail("token"),
            Err(crate::pr_api::GH_NOT_SELECTED) => Outcome::Fail("access"),
            Err(crate::pr_api::GH_NO_WRITE) => Outcome::Fail("no_write"),
            Err(_) => Outcome::Fail("unreachable"),
        },
    }
}

/// The Claude Duet seat's check: its mailbox settings, the token asked of GitHub through
/// `wire`, and the traffic in the mailbox's state at `now`.
pub fn duet(data_dir: &Path, wire: &dyn crate::pr_api::Wire, now: i64) -> Health {
    let settings = crate::duet_mailbox::Settings::load(data_dir);
    let set = match &settings {
        // Andy 12-22: no login named, nothing goes and no reply counts
        Ok(Some(s)) if s.authors.is_empty() => Outcome::Fail(crate::duet_mailbox::NO_AUTHORS),
        Ok(Some(_)) => Outcome::Pass,
        Ok(None) => Outcome::Fail("mailbox_not_set"),
        Err(_) => Outcome::Fail("mailbox_settings_unreadable"),
    };
    chain(
        set,
        || {
            let Ok(Some(s)) = &settings else {
                return Outcome::NotRun;
            };
            match super::accounts::github_token(s) {
                None => Outcome::Fail("no_token"),
                Some(t) => {
                    let answer = wire.send(&crate::pr_api::repo_request(&s.repo), &t);
                    match github_auth(answer.clone()) {
                        Outcome::Pass if !said_private(&answer) => {
                            Outcome::Fail(crate::bot::sync::NOT_PRIVATE)
                        }
                        other => other,
                    }
                }
            }
        },
        || {
            let Some(cap) = crate::bot::of(crate::bot::DUET) else {
                return [Outcome::NotRun; 3];
            };
            match crate::duet_mailbox::State::load(data_dir) {
                Ok(st) => mailbox_traffic(&st, cap, now),
                Err(_) => [
                    Outcome::Fail("state_unreadable"),
                    Outcome::NotRun,
                    Outcome::NotRun,
                ],
            }
        },
    )
}

/// An API bot's check (batch 5): its key kept and readable and its address and model set; then
/// the API is asked with the key for its model list ([`crate::bot::transport_api::models_check`]),
/// which costs nothing and sends no letter. A good answer means the service took the key and
/// answered: sent and seen pass, and the reply shows in the conversation the first time a line
/// is sent.
pub fn api(
    store: &dyn super::accounts::KeyStore,
    cap: &Cap,
    data_dir: &Path,
    wire: &dyn super::transport_api::Wire,
) -> Health {
    let slot = super::accounts::api_slot(cap.id);
    let mut set = match &slot {
        None => Outcome::Fail("not_wired"),
        Some(slot) => match super::accounts::key_word(store, slot) {
            "key_set" => Outcome::Pass,
            "no_key" => Outcome::Fail("key_missing"),
            "key_file_too_open" => Outcome::Fail("key_file_too_open"),
            _ => Outcome::Fail("key_unreadable"),
        },
    };
    let settings = super::transport_api::Settings::load(data_dir, cap.id)
        .ok()
        .flatten();
    if set == Outcome::Pass && settings.is_none() {
        set = Outcome::Fail("api_not_set");
    }
    let mut asked = None;
    let mut credentials = || {
        let (Some(slot), Some(s)) = (&slot, &settings) else {
            return Outcome::Fail("api_not_set");
        };
        let Ok(key) = store.read(slot) else {
            return Outcome::Fail("key_unreadable");
        };
        let r = super::transport_api::models_check(s, key, wire);
        asked = Some(r);
        match r {
            Ok(()) | Err("busy") | Err("refused") | Err("no_answer") => Outcome::Pass,
            Err(_) => Outcome::Fail("key_refused"),
        }
    };
    let cred = if set == Outcome::Pass {
        credentials()
    } else {
        Outcome::NotRun
    };
    chain(
        set,
        || cred,
        || match asked {
            Some(Ok(())) => [
                Outcome::Pass,
                Outcome::Pass,
                Outcome::Wait("api_reply_in_chat"),
            ],
            Some(Err(why)) => [Outcome::Fail(why), Outcome::NotRun, Outcome::NotRun],
            None => [Outcome::NotRun; 3],
        },
    )
}

/// A bot's check by its row: the mailbox for Claude Duet, the key for an API bot, and "not
/// wired yet" for the rest.
pub fn of_bot(
    cap: &Cap,
    data_dir: &Path,
    store: &dyn super::accounts::KeyStore,
    wire: &dyn crate::pr_api::Wire,
    now: i64,
) -> Health {
    match cap.via {
        crate::bot::Via::GithubMailbox => duet(data_dir, wire, now),
        crate::bot::Via::Api => api(store, cap, data_dir, &super::transport_api::system_wire()),
        crate::bot::Via::CodexDesktop if !crate::bot::is_bot(cap.id) => chain(
            Outcome::Fail("not_wired"),
            || Outcome::NotRun,
            || [Outcome::NotRun; 3],
        ),
        crate::bot::Via::CodexDesktop => match crate::bot::of(cap.id) {
            Some(c) => super::codex_pass::health(c, data_dir, now),
            None => Health::untried(),
        },
        // 「本機資料夾」 (Muse): not carried until its spec file says the letter's fields
        crate::bot::Via::LocalFolder => chain(
            Outcome::Fail("not_wired"),
            || Outcome::NotRun,
            || [Outcome::NotRun; 3],
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot::accounts::{api_slot, key_dir, FileStore, Key, KeyStore};
    use crate::duet_mailbox::{RowRef, State};

    const PASS3: [Outcome; 3] = [Outcome::Pass; 3];

    type Answer = Result<(u16, Vec<u8>), crate::bot::transport_api::Failure>;

    /// An API wire that answers from a list and keeps the last config (never the network).
    struct ModelsWire(std::sync::Mutex<Vec<Answer>>);

    static LAST: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());

    impl crate::bot::transport_api::Wire for ModelsWire {
        fn post(&self, cfg: &[u8]) -> Answer {
            *LAST.lock().unwrap() = cfg.to_vec();
            self.0.lock().unwrap().remove(0)
        }
    }

    fn wire_seen(_: &ModelsWire) -> Vec<u8> {
        LAST.lock().unwrap().clone()
    }

    fn states(h: &Health) -> Vec<(Option<bool>, Option<&str>)> {
        h.steps.iter().map(|s| (s.ok, s.why.as_deref())).collect()
    }

    #[test]
    fn the_first_step_that_does_not_pass_stops_the_rest() {
        let mut asked = false;
        let h = chain(
            Outcome::Fail("mailbox_not_set"),
            || {
                asked = true;
                Outcome::Pass
            },
            || PASS3,
        );
        assert!(!asked, "no credentials are asked without settings");
        assert_eq!(h.steps.len(), 5);
        assert_eq!(h.stuck_at().map(|s| s.step), Some(Step::Settings));
        assert!(h.steps[1..]
            .iter()
            .all(|s| s.ok.is_none() && s.why.is_none()));
        let h = chain(Outcome::Pass, || Outcome::Fail("token"), || PASS3);
        assert_eq!(h.stuck_at().map(|s| s.step), Some(Step::Credentials));
        let h = chain(
            Outcome::Pass,
            || Outcome::Pass,
            || [Outcome::Pass, Outcome::Wait("not_seen"), Outcome::Pass],
        );
        assert_eq!(
            states(&h)[2..],
            [(Some(true), None), (None, Some("not_seen")), (None, None)]
        );
        assert!(h.stuck_at().is_none(), "waiting is not failing");
        assert_eq!(stuck(&h).map(|s| s.step), Some(Step::Seen));
        assert!(stuck(&chain(Outcome::Pass, || Outcome::Pass, || PASS3)).is_none());
    }

    #[test]
    fn the_report_says_where_it_is_stuck_in_plain_words() {
        let h = chain(Outcome::Pass, || Outcome::Fail("access"), || PASS3);
        let r = report("claudebot", &h);
        assert_eq!(r["ok"], false);
        assert_eq!(r["steps"][0]["state"], "pass");
        assert_eq!(r["steps"][1]["state"], "fail");
        assert_eq!(r["steps"][1]["step"], "credentials");
        assert_eq!(r["steps"][2]["state"], "not_run");
        assert_eq!(r["line"], "卡在「金鑰或授權有效」：通行碼沒勾到信箱 repo");
        let h = chain(
            Outcome::Pass,
            || Outcome::Pass,
            || [Outcome::Pass, Outcome::Wait("not_seen"), Outcome::NotRun],
        );
        let r = report("claudebot", &h);
        assert_eq!(r["steps"][3]["state"], "wait");
        assert!(r["line"]
            .as_str()
            .unwrap()
            .starts_with("目前在「對方收到了"));
        let all = chain(Outcome::Pass, || Outcome::Pass, || PASS3);
        assert_eq!(report("x", &all)["line"], "五段都過了");
        assert_eq!(report("x", &all)["ok"], true);
    }

    #[test]
    fn every_reason_has_its_own_words() {
        for r in [
            "mailbox_not_set",
            "mailbox_settings_unreadable",
            "no_token",
            "key_missing",
            "key_file_too_open",
            "key_unreadable",
            "not_wired",
            "token",
            "access",
            "no_write",
            "unreachable",
            "auth_later",
            "never_sent",
            "not_seen",
            "seen_late",
            "no_reply",
            "reply_late",
            "state_unreadable",
        ] {
            assert_ne!(say(r), say("?"), "{r}");
        }
    }

    fn cap() -> &'static Cap {
        crate::bot::of(crate::bot::DUET).unwrap()
    }

    fn row(at: i64, read: bool) -> RowRef {
        RowRef {
            seat: "a1b2c".into(),
            at,
            read,
            ..RowRef::default()
        }
    }

    #[test]
    fn the_mailbox_traffic_is_read_from_its_state() {
        let now = 1_000_000;
        let mut st = State::default();
        assert_eq!(
            mailbox_traffic(&st, cap(), now)[0],
            Outcome::Wait("never_sent")
        );
        st.tally.letters_out = 1;
        st.rows.insert("q_1".into(), row(now - 30, false));
        assert_eq!(
            mailbox_traffic(&st, cap(), now)[1],
            Outcome::Wait("not_seen")
        );
        st.rows.insert("q_1".into(), row(now - 10_000, false));
        assert_eq!(
            mailbox_traffic(&st, cap(), now)[1],
            Outcome::Fail("seen_late")
        );
        st.rows.insert("q_1".into(), row(now - 30, true));
        assert_eq!(
            mailbox_traffic(&st, cap(), now),
            [Outcome::Pass, Outcome::Pass, Outcome::Wait("no_reply")]
        );
        st.rows.insert("q_1".into(), row(now - 10_000, true));
        assert_eq!(
            mailbox_traffic(&st, cap(), now)[2],
            Outcome::Fail("reply_late")
        );
        // answered: nothing open, a reply came back
        st.rows.clear();
        st.tally.replies_in = 1;
        assert_eq!(mailbox_traffic(&st, cap(), now), PASS3);
    }

    #[test]
    fn githubs_answer_is_step_two() {
        let ok = br#"{"permissions":{"push":true}}"#.to_vec();
        assert_eq!(github_auth(Ok((200, ok))), Outcome::Pass);
        assert_eq!(github_auth(Ok((401, vec![]))), Outcome::Fail("token"));
        assert_eq!(github_auth(Ok((404, vec![]))), Outcome::Fail("access"));
        let ro = br#"{"permissions":{"push":false}}"#.to_vec();
        assert_eq!(github_auth(Ok((200, ro))), Outcome::Fail("no_write"));
        assert_eq!(github_auth(Ok((502, vec![]))), Outcome::Fail("unreachable"));
        assert_eq!(github_auth(Err("curl")), Outcome::Fail("unreachable"));
    }

    struct NoWire;
    impl crate::pr_api::Wire for NoWire {
        fn send(
            &self,
            _: &crate::pr_api::Request,
            _: &crate::pr_api::Token,
        ) -> Result<(u16, Vec<u8>), &'static str> {
            panic!("no request without settings and a token")
        }
    }

    #[test]
    fn duet_without_settings_asks_nothing() {
        let d = tempfile::tempdir().unwrap();
        let h = duet(d.path(), &NoWire, 0);
        assert_eq!(h.steps[0].why.as_deref(), Some("mailbox_not_set"));
    }

    #[test]
    fn duet_with_no_login_named_stops_at_the_settings() {
        // Andy 12-22: a mailbox with no authors sends nothing and the page says what to fill
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join(crate::duet_mailbox::SETTINGS_FILE),
            br#"{"repo":"someone/mailbox","pr":1,"seat":"d0e7a"}"#,
        )
        .unwrap();
        let h = duet(d.path(), &NoWire, 0);
        assert_eq!(
            h.steps[0].why.as_deref(),
            Some(crate::duet_mailbox::NO_AUTHORS),
            "reason: no_authors_passed"
        );
        assert!(say(crate::duet_mailbox::NO_AUTHORS).contains("authors"));
        assert!(say(crate::bot::sync::NOT_PRIVATE).contains("私人"));
    }

    #[test]
    fn only_a_repository_that_says_private_is_private() {
        let a = |b: &[u8]| -> Result<(u16, Vec<u8>), &'static str> { Ok((200, b.to_vec())) };
        assert!(said_private(&a(br#"{"private":true}"#)));
        assert!(!said_private(&a(br#"{"private":false}"#)));
        assert!(
            !said_private(&a(br#"{}"#)),
            "reason: unsaid_counted_private"
        );
        assert!(!said_private(&a(b"not json")));
        assert!(!said_private(&Ok((404, br#"{"private":true}"#.to_vec()))));
        assert!(!said_private(&Err("curl")));
    }

    #[test]
    fn an_api_bot_needs_its_key_first() {
        let d = tempfile::tempdir().unwrap();
        let s = FileStore {
            dir: key_dir(d.path()),
        };
        let grok = crate::bot::of("grokapi").unwrap();
        let wire = ModelsWire(std::sync::Mutex::new(vec![Ok((200, b"{}".to_vec()))]));
        assert_eq!(
            api(&s, grok, d.path(), &wire).steps[0].why.as_deref(),
            Some("key_missing")
        );
        let slot = api_slot("grokapi").unwrap();
        s.write(&slot, &Key::new(b"xai-k000".to_vec()).unwrap())
            .unwrap();
        // batch 5: the address and the model too, then the free model-list check
        let h = api(&s, grok, d.path(), &wire);
        assert_eq!(h.steps[0].why.as_deref(), Some("api_not_set"));
        std::fs::write(
            d.path()
                .join(crate::bot::transport_api::settings_file("grokapi")),
            r#"{"base_url":"https://api.example.test/v1","model":"m"}"#,
        )
        .unwrap();
        let h = api(&s, grok, d.path(), &wire);
        assert_eq!(states(&h)[..3], [(Some(true), None); 3]);
        assert_eq!(h.steps[4].why.as_deref(), Some("api_reply_in_chat"));
        let cfg = String::from_utf8(wire_seen(&wire)).unwrap();
        assert!(cfg.contains("/v1/models") && !cfg.contains("chat/completions"));
        *wire.0.lock().unwrap() = vec![Ok((401, vec![]))];
        let h = api(&s, grok, d.path(), &wire);
        assert_eq!(h.steps[1].why.as_deref(), Some("key_refused"));
        *wire.0.lock().unwrap() = vec![Err(crate::bot::transport_api::Failure::NoAnswer)];
        let h = api(&s, grok, d.path(), &wire);
        assert_eq!(
            (h.steps[1].ok, h.steps[2].why.as_deref()),
            (Some(true), Some("no_answer"))
        );
        let dots = crate::bot::of("codexbot").unwrap();
        let h = of_bot(dots, d.path(), &s, &NoWire, 0);
        // not wired yet: said so; wired (batch 6 turns the row on): its settings come first
        let want = if crate::bot::is_bot("codexbot") {
            "codex_not_set"
        } else {
            "not_wired"
        };
        assert_eq!(h.steps[0].why.as_deref(), Some(want));
    }
}
