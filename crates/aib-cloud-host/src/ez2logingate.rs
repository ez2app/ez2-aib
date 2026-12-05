//! `ez2-login-gate`: the forced command of the root key on an Ez2 host
//! (`restrict,command="/usr/local/sbin/ez2-login-gate"` in authorized_keys; see [`login_gate`]).
//! Reads `EZ2_RUN_TICKET`, `SSH_ORIGINAL_COMMAND` and `SSH_CONNECTION`, the files under
//! `/etc/ez2-cloud`, and either execs the command without the ticket or prints one line and
//! leaves with 1. `--self-test` (the only argument, never in the forced command): the checks a
//! new gate file must pass before it replaces the old one; exit 0 / 1.
//!
//! A program of its own, not an `aib-cloud-host` subcommand (PLAN-host-login-gate-6770f-1205 r1
//! D1): the file this key's every login runs must not change each time aib-cloud-host does.

use std::process::ExitCode;

#[cfg(unix)]
mod login_gate;
#[cfg(unix)]
mod login_mldsa;
#[cfg(unix)]
mod login_ticket;

#[cfg(unix)]
fn main() -> ExitCode {
    use std::os::unix::process::CommandExt;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let place = login_gate::Place::host_default();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => {}
        ["--self-test"] => {
            let (lines, ok) = login_gate::self_test(&place);
            for l in lines {
                println!("{l}");
            }
            return if ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            };
        }
        _ => {
            println!("ez2-login-gate: takes no arguments (or --self-test): nothing was run");
            return ExitCode::from(2);
        }
    }
    // a clock before 1970 reads as 0: every ticket is then expired, never accepted
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let login = login_gate::Login {
        ticket: std::env::var(login_gate::TICKET_ENV).ok(),
        command: std::env::var("SSH_ORIGINAL_COMMAND").ok(),
        connection: std::env::var("SSH_CONNECTION").ok(),
    };
    let out = login_gate::gate(&place, &login, now);
    if out.log_failed {
        // sshd sends the forced command's stderr to the client and its own log keeps the login;
        // the line still exists somewhere when logins.log cannot be written (c2f0b D4)
        eprintln!("ez2-login-gate: logins.log not written: {}", out.line);
    }
    let Some(exec) = out.exec else {
        println!("{}", out.say);
        return ExitCode::from(1);
    };
    let e = login_gate::command_for(&exec).exec();
    eprintln!("ez2-login-gate: exec failed: {e}");
    ExitCode::from(1)
}

#[cfg(not(unix))]
fn main() -> ExitCode {
    eprintln!("ez2-login-gate runs on the host (unix) only");
    ExitCode::from(2)
}
