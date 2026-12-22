#![allow(clippy::unwrap_used)] // test code: a panic is the failure report
#![cfg(unix)]

//! The measurement behind `aibd::perm_less::MEASURED_OFF`: the REAL Claude Code program, started
//! with the very arguments aibd starts a 沙盒開發 seat with (its sandbox on, aibd's own server
//! beside it), says which tools it has. Ignored by default. It needs no login and calls no model:
//! an empty HOME, a clean environment, an address nothing answers at, and the program is ended
//! once it said its tools at a turn where aibd's server is connected (it may not be at the first). A row goes into `MEASURED_OFF` only after this passed on that system:
//!
//!   AIBD_MEASURE_CLAUDE=<path of claude> cargo test -p aibd --locked --test perm_less_measure -- --ignored --nocapture

use aibd::perm_less::{Less, Said, Watch};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const ID: &str = "0f1e2d3c-4b5a-4968-8776-655443322110";

/// The tools the program says it has, started as aibd starts a work seat with `less` taken away,
/// and what the seat's own watch makes of that line.
fn said(claude: &Path, less: Less) -> (Vec<String>, Option<Vec<String>>) {
    let dir = tempfile::tempdir().unwrap();
    let (home, seat, data) = (
        dir.path().join("home"),
        dir.path().join("seat"),
        dir.path().join("data"),
    );
    for d in [&home, &seat, &data] {
        std::fs::create_dir_all(d).unwrap();
    }
    // what aibd's server asks for before it lists its tools; it calls no aibd here
    std::fs::create_dir_all(data.join("run")).unwrap();
    let info = r#"{"ip":"127.0.0.1","port":9,"pid":1}"#;
    std::fs::write(data.join("run").join("aibd.json"), info).unwrap();
    for f in ["aibd.token", "pass"] {
        std::fs::write(data.join("run").join(f), "none").unwrap();
    }
    let mcp = dir.path().join("mcp-x.json");
    let server = aibd::seats::talk_config(env!("CARGO_BIN_EXE_aibd"), data.to_str().unwrap());
    std::fs::write(&mcp, server).unwrap();
    let mut argv = aib_seatopen::pipe_argv("claude", "work", None, ID).unwrap();
    argv.extend(aibd::seats::talk_args_with(
        mcp.to_str().unwrap(),
        "work",
        false,
    ));
    // the first lines and the skills folder of a seat, as aibd gives them
    let prompt = dir.path().join("prompt.md");
    std::fs::write(&prompt, aibd::seats::seat_prompt_head("work")).unwrap();
    argv.extend([
        "--append-system-prompt-file".to_owned(),
        prompt.to_str().unwrap().to_owned(),
    ]);
    let skills = aibd::seat_plugins::sync(&data, None);
    assert!(
        aibd::seat_plugins::add_flag(&mut argv, skills.as_deref()),
        "reason: no_skills_folder"
    );
    assert!(less.cut(&mut argv), "reason: not_cut");
    let watch = Watch::of(&argv);
    assert_eq!(watch.is_some(), less.any());
    let mut child = Command::new(claude)
        .args(&argv[1..])
        .current_dir(&seat)
        .env_clear()
        .env("HOME", &home)
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("TMPDIR", std::env::temp_dir())
        .env(aibd::seat_token::ENV, data.join("run").join("pass"))
        .env("ANTHROPIC_BASE_URL", "http://127.0.0.1:9")
        .env("DISABLE_AUTOUPDATER", "1")
        // on at the maker's own address and off at this one: a tool it adds is to be seen here
        .env("ENABLE_TOOL_SEARCH", "true")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let hi = r#"{"type":"user","message":{"role":"user","content":"hi"}}"#;
    writeln!(stdin, "{hi}").unwrap();
    stdin.flush().unwrap();
    // the program is ended after a minute whatever it does, so the read below ends too
    let pid = child.id().to_string();
    let (done, wait) = std::sync::mpsc::channel::<()>();
    let end = std::thread::spawn(move || {
        #[allow(clippy::disallowed_methods)] // a test's own deadline, not a daemon timer
        let late = wait
            .recv_timeout(std::time::Duration::from_secs(60))
            .is_err();
        let _ = Command::new("kill").args(["-KILL", &pid]).status();
        late
    });
    let mut first = Vec::new();
    let mut turns = 1;
    for l in BufReader::new(child.stdout.take().unwrap()).lines() {
        let l = l.unwrap();
        let v: serde_json::Value = serde_json::from_str(&l).unwrap_or_default();
        first.push(l.clone());
        if v["type"] == "system" && v["subtype"] == "init" {
            // every turn's list is held to the same, and the last one has the server's tools
            let over = match watch.as_ref().map(|w| w.said(l.as_bytes(), false)) {
                None | Some(Said::Right) => None,
                Some(Said::Over(o)) => Some(o),
                Some(o) => panic!("reason: beginning_not_known {o:?} {l}"),
            };
            if over.is_none() && v["mcp_servers"][0]["status"] != "connected" && turns < 20 {
                continue;
            }
            done.send(()).unwrap();
            assert!(!end.join().unwrap());
            drop(stdin);
            let _ = child.wait();
            let tools = v["tools"]
                .as_array()
                .expect("reason: no_tools_said")
                .iter()
                .map(|t| t.as_str().unwrap().to_owned())
                .collect();
            assert_eq!(
                v["mcp_servers"][0]["status"], "connected",
                "reason: server_never_there {l}"
            );
            return (tools, over);
        }
        if v["type"] == "result" {
            turns += 1;
            #[allow(clippy::disallowed_methods)] // a test's own wait, not a daemon timer
            std::thread::sleep(std::time::Duration::from_millis(300));
            writeln!(stdin, "{hi}").unwrap();
            stdin.flush().unwrap();
        }
    }
    let _ = done.send(());
    let _ = end.join();
    let mut err = String::new();
    let _ = std::io::Read::read_to_string(&mut child.stderr.take().unwrap(), &mut err);
    let _ = child.wait();
    panic!("reason: never_said_its_tools {first:?} {err}");
}

#[test]
#[ignore = "runs the real Claude Code program: AIBD_MEASURE_CLAUDE=<path>"]
fn the_real_program_has_no_tool_that_was_taken_away() {
    let claude = PathBuf::from(
        std::env::var_os("AIBD_MEASURE_CLAUDE").expect("reason: AIBD_MEASURE_CLAUDE not set"),
    );
    let version = Command::new(&claude).arg("--version").output().unwrap();
    let version = String::from_utf8_lossy(&version.stdout).trim().to_owned();
    let own = |t: &[String]| -> Vec<String> {
        let mut v: Vec<String> = t
            .iter()
            .filter(|t| !t.starts_with("mcp__aibd__"))
            .cloned()
            .collect();
        v.sort();
        v
    };
    let mut out = Vec::new();
    for (name, less, want) in [
        // the whole seat first: the tools are there to be taken
        ("whole", Less::default(), "Bash,Edit,Glob,Grep,Read,Write"),
        (
            "cmd off",
            Less {
                cmd: true,
                code: false,
            },
            "Edit,Glob,Grep,Read,Write",
        ),
        (
            "cmd and code off",
            Less {
                cmd: true,
                code: true,
            },
            "Glob,Grep,Read",
        ),
    ] {
        let (tools, over) = said(&claude, less);
        println!(
            "{name}: {} and {} of aibd's own",
            own(&tools).join(","),
            tools.len() - own(&tools).len()
        );
        assert_eq!(own(&tools).join(","), want, "reason: {name}");
        assert_eq!(over, None, "reason: watch_stops_a_right_seat {name}");
        out.push(own(&tools).len());
    }
    println!(
        "MEASURED claude=\"{version}\" os={} arch={} tools={out:?}",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
}
