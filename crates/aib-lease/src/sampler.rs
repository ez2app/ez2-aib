//! `aib-lease sample-loop`: the host card's numbers on a machine with no shell loop of ours
//! (a Windows test machine; PROPOSAL-host-windows-read-18992-1217, afb95 REVIEW-r45-18992-top
//! appendix 2). The same protocol as aibd's unix `REMOTE_LOOP`: one word per line on stdin,
//! `s` ⇒ [`round_lines`] then [`END`], `p` ⇒ [`END`] alone (no lease and no clean plan here),
//! anything else or EOF ⇒ exit 0. It starts by printing [`HELLO`] and [`END`], so the caller
//! writes nothing more until the program is really running (on Windows a `set /p` before it
//! reads the pipe and must not swallow a later line).
//!
//! Only sysinfo, no shell and no PowerShell (S101). One `System` lives across rounds, so CPU use
//! is the change since the last round: the first round has none, and nothing here sleeps
//! (ADR 0005). No temperature (sysinfo reads it through WMI, admin on most machines) and no
//! lease: absent stays absent. Every number is printed as read; the reader (aibd's
//! `host_sampler::read_round`) decides what is sane and drops the rest.
//!
//! not_yet_windows_verified: built and run on macOS / Linux only (sysinfo is cross-platform);
//! the real Windows walk is 9ad07's or the owner's.

use std::io::{BufRead, Read, Write};
use std::path::Path;

/// The end of every answer, as `REMOTE_LOOP`'s `@@end`.
pub const END: &str = "@@end";
/// The first answer: the loop runs and speaks this protocol's version 1.
pub const HELLO: &str = "AIB sampler 1";
/// The longest word line read; a longer one is no known word and ends the loop.
pub const LINE_MAX: usize = 512;

/// One round as read: `None` is not read (never printed as 0).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Round {
    pub cpu_pct: Option<f32>,
    /// (total, used) bytes.
    pub mem_b: Option<(u64, u64)>,
    /// (total, used) bytes; on Windows the page file.
    pub swap_b: Option<(u64, u64)>,
    /// (total, free) KiB of the disk holding the home folder.
    pub disk_kb: Option<(u64, u64)>,
    pub up_s: Option<u64>,
}

/// Where a round's numbers come from (sysinfo; a test gives fixed ones).
pub trait Source {
    fn read(&mut self) -> Round;
}

/// The os word, as the unix loop's `uname -s`.
pub fn os_word() -> &'static str {
    match std::env::consts::OS {
        "windows" => "Windows",
        "macos" => "Darwin",
        "linux" => "Linux",
        _ => "other",
    }
}

/// A round's `AIB <key> …` lines; a field not read has no line.
pub fn round_lines(r: &Round) -> Vec<String> {
    let mut v = vec![format!("AIB os {}", os_word())];
    if let Some(p) = r.cpu_pct.filter(|p| p.is_finite()) {
        v.push(format!("AIB cpu_pct {p:.1}"));
    }
    if let Some((t, u)) = r.mem_b {
        v.push(format!("AIB mem_b {t} {u}"));
    }
    if let Some((t, u)) = r.swap_b {
        v.push(format!("AIB swap_b {t} {u}"));
    }
    if let Some((t, f)) = r.disk_kb {
        v.push(format!("AIB disk_kb {t} {f}"));
    }
    if let Some(n) = r.up_s {
        v.push(format!("AIB up_s {n}"));
    }
    v
}

/// The loop: [`HELLO`], then one answer per word until a word that is not `s` / `p` or EOF.
/// 0 ended by its input; 1 the output is gone (the ssh closed).
pub fn sample_loop(mut input: impl BufRead, out: &mut impl Write, src: &mut impl Source) -> u8 {
    if say(out, &[HELLO.to_owned()]).is_err() {
        return 1;
    }
    loop {
        let mut buf = Vec::new();
        match input
            .by_ref()
            .take(LINE_MAX as u64)
            .read_until(b'\n', &mut buf)
        {
            Ok(0) | Err(_) => return 0,
            Ok(_) => {}
        }
        let lines = match String::from_utf8_lossy(&buf).trim_end() {
            "s" => round_lines(&src.read()),
            "p" => Vec::new(),
            _ => return 0,
        };
        if say(out, &lines).is_err() {
            return 1;
        }
    }
}

/// One answer: its lines, then [`END`], flushed (the reader waits for the end).
fn say(out: &mut impl Write, lines: &[String]) -> std::io::Result<()> {
    for l in lines {
        writeln!(out, "{l}")?;
    }
    writeln!(out, "{END}")?;
    out.flush()
}

/// sysinfo, one `System` across rounds.
pub struct SysSource {
    sys: sysinfo::System,
    rounds: u64,
}

impl SysSource {
    pub fn new() -> Option<SysSource> {
        sysinfo::System::new()
            .ok()
            .map(|sys| SysSource { sys, rounds: 0 })
    }
}

impl Source for SysSource {
    fn read(&mut self) -> Round {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        // the first refresh has nothing to compare with: no CPU in the first round
        let cpu_pct = (self.rounds > 0).then(|| self.sys.global_cpu_usage());
        self.rounds += 1;
        Round {
            cpu_pct,
            mem_b: Some((self.sys.total_memory(), self.sys.used_memory())),
            swap_b: Some((self.sys.total_swap(), self.sys.used_swap())),
            disk_kb: home_disk(),
            up_s: sysinfo::System::uptime().ok(),
        }
    }
}

/// (total, free) KiB of the disk whose mount point is the longest one holding the home folder
/// (`USERPROFILE` on Windows, else `HOME`); `None` when not found.
fn home_disk() -> Option<(u64, u64)> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    let home = Path::new(&home);
    let disks = sysinfo::Disks::new_with_refreshed_list().ok()?;
    disks
        .iter()
        .filter(|d| home.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map(|d| (d.total_space() / 1024, d.available_space() / 1024))
}

/// `aib-lease sample-loop`: 0 its input ended, 1 the system not read or the output gone,
/// 2 usage.
pub fn cli(argv: &[String]) -> u8 {
    if !argv.is_empty() {
        eprintln!("usage: aib-lease sample-loop");
        return 2;
    }
    let Some(mut src) = SysSource::new() else {
        eprintln!("aib-lease sample-loop: the system could not be read");
        return 1;
    };
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    sample_loop(stdin.lock(), &mut out, &mut src)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixed(u64);

    impl Source for Fixed {
        fn read(&mut self) -> Round {
            self.0 += 1;
            Round {
                cpu_pct: (self.0 > 1).then_some(37.5),
                mem_b: Some((16, 9)),
                swap_b: Some((4, 1)),
                disk_kb: None,
                up_s: Some(7),
            }
        }
    }

    fn run(input: &[u8], src: &mut impl Source) -> (u8, Vec<String>) {
        let mut out = Vec::new();
        let rc = sample_loop(input, &mut out, src);
        let text = String::from_utf8(out).unwrap();
        (rc, text.lines().map(str::to_owned).collect())
    }

    /// The protocol: hello, `s` a round, `p` only the end, any other word or EOF ends the loop
    /// (nothing after it is answered); a field not read has no line, never a 0.
    #[test]
    fn the_loop_answers_s_and_p_and_ends_at_any_other_word() {
        let (rc, l) = run(b"s\r\ns\np\nzz\ns\n", &mut Fixed(0));
        assert_eq!(rc, 0);
        let os = format!("AIB os {}", os_word());
        let want: Vec<String> = [
            HELLO,
            END,
            os.as_str(),
            "AIB mem_b 16 9",
            "AIB swap_b 4 1",
            "AIB up_s 7",
            END,
            os.as_str(),
            "AIB cpu_pct 37.5",
            "AIB mem_b 16 9",
            "AIB swap_b 4 1",
            "AIB up_s 7",
            END,
            END,
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(l, want);
        // EOF right after hello; an over-long line is no word
        assert_eq!(run(b"", &mut Fixed(0)), (0, vec![HELLO.into(), END.into()]));
        let long = [b's'; LINE_MAX + 1];
        assert_eq!(run(&long, &mut Fixed(0)).1.len(), 2);
        assert_eq!(cli(&["x".into()]), 2);
    }

    /// The real system: the first round has no CPU, the second has; memory and uptime are read.
    #[test]
    fn the_real_system_gives_cpu_from_the_second_round() {
        let mut src = SysSource::new().unwrap();
        let (rc, l) = run(b"s\ns\n", &mut src);
        assert_eq!(rc, 0);
        let rounds: Vec<&[String]> = l.split(|x| x == END).collect();
        assert_eq!(rounds.len(), 4, "{l:?}");
        let has = |r: &[String], k: &str| r.iter().any(|x| x.starts_with(&format!("AIB {k} ")));
        assert!(!has(rounds[1], "cpu_pct"), "{l:?}");
        assert!(has(rounds[2], "cpu_pct"), "{l:?}");
        for k in ["os", "mem_b", "swap_b", "up_s"] {
            assert!(has(rounds[1], k) && has(rounds[2], k), "{k}: {l:?}");
        }
    }
}
