//! The host's [`PushHost`]: each container step of a stage push as one argument list (pure,
//! tested here), run with its own time limit (afb95 N1) through [`crate::probe`].
//!
//! Every step runs as the site's own user (afb95 R30, N4): `pct exec <ct> -- env -i … runuser -u
//! <site> -- env -i …` with the site code `s-…` (not the container code: aeb5c X1), the host's
//! own environment emptied too. Root inside the container runs one thing only: `systemctl
//! reload <service>` ([`reload_step`]), which reads and writes no file of the site.
//!
//! [`RELOAD`] is filled from the A8 readback (the dev site's read-only sheet, P1 / P2): PHP 8.5
//! FPM, its unit's reload sends USR2; opcache revalidates every 2 s, so a reload is still asked
//! (5b560 12-08: the conservative choice). UNVERIFIED still: the wp-cli forms, the tools'
//! versions. What a step sees that does not match is a failure, never a guess (5b560 01:4x).
//! The home page is asked over http only: the A8 readback (the dev site's read-only sheet, P3 /
//! P3F) found the container's nginx on IPv4 port 80 alone, TLS at the host; https and ::1 inside
//! the container answer 000.

use crate::site_push_run::{Health, PushHost, PushJob, OLD_MAX};
use std::process::Command;
use std::time::Duration;

pub const WP_CLI: &str = "/usr/local/bin/wp";
/// the host's own path for `pct`
const HOST_PATH: &str = "PATH=/usr/sbin:/usr/bin:/sbin:/bin";
/// the site user's path inside the container
const SITE_PATH: &str = "PATH=/usr/bin:/bin";

const HEALTH_SECS: u64 = 20;
const STEP_SECS: u64 = 60;
const TAR_SECS: u64 = 300;
/// the home page read for the fatal marks, at most
const PAGE_MAX: usize = 2 * 1024 * 1024;
/// `sha256sum -z` of at most 8000 files with names of at most 16 × 128 bytes
const LIST_MAX: usize = 8000 * (64 + 2 + 16 * 129 + 1);
const SMALL_MAX: usize = 64 * 1024;

/// `-z`-listing of the slug's folder: `ABSENT` (no NUL, never a sums line) when it is not there;
/// a link where the folder should be, or anything else not a folder, is an error.
pub const FILES_SH: &str = r#"cd "$1" || exit 4; if [ -L "$2" ]; then exit 5; fi; if [ ! -e "$2" ]; then printf ABSENT; exit 0; fi; [ -d "$2" ] || exit 6; exec find "$2" -type f -exec sha256sum -z -- {} +"#;
/// what in the slug's folder is no plain file: find's letter (`d`, `l`, …) and the path, NUL-ended;
/// nothing when there is no folder
const SHAPE_SH: &str = r#"cd "$1" || exit 4; if [ ! -e "$2" ] && [ ! -L "$2" ]; then exit 0; fi; exec find "$2" ! -type f -printf '%y%p\0'"#;
/// remove the NUL-ended names on standard input: a file, or (`/` at its end) a folder if it is
/// empty. Each is looked at once more: a link, itself or above it, ends the step before the file
/// goes (a folder is left).
const RM_SH: &str = r#"cd "$1" || exit 4; exec xargs -0r sh -c 'for f do case $f in */) d=1;; *) d=;; esac; p=${f%/}; while :; do if [ -L "$p" ]; then [ -n "$d" ] && continue 2; exit 255; fi; case $p in */*) p=${p%/*};; *) break;; esac; done; if [ -n "$d" ]; then rmdir -- "$f" 2>/dev/null; else rm -f -- "$f" || exit 255; fi; done; exit 0' sh"#;
/// WordPress's own page for a fatal error (wp_die from the fatal error handler); UNVERIFIED wording
pub const FATAL_MARKS: [&str; 2] = [
    "There has been a critical error on this website",
    "<b>Fatal error</b>",
];

fn kind_dir(job: &PushJob) -> String {
    format!("/var/www/{}/wp-content/{}s", job.site, job.kind)
}

fn owned(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| (*s).to_owned()).collect()
}

/// `cmd` as the site's own user in its container, both environments emptied.
pub fn as_site(job: &PushJob, cmd: &[&str]) -> Vec<String> {
    in_site(job.vmid, &job.site, cmd)
}

/// [`as_site`] for a site named by its container and its code.
pub fn in_site(vmid: u32, site: &str, cmd: &[&str]) -> Vec<String> {
    let ct = vmid.to_string();
    let mut v = owned(&[
        "pct",
        "exec",
        &ct,
        "--",
        "env",
        "-i",
        HOST_PATH,
        "LC_ALL=C",
        "runuser",
        "-u",
        site,
        "--",
        "env",
        "-i",
        SITE_PATH,
        "LC_ALL=C",
        "HOME=/nonexistent",
    ]);
    v.extend(owned(cmd));
    v
}

/// After a push lands, how the site's PHP sees the new files (MEASURE-site-push-ct-readonly r2
/// §2: services / opcache); [`RELOAD`] holds the A8 readback's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reload {
    /// not read yet: every reload refuses, so no push passes (the package is put back)
    NotMeasured,
    /// opcache reads changed files by itself (validate_timestamps on, a short revalidate_freq)
    NotNeeded,
    /// `systemctl reload <service>` in the site's container
    Service(&'static str),
}

/// Filled from the A8 readback, nothing else: never a guessed service name (5b560 01:4x).
/// A8: `php8.5-fpm`, ExecReload = kill -USR2 (a graceful reload: workers finish their request).
/// One value for every site this program pushes to, read on one container only (the dev site's):
/// a container with another PHP needs this changed, or the reload fails and the push is put back
/// (aeb5c 09bb963815 N2).
pub const RELOAD: Reload = Reload::Service("php8.5-fpm");

/// The only service names a reload takes: the PHP-FPM of one PHP version, Apache, OpenLiteSpeed.
/// Anything else (a name from a wrong edit, `ssh`, a path, an argument) is refused, not run.
pub fn service_ok(s: &str) -> bool {
    if matches!(s, "apache2" | "lsws") {
        return true;
    }
    let Some(v) = s.strip_prefix("php").and_then(|r| r.strip_suffix("-fpm")) else {
        return false;
    };
    let mut parts = v.split('.');
    let num = |p: Option<&str>| {
        p.is_some_and(|p| (1..=2).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))
    };
    num(parts.next()) && num(parts.next()) && parts.next().is_none()
}

/// The reload step for `how`: refused while not measured or for a name outside
/// [`service_ok`]; nothing to run when not needed; else root's `systemctl reload` in the site's
/// container, the host's environment emptied. Root runs the service manager only: no file of the
/// site is read or written by it (afb95 R30).
pub fn reload_step(how: Reload, job: &PushJob) -> Result<Option<Vec<String>>, ()> {
    match how {
        Reload::NotMeasured => {
            eprintln!("site push: reload not measured yet (A8)");
            Err(())
        }
        Reload::NotNeeded => Ok(None),
        Reload::Service(s) if service_ok(s) => {
            let ct = job.vmid.to_string();
            Ok(Some(owned(&[
                "pct",
                "exec",
                &ct,
                "--",
                "env",
                "-i",
                HOST_PATH,
                "LC_ALL=C",
                "systemctl",
                "reload",
                "--",
                s,
            ])))
        }
        Reload::Service(s) => {
            eprintln!("site push: reload service {s:?} is not one a reload takes");
            Err(())
        }
    }
}

/// The home page through the site's own server, as the site's user: the body, then a last line
/// with the status code. `-q`: no curlrc (afb95 N3). `http://127.0.0.1/` with the site's Host:
/// the container's own nginx on its only listener (A8 P3F Http, see the module head).
pub fn health_argv(job: &PushJob) -> Vec<String> {
    let max = PAGE_MAX.to_string();
    let secs = (HEALTH_SECS - 5).to_string();
    let c = owned(&[
        "curl",
        "-q",
        "-s",
        "--max-time",
        &secs,
        "--max-filesize",
        &max,
        "-o",
        "-",
        "-w",
        "\n%{http_code}",
        "-H",
        &format!("Host: {}", job.domain),
        "http://127.0.0.1/",
    ]);
    let c: Vec<&str> = c.iter().map(String::as_str).collect();
    as_site(job, &c)
}

pub fn free_argv(job: &PushJob) -> Vec<String> {
    as_site(job, &["df", "-Pk", &format!("/var/www/{}", job.site)])
}

pub fn files_argv(job: &PushJob) -> Vec<String> {
    as_site(
        job,
        &["sh", "-c", FILES_SH, "sh", &kind_dir(job), &job.slug],
    )
}

pub fn shape_argv(job: &PushJob) -> Vec<String> {
    as_site(
        job,
        &["sh", "-c", SHAPE_SH, "sh", &kind_dir(job), &job.slug],
    )
}

/// the files named on standard input (NUL-ended, taken as they are) as a tar, each with its bytes
pub fn save_old_argv(job: &PushJob) -> Vec<String> {
    as_site(
        job,
        &[
            "tar",
            "-c",
            "--hard-dereference",
            "--no-recursion",
            "-f",
            "-",
            "-C",
            &kind_dir(job),
            "--null",
            "--verbatim-files-from",
            "-T",
            "-",
        ],
    )
}

/// a tar on standard input compared with the site: each name on a line, an error when one differs
pub fn same_argv(job: &PushJob) -> Vec<String> {
    as_site(
        job,
        &[
            "tar",
            "-d",
            "-v",
            "--quoting-style=literal",
            "-f",
            "-",
            "-C",
            &kind_dir(job),
        ],
    )
}

/// a tar on standard input into `<kind>s/`: ownership and modes are the site user's own
pub fn unpack_argv(job: &PushJob) -> Vec<String> {
    as_site(
        job,
        &[
            "tar",
            "-x",
            "--no-same-owner",
            "--no-same-permissions",
            "-f",
            "-",
            "-C",
            &kind_dir(job),
        ],
    )
}

pub fn remove_argv(job: &PushJob) -> Vec<String> {
    as_site(job, &["sh", "-c", RM_SH, "sh", &kind_dir(job)])
}

/// Names as [`save_old_argv`] and [`remove_argv`] read them.
fn nul(names: &[String], end: &str) -> Vec<u8> {
    let all: String = names.iter().map(|n| format!("{n}{end}\0")).collect();
    all.into_bytes()
}

/// One of root's own tars, whole.
fn read_tar(from: &std::path::Path) -> Result<Vec<u8>, ()> {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    let f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(nix::libc::O_NOFOLLOW)
        .open(from)
        .map_err(|_| ())?;
    let mut b = Vec::new();
    f.take(OLD_MAX + 1).read_to_end(&mut b).map_err(|_| ())?;
    if b.len() as u64 > OLD_MAX {
        return Err(());
    }
    Ok(b)
}

/// `wp <kind> is-active <slug>` in plan §1's safe form: as the site's user first, then an empty
/// environment, no config file, no packages, no plugin or theme loaded.
pub fn active_argv(job: &PushJob) -> Vec<String> {
    let ct = job.vmid.to_string();
    let path = format!("--path=/var/www/{}", job.site);
    owned(&[
        "pct",
        "exec",
        &ct,
        "--",
        "env",
        "-i",
        HOST_PATH,
        "LC_ALL=C",
        "runuser",
        "-u",
        &job.site,
        "--",
        "env",
        "-i",
        SITE_PATH,
        "LC_ALL=C",
        "HOME=/nonexistent",
        "WP_CLI_CONFIG_PATH=/dev/null",
        "WP_CLI_PACKAGES_DIR=/nonexistent",
        WP_CLI,
        "--skip-packages",
        "--skip-plugins",
        "--skip-themes",
        &path,
        &job.kind,
        "is-active",
        &job.slug,
    ])
}

/// The page and its code as [`health_argv`] prints them: 2xx / 3xx without a fatal mark is up;
/// anything else, or a last line that is not a code, is broken.
pub fn health_of(out: &[u8]) -> Health {
    let Some(cut) = out.iter().rposition(|&b| b == b'\n') else {
        return Health::Broken;
    };
    let (page, code) = (&out[..cut], &out[cut + 1..]);
    let code: u16 = match std::str::from_utf8(code).ok().and_then(|c| c.parse().ok()) {
        Some(c) => c,
        None => return Health::Broken,
    };
    let page = String::from_utf8_lossy(page);
    if (200..400).contains(&code) && !FATAL_MARKS.iter().any(|m| page.contains(m)) {
        Health::Ok
    } else {
        Health::Broken
    }
}

/// Free KiB from `df -Pk`'s second line, fourth word.
pub fn free_of(out: &str) -> Option<u64> {
    let mut l = out.lines();
    let head = l.next()?;
    if !head.starts_with("Filesystem") {
        return None;
    }
    let row = l.next()?;
    if l.next().is_some() {
        return None;
    }
    row.split_whitespace().nth(3)?.parse().ok()
}

/// The host.
#[derive(Default)]
pub struct HostPush {
    /// The card that asked.
    pub card: Option<crate::cardcall::Planned>,
}

pub fn command(argv: &[String]) -> Command {
    let mut c = Command::new(&argv[0]);
    c.args(&argv[1..])
        .env_clear()
        .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin");
    c
}

fn run(argv: &[String], secs: u64, max: usize, input: &[u8]) -> Result<(Vec<u8>, bool), ()> {
    crate::probe::run_bytes_input(&mut command(argv), Duration::from_secs(secs), max, input)
        .map_err(|e| eprintln!("site push: {e}"))
}

/// All of a step's output, or an error when there was more than `max`.
fn all(argv: &[String], secs: u64, max: usize, input: &[u8]) -> Result<Vec<u8>, ()> {
    match run(argv, secs, max, input)? {
        (b, false) => Ok(b),
        (_, true) => Err(()),
    }
}

impl PushHost for HostPush {
    fn still(&mut self) -> Result<(), &'static str> {
        crate::site_operation_worker::card_still(self.card.as_ref())
    }

    fn health(&mut self, job: &PushJob) -> Result<Health, ()> {
        // a page over PAGE_MAX is not believed: broken, not an error of the step
        Ok(
            match run(&health_argv(job), HEALTH_SECS, PAGE_MAX + 8, b"") {
                Ok((b, false)) => health_of(&b),
                Ok((_, true)) | Err(()) => Health::Broken,
            },
        )
    }

    fn free_kib(&mut self, job: &PushJob) -> Result<u64, ()> {
        let b = all(&free_argv(job), STEP_SECS, SMALL_MAX, b"")?;
        free_of(std::str::from_utf8(&b).map_err(|_| ())?).ok_or(())
    }

    fn files(&mut self, job: &PushJob) -> Result<Option<Vec<u8>>, ()> {
        let b = all(&files_argv(job), STEP_SECS, LIST_MAX, b"")?;
        Ok((b != b"ABSENT").then_some(b))
    }

    fn shape(&mut self, job: &PushJob) -> Result<Vec<u8>, ()> {
        all(&shape_argv(job), STEP_SECS, LIST_MAX, b"")
    }

    fn save_old(
        &mut self,
        job: &PushJob,
        names: &[String],
        to: &mut dyn std::io::Write,
    ) -> Result<(), ()> {
        // one byte past the limit read and handed on: the caller's own count stops it
        let cap = usize::try_from(OLD_MAX + 1).map_err(|_| ())?;
        let (b, _) = run(&save_old_argv(job), TAR_SECS, cap, &nul(names, ""))?;
        to.write_all(&b).map_err(|_| ())
    }

    fn same(&mut self, job: &PushJob, from: &std::path::Path) -> Result<Vec<u8>, ()> {
        all(&same_argv(job), TAR_SECS, LIST_MAX, &read_tar(from)?)
    }

    // opcache looks at a changed file again after 2 s (A8)
    #[allow(clippy::disallowed_methods)]
    fn settle(&mut self) {
        std::thread::sleep(Duration::from_secs(3));
    }

    fn active(&mut self, job: &PushJob) -> Result<bool, ()> {
        let st = crate::probe::run_quiet(
            &mut command(&active_argv(job)),
            Duration::from_secs(STEP_SECS),
        )
        .map_err(|e| eprintln!("site push: wp: {e}"))?;
        match st.code() {
            Some(0) => Ok(true),
            Some(1) => Ok(false),
            _ => Err(()),
        }
    }

    fn unpack(&mut self, job: &PushJob, pkg: &[u8]) -> Result<(), ()> {
        all(&unpack_argv(job), TAR_SECS, SMALL_MAX, pkg).map(|_| ())
    }

    fn reload(&mut self, job: &PushJob) -> Result<(), ()> {
        match reload_step(RELOAD, job)? {
            None => Ok(()),
            Some(argv) => all(&argv, STEP_SECS, SMALL_MAX, b"").map(|_| ()),
        }
    }

    fn remove(&mut self, job: &PushJob, files: &[String], dirs: &[String]) -> Result<(), ()> {
        let list = [nul(files, ""), nul(dirs, "/")].concat();
        all(&remove_argv(job), STEP_SECS, SMALL_MAX, &list).map(|_| ())
    }

    // statvfs field types differ by platform (fsblkcnt_t / c_ulong): a no-op on one, needed on
    // another
    #[allow(clippy::useless_conversion)]
    fn root_free(&mut self, dir: &std::path::Path) -> Result<u64, ()> {
        let s = nix::sys::statvfs::statvfs(dir).map_err(|_| ())?;
        Ok(u64::from(s.blocks_available()).saturating_mul(u64::from(s.fragment_size())))
    }

    fn put_back(&mut self, job: &PushJob, from: &std::path::Path) -> Result<(), ()> {
        all(&unpack_argv(job), TAR_SECS, SMALL_MAX, &read_tar(from)?).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job() -> PushJob {
        PushJob {
            gate_tenant: "acmetrade".into(),
            serial: "0123456789abcdef".into(),
            tenant: "t-zz9zz9".into(),
            plan_id: "00".repeat(32),
            code: "abcdefgh".into(),
            site: "s-ab12cd".into(),
            vmid: 115,
            domain: "dev.example.test".into(),
            kind: "plugin".into(),
            slug: "shop-tools".into(),
            guard: false,
            pkg_sha256: "11".repeat(32),
            pkg_bytes: 1024,
        }
    }

    const HEAD: [&str; 17] = [
        "pct",
        "exec",
        "115",
        "--",
        "env",
        "-i",
        HOST_PATH,
        "LC_ALL=C",
        "runuser",
        "-u",
        "s-ab12cd",
        "--",
        "env",
        "-i",
        SITE_PATH,
        "LC_ALL=C",
        "HOME=/nonexistent",
    ];

    #[test]
    fn w4_every_step_runs_as_the_site_user_with_both_environments_emptied() {
        let j = job();
        let all = [
            health_argv(&j),
            free_argv(&j),
            files_argv(&j),
            shape_argv(&j),
            save_old_argv(&j),
            same_argv(&j),
            unpack_argv(&j),
            remove_argv(&j),
            active_argv(&j),
        ];
        for a in &all {
            assert_eq!(a[..HEAD.len()], HEAD, "reason: w4_as_site {a:?}");
            // no second way to root: no sudo, no su, no pct push
            assert!(
                !a.iter().any(|w| w == "sudo" || w == "su" || w == "push"),
                "reason: w4_no_root {a:?}"
            );
        }
        // the writes land under the site's own wp-content/<kind>s, nowhere else
        assert!(unpack_argv(&j).ends_with(&owned(&["-C", "/var/www/s-ab12cd/wp-content/plugins"])));
        // and the names come on standard input: no command line removes a folder with what is in it
        assert_eq!(
            remove_argv(&j)[HEAD.len()..],
            owned(&[
                "sh",
                "-c",
                RM_SH,
                "sh",
                "/var/www/s-ab12cd/wp-content/plugins"
            ]),
            "reason: w4_remove_by_name"
        );
        assert!(!RM_SH.contains("rm -r"), "reason: w4_no_rm_r");
        let u = unpack_argv(&j);
        assert!(
            u.contains(&"--no-same-owner".to_owned())
                && u.contains(&"--no-same-permissions".to_owned()),
            "reason: w4_tar_keeps_no_owner"
        );
        let mut t = job();
        t.kind = "theme".into();
        assert!(unpack_argv(&t).ends_with(&owned(&["-C", "/var/www/s-ab12cd/wp-content/themes"])));
        // aeb5c X1: the site's user and folder are its site code (as `site create` made them), never
        // the gate's container code
        assert_ne!(j.code, j.site, "reason: x1_fixture_tells_them_apart");
        assert!(
            free_argv(&j).ends_with(&owned(&["df", "-Pk", "/var/www/s-ab12cd"])),
            "reason: x1_free_on_the_site_folder"
        );
        for a in &all {
            assert!(
                !a.iter().any(|w| w.contains(&j.code)),
                "reason: x1_no_container_code {a:?}"
            );
        }
    }

    #[test]
    fn w9_wp_runs_in_the_safe_form() {
        let a = active_argv(&job());
        assert_eq!(a[..HEAD.len()], HEAD, "reason: w9_user_then_env");
        let rest = &a[HEAD.len()..];
        assert_eq!(
            rest,
            owned(&[
                "WP_CLI_CONFIG_PATH=/dev/null",
                "WP_CLI_PACKAGES_DIR=/nonexistent",
                WP_CLI,
                "--skip-packages",
                "--skip-plugins",
                "--skip-themes",
                "--path=/var/www/s-ab12cd",
                "plugin",
                "is-active",
                "shop-tools",
            ]),
            "reason: w9_wp_form"
        );
    }

    #[test]
    fn n3_curl_reads_no_curlrc_and_is_bounded() {
        let a = health_argv(&job());
        let c = &a[HEAD.len()..];
        assert_eq!(c[..2], owned(&["curl", "-q"]), "reason: n3_curl_q");
        assert!(
            c.windows(2).any(|w| w[0] == "--max-time"),
            "reason: n3_max_time"
        );
        assert!(
            c.windows(2).any(|w| w[0] == "--max-filesize"),
            "reason: n3_max_filesize"
        );
        assert!(c.contains(&"Host: dev.example.test".to_owned()));
    }

    #[test]
    fn health_reads_the_code_and_the_fatal_page() {
        assert_eq!(
            health_of(b"<html>shop</html>\n200"),
            Health::Ok,
            "reason: health_ok"
        );
        assert_eq!(health_of(b"\n301"), Health::Ok);
        assert_eq!(health_of(b"\n399"), Health::Ok);
        assert_eq!(
            health_of(b"oops\n500"),
            Health::Broken,
            "reason: health_5xx"
        );
        assert_eq!(health_of(b"\n400"), Health::Broken, "reason: health_4xx");
        assert_eq!(health_of(b"\n199"), Health::Broken);
        assert_eq!(
            health_of(b"\n000"),
            Health::Broken,
            "reason: health_no_answer"
        );
        // no line of its own for the code: never read as a code off the page's end
        assert_eq!(health_of(b"x200"), Health::Broken, "reason: health_no_line");
        assert_eq!(health_of(b"x\n20O"), Health::Broken);
        assert_eq!(
            health_of(b"<p>There has been a critical error on this website.</p>\n200"),
            Health::Broken,
            "reason: health_fatal_mark"
        );
    }

    #[test]
    fn free_reads_df_p() {
        let ok = "Filesystem     1024-blocks    Used Available Capacity Mounted on\n/dev/loop0        8191416 2066432   5689172      27% /\n";
        assert_eq!(free_of(ok), Some(5_689_172), "reason: df_fourth");
        assert_eq!(
            free_of("Not df at all\n/dev/loop0 8191416 2066432 5689172 27% /\n"),
            None,
            "reason: df_head"
        );
        assert_eq!(
            free_of(&format!("{ok}/dev/x 1 1 1 1% /x\n")),
            None,
            "reason: df_one_row"
        );
        assert_eq!(free_of("Filesystem\n/dev/loop0 1 2\n"), None);
    }

    fn sv(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| (*s).to_owned()).collect()
    }

    /// 5b560 / aeb5c M3: every step has its time and its output bounded, the step's whole group
    /// killed past either; the limits are the reviewed ones.
    #[test]
    fn host_steps_are_bounded_in_time_and_output() {
        // past its time: an error, promptly (the group killed, not waited for)
        let t0 = std::time::Instant::now();
        assert!(
            run(&sv(&["/bin/sh", "-c", "sleep 30"]), 1, 64, b"").is_err(),
            "reason: step_timeout"
        );
        assert!(
            t0.elapsed() < Duration::from_secs(10),
            "reason: step_timeout_prompt"
        );
        // more output than the step may give: an error, never the first part taken as all
        let ten = sv(&["/bin/sh", "-c", "printf 0123456789"]);
        assert!(all(&ten, 5, 9, b"").is_err(), "reason: step_output_cap");
        assert_eq!(all(&ten, 5, 10, b"").unwrap(), b"0123456789");
        // the environment is emptied but for PATH
        let env = all(&sv(&["/usr/bin/env"]), 5, SMALL_MAX, b"").unwrap();
        assert_eq!(
            env, b"PATH=/usr/sbin:/usr/bin:/sbin:/bin\n",
            "reason: step_env_cleared"
        );
        // the reviewed limits (design §2, afb95 N1)
        assert_eq!(
            (HEALTH_SECS, STEP_SECS, TAR_SECS, PAGE_MAX, SMALL_MAX),
            (20, 60, 300, 2 * 1024 * 1024, 64 * 1024),
            "reason: step_limits"
        );
    }

    /// The reload is the A8 readback's answer and nothing else: PHP 8.5's FPM, one listed name;
    /// not measured still refuses (every push put back), not needed runs nothing.
    #[test]
    fn the_reload_is_the_a8_readback_s_service() {
        assert_eq!(
            RELOAD,
            Reload::Service("php8.5-fpm"),
            "reason: reload_filled_from_a8"
        );
        assert!(
            matches!(reload_step(RELOAD, &job()), Ok(Some(ref a)) if a.last().map(String::as_str) == Some("php8.5-fpm")),
            "reason: reload_runs_the_measured_service"
        );
        assert!(
            reload_step(Reload::NotMeasured, &job()).is_err(),
            "reason: reload_not_measured"
        );
        assert_eq!(
            reload_step(Reload::NotNeeded, &job()),
            Ok(None),
            "reason: reload_not_needed"
        );
    }

    /// The reload runs one fixed form, and only for a service name of the short list.
    #[test]
    fn a_reload_runs_only_a_listed_service_in_the_site_s_container() {
        assert_eq!(
            reload_step(Reload::Service("php8.2-fpm"), &job()),
            Ok(Some(owned(&[
                "pct",
                "exec",
                "115",
                "--",
                "env",
                "-i",
                HOST_PATH,
                "LC_ALL=C",
                "systemctl",
                "reload",
                "--",
                "php8.2-fpm"
            ]))),
            "reason: reload_form"
        );
        for s in ["php8.2-fpm", "php7.4-fpm", "php8.10-fpm", "apache2", "lsws"] {
            assert!(service_ok(s), "reason: reload_listed {s}");
            assert!(reload_step(Reload::Service(s), &job()).is_ok());
        }
        for s in [
            "",
            "ssh",
            "php-fpm",
            "php8-fpm",
            "php8.2.1-fpm",
            "php123.2-fpm",
            "phpa.b-fpm",
            "php8.2-fpm ",
            "--now",
            "../php8.2-fpm",
            "php8.2-fpm;reboot",
            "apache2.service",
            "nginx",
        ] {
            assert!(!service_ok(s), "reason: reload_unlisted {s:?}");
            assert!(
                reload_step(Reload::Service(s), &job()).is_err(),
                "reason: reload_unlisted_refused {s:?}"
            );
        }
    }

    /// The home page is asked of the container's own nginx over http with the site's name (A8:
    /// port 80 only); never https, never by a name that leaves the container.
    #[test]
    fn the_home_page_is_asked_of_the_container_itself_over_http() {
        let h = health_argv(&job());
        let c = &h[HEAD.len()..];
        assert_eq!(c[..2], owned(&["curl", "-q"]), "reason: front_q");
        assert_eq!(
            c[c.len() - 3..],
            owned(&["-H", "Host: dev.example.test", "http://127.0.0.1/"]),
            "reason: front_http"
        );
        assert!(
            !c.iter()
                .any(|w| w.starts_with("https:") || w == "--resolve" || w == "-k"),
            "reason: front_no_https {c:?}"
        );
    }

    #[test]
    fn the_scripts_take_their_paths_as_arguments_only() {
        // the folder and slug are $1 / $2 of a fixed script, never spliced into it
        for s in [FILES_SH, SHAPE_SH, RM_SH] {
            assert!(!s.contains("shop-tools") && !s.contains("/var/www"));
        }
        let f = files_argv(&job());
        let n = f.len();
        assert_eq!(
            f[n - 4..],
            owned(&[
                FILES_SH,
                "sh",
                "/var/www/s-ab12cd/wp-content/plugins",
                "shop-tools"
            ])
        );
        assert!(
            FILES_SH.contains(r#"if [ -L "$2" ]; then exit 5; fi"#),
            "reason: files_no_link"
        );
        assert!(FILES_SH.contains("sha256sum -z"), "reason: files_nul");
    }

    /// The container's steps with this machine's own GNU tar, find and xargs, on a folder of the
    /// test's own.
    #[cfg(target_os = "linux")]
    struct Real(std::path::PathBuf);

    #[cfg(target_os = "linux")]
    impl Real {
        fn new(name: &str) -> Self {
            let d = std::env::temp_dir().join(format!("aib-back-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(d.join("plugins")).unwrap();
            Self(d)
        }
        fn put(&self, name: &str, body: &str) {
            let p = self.0.join("plugins").join(name);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, body).unwrap();
        }
        fn get(&self, name: &str) -> Option<String> {
            std::fs::read_to_string(self.0.join("plugins").join(name)).ok()
        }
        fn run(&self, argv: &[String], input: &[u8]) -> Result<Vec<u8>, ()> {
            let here = self.0.join("plugins").to_str().unwrap().to_owned();
            let a: Vec<String> = argv[HEAD.len()..]
                .iter()
                .map(|w| w.replace("/var/www/s-ab12cd/wp-content/plugins", &here))
                .collect();
            all(&a, 20, LIST_MAX, input)
        }
    }

    #[cfg(target_os = "linux")]
    impl Drop for Real {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_real_tar_saves_compares_and_puts_back_only_the_named_files() {
        let (r, j) = (Real::new("tar"), job());
        let names = owned(&[
            "shop-tools/- b c.php",
            "shop-tools/--version",
            "shop-tools/inc/中文.php",
            "shop-tools/one.php",
            "shop-tools/two.php",
        ]);
        for n in &names {
            r.put(n, "old");
        }
        let two = r.0.join("plugins/shop-tools/two.php");
        std::fs::remove_file(&two).unwrap();
        std::fs::hard_link(r.0.join("plugins/shop-tools/one.php"), &two).unwrap();
        r.put("shop-tools/own.log", "own");
        let tar = r.run(&save_old_argv(&j), &nul(&names, "")).unwrap();
        let want: String = names.iter().map(|n| format!("{n}\n")).collect();
        assert_eq!(
            r.run(&same_argv(&j), &tar),
            Ok(want.into_bytes()),
            "reason: names_as_given"
        );
        r.put("shop-tools/one.php", "other");
        assert!(r.run(&same_argv(&j), &tar).is_err(), "reason: differs");
        r.put("shop-tools/own.log", "own 2");
        for n in &names {
            let _ = std::fs::remove_file(r.0.join("plugins").join(n));
        }
        r.run(&unpack_argv(&j), &tar).unwrap();
        for n in &names {
            assert_eq!(r.get(n).as_deref(), Some("old"), "reason: back {n}");
        }
        assert_eq!(r.get("shop-tools/own.log").as_deref(), Some("own 2"));
        // a file gone: no tar taken for whole; no names: a tar of nothing
        let none = nul(&owned(&["shop-tools/none.php"]), "");
        assert!(r.run(&save_old_argv(&j), &none).is_err(), "reason: gone");
        let empty = r.run(&save_old_argv(&j), b"").unwrap();
        assert_eq!(r.run(&same_argv(&j), &empty), Ok(Vec::new()));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_real_remove_follows_no_link_and_takes_only_empty_folders() {
        use std::os::unix::fs::symlink;
        let (r, j) = (Real::new("rm"), job());
        let at = |n: &str| r.0.join("plugins").join(n);
        assert_eq!(r.run(&shape_argv(&j), b""), Ok(Vec::new()), "reason: none");
        for n in ["- a b.php", "inc/a.php", "logs/new.php", "logs/own.log"] {
            r.put(&format!("shop-tools/{n}"), "x");
        }
        r.put("other/inc/a.php", "other");
        symlink("../other", at("shop-tools/to-other")).unwrap();
        let shape = r.run(&shape_argv(&j), b"").unwrap();
        let mut seen: Vec<&str> = std::str::from_utf8(&shape)
            .unwrap()
            .split_terminator('\0')
            .collect();
        seen.sort_unstable();
        assert_eq!(
            seen,
            [
                "dshop-tools",
                "dshop-tools/inc",
                "dshop-tools/logs",
                "lshop-tools/to-other"
            ]
        );
        let ask = |files: &[&str], dirs: &[&str]| {
            [nul(&owned(files), ""), nul(&owned(dirs), "/")].concat()
        };
        // through the link: stopped, with what comes after it
        let through = ask(
            &["shop-tools/to-other/inc/a.php", "shop-tools/inc/a.php"],
            &[],
        );
        assert!(r.run(&remove_argv(&j), &through).is_err(), "reason: link");
        assert_eq!(r.get("other/inc/a.php").as_deref(), Some("other"));
        assert!(at("shop-tools/inc/a.php").exists(), "reason: stopped");
        let all = ask(
            &[
                "shop-tools/- a b.php",
                "shop-tools/inc/a.php",
                "shop-tools/logs/new.php",
                "shop-tools/not-there.php",
            ],
            &[
                "shop-tools/to-other/inc",
                "shop-tools/to-other",
                "shop-tools/logs",
                "shop-tools/inc",
                "shop-tools",
            ],
        );
        r.run(&remove_argv(&j), &all).unwrap();
        assert!(!at("shop-tools/- a b.php").exists() && !at("shop-tools/inc").exists());
        assert_eq!(r.get("shop-tools/logs/own.log").as_deref(), Some("x"));
        assert!(at("shop-tools/to-other").is_symlink() && at("other/inc/a.php").exists());
        r.run(&remove_argv(&j), b"").unwrap();
        // the folder itself a link: seen as one, and nothing behind it
        std::fs::remove_dir_all(at("shop-tools")).unwrap();
        symlink("other", at("shop-tools")).unwrap();
        assert_eq!(r.run(&shape_argv(&j), b""), Ok(b"lshop-tools\0".to_vec()));
    }
}
