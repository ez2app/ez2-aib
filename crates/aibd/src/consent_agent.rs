//! The owner-approval agent `page.ez2.aib-consent` is there after a restart (6770f
//! PLAN-consent-agent-after-reboot-6770f-1204 r0; ebab8 12-04 13:36: D2 yes, D1 waits for Andy).
//!
//! Why (read only, 12-04 13:3x): macOS Background Task Management records the 1.x agent, whose
//! program is `/bin/bash`, as `disallowed`. launchd asks it at login and skips the agent, so
//! after a restart `aib consent ask` answers `agent_missing` until someone loads it again.
//! `launchctl print-disabled` is a different switch and still says enabled. In "Login Items" all
//! seven `/bin/bash` agents show as one name, `bash`.
//!
//! What aibd does (it is a native program that macOS lets start, so it is there after login):
//! - **Look** every [`LOOK_SECS`]: `launchctl print` the label and read the plist.
//! - **D2, its own program** (ebab8 13:48 after 3e53b L1): only with [`RELOAD_SWITCH`]` = 1`,
//!   loaded or not (an agent loaded by hand may still be disallowed by macOS; a new program
//!   could be let in at the next login, which is D1), and only while nothing is being approved (no pid, inbox and
//!   running empty; a folder that cannot be read counts as busy, f163c L2). A 1.x plist
//!   (`/bin/bash <tree>/src/cockpit/aib consent run-once`) is rewritten to
//!   `<aibd> <tree>/src/cockpit/aib consent run-once`; aibd started that way only runs the same
//!   1.x command ([`runner_path`]), so nothing in 1.x changes. The second argument stays the
//!   `aib` file because 1.x `agent_loaded` wants `ProgramArguments[1]` to be a file. Busy is
//!   looked at again right before the agent is taken out (3e53b L1); it is taken out, loaded
//!   with the new file and read back; the old file is put back if that fails, and that same old
//!   file is not tried again until it changes or aibd starts again (f163c L1). The new plist
//!   carries the old one's `EnvironmentVariables` unchanged (1.x writes `HOME`, `PATH`,
//!   `EZ2_AIB_STATE_ROOT`, `LANG`, `EZ2_AIB_LOCALE`), its `WatchPaths` and log paths (3e53b N1).
//! - **Not loaded:** the plist is not touched (changing its program might let macOS start what
//!   it stopped, which is D1). Loading it again, with aibd's program, only with
//!   [`RELOAD_SWITCH`]` = 1` until Andy decides. The switch is read when aibd starts: changing
//!   it means starting aibd again (f163c N2).
//! - **The page:** [`crate::launch_agents`] gathers this look with the other Ez2 agents: one
//!   slot-1 card while any is not running, one slot-6 card, kept on disk, after any was loaded
//!   again (Andy 12-04 13:49 D1:自動載回 + 頁面告訴一次; PLAN-agents-reload).
//!
//! A plist that is not ours (another label, another program) is never written.

use crate::install::{loaded, Launchd, Loaded, PValue};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The 1.x agent's launchd label (consent.py `AGENT_LABEL`).
pub const LABEL: &str = "page.ez2.aib-consent";
/// The 1.x command file always ends this way.
pub const AIB_TAIL: &str = "/src/cockpit/aib";
/// Andy's decision (D1): `1` lets aibd change the agent's program (D2) and load it again when
/// it is not loaded. Off until Andy decides (aibd then only looks and says); read once when aibd
/// starts.
pub const RELOAD_SWITCH: &str = "AIBD_CONSENT_AGENT_RELOAD";
/// How often aibd looks.
pub const LOOK_SECS: u64 = 60;
/// The 1.x template's look-again interval (consent.py `agent_plist`).
pub const START_INTERVAL_S: u64 = 300;

/// Which program a plist runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Form {
    /// `/bin/bash <aib> consent run-once` (what 1.x `aib consent install` writes).
    OneX { aib: String },
    /// `<aibd> <aib> consent run-once` (what aibd writes).
    Aibd { aibd: String, aib: String },
    /// `<aibd> <aibd> consent run-once`: aibd itself is the approval agent, nothing in the tree
    /// runs (PLAN-consent-frontdoor r9 first part). The second argument is aibd again because
    /// 1.x `agent_loaded` wants `ProgramArguments[1]` to be a file.
    Aibd2 { aibd: String },
    /// Anything else: never written.
    Foreign(String),
}

/// What aibd keeps from the plist when it writes its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plist {
    pub form: Form,
    pub env: BTreeMap<String, String>,
    pub watch: Vec<String>,
    pub out: Option<String>,
    pub err: Option<String>,
}

/// Whether `p` names a 1.x command file (absolute, ends in [`AIB_TAIL`], no `..`, no NUL).
pub fn aib_path_ok(p: &str) -> bool {
    p.starts_with('/')
        && p.ends_with(AIB_TAIL)
        && !p.contains('\0')
        && !p.split('/').any(|s| s == "..")
}

fn strings(v: Option<&PValue>) -> Option<Vec<String>> {
    match v {
        Some(PValue::Array(a)) => a.iter().map(|x| x.as_str().map(str::to_owned)).collect(),
        _ => None,
    }
}

/// Read the agent's plist text.
pub fn read(text: &str) -> Result<Plist, String> {
    let p = crate::install::parse_plist(text)?;
    let label = p.get("Label").and_then(PValue::as_str).unwrap_or("");
    let args = strings(p.get("ProgramArguments")).unwrap_or_default();
    let form = if label != LABEL {
        Form::Foreign(format!("label {label:?}"))
    } else {
        match args
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .as_slice()
        {
            ["/bin/bash", aib, "consent", "run-once"] if aib_path_ok(aib) => Form::OneX {
                aib: (*aib).to_owned(),
            },
            [aibd, again, "consent", "run-once"]
                if aibd == again && aibd.starts_with('/') && aibd.ends_with("/aibd") =>
            {
                Form::Aibd2 {
                    aibd: (*aibd).to_owned(),
                }
            }
            [aibd, aib, "consent", "run-once"]
                if aibd.starts_with('/') && aibd.ends_with("/aibd") && aib_path_ok(aib) =>
            {
                Form::Aibd {
                    aibd: (*aibd).to_owned(),
                    aib: (*aib).to_owned(),
                }
            }
            _ => Form::Foreign(format!("program {args:?}")),
        }
    };
    let mut env = BTreeMap::new();
    if let Some(PValue::Dict(d)) = p.get("EnvironmentVariables") {
        for (k, v) in d {
            if let Some(v) = v.as_str() {
                env.insert(k.clone(), v.to_owned());
            }
        }
    }
    let s = |k: &str| p.get(k).and_then(PValue::as_str).map(str::to_owned);
    Ok(Plist {
        form,
        env,
        watch: strings(p.get("WatchPaths")).unwrap_or_default(),
        out: s("StandardOutPath"),
        err: s("StandardErrorPath"),
    })
}

/// aibd's plist for the agent: the 1.x template's keys, only the program changed.
pub fn render(aibd: &str, aib: &str, p: &Plist) -> String {
    use crate::install::xml_escape as x;
    let mut s = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n",
    );
    s.push_str("\t<key>EnvironmentVariables</key>\n\t<dict>\n");
    for (k, v) in &p.env {
        s.push_str(&format!(
            "\t\t<key>{}</key>\n\t\t<string>{}</string>\n",
            x(k),
            x(v)
        ));
    }
    s.push_str("\t</dict>\n");
    s.push_str(&format!(
        "\t<key>Label</key>\n\t<string>{}</string>\n",
        x(LABEL)
    ));
    s.push_str("\t<key>ProcessType</key>\n\t<string>Interactive</string>\n");
    s.push_str("\t<key>ProgramArguments</key>\n\t<array>\n");
    for a in [aibd, aib, "consent", "run-once"] {
        s.push_str(&format!("\t\t<string>{}</string>\n", x(a)));
    }
    s.push_str("\t</array>\n\t<key>RunAtLoad</key>\n\t<true/>\n");
    s.push_str(&format!(
        "\t<key>StartInterval</key>\n\t<integer>{START_INTERVAL_S}</integer>\n"
    ));
    for (k, v) in [("StandardErrorPath", &p.err), ("StandardOutPath", &p.out)] {
        if let Some(v) = v {
            s.push_str(&format!("\t<key>{k}</key>\n\t<string>{}</string>\n", x(v)));
        }
    }
    s.push_str("\t<key>WatchPaths</key>\n\t<array>\n");
    for w in &p.watch {
        s.push_str(&format!("\t\t<string>{}</string>\n", x(w)));
    }
    s.push_str("\t</array>\n</dict>\n</plist>\n");
    s
}

/// What one look found or did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Now {
    /// Loaded and already aibd's program (or busy / not ours: left as it is).
    Loaded,
    /// Loaded; its program was changed to aibd's and it was loaded again (read back).
    Swapped,
    /// Was not loaded; loaded again (D1 switch on) and read back.
    Reloaded,
    /// Not loaded; why, in plain words for the card.
    Missing(String),
    /// launchctl or the plist could not be read; nothing was changed.
    Unknown(String),
}

/// Whether an approval is under way: the agent has a pid, or a request waits / runs.
pub fn busy(st: &Loaded, consent_dir: &Path) -> bool {
    // only a missing folder is empty; any other error counts as busy (f163c L2)
    let full = |d: &str| match std::fs::read_dir(consent_dir.join(d)) {
        Ok(mut r) => r.next().is_some(),
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
    };
    matches!(st, Loaded::Yes { pid: Some(_), .. }) || full("inbox") || full("running")
}

/// The SHA-256 (hex) of a plist text: an old file whose swap failed is not tried again.
pub fn text_hash(text: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The consent folder of the 1.x root the plist names (`EZ2_AIB_STATE_ROOT`, else `~/.ez2-aib`).
pub fn consent_dir(p: &Plist, home: &Path) -> PathBuf {
    p.env
        .get("EZ2_AIB_STATE_ROOT")
        .filter(|r| r.starts_with('/'))
        .map_or_else(|| home.join(".ez2-aib"), PathBuf::from)
        .join("consent")
}

fn write_atomic(p: &Path, text: &str) -> std::io::Result<()> {
    let tmp = p.with_extension(format!("tmp-{}", std::process::id()));
    std::fs::write(&tmp, text)?;
    crate::platform::replace_file(&tmp, p).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

const NOT_LOADED: &str = "本人核准服務沒有在背景執行，按「同意」的視窗不會跳出來。macOS 在登入時可能把它擋下了。請通知 AIB 統籌席處理;請不要在「登入項目」裡把 bash 整個打開，那會連其他舊的背景程式一起放行。";

/// One look. `aibd` is this program's path; `reload` is the D1 switch.
/// `failed` keeps the hash of an old plist whose swap failed (the looking thread owns it).
pub fn look_once(
    l: &dyn Launchd,
    plist: &Path,
    home: &Path,
    aibd: &str,
    reload: bool,
    failed: &mut Option<String>,
) -> Now {
    look_once_to(l, plist, home, aibd, reload, false, failed)
}

/// [`look_once`] that, with `to_self` (this Mac has the owner key aibd checks at start),
/// makes the agent's program aibd itself ([`Form::Aibd2`]); without it a 1.x or r6 plist only
/// gets aibd in front of the tree's `aib`, as before (3e53b r8 3: never a form that would
/// refuse every request).
pub fn look_once_to(
    l: &dyn Launchd,
    plist: &Path,
    home: &Path,
    aibd: &str,
    reload: bool,
    to_self: bool,
    failed: &mut Option<String>,
) -> Now {
    let text = match std::fs::read_to_string(plist) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Now::Missing(format!("{NOT_LOADED}(找不到設定檔 {})", plist.display()));
        }
        Err(e) => return Now::Unknown(format!("plist: {e}")),
    };
    let p = match read(&text) {
        Ok(p) => p,
        Err(e) => return Now::Unknown(format!("plist: {e}")),
    };
    let st = loaded(&l.print(LABEL));
    if let Loaded::Unknown(w) = &st {
        return Now::Unknown(w.clone());
    }
    let is_loaded = matches!(st, Loaded::Yes { .. });
    // the second argument the new file gets; None: the file stays as it is
    let second = match (&p.form, to_self) {
        (Form::Foreign(w), _) => {
            return if is_loaded {
                Now::Loaded
            } else {
                Now::Missing(format!("{NOT_LOADED}(設定檔不是 AIB 寫的:{w})"))
            };
        }
        (Form::Aibd2 { aibd: a }, true) if a == aibd => None,
        (Form::OneX { .. } | Form::Aibd { .. } | Form::Aibd2 { .. }, true) => Some(aibd.to_owned()),
        // the owner key gone after the move: the tree's path is not known any more; left as it
        // is (the runner refuses with owner_key_needed and the page says so)
        (Form::Aibd2 { .. }, false) => None,
        (Form::OneX { aib }, false) => Some(aib.clone()),
        (Form::Aibd { aibd: a, aib }, false) if a != aibd => Some(aib.clone()),
        (Form::Aibd { .. }, false) => None,
    };
    let cdir = consent_dir(&p, home);
    let hash = text_hash(&text);
    let tried = failed.as_deref() == Some(hash.as_str());
    // D2 only with the switch, loaded or not (ebab8 13:48: a loaded agent may have been
    // loaded by hand while macOS still disallows it; a new program could be let in = D1)
    if let Some(second) = second.filter(|_| reload && !tried && !busy(&st, &cdir)) {
        if is_loaded && busy(&loaded(&l.print(LABEL)), &cdir) {
            // 3e53b L1: a run may have started since the first look
            return Now::Loaded;
        }
        let new = render(aibd, &second, &p);
        if let Err(e) = write_atomic(plist, &new) {
            return Now::Unknown(format!("plist write: {e}"));
        }
        if is_loaded {
            let back = l.bootout(LABEL);
            let up = l.bootstrap(plist);
            if back.ok() && up.ok() && matches!(loaded(&l.print(LABEL)), Loaded::Yes { .. }) {
                return Now::Swapped;
            }
            // put the old file back and load it again; that old file is not tried again
            *failed = Some(hash);
            let restored = write_atomic(plist, &text);
            let again = l.bootstrap(plist);
            let up_again = matches!(loaded(&l.print(LABEL)), Loaded::Yes { .. });
            let put_back = match &restored {
                Ok(()) => String::new(),
                Err(e) => {
                    format!("; the old file could not be written back ({e}), the new one stays")
                }
            };
            return if up_again {
                Now::Unknown(format!(
                    "swap refused (bootout {:?}, bootstrap {:?}); loaded again{put_back}",
                    back.code, up.code
                ))
            } else {
                Now::Missing(format!(
                    "{NOT_LOADED}(換主程式失敗、也載不回:bootstrap {:?}{put_back})",
                    again.code
                ))
            };
        }
    }
    if is_loaded {
        return Now::Loaded;
    }
    if !reload {
        return Now::Missing(NOT_LOADED.into());
    }
    let up = l.bootstrap(plist);
    if up.ok() && matches!(loaded(&l.print(LABEL)), Loaded::Yes { .. }) {
        Now::Reloaded
    } else {
        Now::Missing(format!(
            "{NOT_LOADED}(自動載回失敗:bootstrap {:?})",
            up.code
        ))
    }
}

/// `aibd <aib> consent run-once`: the path to run, when the arguments are that shape.
pub fn runner_path<'a>(args: &[&'a str]) -> Option<&'a str> {
    match args {
        [aib, "consent", "run-once"] if aib_path_ok(aib) && Path::new(aib).is_file() => Some(aib),
        _ => None,
    }
}

// launchd / plist paths and exec bits are unix shapes: these tests fail on Windows (#919 CI,
// ebab8 15:40); the module still builds there because slots.rs, main.rs and timers.rs call it.
#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::*;
    use crate::install::LaunchdOut;
    use std::cell::RefCell;

    const AIB: &str = "/Users/u/ez2-aib/aib/src/cockpit/aib";
    const AIBD: &str = "/Users/u/.ez2-aib/bin/aibd";

    fn onex(root: &str) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n\t<key>EnvironmentVariables</key>\n\t<dict>\n\t\t<key>EZ2_AIB_STATE_ROOT</key>\n\t\t<string>{root}</string>\n\t\t<key>HOME</key>\n\t\t<string>/Users/u</string>\n\t</dict>\n\t<key>Label</key>\n\t<string>page.ez2.aib-consent</string>\n\t<key>ProcessType</key>\n\t<string>Interactive</string>\n\t<key>ProgramArguments</key>\n\t<array>\n\t\t<string>/bin/bash</string>\n\t\t<string>{AIB}</string>\n\t\t<string>consent</string>\n\t\t<string>run-once</string>\n\t</array>\n\t<key>RunAtLoad</key>\n\t<true/>\n\t<key>StandardErrorPath</key>\n\t<string>{root}/consent/agent.log</string>\n\t<key>StandardOutPath</key>\n\t<string>{root}/consent/agent.log</string>\n\t<key>StartInterval</key>\n\t<integer>300</integer>\n\t<key>WatchPaths</key>\n\t<array>\n\t\t<string>{root}/consent/inbox</string>\n\t</array>\n</dict>\n</plist>\n"
        )
    }

    /// launchd stand-in: `loaded` is what print says; bootstrap / bootout answer `rc`.
    struct Fake {
        loaded: RefCell<Option<Option<u32>>>,
        boot_rc: i32,
        /// false: bootstrap answers `boot_rc` but nothing gets loaded (read back must see it)
        boot_loads: bool,
        out_rc: i32,
        calls: RefCell<Vec<String>>,
    }

    impl Fake {
        fn new(loaded: Option<Option<u32>>) -> Fake {
            Fake {
                loaded: RefCell::new(loaded),
                boot_rc: 0,
                boot_loads: true,
                out_rc: 0,
                calls: RefCell::new(Vec::new()),
            }
        }
        fn calls(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }
    }

    fn lo(code: i32, out: &str, err: &str) -> LaunchdOut {
        LaunchdOut {
            code: Some(code),
            stdout: out.into(),
            stderr: err.into(),
        }
    }

    impl Launchd for Fake {
        fn domain(&self) -> String {
            "gui/501".into()
        }
        fn bootstrap(&self, _: &Path) -> LaunchdOut {
            self.calls.borrow_mut().push("bootstrap".into());
            if self.boot_rc == 0 && self.boot_loads {
                *self.loaded.borrow_mut() = Some(None);
            }
            lo(self.boot_rc, "", "")
        }
        fn bootout(&self, _: &str) -> LaunchdOut {
            self.calls.borrow_mut().push("bootout".into());
            if self.out_rc == 0 {
                *self.loaded.borrow_mut() = None;
            }
            lo(self.out_rc, "", "")
        }
        fn kickstart(&self, _: &str) -> LaunchdOut {
            lo(0, "", "")
        }
        fn print(&self, _: &str) -> LaunchdOut {
            self.calls.borrow_mut().push("print".into());
            match *self.loaded.borrow() {
                Some(Some(pid)) => lo(0, &format!("\tstate = running\n\tpid = {pid}\n"), ""),
                Some(None) => lo(0, "\tstate = not running\n", ""),
                None => lo(113, "", "Could not find service \"page.ez2.aib-consent\""),
            }
        }
    }

    /// A temp home with the 1.x plist and an empty consent folder.
    fn place() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("root");
        for s in ["inbox", "running", "done"] {
            std::fs::create_dir_all(root.join("consent").join(s)).unwrap();
        }
        let plist = d.path().join("page.ez2.aib-consent.plist");
        std::fs::write(&plist, onex(root.to_str().unwrap())).unwrap();
        (d, plist, root)
    }

    #[test]
    fn the_1x_plist_reads_as_1x_and_its_keys_are_kept() {
        let p = read(&onex("/r")).unwrap();
        assert_eq!(p.form, Form::OneX { aib: AIB.into() });
        assert_eq!(
            p.env.get("EZ2_AIB_STATE_ROOT").map(String::as_str),
            Some("/r")
        );
        assert_eq!(p.watch, vec!["/r/consent/inbox".to_string()]);
        assert_eq!(p.out.as_deref(), Some("/r/consent/agent.log"));
    }

    #[test]
    fn another_label_or_program_is_foreign() {
        let t = onex("/r").replace("page.ez2.aib-consent", "page.ez2.other");
        assert!(matches!(read(&t).unwrap().form, Form::Foreign(_)));
        let t = onex("/r").replace("<string>/bin/bash</string>", "<string>/bin/zsh</string>");
        assert!(matches!(read(&t).unwrap().form, Form::Foreign(_)));
        let t = onex("/r").replace(AIB, "/tmp/../src/cockpit/aib");
        assert!(matches!(read(&t).unwrap().form, Form::Foreign(_)));
        let t = onex("/r").replace("run-once", "run");
        assert!(matches!(read(&t).unwrap().form, Form::Foreign(_)));
    }

    #[test]
    fn the_rendered_plist_reads_back_as_aibd_with_the_same_keys() {
        let p = read(&onex("/r")).unwrap();
        let q = read(&render(AIBD, AIB, &p)).unwrap();
        assert_eq!(
            q.form,
            Form::Aibd {
                aibd: AIBD.into(),
                aib: AIB.into()
            }
        );
        assert_eq!(
            (q.env, q.watch, q.out, q.err),
            (p.env, p.watch, p.out, p.err)
        );
    }

    #[test]
    fn a_loaded_idle_1x_agent_gets_aibds_program_and_is_loaded_again() {
        let (d, plist, _) = place();
        let l = Fake::new(Some(None));
        let n = look_once(&l, &plist, d.path(), AIBD, true, &mut None);
        assert_eq!(n, Now::Swapped, "reason: swap");
        assert!(matches!(
            read(&std::fs::read_to_string(&plist).unwrap())
                .unwrap()
                .form,
            Form::Aibd { .. }
        ));
        assert_eq!(
            l.calls(),
            ["print", "print", "bootout", "bootstrap", "print"]
        );
    }

    #[test]
    fn with_the_owner_key_a_1x_or_r6_agent_becomes_aibd_itself() {
        // PLAN-consent-frontdoor r9: `<aibd> <aibd> consent run-once`, nothing of the tree
        for first_aibd in [false, true] {
            let (d, plist, _) = place();
            if first_aibd {
                let p = read(&std::fs::read_to_string(&plist).unwrap()).unwrap();
                std::fs::write(&plist, render(AIBD, AIB, &p)).unwrap();
            }
            let l = Fake::new(Some(None));
            let n = look_once_to(&l, &plist, d.path(), AIBD, true, true, &mut None);
            assert_eq!(n, Now::Swapped, "reason: to_self {first_aibd}");
            let text = std::fs::read_to_string(&plist).unwrap();
            assert_eq!(
                read(&text).unwrap().form,
                Form::Aibd2 { aibd: AIBD.into() },
                "reason: aibd2"
            );
            assert!(!text.contains(AIB_TAIL), "reason: no_tree_path");
            // the next look leaves it
            let l = Fake::new(Some(None));
            let n = look_once_to(&l, &plist, d.path(), AIBD, true, true, &mut None);
            assert_eq!(n, Now::Loaded);
            assert!(!l.calls().contains(&"bootout".to_string()));
        }
    }

    #[test]
    fn without_the_owner_key_the_agent_keeps_the_trees_aib() {
        // 3e53b r8 3: no key ⇒ never the form that refuses every request
        let (d, plist, _) = place();
        let l = Fake::new(Some(None));
        let n = look_once_to(&l, &plist, d.path(), AIBD, true, false, &mut None);
        assert_eq!(n, Now::Swapped);
        assert!(
            matches!(
                read(&std::fs::read_to_string(&plist).unwrap())
                    .unwrap()
                    .form,
                Form::Aibd { .. }
            ),
            "reason: no_key_keeps_tree"
        );
        // an agent already aibd itself while the key is gone: left as it is
        let p = read(&std::fs::read_to_string(&plist).unwrap()).unwrap();
        std::fs::write(&plist, render(AIBD, AIBD, &p)).unwrap();
        let l = Fake::new(Some(None));
        assert_eq!(
            look_once_to(&l, &plist, d.path(), AIBD, true, false, &mut None),
            Now::Loaded,
            "reason: key_gone_left"
        );
    }

    #[test]
    fn aibd_twice_reads_as_aibd2_and_another_second_program_is_not_ours() {
        let p = read(&onex("/r")).unwrap();
        assert_eq!(
            read(&render(AIBD, AIBD, &p)).unwrap().form,
            Form::Aibd2 { aibd: AIBD.into() }
        );
        assert!(
            matches!(
                read(&render(AIBD, "/Users/u/.ez2-aib/bin/other/aibd", &p))
                    .unwrap()
                    .form,
                Form::Foreign(_)
            ),
            "reason: two_aibds_must_match"
        );
    }

    #[test]
    fn without_the_switch_a_loaded_1x_agent_is_left_as_it_is() {
        let (d, plist, _) = place();
        let before = std::fs::read_to_string(&plist).unwrap();
        let l = Fake::new(Some(None));
        assert_eq!(
            look_once(&l, &plist, d.path(), AIBD, false, &mut None),
            Now::Loaded
        );
        assert_eq!(l.calls(), ["print"], "reason: d2_needs_switch");
        assert_eq!(std::fs::read_to_string(&plist).unwrap(), before);
    }

    /// The first print says idle, the second a pid.
    struct Racy(Fake, RefCell<u8>);

    impl Launchd for Racy {
        fn domain(&self) -> String {
            self.0.domain()
        }
        fn bootstrap(&self, p: &Path) -> LaunchdOut {
            self.0.bootstrap(p)
        }
        fn bootout(&self, l: &str) -> LaunchdOut {
            self.0.bootout(l)
        }
        fn kickstart(&self, l: &str) -> LaunchdOut {
            self.0.kickstart(l)
        }
        fn print(&self, l: &str) -> LaunchdOut {
            *self.1.borrow_mut() += 1;
            if *self.1.borrow() == 2 {
                *self.0.loaded.borrow_mut() = Some(Some(7));
            }
            self.0.print(l)
        }
    }

    #[test]
    fn a_run_that_starts_between_the_looks_is_not_taken_out() {
        let (d, plist, _) = place();
        let before = std::fs::read_to_string(&plist).unwrap();
        let r = Racy(Fake::new(Some(None)), RefCell::new(0));
        assert_eq!(
            look_once(&r, &plist, d.path(), AIBD, true, &mut None),
            Now::Loaded
        );
        assert!(
            !r.0.calls().contains(&"bootout".to_string()),
            "reason: busy_again"
        );
        assert_eq!(std::fs::read_to_string(&plist).unwrap(), before);
    }

    #[test]
    fn an_agent_with_a_pid_or_a_waiting_request_is_not_touched() {
        let (d, plist, root) = place();
        let before = std::fs::read_to_string(&plist).unwrap();
        let l = Fake::new(Some(Some(42)));
        assert_eq!(
            look_once(&l, &plist, d.path(), AIBD, true, &mut None),
            Now::Loaded
        );
        assert_eq!(l.calls(), ["print"], "reason: busy_pid");
        std::fs::write(root.join("consent/inbox/q1.json"), "{}").unwrap();
        let l = Fake::new(Some(None));
        assert_eq!(
            look_once(&l, &plist, d.path(), AIBD, true, &mut None),
            Now::Loaded
        );
        assert_eq!(l.calls(), ["print"], "reason: busy_inbox");
        assert_eq!(std::fs::read_to_string(&plist).unwrap(), before);
    }

    #[test]
    fn a_failed_swap_puts_the_old_file_back() {
        let (d, plist, _) = place();
        let before = std::fs::read_to_string(&plist).unwrap();
        let mut l = Fake::new(Some(None));
        l.out_rc = 5;
        let n = look_once(&l, &plist, d.path(), AIBD, true, &mut None);
        assert!(matches!(n, Now::Unknown(_)), "{n:?}");
        assert_eq!(
            std::fs::read_to_string(&plist).unwrap(),
            before,
            "reason: restore"
        );
        // f163c L1: the same old file is not tried again
        let mut failed = None;
        let mut l = Fake::new(Some(None));
        l.out_rc = 5;
        let _ = look_once(&l, &plist, d.path(), AIBD, true, &mut failed);
        assert!(failed.is_some());
        let l2 = Fake::new(Some(None));
        assert_eq!(
            look_once(&l2, &plist, d.path(), AIBD, true, &mut failed),
            Now::Loaded
        );
        assert_eq!(l2.calls(), ["print"], "reason: no_retry_same_file");
    }

    #[test]
    fn a_consent_folder_that_cannot_be_read_counts_as_busy() {
        let (d, plist, root) = place();
        let before = std::fs::read_to_string(&plist).unwrap();
        std::fs::remove_dir(root.join("consent/running")).unwrap();
        std::fs::write(root.join("consent/running"), "not a folder").unwrap();
        let l = Fake::new(Some(None));
        assert_eq!(
            look_once(&l, &plist, d.path(), AIBD, true, &mut None),
            Now::Loaded
        );
        assert_eq!(l.calls(), ["print"], "reason: unreadable_is_busy");
        assert_eq!(std::fs::read_to_string(&plist).unwrap(), before);
        // a missing folder is empty
        std::fs::remove_file(root.join("consent/running")).unwrap();
        let l = Fake::new(Some(None));
        assert_eq!(
            look_once(&l, &plist, d.path(), AIBD, true, &mut None),
            Now::Swapped
        );
    }

    #[test]
    fn not_loaded_without_the_switch_is_a_card_and_no_bootstrap() {
        let (d, plist, _) = place();
        let before = std::fs::read_to_string(&plist).unwrap();
        let l = Fake::new(None);
        let n = look_once(&l, &plist, d.path(), AIBD, false, &mut None);
        assert!(
            matches!(&n, Now::Missing(w) if w.contains("統籌席")),
            "{n:?}"
        );
        assert!(
            !l.calls().contains(&"bootstrap".to_string()),
            "reason: d1_off"
        );
        // 3e53b M1: without the switch the file is not changed either
        assert_eq!(
            std::fs::read_to_string(&plist).unwrap(),
            before,
            "reason: d2_off"
        );
    }

    #[test]
    fn not_loaded_with_the_switch_is_loaded_again_and_read_back() {
        let (d, plist, _) = place();
        let l = Fake::new(None);
        assert_eq!(
            look_once(&l, &plist, d.path(), AIBD, true, &mut None),
            Now::Reloaded
        );
        let mut l = Fake::new(None);
        l.boot_rc = 5;
        let n = look_once(&l, &plist, d.path(), AIBD, true, &mut None);
        assert!(
            matches!(n, Now::Missing(_)),
            "reason: reload_readback {n:?}"
        );
    }

    #[test]
    fn a_bootstrap_that_loads_nothing_is_not_taken_for_loaded() {
        // swap: bootout and bootstrap say 0, print says not there
        let (d, plist, _) = place();
        let mut l = Fake::new(Some(None));
        l.boot_loads = false;
        let n = look_once(&l, &plist, d.path(), AIBD, true, &mut None);
        assert_ne!(n, Now::Swapped, "reason: swap_readback");
        // reload: bootstrap says 0, print says not there
        let (d, plist, _) = place();
        let mut l = Fake::new(None);
        l.boot_loads = false;
        let n = look_once(&l, &plist, d.path(), AIBD, true, &mut None);
        assert!(
            matches!(n, Now::Missing(_)),
            "reason: reload_readback {n:?}"
        );
    }

    #[test]
    fn a_foreign_plist_is_never_written() {
        let (d, plist, _) = place();
        let t = std::fs::read_to_string(&plist).unwrap().replace(
            "<string>/bin/bash</string>",
            "<string>/usr/bin/env</string>",
        );
        std::fs::write(&plist, &t).unwrap();
        for l in [Fake::new(Some(None)), Fake::new(None)] {
            let _ = look_once(&l, &plist, d.path(), AIBD, true, &mut None);
            assert!(!l.calls().iter().any(|c| c != "print"), "reason: foreign");
        }
        assert_eq!(std::fs::read_to_string(&plist).unwrap(), t);
    }

    #[test]
    fn the_runner_only_takes_an_existing_1x_command_file() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("src/cockpit/aib");
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, "").unwrap();
        let s = f.to_str().unwrap();
        assert_eq!(runner_path(&[s, "consent", "run-once"]), Some(s));
        assert_eq!(runner_path(&[s, "consent", "ask"]), None);
        assert_eq!(
            runner_path(&["/nope/src/cockpit/aib", "consent", "run-once"]),
            None
        );
        assert_eq!(
            runner_path(&["src/cockpit/aib", "consent", "run-once"]),
            None
        );
    }
}
