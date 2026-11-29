#![allow(clippy::unwrap_used)] // test code: a panic is the failure report

//! 519d0 ORDER-webonly r2 item 13 (043dd GAPS-webseat-page): a web seat cannot open a browser
//! to try the page, so what can be checked without one is a test. `apps/web/test/ws-static.test.cjs`
//! parses `ws.js`, checks every rendered `data-*` button has a handler, every act type the page
//! sends is one aibd knows (or is listed as not yet and marked 示意 on the page), every refusal
//! code of `repo_register` / a repo seat has words, and the fingerprint wait resends the same
//! body with the ticket. Without node it fails unless AIB_PAGE_TESTS_NO_NODE is set, as
//! page_tree does.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn web() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/web")
}

#[test]
fn the_page_is_checked_without_a_browser() {
    let script = web().join("test/ws-static.test.cjs");
    let mut node = Command::new("node");
    node.arg(&script)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let child = match node.spawn() {
        Ok(c) => c,
        Err(e) if std::env::var_os("AIB_PAGE_TESTS_NO_NODE").is_some() => {
            eprintln!("skip: node not found ({e}); AIB_PAGE_TESTS_NO_NODE is set");
            return;
        }
        Err(e) => panic!(
            "node not found ({e}): the page static test needs it; \
             set AIB_PAGE_TESTS_NO_NODE=1 to skip on purpose"
        ),
    };
    let (ok, text) = run_within(child, LIMIT);
    assert!(ok, "ws.js static test failed:\n{text}");
    assert!(text.contains("全部通過"), "{text}");
}

/// How long node may take. The script ends itself at 90 s; this is for a node that cannot
/// even do that. #907 (11-30): two page knife scripts in the cloud stopped writing and ran
/// to the step limit (39 / 60 minutes) with nothing in the log to say what was waiting.
const LIMIT: Duration = Duration::from_secs(120);

/// (ended with success, what it wrote). Past `limit` the child is killed and the text says so.
// ADR 0005 named exception: a test's own bound on a child process; aibd's timer registry is for
// the daemon's timers, and nothing here runs in the daemon.
#[allow(clippy::disallowed_methods)]
fn run_within(mut child: Child, limit: Duration) -> (bool, String) {
    let (tx, rx) = mpsc::channel();
    let pipes: [Option<Box<dyn Read + Send>>; 2] = [
        child.stdout.take().map(|p| Box::new(p) as _),
        child.stderr.take().map(|p| Box::new(p) as _),
    ];
    let mut open = 0;
    for mut pipe in pipes.into_iter().flatten() {
        let tx = tx.clone();
        open += 1;
        std::thread::spawn(move || {
            let mut chunk = [0u8; 4096];
            while let Ok(n @ 1..) = pipe.read(&mut chunk) {
                if tx.send(Some(chunk[..n].to_vec())).is_err() {
                    return;
                }
            }
            let _ = tx.send(None);
        });
    }
    let end = Instant::now() + limit;
    let mut bytes = Vec::new();
    // both pipes close when node ends
    while open > 0 {
        match rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
            Ok(Some(more)) => bytes.extend(more),
            Ok(None) => open -= 1,
            Err(_) => break,
        }
    }
    let timed_out = open > 0;
    if timed_out {
        let _ = child.kill();
    }
    let ok = child.wait().is_ok_and(|s| s.success()) && !timed_out;
    let mut text = String::from_utf8_lossy(&bytes).into_owned();
    if timed_out {
        text.push_str(&format!(
            "\nnode had not ended after {} s and was killed",
            limit.as_secs()
        ));
    }
    (ok, text)
}

#[test]
fn a_node_that_never_ends_is_a_failure_not_a_hang() {
    let child = match Command::new("node")
        .args(["-e", "console.log('started'); setInterval(() => {}, 1000)"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(_) if std::env::var_os("AIB_PAGE_TESTS_NO_NODE").is_some() => return,
        Err(e) => panic!("node not found ({e})"),
    };
    let (ok, text) = run_within(child, Duration::from_secs(5));
    assert!(
        !ok && text.contains("started") && text.contains("had not ended after 5 s"),
        "{text}"
    );
}
