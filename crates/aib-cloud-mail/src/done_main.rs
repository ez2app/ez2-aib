//! `ez2-mail-done`: root, no network, no arguments. Moves what every owner was sent.
#[cfg(not(unix))]
fn main() {
    eprintln!("ez2-mail-done runs on the host only");
    std::process::exit(1);
}

#[cfg(unix)]
fn main() {
    if let Err(why) = run() {
        eprintln!("ez2-mail-done: {why}");
        std::process::exit(1);
    }
}

#[cfg(unix)]
fn run() -> Result<(), String> {
    use std::path::{Path, PathBuf};
    use std::time::{SystemTime, UNIX_EPOCH};

    if std::env::args_os().len() != 1 {
        return Err("takes no argument".into());
    }
    let me = nix::unistd::User::from_name("ez2notify")
        .ok()
        .flatten()
        .ok_or("no account ez2notify")?
        .uid
        .as_raw();
    if me == 0 {
        return Err("ez2notify is root".into());
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "the clock is before 1970")?
        .as_secs();
    let p = aib_cloud_mail::round::Places {
        ready: PathBuf::from("/var/lib/ez2/notify/ready"),
        owners: PathBuf::from("/etc/ez2/notify/to"),
        own: PathBuf::from("/var/lib/ez2-notify"),
        root: 0,
        me,
    };
    let now = i64::try_from(now).map_err(|_| "the clock")?;
    let n = aib_cloud_mail::done::done(&p, Path::new("/var/lib/ez2/notify/sent"), now)
        .map_err(|e| format!("not done: {}", e.kind()))?;
    println!("moved {n}");
    Ok(())
}
