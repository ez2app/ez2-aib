//! Asking the plugins, and believing nothing of an answer that the base has not looked at itself
//! (DESIGN-four-plugins r2 §2.1, §2.2; r3 §5).
//!
//! An answer is taken whole or dropped whole. Dropped, late, switched off or not installed: the
//! round goes on with every item, and says so in one line.

use crate::item::Item;
use aib_plugin::{find, plugins_dir, read_switches, runnable, switches_file, Found, No};
use aib_sys::filter::{run_filter, Ended, Filter};
use aib_timesave_api::{self as api, About, Answer, Ask, Cannot, Need, Place, Rank, Same};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const GRADE: &str = "timesave-grade";
pub const PRECHECK: &str = "timesave-precheck";
pub const SHADOW: &str = "timesave-shadow";
pub const HOSTS: &str = "timesave-hosts";
pub const PLUGINS: [&str; 4] = [GRADE, PRECHECK, SHADOW, HOSTS];

/// One plugin has at most this long,
pub const ONE: Duration = Duration::from_secs(2);
/// and the four together this long.
pub const ALL: Duration = Duration::from_secs(3);

/// What became of asking one plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    NotInstalled,
    Off,
    /// Installed and on, and not run: the plugin area's own word and text.
    NotRun(&'static str, String),
    /// It is not asked in a release round.
    Release,
    /// The time for the four was used up.
    NoTime,
    /// Run, and its answer not taken: a fixed word.
    Dropped(&'static str, String),
    /// Taken: how many opinions.
    Taken(usize),
}

impl Heard {
    pub fn word(&self) -> &'static str {
        match self {
            Heard::NotInstalled => "not-installed",
            Heard::Off => "off",
            Heard::NotRun(w, _) => w,
            Heard::Release => "release",
            Heard::NoTime => "no-time",
            Heard::Dropped(w, _) => w,
            Heard::Taken(_) => "taken",
        }
    }
    pub fn detail(&self) -> String {
        match self {
            Heard::NotRun(_, t) | Heard::Dropped(_, t) => t.clone(),
            Heard::Taken(n) => n.to_string(),
            _ => String::new(),
        }
    }
}

/// The opinions that were taken, by item. Nothing here makes an item not run.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Opinions {
    pub rank: BTreeMap<String, u32>,
    /// It would not run it; the need that is missing (looked at again here).
    pub cannot: BTreeMap<String, usize>,
    /// It would not run it again; the row it would stand for (judged again here).
    pub same: BTreeMap<String, String>,
    pub host: BTreeMap<String, String>,
    /// What each that was started cost: from its start to the end of our look at its answer.
    pub spent: BTreeMap<&'static str, Duration>,
}

/// Where the plugins are, read once at the start of a round: a switch turned during it counts
/// from the next one.
pub struct Area {
    dir: PathBuf,
    found: Result<Vec<Found>, String>,
    switches: Result<BTreeMap<String, bool>, String>,
    env: Vec<(OsString, OsString)>,
    left: Duration,
}

/// What of our environment a plugin gets: what a program needs to start and to look on PATH.
const ENV: &[&str] = &[
    "PATH",
    "PATHEXT",
    "SystemRoot",
    "SystemDrive",
    "ComSpec",
    "TEMP",
    "TMP",
    "TMPDIR",
];

impl Area {
    pub fn read(aib_home: &Path) -> Area {
        let dir = plugins_dir(aib_home);
        Area {
            found: find(&dir),
            switches: read_switches(&switches_file(aib_home)),
            dir,
            env: ENV
                .iter()
                .filter_map(|k| std::env::var_os(k).map(|v| (OsString::from(k), v)))
                .collect(),
            left: ALL,
        }
    }

    /// The four's answers to `ask`, checked. `release`: ② and ③ are not even asked.
    pub fn ask_all(
        &mut self,
        ask: &Ask,
        items: &[Item],
        release: bool,
    ) -> (Opinions, Vec<(&'static str, Heard)>) {
        let mut o = Opinions::default();
        let bytes = serde_json::to_vec(ask).unwrap_or_default();
        let list = List::of(ask, items);
        let mut heard = Vec::new();
        let mut clock = Instant::now();
        let mut spent = BTreeMap::new();
        let mut put = |name: &'static str, h: Heard| {
            // one that was not started cost nothing
            if matches!(h, Heard::Taken(_) | Heard::Dropped(..)) {
                spent.insert(name, clock.elapsed());
            }
            clock = Instant::now();
            heard.push((name, h));
        };
        let say = |r: Result<usize, Heard>| r.map_or_else(|h| h, Heard::Taken);
        let skip = || Heard::Release;
        put(
            SHADOW,
            if release {
                skip()
            } else {
                say(self
                    .one::<Same>(SHADOW, &bytes, &list)
                    .and_then(|a| list.same(a).map_err(dropped))
                    .map(|m| {
                        o.same = m;
                        o.same.len()
                    }))
            },
        );
        put(
            PRECHECK,
            if release {
                skip()
            } else {
                say(self
                    .one::<Cannot>(PRECHECK, &bytes, &list)
                    .and_then(|a| list.cannot(a).map_err(dropped))
                    .map(|m| {
                        o.cannot = m;
                        o.cannot.len()
                    }))
            },
        );
        put(
            GRADE,
            say(self.one::<Rank>(GRADE, &bytes, &list).map(|a| {
                for r in a {
                    o.rank.insert(r.id, r.rank);
                }
                o.rank.len()
            })),
        );
        put(
            HOSTS,
            say(self
                .one::<Place>(HOSTS, &bytes, &list)
                .and_then(|a| list.hosts(a).map_err(dropped))
                .map(|m| {
                    o.host = m;
                    o.host.len()
                })),
        );
        o.spent = spent;
        heard.sort_by_key(|(n, _)| PLUGINS.iter().position(|p| p == n));
        (o, heard)
    }

    /// One plugin's answer: it ended by itself with code 0 and let go of its output, within the
    /// time and the size; it reads whole; every id is one of ours, once.
    fn one<O: About + api::DeserializeOwned>(
        &mut self,
        name: &'static str,
        ask: &[u8],
        list: &List<'_>,
    ) -> Result<Vec<O>, Heard> {
        let found = self
            .found
            .as_ref()
            .map_err(|e| Heard::NotRun("plugins-unread", e.clone()))?;
        let Some(f) = found.iter().find(|f| f.folder == name) else {
            return Err(Heard::NotInstalled);
        };
        let m = f
            .manifest
            .as_ref()
            .map_err(|e| Heard::NotRun("not-read", e.clone()))?;
        let folder = self.dir.join(&f.folder);
        let exe =
            runnable(m, &folder, &self.switches, name, cfg!(windows)).map_err(|n| match n {
                No::Off => Heard::Off,
                n => Heard::NotRun(n.word(), n.text()),
            })?;
        if self.left.is_zero() {
            return Err(Heard::NoTime);
        }
        let limit = ONE.min(self.left);
        let ran = run_filter(
            &Filter {
                program: &exe,
                args: &[],
                cwd: &folder,
                env: &self.env,
                limit,
                out_cap: api::MAX_BYTES,
            },
            ask.to_vec(),
        );
        let r = ran.map_err(|e| Heard::Dropped("not-started", e.to_string()))?;
        self.left = self.left.saturating_sub(r.took);
        let said = || aib_ledger::events::clean_text(&String::from_utf8_lossy(&r.err));
        match r.ended {
            Ended::Exit(Some(0)) => {}
            Ended::Exit(c) => {
                let c = c.map_or("no code".into(), |c| c.to_string());
                return Err(Heard::Dropped("ended-badly", format!("{c} {}", said())));
            }
            Ended::Late => return Err(Heard::Dropped("late", format!("{} ms", limit.as_millis()))),
            Ended::TooMuch => return Err(Heard::Dropped("too-much", String::new())),
            Ended::HeldOpen => return Err(Heard::Dropped("held-open", String::new())),
            Ended::Stopped => return Err(Heard::Dropped("stopped", String::new())),
        }
        let a: Answer<O> = api::read(&r.out).map_err(|e| Heard::Dropped("not-read", e))?;
        if a.v != api::V {
            return Err(Heard::Dropped("other-form", a.v.to_string()));
        }
        list.known(&a.opinions).map_err(dropped)?;
        Ok(a.opinions)
    }
}

fn dropped((word, text): (&'static str, String)) -> Heard {
    Heard::Dropped(word, text)
}

type Bad = (&'static str, String);

/// The base's own list, to hold an answer against.
pub struct List<'a> {
    ask: &'a Ask,
    items: BTreeMap<&'a str, &'a api::Item>,
}

impl<'a> List<'a> {
    pub fn of(ask: &'a Ask, items: &'a [Item]) -> List<'a> {
        List {
            ask,
            items: items.iter().map(|i| (i.id(), &i.ask)).collect(),
        }
    }

    pub fn known<O: About>(&self, opinions: &[O]) -> Result<(), Bad> {
        let mut seen = BTreeSet::new();
        for o in opinions {
            if !self.items.contains_key(o.id()) {
                return Err(("not-listed", short(o.id())));
            }
            if !seen.insert(o.id()) {
                return Err(("twice", short(o.id())));
            }
        }
        Ok(())
    }

    /// ② A need that is not in the item's list drops the answer; one that is there after all
    /// drops only this opinion (it may have come since).
    pub fn cannot(&self, a: Vec<Cannot>) -> Result<BTreeMap<String, usize>, Bad> {
        let mut out = BTreeMap::new();
        for c in a {
            let need = self.items[c.id.as_str()].needs.get(c.need as usize);
            let Some(need) = need else {
                return Err(("no-such-need", short(&c.id)));
            };
            if missing(Path::new(&self.ask.root), need) == Some(true) {
                out.insert(c.id, c.need as usize);
            }
        }
        Ok(out)
    }

    /// ③ judged again from the start: a row that is not this item's last drops the answer; the
    /// last run must have passed, on this very project, with these very settings.
    pub fn same(&self, a: Vec<Same>) -> Result<BTreeMap<String, String>, Bad> {
        let mut out = BTreeMap::new();
        for s in a {
            let last = self.items[s.id.as_str()].last.as_ref();
            let Some(l) = last.filter(|l| l.row == s.row) else {
                return Err(("not-its-row", short(&s.id)));
            };
            if l.state == "bit"
                && known_same(&l.tree, &self.ask.tree)
                && known_same(&l.env, &self.ask.env)
            {
                out.insert(s.id, s.row);
            }
        }
        Ok(out)
    }

    pub fn hosts(&self, a: Vec<Place>) -> Result<BTreeMap<String, String>, Bad> {
        let mut out = BTreeMap::new();
        for p in a {
            if !self.ask.hosts.iter().any(|h| h.name == p.host) {
                return Err(("no-such-host", short(&p.id)));
            }
            out.insert(p.id, p.host);
        }
        Ok(out)
    }
}

fn known_same(a: &Option<String>, b: &Option<String>) -> bool {
    a.is_some() && a == b
}

fn short(id: &str) -> String {
    aib_ledger::events::clean_text(id)
        .chars()
        .take(16)
        .collect()
}

/// Is this need missing? None = it cannot be told.
pub fn missing(root: &Path, need: &Need) -> Option<bool> {
    match need {
        Need::Program { name } => Some(program(name, root).is_none()),
        Need::Path { path } => match root.join(path).symlink_metadata() {
            Ok(_) => Some(false),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(true),
            Err(_) => None,
        },
        Need::Once { file, text } => {
            let t = own_text(root, file)?;
            Some(t.matches(text.as_str()).count() != 1)
        }
    }
}

/// The text of a plain file of the project: a name that leads out of it is not opened, nor is
/// something that is no file (a pipe would be waited for).
pub fn own_text(root: &Path, file: &str) -> Option<String> {
    let p = aib_knife::runner::resolve_safe_target(root, file).ok()?;
    if !p.metadata().ok()?.is_file() {
        return None;
    }
    std::fs::read_to_string(p).ok()
}

/// The file `name` starts, as [`crate::command`] starts it.
pub fn program(name: &str, root: &Path) -> Option<PathBuf> {
    program_in(
        name,
        root,
        std::env::var_os("PATH").as_deref(),
        cfg!(windows).then(|| std::env::var("PATHEXT").unwrap_or(".COM;.EXE;.BAT;.CMD".into())),
    )
}

/// `endings`: Windows' PATHEXT. There `npm` is `npm.cmd`, and beside it lies a `npm` for other
/// shells that Windows cannot start: a name without one of the endings is never taken as it is.
fn program_in(
    name: &str,
    root: &Path,
    path: Option<&std::ffi::OsStr>,
    endings: Option<String>,
) -> Option<PathBuf> {
    let one = |p: PathBuf| -> Option<PathBuf> {
        let file = |p: &Path| p.metadata().is_ok_and(|m| m.is_file());
        let Some(ends) = &endings else {
            return file(&p).then_some(p);
        };
        let lower = p.to_string_lossy().to_ascii_lowercase();
        let ends: Vec<&str> = ends.split(';').filter(|e| !e.is_empty()).collect();
        if ends
            .iter()
            .any(|e| lower.ends_with(&e.to_ascii_lowercase()))
            && file(&p)
        {
            return Some(p);
        }
        ends.iter()
            .map(|e| {
                let mut n = p.clone().into_os_string();
                n.push(e);
                PathBuf::from(n)
            })
            .find(|p| file(p))
    };
    if name.is_empty() {
        return None;
    }
    if name.contains('/') || name.contains('\\') {
        return one(root.join(name));
    }
    std::env::split_paths(path?).find_map(|d| one(d.join(name)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::tests::knife;
    use aib_timesave_api::{Host, Last, RankWhy, V};

    fn ask(items: &[Item]) -> Ask {
        Ask {
            v: V,
            root: String::new(),
            items: items.iter().map(|i| i.ask.clone()).collect(),
            changed: vec![],
            hosts: vec![Host {
                name: "here".into(),
                slots: 1,
            }],
            tree: Some("t".into()),
            env: Some("e".into()),
        }
    }

    fn two() -> Vec<Item> {
        let mut a = Item::knife(knife("a", "one"));
        a.ask.last = Some(Last {
            state: "bit".into(),
            row: "r:1".into(),
            tree: Some("t".into()),
            env: Some("e".into()),
        });
        vec![a, Item::knife(knife("b", "two"))]
    }

    #[test]
    fn an_id_that_is_not_ours_or_comes_twice_drops_the_answer() {
        let items = two();
        let ask = ask(&items);
        let l = List::of(&ask, &items);
        let r = |id: &str| Rank {
            id: id.into(),
            rank: 0,
            why: RankWhy::Rest,
        };
        let a = items[0].id();
        assert_eq!(l.known(&[r(a), r(items[1].id())]), Ok(()));
        // saying nothing about an item is no error: it runs
        assert_eq!(l.known(&[r(a)]), Ok(()));
        assert_eq!(l.known(&[r("nope")]).unwrap_err().0, "not-listed");
        assert_eq!(l.known(&[r(a), r(a)]).unwrap_err().0, "twice");
    }

    #[test]
    fn same_is_judged_again_and_a_row_that_is_not_its_last_drops_the_answer() {
        let mut items = two();
        let a = items[0].id().to_owned();
        let b = items[1].id().to_owned();
        let say = |id: &str, row: &str| {
            vec![Same {
                id: id.into(),
                row: row.into(),
            }]
        };
        let ask0 = ask(&items);
        let l = List::of(&ask0, &items);
        assert_eq!(l.same(say(&a, "r:1")).unwrap().len(), 1);
        assert_eq!(l.same(say(&a, "r:2")).unwrap_err().0, "not-its-row");
        assert_eq!(l.same(say(&b, "r:1")).unwrap_err().0, "not-its-row");
        // each of these: the plugin says so, the base does not take it
        for change in 0..5 {
            let mut ask = ask0.clone();
            let last = items[0].ask.last.as_mut().unwrap();
            let keep = last.clone();
            match change {
                0 => last.state = "miss".into(),
                1 => last.tree = Some("u".into()),
                2 => last.env = Some("f".into()),
                3 => {
                    last.tree = None;
                    ask.tree = None;
                }
                _ => {
                    last.env = None;
                    ask.env = None;
                }
            }
            let got = List::of(&ask, &items).same(say(&a, "r:1")).unwrap();
            assert!(got.is_empty(), "reason: taken_with_change_{change}");
            items[0].ask.last = Some(keep);
        }
    }

    #[test]
    fn a_need_is_looked_at_again() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("src")).unwrap();
        std::fs::write(d.path().join("src/a.txt"), "one two two").unwrap();
        let items = two();
        let mut ask = ask(&items);
        ask.root = d.path().to_string_lossy().into_owned();
        let l = List::of(&ask, &items);
        let say = |i: usize, need| {
            vec![Cannot {
                id: items[i].id().into(),
                need,
            }]
        };
        // need 1 is the text: `two` is there twice, `one` once
        assert_eq!(l.cannot(say(1, 1)).unwrap().len(), 1);
        assert!(l.cannot(say(0, 1)).unwrap().is_empty(), "reason: believed");
        assert_eq!(l.cannot(say(0, 9)).unwrap_err().0, "no-such-need");
        let place = vec![Place {
            id: items[0].id().into(),
            host: "elsewhere".into(),
        }];
        assert_eq!(l.hosts(place).unwrap_err().0, "no-such-host");
    }

    /// On Windows a bare `npm` file lies beside `npm.cmd` and cannot be started.
    #[test]
    fn a_windows_name_is_found_by_its_ending() {
        let d = tempfile::tempdir().unwrap();
        let bin = d.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        for f in ["npm", "npm.cmd", "only-sh"] {
            std::fs::write(bin.join(f), "").unwrap();
        }
        let find = |n: &str, ends: Option<&str>| {
            program_in(n, d.path(), Some(bin.as_os_str()), ends.map(Into::into))
                .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        };
        let win = Some(".EXE;.cmd");
        assert_eq!(find("npm", win).as_deref(), Some("npm.cmd"));
        assert_eq!(find("npm.cmd", win).as_deref(), Some("npm.cmd"));
        assert_eq!(find("only-sh", win), None, "reason: not_startable_taken");
        assert_eq!(find("npm", None).as_deref(), Some("npm"));
        assert_eq!(find("./bin/npm", None).as_deref(), Some("npm"));
        assert_eq!(find("", None), None);
    }
}
