//! The GitHub mailbox transport (shared bot core plan §9, batch 2): Claude Duet's letters go as
//! comments on one pull request (`[aibd] 信 <id>`) and come back as `[Duet] <id> …` comments.
//! The letter format, the state file and the settings file are those of
//! [`crate::duet_mailbox`], word for word, so the bot's side needs no change.
//!
//! The pass in [`crate::duet_mailbox`] posts every bot letter through [`GithubMailbox::send`]
//! and checks the mailbox with [`GithubMailbox::health`]. Reading the replies back stays in
//! that pass for now (it also closes 1.x ledger letters and keeps the second-brain blocks);
//! [`Transport::poll`] here returns nothing until it moves.

use crate::bot::caps::{self, Cap};
use crate::bot::transport::{Health, Letter, Response, Sent, Step, Transport, TransportError};
use crate::duet_mailbox::{comment_body, comment_request, Settings};
use crate::pr_api::{repo_request, Token, Wire};

/// Who a bot seat's letter is from, as its comment says.
pub const FROM: &str = "aib 對話";

/// One pass's mailbox: the settings, the wire and the token read for this pass.
pub struct GithubMailbox<'a> {
    pub settings: &'a Settings,
    pub wire: &'a dyn Wire,
    /// None: no token where the settings say.
    pub token: Option<&'a Token>,
}

impl GithubMailbox<'_> {
    fn token(&self) -> Result<&Token, TransportError> {
        self.token.ok_or(TransportError::NoCredentials)
    }
}

/// A GitHub answer's status, as a transport error.
pub fn error_of(status: u16) -> TransportError {
    match status {
        401 => TransportError::NoCredentials,
        403 | 404 | 422 => TransportError::Refused(status.to_string()),
        _ => TransportError::Failed(status.to_string()),
    }
}

impl Transport for GithubMailbox<'_> {
    fn cap(&self) -> &'static Cap {
        caps::of(caps::DUET).unwrap_or(&caps::TABLE[0])
    }

    fn send(&self, letter: &Letter) -> Result<Sent, TransportError> {
        let token = self.token()?;
        let body = comment_body(&letter.id, FROM, &letter.text);
        let (status, answer) = self
            .wire
            .send(
                &comment_request(&self.settings.repo, self.settings.pr, &body),
                token,
            )
            .map_err(|e| TransportError::Failed(e.to_owned()))?;
        if status != 201 {
            return Err(error_of(status));
        }
        serde_json::from_slice::<serde_json::Value>(&answer)
            .ok()
            .and_then(|v| v["id"].as_u64())
            .filter(|n| *n > 0)
            .map(|n| Sent::Posted {
                remote: n.to_string(),
            })
            .ok_or_else(|| TransportError::Failed("answer".into()))
    }

    fn poll(&self) -> Result<Vec<Response>, TransportError> {
        Ok(Vec::new())
    }

    fn health(&self) -> Health {
        let mut h = Health::untried();
        h.steps[0].ok = Some(true);
        let Ok(token) = self.token() else {
            h.steps[1].ok = Some(false);
            h.steps[1].why = Some(crate::pr_api::NO_TOKEN.into());
            return h;
        };
        match self.wire.send(&repo_request(&self.settings.repo), token) {
            Ok((200, _)) => h.steps[1].ok = Some(true),
            Ok((status, _)) => {
                h.steps[1].ok = Some(false);
                h.steps[1].why = Some(match error_of(status) {
                    TransportError::NoCredentials => crate::pr_api::REFUSED.into(),
                    _ => crate::pr_api::NO_ACCESS.into(),
                });
            }
            Err(e) => {
                h.steps[1].ok = Some(false);
                h.steps[1].why = Some(e.into());
            }
        }
        debug_assert_eq!(h.steps[2].step, Step::Send);
        h
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pr_api::Request;
    use std::sync::Mutex;

    struct Fake {
        status: u16,
        answer: &'static str,
        seen: Mutex<Vec<String>>,
    }

    impl Wire for Fake {
        fn send(&self, req: &Request, _t: &Token) -> Result<(u16, Vec<u8>), &'static str> {
            self.seen.lock().unwrap().push(format!(
                "{} {} {}",
                req.method,
                req.url,
                req.body.as_deref().unwrap_or("")
            ));
            Ok((self.status, self.answer.as_bytes().to_vec()))
        }
    }

    fn settings() -> Settings {
        serde_json::from_str(r#"{"repo":"o/r","pr":7,"seat":"ab12c"}"#).unwrap()
    }

    #[test]
    fn a_letter_goes_as_the_same_comment_as_before() {
        let s = settings();
        let w = Fake {
            status: 201,
            answer: r#"{"id":99}"#,
            seen: Mutex::new(Vec::new()),
        };
        let t = Token::new(b"tok".to_vec()).unwrap();
        let m = GithubMailbox {
            settings: &s,
            wire: &w,
            token: Some(&t),
        };
        let l = Letter {
            id: "q_0123456789abcdef".into(),
            text: "嗨".into(),
            ..Letter::default()
        };
        assert_eq!(
            m.send(&l),
            Ok(Sent::Posted {
                remote: "99".into()
            })
        );
        let seen = w.seen.lock().unwrap();
        let want = comment_request("o/r", 7, &comment_body("q_0123456789abcdef", FROM, "嗨"));
        assert_eq!(
            seen[0],
            format!("POST {} {}", want.url, want.body.unwrap_or_default())
        );
    }

    #[test]
    fn no_token_or_a_refusal_is_said_plainly() {
        let s = settings();
        let w = Fake {
            status: 401,
            answer: "{}",
            seen: Mutex::new(Vec::new()),
        };
        let none = GithubMailbox {
            settings: &s,
            wire: &w,
            token: None,
        };
        assert_eq!(
            none.send(&Letter::default()),
            Err(TransportError::NoCredentials)
        );
        assert_eq!(
            none.health().stuck_at().map(|x| x.step),
            Some(Step::Credentials)
        );
        let t = Token::new(b"tok".to_vec()).unwrap();
        let m = GithubMailbox {
            settings: &s,
            wire: &w,
            token: Some(&t),
        };
        assert_eq!(
            m.send(&Letter::default()),
            Err(TransportError::NoCredentials)
        );
        assert_eq!(error_of(404), TransportError::Refused("404".into()));
        assert!(error_of(502).retry());
    }
}
