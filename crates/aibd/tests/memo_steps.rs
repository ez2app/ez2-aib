#![allow(clippy::unwrap_used)] // test code: a panic is the failure report

//! When a seat's memory is written and how (`memo_steps`): the steps of the conversation and of the
//! quota, each once; never a turn of its own where it might cost money. All data here is made up.
//! Taken in by path, as in `note_fmt.rs`: not wired yet.

#[path = "../src/memo_steps.rs"]
mod memo_steps;

use memo_steps::*;

const T: i64 = 1_800_000_000;
const HOUR: i64 = 3600;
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

fn on() -> Settings {
    Settings {
        on: true,
        ..Settings::default()
    }
}

fn plan_pays(five: u8, week: u8, extra: Extra) -> Pays {
    Pays::Plan {
        windows: [
            Some(Window {
                used: five,
                resets_at: Some(T + 4 * HOUR),
            }),
            Some(Window {
                used: week,
                resets_at: Some(T + 100 * HOUR),
            }),
        ],
        extra,
        read_at: T,
        tried: true,
    }
}

/// A round that ended, on an account that surely costs nothing extra.
fn now(round: u64, talk: u8, five: u8, week: u8) -> Now<'static> {
    Now {
        at: T,
        round,
        part: 0,
        talk: Some(talk),
        account: "a",
        pays: plan_pays(five, week, Extra::None),
        used_up: false,
        busy: false,
        queued: false,
        handoff: None,
    }
}

/// Look, and do what it says at once.
fn step(st: &mut State, set: &Settings, n: &Now) -> Plan {
    let p = look(st, set, n);
    let to = n.round + u64::from(matches!(p.act, Some((How::Attach, _))));
    sent(st, &p, to);
    p
}

#[test]
fn the_defaults_are_the_table_of_1x_and_pass_the_check() {
    let d = Settings::default();
    assert_eq!(d.checked(), Ok(()));
    assert!(!d.on, "off until the person turns it on");
    let old: serde_json::Value =
        serde_json::from_str(include_str!("../../../aib/policy/ctx-thresholds.json")).unwrap();
    assert_eq!(old["unmeasured_tidy_every_turns"], d.blind_every);
    let old = old["triggers"].as_array().unwrap();
    assert_eq!(old.len(), d.talk.len());
    for (o, s) in old.iter().zip(&d.talk) {
        let does: Vec<&str> = o["do"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(o["pct"], s.pct);
        assert_eq!(does.contains(&"tidy"), s.want.tidy, "{}", s.pct);
        assert_eq!(does.contains(&"handoff_remind"), s.remind, "{}", s.pct);
        assert_eq!(does.contains(&"red_line"), s.stop, "{}", s.pct);
        assert_eq!(
            does.contains(&"handoff_now") || s.stop,
            s.want.handoff,
            "{}",
            s.pct
        );
    }
    let q: Vec<_> = d.quota.iter().map(|s| (s.pct, s.how, s.want)).collect();
    assert_eq!(
        q,
        [
            (80, How::Ask, TIDY),
            (90, How::Ask, HANDOFF),
            (95, How::Attach, NOTHING)
        ]
    );
}

#[test]
fn a_conversation_that_fills_up_passes_each_step_once() {
    let (mut st, set) = (State::default(), on());
    let mut seen = Vec::new();
    for (round, pct) in (1..=100u8).enumerate() {
        let round = round as u64 + 1;
        // The handoff comes at once, so nothing is asked twice.
        let p = step(
            &mut st,
            &set,
            &Now {
                handoff: Some(round),
                ..now(round, pct, 0, 0)
            },
        );
        assert!(p.keep && !p.progress && !p.owed);
        assert_eq!(p.nearly_full, pct >= 80);
        assert_eq!(p.stop, pct >= 95);
        if let Some((how, w)) = p.act {
            seen.push((pct, how, w));
        }
    }
    let ask = |pct, w| (pct, How::Ask, w);
    assert_eq!(
        seen,
        [
            ask(30, TIDY),
            ask(50, TIDY),
            ask(70, TIDY),
            ask(85, BOTH),
            ask(90, TIDY),
            ask(95, HANDOFF)
        ]
    );
}

#[test]
fn several_steps_in_one_round_are_one_turn_the_heaviest() {
    let (mut st, set) = (State::default(), on());
    // 30, 50 and 70 of the conversation, 80 of five hours and 90 of the week.
    let p = step(&mut st, &set, &now(1, 75, 82, 91));
    assert_eq!(p.act, Some((How::Ask, HANDOFF)));
    let p = step(
        &mut st,
        &set,
        &Now {
            handoff: Some(1),
            ..now(2, 75, 82, 91)
        },
    );
    assert_eq!(p.act, None, "all of them are passed");
    assert!(
        p.progress,
        "from the handoff step on every answer carries where it stands"
    );
    // The conversation's own heavy step is heavier than the week's.
    let p = step(&mut State::default(), &set, &now(1, 86, 0, 91));
    assert_eq!(p.act, Some((How::Ask, BOTH)));
}

#[test]
fn the_quota_table_on_both_kinds_of_account() {
    let set = on();
    let run = |extra: Extra| {
        let mut st = State::default();
        let mut out = Vec::new();
        for (i, five) in [79u8, 80, 85, 90, 92, 95, 99, 100].into_iter().enumerate() {
            let round = i as u64 * 2 + 1;
            let n = Now {
                pays: plan_pays(five, 0, extra),
                handoff: Some(round),
                ..now(round, 1, 0, 0)
            };
            let p = step(&mut st, &set, &n);
            out.push((five, p.act, p.progress));
        }
        out
    };
    let (ask, add) = (How::Ask, How::Attach);
    assert_eq!(
        run(Extra::None),
        [
            (79, None, false),
            (80, Some((ask, TIDY)), false),
            (85, None, false),
            (90, Some((ask, HANDOFF)), true),
            (92, None, true),
            (95, None, true),
            (99, None, true),
            (100, None, false),
        ]
    );
    for extra in [Extra::Unknown, Extra::Available, Extra::Using] {
        assert_eq!(
            run(extra),
            [
                (79, None, false),
                (80, Some((add, TIDY)), false),
                (85, None, false),
                (90, Some((add, HANDOFF)), false), // it carries the handoff itself
                (92, None, true),
                (95, None, true),
                (99, None, true),
                (100, None, false),
            ]
        );
    }
}

#[test]
fn five_hours_and_the_week_are_counted_apart_and_begin_again_at_their_reset() {
    let (mut st, set) = (State::default(), on());
    assert_eq!(
        step(&mut st, &set, &now(1, 1, 81, 10)).act,
        Some((How::Ask, TIDY))
    );
    assert_eq!(
        step(&mut st, &set, &now(2, 1, 82, 80)).act,
        Some((How::Ask, TIDY))
    );
    assert_eq!(step(&mut st, &set, &now(3, 1, 83, 81)).act, None);
    // A reading that wavers around the step is no new window.
    assert_eq!(step(&mut st, &set, &now(4, 1, 79, 81)).act, None);
    assert_eq!(step(&mut st, &set, &now(5, 1, 80, 81)).act, None);
    // Five hours later its own step counts again; the week's does not.
    let mut later = now(6, 1, 0, 0);
    later.at = T + 5 * HOUR;
    let window = |used, h| {
        Some(Window {
            used,
            resets_at: Some(T + h * HOUR),
        })
    };
    later.pays = Pays::Plan {
        windows: [window(80, 9), window(85, 100)],
        extra: Extra::None,
        read_at: later.at,
        tried: true,
    };
    assert_eq!(step(&mut st, &set, &later).act, Some((How::Ask, TIDY)));
    later.round = 7;
    assert_eq!(step(&mut st, &set, &later).act, None);
}

#[test]
fn a_window_without_a_reset_time_begins_again_when_it_falls() {
    let (mut st, set) = (State::default(), on());
    let n = |round, used| {
        let windows = [
            None,
            Some(Window {
                used,
                resets_at: None,
            }),
        ];
        Now {
            pays: Pays::Plan {
                windows,
                extra: Extra::None,
                read_at: T,
                tried: true,
            },
            ..now(round, 1, 0, 0)
        }
    };
    assert_eq!(step(&mut st, &set, &n(1, 81)).act, Some((How::Ask, TIDY)));
    assert_eq!(step(&mut st, &set, &n(2, 72)).act, None);
    assert_eq!(step(&mut st, &set, &n(3, 81)).act, None);
    assert_eq!(step(&mut st, &set, &n(4, 3)).act, None);
    assert_eq!(step(&mut st, &set, &n(5, 81)).act, Some((How::Ask, TIDY)));
}

#[test]
fn another_account_has_its_own_steps() {
    let (mut st, set) = (State::default(), on());
    assert!(step(&mut st, &set, &now(1, 31, 81, 0)).act.is_some());
    let b = Now {
        account: "b",
        ..now(2, 31, 81, 0)
    };
    assert_eq!(step(&mut st, &set, &b).act, Some((How::Ask, TIDY)));
    let b = Now {
        account: "b",
        ..now(3, 31, 81, 0)
    };
    assert_eq!(step(&mut st, &set, &b).act, None);
}

#[test]
fn a_turn_of_its_own_only_where_it_surely_costs_nothing() {
    let set = on();
    let first = |n: &Now| look(&mut State::default(), &set, n).act;
    assert_eq!(first(&now(1, 30, 0, 0)), Some((How::Ask, TIDY)));
    let add = Some((How::Attach, TIDY));
    let base = now(1, 30, 0, 0);
    let with = |read_at, tried, extra| {
        let Pays::Plan { windows, .. } = plan_pays(0, 0, Extra::None) else {
            unreachable!()
        };
        Now {
            pays: Pays::Plan {
                windows,
                extra,
                read_at,
                tried,
            },
            ..base.clone()
        }
    };
    assert_eq!(
        first(&with(T - STALE_SECS, true, Extra::None)),
        Some((How::Ask, TIDY))
    );
    assert_eq!(
        first(&with(T - STALE_SECS - 1, true, Extra::None)),
        add,
        "half an hour old"
    );
    assert_eq!(
        first(&with(T + 1, true, Extra::None)),
        add,
        "from the future"
    );
    assert_eq!(
        first(&with(T, false, Extra::None)),
        add,
        "never tried with a real account"
    );
    for word in [
        None,
        Some(""),
        Some("None"),
        Some("off"),
        Some("unknown"),
        Some("available"),
        Some("using"),
    ] {
        assert_eq!(
            first(&with(T, true, Extra::from_word(word))),
            add,
            "{word:?}"
        );
    }
    assert_eq!(
        first(&with(T, true, Extra::from_word(Some("none")))),
        Some((How::Ask, TIDY))
    );
    assert_eq!(
        first(&Now {
            pays: Pays::Key { month: Some(0) },
            ..base.clone()
        }),
        add
    );
    let none = Pays::Plan {
        windows: [None, None],
        extra: Extra::None,
        read_at: T,
        tried: true,
    };
    assert_eq!(
        first(&Now {
            pays: none,
            ..base.clone()
        }),
        add,
        "the quota cannot be read"
    );
}

#[test]
fn a_paid_key_is_never_asked_and_carries_from_the_cap_on() {
    let (mut st, set) = (State::default(), on());
    let n = |round, talk, month| Now {
        pays: Pays::Key { month },
        ..now(round, talk, 0, 0)
    };
    let p = step(&mut st, &set, &n(1, 1, Some(79)));
    assert!(p.keep && !p.progress && p.act.is_none());
    assert!(step(&mut st, &set, &n(2, 1, Some(80))).progress);
    assert!(
        !step(&mut st, &set, &n(3, 1, None)).progress,
        "no cap, no step"
    );
    // A key has no quota windows: that is not "cannot be read".
    for round in 4..60 {
        assert_eq!(step(&mut st, &set, &n(round, 1, None)).act, None);
    }
}

#[test]
fn without_a_reading_once_in_twenty_rounds() {
    let set = on();
    let rounds = |make: &dyn Fn(u64) -> Now<'static>| {
        let mut st = State::default();
        (1..=65u64)
            .filter_map(|r| step(&mut st, &set, &make(r)).act.map(|a| (r, a)))
            .collect::<Vec<_>>()
    };
    // The conversation's reading is missing: a turn of its own where that costs nothing.
    let ask = (How::Ask, TIDY);
    assert_eq!(
        rounds(&|r| Now {
            talk: None,
            ..now(r, 0, 0, 0)
        }),
        [(20, ask), (40, ask), (60, ask)]
    );
    // The quota's is missing or too old: with an answer. It is carried by the round after.
    let add = (How::Attach, TIDY);
    let old = Pays::Plan {
        windows: [
            Some(Window {
                used: 99,
                resets_at: None,
            }),
            None,
        ],
        extra: Extra::None,
        read_at: T - 2 * HOUR,
        tried: true,
    };
    let got = rounds(&|r| Now {
        pays: old.clone(),
        ..now(r, 5, 0, 0)
    });
    assert_eq!(got, [(20, add), (41, add), (62, add)]);
}

#[test]
fn someone_compiles_so_it_is_owed_and_made_up_once() {
    let (mut st, set) = (State::default(), on());
    for (r, pct) in [(1, 31), (2, 52), (3, 55)] {
        let p = step(
            &mut st,
            &set,
            &Now {
                busy: true,
                ..now(r, pct, 0, 0)
            },
        );
        assert!(p.act.is_none() && p.owed && p.keep);
    }
    let p = step(
        &mut st,
        &set,
        &Now {
            queued: true,
            ..now(4, 56, 0, 0)
        },
    );
    assert!(p.act.is_none() && p.owed, "a message goes first");
    assert_eq!(
        step(&mut st, &set, &now(5, 57, 0, 0)).act,
        Some((How::Ask, TIDY))
    );
    let p = step(&mut st, &set, &now(6, 58, 0, 0));
    assert!(p.act.is_none() && !p.owed);
}

#[test]
fn nothing_new_since_the_last_one_is_not_asked_for() {
    let (mut st, set) = (State::default(), on());
    assert!(
        step(&mut st, &set, &now(3, 31, 0, 0)).act.is_none(),
        "joined late: 30 is behind it"
    );
    assert!(step(&mut st, &set, &now(4, 51, 0, 0)).act.is_some());
    let p = step(&mut st, &set, &now(4, 71, 0, 0));
    assert!(p.act.is_none() && p.owed);
    assert!(step(&mut st, &set, &now(5, 71, 0, 0)).act.is_some());
}

#[test]
fn a_wait_in_the_queue_that_outlasts_the_quota_turns_into_a_few_lines() {
    let (mut st, set) = (State::default(), on());
    assert_eq!(
        look(&mut st, &set, &now(1, 1, 91, 0)).act,
        Some((How::Ask, HANDOFF))
    );
    // Its turn comes only now.
    let p = step(&mut st, &set, &now(1, 1, 95, 0));
    assert_eq!(p.act, Some((How::Attach, HANDOFF)));
    assert!(!p.progress, "one or the other, not both in one answer");
    let p = step(
        &mut st,
        &set,
        &Now {
            handoff: Some(2),
            ..now(2, 1, 96, 0)
        },
    );
    assert!(p.act.is_none() && p.progress);
}

#[test]
fn used_up_leaves_only_what_aib_has_and_what_is_due_stays_due() {
    let (mut st, set) = (State::default(), on());
    for n in [
        Now {
            used_up: true,
            ..now(1, 31, 40, 0)
        },
        now(1, 31, 100, 0),
        now(1, 31, 0, 100),
    ] {
        let p = step(&mut st, &set, &n);
        assert!(p.keep && p.owed && p.act.is_none() && !p.progress);
    }
    assert_eq!(
        step(
            &mut st,
            &set,
            &Now {
                account: "b",
                ..now(2, 32, 5, 5)
            }
        )
        .act,
        Some((How::Ask, TIDY))
    );
}

#[test]
fn a_handoff_that_does_not_come_is_asked_for_three_more_times() {
    let (mut st, set) = (State::default(), on());
    assert_eq!(
        step(&mut st, &set, &now(1, 85, 0, 0)).act,
        Some((How::Ask, BOTH))
    );
    let p = step(&mut st, &set, &now(1, 85, 0, 0));
    assert!(p.act.is_none() && !p.owed, "its answer is still to come");
    let busy = step(
        &mut st,
        &set,
        &Now {
            busy: true,
            ..now(2, 85, 0, 0)
        },
    );
    assert!(
        busy.act.is_none() && !busy.owed,
        "nobody is pressed while tests run"
    );
    for r in 3..6 {
        assert_eq!(
            step(&mut st, &set, &now(r, 86, 0, 0)).act,
            Some((How::Ask, HANDOFF)),
            "{r}"
        );
        assert_eq!(
            step(&mut st, &set, &now(r, 86, 0, 0)).act,
            None,
            "not twice in one round"
        );
    }
    assert_eq!(step(&mut st, &set, &now(6, 87, 0, 0)).act, None);
    // The next heavy step begins anew, and one that came ends it.
    assert_eq!(
        step(&mut st, &set, &now(7, 95, 0, 0)).act,
        Some((How::Ask, HANDOFF))
    );
    assert_eq!(
        step(
            &mut st,
            &set,
            &Now {
                handoff: Some(6),
                ..now(8, 95, 0, 0)
            }
        )
        .act,
        Some((How::Ask, HANDOFF))
    );
    assert_eq!(
        step(
            &mut st,
            &set,
            &Now {
                handoff: Some(8),
                ..now(9, 95, 0, 0)
            }
        )
        .act,
        None
    );
    // While it is missing it goes before the tidy at 90; that step is then passed.
    let mut st = State::default();
    step(&mut st, &set, &now(1, 85, 0, 0));
    assert_eq!(
        step(&mut st, &set, &now(2, 90, 0, 0)).act,
        Some((How::Ask, HANDOFF))
    );
    assert_eq!(
        step(
            &mut st,
            &set,
            &Now {
                handoff: Some(2),
                ..now(3, 91, 0, 0)
            }
        )
        .act,
        None
    );
    let mut st = State::default();
    let none = Settings {
        urge_max: 0,
        ..on()
    };
    step(&mut st, &none, &now(1, 85, 0, 0));
    assert_eq!(step(&mut st, &none, &now(2, 86, 0, 0)).act, None);
}

#[test]
fn after_a_compaction_the_conversation_counts_again() {
    let (mut st, set) = (State::default(), on());
    assert!(step(&mut st, &set, &now(1, 71, 0, 0)).act.is_some());
    assert!(
        step(&mut st, &set, &now(2, 35, 0, 0)).act.is_none(),
        "a lower reading alone is not one"
    );
    let after = |r, pct| Now {
        part: 1,
        ..now(r, pct, 0, 0)
    };
    assert!(step(&mut st, &set, &after(3, 12)).act.is_none());
    assert_eq!(
        step(&mut st, &set, &after(4, 33)).act,
        Some((How::Ask, TIDY))
    );
    assert!(step(&mut st, &set, &after(5, 34)).act.is_none());
}

#[test]
fn changed_steps_count_from_now_on_and_nothing_is_made_up() {
    let mut st = State::default();
    let set = on();
    assert!(step(&mut st, &set, &now(1, 60, 0, 0)).act.is_some());
    let mut new = on();
    new.talk[0].pct = 40; // behind it
    new.talk[1].pct = 65; // ahead
    new.quota[0].pct = 20;
    assert!(step(&mut st, &new, &now(2, 61, 0, 0)).act.is_none());
    assert_eq!(
        step(&mut st, &new, &now(3, 66, 25, 0)).act,
        Some((How::Ask, TIDY))
    );
    // What was owed under a step that stays is still owed.
    let mut st = State::default();
    step(
        &mut st,
        &set,
        &Now {
            busy: true,
            ..now(1, 31, 0, 0)
        },
    );
    assert!(
        step(&mut st, &new, &now(2, 32, 0, 0)).act.is_none(),
        "30 is no step any more"
    );
    let mut st = State::default();
    step(
        &mut st,
        &set,
        &Now {
            busy: true,
            ..now(1, 71, 0, 0)
        },
    );
    assert!(
        step(&mut st, &new, &now(2, 72, 0, 0)).act.is_some(),
        "70 still is"
    );
}

#[test]
fn turning_it_on_does_not_set_everyone_writing() {
    let off = Settings::default();
    for joined in [false, true] {
        let mut st = State::default();
        if joined {
            for r in 1..300 {
                assert_eq!(
                    step(&mut st, &off, &now(r, 75, 85, 85)),
                    Plan::default(),
                    "off is off"
                );
            }
        }
        assert!(step(&mut st, &on(), &now(300, 75, 85, 85)).act.is_none());
        assert!(step(&mut st, &on(), &now(301, 76, 86, 85)).act.is_none());
        assert!(step(&mut st, &on(), &now(302, 86, 86, 85)).act.is_some());
        // Nor the ones without a reading.
        let mut st = State::default();
        let blind = |r| Now {
            talk: None,
            ..now(r, 0, 0, 0)
        };
        assert!(step(&mut st, &on(), &blind(300)).act.is_none());
        assert!(step(&mut st, &on(), &blind(319)).act.is_none());
        assert!(step(&mut st, &on(), &blind(320)).act.is_some());
    }
}

#[test]
fn a_state_that_was_lost_still_gets_its_handoff_once() {
    let set = on();
    // aib came up again without what it knew, at 86% and with no handoff ever written.
    let mut st = State::default();
    let p = step(&mut st, &set, &now(40, 86, 10, 10));
    assert!(p.act.is_none() && p.owed, "not in the round it comes up");
    assert_eq!(
        step(&mut st, &set, &now(41, 86, 10, 10)).act,
        Some((How::Ask, BOTH))
    );
    assert_eq!(
        step(
            &mut st,
            &set,
            &Now {
                handoff: Some(41),
                ..now(42, 87, 10, 10)
            }
        )
        .act,
        None
    );
    // The same by the account's quota.
    let mut st = State::default();
    step(&mut st, &set, &now(40, 10, 91, 10));
    assert_eq!(
        step(&mut st, &set, &now(41, 10, 91, 10)).act,
        Some((How::Ask, HANDOFF))
    );
    // One that is there will do, and the steps that are no handoff are not made up.
    for n in [
        Now {
            handoff: Some(3),
            ..now(40, 86, 91, 10)
        },
        now(40, 75, 85, 10),
    ] {
        let mut st = State::default();
        step(&mut st, &set, &n);
        assert_eq!(step(&mut st, &set, &Now { round: 41, ..n }).act, None);
    }
    // Turned on by the person it is not lost: nobody is set writing.
    let mut st = State::default();
    step(&mut st, &Settings::default(), &now(39, 86, 10, 10));
    step(&mut st, &set, &now(40, 86, 10, 10));
    assert_eq!(step(&mut st, &set, &now(41, 86, 10, 10)).act, None);
}

#[test]
fn every_step_can_be_set() {
    let n = |r, five| Now {
        handoff: Some(r),
        ..now(r, 1, five, 0)
    };
    let mut set = on();
    set.quota = vec![
        QuotaStep {
            pct: 40,
            on: true,
            how: How::Attach,
            want: TIDY,
        },
        QuotaStep {
            pct: 50,
            on: false,
            how: How::Ask,
            want: HANDOFF,
        },
        QuotaStep {
            pct: 60,
            on: true,
            how: How::Attach,
            want: HANDOFF,
        },
        QuotaStep {
            pct: 70,
            on: true,
            how: How::Keep,
            want: NOTHING,
        },
    ];
    assert_eq!(set.checked(), Ok(()), "one that is off does not count");
    let mut st = State::default();
    assert_eq!(step(&mut st, &set, &n(1, 39)).act, None);
    let p = step(&mut st, &set, &n(2, 40));
    assert_eq!(
        (p.act, p.progress),
        (Some((How::Attach, TIDY)), false),
        "one tidy, not one a round"
    );
    assert_eq!(step(&mut st, &set, &n(4, 55)).act, None, "switched off");
    assert_eq!(
        step(&mut st, &set, &n(5, 60)).act,
        Some((How::Attach, HANDOFF))
    );
    // Only aib's own: a step of the conversation has to wait.
    let p = step(
        &mut st,
        &set,
        &Now {
            talk: Some(31),
            ..n(7, 70)
        },
    );
    assert!(p.act.is_none() && p.owed && !p.progress);
    // The stricter of the two windows holds.
    assert_eq!(
        step(&mut State::default(), &set, &now(1, 31, 70, 60)).act,
        None
    );
    // The order in the list does not matter.
    set.quota.reverse();
    assert_eq!(set.checked(), Ok(()));
    assert_eq!(
        step(&mut State::default(), &set, &now(1, 31, 72, 0)).act,
        None
    );
}

#[test]
fn settings_that_will_not_do_are_refused_whole() {
    let bad = |f: &dyn Fn(&mut Settings)| {
        let mut s = on();
        f(&mut s);
        s.checked().unwrap_err()
    };
    assert_eq!(bad(&|s| s.talk[0].pct = 9), "memo_step_out_of_range");
    assert_eq!(bad(&|s| s.talk[6].pct = 96), "memo_step_out_of_range");
    assert_eq!(bad(&|s| s.quota[0].pct = 9), "memo_step_out_of_range");
    assert_eq!(bad(&|s| s.quota[2].pct = 100), "memo_step_out_of_range");
    assert_eq!(bad(&|s| s.talk[0].pct = 95), "memo_step_twice");
    assert_eq!(bad(&|s| s.quota[2].pct = 80), "memo_step_twice");
    assert_eq!(bad(&|s| s.talk[0].want = NOTHING), "memo_step_does_nothing");
    assert_eq!(
        bad(&|s| s.quota[0].want = NOTHING),
        "memo_step_does_nothing"
    );
    assert_eq!(bad(&|s| s.quota[1].how = How::Keep), "memo_step_dearer");
    assert_eq!(
        bad(&|s| {
            s.quota[0].how = How::Attach;
            s.quota.reverse();
        }),
        "memo_step_dearer",
        "by percent, not by place in the list"
    );
    assert_eq!(bad(&|s| s.blind_every = 4), "memo_count_out_of_range");
    assert_eq!(bad(&|s| s.blind_every = 201), "memo_count_out_of_range");
    assert_eq!(bad(&|s| s.urge_max = 11), "memo_count_out_of_range");
    assert_eq!(bad(&|s| s.key_from = 100), "memo_step_out_of_range");
    assert_eq!(bad(&|s| s.sum_week = 0), "memo_step_out_of_range");
    let mut s = on();
    s.talk = (0..10)
        .map(|i| TalkStep {
            pct: 10 + i,
            ..s.talk[0]
        })
        .collect();
    s.quota = (0..6)
        .map(|i| QuotaStep {
            pct: 94 + i,
            ..s.quota[0]
        })
        .collect();
    assert_eq!(s.checked(), Ok(()));
    s.talk.push(TalkStep {
        pct: 50,
        ..s.talk[0]
    });
    assert_eq!(s.checked(), Err("memo_too_many_steps"));
    s.talk.pop();
    s.quota.push(QuotaStep {
        pct: 50,
        ..s.quota[0]
    });
    assert_eq!(s.checked(), Err("memo_too_many_steps"));
}

#[test]
fn a_fingerprint_for_what_uses_more() {
    let more = |f: &dyn Fn(&mut Settings)| {
        let mut s = on();
        f(&mut s);
        on().costs_more(&s)
    };
    assert!(Settings::default().costs_more(&on()), "turning it on");
    assert!(!on().costs_more(&Settings::default()), "turning it off");
    assert!(!on().costs_more(&on()));
    assert!(more(&|s| s.talk[0].pct = 25));
    assert!(more(&|s| s.talk[0].want = BOTH));
    assert!(more(&|s| s.quota[1].want = BOTH));
    assert!(more(&|s| s.quota[2].how = How::Ask));
    assert!(
        more(&|s| s.quota[2].on = false),
        "95 holds the turns of their own back"
    );
    assert!(more(&|s| s.quota[2].pct = 99));
    assert!(more(&|s| s.blind_every = 10));
    assert!(more(&|s| s.urge_max = 4));
    assert!(more(&|s| s.key_from = 70));
    assert!(more(&|s| s.sum_five = 60));
    assert!(more(&|s| s.sum_week = 80));
    assert!(!more(&|s| s.talk[0].on = false));
    assert!(!more(&|s| s.talk[4].want = HANDOFF));
    assert!(
        !more(&|s| s.talk[3].on = false),
        "a sign on the page costs nothing"
    );
    assert!(!more(&|s| s.quota[0].how = How::Attach));
    assert!(!more(&|s| s.quota[2].how = How::Keep));
    assert!(!more(&|s| (
        s.blind_every,
        s.urge_max,
        s.key_from,
        s.sum_five,
        s.sum_week
    ) = (30, 1, 90, 40, 60)));
}

#[test]
fn two_seats_write_at_a_time_and_one_per_account() {
    let w = |account, last_work| Waiting { account, last_work };
    let all = [w("a", 1), w("a", 5), w("b", 3), w("c", 4), w("b", 9)];
    assert_eq!(turn(&all, &[]), [4, 1]);
    assert_eq!(turn(&all, &["b"]), [1]);
    assert_eq!(turn(&all, &["z", "b"]), [0usize; 0]);
    assert_eq!(turn(&all[..2], &[]), [1]);
    assert_eq!(turn(&all[..2], &["a"]), [0usize; 0]);
    assert_eq!(turn(&[], &[]), [0usize; 0]);
}

#[test]
fn the_periodic_summary_waits_for_plenty() {
    let set = on();
    let ok = |n: &Now, tick| may_sum_up(&set, n, tick);
    assert_eq!(ok(&now(1, 0, 49, 69), false), Ok(()));
    assert_eq!(ok(&now(1, 0, 50, 0), true), Err("memo_quota_low"));
    assert_eq!(ok(&now(1, 0, 0, 70), true), Err("memo_quota_low"));
    assert_eq!(
        ok(
            &Now {
                used_up: true,
                ..now(1, 0, 0, 0)
            },
            true
        ),
        Err("memo_quota_low")
    );
    let with = |extra| Now {
        pays: plan_pays(0, 0, extra),
        ..now(1, 0, 0, 0)
    };
    assert_eq!(ok(&with(Extra::Unknown), false), Err("memo_may_cost"));
    assert_eq!(ok(&with(Extra::Unknown), true), Ok(()));
    assert_eq!(
        ok(&with(Extra::Available), true),
        Err("memo_may_cost"),
        "it does say so"
    );
    assert_eq!(ok(&with(Extra::Using), true), Err("memo_may_cost"));
    assert_eq!(
        ok(
            &Now {
                at: T + STALE_SECS + 1,
                ..now(1, 0, 0, 0)
            },
            true
        ),
        Err("memo_quota_unread")
    );
    assert_eq!(
        ok(
            &Now {
                pays: Pays::Key { month: None },
                ..now(1, 0, 0, 0)
            },
            true
        ),
        Err("memo_paid_key")
    );
    assert_eq!(
        may_sum_up(&Settings::default(), &now(1, 0, 0, 0), true),
        Err("memo_off")
    );
}

#[test]
fn a_reset_time_that_is_already_past_does_not_repeat_a_step() {
    let (mut st, set) = (State::default(), on());
    let n = |round, used, resets_at| {
        let windows = [Some(Window { used, resets_at }), None];
        Now {
            pays: Pays::Plan {
                windows,
                extra: Extra::None,
                read_at: T,
                tried: true,
            },
            ..now(round, 1, 0, 0)
        }
    };
    assert!(step(&mut st, &set, &n(1, 82, Some(T - 5))).act.is_some());
    for r in 2..9 {
        assert!(
            step(&mut st, &set, &n(r, 82, Some(T - 5))).act.is_none(),
            "{r}"
        );
    }
    // Ten points down is a reset.
    assert!(step(&mut st, &set, &n(9, 72, None)).act.is_none());
    assert!(step(&mut st, &set, &n(10, 80, None)).act.is_some());
}

#[test]
fn a_few_lines_go_along_also_while_tests_run() {
    let (mut st, set) = (State::default(), on());
    let n = |r, talk| Now {
        busy: true,
        queued: true,
        pays: plan_pays(0, 0, Extra::Unknown),
        ..now(r, talk, 0, 0)
    };
    assert_eq!(
        step(&mut st, &set, &n(1, 31)).act,
        Some((How::Attach, TIDY))
    );
    // A handoff carried by an answer that ended without it: the next three answers, no more.
    let n = |r, handoff| Now {
        pays: plan_pays(0, 0, Extra::Unknown),
        handoff,
        ..now(r, 86, 0, 0)
    };
    assert_eq!(
        step(&mut st, &set, &n(2, None)).act,
        Some((How::Attach, BOTH))
    );
    for r in 3..6 {
        assert_eq!(
            step(&mut st, &set, &n(r, None)).act,
            Some((How::Attach, HANDOFF)),
            "{r}"
        );
    }
    assert_eq!(step(&mut st, &set, &n(6, None)).act, None);
}

#[test]
fn a_new_heavy_step_begins_the_count_anew() {
    let (mut st, set) = (State::default(), on());
    step(&mut st, &set, &now(1, 85, 0, 0));
    step(&mut st, &set, &now(2, 86, 0, 0));
    for r in 3..7 {
        assert_eq!(
            step(&mut st, &set, &now(r, 95, 0, 0)).act,
            Some((How::Ask, HANDOFF)),
            "{r}"
        );
    }
    assert_eq!(step(&mut st, &set, &now(7, 95, 0, 0)).act, None);
}

#[test]
fn a_step_switched_on_behind_the_seat_is_not_made_up() {
    let mut old = on();
    (old.talk[1].on, old.quota[0].on) = (false, false);
    let mut st = State::default();
    assert!(step(&mut st, &old, &now(1, 60, 85, 0)).act.is_some());
    assert!(step(&mut st, &on(), &now(2, 60, 85, 0)).act.is_none());
    // A step that only keeps aib's own owes nothing.
    let mut keep = on();
    keep.quota[0].how = How::Keep;
    let p = step(&mut State::default(), &keep, &now(1, 1, 85, 0));
    assert!(p.act.is_none() && !p.owed);
}

/// Made-up settings and rounds, many of them: what must hold whatever is set.
#[test]
fn whatever_is_set_it_never_asks_where_it_must_not() {
    let mut x = 0x9e37_79b9_7f4a_7c15u64;
    let mut r = move |n: u64| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x >> 11) % n
    };
    let wants = [NOTHING, TIDY, HANDOFF, BOTH];
    let hows = [How::Keep, How::Attach, How::Ask];
    let extras = [
        Extra::None,
        Extra::None,
        Extra::Available,
        Extra::Using,
        Extra::Unknown,
    ];
    let mut asked = 0;
    for _ in 0..3000 {
        let mut set = on();
        for s in &mut set.talk {
            (s.on, s.want) = (r(4) > 0, wants[r(4) as usize]);
        }
        for s in &mut set.quota {
            (s.on, s.how, s.want) = (r(4) > 0, hows[r(3) as usize], wants[r(4) as usize]);
        }
        set.blind_every = 5 + r(20) as u32;
        let steps = (set.talk.len() + set.quota.len() * 2) as u64;
        let (mut st, mut talk, mut five, mut acts, mut urges) =
            (State::default(), 0u64, r(100), 0, 0);
        for round in 1..=40u64 {
            talk = (talk + r(6)).min(100);
            five = (five + r(4)).min(100);
            let extra = extras[r(5) as usize];
            let n = Now {
                talk: (r(9) > 0).then_some(talk as u8),
                pays: match r(8) {
                    0 => Pays::Key {
                        month: Some(r(101) as u8),
                    },
                    _ => plan_pays(five as u8, 20, extra),
                },
                used_up: r(20) == 0,
                busy: r(5) == 0,
                queued: r(5) == 0,
                ..now(round, 0, 0, 0)
            };
            let before = st.clone();
            let p = look(&mut st, &set, &n);
            let mut again = st.clone();
            assert_eq!(p, look(&mut again, &set, &n), "looking changes nothing");
            assert_eq!(again, st, "{before:?}");
            assert!(p.keep);
            match p.act {
                Some((How::Ask, w)) => {
                    asked += 1;
                    assert!(w != NOTHING && !n.busy && !n.queued && !n.used_up && five < 100);
                    assert!(matches!(
                        n.pays,
                        Pays::Plan {
                            extra: Extra::None,
                            ..
                        }
                    ));
                }
                Some((How::Attach, w)) => {
                    assert!(w != NOTHING && !n.used_up);
                    assert!(!(w.handoff && p.progress));
                }
                Some((How::Keep, _)) => panic!("not a thing to do"),
                None => {}
            }
            assert!(!(n.used_up && p.progress));
            acts += u64::from(p.act.is_some());
            urges += u64::from(matches!(p.act, Some((_, w)) if w == HANDOFF));
            let to = round + u64::from(matches!(p.act, Some((How::Attach, _))));
            sent(&mut st, &p, to);
        }
        // Each step once, each handoff three more times, and the ones by count.
        assert!(acts <= steps + urges + 40 / 5, "{acts}");
    }
    assert!(asked > 1000, "{asked}");
}
