//! macOS Seatbelt sandbox for a `copilot` work seat (`DESIGN-copilot-work-001c4-1214`).

use std::ffi::OsString;
use std::path::Path;

const WORK_SB: &str = include_str!("copilot_box_work.sb");
const GIT_SB: &str = include_str!("box_git.sb");

pub const SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";
const MACOS_MEASURED: &[u32] = &[15, 27];

pub fn macos_ok(version: &str) -> bool {
    version
        .trim()
        .split('.')
        .next()
        .and_then(|n| n.parse().ok())
        .is_some_and(|n: u32| MACOS_MEASURED.contains(&n))
}

#[derive(Debug, Clone, Copy)]
pub struct CopilotWorkBox<'a> {
    pub copilot_bin_dir: &'a Path,
    pub state: &'a Path,
    pub work: &'a Path,
    pub tmp: &'a Path,
    pub user_home: &'a Path,
    pub tunnel_port: u16,
}

pub fn work_words(b: &CopilotWorkBox<'_>, macos: Option<&str>) -> Result<Vec<OsString>, String> {
    let Some(ver) = macos else {
        return Err("copilot work sandbox is macOS-only so far (copilot_box)".to_owned());
    };
    if !macos_ok(ver) {
        return Err("copilot work sandbox not measured on this macOS".to_owned());
    }
    if b.tunnel_port == 0 {
        return Err("copilot work tunnel port missing (copilot_box)".to_owned());
    }
    for d in [b.copilot_bin_dir, b.state, b.work, b.tmp, b.user_home] {
        if !d.is_absolute() {
            return Err("copilot_box path must be absolute".to_owned());
        }
    }
    crate::work_folder::apart(b.work, &[b.state, b.tmp], b.user_home)
        .map_err(|e| format!("{e} (copilot_box)"))?;
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let home = |name: &str| crate::work_folder::in_home(b.user_home, name);
    let mut out = Vec::new();
    for (k, v) in [
        ("COPILOT_BIN_DIR", canon(b.copilot_bin_dir).into_os_string()),
        ("TOOLCHAINS", home(".rustup/toolchains").into_os_string()),
        ("CARGO_BIN", home(".cargo/bin").into_os_string()),
        ("CARGO_REGISTRY", home(".cargo/registry").into_os_string()),
        ("CARGO_GIT", home(".cargo/git").into_os_string()),
        ("STATE", canon(b.state).into_os_string()),
        ("TMP", canon(b.tmp).into_os_string()),
        ("WORK", canon(b.work).into_os_string()),
        ("USER_COPILOT", home(".copilot").into_os_string()),
        ("USER_SSH", home(".ssh").into_os_string()),
    ] {
        let mut arg = OsString::from(format!("-D{k}="));
        arg.push(v);
        out.push(arg);
    }
    let profile = format!(
        "{WORK_SB}\n(allow network-outbound (remote ip \"localhost:{}\"))\n",
        b.tunnel_port
    );
    out.push(OsString::from("-p"));
    out.push(OsString::from(profile));
    Ok(out)
}

#[derive(Debug, Clone, Copy)]
pub struct CopilotGitBox<'a> {
    pub work: &'a Path,
    pub git_dir: &'a Path,
    pub tmp: &'a Path,
}

pub fn git_words(g: &CopilotGitBox<'_>, macos: Option<&str>) -> Result<Vec<OsString>, String> {
    let Some(ver) = macos else {
        return Err("copilot git sandbox is macOS-only so far (copilot_box)".to_owned());
    };
    if !macos_ok(ver) {
        return Err("copilot git sandbox not measured on this macOS".to_owned());
    }
    if g.git_dir.parent() != Some(g.work)
        || g.git_dir.file_name().and_then(|s| s.to_str()) != Some(".git")
    {
        return Err("git_dir must be <work>/.git (copilot_box)".to_owned());
    }
    let mut out = Vec::new();
    for (k, v) in [
        ("WORK", g.work.as_os_str().to_owned()),
        ("GIT_DIR", g.git_dir.as_os_str().to_owned()),
        ("TMP", g.tmp.as_os_str().to_owned()),
    ] {
        let mut arg = OsString::from(format!("-D{k}="));
        arg.push(v);
        out.push(arg);
    }
    out.push(OsString::from("-p"));
    out.push(OsString::from(GIT_SB));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// `p` ("/x/…") as an absolute path on this platform: Windows needs a drive (r44, R16).
    fn abs(p: &str) -> String {
        if cfg!(windows) {
            format!("C:{p}")
        } else {
            p.to_owned()
        }
    }

    #[test]
    fn work_words_rejects_non_macos_and_zero_port() {
        // r44 (R16): the folders absolute on this platform (Windows: a drive)
        let p = |x: &str| PathBuf::from(abs(x));
        let (bin, state, work, tmp, home) = (
            p("/tmp/cbin"),
            p("/tmp/cstate"),
            p("/tmp/cwork"),
            p("/tmp/ctmp"),
            p("/Users/nobody"),
        );
        let b = CopilotWorkBox {
            copilot_bin_dir: &bin,
            state: &state,
            work: &work,
            tmp: &tmp,
            user_home: &home,
            tunnel_port: 12345,
        };
        assert!(work_words(&b, None).is_err());
        assert!(work_words(&b, Some("15.7.9")).is_ok());
        assert!(work_words(
            &CopilotWorkBox {
                tunnel_port: 0,
                ..b
            },
            Some("15.7.9")
        )
        .is_err());
        // a work folder that holds the home would open all of it
        for bad in ["/Users", "/Users/nobody"] {
            let bad = p(bad);
            assert!(
                work_words(&CopilotWorkBox { work: &bad, ..b }, Some("15.7.9")).is_err(),
                "reason: work_holds_home {bad:?}"
            );
        }
        let inner = p("/tmp/cstate/w");
        assert!(
            work_words(&CopilotWorkBox { work: &inner, ..b }, Some("15.7.9")).is_err(),
            "reason: work_in_state"
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn sandbox_exec_blocks_git_write_and_user_copilot_read() {
        let d = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(d.path()).unwrap();
        let cbin = root.join("cbin");
        let state = root.join("state");
        let work = root.join("work");
        let tmp = root.join("tmp");
        let home = root.join("home");
        for p in [&cbin, &state, &work, &tmp, &home] {
            std::fs::create_dir_all(p).unwrap();
        }
        std::fs::create_dir_all(work.join(".git")).unwrap();
        std::fs::create_dir_all(home.join(".copilot")).unwrap();
        std::fs::write(home.join(".copilot/config.json"), "secret").unwrap();

        let prefix = work_words(
            &CopilotWorkBox {
                copilot_bin_dir: &cbin,
                state: &state,
                work: &work,
                tmp: &tmp,
                user_home: &home,
                tunnel_port: 18080,
            },
            Some("15.7.9"),
        )
        .unwrap();

        let run_sh = |script: &str| {
            std::process::Command::new(SANDBOX_EXEC)
                .args(&prefix)
                .arg("/bin/bash")
                .arg("-c")
                .arg(script)
                .current_dir(&work)
                .status()
                .unwrap()
                .success()
        };

        assert!(run_sh("echo ok > work_file.txt"));
        assert!(!run_sh("echo bad > .git/config"));
        assert!(!run_sh("echo bad > .GIT/HEAD"));
        assert!(!run_sh(&format!(
            "cat {}/.copilot/config.json >/dev/null",
            home.display()
        )));

        let git_prefix = git_words(
            &CopilotGitBox {
                work: &work,
                git_dir: &work.join(".git"),
                tmp: &tmp,
            },
            Some("15.7.9"),
        )
        .unwrap();
        let run_git_sh = |script: &str| {
            std::process::Command::new(SANDBOX_EXEC)
                .args(&git_prefix)
                .arg("/bin/bash")
                .arg("-c")
                .arg(script)
                .current_dir(&work)
                .status()
                .unwrap()
                .success()
        };
        assert!(run_git_sh("echo ok > .git/probe_ok"));
        assert!(!run_git_sh("echo bad > work_file.txt"));
    }
}
