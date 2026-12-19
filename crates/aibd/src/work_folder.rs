//! 重開時補核工作資料夾 (afb95 12-19): a seat that writes in its own folder (`work`, `site`) is
//! started only in a folder aibd made for it. The open asked that of a folder given to it; a seat
//! opened in another mode and changed to `work` afterwards was not asked again.
//!
//! - [`ok`] is the one rule: every start ([`crate::revive`]) asks it, and each way to such a mode
//!   ([`crate::perm_switch`], [`crate::perm_raise_act`], [`crate::seat_brand`]) asks it before the
//!   owner's window, so nobody signs for what will not start.
//! - Going down ([`fit`]): a folder that is not aibd's takes the seat to the lowest mode instead.
//! - Both names the seat folders ever had are aibd's (`seat-work`, `seat-work.noindex`:
//!   [`crate::folders`]), with everything under them (a seat's own, a tree made for it).

use crate::api::AppState;
use crate::perm_raise::Held;
use std::path::{Component, Path, PathBuf};

/// The seat works in a folder the person named, not one aibd made.
pub const OUTSIDE: &str = "work_cwd_outside_root";
/// The system does not say where the folder really is, and its name is not under aibd's.
pub const UNREAD: &str = "work_cwd_unread";
/// A codex work seat works in its own folder only (as at its open).
pub const CODEX_OWN: &str = "codex_work_own_folder";

/// What the person reads for a refusal of [`ok`].
pub fn words(code: &str) -> Option<&'static str> {
    Some(match code {
        OUTSIDE => "這一位開在你指定的資料夾,不能換成開發。請另開一位開發席。",
        CODEX_OWN => "這一位不在它自己的資料夾,Codex 換不成開發。請另開一位開發席。",
        UNREAD => "讀不出這一位的資料夾實際在哪裡,沒有換成開發。",
        _ => return None,
    })
}

/// The folders aibd makes seat folders in, as far as they are there.
fn roots(sessions: &Path) -> Vec<PathBuf> {
    let data = sessions.parent().unwrap_or(sessions);
    let noindex = format!("seat-work{}", crate::folders::SUFFIX);
    ["seat-work", noindex.as_str()]
        .iter()
        .map(|n| data.join(n))
        .filter(|p| p.is_dir())
        .collect()
}

/// Whether `cwd` is inside `root`. Where the system does not give a real path for one that is
/// there (some Windows drives), the names decide: no seat that was started is shut out for that.
fn inside(cwd: &Path, root: &Path, real: impl Fn(&Path) -> Option<PathBuf>) -> Option<bool> {
    match (real(cwd), real(root)) {
        (Some(c), Some(r)) => Some(c != r && c.starts_with(&r)),
        _ => {
            let plain = !cwd.components().any(|c| matches!(c, Component::ParentDir));
            (plain && cwd != root && cwd.starts_with(root)).then_some(true)
        }
    }
}

/// Whether a seat of `provider` may be started in `mode` in `cwd`; the refusal's code. Blocking.
pub fn ok(
    provider: &str,
    mode: &str,
    cwd: &str,
    sessions: &Path,
    seat: &str,
) -> Result<(), &'static str> {
    ok_by(provider, mode, cwd, sessions, seat, |p| {
        p.canonicalize().ok()
    })
}

fn ok_by(
    provider: &str,
    mode: &str,
    cwd: &str,
    sessions: &Path,
    seat: &str,
    real: impl Fn(&Path) -> Option<PathBuf>,
) -> Result<(), &'static str> {
    if !aib_seatopen::in_folder(mode) {
        return Ok(());
    }
    let p = Path::new(cwd);
    // one that is not there now goes by its name: that it is missing is said by the start itself
    if std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(OUTSIDE);
    }
    let roots = roots(sessions);
    let said: Vec<Option<bool>> = roots.iter().map(|r| inside(p, r, &real)).collect();
    if !said.contains(&Some(true)) {
        return Err(if said.contains(&None) {
            UNREAD
        } else {
            OUTSIDE
        });
    }
    if real(p).is_none() {
        tracing::warn!(
            seat,
            "its folder's real path is not read: taken by its name"
        );
    }
    let same = |o: &Path| match (real(p), real(o)) {
        (Some(a), Some(b)) => a == b,
        _ => p == o,
    };
    if provider == "codex" && mode == "work" && !roots.iter().any(|r| same(&r.join(seat))) {
        return Err(CODEX_OWN);
    }
    Ok(())
}

/// [`ok`] for `seat` as it is kept, were it `mode` (and of `brand`, when that changes too).
pub async fn of_seat(
    st: &AppState,
    seat: &str,
    mode: &str,
    brand: Option<&str>,
) -> Result<(), &'static str> {
    let (store, sessions) = (st.store.clone(), st.sessions.private_dir().to_path_buf());
    let (seat, mode, brand) = (seat.to_owned(), mode.to_owned(), brand.map(str::to_owned));
    tokio::task::spawn_blocking(move || {
        let Ok(Some(m)) = store.seat_meta(&seat) else {
            return Err(UNREAD);
        };
        let brand = brand.unwrap_or(m.provider);
        ok(&brand, &mode, &m.cwd, &sessions, &seat)
    })
    .await
    .unwrap_or(Err(UNREAD))
}

/// What `seat` goes down to when it is to go down to `to`: the lowest where its folder is not one
/// a seat of that mode starts in.
pub async fn fit(st: &AppState, seat: &str, to: &Held) -> Held {
    if of_seat(st, seat, &to.base, None).await.is_ok() {
        return to.clone();
    }
    let low = crate::perm_apply::LOWEST;
    Held::new(low, crate::perm_apply::mode_items(low))
}

/// `name` in the person's home, as the system names it: a sandbox compares real paths.
pub fn in_home(home: &Path, name: &str) -> PathBuf {
    let real = |p: PathBuf| p.canonicalize().unwrap_or(p);
    real(real(home.to_path_buf()).join(name))
}

/// Where a sandboxed seat writes: none of `work` and `beside` holds the person's home, and `work`
/// holds none of `beside` nor is held by one.
pub fn apart(work: &Path, beside: &[&Path], home: &Path) -> Result<(), String> {
    let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let (work, home) = (real(work), real(home));
    let beside: Vec<PathBuf> = beside.iter().map(|p| real(p)).collect();
    let plain = |d: &Path| {
        d.is_absolute()
            && d.components().count() > 2
            && !d.components().any(|c| matches!(c, Component::ParentDir))
    };
    if !beside.iter().chain([&work, &home]).all(|d| plain(d)) {
        return Err("a folder of its sandbox is not a plain one".to_owned());
    }
    if beside.iter().chain([&work]).any(|d| home.starts_with(d)) {
        return Err("a folder of its sandbox holds the person's home".to_owned());
    }
    if beside
        .iter()
        .any(|b| b.starts_with(&work) || work.starts_with(b))
    {
        return Err("the folders of its sandbox are not apart".to_owned());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Made {
        _d: tempfile::TempDir,
        data: PathBuf,
        sessions: PathBuf,
    }

    fn made(root: &str) -> Made {
        let d = tempfile::tempdir().unwrap();
        let data = d.path().canonicalize().unwrap();
        let sessions = data.join("sessions");
        std::fs::create_dir_all(&sessions).unwrap();
        std::fs::create_dir_all(data.join(root)).unwrap();
        Made {
            _d: d,
            data,
            sessions,
        }
    }

    impl Made {
        fn dir(&self, p: &str) -> String {
            let p = self.data.join(p);
            std::fs::create_dir_all(&p).unwrap();
            p.to_str().unwrap().to_owned()
        }
        fn ok(&self, provider: &str, mode: &str, cwd: &str) -> Result<(), &'static str> {
            ok(provider, mode, cwd, &self.sessions, "seat_a")
        }
    }

    #[test]
    fn a_folder_aibd_made_is_a_work_seats_under_both_names() {
        for root in ["seat-work", "seat-work.noindex"] {
            let m = made(root);
            for p in ["seat_a", "wt0a1b", "wt0a1b/repo"] {
                let cwd = m.dir(&format!("{root}/{p}"));
                assert_eq!(
                    m.ok("claude", "work", &cwd),
                    Ok(()),
                    "reason: shut {root}/{p}"
                );
                assert_eq!(
                    m.ok("claude", "site", &cwd),
                    Ok(()),
                    "reason: shut {root}/{p}"
                );
            }
        }
        // the old one kept and a new one beside it: both are aibd's
        let m = made("seat-work");
        let old = m.dir("seat-work/seat_a");
        let new = m.dir("seat-work.noindex/seat_a");
        assert_eq!(
            m.ok("claude", "work", &old),
            Ok(()),
            "reason: old_name_shut"
        );
        assert_eq!(
            m.ok("claude", "work", &new),
            Ok(()),
            "reason: new_name_shut"
        );
    }

    #[test]
    fn a_folder_the_person_named_is_not() {
        let m = made("seat-work");
        let out = m.dir("project");
        let root = m.dir("seat-work");
        let beside = m.dir("seat-work-2/seat_a");
        for cwd in [&out, &root, &beside, &format!("{root}/../project")] {
            assert_eq!(
                m.ok("claude", "work", cwd),
                Err(OUTSIDE),
                "reason: outside_taken {cwd}"
            );
            assert_eq!(
                m.ok("claude", "site", cwd),
                Err(OUTSIDE),
                "reason: site {cwd}"
            );
            for mode in ["safe", "dgrs", "host"] {
                assert_eq!(
                    m.ok("claude", mode, cwd),
                    Ok(()),
                    "reason: other_mode {mode}"
                );
            }
        }
        // gone for now: not called a folder the person named
        assert_eq!(
            m.ok("claude", "work", &format!("{root}/none")),
            Ok(()),
            "reason: missing_called_outside"
        );
        #[cfg(unix)]
        {
            let link = format!("{root}/ln");
            std::os::unix::fs::symlink(&out, &link).unwrap();
            assert_eq!(m.ok("claude", "work", &link), Err(OUTSIDE), "reason: link");
            // nor one to another seat's folder: what it points to can be changed later
            let other = m.dir("seat-work/seat_b");
            let there = format!("{root}/ln2");
            std::os::unix::fs::symlink(&other, &there).unwrap();
            assert_eq!(
                m.ok("claude", "work", &there),
                Err(OUTSIDE),
                "reason: link_inside"
            );
            m.dir("project/in");
            let through = format!("{link}/in");
            assert_eq!(
                m.ok("claude", "work", &through),
                Err(OUTSIDE),
                "reason: through_a_link"
            );
        }
    }

    #[test]
    fn a_codex_work_seat_is_in_its_own_folder_only() {
        let m = made("seat-work");
        let (own, other) = (m.dir("seat-work/seat_a"), m.dir("seat-work/wt0a1b/repo"));
        assert_eq!(m.ok("codex", "work", &own), Ok(()), "reason: own_shut");
        assert_eq!(
            m.ok("codex", "work", &other),
            Err(CODEX_OWN),
            "reason: codex_elsewhere"
        );
        assert_eq!(m.ok("codex", "safe", &other), Ok(()));
    }

    /// No seat is shut out because the system does not give a real path; a name that is not
    /// under aibd's is still not taken.
    #[test]
    fn an_unread_real_path_goes_by_the_name() {
        let m = made("seat-work");
        let (own, out) = (m.dir("seat-work/seat_a"), m.dir("project"));
        let by = |cwd: &str| ok_by("claude", "work", cwd, &m.sessions, "seat_a", |_| None);
        assert_eq!(by(&own), Ok(()), "reason: all_shut_out");
        assert_eq!(by(&out), Err(UNREAD), "reason: unread_outside_taken");
        let dots = m.data.join("seat-work").join("..").join("project");
        assert_eq!(
            by(dots.to_str().unwrap()),
            Err(UNREAD),
            "reason: dots_taken"
        );
    }

    #[test]
    fn the_sandbox_folders_do_not_hold_the_home_or_each_other() {
        let m = made("seat-work");
        let p = |x: &str| PathBuf::from(m.dir(x));
        let (home, work, state) = (p("u/me"), p("seat-work/seat_a"), p("accounts/a"));
        let tmp = p("accounts/a/tmp");
        assert_eq!(
            apart(&work, &[&state, &tmp], &home),
            Ok(()),
            "reason: plain"
        );
        let up = p("u");
        assert!(
            apart(&up, &[&state, &tmp], &home).is_err(),
            "reason: holds_home"
        );
        assert!(
            apart(&home, &[&state, &tmp], &home).is_err(),
            "reason: is_home"
        );
        assert!(
            apart(&work, &[&up], &home).is_err(),
            "reason: state_holds_home"
        );
        assert!(
            apart(&work, &[&work.join("s")], &home).is_err(),
            "reason: state_in_work"
        );
        assert!(
            apart(&tmp, &[&state], &home).is_err(),
            "reason: work_in_state"
        );
        assert!(
            apart(Path::new("x"), &[], &home).is_err(),
            "reason: not_absolute"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_in_a_linked_home_is_named_by_its_real_path() {
        let m = made("seat-work");
        let real = PathBuf::from(m.dir("real/me"));
        std::fs::create_dir_all(m.data.join("keys")).unwrap();
        std::os::unix::fs::symlink(m.data.join("keys"), real.join(".ssh")).unwrap();
        let link = m.data.join("home");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert_eq!(
            in_home(&link, ".ssh"),
            m.data.join("keys"),
            "reason: link_kept"
        );
        assert_eq!(
            in_home(&link, ".grok"),
            real.join(".grok"),
            "reason: home_link_kept"
        );
    }

    #[test]
    fn every_code_has_its_words() {
        for c in [OUTSIDE, CODEX_OWN, UNREAD] {
            assert!(words(c).is_some(), "reason: no_words {c}");
        }
        assert_eq!(words("seat_busy"), None);
    }
}
