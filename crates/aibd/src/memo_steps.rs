//! When a seat's memory is written, and how: by what it has used of its conversation, and by what
//! its account has used of its quota.
//!
//! Only the deciding. It reads no clock, no file and no seat, and sends nothing: the caller gives
//! what it has read, gets a [`Plan`], and says with [`sent`] what really went out. A step is passed
//! only once it was sent, so one that had to wait (someone is compiling, a message is queued) is
//! owed, and is made up once.
//!
//! The three ways, dearest first: ask the seat in a turn of its own, let it add a few lines to the
//! answer it is giving anyway, or only keep what aib has in hand. Asking is allowed only where it is
//! certain that it costs no extra money.
//!
//! Not wired: nothing in the program calls this yet.

/// A reading older than this counts as no reading (the same half hour as the quota page).
pub const STALE_SECS: i64 = 30 * 60;
/// This many seats write at one time, over all accounts; one per account.
pub const AT_ONCE: usize = 2;
pub const TALK_STEPS_MAX: usize = 10;
pub const QUOTA_STEPS_MAX: usize = 6;
/// A quota that falls by this much was reset, also where no reset time is known.
const FELL: u8 = 10;

/// What a seat is to write. A handoff is the heavier one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Want {
    pub handoff: bool,
    pub tidy: bool,
}

/// How it is got, cheapest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum How {
    /// aib keeps what it has; the seat is asked for nothing.
    Keep,
    /// A few lines at the end of the next answer.
    Attach,
    /// A turn of its own.
    Ask,
}

/// One step of the conversation's table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TalkStep {
    pub pct: u8,
    pub on: bool,
    pub want: Want,
    /// Show "nearly full" and give the seat no new work.
    pub remind: bool,
    /// Stop new work.
    pub stop: bool,
}

/// One step of the quota's table. `want` empty: nothing new is written here, the step only says how
/// from here on, and lets every answer carry where the work stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuotaStep {
    pub pct: u8,
    pub on: bool,
    pub how: How,
    pub want: Want,
}

/// The settings page, one for all seats.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub on: bool,
    pub talk: Vec<TalkStep>,
    pub quota: Vec<QuotaStep>,
    /// With no reading: once in so many rounds.
    pub blind_every: u32,
    /// A handoff that did not come is asked for again at most so many times.
    pub urge_max: u8,
    /// A seat on a paid key: from this much of its monthly cap every answer carries where it stands.
    pub key_from: u8,
    /// The periodic summary waits from these on.
    pub sum_five: u8,
    pub sum_week: u8,
}

const TIDY: Want = Want {
    handoff: false,
    tidy: true,
};
const HANDOFF: Want = Want {
    handoff: true,
    tidy: false,
};
const BOTH: Want = Want {
    handoff: true,
    tidy: true,
};
const NOTHING: Want = Want {
    handoff: false,
    tidy: false,
};

impl Default for Settings {
    /// "Back to the defaults": the conversation's table is 1.x's. The master switch is off until the
    /// person turns it on.
    fn default() -> Self {
        let talk = |pct, want, remind, stop| TalkStep {
            pct,
            on: true,
            want,
            remind,
            stop,
        };
        let quota = |pct, how, want| QuotaStep {
            pct,
            on: true,
            how,
            want,
        };
        Settings {
            on: false,
            talk: vec![
                talk(30, TIDY, false, false),
                talk(50, TIDY, false, false),
                talk(70, TIDY, false, false),
                talk(80, NOTHING, true, false),
                talk(85, BOTH, false, false),
                talk(90, TIDY, false, false),
                talk(95, HANDOFF, false, true),
            ],
            quota: vec![
                quota(80, How::Ask, TIDY),
                quota(90, How::Ask, HANDOFF),
                quota(95, How::Attach, NOTHING),
            ],
            blind_every: 20,
            urge_max: 3,
            key_from: 80,
            sum_five: 50,
            sum_week: 70,
        }
    }
}

impl Settings {
    /// One wrong thing and none of it is saved.
    pub fn checked(&self) -> Result<(), &'static str> {
        let twice = |p: &mut Vec<u8>| {
            p.sort_unstable();
            p.windows(2).any(|w| w[0] == w[1])
        };
        if self.talk.len() > TALK_STEPS_MAX || self.quota.len() > QUOTA_STEPS_MAX {
            return Err("memo_too_many_steps");
        }
        if self.talk.iter().any(|s| !(10..=95).contains(&s.pct))
            || self.quota.iter().any(|s| !(10..=99).contains(&s.pct))
        {
            return Err("memo_step_out_of_range");
        }
        if twice(&mut self.talk.iter().map(|s| s.pct).collect())
            || twice(&mut self.quota.iter().map(|s| s.pct).collect())
        {
            return Err("memo_step_twice");
        }
        if self
            .talk
            .iter()
            .any(|s| s.on && s.want == NOTHING && !s.remind && !s.stop)
            || self
                .quota
                .iter()
                .any(|s| s.on && s.how == How::Ask && s.want == NOTHING)
        {
            return Err("memo_step_does_nothing");
        }
        let mut hows: Vec<(u8, How)> = self
            .quota
            .iter()
            .filter(|s| s.on)
            .map(|s| (s.pct, s.how))
            .collect();
        hows.sort_unstable();
        if hows.windows(2).any(|w| w[1].1 > w[0].1) {
            return Err("memo_step_dearer"); // the less is left, the less it may take
        }
        if !(5..=200).contains(&self.blind_every) || self.urge_max > 10 {
            return Err("memo_count_out_of_range");
        }
        if [self.key_from, self.sum_five, self.sum_week]
            .iter()
            .any(|p| !(10..=99).contains(p))
        {
            return Err("memo_step_out_of_range");
        }
        Ok(())
    }

    /// Whether going from these settings to `new` can use more quota, so that it takes a fingerprint.
    /// When it is not plainly the same or less, it is more.
    pub fn costs_more(&self, new: &Settings) -> bool {
        if !new.on {
            return false;
        }
        let less = |a: Want, b: Want| (a.handoff || !b.handoff) && (a.tidy || !b.tidy);
        let talk_ok = new
            .talk
            .iter()
            .filter(|n| n.on && n.want != NOTHING)
            .all(|n| {
                self.talk
                    .iter()
                    .any(|o| o.on && o.pct == n.pct && less(o.want, n.want))
            });
        let quota_ok = new
            .quota
            .iter()
            .filter(|n| n.on && n.how != How::Keep)
            .all(|n| {
                self.quota
                    .iter()
                    .any(|o| o.on && o.pct == n.pct && n.how <= o.how && less(o.want, n.want))
            });
        // A step that held the dearer ways back must still hold them back.
        let brakes_ok = self
            .quota
            .iter()
            .filter(|o| o.on && o.how != How::Ask)
            .all(|o| {
                new.quota
                    .iter()
                    .any(|n| n.on && n.pct == o.pct && n.how <= o.how)
            });
        !(self.on
            && talk_ok
            && quota_ok
            && brakes_ok
            && new.blind_every >= self.blind_every
            && new.urge_max <= self.urge_max
            && new.key_from >= self.key_from
            && new.sum_five <= self.sum_five
            && new.sum_week <= self.sum_week)
    }
}

/// What the account says about money beyond the plan. Read and stored by the account side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extra {
    None,
    Available,
    Using,
    Unknown,
}

impl Extra {
    pub fn from_word(word: Option<&str>) -> Extra {
        match word {
            Some("none") => Extra::None,
            Some("available") => Extra::Available,
            Some("using") => Extra::Using,
            _ => Extra::Unknown,
        }
    }
}

/// One quota window: how much is used, and when it starts again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub used: u8,
    pub resets_at: Option<i64>,
}

/// What pays for the seat, as last read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pays {
    Plan {
        /// Five hours, then the week. A window that the plan does not have is `None`.
        windows: [Option<Window>; 2],
        extra: Extra,
        read_at: i64,
        /// The brand's own word on `extra` was tried with a real account. Until then "none" is not
        /// taken for certain.
        tried: bool,
    },
    /// A paid key: every turn is money. How much of the monthly cap is used, where there is a cap.
    Key { month: Option<u8> },
}

/// What the caller knows when a round of the seat has ended.
#[derive(Clone, Debug)]
pub struct Now<'a> {
    pub at: i64,
    /// Rounds so far that someone started. The ones aib asked for to get a memory don't count.
    pub round: u64,
    /// How often this conversation was compacted. A new conversation begins with a new [`State`].
    pub part: u32,
    /// How full the conversation is, counted to where the brand compacts it by itself: counted to a
    /// larger limit, the later steps would never come. `None` when that is not known.
    pub talk: Option<u8>,
    /// Which account, only to see that it changed.
    pub account: &'a str,
    pub pays: Pays,
    /// The brand said that the quota is used up.
    pub used_up: bool,
    /// Someone runs tests or compiles for this seat.
    pub busy: bool,
    /// A message waits for this seat.
    pub queued: bool,
    /// The round that the seat's newest handoff reaches to.
    pub handoff: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Line {
    seen: u8,
    done: Vec<u8>,
    resets_at: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Due {
    round: u64,
    /// The first round whose end without a handoff means that it did not come.
    late: u64,
    urged: u8,
}

/// What is remembered of one seat's conversation between rounds. To be kept over a restart: from an
/// empty one, what was owed is not known any more ([`look`] then makes up only a handoff).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    using: Option<Settings>,
    account: String,
    part: u32,
    memo_round: u64,
    talk: Line,
    windows: [Line; 2],
    due: Option<Due>,
}

/// What to do now that the round has ended.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// Keep aib's own copy of where the work stands. Costs nothing.
    pub keep: bool,
    /// Ask now, or let the next answer carry it. Never [`How::Keep`].
    pub act: Option<(How, Want)>,
    /// The next answer also says where the work stands and what comes next.
    pub progress: bool,
    /// Something is due and has to wait; it is not lost.
    pub owed: bool,
    /// Show "nearly full"; no new work for this seat.
    pub nearly_full: bool,
    /// The red line.
    pub stop: bool,
    hits: Vec<(usize, u8)>,
    urge: bool,
}

/// Which line a passed step belongs to: 0 the conversation, 1 five hours, 2 the week.
fn line(st: &mut State, which: usize) -> &mut Line {
    match which {
        0 => &mut st.talk,
        1 => &mut st.windows[0],
        _ => &mut st.windows[1],
    }
}

fn fresh(read_at: i64, now: i64) -> bool {
    (0..=STALE_SECS).contains(&now.saturating_sub(read_at))
}

/// The windows, where there is a reading that still counts.
fn read_windows(now: &Now) -> Option<[Option<Window>; 2]> {
    match &now.pays {
        Pays::Plan {
            windows, read_at, ..
        } if fresh(*read_at, now.at) && windows.iter().any(Option::is_some) => Some(*windows),
        _ => None,
    }
}

/// Whether a turn of its own is certain to cost nothing extra.
fn surely_free(now: &Now) -> bool {
    match &now.pays {
        Pays::Plan {
            extra,
            read_at,
            tried,
            ..
        } => *extra == Extra::None && *tried && fresh(*read_at, now.at),
        Pays::Key { .. } => false,
    }
}

/// Look at a seat whose round has just ended. Call it again right before an asked turn goes out, for
/// it may have waited while the quota went on.
pub fn look(st: &mut State, set: &Settings, now: &Now) -> Plan {
    let windows = read_windows(now);
    if st.account != now.account {
        st.account = now.account.to_string();
        st.windows = Default::default();
    }
    if st.part != now.part {
        st.part = now.part;
        st.talk = Line::default();
    }
    for (i, l) in st.windows.iter_mut().enumerate() {
        let w = windows.and_then(|w| w[i]);
        let over = l.resets_at.is_some_and(|t| t <= now.at);
        if over || w.is_some_and(|w| w.used.saturating_add(FELL) <= l.seen) {
            *l = Line::default();
        }
        if l.resets_at.is_none() {
            l.resets_at = w.and_then(|w| w.resets_at).filter(|t| *t > now.at);
        }
    }
    let read = |i: usize| match i {
        0 => now.talk,
        _ => windows.and_then(|w| w[i - 1]).map(|w| w.used),
    };
    take_settings(st, set, now, &read);
    for i in 0..3 {
        if let Some(p) = read(i) {
            line(st, i).seen = p;
        }
    }
    if st
        .due
        .as_ref()
        .is_some_and(|d| now.handoff.is_some_and(|h| h >= d.round))
    {
        st.due = None;
    }
    if !set.on {
        return Plan::default();
    }

    let mut plan = Plan {
        keep: true,
        ..Plan::default()
    };
    let mut want = NOTHING;
    let reached = |on: bool, pct: u8, i: usize| on && read(i).is_some_and(|p| p >= pct);

    for s in set.talk.iter().filter(|s| reached(s.on, s.pct, 0)) {
        plan.nearly_full |= s.remind;
        plan.stop |= s.stop;
        if s.want != NOTHING && !st.talk.done.contains(&s.pct) {
            want = want.max(s.want);
            plan.hits.push((0, s.pct));
        }
    }
    let mut cap = if surely_free(now) && windows.is_some() {
        How::Ask
    } else {
        How::Attach
    };
    let mut every = false;
    for i in 1..3 {
        let mut here: Option<&QuotaStep> = None;
        for s in set.quota.iter().filter(|s| reached(s.on, s.pct, i)) {
            every |= s.want.handoff || (s.how == How::Attach && s.want == NOTHING);
            here = Some(here.filter(|h| h.pct > s.pct).unwrap_or(s));
            if s.how != How::Keep && s.want != NOTHING && !st.windows[i - 1].done.contains(&s.pct) {
                want = want.max(s.want);
                plan.hits.push((i, s.pct));
            }
        }
        cap = cap.min(here.map_or(How::Ask, |s| s.how));
        if read(i).is_some_and(|p| p >= 100) {
            cap = How::Keep;
        }
    }
    if now.used_up {
        cap = How::Keep;
    }
    let mut blind = now.talk.is_none();
    match &now.pays {
        Pays::Key { month } => every |= month.is_some_and(|m| m >= set.key_from),
        Pays::Plan { .. } => blind |= windows.is_none(),
    }
    let since = now.round.saturating_sub(st.memo_round);
    if blind && since >= u64::from(set.blind_every) {
        want = want.max(TIDY);
    }
    // A handoff that did not come outweighs a tidy; nobody is pressed while tests run.
    if !want.handoff && !now.busy {
        plan.urge = matches!(&st.due, Some(d) if d.urged < set.urge_max && now.round >= d.late);
        want.handoff |= plan.urge;
        want.tidy &= !plan.urge;
    }

    if want != NOTHING {
        let wait = cap == How::Ask && (now.busy || now.queued || since == 0);
        if cap == How::Keep || wait {
            plan.owed = true;
        } else {
            plan.act = Some((cap, want));
        }
    }
    let carried = matches!(plan.act, Some((How::Attach, w)) if w.handoff);
    plan.progress = every && cap != How::Keep && !carried;
    plan
}

/// Settings that were changed count from this round on, and what is already behind the seat is not
/// made up: turning the switch on must not set all seats writing at once.
fn take_settings(st: &mut State, set: &Settings, now: &Now, read: &dyn Fn(usize) -> Option<u8>) {
    if st.using.as_ref() == Some(set) {
        return;
    }
    let old = st.using.replace(set.clone());
    // A seat seen from its first round on has nothing behind it.
    if old.is_none() && now.round <= 1 {
        return;
    }
    // No earlier settings at all: aib came up again without this seat's state. If no handoff was
    // ever written, the steps for one are not taken as passed, so that it is made up once.
    let lost = old.is_none() && now.handoff.is_none();
    let old = old.filter(|o| o.on);
    if old.is_none() {
        st.memo_round = now.round;
        for i in 0..3 {
            line(st, i).seen = read(i).unwrap_or(0);
        }
    }
    let kept = |i: usize, pct: u8| match (&old, i) {
        (None, _) => false,
        (Some(o), 0) => o.talk.iter().any(|a| a.pct == pct && set.talk.contains(a)),
        (Some(o), _) => o
            .quota
            .iter()
            .any(|a| a.pct == pct && set.quota.contains(a)),
    };
    for i in 0..3 {
        let steps: Vec<(u8, Want)> = match i {
            0 => set.talk.iter().map(|s| (s.pct, s.want)).collect(),
            _ => set.quota.iter().map(|s| (s.pct, s.want)).collect(),
        };
        let l = line(st, i);
        for (pct, want) in steps {
            if pct <= l.seen && !(lost && want.handoff) && !kept(i, pct) && !l.done.contains(&pct) {
                l.done.push(pct);
            }
        }
    }
}

/// What the plan asked for has gone out, in a turn of its own or with a message. `round` is the round
/// it reaches to: the one that had ended, or the one that carries it.
pub fn sent(st: &mut State, plan: &Plan, round: u64) {
    let Some((how, want)) = plan.act else { return };
    st.memo_round = round;
    for &(i, pct) in &plan.hits {
        let l = line(st, i);
        if !l.done.contains(&pct) {
            l.done.push(pct);
        }
    }
    if want.handoff {
        let urged = match &st.due {
            Some(d) if plan.urge => d.urged.saturating_add(1),
            _ => 0,
        };
        let late = round + u64::from(how == How::Ask);
        st.due = Some(Due { round, late, urged });
    }
}

/// A seat whose plan is to be asked in a turn of its own.
#[derive(Clone, Copy, Debug)]
pub struct Waiting<'a> {
    pub account: &'a str,
    pub last_work: i64,
}

/// Which of the waiting seats may be asked now, given the accounts whose seats are writing: one per
/// account, [`AT_ONCE`] in all, the one that worked last first.
pub fn turn(waiting: &[Waiting], writing: &[&str]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..waiting.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(waiting[i].last_work));
    let mut taken: Vec<&str> = writing.to_vec();
    let mut out = Vec::new();
    for i in order {
        if taken.len() < AT_ONCE && !taken.contains(&waiting[i].account) {
            taken.push(waiting[i].account);
            out.push(i);
        }
    }
    out
}

/// Whether the periodic summary may be written now. `ticked`: the person allowed it for a brand that
/// cannot say whether it costs extra.
pub fn may_sum_up(set: &Settings, now: &Now, ticked: bool) -> Result<(), &'static str> {
    if !set.on {
        return Err("memo_off");
    }
    if matches!(now.pays, Pays::Key { .. }) {
        return Err("memo_paid_key");
    }
    let Some(w) = read_windows(now) else {
        return Err("memo_quota_unread");
    };
    if now.used_up
        || w[0].is_some_and(|w| w.used >= set.sum_five)
        || w[1].is_some_and(|w| w.used >= set.sum_week)
    {
        return Err("memo_quota_low");
    }
    // The tick is for "it cannot say", never for "it does cost".
    let silent = matches!(
        now.pays,
        Pays::Plan {
            extra: Extra::Unknown,
            ..
        }
    );
    if surely_free(now) || (ticked && silent) {
        return Ok(());
    }
    Err("memo_may_cost")
}
