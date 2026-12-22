//! What the time-saving base and its four plugins say to each other
//! (DESIGN-four-plugins-alone-together-1222-r2, DESIGN-four-plugins-delta-1222-r3).
//!
//! The base writes one [`Ask`] to a plugin's stdin and reads one [`Answer`] from its stdout.
//! A plugin gives **opinions about items the base listed**, by their id and nothing else: it
//! cannot add an item, change a command or rename one, because no field would carry it. Each
//! plugin has a form of its own ([`Rank`], [`Cannot`], [`Same`], [`Place`]), so one plugin's
//! answer in another's words does not read. Unknown fields and a field that comes twice are
//! errors on both sides.
//!
//! The four plugins depend on this crate alone (`aib-xtask deps`): they do not know each other.

pub use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::io::Read;

/// The number of this form. It goes with every ask and answer; another number is not read.
pub const V: u32 = 1;
/// The most bytes of an ask or an answer.
pub const MAX_BYTES: usize = 16 << 20;

/// Something an item needs before it can run at all. The base wrote it and can look again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "need", rename_all = "snake_case", deny_unknown_fields)]
pub enum Need {
    /// A program: a name to find on PATH, or a path.
    Program { name: String },
    /// A file or folder, relative to the project.
    Path { path: String },
    /// `text` is in `file` exactly once (a knife's anchor).
    Once { file: String, text: String },
}

/// How an item ended the last time it really ran.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Last {
    /// `bit`, `miss`, `wrong` or `norun`.
    pub state: String,
    /// The ledger row it is written in.
    pub row: String,
    /// What the whole project was then (a hash; none = not known).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tree: Option<String>,
    /// Toolchain, system and settings then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env: Option<String>,
}

/// One thing the base is going to run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    /// The hash of its content; the only name a plugin may use for it.
    pub id: String,
    /// What must be over before it starts is in a lower stage.
    pub stage: u32,
    /// The files it is about (its test file, the file a knife cuts), relative, with `/`.
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub needs: Vec<Need>,
    /// Seconds it usually takes, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secs: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<Last>,
}

/// A machine work may go to. The base lists only those that may be used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Host {
    pub name: String,
    /// How many items at once.
    pub slots: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ask {
    pub v: u32,
    /// The project's folder.
    pub root: String,
    pub items: Vec<Item>,
    /// Files changed since the last commit, relative, with `/`.
    #[serde(default)]
    pub changed: Vec<String>,
    /// This machine first.
    #[serde(default)]
    pub hosts: Vec<Host>,
    /// The whole project now, as [`Last::tree`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tree: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Answer<O> {
    pub v: u32,
    pub opinions: Vec<O>,
}

/// An opinion is about one item of the ask.
pub trait About {
    fn id(&self) -> &str;
}

/// ① timesave-grade: run the lower ranks first (inside one stage).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rank {
    pub id: String,
    pub rank: u32,
    pub why: RankWhy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RankWhy {
    /// It did not pass the last time.
    LastRed,
    /// A changed file is one it is about.
    Touched,
    /// It never ran here.
    New,
    Rest,
}

/// ② timesave-precheck: it cannot run, because this one of its needs (by place in the item's
/// list) is not there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cannot {
    pub id: String,
    pub need: u32,
}

/// ③ timesave-shadow: running it again would say what this row says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Same {
    pub id: String,
    pub row: String,
}

/// ④ timesave-hosts: run it there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    pub id: String,
    pub host: String,
}

macro_rules! about {
    ($($t:ty),*) => { $(impl About for $t { fn id(&self) -> &str { &self.id } })* };
}
about!(Rank, Cannot, Same, Place);

/// Bytes as `T`, or why not.
pub fn read<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    if bytes.len() > MAX_BYTES {
        return Err(format!("over {MAX_BYTES} bytes"));
    }
    serde_json::from_slice(bytes).map_err(|e| format!("not read: {e}"))
}

/// A plugin's whole main: the ask from stdin, `think`, the answer to stdout. Returns the exit
/// code; anything wrong is one line on stderr and code 2, never half an answer.
pub fn serve<O: Serialize>(think: impl FnOnce(&Ask) -> Vec<O>) -> i32 {
    let done = (|| {
        let mut b = Vec::new();
        std::io::stdin()
            .lock()
            .take(MAX_BYTES as u64 + 1)
            .read_to_end(&mut b)
            .map_err(|e| format!("stdin: {e}"))?;
        let ask: Ask = read(&b)?;
        if ask.v != V {
            return Err(format!("the ask is form {}, this is {V}", ask.v));
        }
        let answer = Answer {
            v: V,
            opinions: think(&ask),
        };
        let text = serde_json::to_vec(&answer).map_err(|e| e.to_string())?;
        std::io::Write::write_all(&mut std::io::stdout().lock(), &text)
            .map_err(|e| format!("stdout: {e}"))
    })();
    match done {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}");
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_with_anything_more_than_its_form_does_not_read() {
        let ok = br#"{"v":1,"opinions":[{"id":"a","rank":3,"why":"last_red"}]}"#;
        let a: Answer<Rank> = read(ok).unwrap();
        assert_eq!(
            (a.opinions[0].rank, a.opinions[0].why),
            (3, RankWhy::LastRed)
        );
        for bad in [
            // a command, a name, another plugin's word
            r#"{"v":1,"opinions":[{"id":"a","rank":3,"why":"rest","cmd":["rm"]}]}"#,
            r#"{"v":1,"opinions":[{"id":"a","need":0}]}"#,
            r#"{"v":1,"opinions":[],"items":[]}"#,
            // the same field twice: neither wins
            r#"{"v":1,"opinions":[{"id":"a","id":"b","rank":3,"why":"rest"}]}"#,
            r#"{"v":1,"v":1,"opinions":[]}"#,
            // words of its own, a rank that is no whole number, half an answer
            r#"{"v":1,"opinions":[{"id":"a","rank":3,"why":"trust me"}]}"#,
            r#"{"v":1,"opinions":[{"id":"a","rank":-1,"why":"rest"}]}"#,
            r#"{"v":1,"opinions":[{"id":"a","rank":3"#,
            r#"{"v":1,"opinions":[]} {"v":1,"opinions":[]}"#,
            "",
        ] {
            assert!(
                read::<Answer<Rank>>(bad.as_bytes()).is_err(),
                "reason: taken {bad}"
            );
        }
    }

    #[test]
    fn an_ask_comes_back_as_it_was_written() {
        let ask = Ask {
            v: V,
            root: "/p".into(),
            items: vec![Item {
                id: "a".into(),
                stage: 1,
                files: vec!["x.ts".into()],
                needs: vec![
                    Need::Program {
                        name: "node".into(),
                    },
                    Need::Once {
                        file: "x.ts".into(),
                        text: "a < b".into(),
                    },
                ],
                secs: Some(1.5),
                last: Some(Last {
                    state: "bit".into(),
                    row: "r1:3".into(),
                    tree: Some("t".into()),
                    env: None,
                }),
            }],
            changed: vec![],
            hosts: vec![],
            tree: None,
            env: None,
        };
        let text = serde_json::to_vec(&ask).unwrap();
        assert_eq!(read::<Ask>(&text).unwrap(), ask);
    }
}
