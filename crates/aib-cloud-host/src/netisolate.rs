// SPDX-License-Identifier: Apache-2.0
//! `aib-cloud-host ct net-isolate --check` — every guest's port on the sites' bridge is set
//! `isolated on`, so one site cannot reach another site on the bridge (ARP, IPv6 neighbour
//! discovery and broadcast included); the platform's own CTs are left as they are, so the
//! entry still reaches every site, and the host itself (the bridge's own address) is never a
//! port (3e53b PLAN-bridge-port-isolate-3e53b-1204, 6770f PLAN-net-isolate-r1-6770f-1205).
//!
//! The flag lives on the port: a restart, a changed network card or the firewall switched
//! rebuilds the port without it, so this runs every minute (a timer) and writes each round
//! down for the gate's page cell. A port whose CT cannot be told from its name is printed and
//! left alone (an uplink, something not ours). Nothing is taken off here.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::sitecreatecmd::Runner;

/// One line naming the sites' bridge; absent = [`DEFAULT_BRIDGE`].
pub const BRIDGE_FILE: &str = "/etc/ez2-cloud/net-isolate-bridge";
pub const DEFAULT_BRIDGE: &str = "vmbr0";
/// The round's file in the gate's state folder (beside `site-mask`).
pub const BOOK_NAME: &str = "net-isolate";
/// The watch's heartbeat beside it: unix seconds, rewritten every [`BEAT_EVERY_S`].
pub const BEAT_NAME: &str = "net-isolate.alive";
pub const BEAT_EVERY_S: u64 = 20;
/// A heartbeat older than this is a watch that is not running (PLAN r1 §2).
pub const BEAT_STALE_S: u64 = 60;
/// Events are gathered this long before a round (3e53b PLAN r1 L2). A round's events start
/// gathering only after it, so this also bounds the rounds to 1000 / GATHER_MS a second.
pub const GATHER_MS: u64 = 200;

/// One port on the bridge as `bridge -d -j link show` gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Port {
    pub name: String,
    /// The guest it belongs to, from its name; `None` = not a guest's port.
    pub ct: Option<u32>,
    /// `None` when the field was not there (a `bridge` that does not say).
    pub isolated: Option<bool>,
}

/// What a round does with one port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// A guest's port already isolated.
    Ok,
    /// A guest's port to be set isolated.
    Set,
    /// The platform's port, not isolated: left so.
    Platform,
    /// Not a guest's port: printed only.
    Foreign,
    /// Wrong and not mended here: the platform's port isolated (the entry would lose the
    /// sites), or the flag not said.
    Fail(&'static str),
}

/// The guest a port name belongs to: `veth<ct>i<n>` (a CT, plain or nftables firewall),
/// `fwpr<ct>p<n>` (a CT or VM behind the iptables firewall bridge), `tap<vm>i<n>` (a VM).
pub fn ct_of(name: &str) -> Option<u32> {
    let (rest, sep) = [("veth", 'i'), ("fwpr", 'p'), ("tap", 'i')]
        .iter()
        .find_map(|(pre, sep)| name.strip_prefix(pre).map(|r| (r, *sep)))?;
    let (id, n) = rest.split_once(sep)?;
    let digits = |s: &str| !s.is_empty() && s.len() <= 9 && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(id) || !digits(n) || id.starts_with('0') {
        return None;
    }
    id.parse().ok()
}

/// The ports whose master is `bridge`; `None` when the text is not a JSON list of objects.
pub fn ports(json: &str, bridge: &str) -> Option<Vec<Port>> {
    let all: Vec<Value> = serde_json::from_str(json).ok()?;
    let mut out = Vec::new();
    for p in &all {
        let name = p.get("ifname")?.as_str()?;
        if p.get("master").and_then(Value::as_str) != Some(bridge) {
            continue;
        }
        out.push(Port {
            name: name.to_owned(),
            ct: ct_of(name),
            isolated: p.get("isolated").and_then(Value::as_bool),
        });
    }
    Some(out)
}

/// What to do with `p`.
pub fn action(p: &Port, platform: &BTreeSet<u32>) -> Action {
    let Some(ct) = p.ct else {
        return Action::Foreign;
    };
    match (platform.contains(&ct), p.isolated) {
        (_, None) => Action::Fail("isolated_unread"),
        (true, Some(false)) => Action::Platform,
        (true, Some(true)) => Action::Fail("platform_isolated"),
        (false, Some(true)) => Action::Ok,
        (false, Some(false)) => Action::Set,
    }
}

fn own(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|p| (*p).to_owned()).collect()
}

fn show(runner: &mut impl Runner, bridge: &str) -> Result<Vec<Port>, &'static str> {
    let out = runner
        .run(&own(&["bridge", "-d", "-j", "link", "show"]))
        .map_err(|_| "bridge_unread")?;
    ports(&out, bridge).ok_or("bridge_unread")
}

/// One round: every port of `bridge` judged, the ones to set set and read back. Returns the
/// round's text (one line per port, `<ct|-> <port> <word>`) and whether all is well.
pub fn round(runner: &mut impl Runner, bridge: &str, platform: &BTreeSet<u32>) -> (String, bool) {
    // 3e53b PLAN r1 M1: a platform list without the entry would isolate the entry too and cut
    // every site; then no port is touched at all, and the round is red
    if !platform.contains(&aib_cloud::site::EDGE_CT) {
        return (
            format!("- {bridge} fail platform_list_without_entry\n"),
            false,
        );
    }
    let ports = match show(runner, bridge) {
        Ok(p) => p,
        Err(code) => return (format!("- {bridge} fail {code}\n"), false),
    };
    let mut text = String::new();
    let mut well = true;
    for p in &ports {
        let ct = p.ct.map_or("-".to_owned(), |c| c.to_string());
        let word = match action(p, platform) {
            Action::Ok => "ok".to_owned(),
            Action::Platform => "platform".to_owned(),
            Action::Foreign => "foreign".to_owned(),
            Action::Fail(code) => {
                well = false;
                format!("fail {code}")
            }
            Action::Set => {
                let set = runner.run(&own(&[
                    "bridge", "link", "set", "dev", &p.name, "isolated", "on",
                ]));
                // read back: the word is what the bridge says now, not what was asked
                let now = show(runner, bridge).ok().and_then(|all| {
                    all.into_iter()
                        .find(|q| q.name == p.name)
                        .and_then(|q| q.isolated)
                });
                match (set, now) {
                    (Ok(_), Some(true)) => "set".to_owned(),
                    (Err(_), _) => {
                        well = false;
                        "fail set_failed".to_owned()
                    }
                    (Ok(_), _) => {
                        well = false;
                        "fail not_isolated_after_set".to_owned()
                    }
                }
            }
        };
        text.push_str(&format!("{ct} {} {word}\n", p.name));
    }
    (text, well)
}

/// The bridge to watch: [`BRIDGE_FILE`]'s one line when it is a bridge's name, else the
/// default; a file that is there but not a name stops the round.
pub fn bridge_from(text: Option<&str>) -> Result<String, &'static str> {
    let Some(t) = text else {
        return Ok(DEFAULT_BRIDGE.to_owned());
    };
    let name = t.trim();
    let ok = !name.is_empty()
        && name.len() <= 15
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.');
    if ok {
        Ok(name.to_owned())
    } else {
        Err("bridge_file_bad")
    }
}

/// `ct net-isolate --check` on this host: the round, written to the gate's state folder like
/// the mask's round (`maskcheck::write_book`: the folder the writer's own, tmp then rename).
pub fn check_here() -> Result<u8, String> {
    check_printing(true)
}

/// The round on this host; `all` = print every port (the timer), else only the ports set or
/// failed (the watch: a round per event batch would fill the journal; 3e53b 809597a096 N2).
fn check_printing(all: bool) -> Result<u8, String> {
    let platform = fs::read_to_string(crate::maskcheck::PLATFORM_CTS).ok();
    let bridge = match fs::read_to_string(BRIDGE_FILE) {
        Ok(t) => bridge_from(Some(&t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => bridge_from(None),
        Err(_) => Err("bridge_file_bad"),
    };
    let (text, well, book) = check_with(
        &mut crate::sitecreatecmd::HostRunner,
        platform.as_deref(),
        bridge,
        Path::new(aib_cloud::mask::BOOK_DIR),
        0,
        unix_now(),
    );
    print!("{}", printed(&text, all));
    if let Err(why) = &book {
        println!("book fail write_failed {why}");
    }
    Ok(u8::from(!well || book.is_err()))
}

/// The round from what was read, always written down: a platform list that could not be read
/// or a bad bridge file is a red round in the file too, so the page does not go on showing
/// the last green one (f163c netisolate L1).
pub fn check_with(
    runner: &mut impl Runner,
    platform: Option<&str>,
    bridge: Result<String, &'static str>,
    dir: &Path,
    uid: u32,
    now: u64,
) -> (String, bool, Result<(), String>) {
    let (mut text, mut well) = match (platform, bridge) {
        // without the list the entry's port would be isolated too: nothing touched
        (None, _) => ("- - fail platform_list_unread\n".to_owned(), false),
        (_, Err(code)) => (format!("- - fail {code}\n"), false),
        (Some(t), Ok(b)) => round(runner, &b, &crate::maskcheck::platform_cts(t)),
    };
    // the timer also says whether the watch is running (PLAN r1 §2): a dead watch is red, and
    // this round has set what it would have
    let beat = fs::read_to_string(dir.join(BEAT_NAME)).ok();
    let watch = watch_word(beat.as_deref(), now);
    if !watch.starts_with("alive") {
        well = false;
    }
    text.push_str(&format!("- watch {watch}\n"));
    let book = write_round(dir, BOOK_NAME, &text, uid);
    (text, well, book)
}

/// What a round prints: everything, or only the lines of ports set or failed.
pub fn printed(text: &str, all: bool) -> String {
    text.lines()
        .filter(|l| all || l.ends_with(" set") || l.contains(" fail "))
        .map(|l| format!("{l}\n"))
        .collect()
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The watch as its heartbeat says: `alive <age>s`, `dead` (older than [`BEAT_STALE_S`], or
/// from the future), `absent` (no file, or not a number).
pub fn watch_word(beat: Option<&str>, now: u64) -> String {
    let Some(at) = beat.and_then(|t| t.trim().parse::<u64>().ok()) else {
        return "absent".to_owned();
    };
    match now.checked_sub(at) {
        Some(age) if age <= BEAT_STALE_S => format!("alive {age}s"),
        _ => "dead".to_owned(),
    }
}

/// Whether a line of `bridge monitor link` is about a port of `bridge` (a port joining,
/// changing or rebuilt there); `Deleted` lines are not (nothing to set on a port gone).
pub fn about_bridge(line: &str, bridge: &str) -> bool {
    if line.starts_with("Deleted") {
        return false;
    }
    let mut w = line.split_whitespace();
    while let Some(x) = w.next() {
        if x == "master" {
            return w.next() == Some(bridge);
        }
    }
    false
}

/// When the watch runs a round (3e53b PLAN r1 L2): the first event after a round starts a
/// gathering of [`GATHER_MS`]; at its end one round for all the events in it. Milliseconds.
#[derive(Debug, Default)]
pub struct Pacer {
    pending_since: Option<u64>,
}

impl Pacer {
    /// An event came at `now`.
    pub fn event(&mut self, now: u64) {
        self.pending_since.get_or_insert(now);
    }

    /// When a round is due (`None` = none pending).
    pub fn due(&self) -> Option<u64> {
        Some(self.pending_since? + GATHER_MS)
    }

    /// Whether to run a round at `now`; if so the pending events are cleared.
    pub fn take(&mut self, now: u64) -> bool {
        match self.due() {
            Some(at) if now >= at => {
                self.pending_since = None;
                true
            }
            _ => false,
        }
    }
}

/// `ct net-isolate --watch`: runs a round at start, then one per gathered batch of the bridge's
/// link events, and writes the heartbeat every [`BEAT_EVERY_S`]. When `bridge monitor` ends or
/// cannot start, this ends non-zero for systemd to start it again (PLAN r1 §2).
// a named exception to ADR 0005 (recv_timeout): a long-running watch whose only clock is its
// own heartbeat and gathering; there is no timer loop in this one-shot binary
#[allow(clippy::disallowed_methods)]
pub fn watch_here() -> Result<u8, String> {
    use std::io::BufRead;
    use std::time::{Duration, Instant};
    let dir = Path::new(aib_cloud::mask::BOOK_DIR);
    let bridge = match fs::read_to_string(BRIDGE_FILE) {
        Ok(t) => bridge_from(Some(&t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => bridge_from(None),
        Err(_) => Err("bridge_file_bad"),
    }
    .map_err(str::to_owned)?;
    let mut child = crate::dns_check::host_command("bridge")
        .env("LC_ALL", "C")
        .args(["monitor", "link"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("bridge monitor: {e}"))?;
    let out = child.stdout.take().ok_or("bridge monitor: no output")?;
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    std::thread::Builder::new()
        .name("netisolate-monitor".into())
        .spawn(move || {
            for line in std::io::BufReader::new(out).lines() {
                let Ok(line) = line else { break };
                if tx.send(line).is_err() {
                    break;
                }
            }
        })
        .map_err(|e| format!("monitor thread: {e}"))?;
    let start = Instant::now();
    let ms = || u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
    let mut pacer = Pacer::default();
    pacer.event(0);
    let mut last_beat: Option<u64> = None;
    loop {
        if last_beat.is_none_or(|b| ms() >= b + BEAT_EVERY_S * 1000) {
            let _ = write_round(dir, BEAT_NAME, &format!("{}\n", unix_now()), 0);
            last_beat = Some(ms());
        }
        if pacer.take(ms()) {
            let _ = check_printing(false);
        }
        let next_beat = last_beat.map_or(0, |b| b + BEAT_EVERY_S * 1000);
        let wake = pacer.due().map_or(next_beat, |d| d.min(next_beat));
        match rx.recv_timeout(Duration::from_millis(wake.saturating_sub(ms()).max(10))) {
            Ok(line) => {
                if about_bridge(&line, &bridge) {
                    pacer.event(ms());
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("bridge monitor ended".to_owned());
            }
        }
    }
}

/// `<dir>/<name>` written whole: the folder a real folder of `uid`'s that no one else can
/// write (never made here); a new file beside it, 0644, renamed over the old one.
pub fn write_round(dir: &Path, name: &str, text: &str, uid: u32) -> Result<(), String> {
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    let at = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    match fs::symlink_metadata(dir) {
        Ok(m) if m.file_type().is_dir() && m.uid() == uid && m.mode() & 0o022 == 0 => {}
        Ok(_) => {
            return Err(format!(
                "{}: not a folder of the writer's own that only it can write",
                dir.display()
            ))
        }
        Err(e) => return Err(at(dir, e)),
    }
    let tmp = dir.join(format!("{name}.new.{}", std::process::id()));
    let _ = fs::remove_file(&tmp);
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(&tmp)
        .map_err(|e| at(&tmp, e))?;
    // the mode above is cut by the writer's umask (077 on the self-hosted runner, and a unit's
    // UMask=0077): readers need 0644 whatever it is, so it is set on the open file itself
    {
        use std::os::unix::fs::PermissionsExt;
        f.set_permissions(fs::Permissions::from_mode(0o644))
            .map_err(|e| at(&tmp, e))?;
    }
    std::io::Write::write_all(&mut f, text.as_bytes()).map_err(|e| at(&tmp, e))?;
    f.sync_all().map_err(|e| at(&tmp, e))?;
    drop(f);
    fs::rename(&tmp, dir.join(name)).map_err(|e| at(&tmp, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::MetadataExt;

    /// The shape iproute2's `bridge -d -j link show` prints (fields cut to the ones read and a
    /// few beside them). Not yet a sample from the host: PLAN r1 asks f163c's lin run for one.
    fn sample(veth115: bool, veth101: bool, fwpr116: bool) -> String {
        serde_json::json!([
            {"ifindex": 2, "ifname": "eno1", "flags": ["UP"], "master": "vmbr0", "state": "forwarding", "isolated": false},
            {"ifindex": 9, "ifname": "veth101i0", "master": "vmbr0", "state": "forwarding", "isolated": veth101},
            {"ifindex": 11, "ifname": "veth115i0", "master": "vmbr0", "learning": true, "isolated": veth115},
            {"ifindex": 12, "ifname": "fwpr116p0", "master": "vmbr0", "isolated": fwpr116},
            {"ifindex": 13, "ifname": "fwln116i0", "master": "fwbr116i0", "isolated": false},
            {"ifindex": 14, "ifname": "veth117i0", "master": "vmbr1", "isolated": false}
        ])
        .to_string()
    }

    struct Bridge {
        isolated: BTreeSet<String>,
        platform_on: bool,
        set_fails: bool,
        set_ignored: bool,
        unreadable: bool,
        ran: Vec<String>,
    }

    impl Bridge {
        fn new() -> Self {
            Bridge {
                isolated: BTreeSet::new(),
                platform_on: false,
                set_fails: false,
                set_ignored: false,
                unreadable: false,
                ran: Vec::new(),
            }
        }
    }

    impl Runner for Bridge {
        fn run(&mut self, argv: &[String]) -> Result<String, String> {
            let line = argv.join(" ");
            self.ran.push(line.clone());
            if line == "bridge -d -j link show" {
                if self.unreadable {
                    return Ok("not json".to_owned());
                }
                return Ok(sample(
                    self.isolated.contains("veth115i0"),
                    self.platform_on,
                    self.isolated.contains("fwpr116p0"),
                ));
            }
            if let Some(dev) = line
                .strip_prefix("bridge link set dev ")
                .and_then(|r| r.strip_suffix(" isolated on"))
            {
                if self.set_fails {
                    return Err("RTNETLINK answers: Operation not permitted".to_owned());
                }
                if !self.set_ignored {
                    self.isolated.insert(dev.to_owned());
                }
                return Ok(String::new());
            }
            Err(format!("unexpected: {line}"))
        }
    }

    fn platform() -> BTreeSet<u32> {
        [101].into()
    }

    #[test]
    fn port_names_say_their_guest() {
        assert_eq!(ct_of("veth115i0"), Some(115));
        assert_eq!(ct_of("fwpr116p0"), Some(116));
        assert_eq!(ct_of("tap200i1"), Some(200));
        for not in [
            "eno1",
            "vmbr0",
            "fwln116i0",
            "fwbr116i0",
            "veth115",
            "veth115i",
            "vethi0",
            "veth0115i0",
            "veth1x5i0",
        ] {
            assert_eq!(ct_of(not), None, "reason: not_a_guest_port {not}");
        }
    }

    #[test]
    fn only_the_bridge_s_ports_are_read_and_the_flag_must_be_said() {
        let p = ports(&sample(false, false, true), "vmbr0").unwrap();
        let names: Vec<&str> = p.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            ["eno1", "veth101i0", "veth115i0", "fwpr116p0"],
            "reason: other_bridge_read"
        );
        assert_eq!(ports("{}", "vmbr0"), None);
        let no_flag = r#"[{"ifname": "veth115i0", "master": "vmbr0"}]"#;
        let p = ports(no_flag, "vmbr0").unwrap();
        assert_eq!(
            action(&p[0], &platform()),
            Action::Fail("isolated_unread"),
            "reason: flag_unsaid"
        );
    }

    #[test]
    fn sites_are_isolated_the_platform_is_not() {
        let mut b = Bridge::new();
        let (text, well) = round(&mut b, "vmbr0", &platform());
        assert!(well, "{text}");
        assert_eq!(
            text,
            "- eno1 foreign\n101 veth101i0 platform\n115 veth115i0 set\n116 fwpr116p0 set\n"
        );
        assert!(b.isolated.contains("veth115i0") && b.isolated.contains("fwpr116p0"));
        assert!(
            !b.isolated.contains("veth101i0"),
            "reason: platform_isolated"
        );
        assert!(
            !b.ran
                .iter()
                .any(|l| l.contains("eno1") && l.contains("set")),
            "reason: foreign_set"
        );
        // the next round finds them set
        let (text, well) = round(&mut b, "vmbr0", &platform());
        assert!(well);
        assert!(text.contains("115 veth115i0 ok") && text.contains("116 fwpr116p0 ok"));
        assert_eq!(
            b.ran.iter().filter(|l| l.contains("isolated on")).count(),
            2,
            "reason: set_twice"
        );
    }

    #[test]
    fn a_set_not_read_back_and_a_platform_isolated_are_failures() {
        let mut b = Bridge::new();
        b.set_ignored = true;
        let (text, well) = round(&mut b, "vmbr0", &platform());
        assert!(!well);
        assert!(
            text.contains("115 veth115i0 fail not_isolated_after_set"),
            "reason: set_not_read_back {text}"
        );
        let mut b = Bridge::new();
        b.set_fails = true;
        let (text, well) = round(&mut b, "vmbr0", &platform());
        assert!(!well && text.contains("fail set_failed"));
        let mut b = Bridge::new();
        b.platform_on = true;
        b.isolated = ["veth115i0".to_owned(), "fwpr116p0".to_owned()].into();
        let (text, well) = round(&mut b, "vmbr0", &platform());
        assert!(!well);
        assert!(
            text.contains("101 veth101i0 fail platform_isolated"),
            "reason: platform_isolated_unseen"
        );
        // a list without the entry (empty, or 101 missing): nothing touched
        for list in [BTreeSet::new(), [124].into()] {
            let mut b = Bridge::new();
            let (text, well) = round(&mut b, "vmbr0", &list);
            assert!(
                !well && text.contains("fail platform_list_without_entry"),
                "reason: entry_not_listed"
            );
            assert!(
                b.ran.is_empty(),
                "reason: touched_without_entry {:?}",
                b.ran
            );
        }
        let mut b = Bridge::new();
        b.unreadable = true;
        assert_eq!(
            round(&mut b, "vmbr0", &platform()),
            ("- vmbr0 fail bridge_unread\n".to_owned(), false)
        );
    }

    #[test]
    fn a_round_that_cannot_start_is_written_down_red() {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("aib-netisolate-red-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        fs::set_permissions(&d, fs::Permissions::from_mode(0o755)).unwrap();
        let me = fs::metadata(&d).unwrap().uid();
        fs::write(d.join(BOOK_NAME), "115 veth115i0 ok\n").unwrap();
        let mut b = Bridge::new();
        let (text, well, book) = check_with(&mut b, None, Ok("vmbr0".into()), &d, me, 1_000);
        assert!(!well && book.is_ok());
        assert_eq!(fs::read_to_string(d.join(BOOK_NAME)).unwrap(), text);
        assert!(
            text.contains("fail platform_list_unread"),
            "reason: unread_list_not_written {text}"
        );
        assert!(b.ran.is_empty(), "reason: touched_without_list");
        let (text, well, _) =
            check_with(&mut b, Some("101\n"), Err("bridge_file_bad"), &d, me, 1_000);
        assert!(!well && fs::read_to_string(d.join(BOOK_NAME)).unwrap() == text);
        // a listed round is green only with a live watch beside it (PLAN r1 §2)
        let (text, well, _) = check_with(
            &mut b,
            Some("101 # edge\n"),
            Ok("vmbr0".into()),
            &d,
            me,
            1_000,
        );
        assert!(
            !well && text.ends_with("- watch absent\n"),
            "reason: watch_absent_green {text}"
        );
        fs::write(d.join(BEAT_NAME), "990\n").unwrap();
        let (text, well, _) = check_with(
            &mut b,
            Some("101 # edge\n"),
            Ok("vmbr0".into()),
            &d,
            me,
            1_000,
        );
        assert!(well, "reason: listed_round_green {text}");
        assert!(text.ends_with("- watch alive 10s\n"), "{text}");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn the_watch_prints_only_what_it_set_or_failed() {
        let text = "- eno1 foreign\n101 veth101i0 platform\n115 veth115i0 set\n116 fwpr116p0 ok\n- - fail platform_list_unread\n- watch alive 3s\n";
        assert_eq!(printed(text, true), text);
        assert_eq!(
            printed(text, false),
            "115 veth115i0 set\n- - fail platform_list_unread\n",
            "reason: watch_prints_every_port"
        );
    }

    #[test]
    fn the_watch_is_alive_only_with_a_fresh_heartbeat() {
        assert_eq!(watch_word(Some("940\n"), 1_000), "alive 60s");
        assert_eq!(
            watch_word(Some("939"), 1_000),
            "dead",
            "reason: stale_beat_alive"
        );
        assert_eq!(
            watch_word(Some("1001"), 1_000),
            "dead",
            "reason: future_beat_alive"
        );
        assert_eq!(watch_word(Some("x"), 1_000), "absent");
        assert_eq!(watch_word(None, 1_000), "absent");
    }

    #[test]
    fn only_the_bridge_s_link_events_start_a_round() {
        let joined =
            "11: veth115i0@if2: <BROADCAST,MULTICAST,UP,LOWER_UP> mtu 1500 master vmbr0 state UP";
        assert!(about_bridge(joined, "vmbr0"));
        assert!(!about_bridge(joined, "vmbr1"), "reason: other_bridge_event");
        assert!(!about_bridge(
            "Deleted 11: veth115i0@if2: <BROADCAST> mtu 1500 master vmbr0",
            "vmbr0"
        ));
        assert!(!about_bridge(
            "12: eno2: <BROADCAST> mtu 1500 state DOWN",
            "vmbr0"
        ));
        assert!(!about_bridge("13: x: mtu 1500 master", "vmbr0"));
    }

    #[test]
    fn events_are_gathered_so_a_storm_is_five_rounds_a_second() {
        let mut p = Pacer::default();
        assert!(!p.take(0), "reason: round_without_event");
        p.event(0);
        p.event(150);
        assert!(!p.take(199), "reason: not_gathered");
        assert!(p.take(200), "reason: gathered_round_missing");
        assert!(!p.take(201), "reason: one_batch_two_rounds");
        // a storm: an event every 10 ms for a second gives at most five rounds in it
        let mut rounds = 0;
        let mut p = Pacer::default();
        for t in (0..1000).step_by(10) {
            p.event(t);
            if p.take(t) {
                rounds += 1;
            }
        }
        assert!(rounds <= 5, "reason: storm_rounds {rounds}");
        // and the events left are not lost: a round comes once the second has passed
        let due = p.due().expect("reason: storm_tail_lost");
        assert!(p.take(due), "reason: storm_tail_lost");
    }

    #[test]
    fn the_bridge_file_is_one_name_or_the_round_stops() {
        assert_eq!(bridge_from(None).as_deref(), Ok("vmbr0"));
        assert_eq!(bridge_from(Some("vmbr1\n")).as_deref(), Ok("vmbr1"));
        for bad in ["", "vmbr0; reboot", "a very long bridge name", "vm br0"] {
            assert_eq!(
                bridge_from(Some(bad)),
                Err("bridge_file_bad"),
                "reason: bad_bridge {bad}"
            );
        }
    }

    #[test]
    fn the_round_file_is_written_only_in_a_folder_no_one_else_writes() {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("aib-netisolate-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        fs::set_permissions(&d, fs::Permissions::from_mode(0o755)).unwrap();
        let me = fs::metadata(&d).unwrap().uid();
        write_round(&d, BOOK_NAME, "115 veth115i0 ok\n", me).unwrap();
        assert_eq!(
            fs::read_to_string(d.join(BOOK_NAME)).unwrap(),
            "115 veth115i0 ok\n"
        );
        assert_eq!(
            fs::metadata(d.join(BOOK_NAME)).unwrap().mode() & 0o777,
            0o644
        );
        fs::set_permissions(&d, fs::Permissions::from_mode(0o775)).unwrap();
        assert!(
            write_round(&d, BOOK_NAME, "x\n", me).is_err(),
            "reason: group_writable_folder"
        );
        fs::set_permissions(&d, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(
            write_round(&d, BOOK_NAME, "x\n", me + 1).is_err(),
            "reason: folder_of_another"
        );
        let _ = fs::remove_dir_all(&d);
    }
}
