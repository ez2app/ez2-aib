//! 卡住自動提醒與排程喚醒 (shared bot core plan §13 and §8, batch 7; Andy 12-20): aibd itself,
//! once a minute, does what the stuck-alert plugin's badge only shows.
//!
//! - **Settings**: the built-in stuck-alert plugin's own ([`crate::plugin_settings`]):
//!   `minutes` (5–240, 20, the badge's threshold), [`AUTO`] (off by default), [`TEXT`] (the
//!   owner's own words, written on the built-in page) and [`TIMES`] (at most this many reminders
//!   for one stuck spell, 1 by default; the next one another `minutes` after the last).
//! - **Who judges**: the page judges the badge only while it is open; this pass judges on
//!   [`crate::timers::SEAT_REMIND`] with the same rules ([`judge`], the plugin's `judge`): a
//!   seat in a turn with no output for `minutes`, or one waiting `minutes` for another seat's
//!   reply. Not sent: a seat that failed to start or hit its account's limit (typing does not
//!   help), one waiting for its receipt, one holding or first in line for a test machine (not
//!   stuck), a seat whose mode takes no input from aibd (a host or site seat, a dgrs seat while
//!   that input is off).
//! - **A regular seat**: the owner's words go in through [`crate::seat_send::reminder_line`]
//!   (aibd's own mark first) and [`crate::sessions::Sessions::write_letter`]: between turns only,
//!   so a seat in a turn is never interrupted; the reminder waits here and goes in once the turn
//!   has ended. It is no person's typing: it resets no seat pair, and the four gates of
//!   [`crate::seat_send`] are not touched (§6.12).
//! - **A bot seat** (it runs no program here, so the seat facts have none of it): a line it was
//!   delivered (`delivered_at`) and has not answered for `minutes` is the stuck spell. The
//!   reminder is a post of aibd's own in that conversation calling the bot
//!   ([`crate::threads::system_post_to_seat`]): it goes out by the bot's own way like any line,
//!   counted in the shared per-minute limit, and the bot's answer comes back under the post it
//!   did not answer. A reminder line itself never starts a spell.
//! - **Scheduled wake** (§8, decision 4: in the bot settings, the AIB scheduling plugin has no
//!   backend yet): `wake_times` of the 「BOT 串接」 plugin's shared settings (`HH:MM`, this
//!   computer's local clock), while that plugin is on. At each time every bot seat gets one wake
//!   line in its newest conversation, naming how many lines it has not answered; the second-brain
//!   freshness line is added by the way it goes out, as for every letter. A pass at most
//!   [`WAKE_LATE`] minutes late is in time; of the times missed (aibd down, the computer asleep)
//!   the newest is made up once and says so ([`crate::seat_wake`]; Andy 12-22 23:57).
//! - The reminders sent are counted here, in memory (a restart may send one again); each
//!   reminder and wake is journaled (`seat.remind.sent`, `seat.wake.sent`) with the seat and the
//!   reason code, never the text.
//! - The pass runs only while a reminder is on with words to say, or a wake time is set with
//!   the bot plugin on; it is (re)started at aibd's start and by a settings change.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{json, Value};

use crate::api::AppState;
use crate::seat_wake::{self as wake, Busy, Kept};
use crate::seat_watch::Fact;

/// The setting that turns the reminder on.
pub const AUTO: &str = "auto_remind";
/// The owner's words.
pub const TEXT: &str = "remind_text";
/// Reminders for one stuck spell at most.
pub const TIMES: &str = "remind_times";
/// The most [`TIMES`] may be.
pub const TIMES_MAX: i64 = 5;
/// Minutes after a wake time a pass is still in time.
pub const WAKE_LATE: i64 = 10;
/// The journal's event for a reminder sent.
pub const SENT_EVENT: &str = "seat.remind.sent";
/// The journal's event for a wake line posted.
pub const WAKE_EVENT: &str = "seat.wake.sent";

/// The reminder's settings as read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conf {
    pub minutes: i64,
    pub on: bool,
    pub text: String,
    pub times: u32,
}

impl Conf {
    /// From the stuck-alert plugin's `values` (each field its default when missing or odd).
    pub fn of(values: &Value) -> Conf {
        let minutes = values["minutes"]
            .as_i64()
            .filter(|m| (5..=240).contains(m))
            .unwrap_or(20);
        let times = values[TIMES]
            .as_i64()
            .filter(|t| (1..=TIMES_MAX).contains(t))
            .unwrap_or(1);
        Conf {
            minutes,
            on: values[AUTO].as_bool() == Some(true),
            text: values[TEXT].as_str().unwrap_or("").trim().to_owned(),
            times: u32::try_from(times).unwrap_or(1),
        }
    }

    /// On, with words to say.
    pub fn sends(&self) -> bool {
        self.on && !self.text.is_empty()
    }

    fn secs(&self) -> i64 {
        self.minutes * 60
    }
}

fn unix(rfc: Option<&str>) -> i64 {
    rfc.and_then(crate::revive::unix_of).unwrap_or(0)
}

/// Why a regular seat is stuck now and a reminder may help: the spell's key (the same while it
/// lasts) and when it began; none when it is not stuck, or stuck where words do not help. The
/// stuck-alert plugin's `judge`, the same rules: `waits_host` says the seat holds or is first in
/// line for a test machine (asked only for a seat quiet in its turn).
pub fn judge(
    f: &Fact,
    now: i64,
    minutes: i64,
    waits_host: &mut dyn FnMut(&str) -> bool,
) -> Option<(String, i64)> {
    if f.start_failed || f.limit_at.is_some() {
        return None;
    }
    let th = minutes * 60;
    if f.in_turn {
        let base = unix(f.last_output_at.as_deref()).max(unix(f.last_input_at.as_deref()));
        if base == 0 || now - base < th || f.receipt_in_flight || waits_host(&f.seat_id) {
            return None;
        }
        // the turn's start names the spell: output later in the same turn starts no new one
        let began = f.last_input_at.clone().unwrap_or_default();
        return Some((format!("quiet:{began}"), base));
    }
    if f.now_state == Some("reply") {
        let at = unix(f.now_at.as_deref());
        if at > 0 && now - at >= th {
            return Some((format!("reply:{}", f.now_at.as_deref().unwrap_or("")), at));
        }
    }
    None
}

/// A line a bot seat was delivered and has not answered: its id, conversation, the post it
/// answers, when it was delivered, and whether it is a reminder of aibd's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Open {
    pub id: String,
    pub thread: String,
    pub post_id: Option<String>,
    pub delivered_at: i64,
    pub reminder: bool,
}

/// The bot seat's stuck spell: the oldest line it has not answered for `minutes` (a reminder of
/// aibd's own starts none).
pub fn bot_stuck(open: &[Open], now: i64, minutes: i64) -> Option<&Open> {
    open.iter()
        .filter(|o| !o.reminder && o.delivered_at > 0)
        .min_by_key(|o| o.delivered_at)
        .filter(|o| now - o.delivered_at >= minutes * 60)
}

/// One seat's spell as far as it went.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Spell {
    pub key: String,
    pub sent: u32,
    pub last_at: i64,
    /// A regular seat's reminder waiting for its turn to end.
    pub waiting: bool,
}

/// Whether a reminder is due for the spell `key` now, `spell` being what was done so far.
pub fn due(spell: Option<&Spell>, key: &str, now: i64, c: &Conf) -> bool {
    match spell {
        Some(s) if s.key == key => !s.waiting && s.sent < c.times && now - s.last_at >= c.secs(),
        _ => true,
    }
}

/// `HH:MM` → minutes of the day.
fn minute_of(hm: &str) -> Option<i64> {
    let (h, m) = hm.trim().split_once(':')?;
    let (h, m) = (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?);
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some(h * 60 + m)
}

/// The wake times of `s` (`HH:MM, HH:MM`, as [`crate::bot::connect::wake_times_ok`] takes them).
pub fn wake_minutes(s: &str) -> Vec<i64> {
    if !crate::bot::connect::wake_times_ok(s) {
        return Vec::new();
    }
    s.split(',').filter_map(minute_of).collect()
}

/// The bot reminder's words before the owner's own (`{minutes}`; glossary `ui.remind.bot`).
pub const BOT_ZH: &str =
    "[aibd 卡住提醒] 這則訊息已 {minutes} 分鐘以上沒有回覆。以下是本人事先寫好的提醒:";
pub const BOT_EN: &str = "[aibd stuck reminder] This message has had no reply for {minutes} minutes or more. The owner's reminder, written beforehand:";
pub const BOT_JA: &str = "[aibd 停滞リマインダー] このメッセージには {minutes} 分以上返信がありません。本人があらかじめ書いたリマインダー:";
pub const BOT_KO: &str =
    "[aibd 멈춤 알림] 이 메시지에 {minutes}분 이상 답이 없습니다. 본인이 미리 써 둔 알림:";

/// The wake line (`{time}`, `{n}`: lines not answered; glossary `ui.remind.wake`).
pub const WAKE_ZH: &str = "[aibd 排程喚醒 {time}] 依本人設定的時間送出，不是真人當場打的字。還沒回的訊息:{n} 則;有新進度請在這裡回報。";
pub const WAKE_EN: &str = "[aibd scheduled wake {time}] Sent at a time the owner set, not typed by a person just now. Messages not answered yet: {n}. Report any progress here.";
pub const WAKE_JA: &str = "[aibd 定時起動 {time}] 本人が設定した時刻に送信、人がいま打った文ではありません。未返信のメッセージ:{n} 件。進捗があればここで報告してください。";
pub const WAKE_KO: &str = "[aibd 예약 깨우기 {time}] 본인이 정한 시간에 보낸 것이며, 사람이 지금 친 글이 아닙니다. 아직 답하지 않은 메시지: {n}건. 진행이 있으면 여기에 알려 주세요.";

/// The line before a wake that is made up (`{time}`: when it was meant for; glossary
/// `ui.remind.wake_late`).
pub const LATE_ZH: &str = "(這是補送的:原定 {time}，當時電腦或 AIB 沒開；錯過的只補這一次)";
pub const LATE_EN: &str = "(Made up late: it was set for {time}, when this computer or AIB was not running. What was missed is made up only this once)";
pub const LATE_JA: &str = "(遅れての送信です:予定は {time}、そのときパソコンか AIB が動いていませんでした。逃した分はこの 1 回だけ送ります)";
pub const LATE_KO: &str = "(늦게 보내는 것입니다: 예정 시간은 {time}이었고 그때 컴퓨터나 AIB가 꺼져 있었습니다. 놓친 것은 이번 한 번만 보냅니다)";

fn late_text(lang: &str, at: &str) -> String {
    pick(lang, [LATE_ZH, LATE_EN, LATE_JA, LATE_KO]).replace("{time}", at)
}

fn pick(lang: &str, w: [&'static str; 4]) -> &'static str {
    match lang {
        "en" => w[1],
        "ja" => w[2],
        "ko" => w[3],
        _ => w[0],
    }
}

/// The wake line a bot seat is posted, in the page's language (`lang`, else zh-TW).
pub fn wake_text(lang: &str, hm: &str, unanswered: usize) -> String {
    pick(lang, [WAKE_ZH, WAKE_EN, WAKE_JA, WAKE_KO])
        .replace("{time}", hm)
        .replace("{n}", &unanswered.to_string())
}

/// The reminder line a bot seat is posted: aibd's words, then the owner's own.
pub fn bot_text(lang: &str, owner_words: &str, minutes: i64) -> String {
    let head =
        pick(lang, [BOT_ZH, BOT_EN, BOT_JA, BOT_KO]).replace("{minutes}", &minutes.to_string());
    format!("{head}\n\n{owner_words}")
}

static RUNNING: AtomicBool = AtomicBool::new(false);

fn conf_now(st: &AppState) -> Conf {
    let data = crate::registry::data_of(st);
    let id = crate::plugin_settings::STUCK_ALERT;
    crate::plugin_settings::table_of(id)
        .and_then(|t| crate::plugin_settings::get(&data, id, t).ok())
        .map(|v| Conf::of(&v["values"]))
        .unwrap_or(Conf {
            minutes: 20,
            on: false,
            text: String::new(),
            times: 1,
        })
}

/// The wake times now: the 「BOT 串接」 plugin is on and its shared settings name some.
fn wake_now(st: &AppState) -> Vec<i64> {
    let on = crate::plugins_page::home_now()
        .is_some_and(|h| crate::plugins_page::builtin_on(&h, crate::duet_mailbox::PLUGIN));
    if !on {
        return Vec::new();
    }
    let data = crate::registry::data_of(st);
    let id = crate::plugin_settings::BOT_CONNECT;
    crate::plugin_settings::table_of(id)
        .and_then(|t| crate::plugin_settings::get(&data, id, t).ok())
        .map(|v| wake_minutes(v["values"]["wake_times"].as_str().unwrap_or("")))
        .unwrap_or_default()
}

fn active(st: &AppState) -> bool {
    conf_now(st).sends() || !wake_now(st).is_empty()
}

/// Start the pass when it has something to do and is not running (aibd's start, a settings
/// change).
pub fn ensure_started(st: AppState) {
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = Some(st.clone());
    // a time set just before it comes is owed from now, not from the next look
    see_times(&wake_now(&st));
    // a bot's reminder and wake are posts, written on the server's runtime
    let Ok(rt) = tokio::runtime::Handle::try_current() else {
        return;
    };
    if !active(&st) || RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("aibd-seat-remind".into())
        .spawn(move || {
            let mut mem = Memory::default();
            loop {
                run(&st, &rt, &mut mem);
                RUNNING.store(false, Ordering::SeqCst);
                // a change that came while the pass was ending found it running: look once more
                if !active(&st) || RUNNING.swap(true, Ordering::SeqCst) {
                    break;
                }
            }
        });
    if spawned.is_err() {
        RUNNING.store(false, Ordering::SeqCst);
        tracing::error!("seat remind: could not start the thread");
    }
}

/// What the pass keeps between minutes.
#[derive(Default)]
struct Memory {
    spells: BTreeMap<String, Spell>,
    /// A regular seat's reminder line waiting for its turn to end.
    waiting: BTreeMap<String, Vec<u8>>,
    up: wake::Up,
}

fn run(st: &AppState, rt: &tokio::runtime::Handle, mem: &mut Memory) {
    let op = crate::timers::SEAT_REMIND.begin(None);
    while op.tick() {
        let c = conf_now(st);
        let wake = wake_now(st);
        if !c.sends() && wake.is_empty() && mem.waiting.is_empty() {
            return;
        }
        let now = crate::alarm::now_secs();
        deliver_waiting(st, mem, now);
        if c.sends() {
            remind_seats(st, mem, &c, now);
            remind_bots(st, rt, mem, &c, now);
        }
        let settling = mem.up.settling(now);
        if !wake.is_empty() {
            wake_bots(st, rt, &wake, now, settling);
        }
    }
}

fn journal(st: &AppState, kind: &'static str, extra: Value) {
    crate::messages::journal_now(&st.store, &st.messages, kind, extra, &[]);
}

/// The seats whose mode takes what aibd writes (an alarm's rule).
fn takes(meta: Option<&aib_store::SeatMeta>) -> bool {
    meta.is_some_and(|m| {
        crate::mail_nudge::nudge_takes(m.mode.as_deref(), crate::seat_input::dgrs_input_on())
    })
}

/// A test machine's holder or first in line, asked once a pass and only when needed (the
/// answer is the hosts page's own, kept a minute).
struct Hosts {
    got: Option<Value>,
}

impl Hosts {
    fn waits(&mut self, seat: &str) -> bool {
        let v = self.got.get_or_insert_with(crate::hosts::answer_blocking);
        let bare = |s: &str| s.trim_start_matches("seat_").to_owned();
        let me = bare(seat);
        let hit = |s: Option<&str>| {
            s.map(bare).is_some_and(|h| {
                !h.is_empty() && !me.is_empty() && (h.starts_with(&me) || me.starts_with(&h))
            })
        };
        v["hosts"].as_array().is_some_and(|hs| {
            hs.iter()
                .any(|h| hit(h["seat"].as_str()) || hit(h["queue_first"].as_str()))
        })
    }
}

fn deliver_waiting(st: &AppState, mem: &mut Memory, now: i64) {
    let seats: Vec<String> = mem.waiting.keys().cloned().collect();
    for seat in seats {
        let Some(line) = mem.waiting.get(&seat) else {
            continue;
        };
        use crate::sessions::InputError as E;
        match st.sessions.write_letter(&seat, line) {
            Ok(_) => {
                mem.waiting.remove(&seat);
                if let Some(s) = mem.spells.get_mut(&seat) {
                    s.waiting = false;
                    s.sent += 1;
                    s.last_at = now;
                    journal(
                        st,
                        SENT_EVENT,
                        json!({"seat": seat, "spell": s.key, "times": s.sent, "waited": true}),
                    );
                }
            }
            // still in its turn, or the seat cannot take it yet: the next minute tries again
            Err(
                E::InTurn | E::Busy | E::Starting | E::Held | E::Swapping | E::Shut | E::Queued,
            ) => {}
            // gone: its spell ended with it
            Err(_) => {
                mem.waiting.remove(&seat);
                mem.spells.remove(&seat);
            }
        }
    }
}

fn remind_seats(st: &AppState, mem: &mut Memory, c: &Conf, now: i64) {
    let facts = crate::seat_watch::facts_of(st);
    let metas = st.store.seat_metas().unwrap_or_default();
    let mut hosts = Hosts { got: None };
    let mut stuck_now = std::collections::BTreeSet::new();
    for (seat, f) in &facts {
        let meta = metas.iter().find(|m| &m.seat_id == seat);
        if meta.is_some_and(|m| crate::bot::is_bot(&m.provider)) || !takes(meta) {
            continue;
        }
        let Some((key, _since)) = judge(f, now, c.minutes, &mut |s| hosts.waits(s)) else {
            continue;
        };
        stuck_now.insert(seat.clone());
        if !due(mem.spells.get(seat), &key, now, c) {
            continue;
        }
        let Ok(line) = crate::seat_send::reminder_line(&c.text) else {
            continue;
        };
        let sent = mem
            .spells
            .get(seat)
            .filter(|s| s.key == key)
            .map_or(0, |s| s.sent);
        let mut spell = Spell {
            key: key.clone(),
            sent,
            last_at: now,
            waiting: false,
        };
        match st.sessions.write_letter(seat, &line) {
            Ok(_) => {
                spell.sent += 1;
                journal(
                    st,
                    SENT_EVENT,
                    json!({"seat": seat, "spell": key, "times": spell.sent, "waited": false}),
                );
            }
            Err(_) => {
                // in its turn (or not ready): it waits here and goes in once the turn ends
                spell.waiting = true;
                mem.waiting.insert(seat.clone(), line);
            }
        }
        mem.spells.insert(seat.clone(), spell);
    }
    // a seat no longer stuck (and no reminder waiting for it): its spell is over
    mem.spells
        .retain(|s, sp| sp.waiting || stuck_now.contains(s) || s.starts_with("bot:"));
}

/// A bot seat's open lines ([`open_among`]).
fn open_of(st: &AppState, seat: &str) -> Vec<Open> {
    let rows = st
        .messages
        .open_to(&format!("seat:{seat}"), aib_store::PAGE_MAX)
        .unwrap_or_default();
    let held = crate::bot::held::ids_of(&crate::registry::data_of(st), seat);
    open_among(rows, &held)
}

/// The lines delivered or read and not answered. One of `held` is answered: its answer is here and
/// waits for its conversation ([`crate::bot::held`]).
fn open_among(
    rows: Vec<aib_store::MessageRow>,
    held: &std::collections::BTreeSet<String>,
) -> Vec<Open> {
    rows.into_iter()
        .filter(|r| {
            matches!(
                r.item.get("status").and_then(Value::as_str),
                Some("delivered" | "read")
            ) && !held.contains(&r.message_id)
        })
        .map(|r| Open {
            delivered_at: r
                .item
                .get("delivered_at")
                .and_then(Value::as_i64)
                .unwrap_or(0),
            post_id: r
                .item
                .get("post_id")
                .and_then(Value::as_str)
                .map(str::to_owned),
            reminder: r.item.get("auto").and_then(Value::as_str).is_some(),
            id: r.message_id,
            thread: r.thread_id,
        })
        .collect()
}

fn bot_seats(st: &AppState) -> Vec<String> {
    st.store
        .seat_metas()
        .unwrap_or_default()
        .into_iter()
        .filter(|m| crate::bot::is_bot(&m.provider))
        .map(|m| m.seat_id)
        .collect()
}

fn post_blocking(
    st: &AppState,
    rt: &tokio::runtime::Handle,
    thread: &str,
    reply_to: Option<&str>,
    text: &str,
    auto: &str,
    seat: &str,
) -> bool {
    rt.block_on(crate::threads::system_post_to_seat(
        st, thread, reply_to, text, auto, seat,
    ))
}

fn remind_bots(st: &AppState, rt: &tokio::runtime::Handle, mem: &mut Memory, c: &Conf, now: i64) {
    let mut stuck_now = std::collections::BTreeSet::new();
    for seat in bot_seats(st) {
        let open = open_of(st, &seat);
        let Some(o) = bot_stuck(&open, now, c.minutes) else {
            continue;
        };
        let k = format!("bot:{seat}");
        stuck_now.insert(k.clone());
        let key = format!("letter:{}", o.id);
        if !due(mem.spells.get(&k), &key, now, c) {
            continue;
        }
        let sent = mem
            .spells
            .get(&k)
            .filter(|s| s.key == key)
            .map_or(0, |s| s.sent);
        let text = bot_text(&crate::alarm::lang_of(st), &c.text, c.minutes);
        if post_blocking(
            st,
            rt,
            &o.thread,
            o.post_id.as_deref(),
            &text,
            AUTO_STUCK,
            &seat,
        ) {
            journal(
                st,
                SENT_EVENT,
                json!({"seat": seat, "spell": key, "times": sent + 1, "bot": true}),
            );
            mem.spells.insert(
                k,
                Spell {
                    key,
                    sent: sent + 1,
                    last_at: now,
                    waiting: false,
                },
            );
        }
    }
    mem.spells
        .retain(|s, _| !s.starts_with("bot:") || stuck_now.contains(s));
}

/// The `auto` mark of a reminder post (and of its line to the bot).
pub const AUTO_STUCK: &str = "stuck_remind";
/// The `auto` mark of a wake post.
pub const AUTO_WAKE: &str = "scheduled_wake";

/// The wakes had, read from their file the first time.
static KEPT: std::sync::OnceLock<std::sync::Mutex<Kept>> = std::sync::OnceLock::new();

fn kept() -> std::sync::MutexGuard<'static, Kept> {
    KEPT.get_or_init(|| {
        let read = crate::workspace::data_file(wake::FILE).map(|p| wake::load(&p));
        std::sync::Mutex::new(read.unwrap_or_default())
    })
    .lock()
    .unwrap_or_else(|e| e.into_inner())
}

/// Whether the wakes had are on disk.
fn keep(k: &Kept) -> bool {
    let Some(p) = crate::workspace::data_file(wake::FILE) else {
        return false;
    };
    match wake::save(&p, k) {
        Ok(()) => true,
        Err(e) => {
            tracing::warn!(error = %e, "seat wakes: not written, so nobody is woken");
            false
        }
    }
}

/// The settings' times are owed from now on when they were not there before.
fn see_times(times: &[i64]) {
    let now = crate::alarm::now_secs();
    let Some(l) = crate::seat_tick_when::local_at(now) else {
        return;
    };
    let mut k = kept();
    let was = k.clone();
    k.times(times, wake::stamp(l));
    if *k != was {
        keep(&k);
    }
}

/// The state of this aibd, for [`switched`]: the plugin area has none.
static STATE: std::sync::Mutex<Option<AppState>> = std::sync::Mutex::new(None);

/// 「BOT 串接」 was switched: off, its times are forgotten, so that on again they are owed from then
/// (nothing is made up for the time it was off) and the pass runs.
pub fn switched(on: bool) {
    see_times(&[]);
    let st = STATE.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let (true, Some(st)) = (on, st) {
        ensure_started(st);
    }
}

/// What of an earlier wake is still open for `seat`, and whether it is paused.
fn busy_of(st: &AppState, seat: &str) -> Busy {
    let data = crate::registry::data_of(st);
    let mut b = Busy {
        paused: crate::bot::loop_guard::Paused::load(&data).is_paused(seat),
        // an answer its conversation does not take: another one would only wait behind it
        queued: !crate::bot::held::ids_of(&data, seat).is_empty(),
        ..Busy::default()
    };
    let rows = st
        .messages
        .open_to(&format!("seat:{seat}"), aib_store::PAGE_MAX)
        .unwrap_or_default();
    for r in rows {
        let is = |k: &str| r.item.get(k).and_then(Value::as_str);
        if is("auto") == Some(AUTO_WAKE) {
            b.queued |= is("status") == Some("queued");
            b.open |= is("status") != Some("queued");
        }
    }
    b
}

fn wake_bots(st: &AppState, rt: &tokio::runtime::Handle, times: &[i64], now: i64, settling: bool) {
    let Some(l) = crate::seat_tick_when::local_at(now) else {
        return;
    };
    let now = wake::stamp(l);
    let seats = bot_seats(st);
    {
        let mut k = kept();
        k.times(times, now);
        // none read (the store busy) is not none there: what they had is kept
        if !seats.is_empty() {
            k.only(&seats);
        }
    }
    for seat in seats {
        let busy = Busy {
            settling,
            ..busy_of(st, &seat)
        };
        let thread = st
            .messages
            .threads_list(None, Some(&format!("seat:{seat}")), 1)
            .ok()
            .and_then(|v| v.into_iter().next());
        // on disk before the post: an aibd that dies here does not wake it a second time
        let mut k = kept();
        let was = k.clone();
        let Some(d) = k.due(&seat, now, WAKE_LATE, busy) else {
            if *k != was {
                keep(&k);
            }
            continue;
        };
        let before = k.woken(&seat, d, now);
        if !keep(&k) {
            *k = was;
            continue;
        }
        drop(k);
        let Some(thread) = thread else {
            continue; // never talked to: no conversation to wake it in
        };
        let unanswered = open_of(st, &seat).iter().filter(|o| !o.reminder).count();
        let at = wake::said(d.at, now);
        let lang = crate::alarm::lang_of(st);
        let mut text = wake_text(&lang, &at, unanswered);
        if d.late {
            text = format!("{}\n{text}", late_text(&lang, &at));
        }
        if post_blocking(st, rt, &thread.thread_id, None, &text, AUTO_WAKE, &seat) {
            journal(
                st,
                WAKE_EVENT,
                json!({"seat": seat, "at": at, "late": d.late}),
            );
        } else {
            // not posted, not woken: tried again at the next look
            let mut k = kept();
            k.seats.insert(seat, before);
            keep(&k);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;

    const T0: i64 = 1_766_188_800; // 2025-12-20T00:00:00Z

    fn rfc(at: i64) -> String {
        crate::sessions::rfc3339_of_unix(at)
    }

    fn fact() -> Fact {
        Fact {
            seat_id: "seat_abc12".into(),
            session: Some("running"),
            start_failed: false,
            in_turn: true,
            last_input_at: Some(rfc(T0)),
            last_output_at: Some(rfc(T0 + 60)),
            now_state: Some("busy"),
            now_at: Some(rfc(T0)),
            limit_at: None,
            receipt_in_flight: false,
        }
    }

    fn conf() -> Conf {
        Conf::of(&json!({"minutes": 20, AUTO: true, TEXT: "  請回報進度  ", TIMES: 2}))
    }

    /// The settings read with their defaults; on needs words to say.
    #[test]
    fn the_settings_read_with_their_defaults() {
        let d = Conf::of(&json!({}));
        assert_eq!((d.minutes, d.on, d.times), (20, false, 1));
        assert!(!d.sends(), "reason: off_sends");
        let c = conf();
        assert_eq!(c.text, "請回報進度", "reason: not_trimmed");
        assert!(c.sends());
        let odd = Conf::of(&json!({"minutes": 3, AUTO: true, TEXT: " ", TIMES: 9}));
        assert_eq!((odd.minutes, odd.times), (20, 1), "reason: odd_taken");
        assert!(!odd.sends(), "reason: empty_words_send");
    }

    /// A seat quiet in its turn for the threshold is stuck, one spell for the turn; not before,
    /// and not when it waits for its receipt or a test machine.
    #[test]
    fn a_quiet_turn_is_one_spell_and_waiting_is_not_stuck() {
        let f = fact();
        let mut no = |_: &str| false;
        assert!(
            judge(&f, T0 + 60 + 19 * 60, 20, &mut no).is_none(),
            "reason: early"
        );
        let (k, since) = judge(&f, T0 + 60 + 20 * 60, 20, &mut no).unwrap();
        assert_eq!(since, T0 + 60);
        let mut later = f.clone();
        later.last_output_at = Some(rfc(T0 + 300));
        let (k2, _) = judge(&later, T0 + 300 + 21 * 60, 20, &mut no).unwrap();
        assert_eq!(k, k2, "reason: same_turn_new_spell");
        let mut r = f.clone();
        r.receipt_in_flight = true;
        assert!(
            judge(&r, T0 + 3600, 20, &mut no).is_none(),
            "reason: receipt_stuck"
        );
        let mut host = |s: &str| s == "seat_abc12";
        assert!(
            judge(&f, T0 + 3600, 20, &mut host).is_none(),
            "reason: host_stuck"
        );
    }

    /// Failed to start or at its limit: words do not help, nothing is sent. Waiting for another
    /// seat's reply past the threshold is a spell of its own.
    #[test]
    fn no_reminder_where_typing_does_not_help_and_a_long_reply_wait_is_one() {
        let mut no = |_: &str| false;
        let mut f = fact();
        f.start_failed = true;
        assert!(
            judge(&f, T0 + 9999, 20, &mut no).is_none(),
            "reason: start_failed"
        );
        let mut f = fact();
        f.limit_at = Some(rfc(T0));
        assert!(judge(&f, T0 + 9999, 20, &mut no).is_none(), "reason: limit");
        let mut f = fact();
        f.in_turn = false;
        f.now_state = Some("reply");
        assert!(judge(&f, T0 + 19 * 60, 20, &mut no).is_none());
        let (k, _) = judge(&f, T0 + 20 * 60, 20, &mut no).unwrap();
        assert!(k.starts_with("reply:"), "reason: reply_key {k}");
        f.now_state = Some("busy");
        assert!(
            judge(&f, T0 + 9999, 20, &mut no).is_none(),
            "reason: idle_stuck"
        );
    }

    /// One spell gets at most `times` reminders, `minutes` apart; a waiting one is not sent
    /// again; a new spell starts afresh.
    #[test]
    fn a_spell_gets_its_times_minutes_apart() {
        let c = conf();
        assert!(due(None, "quiet:a", T0, &c));
        let s = Spell {
            key: "quiet:a".into(),
            sent: 1,
            last_at: T0,
            waiting: false,
        };
        assert!(
            !due(Some(&s), "quiet:a", T0 + 19 * 60, &c),
            "reason: too_soon"
        );
        assert!(due(Some(&s), "quiet:a", T0 + 20 * 60, &c));
        let two = Spell {
            sent: 2,
            ..s.clone()
        };
        assert!(
            !due(Some(&two), "quiet:a", T0 + 9999, &c),
            "reason: past_times"
        );
        let w = Spell {
            waiting: true,
            sent: 0,
            ..s.clone()
        };
        assert!(
            !due(Some(&w), "quiet:a", T0 + 9999, &c),
            "reason: waiting_sent_again"
        );
        assert!(
            due(Some(&two), "quiet:b", T0, &c),
            "reason: new_spell_not_due"
        );
    }

    /// A bot's spell is its oldest unanswered line past the threshold; a reminder line starts none.
    #[test]
    fn a_bot_is_stuck_on_its_oldest_unanswered_line() {
        let o = |id: &str, at: i64, reminder: bool| Open {
            id: id.into(),
            thread: "t".into(),
            post_id: Some("p".into()),
            delivered_at: at,
            reminder,
        };
        let open = vec![
            o("q_b", T0 + 60, false),
            o("q_a", T0, false),
            o("q_r", T0 - 600, true),
        ];
        assert!(
            bot_stuck(&open, T0 + 19 * 60, 20).is_none(),
            "reason: early"
        );
        assert_eq!(bot_stuck(&open, T0 + 20 * 60, 20).unwrap().id, "q_a");
        assert!(
            bot_stuck(&[o("q_r", T0 - 6000, true)], T0, 20).is_none(),
            "reason: reminder_started_a_spell"
        );
        assert!(
            bot_stuck(&[o("q_x", 0, false)], T0, 20).is_none(),
            "reason: undated"
        );
        let t = bot_text("zh-TW", "請回報", 20);
        assert!(t.starts_with("[aibd 卡住提醒] 這則訊息已 20 分鐘") && t.ends_with("\n\n請回報"));
        assert!(
            bot_text("en", "x", 30).contains("for 30 minutes"),
            "reason: en"
        );
    }

    /// Wake times: `HH:MM` list; one a little late is in time, one long past is made up once.
    #[test]
    fn a_wake_time_wakes_once_within_its_minutes() {
        assert_eq!(wake_minutes("09:00, 14:30"), vec![540, 870]);
        assert!(wake_minutes("9:00").is_empty(), "reason: bad_taken");
        assert!(wake_minutes("").is_empty());
        let t = wake_minutes("09:00, 14:30");
        let day = 20_000 * 1440;
        let mut k = Kept::default();
        k.times(&t, day);
        k.seats.insert("b".into(), wake::Woken::default());
        let mut look = |m: i64| {
            let d = k.due("b", day + m, WAKE_LATE, Busy::default())?;
            k.woken("b", d, day + m);
            Some((wake::said(d.at, day + m), d.late))
        };
        assert_eq!(look(539), None, "reason: early");
        assert_eq!(look(541), Some(("09:00".into(), false)));
        assert_eq!(look(545), None, "reason: twice");
        assert_eq!(look(550), None, "reason: twice_later");
        // missed: made up once, and it says so (it was not, before 12-23)
        assert_eq!(look(870 + 10), Some(("14:30".into(), true)));
        assert_eq!(look(870 + 11), None, "reason: made_up_twice");
        assert!(late_text("zh-TW", "14:30").contains("原定 14:30"));
        assert!(late_text("xx", "14:30").contains("補送"));
        assert!(wake_text("zh-TW", "09:00", 2).contains(":2 則"));
        assert!(wake_text("xx", "09:00", 0).starts_with("[aibd 排程喚醒 09:00]"));
        assert!(wake_text("ko", "09:00", 1).contains("1건"), "reason: ko");
    }

    /// A reminder to a bot is a post of aibd's own and one queued line to the bot, which the
    /// bot's carrier takes like any line (it waits to be written), answering the post the bot
    /// did not answer; the line is marked, so it starts no spell of its own.
    #[test]
    fn a_bot_reminder_is_a_post_and_a_line_the_carrier_takes() {
        let d = tempfile::tempdir().unwrap();
        let db = aib_store::MessageDb::open(&d.path().join("messages.sqlite")).unwrap();
        let t = aib_store::ThreadRow {
            thread_id: "th_1".into(),
            node: None,
            title: "t".into(),
            opened_by: "page".into(),
            created: rfc(T0),
            created_unix: T0,
            last_unix: T0,
        };
        let m = ["seat:seat_bot1", "page"]
            .iter()
            .map(|k| aib_store::Member {
                member: (*k).to_owned(),
                role: "author".into(),
            })
            .collect();
        db.thread_open(t, m).unwrap();
        let call = crate::threads::SeatCall {
            thread_id: "th_1",
            reply_to: Some("q_asked"),
            text: &bot_text("zh-TW", "請回報", 20),
            auto: AUTO_STUCK,
            seat: "seat_bot1",
            mode: None,
        };
        let (post, line) = call.rows("q_post".into(), "q_line".into(), &rfc(T0), T0);
        assert_eq!(post.item["auto"], AUTO_STUCK);
        assert_eq!(post.item["reply_to"], "q_asked");
        db.post_insert(post, vec![line]).unwrap();
        let open = db.open_to("seat:seat_bot1", 10).unwrap();
        assert_eq!(open.len(), 1, "reason: no_line");
        let r = &open[0];
        assert!(
            crate::seat_send::waits_to_be_written(r),
            "reason: carrier_skips_it"
        );
        assert_eq!(
            r.item["post_id"], "q_asked",
            "reason: answer_goes_elsewhere"
        );
        assert_eq!(r.item["auto"], AUTO_STUCK, "reason: line_not_marked");
        // without a post it did not answer, the bot answers the reminder itself
        let wake = crate::threads::SeatCall {
            reply_to: None,
            auto: AUTO_WAKE,
            ..call
        };
        let (p2, l2) = wake.rows("q_p2".into(), "q_l2".into(), &rfc(T0), T0);
        assert!(p2.item.get("reply_to").is_none());
        assert_eq!(l2.item["post_id"], "q_p2", "reason: wake_answers_nothing");
        // out with the bot it is open; with the bot's answer held for the conversation it is not
        let mut out = open[0].clone();
        out.item["status"] = json!("delivered");
        let none = std::collections::BTreeSet::new();
        assert_eq!(open_among(vec![out.clone()], &none).len(), 1);
        let held = std::iter::once("q_line".to_owned()).collect();
        assert!(
            open_among(vec![out], &held).is_empty(),
            "reason: an_answered_letter_is_reminded"
        );
    }

    /// R22: the fixed words exist in the four languages, as the glossary has them.
    #[test]
    fn the_fixed_words_are_the_glossarys() {
        let g: Value =
            serde_json::from_str(include_str!("../../../docs/i18n/GLOSSARY-aib2.json")).unwrap();
        let terms = g["terms"].as_array().unwrap();
        for (key, words) in [
            ("ui.remind.bot", [BOT_ZH, BOT_EN, BOT_JA, BOT_KO]),
            ("ui.remind.wake", [WAKE_ZH, WAKE_EN, WAKE_JA, WAKE_KO]),
            ("ui.remind.wake_late", [LATE_ZH, LATE_EN, LATE_JA, LATE_KO]),
        ] {
            let t = terms
                .iter()
                .find(|t| t["key"] == key)
                .unwrap_or_else(|| panic!("reason: not_in_glossary {key}"));
            for (lang, w) in crate::alarm::LANGS.iter().zip(words) {
                assert_eq!(t[*lang], w, "reason: differs {key} {lang}");
            }
        }
    }
}
