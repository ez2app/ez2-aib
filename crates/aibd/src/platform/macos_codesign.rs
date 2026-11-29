//! T97-3m (043dd, IFACE-T97-3m-043dd-1117.md r2): the only place aibd runs `/usr/bin/codesign`.
//! SPEC-s107-product r4 §11 platform-tool exception: a fixed absolute path, fixed argument
//! arrays built here, never a shell, never PATH. `crate::install::update` reaches it only
//! through the [`crate::install::update::Codesign`] trait, so tests never sign anything.

use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;

use crate::install::update::{parse_requirement, Codesign, NO_ANSWER};

/// Fixed path; PATH is never consulted (§11).
pub const CODESIGN: &str = "/usr/bin/codesign";

pub struct Real;

/// `(exit code, stdout)`, bounded (ebab8 11-28 10:37, the b196 way): its own group, out of the
/// background tier aibd's children inherit, killed with its group and reaped at
/// [`crate::timers::CODESIGN_WAIT`]; no answer by then (or it did not start) ⇒ [`NO_ANSWER`].
fn run(args: &[&str]) -> Result<(i32, String), String> {
    let mut c = Command::new(CODESIGN);
    c.args(args).env_clear().process_group(0);
    aib_sys::background::foreground_child(&mut c);
    match crate::gh_view::run_timed(c, &crate::timers::CODESIGN_WAIT, None) {
        (Some(code), out) => Ok((code, String::from_utf8_lossy(&out).into_owned())),
        (None, _) => Err(NO_ANSWER.to_owned()),
    }
}

impl Codesign for Real {
    fn requirement_of(&self, p: &Path) -> Result<Option<String>, String> {
        let path = p.to_string_lossy();
        let (code, out) = run(&["-d", "-r-", &path])?;
        if code != 0 {
            return Err(format!("codesign -d -r- rc {code}"));
        }
        parse_requirement(&out)
    }
    fn verify(&self, p: &Path, requirement: &str) -> Result<(), String> {
        let path = p.to_string_lossy();
        let r = format!("-R={requirement}");
        let (code, _) = run(&["-v", &r, &path])?;
        if code == 0 {
            Ok(())
        } else {
            Err(format!("codesign -v rc {code}"))
        }
    }
}
