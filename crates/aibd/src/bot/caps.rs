//! The bot seats' capability table (shared bot core plan §1; the 1.x `bot_caps.py` idea): one
//! row for each bot, saying how its letters go, how it wakes, what it can take and how long to
//! wait. Adding a bot is adding a row and, if its way of sending is new, a transport.
//!
//! A row that is not `wired` is known but cannot open yet: [`is_bot`] says no for it, so no
//! seat is opened for it and nothing treats a seat of that word as a bot. The page lists only
//! wired rows ([`rows`]).

use serde_json::{json, Value};

/// How a bot's letters travel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Via {
    /// Comments on a GitHub pull request that serves as the bot's mailbox
    /// ([`crate::duet_mailbox`]): the bot reads them on its own time.
    GithubMailbox,
    /// An OpenAI-compatible chat completions request; the reply comes back in the answer.
    Api,
    /// The Codex desktop app's local server (1.x `codexbot`, Dots).
    CodexDesktop,
    /// 「本機資料夾」: a folder per bot seat with an inbox and an outbox, under the second brain's
    /// folder ([`super::local_folder`], Muse first, batch 9). Not carried until Muse's letter
    /// format is known (its spec file): [`super::local_folder::letter_body`] refuses until then.
    LocalFolder,
}

impl Via {
    /// Whether this build carries letters this way. A wired bot whose way is not carried yet
    /// gets no letter: the conversation is told instead (never the GitHub mailbox in its place).
    pub fn carried(self) -> bool {
        matches!(self, Via::GithubMailbox | Via::Api | Via::CodexDesktop)
    }

    /// The word the page reads (`capabilities.bots[].transport`).
    pub fn word(self) -> &'static str {
        match self {
            Via::GithubMailbox => "github_mailbox",
            Via::Api => "api",
            Via::CodexDesktop => "codex_desktop",
            Via::LocalFolder => super::local_folder::VIA_WORD,
        }
    }
}

/// One bot.
#[derive(Clone, Copy, Debug)]
pub struct Cap {
    /// The provider word of its seats.
    pub id: &'static str,
    /// What the page calls it.
    pub name: &'static str,
    /// The brand it is listed under (and whose logo it wears).
    pub parent: &'static str,
    pub via: Via,
    /// Whether it can open on this build.
    pub wired: bool,
    /// Whether a picture can be handed to it as a picture (else the letter names where it is).
    pub sees_images: bool,
    /// Whether files can be handed to it.
    pub takes_files: bool,
    /// The most characters one letter may carry (1.x: 6000 to 8000).
    pub max_chars: usize,
    /// The most letters one seat sends in a minute (1.x: 6).
    pub per_min: u32,
    /// How long a letter may wait for a reply before it counts as late, in seconds.
    pub reply_secs: u64,
    /// How long a bot may stay silent before the page warns, in seconds.
    pub stale_secs: u64,
    /// The native app its output cards open in (「在 Claude 打開」, plan §11, batch 6).
    pub app: &'static str,
    /// Where its output may be opened from (plan §11 「成品網址白名單」): `host/path-prefix`
    /// entries. Only an `https` address on one of them becomes a button ([`super::artifacts`]);
    /// any other address in a reply stays plain text.
    pub artifact_hosts: &'static [&'static str],
}

/// Claude's own output pages: an artifact, a published one, or the pages it shares.
const CLAUDE_ARTIFACTS: &[&str] = &[
    "claude.ai/artifact/",
    "claude.ai/artifacts/",
    "claude.ai/public/artifacts/",
];

/// The Claude Duet seat's provider word (its mailbox is [`crate::duet_mailbox`]).
pub const DUET: &str = "claudebot";

/// Every bot this build knows, in the page's order.
pub const TABLE: &[Cap] = &[
    Cap {
        id: DUET,
        name: "Claude Duet（bot）",
        parent: "claude",
        via: Via::GithubMailbox,
        wired: true,
        sees_images: false,
        takes_files: true,
        max_chars: 8000,
        per_min: 6,
        reply_secs: 600,
        stale_secs: 600,
        app: "Claude",
        artifact_hosts: CLAUDE_ARTIFACTS,
    },
    Cap {
        id: "grokapi",
        name: "Grok API（bot）",
        parent: "grok",
        via: Via::Api,
        wired: true,
        sees_images: true,
        takes_files: false,
        max_chars: 8000,
        per_min: 6,
        reply_secs: 120,
        stale_secs: 120,
        app: "Grok",
        // an API answer is text: it hands no page of its own to open (batch 6)
        artifact_hosts: &[],
    },
    Cap {
        id: "codexbot",
        name: "Dots（bot）",
        parent: "codex",
        via: Via::CodexDesktop,
        // batch 8: queued into the Codex desktop app's conversation (bot::transport_codex)
        wired: true,
        sees_images: false,
        takes_files: false,
        max_chars: 6000,
        per_min: 6,
        reply_secs: 300,
        stale_secs: 300,
        app: "Codex",
        artifact_hosts: &[],
    },
    Cap {
        id: super::local_folder::MUSE_BOT,
        name: "Muse（bot）",
        parent: "muse",
        via: Via::LocalFolder,
        // batch 9: the seat code and the hourly cap are on the plugin page; the letter's fields
        // wait for Muse's spec file, so no seat opens for it yet
        wired: false,
        sees_images: false,
        takes_files: false,
        max_chars: 8000,
        per_min: 6,
        // Muse looks at its inbox about once a minute
        reply_secs: 300,
        stale_secs: 300,
        app: "Muse",
        artifact_hosts: &[],
    },
];

/// The row for a provider word, wired or not.
pub fn of(provider: &str) -> Option<&'static Cap> {
    TABLE.iter().find(|c| c.id == provider)
}

/// Whether a seat of this provider word is a bot seat this build can carry.
pub fn is_bot(provider: &str) -> bool {
    of(provider).is_some_and(|c| c.wired)
}

/// The wired bots paid by use: each letter costs.
pub fn paid_brands() -> Vec<&'static str> {
    TABLE
        .iter()
        .filter(|c| c.wired && c.via == Via::Api)
        .map(|c| c.id)
        .collect()
}

/// How a seat of this provider word's letters go; none for a word that is no wired bot.
pub fn via_of(provider: &str) -> Option<Via> {
    of(provider).filter(|c| c.wired).map(|c| c.via)
}

/// The wired rows as the page reads them; `open` and `reason` are filled by each transport.
pub fn rows() -> Vec<Value> {
    TABLE
        .iter()
        .filter(|c| c.wired)
        .map(|c| {
            json!({
                "id": c.id,
                "parent": c.parent,
                "name": c.name,
                "modes": ["safe"],
                "transport": c.via.word(),
                "sees_images": c.sees_images,
                "takes_files": c.takes_files,
                "max_chars": c.max_chars,
                "per_min": c.per_min,
                "reply_secs": c.reply_secs,
                "stale_secs": c.stale_secs,
                "app": c.app,
                "artifact_hosts": c.artifact_hosts,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_wired_rows_are_bots() {
        assert!(is_bot(DUET));
        assert!(!is_bot("claude") && !is_bot("") && !is_bot("grokbot"));
        // the API transport carries Grok (batch 5)
        assert!(is_bot("grokapi"));
        // the Codex desktop app carries Dots (batch 8)
        assert!(is_bot("codexbot"));
    }

    #[test]
    fn the_mailbox_and_the_api_are_carried() {
        assert_eq!(via_of(DUET), Some(Via::GithubMailbox));
        assert!(Via::GithubMailbox.carried());
        assert!(Via::Api.carried() && Via::CodexDesktop.carried());
        assert_eq!(via_of("codexbot"), Some(Via::CodexDesktop));
        assert_eq!(via_of("grokapi"), Some(Via::Api));
        // Muse is known, its way is the local folder, and it waits for its spec (batch 9)
        let muse = of(super::super::local_folder::MUSE_BOT).unwrap();
        assert_eq!(muse.via, Via::LocalFolder);
        assert_eq!(Via::LocalFolder.word(), "local_folder");
        assert!(
            !muse.wired && !Via::LocalFolder.carried(),
            "reason: muse_open_before_its_spec"
        );
        assert!(!is_bot(super::super::local_folder::MUSE_BOT));
        assert_eq!(via_of("claude"), None);
    }

    #[test]
    fn ids_are_unique_and_limits_are_set() {
        for (i, c) in TABLE.iter().enumerate() {
            assert!(TABLE[i + 1..].iter().all(|d| d.id != c.id), "{}", c.id);
            assert!(
                c.max_chars >= 1000 && c.per_min >= 1 && c.reply_secs >= 30,
                "{}",
                c.id
            );
            assert!(!c.parent.is_empty() && !c.name.is_empty(), "{}", c.id);
        }
    }

    #[test]
    fn the_page_sees_only_wired_rows() {
        let r = rows();
        assert_eq!(r.len(), TABLE.iter().filter(|c| c.wired).count());
        assert_eq!(r[0]["id"], DUET);
        assert_eq!(r[0]["parent"], "claude");
        assert_eq!(r[0]["transport"], "github_mailbox");
        // batch 6: the page draws the output card from the same row
        assert_eq!(r[0]["app"], "Claude");
        assert_eq!(r[0]["artifact_hosts"][0], "claude.ai/artifact/");
        assert_eq!(r[1]["artifact_hosts"], json!([]));
    }

    #[test]
    fn artifact_hosts_are_host_and_path_only() {
        for c in TABLE {
            for h in c.artifact_hosts {
                let (host, path) = h.split_once('/').expect("host/path");
                assert!(
                    !host.is_empty()
                        && host.contains('.')
                        && host
                            .bytes()
                            .all(|b| b.is_ascii_lowercase() || b == b'.' || b == b'-'),
                    "{h}"
                );
                assert!(path.ends_with('/') && !h.contains(".."), "{h}");
            }
        }
    }
}
