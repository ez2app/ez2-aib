// SPDX-License-Identifier: Apache-2.0
//! `aib-cloud-host site mask <code> --plan [--records dir]` — what one site's CT still
//! needs so that its users (and a customer's AI seat working as one of them) are not shown
//! the machine underneath or the platform it runs on (Andy 11-11; what and why:
//! `aib_cloud::mask`). **Read-only**: without `--plan` the command refuses.
//!
//! It reads the site's record, the CT's configuration (`pct config`), whether the CT runs
//! and, if it does, the mask hook's verdict; and on the host, whether the hook's wrapper is
//! the one this version installs. It prints:
//!
//! * `config_fixes` — keys of the CT's configuration to set, each with the step of opening
//!   a site it belongs to (`aib_cloud::mask::CONFIG_STEP`). A proposed hardware address
//!   is drawn fresh each time the plan is made; it is a proposal, nothing is kept.
//! * `ct_files` — files to write inside the CT (`aib_cloud::mask::FILES_STEP`); the
//!   user-namespace file is applied and read back right away (`then`, `read_back`), the CT
//!   already runs at that step. They are
//!   not read here: reading them means entering the customer's CT, which this plan does
//!   not do; they are listed every time and `site verify` / the red-team check judges them.
//! * `ct_remove` — files a platform template leaves that name the platform or its vendor
//!   (`aib_cloud::mask::PLATFORM_FILES`), to delete inside the CT at the same step;
//!   `site verify` S16 says none is there.
//! * `restart_needed` — the covers are put in place as the CT starts: a running CT that
//!   gets configuration fixes shows nothing new until it is restarted.
//! * `check_inside` and `cannot_hide` — what to read inside afterwards, and what no mask
//!   hides.
//!
//! The same fixes are owed after `site restore` (a restored configuration need not carry
//! the hook line or the local address — 33e28).
//!
//! * `other_nics` — network interfaces besides `net0`: not judged here, listed for a
//!   person.
//!
//! Exit: 0 nothing to change and, for a running CT, the verdict says masked; 1 something
//! to change, the running CT is not masked (its verdict file is not there), or another
//! interface is listed; 3 something could not be read, the verdict file included (the plan
//! says what); 2 a usage error.

use std::fs;
use std::time::Duration;

use aib_cloud::mask::{self, ConfigFix, PlanError};
use aib_cloud::site::parse_pct_config;
use serde_json::{json, Value};

use crate::probe::run_capture;
use crate::sitecreatecmd::Runner;
use crate::siteidentity::in_ct;

const RECORDS: &str = "/var/lib/ez2-cloud/sites";
/// Where the hook's wrapper is installed (the path `mask::HOOK_LINE` names).
const WRAPPER: &str = "/usr/local/sbin/ez2-ct-mask-hook";

/// What was read on the host for one site. `None` is "could not be read".
#[derive(Default)]
pub struct Seen {
    pub config: Option<String>,
    pub running: Option<bool>,
    /// The hook's verdict file, only read for a running CT: `Some(None)` when it is
    /// known not to be there (the hook did not run at this start), `None` when it could
    /// not be read (c477a, ct-mask2 L1).
    pub verdict: Option<Option<String>>,
    /// The wrapper as installed; `Some(None)` when it is known not to be there.
    pub wrapper: Option<Option<String>>,
}

/// What asks the host's root whether CT `ct` is masked: measured from outside the CT
/// (`ct mask-measure`), printing `ok <n>` or `NOT MASKED <why>` (r5 12-01: no verdict the
/// hook wrote is read any more).
pub fn measure_argv(ct: u32) -> Vec<String> {
    own(&[
        crate::sitecreaterun::HOST_BIN,
        "ct",
        "mask-measure",
        &ct.to_string(),
    ])
}

/// What prepares, as the host's root before a start, the files the hook mounts.
pub fn prepare_argv(ct: u32) -> Vec<String> {
    own(&[
        crate::sitecreaterun::HOST_BIN,
        "ct",
        "mask-prepare",
        &ct.to_string(),
    ])
}

/// `text` (a container's configuration file) with exactly one `lxc.hook.mount` line, the
/// mask's ([`mask::HOOK_LINE`]), at the end of the main section: `pct set` has no option
/// for it. Snapshot sections (from the first `[`) are left as they are.
pub fn with_hook_line(text: &str) -> String {
    let mut main = Vec::new();
    let mut rest = Vec::new();
    for line in text.lines() {
        if !rest.is_empty() || line.starts_with('[') {
            rest.push(line);
        } else if !line.starts_with("lxc.hook.mount:") {
            main.push(line);
        }
    }
    while main.last().is_some_and(|l| l.trim().is_empty()) {
        main.pop();
    }
    let mut out = String::new();
    for line in &main {
        out.push_str(line);
        out.push('\n');
    }
    out.push_str(mask::HOOK_LINE);
    out.push('\n');
    if !rest.is_empty() {
        out.push('\n');
        for line in rest {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// The files the mask writes inside a site CT named `hostname`, in the order written (the
/// same list [`plan_doc`] prints as `ct_files`). `None` when the name cannot stand in a
/// hosts file as it is.
pub fn ct_files(hostname: &str) -> Option<Vec<(&'static str, String)>> {
    Some(vec![
        (mask::HOSTS_KEEP_FILE, String::new()),
        ("/etc/hosts", mask::hosts_text(hostname)?),
        (mask::RESOLV_KEEP_FILE, String::new()),
        ("/etc/resolv.conf", mask::resolv_text()),
        ("/etc/motd", mask::MOTD_TEXT.to_owned()),
        ("/etc/issue", mask::ISSUE_TEXT.to_owned()),
        (mask::TIMESYNCD_FILE, mask::TIMESYNCD_TEXT.to_owned()),
    ])
}

/// The hook's wrapper on the host is the one this version installs. Without it the hook
/// line would make every start of the CT fail, so the line is not written (`mask_hook_missing`);
/// installing the wrapper is a host write made by a reviewed sheet before any opening.
pub fn wrapper_in_place(runner: &mut impl Runner) -> Result<(), String> {
    match runner.run(&own(&["cat", WRAPPER])) {
        Ok(t) if t == mask::HOOK_WRAPPER => Ok(()),
        Ok(_) => Err(format!(
            "mask_hook_missing: {WRAPPER} differs from this version's"
        )),
        Err(e) => Err(format!("mask_hook_missing: {WRAPPER}: {e}")),
    }
}

/// Inside a running CT: the hook's verdict says masked, and no new user namespaces can be
/// made — the limit the hook set reads 0 and an unprivileged user who tries is refused by
/// it ([`mask::USERNS_TRY`]). What the steps before the DNS and the entry check again: a
/// CT that is not masked must not be made reachable.
pub fn still_masked(runner: &mut impl Runner, ct: u32) -> Result<(), String> {
    let verdict = runner
        .run(&measure_argv(ct))
        .map_err(|e| format!("mask_unchecked: the measured mask of CT {ct}: {e}"))?;
    if !mask::result_is_masked(Some(&verdict)) {
        return Err(format!(
            "mask_not_masked: CT {ct} measured {:?}",
            verdict.trim()
        ));
    }
    let userns = runner
        .run(&in_ct(ct, &["cat", mask::USERNS_LIMIT]))
        .map_err(|e| format!("mask_unchecked: user namespaces in CT {ct}: {e}"))?;
    match mask::userns_closed(Some(&userns)) {
        Some(true) => {}
        Some(false) => {
            return Err(format!(
                "mask_userns_open: CT {ct} still allows new user namespaces"
            ))
        }
        None => {
            return Err(format!(
                "mask_unchecked: CT {ct} max_user_namespaces reads {:?}",
                userns.trim()
            ))
        }
    }
    let tried = runner
        .run(&in_ct(ct, &["sh", "-c", mask::USERNS_TRY]))
        .map_err(|e| format!("mask_unchecked: a user namespace tried in CT {ct}: {e}"))?;
    match mask::userns_try_refused(Some(&tried)) {
        Some(true) => Ok(()),
        Some(false) => Err(format!(
            "mask_userns_open: CT {ct}: an unprivileged user made a user namespace"
        )),
        None => Err(format!(
            "mask_unchecked: CT {ct}: a user namespace tried says {:?}",
            tried.trim()
        )),
    }
}

/// After the first start of a new site's CT: the hook's verdict, then the files of
/// [`ct_files`] written and each read back, the platform's own files removed and seen
/// gone, the user-namespace limit the hook set read back and tried ([`still_masked`]). Any
/// part that does not read back as written is an error with a `mask_` word; nothing here
/// is left half-said as done.
pub fn apply_in_ct(runner: &mut impl Runner, ct: u32, hostname: &str) -> Result<(), String> {
    let verdict = runner
        .run(&measure_argv(ct))
        .map_err(|e| format!("mask_unchecked: the measured mask of CT {ct}: {e}"))?;
    if !mask::result_is_masked(Some(&verdict)) {
        return Err(format!(
            "mask_not_masked: CT {ct} not masked at its start ({:?})",
            verdict.trim()
        ));
    }
    let files = ct_files(hostname)
        .ok_or_else(|| format!("mask_files_failed: {hostname:?} cannot stand in a hosts file"))?;
    let dir = mask::TIMESYNCD_FILE
        .rsplit_once('/')
        .map_or("/", |(d, _)| d);
    runner
        .run(&in_ct(ct, &["mkdir", "-p", dir]))
        .map_err(|e| format!("mask_files_failed: mkdir {dir}: {e}"))?;
    for (path, text) in &files {
        runner
            .run_input(
                &in_ct(ct, &["sh", "-c", "cat > \"$1\"", "sh", path]),
                text.as_bytes(),
            )
            .map_err(|e| format!("mask_files_failed: {path}: {e}"))?;
        let back = runner
            .run(&in_ct(ct, &["cat", path]))
            .map_err(|e| format!("mask_files_unchecked: {path}: {e}"))?;
        if back != *text {
            return Err(format!(
                "mask_files_not_written: {path} reads back otherwise"
            ));
        }
    }
    for path in mask::PLATFORM_FILES {
        runner
            .run(&in_ct(ct, &["rm", "-f", "--", path]))
            .map_err(|e| format!("mask_files_failed: rm {path}: {e}"))?;
        let there = runner
            .run(&in_ct(
                ct,
                &[
                    "sh",
                    "-c",
                    "if [ -e \"$1\" ] || [ -L \"$1\" ]; then echo yes; else echo no; fi",
                    "sh",
                    path,
                ],
            ))
            .map_err(|e| format!("mask_files_unchecked: {path}: {e}"))?;
        match there.trim() {
            "no" => {}
            "yes" => return Err(format!("mask_files_not_written: {path} is still there")),
            other => return Err(format!("mask_files_unchecked: {path}: {other:?}")),
        }
    }
    still_masked(runner, ct)
}

fn own(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|s| (*s).to_owned()).collect()
}

fn wrapper_word(w: &Option<Option<String>>) -> &'static str {
    match w {
        None => "unread",
        Some(None) => "missing",
        Some(Some(t)) if t == mask::HOOK_WRAPPER => "in_place",
        Some(Some(_)) => "differs",
    }
}

fn fix_json(f: &ConfigFix) -> Value {
    json!({ "key": f.key, "value": f.value, "why": f.why, "step": mask::CONFIG_STEP.as_str() })
}

/// The plan document and its exit code. Separate from [`cmd`] so it can be tested without
/// a host. `new_hwaddr` must be local (`mask::local_hwaddr`).
pub fn plan_doc(code: &str, ct: u32, seen: &Seen, new_hwaddr: &str) -> (Value, u8) {
    let cfg = seen
        .config
        .as_deref()
        .and_then(|t| parse_pct_config(t).ok());
    let fixes = cfg.as_deref().map(|c| mask::config_fixes(c, new_hwaddr));
    let hostname = cfg
        .as_deref()
        .and_then(|c| c.iter().find(|(k, _)| k == "hostname"))
        .map(|(_, v)| v.as_str());
    let hosts = hostname.and_then(mask::hosts_text);
    let verdict = match (seen.running, &seen.verdict) {
        (None, _) | (Some(true), None) => "unread",
        (Some(false), _) => "not_running",
        (Some(true), Some(v)) if mask::result_is_masked(v.as_deref()) => "masked",
        (Some(true), Some(_)) => "not_masked",
    };
    let others: Vec<&str> = cfg.as_deref().map(mask::other_nics).unwrap_or_default();
    let mut unread: Vec<&str> = Vec::new();
    let fixes_json = match &fixes {
        None => {
            unread.push("the CT's configuration");
            Value::Null
        }
        Some(Err(PlanError::NoNet0)) => {
            unread.push("the CT's network line (net0)");
            Value::Null
        }
        Some(Ok(list)) => Value::Array(list.iter().map(fix_json).collect()),
    };
    if seen.running.is_none() {
        unread.push("whether the CT runs");
    } else if verdict == "unread" {
        unread.push("the hook's verdict file");
    }
    if hosts.is_none() {
        unread.push("the CT's own name, for its hosts file");
    }
    let wrapper = wrapper_word(&seen.wrapper);
    if wrapper == "unread" {
        unread.push("the hook's wrapper on the host");
    }
    let to_change = matches!(&fixes, Some(Ok(list)) if !list.is_empty());
    let rc = if !unread.is_empty() {
        3
    } else if to_change || verdict == "not_masked" || wrapper != "in_place" || !others.is_empty() {
        1
    } else {
        0
    };
    let doc = json!({
        "plan": "site-mask",
        "site": code,
        "ct": ct,
        "level": "L2",
        "host_once": { "wrapper": WRAPPER, "now": wrapper, "text": mask::HOOK_WRAPPER },
        "config_fixes": fixes_json,
        "userns": {
            "set_by": "the hook, at every start", "step": mask::FILES_STEP.as_str(),
            "read_back": { "read": mask::USERNS_LIMIT, "want": "0" },
            "try": { "sh": mask::USERNS_TRY, "want": "refused" }
        },
        "ct_files": [
            { "path": mask::HOSTS_KEEP_FILE, "text": "", "step": mask::FILES_STEP.as_str() },
            { "path": "/etc/hosts", "text": hosts, "step": mask::FILES_STEP.as_str() },
            { "path": mask::RESOLV_KEEP_FILE, "text": "", "step": mask::FILES_STEP.as_str() },
            { "path": "/etc/resolv.conf", "text": mask::resolv_text(), "step": mask::FILES_STEP.as_str() },
            { "path": "/etc/motd", "text": mask::MOTD_TEXT, "step": mask::FILES_STEP.as_str() },
            { "path": "/etc/issue", "text": mask::ISSUE_TEXT, "step": mask::FILES_STEP.as_str() },
            { "path": mask::TIMESYNCD_FILE, "text": mask::TIMESYNCD_TEXT, "step": mask::FILES_STEP.as_str() },
        ],
        "ct_remove": mask::PLATFORM_FILES.iter().map(|p| json!({ "path": p, "step": mask::FILES_STEP.as_str() })).collect::<Vec<_>>(),
        "verdict": verdict,
        "other_nics": others,
        "restart_needed": to_change && seen.running == Some(true),
        "check_inside": mask::INSIDE_EXPECT.iter().map(|(what, want)| json!({ "read": what, "want": want })).collect::<Vec<_>>(),
        "cannot_hide": mask::CANNOT_HIDE,
        "unread": unread,
        "not_looked_at": ["the files inside the CT (not entered by this plan)"],
    });
    (doc, rc)
}

fn capture(program: &str, args: &[&str], seconds: u64) -> Option<String> {
    let mut cmd = crate::dns_check::host_command(program);
    cmd.args(args);
    run_capture(&mut cmd, Duration::from_secs(seconds)).ok()
}

fn random6() -> Result<[u8; 6], String> {
    use std::io::Read;
    let mut b = [0u8; 6];
    fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut b))
        .map_err(|e| format!("/dev/urandom: {e}"))?;
    Ok(b)
}

fn see(ct: u32) -> Seen {
    let id = ct.to_string();
    let running = match capture("pct", &["status", &id], 20)
        .as_deref()
        .map(str::trim)
    {
        Some("status: running") => Some(true),
        Some("status: stopped") => Some(false),
        _ => None,
    };
    let verdict = if running == Some(true) {
        Some(Some(crate::maskcmd::measured(ct)))
    } else {
        Some(None)
    };
    let wrapper = match fs::read_to_string(WRAPPER) {
        Ok(t) => Some(Some(t)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(None),
        Err(_) => None,
    };
    Seen {
        config: capture("pct", &["config", &id], 20),
        running,
        verdict,
        wrapper,
    }
}

pub fn cmd(args: &[String]) -> Result<u8, String> {
    let code = args
        .first()
        .filter(|a| !a.starts_with("--"))
        .ok_or("needs <site code>")?
        .clone();
    let mut records = RECORDS.to_owned();
    let mut plan_only = false;
    let mut it = args[1..].iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--plan" => plan_only = true,
            "--records" => records = it.next().ok_or("--records needs a dir")?.clone(),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    if !plan_only {
        return Err(
            "only --plan is available: changing a CT's configuration is a host write, made through a reviewed sheet"
                .to_owned(),
        );
    }
    let spec = crate::quarantinecmd::load_spec(&code, &records)?;
    let seen = see(spec.ct);
    let (doc, rc) = plan_doc(&spec.code, spec.ct, &seen, &mask::local_hwaddr(random6()?));
    println!(
        "{}",
        serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?
    );
    Ok(rc)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    const NEW: &str = "02:11:22:33:44:55";

    /// A CT for [`apply_in_ct`]: files as written unless `garble` names one, the
    /// platform file still there when `platform_left`.
    struct Ct {
        files: std::collections::HashMap<String, String>,
        garble: Option<&'static str>,
        platform_left: bool,
        limit: &'static str,
        tried: &'static str,
    }

    impl Runner for Ct {
        fn run(&mut self, argv: &[String]) -> Result<String, String> {
            let a: Vec<&str> = argv.iter().map(String::as_str).collect();
            match a.as_slice() {
                [_, "ct", "mask-measure", _] => Ok("ok 3\n".to_owned()),
                [.., "cat", "/proc/sys/user/max_user_namespaces"] => Ok(self.limit.to_owned()),
                [.., "sh", "-c", t] if *t == mask::USERNS_TRY => Ok(self.tried.to_owned()),
                [.., "cat", path] if self.garble == Some(*path) => Ok("other\n".to_owned()),
                [.., "cat", path] => self.files.get(*path).cloned().ok_or("no file".to_owned()),
                [.., "sh", "-c", _, "sh", _] if self.platform_left => Ok("yes\n".to_owned()),
                [.., "sh", "-c", _, "sh", _] => Ok("no\n".to_owned()),
                _ => Ok(String::new()),
            }
        }
        fn run_input(&mut self, argv: &[String], input: &[u8]) -> Result<String, String> {
            let path = argv.last().cloned().unwrap_or_default();
            self.files
                .insert(path, String::from_utf8(input.to_vec()).unwrap());
            Ok(String::new())
        }
    }

    fn ct(garble: Option<&'static str>, platform_left: bool) -> Ct {
        Ct {
            files: std::collections::HashMap::new(),
            garble,
            platform_left,
            limit: "0\n",
            tried: "refused\n",
        }
    }

    /// The limit the hook set reads 0 and an unprivileged user is refused by it: closed.
    /// Another number, a user namespace made, or nothing to try with is not (create r8:
    /// the limit was never set and nothing but a read said so).
    #[test]
    fn the_user_namespace_limit_is_read_back_and_tried() {
        let with = |limit, tried| Ct {
            limit,
            tried,
            ..ct(None, false)
        };
        assert_eq!(still_masked(&mut with("0\n", "refused\n"), 131), Ok(()));
        let e = apply_in_ct(&mut with("2147483647\n", "refused\n"), 131, "s-abc123").unwrap_err();
        assert!(e.starts_with("mask_userns_open: "), "{e}");
        let e = still_masked(&mut with("0\n", "made\n"), 131).unwrap_err();
        assert!(e.starts_with("mask_userns_open: "), "{e}");
        for tried in ["missing\n", "other\n", ""] {
            let e = still_masked(&mut with("0\n", tried), 131).unwrap_err();
            assert!(e.starts_with("mask_unchecked: "), "{tried:?} {e}");
        }
        let e = still_masked(&mut with("", "refused\n"), 131).unwrap_err();
        assert!(e.starts_with("mask_unchecked: "), "{e}");
    }

    /// Every file reads back as written and the platform file is gone: done. A file that
    /// reads back otherwise, or a platform file still there, is not.
    #[test]
    fn the_files_inside_must_read_back() {
        assert_eq!(apply_in_ct(&mut ct(None, false), 131, "s-abc123"), Ok(()));
        let e = apply_in_ct(&mut ct(Some("/etc/hosts"), false), 131, "s-abc123").unwrap_err();
        assert!(e.starts_with("mask_files_not_written: /etc/hosts"), "{e}");
        let e = apply_in_ct(&mut ct(None, true), 131, "s-abc123").unwrap_err();
        assert!(
            e.starts_with("mask_files_not_written: /etc/appliance.info"),
            "{e}"
        );
    }

    /// One hook line, the mask's, at the end of the main section: another hook and a
    /// second copy go, a snapshot keeps its own lines.
    #[test]
    fn the_hook_line_is_written_once_in_the_main_section() {
        let text = "arch: amd64\nlxc.hook.mount: /tmp/other\nmemory: 512\nlxc.hook.mount: /usr/local/sbin/ez2-ct-mask-hook\n\n[snap1]\nlxc.hook.mount: /tmp/old\n";
        let out = with_hook_line(text);
        assert_eq!(
            out,
            format!(
                "arch: amd64\nmemory: 512\n{}\n\n[snap1]\nlxc.hook.mount: /tmp/old\n",
                mask::HOOK_LINE
            )
        );
        assert_eq!(with_hook_line(&out), out, "written again: the same");
    }

    /// A masked CT config as the host reads it.
    const MASKED_CONFIG: &str = "arch: amd64\nhostname: s-abc123\nlxc.hook.mount: /usr/local/sbin/ez2-ct-mask-hook\nnameserver: 1.1.1.1\nnet0: name=eth0,bridge=vmbr1,hwaddr=06:AA:BB:CC:DD:EE,ip=10.77.0.9/24,gw=10.77.0.1,type=veth\nsearchdomain: invalid\n"; // ip-literal-ok: sample CT config with a public resolver, never a host of ours

    fn masked_config() -> String {
        MASKED_CONFIG.to_owned()
    }

    fn seen(config: Option<String>, running: Option<bool>, verdict: Option<&str>) -> Seen {
        Seen {
            config,
            running,
            verdict: Some(verdict.map(str::to_owned)),
            wrapper: Some(Some(mask::HOOK_WRAPPER.to_owned())),
        }
    }

    #[test]
    fn a_masked_running_site_has_nothing_to_do() {
        let (doc, rc) = plan_doc(
            "s-abc123",
            119,
            &seen(Some(masked_config()), Some(true), Some("ok 40\n")),
            NEW,
        );
        assert_eq!(rc, 0, "{doc}");
        assert_eq!(doc["config_fixes"], json!([]));
        assert_eq!(doc["verdict"], "masked");
        assert_eq!(doc["restart_needed"], false);
        assert!(doc["ct_files"][1]["text"]
            .as_str()
            .unwrap()
            .contains("s-abc123"));
    }

    #[test]
    fn a_running_site_without_its_covers_is_not_done() {
        let (doc, rc) = plan_doc(
            "s-abc123",
            119,
            &seen(
                Some(masked_config()),
                Some(true),
                Some("NOT MASKED cpuinfo\n"),
            ),
            NEW,
        );
        assert_eq!(rc, 1);
        assert_eq!(doc["verdict"], "not_masked");
        let (_, rc) = plan_doc(
            "s-abc123",
            119,
            &seen(Some(masked_config()), Some(true), None),
            NEW,
        );
        assert_eq!(rc, 1, "no verdict file is not masked");
    }

    #[test]
    fn fixes_on_a_running_site_need_a_restart_and_name_their_step() {
        let platform = masked_config().replace("06:AA:BB:CC:DD:EE", "BC:24:11:00:00:09");
        let (doc, rc) = plan_doc(
            "s-abc123",
            119,
            &seen(Some(platform.clone()), Some(true), Some("ok 40\n")),
            NEW,
        );
        assert_eq!(rc, 1);
        assert_eq!(doc["config_fixes"][0]["key"], "net0");
        assert_eq!(doc["config_fixes"][0]["step"], "limits");
        assert!(doc["config_fixes"][0]["value"]
            .as_str()
            .unwrap()
            .contains("hwaddr=02:11:22:33:44:55"));
        assert_eq!(doc["restart_needed"], true);
        let (doc, _) = plan_doc(
            "s-abc123",
            119,
            &seen(Some(platform), Some(false), None),
            NEW,
        );
        assert_eq!(
            doc["restart_needed"], false,
            "a stopped CT takes them at its next start"
        );
        assert_eq!(doc["verdict"], "not_running");
    }

    #[test]
    fn what_could_not_be_read_is_said_and_is_not_a_pass() {
        let (doc, rc) = plan_doc("s-abc123", 119, &seen(None, Some(false), None), NEW);
        assert_eq!(rc, 3);
        assert!(doc["config_fixes"].is_null());
        assert!(doc["unread"]
            .as_array()
            .unwrap()
            .iter()
            .any(|u| u == "the CT's configuration"));
        let no_net = "hostname: s-abc123\n".to_owned();
        let (_, rc) = plan_doc("s-abc123", 119, &seen(Some(no_net), Some(false), None), NEW);
        assert_eq!(rc, 3);
        let (_, rc) = plan_doc(
            "s-abc123",
            119,
            &seen(Some(masked_config()), None, None),
            NEW,
        );
        assert_eq!(rc, 3);
        let mut s = seen(Some(masked_config()), Some(false), None);
        s.wrapper = None;
        assert_eq!(plan_doc("s-abc123", 119, &s, NEW).1, 3);
    }

    #[test]
    fn a_wrapper_missing_or_older_is_owed_on_the_host() {
        for (w, word) in [
            (Some(None), "missing"),
            (Some(Some("#!/bin/sh\nexit 0\n".to_owned())), "differs"),
        ] {
            let mut s = seen(Some(masked_config()), Some(false), None);
            s.wrapper = w;
            let (doc, rc) = plan_doc("s-abc123", 119, &s, NEW);
            assert_eq!(doc["host_once"]["now"], word);
            assert_eq!(rc, 1, "{word}");
        }
    }

    #[test]
    fn without_plan_nothing_is_done() {
        let e = cmd(&["s-abc123".to_owned()]).unwrap_err();
        assert!(e.contains("only --plan"), "{e}");
    }

    #[test]
    fn a_verdict_that_cannot_be_read_is_not_a_finding_of_not_masked() {
        let mut s = seen(Some(masked_config()), Some(true), None);
        s.verdict = None;
        let (doc, rc) = plan_doc("s-abc123", 119, &s, NEW);
        assert_eq!(rc, 3);
        assert_eq!(doc["verdict"], "unread");
        assert!(doc["unread"]
            .as_array()
            .unwrap()
            .iter()
            .any(|u| u == "the hook's verdict file"));
    }

    #[test]
    fn another_nic_needs_a_person_and_the_sysctl_is_read_back() {
        let two = masked_config() + "net1: name=eth1,bridge=vmbr0,hwaddr=BC:24:11:00:00:01\n";
        let (doc, rc) = plan_doc("s-abc123", 119, &seen(Some(two), Some(false), None), NEW);
        assert_eq!(rc, 1);
        assert_eq!(doc["other_nics"], json!(["net1"]));
        assert_eq!(doc["userns"]["read_back"]["want"], "0");
        assert_eq!(doc["userns"]["try"]["want"], "refused");
        assert!(doc["ct_files"]
            .as_array()
            .unwrap()
            .iter()
            .all(|f| !f["path"].as_str().unwrap().starts_with("/etc/sysctl.d/")));
    }

    #[test]
    fn the_plan_writes_a_neutral_resolver_file_and_removes_the_platform_files() {
        let (doc, _) = plan_doc(
            "s-abc123",
            119,
            &seen(Some(masked_config()), Some(false), None),
            NEW,
        );
        let files = doc["ct_files"].as_array().unwrap();
        let text_of = |path: &str| {
            files
                .iter()
                .find(|f| f["path"] == path)
                .and_then(|f| f["text"].as_str())
                .map(str::to_owned)
        };
        let rv = text_of("/etc/resolv.conf").unwrap();
        assert!(rv.contains("search invalid\n") && !rv.contains("PVE"));
        assert_eq!(text_of(mask::RESOLV_KEEP_FILE).as_deref(), Some(""));
        assert_eq!(text_of("/etc/motd").as_deref(), Some(""));
        assert_eq!(
            text_of(mask::TIMESYNCD_FILE).as_deref(),
            Some(mask::TIMESYNCD_TEXT)
        );
        assert_eq!(doc["ct_remove"][0]["path"], "/etc/appliance.info");
        assert_eq!(doc["ct_remove"][0]["step"], "identity");
    }
}
