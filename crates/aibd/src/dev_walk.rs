//! dev-walk (DESIGN-dev-walk-real-page-fc7f9-1207 r1; Andy 12-07 15:3x 「不僅要看到,也要能真實操作、
//! 確認結果正常」; afb95 REVIEW-dev-walk-real-page-r0 M1 / M2): a test aibd a seat drives through
//! a real page, paired without the owner's fingerprint, with test data only.
//!
//! - `AIBD_PAIRING=dev-test` is taken only by a build with the cargo feature `dev-walk` (off by
//!   default; the release and preview builds never turn it on). Any other build that is handed
//!   the value does not start ([`start_check`] check 0).
//! - Check 0 runs in every build (main.rs is not behind the feature; afb95 r1 L1).
//! - The start checks ([`start_check`]) keep it off the real data: the folder is not the default
//!   one nor the one the live aibd's LaunchAgent names, it carries the `DEV-WALK` marker, it
//!   listens on 127.0.0.1:47830–47839 only, it is not a preview, and nothing of the real home
//!   comes along (HOME is `<run>/home`; no AIBD_* / EZ2_* but [`ENV_ALLOWED`]; no pair-key,
//!   login-key or trusted/ in the folder). Any check failing stops aibd with `DEV-TEST refused <code>`.
//! - Once up: pairing is confirmed with the start-up token (like the terminal y), no owner
//!   fingerprint is set up (so every owner ask is unavailable), a program whose real path is
//!   outside the run folder is never started ([`outside_run`], checked at every spawn), a dgrs
//!   seat is refused, and every act off a short allow list is refused ([`ALLOWED_ACTS`]).
//!
//! What this is: a guard against slips (the wrong folder, port or build). What it is not: a
//! defence against a same-account program, which can read the real folder anyway (afb95 L2).
use std::collections::BTreeMap;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The `AIBD_PAIRING` value.
pub const PAIRING_VALUE: &str = "dev-test";
/// The marker file in the run folder (the data folder's parent).
pub const MARKER: &str = "DEV-WALK";
/// The marker's first line starts with this, then the run's id.
pub const MARKER_HEAD: &str = "aib dev walk ";
/// The ports a dev-test aibd may listen on (an allow-list, afb95 M1: the live port can move).
pub const PORTS: RangeInclusive<u16> = 47830..=47839;

/// Is this build allowed to run dev-test at all (the cargo feature)?
pub const BUILT: bool = cfg!(feature = "dev-walk");

/// A dev-test aibd's folders, once the start checks passed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    /// `<run>`: the marker, `home/`, the fake provider, the browser profiles.
    pub run: PathBuf,
    /// `<run>/data`: AIBD_DATA_DIR.
    pub data: PathBuf,
}

/// Why a dev-test start was refused: the code first, then a sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub code: &'static str,
    pub why: String,
}

impl Refused {
    fn new(code: &'static str, why: impl Into<String>) -> Refused {
        Refused {
            code,
            why: why.into(),
        }
    }
    pub fn line(&self) -> String {
        format!("DEV-TEST refused {}: {}", self.code, self.why)
    }
}

/// What the start checks read from the machine; tests hand in a stand-in.
pub trait Machine {
    /// An environment variable (empty counts as unset).
    fn env(&self, k: &str) -> Option<String>;
    /// Every environment variable name that is set.
    fn env_names(&self) -> Vec<String>;
    /// Is `p` a symbolic link (not followed)?
    fn is_link(&self, p: &Path) -> bool;
    /// `p` with every link resolved, if it exists.
    fn canonical(&self, p: &Path) -> Option<PathBuf>;
    /// The first line of a file, if it is there.
    fn first_line(&self, p: &Path) -> Option<String>;
    /// Does `p` exist (file or folder, links not followed)?
    fn exists(&self, p: &Path) -> bool;
    /// The account's own home (getpwuid), not `$HOME`.
    fn account_home(&self) -> Option<PathBuf>;
    /// The environments of every aibd LaunchAgent of this account ([`is_aibd_agent`]: the
    /// default label, a preview channel, an old install; afb95 r1-code L2); `Err` when one of
    /// them is there and cannot be read.
    fn live_envs(&self) -> Result<Vec<BTreeMap<String, String>>, String>;
}

/// Same folder, or one inside the other?
fn overlaps(a: &Path, b: &Path) -> bool {
    a.starts_with(b) || b.starts_with(a)
}

/// The start checks, in order (the design's table; each code is one row).
pub fn start_check(m: &dyn Machine, built: bool, macos: bool) -> Result<Run, Refused> {
    // 0. only a dev-walk build
    if !built {
        return Err(Refused::new(
            "dev_test_not_built",
            "this aibd was built without the dev-walk feature; AIBD_PAIRING=dev-test is for a development build only",
        ));
    }
    // 1. macOS only for now (Windows keeps AI logins in the Credential Manager; not verified)
    if !macos {
        return Err(Refused::new(
            "dev_test_platform",
            "dev-test runs on macOS only (not_yet_windows_verified)",
        ));
    }
    // 2. AIBD_DATA_DIR set, absolute, no link on the way
    let data = m.env("AIBD_DATA_DIR").map(PathBuf::from).ok_or_else(|| {
        Refused::new(
            "dev_test_data_dir",
            "AIBD_DATA_DIR must name the run's data folder",
        )
    })?;
    if !data.is_absolute() {
        return Err(Refused::new(
            "dev_test_data_dir",
            "AIBD_DATA_DIR is not absolute",
        ));
    }
    if let Some(l) = data.ancestors().find(|a| m.is_link(a)) {
        return Err(Refused::new(
            "dev_test_data_dir",
            format!("a link is on the way to AIBD_DATA_DIR: {}", l.display()),
        ));
    }
    let data = m
        .canonical(&data)
        .ok_or_else(|| Refused::new("dev_test_data_dir", "AIBD_DATA_DIR does not exist"))?;
    // 3. never the default folder, in it or above it (the account's own home, not $HOME)
    let home = m.account_home().ok_or_else(|| {
        Refused::new(
            "dev_test_is_default",
            "the account's home could not be read",
        )
    })?;
    let default = home.join("Library/Application Support/app.Ez2.AIB");
    let def = m.canonical(&default).unwrap_or(default);
    if overlaps(&data, &def) {
        return Err(Refused::new(
            "dev_test_is_default",
            "AIBD_DATA_DIR is the default data folder, inside it or above it",
        ));
    }
    // 4. never the live aibd's folder (its LaunchAgent's AIBD_DATA_DIR); unreadable ⇒ refused
    match m.live_envs() {
        Err(e) => {
            return Err(Refused::new(
                "dev_test_is_live",
                format!("an aibd LaunchAgent could not be read: {e}"),
            ))
        }
        Ok(envs) => {
            for env in envs {
                if let Some(live) = env.get("AIBD_DATA_DIR").filter(|v| !v.is_empty()) {
                    let live = PathBuf::from(live);
                    let live = m.canonical(&live).unwrap_or(live);
                    if overlaps(&data, &live) {
                        return Err(Refused::new(
                            "dev_test_is_live",
                            "AIBD_DATA_DIR is a live aibd's data folder, inside it or above it",
                        ));
                    }
                }
            }
        }
    }
    // 5. the marker in the run folder
    let run = data
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| Refused::new("dev_test_no_marker", "AIBD_DATA_DIR has no parent folder"))?;
    if !m.first_line(&run.join(MARKER)).is_some_and(|l| {
        l.strip_prefix(MARKER_HEAD)
            .is_some_and(|id| !id.trim().is_empty())
    }) {
        return Err(Refused::new(
            "dev_test_no_marker",
            format!(
                "{} with a first line `{MARKER_HEAD}<run id>` is missing",
                run.join(MARKER).display()
            ),
        ));
    }
    // 6. 127.0.0.1 on an allowed port
    let bind = m.env("AIBD_BIND").unwrap_or_default();
    let port_ok = bind
        .strip_prefix("127.0.0.1:")
        .and_then(|p| p.parse::<u16>().ok())
        .is_some_and(|p| PORTS.contains(&p));
    if !port_ok {
        return Err(Refused::new(
            "dev_test_bind",
            format!(
                "AIBD_BIND must be 127.0.0.1:{}-{}",
                PORTS.start(),
                PORTS.end()
            ),
        ));
    }
    // 7. not a preview
    if m.env("AIBD_PREVIEW").as_deref() == Some("1") {
        return Err(Refused::new(
            "dev_test_preview",
            "a preview is never a dev-test aibd",
        ));
    }
    // 8. nothing of the real home (9ad07 15:4x)
    let want_home = run.join("home");
    let home_ok = m
        .env("HOME")
        .map(PathBuf::from)
        .and_then(|h| m.canonical(&h))
        .is_some_and(|h| h == m.canonical(&want_home).unwrap_or(want_home.clone()));
    if !home_ok {
        return Err(Refused::new(
            "dev_test_real_home",
            format!("HOME must be {}", want_home.display()),
        ));
    }
    // afb95 r1-code L1: an AIBD_* / EZ2_* variable can point aibd at a real path (cards, brains,
    // plans, the 1.x ledger, hooks) or turn a resident timer on; only ENV_ALLOWED is taken
    let mut names = m.env_names();
    names.sort();
    for k in names {
        let ours = k.starts_with("AIBD_") || k.starts_with("EZ2_");
        if ours && !ENV_ALLOWED.contains(&k.as_str()) {
            return Err(Refused::new(
                "dev_test_real_home",
                format!("{k} must not be set"),
            ));
        }
    }
    for d in ["pair-key", "login-key", "trusted"] {
        if m.exists(&data.join(d)) {
            return Err(Refused::new(
                "dev_test_real_home",
                format!("{} is in the data folder; a dev-test folder holds no keys or trust (afb95 r1 L3)", d),
            ));
        }
    }
    Ok(Run { run, data })
}

static RUN: OnceLock<PathBuf> = OnceLock::new();

/// After the checks passed: this aibd is a dev-test one, its run folder is `run` (first call wins).
pub fn set_active(run: &Path) {
    let _ = RUN.set(run.to_path_buf());
}

/// The run folder when this aibd is a dev-test one.
pub fn active() -> Option<&'static Path> {
    RUN.get().map(PathBuf::as_path)
}

/// afb95 M2: a program whose real path is outside the run folder is never started here
/// (checked on the real path, at every spawn; a link inside the run pointing out is outside).
pub fn outside_run(real: &Path) -> bool {
    active().is_some_and(|run| outside_of(real, run))
}

/// [`outside_run`] for a given run folder.
pub fn outside_of(real: &Path, run: &Path) -> bool {
    let run = std::fs::canonicalize(run).unwrap_or_else(|_| run.to_path_buf());
    !real.starts_with(&run)
}

/// afb95 r1 L2: the acts a dev-test aibd answers, from any caller; every other act (hosts, sites,
/// GitHub, pushes, merges, logins, accounts, owner keys, previews, an unknown name) is refused.
/// An allow list, so an act added later is refused until it is put here. Only what the first
/// walk needs: type in a seat, open / stop / archive a safe or work seat, the shared
/// conversation, the messages, the page guide and the try-run state.
pub const ALLOWED_ACTS: &[&str] = &[
    crate::seat_input::KIND,
    crate::seat_input::STOP,
    crate::seat_input::ARCHIVE,
    crate::seats::PAGE_OPEN,
    crate::threads::OPEN,
    crate::threads::SEND,
    crate::threads::READ,
    crate::messages::SEND,
    crate::messages::READ,
    crate::messages::DONE,
    crate::guide::DONE_ACT,
    crate::guide::HIDE_ACT,
    crate::dryrun::STATE,
];

/// The act named `kind` is refused by a dev-test aibd ([`ALLOWED_ACTS`]).
pub fn refused_act(kind: &str) -> bool {
    !ALLOWED_ACTS.contains(&kind)
}

/// The AIBD_* / EZ2_* variables a dev-test aibd starts with (afb95 r1-code L1); any other is
/// refused by start check 8. AIBD_SEAT_INPUT_DGRS only lets the dgrs refusal be reached.
pub const ENV_ALLOWED: &[&str] = &[
    "AIBD_DATA_DIR",
    "AIBD_BIND",
    "AIBD_PAIRING",
    "AIBD_SEAT_INPUT_DGRS",
    "AIBD_MAX_SESSIONS",
    "AIBD_LOG",
    "AIBD_DISPLAY_TZ",
];

/// afb95 r1-code M1: the only writes (any method but GET / HEAD / OPTIONS) a dev-test aibd
/// takes, by route; everything else, a route added later included, is refused in the guard
/// before any handler. The acts behind `ACT` are narrowed again by [`ALLOWED_ACTS`].
/// Not here: SEATS / SEATS_OPEN / SESSIONS / SEAT_SESSIONS create, DELETE SEAT / SESSION,
/// NODES_PLAN, PREVIEW_SWAP / PREVIEW_DRYRUN / PREVIEW_HANDOFF, PAIR_RECONFIRM, PAIR_PREVIEW.
pub const WRITE_ROUTES: &[(&str, &str)] = &[
    ("POST", crate::guard::ACT),
    ("POST", crate::guard::PAIR_CODES),
    ("DELETE", crate::guard::PAIR_CODE),
    ("POST", crate::guard::PAIR_CONFIRM),
    ("POST", crate::guard::PAIR_REDEEM),
    ("POST", crate::guard::PAIR_NEXT),
    ("POST", crate::guard::PAIR_REISSUE),
    ("POST", crate::guard::PAIR_REVOKE),
];

/// `path` is an instance of the route `template` (`{x}` stands for one non-empty segment).
fn route_is(template: &str, path: &str) -> bool {
    let (t, p): (Vec<&str>, Vec<&str>) = (template.split('/').collect(), path.split('/').collect());
    t.len() == p.len()
        && t.iter().zip(&p).all(|(a, b)| {
            if a.starts_with('{') && a.ends_with('}') {
                !b.is_empty()
            } else {
                a == b
            }
        })
}

/// The request is refused by a dev-test aibd ([`WRITE_ROUTES`]).
pub fn refused_request(method: &str, path: &str) -> bool {
    !matches!(method, "GET" | "HEAD" | "OPTIONS")
        && !WRITE_ROUTES
            .iter()
            .any(|(m, t)| *m == method && route_is(t, path))
}

/// A LaunchAgent file that may start an aibd (afb95 r1-code L2): its name says aibd (the
/// default `app.ez2.aibd`, a preview or old label), or it sets `AIBD_DATA_DIR`. Only `.plist`.
pub fn is_aibd_agent(file_name: &str, text: &str) -> bool {
    file_name.ends_with(".plist")
        && (file_name.to_ascii_lowercase().contains("aibd") || text.contains("AIBD_DATA_DIR"))
}

/// The environments of the aibd LaunchAgents in `dir` ([`is_aibd_agent`]). A `.plist` that
/// cannot be read is refused (afb95 baf0843bf3 L2: it may be an aibd under another name); a
/// binary one is read, and then only its name can make it an aibd agent. No folder ⇒ none.
pub fn agents_in(dir: &Path) -> Result<Vec<BTreeMap<String, String>>, String> {
    let rd = match std::fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("cannot list {}: {e}", dir.display())),
    };
    let mut out = Vec::new();
    for ent in rd {
        let p = ent
            .map_err(|e| format!("cannot list {}: {e}", dir.display()))?
            .path();
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string();
        if !name.ends_with(".plist") {
            continue;
        }
        let text = std::fs::read(&p)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .map_err(|e| format!("cannot read {}: {e}", p.display()))?;
        if !is_aibd_agent(&name, &text) {
            continue;
        }
        if let Some(env) = crate::install::read_plist_env(&p)? {
            out.push(env);
        }
    }
    Ok(out)
}

/// The machine aibd runs on.
pub struct Here;

impl Machine for Here {
    fn env(&self, k: &str) -> Option<String> {
        std::env::var(k).ok().filter(|v| !v.is_empty())
    }
    fn env_names(&self) -> Vec<String> {
        std::env::vars_os()
            .filter_map(|(k, _)| k.into_string().ok())
            .collect()
    }
    fn is_link(&self, p: &Path) -> bool {
        std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink())
    }
    fn canonical(&self, p: &Path) -> Option<PathBuf> {
        std::fs::canonicalize(p).ok()
    }
    fn first_line(&self, p: &Path) -> Option<String> {
        if self.is_link(p) {
            return None;
        }
        std::fs::read_to_string(p)
            .ok()
            .and_then(|t| t.lines().next().map(str::to_owned))
    }
    fn exists(&self, p: &Path) -> bool {
        std::fs::symlink_metadata(p).is_ok()
    }
    fn account_home(&self) -> Option<PathBuf> {
        #[cfg(unix)]
        {
            nix::unistd::User::from_uid(nix::unistd::getuid())
                .ok()
                .flatten()
                .map(|u| u.dir)
        }
        #[cfg(not(unix))]
        {
            None
        }
    }
    fn live_envs(&self) -> Result<Vec<BTreeMap<String, String>>, String> {
        let Some(home) = self.account_home() else {
            return Err("the account's home could not be read".into());
        };
        agents_in(&home.join("Library/LaunchAgents"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    /// Andy's real folder shape (9ad07 15:4x: the knife uses the real path's form).
    const HOME: &str = "/Users/tester";
    const REAL: &str = "/Users/tester/Library/Application Support/app.Ez2.AIB";
    const RUN: &str = "/Users/tester/wt.noindex/devwalk/r1";

    struct M {
        env: BTreeMap<String, String>,
        links: BTreeSet<PathBuf>,
        files: BTreeMap<PathBuf, String>,
        live: Result<Vec<BTreeMap<String, String>>, String>,
    }

    impl M {
        fn good() -> M {
            let mut env = BTreeMap::new();
            for (k, v) in [
                ("AIBD_DATA_DIR", format!("{RUN}/data")),
                ("AIBD_BIND", "127.0.0.1:47830".into()),
                ("HOME", format!("{RUN}/home")),
                ("AIBD_PAIRING", "dev-test".into()),
            ] {
                env.insert(k.to_string(), v);
            }
            let mut files = BTreeMap::new();
            files.insert(
                PathBuf::from(format!("{RUN}/{MARKER}")),
                "aib dev walk r1".to_string(),
            );
            files.insert(PathBuf::from(format!("{RUN}/data")), String::new());
            files.insert(PathBuf::from(format!("{RUN}/home")), String::new());
            files.insert(PathBuf::from(REAL), String::new());
            M {
                env,
                links: BTreeSet::new(),
                files,
                live: Ok(Vec::new()),
            }
        }
        fn set(mut self, k: &str, v: &str) -> M {
            self.env.insert(k.into(), v.into());
            self
        }
        fn unset(mut self, k: &str) -> M {
            self.env.remove(k);
            self
        }
        fn code(&self) -> &'static str {
            match start_check(self, true, true) {
                Ok(_) => "ok",
                Err(r) => r.code,
            }
        }
    }

    impl Machine for M {
        fn env(&self, k: &str) -> Option<String> {
            self.env.get(k).cloned().filter(|v| !v.is_empty())
        }
        fn env_names(&self) -> Vec<String> {
            self.env.keys().cloned().collect()
        }
        fn is_link(&self, p: &Path) -> bool {
            self.links.contains(p)
        }
        fn canonical(&self, p: &Path) -> Option<PathBuf> {
            self.files.contains_key(p).then(|| p.to_path_buf())
        }
        fn first_line(&self, p: &Path) -> Option<String> {
            self.files
                .get(p)
                .map(|t| t.lines().next().unwrap_or("").to_string())
        }
        fn exists(&self, p: &Path) -> bool {
            self.files.contains_key(p)
        }
        fn account_home(&self) -> Option<PathBuf> {
            Some(PathBuf::from(HOME))
        }
        fn live_envs(&self) -> Result<Vec<BTreeMap<String, String>>, String> {
            self.live.clone()
        }
    }

    #[test]
    fn a_good_run_folder_starts() {
        let m = M::good();
        let r = start_check(&m, true, true).expect("reason: dev_test_good_starts");
        assert_eq!(r.run, PathBuf::from(RUN));
        assert_eq!(r.data, PathBuf::from(format!("{RUN}/data")));
    }

    #[test]
    fn check0_a_build_without_the_feature_never_starts() {
        assert_eq!(
            start_check(&M::good(), false, true).unwrap_err().code,
            "dev_test_not_built",
            "reason: dev_test_release_refused"
        );
    }

    #[test]
    fn check1_only_macos() {
        assert_eq!(
            start_check(&M::good(), true, false).unwrap_err().code,
            "dev_test_platform"
        );
    }

    #[test]
    fn check2_data_dir_set_absolute_no_link() {
        assert_eq!(M::good().unset("AIBD_DATA_DIR").code(), "dev_test_data_dir");
        assert_eq!(
            M::good().set("AIBD_DATA_DIR", "rel/data").code(),
            "dev_test_data_dir"
        );
        let mut m = M::good();
        m.links.insert(PathBuf::from("/Users/tester/wt.noindex"));
        assert_eq!(
            m.code(),
            "dev_test_data_dir",
            "reason: dev_test_link_on_the_way"
        );
    }

    #[test]
    fn check3_the_real_default_folder_in_or_above_never_starts() {
        // the real path's form (Application Support with its space)
        let mut m = M::good().set("AIBD_DATA_DIR", REAL);
        m.files.insert(
            PathBuf::from(format!("{HOME}/Library/Application Support/{MARKER}")),
            "aib dev walk x".into(),
        );
        assert_eq!(
            m.code(),
            "dev_test_is_default",
            "reason: dev_test_real_folder_refused"
        );
        let inside = format!("{REAL}/previews/pv_x/data");
        let mut m = M::good().set("AIBD_DATA_DIR", &inside);
        m.files.insert(PathBuf::from(&inside), String::new());
        assert_eq!(
            m.code(),
            "dev_test_is_default",
            "reason: dev_test_inside_real_refused"
        );
        let above = format!("{HOME}/Library");
        let mut m = M::good().set("AIBD_DATA_DIR", &above);
        m.files.insert(PathBuf::from(&above), String::new());
        assert_eq!(
            m.code(),
            "dev_test_is_default",
            "reason: dev_test_above_real_refused"
        );
    }

    #[test]
    fn check4_the_live_aibds_folder_never_starts_and_an_unreadable_agent_stops() {
        let live = "/Users/tester/aib-live-data";
        let mut env = BTreeMap::new();
        env.insert("AIBD_DATA_DIR".to_string(), live.to_string());
        let mut m = M::good().set("AIBD_DATA_DIR", live);
        m.files.insert(PathBuf::from(live), String::new());
        m.live = Ok(vec![env.clone()]);
        assert_eq!(
            m.code(),
            "dev_test_is_live",
            "reason: dev_test_live_folder_refused"
        );
        let mut m = M::good();
        m.live = Err("bad xml".into());
        assert_eq!(
            m.code(),
            "dev_test_is_live",
            "reason: dev_test_unreadable_agent_refused"
        );
        // a second agent (a preview channel, an old install) is looked at too
        let mut m = M::good().set("AIBD_DATA_DIR", live);
        m.files.insert(PathBuf::from(live), String::new());
        m.live = Ok(vec![BTreeMap::new(), env.clone()]);
        assert_eq!(
            m.code(),
            "dev_test_is_live",
            "reason: dev_test_second_agent_refused"
        );
        // an agent naming another folder lets a good run start
        let mut m = M::good();
        m.live = Ok(vec![env]);
        assert_eq!(m.code(), "ok");
    }

    #[test]
    fn only_the_listed_writes_reach_a_dev_test_aibd() {
        use crate::guard as g;
        for (m, p) in [
            ("POST", "/api/v1/act"),
            ("POST", "/api/v1/pair/codes"),
            ("DELETE", "/api/v1/pair/codes/0123456789abcdef"),
            ("POST", "/api/v1/pair/codes/0123456789abcdef/confirm"),
            ("POST", "/api/v1/pair/redeem"),
            ("GET", "/api/v1/seats"),
            ("GET", "/api/v1/preview/swap"),
        ] {
            assert!(
                !refused_request(m, p),
                "reason: dev_test_route_allowed {m} {p}"
            );
        }
        for (m, p) in [
            ("POST", g::SEATS),
            ("POST", g::SEATS_OPEN),
            ("POST", g::SESSIONS),
            ("POST", "/api/v1/seats/seat_0123/sessions"),
            ("DELETE", "/api/v1/seats/seat_0123"),
            ("DELETE", "/api/v1/sessions/s_1"),
            ("POST", g::NODES_PLAN),
            ("POST", g::PREVIEW_SWAP),
            ("POST", g::PREVIEW_DRYRUN),
            ("POST", g::PREVIEW_HANDOFF),
            ("POST", g::PAIR_RECONFIRM),
            ("POST", g::PAIR_PREVIEW),
            ("PUT", "/api/v1/act"),
            ("POST", "/api/v1/act/extra"),
            ("POST", "/api/v1/pair/codes//confirm"),
            ("POST", "/api/v1/not-a-route-yet"),
        ] {
            assert!(
                refused_request(m, p),
                "reason: dev_test_route_refused {m} {p}"
            );
        }
        for (_, t) in WRITE_ROUTES {
            assert!(
                g::ROUTES.contains(t),
                "reason: dev_test_route_is_mounted {t}"
            );
        }
    }

    #[test]
    fn an_unreadable_launch_agent_stops_a_dev_test_start() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("com.other.thing.plist"),
            "<plist><dict/></plist>",
        )
        .unwrap();
        assert_eq!(
            agents_in(d.path()),
            Ok(Vec::new()),
            "reason: dev_test_agents_other_ok"
        );
        // a .plist that cannot be read (here a folder by that name): refused, not skipped
        std::fs::create_dir(d.path().join("com.renamed.plist")).unwrap();
        assert!(
            agents_in(d.path()).is_err(),
            "reason: dev_test_agent_unreadable_refused"
        );
        assert_eq!(
            agents_in(&d.path().join("none")),
            Ok(Vec::new()),
            "reason: dev_test_agents_no_folder"
        );
    }

    #[test]
    fn every_aibd_launch_agent_is_looked_at() {
        assert!(
            is_aibd_agent("app.ez2.aibd.plist", ""),
            "reason: dev_test_agent_default"
        );
        assert!(
            is_aibd_agent("app.ez2.aibd-preview.plist", ""),
            "reason: dev_test_agent_named"
        );
        assert!(
            is_aibd_agent("com.other.plist", "<key>AIBD_DATA_DIR</key>"),
            "reason: dev_test_agent_env"
        );
        assert!(
            !is_aibd_agent("com.ez2.vault-backup.plist", "<key>PATH</key>"),
            "reason: dev_test_agent_other"
        );
        assert!(
            !is_aibd_agent("app.ez2.aibd.plist.bak-1116-b1", ""),
            "reason: dev_test_agent_backup"
        );
    }

    #[test]
    fn check5_the_marker() {
        let mut m = M::good();
        m.files.remove(&PathBuf::from(format!("{RUN}/{MARKER}")));
        assert_eq!(
            m.code(),
            "dev_test_no_marker",
            "reason: dev_test_marker_missing"
        );
        let mut m = M::good();
        m.files.insert(
            PathBuf::from(format!("{RUN}/{MARKER}")),
            "aib dev walk ".into(),
        );
        assert_eq!(
            m.code(),
            "dev_test_no_marker",
            "reason: dev_test_marker_no_id"
        );
    }

    #[test]
    fn check6_only_127_0_0_1_on_the_allowed_ports() {
        for b in [
            "127.0.0.1:47770",
            "0.0.0.0:47830",
            "127.0.0.1:47840",
            "127.0.0.1:47829",
            "",
        ] {
            assert_eq!(
                M::good().set("AIBD_BIND", b).code(),
                "dev_test_bind",
                "reason: dev_test_bind {b}"
            );
        }
        assert_eq!(M::good().set("AIBD_BIND", "127.0.0.1:47839").code(), "ok");
    }

    #[test]
    fn check7_never_a_preview() {
        assert_eq!(
            M::good().set("AIBD_PREVIEW", "1").code(),
            "dev_test_preview"
        );
    }

    #[test]
    fn check8_nothing_of_the_real_home() {
        assert_eq!(
            M::good().set("HOME", HOME).code(),
            "dev_test_real_home",
            "reason: dev_test_real_home_refused"
        );
        for k in [
            "AIBD_SEAT_HOME",
            "AIBD_OWNER_TOUCH",
            "AIBD_SESSION_POLICY",
            "AIBD_DRIVE_WAKE",
            "AIBD_DM_MIRROR",
            "AIBD_PERSONA_CARDS",
            "AIBD_BRAIN_ROOT",
            "AIBD_PLAN_PENDING",
            "AIBD_SEAT_SHEETGUARD",
            "AIBD_RECEIPT_RUN",
            "AIBD_WEB_LIVE",
            "EZ2_AIB_HOME",
            "EZ2_AIB_STATE_ROOT",
        ] {
            assert_eq!(
                M::good().set(k, "x").code(),
                "dev_test_real_home",
                "reason: dev_test_env {k}"
            );
        }
        for d in ["pair-key", "login-key", "trusted"] {
            let mut m = M::good();
            m.files
                .insert(PathBuf::from(format!("{RUN}/data/{d}")), String::new());
            assert_eq!(m.code(), "dev_test_real_home", "reason: dev_test_key {d}");
        }
    }

    #[test]
    fn a_program_outside_the_run_is_outside() {
        let run = Path::new(RUN);
        assert!(outside_of(
            Path::new("/Users/tester/.local/share/claude/versions/2.1.337"),
            run
        ));
        assert!(!outside_of(Path::new(&format!("{RUN}/bin/claude")), run));
        assert!(
            outside_of(
                Path::new("/Users/tester/wt.noindex/devwalk/r10/bin/claude"),
                run
            ),
            "reason: dev_test_sibling_run_outside"
        );
    }

    #[test]
    fn the_refused_acts() {
        for a in [
            "host_exec",
            "host_list",
            "site_push",
            "ez2_host_run",
            "pr_open",
            "repo_push",
            "gh_token_set",
            "merge_run",
            "account_relay_list",
            "relogin_browser_open",
            "provider_relogin",
            "owner_key_init",
            "managed_host_add",
            "test_host_add",
            "host_reach",
            "preview_start",
            "",
            "seat_input ",
        ] {
            assert!(refused_act(a), "reason: dev_test_act_refused {a}");
        }
        for a in [
            "seat_input",
            "session_stop",
            "seat_open",
            "seat_archive",
            "thread_open",
            "thread_send",
            "thread_read",
            "message_send",
            "guide_done",
            "dryrun_state",
        ] {
            assert!(!refused_act(a), "reason: dev_test_act_allowed {a}");
        }
    }

    #[test]
    fn every_allowed_act_is_a_page_act() {
        for a in ALLOWED_ACTS {
            assert!(
                crate::seat_input::PAGE_ACTS.contains(a),
                "reason: dev_test_allowed_is_page_act {a}"
            );
        }
        let refused: Vec<&str> = crate::seat_input::PAGE_ACTS
            .iter()
            .copied()
            .filter(|a| refused_act(a))
            .collect();
        eprintln!("dev-test allowed: {ALLOWED_ACTS:?}\ndev-test refused: {refused:?}");
    }
}
