//! An AI that says only in its words that it waits for the person is asked, once a turn, to put
//! up the card (`seat_now` with `state: decide` and 2–6 `options`), so that what it waits for is
//! in [`crate::needs`] and not only in a conversation nobody has open.
//!
//! - **Claude only**: the asking is a `Stop` hook, and the other brands have nothing like it.
//!   Which seats get it: [`seat_may`] (a host or site seat has no `seat_now`).
//! - **Where its words go: nowhere.** `aibd ctl ask-card`, the hook, looks at them on this
//!   computer ([`super::wait_words`]) and asks aibd, with the seat's own token and the existing
//!   `seat_now_check`, only whether the seat has a card already. No word is sent or kept.
//! - **Once a turn at most**: a turn going on because of a hook says so (`stop_hook_active`),
//!   and is let go.
//! - **Lets go on any doubt**: no transcript, no turn start, aibd not answering, the switch off.
//!   It is a help, not a defence (R24).
//! - **Off until the person turns it on** (page setting [`crate::page_prefs::ASK_CARD`] `{on}`):
//!   each time it asks, the seat says a few more words, which come out of the person's quota, and
//!   it adds a hook to how every claude seat starts. The hook is given at a seat's start; the
//!   switch is asked at each turn's end too, so off holds at once.

use std::path::Path;

use serde_json::{json, Value};

use crate::api::AppState;

/// `aibd ctl <this>`: the hook.
pub const CTL: &str = "ask-card";

/// How long Claude Code waits for the hook (seconds).
const HOOK_SECS: u64 = 10;

/// What its act names besides `since`: that the answer says [`check`] too.
pub const ASKS: &str = "card";

/// Whether a seat opened in `mode` can put a card up at all.
pub fn seat_may(mode: &str) -> bool {
    mode != "host" && !crate::site_seat::mode_may_site(Some(mode))
}

/// Whether the person turned it on; not read, not kept or anything else: off. Blocking.
pub fn on(data: &Path) -> bool {
    crate::page_prefs::get(data, crate::page_prefs::ASK_CARD).is_ok_and(|(v, _)| v["on"] == true)
}

// ---- the hook's place in a seat's start ----

/// The `Stop` entry, made from the status gate's own (`gate`, [`crate::seats::gate_settings`]):
/// the same program, quoted the same way, its other subcommand.
fn stop_entry(gate: &str) -> Option<Value> {
    let v: Value = serde_json::from_str(gate).ok()?;
    let cmd = v
        .pointer("/hooks/Stop/0/hooks/0/command")
        .and_then(Value::as_str)?;
    let (exe, rest) = cmd.split_once(" ctl now-gate ")?;
    let command = format!("{exe} ctl {CTL} {rest}");
    // it only looks: past this, Claude Code goes on without it
    Some(json!({"hooks": [{"type": "command", "command": command, "timeout": HOOK_SECS}]}))
}

/// `settings` with `entry` last among its `Stop` hooks; nothing else in it changes.
fn with_stop(mut settings: Value, entry: Value) -> Option<Value> {
    let o = settings.as_object_mut()?;
    let hooks = o.entry("hooks").or_insert_with(|| json!({}));
    let stop = hooks
        .as_object_mut()?
        .entry("Stop")
        .or_insert_with(|| json!([]));
    let stop = stop.as_array_mut()?;
    // a file kept from an earlier start has it already
    if !stop.contains(&entry) {
        stop.push(entry);
    }
    Some(settings)
}

/// Adds the hook to a claude seat's `argv` (after the status gate's place is settled): into the
/// one `--settings` it has, inline or a file, or as `alone` when it has none, since a second
/// `--settings` could take the first one's place (its sandbox). `false`: nothing was changed,
/// and the seat starts as it would have. Blocking.
pub fn add_hook(argv: &mut Vec<String>, gate: &str, alone: &Path) -> bool {
    let Some(entry) = stop_entry(gate) else {
        return false;
    };
    let write = |p: &Path, v: &Value| {
        crate::platform::write_private_file(p, v.to_string().as_bytes()).is_ok()
    };
    let Some(i) = argv.iter().position(|a| a == "--settings") else {
        let made = with_stop(json!({}), entry).is_some_and(|v| write(alone, &v));
        if made {
            let path = alone.to_string_lossy().into_owned();
            argv.extend(["--settings".to_owned(), path]);
        }
        return made;
    };
    let Some(value) = argv.get(i + 1).cloned() else {
        return false;
    };
    if let Ok(v @ Value::Object(_)) = serde_json::from_str::<Value>(&value) {
        let Some(v) = with_stop(v, entry) else {
            return false;
        };
        argv[i + 1] = v.to_string();
        return true;
    }
    let file = Path::new(&value);
    let kept = std::fs::read(file).ok();
    let kept = kept.and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    let new = kept.and_then(|v| with_stop(v, entry));
    new.is_some_and(|v| write(file, &v))
}

/// [`add_hook`] for a claude seat about to start, when it is one that may and the switch is on:
/// in [`crate::seats::start_session`], where an open, 重開, 清對話, 換模型 and 換帳號 all come through.
pub async fn for_start(st: &AppState, seat: &str, mode: &str, argv: &mut Vec<String>) {
    if !seat_may(mode) {
        return;
    }
    let data = crate::registry::data_of(st);
    let alone = st.sessions.private_dir().join(format!("ask-{seat}.json"));
    let mut mine = argv.clone();
    let done = tokio::task::spawn_blocking(move || {
        if !on(&data) {
            return None;
        }
        let exe = std::env::current_exe().ok()?;
        let gate = crate::seats::gate_settings(exe.to_str()?, data.to_str()?);
        add_hook(&mut mine, &gate, &alone).then_some(mine)
    });
    if let Ok(Some(with)) = done.await {
        *argv = with;
    }
}

// ---- what the hook does ----

/// The last words of the assistant in the transcript at `path`: of its last row that has any.
fn last_words(path: &Path) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    // the last row is what was just said; a longer one is not looked at
    const TAIL: u64 = 256 * 1024;
    let mut f = std::fs::File::open(path).ok()?;
    let len = f.seek(SeekFrom::End(0)).ok()?;
    f.seek(SeekFrom::Start(len.saturating_sub(TAIL))).ok()?;
    let mut b = Vec::new();
    f.take(TAIL).read_to_end(&mut b).ok()?;
    let rows = b.split(|c| *c == b'\n').rev();
    let rows = rows.filter_map(|r| serde_json::from_slice::<Value>(r).ok());
    for row in rows {
        if row["type"] == "user" && crate::now_gate::is_turn_start(&row) {
            return None;
        }
        if row["type"] != "assistant" || row["isSidechain"] == true {
            continue;
        }
        let parts = row["message"]["content"].as_array()?;
        let texts = parts.iter().filter(|p| p["type"] == "text");
        let said: Vec<&str> = texts.filter_map(|p| p["text"].as_str()).collect();
        if !said.is_empty() {
            return Some(said.join("\n"));
        }
    }
    None
}

/// Whether this turn's end is one to ask aibd about, and since when the turn runs: its last
/// words say it waits, and no hook held it back already.
pub fn asks(hook: &Value) -> Option<String> {
    if hook["stop_hook_active"] == true || hook["hook_event_name"] != "Stop" {
        return None;
    }
    let path = Path::new(hook["transcript_path"].as_str()?);
    // a pipe or a device there would be waited for
    if !std::fs::metadata(path).ok()?.is_file() {
        return None;
    }
    // a newer Claude Code says the words itself; an older one's are read where they are kept
    let said = match hook["last_assistant_message"].as_str() {
        Some(t) => t.to_owned(),
        None => last_words(path)?,
    };
    if !super::wait_words::waits(&said) {
        return None;
    }
    crate::now_gate::turn(path).ok()?.since
}

/// What `seat_now_check` says besides (`card`), when asked with [`ASKS`]: whether the switch is
/// on, whether something of the seat's own waits for the person already (`null`: not known), and
/// the page's language. Only the kinds a seat asks by are read.
pub async fn check(st: &AppState, seat: &str) -> Value {
    let (st, seat) = (st.clone(), seat.to_owned());
    let read = tokio::task::spawn_blocking(move || {
        if !on(&crate::registry::data_of(&st)) {
            return json!({"on": false});
        }
        let now = crate::rooms::now_unix();
        // nothing is taken off: what the person put off for later is still the seat's card
        let none = std::collections::BTreeSet::new();
        let list = super::merge(&super::read::own_asks(&st, now), &none, now);
        json!({
            "on": true,
            "has": has_card(&list, &seat),
            "lang": crate::alarm::lang_of(&st),
        })
    });
    read.await.unwrap_or_else(|_| json!({"on": false}))
}

/// The kinds that a seat's own asking makes; that it broke or its account is refused is none.
pub const OWN: [&str; 8] = [
    super::DECIDE,
    super::ASK,
    super::MERGE,
    super::NEXT,
    super::PERSONA,
    super::RAISE,
    super::CONSENT,
    super::NET,
];

/// Whether one of [`OWN`] waits for `seat`; none: not found, and not all of them were read.
fn has_card(list: &super::Listed, seat: &str) -> Option<bool> {
    let needs = list.needs.iter();
    let mut mine = needs.filter(|n| n.seats.iter().any(|s| s == seat));
    if mine.any(|n| OWN.contains(&n.kind)) {
        return Some(true);
    }
    let read = !list.unread.iter().any(|k| OWN.contains(k));
    read.then_some(false)
}

/// The line the seat reads, after aibd's mark (four languages; to an AI, not to the person).
pub const ASK_ZH: &str = "你最後說的話像在等真人決定，但「待決」裡沒有你的卡，他可能沒看到。如果真的要等他回答才能往下做，用 seat_now 寫 state=decide，options 放 2 到 6 個短答案，再交回。如果不是在等，直接交回就好，不用解釋。";
pub const ASK_EN: &str = "Your last words read as if you are waiting for the person to decide, but you have no card in Pending, so they may not see it. If you really cannot go on without their answer, write seat_now with state=decide and 2 to 6 short options, then hand the turn back. If you are not waiting, just hand it back; no need to explain.";
pub const ASK_JA: &str = "最後の言葉は人の判断を待っているように読めますが、「保留中」にカードがないため、気づかれないかもしれません。返事がないと本当に進めないときは、seat_now で state=decide と短い選択肢 2〜6 個を options に書いてから、ターンを返してください。待っていないなら、そのまま返してください。説明は要りません。";
pub const ASK_KO: &str = "마지막 말이 사람의 결정을 기다리는 것처럼 읽히지만 '대기 결정'에 카드가 없어 보지 못할 수 있습니다. 답이 없으면 정말 진행할 수 없을 때는 seat_now에 state=decide와 짧은 options 2~6개를 쓴 뒤 턴을 돌려주세요. 기다리는 것이 아니면 그대로 돌려주면 됩니다. 설명은 필요 없습니다.";

/// The line to hold the turn back with, by aibd's `answer` to `seat_now_check`; none lets it go:
/// aibd did not answer, it is off, or there is a card.
pub fn line(answer: Option<&Value>) -> Option<String> {
    let card = &answer?["card"];
    if card["on"] != true || card["has"] != false {
        return None;
    }
    let lang = card["lang"].as_str().unwrap_or("zh-TW");
    let words = match lang {
        "en" => ASK_EN,
        "ja" => ASK_JA,
        "ko" => ASK_KO,
        _ => ASK_ZH,
    };
    Some(format!("{} {words}", crate::alarm::mark(lang)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GATE: &str = r#"{"hooks":{"Stop":[{"hooks":[{"type":"command","command":"'/opt/a b/aibd' ctl now-gate --data-dir '/d'"}]}],"SessionStart":[]}}"#;
    const MINE: &str = "'/opt/a b/aibd' ctl ask-card --data-dir '/d'";

    fn commands(v: &Value) -> Vec<&str> {
        let stop = v["hooks"]["Stop"].as_array().into_iter().flatten();
        let each = stop.filter_map(|e| e.pointer("/hooks/0/command")?.as_str());
        each.collect()
    }

    // NDA1 the entry is made of the gate as it is today: were it written another way, no hook
    #[test]
    fn the_hook_runs_the_gates_own_program() {
        let gate = crate::seats::gate_settings("/opt/aibd", "/d");
        let e = stop_entry(&gate).expect("reason: gate_written_another_way");
        let cmd = e
            .pointer("/hooks/0/command")
            .and_then(Value::as_str)
            .unwrap_or("");
        assert!(
            cmd.contains("/opt/aibd") && cmd.contains(" ctl ask-card --data-dir "),
            "reason: other_program {cmd}"
        );
    }

    // NDA2 one `--settings` whatever the seat had: a sandbox stays with the hook in it, a gate's
    // file keeps its gate first, and none gets a file of its own
    #[test]
    fn the_hook_goes_into_the_one_settings_there_is() {
        let d = tempfile::tempdir().unwrap();
        let alone = d.path().join("gate-x.ask.json");
        let count = |a: &[String]| a.iter().filter(|x| *x == "--settings").count();

        let mut work = vec![
            "--settings".to_owned(),
            r#"{"sandbox":{"enabled":true}}"#.to_owned(),
        ];
        assert!(add_hook(&mut work, GATE, &alone));
        let v: Value = serde_json::from_str(&work[1]).unwrap();
        assert_eq!(v["sandbox"]["enabled"], true, "reason: sandbox_lost");
        assert_eq!(commands(&v), [MINE], "reason: not_in_the_sandboxs_settings");
        assert_eq!(count(&work), 1, "reason: second_settings");

        let file = d.path().join("gate-x.json");
        std::fs::write(&file, GATE).unwrap();
        let mut gated = vec!["--settings".to_owned(), file.to_string_lossy().into_owned()];
        assert!(add_hook(&mut gated, GATE, &alone));
        let v: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(commands(&v).len(), 2, "reason: gate_lost");
        assert_eq!(commands(&v)[1], MINE);
        assert_eq!(count(&gated), 1, "reason: second_settings");
        // the same file at the seat's next start: once is enough
        assert!(add_hook(&mut gated, GATE, &alone));
        let v: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(commands(&v).len(), 2, "reason: hook_added_again");
        assert!(!alone.exists());

        let mut plain = vec!["--mcp-config".to_owned(), "x".to_owned()];
        assert!(add_hook(&mut plain, GATE, &alone));
        let v: Value = serde_json::from_slice(&std::fs::read(&alone).unwrap()).unwrap();
        assert_eq!(commands(&v), [MINE]);
        assert_eq!(plain[3], alone.to_string_lossy());

        // a settings file that is not there: the seat starts as it would have
        let mut lost = vec!["--settings".to_owned(), "/no/such.json".to_owned()];
        let before = lost.clone();
        assert!(!add_hook(&mut lost, GATE, &alone));
        assert_eq!(lost, before, "reason: start_changed");
    }

    // NDA3 off unless it is written on; a seat with no `seat_now` never gets it
    #[test]
    fn it_is_off_until_turned_on() {
        let d = tempfile::tempdir().unwrap();
        assert!(!on(d.path()), "reason: on_by_default");
        std::fs::write(d.path().join(crate::page_prefs::FILE), "not json").unwrap();
        assert!(!on(d.path()), "reason: on_when_unread");
        for (mode, may) in [("safe", true), ("work", true), ("host", false)] {
            assert_eq!(seat_may(mode), may, "reason: seat_may_{mode}");
        }
        assert!(!seat_may(crate::site_seat::MODE), "reason: site_seat");
    }

    fn transcript(rows: &[Value]) -> tempfile::NamedTempFile {
        use std::io::Write;
        let mut f = tempfile::NamedTempFile::new().unwrap();
        for r in rows {
            writeln!(f, "{r}").unwrap();
        }
        f
    }

    fn said(t: &str) -> Value {
        json!({"type": "assistant", "message": {"content": [{"type": "text", "text": t}]}})
    }

    const SINCE: &str = "2026-12-22T06:00:00.000Z";

    fn person() -> Value {
        json!({"type": "user", "timestamp": SINCE, "message": {"content": "做這件事"}})
    }

    // NDA4 asked about once, only for a turn that ends in words that wait; read from the
    // transcript when the hook does not say them, and never from an earlier turn
    #[test]
    fn a_turn_is_asked_about_once_and_only_when_it_waits() {
        let f = transcript(&[person(), said("兩個都可以,等你決定。")]);
        let hook = |f: &tempfile::NamedTempFile, more: Value| {
            let mut h = json!({"hook_event_name": "Stop", "stop_hook_active": false,
                "transcript_path": f.path()});
            for (k, v) in more.as_object().into_iter().flatten() {
                h[k] = v.clone();
            }
            h
        };
        assert_eq!(
            asks(&hook(&f, json!({}))).as_deref(),
            Some(SINCE),
            "reason: transcript_not_read"
        );
        assert_eq!(
            asks(&hook(&f, json!({"stop_hook_active": true}))),
            None,
            "reason: asked_twice"
        );
        assert_eq!(
            asks(&hook(&f, json!({"last_assistant_message": "做完了。"}))),
            None,
            "reason: hooks_words_not_used"
        );
        let old = transcript(&[person(), said("等你決定。"), person()]);
        assert_eq!(asks(&hook(&old, json!({}))), None, "reason: earlier_turn");
        assert_eq!(
            asks(
                &json!({"hook_event_name": "Stop", "transcript_path": "/no/such",
                "last_assistant_message": "等你決定。"})
            ),
            None,
            "reason: held_without_a_transcript"
        );
    }

    // NDA5 a card there, the switch off or no answer: the turn ends; and it asks in the page's
    // language
    #[test]
    fn it_holds_a_turn_back_only_with_no_card_there() {
        let of = |card: Value| line(Some(&json!({"updated": true, "card": card})));
        let zh = of(json!({"on": true, "has": false, "lang": "zh-TW"}));
        assert!(
            zh.is_some_and(|l| l.contains("state=decide")),
            "reason: not_asked"
        );
        assert_eq!(
            of(json!({"on": true, "has": true})),
            None,
            "reason: card_there"
        );
        assert_eq!(of(json!({"on": true})), None, "reason: not_known_is_none");
        assert_eq!(of(json!({"on": false})), None, "reason: off");
        assert_eq!(line(Some(&json!({"updated": true}))), None);
        assert_eq!(line(None), None, "reason: aibd_down_holds");
        for (lang, words) in [("en", ASK_EN), ("ja", ASK_JA), ("ko", ASK_KO)] {
            let l = of(json!({"on": true, "has": false, "lang": lang})).unwrap_or_default();
            assert!(l.ends_with(words), "reason: other_language_{lang}");
        }
    }

    // NDA7 (R22) the line is the glossary's in four languages, and every kind has its name there
    #[test]
    fn the_words_are_the_glossarys() {
        let doc = include_str!("../../../../docs/i18n/GLOSSARY-aib2.json");
        let g: Value = serde_json::from_str(doc).unwrap();
        let term = |key: &str| {
            let all = g["terms"].as_array().into_iter().flatten();
            all.into_iter().find(|t| t["key"] == key).cloned()
        };
        let line = term("ui.needs.ask_card.line").expect("reason: not_in_glossary");
        let own = [
            ("zh-TW", ASK_ZH),
            ("en", ASK_EN),
            ("ja", ASK_JA),
            ("ko", ASK_KO),
        ];
        for (lang, w) in own {
            assert_eq!(line[lang], w, "reason: differs_{lang}");
        }
        for k in super::super::KINDS {
            let t = term(&format!("ui.needs.kind.{k}"));
            let t = t.unwrap_or_else(|| panic!("reason: kind_without_words {k}"));
            for (lang, _) in own {
                assert!(
                    t[lang].as_str().is_some_and(|w| !w.is_empty()),
                    "reason: kind_without_words {k} {lang}"
                );
            }
        }
    }

    // NDA6 only what the seat itself asked is its card: a broken seat, or another seat's, is not
    #[test]
    fn only_the_seats_own_question_is_its_card() {
        let list = |kind: &'static str, seat: &str| super::super::Listed {
            needs: vec![super::super::Need {
                seats: vec![seat.to_owned()],
                ..super::super::Need::new(kind, "x".into(), Value::Null)
            }],
            unread: Vec::new(),
            not_here: Vec::new(),
            look_again: None,
        };
        let none = Some(false);
        for k in OWN {
            assert_eq!(has_card(&list(k, "a"), "a"), Some(true), "reason: {k}");
        }
        assert_eq!(
            has_card(&list(super::super::DECIDE, "b"), "a"),
            none,
            "reason: another_seats"
        );
        assert_eq!(
            has_card(&list(super::super::BROKEN, "a"), "a"),
            none,
            "reason: broken_is_a_card"
        );
        // a kind of its own not read: not known, so the turn is let go; another kind's is no matter
        let mut l = list(super::super::BROKEN, "a");
        l.unread = vec![super::super::LOGIN];
        assert_eq!(has_card(&l, "a"), none);
        l.unread = vec![super::super::RAISE];
        assert_eq!(has_card(&l, "a"), None, "reason: unread_is_none");
        // and one found is one, whatever else was not read
        l.needs = list(super::super::ASK, "a").needs;
        assert_eq!(has_card(&l, "a"), Some(true));
    }
}
