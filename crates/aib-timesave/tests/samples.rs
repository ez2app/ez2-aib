//! The fixed exam: every kind of project the reviews brought, and what is found in it. All of it is
//! gone through at each change, so that one repaired today is not broken by the next repair.
//!
//! A change of what is found is a change of `samples/projects.txt`, line by line, for a person to
//! look at: the failure prints the new lines.
#![allow(clippy::unwrap_used)]

use aib_timesave::decide::without_command;
use aib_timesave::detect::{detect, items, untested};
use aib_timesave::item::{State, What};

const PROJECTS: &str = include_str!("samples/projects.txt");

struct Sample<'a> {
    name: &'a str,
    want: Vec<&'a str>,
    files: Vec<(&'a str, String)>,
}

fn samples() -> Vec<Sample<'static>> {
    let mut out: Vec<Sample<'static>> = Vec::new();
    for l in PROJECTS.lines() {
        if let Some(name) = l.strip_prefix("=== ") {
            out.push(Sample {
                name,
                want: Vec::new(),
                files: Vec::new(),
            });
            continue;
        }
        let Some(s) = out.last_mut() else {
            continue;
        };
        if let Some(way) = l.strip_prefix("--- ") {
            s.files.push((way, String::new()));
        } else if let Some((_, text)) = s.files.last_mut() {
            text.push_str(l);
            text.push('\n');
        } else if !l.is_empty() {
            s.want.push(l);
        }
    }
    out
}

fn found(s: &Sample<'_>) -> Vec<String> {
    let d = tempfile::tempdir().unwrap();
    for (way, text) in &s.files {
        let to = d.path().join(way);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::write(to, text).unwrap();
    }
    let seen = detect(d.path());
    let mut out: Vec<String> = Vec::new();
    for i in items(&seen) {
        // the same words on every system
        let label = i.label.replace("gradlew.bat", "gradlew");
        let label = label
            .replace("python ", "python3 ")
            .replace("NUL", "/dev/null");
        out.push(match &i.what {
            What::Command {
                hidden: Some(l), ..
            } => format!("{label} ~ {l}"),
            What::Cannot { why, .. } if without_command(why) == State::Unsure => {
                format!("{label} ? {why}")
            }
            What::Cannot { why, .. } => format!("{label} ! {why}"),
            _ => label,
        });
    }
    for f in &seen.found {
        if !f.others.is_empty() {
            out.push(format!("not run here: {} {}", f.dir, f.others.join(", ")));
        }
    }
    for (word, dirs) in [("no tests", &untested(&seen)), ("passed over", &seen.over)] {
        if !dirs.is_empty() {
            out.push(format!("{word}: {}", dirs.join(", ")));
        }
    }
    out
}

#[test]
fn every_sample_project_is_read_as_it_was_agreed() {
    let all = samples();
    assert!(all.len() > 90, "reason: samples_lost {}", all.len());
    let mut wrong = String::new();
    for s in &all {
        let got = found(s);
        if got != s.want {
            wrong.push_str(&format!("\n=== {}\n{}\n", s.name, got.join("\n")));
        }
    }
    assert!(wrong.is_empty(), "reason: read_otherwise{wrong}\n");
}
