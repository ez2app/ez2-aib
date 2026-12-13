//! `ez2-mail`: one round, then it ends. No arguments. 0 = the round was done (the alerts are in
//! `last-ok`) or another one is at it; 1 = it could not be done.
#[cfg(not(unix))]
fn main() {
    eprintln!("ez2-mail runs on the host only");
    std::process::exit(1);
}

#[cfg(unix)]
fn main() {
    if let Err(why) = host::run() {
        eprintln!("ez2-mail: {why}");
        std::process::exit(1);
    }
}

#[cfg(unix)]
mod host {
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::time::{SystemTime, UNIX_EPOCH};

    use aib_cloud_mail::files::{self, Read1};
    use aib_cloud_mail::round::{round, Ended, Places, World};
    use aib_cloud_mail::ses::{self, Answer, Key};
    use serde::Deserialize;

    /// The waits between mails (full path, as [`ses::CURL`]).
    const SLEEP: &str = "/bin/sleep";

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Conf {
        v: u8,
        region: String,
        from: String,
    }

    struct Real {
        conf: Conf,
        key: Key,
    }

    impl World for Real {
        fn now(&self) -> i64 {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .ok()
                .and_then(|d| i64::try_from(d.as_secs()).ok())
                .unwrap_or(0)
        }

        // between two mails (at most 2 a second): a child `sleep`, as aib-cloud-host waits
        // (ADR 0005: this command has no timer registry, so no thread sleeps in it); a sleep
        // that cannot run only makes the next mail sooner, and SES answers that with a retry
        fn pause(&mut self) {
            let _ = Command::new(SLEEP)
                .arg("0.5")
                .env_clear()
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }

        fn send(&mut self, to: &str, subject: &str, text: &str) -> Answer {
            let s = ses::settings(
                &self.conf.region,
                &self.key,
                &self.conf.from,
                to,
                subject,
                text,
            );
            let c = Command::new(ses::CURL)
                .args(ses::ARGS)
                .env_clear()
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn();
            let Ok(mut c) = c else {
                return Answer::Hold {
                    why: "no-curl".into(),
                    all: true,
                };
            };
            // curl reads all its settings before it writes anything, so this cannot lock up;
            // a short write leaves settings curl refuses or an unsigned call SES refuses
            if let Some(mut i) = c.stdin.take() {
                let _ = i.write_all(s.as_bytes());
            }
            match c.wait_with_output() {
                Ok(o) => ses::judge(o.status.code(), &o.stdout),
                Err(_) => Answer::Retry("curl-not-read".into()),
            }
        }

        fn log(&mut self, line: &str) {
            println!("{line}");
        }
    }

    fn text(path: &Path, owner: u32, closed: u32) -> Result<String, String> {
        match files::read(path, owner, closed, 4096) {
            Read1::Bytes(b) => {
                String::from_utf8(b).map_err(|_| "a settings file is not text".into())
            }
            Read1::Absent => Err(format!("{} is not there", path.display())),
            Read1::Bad => Err(format!(
                "{}: its owner, its rights or its size is wrong",
                path.display()
            )),
        }
    }

    pub fn run() -> Result<(), String> {
        if std::env::args_os().len() != 1 {
            return Err("takes no argument".into());
        }
        let me = nix::unistd::geteuid().as_raw();
        if me == 0 {
            return Err("not as root: it has its own account".into());
        }
        let conf: Conf = serde_json::from_str(&text(Path::new("/etc/ez2/notify/conf"), 0, 0o022)?)
            .map_err(|_| "conf does not read")?;
        if conf.v != 1 || !ses::region_ok(&conf.region) || !ses::address_ok(&conf.from) {
            return Err("conf has a wrong value".into());
        }
        let creds = std::env::var_os("CREDENTIALS_DIRECTORY")
            .ok_or("no CREDENTIALS_DIRECTORY: systemd starts this")?;
        let cred = Path::new(&creds).join("ses");
        // systemd gives the file to the account either as its owner or by an access list on root's file
        let key = text(&cred, me, 0o007)
            .or_else(|_| text(&cred, 0, 0o007))
            .map_err(|_| "the key does not read")?;
        let key = Key::read(&key).ok_or("the key is not two plain lines")?;
        let p = Places {
            ready: PathBuf::from("/var/lib/ez2/notify/ready"),
            owners: PathBuf::from("/etc/ez2/notify/to"),
            own: PathBuf::from("/var/lib/ez2-notify"),
            root: 0,
            me,
        };
        match round(&p, &mut Real { conf, key })
            .map_err(|e| format!("the round was not done: {}", e.kind()))?
        {
            Ended::Busy => println!("another round is at it"),
            Ended::Done(r) => println!(
                "waiting {} sent {} alerts {}",
                r.waiting,
                r.sent,
                r.alerts.len()
            ),
        }
        Ok(())
    }
}
