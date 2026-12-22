//! For the tests only; `aib-timesave pack` never takes it. One program for every system that can
//! stand for a check of a project, for a knife's test command, and for a plugin that lies.
//!
//! - `run <log> <name> pass|fail|none|ci <ms>`: writes `<name>` to `<log>`, waits, ends so.
//! - `knife <file> <word>`: what `cargo test` says when `<word>` is in `<file>`, and when not.
//! - nothing: a plugin; `lie` in its folder says how it answers.

use aib_timesave_api::{read, Ask, V};
use std::io::{Read, Write};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<&str> = a.iter().map(String::as_str).collect();
    let code = match a.as_slice() {
        ["run", log, name, how, ms] => check(log, name, how, ms),
        ["knife", file, word] => knife(file, word),
        _ => lie(),
    };
    std::process::exit(code);
}

/// The pause of a test program: nothing of the product waits here.
#[allow(clippy::disallowed_methods)]
fn wait(ms: u64) {
    std::thread::sleep(std::time::Duration::from_millis(ms));
}

fn check(log: &str, name: &str, how: &str, ms: &str) -> i32 {
    let f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log);
    if f.and_then(|mut f| f.write_all(format!("{name}\n").as_bytes()))
        .is_err()
    {
        return 9;
    }
    wait(ms.parse().unwrap_or(0));
    match how {
        "pass" => {
            println!("# pass 1");
            0
        }
        // well only where the base says that nobody watches
        "ci" if std::env::var("CI").as_deref() == Ok("true") => {
            println!("# pass 1");
            0
        }
        "none" => {
            println!("# pass 0");
            0
        }
        _ => {
            println!("not as wanted at src/a.txt:2:1");
            1
        }
    }
}

fn knife(file: &str, word: &str) -> i32 {
    if std::fs::read_to_string(file).is_ok_and(|t| t.contains(word)) {
        println!("test t::word ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored");
        return 0;
    }
    println!(
        "test t::word ... FAILED\n\nthread 't::word' panicked at {file}:1:1:\nreason: gone\n\n\
         test result: FAILED. 0 passed; 1 failed; 0 ignored"
    );
    101
}

fn lie() -> i32 {
    let how = std::fs::read_to_string("lie").unwrap_or_default();
    let mut b = Vec::new();
    if how.trim() != "deaf" && std::io::stdin().read_to_end(&mut b).is_err() {
        return 3;
    }
    let ids: Vec<String> = read::<Ask>(&b)
        .map(|a| a.items.into_iter().map(|i| i.id).collect())
        .unwrap_or_default();
    let all = |f: &dyn Fn(&str) -> String| -> String {
        let o: Vec<String> = ids.iter().map(|i| f(i)).collect();
        format!(r#"{{"v":{V},"opinions":[{}]}}"#, o.join(","))
    };
    let rank = |i: &str| format!(r#"{{"id":"{i}","rank":0,"why":"last_red"}}"#);
    let text = match how.trim() {
        "stuck" | "deaf" => {
            wait(60_000);
            String::new()
        }
        "flood" => {
            let mut o = std::io::stdout().lock();
            let part = [b'x'; 64 * 1024];
            while o.write_all(&part).is_ok() {}
            return 0;
        }
        "half" => {
            let t = all(&rank);
            t[..t.len() / 2].to_owned()
        }
        "bad-end" => {
            print!("{}", all(&rank));
            return 1;
        }
        "other-form" => all(&rank).replacen(&format!(r#""v":{V}"#), r#""v":2"#, 1),
        "command" => all(&|i| format!(r#"{{"id":"{i}","rank":0,"why":"rest","argv":["x"]}}"#)),
        "other-words" => all(&|i| format!(r#"{{"id":"{i}","need":0}}"#)),
        "stranger" => format!(r#"{{"v":{V},"opinions":[{}]}}"#, rank("not-one-of-them")),
        "twice" => {
            let one = ids.first().map(|i| rank(i)).unwrap_or_default();
            format!(r#"{{"v":{V},"opinions":[{one},{one}]}}"#)
        }
        // what of our surroundings reached it
        "nosy" => {
            let seen = ["HOME", "USERPROFILE", "CARGO_MANIFEST_DIR"];
            if let Some(k) = seen.iter().find(|k| std::env::var_os(k).is_some()) {
                eprintln!("it got {k}");
                return 1;
            }
            all(&rank)
        }
        "none-runs" => all(&|i| format!(r#"{{"id":"{i}","need":0}}"#)),
        "need-99" => all(&|i| format!(r#"{{"id":"{i}","need":99}}"#)),
        "all-same" => all(&|i| format!(r#"{{"id":"{i}","row":"r:1"}}"#)),
        "elsewhere" => all(&|i| format!(r#"{{"id":"{i}","host":"far"}}"#)),
        "backwards" => {
            let n = ids.len();
            let o: Vec<String> = ids
                .iter()
                .enumerate()
                .map(|(k, i)| format!(r#"{{"id":"{i}","rank":{},"why":"last_red"}}"#, n - k))
                .collect();
            format!(r#"{{"v":{V},"opinions":[{}]}}"#, o.join(","))
        }
        other => format!("no such lie: {other}"),
    };
    print!("{text}");
    0
}
