//! FLOW 2.4.5 B (做法 r12a §0, r12b E): which brands can write and which can review a task on this
//! machine now, and why another cannot. Every brand is listed; one that cannot is not chosen.
//!
//! - **Writes**: a seat that changes files (`pipe_modes` has `work`), in a copy of its own off
//!   another's folder (`seats::works_off_another`, what the open refuses by).
//! - **Reviews**: a seat that works the flow with its token (`flow_mode_may`) without the
//!   fingerprint of a dgrs one: `work` again. It needs no copy (`do=diff`). Its brand is one AIB
//!   gives the flow's tool ([`FLOW_TOOL_BRANDS`]): another opens and works, and has nothing to
//!   hand a review in with, so its task would wait for ever.
//! - Both: its program is listed and there (`workspace::brand_ready`), and the version it says is
//!   one a seat of it starts at (`session_policy_swap::says_measured`, the seat gate's). A file
//!   its maker did not sign as its entry says is never run, and a version that could not be read
//!   is no no: the open asks again and says either.

use crate::allowlist::Program;
use crate::config::SessionPolicy;
use crate::session_policy_swap::{ask_here, says_measured, Ask};

/// It opens only read-only seats here (the page: 這個品牌在這台只能開只讀的 AI).
pub const READ_ONLY_HERE: &str = "read_only_here";
/// A seat of it writes in its own folder only: it cannot take a copy off another's.
pub const NO_COPY: &str = "no_copy_off_another";
/// Its program is not on this machine, or AIB has not been told of it.
pub const NOT_HERE: &str = "not_here";
/// Its program is here at a version AIB does not start.
pub const VERSION: &str = "version_not_usable";
/// AIB gives a seat of it no tool of the flow: it can hand in no review and no test.
pub const NO_FLOW_TOOL: &str = "no_flow_tool";

/// The brands whose seats AIB opens with its own tools, the flow's among them (`seats.rs`: a
/// config for claude, settings for codex).
pub const FLOW_TOOL_BRANDS: [&str; 2] = ["claude", "codex"];

/// Whether a seat of `brand` is given the flow's tool.
pub fn has_flow_tool(brand: &str) -> bool {
    FLOW_TOOL_BRANDS.contains(&brand)
}

/// Whether a seat opened as `m` says works the flow with its own token: its mode may, and AIB
/// gave it the tool. The one rule for who collects, writes, reviews and tests.
pub fn works_the_flow(m: &aib_store::SeatMeta) -> bool {
    crate::dev_flow_read::flow_mode_may(m.mode.as_deref()) && has_flow_tool(&m.provider)
}

/// Whether the main database says `seat` does not ([`works_the_flow`]). Not read, or not there:
/// not said; its own act is refused then.
pub fn cannot_work(store: &aib_store::Store, seat: &str) -> bool {
    let meta = store.seat_meta(seat).ok().flatten();
    meta.is_some_and(|m| !works_the_flow(&m))
}

/// Whether `seat` is open and has a tool of the flow; not read or not known: no.
pub fn works_now(store: &aib_store::Store, seat: &str) -> bool {
    let open = store.seat(seat).ok().flatten();
    let meta = store.seat_meta(seat).ok().flatten();
    open.is_some_and(|s| s.state != aib_store::ARCHIVED) && meta.is_some_and(|m| works_the_flow(&m))
}

/// What this machine has of a brand: none, all that is needed; else [`NOT_HERE`] or [`VERSION`].
pub type Has = Option<&'static str>;

/// Why `brand` cannot write a task here; none: it can.
pub fn no_write(brand: &str, has: Has) -> Option<&'static str> {
    why_not(works(brand), crate::seats::works_off_another(brand), has)
}

/// [`no_write`] of a brand that `works`, and `copies`: takes a copy off another's folder.
fn why_not(works: bool, copies: bool, has: Has) -> Has {
    if !works {
        return Some(READ_ONLY_HERE);
    }
    if !copies {
        return Some(NO_COPY);
    }
    has
}

/// Why `brand` cannot review a task here; none: it can.
pub fn no_review(brand: &str, has: Has) -> Option<&'static str> {
    review_why(works(brand), has_flow_tool(brand), has)
}

/// [`no_review`] of a brand that `works`, and has a `tool` of the flow.
fn review_why(works: bool, tool: bool, has: Has) -> Has {
    if !works {
        return Some(READ_ONLY_HERE);
    }
    if !tool {
        return Some(NO_FLOW_TOOL);
    }
    has
}

/// Whether a seat of `brand` that works the flow opens here with no fingerprint.
fn works(brand: &str) -> bool {
    let mode = "work";
    aib_seatopen::pipe_modes(brand).contains(&mode)
        && crate::dev_flow_read::flow_mode_may(Some(mode))
}

/// [`Has`] of `brand` now. Off the async threads: it may run the program's `--version`, once for
/// the file as it is (`session_policy_swap::version_kept`).
pub fn has_now(brand: &str, policy: &SessionPolicy) -> Has {
    ask_here(|ask| has(brand, policy, ask))
}

fn has(brand: &str, policy: &SessionPolicy, ask: &Ask<'_>) -> Has {
    if crate::workspace::brand_ready(brand, policy).is_err() {
        return Some(NOT_HERE);
    }
    // one that cannot work here at all is not asked its version
    let listed = policy.programs.iter().find(|p| p.name == brand);
    other_version(listed.filter(|_| works(brand))?, ask)
}

/// [`VERSION`], when the program `listed` is its maker's, as its entry says, and prints another
/// version than AIB starts. One with no rule of its version is not asked.
fn other_version(listed: &Program, ask: &Ask<'_>) -> Has {
    let brand = listed.name.as_str();
    says_measured(brand, "")?;
    let real = std::fs::canonicalize(&listed.path).ok()?;
    // signed first: a file that is not its maker's is never run
    if (ask.signed)(brand, &real).ok()? != listed.signer {
        return None;
    }
    let printed = (ask.version)(&real);
    if printed.trim().is_empty() {
        return None;
    }
    let measured = says_measured(brand, &printed)?;
    (!measured).then_some(VERSION)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::path::PathBuf;

    fn listed(name: &str, path: PathBuf) -> SessionPolicy {
        let one = Program {
            name: name.to_owned(),
            path,
            signer: None,
        };
        SessionPolicy {
            programs: vec![one],
            ..SessionPolicy::default()
        }
    }

    /// [`Ask`] of a machine where every file is signed by `signer` and prints `version`; how
    /// many times one was run.
    fn asked(
        signer: Result<Option<&str>, &str>,
        version: &str,
        f: &dyn Fn(&Ask<'_>) -> Has,
    ) -> (Has, usize) {
        let ran = Cell::new(0usize);
        let got = f(&Ask {
            signed: &|_, _| signer.map(|s| s.map(str::to_owned)).map_err(str::to_owned),
            version: &|_| {
                ran.set(ran.get() + 1);
                version.to_owned()
            },
            sha256: &|_| String::new(),
        });
        (got, ran.get())
    }

    // BRD1 (r12b E) not listed, not there, there: codex's version is asked where a seat of it
    // can work (macOS)
    #[test]
    fn what_this_machine_has_of_a_brand_is_said() {
        let d = tempfile::tempdir().expect("tempdir");
        let file = d.path().join("program");
        let other = "codex-cli 0.168.1";
        let of = |brand: &str, policy: &SessionPolicy| {
            asked(Ok(None), other, &|ask| has(brand, policy, ask)).0
        };
        let none = SessionPolicy::default();
        assert_eq!(of("claude", &none), Some(NOT_HERE));
        let claude = listed("claude", file.clone());
        assert_eq!(of("claude", &claude), Some(NOT_HERE));
        std::fs::write(&file, b"").expect("write");
        assert_eq!(of("claude", &claude), None);
        let want = works("codex").then_some(VERSION);
        assert_eq!(of("codex", &listed("codex", file)), want);
    }

    // BRD3 (afb95 0b9a8e68e M1) a file that is not its maker's, as its entry says, is never run;
    // another version is said, one not read is left to the open
    #[test]
    fn a_program_is_asked_its_version_only_when_its_maker_signed_it() {
        let d = tempfile::tempdir().expect("tempdir");
        let file = d.path().join("program");
        std::fs::write(&file, b"").expect("write");
        let mut codex = listed("codex", file).programs.remove(0);
        codex.signer = Some("TEAM".to_owned());
        let of = |signer, version: &str| asked(signer, version, &|ask| other_version(&codex, ask));
        let other = "codex-cli 0.168.1";
        for bad in [Ok(Some("OTHER")), Ok(None), Err("not signed")] {
            assert_eq!(of(bad, other), (None, 0), "reason: run_unsigned");
        }
        let team = Ok(Some("TEAM"));
        assert_eq!(of(team, other), (Some(VERSION), 1), "reason: another_taken");
        assert_eq!(of(team, "codex-cli 0.167.0"), (None, 1));
        assert_eq!(of(team, ""), (None, 1), "reason: unread_is_a_no");
        codex.name = "claude".to_owned();
        let claude = asked(team, other, &|ask| other_version(&codex, ask));
        assert_eq!(claude, (None, 0), "reason: asked_for_nothing");
    }

    // BRD4 the brands said to have the flow's tool are the ones seats.rs opens with it
    #[test]
    fn the_brands_with_the_flows_tool_are_the_ones_opened_with_it() {
        let src = include_str!("seats.rs");
        for b in aib_seatopen::AIB2_BRANDS {
            let opened = src.contains(&format!(
                "if let (Ok(a), \"{b}\") = (argv.as_mut(), req.provider.as_str()) {{"
            ));
            assert_eq!(has_flow_tool(b), opened, "reason: tool_said_wrong {b}");
        }
    }

    // BRD2 (r12a §0) who may do what: claude both; codex reviews where it works and writes
    // nowhere yet; the others neither. What this machine lacks is said last
    #[test]
    fn who_writes_and_who_reviews() {
        assert_eq!(no_write("claude", None), None);
        assert_eq!(no_review("claude", None), None);
        assert_eq!(no_write("claude", Some(NOT_HERE)), Some(NOT_HERE));
        assert_eq!(no_review("claude", Some(VERSION)), Some(VERSION));
        if works("codex") {
            let no = no_write("codex", None);
            assert_eq!(no, Some(NO_COPY), "reason: codex_takes_a_copy");
            assert_eq!(no_review("codex", None), None);
        } else {
            assert_eq!(no_write("codex", None), Some(READ_ONLY_HERE));
            assert_eq!(no_review("codex", None), Some(READ_ONLY_HERE));
        }
        // the same on every system (afb95 0b9a8e68e M3)
        assert_eq!(why_not(true, true, None), None);
        assert_eq!(why_not(true, true, Some(VERSION)), Some(VERSION));
        let no = why_not(true, false, None);
        assert_eq!(no, Some(NO_COPY), "reason: no_copy_and_writes");
        assert_eq!(why_not(false, true, None), Some(READ_ONLY_HERE));
        // a brand that works and has no tool of the flow reviews nowhere, on every system
        assert_eq!(review_why(true, true, None), None);
        assert_eq!(review_why(true, true, Some(VERSION)), Some(VERSION));
        let no = review_why(true, false, None);
        assert_eq!(no, Some(NO_FLOW_TOOL), "reason: reviews_with_no_tool");
        assert_eq!(review_why(false, false, None), Some(READ_ONLY_HERE));
        for b in ["grok", "copilot", "agy"] {
            if works(b) {
                assert_eq!(no_write(b, None), Some(NO_COPY));
                let no = no_review(b, None);
                assert_eq!(no, Some(NO_FLOW_TOOL), "reason: reviews_with_no_tool");
            } else {
                assert_eq!(no_write(b, None), Some(READ_ONLY_HERE));
                let no = no_review(b, None);
                assert_eq!(no, Some(READ_ONLY_HERE), "reason: a_safe_seat_reviews");
            }
        }
    }
}
