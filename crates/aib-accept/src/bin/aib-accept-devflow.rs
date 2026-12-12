//! `aib-accept-devflow`: 先不做 walked on a built aibd in a real browser, with real presses
//! (做法-真畫面走一遍-9ad07 r3). One project, one small item, two tasks; a seat works the first.
//! The steps are B1-B9 of that file, one `STEP` line each.
//!
//! The seat is opened by aibd itself, but nothing of it can start: no session policy, no login,
//! and no claude / codex on the PATH (looked for before anything starts, and watched for all the
//! way). Its copy is made here by hand, in the shape aibd's own has (`aibd-base.json` beside a
//! clone), because a claim keeps the head of it.
//!
//! What it does not prove: an AI at work, the copy aibd makes for a seat itself, the owner's
//! window, Firefox or Safari, the installer, speed. A picture proves nothing until somebody
//! looked at it. The browser's own requests (not the page's) are not seen.
//!
//! Run it where nobody else is logged in and no seat is being opened: the watch reads the whole
//! machine's process list. Do not stop it with Ctrl-C (it ends by itself in ten minutes): what
//! puts the browser away does not run then, and `<work>/browser`, with the page's credential in
//! it, is yours to take away. If this program itself panics, `<work>/browser.err` was not looked
//! at for a credential: do not pass the work folder on.
//!
//! Exit: 0 every check passed; 1 a check failed; 2 usage or a broken environment.

use aib_accept::browser::{differs, without, Asked, Browser};
use aib_accept::daemon::{self, aib_home, run_home, spaced_root, Aibd};
use aib_accept::{aiwatch, plain_path, Receipt};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

const USAGE: &str =
    "aib-accept-devflow --aibd PATH --browser PATH --shots DIR [--git PATH] [--keep]\n  \
    --aibd     the aibd binary to accept, built with its page (the default `web`)\n  \
    --browser  Google Chrome, Chromium or Edge; never looked for, never fetched\n  \
    --shots    a new or an empty folder for the pictures\n  \
    --git      the git to use (Windows must say one: its system folders have none)\n  \
    --keep     keep the work folder (aibd logs, data); the browser's profile is never kept\n\
    Do not press Ctrl-C: the browser's profile would stay, with a credential in it.";

/// The whole walk ends by then, whatever it is waiting for.
const LIMIT_S: u64 = 600;
const WAIT_S: u64 = 10;
/// aibd's built-in persona (no cards file is needed).
const PERSONA: &str = "aib000";
const SMALL: &str = "Basket";
const ONE: &str = "Count the pears";
const TWO: &str = "Count the plums";
const WHY: &str = "After the demo";

/// What the page is to say, written here and not read off the page's own table: a wrong word
/// there must be red here.
struct Words {
    lang: &'static str,
    open: &'static str,
    skip: &'static str,
    unskip: &'static str,
    go: &'static str,
    cancel: &'static str,
    running: &'static str,
    below: &'static str,
    no_why: &'static str,
    aside: &'static str,
    aside_all: &'static str,
}

const WORDS: [Words; 4] = [
    Words {
        lang: "zh-TW",
        open: "打開",
        skip: "先不做",
        unskip: "加回來",
        go: "確定",
        cancel: "取消",
        running: "它正在做「寫程式」這一格,\
                  先不做會請它停在下一個能停的地方,工作夾留著。",
        below: "下面都先不做了;加回下面任一項,它就跟著回來",
        no_why: "原因 1–200 字,前後不能有空白",
        aside: "先不做:After the demo",
        aside_all: "先不做:任務都先不做",
    },
    Words {
        lang: "en",
        open: "Open",
        skip: "Not now",
        unskip: "Bring back",
        go: "OK",
        cancel: "Cancel",
        running: "It is working on “Write the code”; Not now asks it to stop at the next place \
                  it can, and keeps its work folder.",
        below: "Everything under it is set to not now; bring any one back and this comes back \
                with it",
        no_why: "A reason has 1–200 characters, no space at either end",
        aside: "Not now: After the demo",
        aside_all: "Not now: All its tasks are set to not now",
    },
    Words {
        lang: "ja",
        open: "開く",
        skip: "後回し",
        unskip: "戻す",
        go: "決定",
        cancel: "キャンセル",
        running: "「コードを書く」を作業中です。後回しにすると、\
                  次に止められるところで止めるよう頼みます。作業フォルダは残ります。",
        below: "この下はすべて後回しです。どれか 1 つを戻すと、これも一緒に戻ります",
        no_why: "理由は 1〜200 文字、前後に空白なしです",
        aside: "後回し:After the demo",
        aside_all: "後回し:タスクがすべて後回し",
    },
    Words {
        lang: "ko",
        open: "열기",
        skip: "나중에",
        unskip: "되돌리기",
        go: "확인",
        cancel: "취소",
        running: "「코드 쓰기」 단계를 하는 중입니다. 나중에로 두면 \
                  다음에 멈출 수 있는 곳에서 멈추라고 하고, 작업 폴더는 남깁니다.",
        below: "아래가 모두 나중에로 되어 있습니다. 하나를 되돌리면 이것도 함께 돌아옵니다",
        no_why: "이유는 1–200자, 앞뒤 공백 없이 써야 합니다",
        aside: "나중에: After the demo",
        aside_all: "나중에: 작업이 모두 나중에",
    },
];

/// The page's own name of a look, and the one in the picture's name.
const LOOKS: [(&str, &str); 2] = [("ocean", "dark"), ("light", "light")];

/// The failed requests the steps bring, all of them, counted before the first run: 先不做 of the
/// task being worked is asked once each time (B2, B4, B5a, B6, and twice for each of the eight
/// looks of B8).
fn meant() -> Vec<String> {
    let asked = 4 + 2 * WORDS.len() * LOOKS.len();
    vec!["POST /api/v1/act dev_flow_item_defer 409 item_running".to_owned(); asked]
}

struct Args {
    aibd: PathBuf,
    browser: PathBuf,
    shots: PathBuf,
    git: Option<PathBuf>,
    keep: bool,
}

fn parse_args(a: &[String]) -> Result<Args, String> {
    let (mut aibd, mut browser, mut shots, mut git) = (None, None, None, None);
    let mut keep = false;
    let mut it = a.iter();
    while let Some(x) = it.next() {
        let to = match x.as_str() {
            "--aibd" => &mut aibd,
            "--browser" => &mut browser,
            "--shots" => &mut shots,
            "--git" => &mut git,
            "--keep" => {
                keep = true;
                continue;
            }
            _ => return Err(format!("unknown argument {x}")),
        };
        let v = it.next().ok_or_else(|| format!("{x} needs a value"))?;
        *to = Some(PathBuf::from(v));
    }
    let file = |p: Option<PathBuf>, what: &str| -> Result<PathBuf, String> {
        let p = p.ok_or_else(|| format!("{what} is required"))?;
        let p = std::fs::canonicalize(&p).map_err(|e| format!("{what} {}: {e}", p.display()))?;
        match p.is_file() {
            true => Ok(plain_path(p)),
            false => Err(format!("{what} {} is not a file", p.display())),
        }
    };
    // not made real: git beside a link (Homebrew's) is meant by the link's own folder
    let git = match git {
        Some(g) if g.is_absolute() && g.is_file() => Some(g),
        Some(g) => return Err(format!("--git {} is not a whole path to it", g.display())),
        None if cfg!(windows) => return Err("--git is required on Windows".into()),
        None => None,
    };
    Ok(Args {
        aibd: file(aibd, "--aibd")?,
        browser: file(browser, "--browser")?,
        shots: shots.ok_or("--shots is required")?,
        git,
        keep,
    })
}

/// The pictures' folder: made when it is not there; one with anything in it is refused.
fn shots_folder(p: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(p).map_err(|e| format!("--shots {}: {e}", p.display()))?;
    let mut all = std::fs::read_dir(p).map_err(|e| format!("--shots {}: {e}", p.display()))?;
    match all.next() {
        Some(_) => Err(format!("--shots {} is not empty", p.display())),
        None => std::fs::canonicalize(p).map_err(|e| format!("--shots: {e}")),
    }
}

/// The PATH aibd is started with: the system's, the folder of `git` before it.
fn path_for(work: &Path, git: Option<&Path>) -> Result<OsString, String> {
    let env = daemon::run_env(work);
    let system = env.into_iter().find(|(k, _)| *k == "PATH").map(|(_, v)| v);
    let system = system.ok_or("no PATH for aibd")?;
    let first = git.and_then(Path::parent).map(Path::to_path_buf);
    let all = first.into_iter().chain(std::env::split_paths(&system));
    std::env::join_paths(all).map_err(|e| format!("PATH: {e}"))
}

/// The AI programs in the folders aibd looks in: none may be there.
fn ai_programs(path: &OsString, home: &Path) -> Vec<PathBuf> {
    let own = home.join(".local").join("bin");
    let mut out = Vec::new();
    for dir in std::env::split_paths(path).chain([own]) {
        for name in aiwatch::AI_NAMES {
            for end in ["", ".exe", ".cmd", ".bat"] {
                let p = dir.join(format!("{name}{end}"));
                if std::fs::symlink_metadata(&p).is_ok() {
                    out.push(p);
                }
            }
        }
    }
    out
}

/// One git command of the preparation: no settings but the ones given here.
fn git(exe: &Path, work: &Path, at: &Path, args: &[&str]) -> Result<(), String> {
    let hooks = work.join("no-hooks");
    std::fs::create_dir_all(&hooks).map_err(|e| format!("hooks folder: {e}"))?;
    let mut c = Command::new(exe);
    c.env_clear()
        .envs(daemon::run_env(work))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .current_dir(at)
        .args(["-c", "user.name=walk"])
        .args(["-c", "user.email=walk@example.invalid"])
        .args(["-c", "commit.gpgsign=false"])
        .arg("-c")
        .arg(format!("core.hooksPath={}", hooks.display()))
        .args(args)
        .stdin(Stdio::null());
    let o = c.output().map_err(|e| format!("git did not start: {e}"))?;
    if o.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&o.stderr).into_owned();
    Err(format!("git {}: {said}", args.join(" ")))
}

/// A seat's copy as aibd makes one: a repository of one commit, a clone of it on a branch of its
/// own, and the base file beside the clone. The copy's folder is answered, its real path.
fn make_copy(exe: &Path, work: &Path, data: &Path) -> Result<PathBuf, String> {
    let root = data.join("seat-work").join("walk");
    let seat = root.join("w1");
    std::fs::create_dir_all(&seat).map_err(|e| format!("seat folder: {e}"))?;
    let root = plain_path(std::fs::canonicalize(&root).map_err(|e| format!("seat folder: {e}"))?);
    let (base, seat) = (root.join("base"), root.join("w1"));
    std::fs::create_dir(&base).map_err(|e| format!("base folder: {e}"))?;
    let run = |at: &Path, args: &[&str]| git(exe, work, at, args);
    run(&base, &["init", "-q", "-b", "main"])?;
    std::fs::write(base.join("pears.txt"), "three\n").map_err(|e| format!("base file: {e}"))?;
    run(&base, &["add", "pears.txt"])?;
    run(&base, &["commit", "-q", "-m", "walk"])?;
    let clone = [
        "clone",
        "-q",
        "--no-hardlinks",
        "--no-tags",
        "../base",
        "tree",
    ];
    run(&seat, &clone)?;
    let tree = seat.join("tree");
    run(&tree, &["checkout", "-q", "-b", "seat/walk-1212"])?;
    let said = json!({ "base": base, "author": "walk" }).to_string();
    std::fs::write(seat.join("aibd-base.json"), said).map_err(|e| format!("base file: {e}"))?;
    Ok(tree)
}

/// Where a press is to land: the row of an item in the tree (its own, not of what is under it),
/// or the open card.
#[derive(Clone, Copy)]
enum Where<'a> {
    Row(&'a str),
    Card,
}

impl Where<'_> {
    fn css(self) -> String {
        match self {
            Where::Row(id) => format!("#dfTreeRows li[data-item=\"{id}\"]"),
            Where::Card => "#dfCdActs".to_owned(),
        }
    }
}

/// A place in a row or a card: its buttons, or the row that asks first.
const BAR: &str = " > .dfbtns";
const WHY_BOX: &str = " > .dfln";
const ASK: &str = " > .dfask";

/// The project as the steps know it.
struct Made {
    small: String,
    one: String,
    two: String,
}

/// aibd and the page open on it.
struct Walk<'a> {
    d: &'a Aibd,
    b: &'a mut Browser,
    origin: String,
    secrets: Vec<String>,
    shots: &'a Path,
    project: String,
    made: Made,
    /// The requests whose end was looked at, by the browser's id.
    looked: BTreeSet<String>,
    failed: Vec<String>,
    failed_at: BTreeSet<String>,
    /// How often the browser asked for an icon of its own accord.
    icons: usize,
}

type Said = Result<String, String>;

fn same(what: &str, want: &Value, got: &Value) -> Result<(), String> {
    if want == got {
        return Ok(());
    }
    Err(format!("{what}: want {want}, got {got}"))
}

/// `path` with the ids of projects and items taken out.
fn plain_ids(path: &str) -> String {
    let one = |s: &str| match s.split_once('_') {
        Some(("dfp" | "dfi", id)) if id.len() == 16 => "{id}".to_owned(),
        _ => s.to_owned(),
    };
    path.split('/').map(one).collect::<Vec<_>>().join("/")
}

/// The browser's own ask for an icon aibd has none of: no page asked for it. This one address,
/// asked plainly and not found; any other 404 is a failed request (aeb5c REVIEW 8163cb8e6 M2).
fn own_icon(a: &Asked, origin: &str) -> bool {
    a.method == "GET"
        && a.url.strip_prefix(origin) == Some("/favicon.ico")
        && a.status == 404
        && a.lost.is_none()
}

/// The `type` of an act's body.
fn act_of(body: &str) -> String {
    let v: Value = serde_json::from_str(body).unwrap_or_default();
    v["type"].as_str().unwrap_or("").to_owned()
}

impl Walk<'_> {
    fn get(&self, path: &str) -> Result<Value, String> {
        let a = self.d.call("GET", path, None, 30)?;
        match a.code {
            200 => Ok(a.json),
            n => Err(format!("GET {path}: http {n} {}", a.json)),
        }
    }

    /// The project's whole tree as aibd has it.
    fn tree(&self) -> Result<Value, String> {
        self.get(&format!("/api/v1/dev-flow/projects/{}/items", self.project))
    }

    fn item(&self, id: &str) -> Result<Value, String> {
        let v = self.tree()?;
        let all = v["items"].as_array();
        let one = all.and_then(|a| a.iter().find(|i| i["id"] == id));
        one.cloned().ok_or_else(|| "not in the tree".to_owned())
    }

    /// Where task one is: its cell, and whether its time runs there.
    fn at_work(&self) -> Result<Value, String> {
        at_work(&self.get(&format!("/api/v1/dev-flow/items/{}/card", self.made.one))?)
    }

    /// All a step may not change: the tree and task one's place in it.
    fn now(&self) -> Result<Value, String> {
        Ok(json!([self.tree()?, self.at_work()?]))
    }

    /// Looks at the end of every request since the last look: its code is in its answer, which
    /// the browser forgets when the page is opened again.
    fn look(&mut self) {
        let all = self.b.told.asked.clone();
        for a in all.iter().filter(|a| a.status >= 400 || a.lost.is_some()) {
            if !self.looked.insert(a.id.clone()) {
                continue;
            }
            if own_icon(a, &self.origin) {
                self.icons += 1;
                self.failed_at.insert(a.url.clone());
                continue;
            }
            let path = a.url.strip_prefix(&self.origin).unwrap_or(&a.url);
            let path = plain_ids(path.split('?').next().unwrap_or(path));
            let act = act_of(&a.body);
            let act = if act.is_empty() {
                act
            } else {
                format!(" {act}")
            };
            let end = match &a.lost {
                Some(why) => why.clone(),
                None => {
                    let body = self.b.answer_of(&a.id).unwrap_or_default();
                    let v: Value = serde_json::from_str(&body).unwrap_or_default();
                    format!("{} {}", a.status, v["code"].as_str().unwrap_or("?"))
                }
            };
            self.failed.push(format!("{} {path}{act} {end}", a.method));
            self.failed_at.insert(a.url.clone());
        }
    }

    /// How many requests that write the page has sent.
    fn posts(&self) -> usize {
        let all = self.b.told.asked.iter();
        all.filter(|a| a.method != "GET").count()
    }

    /// What was answered to the last act `kind` the page sent, when it was taken.
    fn taken(&mut self, kind: &str) -> Result<Value, String> {
        let mut all = self.b.told.asked.iter().rev();
        let last = all.find(|a| act_of(&a.body) == kind);
        let (id, status) = last.map(|a| (a.id.clone(), a.status)).ok_or("not sent")?;
        if status != 200 {
            return Err(format!("{kind}: answered {status}"));
        }
        let text = self.b.answer_of(&id)?;
        serde_json::from_str(&text).map_err(|_| format!("{kind}: an answer not JSON"))
    }

    /// Presses the one thing `css` finds that is seen and, with `words`, says just them. None or
    /// more than one, one switched off and one with something over it are errors.
    fn press(&mut self, css: &str, words: Option<&str>) -> Result<(), String> {
        let js = format!(
            "(() => {{ const w = {}; const all = [...document.querySelectorAll({})].filter((e) => \
             {{ const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0 && \
             getComputedStyle(e).visibility !== 'hidden' && (w === null || \
             e.textContent.trim() === w); }}); if (all.length !== 1) return {{ n: all.length }}; \
             const e = all[0]; e.scrollIntoView({{ block: 'center', behavior: 'instant' }}); \
             const r = e.getBoundingClientRect(), x = r.x + r.width / 2, y = r.y + r.height / 2; \
             const t = document.elementFromPoint(x, y); return {{ n: 1, x, y, off: !!e.disabled, \
             on: !!t && (t === e || e.contains(t)), top: t ? t.tagName + '.' + t.className : '' \
             }}; }})()",
            json!(words),
            json!(css)
        );
        let name = words.unwrap_or(css);
        let what = format!("「{name}」 in {css}");
        let end = Instant::now() + Duration::from_secs(WAIT_S);
        let at = loop {
            let at = self.b.ask(&js)?;
            if at["n"] == 1 && at["off"] == false && at["on"] == true {
                break at;
            }
            if Instant::now() >= end {
                return Err(match at["n"].as_u64() {
                    Some(1) if at["off"] == true => format!("{what} is switched off"),
                    Some(1) => format!("{what}: {} is on top of it", at["top"]),
                    n => format!("{what}: {} of them, not one", n.unwrap_or(0)),
                });
            }
            daemon::pause(100);
        };
        let place = |k: &str| at[k].as_f64().ok_or("no place to press");
        self.b.press(place("x")?, place("y")?)
    }

    fn button(&mut self, at: Where<'_>, part: &str, words: &str) -> Result<(), String> {
        self.press(&format!("{}{part} button", at.css()), Some(words))
    }

    /// Waits until the one `css` finds says just `words`, where it can be seen.
    fn says(&mut self, css: &str, words: &str) -> Result<(), String> {
        let js = format!(
            "(() => {{ const a = document.querySelectorAll({}); if (a.length !== 1) return false; \
             const r = a[0].getBoundingClientRect(); return r.width > 0 && r.height > 0 && \
             getComputedStyle(a[0]).visibility !== 'hidden' && \
             a[0].textContent.trim() === {}; }})()",
            json!(css),
            json!(words)
        );
        let Err(e) = self.b.wait(&format!("「{words}」 seen"), WAIT_S, &js) else {
            return Ok(());
        };
        let there = format!(
            "[...document.querySelectorAll({})].map((e) => e.textContent)",
            json!(css)
        );
        Err(format!("{e}; there: {}", self.b.ask(&there)?))
    }

    fn gone(&mut self, css: &str) -> Result<(), String> {
        let js = format!("!document.querySelector({})", json!(css));
        self.b
            .wait(&format!("{css} to go"), WAIT_S, &js)
            .map(|_| ())
    }

    /// Opens the page again in the look and the language given, and goes into the project from
    /// the list, as a person does.
    fn enter(&mut self, w: &Words, look: &str) -> Result<(), String> {
        self.look();
        let set = format!(
            "localStorage.setItem('aib.ws.lang', {}); localStorage.setItem('aib.ws.theme', {}); 1",
            json!(w.lang),
            json!(look)
        );
        self.b.ask(&set)?;
        self.b.open(&format!("{}/dev-flow.html", self.origin))?;
        // the list with the board's counts: the plain one is hidden once the board is read
        self.press("#dfBoardRows .dfrow button", Some(w.open))?;
        self.press(".dfstb[data-at=\"split\"]", None)?;
        let Made { small, one, two } = &self.made;
        let rows = [(small, SMALL), (one, ONE), (two, TWO)];
        let rows = rows.map(|(id, name)| (Where::Row(id).css(), name));
        for (row, name) in rows {
            self.says(&format!("{row} > .dfithead > .dfnm"), name)?;
        }
        let shown = self.b.ask("document.documentElement.dataset.theme")?;
        same("the look", &json!(look), &shown)
    }

    /// Presses 先不做 at `at`, types `why` and presses 確定.
    fn put_aside(&mut self, w: &Words, at: Where<'_>, why: &str) -> Result<(), String> {
        self.button(at, BAR, w.skip)?;
        self.press(&format!("{}{WHY_BOX} input", at.css()), None)?;
        self.b.write(why)?;
        self.button(at, WHY_BOX, w.go)
    }

    /// The question is there, word for word.
    fn asked(&mut self, w: &Words, at: Where<'_>) -> Result<(), String> {
        self.says(&format!("{}{ASK} > p", at.css()), w.running)
    }

    /// Task one, worked now: put aside with the question said yes to.
    fn aside_one(&mut self, w: &Words, at: Where<'_>) -> Result<(), String> {
        self.put_aside(w, at, WHY)?;
        self.asked(w, at)?;
        self.button(at, ASK, w.go)?;
        self.gone(&format!("{}{ASK}", at.css()))
    }

    /// Task two, worked by nobody: put aside at once.
    fn aside_two(&mut self, w: &Words) -> Result<(), String> {
        let two = self.made.two.clone();
        self.put_aside(w, Where::Row(&two), WHY)?;
        self.row_aside(&two, w.aside)
    }

    /// The row of `id` says it is put aside, in `words`.
    fn row_aside(&mut self, id: &str, words: &str) -> Result<(), String> {
        let row = Where::Row(id).css();
        self.says(&format!("{row} > .dfithead > .dfst"), words)
    }

    /// The small item's row: put aside by what is under it, said in words, with nothing to press
    /// to bring it back alone.
    fn small_aside(&mut self, w: &Words) -> Result<(), String> {
        let small = self.made.small.clone();
        self.row_aside(&small, w.aside_all)?;
        let bar = format!("{}{BAR}", Where::Row(&small).css());
        self.says(&format!("{bar} > .dfat"), w.below)?;
        let back = format!(
            "[...document.querySelectorAll({})].filter((e) => e.textContent.trim() === {}).length",
            json!(format!("{bar} > button")),
            json!(w.unskip)
        );
        same("加回來 on the small item", &json!(0), &self.b.ask(&back)?)
    }

    fn picture(&mut self, name: &str, css: &str) -> Result<(), String> {
        let show = format!(
            "document.querySelector({}).scrollIntoView({{ block: 'center', behavior: 'instant' \
             }}); 1",
            json!(css)
        );
        self.b.ask(&show)?;
        self.b.picture(&self.shots.join(format!("{name}.png")))
    }

    /// Task one put aside at `at`, all of it looked at: aibd has the reason and the person's own
    /// hand, the seat was asked to stop and its time stands.
    fn put_aside_all_the_way(&mut self, w: &Words, at: Where<'_>) -> Said {
        self.aside_one(w, at)?;
        let one = self.made.one.clone();
        self.row_aside(&one, w.aside)?;
        let aside = self.item(&one)?["aside"].clone();
        same("the reason", &json!(WHY), &aside["reason"])?;
        same("by_flow", &json!(false), &aside["by_flow"])?;
        let got = self.taken("dev_flow_item_defer")?;
        same("stopped", &json!(one), &got["stopped"][0]["item"])?;
        same("its time", &json!(["code", false]), &self.at_work()?)?;
        Ok(format!("{aside}; stopped {}", got["stopped"]))
    }

    /// Task one brought back at `at`: in the same cell, at work again.
    fn bring_back(&mut self, w: &Words, at: Where<'_>) -> Said {
        let one = self.made.one.clone();
        self.button(at, BAR, w.unskip)?;
        self.gone(&format!("{} > .dfithead > .dfst", Where::Row(&one).css()))?;
        same("aside", &Value::Null, &self.item(&one)?["aside"])?;
        same("its time", &json!(["code", true]), &self.at_work()?)?;
        Ok("in code, at work again".into())
    }

    fn b1a(&mut self, w: &Words) -> Said {
        let one = self.made.one.clone();
        let (row, sent) = (Where::Row(&one), self.posts());
        self.button(row, BAR, w.skip)?;
        self.button(row, WHY_BOX, w.go)?;
        self.says("#dfTreeMsg", w.no_why)?;
        same("requests that write", &json!(sent), &json!(self.posts()))?;
        self.button(row, WHY_BOX, w.cancel)?;
        Ok("said, nothing sent".into())
    }

    fn b2(&mut self, w: &Words, was: &Value) -> Said {
        let one = self.made.one.clone();
        let row = Where::Row(&one);
        self.put_aside(w, row, WHY)?;
        self.asked(w, row)?;
        same("aibd", was, &self.now()?)?;
        Ok(format!("asked: {}", w.running))
    }

    fn b3(&mut self, w: &Words, was: &Value) -> Said {
        let one = self.made.one.clone();
        let row = Where::Row(&one);
        let sent = self.posts();
        self.button(row, ASK, w.cancel)?;
        self.gone(&format!("{}{ASK}", row.css()))?;
        same("aibd", was, &self.now()?)?;
        same("requests that write", &json!(sent), &json!(self.posts()))?;
        Ok("nothing changed, nothing sent".into())
    }

    /// The same in the card, opened by the task's name in the left tree.
    fn b5a(&mut self, w: &Words) -> Said {
        let side = |id: &str| format!("#dfSideRows li[data-item=\"{id}\"] >");
        let (small, one) = (side(&self.made.small), side(&self.made.one));
        let shut = format!("{small} .dftg[aria-expanded=\"false\"]");
        if self
            .b
            .ask(&format!("!!document.querySelector({})", json!(shut)))?
            == true
        {
            self.press(&shut, None)?;
        }
        self.press(&format!("{one} .dfsn"), Some(ONE))?;
        self.says("#dfCardName", ONE)?;
        let put = self.put_aside_all_the_way(w, Where::Card)?;
        let back = self.bring_back(w, Where::Card)?;
        self.press("#dfCardClose", None)?;
        let shut = "document.querySelector('#dfCard').hidden";
        self.b.wait("the card to shut", WAIT_S, shut)?;
        Ok(format!("in the card: {put}; {back}"))
    }

    fn b6(&mut self, w: &Words) -> Said {
        let one = self.made.one.clone();
        self.aside_two(w)?;
        self.aside_one(w, Where::Row(&one))?;
        self.row_aside(&one, w.aside)?;
        self.small_aside(w)?;
        let aside = self.item(&self.made.small)?["aside"].clone();
        same("by_flow", &json!(true), &aside["by_flow"])?;
        self.picture("B6", &Where::Row(&self.made.small).css())?;
        Ok(format!("{aside}; {}", w.aside_all))
    }

    fn rows_say(&mut self) -> Result<Value, String> {
        self.b
            .ask("document.querySelector('#dfTreeRows').textContent")
    }

    fn b7(&mut self, w: &Words, look: &str) -> Said {
        let (said, was) = (self.rows_say()?, self.now()?);
        self.enter(w, look)?;
        self.small_aside(w)?;
        same("the page", &said, &self.rows_say()?)?;
        same("aibd", &was, &self.now()?)?;
        Ok("the same after the page was opened again".into())
    }

    /// One language in one look; both tasks are put aside when it begins and when it ends.
    fn b8(&mut self, w: &Words, (look, name): (&str, &str)) -> Said {
        let (one, two) = (self.made.one.clone(), self.made.two.clone());
        self.enter(w, look)?;
        self.small_aside(w)?;
        let below = format!("{}{BAR}", Where::Row(&self.made.small).css());
        self.picture(&format!("B8-below-{}-{name}", w.lang), &below)?;
        self.bring_back(w, Where::Row(&one))?;
        self.button(Where::Row(&two), BAR, w.unskip)?;
        self.gone(&format!("{} > .dfithead > .dfst", Where::Row(&two).css()))?;
        self.put_aside(w, Where::Row(&one), WHY)?;
        self.asked(w, Where::Row(&one))?;
        let ask = format!("{}{ASK}", Where::Row(&one).css());
        self.picture(&format!("B8-ask-{}-{name}", w.lang), &ask)?;
        self.button(Where::Row(&one), ASK, w.cancel)?;
        self.gone(&ask)?;
        self.aside_two(w)?;
        self.aside_one(w, Where::Row(&one))?;
        self.row_aside(&one, w.aside)?;
        self.small_aside(w)?;
        Ok("both sentences word for word, two pictures".into())
    }

    /// What the browser told of the whole walk, kind by kind.
    fn b9(&mut self, r: &mut Receipt) {
        self.look();
        let icons = format!("{} times, 404 (the browser's own ask)", self.icons);
        r.note("B9 /favicon.ico", icons);
        let t = &self.b.told;
        let said = |lines: &[String]| -> Said {
            match lines {
                [] => Ok("0".into()),
                l => Err(format!("{}: {}", l.len(), l.join(" | "))),
            }
        };
        let has = |l: &&String| without(l, &self.secrets) != **l;
        let leaks = t.lines.iter().chain(&t.thrown).filter(has).count();
        let in_urls = t.asked.iter().map(|a| &a.url).filter(has).count();
        let none = |n: usize, what: &str| -> Said {
            match n {
                0 => Ok("0".into()),
                n => Err(format!("{n} {what} (taken out of this receipt)")),
            }
        };
        let net = t.net.iter().filter(|u| !self.failed_at.contains(*u));
        let net: Vec<String> = net.cloned().collect();
        let fails = said(&differs(&meant(), &self.failed));
        let fails = fails.map(|_| format!("{} as meant", meant().len()));
        let checks = [
            ("B9 thrown in the page", said(&t.thrown)),
            ("B9 console errors", said(&t.console)),
            ("B9 stopped by the page's rules", said(&t.stopped)),
            ("B9 network errors of no failed request", said(&net)),
            (
                "B9 requests to anywhere else",
                said(&t.outside(&self.origin)),
            ),
            ("B9 failed requests, one by one", fails),
            (
                "B9 the credential in a line of the page",
                none(leaks, "lines"),
            ),
            (
                "B9 the credential in an address",
                none(in_urls, "addresses"),
            ),
        ];
        for (step, said) in checks {
            check(r, step, said, &self.secrets);
        }
    }
}

/// The cell task one is in and whether its time runs there, off its card.
fn at_work(card: &Value) -> Result<Value, String> {
    let cell = card["at"]["cell"].as_str().ok_or("in no cell")?;
    let all = card["stations"].as_array().ok_or("no cells on the card")?;
    let runs = all
        .iter()
        .any(|s| s["cell"] == cell && s["since"].is_object());
    Ok(json!([cell, runs]))
}

/// One line of the receipt, no credential in it.
fn check(r: &mut Receipt, step: &str, said: Said, secrets: &[String]) -> bool {
    let clean = |s: String| without(&s, secrets);
    r.check(step, said.map(clean).map_err(clean))
}

/// The file of what the browser said of itself, which stays with the work folder: one with a
/// credential in it is taken away, and what it says is not told (afb95 REVIEW 77105d0d9 L1).
fn own_words(file: &Path, secrets: &[String]) -> Said {
    let all = std::fs::read(file).map_err(|e| format!("not read: {e}"))?;
    let text = String::from_utf8_lossy(&all);
    if without(&text, secrets) == text {
        return Ok(format!("{} bytes, none", all.len()));
    }
    match std::fs::remove_file(file) {
        Ok(()) => Err("there was one; the file is taken away".into()),
        Err(e) => Err(format!("there is one, and the file stays: {e}")),
    }
}

/// What the page's own acts make before it opens: the project on the fast rulebook, an item and
/// two tasks, the seat on task one and its claim. Task one is being worked when this is through.
fn prepare(d: &Aibd, tree: &Path) -> Result<(String, Made), String> {
    let mut n = 0;
    let mut act = |kind: &str, mut body: Value| -> Result<Value, String> {
        n += 1;
        body["type"] = json!(kind);
        body["idem_key"] = json!(format!("walk-{n}"));
        let a = d.act(&body, 60)?;
        match a.code {
            200 => Ok(a.json),
            c => Err(format!("{kind}: http {c} {}", a.json)),
        }
    };
    let id = |v: &Value| {
        v["id"]
            .as_str()
            .map(str::to_owned)
            .ok_or("no id in an answer")
    };
    let project = id(&act("dev_flow_project_create", json!({ "name": "Walk" }))?["project"])?;
    let fast = json!({
        "target": { "project": project },
        "rulebook": "builtin:fast",
        "dry_run": false,
    });
    act("dev_flow_rulebook_assign", fast)?;
    let mut add = |parent: Option<&str>, name: &str| -> Result<String, String> {
        let mut b = json!({ "project": project, "name": name, "how_to_test": "Open it and count" });
        if let Some(p) = parent {
            b["parent"] = json!(p);
        }
        Ok(id(&act("dev_flow_item_add", b)?["item"])?)
    };
    let small = add(None, SMALL)?;
    let (one, two) = (add(Some(&small), ONE)?, add(Some(&small), TWO)?);
    let open = json!({ "persona_uid": PERSONA, "provider": "claude", "mode": "work", "cwd": tree });
    let a = d.open_seat("walk-seat", &open)?;
    if !a.json["session"].is_null() {
        // not one with no id either: aibd's own end takes it down then
        let s = a.json["session"]["id"].as_str().unwrap_or("");
        let _ = d.call("DELETE", &format!("/api/v1/sessions/{s}"), None, 30);
        return Err("the seat's program started; stopped again, or with aibd".into());
    }
    let why = &a.json["session_error"]["code"];
    if a.code != 201 || why != "program_not_allowed" {
        return Err(format!("open the seat: http {} {}", a.code, a.json));
    }
    let seat = a.json["seat"]["seat_id"].as_str().ok_or("no seat id")?;
    let write = json!({ "item": one, "role": "write", "seat": seat });
    act("dev_flow_item_assign", write)?;
    let form = json!({
        "task": one,
        "words": "Count them",
        "how_to_test": "Open it and count",
        "files": ["pears.txt"],
        "rules": ["R25"],
    });
    let claim = json!({ "item": one, "kind": "claim", "body": form.to_string() });
    act("dev_flow_ticket_file", claim)?;
    let card = d.call(
        "GET",
        &format!("/api/v1/dev-flow/items/{one}/card"),
        None,
        30,
    )?;
    same(
        "task one after its claim",
        &json!(["code", true]),
        &at_work(&card.json)?,
    )?;
    Ok((project, Made { small, one, two }))
}

fn steps(k: &mut Walk<'_>, r: &mut Receipt) -> Result<(), String> {
    let secrets = k.secrets.clone();
    let go = |r: &mut Receipt, step: &str, said: Said| -> Result<(), String> {
        match check(r, step, said, &secrets) {
            true => Ok(()),
            false => Err(format!("stopped at {step}")),
        }
    };
    let (w, dark) = (&WORDS[0], LOOKS[0].0);
    let said = k
        .enter(w, dark)
        .map(|()| "the item and its two tasks".into());
    go(r, "B1 into the project from the list", said)?;
    go(r, "B1a no reason, nothing sent", k.b1a(w))?;
    let was = k.now()?;
    go(r, "B2 asked first", k.b2(w, &was))?;
    go(r, "B3 cancelled", k.b3(w, &was))?;
    let row = k.made.one.clone();
    go(
        r,
        "B4 put aside",
        k.put_aside_all_the_way(w, Where::Row(&row)),
    )?;
    let shot = k
        .picture("B4", &Where::Row(&row).css())
        .map(|()| "B4.png".into());
    go(r, "B4 picture", shot)?;
    go(r, "B5 brought back", k.bring_back(w, Where::Row(&row)))?;
    go(r, "B5a the same in the card", k.b5a(w))?;
    go(r, "B6 the small item goes with its tasks", k.b6(w))?;
    go(r, "B7 opened again", k.b7(w, dark))?;
    for w in &WORDS {
        for look in LOOKS {
            let step = format!("B8 {} {}", w.lang, look.1);
            go(r, &step, k.b8(w, look))?;
        }
    }
    Ok(())
}

/// The walk on a running aibd; `Err` is what no step could say.
fn walk(a: &Args, work: &Path, d: &mut Aibd, tree: &Path, r: &mut Receipt) -> Result<(), String> {
    let until = Instant::now() + Duration::from_secs(LIMIT_S);
    d.pair()?;
    let (project, made) = match prepare(d, tree) {
        Ok(x) => {
            r.pass("A task one is being worked", "claimed, in code");
            x
        }
        Err(e) => {
            r.fail("A task one is being worked", e);
            return Ok(());
        }
    };
    // a page of its own, as the browser's; the script's stays the script's
    let cred = d.pair_form("")?;
    let secrets = vec![cred.clone()];
    let d = &*d;
    let origin = format!("http://{}", d.addr);
    let mut b = Browser::start(&a.browser, work, until)?;
    r.note("browser", b.version()?);
    // the credential is of one tab: the page is opened, given it, and opened again
    b.open(&format!("{origin}/dev-flow.html"))?;
    let key = format!(
        "sessionStorage.setItem('aib.page_credential', {}); 1",
        json!(cred)
    );
    let given = b.ask(&key).map(|_| "in this tab only".into());
    let given = check(r, "the page has its credential", given, &secrets);
    let mut k = Walk {
        d,
        b: &mut b,
        origin,
        secrets: secrets.clone(),
        shots: &a.shots,
        project,
        made,
        looked: BTreeSet::new(),
        failed: Vec::new(),
        failed_at: BTreeSet::new(),
        icons: 0,
    };
    if given {
        if let Err(e) = steps(&mut k, r) {
            r.note("walk", without(&e, &secrets));
        }
        k.b9(r);
    }
    let away = b
        .close()
        .map(|()| "closed, its port shut, its profile gone".into());
    check(r, "the browser put away", away, &secrets);
    let words = own_words(&work.join("browser.err"), &secrets);
    check(
        r,
        "no credential in the browser's own words",
        words,
        &secrets,
    );
    let left = d.call("GET", "/api/v1/sessions", None, 30)?;
    let none = left.json["sessions"].as_array().map(Vec::len);
    let none = same("sessions", &json!(0), &json!(none)).map(|()| "0".into());
    check(r, "no session of a seat", none, &secrets);
    Ok(())
}

fn run(a: &Args, work: &Path, path: OsString, r: &mut Receipt) -> Result<(), String> {
    let switches = aib_home(work).join("state").join("aib-plugin");
    let data = work.join("data");
    for dir in [&switches, &data, &work.join("tmp")] {
        std::fs::create_dir_all(dir).map_err(|e| format!("folder {}: {e}", dir.display()))?;
    }
    std::fs::write(switches.join("switches.json"), "{\"ai-dev-flow\":\"on\"}\n")
        .map_err(|e| format!("write switches: {e}"))?;
    let git = a.git.clone().unwrap_or_else(|| "/usr/bin/git".into());
    let tree = make_copy(&git, work, &data)?;
    let path = path.into_string().map_err(|_| "a PATH that is not text")?;
    r.note("aibd's PATH", &path);
    let hand = "made by hand here; the copy aibd makes for a seat itself is not walked";
    r.note("the seat's copy", hand);
    let mut d = Aibd::start_in(&a.aibd, work, &data, "aibd", &[("PATH", path.as_str())])?;
    let walked = walk(a, work, &mut d, &tree, r);
    d.finish();
    walked
}

fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    if raw.iter().any(|a| a == "-h" || a == "--help") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let refused = |e: String| {
        eprintln!("{e}");
        println!("ACCEPT_FAIL environment");
        ExitCode::from(2)
    };
    let mut args = match parse_args(&raw) {
        Ok(a) => a,
        Err(e) => return refused(format!("{e}\n{USAGE}")),
    };
    args.shots = match shots_folder(&args.shots) {
        Ok(p) => p,
        Err(e) => return refused(e),
    };
    let work = spaced_root().join(format!("aib-accept-devflow-{}", std::process::id()));
    if let Err(e) = daemon::home_check(&work) {
        return refused(e);
    }
    let path = match path_for(&work, args.git.as_deref()) {
        Ok(p) => p,
        Err(e) => return refused(e),
    };
    let found = ai_programs(&path, &run_home(&work));
    if !found.is_empty() {
        return refused(format!("an AI program aibd would find: {found:?}"));
    }
    println!(
        "aib-accept-devflow {} os={} aibd={} browser={} git={:?}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        args.aibd.display(),
        args.browser.display(),
        args.git
    );
    let watch = match aiwatch::Watch::start() {
        Ok(w) => w,
        Err(e) => return refused(format!("process list: {e}")),
    };
    let mut r = Receipt::default();
    let ran = run(&args, &work, path, &mut r);
    let (line, none) = watch.finish().line();
    println!("{line}");
    let code = match ran {
        Err(e) => {
            r.fail("environment", e);
            2
        }
        Ok(()) => {
            if !none {
                r.fail("no AI program started", &line);
            }
            u8::from(r.failed > 0)
        }
    };
    println!("{}", r.last_line());
    if args.keep || code != 0 {
        println!("kept {}", work.display());
    } else if let Err(e) = std::fs::remove_dir_all(&work) {
        println!("kept {} ({e})", work.display());
    }
    println!("pictures {} (nobody looked yet)", args.shots.display());
    ExitCode::from(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    // AW1 the four languages are four: no sentence of one is another's, none has a hole left
    #[test]
    fn no_language_says_anothers_sentence() {
        let long = |w: &Words| [w.running, w.below, w.no_why, w.aside, w.aside_all];
        let mut all = BTreeSet::new();
        for w in &WORDS {
            for s in long(w) {
                assert!(all.insert(s), "reason: twice {s}");
                assert!(!s.contains(['{', '}']), "reason: a_hole {s}");
            }
            assert!(w.aside.ends_with(WHY), "reason: reason_not_said {}", w.lang);
        }
        assert_eq!(all.len(), 20);
    }

    // AW2 the questions are counted before the walk, one kind of failure and no other
    #[test]
    fn the_failed_requests_are_counted_beforehand() {
        let all = meant();
        assert_eq!(all.len(), 20);
        assert!(all.iter().all(|f| f.ends_with(" 409 item_running")));
    }

    // AW3 ids are taken out of a path, and only ids
    #[test]
    fn a_path_is_said_without_its_ids() {
        let path = plain_ids("/api/v1/dev-flow/items/dfi_0123456789abcdef/card");
        assert_eq!(path, "/api/v1/dev-flow/items/{id}/card");
        assert_eq!(plain_ids("/dev-flow.html"), "/dev-flow.html");
        assert_eq!(plain_ids("/a/dfi_short"), "/a/dfi_short");
    }

    // AW8 a credential in what the browser said of itself is red, its file goes, its words are not
    // told; a file not read is red too
    #[test]
    fn a_credential_in_the_browsers_own_words_is_red() {
        let name = format!("walk-err-{}", std::process::id());
        let file = std::env::temp_dir().join(name);
        let secrets = ["pear-1".to_owned()];
        assert!(own_words(&file, &secrets).is_err(), "reason: not_read");
        std::fs::write(&file, b"all is well \xff").unwrap();
        assert!(own_words(&file, &secrets).is_ok(), "reason: none_there");
        std::fs::write(&file, b"\xff said pear-1 here").unwrap();
        let said = own_words(&file, &secrets).expect_err("reason: let_by");
        assert!(!said.contains("pear"), "reason: told {said}");
        assert!(!file.exists(), "reason: file_stays");
    }

    // AW7 the browser's own ask for an icon is let by, and nothing that only looks like it
    #[test]
    fn only_the_browsers_own_icon_is_let_by() {
        let here = "http://127.0.0.1:80";
        let ask = |method: &str, url: &str, status: u16| Asked {
            id: "1".into(),
            method: method.into(),
            url: url.into(),
            body: String::new(),
            status,
            lost: None,
        };
        let icon = format!("{here}/favicon.ico");
        assert!(own_icon(&ask("GET", &icon, 404), here), "reason: icon");
        for (method, url, status) in [
            ("GET", format!("{here}/ws.css"), 404),
            ("GET", format!("{here}/x/favicon.ico"), 404),
            ("GET", "http://127.0.0.1:8080/favicon.ico".into(), 404),
            ("POST", icon.clone(), 404),
            ("GET", icon.clone(), 500),
        ] {
            let by = own_icon(&ask(method, &url, status), here);
            assert!(!by, "reason: let_by {method} {url} {status}");
        }
    }

    // AW4 a program of an AI in any folder aibd looks in is found, a link to nowhere too
    #[test]
    fn an_ai_program_is_found_wherever_aibd_looks() {
        let root = std::env::temp_dir().join(format!("walk-ai-{}", std::process::id()));
        let (bin, home) = (root.join("bin"), root.join("home"));
        let own = home.join(".local").join("bin");
        for d in [&bin, &own] {
            std::fs::create_dir_all(d).unwrap();
        }
        let path = std::env::join_paths([&bin]).unwrap();
        assert!(ai_programs(&path, &home).is_empty());
        std::fs::write(bin.join("codex.exe"), "").unwrap();
        std::fs::write(own.join("claude"), "").unwrap();
        assert_eq!(ai_programs(&path, &home).len(), 2);
        std::fs::remove_dir_all(&root).unwrap();
    }

    // AW5 a task at rest in its cell is not a task at work
    #[test]
    fn a_task_at_rest_is_not_at_work() {
        let card = |since: Value| {
            let mut cell = json!({ "cell": "code" });
            if !since.is_null() {
                cell["since"] = since;
            }
            json!({ "at": { "cell": "code" }, "stations": [{ "cell": "claim" }, cell] })
        };
        let on = at_work(&card(json!({ "at": "now", "kind": "work" })));
        assert_eq!(on, Ok(json!(["code", true])));
        assert_eq!(at_work(&card(Value::Null)), Ok(json!(["code", false])));
        assert!(at_work(&json!({})).is_err(), "reason: no_cell_taken");
    }

    // AW6 a folder with something in it is not written into
    #[test]
    fn pictures_go_to_an_empty_folder_only() {
        let dir = std::env::temp_dir().join(format!("walk-shots-{}", std::process::id()));
        assert!(shots_folder(&dir).is_ok(), "reason: not_made");
        std::fs::write(dir.join("old.png"), "").unwrap();
        assert!(shots_folder(&dir).is_err(), "reason: written_over");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
